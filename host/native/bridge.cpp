#include <hermes/hermes.h>
#include <jsi/jsi.h>

#include <cstdlib>
#include <cstring>
#include <iostream>
#include <string>

namespace {
// Strings cross the ABI as owned UTF-8 bytes with an explicit length (including
// embedded NULs). Rust always releases them with ganymede_hermes_free.
struct Output {
  char *data;
  size_t len;
};

void copy_output(Output *output, const std::string &text) {
  output->data = static_cast<char *>(std::malloc(text.size() + 1));
  if (!output->data) std::abort();
  std::memcpy(output->data, text.data(), text.size());
  output->data[text.size()] = '\0';
  output->len = text.size();
}
} // namespace

extern "C" {
using MathAdd = double (*)(double, double);
using Invoke = bool (*)(void *, const char *, size_t, const char *, size_t, Output *);
using Release = void (*)(char *, size_t);

void *ganymede_hermes_new(Output *error, MathAdd math_add, void *context,
                         Invoke invoke, Release release) noexcept {
  try {
    auto runtime = facebook::hermes::makeHermesRuntime();
    facebook::jsi::Object console(*runtime);
    for (const char *method : {"log", "info", "warn", "error"}) {
      const bool stderr_output = std::strcmp(method, "warn") == 0 ||
          std::strcmp(method, "error") == 0;
      console.setProperty(*runtime, method,
          facebook::jsi::Function::createFromHostFunction(
              *runtime, facebook::jsi::PropNameID::forAscii(*runtime, method), 0,
              [stderr_output](facebook::jsi::Runtime &rt,
                              const facebook::jsi::Value &,
                              const facebook::jsi::Value *args, size_t count) {
                std::string message;
                for (size_t i = 0; i < count; ++i) {
                  if (i) message += ' ';
                  message += args[i].toString(rt).utf8(rt);
                }
                (stderr_output ? std::cerr : std::cout) << message << std::endl;
                return facebook::jsi::Value::undefined();
              }));
    }
    runtime->global().setProperty(*runtime, "console", std::move(console));

    namespace jsi = facebook::jsi;
    jsi::Object math(*runtime);
    math.setProperty(*runtime, "add", jsi::Function::createFromHostFunction(
        *runtime, jsi::PropNameID::forAscii(*runtime, "add"), 2,
        [math_add](jsi::Runtime &rt, const jsi::Value &,
                   const jsi::Value *args, size_t count) -> jsi::Value {
          if (count != 2 || !args[0].isNumber() || !args[1].isNumber()) {
            throw jsi::JSError(rt, "native.math.add expects two numbers");
          }
          return jsi::Value(math_add(args[0].getNumber(), args[1].getNumber()));
        }));
    jsi::Object native(*runtime);
    native.setProperty(*runtime, "math", std::move(math));
    native.setProperty(*runtime, "call", jsi::Function::createFromHostFunction(
        *runtime, jsi::PropNameID::forAscii(*runtime, "call"), 2,
        [context, invoke, release](jsi::Runtime &rt, const jsi::Value &,
                                  const jsi::Value *args, size_t count) -> jsi::Value {
          if (count < 1 || count > 2 || !args[0].isString()) {
            throw jsi::JSError(rt, "native.call expects an operation name and an optional JSON payload");
          }
          auto name = args[0].getString(rt).utf8(rt);
          std::string payload = "null";
          if (count == 2) {
            auto json = rt.global().getPropertyAsObject(rt, "JSON");
            auto serialized = json.getPropertyAsFunction(rt, "stringify").call(rt, args[1]);
            if (!serialized.isString()) {
              throw jsi::JSError(rt, "native.call payload must be JSON serializable");
            }
            payload = serialized.getString(rt).utf8(rt);
          }
          struct Response {
            Output output{nullptr, 0};
            Release release;
            ~Response() { if (output.data) release(output.data, output.len); }
          } response{{nullptr, 0}, release};
          const bool ok = invoke(context, name.data(), name.size(),
                                 payload.data(), payload.size(), &response.output);
          if (!ok) {
            throw jsi::JSError(rt, std::string(response.output.data, response.output.len));
          }
          return jsi::Value::createFromJsonUtf8(rt,
              reinterpret_cast<const uint8_t *>(response.output.data), response.output.len);
        }));
    runtime->global().setProperty(*runtime, "native", std::move(native));
    return runtime.release();
  } catch (const facebook::jsi::JSError &e) {
    copy_output(error, e.getMessage() + "\n" + e.getStack());
  } catch (const std::exception &e) {
    copy_output(error, e.what());
  } catch (...) {
    copy_output(error, "Unknown native error creating Hermes runtime");
  }
  return nullptr;
}

void ganymede_hermes_delete(void *runtime) noexcept {
  delete static_cast<facebook::hermes::HermesRuntime *>(runtime);
}

bool ganymede_hermes_eval(void *runtime, const char *source, size_t source_len,
                        const char *url, size_t url_len, Output *output) noexcept {
  try {
    auto &rt = *static_cast<facebook::hermes::HermesRuntime *>(runtime);
    auto result = rt.evaluateJavaScript(
        std::make_shared<facebook::jsi::StringBuffer>(std::string(source, source_len)),
        std::string(url, url_len));
    copy_output(output, result.toString(rt).utf8(rt));
    return true;
  } catch (const facebook::jsi::JSError &e) {
    // Preserve explicit string lengths, including embedded NULs in JS errors.
    copy_output(output, e.getMessage() + "\n" + e.getStack());
  } catch (const std::exception &e) {
    copy_output(output, e.what());
  } catch (...) {
    copy_output(output, "Unknown native error evaluating JavaScript");
  }
  return false;
}

void ganymede_hermes_free(char *data) noexcept { std::free(data); }
}

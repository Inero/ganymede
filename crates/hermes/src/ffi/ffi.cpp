#include "../console/console.h"

#include <hermes/hermes.h>
#include <jsi/jsi.h>

#include <cstdlib>
#include <cstring>
#include <exception>
#include <memory>
#include <new>
#include <string>

namespace {
struct Bytes {
  char *data;
  size_t len;
};

Bytes copy(const std::string &text) {
  if (text.empty()) return {nullptr, 0};
  auto *data = static_cast<char *>(std::malloc(text.size()));
  if (!data) throw std::bad_alloc();
  std::memcpy(data, text.data(), text.size());
  return {data, text.size()};
}

void error(Bytes *output, const char *message) noexcept {
  try {
    *output = copy(message);
  } catch (...) {
    *output = {nullptr, 0};
  }
}

} // namespace

extern "C" {
facebook::hermes::HermesRuntime *ganymede_hermes_create(
    Bytes *output, ganymede::ConsoleLog log) noexcept {
  *output = {nullptr, 0};
  try {
    auto runtime = facebook::hermes::makeHermesRuntime();
    ganymede::install_console(*runtime, log);
    return runtime.release();
  } catch (const std::exception &exception) {
    error(output, exception.what());
  } catch (...) {
    error(output, "Unable to create Hermes runtime");
  }
  return nullptr;
}

void ganymede_hermes_destroy(facebook::hermes::HermesRuntime *runtime) noexcept {
  delete runtime;
}

bool ganymede_hermes_evaluate(facebook::hermes::HermesRuntime *runtime,
                            const char *source, size_t len,
                            Bytes *output) noexcept {
  *output = {nullptr, 0};
  try {
    auto buffer = std::make_shared<facebook::jsi::StringBuffer>(
        std::string(source, len));
    auto value = runtime->evaluateJavaScript(buffer, "ganymede.js");
    *output = copy(value.toString(*runtime).utf8(*runtime));
    return true;
  } catch (const std::exception &exception) {
    error(output, exception.what());
  } catch (...) {
    error(output, "JavaScript evaluation failed");
  }
  return false;
}

void ganymede_hermes_free(char *data) noexcept { std::free(data); }
}

#include "console.h"

#include <jsi/jsi.h>

#include <string>
#include <utility>
#include <vector>

namespace ganymede {
void install_console(facebook::jsi::Runtime &runtime, ConsoleLog log) {
  namespace jsi = facebook::jsi;
  jsi::Object console(runtime);
  console.setProperty(runtime, "log", jsi::Function::createFromHostFunction(
      runtime, jsi::PropNameID::forAscii(runtime, "log"), 0,
      [log](jsi::Runtime &runtime, const jsi::Value &, const jsi::Value *args,
         size_t count) -> jsi::Value {
        std::vector<std::string> strings;
        strings.reserve(count);
        for (size_t i = 0; i < count; ++i) {
          strings.push_back(args[i].toString(runtime).utf8(runtime));
        }
        std::vector<ConsoleArgument> arguments;
        arguments.reserve(count);
        for (const auto &text : strings) {
          arguments.push_back({text.data(), text.size()});
        }
        if (!log(arguments.data(), arguments.size())) {
          throw jsi::JSINativeException("Failed to write console.log output");
        }
        return jsi::Value::undefined();
      }));
  runtime.global().setProperty(runtime, "console", std::move(console));
}
} // namespace ganymede

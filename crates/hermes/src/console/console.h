#pragma once

#include <cstddef>

namespace facebook {
namespace jsi {
class Runtime;
}
}

namespace ganymede {
struct ConsoleArgument {
  const char *data;
  std::size_t len;
};

using ConsoleLog = bool (*)(const ConsoleArgument *, std::size_t);

void install_console(facebook::jsi::Runtime &runtime, ConsoleLog log);
}

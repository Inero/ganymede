#include <hermes/hermes.h>
#include <hermes/cdp/CDPAgent.h>
#include <hermes/cdp/CDPDebugAPI.h>
#include <jsi/jsi.h>
#include <chrono>
#include <cstdio>
#include <memory>
#include <mutex>
#include <queue>
#include <string>
using namespace facebook;
namespace cdp = facebook::hermes::cdp;
using Emit = void (*)(const char*, const char*);
struct Inspector { std::mutex mutex; cdp::CDPAgent* agent = nullptr; };
struct VM {
  std::unique_ptr<facebook::hermes::HermesRuntime> rt = facebook::hermes::makeHermesRuntime(
    ::hermes::vm::RuntimeConfig::Builder().withES6BlockScoping(true).withMicrotaskQueue(true).build());
  std::string result;
  std::mutex tasksMutex;
  std::queue<facebook::hermes::debugger::RuntimeTask> tasks;
  std::shared_ptr<Inspector> inspector = std::make_shared<Inspector>();
  std::unique_ptr<cdp::CDPDebugAPI> debugAPI;
  std::unique_ptr<cdp::CDPAgent> agent;
  Emit emit = nullptr;
  VM() {
    jsi::Object console(*rt);
    for (const char* level : {"log", "info", "warn", "error", "debug"}) {
      console.setProperty(*rt, level, jsi::Function::createFromHostFunction(
        *rt, jsi::PropNameID::forAscii(*rt, level), 0,
        [this, level](jsi::Runtime& runtime, const jsi::Value&, const jsi::Value* args, size_t count) {
          std::string message = std::string("[") + level + "]";
          std::vector<jsi::Value> values;
          for (size_t i = 0; i < count; ++i) {
            message += " " + args[i].toString(runtime).utf8(runtime);
            values.emplace_back(runtime, args[i]);
          }
          std::fprintf(stderr, "%s\n", message.c_str());
          if (debugAPI) {
            auto type = cdp::ConsoleAPIType::kLog;
            if (std::string(level) == "error") type = cdp::ConsoleAPIType::kError;
            if (std::string(level) == "warn") type = cdp::ConsoleAPIType::kWarning;
            if (std::string(level) == "info") type = cdp::ConsoleAPIType::kInfo;
            if (std::string(level) == "debug") type = cdp::ConsoleAPIType::kDebug;
            double now = std::chrono::duration<double, std::milli>(std::chrono::system_clock::now().time_since_epoch()).count();
            debugAPI->addConsoleMessage({now, type, std::move(values), rt->getDebugger().captureStackTrace()});
          }
          return jsi::Value::undefined();
        }));
    }
    rt->global().setProperty(*rt, "console", std::move(console));
  }
  void drain() {
    for (;;) {
      facebook::hermes::debugger::RuntimeTask task;
      { std::lock_guard<std::mutex> lock(tasksMutex);
        if (tasks.empty()) break;
        task = std::move(tasks.front()); tasks.pop(); }
      task(*rt);
    }
  }
  ~VM() {
    { std::lock_guard<std::mutex> lock(inspector->mutex); inspector->agent = nullptr; }
    agent.reset();
    drain();
    debugAPI.reset();
  }
};
extern "C" {
void* vm_new() { try { return new VM(); } catch (...) { return nullptr; } }
void vm_free(void* p) { delete static_cast<VM*>(p); }
void vm_set_fetch(void* p, void (*callback)(void*, const char*), void* context) {
  auto& v = *static_cast<VM*>(p);
  v.rt->global().setProperty(*v.rt, "__nativeFetch", jsi::Function::createFromHostFunction(
    *v.rt, jsi::PropNameID::forAscii(*v.rt, "__nativeFetch"), 1,
    [callback, context](jsi::Runtime& rt, const jsi::Value&, const jsi::Value* args, size_t count) {
      if (count) callback(context, args[0].asString(rt).utf8(rt).c_str());
      return jsi::Value::undefined();
    }));
}
void* vm_enable_dev(void* p, Emit emit) {
  auto& v = *static_cast<VM*>(p);
  v.emit = emit;
  v.debugAPI = cdp::CDPDebugAPI::create(*v.rt);
  v.agent = cdp::CDPAgent::create(1, *v.debugAPI,
    [&v](auto task) { std::lock_guard<std::mutex> lock(v.tasksMutex); v.tasks.push(std::move(task)); },
    [emit](const std::string& message) { emit("cdp", message.c_str()); });
  v.inspector->agent = v.agent.get();
  v.rt->global().setProperty(*v.rt, "__sendDevtools", jsi::Function::createFromHostFunction(
    *v.rt, jsi::PropNameID::forAscii(*v.rt, "__sendDevtools"), 1,
    [emit](jsi::Runtime& rt, const jsi::Value&, const jsi::Value* args, size_t count) {
      if (count) emit("react-devtools", args[0].asString(rt).utf8(rt).c_str());
      return jsi::Value::undefined();
    }));
  return new std::shared_ptr<Inspector>(v.inspector);
}
void inspector_send(void* p, const char* message) {
  auto& inspector = **static_cast<std::shared_ptr<Inspector>*>(p);
  std::lock_guard<std::mutex> lock(inspector.mutex);
  if (inspector.agent) inspector.agent->handleCommand(message);
}
void inspector_free(void* p) { delete static_cast<std::shared_ptr<Inspector>*>(p); }
int vm_eval_source(void* p, const char* bytes, size_t length, const char* url) {
  auto& v = *static_cast<VM*>(p);
  try { v.rt->evaluateJavaScript(std::make_shared<jsi::StringBuffer>(std::string(bytes,length)), url); return 0; }
  catch (const std::exception& e) { v.result=e.what(); return -1; }
}
int vm_eval(void* p, const char* bytes, size_t length) { return vm_eval_source(p, bytes, length, "app"); }
int vm_tick(void* p) {
  auto& v = *static_cast<VM*>(p);
  try {
    v.drain();
    auto tick = v.rt->global().getProperty(*v.rt, "__flush");
    if (tick.isObject() && tick.asObject(*v.rt).isFunction(*v.rt)) tick.asObject(*v.rt).asFunction(*v.rt).call(*v.rt);
    v.rt->drainMicrotasks();
    return 0;
  } catch (const std::exception& e) { v.result=e.what(); return -1; }
}
int vm_click(void* p, unsigned id) {
  auto& v = *static_cast<VM*>(p);
  try { v.rt->global().getPropertyAsFunction(*v.rt,"__click").call(*v.rt, static_cast<double>(id)); return 0; }
  catch (const std::exception& e) { v.result=e.what(); return -1; }
}
const char* vm_tree(void* p) {
  auto& v = *static_cast<VM*>(p);
  try {
    auto tree = v.rt->global().getProperty(*v.rt,"__tree");
    if (tree.isUndefined()) return nullptr;
    v.result=tree.asString(*v.rt).utf8(*v.rt); return v.result.c_str();
  } catch (const std::exception& e) { v.result=e.what(); return nullptr; }
}
const char* vm_error(void* p) { return static_cast<VM*>(p)->result.c_str(); }
}

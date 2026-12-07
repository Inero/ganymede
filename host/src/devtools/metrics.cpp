#include <hermes/hermes.h>
#include <jsi/instrumentation.h>
#include <cstdint>
#if defined(__APPLE__)
#include <mach/mach.h>
#elif defined(_WIN32)
#include <windows.h>
#include <psapi.h>
#else
#include <cstdio>
#include <unistd.h>
#endif

// Zero means unavailable. Heap sampling never forces a garbage collection.
extern "C" uint64_t ganymede_devtools_heap(void *runtime) noexcept {
  try {
    auto &rt = *static_cast<facebook::hermes::HermesRuntime *>(runtime);
    const auto info = rt.instrumentation().getHeapInfo(false);
    const auto used = info.find("hermes_allocatedBytes");
    return used != info.end() && used->second > 0 ? used->second : 0;
  } catch (...) {
    return 0;
  }
}

extern "C" uint64_t ganymede_devtools_rss() noexcept {
#if defined(__APPLE__)
  mach_task_basic_info_data_t info{};
  mach_msg_type_number_t count = MACH_TASK_BASIC_INFO_COUNT;
  return task_info(mach_task_self(), MACH_TASK_BASIC_INFO,
                   reinterpret_cast<task_info_t>(&info), &count) == KERN_SUCCESS
      ? info.resident_size : 0;
#elif defined(_WIN32)
  PROCESS_MEMORY_COUNTERS info{};
  return GetProcessMemoryInfo(GetCurrentProcess(), &info, sizeof(info))
      ? info.WorkingSetSize : 0;
#else
  unsigned long resident = 0;
  auto *file = std::fopen("/proc/self/statm", "r");
  if (!file) return 0;
  const bool ok = std::fscanf(file, "%*lu %lu", &resident) == 1;
  std::fclose(file);
  const long page_size = sysconf(_SC_PAGESIZE);
  return ok && page_size > 0 ? resident * static_cast<uint64_t>(page_size) : 0;
#endif
}

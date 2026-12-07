cmake_minimum_required(VERSION 3.24)
project(ganymede_hermes LANGUAGES C CXX ASM)
if(NOT APPLE AND NOT CMAKE_SYSTEM_NAME STREQUAL "Linux" AND NOT MSVC)
  message(FATAL_ERROR "Supported hosts: macOS, Linux, and Windows with MSVC")
endif()
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

include(FetchContent)
# Hermes V1 stable line 260318099.0.0, pinned to an immutable commit.
FetchContent_Declare(hermes
  URL https://codeload.github.com/facebook/hermes/tar.gz/45f7a283d93e173d809c86772d3360f30b3aab32
  URL_HASH SHA256=a94221e76944ef6d78d97cdfcdcd94c1a07c9c28cc998680111fc0a109ad2270
  DOWNLOAD_EXTRACT_TIMESTAMP TRUE
)
set(HERMES_ENABLE_TEST_SUITE OFF CACHE BOOL "" FORCE)
set(HERMES_ENABLE_DEBUGGER OFF CACHE BOOL "" FORCE)
set(HERMES_BUILD_SHARED_JSI OFF CACHE BOOL "" FORCE)
set(HERMES_BUILD_APPLE_FRAMEWORK OFF CACHE BOOL "" FORCE)
FetchContent_MakeAvailable(hermes)
set_property(DIRECTORY "${hermes_SOURCE_DIR}" PROPERTY EXCLUDE_FROM_ALL TRUE)

add_library(ganymede_hermes STATIC bridge.cpp ../src/devtools/metrics.cpp)
target_link_libraries(ganymede_hermes PRIVATE hermesvm_a)
# Install only the archives Rust needs; do not build Hermes' test/tool suite.
set(rust_archives ganymede_hermes hermesvm_a jsi)
if(TARGET boost_context)
  list(APPEND rust_archives boost_context)
endif()
install(TARGETS ${rust_archives} ARCHIVE DESTINATION lib)

# Cargo links the static archives itself, so forward the system dependencies
# that CMake would otherwise add when linking a C++ executable.
set(cargo_links "")
foreach(archive IN LISTS rust_archives)
  string(APPEND cargo_links "cargo:rustc-link-lib=static=$<TARGET_FILE_BASE_NAME:${archive}>\n")
endforeach()
if(APPLE)
  string(APPEND cargo_links "cargo:rustc-link-lib=c++\ncargo:rustc-link-lib=framework=CoreFoundation\n")
elseif(MSVC)
  string(APPEND cargo_links "cargo:rustc-link-lib=winmm\ncargo:rustc-link-lib=psapi\ncargo:rustc-link-lib=dbghelp\n")
else()
  if("c++" IN_LIST CMAKE_CXX_IMPLICIT_LINK_LIBRARIES)
    string(APPEND cargo_links "cargo:rustc-link-lib=c++\n")
  else()
    string(APPEND cargo_links "cargo:rustc-link-lib=stdc++\n")
  endif()
  string(APPEND cargo_links "cargo:rustc-link-lib=dl\ncargo:rustc-link-lib=pthread\ncargo:rustc-link-lib=m\n")
endif()

# Use the ICU libraries found by this pinned Hermes version. On Windows this
# may be the Windows SDK's built-in ICU; on Linux these come from libicu-dev.
get_directory_property(hermes_icu DIRECTORY "${hermes_SOURCE_DIR}" DEFINITION ICU_LIBRARIES)
foreach(library IN LISTS hermes_icu)
  get_filename_component(name "${library}" NAME_WE)
  if(IS_ABSOLUTE "${library}")
    get_filename_component(directory "${library}" DIRECTORY)
    string(APPEND cargo_links "cargo:rustc-link-search=native=${directory}\n")
  endif()
  if(NOT MSVC)
    string(REGEX REPLACE "^lib" "" name "${name}")
  endif()
  string(APPEND cargo_links "cargo:rustc-link-lib=${name}\n")
endforeach()
file(GENERATE OUTPUT "${CMAKE_CURRENT_BINARY_DIR}/cargo-links-$<CONFIG>.txt" CONTENT "${cargo_links}")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/cargo-links-$<CONFIG>.txt" DESTINATION . RENAME cargo-links.txt)

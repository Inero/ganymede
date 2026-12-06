#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

missing=()
for tool in cmake ninja git cargo node; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    missing+=("$tool")
  fi
done
if (( ${#missing[@]} )); then
  printf 'Missing native build prerequisites: %s\n' "${missing[*]}" >&2
  if [[ "$(uname -s)" == Darwin ]]; then
    printf 'Install CMake and Ninja with: brew install cmake ninja\n' >&2
  else
    printf 'Install CMake, Ninja, Git and Rust using your system package manager or rustup.\n' >&2
  fi
  if ! command -v cargo >/dev/null 2>&1; then
    printf 'Install stable Rust from https://rustup.rs and ensure cargo is on PATH.\n' >&2
  fi
  exit 1
fi

if [[ "$(uname -s)" == Darwin ]] && ! xcrun metal --version >/dev/null 2>&1; then
  printf 'The native GPUI build requires Xcode and its Metal Toolchain.\n' >&2
  printf 'Install the Metal compiler with: xcodebuild -downloadComponent MetalToolchain\n' >&2
  exit 1
fi

mkdir -p vendor build
read -r hermes_tag hermes_revision < <(node -p 'const engine = require("./hermes-version.json"); [engine.tag, engine.revision].join(" ")')
if [[ ! -d vendor/hermes-v1/.git ]]; then
  git clone --depth 1 --branch "$hermes_tag" https://github.com/meta/hermes.git vendor/hermes-v1
fi
if [[ "$(git -C vendor/hermes-v1 rev-parse HEAD)" != "$hermes_revision" ]]; then
  printf 'This build requires %s at %s. Check vendor/hermes-v1 against hermes-version.json.\n' "$hermes_tag" "$hermes_revision" >&2
  exit 1
fi
cmake -S native -B build/native-v1 -G Ninja -DHERMES_SOURCE="$PWD/vendor/hermes-v1" -DCMAKE_BUILD_TYPE=Release
if [[ "${1:-}" == --runtime-only ]]; then
  cmake --build build/native-v1 --target desktop_bridge hermesc
else
  cmake --build build/native-v1 --target desktop_bridge hermesc shermes shermes_console
  cargo build --manifest-path host/Cargo.toml
fi
cp hermes-version.json build/native-v1/engine.json

#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "$(uname -s)" != Linux ]] || ! command -v dpkg-deb >/dev/null || ! command -v dpkg-shlibdeps >/dev/null; then
  echo 'Build on 64-bit Raspberry Pi OS or an ARM64 Debian environment with dpkg-dev installed.' >&2
  exit 1
fi
if [[ "$(dpkg --print-architecture)" != arm64 ]]; then
  echo 'This package targets Raspberry Pi OS arm64.' >&2
  exit 1
fi

node scripts/build.mjs
version=0.1.1
output="$PWD/dist/hermes-desktop_${version}_arm64.deb"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/debian" "$stage/pkg/DEBIAN"
install -Dm755 dist/hermes-desktop "$stage/pkg/usr/lib/hermes-desktop/hermes-desktop"
install -Dm755 scripts/desktop-launcher.sh "$stage/pkg/usr/bin/hermes-desktop"
cat > "$stage/debian/control" <<CONTROL
Source: hermes-desktop
Section: x11
Priority: optional
Maintainer: Hermes Desktop contributors

Package: hermes-desktop
Architecture: arm64
Description: Hermes and GPUI desktop demo
CONTROL
dependencies="$(cd "$stage" && dpkg-shlibdeps -O -e pkg/usr/lib/hermes-desktop/hermes-desktop)"
dependencies="${dependencies#shlibs:Depends=}"
cat > "$stage/pkg/DEBIAN/control" <<CONTROL
Package: hermes-desktop
Version: $version
Architecture: arm64
Section: x11
Priority: optional
Maintainer: Hermes Desktop contributors
Depends: $dependencies, libvulkan1, mesa-vulkan-drivers
Description: Hermes and GPUI desktop demo
 Native React counter and HTTP demo with embedded Hermes bytecode.
CONTROL
mkdir -p "$stage/pkg/usr/share/applications"
cat > "$stage/pkg/usr/share/applications/hermes-desktop.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Hermes Desktop
Exec=hermes-desktop
Terminal=false
Categories=Utility;
DESKTOP
dpkg-deb --root-owner-group --build "$stage/pkg" "$output"

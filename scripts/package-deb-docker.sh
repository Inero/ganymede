#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
release="${1:-bookworm}"
case "$release" in
  bookworm|trixie) ;;
  *) echo 'Usage: bun run package:deb:mac [bookworm|trixie]' >&2; exit 1 ;;
esac
docker buildx build --platform linux/arm64 \
  --file packaging/Dockerfile.pi \
  --build-arg "DEBIAN_RELEASE=$release" \
  --output "type=local,dest=dist/pi-$release" .

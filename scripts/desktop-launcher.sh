#!/bin/bash
set -eu

app=/usr/lib/hermes-desktop/hermes-desktop

# Keep explicit display choices (including SSH forwarding) and headless runs.
for arg in "$@"; do
  if [[ "$arg" == --headless ]]; then
    exec "$app" "$@"
  fi
done
if [[ -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ]]; then
  exec "$app" "$@"
fi

# Discover only this user's session; never assume UID 1000 or display :0.
uid="$(id -u)"
if [[ -z "${XDG_RUNTIME_DIR:-}" && -d "/run/user/$uid" && -O "/run/user/$uid" ]]; then
  export XDG_RUNTIME_DIR="/run/user/$uid"
fi

# The desktop normally publishes its environment to the user's service manager.
# Read specific values as data rather than evaluating shell code.
session_display=
session_wayland=
session_auth=
if [[ -n "${XDG_RUNTIME_DIR:-}" ]] && command -v systemctl >/dev/null; then
  while IFS='=' read -r key value; do
    case "$key" in
      DISPLAY) session_display="$value" ;;
      WAYLAND_DISPLAY) session_wayland="$value" ;;
      XAUTHORITY) session_auth="$value" ;;
    esac
  done < <(systemctl --user show-environment 2>/dev/null || true)
fi

if [[ -n "${XDG_RUNTIME_DIR:-}" ]]; then
  socket="$session_wayland"
  if [[ "$socket" != /* ]]; then socket="$XDG_RUNTIME_DIR/$socket"; fi
  if [[ -n "$session_wayland" && -S "$socket" && -O "$socket" ]]; then
    export WAYLAND_DISPLAY="$session_wayland"
    exec "$app" "$@"
  fi

  # Raspberry Pi desktops may not publish WAYLAND_DISPLAY to systemd.
  sockets=()
  for socket in "$XDG_RUNTIME_DIR"/wayland-*; do
    if [[ -S "$socket" && -O "$socket" ]]; then sockets+=("$socket"); fi
  done
  if [[ ${#sockets[@]} -eq 1 ]]; then
    export WAYLAND_DISPLAY="${sockets[0]##*/}"
    exec "$app" "$@"
  fi
fi

if [[ -n "$session_display" ]]; then
  export DISPLAY="$session_display"
  if [[ -z "${XAUTHORITY:-}" && -n "$session_auth" ]]; then
    export XAUTHORITY="$session_auth"
  fi
  exec "$app" "$@"
fi

cat >&2 <<'MESSAGE'
Hermes Desktop needs a graphical desktop session.
Log in to the desktop as this user, then open Hermes Desktop from the
applications menu or run hermes-desktop again. Over SSH, the window opens
on that computer's desktop. With multiple desktops, set WAYLAND_DISPLAY
or DISPLAY to select one. Use --headless to run without a window.
MESSAGE
exit 1

#!/usr/bin/env bash
set -euo pipefail
umask 077
app="$(realpath "${1:?actual published executable}")"
root="$(realpath "${2:?private test directory}")"
test "$(id -u)" != 0 && test -d "$root" && test ! -L "$root" && test "$(stat -c %u "$root")" = "$(id -u)"
test "$(ip -o link show | wc -l)" = 1 && test -z "$(ip -4 route show default)" && test -z "$(ip -6 route show default)"
h="$root/home"; mkdir -p "$h"/{config,data,cache,state,runtime,tmp};chmod 700 "$root" "$h/runtime"
script="$(cd -- "$(dirname -- "$0")" && pwd)"
env -i HOME="$h" XDG_CONFIG_HOME="$h/config" XDG_DATA_HOME="$h/data" XDG_CACHE_HOME="$h/cache" XDG_STATE_HOME="$h/state" XDG_RUNTIME_DIR="$h/runtime" TMPDIR="$h/tmp" PATH=/usr/bin:/bin LANG=C.UTF-8 LC_ALL=C.UTF-8 NO_AT_BRIDGE=0 GTK_A11Y=atspi APPIMAGE_EXTRACT_AND_RUN=1 XDG_SESSION_TYPE=wayland GDK_BACKEND=wayland WAYLAND_DISPLAY=wayland-freefall-test LIBGL_ALWAYS_SOFTWARE=1 FREEFALL_VERIFY_ROOT="$root" FREEFALL_VERIFY_APP="$app" dbus-run-session -- bash -c '
 set -euo pipefail
 test -n "$(find /usr/lib -type f -name headless-backend.so -print -quit)"
 weston --backend=headless --no-config --renderer=pixman --socket="$WAYLAND_DISPLAY" --idle-time=0 --width=1280 --height=1024 --log="$FREEFALL_VERIFY_ROOT/weston.log" &
 compositor=$!
 trap '\''kill "$compositor" 2>/dev/null || true; wait "$compositor" 2>/dev/null || true'\'' EXIT
 for i in $(seq 1 80); do test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" && break; kill -0 "$compositor"; sleep .1; done
 test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" && kill -0 "$compositor"
 /usr/bin/python3 "$1/verify-published-wayland.py"
 kill -0 "$compositor"
' _ "$script"

#!/usr/bin/env bash
set -euo pipefail
umask 077
test "$(id -u)" != 0
test "$(ip -o link show | wc -l)" = 1
test -z "$(ip -4 route show default)" && test -z "$(ip -6 route show default)"
root="$(mktemp -d "$1/ghost-native-XXXXXX")"
trap 'rm -rf -- "$root"' EXIT
exe="$(realpath "$2")"
test -f "$exe" && test -x "$exe"
mkdir -p "$root"/{config,data,cache,state,runtime,tmp}
chmod 700 "$root/runtime"
scripts="$(cd -- "$(dirname -- "$0")" && pwd)"
cd "$root"
env -i HOME="$root" XDG_CONFIG_HOME="$root/config" XDG_DATA_HOME="$root/data" XDG_CACHE_HOME="$root/cache" XDG_STATE_HOME="$root/state" XDG_RUNTIME_DIR="$root/runtime" TMPDIR="$root/tmp" PATH=/usr/bin:/bin LANG=C.UTF-8 LC_ALL=C.UTF-8 GDK_BACKEND=x11 XDG_SESSION_TYPE=x11 LIBGL_ALWAYS_SOFTWARE=1 RUST_BACKTRACE=1 FREEFALL_ISOLATED_GHOST_NATIVE_TEST=1 FREEFALL_REQUIRE_COMPOSITOR=1 FREEFALL_NATIVE_PAINT_PY="$scripts/verify_ghost_overlay.py" dbus-run-session -- xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp +extension Composite' bash "$scripts/verify-native-ghost-composited-inner.sh" "$exe"

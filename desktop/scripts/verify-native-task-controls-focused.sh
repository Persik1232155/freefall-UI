#!/usr/bin/env bash
set -euo pipefail
umask 077
test "$(id -u)" != 0
test "$(ip -o link show | wc -l)" = 1
test -z "$(ip -4 route show default)" && test -z "$(ip -6 route show default)"
root="$(mktemp -d "$1/ff-native-controls-XXXXXX")"
trap 'rm -rf -- "$root"' EXIT
exe="$(realpath "$2")"
script="$(realpath "$3")"
mkdir -p "$root/home"/{config,data,cache,state,runtime,tmp}
chmod 700 "$root/home/runtime"
cd "$root"
env -i HOME="$root/home" XDG_CONFIG_HOME="$root/home/config" XDG_DATA_HOME="$root/home/data" XDG_CACHE_HOME="$root/home/cache" XDG_STATE_HOME="$root/home/state" XDG_RUNTIME_DIR="$root/home/runtime" TMPDIR="$root/home/tmp" PATH=/usr/bin:/bin LANG=C.UTF-8 LC_ALL=C.UTF-8 GDK_BACKEND=x11 XDG_SESSION_TYPE=x11 LIBGL_ALWAYS_SOFTWARE=1 FREEFALL_VERIFY_ROOT="$root" dbus-run-session -- xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp' /usr/bin/python3 "$script" "$exe"

#!/usr/bin/env bash
set -euo pipefail
umask 077
app="$(realpath "${1:?actual AppImage}")"; legacy="$(realpath "${2:?verified 2.3 archive}")"; phase="${3:?mock or real}"; assets="${4:-}"
case "$phase" in mock|mock-action|real|real-click|real-folder) ;; *) exit 2 ;; esac
ghost="${FREEFALL_VERIFY_GHOST:-0}"; ghost_probe=""
if [[ "$ghost" = 1 ]]; then
    [[ "$phase" = mock-action ]]
    ghost_probe="$(realpath "${FREEFALL_GHOST_CAPTURE_PROBE:?verified native capture probe}")"
    test -f "$ghost_probe" && test -x "$ghost_probe"
fi
test "$(id -u)" != 0
test "$(ip -o link show | wc -l)" = 1
test -z "$(ip -4 route show default)" && test -z "$(ip -6 route show default)"
printf '%s  %s\n' 408f854b5fac7857a3b4df4e783d3a8b70f5cc8c7c3187aac09c5be0576c14ae "$legacy" | sha256sum --strict -c -
root="$(mktemp -d "${RUNNER_TEMP:-/tmp}/freefall-managed-XXXXXX")"
trap 'rm -rf -- "$root"' EXIT
h="$root/home"; mkdir -p "$h"/{config/opencode,data,cache,state,runtime,.local/bin,tmp} "$root/cli"
chmod 700 "$h/runtime"
tar -xzf "$legacy" -C "$root/cli" package/bin/opencode package/package.json
install -m755 "$root/cli/package/bin/opencode" "$h/.local/bin/opencode"
script="$(cd -- "$(dirname -- "$0")" && pwd)"
run=(/usr/bin/python3 "$script/verify-managed-gui.py" "$phase")
if [[ "$phase" = real || "$phase" = real-click || "$phase" = real-folder ]]; then
    assets="$(realpath "$assets")"
    run=(/usr/bin/python3 "$script/verify-real-server.py" "${run[@]}")
fi
env -i HOME="$h" XDG_CONFIG_HOME="$h/config" XDG_DATA_HOME="$h/data" XDG_CACHE_HOME="$h/cache" XDG_STATE_HOME="$h/state" XDG_RUNTIME_DIR="$h/runtime" TMPDIR="$h/tmp" PATH="$h/.local/bin:/usr/bin:/bin" LANG=C.UTF-8 LC_ALL=C.UTF-8 OPENCODE_CONFIG="$h/config/opencode/opencode.json" OPENCODE_DISABLE_MODELS_FETCH=1 OPENCODE_DISABLE_AUTOUPDATE=1 OPENCODE_DISABLE_EXTERNAL_PLUGINS=1 HTTP_PROXY=http://127.0.0.1:9 HTTPS_PROXY=http://127.0.0.1:9 ALL_PROXY=http://127.0.0.1:9 NO_PROXY=127.0.0.1,localhost APPIMAGE_EXTRACT_AND_RUN=1 XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1 FREEFALL_VERIFY_GHOST="$ghost" FREEFALL_GHOST_CAPTURE_PROBE="$ghost_probe" FREEFALL_VERIFY_ROOT="$root" FREEFALL_VERIFY_APP="$app" FREEFALL_VISION_ASSETS="$assets" dbus-run-session -- xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp' "${run[@]}"

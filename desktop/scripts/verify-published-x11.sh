#!/usr/bin/env bash
set -euo pipefail
umask 077
app="$(realpath "${1:?actual published executable}")"
phase="${2:?phase}"
root="$(realpath "${3:?isolated private directory}")"
archive="${4:--}"
[[ "$phase" = full || "$phase" = opencode || "$phase" = direct || "$phase" = candidate || "$phase" = ghost || "$phase" = launcher || "$phase" = openbox-launcher || "$phase" = real || "$phase" = arch-first || "$phase" = arch-reinstall ]]
test "$(id -u)" != 0 && test -d "$root" && test ! -L "$root" && test "$(stat -c %u "$root")" = "$(id -u)"
test "$(ip -o link show | wc -l)" = 1 && test -z "$(ip -4 route show default)" && test -z "$(ip -6 route show default)"
h="$root/home"; mkdir -p "$h"/{config/opencode,data,cache,state,runtime,.local/bin,tmp} "$root/cli"
chmod 700 "$root" "$h/runtime"
if [[ "$phase" = full || "$phase" = opencode ]]; then
  printf '%s  %s\n' fdde270813c51927d3b1344f91465c253b92141c476639b72048be7a4448a1ab "$archive" | sha256sum --strict -c -
  tar -xzf "$archive" -C "$root/cli" package/bin/opencode package/package.json
  install -m755 "$root/cli/package/bin/opencode" "$h/.local/bin/opencode"
fi
script="$(cd -- "$(dirname -- "$0")" && pwd)"
env -i HOME="$h" XDG_CONFIG_HOME="$h/config" XDG_DATA_HOME="$h/data" XDG_CACHE_HOME="$h/cache" XDG_STATE_HOME="$h/state" XDG_RUNTIME_DIR="$h/runtime" TMPDIR="$h/tmp" PATH="$h/.local/bin:/usr/bin:/bin" LANG=C.UTF-8 LC_ALL=C.UTF-8 NO_AT_BRIDGE=0 GTK_A11Y=atspi OPENCODE_CONFIG="$h/config/opencode/opencode.json" OPENCODE_DISABLE_MODELS_FETCH=1 OPENCODE_DISABLE_AUTOUPDATE=1 OPENCODE_DISABLE_EXTERNAL_PLUGINS=1 HTTP_PROXY=http://127.0.0.1:9 HTTPS_PROXY=http://127.0.0.1:9 ALL_PROXY=http://127.0.0.1:9 NO_PROXY=127.0.0.1,localhost APPIMAGE_EXTRACT_AND_RUN=1 XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1 FREEFALL_VERIFY_ROOT="$root" FREEFALL_VERIFY_APP="$app" FREEFALL_VERIFY_PHASE="$phase" FREEFALL_VISION_ASSETS="${FREEFALL_VISION_ASSETS:-}" dbus-run-session -- xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp +extension Composite' bash "$script/verify-desktop-gui-inner.sh" "$script"

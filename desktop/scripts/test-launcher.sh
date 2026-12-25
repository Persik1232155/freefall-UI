#!/usr/bin/env bash
set -euo pipefail
umask 077
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
tmp="$(mktemp -d)"
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/bin" "$tmp/fake-path" "$tmp/runtime" "$tmp/state"
cp "$here/freefall-desktop-launch" "$tmp/bin/"
printf '#!/bin/sh\nexit ${PREFLIGHT_RESULT:-0}\n' >"$tmp/bin/freefall-linux-preflight"
chmod +x "$tmp/bin/freefall-linux-preflight"
cat >"$tmp/fake-path/freefall-desktop" <<'MOCK'
#!/bin/sh
exit 99
MOCK
cat >"$tmp/bin/freefall-desktop" <<'MOCK'
#!/usr/bin/env bash
printf '%s\n' "${WEBKIT_DISABLE_DMABUF_RENDERER:-0}" >>"$MOCK_CALLS"
case "$MOCK_MODE" in
direct) exit 0 ;;
recover)
    if [[ "${WEBKIT_DISABLE_DMABUF_RENDERER:-0}" == 1 ]]; then exit 0; fi
    printf 'Error 71 (Protocol error) dispatching to Wayland display.\n' >&2
    exit 1 ;;
fail)
    if [[ "${WEBKIT_DISABLE_DMABUF_RENDERER:-0}" == 1 ]]; then
        printf 'renderer still failed; Bearer private-token-example\n' >&2
        exit 2
    fi
    printf 'Failed to create GBM buffer sk-syntheticSecret001\n' >&2
    exit 139 ;;
generic) printf 'library missing: example\n' >&2; exit 127 ;;
esac
MOCK
for helper in kdialog zenity notify-send; do printf '#!/bin/sh\nexit 0\n' >"$tmp/fake-path/$helper"; done
chmod +x "$tmp/bin/freefall-desktop" "$tmp/fake-path/"*
export PATH="$tmp/fake-path:$PATH" XDG_RUNTIME_DIR="$tmp/runtime" XDG_STATE_HOME="$tmp/state" MOCK_CALLS="$tmp/calls"
unset WAYLAND_DISPLAY DISPLAY WEBKIT_DISABLE_DMABUF_RENDERER
: >"$tmp/calls"
PREFLIGHT_RESULT=1 MOCK_MODE=direct "$tmp/bin/freefall-desktop-launch" && exit 1
test ! -s "$tmp/calls"
MOCK_MODE=direct "$tmp/bin/freefall-desktop-launch"
test "$(cat "$tmp/calls")" = 0
test ! -e "$tmp/state/freefall-desktop/startup.log"
: >"$tmp/calls"
MOCK_MODE=recover WAYLAND_DISPLAY=wayland-fixture "$tmp/bin/freefall-desktop-launch"
test "$(cat "$tmp/calls")" = $'0\n1'
test ! -e "$tmp/state/freefall-desktop/startup.log"
: >"$tmp/calls"
MOCK_MODE=fail WAYLAND_DISPLAY=wayland-fixture "$tmp/bin/freefall-desktop-launch" 2>"$tmp/error" && exit 1
test "$(cat "$tmp/calls")" = $'0\n1'
log="$tmp/state/freefall-desktop/startup.log"
test -f "$log"
test "$(stat -c %a "$log")" = 600
grep -q 'Initial attempt' "$log"
grep -q 'Renderer fallback' "$log"
! grep -q 'private-token-example\|sk-syntheticSecret001' "$log"
: >"$tmp/calls"
MOCK_MODE=generic "$tmp/bin/freefall-desktop-launch" 2>"$tmp/error" && exit 1
test "$(cat "$tmp/calls")" = 0
grep -q 'library missing' "$log"
echo 'Launcher: explicit sibling path, Wayland fallback, exit failure, bounded private diagnostic and key redaction passed.'

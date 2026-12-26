#!/usr/bin/env bash
set -euo pipefail
source="$1"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export NO_AT_BRIDGE=0 GTK_A11Y=atspi XDG_SESSION_TYPE=x11
unset WAYLAND_DISPLAY
export FREEFALL_X11_FRAME="$root/frame.jpg"
python=/usr/bin/python3
"$python" "$(dirname "$0")/verify-desktop-x11-fixture.py" "$root/a" 50 normal &
export FREEFALL_X11_FIXTURE_A_PID=$!
"$python" "$(dirname "$0")/verify-desktop-x11-fixture.py" "$root/b" 440 normal &
export FREEFALL_X11_FIXTURE_B_PID=$!
NO_AT_BRIDGE=1 GTK_A11Y=none "$python" "$(dirname "$0")/verify-desktop-x11-fixture.py" "$root/unknown" 840 unknown &
unknown=$!
trap 'kill "$FREEFALL_X11_FIXTURE_A_PID" "$FREEFALL_X11_FIXTURE_B_PID" "$unknown" 2>/dev/null || true; rm -rf "$root"' EXIT
for i in {1..100}; do test -f "$root/a" && test -f "$root/b" && test -f "$root/unknown" && break; sleep .1; done
sleep 2
cd "$source"
FREEFALL_MAX_WIDTH=1280 cargo test --manifest-path clients/Cargo.toml --locked -p freefall-linux --test desktop_x11_smoke -- --ignored --nocapture
for i in {1..30}; do test "$(cat "$root/a")" = 1 && test "$(cat "$root/b")" = 1 && break; sleep .1; done
test "$(cat "$root/a")" = 1 && test "$(cat "$root/b")" = 1 && test "$(cat "$root/unknown")" = 0
convert "$root/frame.jpg" -format '%[pixel:p{1000,190}]' info: | grep -Eq 'srgb\(0,0,0\)|gray\(0\)'
echo X11_DESKTOP_NATIVE_FIXTURE_COUNTERS_AND_UNKNOWN_MASK_PASS

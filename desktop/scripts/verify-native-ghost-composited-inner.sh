#!/usr/bin/env bash
set -euo pipefail
test "$(id -u)" != 0
test "${DISPLAY#:}" != "$DISPLAY"
test "${FREEFALL_REQUIRE_COMPOSITOR:-0}" = 1
test "$(ip -o link show | wc -l)" = 1
xcompmgr -n >"$TMPDIR/freefall-compositor.log" 2>&1 &
owner=$!
cleanup(){ kill "$owner" 2>/dev/null || true; wait "$owner" 2>/dev/null || true; }
trap cleanup EXIT
sleep .4
kill -0 "$owner"
"$1" ghost_cursor::native_lifecycle_fixture::actual_authenticated_hidden_webview_geometry --ignored --exact --nocapture
kill -0 "$owner"

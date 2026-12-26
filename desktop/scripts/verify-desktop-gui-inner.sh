#!/usr/bin/env bash
set -euo pipefail
if [[ "$FREEFALL_VERIFY_PHASE" = candidate || "$FREEFALL_VERIFY_PHASE" = ghost || "$FREEFALL_VERIFY_PHASE" = launcher || "$FREEFALL_VERIFY_PHASE" = openbox-launcher || "$FREEFALL_VERIFY_PHASE" = real ]]; then
 xcompmgr -n > "$TMPDIR/freefall-compositor.log" 2>&1 & compositor=$!
 trap 'kill "$compositor" 2>/dev/null || true; wait "$compositor" 2>/dev/null || true' EXIT
 sleep .4;kill -0 "$compositor"
fi
/usr/bin/python3 "$1/verify-published-x11.py"

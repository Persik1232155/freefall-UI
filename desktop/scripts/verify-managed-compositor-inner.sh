#!/usr/bin/env bash
set -euo pipefail
test "$(id -u)" != 0
test "${DISPLAY#:}" != "$DISPLAY"
test "$(ip -o link show | wc -l)" = 1
test -z "$(ip -4 route show default)" && test -z "$(ip -6 route show default)"
test "$(dpkg-query -W -f='${Version}' xcompmgr)" = 1.1.8-1
xcompmgr -n >"$TMPDIR/freefall-compositor.log" 2>&1 &
owner=$!
cleanup(){ kill "$owner" 2>/dev/null || true; wait "$owner" 2>/dev/null || true; }
trap cleanup EXIT
sleep .4
kill -0 "$owner"
/usr/bin/python3 - <<'PY'
import ctypes as C,time
x=C.CDLL('libX11.so.6');x.XOpenDisplay.argtypes=[C.c_char_p];x.XOpenDisplay.restype=C.c_void_p
x.XDefaultScreen.argtypes=[C.c_void_p];x.XDefaultScreen.restype=C.c_int
x.XInternAtom.argtypes=[C.c_void_p,C.c_char_p,C.c_int];x.XInternAtom.restype=C.c_ulong
x.XGetSelectionOwner.argtypes=[C.c_void_p,C.c_ulong];x.XGetSelectionOwner.restype=C.c_ulong
x.XCloseDisplay.argtypes=[C.c_void_p];x.XCloseDisplay.restype=C.c_int
d=x.XOpenDisplay(None);assert d
try:
 a=x.XInternAtom(d,('_NET_WM_CM_S'+str(x.XDefaultScreen(d))).encode(),1);assert a
 for _ in range(20):
  if x.XGetSelectionOwner(d,a):break
  time.sleep(.1)
 else:raise RuntimeError('No actual compositor selection owner on disposable Xvfb')
 print('Actual signed xcompmgr compositor selection owner confirmed on private Xvfb',flush=True)
finally:x.XCloseDisplay(d)
PY
"$@"
kill -0 "$owner"

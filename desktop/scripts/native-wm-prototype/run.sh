#!/usr/bin/env bash
set -euo pipefail
umask 077
root="$1"; upstream="$2"; scratch="$3"
export HOME="$scratch/home" XDG_CONFIG_HOME="$scratch/home/config" XDG_DATA_HOME="$scratch/home/data" XDG_CACHE_HOME="$scratch/home/cache" XDG_RUNTIME_DIR="$scratch/runtime"
mkdir -p "$HOME" "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
chmod 700 "$XDG_RUNTIME_DIR"
export NO_AT_BRIDGE=0 GTK_A11Y=atspi XDG_SESSION_TYPE=x11 GDK_BACKEND=x11
unset WAYLAND_DISPLAY
pids=()
cleanup(){ for p in "${pids[@]}"; do kill "$p" 2>/dev/null || true; done; wait || true; }
trap cleanup EXIT
openbox --config-file /etc/xdg/openbox/rc.xml > "$scratch/openbox.log" 2>&1 & pids+=("$!")
for i in $(seq 1 100); do if xprop -root _NET_SUPPORTING_WM_CHECK | grep -Eq 'window id # 0x[1-9a-f]'; then break; fi; sleep .1; done
xprop -root _NET_SUPPORTING_WM_CHECK | grep -Eq 'window id # 0x[1-9a-f]'
gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled '<true>' >/dev/null
/usr/bin/python3 "$root/wm_fixture.py" A "$scratch/a.json" 110 110 2060c0 > "$scratch/a.log" 2>&1 & pids+=("$!")
for i in $(seq 1 100); do test -s "$scratch/a.json" && break; sleep .1; done
test -s "$scratch/a.json"
/usr/bin/python3 "$root/wm_fixture.py" B "$scratch/b.json" 290 260 20c060 > "$scratch/b.log" 2>&1 & pids+=("$!")
for i in $(seq 1 100); do test -s "$scratch/b.json" && break; sleep .1; done
test -s "$scratch/b.json"
sleep 1
mapfile -t a < <(xdotool search --onlyvisible --name '^Native WM fixture A$')
mapfile -t b < <(xdotool search --onlyvisible --name '^Native WM fixture B$')
test "${#a[@]}" = 1 && test "${#b[@]}" = 1
xdotool windowmove "${a[0]}" 110 110
xdotool windowmove "${b[0]}" 290 260
sleep .3
xdotool windowactivate --sync "${b[0]}"
xdotool mousemove 1150 740
xwininfo -root -tree
xprop -root _NET_CLIENT_LIST_STACKING _NET_SUPPORTING_WM_CHECK
export FREEFALL_NATIVE_WM_FIXTURE=1 FREEFALL_WM_A="$scratch/a.json" FREEFALL_WM_B="$scratch/b.json" FREEFALL_WM_PROOF="$scratch"
cargo test --locked --offline --manifest-path "$upstream/clients/Cargo.toml" -p freefall-linux --test desktop_wm_native -- --ignored --nocapture
/usr/bin/python3 - "$scratch" <<'PY'
from PIL import Image
from pathlib import Path
import json,sys
p=Path(sys.argv[1])
im=Image.open(p/'frame.jpg').convert('RGB')
samples=json.loads((p/'samples.json').read_text())
rgb={k:im.getpixel(tuple(v)) for k,v in samples.items()}
assert all(max(rgb[k])<=15 for k in ('decoration','unknown')),rgb
assert rgb['a'][2]>140 and rgb['a'][0]<80 and rgb['b'][1]>140 and rgb['b'][0]<80,rgb
expected={'a': (32,96,192), 'b': (32,192,96)}
assert all(max(abs(actual-source) for actual,source in zip(rgb[k],expected[k]))<=15 for k in expected),rgb
assert [json.loads((p/f'{k}.json').read_text())['count'] for k in ('a','b')]==[1,1]
print('NATIVE_REPARENTED_WM_PIXEL_PASS',rgb,flush=True)
PY

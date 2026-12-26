#!/usr/bin/env bash
set -euo pipefail
umask 022
export LC_ALL=C

desktop="$(cd -- "$(dirname -- "$0")" && pwd)"
dir="$desktop/src-tauri/resources/core"
patch="$desktop/core-patches/upstream-no-time-limit.patch"
ghost_patch="$desktop/core-patches/upstream-ghost-client.patch"
fresh_patch="$desktop/core-patches/upstream-fresh-consent.patch"
scope_patch="$desktop/core-patches/upstream-desktop-background-server.patch"
expense_patch="$desktop/core-patches/upstream-desktop-expense.patch"
expense_sha=88078e5e31d55fee1c0f2d6ac4de7e243a257e8c6f49e116bd2538252ba6a842
scope_sha=8d4b00c810cff7f7771f58a5531f6ecd690dc393448143b09c824d57174bbc36
scope_manifest="$desktop/desktop-background-linux-candidate-upstream/manifest.json"
scope_manifest_sha=ce313d0ad09189b90ec5f8f0ab5bd80df9850d71135a6f2fdabbb4f73bdcdf8a
fresh_sha=b7e869a41530ac922804fed31ccd2cc0cdeedf76fac2e88301fe204f8ec5c1c8
ghost_sha=2603c509aa9976cc85dbe51ad4b0a7d631ebd11d6ac6a43132012ba0bb05f597
upstream=88520b21c6afdb85ad616d3486ca6cf988a40eeb
patch_sha=78e954c5a5ab084f900990597c459eeaf43274da5607acd8d3d4ad1dabe197d6
rust_version=1.101.0
name=Freefall-linux-x86_64.AppImage

test "$(uname -s)" = Linux && test "$(uname -m)" = x86_64
[[ "$(rustc --version)" == "rustc $rust_version "* ]]
[[ "$(cargo --version)" == "cargo $rust_version "* ]]
printf '%s  %s\n' "$patch_sha" "$patch" | sha256sum --strict -c -
printf '%s  %s\n' "$ghost_sha" "$ghost_patch" | sha256sum --strict -c -
printf '%s  %s\n' "$fresh_sha" "$fresh_patch" | sha256sum --strict -c -
mkdir -p "$dir"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
source="$work/source"
git -c advice.detachedHead=false clone --depth=1 --branch v0.3.1 https://github.com/walidboulanouar/freefall.git "$source"
test "$(git -C "$source" rev-parse HEAD)" = "$upstream"
test -z "$(git -C "$source" status --porcelain)"
git -C "$source" apply --check "$patch"
git -C "$source" apply "$patch"
git -C "$source" apply --check "$ghost_patch"
git -C "$source" apply "$ghost_patch"
git -C "$source" apply --check "$fresh_patch"
git -C "$source" apply "$fresh_patch"
printf '%s  %s\n' "$scope_sha" "$scope_patch" "$scope_manifest_sha" "$scope_manifest" | sha256sum --strict -c -
git -C "$source" apply --check "$scope_patch"
git -C "$source" apply "$scope_patch"
printf '%s  %s\n' "$expense_sha" "$expense_patch" | sha256sum --strict -c -
git -C "$source" apply --check "$expense_patch"
git -C "$source" apply "$expense_patch"
test_host_patch="$desktop/core-patches/upstream-desktop-background-test-host.patch"
test_host_sha=ea0fd32d67937536dcbf4985d81a137dacb96b0589f2290f978a1dcb03aa0ac5
printf '%s  %s\n' "$test_host_sha" "$test_host_patch" | sha256sum --strict -c -
git -C "$source" apply --check "$test_host_patch"
git -C "$source" apply "$test_host_patch"
python3 "$desktop/scripts/apply-linux-desktop-background.py" "$source"
git -C "$source" diff --check
git -C "$source" diff --exit-code -- clients/Cargo.lock
python3 - "$source" "$scope_manifest" "$patch" "$ghost_patch" "$fresh_patch" "$scope_patch" "$expense_patch" <<'PY2'
import json,subprocess,sys
root,manifest,*patches=sys.argv[1:]
allowed={line.split(chr(9),2)[2] for p in patches for line in subprocess.check_output(["git","-C",root,"apply","--numstat",p],text=True).splitlines()}
allowed |= set(json.load(open(manifest)))
changed=set(subprocess.check_output(["git","-C",root,"diff","--name-only","HEAD"],text=True).splitlines())|set(subprocess.check_output(["git","-C",root,"ls-files","--others","--exclude-standard"],text=True).splitlines())
assert changed==allowed, (changed,allowed)
PY2
cargo test --manifest-path "$source/clients/Cargo.toml" --locked -p freefall-client-core --lib runner::tests
cargo test --manifest-path "$source/clients/Cargo.toml" --locked -p freefall-client-core --lib ghost::tests
cargo test --manifest-path "$source/clients/Cargo.toml" --locked -p freefall-client-core --lib desktop_observation::coordinate_tests
cargo test --manifest-path "$source/clients/Cargo.toml" --locked -p freefall-client-core --lib consent::tests
if [[ "${FREEFALL_NATIVE_X11_FIXTURE:-}" == 1 ]]; then
  set +e
  timeout 180 xvfb-run -a -s "-screen 0 1280x800x24 +extension COMPOSITE +extension DAMAGE +extension X-Resource" dbus-run-session -- bash "$desktop/scripts/verify-desktop-x11.sh" "$source"
  rc=$?
  set -e
  printf '%s\n' "$rc" > "$RUNNER_TEMP/freefall-x11-fixture-result"
  echo "X11 native optional fixture exit=$rc"
fi
if [[ "${FREEFALL_NATIVE_WM_BUILD_FIXTURE:-}" == 1 ]]; then
  test "${FREEFALL_NATIVE_X11_FIXTURE:-}" = 1
  test "$(cat "$RUNNER_TEMP/freefall-x11-fixture-result")" = 0
  cargo test --locked --manifest-path "$source/clients/Cargo.toml" -p freefall-linux --lib --test desktop_wm_masks
  cargo test --locked --manifest-path "$source/clients/Cargo.toml" -p freefall-linux --test desktop_wm_native --no-run
  scratch="$work/wm-verify"
  mkdir -p "$scratch/home" "$scratch/runtime"
  chmod 700 "$scratch/runtime"
  timeout 240 env -i HOME="$scratch/home" XDG_RUNTIME_DIR="$scratch/runtime" PATH="$PATH" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_TOOLCHAIN="$rust_version" LANG=C.UTF-8 LC_ALL=C.UTF-8 dbus-run-session -- xvfb-run -a -s '-screen 0 1280x800x24 -nolisten tcp +extension Composite +extension RANDR +extension DAMAGE +extension X-Resource' bash "$desktop/scripts/native-wm-prototype/run.sh" "$desktop/scripts/native-wm-prototype" "$source" "$scratch" | tee "$RUNNER_TEMP/freefall-wm-fixture.log"
  python3 - "$RUNNER_TEMP/freefall-wm-fixture.log" "$RUNNER_TEMP/freefall-wm-fixture-result.json" <<'PY3'
import ast,json,pathlib,sys
log=pathlib.Path(sys.argv[1]).read_text().splitlines()
def one(prefix):
    found=[line.removeprefix(prefix) for line in log if line.startswith(prefix)]
    assert len(found)==1,(prefix,len(found))
    return found[0]
actions=json.loads(one('NATIVE_REPARENTED_WM_ACTIONS_PASS '))
assert actions['counts']==[1,1] and all(actions[k] is True for k in ('decoration_refused','focus_unchanged','pointer_unchanged','unknown_refused'))
pixels=ast.literal_eval(one('NATIVE_REPARENTED_WM_PIXEL_PASS '))
assert set(pixels)=={'a','b','decoration','unknown'}
assert all(max(pixels[k])<=15 for k in ('decoration','unknown'))
assert all(max(abs(a-b) for a,b in zip(pixels[k],v))<=15 for k,v in {'a':(32,96,192),'b':(32,192,96)}.items())
pathlib.Path(sys.argv[2]).write_text(json.dumps({'actualCoreOpenboxFixture':True,'actions':actions,'pixels':pixels},sort_keys=True)+'\n')
PY3
fi
(cd "$source" && bash clients/linux/packaging/build-appimage.sh)
artifact="$source/.scratch/appimage/Freefall-x86_64.AppImage"
appdir="$source/.scratch/appimage/Freefall.AppDir"
python="$appdir/python/bin/python3"
site="$appdir/python/lib/python3.12/site-packages"
"$python" -I -m pip install --disable-pip-version-check --no-cache-dir --no-compile --only-binary=:all: --target "$work/test-deps" pytest==9.2.0 iniconfig==2.3.1 packaging==26.4 pluggy==1.7.0 pygments==2.21.0
"$python" -I -B -c 'import importlib,pathlib,sys; site=pathlib.Path(sys.argv[1]).resolve(); modules=[importlib.import_module(n) for n in ("freefall.providers.expense","freefall.providers._http","freefall.providers.openai_responses","freefall.brain.loop","freefall.decide")]; assert all(pathlib.Path(m.__file__).resolve().is_relative_to(site) for m in modules)' "$site"
(cd "$source" && PYTHONDONTWRITEBYTECODE=1 PYTHONPATH="$work/test-deps:$site:$source/src" "$python" -m pytest -q tests/test_session_timeout.py tests/test_config_validation.py tests/test_takeover_recovery.py tests/test_desktop_scope.py tests/test_desktop_expense.py)
test -x "$artifact"
readelf -h "$appdir/usr/bin/freefall-linux" | grep -q 'Advanced Micro Devices X86-64'
runtime="$source/.scratch/appimage/cache/runtime-20251108-x86_64"
python3 - "$runtime" "$artifact" <<'PY2'
import pathlib, sys
runtime = pathlib.Path(sys.argv[1]).read_bytes()
with pathlib.Path(sys.argv[2]).open('rb') as f:
    assert f.read(11)[8:11] == b'AI\x02'
    f.seek(len(runtime))
    assert f.read(4) == b'hsqs'
PY2
unsquashfs -q -no-progress -o "$(stat -c %s "$runtime")" -d "$work/core-check" "$artifact"
cmp "$appdir/usr/bin/freefall-linux" "$work/core-check/usr/bin/freefall-linux"
cmp "$appdir/AppRun" "$work/core-check/AppRun"
for path in config.py server/session.py server/dispatch.py elements.py brain/prompt.py brain/loop.py cli.py decide/__init__.py providers/expense.py providers/_http.py providers/openai_responses.py; do
  cmp "$source/src/freefall/$path" "$work/core-check/python/lib/python3.12/site-packages/freefall/$path"
done
test -z "$(find "$work/core-check/python" -type d -name __pycache__ -print -quit)"
core_sha="$(sha256sum "$artifact" | cut -d' ' -f1)"
[[ "$core_sha" =~ ^[0-9a-f]{64}$ ]]
install -m755 "$artifact" "$work/$name"
printf '%s  %s\n' "$core_sha" "$name" > "$work/SHA256SUMS"
printf 'Core: Freefall v0.3.1+desktop-timer.1\nUpstream commit: %s\nTimer patch SHA-256: %s\nVisual client observer patch SHA-256: %s\nFresh desktop consent patch SHA-256: %s\nDesktopBackground server patch SHA-256: %s\nDesktopBackground Linux overlay manifest SHA-256: %s\nExpense accounting patch SHA-256: %s\nCore SHA-256: %s\nRust: %s\nCargo: %s\n' "$upstream" "$patch_sha" "$ghost_sha" "$fresh_sha" "$scope_sha" "$scope_manifest_sha" "$expense_sha" "$core_sha" "$(rustc --version)" "$(cargo --version)" > "$work/CORE-BUILD.txt"
(cd "$work" && sha256sum --strict -c SHA256SUMS)
install -m755 "$work/$name" "$dir/.core.image"
install -m644 "$work/SHA256SUMS" "$dir/.core.sums"
install -m644 "$work/CORE-BUILD.txt" "$dir/.core.provenance"
mv "$dir/.core.image" "$dir/$name"
mv "$dir/.core.sums" "$dir/SHA256SUMS"
mv "$dir/.core.provenance" "$dir/CORE-BUILD.txt"
cat "$dir/CORE-BUILD.txt"

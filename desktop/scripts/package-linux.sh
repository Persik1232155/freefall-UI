#!/usr/bin/env bash
set -euo pipefail
umask 022
export LC_ALL=C

desktop="$(cd -- "$(dirname -- "$0")/.." && pwd)"
out="${1:-"$desktop/dist"}"
mkdir -p "$out"
out="$(cd -- "$out" && pwd)"
test "$(uname -s)" = Linux && test "$(uname -m)" = x86_64
command -v cargo curl python3 sha256sum bsdtar zstd mksquashfs unsquashfs desktop-file-validate readelf ldd node >/dev/null

version="$(python3 - "$desktop/src-tauri" <<'PY'
import json, pathlib, re, sys, tomllib
p = pathlib.Path(sys.argv[1])
v = tomllib.loads((p / 'Cargo.toml').read_text())['package']['version']
lock = tomllib.loads((p / 'Cargo.lock').read_text())['package']
assert re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', v)
assert v == json.loads((p / 'tauri.conf.json').read_text())['version']
assert [x['version'] for x in lock if x['name'] == 'freefall-desktop'] == [v]
print(v)
PY
)"
revision="${FREEFALL_DESKTOP_PACKAGE_REVISION:-1}"
[[ "$revision" =~ ^[1-9][0-9]{0,2}$ ]]
suffix=""
if [[ "$revision" != 1 ]]; then suffix="-r$revision"; fi
archname="freefall-desktop-bin-$version-$revision-x86_64.pkg.tar.zst"
appname="Freefall-Desktop-$version-linux-x86_64$suffix.AppImage"
sumname="SHA256SUMS-desktop-$version$suffix.txt"
for name in "$archname" "$appname" "$sumname"; do
  test ! -e "$out/$name" || { echo "Refusing to overwrite $out/$name" >&2; exit 1; }
done

runtime_sha=617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46
runtime_license_sha=aa154fc9070614bbe7921f89db11efd1dba7a1f3a41685958110e2230f9c0ca1
core="$desktop/src-tauri/resources/core/Freefall-linux-x86_64.AppImage"
if [[ "$version" = 0.5.7 && "$revision" =~ ^[3456]$ && -n "${FREEFALL_VERIFIED_CORE_DIR:-}" ]]; then
  verified="$FREEFALL_VERIFIED_CORE_DIR"
  expected_core=7f882b6d494b1deb94100d986d611565279ed40193982435092ecd261c30af0c
  expected_patch=78e954c5a5ab084f900990597c459eeaf43274da5607acd8d3d4ad1dabe197d6
  printf '%s  %s\n' "$expected_patch" "$desktop/core-patches/upstream-no-time-limit.patch" | sha256sum --strict -c -
  printf '%s  %s\n' "$expected_core" "$verified/Freefall-linux-x86_64.AppImage" | sha256sum --strict -c -
  cmp <(printf '%s  Freefall-linux-x86_64.AppImage\n' "$expected_core") "$verified/SHA256SUMS"
  grep -Fxq 'Upstream commit: 88520b21c6afdb85ad616d3486ca6cf988a40eeb' "$verified/CORE-BUILD.txt"
  grep -Fxq "Timer patch SHA-256: $expected_patch" "$verified/CORE-BUILD.txt"
  grep -Fxq "Core SHA-256: $expected_core" "$verified/CORE-BUILD.txt"
  install -Dm755 "$verified/Freefall-linux-x86_64.AppImage" "$core"
  install -Dm644 "$verified/SHA256SUMS" "$(dirname "$core")/SHA256SUMS"
  install -Dm644 "$verified/CORE-BUILD.txt" "$(dirname "$core")/CORE-BUILD.txt"
else
  bash "$desktop/fetch-core.sh"
fi
core_sha="$(awk '{print $1}' "$desktop/src-tauri/resources/core/SHA256SUMS")"
[[ "$core_sha" =~ ^[0-9a-f]{64}$ ]]
printf '%s  %s\n' "$core_sha" "$core" | sha256sum --strict -c -
test -x "$core"

tmp="$(mktemp -d)"
trap 'rm -rf -- "$tmp"' EXIT
curl_args=(--fail --location --proto '=https' --tlsv1.2 --retry 2)
curl "${curl_args[@]}" -o "$tmp/runtime" 'https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64'
printf '%s  %s\n' "$runtime_sha" "$tmp/runtime" | sha256sum -c -
curl "${curl_args[@]}" -o "$tmp/LICENSE-AppImage-runtime" 'https://raw.githubusercontent.com/AppImage/type2-runtime/main/LICENSE'
printf '%s  %s\n' "$runtime_license_sha" "$tmp/LICENSE-AppImage-runtime" | sha256sum -c -

export FREEFALL_OPENCODE_MANIFEST="$tmp/opencode-companion.manifest"
bash "$desktop/scripts/prepare-opencode-companion.sh" "$FREEFALL_OPENCODE_MANIFEST"
companion="$desktop/src-tauri/resources/opencode-companion"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-"$desktop/src-tauri/target"}"
mkdir -p "$CARGO_TARGET_DIR"
export CARGO_TARGET_DIR="$(cd -- "$CARGO_TARGET_DIR" && pwd)"
cd "$desktop/src-tauri"
find ../ui -type f -print0 | sort -z | xargs -0 sha256sum > "$tmp/ui.sha256"
bash "$desktop/scripts/test-preflight.sh"
bash "$desktop/scripts/test-launcher.sh"
cargo test --release --locked --features tauri/custom-protocol
cargo build --release --locked --features tauri/custom-protocol
sha256sum -c "$tmp/ui.sha256"
binary="$CARGO_TARGET_DIR/release/freefall-desktop"
test -x "$binary"
readelf -h "$binary" | grep -q 'Advanced Micro Devices X86-64'
readelf --version-info "$binary" > "$tmp/elf-versions"
glibc_required="$(sed -nE 's/.*Name: GLIBC_([0-9.]+).*/\1/p' "$tmp/elf-versions" | sort -V | tail -1)"
test -n "$glibc_required"
test "$(printf '%s\n' "$glibc_required" 2.39 | sort -V | tail -1)" = 2.39 || {
  echo "Build requires glibc $glibc_required; use Ubuntu 24.04 or compatible environment to maintain 2.39 baseline" >&2
  exit 1
}
ldd "$binary" > "$tmp/ldd"
if grep -q 'not found' "$tmp/ldd"; then cat "$tmp/ldd" >&2; exit 1; fi

stage="$tmp/stage"
resource="$stage/usr/lib/Freefall Desktop"
license="$stage/usr/share/licenses/freefall-desktop"
install -Dm755 "$binary" "$stage/usr/bin/freefall-desktop"
install -Dm755 "$desktop/scripts/freefall-desktop-launch" "$stage/usr/bin/freefall-desktop-launch"
install -Dm755 "$desktop/scripts/freefall-linux-preflight" "$stage/usr/bin/freefall-linux-preflight"
install -Dm755 "$core" "$resource/resources/core/Freefall-linux-x86_64.AppImage"
cp -a "$companion" "$resource/resources/opencode-companion"
install -Dm644 "$desktop/src-tauri/resources/core/SHA256SUMS" "$resource/resources/core/SHA256SUMS"
install -Dm644 "$desktop/src-tauri/resources/core/CORE-BUILD.txt" "$resource/resources/core/CORE-BUILD.txt"
install -Dm644 "$desktop/src-tauri/resources/core/CORE-BUILD.txt" "$license/CORE-BUILD.txt"
install -Dm644 "$desktop/LICENSE-UPSTREAM" "$resource/_up_/LICENSE-UPSTREAM"
install -Dm644 "$desktop/LICENSE-UPSTREAM" "$license/LICENSE-UPSTREAM"
install -Dm644 "$desktop/LICENSE-OPENCODE" "$resource/_up_/LICENSE-OPENCODE"
install -Dm644 "$desktop/LICENSE-OPENCODE" "$license/LICENSE-OPENCODE"
install -Dm644 "$desktop/LICENSE" "$license/LICENSE"
install -Dm644 "$desktop/THIRD_PARTY_NOTICES.md" "$license/THIRD_PARTY_NOTICES.md"
install -Dm644 "$desktop/ui/vendor/NOTICE.txt" "$license/GSAP-NOTICE.txt"
install -Dm644 "$desktop/ui/fonts/DM-Sans-LICENSE.txt" "$license/DM-Sans-LICENSE.txt"
install -Dm644 "$desktop/ui/fonts/Lora-LICENSE.txt" "$license/Lora-LICENSE.txt"
install -Dm644 "$desktop/ui/fonts/Inter-LICENSE.txt" "$license/Inter-LICENSE.txt"
install -Dm644 "$desktop/ui/brands/NOTICE.txt" "$license/Provider-brand-notice.txt"
install -Dm644 "$desktop/ui/brands/LobeIcons-LICENSE.txt" "$license/LobeIcons-LICENSE.txt"

for size in 32 128 256; do
  install -Dm644 "$desktop/src-tauri/icons/${size}x${size}.png" "$stage/usr/share/icons/hicolor/${size}x${size}/apps/freefall-desktop.png"
done
mkdir -p "$stage/usr/share/applications"
cat > "$stage/usr/share/applications/freefall-desktop.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Freefall Desktop
Comment=Desktop workspace for Freefall
Exec=/usr/bin/freefall-desktop-launch
TryExec=/usr/bin/freefall-desktop-launch
Icon=freefall-desktop
StartupWMClass=freefall-desktop
Terminal=false
Categories=Utility;
DESKTOP
desktop-file-validate "$stage/usr/share/applications/freefall-desktop.desktop"

mark_bundle() {
  python3 - "$1" "$2" <<'PY'
import pathlib, sys
p = pathlib.Path(sys.argv[1])
data = p.read_bytes()
old = b'__TAURI_BUNDLE_TYPE_VAR_UNK'
new = b'__TAURI_BUNDLE_TYPE_VAR_' + sys.argv[2].encode()
assert len(old) == len(new)
count = data.count(old)
if count == 1:
    p.write_bytes(data.replace(old, new, 1))
elif count > 1:
    raise SystemExit('Unexpected number of Tauri bundle markers')
else:
    print('No retained Tauri bundle marker; resource lookup uses executable path.')
PY
}

verify_tree() {
  local root="$1" unpacked_core="$1/usr/lib/Freefall Desktop/resources/core/Freefall-linux-x86_64.AppImage"
  test -x "$unpacked_core"
  python3 "$desktop/scripts/verify-opencode-companion.py" "$root/usr/lib/Freefall Desktop/resources/opencode-companion" "$FREEFALL_OPENCODE_MANIFEST"
  manifest_first="$(head -n1 "$FREEFALL_OPENCODE_MANIFEST")"
  grep -aFq "$manifest_first" "$root/usr/bin/freefall-desktop"
  printf '%s  %s\n' "$core_sha" "$unpacked_core" | sha256sum --strict -c -
  cmp "$desktop/src-tauri/resources/core/SHA256SUMS" "$root/usr/lib/Freefall Desktop/resources/core/SHA256SUMS"
  cmp "$desktop/src-tauri/resources/core/CORE-BUILD.txt" "$root/usr/lib/Freefall Desktop/resources/core/CORE-BUILD.txt"
  grep -aFq "$core_sha" "$root/usr/bin/freefall-desktop"
  cmp "$desktop/LICENSE-UPSTREAM" "$root/usr/lib/Freefall Desktop/_up_/LICENSE-UPSTREAM"
  cmp "$desktop/LICENSE-OPENCODE" "$root/usr/lib/Freefall Desktop/_up_/LICENSE-OPENCODE"
  test -x "$root/usr/bin/freefall-desktop"
  test -x "$root/usr/bin/freefall-desktop-launch"
  bash -n "$root/usr/bin/freefall-desktop-launch"
  cmp "$desktop/scripts/freefall-desktop-launch" "$root/usr/bin/freefall-desktop-launch"
  test -x "$root/usr/bin/freefall-linux-preflight"
  bash -n "$root/usr/bin/freefall-linux-preflight"
  cmp "$desktop/scripts/freefall-linux-preflight" "$root/usr/bin/freefall-linux-preflight"
  desktop-file-validate "$root/usr/share/applications/freefall-desktop.desktop"
  ldd "$root/usr/bin/freefall-desktop" > "$tmp/ldd-package"
  if grep -q 'not found' "$tmp/ldd-package"; then cat "$tmp/ldd-package" >&2; exit 1; fi
  node - "$desktop/ui" "$CARGO_TARGET_DIR/release" "$root/usr/bin/freefall-desktop" <<'JS'
const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const [ui, target, binary] = process.argv.slice(2);
const walk = p => fs.readdirSync(p, {withFileTypes: true}).flatMap(x => x.isDirectory() ? walk(path.join(p,x.name)) : [path.join(p,x.name)]);
const elf = fs.readFileSync(binary);
const candidates = walk(target).filter(p => p.includes(path.sep + 'tauri-codegen-assets' + path.sep));
const payloads = new Map();
const hash = data => crypto.createHash('sha256').update(data).digest('hex');
for (const p of candidates) {
  const packed = fs.readFileSync(p);
  if (!packed.length || !elf.includes(packed)) continue;
  let data;
  try { data = zlib.brotliDecompressSync(packed); } catch { data = packed; }
  payloads.set(hash(data), data);
}
for (const p of walk(ui)) {
  const data = fs.readFileSync(p);
  const rel = path.relative(ui,p);
  if (!payloads.has(hash(data))) {
    assert(p.endsWith('.html'), 'Missing exact embedded asset ' + rel);
    const refs = Array.from(data.toString('utf8').matchAll(/(?:src|href)="([^"]+\.(?:js|css))"/g), m => m[1]);
    assert(refs.length > 0 && Array.from(payloads.values()).some(v => {
      const t = v.toString('utf8');
      return /<html/i.test(t) && refs.every(r => t.includes(r));
    }), 'Missing transformed HTML ' + rel);
  }
  assert(elf.includes(Buffer.from(rel)), 'Missing embedded asset key ' + rel);
}
console.log('Verified embedded UI assets, vendor JavaScript and both HTML entry points.');
JS
}

arch="$tmp/arch"
mkdir "$arch"
cp -a "$stage/usr" "$arch/"
mark_bundle "$arch/usr/bin/freefall-desktop" PAC
size="$(du -sb "$arch/usr" | awk '{print $1}')"
cat > "$arch/.PKGINFO" <<PKGINFO
pkgname = freefall-desktop-bin
pkgbase = freefall-desktop-bin
pkgver = $version-$revision
pkgdesc = Desktop workspace for the original Freefall assistant
builddate = $(date +%s)
packager = Freefall Desktop release build
size = $size
arch = x86_64
license = custom:MITNC-1.0
license = MIT
license = Apache-2.0
license = ISC
license = BSD-3-Clause
license = custom:GSAP
license = OFL-1.1
license = CC0-1.0
depend = bash
depend = libpipewire
depend = libayatana-appindicator
depend = webkit2gtk-4.1
depend = gtk3
provides = freefall-desktop
conflict = freefall-desktop
PKGINFO
(
  cd "$arch"
  bsdtar -czf .MTREE --uid 0 --gid 0 --format mtree --options '!all,use-set,type,uid,gid,mode,time,size,md5,sha256,link' .PKGINFO usr
  tar --format=gnu --numeric-owner --owner=0 --group=0 -cf - .PKGINFO .MTREE usr | zstd -T2 -8 -q -o "$tmp/$archname"
)
zstd -tq "$tmp/$archname"
mkdir "$tmp/arch-check"
tar --zstd --no-same-owner -xf "$tmp/$archname" -C "$tmp/arch-check"
grep -Fx "pkgver = $version-$revision" "$tmp/arch-check/.PKGINFO"
gzip -t "$tmp/arch-check/.MTREE"
verify_tree "$tmp/arch-check"
grep -Fx 'Name=Freefall Desktop' "$tmp/arch-check/usr/share/applications/freefall-desktop.desktop"
grep -Fx 'Exec=/usr/bin/freefall-desktop-launch' "$tmp/arch-check/usr/share/applications/freefall-desktop.desktop"

appdir="$tmp/Freefall-Desktop.AppDir"
mkdir "$appdir"
cp -a "$stage/usr" "$appdir/"
mark_bundle "$appdir/usr/bin/freefall-desktop" APP
sed -i -e 's@^Exec=/usr/bin/freefall-desktop-launch$@Exec=freefall-desktop-launch@' -e '/^TryExec=/d' "$appdir/usr/share/applications/freefall-desktop.desktop"
install -m644 "$tmp/LICENSE-AppImage-runtime" "$appdir/usr/share/licenses/freefall-desktop/LICENSE-AppImage-runtime"
printf '%s\n' '#!/bin/sh' 'set -eu' 'exec "${APPDIR}/usr/bin/freefall-desktop-launch" "$@"' > "$appdir/AppRun"
chmod 755 "$appdir/AppRun"
ln -s 'usr/share/applications/freefall-desktop.desktop' "$appdir/freefall-desktop.desktop"
ln -s 'usr/share/icons/hicolor/256x256/apps/freefall-desktop.png' "$appdir/freefall-desktop.png"
ln -s 'freefall-desktop.png' "$appdir/.DirIcon"
desktop-file-validate "$appdir/freefall-desktop.desktop"
mksquashfs "$appdir" "$tmp/app.squashfs" -noappend -all-root -comp gzip -processors 2
cat "$tmp/runtime" "$tmp/app.squashfs" > "$tmp/$appname"
chmod 755 "$tmp/$appname"
python3 - "$tmp/$appname" "$tmp/runtime" <<'PY'
import pathlib, struct, sys
runtime = pathlib.Path(sys.argv[2]).read_bytes()
assert runtime[8:11] == b'AI\x02'
assert len(runtime) == struct.unpack_from('<Q', runtime, 40)[0] + struct.unpack_from('<H', runtime, 58)[0] * struct.unpack_from('<H', runtime, 60)[0]
with pathlib.Path(sys.argv[1]).open('rb') as f:
    assert f.read(len(runtime)) == runtime
    assert f.read(4) == b'hsqs'
PY
unsquashfs -q -no-progress -o "$(stat -c %s "$tmp/runtime")" -d "$tmp/app-check" "$tmp/$appname"
verify_tree "$tmp/app-check"
test -x "$tmp/app-check/AppRun"
grep -F '/usr/bin/freefall-desktop-launch' "$tmp/app-check/AppRun"

(
  cd "$tmp"
  sha256sum "$appname" "$archname" > "$sumname"
  sha256sum -c "$sumname"
)
install -m755 "$tmp/$appname" "$out/$appname"
install -m644 "$tmp/$archname" "$out/$archname"
install -m644 "$tmp/$sumname" "$out/$sumname"
echo "Verified Linux x86-64 packages: $out"

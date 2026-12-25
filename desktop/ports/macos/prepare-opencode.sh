#!/usr/bin/env bash
set -euo pipefail
umask 022
export LC_ALL=C
[[ "$(uname -s)" = Darwin && "$(uname -m)" = arm64 ]]
desktop="$(cd -- "$(dirname -- "$0")/../.." && pwd -P)"
source_dir="$desktop/opencode-companion-source"
manifest="${1:?Supply output manifest outside resources}"
resource="$desktop/src-tauri/resources/opencode-companion"
[[ ! -e "$resource" && ! -e "$manifest" ]]
python3_bin="$(command -v python3)"
"$python3_bin" -c 'import sys;assert sys.version_info>=(3,11)'
work="$(mktemp -d /private/tmp/freefall-opencode-macos.XXXXXX)"
trap 'rm -rf -- "$work"' EXIT
export HOME="$work/home" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state" TMPDIR="$work/tmp"
mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$TMPDIR"
: > "$work/user.npmrc"; : > "$work/global.npmrc"
export NPM_CONFIG_USERCONFIG="$work/user.npmrc" NPM_CONFIG_GLOBALCONFIG="$work/global.npmrc" NPM_CONFIG_CACHE="$work/npm-cache" NPM_CONFIG_REGISTRY=https://registry.npmjs.org NPM_CONFIG_IGNORE_SCRIPTS=true
unset NODE_OPTIONS NODE_PATH
curl_args=(--fail --location --proto '=https' --tlsv1.2 --retry 2)
curl "${curl_args[@]}" -o "$work/node.tar.gz" 'https://nodejs.org/dist/v24.24.0/node-v24.24.0-darwin-arm64.tar.gz'
printf '%s  %s\n' a729e07b7a04780eaf657544ab0a6d6c25a64a06f835cbc4caf50d9fe4126e14 "$work/node.tar.gz" | shasum -a 256 -c -
tar -xzf "$work/node.tar.gz" -C "$work"
export PATH="$work/node-v24.24.0-darwin-arm64/bin:$(dirname "$python3_bin"):/usr/bin:/bin:/usr/sbin:/sbin"
test "$(node --version)" = v24.24.0
test "$(npm --version)" = 11.21.3
root="$work/opencode-companion"
mkdir -p "$root/runtime"
install -m755 "$work/node-v24.24.0-darwin-arm64/bin/node" "$root/runtime/node"
install -m644 "$work/node-v24.24.0-darwin-arm64/LICENSE" "$root/runtime/LICENSE-Node.js"
cp "$source_dir/"{companion.mjs,service-companion.mjs,portable-profile.mjs,package.json,package-lock.json,LICENSE-OpenCode,platform-manifest.json,README.md,audit.json} "$root/"
(cd "$root" && npm ci --ignore-scripts --no-audit --no-fund --omit=optional && npm audit --omit=dev --omit=optional --json > "$work/current-audit.json")
node -e 'const a=require(process.argv[1]);if(a.metadata?.vulnerabilities?.total!==0)process.exit(1);' "$work/current-audit.json"
(cd "$root" && node - <<'JS'
const fs=require('node:fs');const path=require('node:path');
const audit=JSON.parse(fs.readFileSync('audit.json'));if(audit.metadata?.vulnerabilities?.total!==0)throw new Error('Production audit not clean');
const lock=JSON.parse(fs.readFileSync('package-lock.json'));const manifest=[];
for(const [p,info] of Object.entries(lock.packages)){if(!p)continue;const dir=path.resolve(p);const pkg=JSON.parse(fs.readFileSync(path.join(dir,'package.json')));let licenses=fs.readdirSync(dir).filter(x=>/^(licen[cs]e|copying|notice)([._-]|$)/i.test(x));if(!licenses.length){if(pkg.name.startsWith('@opencode/')){fs.copyFileSync('LICENSE-OpenCode',path.join(dir,'LICENSE'));licenses=['LICENSE'];}else if(pkg.name.startsWith('@aws-sdk/')){fs.copyFileSync('node_modules/@aws-sdk/credential-providers/LICENSE',path.join(dir,'LICENSE'));licenses=['LICENSE'];}else if(pkg.name==='data-uri-to-buffer'){licenses=['README.md'];}else throw new Error('Missing license: '+pkg.name);}manifest.push({name:pkg.name,version:pkg.version,license:pkg.license,integrity:info.integrity,path:p,licenseFiles:licenses.map(x=>p+'/'+x)});}
fs.writeFileSync('third-party-manifest.json',JSON.stringify(manifest,null,2)+'\n');
JS
)
fetch_cli(){
 local version="$1" expected="$2"
 curl "${curl_args[@]}" -o "$work/cli-$version.tgz" "https://registry.npmjs.org/@opencode/cli-darwin-arm64/-/cli-darwin-arm64-$version.tgz"
 node -e 'const fs=require("node:fs"),c=require("node:crypto");const f=fs.createReadStream(process.argv[1]),h=c.createHash("sha512");f.on("data",b=>h.update(b));f.on("end",()=>{if(h.digest("base64")!==process.argv[2])process.exit(1)});' "$work/cli-$version.tgz" "$expected"
}
fetch_cli 2.6.7 'mgAUxpX7mVpQRyMUaEFw2/bZI6GiVSr56aCCEShJGHRB+AYIG9bZhj/+v4VCITClBbUVKxu8PV1Q6F2tWAYtHw=='
fetch_cli 2.3.0 'ey2HOWX2DK2YJrKta5a+pcvIlkiCyJJsN7NjkJZPsVg9TDXpQWE1OJLWVFqjxZcWNtaMjvKYlrlCY6g8Z2Lb+A=='
fetch_cli 2.4.5 'cmA4auFTAzS6XkN5An08OChETyUbUN9GJsPoEbWczwvMWCyykkJkWyZMxH0OAlWdMie8Ct51ZDn6Z5sn0xSNIA=='
printf '%s  %s\n' bf2b1383856fdc248da80b46602680db66fd9f6dc65dc72b74f397792b5daddd "$work/cli-2.6.7.tgz" | shasum -a 256 -c -
mkdir "$work/portable-cli"
tar -xzf "$work/cli-2.6.7.tgz" -C "$work/portable-cli" package/bin/opencode package/package.json
node -e 'const p=require(process.argv[1]);if(p.name!=="@opencode/cli-darwin-arm64"||p.version!=="2.6.7"||p.license!=="MIT")process.exit(1)' "$work/portable-cli/package/package.json"
test "$(stat -f %z "$work/portable-cli/package/bin/opencode")" = 234697600
printf '%s  %s\n' c9590fb67689521185e5f7d640c34ac40a7bde4a4cd5bc11aefb5c73d78e2edc "$work/portable-cli/package/bin/opencode" | shasum -a 256 -c -
install -m755 "$work/portable-cli/package/bin/opencode" "$root/runtime/opencode"
for bin in "$root/runtime/node" "$root/runtime/opencode"; do
 test "$(lipo -archs "$bin")" = arm64
 codesign --verify --strict "$bin"
done
printf '%s  %s\n' bdb6a4700339529918b5bd1006742fde679a5db48fc43d3e4f5ff5a570308e7b "$root/service-companion.mjs" | shasum -a 256 -c -
printf '%s  %s\n' fefd849b131f4b3371299c7e871b4dcbd908086e8ddad8399bbc1912282b61f7 "$root/portable-profile.mjs" | shasum -a 256 -c -
python3 - "$root" "$work/manifest" <<'PY'
import hashlib,pathlib,stat,sys
root=pathlib.Path(sys.argv[1]);rows=[]
for p in sorted(root.rglob('*')):
 m=p.lstat().st_mode
 assert not stat.S_ISLNK(m) and not m&0o6022
 if stat.S_ISDIR(m):continue
 assert stat.S_ISREG(m)
 with p.open('rb') as f: rows.append(f'{hashlib.file_digest(f,"sha256").hexdigest()}  {p.relative_to(root).as_posix()}')
pathlib.Path(sys.argv[2]).write_text('\n'.join(rows)+'\n')
PY
python3 "$desktop/scripts/verify-opencode-companion.py" "$root" "$work/manifest"
bash "$desktop/ports/macos/test-opencode-fixtures.sh" "$root" "$work/cli-2.3.0.tgz" "$work/cli-2.4.5.tgz" "$work/cli-2.6.7.tgz"
mkdir -p "$(dirname "$resource")" "$(dirname "$manifest")"
mv "$root" "$resource"
install -m644 "$work/manifest" "$manifest"
python3 "$desktop/scripts/verify-opencode-companion.py" "$resource" "$manifest"

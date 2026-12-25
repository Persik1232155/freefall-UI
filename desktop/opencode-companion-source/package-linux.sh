#!/usr/bin/env bash
set -euo pipefail
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
node_archive="$(realpath "${1:?Supply official Node linux-x64 archive}")"
output="$(realpath -m "${2:?Supply output tar.xz path}")"
test "$(sha256sum "$node_archive" | cut -d' ' -f1)" = e18f625c59096773a08eabc889e41a9b44a265478ca3ad36441b66f8216dde17
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"
tar -xJf "$node_archive" node-v24.24.0-linux-x64/bin/node node-v24.24.0-linux-x64/LICENSE
mkdir -p opencode-companion/runtime
cp node-v24.24.0-linux-x64/bin/node opencode-companion/runtime/node
cp node-v24.24.0-linux-x64/LICENSE opencode-companion/runtime/LICENSE-Node.js
cp "$script_dir/"{companion.mjs,package.json,package-lock.json,LICENSE-OpenCode,platform-manifest.json,README.md} opencode-companion/
cd opencode-companion
npm ci --offline --ignore-scripts --no-audit --no-fund --omit=optional
cp "$script_dir/audit.json" audit.json
node - <<'JS'
const fs=require('node:fs');const path=require('node:path');
const audit=JSON.parse(fs.readFileSync('audit.json'));if(audit.metadata?.vulnerabilities?.total!==0)throw new Error('Production audit not clean');
const lock=JSON.parse(fs.readFileSync('package-lock.json'));const manifest=[];
for(const [p,info] of Object.entries(lock.packages)){if(!p)continue;const dir=path.resolve(p);const pkg=JSON.parse(fs.readFileSync(path.join(dir,'package.json')));let licenses=fs.readdirSync(dir).filter(x=>/^(licen[cs]e|copying|notice)([._-]|$)/i.test(x));if(!licenses.length){if(pkg.name.startsWith('@opencode/')){fs.copyFileSync('LICENSE-OpenCode',path.join(dir,'LICENSE'));licenses=['LICENSE'];}else if(pkg.name.startsWith('@aws-sdk/')){fs.copyFileSync('node_modules/@aws-sdk/credential-providers/LICENSE',path.join(dir,'LICENSE'));licenses=['LICENSE'];}else if(pkg.name==='data-uri-to-buffer'){licenses=['README.md'];}else throw new Error('Missing license: '+pkg.name);}manifest.push({name:pkg.name,version:pkg.version,license:pkg.license,integrity:info.integrity,path:p,licenseFiles:licenses.map(x=>p+'/'+x)});}
fs.writeFileSync('third-party-manifest.json',JSON.stringify(manifest,null,2)+'\n');
JS
find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS
sha256sum -c SHA256SUMS >/dev/null
./runtime/node --version
cd ..
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -cJf "$output" opencode-companion
sha256sum "$output"
du -h "$output"

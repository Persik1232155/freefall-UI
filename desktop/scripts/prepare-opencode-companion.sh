#!/usr/bin/env bash
set -euo pipefail
umask 022
export LC_ALL=C
[[ "$(uname -s)" = Linux && "$(uname -m)" = x86_64 ]]
desktop="$(cd -- "$(dirname -- "$0")/.." && pwd)"
source_dir="$desktop/opencode-companion-source"
manifest="$(realpath -m "${1:?Supply output manifest outside resources}")"
resource="$desktop/src-tauri/resources/opencode-companion"
[[ ! -e "$resource" && ! -e "$manifest" ]]
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
export HOME="$work/home" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state"
mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME"
: > "$work/user.npmrc"
: > "$work/global.npmrc"
export NPM_CONFIG_USERCONFIG="$work/user.npmrc" NPM_CONFIG_GLOBALCONFIG="$work/global.npmrc" NPM_CONFIG_CACHE="$work/npm-cache" NPM_CONFIG_REGISTRY=https://registry.npmjs.org NPM_CONFIG_IGNORE_SCRIPTS=true
unset NODE_OPTIONS NODE_PATH
curl_args=(--fail --location --proto '=https' --tlsv1.2 --retry 2)
curl "${curl_args[@]}" -o "$work/node.tar.xz" 'https://nodejs.org/dist/v24.24.0/node-v24.24.0-linux-x64.tar.xz'
printf '%s  %s\n' e18f625c59096773a08eabc889e41a9b44a265478ca3ad36441b66f8216dde17 "$work/node.tar.xz" | sha256sum --strict -c -
tar -xJf "$work/node.tar.xz" -C "$work"
export PATH="$work/node-v24.24.0-linux-x64/bin:/usr/bin:/bin"
test "$(node --version)" = v24.24.0
test "$(npm --version)" = 11.21.3
for dir in production v245 v267; do
  mkdir "$work/$dir"
  if [[ "$dir" = production ]]; then from="$source_dir"; else from="$source_dir/fixtures/$dir"; fi
  cp "$from/"{package.json,package-lock.json} "$work/$dir/"
  (cd "$work/$dir" && npm ci --ignore-scripts --no-audit --no-fund --omit=optional)
done
(cd "$work/production" && npm audit --omit=dev --omit=optional --json > "$work/current-audit.json")
node -e 'const a=require(process.argv[1]);if(a.metadata?.vulnerabilities?.total!==0)process.exit(1);' "$work/current-audit.json"
bash "$source_dir/package-linux.sh" "$work/node.tar.xz" "$work/companion.tar.xz"
mkdir "$work/extracted"
tar -xJf "$work/companion.tar.xz" -C "$work/extracted"
root="$work/extracted/opencode-companion"
printf '%s  %s\n' 98e92c95e370fec376bc87197af738e48c0e1ce8ad9e4440217a2a35938eed7b "$root/SHA256SUMS" | sha256sum --strict -c -
(cd "$root" && sha256sum --strict -c SHA256SUMS >/dev/null)
sed 's|  \./|  |' "$root/SHA256SUMS" > "$work/manifest"
rm "$root/SHA256SUMS"
printf '%s  %s\n' bdb6a4700339529918b5bd1006742fde679a5db48fc43d3e4f5ff5a570308e7b "$source_dir/service-companion.mjs" | sha256sum --strict -c -
install -m644 "$source_dir/service-companion.mjs" "$root/service-companion.mjs"
printf '%s  %s\n' bdb6a4700339529918b5bd1006742fde679a5db48fc43d3e4f5ff5a570308e7b service-companion.mjs >> "$work/manifest"
curl "${curl_args[@]}" -o "$work/cli267.tgz" 'https://registry.npmjs.org/@opencode/cli-linux-x64/-/cli-linux-x64-2.6.7.tgz'
printf '%s  %s\n' fdde270813c51927d3b1344f91465c253b92141c476639b72048be7a4448a1ab "$work/cli267.tgz" | sha256sum --strict -c -
mkdir "$work/portable-cli"
tar -xzf "$work/cli267.tgz" -C "$work/portable-cli" package/bin/opencode package/package.json
node -e 'const p=require(process.argv[1]);if(p.name!=="@opencode/cli-linux-x64"||p.version!=="2.6.7"||p.license!=="MIT")process.exit(1)' "$work/portable-cli/package/package.json"
test "$(stat -c %s "$work/portable-cli/package/bin/opencode")" = 271288496
printf '%s  %s\n' e92f7128630d206bd32ae5a8e9adfed106b1c97082ffdc591e742ae6a396d34f "$work/portable-cli/package/bin/opencode" | sha256sum --strict -c -
install -m755 "$work/portable-cli/package/bin/opencode" "$root/runtime/opencode"
printf '%s  %s\n' e92f7128630d206bd32ae5a8e9adfed106b1c97082ffdc591e742ae6a396d34f runtime/opencode >> "$work/manifest"
printf '%s  %s\n' bcd5f4bd91213505b52d0f727152e78fda68b12e9de8b83de313f1912395dca5 "$source_dir/portable-profile.mjs" | sha256sum --strict -c -
install -m644 "$source_dir/portable-profile.mjs" "$root/portable-profile.mjs"
printf '%s  %s\n' bcd5f4bd91213505b52d0f727152e78fda68b12e9de8b83de313f1912395dca5 portable-profile.mjs >> "$work/manifest"
node "$source_dir/service-companion-test.mjs"
python3 "$desktop/scripts/verify-opencode-companion.py" "$root" "$work/manifest"
cp -a "$root" "$work/test-resource"
cp "$source_dir/"{test.mjs,run-cli-fixtures.sh} "$work/test-resource/"
cp -a "$source_dir/fixtures" "$work/test-resource/"
curl "${curl_args[@]}" -o "$work/cli245.tgz" 'https://registry.npmjs.org/@opencode/cli-linux-x64/-/cli-linux-x64-2.4.5.tgz'
PATH="$work/test-resource/runtime:$PATH" bash "$work/test-resource/run-cli-fixtures.sh" "$work/cli245.tgz" "$work/cli267.tgz"
PATH="$work/test-resource/runtime:$PATH" bash "$source_dir/run-service-fixtures.sh" "$work/cli245.tgz" "$work/cli267.tgz"
curl "${curl_args[@]}" -o "$work/cli230.tgz" 'https://registry.npmjs.org/@opencode/cli-linux-x64/-/cli-linux-x64-2.3.0.tgz'
PATH="$work/test-resource/runtime:$PATH" bash "$source_dir/run-portable-fixtures.sh" "$work/cli230.tgz" "$work/cli267.tgz"
mkdir -p "$(dirname "$resource")" "$(dirname "$manifest")"
mv "$root" "$resource"
install -m644 "$work/manifest" "$manifest"
python3 "$desktop/scripts/verify-opencode-companion.py" "$resource" "$manifest"

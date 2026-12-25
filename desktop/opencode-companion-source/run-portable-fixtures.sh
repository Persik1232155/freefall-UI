#!/usr/bin/env bash
set -euo pipefail
source_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
archive230="$(realpath "${1:?Supply official 2.3.0 CLI npm archive}")"
archive267="$(realpath "${2:?Supply official 2.6.7 CLI npm archive}")"
printf '%s  %s\n' 408f854b5fac7857a3b4df4e783d3a8b70f5cc8c7c3187aac09c5be0576c14ae "$archive230" | sha256sum --strict -c -
printf '%s  %s\n' fdde270813c51927d3b1344f91465c253b92141c476639b72048be7a4448a1ab "$archive267" | sha256sum --strict -c -
work="$(mktemp -d)"
chmod 700 "$work"
trap 'rm -rf -- "$work"' EXIT
cp "$source_dir/portable-profile.mjs" "$work/"
cp "$source_dir/fixtures/portable/"{portable-profile-actual-test.mjs,portable-profile-inline-env-test.mjs,portable-profile-env-reference-test.mjs,portable-profile-pipe-test.mjs,cli-transient-230-negative-test.mjs} "$work/"
cp "$source_dir/fixtures/service/loopback-only.c" "$work/"
mkdir -p "$work/cli" "$work/cli230"
tar -xzf "$archive230" -C "$work/cli230" package/bin/opencode package/package.json
tar -xzf "$archive267" -C "$work/cli" package/bin/opencode package/package.json
cd "$work"
cc -shared -fPIC -o loopback-only.so loopback-only.c -ldl
timeout 120 node cli-transient-230-negative-test.mjs custom-gateway
timeout 180 node portable-profile-actual-test.mjs
timeout 180 node portable-profile-inline-env-test.mjs inline
timeout 180 node portable-profile-inline-env-test.mjs env
timeout 180 node portable-profile-env-reference-test.mjs env
timeout 180 node portable-profile-pipe-test.mjs

#!/usr/bin/env bash
set -euo pipefail
source_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
archive245="$(realpath "${1:?Supply official 2.4.5 CLI npm archive}")"
archive267="$(realpath "${2:?Supply official 2.6.7 CLI npm archive}")"
printf '%s  %s\n' b8267b620dc96ff1b093c25a601226e315c346b9eb9a5ab0a8be5849ac871c7e "$archive245" | sha256sum --strict -c -
printf '%s  %s\n' fdde270813c51927d3b1344f91465c253b92141c476639b72048be7a4448a1ab "$archive267" | sha256sum --strict -c -
work="$(mktemp -d)"
chmod 700 "$work"
trap 'rm -rf -- "$work"' EXIT
cp "$source_dir/service-companion.mjs" "$work/"
cp "$source_dir/fixtures/service/"{loopback-only.c,cli-transient-attestation-test.mjs,cli-transient-245-negative-test.mjs,service-companion-actual-fixture.mjs} "$work/"
mkdir -p "$work/cli" "$work/cli245"
tar -xzf "$archive245" -C "$work/cli245" package/bin/opencode package/package.json
tar -xzf "$archive267" -C "$work/cli" package/bin/opencode package/package.json
cd "$work"
cc -shared -fPIC -o loopback-only.so loopback-only.c -ldl
timeout 120 node cli-transient-attestation-test.mjs google-vertex
timeout 120 node cli-transient-245-negative-test.mjs google-vertex
timeout 120 node service-companion-actual-fixture.mjs google-vertex
timeout 120 node service-companion-actual-fixture.mjs custom-gateway

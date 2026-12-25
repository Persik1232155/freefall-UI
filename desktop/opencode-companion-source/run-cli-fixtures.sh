#!/usr/bin/env bash
set -euo pipefail
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
archive245="$(realpath "${1:?Supply official 2.4.5 CLI npm archive}")"
archive267="$(realpath "${2:?Supply official 2.6.7 CLI npm archive}")"
work="$(mktemp -d)"
chmod 700 "$work"
trap 'rm -rf "$work"' EXIT
for version in v245 v267; do
 if [ "$version" = v245 ]; then archive="$archive245"; expected=b8267b620dc96ff1b093c25a601226e315c346b9eb9a5ab0a8be5849ac871c7e; else archive="$archive267"; expected=fdde270813c51927d3b1344f91465c253b92141c476639b72048be7a4448a1ab; fi
 test "$(sha256sum "$archive" | cut -d' ' -f1)" = "$expected"
 mkdir -p "$work/$version/home/"{config,data,cache,state} "$work/$version/seeder"
 tar -xzf "$archive" -C "$work/$version" package/bin/opencode package/package.json
 cp "$script_dir/fixtures/$version/"{package.json,package-lock.json,seed-cli-fixture.mjs} "$work/$version/seeder/"
 (cd "$work/$version/seeder"; npm ci --offline --ignore-scripts --no-audit --no-fund --omit=optional)
 (
  cd "$work/$version/home"
  timeout 20 env -i HOME="$PWD" XDG_CONFIG_HOME="$PWD/config" XDG_DATA_HOME="$PWD/data" XDG_CACHE_HOME="$PWD/cache" XDG_STATE_HOME="$PWD/state" PATH=/usr/bin:/bin "../package/bin/opencode" auth list --standalone --log-level none
  test "$(stat -c %a data/opencode/opencode.db)" = 600
  cp data/opencode/opencode.db data/opencode/seeded.db
  env -i HOME="$PWD" XDG_CONFIG_HOME="$PWD/config" XDG_DATA_HOME="$PWD/data" XDG_CACHE_HOME="$PWD/cache" XDG_STATE_HOME="$PWD/state" PATH="$(dirname "$(which node)"):/usr/bin:/bin" node ../seeder/seed-cli-fixture.mjs "$PWD/data/opencode/seeded.db"
 )
 node "$script_dir/test.mjs" --seeded-db "$work/$version/home/data/opencode/seeded.db"
 if [ "$version" = v245 ]; then
  for provider in openai-compatible openai/chat groq cerebras togetherai fireworks moonshot moonshot/chat baseten openrouter deepinfra digitalocean; do
   node "$script_dir/test.mjs" --seeded-db "$work/$version/home/data/opencode/seeded.db" "@opencode/ai/providers/$provider"
  done
 fi
done

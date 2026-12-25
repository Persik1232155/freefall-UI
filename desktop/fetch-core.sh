#!/usr/bin/env sh
set -eu
cd "$(dirname "$0")"
dir=src-tauri/resources/core
target="$dir/Freefall-linux-x86_64.AppImage"
expected=9d714061fb3cb787a58a54334ef540fcc6ecc954c8d513412edadee6ec584aa7
mkdir -p "$dir"
if [ -f "$target" ]; then
  printf '%s  %s\n' "$expected" "$target" | sha256sum -c -
  exit 0
fi
temp="$(mktemp "$dir/.core.XXXXXX")"
trap 'rm -f "$temp"' EXIT HUP INT TERM
curl --fail --location --proto '=https' --tlsv1.2 --retry 2 -o "$temp" 'https://github.com/walidboulanouar/freefall/releases/download/v0.3.1/Freefall-linux-x86_64.AppImage'
printf '%s  %s\n' "$expected" "$temp" | sha256sum -c -
chmod 755 "$temp"
mv "$temp" "$target"

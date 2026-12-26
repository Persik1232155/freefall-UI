#!/usr/bin/env bash
set -euo pipefail
umask 077
appimage="$(realpath "${1:?Supply verified built AppImage}")"
cli_archive="$(realpath "${2:?Supply official OpenCode 2.6.7 Linux x64 npm archive}")"
proof_out="$(realpath -m "${3:?Supply synthetic screenshot output directory}")"
script_dir="$(cd -- "$(dirname -- "$0")" && pwd)"
fixture_source="$(realpath "${4:-$script_dir/../opencode-companion-source/fixtures/service}")"
for tool in bwrap Xvfb xvfb-run xdotool import tesseract python3 dbus-run-session xauth cc sha256sum ip; do command -v "$tool" >/dev/null || { echo "Missing packaged GUI smoke prerequisite: $tool" >&2; exit 1; }; done
test "$(id -u)" != 0 || { echo "Packaged GUI smoke must not run as root" >&2; exit 1; }
printf '%s  %s\n' fdde270813c51927d3b1344f91465c253b92141c476639b72048be7a4448a1ab "$cli_archive" | sha256sum --strict -c -
test -x "$appimage"
mkdir -p "$proof_out"
work="$(mktemp -d "${FREEFALL_SMOKE_WORK_ROOT:-$PWD}/.freefall-native-smoke.XXXXXXXX")"
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/home/.local/bin" "$work/home/config/opencode" "$work/home/"{data,cache,state,runtime} "$work/proof" "$work/cli" "$work/fixture"
chmod 700 "$work/home/runtime"
cp "$appimage" "$work/Freefall.AppImage"
chmod 755 "$work/Freefall.AppImage"
cp "$script_dir/test-packaged-opencode-gui.py" "$work/"
cp "$fixture_source/"{loopback-only.c,service-companion-actual-fixture.mjs} "$work/fixture/"
tar -xzf "$cli_archive" -C "$work/cli" package/bin/opencode package/package.json
install -m755 "$work/cli/package/bin/opencode" "$work/home/.local/bin/opencode"
cmp "$work/cli/package/bin/opencode" "$work/home/.local/bin/opencode"
args=(--unshare-all --die-with-parent --new-session --ro-bind /usr /usr --ro-bind /bin /bin --ro-bind /lib /lib --ro-bind-try /lib64 /lib64 --proc /proc --dev /dev --tmpfs /tmp --dir /etc --bind "$work" /work --chdir /work --clearenv --setenv HOME /work/home --setenv XDG_CONFIG_HOME /work/home/config --setenv XDG_DATA_HOME /work/home/data --setenv XDG_CACHE_HOME /work/home/cache --setenv XDG_STATE_HOME /work/home/state --setenv XDG_RUNTIME_DIR /work/home/runtime --setenv PATH /work/home/.local/bin:/usr/bin:/bin --setenv LANG C.UTF-8 --setenv LC_ALL C.UTF-8 --setenv OPENCODE_CONFIG /work/home/config/opencode/opencode.json --setenv OPENCODE_DISABLE_AUTOUPDATE 1 --setenv OPENCODE_DISABLE_MODELS_FETCH 1 --setenv OPENCODE_DISABLE_EXTERNAL_PLUGINS 1 --setenv HTTP_PROXY http://127.0.0.1:9 --setenv HTTPS_PROXY http://127.0.0.1:9 --setenv ALL_PROXY http://127.0.0.1:9 --setenv NO_PROXY 127.0.0.1,localhost --setenv APPIMAGE_EXTRACT_AND_RUN 1 --setenv XDG_SESSION_TYPE x11 --setenv GDK_BACKEND x11 --setenv LIBGL_ALWAYS_SOFTWARE 1)
if [[ "${FREEFALL_SMOKE_PREISOLATED_NET:-0}" == 1 ]]; then
  mapfile -t links < <(ip -o link show | awk -F': ' '{print $2}')
  test "${#links[@]}" -eq 1 && test "${links[0]}" = lo || { echo "Refusing pre-isolated smoke network: interface other than loopback" >&2; exit 1; }
  test -z "$(ip -4 route show default)" && test -z "$(ip -6 route show default)" || { echo "Refusing pre-isolated smoke network: external default route" >&2; exit 1; }
  args+=(--share-net)
fi
for path in /etc/os-release /etc/passwd /etc/group /etc/nsswitch.conf /etc/ld.so.cache /etc/localtime /etc/machine-id /etc/fonts /etc/gtk-3.0 /etc/dbus-1 /etc/mime.types /etc/X11 /etc/ssl/certs; do if [[ -e "$path" ]]; then args+=(--ro-bind "$path" "$path"); fi; done
if [[ -d /var/lib/dbus && -f /var/lib/dbus/machine-id ]]; then args+=(--dir /var --dir /var/lib --dir /var/lib/dbus --ro-bind /var/lib/dbus/machine-id /var/lib/dbus/machine-id); fi
status=0
if [[ "${FREEFALL_SMOKE_CI_PRIVATE:-0}" == 1 ]]; then
  [[ "${GITHUB_ACTIONS:-}" == true && "${FREEFALL_SMOKE_PREISOLATED_NET:-}" == 1 ]] || { echo "CI-only smoke requires GitHub Actions and a verified pre-isolated network namespace." >&2; exit 1; }
  mkdir -p "$work/tmp"
  chmod 700 "$work/tmp"
  env -i HOME="$work/home" XDG_CONFIG_HOME="$work/home/config" XDG_DATA_HOME="$work/home/data" XDG_CACHE_HOME="$work/home/cache" XDG_STATE_HOME="$work/home/state" XDG_RUNTIME_DIR="$work/home/runtime" TMPDIR="$work/tmp" FREEFALL_SMOKE_ROOT="$work" PATH="$work/home/.local/bin:/usr/bin:/bin" LANG=C.UTF-8 LC_ALL=C.UTF-8 OPENCODE_CONFIG="$work/home/config/opencode/opencode.json" OPENCODE_DISABLE_AUTOUPDATE=1 OPENCODE_DISABLE_MODELS_FETCH=1 OPENCODE_DISABLE_EXTERNAL_PLUGINS=1 HTTP_PROXY=http://127.0.0.1:9 HTTPS_PROXY=http://127.0.0.1:9 ALL_PROXY=http://127.0.0.1:9 NO_PROXY=127.0.0.1,localhost APPIMAGE_EXTRACT_AND_RUN=1 XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1 /usr/bin/dbus-run-session -- /usr/bin/xvfb-run -a -s '-screen 0 1440x960x24 -nolisten tcp' /usr/bin/python3 "$work/test-packaged-opencode-gui.py" || status=$?
else
  bwrap "${args[@]}" /usr/bin/dbus-run-session -- /usr/bin/xvfb-run -a -s '-screen 0 1440x960x24 -nolisten tcp' /usr/bin/python3 /work/test-packaged-opencode-gui.py || status=$?
fi
find "$work/proof" -maxdepth 1 -type f \( -name '*.png' -o -name '*.txt' \) -exec cp -- {} "$proof_out/" \;
if (( status != 0 )); then echo "Packaged native GUI smoke failed; see synthetic-only proof images." >&2; exit "$status"; fi
printf 'PASS actual AppImage GUI + packaged helper synthetic inference; private HOME, Xvfb, loopback-only namespace.\n' | tee "$proof_out/result.txt"

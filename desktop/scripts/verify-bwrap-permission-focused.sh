#!/usr/bin/env bash
set -euo pipefail
umask 077
test "$(id -u)" != 0
test "$(ip -o link show | wc -l)" = 1
test -z "$(ip -4 route show default)" && test -z "$(ip -6 route show default)"
root="$(mktemp -d "$1/ff-folder-probe-XXXXXX")"
trap 'rm -rf -- "$root"' EXIT
script="$(realpath "$2")"
set +e
bwrap --die-with-parent --new-session --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib64 /lib64 --dev /dev --proc /proc --tmpfs /tmp -- /usr/bin/true 2>"$root/bwrap.err"
code=$?
set -e
if ((code!=0)); then
  python3 - "$root/bwrap.err" "$code" <<'PY'
import pathlib,sys
s=pathlib.Path(sys.argv[1]).read_text().lower()
signatures=['creating new namespace failed','no permissions to create new namespace','permission denied','operation not permitted','mount','app armor','apparmor','no such file','failed to make']
print('Actual confined minimal bwrap probe exit='+sys.argv[2]+'; exact static signatures='+repr([x for x in signatures if x in s]))
for p in ('/proc/sys/kernel/unprivileged_userns_clone','/proc/sys/kernel/apparmor_restrict_unprivileged_userns'):
 f=pathlib.Path(p)
 if f.is_file() and f.read_text().strip() in ('0','1'):print(f.name+'='+f.read_text().strip())
PY
  echo 'BLOCKED: required confined namespace denied; no policy modification or unsandboxed fallback'
  exit 1
fi
echo 'Actual minimal confined bwrap isolated process passed; proceeding with actual synthetic GTK file manager'
mkdir -p "$root/home"/{config,data,cache,state,runtime,tmp}
chmod 700 "$root/home/runtime"
cd "$root"
env -i HOME="$root/home" XDG_CONFIG_HOME="$root/home/config" XDG_DATA_HOME="$root/home/data" XDG_CACHE_HOME="$root/home/cache" XDG_STATE_HOME="$root/home/state" XDG_RUNTIME_DIR="$root/home/runtime" TMPDIR="$root/home/tmp" PATH=/usr/bin:/bin LANG=C.UTF-8 LC_ALL=C.UTF-8 GDK_BACKEND=x11 XDG_SESSION_TYPE=x11 FREEFALL_VERIFY_ROOT="$root" dbus-run-session -- xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp' /usr/bin/python3 "$script"

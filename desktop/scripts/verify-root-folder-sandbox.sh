#!/usr/bin/env bash
set -euo pipefail
umask 077
test "$(id -u)" = 0
uid="$1";gid="$2";user="$3";temp="$4";source="$5"
[[ "$uid" =~ ^[0-9]+$ && "$gid" =~ ^[0-9]+$ ]] && test "$uid" != 0 && test "$gid" != 0
test "$(id -u "$user")" = "$uid" && test "$(id -g "$user")" = "$gid"
test "$(ps -eo pid= | wc -l)" -lt 12
mount --make-rprivate /
mount -t tmpfs -o mode=1777,nosuid,nodev tmpfs /tmp
ip link set lo up
test "$(ip -o link show | wc -l)" = 1
test -z "$(ip -4 route show default)" && test -z "$(ip -6 route show default)"
work="$(mktemp -d "$temp/ff-root-folder-XXXXXX")";chmod 755 "$work"
sandbox="$work/sandbox";mkdir "$sandbox";chmod 755 "$sandbox"
xp=;dp=;gp=
cleanup(){
  for p in "$gp" "$dp" "$xp";do if [[ -n "$p" ]];then kill "$p" 2>/dev/null || true;wait "$p" 2>/dev/null || true;fi;done
  if umount -R "$sandbox" 2>/dev/null;then rm -rf -- "$work";else echo "Cleanup: sandbox unmount not confirmed; namespace teardown will release mounts";fi
}
trap cleanup EXIT
mkdir "$work/home" "$work/fixture" "$work/runtime";chown "$uid:$gid" "$work/home" "$work/fixture" "$work/runtime";chmod 700 "$work/home" "$work/fixture" "$work/runtime"
mount -t tmpfs -o mode=755,nosuid,nodev tmpfs "$sandbox"
mkdir -p "$sandbox"/{usr,etc,dev,proc,tmp,run,home/qa,workspace}
chmod 755 "$sandbox"/{usr,etc,dev,proc,run,home}
mount --rbind /usr "$sandbox/usr";mount -o remount,bind,ro,nosuid,nodev "$sandbox/usr"
test "$(findmnt -Rno OPTIONS "$sandbox/usr" | wc -l)" = 1
findmnt -no OPTIONS "$sandbox/usr" | tr ',' '\n' | grep -Fx ro
for name in bin sbin lib lib64;do if [[ -d "/usr/$name" ]];then ln -s "usr/$name" "$sandbox/$name";fi;done
for p in fonts ld.so.cache passwd group localtime mime.types xdg gtk-3.0;do
  if [[ -e "/etc/$p" ]];then
    if [[ -d "/etc/$p" ]];then mkdir -p "$sandbox/etc/$p";else touch "$sandbox/etc/$p";fi
    mount --bind "/etc/$p" "$sandbox/etc/$p";mount -o remount,bind,ro,nosuid,nodev "$sandbox/etc/$p"
  fi
done
for dev in null zero urandom random;do touch "$sandbox/dev/$dev";mount --bind "/dev/$dev" "$sandbox/dev/$dev";done
mkdir "$sandbox/dev/shm";mount -t tmpfs -o mode=1777,nosuid,nodev,noexec tmpfs "$sandbox/dev/shm"
mount -t proc -o ro,nosuid,nodev,noexec proc "$sandbox/proc"
mount -t tmpfs -o mode=1777,nosuid,nodev,noexec tmpfs "$sandbox/tmp"
mount --bind "$work/home" "$sandbox/home/qa";mount --bind "$work/fixture" "$sandbox/workspace"
mkdir -p "$work/home"/{config,data,cache,state,runtime};chown -R "$uid:$gid" "$work/home";chmod 700 "$work/home/runtime"
for f in verify-root-sandbox-probe.py verify-folder-widget.py;do touch "$sandbox/$f";mount --bind "$source/$f" "$sandbox/$f";mount -o remount,bind,ro,nosuid,nodev "$sandbox/$f";done
auth="$work/home/.Xauthority";runuser -u "$user" -- touch "$auth"
cookie="$(mcookie)";runuser -u "$user" -- xauth -f "$auth" add :98 . "$cookie";unset cookie
runuser -u "$user" -- env HOME="$work/home" XAUTHORITY="$auth" Xvfb :98 -screen 0 1280x1024x24 -auth "$auth" -nolisten tcp >/dev/null 2>&1 & xp=$!
bus="$work/runtime/session.sock"
runuser -u "$user" -- env -i HOME="$work/home" XDG_RUNTIME_DIR="$work/runtime" DISPLAY=:98 XAUTHORITY="$auth" PATH=/usr/bin:/bin dbus-daemon --session --address="unix:path=$bus" --nofork >/dev/null 2>&1 & dp=$!
for _ in $(seq 1 60);do if [[ -S /tmp/.X11-unix/X98 && -S "$bus" ]];then break;fi;sleep .2;done
test -S /tmp/.X11-unix/X98 && test -S "$bus"
a11y="$(runuser -u "$user" -- env -i HOME="$work/home" XDG_RUNTIME_DIR="$work/runtime" DBUS_SESSION_BUS_ADDRESS="unix:path=$bus" DISPLAY=:98 XAUTHORITY="$auth" PATH=/usr/bin:/bin LANG=C.UTF-8 LC_ALL=C.UTF-8 /usr/bin/python3 - "$work/runtime" <<'PY2'
from gi.repository import Gio,GLib
import pathlib,re,sys,urllib.parse
session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
session.call_sync('org.a11y.Bus','/org/a11y/bus','org.freedesktop.DBus.Properties','Set',GLib.Variant('(ssv)',('org.a11y.Status','IsEnabled',GLib.Variant('b',True))),None,Gio.DBusCallFlags.NONE,4000,None)
addr=session.call_sync('org.a11y.Bus','/org/a11y/bus','org.a11y.Bus','GetAddress',None,None,Gio.DBusCallFlags.NONE,4000,None).unpack()[0]
m=re.fullmatch(r'unix:path=([^,;]+)(?:,guid=[0-9a-f]+)?',addr)
assert m, 'Unexpected private synthetic AT-SPI address'
p=pathlib.Path(urllib.parse.unquote(m[1])).resolve();runtime=pathlib.Path(sys.argv[1]).resolve()
assert p.is_socket() and runtime in p.parents and p.parent.name=='at-spi', 'AT-SPI socket not inside exclusive private runtime'
print(p)
PY2
)"
test -S "$a11y"
touch "$sandbox/run/at-spi.sock"
mount --bind "$a11y" "$sandbox/run/at-spi.sock";mount -o remount,bind,ro,nosuid,nodev "$sandbox/run/at-spi.sock"
test "$(stat -Lc '%d:%i' "$a11y")" = "$(stat -Lc '%d:%i' "$sandbox/run/at-spi.sock")"
echo 'Actual private synthetic AT-SPI socket inode matches isolated read-only bind'
mkdir -m 755 "$sandbox/tmp/.X11-unix";touch "$sandbox/tmp/.X11-unix/X98" "$sandbox/run/session.sock" "$sandbox/xauth"
mount --bind /tmp/.X11-unix/X98 "$sandbox/tmp/.X11-unix/X98";mount -o remount,bind,ro,nosuid,nodev "$sandbox/tmp/.X11-unix/X98"
mount --bind "$bus" "$sandbox/run/session.sock";mount -o remount,bind,ro,nosuid,nodev "$sandbox/run/session.sock"
mount --bind "$auth" "$sandbox/xauth";mount -o remount,bind,ro,nosuid,nodev "$sandbox/xauth"
mount -o remount,ro,nosuid,nodev "$sandbox"
launch=(chroot "$sandbox" /usr/bin/setpriv --reuid "$uid" --regid "$gid" --clear-groups --bounding-set=-all --inh-caps=-all --ambient-caps=-all --no-new-privs /usr/bin/env -i HOME=/home/qa XDG_CONFIG_HOME=/home/qa/config XDG_DATA_HOME=/home/qa/data XDG_CACHE_HOME=/home/qa/cache XDG_STATE_HOME=/home/qa/state XDG_RUNTIME_DIR=/home/qa/runtime DISPLAY=:98 XAUTHORITY=/xauth DBUS_SESSION_BUS_ADDRESS=unix:path=/run/session.sock AT_SPI_BUS_ADDRESS=unix:path=/run/at-spi.sock PATH=/usr/bin:/bin LANG=C.UTF-8 LC_ALL=C.UTF-8 NO_AT_BRIDGE=0 GTK_A11Y=atspi GIO_USE_VFS=local GSETTINGS_BACKEND=memory /usr/bin/bash -c)
"${launch[@]}" 'cd /workspace; exec /usr/bin/python3 /verify-root-sandbox-probe.py'
test -d "$work/fixture/confined-probe" && test "$(find "$work/fixture" -mindepth 1 -maxdepth 1 | wc -l)" = 1
rmdir "$work/fixture/confined-probe"
"${launch[@]}" 'cd /workspace; exec /usr/bin/python3 /verify-folder-widget.py' & gp=$!
runuser -u "$user" -- env -i HOME="$work/home" XDG_RUNTIME_DIR="$work/runtime" DBUS_SESSION_BUS_ADDRESS="unix:path=$bus" DISPLAY=:98 XAUTHORITY="$auth" PATH=/usr/bin:/bin LANG=C.UTF-8 LC_ALL=C.UTF-8 /usr/bin/python3 "$source/verify-root-folder-controls.py" "$work/home" "$work/fixture" "$gp"
test -d "$work/fixture/QA-FOLDER" && test "$(find "$work/fixture" -mindepth 1 -maxdepth 1 | wc -l)" = 1

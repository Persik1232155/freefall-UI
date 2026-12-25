#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
source "$here/freefall-linux-preflight"
tmp="$(mktemp -d)"
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/bin" "$tmp/runtime"
export XDG_RUNTIME_DIR="$tmp/runtime" MOCK_SIG="PackageRequired PackageTrustedOnly DatabaseOptional DatabaseTrustedOnly" MOCK_REPO_SIG="PackageRequired PackageTrustedOnly DatabaseOptional DatabaseTrustedOnly"
export PATH="$tmp/bin:$PATH" MOCK_LOG="$tmp/actions" MOCK_LDD=healthy MOCK_CACHE=healthy MOCK_GLIBC='glibc 2.39' MOCK_CHECK=2 MOCK_UPDATES='' MOCK_PLAN=webkit2gtk-4.1 MOCK_APT='0 upgraded, 1 newly installed, 0 to remove and 0 not upgraded.'
cat >"$tmp/bin/ldd" <<'MOCK'
#!/bin/bash
case "$MOCK_LDD" in
healthy) printf 'libgtk-3.so.0 => /lib/libgtk-3.so.0 (0x1234)\n' ;;
missing) printf 'libwebkit2gtk-4.1.so.0 => not found\n' ;;
unknown) printf 'libunknown-custom.so.0 => not found\n' ;;
incompatible) printf "version 'GLIBC_2.40' not found\n"; exit 1 ;;
esac
MOCK
cat >"$tmp/bin/ldconfig" <<'MOCK'
#!/bin/bash
if [[ "$MOCK_CACHE" == healthy ]]; then
    printf 'libayatana-appindicator3.so.1 (libc6,x86-64) => /lib/libayatana-appindicator3.so.1\nlibpipewire-0.3.so.0 (libc6,x86-64) => /lib/libpipewire-0.3.so.0\n'
else
    printf 'libpipewire-0.3.so.0 (libc6) => /lib32/libpipewire-0.3.so.0\n'
fi
MOCK
cat >"$tmp/bin/getconf" <<'MOCK'
#!/bin/bash
printf '%s\n' "$MOCK_GLIBC"
MOCK
cat >"$tmp/bin/checkupdates" <<'MOCK'
#!/bin/bash
printf 'checkupdates\n' >>"$MOCK_LOG"
exit "$MOCK_CHECK"
MOCK
cat >"$tmp/bin/pacman-conf" <<'MOCK'
#!/bin/bash
case "$1" in
SigLevel) printf '%s\n' "$MOCK_SIG" ;;
--repo-list) printf 'core\nextra\n' ;;
--repo) printf '%s\n' "$MOCK_REPO_SIG" ;;
*) exit 42 ;;
esac
MOCK
cat >"$tmp/bin/pacman" <<'MOCK'
#!/bin/bash
printf 'pacman %s\n' "$*" >>"$MOCK_LOG"
case "$1" in
-Qu) printf '%s' "$MOCK_UPDATES" ;;
-Qq) printf 'glibc\ngtk3\n' ;;
-Sp) printf '%s\n' "$MOCK_PLAN" ;;
*) exit 42 ;;
esac
MOCK
cat >"$tmp/bin/apt-get" <<'MOCK'
#!/bin/bash
printf 'apt-get %s\n' "$*" >>"$MOCK_LOG"
printf '%s\n' "$MOCK_APT"
MOCK
printf '#!/bin/sh\nexit 97\n' >"$tmp/bin/sudo"
chmod +x "$tmp/bin/"*
mkdir -p "$tmp/atspi/usr/share/dbus-1/services" "$tmp/atspi/usr/share/dbus-1/accessibility-services" "$tmp/atspi/usr/libexec"
touch "$tmp/atspi/usr/share/dbus-1/services/org.a11y.Bus.service" "$tmp/atspi/usr/share/dbus-1/accessibility-services/org.a11y.atspi.Registry.service"
touch "$tmp/atspi/usr/libexec/at-spi-bus-launcher" "$tmp/atspi/usr/libexec/at-spi2-registryd"
chmod +x "$tmp/atspi/usr/libexec/"*
atspi_components_at "$tmp/atspi"
mv "$tmp/atspi/usr/libexec" "$tmp/atspi/usr/lib"
atspi_components_at "$tmp/atspi"
rm "$tmp/atspi/usr/lib/at-spi2-registryd"
! atspi_components_at "$tmp/atspi"
export MOCK_ATSPI=healthy
atspi_available() { [[ "$MOCK_ATSPI" == healthy ]]; }
[[ "$(MOCK_ATSPI=missing deps "$tmp/fixture" | sed '/^$/d')" == at-spi2-core ]]
[[ "$(package_for arch at-spi2-core)" == at-spi2-core ]]
[[ "$(package_for debian at-spi2-core)" == at-spi2-core ]]
[[ -z "$(deps "$tmp/fixture" | sed '/^$/d')" ]]
[[ "$(MOCK_LDD=missing deps "$tmp/fixture")" == libwebkit2gtk-4.1.so.0 ]]
[[ "$(MOCK_LDD=incompatible deps "$tmp/fixture")" == incompatible ]]
mock_missing="$(MOCK_CACHE=missing deps "$tmp/fixture")"
grep -q libayatana-appindicator3.so.1 <<<"$mock_missing"
grep -q libpipewire-0.3.so.0 <<<"$mock_missing"
[[ "$(package_for arch libwebkit2gtk-4.1.so.0)" == webkit2gtk-4.1 ]]
[[ "$(package_for debian libpipewire-0.3.so.0)" == libpipewire-0.3-0t64 ]]
! package_for arch untrusted-package
safe_arch webkit2gtk-4.1
! MOCK_CHECK=0 safe_arch webkit2gtk-4.1
! MOCK_CHECK=1 safe_arch webkit2gtk-4.1
! MOCK_SIG="Never" safe_arch webkit2gtk-4.1
! MOCK_REPO_SIG="PackageOptional DatabaseOptional" safe_arch webkit2gtk-4.1
! MOCK_REPO_SIG="PackageRequired PackageTrustAll" safe_arch webkit2gtk-4.1
! MOCK_UPDATES='gtk3 1 -> 2' safe_arch webkit2gtk-4.1
! MOCK_PLAN='gtk3' safe_arch webkit2gtk-4.1
! MOCK_PLAN='not a package name' safe_arch webkit2gtk-4.1
safe_debian libwebkit2gtk-4.1-0
! MOCK_APT=$'Inst gtk3 [1.0] (2.0)\n1 upgraded, 1 newly installed, 0 to remove and 0 not upgraded.' safe_debian libwebkit2gtk-4.1-0
! MOCK_APT=$'Remv gtk3\n0 upgraded, 1 newly installed, 1 to remove and 0 not upgraded.' safe_debian libwebkit2gtk-4.1-0

for terminal in kitty alacritty foot wezterm; do
    mkdir "$tmp/$terminal"
    printf '#!/bin/sh\nprintf "%%s\n" "$@" >"$MOCK_LOG"\n' >"$tmp/$terminal/$terminal"
    chmod +x "$tmp/$terminal/$terminal"
    PATH="$tmp/$terminal" launch_terminal '/path with spaces/checker' --install '/path with spaces/ticket' arch webkit2gtk-4.1
    case "$terminal" in
        kitty|alacritty) expected=$'-e\n/path with spaces/checker\n--install\n/path with spaces/ticket\narch\nwebkit2gtk-4.1' ;;
        foot) expected=$'--\n/path with spaces/checker\n--install\n/path with spaces/ticket\narch\nwebkit2gtk-4.1' ;;
        wezterm) expected=$'start\n--always-new-process\n--\n/path with spaces/checker\n--install\n/path with spaces/ticket\narch\nwebkit2gtk-4.1' ;;
    esac
    [[ "$(cat "$MOCK_LOG")" == "$expected" ]]
done
launch_terminal() {
    local ticket="$3"
    (
        sleep 0.2
        printf '%s\n' "$BASHPID" >"$ticket/started"
        sleep 0.3
        printf '0\n' >"$ticket/done"
    ) &
    return 0
}
install_terminal "$here/freefall-linux-preflight" arch webkit2gtk-4.1
launch_terminal() {
    local ticket="$3"
    (
        sleep 0.2
        printf '%s\n' "$BASHPID" >"$ticket/started"
        sleep 0.3
        printf '1\n' >"$ticket/done"
    ) &
    return 0
}
! install_terminal "$here/freefall-linux-preflight" arch webkit2gtk-4.1

distro() { printf '%s' "${MOCK_DISTRO:-arch}"; }
can_dialog() { return 0; }
notice() { printf 'notice: %s\n' "$1" >>"$MOCK_LOG"; }
ask() { printf 'ask\n' >>"$MOCK_LOG"; return "${MOCK_ANSWER:-0}"; }
install_terminal() {
    printf 'terminal %s\n' "$*" >>"$MOCK_LOG"
    export MOCK_LDD=healthy MOCK_CACHE=healthy MOCK_ATSPI=healthy
}
: >"$MOCK_LOG"
main "$here/freefall-linux-preflight" "$tmp/fixture"
[[ ! -s "$MOCK_LOG" ]]
: >"$MOCK_LOG"
! MOCK_GLIBC='glibc 2.38' main "$here/freefall-linux-preflight" "$tmp/fixture"
grep -q 'needs glibc 2.39' "$MOCK_LOG"
! grep -Eq 'ask|terminal|checkupdates' "$MOCK_LOG"
: >"$MOCK_LOG"
! MOCK_LDD=missing MOCK_ANSWER=1 main "$here/freefall-linux-preflight" "$tmp/fixture"
grep -Fxq ask "$MOCK_LOG"
! grep -Eq 'terminal|checkupdates|pacman' "$MOCK_LOG"
: >"$MOCK_LOG"
! MOCK_LDD=missing MOCK_CHECK=1 main "$here/freefall-linux-preflight" "$tmp/fixture"
grep -q 'PGP signatures' "$MOCK_LOG"
! grep -q '^terminal' "$MOCK_LOG"
: >"$MOCK_LOG"
! MOCK_LDD=unknown main "$here/freefall-linux-preflight" "$tmp/fixture"
grep -q 'unrecognized library' "$MOCK_LOG"
! grep -Eq 'ask|terminal|checkupdates' "$MOCK_LOG"
: >"$MOCK_LOG"
MOCK_LDD=missing main "$here/freefall-linux-preflight" "$tmp/fixture"
grep -q "^terminal .* arch webkit2gtk-4.1$" "$MOCK_LOG"
! grep -Eq 'pacman -Sy|pacman -Su|noconfirm|SigLevel' "$MOCK_LOG"
: >"$MOCK_LOG"
MOCK_LDD=missing MOCK_DISTRO=debian main "$here/freefall-linux-preflight" "$tmp/fixture"
grep -q "^terminal .* debian libwebkit2gtk-4.1-0$" "$MOCK_LOG"
: >"$MOCK_LOG"
! MOCK_ATSPI=missing MOCK_ANSWER=1 main "$here/freefall-linux-preflight" "$tmp/fixture"
grep -Fxq ask "$MOCK_LOG"
! grep -Eq 'terminal|checkupdates|pacman' "$MOCK_LOG"
: >"$MOCK_LOG"
MOCK_ATSPI=missing MOCK_PLAN=at-spi2-core main "$here/freefall-linux-preflight" "$tmp/fixture"
grep -q "^terminal .* arch at-spi2-core$" "$MOCK_LOG"
: >"$MOCK_LOG"
MOCK_ATSPI=missing MOCK_DISTRO=debian main "$here/freefall-linux-preflight" "$tmp/fixture"
grep -q "^terminal .* debian at-spi2-core$" "$MOCK_LOG"
mkdir "$tmp/entry" "$tmp/home"
cp "$here/freefall-linux-preflight" "$here/freefall-desktop-launch" "$tmp/entry/"
printf '#!/bin/sh\nprintf launched >"$FREEFALL_TEST_SENTINEL"\n' >"$tmp/entry/freefall-desktop"
chmod +x "$tmp/entry/freefall-desktop"
if env -i PATH=/usr/bin:/bin HOME="$tmp/home" XDG_RUNTIME_DIR="$tmp/runtime" FREEFALL_TEST_SENTINEL="$tmp/unexpected-launch" "$tmp/entry/freefall-desktop-launch" >"$tmp/preflight-output" 2>&1; then
    echo "Expected incompatible non-ELF startup to be refused" >&2
    exit 1
fi
test ! -e "$tmp/unexpected-launch"
grep -Eiq 'incompatible|recognized library|glibc' "$tmp/preflight-output"
echo 'Preflight: healthy path silent; ABI and missing libraries; consent/cancel; PGP/upgrade refusal; approved new-packages-only path; post-install recheck and actual launcher refusal passed.'

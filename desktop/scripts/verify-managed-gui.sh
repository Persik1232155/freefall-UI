#!/usr/bin/env bash
set -euo pipefail
umask 077
app="$(realpath "${1:?actual AppImage}")"; archive_arg="${2:?verified OpenCode archive or - for direct route}"; legacy=""; phase="${3:?mock or real}"; assets="${4:-}"
case "$phase" in mock|mock-action|direct-mock-action|direct-mock-invalid|direct-mock-cancel|direct-mock-cancel-escape|mock-invalid|mock-cancel|mock-stop-restart|mock-fresh-refuse|real|real-click|real-click-guided|real-type-guided|direct-click-guided|real-folder|qa) ;; *) exit 2 ;; esac
ghost="${FREEFALL_VERIFY_GHOST:-0}"; ghost_probe=""
if [[ "$ghost" = 1 ]]; then
    [[ "$phase" = mock-action ]]
    ghost_probe="$(realpath "${FREEFALL_GHOST_CAPTURE_PROBE:?verified native capture probe}")"
    test -f "$ghost_probe" && test -x "$ghost_probe"
fi
test "$(id -u)" != 0
test "$(ip -o link show | wc -l)" = 1
test -z "$(ip -4 route show default)" && test -z "$(ip -6 route show default)"
route=R1; qa_cases=""; qa_fixtures=""
if [[ "$phase" = direct-click-guided || "$phase" = direct-mock-* ]]; then route=R5; fi
if [[ "$phase" = qa ]]; then
    route="${FREEFALL_QA_ROUTE:?exact route slot}"; qa_cases="${FREEFALL_QA_CASES:?explicit exact case IDs}"; qa_fixtures="$(realpath "${FREEFALL_QA_FIXTURES:?verified fixture source}")"
    case "$route" in R1|R2|R3|R4|R5) ;; *) exit 2 ;; esac
fi
if [[ "$route" != R5 ]]; then
    legacy="$(realpath "$archive_arg")"
    cli_sha=408f854b5fac7857a3b4df4e783d3a8b70f5cc8c7c3187aac09c5be0576c14ae
    if [[ "$route" = R4 ]]; then cli_sha=fdde270813c51927d3b1344f91465c253b92141c476639b72048be7a4448a1ab; fi
    printf '%s  %s\n' "$cli_sha" "$legacy" | sha256sum --strict -c -
else
    [[ "$archive_arg" = - ]]
fi
root_parent="$(realpath "${RUNNER_TEMP:-/tmp}")"
root="$(mktemp -d "$root_parent/freefall-managed-XXXXXX")"
child_started=0; child_returned=0
cleanup_private_root() {
    local status=$? attempt
    trap - EXIT
    set +e
    if [[ "$root" != "$root_parent"/freefall-managed-* || -L "$root" || ( "$child_started" = 1 && "$child_returned" != 1 ) ]]; then
        echo 'Synthetic private cleanup ownership or child-return invariant failed' >&2
        exit 1
    fi
    if [[ -e "$root" ]]; then
        if [[ ! -d "$root" || "$(realpath -- "$root")" != "$root" || "$(stat -c %u -- "$root")" != "$(id -u)" || "$(stat -c %a -- "$root")" != 700 ]]; then
            echo 'Synthetic private cleanup path/permissions invariant failed' >&2
            exit 1
        fi
    fi
    for attempt in 1 2 3; do
        if rm -rf -- "$root" && [[ ! -e "$root" && ! -L "$root" ]]; then
            echo "SYNTHETIC_PRIVATE_ROOT_CLEANUP attempts=$attempt child_returned=$child_returned"
            exit "$status"
        fi
        sleep 0.4
    done
    echo 'Synthetic private root cleanup failed after bounded retries' >&2
    exit 1
}
trap cleanup_private_root EXIT
h="$root/home"; mkdir -p "$h"/{config/opencode,data,cache,state,runtime,.local/bin,tmp} "$root/cli"
chmod 700 "$h/runtime"
if [[ "$route" != R5 ]]; then
    tar -xzf "$legacy" -C "$root/cli" package/bin/opencode package/package.json
    install -m755 "$root/cli/package/bin/opencode" "$h/.local/bin/opencode"
fi
script="$(cd -- "$(dirname -- "$0")" && pwd)"
run=(/usr/bin/python3 "$script/verify-managed-gui.py" "$phase")
if [[ "$phase" = real || "$phase" = real-click || "$phase" = real-click-guided || "$phase" = real-type-guided || "$phase" = direct-click-guided || "$phase" = real-folder || "$phase" = qa ]]; then
    assets="$(realpath "$assets")"
    run=(/usr/bin/python3 "$script/verify-real-server.py" "${run[@]}")
fi
screen_args='-screen 0 1280x1024x24 -nolisten tcp'
if [[ "$ghost" = 1 || "${FREEFALL_VERIFY_COMPOSITOR:-0}" = 1 ]]; then
    screen_args+=' +extension Composite'
    run=(bash "$script/verify-managed-compositor-inner.sh" "${run[@]}")
fi
child_started=1
set +e
env -i HOME="$h" XDG_CONFIG_HOME="$h/config" XDG_DATA_HOME="$h/data" XDG_CACHE_HOME="$h/cache" XDG_STATE_HOME="$h/state" XDG_RUNTIME_DIR="$h/runtime" TMPDIR="$h/tmp" PATH="$h/.local/bin:/usr/bin:/bin" LANG=C.UTF-8 LC_ALL=C.UTF-8 OPENCODE_CONFIG="$h/config/opencode/opencode.json" OPENCODE_DISABLE_MODELS_FETCH=1 OPENCODE_DISABLE_AUTOUPDATE=1 OPENCODE_DISABLE_EXTERNAL_PLUGINS=1 HTTP_PROXY=http://127.0.0.1:9 HTTPS_PROXY=http://127.0.0.1:9 ALL_PROXY=http://127.0.0.1:9 NO_PROXY=127.0.0.1,localhost APPIMAGE_EXTRACT_AND_RUN=1 XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1 FREEFALL_VISION_VARIANT="${FREEFALL_VISION_VARIANT:-2b}" FREEFALL_VERIFY_SUMMARY_FILE="${FREEFALL_VERIFY_SUMMARY_FILE:-}" FREEFALL_SUMMARY_ROOT="${RUNNER_TEMP:-/tmp}" FREEFALL_QA_ROUTE="$route" FREEFALL_QA_CASES="$qa_cases" FREEFALL_QA_FIXTURES="$qa_fixtures" FREEFALL_QA_MAX_SECONDS="${FREEFALL_QA_MAX_SECONDS:-10800}" FREEFALL_VERIFY_GHOST="$ghost" FREEFALL_GHOST_CAPTURE_PROBE="$ghost_probe" FREEFALL_VERIFY_ROOT="$root" FREEFALL_VERIFY_APP="$app" FREEFALL_VISION_ASSETS="$assets" dbus-run-session -- xvfb-run -a -s "$screen_args" "${run[@]}"
child_status=$?
child_returned=1
set -e
exit "$child_status"

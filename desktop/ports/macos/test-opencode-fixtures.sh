#!/usr/bin/env bash
set -euo pipefail
[[ "$(uname -s)" = Darwin && "$(uname -m)" = arm64 ]]
root="${1:?Verified resource directory}"; archive230="${2:?2.3.0 package}"; archive245="${3:?2.4.5 package}"; archive267="${4:?2.6.7 package}"
source_dir="$(cd -- "$(dirname -- "$0")/../../opencode-companion-source" && pwd -P)"
work="$(mktemp -d /private/tmp/freefall-opencode-fixture.XXXXXX)"
chmod 700 "$work"; trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/cli" "$work/cli230" "$work/cli245"
tar -xzf "$archive230" -C "$work/cli230" package/bin/opencode package/package.json
tar -xzf "$archive245" -C "$work/cli245" package/bin/opencode package/package.json
tar -xzf "$archive267" -C "$work/cli" package/bin/opencode package/package.json
cp "$root/"{service-companion.mjs,portable-profile.mjs} "$work/"
cp "$source_dir/service-companion-test.mjs" "$work/"
cp "$source_dir/fixtures/service/"{cli-transient-attestation-test.mjs,cli-transient-245-negative-test.mjs,service-companion-actual-fixture.mjs} "$work/"
cp "$source_dir/fixtures/portable/"{portable-profile-actual-test.mjs,portable-profile-inline-env-test.mjs,portable-profile-env-reference-test.mjs,portable-profile-pipe-test.mjs,cli-transient-230-negative-test.mjs} "$work/"
python3 - "$work" <<'PY'
from pathlib import Path
import sys
for p in Path(sys.argv[1]).glob('*.mjs'):
 s=p.read_text();p.write_text(s.replace(',LD_PRELOAD:guard',''))
PY
export TMPDIR="$work"
profile="$work/loopback.sb"
cat > "$profile" <<'SB'
(version 1)
(allow default)
(deny network*)
(allow network-bind (local ip "localhost:*"))
(allow network-inbound (local ip "localhost:*"))
(allow network-outbound (remote ip "localhost:*"))
SB
/usr/bin/sandbox-exec -f "$profile" /usr/bin/python3 - <<'PY'
import errno,socket
for family,address in [(socket.AF_INET,('192.0.2.1',9)),(socket.AF_INET6,('2001:db8::1',9,0,0))]:
 with socket.socket(family,socket.SOCK_DGRAM) as s:
  try:s.sendto(b'fixture',address)
  except OSError as e:assert e.errno in (errno.EPERM,errno.EACCES),e
  else:raise AssertionError('Network confinement did not reject non-loopback')
with socket.socket() as s:
 s.bind(('127.0.0.1',0));s.listen()
 with socket.create_connection(s.getsockname(),timeout=3) as c:
  t,_=s.accept();t.close()
PY
cd "$work"
run(){ /usr/bin/sandbox-exec -f "$profile" "$root/runtime/node" "$@"; }
run service-companion-test.mjs
run cli-transient-attestation-test.mjs google-vertex
run cli-transient-245-negative-test.mjs google-vertex
run service-companion-actual-fixture.mjs google-vertex
run service-companion-actual-fixture.mjs custom-gateway
run cli-transient-230-negative-test.mjs custom-gateway
run portable-profile-actual-test.mjs
run portable-profile-inline-env-test.mjs inline
run portable-profile-inline-env-test.mjs env
run portable-profile-env-reference-test.mjs env
run portable-profile-pipe-test.mjs

import hashlib
import json
import pathlib
import subprocess
import sys

root = pathlib.Path(sys.argv[1]).resolve()
repo = pathlib.Path(__file__).resolve().parents[2]
prefix = "desktop/desktop-background-linux-candidate-upstream/"
manifest = json.loads(subprocess.check_output(["git", "-C", str(repo), "show", "HEAD:" + prefix + "manifest.json"]))
assert manifest and all(isinstance(k, str) and k.startswith(("clients/", "protocol/", "app/Sources/")) for k in manifest)
for relative, expected in manifest.items():
    p = pathlib.PurePosixPath(relative)
    assert not p.is_absolute() and ".." not in p.parts
    data = subprocess.check_output(["git", "-C", str(repo), "show", "HEAD:" + prefix + relative])
    assert hashlib.sha256(data).hexdigest() == expected
    dst = root.joinpath(*p.parts)
    assert dst.resolve().is_relative_to(root)
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_bytes(data)
print("Applied exact reviewed development source files:", len(manifest))

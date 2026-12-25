import hashlib
import os
import pathlib
import re
import stat
import sys

root = pathlib.Path(sys.argv[1])
manifest = pathlib.Path(sys.argv[2])
assert os.name == 'nt' and root.is_absolute() and root.resolve() == root and root.is_dir()
assert manifest.is_file() and root not in manifest.resolve().parents
expected = {}
for line in manifest.read_text(encoding='utf-8').splitlines():
    match = re.fullmatch(r'([0-9a-f]{64})  ([^\\\x00\r\n]+)', line)
    assert match
    digest, rel = match.groups()
    assert len(rel) <= 512 and all(p not in ('', '.', '..') for p in rel.split('/')) and rel not in expected
    expected[rel] = digest
assert len(expected) == 7551
actual = {}
for directory, dirs, files in os.walk(root, followlinks=False):
    for name in dirs + files:
        path = pathlib.Path(directory, name)
        info = path.lstat()
        mode = info.st_mode
        assert not info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT and not stat.S_ISLNK(mode), path
        if stat.S_ISDIR(mode):
            continue
        assert stat.S_ISREG(mode), path
        rel = path.relative_to(root).as_posix()
        with path.open('rb') as stream:
            actual[rel] = hashlib.file_digest(stream, 'sha256').hexdigest()
assert actual == expected, 'Companion resource filenames or contents differ from verified manifest'
assert os.access(root / 'runtime/node.exe', os.X_OK)
assert all(p in actual for p in ['runtime/node.exe', 'runtime/opencode.exe', 'runtime/LICENSE-Node.js', 'LICENSE-OpenCode', 'third-party-manifest.json', 'companion.mjs', 'service-companion.mjs', 'portable-profile.mjs', 'package-lock.json', 'audit.json'])
print(f'Verified {len(actual)} exact companion files and executable runtime')

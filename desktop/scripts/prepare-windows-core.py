import hashlib
import pathlib
import shutil
import struct
import subprocess
import sys
import tempfile

MSI_SHA = "b77bcde14680b6ed3bdc911cbbb604e88d149e8f4d581507bfbb9a40cf45cddc"
TREE_SHA = "249292097f254ee40cfac701254f55bb8682cc7696e8f6b759e9f3ad41486e2a"
FILE_COUNT = 2545

def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").digest()

def tree_digest(root):
    paths = sorted(root.rglob("*"), key=lambda p: p.relative_to(root).as_posix().encode())
    h = hashlib.sha256()
    count = 0
    for p in paths:
        if p.is_symlink() or not (p.is_dir() or p.is_file()):
            raise ValueError("Unexpected extracted path.")
        if p.is_dir():
            continue
        name = p.relative_to(root).as_posix().encode("utf-8")
        h.update(struct.pack(">I", len(name)))
        h.update(name)
        h.update(struct.pack(">Q", p.stat().st_size))
        h.update(digest(p))
        count += 1
    return h.hexdigest(), count

def stage(msi, target):
    if digest(msi).hex() != MSI_SHA:
        raise ValueError("Official Windows MSI SHA-256 mismatch.")
    if target.exists():
        raise ValueError("Windows runtime directory already exists; remove only old staged runtime before retrying.")
    with tempfile.TemporaryDirectory() as tmp:
        extract = pathlib.Path(tmp) / "extract"
        out = pathlib.Path(tmp) / "windows"
        subprocess.run(["msiextract", "-C", str(extract), str(msi.resolve())], check=True, stdout=subprocess.DEVNULL)
        root = extract / "PFiles64" / "Freefall"
        (out / "client" / "bin").mkdir(parents=True)
        (out / "runtime").mkdir()
        shutil.copyfile(root / "bin" / "freefall-windows.exe", out / "client" / "bin" / "freefall-windows.exe")
        shutil.copytree(root / "brain", out / "runtime" / "brain")
        shutil.copyfile(root / "LICENSE.txt", out / "LICENSE.txt")
        actual, count = tree_digest(out)
        if actual != TREE_SHA or count != FILE_COUNT:
            raise ValueError(f"Extracted runtime manifest mismatch: {actual} ({count} files).")
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copytree(out, target)
    print(f"Verified Windows runtime: {count} files, SHA-256 {actual}")

if __name__ == "__main__":
    stage(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]))

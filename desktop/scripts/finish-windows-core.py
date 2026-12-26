import hashlib
import importlib.util
import pathlib
import shutil
import subprocess
import sys

UPSTREAM = "88520b21c6afdb85ad616d3486ca6cf988a40eeb"
PATCH_SHA = "78e954c5a5ab084f900990597c459eeaf43274da5607acd8d3d4ad1dabe197d6"
OBSERVER_SHA = "2603c509aa9976cc85dbe51ad4b0a7d631ebd11d6ac6a43132012ba0bb05f597"
FRESH_CONSENT_SHA = "b7e869a41530ac922804fed31ccd2cc0cdeedf76fac2e88301fe204f8ec5c1c8"
DESKTOP_SERVER_SHA = "8d4b00c810cff7f7771f58a5531f6ecd690dc393448143b09c824d57174bbc36"
EXPENSE_SHA = "e5073e30f099633b9250cfc8bca5e445daf487e91cd22725101d44d447098e31"
PATHS = ("config.py", "server/session.py", "brain/loop.py", "cli.py")
DESKTOP_SERVER_PATHS = ("elements.py", "brain/prompt.py", "server/dispatch.py")

spec = importlib.util.spec_from_file_location("prepare", pathlib.Path(__file__).with_name("prepare-windows-core.py"))
prepare = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prepare)

args = tuple(pathlib.Path(x).resolve() for x in sys.argv[1:])
assert len(args) in (6, 7, 8)
source, runtime, client, patch, observer, fresh_consent = args[:6]
desktop_server = args[6] if len(args) >= 7 else None
expense = args[7] if len(args) == 8 else None
paths = PATHS + DESKTOP_SERVER_PATHS if desktop_server is not None else PATHS
if desktop_server is not None:
    assert hashlib.sha256(desktop_server.read_bytes()).hexdigest() == DESKTOP_SERVER_SHA
if expense is not None:
    assert hashlib.sha256(expense.read_bytes()).hexdigest() == EXPENSE_SHA
    paths += ("providers/_http.py", "providers/openai_responses.py", "decide/__init__.py")
assert subprocess.check_output(["git", "-C", str(source), "rev-parse", "HEAD"], text=True).strip() == UPSTREAM
assert hashlib.sha256(patch.read_bytes()).hexdigest() == PATCH_SHA
assert hashlib.sha256(observer.read_bytes()).hexdigest() == OBSERVER_SHA
assert hashlib.sha256(fresh_consent.read_bytes()).hexdigest() == FRESH_CONSENT_SHA
assert prepare.tree_digest(runtime) == (prepare.TREE_SHA, prepare.FILE_COUNT)
package = runtime / "runtime/brain/python/Lib/site-packages/freefall"
assert package.is_dir()
removed = 0
for path in paths:
    original = subprocess.check_output(["git", "-C", str(source), "show", f"HEAD:src/freefall/{path}"])
    installed = package / path
    assert installed.read_bytes().replace(b"\r\n", b"\n") == original.replace(b"\r\n", b"\n"), path
    changed = source / "src/freefall" / path
    assert changed.read_bytes().replace(b"\r\n", b"\n") != original.replace(b"\r\n", b"\n"), path
    stale = [installed.with_suffix(".pyc"), *installed.parent.joinpath("__pycache__").glob(installed.stem + ".*.pyc")]
    for cache in stale:
        if cache.exists():
            assert cache.is_file()
            cache.unlink()
            removed += 1
    assert not installed.with_suffix(".pyc").exists()
    assert not any(installed.parent.joinpath("__pycache__").glob(installed.stem + ".*.pyc"))
    shutil.copyfile(changed, installed)
added = 0
if expense is not None:
    name = "providers/expense.py"
    source_module = source / "src/freefall" / name
    installed = package / name
    assert source_module.is_file() and not installed.exists()
    assert not installed.with_suffix(".pyc").exists()
    assert not any(installed.parent.joinpath("__pycache__").glob(installed.stem + ".*.pyc"))
    shutil.copyfile(source_module, installed)
    added = 1
assert client.read_bytes()[:2] == b"MZ"
shutil.copyfile(client, runtime / "client/bin/freefall-windows.exe")
tree, count = prepare.tree_digest(runtime)
assert count == prepare.FILE_COUNT - removed + added and tree != prepare.TREE_SHA
print(f"Removed {removed} stale bytecode files for the {len(paths)} patched modules")
client_sha = hashlib.sha256(client.read_bytes()).hexdigest()
(runtime.parent / "WINDOWS-CORE-SHA256").write_text(tree + "\n", encoding="ascii", newline="\n")
lines = ["Core: Freefall v0.3.1+desktop-timer.1", f"Upstream commit: {UPSTREAM}", f"Timer patch SHA-256: {PATCH_SHA}", f"Observer patch SHA-256: {OBSERVER_SHA}", f"Fresh consent patch SHA-256: {FRESH_CONSENT_SHA}", f"Original MSI SHA-256: {prepare.MSI_SHA}", f"Windows core tree SHA-256: {tree}", f"Windows core files: {count}", f"Windows client SHA-256: {client_sha}"]
if desktop_server is not None:
    lines.append("Desktop-background server patch SHA-256: " + DESKTOP_SERVER_SHA)
if expense is not None:
    lines.append("Expense accounting patch SHA-256: " + EXPENSE_SHA)
(runtime.parent / "CORE-BUILD.txt").write_text("\n".join(lines) + "\n", encoding="ascii", newline="\n")
print("\n".join(lines))

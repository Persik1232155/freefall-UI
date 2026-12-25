import argparse
import hashlib
import importlib.util
import os
import plistlib
import shutil
import subprocess
from pathlib import Path

TIMER_HASH = "78e954c5a5ab084f900990597c459eeaf43274da5607acd8d3d4ad1dabe197d6"

def run(*args, **kwargs):
    subprocess.run([str(x) for x in args], check=True, **kwargs)

def sha(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1048576), b""):
            h.update(chunk)
    return h.hexdigest()

def architecture(path):
    return subprocess.check_output(["lipo", "-archs", str(path)], text=True).strip()

def make_bundle(path, exe, plist, icon):
    contents = path / "Contents"
    (contents / "MacOS").mkdir(parents=True)
    (contents / "Resources").mkdir()
    shutil.copy2(exe, contents / "MacOS" / plist["CFBundleExecutable"])
    run("strip", "-S", contents / "MacOS" / plist["CFBundleExecutable"])
    shutil.copy2(icon, contents / "Resources/AppIcon.icns")
    (contents / "Info.plist").write_bytes(plistlib.dumps(plist))
    (contents / "PkgInfo").write_bytes(b"APPL????")
    run("plutil", "-lint", contents / "Info.plist")

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--upstream", type=Path, required=True)
    parser.add_argument("--executor", type=Path, required=True)
    parser.add_argument("--shell", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--arch", choices=("x86_64", "arm64"), required=True)
    a = parser.parse_args()
    for name in ("root", "upstream", "executor", "shell", "work"):
        setattr(a, name, getattr(a, name).resolve())
    assert os.uname().sysname == "Darwin" and os.uname().machine == a.arch
    assert architecture(a.executor) == architecture(a.shell) == a.arch
    patch = a.root / "desktop/core-patches/upstream-no-time-limit.patch"
    assert sha(patch) == TIMER_HASH
    run("git", "-C", a.upstream, "apply", "--check", patch)
    run("git", "-C", a.upstream, "apply", patch)
    resources = a.upstream / "app/Resources"
    info = plistlib.loads((resources / "Freefall-Info.plist").read_bytes())
    stage = a.work / "dmgroot"
    stage.mkdir(parents=True)
    app = stage / "Freefall Desktop.app"
    outer = {k:v for k,v in info.items() if not k.startswith("NS") or k in ("NSPrincipalClass", "NSHighResolutionCapable")}
    outer.update(CFBundleName="Freefall Desktop", CFBundleDisplayName="Freefall Desktop",
                 CFBundleIdentifier="run.freefall.desktop.community", CFBundleExecutable="freefall-desktop",
                 CFBundleShortVersionString="0.5.7", CFBundleVersion="57", LSUIElement=False)
    make_bundle(app, a.shell, outer, resources / "AppIcon.icns")
    helper = app / "Contents/Helpers/Freefall Executor.app"
    info.update(CFBundleName="Freefall Executor", CFBundleDisplayName="Freefall Executor",
                CFBundleIdentifier="run.freefall.desktop.community.executor", CFBundleExecutable="FreefallExecutor",
                CFBundleShortVersionString="0.5.7", CFBundleVersion="57", LSUIElement=True)
    make_bundle(helper, a.executor, info, resources / "AppIcon.icns")
    shutil.copy2(a.upstream / "src/freefall/model_picks.json", helper / "Contents/Resources/model_picks.json")
    shutil.copy2(a.root / "desktop/LICENSE-UPSTREAM", app / "Contents/Resources/LICENSE-UPSTREAM")
    module = importlib.util.spec_from_file_location("dmg_brain", a.upstream / "scripts/dmg_brain.py")
    brain = importlib.util.module_from_spec(module)
    module.loader.exec_module(brain)
    if a.arch == "x86_64":
        brain.RUNTIME["asset"] = "cpython-3.13.18+20261124-x86_64-apple-darwin-install_only_stripped.tar.gz"
        brain.RUNTIME["sha256"] = "bb16e167ec9e38368118ce3e43ba2c7852fea2cdba16e1852555a8997747f78a"
        brain.RUNTIME_URL = "https://github.com/astral-sh/python-build-standalone/releases/download/20261124/" + brain.RUNTIME["asset"].replace("+", "%2B")
    brain.stage(app, a.work / "cache")
    assert architecture(app / brain.BRAIN_DIR / brain.PY_REL) == a.arch
    run("codesign", "--force", "--options", "runtime", "--entitlements", resources / "Freefall.entitlements", "--sign", "-", helper)
    brain.sign(app, None, a.work)
    found = brain.leaks(app, brain.root_needles(a.upstream) + brain.root_needles(a.root), brain.home_needles())
    if found:
        raise SystemExit("Build path or user home path found in app: " + "\n".join(found[:20]))
    run("codesign", "--verify", "--strict", "--deep", "--all-architectures", app)
    run(app / "Contents/MacOS/freefall-desktop", "--desktop-self-test")
    (stage / "Applications").symlink_to("/Applications")
    dist = a.work / "artifacts"
    dist.mkdir()
    dmg = dist / f"Freefall-Desktop-0.5.7-macos-{a.arch}-candidate.dmg"
    run("hdiutil", "create", "-quiet", "-volname", "Freefall Desktop 0.5.7", "-srcfolder", stage,
        "-fs", "APFS", "-format", "ULMO", dmg)
    run("hdiutil", "verify", "-quiet", dmg)
    mount = a.work / "mounted"
    mount.mkdir()
    run("hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, dmg)
    try:
        mounted = mount / "Freefall Desktop.app"
        run("codesign", "--verify", "--strict", "--deep", "--all-architectures", mounted)
        run(mounted / "Contents/MacOS/freefall-desktop", "--desktop-self-test")
    finally:
        run("hdiutil", "detach", mount)
    (dist / "SHA256SUMS").write_text(f"{sha(dmg)}  {dmg.name}\n")
    head = subprocess.check_output(["git", "-C", a.root, "rev-parse", "HEAD"], text=True).strip()
    (dist / "BUILD.txt").write_text(f"Freefall Desktop 0.5.7\nArchitecture: {a.arch}\nSource: {head}\nCore: 88520b21c6afdb85ad616d3486ca6cf988a40eeb + timer patch {TIMER_HASH}\nRuntime: {brain.RUNTIME['asset']} ({brain.RUNTIME['sha256']})\nAd hoc signed CI candidate only, not notarized. No capture, model call, or TCC UI exercised.\n")

if __name__ == "__main__":
    main()

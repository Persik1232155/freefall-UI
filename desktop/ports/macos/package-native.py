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
    parser.add_argument("--arch", choices=("arm64",), required=True)
    parser.add_argument("--cross", action="store_true")
    a = parser.parse_args()
    for name in ("root", "upstream", "executor", "shell", "work"):
        setattr(a, name, getattr(a, name).resolve())
    assert os.uname().sysname == "Darwin"
    assert os.uname().machine == ("x86_64" if a.cross else a.arch)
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
    outer = dict(info)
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
    if a.cross:
        from stage_cross import stage_cross, verify_macho
        stage_cross(brain, app, a.work / "cross", a.upstream)
    else:
        brain.stage(app, a.work / "cache")
    assert architecture(app / brain.BRAIN_DIR / brain.PY_REL) == a.arch
    run("codesign", "--force", "--options", "runtime", "--entitlements", resources / "Freefall.entitlements", "--sign", "-", helper)
    brain.sign(app, None, a.work)
    found = brain.leaks(app, brain.root_needles(a.upstream) + brain.root_needles(a.root), brain.home_needles())
    if found:
        raise SystemExit("Build path or user home path found in app: " + "\n".join(found[:20]))
    run("codesign", "--verify", "--strict", "--deep", "--all-architectures", app)
    if not a.cross:
        run(app / "Contents/MacOS/freefall-desktop", "--desktop-self-test", timeout=60)
    (stage / "Applications").symlink_to("/Applications")
    dist = a.work / "artifacts"
    dist.mkdir()
    suffix = "cross-built-candidate" if a.cross else "candidate"
    dmg = dist / f"Freefall-Desktop-0.5.7-macos-{a.arch}-{suffix}.dmg"
    run("hdiutil", "create", "-quiet", "-volname", "Freefall Desktop 0.5.7", "-srcfolder", stage,
        "-fs", "APFS", "-format", "ULMO", dmg)
    run("hdiutil", "verify", "-quiet", dmg)
    mount = a.work / "mounted"
    mount.mkdir()
    run("hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, dmg)
    try:
        mounted = mount / "Freefall Desktop.app"
        run("codesign", "--verify", "--strict", "--deep", "--all-architectures", mounted)
        assert architecture(mounted / "Contents/MacOS/freefall-desktop") == a.arch
        assert architecture(mounted / "Contents/Helpers/Freefall Executor.app/Contents/MacOS/FreefallExecutor") == a.arch
        assert architecture(mounted / brain.BRAIN_DIR / brain.PY_REL) == a.arch
        assert plistlib.loads((mounted / "Contents/Info.plist").read_bytes())["CFBundleShortVersionString"] == "0.5.7"
        if a.cross:
            verify_macho(brain, mounted / brain.BRAIN_DIR)
        else:
            run(mounted / "Contents/MacOS/freefall-desktop", "--desktop-self-test", timeout=60)
            run(mounted / "Contents/MacOS/freefall-desktop", "--desktop-ui-test", timeout=60)
    finally:
        run("hdiutil", "detach", mount)
    (dist / "SHA256SUMS").write_text(f"{sha(dmg)}  {dmg.name}\n")
    head = subprocess.check_output(["git", "-C", a.root, "rev-parse", "HEAD"], text=True).strip()
    scope = "Cross-built on Intel. ARM64 runtime, helper, app and mounted DMG architecture/signatures were checked statically. ARM code was not executed: native app launch, WKWebView, runtime imports and TCC remain unverified." if a.cross else "Mounted app integrity, native metadata and WKWebView UI-load checks passed."
    (dist / "BUILD.txt").write_text(f"Freefall Desktop 0.5.7\nArchitecture: {a.arch}\nSource: {head}\nShared 0.5.7 product r3: 691983d2f4e1d5d0ebb54c90f5ea35d693afc7df\nShared r3 test revision: 71aa6b5c9c8c657c15da3dbcd7a9377618e1232f\nCore: 88520b21c6afdb85ad616d3486ca6cf988a40eeb + timer patch {TIMER_HASH}\nRuntime: {brain.RUNTIME['asset']} ({brain.RUNTIME['sha256']})\nAd hoc signed CI candidate only, not notarized. {scope} No capture, model call, or TCC UI exercised.\n")

if __name__ == "__main__":
    main()

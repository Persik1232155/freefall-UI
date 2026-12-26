import argparse
import hashlib
import importlib.util
import json
import tomllib
import os
import plistlib
import shutil
import subprocess
from pathlib import Path

APPEARANCE_HASH = "6f1211defd10e550bbfce995a2cc7b2eb93f9dcc4ff70121ba760a04fbf69c00"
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
    parser.add_argument("--companion-manifest", type=Path)
    a = parser.parse_args()
    for name in ("root", "upstream", "executor", "shell", "work"):
        setattr(a, name, getattr(a, name).resolve())
    assert os.uname().sysname == "Darwin"
    assert os.uname().machine == ("x86_64" if a.cross else a.arch)
    assert architecture(a.executor) == architecture(a.shell) == a.arch
    version = tomllib.loads((a.root / "desktop/src-tauri/Cargo.toml").read_text())["package"]["version"]
    assert version == json.loads((a.root / "desktop/src-tauri/tauri.conf.json").read_text())["version"]
    build = str(sum(int(n)*100**(2-i) for i,n in enumerate(version.split("."))))
    assert a.cross or a.companion_manifest is not None
    appearance = a.root / "desktop/core-patches/upstream-macos-ghost-appearance.patch"
    assert sha(appearance) == APPEARANCE_HASH
    run("git", "-C", a.upstream, "apply", "--reverse", "--check", appearance)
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
                 CFBundleShortVersionString=version, CFBundleVersion=build, LSUIElement=False)
    make_bundle(app, a.shell, outer, resources / "AppIcon.icns")
    helper = app / "Contents/Helpers/Freefall Executor.app"
    info.update(CFBundleName="Freefall Executor", CFBundleDisplayName="Freefall Executor",
                CFBundleIdentifier="run.freefall.desktop.community.executor", CFBundleExecutable="FreefallExecutor",
                CFBundleShortVersionString=version, CFBundleVersion=build, LSUIElement=True)
    make_bundle(helper, a.executor, info, resources / "AppIcon.icns")
    shutil.copy2(a.upstream / "src/freefall/model_picks.json", helper / "Contents/Resources/model_picks.json")
    shutil.copy2(a.root / "desktop/LICENSE-UPSTREAM", app / "Contents/Resources/LICENSE-UPSTREAM")
    shutil.copy2(a.root / "desktop/LICENSE-OPENCODE", app / "Contents/Resources/LICENSE-OPENCODE")
    companion = app / "Contents/Resources/resources/opencode-companion"
    if a.companion_manifest:
        a.companion_manifest = a.companion_manifest.resolve()
        original = a.root / "desktop/src-tauri/resources/opencode-companion"
        shutil.copytree(original, companion, symlinks=True)
        run("python3", a.root / "desktop/scripts/verify-opencode-companion.py", companion, a.companion_manifest)
        for name in ("runtime/node", "runtime/opencode"):
            assert architecture(companion / name) == a.arch
            run("codesign", "--verify", "--strict", companion / name)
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
    build_needles = brain.root_needles(a.upstream) + brain.root_needles(a.root) + brain.root_needles(a.work)
    found = brain.leaks(app, build_needles)
    third_party = {companion / "runtime/node", companion / "runtime/opencode"} if a.companion_manifest else set()
    home_needles = brain.home_needles()
    for path in brain.own_files(app):
        if path in third_party:
            continue
        data = path.read_bytes()
        if any(needle in data for needle in home_needles):
            found.append(str(path.relative_to(app)))
    if found:
        raise SystemExit("Build path or user home path found in app: " + "\n".join(sorted(set(found))[:20]))
    run("codesign", "--verify", "--strict", "--deep", "--all-architectures", app)
    if not a.cross:
        run(app / "Contents/MacOS/freefall-desktop", "--desktop-self-test", timeout=60)
    (stage / "Applications").symlink_to("/Applications")
    dist = a.work / "artifacts"
    dist.mkdir()
    suffix = "cross-built-candidate" if a.cross else "candidate"
    dmg = dist / f"Freefall-Desktop-{version}-macos-{a.arch}-{suffix}.dmg"
    run("hdiutil", "create", "-quiet", "-volname", f"Freefall Desktop {version}", "-srcfolder", stage,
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
        assert plistlib.loads((mounted / "Contents/Info.plist").read_bytes())["CFBundleShortVersionString"] == version
        if a.companion_manifest:
            run("python3", a.root / "desktop/scripts/verify-opencode-companion.py", mounted / "Contents/Resources/resources/opencode-companion", a.companion_manifest)
        if a.cross:
            verify_macho(brain, mounted / brain.BRAIN_DIR)
        else:
            run(mounted / "Contents/MacOS/freefall-desktop", "--desktop-self-test", timeout=60)
            run(mounted / "Contents/MacOS/freefall-desktop", "--desktop-ui-test", timeout=60)
            run(mounted / "Contents/Helpers/Freefall Executor.app/Contents/MacOS/FreefallExecutor", "--desktop-native-test", "--desktop-permissions-report", timeout=60)
    finally:
        run("hdiutil", "detach", mount)
    (dist / "SHA256SUMS").write_text(f"{sha(dmg)}  {dmg.name}\n")
    head = subprocess.check_output(["git", "-C", a.root, "rev-parse", "HEAD"], text=True).strip()
    scope = "Cross-built on Intel. ARM64 runtime, helper, app and mounted DMG architecture/signatures were checked statically. ARM code was not executed: native app launch, WKWebView, runtime imports and TCC remain unverified." if a.cross else "Mounted app integrity, native metadata, WKWebView UI-load, and read-only executor TCC status checks passed; live desktop task remains unverified."
    (dist / "BUILD.txt").write_text(f"Freefall Desktop {version}\nArchitecture: {a.arch}\nSource: {head}\nShared candidate source: {head}\nCore: 88520b21c6afdb85ad616d3486ca6cf988a40eeb + timer patch {TIMER_HASH}\nNative Swift appearance patch: {APPEARANCE_HASH}\nRuntime: {brain.RUNTIME['asset']} ({brain.RUNTIME['sha256']})\nAd hoc signed CI candidate only, not notarized. {scope} No capture, model call, or TCC UI exercised.\n")

if __name__ == "__main__":
    main()

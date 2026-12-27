#!/usr/bin/env python3
"""Publish only the two exact verified 0.5.8 staging artifacts."""
import hashlib
import json
import os
import pathlib
import re
import shutil
import stat
import subprocess
import tempfile
import urllib.parse
import zipfile

REPO = "Persik1232155/freefall-UI"
TAG = "desktop-v0.5.8"
BRANCH = "release-0.5.8"
LINUX_SOURCE = "e71ce305729eabf9ad3d06e3380f699de7bdaf34"
WINDOWS_SOURCE = "bad3f75835bfc8a7dda2418b7db451a0d0bd1951"
LINUX_RUN = 52032226364
WINDOWS_RUN = 52032318245
LINUX_FILES = {
    "Freefall-Desktop-0.5.8-linux-x86_64-r5.AppImage",
    "freefall-desktop-bin-0.5.8-5-x86_64.pkg.tar.zst",
    "SHA256SUMS-desktop-0.5.8-r5.txt",
    "CORE-BUILD-linux.txt",
    "FREEFALL-LINUX-DEVELOPMENT.json",
}
WINDOWS_FILES = {
    "Freefall-Desktop-0.5.8-integrity-repair-DEV-windows-x86_64-setup.exe",
    "SHA256SUMS-windows-0.5.8.txt",
    "CORE-BUILD-windows.txt",
    "opencode-companion.manifest",
    "WINDOWS-VERIFICATION.json",
}
PLATFORM_SOURCES = {"linux": LINUX_SOURCE, "windows": WINDOWS_SOURCE}
SHA = re.compile(r"[a-f0-9]{64}\Z")
API = f"repos/{REPO}"

def check(condition, message):
    if not condition:
        raise RuntimeError(message)

def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def digest(path):
    return {"size": path.stat().st_size, "sha256": sha(path)}

def api(route, method="GET", body=None):
    cmd = ["gh", "api", "--method", method, "-H", "Accept: application/vnd.github+json", route]
    if body is not None:
        cmd += ["--input", "-"]
    result = subprocess.run(cmd, input=None if body is None else json.dumps(body),
                            capture_output=True, text=True, check=False)
    check(result.returncode == 0, f"GitHub API {method} operation failed")
    return json.loads(result.stdout) if result.stdout else None

def curl_file(url, output, upload=None):
    cmd = ["curl", "--fail", "--silent", "--show-error", "--proto", "=https",
           "--tlsv1.2", "--connect-timeout", "20", "--max-time", "600",
           "-H", "Authorization: Bearer " + os.environ["GH_TOKEN"]]
    if upload is None:
        cmd += ["--location", "-H", "Accept: application/vnd.github+json",
                "--output", str(output), url]
    else:
        cmd += ["--request", "POST", "-H", "Content-Type: application/octet-stream",
                "--data-binary", "@" + str(upload), "--output", str(output), url]
    result = subprocess.run(cmd, check=False, capture_output=True)
    check(result.returncode == 0, "GitHub file transfer failed")

def unpack_verified(run, source, branch, expected_name, expected_files, root):
    run_info = api(f"{API}/actions/runs/{run}")
    check(run_info["head_sha"] == source and run_info["head_branch"] == branch
          and run_info["status"] == "completed" and run_info["conclusion"] == "success"
          and run_info["event"] == "push" and int(run_info["run_attempt"]) == 1,
          "Staging run identity or conclusion mismatch")
    response = api(f"{API}/actions/runs/{run}/artifacts?per_page=100")
    check(response["total_count"] == 1, "Staging run must have exactly one artifact")
    item = response["artifacts"][0]
    wf = item.get("workflow_run") or {}
    check(item["name"] == expected_name and item["expired"] is False
          and wf.get("id") == run and wf.get("head_sha") == source
          and wf.get("head_branch") == branch,
          "Artifact does not belong to the exact verified run")
    d = item.get("digest")
    check(isinstance(d, str) and d.startswith("sha256:") and SHA.fullmatch(d[7:]),
          "Missing authoritative artifact digest")
    archive = root / "artifact.zip"
    curl_file(f"https://api.github.com/{API}/actions/artifacts/{int(item['id'])}/zip", archive)
    check(sha(archive) == d[7:], "Downloaded artifact archive digest mismatch")
    out = root / "files"
    out.mkdir()
    with zipfile.ZipFile(archive) as z:
        infos = z.infolist()
        check(len(infos) == len(expected_files)
              and {i.filename for i in infos} == expected_files,
              "Artifact contains unexpected, duplicate or missing files")
        for info in infos:
            mode = (info.external_attr >> 16) & 0xFFFF
            check(not info.is_dir() and stat.S_IFMT(mode) in (0, stat.S_IFREG)
                  and 0 < info.file_size < 1024**3,
                  "Rejected unsafe artifact archive member")
            with z.open(info) as inp, (out / info.filename).open("xb") as dest:
                shutil.copyfileobj(inp, dest, length=1024**2)
            check((out / info.filename).stat().st_size == info.file_size,
                  "Archive member size mismatch")
    archive.unlink()
    return out, {"run_id": run, "source_commit": source, "artifact_sha256": d[7:],
                 "artifact_id": item["id"], "artifact_name": item["name"]}

def sums(path):
    result = {}
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        m = re.fullmatch(r"([a-f0-9]{64}) [ *]([A-Za-z0-9._-]+)", line)
        check(m is not None and m[2] not in result, "Invalid source checksum manifest")
        result[m[2]] = m[1]
    return result

def verify_linux(path):
    proof = json.loads((path / "FREEFALL-LINUX-DEVELOPMENT.json").read_text())
    check(proof["source"] == LINUX_SOURCE and proof["run"] == LINUX_RUN
          and proof["packageIntegrity"] is True and proof["nativeX11FixturePassed"] is True
          and proof["nativeGhostHideAck"] is True and proof["archInstalledRelaunch"] is True
          and proof["actualModelTested"] is False and proof["realModelCertification"] is False
          and proof["stockHyprlandNativeVerified"] is False
          and proof["deterministicProtocolFixturesOnly"] is True
          and proof["waylandEvidence"]["nativeCoreFailClosed"] is True,
          "Linux final proof scope mismatch")
    direct = proof["actualGui"]
    check(all(direct[k] is True for k in (
        "launchIntegrity", "directConfigured", "scopeRefusal", "recipientRefusal",
        "twoWindowAction", "nativeGhost", "coordinateButtonAction", "stop", "relaunch",
        "expenseUnknownAfterRefusal", "expenseUnknownUnpriced")),
        "Linux direct native receipts incomplete")
    launcher = proof["launcherGui"]
    check(all(launcher[k] is True for k in (
        "launchIntegrity", "directConfigured", "scopeRefusal", "recipientRefusal",
        "stop", "launcherGlobalStop", "launcherCloseRace", "launcherHeldModelStop", "relaunch")),
        "Linux launcher receipts incomplete")
    privacy = launcher["nextCommandPrivacy"]
    check(all(privacy[k] is True for k in (
        "freshActualFrame", "freshActualAX", "physicalMarkerExact", "blackMask",
        "markerAbsentReceiver", "pointerFocusUnchanged", "panelStopPeerClosed",
        "draftTransferred", "freshScopeRecipientCancel", "draftRestored"))
        and privacy["independentActionCount"] == [1, 0] and privacy["additionalPosts"] == 0,
        "Linux actual next-command privacy proof incomplete")
    check(all(proof["openCodeGui"][k] is True for k in
              ("launchIntegrity", "openCodeModel", "remoteRefusal")),
          "Linux OpenCode receipts incomplete")
    check(set(proof["assets"]) == LINUX_FILES - {"FREEFALL-LINUX-DEVELOPMENT.json"},
          "Linux proof asset list mismatch")
    for name, metadata in proof["assets"].items():
        check(metadata == digest(path / name), "Linux staged file digest mismatch")
    package_names = {"Freefall-Desktop-0.5.8-linux-x86_64-r5.AppImage",
                     "freefall-desktop-bin-0.5.8-5-x86_64.pkg.tar.zst"}
    check(sums(path / "SHA256SUMS-desktop-0.5.8-r5.txt") ==
          {n: sha(path / n) for n in package_names}, "Linux package checksum mismatch")
    return proof

def verify_windows(path):
    proof = json.loads((path / "WINDOWS-VERIFICATION.json").read_text(encoding="utf-8-sig"))
    check(proof["schema"] == "freefall-windows-verified-staging-v1"
          and proof["source_commit"] == WINDOWS_SOURCE
          and proof["product_parent"] == "2d5462d8bb546b6f7d86602e6b0e7f24213fbc4e"
          and proof["launcher_fixture_blob"] == "2a94e8655b4bb04d0831da91ddcb84b58fe72e13"
          and int(proof["run_id"]) == WINDOWS_RUN and int(proof["run_attempt"]) == 1,
          "Windows final proof source identity mismatch")
    check(proof["verified"] ==
          "exact package payload and native runtime, clean install, versioned upgrade, prior uninstall race, trusted repair, tamper rejection, six Diagnostics integrity receipts, physical model selection and persistence, idle accessible cost groups, elevated readiness failclosed, actual global shortcut and single-input readback"
          and proof["limitation"] ==
          "Hosted elevated Windows only; ordinary active capture, active next-command privacy and real model inference unverified",
          "Windows proof scope mismatch")
    files = WINDOWS_FILES - {"WINDOWS-VERIFICATION.json"}
    check(set(proof["file_sha256"]) == files, "Windows proof file list mismatch")
    for name, expected in proof["file_sha256"].items():
        check(SHA.fullmatch(expected) and sha(path / name) == expected,
              "Windows staged file digest mismatch")
    name = "Freefall-Desktop-0.5.8-integrity-repair-DEV-windows-x86_64-setup.exe"
    check(proof["installer_sha256"] == sha(path / name)
          and sums(path / "SHA256SUMS-windows-0.5.8.txt") == {name: proof["installer_sha256"]}
          and SHA.fullmatch(proof["packaged_shell_sha256"]),
          "Windows package checksum mismatch")
    return proof

def body():
    return f"""Freefall Desktop 0.5.8 — Windows and Linux X11

### Downloads
- Windows x86_64: NSIS setup executable.
- Linux x86_64: AppImage or Arch package.
- SHA256SUMS and a combined verification record accompany the binaries.

### Verified scope and limitations
- Linux X11: native cursor, consent/refusal, Stop, OpenCode, next-command privacy, unpriced cost indicators and Arch install/relaunch were verified using deterministic local protocol fixtures. Wayland active control is blocked; native Hyprland global shortcut and desktop control are not verified/supported by this build.
- Windows: installer/upgrade/repair/integrity, model persistence, cost indicators and Ctrl+Shift+Space launcher input/close passed. Hosted Windows is elevated; ordinary active desktop capture/actions and active next-command privacy were not verified.
- macOS is not included. A successfully completed task using a real LLM and actual billed costs have not been verified. Cost indicators do not invent a price when none is reported.

### Exact platform sources and build evidence
- Linux source: https://github.com/{REPO}/tree/{LINUX_SOURCE}
- Windows source: https://github.com/{REPO}/tree/{WINDOWS_SOURCE}
- Linux verification: https://github.com/{REPO}/actions/runs/{LINUX_RUN}
- Windows verification: https://github.com/{REPO}/actions/runs/{WINDOWS_RUN}

The release tag contains the Linux source and the cross-platform source map. The Windows binary comes from the exact Windows source linked above rather than an untested merged tree.

Кратко: релиз содержит проверенные сборки Windows и Linux X11. macOS и нативный Hyprland не подтверждены; активное управление обычной Windows-сессией и успешное выполнение задачи реальной моделью пока не проверены.
"""

def publish(out):
    release_sha = os.environ["GITHUB_SHA"]
    check(os.environ["GITHUB_REPOSITORY"] == REPO
          and os.environ["GITHUB_REF"] == f"refs/heads/{BRANCH}"
          and os.environ["GITHUB_EVENT_NAME"] == "push"
          and os.environ["GITHUB_RUN_ATTEMPT"] == "1"
          and re.fullmatch(r"[a-f0-9]{40}", release_sha), "Unexpected publication environment")
    files = sorted(out.iterdir())
    required = {"Freefall-Desktop-0.5.8-linux-x86_64.AppImage",
                "freefall-desktop-bin-0.5.8-5-x86_64.pkg.tar.zst",
                "Freefall-Desktop-0.5.8-windows-x86_64-setup.exe",
                "SHA256SUMS-0.5.8.txt", "VERIFICATION-0.5.8.json"}
    check({f.name for f in files} == required and all(f.is_file() for f in files),
          "Unexpected release file set")
    expected = {f.name: digest(f) for f in files}
    existing = api(f"{API}/releases?per_page=100")
    check(len(existing) < 100, "Release list exceeded bounded inventory")
    candidates = [r for r in existing if r.get("tag_name") == TAG]
    refs = api(f"{API}/git/matching-refs/tags/{TAG}")
    check(not any(r["ref"] == "refs/tags/" + TAG for r in refs),
          "Final tag already exists; no overwrite")
    data = {"tag_name": TAG, "target_commitish": release_sha,
            "name": "Freefall Desktop 0.5.8 (Windows & Linux X11)",
            "body": body(), "draft": True, "prerelease": False}
    if candidates:
        check(len(candidates) == 1 and candidates[0]["draft"] is True
              and not candidates[0]["assets"] and not candidates[0].get("immutable", False),
              "Existing final draft is not exactly one empty editable draft")
        rid = int(candidates[0]["id"])
        draft = api(f"{API}/releases/{rid}", "PATCH", data)
    else:
        draft = api(f"{API}/releases", "POST", data)
        rid = int(draft["id"])
    check(draft["draft"] is True and draft["tag_name"] == TAG
          and draft["target_commitish"] == release_sha and not draft["assets"],
          "Final draft identity or emptiness mismatch")
    with tempfile.TemporaryDirectory() as td:
        response_file = pathlib.Path(td) / "upload-response.json"
        for path in files:
            curl_file(f"https://uploads.github.com/{API}/releases/{rid}/assets?"
                      + urllib.parse.urlencode({"name": path.name}), response_file, path)
            uploaded = json.loads(response_file.read_text())
            check(uploaded["name"] == path.name and uploaded["state"] == "uploaded"
                  and uploaded["size"] == expected[path.name]["size"]
                  and uploaded["digest"] == "sha256:" + expected[path.name]["sha256"],
                  "Uploaded asset receipt mismatch")
    def check_assets(release):
        assets = release["assets"]
        check(len(assets) == len(expected) and {a["name"] for a in assets} == set(expected),
              "Release asset list mismatch")
        for asset in assets:
            d = expected[asset["name"]]
            check(asset["state"] == "uploaded" and asset["size"] == d["size"]
                  and asset["digest"] == "sha256:" + d["sha256"],
                  "Release asset digest mismatch")
    draft = api(f"{API}/releases/{rid}")
    check(draft["draft"] is True and draft["target_commitish"] == release_sha,
          "Draft changed before publication")
    check_assets(draft)
    final = api(f"{API}/releases/{rid}", "PATCH",
                {"draft": False, "prerelease": False, "make_latest": "true"})
    check(final["draft"] is False and final["prerelease"] is False
          and final["tag_name"] == TAG and final["published_at"], "Release not published")
    check_assets(final)
    tag = api(f"{API}/git/ref/tags/{TAG}")
    check(tag["object"]["sha"] == release_sha and tag["object"]["type"] == "commit",
          "Release tag target mismatch")
    latest = api(f"{API}/releases/latest")
    check(latest["id"] == rid and latest["tag_name"] == TAG, "Release not marked latest")
    print("VERIFIED_PUBLIC_RELEASE", TAG)
    print(json.dumps(expected, sort_keys=True))

def main():
    check(os.environ.get("GITHUB_REPOSITORY") == REPO
          and os.environ.get("GITHUB_REF") == f"refs/heads/{BRANCH}"
          and os.environ.get("GITHUB_EVENT_NAME") == "push"
          and os.environ.get("GITHUB_RUN_ATTEMPT") == "1", "Unexpected workflow context")
    with tempfile.TemporaryDirectory(prefix="freefall-release-") as directory:
        root = pathlib.Path(directory)
        linux_root = root / "linux"
        windows_root = root / "windows"
        linux_root.mkdir()
        windows_root.mkdir()
        linux, la = unpack_verified(LINUX_RUN, LINUX_SOURCE, "linux-hyprland-safe-failclosed-058",
                                   f"freefall-linux-0.5.8-verified-{LINUX_RUN}", LINUX_FILES, linux_root)
        windows, wa = unpack_verified(WINDOWS_RUN, WINDOWS_SOURCE, "verify-windows-combined-next-cost-058",
                                     f"freefall-windows-0.5.8-verified-{WINDOWS_RUN}", WINDOWS_FILES, windows_root)
        lp, wp = verify_linux(linux), verify_windows(windows)
        out = root / "release"
        out.mkdir()
        mapping = {
            "Freefall-Desktop-0.5.8-linux-x86_64.AppImage":
                linux / "Freefall-Desktop-0.5.8-linux-x86_64-r5.AppImage",
            "freefall-desktop-bin-0.5.8-5-x86_64.pkg.tar.zst":
                linux / "freefall-desktop-bin-0.5.8-5-x86_64.pkg.tar.zst",
            "Freefall-Desktop-0.5.8-windows-x86_64-setup.exe":
                windows / "Freefall-Desktop-0.5.8-integrity-repair-DEV-windows-x86_64-setup.exe",
        }
        published_files = {}
        for name, source in mapping.items():
            dest = out / name
            shutil.copyfile(source, dest)
            check(digest(dest) == digest(source), "Release binary changed during copy")
            published_files[name] = {**digest(dest), "staged_filename": source.name}
        (out / "SHA256SUMS-0.5.8.txt").write_text(
            "".join(f"{metadata['sha256']}  {name}\n"
                    for name, metadata in sorted(published_files.items())), encoding="utf-8")
        record = {"release": TAG, "release_source_commit": os.environ["GITHUB_SHA"],
                  "platform_sources": PLATFORM_SOURCES, "published_binaries": published_files,
                  "linux": {"artifact": la, "verification": lp,
                            "core_build": (linux / "CORE-BUILD-linux.txt").read_text()},
                  "windows": {"artifact": wa, "verification": wp,
                              "core_build": (windows / "CORE-BUILD-windows.txt").read_text(),
                              "companion_manifest": digest(windows / "opencode-companion.manifest")}}
        (out / "VERIFICATION-0.5.8.json").write_text(
            json.dumps(record, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        publish(out)

if __name__ == "__main__":
    main()

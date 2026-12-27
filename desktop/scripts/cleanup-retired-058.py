import json
import os
import re
import subprocess
from pathlib import Path
from urllib.parse import quote

REPO = "Persik1232155/freefall-UI"
FINAL = "desktop-v0.5.8"
FINAL_COMMIT = "399dec84b51394f0d2fccceb66fa938ff886f72b"
WINDOWS = "bad3f75835bfc8a7dda2418b7db451a0d0bd1951"
LINUX = "e71ce305729eabf9ad3d06e3380f699de7bdaf34"
ARCHIVE = "36a8cc26d232cdbc2231b41214732e7fc93ad21d"
CUTOFF = "2026-12-27T00:31:30Z"
EXPECTED_ASSETS = {
    "Freefall-Desktop-0.5.8-linux-x86_64.AppImage",
    "freefall-desktop-bin-0.5.8-5-x86_64.pkg.tar.zst",
    "Freefall-Desktop-0.5.8-windows-x86_64-setup.exe",
    "SHA256SUMS-0.5.8.txt",
    "VERIFICATION-0.5.8.json",
}

def must(condition, label):
    if not condition:
        raise RuntimeError(label)

def api(path, method="GET"):
    result = subprocess.run(
        ["gh", "api", "--method", method, f"repos/{REPO}/{path}"],
        check=False, capture_output=True, text=True,
    )
    if result.returncode:
        # Never write private release URLs, IDs or API bodies into public logs.
        raise RuntimeError(f"GitHub API {method} failed")
    return json.loads(result.stdout) if result.stdout.strip() else None

def ref(kind, name):
    return api(f"git/ref/{kind}/{quote(name, safe='')}")["object"]["sha"]

def list_releases():
    releases = api("releases?per_page=100")
    must(len(releases) < 100, "Release pagination required")
    return releases

def eligible(release):
    name = release.get("name") or ""
    tag = release.get("tag_name") or ""
    return (
        tag != FINAL and (release["draft"] or release["prerelease"])
        and "Freefall Desktop 0.5.8" in name
        and (tag.startswith("desktop-v0.5.8-") or
             (release["draft"] and tag.startswith("untagged-")))
        and release["created_at"] < CUTOFF
    )

def final_release():
    release = api(f"releases/tags/{FINAL}")
    must(not release["draft"] and not release["prerelease"], "Final release not public stable")
    must(api("releases/latest")["id"] == release["id"], "Final release is not latest")
    must(ref("tags", FINAL) == FINAL_COMMIT, "Final source tag differs")
    assets = release["assets"]
    must({x["name"] for x in assets} == EXPECTED_ASSETS and len(assets) == 5,
         "Final release asset inventory differs")
    must(all(x["state"] == "uploaded" and x["size"] > 0 and
             re.fullmatch(r"sha256:[a-f0-9]{64}", x.get("digest") or "") for x in assets),
         "Final release asset size/digest missing")
    return {a["name"]: (a["size"], a["digest"]) for a in assets}

def main():
    must(os.environ["GITHUB_REPOSITORY"] == REPO, "Wrong repository")
    must(os.environ["GITHUB_REF"] == "refs/heads/archive-0.5.8-tests", "Wrong branch")
    initial_assets = final_release()
    must(ref("heads", "release-0.5.8") == FINAL_COMMIT, "Linux release source not preserved")
    must(ref("heads", "release-windows-0.5.8") == WINDOWS, "Windows release source not preserved")
    must(ref("heads", "archive-0.5.8-tests") == os.environ["GITHUB_SHA"], "Archive branch differs")
    manifest = json.loads(Path("RETIRED-TEST-REFS-0.5.8.json").read_text())
    must(manifest["schema"] == 1 and len(manifest["refs"]) == 62, "Archive manifest differs")
    # Verify exact preserved parents through the archive chain; not a merged build.
    contained = set()
    parent = ARCHIVE
    for _ in range(7):
        commit = api(f"git/commits/{parent}")
        parents = [x["sha"] for x in commit["parents"]]
        must(len(parents) >= 2, "Archive chain incomplete")
        contained.update(parents[1:])
        parent = parents[0]
    must(parent == "b6e3c08a2789ea2f44e246db0147247d94845387", "Archive base differs")
    must(all(x["sha"] in contained for x in manifest["refs"] + manifest["dev_tags"]),
         "Archive does not contain every retired source")
    targets = {x["name"]: x["sha"] for x in manifest["refs"]}
    targets.update({
        "linux-hyprland-safe-failclosed-058": LINUX,
        "verify-windows-combined-next-cost-058": WINDOWS,
    })
    must(not (set(targets) & {"main", "desktop-windows", "desktop-macos",
                             "release-0.5.8", "release-windows-0.5.8", "archive-0.5.8-tests"}),
         "Stable ref in deletion scope")
    branches = api("branches?per_page=100")
    must(len(branches) < 100, "Branch pagination required")
    actual = {x["name"]: x for x in branches}
    must(all(n not in actual or (actual[n]["commit"]["sha"] == s and not actual[n]["protected"])
             for n, s in targets.items()), "Retired branch changed or protected; stop")
    prs = api("pulls?state=open&per_page=100")
    must(len(prs) < 100 and not any(p["head"]["ref"] in targets or p["base"]["ref"] in targets
                                   for p in prs), "Open pull request references retired branches")
    for status in ("queued", "in_progress", "waiting", "pending", "requested"):
        checks = api(f"actions/runs?status={status}&per_page=100")
        must(checks["total_count"] < 100 and not any(r["head_branch"] in targets
              for r in checks["workflow_runs"]), "Retired branch has an active workflow")
    # Only current, known generated 0.5.8 candidates, never the final release.
    releases = list_releases()
    obsolete = [r for r in releases if eligible(r)]
    must(len(obsolete) == 10, "Obsolete release inventory changed; stop before deletion")
    # Preflight dev tag identities before any destructive operation.
    for x in manifest["dev_tags"]:
        must(ref("tags", x["name"]) == x["sha"], "Retired tag changed")
    for r in obsolete:
        current = api(f"releases/{r['id']}")
        must(eligible(current) and current["id"] == r["id"], "Release changed since preflight")
        api(f"releases/{r['id']}", "DELETE")
    must(not any(eligible(r) for r in list_releases()), "Retired releases remain")
    must(final_release() == initial_assets, "Final release changed")
    for name, sha in targets.items():
        if name in actual:
            must(ref("heads", name) == sha, "Branch changed since preflight")
            api(f"git/refs/heads/{quote(name, safe='')}", "DELETE")
    for x in manifest["dev_tags"]:
        must(ref("tags", x["name"]) == x["sha"], "Tag changed since preflight")
        api(f"git/refs/tags/{quote(x['name'], safe='')}", "DELETE")
    branches = api("branches?per_page=100")
    must(not (set(targets) & {x["name"] for x in branches}), "Retired branches remain")
    must(final_release() == initial_assets, "Final release changed")
    print(f"Verified final assets unchanged; removed {len(obsolete)} obsolete test releases, "
          f"{sum(x in actual for x in targets)} retired branches and {len(manifest['dev_tags'])} dev tags.")
    print("Source ancestry preserved; main and platform release refs untouched.")

if __name__ == "__main__":
    main()

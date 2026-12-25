import json
import os
import shutil
import subprocess
import tarfile
from pathlib import Path

HOST_ASSET = "cpython-3.13.18+20261124-x86_64-apple-darwin-install_only_stripped.tar.gz"
HOST_SHA = "bb16e167ec9e38368118ce3e43ba2c7852fea2cdba16e1852555a8997747f78a"

def extract(brain, archive, directory):
    directory.mkdir(parents=True)
    with tarfile.open(archive) as tar:
        tar.extractall(directory, members=list(brain._safe_members(tar)), filter="data")

def host_runtime(brain, work):
    runtime, url = dict(brain.RUNTIME), brain.RUNTIME_URL
    try:
        brain.RUNTIME.update(asset=HOST_ASSET, sha256=HOST_SHA)
        brain.RUNTIME_URL = "https://github.com/astral-sh/python-build-standalone/releases/download/20261124/" + HOST_ASSET.replace("+", "%2B")
        archive = brain.fetch(work / "cache")
    finally:
        brain.RUNTIME.clear()
        brain.RUNTIME.update(runtime)
        brain.RUNTIME_URL = url
    extract(brain, archive, work / "host")
    py = work / "host" / brain.PY_REL
    assert subprocess.check_output(["lipo", "-archs", py], text=True).strip() == "x86_64"
    assert subprocess.check_output([py, "--version"], text=True).strip() == "Python 3.13.18"
    return py

def verify_macho(brain, directory, architecture="arm64"):
    libraries, executables = brain.macho_files(directory)
    assert libraries and executables
    paths = set(libraries + executables)
    paths.update(p.resolve() for p in directory.rglob("*") if p.is_file() and p.suffix in (".so", ".dylib"))
    for path in sorted(paths, key=str):
        assert path.resolve().is_relative_to(directory.resolve())
        archs = subprocess.check_output(["lipo", "-archs", path], text=True).split()
        if architecture not in archs:
            raise SystemExit(f"Wrong Mach-O architecture: {path.name}")
    print(f"Verified architecture for {len(paths)} runtime Mach-O files", flush=True)

def lock_text(pins, locked):
    return "".join(f"{name}=={version}" + "".join(f" --hash=sha256:{h}" for h in locked[name][1]) + "\n" for name, version in sorted(pins.items()))

def stage_cross(brain, app, work, upstream):
    work.mkdir(parents=True)
    host = host_runtime(brain, work)
    runtime = app / brain.BRAIN_DIR
    extract(brain, brain.fetch(work / "cache"), runtime)
    py = runtime / brain.PY_REL
    assert subprocess.check_output(["lipo", "-archs", py], text=True).strip() == "arm64"
    site = runtime / "python/lib/python3.13/site-packages"
    shutil.rmtree(site, ignore_errors=True)
    site.mkdir(parents=True)
    lock = upstream / "scripts/brain-lock.txt"
    runtime_pins = brain.pinned(upstream / "pyproject.toml")
    build_pins = brain.pinned(upstream / "pyproject.toml", build=True)
    pins = runtime_pins | build_pins
    locked = brain.parse_lock(lock.read_text())
    brain.check_lock(locked, pins)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("PIP_", "PYTHON"))}
    env.update(PIP_CONFIG_FILE=os.devnull, PIP_NO_INPUT="1", TMPDIR=str(work))
    wheels = work / "wheels"
    wheels.mkdir()
    target = ["--platform", "macosx_14_0_arm64", "--implementation", "cp", "--python-version", "3.13.18", "--abi", "cp313"]
    common = ["--disable-pip-version-check", "--no-cache-dir", "--no-deps"]
    def pip(action, *args):
        subprocess.run([host, "-I", "-m", "pip", action, *common, *map(str, args)], check=True, env=env, cwd=work)

    pip("download", "--require-hashes", "--only-binary=:all:", "--index-url", brain.INDEX_URL,
        "--dest", wheels, *target, "-r", lock)
    seen = set()
    for wheel in sorted(wheels.glob("*.whl")):
        name, version = wheel.name.split("-")[:2]
        name = brain._norm(name)
        if name in seen or name not in locked or version != locked[name][0] or brain.sha256(wheel) not in locked[name][1]:
            raise SystemExit(f"Wheel is not an exact locked package: {wheel.name}")
        seen.add(name)
    if seen != set(locked):
        raise SystemExit("Wheel set does not equal the original lock")
    report = work / "arm-report.json"
    pip("install", "--no-index", "--find-links", wheels, "--require-hashes", "--only-binary=:all:",
        "--no-compile", "--no-warn-script-location", "--target", site, *target, "--report", report, "-r", lock)
    rows = brain.check_report(json.loads(report.read_text()), pins)
    assert {r["name"] for r in rows} == set(pins)
    for row in rows:
        assert row["sha256"] in locked[row["name"]][1]

    build_lock = work / "build-lock.txt"
    build_lock.write_text(lock_text(build_pins, locked))
    pip("install", "--no-index", "--find-links", wheels, "--require-hashes", "--only-binary=:all:", "-r", build_lock)
    project = work / "project"
    shutil.copytree(upstream / "src", project / "src", ignore=shutil.ignore_patterns("__pycache__", "*.pyc", "*.egg-info"))
    for name in ("pyproject.toml", "README.md", "LICENSE"):
        shutil.copy2(upstream / name, project / name)
    project_wheels = work / "project-wheel"
    project_wheels.mkdir()
    pip("wheel", "--no-index", "--no-build-isolation", "--wheel-dir", project_wheels, project)
    built = list(project_wheels.glob("freefall-0.3.1-py3-none-any.whl"))
    assert len(built) == 1 and len(list(project_wheels.iterdir())) == 1
    install = work / "project-install"
    pip("install", "--no-index", "--no-compile", "--target", install, built[0])
    for name in ("freefall", "freefall-0.3.1.dist-info"):
        assert (install / name).is_dir() and not (site / name).exists()
        shutil.copytree(install / name, site / name)
    shutil.rmtree(site / "bin", ignore_errors=True)
    check = """
import importlib.metadata as md, json, sys
from pip._vendor.packaging.markers import default_environment
from pip._vendor.packaging.requirements import Requirement
from pip._vendor.packaging.utils import canonicalize_name
expected = json.loads(sys.argv[2])
packages = {}
for d in md.distributions(path=[sys.argv[1]]):
    n = canonicalize_name(d.metadata["Name"])
    assert n not in packages, n
    packages[n] = d
assert {n:d.version for n,d in packages.items()} == expected
env = default_environment() | {"sys_platform":"darwin", "platform_system":"Darwin", "platform_machine":"arm64", "os_name":"posix", "python_version":"3.13", "python_full_version":"3.13.18"}
for n,d in packages.items():
    for raw in d.requires or []:
        r = Requirement(raw)
        extras = ("", "local-stt") if n == "freefall" else ("",)
        if r.marker and not any(r.marker.evaluate(env | {"extra":e}) for e in extras):
            continue
        required = canonicalize_name(r.name)
        assert required in packages, f"{n}: missing {required}"
        assert r.specifier.contains(packages[required].version, prereleases=True), f"{n}: {raw}"
print(f"Verified metadata for {len(packages)} exact target distributions without importing ARM code")
"""
    subprocess.run([host, "-I", "-c", check, site, json.dumps(pins | {"freefall":"0.3.1"})], check=True, env=env, cwd=work)
    brain.strip_install_paths(runtime / "python")
    brain.prune(runtime / "python")
    subprocess.run([host, "-I", "-B", "-m", "compileall", "-f", "-q", "-j", "0",
                    "--invalidation-mode", "unchecked-hash", "-s", runtime / "python", "-p", "/",
                    runtime / "python/lib"], check=True, env=env, cwd=work, stdout=subprocess.DEVNULL)
    for script in (runtime / "python/bin").iterdir():
        if script.is_file() and not script.is_symlink() and script.name not in ("python3", "python3.13"):
            script.unlink()
    manifest = {
        "runtime": dict(brain.RUNTIME, url=brain.RUNTIME_URL),
        "python": brain.PY_REL,
        "freefall": {"version":"0.3.1", "commit":brain.git_head(upstream), "wheel_sha256":brain.sha256(built[0])},
        "dependencies": [r for r in rows if r["name"] in runtime_pins],
        "cross_build": {"host":"x86_64-apple-darwin", "target":"arm64-apple-darwin", "host_runtime_sha256":HOST_SHA,
                        "native_runtime_executed":False}
    }
    (runtime / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    verify_macho(brain, runtime)
    return runtime

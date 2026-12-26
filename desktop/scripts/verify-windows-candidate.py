import hashlib
import importlib.util
import pathlib
import sys
import subprocess

extract, candidate, manifest = map(pathlib.Path, sys.argv[1:4])
packages = sys.argv[4:] or ['msi','nsis']
assert packages and len(set(packages))==len(packages) and all(p in ('msi','nsis') for p in packages)
script = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('prepare', script/'prepare-windows-core.py')
prepare = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prepare)
provenance = (candidate/'CORE-BUILD-windows.txt').read_bytes()
fields = dict(line.split(': ',1) for line in provenance.decode('ascii').splitlines())
assert fields['Core'] == 'Freefall v0.3.1+desktop-timer.1'
assert fields['Upstream commit'] == '88520b21c6afdb85ad616d3486ca6cf988a40eeb'
assert fields['Timer patch SHA-256'] == '78e954c5a5ab084f900990597c459eeaf43274da5607acd8d3d4ad1dabe197d6'
assert fields['Observer patch SHA-256'] == '2603c509aa9976cc85dbe51ad4b0a7d631ebd11d6ac6a43132012ba0bb05f597'
assert fields['Fresh consent patch SHA-256'] == 'b7e869a41530ac922804fed31ccd2cc0cdeedf76fac2e88301fe204f8ec5c1c8'
assert fields['Original MSI SHA-256'] == prepare.MSI_SHA
assert fields['Desktop-background server patch SHA-256'] == '8d4b00c810cff7f7771f58a5531f6ecd690dc393448143b09c824d57174bbc36'
assert fields['Desktop-background candidate overlay SHA-256'] == hashlib.sha256((script.parent/'desktop-background-candidate-upstream/manifest.json').read_bytes()).hexdigest()
for line in (candidate/'SHA256SUMS-windows-0.5.8.txt').read_text().splitlines():
    digest, filename = line.split('  ',1)
    assert pathlib.Path(filename).name == filename
    with (candidate/filename).open('rb') as f:
        assert hashlib.file_digest(f,'sha256').hexdigest() == digest
leaf='w-'+fields['Windows core tree SHA-256'][:12]
assert fields['Windows core resource']==leaf
for package in (extract/name for name in packages):
    runtimes = [p for p in package.rglob(leaf) if p.is_dir() and p.parent.name=='core' and p.parent.parent.name=='resources']
    assert not any(p.is_dir() and p.parent.name=='core' and p.parent.parent.name=='resources' for p in package.rglob('windows'))
    assert len(runtimes) == 1
    core = runtimes[0]
    assert prepare.tree_digest(core) == (fields['Windows core tree SHA-256'],int(fields['Windows core files']))
    assert (core.parent/'WINDOWS-CORE-SHA256').read_text().strip() == fields['Windows core tree SHA-256']
    assert (core.parent/'CORE-BUILD.txt').read_bytes() == provenance
    with (core/'client/bin/freefall-windows.exe').open('rb') as f:
        assert hashlib.file_digest(f,'sha256').hexdigest() == fields['Windows client SHA-256']
    companions = [p for p in package.rglob('opencode-companion') if p.is_dir() and p.parent.name=='resources']
    assert len(companions) == 1
    subprocess.run([sys.executable,str(script/'verify-opencode-companion-windows.py'),str(companions[0].resolve()),str(manifest)],check=True)
    apps = list(package.rglob('freefall-desktop.exe'))
    assert len(apps) == 1 and apps[0].is_file()
    budget_spec=importlib.util.spec_from_file_location('budget',script/'windows-install-path-budget.py')
    budget=importlib.util.module_from_spec(budget_spec)
    budget_spec.loader.exec_module(budget)
    allowed,file_max,dir_max=budget.calculate(apps[0].parent/'resources')
    assert int(fields['Windows installer maximum path units'])<=allowed
    assert int(fields['Windows installer longest resource file units'])>=file_max
    assert int(fields['Windows installer longest resource directory units'])>=dir_max
    print('Verified exact extracted Windows install path budget',fields['Windows installer maximum path units'],file_max,dir_max)
    print('Verified extracted candidate, patched upstream core and all companion hashes:',package.name)

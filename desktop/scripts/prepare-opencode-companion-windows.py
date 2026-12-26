import hashlib
import json
import os
import pathlib
import shutil
import stat
import subprocess
import sys
import tempfile
import tarfile
import urllib.request
import zipfile

desktop = pathlib.Path(__file__).resolve().parents[1]
source = desktop / 'opencode-companion-source'
resource = desktop / 'src-tauri/resources/opencode-companion'
manifest = pathlib.Path(sys.argv[1]).absolute()
assert os.name == 'nt' and os.environ.get('PROCESSOR_ARCHITECTURE', '').upper() == 'AMD64'
assert not resource.exists() and not manifest.exists() and resource not in manifest.parents

def call(args, cwd, env, capture=False):
    return subprocess.run([str(x) for x in args], cwd=cwd, env=env, check=True, stdout=subprocess.PIPE if capture else None).stdout

def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()

with tempfile.TemporaryDirectory(prefix='freefall-node-') as name:
    work = pathlib.Path(name)
    archive = work / 'node.zip'
    urllib.request.urlretrieve('https://nodejs.org/dist/v24.24.0/node-v24.24.0-win-x64.zip', archive)
    assert sha(archive) == '97cde0e6f2bfc44422cdb37ea507ca06f257b8bd70852ee532d44684e46561fc'
    with zipfile.ZipFile(archive) as z:
        for i in z.infolist():
            assert not pathlib.PurePosixPath(i.filename).is_absolute() and '..' not in pathlib.PurePosixPath(i.filename).parts
        z.extractall(work)
    node_root = work / 'node-v24.24.0-win-x64'
    node = node_root / 'node.exe'
    npm = node_root / 'node_modules/npm/bin/npm-cli.js'
    env = {k:v for k,v in os.environ.items() if not k.upper().startswith(('NPM_CONFIG_', 'NODE_', 'OPENCODE_'))}
    for key in ('HOME','USERPROFILE','APPDATA','LOCALAPPDATA','TEMP','TMP'):
        p = work / key.lower()
        p.mkdir()
        env[key] = str(p)
    for key in ('user','global'):
        rc = work / f'{key}.npmrc'
        rc.write_text('')
        env[f'NPM_CONFIG_{key.upper()}CONFIG'] = str(rc)
    env.update(NPM_CONFIG_CACHE=str(work/'npm-cache'), NPM_CONFIG_REGISTRY='https://registry.npmjs.org',NPM_CONFIG_IGNORE_SCRIPTS='true')
    assert call([node,'--version'], work, env, True).strip() == b'v24.24.0'
    assert call([node,npm,'--version'], work, env, True).strip() == b'11.21.3'
    staged = work / 'opencode-companion'
    runtime = staged / 'runtime'
    runtime.mkdir(parents=True)
    shutil.copyfile(node,runtime/'node.exe')
    shutil.copyfile(node_root/'LICENSE',runtime/'LICENSE-Node.js')
    for f in ('companion.mjs','service-companion.mjs','portable-profile.mjs','package.json','package-lock.json','LICENSE-OpenCode','platform-manifest.json','README.md','audit.json'):
        (staged/f).write_bytes(subprocess.check_output(['git','show',f'HEAD:desktop/opencode-companion-source/{f}'],cwd=desktop.parent))
    assert sha(staged/'service-companion.mjs') == 'bdb6a4700339529918b5bd1006742fde679a5db48fc43d3e4f5ff5a570308e7b'
    assert sha(staged/'portable-profile.mjs') == 'bcd5f4bd91213505b52d0f727152e78fda68b12e9de8b83de313f1912395dca5'
    cli_archive = work/'opencode-267.tgz'
    urllib.request.urlretrieve('https://registry.npmjs.org/@opencode/cli-windows-x64/-/cli-windows-x64-2.6.7.tgz',cli_archive)
    assert sha(cli_archive)=='fa41f9ba7a8499cf438d10b076385dc5bbfb844d85cc0f32c9332f2af3a8616e'
    with tarfile.open(cli_archive,'r:gz') as tar:
        info=tar.getmember('package/package.json')
        binary=tar.getmember('package/bin/opencode.exe')
        assert info.isfile() and binary.isfile() and binary.size==273401224
        pkg=json.load(tar.extractfile(info))
        assert pkg['name']=='@opencode/cli-windows-x64' and pkg['version']=='2.6.7' and pkg['license']=='MIT'
        with (runtime/'opencode.exe').open('wb') as out:
            shutil.copyfileobj(tar.extractfile(binary),out)
    assert sha(runtime/'opencode.exe')=='0cdf1fac4df2697fee155a193063796b4c5fa95ab52afa68599c948c88f3482e'
    call([node,npm,'ci','--ignore-scripts','--no-audit','--no-fund','--omit=optional'],staged,env)
    fresh = call([node,npm,'audit','--omit=dev','--omit=optional','--json'],staged,env,True)
    assert json.loads(fresh)['metadata']['vulnerabilities']['total'] == 0
    script = work/'licenses.cjs'
    script.write_text("const fs=require('node:fs');const path=require('node:path');\nconst audit=JSON.parse(fs.readFileSync('audit.json'));if(audit.metadata?.vulnerabilities?.total!==0)throw new Error('Production audit not clean');\nconst lock=JSON.parse(fs.readFileSync('package-lock.json'));const manifest=[];\nfor(const [p,info] of Object.entries(lock.packages)){if(!p)continue;const dir=path.resolve(p);const pkg=JSON.parse(fs.readFileSync(path.join(dir,'package.json')));let licenses=fs.readdirSync(dir).filter(x=>/^(licen[cs]e|copying|notice)([._-]|$)/i.test(x));if(!licenses.length){if(pkg.name.startsWith('@opencode/')){fs.copyFileSync('LICENSE-OpenCode',path.join(dir,'LICENSE'));licenses=['LICENSE'];}else if(pkg.name.startsWith('@aws-sdk/')){fs.copyFileSync('node_modules/@aws-sdk/credential-providers/LICENSE',path.join(dir,'LICENSE'));licenses=['LICENSE'];}else if(pkg.name==='data-uri-to-buffer'){licenses=['README.md'];}else throw new Error('Missing license: '+pkg.name);}manifest.push({name:pkg.name,version:pkg.version,license:pkg.license,integrity:info.integrity,path:p,licenseFiles:licenses.map(x=>p+'/'+x)});}\nfs.writeFileSync('third-party-manifest.json',JSON.stringify(manifest,null,2)+'\\n');", encoding='utf-8')
    call([node,script],staged,env)
    files = {}
    for p in sorted(staged.rglob('*')):
        attributes = p.lstat().st_file_attributes
        assert not attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT, p
        if p.is_file():
            files[p.relative_to(staged).as_posix()]=sha(p)
        else:
            assert p.is_dir()
    assert len(files) == 7551
    manifest.parent.mkdir(parents=True,exist_ok=True)
    manifest.write_text(''.join(f'{digest}  {path}\n' for path,digest in sorted(files.items())),encoding='utf-8',newline='\n')
    resource.parent.mkdir(parents=True,exist_ok=True)
    resource.mkdir()
    powershell = pathlib.Path(os.environ['SystemRoot'])/'System32/WindowsPowerShell/v1.0/powershell.exe'
    sid = subprocess.check_output([str(powershell),'-NoProfile','-NonInteractive','-Command','[Security.Principal.WindowsIdentity]::GetCurrent().User.Value'],text=True).strip()
    assert sid.startswith('S-1-5-')
    subprocess.run(['icacls.exe',str(resource),'/inheritance:r','/grant:r',f'*{sid}:(OI)(CI)F','*S-1-5-18:(OI)(CI)F','*S-1-5-32-544:(OI)(CI)F'],check=True)
    shutil.copytree(staged,resource,dirs_exist_ok=True)
    print(f'Verified {len(files)} Windows companion files, official Node v24.24.0, lock and fresh zero-vulnerability audit')

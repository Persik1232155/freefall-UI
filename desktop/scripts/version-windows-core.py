import hashlib
import json
import pathlib
import re
import sys

root=pathlib.Path(sys.argv[1]).resolve(strict=True)
core=root/'resources'/'core'
digest=(core/'WINDOWS-CORE-SHA256').read_text('ascii').strip()
assert re.fullmatch(r'[0-9a-f]{64}',digest)
leaf='windows-'+digest[:20]
source=core/'windows'
destination=core/leaf
assert source.is_dir() and not source.is_symlink() and not destination.exists()
config_path=root/'tauri.windows.conf.json'
config=json.loads(config_path.read_text('utf-8'))
resources=config['bundle']['resources']
assert isinstance(resources,list) and resources.count('resources/core/windows/')==1
assert all(not isinstance(p,str) or not p.startswith('resources/core/windows-') for p in resources)
provenance=core/'CORE-BUILD.txt'
old=provenance.read_text('ascii')
fields=dict(line.split(': ',1) for line in old.splitlines())
assert fields['Windows core tree SHA-256']==digest and 'Windows core resource' not in fields
source.rename(destination)
config['bundle']['resources']=[f'resources/core/{leaf}/' if p=='resources/core/windows/' else p for p in resources]
config_path.write_text(json.dumps(config,indent=2)+'\n',encoding='utf-8',newline='\n')
provenance.write_text(old.rstrip('\r\n')+'\nWindows core resource: '+leaf+'\n',encoding='ascii',newline='\n')
print(f'Content-addressed Windows runtime {leaf}; full SHA-256 {digest}')

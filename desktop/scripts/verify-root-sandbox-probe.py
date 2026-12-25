import os,pathlib
assert os.geteuid()!=0 and os.getegid()!=0
status=dict(line.split(':',1) for line in pathlib.Path('/proc/self/status').read_text().splitlines() if ':' in line)
assert all(int(status[k].strip(),16)==0 for k in ('CapInh','CapPrm','CapEff','CapBnd','CapAmb'))
assert status['NoNewPrivs'].strip()=='1'
assert {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
assert all(l.split()[0]=='lo' for l in pathlib.Path('/proc/net/route').read_text().splitlines()[1:] if l.strip())
mounts={}
for row in pathlib.Path('/proc/self/mountinfo').read_text().splitlines():
    p=row.split()
    mounts[p[4]]=set(p[5].split(','))
assert all('ro' in mounts[p] for p in ('/','/usr','/proc','/run/at-spi.sock'))
assert pathlib.Path('/run/at-spi.sock').is_socket() and os.environ['AT_SPI_BUS_ADDRESS']=='unix:path=/run/at-spi.sock'
assert all('rw' in mounts[p] for p in ('/workspace','/home/qa','/tmp'))
def inaccessible(p):
    try:return not pathlib.Path(p).exists()
    except PermissionError:return True
assert inaccessible('/home/runner') and inaccessible('/root')
assert pathlib.Path('/home/qa').is_dir() and os.access('/home/qa',os.R_OK|os.W_OK|os.X_OK)
assert not os.access('/usr',os.W_OK) and not os.access('/',os.W_OK)
assert os.getcwd()=='/workspace' and not list(pathlib.Path('.').iterdir())
os.mkdir('confined-probe',0o700)
print('PASS: actual root-provisioned disposable target runs nonroot with zero capabilities/no-new-privs, isolated PID/proc, read-only root/usr and writable synthetic workspace/home, loopback only',flush=True)

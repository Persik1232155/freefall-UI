import contextlib,json,os,pathlib,re,stat,time

CONSENT='client-consent.json'
CASE='qa-case-id.txt'
APPROVAL='qa-screen-approved.json'
DIR_FLAGS=os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW
IDLE_SOURCES={'fresh_diagnostic_clipboard','fresh_private_diagnostic_export','exact_inactive_transcript'}

def requires_ordinary_approval(value):
    return any(re.fullmatch(r'LLM-\d{3}',x) and 1<=int(x[4:])<=400 for x in value.split(','))

def ordinary_cases(value):
    ids=value.split(',') if value else []
    if not ids or len(ids)>80 or len(set(ids))!=len(ids) or any(not re.fullmatch(r'LLM-\d{3}',x) or not 1<=int(x[4:])<=400 for x in ids):
        return ()
    return tuple(ids)

def _private_directory(st):
    return stat.S_ISDIR(st.st_mode) and st.st_uid==os.geteuid() and st.st_mode&0o077==0

@contextlib.contextmanager
def _root_fd(root):
    root=pathlib.Path(root)
    if not root.is_absolute() or root!=root.resolve() or not root.name.startswith('freefall-managed-') or pathlib.Path(os.environ.get('FREEFALL_VERIFY_ROOT',''))!=root or pathlib.Path(os.environ.get('HOME',''))!=root/'home':
        raise RuntimeError('Synthetic QA root ownership/path not independently established')
    fd=os.open(root,DIR_FLAGS)
    try:
        if not _private_directory(os.fstat(fd)):raise RuntimeError('Synthetic QA root is not owner-private')
        h=os.open('home',DIR_FLAGS,dir_fd=fd)
        try:
            if not _private_directory(os.fstat(h)):raise RuntimeError('Synthetic QA home not owner-private')
            yield fd,h
        finally:os.close(h)
    finally:os.close(fd)

def _private_stat(fd,name):
    try:s=os.stat(name,dir_fd=fd,follow_symlinks=False)
    except FileNotFoundError:return None
    if not stat.S_ISREG(s.st_mode) or s.st_uid!=os.geteuid() or s.st_nlink!=1 or s.st_mode&0o077 or s.st_size>4096:
        raise RuntimeError('Synthetic QA file is not an exclusive owner-private regular file')
    return s

def _read(fd,name):
    before=_private_stat(fd,name)
    if before is None:return None
    opened=os.open(name,os.O_RDONLY|os.O_NOFOLLOW,dir_fd=fd)
    try:
        current=os.fstat(opened)
        if (before.st_dev,before.st_ino,before.st_mtime_ns)!=(current.st_dev,current.st_ino,current.st_mtime_ns):
            raise RuntimeError('Synthetic QA file identity changed')
        raw=os.read(opened,4097)
        if len(raw)>4096:raise RuntimeError('Synthetic QA file too large')
        return raw,(current.st_dev,current.st_ino,current.st_mtime_ns)
    finally:os.close(opened)

@contextlib.contextmanager
def _consent_fd(home_fd):
    try:fd=os.open('.freefall',DIR_FLAGS,dir_fd=home_fd)
    except FileNotFoundError:
        yield None;return
    try:
        if not _private_directory(os.fstat(fd)):raise RuntimeError('Synthetic core consent directory not owner-private')
        yield fd
    finally:os.close(fd)

def assert_fresh_consent(root):
    with _root_fd(root) as (fd,h):
        if _private_stat(fd,APPROVAL) is not None:raise RuntimeError('Stale synthetic per-case screen approval')
        with _consent_fd(h) as c:
            if c is not None and _private_stat(c,CONSENT) is not None:raise RuntimeError('Cached synthetic native consent would hide a fresh task disclosure')

def reset_after_terminal(root,tracker,terminal,evidence,consent_ok):
    state=tracker.poll()
    if consent_ok is not True or terminal not in ('finished','error','stopped') or evidence.get('owned_brain_client_exited') is not True or evidence.get('idle_source') not in IDLE_SOURCES or not state.get('observed_both') or not state.get('quiet_after_both') or state.get('live_brain') or state.get('live_client'):
        raise RuntimeError('Cannot reset synthetic consent without independently idle finished/failed/stopped prior task')
    with _root_fd(root) as (_,h):
        with _consent_fd(h) as c:
            if c is None or _private_stat(c,CONSENT) is None:raise RuntimeError('Expected core-generated synthetic consent record absent after approved task')
            os.unlink(CONSENT,dir_fd=c)
            if _private_stat(c,CONSENT) is not None:raise RuntimeError('Synthetic consent reset not established')
    print('Actual isolated core-generated consent record reset after owned terminal and idle; next task requires fresh disclosure',flush=True)

def _case(fd,case):
    if not re.fullmatch(r'LLM-\d{3}',case) or not 1<=int(case[4:])<=400:raise RuntimeError('Invalid ordinary exact QA case')
    current=_read(fd,CASE)
    if current is None or current[0]!=case.encode():raise RuntimeError('Ordinary QA case identity unavailable')
    return current[1]

def publish_approval(root,case,tracker):
    state=tracker.poll()
    if not all(state.get(k) is True for k in ('observed_both','live_brain','live_client')):
        raise RuntimeError('Both exact owned original task identities must be live after actual screen approval')
    with _root_fd(root) as (fd,_):
        ident=_case(fd,case)
        if _private_stat(fd,APPROVAL) is not None:raise RuntimeError('Stale synthetic screen approval')
        obj={'case':case,'identity':list(ident),'approved_ns':time.monotonic_ns(),'brain':[list(x) for x in sorted(tracker.seen['brain'])],'client':[list(x) for x in sorted(tracker.seen['client'])]}
        if not obj['brain'] or not obj['client']:raise RuntimeError('Original task identity evidence absent')
        name='.qa-screen-approved.tmp'
        tmp=os.open(name,os.O_WRONLY|os.O_CREAT|os.O_EXCL|os.O_NOFOLLOW,0o600,dir_fd=fd)
        try:
            with os.fdopen(tmp,'wb') as f:f.write(json.dumps(obj,separators=(',',':')).encode());f.flush();os.fsync(f.fileno())
            if _private_stat(fd,APPROVAL) is not None:raise RuntimeError('Unexpected preexisting synthetic screen approval')
            os.rename(name,APPROVAL,src_dir_fd=fd,dst_dir_fd=fd)
        finally:
            try:os.unlink(name,dir_fd=fd)
            except FileNotFoundError:pass
    print('Actual fresh ordinary QA screen approval independently bound to current case and both owned original task identities',flush=True)

def _valid_approval(obj,case,ident):
    if not isinstance(obj,dict) or set(obj)!={'case','identity','approved_ns','brain','client'} or obj['case']!=case or obj['identity']!=list(ident) or type(obj['approved_ns']) is not int or not 0<obj['approved_ns']<=time.monotonic_ns():return False
    return all(isinstance(obj[k],list) and obj[k] and all(isinstance(x,list) and len(x)==2 and all(type(n) is int and n>0 for n in x) for x in obj[k]) for k in ('brain','client'))

def await_approval(root,case,timeout=5):
    with _root_fd(root) as (fd,_):
        ident=_case(fd,case)
        deadline=time.monotonic()+min(5,max(0,timeout))
        while True:
            if _case(fd,case)!=ident:raise RuntimeError('Ordinary QA case identity changed before model forward')
            current=_read(fd,APPROVAL)
            if current is not None:
                obj=json.loads(current[0])
                if not _valid_approval(obj,case,ident):raise RuntimeError('Stale or wrong-case synthetic screen approval')
                return
            if time.monotonic()>=deadline:raise RuntimeError('No verified fresh actual screen approval before model forward')
            time.sleep(.025)

def clear_approval(root):
    with _root_fd(root) as (fd,_):
        if _private_stat(fd,APPROVAL) is not None:os.unlink(APPROVAL,dir_fd=fd)

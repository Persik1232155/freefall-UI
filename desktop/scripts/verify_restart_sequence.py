import pathlib,threading,time
from verify_owned_task import stat

class SequenceGate:
    def __init__(self):
        self.lock=threading.Lock();self.stage=1;self.opened=False;self.click_ns=None;self.clicked=threading.Event();self.focus_ready=threading.Event()
        self.closed=False;self.accepted=[];self.refused=[]
    @property
    def marker(self):
        return 'SEQUENCE FIRST FIXTURE' if self.stage==1 else 'SEQUENCE SECOND FIXTURE'
    def begin_click(self):
        with self.lock:
            if self.closed or self.click_ns is not None:raise RuntimeError('Unexpected consent click state')
            self.click_ns=time.monotonic_ns()
    def finish_click(self):
        with self.lock:
            if self.closed or self.click_ns is None:raise RuntimeError('No exact current consent click')
            self.opened=True;self.clicked.set()
    def arm_focus(self):
        with self.lock:
            if not self.opened or self.closed:raise RuntimeError('Focus armed without current actual screen approval')
            self.focus_ready.set()
    def admit(self,at_ns,body_text):
        with self.lock:
            stage=self.stage;click_ns=self.click_ns
            if self.closed or click_ns is None or at_ns<click_ns:
                self.refused.append({'stage':stage,'reason':'pre-consent-or-after-stop'})
                return False
            clicked=self.clicked;focus=self.focus_ready
        if not clicked.wait(3) or not focus.wait(5):
            with self.lock:self.refused.append({'stage':stage,'reason':'no-confirmed-consent-or-target-focus'})
            return False
        with self.lock:
            other='SEQUENCE SECOND FIXTURE' if stage==1 else 'SEQUENCE FIRST FIXTURE'
            if self.stage!=stage or self.closed or not self.opened or self.marker not in body_text or other in body_text:
                self.refused.append({'stage':stage,'reason':'stale-or-wrong-current-task'})
                return False
            self.accepted.append({'stage':stage,'after_click':at_ns>=click_ns})
            return True
    def close(self):
        with self.lock:
            self.closed=True;self.opened=False
    def next(self):
        with self.lock:
            if self.stage!=1 or not self.closed or self.refused or self.accepted!=[{'stage':1,'after_click':True}]:raise RuntimeError('First task guard not independently clean')
            self.stage=2;self.opened=False;self.closed=False;self.click_ns=None;self.clicked=threading.Event();self.focus_ready=threading.Event()
    def proof(self):
        with self.lock:return {'stage':self.stage,'accepted':list(self.accepted),'refused':list(self.refused),'closed':self.closed}

def owned_companions(root_pid):
    root=stat(root_pid)
    if not root or root[2]=='Z':raise RuntimeError('Owned application identity unavailable')
    stats={}
    for p in pathlib.Path('/proc').iterdir():
        if p.name.isdigit():
            pid=int(p.name);s=stat(pid)
            if s and s[2]!='Z':stats[pid]=s
    owned={root_pid};frontier=set(owned)
    while frontier:
        frontier={pid for pid,value in stats.items() if value[0] in frontier and pid not in owned};owned.update(frontier)
    found=set()
    for pid in owned-{root_pid}:
        try:args=pathlib.Path('/proc',str(pid),'cmdline').read_bytes().split(b'\0')
        except OSError:continue
        if any(arg.endswith(b'/service-companion.mjs') for arg in args):
            found.add((pid,stats[pid][1]))
    return found

def gone(identities):
    return all((s:=stat(pid)) is None or s[1]!=started or s[2]=='Z' for pid,started in identities)

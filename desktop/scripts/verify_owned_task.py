import pathlib,time
def stat(pid):
    try:
        cols=pathlib.Path(f'/proc/{pid}/stat').read_text().rsplit(')',1)[1].split()
        return int(cols[1]),int(cols[19]),cols[0]
    except (OSError,ValueError,IndexError):return None
def task_role(args):
    for i,arg in enumerate(args[:-2]):
        if arg=='client' and args[i+1]=='--brain' and args[i+2].startswith('ws://127.0.0.1:'):return 'client'
        if arg=='brain' and args[i+1]=='--port' and args[i+2].isdigit():return 'brain'
    return None
class OwnedTask:
    def __init__(self,window_pid):
        self.root=int(window_pid);root=stat(self.root)
        if not root or root[2]=='Z':raise RuntimeError('Exact synthetic native window process unavailable')
        self.root_start=root[1];self.seen={'brain':set(),'client':set()};self.quiet_since=None
    def poll(self):
        live=stat(self.root)
        if not live or live[1]!=self.root_start or live[2]=='Z':raise RuntimeError('Actual synthetic native window process disappeared')
        stats={}
        for p in pathlib.Path('/proc').iterdir():
            if p.name.isdigit():
                pid=int(p.name);s=stat(pid)
                if s and s[2]!='Z':stats[pid]=s
        owned={self.root};frontier={self.root}
        while frontier:
            frontier={pid for pid,v in stats.items() if v[0] in frontier and pid not in owned};owned.update(frontier)
        running={'brain':set(),'client':set()}
        for pid in owned-{self.root}:
            try:args=pathlib.Path(f'/proc/{pid}/cmdline').read_bytes().decode('utf-8','replace').split('\0')
            except OSError:continue
            role=task_role(args)
            if role:
                identity=(pid,stats[pid][1]);self.seen[role].add(identity);running[role].add(identity)
        # Once identified, a live exact PID/start-time remains part of the task
        # even if the executable changes argv or is temporarily reparented.
        for role,identities in self.seen.items():
            for pid,started in identities:
                if pid in stats and stats[pid][1]==started and stats[pid][2]!='Z':running[role].add((pid,started))
        ready=all(self.seen.values())
        if ready and not any(running.values()):
            if self.quiet_since is None:self.quiet_since=time.monotonic()
        else:self.quiet_since=None
        return {'observed_both':ready,'live_brain':bool(running['brain']),'live_client':bool(running['client']),'quiet_after_both':self.quiet_since is not None and time.monotonic()-self.quiet_since>=3}
def explicit_core_failure(transcript):
    return any(line.strip()=='error: task stopped' or line.strip().startswith('log: brain error stopped:') for line in transcript.splitlines())

def explicit_core_user_stop(transcript):
    return any(line.strip()=='stopped: Esc pressed twice' for line in transcript.splitlines())

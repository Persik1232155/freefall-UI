import os,sys,time,subprocess
from verify_owned_task import OwnedTask,task_role,explicit_core_failure,explicit_core_user_stop
def role_child(role,flag,arg):
    return subprocess.Popen([sys.executable,'-c','import time;time.sleep(20)',role,flag,arg])
tracker=OwnedTask(os.getpid());brain=role_child('brain','--port','12345');client=role_child('client','--brain','ws://127.0.0.1:12345/v1/session')
try:
    for _ in range(30):
        r=tracker.poll()
        if r['observed_both'] and r['live_brain'] and r['live_client']:break
        time.sleep(.1)
    else:raise AssertionError('Owned synthetic children not observed')
    assert not r['quiet_after_both']
    brain.terminate();brain.wait();assert not tracker.poll()['quiet_after_both']
    client.terminate();client.wait();assert not tracker.poll()['quiet_after_both']
    time.sleep(3.2);assert tracker.poll()['quiet_after_both']
    assert explicit_core_failure('log: brain error stopped: Task stopped: command failed or denied\nerror: task stopped\n')
    assert not explicit_core_failure('say: error: task stopped\nTask stopped maybe')
    assert not task_role(['foo','client','--brain','ws://example.invalid'])
    print('PASS: actual synthetic child lifecycle requires both roles observed, both gone, sustained quiet; exact error marker; no model/core inference credited.')
finally:
    for p in (brain,client):
        if p.poll() is None:p.terminate();p.wait()

assert explicit_core_user_stop('log: task active\nstopped: Esc pressed twice\n')
assert not any(explicit_core_user_stop(x) for x in ('Session finished.','Stopped.','error: task stopped','say: stopped: Esc pressed twice','log: stopped: Esc pressed twice','stopped: Esc pressed twice, maybe'))
print('PASS: exact original core user-stop line; finished/inactive/error/prose cannot prove Stop')

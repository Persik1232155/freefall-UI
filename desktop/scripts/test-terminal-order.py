import ast,contextlib,io,pathlib,re,time
from unittest.mock import patch
from verify_owned_task import explicit_core_failure,explicit_core_user_stop

tree=ast.parse(pathlib.Path(__file__).with_name('verify-managed-gui.py').read_text())
fn=next(x for x in tree.body if isinstance(x,ast.FunctionDef) and x.name=='terminal_after_owned')
code=compile(ast.Module(body=[fn],type_ignores=[]),'exact-terminal-fixture','exec')
class Tracker:
    def poll(self):return {'quiet_after_both':True}
def simulate(reports,raw,status=None,error=False,stopped=False,cancel=False):
    events=[];clock=[0.0];reports=iter(reports)
    def click(label,**kw):events.append(label)
    def copy(label):
        events.append(label)
        if label=='Copy report':return 'Task active: '+next(reports,'yes')
        if raw is None:raise RuntimeError('No fresh output fixture')
        return raw
    def owned(labels):
        assert 'Assistant' in events
        return [{'showing':True}] if labels==['Error'] and error or labels==['Stopped.'] and stopped else []
    def query():
        assert 'Assistant' in events
        events.append('status');return status
    def advance(dt):clock[0]+=dt
    def fail_export(kind):raise RuntimeError('Fixture output export unavailable')
    ns={'time':time,'xdo':lambda *a:events.append('UI'),'wid':'synthetic','task_terminal':query,'owned_control_query':owned,'actual_visible_text':lambda *a,**k:None,'owned_window_pid':lambda:1,'screen':lambda *a:None,'phrase_visible':lambda *a:False,'fresh_clipboard_from':copy,'native_private_export':fail_export,'owned_click':click,'clickphrase':click,'wait':lambda *a:None,'re':re,'explicit_core_failure':explicit_core_failure,'explicit_core_user_stop':explicit_core_user_stop}
    exec(code,ns)
    with contextlib.redirect_stdout(io.StringIO()),patch.object(time,'monotonic',side_effect=lambda:clock[0]),patch.object(time,'sleep',side_effect=advance):
        result=ns['terminal_after_owned'](Tracker(),expected_cancel=cancel,before_ui=lambda:events.append('before-ui'))
    assert events[:3]==['before-ui','UI','UI'] and events.index('Copy report')<events.index('Assistant')<events.index('status')<events.index('Copy')
    return result,events
(result,events)=simulate(['yes','no'],'stopped: Esc pressed twice\n',status='ended_unknown',cancel=True)
assert result[0]=='stopped' and result[2]['stop_source']=='exact_original_core_escape_marker' and events.count('Copy report')==2
(result,_)=simulate(['no'],'native terminal output',status='stopped',cancel=True)
assert result[0]=='stopped' and result[2]['stop_source']=='exact_owned_native_stopped_ui'
(result,_)=simulate(['no'],None,error=True)
assert result[0]=='error' and result[2]['explicit_error_without_transcript']
(result,_)=simulate(['no'],'Session finished.',status='finished',cancel=True)
assert result[0]=='finished' and result[2]['stop_source'] is None
for params in ((['no'],None),(['yes'],None)):
    try:simulate(*params,cancel=True)
    except RuntimeError:pass
    else:raise AssertionError('Inactivity/unfinished cleanup without explicit terminal proof incorrectly passed')
print('PASS: synthetic exact terminal observer orders owned quiet and pre-UI callback before diagnostic idle, then fresh current status and transcript; only explicit Stop/error, unfinished cleanup rejected')

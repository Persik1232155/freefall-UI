import ast,contextlib,io,pathlib,re,time
from unittest.mock import patch
from verify_owned_task import explicit_core_failure,explicit_core_user_stop

tree=ast.parse(pathlib.Path(__file__).with_name('verify-managed-gui.py').read_text())
nodes=[x for x in tree.body if isinstance(x,ast.FunctionDef) and x.name in ('report_current_terminal','terminal_after_owned')]
assert len(nodes)==2
code=compile(ast.Module(body=nodes,type_ignores=[]),'exact-terminal-fixture','exec')
class Tracker:
    def poll(self):return {'quiet_after_both':True}
def report(active='no',current='7',terminal='7',outcome='stopped'):
    return f'Task active: {active}\nCurrent task run: {current}\nCurrent task terminal run: {terminal}\nCurrent task terminal outcome: {outcome}'
def simulate(reports,raw,status=None,error=False,stopped=False,cancel=False,expected_run='7'):
    events=[];clock=[0.0];reports=iter(reports)
    def click(label,**kw):events.append(label)
    def copy(label):
        events.append(label)
        if label=='Copy report':return next(reports,report('yes','7','none','none'))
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
        result=ns['terminal_after_owned'](Tracker(),expected_cancel=cancel,before_ui=lambda:events.append('before-ui'),expected_run=expected_run)
    assert events[:3]==['before-ui','UI','UI'] and events.index('Copy report')<events.index('Assistant')<events.index('status')<events.index('Copy')
    return result,events
(result,events)=simulate([report('yes','7','none','none'),report()],'stopped: Esc pressed twice\n',status='ended_unknown',cancel=True)
assert result[0]=='stopped' and result[2]['stop_source']=='exact_native_current_stopped' and events.count('Copy report')==2
(result,_)=simulate([report()],'native terminal output',status='stopped',cancel=True)
assert result[0]=='stopped' and result[2]['stop_source']=='exact_native_current_stopped'
(result,_)=simulate([report(outcome='error')],None,error=True)
assert result[0]=='error' and result[2]['explicit_error_without_transcript']
(result,_)=simulate([report(outcome='exited')],'Session finished.',status='finished',cancel=True)
assert result[0]=='finished' and result[2]['stop_source'] is None
(result,_)=simulate([report()],'native terminal output',status='stopped',cancel=True,expected_run='8')
assert result[0]!='stopped' and result[2]['stop_source'] is None
for params in (([report('no','7','none','none')],None),([report('yes','7','none','none')],None)):
    try:simulate(*params,cancel=True)
    except RuntimeError:pass
    else:raise AssertionError('Inactivity/unfinished cleanup without explicit terminal proof incorrectly passed')
ns={'re':re};exec(compile(ast.Module(body=[nodes[0]],type_ignores=[]),'exact-report','exec'),ns)
for bad in (report('yes','7','7','stopped'),report('no','8','7','stopped'),report('no','7','7','none')):
    try:ns['report_current_terminal'](bad)
    except RuntimeError:pass
    else:raise AssertionError('Old/mismatched/active terminal outcome accepted')
print('PASS: pure exact terminal observer orders owned quiet and pre-UI callback before diagnostic idle, then fresh current status and transcript; only matching native Stop, error failure-only, unfinished cleanup and old run rejected')

import os,pathlib,subprocess,sys,time,json,re
from verify_direct_ui import DirectUI
from verify_task_controls import TaskControls
from verify_owned_task import OwnedTask
root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT']);home=pathlib.Path(os.environ['HOME'])
assert home==root/'home' and root.is_dir() and os.geteuid()!=0 and {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
exe=pathlib.Path(sys.argv[1]).resolve();marker=exe.parent/'resources/core/Freefall-linux-x86_64.AppImage'
assert exe.is_file() and os.access(exe,os.X_OK) and marker.is_file() and not os.access(marker,os.X_OK) and marker.read_text()=='TEST ONLY: non-executable pre-consent marker\n'
assert not (home/'config/opencode').exists()
(home/'Downloads').mkdir(mode=0o700)
(home/'config/user-dirs.dirs').write_text('XDG_DOWNLOAD_DIR="$HOME/Downloads"\n')
ui=DirectUI(root);wire='synthetic-focus-vision';endpoint='http://127.0.0.1:18085/v1';key='synthetic-focus-key'
with (root/'app.log').open('wb') as log:
    app=subprocess.Popen([str(exe)],cwd=root,stdout=log,stderr=subprocess.STDOUT)
targets=[]
try:
    for _ in range(120):
        if app.poll() is not None:raise RuntimeError('Native focused executable exited before window')
        try:wid=ui.xdo('search','--onlyvisible','--name','^(Freefall|Freefall Desktop)$').split()[-1];break
        except (subprocess.CalledProcessError,IndexError):time.sleep(.25)
    else:raise RuntimeError('Actual native window unavailable')
    ui.pid=int(ui.xdo('getwindowpid',wid).strip());assert ui.pid==app.pid
    ui.xdo('windowmap',wid);ui.xdo('windowraise',wid);ui.xdo('windowmove',wid,0,0);ui.xdo('windowsize',wid,1240,810);ui.xdo('windowfocus',wid);time.sleep(3)
    ui.direct_setup(wire,endpoint,key)
    for _ in range(40):
        paths=list((home/'config').rglob('provider-settings.json'))
        if len(paths)==1:break
        time.sleep(.25)
    else:raise RuntimeError('Actual native provider configuration save unavailable')
    assert json.loads(paths[0].read_text())=={'provider':'openai-compatible','model':wire,'baseUrl':endpoint,'openCodeSync':False}
    assert key not in paths[0].read_text() and paths[0].stat().st_mode&0o077==0
    controls=TaskControls(ui);tracker=OwnedTask(ui.pid)
    controls.action('Assistant',(0,90,244,695))
    for n in (1,2):
        title='FreefallFocusedTarget'+str(n)
        code='import gi;gi.require_version("Gtk","3.0");from gi.repository import Gtk;w=Gtk.Window(title="'+title+'");w.set_default_size(360,220);w.add(Gtk.Label(label="Synthetic target"));w.connect("destroy",Gtk.main_quit);w.show_all();Gtk.main()'
        target=subprocess.Popen([sys.executable,'-c',code],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL);targets.append(target)
        for _ in range(30):
            try:tw=ui.xdo('search','--onlyvisible','--name','^'+title+'$').split();assert len(tw)==1;break
            except (subprocess.CalledProcessError,AssertionError):time.sleep(.2)
        else:raise RuntimeError('Actual synthetic target window unavailable')
        actual_pid=int(ui.xdo('getwindowpid',tw[0]).strip());assert actual_pid==target.pid
        ui.xdo('windowraise',wid);ui.xdo('windowfocus',wid);ui.xdo('key','--clearmodifiers','ctrl+n');time.sleep(.5)
        controls.action('Task settings')
        mode='Background' if n==1 else 'Preview'
        controls.action(mode,(800,90,430,700))
        if mode=='Preview':controls.action('One app',(800,90,430,700))
        controls.input('Application name','pid:'+str(actual_pid))
        # The source select is an ordinary native UI control; select exact 300
        # through existing keyboard interaction and attest the actual modal.
        if n==1:
            try:controls.action('Task timeout')
            except RuntimeError:ui.click(*ui.actual_hit('60 seconds',(800,90,430,700),10))
            ui.xdo('key','Home','Down','Down','Down','Return');time.sleep(.5)
        controls.action('Task settings')
        controls.input('Your task','Synthetic pre-launch control '+str(n))
        ui.xdo('key','--clearmodifiers','ctrl+Return')
        controls.start_disclosure('OpenAI compatible',endpoint,'pid:'+str(actual_pid),300,mode)
        controls.start_action(activate=False)
        controls.action('Cancel',(380,100,480,650))
        state=tracker.poll();assert not state['observed_both'] and not state['live_brain'] and not state['live_client']
        assert marker.is_file() and not os.access(marker,os.X_OK)
        target.terminate();target.wait(5)
        print('PASS: actual native pre-launch target reset '+str(n)+' mode='+mode+' and exact direct provider/recipient/timeout modal attested, explicitly cancelled; no core launch or model call',flush=True)
    controls.action('Diagnostics',(0,90,244,695))
    report=controls.private_export(home,'report')
    assert 'Task active: no' in report.splitlines() and key not in report and wire not in report and not list((home/'Downloads').iterdir())
    print('PASS: actual normal consent-based native diagnostic export, fresh private file cleanup and idle no-key proof; no transcript/model claim',flush=True)
finally:
    for p in targets+[app]:
        if p.poll() is None:p.terminate()
        try:p.wait(5)
        except subprocess.TimeoutExpired:p.kill();p.wait()

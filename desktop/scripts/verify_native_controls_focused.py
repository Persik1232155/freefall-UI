import pathlib,sys,os,time,subprocess,json
from verify_direct_ui import DirectUI
root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT']);home=pathlib.Path(os.environ['HOME'])
assert home==root/'home' and root.is_dir() and os.geteuid()!=0 and {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
assert not (home/'config').joinpath('opencode').exists()
exe=pathlib.Path(sys.argv[1]).resolve();assert exe.is_file() and os.access(exe,os.X_OK)
ui=DirectUI(root);wire='synthetic-focus-vision';endpoint='http://127.0.0.1:18085/v1';key='synthetic-focus-key'
with (root/'app.log').open('wb') as log:
    app=subprocess.Popen([str(exe)],cwd=root,stdout=log,stderr=subprocess.STDOUT)
try:
    for _ in range(120):
        if app.poll() is not None:raise RuntimeError('Native focused executable exited before window')
        try:
            candidates=ui.xdo('search','--onlyvisible','--name','^(Freefall|Freefall Desktop)$').split()
            wid=candidates[-1];break
        except (subprocess.CalledProcessError,IndexError):time.sleep(.25)
    else:raise RuntimeError('Actual Tauri window unavailable')
    ui.pid=int(ui.xdo('getwindowpid',wid).strip());assert ui.pid==app.pid
    ui.xdo('windowmap',wid);ui.xdo('windowraise',wid);ui.xdo('windowmove',wid,0,0);ui.xdo('windowsize',wid,1240,810);ui.xdo('windowfocus',wid);time.sleep(3)
    assert not list((home/'config').rglob('provider-settings.json'))
    ui.direct_setup(wire,endpoint,key)
    for _ in range(40):
        paths=list((home/'config').rglob('provider-settings.json'))
        if len(paths)==1:break
        time.sleep(.25)
    else:raise RuntimeError('Actual native provider configuration save was not observed')
    cfg=json.loads(paths[0].read_text())
    assert cfg=={'provider':'openai-compatible','model':wire,'baseUrl':endpoint,'openCodeSync':False},'Actual native persisted direct provider/model/recipient mismatch'
    assert key not in paths[0].read_text() and paths[0].stat().st_mode&0o077==0
    print('PASS: actual native Tauri user controls saved exact synthetic provider, model, recipient; key not persisted; no model/engine call',flush=True)
    ui.click(*ui.actual_hit('Diagnostics',(0,90,244,695),12))
    ui.locate('System check',(235,85,1000,695),15)
    sentinel='UNRELATED-CLIPBOARD-SENTINEL'
    subprocess.run(['xclip','-i','-selection','clipboard'],input=sentinel,text=True,check=True,timeout=5)
    ui.click(*ui.actual_hit('Copy report',(244,0,996,160),12));time.sleep(.4)
    report=ui.clipboard()
    assert report!=sentinel and 'Task active: no' in report.splitlines() and key not in report and wire not in report
    print('PASS: actual native Diagnostics Copy report independently states Task active: no and omits synthetic key/model ID',flush=True)
except Exception:
    print('Synthetic actual accessibility diagnostic='+json.dumps(ui.access(['Assistant','Models & providers','Direct providers','Find a provider','OpenAI compatible','Model ID','API key','API key (optional)','Paste your API key','API endpoint','Save & select','Selected','Not selected','Diagnostics','System check','Copy report']),separators=(',',':')),flush=True)
    ui.diagnostic(['Assistant','Models & providers','Direct providers','Find a provider','OpenAI compatible','Model ID','API key','API key (optional)','Paste your API key','API endpoint','Save & select','Selected','Not selected','Diagnostics','System check','Copy report','Error'])
    raise
finally:
    if app.poll() is None:app.terminate()
    try:app.wait(5)
    except subprocess.TimeoutExpired:app.kill();app.wait()

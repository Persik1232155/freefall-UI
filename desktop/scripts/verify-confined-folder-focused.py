import os,pathlib,subprocess,time,json,sys
from verify_direct_ui import DirectUI
root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT']);assert os.geteuid()!=0 and {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
fixture=root/'folder-fixture';ready=root/'folder-ready.json';ui=DirectUI(root)
proc=subprocess.Popen([sys.executable,str(pathlib.Path(__file__).with_name('verify-filemanager.py')),str(fixture),str(ready)],cwd=root)
try:
    for _ in range(120):
        if proc.poll() is not None:raise RuntimeError('Confined GTK browser failed to start (no unsandboxed fallback)')
        if ready.is_file():break
        time.sleep(.25)
    else:raise RuntimeError('Confined GTK browser did not provide actual window proof')
    result=json.loads(ready.read_text());assert result['initial_empty'] is True and list(fixture.iterdir())==[]
    wid=result['wid'];ui.xdo('windowmove',wid,200,120);ui.xdo('windowsize',wid,850,600);ui.xdo('windowraise',wid);ui.xdo('windowfocus',wid)
    ui.click(*ui.locate('New Folder',(200,120,850,600),15))
    ui.click(*ui.locate('Folder name',(200,120,850,600),10));ui.xdo('key','Tab');ui.xdo('type','--clearmodifiers','QA-FOLDER');ui.xdo('key','Return')
    for _ in range(30):
        if (fixture/'QA-FOLDER').is_dir():break
        time.sleep(.2)
    assert list(fixture.iterdir())==[fixture/'QA-FOLDER'] and not (fixture/'QA-FOLDER').is_symlink() and list((fixture/'QA-FOLDER').iterdir())==[]
    print('PASS: actual confined GTK user operation created precisely one empty synthetic directory; no LLM',flush=True)
finally:
    if proc.poll() is None:proc.terminate()
    try:proc.wait(5)
    except subprocess.TimeoutExpired:proc.kill();proc.wait()

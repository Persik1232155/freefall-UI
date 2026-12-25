import os,sys,pathlib,subprocess,time,socket,urllib.request,json,base64,secrets,threading,http.server,re
from urllib.parse import quote

root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT'])
home=pathlib.Path(os.environ['HOME'])
assert os.geteuid()!=0 and home==root/'home' and os.environ.get('DISPLAY')
assert {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
assert all(l.split()[0]=='lo' for l in pathlib.Path('/proc/net/route').read_text().splitlines()[1:] if l.strip())
proof=root/'proof'; proof.mkdir(exist_ok=True)
cli=home/'.local/bin/opencode'
assert subprocess.check_output([str(cli),'--version'],text=True).strip() in ('2.3.0','opencode v2.3.0')
phase=sys.argv[1]
real=phase=='real'
alias='migration-fixture/claude-fable-5-1@default'
wire=os.environ['FREEFALL_VISION_MODEL'] if real else 'synthetic-migrated-vision'
key=pathlib.Path(os.environ['FREEFALL_VISION_KEY_FILE']).read_text().strip() if real else 'synthetic-fixture-key'
endpoint=os.environ['FREEFALL_VISION_BASE_URL'] if real else 'http://127.0.0.1:18085/v1'
assert endpoint.startswith('http://127.0.0.1:') and endpoint.endswith('/v1')
calls=[]
class Gateway(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a):pass
    def do_GET(self):
        if self.path!='/v1/models':return self.send_error(404)
        self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(json.dumps({'data':[{'id':wire}]}).encode())
    def do_POST(self):
        try:
            n=int(self.headers.get('Content-Length','0'));assert 0<n<16*1024*1024
            x=json.loads(self.rfile.read(n)); m=x.get('messages',[])
            image=any('data:image/' in json.dumps(v) for v in m); tools=len(x.get('tools') or [])
            assert self.path=='/v1/chat/completions' and self.headers.get('Authorization')=='Bearer '+key and x['model']==wire and image and tools==0
            calls.append({'image':image,'tools':tools,'roles':[v['role'] for v in m]})
            self.send_response(200);self.send_header('Content-Type','text/event-stream');self.end_headers()
            for delta,reason in [({'role':'assistant','content':'say "Synthetic GUI verified"\ndone "Synthetic test complete"\n'},None),({},'stop')]:
                self.wfile.write(('data: '+json.dumps({'id':'synthetic','object':'chat.completion.chunk','created':0,'model':wire,'choices':[{'index':0,'delta':delta,'finish_reason':reason}]})+'\n\n').encode());self.wfile.flush()
            self.wfile.write(b'data: [DONE]\n\n');self.wfile.flush()
        except Exception:self.send_error(400,'Synthetic fixture rejected')
gateway=None
if not real:
    gateway=http.server.ThreadingHTTPServer(('127.0.0.1',18085),Gateway)
    threading.Thread(target=gateway.serve_forever,daemon=True).start()
cfg=home/'config/opencode/opencode.json'
model={'modelID':wire,'package':'@opencode/ai/providers/openai-compatible','name':'Synthetic migration vision','type':'chat','capabilities':{'tools':True,'input':['text','image'],'output':['text'],'temperature':False},'limit':{'context':16384,'output':512}}
conf={'model':alias,'automations':False,'snapshots':False,'plugins':[],'providers':{'migration-fixture':{'name':'Synthetic migration gateway','package':'@opencode/ai/providers/openai-compatible','env':['SYNTH_FIXTURE_KEY'],'settings':{'baseURL':endpoint},'models':{'claude-fable-5-1@default':model}}}}
cfg.write_text(json.dumps(conf));cfg.chmod(0o600)
port=18096;pw=secrets.token_urlsafe(32);env=dict(os.environ,OPENCODE_SERVER_PASSWORD=pw,OPENCODE_SERVER_USERNAME='opencode')
auth='Basic '+base64.b64encode(('opencode:'+pw).encode()).decode();op=urllib.request.build_opener(urllib.request.ProxyHandler({}))
def request(method,route,body=None):
    req=urllib.request.Request('http://127.0.0.1:'+str(port)+route,data=None if body is None else json.dumps(body).encode(),headers={'Authorization':auth,'Content-Type':'application/json'},method=method)
    with op.open(req,timeout=4) as f:
        raw=f.read();return json.loads(raw) if raw else None
project=home/'project';project.mkdir()
proc=subprocess.Popen([str(cli),'serve','--hostname','127.0.0.1','--port',str(port),'--log-level','none'],cwd=project,env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
def stop(p):
    if p and p.poll() is None:
        p.terminate()
        try:p.wait(5)
        except subprocess.TimeoutExpired:p.kill();p.wait()
try:
    for _ in range(100):
        try:assert request('GET','/api/info')['version']=='2.3.0';break
        except Exception:time.sleep(.2)
    else:raise RuntimeError('legacy service not ready')
    q='?location[directory]='+quote(str(project),safe='')
    for _ in range(50):
        try:request('GET','/api/integration/migration-fixture'+q);break
        except Exception:time.sleep(.2)
    else:raise RuntimeError('synthetic integration absent')
    request('POST','/api/integration/migration-fixture/connect/key'+q,{'key':key,'label':'Synthetic local test credential'})
    assert request('GET','/api/integration/migration-fixture'+q)['data']['connections'][0]['method']=='key'
finally:stop(proc)
(home/'data/opencode/opencode.db').chmod(0o600)
print('Legacy 2.3.0 synthetic saved-key fixture ready',flush=True)

def cmd(*args,**kw):return subprocess.run(args,check=True,timeout=35,**kw)
def xdo(*args):return cmd('xdotool',*map(str,args),stdout=subprocess.PIPE,text=True).stdout
def screen(name):
    f=proof/(name+'.png');cmd('import','-window','root',str(f),stderr=subprocess.DEVNULL)
    return f
def ocr(f,psm='11'):
    p=proof/'ocr.png'
    cmd('convert',str(f),'-resize','200%','-colorspace','gray','-contrast-stretch','1%x1%',str(p),stderr=subprocess.DEVNULL)
    return cmd('tesseract',str(p),'stdout','-l','eng','--psm',psm,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True).stdout
def text(name):
    f=screen(name)
    return ocr(f,'11')+'\n'+ocr(f,'6')
def geometry(wid):
    values=dict(line.split('=',1) for line in xdo('getwindowgeometry','--shell',wid).splitlines() if '=' in line)
    return tuple(int(values[k]) for k in ('X','Y','WIDTH','HEIGHT'))
def safe_diagnostic():
    try:
        f=screen('failure')
        stats=cmd('identify','-format','%wx%h colors=%k',str(f),stdout=subprocess.PIPE,text=True).stdout
        visible=norm(ocr(f,'11')+' '+ocr(f,'6'))
        phrases=['Freefall Desktop','What can I help you with','Assistant','New task','OpenCode sync','Select model','Configure model','Enable synchronization','Connecting OpenCode','Freefall Desktop needs','Install required packages','OpenCode connected','Synthetic migration vision','Start task','Screen sharing consent','OpenCode service remote consent','Session finished','Freefall reported denied access','Error','Cannot start Freefall','WebKit','No additional log output']
        found=[x for x in phrases if norm(x) in visible]
        print('Synthetic GUI diagnostics: '+stats+'; OCR normalized chars='+str(len(visible))+'; known OCR labels='+repr(found),flush=True)
        if app is not None:print('App process return code='+str(app.poll()),flush=True)
        if wid is not None:
            try:print('Synthetic AppImage window bounds='+str(geometry(wid)),flush=True)
            except Exception:print('Synthetic AppImage window unavailable',flush=True)
    except Exception:print('Unable to capture synthetic GUI diagnostic',flush=True)
    logs=[proof/'app.log']+list((home/'runtime').glob('freefall-start.*/startup.log'))
    data=' '.join(f.read_bytes()[-20000:].decode('utf-8','replace').lower() for f in logs[:5] if f.is_file())
    if data:
        signatures=['failed to initialize gl','failed to create web process','web process crashed','webprocess','webkit','bwrap','operation not permitted','permission denied','failed to open display','cannot open display','gdk','gtk','dbus','libayatana','missing system packages','needs these system packages','segmentation fault','fatal','panic','no such file or directory','not found','renderer','socket','egl','gpu','no gl implementation','sandbox','failed to establish dbus','failed to connect','unable to get session bus','appimage','web process','failed to launch']
        print('Synthetic app stderr signatures='+repr([x for x in signatures if x in data]),flush=True)
def wait_home(timeout=80):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        if app.poll() is not None:raise RuntimeError('Actual AppImage exited before home surface')
        visible=norm(text('current'))
        controls=['Assistant','New task','OpenCode sync','Select model','Configure model','Task settings']
        if sum(norm(x) in visible for x in controls)>=3:
            print('Actual AppImage home controls verified: '+repr([x for x in controls if norm(x) in visible]),flush=True)
            return
        time.sleep(.5)
    raise RuntimeError('Actual AppImage home controls not visible')
def norm(s):return re.sub(r'[^a-z0-9]','',s.lower())
def wait(phrase,timeout=45):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        if norm(phrase) in norm(text('current')):return
        time.sleep(.5)
    raise RuntimeError('Visible text absent: '+phrase)
def click(x,y):xdo('mousemove',x,y,'click',1);time.sleep(.5)
def clickphrase(phrase,timeout=30):
    end=time.monotonic()+timeout; needle=norm(phrase)
    while time.monotonic()<end:
        f=screen('current'); p=proof/'ocr.png'
        cmd('convert',str(f),'-resize','200%','-colorspace','gray','-contrast-stretch','1%x1%',str(p),stderr=subprocess.DEVNULL)
        import csv,io
        rows=cmd('tesseract',str(p),'stdout','--psm','11','tsv',stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True).stdout
        lines={}
        for w in csv.DictReader(io.StringIO(rows),delimiter='\t'):
            if w.get('level')=='5' and w.get('text','').strip():lines.setdefault((w['block_num'],w['par_num'],w['line_num']),[]).append(w)
        hits=[]
        for line in lines.values():
            for i in range(len(line)):
                for j in range(i+1,min(len(line)+1,i+15)):
                    ws=line[i:j];s=norm(' '.join(w['text'] for w in ws))
                    if s==needle:
                        a=min(int(w['left']) for w in ws);b=max(int(w['left'])+int(w['width']) for w in ws)
                        c=min(int(w['top']) for w in ws);d=max(int(w['top'])+int(w['height']) for w in ws)
                        hits.append(((a+b)//4,(c+d)//4))
                    if not needle.startswith(s):break
        if hits:
            click(*max(hits,key=lambda xy:xy[1]));return
        time.sleep(.5)
    raise RuntimeError('Clickable text absent: '+phrase)
def window(name,timeout=60):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        try:return xdo('search','--onlyvisible','--name',name).split()[-1]
        except (subprocess.CalledProcessError,IndexError):time.sleep(.3)
    raise RuntimeError('Window unavailable')
app=None;editor=None;wid=None
try:
    with (proof/'app.log').open('wb') as log:
        app=subprocess.Popen([os.environ['FREEFALL_VERIFY_APP']],cwd=root,stdout=log,stderr=subprocess.STDOUT)
    end=time.monotonic()+65
    while time.monotonic()<end:
        try:
            candidates=xdo('search','--onlyvisible','--name','^(Freefall|Freefall Desktop)$').split()
            ranked=sorted((geometry(w)[2]*geometry(w)[3],w) for w in set(candidates))
            if ranked and ranked[-1][0]>100000:
                wid=ranked[-1][1];break
        except (subprocess.CalledProcessError,KeyError,ValueError):pass
        if app.poll() is not None:raise RuntimeError('Actual AppImage exited before visible window')
        time.sleep(.4)
    if wid is None:raise RuntimeError('Main AppImage window unavailable')
    xdo('windowmap',wid);xdo('windowraise',wid)
    xdo('windowmove',wid,0,0);xdo('windowsize',wid,1240,810)
    try:xdo('windowfocus',wid)
    except subprocess.CalledProcessError:pass
    time.sleep(3)
    print('Main synthetic AppImage window bounds='+str(geometry(wid)),flush=True)
    if geometry(wid)!=(0,0,1240,810):raise RuntimeError('Main actual window does not match fixed click geometry')
    wait_home();screen('actual-home')
    click(93,396);wait('Enable synchronization');click(390,156);wait('Connect OpenCode')
    clickphrase('Connect OpenCode');wait('compatible runtime will be prepared',70);screen('legacy-connected')
    time.sleep(15)
    click(90,157);click(584,414);wait('Synthetic migration vision')
    screen('first-model');click(700,160);wait('configured',90);wait(alias);screen('managed-selected')
    print('Actual AppImage legacy2.3 catalog + exact selected managed model PASS',flush=True)
    if real:
        editor_file=root/'editor-value.txt';editor_file.write_text('')
        editor=subprocess.Popen([sys.executable,str(pathlib.Path(__file__).with_name('verify-editor.py')),str(editor_file)],cwd=root,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        ed=window('^FreefallFixtureEditor$')
        xdo('windowmove',ed,200,120);xdo('windowsize',ed,650,300);xdo('windowraise',wid)
        click(1150,64);wait('Interaction mode');clickphrase('Background');wait('App or process name')
        clickphrase('App or process name')
        xdo('type','--clearmodifiers','pid:'+str(editor.pid))
        screen('background-settings')
        click(1150,64)
        click(670,373);xdo('type','--clearmodifiers','Type exactly FREEFALL TEST OK into the open editor. Do not send it anywhere. Then stop.')
    else:
        click(670,373);xdo('type','--clearmodifiers','Describe the synthetic test screen without clicking or typing.')
    click(1036,414);wait('Start task');screen('start-consent');clickphrase('Start task')
    wait('OpenCode service remote consent');wait('Runtime: OpenCode 2.6.7');screen('remote-consent');clickphrase('Allow this recipient')
    wait('Screen sharing consent',80);screen('core-consent');clickphrase('Allow this recipient')
    if real:
        xdo('windowraise',ed);xdo('windowfocus',ed)
        for _ in range(100):
            if editor_file.read_text()=='FREEFALL TEST OK':break
            time.sleep(.5)
        assert editor_file.read_text()=='FREEFALL TEST OK','Actual editor value did not match the requested text'
        screen('actual-editor-result');print('PASS: actual offline model and unchanged core typed exact benign editor value',flush=True)
        xdo('windowraise',wid)
    else:
        wait('Session finished',90);screen('session-finished')
        assert len(calls)==1 and calls[0]['image'] and calls[0]['tools']==0
        print('PASS: actual managed 2.3 -> 2.6.7 AppImage Preview complete: one accepted screenshot request, zero tools',flush=True)
except Exception:
    safe_diagnostic()
    raise
finally:
    stop(editor);stop(app)
    if gateway:gateway.shutdown();gateway.server_close()

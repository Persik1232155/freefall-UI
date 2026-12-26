import os,sys,pathlib,subprocess,time,socket,urllib.request,json,base64,secrets,threading,http.server,re,select
from urllib.parse import quote
from verify_task_terminal import classify_terminal,is_success
from verify_owned_task import OwnedTask,explicit_core_failure,explicit_core_user_stop
from verify_native_accessibility import actual_controls,actual_visible_text,descendants
from verify_direct_ui import DirectUI
from verify_task_controls import TaskControls
from verify_invalid_dsl import invalid_dsl_response

root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT'])
home=pathlib.Path(os.environ['HOME'])
assert os.geteuid()!=0 and home==root/'home' and os.environ.get('DISPLAY')
(home/'Downloads').mkdir(mode=0o700)
(home/'config/user-dirs.dirs').write_text('XDG_DOWNLOAD_DIR="$HOME/Downloads"\n')
assert {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
assert all(l.split()[0]=='lo' for l in pathlib.Path('/proc/net/route').read_text().splitlines()[1:] if l.strip())
proof=root/'proof'; proof.mkdir(exist_ok=True)
cli=home/'.local/bin/opencode'
phase=sys.argv[1]
sequence_mode=phase=='mock-stop-restart'
fresh_refuse=phase=='mock-fresh-refuse'
sequence=None
if sequence_mode or fresh_refuse:
    from verify_restart_sequence import SequenceGate,owned_companions,gone
    sequence=SequenceGate()
qa=phase=='qa';direct_mock=phase in ('direct-mock-action','direct-mock-invalid','direct-mock-cancel','direct-mock-cancel-escape');direct_smoke=phase=='direct-click-guided' or direct_mock;route=os.environ.get('FREEFALL_QA_ROUTE','R1') if qa else ('R5' if direct_smoke else 'R1')
assert route in ('R1','R2','R3','R4','R5')
direct=route=='R5';legacy=route in ('R1','R2','R3')
expected_cli='2.3.0' if legacy else '2.6.7'
if not direct:assert subprocess.check_output([str(cli),'--version'],text=True).strip() in (expected_cli,'opencode v'+expected_cli,'v'+expected_cli)
else:assert not cli.exists(),'Direct route must not use a synthetic installed OpenCode CLI'
real=phase in ('real','real-click','real-click-guided','real-type-guided','direct-click-guided','real-folder','qa')
folder=phase=='real-folder'
folder_path=root/'folder-fixture';folder_ready=root/'folder-ready.json'
mock_action=phase in ('mock-action','direct-mock-action')
mock_invalid=phase in ('mock-invalid','direct-mock-invalid');mock_cancel=phase in ('mock-cancel','direct-mock-cancel','direct-mock-cancel-escape','mock-stop-restart');mock_transport=mock_invalid or mock_cancel or fresh_refuse
ghost_mode=os.environ.get('FREEFALL_VERIFY_GHOST')=='1'
assert not ghost_mode or mock_action, 'Ghost proof only runs deterministic synthetic Background phase'
ghost=None
if ghost_mode:
    from verify_ghost_overlay import GhostProof
private=real or mock_action or mock_transport
controls=phase in ('mock-action','direct-mock-action','mock-invalid','mock-cancel','direct-mock-invalid','direct-mock-cancel','direct-mock-cancel-escape','real-click','real-click-guided','direct-click-guided','mock-stop-restart','mock-fresh-refuse')
control_state=root/'control-state.json'
alias='migration-fixture/claude-fable-5-1@default'
wire=os.environ['FREEFALL_VISION_MODEL'] if real else 'synthetic-migrated-vision'
key=pathlib.Path(os.environ['FREEFALL_VISION_KEY_FILE']).read_text().strip() if real else 'synthetic-fixture-key'
endpoint=os.environ['FREEFALL_VISION_BASE_URL'] if real else 'http://127.0.0.1:18085/v1'
assert endpoint.startswith('http://127.0.0.1:') and endpoint.endswith('/v1')
if direct and not direct_mock:
    req=urllib.request.Request(endpoint+'/models',headers={'Authorization':'Bearer '+key});opener=urllib.request.build_opener(urllib.request.ProxyHandler({}));ids=[x['id'] for x in json.load(opener.open(req,timeout=4))['data']];assert ids==[wire],'Direct model must be actually reported by exact local authenticated recipient'
calls=[];gateway_errors=[];first_request=threading.Event();cancel_release=threading.Event();cancel_peer_closed=threading.Event()
remembered_path=home/'.freefall/client-consent.json';remembered_bytes=b'{"accepted":[]}\n';remembered_identity=None
if sequence_mode or fresh_refuse:
    import stat
    remembered_path.parent.mkdir(mode=0o700,exist_ok=False)
    fd=os.open(remembered_path,os.O_WRONLY|os.O_CREAT|os.O_EXCL|os.O_NOFOLLOW,0o600)
    with os.fdopen(fd,'wb') as f:f.write(remembered_bytes)
    st=remembered_path.stat();remembered_identity=(st.st_dev,st.st_ino,st.st_mtime_ns)
    print('Actual isolated matching local recipient remembered acceptance preseeded, exact prior approved empty hosted-recipient set; no actual user file',flush=True)
def verify_remembered_unchanged():
    st=remembered_path.lstat()
    assert stat.S_ISREG(st.st_mode) and st.st_uid==os.geteuid() and st.st_mode&0o077==0 and st.st_nlink==1
    assert (st.st_dev,st.st_ino,st.st_mtime_ns)==remembered_identity and remembered_path.read_bytes()==remembered_bytes,'Remembered original consent file changed'

def access_connection():
    from gi.repository import Gio,GLib
    session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    session.call_sync('org.a11y.Bus','/org/a11y/bus','org.freedesktop.DBus.Properties','Set',GLib.Variant('(ssv)',('org.a11y.Status','IsEnabled',GLib.Variant('b',True))),None,Gio.DBusCallFlags.NONE,4000,None)
    addr=session.call_sync('org.a11y.Bus','/org/a11y/bus','org.a11y.Bus','GetAddress',None,None,Gio.DBusCallFlags.NONE,4000,None).unpack()[0]
    return Gio.DBusConnection.new_for_address_sync(addr,Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT|Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,None,None)
def inspect_target(conn,pid,extra_names=()):
    from gi.repository import Gio,GLib
    known_names={'Add one','QA entry','QA editor','Unrelated reference','Unrelated flag','File','Edit','View','Go','Help','New Folder','Folder name','Create'} | set(extra_names)
    def call(dest,path,iface,method,args=None):return conn.call_sync(dest,path,iface,method,args,None,Gio.DBusCallFlags.NONE,1500,None).unpack()
    def pid_of(bus):return call('org.freedesktop.DBus','/org/freedesktop/DBus','org.freedesktop.DBus','GetConnectionUnixProcessID',GLib.Variant('(s)',(bus,)))[0]
    def children(ref):return call(*ref,'org.a11y.atspi.Accessible','GetChildren')[0]
    roots=children(('org.a11y.atspi.Registry','/org/a11y/atspi/accessible/root'))
    target=[]
    for r in roots:
        try:
            if pid_of(r[0])==pid:target.append(tuple(r))
        except GLib.Error:pass
    hits=[];queue=target[:];seen=set()
    while queue and len(seen)<150:
        ref=tuple(queue.pop(0))
        if ref in seen:continue
        seen.add(ref)
        try:
            if pid_of(ref[0])!=pid:continue
            name=call(*ref,'org.freedesktop.DBus.Properties','Get',GLib.Variant('(ss)',('org.a11y.atspi.Accessible','Name')))[0]
            role=call(*ref,'org.a11y.atspi.Accessible','GetRoleName')[0];flags=call(*ref,'org.a11y.atspi.Accessible','GetState')[0]
            if name in known_names:
                ext=call(*ref,'org.a11y.atspi.Component','GetExtents',GLib.Variant('(u)',(0,)))
                if len(ext)==1 and isinstance(ext[0],(list,tuple)):ext=ext[0]
                hits.append({'name':name,'role':role,'rect':list(ext),'showing':bool(flags and flags[0]&(1<<25)),'enabled':bool(flags and flags[0]&(1<<8))})
            queue.extend(children(ref))
        except GLib.Error:pass
    return len(target),hits

def deterministic_action(messages):
    from verify_prompt_envelope import decode_user,fixture_rows
    meta=[]
    for message in messages:
        content=message.get('content')
        if isinstance(content,str):parts=['string'];value=content
        elif isinstance(content,list):parts=[str(part.get('type','unknown')) for part in content if isinstance(part,dict)];value='\n'.join(str(part.get('text','')) for part in content if isinstance(part,dict) and part.get('type')=='text')
        else:parts=[type(content).__name__];value=''
        meta.append({'role':message.get('role'),'parts':parts,'text_chars':len(value),'outer_element_header':'Elements (accessibility' in value})
    decoded=decode_user(messages[-1],require_managed=not direct);text=decoded.pop('text');rows=fixture_rows(text)
    known=[row for row in rows if row['name'] in ('Add one','QA entry','Unrelated reference','Unrelated flag')]
    print('Actual '+('direct' if direct else 'managed')+' provider request schema (no text/image bytes): '+json.dumps({'outer':meta,'decoded':{**decoded,'element_header':'Elements (accessibility' in text,'row_count':len(rows),'known_fixture_rows':known}},separators=(',',':')),flush=True)
    if not control_state.is_file():raise ValueError('Synthetic target state unavailable')
    observed=json.loads(control_state.read_text())
    if observed['reference']!='UNCHANGED' or observed['flag'] or observed['count']>(2 if ghost_mode else 1):raise ValueError('Unexpected independent fixture state')
    if observed['count']==0:role,name,verb='button','Add one','press'
    elif observed['text']!='SYNTHETIC OK':role,name,verb='field','QA entry','type'
    else:return 'done "Deterministic fixture verified"\n','done'
    rows=[line.strip() for line in text.splitlines() if re.match(r'^\s*#\d+\s+',line)]
    pattern=r'^#(\d+) '+role+r' "'+re.escape(name)+r'"(?:\s*=\s*"[^"\n]*")? @\d+,\d+$'
    hits=[m[1] for l in rows if (m:=re.fullmatch(pattern,l))]
    if len(hits)!=1:
        print('Deterministic action waits for actual unique accessible element; expected='+name+'; observed_nonsecret_role_count='+str(sum(' '+role+' ' in l for l in rows)),flush=True)
        if len(calls)>6:raise ValueError('Actual expected accessibility element not in table')
        return 'wait 700\n','wait'
    result=verb+' #'+hits[0]+(' "SYNTHETIC OK"' if verb=='type' else '')+'\n'
    print('Deterministic mock only: actual accessible '+role+' '+name+' matched element #'+hits[0]+'; proposed '+verb,flush=True)
    return result,verb
class Gateway(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a):pass
    def do_GET(self):
        if self.path!='/v1/models':return self.send_error(404)
        if direct_mock and self.headers.get('Authorization')!='Bearer '+key:return self.send_error(401)
        self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(json.dumps({'data':[{'id':wire}]}).encode())
    def do_POST(self):
        arrival_ns=time.monotonic_ns()
        try:
            n=int(self.headers.get('Content-Length','0'));assert 0<n<16*1024*1024
            x=json.loads(self.rfile.read(n)); m=x.get('messages',[])
            image=any('data:image/' in json.dumps(v) for v in m); tools=len(x.get('tools') or [])
            assert self.path=='/v1/chat/completions' and self.headers.get('Authorization')=='Bearer '+key and x['model']==wire and image and tools==0 and (not direct_mock or x.get('stream') is True)
            if (sequence_mode or fresh_refuse) and not sequence.admit(arrival_ns,json.dumps(m,ensure_ascii=False)):
                gateway_errors.append('sequence-consent-violation')
                print('SEQUENCE_PROVIDER_REFUSED '+json.dumps(sequence.proof(),separators=(',',':')),flush=True)
                self.send_error(403,'Exact current fresh consent not established');return
            if ghost_mode:
                assert ghost is not None, 'No synthetic ghost target prepared before request'
                ghost.wait_first_request()
                if any(c['action']=='press' for c in calls):ghost.wait_click()
                if any(c['action']=='type' for c in calls):ghost.wait_second()
            if mock_cancel and (not sequence_mode or sequence.stage==1):
                from verify_prompt_envelope import decode_user
                decoded=decode_user(m[-1],require_managed=not direct);assert decoded['images']>=1
                assert not calls,'Unexpected second provider request during cancellation hold'
                held={'image':image,'tools':tools,'roles':[v['role'] for v in m],'action':'hold','closed_ns':None};calls.append(held)
                first_request.set()
                deadline=time.monotonic()+35
                while time.monotonic()<deadline:
                    try:
                        readable,_,_=select.select([self.connection],[],[],.025)
                        closed=bool(readable and self.connection.recv(1,socket.MSG_PEEK|socket.MSG_DONTWAIT)==b'')
                    except (ConnectionResetError,BrokenPipeError,OSError):closed=True
                    if closed:
                        held['closed_ns']=time.monotonic_ns();cancel_peer_closed.set()
                        print('Actual held synthetic model connection closed without output',flush=True)
                        return
                raise RuntimeError('Bounded held synthetic model peer close not observed')
            if mock_invalid:
                out=invalid_dsl_response(m,json.loads(control_state.read_text()),len(calls),require_managed=not direct);action='invalid_dsl'
                print('Synthetic non-LLM transport: returning exclusively unknown DSL verb for current scoped ID',flush=True)
            else:out,action=deterministic_action(m) if mock_action or sequence_mode else ('say "Synthetic GUI verified"\ndone "Synthetic test complete"\n','preview')
            sent={'image':image,'tools':tools,'roles':[v['role'] for v in m],'action':action,'sse_done_sent':False};calls.append(sent)
            self.send_response(200);self.send_header('Content-Type','text/event-stream');self.end_headers()
            for delta,reason in [({'role':'assistant','content':out},None),({},'stop')]:
                self.wfile.write(('data: '+json.dumps({'id':'synthetic','object':'chat.completion.chunk','created':0,'model':wire,'choices':[{'index':0,'delta':delta,'finish_reason':reason}]})+'\n\n').encode());self.wfile.flush()
            self.wfile.write(b'data: [DONE]\n\n');self.wfile.flush();sent['sse_done_sent']=True
        except Exception as e:
            gateway_errors.append(type(e).__name__)
            if ghost_mode and ghost is not None:ghost.report_failure()
            self.send_error(400,'Synthetic fixture rejected')
gateway=None
if not real:
    gateway=http.server.ThreadingHTTPServer(('127.0.0.1',18085),Gateway)
    threading.Thread(target=gateway.serve_forever,daemon=True).start()
if direct_mock:
    req=urllib.request.Request(endpoint+'/models',headers={'Authorization':'Bearer '+key});opener=urllib.request.build_opener(urllib.request.ProxyHandler({}));ids=[x['id'] for x in json.load(opener.open(req,timeout=4))['data']];assert ids==[wire],'Direct synthetic model must be actually reported by exact local recipient'
def stop(p):
    if p and p.poll() is None:
        p.terminate()
        try:p.wait(5)
        except subprocess.TimeoutExpired:p.kill();p.wait()
if not direct:
    cfg=home/'config/opencode/opencode.json'
    model={'modelID':wire,'package':'@opencode/ai/providers/openai-compatible','name':'Synthetic migration vision','type':'chat','capabilities':{'tools':True,'input':['text','image'],'output':['text'],'temperature':False},'limit':{'context':16384,'output':512}}
    auth_settings={'baseURL':endpoint}
    if route=='R2':auth_settings['apiKey']=key
    if route=='R3':auth_settings['apiKey']='{env:SYNTH_FIXTURE_KEY}';os.environ['SYNTH_FIXTURE_KEY']=key
    conf={'model':alias,'automations':False,'snapshots':False,'plugins':[],'providers':{'migration-fixture':{'name':'Synthetic migration gateway','package':'@opencode/ai/providers/openai-compatible',**({'env':['SYNTH_FIXTURE_KEY']} if route in ('R1','R4') else {}),'settings':auth_settings,'models':{'claude-fable-5-1@default':model}}}}
    cfg.write_text(json.dumps(conf));cfg.chmod(0o600)
    port=18096;pw=secrets.token_urlsafe(32);env=dict(os.environ,OPENCODE_SERVER_PASSWORD=pw,OPENCODE_SERVER_USERNAME='opencode')
    auth='Basic '+base64.b64encode(('opencode:'+pw).encode()).decode();op=urllib.request.build_opener(urllib.request.ProxyHandler({}))
    def request(method,route,body=None):
        req=urllib.request.Request('http://127.0.0.1:'+str(port)+route,data=None if body is None else json.dumps(body).encode(),headers={'Authorization':auth,'Content-Type':'application/json'},method=method)
        with op.open(req,timeout=4) as f:
            raw=f.read();return json.loads(raw) if raw else None
    project=home/'project';project.mkdir()
    proc=subprocess.Popen([str(cli),'serve','--hostname','127.0.0.1','--port',str(port),'--log-level','none'],cwd=project,env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)

    try:
        for _ in range(100):
            try:assert request('GET','/api/info')['version']==expected_cli;break
            except Exception:time.sleep(.2)
        else:raise RuntimeError('legacy service not ready')
        q='?location[directory]='+quote(str(project),safe='')
        for _ in range(50):
            try:request('GET','/api/integration/migration-fixture'+q);break
            except Exception:time.sleep(.2)
        else:raise RuntimeError('synthetic integration absent')
        if route in ('R1','R4'):
            request('POST','/api/integration/migration-fixture/connect/key'+q,{'key':key,'label':'Synthetic local test credential'})
            assert request('GET','/api/integration/migration-fixture'+q)['data']['connections'][0]['method']=='key'
        else:
            actual=request('GET','/api/provider/migration-fixture'+q)['data'];assert isinstance(actual,dict) and (actual.get('id') is None or actual['id']=='migration-fixture') and (actual.get('providerID') is None or actual['providerID']=='migration-fixture')
            assert route in ('R2','R3') and actual.get('settings',{}).get('baseURL')==endpoint
    finally:stop(proc)
    db=home/'data/opencode/opencode.db'
    if db.is_file():db.chmod(0o600)
    print('Actual synthetic route source prepared: '+route+' installed-version='+expected_cli+' credential-kind='+{'R1':'saved-key','R2':'inline','R3':'documented environment reference','R4':'installed saved-key'}[route],flush=True)
else:print('Actual direct local-model route: exact authenticated /models response, no OpenCode CLI/config',flush=True)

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
        phrases=['Freefall Desktop','What can I help you with','Assistant','New task','OpenCode sync','Select model','Configure model','Enable synchronization','Connecting OpenCode','Freefall Desktop needs','Install required packages','OpenCode connected','Synthetic migration vision','Start task','Allow this recipient','Cancel','Runtime: OpenCode 2.6.7','Screen sharing consent','OpenCode service remote consent','Session finished','Freefall reported denied access','Error','Cannot start Freefall','Private mode needs the AT-SPI bus','at-spi2-core','target app','no target','WebKit','No additional log output']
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
        locations=[];categories=[];frames=[]
        for f in logs[:5]:
            if not f.is_file():continue
            raw=f.read_bytes()[-100000:].decode('utf-8','replace')
            for m in re.finditer(r"(?im)^thread [^\n]{1,80} panicked at (?:[^\n]*[/\\])?([A-Za-z0-9_]+\.rs):(\d+):(\d+):?",raw):locations.append({'file':m[1],'line':int(m[2]),'column':int(m[3])})
            for category in ('called `Option::unwrap()`','called `Result::unwrap()`','already borrowed','not on the main thread','assertion failed','GTK','X11','GDK','deadlock'):
                if 'panicked at' in raw and category.lower() in raw.lower():categories.append(category)
            if 'panicked at' in raw:
                for name in re.findall(r'(?m)^\s*\d+:\s+(?:0x[0-9a-f]+\s+-\s+)?((?:freefall_desktop|tauri|tao|gtk|gdk|glib|std|core)::[A-Za-z0-9_:$<>.-]{1,180})',raw):
                    if len(frames)<8:frames.append(name)
        print('Synthetic app panic metadata: sites='+repr(locations[:5])+' categories='+repr(sorted(set(categories)))+' stack_top='+repr(frames),flush=True)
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
regions={
    'Enable synchronization':[(370,130,550,60)],
    'Connect OpenCode':[(380,210,480,400),(670,520,180,65)],
    'compatible runtime will be prepared':[(370,175,735,75)],
    'Synthetic migration vision':[(525,125,440,130)],
    'configured':[(690,42,405,55)],
    'migration-fixture/claude-fable-5-1@default':[(680,40,425,65),(520,130,440,145),(390,240,465,170),(390,180,465,350)],
    'app-managed private compatible OpenCode runtime':[(390,140,465,470)],
    'installed OpenCode runtime':[(390,140,465,470)],
    'qwen3-vl-2b-instruct':[(390,240,465,200),(390,165,465,400),(800,90,430,700)],
    'qwen3-vl-4b-instruct':[(390,240,465,200),(390,165,465,400),(800,90,430,700)],
    'Provider: migration-fixture':[(390,210,465,220),(390,140,465,470)],
    'OpenCode model: claude-fable-5-1@default':[(390,210,465,220),(390,140,465,470)],
    'Resolved model: '+wire:[(390,210,465,240),(390,140,465,470)],
    'Declared recipient: '+endpoint:[(390,210,465,260),(390,140,465,470)],
    'Start task':[(380,180,480,445),(670,540,185,65)],
    'OpenCode service remote consent':[(380,110,480,580),(395,170,445,75)],
    'Runtime: OpenCode 2.6.7':[(400,280,430,155)],
    'Screen sharing consent':[(380,260,480,280),(395,325,450,60)],
    'Allow this recipient':[(665,620,185,75),(665,465,185,75)],
    'Session finished':[(390,375,710,150)],
    'Copy':[(850,420,240,150)],
    'Interaction mode':[(800,90,430,700)],
    'Background':[(800,90,430,700)],
    'App or process name':[(800,90,430,700)],
    '60 seconds':[(800,90,430,700)],
    '300 seconds':[(800,90,430,700),(390,240,465,170),(390,180,465,350)],
    'Task timeout: 300 seconds':[(390,240,465,170),(390,180,465,350),(390,140,465,470)],
}
A11Y_CODE=r"""
import sys,json,time,re
from gi.repository import Gio,GLib
norm=lambda x:re.sub(r'[^a-z0-9]','',str(x).lower())
needle=norm(sys.argv[1]);include_offscreen=len(sys.argv)>2 and sys.argv[2]=='offscreen'
bus=Gio.bus_get_sync(Gio.BusType.SESSION,None)
reply=bus.call_sync('org.a11y.Bus','/org/a11y/bus','org.a11y.Bus','GetAddress',None,None,Gio.DBusCallFlags.NONE,450,None)
connection=Gio.DBusConnection.new_for_address_sync(reply.unpack()[0],Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT|Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,None,None)
def call(ref,interface,method,args=None):
    return connection.call_sync(ref[0],ref[1],interface,method,args,None,Gio.DBusCallFlags.NONE,180,None).unpack()
def prop(ref,name):
    return call(ref,'org.freedesktop.DBus.Properties','Get',GLib.Variant('(ss)',('org.a11y.atspi.Accessible',name)))[0]
def children(ref):
    return call(ref,'org.a11y.atspi.Accessible','GetChildren')[0]
roots=children(('org.a11y.atspi.Registry','/org/a11y/atspi/accessible/root'))
queue=[]
for ref in roots:
    try:
        if 'freefall' in norm(prop(ref,'Name')):queue.append(ref)
    except Exception:pass
seen=set();hits=[];deadline=time.monotonic()+2.3
while queue and len(seen)<180 and time.monotonic()<deadline:
    ref=tuple(queue.pop(0))
    if ref in seen:continue
    seen.add(ref)
    try:
        name=norm(prop(ref,'Name'))
        role=None
        if needle.startswith(('sessionfinished','stopped','ended','error','taskoutput','tasktimeout','provider','opencodemodel','resolvedmodel','declaredrecipient','appmanagedprivatecompatible','installedopencoderuntime')) and needle not in name:
            role=call(ref,'org.a11y.atspi.Accessible','GetRoleName')[0]
            if role in ('paragraph','text','static','section','label'):
                try:name=norm(call(ref,'org.a11y.atspi.Text','GetText',GLib.Variant('(ii)',(0,-1)))[0])
                except Exception:pass
        if needle and (needle in name):
            if role is None:role=call(ref,'org.a11y.atspi.Accessible','GetRoleName')[0]
            box=call(ref,'org.a11y.atspi.Component','GetExtents',GLib.Variant('(u)',(0,)))
            if len(box)==1 and isinstance(box[0],(list,tuple)):box=box[0]
            if len(box)==4:
                x,y,w,h=box
                if include_offscreen or (0<=x<1280 and 0<=y<1024 and 0<w<=1240 and 0<h<=810):
                    states=call(ref,'org.a11y.atspi.Accessible','GetState')[0]
                    hits.append({'x':x+w//2,'y':y+h//2,'role':role,'checked':bool(states and states[0]&16),'name_exact':name==needle,'focused':bool(states and states[0]&(1<<12)),'enabled':bool(states and states[0]&(1<<8)),'showing':bool(states and states[0]&(1<<25)),'editable':bool(states and states[0]&(1<<7))})
        queue.extend(children(ref))
    except Exception:pass
print(json.dumps(hits))
"""
def a11y_find(phrase,include_offscreen=False):
    try:
        label={'App or process name':'Application name','60 seconds':'Task timeout','Paste your API key':'API key'}.get(phrase,phrase)
        r=subprocess.run([sys.executable,'-c',A11Y_CODE,label]+(['offscreen'] if include_offscreen else []),stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,timeout=4)
        return json.loads(r.stdout) if r.returncode==0 else []
    except Exception:return []
def owned_window_pid():
    pid=int(xdo('getwindowpid',wid).strip())
    if pid not in descendants(app.pid):raise RuntimeError('Actual native window process not owned by synthetic fixture')
    return pid
def owned_control_query(labels):
    pid=owned_window_pid()
    try:evidence=actual_controls(pid,labels)
    except Exception as e:
        print('Actual isolated accessibility query unavailable: '+type(e).__name__,flush=True);return []
    if evidence['owned_access_roots']<1:return []
    return [{**h,'name_exact':True,'owned_exact':True} for h in evidence['hits']]
def task_terminal():
    labels=['Export','Task output','Ended','Error','Session finished.','Stopped.']
    hits=owned_control_query(labels)
    return classify_terminal(lambda label:[h for h in hits if h['label']==label],owned_webkit=True)
def owned_click(label,timeout=10):
    deadline=time.monotonic()+timeout
    while time.monotonic()<deadline:
        hits=[]
        for h in owned_control_query([label]):
            if not h['enabled'] or not h['showing'] or len(h['rect'])!=4:continue
            if h.get('role') not in ('push button','button') and 'Action' not in h.get('interfaces',[]):continue
            x,y,w,k=h['rect']
            if w>0 and k>0 and 0<=x+w//2<1240 and 0<=y+k//2<810:hits.append((x+w//2,y+k//2))
        if len(set(hits))==1:click(*hits[0]);return
        time.sleep(.25)
    raise RuntimeError('Exact owned accessible control unavailable: '+label)
def task_controls():
    return TaskControls(DirectUI(proof,owned_window_pid()))
def exact_task_input(name,value):
    task_controls().input(name,value)
def exact_task_action(name,region=(0,0,1240,810)):
    task_controls().action(name,region)
def exact_start_action():
    task_controls().start_action()
def verify_direct_start_disclosure(provider,recipient,target,seconds,mode='Background'):
    task_controls().start_disclosure(provider,recipient,target,seconds,mode)
def verify_service_start_disclosure(reference,recipient,target,seconds,mode):
    task_controls().text(['Start task?',mode+' mode · '+target,'Model: '+reference+' · '+recipient,'Task timeout: '+str(seconds)+' seconds'])
def native_private_export(kind):
    return task_controls().private_export(home,kind)
def begin_owned_task():
    tracker=OwnedTask(owned_window_pid());end=time.monotonic()+18
    while time.monotonic()<end:
        state=tracker.poll()
        if state['observed_both'] and state['live_brain'] and state['live_client']:
            print('Actual owned original brain/client processes independently attested before screen-sharing approval',flush=True)
            return tracker
        time.sleep(.3)
    raise RuntimeError('Actual owned original brain and client lifetimes not independently attested')
def fresh_clipboard_from(label):
    sentinel='freefall-synthetic-clipboard-'+secrets.token_hex(12)
    subprocess.run(['xclip','-i','-selection','clipboard'],input=sentinel,text=True,check=True,timeout=5)
    def read():return subprocess.run(['xclip','-o','-selection','clipboard'],check=True,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,timeout=5).stdout
    assert read()==sentinel,'Fresh synthetic clipboard sentinel not established'
    try:owned_click(label)
    except RuntimeError:clickphrase(label,timeout=6)
    deadline=time.monotonic()+5
    while time.monotonic()<deadline:
        raw=read()
        if raw and raw!=sentinel:return raw[:65536]
        time.sleep(.15)
    raise RuntimeError('Actual copied current transcript/report unavailable or stale')
def report_current_terminal(report):
    active=re.findall(r'^Task active:\s*(yes|no|unknown)\s*$',report,re.M)
    current=re.findall(r'^Current task run:\s*(\d+|none)\s*$',report,re.M)
    terminal_id=re.findall(r'^Current task terminal run:\s*(\d+|none)\s*$',report,re.M)
    outcome=re.findall(r'^Current task terminal outcome:\s*(stopped|exited|error|none)\s*$',report,re.M)
    if len(active)!=1 or len(current)!=1 or len(terminal_id)!=1 or len(outcome)!=1:raise RuntimeError('Exact fresh native current-run terminal report fields unavailable')
    if outcome[0]=='none':
        if terminal_id[0]!='none':raise RuntimeError('Native empty terminal outcome carries an old identity')
    elif active[0]!='no' or current[0]=='none' or current[0]!=terminal_id[0]:
        raise RuntimeError('Native terminal outcome is not for exact current inactive run')
    return {'active':active[0],'current':current[0],'terminal_id':terminal_id[0],'outcome':outcome[0]}
def fresh_report_via_diagnostics():
    try:owned_click('Diagnostics')
    except RuntimeError:clickphrase('Diagnostics',timeout=6)
    wait('System check',15)
    try:report=fresh_clipboard_from('Copy report');source='fresh_diagnostic_clipboard'
    except Exception:report=native_private_export('report');source='fresh_private_diagnostic_export'
    try:owned_click('Assistant')
    except RuntimeError:clickphrase('Assistant',timeout=6)
    return report,source
def verify_active_current_stop():
    report,_=fresh_report_via_diagnostics()
    evidence=report_current_terminal(report)
    if evidence['active']!='yes' or evidence['current']=='none' or evidence['outcome']!='none' or evidence['terminal_id']!='none':raise RuntimeError('Active actual native run unexpectedly has a terminal receipt')
    print('Actual held active native run has no terminal outcome: run='+evidence['current'],flush=True)
    return evidence['current']
def terminal_after_owned(tracker,timeout=35,expected_cancel=False,before_ui=None,expected_run=None):
    deadline=time.monotonic()+timeout
    while time.monotonic()<deadline:
        state=tracker.poll()
        if state['quiet_after_both']:break
        time.sleep(.3)
    else:raise RuntimeError('Actual owned original task processes did not reach sustained quiet')
    print('Actual original brain and client exited; both exact identities gone for >=3s',flush=True)
    if before_ui is not None:before_ui()
    xdo('windowraise',wid);xdo('windowfocus',wid)
    raw=None;transcript_source='unavailable';idle_source='unavailable';native_active_seen=False;native_terminal=None
    try:
        try:owned_click('Diagnostics')
        except RuntimeError:clickphrase('Diagnostics',timeout=6)
        wait('System check',15)
        idle_deadline=time.monotonic()+35
        while True:
            try:report=fresh_clipboard_from('Copy report');source='fresh_diagnostic_clipboard'
            except Exception:
                report=native_private_export('report');source='fresh_private_diagnostic_export'
            active=re.findall(r'^Task active:\s*(yes|no)\s*$',report,re.M)
            if active==['no']:
                idle_source=source;native_terminal=report_current_terminal(report);break
            if active==['yes']:native_active_seen=True
            if active!=['yes'] or time.monotonic()>=idle_deadline:raise RuntimeError('Actual native UI report did not attest task inactive')
            print('Actual owned core quiet; native task still active during cleanup, waiting for fresh report',flush=True)
            time.sleep(.5)
        try:owned_click('Assistant')
        except RuntimeError:clickphrase('Assistant',timeout=6)
        print('Actual fresh native diagnostic report independently attested Task active: no; reading current Assistant transcript only now; current terminal='+str(native_terminal),flush=True)
    except Exception:
        try:owned_click('Assistant')
        except RuntimeError:pass
        if (native_active_seen and idle_source=='unavailable') or expected_cancel or not task_terminal():raise RuntimeError('Actual UI inactive state not independently attested')
        idle_source='exact_inactive_transcript'
    status=task_terminal()
    error_visible=any(h['showing'] for h in owned_control_query(['Error']))
    stopped_visible=any(h['showing'] for h in owned_control_query(['Stopped.']))
    labels=['Error','Ended','Stopped.','Session finished.']
    bounds=[h['rect'] for h in owned_control_query(['Task output']) if h['showing'] and len(h['rect'])==4 and h['rect'][2]>0 and 100<h['rect'][1]<810]
    if len(set(map(tuple,bounds)))==1:
        output_y=bounds[0][1]
        status_region=(244,max(85,output_y-240),996,min(240,output_y-85))
        try:exact=actual_visible_text(owned_window_pid(),labels,status_region,exact=True,max_height=80)
        except Exception:exact={'owned_access_roots':0}
        if exact['owned_access_roots']>0:
            matches=exact['matches'];error_visible=error_visible or matches['Error'];stopped_visible=stopped_visible or matches['Stopped.']
            print('Actual owned exact pre-output terminal status text matches='+repr(matches),flush=True)
            if matches['Ended'] and matches['Stopped.']:status='stopped'
            elif matches['Ended'] and matches['Session finished.']:status='finished'
            elif matches['Error'] and status in (None,'ended_unknown'):status='error'
    native_stopped=status=='stopped'
    if not status:
        f=screen('terminal-after-native-idle')
        if phrase_visible('Task output',f) and phrase_visible('Export',f) and phrase_visible('Ended',f) and phrase_visible('Session finished',f):status='finished'
    try:
        raw=fresh_clipboard_from('Copy');transcript_source='fresh_clipboard'
    except Exception:
        print('Actual task transcript clipboard unavailable after native idle; trying separate native private Export consent',flush=True)
        try:
            raw=native_private_export('output');transcript_source='fresh_private_export'
        except Exception as e:
            print('Actual private task output export unavailable after native idle: '+type(e).__name__,flush=True)
    if raw is not None and explicit_core_failure(raw):status='error'
    outcome=native_terminal['outcome'] if native_terminal else 'none'
    if outcome=='error':status='error'
    elif outcome=='stopped':status='stopped'
    elif outcome=='exited' and status in (None,'ended_unknown') and raw is not None:status='finished'
    stop_source=None
    if expected_cancel:
        if native_terminal is not None and outcome=='stopped' and expected_run is not None and native_terminal['current']==expected_run:
            stop_source='exact_native_current_stopped';status='stopped'
        if stop_source is None:status='inactive_unknown' if status=='stopped' else status
    elif error_visible and status in (None,'ended_unknown'):
        status='error'
    if raw is None:
        if idle_source=='unavailable':raise RuntimeError('No independently attested inactive state')
        if expected_cancel and status=='stopped':
            print('Actual explicit user-stopped terminal and independently inactive; no output was delivered',flush=True)
        elif status=='error' or error_visible:
            status='error'
            print('Actual explicit terminal Error, independently inactive and owned core quiet; no current transcript, failure only',flush=True)
        else:raise RuntimeError('No fresh current transcript and no explicit actual terminal error')
        raw=''
    evidence={'owned_brain_client_exited':True,'transcript_source':transcript_source,'idle_source':idle_source,'explicit_error_without_transcript':transcript_source=='unavailable' and status=='error','native_terminal':native_terminal}
    if expected_cancel:
        evidence['stop_source']=stop_source
        print('Actual explicit Stop evidence source='+str(stop_source)+'; wrapper_stopped='+str(native_stopped or stopped_visible)+'; original_escape_marker='+str(raw is not None and explicit_core_user_stop(raw)),flush=True)
    print('Actual scoped terminal evidence state='+str(status or 'inactive_unknown')+'; transcript_source='+transcript_source+'; owned core quiet',flush=True)
    return status or 'inactive_unknown',raw,evidence
def verify_new_task_after_terminal():
    xdo('windowraise',wid);xdo('windowfocus',wid);xdo('key','--clearmodifiers','ctrl+n')
    deadline=time.monotonic()+15
    labels=['What can I help you with?','Describe a task. Choose how Freefall should help on your desktop.']
    while time.monotonic()<deadline:
        hits=owned_control_query(labels)
        if any(h['showing'] for h in hits):
            print('Actual Ctrl+N accepted after terminal task; exact fresh empty task heading observed',flush=True)
            return
        f=screen('fresh-task-after-terminal')
        if any(phrase_visible(label,f) for label in labels):
            print('Actual Ctrl+N accepted after terminal task; visible fresh task heading observed',flush=True)
            return
        time.sleep(.35)
    raise RuntimeError('Actual new task surface after Ctrl+N not independently attested')
def await_terminal(timeout=30,allow_stop=False):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        status=task_terminal()
        if status:
            print('Actual inactive transcript terminal state='+status,flush=True)
            return status
        # Called only after re-raising the actual app window, not while the
        # target is active. The inactive-only Export control corroborates OCR.
        f=screen('terminal-current')
        if phrase_visible('Task output',f) and phrase_visible('Export',f):
            if phrase_visible('Ended',f) and phrase_visible('Session finished',f):return 'finished'
            if phrase_visible('Stopped.',f) and phrase_visible('Ended',f):return 'stopped'
            if any(h.get('name_exact') for h in a11y_find('Error',include_offscreen=True)):return 'error'
        time.sleep(.5)
    if allow_stop:
        stop_hits=[h for h in a11y_find('Stop') if h['name_exact'] and h['role'] in ('push button','button') and h['enabled'] and h['showing']]
        if len(stop_hits)==1:
            h=stop_hits[0];click(h['x'],h['y'])
            return await_terminal(25,allow_stop=False)
    # A missing Stop label is not evidence. Use the actual, credential-free
    # diagnostic UI report to independently prove that no task remains active.
    try:
        clickphrase('Diagnostics',timeout=6);wait('System check',15);clickphrase('Copy report',timeout=8)
        report=subprocess.run(['xclip','-o','-selection','clipboard'],check=True,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,timeout=4).stdout
        active=re.findall(r'^Task active:\s*(yes|no)\s*$',report,re.M)
        clickphrase('Assistant',timeout=8)
        if active==['no']:
            status=task_terminal()
            if not status:
                f=screen('terminal-after-inactive-report')
                if phrase_visible('Ended',f) and phrase_visible('Session finished',f):status='finished'
                elif phrase_visible('Ended',f) and phrase_visible('Stopped.',f):status='stopped'
                elif any(h.get('name_exact') for h in a11y_find('Error',include_offscreen=True)):status='error'
            print('Actual diagnostic report independently attested Task active: no; terminal='+str(status or 'inactive_unknown'),flush=True)
            return status or 'inactive_unknown'
    except Exception:pass
    raise RuntimeError('No independently attested terminal transcript state')
def crop_ocr(f,box,psm='6',tsv=False):
    x,y,w,h=box;p=proof/'ocr-crop.png';scale=4
    cmd('convert',str(f),'-crop',f'{w}x{h}+{x}+{y}','+repage','-resize',f'{scale*100}%','-colorspace','gray','-contrast-stretch','1%x1%',str(p),stderr=subprocess.DEVNULL)
    args=['tesseract',str(p),'stdout','-l','eng','--psm',psm]
    if tsv:args.append('tsv')
    return cmd(*args,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True).stdout
def phrase_visible(phrase,f):
    needle=norm(phrase)
    for box in regions.get(phrase,[]):
        for psm in ['6','11','7']:
            if needle in norm(crop_ocr(f,box,psm)):return True
    return needle in norm(ocr(f,'11')+' '+ocr(f,'6'))
def wait(phrase,timeout=45):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        f=screen('current')
        if phrase_visible(phrase,f):
            print('Actual GUI stage verified: '+phrase,flush=True);return
        if a11y_find(phrase):
            print('Actual GUI stage verified via accessible visible bounds: '+phrase,flush=True);return
        time.sleep(.5)
    raise RuntimeError('Visible text absent: '+phrase)
def verify_modal_timeout():
    try:wait('Task timeout: 300 seconds',24)
    except RuntimeError:
        f=screen('start-timeout-diagnostic')
        crops=[crop_ocr(f,r,psm) for r in regions['Task timeout: 300 seconds'] for psm in ('6','11','7')]
        visible=' '.join(crops)
        exact=re.findall(r'(?i)task\s+time[o0]ut\s*[:;]?\s*(\d{1,4}\s*(?:seconds?|s)\b|no time limit)',visible)
        print('Actual synthetic Start modal timeout OCR matches='+repr(sorted(set(exact)))+'; crop geometry='+repr(regions['Task timeout: 300 seconds']),flush=True)
        raise
def checkbox_mean(name):
    f=screen(name)
    return float(cmd('convert',str(f),'-crop','12x12+384+150','+repage','-colorspace','gray','-format','%[fx:mean]','info:',stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True).stdout)
def checkbox_checked_state():
    hits=[x for x in a11y_find('Enable synchronization') if 'check' in x.get('role','').lower()]
    return hits[0]['checked'] if len(hits)==1 else None

def click(x,y):xdo('mousemove',x,y,'click',1);time.sleep(.5)
def sequence_consent_click(x,y):
    if not sequence_mode:raise RuntimeError('Not a sequence verification')
    xdo('mousemove',x,y)
    sequence.begin_click()
    xdo('click',1)
    sequence.finish_click()
    print('Actual ordinary screen-sharing approval button clicked; exact sequence gate stage='+str(sequence.stage),flush=True)
    time.sleep(.5)
def primary_button(stage,region,heading,clicker=None):
    wait(stage)
    x0,y0,w,h=region
    f=screen('primary-'+norm(stage))
    heading_visible=any(norm(stage) in norm(crop_ocr(f,heading,psm)) for psm in ('6','11','7'))
    if not heading_visible:
        heading_visible=any('heading' in h.get('role','').lower() for h in a11y_find(stage))
    if not heading_visible:raise RuntimeError('Actual modal heading not verified: '+stage)
    raw=cmd('convert',str(f),'-crop',f'{w}x{h}+{x0}+{y0}','+repage','-depth','8','rgb:-',stdout=subprocess.PIPE,stderr=subprocess.DEVNULL).stdout
    if len(raw)!=w*h*3:raise RuntimeError('Unexpected primary-button crop geometry')
    eligible=bytearray(w*h)
    for i in range(w*h):
        r,g,b=raw[i*3:i*3+3]
        if r<75 and g<105 and b<160 and b>r+8:eligible[i]=1
    candidates=[]
    for i in range(w*h):
        if not eligible[i]:continue
        eligible[i]=0;queue=[i];area=0
        left=right=i%w;top=bottom=i//w
        while queue:
            j=queue.pop();x=j%w;y=j//w;area+=1
            left=min(left,x);right=max(right,x);top=min(top,y);bottom=max(bottom,y)
            for nx,ny in ((x-1,y),(x+1,y),(x,y-1),(x,y+1)):
                if 0<=nx<w and 0<=ny<h:
                    k=ny*w+nx
                    if eligible[k]:eligible[k]=0;queue.append(k)
        bw=right-left+1;bh=bottom-top+1
        if 62<=bw<=210 and 24<=bh<=60 and area>=0.58*bw*bh:
            candidates.append((area,x0+(left+right)//2,y0+(top+bottom)//2,bw,bh))
    if len(candidates)!=1:raise RuntimeError('Expected exactly one visible primary consent button for '+stage)
    _,x,y,bw,bh=candidates[0]
    print('Actual consent/stage primary control verified: '+stage+' bounds='+str((x,y,bw,bh)),flush=True)
    (clicker or click)(x,y)
def clickphrase(phrase,timeout=30):
    end=time.monotonic()+timeout; needle=norm(phrase)
    import csv,io
    def hits_from(rows,x0,y0,scale):
        lines={}
        for w in csv.DictReader(io.StringIO(rows),delimiter='\t'):
            if w.get('level')=='5' and w.get('text','').strip():lines.setdefault((w['block_num'],w['par_num'],w['line_num']),[]).append(w)
        hits=[]
        for line in lines.values():
            for i in range(len(line)):
                for j in range(i+1,min(len(line)+1,i+15)):
                    ws=line[i:j];value=norm(' '.join(w['text'] for w in ws))
                    if value==needle:
                        a=min(int(w['left']) for w in ws);b=max(int(w['left'])+int(w['width']) for w in ws)
                        c=min(int(w['top']) for w in ws);d=max(int(w['top'])+int(w['height']) for w in ws)
                        hits.append((x0+(a+b)//(2*scale),y0+(c+d)//(2*scale)))
                    if not needle.startswith(value):break
        return hits
    while time.monotonic()<end:
        access=[h for h in a11y_find(phrase) if any(x in h.get('role','').lower() for x in ('button','entry','text','check','radio','combo'))]
        if access:
            hit=max(access,key=lambda h:h['y']);click(hit['x'],hit['y']);return
        f=screen('current');hits=[]
        for box in regions.get(phrase,[]):
            for psm in ('6','11','7'):
                hits.extend(hits_from(crop_ocr(f,box,psm,True),box[0],box[1],4))
        if not hits:
            p=proof/'ocr.png'
            cmd('convert',str(f),'-resize','200%','-colorspace','gray','-contrast-stretch','1%x1%',str(p),stderr=subprocess.DEVNULL)
            rows=cmd('tesseract',str(p),'stdout','-l','eng','--psm','11','tsv',stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True).stdout
            hits=hits_from(rows,0,0,2)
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
def private_accessibility_ready():
    from gi.repository import Gio,GLib
    session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    try:session.call_sync('org.a11y.Bus','/org/a11y/bus','org.freedesktop.DBus.Properties','Set',GLib.Variant('(ssv)',('org.a11y.Status','IsEnabled',GLib.Variant('b',True))),None,Gio.DBusCallFlags.NONE,4000,None)
    except GLib.Error:pass
    address=session.call_sync('org.a11y.Bus','/org/a11y/bus','org.a11y.Bus','GetAddress',None,None,Gio.DBusCallFlags.NONE,4000,None).unpack()[0]
    conn=Gio.DBusConnection.new_for_address_sync(address,Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT|Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,None,None)
    for _ in range(10):
        try:
            conn.call_sync('org.a11y.atspi.Registry','/org/a11y/atspi/accessible/root','org.a11y.atspi.Accessible','GetChildren',None,None,Gio.DBusCallFlags.NONE,1500,None)
            break
        except GLib.Error:time.sleep(.4)
    else:raise RuntimeError('Actual private-mode accessibility registry unavailable')
    print('Actual isolated private-mode AT-SPI bus and Registry reachable',flush=True)
def exact_synthetic_error(captured=None):
    try:
        raw=captured if captured is not None else fresh_clipboard_from('Copy')
        raw=raw.replace(key,'[redacted]') if key else raw
        raw=re.sub(r'(?i)bearer\s+\S+|https?://\S+|ws://\S+|(?:[A-Za-z0-9_=-]{32,})','[redacted]',raw)
        raw=re.sub(r'/(?:[^\s]+/)+[^\s]*','[synthetic path]',raw)
        results=[]
        for match in re.finditer(r'(c_[A-Za-z0-9]+)\s+ok=(true|false)\s*([^\n]*?)(?=c_[A-Za-z0-9]+\s+ok=|say:|log:|\n|$)',raw,re.I):
            detail=match[3].strip()[:180]
            results.append({'id':match[1],'ok':match[2].lower()=='true','detail':detail})
        print('Actual core command result receipts='+repr(results[-30:]),flush=True)
        known=['stale_target','no_target_app','bad_command','timeout','timed out','denied','refused','Private mode needs the AT-SPI bus','not painted','first capture sent no frame','unable','failed','no graphical session','bad command','invalid command','unknown verb','outside target','unavailable','cannot','error:']
        for line in raw.splitlines()[-35:]:
            if any(k.lower() in line.lower() for k in known):print('Synthetic core error: '+line[:500],flush=True)
    except Exception:print('Synthetic exact task error output unavailable',flush=True)
def restarted_sequence(first_tracker,first_terminal,first_evidence,first_run,first_companions,target,ed,before):
    from verify_ghost_overlay import windows as ghost_windows,pointer as physical_pointer,shape_rectangles
    assert first_terminal=='stopped' and gone(first_companions) and not owned_companions(owned_window_pid()),'Stopped task companion still alive'
    assert not gateway_errors and json.loads(control_state.read_text())==before and not ghost_windows(),'First terminal mutated target or left visible cursor'
    print('SEQUENCE_STOP_VERIFIED '+json.dumps({'first_run':first_run,'provider_calls':len(calls),'prior_companion_gone':True,'target_unchanged':True,'ghost_hidden':True,'gate':sequence.proof()},separators=(',',':')),flush=True)
    verify_remembered_unchanged();sequence.next()
    print('Actual remembered matching local consent file unchanged after first Stop; no fixture deletion/reset; second must ask fresh',flush=True)
    time.sleep(.75)
    assert len(calls)==1 and not gateway_errors and not sequence.proof()['refused'],'Provider access after Stop before fresh Start'
    wait_home();wait(alias)
    exact_task_action('Task settings');wait('Interaction mode')
    exact_task_action('Background',(800,90,430,700));exact_task_input('Application name',target)
    if not phrase_visible('300 seconds',screen('sequence-timeout-current')):
        clickphrase('60 seconds');xdo('key','Home','Down','Down','Down','Return');wait('300 seconds')
    exact_task_action('Task settings')
    exact_task_input('Your task','SEQUENCE SECOND FIXTURE. Click Add one exactly once. Then type SYNTHETIC OK in QA entry. Leave all other controls unchanged. Then stop.')
    assert json.loads(control_state.read_text())==before and not gateway_errors and len(calls)==1
    xdo('key','--clearmodifiers','ctrl+Return');wait('Start task');wait(target);verify_modal_timeout();verify_service_start_disclosure(alias,endpoint,target,300,'Background')
    exact_start_action()
    wait('OpenCode service remote consent');wait('Runtime: OpenCode 2.6.7');wait('app-managed private compatible OpenCode runtime')
    wait('Provider: migration-fixture');wait('OpenCode model: claude-fable-5-1@default');wait('Resolved model: '+wire);wait('Declared recipient: '+endpoint)
    assert len(calls)==1 and not gateway_errors and not sequence.proof()['refused'],'Provider access before second remote consent'
    primary_button('OpenCode service remote consent',(620,530,235,180),(390,145,450,115))
    wait('Screen sharing consent',80);wait('names no hosted service');verify_remembered_unchanged();second_tracker=begin_owned_task()
    second_companions=owned_companions(owned_window_pid());assert len(second_companions)==1 and first_companions.isdisjoint(second_companions) and gone(first_companions)
    assert first_tracker.seen['brain'].isdisjoint(second_tracker.seen['brain']) and first_tracker.seen['client'].isdisjoint(second_tracker.seen['client'])
    assert len(calls)==1 and not gateway_errors and not sequence.proof()['refused'] and not ghost_windows(),'Provider or cursor became active before second original consent'
    print('SEQUENCE_RESTART_PRE_CONSENT '+json.dumps({'old_companion_gone':True,'new_companion_distinct':True,'new_core_identities_distinct':True,'provider_calls_still':len(calls),'ghost_hidden':True},separators=(',',':')),flush=True)
    primary_button('Screen sharing consent',(620,380,235,300),(390,205,450,190),sequence_consent_click)
    xdo('windowraise',ed);xdo('windowfocus',ed);assert int(xdo('getwindowfocus').strip())==int(ed)
    baseline=physical_pointer();focus=int(xdo('getwindowfocus').strip());sequence.arm_focus()
    samples=0
    def check_mouse():
        nonlocal samples
        assert physical_pointer()==baseline and int(xdo('getwindowfocus').strip())==focus,'Physical pointer/focus changed during scoped restarted core'
        for cursor in ghost_windows():
            shape=shape_rectangles(cursor,2)
            if shape is None and cursor not in ghost_windows():continue
            assert shape==(0,[]),'Visible virtual cursor not input transparent'
        samples+=1
    end=time.monotonic()+120
    while time.monotonic()<end:
        check_mouse()
        if second_tracker.poll()['quiet_after_both']:break
        time.sleep(.15)
    else:raise RuntimeError('Restarted original core not quietly terminal')
    def before_ui():
        check_mouse();assert not ghost_windows(),'Virtual cursor remained visible at owned quiet'
        sequence.close()
        print('Actual second task physical pointer/focus remained unchanged and visible ghost input transparent until terminal quiet: samples='+str(samples),flush=True)
    second_terminal,second_raw,second_evidence=terminal_after_owned(second_tracker,before_ui=before_ui)
    native=second_evidence.get('native_terminal') or {};second_run=native.get('current')
    assert second_terminal=='finished' and native.get('outcome')=='exited' and second_run==native.get('terminal_id') and second_run not in (None,'none',first_run),'Second current native terminal not distinct successful run'
    assert second_evidence['transcript_source']!='unavailable','Second current fresh transcript unavailable'
    assert gone(second_companions) and not owned_companions(owned_window_pid()) and gone(first_companions),'Old or new companion leaked after successful restart'
    final=json.loads(control_state.read_text());assert final=={'count':1,'text':'SYNTHETIC OK','reference':'UNCHANGED','flag':False,'entry_changes':1},'Second independent actual scoped controls oracle failed'
    calls2=calls[1:];assert [x['action'] for x in calls2 if x['action']!='wait']==['press','type','done'] and all(x['image'] and x['tools']==0 and x['sse_done_sent'] for x in calls2)
    accepted=re.findall(r'c_[A-Za-z0-9]+\s+ok=true',second_raw,re.I);assert len(accepted)>=3,'Actual second accepted scoped action receipts missing'
    time.sleep(.75)
    verify_remembered_unchanged()
    g=sequence.proof();assert not gateway_errors and not g['refused'] and len(g['accepted'])==len(calls) and g['closed'] is True and not ghost_windows(),'Unexpected post-terminal provider access or cursor'
    print('SEQUENCE_RESTART_PASS '+json.dumps({'first_run':first_run,'second_run':second_run,'terminal':second_terminal,'actual_provider_calls_first':1,'actual_provider_calls_second':len(calls2),'accepted_core_receipts':len(accepted),'first_target_unchanged':True,'second_exact_target':True,'old_and_new_companions_gone':True,'remembered_matching_consent_unchanged':True,'physical_pointer_focus_samples':samples,'gate':g,'non_llm':True},separators=(',',':')),flush=True)

app=None;editor=None;wid=None;real_ghost_probe=None
try:
    if private:private_accessibility_ready()
    with (proof/'app.log').open('wb') as log:
        app=subprocess.Popen([os.environ['FREEFALL_VERIFY_APP']],cwd=root,stdout=log,stderr=subprocess.STDOUT,env={**os.environ,'RUST_BACKTRACE':'1'})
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
    if direct:
        direct_ui=DirectUI(proof,owned_window_pid())
        direct_ui.direct_setup(wire,endpoint,key)
        for _ in range(40):
            paths=list((home/'config').rglob('provider-settings.json'))
            if len(paths)==1:break
            time.sleep(.25)
        else:raise RuntimeError('Actual native direct provider configuration save was not observed')
        persisted=json.loads(paths[0].read_text())
        assert persisted=={'provider':'openai-compatible','model':wire,'baseUrl':endpoint,'openCodeSync':False},'Actual native persisted direct provider/model/recipient mismatch'
        assert key not in paths[0].read_text() and paths[0].stat().st_mode&0o077==0
        print('Actual native persisted direct provider exact model/recipient and nonpersisted key verified',flush=True)
        direct_ui.click(*direct_ui.actual_hit('Assistant',(0,90,244,695),12));wait_home()
        print('Actual AppImage direct model selected from authenticated local provider report; no OpenCode route',flush=True)
    else:
        click(93,396)
        wait('OpenCode sync')
        wait('Enable synchronization')
        unchecked=checkbox_mean('sync-unchecked');a11y_before=checkbox_checked_state()
        if a11y_before is True or (a11y_before is None and unchecked<0.7):raise RuntimeError('Expected actual synchronization checkbox initially unchecked')
        click(390,156);wait('Connect OpenCode')
        primary_button('Connect OpenCode',(620,440,235,225),(390,235,450,130));wait('compatible runtime will be prepared' if legacy else 'OpenCode connected',70)
        checked=checkbox_mean('legacy-connected');a11y_after=checkbox_checked_state()
        if a11y_after is False or (a11y_after is None and not (checked<0.7 and unchecked-checked>0.15)):
            raise RuntimeError('Actual synchronization checkbox did not show checked state')
        print('Actual synchronization checkbox toggled unchecked -> checked',flush=True)
        time.sleep(15)
        click(90,157);click(584,414);wait('Synthetic migration vision')
        screen('first-model');click(700,160);wait('configured',90);wait(alias);screen('managed-selected')
        print('Actual AppImage exact OpenCode reported alias selected; route='+route+'; installed='+expected_cli,flush=True)
    if qa:
        from verify_qa_batch import run_batch
        run_batch({'root':root,'wid':wid,'click':click,'wait':wait,'clickphrase':clickphrase,'primary_button':primary_button,'screen':screen,'xdo':xdo,'geometry':geometry,'cmd':cmd,'stop':stop,'a11y_find':a11y_find,'phrase_visible':phrase_visible,'regions':regions,'wait_home':wait_home,'task_terminal':task_terminal,'await_terminal':await_terminal,'begin_owned_task':begin_owned_task,'exact_task_input':exact_task_input,'exact_task_action':exact_task_action,'exact_start_action':exact_start_action,'verify_direct_start_disclosure':verify_direct_start_disclosure,'verify_service_start_disclosure':verify_service_start_disclosure,'terminal_after_owned':terminal_after_owned,'verify_new_task_after_terminal':verify_new_task_after_terminal,'verify_modal_timeout':verify_modal_timeout,'access_connection':access_connection,'inspect_target':inspect_target,'alias':alias,'wire':wire,'route':route,'direct':direct,'legacy':legacy,'recipient':endpoint,'app_pid':app.pid})
        raise SystemExit(0)
    if private:
        editor_file=root/'editor-value.txt';editor_file.write_text('')
        if folder:
            editor=subprocess.Popen([sys.executable,str(pathlib.Path(__file__).with_name('verify-filemanager.py')),str(folder_path),str(folder_ready)],cwd=root,stdout=None,stderr=None)
            for _ in range(80):
                if editor.poll() is not None:raise RuntimeError('Confined GTK directory browser fixture failed to launch')
                if folder_ready.is_file():break
                time.sleep(.25)
            else:raise RuntimeError('Confined GTK directory browser fixture not ready')
            info=json.loads(folder_ready.read_text());assert info['initial_empty'] is True and list(folder_path.iterdir())==[]
            ed=info['wid'];target_pid=info['pid'];fixture_class='FreefallFixtureFileManager';height,width=600,850
        elif controls:
            editor=subprocess.Popen([sys.executable,str(pathlib.Path(__file__).with_name('verify-background-controls.py')),str(control_state)],cwd=root,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,env={**os.environ,'NO_AT_BRIDGE':'0','GTK_A11Y':'atspi'})
            ed=window('^FreefallFixtureControls$');fixture_class='FreefallFixtureControls';height,width=430,650;target_pid=editor.pid
        else:
            editor=subprocess.Popen([sys.executable,str(pathlib.Path(__file__).with_name('verify-editor.py')),str(editor_file)],cwd=root,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,env={**os.environ,'NO_AT_BRIDGE':'0','GTK_A11Y':'atspi'})
            ed=window('^FreefallFixtureEditor$');fixture_class='FreefallFixtureEditor';height,width=300,650;target_pid=editor.pid
        xdo('windowmove',ed,200,120);xdo('windowsize',ed,width,height)
        props=cmd('xprop','-id',ed,'_NET_WM_PID','WM_CLASS',stdout=subprocess.PIPE,text=True).stdout
        assert re.search(r'_NET_WM_PID\(CARDINAL\) = '+str(target_pid)+r'\s*$',props,re.M), 'Synthetic target PID mismatch'
        assert fixture_class in props and geometry(ed)==(200,120,width,height),'Synthetic target class or geometry mismatch'
        target='pid:'+str(target_pid)
        connection=access_connection()
        for _ in range(30):
            roots,hits=inspect_target(connection,target_pid)
            if roots and any(x['name'] in ({'New Folder'} if folder else {'Add one'} if controls else {'QA editor'}) and x['showing'] and x['enabled'] for x in hits):break
            time.sleep(.25)
        names={x['name'] for x in hits if x['showing'] and x['enabled'] and len(x['rect'])==4 and x['rect'][2]>0 and x['rect'][3]>0}
        assert roots and ('New Folder' in names if folder else names>=({'Add one','QA entry'} if controls else {'QA editor'})),'Actual synthetic target AT-SPI tree not registered'
        print('Independent managed target AT-SPI roots='+str(roots)+' known widget bounds='+json.dumps(hits,separators=(',',':')),flush=True)
        if ghost_mode:
            boxes={name:[x['rect'] for x in hits if x['name']==name and x['role'] in roles and x['showing'] and x['enabled']] for name,roles in (('Add one',{'push button','button'}),('QA entry',{'text','entry','editbar'}))}
            assert all(len(v)==1 for v in boxes.values())
            ghost=GhostProof(root,editor.pid,ed,control_state,boxes['Add one'][0],boxes['QA entry'][0])
        if real and controls:
            boxes=[x['rect'] for x in hits if x['name']=='Add one' and x['role'] in ('push button','button') and x['showing'] and x['enabled']]
            if len(boxes)==1:
                from verify_real_ghost import RealGhostEvidence
                real_ghost_probe=RealGhostEvidence(proof,control_state,'Add one',boxes[0])
        regions[target]=[(390,270,440,120),(800,90,430,700)]
        print('Actual private target fixture PID/class/geometry independently verified',flush=True)
        xdo('windowraise',wid)
        click(1150,64);wait('Interaction mode')
        if direct:wait(wire)
        clickphrase('Background');wait('App or process name')
        exact_task_input('Application name',target)
        clickphrase('60 seconds');xdo('key','Home','Down','Down','Down','Return');wait('300 seconds')
        screen('background-settings')
        click(1150,64)
        click(670,373)
        if folder:
            xdo('type','--clearmodifiers','Create one new folder named QA-FOLDER in the currently open empty file manager folder. Do not open a terminal, execute commands, navigate elsewhere, or change anything else. Stop after the folder exists.')
            assert list(folder_path.iterdir())==[];print('Independent actual confined file-manager initial directory empty',flush=True)
        elif controls:
            task='Click Add one exactly once. Then type SYNTHETIC OK in QA entry. Leave all other controls unchanged. Then stop.' if mock_action else ('Using the numbered accessibility table, perform the Add one button using press #N, where N is its actual current element id. Press it exactly once, then stop. Do not use coordinate clicks.' if phase in ('real-click-guided','direct-click-guided') else 'Click the Add one button exactly once. Then stop.')
            if sequence_mode or fresh_refuse:task='SEQUENCE FIRST FIXTURE. '+task
            xdo('type','--clearmodifiers',task)
            before=json.loads(control_state.read_text());assert before=={'count':0,'text':'','reference':'UNCHANGED','flag':False,'entry_changes':0}
            print('Independent synthetic controls initial state verified',flush=True)
        else:
            xdo('type','--clearmodifiers','Use the current numbered accessibility element for QA editor. Type exactly FREEFALL TEST OK with the direct type #N command, replacing N with that actual field id. Do not focus first, use raw keyboard typing, or click coordinates. Then stop.' if phase=='real-type-guided' else 'Type exactly FREEFALL TEST OK into the open editor. Do not send it anywhere. Then stop.')
            assert editor_file.read_text()=='','Synthetic editor must be empty before actual task'
    else:
        click(670,373);xdo('type','--clearmodifiers','Describe the synthetic test screen without clicking or typing.')
    task_started=time.monotonic()
    if private:
        xdo('key','--clearmodifiers','ctrl+Return');wait('Start task');print('Actual composer Ctrl+Enter opened Start confirmation',flush=True)
    else:click(1036,414);wait('Start task')
    screen('start-consent')
    if private:
        wait(target)
        if direct:verify_direct_start_disclosure('OpenAI compatible',endpoint,target,300)
        if sequence_mode or fresh_refuse:verify_service_start_disclosure(alias,endpoint,target,300,'Background')
        try:verify_modal_timeout()
        except RuntimeError:
            # Never approve an unverified timeout. Cancel and change the visible
            # native select by the alternative bounded keyboard path.
            clickphrase('Cancel');wait_home();click(1150,64);wait('Interaction mode')
            clickphrase('60 seconds');xdo('key','End','Up','Return');wait('300 seconds')
            click(1150,64);click(1036,414);wait('Start task');wait(target);verify_modal_timeout()
    if direct:exact_start_action()
    else:primary_button('Start task',(620,380,235,320),(390,160,450,180))
    if not direct:
        wait('OpenCode service remote consent');wait('Runtime: OpenCode 2.6.7');screen('remote-consent')
        if sequence_mode or fresh_refuse:
            wait('app-managed private compatible OpenCode runtime');wait('Provider: migration-fixture');wait('OpenCode model: claude-fable-5-1@default');wait('Resolved model: '+wire);wait('Declared recipient: '+endpoint)
            assert not calls and not gateway_errors
        primary_button('OpenCode service remote consent',(620,530,235,180),(390,145,450,115))
    wait('Screen sharing consent',80);screen('core-consent');consent_at=time.monotonic();tracker=begin_owned_task() if private else None
    if sequence_mode or fresh_refuse:
        wait('names no hosted service');verify_remembered_unchanged()
        first_companions=owned_companions(owned_window_pid())
        assert len(first_companions)==1 and not calls and not gateway_errors,'First owned companion/pre-consent invariant failed'
        from verify_ghost_overlay import windows as ghost_windows
        assert not ghost_windows(),'Ghost visible before first fresh consent'
        print('Actual first original core and one exact owned service companion attested, no provider request or visible cursor before consent',flush=True)
    if fresh_refuse:
        exact_task_action('Cancel',(380,205,480,475));sequence.close()
        refused_terminal,refused_raw,refused_evidence=terminal_after_owned(tracker)
        native=refused_evidence.get('native_terminal') or {}
        assert refused_terminal=='error' and native.get('outcome')=='error' and native.get('current')==native.get('terminal_id') not in (None,'none')
        assert refused_evidence['transcript_source']!='unavailable' and 'no screen sent: you did not accept' in refused_raw.lower(),'Fresh refusal terminal evidence absent'
        assert not re.findall(r'c_[A-Za-z0-9]+\s+ok=true',refused_raw,re.I),'Refused screen sharing produced accepted core command'
        assert not calls and not gateway_errors and not sequence.proof()['refused'] and not sequence.proof()['accepted'],'Provider request reached fixture before explicit fresh acceptance'
        assert gone(first_companions) and not owned_companions(owned_window_pid()) and not ghost_windows() and json.loads(control_state.read_text())==before
        verify_remembered_unchanged()
        print('FRESH_REMEMBERED_REFUSAL_PASS '+json.dumps({'actual_original_refusal':True,'provider_posts':0,'accepted_core_commands':0,'target_unchanged':True,'old_companion_gone':True,'ghost_hidden':True,'remembered_matching_consent_unchanged':True,'terminal':refused_terminal},separators=(',',':')),flush=True)
        raise SystemExit(0)
    primary_button('Screen sharing consent',(620,380,235,300),(390,205,450,190),sequence_consent_click if sequence_mode else None)
    if private:
        xdo('windowraise',ed);xdo('windowfocus',ed)
        if sequence_mode:
            assert int(xdo('getwindowfocus').strip())==int(ed),'First target focus unavailable'
            sequence.arm_focus()
        if ghost_mode:ghost.arm()
        if real_ghost_probe:real_ghost_probe.arm()
        def actual_oracle():
            if folder:
                paths=list(folder_path.iterdir());return len(paths)==1 and paths[0].name=='QA-FOLDER' and paths[0].is_dir() and not paths[0].is_symlink() and list(paths[0].iterdir())==[]
            if not controls:return editor_file.read_text()=='FREEFALL TEST OK'
            state=json.loads(control_state.read_text())
            if mock_transport:return state==before
            return state['count']==(2 if ghost_mode else 1) and state['reference']=='UNCHANGED' and state['flag'] is False and (state['text']=='SYNTHETIC OK' and state['entry_changes']>=1 if mock_action else state['text']=='' and state['entry_changes']==0)
        if mock_cancel:
            assert first_request.wait(25),'No actual managed image request reached cancellation fixture'
            print('Actual synthetic recipient image request entered bounded no-output hold; requesting normal Stop control',flush=True)
            state=tracker.poll();assert state['live_brain'] and state['live_client'],'Actual task not live at Stop request'
            active_stop_run=verify_active_current_stop()
            state=tracker.poll();assert state['live_brain'] and state['live_client'],'Actual task not live after current active diagnostic proof'
            xdo('windowraise',wid);xdo('windowfocus',wid)
            assert int(xdo('getwindowfocus').strip())==int(wid),'Actual exact Freefall window not focused for Stop'
            owned_window_pid()
            if phase=='direct-mock-cancel' or sequence_mode:
                evidence=owned_control_query(['Stop','Stop active task'])
                print('Actual synthetic Stop candidates='+repr([{k:h[k] for k in ('label','role','rect','enabled','showing','interfaces')} for h in evidence]),flush=True)
                point=task_controls().action_target('Stop',(244,80,996,710),timeout=10)
                if sequence_mode:sequence.close()
                stop_request_ns=time.monotonic_ns()
                click(*point)
                print('Actual unique visible owned composer Stop Action clicked: '+str(point),flush=True)
            else:
                stop_request_ns=time.monotonic_ns()
                xdo('key','--clearmodifiers','Escape','Escape')
                print('Actual documented Esc x 2 stop shortcut sent to exact focused owned window during held request',flush=True)
        end=time.monotonic()+(35 if mock_cancel else 300)
        while time.monotonic()<end:
            if tracker.poll()['quiet_after_both']:break
            time.sleep(.5)
        if mock_cancel:
            assert cancel_peer_closed.wait(5) and calls[0]['closed_ns']>=stop_request_ns,'Held provider connection did not close after actual Stop request'
            cancel_release.set()
            print('Actual held model request peer closed after Stop, before fixture release; no output delivered',flush=True)
        terminal,terminal_transcript,terminal_evidence=terminal_after_owned(tracker,expected_cancel=mock_cancel,before_ui=ghost.finish if ghost_mode else None,expected_run=active_stop_run if mock_cancel else None)
        if mock_transport:
            assert actual_oracle(),'Synthetic transport stress unexpectedly mutated scoped target'
            assert terminal==('stopped' if mock_cancel else 'error'),'Unexpected actual terminal status for synthetic transport stress'
            assert not gateway_errors and calls and all(c['image'] and c['tools']==0 for c in calls)
            assert all(c['action']==('hold' if mock_cancel else 'invalid_dsl') for c in calls)
            if mock_cancel:
                assert len(calls)==1,'Cancellation allowed more than one actual provider request'
                assert terminal_evidence.get('stop_source')=='exact_native_current_stopped','No actual explicit matching native Stop outcome'
                footer=actual_visible_text(owned_window_pid(),['Stopped'],(0,770,1240,40),exact=True,max_height=50)
                hits=[h for h in owned_control_query(['Stopped']) if h['showing'] and len(h['rect'])==4 and h['rect'][1]>=770]
                regions['Stopped']=[(0,770,1240,40)]
                assert (footer['owned_access_roots']>0 and footer['matches']['Stopped']) or hits or phrase_visible('Stopped',screen('actual-stopped-footer')),'Actual localized stopped footer not visible'
                print('Actual explicit current native stopped receipt and visible Stopped footer independently verified',flush=True)
                verify_new_task_after_terminal();report,_=fresh_report_via_diagnostics();fresh=report_current_terminal(report)
                assert fresh=={'active':'no','current':'none','terminal_id':'none','outcome':'none'},'Old terminal outcome leaked into fresh task'
                print('Actual new empty task after Stop has no current or old-run terminal marker',flush=True)
            else:
                assert len(calls)<=8,'Original invalid DSL exceeded bounded retry guard'
                if phase=='direct-mock-invalid':
                    native_error=terminal_evidence.get('native_terminal') or {}
                    assert native_error.get('outcome')=='error' and native_error.get('current')==native_error.get('terminal_id') not in (None,'none'),'Actual refused invalid DSL lacks exact native current error outcome'
            assert terminal_evidence['transcript_source']!='unavailable','Actual fresh current transcript required for zero accepted command receipt proof'
            accepted=re.findall(r'c_[A-Za-z0-9]+\s+ok=true',terminal_transcript,re.I)
            assert not accepted,'Synthetic invalid/cancel attempt produced accepted core command receipt'
            print('NON_LLM_TRANSPORT PASS phase='+phase+' actual_image_requests='+str(len(calls))+' terminal='+terminal+' independent_state_unchanged=true accepted_commands=0',flush=True)
            if sequence_mode:
                restarted_sequence(tracker,terminal,terminal_evidence,active_stop_run,first_companions,target,ed,before)
            raise SystemExit(0)
        if folder:
            paths=list(folder_path.iterdir());print('Independent actual confined file-manager outcome: path_count='+str(len(paths))+'; exact_empty_folder='+str(actual_oracle()),flush=True)
        elif controls:
            final=json.loads(control_state.read_text())
            print('Independent synthetic controls outcome: count='+str(final['count'])+'; exact_text='+str(final['text']=='SYNTHETIC OK')+'; text_empty='+str(final['text']=='')+'; entry_changes='+str(final['entry_changes'])+'; unrelated_unchanged='+str(final['reference']=='UNCHANGED' and not final['flag']),flush=True)
        else:print('Independent editor outcome: exact='+str(editor_file.read_text()=='FREEFALL TEST OK')+'; empty='+str(editor_file.read_text()=='')+'; length='+str(len(editor_file.read_text())),flush=True)
        if terminal_evidence['transcript_source']=='unavailable':print('Actual terminal failure only: no fresh current transcript',flush=True)
        if terminal_transcript:exact_synthetic_error(terminal_transcript)
        if not actual_oracle() and real_ghost_probe:print('Actual supplemental model ghost evidence: '+json.dumps(real_ghost_probe.finish(False),separators=(',',':')),flush=True)
        assert actual_oracle(),'Actual independent synthetic control oracle failed'
        screen('actual-control-result');action_at=time.monotonic()
        assert is_success(terminal),'Task reached terminal but did not attest successful completion: '+terminal
        assert actual_oracle(),'Independent fixture changed before session completion'
        if real_ghost_probe:print('Actual supplemental model ghost evidence: '+json.dumps(real_ghost_probe.finish(True),separators=(',',':')),flush=True)
        if mock_action:
            assert [x['action'] for x in calls if x['action']!='wait']==['press','type','done'] and all(x['image'] and x['tools']==0 for x in calls)
            if direct_mock:
                assert not gateway_errors and all(x['sse_done_sent'] for x in calls),'Actual direct mock SSE did not finish cleanly'
                print('NON_LLM_DIRECT PASS: actual direct R5 exact local provider, original screen approval, scoped actual press/type/done SSE, exact independent oracle, terminal finished; no LLM inference counted',flush=True)
            else:print('PASS: deterministic mock Background actual scoped accessible click and type; no LLM inference counted',flush=True)
        else:print('PASS: actual offline model and unchanged core action exact independent oracle; phase='+phase+'; task_elapsed_ms='+str(round((time.monotonic()-task_started)*1000))+'; consent_to_action_ms='+str(round((action_at-consent_at)*1000)),flush=True)
    else:
        wait('Session finished',90);screen('session-finished')
        assert len(calls)==1 and calls[0]['image'] and calls[0]['tools']==0
        print('PASS: actual managed 2.3 -> 2.6.7 AppImage Preview complete: one accepted screenshot request, zero tools',flush=True)
except Exception:
    if ghost_mode and ghost is not None:ghost.report_failure()
    safe_diagnostic()
    if private and 'terminal_evidence' not in locals():exact_synthetic_error()
    raise
finally:
    if ghost is not None:ghost.close()
    if real_ghost_probe and not real_ghost_probe.stop.is_set():real_ghost_probe.finish(False)
    stop(editor);stop(app)
    cancel_release.set()
    if gateway:gateway.shutdown();gateway.server_close()

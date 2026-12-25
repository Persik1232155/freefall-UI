import os,sys,pathlib,subprocess,time,socket,http.server,json,threading,hashlib,secrets,pty,select,re,signal,urllib.request
from gi.repository import Gio,GLib
root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT']);home=pathlib.Path(os.environ['HOME'])
assert os.geteuid()!=0 and home==root/'home' and os.environ.get('DISPLAY')
assert {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
core=pathlib.Path(sys.argv[1]).resolve();assert hashlib.sha256(core.read_bytes()).hexdigest()=='7f882b6d494b1deb94100d986d611565279ed40193982435092ecd261c30af0c'
state=root/'control-state.json';fixture=None;brain=None;client=None;server=None;master=None
calls=[];auth=secrets.token_urlsafe(24);owner=secrets.token_urlsafe(32);model='synthetic-core-diagnostic'

def stop(p):
    if p and p.poll() is None:
        os.killpg(p.pid,signal.SIGTERM)
        try:p.wait(5)
        except subprocess.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);p.wait()
def cmd(*args):return subprocess.check_output(args,text=True,timeout=10)
def access_connection():
    session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    session.call_sync('org.a11y.Bus','/org/a11y/bus','org.freedesktop.DBus.Properties','Set',GLib.Variant('(ssv)',('org.a11y.Status','IsEnabled',GLib.Variant('b',True))),None,Gio.DBusCallFlags.NONE,4000,None)
    addr=session.call_sync('org.a11y.Bus','/org/a11y/bus','org.a11y.Bus','GetAddress',None,None,Gio.DBusCallFlags.NONE,4000,None).unpack()[0]
    return Gio.DBusConnection.new_for_address_sync(addr,Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT|Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,None,None)
def inspect_target(conn,pid):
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
            if name in ('Add one','QA entry','Unrelated reference','Unrelated flag'):
                ext=call(*ref,'org.a11y.atspi.Component','GetExtents',GLib.Variant('(u)',(0,)))
                if len(ext)==1 and isinstance(ext[0],(list,tuple)):ext=ext[0]
                hits.append({'name':name,'role':role,'rect':list(ext),'showing':bool(flags and flags[0]&(1<<25)),'enabled':bool(flags and flags[0]&(1<<8))})
            queue.extend(children(ref))
        except GLib.Error:pass
    return len(target),hits

def text_parts(message):
    content=message.get('content')
    if isinstance(content,str):return [content],['string']
    if isinstance(content,list):return [str(x.get('text','')) for x in content if isinstance(x,dict) and x.get('type')=='text'],[str(x.get('type','unknown')) for x in content if isinstance(x,dict)]
    return [],[type(content).__name__]
def decide(messages):
    meta=[];last=''
    for m in messages:
        texts,types=text_parts(m);text='\n'.join(texts)
        rows=re.findall(r'(?m)^\s*#(\d+)\s+(\w+)\s+"([^"\n]+)"[^\n]*?\s+@(-?\d+),(-?\d+)\s*$',text)
        exact=[{'id':int(i),'role':r,'name':n,'center':[int(x),int(y)]} for i,r,n,x,y in rows if n in ('Add one','QA entry','Unrelated reference','Unrelated flag')]
        meta.append({'role':m.get('role'),'parts':types,'text_chars':len(text),'element_header':'Elements (accessibility' in text,'row_count':len(rows),'known_fixture_rows':exact})
        if m.get('role')=='user':last=text
    print('Actual direct-core provider request schema (no text/image bytes): '+json.dumps(meta,separators=(',',':')),flush=True)
    observed=json.loads(state.read_text())
    assert observed['reference']=='UNCHANGED' and observed['flag'] is False and observed['count']<=1
    if observed['count']==0:role,name,verb='button','Add one','press'
    elif observed['text']!='SYNTHETIC OK':role,name,verb='field','QA entry','type'
    else:return 'done "Deterministic direct core verified"\n','done'
    pattern=r'(?m)^\s*#(\d+) '+role+r' "'+re.escape(name)+r'"(?:\s*=\s*"[^"\n]*")? @\d+,\d+\s*$'
    hits=re.findall(pattern,last)
    if len(hits)!=1:
        if len(calls)>=5:raise ValueError('Direct core did not supply actual unique target element')
        return 'wait 700\n','wait'
    out=verb+' #'+hits[0]+(' "SYNTHETIC OK"' if verb=='type' else '')+'\n'
    print('Deterministic direct-core proposal matched actual element '+name+' #'+hits[0]+': '+verb,flush=True)
    return out,verb
class Gateway(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a):pass
    def do_GET(self):
        if self.path!='/v1/models':return self.send_error(404)
        self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(json.dumps({'data':[{'id':model}]}).encode())
    def do_POST(self):
        try:
            n=int(self.headers.get('Content-Length','0'));assert 0<n<=16*1024*1024
            req=json.loads(self.rfile.read(n));messages=req['messages'];is_image=any('data:image/' in json.dumps(m) for m in messages)
            assert self.path=='/v1/chat/completions' and self.headers.get('Authorization')=='Bearer '+auth and req['model']==model and is_image and not req.get('tools')
            outcome,verb=decide(messages);calls.append(verb)
            self.send_response(200);self.send_header('Content-Type','text/event-stream');self.end_headers()
            for delta,reason in [({'role':'assistant','content':outcome},None),({},'stop')]:
                data={'id':'synthetic-core','object':'chat.completion.chunk','created':0,'model':model,'choices':[{'index':0,'delta':delta,'finish_reason':reason}]}
                self.wfile.write(('data: '+json.dumps(data)+'\n\n').encode());self.wfile.flush()
            self.wfile.write(b'data: [DONE]\n\n');self.wfile.flush()
        except Exception as e:
            print('Synthetic direct-core fixture rejected: '+type(e).__name__,flush=True);self.send_error(400,'Synthetic fixture rejected')
try:
    conn=access_connection()
    fixture=subprocess.Popen([sys.executable,str(pathlib.Path(__file__).with_name('verify-background-controls.py')),str(state)],env={**os.environ,'NO_AT_BRIDGE':'0','GTK_A11Y':'atspi'},cwd=root,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
    for _ in range(50):
        if state.is_file():break
        time.sleep(.2)
    assert state.is_file() and fixture.poll() is None
    wid=cmd('xdotool','search','--onlyvisible','--pid',str(fixture.pid)).split()[-1]
    cmd('xdotool','windowmove',wid,'200','120');cmd('xdotool','windowsize',wid,'650','430');cmd('xdotool','windowraise',wid);cmd('xdotool','windowfocus',wid)
    props=cmd('xprop','-id',wid,'_NET_WM_PID','WM_CLASS');assert re.search(r'_NET_WM_PID\(CARDINAL\) = '+str(fixture.pid)+r'\s*$',props,re.M) and 'FreefallFixtureControls' in props
    for _ in range(30):
        n,hits=inspect_target(conn,fixture.pid)
        if n and any(x['name']=='Add one' and x['showing'] and x['enabled'] for x in hits) and any(x['name']=='QA entry' and x['showing'] and x['enabled'] for x in hits):break
        time.sleep(.25)
    print('Independent AT-SPI target PID roots='+str(n)+' known controls='+json.dumps(hits,separators=(',',':')),flush=True)
    assert n and {x['name'] for x in hits if x['showing'] and x['enabled'] and len(x['rect'])==4 and x['rect'][2]>0 and x['rect'][3]>0}>={'Add one','QA entry'},'Actual GTK target accessibility registration/geometry missing'
    server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Gateway);threading.Thread(target=server.serve_forever,daemon=True).start()
    s=socket.socket();s.bind(('127.0.0.1',0));port=s.getsockname()[1];s.close();brain_url=f'ws://127.0.0.1:{port}/v1/session'
    env={**os.environ,'FREEFALL_PROVIDER':'openai-compatible:'+model,'FREEFALL_OPENAI_COMPATIBLE_BASE_URL':f'http://127.0.0.1:{server.server_address[1]}/v1','FREEFALL_OWNER_TOKEN':owner,'FREEFALL_MAX_SECONDS':'60','APPIMAGE_EXTRACT_AND_RUN':'1'}
    config=root/'diagnostic.toml';config.write_text('log_sessions = false\napp_notes = false\nconfirmations = true\ndrive_allowed = false\nmax_tokens = 512\n');config.chmod(0o600)
    with (root/'brain.log').open('wb') as log:
        brain=subprocess.Popen([str(core),'brain','--port',str(port),'--only-named-hosted','--config',str(config)],env={**env,'OPENAI_COMPATIBLE_API_KEY':auth,'FREEFALL_EXIT_WITH_APP':'1'},stdin=subprocess.PIPE,stdout=log,stderr=subprocess.STDOUT,start_new_session=True,cwd=root)
    for _ in range(90):
        if brain.poll() is not None:raise RuntimeError('Actual unchanged brain exited')
        try:
            with socket.create_connection(('127.0.0.1',port),timeout=.2):break
        except OSError:time.sleep(.4)
    else:raise RuntimeError('Actual unchanged brain not ready')
    master,slave=pty.openpty();client=subprocess.Popen([str(core),'client','--brain',brain_url,'--mode','background','--max-width','1280','--text','Click Add one once, type SYNTHETIC OK into QA entry, leave unrelated controls unchanged, then stop.','--private','pid:'+str(fixture.pid),'--seconds','60'],env={**env,'FREEFALL_OWNER_BRAIN':brain_url},stdin=slave,stdout=slave,stderr=slave,start_new_session=True,cwd=root);os.close(slave)
    buf=b'';consented=False;end=time.monotonic()+110
    while time.monotonic()<end:
        if select.select([master],[],[],.5)[0]:
            try:data=os.read(master,65536)
            except OSError:break
            if not data:break
            buf=(buf+data)[-65536:]
            if not consented and b'Press Enter to accept, or type n and Enter to stop: ' in buf:
                checks={'owner_verified':b'brain verified: it is the brain this launch started' in buf,'original_prompt':b'Freefall sends your screen' in buf,'no_requests_before_acceptance':not calls}
                print('Original core pre-consent checks='+repr(checks)+'; target PID independently bound by actual explicit argv',flush=True)
                assert all(checks.values())
                os.write(master,b'\n');consented=True;print('Actual unchanged core explicit synthetic terminal consent accepted',flush=True)
        if client.poll() is not None:break
    if client.poll() is None:stop(client)
    transcript=buf.decode('utf-8','replace').replace(auth,'[redacted]').replace(owner,'[redacted]')
    for line in transcript.splitlines():
        if re.search(r'(?i)\bc_[A-Za-z0-9]+\s+ok=|^error:|^log:|^capture:|first capture sent no frame',line):print('Direct actual core result: '+re.sub(r'https?://\S+|ws://\S+|/(?:[^\s]+/)+[^\s]*','[synthetic endpoint/path]',line)[:400],flush=True)
    observed=json.loads(state.read_text());print('Independent actual direct-core control result: count='+str(observed['count'])+'; exact_text='+str(observed['text']=='SYNTHETIC OK')+'; entry_changes='+str(observed['entry_changes'])+'; unrelated_unchanged='+str(observed['reference']=='UNCHANGED' and not observed['flag'])+'; deterministic actions='+repr(calls),flush=True)
    assert b'only the windows of pid:'+str(fixture.pid).encode() in buf,'Original post-consent private scope disclosure absent'
    assert consented and client.returncode==0 and [x for x in calls if x!='wait']==['press','type','done'] and observed['count']==1 and observed['text']=='SYNTHETIC OK' and observed['entry_changes']>=1 and observed['reference']=='UNCHANGED' and not observed['flag'],'Actual original core scoped action failed'
    print('PASS: unchanged original verified core actual accessible click and type with explicit consent; deterministic provider only, zero LLM test credit',flush=True)
finally:
    if master is not None:os.close(master)
    stop(client);stop(brain);stop(fixture)
    if server:server.shutdown();server.server_close()

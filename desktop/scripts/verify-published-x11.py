import os,sys,pathlib,subprocess,time,socket,urllib.request,json,base64,secrets,threading,http.server,re,select,signal
from urllib.parse import quote
from verify_direct_ui import DirectUI
from verify_task_controls import TaskControls
from verify_native_accessibility import actual_controls,actual_visible_text,descendants
from verify_owned_task import OwnedTask
from verify_prompt_envelope import decode_user,fixture_rows
from gi.repository import Gio,GLib
root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT']);home=pathlib.Path(os.environ['HOME']);assert home==root/'home' and os.geteuid()!=0 and os.environ.get('DISPLAY')
assert {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
assert all(l.split()[0]=='lo' for l in pathlib.Path('/proc/net/route').read_text().splitlines()[1:] if l.strip())
proof=root/'proof';proof.mkdir(exist_ok=True);(home/'Downloads').mkdir(exist_ok=True,mode=0o700)
(home/'config/user-dirs.dirs').write_text('XDG_DOWNLOAD_DIR="$HOME/Downloads"\n')
session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
session.call_sync('org.a11y.Bus','/org/a11y/bus','org.freedesktop.DBus.Properties','Set',GLib.Variant('(ssv)',('org.a11y.Status','IsEnabled',GLib.Variant('b',True))),None,Gio.DBusCallFlags.NONE,4000,None)
app_path=os.environ['FREEFALL_VERIFY_APP'];phase=os.environ.get('FREEFALL_VERIFY_PHASE','full');wire='synthetic-migrated-vision';alias='migration-fixture/claude-fable-5-1@default';key='synthetic-fixture-key';endpoint='http://127.0.0.1:18085/v1'
calls=[];errors=[];held=threading.Event();peer_closed=threading.Event();state_mode='deny';state_files=[root/'a.json',root/'b.json'];initial={'count':0}
class Gateway(http.server.BaseHTTPRequestHandler):
 def log_message(self,*a):pass
 def do_GET(self):
  if self.path!='/v1/models' or self.headers.get('Authorization')!='Bearer '+key:return self.send_error(404)
  self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(json.dumps({'data':[{'id':wire}]}).encode())
 def do_POST(self):
  try:
   assert state_mode!='deny','provider_before_consent';n=int(self.headers.get('Content-Length','0'));assert 0<n<16*1024*1024
   body=json.loads(self.rfile.read(n));assert self.path=='/v1/chat/completions' and self.headers.get('Authorization')=='Bearer '+key and body['model']==wire and body.get('stream') is True and not body.get('tools')
   decoded=decode_user(body['messages'][-1],require_managed=False);assert decoded['images']>=1
   if state_mode=='hold':
    calls.append({'stage':'hold','images':decoded['images']});held.set();end=time.monotonic()+35
    while time.monotonic()<end:
     try:r,_,_=select.select([self.connection],[],[],.05);closed=bool(r and self.connection.recv(1,socket.MSG_PEEK|socket.MSG_DONTWAIT)==b'')
     except (ConnectionResetError,BrokenPipeError,OSError):closed=True
     if closed:peer_closed.set();return
    raise RuntimeError('held_peer_not_closed')
   assert state_mode=='action';rows=fixture_rows(decoded['text']);counts=[json.loads(p.read_text())['count'] for p in state_files];assert all(c in (0,1) for c in counts)
   if counts==[1,1]:out='done "Two synthetic fixtures verified"\n';verb='done'
   else:
    name='Fixture A action' if counts[0]==0 else 'Fixture B action';hits=[r for r in rows if r['role']=='button' and r['name']==name];assert len(hits)==1,'missing_exact_fixture_id';out=f"press #{hits[0]['id']}\n";verb=name
   calls.append({'stage':verb,'images':decoded['images']});self.send_response(200);self.send_header('Content-Type','text/event-stream');self.end_headers()
   for delta,reason in [({'role':'assistant','content':out},None),({},'stop')]:self.wfile.write(('data: '+json.dumps({'id':'synthetic','object':'chat.completion.chunk','created':0,'model':wire,'choices':[{'index':0,'delta':delta,'finish_reason':reason}]})+'\n\n').encode());self.wfile.flush()
   self.wfile.write(b'data: [DONE]\n\n');self.wfile.flush()
  except Exception as e:
   errors.append(type(e).__name__+':'+str(e)[:80]);self.send_error(400,'Synthetic fixture rejected')
server=http.server.ThreadingHTTPServer(('127.0.0.1',18085),Gateway);threading.Thread(target=server.serve_forever,daemon=True).start()
app=None;wid=None;pid=None;ui=None;tc=None;fixtures=[];proof_data={};stage='setup'
def command(*args,**kw):return subprocess.run(args,check=True,timeout=35,**kw)
def xd(*args):return command('xdotool',*map(str,args),stdout=subprocess.PIPE,text=True).stdout.strip()
def wait_for(fn,timeout=30,message='bounded condition unavailable'):
 end=time.monotonic()+timeout
 while time.monotonic()<end:
  try:
   r=fn()
   if r:return r
  except (subprocess.CalledProcessError,IndexError,ValueError,GLib.Error):pass
  time.sleep(.25)
 raise RuntimeError(message)
def exact_text(labels,region=(0,0,1240,810),timeout=35):
 def seen():
  if app.poll() is not None:raise RuntimeError('app_exited')
  a=actual_visible_text(pid,labels,region);return a['owned_access_roots']>0 and all(a['matches'].values())
 wait_for(seen,timeout,'visible_text:'+','.join(labels));print('Actual owned visible text: '+','.join(labels),flush=True)
def click_label(label,region=(0,0,1240,810),timeout=15):
 pt=ui.actual_hit(label,region,timeout);ui.click(*pt);return pt
def modal(title,action):
 tc.text([title],timeout=45)
 if action=='Cancel':tc.action('Cancel',(380,100,480,650),timeout=15);return
 try:pt=tc.action_target(action,(380,100,480,650),timeout=5)
 except RuntimeError:pt=tc.primary_after_cancel(tc.action_rect('Cancel',(380,100,480,650)))
 ui.click(*pt);print('Actual modal action '+action+' on '+title,flush=True)
def cleanup(p):
 if p is None:return
 if p.poll() is None:
  try:os.killpg(p.pid,signal.SIGTERM)
  except ProcessLookupError:pass
  try:p.wait(7)
  except subprocess.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);p.wait(5)
def start_app():
 global app,wid,pid,ui,tc
 with (proof/'app.log').open('ab') as log:app=subprocess.Popen([app_path],cwd=root,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
 def find():
  cand=xd('search','--onlyvisible','--name','^(Freefall|Freefall Desktop)$').split()
  for w in cand[::-1]:
   props=command('xprop','-id',w,'_NET_WM_PID',stdout=subprocess.PIPE,text=True).stdout;m=re.search(r'= (\d+)',props)
   if m and int(m[1]) in descendants(app.pid):return w,int(m[1])
 wid,pid=wait_for(find,80,'published_launch_window_unavailable');xd('windowmap',wid);xd('windowraise',wid);xd('windowmove',wid,0,0);xd('windowsize',wid,1240,810);xd('windowfocus',wid);ui=DirectUI(proof,pid);tc=TaskControls(ui);time.sleep(2)
 exact_text(['Assistant','New task'],timeout=60);print('PUBLISHED_NATIVE_LAUNCH_PASS '+json.dumps({'window_pid':pid,'installed':phase.startswith('arch'),'actual_owned_window':True}),flush=True)
def diag(require_integrity=True):
 click_label('Diagnostics',(0,90,244,695));exact_text(['System check','Bundled Freefall engine','Local health','Engine integrity'])
 if require_integrity:click_label('Verify',(235,80,1005,700));exact_text(['matches its expected SHA-256'],timeout=40)
 click_label('Copy report',(235,0,1005,90));text=wait_for(lambda:ui.clipboard() if 'Freefall Desktop 0.5.8' in ui.clipboard() else None,10,'diagnostic_report_unavailable')
 if require_integrity:assert 'Integrity: verified' in text
 assert 'Core: available' in text and 'Display: x11' in text and 'Display available: yes' in text and key not in text
 fields={k:v for k,v in (line.split(': ',1) for line in text.splitlines() if ': ' in line) if k in ('Task active','Current task run','Current task terminal run','Current task terminal outcome','Integrity','Model configured')};print('PUBLISHED_DIAGNOSTICS_PASS '+json.dumps(fields),flush=True)
 click_label('Assistant',(0,90,244,695));return fields
def fresh():
 xd('key','--clearmodifiers','ctrl+n');exact_text(['Assistant'])
def start_task(prompt,model_expected=None):
 tc.input('Your task',prompt,timeout=15);xd('key','--clearmodifiers','ctrl+Return');tc.text(['Start task?','Whole-desktop background control','Entire screen'],timeout=40)
 if model_expected:tc.text([model_expected],timeout=15)
 tc.start_action();print('Actual composer accepted explicit visible Start',flush=True)
def owned():
 t=OwnedTask(pid);wait_for(lambda:(s:=t.poll())['observed_both'] and s['live_brain'] and s['live_client'],24,'owned_original_brain_client_not_attested');return t
def quiet(t,timeout=60):wait_for(lambda:t.poll()['quiet_after_both'],timeout,'owned_task_did_not_quiet')
def pointer_xy():return tuple((k,v) for line in xd('getmouselocation','--shell').splitlines() if '=' in line for k,v in [line.split('=',1)] if k in ('X','Y'))
def no_posts():assert not calls and not errors,'unexpected_provider_requests'
def setup_opencode():
 cli=home/'.local/bin/opencode';assert cli.is_file() and '2.6.7' in subprocess.check_output([str(cli),'--version'],text=True)
 cfg=home/'config/opencode/opencode.json';model={'modelID':wire,'package':'@opencode/ai/providers/openai-compatible','name':'Synthetic migration vision','type':'chat','capabilities':{'tools':True,'input':['text','image'],'output':['text'],'temperature':False},'limit':{'context':16384,'output':512}}
 conf={'model':alias,'automations':False,'snapshots':False,'plugins':[],'providers':{'migration-fixture':{'name':'Synthetic migration gateway','package':'@opencode/ai/providers/openai-compatible','env':['SYNTH_FIXTURE_KEY'],'settings':{'baseURL':endpoint},'models':{'claude-fable-5-1@default':model}}}}
 cfg.write_text(json.dumps(conf));cfg.chmod(0o600);project=home/'project';project.mkdir(exist_ok=True);pw=secrets.token_urlsafe(32);port=18096;auth='Basic '+base64.b64encode(('opencode:'+pw).encode()).decode();op=urllib.request.build_opener(urllib.request.ProxyHandler({}));q='?location[directory]='+quote(str(project),safe='')
 def req(method,path,body=None):
  x=urllib.request.Request('http://127.0.0.1:'+str(port)+path,data=None if body is None else json.dumps(body).encode(),headers={'Authorization':auth,'Content-Type':'application/json'},method=method)
  with op.open(x,timeout=4) as f:
   raw=f.read();return json.loads(raw) if raw else None
 p=subprocess.Popen([str(cli),'serve','--hostname','127.0.0.1','--port',str(port),'--log-level','none'],cwd=project,env={**os.environ,'OPENCODE_SERVER_PASSWORD':pw},stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
 try:
  for _ in range(100):
   try:
    if req('GET','/api/info')['version']=='2.6.7':break
   except Exception:time.sleep(.2)
  else:raise RuntimeError('official_synthetic_service_unavailable')
  for _ in range(50):
   try:req('GET','/api/integration/migration-fixture'+q);break
   except Exception:time.sleep(.2)
  else:raise RuntimeError('synthetic_integration_unavailable')
  req('POST','/api/integration/migration-fixture/connect/key'+q,{'key':key,'label':'Synthetic local test credential'});assert req('GET','/api/integration/migration-fixture'+q)['data']['connections'][0]['method']=='key'
 finally:cleanup(p)
 db=home/'data/opencode/opencode.db'
 if db.is_file():db.chmod(0o600)
def opencode_select():
 click_label('OpenCode sync',(0,90,244,695));exact_text(['Enable synchronization']);click_label('Enable synchronization',(235,80,1005,700));modal('Connect OpenCode','Connect OpenCode');exact_text(['OpenCode connected'],timeout=75)
 click_label('Assistant',(0,90,244,695))
 def model_button():
  a=ui.access(['Select model','OpenCode',alias]);hits=[h for h in a['hits'] if 'Action' in h.get('interfaces',[]) and h['enabled'] and h['showing'] and len(h['rect'])==4 and h['rect'][2]>0 and h['rect'][3]>0 and 235<=h['rect'][0]+h['rect'][2]//2<1240 and 0<=h['rect'][1]+h['rect'][3]//2<810]
  unique={tuple(h['rect']):h for h in hits};ordered=sorted(unique.values(),key=lambda h:h['rect'][1]+h['rect'][3]//2)
  if len(ordered)==1 or len(ordered)==2 and ordered[1]['rect'][1]>ordered[0]['rect'][1]+ordered[0]['rect'][3]:
   h=ordered[-1];print('Synthetic exact composer model control '+json.dumps({'label':h['label'],'role':h['role'],'rect':h['rect'],'matching_actions':len(ordered)}),flush=True);return (h['rect'][0]+h['rect'][2]//2,h['rect'][1]+h['rect'][3]//2)
  return None
 try:pt=wait_for(model_button,10,'owned_model_picker_button_unavailable')
 except RuntimeError:
  a=ui.access(['Select model','OpenCode',alias]);print('Synthetic model control evidence '+json.dumps(a),flush=True);raise
 ui.click(*pt);tc.input('Search models or providers','Synthetic migration vision',timeout=15);exact_text(['Synthetic migration vision',alias],timeout=45);xd('key','Return');exact_text([alias],timeout=60);print('PUBLISHED_OPENCODE_MODEL_SELECTION_PASS '+json.dumps({'exact_synthetic_reference':True,'actual_owned_picker':True,'installed_version':'2.6.7'}),flush=True)
def prepare_fixtures():
 for i,name in enumerate(('Fixture A action','Fixture B action')):
  p=subprocess.Popen([sys.executable,str(pathlib.Path(__file__).with_name('verify-published-x11-widget.py')),str(state_files[i]),name,str(50+i*410)],cwd=root,env={**os.environ,'NO_AT_BRIDGE':'0','GTK_A11Y':'atspi'},start_new_session=True);fixtures.append(p)
 wait_for(lambda:all(p.is_file() for p in state_files),20,'two_fixture_files_missing');time.sleep(1);assert all(json.loads(p.read_text())==initial for p in state_files)
try:
 stage='launch';start_app();stage='integrity';diag();proof_data['launchIntegrity']=True
 if phase.startswith('arch'):
  print('PUBLISHED_ARCH_LAUNCH_PASS '+json.dumps({'phase':phase,**proof_data}),flush=True);raise SystemExit(0)
 if phase in ('full','opencode'):
  stage='opencode_selection';setup_opencode();opencode_select();proof_data['openCodeModel']=True
  stage='remote_refusal';start_task('Synthetic remote refusal. Do not act.',alias);tc.text(['OpenCode service remote consent'],timeout=50);modal('OpenCode service remote consent','Cancel');no_posts();time.sleep(2);fields=diag(False);assert fields.get('Task active')=='no';proof_data['remoteRefusal']=True
  if phase=='opencode':print('PUBLISHED_OPENCODE_GUI_PASS '+json.dumps(proof_data),flush=True);raise SystemExit(0)
 stage='direct_configuration';fresh();click_label('Use direct model',(235,80,1005,700)) if ui.access(['Use direct model'])['hits'] else None;ui.direct_setup(wire,endpoint,key);click_label('Assistant',(0,90,244,695));paths=list((home/'config').rglob('provider-settings.json'));assert len(paths)==1 and key not in paths[0].read_text();persisted=paths[0].read_bytes();proof_data['directConfigured']=True
 stage='desktop_scope_refusal';start_task('Synthetic scope refusal. Do not act.');tc.text(['Desktop control consent'],timeout=50);t=owned();modal('Desktop control consent','Cancel');quiet(t);no_posts();assert diag(False).get('Task active')=='no';proof_data['scopeRefusal']=True
 stage='recipient_refusal';fresh();start_task('Synthetic screen refusal. Do not act.');tc.text(['Desktop control consent'],timeout=50);t=owned();modal('Desktop control consent','Allow desktop control');tc.text(['Screen sharing consent'],timeout=50);no_posts();modal('Screen sharing consent','Cancel');quiet(t);no_posts();assert diag(False).get('Task active')=='no';proof_data['recipientRefusal']=True
 stage='two_window_action';prepare_fixtures();fresh();start_task('Click Fixture A action exactly once, then Fixture B action exactly once, then stop.');tc.text(['Desktop control consent'],timeout=50);t=owned();modal('Desktop control consent','Allow desktop control');tc.text(['Screen sharing consent'],timeout=50);state_mode='action';modal('Screen sharing consent','Allow this recipient');pointer=pointer_xy();quiet(t,75);assert all(json.loads(p.read_text())=={'count':1} for p in state_files) and not errors and 3<=len(calls)<=12 and calls[-1]['stage']=='done' and {x['stage'] for x in calls}=={'Fixture A action','Fixture B action','done'};assert pointer_xy()==pointer,'physical_pointer_moved';fields=diag(False);assert fields.get('Current task terminal outcome')=='exited' and fields.get('Task active')=='no';proof_data['twoWindowAction']=True
 stage='stop';fresh();calls.clear();state_mode='hold';start_task('Synthetic held model request; do not act.');tc.text(['Desktop control consent'],timeout=50);t=owned();modal('Desktop control consent','Allow desktop control');tc.text(['Screen sharing consent'],timeout=50);modal('Screen sharing consent','Allow this recipient');assert held.wait(25);tc.action('Stop',(235,80,1005,700),timeout=10);assert peer_closed.wait(10);quiet(t);assert len(calls)==1 and not errors and all(json.loads(p.read_text())=={'count':1} for p in state_files);fields=diag(False);assert fields.get('Current task terminal outcome')=='stopped' and fields.get('Task active')=='no';proof_data['stop']=True
 stage='relaunch';cleanup(app);app=None;start_app();assert paths[0].read_bytes()==persisted and key not in paths[0].read_text();diag();proof_data['relaunch']=True;print('PUBLISHED_LINUX_FULL_GUI_PASS '+json.dumps(proof_data,separators=(',',':')),flush=True)
except Exception as e:
 print('PUBLISHED_LINUX_GUI_FAILURE '+json.dumps({'phase':phase,'stage':stage,'category':type(e).__name__,'reason':str(e)[:180],'partial':proof_data,'provider_requests':len(calls),'gateway_errors':errors[:4]},separators=(',',':')),flush=True)
 if ui is not None:
  ui.diagnostic(['Assistant','Diagnostics','System check','Engine integrity','Verify','OpenCode sync','Enable synchronization','Connect OpenCode','Desktop control consent','Screen sharing consent','Start task','Stop','Whole-desktop background control is not available on this system. No task can start.'])
 raise
finally:
 for f in fixtures:cleanup(f)
 cleanup(app);server.shutdown();server.server_close()

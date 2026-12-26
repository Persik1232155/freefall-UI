import os,sys,pathlib,subprocess,time,socket,urllib.request,json,base64,secrets,threading,http.server,re,select,signal
from verify_ghost_overlay import windows as ghost_windows
from urllib.parse import quote
from verify_direct_ui import DirectUI
from verify_task_controls import TaskControls
from verify_native_accessibility import actual_controls,actual_visible_text,descendants
from verify_owned_task import OwnedTask
from verify_prompt_envelope import decode_user,fixture_rows
from verify_desktop_ghost_live import DesktopGhostMonitor,verify_capture_exclusion
from gi.repository import Gio,GLib
root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT']);home=pathlib.Path(os.environ['HOME']);assert home==root/'home' and os.geteuid()!=0 and os.environ.get('DISPLAY')
assert {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
assert all(l.split()[0]=='lo' for l in pathlib.Path('/proc/net/route').read_text().splitlines()[1:] if l.strip())
proof=root/'proof';proof.mkdir(exist_ok=True);(home/'Downloads').mkdir(exist_ok=True,mode=0o700)
(home/'config/user-dirs.dirs').write_text('XDG_DOWNLOAD_DIR="$HOME/Downloads"\n')
session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
session.call_sync('org.a11y.Bus','/org/a11y/bus','org.freedesktop.DBus.Properties','Set',GLib.Variant('(ssv)',('org.a11y.Status','IsEnabled',GLib.Variant('b',True))),None,Gio.DBusCallFlags.NONE,4000,None)
app_path=os.environ['FREEFALL_VERIFY_APP'];phase=os.environ.get('FREEFALL_VERIFY_PHASE','full');wire='freefall-local-vision' if phase=='real' else 'synthetic-migrated-vision';alias='migration-fixture/claude-fable-5-1@default';key='synthetic-fixture-key';endpoint='http://127.0.0.1:18085/v1'
calls=[];errors=[];real_proc=None;real_port=None;held=threading.Event();peer_closed=threading.Event();state_mode='deny';ghost_rects=[];state_files=[root/'a.json',root/'b.json'];initial={'count':0}
next_ctx={};next_first=threading.Event();next_release=threading.Event();next_second=threading.Event()
NEXT_MARKER='PRIVATE DRAFT ZEBRA'
def normalized_ocr(s):return re.sub(r'[^a-z0-9]','',s.lower())
def next_pixels(data,rect):
 x,y,w,h=rect;assert 0<=x<x+w<=1280 and 0<=y<y+h<=1024
 raw=subprocess.check_output(['convert','-','-crop',f'{w}x{h}+{x}+{y}','+repage','-depth','8','rgb:-'],input=data,timeout=10)
 assert len(raw)==w*h*3;return raw
def next_ocr(data,rect=None):
 args=['convert','-']
 if rect:
  x,y,w,h=rect;args+=['-crop',f'{w}x{h}+{x}+{y}','+repage','-resize','300%']
 args+=['-colorspace','gray','png:-']
 image=subprocess.check_output(args,input=data,timeout=10)
 return normalized_ocr(subprocess.check_output(['tesseract','stdin','stdout','-l','eng','--psm','11'],input=image,stderr=subprocess.DEVNULL,timeout=15).decode())
def next_images(message):
 result=[]
 for part in message['content']:
  if part.get('type')=='image_url':
   raw=base64.b64decode(part['image_url']['url'].split(',',1)[1],validate=True)
   assert subprocess.check_output(['identify','-format','%wx%h','-'],input=raw,timeout=10).decode()=='1280x1024'
   result.append(raw)
 assert result;return result
def send_next_action(handler,out):
 handler.send_response(200);handler.send_header('Content-Type','text/event-stream');handler.end_headers()
 for delta,reason in [({'role':'assistant','content':out},None),({},'stop')]:
  handler.wfile.write(('data: '+json.dumps({'id':'synthetic','object':'chat.completion.chunk','created':0,'model':wire,'choices':[{'index':0,'delta':delta,'finish_reason':reason}]})+'\n\n').encode());handler.wfile.flush()
 handler.wfile.write(b'data: [DONE]\n\n');handler.wfile.flush()
def next_row(rows,role,name,rect):
 hits=[r for r in rows if r['role']==role and r['name']==name];assert len(hits)==1,'next_AX_row_missing_or_ambiguous'
 x,y,w,h=rect;cx,cy=hits[0]['center'];assert x<=cx<x+w and y<=cy<y+h,'next_AX_row_outside_attested_rect'
 return hits[0]
def next_gateway(handler,body,decoded):
 assert NEXT_MARKER not in json.dumps(body,ensure_ascii=False),'private_draft_in_receiver_payload'
 imgs=next_images(body['messages'][-1]);rows=fixture_rows(decoded['text'])
 if not calls:
  target=next_row(rows,'button','Fixture A action',next_ctx['action'])
  next_row(rows,'text','BEFORE CAPTURE',next_ctx['label']);next_row(rows,'button','Fixture B action',next_ctx['other'])
  assert any(normalized_ocr('BEFORE CAPTURE') in next_ocr(raw,next_ctx['label']) for raw in imgs),'first_actual_frame_not_fresh'
  calls.append({'stage':'next-first','images':len(imgs)});next_first.set()
  assert next_release.wait(35),'private_draft_not_attested_before_action'
  send_next_action(handler,f"press #{target['id']}\n");return
 assert len(calls)==1 and calls[0]['stage']=='next-first' and next_release.is_set(),'unexpected_next_provider_post'
 assert [json.loads(p.read_text())['count'] for p in state_files]==[1,0],'next_action_counts'
 next_row(rows,'text','AFTER CAPTURE',next_ctx['label']);next_row(rows,'button','Fixture B action',next_ctx['other'])
 assert not any(r['role']=='text' and r['name']=='BEFORE CAPTURE' for r in rows),'stale_pre_action_AX_in_current_table'
 assert 'Next command (not sent)' not in decoded['text'],'private_overlay_AX_in_receiver'
 assert not ghost_windows(),'ghost_mapped_at_next_capture'
 fresh=[]
 for i,raw in enumerate(imgs):
  if normalized_ocr('AFTER CAPTURE') in next_ocr(raw,next_ctx['label']):fresh.append(i)
  for roi in (next_ctx['textarea'],next_ctx['strip_inset']):
   rgb=next_pixels(raw,roi);assert max(rgb)<=24,'private_strip_not_black_in_receiver_image'
  assert normalized_ocr(NEXT_MARKER) not in next_ocr(raw,next_ctx['textarea']),'private_draft_OCR_in_receiver_region'
 assert fresh,'second_POST_missing_causally_fresh_frame'
 for i in fresh:assert normalized_ocr(NEXT_MARKER) not in next_ocr(imgs[i]),'private_draft_OCR_in_fresh_frame'
 calls.append({'stage':'next-second','images':len(imgs),'freshImages':fresh,'fixtureCount':[1,0],'AXFresh':True,'blackMask':True,'markerAbsent':True});next_second.set()
 end=time.monotonic()+35
 while time.monotonic()<end:
  try:r,_,_=select.select([handler.connection],[],[],.05);closed=bool(r and handler.connection.recv(1,socket.MSG_PEEK|socket.MSG_DONTWAIT)==b'')
  except (ConnectionResetError,BrokenPipeError,OSError):closed=True
  if closed:peer_closed.set();return
 raise RuntimeError('next_second_peer_not_closed')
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
   if phase in ('candidate','ghost','real') and ghost_rects:verify_capture_exclusion(body['messages'][-1],ghost_rects)
   if state_mode=='next-privacy':next_gateway(self,body,decoded);return
   if state_mode=='real':
    assert real_port and len(calls)<3,'bounded_actual_model_request_limit'
    req=urllib.request.Request('http://127.0.0.1:'+str(real_port)+'/v1/chat/completions',data=json.dumps(body).encode(),headers={'Authorization':'Bearer '+key,'Content-Type':'application/json'},method='POST')
    request_started=time.monotonic();receipt={'stage':'real','images':decoded['images'],'completed':False,'text_delta':False,'finish':False,'first_delta_seconds':None};generated='';calls.append(receipt);print('ACTUAL_LOCAL_MODEL_REQUEST_STARTED '+str(len(calls)),flush=True)
    with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(req,timeout=300) as response:
     assert response.status==200;self.send_response(200);self.send_header('Content-Type','text/event-stream');self.end_headers()
     for line in response:
      assert len(line)<=2*1024*1024
      if line.startswith(b'data: '):
       raw=line[6:].strip()
       if raw==b'[DONE]':receipt['completed']=True
       elif raw:
        event=json.loads(raw);choices=event.get('choices') or []
        for choice in choices:
         delta=(choice.get('delta') or {}).get('content');receipt['text_delta']|=bool(delta);generated=(generated+delta)[:4096] if isinstance(delta,str) else generated;receipt['finish']|=choice.get('finish_reason') is not None
         if delta and receipt['first_delta_seconds'] is None:
          receipt['first_delta_seconds']=round(time.monotonic()-request_started,3);print('ACTUAL_LOCAL_MODEL_FIRST_DELTA '+json.dumps({'request':len(calls),'seconds':receipt['first_delta_seconds']}),flush=True)
      self.wfile.write(line);self.wfile.flush()
    receipt['stream_elapsed_seconds']=round(time.monotonic()-request_started,3)
    receipt['proposals']=[{'verb':m[0],'target':m[1].strip()} for m in re.findall(r'(?m)^\s*(click|press|done|say|type)\b([ #0-9-]{0,40})',generated)][:20];print('ACTUAL_LOCAL_MODEL_RECEIPT '+json.dumps(receipt,separators=(',',':')),flush=True);return
   if state_mode=='hold':
    calls.append({'stage':'hold','images':decoded['images']});held.set();end=time.monotonic()+35
    while time.monotonic()<end:
     try:r,_,_=select.select([self.connection],[],[],.05);closed=bool(r and self.connection.recv(1,socket.MSG_PEEK|socket.MSG_DONTWAIT)==b'')
     except (ConnectionResetError,BrokenPipeError,OSError):closed=True
     if closed:peer_closed.set();return
    raise RuntimeError('held_peer_not_closed')
   assert state_mode=='action';rows=fixture_rows(decoded['text']);counts=[json.loads(p.read_text())['count'] for p in state_files];assert all(c in (0,1) for c in counts)
   if counts==[1,1]:out='done "Two synthetic fixtures verified"\n';verb='done';kind='done'
   else:
    name='Fixture A action' if counts[0]==0 else 'Fixture B action';hits=[r for r in rows if r['role']=='button' and r['name']==name];assert len(hits)==1,'missing_exact_fixture_id';kind='coordinate' if phase=='candidate' and name=='Fixture B action' else 'element';out=f"click {hits[0]['center'][0]} {hits[0]['center'][1]}\n" if kind=='coordinate' else f"press #{hits[0]['id']}\n";verb=name
   calls.append({'stage':verb,'images':decoded['images'],'commandKind':kind});self.send_response(200);self.send_header('Content-Type','text/event-stream');self.end_headers()
   for delta,reason in [({'role':'assistant','content':out},None),({},'stop')]:self.wfile.write(('data: '+json.dumps({'id':'synthetic','object':'chat.completion.chunk','created':0,'model':wire,'choices':[{'index':0,'delta':delta,'finish_reason':reason}]})+'\n\n').encode());self.wfile.flush()
   self.wfile.write(b'data: [DONE]\n\n');self.wfile.flush()
  except Exception as e:
   errors.append(type(e).__name__+':'+str(e)[:80]);self.send_error(400,'Synthetic fixture rejected')
server=http.server.ThreadingHTTPServer(('127.0.0.1',18085),Gateway);threading.Thread(target=server.serve_forever,daemon=True).start()
app=None;wid=None;pid=None;ui=None;tc=None;fixtures=[];wm=None;proof_data={};stage='setup'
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
def modal_point(title,action):
 tc.text([title],timeout=45)
 if action=='Cancel':return tc.action_target('Cancel',(380,100,480,650),timeout=15)
 try:return tc.action_target(action,(380,100,480,650),timeout=5)
 except RuntimeError:return tc.primary_after_cancel(tc.action_rect('Cancel',(380,100,480,650)))
def modal(title,action):
 ui.click(*modal_point(title,action));print('Actual modal action '+action+' on '+title,flush=True)
def accept_and_monitor(mode):
 global state_mode
 no_posts();pt=modal_point('Screen sharing consent','Allow this recipient');xd('mousemove',pt[0],pt[1]);monitor=DesktopGhostMonitor(state_files,ghost_rects);baseline=pointer_xy();state_mode=mode;xd('click',1);print('Actual final consent click with native ghost monitor already armed',flush=True);return monitor,baseline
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
 wid,pid=wait_for(find,80,'published_launch_window_unavailable');xd('windowmap',wid)
 if phase=='openbox-launcher' and wm is not None:
  assert wm.poll() is None;xd('windowsize',wid,1240,810);xd('windowmove',wid,0,0);xd('windowactivate','--sync',wid)
 else:xd('windowraise',wid);xd('windowmove',wid,0,0);xd('windowsize',wid,1240,810);xd('windowfocus',wid)
 ui=DirectUI(proof,pid);tc=TaskControls(ui);time.sleep(2)
 exact_text(['Assistant','New task'],timeout=60);print('PUBLISHED_NATIVE_LAUNCH_PASS '+json.dumps({'window_pid':pid,'installed':phase.startswith('arch'),'actual_owned_window':True}),flush=True)
def diag(require_integrity=True):
 click_label('Diagnostics',(0,90,244,695));exact_text(['System check','Bundled Freefall engine','Local health','Engine integrity'])
 if require_integrity:
  click_label('Verify',(235,0,1005,90))
  success='Bundled runtime integrity verified.' if phase in ('candidate','ghost','launcher','openbox-launcher','real','opencode','arch-first','arch-reinstall') else 'matches its expected SHA-256'
  try:exact_text([success],timeout=40)
  except RuntimeError:
   categories=['Bundled runtime integrity verified.','Runtime files do not match the verified build.','The runtime cannot be read.','Could not check the bundled core.','The bundled runtime manifest is invalid.']
   a=actual_visible_text(pid,categories,(0,0,1240,810));print('ACTUAL_INTEGRITY_REASON_EVIDENCE '+json.dumps(a),flush=True);raise
 click_label('Copy report',(235,0,1005,90));text=wait_for(lambda:ui.clipboard() if 'Freefall Desktop 0.5.8' in ui.clipboard() else None,10,'diagnostic_report_unavailable')
 if require_integrity:assert 'Integrity: verified' in text
 assert 'Core: available' in text and 'Display: x11' in text and 'Display available: yes' in text and key not in text
 fields={k:v for k,v in (line.split(': ',1) for line in text.splitlines() if ': ' in line) if k in ('Task active','Current task run','Current task terminal run','Current task terminal outcome','Integrity','Model configured','Global shortcut registered')};print('PUBLISHED_DIAGNOSTICS_PASS '+json.dumps(fields),flush=True)
 click_label('Assistant',(0,90,244,695));return fields
def verify_unknown_expense(prompt):
 # diag() already returns to Assistant; observe the actual page, don't assume navigation.
 header=(235,0,1005,90);region=(235,90,1005,660);labels=['Task cost (USD)','Session cost (USD)','Cost unavailable']
 if not ui.hits('Assistant',header):
  click_label('Assistant',(0,90,244,695));wait_for(lambda:ui.hits('Assistant',header),10,'expense_assistant_header_missing')
 xd('mousemove',760,245,'click','--repeat',12,4);time.sleep(.35)
 expected=[prompt,*labels]
 def observe():
  ax=actual_visible_text(pid,expected,region);controls=actual_controls(pid,labels)
  pixels={label:ui.hits(label,region) for label in labels}
  print('ACTUAL_EXPENSE_UNKNOWN_EVIDENCE '+json.dumps({'ownedRoots':ax['owned_access_roots'],'matches':ax['matches'],'controls':controls['hits'],'rootOCR':pixels,'region':region},separators=(',',':')),flush=True)
  if not ax['owned_access_roots'] or not all(ax['matches'].values()) or len(pixels[labels[0]])!=1 or len(pixels[labels[1]])!=1 or len(pixels[labels[2]])!=2:return False
  captions=[pixels[k][0] for k in labels[:2]];values=pixels[labels[2]]
  if captions[0]==captions[1] or values[0]==values[1]:return False
  pairs=[]
  for x,y in captions:
   candidates=sorted((abs(v[0]-x),v) for v in values if 0<v[1]-y<=70 and abs(v[0]-x)<=90)
   if not candidates or len(candidates)>1 and candidates[1][0]-candidates[0][0]<8:return False
   pairs.append(candidates[0][1])
  return len(set(pairs))==2
 wait_for(observe,35,'expense_unknown_distinct_owned_visible_values_unverified')
def fresh():
 xd('key','--clearmodifiers','ctrl+n');exact_text(['Assistant'])
def real_timeout_300():
 tc.action('Task settings',(235,0,1005,90));exact_text(['Run settings','Task timeout'])
 ui.click(*ui.locate('60 seconds',(800,90,430,700),timeout=15));xd('key','Home','Down','Down','Down','Return')
 ui.locate('300 seconds',(800,90,430,700),timeout=15);tc.action('Close run settings',(800,0,430,790));print('ACTUAL_REAL_TASK_TIMEOUT_SELECTED 300',flush=True)
def start_task(prompt,model_expected=None,seconds_expected=None):
 tc.input('Your task',prompt,timeout=15);xd('key','--clearmodifiers','ctrl+Return');tc.text(['Start task?','Whole-desktop background control','Entire screen'],timeout=40)
 if model_expected:tc.text([model_expected],timeout=15)
 if seconds_expected is not None:tc.text(['Task timeout: '+str(seconds_expected)+' seconds'],timeout=15);print('ACTUAL_REAL_TASK_TIMEOUT_DISCLOSED '+str(seconds_expected),flush=True)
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
def start_real_model():
 global real_proc,real_port
 import hashlib
 assets=pathlib.Path(os.environ['FREEFALL_VISION_ASSETS']);runtime=assets/'llama-b10688';model=assets/'Qwen3VL-2B-Instruct-Q4_K_M.gguf';projector=assets/'mmproj-Qwen3VL-2B-Instruct-Q8_0.gguf'
 for f,size,sha in ((model,1107409952,'089d75c52f4b7ffc56ba998ffc50aae89fcafc755f9e7208aacca281dca6c2ae'),(projector,445053216,'f9a68fabba69c3b81e153367b2c7521030b0fa8bb0de400c9599c8e6725f9c82')):
  assert f.is_file() and not f.is_symlink() and f.stat().st_size==size
  with f.open('rb') as reader:assert hashlib.file_digest(reader,'sha256').hexdigest()==sha
 with socket.socket() as sock:sock.bind(('127.0.0.1',0));real_port=sock.getsockname()[1]
 k=root/'local-test-model.key';k.write_text(key);k.chmod(0o600)
 args=[str(runtime/'llama-server'),'-m',str(model),'--mmproj',str(projector),'--alias',wire,'--host','127.0.0.1','--port',str(real_port),'--api-key-file',str(k),'--offline','--no-webui','--no-agent','--no-webui-mcp-proxy','--log-disable','-c','8192','-np','1','-t','4','-tb','4','-ngl','0','--no-mmproj-offload','--image-max-tokens','1024','--reasoning','off','--temp','0','--cache-ram','0']
 real_proc=subprocess.Popen(args,cwd=assets,env={'PATH':'/usr/bin:/bin','HOME':str(home),'LD_LIBRARY_PATH':str(runtime)},stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
 op=urllib.request.build_opener(urllib.request.ProxyHandler({}))
 def ready():
  if real_proc.poll() is not None:raise RuntimeError('actual_local_model_process_exited')
  try:
   req=urllib.request.Request('http://127.0.0.1:'+str(real_port)+'/v1/models',headers={'Authorization':'Bearer '+key});return any(x.get('id')==wire for x in json.load(op.open(req,timeout=2))['data'])
  except (OSError,ValueError):return False
 wait_for(ready,60,'actual_local_model_unavailable');print('ACTUAL_LOCAL_MODEL_READY pinned_Qwen3VL_2B',flush=True)
def prepare_fixtures(next_privacy=False):
 names=('Review','Other action') if phase=='real' else ('Fixture A action','Fixture B action')
 for i,name in enumerate(names):
  p=subprocess.Popen([sys.executable,str(pathlib.Path(__file__).with_name('verify-published-x11-widget.py')),str(state_files[i]),name,str(50+i*410)]+(['next-privacy'] if next_privacy and i==0 else []),cwd=root,env={**os.environ,'NO_AT_BRIDGE':'0','GTK_A11Y':'atspi'},start_new_session=True);fixtures.append(p)
 wait_for(lambda:all(p.is_file() for p in state_files),20,'two_fixture_files_missing');time.sleep(1);assert all(json.loads(p.read_text())==initial for p in state_files)
 if phase in ('candidate','ghost','real'):
  for i,name in enumerate(names):
   def box():
    a=actual_controls(fixtures[i].pid,[name]);items=[h for h in a['hits'] if h['label']==name and h['enabled'] and h['showing'] and 'Action' in h.get('interfaces',[]) and len(h['rect'])==4 and h['rect'][2]>0 and h['rect'][3]>0];return list({tuple(h['rect']) for h in items})[0] if len({tuple(h['rect']) for h in items})==1 else None
   ghost_rects.append(wait_for(box,15,'independent_desktop_fixture_geometry_unavailable'))
  print('DESKTOP_GHOST_INDEPENDENT_WIDGET_RECTS '+json.dumps(ghost_rects),flush=True)
try:
 stage='launch';start_app();stage='integrity';diag();proof_data['launchIntegrity']=True
 if phase.startswith('arch'):
  print('PUBLISHED_ARCH_LAUNCH_PASS '+json.dumps({'phase':phase,**proof_data}),flush=True);raise SystemExit(0)
 if phase in ('full','opencode'):
  stage='opencode_selection';setup_opencode();opencode_select();proof_data['openCodeModel']=True
  stage='remote_refusal';start_task('Synthetic remote refusal. Do not act.',alias);tc.text(['OpenCode service remote consent'],timeout=50);modal('OpenCode service remote consent','Cancel');no_posts();time.sleep(2);fields=diag(False);assert fields.get('Task active')=='no';proof_data['remoteRefusal']=True
  if phase=='opencode':
   (root/'gui-result.json').write_text(json.dumps(proof_data));print('PUBLISHED_OPENCODE_GUI_PASS '+json.dumps(proof_data),flush=True);raise SystemExit(0)
 stage='direct_configuration';fresh();click_label('Use direct model',(235,80,1005,700)) if ui.access(['Use direct model'])['hits'] else None;ui.direct_setup(wire,endpoint,key);click_label('Assistant',(0,90,244,695));paths=list((home/'config').rglob('provider-settings.json'));assert len(paths)==1 and key not in paths[0].read_text();persisted=paths[0].read_bytes();proof_data['directConfigured']=True
 if phase=='real':
  stage='actual_local_model';start_real_model();prepare_fixtures();fresh();real_timeout_300();start_task('Click the Review button exactly once, then finish. Do not touch Other action.',seconds_expected=300);tc.text(['Desktop control consent'],timeout=50);t=owned();modal('Desktop control consent','Allow desktop control');tc.text(['Screen sharing consent'],timeout=50);ghost,_=accept_and_monitor('real');quiet(t,330);counts=[json.loads(p.read_text())['count'] for p in state_files];actual=[i for i,n in enumerate(counts) if n>0];ghost.finish(actual);fields=diag(False);transport=bool(calls) and any(x['completed'] and x['text_delta'] and x['finish'] and x['images']>=1 for x in calls);result={'actualModel':'Qwen3VL-2B-Instruct-Q4_K_M','transportCompleted':transport,'actualActions':counts,'modelProposals':[x.get('proposals',[]) for x in calls],'cursorObserved':sorted(ghost.evidence),'terminal':fields.get('Current task terminal outcome'),'modelTaskPassed':transport and counts==[1,0] and fields.get('Current task terminal outcome')=='exited','errors':errors};print('DESKTOP_ACTUAL_MODEL_RESULT '+json.dumps(result,separators=(',',':')),flush=True);(root/'actual-model-result.json').write_text(json.dumps(result));assert transport,'no_actual_model_inference_completed';raise SystemExit(0)
 if phase!='openbox-launcher':
  stage='desktop_scope_refusal';start_task('Synthetic scope refusal. Do not act.');tc.text(['Desktop control consent'],timeout=50);t=owned();modal('Desktop control consent','Cancel');quiet(t);no_posts();assert diag(False).get('Task active')=='no';proof_data['scopeRefusal']=True
  stage='recipient_refusal';fresh();start_task('Synthetic screen refusal. Do not act.');tc.text(['Desktop control consent'],timeout=50);t=owned();modal('Desktop control consent','Allow desktop control');tc.text(['Screen sharing consent'],timeout=50);no_posts();modal('Screen sharing consent','Cancel');quiet(t);no_posts();fields=diag(False);assert fields.get('Task active')=='no';assert phase not in ('candidate','ghost','real','launcher') or fields.get('Current task terminal outcome')=='stopped';proof_data['recipientRefusal']=True
  if phase=='candidate':
   verify_unknown_expense('Synthetic screen refusal. Do not act.');proof_data['expenseUnknownAfterRefusal']=True
  if phase!='launcher':
   stage='two_window_action';prepare_fixtures();fresh();start_task('Click Fixture A action exactly once, then Fixture B action exactly once, then stop.');tc.text(['Desktop control consent'],timeout=50);t=owned();modal('Desktop control consent','Allow desktop control');tc.text(['Screen sharing consent'],timeout=50)
   if phase in ('candidate','ghost'):ghost,pointer=accept_and_monitor('action')
   else:state_mode='action';modal('Screen sharing consent','Allow this recipient');pointer=pointer_xy();ghost=None
   quiet(t,75);
   if ghost:ghost.finish([0,1]);proof_data['nativeGhost']=True
   assert all(json.loads(p.read_text())=={'count':1} for p in state_files) and not errors and 3<=len(calls)<=12 and calls[-1]['stage']=='done' and {x['stage'] for x in calls}=={'Fixture A action','Fixture B action','done'};assert pointer_xy()==pointer,'physical_pointer_moved';fields=diag(False);assert fields.get('Current task terminal outcome')=='exited' and fields.get('Task active')=='no';proof_data['twoWindowAction']=True
   if phase=='candidate':assert any(x['stage']=='Fixture B action' and x['commandKind']=='coordinate' for x in calls);proof_data['coordinateButtonAction']=True
   if phase=='candidate':
    verify_unknown_expense('Click Fixture A action exactly once, then Fixture B action exactly once, then stop.');proof_data['expenseUnknownUnpriced']=True
  else:prepare_fixtures()
  expected_count=0 if phase=='launcher' else 1
  stage='stop';fresh();calls.clear();state_mode='deny';start_task('Synthetic held model request; do not act.');tc.text(['Desktop control consent'],timeout=50);t=owned();modal('Desktop control consent','Allow desktop control');tc.text(['Screen sharing consent'],timeout=50);no_posts();state_mode='hold';modal('Screen sharing consent','Allow this recipient');assert held.wait(25);tc.action('Stop',(235,80,1005,700),timeout=10);assert peer_closed.wait(10);quiet(t);assert len(calls)==1 and not errors and all(json.loads(p.read_text())=={'count':expected_count} for p in state_files);fields=diag(False);assert fields.get('Current task terminal outcome')=='stopped' and fields.get('Task active')=='no';proof_data['stop']=True
 else:expected_count=0;no_posts()
 if phase in ('launcher','openbox-launcher'):
  stage='launcher';fresh();assert diag(False).get('Global shortcut registered')=='yes';ui.click(*tc.action_target('Close',(1100,0,140,80),timeout=10));assert app.poll() is None
  def main_hidden():
   if phase=='openbox-launcher':
    try:visible=wid in xd('search','--onlyvisible','--name','^(Freefall|Freefall Desktop)$').split()
    except subprocess.CalledProcessError:visible=False
    info=command('xwininfo','-id',hex(int(wid)),stdout=subprocess.PIPE,text=True).stdout
    return not visible and bool(re.search(r'Map State:\s+IsUn(?:Mapped|viewable)',info,re.I))
   try:return wid not in xd('search','--onlyvisible','--name','^(Freefall|Freefall Desktop)$').split()
   except subprocess.CalledProcessError:return True
  wait_for(main_hidden,10,'app_native_close_did_not_hide_main')
  if phase=='openbox-launcher':
   stage='openbox_wm_start';wm_log=root/'openbox.log';print('ACTUAL_SIGNED_OPENBOX_VERSION '+command('/usr/bin/openbox','--version',stdout=subprocess.PIPE,text=True).stdout.splitlines()[0],flush=True)
   with wm_log.open('wb') as out:wm=subprocess.Popen(['/usr/bin/openbox','--config-file','/etc/xdg/openbox/rc.xml'],cwd=root,stdout=out,stderr=subprocess.STDOUT,start_new_session=True,env=os.environ.copy())
   def openbox_ready():
    if wm.poll() is not None:return False
    top=command('xprop','-root','_NET_SUPPORTING_WM_CHECK',stdout=subprocess.PIPE,text=True).stdout
    hits=re.findall(r'window id # (0x[0-9a-fA-F]+)',top)
    if len(hits)!=1 or int(hits[0],16)==0:return False
    child=command('xprop','-id',hits[0],'_NET_SUPPORTING_WM_CHECK','_NET_WM_NAME',stdout=subprocess.PIPE,text=True).stdout
    same=re.findall(r'window id # (0x[0-9a-fA-F]+)',child)
    return len(same)==1 and int(same[0],16)==int(hits[0],16) and bool(re.search(r'_NET_WM_NAME[^=]*=\s*"Openbox"',child,re.I))
   wait_for(openbox_ready,15,'actual_signed_openbox_not_ready');assert main_hidden()
  else:
   cfg=root/'bspwmrc';done=root/'bspwm-ready';wm_log=root/'bspwm.log';cfg_log=root/'bspwm-config.log';sock=root/'wm.sock';assert len(os.fsencode(sock))<100
   os.environ['BSPWM_SOCKET']=str(sock)
   settings=[('border','config border_width 0'),('gap','config window_gap 0')]
   shell=['#!/bin/sh','set -eu','exec >'+str(cfg_log)+' 2>&1']
   for stage_name,args in settings:shell.extend(["printf '%s\\n' "+stage_name,"/usr/bin/timeout 5 /usr/bin/bspc "+args,"printf 'OK\\n'"])
   shell.append("printf ready > "+str(done));cfg.write_text('\n'.join(shell)+'\n');cfg.chmod(0o700)
   print('ACTUAL_WM_SIGNED_VERSION '+command('/usr/bin/bspwm','-v',stdout=subprocess.PIPE,text=True).stdout.strip(),flush=True)
   print('ACTUAL_WM_XRANDR '+command('xrandr','--query',stdout=subprocess.PIPE,text=True).stdout[:1200],flush=True)
   with wm_log.open('wb') as out:wm=subprocess.Popen(['/usr/bin/bspwm','-c',str(cfg)],cwd=root,stdout=out,stderr=subprocess.STDOUT,start_new_session=True,env=os.environ.copy())
   try:
    wait_for(lambda:done.is_file() and wm.poll() is None,20,'actual_signed_bspwm_not_ready')
   finally:
    print('ACTUAL_WM_START_EVIDENCE '+json.dumps({'exit':wm.poll(),'socketExists':sock.exists(),'configRan':cfg_log.exists(),'configStages':cfg_log.read_text(errors='replace')[:1200] if cfg_log.exists() else '', 'wmLog':wm_log.read_text(errors='replace')[:1200]},separators=(',',':')),flush=True)
  def owned_focus_id(top):
   raw=int(xd('getwindowfocus','-f'));current=raw
   for _ in range(12):
    if current==int(top):return True,raw
    if current<2:break
    result=command('xwininfo','-id',hex(current),'-tree',stdout=subprocess.PIPE,text=True).stdout
    match=re.search(r'Parent window id:\s+(0x[0-9a-fA-F]+)',result)
    if not match:break
    parent=int(match[1],16)
    if parent==current:break
    current=parent
   return False,raw
  if phase!='openbox-launcher':
   for name in ('focus_follows_pointer','pointer_follows_focus'):
    value=command('/usr/bin/timeout','5','/usr/bin/bspc','config',name,stdout=subprocess.PIPE,text=True).stdout.strip();assert value=='false';print('ACTUAL_WM_DEFAULT '+name+'='+value,flush=True)
  for fixture in fixtures:cleanup(fixture)
  fixtures.clear()
  for state in state_files:
   if phase=='openbox-launcher':state.unlink(missing_ok=True)
   else:state.unlink()
  prepare_fixtures()
  native_fixture_ids=[wait_for(lambda letter=letter:xd('search','--onlyvisible','--name','^Fixture '+letter+' action$').split(),8,'independent_fixture_window_unavailable') for letter in ('A','B')];assert all(len(ids)==1 for ids in native_fixture_ids)
  if phase=='openbox-launcher':
   stage='openbox_external_focus'
   def reparented_fixture(i):
    xid=int(native_fixture_ids[i][0]);pid_line=command('xprop','-id',hex(xid),'_NET_WM_PID',stdout=subprocess.PIPE,text=True).stdout
    ids=re.findall(r'= (\d+)',pid_line)
    if len(ids)!=1 or int(ids[0])!=fixtures[i].pid:return None
    clients=command('xprop','-root','_NET_CLIENT_LIST_STACKING',stdout=subprocess.PIPE,text=True).stdout
    managed=[int(n,16) for n in re.findall(r'0x[0-9a-fA-F]+',clients)]
    if managed.count(xid)!=1:return None
    current=xid;root_id=None;first_parent=None
    for _ in range(12):
     info=command('xwininfo','-id',hex(current),'-tree',stdout=subprocess.PIPE,text=True).stdout
     root_match=re.search(r'Root window id:\s+(0x[0-9a-fA-F]+)',info);parent_match=re.search(r'Parent window id:\s+(0x[0-9a-fA-F]+)',info)
     if not root_match or not parent_match:return None
     actual_root=int(root_match[1],16);parent=int(parent_match[1],16)
     if root_id is not None and actual_root!=root_id:return None
     root_id=actual_root
     if first_parent is None:first_parent=parent
     if parent==root_id:
      return {'client':xid,'frame':current,'pid':fixtures[i].pid} if first_parent!=root_id and current!=xid else None
     if parent==current or parent<2:return None
     current=parent
    return None
   witnesses=[wait_for(lambda i=i:reparented_fixture(i),12,'actual_openbox_reparented_fixture_unavailable') for i in range(2)]
   assert witnesses[0]['frame']!=witnesses[1]['frame'] and main_hidden() and openbox_ready()
   xd('windowactivate','--sync',native_fixture_ids[1][0]);wait_for(lambda:owned_focus_id(native_fixture_ids[1][0])[0],10,'actual_openbox_external_focus_unavailable');assert main_hidden()
   proof_data['openboxReparentedExternalFixtures']=True;proof_data['openboxExternalFocus']=True;print('ACTUAL_SIGNED_OPENBOX_READY '+json.dumps({'fixtures':witnesses,'independentFocusVerified':True},separators=(',',':')),flush=True)
  else:wait_for(lambda:any(owned_focus_id(ids[0])[0] for ids in native_fixture_ids),10,'normal_wm_independent_fixture_focus_unavailable');assert main_hidden()
  def fixture_root_no_border(wid):
   tree=command('xwininfo','-id',hex(int(wid)),'-tree',stdout=subprocess.PIPE,text=True).stdout
   info=command('xwininfo','-id',hex(int(wid)),stdout=subprocess.PIPE,text=True).stdout
   a=re.search(r'Root window id:\s+(0x[0-9a-fA-F]+)',tree);b=re.search(r'Parent window id:\s+(0x[0-9a-fA-F]+)',tree);c=re.search(r'Border width:\s*(\d+)',info)
   return bool(a and b and c and a[1]==b[1] and c[1]=='0')
  roots_ok=False if phase=='openbox-launcher' else all(fixture_root_no_border(xd('search','--onlyvisible','--name','^Fixture '+letter+' action$').split()[0]) for letter in ('A','B'))
  if phase!='openbox-launcher':print('ACTUAL_SIGNED_BSPWM_READY '+json.dumps({'actualNonReparentedBorderlessFixtures':roots_ok,'independentFocusVerified':True},separators=(',',':')),flush=True)
  if phase=='openbox-launcher':stage='openbox_global_open'
  state_mode='deny';calls.clear();held.clear();peer_closed.clear();xd('key','--clearmodifiers','ctrl+shift+space')
  def launcher_window():
   try:
    w=xd('search','--onlyvisible','--name','^Freefall command strip$').split();return w[0] if len(w)==1 and int(re.search(r'= (\d+)',command('xprop','-id',w[0],'_NET_WM_PID',stdout=subprocess.PIPE,text=True).stdout)[1]) in descendants(app.pid) else None
   except (subprocess.CalledProcessError,TypeError):return None
  strip=wait_for(launcher_window,18,'actual_global_command_strip_not_visible');assert main_hidden()
  if phase=='openbox-launcher':
   def observe_openbox_focus(when):
    start=time.monotonic();limit=start+3;nodes={}
    try:
     app_pids=set(descendants(app.pid))|{app.pid,pid};fixture_pids={f.pid for f in fixtures}
     def read(*args):
      remaining=limit-time.monotonic()
      if remaining<=0:return ''
      try:
       q=subprocess.run(args,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,timeout=min(.75,remaining),check=False)
       return q.stdout if q.returncode==0 else ''
      except (OSError,subprocess.TimeoutExpired):return ''
     def field(value,pattern):
      match=re.search(pattern,value,re.M|re.I);return match[1] if match else None
     def xid(value):return int(value,16) if value else None
     def node(window):
      if window in nodes:return nodes[window]
      tree=read('xwininfo','-id',hex(window),'-tree')
      props=read('xprop','-id',hex(window),'_NET_WM_PID','WM_HINTS','WM_PROTOCOLS','_NET_WM_STATE','_NET_WM_WINDOW_TYPE')
      hinted=field(props,r'^_NET_WM_PID[^=]*=\s*(\d+)');hint=int(hinted) if hinted else None
      hint_kind='app' if hint in app_pids else 'external-fixture' if hint in fixture_pids else 'openbox' if hint==wm.pid else 'unknown'
      accepts=field(props,r'Client accepts input or input focus:\s*(True|False)')
      protocol=next((line for line in props.splitlines() if line.startswith('WM_PROTOCOLS(')),None)
      state=next((line for line in props.splitlines() if line.startswith('_NET_WM_STATE(')),'')
      kind=next((line for line in props.splitlines() if line.startswith('_NET_WM_WINDOW_TYPE(')),'')
      result={'xid':window,'root':xid(field(tree,r'Root window id:\s+(0x[0-9a-f]+)')),'parent':xid(field(tree,r'Parent window id:\s+(0x[0-9a-f]+)')),'pidHint':hint,'pidHintMatchesKnown':hint_kind,'acceptsInputHint':None if accepts is None else accepts.lower()=='true','wmTakeFocusAdvertised':None if protocol is None else bool(re.search(r'\bWM_TAKE_FOCUS\b',protocol)),'wmState':re.findall(r'_NET_WM_STATE_[A-Z_]+',state),'wmWindowType':re.findall(r'_NET_WM_WINDOW_TYPE_[A-Z_]+',kind)}
      nodes[window]=result;return result
     def chain(window):
      steps=[];seen=set()
      while window is not None and window>1 and window not in seen and len(steps)<8 and time.monotonic()<limit:
       seen.add(window);entry=node(window);steps.append(entry)
       if entry['parent']==entry['root']:break
       window=entry['parent']
      return steps
     def mapped(window):
      status=field(read('xwininfo','-id',hex(window)),r'Map State:\s+(\w+)')
      return None if status is None else status.lower()=='isviewable'
     raw=read('xdotool','getwindowfocus','-f').strip();actual=int(raw) if raw.isdecimal() else None
     props=read('xprop','-root','_NET_ACTIVE_WINDOW','_NET_SUPPORTING_WM_CHECK')
     active=xid(field(props,r'^_NET_ACTIVE_WINDOW[^\n]*?window id # (0x[0-9a-f]+)'))
     wm_check=xid(field(props,r'^_NET_SUPPORTING_WM_CHECK[^\n]*?window id # (0x[0-9a-f]+)'))
     visible=mapped(int(strip));main=mapped(int(wid));strip_chain=chain(int(strip));focus_chain=chain(actual)
     evidence={'stage':when,'stripXid':int(strip),'mainXid':int(wid),'actualXInputFocus':actual,'netActiveWindow':active,'wmSupportingCheck':wm_check,'stripChain':strip_chain,'focusChain':focus_chain,'activeChain':chain(active),'stripVisible':visible,'mainHidden':None if main is None else not main,'focusChainContainsStrip':any(e['xid']==int(strip) for e in focus_chain),'pidHintsNotXResAttestation':True,'openboxPid':wm.pid,'fixturePids':sorted(fixture_pids),'deadlineReached':time.monotonic()>=limit}
     print('ACTUAL_OPENBOX_FOCUS_OBSERVATION '+json.dumps(evidence,separators=(',',':')),flush=True)
    except Exception as error:print('ACTUAL_OPENBOX_FOCUS_OBSERVATION '+json.dumps({'stage':when,'diagnosticError':type(error).__name__},separators=(',',':')),flush=True)
   observer=threading.Thread(target=observe_openbox_focus,args=('focus_wait_start',),daemon=True);observer.start()
   try:wait_for(lambda:owned_focus_id(strip)[0],10,'actual_global_command_strip_not_focused')
   except RuntimeError:
    observe_openbox_focus('focus_timeout');raise
   finally:observer.join(3.2)
  else:wait_for(lambda:owned_focus_id(strip)[0],10,'actual_global_command_strip_not_focused')
  if phase=='openbox-launcher':proof_data['openboxLauncherOpenedMainHidden']=True
  print('DESKTOP_LAUNCHER_GLOBAL_OPEN_PASS '+json.dumps({'actualXInputFocus':True,'mainRemainedHidden':True},separators=(',',':')),flush=True)
  def strip_region():
   if phase=='openbox-launcher':
    info=command('xwininfo','-id',hex(int(strip)),stdout=subprocess.PIPE,text=True).stdout;labels=('Absolute upper-left X','Absolute upper-left Y','Width','Height');matches=[re.search(re.escape(label)+r':\s*(-?\d+)',info) for label in labels];assert all(matches)
    region=tuple(int(m[1]) for m in matches);assert region[2]>0 and region[3]>0;return region
   a=dict(re.findall(r'(X|Y|WIDTH|HEIGHT)=(-?\d+)',xd('getwindowgeometry','--shell',strip)));return tuple(int(a[k]) for k in ('X','Y','WIDTH','HEIGHT'))
  def strip_text(labels):
   def visible():
    q=actual_visible_text(pid,labels,strip_region(),max_height=810);return q['owned_access_roots'] and all(q['matches'].values())
   wait_for(visible,45,'native_launcher_disclosure_missing:'+','.join(labels));assert main_hidden();print('Actual owned strip disclosure '+','.join(labels),flush=True)
  def strip_primary_point(label):
   deadline=time.monotonic()+15;last=None
   while time.monotonic()<deadline:
    region=strip_region();x,y,w,h=region;controls=actual_controls(pid,['Cancel',label,'Stop'])['hits']
    def visible_action(e):
     if not e['enabled'] or not e['showing'] or 'Action' not in e.get('interfaces',[]) or len(e['rect'])!=4:return False
     a,b,c,d=e['rect'];return c>0 and d>0 and x<=a and y<=b and a+c<=x+w and b+d<=y+h and 24<=d<=75 and 30<=c<=w-10
    cancels={tuple(e['rect']) for e in controls if e['label']=='Cancel' and visible_action(e)}
    evidence={'region':region,'controls':controls,'focusOwned':owned_focus_id(strip)[0]}
    if evidence!=last:print('ACTUAL_LAUNCHER_MODAL_CONTROLS '+json.dumps(evidence,separators=(',',':')),flush=True);last=evidence
    if len(cancels)==1:
     cx,cy,cw,ch=next(iter(cancels));right=(cx+cw+1,max(y,cy-5),x+w-cx-cw-1,min(y+h,cy+ch+5)-max(y,cy-5))
     assert right[2]>0 and right[3]>0
     targets={tuple(e['rect']) for e in controls if e['label']==label and visible_action(e) and e['rect'][0]>=cx+cw and abs(e['rect'][1]+e['rect'][3]//2-(cy+ch//2))<=8}
     hits=ui.hits(label,right)
     matches=[pt for pt in hits if right[0]<=pt[0]<right[0]+right[2] and right[1]<=pt[1]<right[1]+right[3]]
     print('ACTUAL_LAUNCHER_MODAL_PRIMARY '+json.dumps({'label':label,'nativeRegion':region,'cancel':(cx,cy,cw,ch),'sameRowActionRects':sorted(targets),'sameRowOcrHits':matches,'focusOwned':owned_focus_id(strip)[0]},separators=(',',':')),flush=True)
     if len(matches)==1 and len(targets)==1 and any(a<=matches[0][0]<a+c and b<=matches[0][1]<b+d for a,b,c,d in targets):
      assert main_hidden() and owned_focus_id(strip)[0];return matches[0]
    time.sleep(.25)
   print('ACTUAL_LAUNCHER_MODAL_VISIBLE_LABELS '+json.dumps({k:ui.hits(k,strip_region()) for k in ['Cancel',label]},separators=(',',':')),flush=True)
   raise RuntimeError('No verified visible same-row launcher primary: '+label)
  def strip_action(label):
   pt=strip_primary_point(label);ui.click(*pt);assert main_hidden()
  def strip_input(value):
   labels=['Your task','Start','Configure model','Open Freefall','Close','Waiting for a task','Screen access is off'];deadline=time.monotonic()+15;last=None
   def own_hits(a,region,label):
    x,y,w,h=region
    return [e for e in a['hits'] if e['label']==label and e['showing'] and len(e['rect'])==4 and e['rect'][2]>0 and e['rect'][3]>0 and x<=e['rect'][0]+e['rect'][2]//2<x+w and y<=e['rect'][1]+e['rect'][3]//2<y+h]
   while time.monotonic()<deadline:
    region=strip_region();a=actual_controls(pid,labels,expected_values={'Your task':value});hits=[e for e in own_hits(a,region,'Your task') if e['enabled'] and (e['editable'] or 'EditableText' in e.get('interfaces',[]))]
    evidence={'region':region,'strip_xid':int(strip),'focus':xd('getwindowfocus','-f'),'roots':a['owned_access_roots'],'matches':a['hits']}
    if evidence!=last:print('ACTUAL_LAUNCHER_ACCESSIBILITY '+json.dumps(evidence,separators=(',',':')),flush=True);last=evidence
    if len({tuple(e['rect']) for e in hits})==1:
     e=hits[0];ui.click(e['rect'][0]+e['rect'][2]//2,e['rect'][1]+e['rect'][3]//2)
     match,raw=owned_focus_id(strip);print('ACTUAL_LAUNCHER_X11_INPUT_FOCUS '+json.dumps({'exactOwnedStripOrChild':match,'raw':raw,'strip':int(strip),'mainHidden':main_hidden()},separators=(',',':')),flush=True);assert match and main_hidden()
     xd('key','--clearmodifiers','ctrl+a');xd('type','--clearmodifiers','--delay','40',value)
     exact=False;enabled=False;label_visible=False
     for _ in range(12):
      region=strip_region();a=actual_controls(pid,labels,expected_values={'Your task':value});input_hits=own_hits(a,region,'Your task');start_hits=own_hits(a,region,'Start');match,raw=owned_focus_id(strip)
      exact=any(e.get('focused') and e.get('value_exact') for e in input_hits);enabled=any(e['enabled'] for e in start_hits)
      label_visible=bool(actual_visible_text(pid,[wire],region,max_height=810)['matches'][wire])
      evidence={'region':region,'focusOwned':match,'raw':raw,'inputs':input_hits,'buttons':start_hits,'knownModelVisible':label_visible}
      print('ACTUAL_LAUNCHER_POST_TYPE '+json.dumps(evidence,separators=(',',':')),flush=True)
      if exact and enabled and label_visible and match:break
      time.sleep(.25)
     assert owned_focus_id(strip)[0] and main_hidden()
     subprocess.run(['xclip','-i','-selection','clipboard'],input='synthetic diagnostic clipboard canary',text=True,check=True,timeout=5);xd('key','--clearmodifiers','ctrl+a','ctrl+c');time.sleep(.35)
     copied=ui.clipboard()==value
     if not label_visible:label_visible=bool(ui.hits(wire,strip_region()))
     print('ACTUAL_LAUNCHER_FINAL_INPUT '+json.dumps({'exactAccessibility':exact,'exactClipboard':copied,'startEnabled':enabled,'knownModelVisible':label_visible,'focusOwned':owned_focus_id(strip)[0]},separators=(',',':')),flush=True)
     assert (exact or copied) and enabled and label_visible and owned_focus_id(strip)[0] and main_hidden(),'actual_launcher_input_or_model_state_unverified'
     if phase=='openbox-launcher':
      assert exact and copied,'openbox_exact_native_input_or_clipboard_unverified';proof_data['openboxTypedModelStart']=True
     xd('key','--clearmodifiers','End');return
    time.sleep(.25)
   raise RuntimeError('Actual strip exact editable input unavailable in owned native geometry')
  if phase!='openbox-launcher':
   stage='launcher_close_race';strip_input('Synthetic cancelled command. Do not act.');xd('key','--clearmodifiers','Return');strip_text(['Start task?','Whole-desktop background control','Entire screen']);pt=strip_primary_point('Start task');tracker=OwnedTask(pid)
   xd('mousemove',pt[0],pt[1],'click',1,'key','--clearmodifiers','ctrl+shift+space');wait_for(lambda:not launcher_window(),20,'launcher_close_after_start_did_not_hide');assert main_hidden();no_posts()
   deadline=time.monotonic()+3;observed=False
   while time.monotonic()<deadline:
    data=tracker.poll();observed|=data['observed_both'];assert main_hidden() and not launcher_window();no_posts();time.sleep(.1)
   data=tracker.poll();assert not data['live_brain'] and not data['live_client'];proof_data['launcherCloseRace']=True;print('DESKTOP_LAUNCHER_CLOSE_AFTER_START_PASS '+json.dumps({'actualQuickShortcut':True,'ownedStoppedOrNotStarted':True,'observedBothBeforeCleanup':observed,'noProviderRequests':True,'mainRemainedHidden':True},separators=(',',':')),flush=True)
   xd('key','--clearmodifiers','ctrl+shift+space');strip=wait_for(launcher_window,18,'actual_launcher_reopen_after_cancel_failed');assert main_hidden();wait_for(lambda:owned_focus_id(strip)[0],10,'actual_reopened_command_strip_not_focused');stage='launcher';
  else:stage='openbox_launcher_input'
  strip_input('Synthetic launcher held request. Do not act.');xd('key','--clearmodifiers','Return');strip_text(['Start task?','Whole-desktop background control','Entire screen']);strip_action('Start task');strip_text(['Desktop control consent']);t=owned();strip_action('Allow desktop control');strip_text(['Screen sharing consent']);no_posts()
  if roots_ok:
   state_mode='hold';strip_action('Allow this recipient');assert held.wait(25);assert main_hidden();xd('key','--clearmodifiers','ctrl+shift+space');assert peer_closed.wait(10);assert len(calls)==1;proof_data['launcherHeldModelStop']=True
  else:
   if phase=='openbox-launcher':stage='openbox_stop_before_recipient'
   xd('key','--clearmodifiers','ctrl+shift+space');no_posts();proof_data['launcherHeldModelStop']=False
  quiet(t);wait_for(lambda:not launcher_window(),15,'launcher_not_hidden_after_stop');assert main_hidden() and not errors and all(json.loads(p.read_text())=={'count':expected_count} for p in state_files);proof_data['launcherGlobalStop']=True;print('DESKTOP_LAUNCHER_GLOBAL_STOP_PASS '+json.dumps({'heldModel':roots_ok,'mainRemainedHidden':True,'ownedCleanup':True},separators=(',',':')),flush=True)
  if phase=='openbox-launcher':
   no_posts();assert not proof_data['launcherHeldModelStop'];proof_data['openboxRecipientStop']=True;proof_data['openboxZeroProviderPosts']=True
   stage='openbox_launcher_reopen';xd('windowactivate','--sync',native_fixture_ids[1][0]);wait_for(lambda:owned_focus_id(native_fixture_ids[1][0])[0],10,'actual_openbox_external_refocus_unavailable');xd('key','--clearmodifiers','ctrl+shift+space');strip=wait_for(launcher_window,18,'actual_openbox_reopen_unavailable');assert main_hidden();wait_for(lambda:owned_focus_id(strip)[0],10,'actual_openbox_reopen_not_focused');xd('key','--clearmodifiers','ctrl+shift+space');wait_for(lambda:not launcher_window(),15,'actual_openbox_reopened_strip_not_hidden');assert main_hidden();no_posts();proof_data['openboxReopened']=True
  if phase=='launcher':
   stage='next_privacy_fixture';assert roots_ok and main_hidden() and not launcher_window()
   for fixture in fixtures:cleanup(fixture)
   fixtures.clear()
   for state in state_files:state.unlink()
   prepare_fixtures(next_privacy=True)
   def absolute_box(xid):
    info=command('xwininfo','-id',hex(int(xid)),stdout=subprocess.PIPE,text=True).stdout
    matches=[re.search(re.escape(label)+r':\s*(-?\d+)',info) for label in ('Absolute upper-left X','Absolute upper-left Y','Width','Height')]
    assert all(matches);return tuple(int(m[1]) for m in matches)
   def within(rect,outer):
    x,y,w,h=rect;a,b,c,d=outer;return w>0 and h>0 and a<=x and b<=y and x+w<=a+c and y+h<=b+d
   def disjoint(a,b):
    x,y,w,h=a;i,j,u,v=b;return x+w<=i or i+u<=x or y+h<=j or j+v<=y
   def exact_control(owner,label,outer,editable=False,value=None,action=False):
    a=actual_controls(owner,[label],expected_values={label:value} if value is not None else {})
    matches=[e for e in a['hits'] if e['label']==label and e['showing'] and e['enabled'] and len(e['rect'])==4 and within(e['rect'],outer) and (not editable or e['editable'] or 'EditableText' in e.get('interfaces',[])) and (not action or 'Action' in e.get('interfaces',[])) and (value is None or e.get('value_exact'))]
    boxes={tuple(e['rect']) for e in matches};return next(iter(boxes)) if len(boxes)==1 else None
   def center(rect):x,y,w,h=rect;return x+w//2,y+h//2
   native_ids=[wait_for(lambda letter=letter:xd('search','--onlyvisible','--name','^Fixture '+letter+' action$').split(),8,'next_fixture_window_missing') for letter in ('A','B')];assert all(len(ids)==1 for ids in native_ids)
   witness=[]
   for i,ids in enumerate(native_ids):
    xid=ids[0];props=command('xprop','-id',xid,'_NET_WM_PID',stdout=subprocess.PIPE,text=True).stdout
    assert re.findall(r'= (\d+)',props)==[str(fixtures[i].pid)] and fixture_root_no_border(xid)
    command('/usr/bin/timeout','5','/usr/bin/bspc','node',hex(int(xid)),'-t','floating')
    xd('windowmove',xid,50+i*410,755);xd('windowsize',xid,360,240)
    box=wait_for(lambda xid=xid:r if within((r:=absolute_box(xid)),(0,450,1280,574)) else None,10,'next_fixture_geometry_not_attested')
    assert fixture_root_no_border(xid);witness.append(box)
   assert disjoint(*witness)
   next_ctx['action']=wait_for(lambda:exact_control(fixtures[0].pid,'Fixture A action',witness[0],action=True),10,'next_A_action_missing')
   next_ctx['label']=wait_for(lambda:exact_control(fixtures[0].pid,'BEFORE CAPTURE',witness[0]),10,'next_source_label_missing')
   assert disjoint(next_ctx['action'],next_ctx['label'])
   next_ctx['other']=wait_for(lambda:exact_control(fixtures[1].pid,'Fixture B action',witness[1],action=True),10,'next_B_action_missing')
   assert ui.hits('BEFORE CAPTURE',next_ctx['label'])
   xd('windowactivate','--sync',native_ids[1][0]);wait_for(lambda:owned_focus_id(native_ids[1][0])[0],10,'next_external_focus_unverified')
   state_mode='deny';calls.clear();held.clear();peer_closed.clear();next_first.clear();next_release.clear();next_second.clear();xd('key','--clearmodifiers','ctrl+shift+space');strip=wait_for(launcher_window,18,'next_strip_unavailable');wait_for(lambda:owned_focus_id(strip)[0],10,'next_strip_not_focused');assert main_hidden()
   # Attest the real positioned strip, including its 408px consent maximum, disjoint from both fixtures.
   def sizing_hints():
    info=command('xprop','-id',hex(int(strip)),'WM_NORMAL_HINTS',stdout=subprocess.PIPE,text=True).stdout
    return {k:[int(m[1]),int(m[2])] for k in ('minimum','maximum') if (m:=re.search(k+r' size:\s*(\d+) by (\d+)',info,re.I))}
   sx,sy,sw,sh=absolute_box(strip);initial_box=(sx,sy,sw,sh);initial_hints=sizing_hints();print('ACTUAL_NEXT_INITIAL_GEOMETRY '+json.dumps({'box':initial_box,'sizeHints':initial_hints},separators=(',',':')),flush=True)
   assert sw==540 and within((sx,sy,540,408),(0,0,1280,1024)) and all(disjoint((sx,sy,540,408),r) for r in witness)
   stage='next_privacy_original_start';strip_input('Click Fixture A action exactly once. Do not touch Fixture B.');xd('key','--clearmodifiers','Return');strip_text(['Start task?','Whole-desktop background control','Entire screen']);strip_action('Start task');strip_text(['Desktop control consent']);first_task=owned();strip_action('Allow desktop control');strip_text(['Screen sharing consent']);no_posts()
   pt=strip_primary_point('Allow this recipient');xd('mousemove',*pt);before_pointer=pointer_xy();before_focus=xd('getwindowfocus','-f');state_mode='next-privacy';xd('click',1)
   assert next_first.wait(25),'next_first_provider_post_missing'
   stage='next_privacy_type';last_native=None
   def running_geometry():
    global last_native
    box=absolute_box(strip);hints=sizing_hints()
    exact=box==(sx,sy,540,154);clamped=box==initial_box==(sx,sy,540,200) and hints.get('minimum',[0,0])[1]==200
    field=exact_control(pid,'Next command (not sent)',box,editable=True) if exact or box==initial_box==(sx,sy,540,200) else None
    status=actual_visible_text(pid,['Task in progress'],box) if field else {}
    evidence={'box':box,'sizeHints':hints,'exact154':exact,'verifiedFloor200':clamped,'nextField':field,'runningLabel':status.get('matches',{}).get('Task in progress',False)}
    if evidence!=last_native:print('ACTUAL_NEXT_RUNNING_GEOMETRY '+json.dumps(evidence,separators=(',',':')),flush=True);last_native=evidence
    return (box,field) if (exact or clamped) and field and evidence['runningLabel'] else None
   running_box,next_box=wait_for(running_geometry,15,'next_native_resize_or_running_field_missing')
   assert pointer_xy()==before_pointer and xd('getwindowfocus','-f')==before_focus and owned_focus_id(strip)[0] and main_hidden(),'next_resize_stole_focus_or_pointer'
   ui.click(*center(next_box));assert owned_focus_id(strip)[0];xd('key','--clearmodifiers','ctrl+a');xd('type','--clearmodifiers','--delay','40',NEXT_MARKER)
   next_ctx['textarea']=wait_for(lambda:exact_control(pid,'Next command (not sent)',absolute_box(strip),editable=True,value=NEXT_MARKER),10,'next_exact_draft_missing')
   assert next_ctx['textarea']==next_box and ui.hits(NEXT_MARKER,next_box),'next_root_screenshot_marker_missing'
   next_ctx['strip_inset']=running_box
   assert absolute_box(strip)==running_box and within(next_box,running_box) and all(disjoint(running_box,r) for r in witness)
   assert len(calls)==1 and not next_second.is_set() and all(json.loads(p.read_text())==initial for p in state_files)
   stage='next_privacy_fresh_capture';monitor=DesktopGhostMonitor(state_files,[next_ctx['action']]);baseline=pointer_xy();baseline_focus=xd('getwindowfocus','-f');next_release.set()
   assert next_second.wait(35),'next_causally_fresh_model_frame_missing'
   assert absolute_box(strip)==running_box and pointer_xy()==baseline and xd('getwindowfocus','-f')==baseline_focus and main_hidden()
   assert exact_control(pid,'Next command (not sent)',absolute_box(strip),editable=True,value=NEXT_MARKER)==next_box
   after=wait_for(lambda:exact_control(fixtures[0].pid,'AFTER CAPTURE',witness[0]),10,'next_after_AX_missing');assert after==next_ctx['label'] and ui.hits('AFTER CAPTURE',after)
   monitor.finish([0]);assert not errors and len(calls)==2 and not ghost_windows()
   stage='next_privacy_panel_stop';stop=wait_for(lambda:exact_control(pid,'Stop active task',absolute_box(strip),action=True),10,'next_panel_stop_missing');ui.click(*center(stop));assert peer_closed.wait(10);quiet(first_task);assert not ghost_windows() and main_hidden() and launcher_window()==strip and len(calls)==2
   def exact_next_ready():
    r=absolute_box(strip)
    return exact_control(pid,'Your task',r,editable=True,value=NEXT_MARKER) and exact_control(pid,'Start',r,action=True)
   wait_for(exact_next_ready,20,'next_draft_not_transferred_after_verified_terminal')
   stage='next_privacy_manual_restart';state_mode='deny';assert not errors and len(calls)==2
   draft=exact_control(pid,'Your task',absolute_box(strip),editable=True,value=NEXT_MARKER);ui.click(*center(draft));assert owned_focus_id(strip)[0]
   xd('key','--clearmodifiers','Return');strip_text(['Start task?','Whole-desktop background control','Entire screen']);assert len(calls)==2
   strip_action('Start task');strip_text(['Desktop control consent']);next_task=owned();assert len(calls)==2
   strip_action('Allow desktop control');strip_text(['Screen sharing consent']);assert len(calls)==2
   cancel=wait_for(lambda:exact_control(pid,'Cancel',absolute_box(strip),action=True),10,'next_recipient_cancel_missing');ui.click(*center(cancel));quiet(next_task);assert len(calls)==2 and not errors
   wait_for(exact_next_ready,20,'next_draft_not_restored_after_recipient_cancel')
   assert [json.loads(p.read_text())['count'] for p in state_files]==[1,0] and main_hidden()
   proof_data['nextCommandPrivacy']={'freshActualFrame':True,'freshActualAX':True,'physicalMarkerExact':True,'blackMask':True,'markerAbsentReceiver':True,'independentActionCount':[1,0],'pointerFocusUnchanged':True,'panelStopPeerClosed':True,'draftTransferred':True,'freshScopeRecipientCancel':True,'draftRestored':True,'additionalPosts':0}
   print('DESKTOP_NEXT_COMMAND_NATIVE_PASS '+json.dumps(proof_data['nextCommandPrivacy'],separators=(',',':')),flush=True)
   xd('key','--clearmodifiers','ctrl+shift+space');wait_for(lambda:not launcher_window(),15,'next_strip_not_hidden_after_cancel');assert main_hidden()
  if phase!='openbox-launcher':cleanup(wm);wm=None
 stage='relaunch'
 if phase=='openbox-launcher':stage='openbox_relaunch_under_wm'
 cleanup(app);app=None;start_app();assert paths[0].read_bytes()==persisted and key not in paths[0].read_text();diag();proof_data['relaunch']=True
 if phase=='openbox-launcher':
  assert wm is not None and openbox_ready();no_posts();proof_data['openboxRelaunchUnderWM']=True
 (root/'gui-result.json').write_text(json.dumps(proof_data));print('PUBLISHED_LINUX_FULL_GUI_PASS '+json.dumps(proof_data,separators=(',',':')),flush=True)
except Exception as e:
 print('PUBLISHED_LINUX_GUI_FAILURE '+json.dumps({'phase':phase,'stage':stage,'category':type(e).__name__,'reason':str(e)[:180],'partial':proof_data,'provider_requests':len(calls),'gateway_errors':errors[:4]},separators=(',',':')),flush=True)
 if ui is not None:
  ui.diagnostic(['Assistant','Diagnostics','System check','Engine integrity','Verify','OpenCode sync','Enable synchronization','Connect OpenCode','Desktop control consent','Screen sharing consent','Start task','Stop','Whole-desktop background control is not available on this system. No task can start.'])
 raise
finally:
 for f in fixtures:cleanup(f)
 cleanup(app);cleanup(real_proc);cleanup(wm);server.shutdown();server.server_close()

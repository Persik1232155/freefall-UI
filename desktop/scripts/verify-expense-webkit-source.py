#!/usr/bin/env python3
"""Source-renderer accessibility probe. Real GTK WebKit, synthetic IPC only."""
import json,os,pathlib,re,select,signal,subprocess,sys,time,unicodedata
from gi.repository import Gio,GLib
import verify_native_accessibility as access

HERE=pathlib.Path(__file__).resolve().parent
UI=HERE.parent/'ui'/'index.html'
LOCALE=HERE.parent/'locales'
LANGS={'en':'eng','ru':'rus','de':'deu','id':'ind','fr':'fra','pt-BR':'por','es':'spa','vi':'vie','tr':'tur','it':'ita'}
W,H=1240,810
TITLE='Freefall expense source renderer fixture'
def require_isolated():
 assert os.geteuid()!=0 and os.environ.get('DISPLAY')
 assert {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
 assert all(l.split()[0]=='lo' for l in pathlib.Path('/proc/net/route').read_text().splitlines()[1:] if l.strip())
def mock_script(locale):
 return '''(()=>{
 const locale=LOCALE, calls=[],events={},network=[];let next=0;
 window.fixture={calls,network,emit(name,payload){for(const callback of events[name]||[])callback({payload})}};
 localStorage.setItem('freefall.preferences',JSON.stringify({language:locale,retainHistory:true}));
 for(const name of ['fetch','XMLHttpRequest','WebSocket','EventSource'])if(name in window)window[name]=function(){network.push(name);throw Error('Network forbidden in source renderer fixture')};
 const settings={provider:'ollama',model:'synthetic-vision',baseUrl:'http://localhost:11434/v1',openCodeSync:false};
 window.__TAURI__={core:{invoke:async(name,args={})=>{calls.push({name,args});switch(name){case'provider_catalog':return[{id:'ollama',name:'Ollama',description:'Synthetic',defaultModel:'synthetic-vision',defaultBaseUrl:'http://localhost:11434/v1',auth:'optional',available:true}];case'provider_settings':return settings;case'engine_status':return{available:true,desktopBackgroundAvailable:true,running:false,version:'0.3.1',platform:'linux'};case'opencode_service_status':return{available:false,ready:false};case'preview_opencode_import':return{found:false,profiles:[],warnings:[]};case'start_task':return{runId:++next};case'answer_consent':return{};case'stop_task':return{};default:return{};}}},event:{listen:async(name,cb)=>{(events[name]??=[]).push(cb);return()=>{};},emit:async()=>{}}};
 })();'''.replace('LOCALE',json.dumps(locale),1)
def render(locale):
 import gi
 gi.require_version('Gtk','3.0');gi.require_version('WebKit2','4.1')
 from gi.repository import Gtk,WebKit2
 manager=WebKit2.UserContentManager()
 manager.add_script(WebKit2.UserScript.new(mock_script(locale),WebKit2.UserContentInjectedFrames.TOP_FRAME,WebKit2.UserScriptInjectionTime.START,None,None))
 web=WebKit2.WebView.new_with_user_content_manager(manager);win=Gtk.Window(title=TITLE);win.set_decorated(False);win.set_default_size(W,H);win.add(web)
 resource_attempts=[]
 def resource_started(_web,_resource,request):
  uri=request.get_uri() or ''
  if not uri.startswith(('file:','data:','about:')):resource_attempts.append('nonlocal resource')
 web.connect('resource-load-started',resource_started)
 def loaded(_web,event):
  if event==WebKit2.LoadEvent.FINISHED and web.get_uri()==UI.as_uri():print(json.dumps({'kind':'ready'}),flush=True)
 web.connect('load-changed',loaded)
 def respond(_web,result,kind):
  try:
   obj=web.run_javascript_finish(result).get_js_value()
   data=json.loads(obj.to_string()) if kind=='receipt' else None
   print(json.dumps({'kind':kind,'data':data,'resources':resource_attempts}),flush=True)
  except Exception as e:print(json.dumps({'kind':'error','category':type(e).__name__}),flush=True)
 def receive(_source,condition):
  if condition&(GLib.IO_HUP|GLib.IO_ERR):Gtk.main_quit();return False
  line=sys.stdin.readline()
  if not line:Gtk.main_quit();return False
  try:
   msg=json.loads(line);kind=msg['kind']
   if kind=='event':
    assert msg['name'] in ('freefall:state','freefall:consent','freefall:cost')
    js='window.fixture.emit('+json.dumps(msg['name'])+','+json.dumps(msg['payload'])+'); true;'
   elif kind=='receipt':js='JSON.stringify({calls:window.fixture.calls,network:window.fixture.network})'
   else:raise ValueError('unsupported fixture command')
   web.run_javascript(js,None,respond,'ack' if kind=='event' else 'receipt')
  except Exception as e:print(json.dumps({'kind':'error','category':type(e).__name__}),flush=True)
  return True
 GLib.io_add_watch(sys.stdin.fileno(),GLib.IO_IN|GLib.IO_HUP|GLib.IO_ERR,receive)
 win.connect('destroy',Gtk.main_quit);win.show_all();win.move(0,0);web.load_uri(UI.as_uri());Gtk.main()
def command(*args,**kwargs):return subprocess.run(args,check=True,timeout=25,**kwargs)
def xd(*args):return command('xdotool',*map(str,args),stdout=subprocess.PIPE,text=True).stdout.strip()
def wait(fn,reason,timeout=20):
 until=time.monotonic()+timeout
 while time.monotonic()<until:
  try:
   val=fn()
   if val:return val
  except (subprocess.CalledProcessError,GLib.Error):pass
  time.sleep(.2)
 raise RuntimeError(reason)
def unicode_name(s):return ' '.join(str(s).split())
def norm_ocr(s):return ''.join(c for c in unicodedata.normalize('NFKC',s).casefold() if c.isalnum())
def within(rect,outer):
 x,y,w,h=rect;a,b,c,d=outer;return w>0 and h>0 and a<=x and b<=y and x+w<=a+c and y+h<=b+d
def center(rect):x,y,w,h=rect;return x+w//2,y+h//2
def ocr(rect,lang):
 x,y,w,h=rect;assert within(rect,(0,0,W,H))
 png=subprocess.check_output(['import','-window','root','-crop',f'{w}x{h}+{x}+{y}','+repage','-resize','300%','-colorspace','gray','png:-'],timeout=15)
 value=subprocess.check_output(['tesseract','stdin','stdout','-l',lang,'--psm','6'],input=png,stderr=subprocess.DEVNULL,timeout=15).decode()
 return norm_ocr(value)
def drive(locale):
 labels=json.loads((LOCALE/(locale+'.json')).read_text());lang=LANGS[locale]
 translate=lambda k:labels[k]
 access.norm=unicode_name # exact Unicode Name, not the English-only helper normalization
 root=pathlib.Path(os.environ['FREEFALL_SOURCE_FIXTURE_ROOT']);home=pathlib.Path(os.environ['HOME']);assert home==root/'home'
 profile=home/'data'/locale;profile.mkdir(parents=True,exist_ok=True)
 env={**os.environ,'XDG_DATA_HOME':str(profile),'XDG_CACHE_HOME':str(profile/'cache')}
 p=subprocess.Popen([sys.executable,__file__,'--render',locale],env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1,start_new_session=True)
 def read(kind):
  assert select.select([p.stdout],[],[],25)[0],'renderer_response_timeout'
  response=json.loads(p.stdout.readline());assert response['kind']==kind and not response.get('resources'),response;return response.get('data')
 def emit(name,payload):
  p.stdin.write(json.dumps({'kind':'event','name':name,'payload':payload})+'\n');p.stdin.flush();read('ack')
 def receipt():
  p.stdin.write('{"kind":"receipt"}\n');p.stdin.flush();r=read('receipt');assert not r['network'];return r['calls']
 try:
  read('ready')
  def owned_window():
   ids=xd('search','--onlyvisible','--name','^'+TITLE+'$').split()
   return ids[0] if len(ids)==1 else None
  wid=wait(owned_window,'source_window_unavailable');props=command('xprop','-id',wid,'_NET_WM_PID',stdout=subprocess.PIPE,text=True).stdout;assert re.findall(r'= (\d+)',props)==[str(p.pid)]
  box=dict(re.findall(r'(X|Y|WIDTH|HEIGHT)=(-?\d+)',xd('getwindowgeometry','--shell',wid)));assert tuple(int(box[k]) for k in ('X','Y','WIDTH','HEIGHT'))==(0,0,W,H);xd('windowfocus',wid)
  def hits(names,region=(0,0,W,H),action=False,editable=False):
   result=access.actual_controls(p.pid,names);assert result['owned_access_roots']>0
   return [e for e in result['hits'] if e['label'] in names and e['showing'] and len(e['rect'])==4 and within(e['rect'],region) and (not action or e['enabled'] and 'Action' in e['interfaces'] and e['focusable']) and (not editable or e['enabled'] and (e['editable'] or 'EditableText' in e['interfaces']))]
  def control(label,region=(0,0,W,H),action=False,editable=False):
   def unique():
    rects={tuple(e['rect']) for e in hits([label],region,action,editable)}
    return next(iter(rects)) if len(rects)==1 else None
   return wait(unique,'exact_owned_control_missing:'+label)
  def click(label,region=(0,0,W,H),action=True,editable=False):
   x,y=center(control(label,region,action,editable));xd('mousemove',x,y,'click',1)
  def evidence(stage,value,prompt=None):
   names=[translate('Task cost (USD)'),translate('Session cost (USD)'),value];region=(235,90,1005,660)
   def observable():
    a=access.actual_visible_text(p.pid,names+([prompt] if prompt else []),region,exact=True)
    if not a['owned_access_roots'] or not all(a['matches'].values()):return None
    h=hits(names,region);g=[]
    for name in names[:2]:
     rects={tuple(e['rect']) for e in h if e['label']==name}
     if len(rects)!=1:return None
     g.append(next(iter(rects)))
    values={tuple(e['rect']) for e in h if e['label']==value}
    if g[0]==g[1] or len(values)!=2:return None
    pairs=[]
    for group in g:
     inner=[r for r in values if within(r,group)]
     if len(inner)!=1:return None
     pairs+=inner
    if len(set(pairs))!=2:return None
    return g,pairs
   groups,values=wait(observable,'source_owned_cost_groups_missing:'+stage,30)
   for i,group in enumerate(groups):
    text=ocr(group,lang);assert norm_ocr(names[i]) in text and norm_ocr(value) in text,'source_group_OCR_mismatch:'+stage
   print('SOURCE_WEBKIT_COST_AX_PASS '+json.dumps({'locale':locale,'stage':stage,'ownedGroupRects':groups,'distinctValueRects':values,'exactUnicodeNames':True,'independentOCR':True},separators=(',',':')),flush=True)
  def start(run):
   prompt='Synthetic expense task '+str(run)
   click(translate('Your task'),action=False,editable=True);xd('key','--clearmodifiers','ctrl+a');xd('type','--clearmodifiers',prompt);xd('key','--clearmodifiers','ctrl+Return')
   click(translate('Start task'),(380,90,480,660));wait(lambda:len([c for c in receipt() if c['name']=='start_task'])==run,'synthetic_start_missing');return prompt
  def consent(run,challenge,accepted,number):
   emit('freefall:consent',{'runId':run,'challengeId':challenge,'question':'Synthetic local fixture disclosure'})
   label=translate('Allow desktop control' if challenge=='desktop-background-v1' else 'Allow this recipient') if accepted else translate('Cancel')
   click(label,(380,90,480,660))
   def answered():
    found=[c for c in receipt() if c['name']=='answer_consent'];return found if len(found)==number else None
   calls=wait(answered,'synthetic_consent_missing')
   assert calls[-1]['args']=={'runId':run,'accepted':accepted,'challengeId':challenge}
  unknown=translate('Cost unavailable');wait(lambda:receipt() and access.actual_visible_text(p.pid,[translate('Assistant')],(0,0,W,H))['matches'][translate('Assistant')],'source_renderer_not_ready')
  evidence('initial',unknown)
  first=start(1);consent(1,'desktop-background-v1',True,1);consent(1,'freefall-core-v1',False,2);emit('freefall:state',{'runId':1,'status':'stopped','exitCode':130});evidence('recipient_refusal',unknown,first)
  click(translate('New task'),(0,0,244,H));evidence('new_task',unknown)
  second=start(2);consent(2,'desktop-background-v1',True,3);consent(2,'freefall-core-v1',True,4);emit('freefall:state',{'runId':2,'status':'running'})
  pending={'seq':1,'reported':0,'estimated':0,'unknown':0,'pending':1,'reportedNano':0,'estimatedNano':0}
  emit('freefall:cost',{'runId':2,'snapshot':pending});evidence('pending',translate('Awaiting cost data'),second)
  unpriced={'seq':2,'reported':0,'estimated':0,'unknown':1,'pending':0,'reportedNano':0,'estimatedNano':0}
  emit('freefall:cost',{'runId':2,'snapshot':unpriced});emit('freefall:state',{'runId':2,'status':'exited','exitCode':0,'expense':{'snapshot':unpriced,'stdoutDrained':True}});evidence('unpriced_terminal',unknown,second)
  calls=receipt();assert len([c for c in calls if c['name']=='start_task'])==2 and len([c for c in calls if c['name']=='answer_consent'])==4
  print('SOURCE_WEBKIT_EXPENSE_LOCALE_PASS '+json.dumps({'locale':locale,'actualWebKitGTK':True,'nativeAX':True,'actualRootOCR':True,'syntheticStarts':2,'syntheticConsents':4,'providerNetworkAttempts':0},separators=(',',':')),flush=True)
 finally:
  if p.poll() is None:
   os.killpg(p.pid,signal.SIGTERM)
   try:p.wait(5)
   except subprocess.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);p.wait(5)
if __name__=='__main__':
 require_isolated()
 if len(sys.argv)==3 and sys.argv[1]=='--render':assert sys.argv[2] in LANGS;render(sys.argv[2])
 else:
  assert len(sys.argv)==2 and sys.argv[1]=='--all'
  session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
  session.call_sync('org.a11y.Bus','/org/a11y/bus','org.freedesktop.DBus.Properties','Set',GLib.Variant('(ssv)',('org.a11y.Status','IsEnabled',GLib.Variant('b',True))),None,Gio.DBusCallFlags.NONE,4000,None)
  for loc in LANGS:drive(loc)
  print('SOURCE_WEBKIT_EXPENSE_ALL10_PASS',flush=True)

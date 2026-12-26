import ast,base64,binascii,contextlib,http.server,io,json,os,pathlib,re,select,socket,tempfile,threading,time,urllib.request,urllib.error
from unittest.mock import patch
from verify_qa_consent import CASE,APPROVAL,ordinary_cases,publish_approval,clear_approval,await_approval
from verify_qa_batch import complete_image
from verify_qwen35_channel import ChannelAudit,request_channels

class Tracker:
    seen={'brain':{(123,1)},'client':{(124,2)}}
    def poll(self):return {'observed_both':True,'live_brain':True,'live_client':True}
key='synthetic-http-gate-test-key';model='synthetic-http-vision'
calls=[]
class Stub(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a):pass
    def do_GET(self):
        assert self.path=='/v1/models' and self.headers.get('Authorization')=='Bearer '+key
        calls.append('GET');self.send_response(200);self.send_header('Content-Type','application/json');self.end_headers();self.wfile.write(json.dumps({'data':[{'id':model}]}).encode())
    def do_POST(self):
        assert self.path=='/v1/chat/completions' and self.headers.get('Authorization')=='Bearer '+key
        body=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        assert body['model']==model and body['stream'] is True
        calls.append('POST');self.send_response(200);self.send_header('Content-Type','text/event-stream');self.end_headers()
        chunk=json.dumps({'choices':[{'delta':{'content':'say "synthetic stub"'}}]}).encode()
        self.wfile.write(b'data: '+chunk+b'\n\ndata: [DONE]\n\n');self.wfile.flush()
def launch(handler):
    server=http.server.ThreadingHTTPServer(('127.0.0.1',0),handler)
    thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
    return server,thread
def stop(server,thread):
    server.shutdown();server.server_close();thread.join(2)
def owner_file(path,data):
    path.write_text(data);path.chmod(0o600)
tree=ast.parse(pathlib.Path(__file__).with_name('verify-real-server.py').read_text())
names={'case_id','record','event','next_request','temporal_policy','peer_closed','hold_actual_chunk','has_actual_image','turn_metadata','proposed_verbs','AuditProxy'}
nodes=[n for n in tree.body if isinstance(n,(ast.FunctionDef,ast.ClassDef)) and n.name in names]
assert len(nodes)==len(names)
code=compile(ast.Module(body=nodes,type_ignores=[]),'exact-test-audit-proxy','exec')
umask=os.umask(0o077)
stub=None;proxy=None
try:
    with tempfile.TemporaryDirectory(prefix='freefall-managed-') as name:
        verify_root=pathlib.Path(name).resolve();home=verify_root/'home';home.mkdir(mode=0o700)
        with patch.dict(os.environ,{'FREEFALL_VERIFY_ROOT':str(verify_root),'HOME':str(home),'FREEFALL_QA_CASES':'LLM-210','FREEFALL_QA_ROUTE':'R5'}):
            stub,st=launch(Stub)
            url='http://127.0.0.1:'+str(stub.server_address[1]);op=urllib.request.build_opener(urllib.request.ProxyHandler({}))
            ns={**globals(),'nonthinking':True,'verify_root':verify_root,'ordinary':ordinary_cases(os.environ['FREEFALL_QA_CASES']),'ordinary_requested':True,'url':url,'op':op,'marker':verify_root/CASE,'receipt_path':verify_root/'receipts.jsonl','events_path':verify_root/'events.jsonl','temporal_control':verify_root/'temporal.json','receipt_lock':threading.Lock(),'event_seq':0,'request_counts':{},'receipts':[]}
            exec(code,ns);proxy,pt=launch(ns['AuditProxy'])
            dest='http://127.0.0.1:'+str(proxy.server_address[1]);case='LLM-210';owner_file(verify_root/CASE,case)
            image='iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a0uUAAAAASUVORK5CYII='
            payload=json.dumps({'model':model,'stream':True,'messages':[{'role':'user','content':[{'type':'text','text':'Synthetic screenshot fixture'},{'type':'image_url','image_url':{'url':'data:image/png;base64,'+image}}]}]}).encode()
            def post(expect,body=payload):
                req=urllib.request.Request(dest+'/v1/chat/completions',data=body,headers={'Authorization':'Bearer '+key,'Content-Type':'application/json'})
                try:
                    with op.open(req,timeout=10) as res:status=res.status;body=res.read()
                except urllib.error.HTTPError as e:status=e.code;body=e.read()
                assert status==expect,(status,expect)
                return body
            with op.open(urllib.request.Request(dest+'/v1/models',headers={'Authorization':'Bearer '+key}),timeout=2) as r:assert json.load(r)['data'][0]['id']==model
            assert calls==['GET']
            post(403);assert calls==['GET']
            owner_file(verify_root/CASE,'LLM-006');post(403);assert calls==['GET'];owner_file(verify_root/CASE,case)
            publish_approval(verify_root,case,Tracker());old=verify_root/'old-case';(verify_root/CASE).rename(old);owner_file(verify_root/CASE,case);post(403);assert calls==['GET'];clear_approval(verify_root)
            errors=[]
            def later():
                time.sleep(.15)
                try:publish_approval(verify_root,case,Tracker())
                except BaseException as e:errors.append(e)
            t=threading.Thread(target=later);t.start();assert b'data: [DONE]' in post(200);t.join();assert not errors
            assert calls==['GET','POST'] and len(ns['receipts'])==1 and complete_image(ns['receipts'][0])
            event_rows=[json.loads(line) for line in (verify_root/'events.jsonl').read_text().splitlines()]
            assert [r['event'] for r in event_rows]==['ordinary_fresh_screen_approval','request_start','provider_completed','request_closed']
            assert event_rows[0]['ns']<=event_rows[1]['ns'] and event_rows[0]['case']==case
            assert ns['receipts'][0]['request_enable_thinking']=='absent' and ns['receipts'][0]['reasoning_chunks']==0
            bad=json.loads(payload);bad['chat_template_kwargs']={'enable_thinking':True};post(400,json.dumps(bad).encode());assert calls==['GET','POST']
            good=json.loads(payload);good['chat_template_kwargs']={'enable_thinking':False};post(200,json.dumps(good).encode());assert calls==['GET','POST','POST'] and ns['receipts'][1]['request_enable_thinking']=='false'
            clear_approval(verify_root);post(403);assert calls==['GET','POST','POST']
finally:
    if proxy is not None:stop(proxy,pt)
    if stub is not None:stop(stub,st)
    os.umask(umask)
print('PASS: actual loopback HTTP AuditProxy to isolated stub: models GET permitted; missing, wrong-case, stale and cleared screen marker caused 403 and zero upstream model POSTs; one exact current delayed approval forwarded entire SSE; not an LLM test')

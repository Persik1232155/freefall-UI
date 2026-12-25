import os,sys,subprocess,socket,urllib.request,urllib.error,json,time,secrets,pathlib,http.server,threading,re
root=pathlib.Path(os.environ['FREEFALL_VISION_ASSETS'])
verify_root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT'])
marker=verify_root/'qa-case-id.txt';receipt_path=verify_root/'actual-model-receipts.jsonl'
receipt_lock=threading.Lock()
def case_id():
    try:value=marker.read_text().strip()
    except OSError:return 'SMOKE'
    return value if re.fullmatch(r'LLM-\d{3}',value) else 'SMOKE'
def record(receipt):
    with receipt_lock:
        fd=os.open(receipt_path,os.O_WRONLY|os.O_CREAT|os.O_APPEND,0o600)
        with os.fdopen(fd,'a') as f:f.write(json.dumps(receipt,separators=(',',':'))+'\n')
def proposed_verbs(text):
    text=re.sub(r'<think>.*?</think>','',text,flags=re.S|re.I)
    if '<think>' in text.lower():text=text[:text.lower().index('<think>')]
    allowed={'move','click','double','drag','scroll','type','press','hold','release','wait','inspect','say','done','note','point','open','el_press','el_type','el_focus','focus','point_at','circle','arrow','highlight','copy'}
    out=[]
    for line in text.splitlines():
        m=re.match(r'^\s*([a-z_]+)\b(?:\s+#(\d{1,6})\b)?',line,re.I)
        if m and m[1].lower() in allowed:out.append({'verb':m[1].lower(),'element_id':int(m[2]) if m[2] else None})
    return out[:128]
keyfile=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT'])/'vision-test-key'
fd=os.open(keyfile,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
with os.fdopen(fd,'w') as f:f.write(secrets.token_urlsafe(32))
key=keyfile.read_text()
s=socket.socket();s.bind(('127.0.0.1',0));port=s.getsockname()[1];s.close()
url=f'http://127.0.0.1:{port}'
model='qwen3-vl-2b-instruct'
runtime=root/'llama-b10688'
cmd=[str(runtime/'llama-server'),'-m',str(root/'Qwen3VL-2B-Instruct-Q4_K_M.gguf'),'--mmproj',str(root/'mmproj-Qwen3VL-2B-Instruct-Q8_0.gguf'),'--alias',model,'--host','127.0.0.1','--port',str(port),'--api-key-file',str(keyfile),'--offline','--no-webui','--no-agent','--no-webui-mcp-proxy','--log-disable','-c','8192','-np','1','-t','4','-tb','4','-ngl','0','--no-mmproj-offload','--image-max-tokens','1024']
proc=subprocess.Popen(cmd,env={'PATH':'/usr/bin:/bin','HOME':os.environ['HOME'],'LD_LIBRARY_PATH':str(runtime)},cwd=root,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
op=urllib.request.build_opener(urllib.request.ProxyHandler({}))
receipts=[]
proxy=None
class AuditProxy(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a):pass
    def relay(self,method,raw=None):
        if self.headers.get('Authorization')!='Bearer '+key:
            self.send_error(401);return
        if self.path not in ('/v1/models','/v1/chat/completions'):
            self.send_error(404);return
        is_model=method=='POST' and self.path=='/v1/chat/completions'
        if is_model:
            try:
                payload=json.loads(raw);messages=payload['messages']
                image=any('data:image/' in json.dumps(m) for m in messages)
                tools=len(payload.get('tools') or [])
                if not (payload['model']==model and image and tools==0 and payload.get('stream') is True):
                    raise ValueError('invalid synthetic inference shape')
            except Exception:
                self.send_error(400,'Expected actual image model request');return
        receipt=None;started=time.monotonic();case=case_id();generated=''
        try:
            headers={'Authorization':'Bearer '+key}
            if raw is not None:headers['Content-Type']='application/json'
            with op.open(urllib.request.Request(url+self.path,data=raw,headers=headers,method=method),timeout=300) as response:
                self.send_response(response.status)
                self.send_header('Content-Type',response.headers.get('Content-Type','application/json'))
                self.end_headers()
                if is_model:
                    receipt={'case':case,'status':response.status,'image':image,'tools':tools,'done':False,'first_byte_ms':None,'elapsed_ms':None,'sse_chunks':0}
                    receipts.append(receipt)
                for chunk in response:
                    if receipt is not None:
                        if receipt['first_byte_ms'] is None:receipt['first_byte_ms']=round((time.monotonic()-started)*1000)
                        if chunk.startswith(b'data: '):
                            receipt['sse_chunks']+=1
                            payload=chunk[6:].strip()
                            if payload==b'[DONE]':receipt['done']=True
                            else:
                                try:
                                    obj=json.loads(payload)
                                    for choice in obj.get('choices',[]):
                                        part=choice.get('delta',{}).get('content')
                                        if isinstance(part,str):generated=(generated+part)[:65536]
                                    for keyname in ('timings','usage'):
                                        vals=obj.get(keyname)
                                        if isinstance(vals,dict):
                                            safe={k:v for k,v in vals.items() if k in ('prompt_n','prompt_ms','predicted_n','predicted_ms','prompt_per_second','predicted_per_second','prompt_tokens','completion_tokens','total_tokens') and isinstance(v,(int,float)) and not isinstance(v,bool)}
                                            if safe:receipt.setdefault(keyname,{}).update(safe)
                                except Exception:pass
                    self.wfile.write(chunk);self.wfile.flush()
        except urllib.error.HTTPError as e:
            if is_model:
                receipt={'case':case,'status':e.code,'image':image,'tools':tools,'done':False};receipts.append(receipt)
            self.send_error(e.code,'Local actual model returned an error')
        except (BrokenPipeError,ConnectionResetError):
            return
        except Exception:
            self.send_error(502,'Local actual model request failed')
        finally:
            if receipt is not None:
                receipt['elapsed_ms']=round((time.monotonic()-started)*1000);receipt['model_proposed_verbs']=proposed_verbs(generated);record(receipt)
    def do_GET(self):self.relay('GET')
    def do_POST(self):
        try:
            n=int(self.headers.get('Content-Length','0'))
            if not 0<n<=16*1024*1024:raise ValueError()
            raw=self.rfile.read(n)
        except Exception:
            self.send_error(400);return
        self.relay('POST',raw)
try:
    for _ in range(120):
        if proc.poll() is not None:raise RuntimeError('offline model server exited')
        try:
            r=op.open(urllib.request.Request(url+'/v1/models',headers={'Authorization':'Bearer '+key}),timeout=2)
            assert json.load(r)['data'][0]['id']==model
            break
        except Exception:time.sleep(1)
    else:raise RuntimeError('offline vision server unavailable')
    try:op.open(url+'/v1/models',timeout=2);raise RuntimeError('unauthorized access accepted')
    except urllib.error.HTTPError as e:assert e.code==401
    print('Official local vision server ready; unauthenticated request rejected',flush=True)
    proxy=http.server.ThreadingHTTPServer(('127.0.0.1',0),AuditProxy)
    thread=threading.Thread(target=proxy.serve_forever,daemon=True);thread.start()
    proxy_url='http://127.0.0.1:'+str(proxy.server_address[1])+'/v1'
    try:
        subprocess.run(sys.argv[1:],env={**os.environ,'FREEFALL_VISION_BASE_URL':proxy_url,'FREEFALL_VISION_KEY_FILE':str(keyfile),'FREEFALL_VISION_MODEL':model},check=True,timeout=420 if not os.environ.get('FREEFALL_QA_CASES') else min(10800,max(300,int(os.environ.get('FREEFALL_QA_MAX_SECONDS','10800'))))+120)
    finally:
        print('Actual local model request receipts (no content): '+repr(receipts),flush=True)
    assert any(r['status']==200 and r['image'] and r['tools']==0 and r['done'] for r in receipts),'No completed actual model SSE image request observed'
finally:
    if proxy:proxy.shutdown();proxy.server_close()
    proc.terminate()
    try:proc.wait(8)
    except subprocess.TimeoutExpired:proc.kill();proc.wait()
    keyfile.unlink(missing_ok=True)

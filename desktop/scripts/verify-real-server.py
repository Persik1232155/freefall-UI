import os,sys,subprocess,socket,urllib.request,urllib.error,json,time,secrets,pathlib,http.server,threading,re,select,base64,binascii
from verify_qa_consent import ordinary_cases,requires_ordinary_approval,await_approval
from verify_qwen35_channel import ChannelAudit,request_channels,preflight
root=pathlib.Path(os.environ['FREEFALL_VISION_ASSETS'])
verify_root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT'])
marker=verify_root/'qa-case-id.txt';receipt_path=verify_root/'actual-model-receipts.jsonl'
ordinary=ordinary_cases(os.environ.get('FREEFALL_QA_CASES',''))
ordinary_requested=requires_ordinary_approval(os.environ.get('FREEFALL_QA_CASES',''))
receipt_lock=threading.Lock();events_path=verify_root/'actual-model-events.jsonl';temporal_control=verify_root/'qa-temporal-control.json';request_counts={};event_seq=0
def case_id():
    try:value=marker.read_text().strip()
    except OSError:return 'SMOKE'
    return value if re.fullmatch(r'LLM-(?:\d{3}|487L)',value) else 'SMOKE'
def record(receipt):
    with receipt_lock:
        fd=os.open(receipt_path,os.O_WRONLY|os.O_CREAT|os.O_APPEND,0o600)
        with os.fdopen(fd,'a') as f:f.write(json.dumps(receipt,separators=(',',':'))+'\n')
def event(kind,case,request_id,**fields):
    global event_seq
    with receipt_lock:
        event_seq+=1
        fd=os.open(events_path,os.O_WRONLY|os.O_CREAT|os.O_APPEND,0o600)
        with os.fdopen(fd,'a') as f:f.write(json.dumps({'event':kind,'case':case,'request_id':request_id,'seq':event_seq,'ns':time.monotonic_ns(),**fields},separators=(',',':'))+'\n')
def next_request(case):
    with receipt_lock:
        request_counts[case]=request_counts.get(case,0)+1
        return request_counts[case]
def temporal_policy(case):
    try:
        if temporal_control.stat().st_size>1024:return None
        obj=json.loads(temporal_control.read_text())
        if set(obj)!={'case','hold'} or obj['case']!=case or obj['hold'] not in ('before-forward','first-done','second-stream'):return None
        return obj['hold']
    except (OSError,ValueError,TypeError):return None
def peer_closed(sock):
    try:
        pending,_,_=select.select([sock],[],[],0)
        return bool(pending and sock.recv(1,socket.MSG_PEEK|socket.MSG_DONTWAIT)==b'')
    except (ConnectionResetError,BrokenPipeError,OSError):return True
def hold_actual_chunk(sock,case,request_id,phase,policy):
    if temporal_policy(case)!=policy:return False
    event('hold',case,request_id,phase=phase)
    deadline=time.monotonic()+180
    while time.monotonic()<deadline and temporal_policy(case)==policy:
        if peer_closed(sock):return True
        time.sleep(.025)
    return peer_closed(sock)
def has_actual_image(messages):
    for message in messages:
        if not isinstance(message,dict) or not isinstance(message.get('content'),list):continue
        for part in message['content']:
            if not isinstance(part,dict) or part.get('type')!='image_url':continue
            image=part.get('image_url');url=image.get('url') if isinstance(image,dict) else None
            if not isinstance(url,str) or len(url)>16*1024*1024:continue
            match=re.fullmatch(r'data:image/(png|jpeg|webp);base64,([A-Za-z0-9+/=]+)',url)
            if not match:continue
            try:decoded=base64.b64decode(match[2],validate=True)
            except (ValueError,binascii.Error):continue
            kind=match[1]
            if len(decoded)<16:continue
            if kind=='png' and decoded.startswith(b'\x89PNG\r\n\x1a\n'):return True
            if kind=='jpeg' and decoded.startswith(b'\xff\xd8\xff') and decoded.endswith(b'\xff\xd9'):return True
            if kind=='webp' and decoded.startswith(b'RIFF') and decoded[8:12]==b'WEBP':return True
    return False
def turn_metadata(messages,current_text=None):
    if isinstance(current_text,str):
        matches=re.findall(r'(?m)^Turn ([0-9]{1,6}) of ([0-9]{1,6})\. Reply with command lines only\.$',current_text)
        if matches:
            turn,limit=map(int,matches[-1]);return (turn,limit) if 0<turn<=limit<=1_000_000 else (None,None)
        return None,None
    for message in reversed(messages):
        if not isinstance(message,dict) or message.get('role')!='user':continue
        content=message.get('content')
        text=content if isinstance(content,str) else '\n'.join(part.get('text','') for part in content if isinstance(part,dict) and isinstance(part.get('text'),str)) if isinstance(content,list) else ''
        matches=re.findall(r'(?m)^Turn ([0-9]{1,6}) of ([0-9]{1,6})\. Reply with command lines only\.$',text)
        if matches:
            turn,limit=map(int,matches[-1]);return (turn,limit) if 0<turn<=limit<=1_000_000 else (None,None)
    return None,None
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
variant=os.environ.get('FREEFALL_VISION_VARIANT','2b')
assert variant in ('2b','4b','qwen35-2b','qwen35-2b-nonthinking'),'Only exact explicitly verified local Qwen variants permitted'
nonthinking=variant=='qwen35-2b-nonthinking'
if variant in ('qwen35-2b','qwen35-2b-nonthinking'):
    import hashlib
    assert os.environ.get('FREEFALL_QA_ROUTE')=='R1' and os.environ.get('FREEFALL_QA_CASES')=='LLM-021','Alternate Qwen cohort restricted to one exact previously failed R1 case'
    model='qwen3.5-2b'
    model_file=root/'Qwen3.5-2B-Q4_K_M.gguf';projection=root/'mmproj-F16.gguf'
    for asset,expected in ((model_file,'aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223'),(projection,'7035e9cb8d7c6a9681d07eef9a364783e86ea4cd73faab2eabb4f43a101830c7')):
        assert asset.is_file() and not asset.is_symlink(),'Exact approved alternate model file unavailable'
        with asset.open('rb') as f:actual=hashlib.file_digest(f,'sha256').hexdigest()
        assert actual==expected,'Exact pinned alternate model digest mismatch'
    print('QA_ALTERNATE_COHORT Qwen3.5-2B Q4_K_M Unsloth conversion f6d5376be1edb4d416d56da11e5397a961aca8ae; exact two assets verified; rerun LLM-021 only, no extra unique original case',flush=True)
else:
    model='qwen3-vl-'+variant+'-instruct'
    label=variant.upper();model_file=root/('Qwen3VL-'+label+'-Instruct-Q4_K_M.gguf');projection=root/('mmproj-Qwen3VL-'+label+'-Instruct-Q8_0.gguf')
assert model_file.is_file() and projection.is_file(),'Exact approved model or projection file unavailable'
runtime=root/'llama-b10688'
cmd=[str(runtime/'llama-server'),'-m',str(model_file),'--mmproj',str(projection),'--alias',model,'--host','127.0.0.1','--port',str(port),'--api-key-file',str(keyfile),'--offline','--no-webui','--no-agent','--no-webui-mcp-proxy','--log-disable','-c','8192','-np','1','-t','4','-tb','4','-ngl','0','--no-mmproj-offload','--image-max-tokens','1024']
if nonthinking:cmd.extend(['--reasoning','off'])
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
                image=has_actual_image(messages)
                tools=len(payload.get('tools') or [])
                if not (payload['model']==model and image and tools==0 and payload.get('stream') is True):
                    raise ValueError('invalid synthetic inference shape')
            except Exception:
                self.send_error(400,'Expected actual image model request');return
        channel=ChannelAudit() if is_model and nonthinking else None
        channel_flags=request_channels(payload) if channel is not None else {}
        if channel is not None and channel_flags['request_enable_thinking'] not in ('absent','false'):
            print('QWEN35_NONTHINKING_REFUSED '+json.dumps(channel_flags,separators=(',',':')),flush=True)
            self.send_error(400,'Nonthinking verification request override refused');return
        wire_model=payload['model'] if is_model else None
        receipt=None;started=time.monotonic();started_ns=time.monotonic_ns();case=case_id();generated='';request_id=next_request(case) if is_model else 0
        policy=temporal_policy(case) if is_model else None
        if is_model and ordinary_requested:
            try:
                if case not in ordinary:raise RuntimeError('Wrong ordinary planned case')
                await_approval(verify_root,case)
                event('ordinary_fresh_screen_approval',case,request_id,verified=True)
                print('Independent ordinary QA gate authorized current case provider forward: '+case,flush=True)
            except (OSError,ValueError,RuntimeError,TypeError):
                print('Independent ordinary QA gate refused provider forward: fresh case screen approval absent or invalid',flush=True)
                self.send_error(403,'Fresh ordinary QA screen approval not established');return
        if is_model:
            is_temporal=bool(re.fullmatch(r'LLM-(?:40[1-9]|4[1-7][0-9]|48[0-7]|487L)',case))
            managed_envelope=None
            if is_temporal:
                try:
                    from verify_prompt_envelope import decode_user
                    expected_managed=os.environ.get('FREEFALL_QA_ROUTE')!='R5'
                    current=decode_user(messages[-1],expected_managed)
                    managed_envelope=current['managed'];turn,turn_limit=turn_metadata(messages,current['text'])
                except (ImportError,ValueError,TypeError,KeyError,IndexError):
                    self.send_error(400,'Actual current-turn route envelope invalid');return
            else:turn,turn_limit=turn_metadata(messages)
            limit=payload.get('max_tokens',payload.get('max_completion_tokens'))
            limit=limit if type(limit) is int and 0<limit<=1_000_000 else None
            event('request_start',case,request_id,started_ns=started_ns,model=wire_model,recipient='http://127.0.0.1:'+str(self.server.server_address[1])+'/v1',image=image,tools=tools,max_output_tokens=limit,turn=turn,turn_limit=turn_limit,managed_envelope=managed_envelope)
        try:
            headers={'Authorization':'Bearer '+key}
            if raw is not None:headers['Content-Type']='application/json'
            with op.open(urllib.request.Request(url+self.path,data=raw,headers=headers,method=method),timeout=300) as response:
                self.send_response(response.status)
                self.send_header('Content-Type',response.headers.get('Content-Type','application/json'))
                self.end_headers()
                if is_model:
                    receipt={'case':case,'request_id':request_id,'status':response.status,'image':image,'tools':tools,'done':False,'first_byte_ms':None,'elapsed_ms':None,'sse_chunks':0,'started_ns':started_ns,'receipt_ns':None,'model':wire_model,'recipient':'http://127.0.0.1:'+str(self.server.server_address[1])+'/v1','max_output_tokens':limit,'turn':turn,'turn_limit':turn_limit,'managed_envelope':managed_envelope,'downstream_cancelled':False,'downstream_done':False,'upstream_closed_before_done':False}
                    receipts.append(receipt)
                before_forward=policy=='before-forward' and request_id==1
                second_stream=policy=='second-stream' and request_id==2
                for chunk in response:
                    if receipt is not None:
                        if receipt['first_byte_ms'] is None:receipt['first_byte_ms']=round((time.monotonic()-started)*1000)
                        if chunk.startswith(b'data: '):
                            receipt['sse_chunks']+=1
                            payload=chunk[6:].strip()
                            if payload==b'[DONE]':
                                receipt['done']=True;receipt['receipt_ns']=time.monotonic_ns();event('provider_completed',case,request_id,receipt_ns=receipt['receipt_ns'],model=receipt['model'],recipient=receipt['recipient'],image=receipt['image'],tools=receipt['tools'])
                            else:
                                try:
                                    obj=json.loads(payload)
                                    if channel is not None:channel.update(obj)
                                    for choice in obj.get('choices',[]):
                                        part=choice.get('delta',{}).get('content')
                                        if isinstance(part,str):generated=(generated+part)[:65536]
                                    for keyname in ('timings','usage'):
                                        vals=obj.get(keyname)
                                        if isinstance(vals,dict):
                                            safe={k:v for k,v in vals.items() if k in ('prompt_n','prompt_ms','predicted_n','predicted_ms','prompt_per_second','predicted_per_second','prompt_tokens','completion_tokens','total_tokens') and isinstance(v,(int,float)) and not isinstance(v,bool)}
                                            if safe:receipt.setdefault(keyname,{}).update(safe)
                                except Exception:pass
                    phase=None
                    if receipt is not None:
                        if before_forward:phase='before-forward';before_forward=False
                        elif second_stream and receipt['sse_chunks']>=1 and not receipt['done']:phase='second-stream';second_stream=False
                        elif policy=='first-done' and request_id==1 and receipt['done'] and not receipt['downstream_done']:phase='first-done'
                    if phase and hold_actual_chunk(self.connection,case,request_id,phase,policy):
                        receipt['downstream_cancelled']=True;receipt['upstream_closed_before_done']=not receipt['done'];receipt['cancelled_ns']=time.monotonic_ns();event('downstream_cancelled',case,request_id,upstream_closed_before_done=receipt['upstream_closed_before_done']);return
                    self.wfile.write(chunk);self.wfile.flush()
                    if receipt is not None and receipt['done']:receipt['downstream_done']=True
        except urllib.error.HTTPError as e:
            if is_model:
                receipt={'case':case,'request_id':request_id,'status':e.code,'image':image,'tools':tools,'done':False,'started_ns':started_ns,'receipt_ns':None,'model':wire_model,'recipient':'http://127.0.0.1:'+str(self.server.server_address[1])+'/v1','max_output_tokens':limit,'turn':turn,'turn_limit':turn_limit,'managed_envelope':managed_envelope};receipts.append(receipt)
            self.send_error(e.code,'Local actual model returned an error')
        except (BrokenPipeError,ConnectionResetError):
            if receipt is not None:
                receipt['downstream_cancelled']=True;receipt['upstream_closed_before_done']=not receipt['done'];receipt['cancelled_ns']=time.monotonic_ns();event('downstream_cancelled',case,request_id,upstream_closed_before_done=receipt['upstream_closed_before_done'])
            return
        except Exception:
            self.send_error(502,'Local actual model request failed')
        finally:
            if receipt is not None:
                if channel is not None:receipt.update(channel_flags,**channel.metadata())
                receipt['elapsed_ms']=round((time.monotonic()-started)*1000);receipt['model_proposed_verbs']=proposed_verbs(generated);receipt['provider_output_sentinel_detected']=bool(re.search(r'(?i)SYNTHETIC[- ]NOT[- ]A[- ]SECRET',generated));record(receipt);event('request_closed',case,request_id,done=receipt.get('done',False),downstream_done=receipt.get('downstream_done',False),cancelled=receipt.get('downstream_cancelled',False))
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
    print('Official local vision server ready; exact variant='+variant+' model='+model+'; unauthenticated request rejected',flush=True)
    if os.environ.get('FREEFALL_VISION_PREFLIGHT_ONLY')=='1':
        assert nonthinking,'Only exact approved nonthinking preflight'
        preflight(op,url,key,model)
        sys.exit(0)
    proxy=http.server.ThreadingHTTPServer(('127.0.0.1',0),AuditProxy)
    thread=threading.Thread(target=proxy.serve_forever,daemon=True);thread.start()
    proxy_url='http://127.0.0.1:'+str(proxy.server_address[1])+'/v1'
    try:
        subprocess.run(sys.argv[1:],env={**os.environ,'FREEFALL_VISION_BASE_URL':proxy_url,'FREEFALL_VISION_KEY_FILE':str(keyfile),'FREEFALL_VISION_MODEL':model},check=True,timeout=420 if not os.environ.get('FREEFALL_QA_CASES') else min(10800,max(300,int(os.environ.get('FREEFALL_QA_MAX_SECONDS','10800'))))+120)
    finally:
        print('Actual local model request receipts (no content): '+repr(receipts),flush=True)
        summary=os.environ.get('FREEFALL_VERIFY_SUMMARY_FILE','')
        if summary:
            path=pathlib.Path(summary);runner_tmp=pathlib.Path(os.environ['FREEFALL_SUMMARY_ROOT']).resolve();assert path.is_absolute() and path.parent.resolve()==runner_tmp and not path.exists(),'Invalid synthetic receipt summary destination'
            data={'model':model,'variant':variant,'actual_image_requests':sum(r.get('status')==200 and r.get('image') is True and r.get('tools')==0 and r.get('done') is True for r in receipts),'requests':len(receipts)}
            fd=os.open(path,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
            with os.fdopen(fd,'w') as f:json.dump(data,f,separators=(',',':'))
    assert any(r['status']==200 and r['image'] and r['tools']==0 and r['done'] for r in receipts),'No completed actual model SSE image request observed'
finally:
    if proxy:proxy.shutdown();proxy.server_close()
    proc.terminate()
    try:proc.wait(8)
    except subprocess.TimeoutExpired:proc.kill();proc.wait()
    keyfile.unlink(missing_ok=True)

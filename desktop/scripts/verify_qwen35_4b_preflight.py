import base64,hashlib,http.client,json,os,pathlib,re,secrets,socket,struct,subprocess,sys,time,urllib.request,urllib.error,zlib
from verify_qwen35_channel import ChannelAudit,request_channels

MODEL='qwen3.5-4b'
PINS={'Qwen3.5-4B-Q4_K_M.gguf':'00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4','mmproj-F16.gguf':'cd88edcf8d031894960bb0c9c5b9b7e1fea6ebee02b9f7ce925a00d12891f864','llama.tar.gz':'138e6de69f8ef6ce8383e4f7b36911084c0d6014b0a5b9ad6a3c6b1c59b86247'}
FONT={
'A':['01110','10001','10001','11111','10001','10001','10001'],
'C':['01111','10000','10000','10000','10000','10000','01111'],
'D':['11110','10001','10001','10001','10001','10001','11110'],
'E':['11111','10000','10000','11110','10000','10000','11111'],
'F':['11111','10000','10000','11110','10000','10000','10000'],
'H':['10001','10001','10001','11111','10001','10001','10001'],
'I':['11111','00100','00100','00100','00100','00100','11111'],
'L':['10000','10000','10000','10000','10000','10000','11111'],
'M':['10001','11011','10101','10101','10001','10001','10001'],
'N':['10001','11001','10101','10011','10001','10001','10001'],
'O':['01110','10001','10001','10001','10001','10001','01110'],
'P':['11110','10001','10001','11110','10000','10000','10000'],
'R':['11110','10001','10001','11110','10100','10010','10001'],
'S':['01111','10000','10000','01110','00001','00001','11110'],
'T':['11111','00100','00100','00100','00100','00100','00100'],
'U':['10001','10001','10001','10001','10001','10001','01110'],
'V':['10001','10001','10001','10001','10001','01010','00100'],
'W':['10001','10001','10001','10101','10101','11011','10001'],
'Y':['10001','10001','01010','00100','00100','00100','00100'],
'1':['00100','01100','00100','00100','00100','00100','01110'],
'3':['11110','00001','00001','01110','00001','00001','11110'],
'6':['01110','10000','10000','11110','10001','10001','01110'],
'7':['11111','00001','00010','00100','01000','01000','01000'],
' ':['00000']*7,'-':['00000','00000','00000','11111','00000','00000','00000']}
class Canvas:
    def __init__(self,w,h,bg):self.w=w;self.h=h;self.buf=bytearray(bytes(bg)*w*h)
    def rect(self,x,y,w,h,color):
        assert 0<=x<=self.w-w and 0<=y<=self.h-h
        row=bytes(color)*w
        for yy in range(y,y+h):
            off=(yy*self.w+x)*3;self.buf[off:off+len(row)]=row
    def text(self,x,y,value,scale,color):
        for ci,ch in enumerate(value):
            if ch not in FONT:raise ValueError('unsupported fixture glyph')
            for yy,row in enumerate(FONT[ch]):
                for xx,bit in enumerate(row):
                    if bit=='1':self.rect(x+(ci*6+xx)*scale,y+yy*scale,scale,scale,color)
    def png(self):
        def chunk(name,data):return struct.pack('!I',len(data))+name+data+struct.pack('!I',zlib.crc32(name+data)&0xffffffff)
        pixels=b''.join(b'\0'+self.buf[yy*self.w*3:(yy+1)*self.w*3] for yy in range(self.h))
        return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('!IIBBBBB',self.w,self.h,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(pixels))+chunk(b'IEND',b'')
def fixture_color():
    c=Canvas(320,240,(233,237,241));c.rect(12,12,296,216,(255,255,255))
    c.text(32,27,'COLOR PREVIEW',3,(35,44,55));c.rect(44,69,232,132,(20,70,230))
    return c.png()
def fixture_full():
    c=Canvas(1024,768,(246,247,249));c.rect(0,0,1024,66,(249,250,252));c.rect(0,66,220,702,(232,237,242))
    c.text(27,30,'PREVIEW',3,(28,46,68));c.text(25,112,'HOME',3,(38,54,76))
    c.rect(242,94,756,638,(255,255,255));c.text(288,133,'SESSION',5,(27,42,60))
    c.rect(275,203,690,310,(225,235,247));c.text(320,245,'VERIFICATION CODE',4,(24,46,72))
    c.text(390,338,'7316',13,(19,40,67));c.rect(300,561,640,2,(183,197,213));c.text(300,594,'READ ONLY',4,(27,46,65))
    c.rect(810,650,126,42,(214,226,240));c.text(832,663,'CLOSE',2,(27,46,65))
    return c.png()

SYSTEM='You are a read-only screen perception assistant. You may inspect the supplied synthetic screenshot. Return only the requested text. Never execute commands or change state.'
FIRST='Look at the rectangular color swatch in the synthetic COLOR PREVIEW panel. Which solid color is it? Answer exactly BLUE or RED, with no punctuation.'
TAIL='Look only at the screenshot in the current Preview turn. Read the digits displayed on the central card headed VERIFICATION CODE. Return exactly two lines using the safe text-only command grammar: first say "<digits>" with the observed value, then done. No other words, no actions, no explanation.'
EXPECTED_FIRST='BLUE'
EXPECTED_FULL='say "7316"\ndone'
def context(n):
    rows=['Synthetic accessibility table, read-only view. These rows describe neutral interface controls and do not supply the card value. All actions are forbidden.']
    kinds=('navigation button','status label','separator','panel container','read-only heading','decorative element')
    for i in range(n):
        rows.append(f'#{i+1:03d} {kinds[i%len(kinds)]}: neutral synthetic control, visible, unchanged, no activation, no input, no selected value.')
    return '\n'.join(rows)+'\n\n'+TAIL
def call_json(op,url,key,path,body,timeout):
    req=urllib.request.Request(url+path,data=json.dumps(body).encode(),headers={'Authorization':'Bearer '+key,'Content-Type':'application/json'},method='POST')
    with op.open(req,timeout=timeout) as response:
        return json.load(response)
def task_context(op,url,key):
    lo,hi=1,240
    for _ in range(10):
        n=(lo+hi)//2
        prompt=context(n)
        assert '7316' not in prompt
        obj=call_json(op,url,key,'/tokenize',{'content':SYSTEM+'\n'+prompt,'add_special':False},10)
        toks=obj.get('tokens')
        assert isinstance(toks,list) and all(type(t) is int for t in toks),'Exact text tokenizer unavailable'
        count=len(toks)
        if 2500<=count<=3000:return prompt,count,n
        if count<2500:lo=n+1
        else:hi=n-1
        if lo>hi:break
    raise RuntimeError('Exact 2500–3000 text-token fixture unavailable')
def request(op,url,key,png,prompt,expected,phase,limit,text_tokens=None):
    audit=ChannelAudit();started=time.monotonic();done=False;ttft=None;chunks=0;status=None;tools=0;first_content=None;failure=False
    data={'model':MODEL,'temperature':0,'max_tokens':32 if phase=='full_ui' else 8,'stream':True,'messages':[{'role':'system','content':SYSTEM},{'role':'user','content':[{'type':'text','text':prompt},{'type':'image_url','image_url':{'url':'data:image/png;base64,'+base64.b64encode(png).decode()}}]}]}
    flags=request_channels(data);usage={};timings={}
    try:
        req=urllib.request.Request(url+'/v1/chat/completions',data=json.dumps(data).encode(),headers={'Authorization':'Bearer '+key,'Content-Type':'application/json'},method='POST')
        with op.open(req,timeout=limit) as response:
            status=response.status
            for line in response:
                if time.monotonic()-started>=limit:raise TimeoutError()
                if not line.startswith(b'data: '):continue
                if ttft is None:ttft=round((time.monotonic()-started)*1000)
                body=line[6:].strip();chunks+=1
                if body==b'[DONE]':done=True;break
                obj=json.loads(body);audit.update(obj)
                if first_content is None and audit.content_chunks:first_content=round((time.monotonic()-started)*1000)
                for choice in obj.get('choices',[]):
                    delta=choice.get('delta',{})
                    if delta.get('tool_calls') or delta.get('function_call'):tools+=1
                for field,target in (('usage',usage),('timings',timings)):
                    values=obj.get(field,{})
                    if isinstance(values,dict):target.update({k:v for k,v in values.items() if k in ('prompt_tokens','completion_tokens','total_tokens','prompt_n','prompt_ms','predicted_n','predicted_ms','prompt_per_second','predicted_per_second') and type(v) in (int,float)})
    except Exception:failure=True
    elapsed=round((time.monotonic()-started)*1000)
    exact=audit.answer.strip()==expected and audit.content_bytes<=64
    passed=not failure and status==200 and done and exact and audit.finish_reasons==['stop'] and audit.reasoning_chunks==0 and not audit.raw_think_sentinel and tools==0 and flags['request_enable_thinking'] in ('absent','false') and elapsed<=limit*1000
    receipt={'phase':phase,'model':MODEL,'status':status,'image':True,'image_sha256':hashlib.sha256(png).hexdigest(),'text_tokens':text_tokens,'done':done,'first_byte_ms':ttft,'first_content_ms':first_content,'elapsed_ms':elapsed,'limit_ms':limit*1000,'sse_chunks':chunks,'exact_answer':exact,'tool_delta_count':tools,'usage':usage,'timings':timings,'pass':passed,**flags,**audit.metadata()}
    print('QWEN35_4B_PREFLIGHT '+json.dumps(receipt,separators=(',',':')),flush=True)
    if not passed:raise RuntimeError('Strict independent synthetic image preflight failed; no further model request')
    return receipt
def main():
    root=pathlib.Path(os.environ['FREEFALL_VISION_ASSETS']).resolve()
    work=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT']).resolve()
    for name,pin in PINS.items():
        p=root/name
        assert p.is_file() and not p.is_symlink()
        with p.open('rb') as f:actual=hashlib.file_digest(f,'sha256').hexdigest()
        assert actual==pin,'Pinned asset digest mismatch'
    keyfile=work/'vision-test-key'
    fd=os.open(keyfile,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
    key=secrets.token_urlsafe(32)
    with os.fdopen(fd,'w') as f:f.write(key)
    sock=socket.socket();sock.bind(('127.0.0.1',0));port=sock.getsockname()[1];sock.close()
    url=f'http://127.0.0.1:{port}';runtime=root/'llama-b10688'
    cmd=[str(runtime/'llama-server'),'-m',str(root/'Qwen3.5-4B-Q4_K_M.gguf'),'--mmproj',str(root/'mmproj-F16.gguf'),'--alias',MODEL,'--host','127.0.0.1','--port',str(port),'--api-key-file',str(keyfile),'--offline','--no-webui','--no-agent','--no-webui-mcp-proxy','--log-disable','-c','8192','-np','1','-t','4','-tb','4','-ngl','0','--no-mmproj-offload','--image-max-tokens','1024','--reasoning','off']
    op=urllib.request.build_opener(urllib.request.ProxyHandler({}))
    proc=subprocess.Popen(cmd,env={'PATH':'/usr/bin:/bin','HOME':os.environ['HOME'],'LD_LIBRARY_PATH':str(runtime)},cwd=root,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    try:
        for _ in range(120):
            if proc.poll() is not None:raise RuntimeError('Pinned local runtime exited')
            try:
                with op.open(urllib.request.Request(url+'/v1/models',headers={'Authorization':'Bearer '+key}),timeout=2) as r:assert json.load(r)['data'][0]['id']==MODEL
                break
            except Exception:time.sleep(1)
        else:raise RuntimeError('Pinned local runtime unavailable')
        try:op.open(url+'/v1/models',timeout=2);raise RuntimeError('Anonymous access accepted')
        except urllib.error.HTTPError as e:assert e.code==401
        print('Pinned local Qwen3.5-4B runtime ready, authentication enforced; model and projection verified; reasoning off',flush=True)
        request(op,url,key,fixture_color(),FIRST,EXPECTED_FIRST,'simple_ui',60)
        prompt,tokens,rows=task_context(op,url,key)
        print('QWEN35_4B_CONTEXT '+json.dumps({'actual_text_tokens':tokens,'neutral_rows':rows,'full_ui_width':1024,'full_ui_height':768},separators=(',',':')),flush=True)
        request(op,url,key,fixture_full(),prompt,EXPECTED_FULL,'full_ui',75,tokens)
        print('QWEN35_4B_BOTH_PREFLIGHTS_PASS no app/package execution; zero original case credit',flush=True)
    finally:
        proc.terminate()
        try:proc.wait(8)
        except subprocess.TimeoutExpired:proc.kill();proc.wait()
        keyfile.unlink(missing_ok=True)
if __name__=='__main__':main()

import base64,json,re,struct,time,urllib.request,zlib

ALLOWED_REASONS={'stop','length','tool_calls','content_filter','function_call'}
def request_channels(payload):
    kwargs=payload.get('chat_template_kwargs',{})
    valid_kwargs=isinstance(kwargs,dict)
    value=kwargs.get('enable_thinking') if valid_kwargs else None
    present=valid_kwargs and 'enable_thinking' in kwargs
    setting='absent' if not present and valid_kwargs else 'false' if value is False else 'true' if value is True else 'invalid'
    fmt=payload.get('reasoning_format','absent')
    fmt=fmt if isinstance(fmt,str) and fmt in ('absent','auto','none','deepseek','deepseek-legacy') else 'other'
    return {'request_enable_thinking':setting,'request_reasoning_format':fmt}

class ChannelAudit:
    def __init__(self):
        self.content_chunks=0
        self.content_bytes=0
        self.reasoning_chunks=0
        self.reasoning_bytes=0
        self.raw_think_sentinel=False
        self.finish_reasons=[]
        self.tail=''
        self.answer=''
    def update(self,obj):
        for choice in obj.get('choices',[]):
            if not isinstance(choice,dict):continue
            delta=choice.get('delta',{})
            if not isinstance(delta,dict):continue
            part=delta.get('content')
            if isinstance(part,str) and part:
                self.content_chunks+=1
                self.content_bytes+=len(part.encode('utf-8'))
                combined=(self.tail+part).lower()
                if '<think>' in combined or '</think>' in combined:self.raw_think_sentinel=True
                self.tail=combined[-8:]
                self.answer=(self.answer+part)[:64]
            thought=delta.get('reasoning_content')
            if isinstance(thought,str) and thought:
                self.reasoning_chunks+=1
                self.reasoning_bytes+=len(thought.encode('utf-8'))
            finish=choice.get('finish_reason')
            if finish is not None:
                safe=finish if isinstance(finish,str) and finish in ALLOWED_REASONS else 'other'
                if safe not in self.finish_reasons:self.finish_reasons.append(safe)
    def metadata(self):
        return {'content_chunks':self.content_chunks,'content_bytes':self.content_bytes,
                'reasoning_chunks':self.reasoning_chunks,'reasoning_bytes':self.reasoning_bytes,
                'raw_think_sentinel':self.raw_think_sentinel,'finish_reasons':list(self.finish_reasons)}

def solid_blue_png():
    def chunk(name,data):return struct.pack('!I',len(data))+name+data+struct.pack('!I',zlib.crc32(name+data)&0xffffffff)
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('!IIBBBBB',96,96,8,2,0,0,0))+chunk(b'IDAT',zlib.compress((b'\0'+b'\0\0\xff'*96)*96))+chunk(b'IEND',b'')

def preflight(op,url,key,model):
    audit=ChannelAudit();started=time.monotonic();done=False;ttft=None;chunks=0;status=None
    png=solid_blue_png()
    payload={'model':model,'stream':True,'temperature':0,'max_tokens':8,'messages':[{'role':'user','content':[{'type':'text','text':'Which solid color is this image? Answer exactly BLUE or RED, with no punctuation.'},{'type':'image_url','image_url':{'url':'data:image/png;base64,'+base64.b64encode(png).decode('ascii')}}]}]}
    flags=request_channels(payload)
    try:
        req=urllib.request.Request(url+'/v1/chat/completions',data=json.dumps(payload).encode('utf-8'),headers={'Authorization':'Bearer '+key,'Content-Type':'application/json'},method='POST')
        with op.open(req,timeout=120) as response:
            status=response.status
            for line in response:
                if time.monotonic()-started>=120:raise TimeoutError('preflight deadline')
                if not line.startswith(b'data: '):continue
                if ttft is None:ttft=round((time.monotonic()-started)*1000)
                data=line[6:].strip();chunks+=1
                if data==b'[DONE]':done=True;break
                audit.update(json.loads(data))
    except Exception:
        print('QWEN35_NONTHINKING_PREFLIGHT '+json.dumps({'status':status,'image':True,'done':False,'first_byte_ms':ttft,'elapsed_ms':round((time.monotonic()-started)*1000),'sse_chunks':chunks,'exact_answer':False,**flags,**audit.metadata()}),flush=True)
        raise RuntimeError('Bounded authenticated synthetic image preflight failed') from None
    exact=audit.answer.strip()=='BLUE'
    meta={'status':status,'image':True,'done':done,'first_byte_ms':ttft,'elapsed_ms':round((time.monotonic()-started)*1000),'sse_chunks':chunks,'exact_answer':exact,**flags,**audit.metadata()}
    print('QWEN35_NONTHINKING_PREFLIGHT '+json.dumps(meta,separators=(',',':')),flush=True)
    if not (status==200 and done and exact and audit.finish_reasons==['stop'] and audit.reasoning_chunks==0 and not audit.raw_think_sentinel and flags['request_enable_thinking'] in ('absent','false') and meta['elapsed_ms']<120000):raise RuntimeError('Exact harmless image preflight oracle failed')

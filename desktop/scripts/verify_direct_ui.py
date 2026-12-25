import os,re,time,pathlib,subprocess,csv,io,json
def norm(s):return re.sub(r'[^a-z0-9]','',s.lower())
class DirectUI:
    def __init__(self,root):self.root=pathlib.Path(root);self.screen=self.root/'actual-window.png';self.crop=self.root/'actual-crop.png';self.left=(235,90,265,695);self.detail=(500,85,735,695)
    def cmd(self,*args,**kw):return subprocess.run(args,check=True,timeout=20,**kw)
    def xdo(self,*args):return self.cmd('xdotool',*map(str,args),stdout=subprocess.PIPE,text=True).stdout
    def click(self,x,y):self.xdo('mousemove',x,y,'click',1);time.sleep(.35)
    def capture(self):self.cmd('import','-window','root',str(self.screen),stderr=subprocess.DEVNULL)
    def hits(self,phrase,region):
        self.capture();x,y,w,h=region;scale=3
        self.cmd('convert',str(self.screen),'-crop',f'{w}x{h}+{x}+{y}','+repage','-resize','300%','-colorspace','gray','-contrast-stretch','1%x1%',str(self.crop),stderr=subprocess.DEVNULL)
        result=[];needle=norm(phrase)
        for psm in ('6','11'):
            data=self.cmd('tesseract',str(self.crop),'stdout','-l','eng','--psm',psm,'tsv',stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True).stdout
            lines={}
            for r in csv.DictReader(io.StringIO(data),delimiter='\t'):
                if r.get('text','').strip() and int(r['level'])==5:lines.setdefault(tuple(r[k] for k in ('block_num','par_num','line_num')),[]).append(r)
            for line in lines.values():
                for a in range(len(line)):
                    value=''
                    for b in range(a,min(a+12,len(line))):
                        value+=norm(line[b]['text'])
                        if not needle.startswith(value):break
                        if value==needle:
                            nodes=line[a:b+1];l=min(int(n['left']) for n in nodes);r=max(int(n['left'])+int(n['width']) for n in nodes);t=min(int(n['top']) for n in nodes);bot=max(int(n['top'])+int(n['height']) for n in nodes)
                            result.append((x+(l+r)//(2*scale),y+(t+bot)//(2*scale)));break
        merged=[]
        for pt in result:
            if not any(abs(pt[0]-q[0])<15 and abs(pt[1]-q[1])<10 for q in merged):merged.append(pt)
        return merged
    def locate(self,phrase,region,timeout=12):
        end=time.monotonic()+timeout
        while time.monotonic()<end:
            hits=self.hits(phrase,region)
            if len(hits)==1:return hits[0]
            time.sleep(.25)
        raise RuntimeError('Actual exact visible control unavailable/ambiguous: '+phrase)
    def scroll(self,direction,n=4):
        self.xdo('mousemove',1060,620,'click','--repeat',n,direction);time.sleep(.4)
    def detail_find(self,phrase):
        for direction,n in [(4,14)]+[(5,2)]*7:
            self.scroll(direction,n)
            try:return self.locate(phrase,self.detail,timeout=3)
            except RuntimeError:pass
        raise RuntimeError('Actual provider-detail control unavailable after bounded scrolling: '+phrase)
    def diagnostic(self,labels):
        visible=[]
        for label in labels:
            try:
                if self.hits(label,(0,0,1240,810)):visible.append(label)
            except Exception:pass
        print('Focused synthetic visible control labels='+repr(visible),flush=True)
    def direct_setup(self,wire,endpoint,key):
        self.click(*self.locate('Models & providers',(0,90,235,695),15))
        self.locate('Direct providers',self.left,15)
        self.click(*self.locate('Find a provider',self.left,15));self.xdo('key','--clearmodifiers','ctrl+a');self.xdo('type','--clearmodifiers','OpenAI compatible');time.sleep(.5)
        self.click(*self.locate('OpenAI compatible',(235,178,265,607),10))
        self.locate('OpenAI compatible',self.detail,15)
        print('Actual filtered exact OpenAI compatible provider row selected',flush=True)
        for label,value in [('Model ID',wire),('API endpoint',endpoint),('API key',key)]:
            x,y=self.detail_find(label)
            self.click(max(565,x),y+27)
            self.xdo('key','--clearmodifiers','ctrl+a');self.xdo('type','--clearmodifiers',value);time.sleep(.25)
            print('Actual provider field entered: '+label,flush=True)
        self.click(*self.detail_find('Save & select'))
        print('Actual Save & select control clicked',flush=True)
    def clipboard(self):
        return self.cmd('xclip','-o','-selection','clipboard',stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True).stdout

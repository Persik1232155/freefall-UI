import os,re,time,pathlib,subprocess,csv,io,json
def norm(s):return re.sub(r'[^a-z0-9]','',s.lower())
class DirectUI:
    def __init__(self,root,pid=None):self.pid=pid;self.root=pathlib.Path(root);self.screen=self.root/'actual-window.png';self.crop=self.root/'actual-crop.png';self.left=(235,90,265,695);self.detail=(500,85,735,695)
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
    def access(self,labels,read_search=False):
        if self.pid is None:return {'owned_access_roots':0,'hits':[]}
        try:
            from verify_native_accessibility import actual_controls
            return actual_controls(self.pid,labels,read_search)
        except Exception as e:
            print('Synthetic accessibility observation unavailable: '+type(e).__name__,flush=True)
            return {'owned_access_roots':0,'hits':[]}
    def actual_hit(self,label,region,timeout=8):
        result=self.access([label]);x,y,w,h=region
        matches=[]
        for hit in result['hits']:
            if not hit['enabled'] or not hit['showing'] or len(hit['rect'])!=4:continue
            a,b,c,d=hit['rect'];center=(a+c//2,b+d//2)
            if c>0 and d>0 and x<=center[0]<x+w and y<=center[1]<y+h:matches.append(center)
        if len(set(matches))==1:return matches[0]
        return self.locate(label,region,timeout)
    def direct_setup(self,wire,endpoint,key):
        self.click(*self.actual_hit('Models & providers',(0,90,244,695),15))
        self.locate('Direct providers',self.left,15)
        search=self.actual_hit('Find a provider',self.left,15)
        self.click(*search);self.xdo('key','--clearmodifiers','ctrl+a');self.xdo('type','--clearmodifiers','OpenAI compatible');time.sleep(.7)
        obs=self.access(['Find a provider','OpenAI compatible'],True)
        print('Actual filtered synthetic provider accessibility='+json.dumps(obs,separators=(',',':')),flush=True)
        search_region=(244,max(85,search[1]-16),250,34)
        search_confirmed=any(h.get('search_exact') is True for h in obs['hits']) or bool(self.hits('compatible',search_region))
        row_region=(244,search[1]+22,250,max(50,785-search[1]-22))
        try:row=self.actual_hit('OpenAI compatible',row_region,6)
        except RuntimeError:
            if not search_confirmed:raise RuntimeError('Exact provider search input not independently attested')
            row=self.locate('compatible',row_region,6)
        self.click(*row)
        try:self.actual_hit('OpenAI compatible',(500,85,735,140),10)
        except RuntimeError:self.locate('compatible',(500,85,735,140),10)
        print('Actual filtered provider row clicked and compatible form heading visible',flush=True)
        def field(labels,value):
            for direction,n in [(4,14)]+[(5,2)]*7:
                self.scroll(direction,n)
                result=self.access(labels)
                hits=[]
                for h in result['hits']:
                    if not h['enabled'] or not h['showing'] or len(h['rect'])!=4:continue
                    x,y,w,k=h['rect']
                    if w>100 and k>10 and 500<=x+w//2<1235 and 85<=y+k//2<785:hits.append(h)
                editable=[h for h in hits if h.get('editable') or 'EditableText' in h.get('interfaces',[])]
                candidates=editable or hits
                unique={tuple(h['rect']):h for h in candidates}
                if len(unique)!=1:continue
                h=next(iter(unique.values()));x,y,w,k=h['rect'];self.click(x+w//2,y+k//2)
                focused=[hit for hit in self.access(labels)['hits'] if hit['focused'] and hit['enabled'] and hit['showing']]
                if len(focused)!=1:continue
                self.xdo('key','--clearmodifiers','ctrl+a');self.xdo('type','--clearmodifiers',value);time.sleep(.25)
                if not any(z['focused'] for z in self.access(labels)['hits']):raise RuntimeError('Actual exact provider input lost focus: '+labels[0])
                print('Actual focused provider input entered: '+labels[0]+'; accessible editable/interface='+str(h.get('editable') or 'EditableText' in h.get('interfaces',[])),flush=True)
                return
            raise RuntimeError('Actual exact focused provider input unavailable: '+labels[0])
        field(['Model ID'],wire)
        field(['API endpoint'],endpoint)
        field(['API key (optional)','API key','Paste your API key'],key)
        for direction,n in [(4,14)]+[(5,2)]*7:
            self.scroll(direction,n)
            try:point=self.actual_hit('Save & select',self.detail,4);break
            except RuntimeError:pass
        else:raise RuntimeError('Exact actual Save & select control unavailable')
        self.click(*point)
        print('Actual Save & select control clicked',flush=True)
    def clipboard(self):
        return self.cmd('xclip','-o','-selection','clipboard',stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True).stdout

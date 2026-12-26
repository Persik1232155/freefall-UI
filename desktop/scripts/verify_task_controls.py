import os,re,time,pathlib,subprocess
from verify_native_accessibility import actual_controls,actual_visible_text
class TaskControls:
    def __init__(self,ui):self.ui=ui;self.pid=ui.pid
    def controls(self,names,values=None):return actual_controls(self.pid,names,expected_values=values)['hits']
    def action_rect(self,name,region=(0,0,1240,810),timeout=15):
        x,y,w,h=region;end=time.monotonic()+timeout
        while time.monotonic()<end:
            hits=[]
            for a in self.controls([name]):
                if not a['enabled'] or not a['showing'] or 'Action' not in a.get('interfaces',[]) or len(a['rect'])!=4:continue
                q,r,s,t=a['rect'];pt=(q+s//2,r+t//2)
                if s>0 and t>0 and x<=pt[0]<x+w and y<=pt[1]<y+h:hits.append((q,r,s,t))
            if len(set(hits))==1:return hits[0]
            time.sleep(.2)
        raise RuntimeError('Exact owned accessible Action control unavailable: '+name)
    def action_target(self,name,region=(0,0,1240,810),timeout=15):
        x,y,w,h=self.action_rect(name,region,timeout)
        return x+w//2,y+h//2
    def action(self,name,region=(0,0,1240,810),timeout=15):
        self.ui.click(*self.action_target(name,region,timeout))
    def start_action(self,activate=True):
        self.text(['Start task?'])
        try:
            point=self.action_target('Start task',(380,100,480,650),timeout=3)
            print('Actual exact owned modal Start Action target verified: '+str(point),flush=True)
        except RuntimeError:
            evidence=self.controls(['Start task','Start','Cancel'])
            print('Actual synthetic modal accessible candidate metadata='+repr([{k:h[k] for k in ('label','role','rect','enabled','showing','interfaces')} for h in evidence]),flush=True)
            cancel=self.action_rect('Cancel',(380,100,480,650))
            point=self.primary_after_cancel(cancel)
            print('Actual exact modal Cancel bounds='+str(cancel)+' and unique visible right-side primary target='+str(point),flush=True)
        if activate:self.ui.click(*point)
        return point
    def primary_after_cancel(self,cancel):
        cx,cy,cw,ch=cancel
        x0=cx+cw+2;y0=max(100,cy-6);w=860-x0;h=ch+12
        if not (380<=cx<860 and 24<=ch<=60 and 62<=w<=300 and y0+h<=750):
            raise RuntimeError('Actual Cancel geometry cannot bound right-side modal primary')
        self.ui.capture()
        raw=self.ui.cmd('convert',str(self.ui.screen),'-crop',f'{w}x{h}+{x0}+{y0}','+repage','-depth','8','rgb:-',stdout=subprocess.PIPE,stderr=subprocess.DEVNULL).stdout
        if len(raw)!=w*h*3:raise RuntimeError('Actual primary crop geometry invalid')
        mask=bytearray(r<75 and g<105 and b<160 and b>r+8 for r,g,b in zip(raw[0::3],raw[1::3],raw[2::3]))
        choices=[]
        for i in range(w*h):
            if not mask[i]:continue
            mask[i]=0;queue=[i];area=0;left=right=i%w;top=bottom=i//w
            while queue:
                j=queue.pop();x=j%w;y=j//w;area+=1
                left=min(left,x);right=max(right,x);top=min(top,y);bottom=max(bottom,y)
                for nx,ny in ((x-1,y),(x+1,y),(x,y-1),(x,y+1)):
                    if 0<=nx<w and 0<=ny<h:
                        k=ny*w+nx
                        if mask[k]:mask[k]=0;queue.append(k)
            bw=right-left+1;bh=bottom-top+1
            if 62<=bw<=210 and 24<=bh<=60 and area>=.58*bw*bh and abs(y0+(top+bottom)//2-(cy+ch//2))<=8:
                choices.append((x0+(left+right)//2,y0+(top+bottom)//2))
        if len(choices)!=1:raise RuntimeError('Actual modal has no unique visible same-row primary')
        return choices[0]
    def input(self,name,value,timeout=12):
        end=time.monotonic()+timeout
        while time.monotonic()<end:
            hits=[h for h in self.controls([name]) if h['enabled'] and h['showing'] and (h['editable'] or 'EditableText' in h.get('interfaces',[])) and len(h['rect'])==4]
            pts={(h['rect'][0]+h['rect'][2]//2,h['rect'][1]+h['rect'][3]//2) for h in hits if h['rect'][2]>0 and h['rect'][3]>0}
            if len(pts)==1:
                self.ui.click(*next(iter(pts)))
                if len([h for h in self.controls([name]) if h['focused'] and h['enabled'] and h['showing']])!=1:continue
                self.ui.xdo('key','--clearmodifiers','ctrl+a');self.ui.xdo('type','--clearmodifiers','--delay','1',value)
                for _ in range(6):
                    if any(h['focused'] and h.get('value_exact') is True for h in self.controls([name],{name:value})):
                        print('Actual exact owned focused input verified: '+name,flush=True)
                        return
                    time.sleep(.2)
                raise RuntimeError('Actual focused accessible input value did not match intended synthetic value: '+name)
            time.sleep(.2)
        raise RuntimeError('Exact owned accessible editable input unavailable: '+name)
    def text(self,expected,region=(380,100,480,650),timeout=15):
        end=time.monotonic()+timeout;last=None
        while time.monotonic()<end:
            last=actual_visible_text(self.pid,expected,region)
            if last['owned_access_roots']>0 and all(last['matches'].values()):
                print('Actual exact owned visible disclosure text verified: '+', '.join(expected),flush=True)
                return
            time.sleep(.25)
        print('Actual owned disclosure match booleans='+repr([bool(last and last['matches'][x]) for x in expected]),flush=True)
        raise RuntimeError('Exact owned accessible disclosure does not attest all expected fields')
    def start_disclosure(self,provider,endpoint,target,seconds,mode='Background'):
        self.text(['Start task?', mode+' mode · '+target,'Model: '+provider+' ('+endpoint+')','Task timeout: '+str(seconds)+' seconds'])
    def private_export(self,home,kind):
        if kind not in ('report','output'):raise ValueError('Unknown focused export kind')
        home=pathlib.Path(home);d=home/'Downloads'
        if not d.is_dir() or d.is_symlink() or d.resolve()!=home.resolve()/'Downloads':raise RuntimeError('Exclusive synthetic Downloads unavailable')
        suffix='md' if kind=='report' else 'txt';pattern=f'Freefall-{kind}-*.{suffix}';before=set(d.glob(pattern))
        # The actual export UI includes a separate normal confirmation.
        self.action('Export',(235,0,1005,810))
        title='Export diagnostic report?' if kind=='report' else 'Export task output?'
        try:
            if kind=='report':
                self.text([title,'Save the sanitized report to Downloads. No prompt, output or credentials.'])
                self.action('Export',(380,100,480,650))
            else:
                self.text([title,'Save this session’s current output as a text file in Downloads. Configured credentials are redacted; other private content may remain.'])
                self.action('Export output',(380,100,480,650))
        except Exception:
            # Close only the actual matching export confirmation if still open.
            try:self.text([title],timeout=3);self.action('Cancel',(380,100,480,650),timeout=3)
            except Exception:pass
            raise
        deadline=time.monotonic()+12
        while time.monotonic()<deadline:
            files=set(d.glob(pattern))-before
            if len(files)==1:
                f=next(iter(files))
                if f.is_symlink() or not f.is_file() or f.stat().st_uid!=os.geteuid() or f.stat().st_mode&0o077:raise RuntimeError('Actual native export did not create owner-private regular file')
                data=f.read_bytes();f.unlink()
                if not data or len(data)>65536:raise RuntimeError('Actual fresh native export invalid size')
                print('Actual fresh owner-private native '+kind+' export verified and removed; bytes='+str(len(data)),flush=True)
                return data.decode('utf-8')
            if len(files)>1:raise RuntimeError('More than one new native export')
            time.sleep(.2)
        raise RuntimeError('Actual fresh native export unavailable')

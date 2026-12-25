import os,re,time,pathlib,subprocess
from verify_native_accessibility import actual_controls,actual_visible_text
class TaskControls:
    def __init__(self,ui):self.ui=ui;self.pid=ui.pid
    def controls(self,names,values=None):return actual_controls(self.pid,names,expected_values=values)['hits']
    def action_target(self,name,region=(0,0,1240,810),timeout=15):
        x,y,w,h=region;end=time.monotonic()+timeout
        while time.monotonic()<end:
            hits=[]
            for a in self.controls([name]):
                if not a['enabled'] or not a['showing'] or 'Action' not in a.get('interfaces',[]) or len(a['rect'])!=4:continue
                q,r,s,t=a['rect'];pt=(q+s//2,r+t//2)
                if s>0 and t>0 and x<=pt[0]<x+w and y<=pt[1]<y+h:hits.append(pt)
            if len(set(hits))==1:return hits[0]
            time.sleep(.2)
        raise RuntimeError('Exact owned accessible Action control unavailable: '+name)
    def action(self,name,region=(0,0,1240,810),timeout=15):
        self.ui.click(*self.action_target(name,region,timeout))
    def start_action(self,activate=True):
        self.text(['Start task?'])
        point=self.action_target('Start task',(380,100,480,650))
        print('Actual exact owned modal Start Action target verified: '+str(point),flush=True)
        if activate:self.ui.click(*point)
        return point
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

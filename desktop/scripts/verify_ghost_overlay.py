import ctypes as C,json,os,pathlib,re,subprocess,threading,time

PALETTE=((133,173,205),(181,213,234))

def proc(*args,timeout=2):
    return subprocess.check_output(args,stderr=subprocess.DEVNULL,text=True,timeout=timeout).strip()

def pointer():
    values=dict(re.findall(r'(X|Y)=(-?\d+)',proc('xdotool','getmouselocation','--shell')))
    return int(values['X']),int(values['Y'])

def windows():
    try:return sorted(set(proc('xdotool','search','--onlyvisible','--name','^Freefall virtual cursor$').split()))
    except subprocess.CalledProcessError:return []

def geometry(wid):
    v=dict(re.findall(r'(X|Y|WIDTH|HEIGHT)=(-?\d+)',proc('xdotool','getwindowgeometry','--shell',wid)))
    return tuple(int(v[k]) for k in ('X','Y','WIDTH','HEIGHT'))

def shape_rectangles(wid,kind):
    x=C.CDLL('libX11.so.6'); shape=C.CDLL('libXext.so.6')
    x.XOpenDisplay.argtypes=[C.c_char_p];x.XOpenDisplay.restype=C.c_void_p
    x.XCloseDisplay.argtypes=[C.c_void_p];x.XFree.argtypes=[C.c_void_p]
    x.XSync.argtypes=[C.c_void_p,C.c_int]
    x.XSetErrorHandler.argtypes=[C.c_void_p];x.XSetErrorHandler.restype=C.c_void_p
    shape.XShapeGetRectangles.argtypes=[C.c_void_p,C.c_ulong,C.c_int,C.POINTER(C.c_int),C.POINTER(C.c_int)];shape.XShapeGetRectangles.restype=C.c_void_p
    display=x.XOpenDisplay(None);assert display
    count=C.c_int(-1);ordering=C.c_int(-1);failed=False
    def on_error(_display,_event):
        nonlocal failed
        failed=True
        return 0
    handler=C.CFUNCTYPE(C.c_int,C.c_void_p,C.c_void_p)(on_error)
    previous=x.XSetErrorHandler(C.cast(handler,C.c_void_p))
    try:
        rectangles=shape.XShapeGetRectangles(display,int(wid),kind,C.byref(count),C.byref(ordering))
        first=[]
        if rectangles:
            class XRectangle(C.Structure):
                _fields_=[('x',C.c_short),('y',C.c_short),('width',C.c_ushort),('height',C.c_ushort)]
            items=C.cast(rectangles,C.POINTER(XRectangle))
            for i in range(min(max(count.value,0),4)):
                r=items[i];first.append((r.x,r.y,r.width,r.height))
            x.XFree(rectangles)
        x.XSync(display,0)
        return None if failed or count.value<0 else (count.value,first)
    finally:
        x.XSetErrorHandler(previous);x.XCloseDisplay(display)

def input_shape_empty(wid):
    result=shape_rectangles(wid,2)
    print('Ghost diagnostic: native input region='+repr(result),flush=True)
    return result is not None and result[0]==0

def painted_windows():
    result=[]
    for wid in windows():
        bounding=shape_rectangles(wid,0)
        if bounding is not None and bounding[0]>0:result.append(wid)
    return result

def matching_pixels(raw):
    return sum(any(max(abs(a-b) for a,b in zip(raw[i:i+3],color))<=8 for color in PALETTE) for i in range(0,len(raw),3))

def read_state(path):return json.loads(path.read_text())

class GhostProof:
    def __init__(self,root,pid,window,state,button,entry):
        self.root=pathlib.Path(root);self.pid=pid;self.window=window;self.state=pathlib.Path(state);self.release=threading.Event();self.clicked=threading.Event();self.second_seen=threading.Event();self.cancelled=threading.Event();self.done=threading.Event();self.failure=None;self.visible=None;self.worker=None
        assert os.environ.get('FREEFALL_VERIFY_ROOT')==str(self.root) and os.environ.get('DISPLAY','').startswith(':') and os.geteuid()!=0
        assert not windows(),'Ghost visible before original consent'
        self.button=tuple(button);self.entry=tuple(entry);self.probe=None;self.capture_out=None;self.probe_err=None;self.stage='prepared';self.failed_stage=None
        print('Ghost diagnostic: prepared independently attested button='+repr(self.button)+' entry='+repr(self.entry),flush=True)
    def mark(self,stage):
        self.stage=stage
        print('Ghost diagnostic stage: '+stage,flush=True)
    def report_failure(self):
        allowed={'Multiple native ghost windows','Unexpected native cursor scale in fixed Xvfb fixture','Original scoped AX action moved physical system pointer','Ghost stole native focus','Ghost native X11 input region is not empty','Native cursor not actually painted','Ghost disappeared before capture exclusion proof','Ghost appeared in exact original private capture backend output','Did not obtain target-only frame while ghost was visible','Ghost disappeared before click-through','Explicit physical click through visible ghost did not reach independent fixture','Second scoped AX action moved physical system pointer','Second ghost input region not empty','Ghost did not reach independent second widget location','Second cursor not actually painted','No real authenticated ghost over independent actual entry after core action','No real authenticated ghost over independent actual button after core action','Original consent/pointer baseline not established','Actual native cursor click-through was not proved','Second actual ghost location was not proved','Ghost verification ended before completion'}
        reason=str(self.failure) if isinstance(self.failure,AssertionError) and str(self.failure) in allowed else ('none' if self.failure is None else type(self.failure).__name__)
        status=None if self.probe is None else self.probe.poll()
        signatures=[]
        if self.probe_err:
            try:
                with open(self.probe_err.name,'rb') as f:raw=f.read(4096).decode('utf-8','replace').lower()
                signatures=[x for x in ('assertion failed','panicked','fixture process','private capture','xvfb','display','no composite','permission denied','connection refused','x11') if x in raw]
            except OSError:pass
        print('Ghost diagnostic failure: stage='+str(self.failed_stage or self.stage)+'; reason='+reason+'; probe_exit='+str(status)+'; probe_stderr_signatures='+repr(signatures),flush=True)
    def samples(self):
        try:return [json.loads(x) for x in self.capture_file.read_text().splitlines() if x.endswith('}')]
        except (OSError,json.JSONDecodeError):return []
    def arm(self):
        assert not windows(),'Ghost visible before synthetic accepted action'
        self.mark('consent-accepted-pointer-baseline')
        self.baseline_pointer=pointer();self.baseline_focus=proc('xdotool','getwindowfocus')
        print('Ghost diagnostic: baseline pointer='+repr(self.baseline_pointer)+' focus='+str(self.baseline_focus),flush=True)
        probe=pathlib.Path(os.environ['FREEFALL_GHOST_CAPTURE_PROBE']).resolve(strict=True);assert probe.is_file() and os.access(probe,os.X_OK)
        self.capture_file=self.root/'proof'/'ghost-capture-samples.jsonl';self.capture_file.unlink(missing_ok=True)
        self.mark('private-probe-start')
        self.capture_out=self.capture_file.open('wb');self.probe_err=(self.root/'proof'/'ghost-capture-probe.stderr').open('wb');self.probe=subprocess.Popen([str(probe),str(self.pid)],stdout=self.capture_out,stderr=self.probe_err)
        until=time.monotonic()+12
        while time.monotonic()<until:
            if self.probe.poll() is not None:raise AssertionError('Private capture probe failed after consent')
            if self.samples():break
            time.sleep(.1)
        else:raise AssertionError('Private capture probe never produced actual target frame')
        assert all(v['matches']==0 for v in self.samples()),'Synthetic target already contains ghost palette; test cannot discriminate'
        print('Ghost diagnostic: probe baseline sample count='+str(len(self.samples())),flush=True)
        self.mark('release-first-model-request')
        self.worker=threading.Thread(target=self.monitor,daemon=True);self.worker.start();self.release.set()
    def wait_first_request(self):
        if not self.release.wait(35):raise AssertionError('Original consent/pointer baseline not established')
        if self.failure:raise self.failure
    def wait_click(self):
        if not self.clicked.wait(18):raise AssertionError('Actual native cursor click-through was not proved')
        if self.failure:raise self.failure
    def wait_second(self):
        if not self.second_seen.wait(18):raise AssertionError('Second actual ghost location was not proved')
        if self.failure:raise self.failure
    def monitor(self):
        try:
            self.mark('await-first-native-window-and-count1')
            end=time.monotonic()+45;seen_count=False;seen_window=False;last_geometry=None
            while time.monotonic()<end and not self.cancelled.is_set():
                current=painted_windows();count=read_state(self.state)['count']
                if count==1 and not seen_count:
                    seen_count=True;print('Ghost diagnostic: independent real core count1 reached',flush=True)
                if current and not seen_window:
                    seen_window=True;print('Ghost diagnostic: native visible window count='+str(len(current)),flush=True)
                if current and count==1:
                    assert len(current)==1,'Multiple native ghost windows'
                    wid=current[0];x,y,w,h=geometry(wid);assert (w,h)==(48,48),'Unexpected native cursor scale in fixed Xvfb fixture'
                    bx,by,bw,bh=self.button;tip=(x+8,y+8);center=(bx+bw/2,by+bh/2)
                    if max(abs(a-b) for a,b in zip(tip,center))>3:
                        if last_geometry is None:
                            print('Ghost diagnostic: first unmatched own geometry='+repr((x,y,w,h))+' expected hotspot='+repr(center),flush=True)
                        last_geometry=(x,y,w,h);time.sleep(.025);continue
                    self.mark('first-exact-hotspot')
                    print('Ghost diagnostic: exact own geometry='+repr((x,y,w,h))+' hotspot='+repr(tip),flush=True)
                    assert pointer()==self.baseline_pointer,'Original scoped AX action moved physical system pointer'
                    assert proc('xdotool','getwindowfocus')==self.baseline_focus,'Ghost stole native focus'
                    self.mark('first-input-region-query')
                    assert input_shape_empty(wid),'Ghost native X11 input region is not empty'
                    self.mark('first-native-painted-pixels')
                    self.visible=time.time_ns()//1_000_000
                    shot=self.root/'proof'/'native-ghost-visible.png';subprocess.run(['import','-window','root',str(shot)],stderr=subprocess.DEVNULL,check=True,timeout=2)
                    raw=subprocess.check_output(['convert',str(shot),'-crop',f'{w}x{h}+{x}+{y}','+repage','-depth','8','rgb:-'],stderr=subprocess.DEVNULL,timeout=2)
                    print('Ghost diagnostic: first native matching pixels='+str(matching_pixels(raw))+' byte_count='+str(len(raw)),flush=True)
                    assert len(raw)==w*h*3 and matching_pixels(raw)>=20,'Native cursor not actually painted'
                    self.mark('concurrent-private-capture-exclusion')
                    # Wait for an independently captured target-only frame wholly inside verified visibility.
                    cend=time.monotonic()+.35
                    while time.monotonic()<cend:
                        if painted_windows()!=[wid]:raise AssertionError('Ghost disappeared before capture exclusion proof')
                        now=time.time_ns()//1_000_000
                        samples=[s for s in self.samples() if s['begin']>=self.visible and s['end']<=now]
                        if samples:
                            print('Ghost diagnostic: simultaneous private samples='+str(len(samples))+' matching_pixels='+str(sum(v['matches'] for v in samples)),flush=True)
                            assert all(s['matches']==0 for s in samples),'Ghost appeared in exact original private capture backend output'
                            break
                        time.sleep(.015)
                    else:raise AssertionError('Did not obtain target-only frame while ghost was visible')
                    self.mark('explicit-physical-click-through')
                    # Explicit physical fixture click only: point lies within painted body and button.
                    click=(tip[0]+5,tip[1]+5);assert bx<=click[0]<bx+bw and by<=click[1]<by+bh
                    assert painted_windows()==[wid],'Ghost disappeared before click-through'
                    subprocess.run(['xdotool','mousemove',str(click[0]),str(click[1]),'click','1'],check=True,timeout=2)
                    until=time.monotonic()+1.2
                    while time.monotonic()<until:
                        if read_state(self.state)['count']==2:break
                        time.sleep(.015)
                    else:raise AssertionError('Explicit physical click through visible ghost did not reach independent fixture')
                    subprocess.run(['xdotool','mousemove',str(self.baseline_pointer[0]),str(self.baseline_pointer[1])],check=True,timeout=2)
                    assert pointer()==self.baseline_pointer
                    print('PASS native ghost: real AX action hotspot within 3px; 48px exact window; pointer unchanged; no focus steal; X11 input shape empty; visible cursor pixels; original independent private capture excludes cursor; explicit physical click increments fixture once',flush=True)
                    self.clicked.set();self.mark('await-second-native-window-and-text')
                    second_end=time.monotonic()+35
                    while time.monotonic()<second_end and not self.cancelled.is_set():
                        current=painted_windows()
                        if current and read_state(self.state)['text']=='SYNTHETIC OK':
                            assert len(current)==1
                            gx,gy,gw,gh=geometry(current[0]); ex,ey,ew,eh=self.entry
                            if (gw,gh)==(48,48) and max(abs(gx+8-(ex+ew/2)),abs(gy+8-(ey+eh/2)))<=3:
                                assert pointer()==self.baseline_pointer,'Second scoped AX action moved physical system pointer'
                                self.mark('second-exact-hotspot-input-region')
                                print('Ghost diagnostic: second own geometry='+repr((gx,gy,gw,gh))+' hotspot='+repr((gx+8,gy+8)),flush=True)
                                assert input_shape_empty(current[0]),'Second ghost input region not empty'
                                assert (gx,gy)!=(x,y),'Ghost did not reach independent second widget location'
                                second=self.root/'proof'/'native-ghost-second.png'
                                subprocess.run(['import','-window','root',str(second)],stderr=subprocess.DEVNULL,check=True,timeout=2)
                                raw=subprocess.check_output(['convert',str(second),'-crop',f'{gw}x{gh}+{gx}+{gy}','+repage','-depth','8','rgb:-'],stderr=subprocess.DEVNULL,timeout=2)
                                self.mark('second-native-painted-pixels')
                                print('Ghost diagnostic: second native matching pixels='+str(matching_pixels(raw))+' byte_count='+str(len(raw)),flush=True)
                                assert len(raw)==gw*gh*3 and matching_pixels(raw)>=20,'Second cursor not actually painted'
                                print('PASS native ghost second genuine state: exact independent entry hotspot, distinct real position, unchanged pointer, transparent input',flush=True)
                                self.second_seen.set();self.done.set();return
                        time.sleep(.02)
                    raise AssertionError('No real authenticated ghost over independent actual entry after core action')
                time.sleep(.02)
            print('Ghost diagnostic: first hunt count1='+str(seen_count)+' visible='+str(seen_window)+' last_unmatched_geometry='+repr(last_geometry),flush=True)
            raise AssertionError('No real authenticated ghost over independent actual button after core action')
        except Exception as e:
            self.failure=e;self.failed_stage=self.stage;self.report_failure();self.clicked.set();self.second_seen.set();self.done.set()
    def finish(self):
        if not self.done.wait(10):raise AssertionError('Native ghost monitor did not complete')
        if self.failure:raise self.failure
        assert pointer()==self.baseline_pointer,'Second scoped AX action moved physical pointer'
        until=time.monotonic()+3
        while time.monotonic()<until and windows():time.sleep(.05)
        assert not windows(),'Ghost still visible after task completion/clear'
    def close(self):
        self.cancelled.set()
        if not self.done.is_set():
            self.failure=AssertionError('Ghost verification ended before completion');self.release.set();self.clicked.set();self.second_seen.set();self.done.set()
        if self.worker:self.worker.join(2)
        if self.probe:
            self.probe.terminate()
            try:self.probe.wait(3)
            except subprocess.TimeoutExpired:self.probe.kill();self.probe.wait()
        if self.capture_out:self.capture_out.close()
        if self.probe_err:self.probe_err.close()

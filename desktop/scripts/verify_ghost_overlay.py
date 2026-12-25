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

def input_shape_empty(wid):
    x=C.CDLL('libX11.so.6'); shape=C.CDLL('libXext.so.6')
    x.XOpenDisplay.argtypes=[C.c_char_p];x.XOpenDisplay.restype=C.c_void_p
    x.XCloseDisplay.argtypes=[C.c_void_p];x.XFree.argtypes=[C.c_void_p]
    shape.XShapeGetRectangles.argtypes=[C.c_void_p,C.c_ulong,C.c_int,C.POINTER(C.c_int),C.POINTER(C.c_int)];shape.XShapeGetRectangles.restype=C.c_void_p
    display=x.XOpenDisplay(None);assert display
    count=C.c_int(-1);ordering=C.c_int(-1)
    try:
        rectangles=shape.XShapeGetRectangles(display,int(wid),2,C.byref(count),C.byref(ordering))
        if rectangles:x.XFree(rectangles)
        return count.value==0
    finally:x.XCloseDisplay(display)

def matching_pixels(raw):
    return sum(any(max(abs(a-b) for a,b in zip(raw[i:i+3],color))<=8 for color in PALETTE) for i in range(0,len(raw),3))

def read_state(path):return json.loads(path.read_text())

class GhostProof:
    def __init__(self,root,pid,window,state,button,entry):
        self.root=pathlib.Path(root);self.pid=pid;self.window=window;self.state=pathlib.Path(state);self.release=threading.Event();self.clicked=threading.Event();self.second_seen=threading.Event();self.cancelled=threading.Event();self.done=threading.Event();self.failure=None;self.visible=None;self.worker=None
        assert os.environ.get('FREEFALL_VERIFY_ROOT')==str(self.root) and os.environ.get('DISPLAY','').startswith(':') and os.geteuid()!=0
        assert not windows(),'Ghost visible before original consent'
        self.button=tuple(button);self.entry=tuple(entry);self.probe=None;self.capture_out=None
    def samples(self):
        try:return [json.loads(x) for x in self.capture_file.read_text().splitlines() if x.endswith('}')]
        except (OSError,json.JSONDecodeError):return []
    def arm(self):
        assert not windows(),'Ghost visible before synthetic accepted action'
        self.baseline_pointer=pointer();self.baseline_focus=proc('xdotool','getwindowfocus')
        probe=pathlib.Path(os.environ['FREEFALL_GHOST_CAPTURE_PROBE']).resolve(strict=True);assert probe.is_file() and os.access(probe,os.X_OK)
        self.capture_file=self.root/'proof'/'ghost-capture-samples.jsonl';self.capture_file.unlink(missing_ok=True)
        self.capture_out=self.capture_file.open('wb');self.probe=subprocess.Popen([str(probe),str(self.pid)],stdout=self.capture_out,stderr=subprocess.DEVNULL)
        until=time.monotonic()+12
        while time.monotonic()<until:
            if self.probe.poll() is not None:raise AssertionError('Private capture probe failed after consent')
            if self.samples():break
            time.sleep(.1)
        else:raise AssertionError('Private capture probe never produced actual target frame')
        assert all(v['matches']==0 for v in self.samples()),'Synthetic target already contains ghost palette; test cannot discriminate'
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
            end=time.monotonic()+45
            while time.monotonic()<end and not self.cancelled.is_set():
                current=windows()
                if current and read_state(self.state)['count']==1:
                    assert len(current)==1,'Multiple native ghost windows'
                    wid=current[0];x,y,w,h=geometry(wid);assert (w,h)==(48,48),'Unexpected native cursor scale in fixed Xvfb fixture'
                    bx,by,bw,bh=self.button;tip=(x+8,y+8);center=(bx+bw/2,by+bh/2)
                    if max(abs(a-b) for a,b in zip(tip,center))>3:
                        time.sleep(.025);continue
                    assert pointer()==self.baseline_pointer,'Original scoped AX action moved physical system pointer'
                    assert proc('xdotool','getwindowfocus')==self.baseline_focus,'Ghost stole native focus'
                    assert input_shape_empty(wid),'Ghost native X11 input region is not empty'
                    self.visible=time.time_ns()//1_000_000
                    shot=self.root/'proof'/'native-ghost-visible.png';subprocess.run(['import','-window','root',str(shot)],stderr=subprocess.DEVNULL,check=True,timeout=2)
                    raw=subprocess.check_output(['convert',str(shot),'-crop',f'{w}x{h}+{x}+{y}','+repage','-depth','8','rgb:-'],stderr=subprocess.DEVNULL,timeout=2)
                    assert len(raw)==w*h*3 and matching_pixels(raw)>=20,'Native cursor not actually painted'
                    # Wait for an independently captured target-only frame wholly inside verified visibility.
                    cend=time.monotonic()+.35
                    while time.monotonic()<cend:
                        if windows()!=[wid]:raise AssertionError('Ghost disappeared before capture exclusion proof')
                        now=time.time_ns()//1_000_000
                        samples=[s for s in self.samples() if s['begin']>=self.visible and s['end']<=now]
                        if samples:
                            assert all(s['matches']==0 for s in samples),'Ghost appeared in exact original private capture backend output'
                            break
                        time.sleep(.015)
                    else:raise AssertionError('Did not obtain target-only frame while ghost was visible')
                    # Explicit physical fixture click only: point lies within painted body and button.
                    click=(tip[0]+5,tip[1]+5);assert bx<=click[0]<bx+bw and by<=click[1]<by+bh
                    assert windows()==[wid],'Ghost disappeared before click-through'
                    subprocess.run(['xdotool','mousemove',str(click[0]),str(click[1]),'click','1'],check=True,timeout=2)
                    until=time.monotonic()+1.2
                    while time.monotonic()<until:
                        if read_state(self.state)['count']==2:break
                        time.sleep(.015)
                    else:raise AssertionError('Explicit physical click through visible ghost did not reach independent fixture')
                    subprocess.run(['xdotool','mousemove',str(self.baseline_pointer[0]),str(self.baseline_pointer[1])],check=True,timeout=2)
                    assert pointer()==self.baseline_pointer
                    print('PASS native ghost: real AX action hotspot within 3px; 48px exact window; pointer unchanged; no focus steal; X11 input shape empty; visible cursor pixels; original independent private capture excludes cursor; explicit physical click increments fixture once',flush=True)
                    self.clicked.set()
                    second_end=time.monotonic()+35
                    while time.monotonic()<second_end and not self.cancelled.is_set():
                        current=windows()
                        if current and read_state(self.state)['text']=='SYNTHETIC OK':
                            assert len(current)==1
                            gx,gy,gw,gh=geometry(current[0]); ex,ey,ew,eh=self.entry
                            if (gw,gh)==(48,48) and max(abs(gx+8-(ex+ew/2)),abs(gy+8-(ey+eh/2)))<=3:
                                assert pointer()==self.baseline_pointer,'Second scoped AX action moved physical system pointer'
                                assert input_shape_empty(current[0]),'Second ghost input region not empty'
                                assert (gx,gy)!=(x,y),'Ghost did not reach independent second widget location'
                                second=self.root/'proof'/'native-ghost-second.png'
                                subprocess.run(['import','-window','root',str(second)],stderr=subprocess.DEVNULL,check=True,timeout=2)
                                raw=subprocess.check_output(['convert',str(second),'-crop',f'{gw}x{gh}+{gx}+{gy}','+repage','-depth','8','rgb:-'],stderr=subprocess.DEVNULL,timeout=2)
                                assert len(raw)==gw*gh*3 and matching_pixels(raw)>=20,'Second cursor not actually painted'
                                print('PASS native ghost second genuine state: exact independent entry hotspot, distinct real position, unchanged pointer, transparent input',flush=True)
                                self.second_seen.set();self.done.set();return
                        time.sleep(.02)
                    raise AssertionError('No real authenticated ghost over independent actual entry after core action')
                time.sleep(.02)
            raise AssertionError('No real authenticated ghost over independent actual button after core action')
        except Exception as e:self.failure=e;self.clicked.set();self.second_seen.set();self.done.set()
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

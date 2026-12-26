import json,pathlib,subprocess,threading,time
from verify_ghost_overlay import windows,painted_windows,geometry,pointer,proc,input_shape_empty,matching_pixels,wait_native_paint,save_native_crop

class RealGhostEvidence:
    def __init__(self,root,state,label,rect):
        self.root=pathlib.Path(root);self.state=pathlib.Path(state);self.label=label;self.rect=tuple(rect);self.done=threading.Event();self.stop=threading.Event();self.observed=None;self.error=None;self.worker=None
        assert not windows(),'Real-model ghost visible before action'
    def arm(self):
        self.baseline_pointer=pointer();self.baseline_focus=proc('xdotool','getwindowfocus')
        self.worker=threading.Thread(target=self.monitor,daemon=True);self.worker.start()
    def monitor(self):
        try:
            end=time.monotonic()+300
            bx,by,bw,bh=self.rect;center=(bx+bw/2,by+bh/2)
            while not self.stop.is_set() and time.monotonic()<end:
                current=painted_windows();snapshot=json.loads(self.state.read_text());value=snapshot['state']['controls'].get(self.label) if 'state' in snapshot else snapshot.get('count') if self.label=='Add one' else None
                if current and value==1:
                    assert len(current)==1,'Multiple actual native ghosts'
                    wid=current[0];x,y,w,h=geometry(wid)
                    if (w,h)!=(48,48):raise AssertionError('Unexpected ghost native geometry')
                    tip=(x+8,y+8)
                    if max(abs(a-b) for a,b in zip(tip,center))<=3:
                        assert pointer()==self.baseline_pointer,'Actual model-triggered scoped semantic action moved physical pointer'
                        assert proc('xdotool','getwindowfocus')==self.baseline_focus,'Actual ghost stole focus'
                        assert input_shape_empty(wid),'Actual ghost input shape not empty'
                        raw,_=wait_native_paint(wid,(x,y,w,h),'Actual model ghost not visibly painted')
                        assert pointer()==self.baseline_pointer,'Actual model-triggered scoped semantic action moved physical pointer'
                        assert proc('xdotool','getwindowfocus')==self.baseline_focus,'Actual ghost stole focus'
                        assert input_shape_empty(wid),'Actual ghost input shape not empty'
                        save_native_crop(self.root/'actual-model-ghost.png',raw)
                        assert len(raw)==w*h*3 and matching_pixels(raw)>=20,'Actual model ghost not visibly painted'
                        self.observed={'hotspot':tip,'widget_center':center,'width':w,'height':h,'physical_pointer_unchanged':True,'focus_unchanged':True,'input_shape_empty':True,'actual_painted_pixels':True}
                        return
                time.sleep(.025)
        except Exception as e:self.error=type(e).__name__
        finally:self.done.set()
    def finish(self,actual_click):
        self.stop.set();self.done.wait(4)
        if actual_click:
            deadline=time.monotonic()+3
            while windows() and time.monotonic()<deadline:time.sleep(.05)
            if windows():self.error='GhostNotClearedAfterActualTask'
        return {'observed':bool(self.observed),'proof':self.observed,'error':self.error,'actual_click':bool(actual_click),'passed':bool(actual_click and self.observed and not self.error)}

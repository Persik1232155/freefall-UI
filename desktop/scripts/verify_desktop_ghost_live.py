import json,pathlib,subprocess,threading,time,base64
from verify_ghost_overlay import windows,painted_windows,geometry,pointer,proc,input_shape_empty,matching_pixels,wait_native_paint

class DesktopGhostMonitor:
 def __init__(self,states,rects):
  self.states=states;self.rects=rects;self.evidence={};self.error=None;self.stop=threading.Event();self.started=threading.Event();self.done=threading.Event();assert not windows()
  self.pointer=pointer();self.focus=proc('xdotool','getwindowfocus','-f');self.worker=threading.Thread(target=self.monitor,daemon=True);self.worker.start();assert self.started.wait(2)
 def monitor(self):
  self.started.set()
  try:
   while not self.stop.is_set():
    visible=painted_windows()
    if visible:
     assert len(visible)==1,'multiple_native_ghosts';w=visible[0];r=geometry(w);assert r[2:]==(48,48),'native_cursor_size';tip=(r[0]+8,r[1]+8)
     hits=[i for i,(x,y,a,b) in enumerate(self.rects) if max(abs(tip[0]-(x+a/2)),abs(tip[1]-(y+b/2)))<=3]
     assert len(hits)==1,'native_cursor_not_grounded';i=hits[0];assert json.loads(self.states[i].read_text())['count']>=1,'cursor_before_actual_action'
     assert pointer()==self.pointer and proc('xdotool','getwindowfocus','-f')==self.focus and input_shape_empty(w),'native_pointer_focus_input_changed'
     if i not in self.evidence:
      raw,at=wait_native_paint(w,r,'Desktop cursor not actually painted');assert len(raw)==48*48*3 and matching_pixels(raw)>=20
      assert pointer()==self.pointer and proc('xdotool','getwindowfocus','-f')==self.focus and input_shape_empty(w)
      self.evidence[i]={'rect':r,'tip':tip,'widget':self.rects[i],'pixels':matching_pixels(raw),'painted_at_ms':at};print('DESKTOP_GHOST_ACTUAL_PAINT '+json.dumps({'index':i,**self.evidence[i]},separators=(',',':')),flush=True)
    time.sleep(.025)
  except Exception as e:self.error=type(e).__name__+':'+str(e)[:100]
  finally:self.done.set()
 def finish(self,required):
  self.stop.set();assert self.done.wait(3),'native_ghost_monitor_did_not_finish';assert not self.error,self.error
  assert not windows(),'native_ghost_visible_after_owned_cleanup';assert pointer()==self.pointer and proc('xdotool','getwindowfocus','-f')==self.focus
  assert set(required)<=set(self.evidence),'actual_action_without_native_painted_cursor';print('DESKTOP_GHOST_ACTUAL_PASS '+json.dumps({'required':required,'observed':list(self.evidence),'physical_pointer_unchanged':True,'focus_unchanged':True,'native_empty_input':True,'hidden_after':True},separators=(',',':')),flush=True);return self.evidence

def verify_capture_exclusion(message,rects):
 assert not windows(),'native_ghost_mapped_when_next_model_request_arrived'
 images=[part['image_url']['url'] for part in message['content'] if part.get('type')=='image_url'];assert images
 for image in images:
  raw=base64.b64decode(image.split(',',1)[1],validate=True);size=subprocess.check_output(['identify','-format','%wx%h','-'],input=raw,timeout=10).decode();assert size=='1280x1024','unexpected_exact_native_frame_size'
  for x,y,w,h in rects:
   left=round(x+w/2)-8;top=round(y+h/2)-8;data=subprocess.check_output(['convert','-','-crop',f'48x48+{left}+{top}','+repage','-depth','8','rgb:-'],input=raw,timeout=10)
   assert len(data)==48*48*3 and matching_pixels(data)<20,'virtual_cursor_pixels_in_model_capture'
 print('DESKTOP_GHOST_CAPTURE_EXCLUDED '+json.dumps({'images':len(images),'actual_window_unmapped':True,'palette_pixels_absent':True}),flush=True)

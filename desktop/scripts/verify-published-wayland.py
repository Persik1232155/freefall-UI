import os,pathlib,subprocess,time,signal,json,stat
from gi.repository import Gio,GLib
from verify_native_accessibility import descendants
root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT']);home=pathlib.Path(os.environ['HOME']);assert home==root/'home' and os.geteuid()!=0 and not os.getenv('DISPLAY')
assert {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
socket=pathlib.Path(os.environ['XDG_RUNTIME_DIR'])/os.environ['WAYLAND_DISPLAY'];assert stat.S_ISSOCK(socket.stat().st_mode)
session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
session.call_sync('org.a11y.Bus','/org/a11y/bus','org.freedesktop.DBus.Properties','Set',GLib.Variant('(ssv)',('org.a11y.Status','IsEnabled',GLib.Variant('b',True))),None,Gio.DBusCallFlags.NONE,4000,None)
address=session.call_sync('org.a11y.Bus','/org/a11y/bus','org.a11y.Bus','GetAddress',None,None,Gio.DBusCallFlags.NONE,4000,None).unpack()[0]
conn=Gio.DBusConnection.new_for_address_sync(address,Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT|Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,None,None)
def call(ref,iface,method,args=None):return conn.call_sync(ref[0],ref[1],iface,method,args,None,Gio.DBusCallFlags.NONE,300,None).unpack()
def pid(ref):return call(('org.freedesktop.DBus','/org/freedesktop/DBus'),'org.freedesktop.DBus','GetConnectionUnixProcessID',GLib.Variant('(s)',(ref[0],)))[0]
with (root/'app.log').open('wb') as log:p=subprocess.Popen([os.environ['FREEFALL_VERIFY_APP']],cwd=root,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
try:
 prompt='Synthetic blocked Wayland task';label='Desktop Background is not supported on Wayland or Hyprland.';generic='Whole-desktop background control is not available on this system. No task can start.';changed=False;deadline=time.monotonic()+80;seen=False
 while time.monotonic()<deadline:
  assert p.poll() is None,'published Wayland app exited before actual WebView';own=descendants(p.pid);q=[]
  for ref in call(('org.a11y.atspi.Registry','/org/a11y/atspi/accessible/root'),'org.a11y.atspi.Accessible','GetChildren')[0]:
   try:
    if pid(ref) in own:q.append(ref)
   except GLib.Error:pass
  visited=set();starts=[];edit=None;reason=False;readback=False
  while q and len(visited)<350:
   ref=tuple(q.pop(0))
   if ref in visited:continue
   visited.add(ref)
   try:
    if pid(ref) not in own:continue
    q.extend(call(ref,'org.a11y.atspi.Accessible','GetChildren')[0]);name=call(ref,'org.freedesktop.DBus.Properties','Get',GLib.Variant('(ss)',('org.a11y.atspi.Accessible','Name')))[0];flags=call(ref,'org.a11y.atspi.Accessible','GetState')[0];interfaces=call(ref,'org.a11y.atspi.Accessible','GetInterfaces')[0]
    if not flags or not flags[0]&(1<<25):continue
    text=call(ref,'org.a11y.atspi.Text','GetText',GLib.Variant('(ii)',(0,-1)))[0] if 'org.a11y.atspi.Text' in interfaces else ''
    if any(v in w for v in (label,generic) for w in (name,text) if isinstance(w,str)):reason=True
    if name=='Start' and 'org.a11y.atspi.Action' in interfaces:starts.append(bool(flags[0]&(1<<8)))
    if name=='Your task' and 'org.a11y.atspi.EditableText' in interfaces:edit=ref;readback=text==prompt
   except GLib.Error:pass
  if edit and not changed:
   changed=call(edit,'org.a11y.atspi.EditableText','SetTextContents',GLib.Variant('(s)',(prompt,)))[0] is True;time.sleep(.4);continue
  if changed and readback and reason and starts:
   assert not any(starts),'unsafe whole-desktop Start enabled under actual Wayland';seen=True;break
  time.sleep(.25)
 assert seen,'actual owned Wayland GUI blocked-control evidence unavailable'
 print('NEW_NATIVE_WAYLAND_FAIL_CLOSED_PASS '+json.dumps({'actual_compositor_socket':True,'exact_synthetic_prompt_readback':True,'desktop_start_enabled':False,'visible_block_reason':True,'actual_hyprland':False},separators=(',',':')),flush=True)
finally:
 if p.poll() is None:
  os.killpg(p.pid,signal.SIGTERM)
  try:p.wait(7)
  except subprocess.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);p.wait(5)

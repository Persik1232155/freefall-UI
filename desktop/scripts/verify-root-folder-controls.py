import os,sys,pathlib,time,re,subprocess
from verify_direct_ui import DirectUI
from gi.repository import Gio,GLib
root=pathlib.Path(sys.argv[1]);fixture=pathlib.Path(sys.argv[2]);target=int(sys.argv[3])
assert os.geteuid()!=0 and list(fixture.iterdir())==[]
ui=DirectUI(root)
for _ in range(60):
    try:
        w=ui.xdo('search','--onlyvisible','--name','^FreefallFixtureFileManager$').split()
        if len(w)==1:break
    except subprocess.CalledProcessError:pass
    time.sleep(.25)
else:raise RuntimeError('Actual confined GTK target window not available')
wid=w[0];props=subprocess.check_output(['xprop','-id',wid,'_NET_WM_PID','WM_CLASS'],text=True)
assert re.search(r'_NET_WM_PID\(CARDINAL\) = '+str(target)+r'\s*$',props,re.M) and 'FreefallFixtureFileManager' in props
session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
addr=session.call_sync('org.a11y.Bus','/org/a11y/bus','org.a11y.Bus','GetAddress',None,None,Gio.DBusCallFlags.NONE,4000,None).unpack()[0]
conn=Gio.DBusConnection.new_for_address_sync(addr,Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT|Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,None,None)
def call(ref,interface,method,args=None):return conn.call_sync(ref[0],ref[1],interface,method,args,None,Gio.DBusCallFlags.NONE,1500,None).unpack()
def children(ref):return call(ref,'org.a11y.atspi.Accessible','GetChildren')[0]
def pid_of(ref):return call(('org.freedesktop.DBus','/org/freedesktop/DBus'),'org.freedesktop.DBus','GetConnectionUnixProcessID',GLib.Variant('(s)',(ref[0],)))[0]
for _ in range(30):
    roots=children(('org.a11y.atspi.Registry','/org/a11y/atspi/accessible/root'));q=[]
    for ref in roots:
        try:
            if pid_of(ref)==target:q.append(ref)
        except GLib.Error:pass
    observed=False;seen=set()
    while q and len(seen)<150:
        ref=tuple(q.pop(0))
        if ref in seen:continue
        seen.add(ref)
        try:
            if pid_of(ref)!=target:continue
            n=call(ref,'org.freedesktop.DBus.Properties','Get',GLib.Variant('(ss)',('org.a11y.atspi.Accessible','Name')))[0]
            role=call(ref,'org.a11y.atspi.Accessible','GetRoleName')[0];flags=call(ref,'org.a11y.atspi.Accessible','GetState')[0]
            if n=='New Folder' and role in ('push button','button') and flags[0]&(1<<25) and flags[0]&(1<<8):observed=True;break
            q.extend(children(ref))
        except GLib.Error:pass
    if observed:break
    time.sleep(.25)
else:raise RuntimeError('Exact confined GTK target not visible in private AT-SPI registry')
print('Actual exact confined target PID, X11 class and actionable New Folder independently observed in private AT-SPI',flush=True)
ui.xdo('windowmove',wid,200,120);ui.xdo('windowsize',wid,850,600);ui.xdo('windowraise',wid);ui.xdo('windowfocus',wid)
ui.click(*ui.locate('New Folder',(200,120,850,600),15))
ui.locate('Folder name',(200,120,850,600),15)
ui.xdo('type','--clearmodifiers','QA-FOLDER');ui.xdo('key','Return')
for _ in range(30):
    if (fixture/'QA-FOLDER').is_dir():break
    time.sleep(.2)
p=fixture/'QA-FOLDER'
assert list(fixture.iterdir())==[p] and not p.is_symlink() and list(p.iterdir())==[] and p.stat().st_uid==os.geteuid()
print('PASS: actual confined GTK user operation created precisely one empty synthetic directory, exact scoped accessible target; no LLM',flush=True)

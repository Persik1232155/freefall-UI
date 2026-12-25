import os,sys,pathlib,subprocess,re,time,json,signal,urllib.parse
from gi.repository import Gio,GLib
root=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT']);fixture=pathlib.Path(sys.argv[1]);ready=pathlib.Path(sys.argv[2])
assert fixture.parent==root and ready.parent==root and not fixture.exists() and not ready.exists() and os.geteuid()!=0
assert {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
fixture.mkdir(mode=0o700);home=root/'filemanager-private-home';home.mkdir(mode=0o700)
for d in ('config','data','cache','runtime','state'):(home/d).mkdir(mode=0o700)
helptext=subprocess.check_output(['/usr/bin/thunar','--help'],text=True,stderr=subprocess.STDOUT,timeout=10)
conn=Gio.bus_get_sync(Gio.BusType.SESSION,None)
for service in ('org.xfce.Thunar','org.xfce.FileManager'):
    owns=conn.call_sync('org.freedesktop.DBus','/org/freedesktop/DBus','org.freedesktop.DBus','NameHasOwner',GLib.Variant('(s)',(service,)),None,Gio.DBusCallFlags.NONE,4000,None).unpack()[0]
    assert owns is False,'Synthetic private D-Bus already has file-manager instance'
launch=['/usr/bin/thunar']+(['--new-window'] if '--new-window' in helptext else [])+['/workspace']
print('Confined actual Thunar starts normal supported '+('new-window' if '--new-window' in helptext else 'path-open')+' command on fresh private session bus',flush=True)
a11y=conn.call_sync('org.a11y.Bus','/org/a11y/bus','org.a11y.Bus','GetAddress',None,None,Gio.DBusCallFlags.NONE,4000,None).unpack()[0]
address=os.environ['DBUS_SESSION_BUS_ADDRESS'];xauth=pathlib.Path(os.environ['XAUTHORITY']).resolve();assert xauth.is_file()
args=['/usr/bin/bwrap','--die-with-parent','--new-session','--ro-bind','/usr','/usr','--dev','/dev','--proc','/proc','--tmpfs','/tmp','--ro-bind','/tmp/.X11-unix','/tmp/.X11-unix','--dir','/etc','--dir','/home','--bind',str(home),'/home/qa','--bind',str(fixture),'/workspace','--ro-bind',str(xauth),'/xauth']
for base,target in (('/bin','usr/bin'),('/sbin','usr/sbin'),('/lib','usr/lib'),('/lib64','usr/lib64')):
    if pathlib.Path('/'+target).exists():args+=['--symlink',target,base]
for p in ('/etc/fonts','/etc/ld.so.cache','/etc/passwd','/etc/group','/etc/localtime','/etc/mime.types','/etc/xdg','/etc/gtk-3.0'):
    if pathlib.Path(p).exists():args+=['--ro-bind',p,p]
parents={'/','/tmp','/usr','/etc','/dev','/proc','/home','/workspace'}
for bus in (address,a11y):
    if bus.startswith('unix:abstract='):continue
    match=re.match(r'^unix:path=([^,;]+)',bus);assert match,'Unsupported synthetic D-Bus address type'
    p=pathlib.Path(urllib.parse.unquote(match[1]));assert p.is_absolute() and p.is_socket(),'Synthetic D-Bus socket missing'
    for parent in reversed(p.parents):
        if str(parent) not in parents:args+=['--dir',str(parent)];parents.add(str(parent))
    args+=['--ro-bind',str(p),str(p)]
args+=['--clearenv','--setenv','HOME','/home/qa','--setenv','XDG_CONFIG_HOME','/home/qa/config','--setenv','XDG_DATA_HOME','/home/qa/data','--setenv','XDG_CACHE_HOME','/home/qa/cache','--setenv','XDG_STATE_HOME','/home/qa/state','--setenv','XDG_RUNTIME_DIR','/home/qa/runtime','--setenv','DISPLAY',os.environ['DISPLAY'],'--setenv','XAUTHORITY','/xauth','--setenv','DBUS_SESSION_BUS_ADDRESS',address,'--setenv','AT_SPI_BUS_ADDRESS',a11y,'--setenv','PATH','/usr/bin:/bin','--setenv','LANG','C.UTF-8','--setenv','NO_AT_BRIDGE','0','--setenv','GTK_A11Y','atspi','--setenv','GIO_USE_VFS','local','--setenv','GSETTINGS_BACKEND','memory','--chdir','/workspace','--']+launch
def child_of(pid,ancestor):
    seen=set()
    while pid>1 and pid not in seen:
        if pid==ancestor:return True
        seen.add(pid)
        try:pid=int(pathlib.Path(f'/proc/{pid}/stat').read_text().rsplit(')',1)[1].split()[1])
        except (OSError,ValueError,IndexError):return False
    return False
proc=subprocess.Popen(args,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True,start_new_session=True)
try:
    for _ in range(90):
        if proc.poll() is not None:raise RuntimeError('Confined Thunar failed to start (no unsandboxed fallback)')
        try:windows=subprocess.check_output(['xdotool','search','--onlyvisible','--class','Thunar'],text=True,stderr=subprocess.DEVNULL,timeout=3).split()
        except subprocess.CalledProcessError:windows=[]
        hits=[]
        for wid in windows:
            out=subprocess.check_output(['xprop','-id',wid,'_NET_WM_PID','WM_CLASS'],text=True,timeout=3)
            m=re.search(r'_NET_WM_PID\(CARDINAL\) = (\d+)',out)
            if m and 'Thunar' in out and child_of(int(m[1]),proc.pid):hits.append((wid,int(m[1])))
        if len(hits)==1:break
        time.sleep(.2)
    else:raise RuntimeError('Actual confined Thunar window unavailable or ambiguous')
    assert list(fixture.iterdir())==[]
    ready.write_text(json.dumps({'wid':hits[0][0],'pid':hits[0][1],'fixture':str(fixture),'initial_empty':True}));ready.chmod(0o600)
    while proc.poll() is None:time.sleep(.25)
finally:
    if proc.poll() is None:proc.terminate()
    try:proc.wait(5)
    except subprocess.TimeoutExpired:proc.kill();proc.wait()
    if proc.stderr:
        diagnostic=proc.stderr.read(12000).lower();known=['operation not permitted','permission denied','namespace','no such file','not found','cannot open display','failed to connect','failed to create','dbus','at-spi','gtk','error']
        if diagnostic:print('Confined Thunar static startup signatures='+repr([x for x in known if x in diagnostic]),flush=True)

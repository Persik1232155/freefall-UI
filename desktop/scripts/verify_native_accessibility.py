import os,pathlib,time,re
from gi.repository import Gio,GLib
def norm(s):return re.sub(r'[^a-z0-9]','',str(s).lower())
def descendants(root):
    parents={}
    for p in pathlib.Path('/proc').iterdir():
        if p.name.isdigit():
            try:parents[int(p.name)]=int((p/'stat').read_text().rsplit(')',1)[1].split()[1])
            except (OSError,ValueError,IndexError):pass
    owned={root};frontier={root}
    while frontier:
        frontier={p for p,parent in parents.items() if parent in frontier and p not in owned};owned.update(frontier)
    return owned
def actual_controls(window_pid,labels,read_search=False,expected_values=None):
    expected_values=expected_values or {}
    own=descendants(window_pid);session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    address=session.call_sync('org.a11y.Bus','/org/a11y/bus','org.a11y.Bus','GetAddress',None,None,Gio.DBusCallFlags.NONE,4000,None).unpack()[0]
    conn=Gio.DBusConnection.new_for_address_sync(address,Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT|Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,None,None)
    def call(ref,iface,method,args=None):return conn.call_sync(ref[0],ref[1],iface,method,args,None,Gio.DBusCallFlags.NONE,250,None).unpack()
    def pid(ref):return call(('org.freedesktop.DBus','/org/freedesktop/DBus'),'org.freedesktop.DBus','GetConnectionUnixProcessID',GLib.Variant('(s)',(ref[0],)))[0]
    def children(ref):return call(ref,'org.a11y.atspi.Accessible','GetChildren')[0]
    def name(ref):return call(ref,'org.freedesktop.DBus.Properties','Get',GLib.Variant('(ss)',('org.a11y.atspi.Accessible','Name')))[0]
    roots=children(('org.a11y.atspi.Registry','/org/a11y/atspi/accessible/root'));q=[]
    for ref in roots:
        try:
            if pid(ref) in own:q.append(ref)
        except GLib.Error:pass
    root_count=len(q);seen=set();hits=[];wanted={norm(x):x for x in labels}
    end=time.monotonic()+7
    while q and len(seen)<350 and time.monotonic()<end:
        ref=tuple(q.pop(0))
        if ref in seen:continue
        seen.add(ref)
        try:
            if pid(ref) not in own:continue
            n=norm(name(ref));role=call(ref,'org.a11y.atspi.Accessible','GetRoleName')[0];flags=call(ref,'org.a11y.atspi.Accessible','GetState')[0]
            if n in wanted:
                box=call(ref,'org.a11y.atspi.Component','GetExtents',GLib.Variant('(u)',(0,)))
                if len(box)==1 and isinstance(box[0],(list,tuple)):box=box[0]
                hit={'label':wanted[n],'role':role,'rect':list(box),'focused':bool(flags and flags[0]&(1<<12)),'enabled':bool(flags and flags[0]&(1<<8)),'showing':bool(flags and flags[0]&(1<<25)),'editable':bool(flags and flags[0]&(1<<7)),'focusable':bool(flags and flags[0]&(1<<11))}
                try:hit['interfaces']=[x.rsplit('.',1)[-1] for x in call(ref,'org.a11y.atspi.Accessible','GetInterfaces')[0] if x.rsplit('.',1)[-1] in ('Accessible','Action','EditableText','Text','Component')]
                except GLib.Error:hit['interfaces']=[]
                if read_search and n==norm('Find a provider') and (hit['editable'] or 'Text' in hit['interfaces'] or hit['focused']):
                    try:hit['search_exact']=call(ref,'org.a11y.atspi.Text','GetText',GLib.Variant('(ii)',(0,-1)))[0]=='OpenAI compatible'
                    except GLib.Error:hit['search_exact']=False
                expected=expected_values.get(hit['label'])
                if expected is not None and (hit['editable'] or 'Text' in hit['interfaces'] or hit['focused']):
                    try:hit['value_exact']=call(ref,'org.a11y.atspi.Text','GetText',GLib.Variant('(ii)',(0,-1)))[0]==expected
                    except GLib.Error:hit['value_exact']=False
                hits.append(hit)
            q.extend(children(ref))
        except GLib.Error:pass
    return {'owned_access_roots':root_count,'visited':len(seen),'hits':hits}

def normalized_text(s):return ' '.join(s.split())
def actual_visible_text(window_pid,expected,region,exact=False,max_height=810):
    own=descendants(window_pid);session=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    address=session.call_sync('org.a11y.Bus','/org/a11y/bus','org.a11y.Bus','GetAddress',None,None,Gio.DBusCallFlags.NONE,4000,None).unpack()[0]
    conn=Gio.DBusConnection.new_for_address_sync(address,Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT|Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,None,None)
    def call(ref,iface,method,args=None):return conn.call_sync(ref[0],ref[1],iface,method,args,None,Gio.DBusCallFlags.NONE,250,None).unpack()
    def pid(ref):return call(('org.freedesktop.DBus','/org/freedesktop/DBus'),'org.freedesktop.DBus','GetConnectionUnixProcessID',GLib.Variant('(s)',(ref[0],)))[0]
    def children(ref):return call(ref,'org.a11y.atspi.Accessible','GetChildren')[0]
    roots=children(('org.a11y.atspi.Registry','/org/a11y/atspi/accessible/root'));q=[]
    for ref in roots:
        try:
            if pid(ref) in own:q.append(ref)
        except GLib.Error:pass
    count=len(q);seen=set();found={k:False for k in expected};rx,ry,rw,rh=region;deadline=time.monotonic()+8
    while q and len(seen)<350 and time.monotonic()<deadline:
        ref=tuple(q.pop(0))
        if ref in seen:continue
        seen.add(ref)
        try:
            if pid(ref) not in own:continue
            q.extend(children(ref))
            flags=call(ref,'org.a11y.atspi.Accessible','GetState')[0]
            if not (flags and flags[0]&(1<<25)):continue
            box=call(ref,'org.a11y.atspi.Component','GetExtents',GLib.Variant('(u)',(0,)))
            if len(box)==1 and isinstance(box[0],(list,tuple)):box=box[0]
            if len(box)!=4:continue
            x,y,w,h=box
            if not (0<w<=1000 and 0<h<=max_height and rx<=x+w//2<rx+rw and ry<=y+h//2<ry+rh):continue
            name=call(ref,'org.freedesktop.DBus.Properties','Get',GLib.Variant('(ss)',('org.a11y.atspi.Accessible','Name')))[0]
            texts=[name]
            # Read text only from scoped modal nodes, and only compare supplied
            # expected synthetic strings. Never record the underlying text.
            try:
                interfaces=call(ref,'org.a11y.atspi.Accessible','GetInterfaces')[0]
                if any(a.endswith('.Text') for a in interfaces):
                    texts.append(call(ref,'org.a11y.atspi.Text','GetText',GLib.Variant('(ii)',(0,-1)))[0])
            except GLib.Error:pass
            for value in texts:
                if isinstance(value,str) and len(value)<=32000:
                    body=normalized_text(value)
                    for key in found:
                        if (body==normalized_text(key) if exact else normalized_text(key) in body):found[key]=True
            if all(found.values()):break
        except GLib.Error:pass
    return {'owned_access_roots':count,'visited':len(seen),'matches':found}

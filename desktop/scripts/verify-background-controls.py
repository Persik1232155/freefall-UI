import gi,json,os,pathlib,sys,tempfile
gi.require_version('Gtk','3.0')
from gi.repository import Gtk
p=pathlib.Path(sys.argv[1]);assert p.parent.is_dir() and not p.exists()
w=Gtk.Window(title='FreefallFixtureControls');w.set_wmclass('FreefallFixtureControls','FreefallFixtureControls');w.set_default_size(650,300)
box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=16,margin=24)
button=Gtk.Button(label='Add one');button.get_accessible().set_name('Add one')
entry=Gtk.Entry();entry.get_accessible().set_name('QA entry')
reference=Gtk.Entry();reference.set_text('UNCHANGED');reference.get_accessible().set_name('Unrelated reference')
flag=Gtk.CheckButton(label='Unrelated flag');counter=Gtk.Label(label='Count: 0')
count=0;entry_changes=0

def export():
    fd,tmp=tempfile.mkstemp(prefix='.controls-',dir=p.parent);os.fchmod(fd,0o600)
    with os.fdopen(fd,'w') as f:json.dump({'count':count,'text':entry.get_text(),'reference':reference.get_text(),'flag':flag.get_active(),'entry_changes':entry_changes},f)
    os.replace(tmp,p)
def clicked(*_):
    global count
    count+=1;counter.set_text('Count: '+str(count));export()
def typed(*_):
    global entry_changes
    entry_changes+=1;export()
button.connect('clicked',clicked);entry.connect('changed',typed);reference.connect('changed',lambda *_:export());flag.connect('toggled',lambda *_:export())
box.pack_start(Gtk.Label(label='Synthetic controls, no real data'),False,False,0);box.pack_start(button,False,False,0);box.pack_start(counter,False,False,0);box.pack_start(Gtk.Label(label='QA entry'),False,False,0);box.pack_start(entry,False,False,0);box.pack_start(reference,False,False,0);box.pack_start(flag,False,False,0)
w.add(box);w.connect('destroy',Gtk.main_quit);w.show_all();w.set_focus(None);export();Gtk.main()

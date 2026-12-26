import gi,sys,pathlib,json,os,tempfile
gi.require_version('Gtk','3.0')
from gi.repository import Gtk
p=pathlib.Path(sys.argv[1]);label=sys.argv[2];x=int(sys.argv[3]);w=Gtk.Window(title=label);w.set_default_size(360,120);w.move(x,855);b=Gtk.Button(label=label);b.get_accessible().set_name(label);count=0
def write():
 fd,tmp=tempfile.mkstemp(dir=p.parent);os.fchmod(fd,0o600)
 with os.fdopen(fd,'w') as f:json.dump({'count':count},f)
 os.replace(tmp,p)
def click(*_):
 global count
 count+=1;write()
b.connect('clicked',click);w.add(b);w.connect('destroy',Gtk.main_quit);w.show_all();w.set_focus(None);write();Gtk.main()

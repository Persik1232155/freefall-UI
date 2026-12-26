import gi,pathlib,sys
gi.require_version('Gtk','3.0')
from gi.repository import Gtk
out=pathlib.Path(sys.argv[1])
w=Gtk.Window(title='FreefallFixtureEditor')
w.set_wmclass('FreefallFixtureEditor','FreefallFixtureEditor')
w.set_default_size(650,300)
box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=16,margin=24)
label=Gtk.Label(label='Synthetic text editor. Type into the field below.')
entry=Gtk.Entry();entry.get_accessible().set_name('QA editor')
entry.connect('changed',lambda e:out.write_text(e.get_text()))
box.pack_start(label,False,False,0);box.pack_start(entry,False,False,0)
w.add(box);w.connect('destroy',Gtk.main_quit);w.show_all();entry.grab_focus();Gtk.main()

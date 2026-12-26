import os,sys,pathlib
import gi
gi.require_version('Gtk','3.0')
from gi.repository import Gtk
p=pathlib.Path(sys.argv[1]);x=int(sys.argv[2]);secret=sys.argv[3]=='unknown'
w=Gtk.Window(title='Synthetic unknown surface' if secret else 'Synthetic X11 fixture');w.set_default_size(340,220);w.move(x,100);w.connect('destroy',Gtk.main_quit)
if secret:
    css=Gtk.CssProvider();css.load_from_data(b'window { background: #e800b0; }');w.get_style_context().add_provider(css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
else:
    b=Gtk.Button(label='Fixture action');b.connect('clicked',lambda *_:p.write_text(str(int(p.read_text())+1)));w.add(b)
p.write_text('0');w.show_all();Gtk.main()

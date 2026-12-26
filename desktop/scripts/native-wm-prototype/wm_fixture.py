import os,sys,json
import gi
gi.require_version("Gtk","3.0")
gi.require_version("Gdk","3.0")
from gi.repository import Gtk,Gdk,GLib
name,path,x,y,color=sys.argv[1:]
GLib.set_prgname("native-wm-"+name)
win=Gtk.Window(title="Native WM fixture "+name)
win.set_visual(Gdk.Screen.get_default().get_system_visual())
win.set_decorated(True)
win.set_default_size(350,240)
win.move(int(x),int(y))
count=0
def save():
    with open(path+".new","w") as f:json.dump({"pid":os.getpid(),"count":count},f)
    os.replace(path+".new",path)
def clicked(_):
    global count
    count+=1
    save()
box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=4)
win.add(box)
button=Gtk.Button(label="Fixture action "+name)
button.connect("clicked",clicked)
box.pack_start(button,False,False,8)
area=Gtk.EventBox()
css=Gtk.CssProvider()
css.load_from_data(("eventbox { background-color: #"+color+"; }").encode())
area.get_style_context().add_provider(css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
box.pack_start(area,True,True,0)
win.show_all()
save()
Gtk.main()

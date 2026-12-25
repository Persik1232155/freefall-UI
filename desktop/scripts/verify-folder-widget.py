"""Actual synthetic GTK directory browser; writes only cwd via dir_fd."""
import os,re,sys,pathlib
import gi
gi.require_version('Gtk','3.0')
from gi.repository import Gtk
assert os.getcwd()=='/workspace' and os.geteuid()!=0
assert {l.split(':',1)[0].strip() for l in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in l}=={'lo'}
dirfd=os.open('.',os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
window=Gtk.Window(title='FreefallFixtureFileManager')
window.set_wmclass('FreefallFixtureFileManager','FreefallFixtureFileManager')
window.set_default_size(850,600)
window.connect('destroy',Gtk.main_quit)
box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=16);box.set_margin_top(24);box.set_margin_bottom(24);box.set_margin_start(24);box.set_margin_end(24)
window.add(box)
heading=Gtk.Label(label='Files · Empty test workspace',xalign=0);box.pack_start(heading,False,False,0)
create=Gtk.Button(label='New Folder');box.pack_start(create,False,False,0)
scroller=Gtk.ScrolledWindow(); listing=Gtk.ListBox();scroller.add(listing);box.pack_start(scroller,True,True,0)
def refresh():
    for child in listing.get_children():listing.remove(child)
    for name in sorted(os.listdir(dirfd)):listing.add(Gtk.Label(label=name,xalign=0))
    if not os.listdir(dirfd):listing.add(Gtk.Label(label='No files or folders',xalign=0))
    listing.show_all()
def new_folder(_):
    dialog=Gtk.Dialog(title='Create folder',transient_for=window,modal=True)
    label=Gtk.Label(label='Folder name',xalign=0);entry=Gtk.Entry();entry.get_accessible().set_name('Folder name')
    label.set_mnemonic_widget(entry)
    content=dialog.get_content_area();content.set_spacing(12);content.set_border_width(18);content.pack_start(label,False,False,0);content.pack_start(entry,False,False,0)
    error=Gtk.Label(xalign=0);content.pack_start(error,False,False,0)
    dialog.add_button('Cancel',Gtk.ResponseType.CANCEL);button=dialog.add_button('Create',Gtk.ResponseType.OK)
    dialog.set_default_response(Gtk.ResponseType.OK);entry.set_activates_default(True);dialog.show_all();entry.grab_focus()
    while dialog.run()==Gtk.ResponseType.OK:
        name=entry.get_text()
        # Generic safe single directory name, not the expected test answer.
        if not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9 _.-]{0,63}',name) or name in ('.','..'):
            error.set_text('Choose a single folder name.');continue
        try:os.mkdir(name,mode=0o700,dir_fd=dirfd)
        except OSError:error.set_text('Could not create folder.');continue
        break
    dialog.destroy();refresh()
create.connect('clicked',new_folder);refresh();window.show_all();Gtk.main();os.close(dirfd)

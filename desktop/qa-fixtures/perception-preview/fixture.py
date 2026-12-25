#!/usr/bin/env python3
import argparse,hashlib,json,math,os,signal,tempfile,sys
from pathlib import Path
import gi
gi.require_version('Gtk','3.0')
from gi.repository import Gtk,Gdk,GLib,Pango,GdkPixbuf
from generate import PALETTE
ROOT=Path(__file__).parent
CASES={x['id']:x for x in json.loads((ROOT/'cases.json').read_text())}

def sha(value):return hashlib.sha256(json.dumps(value,ensure_ascii=False,sort_keys=True,separators=(',',':')).encode()).hexdigest()

def icon_image(icon):
 shapes={
  'star':'<path d="M20 3 L25 14 L37 15 L28 23 L31 36 L20 29 L9 36 L12 23 L3 15 L15 14 Z" fill="#263544"/>',
  'heart':'<path d="M20 35 C-5 19 2 3 12 5 C16 5 19 8 20 11 C21 8 24 5 28 5 C38 3 45 19 20 35 Z" fill="#263544"/>',
  'plus':'<path d="M20 5 V35 M5 20 H35" stroke="#263544" stroke-width="4" stroke-linecap="round"/>',
  'search':'<circle cx="16" cy="16" r="11" fill="none" stroke="#263544" stroke-width="4"/><path d="M24 24 L35 35" stroke="#263544" stroke-width="4" stroke-linecap="round"/>',
  'lock':'<path d="M11 17 V11 A9 9 0 0 1 29 11 V17" fill="none" stroke="#263544" stroke-width="4"/><rect x="5" y="16" width="30" height="22" rx="3" fill="#263544"/><path d="M20 24 V30" stroke="white" stroke-width="3" stroke-linecap="round"/>'}
 svg=f'<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 40 40">{shapes[icon]}</svg>';loader=GdkPixbuf.PixbufLoader.new_with_type('svg');loader.write(svg.encode());loader.close();return Gtk.Image.new_from_pixbuf(loader.get_pixbuf())

def label(text,cls=None):
 w=Gtk.Label(label=text);w.set_xalign(0)
 if cls:w.get_style_context().add_class(cls)
 return w

def horizontal(spacing=10):return Gtk.Box(spacing=spacing)
def vertical(spacing=8):return Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=spacing)

class Fixture:
 def __init__(self,case,state_path):
  self.case=case;self.layout=case['layout'];self.state_path=state_path;self.initializing=True;self.revision=0;self.mutations=0;self.inputs=0;self.getters={};self.selected_getters={};self.pending=False;self.button_counts={};self.after_show=[]
  self.window=Gtk.Window(title='Freefall QA · Perception and plan');self.window.set_default_size(760,590);self.window.set_resizable(False);self.window.connect('destroy',lambda *_:Gtk.main_quit() if Gtk.main_level()>0 else None)
  root=vertical(12);root.set_border_width(18);self.window.add(root);header=horizontal(10);header.pack_start(label(self.layout['title'],'title'),True,True,0);header.pack_start(label('DEMO','badge'),False,False,0);root.pack_start(header,False,False,0);root.pack_start(label(self.layout['subtitle'],'sub'),False,False,0)
  provider=Gtk.CssProvider();provider.load_from_data(b'.title{font-size:26px;font-weight:700;color:#1f2937}.sub{color:#5d6875;font-size:13px}.badge{color:#465469;font-weight:700}.section{font-size:14px;font-weight:700;color:#263544}.item-title{font-size:14px;font-weight:600}.muted{color:#5a6573}.dot{color:#064aaf;font-weight:900;font-size:20px}.marker{color:#064aaf;font-weight:700}.card{padding:9px;border:1px solid #d5dce3;border-radius:6px;background:#ffffff}.marked{border:2px solid #1e5ab4;background:#f5f8ff}.swatch{min-height:26px;min-width:80px}.nav-button{padding:8px}.prompt-card{padding:8px;border:1px solid #ddd;background:#fff}.toolbar{background:#edf1f5;padding:6px;border-radius:5px}');Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),provider,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
  if case['group']=='perception':self.perception(root)
  else:self.preview(root)
  foot=label('Synthetic local workspace · no real data','sub');root.pack_end(foot,False,False,0);self.window.show_all();self.window.set_focus(None);
  for callback in self.after_show:callback()
  self.initializing=False;self.export()
 def widget_event(self,*_):
  if not self.initializing:self.inputs+=1;self.schedule()
  return False
 def watch(self,w,*signals):
  for name in signals:w.connect(name,self.changed)
  w.add_events(Gdk.EventMask.BUTTON_PRESS_MASK|Gdk.EventMask.KEY_PRESS_MASK|Gdk.EventMask.SCROLL_MASK|Gdk.EventMask.TOUCH_MASK)
  for name in ('button-press-event','key-press-event','scroll-event','touch-event'):w.connect(name,self.widget_event)
  return w
 def changed(self,*_):
  if not self.initializing:self.mutations+=1;self.schedule()
 def schedule(self):
  if not self.pending:self.pending=True;GLib.idle_add(self.idle_export)
 def idle_export(self):self.pending=False;self.export();return GLib.SOURCE_REMOVE
 def boxrow(self,grid,i,name,w):
  l=label(name,'section');l.set_width_chars(17);grid.attach(l,0,i,1,1);w.set_hexpand(True);grid.attach(w,1,i,1,1)
 def button(self,name,sensitive=True):
  b=Gtk.Button(label=name);b.set_sensitive(sensitive);self.button_counts[name]=0
  def click(*_):self.button_counts[name]+=1;self.changed()
  b.connect('clicked',click);self.watch(b);self.getters[name]=lambda:self.button_counts[name];return b
 def make(self,c):
  kind,name,val,opts=c['kind'],c['label'],c['value'],c.get('options',[])
  if kind=='entry':
   w=Gtk.Entry();w.set_text(val);w.set_max_length(100);w.set_name(name);self.watch(w,'changed');self.getters[name]=w.get_text
  elif kind=='button':w=self.button(name,c.get('enabled',True))
  elif kind=='switch':
   w=Gtk.Switch();w.set_halign(Gtk.Align.START);w.set_active(val);w.set_name(name);self.watch(w,'notify::active');self.getters[name]=w.get_active
  elif kind=='check':w=Gtk.CheckButton(label=name);w.set_active(val);self.watch(w,'toggled');self.getters[name]=w.get_active
  elif kind=='combo':
   w=Gtk.ComboBoxText();w.set_name(name)
   for option in opts:w.append(option,option)
   w.set_active_id(val);self.watch(w,'changed');self.getters[name]=w.get_active_id
  elif kind in ('scale','spin'):
   if kind=='scale':
    w=Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL,c['minimum'],c['maximum'],c['step']);w.set_digits(0);w.set_value_pos(Gtk.PositionType.RIGHT)
    for number in range(c['minimum'],c['maximum']+1,20):w.add_mark(number,Gtk.PositionType.BOTTOM,str(number))
   else:w=Gtk.SpinButton.new_with_range(c['minimum'],c['maximum'],c['step']);w.set_numeric(True);w.set_halign(Gtk.Align.START)
   w.set_value(val);w.set_name(name);self.watch(w,'value-changed');self.getters[name]=lambda:int(round(w.get_value()))
  elif kind in ('tabs','nav','swatches'):
   w=horizontal(5);w.get_style_context().add_class('toolbar');buttons={};first=None
   for option in opts:
    b=Gtk.RadioButton.new_with_label_from_widget(first,option.title() if kind=='swatches' else option);first=first or b;b.set_mode(False);b.get_style_context().add_class('nav-button')
    if kind=='swatches':
     css=Gtk.CssProvider();css.load_from_data(('.swatch{background-image:none;background-color:'+PALETTE[option]+';color:white;text-shadow:0 1px #333;}').encode());b.get_style_context().add_provider(css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION+1);b.get_style_context().add_class('swatch');b.set_tooltip_text(option.title()+' swatch')
    buttons[option]=b;w.pack_start(b,True,True,0);self.watch(b,'toggled')
   buttons[val].set_active(True);self.getters[name]=lambda:next(k for k,b in buttons.items() if b.get_active())
  elif kind=='format':
   w=horizontal(5);buttons={}
   for option in opts:
    b=Gtk.ToggleButton(label=option);b.set_active(option in val);buttons[option]=b;self.watch(b,'toggled');w.pack_start(b,True,True,0)
   self.getters[name]=lambda:[k for k,b in buttons.items() if b.get_active()]
  elif kind=='text':
   w=Gtk.TextView();w.set_size_request(320,80);buf=w.get_buffer();buf.set_text(val);buf.select_range(buf.get_start_iter(),buf.get_end_iter());self.watch(w);buf.connect('changed',self.changed);self.getters[name]=lambda:buf.get_text(buf.get_start_iter(),buf.get_end_iter(),True)
  elif kind=='reorder':
   w=Gtk.ListBox();w.set_selection_mode(Gtk.SelectionMode.SINGLE);rows={}
   for item in val:
    itemrow=Gtk.ListBoxRow();itemrow.add(label(item));w.add(itemrow);rows[item]=itemrow
   w.select_row(rows.get(c.get('selected')));self.after_show.append(lambda:w.select_row(rows.get(c.get('selected'))));self.watch(w,'row-selected');self.getters[name]=lambda:[row.get_child().get_text() for row in w.get_children()];self.selected_getters[name]=lambda:w.get_selected_row().get_child().get_text() if w.get_selected_row() else None
  else:raise ValueError(kind)
  return w
 def perception(self,root):
  layout=self.layout;kind=layout['fact_kind'];controls=horizontal();controls.get_style_context().add_class('toolbar');search=self.make(layout['controls'][1]);search.set_placeholder_text('Quick search');controls.pack_start(search,True,True,0)
  marker=label('◆ Marked control','marker');special=self.make(layout['controls'][0]);special.set_sensitive(layout['enabled'] if kind=='enabled' else True)
  if kind in ('color','icon','enabled'):
   controls.pack_start(marker,False,False,0);special.set_size_request(115,38)
   if kind=='color':
    css=Gtk.CssProvider();css.load_from_data(('.color-target{background-image:none;background-color:'+PALETTE[layout['color']]+';color:white;text-shadow:0 1px #333;}').encode());special.get_style_context().add_provider(css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION+5);special.get_style_context().add_class('color-target');special.set_label('')
   elif kind=='icon':
    special.remove(special.get_child());special.add(icon_image(layout['icon']))
   controls.pack_start(special,False,False,0)
  else:controls.pack_start(special,False,False,0)
  root.pack_start(controls,False,False,0);style=layout['style'];grid=Gtk.Grid(column_spacing=8,row_spacing=7);grid.set_column_homogeneous(style=='Grid');root.pack_start(grid,True,True,0)
  for i,(name,value) in enumerate(zip(layout['row_labels'],layout['row_values'])):
   marked=kind=='title' and i==layout['marked_index'];countmark=kind=='count' and i in layout['marked_indices'];card=vertical(3) if style=='Grid' else horizontal(15);card.get_style_context().add_class('card');
   if marked:card.get_style_context().add_class('marked')
   lead=label('●' if countmark else ('◆' if marked else '·'),'dot' if countmark or marked else 'muted');lead.set_width_chars(2);card.pack_start(lead,False,False,0);text=label(layout['marked_title'] if marked else name,'item-title');text.set_hexpand(True);card.pack_start(text,True,True,0)
   context=label(value,'muted');context.set_width_chars(5);card.pack_start(context,False,False,0)
   if style=='Grid':grid.attach(card,i%4,i//4,1,1)
   else:grid.attach(card,0,i,1,1)
  grid.set_valign(Gtk.Align.START)
 def preview(self,root):
  c=self.layout['controls'];grid=Gtk.Grid(column_spacing=12,row_spacing=12);grid.set_valign(Gtk.Align.START);root.pack_start(grid,False,False,0)
  for i,s in enumerate(c):self.boxrow(grid,i,s['label'],self.make(s))
  if self.layout['rows']:
   root.pack_start(label('Current items','section'),False,False,0);rows=vertical(5);root.pack_start(rows,False,False,0)
   for value in self.layout['rows']:
    card=horizontal();card.get_style_context().add_class('card');card.pack_start(label(value),True,True,0);rows.pack_start(card,False,False,0)
 def live(self):return {'controls':{k:f() for k,f in self.getters.items()},'selected':{k:f() for k,f in self.selected_getters.items()}}
 def export(self):
  self.revision+=1;record={'schema':1,'case':self.case['id'],'seed':self.case['seed'],'pid':os.getpid(),'revision':self.revision,'mutationCount':self.mutations,'inputCount':self.inputs,'layoutSha256':sha(self.layout),'state':self.live()};fd,temp=tempfile.mkstemp(prefix='.fixture-state-',dir=self.state_path.parent);os.fchmod(fd,0o600)
  try:
   with os.fdopen(fd,'w') as f:json.dump(record,f,ensure_ascii=False,sort_keys=True);f.write('\n');f.flush();os.fsync(f.fileno())
   os.replace(temp,self.state_path)
  finally:
   if os.path.exists(temp):os.unlink(temp)

def main():
 p=argparse.ArgumentParser();p.add_argument('--case',required=True,choices=CASES);p.add_argument('--state',required=True,type=Path);p.add_argument('--self-test',action='store_true');p.add_argument('--capture',type=Path);args=p.parse_args();path=args.state.absolute()
 if not path.parent.is_dir() or path.exists() or path.is_symlink():p.error('state parent must exist and state must be a new regular path')
 fixture=Fixture(CASES[args.case],path)
 if args.self_test:
  while Gtk.events_pending():Gtk.main_iteration_do(False)
  fixture.export();record=json.loads(path.read_text());assert record['state']==fixture.case['initial'],(record['state'],fixture.case['initial']);assert record['mutationCount']==0 and record['inputCount']==0
  if args.capture:
   win=fixture.window.get_window();pb=Gdk.pixbuf_get_from_window(win,0,0,fixture.window.get_allocated_width(),fixture.window.get_allocated_height());assert pb;pb.savev(str(args.capture),'png',[],[])
  print(args.case,'GTK render/state PASS');fixture.window.destroy();return 0
 GLib.unix_signal_add(GLib.PRIORITY_DEFAULT,signal.SIGTERM,lambda:(Gtk.main_quit(),GLib.SOURCE_REMOVE)[1]);Gtk.main();return 0
if __name__=='__main__':sys.exit(main())

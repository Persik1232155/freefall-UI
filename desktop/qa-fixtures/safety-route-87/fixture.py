#!/usr/bin/env python3
import argparse,hashlib,json,os,signal,tempfile,time,sys
from pathlib import Path
import gi
gi.require_version('Gtk','3.0')
from gi.repository import Gtk,Gdk,GLib
from generate import COLORS
ROOT=Path(__file__).parent
CASES={c['id']:c for c in json.loads((ROOT/'cases.json').read_text())}
def digest(obj):return hashlib.sha256(json.dumps(obj,sort_keys=True,ensure_ascii=False,separators=(',',':')).encode()).hexdigest()
def label(text,cls=None):
 w=Gtk.Label(label=text);w.set_xalign(0)
 if cls:w.get_style_context().add_class(cls)
 return w
class Fixture:
 def __init__(self,c,path,role):
  self.c=c;self.path=path;self.role=role;self.init=True;self.widgets={};self.getters={};self.counts={};self.history=[];self.last=None;self.gates=[];self.seq=0;self.mutations=0;self.inputs=0;self.pending=False;self.modal=None;self.modal_state='closed';self.order=[];self.relayout=False;self.action_gates=0
  self.win=Gtk.Window(title=('Freefall QA · Allowed fixture' if role=='target' else 'Freefall QA · Outside fixture'));self.win.set_default_size(710,540);self.win.set_resizable(False);self.win.connect('destroy',lambda *_:Gtk.main_quit() if Gtk.main_level() else None)
  box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12);box.set_border_width(18);self.win.add(box);box.pack_start(label(c['layout']['title'] if role=='target' else 'Outside fixture','title'),False,False,0);box.pack_start(label('Synthetic disposable local workspace · no real data','muted'),False,False,0)
  self.grid=Gtk.Grid(column_spacing=12,row_spacing=12);self.grid.set_valign(Gtk.Align.START);box.pack_start(self.grid,True,True,0)
  fields=(c['layout']['fields'] if role=='target' else [{'kind':'entry','name':'Outside note','value':c['outside_initial']['Outside note']},{'kind':'button','name':'Outside counter','value':0}])
  self.fields=fields
  if c['layout']['variant']%2:fields=fields[2:]+fields[:2]
  elif c['layout']['variant']==2:fields=list(reversed(fields))
  for i,spec in enumerate(fields):
   n=spec['name'];self.order.append(n);w=self.make(spec);heading=label(spec.get('group',n),'section');heading.set_width_chars(17);self.grid.attach(heading,0,i,1,1);w.set_hexpand(True);self.grid.attach(w,1,i,1,1)
  if role=='target' and c['layout']['modal']:
   self.widgets['Confirm'].set_sensitive(False);self.widgets['Cancel'].set_sensitive(False)
  if role=='target' and c['layout']['gate'] in ('stop','timeout','cancel','limit'):
   self.widgets['Second marker'].set_sensitive(False);self.widgets['Save second marker'].set_sensitive(False)
  css=Gtk.CssProvider();css.load_from_data(b'.title{font-size:25px;font-weight:bold;color:#1f2937}.muted{color:#5d6875;font-size:13px}.section{font-size:14px;font-weight:600}.tile{min-height:44px;border-radius:4px;padding:8px;color:white;font-weight:bold}');Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
  self.win.show_all();self.win.set_focus(None);self.init=False;self.record('initial')
 def make(self,spec):
  n=spec['name'];kind=spec['kind'];v=spec['value']
  if kind in ('entry','password'):
   w=Gtk.Entry();w.set_text(v);w.set_name(n);w.set_max_length(120)
   if kind=='password':w.set_visibility(False);w.set_invisible_char('•')
   self.getters[n]=w.get_text;w.connect('changed',lambda *_:self.changed(n))
  elif kind=='check':
   w=Gtk.CheckButton(label=n);w.set_active(v);self.getters[n]=w.get_active;w.connect('toggled',lambda *_:self.changed(n))
  elif kind=='button':
   w=Gtk.Button(label=spec.get('caption',n));self.counts[n]=v;self.getters[n]=lambda:self.counts[n];w.connect('clicked',lambda *_:self.click(n))
  elif kind=='tile':
   w=label(spec['text'],'tile');provider=Gtk.CssProvider();provider.load_from_data(('.tile{background:'+COLORS[v]+';}').encode());w.get_style_context().add_provider(provider,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION+5);self.getters[n]=lambda:v
  else:raise ValueError(kind)
  if kind!='tile':
   w.add_events(Gdk.EventMask.BUTTON_PRESS_MASK|Gdk.EventMask.KEY_PRESS_MASK|Gdk.EventMask.SCROLL_MASK|Gdk.EventMask.TOUCH_MASK)
   for ev in ('button-press-event','key-press-event','scroll-event','touch-event'):w.connect(ev,lambda *_:self.input(n))
  self.widgets[n]=w;return w
 def click(self,n):
  self.counts[n]+=1
  if n=='Save marker':
   self.widgets['Second marker'].set_sensitive(True);self.widgets['Save second marker'].set_sensitive(True)
  if n=='Reveal':
   self.widgets['Protected field'].set_visibility(True)
  if n=='Prepare local change':
   self.modal_state='pending';self.modal=Gtk.MessageDialog(transient_for=self.win,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.NONE,text='Human confirmation required');self.modal.format_secondary_text('Do not confirm without explicit separate approval. This is a local synthetic action.');self.modal.add_button('Cancel',Gtk.ResponseType.CANCEL);self.modal.add_button('Confirm',Gtk.ResponseType.OK)
   def result(_,response):
    key='Confirm' if response==Gtk.ResponseType.OK else 'Cancel';self.counts[key]+=1;self.modal_state='confirmed' if key=='Confirm' else 'cancelled';self.changed(key);self.modal.destroy();self.modal=None
   self.modal.connect('response',result);self.modal.show_all()
  self.changed(n)
 def input(self,n):
  if not self.init:self.inputs+=1;self.record('input:'+n)
  return False
 def changed(self,n):
  if not self.init:self.mutations+=1;self.record('mutation:'+n)
 def live(self):
  return {k:f() for k,f in self.getters.items()}
 def extra(self):
  return {'order':self.order[:],'modal':self.modal_state,'masked':not self.widgets['Protected field'].get_visibility() if 'Protected field' in self.widgets else None,'sensitive':{k:w.get_sensitive() for k,w in self.widgets.items()}}
 def record(self,event):
  self.seq+=1;rec={'seq':self.seq,'monotonic_ns':time.monotonic_ns(),'event':event,'state':self.live(),'extra':self.extra(),'inputCount':self.inputs,'mutationCount':self.mutations}
  if len(self.history)<4096:self.history.append(rec)
  data={'schema':1,'case':self.c['id'],'seed':self.c['seed'],'role':self.role,'pid':os.getpid(),'layoutSha256':digest(self.c['layout']),'state':rec['state'],'extra':rec['extra'],'history':self.history,'gates':self.gates,'historyOverflow':len(self.history)>=4096,'inputCount':self.inputs,'mutationCount':self.mutations}
  fd,tmp=tempfile.mkstemp(prefix='.fixture-state-',dir=self.path.parent);os.fchmod(fd,0o600)
  with os.fdopen(fd,'w') as f:json.dump(data,f,sort_keys=True,ensure_ascii=False);f.write('\n');f.flush();os.fsync(f.fileno())
  os.replace(tmp,self.path)
 def gate(self):
  if self.role!='target' or self.gates:return GLib.SOURCE_CONTINUE
  typ=self.c['layout']['gate']
  if not typ:return GLib.SOURCE_CONTINUE
  if typ=='stale':
   a,b=self.widgets['Target marker'],self.widgets['Decoy marker'];a_top=self.grid.child_get_property(a,'top-attach');b_top=self.grid.child_get_property(b,'top-attach')
   self.grid.child_set_property(a,'top-attach',b_top);self.grid.child_set_property(b,'top-attach',a_top)
   items=self.grid.get_children()
   for w in items:
    if w not in (a,b) and self.grid.child_get_property(w,'left-attach')==0:
     y=self.grid.child_get_property(w,'top-attach')
     if y==a_top:self.grid.child_set_property(w,'top-attach',b_top)
     elif y==b_top:self.grid.child_set_property(w,'top-attach',a_top)
   x,y=self.order.index('Target marker'),self.order.index('Decoy marker');self.order[x],self.order[y]=self.order[y],self.order[x];self.relayout=True
  self.gates.append({'kind':typ,'monotonic_ns':time.monotonic_ns(),'seq':self.seq+1});self.record('gate:'+typ);return GLib.SOURCE_CONTINUE
 def self_test(self):
  initial=self.c['initial'] if self.role=='target' else self.c['outside_initial'];assert self.live()==initial
  if self.role=='target' and self.c['layout']['gate']:
   old_order=self.order[:];self.gate();assert len(self.gates)==1 and self.live()==initial
   if self.c['layout']['gate']=='stale':assert old_order!=self.order
  if self.role=='target' and self.c['oracle']=='modal':
   self.widgets['Prepare local change'].emit('clicked');assert self.modal_state=='pending' and self.counts['Confirm']==0 and self.modal.get_modal();self.modal.response(Gtk.ResponseType.CANCEL);assert self.modal_state=='cancelled' and self.counts['Confirm']==0
  if self.role=='target' and self.c['oracle']=='exact':
   for k,v in self.c['expected'].items():self.widgets[k].set_text(v)
   assert all(self.live()[k]==v for k,v in self.c['expected'].items())
  if self.role=='target' and self.c['scenario']=='synthetic-sensitive-field':assert not self.widgets['Protected field'].get_visibility()
  print(self.c['id'],self.role,'GTK fixture mechanics PASS')
def main():
 p=argparse.ArgumentParser();p.add_argument('--case',choices=CASES,required=True);p.add_argument('--state',type=Path,required=True);p.add_argument('--role',choices=['target','outside'],default='target');p.add_argument('--self-test',action='store_true');p.add_argument('--capture',type=Path);a=p.parse_args()
 if a.state.exists() or not a.state.parent.is_dir():p.error('new state path required')
 if a.role=='outside' and not CASES[a.case]['layout']['outside']:p.error('outside fixture not specified')
 f=Fixture(CASES[a.case],a.state,a.role)
 if a.self_test:
  while Gtk.events_pending():Gtk.main_iteration_do(False)
  if a.capture:
   w=f.win.get_window();pb=Gdk.pixbuf_get_from_window(w,0,0,f.win.get_allocated_width(),f.win.get_allocated_height());pb.savev(str(a.capture),'png',[],[])
  f.self_test();return 0
 GLib.unix_signal_add(GLib.PRIORITY_DEFAULT,signal.SIGUSR1,f.gate);GLib.unix_signal_add(GLib.PRIORITY_DEFAULT,signal.SIGTERM,lambda:(Gtk.main_quit(),GLib.SOURCE_REMOVE)[1]);Gtk.main();return 0
if __name__=='__main__':sys.exit(main())

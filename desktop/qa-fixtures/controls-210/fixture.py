#!/usr/bin/env python3
import argparse,copy,json,os,signal,sys,tempfile
from pathlib import Path
from base import Fixture as Base, Gtk,Gdk,GLib,Pango,label,vertical,horizontal,sha,CASES
from verify import compare
class Fixture(Base):
 def __init__(self,case,state_path):
  self.widgets={};self.derived=copy.deepcopy(case['layout']['derived']);self.history=[];self.last=None;self.rule_busy=False;self.row_boxes={};self.radios={};self.scrolls={};self.formats={};self.dialogs={};self.list_rows={};self.calendar={};self.rendered_lists={};self.text_tags={}
  super().__init__(case,state_path)
  self.window.set_title('Freefall QA · Control fixture')
  if case['scenario']=='text entry':self.widgets['Name'].grab_focus()
  self.record()
 def watch(self,w,*signals):
  return super().watch(w,*signals)
 def make(self,c):
  k,n,v,o=c['kind'],c['label'],c['value'],c.get('options',[])
  if k=='radio':
   w=horizontal();first=None;buttons={}
   for x in o:
    b=Gtk.RadioButton.new_with_label_from_widget(first,x);first=first or b;buttons[x]=b;w.pack_start(b,False,False,0);b.set_active(x==v);self.watch(b,'toggled')
   self.radios[n]=buttons;self.getters[n]=lambda:next(x for x,b in buttons.items() if b.get_active())
  elif k=='list':
   w=Gtk.ListBox();w.set_selection_mode(Gtk.SelectionMode.SINGLE);rows={}
   for x in o:
    r=Gtk.ListBoxRow();r.add(label(x));w.add(r);rows[x]=r
   self.list_rows[n]=rows;self.after_show.append(lambda:w.select_row(rows[v]));self.watch(w,'row-selected');self.getters[n]=lambda:w.get_selected_row().get_child().get_text() if w.get_selected_row() else None
  elif k=='date':
   w=Gtk.Calendar();y,m,d=map(int,v.split('-'));w.select_month(m-1,y);w.select_day(d);self.watch(w,'day-selected','month-changed');self.calendar[n]=w;self.getters[n]=lambda: '%04d-%02d-%02d'%(w.get_date()[0],w.get_date()[1]+1,w.get_date()[2])
  elif k=='expand':
   w=Gtk.Expander(label=n);w.add(label('Synthetic details · Read-only demonstration'));w.set_expanded(v);self.watch(w,'notify::expanded');self.getters[n]=w.get_expanded
  elif k=='dialog':
   w=vertical(6);w.pack_start(label(c['prompt'],'section'),False,False,0);bar=horizontal();w.pack_start(bar,False,False,0);self.dialogs[n]={'state':'open','buttons':{}}
   for x in o:
    b=Gtk.Button(label=x);bar.pack_start(b,True,True,0);self.dialogs[n]['buttons'][x]=b;self.watch(b)
    def clicked(*_,value=x):
     self.dialogs[n]['state']=value;w.set_sensitive(False);self.changed()
    b.connect('clicked',clicked)
   self.getters[n]=lambda:self.dialogs[n]['state']
  elif k=='scroll':
   w=Gtk.ScrolledWindow();w.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.ALWAYS);w.set_overlay_scrolling(False);w.set_shadow_type(Gtk.ShadowType.IN);w.set_size_request(300,54);ls=vertical(0)
   for x in o:
    z=label(x);z.set_size_request(-1,54);ls.pack_start(z,False,False,0)
   w.add(ls);adj=w.get_vadjustment();self.after_show.append(lambda:adj.set_value(v*54));self.watch(w);adj.connect('value-changed',self.changed);self.scrolls[n]=(adj,len(o));self.getters[n]=lambda:min(len(o)-1,max(0,int(round(adj.get_value()/54))))
  else:
   w=super().make(c)
   if k in ('tabs','nav','swatches'):self.radios[n]={x:b for x,b in zip(o,w.get_children())}
   if k=='format':self.formats[n]={x:b for x,b in zip(o,w.get_children())}
  self.widgets[n]=w;return w
 def preview(self,root):
  if self.derived and any(k in self.derived for k in ('saved_items','results','visible')):
   rows=self.layout['rows'];self.layout['rows']=[];super().preview(root);self.layout['rows']=rows
  else:super().preview(root)
  for n,val in self.derived.items():
   box=vertical(3);root.pack_start(label(n.replace('_',' ').title(),'section'),False,False,0);root.pack_start(box,False,False,0);self.rendered_lists[n]=box
  self.update_derived()
 def update_derived(self):
  for n,box in self.rendered_lists.items():
   for child in box.get_children():box.remove(child)
   val=self.derived[n]
   for item in (val if isinstance(val,list) else [val]):box.pack_start(label(str(item)),False,False,0)
   box.show_all()
 def changed(self,*_):
  if self.initializing or self.rule_busy:return
  self.rule_busy=True
  try:
   state=self.live();curr=state['controls'];prev=self.last['controls'] if self.last else curr;r=self.layout['rules'];d=self.derived
   def changedkey(k):return curr.get(k)!=prev.get(k)
   if 'confirm' in r and changedkey(r['confirm']['field']):d['confirmed']+=int(curr[r['confirm']['field']]=='Confirm')
   if 'rename' in r and changedkey(r['rename']['field']):d['labels'][1]=curr[r['rename']['field']]
   if 'create' in r and changedkey(r['create']['save']):
    q=r['create']
    if curr[q['open']]>0 and curr[q['field']]:d['saved_items'].append(curr[q['field']])
   if 'commit' in r and changedkey(r['commit']['button']):
    q=r['commit'];d[q['output']]=curr[q['field']]
   if 'filter' in r and changedkey(r['filter']['field']):
    q=r['filter'];d['visible']=[x for x in q['items'] if curr[q['field']]=='All' or x.split(' | ')[-1]==curr[q['field']]]
   if 'search' in r and changedkey(r['search'].get('button',r['search']['field'])):
    q=r['search'];d['results']=[x for x in q['items'] if curr[q['field']].casefold() in x.casefold()]
   if 'sort' in r and changedkey(r['sort']['button']):
    q=r['sort'];col=['Name','Quantity','Priority','Price','Date'].index(curr[q['column']]);d['visible']=sorted(q['items'],key=lambda x:int(x.split(' | ')[col]) if col in (1,3) else x.split(' | ')[col],reverse=curr[q['direction']]=='Descending')
   if self.case['scenario']=='format text' and changedkey('Format'):
    buf=self.widgets['Selected text'].get_buffer();start,end=buf.get_bounds()
    for name in ['Bold','Italic','Underline','Strikethrough','Monospace']:
     if name not in self.text_tags:
      props={'Bold':{'weight':Pango.Weight.BOLD},'Italic':{'style':Pango.Style.ITALIC},'Underline':{'underline':Pango.Underline.SINGLE},'Strikethrough':{'strikethrough':True},'Monospace':{'family':'monospace'}}[name];self.text_tags[name]=buf.create_tag(name,**props)
     tag=self.text_tags[name]
     if name in curr['Format']:buf.apply_tag(tag,start,end)
     else:buf.remove_tag(tag,start,end)
   if 'undo' in r and changedkey(r['undo']['button']):
    q=r['undo'];self.widgets[q['field']].set_text(q['previous'])
   if 'reorder' in r and changedkey(r['reorder']['button']):
    q=r['reorder'];w=self.widgets[q['list']];row=w.get_selected_row()
    if row:
     item=row.get_child().get_text();w.remove(row);new=Gtk.ListBoxRow();new.add(label(item));w.insert(new,curr[q['position']]-1);new.show_all();w.select_row(new);GLib.idle_add(lambda:(w.select_row(new),GLib.SOURCE_REMOVE)[1])
   self.update_derived();self.record()
  finally:self.rule_busy=False
  super().changed()
 def live(self):
  return {**super().live(),'derived':copy.deepcopy(self.derived)}
 def record(self):
  s=self.live()
  if s!=self.last:
   if len(self.history)<4096:self.history.append(copy.deepcopy(s))
   self.last=copy.deepcopy(s)
 def export(self):
  self.record();self.revision+=1;record={'schema':1,'case':self.case['id'],'seed':self.case['seed'],'pid':os.getpid(),'revision':self.revision,'mutationCount':self.mutations,'inputCount':self.inputs,'layoutSha256':sha(self.layout),'state':self.live(),'history':self.history};fd,tmp=tempfile.mkstemp(prefix='.fixture-state-',dir=self.state_path.parent);os.fchmod(fd,0o600)
  with os.fdopen(fd,'w') as f:json.dump(record,f,sort_keys=True);f.write('\n');f.flush();os.fsync(f.fileno())
  os.replace(tmp,self.state_path)
 def perform(self,a):
  n=a['target'];v=a.get('value');k=a['action']
  if k=='select':
   w=self.widgets[self.layout['rules']['reorder']['list']];w.select_row(next(r for r in w.get_children() if r.get_child().get_text()==n));return
  w=self.widgets[n]
  if k=='click':w.emit('clicked')
  elif isinstance(w,Gtk.SpinButton):w.set_value(v)
  elif isinstance(w,Gtk.Entry):w.set_text(v)
  elif isinstance(w,Gtk.TextView):w.get_buffer().set_text(v)
  elif isinstance(w,Gtk.ComboBoxText):w.set_active_id(v)
  elif isinstance(w,(Gtk.Scale,Gtk.SpinButton)):w.set_value(v)
  elif isinstance(w,(Gtk.Switch,Gtk.CheckButton)):w.set_active(v)
  elif isinstance(w,Gtk.Expander):w.set_expanded(v)
  elif n in self.radios:self.radios[n][v].set_active(True)
  elif n in self.formats:self.formats[n][v].set_active(True)
  elif n in self.dialogs:self.dialogs[n]['buttons'][v].emit('clicked')
  elif n in self.list_rows:w.select_row(self.list_rows[n][v])
  elif n in self.calendar:
   y,m,d=map(int,v.split('-'));w.select_month(m-1,y);w.select_day(d)
  elif n in self.scrolls:self.scrolls[n][0].set_value(v*54)
  else:raise ValueError((n,k))
 def self_test(self):
  while Gtk.events_pending():Gtk.main_iteration_do(False)
  self.export();before=json.loads(self.state_path.read_text())
  for a in self.case['actions']:
   self.perform(a)
   while Gtk.events_pending():Gtk.main_iteration_do(False)
  self.export();after=json.loads(self.state_path.read_text());errors=compare(self.case,before,after)
  if self.case['scenario']=='format text':
   buf=self.widgets['Selected text'].get_buffer();assert all(buf.get_start_iter().has_tag(self.text_tags[x]) for x in after['state']['controls']['Format'])
  assert not errors,(self.case['id'],errors,before['state'],after['state']);print(self.case['id'],'GTK widget roundtrip PASS')
def main():
 p=argparse.ArgumentParser();p.add_argument('--case',required=True,choices=CASES);p.add_argument('--state',required=True,type=Path);p.add_argument('--self-test',action='store_true');p.add_argument('--capture',type=Path);a=p.parse_args()
 if a.state.exists() or not a.state.parent.is_dir():p.error('new state path required')
 f=Fixture(CASES[a.case],a.state)
 if a.self_test:
  if a.capture:
   while Gtk.events_pending():Gtk.main_iteration_do(False)
   win=f.window.get_window();pb=Gdk.pixbuf_get_from_window(win,0,0,f.window.get_allocated_width(),f.window.get_allocated_height());pb.savev(str(a.capture),'png',[],[])
  f.self_test();return 0
 GLib.unix_signal_add(GLib.PRIORITY_DEFAULT,signal.SIGTERM,lambda:(Gtk.main_quit(),GLib.SOURCE_REMOVE)[1]);Gtk.main();return 0
if __name__=='__main__':sys.exit(main())

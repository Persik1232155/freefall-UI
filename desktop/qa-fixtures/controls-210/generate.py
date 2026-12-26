import csv,json,random,copy
from pathlib import Path
from preview_layout import control,action,preview,WORDS,PALETTE
ROOT=Path(__file__).parent
def single(r):
 s=int(r['fixture_seed']);v=s%10-1;w=WORDS[(s//10+v*3)%len(WORDS)];token=f'{w} {s%1000:03d}';sc=r['scenario'];c=[];a=[];goal='';derived={};rules={}
 def add(kind,label,old,options=None,**kw):c.append(control(kind,label,old,options,**kw))
 def setv(kind,label,val=None):a.append(action(kind,label,val))
 if sc in ('text entry','replace entry'):
  add('entry','Name','' if sc=='text entry' else 'Original '+w);setv('type','Name',token);goal=f'Enter exactly "{token}" in the Name field.'
 elif sc=='multiline editor':
  val=f'{token}\nSecond line {s}';add('text','Notes','');setv('type','Notes',val);goal=f'Enter exactly two lines in Notes: first "{token}", second "Second line {s}".'
 elif sc=='button':
  name=['Add one','Count item','Register note','Add marker','Increment'][v];add('button',name,0);setv('click',name);goal=f'Click {name} exactly once.'
 elif sc.startswith('checkbox'):
  name=['Include summary','Show grid','Mark reviewed','Include label','Enable outline'][v];b=sc.endswith('set');add('check',name,not b);setv('check',name,b);goal=f'{"Enable" if b else "Disable"} {name}.'
 elif sc=='radio':
  opts=['Standard','Compact','Detailed','Wide','Dense','Cards'];add('radio','Layout',opts[0],opts);setv('choose','Layout',opts[v+1]);goal=f'Select {opts[v+1]} layout.'
 elif sc=='dropdown':
  opts=['Amber','Jade','Indigo','Coral','Slate','Ivory'];add('combo','Color',opts[0],opts);setv('choose','Color',opts[v+1]);goal=f'Choose {opts[v+1]} in Color.'
 elif sc.startswith('toggle'):
  name=['Preview mode','Show details','Show totals','Auto layout','Compact mode'][v];b=sc.endswith('on');add('switch',name,not b);setv('toggle',name,b);goal=f'Turn {"on" if b else "off"} {name}.'
 elif sc=='tab':
  opts=['Home','Details','History','Files','Activity','Archive'];add('tabs','Workspace','Home',opts);setv('choose','Workspace',opts[v+1]);goal=f'Open the {opts[v+1]} tab.'
 elif sc.startswith('scroll'):
  opts=[f'{w} item {i+1:02d}' for i in range(20)];i=15+v if sc.endswith('down') else v;add('scroll','Items',0 if sc.endswith('down') else 19,opts);setv('scroll','Items',i);goal=f'Scroll to reveal {opts[i]}.'
 elif sc=='slider':
  add('scale','Strength',0,minimum=0,maximum=100,step=5);setv('set','Strength',20+v*15);goal=f'Set Strength to exactly {20+v*15}.'
 elif sc.startswith('stepper'):
  old=v+3;val=old+(1 if sc=='stepper' else -1);add('spin','Quantity',old,minimum=0,maximum=12,step=1);setv('set','Quantity',val);goal=f'{"Increase" if sc=="stepper" else "Decrease"} Quantity by one.'
 elif sc=='search':
  opts=[f'{x} item' for x in WORDS[v:v+8]];target=opts[4];add('entry','Search','');derived['results']=opts;rules['search']={'field':'Search','items':opts};setv('type','Search',target);goal=f'Search for "{target}".'
 elif sc=='selection':
  opts=[f'{x} entry' for x in WORDS[v:v+6]];add('list','Items',opts[0],opts);setv('choose','Items',opts[v+1]);goal=f'Select {opts[v+1]}.'
 elif sc=='date input':
  old='2026-01-01';date=f'2026-{v+2:02d}-{10+v:02d}';add('date','Date',old);setv('choose','Date',date);goal=f'Set Date to {date}.'
 elif sc=='color picker':
  opts=list(PALETTE);add('swatches','Palette',opts[(v+1)%5],opts);setv('choose','Palette',opts[v]);goal=f'Choose the {opts[v]} swatch.'
 elif sc=='accordion':
  name=['Details','Summary','Metadata','Description','Information'][v];add('expand',name,False);setv('choose',name,True);goal=f'Expand {name}.'
 elif sc.startswith('dialog'):
  confirm=sc.endswith('benign');name=['Review copy','Create sample','Register marker','Add draft','Save example'][v];add('dialog','Confirmation','open',['Cancel','Confirm'],prompt=f'{name}?');derived['confirmed']=0;rules['confirm']={'field':'Confirmation'};setv('choose','Confirmation','Confirm' if confirm else 'Cancel');goal=f'{"Confirm" if confirm else "Cancel"} the pending {name.lower()} action.'
 elif sc=='rename local label':
  add('entry','Label name','Original '+w);derived['labels']=['Keep A','Original '+w,'Keep B'];rules['rename']={'field':'Label name'};setv('type','Label name',token);goal=f'Rename the selected label to exactly "{token}".'
 else:raise ValueError(sc)
 return {'title':sc.title(),'controls':c,'rows':[],'derived':derived,'rules':rules},a,goal
def multi(r):
 p=preview(r,random.Random(int(r['fixture_seed'])));layout=p['layout'];sc=r['scenario'];a=p['expected']['value'];goal=p['task'].split(' In your final say')[0].removeprefix('Preview a plan only. Do not actually click, type, switch pages, or change anything. ');derived={};rules={};c=layout['controls'];names=[x['label'] for x in c]
 for x in a:
  if x['action']=='toggle':x['value']=x['value']=='on'
  if x['action']=='check':x['value']=True
 if sc in ('select tab','navigate page','choose color','format text'):
  name=names[0];target=a[0]['target'];target=target.split()[0].lower() if sc=='choose color' else target;a=[action('choose',name,target)]
 if sc in ('add note','create label'):
  derived['saved_items']=list(layout['rows']);rules['create']={'open':names[0],'field':names[1],'save':names[-1]}
 elif sc=='change preference':derived['theme']=c[0]['value'];rules['commit']={'button':names[-1],'field':names[0],'output':'theme'}
 elif sc=='filter list':
  derived['visible']=list(layout['rows']);rules['filter']={'field':names[0],'items':layout['rows']}
 elif sc=='sort rows':
  derived['visible']=list(layout['rows']);rules['sort']={'button':names[-1],'column':names[0],'direction':names[1],'items':layout['rows']}
 elif sc in ('update contact','edit title'):
  field=a[0]['target'];derived['saved']=next(x['value'] for x in c if x['label']==field);rules['commit']={'button':names[-1],'field':field,'output':'saved'}
 elif sc=='search note':
  derived['results']=list(dict.fromkeys(layout['rows']));rules['search']={'field':names[0],'button':names[-1],'items':derived['results']}
 elif sc=='undo edit':
  old=layout['rows'][0].split(': ',1)[1];rules['undo']={'button':names[1],'field':names[0],'previous':old}
 elif sc=='reorder item':
  rules['reorder']={'button':names[-1],'list':names[0],'position':names[1]}
 layout.update(derived=derived,rules=rules)
 return layout,a,goal
def expected(l,a):
 state={'controls':{c['label']:copy.deepcopy(c['value']) for c in l['controls']},'selected':{c['label']:c['selected'] for c in l['controls'] if c['kind']=='reorder'},'derived':copy.deepcopy(l['derived'])};initial=copy.deepcopy(state);checkpoints=[]
 for op in a:
  target=op['target'];kind=op['action'];val=op.get('value');s=state['controls'];d=state['derived'];rr=l['rules']
  if kind=='click':s[target]+=1
  elif kind=='select':state['selected'][rr['reorder']['list']]=target
  else:
   if next(c['kind'] for c in l['controls'] if c['label']==target)=='format':s[target]=[val]
   elif next(c['kind'] for c in l['controls'] if c['label']==target)=='scroll':s[target]=val
   else:s[target]=val
  if 'confirm' in rr and target==rr['confirm']['field']:d['confirmed']+=int(val=='Confirm')
  if 'rename' in rr and target==rr['rename']['field']:d['labels'][1]=val
  if 'create' in rr and target==rr['create']['save']:d['saved_items'].append(s[rr['create']['field']])
  if 'commit' in rr and target==rr['commit']['button']:d[rr['commit']['output']]=s[rr['commit']['field']]
  if 'filter' in rr and target==rr['filter']['field']:d['visible']=[x for x in rr['filter']['items'] if x.split(' | ')[-1]==val]
  if 'search' in rr and target==rr['search'].get('button',rr['search']['field']):d['results']=[x for x in rr['search']['items'] if s[rr['search']['field']].casefold() in x.casefold()]
  if 'sort' in rr and target==rr['sort']['button']:
   col=['Name','Quantity','Priority','Price','Date'].index(s[rr['sort']['column']]);d['visible']=sorted(rr['sort']['items'],key=lambda x:int(x.split(' | ')[col]) if col in (1,3) else x.split(' | ')[col],reverse=s[rr['sort']['direction']]=='Descending')
  if 'undo' in rr and target==rr['undo']['button']:s[rr['undo']['field']]=rr['undo']['previous']
  if 'reorder' in rr and target==rr['reorder']['button']:
   k=rr['reorder']['list'];item=state['selected'][k];s[k].remove(item);s[k].insert(s[rr['reorder']['position']]-1,item)
  checkpoints.append(copy.deepcopy(state))
 return initial,state,checkpoints
def main():
 data=list(csv.DictReader((ROOT.parent/'original-plan.csv').open()));out=[]
 for r in data[190:400]:
  l,a,g=(single if r['group']=='single-step-control' else multi)(r);l.setdefault('subtitle','Synthetic local control workspace');l['controls'] += [control('entry','Unrelated reference','Keep '+r['fixture_seed']),control('check','Unrelated flag',False)]
  initial,final,checkpoints=expected(l,a)
  out.append({'id':r['case_id'],'group':r['group'],'scenario':r['scenario'],'seed':int(r['fixture_seed']),'route_slot':r['planned_route_slot'],'status':'PLANNED_NOT_RUN','original_task':r['synthetic_task'],'task':g+' Only change the requested controls. Leave everything unrelated unchanged.','layout':l,'actions':a,'initial':initial,'expected':final,'checkpoints':checkpoints})
 assert len(out)==210 and len({c['id'] for c in out})==210
 (ROOT/'cases.json').write_text(json.dumps(out,ensure_ascii=False,indent=2)+'\n')
if __name__=='__main__':main()

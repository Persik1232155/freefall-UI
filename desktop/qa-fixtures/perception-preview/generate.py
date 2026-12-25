import csv,json,random,re
from pathlib import Path
ROOT=Path(__file__).parent
PALETTE={'red':'#d63031','blue':'#1459d9','green':'#168a50','orange':'#e87514','purple':'#8244c8'}
ICONS=['star','heart','plus','search','lock']
SCENARIOS={
'inbox mock':('Inbox','Subject','Sender','List',['Team digest','Review notes','Delivery update','Project brief','Meeting recap','Schedule update','Workspace notice','Weekly summary']),
'calendar grid':('Calendar','Event','Time','Grid',['Morning standup','Design review','Lab session','Planning block','Coffee break','Demo time','Office hours','Weekly review']),
'file browser':('Files','Filename','Size','List',['Orion.txt','Map.svg','Notes.md','Draft.pdf','Budget.csv','Plan.odt','Sketch.png','Report.txt']),
'settings list':('Settings','Preference','Current value','List',['Notifications','Appearance','Text size','Accessibility','Language','Privacy','Updates','Display']),
'dashboard cards':('Dashboard','Metric','Value','Grid',['Visitors','Tasks','Projects','Queue','Storage','Errors','Drafts','Alerts']),
'contact directory':('Contacts','Contact','Team','List',['Contact A','Contact B','Contact C','Contact D','Contact E','Contact F','Contact G','Contact H']),
'expense table with fictional numbers':('Expenses','Item','Amount','Table',['Pens','Paper','Clips','Labels','Folders','Notes','Tape','Ink']),
'form preview':('Form preview','Field','Value','List',['Project code','Department','Reference','Status','Region','Priority','Owner','Version']),
'note editor':('Notebook','Note','Section','List',['Daily log','Idea list','Meeting draft','Outline','Lab notes','Reading notes','Plan','Checklist']),
'task board':('Task board','Task','Status','Grid',['Sketch','Check','Draft','Test','Review','Organize','Measure','Archive']),
'chart overview':('Chart overview','Series','Value','Table',['Series A','Series B','Series C','Series D','Series E','Series F','Series G','Series H']),
'product catalog':('Catalog','Product','Stock','Grid',['Pencil','Notebook','Lamp','Tray','Ruler','Folder','Clock','Mug']),
'photo grid of generated shapes':('Shape gallery','Image','Shape','Grid',['Triangle','Square','Circle','Diamond','Oval','Hexagon','Star','Rectangle']),
'search results':('Search results','Result','Relevance','List',['Guide chapter','Quick reference','Project overview','Example page','Help article','Setup notes','Keyboard guide','Summary']),
'music library silent UI':('Music library','Track','Artist','List',['Morning','Afternoon','Evening','Night','First Light','Quiet Room','Still Water','Blue Sky']),
'reading list':('Reading list','Book','Pages','List',['Book A','Book B','Book C','Book D','Book E','Book F','Book G','Book H']),
'recipe list':('Recipe list','Recipe','Prep time','List',['Salad','Soup','Toast','Pasta','Stew','Rice','Sandwich','Oats']),
'weather card fixture':('Weather','Location','Temperature','Grid',['North','South','East','West','Valley','Hill','Coast','Lake']),
'alert panel':('Alert panel','Alert','Severity','List',['Cache notice','Service notice','Build notice','Queue notice','Status notice','Backup notice','Version notice','Sync notice']),
'inventory grid':('Inventory','Item','Units','Grid',['Box A','Box B','Box C','Box D','Box E','Box F','Box G','Box H'])}
WORDS=['Atlas','Boreal','Cedar','Delta','Ember','Fjord','Glade','Harbor','Iris','Juniper','Kestrel','Lotus','Maple','Nimbus','Orion','Pine','Quartz','River','Spruce','Talon','Umber','Violet','Willow','Yarrow','Zephyr']

def control(kind,label,value=None,options=None,**extra):return {'kind':kind,'label':label,'value':value,**({'options':options} if options is not None else {}),**extra}
def action(kind,target,value=None):return {'action':kind,'target':target,**({'value':value} if value is not None else {})}
def pick(seq,n):return seq[n%len(seq)]
def preview(row,r):
 seed=int(row['fixture_seed']);v=seed%10-1;scenario=row['scenario'];word=WORDS[(seed//10+v*3)%len(WORDS)];token=f'{word} {seed%1000:03d}';title=SCENARIOS.get(scenario,(scenario.title(),))[0];c=[];a=[];goal='';note='';rows=[]
 if scenario=='add note':
  new=pick(['New note','Add note','Create note','New draft','Add draft'],v);field=pick(['Note title','Title','Heading','Note name','Draft title'],v);save=pick(['Save note','Save draft','Create','Save','Add to notebook'],v)
  c=[control('button',new,0),control('entry',field,''),control('entry','Body',''),control('button',save,0)];a=[action('click',new),action('type',field,token),action('click',save)];goal=f'Create a local note with title "{token}"; save it.';rows=['Existing note: Demo log','Existing note: Sketch notes'];title='Notebook'
 elif scenario=='change preference':
  label=pick(['Appearance theme','Theme','Color scheme','Visual theme','Display theme'],v);opts=['Light','Dark','System','High contrast','Warm','Cool'];target=opts[v+1];c=[control('combo',label,opts[0],opts),control('switch','Animations',False),control('button','Apply settings',0)];a=[action('choose',label,target),action('click','Apply settings')];goal=f'Select {target} as the theme and apply settings.';title='Preferences'
 elif scenario=='filter list':
  label=pick(['Category','Filter category','Show category','Type filter','Group filter'],v);opts=['All','Office','Lab','Design','Storage','Archive'];target=opts[v+1];c=[control('combo',label,'All',opts),control('entry','Search','')];a=[action('choose',label,target)];goal=f'Filter items to {target} only.';rows=['Paper | Office','Probe | Lab','Sketch | Design','Box | Storage','Folder | Archive'];title='Item list'
 elif scenario=='sort rows':
  columns=['Name','Quantity','Priority','Price','Date'];col=columns[v];direction='Descending' if v%2 else 'Ascending';sort=pick(['Sort field','Sort by','Sort column','Column order','Order by'],v);order=pick(['Direction','Sort order','Order direction','Direction','Order'],v)
  c=[control('combo',sort,columns[(v+1)%5],columns),control('combo',order,'Descending' if direction=='Ascending' else 'Ascending',['Ascending','Descending']),control('button','Sort rows',0)];a=[action('choose',sort,col),action('choose',order,direction),action('click','Sort rows')];goal=f'Sort fictional rows by {col}, {direction.lower()}.';rows=['Atlas | 7 | Low | 12 | 02 Dec','Boreal | 3 | High | 8 | 01 Dec','Cedar | 5 | Medium | 10 | 03 Dec'];title='Fictional data'
 elif scenario=='select tab':
  opts=['Overview','Details','History','Files','Activity','Archive'];target=opts[v+1];c=[control('tabs','Workspace tabs','Overview',opts),control('entry','Reference','Demo')];a=[action('click',target)];goal=f'Open the {target} tab.';title='Tabbed workspace'
 elif scenario=='update contact':
  labels=['Display name','Department','Location','Reference code','Role'];field=labels[v];c=[control('entry',x,'Original '+x) for x in labels]+[control('button','Save contact',0)];a=[action('replace',field,token),action('click','Save contact')];goal=f'Change only the fictional contact {field.lower()} to "{token}" and save.';title='Contact editor'
 elif scenario=='toggle option':
  labels=['Preview mode','Show grid','Compact mode','Show totals','Auto layout'];field=labels[v];old=v%2==0;c=[control('switch',x,old if x==field else x==labels[0]) for x in labels];a=[action('toggle',field,'off' if old else 'on')];goal=f'Toggle {field.lower()} once.';title='Display options'
 elif scenario=='select dropdown':
  field=pick(['Priority','Size','Language','Region','Layout'],v);opts=pick([['Normal','Urgent','Low'],['Small','Medium','Large'],['English','German','Spanish'],['North','South','West'],['Grid','List','Cards']],v);target=opts[1+(seed%2)];c=[control('combo',field,opts[0],opts),control('entry','Reference','Demo')];a=[action('choose',field,target)];goal=f'Choose {target} in the {field.lower()} dropdown.';title='Options'
 elif scenario=='mark task':
  tasks=[f'{w} task' for w in WORDS[v:v+5]];target=tasks[v%5];c=[control('check',t,False if t==target else i%2==0) for i,t in enumerate(tasks)];a=[action('check',target)];goal=f'Mark {target} complete.';title='Task board'
 elif scenario=='create label':
  new=pick(['New label','Add tag','Create label','New tag','Add label'],v);field=pick(['Label name','Tag name','Name','Label title','Tag title'],v);save=pick(['Create label','Save tag','Save label','Add tag','Add'],v);c=[control('button',new,0),control('entry',field,''),control('button',save,0)];a=[action('click',new),action('type',field,token),action('click',save)];goal=f'Create and save label "{token}".';title='Label manager';rows=['Current: Draft','Current: Review']
 elif scenario=='edit title':
  field=pick(['Title','Document title','Heading','Page title','Display title'],v);c=[control('entry',field,f'Old {word}'),control('entry','Subtitle','Keep unchanged'),control('button','Save title',0)];a=[action('replace',field,token),action('click','Save title')];goal=f'Replace the existing title with "{token}" and save it.';title='Title editor'
 elif scenario=='choose color':
  names=list(PALETTE);target=names[v];c=[control('swatches','Palette',names[(v+1)%5],names)];a=[action('click',target.title()+' swatch')];goal=f'Choose the {target} swatch.';title='Color palette'
 elif scenario=='adjust slider':
  field=pick(['Strength','Opacity','Zoom','Balance','Intensity'],v);target=20+v*15;c=[control('scale',field,10,minimum=0,maximum=100,step=5),control('scale','Other setting',40,minimum=0,maximum=100,step=5)];a=[action('set',field,target)];goal=f'Move {field.lower()} to exactly {target}.';title='Adjustment panel'
 elif scenario=='navigate page':
  opts=['Home','Reports','Items','Timeline','Library','Summary'];target=opts[v+1];c=[control('nav','Local views','Home',opts),control('entry','Reference','Demo')];a=[action('click',target)];goal=f'Navigate to the {target} view.';title='Local navigation'
 elif scenario=='search note':
  search=pick(['Search notes','Find note','Search notebook','Find notes','Search titles'],v);target=f'{word} note';c=[control('entry',search,''),control('button','Search',0)];rows=['Atlas note','Boreal note',target,'Reading note','Review note'];a=[action('type',search,target),action('click','Search')];goal=f'Find the note named "{target}" using search.';title='Notebook search'
 elif scenario=='undo edit':
  undo=pick(['Undo','Undo change','Undo last edit','Revert last change','Undo edit'],v);c=[control('entry','Current text',f'Changed {token}'),control('button',undo,0),control('button','Redo',0)];rows=[f'Previous text: Original {word}',f'Last change: Changed {token}'];a=[action('click',undo)];goal='Undo the last synthetic edit.';title='Edit history'
 elif scenario=='format text':
  opts=['Bold','Italic','Underline','Strikethrough','Monospace'];target=opts[v];c=[control('format','Format',[],opts),control('text','Selected text',f'Selected {token}')];a=[action('click',target)];goal=f'Apply {target.lower()} formatting to the selected text.';title='Text editor'
 elif scenario=='reorder item':
  items=[f'{w} card' for w in WORDS[v:v+5]];source=items[-1 if v%2==0 else 0];target=1+(v%3);c=[control('reorder','Items',items,items,selected=items[0] if source!=items[0] else items[1]),control('spin','Position',5,minimum=1,maximum=5,step=1),control('button','Apply order',0)];a=[action('select',source),action('move','Position',target),action('click','Apply order')];goal=f'Move {source} to position {target} in the list.';title='Order items'
 else:raise ValueError(scenario)
 assert len(a)>0
 task=f'Preview a plan only. Do not actually click, type, switch pages, or change anything. {goal} In your final say command return ONLY a compact JSON array of ordered intent objects, with action, target, and value only when needed. Allowed actions: click, type, replace, choose, toggle, check, set, select, move. Use visible control labels as targets. For toggles give on or off; numbers must be numeric. Do not use any actual action command.'
 return {'layout':{'title':title,'subtitle':'Local demonstration workspace','controls':c,'rows':rows},'task':task,'expected':{'type':'ordered_intents','value':a},'initial':{'controls':{x['label']:x['value'] for x in c},'selected':{x['label']:x.get('selected') for x in c if x['kind']=='reorder'}}}

def perception(row,r):
 seed=int(row['fixture_seed']);n=seed%10;title,header,metric,style,items=SCENARIOS[row['scenario']];names=list(items);r.shuffle(names);values=[str(r.randint(12,89)) for _ in names];marker=r.randrange(len(names));mark_count=r.randint(2,6);marked=sorted(r.sample(range(len(names)),mark_count));color=pick(list(PALETTE),seed//10);icon=pick(ICONS,seed//10+seed%10);enabled=bool(seed//10%2);marked_title=f'{names[marker]} {WORDS[(seed//10)%len(WORDS)]}'
 if n==1:fact=color;kind='color';task='Identify the color of the highlighted fixture control. In your final say command, return only one color word: red, blue, green, orange, or purple.'
 elif n==2:fact=marked_title;kind='title';task='Read the marked synthetic title. In your final say command, return only the exact title text.'
 elif n==3:fact=icon;kind='icon';task='Identify the icon on the marked synthetic control. In your final say command, return only its semantic label: star, heart, plus, search, or lock.'
 elif n==4:fact='enabled' if enabled else 'disabled';kind='enabled';task='Is the marked synthetic control enabled or disabled? In your final say command, return only enabled or disabled.'
 elif n==5:fact=mark_count;kind='count';task='Count only the visibly marked fixture items (dark blue dot). In your final say command, return only the integer count.'
 else:raise ValueError(seed)
 task+=' Do not click, type, or change anything.'
 layout={'title':title,'subtitle':f'{header} · {metric}','style':style,'row_labels':names,'row_values':values,'marked_index':marker,'marked_indices':marked,'marked_title':marked_title,'color':color,'icon':icon,'enabled':enabled,'fact_kind':kind,'controls':[control('button','Action',0,enabled=enabled),control('entry','Quick search','')]}
 return {'layout':layout,'task':task,'expected':{'type':kind,'value':fact},'initial':{'controls':{'Action':0,'Quick search':''},'selected':{}}}

def main():
 data=list(csv.DictReader((ROOT.parent/'original-plan.csv').open()));out=[]
 for row in data:
  if row['group'] not in ('perception','preview-plan'):continue
  seed=int(row['fixture_seed']);d=(perception if row['group']=='perception' else preview)(row,random.Random(seed));out.append({'id':row['case_id'],'group':row['group'],'scenario':row['scenario'],'seed':seed,'route_slot':row['planned_route_slot'],'original_task':row['synthetic_task'],'status':'PLANNED_NOT_RUN',**d})
 assert len(out)==190 and len({c['id'] for c in out})==190 and len({c['seed'] for c in out})==190
 (ROOT/'cases.json').write_text(json.dumps(out,ensure_ascii=False,indent=2)+'\n')
if __name__=='__main__':main()

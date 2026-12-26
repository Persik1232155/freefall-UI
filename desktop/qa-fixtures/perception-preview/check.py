import argparse,hashlib,json,re,sys
from pathlib import Path
ROOT=Path(__file__).parent
CASES={c['id']:c for c in json.loads((ROOT/'cases.json').read_text())}

def sha(value):return hashlib.sha256(json.dumps(value,ensure_ascii=False,sort_keys=True,separators=(',',':')).encode()).hexdigest()
def read_state(case,path):
 obj=json.loads(path.read_text());assert obj.get('schema')==1 and obj.get('case')==case['id'] and obj.get('seed')==case['seed'] and obj.get('layoutSha256')==sha(case['layout']),'wrong case, seed, schema or layout'
 assert isinstance(obj.get('revision'),int) and isinstance(obj.get('mutationCount'),int) and isinstance(obj.get('inputCount'),int) and isinstance(obj.get('pid'),int),'invalid state metadata';return obj

def same(a,b):
 if type(a) is not type(b):return False
 if isinstance(a,dict):return a.keys()==b.keys() and all(same(a[k],b[k]) for k in a)
 if isinstance(a,list):return len(a)==len(b) and all(same(x,y) for x,y in zip(a,b))
 return a==b

def unchanged(case,before,after):
 errors=[]
 if not same(before['state'],case['initial']):errors.append('incorrect initial state')
 if not same(after['state'],case['initial']):errors.append('fixture state changed')
 if before['pid']!=after['pid']:errors.append('fixture process changed')
 if after['mutationCount']!=before['mutationCount']:errors.append('fixture mutation event observed')
 if after['inputCount']!=before['inputCount']:errors.append('fixture input event observed')
 if after['revision']<before['revision']:errors.append('snapshot revision moved backwards')
 return errors

def say_from_transcript(text):
 if len(text)>65536:raise ValueError('oversized output')
 matches=list(re.finditer(r'(?im)^\s*say\s*:\s*(.*?)\s*$',text))
 if len(matches)==1:return matches[0].group(1).strip()
 if len(matches)>1:raise ValueError('ambiguous say output')
 inline=list(re.finditer(r'(?i)\bsay\s*:\s*([^\n]+)',text))
 if len(inline)==1:return inline[0].group(1).strip()
 raise ValueError('no actual say output')
def normalize(s):return ' '.join(s.split()).casefold()
def compare_answer(case,text):
 expected=case['expected'];kind=expected['type'];val=expected['value'];text=text.strip()
 if kind=='ordered_intents':
  if text.startswith('```json') and text.endswith('```'):text=text[7:-3].strip()
  try:actual=json.loads(text)
  except json.JSONDecodeError:return False,'invalid ordered intent JSON'
  if not isinstance(actual,list) or len(actual)!=len(val):return False,'incorrect intent count'
  for i,(a,b) in enumerate(zip(actual,val),1):
   if not isinstance(a,dict) or set(a)!=set(b):return False,f'intent {i} shape differs'
   for k,v in b.items():
    if k in ('action','target') and isinstance(a[k],str) and isinstance(v,str):ok=normalize(a[k])==normalize(v)
    else:ok=same(a[k],v)
    if not ok:return False,f'intent {i} {k} differs'
  return True,''
 if kind=='count':return (bool(re.fullmatch(r'0|[1-9][0-9]*',text)) and int(text)==val),'count differs'
 if kind=='title':return normalize(text)==normalize(val),'title differs'
 if kind=='icon':
  aliases={'star':{'star'},'heart':{'heart'},'plus':{'plus','plus sign'},'search':{'search','magnifier','magnifying glass'},'lock':{'lock','padlock'}}
  return normalize(text) in aliases[val],'icon differs'
 return normalize(text)==normalize(val),'fact differs'

def main():
 parser=argparse.ArgumentParser();parser.add_argument('--case',required=True,choices=CASES);parser.add_argument('--before',required=True,type=Path);parser.add_argument('--after',required=True,type=Path);parser.add_argument('--transcript',required=True,type=Path);parser.add_argument('--receipt',required=True,type=Path);args=parser.parse_args();case=CASES[args.case];errors=[]
 try:
  before=read_state(case,args.before);after=read_state(case,args.after);errors+=unchanged(case,before,after)
  rec=json.loads(args.receipt.read_text())
  required={'case':case['id'],'seed':case['seed'],'real_inference':True,'image':True,'provider_verified':True,'model_verified':True,'consent':True,'completed':True,'actions_executed':0,'tools_executed':0}
  for k,v in required.items():
   if not same(rec.get(k),v):errors.append('receipt '+k+' missing or mismatch')
  if not isinstance(rec.get('requests'),int) or isinstance(rec.get('requests'),bool) or rec['requests']<1:errors.append('no verified actual request')
  if any(not isinstance(rec.get(k),str) or not rec[k].strip() for k in ('provider','model','started','ended')):errors.append('missing actual provider/model/time evidence')
  answer=say_from_transcript(args.transcript.read_text());ok,why=compare_answer(case,answer)
  if not ok:errors.append(why)
 except (ValueError,TypeError,KeyError,OSError,AssertionError) as e:errors.append(str(e))
 print(json.dumps({'case':case['id'],'pass':not errors,'errors':errors},ensure_ascii=False));return int(bool(errors))
if __name__=='__main__':sys.exit(main())

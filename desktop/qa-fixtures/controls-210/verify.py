import argparse,json,hashlib,sys
from pathlib import Path
CASES={c['id']:c for c in json.loads(Path(__file__).with_name('cases.json').read_text())}
def same(a,b):
 if type(a)!=type(b):return False
 if isinstance(a,dict):return a.keys()==b.keys() and all(same(a[k],b[k]) for k in a)
 if isinstance(a,list):return len(a)==len(b) and all(same(x,y) for x,y in zip(a,b))
 return a==b
def compare(c,b,a):
 errors=[];h=hashlib.sha256(json.dumps(c['layout'],sort_keys=True,ensure_ascii=False,separators=(',',':')).encode()).hexdigest()
 for s in (b,a):
  for k,v in {'schema':1,'case':c['id'],'seed':c['seed'],'layoutSha256':h}.items():
   if not same(s.get(k),v):errors.append('invalid '+k)
 if b.get('pid')!=a.get('pid'):errors.append('different PID')
 if not same(b.get('state'),c['initial']):errors.append('initial state mismatch')
 if not same(a.get('state'),c['expected']):errors.append('final state mismatch')
 hist=a.get('history',[]);prior=b.get('history',[])
 if not prior or hist[:len(prior)]!=prior:errors.append('history not continuous')
 ix=len(prior)
 for wanted in c['checkpoints']:
  while ix<len(hist) and not same(hist[ix],wanted):ix+=1
  if ix==len(hist):errors.append('ordered checkpoint missing');break
  ix+=1
 changed={k for k in c['initial']['controls'] if not same(c['initial']['controls'][k],c['expected']['controls'][k])}
 for st in hist[len(prior):]:
  for key in c['initial']['controls']:
   if key not in changed and not same(st['controls'][key],c['initial']['controls'][key]):errors.append('unrelated state changed '+key)
 for spec in c['layout']['controls']:
  k=spec['label']
  if k not in changed or spec['kind'] not in ('check','switch','radio','combo','tabs','nav','swatches','format','button','expand','dialog'):continue
  vals=[]
  for st in hist:
   val=st['controls'][k]
   if not vals or not same(vals[-1],val):vals.append(val)
  if len(vals)!=2 or not same(vals[0],c['initial']['controls'][k]) or not same(vals[1],c['expected']['controls'][k]):errors.append('unexpected discrete transitions '+k)
 if len(hist)>=4096:errors.append('history bound reached; outcome cannot be attested')
 if a.get('revision',0)<=b.get('revision',0):errors.append('state revision did not advance')
 if a.get('mutationCount',0)<=b.get('mutationCount',0):errors.append('no recorded mutation')
 return errors
def main():
 p=argparse.ArgumentParser();p.add_argument('--case',choices=CASES,required=True);p.add_argument('--before',type=Path,required=True);p.add_argument('--after',type=Path,required=True);p.add_argument('--receipt',type=Path,required=True);a=p.parse_args();c=CASES[a.case];errors=compare(c,json.loads(a.before.read_text()),json.loads(a.after.read_text()));r=json.loads(a.receipt.read_text())
 for k,v in {'case':c['id'],'seed':c['seed'],'real_inference':True,'image':True,'provider_verified':True,'model_verified':True,'consent':True,'completed':True}.items():
  if not same(r.get(k),v):errors.append('invalid receipt '+k)
 if any(not isinstance(r.get(k),str) or not r[k].strip() for k in ['provider','model','started','ended']):errors.append('actual route/time evidence missing')
 for k in ['requests','actions_executed']:
  if type(r.get(k))!=int or r[k]<1:errors.append('no verified '+k)
 print(json.dumps({'case':c['id'],'pass':not errors,'errors':errors}));return int(bool(errors))
if __name__=='__main__':sys.exit(main())

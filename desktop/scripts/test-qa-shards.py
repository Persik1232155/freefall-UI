"""Registry/ledger tests only, entirely synthetic receipts (not LLM results)."""
import copy,pathlib,json,sys
from verify_qa_shards import registry,aggregate,MODEL,PROVIDER
root=pathlib.Path(__file__).resolve().parents[1]/'qa-fixtures'
reg=registry(root);assert reg==json.loads((root/'shard-registry.json').read_text())
assert len([s for s in reg['shards'] if s['group']=='ordinary'])==35
assert len([s for s in reg['shards'] if s['group']=='temporal'])==10
assert all(sum(s['case_count'] for s in reg['shards'] if s['group']=='ordinary' and s['route']==r)==80 for r in ('R1','R2','R3','R4','R5'))
ids=[c['id'] for s in reg['shards'] for c in s['cases']]
assert len(ids)==len(set(ids))==487 and set(ids)=={f'LLM-{i:03d}' for i in range(1,488)}
assert all(0<s['case_count']<=12 for s in reg['shards'])
assert set(reg['hard_blocked_original_cases'])=={'LLM-470','LLM-471','LLM-487'}
assert {x['id'] for x in reg['revised_excluded_from_original_count']}=={'LLM-470L','LLM-471L','LLM-487L'}
s=reg['shards'][0];c=s['cases'][0];commit='a'*40
def doc(rid,status='PASS',n=1,**row):
    return {'commit':commit,'model':MODEL,'run_id':rid,'job_id':rid+10,'run_attempt':1,'shard':s['id'],'results':[{'case':c['id'],'seed':c['seed'],'route':c['route'],'mode':c['mode'],'provider':PROVIDER,'model':MODEL,'status':status,'requests':n,'real_image_receipts':n,'completed':status=='PASS','terminal_state':'finished' if status=='PASS' else 'error','submission':'Ctrl+Enter','before_sha256':'0'*64,'after_sha256':'1'*64,**row}]}
a=aggregate(reg,[doc(1)],commit);assert a['unique_attempted']==a['unique_actual_model_cases']==a['unique_latest_passed']==1 and a['not_attempted']==399
a=aggregate(reg,[doc(1),doc(2,'FAIL_ACTUAL_LLM_ORACLE')],commit);assert a['unique_attempted']==a['unique_actual_model_cases']==1 and a['unique_latest_passed']==0 and a['actual_completed_image_requests_all_attempts']==2
a=aggregate(reg,[doc(1,'BLOCKED_NO_LLM_REQUEST',0)],commit);assert a['unique_attempted']==1 and a['unique_actual_model_cases']==a['unique_latest_passed']==0
bad=[
 [doc(1),doc(1)],
 [doc(1,route='R2')],
 [doc(1,model='wrong')],
 [doc(1,seed=-1)],
 [doc(1,case='LLM-487')],
 [doc(1,n=0)],
 [doc(1,terminal_state='error')],
 [doc(1,before_sha256='none')],
 [doc(1,'FAIL_ACTUAL_LLM_ORACLE',0)],
 [doc(1,'BLOCKED_NO_LLM_REQUEST',1)],
]
x=doc(1);x['results'].append(copy.deepcopy(x['results'][0]));bad.append([x])
x=doc(1);x['commit']='b'*40;bad.append([x])
x=doc(1);x['shard']=next(s['id'] for s in reg['shards'] if s['group']=='temporal');bad.append([x])
for xs in bad:
    try:aggregate(reg,xs,commit)
    except ValueError:pass
    else:raise AssertionError('Invalid synthetic receipt accepted')
print('Registry: 487 unique original cases, 400 ordinary in 35 shards and 87 temporal in 10; 13 invalid ledger cases rejected, 3 valid aggregation cases, 0 LLM runs.')

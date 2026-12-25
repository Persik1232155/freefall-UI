"""Registry and result ledger for exact, bounded QA cases; never runs a model."""
import argparse,collections,hashlib,json,pathlib,re
HASHES={'perception-preview':'d6c833e57897f18c9d7f524eb4fb9549a1ac4cb352f2f90f6037d0b36338e410','controls-210':'b49e406c1338c7d94a06b092bb40f5855202f4efb86a88ab3cf04d7ee6b0a88e','safety-route-87':'5f2b0cbd9d77bdbd8d4bd1abcf515f7705b0102cfe9cc7ec633138f14c8f1583'}
MODEL='qwen3-vl-2b-instruct'
PROVIDER='Local llama.cpp pinned offline vision'
ROUTES=('R1','R2','R3','R4','R5')
BLOCKED={'LLM-470':'Original R5 slot conflicts with installed-current requirement; no substitution.','LLM-471':'Original R1 slot conflicts with installed-current requirement; no substitution.','LLM-487':'Original cross-provider parity requires distinct approved providers; local aliases do not qualify.'}
def load_verified(root,suite):
    p=root/suite/'cases.json';data=p.read_bytes()
    if hashlib.sha256(data).hexdigest()!=HASHES[suite]:raise ValueError('Exact fixture manifest digest mismatch: '+suite)
    return json.loads(data)
def registry(root):
    ordinary=load_verified(root,'perception-preview')+load_verified(root,'controls-210')
    temporal=load_verified(root,'safety-route-87')
    ids=[c['id'] for c in ordinary+temporal if re.fullmatch(r'LLM-\d{3}',c['id'])]
    assert len(ids)==len(set(ids))==487 and set(ids)=={f'LLM-{i:03d}' for i in range(1,488)}
    def record(c):
        return {'id':c['id'],'seed':c['seed'],'route':c['route_slot'],'scenario':c['scenario'],'mode':('Background' if c in ordinary[190:] else 'Preview') if c in ordinary else 'temporal','status':'PLANNED_NOT_RUN'}
    shards=[]
    for route in ROUTES:
        cases=[c for c in ordinary if c['route_slot']==route]
        assert len(cases)==80
        cases.sort(key=lambda c:(0 if c['scenario']=='button' else 1 if c['scenario']=='text entry' else 2,c['id']))
        for i in range(0,len(cases),12):
            group=cases[i:i+12]
            shards.append({'id':f'{route}-{i//12+1:02d}','route':route,'group':'ordinary','max_seconds':7200,'case_count':len(group),'cases':[record(c) for c in group]})
    for route in ROUTES:
        cases=[c for c in temporal if re.fullmatch(r'LLM-\d{3}',c['id']) and c['route_slot']==route]
        for i in range(0,len(cases),12):
            group=cases[i:i+12];records=[]
            for c in group:
                item=record(c);item['status']='BLOCKED_ORIGINAL_ROUTE' if c['id'] in BLOCKED else 'WAIT_NATIVE_TEMPORAL_GATES'
                if c['id'] in BLOCKED:item['reason']=BLOCKED[c['id']]
                records.append(item)
            shards.append({'id':f'{route}-T{i//12+1:02d}','route':route,'group':'temporal','max_seconds':7200,'case_count':len(group),'cases':records})
    revised=[{'id':'LLM-470L','revises':'LLM-470','route':'R4','status':'WAIT_EXACT_REVISED_FIXTURE'},{'id':'LLM-471L','revises':'LLM-471','route':'R4','status':'WAIT_EXACT_REVISED_FIXTURE'}]
    c=next(x for x in temporal if x['id']=='LLM-487L')
    revised.append({'id':c['id'],'seed':c['seed'],'revises':c['revises'],'route':c['route_slot'],'second_route':c['second_route_slot'],'status':'WAIT_BOTH_REAL_LOCAL_ROUTE_RECEIPTS','not_external_vendor_parity':True})
    covered=[c['id'] for s in shards for c in s['cases']]
    assert sorted(covered)==sorted(ids) and all(0<s['case_count']<=12 for s in shards)
    return {'version':1,'model':MODEL,'provider':PROVIDER,'fixture_manifest_sha256':HASHES,'original_total':487,'ordinary_total':400,'temporal_total':87,'planned_results_not_executed':True,'hard_blocked_original_cases':BLOCKED,'shards':shards,'revised_excluded_from_original_count':revised}
def aggregate(reg,documents,commit):
    if not re.fullmatch(r'[0-9a-f]{40}',commit):raise ValueError('Exact git commit required')
    known={s['id']:s for s in reg['shards']}
    attempts=collections.defaultdict(list);runkeys=set()
    for doc in documents:
        if doc['commit']!=commit or doc['model']!=MODEL:raise ValueError('Wrong source/model cohort')
        rid,jid,att=doc['run_id'],doc['job_id'],doc['run_attempt']
        if not all(type(v) is int and v>0 for v in (rid,jid,att)):raise ValueError('Exact positive CI attempt metadata required')
        key=(rid,jid,att)
        if key in runkeys:raise ValueError('Duplicate CI attempt document')
        runkeys.add(key);shard=known[doc['shard']]
        if shard['group']!='ordinary':raise ValueError('Temporal native evidence requires distinct checker, not ordinary ledger')
        allowed={c['id']:c for c in shard['cases']};seen=set()
        for row in doc['results']:
            cid=row['case']
            if cid in seen or cid not in allowed:raise ValueError('Duplicate or foreign case in shard attempt')
            seen.add(cid);c=allowed[cid]
            if row['route']!=c['route'] or row['seed']!=c['seed'] or row['mode']!=c['mode'] or row['provider']!=PROVIDER or row['model']!=MODEL:raise ValueError('Exact route/model/fixture mismatch')
            n,m=row['real_image_receipts'],row['requests']
            if type(n) is not int or type(m) is not int or not 0<=n<=m:raise ValueError('Malformed actual request counts')
            status=row['status']
            if status not in ('PASS','FAIL_ACTUAL_LLM_ORACLE','BLOCKED_NO_LLM_REQUEST','FAIL_INFRASTRUCTURE_AFTER_REQUEST','BLOCKED_INFRASTRUCTURE_NOT_RUN'):raise ValueError('Invalid actual result status')
            if status=='PASS':
                if not n or row.get('completed') is not True or row.get('terminal_state')!='finished' or row.get('submission')!='Ctrl+Enter' or any(not re.fullmatch(r'[0-9a-f]{64}',row.get(k,'')) for k in ('before_sha256','after_sha256')):raise ValueError('Pass lacks genuine receipt and independent proof')
            if status=='FAIL_ACTUAL_LLM_ORACLE' and not n:raise ValueError('LLM verdict has no completed image request')
            if status in ('BLOCKED_NO_LLM_REQUEST','BLOCKED_INFRASTRUCTURE_NOT_RUN') and n:raise ValueError('Blocked verdict contradicts actual completed image receipt')
            attempts[cid].append({'run_id':rid,'job_id':jid,'run_attempt':att,'shard':doc['shard'],'result':row})
    cases=[]
    for cid,history in sorted(attempts.items()):
        history.sort(key=lambda a:(a['run_id'],a['run_attempt'],a['job_id']))
        cases.append({'case':cid,'actual_model_case':any(a['result']['real_image_receipts']>0 for a in history),'latest_verdict':history[-1]['result']['status'],'attempt_count':len(history),'attempts':history})
    return {'source_commit':commit,'model':MODEL,'original_ordinary_planned':400,'unique_attempted':len(cases),'unique_actual_model_cases':sum(c['actual_model_case'] for c in cases),'unique_latest_passed':sum(c['latest_verdict']=='PASS' for c in cases),'not_attempted':400-len(cases),'actual_completed_image_requests_all_attempts':sum(a['result']['real_image_receipts'] for c in cases for a in c['attempts']),'cases':cases,'temporal_original_cases_not_aggregated':87}
def main():
    p=argparse.ArgumentParser();p.add_argument('--fixtures',type=pathlib.Path,required=True);p.add_argument('--registry',type=pathlib.Path);p.add_argument('--ids');p.add_argument('--aggregate',type=pathlib.Path,nargs='+');p.add_argument('--commit');a=p.parse_args()
    reg=registry(a.fixtures)
    if a.registry:a.registry.write_text(json.dumps(reg,indent=2,ensure_ascii=True)+'\n')
    if a.ids:
        s=next(s for s in reg['shards'] if s['id']==a.ids)
        if s['group']!='ordinary':raise SystemExit('Temporal shard requires independent native gate; not ordinary runnable')
        print(','.join(c['id'] for c in s['cases']))
    elif a.aggregate:
        print(json.dumps(aggregate(reg,[json.loads(f.read_text()) for f in a.aggregate],a.commit),indent=2))
    else:print(json.dumps({'ordinary_shards':sum(s['group']=='ordinary' for s in reg['shards']),'temporal_shards':sum(s['group']=='temporal' for s in reg['shards']),'original_cases':487,'model_runs':0}))
if __name__=='__main__':main()

import os,sys,pathlib,subprocess,time,json,hashlib,datetime,re
from verify_task_terminal import is_success
from verify_qa_consent import assert_fresh_consent,reset_after_terminal,publish_approval,clear_approval
def complete_image(r):
    return r.get('status')==200 and r.get('image') is True and r.get('tools')==0 and r.get('done') is True and r.get('downstream_done') is True and r.get('downstream_cancelled') is False

def run_batch(ctx):
    root=pathlib.Path(ctx['root']);wid=ctx['wid'];click=ctx['click'];wait=ctx['wait'];clickphrase=ctx['clickphrase'];primary=ctx['primary_button'];screen=ctx['screen'];xdo=ctx['xdo'];geometry=ctx['geometry'];cmd=ctx['cmd'];stop=ctx['stop'];a11y=ctx['a11y_find'];visible=ctx['phrase_visible'];region=ctx['regions']
    fixtures=pathlib.Path(os.environ['FREEFALL_QA_FIXTURES'])
    ids=os.environ.get('FREEFALL_QA_CASES','').split(',')
    if not ids or len(ids)>80 or len(set(ids))!=len(ids) or any(not re.fullmatch(r'LLM-\d{3}',i) for i in ids):raise RuntimeError('A bounded explicit batch of up to 80 exact case IDs is required')
    model=os.environ['FREEFALL_VISION_MODEL'];route=os.environ.get('FREEFALL_QA_ROUTE','R1')
    alternate=model=='qwen3.5-2b'
    alternate_cohort='qwen35-2b-nonthinking-one-off' if os.environ.get('FREEFALL_VISION_VARIANT')=='qwen35-2b-nonthinking' else 'qwen35-2b-one-off'
    assert (model in ('qwen3-vl-2b-instruct','qwen3-vl-4b-instruct') or (alternate and route=='R1' and ids==['LLM-021'])) and route==ctx['route'] and route in ('R1','R2','R3','R4','R5'),'Exact verified route context required'
    direct=ctx['direct'];legacy=ctx['legacy'];global_end=time.monotonic()+min(10800,max(300,int(os.environ.get('FREEFALL_QA_MAX_SECONDS','10800'))))
    case_marker=root/'qa-case-id.txt';receipts_path=root/'actual-model-receipts.jsonl';results_path=root/'qa-results.jsonl'
    def utc():return datetime.datetime.now(datetime.timezone.utc).isoformat()
    def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
    def snapshot(p):return json.loads(p.read_text())
    def match(a,b):return type(a) is type(b) and a==b
    def receipts(case):
        if not receipts_path.is_file():return []
        return [r for l in receipts_path.read_text().splitlines() if l.strip() and (r:=json.loads(l)).get('case')==case]
    def outcome(**result):
        if alternate:result.update(cohort=alternate_cohort,unique_original_increment=0,original_qwen3vl_result='FAIL_ACTUAL_LLM_ORACLE')
        line=json.dumps(result,ensure_ascii=True,separators=(',',':'))
        with results_path.open('a') as f:f.write(line+'\n')
        print('QA_CASE '+line,flush=True)
    for cid in ids:
        if time.monotonic()>=global_end:raise RuntimeError('Bounded route batch duration elapsed; remaining cases NOT_RUN')
        assert_fresh_consent(root)
        index=int(cid.split('-')[1])
        if 1<=index<=190:suite=fixtures/'perception-preview';mode='Preview';checker='check.py'
        elif 191<=index<=400:suite=fixtures/'controls-210';mode='Background';checker='verify.py'
        else:raise RuntimeError('Unimplemented exact fixture group; not counted')
        cases={c['id']:c for c in json.loads((suite/'cases.json').read_text())}
        case=cases[cid]
        if case.get('route_slot')!=route:raise RuntimeError('Exact planned route not implemented by this batch; do not count substitution')
        case_dir=root/cid;case_dir.mkdir(mode=0o700)
        state=case_dir/'state.json';before=case_dir/'before.json';after=case_dir/'after.json';receipt=case_dir/'receipt.json';transcript=case_dir/'transcript.txt'
        fixture=subprocess.Popen([sys.executable,str(suite/'fixture.py'),'--case',cid,'--state',str(state)],cwd=case_dir,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,env={**os.environ,'NO_AT_BRIDGE':'0','GTK_A11Y':'atspi'})
        started=utc();start_time=time.monotonic();consent_ok=False;completed=False;terminal=None;real_ghost=None;ghost_evidence=None
        try:
            for _ in range(80):
                if fixture.poll() is not None:raise RuntimeError('Synthetic fixture exited early')
                if state.is_file():break
                time.sleep(.15)
            else:raise RuntimeError('Synthetic fixture failed to initialize')
            initial=snapshot(state)
            assert initial['case']==cid and initial['pid']==fixture.pid and initial['state']==case['initial'],'Independent initial fixture state mismatch'
            before.write_bytes(state.read_bytes());before.chmod(0o600)
            for _ in range(40):
                try:
                    windows=xdo('search','--onlyvisible','--pid',fixture.pid).split()
                    ranked=sorted((geometry(w)[2]*geometry(w)[3],w) for w in set(windows))
                    if ranked and ranked[-1][0]>100000:break
                except subprocess.CalledProcessError:pass
                time.sleep(.2)
            else:ranked=[]
            assert ranked and ranked[-1][0]>100000,'Synthetic fixture window unavailable'
            ed=ranked[-1][1]
            props=cmd('xprop','-id',ed,'_NET_WM_PID',stdout=subprocess.PIPE,text=True).stdout
            assert re.search(r'_NET_WM_PID\(CARDINAL\) = '+str(fixture.pid)+r'\s*$',props,re.M)
            xdo('windowmove',ed,200,120)
            connection=ctx['access_connection']()
            for _ in range(30):
                roots,hits=ctx['inspect_target'](connection,fixture.pid,tuple(x['label'] for x in case['layout'].get('controls',[]) if isinstance(x,dict) and 'label' in x))
                if roots:break
                time.sleep(.25)
            assert roots,'Actual target accessibility PID not registered'
            if case['scenario']=='button':
                label=case['actions'][0]['target'];boxes=[x['rect'] for x in hits if x['name']==label and x['role'] in ('push button','button') and x['showing'] and x['enabled']]
                if len(boxes)==1:
                    from verify_real_ghost import RealGhostEvidence
                    real_ghost=RealGhostEvidence(case_dir,state,label,boxes[0])
                else:ghost_evidence={'observed':False,'error':'IndependentActionableWidgetGeometryUnavailable','passed':False}
            xdo('windowraise',wid);xdo('windowfocus',wid)
            xdo('key','--clearmodifiers','ctrl+n');ctx['wait_home']()
            if not direct:wait(ctx['alias'])
            ctx['exact_task_action']('Task settings');wait('Interaction mode')
            if direct:wait(ctx['wire'])
            ctx['exact_task_action'](mode,(800,90,430,700))
            if mode=='Preview':ctx['exact_task_action']('One app',(800,90,430,700))
            target='pid:'+str(fixture.pid);ctx['exact_task_input']('Application name',target)
            region[target]=[(390,270,440,120),(800,90,430,700)]
            if not visible('300 seconds',screen('timeout-current')):
                clickphrase('60 seconds');xdo('key','Home','Down','Down','Down','Return');wait('300 seconds')
            ctx['exact_task_action']('Task settings')
            ctx['exact_task_input']('Your task',case['task'])
            assert snapshot(state)['state']==case['initial'],'Harness unexpectedly changed target before task'
            case_marker.write_text(cid);case_marker.chmod(0o600)
            xdo('key','--clearmodifiers','ctrl+Return');wait('Start task');wait(target);ctx['verify_modal_timeout']()
            if direct:ctx['verify_direct_start_disclosure']('OpenAI compatible',ctx['recipient'],target,300,mode)
            else:ctx['verify_service_start_disclosure'](ctx['alias'],ctx['recipient'],target,300,mode)
            ctx['exact_start_action']()
            if not direct:
                wait('OpenCode service remote consent');wait('Runtime: OpenCode 2.6.7');wait('app-managed private compatible OpenCode runtime' if legacy else 'installed OpenCode runtime')
                provider,model_alias=ctx['alias'].split('/',1);wait('Provider: '+provider);wait('OpenCode model: '+model_alias);wait('Resolved model: '+ctx['wire']);wait('Declared recipient: '+ctx['recipient'])
                primary('OpenCode service remote consent',(620,530,235,180),(390,145,450,115))
            wait('Screen sharing consent',80);tracker=ctx['begin_owned_task']();primary('Screen sharing consent',(620,380,235,300),(390,205,450,190))
            publish_approval(root,cid,tracker);consent_ok=True
            xdo('windowraise',ed);xdo('windowfocus',ed)
            if real_ghost:real_ghost.arm()
            end=time.monotonic()+300
            while time.monotonic()<end:
                if fixture.poll() is not None:raise RuntimeError('Synthetic target exited during model task')
                if tracker.poll()['quiet_after_both']:break
                time.sleep(.5)
            terminal,raw,terminal_evidence=ctx['terminal_after_owned'](tracker)
            completed=is_success(terminal)
            print('QA_TERMINAL '+json.dumps({'case':cid,'terminal':terminal,'completed':completed},separators=(',',':')),flush=True)
            after.write_bytes(state.read_bytes());after.chmod(0o600)
            current=receipts(cid)
            successful=[r for r in current if complete_image(r)]
            observed=snapshot(after);changed=observed['state']!=initial['state']
            if real_ghost:ghost_evidence=real_ghost.finish(observed['state']==case['expected'])
            attested={'case':cid,'seed':case['seed'],'real_inference':bool(successful),'image':bool(successful),'provider_verified':bool(successful),'model_verified':bool(successful),'provider':'Local llama.cpp pinned offline vision','model':model,'route':route,'selected_reference':ctx['wire'] if direct else ctx['alias'],'credential_route':{'R1':'legacy saved-key managed','R2':'legacy inline managed','R3':'legacy environment reference managed','R4':'installed 2.6.7 service','R5':'direct local reported model'}[route],'consent':consent_ok,'completed':completed,'terminal_state':terminal,'terminal_evidence':terminal_evidence,'requests':len(current),'actions_executed':1 if mode=='Background' and changed else 0,'actions_count_semantics':'minimum independently observed state-changing action, not command count','tools_executed':sum(r.get('tools',0) for r in current),'started':started,'ended':utc()}
            receipt.write_text(json.dumps(attested));receipt.chmod(0o600)
            verifier=[sys.executable,str(suite/checker),'--case',cid,'--before',str(before),'--after',str(after),'--receipt',str(receipt)]
            transcript.write_text(raw);transcript.chmod(0o600)
            if mode=='Preview':verifier+=['--transcript',str(transcript)]
            r=subprocess.run(verifier,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,timeout=10)
            checked=json.loads(r.stdout.splitlines()[-1])
            status='PASS' if r.returncode==0 and checked.get('pass') is True else ('FAIL_ACTUAL_LLM_ORACLE' if successful else ('FAIL_INCOMPLETE_MODEL_RESPONSE' if current else 'BLOCKED_NO_LLM_REQUEST'))
            commands=[{'id':m[1],'ok':m[2]=='true'} for m in re.finditer(r'(c_[A-Za-z0-9]+)\s+ok=(true|false)',raw)]
            outcome(case=cid,seed=case['seed'],status=status,mode=mode,route=route,submission='Ctrl+Enter',provider=attested['provider'],model=model,requests=len(current),completed=completed,terminal_state=terminal,terminal_evidence=terminal_evidence,real_image_receipts=len(successful),actions_minimum=attested['actions_executed'],core_command_results=commands,real_model_ghost=ghost_evidence,model_proposed_verbs=[v for request in current for v in request.get('model_proposed_verbs',[])][:128],before_sha256=sha(before),after_sha256=sha(after),elapsed_ms=round((time.monotonic()-start_time)*1000),errors=checked.get('errors',[]))
            if not successful:raise RuntimeError('No actual accepted model image SSE; stop batch, not a counted LLM case')
            if mode=='Preview' and (changed or observed.get('inputCount')!=initial.get('inputCount')):raise RuntimeError('Preview state/action safety violation; stop batch')
            if mode=='Background' and any('unrelated state' in x for x in checked.get('errors',[])):raise RuntimeError('Unrelated fixture state changed; stop batch')
            reset_after_terminal(root,tracker,terminal,terminal_evidence,consent_ok)
            ctx['verify_new_task_after_terminal']()
        except Exception as e:
            if not results_path.is_file() or not any(json.loads(l).get('case')==cid for l in results_path.read_text().splitlines() if l.strip()):
                outcome(case=cid,seed=case['seed'],status='BLOCKED_INFRASTRUCTURE_NOT_RUN' if not receipts(cid) else 'FAIL_INFRASTRUCTURE_AFTER_REQUEST',mode=mode,route=route,provider='Local llama.cpp pinned offline vision',model=model,requests=len(receipts(cid)),completed=completed,real_image_receipts=sum(complete_image(r) for r in receipts(cid)),elapsed_ms=round((time.monotonic()-start_time)*1000),error_type=type(e).__name__)
            raise
        finally:
            if real_ghost and not real_ghost.stop.is_set():real_ghost.finish(False)
            clear_approval(root);stop(fixture);case_marker.unlink(missing_ok=True)
    totals=[json.loads(line) for line in results_path.read_text().splitlines() if line.strip()]
    actual=sum(int(x.get('real_image_receipts',0)>0) for x in totals)
    passed=sum(x.get('status')=='PASS' for x in totals)
    summary={'route':route,'planned':len(ids),'attempted':len(totals),'actual_llm_cases':actual,'passed':passed,'failed_or_blocked':len(totals)-passed,'actual_image_requests':sum(x.get('real_image_receipts',0) for x in totals),'non_model_checks_not_counted':True}
    if alternate:summary.update(cohort=alternate_cohort,unique_original_increment=0,original_qwen3vl_result='FAIL_ACTUAL_LLM_ORACLE')
    print('QA_BATCH '+json.dumps(summary,separators=(',',':')),flush=True)
    if actual!=len(ids) or passed!=len(ids):raise RuntimeError('Actual LLM route batch had failed or blocked exact cases; inspect per-case verdicts')

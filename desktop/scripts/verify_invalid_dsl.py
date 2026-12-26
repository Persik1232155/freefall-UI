from verify_prompt_envelope import decode_user,fixture_rows

INITIAL={'count':0,'text':'','reference':'UNCHANGED','flag':False,'entry_changes':0}

def invalid_dsl_response(messages,observed,prior_requests,require_managed=True):
    if type(prior_requests) is not int or not 0<=prior_requests<8:raise ValueError('Bounded original invalid DSL retry limit exceeded')
    if observed!=INITIAL:raise ValueError('Independent target unexpectedly mutated during invalid DSL stress')
    decoded=decode_user(messages[-1],require_managed=require_managed)
    hits=[r['id'] for r in fixture_rows(decoded['text']) if r['role']=='button' and r['name']=='Add one']
    if len(hits)!=1 or type(hits[0]) is not int or hits[0]<1:raise ValueError('Actual unique current scoped element not attested')
    return 'qa_invalid_command #'+str(hits[0])+'\n'

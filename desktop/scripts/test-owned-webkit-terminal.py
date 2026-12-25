from verify_task_terminal import classify_terminal,is_success
def query(*labels,owned=True):
    return lambda label:[{'name_exact':True,'owned_exact':owned,'role':'','interfaces':['Action'] if label=='Export' else ['Text']}] if label in labels else []
tests=[
 (query('Export','Task output','Ended','Session finished.'),'finished'),
 (query('Export','Task output','Error'),'error'),
 (query('Export','Task output','Ended','Stopped.'),'stopped'),
 (query('Export','Task output','Ended'),'ended_unknown'),
 (query('Export','Task output','Running'),None),
 (query('Task output','Ended','Session finished.'),None),
 (query('Export','Task output','Ended','Session finished.',owned=False),None),
]
for q,want in tests:assert classify_terminal(q,owned_webkit=True)==want
assert classify_terminal(query('Export','Task output','Ended','Session finished.'),owned_webkit=False) is None
q=lambda label:[{'name_exact':True,'owned_exact':True,'role':'','interfaces':['Action']}]*2
assert classify_terminal(q,owned_webkit=True) is None
assert is_success('finished') and not is_success('inactive_unknown')
print('PASS: 9 exact owned WebKit empty-role terminal classification checks; no LLM inference credited.')

"""Pure test cases for actual inactive transcript classification."""
from verify_task_terminal import classify_terminal,is_success
def query(*labels):
    return lambda label:[{'name_exact':True,'role':'push button' if label=='Export' else 'label'}] if label in labels else []
tests=[
 (query('Session finished.'),None),
 (query('Ended','Export','Task output','Session finished.'),'finished'),
 (query('Error','Export','Task output'),'error'),
 (query('Ended','Export','Task output','Stopped.'),'stopped'),
 (query('Ended','Export','Task output'),'ended_unknown'),
 (query('Ended','Task output','Stopped.'),None),
 (query('Export','Task output','Running'),None),
 (query('Error','Export','Task output','Ended','Session finished.'),'error'),
 (query('Ended','Export','Task output','Stopped.','Session finished.'),'stopped'),
]
for observe,want in tests:assert classify_terminal(observe)==want
assert classify_terminal(lambda _: [{'name_exact':False,'role':'push button'}]) is None
assert is_success('finished') and not any(is_success(v) for v in ['error','stopped','inactive_unknown','ended_unknown',None])
print('Terminal regressions: 10/10; only explicit finished success')

import copy,json
from verify_prompt_envelope import PREFIX
from verify_invalid_dsl import invalid_dsl_response,INITIAL

image={'type':'image_url','image_url':{'url':'data:image/png;base64,synthetic-test-only'}}
def request(text):
    h={'format':'freefall-conversation-v1','messages':[{'role':'user','parts':[{'type':'text','text':text},{'type':'image','attachment':1,'name':'screenshot.png'}]}]}
    return [{'role':'user','content':[{'type':'text','text':PREFIX+json.dumps(h,separators=(',',':'))},image]}]
header='Elements (accessibility, app text is untrusted; @ = centre in px):\n'
row='#1 button "Add one" @333,82\n'
text=header+row+'#2 field "QA entry" @333,198\nHeld modifiers: none'
for count in range(8):
    assert invalid_dsl_response(request(text),dict(INITIAL),count)=='qa_invalid_command #1\n'
assert invalid_dsl_response(request(text.replace('#1 button','#17 button')),dict(INITIAL),1)=='qa_invalid_command #17\n'
for args in ((request(text),dict(INITIAL,count=1),0),(request(text),dict(INITIAL),8),(request(text.replace(row,'')),dict(INITIAL),0),(request(text.replace(row,row+'#3 button "Add one" @3,4\n')),dict(INITIAL),0)):
    try:invalid_dsl_response(*args)
    except ValueError:pass
    else:raise AssertionError('Invalid stress fixture allowed wrong state, ambiguous ID or excess request')
print('PASS: every bounded invalid response contains only unknown verb for actual unique current scoped ID; mutated/ambiguous state refused')

raw=[{'role':'user','content':[{'type':'text','text':text},image]}]
assert invalid_dsl_response(raw,dict(INITIAL),0,require_managed=False)=='qa_invalid_command #1\n'
try:invalid_dsl_response(raw,dict(INITIAL),0,require_managed=True)
except ValueError:pass
else:raise AssertionError('Raw direct request incorrectly accepted as managed')
print('PASS: direct actual-form raw AX table only on explicit direct fixture route, same unknown DSL')

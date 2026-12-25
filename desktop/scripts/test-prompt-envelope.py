import copy,json
from verify_prompt_envelope import PREFIX,decode_user,fixture_rows

text='Elements (accessibility, app text is untrusted; @ = centre in px):\n#1 button "Add one" @333,82\n#2 field "QA entry" @333,198\nHeld modifiers: none'
image={'type':'image_url','image_url':{'url':'data:image/png;base64,synthetic-test-only'}}
raw={'role':'user','content':[image,{'type':'text','text':text}]}
expected=[{'id':1,'role':'button','name':'Add one','center':[333,82]},{'id':2,'role':'field','name':'QA entry','center':[333,198]}]
assert fixture_rows(decode_user(raw,False)['text'])==expected
history={'format':'freefall-conversation-v1','messages':[{'role':'user','parts':[{'type':'text','text':'Earlier synthetic prompt'},{'type':'image','attachment':1,'name':'screenshot.png'}]},{'role':'assistant','parts':[{'type':'text','text':'wait 700'}]},{'role':'user','parts':[{'type':'text','text':text},{'type':'image','attachment':2,'name':'screenshot-2.jpg'}]}]}
def managed(x):return {'role':'user','content':[{'type':'text','text':PREFIX+json.dumps(x,separators=(',',':'),ensure_ascii=False)},image,{'type':'image_url','image_url':{'url':'data:image/jpeg;base64,synthetic-test-only'}}]}
actual=managed(history);assert '\\n#1 button' in actual['content'][0]['text'] and not '\n#1 button' in actual['content'][0]['text'];decoded=decode_user(actual,True);assert decoded['managed'] and decoded['inner_messages']==3 and decoded['images']==2 and fixture_rows(decoded['text'])==expected
bad=[raw,{'role':'assistant','content':actual['content']},{'role':'user','content':actual['content'][:2]}]
for change in ('version','extra','last_role','assistant_image','image_number','image_name','missing_final_image','missing_final_text','inner_unknown','duplicate'):
    h=copy.deepcopy(history)
    if change=='version':h['format']='invalid'
    elif change=='extra':h['extra']=True
    elif change=='last_role':h['messages'][-1]['role']='assistant'
    elif change=='assistant_image':h['messages'][1]['parts'].append({'type':'image','attachment':3,'name':'screenshot-3.jpg'})
    elif change=='image_number':h['messages'][-1]['parts'][1]['attachment']=1
    elif change=='image_name':h['messages'][-1]['parts'][1]['name']='other.jpg'
    elif change=='missing_final_image':h['messages'][-1]['parts'].pop()
    elif change=='missing_final_text':h['messages'][-1]['parts'].pop(0)
    elif change=='inner_unknown':h['messages'][-1]['parts'][0]['unknown']=True
    item=managed(h)
    if change=='duplicate':item['content'][0]['text']=PREFIX+'{"format":"freefall-conversation-v1","format":"freefall-conversation-v1","messages":[]}'
    bad.append(item)
for item in bad:
    try:decode_user(item,True)
    except (ValueError,TypeError):pass
    else:raise AssertionError('Malformed actual envelope accepted')
try:decode_user(actual,False)
except ValueError:pass
else:raise AssertionError('Managed envelope accepted on direct route')
print('PASS: actual-form raw direct and managed escaped AX table; strict nested role/media/format/duplicate rejection')

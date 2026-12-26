import json,re

PREFIX='Continue the conversation below. The roles and ordered parts are explicit. Each image attachment corresponds to its numbered image part. Reply as the assistant only.\n'
IMAGE=re.compile(r'^data:image/(?:png|jpeg);base64,')

def unique(pairs):
    value={}
    for key,item in pairs:
        if key in value:raise ValueError('Duplicate envelope field')
        value[key]=item
    return value

def decode_user(message,require_managed):
    if not isinstance(message,dict) or message.get('role')!='user':raise ValueError('Actual final provider role is not user')
    content=message.get('content')
    if not isinstance(content,list) or not 1<=len(content)<=64:raise ValueError('Actual image/text provider content must be a bounded list')
    texts=[];outer_images=0
    for part in content:
        if not isinstance(part,dict):raise ValueError('Invalid actual provider part')
        if part.get('type')=='text' and isinstance(part.get('text'),str):texts.append(part['text'])
        elif part.get('type')=='image_url' and isinstance(part.get('image_url'),dict) and isinstance(part['image_url'].get('url'),str) and IMAGE.match(part['image_url']['url']):outer_images+=1
        else:raise ValueError('Unexpected actual provider content part')
    if not texts or not outer_images:raise ValueError('Actual text or image missing')
    raw='\n'.join(texts)
    if len(raw.encode('utf-8'))>2*1024*1024:raise ValueError('Actual text envelope too large')
    if not raw.startswith(PREFIX):
        if require_managed:raise ValueError('Official managed conversation envelope missing')
        return {'managed':False,'text':raw,'images':outer_images,'inner_messages':1}
    if not require_managed:raise ValueError('Unexpected managed envelope on direct route')
    envelope=json.loads(raw[len(PREFIX):],object_pairs_hook=unique,parse_constant=lambda _:(_ for _ in ()).throw(ValueError('Invalid envelope numeric constant')))
    if not isinstance(envelope,dict) or set(envelope)!={'format','messages'} or envelope['format']!='freefall-conversation-v1' or not isinstance(envelope['messages'],list) or not 1<=len(envelope['messages'])<=64:raise ValueError('Invalid managed envelope schema/version')
    images=[];last_texts=[];last_images=0
    for message_index,item in enumerate(envelope['messages']):
        if not isinstance(item,dict) or set(item)!={'role','parts'} or item['role'] not in ('user','assistant') or not isinstance(item['parts'],list) or not 1<=len(item['parts'])<=20:raise ValueError('Invalid inner conversation role or parts')
        is_last=message_index==len(envelope['messages'])-1
        if is_last and item['role']!='user':raise ValueError('Managed final inner turn is not user')
        for part in item['parts']:
            if not isinstance(part,dict):raise ValueError('Invalid inner part')
            if part.get('type')=='text' and set(part)=={'type','text'} and isinstance(part['text'],str):
                if is_last:last_texts.append(part['text'])
            elif item['role']=='user' and part.get('type')=='image' and set(part)=={'type','attachment','name'} and type(part['attachment'])==int and part['attachment']>0 and isinstance(part['name'],str) and re.fullmatch(r'screenshot(?:-\d+)?\.(?:png|jpg)',part['name']):
                number=part['attachment'];expected='screenshot' if number==1 else 'screenshot-'+str(number)
                if part['name'].rsplit('.',1)[0]!=expected:raise ValueError('Inner image attachment name mismatch')
                images.append(number)
                if is_last:last_images+=1
            else:raise ValueError('Unexpected managed inner content type')
    if images!=list(range(1,outer_images+1)) or not last_texts or not last_images:raise ValueError('Managed image references or final user context do not match actual provider media')
    return {'managed':True,'text':'\n'.join(last_texts),'images':outer_images,'inner_messages':len(envelope['messages'])}

def fixture_rows(text):
    rows=re.findall(r'(?m)^\s*#(\d+)\s+(\w+)\s+"([^"\n]+)"[^\n]*?\s+@(-?\d+),(-?\d+)\s*$',text)
    return [{'id':int(i),'role':r,'name':n,'center':[int(x),int(y)]} for i,r,n,x,y in rows]

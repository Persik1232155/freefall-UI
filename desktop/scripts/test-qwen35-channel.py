import io,json,struct,unittest,zlib
from verify_qwen35_channel import ChannelAudit,request_channels,solid_blue_png,preflight

class ModelChannelTests(unittest.TestCase):
    def test_request_overrides(self):
        for body,expected in [({},'absent'),({'chat_template_kwargs':{}},'absent'),({'chat_template_kwargs':{'enable_thinking':False}},'false'),({'chat_template_kwargs':{'enable_thinking':True}},'true'),({'chat_template_kwargs':{'enable_thinking':None}},'invalid'),({'chat_template_kwargs':'false'},'invalid'),({'chat_template_kwargs':{'enable_thinking':0}},'invalid')]:
            self.assertEqual(request_channels(body)['request_enable_thinking'],expected)
        self.assertEqual(request_channels({'reasoning_format':'secret raw value'})['request_reasoning_format'],'other')
    def test_channels_split_and_safe(self):
        a=ChannelAudit()
        a.update({'choices':[{'delta':{'content':'<thi','reasoning_content':'hidden'},'finish_reason':None}]})
        a.update({'choices':[{'delta':{'content':'nk>BLUE</th'},'finish_reason':None}]})
        a.update({'choices':[{'delta':{'content':'ink>'},'finish_reason':'raw value'}]})
        m=a.metadata()
        self.assertEqual(m['content_chunks'],3)
        self.assertEqual(m['reasoning_chunks'],1)
        self.assertEqual(m['reasoning_bytes'],6)
        self.assertTrue(m['raw_think_sentinel'])
        self.assertEqual(m['finish_reasons'],['other'])
        self.assertNotIn('hidden',json.dumps(m))
    def test_blue_png(self):
        x=solid_blue_png();self.assertEqual(x[:8],b'\x89PNG\r\n\x1a\n')
        p=8;chunks={}
        while p<len(x):
            n,=struct.unpack('!I',x[p:p+4]);name=x[p+4:p+8];data=x[p+8:p+8+n]
            self.assertEqual(zlib.crc32(name+data)&0xffffffff,struct.unpack('!I',x[p+8+n:p+12+n])[0]);chunks[name]=data;p+=12+n
        self.assertEqual(zlib.decompress(chunks[b'IDAT']),(b'\0'+b'\0\0\xff'*96)*96)
    def test_preflight_actual_contract(self):
        class FakeResponse(io.BytesIO):
            status=200
        class FakeOpener:
            def __init__(self,delta,finish='stop',done=True):self.delta=delta;self.finish=finish;self.done=done
            def open(self,req,timeout):
                if timeout!=120:raise AssertionError()
                request=json.loads(req.data);assert request['max_tokens']==8 and 'chat_template_kwargs' not in request
                body=b'data: '+json.dumps({'choices':[{'delta':self.delta,'finish_reason':None}]}).encode()+b'\n\n'+b'data: '+json.dumps({'choices':[{'delta':{},'finish_reason':self.finish}]}).encode()+b'\n\n'
                return FakeResponse(body+(b'data: [DONE]\n\n' if self.done else b''))
        preflight(FakeOpener({'content':'BLUE'}),'http://127.0.0.1:8080','synthetic','test')
        for fixture in (FakeOpener({'content':'RED'}),FakeOpener({'content':'BLUE','reasoning_content':'hidden'}),FakeOpener({'content':'<think>BLUE</think>'}),FakeOpener({'content':'BLUE'},finish='length'),FakeOpener({'content':'BLUE'},done=False)):
            with self.assertRaises(RuntimeError):preflight(fixture,'http://127.0.0.1:8080','synthetic','test')
if __name__=='__main__':unittest.main()

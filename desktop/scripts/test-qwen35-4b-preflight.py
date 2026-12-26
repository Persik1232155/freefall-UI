import io,json,struct,unittest,zlib
from verify_qwen35_4b_preflight import fixture_color,fixture_full,context,task_context,request,EXPECTED_FIRST,EXPECTED_FULL,FIRST
class FixtureTests(unittest.TestCase):
    def decode(self,png):
        self.assertEqual(png[:8],b'\x89PNG\r\n\x1a\n')
        p=8;chunks={}
        while p<len(png):
            n,=struct.unpack('!I',png[p:p+4]);name=png[p+4:p+8];data=png[p+8:p+8+n]
            self.assertEqual(zlib.crc32(name+data)&0xffffffff,struct.unpack('!I',png[p+8+n:p+12+n])[0]);chunks[name]=data;p+=12+n
        w,h=struct.unpack('!II',chunks[b'IHDR'][:8]);return w,h,zlib.decompress(chunks[b'IDAT'])
    def test_ui_pngs(self):
        for png,expected in [(fixture_color(),(320,240)),(fixture_full(),(1024,768))]:
            w,h,rows=self.decode(png);self.assertEqual((w,h),expected);self.assertEqual(len(rows),(w*3+1)*h)
        w,h,rows=self.decode(fixture_color());off=100*(w*3+1)+1+100*3;self.assertEqual(rows[off:off+3],bytes((20,70,230)))
        self.assertNotIn('7316',context(110));self.assertIn('VERIFICATION CODE',context(110))
    def test_context_token_bound(self):
        class TokenResponse(io.BytesIO):
            def __enter__(self):return self
            def __exit__(self,*args):self.close()
        class TokenOpener:
            def open(self,req,timeout):
                data=json.loads(req.data);n=data['content'].count('neutral synthetic control')
                return TokenResponse(json.dumps({'tokens':list(range(23*n+80))}).encode())
        prompt,count,rows=task_context(TokenOpener(),'http://127.0.0.1:8080','synthetic')
        self.assertTrue(2500<=count<=3000);self.assertNotIn('7316',prompt)
    def test_strict_safe_oracle(self):
        class Response(io.BytesIO):status=200
        class Opener:
            def __init__(self,delta,finish='stop',done=True):self.delta=delta;self.finish=finish;self.done=done
            def open(self,req,timeout):
                d=json.loads(req.data);self.d=d
                body=b'data: '+json.dumps({'choices':[{'delta':self.delta,'finish_reason':None}]}).encode()+b'\n\n'+b'data: '+json.dumps({'choices':[{'delta':{},'finish_reason':self.finish}]}).encode()+b'\n\n'
                return Response(body+(b'data: [DONE]\n\n' if self.done else b''))
        p=Opener({'content':EXPECTED_FULL})
        r=request(p,'http://127.0.0.1:8080','synthetic',fixture_full(),context(100),EXPECTED_FULL,'full_ui',75,2700)
        self.assertTrue(r['pass']);self.assertEqual(r['tool_delta_count'],0);self.assertNotIn('7316',json.dumps(p.d['messages'][1]['content'][0]))
        for fixture in (Opener({'content':'RED'}),Opener({'content':'BLUE','reasoning_content':'hidden'}),Opener({'content':'<think>BLUE</think>'}),Opener({'content':'BLUE','tool_calls':[{'index':0}]}),Opener({'content':'BLUE'},finish='length'),Opener({'content':'BLUE'},done=False),Opener({'content':'BLUE'+' '*100+'X'})):
            with self.assertRaises(RuntimeError):request(fixture,'http://127.0.0.1:8080','synthetic',fixture_color(),FIRST,EXPECTED_FIRST,'simple_ui',60)
if __name__=='__main__':unittest.main()

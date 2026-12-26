import threading,time,unittest
from verify_restart_sequence import SequenceGate
class SequenceTests(unittest.TestCase):
    def ready(self,g):g.begin_click();g.finish_click();g.arm_focus()
    def test_strict_order(self):
        g=SequenceGate();self.assertFalse(g.admit(time.monotonic_ns(),'SEQUENCE FIRST FIXTURE'));self.assertEqual(g.proof()['refused'][0]['reason'],'pre-consent-or-after-stop')
        g=SequenceGate();t=time.monotonic_ns();self.ready(g);self.assertFalse(g.admit(t,'SEQUENCE FIRST FIXTURE'))
    def test_fresh_restart(self):
        g=SequenceGate();self.ready(g);self.assertTrue(g.admit(time.monotonic_ns(),'SEQUENCE FIRST FIXTURE'));g.close();g.next()
        self.ready(g);self.assertFalse(g.admit(time.monotonic_ns(),'SEQUENCE FIRST FIXTURE'))
        self.assertTrue(g.admit(time.monotonic_ns(),'SEQUENCE SECOND FIXTURE'));g.close();self.assertFalse(g.admit(time.monotonic_ns(),'SEQUENCE SECOND FIXTURE'))
        self.assertEqual(len(g.proof()['accepted']),2);self.assertEqual(len(g.proof()['refused']),2)
    def test_consent_click_race(self):
        g=SequenceGate();g.begin_click();out=[];t=threading.Thread(target=lambda:out.append(g.admit(time.monotonic_ns(),'SEQUENCE FIRST FIXTURE')));t.start();time.sleep(.03);self.assertEqual(out,[]);g.finish_click();time.sleep(.03);self.assertEqual(out,[]);g.arm_focus();t.join(1);self.assertEqual(out,[True])
    def test_gate_requires_clean_first(self):
        g=SequenceGate();self.ready(g);g.close()
        with self.assertRaises(RuntimeError):g.next()
if __name__=='__main__':unittest.main()

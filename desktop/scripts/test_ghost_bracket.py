import unittest
from unittest.mock import patch
import verify_ghost_overlay as ghost

RECT=(518,300,48,48)
PAINT=bytes((133,173,205))*646+bytes(3*(48*48-646))
FRESH=bytes((181,213,234))*646+bytes(3*(48*48-646))

class PaintBracket(unittest.TestCase):
    def setUp(self):
        self.now=0
    def tick(self,dt):
        self.now+=dt
    def run_sample(self,states,frames,geometry=RECT):
        states=iter(states)
        with patch.object(ghost.time,'monotonic',side_effect=lambda:self.now),patch.object(ghost.time,'sleep',side_effect=self.tick),patch.object(ghost,'painted_windows',side_effect=lambda:next(states,[])),patch.object(ghost,'geometry',return_value=geometry),patch.object(ghost,'root_rgb',side_effect=frames) as capture:
            return ghost.wait_native_paint('42',RECT),capture.call_count
    def test_discards_unbracketed_then_recaptures(self):
        (raw,_),count=self.run_sample([['42'],[],[],['42'],['42']],[PAINT,FRESH])
        self.assertEqual(raw,FRESH)
        self.assertEqual(count,2)
    def test_never_accepts_disappeared_positive(self):
        with self.assertRaisesRegex(AssertionError,'not actually painted'):
            self.run_sample([['42'],[]],[PAINT])
        self.assertGreaterEqual(self.now,.75)
    def test_rejects_replaced_visible_window(self):
        with self.assertRaisesRegex(AssertionError,'not actually painted'):
            self.run_sample([['42'],['43']],[PAINT])
        self.assertEqual(self.now,0)
    def test_rejects_wrong_geometry(self):
        with self.assertRaisesRegex(AssertionError,'not actually painted'):
            self.run_sample([['42']],[PAINT],(1,2,48,48))
        self.assertEqual(self.now,0)
    def test_rejects_capture_that_crosses_deadline(self):
        def slow(_):
            self.tick(.76)
            return PAINT
        with self.assertRaisesRegex(AssertionError,'not actually painted'):
            self.run_sample([['42'],['42'] ],slow)
    def test_threshold_19_not_20(self):
        under=bytes((133,173,205))*19+bytes(3*(48*48-19))
        threshold=bytes((133,173,205))*20+bytes(3*(48*48-20))
        (raw,_),count=self.run_sample([['42'],['42'],['42']],[under,threshold])
        self.assertEqual(raw,threshold)
        self.assertEqual(count,2)

if __name__=='__main__':unittest.main()


import unittest
from unittest.mock import patch
import verify_ghost_overlay as ghost

BOX=(224,293,602,34)
RECT=(518,302,48,48)
NEAR=(518,300,48,48)
PAINT=bytes((133,173,205))*646+bytes(3*(48*48-646))
UNDER=bytes((133,173,205))*19+bytes(3*(48*48-19))
FRESH=bytes((181,213,234))*646+bytes(3*(48*48-646))

class Settlement(unittest.TestCase):
    def setUp(self):
        self.now=0
        self.captures=[]
        self.checks=[]
    def tick(self,dt):self.now+=dt
    def verify(self,wid):self.checks.append((self.now,wid))
    def run_sample(self,positions,visible=lambda t:['42'],frames=lambda t:PAINT,settled=True):
        def capture(rect):
            self.captures.append((self.now,rect))
            return frames(self.now)
        with patch.object(ghost.time,'monotonic',side_effect=lambda:self.now),patch.object(ghost.time,'sleep',side_effect=self.tick),patch.object(ghost,'painted_windows',side_effect=lambda:visible(self.now)),patch.object(ghost,'geometry',side_effect=lambda _:positions(self.now)),patch.object(ghost,'root_rgb',side_effect=capture):
            if settled:return ghost.wait_settled_native_paint('42',BOX,self.verify)
            return ghost.wait_native_paint('42',RECT)
    def test_actual_grounded_offsets_without_fixed_rounding(self):
        for rect in (RECT,(518,303,48,48),(517,301,48,48)):
            with self.subTest(rect=rect):
                self.setUp()
                actual,raw,_=self.run_sample(lambda _:rect)
                self.assertEqual((actual,raw),(rect,PAINT))
                self.assertGreaterEqual(self.captures[0][0],.18)
    def test_waits_motion_horizon_even_if_first_geometry_is_stable(self):
        rect,raw,_=self.run_sample(lambda _:RECT)
        self.assertEqual((rect,raw),(RECT,PAINT))
        self.assertGreaterEqual(self.captures[0][0],.18)
    def test_near_target_animation_then_exact(self):
        def positions(t):return NEAR if t<.06 else RECT
        rect,raw,_=self.run_sample(positions)
        self.assertEqual(rect,RECT)
        self.assertEqual(raw,PAINT)
        self.assertEqual(len(self.captures),1)
        self.assertGreaterEqual(self.captures[0][0],.18)
        self.assertEqual(self.captures[0][1],RECT)
        self.assertGreaterEqual(len(self.checks),8)
    def test_hidden_gap_restarts_settlement(self):
        rect,raw,_=self.run_sample(lambda _:RECT,visible=lambda t:[] if .06<=t<.12 else ['42'])
        self.assertEqual((rect,raw),(RECT,PAINT))
        self.assertGreaterEqual(self.captures[0][0],.22)
    def test_moving_again_restarts_settlement(self):
        rect,raw,_=self.run_sample(lambda t:NEAR if .06<=t<.12 else RECT)
        self.assertEqual((rect,raw),(RECT,PAINT))
        self.assertGreaterEqual(self.captures[0][0],.22)
    def test_persistent_movement_never_counts_as_settled(self):
        with self.assertRaisesRegex(AssertionError,'Second cursor'):
            self.run_sample(lambda t:NEAR if round(t/.02)%2 else RECT)
        self.assertEqual(self.captures,[])
        self.assertGreaterEqual(self.now,.75)
    def test_rejects_wrong_visible_window(self):
        with self.assertRaisesRegex(AssertionError,'Second cursor'):
            self.run_sample(lambda _:RECT,visible=lambda _:['43'])
        self.assertEqual(self.captures,[])
    def test_rejects_outside_original_hotspot_tolerance(self):
        with self.assertRaisesRegex(AssertionError,'Second cursor'):
            self.run_sample(lambda _:(518,280,48,48))
        self.assertEqual(self.captures,[])
    def test_settlement_does_not_extend_original_deadline(self):
        with self.assertRaisesRegex(AssertionError,'Second cursor'):
            self.run_sample(lambda t:(NEAR if round(t/.02)%2 else RECT) if t<.70 else RECT)
        self.assertEqual(self.captures,[])
        self.assertLess(self.now,.78)
    def test_positive_capture_losing_post_bracket_rejected(self):
        def moved(t):
            return NEAR if len(self.captures)>0 else RECT
        with self.assertRaisesRegex(AssertionError,'Second cursor'):
            self.run_sample(moved)
        self.assertEqual(len(self.captures),1)
    def test_hidden_post_capture_requires_new_settlement(self):
        with self.assertRaisesRegex(AssertionError,'Second cursor'):
            self.run_sample(lambda _:RECT,visible=lambda _:[] if self.captures else ['42'])
        self.assertEqual(len(self.captures),1)
    def test_unpainted_final_retries_strict_fresh_capture(self):
        rect,raw,_=self.run_sample(lambda _:RECT,frames=lambda _:UNDER if len(self.captures)==1 else FRESH)
        self.assertEqual((rect,raw),(RECT,FRESH))
        self.assertEqual(len(self.captures),2)
    def test_capture_past_deadline_rejected(self):
        def slow(_):
            self.tick(.76)
            return PAINT
        with self.assertRaisesRegex(AssertionError,'Second cursor'):
            self.run_sample(lambda _:RECT,frames=slow)

if __name__=='__main__':unittest.main()



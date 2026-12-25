import ast,pathlib,threading,unittest
from unittest.mock import patch
import verify_ghost_overlay as ghost

RECT=(518,302,48,48)
BASE=(760,499)
FOCUS='12582915'

class TerminalProof(unittest.TestCase):
    def setUp(self):
        self.now=0
        self.quiet=threading.Event()
        self.cancelled=threading.Event()
        self.pointer_checks=[]
        self.focus_checks=[]
        self.input_checks=[]
        self.shape_checks=[]
    def execute(self,visible=lambda t:['42'] if t<.2 else [],pointer=lambda t:BASE,focus=lambda t:FOCUS,shape=lambda t,k:(0,[]),geometry=lambda t:RECT,input_ok=lambda t:True,quiet_at=3.0):
        def tick(dt):
            self.now+=dt
            if self.now>=quiet_at:self.quiet.set()
        def ptr():
            self.pointer_checks.append(self.now)
            return pointer(self.now)
        def foc(*_):
            self.focus_checks.append(self.now)
            return focus(self.now)
        def inp(_):
            self.input_checks.append(self.now)
            return input_ok(self.now)
        def shp(_,kind):
            self.shape_checks.append((self.now,kind))
            return shape(self.now,kind)
        with patch.object(ghost.time,'monotonic',side_effect=lambda:self.now),patch.object(ghost.time,'sleep',side_effect=tick),patch.object(ghost,'pointer',side_effect=ptr),patch.object(ghost,'proc',side_effect=foc),patch.object(ghost,'windows',side_effect=lambda:visible(self.now)),patch.object(ghost,'geometry',side_effect=lambda _:geometry(self.now)),patch.object(ghost,'input_shape_empty',side_effect=inp),patch.object(ghost,'shape_rectangles',side_effect=shp):
            ghost.wait_owned_clear('42',RECT,BASE,FOCUS,self.quiet,self.cancelled)
    def test_unmap_and_continuous_checks_through_owned_quiet(self):
        self.execute()
        self.assertGreaterEqual(self.pointer_checks[-1],3)
        self.assertGreaterEqual(self.focus_checks[-1],3)
        self.assertGreater(len(self.input_checks),1)
        self.assertTrue(any(t>=3 and kind==0 for t,kind in self.shape_checks))
        self.assertTrue(any(t>=3 and kind==2 for t,kind in self.shape_checks))
    def test_quiet_does_not_skip_clear(self):
        self.execute(quiet_at=.05)
        self.assertGreaterEqual(self.now,.2)
    def test_pointer_changed_before_clear(self):
        with self.assertRaisesRegex(AssertionError,'Physical pointer changed'):
            self.execute(pointer=lambda t:(1,1) if t>=.05 else BASE)
    def test_pointer_changed_after_clear_before_quiet(self):
        with self.assertRaisesRegex(AssertionError,'Physical pointer changed'):
            self.execute(pointer=lambda t:(1,1) if t>=.5 else BASE)
    def test_focus_changed_after_clear_before_quiet(self):
        with self.assertRaisesRegex(AssertionError,'Native focus changed'):
            self.execute(focus=lambda t:'other' if t>=.5 else FOCUS)
    def test_visible_input_error(self):
        with self.assertRaisesRegex(AssertionError,'input region is not empty'):
            self.execute(input_ok=lambda _:False)
    def test_hidden_shape_error(self):
        with self.assertRaisesRegex(AssertionError,'bounding/input shape not empty'):
            self.execute(shape=lambda t,k:(1,[(0,0,1,1)]) if k==0 else (0,[]))
    def test_reappeared_ghost_rejected(self):
        with self.assertRaisesRegex(AssertionError,'reappeared'):
            self.execute(visible=lambda t:['42'] if t<.2 or t>=.5 else [])
    def test_replaced_window_rejected(self):
        with self.assertRaisesRegex(AssertionError,'replaced'):
            self.execute(visible=lambda t:['43'] if t>=.1 else ['42'])
    def test_geometry_mutation_rejected(self):
        with self.assertRaisesRegex(AssertionError,'Settled ghost moved'):
            self.execute(geometry=lambda t:(518,301,48,48) if t>=.1 else RECT)
    def test_clear_deadline_never_extended(self):
        with self.assertRaisesRegex(AssertionError,'original pose lifetime bound'):
            self.execute(visible=lambda _:['42'])
        self.assertLess(self.now,1.34)

class BeforeUI(unittest.TestCase):
    def test_actual_terminal_callback_after_tracker_quiet_before_xdo(self):
        tree=ast.parse(pathlib.Path(__file__).with_name('verify-managed-gui.py').read_text())
        fn=next(x for x in tree.body if isinstance(x,ast.FunctionDef) and x.name=='terminal_after_owned')
        code=compile(ast.Module(body=[fn],type_ignores=[]),'<actual-terminal-function>','exec')
        order=[]
        class ReachedUI(Exception):pass
        class Tracker:
            def poll(self):
                order.append('poll')
                return {'quiet_after_both':order.count('poll')>=2}
        def xdo(*args):
            order.append('UI');raise ReachedUI
        import time
        ns={'time':time,'xdo':xdo,'wid':'test'}
        exec(code,ns)
        with patch.object(time,'sleep',return_value=None):
            with self.assertRaises(ReachedUI):
                ns['terminal_after_owned'](Tracker(),before_ui=lambda:order.append('pre-UI proof'))
        self.assertEqual(order,['poll','poll','pre-UI proof','UI'])
        order.clear()
        def reject():order.append('rejected proof');raise ValueError
        with patch.object(time,'sleep',return_value=None):
            with self.assertRaises(ValueError):
                ns['terminal_after_owned'](Tracker(),before_ui=reject)
        self.assertEqual(order,['poll','poll','rejected proof'])
        callback_calls=[x for x in ast.walk(tree) if isinstance(x,ast.Call) and isinstance(x.func,ast.Name) and x.func.id=='terminal_after_owned' and any(k.arg=='before_ui' for k in x.keywords)]
        self.assertEqual(len(callback_calls),1)
        late_calls=[x for x in ast.walk(tree) if isinstance(x,ast.Call) and isinstance(x.func,ast.Attribute) and x.func.attr=='finish' and isinstance(x.func.value,ast.Name) and x.func.value.id=='ghost']
        self.assertEqual(late_calls,[])

if __name__=='__main__':unittest.main()


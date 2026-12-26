import contextlib,io,json,os,pathlib,tempfile,threading,time
from verify_qa_batch import complete_image
from unittest.mock import patch
from verify_qa_consent import ordinary_cases,requires_ordinary_approval,assert_fresh_consent,reset_after_terminal,publish_approval,await_approval,clear_approval,CASE,APPROVAL,CONSENT

class Tracker:
    def __init__(self,live=True):
        self.live=live;self.seen={'brain':{(123,1)},'client':{(124,2)}}
    def poll(self):
        return {'observed_both':True,'live_brain':self.live,'live_client':self.live,'quiet_after_both':not self.live}
def denied(fn):
    try:fn()
    except (RuntimeError,OSError,ValueError):return
    raise AssertionError('Unsafe fixture consent/forward operation was permitted')
def owner_file(path,data):
    path.write_text(data);path.chmod(0o600)
proof={'owned_brain_client_exited':True,'idle_source':'fresh_diagnostic_clipboard'}
old_umask=os.umask(0o077)
try:
    with contextlib.redirect_stdout(io.StringIO()),tempfile.TemporaryDirectory(prefix='freefall-managed-') as name:
        root=pathlib.Path(name).resolve();home=root/'home';home.mkdir(mode=0o700)
        with patch.dict(os.environ,{'FREEFALL_VERIFY_ROOT':str(root),'HOME':str(home)}):
            assert ordinary_cases('LLM-006,LLM-210')==('LLM-006','LLM-210')
            assert requires_ordinary_approval('LLM-006,LLM-401') and not requires_ordinary_approval('LLM-401,LLM-487L')
            assert ordinary_cases('LLM-401,LLM-487L')==() and ordinary_cases('LLM-006,LLM-006')==() and ordinary_cases('')==()
            assert_fresh_consent(root)
            cdir=home/'.freefall';cdir.mkdir(mode=0o700);saved=cdir/CONSENT
            owner_file(saved,'{"accepted":["synthetic fixture only"]}')
            other=cdir/'unrelated';owner_file(other,'do not touch')
            denied(lambda:assert_fresh_consent(root))
            denied(lambda:reset_after_terminal(root,Tracker(True),'finished',proof,True))
            denied(lambda:reset_after_terminal(root,Tracker(False),'inactive_unknown',proof,True))
            denied(lambda:reset_after_terminal(root,Tracker(False),'finished',{'owned_brain_client_exited':True,'idle_source':'unavailable'},True))
            denied(lambda:reset_after_terminal(root,Tracker(False),'finished',proof,False))
            assert saved.exists()
            reset_after_terminal(root,Tracker(False),'finished',proof,True)
            assert not saved.exists() and other.read_text()=='do not touch';assert_fresh_consent(root)
            saved.symlink_to(other)
            denied(lambda:reset_after_terminal(root,Tracker(False),'error',proof,True));assert saved.is_symlink() and other.read_text()=='do not touch';saved.unlink()
            os.link(other,saved);denied(lambda:reset_after_terminal(root,Tracker(False),'error',proof,True));assert saved.exists();saved.unlink()
            owner_file(saved,'fixture');saved.chmod(0o644);denied(lambda:reset_after_terminal(root,Tracker(False),'error',proof,True));saved.chmod(0o600)
            reset_after_terminal(root,Tracker(False),'error',proof,True)
            denied(lambda:assert_fresh_consent(home))
            case='LLM-006';owner_file(root/CASE,case)
            denied(lambda:await_approval(root,case,0))
            denied(lambda:await_approval(root,'LLM-210',0))
            denied(lambda:publish_approval(root,case,Tracker(False)))
            publish_approval(root,case,Tracker(True));await_approval(root,case,0)
            denied(lambda:publish_approval(root,case,Tracker(True)));denied(lambda:assert_fresh_consent(root))
            marker=root/APPROVAL;correct=marker.read_text()
            obj=json.loads(correct);obj['case']='LLM-210';owner_file(marker,json.dumps(obj))
            denied(lambda:await_approval(root,case,0))
            owner_file(marker,correct);old=root/'old-case';(root/CASE).rename(old);owner_file(root/CASE,case)
            denied(lambda:await_approval(root,case,0));clear_approval(root);assert not marker.exists()
            marker.symlink_to(other);denied(lambda:await_approval(root,case,0));denied(lambda:clear_approval(root));assert marker.is_symlink();marker.unlink()
            errors=[]
            def later():
                time.sleep(.06)
                try:publish_approval(root,case,Tracker(True))
                except BaseException as e:errors.append(e)
            t=threading.Thread(target=later);t.start();await_approval(root,case,.5);t.join();assert not errors
            clear_approval(root);denied(lambda:await_approval(root,case,0));assert_fresh_consent(root)
finally:os.umask(old_umask)
print('PASS: synthetic consent file reset only after verified terminal/idle, exact root and private ownership, symlink/hardlink refusal, ordinary per-case provider gate rejects missing/stale/wrong case and waits for real marker race')

complete={'status':200,'image':True,'tools':0,'done':True,'downstream_done':True,'downstream_cancelled':False}
assert complete_image(complete)
for change in ({'done':False},{'downstream_done':False},{'downstream_cancelled':True},{'image':False},{'tools':1},{'status':403}):assert not complete_image({**complete,**change})
print('PASS: incomplete or cancelled SSE cannot become an accepted actual model image receipt')

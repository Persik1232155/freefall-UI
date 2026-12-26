import os, pathlib, re, signal, subprocess, sys, time
ROOT = pathlib.Path(sys.argv[1])
BIN = pathlib.Path(sys.argv[2])
ROOT.mkdir(parents=True, exist_ok=True)

def cmd(*args, timeout=4):
    return subprocess.check_output(args, text=True, timeout=timeout, stderr=subprocess.STDOUT).strip()

def wait(fn, seconds, label):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            value = fn()
            if value: return value
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired, ValueError):
            pass
        time.sleep(0.04)
    raise AssertionError(label)

def key(code):
    cmd('xdotool', 'key', '--clearmodifiers', code)

def xid_for(title):
    hits = cmd('xdotool', 'search', '--onlyvisible', '--name', '^' + title + '$').splitlines()
    assert len(hits) == 1, (title, hits)
    return int(hits[0])

def hidden(title):
    try:
        return not cmd('xdotool', 'search', '--onlyvisible', '--name', '^' + title + '$')
    except subprocess.CalledProcessError:
        return True

def log():
    return (ROOT / 'tao.log').read_text(errors='replace').splitlines()

def last_re(pattern):
    found = [re.fullmatch(pattern, line) for line in log()]
    return next((m for m in reversed(found) if m), None)

def generation(pattern):
    return int(wait(lambda: last_re(pattern), 2, pattern).group(1))

def chain(xid):
    chain = []
    for _ in range(16):
        if not xid or xid in chain: break
        chain.append(xid)
        raw = cmd('xwininfo', '-id', hex(xid), '-tree')
        m = re.search(r'Parent window id:\s*(0x[0-9a-fA-F]+)', raw)
        if not m: break
        xid = int(m.group(1), 16)
    return chain

def snapshot():
    focus = int(cmd('xdotool', 'getwindowfocus', '-f'))
    active = int(re.findall(r'0x[0-9a-fA-F]+', cmd('xprop', '-root', '_NET_ACTIVE_WINDOW'))[-1], 16)
    return {'focus': focus, 'active': active, 'focusChain': chain(focus), 'activeChain': chain(active)}

def focused(xid):
    a = snapshot()
    return xid in a['focusChain'] and xid in a['activeChain']

def assert_pid(xid, process):
    raw = cmd('xprop', '-id', hex(xid), '_NET_WM_PID')
    assert int(raw.rsplit('=', 1)[1]) == process.pid, raw

def assert_frame(xid):
    parents = chain(xid)
    assert len(parents) >= 3, parents

EXTERNAL = 'Freefall focus external fixture'
STRIP = 'Freefall focus preflight'
procs = []
def launch(args, name, control=False):
    with (ROOT / name).open('wb') as out:
        p = subprocess.Popen(args, stdin=subprocess.PIPE if control else subprocess.DEVNULL,
                             stdout=out, stderr=subprocess.STDOUT, start_new_session=True)
    procs.append(p)
    return p

def stimulus(command):
    assert command in {'HIDE', 'PASSIVE', 'CANCEL_PASSIVE', 'REPLACE'}
    assert app.poll() is None and app.stdin is not None
    app.stdin.write((command + '\n').encode('ascii'))
    app.stdin.flush()

def external_focus():
    cmd('xdotool', 'mousemove', '--window', str(external), '100', '45', 'click', '1')
    wait(lambda: focused(external), 2, 'external fixture did not receive normal click focus')
    print('EXTERNAL_FOCUS', snapshot(), flush=True)

def exact_type(xid, text):
    assert focused(xid), snapshot()
    cmd('xdotool', 'type', '--clearmodifiers', '--delay', '15', text)
    wait(lambda: ('ENTRY ' + text) in log(), 2, 'GTK entry did not receive exact text')
    key('ctrl+a')
    key('ctrl+c')
    wait(lambda: cmd('xclip', '-o', '-selection', 'clipboard', timeout=2) == text, 2, 'clipboard not exact')
    print('TYPED_EXACT', text, snapshot(), flush=True)

def focus_or_fail(xid, g, text):
    try:
        wait(lambda: focused(xid), 2, 'WM denied delayed focus')
    except AssertionError:
        print('WM_DENIED', g, snapshot(), log(), flush=True)
        raise
    assert_frame(xid)
    receipts = [v for v in log() if v in (f'REQUEST {g}', f'ALREADY {g}')]
    assert len(receipts) <= 1, receipts
    exact_type(xid, text)
    return receipts

def hide_strip():
    old_count = log().count('HIDE')
    stimulus('HIDE')
    wait(lambda: log().count('HIDE') == old_count + 1, 2, 'fixture HIDE not received')
    wait(lambda: hidden(STRIP), 2, 'strip failed to hide')

def no_passive_focus(label, prior_receipts):
    for _ in range(16):
        assert focused(external), (label + ' unexpected WM activation', snapshot(), log())
        assert [v for v in log() if v.startswith(('REQUEST ', 'ALREADY '))] == prior_receipts, log()
        time.sleep(0.05)
    print(label + '_EXTERNAL_FOCUS_PRESERVED', snapshot(), flush=True)

def discarded(g):
    return any(v in (f'DISCARD {g}', f'EXPIRE {g}') for v in log())

try:
    wm = wait(lambda: re.search(r'0x[0-9a-fA-F]+', cmd('xprop', '-root', '_NET_SUPPORTING_WM_CHECK')), 10, 'WM missing')
    assert 'Openbox' in cmd('xprop', '-id', wm.group(0), '_NET_WM_NAME')
    ext_code = """import gi
gi.require_version('Gtk','3.0')
from gi.repository import Gtk
w=Gtk.Window(title='Freefall focus external fixture')
w.set_default_size(360,120)
w.move(30,300)
w.add(Gtk.Entry())
w.show_all()
Gtk.main()
"""
    ep = launch(['/usr/bin/python3', '-c', ext_code], 'external.log')
    external = wait(lambda: xid_for(EXTERNAL), 10, 'external missing')
    assert_pid(external, ep)
    assert_frame(external)
    app = launch([str(BIN)], 'tao.log', control=True)
    wait(lambda: 'READY' in log(), 10, 'Tao fixture did not register hotkeys')
    assert hidden(STRIP), 'fixture must initially be hidden'
    # Cold open and exact focus/typing. No manual overlay focus fallback.
    external_focus()
    key('ctrl+shift+space')
    g1 = generation(r'OPEN (\d+)')
    strip = wait(lambda: xid_for(STRIP), 2, 'strip not visible')
    assert_pid(strip, app)
    receipts = focus_or_fail(strip, g1, 'FREEFALL_NATIVE_FOCUS_ONE')
    key('ctrl+shift+space')
    wait(lambda: hidden(STRIP), 2, 'hotkey close did not hide')
    assert ('CLOSE ' + str(g1)) in log()
    # Same XID warm remap.
    external_focus()
    key('ctrl+shift+space')
    g2 = wait(lambda: int(m.group(1)) if (m := last_re(r'OPEN (\d+)')) and int(m.group(1)) > g1 else None, 2, 'new generation missing')
    assert wait(lambda: xid_for(STRIP), 2, 'strip remap failed') == strip
    receipts += focus_or_fail(strip, g2, 'FREEFALL_NATIVE_FOCUS_TWO')
    assert any(v in (f'REQUEST {g1}', f'REQUEST {g2}') for v in receipts), 'actual user hotkey delayed request mechanism unexercised'
    key('ctrl+shift+space')
    wait(lambda: hidden(STRIP), 2, 'hotkey reclose failed')
    # Passive show: this may expose a pre-existing window-manager focus-on-map issue.
    external_focus()
    prior_receipts = [v for v in log() if v.startswith(('REQUEST ', 'ALREADY '))]
    stimulus('PASSIVE')
    wait(lambda: 'PASSIVE' in log(), 2, 'fixture PASSIVE not received')
    assert wait(lambda: xid_for(STRIP), 2, 'passive remap failed') == strip
    no_passive_focus('PASSIVE', prior_receipts)
    hide_strip()
    # Cancel explicit generation before first draw, followed by passive show.
    external_focus()
    stimulus('CANCEL_PASSIVE')
    old = generation(r'CANCEL_PASSIVE (\d+)')
    assert old != g2
    assert wait(lambda: xid_for(STRIP), 2, 'cancel passive remap failed') == strip
    no_passive_focus('CANCEL_PASSIVE', prior_receipts)
    assert f'REQUEST {old}' not in log() and f'ALREADY {old}' not in log()
    wait(lambda: discarded(old), 2, 'cancelled focus handler not discarded or expired')
    hide_strip()
    # Replace an armed old generation with a new explicitly opened generation.
    external_focus()
    stimulus('REPLACE')
    m = wait(lambda: last_re(r'REPLACED (\d+) (\d+)'), 2, 'replace command not received')
    stale, fresh = map(int, m.groups())
    assert stale != fresh and stale != old
    assert wait(lambda: xid_for(STRIP), 2, 'replacement remap failed') == strip
    receipts += focus_or_fail(strip, fresh, 'FREEFALL_NATIVE_FOCUS_THREE')
    wait(lambda: discarded(stale), 2, 'replaced focus handler not discarded or expired')
    assert f'REQUEST {stale}' not in log() and f'ALREADY {stale}' not in log()
    key('ctrl+shift+space')
    wait(lambda: hidden(STRIP), 2, 'final close failed')
    by_generation = {}
    for line in log():
        m = re.fullmatch(r'REQUEST (\d+)', line)
        if m: by_generation[m.group(1)] = by_generation.get(m.group(1), 0) + 1
    assert all(v == 1 for v in by_generation.values()), by_generation
    assert set(map(int, by_generation)) <= {g1, g2, fresh}, by_generation
    if not by_generation:
        raise AssertionError('WM focused automatically; delayed request mechanism unexercised')
    print('TAO_FOCUS_PREFLIGHT_PASS', {'requests': by_generation, 'receipts': receipts, 'sameXid': strip, 'typed': 3, 'passiveAndStaleUnfocused': True}, flush=True)
finally:
    print('TAO_LOG', log() if (ROOT / 'tao.log').exists() else [], flush=True)
    for p in reversed(procs):
        if p.poll() is None:
            p.terminate()
            try: p.wait(timeout=3)
            except subprocess.TimeoutExpired: p.kill(); p.wait()

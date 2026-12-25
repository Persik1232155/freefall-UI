import csv
import http.server
import io
import json
import os
import pathlib
import re
import shutil
import socket
import subprocess
import threading
import time

ROOT = pathlib.Path(os.environ.get('FREEFALL_SMOKE_ROOT','/work')).resolve()
PROOF = ROOT / 'proof'
HOME = ROOT / 'home'
EXACT = 'google-vertex/claude-fable-5-1@default'
ALPHA = 'fixture-alpha/vision-alpha'
MODEL_CALLS = []
WINDOW_BOUNDS = None
SEARCH_POSITION = None


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def cmd(*args, timeout=30, **kwargs):
    return subprocess.run(args, check=True, timeout=timeout, **kwargs)


def model(name, wire, vision=True, enabled=True):
    return {'modelID': wire, 'name': name, 'type': 'chat', 'disabled': not enabled, 'capabilities': {'tools': True, 'input': ['text', 'image'] if vision else ['text'], 'output': ['text'], 'temperature': False}, 'limit': {'context': 16384, 'output': 2048}}


class Gateway(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        if self.path == '/v1/models':
            body = json.dumps({'data': [{'id': 'fixture-alpha-wire'}, {'id': 'fixture-vision-wire'}]}).encode()
            self.send_response(200)
            self.send_header('Content-Type', 'application/json')
            self.end_headers()
            self.wfile.write(body)
        else:
            self.send_error(404)

    def do_POST(self):
        MODEL_CALLS.append(self.server.server_address[1])
        self.send_error(403, 'No model calls are permitted through GUI smoke')


def gateway(port):
    server = http.server.ThreadingHTTPServer(('127.0.0.1', port), Gateway)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server


def normalize(text):
    return re.sub(r'[^a-z0-9]+', '', text.lower())


def list_region():
    if WINDOW_BOUNDS is None:
        return None
    x,y,w,h=WINDOW_BOUNDS
    return (x+int(w*.28),y+int(h*.64),int(w*.68),int(h*.35))


def capture(name=None, region=None):
    dst = PROOF / (name or 'current.png')
    cmd('import', '-window', 'root', str(dst), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    enhanced = ROOT / 'ocr-enhanced.png'
    converter = shutil.which('magick') or shutil.which('convert')
    require(converter, 'ImageMagick upscale tool is missing')
    if region is None:
        x0,y0,scale,psm=0,0,2,'11'
        extra=[]
    else:
        x0,y0,w,h=region
        scale,psm=3,'6'
        extra=['-crop',f'{w}x{h}+{x0}+{y0}','+repage']
    cmd(converter, str(dst), *extra, '-resize', f'{scale*100}%', '-colorspace', 'Gray', '-contrast-stretch', '1%x1%', str(enhanced), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    tsv = cmd('tesseract', str(enhanced), 'stdout', '-l', 'eng', '--psm', psm, 'tsv', timeout=20, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True).stdout
    lines = {}
    for row in csv.DictReader(io.StringIO(tsv), delimiter='\t'):
        if row.get('level') != '5' or not row.get('text', '').strip():
            continue
        key = tuple(row[k] for k in ('block_num', 'par_num', 'line_num'))
        for attr,offset in [('left',x0),('top',y0),('width',0),('height',0)]:
            row[attr]=str(int(row[attr])//scale+offset)
        lines.setdefault(key, []).append(row)
    return dst, list(lines.values())


def matches(lines, phrase):
    needle = normalize(phrase)
    hits = []
    for line in lines:
        for start in range(len(line)):
            text = ''
            for end in range(start, min(len(line), start+12)):
                text += normalize(line[end]['text'])
                if text == needle or (needle == 'verifiedinstalledopencodeservicemodel' and text == 'verifiedinstalledopencodeservicetmodel'):
                    words = line[start:end+1]
                    x1 = min(int(w['left']) for w in words)
                    x2 = max(int(w['left'])+int(w['width']) for w in words)
                    y1 = min(int(w['top']) for w in words)
                    y2 = max(int(w['top'])+int(w['height']) for w in words)
                    hits.append(((x1+x2)//2, (y1+y2)//2))
                    break
                if not needle.startswith(text) and not (needle == 'verifiedinstalledopencodeservicemodel' and 'verifiedinstalledopencodeservicetmodel'.startswith(text)):
                    break
    return hits


def wait_phrase(phrase, timeout=40, prefer='bottom'):
    deadline = time.monotonic()+timeout
    while time.monotonic() < deadline:
        _, lines = capture(region=list_region() if prefer=='service-row' else None)
        found = matches(lines, phrase)
        if not found and prefer=='service-row':
            _, lines = capture()
            found=matches(lines,phrase)
        if found:
            if prefer == 'center':
                return min(found, key=lambda p: (p[0]-720)**2+(p[1]-480)**2)
            if prefer == 'composer' and WINDOW_BOUNDS is not None:
                _, top, _, height = WINDOW_BOUNDS
                candidates = [p for p in found if top+height*0.42 < p[1] < top+height-35]
                if candidates:
                    return max(candidates, key=lambda p: p[1])
            return max(found, key=lambda p: p[1])
        time.sleep(.5)
    capture('failure.png')
    raise RuntimeError('Expected visible synthetic GUI text not found: '+phrase)


def click(phrase, prefer='bottom', timeout=40):
    x, y = wait_phrase(phrase, timeout, prefer)
    cmd('xdotool', 'mousemove', '--sync', str(x), str(y), 'click', '1')
    time.sleep(.5)


def search(text):
    global SEARCH_POSITION
    if SEARCH_POSITION is None:
        SEARCH_POSITION = wait_phrase('Search models or providers', 20, 'center')
    x, y = SEARCH_POSITION
    cmd('xdotool','mousemove','--sync',str(x),str(y),'click','1')
    cmd('xdotool','key','--clearmodifiers','ctrl+a')
    cmd('xdotool','type','--clearmodifiers','--delay','30',text)
    time.sleep(.8)


def open_picker(reference=None):
    global SEARCH_POSITION
    SEARCH_POSITION=None
    click(reference or 'Select model', 'composer')
    wait_phrase('Search models or providers')


def select_service(reference, alias):
    search(alias)
    wait_phrase(reference)
    capture('verified-'+normalize(alias)+'.png')
    click(reference, 'center')
    wait_phrase('OpenCode connected')
    wait_phrase(reference)
    capture('selected-'+normalize(alias)+'.png')


def negative(alias, proof):
    search(alias)
    wait_phrase('No matching models.')
    _, lines = capture(proof)
    require(matches(lines, 'No matching models.'), 'Text-only or disabled model remained selectable in actual service catalog')
    cmd('xdotool','key','Escape')
    time.sleep(.5)


def first_rows():
    _, lines = capture('actual-picker-first-real-models.png')
    titles = matches(lines, 'Fixture Alpha Vision') + matches(lines, 'Synthetic Fable') + matches(lines, 'Synthetic first model')
    refs = matches(lines, ALPHA) + matches(lines, EXACT)
    require(titles and refs, 'Actual connected OpenCode picker did not report a real synthetic model row')


def main():
    global WINDOW_BOUNDS
    require(os.environ.get('HOME') == str(HOME), 'Smoke must run with disposable private HOME')
    require(os.environ.get('DISPLAY'), 'Smoke must run on private Xvfb')
    require((HOME/'.local/bin/opencode').is_file(), 'Pinned CLI fixture missing')
    require(os.environ.get('OPENCODE_CONFIG') == str(HOME/'config/opencode/opencode.json'), 'Synthetic config path required')
    with socket.socket() as test_socket:
        test_socket.bind(('127.0.0.1', 0))
    require(os.geteuid()!=0,'GUI smoke must execute as non-root')
    interfaces={line.split(':',1)[0].strip() for line in pathlib.Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in line}
    require(interfaces=={'lo'},'Non-loopback network interface in smoke namespace')
    routes = pathlib.Path('/proc/net/route').read_text().splitlines()[1:]
    require(all(line.split()[0]=='lo' for line in routes if line.strip()), 'Non-loopback network route in smoke namespace')
    config = {'model': EXACT, 'automations': False, 'snapshots': False, 'plugins': [], 'providers': {
      'fixture-alpha': {'name':'Synthetic alpha gateway','package':'@opencode/ai/providers/openai/chat','settings':{'baseURL':'http://127.0.0.1:18761/v1','apiKey':'synthetic-alpha-key'},'models':{'vision-alpha':model('Fixture Alpha Vision','fixture-alpha-wire'),'fixture-text-only':model('Fixture Text Only','fixture-text-wire',False),'fixture-disabled':model('Fixture Disabled','fixture-disabled-wire',True,False)}},
      'google-vertex': {'name':'Synthetic Fable gateway','package':'@opencode/ai/providers/openai-compatible','settings':{'baseURL':'http://127.0.0.1:18762/v1','apiKey':'synthetic-fable-key'},'models':{'claude-fable-5-1@default':model('Synthetic Fable','fixture-vision-wire')}}}}
    path = HOME / 'config/opencode/opencode.json'
    path.write_text(json.dumps(config))
    path.chmod(0o600)
    first, second = gateway(18761), gateway(18762)
    app = subprocess.Popen([str(ROOT/'Freefall.AppImage')], cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        wait_phrase('Assistant', 75)
        try:
            windows = cmd('xdotool','search','--onlyvisible','--name','^(Freefall|Freefall Desktop)$',stdout=subprocess.PIPE,text=True).stdout.split()
            if windows:
                cmd('xdotool','windowmove',windows[-1],'0','0')
                time.sleep(.5)
                geometry = cmd('xdotool','getwindowgeometry','--shell',windows[-1],stdout=subprocess.PIPE,text=True).stdout
                values = dict(line.split('=',1) for line in geometry.splitlines() if '=' in line)
                WINDOW_BOUNDS = tuple(int(values[k]) for k in ('X','Y','WIDTH','HEIGHT'))
        except Exception:
            pass
        capture('actual-appimage-home.png')
        click('OpenCode sync')
        wait_phrase('Enable synchronization')
        capture('actual-sync-checkbox.png')
        click('Enable synchronization')
        wait_phrase('Connect OpenCode?',15,'center')
        click('Connect OpenCode','center')
        wait_phrase('OpenCode connected',75)
        capture('actual-sync-connected.png')
        time.sleep(15)
        click('Assistant')
        open_picker()
        first_rows()
        select_service(ALPHA, 'vision-alpha')
        capture('actual-composer-selected-alpha.png')
        open_picker(ALPHA)
        select_service(EXACT, 'claude-fable-5-1@default')
        capture('actual-composer-selected-service.png')
        open_picker(EXACT)
        negative('fixture-text-only','actual-text-only-excluded.png')
        open_picker(EXACT)
        negative('fixture-disabled','actual-disabled-excluded.png')
        wait_phrase(EXACT)
        capture('actual-composer-selection-persisted.png')
        click('OpenCode sync')
        wait_phrase('Enable synchronization')
        click('Enable synchronization')
        click('Assistant')
        wait_phrase('Choose an OpenCode model to use its existing sign-in.')
        capture('actual-composer-disconnected.png')
        require(not MODEL_CALLS, 'GUI unexpectedly invoked a model; capture/inference forbidden in GUI smoke')
        (PROOF/'gui-result.txt').write_text('Actual AppImage launched on private Xvfb. OpenCode service remained alive after a 15-second idle wait before first selection. OpenCode sync page showed first real service row and allowed selection of two verified installed OpenCode service models from distinct packages/endpoints. Both exact references were verified in the composer after selection. Text-only/disabled not shown as verified service models. Final composer selection persisted. No GUI model calls or core capture.\n')
    finally:
        app.terminate()
        try:
            app.wait(timeout=10)
        except subprocess.TimeoutExpired:
            app.kill(); app.wait(timeout=5)
        first.shutdown(); second.shutdown(); first.server_close(); second.server_close()
    extract = ROOT / 'extract'
    extract.mkdir()
    cmd(str(ROOT/'Freefall.AppImage'), '--appimage-extract', cwd=extract, timeout=180, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={k:v for k,v in os.environ.items() if k!='APPIMAGE_EXTRACT_AND_RUN'})
    resource = extract/'squashfs-root/usr/lib/Freefall Desktop/resources/opencode-companion'
    require((resource/'service-companion.mjs').is_file() and (resource/'runtime/node').is_file(), 'Verified extracted service companion missing')
    fixture = ROOT/'fixture'
    shutil.copyfile(resource/'service-companion.mjs',fixture/'service-companion.mjs')
    shutil.copytree(ROOT/'cli',fixture/'cli')
    cmd('cc','-shared','-fPIC','-o','loopback-only.so','loopback-only.c','-ldl',cwd=fixture)
    cmd(str(resource/'runtime/node'),'service-companion-actual-fixture.mjs','google-vertex',cwd=fixture,timeout=140)
    (PROOF/'inference-result.txt').write_text('Exact packaged service-companion.mjs plus bundled Node, official CLI 2.6.7, synthetic inline PNG and loopback gateway verified; no real desktop capture or external inference.\n')


try:
    main()
except Exception as exc:
    print('Packaged native smoke failed:', str(exc))
    try:
        capture('failure.png')
    except Exception:
        pass
    raise SystemExit(1)

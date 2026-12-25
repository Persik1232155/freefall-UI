import os,sys,subprocess,socket,urllib.request,urllib.error,json,time,secrets,pathlib
root=pathlib.Path(os.environ['FREEFALL_VISION_ASSETS'])
keyfile=pathlib.Path(os.environ['FREEFALL_VERIFY_ROOT'])/'vision-test-key'
fd=os.open(keyfile,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
with os.fdopen(fd,'w') as f:f.write(secrets.token_urlsafe(32))
key=keyfile.read_text()
s=socket.socket();s.bind(('127.0.0.1',0));port=s.getsockname()[1];s.close()
url=f'http://127.0.0.1:{port}'
model='qwen3-vl-2b-instruct'
runtime=root/'llama-b10688'
cmd=[str(runtime/'llama-server'),'-m',str(root/'Qwen3VL-2B-Instruct-Q4_K_M.gguf'),'--mmproj',str(root/'mmproj-Qwen3VL-2B-Instruct-Q8_0.gguf'),'--alias',model,'--host','127.0.0.1','--port',str(port),'--api-key-file',str(keyfile),'--offline','--no-webui','--no-agent','--no-webui-mcp-proxy','--log-disable','-c','8192','-np','1','-t','4','-tb','4','-ngl','0','--no-mmproj-offload','--image-max-tokens','1024']
proc=subprocess.Popen(cmd,env={'PATH':'/usr/bin:/bin','HOME':os.environ['HOME'],'LD_LIBRARY_PATH':str(runtime)},cwd=root,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
op=urllib.request.build_opener(urllib.request.ProxyHandler({}))
try:
    for _ in range(120):
        if proc.poll() is not None:raise RuntimeError('offline model server exited')
        try:
            r=op.open(urllib.request.Request(url+'/v1/models',headers={'Authorization':'Bearer '+key}),timeout=2)
            assert json.load(r)['data'][0]['id']==model
            break
        except Exception:time.sleep(1)
    else:raise RuntimeError('offline vision server unavailable')
    try:op.open(url+'/v1/models',timeout=2);raise RuntimeError('unauthorized access accepted')
    except urllib.error.HTTPError as e:assert e.code==401
    print('Official local vision server ready; unauthenticated request rejected',flush=True)
    subprocess.run(sys.argv[1:],env={**os.environ,'FREEFALL_VISION_BASE_URL':url+'/v1','FREEFALL_VISION_KEY_FILE':str(keyfile),'FREEFALL_VISION_MODEL':model},check=True,timeout=300)
finally:
    proc.terminate()
    try:proc.wait(8)
    except subprocess.TimeoutExpired:proc.kill();proc.wait()
    keyfile.unlink(missing_ok=True)

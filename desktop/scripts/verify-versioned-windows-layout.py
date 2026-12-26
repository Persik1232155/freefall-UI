import hashlib,json,os,pathlib,stat,sys
expected=pathlib.Path(sys.argv[1]).resolve(strict=True)
installed=pathlib.Path(sys.argv[2]).resolve(strict=True)
def inventory(root):
    files={}
    reparse=[]
    invalid=[]
    for parent,dirs,names in os.walk(root,followlinks=False):
        for name in sorted(dirs+names):
            p=pathlib.Path(parent)/name
            relative=p.relative_to(root).as_posix()
            try:
                m=p.lstat()
                if getattr(m,'st_file_attributes',0)&0x400 or stat.S_ISLNK(m.st_mode):
                    reparse.append(relative)
                    if name in dirs:dirs.remove(name)
                    continue
                if stat.S_ISDIR(m.st_mode):continue
                if not stat.S_ISREG(m.st_mode):invalid.append(relative);continue
                with p.open('rb') as f: digest=hashlib.file_digest(f,'sha256').hexdigest()
                files[relative]=(m.st_size,digest)
            except OSError:invalid.append(relative)
    return files,reparse,invalid
def tree(records):
    h=hashlib.sha256()
    for name,(size,digest) in sorted(records.items(),key=lambda x:x[0].encode()):
        b=name.encode();h.update(len(b).to_bytes(4,'big'));h.update(b);h.update(size.to_bytes(8,'big'));h.update(bytes.fromhex(digest))
    return h.hexdigest()
fields=dict(line.split(': ',1) for line in (expected/'resources/core/CORE-BUILD.txt').read_text('ascii').splitlines())
leaf=fields.get('Windows core resource','windows')
assert leaf=='windows' or leaf=='windows-'+fields['Windows core tree SHA-256'][:20]
ef,er,ei=inventory(expected/'resources/core'/leaf)
af,ar,ai=inventory(installed/'resources/core'/leaf)
assert not er and not ei and tree(ef)==fields['Windows core tree SHA-256'] and len(ef)==int(fields['Windows core files'])
missing=sorted(ef.keys()-af.keys());extra=sorted(af.keys()-ef.keys());changed=sorted(p for p in ef.keys()&af.keys() if ef[p]!=af[p])
same_shell=hashlib.sha256((expected/'freefall-desktop.exe').read_bytes()).digest()==hashlib.sha256((installed/'freefall-desktop.exe').read_bytes()).digest()
same_manifest=(expected/'resources/core/CORE-BUILD.txt').read_bytes()==(installed/'resources/core/CORE-BUILD.txt').read_bytes() and (expected/'resources/core/WINDOWS-CORE-SHA256').read_bytes()==(installed/'resources/core/WINDOWS-CORE-SHA256').read_bytes()
result=dict(ok=not(missing or extra or changed or ar or ai) and same_shell and same_manifest,shell=same_shell,manifest=same_manifest,expected_count=len(ef),actual_count=len(af),expected_tree=tree(ef),actual_tree=tree(af),missing_count=len(missing),extra_count=len(extra),changed_count=len(changed),reparse_count=len(ar),inaccessible_count=len(ai),missing=missing[:12],extra=extra[:12],changed=changed[:12],reparse=ar[:12],inaccessible=ai[:12])
print(json.dumps(result,sort_keys=True))

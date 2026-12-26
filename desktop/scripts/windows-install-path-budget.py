import json
import pathlib
import sys

def units(path):
    return len(str(path).encode('utf-16-le'))//2

def calculate(resources):
    resources=resources.resolve(strict=True)
    file_max=units('freefall-desktop.exe')
    dir_max=0
    for p in resources.rglob('*'):
        if p.is_symlink():raise RuntimeError('Unexpected resource symlink')
        relative=pathlib.Path('resources')/p.relative_to(resources)
        if p.is_dir():
            dir_max=max(dir_max,units(relative))
        elif p.is_file():
            file_max=max(file_max,units(relative))
            dir_max=max(dir_max,units(relative.parent))
        else:raise RuntimeError('Unexpected bundled resource type')
    allowed=min(258-file_max,246-dir_max)
    if allowed<40:raise RuntimeError('Bundled Windows resources exceed ordinary installation path budget')
    return allowed,file_max,dir_max

if __name__=='__main__':
    root=pathlib.Path(sys.argv[1]).resolve(strict=True)
    allowed,file_max,dir_max=calculate(root/'resources')
    hook=root/'windows-integrity-hooks.nsh'
    old=hook.read_text('ascii')
    marker='!define FREEFALL_INSTALL_ROOT_MAX 0'
    assert old.count(marker)==1
    hook.write_text(old.replace(marker,f'!define FREEFALL_INSTALL_ROOT_MAX {allowed}'),encoding='ascii',newline='\n')
    provenance=root/'resources/core/CORE-BUILD.txt'
    old=provenance.read_text('ascii')
    assert 'Windows installer maximum path units: ' not in old
    provenance.write_text(old.rstrip('\r\n')+f'\nWindows installer maximum path units: {allowed}\nWindows installer longest resource file units: {file_max}\nWindows installer longest resource directory units: {dir_max}\n',encoding='ascii',newline='\n')
    print(f'Windows exact conservative install path budget: root={allowed} file={file_max} directory={dir_max}')

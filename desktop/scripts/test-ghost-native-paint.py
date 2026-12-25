import ctypes as C
import importlib.util
import pathlib
import time
from unittest.mock import patch

spec=importlib.util.spec_from_file_location('fixture',pathlib.Path(__file__).with_name('verify_ghost_overlay.py'))
fixture=importlib.util.module_from_spec(spec);spec.loader.exec_module(fixture)
lib=C.CDLL('libX11.so.6')
assert all(hasattr(lib,n) for n in ('XDefaultRootWindow','XGetImage','XDestroyImage','XOpenDisplay','XCloseDisplay'))

for step,order,stride in ((4,0,192),(4,1,196),(3,1,144)):
    meta=fixture.XImagePrefix()
    meta.width=48;meta.height=48;meta.format=2;meta.data=1;meta.byte_order=order;meta.bytes_per_line=stride;meta.bits_per_pixel=step*8
    meta.red_mask=0xff0000;meta.green_mask=0xff00;meta.blue_mask=0xff
    value=0x85adcd
    pixel=value.to_bytes(step,'little' if order==0 else 'big')
    data=(pixel*48+b'\x00'*(stride-48*step))*48
    raw=fixture.decode_root_image(meta,data,48,48)
    assert raw==bytes((133,173,205))*2304
    assert fixture.matching_pixels(raw)==2304

blue=bytes((133,173,205));black=b'\x00\x00\x00';rect=(496,396,48,48)
fixture.geometry=lambda wid: rect
fixture.painted_windows=lambda: ['123']
samples=iter([blue*19+black*(2304-19),blue*20+black*(2304-20)])
fixture.root_rgb=lambda _rect:next(samples)
before=time.time_ns()//1_000_000
raw,at=fixture.wait_native_paint('123',rect)
assert fixture.matching_pixels(raw)==20 and at>=before
windows=iter([['123'],[]])
fixture.painted_windows=lambda:next(windows,[])
fixture.root_rgb=lambda _rect:black*2304
clock=[0.0]
def advance(dt):clock[0]+=dt
with patch.object(fixture.time,'monotonic',side_effect=lambda:clock[0]),patch.object(fixture.time,'sleep',side_effect=advance):
    try:fixture.wait_native_paint('123',rect)
    except AssertionError as error:assert str(error)=='Native cursor not actually painted'
    else:raise AssertionError('Expired pose must not pass')
assert .75<=clock[0]<.77
print('PASS: X11 ABI symbols, root RGB decode for 24/32-bit endian and row padding, exact ≥20 threshold, actual-positive timestamp, expired pose rejected (synthetic data only)')

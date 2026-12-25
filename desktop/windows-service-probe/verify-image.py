import io
import json
import sys
from PIL import Image

data = sys.stdin.buffer.read(16 * 1024 * 1024 + 1)
assert data and len(data) <= 16 * 1024 * 1024
image = Image.open(io.BytesIO(data)).convert('RGB')
width, height = image.size
assert 320 <= width <= 1920 and 180 <= height <= 1440
pixels = image.load()
marker = field = 0
minx, miny, maxx, maxy = width, height, 0, 0
for y in range(0,height,3):
    for x in range(0,width,3):
        r,g,b = pixels[x,y]
        if r>155 and g<70 and b>110:
            marker += 1
        if 125<r<225 and g>205 and 155<b<250 and g-r>15 and g-b>12:
            field += 1
            minx,miny,maxx,maxy=min(minx,x),min(miny,y),max(maxx,x),max(maxy,y)
total=((width+2)//3)*((height+2)//3)
assert marker/total>0.04 and field/total>0.20, 'Synthetic editor marker or field not present'
assert (maxx-minx)>width*0.35 and (maxy-miny)>height*0.25
print(json.dumps({'width':width,'height':height,'x':(minx+maxx)//2,'y':(miny+maxy)//2,'marker':round(marker/total,3),'field':round(field/total,3),'fieldBounds':[minx,miny,maxx,maxy]}))

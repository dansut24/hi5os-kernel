#!/usr/bin/env python3
"""Generate compact, trusted browser font assets with real regular/bold outlines.
FreeType via Pillow at build time; no font parser in the privileged guest.
Format: 22 banks (11 sizes x 2 weights), 95 ASCII glyphs, 12-byte LE records.
Each record: offset u32, advance u8, width u8, height u8, left i8, top i8, 3 reserved.
"""
from pathlib import Path
from PIL import Image,ImageFont,ImageDraw
import struct,hashlib
ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/"src/generated";OUT.mkdir(parents=True,exist_ok=True)
base=Path("/usr/share/fonts/truetype/dejavu")
sizes=range(8,49,4)
records=bytearray();masks=bytearray()
header=22*95*12
for size in sizes:
    for bold in (False,True):
        path=base/("DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf")
        f=ImageFont.truetype(str(path),size)
        asc,_=f.getmetrics()
        for cp in range(32,127):
            t=chr(cp);left,top,right,bottom=f.getbbox(t,anchor="ls")
            w,h=right-left,bottom-top
            advance=max(1,round(f.getlength(t)))
            assert 0<=w<=64 and 0<=h<=64 and -128<=left<=127 and -128<=asc+top<=127 and advance<=64
            off=header+len(masks)
            if w and h:
                im=Image.new("L",(w,h))
                ImageDraw.Draw(im).text((-left,-top),t,font=f,fill=255,anchor="ls")
                masks.extend(im.tobytes())
            records.extend(struct.pack("<IBBBbb3x",off,advance,w,h,left,asc+top))
assert len(records)==header
payload=records+masks
assert len(payload)<2*1024*1024
(OUT/"web-font-atlas.bin").write_bytes(payload)
dist=ROOT/"dist";dist.mkdir(exist_ok=True)
notice=dist/"FONT-NOTICE.txt"
with notice.open("a") as f:
    f.write("\nHybrid browser uses build-time FreeType raster masks from DejaVu Sans regular and bold.\n")
    for name in ("DejaVuSans.ttf","DejaVuSans-Bold.ttf"):
        f.write(name+" SHA256: "+hashlib.sha256((base/name).read_bytes()).hexdigest()+"\n")
print("Browser font atlas bytes:",len(payload),"banks: 22")

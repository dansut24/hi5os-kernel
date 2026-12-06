#!/usr/bin/env python3
"""Independently validate expanded ELF layout; no writable executable segments."""
import pathlib,struct,sys
b=pathlib.Path(sys.argv[1]).read_bytes()
assert b[:7]==b"\x7fELF\x02\x01\x01" and len(b)<=2*1024*1024
h=struct.unpack_from("<16sHHIQQQIHHHHHH",b)
assert h[1:4]==(2,62,1) and h[8:11]==(64,56,3)
p=[struct.unpack_from("<IIQQQQQQ",b,h[5]+i*56) for i in range(3)]
for a,fl,va,cap in zip(p,(5,4,6),(0x100000000,0x100140000,0x100180000),(1280*1024,256*1024,256*1024)):
    typ,flags,off,addr,pa,fs,ms,align=a
    assert (typ,flags,addr,align)==(1,fl,va,4096)
    assert off%4096==0 and 0<fs<=ms<=cap and off+fs<=len(b)
assert p[0][5]>512*1024 and p[1][6]>0 and p[2][6]>64*1024 and h[4]==p[0][3]
for i in range(h[12]):
    name,typ,flags,addr,off,size,link,info,align,entsize=struct.unpack_from("<IIQQQQIIQQ",b,h[6]+i*64)
    assert typ not in (4,6,9)
    if flags&2 and size:
        assert flags&5!=5 and sum(q[3]<=addr and addr+size<=q[3]+q[6] for q in p)==1
        if flags&4: assert p[0][3]<=addr and addr+size<=p[0][3]+p[0][6]
print("PASS: expanded RX/R/NX/RW/NX native browser-worker ELF validated")

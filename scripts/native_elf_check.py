#!/usr/bin/env python3
"""Validate the actual Clang/LLD ELF layout before compiling the kernel."""
import pathlib, struct, sys
b=pathlib.Path(sys.argv[1]).read_bytes()
assert len(b)<=262144 and b[:7]==b"\x7fELF\x02\x01\x01"
h=struct.unpack_from("<16sHHIQQQIHHHHHH",b)
assert h[1:4]==(2,62,1) and h[8:11]==(64,56,2)
ph=[struct.unpack_from("<IIQQQQQQ",b,h[5]+i*56) for i in range(h[10])]
for p,flags,addr in zip(ph,(5,6),(0x100000000,0x100010000)):
    typ,fl,off,va,pa,fs,ms,align=p
    assert (typ,fl,va,align)==(1,flags,addr,4096)
    assert off%4096==0 and 0<fs<=ms<=65536 and off+fs<=len(b)
assert ph[0][3]<=h[4]<ph[0][3]+ph[0][5]
assert ph[0][5]>4096 and ph[1][6]>4096 and struct.unpack_from("<Q",b,ph[1][2])[0]==0x12345678
# No relocation sections, dynamic linkage, or writable executable sections.
assert h[11]==64 and h[12]>0 and h[6]+h[11]*h[12]<=len(b)
for i in range(h[12]):
    name, typ, flags, addr, off, size, link, info, align, entsize = struct.unpack_from("<IIQQQQIIQQ",b,h[6]+i*64)
    assert typ not in (4,6,9), "runtime relocation or dynamic section"
    if flags & 2 and size:
        assert flags & 5 != 5, "writable executable section"
        candidates=[q for q in ph if q[3]<=addr and addr+size<=q[3]+q[6]]
        assert len(candidates)==1, "allocated section outside load segment"
        assert not (flags&1) or candidates[0][1]==6, "writable section in non-writable segment"
        assert not (flags&4) or candidates[0][1]==5, "executable section in non-executable segment"
print("Native ELF: separate RX/RW segments, marker, multi-page text and BSS validated")

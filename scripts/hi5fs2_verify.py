"""Independent host verification of Hi5FS2 actual guest disk writes.
Only operates on the explicitly supplied disposable CI image.
"""
import argparse, pathlib, struct, zlib, hashlib
p=argparse.ArgumentParser()
p.add_argument("image",type=pathlib.Path)
p.add_argument("phase",choices=["create","reopen","corrupt","recover"])
a=p.parse_args()
LBA=32769; BANK=17; LENGTH=33554449
assert a.image.stat().st_size==4*1024**3
with a.image.open("r+b" if a.phase=="corrupt" else "rb") as f:
    f.seek(0);assert f.read(512)==b"HI5OS-DATA-V1-7D1F6C0284A9E3B5".ljust(512,b"\0")
    f.seek(32768*512);marker=f.read(512)
    assert marker[:8]==b"H5EXP002" and zlib.crc32(marker[:508])==struct.unpack_from("<I",marker,508)[0]
    banks=[]
    for base in (LBA,LBA+BANK):
        f.seek(base*512);h=f.read(512);raw=f.read(8192)
        if h[:8]!=b"H5FS0001" or zlib.crc32(h[:508])!=struct.unpack_from("<I",h,508)[0]:continue
        ver,gen,nxt,count,checksum,data,end=struct.unpack_from("<7I",h,8)
        assert ver==2 and data==6500 and end==6466+8388608-32769 and count<=64
        assert zlib.crc32(raw)==checksum
        banks.append((gen,base,raw,count))
    gen,base,raw,count=max(banks)
    files={}
    for i in range(count):
        e=raw[i*128:(i+1)*128]
        if e[8]!=2:continue
        name=e[40:40+e[10]].decode("ascii")
        length,start,crc=struct.unpack_from("<III",e,12)
        assert start+(length+511)//512<=8388608-(LBA+2*BANK)
        files[name]=(length,start,crc)
    names={"sample.bin","moved.bin" if a.phase in ("reopen","corrupt") else "copy.bin"}
    assert names==set(files),files
    expected=hashlib.sha256()
    pattern=bytes(range(251))*262+bytes(range(251)) # sufficient for any 64KiB slice plus phase
    for pos in range(0,LENGTH,65536):
        n=min(65536,LENGTH-pos);phase=pos%251
        expected.update(pattern[phase:phase+n])
    for name,(length,start,crc) in files.items():
        assert length==LENGTH
        f.seek((LBA+2*BANK+start)*512)
        h=hashlib.sha256();c=0;remaining=length
        while remaining:
            b=f.read(min(65536,remaining));assert b
            h.update(b);c=zlib.crc32(b,c);remaining-=len(b)
        assert c==crc and h.digest()==expected.digest(),name
    assert files["sample.bin"][1]!=files[next(n for n in files if n!="sample.bin")][1]
    print(f"PASS: independent disk verification {a.phase}, generation {gen}, {len(files)} byte-exact files, {LENGTH} bytes each")
    if a.phase=="corrupt":
        assert len(banks)==2 and gen==max(b[0] for b in banks)
        f.seek(base*512);f.write(b"CORRUPT!");f.flush()
        import os
        os.fsync(f.fileno())

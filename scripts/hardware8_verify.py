"""Verify exact imported payload and checksummed native catalogue on disposable CI disk."""
import hashlib, pathlib, struct, sys, zlib
disk, payload = map(pathlib.Path, sys.argv[1:3])
assert disk.stat().st_size == 4*1024**3 and payload.stat().st_size == 8388625
with disk.open('rb') as f:
    f.seek(32768*512);marker=f.read(512)
    assert marker[:8]==b'H5EXP002' and zlib.crc32(marker[:508])==struct.unpack_from('<I',marker,508)[0]
    banks=[]
    for lba in (32769,32786):
        f.seek(lba*512);h=f.read(512);raw=f.read(8192)
        if h[:8]!=b'H5FS0001' or zlib.crc32(h[:508])!=struct.unpack_from('<I',h,508)[0]:continue
        ver,gen,nxt,count,checksum,data,end=struct.unpack_from('<7I',h,8)
        assert ver==2 and data==6500 and end==6466+8388608-32769 and count<=64
        assert zlib.crc32(raw)==checksum
        banks.append((gen,count,raw))
    gen,count,raw=max(banks)
    entries=[raw[i*128:(i+1)*128] for i in range(count)]
    files=[e for e in entries if e[8]==2]
    assert len(files)==1
    e=files[0];assert e[40:40+e[10]]==b'import.bin'
    length,start,crc=struct.unpack_from('<III',e,12)
    assert length==payload.stat().st_size and start+(length+511)//512<=8388608-32803
    f.seek((32803+start)*512)
    sha=hashlib.sha256();check=0
    with payload.open('rb') as source:
        left=length
        while left:
            n=min(left,65536);data=f.read(n);assert len(data)==n and data==source.read(n)
            sha.update(data);check=zlib.crc32(data,check);left-=n
    assert check==crc
    print(f'PASS: independent imported payload SHA256 {sha.hexdigest()} ({length} bytes), generation {gen}')

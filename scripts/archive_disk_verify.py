"""Independent verification of archives and extracted payloads on the disposable guest disk."""
import pathlib, struct, sys, zlib, io, zipfile, tarfile
p=pathlib.Path(sys.argv[1])
with p.open("rb") as f:
    banks=[]
    for base in (32769,32786):
        f.seek(base*512);h=f.read(512);raw=f.read(8192)
        if h[:8]!=b"H5FS0001" or zlib.crc32(h[:508])!=struct.unpack_from("<I",h,508)[0]:continue
        ver,gen,nxt,count,checksum,data,end=struct.unpack_from("<7I",h,8)
        assert ver==2 and count<=64 and zlib.crc32(raw)==checksum
        banks.append((gen,raw,count))
    gen,raw,count=max(banks,key=lambda b:b[0])
    entries={}
    for i in range(count):
        e=raw[i*128:(i+1)*128];id,parent=struct.unpack_from("<II",e);entries[id]=(parent,e[8],e[40:40+e[10]].decode("ascii").lower(),*struct.unpack_from("<III",e,12))
    def path(id):
        parts=[]
        while id!=1:
            e=entries[id];parts.append(e[2]);id=e[0]
        return "/"+"/".join(reversed(parts))
    files={}
    for id,e in entries.items():
        if e[1]!=2:continue
        length,start,crc=e[3:];f.seek((32803+start)*512);data=f.read(length);assert zlib.crc32(data)==crc;files[path(id)]=data
    root="/users/local/documents/"
    assert files[root+"archive-test.txt"]==b"hello"
    assert files[root+"archive-test.txt-extracted/archive-test.txt"]==b"hello"
    assert files[root+"archive-test.txt-2-extracted/archive-test.txt"]==b"hello"
    with zipfile.ZipFile(io.BytesIO(files[root+"archive-test.txt.zip"])) as z:assert z.testzip() is None and z.read("archive-test.txt")==b"hello"
    with tarfile.open(fileobj=io.BytesIO(files[root+"archive-test.txt.tar"])) as t:assert t.extractfile("archive-test.txt").read()==b"hello"
    print(f"PASS: native guest ZIP/TAR files and both extracted payloads independently verified, generation {gen}")

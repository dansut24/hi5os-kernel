"""Independent raw-disk readback of the private live registry snapshot."""
import pathlib,struct,sys,zlib
with pathlib.Path(sys.argv[1]).open("rb") as f:
    banks=[]
    for base in (32769,32786):
        f.seek(base*512);h=f.read(512);raw=f.read(8192)
        if h[:8]!=b"H5FS0001" or zlib.crc32(h[:508])!=struct.unpack_from("<I",h,508)[0]:continue
        ver,gen,nxt,count,checksum,data,end=struct.unpack_from("<7I",h,8)
        assert ver==2 and count<=64 and zlib.crc32(raw)==checksum
        banks.append((gen,raw,count))
    gen,raw,count=max(banks,key=lambda b:b[0]);entries={}
    for i in range(count):
        e=raw[i*128:(i+1)*128];id,parent=struct.unpack_from("<II",e);entries[id]=(parent,e[8],e[40:40+e[10]].decode("ascii").lower(),*struct.unpack_from("<III",e,12))
    def path(id):
        parts=[]
        while id!=1:
            e=entries[id];parts.append(e[2]);id=e[0]
        return "/"+"/".join(reversed(parts))
    files={path(i):e for i,e in entries.items() if e[1]==2}
    root="/users/local/wincompat/regprobe/"
    assert root+"msi-registry.h5r" not in files and root+"registry.h5r" not in files
    size,start,crc=files[root+"live-registry.h5r"][3:];f.seek((32803+start)*512);b=f.read(size);assert len(b)==size and zlib.crc32(b)==crc
    assert b[:8]==b"H5LIVE01";nk,nv=struct.unpack_from("<HH",b,8);pos=12;keys=[]
    for i in range(nk):
        n=b[pos];pos+=1;keys.append(b[pos:pos+n].decode("ascii"));pos+=n
    assert keys==["hkcu","hklm","hkcu/software","hklm/software","hkcu/software/hi5registryprobe","hkcu/software/hi5registryprobe/empty"]
    values={}
    for i in range(nv):
        k,n,ty,size=struct.unpack_from("<BBIH",b,pos);pos+=8
        key=b[pos:pos+k].decode("ascii");pos+=k;name=b[pos:pos+n].decode("ascii");pos+=n
        values[(key,name)]=(ty,b[pos:pos+size]);pos+=size
    assert pos==len(b) and nv==2
    key="hkcu/software/hi5registryprobe"
    assert values=={(key,"version"):(4,struct.pack("<I",42)),(key,"label"):(1,"shared-registry\0".encode("utf-16le"))}
    print(f"PASS: independent raw Hi5FS registry DWORD, UTF16 string and empty key persisted, generation {gen}")

    # The independent x86 fixture must not modify its explicitly mounted source.
    size,start,crc=files["/users/local/documents/hi5share/large.bin"][3:]
    assert size==8388625
    f.seek((32803+start)*512)
    pos=0;checksum=0
    pattern=bytes(range(251))*263
    while pos<size:
        n=min(65536,size-pos)
        data=f.read(n);assert len(data)==n
        offset=pos%251
        assert data==pattern[offset:offset+n]
        checksum=zlib.crc32(data,checksum);pos+=n
    assert checksum==crc
    print("PASS: independent 8 MiB + 17 byte native share content and checksum")

    if len(sys.argv)>2:
        expected=pathlib.Path(sys.argv[2]).read_bytes()
        size,start,crc=files["/users/local/documents/pe32-disk-probe.exe"][3:]
        assert size==len(expected) and size>1024*1024
        f.seek((32803+start)*512)
        actual=f.read(size)
        assert actual==expected and zlib.crc32(actual)==crc
        print("PASS: raw Hi5FS sparse executable unchanged and checksum verified")

    # Native Windows WriteFile results must be durable and isolated from other files.
    root="/users/local/wincompat/fileprobe/drive-c/"
    name=root+"program files/hi5probe/payload.bin"
    size,start,crc=files[name][3:]
    assert size==2*1024*1024+17
    f.seek((32803+start)*512)
    actual=f.read(size)
    expected=bytearray(bytes(range(251))*(1024*1024//251+1))[:1024*1024]
    expected[4090:4154]=b"\x5a"*64
    expected.extend(bytes(1024*1024))
    expected.extend(bytes(range(0xa0,0xb1)))
    assert actual==expected and zlib.crc32(actual)==crc
    assert not any(p.startswith(root+"temp/scratch") for p in files)
    assert not any(path(i).startswith(root+"temp/scratch") for i in entries)
    print("PASS: independent 2 MiB + 17 byte installer payload, overwritten range, zero gap, truncated tail and private namespace")

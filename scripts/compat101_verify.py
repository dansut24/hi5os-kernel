"""Independent verification of the disposable Build 10.1 Hi5FS2 image."""
import pathlib, struct, sys, zlib
disk=pathlib.Path(sys.argv[1])
assert disk.stat().st_size==4*1024**3
with disk.open('rb') as f:
    banks=[]
    for lba in (32769,32786):
        f.seek(lba*512); h=f.read(512); raw=f.read(8192)
        if h[:8]!=b'H5FS0001' or zlib.crc32(h[:508])!=struct.unpack_from('<I',h,508)[0]:continue
        ver,gen,nxt,count,checksum,data,end=struct.unpack_from('<7I',h,8)
        assert ver==2 and data==6500 and end==6466+8388608-32769 and count<=64
        assert zlib.crc32(raw)==checksum
        banks.append((gen,count,raw))
    gen,count,raw=max(banks)
    entries={}
    for i in range(count):
        e=raw[i*128:(i+1)*128]
        ident,parent=struct.unpack_from('<II',e)
        assert ident not in entries
        entries[ident]=(parent,e[8],e[40:40+e[10]].decode('ascii').lower(),e)
    def path(ident):
        parts=[]
        for _ in range(64):
            if ident==1:return '/'+ '/'.join(reversed(parts))
            parent,kind,name,_=entries[ident];parts.append(name);ident=parent
        raise AssertionError('Invalid path')
    paths={path(i):v for i,v in entries.items()}
    def read(p):
        _,kind,_,e=paths[p];assert kind==2
        size,start,crc=struct.unpack_from('<III',e,12)
        f.seek((32803+start)*512);data=f.read(size)
        assert len(data)==size and zlib.crc32(data)==crc
        return data
    root='/users/local/wincompat'
    for app in ('alpha','beta'):
        for folder in ('program files','program files (x86)','windows','programdata','users','temp'):
            assert paths[root+'/'+app+'/drive-c/'+folder][1]==1
    assert read(root+'/alpha/drive-c/temp/one.txt')==b'hello'
    assert root+'/beta/drive-c/temp/one.txt' not in paths
    assert root+'/beta/registry.h5r' not in paths
    assert '/users/local/notes.txt' not in paths
    b=read(root+'/alpha/registry.h5r')
    assert b[:8]==b'H5REG001'
    count=struct.unpack_from('<H',b,8)[0];assert count==2
    at=10;values={}
    for _ in range(count):
        k,n,t,l=struct.unpack_from('<BBBH',b,at);at+=5
        key=b[at:at+k];at+=k;name=b[at:at+n];at+=n
        v=b[at:at+l];at+=l
        values[key,name]=(t,v)
    assert at==len(b)
    assert values=={(b'hkcu/software/test',b'version'):(4,struct.pack('<I',42)),(b'hklm/software/test',b'label'):(1,b'private')}
    b=read(root+'/alpha/msi-registry.h5r')
    assert b[:8]==b'H5REG001' and struct.unpack_from('<H',b,8)[0]==4
    at=10;values={}
    for _ in range(4):
        k,n,t,l=struct.unpack_from('<BBBH',b,at);at+=5
        key=b[at:at+k];at+=k;name=b[at:at+n];at+=n;v=b[at:at+l];at+=l
        values[key,name]=(t,v)
    assert at==len(b)
    assert values=={(b'hkcu/software/hi5fixture',b'version'):(4,struct.pack('<I',42)),(b'hkcu/software/hi5fixture',b'label'):(1,b'manual-test'),(b'hkcu/software/hi5compatinstall',b'productname'):(1,b'Hi5 Registry Test'),(b'hkcu/software/hi5compatinstall',b'productcode'):(1,b'{4E189412-492B-4DB1-8891-F0D050A17F10}')}
    assert root+'/beta/msi-registry.h5r' not in paths
    assert read('/users/local/documents/hi5share/sample.txt')==b'hello'
    assert read('/users/local/documents/hi5share/large.bin')==(bytes(range(251))*((524305+250)//251))[:524305]
    print('PASS: independent native share original 524305-byte file remained exact after reboot')
    print('PASS: shared native file remained exact across interactive session and reboot')
    print('PASS: independent MSI applied registry record and private workspace persistence, generation',gen)
    print('PASS: independent Hi5FS2 private virtual drive and registry payload verification, generation',gen)

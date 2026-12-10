#!/usr/bin/env python3
"""Build a deterministic restricted MSI/CFB diagnostic package, not a vendor MSI."""
import pathlib, struct, sys
S=512
END=0xfffffffe
FREE=0xffffffff
FAT=0xfffffffd
def p16(x): return struct.pack('<H',x)
def p32(x): return struct.pack('<I',x)
def p64(x): return struct.pack('<Q',x)
def pad(b,n): return b+bytes((-len(b))%n)
def build(dll,mode,ty=1):
    ids={}
    def sid(s):
        if not s:return 0
        if s not in ids:ids[s]=len(ids)+1
        return ids[s]
    schema={
        'Property':[('Property',0x0d48),('Value',0x0d00)],
        'CustomAction':[('Action',0x0d48),('Type',0x0102),('Source',0x0d48),('Target',0x0d00),('ExtendedType',0x0104)],
        'InstallExecuteSequence':[('Action',0x0d48),('Condition',0x0d00),('Sequence',0x0102)],
        'Binary':[('Name',0x0d48),('Data',0x0900)]}
    def table(rows,widths):
        return b''.join(int(row[i]).to_bytes(w,'little') for i,w in enumerate(widths) for row in rows)
    tabs={}
    tabs['_Tables']=table([(sid(k),) for k in schema],[2])
    tabs['_Columns']=table([(sid(t),0x8001+i,sid(n),0x8000+v) for t,cols in schema.items() for i,(n,v) in enumerate(cols)],[2]*4)
    tabs['Property']=table([(sid(k),sid(v)) for k,v in [('HI5PROFILE','NativeAction1'),('ProductName','Hi5 Native Action'),('ProductCode','Hi5Native1'),('INPUT','payload'),('MODE',mode)]],[2,2])
    tabs['CustomAction']=table([(sid('RunNative'),0x8000+ty,sid('ActionDll'),sid('Hi5Action'),0)],[2,2,2,2,4])
    tabs['InstallExecuteSequence']=table([(sid('RunNative'),0,0x8001)],[2,2,2])
    tabs['Binary']=table([(sid('ActionDll'),1)],[2,2])
    tabs['_StringPool']=p16(1252)+p16(0)+b''.join(p16(len(k))+p16(1) for k in ids)
    tabs['_StringData']=b''.join(k.encode('ascii') for k in ids)
    alphabet='0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz._'
    def encoded(n,table=False):
        chars=[0x4840] if table else []
        for i in range(0,len(n),2):
            a=alphabet.index(n[i])
            chars.append(0x3800+a+64*alphabet.index(n[i+1]) if i+1<len(n) else 0x4800+a)
        return ''.join(chr(c) for c in chars)
    sectors=[];fat=[]
    def regular(data):
        first=len(sectors);chunks=[data[i:i+S].ljust(S,b'\0') for i in range(0,len(data),S)]
        sectors.extend(chunks)
        fat.extend([first+i+1 if i+1<len(chunks) else END for i in range(len(chunks))])
        return first if chunks else END
    mini=bytearray();mf=[];streams=[]
    for n,b in tabs.items():
        start=len(mf);count=(len(b)+63)//64
        mf.extend([start+i+1 if i+1<count else END for i in range(count)])
        mini.extend(pad(b,64));streams.append((encoded(n,True),start,len(b)))
    root_start=regular(bytes(mini))
    mf_start=regular(b''.join(p32(x) for x in mf).ljust(S,b'\xff'))
    binary_start=regular(dll);streams.append((encoded('Binary.ActionDll'),binary_start,len(dll)))
    def entry(name,kind,start,length,left=FREE,right=FREE,child=FREE,color=1):
        n=name.encode('utf-16le')+b'\0\0'
        assert len(n)<=64
        b=bytearray(128);b[:len(n)]=n;b[64:66]=p16(len(n));b[66]=kind;b[67]=color
        b[68:80]=p32(left)+p32(right)+p32(child);b[116:128]=p32(start)+p64(length);return bytes(b)
    # Balanced directory tree ordered by CFB name length and uppercase name.
    streams.sort(key=lambda x:(len(x[0]),x[0].upper()))
    nodes={}
    def tree(lo,hi,depth=0):
        if lo>=hi:return FREE
        mid=(lo+hi)//2
        left=tree(lo,mid,depth+1);right=tree(mid+1,hi,depth+1)
        nodes[mid]=(left,right,depth)
        return mid+1
    root_child=tree(0,len(streams))
    maxdepth=max(n[2] for n in nodes.values())
    directory=entry('Root Entry',5,root_start,len(mini),child=root_child)
    for i,(name,start,length) in enumerate(streams):
        l,r,depth=nodes[i];directory+=entry(name,2,start,length,l,r,color=0 if depth==maxdepth else 1)
    dir_start=regular(directory)
    fat_id=len(sectors);fat.append(FAT)
    assert len(fat)<=128
    sectors.append(b''.join(p32(x) for x in fat).ljust(S,b'\xff'))
    h=bytearray(S);h[:8]=bytes.fromhex('d0cf11e0a1b11ae1')
    h[24:34]=p16(0x3e)+p16(3)+p16(0xfffe)+p16(9)+p16(6)
    h[40:76]=b''.join(p32(x) for x in [0,1,dir_start,0,4096,mf_start,1,END,0])
    h[76:]=p32(fat_id)+p32(FREE)*108
    return bytes(h)+b''.join(sectors)
if __name__=='__main__':
    path=pathlib.Path(sys.argv[1]);dll=path.read_bytes()
    if len(dll)<4096:dll=dll.ljust(4096,b'\0');path.write_bytes(dll)
    assert 4096<=len(dll)<=1024*1024
    out=path.parent
    for mode in ['SUCCESS','FAIL','EXIT','XFAULT']:
        (out/f'pe32-msi-{mode.lower()}.msi').write_bytes(build(dll,mode))
    (out/'pe32-msi-invalid.msi').write_bytes(build(dll,'SUCCESS',ty=1025))
    bad=bytearray(dll);bad[-1]^=1
    (out/'pe32-msi-tampered.msi').write_bytes(build(bytes(bad),'SUCCESS'))
    print('Created deterministic restricted Type 1 MSI diagnostic packages')

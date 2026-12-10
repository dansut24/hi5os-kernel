#!/usr/bin/env python3
"""Pack unchanged startup-section bytes of the exact previously inventoried Google PE.
Resource bytes are deliberately absent, not synthesized. Never run the vendor code on host.
"""
import hashlib, pathlib, struct, sys, json, olefile, pefile
EXPECTED="cf56f362007a61886934db6569d3b96b20a8147256dad5c8d79cadd77b621f0f"
alphabet="0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz._"
def decode(s):
    out=""
    for c in s:
        v=ord(c)
        if 0x3800<=v<0x4800:out+=alphabet[(v-0x3800)&63]+alphabet[(v-0x3800)>>6]
        elif 0x4800<=v<0x4840:out+=alphabet[v-0x4800]
        else:out+=c
    return out
msi,out,report=map(pathlib.Path,sys.argv[1:4])
with olefile.OleFileIO(str(msi)) as o:
    n=[n for n in o.listdir(streams=True,storages=False) if decode(n[-1])=="Binary.GoogleChromeInstaller"]
    assert len(n)==1
    with o.openstream(n[0]) as f:data=f.read()
digest=hashlib.sha256(data).hexdigest()
assert digest==EXPECTED, f"Google installer changed: {digest}; re-inventory and explicitly repin before execution"
pe=pefile.PE(data=data,fast_load=True)
assert pe.FILE_HEADER.Machine==0x14c and pe.OPTIONAL_HEADER.Magic==0x10b
assert pe.OPTIONAL_HEADER.SizeOfImage==175292416 and pe.OPTIONAL_HEADER.AddressOfEntryPoint==0x249cc0
ranges=[(0,pe.OPTIONAL_HEADER.SizeOfHeaders)]
for s in pe.sections:
    name=s.Name.rstrip(b'\0')
    if name==b'.rsrc':continue
    if s.SizeOfRawData:ranges.append((s.PointerToRawData,s.SizeOfRawData))
ranges.sort()
assert all(0<=o<o+n<=len(data) for o,n in ranges)
assert all(a+n<=b for (a,n),(b,_) in zip(ranges,ranges[1:]))
assert sum(n for _,n in ranges)<8*1024*1024
buf=bytearray(b'H5CHENT1'+struct.pack('<II',len(data),len(ranges)))
for o,n in ranges:buf+=struct.pack('<II',o,n)+data[o:o+n]
out.write_bytes(buf)
report.write_text(json.dumps({"original_sha256":digest,"original_bytes":len(data),"image_bytes":pe.OPTIONAL_HEADER.SizeOfImage,"entry_rva":pe.OPTIONAL_HEADER.AddressOfEntryPoint,"packed_bytes":len(buf),"packed_sha256":hashlib.sha256(buf).hexdigest(),"ranges":ranges,"resource":"omitted; access faults, never zero synthesized","purpose":"raw entry diagnostic only, no Windows loader initialization or vendor installation"},indent=2))
print("Pinned genuine Chrome startup section bytes:",len(buf),"of",len(data),"SHA256",digest)

# Optional full PE image backing for a dedicated larger-memory VM.
if len(sys.argv)>4:
    full=pathlib.Path(sys.argv[4])
    full.write_bytes(b'H5CHENT1'+struct.pack('<IIII',len(data),1,0,len(data))+data)
    manifest=json.loads(report.read_text())
    manifest["full_pack_bytes"]=full.stat().st_size
    manifest["full_pack_sha256"]=hashlib.sha256(full.read_bytes()).hexdigest()
    report.write_text(json.dumps(manifest,indent=2))

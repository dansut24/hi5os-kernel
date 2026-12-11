#!/usr/bin/env python3
"""Package verified release XML files, and compare the guest staging log with the exact package."""
import hashlib, pathlib, struct, sys

def verify_guest(pack, log):
    payload=pathlib.Path(pack).read_bytes()
    assert payload[:4]==b"NPR1"
    count=struct.unpack_from("<I",payload,4)[0]
    pos=8
    expected=[]
    for _ in range(count):
        n,size=struct.unpack_from("<HI",payload,pos)
        pos+=6
        expected.append(payload[pos:pos+n].decode("ascii"))
        pos+=n+size
    assert pos==len(payload)
    lines=pathlib.Path(log).read_text(errors="replace").splitlines()
    prefix="H5K: NOTEPADPP_RESOURCE_STAGED|"
    observed=[line.split(prefix,1)[1].strip() for line in lines if prefix in line]
    assert sorted(observed)==sorted(expected), (expected,observed)
    print("NOTEPADPP_ALL_PACKAGED_RESOURCES_STAGED",count)

if len(sys.argv)==4 and sys.argv[1]=="--verify-guest":
    verify_guest(sys.argv[2],sys.argv[3])
    sys.exit(0)

exe=pathlib.Path(sys.argv[1])
out=pathlib.Path(sys.argv[2])
meta=pathlib.Path(sys.argv[3])
allowed={"config.model.xml","stylers.model.xml","langs.model.xml","shortcuts.xml","contextmenu.xml","toolbaricons.xml","nativelang.xml","config.xml","stylers.xml","langs.xml"}
files=[]
seen=set()
for p in sorted(exe.parent.iterdir()):
    if not p.is_file():
        continue
    print("NOTEPADPP_ARCHIVE_ROOT_FILE",p.name,p.stat().st_size)
    name=p.name.lower()
    if name not in allowed:
        continue
    assert name not in seen, ("duplicate case-insensitive resource",name)
    seen.add(name)
    data=p.read_bytes()
    assert 0<len(data)<=1024*1024, (name,len(data))
    files.append((name.encode("ascii"),data))
# The pinned minimalist archive is known to contain langs.model.xml.
# config.model.xml is not mandatory: do not invent files missing from the release.
assert b"langs.model.xml" in {n for n,_ in files}, "Original langs.model.xml missing"
assert 0<len(files)<=12
payload=b"NPR1"+struct.pack("<I",len(files))
for n,b in files:
    payload+=struct.pack("<HI",len(n),len(b))+n+b
    print("NOTEPADPP_RESOURCE_PACK_ENTRY",n.decode(),len(b),hashlib.sha256(b).hexdigest())
assert len(payload)<=2*1024*1024
out.write_bytes(payload)
meta.write_bytes(struct.pack("<I",len(payload))+hashlib.sha256(payload).digest())
print("NOTEPADPP_RESOURCE_PACK_COUNT",len(files))

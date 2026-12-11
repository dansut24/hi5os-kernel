#!/usr/bin/env python3
"""Package original root-level Notepad++ XML resources for private guest testing."""
import hashlib, pathlib, struct, sys
exe=pathlib.Path(sys.argv[1])
out=pathlib.Path(sys.argv[2])
meta=pathlib.Path(sys.argv[3])
allowed=("config.model.xml","stylers.model.xml","langs.model.xml","shortcuts.xml","contextMenu.xml","toolbarIcons.xml","nativeLang.xml","config.xml","stylers.xml","langs.xml")
files=[]
for name in allowed:
    p=exe.parent/name
    if not p.is_file():
        continue
    data=p.read_bytes()
    assert 0<len(data)<=1024*1024, (name,len(data))
    files.append((name.lower().encode("ascii"),data))
assert any(n==b"config.model.xml" for n,_ in files), "Original config.model.xml missing"
assert len(files)<=12
payload=b"NPR1"+struct.pack("<I",len(files))
for n,b in files:
    payload+=struct.pack("<HI",len(n),len(b))+n+b
    print("NOTEPADPP_RESOURCE_PACK_ENTRY",n.decode(),len(b),hashlib.sha256(b).hexdigest())
assert len(payload)<=2*1024*1024
out.write_bytes(payload)
meta.write_bytes(struct.pack("<I",len(payload))+hashlib.sha256(payload).digest())

#!/usr/bin/env python3
"""Independently verify all DIR64 patches and sampled relocated pages.
Also classify browser-local DLL imports against their actual export tables.
No executable mappings or runtime binding claimed."""
import collections,json,pathlib,struct,subprocess,sys,pefile
work,manifest,report=map(pathlib.Path,sys.argv[1:4])
root=pathlib.Path((work/"payload-root.txt").read_text())
inv=json.loads(manifest.read_text())
exe=work/"pe64-reloc-host"
subprocess.run(["rustc","+stable","--edition=2021","-O","scripts/pe64_reloc_host.rs","-o",str(exe)],check=True)
out={"relocations":{},"local_dependencies":{}}
def hash32(b):
    h=2166136261
    for x in b:h=((h^x)*16777619)&0xffffffff
    return f"{h:08x}"
for rel in (inv["launcher"],inv["core"]):
    p=root/rel
    native=subprocess.run([str(exe),str(p)],capture_output=True,text=True)
    print(native.stdout,native.stderr,flush=True)
    out["relocations"][rel]={"returncode":native.returncode,"native":native.stdout,"error":native.stderr}
    report.write_text(json.dumps(out,indent=2))
    assert native.returncode==0
    pe=pefile.PE(str(p),fast_load=True)
    pe.parse_data_directories(directories=[5])
    _,new,count,actual=native.stdout.splitlines()[0].split("|")
    new=int(new);delta=new-pe.OPTIONAL_HEADER.ImageBase
    patches={}
    for block in pe.DIRECTORY_ENTRY_BASERELOC:
        for e in block.entries:
            if e.type==0:continue
            assert e.type==10 and e.rva not in patches
            data=pe.get_data(e.rva,8);assert len(data)==8
            patches[e.rva]=(int.from_bytes(data,"little")+delta)&((1<<64)-1)
    h=2166136261
    for r,v in sorted(patches.items()):
        for b in struct.pack("<IQ",r,v):h=((h^b)*1099511628211)&((1<<64)-1)
    assert len(patches)==int(count) and f"{h:016x}"==actual,(rel,count,len(patches),actual,f"{h:016x}")
    sampled=0
    for l in native.stdout.splitlines()[1:]:
        _,r,access,got=l.split("|");r=int(r)
        s=next(s for s in pe.sections if s.VirtualAddress<=r<s.VirtualAddress+max(s.Misc_VirtualSize,s.SizeOfRawData))
        d=r-s.VirtualAddress;n=min(max(s.SizeOfRawData-d,0),4096)
        b=bytearray(pe.get_data(r,n).ljust(4096,b"\0") if n else b"\0"*4096)
        expected_access="ReadWrite" if s.Characteristics&0x80000000 else "ReadExecute" if s.Characteristics&0x20000000 else "Read"
        for target,value in patches.items():
            lo=max(r,target);hi=min(r+4096,target+8)
            if lo<hi:b[lo-r:hi-r]=value.to_bytes(8,"little")[lo-target:hi-target]
        assert access==expected_access and hash32(b)==got,(rel,r)
        sampled+=1
    out["relocations"][rel].update({"verified_dir64_count":len(patches),"sampled_relocated_pages":sampled,"new_base":new,"exact_match":True})
    pe.close()
    report.write_text(json.dumps(out,indent=2))
    print("PE64_DIR64_RELOCATIONS_OK",rel,len(patches),"patches",sampled,"pages")
# Actual export inventory for application-local libraries. System APIs are
# left to Hi5Compat, not magically resolved by presence of a DLL name.
local=collections.defaultdict(list)
for rel,m in inv["modules"].items():
    if m["machine"]=="0x8664" and rel.lower().endswith(".dll"):
        local[pathlib.PurePosixPath(rel).name.lower()].append(rel)
exports={}
for rel,m in inv["modules"].items():
    if m["machine"]!="0x8664":continue
    rows=[]
    for imp in m["imports"]:
        dll=imp["dll"]
        if dll not in local:continue
        candidates=local[dll]
        assert len(candidates)==1,(dll,candidates)
        target=candidates[0]
        if target not in exports:
            p=pefile.PE(str(root/target),fast_load=True)
            p.parse_data_directories(directories=[0])
            table={}
            for s in getattr(getattr(p,"DIRECTORY_ENTRY_EXPORT",None),"symbols",[]):
                v={"rva":s.address,"forwarder":s.forwarder.decode("ascii") if s.forwarder else None}
                table[f"#{s.ordinal}"]=v
                if s.name:table[s.name.decode("ascii")]=v
            exports[target]=table;p.close()
        exp=exports[target].get(imp["symbol"])
        rows.append({**imp,"target":target,"export":exp})
    if rows:
        out["local_dependencies"][rel]=rows
        print("PE64_LOCAL_EXPORT_INVENTORY",rel,len(rows),"local imports",sum(x["export"] is not None for x in rows),"export matches")
report.write_text(json.dumps(out,indent=2))
print("CHROME_DIRECT_RELOCATION_PREFLIGHT_OK")

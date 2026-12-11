#!/usr/bin/env python3
"""Compare bounded file-backed PE64 page staging to independent PE parser."""
import json,pathlib,subprocess,sys,pefile
work, manifest, report=map(pathlib.Path,sys.argv[1:4])
root=pathlib.Path((work/"payload-root.txt").read_text())
inv=json.loads(manifest.read_text())
exe=work/"pe64-pages-host"
subprocess.run(["rustc","+stable","--edition=2021","-O","scripts/pe64_pages_host.rs","-o",str(exe)],check=True)
results={}
for rel in (inv["launcher"],inv["core"]):
    m=inv["modules"][rel];p=root/rel
    pe=pefile.PE(str(p),fast_load=True)
    actual=subprocess.run([str(exe),str(p)],text=True,capture_output=True)
    print(actual.stdout,actual.stderr,flush=True)
    results[rel]={"returncode":actual.returncode,"output":actual.stdout,"error":actual.stderr}
    report.write_text(json.dumps(results,indent=2))
    assert actual.returncode==0,rel
    def hashpage(b):
        h=2166136261
        for x in b:h=((h^x)*16777619)&0xffffffff
        return f"{h:08x}"
    expected={}
    hs=pe.OPTIONAL_HEADER.SizeOfHeaders
    with p.open("rb") as f:
        expected[0]=("Read",hashpage(f.read(min(hs,4096)).ljust(4096,b"\0")))
        for s in pe.sections:
            if not s.Characteristics&0x40000000:continue
            last=(max(s.Misc_VirtualSize,s.SizeOfRawData)-1)//4096
            indices={0,last//2,last}
            entry=pe.OPTIONAL_HEADER.AddressOfEntryPoint
            if s.VirtualAddress<=entry<s.VirtualAddress+max(s.Misc_VirtualSize,s.SizeOfRawData):indices.add((entry-s.VirtualAddress)//4096)
            for i in indices:
                delta=i*4096
                n=min(max(s.SizeOfRawData-delta,0),4096)
                f.seek(s.PointerToRawData+delta)
                data=f.read(n);assert len(data)==n
                access="ReadWrite" if s.Characteristics&0x80000000 else "ReadExecute" if s.Characteristics&0x20000000 else "Read"
                expected[s.VirtualAddress+delta]=(access,hashpage(data.ljust(4096,b"\0")))
    pages={}
    for l in actual.stdout.splitlines():
        fields=l.split("|")
        if fields[0]=="PLAN":
            _,size,base,entry,dll=fields
            assert int(size)==m["image_bytes"] and int(base)==int(m["preferred_base"],16) and int(entry)==m["entry_rva"]
            assert (dll=="true")==bool(pe.FILE_HEADER.Characteristics&0x2000)
        elif fields[0]=="PAGE":
            _,r,a,h=fields;assert int(r) not in pages;pages[int(r)]=(a,h)
        elif fields[0]=="READ":_,total,largest=fields
    assert pages==expected,(rel,pages.keys(),expected.keys())
    assert int(total)<256*1024 and int(largest)<16384
    results[rel].update({"image_bytes":m["image_bytes"],"sampled_pages":len(pages),"read_bytes":int(total),"largest_read":int(largest),"exact_page_match":True})
    report.write_text(json.dumps(results,indent=2))
    print("PE64_FILE_BACKED_PAGES_OK",rel,m["image_bytes"],"virtual bytes",total,"file bytes read",len(pages),"pages")
    pe.close()

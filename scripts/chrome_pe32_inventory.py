"""Read-only inventory of the genuine embedded installer and DLL. No execution."""
import hashlib,json,pathlib,sys,olefile,pefile
msi=pathlib.Path(sys.argv[1]);output=pathlib.Path(sys.argv[2])
alphabet="0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz._"
def decode(s):
    result=""
    for c in s:
        v=ord(c)
        if 0x3800<=v<0x4800:result+=alphabet[(v-0x3800)&63]+alphabet[(v-0x3800)>>6]
        elif 0x4800<=v<0x4840:result+=alphabet[v-0x4800]
        else:result+=c
    return result
def import_identity(i):
    # pefile may populate .name from its ordinal lookup database even when the
    # original thunk encodes an ordinal. Preserve the on-disk identity.
    if i.import_by_ordinal:
        assert i.ordinal is not None and 0 <= i.ordinal <= 65535
        return f"#{i.ordinal}"
    assert i.name is not None
    return i.name.decode("ascii")
wanted={"Binary.GoogleChromeInstaller","Binary.MsiInstallerCustomActionDll"}
inventory={}
with olefile.OleFileIO(str(msi)) as o:
    for n in o.listdir(streams=True,storages=False):
        name=decode(n[-1])
        if name not in wanted:continue
        with o.openstream(n) as f:data=f.read()
        assert len(data)==o.get_size(n)
        pe=pefile.PE(data=data,fast_load=True)
        assert pe.FILE_HEADER.Machine==0x14c and pe.OPTIONAL_HEADER.Magic==0x10b
        pe.parse_data_directories(directories=[1,5,9,10,13])
        imports={}
        for attr in ("DIRECTORY_ENTRY_IMPORT","DIRECTORY_ENTRY_DELAY_IMPORT"):
            imports[attr]=[{"dll":d.dll.decode("ascii",errors="replace"),"symbols":[import_identity(i) for i in d.imports]} for d in getattr(pe,attr,[])]
        inventory[name]={"bytes":len(data),"sha256":hashlib.sha256(data).hexdigest(),"machine":hex(pe.FILE_HEADER.Machine),"image_bytes":pe.OPTIONAL_HEADER.SizeOfImage,"image_base":hex(pe.OPTIONAL_HEADER.ImageBase),"entry_rva":hex(pe.OPTIONAL_HEADER.AddressOfEntryPoint),"sections":[{"name":s.Name.rstrip(b"\0").decode("ascii",errors="replace"),"rva":hex(s.VirtualAddress),"virtual_bytes":s.Misc_VirtualSize,"raw_bytes":s.SizeOfRawData,"flags":hex(s.Characteristics)} for s in pe.sections],"directories":{d.name:{"rva":hex(d.VirtualAddress),"size":d.Size} for d in pe.OPTIONAL_HEADER.DATA_DIRECTORY if d.VirtualAddress or d.Size},"imports":imports}
        def page_hash(data):
            h=2166136261
            for b in data:h=((h^b)*16777619)&0xffffffff
            return f"{h:08x}"
        pages={}
        headers=pe.OPTIONAL_HEADER.SizeOfHeaders
        pages["0"]=["Read",page_hash(data[:min(headers,4096)].ljust(4096,b"\0"))]
        for sec in pe.sections:
            if not sec.Characteristics&0x40000000:continue
            last=(max(sec.Misc_VirtualSize,sec.SizeOfRawData)-1)//4096
            access="ReadWrite" if sec.Characteristics&0x80000000 else "ReadExecute" if sec.Characteristics&0x20000000 else "Read"
            for k in {0,last//2,last}:
                delta=k*4096
                n=min(max(sec.SizeOfRawData-delta,0),4096)
                off=sec.PointerToRawData+delta
                pages[str(sec.VirtualAddress+delta)]=[access,page_hash(data[off:off+n].ljust(4096,b"\0"))]
        inventory[name]["page_samples"]=pages
        print(name,"PE32",len(data),"bytes; image",pe.OPTIONAL_HEADER.SizeOfImage,"bytes; imports",sum(len(d["symbols"]) for a in imports.values() for d in a))
        pe.close()
assert set(inventory)==wanted
output.write_text(json.dumps(inventory,indent=2))
print("PASS: genuine Chrome PE32 import, image and directory inventory; no execution")

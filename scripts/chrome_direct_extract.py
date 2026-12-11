#!/usr/bin/env python3
"""Extract full Chrome payload from the pinned MSI without executing Windows code.
Only metadata and hashes are published. The vendor files stay in runner scratch."""
import collections, hashlib, json, pathlib, re, shutil, subprocess, sys
import olefile, pefile

msi, work, report = map(pathlib.Path, sys.argv[1:4])
PIN = "cf56f362007a61886934db6569d3b96b20a8147256dad5c8d79cadd77b621f0f"
MAGIC = b"\x37\x7a\xbc\xaf\x27\x1c"
work.mkdir(parents=True, exist_ok=False)
report.parent.mkdir(parents=True, exist_ok=True)
alphabet = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz._"
def decode(s):
    out = ""
    for c in s:
        v = ord(c)
        if 0x3800 <= v < 0x4800: out += alphabet[(v-0x3800)&63]+alphabet[(v-0x3800)>>6]
        elif 0x4800 <= v < 0x4840: out += alphabet[v-0x4800]
        else: out += c
    return out

def digest(p):
    with p.open("rb") as f: return hashlib.file_digest(f, "sha256").hexdigest()

with olefile.OleFileIO(str(msi)) as o:
    names = [n for n in o.listdir(streams=True, storages=False) if decode(n[-1]) == "Binary.GoogleChromeInstaller"]
    assert len(names) == 1
    with o.openstream(names[0]) as f: data = f.read()
assert hashlib.sha256(data).hexdigest() == PIN, "Vendor installer changed; explicit repin required"
pe = pefile.PE(data=data, fast_load=True)
pe.parse_data_directories(directories=[2])
resources = []
archives = []
for typ in pe.DIRECTORY_ENTRY_RESOURCE.entries:
    t = str(typ.name) if typ.name is not None else str(typ.id)
    for name in typ.directory.entries:
        n = str(name.name) if name.name is not None else str(name.id)
        for lang in name.directory.entries:
            s = lang.data.struct
            b = pe.get_data(s.OffsetToData, s.Size)
            assert len(b) == s.Size
            row={"type":t,"name":n,"language":lang.id,"bytes":len(b),"sha256":hashlib.sha256(b).hexdigest(),"header_hex":b[:32].hex()}
            resources.append(row)
            if len(b)>=32*1024*1024:
                print("Large PE resource:",json.dumps(row),flush=True)
                # Accept an intact large 7z stream even when resource names differ
                # from upstream Chromium. Verify the 7z start header, range and CRC.
                import struct,zlib
                at=b.find(MAGIC,0,4096)
                if at>=0 and len(b)-at>=32:
                    head=b[at:at+32]
                    crc,off,length,nextcrc=struct.unpack_from("<IQQI",head,8)
                    end=at+32+off+length
                    if zlib.crc32(head[12:32])==crc and end<=len(b) and zlib.crc32(b[at+32+off:end])==nextcrc:
                        archives.append((n,b[at:end]))
                        row["archive_offset"]=at
                        row["archive_bytes"]=end-at
report.write_text(json.dumps({"installer_sha256":PIN,"resources":resources,"mode":"resource discovery; extraction not yet qualified"},indent=2))
assert len(archives) == 1, f"Expected one full Chrome archive, found {[n for n,_ in archives]}; resource metadata saved"
archive = work / "outer.7z"
archive.write_bytes(archives[0][1])
pe.close()
del pe, data, archives, b

def run7(*args):
    return subprocess.run(["7z", *map(str,args)], check=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=240).stdout

def extract(src, dst):
    # Fail closed on unsafe member names, links, excessive expansion and encryption.
    listing = run7("l","-slt","-ba",src)
    members = []
    size = 0
    for rec in re.split(r"\r?\n\r?\n", listing.strip()):
        fields = dict(line.split(" = ",1) for line in rec.splitlines() if " = " in line)
        if "Path" not in fields: continue
        name = fields["Path"].replace("\\","/")
        parts = name.split("/")
        assert name and all(x not in {"",".",".."} and ":" not in x and not any(ord(c)<32 for c in x) for x in parts), name
        assert not fields.get("Symbolic Link") and not fields.get("Hard Link") and fields.get("Encrypted","-") == "-", fields
        assert not fields.get("Attributes","").startswith("l"), fields
        size += int(fields.get("Size","0"))
        members.append(name)
    assert members and len(members) <= 20000 and size <= 2*1024**3, (len(members),size)
    assert len({n.casefold() for n in members}) == len(members), "Case-insensitive member collision"
    run7("t",src)
    dst.mkdir()
    run7("x","-y",f"-o{dst}",src)
    files = []
    for p in dst.rglob("*"):
        assert not p.is_symlink() and p.resolve().is_relative_to(dst.resolve()), p
        if p.is_file(): files.append(p)
    assert files and sum(p.stat().st_size for p in files) <= 2*1024**3
    return files

# Current updater packages can contain an intermediate updater.7z and
# bin/Offline/{GUID}/{app_id}/installer.exe. Never execute that installer.
# Extract only archives obtained from the original hash-pinned MSI.
import struct, zlib
def verified_7z(b):
    at=b.find(MAGIC,0,4096)
    if at<0 or len(b)-at<32: return None
    crc,off,length,nextcrc=struct.unpack_from("<IQQI",b,at+8)
    end=at+32+off+length
    if end>len(b) or zlib.crc32(b[at+12:at+32])!=crc: return None
    if zlib.crc32(b[at+32+off:end])!=nextcrc: return None
    return b[at:end]

layers=[]
def snapshot(root,files,source):
    row={"source":source,"files":[{"path":p.relative_to(root).as_posix(),"bytes":p.stat().st_size} for p in sorted(files)]}
    layers.append(row)
    print("ARCHIVE_LAYER",json.dumps(row),flush=True)
    report.write_text(json.dumps({"installer_sha256":PIN,"resources":resources,"layers":layers,"mode":"nested extraction in progress; not installed"},indent=2))

root=work/"outer"
files=extract(archive,root)
snapshot(root,files,"UPDATER.PACKED.7Z")
for depth in range(1,6):
    if any(p.name.lower()=="chrome.exe" for p in files) and any(p.name.lower()=="chrome.dll" for p in files):
        break
    # The updater archive and browser archive are separate nested stages.
    nested=[p for p in files if p.name.lower() in {"updater.7z","chrome.7z","chrome.packed.7z"} and p.stat().st_size>=32*1024*1024]
    offline=[p for p in files if p.suffix.lower()==".exe" and "offline" in [x.lower() for x in p.relative_to(root).parts] and p.stat().st_size>=32*1024*1024]
    assert len(nested)+len(offline)==1, f"Ambiguous or absent next archive/installer: {nested}, {offline}; layer manifest saved"
    if nested:
        source=nested[0].relative_to(root).as_posix()
        payload=verified_7z(nested[0].read_bytes())
        assert payload is not None, "Nested archive header/CRC invalid"
    else:
        p=offline[0]
        source=p.relative_to(root).as_posix()
        print("OFFLINE_INSTALLER",source,p.stat().st_size,digest(p),flush=True)
        inner=pefile.PE(str(p),fast_load=True)
        inner.parse_data_directories(directories=[2])
        candidates=[]
        for typ in inner.DIRECTORY_ENTRY_RESOURCE.entries:
            t=str(typ.name) if typ.name is not None else str(typ.id)
            for name in typ.directory.entries:
                n=str(name.name) if name.name is not None else str(name.id)
                for lang in name.directory.entries:
                    ds=lang.data.struct
                    if ds.Size<32*1024*1024: continue
                    b=inner.get_data(ds.OffsetToData,ds.Size)
                    assert len(b)==ds.Size
                    row={"parent":source,"type":t,"name":n,"bytes":len(b),"sha256":hashlib.sha256(b).hexdigest(),"header_hex":b[:32].hex()}
                    resources.append(row)
                    print("OFFLINE_PE_RESOURCE",json.dumps(row),flush=True)
                    v=verified_7z(b)
                    if v is not None:candidates.append((n,v))
        inner.close()
        report.write_text(json.dumps({"installer_sha256":PIN,"resources":resources,"layers":layers,"mode":"offline installer resource discovery"},indent=2))
        assert len(candidates)==1, f"Expected one complete offline archive, found {[n for n,_ in candidates]}"
        n,payload=candidates[0]
        source += "::"+n
        del candidates
    archive=work/f"layer-{depth}.7z"
    archive.write_bytes(payload)
    del payload
    root=work/f"layer-{depth}"
    files=extract(archive,root)
    snapshot(root,files,source)
else:
    assert any(p.name.lower()=="chrome.exe" for p in files) and any(p.name.lower()=="chrome.dll" for p in files), "Nested extraction depth exhausted"

launchers = [p for p in files if p.name.lower()=="chrome.exe"]
cores = [p for p in files if p.name.lower()=="chrome.dll"]
assert len(launchers)==len(cores)==1, "Expected complete browser executable and core DLL"
assert any(p.name.lower()=="icudtl.dat" for p in files), "Incomplete browser data"
manifest = []
modules = {}
for p in sorted(files):
    rel=p.relative_to(root).as_posix()
    item={"path":rel,"bytes":p.stat().st_size,"sha256":digest(p)}
    manifest.append(item)
    if p.suffix.lower() not in {".exe",".dll"}: continue
    m=pefile.PE(str(p),fast_load=True)
    m.parse_data_directories(directories=[0,1,5,9,10,13])
    def sym(i): return f"#{i.ordinal}" if i.import_by_ordinal else i.name.decode("ascii")
    deps=[]
    for attr,delay in [("DIRECTORY_ENTRY_IMPORT",False),("DIRECTORY_ENTRY_DELAY_IMPORT",True)]:
        for d in getattr(m,attr,[]):
            for i in d.imports:
                deps.append({"dll":d.dll.decode("ascii").lower(),"symbol":sym(i),"delay":delay,"iat_rva":i.address-m.OPTIONAL_HEADER.ImageBase})
    modules[rel]={**item,"machine":hex(m.FILE_HEADER.Machine),"magic":hex(m.OPTIONAL_HEADER.Magic),
       "image_bytes":m.OPTIONAL_HEADER.SizeOfImage,"entry_rva":m.OPTIONAL_HEADER.AddressOfEntryPoint,
       "preferred_base":hex(m.OPTIONAL_HEADER.ImageBase),"subsystem":m.OPTIONAL_HEADER.Subsystem,
       "directories":{d.name:{"rva":d.VirtualAddress,"bytes":d.Size} for d in m.OPTIONAL_HEADER.DATA_DIRECTORY if d.VirtualAddress or d.Size},
       "sections":[{"name":s.Name.rstrip(b"\0").decode("ascii","replace"),"rva":s.VirtualAddress,"virtual_bytes":s.Misc_VirtualSize,"raw_bytes":s.SizeOfRawData,"flags":hex(s.Characteristics)} for s in m.sections],
       "imports":deps}
    m.close()
for p in (launchers[0],cores[0]):
    assert modules[p.relative_to(root).as_posix()]["machine"]=="0x8664", "Expected x64 Chrome payload"
out={"installer_sha256":PIN,"msi_sha256":digest(msi),"resources":resources,"layers":layers,"files":manifest,
     "modules":modules,"launcher":launchers[0].relative_to(root).as_posix(),"core":cores[0].relative_to(root).as_posix(),
     "total_bytes":sum(i["bytes"] for i in manifest),"mode":"extraction and inspection only; not installed or executed"}
report.write_text(json.dumps(out,indent=2))
(work/"payload-root.txt").write_text(str(root.resolve()))
print("CHROME_DIRECT_EXTRACT_OK",len(files),"files",out["total_bytes"],"bytes")
for rel in (out["launcher"],out["core"]):
    m=modules[rel]
    print(rel,m["machine"],"image bytes",m["image_bytes"],"imports",len(m["imports"]),m["sha256"])

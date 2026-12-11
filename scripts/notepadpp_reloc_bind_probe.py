#!/usr/bin/env python3
"""Validate the genuine editor's DIR64 relocations and synthetic IAT patches.
Host-only: synthetic addresses are never called; recognition is not semantics."""
import collections, json, pathlib, struct, subprocess, sys, tempfile
import pefile

root, inventory, output = map(pathlib.Path, sys.argv[1:4])
repo = pathlib.Path(__file__).resolve().parents[1]
report = json.loads(inventory.read_text())
primary, meta = next((k,v) for k,v in report["modules"].items()
                     if pathlib.PurePosixPath(k).name.lower()=="notepad++.exe")
p = root / primary
assert meta["exact_native_import_match"] and meta["total_imports"] == 633
assert meta["native_page_preflight"]["returncode"] == 0
out = {"scope":"Host relocation and synthetic import binding; no guest execution",
       "module":primary, "sha256":meta["sha256"]}
output.write_text(json.dumps(out,indent=2))
pe=pefile.PE(str(p),fast_load=True)
pe.parse_data_directories(directories=[5])
def h32(b):
    h=2166136261
    for x in b: h=((h^x)*16777619)&0xffffffff
    return f"{h:08x}"
with tempfile.TemporaryDirectory() as td:
    tmp=pathlib.Path(td)
    exe=tmp/"reloc"
    subprocess.run(["rustc","+stable","--edition=2021","-O",
                    str(repo/"scripts/pe64_reloc_host.rs"),"-o",str(exe)],check=True)
    result=subprocess.run([str(exe),str(p)],capture_output=True,text=True,timeout=90)
    out["reloc_native"]={"returncode":result.returncode,"stdout":result.stdout,"stderr":result.stderr}
    output.write_text(json.dumps(out,indent=2))
    result.check_returncode()
    _,base,count,digest=result.stdout.splitlines()[0].split("|")
    base=int(base)
    delta=base-pe.OPTIONAL_HEADER.ImageBase
    patches={}
    for block in pe.DIRECTORY_ENTRY_BASERELOC:
        for e in block.entries:
            if e.type==0:continue
            assert e.type==10 and e.rva not in patches
            raw=pe.get_data(e.rva,8);assert len(raw)==8
            patches[e.rva]=(int.from_bytes(raw,"little")+delta)&((1<<64)-1)
    digest_expected=2166136261
    for r,v in sorted(patches.items()):
        for b in struct.pack("<IQ",r,v):
            digest_expected=((digest_expected^b)*1099511628211)&((1<<64)-1)
    assert len(patches)==int(count) and f"{digest_expected:016x}"==digest
    def section_at(r):
        return next(s for s in pe.sections if s.VirtualAddress<=r<s.VirtualAddress+max(s.Misc_VirtualSize,s.SizeOfRawData))
    def expected_page(r, replacements):
        s=section_at(r);d=r-s.VirtualAddress
        n=min(max(s.SizeOfRawData-d,0),4096)
        b=bytearray(pe.get_data(r,n).ljust(4096,b"\0") if n else b"\0"*4096)
        access="ReadWrite" if s.Characteristics&0x80000000 else "ReadExecute" if s.Characteristics&0x20000000 else "Read"
        for target,value in replacements.items():
            lo=max(r,target);hi=min(r+4096,target+8)
            if lo<hi:b[lo-r:hi-r]=value.to_bytes(8,"little")[lo-target:hi-target]
        return access,h32(b)
    samples=0
    for line in result.stdout.splitlines()[1:]:
        _,r,access,got=line.split("|")
        assert (access,got)==expected_page(int(r),patches),line
        samples+=1
    out.update({"relocations_verified":len(patches),"relocation_pages_verified":samples,"new_base":base})
    slots={}
    for i,row in enumerate(meta["imports"]):
        r=row["iat_rva"]
        assert r%8==0 and r not in slots
        s=section_at(r)
        assert s.Characteristics&0x40000000 and not s.Characteristics&0x20000000
        assert r+8<=s.VirtualAddress+s.SizeOfRawData
        slots[r]=0x50000000+i*16
    assert len(slots)==633
    values=tmp/"slots.txt"
    values.write_text("".join(f"{r} {v}\n" for r,v in sorted(slots.items())))
    harness=tmp/"bind.rs"
    harness.write_text("#[path="+json.dumps(str(repo/"src/pe64_pages.rs"))+"] mod pages;\n"+r'''
extern crate alloc;
use std::{fs,io::{Read,Seek,SeekFrom}};
fn main(){
    let a:Vec<String>=std::env::args().collect();
    let mut f=fs::File::open(&a[1]).unwrap();let len=f.metadata().unwrap().len();
    let mut read=|off:u64,b:&mut[u8]|->Result<(),&'static str>{
        f.seek(SeekFrom::Start(off)).map_err(|_|"seek")?;
        f.read_exact(b).map_err(|_|"read")
    };
    let plan=pages::Plan::open(len,&mut read).unwrap();
    let mut reloc=plan.relocations(plan.base+0x20000000,&mut read).unwrap();
    let slots:Vec<pages::Patch>=fs::read_to_string(&a[2]).unwrap().lines().map(|l|{
        let (r,v)=l.split_once(' ').unwrap();
        pages::Patch{rva:r.parse().unwrap(),value:v.parse().unwrap()}
    }).collect();
    reloc.retain(|p|slots.binary_search_by_key(&p.rva,|s|s.rva).is_err());
    let patches=plan.merge_patches(reloc,&slots).unwrap();
    let mut pg:Vec<u32>=slots.iter().map(|p|p.rva&!4095).collect();pg.sort_unstable();pg.dedup();
    for r in pg{
        let mut b=[0u8;4096];
        let access=plan.relocated_page(r,&mut b,&patches,&mut read).unwrap();
        for p in slots.iter().filter(|p|p.rva&!4095==r){
            let off=(p.rva-r)as usize;
            assert_eq!(u64::from_le_bytes(b[off..off+8].try_into().unwrap()),p.value);
        }
        let h=b.iter().fold(2166136261u32,|h,x|(h^*x as u32).wrapping_mul(16777619));
        println!("IATPAGE|{}|{:?}|{:08x}",r,access,h);
    }
    println!("IAT_SLOTS|{}",slots.len());
}
''')
    bind=tmp/"bind"
    subprocess.run(["rustc","+stable","--edition=2021","-O",str(harness),"-o",str(bind)],check=True)
    result=subprocess.run([str(bind),str(p),str(values)],capture_output=True,text=True,timeout=90)
    out["bind_native"]={"returncode":result.returncode,"stdout":result.stdout,"stderr":result.stderr}
    output.write_text(json.dumps(out,indent=2))
    result.check_returncode()
    merged={**patches,**slots}
    verified=set()
    for line in result.stdout.splitlines():
        if line.startswith("IATPAGE|"):
            _,r,access,got=line.split("|");r=int(r)
            assert (access,got)==expected_page(r,merged),line
            verified.add(r)
    assert verified=={r&~4095 for r in slots}
    assert "IAT_SLOTS|633" in result.stdout.splitlines()
    out.update({"iat_slots_verified":len(slots),"iat_pages_verified":len(verified),"exact_match":True})
    output.write_text(json.dumps(out,indent=2)+"\n")
    print("NOTEPADPP_DIR64_AND_SYNTHETIC_IAT_OK",len(patches),len(slots),len(verified))
pe.close()

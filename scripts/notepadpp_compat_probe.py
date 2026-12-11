#!/usr/bin/env python3
"""Inventory genuine Windows PE binaries with the production Hi5Compat parsers.
No Windows binary is executed on the CI host. Resolver recognition is not proof
of API semantics; the two runtime adapters are reported separately.
"""
import collections, hashlib, json, pathlib, subprocess, sys, tempfile
import pefile

root, output = map(pathlib.Path, sys.argv[1:3])
repo = pathlib.Path(__file__).resolve().parents[1]
src = repo / "src"
trial = (src / "trial.rs").read_text()
registry = (src / "live_registry.rs").read_text()
compat = (src / "compat.rs").read_text().split("// Only the CI-built, image-embedded program",1)[0]
imports = (src / "imports.rs").read_text().split("pub fn log(",1)[0].replace("use crate::{compat,serial};","use crate::compat;")
def line(s,prefix):
    return next(x for x in s.splitlines() if x.startswith(prefix))
def function(s,name):
    start=s.index("fn "+name+"(")
    start=s.rfind("\n",0,start)+1
    first=s.index("{",start);end=first+1;depth=1
    while depth:
        depth+=(s[end]=="{")-(s[end]=="}");end+=1
    return s[start:end]
direct=line(trial,"const DIRECT_NAMES:")+"\n"+function(trial,"direct_api")
legacy=trial[trial.index("pub fn known_system_api("):trial.index("unsafe fn init_env()")]
harness="mod compat {\n"+compat+"\n}\nmod imports {\n"+imports+"\n}\nmod live_registry {\n"+line(registry,"pub const OPS:")+"\n"+line(registry,"pub fn operation(")+"\n}\n"+legacy+"\n"+direct+r"""
fn main(){
    let path=std::env::args().nth(1).unwrap();
    let b=std::fs::read(path).unwrap();
    let class=compat::classify(&b);
    println!("CLASS|{:?}",class);
    if class!=compat::Kind::Pe64{return;}
    let mut emit=|d:&str,s:imports::Symbol<'_>,slot:u32,delay:bool|{
        let gui=known_system_api(d,match &s{imports::Symbol::Name(n)=>imports::Symbol::Name(n),imports::Symbol::Ordinal(n)=>imports::Symbol::Ordinal(*n)});
        let name=match s{imports::Symbol::Name(n)=>n.to_owned(),imports::Symbol::Ordinal(n)=>format!("#{}",n)};
        println!("IMPORT|{}|{}|{}|{}|{}|{}",d.to_ascii_lowercase(),name,slot,delay,direct_api(d,&name).is_some(),gui);
    };
    match imports::inspect_slots(&b,|d,s,slot|emit(d,s,slot,false)){
        Ok(_)=>println!("NORMAL|OK"),Err(e)=>{println!("NORMAL|{}",e);return;}
    }
    match imports::delay_slots(&b,|d,s,slot|emit(d,s,slot,true)){
        Ok(_)=>println!("DELAY|OK"),Err(e)=>println!("DELAY|{}",e)
    }
}
"""
targets=sorted(p for p in root.rglob("*") if p.is_file() and p.suffix.lower() in (".exe",".dll"))
primary=[p for p in targets if p.name.lower()=="notepad++.exe"]
assert len(primary)==1, "Expected exactly one genuine editor"
report={"mode":"host import and bounded PE page preflight only; no guest launch",
        "release":"8.9.9.1 minimalist x64","modules":{}}
with tempfile.TemporaryDirectory() as tmp:
    tmp=pathlib.Path(tmp)
    rs=tmp/"probe.rs";rs.write_text(harness)
    exe=tmp/"probe"
    subprocess.run(["rustc","+stable","--edition=2021","-O",str(rs),"-o",str(exe)],check=True)
    page_exe=tmp/"pages"
    subprocess.run(["rustc","+stable","--edition=2021","-O",str(repo/"scripts/pe64_pages_host.rs"),"-o",str(page_exe)],check=True)
    for p in targets:
        pe=pefile.PE(str(p),fast_load=True)
        rel=p.relative_to(root).as_posix()
        meta={"sha256":hashlib.sha256(p.read_bytes()).hexdigest(),"file_bytes":p.stat().st_size,
              "machine":hex(pe.FILE_HEADER.Machine),"image_bytes":pe.OPTIONAL_HEADER.SizeOfImage,
              "entry_rva":pe.OPTIONAL_HEADER.AddressOfEntryPoint,"preferred_base":hex(pe.OPTIONAL_HEADER.ImageBase)}
        if pe.FILE_HEADER.Machine!=0x8664:
            report["modules"][rel]=meta
            continue
        pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"],pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT"]])
        expected=collections.Counter()
        for attr,delay in (("DIRECTORY_ENTRY_IMPORT",False),("DIRECTORY_ENTRY_DELAY_IMPORT",True)):
            for dll in getattr(pe,attr,[]):
                for imp in dll.imports:
                    # pefile may annotate ordinal imports with a known export name.
                    # Compare the encoded PE identity, not its optional annotation.
                    if imp.import_by_ordinal:
                        assert imp.ordinal is not None, "Ordinal import missing ordinal"
                        name="#"+str(imp.ordinal)
                    else:
                        assert imp.name is not None, "Named import missing name"
                        name=imp.name.decode("ascii")
                    expected[(dll.dll.decode("ascii").lower(),name,imp.address-pe.OPTIONAL_HEADER.ImageBase,delay)]+=1
        result=subprocess.run([str(exe),str(p)],text=True,capture_output=True,check=True,timeout=90)
        actual=collections.Counter()
        families={};missing=[];records=[]
        for l in result.stdout.splitlines():
            if not l.startswith("IMPORT|"):continue
            _,d,n,slot,delay,direct_ok,gui_ok=l.split("|")
            key=(d,n,int(slot),delay=="true");actual[key]+=1
            stats=families.setdefault(d,{"slots":0,"direct_recognized":0,"legacy_gui_recognized":0,"neither":0})
            stats["slots"]+=1;stats["direct_recognized"]+=direct_ok=="true";stats["legacy_gui_recognized"]+=gui_ok=="true"
            item={"dll":d,"symbol":n,"iat_rva":int(slot),"delay":delay=="true","direct_recognized":direct_ok=="true","legacy_gui_recognized":gui_ok=="true"}
            records.append(item)
            if direct_ok!="true" and gui_ok!="true":stats["neither"]+=1;missing.append(item)
        complete="CLASS|Pe64" in result.stdout and "NORMAL|OK" in result.stdout and "DELAY|OK" in result.stdout and actual==expected
        meta.update({"total_imports":sum(expected.values()),"exact_native_import_match":complete,"families":dict(sorted(families.items())),
                     "imports":records,"missing_in_both":missing,
                     "unparsed":[{"dll":d,"symbol":n,"iat_rva":r,"delay":dl,"count":c} for (d,n,r,dl),c in (expected-actual).items()],
                     "unexpected_native":[{"dll":d,"symbol":n,"iat_rva":r,"delay":dl,"count":c} for (d,n,r,dl),c in (actual-expected).items()],
                     "native_parser_output":result.stdout.splitlines()[:1]+[l for l in result.stdout.splitlines() if l.startswith(("NORMAL|","DELAY|"))]})
        if p==primary[0]:
            page=subprocess.run([str(page_exe),str(p)],text=True,capture_output=True,timeout=90)
            meta["native_page_preflight"]={"returncode":page.returncode,"stdout":page.stdout,"stderr":page.stderr}
            if page.returncode==0:
                plan=next(l.split("|") for l in page.stdout.splitlines() if l.startswith("PLAN|"))
                assert int(plan[1])==meta["image_bytes"] and int(plan[2])==int(meta["preferred_base"],16) and int(plan[3])==meta["entry_rva"] and plan[4]=="false"
        report["modules"][rel]=meta
        output.write_text(json.dumps(report,indent=2)+"\n")
        print(rel,meta["total_imports"],"native match",complete,"unrecognized both",len(missing),flush=True)
        if not complete:
            print("Parser status:",meta["native_parser_output"],"expected-only:",meta["unparsed"][:10],"native-only:",meta["unexpected_native"][:10],flush=True)
        pe.close()
primary_report=report["modules"][primary[0].relative_to(root).as_posix()]
assert primary_report["machine"]=="0x8664"
assert primary_report["exact_native_import_match"],"Native import parser discrepancy; inspect report"
assert primary_report["native_page_preflight"]["returncode"]==0,"Native PE layout unsupported; inspect report"
assert primary_report["total_imports"]>0
print("NOTEPADPP_REAL_PE_PREFLIGHT_OK")

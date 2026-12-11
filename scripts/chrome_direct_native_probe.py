#!/usr/bin/env python3
"""Compile the production read-only PE64 parser and resolver in a host harness.
No vendor code execution, no loader changes, no synthetic successful imports."""
import collections,json,pathlib,subprocess,sys
work, report, output = map(pathlib.Path,sys.argv[1:4])
root=pathlib.Path((work/"payload-root.txt").read_text())
inv=json.loads(report.read_text())
repo=pathlib.Path(__file__).resolve().parents[1]
src=repo/"src"
compat=(src/"compat.rs").read_text().split("// Only the CI-built, image-embedded program",1)[0]
imports=(src/"imports.rs").read_text().split("pub fn log(",1)[0].replace("use crate::{compat,serial};","use crate::compat;")
trial=(src/"trial.rs").read_text()
registry=(src/"live_registry.rs").read_text()
def line_start(s,prefix):
    return next(x for x in s.splitlines() if x.startswith(prefix))
resolver=trial[trial.index("pub fn known_system_api("):trial.index("unsafe fn init_env()")]
ops=line_start(registry,"pub const OPS:")
operation=line_start(registry,"pub fn operation(")
harness=work/"native-probe.rs"
# Fixture-dependent routines are intentionally excluded; parser and resolver
# function bodies remain exactly the production source.
harness.write_text("mod compat {\n"+compat+"\n}\nmod imports {\n"+imports+"\n}\nmod live_registry {\n"+ops+"\n"+operation+"\n}\n"+resolver+r"""
fn main(){
    use std::{env,fs};
    let p=env::args().nth(1).unwrap();
    let b=fs::read(p).unwrap();
    let class=compat::classify(&b);
    println!("CLASS|{:?}",class);
    if class!=compat::Kind::Pe64{return;}
    let mut emit=|d:&str,s:imports::Symbol<'_>,slot:u32,delay:bool|{
        let known=known_system_api(d,match &s{imports::Symbol::Name(n)=>imports::Symbol::Name(n),imports::Symbol::Ordinal(n)=>imports::Symbol::Ordinal(*n)});
        let sym=match s{imports::Symbol::Name(n)=>n.to_owned(),imports::Symbol::Ordinal(n)=>format!("#{}",n)};
        println!("IMPORT|{}|{}|{}|{}|{}",d.to_ascii_lowercase(),sym,slot,delay,known);
    };
    match imports::inspect_slots(&b,|d,s,slot|emit(d,s,slot,false)){
        Ok(_)=>println!("NORMAL|OK"),Err(e)=>{println!("NORMAL|{}",e);return;}
    }
    match imports::delay_slots(&b,|d,s,slot|emit(d,s,slot,true)){
        Ok(_)=>println!("DELAY|OK"),Err(e)=>println!("DELAY|{}",e)
    }
    assert_eq!(compat::classify(&b[..64.min(b.len())]),compat::Kind::Unknown);
}
""")
exe=work/"native-probe"
subprocess.run(["rustc","+stable","--edition=2021","-O",str(harness),"-o",str(exe)],check=True)
results={}
for rel,m in inv["modules"].items():
    if m["machine"]!="0x8664":continue
    out=subprocess.run([str(exe),str(root/rel)],check=True,text=True,capture_output=True,timeout=90).stdout
    lines=out.splitlines()
    classification=next(x.split("|",1)[1] for x in lines if x.startswith("CLASS|"))
    normal=next((x.split("|",1)[1] for x in lines if x.startswith("NORMAL|")),"not reached")
    delay=next((x.split("|",1)[1] for x in lines if x.startswith("DELAY|")),"not reached")
    expected=collections.Counter((i["dll"],i["symbol"],i["iat_rva"],i["delay"]) for i in m["imports"])
    actual=collections.Counter()
    known=[];missing=[]
    for l in lines:
        if not l.startswith("IMPORT|"):continue
        _,d,s,slot,delayed,recognized=l.split("|")
        key=(d,s,int(slot),delayed=="true")
        actual[key]+=1
        (known if recognized=="true" else missing).append({"dll":d,"symbol":s,"iat_rva":int(slot),"delay":delayed=="true"})
    match=classification=="Pe64" and normal=="OK" and delay=="OK" and expected==actual
    if normal=="OK" and delay=="OK":assert expected==actual,f"{rel}: native parser differs from independent PE inventory"
    results[rel]={"class":classification,"normal":normal,"delay":delay,"exact_import_match":match,
      "total_imports":len(m["imports"]),"recognized_by_existing_pe64_resolver":len(known),"unrecognized":missing,
      "unparsed": [{"dll":d,"symbol":s,"iat_rva":r,"delay":dl,"count":n} for (d,s,r,dl),n in (expected-actual).items()]}
    print(rel,classification,normal,delay,"matched",match,"recognized",len(known),"of",len(m["imports"]))
output.write_text(json.dumps({"mode":"native parser preflight only, not execution","modules":results},indent=2))
launcher=results[inv["launcher"]]
core=results[inv["core"]]
# Record unsupported layouts as blockers rather than falsifying coverage.
# A green extraction/preflight requires an exact launcher import inventory.
assert launcher["exact_import_match"],"Native PE64 launcher parser needs extension; see report"
assert core["exact_import_match"],"Native PE64 core DLL parser needs extension; see report"
print("CHROME_DIRECT_NATIVE_PREFLIGHT_OK")

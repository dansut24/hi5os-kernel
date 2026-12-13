#!/usr/bin/env python3
"""DISC03: evaluate the actual x64 static resolver in a host-only Rust harness."""
import csv
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict

def extract(source, name):
    # These source functions are self-contained, top-level Rust functions.
    # Fail closed if the formatting or dependencies change.
    match = re.search(r"^fn "+re.escape(name)+r"\(.*?^\}", source, re.M|re.S)
    if not match:
        raise ValueError("Resolver function not found: "+name)
    return match.group(0)

def resolver(source, identities):
    table = re.search(r"^const DIRECT_NAMES:\[&str;\d+\]=\[.*?\];$",source,re.M|re.S)
    if not table:
        raise ValueError("Direct name table unavailable")
    # ENV only classifies the existing CRT data exports. It is not dereferenced.
    harness = "\n".join([table.group(0), "const ENV:u64=0;", extract(source,"direct_api"),
                        extract(source,"copied_crt_data"), """
use std::io::{self,BufRead};
fn main(){
    for line in io::stdin().lock().lines(){
        let line=line.expect("stdin");
        let (dll,symbol)=line.split_once('\\t').expect("identity");
        if let Some(v)=copied_crt_data(dll,symbol){println!("data:{}",v);}
        else if let Some(id)=direct_api(dll,symbol){println!("api:{}",id);}
        else{println!("unbound");}
    }
}
"""])
    with tempfile.TemporaryDirectory(prefix="hi5-resolver-") as td:
        tmp=pathlib.Path(td)
        src=tmp/"resolver.rs"
        exe=tmp/("resolver.exe" if os.name=="nt" else "resolver")
        src.write_text(harness,encoding="utf-8")
        subprocess.run(["rustc","--edition=2021",str(src),"-o",str(exe)],check=True)
        payload="".join(dll+"\t"+symbol+"\n" for dll,symbol in identities)
        result=subprocess.run([str(exe)],input=payload,text=True,encoding="utf-8",
                              capture_output=True,check=True).stdout.splitlines()
    if len(result)!=len(identities) or any(not re.fullmatch(r"unbound|api:\d+|data:\d+",v) for v in result):
        raise ValueError("Malformed resolver output")
    return dict(zip(identities,result))

def write_rows(path, rows, fields):
    with path.open("w",encoding="utf-8",newline="") as f:
        writer=csv.DictWriter(f,fieldnames=fields)
        writer.writeheader()
        writer.writerows(rows)

def main():
    report, runtime, out = map(pathlib.Path,sys.argv[1:4])
    source=runtime.read_text(encoding="utf-8")
    baseline=sys.argv[4]
    with (report/"ranked-api-candidates.csv").open(encoding="utf-8",newline="") as f:
        rows=list(csv.DictReader(f))
    summary=json.loads((report/"summary.json").read_text(encoding="utf-8"))
    identities=sorted({(r["dll"],r["symbol"]) for r in rows if r["machine"]=="0x8664"})
    probes=[("user32.dll","GetDialogBaseUnits"),("kernel32.dll","GetDialogBaseUnits"),
            ("shell32.dll","SHGetFileInfoW"),("advapi32.dll","LsaOpenPolicy"),
            ("user32.dll","GetClassInfoW"),("oleaut32.dll","#2"),("msvcrt.dll","_fmode"),
            ("nonexistent.dll","CreateFileW")]
    bound=resolver(source,sorted(set(identities+probes)))
    assert [bound[p] for p in probes]==["api:1029","unbound","api:1046","api:1030",
                                       "unbound","api:1044","data:1612","unbound"]
    # Provider candidates are per package, not global DLL basename guesses.
    packaged=defaultdict(set)
    for b in summary["binaries"]:
        if b["machine"]=="0x8664":
            packaged[b["app"]].add(pathlib.PurePosixPath(b["binary"]).name.lower())
    system=pathlib.Path(os.environ["SystemRoot"])/"System32"
    system_names={p.name.lower() for p in system.iterdir() if p.is_file()}
    result=[]
    counts=Counter()
    families=defaultdict(lambda:{"apps":set(),"identities":0,"shared":0})
    for row in rows:
        dll,symbol=row["dll"],row["symbol"]
        apps=set(row["apps"].split(";"))
        possible={app for app in apps if dll in packaged[app]}
        answer=bound.get((dll,symbol),"not_compared") if row["machine"]=="0x8664" else "not_compared"
        if answer.startswith("api:"):
            status="exact_function_binding"
        elif answer.startswith("data:"):
            status="installer_data_binding"
        elif answer=="not_compared":
            status="other_architecture"
        elif dll.startswith(("api-ms-","ext-ms-")):
            status="api_set_resolution_required"
        elif possible==apps:
            status="possible_packaged_dependency"
        elif dll in system_names:
            status="system_core_candidate"
        elif possible:
            status="mixed_provider_review"
        else:
            status="external_provider_review"
        counts[status]+=1
        result.append(dict(row,resolver=answer,classification=status,
                           possible_packaged_apps=";".join(sorted(possible))))
        if status=="system_core_candidate":
            g=families[dll];g["apps"].update(apps-possible)
            g["identities"]+=1;g["shared"]+=int(len(apps-possible)>1)
    ranked=[dict(dll=dll,app_count=len(g["apps"]),candidate_identities=g["identities"],
                 shared_identities=g["shared"]) for dll,g in families.items()]
    ranked.sort(key=lambda r:(-r["app_count"],-r["shared_identities"],-r["candidate_identities"],r["dll"]))
    out.mkdir(parents=True,exist_ok=True)
    write_rows(out/"exact-api-catalogue.csv",result,list(rows[0])+["resolver","classification","possible_packaged_apps"])
    write_rows(out/"core-system-families.csv",ranked,["dll","app_count","candidate_identities","shared_identities"])
    core=[r for r in result if r["classification"]=="system_core_candidate"]
    core.sort(key=lambda r:(-int(r["app_count"]),-int(r["binary_count"]),r["dll"],r["symbol"]))
    write_rows(out/"core-system-worklist.csv",core,list(result[0]))
    metrics=dict(baseline=baseline,source_sha256=hashlib.sha256(runtime.read_bytes()).hexdigest(),
                 identity_count=len(rows),counts=dict(counts),system_family_count=len(ranked),
                 system_candidate_count=len(core))
    (out/"resolver-summary.json").write_text(json.dumps(metrics,indent=2)+"\n",encoding="utf-8")
    assert sum(counts.values())==len(rows)==summary["unique_arch_dll_symbols"]
    assert counts["exact_function_binding"]>0 and core and ranked
    for row in ranked[:15]:
        print("DISC03_CORE_FAMILY",json.dumps(row),flush=True)
    for row in core[:30]:
        print("DISC03_CORE_API",row["dll"],row["symbol"],row["app_count"],flush=True)
    print("DISC03_EXACT_RESOLVER_QUALIFIED",json.dumps(metrics),flush=True)

if __name__=="__main__":
    main()

#!/usr/bin/env python3
"""Join documented Win32 identities to observed imports and versioned evidence.
No resolver hit or matching metadata promotes an API to implemented/qualified."""
import collections, hashlib, json, pathlib, sys

root=pathlib.Path(__file__).resolve().parents[1]
meta,pkg,out=map(pathlib.Path,sys.argv[1:4])
out.mkdir(parents=True,exist_ok=True)
catalogue=root/"compat/catalogue"
observed=json.loads((catalogue/"observed-win64-imports.json").read_text())
ledger=json.loads((catalogue/"qualification-evidence.json").read_text())
def dll(s):
    s=s.lower()
    return s if s.endswith((".dll",".drv",".ocx",".exe",".sys")) else s+".dll"
exact=collections.defaultdict(list)
by_name=collections.defaultdict(set)
type_count=0
sources=[]
for line in meta.open():
    r=json.loads(line)
    if r["kind"]=="source":
        sources.append(r)
    elif r["kind"]=="type":
        type_count+=1
    elif r["kind"]=="import":
        k=(dll(r["dll"]),r["symbol"])
        exact[k].append(r)
        by_name[k[1]].add(k[0])
    else:raise ValueError(r["kind"])
assert len(sources)==1 and len(exact)>10000 and type_count>1000
for k in [("kernel32.dll","CreateFileMappingW"),("user32.dll","CreateWindowExW"),("advapi32.dll","InitializeAcl")]:
    assert k in exact or k[1] in by_name,k
records=collections.defaultdict(list)
for e in ledger["records"]:
    assert e["status"] in {"fixture_pass","genuine_success","genuine_failure","manual_pass"}
    assert len(e["source_commit"])==40 and e["run_id"]>0 and e["scope"]
    for symbol in e["symbols"]:
        records[(dll(e["dll"]),symbol)].append(e["id"])
rows=[]
counts=collections.Counter()
for e in observed["apis"]:
    k=(dll(e["dll"]),e["symbol"])
    if k in exact:
        match="exact"; candidates=[k[0]]
    elif e["ordinal"] is not None:
        match="ordinal_unresolved";candidates=[]
    elif k[1] in by_name:
        match="name_only";candidates=sorted(by_name[k[1]])
    else:
        match="not_found";candidates=[]
    counts[match]+=1
    rows.append({"dll":k[0],"symbol":k[1],"metadata_match":match,
                 "candidate_dlls":candidates,"required_by":e["required_by"],
                 "observed_direct_resolver_slots":sum(bool(x["direct_recognized"]) for x in e["locations"]),
                 "observed_legacy_resolver_slots":sum(bool(x["legacy_gui_recognized"]) for x in e["locations"]),
                 "qualification_evidence":records.get(k,[]),
                 "manual_application_qualification":False})
assert len(rows)==1562 and sum(counts.values())==len(rows)
families=collections.Counter(d for d,s in exact)
def write(name,x):
    (out/name).write_text(json.dumps(x,sort_keys=True,separators=(",",":"))+"\n")
write("metadata-identity-index.json",{"schema_version":1,"source_package":"Microsoft.Windows.SDK.Win32Metadata","source_version":"65.0.8-preview","package_sha256":hashlib.sha256(pkg.read_bytes()).hexdigest(),"winmd_sha256":sources[0]["sha256"],"distinct_dll_symbol_pairs":len(exact),"type_definitions":type_count,"families":dict(families),"identities":[[d,s] for d,s in sorted(exact)],"scope":"Names and DLL identities only. Full reference signatures and types can be regenerated locally from the pinned package; no Windows runtime or vendor binary is committed."})
write("qualification-index.json",{"schema_version":2,"observed_baseline":"Notepad++ 03 / Chrome Direct 22 resolver inventory","observed_pairs":len(rows),"match_counts":dict(counts),"apis":rows,"evidence":ledger["records"],"scope":"Exact and candidate matches are separate; scope-limited qualification records retain their original source commit. No global implementation status is inferred."})
print("HI5COMPAT_MASTER_CATALOGUE_02_OK",len(exact),"documented identities",type_count,"types",dict(counts))

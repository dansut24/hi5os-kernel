#!/usr/bin/env python3
"""Seed shared API catalogue from qualified application inventories.
No claims of API implementation or semantic qualification from resolver hits."""
import collections, json, pathlib, sys
npp, chrome, coverage, output=map(pathlib.Path,sys.argv[1:5])
n=json.loads(npp.read_text())
c=json.loads(chrome.read_text())
v=json.loads(coverage.read_text())
entries={}
def add(app,module,row,direct,legacy,local=False):
    d=row["dll"].lower();s=row["symbol"]
    key=(d,s)
    e=entries.setdefault(key,{"dll":d,"symbol":s,"ordinal":int(s[1:]) if s.startswith("#") else None,
       "signature":None,"documentation":None,"implementation_service":None,
       "semantic_status":"unverified","required_by":{},"locations":[]})
    e["required_by"][app]=e["required_by"].get(app,0)+1
    e["locations"].append({"app":app,"module":module,"iat_rva":row["iat_rva"],
       "delay":row["delay"],"direct_recognized":direct,"legacy_gui_recognized":legacy,
       "local_candidate":local})
for module,m in n["modules"].items():
    if m.get("machine")!="0x8664":continue
    assert m["exact_native_import_match"]
    for row in m["imports"]:
        add("Notepad++",module,row,row["direct_recognized"],row["legacy_gui_recognized"])
missing={(x["dll"].lower(),x["symbol"]) for x in v["unresolved"]}
chosen=[c["launcher"],c["core"]]
chosen.extend(k for k in c["modules"] if pathlib.PurePosixPath(k).name.lower()=="chrome_elf.dll")
assert len(chosen)==3
for module in chosen:
    for row in c["modules"][module]["imports"]:
        d=row["dll"].lower()
        local=d=="chrome_elf.dll"
        add("Chrome",module,row,not local and (d,row["symbol"]) not in missing,None,local)
stats=collections.defaultdict(lambda:collections.Counter())
app_counts=collections.Counter()
for e in entries.values():
    e["required_by"]=dict(sorted(e["required_by"].items()))
    stats[e["dll"]]["distinct_symbols"]+=1
    if len(e["required_by"])>1:stats[e["dll"]]["cross_application"]+=1
    for l in e["locations"]:
        app_counts[l["app"]]+=1
        stats[e["dll"]]["import_slots"]+=1
        if l["direct_recognized"]:stats[e["dll"]]["direct_recognized_slots"]+=1
        elif l["local_candidate"]:stats[e["dll"]]["local_candidate_slots"]+=1
        else:stats[e["dll"]]["direct_unrecognized_slots"]+=1
assert app_counts=={"Notepad++":633,"Chrome":1933},app_counts
report={"schema_version":1,"scope":"Observed static and delay imports only; not full Windows API inventory. Chrome legacy GUI recognition not measured. Resolver hits are not functional qualification.",
 "metadata_reference":"https://github.com/microsoft/win32metadata","metadata_ingested":False,
 "app_import_slots":dict(app_counts),"unique_dll_symbol_pairs":len(entries),
 "shared_dll_symbol_pairs":sum(len(e["required_by"])>1 for e in entries.values()),
 "families":{k:dict(s) for k,s in sorted(stats.items())},
 "apis":[e for _,e in sorted(entries.items())]}
output.write_text(json.dumps(report,indent=2)+"\n")
print("HI5COMPAT_MASTER_CATALOGUE_SEED_OK",len(entries),"distinct",report["shared_dll_symbol_pairs"],"shared",dict(app_counts))

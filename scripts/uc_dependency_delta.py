#!/usr/bin/env python3
"""Deduplicate and compare independent PE dependency inventories.
Accepts Chrome Direct payload JSON or normalized per-app modules/import rows.
Inventory is not a proof of API implementation or successful execution."""
import collections,json,pathlib,sys
def collect(paths):
    index=collections.defaultdict(set)
    for app,path in paths:
        data=json.loads(pathlib.Path(path).read_text())
        for module,record in data["modules"].items():
            arch=record["machine"]
            for imp in record["imports"]:
                key=(arch,imp["dll"].lower(),imp["symbol"],bool(imp["delay"]))
                index[key].add((app,module))
    return index
def compare(old,new):
    def row(k,owners):
        arch,dll,symbol,delay=k
        return {"machine":arch,"dll":dll,"symbol":symbol,"delay":delay,"owners":sorted(owners)}
    return {"added":[row(k,new[k]) for k in sorted(new.keys()-old.keys())],
            "removed":[row(k,old[k]) for k in sorted(old.keys()-new.keys())],
            "shared":[row(k,new[k]) for k in sorted(new) if len({a for a,_ in new[k]})>1],
            "total_unique":len(new),"mode":"dependency inventory only"}
def self_test():
    a=("0x8664","kernel32.dll","CreateFileW",False)
    b=("0x14c","kernel32.dll","CreateFileW",False)
    c=("0x8664","kernel32.dll","#1",True)
    x=compare({a:{("chrome","a")}}, {a:{("chrome","a"),("vlc","b")},b:{("vlc","b")},c:{("chrome","a")}})
    assert x["total_unique"]==3 and len(x["added"])==2 and len(x["shared"])==1 and not x["removed"]
    print("UC_DEPENDENCY_DELTA_FIXTURES_OK")
if __name__=="__main__":
    self_test()
    if len(sys.argv)>1:
        # CLI: output old-app=path ... -- new-app=path ...
        out=pathlib.Path(sys.argv[1]);args=sys.argv[2:];cut=args.index("--")
        old=collect([x.split("=",1) for x in args[:cut]])
        new=collect([x.split("=",1) for x in args[cut+1:]])
        out.write_text(json.dumps(compare(old,new),indent=2))

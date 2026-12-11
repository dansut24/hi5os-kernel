#!/usr/bin/env python3
"""Verify native file-backed local import resolution against independent inventory.
The planned base addresses are diagnostic only; no live guest DLL initialization."""
import collections,json,pathlib,subprocess,sys
work,manifest,relocs,report=map(pathlib.Path,sys.argv[1:5])
root=pathlib.Path((work/"payload-root.txt").read_text())
inv=json.loads(manifest.read_text())
deps=json.loads(relocs.read_text())["local_dependencies"]
exe=work/"pe64-bind-host"
subprocess.run(["rustc","+stable","--edition=2021","-O","scripts/pe64_bind_host.rs","-o",str(exe)],check=True)
bases={}
cursor=0x200000000
for rel,m in sorted(inv["modules"].items()):
    if m["machine"]!="0x8664":continue
    bases[rel]=cursor
    cursor+=(m["image_bytes"]+65535)&~65535
    cursor+=65536
out={"mode":"native local IAT patch preflight, not guest execution","bases":bases,"modules":{}}
total=0
for rel,rows in deps.items():
    groups=collections.defaultdict(list)
    for row in rows:
        assert row["export"] is not None and row["export"]["forwarder"] is None,(rel,row)
        groups[row["target"]].append(row)
    results=[]
    for target,group in groups.items():
        cmd=[str(exe),str(root/rel),str(root/target),str(bases[target])]
        expected={}
        for row in group:
            slot=row["iat_rva"]
            assert slot not in expected
            expected[slot]=(row["symbol"],bases[target]+row["export"]["rva"])
            cmd.extend([str(slot),row["symbol"]])
        r=subprocess.run(cmd,capture_output=True,text=True,timeout=180)
        results.append({"target":target,"returncode":r.returncode,"native":r.stdout,"error":r.stderr})
        out["modules"][rel]=results
        report.write_text(json.dumps(out,indent=2))
        print(r.stdout,r.stderr,flush=True)
        assert r.returncode==0,(rel,target)
        bindings={};iat={}
        for l in r.stdout.splitlines():
            fields=l.split("|")
            if fields[0]=="BIND":
                _,slot,sym,val=fields;bindings[int(slot)]=(sym,int(val))
            elif fields[0]=="IAT":
                _,slot,val=fields;iat[int(slot)]=int(val)
        assert bindings==expected and iat=={k:v[1] for k,v in expected.items()}
        total+=len(expected)
        print("PE64_LOCAL_IAT_BOUND",rel,target,len(expected))
assert total>=22
out["verified_local_bindings"]=total
report.write_text(json.dumps(out,indent=2))
print("CHROME_DIRECT_LOCAL_BINDING_OK",total)

#!/usr/bin/env python3
"""Report the exact pinned Chrome static/delay imports against the production
direct resolver. Recognition is not a claim of full Windows semantics."""
import collections, json, pathlib, subprocess, sys, tempfile

inventory, output = map(pathlib.Path, sys.argv[1:3])
repo = pathlib.Path(__file__).resolve().parents[1]
source = (repo / "src/trial.rs").read_text()
names = next(l for l in source.splitlines() if l.startswith("const DIRECT_NAMES:"))
start = source.index("fn direct_api(")
# Extract the pure resolver's exact function body by balanced braces.
first = source.index("{", start)
depth = 1
end = first + 1
while depth:
    depth += (source[end] == "{") - (source[end] == "}")
    end += 1
resolver = source[start:end]
payload = json.loads(inventory.read_text())
chosen = [payload["launcher"], payload["core"]]
elf = [k for k in payload["modules"] if pathlib.PurePosixPath(k).name.lower() == "chrome_elf.dll"]
assert len(elf) == 1
chosen.append(elf[0])
rows = [(k, i["dll"], i["symbol"], i["iat_rva"], i["delay"])
        for k in chosen for i in payload["modules"][k]["imports"]]
assert len(rows) == 1933, "Unexpected pinned dependency geometry"
with tempfile.TemporaryDirectory() as folder:
    path = pathlib.Path(folder)
    program = path / "resolve.rs"
    exe = path / "resolve"
    program.write_text(names + "\n" + resolver + r'''
use std::io::{self,BufRead};
fn main(){
    for l in io::stdin().lock().lines(){
        let l=l.unwrap();let (d,n)=l.split_once('|').unwrap();
        println!("{}",direct_api(d,n).is_some() as u8);
    }
}
''')
    subprocess.run(["rustc", "--edition=2021", "-O", str(program), "-o", str(exe)], check=True)
    result = subprocess.run([str(exe)], input="".join(f"{d}|{s}\n" for _, d, s, _, _ in rows), text=True, capture_output=True, check=True)
    flags = result.stdout.splitlines()
assert len(flags) == len(rows)
families = {}
modules = {}
missing = {}
for (module, dll, symbol, slot, delay), flag in zip(rows, flags):
    family = dll.lower()
    stat = families.setdefault(family, dict(slots=0, recognized=0, local_candidate=0, unresolved=0))
    mod = modules.setdefault(module, dict(slots=0, recognized=0, local_candidate=0, unresolved=0))
    state = "recognized" if flag == "1" else ("local_candidate" if family == "chrome_elf.dll" else "unresolved")
    for record in (stat, mod):
        record["slots"] += 1
        record[state] += 1
    if state == "unresolved":
        k = (family, symbol)
        entry = missing.setdefault(k, {"dll": family, "symbol": symbol, "locations": []})
        entry["locations"].append({"module": module, "iat_rva": slot, "delay": delay})
assert sum(x["slots"] for x in families.values()) == 1933
report = {"scope": "Pinned three principal x64 Chrome binaries, exact direct resolver only. Recognized means bindable name, not complete semantics. Local candidates require export verification. Dynamic imports excluded.",
          "modules": modules,
          "families": dict(sorted(families.items(), key=lambda x: -x[1]["unresolved"])),
          "distinct_unresolved": len(missing),
          "unresolved": sorted(missing.values(), key=lambda x: (x["dll"], x["symbol"]))}
output.write_text(json.dumps(report, indent=2) + "\n")
for family, stat in report["families"].items():
    print(family, stat)
print("COMPAT_FAMILY_CHROME_INVENTORY_OK")

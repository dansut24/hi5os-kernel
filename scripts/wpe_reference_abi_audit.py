#!/usr/bin/env python3
"""Inventory actual ELF payloads of the pinned Linux WPE reference bundle.
This is a static dependency audit, not a native execution or compatibility claim.
No binaries are executed and no host library loader is invoked.
"""
import collections
import json
import pathlib
import re
import subprocess
import sys

def audit(root, out):
    root = root.resolve()
    inventory = []
    for path in sorted(root.rglob("*")):
        if path.is_symlink() or not path.is_file():
            continue
        with path.open("rb") as f:
            if f.read(4) != b"\x7fELF":
                continue
        proc = subprocess.run(["readelf", "-W", "-h", "-l", "-d", "-r", "--dyn-syms", str(path)],
                              capture_output=True, text=True, errors="replace", timeout=120, check=True)
        s = proc.stdout
        needed = sorted(set(re.findall(r"\(NEEDED\).*?\[([^\]]+)\]", s)))
        soname = re.findall(r"\(SONAME\).*?\[([^\]]+)\]", s)
        interp = re.findall(r"Requesting program interpreter: ([^\]]+)", s)
        imports = sorted(set(re.findall(r"^\s*\d+:\s+[0-9a-fA-F]+\s+\d+\s+\S+\s+\S+\s+\S+\s+UND\s+(\S+)", s, re.M)))
        types = sorted(set(re.findall(r"\bR_X86_64_[A-Z0-9_]+\b", s)))
        machine = re.search(r"^\s*Machine:\s*(.*)$", s, re.M)
        inventory.append(dict(path=str(path.relative_to(root)), bytes=path.stat().st_size,
                              machine=machine.group(1) if machine else None,
                              needed=needed, soname=soname, interpreter=interp,
                              relocations=types, imports=imports))
    if not inventory:
        raise RuntimeError("No actual ELF payloads found in pinned WPE bundle")
    provided = {n for item in inventory for n in item["soname"]}
    provided.update(pathlib.Path(item["path"]).name for item in inventory)
    needed = collections.Counter(n for item in inventory for n in item["needed"])
    relocs = sorted({r for item in inventory for r in item["relocations"]})
    imports = sorted({s for item in inventory for s in item["imports"]})
    report = dict(scope="LINUX_BUNDLE_STATIC_AUDIT_NOT_NATIVE_QUALIFICATION",
                  elf_count=len(inventory), needed=dict(sorted(needed.items())),
                  not_named_in_bundle=sorted(set(needed)-provided),
                  relocation_types=relocs, imported_symbols=imports, objects=inventory)
    out.mkdir(parents=True, exist_ok=True)
    (out/"native-port-abi-audit.json").write_text(json.dumps(report, indent=2)+"\n")
    (out/"native-port-abi-summary.txt").write_text(
        "Linux reference only; not evidence of native WebKit execution\n"
        + f"ELF objects: {len(inventory)}\nDistinct imported symbols: {len(imports)}\n"
        + "Relocation types: "+", ".join(relocs)+"\n"
        + "Dependencies not named in bundle: "+", ".join(report["not_named_in_bundle"])+"\n")
    print(f"Audited {len(inventory)} ELF payloads; {len(imports)} distinct imports (Linux ABI reference only)")
if __name__ == "__main__":
    audit(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]))

#!/usr/bin/env python3
"""DISC01: read-only PE import inventory. No Windows code is executed."""
import argparse
import csv
import hashlib
import json
import pathlib
import re
import sys
from collections import defaultdict
import pefile

EXTENSIONS = {".exe", ".dll", ".ocx", ".cpl", ".sys", ".pyd"}
TABLE = re.compile(r'const DIRECT_NAMES:\[&str;(\d+)\]=\[(.*?)\];', re.S)

def runtime_names(path):
    match = TABLE.search(path.read_text(encoding="utf-8"))
    if not match:
        raise ValueError("Direct API table not found")
    names = re.findall(r'"([^"]+)"', match.group(2))
    if len(names) != int(match.group(1)):
        raise ValueError("Direct API table size mismatch")
    return set(names), len(names)

def import_rows(pe):
    for kind, directory in (("static", "DIRECTORY_ENTRY_IMPORT"),
                            ("delay", "DIRECTORY_ENTRY_DELAY_IMPORT")):
        for module in getattr(pe, directory, []):
            dll = module.dll.decode("ascii").lower()
            for symbol in module.imports:
                name = symbol.name.decode("ascii") if symbol.name is not None else None
                ordinal = symbol.ordinal if name is None else None
                if name is None and ordinal is None:
                    raise ValueError("Import without name or ordinal")
                yield kind, dll, name, ordinal

def inspect(path):
    if path.stat().st_size > 512 * 1024 * 1024:
        raise ValueError("PE exceeds scanner size limit")
    pe = pefile.PE(str(path), fast_load=True)
    try:
        pe.parse_data_directories(directories=[
            pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"],
            pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT"]])
        for index, attr in ((1, "DIRECTORY_ENTRY_IMPORT"), (13, "DIRECTORY_ENTRY_DELAY_IMPORT")):
            dirs = pe.OPTIONAL_HEADER.DATA_DIRECTORY
            if len(dirs) > index and dirs[index].VirtualAddress and not getattr(pe, attr, []):
                raise ValueError("Nonempty import directory could not be parsed: " + attr)
        return f"0x{pe.FILE_HEADER.Machine:04x}", list(import_rows(pe)), pe.get_warnings()
    finally:
        pe.close()

def summarize(rows, names):
    groups = defaultdict(lambda: {"apps": set(), "binaries": set(), "kinds": set(), "slots": 0})
    for row in rows:
        key = (row["machine"], row["dll"], row["symbol"])
        g = groups[key]
        g["apps"].add(row["app"])
        g["binaries"].add((row["app"], row["binary"]))
        g["kinds"].add(row["kind"])
        g["slots"] += 1
    result = []
    for (machine, dll, symbol), g in groups.items():
        status = ("runtime_name_candidate" if symbol in names else "not_in_direct_name_table") if machine == "0x8664" else "architecture_not_compared"
        result.append(dict(machine=machine, dll=dll, symbol=symbol, app_count=len(g["apps"]),
                           apps=";".join(sorted(g["apps"])), binary_count=len(g["binaries"]),
                           kinds=";".join(sorted(g["kinds"])), slots=g["slots"], status=status))
    return sorted(result, key=lambda r: (-r["app_count"], -r["binary_count"], r["machine"], r["dll"], r["symbol"]))

def write_csv(path, rows, fields):
    with path.open("w", encoding="utf-8", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=fields)
        writer.writeheader()
        writer.writerows(rows)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--corpus", type=pathlib.Path, required=True, help="One directory per application")
    parser.add_argument("--runtime", type=pathlib.Path, default=pathlib.Path("src/trial.rs"))
    parser.add_argument("--out", type=pathlib.Path, required=True)
    args = parser.parse_args()
    names, declared = runtime_names(args.runtime)
    rows, binaries, errors = [], [], []
    for app in sorted(args.corpus.iterdir()):
        if not app.is_dir() or app.is_symlink():
            continue
        for path in sorted(app.rglob("*")):
            if not path.is_file() or path.is_symlink() or path.suffix.lower() not in EXTENSIONS:
                continue
            rel = path.relative_to(app).as_posix()
            try:
                machine, imports, warnings = inspect(path)
                with path.open("rb") as source:
                    digest = hashlib.file_digest(source, "sha256").hexdigest()
                binaries.append(dict(app=app.name, binary=rel, machine=machine, sha256=digest,
                                     imports=len(imports), warnings=warnings))
                for kind, dll, name, ordinal in imports:
                    rows.append(dict(app=app.name, binary=rel, machine=machine, kind=kind,
                                     dll=dll, symbol=name if name is not None else f"#{ordinal}"))
            except (OSError, ValueError, pefile.PEFormatError, UnicodeError) as exc:
                errors.append(dict(app=app.name, binary=rel, error=str(exc)))
    summary = summarize(rows, names)
    apps = sorted({r["app"] for r in binaries})
    report = dict(schema=1, applications=apps, binary_count=len(binaries), import_slots=len(rows),
                  unique_arch_dll_symbols=len(summary), declared_runtime_entries=declared,
                  runtime_name_candidates=sum(r["status"]=="runtime_name_candidate" for r in summary),
                  missing_name_candidates=sum(r["status"]=="not_in_direct_name_table" for r in summary),
                  errors=errors, binaries=binaries)
    args.out.mkdir(parents=True, exist_ok=True)
    write_csv(args.out/"imports.csv", rows, ["app","binary","machine","kind","dll","symbol"])
    write_csv(args.out/"ranked-api-candidates.csv", summary,
              ["machine","dll","symbol","app_count","apps","binary_count","kinds","slots","status"])
    (args.out/"summary.json").write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")
    print(json.dumps({k:v for k,v in report.items() if k!="binaries"}, indent=2))
    if errors or not rows or not apps:
        return 1
    print("DISC01_INVENTORY_OK", len(apps), len(binaries), len(summary))
    return 0

if __name__ == "__main__":
    sys.exit(main())

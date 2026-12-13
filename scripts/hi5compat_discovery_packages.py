#!/usr/bin/env python3
"""DISC02B: inspect version-selected official release ZIPs, never execute binaries."""
import csv
import hashlib
import json
import pathlib
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from collections import defaultdict

PACKAGES = [
    ("Notepad++", "notepad-plus-plus/notepad-plus-plus", "v8.9.6.4", "npp.8.9.6.4.portable.x64.zip"),
    ("WinMerge", "WinMerge/winmerge", "v2.16.60.2", "winmerge-2.16.60.2-x64-exe.zip"),
    ("OBS-Studio", "obsproject/obs-studio", "32.2.2", "OBS-Studio-32.2.2-Windows-x64.zip"),
    ("PowerShell-7", "PowerShell/PowerShell", "v7.5.4", "PowerShell-7.5.4-win-x64.zip"),
]
PE_EXT = {".exe", ".dll", ".ocx", ".cpl", ".sys", ".pyd"}
MAX_ARCHIVE = 512 * 1024**2
MAX_EXPANDED = 2 * 1024**3

def fetch_package(root, app, repo, tag, asset):
    url = f"https://api.github.com/repos/{repo}/releases/tags/{tag}"
    request = urllib.request.Request(url, headers={"Accept":"application/vnd.github+json", "User-Agent":"Hi5Compat-DISC02B"})
    with urllib.request.urlopen(request, timeout=60) as response:
        release = json.load(response)
    if release["tag_name"] != tag or release["draft"]:
        raise ValueError("Unexpected release metadata")
    match = [a for a in release["assets"] if a["name"] == asset]
    if len(match) != 1:
        raise ValueError(f"Unique release asset missing: {app} {asset}")
    item = match[0]
    expected = item.get("digest") or ""
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", expected):
        raise ValueError(f"Release asset has no SHA256 digest: {app}")
    download = item["browser_download_url"]
    expected_url = f"https://github.com/{repo}/releases/download/{tag}/{asset}"
    if download.lower() != expected_url.lower() or not 0 < item["size"] <= MAX_ARCHIVE:
        raise ValueError("Unexpected asset URL or size")
    with tempfile.TemporaryDirectory(prefix="hi5-disc02b-") as td:
        archive = pathlib.Path(td)/"package.zip"
        subprocess.run(["curl","--fail","--silent","--show-error","--location","--proto","=https",
                        "--proto-redir","=https","--max-filesize",str(MAX_ARCHIVE),"--max-time","240",
                        download,"-o",str(archive)], check=True)
        with archive.open("rb") as f:
            digest = hashlib.file_digest(f,"sha256").hexdigest()
        if archive.stat().st_size != item["size"] or "sha256:"+digest != expected:
            raise ValueError("Release archive integrity mismatch")
        dest = root/app
        dest.mkdir(exist_ok=False)
        extracted = 0
        total = 0
        seen = set()
        with zipfile.ZipFile(archive) as z:
            for entry in z.infolist():
                path = pathlib.PurePosixPath(entry.filename)
                if entry.is_dir() or path.suffix.lower() not in PE_EXT:
                    continue
                if path.is_absolute() or any(p in ("..","") or ":" in p or "\\" in p for p in path.parts):
                    raise ValueError("Unsafe package path")
                if stat.S_ISLNK(entry.external_attr >> 16):
                    raise ValueError("Symlink PE entry")
                key = str(path).casefold()
                if key in seen:
                    raise ValueError("Duplicate PE entry")
                seen.add(key)
                total += entry.file_size
                if entry.file_size > MAX_ARCHIVE or total > MAX_EXPANDED:
                    raise ValueError("Expanded PE budget exceeded")
                target = dest.joinpath(*path.parts)
                target.parent.mkdir(parents=True, exist_ok=True)
                with z.open(entry) as src, target.open("xb") as dst:
                    shutil.copyfileobj(src,dst)
                extracted += 1
        if not extracted or not any(p.suffix.lower()==".exe" for p in dest.rglob("*")):
            raise ValueError("No application executable extracted")
    print("DISC02B_RELEASE_VERIFIED",app,tag,digest,extracted,flush=True)
    return dict(app=app, repo=repo, tag=tag, asset=asset, asset_id=item["id"],
                sha256=digest, url=download, binary_count=extracted, bytes=total)

def worklist(report):
    with (report/"ranked-api-candidates.csv").open(encoding="utf-8", newline="") as f:
        candidates = list(csv.DictReader(f))
    missing = [r for r in candidates if r["machine"]=="0x8664" and r["status"]=="not_in_direct_name_table"]
    families = defaultdict(lambda: {"apps":set(), "identities":0, "shared_identities":0, "slots":0})
    for row in missing:
        g = families[row["dll"]]
        g["apps"].update(row["apps"].split(";"))
        g["identities"] += 1
        g["shared_identities"] += int(int(row["app_count"])>1)
        g["slots"] += int(row["slots"])
    rows = [dict(dll=dll, app_count=len(g["apps"]), missing_name_identities=g["identities"],
                 shared_identities=g["shared_identities"], slots=g["slots"])
            for dll,g in families.items()]
    rows.sort(key=lambda r:(-r["app_count"],-r["shared_identities"],-r["missing_name_identities"],r["dll"]))
    with (report/"core-family-candidates.csv").open("w",encoding="utf-8",newline="") as f:
        writer=csv.DictWriter(f,fieldnames=["dll","app_count","missing_name_identities","shared_identities","slots"])
        writer.writeheader();writer.writerows(rows)
    assert rows and missing
    for row in rows[:15]:
        print("DISC02B_CORE_FAMILY",json.dumps(row),flush=True)
    print("DISC02B_WORKLIST_OK",len(rows),len(missing))

def main():
    if sys.argv[1]=="worklist":
        worklist(pathlib.Path(sys.argv[2]))
        return
    root, report = map(pathlib.Path,sys.argv[1:3])
    report.mkdir(parents=True,exist_ok=True)
    inventory = [fetch_package(root,*package) for package in PACKAGES]
    (report/"package-provenance.json").write_text(json.dumps(inventory,indent=2)+"\n",encoding="utf-8")

if __name__ == "__main__":
    main()

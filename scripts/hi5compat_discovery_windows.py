#!/usr/bin/env python3
"""DISC02A: inventory Windows runner inbox programs without executing them."""
import hashlib
import json
import os
import pathlib
import platform
import shutil
import sys

root = pathlib.Path(sys.argv[1])
out = pathlib.Path(sys.argv[2])
windows = pathlib.Path(os.environ["SystemRoot"])
system = windows / "System32"
# Each application directory is one distinct Windows utility entry point.
# System DLL dependency closure is intentionally not implied by this inventory.
programs = {
    "Windows-CommandPrompt": system/"cmd.exe",
    "Windows-PowerShell": system/"WindowsPowerShell/v1.0/powershell.exe",
    "Windows-RegistryEditor": windows/"regedit.exe",
    "Windows-TaskManager": system/"Taskmgr.exe",
    "Windows-ManagementConsole": system/"mmc.exe",
    "Windows-RemoteDesktop": system/"mstsc.exe",
    "Windows-SystemInformation": system/"msinfo32.exe",
    "Windows-ScriptHost": system/"wscript.exe",
    "Windows-ConsoleScriptHost": system/"cscript.exe",
    "Windows-Findstr": system/"findstr.exe",
    "Windows-Robocopy": system/"robocopy.exe",
    "Windows-Certutil": system/"certutil.exe",
    "Windows-EventUtility": system/"wevtutil.exe",
    "Windows-TaskSchedulerCLI": system/"schtasks.exe",
    "Windows-IPConfig": system/"ipconfig.exe",
    "Windows-Ping": system/"PING.EXE",
    "Windows-Netstat": system/"netstat.exe",
    "Windows-NSLookup": system/"nslookup.exe",
    "Windows-WhoAmI": system/"whoami.exe",
    "Windows-ServiceController": system/"sc.exe",
}
inventory = []
for app, source in programs.items():
    if not source.is_file():
        raise FileNotFoundError(source)
    dest = root/app/source.name
    dest.parent.mkdir(parents=True, exist_ok=False)
    shutil.copyfile(source, dest)
    with dest.open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    inventory.append({"app":app, "source":str(source.relative_to(windows)), "sha256":digest})
out.mkdir(parents=True, exist_ok=True)
(out/"windows-provenance.json").write_text(json.dumps({
    "os":platform.platform(), "version":platform.version(),
    "runner_image":os.environ.get("ImageOS"), "runner_image_version":os.environ.get("ImageVersion"),
    "source_kind":"runner-installed Windows utilities, not redistributed",
    "programs":inventory}, indent=2)+"\n", encoding="utf-8")
print("DISC02A_WINDOWS_CORPUS_PREPARED", len(inventory))

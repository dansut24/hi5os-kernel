#!/usr/bin/env python3
"""Actual JavaScriptCore linked ELF + interpreter in custom Hi5OS, offline QEMU."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time
from smoke import ROOT, firmware

OUT=ROOT/"dist"/"hlr-jsc-attempt"
OUT.mkdir(parents=True,exist_ok=True)
bundle=ROOT/"target"/"hlr-jsc-bundle"
bundle.mkdir(parents=True,exist_ok=True)
probe=bundle/"probe"
flags=subprocess.check_output(["pkg-config","--cflags","--libs","javascriptcoregtk-4.1"],text=True).split()
subprocess.run(["gcc","-fPIE","-pie","-O2","-Wl,-z,now,-z,noexecstack",str(ROOT/"fixtures/hlr-jsc-probe.c"),"-o",str(probe),*flags],check=True)
version=subprocess.check_output(["pkg-config","--modversion","javascriptcoregtk-4.1"],text=True).strip()
deps=subprocess.check_output(["ldd",str(probe)],text=True)
(OUT/"dependencies.txt").write_text(deps)
(OUT/"program-elf.txt").write_text(subprocess.check_output(["readelf","-W","-l","-d",str(probe)],text=True))
files={"probe":probe}
for line in deps.splitlines():
    line=line.strip()
    if "not found" in line:raise RuntimeError(line)
    if "=>" in line:
        soname,rest=line.split("=>",1);name=soname.strip();path=Path(rest.strip().split()[0])
    elif line.startswith("/"):
        path=Path(line.split()[0]);name=path.name
    else:continue
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.+-]{0,39}",name):raise RuntimeError("Invalid bundle SONAME: "+name)
    if not path.is_file():raise RuntimeError("Dependency file unavailable: "+str(path))
    if name in files and files[name].resolve()!=path.resolve():raise RuntimeError("Conflicting SONAME: "+name)
    files[name]=path
if not {"probe","ld-linux-x86-64.so.2","libjavascriptcoregtk-4.1.so.0"}<=files.keys():raise RuntimeError("Missing real interpreter or engine")
manifest={k:{"bytes":v.stat().st_size,"sha256":hashlib.sha256(v.read_bytes()).hexdigest()} for k,v in files.items()}
if len(files)>64 or sum(x["bytes"] for x in manifest.values())>256*1024*1024 or any(x["bytes"]>64*1024*1024 for x in manifest.values()):raise RuntimeError("Bundle exceeds guest safety limits")
(OUT/"bundle-manifest.json").write_text(json.dumps({"engine_version":version,"files":manifest},indent=2))
(OUT/"loader-elf.txt").write_text(subprocess.check_output(["readelf","-W","-l","-d",str(files["ld-linux-x86-64.so.2"])],text=True))
print("Dependency bundle accepted:",len(files),"ELF files,",sum(x["bytes"] for x in manifest.values()),"bytes",flush=True)
env={**os.environ,"JSC_useJIT":"false","GIGACAGE_ENABLED":"0"}
(OUT/"engine-profile.json").write_text(json.dumps({"offline_only":True,"JSC_useJIT":"false","GIGACAGE_ENABLED":"0","production_qualified":False,"guest_cpu":"max,+rdrand,-avx,-avx2,-fma,-f16c,-xsave"},indent=2))
host=subprocess.run([str(probe)],env=env,capture_output=True,timeout=60)
(OUT/"host-stdout.txt").write_bytes(host.stdout);(OUT/"host-stderr.txt").write_bytes(host.stderr)
expected=b'HI5_JSC_RESULT={"sum":42,"caught":7,"regexp":true}\n'
if host.returncode!=42 or host.stdout!=expected:raise RuntimeError("Linux reference engine failed")
print("PASS: actual Linux JavaScriptCore",version,"with",len(files),"ELF files",flush=True)
code,var=firmware()
log=OUT/"guest-serial.log"
log.unlink(missing_ok=True)
with tempfile.TemporaryDirectory(prefix="hlr-jsc-") as tmp:
    vars=Path(tmp)/"vars.fd";shutil.copyfile(var,vars)
    cmd=["qemu-system-x86_64","-machine","q35,accel=tcg",
         # QEMU 8.2 fw_cfg_io has a finite file directory. The 28 ELF files
         # share this directory with firmware/ACPI/SMBIOS entries.
         "-global","fw_cfg_io.x-file-slots=128",
         "-cpu","max,+rdrand,-avx,-avx2,-fma,-f16c,-xsave","-m","4096","-smp","1",
         "-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={vars}",
         "-drive",f"if=none,id=os,format=raw,readonly=on,file={ROOT/'dist/hi5os-v0.3.4.img'}",
         "-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1","-vga","std","-nic","none",
         "-monitor","none","-display","none","-no-reboot","-serial",f"file:{log}"]
    for name,path in files.items():cmd+=["-fw_cfg",f"name=opt/hi5os/jsc/{name},file={path}"]
    (OUT/"qemu-command.json").write_text(json.dumps(cmd,indent=2))
    (OUT/"qemu-version.txt").write_text(subprocess.check_output(["qemu-system-x86_64","--version"],text=True))
    premature_exit=None
    with (OUT/"qemu.log").open("wb") as qlog:
        proc=subprocess.Popen(cmd,stdout=qlog,stderr=subprocess.STDOUT)
        try:
            deadline=time.monotonic()+360
            data=b""
            while time.monotonic()<deadline:
                data=log.read_bytes() if log.exists() else b""
                if b"H5K: JSC_ATTEMPT_DONE" in data or b"H5K: PANIC" in data or b"H5K: FAIL " in data:break
                if proc.poll() is not None:
                    premature_exit=proc.returncode
                    break
                time.sleep(.25)
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:proc.wait(timeout=10)
                except subprocess.TimeoutExpired:proc.kill();proc.wait()
data=log.read_bytes() if log.exists() else b""
print(data.decode("utf-8","replace")[-30000:],flush=True)
qemu_log=(OUT/"qemu.log").read_text(errors="replace")
if qemu_log:print("QEMU diagnostics:\n"+qemu_log[-12000:],flush=True)
passed=all(x in data for x in (b"H5K: JSC_ATTEMPT_BEGIN",b"H5K: JSC_OFFLINE_DIAGNOSTIC_JIT_AND_GIGACAGE_DISABLED",b"H5K: JSC_CPU_SSE_PROFILE_OK",b"H5K: JSC_LOADER_ENTRY=",b"H5K: JSC_SYSCALL=",b"H5K: HLR_NATIVE_JAVASCRIPTCORE_CPL3_OK",b"H5K: JSC_ATTEMPT_DONE"))
status=("PASS" if passed else "VM_STARTUP_FAILED" if premature_exit is not None and not data else "BLOCKED")
(OUT/"result.json").write_text(json.dumps({"host":"PASS","native_jsc":status,"qemu_premature_exit":premature_exit,"guest_serial_bytes":len(data),"loader_entered":b"H5K: JSC_SYSCALL=" in data,"web_compatibility":"NOT_TESTED","production_security_qualified":False,"engine_profile":"offline_no_jit_no_gigacage"},indent=2))
if status=="VM_STARTUP_FAILED":raise SystemExit(f"QEMU exited before guest serial output (exit {premature_exit}); inspect qemu.log, not a native engine failure.")
if not passed:raise SystemExit("Native JSC not qualified. Inspect actual guest syscall/RIP/stderr trace; no browser-qualified release.")
print("PASS: native JavaScriptCore inside Hi5OS CPL3")

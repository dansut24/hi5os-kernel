#!/usr/bin/env python3
"""Qualify independent x64 PE file imports and shared registry over a cold boot."""
import json,pathlib,shutil,socket,subprocess,sys,tempfile,time
from smoke import ROOT,firmware,validate
DIST=ROOT/"dist"

def boot(data,tmp,mode):
    code,var=firmware();variables=tmp/(mode+".fd");shutil.copyfile(var,variables)
    qmp=tmp/(mode+".sock");log=DIST/("exe21-"+mode+".log");log.unlink(missing_ok=True)
    proc=subprocess.Popen(["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","qemu64,+rdrand","-m","1024","-smp","1",
        "-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={variables}",
        "-drive",f"if=none,id=os,format=raw,readonly=on,file={DIST/'hi5os-v0.3.4.img'}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1",
        "-drive",f"if=none,id=data,format=raw,file={data}","-device","ide-hd,bus=ide.1,drive=data,bootindex=2",
        "-vga","std","-nic","none","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"])
    def wait(marker,off=0,timeout=180):
        end=time.monotonic()+timeout
        while time.monotonic()<end:
            b=log.read_bytes() if log.exists() else b""
            tail=b[off:]
            if marker in tail:return b
            if proc.poll() is not None or any(x in tail for x in (b"H5K: PANIC",b"H5K: FAIL ",b"H5K: EXE21_ERROR|",b"H5K: LIVE_REGISTRY_REJECTED|")):
                raise RuntimeError(tail[-8000:].decode(errors="replace"))
            time.sleep(.1)
        raise RuntimeError(f"Missing {marker!r}: {b[-8000:]!r}")
    try:
        validate(wait(b"KERNEL_READY"))
        with socket.socket(socket.AF_UNIX) as sock:
            sock.settimeout(20);sock.connect(str(qmp));stream=sock.makefile("rwb");json.loads(stream.readline())
            def call(name,args=None):
                stream.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());stream.flush()
                while True:
                    r=json.loads(stream.readline())
                    if "error" in r:raise RuntimeError(r["error"])
                    if "return" in r:return r["return"]
            def key(k):
                call("human-monitor-command",{"command-line":"sendkey "+k});time.sleep(.24)
            def command(t,marker):
                off=log.stat().st_size
                for c in t:key({" ":"spc",";":"semicolon"}.get(c,c))
                key("ret");return wait(marker,off)
            call("qmp_capabilities")
            key("f2");wait(b"GUI_FILES_OPEN");key("ctrl-h");wait(b"HI5FS_EXPLORER")
            if mode=="write":
                command("init",b"HI5FS_MOUNTED")
                command("wininit fileprobe",b"COMPAT101_NAMESPACE_READY")
            else:
                wait(b"HI5FS_MOUNTED")
            off=log.stat().st_size
            command("exe21persist "+mode,b"EXE21_REMOUNT_OK")
            assert (b"EXE21_X64_"+mode.upper().encode()+b"_OK") in log.read_bytes()[off:]
            command("regliveprobe fileprobe; "+mode,b"LIVE_REGISTRY_COMMITTED" if mode=="write" else b"LIVE_REGISTRY_REOPEN_OK")
            command("check",b"HI5FS_CHECK_OK")
            call("quit")
        proc.wait(timeout=20)
        print("EXE21_COLD_BOOT_"+mode.upper()+"_OK",flush=True)
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:proc.wait(timeout=10)
            except subprocess.TimeoutExpired:proc.kill();proc.wait()
        if log.exists():print(log.read_text(errors="replace")[-12000:],flush=True)

def main():
    with tempfile.TemporaryDirectory(prefix="hi5-exe21-") as td:
        tmp=pathlib.Path(td);data=tmp/"data.img"
        subprocess.run([sys.executable,str(ROOT/"scripts/data_image.py"),str(data),"--large"],check=True)
        boot(data,tmp,"write")
        boot(data,tmp,"read")
if __name__=="__main__":main()

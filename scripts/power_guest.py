#!/usr/bin/env python3
"""Real QEMU guest-triggered restart and ACPI S5, no host power commands."""
import pathlib, tempfile, shutil, subprocess, time, socket, json
from smoke import ROOT, firmware, validate
def main():
    code,var=firmware()
    with tempfile.TemporaryDirectory(prefix="hi5power-guest-") as td:
        tmp=pathlib.Path(td);disk=tmp/"data.img";shutil.copyfile(ROOT/"dist/hi5os-data-v1.img",disk)
        def boot(n,action):
            vars=tmp/f"vars{n}.fd";shutil.copyfile(var,vars)
            log=ROOT/"dist"/f"hi5power-{n}.log";log.unlink(missing_ok=True);qmp=tmp/f"qmp{n}.sock"
            cmd=["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","qemu64","-m","512","-smp","1","-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={vars}","-drive",f"if=none,id=os,format=raw,readonly=on,file={ROOT/'dist/hi5os-v0.3.4.img'}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1","-drive",f"if=none,id=data,format=raw,file={disk}","-device","ide-hd,bus=ide.1,drive=data,bootindex=2","-vga","std","-nic","none","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"]
            proc=subprocess.Popen(cmd)
            def wait(marker,seconds=90,prior=0):
                end=time.monotonic()+seconds
                while time.monotonic()<end:
                    b=log.read_bytes() if log.exists() else b""
                    if marker in b[prior:]:return b
                    if proc.poll() is not None or b"H5K: FAIL " in b or b"H5K: PANIC" in b:raise RuntimeError(f"Guest failed: {b!r}")
                    time.sleep(.1)
                raise RuntimeError(f"Missing {marker!r}: {b!r}")
            try:
                validate(wait(b"H5K: KERNEL_READY"))
                with socket.socket(socket.AF_UNIX) as sock:
                    sock.settimeout(15);sock.connect(str(qmp));stream=sock.makefile("rwb");json.loads(stream.readline())
                    def call(name,args=None):
                        stream.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());stream.flush()
                        while True:
                            r=json.loads(stream.readline())
                            if "error" in r:raise RuntimeError(r["error"])
                            if "return" in r:return r["return"]
                    call("qmp_capabilities")
                    def key(k):call("human-monitor-command",{"command-line":"sendkey "+k});time.sleep(.2)
                    if n==1:
                        key("f5");wait(b"GUI_NOTEPAD_OPEN")
                        for c in "powerproof":key(c)
                        key("ctrl-alt-p");wait(b"GUI_POWER_MENU");key("r");wait(b"GUI_POWER_UNSAVED")
                        key("esc");wait(b"GUI_POWER_CANCELLED");key("ctrl-s");wait(b"GUI_NOTE_SAVED")
                    else:wait(b"DATA_DISK_LOADED")
                    prior=len(log.read_bytes());key("ctrl-alt-p");wait(b"GUI_POWER_MENU",10,prior);key("r" if action=="restart" else "s");wait(b"GUI_POWER_CONFIRM",10,prior)
                    call("screendump",{"filename":str(ROOT/"dist"/f"hi5power-{action}.ppm")})
                    # Guest must exit QEMU on the reset/shutdown; never use QMP quit.
                    try:key("ret")
                    except (BrokenPipeError,EOFError,ConnectionResetError,json.JSONDecodeError):pass
                proc.wait(timeout=15);assert proc.returncode==0
                b=log.read_bytes();assert b"H5K: POWER_STORAGE_FLUSHED" in b and (b"H5K: POWER_RESTART_REQUEST" if action=="restart" else b"H5K: POWER_SHUTDOWN_REQUEST") in b
                assert b"H5K: POWER_FIRMWARE_RETURNED" not in b
            finally:
                if proc.poll() is None:proc.terminate();proc.wait(timeout=10)
                if log.exists():print(log.read_text(errors="replace"))
        boot(1,"restart");before=disk.read_bytes();assert b"powerproof" in before
        boot(2,"shutdown");assert disk.read_bytes()==before
        print("PASS: native restart and ACPI shutdown, unsaved-work cancellation and saved data persistence")
if __name__=="__main__":main()

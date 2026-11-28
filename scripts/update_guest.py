#!/usr/bin/env python3
"""Real UEFI update trial, confirmation, automatic rollback and corruption test."""
import pathlib, tempfile, shutil, subprocess, time, socket, json, hashlib, struct, zlib
from smoke import ROOT, firmware, validate
from update_media import make, START
def main():
    code,var=firmware()
    with tempfile.TemporaryDirectory(prefix="hi5update-guest-") as td:
        tmp=pathlib.Path(td);disk=tmp/"data.img";shutil.copyfile(ROOT/"dist/hi5os-data-v1.img",disk);original=disk.read_bytes()
        digest=make(ROOT/"dist/BASE.EFI",tmp/"update",109);media=tmp/"update/Hi5Update-flat.vmdk"
        initial=media.read_bytes()
        def boot(n,expected,actions):
            vars=tmp/f"vars{n}.fd";shutil.copyfile(var,vars)
            log=ROOT/"dist"/f"hi5update-{n}.log";log.unlink(missing_ok=True);qmp=tmp/f"qmp{n}.sock"
            cmd=["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","qemu64","-m","512","-smp","1","-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={vars}","-drive",f"if=none,id=os,format=raw,readonly=on,file={ROOT/'dist/hi5os-v0.3.4.img'}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1","-drive",f"if=none,id=data,format=raw,file={disk}","-device","ide-hd,bus=ide.1,drive=data,bootindex=2","-drive",f"if=none,id=update,format=raw,file={media}","-device","ide-hd,bus=ide.2,drive=update,bootindex=3","-vga","std","-nic","none","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"]
            proc=subprocess.Popen(cmd)
            def wait(marker,seconds=120,prior=0):
                end=time.monotonic()+seconds
                while time.monotonic()<end:
                    b=log.read_bytes() if log.exists() else b""
                    if marker in b[prior:]:return b
                    if proc.poll() is not None or b"H5K: FAIL " in b or b"H5K: PANIC" in b or b"H5B: PANIC" in b:raise RuntimeError(f"Guest failed: {b!r}")
                    time.sleep(.1)
                raise RuntimeError(f"Missing {marker!r}: {b!r}")
            try:
                data=wait(b"H5K: KERNEL_READY");validate(data)
                for marker in expected:assert marker in data,(marker,data)
                with socket.socket(socket.AF_UNIX) as sock:
                    sock.settimeout(20);sock.connect(str(qmp));stream=sock.makefile("rwb");json.loads(stream.readline())
                    def call(name,args=None):
                        stream.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());stream.flush()
                        while True:
                            r=json.loads(stream.readline())
                            if "error" in r:raise RuntimeError(r["error"])
                            if "return" in r:return r["return"]
                    call("qmp_capabilities")
                    def key(k):call("human-monitor-command",{"command-line":"sendkey "+k});time.sleep(.19)
                    if actions:
                        key("ctrl-alt-u");wait(b"HI5UPDATE_OPEN")
                    for op in actions:
                        prior=len(log.read_bytes())
                        if op in ("stage","wrong"):
                            for c in (digest if op=="stage" else "0"*64):key(c)
                            key("ret");wait(b"HI5UPDATE_STAGED" if op=="stage" else b"HI5UPDATE_REJECTED",120,prior)
                        elif op=="confirm":key("ctrl-c");wait(b"HI5UPDATE_CONFIRMED",30,prior)
                        elif op=="rollback":key("ctrl-r");key("ctrl-r");wait(b"HI5UPDATE_ROLLBACK",30,prior)
                    if actions:call("screendump",{"filename":str(ROOT/"dist"/f"hi5update-{n}.ppm")})
                    call("quit")
                proc.wait(timeout=10)
                assert disk.read_bytes()==original,"Legacy data disk changed"
            finally:
                if proc.poll() is None:proc.terminate();proc.wait(timeout=10)
                if log.exists():print(log.read_text(errors="replace"))
        base=[b"H5B: BASE_BOOT",b"H5K: UPDATE_BASE_BOOT"]
        trial=[b"H5B: TRIAL_BOOT",b"H5K: UPDATE_CANDIDATE_BOOT"]
        boot(1,base,["wrong","stage"])
        boot(2,trial,[]) # Simulate power loss/unconfirmed boot
        boot(3,base+[b"H5B: TRIAL_ROLLBACK"],["stage"])
        boot(4,trial,["confirm"])
        boot(5,[b"H5B: CONFIRMED_BOOT",b"H5K: UPDATE_CANDIDATE_BOOT"],["rollback"])
        boot(6,base,["stage"])
        with media.open("r+b") as fh:fh.seek(START*512+1024);x=fh.read(1);fh.seek(START*512+1024);fh.write(bytes([x[0]^1]))
        boot(7,base+[b"H5B: CANDIDATE_REJECTED"],[])
        final=media.read_bytes()
        assert final[:512]==initial[:512] and final[1536:START*512]==initial[1536:START*512] and final[START*512+1025:]==initial[START*512+1025:],"Unexpected media modification"
        print("PASS: real UEFI candidate trial, confirmation, automatic and manual rollback, corruption rejection, unchanged data disk")
if __name__=="__main__":main()

#!/usr/bin/env python3
"""Boot the UTM variant and prove it will not contact a renderer unpaired."""
import pathlib,tempfile,shutil,socket,subprocess,time,json
from smoke import firmware,validate
ROOT=pathlib.Path(__file__).resolve().parents[1]
def main():
    code,var=firmware()
    with tempfile.TemporaryDirectory(prefix="hi5-utm-") as tmp:
        p=pathlib.Path(tmp);v=p/"vars.fd";d=p/"data.img";q=p/"qmp.sock";log=p/"serial.log"
        shutil.copyfile(var,v);shutil.copyfile(ROOT/"dist/hi5os-data-v1.img",d)
        cmd=["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","qemu64","-m","512","-smp","1",
        "-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={v}",
        "-drive",f"if=none,id=os,format=raw,readonly=on,file={ROOT/'dist/hi5os-v0.3.4.img'}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1",
        "-drive",f"if=none,id=data,format=raw,file={d}","-device","ide-hd,bus=ide.1,drive=data,bootindex=2",
        "-netdev","user,id=n0,restrict=on","-device","e1000,netdev=n0,mac=52:54:00:12:34:56","-vga","std","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{q},server=on,wait=off"]
        proc=subprocess.Popen(cmd,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        def wait(marker,prior=0,timeout=60):
            end=time.monotonic()+timeout
            while time.monotonic()<end:
                text=log.read_bytes() if log.exists() else b""
                if marker in text[prior:]:return text
                if proc.poll() is not None or b"H5K: PANIC" in text or b"H5K: FAIL " in text:raise RuntimeError("Guest boot failure")
                time.sleep(.1)
            raise RuntimeError(f"Missing {marker!r}")
        try:
            validate(wait(b"H5K: KERNEL_READY",timeout=100))
            assert b"CHROMIUM_UTM_BUILD_16" in log.read_bytes(), "Wrong boot image or update candidate"
            with socket.socket(socket.AF_UNIX) as sock:
                sock.settimeout(10);sock.connect(str(q));stream=sock.makefile("rwb");json.loads(stream.readline())
                def call(name,args=None):
                    stream.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());stream.flush()
                    while True:
                        r=json.loads(stream.readline())
                        if "error" in r:raise RuntimeError(r["error"])
                        if "return" in r:return r["return"]
                call("qmp_capabilities")
                def key(k):
                    call("human-monitor-command",{"command-line":"sendkey "+k});time.sleep(.25)
                def enter(text):
                    key("ctrl-l")
                    for c in text:key({":":"shift-semicolon","/":"slash",".":"dot"}.get(c,c))
                    prior=len(log.read_bytes());key("ret");return prior
                key("6");wait(b"GUI_BROWSER_OPEN")
                prior=enter("hi5:engine");wait(b"CHROMIUM_UTM_ENGINE_B16",prior)
                for address in ("https://www.google.com/","bbc.co.uk/news/","http://www.bbc.co.uk/","google.co.uk","hi5:news"):
                    prior=enter(address);wait(b"CHROMIUM_PAIR_REQUIRED",prior)
                    segment=log.read_bytes()[prior:]
                    assert b"CHROMIUM_UTM_ROUTE_SELECTED" in segment and b"NET_TCP_OK" not in segment
                for address in ("bbc.com.evil.test","https://www.bbc.com/news/unknown","example.com"):
                    prior=enter(address);wait(b"CHROMIUM_UTM_UNSUPPORTED_URL",prior)
                    assert b"NET_TCP_OK" not in log.read_bytes()[prior:]
                enter("hi5:pair")
                for c in "0123456789abcdef0123456789abcdef":key(c)
                prior=len(log.read_bytes());key("ret");wait(b"CHROMIUM_PAIR_CODE_READY",prior)
                assert b"0123456789abcdef0123456789abcdef" not in log.read_bytes()
                enter("hi5:unpair")
                prior=enter("https://www.google.com/");wait(b"CHROMIUM_PAIR_REQUIRED",prior)
                assert b"NET_TCP_OK" not in log.read_bytes()[prior:]
                call("quit");proc.wait(timeout=10)
                print("PASS: identifiable B16 UTM boot, approved aliases and shortcuts, unsupported URL blocked, masked pairing and unpair without native fallback",flush=True)
        finally:
            if proc.poll() is None:proc.terminate();proc.wait(timeout=10)
            if log.exists():print(log.read_text(errors="replace")[-6000:])
if __name__=="__main__":main()

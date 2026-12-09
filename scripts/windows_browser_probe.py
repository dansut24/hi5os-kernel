#!/usr/bin/env python3
"""Read-only compatibility probe, NOT a Windows installer implementation.
Use actual vendor MSI bytes and the unchanged qualified Hi5OS Build 334.
No production changes, arbitrary Windows execution, or installed-browser claim.
"""
import pathlib, sys, tempfile, subprocess, shutil, socket, json, time, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from smoke import ROOT, firmware, validate

package=pathlib.Path(sys.argv[1])
evidence=ROOT/"evidence";evidence.mkdir(exist_ok=True)
report=evidence/"native-install-status.txt"
assert package.is_file() and package.stat().st_size>0
with package.open("rb") as f:
    assert f.read(8)==bytes.fromhex("d0cf11e0a1b11ae1"),"Vendor download is not CFB/MSI"
requests=[]
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path!="/chrome.msi":
            self.send_error(404);return
        requests.append(self.path)
        self.send_response(200)
        self.send_header("Content-Type","application/x-msi")
        self.send_header("Content-Disposition","attachment; filename=chrome.msi")
        self.send_header("Content-Length",str(package.stat().st_size))
        self.send_header("Connection","close")
        self.end_headers()
        try:
            with package.open("rb") as f:shutil.copyfileobj(f,self.wfile,65536)
        except (BrokenPipeError,ConnectionResetError):pass
        self.close_connection=True

server=ThreadingHTTPServer(("127.0.0.1",0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
log=evidence/"native-chrome-334.log"
code,var=firmware()
try:
    with tempfile.TemporaryDirectory(prefix="hi5-chrome-native-") as td:
        t=pathlib.Path(td);vars=t/"vars.fd";shutil.copyfile(var,vars);qmp=t/"qmp.sock"
        image=ROOT/"dist"/"hi5os-v0.3.4.img"
        assert image.is_file(),"Qualified artifact missing image"
        cmd=["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","max,+rdrand","-m","2048","-smp","1",
             "-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={vars}",
             "-drive",f"if=none,id=os,format=raw,readonly=on,file={image}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1",
             "-netdev","user,id=n0","-device","e1000,netdev=n0,mac=52:54:00:12:34:56",
             "-vga","std","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"]
        proc=subprocess.Popen(cmd)
        def wait(markers,seconds=60,start=0):
            end=time.monotonic()+seconds
            while time.monotonic()<end:
                data=log.read_bytes() if log.exists() else b""
                if b"H5K: FAIL " in data or b"H5K: PANIC" in data or proc.poll() is not None:raise RuntimeError("Native VM failed")
                for marker in markers:
                    if marker in data[start:]:return marker,data
                time.sleep(.1)
            raise TimeoutError(f"Missing {markers!r}")
        try:
            _,boot=wait([b"H5K: KERNEL_READY"],120);validate(boot)
            with socket.socket(socket.AF_UNIX) as sock:
                sock.settimeout(10);sock.connect(str(qmp));stream=sock.makefile("rwb");json.loads(stream.readline())
                def call(name,args=None):
                    stream.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());stream.flush()
                    while True:
                        reply=json.loads(stream.readline())
                        if "error" in reply:raise RuntimeError(reply["error"])
                        if "return" in reply:return reply["return"]
                call("qmp_capabilities")
                def key(k):call("human-monitor-command",{"command-line":"sendkey "+k});time.sleep(.20)
                def type_text(s):
                    for ch in s:key({":":"shift-semicolon","/":"slash",".":"dot"," ":"spc","-":"minus"}.get(ch,ch))
                key("6");wait([b"GUI_BROWSER_OPEN"],10);key("ctrl-l")
                type_text(f"http://10.0.2.2:{server.server_port}/chrome.msi")
                start=len(log.read_bytes());key("ret")
                marker,body=wait([b"HTTP_DOWNLOAD_FAILED",b"HTTP_DOWNLOAD_OK"],180,start)
                assert requests,"Real MSI request was not received by fixture server"
                call("screendump",{"filename":str(evidence/"native-package-intake.ppm")})
                intake="FAILED" if marker.endswith(b"FAILED") else "RECEIVED"
                if intake=="RECEIVED":
                    assert f"HTTP_DOWNLOAD_BYTES=0x{package.stat().st_size:016x}".encode() in body[start:],"Incomplete vendor payload"
                key("esc");key("4");wait([b"GUI_TERMINAL_OPEN"],10,start)
                stage=len(log.read_bytes());type_text("msiinfo");key("ret")
                inspect,_=wait([b"SHELL_MSIINFO_OK",b"SHELL_MSIINFO_FAILED"],120,stage)
                # Exercise normal Windows Installer entry command; the native shell
                # currently has no such command. This is a capability probe only.
                stage=len(log.read_bytes());type_text("msiexec /i chrome.msi");key("ret")
                command,_=wait([b"SHELL_UNKNOWN"],15,stage)
                call("screendump",{"filename":str(evidence/"native-installer-boundary.ppm")})
                key("esc");stage=len(log.read_bytes());key("6");wait([b"GUI_BROWSER_OPEN"],10,stage)
                call("screendump",{"filename":str(evidence/"native-hi5browser-still-launchable.ppm")})
                result=(f"Native baseline: Build 334, 2048 MiB, one vCPU, QEMU TCG\n"
                        f"Vendor MSI bytes: {package.stat().st_size}\n"
                        f"Package transfer: {intake}\n"
                        f"Read-only MSI inventory: {inspect.decode()}\n"
                        f"Windows Installer command: {command.decode()}\n"
                        "Chrome installation: BLOCKED (no general MSI execution engine)\n"
                        "Chrome launch: NOT TESTED (not installed)\n"
                        "Hi5Browser launch after probe: PASS\n"
                        "System default association protection: NOT TESTED (no installer ran)\n")
                report.write_text(result);print(result)
                call("quit")
            proc.wait(timeout=10)
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:proc.wait(timeout=5)
                except subprocess.TimeoutExpired:proc.kill();proc.wait()
            if log.exists():print(log.read_text(errors="replace"))
finally:
    server.shutdown();server.server_close()
# Successful boundary measurement is not successful browser installation.
raise SystemExit("Windows Chrome installation NOT qualified; see actual guest evidence.")

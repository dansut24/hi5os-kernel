"""Live Chromium frame transport to a real Hi5OS guest, local fixture only.

No arbitrary URLs, uploads, credentials, remote service or production exposure.
One disposable WebDriver session; QEMU restricted SLIRP guestfwd and isolated
network namespace are mandatory. This is a snapshot/control proof, not streaming.
"""
import base64, http.server, io, json, pathlib, re, shutil, socket, subprocess, tempfile, threading, time
from PIL import Image
from smoke import firmware, validate

WORK=pathlib.Path("/work")
BEFORE=(209,46,87)
AFTER=(42,157,88)
NAVIGATED=(36,85,164)
TYPED=(99,69,160)
SCROLLED=(184,107,36)
DIRECT=(24,88,130)
FOCUSED=(67,126,67)
DIRECT_TYPED=(120,64,153)
SIZE=(480,320)

def color_count(image,color):
    return sum(n for n,p in (image.convert("RGB").getcolors(image.width*image.height) or []) if p==color)

def run(call,js,out):
    report={"scope":"OFFLINE_LIVE_CHROMIUM_GUEST_NAVIGATION_INPUT_PROOF","native_chromium":"NOT_TESTED","public_web":"NOT_TESTED","streaming":"NOT_TESTED","state":"FAIL"}
    seen=[]
    connections=[]
    state={"clicked":False,"stage":"initial"}
    def frame(label,color):
        raw=base64.b64decode(call("GET","/screenshot"),validate=True)
        with Image.open(io.BytesIO(raw)) as im:
            im=im.convert("RGB")
            if color_count(im,color)<1000:raise RuntimeError("Expected real Chromium rendered colour missing")
            im.save(out/(label+"-chromium.png"))
            im=im.resize(SIZE,Image.NEAREST)
            buf=io.BytesIO();im.save(buf,format="PNG");data=buf.getvalue()
        if len(data)>512*1024:raise RuntimeError("Frame exceeds lab byte limit")
        (out/(label+"-transport.png")).write_bytes(data)
        return data
    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version="HTTP/1.1"
        def do_GET(self):
            seen.append(self.path)
            connections.append({"path":self.path,"peer_port":self.client_address[1]})
            try:
                if self.path=="/frame.png" and not state["clicked"]:
                    body=frame("before",BEFORE);mime="image/png"
                elif self.path=="/control" and not state["clicked"]:
                    body=b"<html><body><h1>Hi5Browser Cloud Lab</h1><p>Offline remote Chromium action</p><a href='/click'>Run remote button (Ctrl+1)</a></body></html>";mime="text/html"
                elif self.path=="/click" and not state["clicked"]:
                    element=call("POST","/element",{"using":"css selector","value":"#go"})
                    eid=element["element-6066-11e4-a52e-4f735466cecf"]
                    call("POST","/element/"+eid+"/click",{})
                    for _ in range(80):
                        if js("return document.querySelector('#result').textContent")=="Result 42":break
                        time.sleep(.1)
                    else:raise RuntimeError("Remote JS fetch/click did not complete")
                    state["clicked"]=True
                    body=frame("after",AFTER);mime="image/png";state["stage"]="clicked"
                elif self.path=="/navigate" and state["stage"]=="clicked":
                    call("POST","/navigate",{"page":"second"})
                    assert js("return document.title")=="Hi5 Navigation Lab"
                    assert js("return location.pathname")=="/second"
                    body=frame("navigated",NAVIGATED);mime="image/png";state["stage"]="navigated"
                elif self.path.startswith("/type/") and state["stage"]=="navigated":
                    value=self.path[len("/type/"):]
                    if not value or len(value)>32 or not value.isascii() or not value.isalnum():raise RuntimeError("Invalid input")
                    call("POST","/type",{"text":value})
                    assert js("return document.querySelector('#query').value")==value
                    assert js("return document.querySelector('#typed').textContent")==value
                    report["typed_value"]=value
                    body=frame("typed",TYPED);mime="image/png";state["stage"]="typed"
                elif self.path=="/scroll" and state["stage"]=="typed":
                    call("POST","/scroll",{"dy":640})
                    report["remote_scroll_y"]=js("return window.scrollY")
                    assert report["remote_scroll_y"]>=600
                    body=frame("scrolled",SCROLLED);mime="image/png";state["stage"]="scrolled"
                elif self.path=="/viewport" and state["stage"]=="scrolled":
                    call("POST","/direct",{})
                    assert js("return document.title")=="Hi5 Direct Viewport"
                    body=frame("viewport",DIRECT);mime="image/png";state["stage"]="direct"
                elif re.fullmatch(r"/v/click/\d{1,3}/\d{1,3}",self.path) and state["stage"]=="direct":
                    x,y=map(int,self.path.split("/")[-2:])
                    call("POST","/pointer",{"x":x,"y":y})
                    assert js("return document.activeElement.id")=="direct"
                    report["direct_pointer"]=[x,y]
                    body=frame("direct-focused",FOCUSED);mime="image/png";state["stage"]="focused"
                elif re.fullmatch(r"/v/key/(?:[0-9a-f]{2}|backspace|enter|tab)",self.path) and state["stage"] in ("focused","direct-typed"):
                    key=self.path.rsplit("/",1)[1]
                    call("POST","/key",{"key":key})
                    value=js("return document.querySelector('#direct').value")
                    assert js("return document.querySelector('#echo').textContent")==value
                    report["direct_typed"]=value
                    body=frame("direct-typed-"+str(len(value)),DIRECT_TYPED);mime="image/png";state["stage"]="direct-typed"
                elif self.path in ("/v/scroll/down","/v/scroll/up") and state["stage"]=="direct-typed":
                    call("POST","/direct-scroll",{"dy":640 if self.path.endswith("/down") else -640})
                    report["direct_scroll_y"]=js("return scrollY")
                    assert report["direct_scroll_y"]>=600
                    body=frame("direct-scrolled",SCROLLED);mime="image/png";state["stage"]="direct-scrolled"
                else:self.send_error(404);return
                self.send_response(200);self.send_header("Content-Type",mime)
                self.send_header("Content-Length",str(len(body)));self.send_header("Cache-Control","no-store")
                self.send_header("Connection","close");self.end_headers();self.wfile.write(body)
                self.close_connection=True
            except Exception as e:
                report["server_error"]=str(e)
                self.send_error(500)
    log=out/"cloud-guest-serial.log"
    proc=None
    try:
        assert js("return document.title")=="Hi5 Cloud Lab"
        assert js("return document.querySelector('#result').textContent")=="Waiting"
        assert "Chrome/" in js("return navigator.userAgent")
        code,var=firmware()
        with http.server.HTTPServer(("127.0.0.1",0),Handler) as server, tempfile.TemporaryDirectory(prefix="hi5-cloud-guest-") as temp:
            thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
            try:
                tmp=pathlib.Path(temp);data=tmp/"data.img";vars=tmp/"vars.fd";qmp=tmp/"qmp.sock"
                shutil.copyfile(WORK/"dist/hi5os-data-v1.img",data);shutil.copyfile(var,vars)
                # A persistent QEMU chardev cannot reopen after HTTP Connection: close.
                # Spawn a new loopback-only relay for each guest TCP connection.
                forward=f"cmd:/usr/bin/python3 /tests/hi5_chromium_guest.py --forward {server.server_port}"
                report["forwarding"]="per_connection_loopback_relay"
                cmd=["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","qemu64","-m","512","-smp","1",
                    "-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={vars}",
                    "-drive",f"if=none,id=os,format=raw,readonly=on,file={WORK/'dist/hi5os-v0.3.4.img'}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1",
                    "-drive",f"if=none,id=data,format=raw,file={data}","-device","ide-hd,bus=ide.1,drive=data,bootindex=2",
                    "-netdev",f"user,id=n0,restrict=on,guestfwd=tcp:10.0.2.200:8080-{forward}","-device","e1000,netdev=n0,mac=52:54:00:12:34:56",
                    "-vga","std","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"]
                (out/"cloud-qemu-command.json").write_text(json.dumps(cmd,indent=2))
                with (out/"cloud-qemu.log").open("wb") as qlog:
                    proc=subprocess.Popen(cmd,stdout=qlog,stderr=subprocess.STDOUT)
                    def wait(marker,prior=0,timeout=60):
                        end=time.monotonic()+timeout
                        while time.monotonic()<end:
                            content=log.read_bytes() if log.exists() else b""
                            if marker in content[prior:]:return content
                            if proc.poll() is not None or b"H5K: FAIL " in content or b"H5K: PANIC" in content:
                                raise RuntimeError(f"Guest failed before {marker!r}")
                            if report.get("server_error"):raise RuntimeError(report["server_error"])
                            time.sleep(.1)
                        raise RuntimeError(f"Missing guest marker {marker!r}")
                    validate(wait(b"H5K: KERNEL_READY",timeout=100))
                    with socket.socket(socket.AF_UNIX) as sock:
                        sock.settimeout(10);sock.connect(str(qmp));stream=sock.makefile("rwb");json.loads(stream.readline())
                        def qcall(name,args=None):
                            stream.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());stream.flush()
                            while True:
                                line=stream.readline()
                                if not line:raise RuntimeError("QMP disconnected")
                                reply=json.loads(line)
                                if "error" in reply:raise RuntimeError(reply["error"])
                                if "return" in reply:return reply["return"]
                        qcall("qmp_capabilities")
                        def key(k):
                            result=qcall("human-monitor-command",{"command-line":"sendkey "+k})
                            if result and any(v in result.lower() for v in ("invalid","unknown","error")):raise RuntimeError(result)
                            time.sleep(.3)
                        def go(path,marker):
                            key("ctrl-l")
                            for ch in "http://10.0.2.200:8080"+path:
                                key({":":"shift-semicolon","/":"slash",".":"dot","-":"minus"}.get(ch,ch))
                            prior=len(log.read_bytes());key("ret");wait(marker,prior)
                        def pixels(label,color):
                            time.sleep(1)
                            f=out/(label+"-guest.ppm")
                            qcall("screendump",{"filename":str(f)})
                            with Image.open(f) as im:
                                count=color_count(im,color)
                                if count<300:raise RuntimeError(f"Guest framebuffer did not contain expected remote pixels: {count}")
                                im.save(out/(label+"-guest.png"))
                            return count
                        key("6");wait(b"GUI_BROWSER_OPEN",timeout=10)
                        marker=b"BROWSER_IMAGE_READY=480x320"
                        go("/frame.png",marker)
                        report["before_guest_pixels"]=pixels("before",BEFORE)
                        go("/control",b"BROWSER_PAGE_RENDERED")
                        prior=len(log.read_bytes());key("ctrl-1");wait(marker,prior)
                        report["after_guest_pixels"]=pixels("after",AFTER)
                        assert b"BROWSER_LINK_OPENED" in log.read_bytes()[prior:]
                        assert seen.count("/click")==1 and state["clicked"] and "/frame.png" in seen and "/control" in seen
                        assert js("return document.querySelector('#result').textContent")=="Result 42"
                        go("/navigate",marker)
                        report["navigation_guest_pixels"]=pixels("navigated",NAVIGATED)
                        go("/type/hi5browser",marker)
                        report["typing_guest_pixels"]=pixels("typed",TYPED)
                        assert report["typed_value"]=="hi5browser"
                        go("/scroll",marker)
                        report["scroll_guest_pixels"]=pixels("scrolled",SCROLLED)
                        assert state["stage"]=="scrolled"
                        assert seen==["/frame.png","/control","/click","/navigate","/type/hi5browser","/scroll"],seen
                        print("PASS: guest-driven Chromium navigation, actual keyboard input and mouse wheel with independent framebuffer checks",flush=True)
                        go("/viewport",marker)
                        geometry=re.findall(rb"CHROMIUM_VIEWPORT=(\d+),(\d+),(\d+),(\d+),(\d+),(\d+)",log.read_bytes())
                        if not geometry:raise RuntimeError("Missing native viewport geometry")
                        vx,vy,vw,vh,mx,my=map(int,geometry[-1])
                        report["direct_initial_pixels"]=pixels("viewport",DIRECT)
                        tx,ty=vx+vw//2,vy+vh//2
                        # Actual guest PS/2 pointer movement, not an address-bar action.
                        for _ in range(20):
                            if abs(mx-tx)<=3 and abs(my-ty)<=3:break
                            dx=max(-80,min(80,tx-mx));dy=max(-80,min(80,ty-my))
                            prior=len(log.read_bytes())
                            qcall("human-monitor-command",{"command-line":f"mouse_move {dx} {dy}"})
                            data=wait(b"CHROMIUM_POINTER_POS=",prior,timeout=5);time.sleep(.2)
                            mx,my=map(int,re.findall(rb"CHROMIUM_POINTER_POS=(\d+),(\d+)",log.read_bytes())[-1])
                        else:raise RuntimeError(f"Pointer not positioned: {(mx,my)} target {(tx,ty)}")
                        prior=len(log.read_bytes())
                        qcall("human-monitor-command",{"command-line":"mouse_button 1"})
                        time.sleep(.2);qcall("human-monitor-command",{"command-line":"mouse_button 0"})
                        wait(b"CHROMIUM_FRAME_UPDATED",prior)
                        assert b"CHROMIUM_POINTER_FORWARDED" in log.read_bytes()[prior:]
                        report["direct_focus_pixels"]=pixels("direct-focused",FOCUSED)
                        for k in "hi5":
                            prior=len(log.read_bytes());key(k);wait(b"CHROMIUM_FRAME_UPDATED",prior)
                        assert report["direct_typed"]=="hi5"
                        report["direct_typed_pixels"]=pixels("direct-typed-final",DIRECT_TYPED)
                        prior=len(log.read_bytes());key("pgdn");wait(b"CHROMIUM_FRAME_UPDATED",prior)
                        report["direct_scroll_pixels"]=pixels("direct-scrolled",SCROLLED)
                        assert seen[-6:]==["/viewport",next(p for p in seen if p.startswith("/v/click/")),"/v/key/68","/v/key/69","/v/key/35","/v/scroll/down"],seen
                        print("PASS: native Hi5Browser viewport mouse click, physical guest key events and PageDown drive actual Chromium with pixel verification",flush=True)
                        qcall("quit");proc.wait(timeout=10)
                        report["state"]="PASS"
                        print("PASS: real Chromium remote rendering -> Hi5OS guest frame -> guest input -> actual remote JS -> updated guest frame",flush=True)
            finally:
                if proc is not None and proc.poll() is None:
                    proc.terminate()
                    try:proc.wait(timeout=10)
                    except subprocess.TimeoutExpired:proc.kill();proc.wait()
                server.shutdown();thread.join(timeout=5)
    finally:
        report["guest_http_requests"]=seen
        report["guest_connections"]=connections
        (out/"cloud-proof.json").write_text(json.dumps(report,indent=2))
    return report


def forward_one(port):
    """One QEMU guestfwd connection; forward only to the fixed local fixture."""
    import os, select, sys
    if not 1 <= port <= 65535:
        raise ValueError("Invalid local fixture port")
    with socket.create_connection(("127.0.0.1",port),timeout=10) as upstream:
        upstream.settimeout(30)
        guest_open=True
        while True:
            readable,_,_=select.select([upstream,0] if guest_open else [upstream],[],[],30)
            if not readable:
                raise TimeoutError("Local fixture relay idle timeout")
            if upstream in readable:
                data=upstream.recv(65536)
                if not data:
                    return
                sys.stdout.buffer.write(data)
                sys.stdout.buffer.flush()
            if guest_open and 0 in readable:
                data=os.read(0,65536)
                if data:
                    upstream.sendall(data)
                else:
                    guest_open=False
                    upstream.shutdown(socket.SHUT_WR)


if __name__=="__main__":
    import sys
    if len(sys.argv)!=3 or sys.argv[1]!="--forward":
        raise SystemExit("Internal loopback relay only")
    forward_one(int(sys.argv[2]))

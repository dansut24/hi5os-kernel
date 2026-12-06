#!/usr/bin/env python3
"""Disposable public Chromium -> Hi5OS proof. No public proxy or production credentials."""
import argparse, concurrent.futures, http.server, io, json, pathlib, re, shutil, socket, subprocess, sys, tempfile, threading, time
from urllib.parse import urlsplit
from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright
from smoke import firmware,validate

ROOT=pathlib.Path(__file__).resolve().parents[1]
OUT=None
MANUAL=False
SITES={
    "google":"https://www.google.com/",
    "search":"https://www.google.com/search?q=bbc+news",
    "images":"https://www.google.com/search?q=mountains&tbm=isch",
    "bbc":"https://www.bbc.com/",
    "news":"https://www.bbc.com/news",
}
SUFFIXES=("google.com","gstatic.com","googleusercontent.com","googleapis.com","bbc.com","bbc.co.uk","bbci.co.uk","bbcimg.co.uk","bbcstatic.com")
def permitted(url):
    try:
        u=urlsplit(url);host=u.hostname or ""
        return u.scheme=="https" and u.port in (443,None) and not u.username and not u.password and any(host==s or host.endswith("."+s) for s in SUFFIXES)
    except ValueError:return False

def run():
    OUT.mkdir(parents=True,exist_ok=True)
    report={"scope":"PUBLIC_CHROMIUM_RENDERER_REAL_HI5OS_GUEST","state":"FAIL","native_chromium":"NOT_TESTED","production_security":"NOT_TESTED","sites":{},"requests":[]}
    state={};proc=None
    with concurrent.futures.ThreadPoolExecutor(max_workers=1) as executor:
        def start():
            pw=sync_playwright().start();state["pw"]=pw
            browser=pw.chromium.launch(headless=True,chromium_sandbox=True);state["browser"]=browser
            context=browser.new_context(viewport={"width":960,"height":640},ignore_https_errors=False,accept_downloads=False,service_workers="block")
            state["context"]=context
            def route_policy(route):
                url=route.request.url
                host=urlsplit(url).hostname or ""
                # Keep the interactive lab read-only and disallow account/payment hosts.
                blocked=host.split(".")[0] in ("accounts","myaccount","payments","pay","signin","login")
                allowed=permitted(url) and (not MANUAL or (not blocked and route.request.method in ("GET","HEAD")))
                route.continue_() if allowed else route.abort()
            context.route("**/*",route_policy)
            page=context.new_page();page.set_default_timeout(15000);state["page"]=page
            report["browser_version"]=browser.version
        def capture(label):
            page=state["page"]
            raw=page.screenshot(timeout=15000,animations="disabled")
            (OUT/(label+"-chromium.png")).write_bytes(raw)
            with Image.open(io.BytesIO(raw)) as im:
                image=im.convert("RGB").resize((480,320),Image.NEAREST)
                image.save(OUT/(label+"-transport.png"))
                buf=io.BytesIO();image.save(buf,format="PNG")
            body=buf.getvalue()
            if len(body)>512*1024:raise RuntimeError("Frame exceeds lab byte limit")
            return body
        def navigate(name):
            page=state["page"];response=page.goto(SITES[name],wait_until="domcontentloaded",timeout=35000);page.wait_for_timeout(1500)
            data=page.evaluate("""() => ({url:location.href,title:document.title,text:(document.body?.innerText||'').slice(0,1600),
             images:document.images.length,decodedImages:Array.from(document.images).filter(i=>i.complete&&i.naturalWidth>0).length,
             userAgent:navigator.userAgent,scrollY:scrollY})""")
            data["http_status"]=response.status if response else None
            if not permitted(data["url"]) or "Chrome/" not in data["userAgent"]:raise RuntimeError("Unexpected browser destination or identity")
            challenge="/sorry/" in data["url"] or "unusual traffic" in data["text"].lower() or "consent.google." in data["url"]
            if challenge:data["site_status"]="BLOCKED_BY_SITE"
            elif data["http_status"]!=200:data["site_status"]="HTTP_ERROR"
            elif name in ("bbc","news") and "BBC" in data["title"] and data["decodedImages"]>0 and len(data["text"])>200:data["site_status"]="CONTENT_OBSERVED"
            elif name=="google" and data["title"]=="Google":data["site_status"]="CONTENT_OBSERVED"
            else:data["site_status"]="OBSERVATION_ONLY"
            report["sites"][name]=data;state["name"]=name
            print(name,data["site_status"],data["http_status"],data["title"],flush=True)
            return capture(name)
        def action(path):
            page=state["page"]
            if MANUAL:
                if not state.get("name"):raise RuntimeError("Navigate to an approved website first")
                if not permitted(page.url):raise RuntimeError("Page left approved origins; navigate again")
                if path.startswith("/v/click/"):
                    x,y=map(int,path.split("/")[-2:])
                    if not (0<=x<480 and 0<=y<320):raise RuntimeError("Pointer bounds")
                    # Avoid interactive credential fields and form submissions in this local lab.
                    allowed=page.evaluate("""([x,y]) => {
                      const e=document.elementFromPoint(x,y);if(!e)return false;
                      const f=e.closest('input,textarea,select,button,[contenteditable],a');
                      if(!f)return true;
                      if(f.matches('a'))return !f.hasAttribute('download');
                      if(f.matches('input,textarea'))return f.name==='q'&&(f.type==='text'||f.type==='search'||f.tagName==='TEXTAREA');
                      return !f.closest('form')||!!f.closest('form')?.querySelector('[name=q]');
                    }""",[x*2+1,y*2+1])
                    if not allowed:raise RuntimeError("Sensitive or unsupported input control blocked")
                    page.mouse.click(x*2+1,y*2+1)
                elif path.startswith("/v/key/"):
                    active=page.evaluate("""() => {const e=document.activeElement;return !!e&&e.name==='q'&&e.matches('textarea,input[type=text],input[type=search],input:not([type])')}""")
                    if not active or not (urlsplit(page.url).hostname or "").endswith("google.com"):
                        raise RuntimeError("Only the Google search field accepts text in this lab")
                    key=path.rsplit("/",1)[1]
                    if key in ("backspace","enter","tab"):page.keyboard.press({"backspace":"Backspace","enter":"Enter","tab":"Tab"}[key])
                    else:
                        n=int(key,16)
                        if not 32<=n<=126:raise RuntimeError("Key bounds")
                        page.keyboard.type(chr(n))
                elif path in ("/v/scroll/down","/v/scroll/up"):
                    page.mouse.move(700,400);page.mouse.wheel(0,640 if path.endswith("/down") else -640)
                else:raise RuntimeError("Manual command not allowed")
                page.wait_for_timeout(350)
                if not permitted(page.url):raise RuntimeError("Navigation outside approved origins blocked")
                return capture("manual-latest")
            if state.get("name")!="news":raise RuntimeError("Only BBC News input trial permitted")
            if path.startswith("/v/click/"):
                # For qualification, focus by clicking an inert point only. No remote
                # navigation or arbitrary form input is allowed in this public trial.
                x,y=map(int,path.split("/")[-2:])
                if not (0<=x<480 and 0<=y<320):raise RuntimeError("Pointer bounds")
                page.mouse.move(x*2+1,y*2+1);return capture("news-focus")
            if path=="/v/scroll/down":
                before=page.evaluate("scrollY");page.mouse.move(700,400);page.mouse.wheel(0,640)
                page.wait_for_function("(before) => scrollY > before + 100",arg=before,timeout=10000)
                report["scroll_before"]=before;report["scroll_after"]=page.evaluate("scrollY")
                return capture("news-scroll")
            raise RuntimeError("Public test command not allowed")
        class Handler(http.server.BaseHTTPRequestHandler):
            protocol_version="HTTP/1.1"
            def do_GET(self):
                report["requests"].append(self.path)
                try:
                    if self.path.startswith("/site/") and self.path[6:] in SITES:
                        body=executor.submit(navigate,self.path[6:]).result(timeout=50)
                    elif re.fullmatch(r"/v/click/\d{1,3}/\d{1,3}",self.path) or self.path=="/v/scroll/down" or (MANUAL and (self.path=="/v/scroll/up" or re.fullmatch(r"/v/key/(?:[0-9a-f]{2}|backspace|enter|tab)",self.path))):
                        body=executor.submit(action,self.path).result(timeout=25)
                    else:self.send_error(404);return
                    self.send_response(200);self.send_header("Content-Type","image/png")
                    self.send_header("Content-Length",str(len(body)));self.send_header("Cache-Control","no-store")
                    self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True
                except Exception as exc:
                    report["server_error"]=str(exc);self.send_error(500)
        def close():
            try:
                if "browser" in state:state["browser"].close()
            finally:
                if "pw" in state:state["pw"].stop()
        try:
            executor.submit(start).result(timeout=90)
            code,var=firmware()
            with http.server.HTTPServer(("127.0.0.1",0),Handler) as server,tempfile.TemporaryDirectory(prefix="hi5-public-") as temp:
                thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
                try:
                    tmp=pathlib.Path(temp);data=tmp/"data.img";vars=tmp/"vars.fd";qmp=tmp/"qmp.sock";log=OUT/"public-guest-serial.log"
                    shutil.copyfile(ROOT/"dist/hi5os-data-v1.img",data);shutil.copyfile(var,vars)
                    relay=f"cmd:/usr/bin/python3 {ROOT/'scripts/hi5_chromium_guest.py'} --forward {server.server_port}"
                    cmd=["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","qemu64","-m","512","-smp","1",
                         "-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={vars}",
                         "-drive",f"if=none,id=os,format=raw,readonly=on,file={ROOT/'dist/hi5os-v0.3.4.img'}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1",
                         "-drive",f"if=none,id=data,format=raw,file={data}","-device","ide-hd,bus=ide.1,drive=data,bootindex=2",
                         "-netdev",f"user,id=n0,restrict=on,guestfwd=tcp:10.0.2.200:8080-{relay}","-device","e1000,netdev=n0,mac=52:54:00:12:34:56",
                         "-vga","std","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"]
                    if MANUAL:
                        cmd[cmd.index("-display")+1]="gtk"
                        cmd[cmd.index("-m")+1]="2048"
                        cmd[cmd.index("-smp")+1]="2"
                    (OUT/"qemu-command.json").write_text(json.dumps(cmd,indent=2))
                    with (OUT/"qemu.log").open("wb") as qlog:
                        proc=subprocess.Popen(cmd,stdout=qlog,stderr=subprocess.STDOUT)
                        def wait(marker,prior=0,timeout=85):
                            end=time.monotonic()+timeout
                            while time.monotonic()<end:
                                text=log.read_bytes() if log.exists() else b""
                                if marker in text[prior:]:return text
                                if proc.poll() is not None or b"H5K: FAIL " in text or b"H5K: PANIC" in text:raise RuntimeError("Guest failed")
                                if report.get("server_error"):raise RuntimeError(report["server_error"])
                                if b"CHROMIUM_PUBLIC_FRAME_FAILED" in text[prior:] or b"CHROMIUM_ACTION_FAILED" in text[prior:]:raise RuntimeError("Guest frame failed")
                                time.sleep(.1)
                            raise RuntimeError(f"Missing marker {marker!r}")
                        validate(wait(b"H5K: KERNEL_READY",timeout=100))
                        if MANUAL and not MANUAL_SMOKE:
                            print("Hi5OS ready. Open Hi5Browser; enter an approved URL. Close QEMU to end the disposable session.",flush=True)
                            proc.wait()
                            report["state"]="MANUAL_SESSION_ENDED"
                            return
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
                            def hmp(command):
                                result=qcall("human-monitor-command",{"command-line":command})
                                if result and any(v in result.lower() for v in ("invalid","unknown","error")):raise RuntimeError(result)
                            def key(k):
                                hmp("sendkey "+k);time.sleep(.3)
                            def geometry():
                                g=re.findall(rb"CHROMIUM_VIEWPORT=(\d+),(\d+),(\d+),(\d+),(\d+),(\d+)",log.read_bytes())
                                if not g:raise RuntimeError("Missing native viewport")
                                return tuple(map(int,g[-1]))
                            def pixels(label):
                                time.sleep(.7);vx,vy,w,h,_,_=geometry()
                                f=OUT/(label+"-guest.ppm");qcall("screendump",{"filename":str(f)})
                                with Image.open(f) as actual,Image.open(OUT/(label+"-transport.png")) as expected:
                                    actual=actual.convert("RGB");actual.save(OUT/(label+"-guest.png"))
                                    crop=actual.crop((vx,vy,vx+w,vy+h))
                                    # Match the native top-left nearest-neighbour pixel sampling exactly.
                                    expected=expected.convert("RGB")
                                    reference=Image.new("RGB",(w,h));reference.putdata([expected.getpixel((x*480//w,y*320//h)) for y in range(h) for x in range(w)])
                                    a=list(crop.getdata());b=list(reference.getdata())
                                    nonwhite=[i for i,v in enumerate(b) if max(v)-min(v)>12 or max(v)<210]
                                    matches=sum(max(abs(c-d) for c,d in zip(a[i],b[i]))<=4 for i in nonwhite)
                                    ratio=matches/max(1,len(nonwhite))
                                    if len(nonwhite)<100 or ratio<.85:raise RuntimeError(f"Guest content mismatch {label}: {matches}/{len(nonwhite)} ({ratio:.3f})")
                                    return {"nonwhite_pixels":len(nonwhite),"matching_pixels":matches,"ratio":ratio}
                            key("6");wait(b"GUI_BROWSER_OPEN",timeout=10)
                            for name,url in SITES.items():
                                key("ctrl-l")
                                for ch in url:
                                    key({":":"shift-semicolon","/":"slash",".":"dot","-":"minus","?":"shift-slash","=":"equal","+":"shift-equal","&":"shift-7"}.get(ch,ch))
                                prior=len(log.read_bytes());key("ret");wait(b"CHROMIUM_PUBLIC_FRAME_READY",prior)
                                report["sites"][name]["guest_pixels"]=pixels(name)
                                print("PASS: real guest public viewport",name,flush=True)
                            vx,vy,w,h,mx,my=geometry();tx,ty=vx+w//2,vy+h//2
                            positions=re.findall(rb"CHROMIUM_POINTER_POS=(\d+),(\d+)",log.read_bytes())
                            if positions:mx,my=map(int,positions[-1])
                            for _ in range(20):
                                if abs(mx-tx)<=3 and abs(my-ty)<=3:break
                                dx=max(-80,min(80,tx-mx));dy=max(-80,min(80,ty-my));prior=len(log.read_bytes())
                                hmp(f"mouse_move {dx} {dy}");wait(b"CHROMIUM_POINTER_POS=",prior,timeout=5);time.sleep(.2)
                                mx,my=map(int,re.findall(rb"CHROMIUM_POINTER_POS=(\d+),(\d+)",log.read_bytes())[-1])
                            else:raise RuntimeError("Pointer positioning failed")
                            prior=len(log.read_bytes());hmp("mouse_button 1");time.sleep(.2);hmp("mouse_button 0");wait(b"CHROMIUM_FRAME_UPDATED",prior)
                            report["focus_pixels"]=pixels("news-focus")
                            prior=len(log.read_bytes());key("pgdn");wait(b"CHROMIUM_FRAME_UPDATED",prior)
                            report["scroll_pixels"]=pixels("news-scroll")
                            assert report["scroll_after"]>report["scroll_before"]+100
                            assert report["sites"]["news"]["site_status"]=="CONTENT_OBSERVED"
                            assert report["sites"]["bbc"]["site_status"]=="CONTENT_OBSERVED"
                            qcall("quit");proc.wait(timeout=10)
                            report["state"]="PASS_TRANSPORT_PUBLIC_CONTENT_OBSERVATIONS"
                            print("PASS: allowlisted public Chromium frames in actual Hi5OS and BBC News scrolling",flush=True)
                finally:
                    if proc is not None and proc.poll() is None:
                        proc.terminate()
                        try:proc.wait(timeout=10)
                        except subprocess.TimeoutExpired:proc.kill();proc.wait()
                    server.shutdown();thread.join(timeout=5)
        except Exception as exc:
            report["error"]=str(exc);raise
        finally:
            (OUT/"public-guest-report.json").write_text(json.dumps(report,indent=2))
            executor.submit(close).result(timeout=30)

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output",type=pathlib.Path)
    parser.add_argument("--manual",action="store_true",help="open local graphical QEMU test VM")
    args=parser.parse_args()
    OUT=args.output.resolve();MANUAL=args.manual
    if MANUAL and (" " in str(ROOT) or "," in str(ROOT)):
        parser.error("Extract the lab to a directory without spaces or commas")
    run()

#!/usr/bin/env python3
"""Single-session, loopback-only UTM Chromium test worker; NOT a public proxy.

An external HTTPS reverse proxy and independent restricted egress are required.
The worker does not establish that isolation itself. Do not deploy on a shared
production machine without separately qualifying resource and network isolation.
"""
import argparse, collections, hmac, http.server, io, os, pathlib, re, secrets, time
from urllib.parse import urlsplit
PREFIX="/hi5browser-lab/v1/"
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
        return u.scheme=="https" and u.port in (443,None) and not u.username and not u.password and host.split(".")[0] not in ("accounts","myaccount","payments","pay","signin","login") and any(host==s or host.endswith("."+s) for s in SUFFIXES)
    except ValueError:return False

def parse_action(path):
    if not path.startswith(PREFIX):return None
    p=path[len(PREFIX):]
    if p.startswith("site/") and p[5:] in SITES:return ("site",p[5:])
    m=re.fullmatch(r"site/([a-z]+)/fit/([0-9]{3,4})/([0-9]{3,4})",p)
    if m:
        name,w,h=m.group(1),int(m.group(2)),int(m.group(3))
        if name in SITES and 320<=w<=1024 and 200<=h<=768:return ("site_fit",(name,w,h))
        return None
    m=re.fullmatch(r"v/resize/([0-9]{3,4})/([0-9]{3,4})",p)
    if m:
        w,h=map(int,m.groups())
        if 320<=w<=1024 and 200<=h<=768:return ("resize",(w,h))
        return None
    m=re.fullmatch(r"v/point/([0-9]{1,4})/([0-9]{1,3})",p)
    if m:
        x,y=map(int,m.groups())
        if 0<=x<1024 and 0<=y<768:return ("point",(x,y))
        return None
    if p in ("v/scroll/up","v/scroll/down"):return ("scroll",p.rsplit("/",1)[1])
    m=re.fullmatch(r"v/click/(\d{1,3})/(\d{1,3})",p)
    if m:
        x,y=map(int,m.groups())
        if 0<=x<480 and 0<=y<320:return ("click",(x,y))
    m=re.fullmatch(r"v/key/(backspace|enter|tab|[0-9a-f]{2})",p)
    if m:
        key=m.group(1)
        if key in ("backspace","enter","tab") or 32<=int(key,16)<=126:return ("key",key)
    return None

class Renderer:
    def __init__(self,proxy=None):
        self.proxy=proxy
        self.frame_size=(480,320)
        self.fitted=False
        self.pw=self.browser=self.context=self.page=None
    def start(self):
        from playwright.sync_api import sync_playwright
        self.pw=sync_playwright().start()
        # A network-less worker may reach only the local relay to the external allowlisted proxy.
        opts={"headless":True,"chromium_sandbox":True}
        if self.proxy:
            if self.proxy!="http://127.0.0.1:18744":raise ValueError("Unexpected local proxy")
            opts["proxy"]={"server":self.proxy,"bypass":"<-loopback>"}
            opts["args"]=["--disable-quic","--force-webrtc-ip-handling-policy=disable_non_proxied_udp"]
        self.browser=self.pw.chromium.launch(**opts)
        self.context=self.browser.new_context(viewport={"width":960,"height":640},ignore_https_errors=False,accept_downloads=False,service_workers="block")
        self.context.route("**/*",lambda r:r.continue_() if r.request.method in ("GET","HEAD") and permitted(r.request.url) else r.abort())
        self.page=self.context.new_page();self.page.set_default_timeout(10000)
        self.context.on("page",lambda p:p.close() if p!=self.page else None)
    def close(self):
        try:
            if self.browser:self.browser.close()
        finally:
            if self.pw:self.pw.stop()
            self.pw=self.browser=self.context=self.page=None
    def render(self,action):
        from PIL import Image
        kind,value=action
        if self.page is None:
            if kind not in ("site","site_fit"):raise ValueError("Navigate first")
            self.start()
        page=self.page
        if kind in ("site","site_fit"):
            if kind=="site":
                self.fitted=False;self.frame_size=(480,320)
                page.set_viewport_size({"width":960,"height":640})
                name=value
            else:
                name,w,h=value
                self.fitted=True;self.frame_size=(w,h)
                page.set_viewport_size({"width":w,"height":h})
            page.goto(SITES[name],wait_until="domcontentloaded",timeout=25000)
        else:
            if not permitted(page.url):raise ValueError("Navigation outside approved origins")
            if kind=="resize":
                if not self.fitted:raise ValueError("Fitted viewport not negotiated")
                w,h=value
                page.set_viewport_size({"width":w,"height":h})
                self.frame_size=(w,h)
            elif kind in ("click","point"):
                x,y=value
                if kind=="point":
                    if not self.fitted or not (0<=x<self.frame_size[0] and 0<=y<self.frame_size[1]):raise ValueError("Pointer outside current viewport")
                else:
                    viewport=page.viewport_size
                    x=(2*x+1)*viewport["width"]//960
                    y=(2*y+1)*viewport["height"]//640
                allowed=page.evaluate("""([x,y])=>{const e=document.elementFromPoint(x,y);
                    if(!e)return false;const f=e.closest('input,textarea,select,button,[contenteditable],a');
                    if(!f)return true;if(f.matches('a'))return !f.hasAttribute('download');
                    if(f.matches('input,textarea'))return f.name==='q'&&(f.type==='text'||f.type==='search'||f.tagName==='TEXTAREA');
                    return !f.closest('form')||!!f.closest('form')?.querySelector('[name=q]');}""",[x,y])
                if not allowed:raise ValueError("Unsupported input control")
                page.mouse.click(x,y)
            elif kind=="key":
                active=page.evaluate("""()=>{const e=document.activeElement;return !!e&&e.name==='q'&&e.matches('textarea,input[type=text],input[type=search],input:not([type])')}""")
                host=urlsplit(page.url).hostname or ""
                if not active or not (host=="google.com" or host.endswith(".google.com")):raise ValueError("Only Google search accepts input")
                if value in ("backspace","enter","tab"):page.keyboard.press({"backspace":"Backspace","enter":"Enter","tab":"Tab"}[value])
                else:page.keyboard.type(chr(int(value,16)))
            elif kind=="scroll":page.mouse.move(700,400);page.mouse.wheel(0,640 if value=="down" else -640)
        page.wait_for_timeout(500)
        if not permitted(page.url):raise ValueError("Navigation outside approved origins")
        raw=page.screenshot(timeout=12000,animations="disabled")
        with Image.open(io.BytesIO(raw)) as im:
            image=im.convert("RGB")
            if image.size!=self.frame_size:image=image.resize(self.frame_size,Image.NEAREST)
            buf=io.BytesIO();image.save(buf,format="PNG")
            data=buf.getvalue()
            # Preserve dimensions and pixel mapping under the unchanged wire cap.
            # Photo-heavy pages use a bounded palette rather than silently cropping.
            if self.fitted and len(data)>512*1024:
                for colors in (256,128,64,32,16):
                    buf=io.BytesIO();image.quantize(colors=colors,method=Image.Quantize.FASTOCTREE,dither=Image.Dither.NONE).save(buf,format="PNG",optimize=True)
                    data=buf.getvalue()
                    if len(data)<=512*1024:break
        if len(data)>512*1024:raise ValueError("Frame limit")
        return data

class Server(http.server.HTTPServer):
    allow_reuse_address=True
    def __init__(self,port,token,renderer,ttl=1800):
        if not re.fullmatch(r"[0-9a-f]{32}",token) or not 1<=ttl<=1800:raise ValueError("Invalid token or lifetime")
        self.token="Bearer "+token;self.renderer=renderer;self.expires=time.monotonic()+ttl
        self.actions=collections.deque();super().__init__(("127.0.0.1",port),Handler);self.timeout=1
    def get_request(self):
        conn,addr=super().get_request();conn.settimeout(5);return conn,addr

class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version="HTTP/1.1"
    def log_message(self,*args):pass # Do not log credentials, queries, or input.
    def reply(self,status,body=b"",mime="text/plain"):
        self.send_response(status);self.send_header("Content-Type",mime);self.send_header("Content-Length",str(len(body)))
        self.send_header("Cache-Control","no-store");self.send_header("X-Content-Type-Options","nosniff")
        self.send_header("Connection","close");self.end_headers()
        if body:self.wfile.write(body)
        self.close_connection=True
    def do_GET(self):self.reply(405)
    def do_POST(self):
        supplied=self.headers.get_all("Authorization",[])
        if len(supplied)!=1 or not hmac.compare_digest(supplied[0].encode("utf-8"),self.server.token.encode("ascii")):
            self.reply(401);return
        if time.monotonic()>=self.server.expires:self.reply(410);return
        if self.headers.get_all("Content-Length",[])!=["0"] or self.headers.get("Transfer-Encoding") is not None:
            self.reply(400);return
        action=parse_action(self.path)
        if action is None:self.reply(404);return
        now=time.monotonic()
        while self.server.actions and now-self.server.actions[0]>60:self.server.actions.popleft()
        if len(self.server.actions)>=120:self.reply(429);return
        self.server.actions.append(now)
        try:
            data=self.server.renderer.render(action)
            if not data.startswith(b"\x89PNG\r\n\x1a\n") or len(data)>512*1024:raise ValueError("Invalid frame")
        except ValueError:self.reply(422);return
        except Exception:self.reply(502);return
        self.reply(200,data,"image/png")

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--port",type=int,default=18743);p.add_argument("--token-file",type=pathlib.Path,required=True);p.add_argument("--ttl",type=int,default=1800)
    p.add_argument("--isolated-egress-confirmed",action="store_true",help="operator attests independently configured network isolation")
    a=p.parse_args()
    if os.geteuid()==0 or not a.isolated_egress_confirmed:raise SystemExit("Non-root service and independent egress isolation required")
    if a.token_file.stat().st_mode & 0o077:raise SystemExit("Token file must be owner-only")
    token=a.token_file.read_text().strip()
    renderer=Renderer()
    with Server(a.port,token,renderer,a.ttl) as server:
        print("UTM lab loopback ready; single expiring session",flush=True)
        try:
            while time.monotonic()<server.expires:server.handle_request()
        finally:renderer.close()

if __name__=="__main__":main()

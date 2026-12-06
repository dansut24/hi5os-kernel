#!/usr/bin/env python3
"""Chromium reference and real Hi5OS guest qualification, kept separate."""
import argparse, base64, concurrent.futures, http.server, json, os, pathlib, threading
from playwright.sync_api import sync_playwright

FIXTURE=b"""<!doctype html><html><head><meta charset="utf-8"><title>Hi5 Cloud Lab</title>
<style>html,body{margin:0;min-height:100%;background:#d12e57;color:white;font:24px sans-serif}
main{display:grid;grid-template-columns:1fr 1fr;gap:12px;padding:24px}
button{font:24px sans-serif;padding:16px}p{padding:12px}</style></head>
<body><main><button id="go">Remote action</button><p id="result">Waiting</p></main>
<svg width="64" height="32"><rect width="64" height="32" fill="green"/></svg><canvas id="canvas" width="64" height="32"></canvas>
<script>document.cookie="hi5fixture=verified; SameSite=Lax; Path=/";localStorage.setItem("hi5fixture","verified");
const c=document.querySelector("#canvas").getContext("2d");c.fillStyle="#ff0000";c.fillRect(0,0,64,32);
document.querySelector('#go').addEventListener('click',async()=>{
const data=await(await fetch('/data')).json();
document.querySelector('#result').textContent='Result '+data.value;
document.documentElement.style.background='#2a9d58';document.body.style.background='#2a9d58';
});</script></body></html>"""

SECOND=b"""<!doctype html><html><head><meta charset="utf-8"><title>Hi5 Navigation Lab</title>
<style>html,body{margin:0;background:#2455a4;color:white;font:24px sans-serif}
section{height:640px;padding:24px;box-sizing:border-box}input{font:24px sans-serif}
#lower{background:#b86b24}</style></head><body><section><h1>Chromium navigation</h1>
<input id="query" autocomplete="off" aria-label="Search"><p id="typed">Waiting</p></section>
<section id="lower"><h1>Scroll confirmed</h1></section>
<script>document.querySelector('#query').addEventListener('input',e=>{
document.querySelector('#typed').textContent=e.target.value;
document.body.style.background='#6345a0';document.documentElement.style.background='#6345a0';
});</script></body></html>"""

DIRECT=b"""<!doctype html><html><head><meta charset="utf-8"><title>Hi5 Direct Viewport</title>
<style>html,body{margin:0;background:#185882;color:white;font:24px sans-serif}
section{height:640px;padding:16px;box-sizing:border-box}
#direct{display:block;box-sizing:border-box;width:100%;height:84%;border:0;outline:0;background:#185882;color:white;font:32px sans-serif}
#direct:focus{background:#437e43}#direct.typed{background:#784099}#bottom{background:#b86b24}</style></head>
<body><section><input id="direct" placeholder="Click and type here" autocomplete="off" aria-label="Direct input"><p id="echo">Waiting</p></section><section id="bottom"><h1>Direct scroll confirmed</h1></section>
<script>document.querySelector('#direct').addEventListener('input',e=>{e.target.classList.add('typed');document.querySelector('#echo').textContent=e.target.value});</script></body></html>"""

class Fixture(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path=="/cloud": body,mime=FIXTURE,"text/html; charset=utf-8"
        elif self.path=="/second": body,mime=SECOND,"text/html; charset=utf-8"
        elif self.path=="/direct": body,mime=DIRECT,"text/html; charset=utf-8"
        elif self.path=="/data": body,mime=b'{"value":42}',"application/json"
        else: self.send_error(404);return
        self.send_response(200);self.send_header("Content-Type",mime)
        self.send_header("Content-Length",str(len(body)));self.end_headers();self.wfile.write(body)

def guest(out):
    if os.environ.get("HI5_CHROMIUM_OFFLINE")!="1":
        raise RuntimeError("Guest fixture must run inside isolated offline namespace")
    import hi5_chromium_guest
    result={"scope":"CHROMIUM_HOST_RENDERER_REAL_HI5OS_GUEST","public_web":"NOT_TESTED","native_chromium":"NOT_TESTED","fixture":"FAIL","guest":"NOT_RUN"}
    with http.server.ThreadingHTTPServer(("127.0.0.1",0),Fixture) as fixture, concurrent.futures.ThreadPoolExecutor(max_workers=1) as worker:
        thread=threading.Thread(target=fixture.serve_forever,daemon=True);thread.start()
        state={}
        def start():
            pw=sync_playwright().start();state["pw"]=pw
            # Trusted local fixture only: outer Bubblewrap isolation, no network.
            browser=pw.chromium.launch(headless=True,chromium_sandbox=False)
            state["browser"]=browser
            page=browser.new_page(viewport={"width":960,"height":640},ignore_https_errors=False)
            state["page"]=page;page.set_default_timeout(15000)
            page.goto(f"http://127.0.0.1:{fixture.server_port}/cloud",wait_until="load")
            identity=page.evaluate("navigator.userAgent")
            if "Chrome/" not in identity or page.title()!="Hi5 Cloud Lab":raise RuntimeError("Chromium identity missing")
            checks=page.evaluate("""() => ({grid:getComputedStyle(document.querySelector('main')).display==='grid',
              canvas:document.querySelector('#canvas').getContext('2d').getImageData(1,1,1,1).data[0]===255,
              svg:document.querySelector('svg rect').getBoundingClientRect().width===64,
              cookie:document.cookie.includes('hi5fixture=verified'),storage:localStorage.getItem('hi5fixture')==='verified'})""")
            if not all(checks.values()):raise RuntimeError(f"Fixture checks failed: {checks}")
            return {"version":browser.version,"user_agent":identity,"checks":checks}
        def invoke(method,path,data):
            page=state["page"]
            if method=="GET" and path=="/screenshot":
                return base64.b64encode(page.screenshot()).decode()
            if method=="POST" and path=="/execute/sync":
                return page.evaluate("(args) => {"+data["script"]+"}",data.get("args",[]))
            if method=="POST" and path=="/element" and data=={"using":"css selector","value":"#go"}:
                if page.locator("#go").count()!=1:raise RuntimeError("Missing fixture button")
                return {"element-6066-11e4-a52e-4f735466cecf":"go"}
            if method=="POST" and path=="/element/go/click":
                page.locator("#go").click();return None
            if method=="POST" and path=="/direct":
                page.goto(f"http://127.0.0.1:{fixture.server_port}/direct",wait_until="load");return None
            if method=="POST" and path=="/pointer":
                x,y=data["x"],data["y"]
                if not (0<=x<480 and 0<=y<320):raise RuntimeError("Pointer bounds")
                page.mouse.click(x*2+1,y*2+1);return None
            if method=="POST" and path=="/key":
                key=data["key"]
                if key in ("backspace","enter","tab"):page.keyboard.press({"backspace":"Backspace","enter":"Enter","tab":"Tab"}[key])
                else:
                    n=int(key,16)
                    if not 32<=n<=126:raise RuntimeError("Key bounds")
                    page.keyboard.type(chr(n))
                return None
            if method=="POST" and path=="/direct-scroll":
                dy=data["dy"]
                if dy not in (-640,640):raise RuntimeError("Scroll bounds")
                page.mouse.move(700,400);page.mouse.wheel(0,dy)
                page.wait_for_function("window.scrollY >= 600" if dy>0 else "window.scrollY === 0")
                return None
            if method=="POST" and path=="/navigate" and data=={"page":"second"}:
                page.goto(f"http://127.0.0.1:{fixture.server_port}/second",wait_until="load")
                return None
            if method=="POST" and path=="/type" and isinstance(data.get("text"),str):
                value=data["text"]
                if not value or len(value)>32 or not value.isascii() or not value.isalnum():raise RuntimeError("Invalid fixture input")
                page.locator("#query").click();page.keyboard.type(value,delay=20)
                return None
            if method=="POST" and path=="/scroll" and data=={"dy":640}:
                page.mouse.move(700,400);page.mouse.wheel(0,640)
                page.wait_for_function("window.scrollY >= 600")
                return None
            if method=="POST" and path=="/reload" and data=={}:
                page.reload(wait_until="load")
                page.wait_for_function("window.scrollY >= 600")
                return None
            raise RuntimeError(f"Unexpected fixture command: {method} {path}")
        def call(method,path,data=None):
            return worker.submit(invoke,method,path,data).result(timeout=45)
        def js(script,*args):
            return call("POST","/execute/sync",{"script":script,"args":list(args)})
        def close():
            try:
                if "browser" in state:state["browser"].close()
            finally:
                if "pw" in state:state["pw"].stop()
        try:
            result.update(worker.submit(start).result(timeout=90));result["fixture"]="PASS"
            print("PASS: actual Chromium identity, CSS grid, Canvas, SVG, cookies and local storage",flush=True)
            result["guest"]="RUNNING"
            result["guest_proof"]=hi5_chromium_guest.run(call,js,out)
            if result["guest_proof"]["state"]!="PASS":raise RuntimeError("Guest proof failed")
            result["guest"]="PASS"
        except Exception as exc:
            result["error"]=str(exc)
            if result["guest"]=="RUNNING":result["guest"]="FAIL"
            raise
        finally:
            (out/"chromium-guest-report.json").write_text(json.dumps(result,indent=2))
            try:worker.submit(close).result(timeout=30)
            finally:fixture.shutdown();thread.join(timeout=5)

def public(out):
    # This is reference evidence, never a claim of native or guest compatibility.
    report={"scope":"LINUX_HOST_CHROMIUM_PUBLIC_REFERENCE_ONLY","sandbox_requested":True,"state":"FAIL","sites":{}}
    sites=[("google-home","https://www.google.com/"),("google-search","https://www.google.com/search?q=bbc+news"),("google-images","https://www.google.com/search?q=mountains&tbm=isch"),("bbc-home","https://www.bbc.com/"),("bbc-news","https://www.bbc.com/news")]
    try:
        with sync_playwright() as pw:
            # Fail closed: no sandbox-disabled fallback for internet content.
            browser=pw.chromium.launch(headless=True,chromium_sandbox=True)
            report["version"]=browser.version
            try:
                for name,url in sites:
                    entry={"requested_url":url,"status":"UNQUALIFIED"};report["sites"][name]=entry
                    context=browser.new_context(viewport={"width":1280,"height":800},ignore_https_errors=False,accept_downloads=False)
                    try:
                        page=context.new_page()
                        response=page.goto(url,wait_until="domcontentloaded",timeout=30000)
                        page.wait_for_timeout(2500)
                        entry.update(page.evaluate("""() => ({url:location.href,title:document.title,ready:document.readyState,
                          userAgent:navigator.userAgent,images:document.images.length,
                          decodedImages:Array.from(document.images).filter(i=>i.complete&&i.naturalWidth>0).length,
                          links:document.links.length,text:(document.body?.innerText||'').slice(0,1000)})"""))
                        if "Chrome/" not in entry["userAgent"]:raise RuntimeError("Chromium identity missing")
                        entry["http_status"]=response.status if response else None
                        page.screenshot(path=str(out/(name+".png")),timeout=15000)
                        entry["status"]="BLOCKED_BY_SITE" if "/sorry/" in entry["url"] or "unusual traffic" in entry["text"].lower() or "consent.google." in entry["url"] else "OBSERVATION_ONLY"
                        print(name,entry["http_status"],entry["title"],flush=True)
                    except Exception as exc:entry["error"]=str(exc)
                    finally:context.close()
            finally:browser.close()
        report["state"]="OBSERVATIONS_CAPTURED" if all(x["status"] in ("OBSERVATION_ONLY","BLOCKED_BY_SITE") for x in report["sites"].values()) else "PARTIAL_OR_FAILED"
        if report["state"]!="OBSERVATIONS_CAPTURED":raise RuntimeError("One or more public observations unavailable")
    except Exception as exc:
        report["error"]=str(exc);raise
    finally:(out/"chromium-public-report.json").write_text(json.dumps(report,indent=2))

if __name__=="__main__":
    parser=argparse.ArgumentParser();parser.add_argument("mode",choices=["guest","public"]);parser.add_argument("output",type=pathlib.Path)
    args=parser.parse_args();args.output.mkdir(parents=True,exist_ok=True)
    (guest if args.mode=="guest" else public)(args.output)

#!/usr/bin/env python3
"""Host reference only; never identify these results as native Hi5OS execution."""
import base64
import contextlib
import http.server
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

OUT = Path(sys.argv[1])
OUT.mkdir(parents=True, exist_ok=True)
FIXTURE = b"""<!doctype html><html><head><meta charset="utf-8"><title>Hi5 WPE reference</title>
<style>body{font:18px sans-serif;background:#fff;color:#182536}
#grid{display:grid;grid-template-columns:120px 180px;gap:12px}
#grid div{background:#216b60;color:white;padding:12px}
#flex{display:flex;justify-content:space-between;width:312px}
</style></head><body><h1>Hi5Browser WebKit reference</h1>
<div id="grid"><div>First</div><div>Second</div></div>
<div id="flex"><span>Left</span><span>Right</span></div>
<svg width="64" height="32"><rect width="64" height="32" fill="green"/></svg>
<canvas id="canvas" width="64" height="32"></canvas>
<button id="go">Run</button><p id="result">Waiting</p>
<script>
document.cookie="hi5fixture=verified; SameSite=Lax; Path=/";
localStorage.setItem("hi5fixture","verified");
const c=document.querySelector("#canvas").getContext("2d");
c.fillStyle="#ff0000";c.fillRect(0,0,64,32);
document.querySelector("#go").addEventListener("click",async()=>{
 const r=await fetch("/data");
 const v=await r.json();
 document.querySelector("#result").textContent="Result "+v.value;
});
</script></body></html>"""

# The remote lab has deterministic colours for independent guest pixel checks.
CLOUD_FIXTURE=b"""<!doctype html><html><head><meta charset="utf-8"><title>Hi5 Cloud Lab</title>
<style>html,body{margin:0;min-height:100%;background:#d12e57;color:white;font:24px sans-serif}
main{display:grid;grid-template-columns:1fr 1fr;gap:12px;padding:24px}
button{font:24px sans-serif;padding:16px}p{padding:12px}</style></head>
<body><main><button id="go">Remote action</button><p id="result">Waiting</p></main>
<script>document.querySelector('#go').addEventListener('click',async()=>{
 const data=await (await fetch('/data')).json();
 document.querySelector('#result').textContent='Result '+data.value;
 document.documentElement.style.background='#2a9d58';document.body.style.background='#2a9d58';
});</script></body></html>"""

class Fixture(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/":
            body, mime = FIXTURE, "text/html; charset=utf-8"
        elif self.path == "/cloud":
            body, mime = CLOUD_FIXTURE, "text/html; charset=utf-8"
        elif self.path == "/data":
            body, mime = b'{"value":42}', "application/json"
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]

def main():
    driver = os.environ.get("HI5_WPE_DRIVER") or shutil.which("WPEWebDriver")
    explicit_browser = os.environ.get("HI5_WPE_BROWSER")
    browsers = [Path(explicit_browser)] if explicit_browser else sorted(Path("/usr/lib").glob("*/wpe-webkit-*/MiniBrowser"))
    if not driver or not browsers:
        raise RuntimeError("Actual WPEWebDriver and WPE MiniBrowser required")
    browser = browsers[-1]
    bundled = os.environ.get("HI5_WPE_BUNDLE") == "1"
    fixture_only = os.environ.get("HI5_WPE_FIXTURE_ONLY") == "1"
    if bundled and not fixture_only:
        raise RuntimeError("Universal bundle is restricted to local fixtures until browser-process sandbox is qualified")
    # Check system-installed binaries with ldd; universal bundle launchers
    # select their own loader and may be statically linked ELF executables.
    # ldd can return zero even with unresolved libraries, so check its output too.
    binaries = [Path(driver), browser]
    binaries += sorted(x for x in browser.parent.glob("*Process") if x.is_file() and os.access(x, os.X_OK))
    missing = []
    with (OUT/"dependencies.txt").open("w") as evidence:
        for binary in binaries:
            if bundled:
                # The SHA-256-pinned upstream bundle is not a host-linked ELF.
                # Record program headers for evidence, then validate by executing
                # the real launcher and establishing a real WebDriver session.
                if not binary.is_file() or not os.access(binary, os.X_OK):
                    raise RuntimeError("Missing bundle launcher: "+str(binary))
                result = subprocess.run(["readelf","-h","-l",str(binary)],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
                evidence.write(f"\n=== {binary}: bundle launcher ===\n{result.stdout}")
                continue
            with binary.open("rb") as source:
                is_elf = source.read(4) == b"\x7fELF"
            if not is_elf:
                evidence.write(f"\n=== {binary}: upstream launch wrapper; version/session will validate runtime ===\n")
                continue
            result = subprocess.run(["ldd",str(binary)],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
            evidence.write(f"\n=== {binary} ===\n{result.stdout}")
            if result.returncode or "not found" in result.stdout:
                missing.append(str(binary))
                print(f"Dependency preflight failed for {binary}: {result.stdout}",flush=True)
    if missing:
        raise RuntimeError("Unresolved WPE executable dependencies: "+", ".join(missing))
    version = subprocess.run([str(browser),"--version"],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=20)
    (OUT/"browser-version.txt").write_text(version.stdout)
    version.check_returncode()
    print("PASS: WPE executable dependency/version preflight",flush=True)
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    report = {"scope":"LINUX_HOST_REFERENCE_ONLY","engine":"WPE WebKit","fixture":"NOT_RUN","public":{},"browser_sandbox":"UNVERIFIED","public_policy":"LOCAL_FIXTURE_ONLY" if fixture_only else "OBSERVATION_ONLY"}
    session = None
    with open(OUT/"webdriver.log","w") as log, http.server.ThreadingHTTPServer(("127.0.0.1",0),Fixture) as fixture:
        worker=threading.Thread(target=fixture.serve_forever,daemon=True)
        worker.start()
        process = subprocess.Popen([driver,"--host=127.0.0.1",f"--port={port}"],stdout=log,stderr=subprocess.STDOUT)
        def request(method,path,data=None,timeout=60):
            raw=None if data is None else json.dumps(data).encode()
            req=urllib.request.Request(base+path,data=raw,method=method,headers={"Content-Type":"application/json"})
            try:
                with urllib.request.urlopen(req,timeout=timeout) as response:
                    result=json.load(response)
            except urllib.error.HTTPError as e:
                raise RuntimeError(f"WebDriver {path}: {e.read().decode(errors='replace')}") from e
            return result["value"]
        def call(method,path,data=None):
            return request(method,"/session/"+session+path,data)
        def js(script,*args):
            return call("POST","/execute/sync",{"script":script,"args":list(args)})
        def screenshot(name):
            data=base64.b64decode(call("GET","/screenshot"),validate=True)
            if not data.startswith(b"\x89PNG\r\n\x1a\n") or len(data)<1000:
                raise RuntimeError("Invalid screenshot")
            (OUT/(name+".png")).write_bytes(data)
        def navigate(url):
            call("POST","/url",{"url":url})
        try:
            for _ in range(100):
                if process.poll() is not None:
                    raise RuntimeError("WPEWebDriver exited")
                try:
                    request("GET","/status",timeout=1)
                    break
                except (OSError,RuntimeError):
                    time.sleep(.2)
            else:
                raise RuntimeError("WPEWebDriver did not start")
            # The pinned WPE executable path selects the browser. Do not require
            # an application-name string that may differ between upstream builds.
            # Match upstream WPT: MiniBrowser must receive --automation explicitly.
            # Record the negotiated identity and independently verify WebKit in JS.
            payload={"capabilities":{"alwaysMatch":{
                "acceptInsecureCerts":False,
                "wpe:browserOptions":{"binary":str(browser),"args":["--automation","--headless"]}},
                "firstMatch":[{}]}}
            (OUT/"session-request.json").write_text(json.dumps(payload,indent=2))
            print("Starting MiniBrowser with --automation --headless",flush=True)
            info=request("POST","/session",payload)
            session=info["sessionId"]
            report["capabilities"]=info["capabilities"]
            print("PASS: WPE WebDriver session established: "+json.dumps(info["capabilities"]),flush=True)
            if info["capabilities"].get("acceptInsecureCerts") is not False:
                raise RuntimeError("Secure certificate policy not confirmed")
            call("POST","/timeouts",{"pageLoad":30000,"script":15000})
            navigate(f"http://127.0.0.1:{fixture.server_port}/")
            identity=js("return {userAgent:navigator.userAgent,platform:navigator.platform, title:document.title}")
            report["runtime_identity"]=identity
            print("Browser runtime identity: "+json.dumps(identity),flush=True)
            if "AppleWebKit/" not in identity.get("userAgent","") or any(x in identity["userAgent"] for x in ("Chrome/","Chromium/","Edg/")) or identity.get("title")!="Hi5 WPE reference":
                raise RuntimeError("Actual WebKit fixture identity not verified")
            actual=js("""const a=document.querySelector('#grid').children;
                const x=a[0].getBoundingClientRect(),y=a[1].getBoundingClientRect();
                return {grid:Math.round(x.width)===120&&Math.round(y.width)===180&&Math.round(y.x-x.right)===12,
                 flex:getComputedStyle(document.querySelector('#flex')).display==='flex',
                 canvas:document.querySelector('#canvas').getContext('2d').getImageData(1,1,1,1).data[0]===255,
                 svg:document.querySelector('svg rect').getBoundingClientRect().width===64,
                 cookie:document.cookie.includes('hi5fixture=verified'),storage:localStorage.getItem('hi5fixture')==='verified'};""")
            report["fixture_checks"]=actual
            if not actual or not all(actual.values()):
                raise RuntimeError(f"Fixture layout/DOM check failed: {actual}")
            element=call("POST","/element",{"using":"css selector","value":"#go"})
            eid=element["element-6066-11e4-a52e-4f735466cecf"]
            call("POST","/element/"+eid+"/click",{})
            for _ in range(50):
                if js("return document.querySelector('#result').textContent")== "Result 42":
                    break
                time.sleep(.1)
            else:
                raise RuntimeError("Click/fetch/Promise failed")
            screenshot("fixture")
            report["fixture"]="PASS"
            print("PASS: actual WPE WebKit layout, DOM, input, JS, Fetch, Canvas, SVG, cookies and local storage")
            if os.environ.get("HI5_CLOUD_PROOF")=="1":
                if not fixture_only:raise RuntimeError("Cloud proof is offline only")
                import hi5_cloud_proof
                navigate(f"http://127.0.0.1:{fixture.server_port}/cloud")
                report["cloud_proof"]=hi5_cloud_proof.run(call,js,OUT)
            if fixture_only:
                report["public"]={"status":"DEFERRED","reason":"Universal bundle browser sandbox not independently qualified; local network only"}
                return
            # Public websites can vary or return consent/challenge pages. Capture
            # evidence and record observations, never mark them visually qualified.
            for name,url in [
                ("google-home","https://www.google.com/"),
                ("google-search","https://www.google.com/search?q=bbc+news"),
                ("google-images","https://www.google.com/search?q=mountains&tbm=isch"),
                ("bbc","https://www.bbc.com/news"),
            ]:
                result={"requested_url":url,"status":"OBSERVATION_ONLY"}
                try:
                    navigate(url)
                    result.update(js("""return {url:location.href,title:document.title,
                     ready:document.readyState,viewport:[innerWidth,innerHeight],
                     images:document.images.length,decodedImages:Array.from(document.images).filter(i=>i.complete&&i.naturalWidth>0).length,
                     links:document.links.length,text:(document.body?.innerText||'').slice(0,2000)}"""))
                    screenshot(name)
                except Exception as e:
                    result.update(status="UNQUALIFIED",error=str(e))
                report["public"][name]=result
        except Exception as e:
            if report["fixture"]!="PASS":
                report["fixture"]="FAIL"
            report["error"]=str(e)
            log.flush()
            # Preserve process and socket evidence for session-start failures.
            for name,args in [("processes",["ps","-ef"]),("sockets",["ss","-ltnp"])]:
                if shutil.which(args[0]):
                    evidence=subprocess.run(args,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=5)
                    (OUT/(name+".txt")).write_text(evidence.stdout)
                    print(name+":\n"+evidence.stdout,flush=True)
            print("WebDriver process log:\n"+(OUT/"webdriver.log").read_text(errors="replace"),flush=True)
            raise
        finally:
            (OUT/"report.json").write_text(json.dumps(report,indent=2))
            if session:
                with contextlib.suppress(Exception):
                    call("DELETE","")
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
            fixture.shutdown()

if __name__=="__main__":
    main()

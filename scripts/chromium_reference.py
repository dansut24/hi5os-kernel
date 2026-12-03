#!/usr/bin/env python3
"""Blink/V8 visual reference, on the disposable Linux host only.
No guest engine, public websites, credentials, remote rendering or sandbox bypass."""
import base64, hashlib, http.server, json, os, pathlib, shutil, socket, subprocess, tempfile, threading, time, urllib.request
from PIL import Image

OUT=pathlib.Path("chromium-reference").resolve();OUT.mkdir(exist_ok=True)
HTML=b"""<!doctype html><html><head><title>Hi5Browser rendering contract</title><link rel="stylesheet" href="/style.css"></head><body><header>Hi5Browser rendering contract</header><main id="grid"><article id="first"><img id="photo" src="/photo.png" alt="test photo"></article><article id="second"><canvas id="canvas" width="40" height="40"></canvas><svg width="40" height="40"><rect width="40" height="40" fill="#3877d0"/></svg><button id="search">Search</button><output id="result">pending</output><a id="save" href="/photo.png" download="test-photo.png">Save image</a></article></main><script type="module" src="/app.js"></script></body></html>"""
CSS=b"""*{box-sizing:border-box}body{margin:0;font-family:sans-serif;background:#071e30;color:white}header{height:50px;padding:10px;font-size:22px}#grid{display:grid;grid-template-columns:180px 240px;gap:20px;margin:10px}article{height:160px;padding:10px}#first{background:#36d5c0}#second{background:#ff875b;color:black}img{width:120px;height:90px;object-fit:cover}output,a{display:block}@media(max-width:500px){#grid{grid-template-columns:180px}}"""
JS=b"""const c=document.querySelector('canvas').getContext('2d');c.fillStyle='#123456';c.fillRect(0,0,40,40);document.querySelector('#search').onclick=async()=>{const data=await(await fetch('/result.json')).json();let value=0;await Promise.resolve().then(()=>{for(let i=0;i<1000000;i++)value+=i%2});document.querySelector('#result').textContent=data.text+' '+value;localStorage.setItem('hi5-test','ok')};"""
import io
buf=io.BytesIO();Image.new("RGB",(640,480),(201,47,93)).save(buf,format="PNG");PHOTO=buf.getvalue()
assets={"/":("text/html",HTML),"/style.css":("text/css",CSS),"/app.js":("text/javascript",JS),"/photo.png":("image/png",PHOTO),"/result.json":("application/json",b'{"text":"real async result"}')}
class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path not in assets:self.send_error(404);return
        mime,body=assets[self.path];self.send_response(200);self.send_header("Content-Type",mime);self.send_header("Content-Length",str(len(body)));self.end_headers();self.wfile.write(body)
    def log_message(self,*args):pass

def main():
    driver=shutil.which("chromedriver")
    if not driver and os.environ.get("CHROMEWEBDRIVER"):driver=str(pathlib.Path(os.environ["CHROMEWEBDRIVER"])/"chromedriver")
    chrome=shutil.which("google-chrome") or shutil.which("chromium") or shutil.which("chromium-browser")
    assert driver and chrome,"CI browser/driver unavailable"
    report={"target":"linux-x86_64-host","native_hi5os":False,"engine":"Blink/V8 (installed Chrome/Chromium reference)","checks":{}}
    def check(name,ok):
        report["checks"][name]=bool(ok)
        assert ok,name
    server=http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler);threading.Thread(target=server.serve_forever,daemon=True).start()
    with socket.socket() as s:s.bind(("127.0.0.1",0));port=s.getsockname()[1]
    base=f"http://127.0.0.1:{port}"
    opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
    def call(method,path,data=None):
        req=urllib.request.Request(base+path,data=None if data is None else json.dumps(data).encode(),headers={"Content-Type":"application/json"},method=method)
        with opener.open(req,timeout=30) as res:return json.load(res)["value"]
    proc=None;session=None
    try:
        with tempfile.TemporaryDirectory(prefix="hi5-chromium-") as tmp,(OUT/"driver.log").open("wb") as log:
            downloads=pathlib.Path(tmp)/"downloads";downloads.mkdir()
            proc=subprocess.Popen([driver,f"--port={port}","--allowed-ips=127.0.0.1"],stdout=log,stderr=subprocess.STDOUT)
            deadline=time.monotonic()+30
            while time.monotonic()<deadline:
                if proc.poll() is not None:raise RuntimeError("ChromeDriver exited")
                try:call("GET","/status");break
                except OSError:time.sleep(.2)
            else:raise RuntimeError("ChromeDriver not ready")
            caps={"browserName":"chrome","goog:chromeOptions":{"binary":chrome,"args":["--headless=new","--window-size=800,600","--disable-background-networking","--no-first-run","--no-default-browser-check","--disable-dev-shm-usage"],"prefs":{"download.default_directory":str(downloads),"download.prompt_for_download":False}}}
            v=call("POST","/session",{"capabilities":{"alwaysMatch":caps}});session="/session/"+v["sessionId"];report["browser_version"]=v.get("capabilities",{}).get("browserVersion")
            # Pin CSS viewport and pixel ratio rather than assuming headless outer-window geometry.
            def viewport(width,height):
                call("POST",session+"/goog/cdp/execute",{"cmd":"Emulation.setDeviceMetricsOverride","params":{"width":width,"height":height,"deviceScaleFactor":1,"mobile":False}})
            viewport(800,600)
            call("POST",session+"/goog/cdp/execute",{"cmd":"Browser.setDownloadBehavior","params":{"behavior":"allow","downloadPath":str(downloads)}})
            call("POST",session+"/url",{"url":f"http://127.0.0.1:{server.server_port}/"})
            def js(code):return call("POST",session+"/execute/sync",{"script":code,"args":[]})
            def click(css):
                e=call("POST",session+"/element",{"using":"css selector","value":css})["element-6066-11e4-a52e-4f735466cecf"]
                call("POST",session+"/element/"+e+"/click",{})
            check("title",call("GET",session+"/title")=="Hi5Browser rendering contract")
            check("css_grid",js("return document.querySelector('#second').getBoundingClientRect().left")==210)
            check("image_dimensions",js("const p=document.querySelector('#photo');return [p.naturalWidth,p.naturalHeight]")==[640,480])
            click("#search");deadline=time.monotonic()+15
            while time.monotonic()<deadline:
                if js("return document.querySelector('#result').textContent")=="real async result 500000":break
                time.sleep(.1)
            check("async_fetch_promise",js("return document.querySelector('#result').textContent")=="real async result 500000")
            check("local_storage",js("return localStorage.getItem('hi5-test')")=="ok")
            check("canvas",js("return Array.from(document.querySelector('canvas').getContext('2d').getImageData(0,0,1,1).data)")==[18,52,86,255])
            image=base64.b64decode(call("GET",session+"/screenshot"),validate=True);(OUT/"reference.png").write_bytes(image);rgb=Image.open(io.BytesIO(image)).convert("RGB")
            check("rendered_pixels",rgb.getpixel((12,62))==(54,213,192) and rgb.getpixel((212,62))==(255,135,91) and rgb.getpixel((25,75))==(201,47,93))
            click("#save");deadline=time.monotonic()+15;file=downloads/"test-photo.png"
            while time.monotonic()<deadline and not file.exists():time.sleep(.1)
            check("original_download",file.is_file() and file.read_bytes()==PHOTO)
            report["image_sha256"]=hashlib.sha256(PHOTO).hexdigest()
            viewport(480,600);check("responsive_layout",js("return innerWidth===480 && document.querySelector('#second').getBoundingClientRect().left===10"))
            (OUT/"reference-narrow.png").write_bytes(base64.b64decode(call("GET",session+"/screenshot"),validate=True))
            call("DELETE",session);session=None
            report["result"]="pass"
    except Exception as e:
        report["result"]="fail";report["error"]=str(e);raise
    finally:
        if proc is not None and proc.poll() is None:
            if session:
                try:call("DELETE",session)
                except Exception:pass
            proc.terminate()
            try:proc.wait(timeout=5)
            except subprocess.TimeoutExpired:proc.kill();proc.wait()
        server.shutdown();(OUT/"report.json").write_text(json.dumps(report,indent=2)+"\n");print(json.dumps(report))
if __name__=="__main__":main()

#!/usr/bin/env python3
"""Real Servo WebDriver qualification on a disposable Linux host, NOT Hi5OS.
The fixture and driver are loopback-only; no real accounts or production traffic.
"""
import argparse
import base64
import http.server
import io
import json
import os
import pathlib
import socket
import subprocess
import threading
import time
import urllib.request
from PIL import Image

HTML = b"""<!doctype html><html><head><meta charset="utf-8"><title>Hi5 Servo fixture</title>
<link rel="stylesheet" href="/style.css"></head><body>
<main id="grid"><div id="first">Hi5Browser</div><div id="second">Servo</div></main>
<button id="action">Run</button><output id="result">pending</output>
<script src="/app.js"></script></body></html>"""
CSS = b"""body{margin:0;background:rgb(7,38,54);color:white}
#grid{display:grid;grid-template-columns:100px 140px;gap:20px}
#first{height:80px;background:rgb(55,229,208)}#second{height:80px;background:rgb(255,135,118)}"""
JS = b"""document.getElementById('action').addEventListener('click', async () => {
 const response=await fetch('/data.json'); const data=await response.json();
 document.getElementById('result').textContent=data.message;
 document.cookie='hi5_fixture=ok; SameSite=Lax';
});"""
ASSETS = {"/":("text/html",HTML),"/style.css":("text/css",CSS),
          "/app.js":("application/javascript",JS),"/data.json":("application/json",b'{"message":"Hi5 dynamic OK"}')}
class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path not in ASSETS:
            self.send_error(404)
            return
        kind, body = ASSETS[self.path]
        self.send_response(200)
        self.send_header("Content-Type",kind)
        self.send_header("Content-Length",str(len(body)))
        self.end_headers()
        self.wfile.write(body)

def main():
    p=argparse.ArgumentParser()
    p.add_argument("--servo",required=True,type=pathlib.Path)
    p.add_argument("--out",required=True,type=pathlib.Path)
    a=p.parse_args()
    a.out.mkdir(parents=True,exist_ok=True)
    out=a.out.resolve()
    exe=a.servo.resolve(strict=True)
    report={"engine":"Servo","version":"0.8.0","target":"linux-x86_64-host","native_hi5os":False,"checks":{}}
    def check(name, condition):
        report["checks"][name]=bool(condition)
        if not condition:
            raise RuntimeError("failed: "+name)
    server=http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    with socket.socket() as s:
        s.bind(("127.0.0.1",0))
        port=s.getsockname()[1]
    base=f"http://127.0.0.1:{port}"
    opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
    def call(method,path,data=None):
        body=None if data is None else json.dumps(data).encode()
        req=urllib.request.Request(base+path,data=body,method=method,headers={"Content-Type":"application/json"})
        with opener.open(req,timeout=20) as response:
            value=json.load(response)["value"]
        if isinstance(value,dict) and "error" in value:
            raise RuntimeError(str(value))
        return value
    proc=None
    try:
        with (out/"servo.log").open("wb") as log:
            proc=subprocess.Popen([str(exe),"about:blank","--headless",f"--webdriver={port}","--window-size=640x480"],
                cwd=exe.parent,stdout=log,stderr=subprocess.STDOUT,env={**os.environ,"LIBGL_ALWAYS_SOFTWARE":"1"})
            deadline=time.monotonic()+60
            while True:
                if proc.poll() is not None:
                    raise RuntimeError("Servo exited before WebDriver startup")
                try:
                    with socket.create_connection(("127.0.0.1",port),timeout=1):
                        break
                except OSError:
                    if time.monotonic()>deadline: raise RuntimeError("WebDriver startup timed out")
                    time.sleep(.2)
            session=call("POST","/session",{"capabilities":{}})["sessionId"]
            prefix="/session/"+session
            check("webdriver_session",bool(session))
            call("POST",prefix+"/url",{"url":f"http://127.0.0.1:{server.server_port}/"})
            check("html_title",call("GET",prefix+"/title")=="Hi5 Servo fixture")
            def js(code): return call("POST",prefix+"/execute/sync",{"script":code,"args":[]})
            bounds=js("return [document.querySelector('#second').getBoundingClientRect().left, getComputedStyle(document.querySelector('#first')).backgroundColor]")
            check("external_css_grid",bounds[0]==120 and bounds[1]=="rgb(55, 229, 208)")
            element=call("POST",prefix+"/element",{"using":"css selector","value":"#action"})
            eid=element["element-6066-11e4-a52e-4f735466cecf"]
            call("POST",prefix+"/element/"+eid+"/click",{})
            deadline=time.monotonic()+15
            while time.monotonic()<deadline:
                if js("return document.querySelector('#result').textContent")=="Hi5 dynamic OK": break
                time.sleep(.2)
            check("external_js_click_fetch_dom",js("return document.querySelector('#result').textContent")=="Hi5 dynamic OK")
            check("cookie",js("return document.cookie").find("hi5_fixture=ok")>=0)
            raw=base64.b64decode(call("GET",prefix+"/screenshot"),validate=True)
            image=Image.open(io.BytesIO(raw)).convert("RGB")
            check("rendered_pixels",image.width>=240 and image.height>=80 and image.getpixel((30,50))==(55,229,208) and image.getpixel((150,50))==(255,135,118))
            (out/"fixture.png").write_bytes(raw)
            call("DELETE",prefix)
            report["result"]="pass"
    except Exception as e:
        report["result"]="fail"
        report["error"]=str(e)
        raise
    finally:
        if proc is not None and proc.poll() is None:
            proc.terminate()
            try: proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        server.shutdown()
        (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report))
if __name__=="__main__":
    main()

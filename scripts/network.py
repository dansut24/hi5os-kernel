#!/usr/bin/env python3
"""Actual guest Ethernet/ARP/TCP/HTTP download over restricted QEMU SLIRP.
Host fixture is loopback only. No public internet or executable execution.
"""
import pathlib, tempfile, shutil, subprocess, time, socket, json, zlib, threading, http.server, struct, sys, os
from smoke import ROOT, firmware, validate
def fixture():
    b=bytearray(1024)
    b[:2]=b"MZ";struct.pack_into("<I",b,60,64);b[64:68]=b"PE\0\0"
    for off,val in [(68,0x8664),(70,1),(84,112),(86,2),(88,0x20b)]:struct.pack_into("<H",b,off,val)
    for off,val in [(104,4096),(144,8192),(148,512),(208,1),(212,4096),(216,512),(220,512)]:struct.pack_into("<I",b,off,val)
    b[512]=0xc3
    return bytes(b)
NIC=os.environ.get("HI5_NIC_MODEL","e1000")
assert NIC in ("e1000","e1000-82545em")
NIC_ID=0x100f8086 if NIC=="e1000-82545em" else 0x100e8086
SUFFIX="-82545em" if NIC=="e1000-82545em" else ""
MODE=sys.argv[1] if len(sys.argv)>1 else "length"
assert MODE in ("length","close","chunked","large","sevenzip","msi","browse")
PAYLOAD=pathlib.Path(sys.argv[2]).read_bytes() if MODE in ("sevenzip","msi") else fixture()+ (bytes(range(256))*4092 if MODE=="large" else b"")
assert len(PAYLOAD)<=4*1024*1024

# Stage timing + self-identifying failure annotation. CI step logs are not
# visible signed-out, so a failure must name its stage/marker in an
# annotation (visible on the run page) instead of only in the log tail.
START=time.monotonic();STAGE="startup"
def stage(name):
    global STAGE;STAGE=name
    print(f"[browse +{time.monotonic()-START:.1f}s] stage: {name}",flush=True)
def annotate_failure(exc):
    msg=f"network.py {MODE} failed at stage {STAGE!r} after {time.monotonic()-START:.1f}s: {type(exc).__name__}: {exc}"[:900]
    msg=msg.replace("%","%25").replace("\r","%0D").replace("\n","%0A")
    print(f"::error title=Hi5Browser browse harness::{msg}",flush=True)
def mjpeg_mp4():
    """Faststart MP4 with JPEG samples (stage 9 progressive fixture)."""
    import io
    from PIL import Image
    frames=[]
    for colour in [(220,40,40),(40,180,60),(40,80,220),(230,180,30)]:
        f=io.BytesIO();Image.new("RGB",(32,18),colour).save(f,format="JPEG")
        frames.append(f.getvalue())
    def bx(kind,body):return struct.pack(">I",len(body)+8)+kind+body
    def full(kind,body):return bx(kind,b"\0\0\0\0"+body)
    timescale,delta=1000,250
    duration=delta*len(frames)
    ftyp=bx(b"ftyp",b"isom"+struct.pack(">I",512)+b"isomiso2mp41")
    mvhd=full(b"mvhd",struct.pack(">IIIII",0,0,timescale,duration,0x00010000)
        +struct.pack(">H",0x0100)+b"\0\0"+b"\0"*8
        +struct.pack(">9I",0x00010000,0,0,0,0x00010000,0,0,0,0x40000000)
        +b"\0"*24+struct.pack(">I",2))
    entry=b"\0"*6+struct.pack(">H",1)+b"\0"*16+struct.pack(">HH",32,18)
    entry+=struct.pack(">II",0x00480000,0x00480000)+struct.pack(">I",0)
    entry+=struct.pack(">H",1)+b"\0"+b"\0"*31+struct.pack(">HH",0x0018,0xffff)
    stsd=full(b"stsd",struct.pack(">I",1)+bx(b"jpeg",entry))
    stts=full(b"stts",struct.pack(">III",1,len(frames),delta))
    stsc=full(b"stsc",struct.pack(">IIII",1,1,len(frames),1))
    stsz=full(b"stsz",struct.pack(">II",0,len(frames))
        +b"".join(struct.pack(">I",len(f)) for f in frames))
    def build(offset):
        stco=full(b"stco",struct.pack(">II",1,offset))
        stbl=bx(b"stbl",stsd+stts+stsc+stsz+stco)
        minf=bx(b"minf",stbl)
        hdlr=full(b"hdlr",struct.pack(">I",0)+b"vide"+b"\0"*12+b"VideoHandler\0")
        mdhd=full(b"mdhd",struct.pack(">IIII",0,0,timescale,duration)+struct.pack(">HH",0x55c4,0))
        mdia=bx(b"mdia",mdhd+hdlr+minf)
        tkhd=full(b"tkhd",struct.pack(">II",0,0)+struct.pack(">I",1)+struct.pack(">I",0)
            +struct.pack(">I",duration)+b"\0"*8+struct.pack(">hhhh",0,0,0,0)
            +struct.pack(">9I",0x00010000,0,0,0,0x00010000,0,0,0,0x40000000)
            +struct.pack(">II",32<<16,18<<16))
        trak=bx(b"trak",tkhd+mdia)
        return bx(b"moov",mvhd+trak)
    moov=build(0)
    offset=len(ftyp)+len(moov)+8
    moov=build(offset)
    return ftyp+moov+bx(b"mdat",b"".join(frames))
class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def do_GET(self):
        if MODE=="browse":
            self.server.browser_paths=getattr(self.server,"browser_paths",[])+[self.path]
        if MODE=="browse" and self.path=="/stage710.html":
            body=b"""<!doctype html><html><head><meta http-equiv='Content-Security-Policy' content="img-src 'none'"></head><body>
<h1>Stage 7-10 fixture</h1><canvas id='cv' width='200' height='100'></canvas>
<p id='out'>Before</p><img src='/blocked.png' alt='Blocked'>
<video id='vid' width='160' height='90' autoplay muted loop src='/clip.mp4'></video>
<script>
var x=document.getElementById('cv').getContext('2d');
x.fillStyle='#0b4f8a';x.fillRect(0,0,200,100);
x.fillStyle='#ffffff';x.font='bold 24px sans-serif';x.fillText('Canvas',50,58);
var w=new Worker(URL.createObjectURL(new Blob(['onmessage=function(e){postMessage(e.data+1)};'])));
w.onmessage=function(e){document.getElementById('out').textContent='Worker '+e.data;};
w.postMessage(41);
var ws=new WebSocket('ws://'+location.host+'/echo',['chat']);
ws.onopen=function(){ws.send('ping');};
ws.onmessage=function(e){document.getElementById('out').textContent+=' WS '+e.data;};
</script></body></html>"""
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/clip.mp4":
            body=mjpeg_mp4()
            self.send_response(200);self.send_header("Content-Type","video/mp4");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/echo":
            import hashlib,base64
            key=self.headers.get("Sec-WebSocket-Key","")
            accept=base64.b64encode(hashlib.sha1((key+"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
            self.send_response(101,"Switching Protocols")
            self.send_header("Upgrade","websocket");self.send_header("Connection","Upgrade")
            self.send_header("Sec-WebSocket-Accept",accept)
            if "chat" in (self.headers.get("Sec-WebSocket-Protocol") or ""):
                self.send_header("Sec-WebSocket-Protocol","chat")
            self.end_headers()
            self.server.ws_connected=True
            self.connection.settimeout(25)
            try:
                while True:
                    head=self.connection.recv(2)
                    if len(head)<2:break
                    opcode=head[0]&0x0f;masked=head[1]&0x80;length=head[1]&0x7f
                    if length==126:length=struct.unpack(">H",self.connection.recv(2))[0]
                    elif length==127:length=struct.unpack(">Q",self.connection.recv(8))[0]
                    mask=self.connection.recv(4) if masked else b"\0\0\0\0"
                    payload=b""
                    while len(payload)<length:
                        chunk=self.connection.recv(length-len(payload))
                        if not chunk:break
                        payload+=chunk
                    payload=bytes(b^mask[i%4] for i,b in enumerate(payload))
                    if opcode==8:
                        self.connection.sendall(bytes([0x88,0]));break
                    if opcode==9:
                        self.connection.sendall(bytes([0x8a,len(payload)])+payload);continue
                    if opcode in (1,2):
                        self.server.ws_echoed=payload
                        reply=b"pong" if payload==b"ping" else payload
                        self.connection.sendall(bytes([0x80|opcode,len(reply)])+reply)
            except (OSError,struct.error):
                pass
            self.close_connection=True;return
        if MODE=="browse" and self.path=="/csp.html":
            body=b"<html><body><p id='out'>Static</p><script>document.getElementById('out').textContent='Script ran';</script></body></html>"
            self.send_response(200);self.send_header("Content-Type","text/html")
            self.send_header("Content-Security-Policy","script-src 'none'")
            self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/layout.html":
            body=b"""<!doctype html><html><body><style>:root{--left:#36d5c0;--right:#ff875b}.cards{display:grid;grid-template-columns:1fr 1fr;gap:10px}.left h3{background:var(--left)}.right h3{background:var(--right)}.left nav{display:flex;gap:4px}.left a:first-child{color:black}.one{background:#296fbd}.two{background:#8d3ce3}</style><div class='cards'><section class='left'><h3>Left card</h3><nav><a class='one' href='/index.html'>One</a><a class='two' href='/index.html'>Two</a></nav></section><section class='right'><h3 id='paint'>Before</h3><p>Right content</p></section></div><script>document.getElementById('paint').textContent='Right card';</script></body></html>"""
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/auto.html":
            body=b"<html><body><p id=\x27auto\x27>Before</p><script>document.getElementById(\x27auto\x27).textContent=\x27Automatic JS\x27;</script></body></html>"
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path in ("/photos.html","/photo.png","/photo.jpg"):
            if self.path=="/photos.html":body,ctype=b"<html><body><img src='/photo.png' alt='Sample PNG'></body></html>","text/html"
            else:
                ext=self.path.rsplit(".",1)[1];body=(ROOT/"target"/"hi5-image"/("fixture-large."+ext)).read_bytes();ctype="image/png" if ext=="png" else "image/jpeg"
            self.send_response(200);self.send_header("Content-Type",ctype);self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/long.html":
            body=b"<html><body><p>Static page survives a stopped script</p><script>let n=0;while(true){n++;}</script></body></html>"
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/slow.html":
            self.server.slow_started=True
            time.sleep(4)
            body=b"<html><body><p>Slow page loaded</p></body></html>"
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path in ("/form.html","/search?q=hi5+test"):
            body=(b"<html><body><center><form action='/search'><input name='q' type='text'><input type='submit' value='Search'></form></center></body></html>" if self.path=="/form.html" else b"<html><head><style>div{display:none}.result{display:block}.result a.link{color:#123456}</style></head><body><div class='result'><h1>Search received</h1><a class='link' href='/index.html'>Open real result</a></div></body></html>")
            if self.path.startswith("/search?"):self.server.form_received=True
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path in ("/module.html","/lib.js","/main.js"):
            body,ctype={
                "/module.html":(b"<html><body><p id='module'>Before</p><p id='promise'>Before</p><script type='module' src='/main.js'></script><script type='module' src='/lib.js'></script><script type='module' src='/main.js'></script></body></html>","text/html"),
                "/lib.js":(b"export const value=42;","application/javascript"),
                "/main.js":(b"import {value} from './lib.js'; document.getElementById('module').textContent='Module '+value; Promise.resolve(value+1).then(v=>document.getElementById('promise').textContent='Promise '+v);","text/javascript"),
            }[self.path]
            if self.path.endswith(".js"):self.server.module_received=getattr(self.server,"module_received",0)+1
            self.send_response(200);self.send_header("Content-Type",ctype);self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/api.html":
            body=b"<html><body><button id='run'>Verify</button><p id='out'>Before</p><script>let good=0,bad=0;const out=document.getElementById('out');const el=document.createElement('div');el.id='probe';el.setAttribute('id','probe');el.classList.value='one two';let domOK=el.matches('div#probe.one')&&el.matches('span, .two')&&!el.matches('p')&&el.classList.replace('one','three')&&el.classList.contains('three')&&!el.classList.contains('one')&&!el.classList.replace('missing','other')&&el.toggleAttribute('data-ready')&&el.getAttribute('data-ready')===''&&el.hasAttributes()&&el.getAttributeNames().includes('data-ready')&&!el.toggleAttribute('data-ready',false)&&!el.hasAttribute('data-ready');let abortOK=0,bodyOK=false,listenerOK=true;const ctl=new AbortController();fetch('/never-send',{signal:ctl.signal}).catch(e=>{if(e.name==='AbortError')abortOK++});ctl.abort();fetch('/never-send',{signal:AbortSignal.abort()}).catch(e=>{if(e.name==='AbortError')abortOK++});const cancelled=new XMLHttpRequest();cancelled.open('GET','/never-send');cancelled.onabort=()=>{abortOK++};cancelled.send();cancelled.abort();fetch('/api-data').then(async r=>{const copy=r.clone();const v=await r.json();const t=await copy.text();let rejected=false;try{await r.text()}catch(e){rejected=e instanceof TypeError}bodyOK=r.bodyUsed&&copy.bodyUsed&&rejected&&JSON.parse(t).value===42;if(v.value===42)good++;out.textContent='Fetch '+good});const x=new XMLHttpRequest();x.open('GET','/api-missing');const removed=()=>{listenerOK=false};x.addEventListener('load',removed);x.removeEventListener('load',removed);x.onload=()=>{if(x.status===404&&x.responseText==='Missing')good++;out.textContent='XHR '+good};x.send();fetch('http://10.0.2.2:1/forbidden').catch(()=>{bad++;out.textContent='Blocked '+bad});fetch('/api-redirect').catch(()=>{bad++;out.textContent='Blocked '+bad});document.getElementById('run').onclick=()=>{if(good===2&&bad===2&&domOK&&abortOK===3&&bodyOK&&listenerOK&&ctl.signal.aborted&&el.matches('div[id=probe]')&&el instanceof HTMLElement&&typeof HTMLScriptElement==='function'&&typeof Image==='function')out.textContent='Verified';};</script></body></html>"
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path in ("/api-data","/api-missing","/api-redirect"):
            self.server.api_paths=getattr(self.server,"api_paths",[])+[self.path]
            if self.path=="/api-redirect":
                self.send_response(302);self.send_header("Location","http://10.0.2.2:1/forbidden");body=b""
            elif self.path=="/api-data":
                self.send_response(200);self.send_header("Content-Type","application/json");body=b'{"value":42}'
            else:
                self.send_response(404);self.send_header("Content-Type","text/plain");body=b"Missing"
            self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/timers.html":
            body=b"<html><body><button id='run'>Verify</button><p id='out'>Before</p><script>let count=0,done=false,bad=false;const out=document.getElementById('out');const cancelled=setTimeout(()=>{bad=true;out.textContent='Bad'},100);clearTimeout(cancelled);let interval=setInterval(()=>{count++;out.textContent='Tick '+count;if(count===2){clearInterval(interval);setTimeout(()=>{Promise.resolve().then(()=>{done=true;out.textContent='Done'});throw new Error('timer fixture')},300)}},300);document.getElementById('run').onclick=()=>{if(count===2&&done&&!bad)out.textContent='Verified';};</script></body></html>"
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path in ("/events.html","/events2.html","/events3.html"):
            body=b"<html><body><button id='run'>Run</button><p id='out'>Before</p><script>let count=0;const button=document.getElementById('run');button.addEventListener('click',()=>{count++;if(count<=2)document.getElementById('out').textContent='Count '+count;});</script></body></html>"
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/dynamic.js":
            body=b"let externalValue=7; document.getElementById('external').textContent='External script OK';"
            self.server.script_received=True
            self.send_response(200);self.send_header("Content-Type","application/javascript");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path in ("/js-nav.html","/js-nav-target.html","/js-nav-blocked.html"):
            if self.path=="/js-nav-target.html":
                self.server.js_nav_received=True
                body=b"<html><body><p>Navigation destination verified</p></body></html>"
            elif self.path=="/js-nav-blocked.html":
                body=b"<html><body><p>Cross origin must stay blocked</p><script>location.assign('http://10.0.2.2:1/blocked');</script></body></html>"
            else:
                body=b"<html><body><p>Navigation start</p><script>document.location.href='/js-nav-target.html';</script></body></html>"
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/dynamic.html":
            body=(b"<html><body><p id='demo' class='result'>Before</p><div id='empty'></div><p id='external'>Before external</p><p class='anonymous'>Before anonymous</p><script>/*"+b"x"*(513*1024)+b"*/</script><script>throw new Error('fixture');</script><script src='/dynamic.js'></script><script src='https://example.invalid/no.js'></script><script>/*"+b"x"*(40*1024)+b"*/let buffer=new Uint8Array(7*1024*1024);buffer[buffer.length-1]=9;if(buffer[buffer.length-1]!==9)throw new Error('heap fixture');let n=[1,2,3,4].reduce((a,b)=>a+b,0)+externalValue;document.addEventListener('DOMContentLoaded',e=>{const d=document.querySelector('p.result');if(e.type!=='DOMContentLoaded'||e.currentTarget!==document||document.readyState!=='interactive'||!d||document.querySelectorAll('.result').length!==1||d.getAttribute('class')!=='result'||location.pathname!=='/dynamic.html'||navigator.userAgent.indexOf('Hi5Browser')!==0)throw new Error('DOM API fixture');if(!d.parentElement||d.parentElement.tagName!=='BODY'||document.querySelector('body > p.result')!==d||!document.body.contains(d)||d.closest('body')!==document.body)throw new Error('hierarchy fixture');if(!d.classList.contains('result')||!d.classList.toggle('qualified',true)||document.querySelector('p.result.qualified')!==d)throw new Error('classList fixture');d.classList.remove('qualified');d.setAttribute('data-check','ok');if(d.getAttribute('data-check')!=='ok')throw new Error('attribute fixture');d.removeAttribute('data-check');if(d.hasAttribute('data-check')||typeof performance.now()!=='number'||performance.now()<0||!(Number.isFinite(performance.timeOrigin)))throw new Error('performance fixture');d.textContent='Calculated '+n;const anon=document.querySelector('p.anonymous');if(!anon||anon.id!==''||document.getElementsByClassName('anonymous').length!==1)throw new Error('Anonymous DOM fixture');anon.textContent='Anonymous updated';queueMicrotask(()=>{if(document.readyState!=='interactive')throw new Error('microtask lifecycle fixture');document.getElementById('empty').textContent='Empty node updated';});let p=document.createElement('p');p.textContent='Generated content';document.body.appendChild(p);});window.addEventListener('load',()=>{if(document.readyState!=='complete'||document.getElementById('empty').textContent!=='Empty node updated')throw new Error('load checkpoint fixture');});</script></body></html>")
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path in ("/defer.html","/defer.js"):
            if self.path=="/defer.js":
                body=b"document.getElementById('b').textContent='Deferred ran';"
                ctype="application/javascript"
            else:
                body=b"<html><body><p id='a'>Before</p><p id='b'>Before</p><img src='/photo.png'><script>document.getElementById('a').textContent='Essential ran';</script><script defer src='/defer.js'></script></body></html>"
                ctype="text/html"
            self.send_response(200);self.send_header("Content-Type",ctype);self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/queued.html":
            # 19 images: 12 load in the early batch (script-heavy pages),
            # leaving exactly 7 in the cooperative queue for the scroll check.
            body=(b"<html><body><h1>Queued images</h1>"+b"<p>Scrollable content before images</p>"*30+b"".join(f"<img src='/queued-photo{i}.png' alt='Photo'>".encode() for i in range(19))+b"<script>void 0;</script>"*8+b"</body></html>")
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/heavy.html":
            body=(b"<html><body><h1>Progressive heavy document</h1><img src='/photo.png'><img src='/photo.png'><img src='/photo.jpg'><p id='heavy'>Before</p>"+b"<script>void 0;</script>"*8+b"<script>let h5jobs=0;function h5next(){if(++h5jobs<10000)Promise.resolve().then(h5next);else document.getElementById('heavy').textContent='Ready';}Promise.resolve().then(h5next);</script></body></html>")
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/index.html":
            body=b"<html><head><title>Hi5 test</title><link rel='stylesheet' href='/style.css?"+b"x"*1800+b"'></head><body><h1 style='color:#112233'>Hi5Browser qualification</h1><p id='demo' class='copy'>Before</p><img src='/photo.png' alt='PNG'><img src='/photo.jpg' alt='JPEG'><script>document.getElementById('demo').textContent = 'After';</script><a href='/get.exe'>Download EXE</a></body></html>"
            self.send_response(200);self.send_header("Content-Type","text/html");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and (self.path in ("/style.css","/photo.png","/photo.jpg") or self.path=="/style.css?"+"x"*1800 or self.path in tuple(f"/queued-photo{i}.png" for i in range(19))):
            if self.path.startswith("/style.css"):body=b".copy { color: #245678; }";ctype="text/css"
            else:
                if self.path.startswith("/queued-photo"):
                    # Server latency keeps the queue pending for the scroll
                    # check now that the client adds no artificial delay.
                    time.sleep(0.35)
                import io
                from PIL import Image
                f=io.BytesIO();Image.new("RGB",(80,48),(230,50,70)).save(f,format="PNG" if self.path.endswith("png") else "JPEG");body=f.getvalue();ctype="image/png" if self.path.endswith("png") else "image/jpeg"
            self.send_response(200);self.send_header("Content-Type",ctype);self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/image.bmp":
            body=b"BM"+struct.pack("<IHHI",58,0,0,54)+struct.pack("<IiiHHIIiiII",40,1,1,1,24,0,4,0,0,0,0)+bytes([0,0,255,0])
            self.send_response(200);self.send_header("Content-Type","image/bmp");self.send_header("Content-Length",str(len(body)));self.send_header("Connection","close");self.end_headers();self.wfile.write(body);self.close_connection=True;return
        if MODE=="browse" and self.path=="/get.exe":
            self.send_response(302);self.send_header("Location","/hello.exe");self.send_header("Content-Length","0");self.send_header("Connection","close");self.end_headers();self.close_connection=True;return
        if self.path!="/hello.exe":self.send_error(404);return
        self.send_response(200);self.send_header("Content-Type","application/octet-stream")
        if MODE in ("length","large","sevenzip","msi","browse"):self.send_header("Content-Length",str(len(PAYLOAD)))
        elif MODE=="chunked":self.send_header("Transfer-Encoding","chunked")
        self.send_header("Connection","close");self.end_headers()
        if MODE=="chunked":
            for i in range(0,len(PAYLOAD),137):
                chunk=PAYLOAD[i:i+137]
                self.wfile.write(("%x\r\n"%len(chunk)).encode()+chunk+b"\r\n");self.wfile.flush()
            self.wfile.write(b"0\r\nX-Test: yes\r\n\r\n")
        else:self.wfile.write(PAYLOAD)
        self.close_connection=True
def main():
    code,var=firmware()
    with http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler) as server,tempfile.TemporaryDirectory(prefix="hi5os-net-") as td:
        threading.Thread(target=server.serve_forever,daemon=True).start()
        tmp=pathlib.Path(td);data=tmp/"data.img";shutil.copyfile(ROOT/"dist/hi5os-data-v1.img",data)
        vars=tmp/"vars.fd";shutil.copyfile(var,vars);log=ROOT/"dist"/f"network-{MODE}{SUFFIX}.log";log.unlink(missing_ok=True)
        qmp=tmp/"qmp.sock";system=ROOT/"dist/hi5os-v0.3.4.img"
        # Close-delimited test uses real SLIRP host-loopback TCP, in CI network namespace.
        net="user,id=n0" if MODE in ("close","browse") else f"user,id=n0,restrict=on,guestfwd=tcp:10.0.2.200:8080-tcp:127.0.0.1:{server.server_port}"
        capture=ROOT/"dist"/f"network-{MODE}{SUFFIX}.pcap"
        cmd=["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","qemu64","-m","512","-smp","1",
        "-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={vars}",
        "-drive",f"if=none,id=os,format=raw,readonly=on,file={system}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1",
        "-drive",f"if=none,id=data,format=raw,file={data}","-device","ide-hd,bus=ide.1,drive=data,bootindex=2",
        "-netdev",net,"-device",f"{NIC},netdev=n0,mac=52:54:00:12:34:56",*([] if MODE in ("sevenzip","msi") else ["-object",f"filter-dump,id=cap,netdev=n0,file={capture}"]),
        "-vga","std","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"]
        debug=ROOT/"dist"/f"network-{MODE}-cpu.log"
        if MODE=="browse":cmd.extend(["-d","int,cpu_reset","-D",str(debug)])
        first_log=None
        proc=subprocess.Popen(cmd)
        def wait(marker,seconds=30):
            end=time.monotonic()+seconds
            while time.monotonic()<end:
                b=log.read_bytes() if log.exists() else b""
                if marker in b:return b
                if proc.poll() is not None or b"H5K: FAIL " in b or b"H5K: PANIC" in b or b"H5K: HTTP_DOWNLOAD_FAILED" in b:raise RuntimeError(f"Guest failed (QEMU returncode={proc.poll()}): {b!r}")
                time.sleep(.1)
            raise RuntimeError(f"Missing {marker!r}: {b!r}")
        try:
            stage("boot to KERNEL_READY")
            validate(wait(b"H5K: KERNEL_READY",60))
            with socket.socket(socket.AF_UNIX) as sock:
                sock.settimeout(5);sock.connect(str(qmp));stream=sock.makefile("rwb");json.loads(stream.readline())
                def call(name,args=None):
                    stream.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());stream.flush()
                    while True:
                        reply=json.loads(stream.readline())
                        if "error" in reply:raise RuntimeError(reply["error"])
                        if "return" in reply:return reply["return"]
                call("qmp_capabilities")
                def key(k):
                    # HMP uses named keys; a literal '-' is a key-combination separator.
                    k={"-":"minus","_":"shift-minus"}.get(k,k)
                    result=call("human-monitor-command",{"command-line":"sendkey "+k})
                    if result and ("invalid" in result.lower() or "unknown" in result.lower() or "error" in result.lower()):
                        raise RuntimeError(f"QEMU sendkey {k!r} failed: {result}")
                    time.sleep(.3)
                key("6");wait(b"GUI_BROWSER_OPEN",5)
                if MODE=="close":
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/hello.exe":
                        key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                if MODE=="browse":
                    # Real desktop input against the protected native worker.
                    # A fresh log offset prevents boot fixtures or earlier events from passing a test.
                    def fresh(mark,action,timeout=30):
                        prior=len(log.read_bytes());action()
                        deadline=time.monotonic()+timeout
                        while time.monotonic()<deadline:
                            tail=log.read_bytes()[prior:]
                            if mark in tail:return tail
                            if proc.poll() is not None or b"H5K: FAIL " in tail or b"H5K: PANIC" in tail or b"HI5SCRIPT_BROWSER_WORKER_FAILED" in tail:raise RuntimeError(f"Isolated browser failed: {tail!r}")
                            time.sleep(.1)
                        raise RuntimeError(f"Missing live browser evidence {mark!r}: {tail!r}")
                    def metric(name,n):return name+f"0x{n:016x}".encode()
                    rendered=b"HI5SCRIPT_BROWSER_RENDERED_COUNT="
                    restored=b"HI5SCRIPT_BROWSER_RESTORED_COUNT="
                    stage("isolated worker tabs")
                    def demo():
                        key("ctrl-l")
                        for ch in "hi5:script":key({":":"shift-semicolon"}.get(ch,ch))
                        key("ret")
                    fresh(metric(rendered,0),demo)
                    for count in (1,2):fresh(metric(rendered,count),lambda:key("ctrl-k"))
                    fresh(metric(b"BROWSER_TAB_ACTIVE=",1),lambda:key("ctrl-t"))
                    fresh(metric(rendered,0),demo)
                    fresh(metric(rendered,1),lambda:key("ctrl-k"))
                    fresh(metric(restored,2),lambda:key("ctrl-tab"))
                    fresh(metric(rendered,3),lambda:key("ctrl-k"))
                    fresh(metric(restored,1),lambda:key("ctrl-tab"))
                    fresh(metric(rendered,2),lambda:key("ctrl-k"))
                    tail=fresh(metric(rendered,0),lambda:key("ctrl-r"))
                    assert b"HI5SCRIPT_BROWSER_WORKER_CANCELLED" in tail,"Reload leaked worker"
                    fresh(metric(rendered,1),lambda:key("ctrl-k"))
                    tail=fresh(metric(restored,3),lambda:key("ctrl-w"))
                    assert b"HI5SCRIPT_BROWSER_WORKER_CANCELLED" in tail,"Tab close leaked worker"
                    fresh(metric(rendered,4),lambda:key("ctrl-k"))
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-isolated-worker-512m.ppm")})
                    print("PASS: live isolated browser worker, independent tab counts, reload and close")
                    stage("auto.html automatic JS")
                    # Default-on JavaScript must execute without Ctrl+J.
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/auto.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    tail=fresh(b"WEB_CORE_JS_DOM_UPDATES=0x0000000000000001",lambda:key("ret"),45)
                    assert b"HI5SCRIPT_BROWSER_WORKER_CANCELLED" in tail,"Navigation leaked worker"
                    stage("index.html progressive paint")
                    # Default-on HTML/CSS/script paint must precede the image stage.
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/index.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    tail=fresh(b"BROWSER_NATIVE_PAINT_IMAGES=",lambda:key("ret"),90)
                    markers=[b"BROWSER_NATIVE_PAINT_HTML",b"BROWSER_NATIVE_PAINT_CSS",b"BROWSER_NATIVE_SCRIPT_BEFORE_IMAGES",b"WEB_CORE_JS_DOM_UPDATES=",b"BROWSER_NATIVE_IMAGES_BEGIN",b"BROWSER_NATIVE_PAINT_IMAGES="]
                    assert all(m in tail for m in markers),tail[-5000:]
                    assert [tail.index(m) for m in markers]==sorted(tail.index(m) for m in markers),"Native paint order regression"
                    wait(b"BROWSER_IMAGES_LOADED=0x0000000000000002",45)
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-native-progressive-512m.ppm")})
                    print("PASS: native HTML/CSS paint and automatic JavaScript precede progressive images")
                    stage("heavy.html early images")
                    # Heavy documents paint their initial unique images first.
                    before=len(getattr(server,"browser_paths",[]))
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/heavy.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    tail=fresh(b"BROWSER_NATIVE_TOTAL_ASSET_TICKS=",lambda:key("ret"),90)
                    markers=[b"BROWSER_NATIVE_PAINT_CSS",b"BROWSER_NATIVE_EARLY_IMAGE_PAINT=",b"BROWSER_NATIVE_SCRIPT_AFTER_EARLY_IMAGES",b"WEB_CORE_JS_DOM_UPDATES=0x0000000000000001",b"BROWSER_NATIVE_TOTAL_ASSET_TICKS="]
                    assert all(m in tail for m in markers) and [tail.index(m) for m in markers]==sorted(tail.index(m) for m in markers),"Heavy page early paint order"
                    assert b"BROWSER_JS_QUEUE_STARTED" in tail and b"BROWSER_JS_QUEUE_FINISHED" in tail,"Document JS queue did not complete"
                    assert b"WEB_CORE_JS_DEFERRED_JOBS=0x0000000000002710" in tail,"10,000-job native Promise chain did not complete"
                    actual=getattr(server,"browser_paths",[])[before:]
                    assert actual.count("/photo.png")==1 and actual.count("/photo.jpg")==1,"Duplicate image URL was downloaded again"
                    assert b"BROWSER_IMAGES_LOADED=0x0000000000000002" in tail and b"BROWSER_NATIVE_SCRIPT_FETCH_TICKS=" in tail,"Heavy page assets/timing incomplete"
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-heavy-progressive-512m.ppm")})
                    print("PASS: initial images before heavy script execution, duplicate resource sharing and timing")
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/queued.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    stage("queued.html image queue scroll")
                    tail=fresh(b"BROWSER_IMAGE_QUEUE_PENDING=0x0000000000000007",lambda:key("ret"),90)
                    # Queued fixture images carry server latency (the client
                    # adds no artificial delay). Send real extended keyboard
                    # input, require a changed scroll position before queue completion.
                    # The queue now steps without artificial delay, so repeat
                    # the scroll key until a scheduler gap processes it.
                    scroll_prior=len(log.read_bytes());scroll_deadline=time.monotonic()+15
                    while b"BROWSER_IMAGE_QUEUE_SCROLL_OK" not in log.read_bytes()[scroll_prior:] and time.monotonic()<scroll_deadline:
                        key("pgdn");time.sleep(.5)
                    assert b"BROWSER_IMAGE_QUEUE_SCROLL_OK" in log.read_bytes()[scroll_prior:],"Image queue scroll input not processed"
                    wait(b"BROWSER_IMAGE_QUEUE_COMPLETE",45)
                    wait(b"BROWSER_IMAGES_LOADED=0x0000000000000013",45)
                    print("PASS: cooperative image queue processed actual scrolling input between requests and completed")
                    stage("defer.html deferred script order")
                    # Defer scripts run after the image stage, essential first.
                    before=len(getattr(server,"browser_paths",[]))
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/defer.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    tail=fresh(b"BROWSER_NATIVE_TOTAL_ASSET_TICKS=",lambda:key("ret"),90)
                    markers=[b"BROWSER_JS_DEFERRED_AFTER_IMAGES",b"BROWSER_NATIVE_IMAGES_BEGIN",b"BROWSER_JS_DEFERRED_RESUMED",b"BROWSER_JS_QUEUE_FINISHED"]
                    assert all(m in tail for m in markers) and [tail.index(m) for m in markers]==sorted(tail.index(m) for m in markers),"Deferred script stage order"
                    actual=getattr(server,"browser_paths",[])[before:]
                    assert "/photo.png" in actual and "/defer.js" in actual and actual.index("/photo.png")<actual.index("/defer.js"),f"Deferred script fetched before image: {actual}"
                    assert b"WEB_CORE_JS_DOM_UPDATES=0x0000000000000002" in tail and b"WEB_CORE_JS_SKIPPED_BUDGET=0x0000000000000000" in tail,"Deferred DOM update or budget marker missing"
                    print("PASS: essential script, then images, then deferred script")
                    stage("stage710.html canvas/worker/ws/media/csp")
                    before=len(getattr(server,"browser_paths",[]))
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/stage710.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    tail=fresh(b"BROWSER_MEDIA_PLAYING",lambda:key("ret"),90)
                    # Worker/WS channel dispatch may land just after
                    # autoplay starts; wait for the last marker, then
                    # assert over the whole stage segment.
                    deadline=time.monotonic()+30
                    while b"BROWSER_WS_OPEN" not in log.read_bytes() and time.monotonic()<deadline:time.sleep(.1)
                    time.sleep(2)
                    tail=log.read_bytes().rsplit(b"BROWSER_CSP_META",1)[-1]
                    for marker in (b"BROWSER_CANVAS_PAINTED=",b"BROWSER_WORKER_STARTED",b"BROWSER_WORKER_MESSAGE",b"BROWSER_WS_CONNECTED",b"BROWSER_MEDIA_PROBED=",b"BROWSER_CSP_BLOCKED",b"BROWSER_MEDIA_PLAYING"):
                        assert marker in tail,f"stage710 marker {marker!r} missing: {tail[-3000:]!r}"
                    actual=getattr(server,"browser_paths",[])[before:]
                    assert "/clip.mp4" in actual,f"media not fetched: {actual}"
                    assert "/blocked.png" not in actual,f"CSP img-src none not enforced: {actual}"
                    assert getattr(server,"ws_connected",False),"websocket upgrade did not reach server"
                    assert getattr(server,"ws_echoed",None)==b"ping","websocket frame not received"
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-stage710-512m.ppm")})
                    print("PASS: canvas painted, blob worker, websocket echo, MJPEG media playing, CSP img blocked")
                    stage("csp.html header policy")
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/csp.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    tail=fresh(b"BROWSER_CSP_HEADER",lambda:key("ret"),60)
                    deadline=time.monotonic()+30
                    while b"BROWSER_CSP_BLOCKED" not in log.read_bytes().rsplit(b"BROWSER_CSP_HEADER",1)[-1] and time.monotonic()<deadline:time.sleep(.1)
                    tail=log.read_bytes().rsplit(b"BROWSER_CSP_HEADER",1)[-1]
                    assert b"BROWSER_CSP_BLOCKED" in tail,"CSP script-src none did not block inline script"
                    assert b"WEB_CORE_JS_DOM_UPDATES=0x0000000000000001" not in tail,"CSP-blocked script still updated DOM"
                    print("PASS: CSP header captured and script-src 'none' enforced")

                    key("ctrl-l")
                    stage("hi5:bench")
                    for ch in "hi5:bench":key("shift-semicolon" if ch==":" else ch)
                    tail=fresh(b"JS_BENCH_BROWSER_OK",lambda:key("ret"),90)
                    for marker in (b"JS_BENCH_NATIVE_TICKS=",b"JS_BENCH_WASM_SETUP_TICKS=",b"JS_BENCH_WASM_EVAL_TICKS=",b"JS_BENCH_WASM_REPEAT_SETUP_TICKS=",b"JS_BENCH_WASM_REPEAT_EVAL_TICKS="):
                        assert marker in tail,marker
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-engine-benchmark-512m.ppm")})
                    print("PASS: actual browser local benchmark, native CPL3 and two fresh WASM realms")
                    stage("settings toggles + slow.html pointer")
                    key("ctrl-s");key("2");wait(b"BROWSER_AUTO_SCRIPT=0x0000000000000000",5);key("1");wait(b"BROWSER_AUTO_GRAPHICS=0x0000000000000000",5);key("ctrl-s")
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/slow.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    prior=len(log.read_bytes());key("ret")
                    deadline=time.monotonic()+8
                    while not getattr(server,"slow_started",False) and time.monotonic()<deadline:time.sleep(.05)
                    assert getattr(server,"slow_started",False),"Slow fixture did not start"
                    call("human-monitor-command",{"command-line":"mouse_move 30 12"})
                    deadline=time.monotonic()+3
                    while b"BROWSER_BUSY_POINTER_MOVED" not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.05)
                    tail=log.read_bytes()[prior:]
                    assert b"BROWSER_BUSY_POINTER_MOVED" in tail and b"BROWSER_PAGE_RENDERED" not in tail,"Pointer did not move while HTTP pending"
                    deadline=time.monotonic()+30
                    while b"BROWSER_PAGE_RENDERED" not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.1)
                    assert b"BROWSER_PAGE_RENDERED" in log.read_bytes()[prior:],"Slow fixture did not finish"
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/index.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    prior=log.read_bytes().count(b"BROWSER_PAGE_RENDERED");key("ret");deadline=time.monotonic()+30
                    while log.read_bytes().count(b"BROWSER_PAGE_RENDERED")<=prior and time.monotonic()<deadline:time.sleep(.1)
                    stage("manual graphics/script index.html")
                    assert log.read_bytes().count(b"BROWSER_PAGE_RENDERED")>prior,"Index document did not render"
                    wait(b"BROWSER_LINKS=0x0000000000000001",5)
                    wait(b"BROWSER_STYLE_BLOCKS=0x0000000000000001",5)
                    # Fresh offset: these markers also occur on earlier loads, and
                    # whole-log waits return while the synchronous CSS/image stage
                    # is still busy, losing the Ctrl+Shift+J keystroke. Wait for
                    # this load's pipeline to finish before sending it.
                    graphics_prior=len(log.read_bytes())
                    graphics_deadline=time.monotonic()+120
                    graphics_markers=(b"BROWSER_EXTERNAL_CSS_PARSE_BEGIN",b"BROWSER_EXTERNAL_CSS_PARSE_END",b"BROWSER_STYLESHEETS_LOADED=0x0000000000000001",b"BROWSER_IMAGES_LOADED=0x0000000000000002",b"BROWSER_STYLE_BLOCKS=0x0000000000000002",b"BROWSER_NATIVE_TOTAL_ASSET_TICKS=")
                    # CI runners lost the single Ctrl+I/Ctrl+Shift+J keystrokes
                    # while the guest was busy (runs #348/#349) although the
                    # same fixture passes locally. Re-send until the guest
                    # acknowledges each stage; assertions are unchanged.
                    graphics_tail=b"";next_ctrl_i=0
                    while time.monotonic()<graphics_deadline:
                        graphics_tail=log.read_bytes()[graphics_prior:]
                        if all(m in graphics_tail for m in graphics_markers):break
                        if time.monotonic()>=next_ctrl_i:
                            key("ctrl-i");next_ctrl_i=time.monotonic()+10
                        time.sleep(.1)
                    assert all(m in graphics_tail for m in graphics_markers),f"Manual graphics stage incomplete: {graphics_tail[-2000:]!r}"
                    assert "/style.css?"+"x"*1800 in server.browser_paths,"Long stylesheet request was not received byte-exact"
                    literal_prior=len(log.read_bytes());literal_deadline=time.monotonic()+60;next_literal=0
                    while b"BROWSER_LITERAL_UPDATES=0x0000000000000001" not in log.read_bytes()[literal_prior:] and time.monotonic()<literal_deadline:
                        if time.monotonic()>=next_literal:
                            key("ctrl-shift-j");next_literal=time.monotonic()+5
                        time.sleep(.1)
                    assert b"BROWSER_LITERAL_UPDATES=0x0000000000000001" in log.read_bytes()[literal_prior:],"Manual script stage did not produce literal updates"
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-page-512m.ppm")})
                    key("ctrl-1");wait(b"BROWSER_LINK_OPENED",5);wait(b"HTTP_REDIRECT_FOLLOWED",30)
                else:key("ret")
                wait(f"E1000_SELECTED_PCI_ID=0x{NIC_ID:016x}".encode(),5)
                wait(b"DHCP_ACK_OK",20);wait(b"HTTP_DOWNLOAD_OK",240 if MODE in ("large","sevenzip","msi") else 20)
                wait(f"HTTP_DOWNLOAD_BYTES=0x{len(PAYLOAD):016x}".encode(),2)
                wait({"length":b"HTTP_LENGTH_OK","close":b"HTTP_CLOSE_OK","chunked":b"HTTP_CHUNKED_OK","large":b"HTTP_LENGTH_OK","sevenzip":b"HTTP_LENGTH_OK","msi":b"HTTP_LENGTH_OK","browse":b"HTTP_LENGTH_OK"}[MODE],2)
                if MODE=="close":wait(b"HTTP_FIN_BYTES=",2)
                if MODE=="msi":
                    key("esc");key("4");wait(b"GUI_TERMINAL_OPEN",5)
                    for ch in "msiinfo":key(ch)
                    key("ret");wait(b"SHELL_MSIINFO_OK",120)
                    call("screendump",{"filename":str(ROOT/"dist"/"msi-inspect-512m.ppm")});call("quit");proc.wait(timeout=10);return
                if MODE=="sevenzip":
                    key("esc");key("4");wait(b"GUI_TERMINAL_OPEN",5)
                    for ch in "peinfo":key(ch)
                    key("ret");wait(b"SHELL_PEINFO_OK",30)
                    wait(f"PE_FILE_CRC=0x{zlib.crc32(PAYLOAD):016x}".encode(),2)
                    call("screendump",{"filename":str(ROOT/"dist"/"7zip-imports-512m.ppm")})
                    for ch in "pereloc":key(ch)
                    key("ret");wait(b"SHELL_PERELOC_OK",60)
                    call("screendump",{"filename":str(ROOT/"dist"/"7zip-relocated-512m.ppm")})
                    for ch in "winfault":key(ch)
                    key("ret");wait(b"SHELL_WINFAULT_OK",30);wait(b"TRIAL_DLL_RESOLVER_OK",2)
                    for ch in "install7zip":key(ch)
                    key("ret");wait(b"SHELL_INSTALL7ZIP_OK",120)
                    # Real cold boot: keep -no-reboot to detect guest resets/triple faults.
                    call("quit");proc.wait(timeout=10)
                    if proc.returncode!=0:raise RuntimeError("First VM exited unsuccessfully")
                    first_log=log
                    log=ROOT/"dist"/"network-sevenzip-cold.log";log.unlink(missing_ok=True)
                    qmp2=tmp/"qmp-cold.sock";vars2=tmp/"vars-cold.fd";shutil.copyfile(var,vars2)
                    cmd2=cmd.copy()
                    cmd2[cmd2.index(f"if=pflash,format=raw,file={vars}")]=f"if=pflash,format=raw,file={vars2}"
                    cmd2[cmd2.index(f"file:{first_log}")]=f"file:{log}"
                    cmd2[cmd2.index(f"unix:{qmp},server=on,wait=off")]=f"unix:{qmp2},server=on,wait=off"
                    # No fixture forwarding on the second boot: executable must come from disk.
                    cmd2[cmd2.index(net)]="user,id=n0,restrict=on"
                    proc=subprocess.Popen(cmd2)
                    validate(wait(b"H5K: KERNEL_READY",90))
                    with socket.socket(socket.AF_UNIX) as sock2:
                        sock2.settimeout(5);sock2.connect(str(qmp2));stream=sock2.makefile("rwb");json.loads(stream.readline())
                        call("qmp_capabilities")
                        key("4");wait(b"GUI_TERMINAL_OPEN",5)
                        for ch in "7za -h":key({" ":"spc","-":"minus"}.get(ch,ch))
                        key("ret");wait(b"APP_7ZIP_LOADED",120);wait(b"TRIAL_ENTER_7ZIP",30);wait(b"SHELL_7ZIP_RETURNED",30)
                        assert b"HTTP_DOWNLOAD_OK" not in log.read_bytes(),"Unexpected second boot download"
                        call("screendump",{"filename":str(ROOT/"dist"/"7zip-trial-512m.ppm")});call("quit")
                    proc.wait(timeout=10)
                    if proc.returncode!=0:raise RuntimeError("Second VM exited unsuccessfully")
                    with data.open("rb") as fh:
                        fh.seek(8192*512);h=fh.read(512);body=fh.read(len(PAYLOAD))
                    assert h[:8]==b"H5APP001" and struct.unpack_from("<I",h,12)[0]==len(PAYLOAD)
                    assert struct.unpack_from("<I",h,508)[0]==zlib.crc32(h[:508])
                    assert body==PAYLOAD
                    print("PASS: exact original 7-Zip installed on disk and loaded after reboot; startup probe returned (help qualification separate)")
                    return
                if MODE=="browse":
                    assert log.read_bytes().count(b"HTTP_DOWNLOAD_OK")>=2 and (log.read_bytes().count(b"NET_TCP_OK")>=3 or log.read_bytes().count(b"HTTP_CONN_REUSED")>=1),"Missing page, redirect or download fetch (independent or reused connection)"
                stage("download save/reopen")
                key("f9");wait(b"DOWNLOAD_SAVED",90 if MODE=="large" else 10)
                wait(f"DOWNLOAD_SAVED_CRC=0x{zlib.crc32(PAYLOAD):016x}".encode(),2)
                key("f10");wait(b"GUI_DOWNLOAD_REOPENED",90 if MODE=="large" else 5)
                call("screendump",{"filename":str(ROOT/"dist"/f"browser-{MODE}-512m.ppm")})
                if MODE=="browse":
                    key("ctrl-l")
                    stage("bitmap/form/settings")
                    for ch in f"http://10.0.2.2:{server.server_port}/image.bmp":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    key("ret");wait(b"BROWSER_BITMAP_RENDERED",30)
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-image-512m.ppm")})
                    key("ctrl-b");wait(b"BROWSER_HISTORY_NAVIGATED",30)
                    key("ctrl-t");wait(b"BROWSER_TAB_COUNT=0x0000000000000002",5)
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/form.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    key("ret");wait(b"WEB_CORE_FORM_READY",30);key("ctrl-g")
                    for ch in "hi5 test":key("spc" if ch==" " else ch)
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-form-512m.ppm")})
                    prior=log.read_bytes().count(b"BROWSER_PAGE_RENDERED");key("ret");wait(b"WEB_CORE_FORM_SUBMITTED",5)
                    deadline=time.monotonic()+30
                    while not getattr(server,"form_received",False) and time.monotonic()<deadline:time.sleep(.1)
                    assert getattr(server,"form_received",False),"GET form submission did not reach server"
                    deadline=time.monotonic()+30
                    while log.read_bytes().count(b"BROWSER_PAGE_RENDERED")<=prior and time.monotonic()<deadline:time.sleep(.1)
                    assert log.read_bytes().count(b"BROWSER_PAGE_RENDERED")>prior,"Search response not rendered"
                    tail=log.read_bytes().rsplit(b"WEB_CORE_FORM_SUBMITTED",1)[-1]
                    assert b"BROWSER_LAYOUT_BLOCKS=0x0000000000000002" in tail,"Search result layout must contain two real blocks"
                    key("ctrl-s");wait(b"BROWSER_SETTINGS_OPEN",5)
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-settings-512m.ppm")})
                    key("3");wait(b"BROWSER_DIAGNOSTICS=0x0000000000000001",5)
                    key("3");wait(b"BROWSER_DIAGNOSTICS=0x0000000000000000",5)
                    key("ctrl-s");wait(b"BROWSER_SETTINGS_CLOSED",5)
                    key("ctrl-tab");wait(b"BROWSER_TAB_ACTIVE=0x0000000000000000",30)
                    key("ctrl-tab");wait(b"BROWSER_TAB_CACHE_RESTORED",30)
                    key("ctrl-l")
                    stage("dynamic.html manual JS")
                    for ch in f"http://10.0.2.2:{server.server_port}/dynamic.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    prior=log.read_bytes().count(b"BROWSER_PAGE_RENDERED");key("ret")
                    deadline=time.monotonic()+30
                    while log.read_bytes().count(b"BROWSER_PAGE_RENDERED")<=prior and time.monotonic()<deadline:time.sleep(.1)
                    assert log.read_bytes().count(b"BROWSER_PAGE_RENDERED")>prior,"Dynamic fixture did not render"
                    key("ctrl-j");wait(b"WEB_CORE_JS_EXECUTED=0x0000000000000002",90);wait(b"WEB_CORE_JS_DOM_UPDATES=0x0000000000000005",5)
                    wait(b"WEB_CORE_JS_EXTERNAL=0x0000000000000001",5);wait(b"WEB_CORE_JS_SKIPPED=0x0000000000000002",5);wait(b"WEB_CORE_JS_ERRORS=0x0000000000000001",5)
                    wait(b"WEB_CORE_NATIVE_QUICKJS_ACTIVE",5)
                    wait(b"NATIVE_JS_EXCEPTION_HEX=4572726f723a2066697874757265",5)
                    wait(b"WEB_CORE_NATIVE_JS_HEAP_LIMIT=0x0000000000800000",5) # 8 MiB native heap on the qualified 512 MiB VM
                    assert getattr(server,"script_received",False),"External script request missing"
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-dynamic-512m.ppm")})
                    key("ctrl-l")
                    stage("module.html")
                    for ch in f"http://10.0.2.2:{server.server_port}/module.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    prior=log.read_bytes().count(b"BROWSER_PAGE_RENDERED");key("ret")
                    deadline=time.monotonic()+30
                    while log.read_bytes().count(b"BROWSER_PAGE_RENDERED")<=prior and time.monotonic()<deadline:time.sleep(.1)
                    assert log.read_bytes().count(b"BROWSER_PAGE_RENDERED")>prior,"Module fixture did not render"
                    prior=len(log.read_bytes());key("ctrl-j");deadline=time.monotonic()+90
                    while b"WEB_CORE_JS_MODULES=0x0000000000000002" not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.1)
                    tail=log.read_bytes()[prior:]
                    assert b"WEB_CORE_NATIVE_QUICKJS_ACTIVE" in tail and b"WEB_CORE_JS_MODULE_REUSED" in tail and b"WEB_CORE_JS_MODULES=0x0000000000000002" in tail and b"WEB_CORE_JS_DOM_UPDATES=0x0000000000000002" in tail and b"WEB_CORE_JS_MODULE_ERRORS=0x0000000000000000" in tail,"Module import or Promise DOM update failed"
                    assert getattr(server,"module_received",0)==2,"Module resources not downloaded"
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-module-512m.ppm")})
                    key("ctrl-l")
                    stage("events/timers/api/layout/js-nav/long")
                    for ch in f"http://10.0.2.2:{server.server_port}/events.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    prior=log.read_bytes().count(b"BROWSER_PAGE_RENDERED");key("ret")
                    deadline=time.monotonic()+30
                    while log.read_bytes().count(b"BROWSER_PAGE_RENDERED")<=prior and time.monotonic()<deadline:time.sleep(.1)
                    assert log.read_bytes().count(b"BROWSER_PAGE_RENDERED")>prior,"Event fixture did not render"
                    prior=len(log.read_bytes());key("ctrl-j");deadline=time.monotonic()+90
                    while b"WEB_CORE_JS_EXECUTED=" not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.1)
                    assert b"WEB_CORE_JS_EXECUTED=0x0000000000000001" in log.read_bytes()[prior:],"Event script did not initialise"
                    def event_click(expected):
                        prior=len(log.read_bytes());key("ctrl-k");deadline=time.monotonic()+30
                        marker=b"WEB_CORE_JS_CLICK_UPDATES="+f"0x{expected:016x}".encode()
                        while marker not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.1)
                        assert marker in log.read_bytes()[prior:],"Persistent click state failed"
                    def event_switch(index):
                        prior=len(log.read_bytes());key("ctrl-tab");deadline=time.monotonic()+30
                        marker=b"BROWSER_TAB_ACTIVE="+f"0x{index:016x}".encode()
                        while marker not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.1)
                        assert marker in log.read_bytes()[prior:],"Tab switch failed"
                        return log.read_bytes()[prior:]
                    def event_load(path):
                        requests_before=len(getattr(server,"browser_paths",[]))
                        key("ctrl-l")
                        for ch in f"http://10.0.2.2:{server.server_port}/{path}":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                        prior=log.read_bytes().count(b"BROWSER_PAGE_RENDERED");key("ret")
                        deadline=time.monotonic()+30
                        while log.read_bytes().count(b"BROWSER_PAGE_RENDERED")<=prior and time.monotonic()<deadline:time.sleep(.1)
                        assert log.read_bytes().count(b"BROWSER_PAGE_RENDERED")>prior,"Event document did not load"
                        actual=getattr(server,"browser_paths",[])[requests_before:]
                        assert "/"+path in actual,f"Requested /{path}, server received {actual!r}"
                        prior=len(log.read_bytes());key("ctrl-j");deadline=time.monotonic()+90
                        # Wait for the terminal metric of the JS report block:
                        # capturing at EXECUTED races the following
                        # DOM_UPDATES/ERRORS lines in the serial log.
                        while b"WEB_CORE_JS_SKIPPED_BUDGET=" not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.1)
                        assert b"WEB_CORE_JS_EXECUTED=0x0000000000000001" in log.read_bytes()[prior:],"Event document did not initialise"
                        return log.read_bytes()[prior:]
                    event_click(1)
                    event_switch(0)
                    tail=event_load("events2.html")
                    assert b"WEB_CORE_JS_LIVE_TABS=0x0000000000000002" in tail,"Two live sessions required"
                    event_click(1)
                    assert b"WEB_CORE_JS_TAB_RESTORED=0x0000000000000001" in event_switch(1)
                    event_click(1);event_click(0)
                    assert b"WEB_CORE_JS_TAB_RESTORED=0x0000000000000000" in event_switch(0)
                    event_click(1);event_click(0)
                    # Third live context evicts the least recently used (tab 1).
                    key("ctrl-t")
                    tail=event_load("events3.html")
                    assert b"WEB_CORE_JS_TAB_EVICTED=0x0000000000000001" in tail and b"WEB_CORE_JS_LIVE_TABS=0x0000000000000002" in tail,"LRU context eviction failed"
                    event_click(1)
                    key("ctrl-w")
                    event_switch(0)
                    event_click(0)
                    event_switch(1)
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-events-512m.ppm")})
                    prior=len(log.read_bytes())
                    event_load("timers.html")
                    marker=b"WEB_CORE_JS_TIMER_CALLBACKS=0x0000000000000001"
                    deadline=time.monotonic()+45
                    while log.read_bytes()[prior:].count(marker)<3 and time.monotonic()<deadline:time.sleep(.1)
                    time.sleep(1.2)
                    tail=log.read_bytes()[prior:]
                    assert tail.count(marker)==3 and tail.count(b"WEB_CORE_JS_TIMER_UPDATES=0x0000000000000001")==3 and b"WEB_CORE_JS_TIMER_ERRORS=0x0000000000000001" in tail and b"WEB_CORE_JS_TIMER_FAILED" not in tail,"Timer callbacks, cancellation, interval or Promise update failed"
                    event_click(1)
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-timers-512m.ppm")})
                    prior=len(log.read_bytes());event_load("api.html")
                    deadline=time.monotonic()+60
                    while log.read_bytes()[prior:].count(b"WEB_CORE_API_RESULT=")<4 and time.monotonic()<deadline:time.sleep(.1)
                    tail=log.read_bytes()[prior:]
                    assert tail.count(b"WEB_CORE_API_RESULT=0x0000000000000001")==2 and tail.count(b"WEB_CORE_API_RESULT=0x0000000000000000")==2,"Fetch/XHR or origin/redirect policy failed"
                    assert getattr(server,"api_paths",[])==["/api-data","/api-missing","/api-redirect"],"Unexpected API requests"
                    event_click(1)
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-api-512m.ppm")})
                    tail=event_load("layout.html")
                    assert b"WEB_CORE_JS_DOM_UPDATES=0x0000000000000001" in tail and b"WEB_CORE_JS_ERRORS=0x0000000000000000" in tail,"Nested page script did not update the document"
                    image=ROOT/"dist"/"browser-nested-layout-512m.ppm"
                    call("screendump",{"filename":str(image)})
                    # Inspect actual guest framebuffer pixels, not synthetic layout metrics.
                    import re
                    ppm=image.read_bytes();header=re.match(rb"P6\s+(\d+)\s+(\d+)\s+255\n",ppm)
                    assert header,"Unexpected QEMU screenshot format"
                    w,h=map(int,header.groups());pixels=ppm[header.end():]
                    assert 0<w<=4096 and 0<h<=4096 and len(pixels)==w*h*3,"Invalid screenshot dimensions"
                    def bounds(rgb):
                        points=[];at=0
                        while True:
                            i=pixels.find(rgb,at)
                            if i<0:break
                            at=i+1
                            if i%3==0:
                                q=i//3;points.append((q%w,q//w))
                        assert len(points)>=100,f"Missing painted region {rgb.hex()}"
                        return min(x for x,y in points),min(y for x,y in points),max(x for x,y in points),max(y for x,y in points)
                    left=bounds(bytes.fromhex("36d5c0"));right=bounds(bytes.fromhex("ff875b"))
                    one=bounds(bytes.fromhex("296fbd"));two=bounds(bytes.fromhex("8d3ce3"))
                    assert left[2]<right[0] and abs(left[1]-right[1])<=2,"Grid cards are not side by side"
                    assert one[2]<two[0] and abs(one[1]-two[1])<=2 and one[1]>left[1] and two[2]<right[0],"Nested navigation is not horizontal within left card"
                    print("PASS: actual guest framebuffer nested CSS grid, flex navigation and inherited custom properties")
                    prior=len(log.read_bytes());event_load("js-nav.html")
                    deadline=time.monotonic()+30
                    nav_marker=b"H5K: WEB_CORE_JS_NAVIGATION\r\n"
                    def nav_complete(tail):
                        return nav_marker in tail and b"BROWSER_PAGE_RENDERED" in tail.split(nav_marker,1)[1] and getattr(server,"js_nav_received",False)
                    while not nav_complete(log.read_bytes()[prior:]) and time.monotonic()<deadline:time.sleep(.1)
                    tail=log.read_bytes()[prior:]
                    assert nav_complete(tail),"Script navigation did not load target"
                    assert b"HTTP_STATUS=0x00000000000000c8" in tail.split(nav_marker,1)[1],"Script navigation destination HTTP status was not 200"
                    prior=len(log.read_bytes());event_load("js-nav-blocked.html")
                    deadline=time.monotonic()+5
                    while b"WEB_CORE_JS_NAVIGATION_BLOCKED" not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.1)
                    assert b"WEB_CORE_JS_NAVIGATION_BLOCKED" in log.read_bytes()[prior:],"Cross-origin script navigation not blocked"
                    key("ctrl-l")
                    for ch in f"http://10.0.2.2:{server.server_port}/long.html":key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                    prior=len(log.read_bytes());key("ret")
                    deadline=time.monotonic()+30
                    while b"BROWSER_PAGE_RENDERED" not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.05)
                    assert b"BROWSER_PAGE_RENDERED" in log.read_bytes()[prior:],"Long-script fixture did not render"
                    # The page can already have queued its initial evaluation.
                    # Only explicitly start JS if automatic execution is absent.
                    deadline=time.monotonic()+1
                    while b"BROWSER_JS_QUEUE_STARTED" not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.01)
                    if b"BROWSER_JS_QUEUE_STARTED" not in log.read_bytes()[prior:]:
                        call("human-monitor-command",{"command-line":"sendkey ctrl-j"})
                    deadline=time.monotonic()+10
                    while b"BROWSER_JS_NATIVE_EVAL_QUEUED" not in log.read_bytes()[prior:] and time.monotonic()<deadline:time.sleep(.01)
                    tail=log.read_bytes()[prior:]
                    assert b"BROWSER_JS_NATIVE_EVAL_QUEUED" in tail and b"BROWSER_JS_QUEUE_FINISHED" not in tail,"Long native JS evaluation not pending"
                    pointer_prior=len(log.read_bytes())
                    call("human-monitor-command",{"command-line":"mouse_move 24 10"})
                    deadline=time.monotonic()+4
                    while b"BROWSER_JS_QUEUE_POINTER_MOVED" not in log.read_bytes()[pointer_prior:] and time.monotonic()<deadline:time.sleep(.01)
                    tail=log.read_bytes()[pointer_prior:]
                    assert b"BROWSER_JS_QUEUE_POINTER_MOVED" in tail and b"BROWSER_JS_QUEUE_FINISHED" not in tail,"Pointer did not move during pending native JavaScript"
                    escape_prior=len(log.read_bytes())
                    call("human-monitor-command",{"command-line":"sendkey esc"})
                    deadline=time.monotonic()+15
                    while b"BROWSER_JS_QUEUE_CANCELLED" not in log.read_bytes()[escape_prior:] and time.monotonic()<deadline:time.sleep(.05)
                    tail=log.read_bytes()[escape_prior:]
                    assert b"BROWSER_JS_QUEUE_ESCAPE" in tail and b"BROWSER_JS_QUEUE_CANCELLED" in tail and b"BROWSER_JS_QUEUE_FINISHED" not in log.read_bytes()[prior:],"Escape did not cancel pending JavaScript"
                    print("PASS: fresh pointer movement and Escape cancelled native JavaScript queue",flush=True)
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-cancel-512m.ppm")})
                    key("ctrl-w");wait(b"BROWSER_TAB_COUNT=0x0000000000000001",30)
                    # Mount/initialise the fresh test volume explicitly; never format a user's disk automatically.
                    key("esc");key("f2");key("ctrl-h");wait(b"HI5FS_EXPLORER",10)
                    for ch in "init":key(ch)
                    key("ret");wait(b"HI5FS_MOUNTED",30);key("esc");key("6")
                    def enter_url(path):
                        key("ctrl-l")
                        for ch in f"http://10.0.2.2:{server.server_port}"+path:key({":":"shift-semicolon","/":"slash",".":"dot"}.get(ch,ch))
                        key("ret")
                    stage("photos save/reopen")
                    enter_url("/photos.html");key("ctrl-shift-m");wait(b"BROWSER_IMAGE_CONTEXT",20)
                    key("3");wait(b"BROWSER_PHOTO_SAVED=web-image-1.png",30);wait(b"BROWSER_PHOTO_REOPENED",30);wait(b"NATIVE_APP_OPEN=Hi5Photos",10)
                    call("screendump",{"filename":str(ROOT/"dist"/"browser-photo-open-512m.ppm")})
                    key("esc");key("6");enter_url("/photo.jpg");key("f9");wait(b"BROWSER_PHOTO_SAVED=web-image-1.jpg",30)
                    key("esc");key("ctrl-alt-a")
                    for ch in "hi5photos":key(ch)
                    key("ret");key("ctrl-o")
                    for ch in "web-image-1.jpg":key({".":"dot","-":"minus"}.get(ch,ch))
                    key("ret");wait(b"NATIVE_IMAGE_SIZE=640x480",30)
                call("quit")
            proc.wait(timeout=10)
            with data.open("rb") as fh:
                fh.seek(64*512);h=fh.read(512);body=fh.read(len(PAYLOAD))
            assert h[:8]==b"H5DL0002" and struct.unpack_from("<I",h,12)[0]==len(PAYLOAD)
            assert body==PAYLOAD
            url=(f"http://10.0.2.2:{server.server_port}/hello.exe" if MODE in ("close","browse") else "http://10.0.2.200:8080/hello.exe").encode()
            assert struct.unpack_from("<I",h,20)[0]==len(url) and h[24:24+len(url)]==url
            assert struct.unpack_from("<I",h,508)[0]==zlib.crc32(h[:508])
            if MODE=="browse":
                from hi5fs_guest import bank,FIRST
                raw=data.read_bytes();valid=[v for i in (FIRST,FIRST+17) if (v:=bank(raw,i)) is not None]
                paths=max(valid,key=lambda v:v[0])[1]
                for ext in ("png","jpg"):
                    matches=[v for k,v in paths.items() if k.endswith("/Documents/web-image-1."+ext)]
                    assert len(matches)==1 and matches[0]==(2,(ROOT/"target"/"hi5-image"/("fixture-large."+ext)).read_bytes()),"Image bytes changed"
                print("PASS: automatic JavaScript, browser image context save and direct JPEG saved byte-exact into Hi5FS and reopened in Hi5Photos")
            print(f"PASS: {MODE} HTTP downloaded binary and saved byte-exact fixture to dedicated data image")
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:proc.wait(timeout=5)
                except subprocess.TimeoutExpired:proc.kill();proc.wait()
            if first_log is not None:
                # Retain independent cold boot log and combined evidence for sevenzip.py.
                if log.exists():
                    with first_log.open("ab") as fh:fh.write(b"\n--- COLD BOOT ---\n"+log.read_bytes())
                log=first_log
            if log.exists():print(log.read_text(errors="replace"))
            if MODE=="browse" and debug.exists():
                # Preserve final CPU exception/reset context rather than flooding the job log.
                with debug.open("rb") as fh:fh.seek(max(0,debug.stat().st_size-12000));print(fh.read().decode(errors="replace"))
            server.shutdown()
if __name__=="__main__":
    try:main()
    except BaseException as exc:
        annotate_failure(exc);raise

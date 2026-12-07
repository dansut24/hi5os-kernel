#!/usr/bin/env python3
"""Real UTM guest TLS client -> actual service contract, isolated Ethernet and test CA."""
import hashlib,http.client,json,os,pathlib,ssl,subprocess,tempfile,threading,time
from PIL import Image
import io
import routed,tls_qualify
from smoke import ROOT
from hi5_chromium_utm_service import Server,PREFIX
HOST="downloads.hi5central.com"
TOKEN="0123456789abcdef0123456789abcdef"
# Synthetic public-class address in a disconnected deterministic Ethernet fixture.
# There is no real network route to this address in the guest.
routed.R=tls_qualify.R=bytes([1,1,1,1])
class FakeFrame:
    def __init__(self):self.actions=[]
    def render(self,action):
        self.actions.append(action)
        im=Image.new("RGB",(480,320),(36,85,164) if action[0]=="site" else (184,107,36))
        out=io.BytesIO();im.save(out,format="PNG");return out.getvalue()
def main():
    with tempfile.TemporaryDirectory(prefix="hi5-utm-tls-") as td:
        t=pathlib.Path(td);ca=t/"ca.pem";key=t/"ca.key";cert=t/"server.pem";serverkey=t/"server.key";csr=t/"server.csr";ext=t/"ext"
        def run(*a):subprocess.run(a,check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        run("openssl","req","-x509","-newkey","rsa:2048","-nodes","-keyout",str(key),"-out",str(ca),"-days","2","-subj","/CN=Hi5OS isolated UTM CI CA","-addext","basicConstraints=critical,CA:TRUE","-addext","keyUsage=critical,keyCertSign,cRLSign")
        run("openssl","req","-new","-newkey","rsa:2048","-nodes","-keyout",str(serverkey),"-out",str(csr),"-subj","/CN="+HOST)
        ext.write_text("basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:"+HOST+"\n")
        run("openssl","x509","-req","-in",str(csr),"-CA",str(ca),"-CAkey",str(key),"-CAcreateserial","-out",str(cert),"-days","2","-extfile",str(ext))
        subprocess.run(["/usr/bin/python3",str(ROOT/"scripts/prepare_tls.py"),str(ca)],check=True)
        env=os.environ.copy();env["RUSTFLAGS"]="-Lnative="+str(ROOT/"target/hi5-tls/test")+" -Lnative="+str(ROOT/"target/hi5-image");env["CARGO_TARGET_DIR"]=str(t/"cargo");env["HI5_CHROMIUM_UTM"]="1"
        subprocess.run(["cargo","build","--release","--locked","--target","x86_64-unknown-uefi"],cwd=ROOT,env=env,check=True)
        image=t/"test.img";kernel=t/"cargo/x86_64-unknown-uefi/release/hi5kernel.efi"
        assert 512<=kernel.stat().st_size<=32*1024*1024
        with image.open("wb") as f:f.truncate(64*1024*1024)
        run("mkfs.vfat","-F","32","-n","HI5TLS",str(image));run("mmd","-i",str(image),"::/EFI","::/EFI/BOOT")
        run("mcopy","-i",str(image),str(kernel),"::/EFI/BOOT/BOOTX64.EFI")
        copy=t/"verified.efi";run("mcopy","-i",str(image),"::/EFI/BOOT/BOOTX64.EFI",str(copy))
        assert hashlib.sha256(copy.read_bytes()).digest()==hashlib.sha256(kernel.read_bytes()).digest()
        ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);ctx.minimum_version=ctx.maximum_version=ssl.TLSVersion.TLSv1_2;ctx.load_cert_chain(cert,serverkey)
        fake=FakeFrame();requests=[]
        with Server(0,TOKEN,fake) as server:
            thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
            def handler(route,headers,payload):
                assert headers[b"host"]==HOST.encode() and not payload
                method,path,version=route.decode().split()
                assert method=="POST" and version=="HTTP/1.1" and path.startswith(PREFIX)
                assert headers[b"content-length"]==b"0"
                supplied=headers[b"authorization"].decode();assert supplied.startswith("Bearer ")
                conn=http.client.HTTPConnection("127.0.0.1",server.server_port,timeout=5)
                try:
                    conn.request("POST",path,body=b"",headers={"Authorization":supplied,"Content-Length":"0"})
                    res=conn.getresponse();body=res.read();requests.append((path,res.status))
                    return f"{res.status} {res.reason}".encode(),res.getheader("Content-Type").encode(),body
                finally:conn.close()
            def driver(trusted):
                def drive(call,key,wait,seen,log,errors):
                    def enter(text):
                        key("ctrl-l")
                        for c in text:key({":":"shift-semicolon","/":"slash",".":"dot"}.get(c,c))
                        prior=len(log.read_bytes());key("ret");return prior
                    def fresh(marker,prior):
                        end=time.monotonic()+55
                        while time.monotonic()<end:
                            b=log.read_bytes()
                            if errors:raise RuntimeError(str(errors))
                            if marker in b[prior:]:return b
                            time.sleep(.1)
                        raise RuntimeError(f"Missing marker {marker!r}: {log.read_text(errors='replace')[-2000:]}")
                    def pair(code):
                        enter("hi5:pair")
                        for c in code:key(c)
                        prior=len(log.read_bytes());key("ret");fresh(b"CHROMIUM_PAIR_CODE_READY",prior)
                    key("6");wait(b"GUI_BROWSER_OPEN",10)
                    pair("f"*32 if trusted else TOKEN)
                    prior=enter("http://www.bbc.co.uk/")
                    fresh(b"CHROMIUM_PUBLIC_FRAME_FAILED",prior)
                    if trusted:
                        assert requests==[(PREFIX+"site/bbc",401)] and not fake.actions
                        assert b"CHROMIUM_TLS_VERIFIED" in log.read_bytes()[prior:]
                        pair(TOKEN)
                        prior=enter("bbc.co.uk");fresh(b"CHROMIUM_PUBLIC_FRAME_READY",prior)
                        assert requests[-1]==(PREFIX+"site/bbc",200) and fake.actions==[("site","bbc")]
                        assert b"CHROMIUM_TLS_VERIFIED" in log.read_bytes()[prior:]
                        path=t/"utm-verified-guest.ppm";call("screendump",{"filename":str(path)})
                        with Image.open(path) as im:
                            count=sum(n for n,p in im.convert("RGB").getcolors(im.width*im.height) if p==(36,85,164))
                            assert count>300,count
                        prior=enter("hi5:news");fresh(b"CHROMIUM_PUBLIC_FRAME_READY",prior)
                        assert requests[-1]==(PREFIX+"site/news",200) and fake.actions[-1]==("site","news")
                        prior=enter("bbc.com/news/unknown");fresh(b"CHROMIUM_UTM_UNSUPPORTED_URL",prior)
                        assert len(requests)==3
                        print("PASS: real guest verified TLS, rejected wrong bearer, rendered BBC UK alias and News shortcut, blocked unsupported URL",flush=True)
                    else:
                        assert b"CHROMIUM_TLS_VERIFIED" not in log.read_bytes()[prior:]
                        assert requests==[(PREFIX+"site/bbc",401),(PREFIX+"site/bbc",200),(PREFIX+"site/news",200)]
                        print("PASS: shipping guest rejects isolated private test CA before transmitting authorization",flush=True)
                    assert TOKEN.encode() not in log.read_bytes() and b"ffffffffffffffffffffffffffffffff" not in log.read_bytes()
                return drive
            try:
                tls_qualify.qualify(image,ctx,HOST,True,t,handler=handler,driver=driver(True))
                tls_qualify.qualify(ROOT/"dist/hi5os-v0.3.4.img",ctx,HOST,False,t,handler=handler,driver=driver(False))
            finally:server.shutdown();thread.join(timeout=5)
if __name__=="__main__":main()

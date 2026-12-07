#!/usr/bin/env python3
"""Inside a network-none container: genuine Chromium and service API, not a mock."""
import http.client,io,json,os,pathlib,socket,ssl,threading,time,traceback
from PIL import Image,ImageChops
from hi5_chromium_utm_service import Server,Renderer,PREFIX
from hi5_chromium_utm_egress import Relay
TOKEN="0123456789abcdef0123456789abcdef"

class DiagnosticRenderer(Renderer):
    """Only used by CI, never return exception details to HTTP clients."""
    def render(self,action):
        print("CI renderer stage:",action[0],flush=True)
        try:
            return super().render(action)
        except Exception:
            traceback.print_exc()
            raise

def proxy_tls_preflight():
    # Independently establish a tunnel through the exact same relay the browser uses.
    # Verify the public server certificate, never intercept or disable TLS.
    with socket.create_connection(("127.0.0.1",18744),timeout=15) as sock:
        sock.sendall(b"CONNECT www.bbc.com:443 HTTP/1.1\r\nHost: www.bbc.com:443\r\n\r\n")
        head=b""
        while not head.endswith(b"\r\n\r\n"):
            b=sock.recv(1)
            if not b or len(head)>=8192:raise RuntimeError("Truncated proxy response")
            head+=b
        assert head.startswith(b"HTTP/1.1 200 "),head[:160]
        with ssl.create_default_context().wrap_socket(sock,server_hostname="www.bbc.com") as verified:
            print("PASS: approved BBC CONNECT tunnel and independently verified public certificate",verified.version(),flush=True)

def read_status(path):
    return {k:v.strip() for k,v in (line.split(":",1) for line in path.read_text().splitlines() if ":" in line)}

def verify_sandbox(renderer,label):
    # Zygote-forked renderers may retain a zygote command line in /proc.
    # Browser-level CDP supplies OS process IDs without ptrace or added privileges.
    proc=pathlib.Path("/proc")
    base=read_status(proc/"self/status")
    assert int(base["CapEff"],16)==0 and int(base["CapBnd"],16)==0
    assert base["NoNewPrivs"]=="1" and base["Seccomp"]=="2"
    session=renderer.browser.new_browser_cdp_session()
    snapshot={};rows=[]
    try:
        for attempt in range(20):
            snapshot=session.send("SystemInfo.getProcessInfo")["processInfo"]
            ids=sorted({int(p["id"]) for p in snapshot if p["type"].lower()=="renderer"})
            rows=[];missing=[]
            for pid in ids:
                try:
                    status=read_status(proc/str(pid)/"status")
                    rows.append({"pid":pid,"name":status["Name"],"filters":int(status["Seccomp_filters"]),"seccomp":status["Seccomp"],"cap_eff":status["CapEff"],"no_new_privs":status["NoNewPrivs"],"pid_namespace_depth":len(status["NSpid"].split())})
                except (FileNotFoundError,PermissionError,ProcessLookupError):
                    missing.append(pid)
            if rows and not missing:break
            renderer.page.wait_for_timeout(150)
        pathlib.Path(f"/evidence/sandbox-{label}.json").write_text(json.dumps({"baseline":{"filters":int(base["Seccomp_filters"]),"pid_namespace_depth":len(base["NSpid"].split())},"cdp":snapshot,"renderer_status":rows,"missing":missing},indent=2))
        assert rows and not missing,("Unable to resolve all CDP renderer process IDs",ids,missing)
        assert all(r["filters"]>int(base["Seccomp_filters"]) and r["seccomp"]=="2" and int(r["cap_eff"],16)==0 and r["no_new_privs"]=="1" and r["pid_namespace_depth"]>len(base["NSpid"].split()) for r in rows),rows
        print("PASS: CDP-identified renderers have additional seccomp filters, nested PID namespaces, no effective capabilities:",label,flush=True)
    finally:session.detach()

def main():
    assert os.geteuid()!=0
    assert len(pathlib.Path("/proc/net/route").read_text().strip().splitlines())==1
    try:
        with socket.create_connection(("1.1.1.1",443),timeout=2):raise AssertionError("Direct network unexpectedly allowed")
    except OSError:pass
    print("PASS: non-root worker, no IP route, direct egress unavailable",flush=True)
    with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as s:
        s.settimeout(5);s.connect("/egress/proxy.sock")
        s.sendall(b"CONNECT 127.0.0.1:443 HTTP/1.1\r\nHost: 127.0.0.1:443\r\n\r\n")
        assert b"403" in s.recv(4096)
    with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as s:
        s.settimeout(5);s.connect("/egress/proxy.sock")
        s.sendall(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n")
        assert b"403" in s.recv(4096)
    print("PASS: restricted proxy rejects private and non-allowlisted destinations",flush=True)
    with Relay("/egress/proxy.sock") as relay:
        relay_thread=threading.Thread(target=relay.serve_forever,daemon=True);relay_thread.start()
        try:
            proxy_tls_preflight()
        except Exception:
            print("FAIL: proxy tunnel/TLS preflight",flush=True)
            traceback.print_exc()
            relay.shutdown();relay_thread.join(timeout=3)
            raise
        renderer=DiagnosticRenderer(proxy="http://127.0.0.1:18744")
        try:
            print("CI renderer stage: sandboxed Chromium startup",flush=True)
            renderer.start()
            print("PASS: sandboxed Chromium launched",renderer.browser.version,flush=True)
            renderer.page.goto("data:text/html,<title>Hi5%20isolated%20startup</title><p>local</p>")
            assert renderer.page.title()=="Hi5 isolated startup"
            print("PASS: sandboxed Chromium executes local document",flush=True)
            verify_sandbox(renderer,"startup")
        except Exception:
            print("FAIL: sandboxed Chromium startup or local document",flush=True)
            traceback.print_exc()
            renderer.close();relay.shutdown();relay_thread.join(timeout=3)
            raise
        report={};errors=[];done=threading.Event()
        with Server(0,TOKEN,renderer,ttl=180) as service:
            def client():
                def post(path,token=TOKEN):
                    conn=http.client.HTTPConnection("127.0.0.1",service.server_port,timeout=55)
                    try:
                        conn.request("POST",PREFIX+path,body=b"",headers={"Authorization":"Bearer "+token,"Content-Length":"0"})
                        response=conn.getresponse();return response.status,response.read()
                    finally:conn.close()
                try:
                    status,_=post("site/news","wrong");assert status==401
                    status,data=post("site/news");assert status==200,status
                    with Image.open(io.BytesIO(data)) as im:
                        assert im.size==(480,320)
                        assert len(im.convert("RGB").getcolors(480*320))>100
                        im.save("/evidence/bbc-news.png")
                    status,data=post("v/scroll/down");assert status==200,status
                    with Image.open(io.BytesIO(data)) as im:
                        im.save("/evidence/bbc-news-scrolled.png")
                    with Image.open("/evidence/bbc-news.png") as a,Image.open("/evidence/bbc-news-scrolled.png") as b:
                        assert ImageChops.difference(a.convert("RGB"),b.convert("RGB")).getbbox()
                    report.update(auth="PASS",frame="PASS",scroll_frame="PASS")
                except BaseException as e:errors.append(repr(e))
                finally:done.set()
            t=threading.Thread(target=client,daemon=True);t.start()
            try:
                while not done.is_set() and time.monotonic()<service.expires:service.handle_request()
                t.join(timeout=2)
                if errors or not done.is_set():raise RuntimeError(str(errors) or "Service timeout")
                assert renderer.page and "BBC" in renderer.page.title()
                verify_sandbox(renderer,"public-bbc")
                scroll=renderer.page.evaluate("scrollY");assert scroll>100,scroll
                report.update(browser=renderer.browser.version,title=renderer.page.title(),scroll_y=scroll,network="none",sandbox_requested=True)
                pathlib.Path("/evidence/report.json").write_text(json.dumps(report,indent=2))
                print("PASS: authenticated sandboxed Chromium BBC through Unix-socket egress; actual scroll verified",flush=True)
            finally:
                renderer.close();relay.shutdown();relay_thread.join(timeout=3)
if __name__=="__main__":main()

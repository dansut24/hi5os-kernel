#!/usr/bin/env python3
"""Expiring renderer API over an owner-only Unix socket in the networkless worker.
Do not expose a TCP port. Use the independently authenticated ingress relay.
"""
import argparse,os,pathlib,socket,threading,time
from hi5_chromium_utm_service import Server,Renderer
from hi5_chromium_utm_egress import Relay
class UnixServer(Server):
    address_family=socket.AF_UNIX
    def __init__(self,path,token,renderer,ttl):
        # Reuse the exact qualified request handler, rate limiter and token checks.
        import collections,http.server,re
        from hi5_chromium_utm_service import Handler
        if not re.fullmatch(r"[0-9a-f]{32}",token) or not 1<=ttl<=1800:raise ValueError("Invalid token or lifetime")
        self.token="Bearer "+token;self.renderer=renderer;self.expires=time.monotonic()+ttl
        self.actions=collections.deque()
        http.server.HTTPServer.__init__(self,str(path),Handler);self.timeout=1
        os.chmod(path,0o600)
    def server_bind(self):
        import socketserver
        socketserver.TCPServer.server_bind(self)
        self.server_name="localhost";self.server_port=0
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--ttl",type=int,default=1800)
    a=p.parse_args()
    if os.geteuid()==0 or not 1<=a.ttl<=1800:raise SystemExit("Non-root worker and bounded TTL required")
    if len(pathlib.Path("/proc/net/route").read_text().strip().splitlines())!=1:raise SystemExit("Worker must have no IP routes")
    token=pathlib.Path("/session/token")
    if token.stat().st_mode&0o077:raise SystemExit("Token file must be owner-only")
    api=pathlib.Path("/session/api.sock")
    if api.exists():raise SystemExit("Refusing existing API socket")
    with Relay("/egress/proxy.sock") as relay:
        t=threading.Thread(target=relay.serve_forever,daemon=True);t.start()
        renderer=Renderer(proxy="http://127.0.0.1:18744")
        try:
            with UnixServer(api,token.read_text().strip(),renderer,a.ttl) as server:
                print("SESSION_READY",flush=True)
                while time.monotonic()<server.expires:server.handle_request()
        finally:
            renderer.close();relay.shutdown();t.join(timeout=3);api.unlink(missing_ok=True)
if __name__=="__main__":main()

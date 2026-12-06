#!/usr/bin/env python3
"""Bounded CONNECT-only Unix socket egress proxy. No TLS interception.
Never bind to TCP; run outside the network-less browser namespace.
"""
import argparse,ipaddress,os,pathlib,re,selectors,socket,socketserver,threading,time
from hi5_chromium_utm_service import permitted

def copy_stream(a,b,timeout=45,limit=48*1024*1024):
    total=0
    with selectors.DefaultSelector() as sel:
        sel.register(a,selectors.EVENT_READ,b);sel.register(b,selectors.EVENT_READ,a)
        while sel.get_map():
            events=sel.select(timeout)
            if not events:return
            for key,_ in events:
                src,dst=key.fileobj,key.data
                data=src.recv(65536)
                if not data:
                    sel.unregister(src)
                    try:dst.shutdown(socket.SHUT_WR)
                    except OSError:pass
                    continue
                total+=len(data)
                if total>limit:return
                dst.sendall(data)

class Bounded:
    daemon_threads=True
    block_on_close=False
    def process_request(self,request,address):
        if not self.slots.acquire(blocking=False):
            self.shutdown_request(request);return
        try:super().process_request(request,address)
        except BaseException:self.slots.release();raise
    def process_request_thread(self,request,address):
        try:super().process_request_thread(request,address)
        finally:self.slots.release()

class Proxy(Bounded,socketserver.ThreadingMixIn,socketserver.UnixStreamServer):
    def __init__(self,path,denied_ips=()):
        self.denied={ipaddress.ip_address(i) for i in denied_ips};self.slots=threading.BoundedSemaphore(24)
        super().__init__(path,Connect)
        os.chmod(path,0o600)

class Connect(socketserver.BaseRequestHandler):
    def handle(self):
        self.request.settimeout(10)
        try:
            head=b""
            while not head.endswith(b"\r\n\r\n"):
                if len(head)>=8192:return
                c=self.request.recv(1)
                if not c:return
                head+=c
            first=head.split(b"\r\n",1)[0].decode("ascii")
            m=re.fullmatch(r"CONNECT ([a-zA-Z0-9.-]{1,253}):443 HTTP/1\.[01]",first)
            if not m:raise ValueError("CONNECT required")
            host=m.group(1).lower()
            if not permitted("https://"+host+"/"):raise ValueError("Origin blocked")
            # Connect to the validated numeric IPv4, never re-resolve after validation.
            candidates=socket.getaddrinfo(host,443,socket.AF_INET,socket.SOCK_STREAM)
            ips=list(dict.fromkeys(a[4][0] for a in candidates))
            if not ips or any(not ipaddress.ip_address(ip).is_global or ipaddress.ip_address(ip) in self.server.denied for ip in ips):
                raise ValueError("Nonpublic address or explicitly denied host address")
            upstream=None
            for ip in ips:
                try:upstream=socket.create_connection((ip,443),timeout=6);break
                except OSError:continue
            if upstream is None:raise OSError("No approved upstream")
        except (ValueError,OSError,UnicodeError):
            try:self.request.sendall(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            except OSError:pass
            return
        with upstream:
            try:
                self.request.sendall(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                self.request.settimeout(45);upstream.settimeout(45)
                copy_stream(self.request,upstream)
            except OSError:pass

class Relay(Bounded,socketserver.ThreadingMixIn,socketserver.TCPServer):
    allow_reuse_address=True
    def __init__(self,path):
        self.path=path;self.slots=threading.BoundedSemaphore(24)
        super().__init__(("127.0.0.1",18744),RelayHandler)
class RelayHandler(socketserver.BaseRequestHandler):
    def handle(self):
        try:
            with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as remote:
                remote.settimeout(45);remote.connect(self.server.path);self.request.settimeout(45)
                copy_stream(self.request,remote)
        except OSError:pass

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("socket",type=pathlib.Path);p.add_argument("--deny-ip",action="append",default=[])
    a=p.parse_args()
    if a.socket.exists():raise SystemExit("Refusing existing Unix socket")
    if a.socket.parent.stat().st_mode&0o077:raise SystemExit("Socket directory must be owner-only")
    if os.geteuid()==0:raise SystemExit("Non-root proxy required")
    try:
        with Proxy(str(a.socket),a.deny_ip) as server:server.serve_forever()
    finally:a.socket.unlink(missing_ok=True)
if __name__=="__main__":main()

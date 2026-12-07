#!/usr/bin/env python3
"""Private bridge ingress for the fixed UTM endpoint. Caddy supplies verified HTTPS.
Requires an exact allowed gateway peer IP. No public bind; no raw socket forwarding.
"""
import argparse,collections,hmac,http.client,http.server,ipaddress,os,pathlib,re,socket,time
from hi5_chromium_utm_service import parse_action
class UnixConnection(http.client.HTTPConnection):
    def __init__(self,path):
        super().__init__("localhost",timeout=50);self.path=path
    def connect(self):
        self.sock=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);self.sock.settimeout(self.timeout);self.sock.connect(self.path)
class Ingress(http.server.HTTPServer):
    allow_reuse_address=True
    def __init__(self,host,port,peer,path,token,ttl):
        bind=ipaddress.ip_address(host);allowed=ipaddress.ip_address(peer)
        if bind.version!=4 or allowed.version!=4 or not bind.is_private or not allowed.is_private or bind.is_unspecified or allowed.is_unspecified:
            raise ValueError("Private explicit IPv4 addresses required")
        if not re.fullmatch(r"[0-9a-f]{32}",token) or not 1<=ttl<=1800:raise ValueError("Invalid token or lifetime")
        self.peer=str(allowed);self.path=str(path);self.token="Bearer "+token;self.expires=time.monotonic()+ttl
        self.actions=collections.deque()
        super().__init__((host,port),Handler);self.timeout=1
    def verify_request(self,request,address):
        return address[0]==self.peer
    def get_request(self):
        conn,addr=super().get_request();conn.settimeout(4);return conn,addr
class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version="HTTP/1.1"
    def log_message(self,*args):pass
    def reply(self,status,body=b"",mime="text/plain"):
        self.send_response(status);self.send_header("Content-Type",mime);self.send_header("Content-Length",str(len(body)))
        self.send_header("Cache-Control","no-store");self.send_header("X-Content-Type-Options","nosniff")
        self.send_header("Connection","close");self.end_headers()
        if body:self.wfile.write(body)
        self.close_connection=True
    def do_GET(self):self.reply(405)
    def do_POST(self):
        now=time.monotonic()
        if now>=self.server.expires:self.reply(410);return
        supplied=self.headers.get_all("Authorization",[])
        if len(supplied)!=1 or not hmac.compare_digest(supplied[0].encode(),self.server.token.encode()):self.reply(401);return
        if self.headers.get_all("Content-Length",[])!=["0"] or self.headers.get("Transfer-Encoding") is not None:self.reply(400);return
        if parse_action(self.path) is None:self.reply(404);return
        while self.server.actions and now-self.server.actions[0]>60:self.server.actions.popleft()
        if len(self.server.actions)>=120:self.reply(429);return
        self.server.actions.append(now)
        try:
            conn=UnixConnection(self.server.path)
            try:
                conn.request("POST",self.path,body=b"",headers={"Authorization":self.server.token,"Content-Length":"0","Connection":"close"})
                response=conn.getresponse();data=response.read(512*1024+1)
                if response.status!=200:
                    self.reply(response.status if response.status in (401,404,410,422,429,502) else 502);return
                if len(data)>512*1024 or not data.startswith(b"\x89PNG\r\n\x1a\n") or response.getheader("Content-Type")!="image/png":raise ValueError("Invalid frame")
            finally:conn.close()
        except (OSError,ValueError,http.client.HTTPException):self.reply(502);return
        self.reply(200,data,"image/png")
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--bind",required=True);p.add_argument("--peer",required=True);p.add_argument("--port",type=int,default=18743)
    p.add_argument("--session",type=pathlib.Path,required=True);p.add_argument("--ttl",type=int,default=1800)
    a=p.parse_args()
    if os.geteuid()==0 or a.session.stat().st_mode&0o077:raise SystemExit("Non-root process and owner-only session directory required")
    token=a.session/"token"
    if token.stat().st_mode&0o077:raise SystemExit("Token file must be owner-only")
    with Ingress(a.bind,a.port,a.peer,a.session/"api.sock",token.read_text().strip(),a.ttl) as server:
        print("PRIVATE_INGRESS_READY",flush=True)
        while time.monotonic()<server.expires:server.handle_request()
if __name__=="__main__":main()

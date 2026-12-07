#!/usr/bin/env python3
"""Host-side end-to-end ingress -> actual networkless Chromium session."""
import http.client,io,os,pathlib,secrets,sys
from PIL import Image,ImageChops
from hi5_chromium_utm_service import PREFIX
from hi5_chromium_utm_ingress import Ingress
import threading
def main():
    directory=pathlib.Path(sys.argv[1]);out=pathlib.Path(sys.argv[2]);token=(directory/"token").read_text().strip()
    with Ingress("127.0.0.1",0,"127.0.0.1",directory/"api.sock",token,120) as server:
        t=threading.Thread(target=server.serve_forever,daemon=True);t.start()
        def req(path,auth=token,method="POST",body=b""):
            c=http.client.HTTPConnection("127.0.0.1",server.server_port,timeout=55)
            try:
                h={"Content-Length":str(len(body))}
                if auth is not None:h["Authorization"]="Bearer "+auth
                c.request(method,PREFIX+path,body,headers=h);r=c.getresponse();return r.status,r.read()
            finally:c.close()
        try:
            assert req("site/news",None)[0]==401
            assert req("site/news","wrong")[0]==401
            assert req("site/news",method="GET")[0]==405
            assert req("site/news",body=b"x")[0]==400
            assert req("site/http://localhost")[0]==404
            print("PASS: private ingress rejects unauthenticated, unsupported and malformed requests",flush=True)
            code,b=req("site/news");assert code==200,code
            with Image.open(io.BytesIO(b)) as im:
                assert im.size==(480,320) and len(im.convert("RGB").getcolors(480*320))>100
                im.save(out/"ingress-bbc.png")
            code,b=req("v/scroll/down");assert code==200,code
            with Image.open(io.BytesIO(b)) as im:
                im.save(out/"ingress-bbc-scroll.png")
            with Image.open(out/"ingress-bbc.png") as a,Image.open(out/"ingress-bbc-scroll.png") as b:
                assert ImageChops.difference(a.convert("RGB"),b.convert("RGB")).getbbox()
            code,b=req("site/news/fit/960/420");assert code==200,code
            with Image.open(io.BytesIO(b)) as im:
                assert im.size==(960,420)
                im.save(out/"ingress-bbc-wide.png")
            code,b=req("v/resize/1024/600");assert code==200,code
            with Image.open(io.BytesIO(b)) as im:
                assert im.size==(1024,600)
                im.save(out/"ingress-bbc-resized.png")
            code,b=req("v/point/1023/767");assert code==422,code
            code,b=req("v/scroll/down");assert code==200,code
            with Image.open(io.BytesIO(b)) as im:assert im.size==(1024,600)
            print("PASS: real BBC layout at negotiated dimensions, resize without reload, bounds and scroll",flush=True)
            server.expires=0;assert req("site/news")[0]==410
            print("PASS: actual isolated worker via private ingress renders and scrolls, expired session refused",flush=True)
        finally:server.shutdown();t.join(timeout=3)
if __name__=="__main__":main()

#!/usr/bin/env python3
import http.client,threading,time,unittest
from hi5_chromium_utm_service import Server,parse_action,permitted,PREFIX
TOKEN="0123456789abcdef0123456789abcdef"
class Fake:
    def __init__(self):self.actions=[]
    def render(self,action):self.actions.append(action);return b"\x89PNG\r\n\x1a\nfixture"
class Contract(unittest.TestCase):
    def setUp(self):
        self.fake=Fake();self.server=Server(0,TOKEN,self.fake)
        self.thread=threading.Thread(target=self.server.serve_forever,daemon=True);self.thread.start()
    def tearDown(self):self.server.shutdown();self.server.server_close();self.thread.join(timeout=2)
    def request(self,path,token=TOKEN,method="POST",body=b""):
        c=http.client.HTTPConnection("127.0.0.1",self.server.server_port,timeout=3)
        h={"Content-Length":str(len(body))}
        if token is not None:h["Authorization"]="Bearer "+token
        c.request(method,path,body=body,headers=h);r=c.getresponse();status=r.status;r.read();c.close();return status
    def test_auth_and_methods(self):
        self.assertEqual(self.request(PREFIX+"site/bbc",None),401)
        self.assertEqual(self.request(PREFIX+"site/bbc","wrong"),401)
        self.assertEqual(self.request(PREFIX+"site/bbc",method="GET"),405)
        self.assertEqual(self.request(PREFIX+"site/bbc",body=b"x"),400)
        self.assertEqual(self.fake.actions,[])
        self.assertEqual(self.request(PREFIX+"site/bbc"),200)
        self.assertEqual(self.fake.actions,[("site","bbc")])
    def test_scope_and_bounds(self):
        for p in ("site/http://localhost","site/bbc?url=evil","v/click/480/0","v/key/0a","v/scroll/sideways"):
            self.assertEqual(self.request(PREFIX+p),404)
        self.assertEqual(self.request(PREFIX+"v/click/479/319"),200)
        self.assertEqual(self.request(PREFIX+"v/key/61"),200)
        self.assertEqual(self.request(PREFIX+"v/scroll/up"),200)
    def test_expiry(self):
        self.server.expires=time.monotonic()-1
        self.assertEqual(self.request(PREFIX+"site/news"),410)
        self.assertEqual(self.fake.actions,[])
    def test_rate(self):
        self.server.actions.extend([time.monotonic()]*120)
        self.assertEqual(self.request(PREFIX+"site/news"),429)
    def test_origin(self):
        self.assertTrue(permitted("https://www.bbc.com/news"))
        for u in ("http://www.bbc.com","https://www.bbc.com.evil.test","https://127.0.0.1","https://accounts.google.com","https://www.bbc.com:8443"):
            self.assertFalse(permitted(u))
if __name__=="__main__":unittest.main(verbosity=2)

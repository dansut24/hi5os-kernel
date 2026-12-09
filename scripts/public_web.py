#!/usr/bin/env python3
"""Optional direct BBC HTTPS diagnostic. No proxy, cookies, or credentials."""
import pathlib,tempfile,shutil,subprocess,time,socket,json,sys
from smoke import ROOT,firmware,validate
def main():
    images="--images" in sys.argv;google="--google" in sys.argv;name="google-images" if images else "google" if google else "bbc";address="images cats" if images else "https://www.google.com/" if google else "https://www.bbc.co.uk/"
    ram=4096
    if '--ram' in sys.argv:
        ram=int(sys.argv[sys.argv.index('--ram')+1]);assert ram in (512,1024,2048,4096)
    print(f'Public diagnostic: {ram} MiB RAM, one vCPU, software CPU translation')
    code,var=firmware()
    with tempfile.TemporaryDirectory(prefix="hi5-bbc-") as td:
        t=pathlib.Path(td);vars=t/"vars.fd";shutil.copyfile(var,vars);qmp=t/"qmp.sock";log=ROOT/"dist"/f"{name}-public.log";log.unlink(missing_ok=True)
        cmd=["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","max,+rdrand","-m",str(ram),"-smp","1","-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={vars}","-drive",f"if=none,id=os,format=raw,readonly=on,file={ROOT/'dist/hi5os-v0.3.4.img'}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1","-netdev","user,id=n0","-device","e1000,netdev=n0,mac=52:54:00:12:34:56","-vga","std","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"]
        p=subprocess.Popen(cmd)
        try:
            end=time.monotonic()+60
            while time.monotonic()<end:
                b=log.read_bytes() if log.exists() else b""
                if b"H5K: KERNEL_READY" in b:break
                if p.poll() is not None:raise RuntimeError("VM exited")
                time.sleep(.1)
            validate(b)
            with socket.socket(socket.AF_UNIX) as s:
                s.settimeout(5);s.connect(str(qmp));f=s.makefile("rwb");json.loads(f.readline())
                def call(name,args=None):
                    f.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());f.flush()
                    while True:
                        v=json.loads(f.readline())
                        if "error" in v:raise RuntimeError(v["error"])
                        if "return" in v:return v["return"]
                call("qmp_capabilities")
                def key(k):call("human-monitor-command",{"command-line":"sendkey "+k});time.sleep(.25)
                key("6");key("ctrl-l")
                for ch in address:key({":":"shift-semicolon","/":"slash",".":"dot"," ":"spc"}.get(ch,ch))
                key("ret")
                end=time.monotonic()+85
                while time.monotonic()<end:
                    b=log.read_bytes()
                    if b"BROWSER_PAGE_RENDERED" in b or b"HTTP_DOWNLOAD_FAILED" in b or p.poll() is not None:break
                    time.sleep(.2)
                call("screendump",{"filename":str(ROOT/"dist"/f"{name}-public.ppm")})
                assert b"TLS_VERIFIED" in b and b"HTTP_STATUS=0x00000000000000c8" in b and b"BROWSER_PAGE_RENDERED" in b,"Public BBC not yet qualified"
                if images:
                    assert b"BROWSER_GOOGLE_IMAGES_REQUEST" in b,"Image-search request not sent"
                    deadline=time.monotonic()+150
                    while time.monotonic()<deadline:
                        b=log.read_bytes()
                        if b"WEB_CORE_JS_FAILED" in b or p.poll() is not None:break
                        if b"BROWSER_IMAGES_LOADED=" in b and b"WEB_CORE_JS_REQUIRED" not in b and b.count(b"BROWSER_BUSY_BEGIN")<=b.count(b"BROWSER_BUSY_END"):break
                        time.sleep(.2)
                    call("screendump",{"filename":str(ROOT/"dist"/"google-images-final-public.ppm")})
                    assert b"WEB_CORE_JS_REQUIRED" not in b and b"WEB_CORE_JS_FAILED" not in b,"Google Images returned an interstitial or script failed"
                    import re
                    counts=[int(v,16) for v in re.findall(rb"BROWSER_IMAGES_LOADED=(0x[0-9a-f]+)",b)]
                    assert counts and max(counts)>=3,"No sufficient decoded image results; inspect public evidence"
                    print("Google Images decoded at least three resources; inspect screenshot to verify actual results, not merely logos")
                elif google:
                    assert b"WEB_CORE_FORM_READY" in b,"Public Google did not expose a supported GET search form"
                    print("PASS: Google HTTPS and GET search field recognised")
                    def idle():
                        deadline=time.monotonic()+85
                        while time.monotonic()<deadline:
                            tail=log.read_bytes()
                            if tail.count(b"BROWSER_BUSY_BEGIN")<=tail.count(b"BROWSER_BUSY_END"):return
                            time.sleep(.2)
                        raise AssertionError("Browser did not become idle")
                    idle()
                    b=log.read_bytes();phase=len(b);prior=b.count(b"BROWSER_PAGE_RENDERED")
                    key("ctrl-g")
                    focus_end=time.monotonic()+5
                    while time.monotonic()<focus_end:
                        current=log.read_bytes()[phase:]
                        if b"WEB_CORE_FORM_FOCUSED" in current or b"WEB_CORE_FORM_FOCUS_UNAVAILABLE" in current:break
                        time.sleep(.1)
                    assert b"WEB_CORE_FORM_FOCUSED" in log.read_bytes()[phase:],"Google current document did not accept search-field focus"
                    for ch in "bbc news":key("spc" if ch==" " else ch)
                    key("ret")
                    end=time.monotonic()+85
                    while time.monotonic()<end:
                        b=log.read_bytes()
                        if b.count(b"BROWSER_PAGE_RENDERED")>prior or b"HTTP_DOWNLOAD_FAILED" in b[phase:] or p.poll() is not None:break
                        time.sleep(.2)
                    call("screendump",{"filename":str(ROOT/"dist"/"google-search-public.ppm")})
                    assert b"WEB_CORE_FORM_SUBMITTED" in b[phase:],"Google search form submission was not observed"
                    tail=b[phase:].rsplit(b"WEB_CORE_FORM_SUBMITTED",1)[-1]
                    assert b.count(b"BROWSER_PAGE_RENDERED")>prior,"Google search response not processed"
                    if b"WEB_CORE_JS_REQUIRED" in tail:
                        # Exercise the genuine interstitial's script without declaring it a search result.
                        deadline=time.monotonic()+90
                        while time.monotonic()<deadline:
                            b=log.read_bytes()
                            tail=b.rsplit(b"WEB_CORE_FORM_SUBMITTED",1)[-1]
                            if b"WEB_CORE_JS_MODULE_ERRORS=" in tail or b"WEB_CORE_JS_FAILED" in tail or p.poll() is not None:break
                            time.sleep(.2)
                        call("screendump",{"filename":str(ROOT/"dist"/"google-search-script-public.ppm")})
                        # A successful standard navigation may render a new document after the JS pass.
                        nav_marker=b"H5K: WEB_CORE_JS_NAVIGATION\r\n"
                        nav_deadline=time.monotonic()+30
                        while time.monotonic()<nav_deadline:
                            b=log.read_bytes()
                            tail=b.rsplit(b"WEB_CORE_FORM_SUBMITTED",1)[-1]
                            if b"WEB_CORE_JS_FAILED" in tail or (nav_marker in tail and b"BROWSER_PAGE_RENDERED" in tail.rsplit(nav_marker,1)[-1]):break
                            time.sleep(.2)
                        if nav_marker not in tail:
                            raise AssertionError("Google returned a JavaScript interstitial, not qualified search results")
                        last=tail.rsplit(nav_marker,1)[-1]
                        assert b"BROWSER_PAGE_RENDERED" in last and b"WEB_CORE_JS_REQUIRED" not in last and b"WEB_CORE_EMPTY_DOCUMENT" not in last,"Google navigation did not yield a visible non-interstitial document"
                        tail=last
                        call("screendump",{"filename":str(ROOT/"dist"/"google-search-final-public.ppm")})
                    assert b"WEB_CORE_EMPTY_DOCUMENT" not in tail and b"WEB_CORE_JS_REQUIRED" not in tail and b"WEB_CORE_JS_FAILED" not in tail,"Google search response was empty, interstitial or script failed"
                    print("Google search document produced visible content; actual results require visual verification")
                else:
                    # Graphics are now automatic; avoid repeating the same resource requests.
                    deadline=time.monotonic()+180
                    while time.monotonic()<deadline:
                        b=log.read_bytes()
                        if b"BROWSER_IMAGES_LOADED=" in b or p.poll() is not None:break
                        time.sleep(.2)
                    assert b"BROWSER_IMAGES_LOADED=" in b,"BBC graphics pass did not complete"
                    call("screendump",{"filename":str(ROOT/"dist"/"bbc-graphics-public.ppm")})
                    deadline=time.monotonic()+180
                    while time.monotonic()<deadline:
                        b=log.read_bytes()
                        if b"WEB_CORE_JS_MODULE_ERRORS=" in b or b"WEB_CORE_JS_FAILED" in b or p.poll() is not None:break
                        time.sleep(.2)
                    call("screendump",{"filename":str(ROOT/"dist"/"bbc-script-public.ppm")})
                    assert b"WEB_CORE_JS_MODULE_ERRORS=" in b and b"WEB_CORE_JS_FAILED" not in b,"BBC script execution did not complete"
                    assert b"WEB_CORE_JS_MODULE_ERRORS=0x0000000000000000" in b,"BBC native module execution reported errors"
                    print("BBC HTML, graphics and module execution diagnostic completed; visual layout and interactions still require inspection")
                call("quit")
        finally:
            if p.poll() is None:p.terminate();p.wait(timeout=10)
            if log.exists():print(log.read_text(errors="replace"))
if __name__=="__main__":main()

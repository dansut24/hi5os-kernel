#!/usr/bin/env python3
"""Direct HTTPS download through Hi5Browser; no transfer media or host proxy."""
import contextlib,hashlib,json,os,pathlib,shutil,socket,struct,subprocess,sys,tempfile,time,zlib,zipfile
from PIL import Image
from smoke import ROOT,firmware,validate
URL="https://tinyurl.com/455jy6x2"
NAME=b"7z2606-x64.exe"
SHA="9b697f65ecc2d9b0152f5ee96d72dde522a7827690349d9307935dacf40f42ec"
SIZE=1659704
DIST=ROOT/"dist"
VISUAL=DIST/"visual-evidence"
def capture_frame(call,filename,stage):
    """Unmodified QEMU guest framebuffer, with lossless PNG and provenance."""
    ppm=DIST/filename
    ppm.unlink(missing_ok=True)
    call("screendump",{"filename":str(ppm)})
    VISUAL.mkdir(parents=True,exist_ok=True)
    png=VISUAL/(ppm.stem+".png")
    png.unlink(missing_ok=True)
    with Image.open(ppm) as raw:
        raw.load()
        assert raw.width>0 and raw.height>0,"Invalid guest framebuffer"
        width,height=raw.size
        raw.convert("RGB").save(png,format="PNG")
    with Image.open(png) as decoded:
        decoded.load()
        assert decoded.size==(width,height)
    entry={"file":png.name,"stage":stage,"source":"QEMU QMP screendump, whole guest framebuffer",
           "width":width,"height":height,"sha256":hashlib.sha256(png.read_bytes()).hexdigest(),
           "commit":os.environ.get("GITHUB_SHA","local"),"run":os.environ.get("GITHUB_RUN_ID","local")}
    with (VISUAL/"captures.jsonl").open("a",encoding="utf-8") as manifest:
        manifest.write(json.dumps(entry)+"\n")
    print("REAL_GUEST_FRAME_CAPTURED",png.name,width,height,stage,flush=True)
    return png
def verify_disk(data,archive_bytes,extracted=False):
    with data.open("rb") as file:
        def read(lba,n):
            file.seek(lba*512)
            return file.read(n)
        banks=[]
        for base in (32769,32769+257):
            h=read(base,512)
            if h[:8]!=b"H5FS0001" or zlib.crc32(h[:508])!=struct.unpack_from("<I",h,508)[0]:continue
            version,gen,_,count,crc=struct.unpack_from("<5I",h,8)
            raw=read(base+1,131072)
            if version==3 and count<=1024 and struct.unpack_from("<I",h,28)[0]==6466+514 and zlib.crc32(raw)==crc:banks.append((gen,raw,count))
        assert banks,"No valid expanded Hi5FS catalogue"
        _,raw,count=max(banks,key=lambda b:b[0])
        matches=[]
        for i in range(count):
            r=raw[i*128:(i+1)*128]
            if struct.unpack_from("<I",r,4)[0]==8 and r[8]==2 and r[40:40+r[10]]==NAME:matches.append(r)
        assert len(matches)==1,"Installer not uniquely present in Downloads"
        r=matches[0];size,start,crc=struct.unpack_from("<3I",r,12)
        assert size==SIZE and r[9]==1
        payload=read(32769+514+start,size)
        assert zlib.crc32(payload)==crc and hashlib.sha256(payload).hexdigest()==SHA
        print("EXE19_RAW_DISK_SHA256_OK",SHA,flush=True)
        entries={struct.unpack_from("<I",raw,i*128)[0]:raw[i*128:(i+1)*128] for i in range(count)}
        registry=[r for r in entries.values() if struct.unpack_from("<I",r,4)[0]==5 and r[8]==2 and r[40:40+r[10]]==b"hi5compat-registry.h5r"]
        assert len(registry)==1,"Persistent shared registry missing"
        size,start,crc=struct.unpack_from("<3I",registry[0],12)
        hive=read(32769+514+start,size)
        assert zlib.crc32(hive)==crc and hive[:8]==b"H5LIVE01"
        nk,nv=struct.unpack_from("<HH",hive,8);at=12;keys=set();values={}
        for _ in range(nk):
            n=hive[at];at+=1;keys.add(hive[at:at+n].decode("ascii"));at+=n
        for _ in range(nv):
            kn,nn,ty,n=struct.unpack_from("<BBIH",hive,at);at+=8
            k=hive[at:at+kn].decode("ascii");at+=kn
            name=hive[at:at+nn].decode("ascii");at+=nn
            values[k,name]=(ty,hive[at:at+n]);at+=n
        assert at==len(hive) and len(keys)==nk and len(values)==nv
        assert any("7-zip" in k and k.startswith(("hkcu/software/","hklm/software/")) for k in keys),keys
        assert any(k.startswith("hklm/software/classes/") for k in keys),keys
        assert any(ty in (1,2) and "c:\\7-zip" in v.decode("utf-16le").lower() for ty,v in values.values()),values.keys()
        print("EXE27_NATIVE_REGISTRY_VERIFIED",nk,"keys",nv,"values",flush=True)
        install=next((i for i,r in entries.items() if struct.unpack_from("<I",r,4)[0]==5 and r[40:40+r[10]].lower()==b"7-zip"),None)
        assert install is not None,"Actual installer did not create a native 7-Zip directory"
        fixture=[r for r in entries.values() if struct.unpack_from("<I",r,4)[0]==install and r[8]==2 and r[40:40+r[10]].lower()==b"00probe.zip"]
        assert len(fixture)==1,"Native imported ZIP fixture missing"
        length,start,crc=struct.unpack_from("<3I",fixture[0],12)
        content=read(32769+514+start,length)
        assert zlib.crc32(content)==crc and content==archive_bytes,"ZIP fixture altered or not actually persisted"
        print("EXE29V_RAW_ZIP_VERIFIED",hashlib.sha256(content).hexdigest(),flush=True)
        if extracted:
            # Read the persisted file directly from the native catalogue. No
            # extraction on the host or guest-side synthetic output qualifies.
            found=[]
            for i,r in entries.items():
                if struct.unpack_from("<I",r,4)[0]!=(8 if os.environ.get("HI5_EXE30_BROWSE")=="1" else install) or r[8]!=2 or r[40:40+r[10]].lower()!=b"probe-a.txt":continue
                length,start,crc=struct.unpack_from("<3I",r,12)
                body=read(32769+514+start,length)
                assert zlib.crc32(body)==crc
                if body==b"Hi5OS archive fixture alpha\n"*8:found.append(i)
            assert len(found)==1,"Genuine extraction must persist one exact file in the selected folder"
            assert struct.unpack_from("<I",entries[found[0]],104)[0]==0x01808000,"Archive POSIX mode not preserved"
            print("EXE30H_RAW_ARCHIVE_METADATA_VERIFIED",flush=True)
            print("EXE30_RAW_EXTRACTED_FILE_VERIFIED",found,flush=True)
            if os.environ.get("HI5_EXE30_BROWSE")=="1":
                dest=[r for r in entries.values() if struct.unpack_from("<I",r,4)[0]==8 and r[8]==2 and r[40:40+r[10]].lower()==b"probe-a.txt"]
                assert len(dest)==1,"No unique extracted file in native Downloads"
                length,start,crc=struct.unpack_from("<3I",dest[0],12)
                body=read(32769+514+start,length)
                assert zlib.crc32(body)==crc and body==b"Hi5OS archive fixture alpha\n"*8
                print("EXE30F_RAW_ALTERNATE_DESTINATION_VERIFIED",hashlib.sha256(body).hexdigest(),flush=True)
        def under(i):
            for _ in range(12):
                if i==install:return True
                if i not in entries:return False
                i=struct.unpack_from("<I",entries[i],4)[0]
            return False
        def relative(i):
            parts=[]
            for _ in range(12):
                if i==install:return "/".join(reversed(parts))
                r=entries[i];parts.append(r[40:40+r[10]].decode("ascii").lower())
                i=struct.unpack_from("<I",r,4)[0]
            raise AssertionError("Invalid installed path")
        actual={}
        verified=0
        for i,r in entries.items():
            if r[8]!=2 or not under(i):continue
            length,start,crc=struct.unpack_from("<3I",r,12)
            content=read(32769+514+start,length)
            assert zlib.crc32(content)==crc
            actual[relative(i)]=hashlib.sha256(content).hexdigest()
            if length:verified+=1
        assert verified>64, ("Installer must persist more than the former entire catalogue capacity",verified)
        # Host reference from the exact installer, not a source of guest files.
        with tempfile.TemporaryDirectory(prefix="hi5-payload-reference-") as td:
            root=pathlib.Path(td)
            # Locate the embedded 7z archive using both header CRCs and bounds.
            candidates=[]
            for m in __import__("re").finditer(b"\x37\x7a\xbc\xaf\x27\x1c",payload):
                off=m.start()
                if off+32>len(payload):continue
                startcrc,offset,size,crc=struct.unpack_from("<IQQI",payload,off+8)
                end=off+32+offset+size
                if end<=len(payload) and zlib.crc32(payload[off+12:off+32])==startcrc and zlib.crc32(payload[off+32+offset:end])==crc:
                    candidates.append(payload[off:end])
            assert len(candidates)==1,"Unique verified embedded archive not found"
            source=root/"original.7z";source.write_bytes(candidates[0]);out=root/"reference"
            subprocess.run(["7z","x","-y","-o"+str(out),str(source)],check=True,stdout=subprocess.DEVNULL)
            expected={x.relative_to(out).as_posix().lower():hashlib.sha256(x.read_bytes()).hexdigest() for x in out.rglob("*") if x.is_file()}
            assert "7zfm.exe" in expected and "7z.dll" in expected and len(expected)>64
            missing=sorted(k for k,v in expected.items() if actual.get(k)!=v)
            assert not missing,("Missing or mismatched original payload files",missing)
        print("EXE26_FULL_PAYLOAD_VERIFIED",len(expected),"catalogue entries",count,flush=True)
def main():
    code,var=firmware()
    log=DIST/"exe19-download.log";log.unlink(missing_ok=True)
    VISUAL.mkdir(parents=True,exist_ok=True)
    for previous in VISUAL.glob("*.png"):previous.unlink()
    (VISUAL/"captures.jsonl").unlink(missing_ok=True)
    with tempfile.TemporaryDirectory(prefix="hi5-exe19-") as td:
        t=pathlib.Path(td);data=t/"data.img";vars=t/"vars.fd";qmp=t/"qmp.sock"
        subprocess.run([sys.executable,str(ROOT/"scripts/data_image.py"),str(data),"--large","--catalogue-v3"],check=True)
        # Deterministic test input only, imported through the native Explorer.
        # Never populate the guest archive view or extract its contents on host.
        archive=t/"00probe.zip";transfer=t/"archive-transfer.img"
        with zipfile.ZipFile(archive,"w") as z:
            for name,body in [("probe-a.txt",b"Hi5OS archive fixture alpha\n"*8),("probe-b.txt",b"Hi5OS archive fixture beta\n"*5)]:
                entry=zipfile.ZipInfo(name,date_time=(2026,1,1,0,0,0))
                entry.compress_type=zipfile.ZIP_DEFLATED
                z.writestr(entry,body)
        archive_bytes=archive.read_bytes()
        with transfer.open("wb") as f:f.truncate(64*1024*1024)
        subprocess.run(["mkfs.fat","-F","32","-s","1","-n","HI5TRANSFER",str(transfer)],check=True)
        subprocess.run(["mcopy","-i",str(transfer),str(archive),"::00PROBE.ZIP"],check=True)
        # IDE hard disks require a writable block node. Use QEMU's
        # temporary snapshot overlay so the source transfer disk remains intact.
        transfer_sha=hashlib.sha256(transfer.read_bytes()).hexdigest()
        shutil.copyfile(var,vars)
        proc=subprocess.Popen(["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","max,+rdrand","-m","1024","-smp","1",
            "-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={vars}",
            "-drive",f"if=none,id=os,format=raw,readonly=on,file={DIST/'hi5os-v0.3.4.img'}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1",
            "-drive",f"if=none,id=data,format=raw,file={data}","-device","ide-hd,bus=ide.1,drive=data,bootindex=2",
            "-drive",f"if=none,id=transfer,format=raw,snapshot=on,file={transfer}","-device","ide-hd,bus=ide.2,drive=transfer",
            "-netdev","user,id=n0","-device","e1000,netdev=n0,mac=52:54:00:12:34:56","-vga","std","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"])
        def wait(marker,seconds=120,prior=0):
            deadline=time.monotonic()+seconds
            while time.monotonic()<deadline:
                b=log.read_bytes() if log.exists() else b""
                if marker in b[prior:]:return b[prior:]
                if proc.poll() is not None:raise RuntimeError(f"QEMU exited ({proc.returncode}) before {marker!r}: {b[-4000:]!r}")
                if any(x in b[prior:] for x in (b"H5K: PANIC",b"H5K: FAIL ",b"H5K: EXE19_DOWNLOAD_ERROR|",b"H5K: HTTP_DOWNLOAD_FAILED",b"H5K: COPIED_EXE_ERROR|",b"H5K: EXE14_INPUT_ERROR|",b"H5K: TRANSFER_ERROR|")):raise RuntimeError(b[-16000:].decode(errors="replace"))
                time.sleep(.15)
            raise RuntimeError(f"Missing {marker!r}: {b[-4000:]!r}")
        try:
            boot=wait(b"KERNEL_READY")
            validate(boot)
            assert b"EXE25_V3_CATALOGUE_FIXTURE_OK" in log.read_bytes()
            assert b"EXE30G_ATTRIBUTES_FIXTURE_OK" in log.read_bytes()
            assert b"EXE30H_ARCHIVE_ATTRIBUTES_FIXTURE_OK" in log.read_bytes()
            assert b"EXE27_HKCR_FIXTURE_OK" in log.read_bytes()
            with contextlib.ExitStack() as connections:
                sock=connections.enter_context(socket.socket(socket.AF_UNIX))
                sock.settimeout(20);sock.connect(str(qmp))
                stream=connections.enter_context(sock.makefile("rwb"));json.loads(stream.readline())
                def call(name,args=None):
                    stream.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());stream.flush()
                    while True:
                        r=json.loads(stream.readline())
                        if "error" in r:raise RuntimeError(r["error"])
                        if "return" in r:return r["return"]
                def key(k):
                    call("human-monitor-command",{"command-line":"sendkey "+k});time.sleep(.25)
                def type_text(s):
                    for ch in s:key({":":"shift-semicolon","/":"slash",".":"dot","-":"minus"," ":"spc",";":"semicolon"}.get(ch,ch))
                call("qmp_capabilities")
                key("f2");wait(b"GUI_FILES_OPEN");key("ctrl-h");wait(b"HI5FS_EXPLORER")
                type_text("init");key("ret");wait(b"HI5FS_VOLUME_VERSION=0x0000000000000003")
                # Explorer consumes numeric desktop shortcuts when its
                # Hi5FS command field is active. F8 is the global browser key.
                off=log.stat().st_size
                key("f8");wait(b"GUI_BROWSER_OPEN",30,off)
                key("ctrl-l");type_text(URL)
                capture_frame(call,"exe19-address.ppm","browser-address")
                off=log.stat().st_size;key("ret")
                wait(b"BROWSER_BUSY_BEGIN",30,off)
                b=wait(b"EXE19_DOWNLOAD_PERSISTED",450,off)
                assert b.count(b"TLS_VERIFIED")>=3 and b.count(b"HTTP_REDIRECT_FOLLOWED")>=2
                assert b"EXE19_DOWNLOAD_NAME|"+NAME in b and b"EXE19_DOWNLOAD_SHA256="+SHA.encode() in b
                assert b"HTTP_DOWNLOAD_BYTES=0x%016x"%SIZE in b
                wait(b"BROWSER_BUSY_END",30,off)
                capture_frame(call,"exe19-browser.ppm","download-completed")
                off=log.stat().st_size;key("ctrl-d");wait(b"EXE19_DOWNLOADS_OPEN",30,off)
                capture_frame(call,"exe19-downloads.ppm","downloaded-file")
                assert b"COPIED_EXE_GENUINE_ENTRY_BEGIN" not in log.read_bytes()
                def exe20_metric(name):
                    import re
                    found=re.findall(rb"H5K: "+name+rb"=0x([0-9a-fA-F]+)",log.read_bytes())
                    assert found,name
                    return int(found[-1],16)
                def exe20_double_click(marker=b"EXE20_FILE_POINT"):
                    target=exe20_metric(marker);x,y=target>>32,target&0xffffffff
                    for _ in range(60):
                        p=exe20_metric(b"EXE20_POINTER");px,py=p>>32,p&0xffffffff
                        if abs(px-x)<=2 and abs(py-y)<=2:break
                        call("human-monitor-command",{"command-line":f"mouse_move {max(-80,min(80,x-px))} {max(-80,min(80,y-py))}"});time.sleep(.18)
                    else:raise RuntimeError("EXE20 pointer failed to reach file")
                    off=log.stat().st_size
                    call("human-monitor-command",{"command-line":"mouse_button 1"});time.sleep(.08)
                    call("human-monitor-command",{"command-line":"mouse_button 0"});time.sleep(.08)
                    call("human-monitor-command",{"command-line":"mouse_button 1"});time.sleep(.08)
                    call("human-monitor-command",{"command-line":"mouse_button 0"})
                    return off
                # Real double-click, then cancel. Nothing may start before approval.
                off=exe20_double_click()
                b=wait(b"EXE20_APPROVAL_OPEN",30,off)
                assert b"EXE20_SINGLE_CLICK" in b and b"EXE20_DOUBLE_CLICK" in b
                assert b"EXE20_PE64_VALIDATED" in b and b"EXE20_APPROVAL_SHA256="+SHA.encode() in b
                capture_frame(call,"exe20-approval.ppm","installer-approval")
                key("esc");wait(b"EXE20_APPROVAL_CANCELLED",30,off)
                assert b"COPIED_EXE_GENUINE_ENTRY_BEGIN" not in log.read_bytes()
                off=exe20_double_click();wait(b"EXE20_APPROVAL_OPEN",30,off)
                key("ret");b=wait(b"COPIED_EXE_EXPLORER_RETURN",180,off)
                assert b"EXE20_APPROVED_SHA256="+SHA.encode() in b
                assert b"EXE22_SOURCE_READONLY_OK" in b and b"EXE22_INSTALLER_ENTRY_BEGIN" in b
                assert b"EXE22_FIXED_IMAGE_MAPPED" in b
                assert b"EXE22_LOW_WINDOW_RESERVED" in log.read_bytes()
                assert b"EXE22_LOW_PTES_VERIFIED" in b and b"EXE22_LOW_SHADOW_READY" in b
                assert exe20_metric(b"COPIED_EXE_PREFERRED_BASE")==exe20_metric(b"COPIED_EXE_LOAD_BASE")==0x400000
                assert b"COPIED_EXE_CONTAINED" in b
                assert b"EXE22_INSTALLER_WINDOW_CAPTURED" in b or b"EXE22_INSTALLER_STARTUP_STOP" in b
                status=exe20_metric(b"COPIED_EXE_STATUS")
                calls=exe20_metric(b"COPIED_EXE_COMPLETED_APIS")
                # Emit the full guest tail BEFORE any assertion or QMP failure.
                # A failed runtime must not hide its last API / class name.
                print(b[-24000:].decode(errors="replace"),flush=True)
                window=b"EXE22_INSTALLER_WINDOW_CAPTURED" in b
                screenshot="exe22-installer-window.ppm" if window else "exe22-installer-startup-stop.ppm"
                capture_frame(call,screenshot,"installer-window" if window else "installer-startup-stop")
                assert b"EXE23_PROGRESS_FIXTURE_OK" in b
                assert calls>24, ("Installer must advance beyond EXE23A",calls)
                assert b"EXE22_CRT_DATA_READY" in b and b"EXE22_CRT_APP_TYPE=" in b
                assert b"EXE07_DIALOG_TITLE|Install 7-Zip" in b
                assert status==5 and window, ("Genuine installer window not reached",status,calls)
                assert b"EXE12_NATIVE_WINDOW_W=" in b and b"COPIED_EXE_PREVIEW_TITLE|Install 7-Zip" in b
                print("EXE23_INSTALLER_WINDOW_QUALIFIED", "status",status,"calls",calls,flush=True)
                assert b"EXE24_SHARED_HI5FS_ATTACHED" in b
                assert b"EXE24_NATIVE_CATALOGUE_REFRESHED" in b
                target=exe20_metric(b"EXE24_INSTALL_POINT");x,y=target>>32,target&0xffffffff
                for _ in range(60):
                    p=exe20_metric(b"EXE14_POINTER");px,py=p>>32,p&0xffffffff
                    if abs(px-x)<=2 and abs(py-y)<=2:break
                    call("human-monitor-command",{"command-line":f"mouse_move {max(-80,min(80,x-px))} {max(-80,min(80,y-py))}"});time.sleep(.18)
                else:raise RuntimeError("EXE24 pointer failed to reach Install")
                off=log.stat().st_size
                call("human-monitor-command",{"command-line":"mouse_button 1"});time.sleep(.08)
                call("human-monitor-command",{"command-line":"mouse_button 0"})
                import re
                deadline=time.monotonic()+180
                while time.monotonic()<deadline:
                    b=log.read_bytes()[off:]
                    written=set(re.findall(rb"EXE24_SHARED_WRITE_ID=0x([0-9a-fA-F]+)",b))
                    if b"EXE26_MODAL_SUSPENDED" in b:
                        capture_frame(call,"exe26-modal.ppm","installer-modal")
                        raise RuntimeError("Installer presented a genuine modal; no automatic Ignore: "+b[-12000:].decode(errors="replace"))
                    last_write=b.rfind(b"EXE24_SHARED_WRITE_BYTES=")
                    if b"EXE26_INSTALLER_EXIT=" in b or b"EXE14_INPUT_ERROR|" in b or (last_write>=0 and b.rfind(b"EXE14_RESUMED_API_CALLS=")>last_write):break
                    if proc.poll() is not None or any(m in b for m in (b"H5K: PANIC",b"PERSISTFS_ERROR|")):
                        raise RuntimeError(b[-24000:].decode(errors="replace"))
                    time.sleep(.2)
                else:raise RuntimeError(f"Only {len(written)} distinct output IDs: {b[-12000:]!r}")
                assert b"EXE26B_INSTALLER_INPUT_BUDGET=0x0000000000001770" in b
                assert b"EXE26B_INPUT_STOP=0x0000000000000003" not in b,"Installer watchdog expired"
                assert b"EXE14_INPUT_ERROR|" not in b,b[-12000:].decode(errors="replace")
                assert b"EXE27_REGISTRY_COMMITTED" in b
                assert b"EXE27_REG_RESULT=0x0000000000000006" not in b,"Invalid registry handle"
                assert len(written)>64, ("Installer stopped before payload",len(written))
                # Record the actual guest stop, then independently verify all payload bytes.
                print(b[-24000:].decode(errors="replace"),flush=True)
                capture_frame(call,"exe26-install-progress.ppm","installation-progress")
                # Close the bounded installer preview (not a claim of vendor
                # process exit), then open the exact file from its native folder.
                off=log.stat().st_size
                key("f12");wait(b"EXE13_GUEST_RELEASED",30,off)
                wait(b"EXE15C_EXPLORER_RESTORED",30,off)
                # cd clears the old report; Escape can toggle native view off.
                off=log.stat().st_size
                type_text("cd /users/local/7-zip");key("ret")
                wait(b"HI5FS_DIRECTORY_OPEN",30,off)
                # Place a small test ZIP alongside the installed application in
                # this disposable CI volume; it is not part of the vendor payload.
                off=log.stat().st_size
                type_text("getmedia 00probe.zip; 00probe.zip");key("ret")
                imported=wait(b"TRANSFER_IMPORTED",60,off)
                assert b"HW8_TRANSFER_BYTES=0x%016x"%len(archive_bytes) in imported
                print("EXE29V_NATIVE_ZIP_IMPORTED",hashlib.sha256(archive_bytes).hexdigest(),flush=True)
                off=log.stat().st_size
                # Use actual extended Page Down keys, not a typed command.
                # Each page publishes fresh visible row coordinates and scroll.
                page_off=off
                previous=0
                for _ in range(64):
                    if b"EXE28_FM_POINT=" in log.read_bytes()[page_off:]:break
                    page_off=log.stat().st_size
                    key("pgdn");wait(b"EXE28_FM_PAGE=",30,page_off)
                    current=exe20_metric(b"EXE28_FM_PAGE")
                    if b"EXE28_FM_POINT=" in log.read_bytes()[page_off:]:break
                    if current<=previous:break
                    previous=current
                if b"EXE28_FM_POINT=" not in log.read_bytes()[page_off:]:
                    capture_frame(call,"exe19-failure.ppm","file-manager-row-not-visible")
                    print(log.read_bytes()[off:][-16000:].decode(errors="replace"),flush=True)
                    raise RuntimeError("Installed FM row not visible after native paging")
                off=exe20_double_click(b"EXE28_FM_POINT")
                b=wait(b"EXE20_APPROVAL_OPEN",30,off)
                assert b"EXE20_APPROVAL_SHA256=a12710799d5cb9b3076b86dd0f92d4a503b7062bc3efac62b7f4cb8a74e05931" in b
                capture_frame(call,"exe28-installed-approval.ppm","file-manager-approval")
                key("ret");b=wait(b"COPIED_EXE_EXPLORER_RETURN",180,off)
                print(b[-32000:].decode(errors="replace"),flush=True)
                # Capture before any qualification assertion can fail. The
                # native-window marker precedes Explorer return; no synthetic
                # picture or host application is used.
                installed_preview=b.rsplit(b"EXE28_INSTALLED_ENTRY_BEGIN",1)[-1]
                live=b"EXE12_NATIVE_WINDOW_PRESENTED" in installed_preview and b"EXE13_SESSION_RETAINED" in installed_preview
                capture_frame(call,"exe28-installed-attempt.ppm","file-manager-launch-attempt")
                if live:
                    time.sleep(.5)
                    capture_frame(call,"7zip-file-manager-live.ppm","genuine-retained-native-file-manager")
                for marker in (b"EXE28_INSTALLED_PAIR_VERIFIED",b"EXE28_INSTALLED_SHARED_READY",b"EXE27_REGISTRY_LOADED",b"EXE28_INSTALLED_ENTRY_BEGIN",b"COPIED_EXE_CONTAINED"):
                    assert marker in b,marker
                assert b"EXE29A_CRT_ONEXIT_REGISTERED=" in b,"Genuine FM must register its CRT exit callback"
                assert b"CHROME64_API_COMPLETED|msvcrt.dll|_onexit" in b
                assert b"CHROME64_API_COMPLETED|KERNEL32.dll|GlobalMemoryStatusEx" in b
                assert 0<exe20_metric(b"EXE29B_MEMORY_AVAILABLE")<=exe20_metric(b"EXE29B_MEMORY_TOTAL")<=1024*1024*1024
                assert 0<exe20_metric(b"EXE29B_COMMIT_AVAILABLE")<=48*1024*1024
                assert b"CHROME64_API_COMPLETED|USER32.dll|GetDialogBaseUnits" in b
                assert exe20_metric(b"EXE29C_DIALOG_BASE_UNITS")==0x000c0006,"Dialog units must match template layout"
                assert b"EXE29D_RESTRICTED_LSA_FIXTURE_OK" in b
                assert b"CHROME64_API_COMPLETED|ADVAPI32.dll|LsaOpenPolicy" in b
                assert exe20_metric(b"EXE29D_LSA_OPEN_STATUS")==0xc0000022,"Policy access must be denied"
                assert b"EXE29E_SHARED_BATCH_FIXTURE_OK" in b
                assert b"CHROME64_API_COMPLETED|ADVAPI32.dll|LookupPrivilegeValueW" in b
                assert exe20_metric(b"EXE29E_PRIVILEGE_LOOKUP_RESULT")==1
                assert b"EXE29F_SHELL_INFO_FIXTURE_OK" in b
                assert b"CHROME64_API_COMPLETED|SHELL32.dll|SHGetFileInfoW" in b
                assert b"EXE29G_VARIANT_FIXTURE_OK" in b
                assert b"CHROME64_API_COMPLETED|USER32.dll|GetClassInfoW" in b
                assert b"EXE29J_BULK_FIXTURE_OK" in b and b"EXE29J_COMBOEX_FIXTURE_OK" in b
                installed=b.rsplit(b"EXE28_INSTALLED_ENTRY_BEGIN",1)[-1]
                assert b"EXE29J_COMBOEX_IMAGE_SET" in installed,"Genuine FM address-bar image association"
                assert b"EXE29L_COMBO_CHILD_FIXTURE_OK" in b
                assert b"EXE29P_COMBOEX_GEOMETRY_FIXTURE_OK" in b,"Closed ComboBoxEx client/window geometry"
                assert b"EXE29L_EDIT_HWND" in installed,"Genuine FM must retrieve the real Edit child"
                assert b"EXE29M_LISTVIEW_PAINT_FIXTURE_OK" in b,"List-view paint pixels and region regression"
                assert b"EXE29M_LISTVIEW_PAINTED=" in installed,"Genuine FM list-view must render"
                assert b"EXE29S_LIST_CALLBACK_FIXTURE_OK" in b
                assert b"EXE29U1_COLUMN_FIXTURE_OK" in b
                assert b"EXE29V2_WAIT_ANY_FIXTURE_OK" in b
                assert b"EXE29V3_INSTALLED_CODEC_MAPPED" in b
                assert b"EXE29V4_DLLONEXIT_FIXTURE_OK" in b
                assert b"EXE29V5_CODEC_HELPERS_FIXTURE_OK" in b
                assert b"EXE30_SEMAPHORE_FIXTURE_OK" in b
                assert b"EXE30_COLUMN_AUTOSIZE_FIXTURE_OK" in b
                assert b"EXE30E_SETITEM_FIXTURE_OK" in b
                # Desktop::self_test now explicitly checks show/style coherence
                # across disable/enable. The editor-only modal fixture is not
                # invoked by copied EXEs. Actual modal return and the new
                # archive listing are still required below.
                assert b"WINDOW_OBJECT_TEST_OK" in boot
                assert b"EXE30_ADDRESS_EDIT_RENDER_SCALE=0x0000000000000002" in installed,"Native ComboBoxEx Edit must render at 2x"
                # Publish the actual installed DLL inventory even if its
                # subsequent initialization or archive operation stops.
                for line in b.splitlines():
                    if any(tag in line for tag in (b"EXE29V3_CODEC_IMPORT_OUTSTANDING|",b"EXE29V3_CODEC_BOUND_IMPORTS=",b"EXE29V3_CODEC_OUTSTANDING_IMPORTS=",b"EXE29V3_CODEC_MAPPED_PAGES=")):
                        print(line.decode(errors="replace"),flush=True)
                for marker in (b"EXE29S_CALLBACK_ITEM_INSERTED=",b"EXE29S_DISPINFO_REQUEST_ROW=",b"EXE29S_DISPINFO_RETURNED",b"EXE29S_GUEST_CELL_TEXT_LENGTH=",b"EXE29S_REAL_LIST_ROWS_PAINTED="):
                    assert marker in installed,("Genuine vendor-provided list content",marker)
                assert exe20_metric(b"EXE29S_REAL_LIST_ROWS_PAINTED")>0
                assert exe20_metric(b"EXE29T_LIST_RENDER_SCALE")==2,"Genuine list view must use high-resolution rasterisation"
                assert exe20_metric(b"EXE28_INSTALLED_APIS")>405,"Genuine FM must advance past EXE29K"
                assert exe20_metric(b"COPIED_EXE_BOUND_IMPORTS")>=278,"Bulk import coverage regressed"
                assert exe20_metric(b"EXE28_INSTALLED_STOP") in (1,2,5),"FM fault must be contained; no timeout or kernel fault"
                assert b"EXE29N_REBAR_HEIGHT_FIXTURE_OK" in b,"Fixed/variable rebar height fixture"
                assert exe20_metric(b"EXE28_INSTALLED_STOP")==5,"Genuine FM must yield a live session"
                for marker in (b"EXE07_PREVIEW_CLASS|7-Zip::FM",b"COPIED_EXE_WINDOW_PREVIEW_READY",b"EXE13_GUEST_SUSPENDED",b"EXE13_SESSION_RETAINED",b"EXE12_OFFSCREEN_CLIENT_READY",b"EXE12_NATIVE_WINDOW_PRESENTED",b"EXE12_EXPLORER_RETAINED"):
                    assert marker in installed,marker
                assert exe20_metric(b"EXE29N_PRESENTATION_SCALE") in (1,2)
                assert exe20_metric(b"DIRECT_EDITOR_COMPOSED_PIXELS")>0
                # Qualify the actual final guest geometry, not a painted mock.
                preview=installed.rsplit(b"EXE07_PREVIEW_CLASS|7-Zip::FM",1)[-1]
                def heights(cls):
                    found=[]
                    for block in preview.split(b"DIRECT_EDITOR_WINDOW_CLASS|")[1:]:
                        if block.splitlines()[0].strip()==cls and b"DIRECT_EDITOR_WINDOW_HEIGHT=" in block:
                            found.append(int(block.split(b"DIRECT_EDITOR_WINDOW_HEIGHT=",1)[1].splitlines()[0].strip(),16))
                    return found
                root=heights(b"7-Zip::FM"); rebar=heights(b"ReBarWindow32"); listing=heights(b"SysListView32")
                print("EXE29P_FM_LAYOUT",root,rebar,listing,flush=True)
                assert root and rebar and listing and 0<rebar[0]<=80 and listing[0]>=root[0]//2,"FM address bar still crowds file list"
                assert (VISUAL/"7zip-file-manager-live.png").is_file(),"Qualified live File Manager must have a real framebuffer screenshot"
                print("EXE29N_GENUINE_FM_LIVE_WINDOW_QUALIFIED",flush=True)
                print("EXE28_INSTALLED_ENTRY_QUALIFIED",exe20_metric(b"EXE28_INSTALLED_APIS"),"stop",exe20_metric(b"EXE28_INSTALLED_STOP"),flush=True)
                def select_report_row():
                    kind=exe20_metric(b"EXE29U_TARGET_KIND")
                    row=exe20_metric(b"EXE29U_TARGET_ROW")
                    target=exe20_metric(b"EXE29T_REPORT_POINT");x,y=target>>32,target&0xffffffff
                    for _ in range(60):
                        pointer=exe20_metric(b"EXE14_POINTER");px,py=pointer>>32,pointer&0xffffffff
                        if abs(px-x)<=2 and abs(py-y)<=2:break
                        call("human-monitor-command",{"command-line":f"mouse_move {max(-80,min(80,x-px))} {max(-80,min(80,y-py))}"});time.sleep(.18)
                    else:raise RuntimeError("FM row pointer did not reach target")
                    click_off=log.stat().st_size
                    call("human-monitor-command",{"command-line":"mouse_button 1"})
                    wait(b"EXE14_NATIVE_REPAINT",30,click_off)
                    release_off=log.stat().st_size
                    call("human-monitor-command",{"command-line":"mouse_button 0"})
                    selected=wait(b"EXE14_NATIVE_REPAINT",60,release_off)
                    assert b"EXE14_POINTER_RELEASED" in selected and b"EXE29T_LIST_NOTICE_RETURNED" in selected
                    assert b"EXE29T_SELECTED_ROW=0x%016x"%row in selected
                    assert b"EXE14_INPUT_ERROR|" not in selected
                    return kind,row
                kind,row=select_report_row()
                capture_frame(call,"7zip-file-manager-selected.ppm","genuine-file-manager-row-selection")
                print("EXE29T_GENUINE_ROW_SELECTION_QUALIFIED",flush=True)
                # Real keyboard activation must produce a fresh guest listing
                # containing known files from the shared persistent filesystem.
                for attempt in range(3):
                    before=exe20_metric(b"EXE29U_LIST_FIXTURE_MASK")
                    assert 1<=kind<=5,("No known directory target in genuine list",kind,before)
                    off=log.stat().st_size
                    key("ret")
                    activated=wait(b"EXE14_NATIVE_REPAINT",60,off)
                    assert b"EXE29T_ACTIVATE_ROW=0x%016x"%row in activated
                    assert b"EXE29T_LIST_NOTICE_RETURNED" in activated
                    assert b"EXE29U1_COLUMN_QUERY_OK=" in activated,"Genuine column metadata query not reached"
                    assert b"EXE14_INPUT_ERROR|" not in activated
                    assert b"EXE29S_DISPINFO_RETURNED" in activated,"Expected newly requested guest file data"
                    after=exe20_metric(b"EXE29U_LIST_FIXTURE_MASK")
                    assert after!=before,("Directory listing did not change",kind,before,after)
                    capture_frame(call,f"7zip-file-manager-navigation-{attempt+1}.ppm","genuine-directory-navigation")
                    print("EXE29U_NAVIGATION_STEP",kind,before,after,flush=True)
                    # Known installed files or the exact downloaded installer.
                    if kind==1 and after&0xc0==0xc0 or kind==2 and after&0x100:
                        print("EXE29U_HI5FS_DIRECTORY_QUALIFIED",kind,flush=True)
                        break
                    # A drive, virtual Computer or parent listing is an
                    # intermediate step, not sufficient to qualify Hi5FS.
                    kind,row=select_report_row()
                else:raise AssertionError("Did not reach a known Hi5FS file directory")
                assert exe20_metric(b"EXE29U_LIST_FIXTURE_MASK")&0x200,"Imported ZIP not displayed by genuine 7-Zip"
                kind,row=select_report_row()
                assert kind==9,("ZIP row not visible",kind,row)
                off=log.stat().st_size
                key("ret")
                opened=wait(b"EXE14_NATIVE_REPAINT",90,off)
                print(opened[-18000:].decode(errors="replace"),flush=True)
                assert b"EXE29T_ACTIVATE_ROW=0x%016x"%row in opened
                assert b"EXE29V2_CRT_THREAD_HANDLE=" in opened and b"DIRECT_THREAD_GUEST_EXECUTED" in opened
                assert b"EXE29V2_WORKER_EXIT=" in opened
                assert b"COPIED_EXE_MESSAGE_PENDING" not in opened,"Genuine 7-Zip displayed an error/progress modal; inspect evidence"
                assert b"EXE29V4_DLLONEXIT_REGISTERED" in opened,"Real DLL callback registration not reached"
                assert b"EXE29V5_BINARY_BSTR_ALLOCATED" in opened,"Real binary automation string allocation not reached"
                assert b"EXE29V3_CODEC_DLLMAIN_OK" in opened,"Genuine installed codec initialization not reached"
                assert b"EXE29V3_CODEC_EXPORT|" in opened,"No genuine installed DLL export resolved"
                assert b"EXE29T_LIST_NOTICE_RETURNED" in opened and b"EXE29S_DISPINFO_RETURNED" in opened
                assert b"EXE14_INPUT_ERROR|" not in opened
                mask=exe20_metric(b"EXE29U_LIST_FIXTURE_MASK")
                assert mask==0xc20 or mask==0xc00,("Archive must display both known internal files, not its containing directory",mask)
                assert exe20_metric(b"EXE29U_LIST_COUNT") in (2,3)
                capture_frame(call,"7zip-archive-open.ppm","genuine-zip-archive-contents")
                print("EXE29V_GENUINE_ZIP_OPEN_QUALIFIED",flush=True)
                if os.environ.get("HI5_EXE30_EXTRACT")=="1":
                    kind,row=select_report_row()
                    assert kind==10,("Expected actual archive member",kind,row)
                    off=log.stat().st_size
                    key("f5")
                    copied=wait(b"EXE14_NATIVE_REPAINT",90,off)
                    print(copied[-18000:].decode(errors="replace"),flush=True)
                    assert b"EXE30_GUEST_FUNCTION_KEY=0x0000000000000074" in copied
                    assert (b"EXE30D_LIST_KEYDOWN_VK=0x0000000000000074" in copied or b"EXE30D_ACCEL_MATCH_COMMAND=" in copied),"F5 must reach the genuine guest command path"
                    assert b"EXE16B_MODAL_SUSPENDED=" in copied,"Genuine Copy dialog did not open"
                    assert b"COPIED_EXE_MESSAGE_PENDING" not in copied
                    capture_frame(call,"7zip-extract-dialog.ppm","genuine-extract-dialog")
                    if os.environ.get("HI5_EXE30_BROWSE")=="1":
                        def click_marker(marker):
                            target=exe20_metric(marker);x,y=target>>32,target&0xffffffff
                            for _ in range(60):
                                pointer=exe20_metric(b"EXE14_POINTER");px,py=pointer>>32,pointer&0xffffffff
                                if abs(px-x)<=2 and abs(py-y)<=2:break
                                call("human-monitor-command",{"command-line":f"mouse_move {max(-80,min(80,x-px))} {max(-80,min(80,y-py))}"});time.sleep(.18)
                            else:raise RuntimeError("Folder picker pointer did not reach target")
                            prior=log.stat().st_size
                            call("human-monitor-command",{"command-line":"mouse_button 1"});time.sleep(.35)
                            call("human-monitor-command",{"command-line":"mouse_button 0"});time.sleep(.35)
                            return prior
                        off=click_marker(b"EXE16E_BROWSE_POINT")
                        wait(b"EXE30F_FOLDER_REQUEST",60,off)
                        wait(b"EXE16E_HI5FS_PICKER_OPEN",60,off)
                        wait(b"EXE30F_PICKER_DOWNLOADS_POINT=",60,off)
                        capture_frame(call,"7zip-hi5fs-folder-picker.ppm","native-folder-picker")
                        off=click_marker(b"EXE30F_PICKER_DOWNLOADS_POINT")
                        wait(b"EXE30F_PICKER_FOLDER=0x0000000000000008",30,off)
                        capture_frame(call,"7zip-hi5fs-downloads-selected.ppm","native-downloads-folder")
                        off=click_marker(b"EXE30F_PICKER_SELECT_POINT")
                        selected=wait(b"EXE14_NATIVE_REPAINT",60,off)
                        assert b"exe30f_folder_selected|c:\\downloads" in selected.lower(),selected[-5000:]
                        assert b"EXE30F_FOLDER_PIDL_PATH_OK" in selected
                        capture_frame(call,"7zip-copy-alternate-destination.ppm","genuine-updated-copy-destination")
                    if os.environ.get("HI5_EXE30_BROWSE")=="1":
                        # Browse retains keyboard focus. Click the actual IDOK
                        # button on the updated guest dialog, not Enter.
                        off=click_marker(b"EXE16B_TEST_CLOSE_POINT")
                    else:
                        off=log.stat().st_size;key("ret")
                    dismissed=wait(b"EXE16B_MODAL_ENDED=",120,off)
                    ended_at=off+dismissed.index(b"EXE16B_MODAL_ENDED=")
                    wait(b"EXE14_NATIVE_REPAINT",120,ended_at)
                    extracted=log.read_bytes()[off:]
                    print(extracted[-18000:].decode(errors="replace"),flush=True)
                    assert b"EXE16B_MODAL_ENDED=" in extracted,"Genuine Copy dialog not completed"
                    assert b"EXE29V2_WORKER_EXIT=0x0000000000000000" in extracted,"Genuine extraction worker did not complete"
                    assert b"EXE24_SHARED_WRITE_BYTES=0x00000000000000e0" in extracted,"No 224-byte native extraction write"
                    assert b"EXE14_INPUT_ERROR|" not in extracted
                    assert b"EXE30G_ATTRIBUTE_SET_OK" in extracted and b"EXE30F_ATTRIBUTE_ERROR=" not in extracted
                    # Mouse-down may repaint/suspend Copy before mouse-up
                    # delivers IDOK. Match modal handles in event order.
                    import re
                    pending=set()
                    closed=set()
                    for event,handle in re.findall(rb"EXE16B_MODAL_(SUSPENDED|ENDED)=0x([0-9a-fA-F]+)",extracted):
                        if event==b"SUSPENDED":pending.add(handle)
                        else:pending.discard(handle);closed.add(handle)
                    assert not pending,("Modal still suspended after extraction",pending)
                    assert len(closed)>=2,("Copy and Progress must both close",closed)
                    assert exe20_metric(b"EXE29U_LIST_FIXTURE_MASK")==0xc00
                    assert exe20_metric(b"EXE29U_LIST_COUNT")==2
                    print("EXE30I_MODAL_LIFECYCLE_QUALIFIED",sorted(closed),flush=True)
                    assert b"COPIED_EXE_MESSAGE_PENDING" not in extracted
                    capture_frame(call,"7zip-extract-alternate-result.ppm" if os.environ.get("HI5_EXE30_BROWSE")=="1" else "7zip-extract-result.ppm","genuine-extract-result")
                call("quit")
            proc.wait(timeout=20)
            assert hashlib.sha256(transfer.read_bytes()).hexdigest()==transfer_sha,"Source transfer disk modified"
            print("EXE29V1_TRANSFER_SOURCE_UNCHANGED",flush=True)
            verify_disk(data,archive_bytes,os.environ.get("HI5_EXE30_EXTRACT")=="1")
        except Exception:
            # Preserve the actual desktop on failure, even before download.
            if proc.poll() is None and qmp.exists():
                try:
                    with contextlib.ExitStack() as connections:
                        diagnostic=connections.enter_context(socket.socket(socket.AF_UNIX))
                        diagnostic.settimeout(10);diagnostic.connect(str(qmp))
                        channel=connections.enter_context(diagnostic.makefile("rwb"));json.loads(channel.readline())
                        def diagnostic_call(name,args=None):
                            channel.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());channel.flush()
                            while True:
                                reply=json.loads(channel.readline())
                                if "error" in reply:raise RuntimeError(reply["error"])
                                if "return" in reply:return reply["return"]
                        diagnostic_call("qmp_capabilities")
                        capture_frame(diagnostic_call,"exe19-failure.ppm","last-frame-after-failure")
                except (OSError,ValueError,RuntimeError,AssertionError) as e:
                    print("EXE19 failure screenshot unavailable:",e,flush=True)
            raise
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:proc.wait(timeout=10)
                except subprocess.TimeoutExpired:proc.kill();proc.wait()
if __name__=="__main__":main()

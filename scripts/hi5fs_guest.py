#!/usr/bin/env python3
"""Cold-boot AHCI qualification; independent byte-level checks and legacy preservation."""
import pathlib, tempfile, shutil, subprocess, time, socket, json, zlib, struct
from smoke import ROOT, firmware, validate
FIRST, END, DATA = 6466, 8192, 6500
def crc(b): return zlib.crc32(b)&0xffffffff
def u32(b,i): return struct.unpack_from("<I",b,i)[0]
def bank(raw,base):
    h=raw[base*512:(base+1)*512]
    if h[:8]!=b"H5FS0001" or crc(h[:508])!=u32(h,508):return None
    assert u32(h,8)==1 and u32(h,28)==DATA and u32(h,32)==END
    b=raw[(base+1)*512:(base+17)*512]
    if crc(b)!=u32(h,24):return None
    entries={}
    for i in range(u32(h,20)):
        e=b[i*128:(i+1)*128];id,parent=u32(e,0),u32(e,4)
        name=e[40:40+e[10]].decode("ascii")
        n,start=u32(e,12),u32(e,16);payload=raw[(DATA+start)*512:(DATA+start)*512+n]
        assert crc(payload)==u32(e,20)
        assert id not in entries
        entries[id]=(parent,name,e[8],payload)
    paths={}
    for id,(parent,name,kind,payload) in entries.items():
        names=[name];seen={id}
        while parent:
            assert parent not in seen;seen.add(parent)
            parent,n,_,_=entries[parent];names.append(n)
        paths["/"+"/".join(n for n in reversed(names) if n)]=(kind,payload)
    return u32(h,12),paths
def seed(data):
    raw=bytearray(data.read_bytes())
    note=bytearray(512);note[:8]=b"H5NOTE01";struct.pack_into("<III",note,8,1,1,11);note[20:31]=b"legacy note";struct.pack_into("<I",note,508,crc(note[:508]));raw[512:1024]=note
    word=b"H5DOC001"+struct.pack("<I",6)+bytes(4)+b"".join(bytes([c,0]) for c in b"legacy");word+=struct.pack("<I",crc(word))
    head=bytearray(512);head[:8]=b"H5OFF001";struct.pack_into("<III",head,8,1,len(word),crc(word));struct.pack_into("<I",head,508,crc(head[:508]))
    raw[4162*512:4163*512]=head;raw[4163*512:4163*512+len(word)]=word
    data.write_bytes(raw);return bytes(raw)
def main():
    code,var=firmware()
    with tempfile.TemporaryDirectory(prefix="hi5fs-guest-") as td:
        tmp=pathlib.Path(td);data=tmp/"data.img"
        shutil.copyfile(ROOT/"dist/hi5os-data-v1.img",data);original=seed(data)
        transfer=tmp/"transfer.img"
        with transfer.open("wb") as f:f.truncate(64*1024*1024)
        subprocess.run(["mkfs.fat","-F","32","-s","1","-n","HI5TRANSFER",str(transfer)],check=True)
        sample=tmp/"SAMPLE.CSV";sample.write_bytes(b"12.5,2,25\r\n")
        subprocess.run(["mcopy","-i",str(transfer),str(sample),"::SAMPLE.CSV"],check=True)
        for ext in ("png","jpg"):
            sample=ROOT/"target"/"hi5-image"/("fixture-large."+ext)
            subprocess.run(["mcopy","-i",str(transfer),str(sample),"::PHOTO."+ext.upper()],check=True)
        import hashlib
        transfer_digest=hashlib.sha256(transfer.read_bytes()).digest()
        for boot in (1,2,3):
            vars=tmp/f"vars{boot}.fd";shutil.copyfile(var,vars)
            log=ROOT/"dist"/f"hi5fs-{boot}.log";log.unlink(missing_ok=True)
            qmp=tmp/f"qmp{boot}.sock"
            cmd=["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","qemu64","-m","512","-smp","1",
                "-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={vars}",
                "-drive",f"if=none,id=os,format=raw,readonly=on,file={ROOT/'dist/hi5os-v0.3.4.img'}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1",
                "-drive",f"if=none,id=data,format=raw,file={data}","-device","ide-hd,bus=ide.1,drive=data,bootindex=2",
                "-drive",f"if=none,id=transfer,format=raw,file={transfer}","-device","ide-hd,bus=ide.2,drive=transfer",
                "-vga","std","-nic","none","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"]
            proc=subprocess.Popen(cmd)
            def wait(marker,seconds=90,prior=0):
                end=time.monotonic()+seconds
                while time.monotonic()<end:
                    b=log.read_bytes() if log.exists() else b""
                    if marker in b[prior:]:return b
                    if proc.poll() is not None or b"H5K: FAIL " in b or b"H5K: PANIC" in b:raise RuntimeError(f"Guest failed: {b!r}")
                    time.sleep(.1)
                raise RuntimeError(f"Missing {marker!r}: {b!r}")
            try:
                validate(wait(b"H5K: KERNEL_READY"))
                with socket.socket(socket.AF_UNIX) as sock:
                    sock.settimeout(15);sock.connect(str(qmp));stream=sock.makefile("rwb");json.loads(stream.readline())
                    def call(name,args=None):
                        stream.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());stream.flush()
                        while True:
                            r=json.loads(stream.readline())
                            if "error" in r:raise RuntimeError(r["error"])
                            if "return" in r:return r["return"]
                    call("qmp_capabilities")
                    def key(k):call("human-monitor-command",{"command-line":"sendkey "+k});time.sleep(.23)
                    def typed(t):
                        for c in t:key({" ":"spc",".":"dot","/":"slash",";":"semicolon","-":"minus","=":"equal","+":"shift-equal"}.get(c,c))
                    def zoom_test():
                        for shortcut,value in [("ctrl-equal",125),("ctrl-equal",150),("ctrl-minus",125),("ctrl-0",100)]:
                            prior=len(log.read_bytes());key(shortcut);wait(f"H5K: OFFICE_ZOOM=0x{value:016x}".encode(),10,prior)
                    def command(t,marker=None):
                        prior=len(log.read_bytes());typed(t);key("ret")
                        if marker:wait(marker,90,prior)
                    key("f2");wait(b"GUI_FILES_OPEN");key("ctrl-h");wait(b"HI5FS_EXPLORER")
                    if boot==1:
                        command("init",b"HI5FS_MOUNTED")
                        command("cd documents",b"HI5FS_DIRECTORY_OPEN")
                        command("usbinfo",b"USB_XHCI_FOUND")
                        command("transfer",b"TRANSFER_LIST_OK")
                        command("getmedia sample.csv; imported.csv",b"TRANSFER_IMPORTED")
                        command("getmedia photo.png; sample.png",b"TRANSFER_IMPORTED")
                        command("getmedia photo.jpg; sample.jpg",b"TRANSFER_IMPORTED")
                        command("mkdir work",b"HI5FS_TRANSACTION_OK")
                        command("cd work",b"HI5FS_DIRECTORY_OPEN")
                        command("write test.txt; hello world",b"HI5FS_TRANSACTION_OK")
                        command("copy test.txt; clone.txt",b"HI5FS_TRANSACTION_OK")
                        command("rename clone.txt; renamed.txt",b"HI5FS_TRANSACTION_OK")
                        command("move renamed.txt; ../moved.txt",b"HI5FS_TRANSACTION_OK")
                        command("delete test.txt");command("confirm",b"HI5FS_TRANSACTION_OK")
                        command("new draft.h5doc",b"HI5FS_TRANSACTION_OK")
                        command("open draft.h5doc",b"HI5FS_WORD_OPEN")
                        zoom_test()
                        typed("hello");prior=len(log.read_bytes());key("ctrl-s");wait(b"HI5FS_WORD_SAVED",90,prior)
                        prior=len(log.read_bytes());key("ctrl-e");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);key("ret");wait(b"HI5FS_DOCX_SAVED",90,prior)
                        prior=len(log.read_bytes());key("ctrl-shift-s");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);typed("copy");key("ret");wait(b"HI5FS_WORD_SAVED",90,prior)
                        prior=len(log.read_bytes());key("ctrl-alt-o");wait(b"GUI_OFFICE_OPEN",10,prior)
                        call("screendump",{"filename":str(ROOT/"dist"/"hi5office-launcher.ppm")})
                        prior=len(log.read_bytes());key("2");wait(b"GUI_SHEET_OPEN",10,prior)
                        zoom_test()
                        call("screendump",{"filename":str(ROOT/"dist"/"hi5office-sheet.ppm")})
                        typed("12");prior=len(log.read_bytes());key("ret");wait(b"GUI_SHEET_VALUE=0x000000000000000c",10,prior)
                        key("tab");typed("30");prior=len(log.read_bytes());key("ret");wait(b"GUI_SHEET_VALUE=0x000000000000001e",10,prior)
                        key("tab");typed("=a1+b1");prior=len(log.read_bytes());key("ret");wait(b"GUI_SHEET_VALUE=0x000000000000002a",10,prior)
                        prior=len(log.read_bytes());key("ctrl-s");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior)
                        key("down");key("right");typed("budget");call("screendump",{"filename":str(ROOT/"dist"/"office-save-dialog.ppm")});key("ret");wait(b"OFFICE_SHEET_SAVED",90,prior)
                        prior=len(log.read_bytes());key("ctrl-e");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);key("ret");wait(b"OFFICE_XLSX_SAVED",90,prior)
                        prior=len(log.read_bytes());key("ctrl-e");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);key("ret");wait(b"OFFICE_FILE_DIALOG_PENDING",10,prior);key("esc")
                        prior=len(log.read_bytes());key("ctrl-o");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior)
                        typed("budget.xlsx");key("ret");wait(b"OFFICE_XLSX_OPENED",30,prior)
                        call("screendump",{"filename":str(ROOT/"dist"/"office-xlsx-reopened.ppm")})
                        key("f2")
                        command("open budget.xlsx",b"OFFICE_XLSX_OPENED")
                        key("ctrl-n")
                        typed("12.50");prior=len(log.read_bytes());key("ret");wait(b"GUI_SHEET_DISPLAY=12.5",10,prior)
                        key("tab");typed("0.25");prior=len(log.read_bytes());key("ret");wait(b"GUI_SHEET_DISPLAY=0.25",10,prior)
                        key("tab");typed("=a1/2");prior=len(log.read_bytes());key("ret");wait(b"GUI_SHEET_DISPLAY=6.25",10,prior)
                        prior=len(log.read_bytes());key("ctrl-s");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);typed("decimal");key("ret");wait(b"OFFICE_SHEET_SAVED",90,prior)
                        prior=len(log.read_bytes());key("ctrl-e");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);key("ret");wait(b"OFFICE_XLSX_SAVED",90,prior)
                        prior=len(log.read_bytes());key("ctrl-shift-e");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);key("ret");wait(b"OFFICE_CSV_SAVED",90,prior)
                        prior=len(log.read_bytes());key("ctrl-o");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);typed("decimal.csv");key("ret");wait(b"OFFICE_CSV_OPENED",30,prior)
                        call("screendump",{"filename":str(ROOT/"dist"/"hi5sheet-csv.ppm")})
                        prior=len(log.read_bytes());key("ctrl-alt-o");key("3");wait(b"GUI_SLIDES_OPEN",10,prior)
                        zoom_test()
                        typed("first slide");key("tab");typed("hello office");key("ctrl-n");key("tab");typed("second slide");key("tab");typed("second body")
                        prior=len(log.read_bytes());key("ctrl-d");wait(b"OFFICE_PAGE_DUPLICATED",10,prior)
                        for _ in range(2):
                            prior=len(log.read_bytes());key("ctrl-up");wait(b"OFFICE_PAGE_REORDERED",10,prior)
                        key("f5");key("right");key("esc")
                        prior=len(log.read_bytes());key("ctrl-s");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);typed("deck");key("ret");wait(b"OFFICE_SLIDES_SAVED",90,prior)
                        prior=len(log.read_bytes());key("ctrl-e");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);key("ret");wait(b"OFFICE_PPTX_SAVED",90,prior)
                        call("screendump",{"filename":str(ROOT/"dist"/"hi5slides.ppm")})
                        prior=len(log.read_bytes());key("ctrl-shift-e");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);key("ret");wait(b"OFFICE_SLIDES_PDF_SAVED",90,prior)
                        prior=len(log.read_bytes());key("ctrl-alt-o");key("4");wait(b"GUI_PDF_OPEN",10,prior)
                        zoom_test()
                        typed("pdf title");key("tab");typed("hello pdf");key("ctrl-n");key("tab");typed("second page");key("tab");typed("page body")
                        prior=len(log.read_bytes());key("ctrl-d");wait(b"OFFICE_PAGE_DUPLICATED",10,prior)
                        for _ in range(2):
                            prior=len(log.read_bytes());key("ctrl-up");wait(b"OFFICE_PAGE_REORDERED",10,prior)
                        prior=len(log.read_bytes());key("ctrl-s");wait(b"OFFICE_FILE_DIALOG_OPEN",10,prior);typed("document");key("ret");wait(b"OFFICE_PDF_SAVED",90,prior)
                        call("screendump",{"filename":str(ROOT/"dist"/"hi5pdf.ppm")})
                        key("f2")
                        command("import",b"HI5FS_LEGACY_IMPORTED")
                        command("mkdir verified",b"HI5FS_TRANSACTION_OK")
                        command("check",b"HI5FS_CHECK_OK")
                        call("screendump",{"filename":str(ROOT/"dist"/"hi5fs-explorer.ppm")})
                        prior=len(log.read_bytes());command("run ../moved.txt",b"NATIVE_HI5FS_CAPABILITY");wait(b"NATIVE_EXIT_CODE=0x000000000000000b",90,prior)
                        prior=len(log.read_bytes());key("c");wait(b"NATIVE_PROCESS_CREATED",10,prior);key("t");wait(b"NATIVE_THREAD_CREATED",10,prior)
                        key("s");wait(b"NATIVE_SUSPENDED",10,prior);key("r");wait(b"NATIVE_RESUMED",10,prior);key("k");wait(b"NATIVE_TERMINATED",10,prior)
                        prior=len(log.read_bytes());key("f");wait(b"NATIVE_FAULT_PID",10,prior)
                        prior=len(log.read_bytes());key("i");wait(b"NATIVE_EXIT_CODE=0x0000000000004835",10,prior)
                        key("p");wait(b"NATIVE_EXIT_CODE=0x0000000000000011",10,prior)
                        call("screendump",{"filename":str(ROOT/"dist"/"hi5taskmanager.ppm")})
                        key("esc");key("f2");wait(b"GUI_FILES_OPEN",10,prior)
                    else:
                        wait(b"HI5FS_RECOVERED" if boot==3 else b"HI5FS_MOUNTED")
                        command("cd documents/work",b"HI5FS_DIRECTORY_OPEN")
                        command("check",b"HI5FS_CHECK_OK")
                        command("open budget.h5sheet",b"OFFICE_SHEET_LOADED")
                        call("screendump",{"filename":str(ROOT/"dist"/f"hi5fs-sheet-{boot}.ppm")})
                        key("f2")
                        # F2 returns to the existing mounted Explorer.
                        command("open budget.xlsx",b"OFFICE_XLSX_OPENED")
                        call("screendump",{"filename":str(ROOT/"dist"/f"hi5fs-xlsx-{boot}.ppm")})
                        key("f2")
                        command("open ../decimal.xlsx",b"OFFICE_XLSX_OPENED")
                        key("f2")
                        command("open ../decimal.csv",b"OFFICE_CSV_OPENED")
                        key("f2")
                        command("open ../deck.h5slide",b"OFFICE_SLIDES_LOADED")
                        key("f2")
                        command("open ../deck.pptx",b"OFFICE_PPTX_LOADED")
                        key("f2")
                        command("open ../document.pdf",b"OFFICE_PDF_LOADED")
                        key("f2")
                        command("open ../deck.pdf",b"OFFICE_PDF_LOADED")
                        key("f2")
                        command("open draft.h5doc",b"HI5FS_WORD_OPEN")
                        call("screendump",{"filename":str(ROOT/"dist"/f"hi5fs-word-{boot}.ppm")})
                    def open_native(name):
                        prior=len(log.read_bytes());key("ctrl-alt-a");typed(name.lower());key("ret")
                        wait(("H5K: NATIVE_APP_OPEN="+name).encode(),15,prior)
                    if boot==1:
                        for name in ("Hi5Photos","Hi5Paint","Hi5Capture","Hi5Calculator","Hi5Media","Hi5Mail","Hi5Calendar","Hi5Contacts","Hi5Clock","Hi5Recorder","Hi5Camera","Hi5Archive","Hi5Backup","Hi5Security","Hi5Print","Hi5Notes"):
                            open_native(name)
                            call("screendump",{"filename":str(ROOT/"dist"/("native-"+name.lower()+".ppm"))})
                            key("esc")
                        open_native("Hi5Calculator")
                        prior=len(log.read_bytes());key("ctrl-alt-i");wait(b"TASKBAR_PIN_CHOOSER",15,prior)
                        prior=len(log.read_bytes());key("5");wait(b"TASKBAR_PIN=Hi5Calculator",15,prior)
                        key("esc") # close Start, not the calculator
                        prior=len(log.read_bytes());key("ctrl-alt-i");wait(b"TASKBAR_UNPIN=Hi5Calculator",15,prior)
                        prior=len(log.read_bytes());key("ctrl-alt-i");wait(b"TASKBAR_PIN=Hi5Calculator",15,prior)
                        typed("12.5");key("shift-8");typed("2");prior=len(log.read_bytes());key("ret");wait(b"H5K: NATIVE_CALC=25",15,prior);key("esc")
                        open_native("Hi5Notes");typed("native notes");prior=len(log.read_bytes());key("ctrl-s");wait(b"NATIVE_LOCAL_SAVED=Hi5Notes",30,prior);key("esc")
                        open_native("Hi5Paint");prior=len(log.read_bytes());key("ctrl-s");wait(b"NATIVE_BMP_SAVED",30,prior);key("esc")
                        open_native("Hi5Photos");typed("painting-1.bmp");prior=len(log.read_bytes());key("ret");wait(b"NATIVE_BMP_OPENED",30,prior)
                        for ext in ("png","jpg"):
                            key("ctrl-o");typed("sample."+ext);prior=len(log.read_bytes());key("ret");wait(b"NATIVE_IMAGE_SIZE=640x480",30,prior)
                        # Export a small real image to avoid consuming the fixed legacy volume.
                        key("ctrl-o");typed("painting-1.bmp");prior=len(log.read_bytes());key("ret");wait(b"NATIVE_BMP_OPENED",30,prior)
                        prior=len(log.read_bytes());key("ctrl-s");wait(b"NATIVE_PNG_SAVED",45,prior);key("esc")
                        open_native("Hi5Capture");prior=len(log.read_bytes());key("ret");wait(b"NATIVE_CAPTURE_READY",30,prior);prior=len(log.read_bytes());key("ctrl-s");wait(b"NATIVE_BMP_SAVED",30,prior)
                        prior=len(log.read_bytes());key("ctrl-r");wait(b"NATIVE_RECORD_READY",35,prior)
                        prior=len(log.read_bytes());key("ctrl-e");wait(b"NATIVE_AVI_SAVED",45,prior);key("esc")
                        open_native("Hi5Media");typed("recording-1.avi");prior=len(log.read_bytes());key("ret");wait(b"NATIVE_AVI_OPENED",30,prior)
                        prior=len(log.read_bytes());key("ctrl-p");wait(b"NATIVE_AVI_PLAYED",35,prior);key("esc")
                        open_native("Hi5Backup");typed("notes.txt");prior=len(log.read_bytes());key("ret");wait(b"NATIVE_BACKUP_COPIED",30,prior);key("esc")
                        # Advance catalogue once so the prior generation also contains the native fixtures.
                        open_native("Hi5Notes");prior=len(log.read_bytes());key("ctrl-s");wait(b"NATIVE_LOCAL_SAVED=Hi5Notes",30,prior);key("esc")
                    elif boot==2:
                        open_native("Hi5Notes");prior=len(log.read_bytes());key("ctrl-o");wait(b"NATIVE_LOCAL_LOADED=Hi5Notes",30,prior);key("esc")
                        open_native("Hi5Photos");typed("capture-1.bmp");prior=len(log.read_bytes());key("ret");wait(b"NATIVE_BMP_OPENED",30,prior);key("esc")
                    call("quit")
                proc.wait(timeout=10)
                assert hashlib.sha256(transfer.read_bytes()).digest()==transfer_digest,"Read-only transfer disk changed"
                raw=data.read_bytes()
                assert raw[:FIRST*512]==original[:FIRST*512] and raw[END*512:]==original[END*512:],"Legacy sectors changed"
                valid=[(base,v) for base in (FIRST,FIRST+17) if (v:=bank(raw,base)) is not None]
                base,(gen,paths)=max(valid,key=lambda v:v[1][0])
                root="/Users/Local/Documents"
                assert paths[root+"/moved.txt"]==(2,b"hello world")
                assert paths[root+"/notes.txt"]==(2,b"native notes")
                assert paths[root+"/backup-1.txt"]==(2,b"native notes")
                avi=paths[root+"/recording-1.avi"][1]
                assert avi[:4]==b"RIFF" and avi[8:12]==b"AVI " and u32(avi,4)+8==len(avi)
                movi=avi.index(b"movi")+4
                for _ in range(4):
                    assert avi[movi:movi+4]==b"00db" and u32(avi,movi+4)==160*90*3
                    movi+=8+160*90*3
                assert avi[movi:movi+4]==b"idx1"
                for name in ("painting-1.bmp","capture-1.bmp"):
                    image=paths[root+"/"+name][1]
                    assert image[:2]==b"BM" and u32(image,2)==len(image)
                    assert u32(image,14)==40 and u32(image,18)>0 and u32(image,22)>0
                    assert len(image)==54+((u32(image,18)*3+3)&~3)*u32(image,22)

                assert paths[root+"/imported.csv"]==(2,b"12.5,2,25\r\n")
                for ext in ("png","jpg"):
                    assert paths[root+"/sample."+ext]==(2,(ROOT/"target"/"hi5-image"/("fixture-large."+ext)).read_bytes())
                from PIL import Image
                import io
                with Image.open(io.BytesIO(paths[root+"/photo-1.png"][1])) as im, Image.open(io.BytesIO(paths[root+"/painting-1.bmp"][1])) as original_im:
                    assert im.format=="PNG" and im.size==original_im.size and im.convert("RGB").tobytes()==original_im.convert("RGB").tobytes()
                assert root+"/Work/test.txt" not in paths and root+"/work/test.txt" not in paths
                assert paths[root+"/work/draft.h5doc"][1][16:-4:2]==b"hello"
                import io,zipfile
                with zipfile.ZipFile(io.BytesIO(paths[root+"/work/draft.docx"][1])) as z:
                    assert z.testzip() is None and b"hello" in z.read("word/document.xml")
                deck=paths[root+"/deck.h5slide"][1]
                assert deck[:9]==b"H5SLD001\x03" and crc(deck[:-4])==u32(deck,len(deck)-4)
                assert b"first slide" in deck and b"second slide" in deck and b"hello office" in deck
                from xml.etree import ElementTree as ET
                with zipfile.ZipFile(io.BytesIO(paths[root+"/deck.pptx"][1])) as z:
                    assert z.testzip() is None
                    for part in z.namelist():ET.fromstring(z.read(part))
                    assert b"second slide" in z.read("ppt/slides/slide1.xml") and b"first slide" in z.read("ppt/slides/slide2.xml") and b"second slide" in z.read("ppt/slides/slide3.xml")
                    assert b"hello office" in z.read("ppt/slides/slide2.xml")
                pdf=paths[root+"/document.pdf"][1]
                assert pdf.startswith(b"%PDF-1.4") and b"/Count 3" in pdf and b"(pdf title)" in pdf and b"(second page)" in pdf and b"(hello pdf)" in pdf
                assert pdf.index(b"(second page)")<pdf.index(b"(pdf title)")<pdf.rindex(b"(second page)")
                exported=paths[root+"/deck.pdf"][1]
                assert exported.startswith(b"%PDF-1.4") and b"/Count 3" in exported and exported.index(b"(second slide)")<exported.index(b"(first slide)")<exported.rindex(b"(second slide)")
                xref=int(pdf.rsplit(b"startxref\n",1)[1].splitlines()[0])
                assert pdf[xref:xref+4]==b"xref"
                entries=pdf[xref:].splitlines()
                for obj,line in enumerate(entries[3:3+int(entries[1].split()[1])-1],1):
                    off=int(line.split()[0]);assert pdf[off:].startswith(f"{obj} 0 obj".encode())
                dec=paths[root+"/decimal.h5sheet"][1]
                assert dec[:8]==b"H5SHT002" and crc(dec[:-4])==u32(dec,len(dec)-4)
                assert dec[10:29]==b"\x01\x0412.5\x01\x040.25\x03\x05=a1/2"
                assert paths[root+"/decimal.csv"][1]==b"12.5,0.25,6.25\r\n"
                with zipfile.ZipFile(io.BytesIO(paths[root+"/decimal.xlsx"][1])) as z:
                    assert z.testzip() is None
                    xml=z.read("xl/worksheets/sheet1.xml")
                    assert b'<c r="A1"><v>12.5</v></c>' in xml and b'<c r="C1"><f>a1/2</f><v>6.25</v></c>' in xml
                workbook=paths[root+"/work/budget.h5sheet"][1]
                assert workbook[:8]==b"H5SHT002" and crc(workbook[:-4])==u32(workbook,len(workbook)-4)
                imported=f"H5K: OFFICE_XLSX_IMPORT_CRC=0x{crc(workbook[:-4]):016x}".encode()
                assert log.read_bytes().count(imported)==(2 if boot==1 else 1),"Imported XLSX differs from original native workbook"
                assert workbook[10:26]==b"\x01\x0212\x01\x0230\x03\x06=a1+b1"
                from xml.etree import ElementTree as ET
                with zipfile.ZipFile(io.BytesIO(paths[root+"/work/budget.xlsx"][1])) as z:
                    assert z.testzip() is None
                    ns={"s":"http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
                    cells={e.attrib["r"]:e for e in ET.fromstring(z.read("xl/worksheets/sheet1.xml")).findall(".//s:c",ns)}
                    assert cells["A1"].findtext("s:v",namespaces=ns)=="12" and cells["B1"].findtext("s:v",namespaces=ns)=="30"
                    assert cells["C1"].findtext("s:f",namespaces=ns)=="a1+b1" and cells["C1"].findtext("s:v",namespaces=ns)=="42"
                assert paths[root+"/Legacy/notes.txt"]==(2,b"legacy note")
                assert paths[root+"/Legacy/Document 1.h5doc"][1][16:-4:2]==b"legacy"
                if boot==2:
                    with data.open("r+b") as fh:fh.seek(base*512);v=fh.read(1);fh.seek(base*512);fh.write(bytes([v[0]^1]))
            finally:
                if proc.poll() is None:proc.terminate();proc.wait(timeout=10)
                if log.exists():print(log.read_text(errors="replace"))
    print("PASS: Hi5FS AHCI native operations, Word/DOCX, Sheet/XLSX export and reopen, legacy migration, cold mount, corrupt-generation fallback and untouched legacy sectors")
if __name__=="__main__":main()

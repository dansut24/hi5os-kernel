#!/usr/bin/env python3
"""Copy genuine PuTTY from a separate FAT32 disk, then invoke Hi5Explorer."""
import hashlib, json, pathlib, shutil, socket, subprocess, sys, tempfile, time
from smoke import ROOT, firmware, validate

def main():
    source=pathlib.Path(sys.argv[1]).resolve()
    expected="d01fdb5aae8f112526040a39b0bfb9e27d813003178645e65f8d1cfdb2a26c87"
    assert hashlib.sha256(source.read_bytes()).hexdigest()==expected
    code,var=firmware()
    dist=ROOT/"dist"
    log=dist/"copied-exe-01.log";log.unlink(missing_ok=True)
    with tempfile.TemporaryDirectory(prefix="hi5-exe01-") as td:
        tmp=pathlib.Path(td);data=tmp/"data.img";transfer=tmp/"transfer.img";variables=tmp/"vars.fd"
        # Sparse expanded volume, separate from both boot and transfer media.
        subprocess.run([sys.executable,str(ROOT/"scripts/data_image.py"),str(data),"--large"],check=True)
        if len(sys.argv)>2:
            published=pathlib.Path(sys.argv[2]).resolve()
            # QEMU ide-hd requires writable backing. Never attach the published image itself.
            published_digest=hashlib.sha256(published.read_bytes()).digest()
            shutil.copyfile(published,transfer)
            assert hashlib.sha256(transfer.read_bytes()).digest()==published_digest
            extracted=tmp/"verify.exe"
            subprocess.run(["mcopy","-i",str(transfer),"::PUTTY.EXE",str(extracted)],check=True)
            assert hashlib.sha256(extracted.read_bytes()).hexdigest()==expected
        else:
            with transfer.open("wb") as f:f.truncate(64*1024*1024)
            subprocess.run(["mkfs.fat","-F","32","-s","1","-n","HI5TRANSFER",str(transfer)],check=True)
            subprocess.run(["mcopy","-i",str(transfer),str(source),"::PUTTY.EXE"],check=True)
        transfer_digest_before=hashlib.sha256(transfer.read_bytes()).digest()
        shutil.copyfile(var,variables);qmp=tmp/"qmp.sock"
        proc=subprocess.Popen(["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","qemu64,+rdrand","-m","512","-smp","1",
            "-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={variables}",
            "-drive",f"if=none,id=os,format=raw,readonly=on,file={dist/'hi5os-v0.3.4.img'}","-device","qemu-xhci","-device","usb-storage,drive=os,bootindex=1",
            "-drive",f"if=none,id=data,format=raw,file={data}","-device","ide-hd,bus=ide.1,drive=data,bootindex=2",
            "-drive",f"if=none,id=transfer,format=raw,file={transfer}","-device","ide-hd,bus=ide.2,drive=transfer",
            "-vga","std","-nic","none","-monitor","none","-no-reboot","-serial",f"file:{log}","-display","none","-qmp",f"unix:{qmp},server=on,wait=off"])
        def wait(marker,seconds=120,prior=0):
            end=time.monotonic()+seconds
            while time.monotonic()<end:
                b=log.read_bytes() if log.exists() else b""
                if marker in b[prior:]:return b
                if proc.poll() is not None or b"H5K: FAIL " in b or b"H5K: PANIC" in b:raise RuntimeError("Guest failed: "+b[-3000:].decode(errors="replace"))
                if any(err in b[prior:] for err in (b"H5K: EXE14_INPUT_ERROR|",b"H5K: EXE16F_PICKER_ERROR|",b"H5K: COPIED_EXE_ERROR|",b"H5K: TRANSFER_ERROR|",b"H5K: AHCI_DATA_DMA_BLOCKED",b"H5K: TRANSFER_DMA_BLOCKED")):raise RuntimeError("Copied EXE or transfer error: "+b[-5000:].decode(errors="replace"))
                time.sleep(.1)
            raise RuntimeError(f"Missing {marker!r}: {b[-3000:]!r}")
        try:
            validate(wait(b"H5K: KERNEL_READY"))
            with socket.socket(socket.AF_UNIX) as sock:
                sock.settimeout(20);sock.connect(str(qmp));stream=sock.makefile("rwb");json.loads(stream.readline())
                def call(name,args=None):
                    stream.write((json.dumps({"execute":name,**({"arguments":args} if args else {})})+"\n").encode());stream.flush()
                    while True:
                        reply=json.loads(stream.readline())
                        if "error" in reply:raise RuntimeError(reply["error"])
                        if "return" in reply:return reply["return"]
                call("qmp_capabilities")
                def key(k):
                    call("human-monitor-command",{"command-line":"sendkey "+k});time.sleep(.23)
                def command(t,marker):
                    prior=log.stat().st_size
                    for c in t:key({" ":"spc",".":"dot","/":"slash",";":"semicolon","-":"minus"}.get(c,c))
                    key("ret")
                    return wait(marker,120,prior)
                key("f2");wait(b"GUI_FILES_OPEN");key("ctrl-h");wait(b"HI5FS_EXPLORER")
                command("init",b"HI5FS_MOUNTED")
                command("cd documents",b"HI5FS_DIRECTORY_OPEN")
                command("transfer",b"TRANSFER_LIST_OK")
                command("getmedia putty.exe; putty.exe",b"TRANSFER_IMPORTED")
                ppm=tmp/"before.ppm"
                call("screendump",{"filename":str(ppm)})
                def exe20_metric(name):
                    import re
                    found=re.findall(rb"H5K: "+name+rb"=0x([0-9a-fA-F]+)",log.read_bytes())
                    assert found,name
                    return int(found[-1],16)
                def exe20_double_click():
                    target=exe20_metric(b"EXE20_FILE_POINT");x,y=target>>32,target&0xffffffff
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
                prior=exe20_double_click()
                wait(b"EXE20_APPROVAL_OPEN",30,prior)
                approval=log.read_bytes()[prior:]
                assert b"EXE20_SINGLE_CLICK" in approval and b"EXE20_DOUBLE_CLICK" in approval
                assert b"EXE20_PE64_VALIDATED" in approval and b"EXE20_APPROVAL_SHA256="+expected.encode() in approval
                assert b"COPIED_EXE_GENUINE_ENTRY_BEGIN" not in approval
                call("screendump",{"filename":str(dist/"exe20-putty-approval.ppm")})
                key("ret")
                deadline=time.monotonic()+120
                seen=0
                preview_seen=False
                while True:
                    report=log.read_bytes()
                    tail=report[prior:]
                    if b"COPIED_EXE_EXPLORER_RETURN" in tail:break
                    if proc.poll() is not None or b"COPIED_EXE_ERROR|" in tail or b"H5K: PANIC" in tail:raise RuntimeError(tail[-6000:].decode(errors="replace"))
                    if b"COPIED_EXE_WINDOW_PREVIEW_READY" in tail:
                        preview_seen=True
                    pending=tail.count(b"COPIED_EXE_MESSAGE_PENDING")
                    if pending>seen:
                        seen=pending
                        time.sleep(.5)
                        # Save the real application-supplied startup dialog before explicit test input.
                        ppm=tmp/"message.ppm"
                        call("screendump",{"filename":str(ppm)})
                        subprocess.run(["/usr/bin/python3","-c","from PIL import Image; import sys; Image.open(sys.argv[1]).save(sys.argv[2])",str(ppm),str(dist/f"copied-exe-message-{seen}.png")],check=True)
                        key("ret")
                    if time.monotonic()>deadline:raise RuntimeError(tail[-6000:].decode(errors="replace"))
                    time.sleep(.1)
                preview_seen=b"COPIED_EXE_WINDOW_PREVIEW_READY" in tail
                assert b"EXE12_OFFSCREEN_CLIENT_READY" in tail
                assert b"EXE12_NATIVE_WINDOW_PRESENTED" in tail
                assert b"EXE12_EXPLORER_RETAINED" in tail
                time.sleep(.5)
                ppm=tmp/"window.ppm"
                call("screendump",{"filename":str(ppm)})
                subprocess.run(["/usr/bin/python3","-c","from PIL import Image; import sys; a=Image.open(sys.argv[1]); b=Image.open(sys.argv[2]); assert a.size==b.size; assert a.crop((4,4,180,42)).tobytes()==b.crop((4,4,180,42)).tobytes(), 'Native shell header lost'; b.save(sys.argv[3])",str(tmp/"before.ppm"),str(ppm),str(dist/"copied-exe-window.png")],check=True)
                p0=log.stat().st_size
                key("f2");wait(b"GUI_FILES_OPEN",30,p0)
                p0=log.stat().st_size
                key("alt-tab");wait(b"EXE12_NATIVE_WINDOW_FOCUSED",30,p0)
                time.sleep(.5)
                for _ in range(2):
                    p0=log.stat().st_size
                    key("tab");wait(b"EXE13_NATIVE_REPAINT",30,p0)
                    turn=log.read_bytes()[p0:]
                    assert b"EXE13_TAB_FOCUS_CHANGED" in turn
                    assert b"EXE13_GUEST_SUSPENDED" in turn
                # Physical pointer input through QEMU, not a guest API call.
                import re
                def metric(name, data=None):
                    matches=re.findall(rb"H5K: "+name+rb"=0x([0-9a-fA-F]+)", log.read_bytes() if data is None else data)
                    assert matches,name
                    return int(matches[-1],16)
                assert b"EXE14_GROUP_FRAME_HIT_TRANSPARENT" in log.read_bytes()
                point=metric(b"EXE14_TEST_EDIT_POINT");x,y=point>>32,point&0xffffffff
                target=metric(b"EXE14_TEST_EDIT_HWND")
                for _ in range(40):
                    pos=metric(b"EXE14_POINTER");px,py=pos>>32,pos&0xffffffff
                    if abs(px-x)<=2 and abs(py-y)<=2:break
                    dx=max(-80,min(80,x-px));dy=max(-80,min(80,y-py))
                    call("human-monitor-command",{"command-line":f"mouse_move {dx} {dy}"});time.sleep(.18)
                else:raise RuntimeError("Native pointer failed to reach Edit")
                p0=log.stat().st_size
                call("human-monitor-command",{"command-line":"mouse_button 1"})
                wait(b"EXE14_NATIVE_REPAINT",30,p0)
                assert metric(b"EXE14_POINTER_FOCUS",log.read_bytes()[p0:])==target
                p0=log.stat().st_size
                call("human-monitor-command",{"command-line":"mouse_button 0"})
                wait(b"EXE14_POINTER_RELEASED",30,p0)
                wait(b"EXE14_NATIVE_REPAINT",30,p0)
                ppm=tmp/"pre-edit.ppm";call("screendump",{"filename":str(ppm)})
                for k,delta in [("h",1),("5",1),("c",1),("backspace",-1)]:
                    p0=log.stat().st_size;key(k);wait(b"EXE14_NATIVE_REPAINT",30,p0)
                    turn=log.read_bytes()[p0:]
                    assert b"EXE14_EDIT_CHANGED" in turn and b"EXE13_GUEST_SUSPENDED" in turn
                    # Prove that the actual dialog manager translated and
                    # dispatched each physical key, including Backspace.
                    for msg in (0x100,0x101,0x102):
                        assert f"EXE14_DIALOG_KEY_MESSAGE=0x{msg:016x}".encode() in turn
                    char=8 if k=="backspace" else ord(k)
                    assert metric(b"DIRECT_TRANSLATED_CHARACTER",turn)==char
                    assert metric(b"EXE14_EDIT_HWND",turn)==target
                    assert metric(b"EXE14_EDIT_LENGTH_AFTER",turn)-metric(b"EXE14_EDIT_LENGTH_BEFORE",turn)==delta
                    assert metric(b"EXE14_EDIT_NOTIFY_DISPATCH",turn)==target
                    assert b"EXE14_PARENT_COMMAND_RETURNED=" in turn
                ppm=tmp/"live.ppm"
                call("screendump",{"filename":str(ppm)})
                # Compare the left side of the actual edit, excluding the
                # physical pointer at its centre and all unrelated shell pixels.
                size=metric(b"EXE14_TEST_EDIT_SIZE");ew,eh=size>>32,size&0xffffffff
                subprocess.run(["/usr/bin/python3","-c","from PIL import Image; import sys; a=Image.open(sys.argv[1]); b=Image.open(sys.argv[2]); x,y,w,h=map(int,sys.argv[4:]); r=(x-w//2+2,y-h//2+2,x-8,y+h//2-2); aa=a.crop(r); bb=b.crop(r); assert any(min(p)>235 for p in aa.getdata()), 'Edit background not visible'; assert aa.tobytes()!=bb.tobytes(), 'No edit pixel change'; b.save(sys.argv[3])",str(tmp/"pre-edit.ppm"),str(ppm),str(dist/"copied-exe-live.png"),str(x),str(y),str(ew),str(eh)],check=True)
                def control_move(point):
                    x,y=point>>32,point&0xffffffff
                    for _ in range(40):
                        pos=metric(b"EXE14_POINTER");px,py=pos>>32,pos&0xffffffff
                        if abs(px-x)<=1 and abs(py-y)<=1:return
                        dx=max(-80,min(80,x-px));dy=max(-80,min(80,y-py))
                        call("human-monitor-command",{"command-line":f"mouse_move {dx} {dy}"});time.sleep(.18)
                    raise RuntimeError("Native control pointer failed to reach target")
                def control_click(point,hwnd):
                    control_move(point)
                    start=log.stat().st_size
                    call("human-monitor-command",{"command-line":"mouse_button 1"})
                    wait(b"EXE14_NATIVE_REPAINT",30,start)
                    assert metric(b"EXE14_POINTER_FOCUS",log.read_bytes()[start:])==hwnd
                    start=log.stat().st_size
                    call("human-monitor-command",{"command-line":"mouse_button 0"})
                    wait(b"EXE14_POINTER_RELEASED",30,start)
                    wait(b"EXE14_NATIVE_REPAINT",30,start)
                    return log.read_bytes()[start:]
                # First radio click must traverse genuine WM_COMMAND and
                # reflect the application's check state after the callback.
                radio=metric(b"EXE15_TEST_RADIO_HWND");radio_id=metric(b"EXE15_TEST_RADIO_ID")
                turn=control_click(metric(b"EXE15_TEST_RADIO_POINT"),radio)
                assert metric(b"EXE15_BUTTON_CLICK_HWND",turn)==radio
                assert metric(b"EXE15_BUTTON_CLICK_ID",turn)==radio_id
                assert metric(b"EXE15_BUTTON_NOTIFY_DISPATCH",turn)==radio
                assert b"EXE14_PARENT_COMMAND_RETURNED=" in turn
                assert metric(b"EXE15_BUTTON_AFTER_HWND",turn)==radio
                assert metric(b"EXE15_BUTTON_AFTER_CHECK",turn)==1
                # Click the same real tree glyph twice; both state changes
                # must survive guest suspension and native repaint.
                tree=metric(b"EXE15_TEST_TREE_HWND");item=metric(b"EXE15_TEST_TREE_ITEM");point=metric(b"EXE15_TEST_TREE_POINT")
                first=control_click(point,tree)
                assert metric(b"EXE15_TREE_ITEM",first)==item
                second=control_click(point,tree)
                assert metric(b"EXE15_TREE_ITEM",second)==item
                assert metric(b"EXE15_TREE_EXPANDED",first)!=metric(b"EXE15_TREE_EXPANDED",second)
                ppm=tmp/"controls.ppm";call("screendump",{"filename":str(ppm)})
                subprocess.run(["/usr/bin/python3","-c","from PIL import Image; import sys; Image.open(sys.argv[1]).save(sys.argv[2])",str(ppm),str(dist/"copied-exe-controls.png")],check=True)
                # Real category selection: verify both synchronous notifications
                # and actual destruction/recreation of application controls.
                original_category=metric(b"EXE15B_TEST_ORIGINAL_ITEM")
                other=metric(b"EXE15B_TEST_OTHER_ITEM")
                assert original_category!=other
                cat=metric(b"EXE15B_TEST_CATEGORY_HWND")
                original_point=metric(b"EXE15B_TEST_ORIGINAL_POINT")
                other_point=metric(b"EXE15B_TEST_OTHER_POINT")
                for target,pt in [(other,other_point),(original_category,original_point)]:
                    turn=control_click(pt,cat)
                    for name in (b"EXE15B_SELCHANGING_SENT",b"EXE15B_SELECTION_COMMITTED",b"EXE15B_SELCHANGED_SENT",b"EXE15B_SELCHANGED_RETURNED"):
                        assert metric(name,turn)==target
                    assert metric(b"EXE15B_CONTROLS_REMOVED",turn)>0
                    assert metric(b"EXE15B_CONTROLS_ADDED",turn)>0
                    if target==other:
                        ppm=tmp/"category.ppm";call("screendump",{"filename":str(ppm)})
                        subprocess.run(["/usr/bin/python3","-c","from PIL import Image; import sys; Image.open(sys.argv[1]).save(sys.argv[2])",str(ppm),str(dist/"copied-exe-category.png")],check=True)
                # Real list and dropdown interaction after category reconstruction.
                list_hwnd=metric(b"EXE16_TEST_LIST_HWND")
                list_index=metric(b"EXE16_TEST_LIST_INDEX")
                turn=control_click(metric(b"EXE16_TEST_LIST_POINT"),list_hwnd)
                assert metric(b"EXE16_LIST_SELECTED_HWND",turn)==list_hwnd
                assert metric(b"EXE16_LIST_SELECTED_INDEX",turn)==list_index
                assert metric(b"EXE16_SELECTION_NOTIFY",turn)==list_hwnd
                assert b"EXE14_PARENT_COMMAND_RETURNED=" in turn
                combo=metric(b"EXE16_TEST_COMBO_HWND")
                turn=control_click(metric(b"EXE16_TEST_COMBO_POINT"),combo)
                assert metric(b"EXE16_COMBO_OPENED",turn)==combo
                assert metric(b"EXE16_COMBO_PAINT_ROWS",turn)>=2
                assert metric(b"EXE16_LIST_NOTIFY_CODE",turn)==7
                ppm=tmp/"dropdown.ppm";call("screendump",{"filename":str(ppm)})
                subprocess.run(["/usr/bin/python3","-c","from PIL import Image; import sys; Image.open(sys.argv[1]).save(sys.argv[2])",str(ppm),str(dist/"copied-exe-dropdown.png")],check=True)
                row=metric(b"EXE16_TEST_ROW_POINT",turn);index=metric(b"EXE16_TEST_COMBO_INDEX",turn)
                turn=control_click(row,combo)
                assert metric(b"EXE16_COMBO_SELECTED_HWND",turn)==combo
                assert metric(b"EXE16_COMBO_SELECTED_INDEX",turn)==index
                assert metric(b"EXE16_SELECTION_NOTIFY",turn)==combo
                assert metric(b"EXE16_COMBO_CLOSED",turn)==combo
                assert b"EXE14_PARENT_COMMAND_RETURNED=" in turn
                # Open the actual About dialog through the application button.
                about=metric(b"EXE16B_TEST_ABOUT_HWND")
                turn=control_click(metric(b"EXE16B_TEST_ABOUT_POINT"),about)
                modal=metric(b"EXE16B_MODAL_SUSPENDED",turn)
                assert b"EXE15_BUTTON_NOTIFY_DISPATCH=" in turn
                assert metric(b"EXE16B_MODAL_TEXT_UNITS",turn)>128
                assert metric(b"EXE16B_MODAL_TEXT_PAINTED",turn)>128
                assert b"EXE13_GUEST_RELEASED" not in turn
                ppm=tmp/"modal.ppm";call("screendump",{"filename":str(ppm)})
                subprocess.run(["/usr/bin/python3","-c","from PIL import Image; import sys; Image.open(sys.argv[1]).save(sys.argv[2])",str(ppm),str(dist/"copied-exe-modal.png")],check=True)
                close=metric(b"EXE16B_TEST_CLOSE_HWND",turn)
                close_point=metric(b"EXE16B_TEST_CLOSE_POINT",turn)
                turn=control_click(close_point,close)
                assert metric(b"EXE16B_MODAL_COMMAND",turn)==1
                assert metric(b"EXE16B_MODAL_ENDED",turn)==modal
                assert b"DIRECT_MODAL_RESULT=0x0000000000000001" in turn
                assert b"EXE13_GUEST_SUSPENDED" in turn
                assert b"EXE13_GUEST_RELEASED" not in turn
                assert b"EXE16B_TEST_ABOUT_POINT=" in turn
                print("EXE16B_REAL_MODAL_QUALIFIED")
                # Qualify high-resolution rendering without giving a fixed
                # Windows dialog fictitious resizing/maximizing capabilities.
                logical_w=metric(b"EXE12_CLIENT_WIDTH",turn);logical_h=metric(b"EXE12_CLIENT_HEIGHT",turn)
                assert metric(b"EXE16C_RENDER_WIDTH",turn)==logical_w*2
                assert metric(b"EXE16C_RENDER_HEIGHT",turn)==logical_h*2
                assert metric(b"EXE16C_HIGHRES_CONTROLS",turn)>=20
                style=metric(b"EXE16D_GUEST_WINDOW_STYLE",turn)
                assert style&0x00070000==0 and style&0x00080000
                assert metric(b"EXE16D_WINDOW_CAPABILITIES",turn)==8
                orig_size=metric(b"EXE16C_CLIENT_SIZE")
                frame=metric(b"EXE16C_FRAME_SIZE")
                assert orig_size==(logical_w<<32)|logical_h
                def denied_click(x,y,marker):
                    control_move((x<<32)|y)
                    off=log.stat().st_size
                    call("human-monitor-command",{"command-line":"mouse_button 1"})
                    wait(marker,30,off)
                    call("human-monitor-command",{"command-line":"mouse_button 0"})
                    wait(b"EXE16C_FRAME_SIZE",30,off)
                    data=log.read_bytes()[off:]
                    assert metric(b"EXE16C_FRAME_SIZE",data)==frame
                    assert metric(b"EXE16C_CLIENT_SIZE",data)==orig_size
                    assert b"GUI_MAXIMIZED" not in data and b"GUI_MINIMIZED" not in data and b"GUI_WINDOW_RESIZED" not in data
                pos=metric(b"EXE16C_FRAME_POS");fx,fy=pos>>32,pos&0xffffffff;fw,fh=frame>>32,frame&0xffffffff
                denied_click(fx+fw-55,fy+22,b"EXE16D_MAXIMIZE_BLOCKED")
                denied_click(fx+fw-90,fy+22,b"EXE16D_MINIMIZE_BLOCKED")
                denied_click(fx+fw-2,fy+fh//2,b"EXE16D_RESIZE_BLOCKED")
                off=log.stat().st_size
                key("ctrl-alt-2");wait(b"EXE16D_SNAP_BLOCKED",30,off)
                wait(b"EXE16C_FRAME_SIZE",30,off)
                assert metric(b"EXE16C_FRAME_SIZE",log.read_bytes()[off:])==frame
                # Modal uses its own HWND, client size and style; close the
                # genuine modal with WM_CLOSE via the shell title control.
                about=metric(b"EXE16B_TEST_ABOUT_HWND")
                turn=control_click(metric(b"EXE16B_TEST_ABOUT_POINT"),about)
                modal=metric(b"EXE16B_MODAL_SUSPENDED",turn)
                assert metric(b"EXE16D_WINDOW_CAPABILITIES",turn)==8
                assert b"EXE16D_GUEST_FRAME_REFIT" in turn
                assert metric(b"EXE16C_FRAME_SIZE",turn)!=frame
                pos=metric(b"EXE16C_FRAME_POS",turn);size=metric(b"EXE16C_FRAME_SIZE",turn)
                control_move((((pos>>32)+(size>>32)-20)<<32)|((pos&0xffffffff)+22))
                off=log.stat().st_size
                call("human-monitor-command",{"command-line":"mouse_button 1"})
                wait(b"EXE14_NATIVE_REPAINT",30,off)
                call("human-monitor-command",{"command-line":"mouse_button 0"})
                turn=log.read_bytes()[off:]
                assert metric(b"EXE16B_MODAL_ENDED",turn)==modal
                assert metric(b"EXE16C_FRAME_SIZE",turn)==frame
                assert b"EXE13_GUEST_RELEASED" not in turn
                ppm=tmp/"fixed-dialog.ppm";call("screendump",{"filename":str(ppm)})
                subprocess.run(["/usr/bin/python3","-c","from PIL import Image; import sys; Image.open(sys.argv[1]).save(sys.argv[2])",str(ppm),str(dist/"copied-exe-fixed-dialog.png")],check=True)
                print("EXE16D_FIXED_STYLE_QUALIFIED")
                # Real Logging Browse: native Hi5FS picker, cancellation,
                # repeat selection and guest API return, no disk writes.
                turn=control_click(metric(b"EXE16E_LOGGING_POINT"),metric(b"EXE16E_TREE_HWND"))
                assert b"EXE15B_SELCHANGED_RETURNED=" in turn
                browse=metric(b"EXE16E_BROWSE_HWND",turn)
                point=metric(b"EXE16E_BROWSE_POINT",turn)
                turn=control_click(point,browse)
                assert b"EXE16E_HI5FS_PICKER_OPEN" in turn
                ppm=tmp/"picker.ppm";call("screendump",{"filename":str(ppm)})
                subprocess.run(["/usr/bin/python3","-c","from PIL import Image; import sys; Image.open(sys.argv[1]).save(sys.argv[2])",str(ppm),str(dist/"copied-exe-picker.png")],check=True)
                off=log.stat().st_size
                key("esc");wait(b"EXE16E_FILE_DIALOG_CANCELLED",30,off);wait(b"EXE14_NATIVE_REPAINT",30,off)
                assert b"EXE13_GUEST_RELEASED" not in log.read_bytes()[off:]
                turn=control_click(metric(b"EXE16E_BROWSE_POINT"),metric(b"EXE16E_BROWSE_HWND"))
                assert b"EXE16E_HI5FS_PICKER_OPEN" in turn
                off=log.stat().st_size
                # Choose existing real file from Documents; no writes are attempted.
                for ch in "putty.exe":key({"." :"dot"}.get(ch,ch))
                key("ret")
                wait(b"EXE16E_HI5FS_GRANT_READONLY",30,off)
                grant=log.read_bytes()[off:]
                assert metric(b"EXE16F_SELECTED_READ_BYTES",grant)==16
                assert b"EXE16F_SELECTED_WRITE_DENIED" in grant
                wait(b"EXE16E_FILE_DIALOG_SELECTED",30,off)
                wait(b"EXE14_NATIVE_REPAINT",30,off)
                assert b"EXE13_GUEST_RELEASED" not in log.read_bytes()[off:]
                print("EXE16E_PICKER_QUALIFIED")
                p0=log.stat().st_size
                key("esc");wait(b"EXE12_NATIVE_WINDOW_CLOSED",30,p0)
                assert b"EXE13_GUEST_RELEASED" in log.read_bytes()[p0:]
                # Reuse the same file from the restored Explorer; no import or reboot.
                # Wait for native focus restoration, not just guest destruction.
                wait(b"EXE15C_EXPLORER_RESTORED",30,p0)
                assert b"GUI_FILES_OPEN" in log.read_bytes()[p0:]
                time.sleep(.4)
                p0=log.stat().st_size
                for ch in "runexe putty.exe":key({" ":"spc",".":"dot"}.get(ch,ch))
                key("ret")
                wait(b"EXE12_NATIVE_WINDOW_PRESENTED",120,p0)
                second=log.read_bytes()[p0:]
                assert b"COPIED_EXE_SHA256="+expected.encode() in second
                assert b"EXE13_SESSION_RETAINED" in second
                p0=log.stat().st_size
                key("esc");wait(b"EXE12_NATIVE_WINDOW_CLOSED",30,p0)
                assert b"EXE13_GUEST_RELEASED" in log.read_bytes()[p0:]
                wait(b"EXE15C_EXPLORER_RESTORED",30,p0)
                print("EXE15B_RELAUNCH_QUALIFIED")
                report=log.read_bytes()
                for marker in (b"COPIED_EXE_SHA256="+expected.encode(),b"COPIED_EXE_GENUINE_ENTRY_BEGIN",b"COPIED_EXE_CONTAINED"):
                    assert marker in report,marker
                # Require every new shared binding, not just a numeric increase.
                expected_bindings = [["GDI32.dll","CreateFontA"],["GDI32.dll","GetBkMode"],["GDI32.dll","GetCharWidth32A"],["GDI32.dll","GetCharWidth32W"],["GDI32.dll","GetCharWidthA"],["GDI32.dll","GetCharWidthW"],["GDI32.dll","GetObjectA"],["GDI32.dll","GetTextExtentPointA"],["GDI32.dll","SetMapMode"],["GDI32.dll","TextOutA"],["IMM32.dll","ImmSetCompositionFontA"],["USER32.dll","CheckDlgButton"],["USER32.dll","CheckRadioButton"],["USER32.dll","CreateDialogParamA"],["USER32.dll","CreateWindowExA"],["USER32.dll","DefWindowProcA"],["USER32.dll","DialogBoxParamA"],["USER32.dll","FindWindowA"],["USER32.dll","GetClipboardOwner"],["USER32.dll","GetForegroundWindow"],["USER32.dll","IsDlgButtonChecked"],["USER32.dll","RegisterClassA"],["USER32.dll","SendDlgItemMessageA"],["USER32.dll","SetActiveWindow"],["USER32.dll","SetWindowTextA"],["KERNEL32.dll","Beep"],["KERNEL32.dll","FindFirstFileA"],["KERNEL32.dll","FindNextFileA"],["KERNEL32.dll","IsDBCSLeadByteEx"],["SHELL32.dll","ShellExecuteA"],["COMDLG32.dll","ChooseColorA"],["ADVAPI32.dll","RegEnumKeyA"]]
                for dll, name in expected_bindings:
                    assert ("COPIED_EXE_IMPORT_BOUND|"+dll+"|"+name+"\n").encode() in report.replace(b"\r\n",b"\n"), (dll,name)
                for dll, name in [["GDI32.dll","CreatePalette"],["GDI32.dll","RealizePalette"],["GDI32.dll","SelectPalette"],["GDI32.dll","SetPaletteEntries"],["GDI32.dll","TranslateCharsetInfo"],["GDI32.dll","UnrealizeObject"],["GDI32.dll","UpdateColors"],["USER32.dll","IsDialogMessageA"],["USER32.dll","MapDialogRect"],["USER32.dll","ToAsciiEx"],["KERNEL32.dll","SetHandleInformation"],["ADVAPI32.dll","SetSecurityDescriptorOwner"]]:
                    assert ("COPIED_EXE_IMPORT_BOUND|"+dll+"|"+name+"\n").encode() in report.replace(b"\r\n",b"\n"), (dll,name)
                for dll,name in [["GDI32.dll","GetCharABCWidthsFloatA"],["USER32.dll","FlashWindow"],["USER32.dll","MessageBoxIndirectW"],["ADVAPI32.dll","GetUserNameA"]]:
                    assert ("COPIED_EXE_IMPORT_BOUND|"+dll+"|"+name+"\n").encode() in report.replace(b"\r\n",b"\n"),(dll,name)
                import re
                new_bindings = set(re.findall(rb"COPIED_EXE_IMPORT_BOUND\|USER32.dll\|(DefDlgProc[AW])\r?\n", report))
                assert new_bindings, "No genuine default dialog procedure import bound"
                assert b"COPIED_EXE_IMPORT_BOUND|USER32.dll|GetDesktopWindow\n" in report.replace(b"\r\n", b"\n")
                assert f"COPIED_EXE_BOUND_IMPORTS=0x{327+len(new_bindings):016x}".encode() in report
                assert f"COPIED_EXE_OUTSTANDING_IMPORTS=0x{21-len(new_bindings):016x}".encode() in report
                for name in ["GetOpenFileNameA","GetOpenFileNameW","GetSaveFileNameA","GetSaveFileNameW"]:
                    assert ("COPIED_EXE_IMPORT_BOUND|COMDLG32.dll|"+name+"\n").encode() in report.replace(b"\r\n",b"\n")
                assert b"EXE07_NAMED_DIALOG_FIXTURE_OK" in report
                assert b"EXE08_DIALOG_DESKTOP_FIXTURE_OK" in report
                assert b"EXE09_TREE_FIXTURE_OK" in report
                assert b"EXE10_LIST_FIXTURE_OK" in report
                assert b"EXE11_FOCUS_FIXTURE_OK" in report
                # ExitProcess must not fall through to the former INT3.
                assert b"COPIED_EXE_FAULT_RVA=0x00000000000ccff5" not in report
                if b"COPIED_EXE_EXIT_NORETURN" in report:
                    assert b"COPIED_EXE_STATUS=0x0000000000000001" in report
                for line in report.decode(errors="replace").splitlines():
                    if any(tag in line for tag in ("CHROME64_DLL_","CHROME64_DYNAMIC_REQUEST|","COPIED_EXE_MESSAGE_")):print("EXE04_STARTUP:",line)
                assert b"COPIED_EXE_STACK_GUARD_NX_OK" in report
                assert b"COPIED_EXE_WINSOCK_FIXTURE_OK" in report
                assert b"COPIED_EXE_WINSOCK_STARTED" in report, "Genuine application never initialized Winsock"
                for line in report.decode(errors="replace").splitlines():
                    if any(t in line for t in ("COPIED_EXE_PREVIEW_","COPIED_EXE_WINDOW_","COPIED_EXE_NO_VISIBLE_ROOT","DIRECT_DIALOG_","DIRECT_MESSAGE_UNSUPPORTED","DIRECT_API_REJECTED","DIRECT_API_INVALID_RETURN","DIRECT_COMMON_WINDOW_CREATED","DIRECT_EDITOR_COMPOSED_PIXELS","DIRECT_USER32_CLASS|","DIRECT_SHOW_","EXE07_","EXE08_","EXE09_","EXE10_","EXE11_","EXE12_","EXE13_","EXE14_","EXE15_","EXE15B_","EXE15C_","EXE16_","EXE16B_","EXE16C_","EXE16D_","EXE16E_","EXE16F_","DIRECT_MODAL_","DIRECT_COMMON_UNSUPPORTED_","DIRECT_COMMON_MESSAGE_UNSUPPORTED=","EXE02_SHARED_API_ERROR|","EXE03_SHARED_API_ERROR|","COPIED_EXE_STATUS=","COPIED_EXE_RIP=","COPIED_EXE_COMPLETED_APIS=","COPIED_EXE_FIRST_IMPORT|","COPIED_EXE_IMPORT_OUTSTANDING|")):print("EXE07_GUI:",line)
                for line in report.decode(errors="replace").splitlines():
                    if "EXE05_WINSOCK_" in line:print(line)
                trace = report.decode(errors="replace").splitlines()
                for line in [line for line in trace if "CHROME64_API_COMPLETED|" in line][-30:]:
                    print("EXE03_TRACE:",line)
                for line in trace:
                    if "CHROME64_NATIVE_FAULT_" in line:
                        print("EXE03_FAULT:",line)
                import re
                match = re.search(rb"COPIED_EXE_FAULT_RVA=0x([0-9a-fA-F]+)",report)
                if match:
                    import struct
                    b=source.read_bytes(); pe=struct.unpack_from("<I",b,60)[0]
                    image_base=struct.unpack_from("<Q",b,pe+24+24)[0]; rva=int(match.group(1),16)
                    subprocess.run(["objdump","-d",f"--start-address={image_base+max(0,rva-24):#x}",f"--stop-address={image_base+rva+32:#x}",str(source)],check=False)
                # The screenshot is a diagnostic report, not a working PuTTY window.
                time.sleep(.5)
                ppm=tmp/"report.ppm"
                call("screendump",{"filename":str(ppm)})
                subprocess.run(["/usr/bin/python3","-c","from PIL import Image; import sys; Image.open(sys.argv[1]).save(sys.argv[2])",str(ppm),str(dist/"copied-exe-01.png")],check=True)
                # Stop the VM before checking the full disk, so no later writes can race verification.
                call("quit")
                proc.wait(timeout=20)
                transfer_digest_after=hashlib.sha256(transfer.read_bytes()).digest()
                print("EXE15D_TRANSFER_SHA256_BEFORE:",transfer_digest_before.hex(),flush=True)
                print("EXE15D_TRANSFER_SHA256_AFTER:",transfer_digest_after.hex(),flush=True)
                assert transfer_digest_after==transfer_digest_before,"Guest modified transfer media"
                if len(sys.argv)>2:
                    assert hashlib.sha256(published.read_bytes()).digest()==published_digest,"Published transfer media changed"
                print("COPIED_EXE_TRANSFER_UNCHANGED: full disk digest verified")
                assert b"EXE08_DESKTOP_WINDOW_RETURN" in report, "Genuine application never queried desktop HWND"
                assert b"EXE03_SHARED_API_ERROR|MapDialogRect" not in report, "Named dialog geometry failed"
                assert b"EXE09_TREE_ITEM|Session" in report, "Genuine application category tree not populated"
                genuine = report.split(b"COPIED_EXE_GENUINE_ENTRY_BEGIN",1)[-1]
                for msg in (0x143,0x14b,0x14e,0x151):
                    assert f"EXE10_LIST_MESSAGE_OK=0x{msg:016x}".encode() in genuine, f"Genuine ComboBox message not reached: {msg:#x}"
                assert b"EXE10_REDRAW_STATE=0x0000000000000001" in genuine
                assert b"EXE11_EDIT_FOCUS_OK" in genuine, "Genuine Edit focus delivery not reached"
                assert preview_seen, "No genuine window preview captured"
                assert b"EXE07_PREVIEW_CLASS|PuTTYConfigBox" in report, "Wrong dialog class"
                assert b"COPIED_EXE_PREVIEW_TITLE|PuTTY Configuration" in report, "Wrong dialog title"
                assert b"EXE13_SESSION_RETAINED" in report
                assert b"EXE13_GUEST_SUSPENDED" in report
                assert b"COPIED_EXE_STATUS=0x0000000000000005" in report
                assert (dist/"copied-exe-window.png").is_file()
                assert b"Unable to load any WinSock library" not in report
                print("COPIED_EXE_HI5FS_ENTRY_ATTEMPT_QUALIFIED: original file, CPL3 entry, contained return")
                for line in report.decode(errors="replace").splitlines():
                    if "COPIED_EXE_" in line and "IMPORT_BOUND|" not in line:print(line)
        except Exception:
            if log.exists():
                for line in log.read_text(errors="replace").splitlines():
                    if any(k in line for k in ("EXE16F_", "EXE16E_", "EXE16D_", "EXE16C_", "EXE16B_", "DIRECT_MODAL_", "EXE16_", "EXE15C_", "EXE15B_", "EXE15_", "EXE14_", "EXE13_", "DIRECT_TRANSLATED_CHARACTER", "DIRECT_API_REJECTED", "DIRECT_COMMON_MESSAGE_UNSUPPORTED", "EXE12_NATIVE_WINDOW_")):
                        print("EXE14_DIAGNOSTIC:",line,flush=True)
            raise
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:proc.wait(timeout=5)
                except subprocess.TimeoutExpired:proc.kill();proc.wait()
if __name__=="__main__":main()

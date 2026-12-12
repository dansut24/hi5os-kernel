#!/usr/bin/env python3
"""Build 101: local manual media and independent keyboard-preview qualification."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import socket
import subprocess
import tempfile
import time
from smoke import firmware

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
MARKER = b"HI5-NPP-MANUAL-101"

def stage(source, target):
    if target.exists():
        raise FileExistsError(target)
    shutil.copyfile(source, target)
    try:
        subprocess.run(["mdir", "-i", str(target), "::/EFI/BOOT/NPPX64.EXE"], check=True, stdout=subprocess.DEVNULL)
        subprocess.run(["mdir", "-i", str(target), "::/EFI/BOOT/NPPRES.PAK"], check=True, stdout=subprocess.DEVNULL)
        with tempfile.TemporaryDirectory() as tmp:
            flag = Path(tmp) / "NPPMAN.FLG"
            flag.write_bytes(MARKER)
            subprocess.run(["mcopy", "-o", "-i", str(target), str(flag), "::/EFI/BOOT/NPPMAN.FLG"], check=True)
    except BaseException:
        target.unlink(missing_ok=True)
        raise

def package(source, output):
    output.mkdir(parents=True, exist_ok=False)
    raw = output / "Hi5OS-NotepadPP-101-manual.img"
    stage(source, raw)
    for fmt in ("qcow2", "vmdk"):
        subprocess.run(["qemu-img", "convert", "-f", "raw", "-O", fmt, str(raw), str(raw.with_suffix("." + fmt))], check=True)
    sums = [hashlib.sha256(p.read_bytes()).hexdigest() + "  " + p.name for p in sorted(output.iterdir())]
    (output / "SHA256SUMS").write_text("\n".join(sums) + "\n")
    print("Local lab media prepared; UTM/VMware boot must be verified on target hypervisors.")

def qualify(source):
    DIST.mkdir(exist_ok=True)
    log = DIST / "notepadpp-manual-101.log"
    log.unlink(missing_ok=True)
    before = DIST / "notepadpp-manual-101-before.ppm"
    after = DIST / "notepadpp-manual-101-after.ppm"
    for image in (before, after):
        image.unlink(missing_ok=True)
    with tempfile.TemporaryDirectory(prefix="hi5-manual-101-") as tmp:
        tmp = Path(tmp)
        disk = tmp / "manual.img"
        stage(source, disk)
        code, vars_template = firmware()
        variables = tmp / "vars.fd"
        shutil.copyfile(vars_template, variables)
        qmp = tmp / "qmp.sock"
        cmd = ["qemu-system-x86_64", "-machine", "q35,accel=tcg", "-cpu", "qemu64,+rdrand",
               "-m", "512", "-smp", "1", "-drive", f"if=pflash,format=raw,readonly=on,file={code}",
               "-drive", f"if=pflash,format=raw,file={variables}", "-drive", f"if=none,id=os,format=raw,readonly=on,file={disk}",
               "-device", "qemu-xhci", "-device", "usb-storage,drive=os,bootindex=1", "-vga", "std",
               "-nic", "none", "-monitor", "none", "-no-reboot", "-serial", f"file:{log}",
               "-display", "none", "-qmp", f"unix:{qmp},server=on,wait=off"]
        proc = subprocess.Popen(cmd)
        def wait_for(marker, timeout=180):
            until = time.monotonic() + timeout
            while time.monotonic() < until:
                data = log.read_bytes() if log.exists() else b""
                if marker in data:
                    return data
                if proc.poll() is not None or b"H5K: PANIC" in data or b"H5K: FAIL " in data:
                    raise RuntimeError(f"Guest failed before {marker!r}")
                time.sleep(.05)
            raise RuntimeError(f"Timed out waiting for {marker!r}")
        try:
            first = wait_for(b"H5K: DIRECT_MANUAL_PREVIEW_READY")
            assert b"H5K: NOTEPADPP_MANUAL_REQUESTED" in first
            assert b"H5K: DIRECT_EDITOR_EDIT_SMOKE_OK" in first
            assert b"H5K: DIRECT_MANUAL_DOCUMENT_LENGTH=0x0000000000000003" in first
            with socket.socket(socket.AF_UNIX) as sock:
                sock.settimeout(20)
                sock.connect(str(qmp))
                stream = sock.makefile("rwb")
                json.loads(stream.readline())
                def call(name, arguments=None):
                    stream.write((json.dumps({"execute": name, **({"arguments": arguments} if arguments else {})}) + "\n").encode())
                    stream.flush()
                    while True:
                        reply = json.loads(stream.readline())
                        if "error" in reply:
                            raise RuntimeError(reply["error"])
                        if "return" in reply:
                            return reply["return"]
                call("qmp_capabilities")
                def capture(path):
                    call("stop")
                    try:
                        call("screendump", {"filename": str(path)})
                    finally:
                        call("cont")
                    assert path.stat().st_size > 0
                capture(before)
                # A real VM keyboard event, independent of the internal fixture.
                call("human-monitor-command", {"command-line": "sendkey x 100"})
                wait_for(b"H5K: DIRECT_MANUAL_DOCUMENT_LENGTH=0x0000000000000004", 45)
                capture(after)
                # Keyboard Home establishes a different position; the mouse
                # must then move the genuine caret to the end of the text.
                checkpoint = log.stat().st_size
                call("human-monitor-command", {"command-line": "sendkey home 100"})
                def wait_new(marker, start, timeout=45):
                    until = time.monotonic() + timeout
                    while time.monotonic() < until:
                        data = log.read_bytes()[start:]
                        if marker in data:
                            return data
                        if proc.poll() is not None or b"H5K: PANIC" in data or b"H5K: FAIL " in data:
                            raise RuntimeError(f"Guest failed before {marker!r}")
                        time.sleep(.05)
                    raise RuntimeError(f"Timed out waiting for fresh {marker!r}")
                wait_new(b"H5K: DIRECT_MANUAL_DOCUMENT_POSITION=0x0000000000000001", checkpoint)
                checkpoint = log.stat().st_size
                call("human-monitor-command", {"command-line": "mouse_move 20 0"})
                wait_new(b"H5K: DIRECT_MANUAL_POINTER_MOVE_TARGET=", checkpoint)
                checkpoint = log.stat().st_size
                call("human-monitor-command", {"command-line": "mouse_button 1"})
                wait_new(b"H5K: DIRECT_MANUAL_POINTER_CLASS|Scintilla", checkpoint)
                call("human-monitor-command", {"command-line": "mouse_button 0"})
                wait_new(b"H5K: DIRECT_MANUAL_POINTER_MESSAGE=0x0000000000000202", checkpoint)
                wait_new(b"H5K: DIRECT_MANUAL_DOCUMENT_POSITION=0x0000000000000005", checkpoint)
                capture(DIST / "notepadpp-manual-101-pointer.ppm")
                print("MANUAL_VM_POINTER_PREVIEW_QUALIFIED: genuine caret position 1 -> 5")
                # Open the actual File menu, capture it, then invoke its first
                # leaf command. Require the guest to create a fresh document.
                def pointer_position():
                    data = log.read_bytes()
                    return tuple(int(re.findall(rb"H5K: DIRECT_MANUAL_POINTER_" + axis + rb"=0x([0-9a-fA-F]+)", data)[-1], 16) for axis in (b"X", b"Y"))
                def move_to(x, y):
                    for _ in range(6):
                        px, py = pointer_position()
                        if abs(px-x) <= 1 and abs(py-y) <= 1:
                            return
                        start = log.stat().st_size
                        call("human-monitor-command", {"command-line": f"mouse_move {x-px} {y-py}"})
                        wait_new(b"H5K: DIRECT_MANUAL_POINTER_Y=", start)
                        time.sleep(.25)
                    raise RuntimeError(f"Pointer did not reach {(x,y)}: {pointer_position()}")
                def click():
                    call("human-monitor-command", {"command-line": "mouse_button 1"})
                    time.sleep(.25)
                    call("human-monitor-command", {"command-line": "mouse_button 0"})
                move_to(26, 38)
                checkpoint = log.stat().st_size
                click()
                wait_new(b"H5K: DIRECT_MANUAL_MENU_LABEL|File", checkpoint)
                wait_new(b"H5K: DIRECT_MANUAL_POPUP_PAINTED_ROWS=", checkpoint)
                capture(DIST / "notepadpp-manual-101-menu.ppm")
                checkpoint = log.stat().st_size
                call("human-monitor-command", {"command-line": "sendkey esc 100"})
                wait_new(b"H5K: DIRECT_MANUAL_MENU_CANCELLED", checkpoint)
                checkpoint = log.stat().st_size
                click()
                wait_new(b"H5K: DIRECT_MANUAL_MENU_LABEL|File", checkpoint)
                wait_new(b"H5K: DIRECT_MANUAL_POPUP_PAINTED_ROWS=", checkpoint)
                move_to(55, 60)
                checkpoint = log.stat().st_size
                click()
                wait_new(b"H5K: DIRECT_MANUAL_MENU_COMMAND_LABEL|New", checkpoint)
                wait_new(b"H5K: DIRECT_MANUAL_DOCUMENT_LENGTH=0x0000000000000000", checkpoint)
                wait_new(b"new 2 - Notepad++", checkpoint)
                capture(DIST / "notepadpp-manual-101-new-document.ppm")
                print("MANUAL_VM_MENU_NEW_DOCUMENT_QUALIFIED")
                call("human-monitor-command", {"command-line": "sendkey f12 100"})
                wait_for(b"H5K: DIRECT_MANUAL_PREVIEW_END|F12", 30)
                final = wait_for(b"H5K: NOTEPADPP_EDIT_QUALIFICATION_OK", 45)
                assert b"H5K: NOTEPADPP_ENTRY_STACK_CANARY_OK" in final
                assert b"H5K: NOTEPADPP_TRAPPED_IMPORTS=0x0000000000000000" in final
            print("MANUAL_VM_KEYBOARD_PREVIEW_QUALIFIED: document length 3 -> 4, F12 exit")
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=DIST / "hi5os-v0.3.4.img")
    parser.add_argument("--package", type=Path, help="prepare local raw, QCOW2 and VMDK candidate media; do not redistribute vendor payload")
    args = parser.parse_args()
    if args.package:
        package(args.source.resolve(), args.package.resolve())
    else:
        qualify(args.source.resolve())

if __name__ == "__main__":
    main()

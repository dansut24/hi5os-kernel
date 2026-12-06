#!/usr/bin/env python3
"""Boot the actual hybrid ISO via UEFI and require guest WebKit/Wine results."""
import pathlib, re, shutil, socket, subprocess, sys, time
out=pathlib.Path(sys.argv[1]).resolve()
iso=out/"Hi5OS-Linux-Lab-amd64.iso"
serial=out/"guest-serial.log"
monitor=out/"qemu.sock"
monitor.unlink(missing_ok=True)
fw=pathlib.Path("/usr/share/OVMF")
code=fw/"OVMF_CODE_4M.fd"
vars=out/"OVMF_VARS.fd"
shutil.copyfile(fw/"OVMF_VARS_4M.fd",vars)
version=subprocess.check_output(["qemu-system-x86_64","--version"],text=True)
(out/"emulator-version.txt").write_text(version)
print(version,flush=True)
match=re.search(r"version (\d+)\.(\d+)",version)
if not match or tuple(map(int,match.groups())) < (9,1):
    raise RuntimeError("QEMU >= 9.1 required for user-mode IRET/SMAP fix")
cmd=["qemu-system-x86_64","-machine","q35,accel=tcg","-cpu","max","-smp","2","-m","4096",
     "-drive",f"if=pflash,format=raw,readonly=on,file={code}",
     "-drive",f"if=pflash,format=raw,file={vars}",
     "-cdrom",str(iso),"-boot","order=d","-display","none","-vga","std",
     "-serial",f"file:{serial}","-monitor",f"unix:{monitor},server=on,wait=off",
     "-nic","user,restrict=on,model=e1000","-no-reboot"]
with (out/"qemu.log").open("w") as log:
    vm=subprocess.Popen(cmd,stdout=log,stderr=subprocess.STDOUT)
    def mon(command):
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(3);s.connect(str(monitor))
            s.recv(4096);s.sendall((command+"\n").encode())
            time.sleep(.5)
    try:
        # Default GRUB entry may wait for input. Enter once after firmware boot.
        time.sleep(20)
        if vm.poll() is None:
            try:mon("sendkey ret")
            except OSError:pass
        required=[b"HI5LINUX: KERNEL_BOOT_OK",b"HI5LINUX: BROWSER_OK",b"HI5LINUX: EXE_OK",b"HI5LINUX: MSI_OK"]
        deadline=time.monotonic()+850
        reported=set()
        while time.monotonic()<deadline and vm.poll() is None:
            data=serial.read_bytes() if serial.exists() else b""
            for marker in re.findall(rb"HI5LINUX: [A-Z_]+[^\r\n]*",data):
                if marker not in reported:
                    print(marker.decode(errors="replace"),flush=True)
                    reported.add(marker)
            if any(m in data for m in (b"BUG: unable to handle page fault",b"Kernel panic",b"Oops: Oops:")):
                raise RuntimeError("Guest kernel fault; see serial log")
            if all(m in data for m in required):
                mon("screendump "+str(out/"guest.ppm"))
                (out/"qualification.txt").write_text("PASS: UEFI ISO boot; guest WebKit CSS/Promise/Canvas; real x64 PE exit 42; MSI installed payload\nPublic sites and official 7-Zip: manual qualification outstanding\n")
                print((out/"qualification.txt").read_text());break
            if re.search(rb"HI5LINUX: [A-Z_]+_FAILED",data) or b"HI5LINUX: QUALIFICATION_TIMEOUT" in data:
                raise RuntimeError("Guest qualification failed; see serial log")
            time.sleep(3)
        else:raise RuntimeError("Guest failed to complete qualification")
    finally:
        if vm.poll() is None:
            try:mon("screendump "+str(out/"guest-final.ppm"))
            except OSError:pass
        if serial.exists():
            print("Final guest serial output:\n"+serial.read_bytes()[-12000:].decode(errors="replace"),flush=True)
        vm.terminate()
        try:vm.wait(timeout=10)
        except subprocess.TimeoutExpired:vm.kill();vm.wait()
        monitor.unlink(missing_ok=True);vars.unlink(missing_ok=True)

#!/usr/bin/env python3
"""Boot the actual hybrid ISO via UEFI and require guest WebKit/Wine results."""
import pathlib, shutil, socket, subprocess, sys, time
out=pathlib.Path(sys.argv[1]).resolve()
iso=out/"Hi5OS-Linux-Lab-amd64.iso"
serial=out/"guest-serial.log"
monitor=out/"qemu.sock"
monitor.unlink(missing_ok=True)
fw=pathlib.Path("/usr/share/OVMF")
code=fw/"OVMF_CODE_4M.fd"
vars=out/"OVMF_VARS.fd"
shutil.copyfile(fw/"OVMF_VARS_4M.fd",vars)
cmd=["qemu-system-x86_64","-machine","q35","-cpu","max","-smp","2","-m","4096",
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
        while time.monotonic()<deadline and vm.poll() is None:
            data=serial.read_bytes() if serial.exists() else b""
            if all(m in data for m in required):
                mon("screendump "+str(out/"guest.ppm"))
                (out/"qualification.txt").write_text("PASS: UEFI ISO boot; guest WebKit CSS/Promise/Canvas; real x64 PE exit 42; MSI installed payload\nPublic sites and official 7-Zip: manual qualification outstanding\n")
                print((out/"qualification.txt").read_text());break
            if b"_FAILED" in data or b"HI5LINUX: QUALIFICATION_TIMEOUT" in data:
                raise RuntimeError("Guest qualification failed; see serial log")
            time.sleep(3)
        else:raise RuntimeError("Guest failed to complete qualification")
    finally:
        vm.terminate()
        try:vm.wait(timeout=10)
        except subprocess.TimeoutExpired:vm.kill();vm.wait()
        monitor.unlink(missing_ok=True);vars.unlink(missing_ok=True)

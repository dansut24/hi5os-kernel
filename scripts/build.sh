#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
for tool in cargo mkfs.vfat mmd mcopy clang lld-link curl; do command -v "$tool" >/dev/null || { echo "Missing $tool" >&2; exit 1; }; done
/usr/bin/python3 scripts/fontgen.py
/usr/bin/python3 scripts/hybrid_browser_fonts.py
/usr/bin/python3 scripts/shell_art.py
mkdir -p target/hi5-fixture
if [ -n "${HI5_NATIVE_EDITOR:-}" ]; then
    python3 - "$HI5_NATIVE_EDITOR" <<'PY'
import hashlib,pathlib,struct,sys
b=pathlib.Path(sys.argv[1]).read_bytes()
h=hashlib.sha256(b).digest()
assert len(b)==8594928 and h.hex()=="5518ad65f576b993c48da1878bda83a62f7a101d246aefab472379ca8800390c"
pathlib.Path("target/hi5-fixture/native-editor.meta").write_bytes(struct.pack("<I",len(b))+h)
PY
else
    : > target/hi5-fixture/native-editor.meta
fi
if [ -n "${HI5_NATIVE_EDITOR:-}" ]; then
    python3 scripts/notepadpp_resources.py "$HI5_NATIVE_EDITOR" target/hi5-fixture/native-editor-resources.pak target/hi5-fixture/native-editor-resources.meta
else
    : > target/hi5-fixture/native-editor-resources.meta
fi
if [ -n "${HI5_CHROME_DIRECT_LAUNCHER:-}" ]; then
    python3 - "$HI5_CHROME_DIRECT_LAUNCHER" <<'PY'
import hashlib,pathlib,struct,sys
b=pathlib.Path(sys.argv[1]).read_bytes()
h=hashlib.sha256(b).digest()
assert h.hex()=="7f26a37051ac798bbe82b870f1eb7743634ae79902c635f30235c96451b203d4"
assert 0<len(b)<=6*1024*1024
pathlib.Path("target/hi5-fixture/chrome-direct-launcher.meta").write_bytes(struct.pack("<I",len(b))+h)
PY
else
    : > target/hi5-fixture/chrome-direct-launcher.meta
fi
# Pinned companion DLL stays outside the kernel binary and public artifacts.
if [ -n "${HI5_CHROME_DIRECT_ELF:-}" ]; then
    python3 - "$HI5_CHROME_DIRECT_ELF" <<'PY'
import hashlib,pathlib,struct,sys
b=pathlib.Path(sys.argv[1]).read_bytes()
h=hashlib.sha256(b).digest()
assert len(b)==2895512 and h.hex()=="706f75f75d3d1373dd058ac33ee812e744bc14d8684d34ffb1a8976ade5df257"
pathlib.Path("target/hi5-fixture/chrome-direct-elf.meta").write_bytes(struct.pack("<I",len(b))+h)
PY
else
    : > target/hi5-fixture/chrome-direct-elf.meta
fi
# Optional CI diagnostic data; normal builds omit the pack.
if [ -n "${HI5_CHROME_ENTRY_PACK:-}" ]; then
    # Keep large diagnostic data off the EFI executable. Embed only size and digest.
    python3 - "$HI5_CHROME_ENTRY_PACK" <<'PY'
import hashlib, pathlib, struct, sys
b=pathlib.Path(sys.argv[1]).read_bytes()
assert 0<len(b)<=8*1024*1024
pathlib.Path("target/hi5-fixture/chrome-entry.meta").write_bytes(struct.pack("<I",len(b))+hashlib.sha256(b).digest())
PY
else
    : > target/hi5-fixture/chrome-entry.meta
fi
if [ -n "${HI5_CHROME_FULL_PACK:-}" ]; then
    python3 - "$HI5_CHROME_FULL_PACK" <<'PY'
import hashlib, pathlib, struct, sys
b=pathlib.Path(sys.argv[1]).read_bytes()
assert len(b)==175186864+24
pathlib.Path("target/hi5-fixture/chrome-full.meta").write_bytes(struct.pack("<I",len(b))+hashlib.sha256(b).digest())
PY
else
    : > target/hi5-fixture/chrome-full.meta
fi
# Independently compiled native user-mode ABI fixture, not linked into kernel text.
clang --target=x86_64-unknown-none-elf -ffreestanding -fno-stack-protector -fpie -fvisibility=hidden -mno-red-zone -mcmodel=small -O2 -c fixtures/native-user.c -o target/hi5-fixture/native-user.o
ld.lld -static -z max-page-size=4096 -T fixtures/native-user.ld -o target/hi5-fixture/native-user.elf target/hi5-fixture/native-user.o
python3 scripts/native_elf_check.py target/hi5-fixture/native-user.elf
clang --target=x86_64-unknown-none-elf -ffreestanding -fno-stack-protector -fpie -fvisibility=hidden -mno-red-zone -mcmodel=small -O2 -c fixtures/browser-worker.c -o target/hi5-fixture/browser-worker.o
clang --target=x86_64-unknown-none-elf -ffreestanding -fno-builtin -fno-stack-protector -fpie -fvisibility=hidden -mno-red-zone -mcmodel=small -O2 -c native/browser/libc.c -o target/hi5-fixture/browser-libc.o
# Compile the same no_std Rust interpreter into the protected user-mode ELF.
# Use the pinned host target's core/alloc with PIC and no system libraries.
rustc --edition=2021 --crate-type staticlib --target x86_64-unknown-linux-gnu -C panic=abort -C opt-level=2 -C relocation-model=pic -C code-model=small -C no-redzone=yes -o target/hi5-fixture/libhi5script-worker.a fixtures/hi5script-worker.rs
ld.lld -static --gc-sections -z max-page-size=4096 -T fixtures/browser-worker.ld -o target/hi5-fixture/browser-worker.elf target/hi5-fixture/browser-worker.o target/hi5-fixture/browser-libc.o target/hi5-fixture/libhi5script-worker.a
python3 scripts/browser_worker_check.py target/hi5-fixture/browser-worker.elf
# Compile pinned guest candidate independently in the image build job.
python3 scripts/native_quickjs_host.py
/usr/bin/python3 scripts/prepare7zip.py
/usr/bin/python3 scripts/prepare_gui.py
# Independently assembled native PE32/Win32 ABI fixture (not a vendor program).
clang --target=i686-pc-windows-msvc -c fixtures/pe32-runtime.s -o target/hi5-fixture/pe32-runtime.obj
lld-link /lib /def:fixtures/kernel32-x86.def /machine:x86 /out:target/hi5-fixture/kernel32-x86.lib
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-runtime.exe target/hi5-fixture/pe32-runtime.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -c fixtures/pe32-dll.s -o target/hi5-fixture/pe32-dll.obj
lld-link /dll /noentry /nodefaultlib /dynamicbase /base:0x10000000 /machine:x86 /safeseh:no /timestamp:0 '/export:Hi5Add@4=_Hi5Add@4' '/export:Hi5Ordinal@0=_Hi5Ordinal@0,@7,NONAME' /out:target/hi5-fixture/h5x86.dll /implib:target/hi5-fixture/h5x86.lib target/hi5-fixture/pe32-dll.obj
clang --target=i686-pc-windows-msvc -c fixtures/pe32-modules.s -o target/hi5-fixture/pe32-modules.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-modules.exe target/hi5-fixture/pe32-modules.obj target/hi5-fixture/kernel32-x86.lib target/hi5-fixture/h5x86.lib
lld-link /lib /def:fixtures/msi-x86.def /machine:x86 /out:target/hi5-fixture/msi-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-msi-action.c -o target/hi5-fixture/pe32-msi-action.obj
lld-link /dll /noentry /nodefaultlib /dynamicbase /base:0x10000000 /machine:x86 /safeseh:no /timestamp:0 '/export:Hi5Action=_Hi5Action@4' /out:target/hi5-fixture/pe32-msi-action.dll target/hi5-fixture/pe32-msi-action.obj target/hi5-fixture/kernel32-x86.lib target/hi5-fixture/msi-x86.lib
python3 scripts/pe32_msi_fixture.py target/hi5-fixture/pe32-msi-action.dll
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-installer-startup.c -o target/hi5-fixture/pe32-installer-startup.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-installer-startup.exe target/hi5-fixture/pe32-installer-startup.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-fls.c -o target/hi5-fixture/pe32-fls.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-fls.exe target/hi5-fixture/pe32-fls.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-critical.c -o target/hi5-fixture/pe32-critical.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-critical.exe target/hi5-fixture/pe32-critical.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-startup.c -o target/hi5-fixture/pe32-startup.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-startup.exe target/hi5-fixture/pe32-startup.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-sync.c -o target/hi5-fixture/pe32-sync.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-sync.exe target/hi5-fixture/pe32-sync.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-process.c -o target/hi5-fixture/pe32-process.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-process.exe target/hi5-fixture/pe32-process.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -DWIDE_TEST -c fixtures/pe32-process.c -o target/hi5-fixture/pe32-process-wide.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-process-wide.exe target/hi5-fixture/pe32-process-wide.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-threads.c -o target/hi5-fixture/pe32-threads.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-threads.exe target/hi5-fixture/pe32-threads.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -DGUARD_TEST -c fixtures/pe32-threads.c -o target/hi5-fixture/pe32-threads-guard.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-threads-guard.exe target/hi5-fixture/pe32-threads-guard.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-io.c -o target/hi5-fixture/pe32-io.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-io.exe target/hi5-fixture/pe32-io.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -c fixtures/pe32-sparse-disk.s -o target/hi5-fixture/pe32-sparse-disk.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-sparse-disk.exe target/hi5-fixture/pe32-sparse-disk.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-sparse-vm.c -o target/hi5-fixture/pe32-sparse-vm.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-sparse-vm.exe target/hi5-fixture/pe32-sparse-vm.obj target/hi5-fixture/kernel32-x86.lib
clang --target=i686-pc-windows-msvc -c fixtures/pe32-sparse.s -o target/hi5-fixture/pe32-sparse.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-sparse.exe target/hi5-fixture/pe32-sparse.obj target/hi5-fixture/kernel32-x86.lib
for mode in write read; do
    flags=(); if [ "$mode" = read ]; then flags+=(-DREAD_ONLY); fi
    clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 "${flags[@]}" -c fixtures/pe32-persist.c -o "target/hi5-fixture/pe32-persist-$mode.obj"
    lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 "/out:target/hi5-fixture/pe32-persist-$mode.exe" "target/hi5-fixture/pe32-persist-$mode.obj" target/hi5-fixture/kernel32-x86.lib
done
clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -c fixtures/pe32-native-file.c -o target/hi5-fixture/pe32-native-file.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 /out:target/hi5-fixture/pe32-native-file.exe target/hi5-fixture/pe32-native-file.obj target/hi5-fixture/kernel32-x86.lib
lld-link /lib /def:fixtures/advapi32-x86.def /machine:x86 /out:target/hi5-fixture/advapi32-x86.lib
lld-link /lib /def:fixtures/advapi32-x64.def /machine:x64 /out:target/hi5-fixture/advapi32-x64.lib
lld-link /lib /def:fixtures/registry-kernel64.def /machine:x64 /out:target/hi5-fixture/registry-kernel64.lib
for mode in write read; do
    flags=(); if [ "$mode" = write ]; then flags+=(-DH5_WRITE); fi
    clang --target=i686-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 "${flags[@]}" -c fixtures/registry-probe.c -o "target/hi5-fixture/registry32-$mode.obj"
    lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x400000 /machine:x86 /safeseh:no /timestamp:0 "/out:target/hi5-fixture/registry32-$mode.exe" "target/hi5-fixture/registry32-$mode.obj" target/hi5-fixture/kernel32-x86.lib target/hi5-fixture/advapi32-x86.lib
done
clang --target=x86_64-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 -DH5_WIDE -c fixtures/registry-probe.c -o target/hi5-fixture/registry64-read.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x140000000 /machine:x64 /timestamp:0 /out:target/hi5-fixture/registry64-read.exe target/hi5-fixture/registry64-read.obj target/hi5-fixture/registry-kernel64.lib target/hi5-fixture/advapi32-x64.lib
lld-link /lib /def:fixtures/exe21-kernel64.def /machine:x64 /out:target/hi5-fixture/exe21-kernel64.lib
for mode in write read; do
    flags=()
    if [ "$mode" = read ]; then flags+=(-DREAD_ONLY); fi
    clang --target=x86_64-pc-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -O1 "${flags[@]}" -c fixtures/exe21-persist.c -o "target/hi5-fixture/exe21-$mode.obj"
    lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /dynamicbase /base:0x140000000 /machine:x64 /timestamp:0 "/out:target/hi5-fixture/exe21-$mode.exe" "target/hi5-fixture/exe21-$mode.obj" target/hi5-fixture/exe21-kernel64.lib
done
python3 scripts/exe21_reloc_check.py target/hi5-fixture/exe21-write.exe target/hi5-fixture/exe21-read.exe
clang --target=x86_64-pc-windows-msvc -c fixtures/hello.s -o target/hi5-fixture/hello.obj
lld-link /lib /def:fixtures/kernel32.def /machine:x64 /out:target/hi5-fixture/kernel32.lib
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /fixed /base:0x100000000 /filealign:512 /timestamp:0 /out:target/hi5-fixture/hello.exe target/hi5-fixture/hello.obj target/hi5-fixture/kernel32.lib
clang --target=x86_64-pc-windows-msvc -c fixtures/runtime.s -o target/hi5-fixture/runtime.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /fixed /base:0x100000000 /filealign:512 /timestamp:0 /out:target/hi5-fixture/runtime.exe target/hi5-fixture/runtime.obj target/hi5-fixture/kernel32.lib
clang --target=x86_64-pc-windows-msvc -c fixtures/console.s -o target/hi5-fixture/console.obj
lld-link /entry:hi5_entry /subsystem:console /nodefaultlib /fixed /base:0x100000000 /filealign:512 /timestamp:0 /out:target/hi5-fixture/console.exe target/hi5-fixture/console.obj target/hi5-fixture/kernel32.lib
clang --target=x86_64-pc-windows-msvc -ffreestanding -fno-stack-protector -O1 -c fixtures/h5dll.c -o target/hi5-fixture/h5dll.obj
lld-link /dll /noentry /nodefaultlib /dynamicbase /base:0x180000000 /timestamp:0 /out:target/hi5-fixture/h5dll.dll /implib:target/hi5-fixture/h5dll.lib target/hi5-fixture/h5dll.obj
clang --target=x86_64-pc-windows-msvc -ffreestanding -fno-stack-protector -O1 -c fixtures/h5gui.c -o target/hi5-fixture/h5gui.obj
lld-link /lib /def:fixtures/user32-gui.def /machine:x64 /out:target/hi5-fixture/user32-gui.lib
lld-link /lib /def:fixtures/gdi32-gui.def /machine:x64 /out:target/hi5-fixture/gdi32-gui.lib
lld-link /entry:hi5_entry /subsystem:windows /nodefaultlib /dynamicbase /base:0x140000000 /timestamp:0 /out:target/hi5-fixture/h5gui.exe target/hi5-fixture/h5gui.obj target/hi5-fixture/h5dll.lib target/hi5-fixture/user32-gui.lib target/hi5-fixture/gdi32-gui.lib
/usr/bin/python3 scripts/prepare_tls.py
/usr/bin/python3 scripts/prepare_image.py
clang++ --target=x86_64-pc-windows-msvc -std=c++17 -ffreestanding -fno-builtin -fno-exceptions -fno-rtti -fno-stack-protector -mno-stack-arg-probe -O2 -c native/browser/web_text.cpp -o target/hi5-image/web_text.obj
lld-link /lib /machine:x64 /out:target/hi5-image/hi5webtext.lib target/hi5-image/web_text.obj
/usr/bin/python3 scripts/prepare_wasmi.py
/usr/bin/python3 scripts/prepare_js.py
RUSTFLAGS="-Lnative=$PWD/target/hi5-tls -Lnative=$PWD/target/hi5-image" cargo build --release --locked --target x86_64-unknown-uefi
mkdir -p dist
/usr/bin/python3 scripts/prepare_js.py --notices
rm -rf dist/hi5-js-notices
cp -r target/hi5-js/notices dist/hi5-js-notices
cp target/hi5-fixture/gui-package.json dist/7zip-gui-package.json
cp target/hi5-fixture/h5gui.exe dist/hi5-wingui.exe
cp target/hi5-fixture/h5dll.dll dist/hi5-test.dll
cp target/hi5-fixture/hello.exe dist/hi5-winhello.exe
cp target/hi5-fixture/runtime.exe dist/hi5-winruntime.exe
cp target/hi5-fixture/console.exe dist/hi5-winconsole.exe
cp target/x86_64-unknown-uefi/release/hi5kernel.efi dist/BASE.EFI
# Reject images exceeding the existing update/bootloader payload format before starting any VM.
base_bytes="$(stat -c %s dist/BASE.EFI)"
echo "BASE.EFI payload: $base_bytes bytes; maximum: $((32*1024*1024)) bytes"
# Report both on-disk and virtual section sizes to identify future static-data growth.
python3 - <<'PY'
import pathlib, struct
p=pathlib.Path("dist/BASE.EFI").read_bytes()
off=struct.unpack_from("<I",p,0x3c)[0]
assert p[off:off+4]==b"PE\0\0","Invalid EFI PE signature"
count=struct.unpack_from("<H",p,off+6)[0]
optional=struct.unpack_from("<H",p,off+20)[0]
for i in range(count):
    section=off+24+optional+40*i
    name=p[section:section+8].rstrip(b"\0").decode("ascii",errors="replace")
    virtual,_,raw,_=struct.unpack_from("<IIII",p,section+8)
    print(f"EFI section {name}: file={raw} virtual={virtual}")
PY
if (( base_bytes > 32*1024*1024 )); then
  echo "BASE.EFI exceeds the 32 MiB bootloader payload limit" >&2
  exit 1
fi
# Stable, small pre-boot selector; BASE.EFI remains the immutable recovery image.
H5_BASE_SIZE="$(stat -c %s dist/BASE.EFI)" H5_BASE_HASH="$(sha256sum dist/BASE.EFI | cut -d' ' -f1)" \
  rustc --edition=2021 --target x86_64-unknown-uefi -C panic=abort -C opt-level=2 src/update_loader.rs -o dist/BOOTX64.EFI
test "$(stat -c %s dist/BOOTX64.EFI)" -lt 1048576
rm -rf dist/7zip-notices
cp -r target/hi5-fixture/7zip-notices dist/7zip-notices
cp target/hi5-tls/bearssl-0.6/LICENSE.txt dist/BEARSSL-LICENSE.txt
cp target/hi5-image/STB-LICENSE.txt dist/STB-LICENSE.txt
cp target/hi5-image/WEBP-LICENSE.txt dist/WEBP-LICENSE.txt
# A removable UEFI FAT32 image, not a physical-machine installer or an ISO.
rm -f dist/hi5os-v0.3.4.img
truncate -s 64M dist/hi5os-v0.3.4.img
mkfs.vfat -F 32 -n HI5OS dist/hi5os-v0.3.4.img
mmd -i dist/hi5os-v0.3.4.img ::/EFI ::/EFI/BOOT
mcopy -i dist/hi5os-v0.3.4.img dist/BOOTX64.EFI ::/EFI/BOOT/BOOTX64.EFI
mcopy -i dist/hi5os-v0.3.4.img dist/BASE.EFI ::/EFI/BOOT/BASE.EFI
if [ -n "${HI5_NATIVE_EDITOR:-}" ]; then
    mcopy -i dist/hi5os-v0.3.4.img "$HI5_NATIVE_EDITOR" ::/EFI/BOOT/NPPX64.EXE
    mcopy -i dist/hi5os-v0.3.4.img target/hi5-fixture/native-editor-resources.pak ::/EFI/BOOT/NPPRES.PAK
fi
if [ -n "${HI5_CHROME_DIRECT_LAUNCHER:-}" ]; then
    mcopy -i dist/hi5os-v0.3.4.img "$HI5_CHROME_DIRECT_LAUNCHER" ::/EFI/BOOT/CHROMEX64.EXE
fi
if [ -n "${HI5_CHROME_DIRECT_ELF:-}" ]; then
    mcopy -i dist/hi5os-v0.3.4.img "$HI5_CHROME_DIRECT_ELF" ::/EFI/BOOT/CHROMELF.DLL
fi
if [ -n "${HI5_CHROME_ENTRY_PACK:-}" ]; then
    mcopy -i dist/hi5os-v0.3.4.img "$HI5_CHROME_ENTRY_PACK" ::/EFI/BOOT/CHROME.PAK
fi
mcopy -s -i dist/hi5os-v0.3.4.img dist/7zip-notices ::/7ZIP-NOTICES
mcopy -s -i dist/hi5os-v0.3.4.img dist/hi5-js-notices ::/HI5-JS-NOTICES
rm -f dist/hi5os-data-v1.img
python3 scripts/data_image.py dist/hi5os-data-v1.img
rm -f dist/hi5os-setup-data.img
python3 scripts/data_image.py dist/hi5os-setup-data.img --setup
(cd dist && sha256sum hi5-wingui.exe hi5-test.dll hi5-winhello.exe hi5-winruntime.exe hi5-winconsole.exe BOOTX64.EFI BASE.EFI hi5os-v0.3.4.img hi5os-data-v1.img hi5os-setup-data.img > SHA256SUMS)

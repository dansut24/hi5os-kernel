#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
for tool in cargo mkfs.vfat mmd mcopy clang lld-link curl; do command -v "$tool" >/dev/null || { echo "Missing $tool" >&2; exit 1; }; done
/usr/bin/python3 scripts/fontgen.py
/usr/bin/python3 scripts/shell_art.py
mkdir -p target/hi5-fixture
# Independently compiled native user-mode ABI fixture, not linked into kernel text.
clang --target=x86_64-unknown-none-elf -ffreestanding -fno-stack-protector -fpie -fvisibility=hidden -mno-red-zone -mcmodel=small -O2 -c fixtures/native-user.c -o target/hi5-fixture/native-user.o
ld.lld -static -z max-page-size=4096 -T fixtures/native-user.ld -o target/hi5-fixture/native-user.elf target/hi5-fixture/native-user.o
python3 scripts/native_elf_check.py target/hi5-fixture/native-user.elf
# Build once with the Linux target, then execute the identical ELF on Linux and Hi5OS.
clang --target=x86_64-unknown-linux-gnu -c fixtures/linux-abi.s -o target/hi5-fixture/linux-abi.o
ld.lld -static -z max-page-size=4096 -T fixtures/native-user.ld -o target/hi5-fixture/linux-abi.elf target/hi5-fixture/linux-abi.o
python3 - <<'PY'
import subprocess
p=subprocess.run(["target/hi5-fixture/linux-abi.elf"],capture_output=True,timeout=10)
assert (p.returncode,p.stdout,p.stderr)==(42,b"Hi5Linux ABI\n",b""), (p.returncode,p.stdout,p.stderr)
print("PASS: Linux host executed identical Linux syscall ELF")
PY
clang --target=x86_64-linux-gnu -c fixtures/hlr-shared.s -o target/hi5-fixture/hlr-shared.o
clang --target=x86_64-linux-gnu -c fixtures/hlr-pie.s -o target/hi5-fixture/hlr-pie.o
ld.lld -shared -z now -soname libhlr.so -o target/hi5-fixture/libhlr.so target/hi5-fixture/hlr-shared.o
ld.lld -pie -z now --dynamic-linker /lib64/ld-linux-x86-64.so.2 -Ltarget/hi5-fixture -o target/hi5-fixture/hlr-pie.elf target/hi5-fixture/hlr-pie.o -lhlr
python3 - <<'PY'
import os,subprocess
p=subprocess.run(["target/hi5-fixture/hlr-pie.elf"],env={**os.environ,"LD_LIBRARY_PATH":"target/hi5-fixture"},timeout=10)
assert p.returncode==42,p.returncode
print("PASS: Linux dynamic loader executed identical PIE and shared library")
PY
clang --target=x86_64-linux-gnu -c fixtures/hlr-memory.s -o target/hi5-fixture/hlr-memory.o
ld.lld -static -z max-page-size=4096 -T fixtures/native-user.ld -o target/hi5-fixture/hlr-memory.elf target/hi5-fixture/hlr-memory.o
python3 - <<'PY'
import subprocess
p=subprocess.run(["target/hi5-fixture/hlr-memory.elf"],timeout=10)
assert p.returncode==42,p.returncode
print("PASS: Linux mmap, mprotect, munmap, FS TLS and clone fixture")
PY
clang --target=x86_64-linux-gnu -c fixtures/hlr-services.s -o target/hi5-fixture/hlr-services.o
ld.lld -static -z max-page-size=4096 -T fixtures/native-user.ld -o target/hi5-fixture/hlr-services.elf target/hi5-fixture/hlr-services.o
python3 - <<'PY'
import subprocess
p=subprocess.run(["target/hi5-fixture/hlr-services.elf"],timeout=10)
assert p.returncode==42,p.returncode
print("PASS: Linux read-only ELF file, pread, fstat, clock and private futex fixture")
PY
# Use genuine distribution musl, not the restricted in-tree browser libc.
musl-gcc -static -nostartfiles -fPIE -fno-builtin -fstack-protector-strong -O2 \
  -Wl,-Ttext-segment=0x100000000,-z,max-page-size=4096,-z,noexecstack,-z,separate-code,--no-relax,-e,_start \
  fixtures/hlr-musl-start.s fixtures/hlr-musl.c -o target/hi5-fixture/hlr-musl.elf
readelf -W -l target/hi5-fixture/hlr-musl.elf
python3 - <<'PY'
import subprocess
p=subprocess.run(["target/hi5-fixture/hlr-musl.elf"],capture_output=True,timeout=10)
assert (p.returncode,p.stdout,p.stderr)==(42,b"Hi5OS genuine musl\n",b""),(p.returncode,p.stdout,p.stderr)
print("PASS: actual distribution musl startup, TLS, errno, libc mmap and random")
PY
# Genuine system glibc static PIE, using the distribution CRT and self-linker.
gcc -fPIE -fno-builtin -fstack-protector-strong -O2 -c fixtures/hlr-glibc.c -o target/hi5-fixture/hlr-glibc.o
gcc -static-pie -Wl,-z,relro,-z,now,-z,noexecstack target/hi5-fixture/hlr-glibc.o -o target/hi5-fixture/hlr-glibc.elf
readelf -W -l -d target/hi5-fixture/hlr-glibc.elf
python3 - <<'PY'
import subprocess
p=subprocess.run(["target/hi5-fixture/hlr-glibc.elf"],capture_output=True,timeout=10)
assert (p.returncode,p.stdout,p.stderr)==(42,b"Hi5OS genuine glibc\n",b""),(p.returncode,p.stdout,p.stderr)
print("PASS: real glibc static PIE startup, self-relocation, TLS and malloc")
PY
clang --target=x86_64-unknown-none-elf -ffreestanding -fno-stack-protector -fpie -fvisibility=hidden -mno-red-zone -mcmodel=small -O2 -c fixtures/browser-worker.c -o target/hi5-fixture/browser-worker.o
clang --target=x86_64-unknown-none-elf -ffreestanding -fno-builtin -fno-stack-protector -fpie -fvisibility=hidden -mno-red-zone -mcmodel=small -O2 -c native/browser/libc.c -o target/hi5-fixture/browser-libc.o
# Compile the same no_std Rust interpreter into the protected user-mode ELF.
# Use the pinned host target's core/alloc with PIC and no system libraries.
rustc --edition=2021 --crate-type staticlib --target x86_64-unknown-linux-gnu -C panic=abort -C opt-level=2 -C relocation-model=pic -C code-model=small -C no-redzone=yes -o target/hi5-fixture/libhi5script-worker.a fixtures/hi5script-worker.rs
clang++ --target=x86_64-unknown-none-elf -std=c++17 -ffreestanding -fno-exceptions -fno-rtti -fno-use-cxa-atexit -fno-stack-protector -fpie -fvisibility=hidden -mno-red-zone -mcmodel=small -O2 -c native/browser/cxx.cpp -o target/hi5-fixture/browser-cxx.o
ld.lld -static --gc-sections -z max-page-size=4096 -T fixtures/browser-worker.ld -o target/hi5-fixture/browser-worker.elf target/hi5-fixture/browser-worker.o target/hi5-fixture/browser-libc.o target/hi5-fixture/browser-cxx.o target/hi5-fixture/libhi5script-worker.a
python3 scripts/browser_worker_check.py target/hi5-fixture/browser-worker.elf
/usr/bin/python3 scripts/prepare7zip.py
/usr/bin/python3 scripts/prepare_gui.py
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
/usr/bin/python3 scripts/prepare_wasmi.py
/usr/bin/python3 scripts/prepare_js.py
RUSTFLAGS="-Lnative=$PWD/target/hi5-tls -Lnative=$PWD/target/hi5-image" cargo build --release --locked --target x86_64-unknown-uefi
mkdir -p dist
cp /usr/share/doc/musl/copyright dist/MUSL-LICENSE.txt
mkdir -p dist/hi5-glibc-notices
cp /usr/share/doc/libc6/copyright dist/hi5-glibc-notices/COPYRIGHT.txt
cp fixtures/hlr-glibc.c target/hi5-fixture/hlr-glibc.o dist/hi5-glibc-notices/
dpkg-query -W libc6 libc6-dev gcc > dist/hi5-glibc-notices/toolchain-versions.txt
printf '%s\n' 'Relink with matching GNU libc development package: gcc -static-pie -Wl,-z,relro,-z,now,-z,noexecstack hlr-glibc.o -o hlr-glibc.elf' 'Experimental CI fixture only; no production redistribution clearance.' > dist/hi5-glibc-notices/RELINK.txt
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
if (( $(stat -c %s dist/BASE.EFI) > 32*1024*1024 )); then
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
# A removable UEFI FAT32 image, not a physical-machine installer or an ISO.
rm -f dist/hi5os-v0.3.4.img
truncate -s 64M dist/hi5os-v0.3.4.img
mkfs.vfat -F 32 -n HI5OS dist/hi5os-v0.3.4.img
mmd -i dist/hi5os-v0.3.4.img ::/EFI ::/EFI/BOOT
mcopy -i dist/hi5os-v0.3.4.img dist/BOOTX64.EFI ::/EFI/BOOT/BOOTX64.EFI
mcopy -i dist/hi5os-v0.3.4.img dist/BASE.EFI ::/EFI/BOOT/BASE.EFI
mcopy -s -i dist/hi5os-v0.3.4.img dist/7zip-notices ::/7ZIP-NOTICES
mcopy -s -i dist/hi5os-v0.3.4.img dist/hi5-js-notices ::/HI5-JS-NOTICES
mcopy -i dist/hi5os-v0.3.4.img dist/MUSL-LICENSE.txt ::/MUSL-LICENSE.txt
mcopy -s -i dist/hi5os-v0.3.4.img dist/hi5-glibc-notices ::/GLIBC-NOTICES
rm -f dist/hi5os-data-v1.img
python3 scripts/data_image.py dist/hi5os-data-v1.img
rm -f dist/hi5os-setup-data.img
python3 scripts/data_image.py dist/hi5os-setup-data.img --setup
(cd dist && sha256sum hi5-wingui.exe hi5-test.dll hi5-winhello.exe hi5-winruntime.exe hi5-winconsole.exe BOOTX64.EFI BASE.EFI hi5os-v0.3.4.img hi5os-data-v1.img hi5os-setup-data.img > SHA256SUMS)

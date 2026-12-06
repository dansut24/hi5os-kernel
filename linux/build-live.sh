#!/usr/bin/env bash
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
src="$1"
out="$2"
mkdir -p "$out"
apt-get update
apt-get install -y --no-install-recommends live-build debootstrap debian-archive-keyring \
  ca-certificates xorriso squashfs-tools grub-pc-bin grub-efi-amd64-bin mtools dosfstools \
  gcc-mingw-w64-x86-64 wixl
mkdir -p /work
cd /work
lb config --mode debian --distribution trixie --architectures amd64 \
  --binary-images iso-hybrid --bootloaders "grub-pc grub-efi" \
  --debian-installer none --archive-areas "main non-free-firmware" \
  --apt-recommends true --apt-source-archives false --security true \
  --iso-volume "Hi5OS Linux Lab" --iso-application "Hi5OS Linux Lab" \
  --bootappend-live "boot=live components hostname=hi5os username=hi5os locales=en_GB.UTF-8 keyboard-layouts=gb console=tty0 console=ttyS0,115200n8"
mkdir -p config/package-lists config/includes.chroot config/hooks/live
cp "$src/linux/packages.list.chroot" config/package-lists/hi5os.list.chroot
cp -a "$src/linux/rootfs/." config/includes.chroot/
root=config/includes.chroot
install -d "$root/usr/local/share/hi5os/fixtures"
x86_64-w64-mingw32-gcc -Os -s "$src/linux/fixtures/exit.c" -o "$root/usr/local/share/hi5os/fixtures/probe.exe"
cp "$src/linux/fixtures/marker.txt" /work/marker.txt
cp "$src/linux/fixtures/probe.wxs" /work/probe.wxs
wixl -a x64 -o "$root/usr/local/share/hi5os/fixtures/probe.msi" /work/probe.wxs
install -m 0755 "$src/linux/configure.hook.chroot" config/hooks/live/0900-hi5os.hook.chroot
lb build
iso="$(find . -maxdepth 1 -name '*.iso' -type f -print -quit)"
test -n "$iso"
cp "$iso" "$out/Hi5OS-Linux-Lab-amd64.iso"
find . -maxdepth 1 -name '*.packages' -exec cp {} "$out/" \;
(cd "$out" && sha256sum Hi5OS-Linux-Lab-amd64.iso > SHA256SUMS)

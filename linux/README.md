# Hi5OS Linux Lab — first separate prototype

This branch starts from qualified custom-kernel Build 283, and does not change the custom kernel or the WPE branch. It builds a Debian 13 amd64 live ISO using live-build. The prototype uses Xfce/LightDM (not the final proprietary Hi5Desktop), a small branded Hi5Browser GTK application embedding real WebKitGTK 4.1 (not the WPE port), and Debian Wine 64-bit. No Chromium. The engine version comes from the Debian package repository, not the prior WPE 2.55 bundle.

## Build and qualification

The independent GitHub Actions workflow builds an ISO with BIOS and UEFI bootloaders. QEMU UEFI qualification requires actual guest execution of a WebKit local CSS Grid, JavaScript Promise and Canvas test, a separately compiled x64 Windows PE executable returning 42, and a genuine MSI installing a checked file. Guest internet access is restricted during automated qualification. ISO artifact is published only if these gates pass; a green result is not a public-site compatibility claim.

## Manual test

Create a **new** x86-64 VMware or UTM emulated VM; do not overwrite the existing Hi5OS VM. Use 4 GiB RAM, 2 vCPUs, UEFI, NAT, attach the ISO as bootable CD/DVD. Boot the live session. The browser opens automatically and runs the local test before opening Google. Test Google homepage/search/advanced search/images, BBC homepage/article, scroll, type, tabs, downloads and TLS. For Windows compatibility, download the official 64-bit 7-Zip EXE and MSI from https://www.7-zip.org/download.html, use Hi5Installer (or Open With), and test installation, actual 7zFM.exe launch, archive creation, extraction and uninstall. The built-in PE/MSI fixtures are not 7-Zip. Use trusted files only. Wine is not a sandbox; the user confirmation is not containment. The test Wine prefix is separate from the manual one.

The first prototype is live-only: changes are lost at reboot, no disk installation or production security hardening. 32-bit Wine, production installer, persistent data, full desktop and Office ports, app isolation, updates/signing, Hi5Central integration and production licensing/source distribution are outstanding. Do not distribute this as a production release. The custom kernel remains separately available.

## CI scope

Only the linux branch uses this new workflow; the existing custom-kernel CI branch filters are unchanged. The workflow is a new experimental path, not a replacement for the qualified Build 283 image.

## Linux Build 2 correction
Build 1 booted Debian 13 kernel 6.12 and reached the desktop-session Wine initialization. Guest logs show a supervisor read fault in user-mode IRET during wineboot.exe/start.exe on QEMU 8.2 TCG, consistent with the upstream QEMU IRET/SMAP fix (0bd385e7e3c33e987d7a8879918be6df7b111ac4). Run qualification on Debian 13's newer QEMU (minimum 9.1) with the same guest CPU features enabled, not a guest mitigation bypass. Record emulator version and screenshots on failures, emit independent markers immediately, and suppress optional Wine Mono/Gecko downloads only for the isolated offline fixture prefix. Actual public websites, official 7-Zip and UTM SE still require manual tests; older UTM QEMU versions may exhibit the same issue.

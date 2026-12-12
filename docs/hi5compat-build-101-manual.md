# Hi5Compat Build 101 — manual keyboard preview (experimental)

Build 100 remains the import-complete baseline (633/633). Build 101 adds an explicitly opted-in
laboratory session after the genuine Notepad++ editing fixture. The initial document contains
`h5c`. The VM's keyboard sends ordinary Win32 messages to the actual focused guest window.
F12 returns to normal boot; the preview has a five-minute wall-clock limit and a separate
finite CPL3 watchdog. This is not a general desktop application launcher, a persistent file-save
qualification, or a mouse/menu parity claim.

## Local package preparation

On the Linux build host with the same tools used in CI (Rust, mtools, QEMU, 7-Zip, etc.):

```bash
curl --fail --location --proto '=https' --proto-redir '=https' \
  https://github.com/notepad-plus-plus/notepad-plus-plus/releases/download/v8.9.9.1/npp.8.9.9.1.portable.minimalist.x64.7z -o /tmp/npp-101.7z
echo '3a3afa949ff6a78dbcc3c52eeec71d97579a6ecc5876363ef5d8ef94a7f100e6  /tmp/npp-101.7z' | sha256sum -c -
7z x -y -o/tmp/npp-101 /tmp/npp-101.7z
HI5_NATIVE_EDITOR="$(find /tmp/npp-101 -type f -iname 'notepad++.exe' -print -quit)" bash scripts/build.sh
python3 scripts/notepadpp_manual_preview.py --package dist/manual-101
```

The output includes raw, QCOW2 and VMDK candidate images plus SHA256SUMS. The original
CI image is unchanged. UTM and VMware should be configured for x86-64 UEFI, Secure Boot off,
512 MiB or more RAM (2 GiB recommended), and the candidate boot disk. The raw disk uses
removable FAT32 layout, so target-hypervisor boot support must be tested; QEMU USB boot is
the automated reference. Do not distribute these local images containing the staged vendor
binary and resource pack. CI publishes only diagnostics, not the vendor media.

## Qualification

Normal CI still requires all 633 imports and all previous regression checks.
A separate boot of the marker-enabled image uses actual QMP keyboard events: type x in the
editor after the automatic three-character editing check, require application-reported length
4, capture real before/after framebuffers, then send F12 and require clean contained return.
Mouse interaction, exact Windows layout, native menus/dialogs, persistent file I/O and
UTM/VMware manual testing remain unqualified.

## Build 102 extension

The same local packaging command and opt-in marker now also route emulated PS/2 and supported VMware absolute pointer motion, left and right button events to the actual visible guest window, respecting ancestor clipping, sibling z-order, tab page exclusions and capture. A pointer is drawn at the actual preview position. The independent QEMU test first uses Home, moves and clicks the pointer in the real Scintilla text area, and requires the application-reported caret position to move from 1 to 5. Mouse menus, drag selection, resize and dialog behavior still need dedicated qualification. The existing package filenames are retained for compatibility.

## Build 103 extension

The preview presents the real window caption, uses measured menu text widths, repaints actual tab controls, and draws their assigned image-list icons with transparency and text spacing. The preview and pointer share one geometry transform. CI checks the complete client fits the reference framebuffer, all top-level menu entries are presented, the genuine caption and tabs render, and 32 toolbar icons and six status panes are retained. These checks do not establish pixel-perfect Windows parity, interactive nonclient buttons, menu activation or resizing.

## Build 104 extension

The live preview opens the actual attached top-level menu on pointer release. The popup uses the application's resource labels, enabled state, check state and command IDs, and dispatches supported first-level text commands through the real guest WM_COMMAND queue. CI opens File, captures the popup, verifies Escape cancels, then clicks New and requires a fresh empty document and real caption. The preview does not yet implement cascading submenus, owner-draw items, menu notifications, keyboard navigation or modal file dialogs. Non-ASCII menu codepoints are logged to diagnose unsupported glyphs without substituting invented menu labels.

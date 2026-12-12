# Hi5Compat EXE01 — copied Windows executable laboratory

Independent branch from Notepad++ 103a. No PuTTY executable is baked into the OS.
First admitted application: PuTTY 0.85 standalone x86-64, official SHA-256
`d01fdb5aae8f112526040a39b0bfb9e27d813003178645e65f8d1cfdb2a26c87`.
Download from https://www.chiark.greenend.org.uk/~sgtatham/putty/releases/0.85.html
and select the standalone 64-bit x86 putty.exe, not the MSI or ARM binary.

## EXE01b media

Download `Hi5OS-Copied-EXE01b-Transfer-Media` from the EXE01b Actions run. It contains the verified 64 MiB FAT32 PuTTY drive (raw, QCOW2 and VMDK), separate blank 4 GiB expanded Hi5FS drives (QCOW2 and VMDK), publisher licence and media hashes. Use only one format of each drive. For UTM use QCOW2, for VMware use VMDK; attach as SATA. Download the boot image separately from the qualified `Hi5OS-Copied-EXE01b-Lab` artifact. The VM uses a disposable copy of the transfer image as writable SATA backing (required by QEMU ide-hd); the Hi5OS transfer reader itself is read-only. The test compares the entire copy and published image with their original hashes after shutdown. Media is published independently of guest qualification; media availability alone does not qualify execution.

## Manual lab sequence

Use a disposable x86-64 UEFI VM (network disabled) and a separate empty expanded
Hi5FS data disk. The legacy 256 KiB file limit cannot hold PuTTY. The supplied expanded drive is preferred. Alternatively create the
sparse expanded disk on a build host with:

```sh
python3 scripts/data_image.py hi5os-data-expanded.img --large
```

Attach it as SATA, and attach a separate FAT32 SATA transfer disk labelled
HI5TRANSFER with PUTTY.EXE at its root. Boot the candidate OS, open Files (F2),
switch to Hi5FS (Ctrl+H), initialise ONLY a blank data disk, then enter:

```text
cd documents
getmedia putty.exe; putty.exe
runexe putty.exe
```

Alternatively select and Open the file, then type runexe. Open alone never
executes code. The loader checks the stored file CRC, publisher SHA-256,
PE32+ geometry, relocations and IAT; it enters the original program in CPL3
and returns a diagnostic. No automatic network connection, persistent guest
writes or live GUI integration is claimed. A fault/missing import is an
expected development outcome, not a successful PuTTY launch. The first
version uses the existing single-threaded bounded runtime and supports only
this explicitly pinned binary. Do not use production data or untrusted EXEs.

CI builds Hi5OS without PuTTY, obtains the verified binary separately, copies
it into Hi5FS using actual emulated keyboard input, and requires genuine
entry plus a contained return. Its screenshot is the explorer report, not
a PuTTY GUI. Existing Notepad++ development stays on its own branch.

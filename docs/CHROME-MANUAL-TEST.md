# Hi5OS 10.6g.12 — isolated Chrome installation attempt

This is a **manual compatibility test**, not a completed MSI installer or general
Windows application installer. Use a disposable VM and a new private data disk.
The installer payload is the exact hash-pinned original Google executable from
the official offline MSI. The boot media does not contain Google files.

## VM

- x86-64 UEFI, Q35 where available, 2 GiB RAM minimum for this full-source test.
  A 4 GiB VM may work if the sparse address aperture is available.
- CPU model qemu64 with RDRAND enabled (QEMU: -cpu qemu64,+rdrand), or a CPU
  exposing RDSEED/RDRAND. Hardware-backed entropy is required. No weak fallback.
- Boot: hi5os-manual.img (raw UEFI FAT32, USB/removable), or the supplied VMDK.
- Data: blank 4 GiB Hi5FS disk on SATA/AHCI, not USB. Use the supplied sparse
  QCOW2 or VMDK; alternatively run python3 data_image.py hi5os-data.img --large.
- Transfer: 512 MiB SATA FAT32 volume labelled HI5TRANSFER, with the official
  Google MSI as CHROME.MSI in its root. See prepare-chrome-media.sh.
- No network necessary for the test. Keep this isolated from production data.

## Test sequence in Hi5Explorer

Open Hi5Explorer (F2; Ctrl+H opens native Hi5FS), then use its command field:

1. init (only on a disposable blank data disk; use mount for an existing workspace)
2. getmedia chrome.msi; documents/chrome.msi
3. wininit chrome
4. msiplan chrome; documents/chrome.msi
5. msiprepare chrome; documents/chrome.msi
6. chromeinstall

For a previously staged 10.6g.9.1, 10.6g.10 or 10.6g.11 workspace, preserve the data disk, replace only
the boot image, then use `mount` and `chromeinstall`. Do not initialise or
re-import the existing workspace. The exact original installer hash is unchanged.

The last command verifies the staged original executable against the approved
digest, creates an exact private C:\Installer.exe, launches its genuine code
with scoped filesystem/registry adapters, and remounts the volume. The command
can take substantial time for large disk I/O. Do not interrupt or restart
while staging. Do not treat a successful stage as a successful install.

Read the result in the file preview or open:
wincompat/chrome/installer-attempt.txt

After reboot use mount and open the report again. Report screenshots and any
serial log lines beginning CHROME_, especially RAW_STATUS, FIRST_IMPORT,
DYNAMIC_BLOCK_API, NATIVE_FAULT_RVA, PRNG_BYTES and FILE/REGISTRY_API_RETURN.

The guest can make limited persistent writes only in its private drive-c.
The retained diagnostic hive is separate from the installed product registry.
The bounded SRW runtime supports static/dynamic initialisation, shared and exclusive ownership and cooperative waiter handoff. Inline manipulation of Windows' internal SRW word, cross-process locks and condition-variable waits are not supported.
No MSI transaction, rollback/commit, arbitrary DLLs, Windows callback cleanup,
or browser launch is claimed. An installer stop is expected until remaining
dependencies are implemented. Never run this build against a real data disk.

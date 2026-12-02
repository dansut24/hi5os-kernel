# Workspace layout, zoom and file interchange
Baseline: Build 193, CI green and 17/17 manual passes. Branch dev/office-workspace-layout includes unqualified decimal/CSV candidate from 3fd2f411b5c85d2f8612fc56227cddac857d477e.

## Workspace
Office applications default to a centred 75% width / 80% available desktop height, subject to compact size bounds. Other apps use the same policy at logical widths >=1600. Existing open-window restore geometry is retained when switching/minimising/maximising; resolution or display-scale changes reflow to defaults (custom per-resolution geometry persistence is not implemented). Required geometry model test includes 1920x1080 desktop with reserved dock. Shared basic raster/vector icon toolbar controls for Word, Sheet, Slides, PDF; format names remain visible at compact sizes. Full multi-tab Office ribbon and font/paragraph groups remain a later UI milestone.

Document view zoom (50,75,100,125,150,175,200%) is separate per editor during the current session, minus/plus/reset in bottom-right, Ctrl+-/Ctrl+=/Ctrl+0. Word scales glyphs and row layout/hit testing; Sheet scales cells and text with selection-aware visible grid; Slides and PDF scale the displayed text layout in their fixed fitted canvas. No PDF page pan/true geometric page zoom or zoom persistence yet. Zoom does not alter file content/export. Required guest keyboard tests and manual pointer/layout acceptance.

## Images
Next: reusable bounded PNG/JPEG/BMP decoding, safe image picker from local files, embedded content and versioned native formats, crop/resize/position, exact exports into OOXML media relationships and PDF image objects, resource limits and independent round trips. Then SVG/TIFF and advanced image editing. No image insertion in this candidate.

## Offline transfer (not USB support)
Official UTM documentation: https://docs.getutm.app/guest-support/sharing/usb/ and https://docs.getutm.app/settings-qemu/drive/drive/. UTM SE on iOS does not pass through physical USB devices. Emulated USB disk images are a separate mechanism. Current Hi5OS disk driver is intentionally recognised VM AHCI data/update disks only; no generic USB/xHCI storage or FAT implementation yet.

Interim host utility (requires Rust on desktop): compile `rustc --edition=2021 -O scripts/hi5fs_exchange.rs -o hi5fs-exchange`. Shut down VM, back up data image. Export the actual persistent data disk (not the OS image or fresh setup image); if QCOW2, convert a copied image using qemu-img convert -O raw. Tool accepts only recognised ordinary raw 16 MiB Hi5OS image, checks catalogue and data CRCs using same Rust Fs module. Commands:
- `hi5fs-exchange list data-copy.img`
- `hi5fs-exchange extract data-copy.img /Users/Local/Documents/deck.pptx deck.pptx`
- `hi5fs-exchange import data-copy.img test.xlsx /Users/Local/Documents/test.xlsx new-data.img`
Use actual guest username and path from list; import target directory must already exist, duplicate names rejected. Output files must not already exist. Never replace the original. Attach new-data.img as data disk only after backup; test in separate VM copy. Original and all non-Hi5FS sectors unchanged. Limited 256 KiB per file, current small filesystem and support for imported file types. Host utility can move arbitrary bytes, but Hi5Office currently opens only own canonical OOXML exports; foreign Excel/Word/PowerPoint/PDF may be rejected. Data images contain local private data; keep offline, don't upload production/customer data. Self-test added to existing required Hi5FS host qualification. No direct iPhone file sharing or hot plug provided.

## Real removable-media roadmap
1. Independent safe block device abstraction, capacity/partition detection, read-only FAT32/exFAT qualification (FAT32 first), separate removable volume identity, no auto-format.
2. xHCI enumeration, USB mass storage Bulk-Only Transport/SCSI read/capacity, simulated storage QEMU/UTM, safe detach/error handling.
3. FAT32 write, copy and flush/eject, import/export via Explorer and Office picker; hotplug, corruption/replug tests. Use disposable virtual media.
4. VMware/physical USB storage qualification, NTFS/exFAT later, no writes to unrecognised system disks. Alternative UTM folder sharing needs supported VirtFS or SPICE WebDAV guest services. Network file exchange can be implemented independently.
5. Independent real Office fixtures, modern compressed OOXML/XML parsing and external rendering/round-trip tests. No claim of full third-party format compatibility until tests pass.
No production changes. CI qualification pending.

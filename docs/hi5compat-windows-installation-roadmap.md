# Agreed Hi5Compat Windows application lifecycle roadmap

Approved 2026-12-13. Keep this milestone order; suffix builds may be used to fix failures or qualify incremental changes. Green CI is necessary but not equivalent to full manual application qualification.

| Build | Objective | Acceptance gate |
|---|---|---|
| EXE15B–17 | Complete PuTTY functionality | Category switching, remaining controls, dialogs, manual testing and genuine SSH connection. |
| EXE18 | Complete remaining shared imports | Implement and qualify the remaining 24 PuTTY imports (324/348 bound at EXE15). No fake success stubs; explicit bounded semantics and tests. |
| EXE19 | Hi5Browser download manager | Direct HTTPS binary downloads into Hi5FS Downloads, progress, cancellation, integrity, safe filenames and failure cleanup; retain proprietary browser. |
| EXE20 | Hi5Explorer executable launching | Double-click EXEs, validate PE architecture, request execution approval; preserve containment; no runexe command required. |
| EXE21 | Persistent Windows filesystem | Virtual C: drive, Program Files, AppData, Temp and persistent registry, scoped to authorized guest paths and transactional writes. |
| EXE22 | Genuine 7-Zip installer | Execute original installer and interact with actual Windows controls; qualify its imports and filesystem/registry effects. |
| EXE23 | Installed application lifecycle | Launch installed 7-Zip, register shortcuts, persist settings and uninstall using genuine application lifecycle. |
| EXE24 | Full manual installation test | Download via typed URL in Hi5Browser, double-click from Downloads, install, launch, create and extract archive, uninstall inside Hi5OS without commands or transfer media. |

## Current checkpoint
EXE15 green. EXE15B compiled and all prior interaction regressions passed. Both category-selection callbacks returned: first switch removed 23 HWNDs and added 21; return removed 21 and added 23. Close released the guest, but shell returned home and test typed runexe without focused Explorer; no second launch occurred. EXE15C restores the actual parked non-minimized Explorer after copied-app close and waits for the explicit native focus marker before relaunch; all previous checks retained. Await CI.

## Scope
No Chromium or server-rendered application substitute. No app-specific simulated setup. Genuine EXE installation and application execution with isolation and explicit user approval. Full manual test before treating a milestone as complete. EXE19–24 need not fit exactly one build each.

## Agreed 7-Zip installer download

- Manual URL to type in Hi5Browser: `https://tinyurl.com/455jy6x2`
- Verified redirect on 2026-12-13: `https://github.com/ip7z/7zip/releases/download/26.06/7z2606-x64.exe`
- Target: 7-Zip 26.06 full Windows x64 EXE installer (not portable, not MSI).
- EXE19/24 must support this HTTPS redirect chain, use the final installer filename in Hi5FS Downloads, and keep the normal download and executable approval checks. The short URL is a manual test convenience, not a trusted executable identity or an allowlist bypass.

## EXE15D correction

EXE15C compiled and the runtime proved both category switches, two genuine launches from the same Hi5FS file, two guest releases, and Explorer restoration in Documents after each close. The only observed failing assertion was the final transfer integrity comparison. In scripts/copied_exe_guest.py, the original transfer SHA-256 bytes had been overwritten by the integer original category handle. EXE15D separates transfer_digest_before/after and original_category and prints both actual full-disk digests. No test is removed or relaxed; the published original image digest check remains. No Rust code change. Disk integrity is not yet qualified by EXE15C because its comparison was invalid. CI pending.

EXE15D fully green: transfer SHA-256 matched, category switching and relaunch qualified. EXE16 starts list/dropdown selection and retains all prior tests.

EXE16 fully green: genuine list and dropdown selection, callbacks, relaunch and transfer digest passed. EXE16B adds actual modal dialog suspension and About/Close qualification. Pending CI.

EXE16B green and user manual UTM confirmed genuine launch, interactive controls, dropdowns, categories and About dialog. Visual test found rough text, tiny fixed client on resize and HD. EXE16C addresses client sizing and higher-resolution common-control rendering; CI and manual visual retest pending, then EXE17 SSH.

EXE16D user correction: respect actual guest window styles, fixed dialogs do not maximize/resize; use native logical geometry and retain high resolution control raster. New tests reject forbidden shell actions and qualify modal refit. Pending CI and manual visual check, then EXE17.

## Revised priority (user, 2026-12-13)
After EXE16E file picker qualification pause PuTTY. EXE17 SSH and remaining EXE18 imports deferred, implement shared imports as required by installation. Next EXE19–24 full 7-Zip download via Hi5Browser, double-click, genuine installer and installed app. EXE16D manual showed improved fixed frames and nested Licence, Browse and Terminal category stops. EXE16E targets Browse only; Terminal remains open. Persistent writes EXE21. No change to agreed full installer short URL.

## EXE16F correction
EXE16E compiled; real Logging Browse invoked GetSaveFileNameW (1013), native picker opened and cancellation returned to PuTTY, second picker opened. Grant marker timed out. Source inspection identified rejection of built-in Documents because formatted workspace directories have owner 0, while user-created files have owner 1. Replace folder owner check with bounded ancestry validation to HOME; retain explicit selection, file owner, size, parent and read-only restrictions. Add actual selected-file read verification via the compatibility filesystem (16 bytes compared to Hi5FS) and denial of write-open, plus explicit grant/picker failure diagnostics. No prior qualification removed. This tests the compatibility filesystem read path, not an application-initiated read. Runtime pending. Persistent writes still EXE21; EXE17–18 deferred; next EXE19 after green.

EXE16F green: 328/348, read/write denial and unchanged transfer. PuTTY paused. EXE19 native HTTPS download manager and direct 7-Zip VM test implemented; CI pending. EXE20–24 unchanged.

## EXE19B correction
EXE19 job 151005476422 (run 49090441491) compiled successfully, passed the existing copied-EXE regression and HTTP metadata self-test, booted the download VM and formatted Hi5FS v2. It timed out with no GUI_BROWSER_OPEN or BROWSER_BUSY_BEGIN following HI5FS_MOUNTED. The test sent numeric key 6 from the active Hi5FS Explorer; Ui::key routes numeric keys to fs_key while Explorer is active. Replace with global F8 (scan 0x42) and assert GUI_BROWSER_OPEN before typing URL, then BROWSER_BUSY_BEGIN before the download wait. Capture pre-navigation and failure screenshots. No kernel changes or qualification relaxation. Native HTTPS, redirects, actual public URL, exact installer SHA-256 and independent raw disk verification all remain required. CI pending.


## EXE19B verified; EXE20 candidate
EXE19B run 49092858518 green; independent raw disk SHA-256 9b697f65ecc2d9b0152f5ee96d72dde522a7827690349d9307935dacf40f42ec matched. EXE20 adds time-bounded same-file double-click, Open button routing, native confirmation with path and SHA-256, bounded native x64 PE plan validation and immutable approved bytes. Cancel never enters the compatibility guest. Existing pinned PuTTY runtime remains the only admitted application; genuine 7-Zip is validated and explicitly approved but remains gated until EXE21/22. No persistent Windows writes or installer simulation. First PuTTY launch now uses QEMU mouse double-click and approval; second legacy diagnostic launch and all interaction regressions retained. Download test retains exact raw-disk integrity and adds cancellation and approval checks for the genuine downloaded installer. CI pending. Remaining: invalid PE and slow click runtime qualification, persistent Windows filesystem and registry, actual installer execution.


## EXE20 green; EXE21A candidate
EXE20 run 49094174045 passed, including physical double-click, approval and previous genuine PuTTY regression. EXE21A attaches the existing bounded Hi5FS disk-backed Session to the shared x64 filesystem service, including create, read, write, seek, size, truncate, directory operations, metadata, close and real flush. A standalone native x64 PE fixture writes a sparse >2 MiB file through actual imports, then a new VM process verifies contents and write denial. Existing shared registry probes write and reopen the private hive across the same cold boot. Desktop catalogue ownership is transferred and remounted after the diagnostic. Persistent mode is deliberately not yet attached to the genuine copied EXE launcher. Copy/rename, enumeration, timestamps/attributes mutation, free-space reporting, installer transaction rollback and persistent registry attachment to that launcher remain unqualified; no simulated 7-Zip installation. CI pending.

## EXE21B correction (EXE21A failed)
EXE21A run 49095821347 / job 151022444777: Rust and fixture compilation, all previous PuTTY GUI tests and genuine 7-Zip download/approval passed. The new persistence VM reached namespace preparation but failed before native guest entry with "Missing relocation directory". Both small x64 fixtures were compiled as RIP-relative-only images, so /dynamicbase alone did not emit the DIR64 records required by relocate::map_at. Add a volatile, actually used pointer to the real payload filename in both read/write variants (same method as registry-probe.c). Add build-time independent inspection for a file-backed DIR64 relocation with an in-image preferred VA and valid target. Do not relax the PE loader, the persistent disk checks, prior regression tests, or reboot tests. Local clang/lld compilation and PE inspection verified one DIR64 relocation in each corrected fixture; full CI pending. User requests genuine download -> install -> launch end-to-end; this remains the acceptance target after persistent runtime and registry integration. No vendor installer execution or installed application claim in EXE21B.

## EXE21B green; EXE22A genuine installer entry candidate
EXE21B run 49096530903 passed native x64 disk-backed write/read, cold boot, private registry recovery and genuine PuTTY/download regressions. EXE22A admits only exact approved 7-Zip 26.06 x64 SHA-256 9b697f65ecc2d9b0152f5ee96d72dde522a7827690349d9307935dacf40f42ec from Downloads, compares source bytes to approved snapshot, mounts it read-only under C:\Hi5FS, sets its own process command line and module identity, and enters actual PE code with existing CPL3 loader. The prior PuTTY pin and regression path remain unchanged. The download script now checks real entry, API evidence, containment, exact downloaded bytes and captures genuine window or explicit contained startup stop. This is an entry diagnostic, not installation qualification: output writes and registry remain disposable, and a contained fault or exit is recorded as a startup blocker. Persistent installer transaction integration, real Install action, payload validation and installed application launch remain required. CI pending.

## EXE22B fixed-address image loader candidate
EXE22A run 49097405643 passed compilation and PuTTY regression. Download, exact approval and import inspection reached, but loader rejected absent relocation directory before entry. Upstream SFXSetup makefile defines MY_FIXED and Build.mak uses /FIXED. EXE22B retains strict relocation validation; only the exact pinned installer with no relocation records may load at its PE preferred base, either the existing direct aperture or unused guest-only shadow space at/above 5 GiB. All main-image address consumers use the selected base; shadow PTEs map separate backing with existing RX/RW/NX policy. High allocations exclude image range; supervisor identity mapping never overwritten. Release restores default base and discards shadow tables. Log preferred/load base and verify exact equality; abort immediately on guest loader error. The actual preferred address was not logged by EXE22A and could not be independently retrieved here; a low/reserved address remains rejected, not silently rebased. CI pending. MSVCRT startup and other missing imports remain outstanding, and this qualifies actual entry/contained blocker only, not installation.

## EXE22C reserved low image shadow candidate
EXE22B run 49098447401 / job 151030799938: PuTTY and download regressions passed; genuine 7-Zip reports preferred base 0x00400000 and relocation size zero, rejected by the reserved low-address gate. EXE22C reserves exactly 2 MiB of free conventional physical frames at 0x00400000 before heap/x86 reservation, excluding them from frame allocation/release. This is optional at boot; if unavailable or image exceeds 2 MiB, refuse launch. Under the foreground shadow CR3 only, clone the first supervisor identity directory, clear user bits on all inherited entries, replace its reserved 2 MiB slot with the explicitly validated PE PTE table, and preserve original kernel root. No kernel identity PDE is overwritten. All remaining low addresses retain supervisor-only permission; guest pages map only independently allocated image backing with RX/RW/NX. CI requires reserve, per-page verification, shadow activation, exact preferred base, actual entry, API/trap evidence and containment; independent persistent regression now runs before installer qualification. Still diagnostic startup, not completed installation. CRT imports and persistent transaction integration remain outstanding. Manual test only after CI succeeds and its actual startup evidence is known.

# Hi5OS Chrome Direct track

Separate from cumulative MSI installer work. Direct 01 starts from qualified 10.6g.18 (c06cd1ba427b475b4437f321089561a1d9557289); the 10.6g.19 MSI branch remains untouched.

## Objective
Execute the genuine x64 Chrome application independently of MSI completion, while preserving Hi5Browser as the default. This first workflow is a short extraction and native loader preflight, not a browser launch. It pins the same Google mini-installer bytes as the installer track, extracts B7/BN Chrome archive resources, validates archive members and checks CRCs, expands the full archive and inventories the actual application and DLLs. No vendor Windows code runs on the host; no vendor binaries or disk images are published.

The production PE64 classification/import and API name resolver bodies are compiled in a standalone host harness and compared to independent pefile output. Report separately recognized API names (not qualified browser behavior), missing imports, and rejected image layouts. A green result means extraction and launcher inventory only. Core DLL parser failures are recorded as blockers.

## Next gates
1. Direct 01: full genuine x64 payload and exact native launcher import inventory.
2. Direct 02: address observed PE64 layout limits, native file-backed page staging, relocations and dependent DLL binding.
3. Direct 03: hash-pinned isolated Hi5OS guest entry attempt; no fake success or disabled sandbox.
4. Subsequent: process/thread/TLS, dynamic loading, GUI and graphics, verified browser startup and security. Never claim install or browsing from host preflight alone.

MSI work continues on its own branches. Rebase or merge only qualified general Hi5Compat changes. No change to existing UTM configuration in Direct 01.


## Direct 02 — bounded PE64 file-backed staging

Direct 01b qualified genuine Chrome 159.0.8154.59 x64 extraction (264 files, 534672917 bytes), exact launcher inventory (368 entries, 102 existing names recognized), core DLL 321835008 virtual bytes rejected by prior 256 MiB classifier. Increase PE64 classification cap only to 512 MiB; retain PE32 cap and existing executable trial limits. Add reusable bounded read-at PE64 header and single-page staging module with checked file/image geometry, section overlap rejection, W^X and zero-fill. Host fixture compares exact launcher/core import inventories and independently verifies page permissions and hashes with <256 KiB total sampled file reads per image. This is native Rust staging preflight, not actual guest demand paging: hardware mappings, relocation patches, DLL dependency binding, initialization and guest execution remain next. No browser binaries published, no UTM changes.


## Direct 03 — native DIR64 relocation staging and local dependency inventory

Direct 02 qualified exact native PE64 imports for launcher/core (368/1318), 25/30 independently verified pages, 64768/75680 bytes read. Extend production read-at plan with bounded sorted DIR64 patches, overlap checks and per-page relocation overlays, including boundary-crossing words. Host harness verifies every patch digest and independently compares sampled relocated page bytes at an alternate base. Inventory actual app-local DLL exports (including ordinal and forwarder identity) separately; no runtime DLL binding, guest mappings or execution claimed. Next: guest page fault integration and actual DLL binding/initialization. Retain prior gates and vendor-free artifacts.


## Direct 04 — native file-backed local IAT binding

Direct 03 qualified 6574 launcher and 1007838 core DIR64 patches and 5/17 local import/export identities. Add bounded native file-backed export lookup, ordinal/name checks, executable target validation, IAT slot validation and nonoverlapping relocation/import patch merging. Real local DLL binding addresses are independently compared with the previous pefile export inventory and staged IAT bytes. Diagnostic base plan is nonoverlapping but is not yet installed into guest page tables. Forwarded/data exports and unresolved system APIs remain unsupported, and no guest code executes. Next gate is guest mapping and startup environment (the existing PE64 execution arena is only 2 MiB), then genuine Chrome entry attempt. No vendor media publication.


## Direct 05 — real large sparse PE64 guest qualification

Direct 04 qualified 22 genuine local IAT bindings. Extend existing user-mode PE64 trial with a separate high virtual aperture, two explicitly staged page tables and three file-backed physical pages. Boot fixture parses a synthetic PE64 with 304 MiB virtual data offset, executes ring-3 code across the gap, verifies NX, read-only write rejection, missing-page fault and restoration of PDEs. No vendor execution yet; this is the first guest mapping bridge from the file-backed Plan, not a demand pager or generic loader. Retain all prior genuine payload host tests and require 512 MiB/2 GiB real guest boot checks. Next: map genuine launcher pages, fault-driven staging, import trap dispatch and initial TEB/PEB/TLS; core DLL mapping after launcher containment passes.


## Direct 06 — genuine launcher entry attempt

Direct 05 synthetic CPL3 mapping qualified. Direct 06 transports only the hash-pinned x64 launcher separately on the CI ESP, verifies it before boot and in guest, stages relocated launcher pages into a separate three-PDE aperture with RX/RO/RW-NX permissions, and traps normal/delay imports without faking API responses. Log first actual native fault or unresolved import, require containment and PDE restoration. Eager ~5 MiB launcher backing, not demand paging or core DLL mapping. CI-only vendor-bearing image not published. No full DLL init, TLS, graphics or browser launch claimed. User requires genuine screenshots once Chrome GUI is achieved: capture original QMP framebuffer PNG/PPM at window, local page, public webpage and download, preserve matching serial logs and commit identity. Never substitute mockups or installer/desktop screenshots. UC Core Three qualified, defer other apps.


## Direct 06a — compile correction

Run 48794664081: genuine payload preflight passed; guest compilation failed E0308/E0277 because the usize page-table index was added to a u64 physical address. Convert index explicitly to u64 in PDE construction. Preserve every guest entry, image hash, permission, import trap, containment and cleanup gate. No guest execution evidence from failed Direct 06. 10.6g.24 qualified 664 genuine installer calls, zero terminal CPU exceptions, next InitOnceExecuteOnce. UC Core Three green. Genuine Chrome GUI screenshots remain required only when graphical execution actually succeeds.


## Direct 07 — first native x64 API dispatch

Direct 06a qualified genuine launcher entry in 512 MiB/2 GiB, 1212 mapped pages, 6574 relocations, 368 trapped imports. First GetSystemTimeAsFileTime. Bind only ten exact Kernel32 timing/process/thread exports to dedicated RX stubs. Require exact interrupt return RIP, valid guest stack and executable caller inside staged launcher; permit validated read/write to staged image, retain all other import traps. FILETIME from existing RTC/PIT clock, monotonic ticks/frequency, one diagnostic process/thread and pseudo-handles. Require actual GetSystemTimeAsFileTime completion and progression in both guests. No DLL attach, actual installed Chrome or UI yet. Unqualified until CI. Screenshots only once genuine GUI runs.


## Direct 08 — native x64 critical sections

Direct 07 qualified four actual x64 calls, eight bound import slots, 360 trapped, first InitializeCriticalSectionEx. Reuse existing native 40-byte RTL_CRITICAL_SECTION64 mirror and authoritative 128-entry table. Bind seven initialization/enter/try/leave/delete exports plus last-error and CPU feature queries. Validate writable span/alignment/overlap and restricted init flags, recursive single-thread ownership, reject invalid release or deletion while held. Add independent lock-model scratch test and require actual InitializeCriticalSectionEx completion in 512 MiB and 2 GiB guests. Single diagnostic thread only; no contention, blocking wait or general Chrome thread scheduling. No DLL initialization or GUI yet. Installer 10.6g.25 qualified 799 calls; next WINMM timeGetTime, 10.6g.26 submitted separately. Preserve screenshots requirement.


## Direct 09 — native x64 fiber and thread local storage

Direct 08 run 48799479947 qualified both jobs, five genuine x64 API completions, next KERNEL32.dll FlsAlloc. Add exact Kernel32 FLS and TLS allocate/free/get/set imports to the same validated CPL3 dispatch. Per diagnostic process, one thread/fiber, separate 128 FLS and 1088 TLS entries; opaque full-width values, allocation failure sentinel, invalid-index last error, zero initialization and reuse. Only null or staged executable-image callback addresses can be registered. Free requiring non-null callback invocation fails closed until guest callback re-entry exists; no callback execution, fiber switching, TLS expansion in TEB, concurrent thread/fiber support or full Chrome sandbox claim. Model fixture tests independent namespaces, pointer width, invalid callback/index, capacity exhaustion, reuse, null values, and fail-closed callback lifecycle. Reset on both probe boundaries. Preserve existing preflight, page protection, timing and critical section gates; require actual FlsAlloc completion and successful allocation at both 512 MiB and 2 GiB. No GUI or screenshots until genuine browser UI execution. Installer corrective 10.6g.26a remains independent. Qualification pending CI.


## Direct 10 consolidated — native VM, heap and startup process group

Direct 09 run 48810459960 passed both jobs, seven genuine x64 API calls including FlsAlloc and FlsSetValue; next VirtualProtect at both 512 MiB and 2 GiB. Installer 10.6g.26a run 48808025337 passed; next CreateThread, independent track.

Bind 17 additional exact Kernel32 exports (45 total approved names). Actual x64 page-table protection with TLB flush, validated old-protection output, no writable-executable or unrepresentable execute-only mappings. Private 16 MiB virtual arena with independent reservations, commit/decommit/release, query, zeroed backing, no access to kernel or host resources; separate bounded 16 MiB trial heap, heap allocation/reallocation/free/size, command line, self module handle, startup info, diagnostic CPU number. Model tests cover reserve/commit, noaccess/RO enforcement by validated access, W+X rejection, decommit/recommit zeroing and heap lifetime. Require genuine successful VirtualProtect return (not just API dispatch), existing seven-call progression, same security gates, and automatic actual QEMU framebuffer publication at both memory sizes; final capture also attempted on failure. A desktop framebuffer is evidence of VM state, not evidence of Chrome UI.

Consolidation covers the immediate VM/heap/startup group, not full Chrome core DLL execution, thread scheduling, sandbox, or GUI. The existing host-side local DLL binding preflight remains enabled, but does not execute chrome.dll in guest. Genuine launcher attempt still stops safely at unimplemented imports/faults; do not report working Chrome until a real browser window exists. No Chrome vendor bytes published. Qualification pending CI.


## Direct 11 — native loader namespace and companion DLL staging

Direct 10 consolidated run 48812994766 passed both jobs, 24 genuine x64 API calls, 16 critical sections, 35/368 bound imports, actual VirtualProtect success and GetProcessHeap. First unsupported KERNEL32.dll LoadLibraryExW at both 512 MiB and 2 GiB. Real framebuffer screenshots showed Hi5OS desktop, not a Chrome window.

Add eight approved x64 Kernel32 loader exports (53 names total), native facade module lookup, search-flag validation, reference lifetime, GetModuleHandleEx and dynamic resolution only of implemented facade exports or executable exports of the pinned launcher. Trace genuine DLL names/flags and dynamic requests. Unknown DLLs return the real module-not-found failure; no success for uninitialised vendor modules, arbitrary path search, API-set forwarding, or missing exports. Independent model fixture verifies references, invalid handles, absent exports and uninitialised chrome.dll rejection. Fixture calls are reset before genuine launcher execution. Qualification requires actual LoadLibraryExW dispatch and a real request; does not require successful load of an unimplemented module.

Separately transport original hash-pinned chrome_elf.dll (2,895,512 file bytes, 3,137,536 image bytes) in the private CI ESP, verify before and after firmware handoff, reconstruct its relocated page backing with exact native import/trap patches for 247 import slots, check five real launcher-facing exports, validate and report TLS directory pointers. Scratch backing is released; no guest DLL attach, TLS callbacks or successful DLL handle is claimed. Main chrome.dll is 321,835,008 virtual bytes with 1,318 imports; full guest demand-paged mapping and attach remain outstanding. Both VM launch attempts, containment and actual framebuffer capture retained. No vendor bytes published. CI qualification pending.


## Direct 12 — real companion attach attempt and native runtime contracts

Direct 11 run 48815618974 qualified 38 genuine launcher API completions, 41/368 bound slots, actual module requests api-ms-win-core-fibers-l1-1-2, kernelbase and bcryptprimitives.dll; each returned module-not-found. Native fault at launcher RVA 0x14ca accessing 0x104002000. Companion staging qualified 766 pages, 5,044 relocations, 247 import slots, five exports, 672-byte TLS template.

Add exact fiber contract forwarding to a restricted native KernelBase facade, independent module reference tracking, BCryptPrimitives ProcessPrng using the existing CPU entropy service (returns failure and clears output if entropy unavailable); no general DLL aliases or arbitrary export success. Extend model fixtures to validate module-specific export resolution, reference lifecycle, malformed random buffer and real entropy/failure semantics. 54 approved API names.

Initialize relocated PE64 static TLS template and index with guest TEB TLS vector, bound callback array and validate RX targets. Reuse the proven CPL3 aperture to attempt genuine companion TLS callbacks in order followed by DllMain if callbacks return. Guest wrapper uses Windows x64 process-attach ABI and exact controlled return trap. Report phase, callback count, DLL entry return or first import/native fault, then restore PDEs and wipe diagnostic pages. The companion attempt is isolated and not an attached module in the separate launcher session. No successful live DLL handle or local IAT binding is claimed. Launcher static TLS data is initialized; its callback execution remains deferred pending combined process loader. Capture actual instruction bytes and fault address if a native image fault recurs; prior fault causation not assumed. Require genuine successful native facade load progression, previous gates, companion attach attempt containment, static TLS marker and real screenshots in both VM sizes. Main 321.8 MB chrome.dll mapping/execution, combined attach, threads and GUI remain outstanding. No vendor binaries published. CI pending.


### Direct 12b corrective qualification

Direct 12a run 48817897170 compiled and booted at both memory sizes; companion completed all six genuine TLS callbacks and entered DllMain, with 38 API completions. Launcher completed 38 API calls, two native facade loads and one dynamic export resolution (ProcessPrng). Both probes stopped at native exceptions after ProcessPrng; default qemu64 reported ENTROPY_UNAVAILABLE and launcher RANDOM_BYTES=0. The native exception RIP bytes are consistent with a deliberate trap; the reported CR2 can be stale for non-page faults and is not proof of a memory-access failure. Additionally the anchored module counter grep failed despite nonzero actual counter, consistent with CRLF serial lines. Normalize serial CRLF in the gate and retain all checks. Enable the single RDRAND feature on the same qemu64 CPU model for both VM launch probes; require kernel entropy available and positive genuine launcher random-byte counter, not just dispatch completion. No deterministic fallback or changes to runtime semantics. Prior no-entropy run documents fail-closed behavior. Actual DLL attachment and combined process still not qualified.


## Direct 13 — native SRW and synchronization progression

Direct 12b run 48819004089 passed both guest sizes with actual RDRAND entropy (32 launcher random bytes), six genuine companion TLS callbacks, 41 API completions each in launcher and isolated companion DllMain. Both stopped at KERNEL32.dll TryAcquireSRWLockExclusive. Add 14 exact Kernel32/KernelBase exports (68 names total): all seven SRW APIs, condition initialization/wake/zero-timeout SRW sleep, WaitOnAddress comparison and zero-timeout behavior, wake-by-address. Guest-aligned pointer-sized lock word uses uncontended Windows fast-path representation, validated RX/RW guest boundary unchanged, unknown waiter/contended encodings rejected. Blocking waits cannot complete in this single-thread diagnostic and fail closed; no scheduler or multithreaded guarantee. Separate fixture tests exclusive/shared operations, wrong-mode release, inline shared state, invalid pointers, condition timeout/reacquire, address comparison, timeout and invalid length. Reset counters before vendor execution; require real successful SRW acquisition in both separate genuine launcher and companion sessions. Report next import/native fault and actual screenshots; keep entropy, earlier regressions, and containment gates. FlsGetValue2 remains optional unresolved lookup with demonstrated existing FlsGetValue fallback until its semantics are qualified. No live module binding before successful companion DllMain; shared-process mapping and main chrome.dll execution remain outstanding. CI pending.


## Direct 14 — sparse native virtual address reservations

Direct 13 run 48820682418 qualified 75 genuine API completions in each component, ten SRW acquisitions per component, 48 launcher secure random bytes. Both reached repeated VirtualAlloc/GetLastError calls and a native exception (launcher RVA 0x2f2ff9; companion RVA 0x20ebc9). The prior 16 MiB virtual reservation limit is a leading suspected cause, not confirmed until arguments/results are observed.

Add a separate diagnostic shadow four-level page-table root preserving supervisor-only identity branches and existing isolated launcher mappings. Reserve metadata over the 8 GiB to lower-canonical 128 TiB range (no physical allocation for reserve-only), 64 KiB fixed/base/top-down placement, bounded 192 page-table pool, lazily allocated 16 MiB physical commit pool (4096 pages) distinct from the existing low VM aperture. No arbitrary kernel alias, writable-executable mappings or unbounded physical backing. Validate actual physical runs for guest API buffer access, keep reservation/commit/decommit/release/query/protection semantics bounded, avoid scanning large virtual holes, wipe backing and restore original CR3. Limit contiguous committed physical requests to pool capacity; arbitrary mixed noncontiguous API buffers remain unsupported. Add 64 GiB reservation fixture proving no RAM allocation at reservation, real CPL3 high-page write/read and return, RO protection, reserved/committed query extents, decommit/recommit zero, release and top-down placement. Reset fixture counters before genuine launcher run. Log genuine VirtualAlloc parameters/result/error, VirtualQuery address/result, max request, failures and successful high reserve/commit counts in each component. Retain both VM sizes, all previous runtime gates, entropy and framebuffer evidence. The next genuine execution attempt is not a graphical launch guarantee: combined process loader, main chrome.dll mapping, scheduler and GUI remain outstanding. CI pending.


## Direct 15 — broader application runtime

Direct 14 run 48822867865 passed both VM sizes: 156 genuine API calls per component, 32 GiB + 16 GiB reservations, five committed high pages, 80 launcher critical section initializations, then GetStdHandle. Add 56 exact native exports (124 names total), covering standard handle lifecycle, console modes, synchronous console/RAM-file read/write, regular private file open/close/size/seek/truncate/attributes, directory and file discovery, current and temporary paths, module paths, CPU/system/version information, environment variable and owned environment blocks, NLS conversion using existing implementations, FlsGetValue2 preserving last error, debug output, process/thread IDs. No host files or secrets, external device paths, real Windows system binaries, or asynchronous I/O. Private RAM namespace retains previous quota and file restrictions; standard input has no queued input; process and CPU counts reflect the single-thread diagnostic. Environment strings are bounded, synthetic compatibility namespace only; exact allocated block ownership checked. Move controlled attach/high-memory trampoline below enlarged RX stub table to avoid collisions. Model fixture tests standard handles, path buffer size, environment lookup/ownership, actual private file write/read/close/delete and system information. Require genuine successful standard handles in both separate Chrome component sessions and prior sparse memory, entropy, TLS and synchronization gates in 512 MiB and 2 GiB. Still isolated attach attempts; no successful combined DLL loader, main chrome.dll execution, scheduler or graphical launch claimed. CI pending.

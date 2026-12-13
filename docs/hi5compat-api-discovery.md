# Hi5Compat API discovery and shared baseline

DISC01 starts from green EXE29C (129 genuine FM calls, 237/298 import slots bound; next trap ADVAPI32.dll!LsaOpenPolicy). Separate lab/hi5compat-discovery branch, no guest runtime modifications. Firefox ESR x64 is the next genuine install target after 7-Zip; VMware permitted. Hi5FS remains unified.

## Run

`/usr/bin/python3 scripts/hi5compat_discovery.py --corpus /path/to/corpus --out dist/disc01`

Each immediate corpus directory represents one application, including all unpacked original EXEs and companion DLLs. Use trusted, licensed, hash-pinned packages. DISC01 CI seeds PuTTY 0.85 and 7-Zip 26.06 using the previously qualified hashes, extracts 7-Zip without running it and publishes metadata only.

Reports: imports.csv (per slot including delay and ordinal imports), ranked-api-candidates.csv (per architecture/DLL/symbol, ranked by distinct application count then binary count), summary.json (binary hashes, counts, warnings and errors). Import DLL names are case-normalized; symbol case is preserved. API-set aliases remain separate raw contracts. Only x64 is compared to the direct name table. A name match is NOT a binding or implementation claim; absence is NOT proof of absence in other runtime modules. No launch rate or startup order is inferred. Dynamic imports, forwarded exports, API sets and managed metadata need additional discovery; static parser warnings are retained for review.

## Next milestones
- DISC02: expand to 20 pinned, diverse reference applications, including Firefox and LibreOffice; track versions, licences and provenance.
- DISC03: join exact DLL/symbol/architecture identities with existing master API catalogue; add API-set and export resolution; retain raw identities.
- DISC04: collect dynamic lookup and startup traces, rank missing functionality by frequency and startup importance.
- CORE: implement complete shared families with semantic tests, including process/IPC, filesystem, memory, loader, runtimes, GUI and security.
- COMPAT: measure actual independent application install and launch rates, then basic functionality, security and persistence.

No application is executed by DISC01. No third-party binaries are published. Use separate qualification for genuine guest execution.


## DISC02A — broader system-utility inventory
DISC01 run 49116328129 passed (9 binaries, 1,392 import slots, 663 unique identities, 469 x64 name candidates, 112 missing x64 name candidates, zero errors). Preserve original Linux seed regression. Add Windows Server runner job covering 20 inbox utility entrypoints plus pinned PuTTY and 7-Zip (22 total). Scan only; no binaries executed or published. Record exact Windows runner build, source relative path and SHA-256; compare against explicitly pinned green EXE29E commit 2259d38da97d8744542bee12ce281471ebb164cf (1,046 direct names). Require 22 applications, 29+ binaries, >663 unique identities, no parsing errors and cross-app dedup. System tools are biased toward the core OS API surface and are NOT the proposed diverse 20 third-party application corpus; that remains DISC02B and subsequent work. Runner versions are not independently pinned Windows distributions; provenance recorded on every run. DLL dependency closure, API-set resolution and dynamic traces still outstanding. Metadata only.


## DISC02B — third-party package expansion and CORE candidates
DISC02A run 49118855596 green: 22 applications, 29 binaries, 8412 slots, 4038 unique identities; x64 1020 matching names and 2936 missing-name candidates; 82 other-architecture identities. Preserve original Linux and 22-app Windows gates, then add four version-selected official GitHub release ZIPs (Notepad++ 8.9.6.4, WinMerge 2.16.60.2, OBS Studio 32.2.2, PowerShell 7.5.4). Require release metadata SHA256 and exact size, record version/asset ID/hash, extract only bounded PE files, never execute or publish packages. Compare against same EXE29E runtime baseline to measure corpus expansion, not implementation changes. Target 26 applications total; 6 third-party packages including PuTTY and 7-Zip. Generate core-family-candidates.csv grouped by raw DLL, ranked by distinct app count/shared missing names, and print top 15 families. These are name-only candidates, not authoritative missing bindings; DLL identity matching, aliases, API sets, ordinal resolution, managed runtime semantics and startup traces remain to be qualified. Next DISC03 exact catalogue join/worklist and CORE implementation; 20 diverse third-party apps remains a later goal. CI pending.


## DISC03 — exact static resolver catalogue
DISC02B run 49119398310 green: 26 applications, 960 binaries, 16610 unique identities, 1244 x64 name matches, 14411 x64 missing-name candidates, 955 other architecture identities. Preserve all DISC02B gates; compile the unmodified direct_api and copied_crt_data source functions from green EXE29F commit 9a5cbe6943349ec5301f79fa1e21bee4a04b99ce with its DIRECT_NAMES table into a host-only Rust classifier. ENV=0 is a symbolic base for the data-export check only; no guest code executes. Cross-check known resolved/unresolved names, DLL ownership, ordinal and CRT data identities. Generate exact-api-catalogue.csv, core-system-worklist.csv, core-system-families.csv, resolver-summary.json. Classify API-set contracts separately pending schema resolution; distinguish package-local DLL candidates and system DLL names on the Windows runner, without claiming actual exported symbols or loader dependency closure. Exact binding does not imply behaviour or supported caller context. Installer-only data exports separately marked; no guest API implementation changed. System candidates need export/API-set/semantic review before implementation. CI pending.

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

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

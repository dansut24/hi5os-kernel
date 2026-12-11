# Hi5Compat unified qualification and Hi5Update application programme

Approved project direction: general-purpose Windows compatibility on the proprietary Hi5OS kernel, not app-specific workarounds. Preserve Hi5Browser/Hi5Office as native defaults. Hi5Windows managed Microsoft Windows deployment is a separate future initiative.

## Qualification matrix
- Chrome: browser, networking, security, child processes, graphics, MSI.
- LibreOffice: desktop/printing/fonts/clipboard, document processing, MSI.
- VLC: audio/video, codecs, graphics, plugins, EXE.
- PowerShell 7: .NET, process/terminal automation, MSI.
- 7-Zip: retain original pinned GUI/CLI regression and qualify current vendor releases separately.

UC1–2: retrieve authorized packages into isolated CI scratch, verify publisher and immutable hashes, inventory real executable and DLL normal/delay imports, deduplicate requirements across architectures and compare releases. Prioritize reusable implementations. Do not repin the existing Chrome regression silently. UC3–12: subsystem qualification, actual install/launch/function/uninstall for each app, compatibility manager and dependency isolation.

## Update policy
UC13 release discovery and UC14 dependency-delta foundations are implemented in the initial lab branch. Discovery uses an immutable revision of Microsoft's community WinGet package manifests as metadata, restricts the selected source to vendor-specific HTTPS origins, and records candidates as unverified; expected SHA256 is not proof of publisher authenticity. Live publisher signature validation, payload download/inventory of all five apps and signed qualification results are mandatory follow-ups. No release from discovery is automatically deployed. The current pinned Chrome installer tests remain independent.

The native Rust application policy model is called by the kernel's boot self-test and qualified separately on host. It requires exact release digest, compatibility ABI, verified source/publisher/digest, install/launch/functional/update/rollback evidence, allowed release channel and policy approval. Older versions and same-version changed payloads are held. Security-deadline failure is explicit; do not deploy unqualified software or silently leave vulnerable versions indefinitely. Recovery only permits exact previously qualified, nonrevoked, ABI-compatible releases; otherwise quarantine. This is a model only, not authentication, a persistent journal or actual installation.

UC15: real multi-version VM qualification (including in-place upgrade and profile preservation). UC16: integrate signed catalogue ingestion and Hi5Update GUI with the native policy. UC17: persistent transaction journal, atomic staging, interrupted update recovery and disk-space checks. UC18: Hi5Central tenant approval, deployment rings, maintenance windows, device compliance. UC19: vulnerability advisory correlation, security deadline/escalation, revoke/block unsafe releases and avoid insecure rollback. UC20: stable/preview/development compatibility and application channels. Home defaults automatic qualified security updates; Business adds tenant-controlled policies. Respect vendor licenses, no redistribution of binaries unless authorized, no permanent secrets in catalogues. Support vendor updaters only when qualified and coordinated with policy.

The workflow declares a daily discovery schedule; GitHub scheduled runs only activate on the default branch. This lab branch is push/manual triggered and does not activate ongoing production monitoring. Merge only qualified changes. No Hi5Central VPS modifications, no production deployment, no existing VM changes.

## Current baselines
Installer 10.6g.21 qualified: 630 genuine completed calls, 147 API names, next GetVersionExW; corrective 10.6g.22a in qualification at branch creation. Direct 04 qualified 22 local IAT bindings and 1,014,412 relocations, guest mapping/initialization outstanding. This separate update lab starts on the qualified installer baseline to avoid importing an unqualified change. Merge both tracks later.


## UC Update Foundations A — PowerShell track correction

Initial run 48776855609: native policy, compilation and 512 MiB guest passed; dependency fixtures passed. Four catalogue apps discovered; PowerShell blocked because latest 7.7.1.0 WinGet manifest contains MSIX only. Explicitly qualify PowerShell 7.6 LTS MSI series, currently 7.6.11.0 in the inspected catalogue, with strict version/architecture filename and approved Microsoft download UUID path or official GitHub release origin. Record newer catalogue release and its formats separately; no silent downgrade or older-series fallback. The newest release in the configured series must still pass selection, otherwise fail. MSIX support and LTS lifecycle/security advisory tracking remain outstanding. Native update policy unchanged; no downloads, signatures verified, guest installs or deployment approvals from discovery. No production schedule active until default-branch integration.


## UC1/UC2 — genuine multi-application package inspection

Foundations A qualified all five discoveries and native 512 MiB boot policy. Add bounded download with strict SHA256 checks, HTTPS vendor origin/redirect controls, static MSI cabinet extraction or 7z inspection (no custom actions/guest execution), PE32/PE64 imports and delay import inventories, per-app metadata and combined shared dependencies. Existing Chrome pin 159.0.8154.59 is deliberately separate from catalogue candidate 158.0.8127.108 (mutable URL); never claim it is the catalogue candidate. Required executable payload checks; fail if any inventory missing. Publisher signature verification and authenticated release qualification still outstanding; hash match alone does not establish publisher trust. No vendor files published, no installation or update deployment. Preserve native policy test. Next UC stage prioritize shared imports and independently qualify subsystem semantics.


## UC1/UC2 A — hash scope and reviewed mirror correction

Initial run 48781834279: native policy green, PowerShell 959 modules/3537 imports and 7-Zip 8 modules/1044 imports. 1207 unique requirements, 152 shared. Chrome failed because UC incorrectly used the SHA256 of Binary.GoogleChromeInstaller as the outer MSI digest; the observed outer MSI was c91b7ae1978271471c109e5e6b7ca76780b2e61d2e2da1620f4bb45b5a1aad1a. No evidence of a changed embedded executable from that failure. Reuse original Direct extractor with exact embedded pin, record outer digest and catalogue comparison separately. Outer container not authenticated; metadata-only static inspection, never run MSI or approve it. Catalogue packages remain exact full-file SHA256 checked. Allow only reviewed LibreOffice OSUOSL and VLC Verona FCIX HTTPS mirror paths with identical filename; no broad redirect trust. Publisher verification and guest installation remain outstanding. Chrome installer 10.6g.23 and Direct 05 both green; no changes to their branches.


## UC1/UC2 B — deterministic mirror routes

Run 48782857753: Chrome embedded pin and full payload inventory green (19 modules/4821 imports), PowerShell 959 modules, 7-Zip 8 modules. 2394 unique and 422 shared dependency identities. LibreOffice/VLC failed because rotating vendor redirects selected different mirror hosts. Replace reliance on random redirect with deterministic direct routes to reviewed mirror roots and fallback to the original vendor URL. Validate exact release/architecture path, restrict any mirror redirect to the exact path, require full expected package SHA256 before extracting, discard partial/mismatched downloads and retry another approved route. No arbitrary public redirect permission. Add offline route fixtures. Chrome embedded pin unchanged. Publisher authentication and guest execution remain outstanding. Direct mirror availability and path resolution must be qualified in CI; no actual deployment.


## UC1/UC2 C — MSI and NSIS extraction qualification

Run 48783548228: all five downloads completed; LibreOffice and VLC matched full catalogue SHA256, native policy green. LibreOffice failed the coarse MSI list gate (exact rejected condition not logged); VLC failed because 7z emitted an empty Size for an NSIS member. Separate path, count and size checks with actionable errors. Increase file count ceiling to 100000 for large office packages, verify MSI File table counts and declared sizes, retain traversal/absolute/drive rejection and normalize benign dot components. Allow unknown member sizes only for detected NSIS and require post-extraction checks. Extract non-Chrome payloads into per-job 2 GiB noexec/nosuid/nodev tmpfs with bounded inode count and per-file/timeout limits; delete each payload after inventory. Retain all hash and mirror controls; no custom actions executed. CI mount and real extraction still need qualification. No publisher authentication, deployment or guest application execution.


## UC1/UC2 Core Three — reduced active qualification scope

User-approved change: Chrome, PowerShell 7.6 LTS and 7-Zip only. LibreOffice and VLC deferred, not removed from future compatibility plans; retain source definitions and offline regression fixtures. Run 48792341522 improved to four of five applications inventoried (3965 unique and 681 shared dependencies). VLC extraction passed: 371 modules/27444 imports. LibreOffice blocked by colon-bearing MSI directory path `LibreOffice:./program/resource/ro/LC_MESSAGES/fwk.mo`; do not relax path security to force a pass. New workflow explicitly discovers/downloads only the three active apps and requires all three inventories. Deferred apps excluded from combined statistics; their previous evidence remains on historical runs. Retain native boot policy, hash verification, extraction bounds and package checks. No publisher authentication or deployment approval. No change to Chrome installer 10.6g.23 or Direct 05 baselines. Next priorities: 10.6g.24 and Direct 06, genuine installation and execution.

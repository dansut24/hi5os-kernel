# Hi5OS product and engineering roadmap
Goal: a viable Windows replacement for everyday business workloads with native Hi5Central RMM and ITSM from first-run setup. Preserve offline/local operation; management enabled only through authorised tenant enrolment. Continue cross-platform Hi5Central management.
## Ordered delivery
1. Hi5Office (Word, Sheets, Slides, PDF): native versioned formats and documented interoperability; qualification in external office applications.
2. Platform foundations: general filesystem and permissions, userspace process isolation, scheduling, IPC, drivers, Unicode, accessibility, graphics, networking, audio, printing, installer, signed updates and recovery. Prioritise dependencies before adding more kernel-resident applications.
3. Hi5Central native management: define a versioned device API and isolated service, tenant binding, revocable per-device credentials, signed scoped commands, role checks and audit records. Initial read-only device health and inventory before privileged actions. Use isolated QA tenant on the primary *.hi5central.com environment; no EU test environment or changes to production services without explicit approval.
4. Hi5Support: tickets, service requests, knowledge base, notifications, live chat, self-service catalogue and consent-aware support; links to device records.
5. Hi5Identity/Hi5Manage/Hi5Deploy: local and enterprise identity, offline sign-in, enrolment, policy, compliance, deployment and recovery. Never embed tenant secrets in images.
6. Hi5Store: signed .h5pkg, dependencies, permissions, updates, uninstall and rollback.
7. Hi5Browser: retain Build 94 baseline; evaluate mature rendering engine once process/runtime APIs exist. Gate on real Google search and BBC page behaviour; no credential use until isolation and storage security qualified.
8. Collaboration and utilities: Hi5Mail, Calendar, Chat, Meet, Cloud, Notes, Photos, Media, Capture, Calculator, Archive, Backup, Remote and Task Manager.
9. Security: verified boot, disk encryption, firewall, protected credentials, sandboxing, endpoint detection, audit and compliance. Security work spans every stage, not a late add-on.
10. Hi5Win compatibility: EXE/MSI, Win32, registry, DLLs and qualified business applications. Preserve 7-Zip regression gates. Physical hardware and pilot qualification with workload-specific acceptance.
11. Hi5Android (long-term, parallel track): isolated AOSP guest on the proprietary Hi5OS kernel; APK/split-package install, ART, seamless desktop windows, input, audio, networking, permissions and notifications, ARM translation where licensed, unified Hi5Store and Hi5Central policy. Start with open-source APKs/F-Droid; official Google Play Store/Services distribution depends on Google compatibility testing, certification and licensing. No guarantee of universal Android/Windows compatibility. Qualify accelerated execution on VMware where supported and physical hardware; UTM SE is not a performance target. Do not interrupt Hi5Office or Hi5Browser for this track.
## Release discipline
Build numbers are milestones not promises; existing mandatory regression tests stay intact. Preserve data disks and versioned formats. No production Hi5Central changes during OS-only development. Record source commit, actual CI status, manual evidence, limitations and rollback baseline for each build. Home/Business/Enterprise editions are proposed, not yet implemented.

## GUI and platform milestones after CI #101
102: responsive shell, persistent appearance, frost/damage presentation and navigation; 103: qualified VMware SVGA mode setting and FIFO; 104: independent window surfaces and compositor; 105: app shell refinement; 106–110: filesystem, runtime, multitasking, signed update and packaging/security. These are qualification goals, not completed features. Preserve existing data formats and VM upgrades; avoid unqualified device writes.

103 implementation: guarded active SVGA II native mode preview with timed rollback and local network diagnostics; full FIFO/GPU support remains unqualified. Retain firmware fallback and VMware system-only package.

104: retained interactive foreground surface, cached backdrop, damage-region composition and paced drag (up to 50 Hz); persistent app surfaces and full window resizing/animations remain future. 105 native application refinement, then Hi5FS/runtime/updates.

105 window management: bounded resize, snap, task switching, context menus and local notifications. Remaining UI polish (animated opening/closing and larger app redesigns) deferred; next foundation Hi5FS.

105 also implements outline transitions, Explorer grid/list and local slot search, and modest office/Settings visual polish. Full surface animations and vector typography remain outstanding.

106: bounded Hi5FS v1 persistent native volume, copy-on-write catalogue/data, protected directory hierarchy, explicit legacy copy migration, Explorer and Word path integration. Large-disk and ACL isolation future.

107: actual single-BSP native CPL3 timer preemption and context switching, separate page roots, lifecycle, IPC and bounded file snapshot capability; native Task Manager. AP boot/SMP, general native loader, complete ABI and GUI process migration remain future.

109: Hi5Update v1 optional update media with pinned SHA-256, immutable Hi5Boot baseline, trial/confirm and rollback; online signed release service and multi-generation updates deferred. Next Hi5Package after qualification.

110 Hi5Power: ACPI restart/shutdown, power menu on desktop/login, unsaved confirmation, storage flush and update restart. Hi5Package moves to next after update/power qualification; further Windows/Linux parity: VFS/large volumes, SMP, driver frameworks, general native SDK/loader, shell services, app install and session management, graphical files, networking and security.

## Hi5Office product parity programme
Goal: Microsoft Office-class everyday authoring and interoperability, not a clone or a claim of full compatibility. Hi5Word: paginated Unicode text, per-paragraph styles, fonts, tables, images, headers/footers, review, spellcheck, print/PDF and fidelity-tested DOCX import/export. Hi5Sheet: scalable sparse grid, typed values including decimal/date, formulas and dependency graph, multiple sheets, undo, selection, formatting, charts, filters, tables, pivot/reporting, XLSX/CSV import/export. Hi5Slides: editable slide canvas, themes, text/images/shapes, presenter mode, PPTX import/export. Hi5PDF: preview, print and export. Shared: accessibility, keyboard shortcuts, crash recovery, autosave, file dialogues, templates, protected documents and later collaboration. Native versioned formats remain first-class. Validate genuine round trips against Microsoft Office and LibreOffice; explicitly report unsupported features rather than silently discarding them. Never execute Office macros by default. Current milestone: expand Hi5Sheet and native file persistence first; preserve existing Word and browser qualification.

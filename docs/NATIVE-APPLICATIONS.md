# Native application suite — initial milestone

Build 227 is the preserved Office ribbon baseline. This development branch adds 16 app windows to the existing shell; these are in-kernel native desktop views, not isolated user-mode executables.

Open Start and use Apps pages, or press Ctrl+Alt+A, type the app name and press Enter. The default first launcher page is unchanged. The existing 12-window task switcher capacity remains.

- Photos: open 24-bit uncompressed BMP from Documents (type filename, Enter). No JPEG/PNG yet.
- Paint: 64x40 pixel canvas, click pixels, choose one of six colours; save 256x160 BMP to Documents.
- Capture: scaled desktop still including the capture window; save BMP. No video.
- Calculator: type two decimal operands and + - * /; Enter.
- Media: inspect local file header and size; no playback.
- Mail, Calendar, Contacts, Print, Notes: text drafts/lists; Ctrl+S save local, Ctrl+O load local, Ctrl+Backspace discard unsaved input. Files use distinct names. No account sync, transport, or printing.
- Clock: UTC time if clock available; enter seconds and start timer.
- Recorder and Camera: readiness windows explicitly state drivers unavailable.
- Archive: header inspection and entry to existing verified 7-Zip tools.
- Backup: non-overwriting single-file copy on same disk; not disaster recovery.
- Security: actual entropy/clock/account status, filesystem integrity and local lock; no antivirus, firewall or encryption.

All new file writes require existing mounted Hi5FS and preserve the current file-format baseline. Hi5FS currently limits files to 256 KiB. VM qualification tests launch all 16 apps, calculator, notes persistence, BMP creation/reopen, still capture and backup byte checks. This milestone does not implement advanced Office ribbon changes, PNG/JPEG codecs or hardware drivers.

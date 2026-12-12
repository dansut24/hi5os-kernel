# EXE03 — guarded copied PE stack and next shared import batch

EXE02 verified 306/348 imports bound, 206 completed calls, unchanged fault RIP 0x1050ccff5 and address 0x1001e1000. The old 128 KiB stack starts at 0x100210000. EXE03 uses PE stack reserve/commit geometry (minimum 1 MiB, maximum 8 MiB), fully commits the bounded private stack NX, reserves an unmapped guard page, updates TEB and protects the reservation against guest VirtualFree/VirtualProtect. This is a stack-exhaustion hypothesis, not a verified root cause. Fault stack pointer, error code, RVA, disassembly and recent calls are reported. No fault handling is bypassed.

Projected 318/348 bound. New APIs are bounded implementations: private palette objects with true-colour semantics, charset mapping, dialog navigation and logical scaling, US keyboard translation, private file inheritance flag and absolute security descriptor owner. Full font shaping, indexed hardware, and individual API semantics remain unqualified. No live GUI claim.

| DLL | API | Status |
|---|---|---|
| GDI32.dll | CreatePalette | Implemented, pending qualification |
| GDI32.dll | GetCharABCWidthsFloatA | Outstanding |
| GDI32.dll | GetCharacterPlacementW | Outstanding |
| GDI32.dll | GetOutlineTextMetricsA | Outstanding |
| GDI32.dll | RealizePalette | Implemented, pending qualification |
| GDI32.dll | SelectPalette | Implemented, pending qualification |
| GDI32.dll | SetPaletteEntries | Implemented, pending qualification |
| GDI32.dll | TranslateCharsetInfo | Implemented, pending qualification |
| GDI32.dll | UnrealizeObject | Implemented, pending qualification |
| GDI32.dll | UpdateColors | Implemented, pending qualification |
| USER32.dll | DefDlgProcA | Outstanding |
| USER32.dll | FlashWindow | Outstanding |
| USER32.dll | GetDesktopWindow | Outstanding |
| USER32.dll | GetQueueStatus | Outstanding |
| USER32.dll | GetSystemMenu | Outstanding |
| USER32.dll | IsDialogMessageA | Implemented, pending qualification |
| USER32.dll | MapDialogRect | Implemented, pending qualification |
| USER32.dll | MessageBoxIndirectW | Outstanding |
| USER32.dll | SetClassLongPtrA | Outstanding |
| USER32.dll | ToAsciiEx | Implemented, pending qualification |
| KERNEL32.dll | ClearCommBreak | Outstanding |
| KERNEL32.dll | ConnectNamedPipe | Outstanding |
| KERNEL32.dll | CreateNamedPipeA | Outstanding |
| KERNEL32.dll | CreatePipe | Outstanding |
| KERNEL32.dll | CreateProcessA | Outstanding |
| KERNEL32.dll | GetCommState | Outstanding |
| KERNEL32.dll | GetOverlappedResult | Outstanding |
| KERNEL32.dll | GetProcessTimes | Outstanding |
| KERNEL32.dll | GetThreadTimes | Outstanding |
| KERNEL32.dll | GlobalMemoryStatus | Outstanding |
| KERNEL32.dll | SetCommBreak | Outstanding |
| KERNEL32.dll | SetCommState | Outstanding |
| KERNEL32.dll | SetCommTimeouts | Outstanding |
| KERNEL32.dll | SetHandleInformation | Implemented, pending qualification |
| KERNEL32.dll | WaitNamedPipeA | Outstanding |
| COMDLG32.dll | ChooseFontA | Outstanding |
| COMDLG32.dll | GetOpenFileNameA | Outstanding |
| COMDLG32.dll | GetOpenFileNameW | Outstanding |
| COMDLG32.dll | GetSaveFileNameA | Outstanding |
| COMDLG32.dll | GetSaveFileNameW | Outstanding |
| ADVAPI32.dll | GetUserNameA | Outstanding |
| ADVAPI32.dll | SetSecurityDescriptorOwner | Implemented, pending qualification |

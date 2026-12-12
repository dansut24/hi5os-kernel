# EXE02 — shared PuTTY import inventory

Baseline EXE01b: 274/348 bound, 74 outstanding, 206 calls before a contained memory fault. Manual UTM launch repeated without transfer drive. This batch adds 32 shared runtime bindings, not 32 independently qualified implementations. Projected coverage: 306/348. All 74 baseline outstanding imports are tracked below; the remaining 42 are deliberately not bound until they have substantive services. The initial memory fault remains a separate blocker. No live PuTTY GUI or networking is claimed.

| DLL | API | EXE02 status |
|---|---|---|
| GDI32.dll | CreateFontA | Implemented bounded adapter; qualification pending |
| GDI32.dll | CreatePalette | Outstanding |
| GDI32.dll | GetBkMode | Implemented bounded adapter; qualification pending |
| GDI32.dll | GetCharABCWidthsFloatA | Outstanding |
| GDI32.dll | GetCharWidth32A | Implemented bounded adapter; qualification pending |
| GDI32.dll | GetCharWidth32W | Implemented bounded adapter; qualification pending |
| GDI32.dll | GetCharWidthA | Implemented bounded adapter; qualification pending |
| GDI32.dll | GetCharWidthW | Implemented bounded adapter; qualification pending |
| GDI32.dll | GetCharacterPlacementW | Outstanding |
| GDI32.dll | GetObjectA | Implemented bounded adapter; qualification pending |
| GDI32.dll | GetOutlineTextMetricsA | Outstanding |
| GDI32.dll | GetTextExtentPointA | Implemented bounded adapter; qualification pending |
| GDI32.dll | RealizePalette | Outstanding |
| GDI32.dll | SelectPalette | Outstanding |
| GDI32.dll | SetMapMode | Implemented bounded adapter; qualification pending |
| GDI32.dll | SetPaletteEntries | Outstanding |
| GDI32.dll | TextOutA | Implemented bounded adapter; qualification pending |
| GDI32.dll | TranslateCharsetInfo | Outstanding |
| GDI32.dll | UnrealizeObject | Outstanding |
| GDI32.dll | UpdateColors | Outstanding |
| IMM32.dll | ImmSetCompositionFontA | Implemented bounded adapter; qualification pending |
| USER32.dll | CheckDlgButton | Implemented bounded adapter; qualification pending |
| USER32.dll | CheckRadioButton | Implemented bounded adapter; qualification pending |
| USER32.dll | CreateDialogParamA | Implemented bounded adapter; qualification pending |
| USER32.dll | CreateWindowExA | Implemented bounded adapter; qualification pending |
| USER32.dll | DefDlgProcA | Outstanding |
| USER32.dll | DefWindowProcA | Implemented bounded adapter; qualification pending |
| USER32.dll | DialogBoxParamA | Implemented bounded adapter; qualification pending |
| USER32.dll | FindWindowA | Implemented bounded adapter; qualification pending |
| USER32.dll | FlashWindow | Outstanding |
| USER32.dll | GetClipboardOwner | Implemented bounded adapter; qualification pending |
| USER32.dll | GetDesktopWindow | Outstanding |
| USER32.dll | GetForegroundWindow | Implemented bounded adapter; qualification pending |
| USER32.dll | GetQueueStatus | Outstanding |
| USER32.dll | GetSystemMenu | Outstanding |
| USER32.dll | IsDialogMessageA | Outstanding |
| USER32.dll | IsDlgButtonChecked | Implemented bounded adapter; qualification pending |
| USER32.dll | MapDialogRect | Outstanding |
| USER32.dll | MessageBoxIndirectW | Outstanding |
| USER32.dll | RegisterClassA | Implemented bounded adapter; qualification pending |
| USER32.dll | SendDlgItemMessageA | Implemented bounded adapter; qualification pending |
| USER32.dll | SetActiveWindow | Implemented bounded adapter; qualification pending |
| USER32.dll | SetClassLongPtrA | Outstanding |
| USER32.dll | SetWindowTextA | Implemented bounded adapter; qualification pending |
| USER32.dll | ToAsciiEx | Outstanding |
| KERNEL32.dll | Beep | Implemented bounded adapter; qualification pending |
| KERNEL32.dll | ClearCommBreak | Outstanding |
| KERNEL32.dll | ConnectNamedPipe | Outstanding |
| KERNEL32.dll | CreateNamedPipeA | Outstanding |
| KERNEL32.dll | CreatePipe | Outstanding |
| KERNEL32.dll | CreateProcessA | Outstanding |
| KERNEL32.dll | FindFirstFileA | Implemented bounded adapter; qualification pending |
| KERNEL32.dll | FindNextFileA | Implemented bounded adapter; qualification pending |
| KERNEL32.dll | GetCommState | Outstanding |
| KERNEL32.dll | GetOverlappedResult | Outstanding |
| KERNEL32.dll | GetProcessTimes | Outstanding |
| KERNEL32.dll | GetThreadTimes | Outstanding |
| KERNEL32.dll | GlobalMemoryStatus | Outstanding |
| KERNEL32.dll | IsDBCSLeadByteEx | Implemented bounded adapter; qualification pending |
| KERNEL32.dll | SetCommBreak | Outstanding |
| KERNEL32.dll | SetCommState | Outstanding |
| KERNEL32.dll | SetCommTimeouts | Outstanding |
| KERNEL32.dll | SetHandleInformation | Outstanding |
| KERNEL32.dll | WaitNamedPipeA | Outstanding |
| SHELL32.dll | ShellExecuteA | Implemented bounded adapter; qualification pending |
| COMDLG32.dll | ChooseColorA | Implemented bounded adapter; qualification pending |
| COMDLG32.dll | ChooseFontA | Outstanding |
| COMDLG32.dll | GetOpenFileNameA | Outstanding |
| COMDLG32.dll | GetOpenFileNameW | Outstanding |
| COMDLG32.dll | GetSaveFileNameA | Outstanding |
| COMDLG32.dll | GetSaveFileNameW | Outstanding |
| ADVAPI32.dll | GetUserNameA | Outstanding |
| ADVAPI32.dll | RegEnumKeyA | Implemented bounded adapter; qualification pending |
| ADVAPI32.dll | SetSecurityDescriptorOwner | Outstanding |

ANSI adapters reuse private GUI, registry, file, font and raster services. Font widths use the existing measured atlas (replacement glyphs outside its supported range), SetMapMode accepts MM_TEXT only, ShellExecuteA is limited to private directory views, and dialog creation reuses the existing resource-template and callback machinery. Unsupported operations return explicit errors. This does not qualify complete Win32 behavior or all individual new calls. The copied-image guest test must bind each named API, reach the genuine entry point, contain execution and preserve transfer media. Subsequent fixtures should exercise API semantics individually.

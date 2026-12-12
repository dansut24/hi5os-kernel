//! Experimental single-CPU, pinned-binary PE startup probe. Not a general sandbox.
use core::{arch::{asm,global_asm,x86_64::__cpuid},ptr};
use crate::{platform,imports,relocate,serial,cpu};
const BASE:u64=0x1_0000_0000;
const AUX:u64=BASE+0x200000;
const ENV:u64=AUX+0x1000;
const STACK:u64=AUX+0x10000;
const TOP:u64=AUX+0x30000;
const HEAP:u64=AUX+0x200000;
const HEAP_BYTES:usize=32*1024*1024;
const HEAP_END:u64=HEAP+HEAP_BYTES as u64;
#[repr(align(4096))]struct HeapPages([u8;HEAP_BYTES]);
static mut HEAP_DATA:HeapPages=HeapPages([0;HEAP_BYTES]);
static mut HEAP_PT:[platform::Table;16]=[const {platform::Table([0;512])};16];
const NX:u64=1<<63;
// Experimental separate sparse x64 aperture within the existing user PD.
// No large physical image allocation; only explicitly staged pages are mapped.
const PE64_LARGE_PD:usize=32;
const DIRECT_PD:usize=40;
const DIRECT_BASE:u64=BASE+DIRECT_PD as u64*0x200000;
const DIRECT_TRAPS:u64=BASE+0x3e000000;
const DIRECT_PIN:[u8;32]=[0x7f,0x26,0xa3,0x70,0x51,0xac,0x79,0x8b,0xbe,0x82,0xb8,0x70,0xf1,0xeb,0x77,0x43,0x63,0x4a,0xe7,0x99,0x02,0xc6,0x35,0xf3,0x02,0x35,0xc9,0x64,0x51,0xb2,0x03,0xd4];
static mut DIRECT_SOURCE:(*const u8,usize)=(ptr::null(),0);
static mut NATIVE_EDITOR_SOURCE:(*const u8,usize)=(ptr::null(),0);
static mut NATIVE_EDITOR_ACTIVE:bool=false;
const NATIVE_EDITOR_PIN:[u8;32]=[0x55,0x18,0xad,0x65,0xf5,0x76,0xb9,0x93,0xc4,0x8d,0xa1,0x87,0x8b,0xda,0x83,0xa6,0x2f,0x7a,0x10,0x1d,0x24,0x6a,0xef,0xab,0x47,0x23,0x79,0xca,0x88,0x00,0x39,0x0c];
pub unsafe fn set_native_editor(p:*const u8,n:usize){NATIVE_EDITOR_SOURCE=(p,n);}
static mut NATIVE_EDITOR_RESOURCES:(*const u8,usize)=(ptr::null(),0);
pub unsafe fn set_native_editor_resources(p:*const u8,n:usize){NATIVE_EDITOR_RESOURCES=(p,n);}
static mut DIRECT_ELF_SOURCE:(*const u8,usize)=(ptr::null(),0);
const DIRECT_ELF_PIN:[u8;32]=[0x70,0x6f,0x75,0xf7,0x5d,0x3d,0x13,0x73,0xdd,0x05,0x8a,0xc3,0x3e,0xe8,0x12,0xe7,0x44,0xbc,0x14,0xd8,0x68,0x4d,0x34,0xff,0xb1,0xa8,0x97,0x6a,0xde,0x5d,0xf2,0x57];
pub unsafe fn set_direct_elf(p:*const u8,n:usize){DIRECT_ELF_SOURCE=(p,n);}
static mut DIRECT_ACTIVE:bool=false;
static mut DIRECT_BACKING:(*mut u8,usize)=(ptr::null_mut(),0);
const DIRECT_SHARED_PD:usize=44;
const DIRECT_SHARED_BASE:u64=BASE+DIRECT_SHARED_PD as u64*0x200000;
static mut DIRECT_SHARED_PT:[platform::Table;2]=[const{platform::Table([0;512])};2];
static mut DIRECT_SHARED_BACKING:(*mut u8,usize)=(ptr::null_mut(),0);
static mut DIRECT_SHARED_ACTIVE:bool=false;
static mut DIRECT_SHARED_ATTACHED:bool=false;
const DIRECT_CORE_PD:usize=64;
const DIRECT_CORE_BASE:u64=BASE+DIRECT_CORE_PD as u64*0x200000;
const DIRECT_CORE_PDS:usize=154;
const DIRECT_CORE_SIZE:usize=321835008;
static mut DIRECT_CORE_PT:[platform::Table;DIRECT_CORE_PDS]=[const{platform::Table([0;512])};DIRECT_CORE_PDS];
static mut DIRECT_CORE_SOURCE:(*const u8,usize)=(ptr::null(),0);
static mut DIRECT_CORE_BACKING:(*mut u8,usize)=(ptr::null_mut(),0);
static mut DIRECT_CORE_ACTIVE:bool=false;
static mut DIRECT_CORE_ATTACHED:bool=false;
static mut DIRECT_CORE_REFS:u32=0;
static mut DIRECT_CORE_PIN:bool=false;
static mut DIRECT_CORE_LOADS:u64=0;
static mut DIRECT_CORE_MAIN_RESOLVED:u64=0;
static mut DIRECT_CORE_LAUNCH_ACTIVE:bool=false;
static mut DIRECT_CORE_LAUNCH_CALLS:u64=0;
static mut DIRECT_CWD:crate::trialfs::Path=crate::trialfs::Path::empty();
static mut DIRECT_CWD_CALLS:u64=0;
pub unsafe fn set_direct_core(p:*const u8,n:usize){DIRECT_CORE_SOURCE=(p,n);}

static mut DIRECT_API_CALLS:u64=0;
static mut DIRECT_TIME_CALLS:u64=0;
// Dedicated 64 KiB API code area and separate 4 KiB callback gate page.
// These offsets lie beyond the stack and all three static TLS templates.
const DIRECT_API_CAPACITY:usize=4096;
const DIRECT_STUB_OFFSET:usize=0x60000;
const DIRECT_STUB:u64=AUX+DIRECT_STUB_OFFSET as u64;
const DIRECT_GATE_OFFSET:usize=DIRECT_STUB_OFFSET+DIRECT_API_CAPACITY*16;
const DIRECT_GATE:u64=AUX+DIRECT_GATE_OFFSET as u64;
const DIRECT_STUB_PAGES:usize=(DIRECT_API_CAPACITY*16)/4096+1;
const DIRECT_EXCEPTION_ID:u64=DIRECT_API_CAPACITY as u64;
const DIRECT_MSG_ID:u64=DIRECT_EXCEPTION_ID+1;
const DIRECT_WINDOW_ID:u64=DIRECT_EXCEPTION_ID+2;
const DIRECT_THREAD_ID:u64=DIRECT_EXCEPTION_ID+3;
const DIRECT_ONCE_ID:u64=DIRECT_EXCEPTION_ID+4;
const DIRECT_FONT_ENUM_ID:u64=DIRECT_EXCEPTION_ID+5;
const DIRECT_POS_ID:u64=DIRECT_EXCEPTION_ID+6;
const DIRECT_HOOK_ID:u64=DIRECT_EXCEPTION_ID+7;
const FULL3_CALLBACK_ID:u64=DIRECT_EXCEPTION_ID+8;
const FULL3_CALLBACK_RETURN:u64=DIRECT_GATE+8*16;
const DIRECT_HOOK_RETURN:u64=DIRECT_GATE+7*16;
const DIRECT_POS_RETURN:u64=DIRECT_GATE+6*16;
const DIRECT_FONT_ENUM_RETURN:u64=DIRECT_GATE+5*16;
static mut DIRECT_LAST_REJECTED_ID:u64=u64::MAX;
const _:()=assert!(DIRECT_STUB_OFFSET%4096==0&&DIRECT_GATE_OFFSET+4096<=LIMIT&&DIRECT_NAMES.len()<=DIRECT_API_CAPACITY);
const DIRECT_NAMES:[&str;837]=["GetSystemTimeAsFileTime","GetSystemTimePreciseAsFileTime","GetCurrentProcessId","GetCurrentThreadId","QueryPerformanceCounter","QueryPerformanceFrequency","GetTickCount","GetTickCount64","GetCurrentProcess","GetCurrentThread","InitializeCriticalSectionEx","InitializeCriticalSection","InitializeCriticalSectionAndSpinCount","EnterCriticalSection","TryEnterCriticalSection","LeaveCriticalSection","DeleteCriticalSection","GetLastError","SetLastError","IsProcessorFeaturePresent","FlsAlloc","FlsFree","FlsGetValue","FlsSetValue","TlsAlloc","TlsFree","TlsGetValue","TlsSetValue","VirtualProtect","VirtualAlloc","VirtualFree","VirtualQuery","FlushInstructionCache","GetProcessHeap","HeapAlloc","HeapFree","HeapReAlloc","HeapSize","GetCommandLineA","GetCommandLineW","GetModuleHandleA","GetModuleHandleW","GetStartupInfoA","GetStartupInfoW","GetCurrentProcessorNumber","LoadLibraryExW","LoadLibraryExA","LoadLibraryW","LoadLibraryA","GetProcAddress","FreeLibrary","GetModuleHandleExW","GetModuleHandleExA","ProcessPrng","InitializeSRWLock","AcquireSRWLockExclusive","ReleaseSRWLockExclusive","TryAcquireSRWLockExclusive","AcquireSRWLockShared","ReleaseSRWLockShared","TryAcquireSRWLockShared","InitializeConditionVariable","WakeConditionVariable","WakeAllConditionVariable","SleepConditionVariableSRW","WaitOnAddress","WakeByAddressSingle","WakeByAddressAll","GetStdHandle","SetStdHandle","GetFileType","GetConsoleMode","SetConsoleMode","GetConsoleCP","GetConsoleOutputCP","WriteFile","ReadFile","CloseHandle","CreateFileW","CreateFileA","GetFileSize","GetFileSizeEx","SetFilePointerEx","SetEndOfFile","FlushFileBuffers","GetFileInformationByHandle","GetFileAttributesW","GetFileAttributesA","CreateDirectoryW","RemoveDirectoryW","DeleteFileW","FindFirstFileW","FindNextFileW","FindClose","GetCurrentDirectoryW","GetCurrentDirectoryA","GetTempPathW","GetTempPathA","GetModuleFileNameW","GetModuleFileNameA","GetSystemInfo","GetNativeSystemInfo","GetActiveProcessorCount","GetProcessAffinityMask","GetVersion","GetVersionExW","GetVersionExA","GetEnvironmentVariableW","GetEnvironmentVariableA","GetEnvironmentStringsW","GetEnvironmentStringsA","FreeEnvironmentStringsW","FreeEnvironmentStringsA","GetACP","GetOEMCP","IsValidCodePage","MultiByteToWideChar","WideCharToMultiByte","FlsGetValue2","OutputDebugStringW","OutputDebugStringA","GetLargePageMinimum","GetProcessId","GetThreadId","GetCPInfo","GetCPInfoExW","GetCPInfoExA","GetUserDefaultLCID","GetSystemDefaultLCID","GetThreadLocale","GetUserDefaultLangID","GetSystemDefaultLangID","GetUserDefaultLocaleName","GetSystemDefaultLocaleName","GetLocaleInfoW","GetLocaleInfoA","GetLocaleInfoEx","IsValidLocale","IsValidLocaleName","LCMapStringW","LCMapStringEx","CompareStringW","CompareStringEx","CompareStringOrdinal","GetStringTypeW","lstrcmpiA","lstrcmpiW","GetFullPathNameW","GetFullPathNameA","GetWindowsDirectoryW","GetSystemDirectoryW","ExpandEnvironmentStringsW","ExpandEnvironmentStringsA","GetCurrentThreadStackLimits","IsWow64Process","GetDriveTypeW","LocalFree","InitializeSListHead","InterlockedPushEntrySList","InterlockedPopEntrySList","InterlockedFlushSList","QueryDepthSList","InterlockedPushListSListEx","CreateEventW","CreateEventA","SetEvent","ResetEvent","WaitForSingleObject","WaitForSingleObjectEx","GetHandleInformation","GetErrorMode","SetErrorMode","RegOpenKeyExA","RegOpenKeyExW","RegCreateKeyExA","RegCreateKeyExW","RegSetValueExA","RegSetValueExW","RegQueryValueExA","RegQueryValueExW","RegDeleteValueA","RegDeleteValueW","RegDeleteKeyA","RegDeleteKeyW","RegEnumKeyExA","RegEnumKeyExW","RegEnumValueA","RegEnumValueW","RegCloseKey","RegFlushKey","RegDeleteKeyExA","RegDeleteKeyExW","RegOpenCurrentUser","RegDisablePredefinedCache","NtOpenKeyEx","NtCreateKey","NtQueryValueKey","NtSetValueKey","NtDeleteKey","NtClose","RtlFormatCurrentUserKeyPath","RtlFreeUnicodeString","RtlInitUnicodeString","RtlNtStatusToDosError","RtlGetLastNtStatus","SetUnhandledExceptionFilter","IsDebuggerPresent","timeGetTime","timeGetDevCaps","timeBeginPeriod","timeEndPeriod","SetCurrentDirectoryW","SetCurrentDirectoryA","GetFileAttributesExW","GetFileAttributesExA","SetFileAttributesW","SetFileAttributesA","MoveFileW","MoveFileA","CreateDirectoryA","RemoveDirectoryA","DeleteFileA","AreFileApisANSI","GetLogicalDrives","GetLogicalDriveStringsW","GetLogicalDriveStringsA","GetFileVersionInfoSizeW","GetFileVersionInfoSizeA","GetFileVersionInfoW","GetFileVersionInfoA","VerQueryValueW","GetFileVersionInfoSizeExW","GetFileVersionInfoSizeExA","GetFileVersionInfoExW","GetFileVersionInfoExA","GetProductInfo","VerSetConditionMask","VerifyVersionInfoW","VerifyVersionInfoA","GetMaximumProcessorCount","GetMaximumProcessorGroupCount","GetActiveProcessorGroupCount","GetThreadGroupAffinity","GetWindowsDirectoryA","GetSystemDirectoryA","GetSystemTime","FileTimeToSystemTime","SystemTimeToFileTime","InitializeAcl","IsValidAcl","AddAccessAllowedAce","AddAccessDeniedAce","GetAce","InitializeSecurityDescriptor","SetSecurityDescriptorDacl","GetSecurityDescriptorDacl","InitializeSid","EqualSid","IsValidSid","GetLengthSid","CreateFileMappingW","CreateFileMappingA","MapViewOfFile","UnmapViewOfFile","FlushViewOfFile","DuplicateHandle","RtlPcToFileHeader","RtlLookupFunctionEntry","CreateSolidBrush","CreateHatchBrush","CreatePen","DeleteObject","GetStockObject","GetObjectW","InitOnceInitialize","InitOnceBeginInitialize","InitOnceComplete","InitOnceExecuteOnce","PathRemoveFileSpecW","PathFindFileNameW","PathFindExtensionW","PathRemoveExtensionW","PathStripPathW","PathGetDriveNumberW","PathIsRelativeW","PathIsNetworkPathW","PathCanonicalizeW","PathCombineW","PathAppendW","RtlCaptureStackBackTrace","CreateThread","ExitThread","GetExitCodeThread","ResumeThread","SwitchToThread","Sleep","GetDC","ReleaseDC","GetSysColor","GetSystemMetrics","RegisterClassW","RegisterClassExW","GetDeviceCaps","CreateCompatibleDC","DeleteDC","SelectObject","SetTextColor","SetBkColor","SetBkMode","SetTextAlign","SetROP2","GetROP2","lstrcpynA","lstrcpynW","lstrcpyA","lstrcpyW","lstrlenA","lstrlenW","lstrcmpA","lstrcmpW","CreateWindowExW","DefWindowProcW","ShowWindow","IsWindow","IsWindowVisible","GetClientRect","GetWindowRect","GetParent","RegisterWindowMessageA","RegisterWindowMessageW","PostMessageA","PostMessageW","SendMessageA","SendMessageW","PeekMessageA","PeekMessageW","GetMessageA","GetMessageW","TranslateMessage","DispatchMessageA","DispatchMessageW","PostQuitMessage","CreateMutexA","CreateMutexW","OpenMutexA","OpenMutexW","ReleaseMutex","SHGetFolderPathA","SHGetFolderPathW","SHGetSpecialFolderPathA","SHGetSpecialFolderPathW","SHGetKnownFolderPath","SHGetFolderLocation","SHGetSpecialFolderLocation","SHGetPathFromIDListA","SHGetPathFromIDListW","CoTaskMemAlloc","CoTaskMemFree","ILFree","CopyFileA","CopyFileW","CopyFileExA","CopyFileExW","MoveFileExA","MoveFileExW","GetFileTime","SetFileTime","CompareFileTime","GetDiskFreeSpaceExA","GetDiskFreeSpaceExW","MessageBoxA","MessageBoxW","SystemTimeToTzSpecificLocalTime","TzSpecificLocalTimeToSystemTime","GetTimeZoneInformation","GetDynamicTimeZoneInformation","GetLocalTime","FileTimeToLocalFileTime","LocalFileTimeToFileTime","RaiseException","AddVectoredExceptionHandler","RemoveVectoredExceptionHandler","BCryptOpenAlgorithmProvider","BCryptGetProperty","BCryptCloseAlgorithmProvider","BCryptDestroyHash","BCryptCreateHash","BCryptHashData","BCryptFinishHash","BCryptGenRandom","DwmGetColorizationColor","DwmSetWindowAttribute","DwmGetWindowAttribute","DwmIsCompositionEnabled","ColorRGBToHLS","ColorHLSToRGB","ColorAdjustLuma","MulDiv","MonitorFromPoint","MonitorFromRect","MonitorFromWindow","GetMonitorInfoW","GetMonitorInfoA","GetDpiForWindow","GetDpiForSystem","AllocateAndInitializeSid","FreeSid","GetSidSubAuthority","GetSidSubAuthorityCount","GetSidIdentifierAuthority","CopySid","CheckTokenMembership","OpenProcessToken","GetTokenInformation","WinVerifyTrust","WinVerifyTrustEx","LoadIconW","LoadIconA","LoadCursorW","LoadCursorA","LoadImageW","LoadImageA","DestroyIcon","DestroyCursor","GetWindowLongPtrW","GetWindowLongPtrA","SetWindowLongPtrW","SetWindowLongPtrA","GetWindowLongW","GetWindowLongA","SetWindowLongW","SetWindowLongA","SetPropW","SetPropA","GetPropW","GetPropA","RemovePropW","RemovePropA","SetWindowSubclass","GetWindowSubclass","RemoveWindowSubclass","DefSubclassProc","GetMenu","SetMenu","GetSubMenu","GetMenuItemCount","GetMenuItemID","GetMenuState","CreateMenu","CreatePopupMenu","DestroyMenu","LoadMenuW","LoadMenuA","IsMenu","AppendMenuW","AppendMenuA","RemoveMenu","DeleteMenu","CheckMenuItem","EnableMenuItem","GetMenuStringW","GetMenuStringA","RegisterClipboardFormatW","RegisterClipboardFormatA","GetClipboardFormatNameW","GetClipboardFormatNameA","GetCaretBlinkTime","SetCaretBlinkTime","CreateCaret","DestroyCaret","ShowCaret","HideCaret","SetCaretPos","GetCaretPos","OleInitialize","OleUninitialize","CoInitialize","CoInitializeEx","CoUninitialize","CoGetApartmentType","GetDlgCtrlID","GetDlgItem","IsChild","GetAncestor","GetClassNameW","GetClassNameA","GetWindowThreadProcessId","InvalidateRect","ValidateRect","GetUpdateRect","BeginPaint","EndPaint","SystemParametersInfoW","SystemParametersInfoA","GetDoubleClickTime","SetDoubleClickTime","RegisterDragDrop","RevokeDragDrop","SetWindowTheme","IsThemeActive","IsAppThemed","GetWindowTheme","OpenThemeData","CloseThemeData","CreateFontIndirectW","CreateFontIndirectA","GetObjectType","GetCurrentObject","GetTextMetricsW","GetTextMetricsA","GetTextExtentPoint32W","GetTextExtentPoint32A","wsprintfW","wsprintfA","wvsprintfW","wvsprintfA","GetDateFormatW","GetDateFormatA","GetTimeFormatW","GetTimeFormatA","EnumFontFamiliesExW","EnumFontFamiliesExA","InitCommonControlsEx","InitCommonControls","RegGetValueW","RegGetValueA","ImageList_Create","ImageList_Destroy","ImageList_ReplaceIcon","ImageList_GetImageCount","ImageList_GetIconSize","ImageList_Remove","ImageList_SetBkColor","ImageList_GetBkColor","LoadIconWithScaleDown","LoadIconMetric","SetWindowPos","MoveWindow","GetTextExtentExPointW","GetTextExtentExPointA","FindResourceW","FindResourceA","LoadResource","LockResource","SizeofResource","FreeResource","FindResourceExW","CreateDialogIndirectParamW","CreateDialogParamW","SetParent","GetWindow","GetActiveWindow","GetFocus","IsWindowEnabled","ClientToScreen","ScreenToClient","MapWindowPoints","GetWindowTextLengthW","GetWindowTextW","GetWindowTextA","EqualRect","IntersectRect","OffsetRect","InflateRect","PtInRect","SetRectEmpty","SetWindowTextW","SetWindowsHookExW","SetWindowsHookExA","CallNextHookEx","UnhookWindowsHookEx","SetRect","CopyRect","UnionRect","IsRectEmpty","GetTopWindow","GetWindowTextLengthA","CreateCompatibleBitmap","CreateBitmap","GetPixel","SetPixel","SetPixelV","BitBlt","PatBlt","StretchBlt","SetStretchBltMode","GetBitmapDimensionEx","SetBitmapDimensionEx","FillRect","FrameRect","InvertRect","SetMenuItemBitmaps","GetMenuItemInfoW","GetMenuItemInfoA","SetMenuItemInfoW","SetMenuItemInfoA","InsertMenuW","InsertMenuA","ModifyMenuW","ModifyMenuA","InsertMenuItemW","InsertMenuItemA","DrawMenuBar","GetMenuDefaultItem","SetMenuDefaultItem","GetKeyboardLayout","GetKeyboardLayoutList","GetKeyboardLayoutNameW","GetKeyboardLayoutNameA","MapVirtualKeyW","MapVirtualKeyA","MapVirtualKeyExW","MapVirtualKeyExA","VkKeyScanW","VkKeyScanA","VkKeyScanExW","VkKeyScanExA","GetKeyState","GetKeyboardState","SetKeyboardState","CreateAcceleratorTableW","CreateAcceleratorTableA","CopyAcceleratorTableW","CopyAcceleratorTableA","DestroyAcceleratorTable","LoadAcceleratorsW","LoadAcceleratorsA","TranslateAcceleratorW","TranslateAcceleratorA","ImageList_SetIconSize","ImageList_SetImageCount","ImageList_SetOverlayImage","ImageList_Duplicate","ImageList_Add","ImageList_AddMasked","ImageList_Replace","LoadBitmapW","LoadBitmapA","LoadStringW","LoadStringA","CharLowerW","CharLowerA","CharUpperW","CharUpperA","IsCharAlphaNumericW","IsCharAlphaNumericA","IsCharAlphaW","IsCharAlphaA","IsCharLowerW","IsCharLowerA","IsCharUpperW","IsCharUpperA","FindWindowW","FindWindowExW","GetDlgItemTextW","GetDlgItemTextA","SetDlgItemTextW","SetDlgItemTextA","GetDlgItemInt","SetDlgItemInt","GetCapture","SetCapture","ReleaseCapture","GetMessageTime","GetWindowDC","IsIconic","IsZoomed","GetScrollInfo","GetScrollPos","GetScrollRange","SetScrollInfo","SetScrollPos","SetScrollRange","ShowScrollBar","WindowFromPoint","ChildWindowFromPointEx","GetDateFormatEx","GetTimeFormatEx","GetStringTypeExW","GlobalAlloc","GlobalFree","GlobalLock","GlobalSize","GlobalUnlock","LocalAlloc","CreateFontW","GetTextExtentPointW","EnableThemeDialogTexture","EnableWindow","SetFocus","SetForegroundWindow","BringWindowToTop","GetLastActivePopup","GetWindowPlacement","SetWindowPlacement","GetDCEx","GetSysColorBrush","OpenClipboard","CloseClipboard","EmptyClipboard","SetClipboardData","GetClipboardData","IsClipboardFormatAvailable","AddClipboardFormatListener","RemoveClipboardFormatListener","GetUpdateRgn","RedrawWindow","SetWindowOrgEx","OffsetWindowOrgEx","SetBrushOrgEx","SetDCBrushColor","DPtoLP","MoveToEx","LineTo","Rectangle","Ellipse","Polygon","Polyline","CreateRectRgnIndirect","CreateRectRgn","SelectClipRgn","ExcludeClipRect","IntersectClipRect","CombineRgn","GetClipRgn","RectVisible","SaveDC","RestoreDC","EncodePointer","DecodePointer","GetExitCodeProcess","RegisterApplicationRestart","UnregisterApplicationRestart","GetApplicationRestartSettings","PathMatchSpecW","PathCompactPathExW","PathCreateFromUrlW","EnumChildWindows","EnumThreadWindows","EnumDisplayMonitors","CallWindowProcW","SendDlgItemMessageW","SendMessageTimeoutW","UpdateWindow","BeginDeferWindowPos","DeferWindowPos","EndDeferWindowPos","AdjustWindowRectEx","SetLayeredWindowAttributes","SetCursor","ShowCursor","GetCursorPos","SetTimer","KillTimer","SetClipboardViewer","ChangeClipboardChain","LockWindowUpdate","GetScrollBarInfo","GetMenuBarInfo","TrackMouseEvent","CheckMenuRadioItem","FormatMessageW","FormatMessageA","GetFinalPathNameByHandleW","GetLongPathNameW","GetFileInformationByHandleEx","FindFirstFileExW","FindFirstStreamW","OpenProcess","QueryFullProcessImageNameW","CreateToolhelp32Snapshot","Process32FirstW","Process32NextW","SetEnvironmentVariableW","LCMapStringA","GetStringTypeExA","CancelIo","SetDIBits","GetDIBits","StretchDIBits","ExtCreatePen","GdiAlphaBlend","RoundRect","CoCreateGuid","StringFromGUID2","IsTextUnicode","_TrackMouseEvent","GetThemeColor","GetThemeFont","GetThemeBackgroundContentRect","EndBufferedAnimation","GetThemeTransitionDuration","DrawThemeParentBackground","GetThemePartSize","DrawThemeBackground","BufferedPaintRenderAnimation","BeginBufferedAnimation","DrawThemeTextEx","BufferedPaintStopAllAnimations","ImmGetContext","ImmGetCompositionStringW","ImmNotifyIME","ImmSetCandidateWindow","ImmSetCompositionStringW","ImmEscapeW","ImmSetCompositionWindow","ImmSetCompositionFontW","ImmReleaseContext","CryptAcquireContextW","CryptCreateHash","CryptHashData","CryptGetHashParam","CryptDestroyHash","CryptReleaseContext","ImageList_BeginDrag","ImageList_EndDrag","ImageList_DragEnter","ImageList_DragMove","ImageList_DragShowNolock","ImageList_GetIcon","ImageList_Draw","ImageList_GetImageInfo","DragQueryPoint","DragQueryFileW","DragFinish","AlphaBlend","ImageNtHeader","WaitForMultipleObjects","SleepEx","ReplaceFileW","ExitProcess","FreeLibraryAndExitThread","TerminateProcess","EnumSystemLocalesW","DrawFocusRect","ToAscii","ChangeWindowMessageFilterEx"];
static mut DIRECT_LOCK_INITS:u64=0;
static mut DIRECT_LOCK_PEAK:usize=0;
const DIRECT_FLS_LIMIT:usize=128;
const DIRECT_TLS_LIMIT:usize=1088;
#[derive(Clone,Copy)]struct DirectStorage{used:bool,value:u64,callback:u64}
const DIRECT_EMPTY_STORAGE:DirectStorage=DirectStorage{used:false,value:0,callback:0};
static mut DIRECT_FLS:[DirectStorage;DIRECT_FLS_LIMIT]=[DIRECT_EMPTY_STORAGE;DIRECT_FLS_LIMIT];
static mut DIRECT_TLS:[DirectStorage;DIRECT_TLS_LIMIT]=[DIRECT_EMPTY_STORAGE;DIRECT_TLS_LIMIT];
static mut DIRECT_FLS_ALLOCS:u64=0;
const DIRECT_VM_BASE:u64=HEAP+16*1024*1024;
const DIRECT_VM_PAGES:usize=4096;
// Wide, sparse guest-only aperture: reservation is metadata, not RAM.
// The shadow root retains supervisor identity mappings for kernel interrupts;
// only its own high branches contain new user mappings.
const DIRECT_HIGH_MIN:u64=8*1024*1024*1024;
const DIRECT_HIGH_END:u64=0x0000800000000000;
const DIRECT_HIGH_TABLES:usize=192;
const DIRECT_HIGH_PAGES:usize=4096;
static mut DIRECT_HIGH_ROOT:platform::Table=platform::Table([0;512]);
static mut DIRECT_HIGH_PDPT:platform::Table=platform::Table([0;512]);
static mut DIRECT_HIGH_PT:[platform::Table;DIRECT_HIGH_TABLES]=[const{platform::Table([0;512])};DIRECT_HIGH_TABLES];
static mut DIRECT_HIGH_USED:usize=0;
static mut DIRECT_HIGH_FRAME_VA:[u64;DIRECT_HIGH_PAGES]=[0;DIRECT_HIGH_PAGES];
static mut DIRECT_HIGH_RAW:*mut u8=ptr::null_mut();
static mut DIRECT_HIGH_RESERVES:u64=0;
static mut DIRECT_HIGH_COMMITS:u64=0;
static mut DIRECT_VM_MAX_REQUEST:u64=0;
static mut DIRECT_VM_FAILURES:u64=0;
const DIRECT_HEAP_HANDLE:u64=0x48450001;
#[derive(Clone,Copy)]struct DirectRegion{base:u64,pages:usize,protect:u32}
const DIRECT_EMPTY_REGION:DirectRegion=DirectRegion{base:0,pages:0,protect:0};
static mut DIRECT_REGIONS:[DirectRegion;64]=[DIRECT_EMPTY_REGION;64];
static mut DIRECT_PROTECT_OK:u64=0;
static mut DIRECT_LOAD_REQUESTS:u64=0;
static mut DIRECT_LOAD_SUCCESSES:u64=0;
static mut DIRECT_DYNAMIC_SUCCESSES:u64=0;
const DIRECT_KERNEL32_HANDLE:u64=0x48460000;
static mut DIRECT_KERNEL32_REFS:u32=1;
static mut DIRECT_KERNEL32_PINNED:bool=false;
const DIRECT_KERNELBASE_HANDLE:u64=0x48470000;
const DIRECT_BCRYPT_HANDLE:u64=0x48480000;
const DIRECT_ADVAPI_HANDLE:u64=0x48490000;
const DIRECT_NTDLL_HANDLE:u64=0x484a0000;
const DIRECT_WINMM_HANDLE:u64=0x484b0000;
const DIRECT_VERSION_HANDLE:u64=0x484c0000;
const DIRECT_GDI_HANDLE:u64=0x484d0000;
const DIRECT_SHLWAPI_HANDLE:u64=0x484e0000;
const DIRECT_USER32_HANDLE:u64=0x484f0000;
const DIRECT_SHELL32_HANDLE:u64=0x48600000;
const DIRECT_OLE32_HANDLE:u64=0x48610000;
const DIRECT_CNG_HANDLE:u64=0x48620000;
const DIRECT_DWM_HANDLE:u64=0x48630000;
const DIRECT_WINTRUST_HANDLE:u64=0x48640000;
const DIRECT_COMCTL_HANDLE:u64=0x48650000;
const DIRECT_UXTHEME_HANDLE:u64=0x48660000;
const FULL4_IMM_HANDLE:u64=0x48670000;
const FULL4_MSIMG_HANDLE:u64=0x48680000;
const FULL4_DBGHELP_HANDLE:u64=0x48690000;
static mut DIRECT_OTHER_REFS:[u32;19]=[1;19];
static mut DIRECT_OTHER_PINS:[bool;19]=[false;19];
static mut DIRECT_VERSION_CALLS:u64=0;
static mut DIRECT_VERSION_SUCCESSES:u64=0;
static mut DIRECT_PRODUCT_CALLS:u64=0;
static mut DIRECT_PRODUCT_OK:u64=0;
static mut DIRECT_ACL_OK:u64=0;
static mut DIRECT_MAPPING_OK:u64=0;
static mut DIRECT_DUPLICATE_OK:u64=0;
static mut DIRECT_MODULE_LOOKUP_OK:u64=0;
static mut DIRECT_GDI_OK:u64=0;
static mut DIRECT_FONT_CALLS:u64=0;
static mut DIRECT_FONT_CREATED:u64=0;
static mut DIRECT_TEXT_METRICS_OK:u64=0;
static mut DIRECT_TEXT_EXTENTS_OK:u64=0;
static mut DIRECT_FORMAT_OK:u64=0;
static mut DIRECT_PATH_REMOVE_OK:u64=0;
static mut DIRECT_BACKTRACE_OK:u64=0;
static mut DIRECT_BACKTRACE_MAX:u64=0;
#[no_mangle] static mut H5_DIRECT_NV:[u64;8]=[0;8];
#[no_mangle] static mut H5_DIRECT_FX:Fp=Fp([0;512]);
#[no_mangle] static mut H5_DIRECT_SWITCH:u64=0;
static mut DIRECT_INIT_ONCE_OK:u64=0;
static mut DIRECT_GDI:crate::compat_gdi::Store=crate::compat_gdi::Store::new();
static mut DIRECT_TIMER_CALLS:u64=0;
static mut DIRECT_TIMER_PERIODS:[u16;991]=[0;991];
static mut DIRECT_COMPANION_PROBE:bool=false;
static mut DIRECT_ATTACH_ACTIVE:bool=false;
static mut DIRECT_RANDOM_BYTES:u64=0;
static mut DIRECT_SRW_CALLS:u64=0;
static mut DIRECT_SRW_ACQUIRES:u64=0;
static mut DIRECT_STD:[u64;3]=[3,1,2];
static mut DIRECT_STD_MODE:[u32;3]=[7,3,3];
static mut DIRECT_STD_OPEN:[bool;3]=[true;3];
static mut DIRECT_STD_CALLS:u64=0;
static mut DIRECT_STD_VALID:u64=0;
static mut DIRECT_CP_OK:u64=0;
static mut DIRECT_SLIST_OK:u64=0;
static mut DIRECT_ERROR_MODE:u32=0;
static mut DIRECT_REG_CALLS:u64=0;
static mut DIRECT_REG_GET_CALLS:u64=0;
static mut DIRECT_REG_GET_OK:u64=0;
static mut DIRECT_USER_PATH_OK:u64=0;
static mut DIRECT_NT_LAST:u32=0;
static mut DIRECT_RTL_STRINGS:[u64;16]=[0;16];
static mut DIRECT_EXCEPTION_FILTER:u64=0;
static mut DIRECT_FILTER_CALLS:u64=0;
static mut DIRECT_ENV_BLOCKS:[(u64,bool);16]=[(0,false);16];
unsafe fn direct_storage_reset(){
    DIRECT_FLS=[DIRECT_EMPTY_STORAGE;DIRECT_FLS_LIMIT];
    DIRECT_TLS=[DIRECT_EMPTY_STORAGE;DIRECT_TLS_LIMIT];
    DIRECT_FLS_ALLOCS=0;
}
static mut DIRECT_PT:[platform::Table;5]=[const {platform::Table([0;512])};5];
pub unsafe fn set_direct_launcher(p:*const u8,n:usize){DIRECT_SOURCE=(p,n);}
const PE64_LARGE_BASE:u64=BASE+(PE64_LARGE_PD as u64)*0x200000;
const PE64_LARGE_DATA_RVA:u32=0x13000000;
static mut PE64_LARGE_ACTIVE:bool=false;
static mut PE64_LARGE_PT:[platform::Table;2]=[const {platform::Table([0;512])};2];
#[repr(align(4096))]struct Pe64LargeFrames([u8;3*4096]);
static mut PE64_LARGE_FRAMES:Pe64LargeFrames=Pe64LargeFrames([0;3*4096]);
const LIMIT:usize=2*1024*1024;
const CODEC_BASE:u64=BASE+18*0x200000;
const CODEC_FILE:&[u8]=include_bytes!("../target/hi5-fixture/7z.dll");
const CODEC_PIN:&[u8;32]=include_bytes!("../target/hi5-fixture/7z.dll.sha256");
#[repr(align(4096))]struct Pages([u8;LIMIT]);
static mut IMAGE:Pages=Pages([0;LIMIT]);
static mut CODEC_IMAGE:Pages=Pages([0;LIMIT]);
static mut CODEC_PT:platform::Table=platform::Table([0;512]);
static mut CODEC_SIZE:usize=0;
static mut CODEC_READY:bool=false;
static mut CODEC_PENDING:Option<(u64,u64,u64)>=None;
static mut DATA:Pages=Pages([0;LIMIT]);
static mut SEEN:[u8;LIMIT/8]=[0;LIMIT/8];
static mut PT0:platform::Table=platform::Table([0;512]);
static mut PT1:platform::Table=platform::Table([0;512]);
#[repr(align(16))]struct Fp([u8;512]);
#[no_mangle]static mut H5_TRIAL_FX:Fp=Fp([0;512]);
#[no_mangle]static mut H5_TRIAL_ACTIVE:u64=0;
#[no_mangle]static mut H5_TRIAL_STATUS:u64=0;
#[no_mangle]static mut H5_TRIAL_BUDGET:u64=0;
#[no_mangle]static mut H5_TRIAL_RSP:u64=0;
#[no_mangle]static mut H5_TRIAL_FAULT:u64=0;
#[no_mangle]static mut H5_TRIAL_RIP:u64=0;
const PIN:&[u8;32]=include_bytes!("../target/hi5-fixture/7zip.sha256");
pub const BUNDLED:&[u8]=include_bytes!("../target/hi5-fixture/7za.exe");
#[derive(Clone,Copy)]struct Api{dll:[u8;48],dn:usize,name:[u8;128],nn:usize,kind:u8}
const EMPTY:Api=Api{dll:[0;48],dn:0,name:[0;128],nn:0,kind:0};
const API_LIMIT:usize=464;
static mut APIS:[Api;API_LIMIT]=[EMPTY;API_LIMIT];
static mut ORIGINAL_GUI:bool=false;
static mut GUI_STARTUP_RESULT:u64=0;
#[no_mangle]static mut H5_GUEST_FRAME:[u64;10]=[0;10];
#[no_mangle]static mut H5_GUEST_NV:[u64;8]=[0;8];
#[no_mangle]static mut H5_GUEST_FX:Fp=Fp([0;512]);
#[no_mangle]static mut H5_RESUME:u64=0;
static mut LIVE_REQUEST:bool=false;
static mut LIVE:bool=false;
static mut LIVE_ROOT:u64=0;
static mut LIVE_LAST_CLICK:(u64,usize,u64)=(0,0,0);
static mut LIVE_MENU:u64=0;
// Snapshot of real desktop modifier input for the current dispatched message.
// The desktop exposes aggregate modifier state, not left/right identity or lock toggles.
static mut LIVE_MODIFIERS:u8=0;
static mut LIVE_KEY:u32=0;
// One guest thread, scoped apartment bookkeeping only. No COM activation or marshaling.
static mut COM_MODE:u32=0;
#[derive(Clone,Copy)]struct MessageBox{title:crate::winpanel::Text,body:[u16;1024],len:usize,buttons:[u32;3],count:usize,selected:usize,result:u32,flags:u32}
static mut MSG_BOX:Option<MessageBox>=None;
static mut MODAL_VIEW:(usize,usize)=(800,560);
static mut MODAL_SCRATCH:[u64;16]=[0;16];
unsafe fn modal_pending()->bool{MSG_BOX.is_some()||DIALOG.is_some()}
unsafe fn finish_notify(addr:u64){if !LIVE{return;}if modal_pending(){if let Some(slot)=(&mut *ptr::addr_of_mut!(MODAL_SCRATCH)).iter_mut().find(|p|**p==0){*slot=addr;}else{serial::line("H5K: COMPAT1041_NOTIFY_SCRATCH_RETAINED");}}else{release(addr);}}
#[derive(Clone,Copy)]struct DialogItem{h:u64,id:u32,kind:u16,style:u32,rect:[i32;4],text:crate::winpanel::Text}
struct ModalDialog{h:u64,proc:u64,owner:u64,focus:u64,sp:u64,rip:u64,cb:u64,title:crate::winpanel::Text,items:alloc::vec::Vec<DialogItem>,width:usize,height:usize,choice:u32,result:Option<u64>,waiting:bool}
static mut DIALOG:Option<ModalDialog>=None;
unsafe fn modal_replay(f:&mut Frame){
    f.rip-=2;f.rax=if LAST_API<208{LAST_API as u64}else{1024+LAST_API as u64};H5_TRIAL_STATUS=5;
}
fn message_buttons(flags:u32)->Option<([u32;3],usize,usize)>{
    // Modal buttons and standard informational icon types; unsupported flags fail explicitly.
    if flags&!0x0000037f!=0||!matches!(flags&0xf0,0|0x10|0x20|0x30|0x40){return None;}
    let (b,n)=match flags&15{0=>([1,0,0],1),1=>([1,2,0],2),2=>([3,4,5],3),3=>([6,7,2],3),4=>([6,7,0],2),5=>([4,2,0],2),6=>([2,10,11],3),_=>return None};
    let d=((flags>>8)&3)as usize;if d>=n{return None;}Some((b,n,d))
}
fn button_name(id:u32)->&'static str{match id{1=>"OK",2=>"Cancel",3=>"Abort",4=>"Retry",5=>"Ignore",6=>"Yes",7=>"No",10=>"Try again",11=>"Continue",_=>"Close"}}
unsafe fn message_box(f:&mut Frame,owner:u64,text:u64,title:u64,flags:u32){
    if let Some(m)=MSG_BOX{if m.result!=0{MSG_BOX=None;f.rax=m.result as u64;serial::metric("H5K: COMPAT1041_MESSAGE_RESULT=",f.rax);}else{modal_replay(f);}return;}
    if !GUI_ACTIVE||!LIVE_REQUEST{LAST=120;return;}if owner!=0&&GUI.rect(owner).is_none(){LAST=1400;return;}
    let Some((buttons,count,selected))=message_buttons(flags)else{LAST=50;serial::metric("H5K: COMPAT1041_MESSAGE_FLAGS_REJECTED=",flags as u64);return;};
    let Some(title)=panel_text(title)else{LAST=87;return;};
    let mut body=[0u16;1024];let len=if text==0{0}else{let Some(n)=c_len(text,true)else{LAST=87;return;};if n>=body.len(){LAST=122;return;}let Some(p)=phys(text,(n+1)*2,false)else{LAST=87;return;};for i in 0..n{body[i]=ptr::read_unaligned(p.add(i*2).cast::<u16>());}n};
    MSG_BOX=Some(MessageBox{title,body,len,buttons,count,selected,result:0,flags});
    serial::line("H5K: COMPAT1041_MESSAGE_VISIBLE");modal_replay(f);
}
// Bounded reader for standard and extended Win32 RT_DIALOG templates.
struct DialogReader<'a>{b:&'a[u8],at:usize}
impl DialogReader<'_>{
    fn word(&mut self)->Option<u16>{let v=u16at(self.b,self.at)?;self.at+=2;Some(v)}
    fn dword(&mut self)->Option<u32>{let v=u32at(self.b,self.at)?;self.at+=4;Some(v)}
    fn align(&mut self)->Option<()>{self.at=self.at.checked_add(3)?&!3;if self.at<=self.b.len(){Some(())}else{None}}
    fn field(&mut self)->Option<(u16,crate::winpanel::Text)>{let mut t=crate::winpanel::TEXT;let first=self.word()?;if first==0{return Some((0,t));}if first==0xffff{return Some((self.word()?,t));}let mut v=first;while v!=0{if t.len>=t.buf.len()-1{return None;}t.buf[t.len]=v;t.len+=1;v=self.word()?;}Some((0,t))}
    fn rect(&mut self)->Option<[i32;4]>{Some([self.word()? as i16 as i32,self.word()? as i16 as i32,self.word()? as i16 as i32,self.word()? as i16 as i32])}
}
struct DialogSpec{title:crate::winpanel::Text,width:usize,height:usize,items:alloc::vec::Vec<DialogItem>}
fn parse_dialog(b:&[u8])->Option<DialogSpec>{
    let mut r=DialogReader{b,at:0};let ex=u16at(b,0)==Some(1)&&u16at(b,2)==Some(0xffff);
    let style=if ex{r.at=4;r.dword()?;r.dword()?;r.dword()?}else{let s=r.dword()?;r.dword()?;s};
    let n=r.word()? as usize;let rect=r.rect()?;if n>24||rect[2]<=0||rect[3]<=0||rect[2]>400||rect[3]>300{return None;}
    let (menu,mt)=r.field()?;let (class,ct)=r.field()?;let (ord,title)=r.field()?;if menu!=0||mt.len!=0||class!=0||ct.len!=0||ord!=0{return None;}
    if style&0x40!=0{r.word()?;if ex{r.word()?;r.word()?;}let (font,_)=r.field()?;if font!=0{return None;}}
    let mut items=alloc::vec::Vec::new();
    for _ in 0..n{r.align()?;let style=if ex{r.dword()?;r.dword()?;r.dword()?}else{let v=r.dword()?;r.dword()?;v};let q=r.rect()?;let id=if ex{r.dword()?}else{r.word()? as u32};let (mut kind,cl)=r.field()?;let (ord,text)=r.field()?;
        if kind==0{let name=&cl.buf[..cl.len];for (s,k) in [("Button",0x80),("Edit",0x81),("Static",0x82)]{if s.encode_utf16().eq(name.iter().copied()){kind=k;break;}}}
        // Actual push buttons, single-line edits and ordinary static text only.
        if ord!=0||!matches!(kind,0x80|0x81|0x82)||kind==0x80&&!matches!(style&15,0|1)||kind==0x81&&style&0x24!=0||kind==0x82&&!matches!(style&31,0|1|2|0x0b|0x0c)||q[0]<0||q[1]<0||q[2]<0||q[3]<0||q[0]+q[2]>rect[2]+8||q[1]+q[3]>rect[3]+8{return None;}
        if r.word()?!=0{return None;}
        items.push(DialogItem{h:0,id,kind,style,rect:[q[0]*3/2,q[1]*3/2,q[2]*3/2,q[3]*3/2],text});
    }
    if !items.iter().any(|i|i.kind==0x80){return None;}
    Some(DialogSpec{title,width:(rect[2]*3/2)as usize,height:(rect[3]*3/2)as usize,items})
}
unsafe fn dialog_box(f:&mut Frame,module:u64,resource:u64,owner:u64,proc:u64){
    f.rax=u64::MAX;
    if !GUI_ACTIVE||!LIVE_REQUEST||DIALOG.is_some()||MSG_BOX.is_some(){LAST=120;return;}
    if module!=BASE||resource==0||resource>0xffff||!executable(proc)||owner!=0&&GUI.rect(owner).is_none()||f.rsp<STACK+256||f.rsp>TOP{LAST=87;return;}
    let Some(param)=arg(f,40)else{LAST=87;return;};
    serial::metric("H5K: COMPAT1041_DIALOG_RESOURCE=",resource);
    let image=core::slice::from_raw_parts(ptr::addr_of!(IMAGE.0).cast::<u8>(),IMAGE_SIZE);
    let Some((off,len))=image_resource(image,5,resource as u16)else{LAST=1814;return;};
    let Some(mut spec)=parse_dialog(&image[off..off+len])else{LAST=50;serial::line("H5K: COMPAT1041_DIALOG_TEMPLATE_UNSUPPORTED");return;};
    let atom=match GUI.atom(b"Hi5Modal").or_else(||GUI.register(b"Hi5Modal",proc)){Some(v)=>v,None=>{LAST=8;return;}};
    let control=match GUI.atom(b"Hi5ModalControl").or_else(||GUI.register(b"Hi5ModalControl",u64::MAX-16)){Some(v)=>v,None=>{LAST=8;return;}};
    let Some(h)=GUI.create_sync(atom,0,[0,0,spec.width as i32,spec.height as i32])else{LAST=8;return;};GUI.set_proc(h,proc);GUI.configure(h,0x10000000,0,0);
    for i in &mut spec.items{let Some(child)=GUI.create_sync(control,h,i.rect)else{GUI.discard_tree(h);LAST=8;return;};i.h=child;GUI.configure(child,i.style,0,i.id as u64);}
    let focus=GUI.focus();let first=spec.items.iter().find(|i|i.kind==0x81||i.kind==0x80).map_or(0,|i|i.h);GUI.set_focus(first);
    let cb=(f.rsp-96&!15)-8;if !write64(cb,AUX+0xea0){GUI.discard_tree(h);GUI.set_focus(focus);LAST=87;return;}
    DIALOG=Some(ModalDialog{h,proc,owner,focus,sp:f.rsp,rip:f.rip,cb,title:spec.title,items:spec.items,width:spec.width,height:spec.height,choice:0,result:None,waiting:false});
    f.rsp=cb;f.rip=proc;f.rcx=h;f.rdx=0x110;f.r8=first;f.r9=param;serial::line("H5K: COMPAT1041_DIALOG_INIT");
}
unsafe fn dialog_end(f:&mut Frame,h:u64,result:u64){if let Some(d)=DIALOG.as_mut(){if d.h==h{d.result=Some(result);f.rax=1;return;}}LAST=1400;}
unsafe fn dialog_return(f:&mut Frame){
    let Some(d)=DIALOG.as_mut()else{H5_TRIAL_STATUS=4;return;};
    if f.rip!=AUX+0xeaa||f.rsp!=d.cb+8{H5_TRIAL_STATUS=4;return;}
    if let Some(result)=d.result{let d=DIALOG.take().unwrap();GUI.discard_tree(d.h);GUI.set_focus(d.focus);f.rsp=d.sp;f.rip=d.rip;f.rax=result;serial::metric("H5K: COMPAT1041_DIALOG_RESULT=",result);return;}
    if d.choice!=0{let choice=d.choice;d.choice=0;d.waiting=false;let child=d.items.iter().find(|i|i.id==choice).map_or(0,|i|i.h);
        if !write64(d.cb,AUX+0xea0){H5_TRIAL_STATUS=4;return;}f.rsp=d.cb;f.rip=d.proc;f.rcx=d.h;f.rdx=0x111;f.r8=choice as u64;f.r9=child;return;}
    d.waiting=true;f.rip-=2;f.rax=261;H5_TRIAL_STATUS=5;serial::line("H5K: COMPAT1041_DIALOG_VISIBLE");
}
unsafe fn dialog_control(f:&mut Frame,h:u64,msg:u32,wp:u64,lp:u64)->bool{
    let Some(d)=DIALOG.as_mut()else{return false;};let Some(i)=d.items.iter_mut().find(|i|i.h==h)else{return false;};
    match msg{0xc=>{if let Some(t)=panel_text(lp){i.text=t;f.rax=1;}else{LAST=87;}},0xd=>{if let Some(n)=panel_text_out(i.text,lp,wp as usize){f.rax=n as u64;}else{LAST=87;}},0xe=>f.rax=i.text.len as u64,0x7|0x8|0xf|0x18=>{},_=>{LAST=50;serial::metric("H5K: COMPAT1041_DIALOG_CONTROL_UNSUPPORTED=",msg as u64);}}true
}
fn modal_origin(width:usize,height:usize,boxw:usize,boxh:usize)->(usize,usize){(width.saturating_sub(boxw)/2,height.saturating_sub(boxh)/2)}
unsafe fn modal_draw(c:&crate::ui::Canvas,x:usize,y:usize,width:usize,height:usize){
    MODAL_VIEW=(width,height);
    if let Some(m)=MSG_BOX{let bw=width.min(520);let bh=height.min(230);let (ox,oy)=modal_origin(width,height,bw,bh);let (ox,oy)=(x+ox,y+oy);c.rect(ox,oy,bw,bh,[240,240,240]);c.rect(ox,oy,bw,26,[22,63,106]);
        let title=alloc::string::String::from_utf16_lossy(&m.title.buf[..m.title.len]);c.text_limit(ox+8,oy+2,if title.is_empty(){"Windows application"}else{&title},[255,255,255],false,ox+bw);
        let body=alloc::string::String::from_utf16_lossy(&m.body[..m.len]);let cap=bw.saturating_sub(24).div_euclid(8).max(1);let mut line=alloc::string::String::new();let mut row=0;for ch in body.chars(){if ch=='\r'{continue;}if ch=='\n'||line.chars().count()>=cap{if row*20+70>=bh{break;}c.text_limit(ox+12,oy+38+row*20,&line,[0,0,0],false,ox+bw-8);row+=1;line.clear();if ch=='\n'{continue;}}line.push(ch);}if row*20+70<bh{c.text_limit(ox+12,oy+38+row*20,&line,[0,0,0],false,ox+bw-8);}
        let step=bw/m.count;for i in 0..m.count{let bx=ox+i*step+4;let by=oy+bh.saturating_sub(38);c.rect(bx,by,step.saturating_sub(8),30,if i==m.selected{[185,215,244]}else{[210,210,210]});c.text_limit(bx+6,by+4,button_name(m.buttons[i]),[0,0,0],false,bx+step.saturating_sub(8));}return;
    }
    if let Some(d)=DIALOG.as_ref(){let bw=d.width+20;let bh=d.height+46;let (ox,oy)=modal_origin(width,height,bw,bh);let (ox,oy)=(x+ox,y+oy);c.rect(ox,oy,bw.min(width),bh.min(height),[240,240,240]);c.rect(ox,oy,bw.min(width),26,[22,63,106]);let title=alloc::string::String::from_utf16_lossy(&d.title.buf[..d.title.len]);c.text_limit(ox+8,oy+2,&title,[255,255,255],false,(ox+bw).min(x+width));for i in &d.items{if i.style&0x10000000==0{continue;}let bx=ox+10+i.rect[0] as usize;let by=oy+30+i.rect[1] as usize;let w=(i.rect[2]as usize).min((x+width).saturating_sub(bx));let h=(i.rect[3]as usize).min((y+height).saturating_sub(by));if w==0||h==0{continue;}if i.kind!=0x82{c.rect(bx,by,w,h,if GUI.focus()==i.h{[185,215,244]}else if i.kind==0x81{[255,255,255]}else{[210,210,210]});}let t=alloc::string::String::from_utf16_lossy(&i.text.buf[..i.text.len]);c.text_limit(bx+2,by,&t,[0,0,0],false,bx+w);}}
}
unsafe fn modal_key(vk:u32,ch:Option<u8>)->bool{
    if let Some(mut m)=MSG_BOX{match vk{37=>m.selected=m.selected.saturating_sub(1),39=>m.selected=(m.selected+1).min(m.count-1),9=>m.selected=(m.selected+1)%m.count,13=>m.result=m.buttons[m.selected],27=>{if m.buttons[..m.count].contains(&2){m.result=2;}else if m.count==1{m.result=1;}},_=>{}}MSG_BOX=Some(m);if m.result!=0{live_pump();}return true;}
    if let Some(d)=DIALOG.as_mut(){if !d.waiting{return true;}let focus=GUI.focus();
        if vk==9{let v:alloc::vec::Vec<u64>=d.items.iter().filter(|i|i.kind!=0x82&&i.style&0x10000000!=0&&i.style&0x08000000==0).map(|i|i.h).collect();if !v.is_empty(){let next=v.iter().position(|h|*h==focus).map_or(0,|i|(i+1)%v.len());GUI.set_focus(v[next]);}return true;}
        let choice=if vk==27&&d.items.iter().any(|i|i.kind==0x80&&i.id==2){2}else if vk==13{d.items.iter().find(|i|i.kind==0x80&&i.h==focus).or_else(||d.items.iter().find(|i|i.kind==0x80&&i.style&15==1)).map_or(0,|i|i.id)}else{0};
        if choice!=0{d.choice=choice;live_pump();return true;}
        if let Some(i)=d.items.iter_mut().find(|i|i.h==focus&&i.kind==0x81){if vk==8{i.text.len=i.text.len.saturating_sub(1);}else if let Some(c)=ch.filter(|c|(32..127).contains(c)){if i.text.len<127{i.text.buf[i.text.len]=c as u16;i.text.len+=1;}}}return true;
    }false
}
unsafe fn modal_click(x:usize,y:usize)->bool{
    let (width,height)=MODAL_VIEW;
    if let Some(mut m)=MSG_BOX{let bw=width.min(520);let bh=height.min(230);let (ox,oy)=modal_origin(width,height,bw,bh);if x>=ox&&x<ox+bw&&y>=oy+bh.saturating_sub(38)&&y<oy+bh&&bw>=m.count{let i=((x-ox)/(bw/m.count)).min(m.count-1);m.result=m.buttons[i];MSG_BOX=Some(m);live_pump();}return true;}
    if let Some(d)=DIALOG.as_mut(){if !d.waiting{return true;}let (ox,oy)=modal_origin(width,height,d.width+20,d.height+46);if let Some(i)=d.items.iter().find(|i|{let bx=ox+10+i.rect[0]as usize;let by=oy+30+i.rect[1]as usize;i.style&0x10000000!=0&&i.style&0x08000000==0&&x>=bx&&x<bx+i.rect[2]as usize&&y>=by&&y<by+i.rect[3]as usize}){if i.kind==0x80{d.choice=i.id;live_pump();}else if i.kind==0x81{GUI.set_focus(i.h);}}return true;}false
}

static mut COM_REFS:u32=0;
unsafe fn com_init(reserved:u64,mode:u32)->u32{
    if reserved!=0||mode&!0xe!=0{return 0x80070057;}
    let apartment=mode&2;
    if COM_REFS!=0&&COM_MODE!=apartment{return 0x80010106;}
    if COM_REFS==u32::MAX{return 0x8007000e;}
    let result=if COM_REFS==0{0}else{1};COM_MODE=apartment;COM_REFS+=1;
    serial::metric("H5K: COMPAT1041_COM_REFS=",COM_REFS as u64);result
}
unsafe fn com_uninit(){if COM_REFS!=0{COM_REFS-=1;if COM_REFS==0{COM_MODE=0;}}}
unsafe fn volume_info(f:&mut Frame,x:u64,y:u64,z:u64,w:u64){
    if x!=0{let mut b=[0u8;16];let Some(n)=read_ascii(x,true,&mut b)else{LAST=123;return;};
        if !b[..n].eq_ignore_ascii_case(b"C:\\"){LAST=3;return;}}
    let (Some(max),Some(flags),Some(name),Some(cap))=(arg(f,40),arg(f,48),arg(f,56),arg(f,64))else{LAST=87;return;};
    let label=b"Hi5Compat";let fs_name=b"Hi5WinFS";
    for (at,count,text) in [(y,z as u32 as usize,label.as_slice()),(name,cap as u32 as usize,fs_name.as_slice())]{if at!=0{if count<=text.len(){LAST=234;return;}if phys(at,(text.len()+1)*2,true).is_none(){LAST=87;return;}}}
    for at in [w,max,flags]{if at!=0&&phys(at,4,true).is_none(){LAST=87;return;}}
    if y!=0{shell_write(y,label,true,z as u32 as usize);}if name!=0{shell_write(name,fs_name,true,cap as u32 as usize);}
    // Virtual C: drive, not physical disk geometry. Canonical case-folded names.
    for (at,v) in [(w,0x48354331),(max,96),(flags,0)]{if at!=0{write32(at,v);}}
    f.rax=1;serial::line("H5K: COMPAT1041_VOLUME_OK");
}
pub fn live_modifiers(shift:bool,ctrl:bool,alt:bool){unsafe{LIVE_MODIFIERS=(shift as u8)|((ctrl as u8)<<1)|((alt as u8)<<2);}}
fn key_state(vk:u32,mods:u8,key:u32)->u16{
    let down=match vk{0x10=>mods&1!=0,0x11=>mods&2!=0,0x12=>mods&4!=0,1..=254=>vk==key,_=>false};
    if down{0x8000}else{0}
}
#[derive(Clone,Copy)]struct LiveEnd{status:u64,exit:u32,error:u32,fault:u64,rip:u64,api:Api,detail:[u8;192],detail_len:usize}
static mut LIVE_END:Option<LiveEnd>=None;
pub fn live_exit_report()->Option<[alloc::string::String;3]>{unsafe{
    let e=LIVE_END?;
    let why=match e.status{1=>"Application exited",2=>"CPU fault",3=>"Execution timeout",4=>"Unsupported or rejected operation",_=>"Unexpected runtime stop"};
    let api=if e.api.nn==0{alloc::string::String::from("No API recorded")}else{alloc::format!("{}!{}",core::str::from_utf8(&e.api.dll[..e.api.dn]).unwrap_or("?"),core::str::from_utf8(&e.api.name[..e.api.nn]).unwrap_or("?"))};
    let detail=if e.detail_len==0{alloc::format!("RIP {:x} / fault {:x}",e.rip,e.fault)}else{alloc::format!("Detail: {}",core::str::from_utf8(&e.detail[..e.detail_len]).unwrap_or("?"))};
    Some([alloc::format!("{} (exit {}, Win32 error {})",why,e.exit,e.error),alloc::format!("Last API: {}",api),detail])
}}
#[derive(Clone,Copy)]struct GuiTimer{h:u64,id:u64,period:u64,due:u64}
const GUI_TIMER:GuiTimer=GuiTimer{h:0,id:0,period:0,due:0};
static mut GUI_TIMERS:[GuiTimer;16]=[GUI_TIMER;16];
#[derive(Clone,Copy)]struct PanelCall{mode:u8,h:u64,proc:u64,param:u64,sp:u64,rip:u64,cb:u64,scratch:u64,i:usize,j:usize}
static mut PANEL_CALL:Option<PanelCall>=None;
// PIDLs are opaque guest-owned records scoped to this process and its virtual C: drive.
#[derive(Clone,Copy)]struct ShellId{ptr:u64,folder:u32}
const SHELL_EMPTY:ShellId=ShellId{ptr:0,folder:0};
static mut SHELL_IDS:[ShellId;32]=[SHELL_EMPTY;32];
static mut SHELL_TASK:[u64;64]=[0;64];
// Logical desktop used by the isolated startup probe, not host display access.
static mut GUI_WORK_WIDTH:i32=800;static mut GUI_WORK_HEIGHT:i32=560;
const GUI_DIALOG_X:u32=6;const GUI_DIALOG_Y:u32=12;
static mut COMMON_INIT_SEEN:bool=false;
static mut PRNG:u32=1;
static mut N:usize=0;
static mut IMAGE_SIZE:usize=0;
static mut EXIT:u32=0;
static mut LAST:u32=0;
static mut APP_TYPE:u32=0;
pub const OUTPUT_CAP:usize=32768;
static mut OUT:[u8;OUTPUT_CAP]=[0;OUTPUT_CAP];
static mut OUT_LEN:usize=0;
#[derive(Clone,Copy)]struct Block{at:u64,len:usize,used:bool}
const FREE:Block=Block{at:0,len:0,used:false};
// Descriptor metadata lives in the kernel heap, not the guest data heap.
// Grow only as required; never reserve a huge array on the kernel stack.
const BLOCK_LIMIT:usize=65536;
static mut BLOCKS:alloc::vec::Vec<Block>=alloc::vec::Vec::new();
fn grow_block_records(blocks:&mut alloc::vec::Vec<Block>,need:usize)->bool{
    let free=blocks.iter().filter(|b|b.at==0).take(need).count();
    if free>=need{return true;}
    let old=blocks.len();let new=old.saturating_mul(2).max(256).min(BLOCK_LIMIT);
    if new-old<need-free||blocks.try_reserve_exact(new-old).is_err(){return false;}
    blocks.resize(new,FREE);true
}
static mut NEXT:u64=HEAP;
static mut FS:crate::trialfs::Fs=crate::trialfs::Fs::new();
static mut WORK:crate::trialfs::Fs=crate::trialfs::Fs::new();
static mut WORK_ACTIVE:bool=false;
static mut WORK_READY:bool=false;
static mut WORK_BACKUP:[u8;crate::trialfs::SNAP_CAP]=[0;crate::trialfs::SNAP_CAP];
static mut ARGC:u32=2;
static mut FIND:[Search;16]=[EMPTY_SEARCH;16];
#[derive(Clone,Copy)]struct Search{used:bool,pat:[u8;128],len:usize,cursor:usize}
const EMPTY_SEARCH:Search=Search{used:false,pat:[0;128],len:0,cursor:0};
static mut MATH_HANDLER:u64=0;
static mut CALLS:u64=0;
static mut LAST_API:usize=usize::MAX;
// Explicitly attached read-only private registry, reset at each trial boundary.
static mut PRIVATE_REG:Option<crate::wincompat::Registry>=None;
static mut LIVE_REG:Option<crate::live_registry::Session>=None;
struct RegistryMem64;
impl crate::live_registry::Memory for RegistryMem64{fn ptr(&self,a:u64,n:usize,w:bool)->Option<*mut u8>{unsafe{phys(a,n,w)}}}
unsafe fn shared_reg_call(f:&Frame,name:&str)->u32{
    let Some((op,wide))=crate::live_registry::operation(name)else{return 50;};
    let mut a=[0u64;9];a[..4].copy_from_slice(&[f.rcx,f.rdx,f.r8,f.r9]);
    for i in 4..crate::live_registry::argc(op){let Some(v)=arg(f,(i as u64+1)*8)else{return 87;};a[i]=v;}
    let Some(s)=LIVE_REG.as_mut()else{return 6;};
    let result=crate::live_registry::call(s,&RegistryMem64,op,wide,8,&a);
    if op==1{serial::metric("H5K: REG64_CREATE_RESULT=",result as u64);}result
}
pub fn shared_registry_probe(hive:crate::live_registry::Hive)->Result<crate::live_registry::Hive,&'static str>{unsafe{
    const EXE:&[u8]=include_bytes!("../target/hi5-fixture/registry64-read.exe");
    if !supported()||LIVE{return Err("Registry64 runtime unavailable");}reset();
    let result=(||->Result<crate::live_registry::Hive,&'static str>{
        let image=&mut *ptr::addr_of_mut!(IMAGE.0);let r=relocate::map_at(EXE,image,&mut *ptr::addr_of_mut!(SEEN),Some(BASE))?;
        IMAGE_SIZE=r.size;let mut ok=true;
        let report=imports::inspect_slots(EXE,|dll,symbol,slot|{
            let imports::Symbol::Name(name)=symbol else{ok=false;return;};
            if !(dll.eq_ignore_ascii_case("advapi32.dll")&&crate::live_registry::operation(name).is_some()||dll.eq_ignore_ascii_case("kernel32.dll")&&name=="ExitProcess"){ok=false;return;}
            let at=slot as usize;if at%8!=0||at.checked_add(8).is_none_or(|v|v>r.size){ok=false;return;}
            let Some(addr)=original_import(dll,symbol)else{ok=false;return;};image[at..at+8].copy_from_slice(&addr.to_le_bytes());
        })?;
        if !ok||report.delayed||report.functions==0||!map_fixture_pages(EXE,0,r.size){return Err("Registry64 binding");}
        LIVE_REG=Some(crate::live_registry::Session::new(hive));
        let status=enter(BASE+crate::pegraph::entry(EXE).ok_or("Registry64 entry")?as u64,100);
        serial::metric("H5K: REG64_PROBE_EXIT=",EXIT as u64);
        let s=LIVE_REG.take().ok_or("Registry64 session lost")?;
        if status!=1||EXIT!=73||!s.handles_closed(){return Err("Registry64 guest failed");}
        serial::line("H5K: REG64_PROBE_OK");Ok(s.hive)
    })();reset();result
}}
static mut REG_HANDLES:alloc::vec::Vec<(u64,alloc::string::String)>=alloc::vec::Vec::new();
static mut REG_NEXT:u64=0x60000000;
unsafe fn reg_open(f:&mut Frame,x:u64,y:u64,z:u64,w:u64)->u32{
    let root=x as u32;let base=match root{0x80000001=>"HKCU",0x80000002=>"HKLM",_=>return 6};
    if x!=root as u64&&x!=(root as i32 as i64)as u64{return 6;}
    let Some(out)=arg(f,40)else{return 87;};if z!=0||!write64(out,0){return 87;}
    if w&!0x20019!=0||w&1==0{return 5;}
    let mut b=[0u8;128];let Some(n)=read_ascii(y,true,&mut b)else{return 87;};
    let key=alloc::format!("{}/{}",base,core::str::from_utf8(&b[..n]).unwrap_or(""));
    let Some(reg)=PRIVATE_REG.as_ref()else{return 2;};
    match reg.has_key(&key){Ok(true)=>{},Ok(false)=>return 2,Err(_)=>return 87}
    if REG_HANDLES.len()>=16{return 4;}let h=REG_NEXT;REG_NEXT+=1;
    if !write64(out,h){return 87;}REG_HANDLES.push((h,key));0
}
unsafe fn reg_query(f:&mut Frame,x:u64,y:u64,z:u64,w:u64)->u32{
    let Some((_,key))=REG_HANDLES.iter().find(|v|v.0==x)else{return 6;};
    let Some(reg)=PRIVATE_REG.as_ref()else{return 6;};
    if z!=0{return 87;}let mut b=[0u8;64];let Some(n)=read_ascii(y,true,&mut b)else{return 87;};
    let v=match reg.get(key,core::str::from_utf8(&b[..n]).unwrap_or("")){Ok(Some(v))=>v,Ok(None)=>return 2,Err(_)=>return 87};
    let (ty,bytes)=match v{crate::wincompat::Value::Dword(v)=>(4,v.to_le_bytes().to_vec()),crate::wincompat::Value::String(s)=>{let mut out=alloc::vec::Vec::new();for c in s.encode_utf16().chain(core::iter::once(0)){out.extend_from_slice(&c.to_le_bytes());}(1,out)}};
    let (Some(data),Some(size))=(arg(f,40),arg(f,48))else{return 87;};
    let Some(p)=phys(size,4,true)else{return 87;};let cap=ptr::read_unaligned(p.cast::<u32>())as usize;
    if w!=0&&phys(w,4,true).is_none(){return 87;}
    if data!=0&&cap>=bytes.len()&&phys(data,bytes.len(),true).is_none(){return 87;}
    if w!=0{write32(w,ty);}write32(size,bytes.len()as u32);
    if data==0{return 0;}if cap<bytes.len(){return 234;}
    let Some(p)=phys(data,bytes.len(),true)else{return 87;};ptr::copy_nonoverlapping(bytes.as_ptr(),p,bytes.len());0
}
unsafe fn reg_close(h:u64)->u32{if let Some(i)=REG_HANDLES.iter().position(|v|v.0==h){REG_HANDLES.remove(i);0}else{6}}
pub fn registry_probe(reg:crate::wincompat::Registry)->bool{unsafe{
    if !supported()||LIVE{return false;}reset();PRIVATE_REG=Some(reg);
    if !shell_write(ENV+0x800,b"Software\\Hi5Fixture",true,64)||!shell_write(ENV+0x900,b"Version",true,32){reset();return false;}
    for (i,(name,kind)) in [("RegOpenKeyExW",92u8),("RegQueryValueExW",93),("RegCloseKey",247)].iter().enumerate(){let mut a=EMPTY;a.kind=*kind;a.dn=12;a.dll[..12].copy_from_slice(b"advapi32.dll");a.nn=name.len();a.name[..a.nn].copy_from_slice(name.as_bytes());APIS[i]=a;}N=3;
    // Hand-assembled position-fixed CPL3 fixture: open, size-query, read DWORD 42,
    // close and reject stale handle. No vendor binary or arbitrary script execution.
    let code=[0x53u8,0x48,0x83,0xec,0x40,0x48,0xbb,0x00,0x1a,0x20,0x00,0x01,0x00,0x00,0x00,0xb9,0x01,0x00,0x00,0x80,0x48,0xba,0x00,0x18,0x20,0x00,0x01,0x00,0x00,0x00,0x45,0x31,0xc0,0x41,0xb9,0x01,0x00,0x00,0x00,0x48,0x89,0x5c,0x24,0x28,0x31,0xc0,0xcd,0x81,0x85,0xc0,0x0f,0x85,0x95,0x00,0x00,0x00,0x48,0x8b,0x0b,0x48,0xba,0x00,0x19,0x20,0x00,0x01,0x00,0x00,0x00,0x45,0x31,0xc0,0x4c,0x8d,0x4b,0x08,0x48,0xc7,0x44,0x24,0x28,0x00,0x00,0x00,0x00,0x48,0x8d,0x43,0x0c,0x48,0x89,0x44,0x24,0x30,0xb8,0x01,0x00,0x00,0x00,0xcd,0x81,0x85,0xc0,0x75,0x64,0x83,0x7b,0x08,0x04,0x75,0x5e,0x83,0x7b,0x0c,0x04,0x75,0x58,0x48,0x8b,0x0b,0x48,0xba,0x00,0x19,0x20,0x00,0x01,0x00,0x00,0x00,0x45,0x31,0xc0,0x4c,0x8d,0x4b,0x08,0x48,0x8d,0x43,0x10,0x48,0x89,0x44,0x24,0x28,0x48,0x8d,0x43,0x0c,0x48,0x89,0x44,0x24,0x30,0xb8,0x01,0x00,0x00,0x00,0xcd,0x81,0x85,0xc0,0x75,0x27,0x83,0x7b,0x10,0x2a,0x75,0x21,0x48,0x8b,0x0b,0xb8,0x02,0x00,0x00,0x00,0xcd,0x81,0x85,0xc0,0x75,0x13,0x48,0x8b,0x0b,0xb8,0x02,0x00,0x00,0x00,0xcd,0x81,0x83,0xf8,0x06,0x75,0x04,0x31,0xc0,0xeb,0x05,0xb8,0x01,0x00,0x00,0x00,0x48,0x83,0xc4,0x40,0x5b,0xc3];
    ptr::copy_nonoverlapping(code.as_ptr(),ptr::addr_of_mut!(DATA.0).cast::<u8>(),code.len());
    let ok=enter(AUX,50)==1&&EXIT==0&&REG_HANDLES.is_empty();reset();ok
}}
static mut HELP_OK:bool=false;
static mut DETAIL:[u8;192]=[0;192];
static mut DETAIL_LEN:usize=0;
static mut ONEXIT:[u64;64]=[0;64];
static mut ONEXIT_LEN:usize=0;
#[derive(Clone,Copy)]struct Lock{at:u64,depth:u32,spin:u64}
const EMPTY_LOCK:Lock=Lock{at:0,depth:0,spin:0};
const LOCK_LIMIT:usize=1024;
static mut LOCKS:[Lock;LOCK_LIMIT]=[EMPTY_LOCK;LOCK_LIMIT];
static mut CONSOLE_MODE:u32=3;
static mut CTRL_HANDLER:u64=0;
// Compatibility identity, not the native OS version or a claim of complete Win7 support.
const WIN_MAJOR:u32=6;const WIN_MINOR:u32=1;const WIN_BUILD:u32=7601;
const WIN_VERSION:u32=(WIN_BUILD<<16)|(WIN_MINOR<<8)|WIN_MAJOR;
static mut FILE_OEM:bool=false;
// Private process token handles; no host credentials or privileges.
#[derive(Clone,Copy)]struct Token{handle:u64,access:u32}
const EMPTY_TOKEN:Token=Token{handle:0,access:0};
static mut TOKENS:[Token;16]=[EMPTY_TOKEN;16];
static mut TOKEN_NEXT:u64=0x10000;
// Process-local event handles. Blocking waits require a real scheduler.
#[derive(Clone,Copy)]struct Event{handle:u64,manual:bool,signaled:bool}
const EMPTY_EVENT:Event=Event{handle:0,manual:false,signaled:false};
static mut EVENTS:[Event;64]=[EMPTY_EVENT;64];
static mut EVENT_NEXT:u64=0x40000000;
static mut CLEANUP_ACTIVE:bool=false;
static mut DLL_POLICY:u32=0;
const MODULES:[&str;12]=["kernel32.dll","msvcrt.dll","advapi32.dll","oleaut32.dll","user32.dll","ntdll.dll","gdi32.dll","comctl32.dll","comdlg32.dll","ole32.dll","shell32.dll","uxtheme.dll"];
const MOD_BASE:u64=0x60000000;
#[derive(Clone,Copy)]#[repr(C)]struct Frame{rax:u64,rcx:u64,rdx:u64,r8:u64,r9:u64,rip:u64,cs:u64,flags:u64,rsp:u64,ss:u64}
global_asm!(r#"
.text
.global h5_cleanup_start
.global h5_cleanup_end
h5_cleanup_start:
    push rbx
    push rsi
    push rdi
    push r12
    sub rsp,40
    mov rbx,rcx
    mov rsi,rdx
    mov rdi,r8
    mov r12,r9
h5_cleanup_loop:
    test rsi,rsi
    jz h5_cleanup_done
    dec rsi
    mov rax,[rbx+rsi*8]
    call rax
    jmp h5_cleanup_loop
h5_cleanup_done:
    mov ecx,r12d
    mov edx,edi
    mov eax,257
    int 0x81
    add rsp,40
    pop r12
    pop rdi
    pop rsi
    pop rbx
    ret
h5_cleanup_end:
.global h5_initterm_start
.global h5_initterm_end
h5_initterm_start:
    push rbx
    push rsi
    sub rsp,40
    mov rbx,rcx
    mov rsi,rdx
h5_initterm_loop:
    cmp rbx,rsi
    jae h5_initterm_done
    mov rax,[rbx]
    add rbx,8
    test rax,rax
    jz h5_initterm_loop
    call rax
    jmp h5_initterm_loop
h5_initterm_done:
    add rsp,40
    pop rsi
    pop rbx
    ret
h5_initterm_end:
.global h5_trial_enter
h5_trial_enter:
    pushfq
    cli
    push rbx
    push rbp
    push rsi
    push rdi
    push r12
    push r13
    push r14
    push r15
    fxsave64 [rip + H5_TRIAL_FX]
    mov qword ptr [rip + H5_TRIAL_RSP], rsp
    cmp qword ptr [rip+H5_RESUME],0
    jne h5_guest_resume
    push 0x1b
    push rdx
    push 0x202
    push 0x23
    push rcx
    xor eax,eax
    xor ebx,ebx
    xor ecx,ecx
    xor edx,edx
    xor esi,esi
    xor edi,edi
    xor ebp,ebp
    xor r8d,r8d
    xor r9d,r9d
    xor r10d,r10d
    xor r11d,r11d
    xor r12d,r12d
    xor r13d,r13d
    xor r14d,r14d
    xor r15d,r15d
    iretq
h5_guest_resume:
    mov qword ptr [rip+H5_RESUME],0
    lea rax,[rip+H5_GUEST_FRAME]
    push qword ptr [rax+72]
    push qword ptr [rax+64]
    push qword ptr [rax+56]
    push qword ptr [rax+48]
    push qword ptr [rax+40]
    fxrstor64 [rip+H5_GUEST_FX]
    mov rbx,[rip+H5_GUEST_NV]
    mov rbp,[rip+H5_GUEST_NV+8]
    mov rsi,[rip+H5_GUEST_NV+16]
    mov rdi,[rip+H5_GUEST_NV+24]
    mov r12,[rip+H5_GUEST_NV+32]
    mov r13,[rip+H5_GUEST_NV+40]
    mov r14,[rip+H5_GUEST_NV+48]
    mov r15,[rip+H5_GUEST_NV+56]
    mov rcx,[rax+8]
    mov rdx,[rax+16]
    mov r8,[rax+24]
    mov r9,[rax+32]
    xor r10d,r10d
    xor r11d,r11d
    mov rax,[rax]
    iretq
.global h5_trial_return
h5_trial_return:
    cli
    cld
    mov rsp, qword ptr [rip + H5_TRIAL_RSP]
    fxrstor64 [rip + H5_TRIAL_FX]
    pop r15
    pop r14
    pop r13
    pop r12
    pop rdi
    pop rsi
    pop rbp
    pop rbx
    popfq
    ret
.global h5_trial_fault_error
h5_trial_fault_error:
    cmp qword ptr [rip+H5_X86_ACTIVE],1
    je h5_x86_fault_error
    cmp qword ptr [rip+H5_NATIVE_ACTIVE],1
    je h5_native_fault_error
    cmp qword ptr [rip + H5_TRIAL_ACTIVE],1
    jne h5_bad
    cmp qword ptr [rsp+16],0x23
    jne h5_bad
    mov rax,[rsp+8]
    mov [rip+H5_TRIAL_RIP],rax
    mov rax,cr2
    mov [rip+H5_TRIAL_FAULT],rax
    mov qword ptr [rip+H5_TRIAL_STATUS],2
    jmp h5_trial_return
.global h5_trial_fault_noerror
h5_trial_fault_noerror:
    cmp qword ptr [rip+H5_X86_ACTIVE],1
    je h5_x86_fault_noerror
    cmp qword ptr [rip+H5_NATIVE_ACTIVE],1
    je h5_native_fault_noerror
    cmp qword ptr [rip+H5_TRIAL_ACTIVE],1
    jne h5_bad
    cmp qword ptr [rsp+8],0x23
    jne h5_bad
    mov rax,[rsp]
    mov [rip+H5_TRIAL_RIP],rax
    mov qword ptr [rip+H5_TRIAL_STATUS],2
    jmp h5_trial_return
.global h5_trial_sys
h5_trial_sys:
    cmp qword ptr [rip+H5_X86_ACTIVE],1
    je h5_x86_fault_noerror
    cmp qword ptr [rip+H5_NATIVE_ACTIVE],1
    je h5_native_fault_noerror
    cmp qword ptr [rip+H5_TRIAL_ACTIVE],1
    jne h5_bad
    cmp qword ptr [rsp+8],0x23
    jne h5_bad
    cld
    push r9
    push r8
    push rdx
    push rcx
    push rax
    mov [rip+H5_DIRECT_NV],rbx
    mov [rip+H5_DIRECT_NV+8],rbp
    mov [rip+H5_DIRECT_NV+16],rsi
    mov [rip+H5_DIRECT_NV+24],rdi
    mov [rip+H5_DIRECT_NV+32],r12
    mov [rip+H5_DIRECT_NV+40],r13
    mov [rip+H5_DIRECT_NV+48],r14
    mov [rip+H5_DIRECT_NV+56],r15
    fxsave64 [rip+H5_DIRECT_FX]
    mov qword ptr [rip+H5_DIRECT_SWITCH],0
    mov rcx,rsp
    sub rsp,32
    call h5_trial_dispatch
    add rsp,32
    cmp qword ptr [rip+H5_DIRECT_SWITCH],1
    jne h5_direct_no_switch
    mov rbx,[rip+H5_DIRECT_NV]
    mov rbp,[rip+H5_DIRECT_NV+8]
    mov rsi,[rip+H5_DIRECT_NV+16]
    mov rdi,[rip+H5_DIRECT_NV+24]
    mov r12,[rip+H5_DIRECT_NV+32]
    mov r13,[rip+H5_DIRECT_NV+40]
    mov r14,[rip+H5_DIRECT_NV+48]
    mov r15,[rip+H5_DIRECT_NV+56]
h5_direct_no_switch:
    fxrstor64 [rip+H5_DIRECT_FX]
    cmp qword ptr [rip+H5_TRIAL_STATUS],5
    jne h5_guest_no_yield
    mov [rip+H5_GUEST_NV],rbx
    mov [rip+H5_GUEST_NV+8],rbp
    mov [rip+H5_GUEST_NV+16],rsi
    mov [rip+H5_GUEST_NV+24],rdi
    mov [rip+H5_GUEST_NV+32],r12
    mov [rip+H5_GUEST_NV+40],r13
    mov [rip+H5_GUEST_NV+48],r14
    mov [rip+H5_GUEST_NV+56],r15
    fxsave64 [rip+H5_GUEST_FX]
    mov rsi,rsp
    lea rdi,[rip+H5_GUEST_FRAME]
    mov ecx,10
    rep movsq
    jmp h5_trial_return
h5_guest_no_yield:
    cmp qword ptr [rip+H5_TRIAL_STATUS],0
    jne h5_trial_return
    pop rax
    pop rcx
    pop rdx
    pop r8
    pop r9
    iretq
"#);
extern "efiapi"{fn h5_cleanup_start();fn h5_cleanup_end();fn h5_initterm_start();fn h5_initterm_end();fn h5_trial_enter(ip:u64,sp:u64);fn h5_trial_sys();fn h5_trial_fault_error();fn h5_trial_fault_noerror();}
pub unsafe fn install_gates(){
    for v in [0,1,4,5,6,7,16,19]{platform::gate(v,h5_trial_fault_noerror as usize,0x8e);}
    for v in [10,11,12,13,17,21]{platform::gate(v,h5_trial_fault_error as usize,0x8e);}
    platform::gate(129,h5_trial_sys as usize,0xee);
}
unsafe fn msr(n:u32)->u64{let a:u32;let d:u32;asm!("rdmsr",in("ecx")n,out("eax")a,out("edx")d,options(nostack));(d as u64)<<32|a as u64}
unsafe fn set_msr(n:u32,v:u64){asm!("wrmsr",in("ecx")n,in("eax")v as u32,in("edx")(v>>32)as u32,options(nostack));}
unsafe fn nx_available()->bool{__cpuid(0x80000000).eax>=0x80000001&&__cpuid(0x80000001).edx&(1<<20)!=0}
unsafe fn flush(){let x=cpu::cr3();asm!("mov cr3, {}",in(reg)x,options(nostack,preserves_flags));}
fn u32at(b:&[u8],p:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(p..p.checked_add(4)?)?.try_into().ok()?))}
fn u16at(b:&[u8],p:usize)->Option<u16>{Some(u16::from_le_bytes(b.get(p..p.checked_add(2)?)?.try_into().ok()?))}
unsafe fn phys(v:u64,n:usize,write:bool)->Option<*mut u8>{
    let end=v.checked_add(n as u64)?;if n==0{return None;}
    if DIRECT_ACTIVE&&v>=DIRECT_HIGH_MIN&&end<=DIRECT_HIGH_END{return direct_high_phys(v,n,write);}
    if DIRECT_ACTIVE&&DIRECT_CORE_ACTIVE{
        let (raw,size)=DIRECT_CORE_BACKING;
        if !raw.is_null()&&v>=DIRECT_CORE_BASE&&end<=DIRECT_CORE_BASE+size as u64{
            let start=(v-DIRECT_CORE_BASE)as usize;let last=(end-DIRECT_CORE_BASE-1)as usize;
            for i in start/4096..=last/4096{
                let e=ptr::addr_of!(DIRECT_CORE_PT).cast::<u64>().add(i).read();
                if e&5!=5||write&&e&2==0{return None;}
            }
            return Some(raw.add(start));
        }
    }
    if DIRECT_ACTIVE&&DIRECT_SHARED_ACTIVE{
        let (raw,size)=DIRECT_SHARED_BACKING;
        if !raw.is_null()&&v>=DIRECT_SHARED_BASE&&end<=DIRECT_SHARED_BASE+size as u64{
            let start=(v-DIRECT_SHARED_BASE)as usize;let last=(end-DIRECT_SHARED_BASE-1)as usize;
            for i in start/4096..=last/4096{
                let e=ptr::addr_of!(DIRECT_SHARED_PT).cast::<u64>().add(i).read();
                if e&5!=5||write&&e&2==0{return None;}
            }
            return Some(raw.add(start));
        }
    }
    if DIRECT_ACTIVE{
        let (raw,size)=DIRECT_BACKING;
        if !raw.is_null()&&v>=DIRECT_BASE&&end<=DIRECT_BASE+size as u64{
            let start=(v-DIRECT_BASE)as usize;let last=(end-DIRECT_BASE-1)as usize;
            for i in start/4096..=last/4096{
                let e=ptr::addr_of!(DIRECT_PT).cast::<u64>().add(i).read();
                if e&5!=5||write&&e&2==0{return None;}
            }
            return Some(raw.add(start));
        }
    }
    if v>=HEAP&&end<=HEAP_END{
        if DIRECT_ACTIVE{
            let table=ptr::addr_of!(HEAP_PT).cast::<u64>();
            for i in ((v-HEAP)/4096)as usize..=((end-HEAP-1)/4096)as usize{
                let e=table.add(i).read();if e&5!=5||write&&e&2==0{return None;}
            }
        }
        return Some(ptr::addr_of_mut!(HEAP_DATA.0).cast::<u8>().add((v-HEAP)as usize));
    }
    let (base,table,raw)=if v>=BASE&&end<=BASE+IMAGE_SIZE as u64{(BASE,ptr::addr_of!(PT0.0).cast::<u64>(),ptr::addr_of_mut!(IMAGE.0).cast::<u8>())}
        else if v>=CODEC_BASE&&end<=CODEC_BASE+CODEC_SIZE as u64{(CODEC_BASE,ptr::addr_of!(CODEC_PT.0).cast::<u64>(),ptr::addr_of_mut!(CODEC_IMAGE.0).cast::<u8>())}
        else if v>=AUX&&end<=AUX+LIMIT as u64{(AUX,ptr::addr_of!(PT1.0).cast::<u64>(),ptr::addr_of_mut!(DATA.0).cast::<u8>())}else{return None;};
    let start=(v-base)as usize;let last=(end-base-1)as usize;
    for i in start/4096..=last/4096{let e=table.add(i).read();if e&5!=5||write&&e&2==0{return None;}}
    Some(raw.add(start))
}
unsafe fn executable(v:u64)->bool{
    if v>=CODEC_BASE&&v<CODEC_BASE+CODEC_SIZE as u64{let i=((v-CODEC_BASE)/4096)as usize;let p=ptr::addr_of!(CODEC_PT.0).cast::<u64>().add(i).read();return p&5==5&&p&NX==0;}
    if v<BASE||v>=BASE+IMAGE_SIZE as u64{return false;}
    let i=((v-BASE)/4096)as usize;let p=ptr::addr_of!(PT0.0).cast::<u64>().add(i).read();p&5==5&&p&NX==0
}
unsafe fn write32(v:u64,x:u32)->bool{if let Some(p)=phys(v,4,true){ptr::write_unaligned(p.cast(),x);true}else{false}}
unsafe fn write64(v:u64,x:u64)->bool{if let Some(p)=phys(v,8,true){ptr::write_unaligned(p.cast(),x);true}else{false}}
unsafe fn c_len(v:u64,wide:bool)->Option<usize>{let step=if wide{2}else{1};for n in 0..65536usize{let p=phys(v.checked_add((n*step)as u64)?,step,false)?;if if wide{ptr::read_unaligned(p.cast::<u16>())==0}else{*p==0}{return Some(n);}}None}
unsafe fn allocate(n:usize)->u64{allocate_aligned(n,16)}
unsafe fn allocate_aligned(n:usize,align:u64)->u64{
    let Some(n)=n.max(1).checked_add(15).map(|x|x&!15)else{return 0;};
    let blocks=&mut *ptr::addr_of_mut!(BLOCKS);
    // Find best-fit free range with correct alignment. Split when descriptors permit.
    let mut best=None;let mut best_len=usize::MAX;
    for (i,b) in blocks.iter().enumerate(){
        if b.used||b.at==0{continue;}
        let Some(at)=b.at.checked_add(align-1).map(|v|v&!(align-1))else{continue;};
        if at.checked_add(n as u64).is_some_and(|end|end<=b.at+b.len as u64)&&b.len<best_len{best=Some((i,at));best_len=b.len;if best_len==n{break;}}
    }
    if let Some((i,at))=best{
        let b=blocks[i];let prefix=(at-b.at)as usize;let suffix=b.len-prefix-n;
        if grow_block_records(blocks,(prefix!=0)as usize+(suffix!=0)as usize){
            blocks[i]=Block{at,len:n,used:true};
            for (p,len) in [(b.at,prefix),(at+n as u64,suffix)]{if len!=0{if let Some(slot)=blocks.iter_mut().find(|v|v.at==0){*slot=Block{at:p,len,used:false};}}}
            return at;
        }
        if prefix==0{blocks[i].used=true;return at;}
    }
    let Some(at)=NEXT.checked_add(align-1).map(|v|v&!(align-1))else{return 0;};
    if !grow_block_records(blocks,1+(at>NEXT)as usize){serial::metric("H5K: TRIAL_ALLOC_RECORDS_EXHAUSTED=",n as u64);return 0;}
    let Some(i)=blocks.iter().position(|b|b.at==0)else{return 0;};
    if at.checked_add(n as u64).map_or(true,|x|x>if DIRECT_ACTIVE{DIRECT_VM_BASE}else{HEAP_END}){serial::metric("H5K: TRIAL_ALLOC_OOM_BYTES=",n as u64);return 0;}
    if at>NEXT{if let Some(j)=blocks.iter().enumerate().find(|(j,b)|*j!=i&&b.at==0).map(|(j,_)|j){blocks[j]=Block{at:NEXT,len:(at-NEXT)as usize,used:false};}}
    NEXT=at+n as u64;blocks[i]=Block{at,len:n,used:true};at
}
unsafe fn release(v:u64)->bool{
    if v==0{return true;}let blocks=&mut *ptr::addr_of_mut!(BLOCKS);
    let Some(i)=blocks.iter().position(|b|b.at==v&&b.used)else{return false;};blocks[i].used=false;
    if let Some(slot)=(&mut *ptr::addr_of_mut!(DIRECT_SID_ALLOCS)).iter_mut().find(|p|**p==v){*slot=0;}
    loop{
        let a=blocks[i];let Some(j)=blocks.iter().enumerate().find(|(j,b)|*j!=i&&!b.used&&b.at!=0&&(b.at+b.len as u64==a.at||a.at+a.len as u64==b.at)).map(|(j,_)|j)else{break;};
        let b=blocks[j];blocks[i]=Block{at:a.at.min(b.at),len:a.len+b.len,used:false};blocks[j]=FREE;
    }
    let a=blocks[i];if a.at+a.len as u64==NEXT{NEXT=a.at;blocks[i]=FREE;}true
}
unsafe fn detail(d:&[u8],n:&[u8]){
    let p=ptr::addr_of_mut!(DETAIL).cast::<u8>();let a=d.len().min(48);let b=n.len().min(128);
    ptr::copy_nonoverlapping(d.as_ptr(),p,a);p.add(a).write(b'!');ptr::copy_nonoverlapping(n.as_ptr(),p.add(a+1),b);DETAIL_LEN=a+1+b;
}
// Windows processor-feature IDs; only advertise features enabled in this trial.
fn processor_feature(id:u32)->bool{unsafe{
    let a=__cpuid(1);
    let ext=__cpuid(0x80000000).eax;
    let cr4:u64;asm!("mov {},cr4",out(reg)cr4,options(nostack,preserves_flags));
    let sse=cr4&(1<<9)!=0;
    match id{
        2=>a.edx&(1<<8)!=0,3=>a.edx&(1<<23)!=0,6=>sse&&a.edx&(1<<25)!=0,
        7=>ext>=0x80000001&&__cpuid(0x80000001).edx&(1<<31)!=0,
        8=>a.edx&(1<<4)!=0,9=>true,10=>sse&&a.edx&(1<<26)!=0,
        12=>nx_available(),13=>sse&&a.ecx&1!=0,14=>a.ecx&(1<<13)!=0,
        36=>sse&&a.ecx&(1<<9)!=0,37=>sse&&a.ecx&(1<<19)!=0,38=>sse&&a.ecx&(1<<20)!=0,
        // XSAVE/AVX, FSGSBASE, fast-fail ABI, ARM, unknown IDs: not enabled/supported.
        _=>false
    }
}}
unsafe fn lock_sync(v:Lock)->bool{
    let Some(p)=phys(v.at,40,true)else{return false;};
    ptr::write_bytes(p,0,40);
    ptr::write_unaligned(p.add(8).cast::<i32>(),v.depth as i32-1);
    ptr::write_unaligned(p.add(12).cast::<u32>(),v.depth);
    ptr::write_unaligned(p.add(16).cast::<u64>(),if v.depth!=0{1}else{0});
    ptr::write_unaligned(p.add(32).cast::<u64>(),v.spin);true
}
unsafe fn lock_op(v:u64,op:u8,spin:u64)->bool{
    if v==0||v%8!=0||phys(v,40,true).is_none(){return false;}
    let ls=&mut *ptr::addr_of_mut!(LOCKS);
    if op==0{
        if ls.iter().any(|l|l.at==v){return false;}
        let Some(l)=ls.iter_mut().find(|l|l.at==0)else{return false;};
        *l=Lock{at:v,depth:0,spin};return lock_sync(*l);
    }
    let Some(l)=ls.iter_mut().find(|l|l.at==v)else{return false;};
    match op{
        1=>{if l.depth>=0x7ffffffe{return false;}l.depth+=1;lock_sync(*l)},
        2=>{if l.depth==0{return false;}l.depth-=1;lock_sync(*l)},
        3=>{if l.depth!=0{return false;}let p=phys(v,40,true).unwrap();ptr::write_bytes(p,0,40);*l=EMPTY_LOCK;true},
        _=>false
    }
}
unsafe fn version_info(v:u64,wide:bool)->bool{
    let Some(p)=phys(v,4,false)else{return false;};
    let len=ptr::read_unaligned(p.cast::<u32>())as usize;
    let basic=if wide{276}else{148};if len!=basic&&len!=basic+8{return false;}
    let Some(p)=phys(v,len,true)else{return false;};
    ptr::write_bytes(p,0,len);for(i,n)in [len as u32,WIN_MAJOR,WIN_MINOR,WIN_BUILD,2].iter().enumerate(){ptr::write_unaligned(p.add(4*i).cast::<u32>(),*n);}
    if len==basic+8{p.add(basic+6).write(1);} // workstation, no claimed service pack
    true
}
const CP437:[u16;128]=[0xc7,0xfc,0xe9,0xe2,0xe4,0xe0,0xe5,0xe7,0xea,0xeb,0xe8,0xef,0xee,0xec,0xc4,0xc5,0xc9,0xe6,0xc6,0xf4,0xf6,0xf2,0xfb,0xf9,0xff,0xd6,0xdc,0xa2,0xa3,0xa5,0x20a7,0x192,0xe1,0xed,0xf3,0xfa,0xf1,0xd1,0xaa,0xba,0xbf,0x2310,0xac,0xbd,0xbc,0xa1,0xab,0xbb,0x2591,0x2592,0x2593,0x2502,0x2524,0x2561,0x2562,0x2556,0x2555,0x2563,0x2551,0x2557,0x255d,0x255c,0x255b,0x2510,0x2514,0x2534,0x252c,0x251c,0x2500,0x253c,0x255e,0x255f,0x255a,0x2554,0x2569,0x2566,0x2560,0x2550,0x256c,0x2567,0x2568,0x2564,0x2565,0x2559,0x2558,0x2552,0x2553,0x256b,0x256a,0x2518,0x250c,0x2588,0x2584,0x258c,0x2590,0x2580,0x3b1,0xdf,0x393,0x3c0,0x3a3,0x3c3,0xb5,0x3c4,0x3a6,0x398,0x3a9,0x3b4,0x221e,0x3c6,0x3b5,0x2229,0x2261,0xb1,0x2265,0x2264,0x2320,0x2321,0xf7,0x2248,0xb0,0x2219,0xb7,0x221a,0x207f,0xb2,0x25a0,0xa0];
const CP1252:[u16;32]=[0x20ac,0x81,0x201a,0x192,0x201e,0x2026,0x2020,0x2021,0x2c6,0x2030,0x160,0x2039,0x152,0x8d,0x17d,0x8f,0x90,0x2018,0x2019,0x201c,0x201d,0x2022,0x2013,0x2014,0x2dc,0x2122,0x161,0x203a,0x153,0x9d,0x17e,0x178];
fn codepage(cp:u32)->Option<u32>{match cp{0|3|1252=>Some(1252),1|437=>Some(437),65001=>Some(65001),_=>None}}
fn legacy_decode(cp:u32,v:u8)->u16{
    if cp==437&&v>=128{CP437[(v-128)as usize]}else if cp==1252&&(128..160).contains(&v){CP1252[(v-128)as usize]}else{v as u16}
}
fn legacy_encode(cp:u32,c:char)->Option<u8>{
    let v=c as u32;if v<128{return Some(v as u8);}
    if cp==437{CP437.iter().position(|n|*n as u32==v).map(|i|(128+i)as u8)}
    else if (160..=255).contains(&v){Some(v as u8)}else{CP1252.iter().position(|n|*n as u32==v).map(|i|(128+i)as u8)}
}
fn nls_failure(name:&str,cp:u32,flags:u32,error:u32){
    unsafe{LAST=error;}
    serial::write("H5K: TRIAL_NLS_FAILURE|");serial::line(name);
    serial::metric("H5K: TRIAL_NLS_CP=",cp as u64);serial::metric("H5K: TRIAL_NLS_FLAGS=",flags as u64);serial::metric("H5K: TRIAL_NLS_ERROR=",error as u64);
}
unsafe fn mb_to_wide(f:&mut Frame,x:u64,y:u64,z:u64,w:u64){
    let flags=y as u32;let fail=|e|nls_failure("MultiByteToWideChar",x as u32,flags,e);
    let Some(cp)=codepage(x as u32)else{fail(87);return;};if flags&!8!=0{fail(1004);return;}
    let count=w as u32 as i32;
    let n=if count==-1{match c_len(z,false){Some(n)=>n+1,None=>{fail(87);return;}}}else if count>0{count as usize}else{fail(87);return;};
    if n>65536{fail(87);return;}let Some(p)=phys(z,n,false)else{fail(87);return;};
    let bytes=core::slice::from_raw_parts(p,n);
    let utf=if cp==65001{match core::str::from_utf8(bytes){Ok(s)=>Some(s),Err(_)=>{fail(1113);return;}}}else{None};
    let need=if let Some(s)=utf{s.encode_utf16().count()}else{n};
    let Some(dst)=arg(f,40)else{fail(87);return;};let Some(cap)=arg(f,48).map(|v|v as u32 as i32)else{fail(87);return;};
    if cap==0{f.rax=need as u64;return;}if cap<0{fail(87);return;}if (cap as usize)<need{fail(122);return;}
    let Some(q)=phys(dst,need*2,true)else{fail(87);return;};
    if dst<z+n as u64&&z<dst+(need*2)as u64{fail(87);return;}
    if let Some(s)=utf{for(i,c)in s.encode_utf16().enumerate(){ptr::write_unaligned(q.add(i*2).cast::<u16>(),c);}}
    else{for(i,c)in bytes.iter().enumerate(){ptr::write_unaligned(q.add(i*2).cast::<u16>(),legacy_decode(cp,*c));}}
    f.rax=need as u64;
}
unsafe fn wide_to_mb(f:&mut Frame,x:u64,y:u64,z:u64,w:u64){
    let flags=y as u32;let fail=|e|nls_failure("WideCharToMultiByte",x as u32,flags,e);
    let Some(cp)=codepage(x as u32)else{fail(87);return;};
    if cp==65001&&flags&!0x80!=0||cp!=65001&&flags&!0x400!=0{fail(1004);return;}
    let count=w as u32 as i32;let n=if count==-1{match c_len(z,true){Some(n)=>n+1,None=>{fail(87);return;}}}else if count>0{count as usize}else{fail(87);return;};
    if n>65536{fail(87);return;}let Some(p)=phys(z,n*2,false)else{fail(87);return;};
    let (Some(dst),Some(cap),Some(default),Some(used))=(arg(f,40),arg(f,48).map(|v|v as u32 as i32),arg(f,56),arg(f,64))else{fail(87);return;};
    if cp==65001&&(default!=0||used!=0)||cap<0{fail(87);return;}
    let fallback=if default==0{b'?'}else{let Some(q)=phys(default,1,false)else{fail(87);return;};*q};
    if used!=0&&phys(used,4,true).is_none(){fail(87);return;}
    let src=||core::char::decode_utf16((0..n).map(|i|ptr::read_unaligned(p.add(i*2).cast::<u16>())));
    let mut need=0usize;let mut substituted=false;
    for item in src(){
        let c=match item{Ok(c)=>c,Err(_)=>{if cp==65001&&flags&0x80!=0{fail(1113);return;}core::char::REPLACEMENT_CHARACTER}};
        if cp==65001{need+=c.len_utf8();}else{need+=1;if legacy_encode(cp,c).is_none(){substituted=true;}}
    }
    if cap==0{if used!=0{write32(used,substituted as u32);}f.rax=need as u64;return;}
    if (cap as usize)<need{fail(122);return;}
    let Some(q)=phys(dst,need,true)else{fail(87);return;};
    if dst<z+(n*2)as u64&&z<dst+need as u64||used!=0&&used<dst+need as u64&&dst<used+4{fail(87);return;}
    let mut i=0;
    for item in src(){
        let c=item.unwrap_or(core::char::REPLACEMENT_CHARACTER);
        if cp==65001{let mut b=[0u8;4];let s=c.encode_utf8(&mut b);ptr::copy_nonoverlapping(s.as_ptr(),q.add(i),s.len());i+=s.len();}
        else{q.add(i).write(legacy_encode(cp,c).unwrap_or(fallback));i+=1;}
    }
    if used!=0{write32(used,substituted as u32);}f.rax=need as u64;
}
unsafe fn nls_test()->bool{
    let src=ENV+0x800;let dst=ENV+0x840;let fallback=ENV+0x880;let used=ENV+0x884;let stack=STACK+0x100;
    let Some(p)=phys(src,8,true)else{return false;};for(i,c)in [0x41u16,0x00e9,0x20ac,0].iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*c);}
    let Some(q)=phys(fallback,1,true)else{return false;};q.write(b'!');
    let mut frame=Frame{rax:0,rcx:0,rdx:0,r8:0,r9:0,rip:0,cs:0,flags:0,rsp:stack,ss:0};
    // Exact two-pass pattern used by upstream 7-Zip: null/default args on sizing,
    // caller-provided default character and BOOL on the legacy output pass.
    if !write64(stack+40,0)||!write64(stack+48,0)||!write64(stack+56,0)||!write64(stack+64,0){return false;}
    wide_to_mb(&mut frame,437,0,src,3);if frame.rax!=3{return false;}
    if !write64(stack+40,dst)||!write64(stack+48,3)||!write64(stack+56,fallback)||!write64(stack+64,used){return false;}
    frame.rax=0;wide_to_mb(&mut frame,437,0,src,3);
    let Some(q)=phys(dst,3,false)else{return false;};let Some(u)=phys(used,4,false)else{return false;};
    if frame.rax!=3||core::slice::from_raw_parts(q,3)!=[0x41,0x82,b'!']||ptr::read_unaligned(u.cast::<u32>())!=1{return false;}
    frame.rax=0;wide_to_mb(&mut frame,1252,0,src,3);
    if frame.rax!=3||core::slice::from_raw_parts(q,3)!=[0x41,0xe9,0x80]||ptr::read_unaligned(u.cast::<u32>())!=0{return false;}
    if !write64(stack+40,src)||!write64(stack+48,4){return false;}
    frame.rax=0;mb_to_wide(&mut frame,1252,0,dst,3);
    if frame.rax!=3||ptr::read_unaligned(p.add(2).cast::<u16>())!=0xe9||ptr::read_unaligned(p.add(4).cast::<u16>())!=0x20ac{return false;}
    if !write64(stack+40,dst)||!write64(stack+48,8)||!write64(stack+56,0)||!write64(stack+64,0){return false;}
    frame.rax=0;wide_to_mb(&mut frame,65001,0,src,3);if frame.rax!=6||core::slice::from_raw_parts(q,6)!=b"A\xc3\xa9\xe2\x82\xac"{return false;}
    true
}
unsafe fn token_access(h:u64)->Option<u32>{
    if h==0{return None;}
    (&*ptr::addr_of!(TOKENS)).iter().find(|v|v.handle==h).map(|v|v.access)
}
unsafe fn token_open(process:u64,access:u32,out:u64)->Result<(),u32>{
    if process!=u64::MAX{return Err(6);}
    let Some(p)=phys(out,8,true)else{return Err(87);};
    // TOKEN_QUERY, TOKEN_ADJUST_PRIVILEGES and READ_CONTROL only.
    if access&!0x20028!=0{return Err(5);}
    let Some(slot)=(&mut *ptr::addr_of_mut!(TOKENS)).iter_mut().find(|v|v.handle==0)else{return Err(4);};
    let h=TOKEN_NEXT;TOKEN_NEXT=TOKEN_NEXT.checked_add(1).ok_or(4u32)?;
    *slot=Token{handle:h,access};ptr::write_unaligned(p.cast::<u64>(),h);Ok(())
}
unsafe fn token_close(h:u64)->bool{
    if h==0{return false;}
    if let Some(slot)=(&mut *ptr::addr_of_mut!(TOKENS)).iter_mut().find(|v|v.handle==h){*slot=EMPTY_TOKEN;true}else{false}
}
unsafe fn privilege_lookup(system:u64,name:u64,out:u64)->Result<(),u32>{
    if system!=0{return Err(1355);}
    let mut b=[0u8;96];let n=read_ascii(name,true,&mut b).ok_or(87u32)?;
    // Stable local identifiers only. No privileges are assigned to the token.
    let names=["SeCreateTokenPrivilege","SeAssignPrimaryTokenPrivilege","SeLockMemoryPrivilege","SeIncreaseQuotaPrivilege","SeMachineAccountPrivilege","SeTcbPrivilege","SeSecurityPrivilege","SeTakeOwnershipPrivilege","SeLoadDriverPrivilege","SeSystemProfilePrivilege","SeSystemtimePrivilege","SeProfileSingleProcessPrivilege","SeIncreaseBasePriorityPrivilege","SeCreatePagefilePrivilege","SeCreatePermanentPrivilege","SeBackupPrivilege","SeRestorePrivilege","SeShutdownPrivilege","SeDebugPrivilege","SeAuditPrivilege","SeSystemEnvironmentPrivilege","SeChangeNotifyPrivilege","SeRemoteShutdownPrivilege","SeUndockPrivilege","SeSyncAgentPrivilege","SeEnableDelegationPrivilege","SeManageVolumePrivilege","SeImpersonatePrivilege","SeCreateGlobalPrivilege","SeTrustedCredManAccessPrivilege","SeRelabelPrivilege","SeIncreaseWorkingSetPrivilege","SeTimeZonePrivilege","SeCreateSymbolicLinkPrivilege"];
    let id=names.iter().position(|s|b[..n].eq_ignore_ascii_case(s.as_bytes())).ok_or(1313u32)?+2;
    if !write64(out,id as u64){return Err(87);}Ok(())
}
unsafe fn adjust_privileges(h:u64,disable:bool,state:u64,cap:u32,prev:u64,ret:u64)->Result<u32,u32>{
    let access=token_access(h).ok_or(6u32)?;
    if access&0x20==0||prev!=0&&access&8==0{return Err(5);}
    let count=if disable{0}else{
        let p=phys(state,4,false).ok_or(87u32)?;let n=ptr::read_unaligned(p.cast::<u32>())as usize;
        if n>64||phys(state,4+12*n,false).is_none(){return Err(87);}n
    };
    if prev!=0{
        if ret==0||phys(ret,4,true).is_none(){return Err(87);}
        if cap<4{write32(ret,4);return Err(122);}
        if phys(prev,4,true).is_none(){return Err(87);}
        write32(prev,0);write32(ret,4);
    }
    // Success return with ERROR_NOT_ALL_ASSIGNED is the documented result for absent privileges.
    Ok(if count==0{0}else{1300})
}
unsafe fn begin_cleanup(f:&mut Frame,exit:bool,code:u32)->bool{
    if CLEANUP_ACTIVE{return false;}
    let count=ONEXIT_LEN;
    if count==0{if exit{EXIT=code;H5_TRIAL_STATUS=1;}return true;}
    let addr=ENV+0xa00;
    let Some(p)=phys(addr,count*8,true)else{return false;};
    for i in 0..count{let cb=ptr::addr_of!(ONEXIT).cast::<u64>().add(i).read();if !executable(cb){return false;}ptr::write_unaligned(p.add(i*8).cast::<u64>(),cb);}
    ONEXIT_LEN=0;CLEANUP_ACTIVE=true;
    f.rip=AUX+0xd00;f.rcx=addr;f.rdx=count as u64;f.r8=exit as u64;f.r9=code as u64;true
}
unsafe fn fill_find(out:u64,e:crate::trialfs::Info)->bool{
    let Some(p)=phys(out,592,true)else{return false;};ptr::write_bytes(p,0,592);
    ptr::write_unaligned(p.cast::<u32>(),e.attrs);for j in 0..3{ptr::write_unaligned(p.add(4+j*8).cast::<u64>(),e.times[j]);}
    ptr::write_unaligned(p.add(32).cast::<u32>(),e.size);
    for (j,c) in e.path.name().iter().enumerate(){ptr::write_unaligned(p.add(44+j*2).cast::<u16>(),*c as u16);}true
}
unsafe fn find_first(v:u64,out:u64)->Result<u64,u32>{
    if phys(out,592,true).is_none(){return Err(87);}let mut s=EMPTY_SEARCH;
    s.len=read_ascii(v,true,&mut s.pat).ok_or(123u32)?;
    let slot=(&*ptr::addr_of!(FIND)).iter().position(|v|!v.used).ok_or(4u32)?;
    let e=fs().matching(&s.pat[..s.len],&mut s.cursor).ok_or(2u32)?;
    if !fill_find(out,e){return Err(87);}s.used=true;ptr::addr_of_mut!(FIND).cast::<Search>().add(slot).write(s);Ok(0x20000+slot as u64)
}
unsafe fn find_next(h:u64,out:u64)->Result<(),u32>{if (&*ptr::addr_of!(FULL3_STREAMS)).contains(&h){return Err(38);}
    let i=h.checked_sub(0x20000).filter(|v|*v<16).ok_or(6u32)? as usize;
    if phys(out,592,true).is_none(){return Err(87);}
    let s=&mut *ptr::addr_of_mut!(FIND).cast::<Search>().add(i);if !s.used{return Err(6);}
    let e=fs().matching(&s.pat[..s.len],&mut s.cursor).ok_or(18u32)?;if !fill_find(out,e){return Err(87);}Ok(())
}
unsafe fn find_close(h:u64)->Result<(),u32>{if full3_stream_close(h){return Ok(());}let i=h.checked_sub(0x20000).filter(|v|*v<16).ok_or(6u32)?as usize;let s=&mut *ptr::addr_of_mut!(FIND).cast::<Search>().add(i);if !s.used{return Err(6);}*s=EMPTY_SEARCH;Ok(())}
unsafe fn file_info(h:u64,out:u64)->Result<(),u32>{
    let e=fs().handle_info(h)?;let p=phys(out,52,true).ok_or(87u32)?;ptr::write_bytes(p,0,52);
    ptr::write_unaligned(p.cast::<u32>(),e.attrs);for j in 0..3{ptr::write_unaligned(p.add(4+j*8).cast::<u64>(),e.times[j]);}
    ptr::write_unaligned(p.add(28).cast::<u32>(),1);ptr::write_unaligned(p.add(36).cast::<u32>(),e.size);ptr::write_unaligned(p.add(40).cast::<u32>(),1);ptr::write_unaligned(p.add(48).cast::<u32>(),h as u32);Ok(())
}
unsafe fn bstr_len(v:u64)->Option<usize>{if v==0{return Some(0);}let at=v.checked_sub(4)?;let b=(&*ptr::addr_of!(BLOCKS)).iter().find(|b|b.at==at&&b.used)?;let n=ptr::read_unaligned(phys(at,4,false)?.cast::<u32>())as usize;if n%2!=0||n+6>b.len{return None;}Some(n/2)}
unsafe fn bstr_alloc(src:u64,n:usize)->u64{
    if n>65536{return 0;}let bytes=n*2;
    let source=if src!=0&&bytes!=0{let Some(p)=phys(src,bytes,false)else{return 0;};Some(p)}else{None};
    let at=allocate(bytes+6);if at==0{return 0;}let p=phys(at,bytes+6,true).unwrap();ptr::write_bytes(p,0,bytes+6);ptr::write_unaligned(p.cast::<u32>(),bytes as u32);
    if let Some(q)=source{ptr::copy(q,p.add(4),bytes);}at+4
}
unsafe fn bstr_free(v:u64)->bool{v==0||bstr_len(v).is_some()&&release(v-4)}
unsafe fn variant_clear(v:u64)->u32{
    let Some(p)=phys(v,24,true)else{return 0x80070057;};let ty=ptr::read_unaligned(p.cast::<u16>());
    if ty==8{let b=ptr::read_unaligned(p.add(8).cast::<u64>());if !bstr_free(b){return 0x80070057;}}
    else if !matches!(ty,0|1|2|3|4|5|6|7|10|11|16|17|18|19|20|21|22|23){return 0x80020008;}
    ptr::write_bytes(p,0,24);0
}
unsafe fn variant_copy(dst:u64,src:u64)->u32{
    if dst==src{return 0;}let Some(p)=phys(src,24,false)else{return 0x80070057;};let Some(q)=phys(dst,24,true)else{return 0x80070057;};if dst<src+24&&src<dst+24{return 0x80070057;}
    let mut b=[0u8;24];ptr::copy_nonoverlapping(p,b.as_mut_ptr(),24);let ty=u16::from_le_bytes(b[..2].try_into().unwrap());
    if !matches!(ty,0|1|2|3|4|5|6|7|8|10|11|16|17|18|19|20|21|22|23){return 0x80020008;}
    let mut new=0;if ty==8{let v=u64::from_le_bytes(b[8..16].try_into().unwrap());if v!=0{let Some(n)=bstr_len(v)else{return 0x80070057;};new=bstr_alloc(v,n);if new==0{return 0x8007000e;}b[8..16].copy_from_slice(&new.to_le_bytes());}}
    let code=variant_clear(dst);if code!=0{bstr_free(new);return code;}ptr::copy_nonoverlapping(b.as_ptr(),q,24);0
}
unsafe fn format_message(f:&mut Frame,x:u64,y:u64,z:u64,w:u64){
    let flags=x as u32;let id=z as u32;let (Some(buf),Some(cap),Some(args))=(arg(f,40),arg(f,48),arg(f,56))else{LAST=87;return;};
    // Only built-in system messages, no external module, format string or insert execution.
    if flags&0x1000==0||flags&!0x13ff!=0||y!=0||!matches!(w as u32,0|0x400|0x409)||args!=0&&flags&0x200==0{LAST=87;return;}
    let msg=match id{
        0=>"The operation completed successfully.",2=>"The system cannot find the file specified.",3=>"The system cannot find the path specified.",5=>"Access is denied.",6=>"The handle is invalid.",8=>"Not enough memory resources are available to process this command.",18=>"There are no more files.",32=>"The process cannot access the file because it is being used by another process.",50=>"The request is not supported.",80=>"The file exists.",87=>"The parameter is incorrect.",112=>"There is not enough space on the disk.",122=>"The data area passed to a system call is too small.",123=>"The filename, directory name, or volume label syntax is incorrect.",126=>"The specified module could not be found.",127=>"The specified procedure could not be found.",145=>"The directory is not empty.",183=>"Cannot create a file when that file already exists.",131=>"An attempt was made to move the file pointer before the beginning of the file.",1300=>"Not all privileges or groups referenced are assigned to the caller.",1113=>"No mapping for the Unicode character exists in the target multi-byte code page.",
        _=>{LAST=317;return;}
    };
    let n=msg.len();let allocate_buffer=flags&0x200!=0;
    let dest=if allocate_buffer{
        if phys(buf,8,true).is_none(){LAST=87;return;}
        let Some(bytes)=(n+1).max(cap as u32 as usize).checked_mul(2)else{LAST=8;return;};
        if bytes>65536{LAST=8;return;}let at=allocate(bytes);if at==0{LAST=8;return;}write64(buf,at);at
    }else{if cap as u32 as usize<=n{LAST=122;return;}buf};
    let Some(p)=phys(dest,(n+1)*2,true)else{LAST=87;return;};
    for(i,c)in msg.bytes().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),c as u16);}ptr::write_unaligned(p.add(n*2).cast::<u16>(),0);f.rax=n as u64;
}
unsafe fn create_file(f:&mut Frame,x:u64,y:u64,z:u64,w:u64){
    // DWORD stack arguments occupy only the low 32 bits of their 8-byte ABI slots.
    // Upper padding may contain arbitrary caller data; pointer arguments remain full width.
    let mode=arg(f,40).map(|v|v as u32);let flags=arg(f,48).map(|v|v as u32);let template=arg(f,56);
    f.rax=u64::MAX;
    let mut name=[0u8;128];
    if let Some(n)=read_ascii(x,true,&mut name){serial::write("H5K: TRIAL_CREATE_FILE|");serial::line(core::str::from_utf8(&name[..n]).unwrap_or("?"));}
    serial::metric("H5K: TRIAL_FILE_ACCESS=",y as u32 as u64);serial::metric("H5K: TRIAL_FILE_SHARE=",z as u32 as u64);
    serial::metric("H5K: TRIAL_FILE_MODE=",mode.unwrap_or(u32::MAX)as u64);serial::metric("H5K: TRIAL_FILE_FLAGS=",flags.unwrap_or(u32::MAX)as u64);
    let result=(||{
        let mode=mode.ok_or(87u32)?;let flags=flags.ok_or(87u32)?;
        // Regular private files only: allow normal archive attributes and cache hints.
        // Backup/reparse flags do not confer extra access; this namespace has no reparse points.
        // Reject overlapped, delete-on-close, no-buffering and unknown flags.
        const ALLOWED:u32=0x08000000|0x04000000|0x02000000|0x00200000|0xa7;
        if w!=0||template!=Some(0)||flags&!ALLOWED!=0{return Err(87);}
        let p=path(x).ok_or(123u32)?;
        // Read-attributes and synchronize are metadata-only rights in this private namespace.
        let access=y as u32;if access&!0xc0100080!=0{return Err(87);}
        let (h,e)=fs().open(p,access&0xc0000000,z as u32,mode)?;
        Ok((h,e))
    })();
    match result{Ok((h,e))=>{f.rax=h;LAST=e;},Err(e)=>{LAST=e;serial::metric("H5K: TRIAL_FILE_OPEN_ERROR=",e as u64);}}
}
unsafe fn file_abi_test()->bool{
    let name=ENV+0x800;let st=STACK+0x100;
    let Some(p)=phys(name,32,true)else{return false;};for(i,c)in "abi-test.zip".encode_utf16().chain(core::iter::once(0)).enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),c);}
    let mut frame=Frame{rax:0,rcx:0,rdx:0,r8:0,r9:0,rip:0,cs:0,flags:0,rsp:st,ss:0};
    // CREATE_NEW and FILE_ATTRIBUTE_NORMAL passed with deliberately nonzero padding.
    if !write64(st+40,0xdeadbeef00000001)||!write64(st+48,0xa5a5a5a500000080)||!write64(st+56,0){return false;}
    create_file(&mut frame,name,0x40000000,1,0);let h=frame.rax;if h==u64::MAX||fs().write(h,b"abi")!=Ok(3)||fs().close(h).is_err(){return false;}
    if !write64(st+40,0x1234567800000003)||!write64(st+48,0xa5a5a5a508000080){return false;}
    create_file(&mut frame,name,0x80000000,1,0);let h=frame.rax;let mut b=[0u8;3];
    if h==u64::MAX||fs().read(h,&mut b)!=Ok(3)||&b!=b"abi"||fs().close(h).is_err(){return false;}
    if !write64(st+48,0x40000080){return false;}create_file(&mut frame,name,0x80000000,1,0);
    frame.rax==u64::MAX&&LAST==87
}
// Windows FILETIME is UTC 100ns ticks since 1601-01-01. The private
// compatibility environment uses UTC for its local time zone.
const FT_SECOND:u64=10_000_000;
fn leap(y:u32)->bool{y%4==0&&(y%100!=0||y%400==0)}
fn month_days(y:u32,m:u32)->Option<u32>{match m{1|3|5|7|8|10|12=>Some(31),4|6|9|11=>Some(30),2=>Some(if leap(y){29}else{28}),_=>None}}
fn time_fields(ft:u64)->Option<[u16;8]>{
    // SYSTEMTIME supports year 1601 through 30827; bound the loop.
    let secs=ft/FT_SECOND;let mut days=secs/86400;let weekday=((days+1)%7)as u16;let mut year=1601u32;
    while year<=30827{let n=if leap(year){366}else{365};if days<n{break;}days-=n;year+=1;}
    if year>30827{return None;}let mut month=1u32;
    while month<=12{let n=month_days(year,month)?as u64;if days<n{break;}days-=n;month+=1;}
    if month>12{return None;}
    Some([year as u16,month as u16,weekday,(days+1)as u16,((secs/3600)%24)as u16,((secs/60)%60)as u16,(secs%60)as u16,((ft%FT_SECOND)/10000)as u16])
}
fn fields_time(v:[u16;8])->Option<u64>{
    let (year,month,day)=(v[0]as u32,v[1]as u32,v[3]as u32);
    if !(1601..=30827).contains(&year)||day==0||day>month_days(year,month)?||v[4]>=24||v[5]>=60||v[6]>=60||v[7]>=1000{return None;}
    let mut days=0u64;for y in 1601..year{days+=if leap(y){366}else{365};}for m in 1..month{days+=month_days(year,m)?as u64;}days+=day as u64-1;
    let secs=days*86400+v[4]as u64*3600+v[5]as u64*60+v[6]as u64;
    secs.checked_mul(FT_SECOND)?.checked_add(v[7]as u64*10000)
}
fn to_dos(ft:u64)->Option<(u16,u16)>{
    let v=time_fields(ft)?;if !(1980..=2107).contains(&v[0]){return None;}
    Some((((v[0]-1980)<<9)|(v[1]<<5)|v[3],(v[4]<<11)|(v[5]<<5)|(v[6]/2)))
}
fn from_dos(d:u16,t:u16)->Option<u64>{
    fields_time([1980+(d>>9),(d>>5)&15,0,d&31,t>>11,(t>>5)&63,(t&31)*2,0])
}
unsafe fn calendar_api(f:&mut Frame,kind:u8,x:u64,y:u64,z:u64){
    f.rax=0;let result=(||{
        match kind{
            119=>{let p=phys(x,8,false)?;let (date,time)=to_dos(ptr::read_unaligned(p.cast::<u64>()))?;let q=phys(y,2,true)?;let r=phys(z,2,true)?;if y<z+2&&z<y+2{return None;}ptr::write_unaligned(q.cast::<u16>(),date);ptr::write_unaligned(r.cast::<u16>(),time);},
            120=>{let ft=from_dos(x as u16,y as u16)?;if !write64(z,ft){return None;}},
            121=>{let p=phys(x,8,false)?;let v=time_fields(ptr::read_unaligned(p.cast::<u64>()))?;let q=phys(y,16,true)?;for(i,n)in v.iter().enumerate(){ptr::write_unaligned(q.add(i*2).cast::<u16>(),*n);}},
            122=>{let p=phys(x,16,false)?;let mut v=[0u16;8];for(i,n)in v.iter_mut().enumerate(){*n=ptr::read_unaligned(p.add(i*2).cast::<u16>());}if !write64(y,fields_time(v)?){return None;}},
            _=>return None
        }Some(())
    })();if result.is_some(){f.rax=1;}else{LAST=87;}
}
unsafe fn archive_io_time_test()->bool{
    // Known epoch and leap-day cases; reject invalid DOS date and pre-1980.
    let epoch=116444736000000000u64;
    if time_fields(epoch)!=Some([1970,1,4,1,0,0,0,0])||to_dos(epoch).is_some()||fields_time([1900,2,0,29,0,0,0,0]).is_some(){return false;}
    let v=[2024,2,0,29,23,59,59,123];let Some(ft)=fields_time(v)else{return false;};
    let Some((date,time))=to_dos(ft)else{return false;};
    if date!=((44<<9)|(2<<5)|29)||time!=((23<<11)|(59<<5)|29)||from_dos(date,time)!=fields_time([2024,2,0,29,23,59,58,0])||from_dos(0,0).is_some(){return false;}
    let src=ENV+0x800;let dd=ENV+0x810;let dt=ENV+0x812;let st=STACK+0x100;let count=ENV+0x820;
    let mut frame=Frame{rax:0,rcx:0,rdx:0,r8:0,r9:0,rip:0,cs:0,flags:0,rsp:st,ss:0};
    if !write64(src,ft){return false;}calendar_api(&mut frame,119,src,dd,dt);
    let (Some(pd),Some(pt))=(phys(dd,2,false),phys(dt,2,false))else{return false;};
    if frame.rax!=1||ptr::read_unaligned(pd.cast::<u16>())!=date||ptr::read_unaligned(pt.cast::<u16>())!=time{return false;}
    calendar_api(&mut frame,120,date as u64,time as u64,src);if frame.rax!=1{return false;}
    let Some(p)=phys(src,8,false)else{return false;};if Some(ptr::read_unaligned(p.cast::<u64>()))!=from_dos(date,time){return false;}
    // Real 1 MiB read request against a tiny file; confirm short read, EOF and untouched tail.
    let Some(path)=crate::trialfs::Path::parse(b"short-read.txt")else{return false;};
    if !fs().put(path,b"abc"){return false;}let Ok((h,_))=fs().open(path,0x80000000,1,3)else{return false;};
    let buffer=allocate(1024*1024);if buffer==0{return false;}let Some(p)=phys(buffer,1024*1024,true)else{return false;};ptr::write_bytes(p,0x5a,4);
    if !write64(st+40,0){return false;}frame.rax=0;read_write(&mut frame,false,h,buffer,1024*1024,count);
    let Some(c)=phys(count,4,false)else{return false;};
    if frame.rax!=1||ptr::read_unaligned(c.cast::<u32>())!=3||core::slice::from_raw_parts(p,4)!=b"abcZ"{return false;}
    frame.rax=0;read_write(&mut frame,false,h,buffer,1024*1024,count);
    if frame.rax!=1||ptr::read_unaligned(c.cast::<u32>())!=0{return false;}
    fs().close(h).is_ok()&&release(buffer)
}
// USER32 character navigation for the private ANSI/OEM codepages and UTF-8.
unsafe fn char_prev(cp:u32,start:u64,current:u64,flags:u32)->Option<u64>{
    if flags!=0||current<start{return None;}
    let cp=codepage(cp)?;
    let distance=usize::try_from(current-start).ok()?;
    if distance>65536{return None;}
    if distance==0{phys(start,1,false)?;return Some(start);}
    let p=phys(start,distance,false)?;
    let prefix=core::slice::from_raw_parts(p,distance);
    // Never scan past the first NUL or a validated user buffer.
    if prefix.contains(&0){return None;}
    if cp==65001{
        let s=core::str::from_utf8(prefix).ok()?;
        let (i,_)=s.char_indices().last()?;Some(start+i as u64)
    }else{Some(current-1)}
}
fn upper_unit(v:u16)->u16{
    let Some(c)=char::from_u32(v as u32)else{return v;};
    let mut upper=c.to_uppercase();let Some(first)=upper.next()else{return v;};
    if upper.next().is_some()||first as u32>65535{v}else{first as u16}
}
unsafe fn char_upper(v:u64)->Option<u64>{
    // Win32 supports a single UTF-16 code unit encoded in the low word, or a writable string.
    if v<=0xffff{return Some(upper_unit(v as u16)as u64);}
    let n=c_len(v,true)?;let p=phys(v,(n+1)*2,true)?;
    for i in 0..n{let q=p.add(i*2).cast::<u16>();ptr::write_unaligned(q,upper_unit(ptr::read_unaligned(q)));}
    Some(v)
}
unsafe fn user_text_test()->bool{
    let a=ENV+0x800;let Some(p)=phys(a,32,true)else{return false;};
    ptr::copy_nonoverlapping(b"A\x82Z\0".as_ptr(),p,4);
    if char_prev(437,a,a,0)!=Some(a)||char_prev(437,a,a+3,0)!=Some(a+2)||char_prev(1252,a,a+2,0)!=Some(a+1)||char_prev(1,a,a+1,0)!=Some(a)||char_prev(437,a,a+4,0).is_some()||char_prev(437,a,a+2,1).is_some()||char_prev(932,a,a+1,0).is_some(){return false;}
    ptr::copy_nonoverlapping(b"A\xc3\xa9Z\0".as_ptr(),p,5);
    if char_prev(65001,a,a+3,0)!=Some(a+1)||char_prev(65001,a,a+4,0)!=Some(a+3)||char_prev(65001,a,a+2,0).is_some(){return false;}
    for (i,c) in [0x61u16,0xe9,0,0x5a].iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*c);}
    if char_upper(0x61)!=Some(0x41)||char_upper(a)!=Some(a){return false;}
    ptr::read_unaligned(p.cast::<u16>())==0x41&&ptr::read_unaligned(p.add(2).cast::<u16>())==0xc9&&ptr::read_unaligned(p.add(4).cast::<u16>())==0&&ptr::read_unaligned(p.add(6).cast::<u16>())==0x5a
}
static mut GUI:crate::winwindow::Desktop=crate::winwindow::Desktop::new();
static mut GUI_ACTIVE:bool=false;
static mut GUI_RECT:Option<(u32,u32,u32,u32)>=None;
static mut GUI_DC:u64=0;
#[derive(Clone,Copy)]struct GuiResource{handle:u64,kind:u16,id:u16,offset:usize,len:usize}
const EMPTY_GUI_RESOURCE:GuiResource=GuiResource{handle:0,kind:0,id:0,offset:0,len:0};
static mut GUI_RESOURCES:[GuiResource;64]=[EMPTY_GUI_RESOURCE;64];
static mut GUI_RESOURCE_NEXT:u64=0x51000000;
static mut GUI_CLASS_MENU:[u64;crate::winwindow::CLASS_LIMIT]=[0;crate::winwindow::CLASS_LIMIT];
static mut GUI_CLASS_INFO:[[u8;72];crate::winwindow::CLASS_LIMIT]=[[0;72];crate::winwindow::CLASS_LIMIT];
static mut PANELS:crate::winpanel::Panels=crate::winpanel::Panels::new();
static mut MENUS:crate::winmenu::Menus=crate::winmenu::Menus::new();
static mut CONTROLS:crate::wincontrols::Controls=crate::wincontrols::Controls::new();
#[derive(Clone,Copy)]struct Creation{handle:u64,proc:u64,struct_at:u64,sp:u64,rip:u64,phase:u8}
const NO_CREATION:Creation=Creation{handle:0,proc:0,struct_at:0,sp:0,rip:0,phase:0};
static mut CREATIONS:[Creation;8]=[NO_CREATION;8];
static mut CREATION_DEPTH:usize=0;
#[derive(Clone,Copy)]struct ClipboardFormat{len:usize,name:[u16;256]}
const EMPTY_FORMAT:ClipboardFormat=ClipboardFormat{len:0,name:[0;256]};
static mut CLIP_FORMATS:[ClipboardFormat;32]=[EMPTY_FORMAT;32];
unsafe fn clipboard_format(v:u64,wide:bool)->Result<u32,u32>{
    let n=c_len(v,wide).ok_or(87u32)?;
    if n==0||n>255{return Err(87);}
    let mut name=[0u16;256];let step=if wide{2}else{1};
    for i in 0..n{let p=phys(v+(i*step)as u64,step,false).ok_or(87u32)?;name[i]=if wide{ptr::read_unaligned(p.cast::<u16>())}else{*p as u16};if !wide&&name[i]>127{return Err(50);}}
    let formats=&mut *ptr::addr_of_mut!(CLIP_FORMATS);
    if let Some(i)=formats.iter().position(|f|f.len==n&&f.name[..n].iter().zip(name[..n].iter()).all(|(a,b)|upper_unit(*a)==upper_unit(*b))){return Ok(0xc000+i as u32);}
    let i=formats.iter().position(|f|f.len==0).ok_or(8u32)?;formats[i]=ClipboardFormat{len:n,name};
    if ORIGINAL_GUI{serial::line("H5K: ORIGINAL_GUI_CLIPBOARD_FORMAT_REGISTERED");}Ok(0xc000+i as u32)
}
unsafe fn clipboard_format_name(id:u32,dst:u64,cap:i32)->Result<u64,u32>{
    let i=id.checked_sub(0xc000).ok_or(87u32)? as usize;
    let f=(&*ptr::addr_of!(CLIP_FORMATS)).get(i).filter(|f|f.len!=0).ok_or(87u32)?;
    if cap<=0{return Err(87);}let n=f.len.min(cap as usize-1);
    let p=phys(dst,(n+1)*2,true).ok_or(87u32)?;
    for j in 0..n{ptr::write_unaligned(p.add(j*2).cast::<u16>(),f.name[j]);}
    ptr::write_unaligned(p.add(n*2).cast::<u16>(),0);Ok(n as u64)
}
pub fn gui_rect()->Option<(u32,u32,u32,u32)>{unsafe{GUI_RECT}}
unsafe fn gui_api(f:&mut Frame,k:u8,x:u64,y:u64,z:u64,w:u64){
    if !GUI_ACTIVE{LAST=50;return;}
    let g=&mut *ptr::addr_of_mut!(GUI);
    match k{
        125=>{let Some(p)=phys(x,72,false)else{LAST=87;return;};let proc=ptr::read_unaligned(p.add(8).cast::<u64>());let name=ptr::read_unaligned(p.add(64).cast::<u64>());let mut b=[0u8;64];let Some(n)=read_ascii(name,true,&mut b)else{LAST=87;return;};if !executable(proc){LAST=87;return;}
            let mut menu=0;
            if ORIGINAL_GUI{
                let module=ptr::read_unaligned(p.add(24).cast::<u64>());
                let icon=ptr::read_unaligned(p.add(32).cast::<u64>());let cursor=ptr::read_unaligned(p.add(40).cast::<u64>());
                let menu_id=ptr::read_unaligned(p.add(56).cast::<u64>());
                if module!=BASE||icon!=0&&!gui_resource_valid(icon,14)||cursor!=0&&!gui_resource_valid(cursor,12){LAST=87;return;}
                if menu_id!=0{match gui_resource(module,menu_id,4){Ok(h)=>menu=h,Err(e)=>{LAST=e;serial::metric("H5K: ORIGINAL_GUI_CLASS_MENU_ERROR=",e as u64);return;}}}
            }
            if let Some(atom)=g.register(&b[..n],proc){GUI_CLASS_MENU[atom as usize-1]=menu;ptr::copy_nonoverlapping(p,GUI_CLASS_INFO[atom as usize-1].as_mut_ptr(),72);f.rax=atom as u64;}else{LAST=1410;}
        },
        126=>{let mut b=[0u8;64];let atom=if ORIGINAL_GUI&&y>0&&y<=0xffff{y as u16}else{let Some(n)=read_ascii(y,true,&mut b)else{LAST=87;return;};let a=if let Some(a)=g.atom(&b[..n]){a}else if ORIGINAL_GUI{let native=if b[..n].eq_ignore_ascii_case(b"ToolbarWindow32"){Some(crate::wincontrols::TOOLBAR_PROC)}else{crate::winpanel::class(&b[..n])};let Some(proc)=native else{LAST=1407;serial::write("H5K: TRIAL_UNKNOWN_WINDOW_CLASS|");serial::line(core::str::from_utf8(&b[..n]).unwrap_or("?"));return;};let Some(a)=g.register(&b[..n],proc)else{LAST=8;return;};a}else{LAST=1407;return;};a};
            let (Some(px),Some(py),Some(ww),Some(hh),Some(parent),Some(menu),Some(instance),Some(param))=(arg(f,40),arg(f,48),arg(f,56),arg(f,64),arg(f,72),arg(f,80),arg(f,88),arg(f,96))else{LAST=87;return;};
            if !ORIGINAL_GUI{
                if x as u32!=0||w as u32!=0||menu!=0||instance!=0||param!=0||c_len(z,true).is_none(){LAST=87;return;}
                f.rax=g.create(atom,parent,[px as i32,py as i32,ww as i32,hh as i32]).unwrap_or(0);
            }else{
                // Application-registered classes only; native common controls remain a separate implementation.
                let child=w as u32&0x40000000!=0;
                if CREATION_DEPTH>=8||instance!=BASE||z!=0&&c_len(z,true).is_none()||child!=(parent!=0)||!child&&menu!=0&&!gui_resource_valid(menu,4){LAST=50;return;}
                if !child&&(x as u32!=0||w as u32&!0x10cf0000!=0){LAST=50;return;}
                let default=|v:u64,d:i32|if v as u32==0x80000000{d}else{v as i32};
                let rect=if child{[px as i32,py as i32,ww as i32,hh as i32]}else{[default(px,20),default(py,20),default(ww,GUI_WORK_WIDTH-40),default(hh,GUI_WORK_HEIGHT-40)]};
                let Some(h)=g.create_sync(atom,parent,rect)else{LAST=87;return;};
                let Some(proc)=g.procedure(h)else{g.destroy(h);LAST=87;return;};
                let menu=if child||menu!=0{menu}else{GUI_CLASS_MENU[atom as usize-1]};
                if proc==crate::wincontrols::TOOLBAR_PROC{if child&&g.configure(h,w as u32,x as u32,menu)&&CONTROLS.add_bar(h){f.rax=h;serial::line("H5K: ORIGINAL_GUI_TOOLBAR_OBJECT_CREATED");}else{g.discard_tree(h);LAST=87;}return;}
                if crate::winpanel::native(proc){
                    if !child||!g.configure(h,w as u32,x as u32,menu)||!PANELS.create(h,proc){g.discard_tree(h);LAST=87;return;}
                    if proc==crate::winpanel::COMBO{let edit=match g.atom(b"Edit"){Some(a)=>Some(a),None=>g.register(b"Edit",crate::winpanel::EDIT)};let Some(e)=edit.and_then(|a|g.create_sync(a,h,[0,0,rect[2],24]))else{g.discard_tree(h);LAST=8;return;};if !g.configure(e,0x50000000,0,0)||!PANELS.create(e,crate::winpanel::EDIT)||!PANELS.set_edit(h,e){g.discard_tree(h);LAST=8;return;}}
                    f.rax=h;serial::metric("H5K: ORIGINAL_GUI_NATIVE_CONTROL=",proc);return;
                }
                if !g.configure(h,w as u32,x as u32,menu)||!begin_creation(f,h,proc,rect,w as u32,x as u32,instance,menu,parent,param,z,y){GUI.discard_tree(h);LAST=87;return;}
                if !child&&LIVE_ROOT==0{LIVE_ROOT=h;}
                serial::line(if child{"H5K: ORIGINAL_GUI_CHILD_OBJECT_CREATED"}else{"H5K: ORIGINAL_GUI_TOPLEVEL_OBJECT_CREATED"});
            }},
        127=>{let old=g.visible(x);if LIVE_REQUEST&&x==LIVE_ROOT&&y!=0&&!old{g.move_window(x,0,0,GUI_WORK_WIDTH,GUI_WORK_HEIGHT);}if !g.show(x,y as u32!=0){LAST=6;return;}if ORIGINAL_GUI&&x==LIVE_ROOT&&y!=0{if let Some(r)=g.rect(x){g.post(crate::winwindow::Message{hwnd:x,id:5,wparam:0,lparam:r[2]as u16 as u64|((r[3]as u16 as u64)<<16)});}}f.rax=old as u64;},
        128=>{if !g.visible(x)||GUI_DC!=0{LAST=6;return;}GUI_DC=x;f.rax=0x40000+x;},
        129=>{if GUI_DC==x&&x!=0&&y==0x40000+x{GUI_DC=0;f.rax=1;}else{LAST=6;}},
        130=>{if GUI_DC==0||x!=0x40000+GUI_DC{LAST=6;return;}let Some(bottom)=arg(f,40).map(|v|v as i32)else{LAST=87;return;};let (l,top,r)=(y as i32,z as i32,w as i32);let Some(rect)=g.rect(GUI_DC)else{LAST=6;return;};if l<0||top<0||r<=l||bottom<=top||r>rect[2]||bottom>rect[3]{LAST=87;return;}GUI_RECT=Some((l as u32,top as u32,(r-l)as u32,(bottom-top)as u32));f.rax=1;},
        131=>{f.rax=g.post(crate::winwindow::Message{hwnd:x,id:y as u32,wparam:z,lparam:w})as u64;},
        132=>{let Some(remove)=arg(f,40).map(|v|v as u32)else{LAST=87;return;};if y!=0||z as u32!=0||w as u32!=0||remove>1{LAST=87;return;}let Some(p)=phys(x,48,true)else{LAST=87;return;};if let Some(m)=g.peek(remove==1){ptr::write_bytes(p,0,48);ptr::write_unaligned(p.cast::<u64>(),m.hwnd);ptr::write_unaligned(p.add(8).cast::<u32>(),m.id);ptr::write_unaligned(p.add(16).cast::<u64>(),m.wparam);ptr::write_unaligned(p.add(24).cast::<u64>(),m.lparam);f.rax=1;}},
        _=>LAST=50
    }
}
// Resource directory traversal is bounded to the mapped, pinned executable.
// Integer resource IDs only; prefer US English, then neutral, then first language.
fn resource_entry(b:&[u8],root:usize,end:usize,dir:usize,id:Option<u16>)->Option<u32>{
    let at=root.checked_add(dir)?;if at.checked_add(16)?>end{return None;}
    let named=u16at(b,at+12)? as usize;let ids=u16at(b,at+14)? as usize;
    let total=named.checked_add(ids)?;if at.checked_add(16+total.checked_mul(8)?)?>end{return None;}
    let mut first=None;let mut neutral=None;
    for i in named..total{
        let p=at+16+i*8;let n=u32at(b,p)?;let v=u32at(b,p+4)?;if n>0xffff{continue;}
        if let Some(w)=id{if n==w as u32{return Some(v);}}
        else{if n==0x409{return Some(v);}if n==0{neutral=Some(v);}if first.is_none(){first=Some(v);}}
    }
    if id.is_none(){neutral.or(first)}else{None}
}
fn image_resource(b:&[u8],typ:u16,id:u16)->Option<(usize,usize)>{
    let pe=u32at(b,60)? as usize;let opt=pe.checked_add(24)?;
    if u16at(b,opt)?!=0x20b||u32at(b,opt+108)?<=2{return None;}
    let root=u32at(b,opt+128)? as usize;let size=u32at(b,opt+132)? as usize;
    let end=root.checked_add(size)?;if root==0||size<16||end>b.len(){return None;}
    let t=resource_entry(b,root,end,0,Some(typ))?;if t&0x80000000==0{return None;}
    let n=resource_entry(b,root,end,(t&0x7fffffff)as usize,Some(id))?;if n&0x80000000==0{return None;}
    let l=resource_entry(b,root,end,(n&0x7fffffff)as usize,None)?;if l&0x80000000!=0{return None;}
    let p=root.checked_add(l as usize)?;if p.checked_add(16)?>end{return None;}
    let data=u32at(b,p)? as usize;let len=u32at(b,p+4)? as usize;
    if data.checked_add(len)?>b.len(){return None;}Some((data,len))
}
unsafe fn gui_resource_valid(h:u64,typ:u16)->bool{
    if typ==4{return MENUS.valid(h);}
    (&*ptr::addr_of!(GUI_RESOURCES)).iter().any(|r|r.handle==h&&h!=0&&r.kind==typ)
}
unsafe fn gui_resource(module:u64,id:u64,typ:u16)->Result<u64,u32>{
    if id==0||id>0xffff{return Err(87);}
    let (offset,len)=if module==0&&typ==12&&matches!(id,32512..=32516|32640..=32651){(0,0)}
        else{
            if module!=BASE{return Err(87);}
            let b=core::slice::from_raw_parts(ptr::addr_of!(IMAGE.0).cast::<u8>(),IMAGE_SIZE);
            let (off,len)=image_resource(b,typ,id as u16).ok_or(1814u32)?;
            if len==0{return Err(13);}
            if typ==4{let data=&b[off..off+len];let result=MENUS.load(data).ok_or(13u32);if ORIGINAL_GUI{serial::metric("H5K: ORIGINAL_GUI_MENU_VERSION=",u16at(data,0).unwrap_or(0xffff)as u64);if let Ok(h)=result{serial::metric("H5K: ORIGINAL_GUI_MENU_ITEMS=",MENUS.count(h).unwrap_or(0)as u64);}else{serial::line("H5K: ORIGINAL_GUI_MENU_PARSE_FAILED");}}return result;}
            if typ==14||typ==12{
                let group=&b[off..off+len];let expected=if typ==14{1}else{2};
                if u16at(group,0)!=Some(0)||u16at(group,2)!=Some(expected){return Err(13);}
                let count=u16at(group,4).ok_or(13u32)? as usize;
                if count==0||count>256||6+14*count>len{return Err(13);}
                for i in 0..count{
                    let p=6+14*i;let size=u32at(group,p+8).ok_or(13u32)? as usize;
                    let child=u16at(group,p+12).ok_or(13u32)?;
                    let (_,actual)=image_resource(b,if typ==14{3}else{1},child).ok_or(1814u32)?;
                    if size==0||size!=actual{return Err(13);}
                }
            }(off,len)
        };
    if let Some(r)=(&*ptr::addr_of!(GUI_RESOURCES)).iter().find(|r|r.handle!=0&&r.kind==typ&&r.id==id as u16&&r.offset==offset&&r.len==len){return Ok(r.handle);}
    let i=(&*ptr::addr_of!(GUI_RESOURCES)).iter().position(|r|r.handle==0).ok_or(8u32)?;
    let h=GUI_RESOURCE_NEXT;GUI_RESOURCE_NEXT=GUI_RESOURCE_NEXT.checked_add(1).ok_or(8u32)?;GUI_RESOURCES[i]=GuiResource{handle:h,kind:typ,id:id as u16,offset,len};
    if ORIGINAL_GUI&&typ==14{serial::line("H5K: ORIGINAL_GUI_ICON_RESOURCE_LOADED");}
    Ok(h)
}
// Windows x64 CREATESTRUCTW in trial-owned memory. The callback returns to a
// dedicated RX trampoline, then the dispatcher resumes the original API caller.
unsafe fn begin_creation(f:&mut Frame,h:u64,proc:u64,rect:[i32;4],style:u32,ex:u32,instance:u64,menu:u64,parent:u64,param:u64,title:u64,class:u64)->bool{
    if CREATION_DEPTH>=8||!executable(proc)||f.rsp<STACK+256||f.rsp>TOP{return false;}
    let Some(sp)=f.rsp.checked_sub(184).map(|v|(v&!15)-8)else{return false;};
    let at=sp+48;
    let Some(p)=phys(at,80,true)else{return false;};ptr::write_bytes(p,0,80);
    for(i,v)in [param,instance,menu,parent].iter().enumerate(){ptr::write_unaligned(p.add(i*8).cast::<u64>(),*v);}
    for(i,v)in [rect[3],rect[2],rect[1],rect[0],style as i32].iter().enumerate(){ptr::write_unaligned(p.add(32+i*4).cast::<i32>(),*v);}
    ptr::write_unaligned(p.add(56).cast::<u64>(),title);ptr::write_unaligned(p.add(64).cast::<u64>(),class);ptr::write_unaligned(p.add(72).cast::<u32>(),ex);
    if !write64(sp,AUX+0xe40){return false;}
    CREATIONS[CREATION_DEPTH]=Creation{handle:h,proc,struct_at:at,sp:f.rsp,rip:f.rip,phase:1};CREATION_DEPTH+=1;
    f.rsp=sp;f.rip=proc;f.rcx=h;f.rdx=0x81;f.r8=0;f.r9=at;true
}
unsafe fn creation_return(f:&mut Frame,value:u64){
    if CREATION_DEPTH==0||f.rip!=AUX+0xe4a||!GUI_ACTIVE{H5_TRIAL_STATUS=4;return;}
    let i=CREATION_DEPTH-1;let c=CREATIONS[i];
    if c.phase==0||ORIGINAL_GUI&&f.rsp!=c.struct_at-40{H5_TRIAL_STATUS=4;return;}
    if c.phase==1&&value!=0{
        let sp=c.struct_at-48;if !write64(sp,AUX+0xe40){H5_TRIAL_STATUS=4;return;}
        CREATIONS[i].phase=2;f.rsp=sp;f.rip=c.proc;f.rcx=c.handle;f.rdx=1;f.r8=0;f.r9=c.struct_at;
        serial::line("H5K: GUI_NCCREATE_CALLBACK_RETURNED");return;
    }
    let accepted=c.phase==2&&value as u32!=u32::MAX;
    CREATIONS[i]=NO_CREATION;CREATION_DEPTH-=1;f.rsp=c.sp;f.rip=c.rip;f.rax=if accepted{c.handle}else{GUI.discard_tree(c.handle);0};
    if accepted{serial::line("H5K: GUI_CREATE_CALLBACK_RETURNED");}else{LAST=1407;}
}
unsafe fn load_string_resource(module:u64,id:u32,dest:u64,cap:u32)->Result<u64,u32>{
    if module!=BASE||id>0xffff{return Err(87);}
    let b=core::slice::from_raw_parts(ptr::addr_of!(IMAGE.0).cast::<u8>(),IMAGE_SIZE);
    let (off,len)=image_resource(b,6,(id/16+1)as u16).ok_or(1814u32)?;
    let end=off+len;let mut p=off;
    for i in 0..16{
        if p.checked_add(2).is_none_or(|v|v>end){return Err(13);}
        let count=u16at(b,p).ok_or(13u32)? as usize;p+=2;
        if p.checked_add(count*2).is_none_or(|v|v>end){return Err(13);}
        if i==id%16{
            if cap==0{if !write64(dest,BASE+p as u64){return Err(87);}return Ok(count as u64);}
            let n=count.min(cap as usize-1);
            let out=phys(dest,(n+1)*2,true).ok_or(87u32)?;
            ptr::copy_nonoverlapping(b.as_ptr().add(p),out,n*2);ptr::write_unaligned(out.add(n*2).cast::<u16>(),0);
            return Ok(n as u64);
        }p+=count*2;
    }Err(1814)
}
// MENUITEMINFOW x64 layout; only string/separator/normal state and submenu
// semantics are implemented, not bitmap/owner-draw or menu presentation.
unsafe fn menu_info(f:&mut Frame,k:u8,h:u64,key:u32,by_pos:bool,addr:u64){
    use crate::winmenu::{EMPTY,LABEL};
    let Some(p)=phys(addr,4,false)else{LAST=87;return;};
    let size=ptr::read_unaligned(p.cast::<u32>()) as usize;
    if size!=72&&size!=80{LAST=87;return;}
    let Some(p)=phys(addr,size,k==182)else{LAST=87;return;};
    let read32=|i:usize|ptr::read_unaligned(p.add(i).cast::<u32>());
    let read64=|i:usize|ptr::read_unaligned(p.add(i).cast::<u64>());
    let mask=read32(4);if mask&!0x157!=0{LAST=50;return;}
    let text=read64(56);let cap=read32(64) as usize;
    let string=mask&0x50!=0;
    if k==182{
        let Some(v)=MENUS.get(h,key,by_pos)else{LAST=1456;return;};
        if string&&text!=0&&cap!=0{let n=v.len.min(cap-1);let Some(out)=phys(text,(n+1)*2,true)else{LAST=87;return;};for i in 0..n{ptr::write_unaligned(out.add(2*i).cast::<u16>(),v.text[i]);}ptr::write_unaligned(out.add(n*2).cast::<u16>(),0);ptr::write_unaligned(p.add(64).cast::<u32>(),n as u32);}
        else if string{ptr::write_unaligned(p.add(64).cast::<u32>(),v.len as u32);}
        for (bit,off,val) in [(0x110,8,v.typ),(1,12,v.state),(2,16,v.id)]{if mask&bit!=0{ptr::write_unaligned(p.add(off).cast::<u32>(),val);}}
        if mask&4!=0{ptr::write_unaligned(p.add(24).cast::<u64>(),v.sub);}
        f.rax=1;return;
    }
    let mut v=if k==184{let Some(v)=MENUS.get(h,key,by_pos)else{LAST=1456;return;};v}else{EMPTY};
    if mask&0x110!=0{v.typ=read32(8);}if mask&1!=0{v.state=read32(12);}if mask&2!=0{v.id=read32(16);}if mask&4!=0{v.sub=read64(24);}
    if string{v.len=0;if text!=0{let Some(n)=c_len(text,true)else{LAST=87;return;};if n>=LABEL{LAST=122;return;}if n!=0{let Some(src)=phys(text,n*2,false)else{LAST=87;return;};for i in 0..n{v.text[i]=ptr::read_unaligned(src.add(i*2).cast::<u16>());}}v.len=n;}}
    let ok=if k==184{MENUS.set(h,key,by_pos,v)}else{MENUS.insert(h,key,by_pos,v)};
    if ok{f.rax=1;}else{LAST=87;}
}
// CreateStatusWindowW(style, text, parent, id): bounded real child status control.
unsafe fn status_create(f:&mut Frame,style:u64,text:u64,parent:u64,id:u64){
    let Some(r)=GUI.rect(parent)else{LAST=6;return;};
    let Some(t)=panel_text(text)else{LAST=87;return;};
    let atom=match GUI.atom(b"msctls_statusbar32"){Some(a)=>Some(a),None=>GUI.register(b"msctls_statusbar32",crate::winpanel::STATUS)};
    let Some(a)=atom else{LAST=8;return;};
    let height=r[3].min(24);
    let Some(h)=GUI.create_sync(a,parent,[0,r[3]-height,r[2],height])else{LAST=8;return;};
    if !GUI.configure(h,style as u32|0x40000000,0,id as u32 as u64)||!PANELS.create(h,crate::winpanel::STATUS){
        GUI.discard_tree(h);LAST=8;return;
    }
    if !PANELS.parts(h,&[-1])||PANELS.part(h,0,Some(t)).is_none(){GUI.discard_tree(h);LAST=8;return;}
    PANELS.text(h,Some(t));f.rax=h;serial::line("H5K: ORIGINAL_GUI_STATUS_OBJECT_CREATED");
}
unsafe fn toolbar_create(f:&mut Frame,parent:u64,style:u64,id:u64,nbit:u64){
    let (Some(inst),Some(bmid),Some(buttons),Some(count),Some(dx),Some(dy),Some(bx),Some(by),Some(size))=(arg(f,40),arg(f,48),arg(f,56),arg(f,64),arg(f,72),arg(f,80),arg(f,88),arg(f,96),arg(f,104))else{LAST=87;return;};
    if GUI.rect(parent).is_none()||style as u32&0x40000000==0||size!=32||count==0||count>32||nbit>64||inst!=u64::MAX||bmid!=4||[dx,dy,bx,by].iter().any(|v|*v!=0){LAST=50;return;}
    let Some(src)=phys(buttons,count as usize*32,false)else{LAST=87;return;};
    let mut b=[crate::wincontrols::BUTTON;32];
    for (i,v) in b[..count as usize].iter_mut().enumerate(){let p=src.add(i*32);v.image=ptr::read_unaligned(p.cast::<i32>());v.command=ptr::read_unaligned(p.add(4).cast::<i32>());v.state=*p.add(8);v.style=*p.add(9);v.data=ptr::read_unaligned(p.add(16).cast::<u64>());if ptr::read_unaligned(p.add(24).cast::<u64>())!=0{LAST=50;return;}}
    let atom=match GUI.atom(b"ToolbarWindow32"){Some(a)=>Some(a),None=>GUI.register(b"ToolbarWindow32",crate::wincontrols::TOOLBAR_PROC)};let Some(a)=atom else{LAST=8;return;};
    let Some(h)=GUI.create_sync(a,parent,[0,0,36*count as i32,36])else{LAST=8;return;};
    if !GUI.configure(h,style as u32,0,id)||!CONTROLS.add_bar(h)||!CONTROLS.abi(h,32)||!CONTROLS.add_buttons(h,&b[..count as usize]){GUI.discard_tree(h);LAST=8;return;}
    f.rax=h;serial::line("H5K: ORIGINAL_GUI_PANEL_TOOLBAR_CREATED");
}
unsafe fn toolbar_message(f:&mut Frame,h:u64,msg:u32,wp:u64,lp:u64){
    match msg{
        0x41e=>{if !CONTROLS.abi(h,wp){LAST=87;}},
        0x430=>{if wp!=0{LAST=50;return;}if let Some(old)=CONTROLS.set_images(h,lp){f.rax=old;}else{LAST=6;}},
        0x444=>{let n=wp as usize;if n==0||n>32{LAST=87;return;}let Some(p)=phys(lp,n*32,false)else{LAST=87;return;};
            let mut buttons=[crate::wincontrols::BUTTON;32];
            for (i,b) in buttons[..n].iter_mut().enumerate(){let p=p.add(i*32);b.image=ptr::read_unaligned(p.cast::<i32>());b.command=ptr::read_unaligned(p.add(4).cast::<i32>());b.state=*p.add(8);b.style=*p.add(9);b.data=ptr::read_unaligned(p.add(16).cast::<u64>());let text=ptr::read_unaligned(p.add(24).cast::<u64>());
                if text!=0{let Some(n)=c_len(text,true)else{LAST=87;return;};if n>=96{LAST=122;return;}for j in 0..n{let Some(v)=phys(text+2*j as u64,2,false)else{LAST=87;return;};b.text[j]=ptr::read_unaligned(v.cast::<u16>());}b.len=n;}}
            if CONTROLS.add_buttons(h,&buttons[..n]){f.rax=1;}else{LAST=87;}
        },
        0x401=>{f.rax=CONTROLS.enable(h,wp as i32,lp&0xffff!=0)as u64;},
        0x453=>{let Some((a,b))=CONTROLS.dimensions(h)else{LAST=6;return;};let Some(p)=phys(lp,8,true)else{LAST=87;return;};ptr::write_unaligned(p.cast::<i32>(),a);ptr::write_unaligned(p.add(4).cast::<i32>(),b);f.rax=1;},
        0x18|0xf|0x5|0x7|0x8=>{},
        0x418=>f.rax=CONTROLS.button_count(h).unwrap_or(0)as u64,
        0x421=>{let Some((width,height))=CONTROLS.dimensions(h)else{LAST=6;return;};let Some(r)=GUI.rect(h)else{LAST=6;return;};let w=GUI.parent(h).and_then(|p|GUI.rect(p)).map_or(width,|p|p[2]);if !GUI.move_window(h,r[0],r[1],w,height){LAST=87;}},
        _=>{LAST=50;serial::metric("H5K: TRIAL_UNSUPPORTED_TOOLBAR_MESSAGE=",msg as u64);H5_TRIAL_STATUS=4;}
    }
}
fn shell_folder(id:u32)->Option<&'static [u8]>{match id{
    0x00|0x10=>Some(b"C:\\Desktop"),0x05=>Some(b"C:\\Documents"),0x1a=>Some(b"C:\\AppData"),0x1c=>Some(b"C:\\LocalAppData"),0x28=>Some(b"C:\\"),_=>None}}
fn shell_known(id:u32)->bool{shell_folder(id).is_some()||matches!(id,0x11|0x12)}
unsafe fn shell_folder_path(id:u32,create:bool)->Option<&'static [u8]>{
    let name=shell_folder(id)?;let p=crate::trialfs::Path::parse(name)?;
    if fs().attrs(p)==Ok(16){return Some(name);}if create&&fs().mkdir(p).is_ok(){return Some(name);}None
}
unsafe fn shell_task_alloc(n:usize)->u64{
    let Some(i)=(&*ptr::addr_of!(SHELL_TASK)).iter().position(|v|*v==0)else{return 0;};
    let p=allocate(n);if p!=0{SHELL_TASK[i]=p;}p
}
unsafe fn shell_task_free(v:u64)->bool{
    if v==0{return true;}let Some(i)=(&*ptr::addr_of!(SHELL_TASK)).iter().position(|p|*p==v)else{return false;};
    if !release(v){return false;}SHELL_TASK[i]=0;
    if let Some(i)=(&*ptr::addr_of!(SHELL_IDS)).iter().position(|p|p.ptr==v){SHELL_IDS[i]=SHELL_EMPTY;}true
}
unsafe fn shell_pidl(id:u32,out:u64)->u64{
    if !write64(out,0){return 0x80070057;}if !shell_known(id){return 0x80070057;}
    let Some(i)=(&*ptr::addr_of!(SHELL_IDS)).iter().position(|v|v.ptr==0)else{return 0x8007000e;};
    let p=shell_task_alloc(8);if p==0{return 0x8007000e;}
    let Some(raw)=phys(p,8,true)else{shell_task_free(p);return 0x8007000e;};
    ptr::write_unaligned(raw.cast::<u16>(),6);ptr::write_unaligned(raw.add(2).cast::<u32>(),id);ptr::write_unaligned(raw.add(6).cast::<u16>(),0);
    SHELL_IDS[i]=ShellId{ptr:p,folder:id};if !write64(out,p){shell_task_free(p);return 0x80070057;}0
}
unsafe fn shell_id(v:u64)->Option<u32>{
    let r=(&*ptr::addr_of!(SHELL_IDS)).iter().find(|r|r.ptr==v&&v!=0)?;
    let p=phys(v,8,false)?;
    if ptr::read_unaligned(p.cast::<u16>())!=6||ptr::read_unaligned(p.add(2).cast::<u32>())!=r.folder||ptr::read_unaligned(p.add(6).cast::<u16>())!=0{return None;}Some(r.folder)
}
unsafe fn shell_write(v:u64,b:&[u8],wide:bool,cap:usize)->bool{
    if cap<=b.len(){return false;}let step=if wide{2}else{1};let Some(p)=phys(v,(b.len()+1)*step,true)else{return false;};
    for(i,ch)in b.iter().chain(core::iter::once(&0)).enumerate(){if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),*ch as u16);}else{*p.add(i)=*ch;}}true
}
unsafe fn shell_api(f:&mut Frame,k:u8,x:u64,y:u64,z:u64,w:u64){
    if !GUI_ACTIVE{LAST=50;return;}
    match k{
        209=>{f.rax=shell_pidl(y as u32,z);if f.rax==0&&ORIGINAL_GUI{serial::metric("H5K: ORIGINAL_GUI_SHELL_FOLDER=",y);}},
        210=>{if !shell_task_free(x){LAST=6;H5_TRIAL_STATUS=4;}},
        211=>f.rax=shell_task_alloc(x as usize),
        212|213=>{let id=z as u32;let Some(b)=shell_folder_path(id,w!=0)else{LAST=3;return;};if shell_write(y,b,k==212,260){f.rax=1;}else{LAST=87;}},
        214=>{let Some(id)=shell_id(x)else{LAST=87;return;};let Some(b)=shell_folder_path(id,false)else{LAST=3;return;};if shell_write(y,b,true,260){f.rax=1;}else{LAST=87;}},
        // SHFILEINFOW: only actual display/type/attribute metadata. No fabricated
        // system image list handle or HICON; return failure for icon requests.
        215=>{let Some(flags)=arg(f,40).map(|v|v as u32)else{LAST=87;return;};
            if w<696||w>4096||flags&!0x00000718!=0{LAST=50;return;}
            let (mut name,mut len,mut attrs)=([0u8;96],0usize,y as u32);
            if flags&8!=0{let Some(id)=shell_id(x)else{LAST=87;return;};let b=match id{0x11=>b"Computer".as_slice(),0x12=>b"Network".as_slice(),_=>shell_folder(id).unwrap_or(b"")};let b=b.rsplit(|c|*c==b'\\').find(|s|!s.is_empty()).unwrap_or(b);len=b.len();name[..len].copy_from_slice(b);attrs=16;}
            else{let Some(n)=read_ascii(x,true,&mut name)else{LAST=87;return;};len=n;if flags&16==0{let Some(p)=path(x)else{LAST=123;return;};let Ok(v)=fs().attrs(p)else{LAST=2;return;};attrs=v;}}
            let Some(p)=phys(z,696,true)else{LAST=87;return;};ptr::write_bytes(p,0,696);ptr::write_unaligned(p.add(8).cast::<i32>(),-1);
            if flags&0x100!=0{let b=&name[..len];let b=b.rsplit(|c|*c==b'\\').find(|s|!s.is_empty()).unwrap_or(b);if !shell_write(z+16,b,true,260){LAST=87;return;}}
            if flags&0x400!=0{let b=if attrs&16!=0{b"File folder".as_slice()}else{b"File".as_slice()};if !shell_write(z+536,b,true,80){LAST=87;return;}}
            // icon, system-image-list, SFGAO translation, and other unsupported requests must fail.
            if flags&!(0x8|0x10|0x100|0x200|0x400)!=0{LAST=50;return;}f.rax=1;
        },
        216=>{ // SHGetFolderPathW: current user only; no host filesystem access.
            f.rax=0x80070057;let Some(out)=arg(f,40)else{return;};if z!=0||w>1{return;}let id=y as u32;
            let Some(b)=shell_folder_path(id&0xff,id&0x8000!=0)else{f.rax=0x80070003;return;};if shell_write(out,b,true,260){f.rax=0;}
        },
        217=>{ // GetLogicalDrives: one virtual C: volume.
            f.rax=4;
        },
        218=>{ // RegisterDragDrop: no COM drag/drop apartment exists.
            f.rax=0x800401f0;
        },
        219=>{f.rax=0x80040100;}, // RevokeDragDrop: not registered.
        _=>LAST=50
    }
}
unsafe fn shell_test()->bool{
    GUI_ACTIVE=true;let out=ENV+0x800;let ok=(||{
        if shell_pidl(0x11,out)!=0{return false;}let p=phys(out,8,false).map(|p|ptr::read_unaligned(p.cast::<u64>())).unwrap_or(0);
        if shell_id(p)!=Some(0x11)||!shell_task_free(p)||shell_id(p).is_some()||shell_task_free(p)||shell_pidl(0xff,out)!=0x80070057{return false;}
        if shell_folder_path(5,false).is_some()||shell_folder_path(5,true)!=Some(b"C:\\Documents".as_slice())||shell_folder_path(5,false).is_none(){return false;}
        if shell_pidl(5,out)!=0{return false;}let p=ptr::read_unaligned(phys(out,8,false).unwrap().cast::<u64>());
        shell_id(p)==Some(5)&&shell_write(out+16,b"C:\\Documents",true,260)&&shell_task_free(p)
    })();GUI_ACTIVE=false;ok
}
unsafe fn panel_text(v:u64)->Option<crate::winpanel::Text>{
    use crate::winpanel::TEXT;let mut t=TEXT;if v==0{return Some(t);}let n=c_len(v,true)?;if n>=t.buf.len(){return None;}for i in 0..n{t.buf[i]=ptr::read_unaligned(phys(v+i as u64*2,2,false)?.cast::<u16>());}t.len=n;Some(t)
}
unsafe fn panel_text_out(t:crate::winpanel::Text,v:u64,cap:usize)->Option<usize>{if cap==0{return None;}let n=t.len.min(cap-1);let p=phys(v,(n+1)*2,true)?;for i in 0..n{ptr::write_unaligned(p.add(i*2).cast::<u16>(),t.buf[i]);}ptr::write_unaligned(p.add(n*2).cast::<u16>(),0);Some(n)}
unsafe fn dispatch_window(f:&mut Frame,h:u64,msg:u32,wp:u64,lp:u64){
    if dialog_control(f,h,msg,wp,lp){return;}
    let Some(proc)=GUI.procedure(h)else{LAST=6;return;};
    if proc==crate::wincontrols::TOOLBAR_PROC&&CONTROLS.is_bar(h){toolbar_message(f,h,msg,wp,lp);}
    else if PANELS.kind(h)==Some(proc){panel_message(f,h,msg,wp,lp);}
    else if executable(proc){f.rip=proc;f.rcx=h;f.rdx=msg as u64;f.r8=wp;f.r9=lp;}else{LAST=87;}
}
unsafe fn panel_message(f:&mut Frame,h:u64,msg:u32,wp:u64,lp:u64){
    use crate::winpanel::*;
    let Some(kind)=PANELS.kind(h)else{LAST=6;return;};
    let ok=match msg{
        0x2005=>{f.rax=PANELS.unicode(h,Some(wp!=0)).unwrap_or(false)as u64;true},
        0x2006=>{f.rax=PANELS.unicode(h,None).unwrap_or(false)as u64;true},
        0xc=>{let Some(t)=panel_text(lp)else{LAST=87;return;};PANELS.text(h,Some(t));f.rax=1;true},
        0xd=>{if let Some(t)=PANELS.text(h,None){if let Some(n)=panel_text_out(t,lp,wp as usize){f.rax=n as u64;return;}}false},
        0xe=>{f.rax=PANELS.text(h,None).map_or(0,|t|t.len)as u64;true},
        0xb=>{PANELS.redraw(h,wp!=0);if kind==LIST&&wp!=0&&panel_begin(f,h,2,0,0){return;}true},
        0x5 if kind==STATUS=>{let Some(r)=GUI.parent(h).and_then(|p|GUI.rect(p))else{LAST=6;return;};let height=r[3].min(24);GUI.move_window(h,0,r[3]-height,r[2],height);true},
        0x18|0xf|0x5|0x7|0x8=>true, // native rendering derives from stored state; no guest paint callback for built-ins
        _ if kind==LIST=>{match msg{
            0x1003|0x1002=>{let slot=wp as usize;if slot>2||msg==0x1003&&lp!=0&&CONTROLS.count(lp).is_none(){LAST=6;return;}f.rax=PANELS.image(h,slot,if msg==0x1003{Some(lp)}else{None}).unwrap_or(0);true},
            0x1036|0x1037=>{f.rax=PANELS.ex(h,wp as u32,if msg==0x1036{Some(lp as u32)}else{None}).unwrap_or(0)as u64;true},
            0x1004=>{f.rax=PANELS.count(h)as u64;true},
            0x1009=>{f.rax=PANELS.clear(h)as u64;true},
            0x1008=>{f.rax=PANELS.delete_row(h,wp as usize)as u64;true},
            0x101c=>{f.rax=PANELS.delete_col(h,wp as usize)as u64;true},
            0x101d=>{f.rax=PANELS.col(h,wp as usize).map_or(0,|v|v.width)as u64;true},
            0x105f|0x1060|0x1061=>{
                list_column(f,h,msg,wp as usize,lp);true
            },
            0x104d|0x104c|0x1074=>{ // LVITEMW: insert, set, or set subitem text
                let Some(p)=phys(lp,48,false)else{LAST=87;return;};let mask=ptr::read_unaligned(p.cast::<u32>());let i=if msg==0x1074{wp as usize}else{ptr::read_unaligned(p.add(4).cast::<i32>())as usize};let sub=ptr::read_unaligned(p.add(8).cast::<i32>())as usize;if sub>=6{LAST=87;return;}
                let mut row=if msg==0x104d{ROW}else{let Some(v)=PANELS.row(h,i)else{LAST=87;return;};v};
                if msg==0x1074||mask&1!=0{let addr=ptr::read_unaligned(p.add(24).cast::<u64>());if addr==u64::MAX{row.callback|=1<<sub;}else{let Some(t)=panel_text(addr)else{LAST=87;return;};row.cells[sub]=t;row.callback&=!(1<<sub);}}
                if msg!=0x1074{if mask&2!=0{row.image=ptr::read_unaligned(p.add(36).cast::<i32>());}if mask&4!=0{row.data=ptr::read_unaligned(p.add(40).cast::<u64>());}if mask&8!=0{let m=ptr::read_unaligned(p.add(16).cast::<u32>());row.state=(row.state&!m)|(ptr::read_unaligned(p.add(12).cast::<u32>())&m);}}
                f.rax=if msg==0x104d{PANELS.insert_row(h,i,row).map_or(u32::MAX as u64,|i|i as u64)}else{PANELS.set_row(h,i,row)as u64};true},
            0x102f=>{if wp>32{LAST=8;return;}true}, // preallocation hint; actual rows arrive via insert
            0x1030=>{if PANELS.count(h)<2{f.rax=1;return;}if !executable(lp)||!panel_begin(f,h,1,lp,wp){LAST=87;return;}return;},
            0x102c=>{let i=wp as usize;let Some(r)=PANELS.row(h,i)else{LAST=87;return;};f.rax=(r.state&lp as u32)as u64;true},
            0x102b=>{let Some(p)=phys(lp,20,false)else{LAST=87;return;};let state=ptr::read_unaligned(p.add(12).cast::<u32>());let mask=ptr::read_unaligned(p.add(16).cast::<u32>());let all=wp as u32==u32::MAX;let start=if all{0}else{wp as usize};let end=if all{PANELS.count(h)}else{start.saturating_add(1)};if end>PANELS.count(h){LAST=87;return;}for i in start..end{if let Some(mut r)=PANELS.row(h,i){r.state=(r.state&!mask)|(state&mask);PANELS.set_row(h,i,r);}}f.rax=1;true},
            0x1013=>{f.rax=((wp as usize)<PANELS.count(h))as u64;true},
            0x104b=>{let Some(p)=phys(lp,48,true)else{LAST=87;return;};let mask=ptr::read_unaligned(p.cast::<u32>());let i=ptr::read_unaligned(p.add(4).cast::<i32>())as usize;let sub=ptr::read_unaligned(p.add(8).cast::<i32>())as usize;let Some(v)=PANELS.row(h,i)else{LAST=87;return;};if sub>=6{LAST=87;return;}if mask&1!=0{let dest=ptr::read_unaligned(p.add(24).cast::<u64>());let cap=ptr::read_unaligned(p.add(32).cast::<u32>())as usize;if panel_text_out(v.cells[sub],dest,cap).is_none(){LAST=87;return;}}if mask&2!=0{ptr::write_unaligned(p.add(36).cast::<i32>(),v.image);}if mask&4!=0{ptr::write_unaligned(p.add(40).cast::<u64>(),v.data);}if mask&8!=0{let m=ptr::read_unaligned(p.add(16).cast::<u32>());ptr::write_unaligned(p.add(12).cast::<u32>(),v.state&m);}f.rax=1;true},
            0x103a|0x103b=>{let n=wp as usize;if n>6||n!=PANELS.cols(h){LAST=87;return;}if n==0{f.rax=1;return;}let Some(p)=phys(lp,n*4,msg==0x103b)else{LAST=87;return;};if msg==0x103a{let mut v=[0usize;6];for i in 0..n{v[i]=ptr::read_unaligned(p.add(i*4).cast::<u32>())as usize;}f.rax=PANELS.order(h,Some(&v[..n])).is_some()as u64;}else if let Some(v)=PANELS.order(h,None){for i in 0..n{ptr::write_unaligned(p.add(i*4).cast::<u32>(),v[i]as u32);}f.rax=1;}true},
            0x1042=>{f.rax=PANELS.selected(h).map_or(u32::MAX as u64,|i|i as u64);true},
            0x1073=>{let Some(p)=phys(lp,48,false)else{LAST=87;return;};let sub=ptr::read_unaligned(p.add(8).cast::<i32>())as usize;let Some(r)=PANELS.row(h,wp as usize)else{LAST=87;return;};if sub>=6{LAST=87;return;}let dest=ptr::read_unaligned(p.add(24).cast::<u64>());let cap=ptr::read_unaligned(p.add(32).cast::<u32>())as usize;f.rax=panel_text_out(r.cells[sub],dest,cap).unwrap_or(0)as u64;true},
            0x1032=>{f.rax=(0..PANELS.count(h)).filter(|i|PANELS.row(h,*i).is_some_and(|r|r.state&2!=0)).count()as u64;true},
            0x100c=>{let start=if wp as u32==u32::MAX{0}else{(wp as usize).saturating_add(1)};let flags=lp as u32;let mask=flags&3;f.rax=(start..PANELS.count(h)).find(|i|PANELS.row(h,*i).is_some_and(|r|r.state&mask==mask)).map_or(u32::MAX as u64,|i|i as u64);true},
            _=>false
        }},
        _ if kind==COMBO=>{match msg{0x407=>{f.rax=PANELS.edit(h).unwrap_or(0);true},0x402|0x403=>{if msg==0x402&&lp!=0&&CONTROLS.count(lp).is_none(){LAST=6;return;}f.rax=PANELS.image(h,0,if msg==0x402{Some(lp)}else{None}).unwrap_or(0);true},0x40e|0x408=>{f.rax=PANELS.ex(h,wp as u32,Some(lp as u32)).unwrap_or(0)as u64;true},0x409=>{f.rax=PANELS.ex(h,0,None).unwrap_or(0)as u64;true},
            0x40c=>{let Some(p)=phys(lp,56,false)else{LAST=87;return;};let mask=ptr::read_unaligned(p.cast::<u32>());let i=ptr::read_unaligned(p.add(8).cast::<i64>());if i != -1{LAST=50;return;}if mask&1!=0{let Some(t)=panel_text(ptr::read_unaligned(p.add(16).cast::<u64>()))else{LAST=87;return;};PANELS.text(h,Some(t));if let Some(e)=PANELS.edit(h){PANELS.text(e,Some(t));}}f.rax=1;true},
            0x14b=>{PANELS.clear(h);true},0x147=>{f.rax=u32::MAX as u64;true},_=>false}},
        _ if kind==STATUS=>{match msg{0x404=>{let n=wp as usize;if n>8{LAST=87;return;}let Some(p)=phys(lp,n*4,false)else{LAST=87;return;};let mut parts=[0i32;8];for i in 0..n{parts[i]=ptr::read_unaligned(p.add(i*4).cast::<i32>());}f.rax=PANELS.parts(h,&parts[..n])as u64;true},0x40b=>{if wp&!0xeff!=0{LAST=50;return;}let Some(t)=panel_text(lp)else{LAST=87;return;};f.rax=PANELS.part(h,(wp&0xff)as usize,Some(t)).is_some()as u64;true},
            0x406=>{let n=PANELS.part_count(h);let cap=(wp as usize).min(n);if cap>0{let Some(p)=phys(lp,cap*4,true)else{LAST=87;return;};for i in 0..cap{ptr::write_unaligned(p.add(i*4).cast::<i32>(),PANELS.part_edge(h,i).unwrap_or(-1));}}f.rax=n as u64;true},
            0x40a=>{let i=wp as usize;let Some(r)=GUI.rect(h)else{LAST=6;return;};let Some(edge)=PANELS.part_edge(h,i)else{LAST=87;return;};let left=if i==0{0}else{PANELS.part_edge(h,i-1).unwrap_or(0).clamp(0,r[2])};let right=if edge<0{r[2]}else{edge.clamp(left,r[2])};let Some(p)=phys(lp,16,true)else{LAST=87;return;};for (j,v) in [left,0,right,r[3]].iter().enumerate(){ptr::write_unaligned(p.add(j*4).cast::<i32>(),*v);}f.rax=1;true},
            0x40c|0x40d=>{let Some(t)=PANELS.part(h,(wp&0xff)as usize,None)else{LAST=87;return;};if msg==0x40d&&panel_text_out(t,lp,t.len+1).is_none(){LAST=87;return;}f.rax=t.len as u64;true},
            _=>false}},
        _ if kind==REBAR=>{match msg{
            0x404=>{let Some(p)=phys(lp,16,false)else{LAST=87;return;};let size=ptr::read_unaligned(p.cast::<u32>());let mask=ptr::read_unaligned(p.add(4).cast::<u32>());if size!=16||mask!=0{LAST=50;return;}f.rax=1;true},
            0x40a=>{let Some(p)=phys(lp,80,false)else{LAST=87;return;};let size=ptr::read_unaligned(p.cast::<u32>());let mask=ptr::read_unaligned(p.add(4).cast::<u32>());let child=ptr::read_unaligned(p.add(40).cast::<u64>());let minw=ptr::read_unaligned(p.add(48).cast::<u32>());let minh=ptr::read_unaligned(p.add(52).cast::<u32>());let width=ptr::read_unaligned(p.add(56).cast::<u32>());if size<80||size>128||mask&!0x71!=0||mask&0x10==0||wp as u32!=u32::MAX||GUI.rect(child).is_none()||minw>16384||minh>16384||width>16384{LAST=87;return;}if PANELS.add_band(h,child){let r=GUI.rect(h).unwrap();GUI.move_window(h,r[0],r[1],r[2].max(width as i32),r[3].max(minh as i32));f.rax=1;}true},
            0x40c=>{f.rax=PANELS.bands(h)as u64;true},_=>false}},
        _ if kind==EDIT=>{match msg{0x102=>{let mut t=PANELS.text(h,None).unwrap_or(TEXT);if wp==8{t.len=t.len.saturating_sub(1);}else if (32..127).contains(&wp)&&t.len<127{t.buf[t.len]=wp as u16;t.len+=1;}PANELS.text(h,Some(t));true},0x100|0x101=>true,_=>false}},
        _=>false
    };
    if !ok{LAST=50;serial::metric("H5K: TRIAL_UNSUPPORTED_NATIVE_CONTROL_MESSAGE=",msg as u64);serial::metric("H5K: COMPAT1041_CONTROL_KIND=",kind);serial::metric("H5K: COMPAT1041_CONTROL_WPARAM=",wp);serial::metric("H5K: COMPAT1041_CONTROL_LPARAM=",lp);let d=alloc::format!("Native control message 0x{:x}",msg);let n=d.len().min(192);ptr::copy_nonoverlapping(d.as_ptr(),ptr::addr_of_mut!(DETAIL).cast::<u8>(),n);DETAIL_LEN=n;H5_TRIAL_STATUS=4;}
}
unsafe fn list_column(f:&mut Frame,h:u64,msg:u32,i:usize,lp:u64){
    if msg==0x1061{f.rax=u32::MAX as u64;}
    let Some(p)=phys(lp,4,false)else{LAST=87;return;};
    let mask=ptr::read_unaligned(p.cast::<u32>());
    if mask&!0x3f!=0{LAST=50;return;}
    let size=if mask&0x20!=0{40}else if mask&0x10!=0{36}else{32};
    let Some(p)=phys(lp,size,msg==0x105f)else{LAST=87;return;};
    let mut col=if msg==0x1061{crate::winpanel::Column{subitem:i as i32,..crate::winpanel::COL}}else{let Some(c)=PANELS.col(h,i)else{LAST=87;return;};c};
    if msg==0x105f{
        if mask&4!=0{let text=ptr::read_unaligned(p.add(16).cast::<u64>());let cap=ptr::read_unaligned(p.add(24).cast::<i32>());if cap<=0||panel_text_out(col.text,text,cap as usize).is_none(){LAST=87;return;}}
        for (bit,off,v) in [(1,4,col.fmt),(2,8,col.width),(8,28,col.subitem),(16,32,col.image),(32,36,PANELS.order(h,None).and_then(|o|o[..PANELS.cols(h)].iter().position(|v|*v==i)).unwrap_or(i)as i32)]{if mask&bit!=0{ptr::write_unaligned(p.add(off).cast::<i32>(),v);}}
        f.rax=1;serial::line("H5K: COMPAT1041_COLUMN_READ");return;
    }
    if mask&1!=0{col.fmt=ptr::read_unaligned(p.add(4).cast::<i32>());}
    if mask&2!=0{col.width=ptr::read_unaligned(p.add(8).cast::<i32>());}
    if mask&4!=0{let Some(t)=panel_text(ptr::read_unaligned(p.add(16).cast::<u64>()))else{LAST=87;return;};col.text=t;}
    if mask&8!=0{col.subitem=ptr::read_unaligned(p.add(28).cast::<i32>());}
    if mask&16!=0{col.image=ptr::read_unaligned(p.add(32).cast::<i32>());}
    let order=if mask&32!=0{Some(ptr::read_unaligned(p.add(36).cast::<i32>()))}else{None};
    let n=PANELS.cols(h)+if msg==0x1061{1}else{0};
    if order.is_some_and(|v|v<0||v as usize>=n){LAST=87;return;}
    if msg==0x1061{if PANELS.insert_col(h,i,col).is_none(){LAST=87;return;}f.rax=i as u64;}
    else{if !PANELS.set_col(h,i,col){LAST=87;return;}f.rax=1;}
    if let Some(v)=order{if let Some(mut o)=PANELS.order(h,None){if let Some(at)=o[..n].iter().position(|a|*a==i){let target=v as usize;if at<target{o.copy_within(at+1..=target,at);}else if at>target{o.copy_within(target..at,target+1);}o[target]=i;PANELS.order(h,Some(&o[..n]));}}}
}
unsafe fn panel_begin(f:&mut Frame,h:u64,mode:u8,proc:u64,param:u64)->bool{
    if PANEL_CALL.is_some()||f.rsp<STACK+2048||f.rsp>TOP{return false;}
    let Some(parent)=GUI.parent(h)else{return false;};let proc=if mode==2{let Some(p)=GUI.procedure(parent).filter(|p|executable(*p))else{return false;};p}else{proc};
    let scratch=(f.rsp-1024)&!15;let cb=scratch-48-8;if phys(cb,1080,true).is_none(){return false;}
    let v=PanelCall{mode,h,proc,param,sp:f.rsp,rip:f.rip,cb,scratch,i:if mode==1{1}else{0},j:0};
    PANEL_CALL=Some(v);if panel_next(f){true}else{PANEL_CALL=None;false}
}
unsafe fn panel_next(f:&mut Frame)->bool{
    let Some(mut c)=PANEL_CALL else{return false;};
    if c.mode==1{
        if c.i>=PANELS.count(c.h){PANEL_CALL=None;f.rsp=c.sp;f.rip=c.rip;f.rax=1;return true;}
        let Some(a)=PANELS.row(c.h,c.j)else{return false;};let Some(b)=PANELS.row(c.h,c.j+1)else{return false;};
        f.rcx=a.data;f.rdx=b.data;f.r8=c.param;f.r9=0;
    }else{
        let count=PANELS.count(c.h);let cols=PANELS.cols(c.h).max(1);
        while c.i<count{let Some(row)=PANELS.row(c.h,c.i)else{return false;};if c.j<cols&&(row.callback&1!=0||row.callback&(1<<c.j)!=0){break;}c.j+=1;if c.j>=cols{c.i+=1;c.j=0;}}
        if c.i>=count{PANEL_CALL=None;f.rsp=c.sp;f.rip=c.rip;f.rax=0;serial::line("H5K: ORIGINAL_GUI_LIST_CALLBACK_TEXT_READY");return true;}
        let row=PANELS.row(c.h,c.i).unwrap();let p=phys(c.scratch,600,true).unwrap();ptr::write_bytes(p,0,600);
        ptr::write_unaligned(p.cast::<u64>(),c.h);let id=GUI.id(c.h).unwrap_or(0);ptr::write_unaligned(p.add(8).cast::<u64>(),id);ptr::write_unaligned(p.add(16).cast::<i32>(),-177);
        ptr::write_unaligned(p.add(24).cast::<u32>(),1);ptr::write_unaligned(p.add(28).cast::<i32>(),c.i as i32);ptr::write_unaligned(p.add(32).cast::<i32>(),c.j as i32);ptr::write_unaligned(p.add(48).cast::<u64>(),c.scratch+128);ptr::write_unaligned(p.add(56).cast::<u32>(),128);ptr::write_unaligned(p.add(64).cast::<u64>(),row.data);
        f.rcx=GUI.parent(c.h).unwrap_or(0);f.rdx=0x4e;f.r8=id;f.r9=c.scratch;
    }
    if !write64(c.cb,AUX+0xe80){return false;}PANEL_CALL=Some(c);f.rsp=c.cb;f.rip=c.proc;true
}
unsafe fn panel_return(f:&mut Frame,value:u64){
    let Some(mut c)=PANEL_CALL else{H5_TRIAL_STATUS=4;return;};
    if f.rip!=AUX+0xe8a||f.rsp!=c.cb+8{H5_TRIAL_STATUS=4;return;}
    if c.mode==1{
        if value as i32>0{if !PANELS.swap(c.h,c.j,c.j+1){H5_TRIAL_STATUS=4;return;}}
        c.j+=1;if c.j>=PANELS.count(c.h)-c.i{c.i+=1;c.j=0;}
    }else{
        let Some(p)=phys(c.scratch+48,8,false)else{H5_TRIAL_STATUS=4;return;};let at=ptr::read_unaligned(p.cast::<u64>());
        let Some(t)=panel_text(at)else{H5_TRIAL_STATUS=4;return;};let Some(mut row)=PANELS.row(c.h,c.i)else{H5_TRIAL_STATUS=4;return;};row.cells[c.j]=t;PANELS.set_row(c.h,c.i,row);
        c.j+=1;if c.j>=PANELS.cols(c.h).max(1){c.i+=1;c.j=0;}
    }
    PANEL_CALL=Some(c);if !panel_next(f){H5_TRIAL_STATUS=4;}
}
unsafe fn class_lookup_test()->bool{
    GUI=crate::winwindow::Desktop::new();GUI_ACTIVE=true;let name=ENV+0x800;let out=ENV+0x880;
    if !shell_write(name,b"TestPanel",true,64){return false;}
    let mut f=Frame{rax:0,rcx:0,rdx:0,r8:0,r9:0,rip:0,cs:0,flags:0,rsp:0,ss:0};
    class_api(&mut f,220,BASE,name,out,0);if f.rax!=0||LAST!=1411{return false;}
    let Some(a)=GUI.register(b"TestPanel",0x1234)else{return false;};GUI_CLASS_INFO[a as usize-1][8..16].copy_from_slice(&0x1234u64.to_le_bytes());
    class_api(&mut f,220,BASE,name,out,0);let ok=f.rax==1&&phys(out+8,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0x1234);
    GUI_ACTIVE=false;GUI=crate::winwindow::Desktop::new();ok
}
unsafe fn class_api(f:&mut Frame,k:u8,x:u64,y:u64,z:u64,w:u64){
    if !GUI_ACTIVE{LAST=50;return;}
    match k{
        220=>{let Some(out)=phys(z,72,true)else{LAST=87;return;};if x!=0&&x!=BASE{LAST=6;return;}
            let atom=if y>0&&y<=0xffff{Some(y as u16)}else{let mut b=[0u8;64];let Some(n)=read_ascii(y,true,&mut b)else{LAST=87;return;};GUI.atom(&b[..n])};
            let Some(a)=atom.filter(|a|*a>0&&*a<=16)else{LAST=1411;return;};let Some(proc)=GUI.class_proc(a)else{LAST=1411;return;};
            if crate::winpanel::native(proc)||proc==crate::wincontrols::TOOLBAR_PROC{ptr::write_bytes(out,0,72);ptr::write_unaligned(out.add(8).cast::<u64>(),proc);ptr::write_unaligned(out.add(64).cast::<u64>(),y);}else{ptr::copy_nonoverlapping(GUI_CLASS_INFO[a as usize-1].as_ptr(),out,72);}
            f.rax=1;},
        221=>{let Some(p)=phys(x,8,false)else{LAST=87;return;};if ptr::read_unaligned(p.cast::<u32>())!=8{LAST=87;return;}let flags=ptr::read_unaligned(p.add(4).cast::<u32>());if flags&!0x7fff!=0{LAST=87;return;}
            // Register only supported native class models. No claim about unsupported requested classes.
            for (mask,name,proc) in [(1,b"SysListView32".as_slice(),crate::winpanel::LIST),(4,b"ToolbarWindow32".as_slice(),crate::wincontrols::TOOLBAR_PROC),(4,b"msctls_statusbar32".as_slice(),crate::winpanel::STATUS),(0x400,b"ReBarWindow32".as_slice(),crate::winpanel::REBAR),(0x200,b"ComboBoxEx32".as_slice(),crate::winpanel::COMBO)]{if flags&mask!=0&&GUI.atom(name).is_none()&&GUI.register(name,proc).is_none(){LAST=8;return;}}
            f.rax=if flags&!(1|4|0x200|0x400)==0{1}else{LAST=50;0};},
        222=>{f.rax=GUI.child_id(x,y as u32 as u64).unwrap_or(0);},
        223=>{if GUI.rect(x).is_none(){LAST=6;return;}if PANELS.kind(x).is_some(){let Some(t)=panel_text(y)else{LAST=87;return;};PANELS.text(x,Some(t));f.rax=1;}else{dispatch_window(f,x,0xc,0,y);}},
        224=>{if let Some(t)=PANELS.text(x,None){if let Some(n)=panel_text_out(t,y,z as usize){f.rax=n as u64;}else{LAST=87;}}else{dispatch_window(f,x,0xd,z,y);}},
        225=>{if let Some(t)=PANELS.text(x,None){f.rax=t.len as u64;}else{dispatch_window(f,x,0xe,0,0);}},
        226=>{ // stock background/color values are logical RGB; no GDI brush handle.
            let color=match x as u32{0|4|15=>0x00f0f0f0,5|14=>0x00ffffff,8|18=>0,13=>0x00c56b20,_=>{LAST=87;return;}};f.rax=color;
        },
        227=>toolbar_create(f,x,y,z,w),
        233=>status_create(f,x,y,z,w),
        228=>{if GUI.rect(x).is_none()||w!=0||y==0||z==0||z>u32::MAX as u64{LAST=87;return;}let period=z.div_ceil(10).max(1);let now=platform::ticks();let timers=&mut *ptr::addr_of_mut!(GUI_TIMERS);let i=timers.iter().position(|t|t.h==x&&t.id==y).or_else(||timers.iter().position(|t|t.h==0));if let Some(i)=i{timers[i]=GuiTimer{h:x,id:y,period,due:now.wrapping_add(period)};f.rax=y;}else{LAST=8;}},
        229=>{let timers=&mut *ptr::addr_of_mut!(GUI_TIMERS);if let Some(t)=timers.iter_mut().find(|t|t.h==x&&t.id==y){*t=GUI_TIMER;f.rax=1;}else{LAST=87;}},
        230|231=>{let Some(r)=GUI.rect(x)else{LAST=6;return;};let Some(p)=phys(y,44,k==230)else{LAST=87;return;};if ptr::read_unaligned(p.cast::<u32>())!=44{LAST=87;return;}if k==230{ptr::write_bytes(p.add(4),0,40);ptr::write_unaligned(p.add(8).cast::<u32>(),if GUI.visible(x){1}else{0});for(i,v)in [r[0],r[1],r[0]+r[2],r[1]+r[3]].iter().enumerate(){ptr::write_unaligned(p.add(28+i*4).cast::<i32>(),*v);}f.rax=1;}else{let vals=[28,32,36,40].map(|i|ptr::read_unaligned(p.add(i).cast::<i32>()));let (Some(ww),Some(hh))=(vals[2].checked_sub(vals[0]),vals[3].checked_sub(vals[1]))else{LAST=87;return;};if GUI.move_window(x,vals[0],vals[1],ww,hh)&&GUI.show(x,ptr::read_unaligned(p.add(8).cast::<u32>())!=0){let lp=(ww as u16 as u64)|((hh as u16 as u64)<<16);GUI.post(crate::winwindow::Message{hwnd:x,id:5,wparam:0,lparam:lp});f.rax=1;}else{LAST=87;}}},
        232=>{ // Accelerator matching for unmodified virtual-key entries only.
            let Some(m)=phys(z,48,false)else{LAST=87;return;};if GUI.rect(x).is_none(){LAST=6;return;}let Some(r)=(&*ptr::addr_of!(GUI_RESOURCES)).iter().find(|r|r.handle==y&&r.kind==9&&y!=0)else{LAST=6;return;};
            let msg=ptr::read_unaligned(m.add(8).cast::<u32>());let key=ptr::read_unaligned(m.add(16).cast::<u64>());if msg!=0x100{return;}let b=core::slice::from_raw_parts(ptr::addr_of!(IMAGE.0).cast::<u8>().add(r.offset),r.len);
            for v in b.chunks_exact(8){let flags=u16at(v,0).unwrap_or(0);let code=u16at(v,2).unwrap_or(0);let id=u16at(v,4).unwrap_or(0);if flags&0x1d==1&&key==code as u64{GUI.post(crate::winwindow::Message{hwnd:x,id:0x111,wparam:0x10000|id as u64,lparam:0});f.rax=1;break;}}
        },
        _=>LAST=50
    }
}
unsafe fn gui_startup_api(f:&mut Frame,k:u8,x:u64,y:u64,z:u64,w:u64){
    if !GUI_ACTIVE{LAST=50;return;}
    match k{
        153=>{ // Legacy InitCommonControls is void; v6 performs no registration here.
            COMMON_INIT_SEEN=true;serial::line("H5K: GUI_COMMON_CONTROLS_INIT_REACHED");
        },
        154=>f.rax=((GUI_DIALOG_Y<<16)|GUI_DIALOG_X)as u64,
        155=>{if x as u32!=0x30||y!=0||w!=0{LAST=50;return;}
            let Some(p)=phys(z,16,true)else{LAST=87;return;};
            for(i,v)in [0i32,0,GUI_WORK_WIDTH,GUI_WORK_HEIGHT].iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<i32>(),*v);}
            f.rax=1;
        },
        // No COM apartment or drag/drop support yet. Return E_NOTIMPL, not S_OK.
        156=>f.rax=0x80004001,
        157=>{}, // No apartment was acquired.
        158=>{match load_string_resource(x,y as u32,z,w as u32){Ok(n)=>f.rax=n,Err(e)=>LAST=e}},
        161..=164=>{let typ=match k{161=>14,162=>12,163=>4,_=>9};match gui_resource(x,y,typ){Ok(h)=>f.rax=h,Err(e)=>LAST=e}},
        165=>{if GUI.rect(x).is_none(){LAST=6;return;}match y as u32{0x81=>f.rax=1,1|0x82|0x18=>{},_=>LAST=50}},
        166=>{let Some(r)=GUI.rect(x)else{LAST=6;return;};let Some(p)=phys(y,16,true)else{LAST=87;return;};let v=[0,0,r[2],r[3]];for(i,n)in v.iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<i32>(),*n);}f.rax=1;},
        167=>{if GUI.rect(x).is_some(){f.rax=1;}else{LAST=6;}},
        168=>{if GUI.rect(x).is_none(){LAST=6;return;}f.rax=GUI.visible(x) as u64;},
        169|170=>{match clipboard_format(x,k==169){Ok(n)=>f.rax=n as u64,Err(e)=>LAST=e}},
        171=>{match clipboard_format_name(x as u32,y,z as i32){Ok(n)=>f.rax=n,Err(e)=>LAST=e}},
        172=>{if let Some(h)=GUI.menu(x){f.rax=h;}else{LAST=6;}},
        173=>{if y!=0&&!gui_resource_valid(y,4){LAST=6;return;}if GUI.set_menu(x,y){f.rax=1;}else{LAST=6;}},
        174=>{if let Some(h)=GUI.parent(x){f.rax=h;}else{LAST=6;}},
        175=>{if let Some(id)=GUI.id(x){f.rax=id as u32 as u64;}else{LAST=6;}},
        176=>{if let Some(v)=GUI.long(x,y as i32){f.rax=v;}else{LAST=87;}},
        177=>{let old=if y as i32==-4{if !executable(z)&&!crate::winpanel::native(z)&&z!=crate::wincontrols::TOOLBAR_PROC{LAST=87;return;}GUI.set_proc(x,z)}else{GUI.set_long(x,y as i32,z)};if let Some(v)=old{f.rax=v;}else{LAST=87;}},
        178=>{let Some(r)=GUI.screen_rect(x)else{LAST=6;return;};let Some(p)=phys(y,16,true)else{LAST=87;return;};for(i,n)in r.iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<i32>(),*n);}f.rax=1;},
        179=>{f.rax=MENUS.create().unwrap_or(0);if f.rax==0{LAST=8;}},
        180=>{f.rax=MENUS.get(x,y as u32,true).map_or(0,|i|i.sub);},
        181=>{f.rax=MENUS.count(x).map_or(u32::MAX as u64,|n|n as u64);},
        182..=184=>menu_info(f,k,x,y as u32,z as u32!=0,w),
        185=>{if MENUS.destroy(x){f.rax=1;}else{LAST=1401;}},
        186|187=>{if MENUS.remove(x,y as u32,z as u32&0x400!=0,k==187){f.rax=1;}else{LAST=1456;}},
        188=>f.rax=MENUS.get(x,y as u32,true).filter(|i|i.sub==0).map_or(u32::MAX as u64,|i|i.id as u64),
        189=>{let Some(v)=MENUS.get(x,y as u32,z as u32&0x400!=0)else{f.rax=u32::MAX as u64;return;};f.rax=(v.typ|v.state|if v.sub!=0{0x10|((MENUS.count(v.sub).unwrap_or(0)as u32)<<8)}else{0})as u64;},
        190|191=>{let pos=z as u32&0x400!=0;let Some(mut v)=MENUS.get(x,y as u32,pos)else{f.rax=u32::MAX as u64;return;};let mask=if k==190{8}else{3};let prev=v.state&mask;v.state=(v.state&!mask)|(z as u32&mask);f.rax=if MENUS.set(x,y as u32,pos,v){prev as u64}else{u32::MAX as u64};},
        192=>{if GUI.move_window(x,y as i32,z as i32,w as i32,arg(f,40).unwrap_or(u64::MAX)as i32){f.rax=1;}else{LAST=87;}},
        193=>{if let Some(old)=GUI.set_focus(x){f.rax=old;}else{LAST=6;}},
        194=>f.rax=GUI.focus(),
        195=>{if GUI.rect(x).is_none(){LAST=6;return;}let Some(p)=phys(y,8,true)else{LAST=87;return;};let Some(r)=GUI.screen_rect(x)else{LAST=87;return;};let a=ptr::read_unaligned(p.cast::<i32>());let b=ptr::read_unaligned(p.add(4).cast::<i32>());let (a,b)=(a.checked_sub(r[0]),b.checked_sub(r[1]));let (Some(a),Some(b))=(a,b)else{LAST=87;return;};ptr::write_unaligned(p.cast::<i32>(),a);ptr::write_unaligned(p.add(4).cast::<i32>(),b);f.rax=1;},
        197=>{dispatch_window(f,x,y as u32,z,w);},
        198=>{match gui_resource(x,y,2){Ok(h)=>{let Some(r)=(&*ptr::addr_of!(GUI_RESOURCES)).iter().find(|r|r.handle==h)else{return;};let b=core::slice::from_raw_parts(ptr::addr_of!(IMAGE.0).cast::<u8>().add(r.offset),r.len);if crate::wincontrols::dib_size(b).is_some(){f.rax=h;}else{LAST=13;}},Err(e)=>LAST=e}},
        199=>{let r=(&mut *ptr::addr_of_mut!(GUI_RESOURCES)).iter_mut().find(|r|r.handle==x&&r.kind==2&&x!=0);if let Some(r)=r{*r=EMPTY_GUI_RESOURCE;f.rax=1;}else{LAST=6;}},
        200=>{if z as u32&!0x21!=0{LAST=50;return;}f.rax=CONTROLS.create_list(x as u32,y as u32).unwrap_or(0);if f.rax==0{LAST=87;}},
        201=>f.rax=CONTROLS.count(x).map_or(u32::MAX as u64,|n|n as u64),
        202=>{f.rax=u32::MAX as u64;let Some(r)=(&*ptr::addr_of!(GUI_RESOURCES)).iter().find(|r|r.handle==y&&r.kind==2&&y!=0)else{LAST=6;return;};let b=core::slice::from_raw_parts(ptr::addr_of!(IMAGE.0).cast::<u8>().add(r.offset),r.len);let Some((width,height))=crate::wincontrols::dib_size(b)else{LAST=13;return;};if let Some(n)=CONTROLS.add_image(x,crate::wincontrols::Image{offset:r.offset,len:r.len,mask:z as u32},width,height){f.rax=n as u64;}else{LAST=87;}},
        203=>{if CONTROLS.destroy_list(x){f.rax=1;}else{LAST=6;}},
        204=>{f.rax=u32::MAX as u64;
            if y!=0||z!=0||w!=0||phys(x,48,true).is_none(){LAST=87;return;}
            if let Some(m)=GUI.peek(true){let p=phys(x,48,true).unwrap();ptr::write_bytes(p,0,48);ptr::write_unaligned(p.cast::<u64>(),m.hwnd);ptr::write_unaligned(p.add(8).cast::<u32>(),m.id);ptr::write_unaligned(p.add(16).cast::<u64>(),m.wparam);ptr::write_unaligned(p.add(24).cast::<u64>(),m.lparam);f.rax=(m.id!=0x12)as u64;}
            else if LIVE_REQUEST&&CREATION_DEPTH==0&&CODEC_PENDING.is_none()&&PANEL_CALL.is_none(){f.rip-=2;f.rax=if LAST_API<208{LAST_API as u64}else{1024+LAST_API as u64};H5_TRIAL_STATUS=5;}
            else{LAST=50;H5_TRIAL_STATUS=4;}
        },
        205=>{if phys(x,48,false).is_none(){LAST=87;}}, // WM_CHAR supplied by input broker
        206=>{if !GUI.post(crate::winwindow::Message{hwnd:0,id:0x12,wparam:x as u32 as u64,lparam:0}){LAST=8;}},
        207|208=>{if GUI.rect(x).is_none(){LAST=6;return;}if k==208&&y!=0&&phys(y,16,false).is_none(){LAST=87;return;}if GUI.post(crate::winwindow::Message{hwnd:x,id:0xf,wparam:0,lparam:0}){f.rax=1;}else{LAST=8;}},
        196=>{if GUI.rect(x).is_none(){LAST=6;return;}let Some(p)=phys(y,8,true)else{LAST=87;return;};let Some(r)=GUI.screen_rect(x)else{LAST=87;return;};let (Some(a),Some(b))=(ptr::read_unaligned(p.cast::<i32>()).checked_add(r[0]),ptr::read_unaligned(p.add(4).cast::<i32>()).checked_add(r[1]))else{LAST=87;return;};ptr::write_unaligned(p.cast::<i32>(),a);ptr::write_unaligned(p.add(4).cast::<i32>(),b);f.rax=1;},
        _=>LAST=50
    }
}
unsafe fn gui_startup_test()->bool{
    GUI_ACTIVE=true;
    let mut f=Frame{rax:0,rcx:0,rdx:0,r8:0,r9:0,rip:0,cs:0,flags:0,rsp:0,ss:0};
    gui_startup_api(&mut f,153,0,0,0,0);
    let common=COMMON_INIT_SEEN&&kind("COMCTL32.dll","#0011")==153&&kind("comctl32.dll","InitCommonControls")==153;
    gui_startup_api(&mut f,154,0,0,0,0);let units=f.rax==((GUI_DIALOG_Y<<16)|GUI_DIALOG_X)as u64;
    let addr=ENV+0x800;f.rax=0;gui_startup_api(&mut f,155,0x30,0,addr,0);
    let rect=phys(addr,16,false).is_some_and(|p|ptr::read_unaligned(p.add(8).cast::<i32>())==GUI_WORK_WIDTH&&ptr::read_unaligned(p.add(12).cast::<i32>())==GUI_WORK_HEIGHT);
    let geom=f.rax==1&&rect;f.rax=0;gui_startup_api(&mut f,155,0x30,0,1,0);let bad=f.rax==0&&LAST==87;
    gui_startup_api(&mut f,156,0,0,0,0);let ole=f.rax==0x80004001;
    GUI_ACTIVE=false;common&&units&&geom&&bad&&ole
}
unsafe fn gui_creation_test()->bool{
    GUI=crate::winwindow::Desktop::new();GUI_ACTIVE=true;
    let r=(||{
        if gui_resource(0,999,12).is_ok(){return false;}
        let Ok(cursor)=gui_resource(0,32644,12)else{return false;};if !gui_resource_valid(cursor,12)||gui_resource_valid(cursor,14){return false;}
        IMAGE_SIZE=4096;ptr::addr_of_mut!(PT0.0).cast::<u64>().write(ptr::addr_of!(IMAGE)as u64|5);
        let raw=ptr::addr_of_mut!(IMAGE.0).cast::<u8>();
        // First stage simulates a successful NCCREATE return; second is a real guest
        // callback returning zero via RET through the production callback trampoline.
        // First stage jumps into the same trampoline with RAX=1.
        let first=[0xb8u8,1,0,0,0,0x48,0xb9,0x40,0x0e,0x20,0,1,0,0,0,0xff,0xe1];
        ptr::copy_nonoverlapping(first.as_ptr(),raw,first.len());
        let proc=[0x31u8,0xc0,0xc3];ptr::copy_nonoverlapping(proc.as_ptr(),raw.add(32),proc.len());
        let Some(atom)=GUI.register(b"CallbackTest",BASE+32)else{return false;};
        let Some(h)=GUI.create_sync(atom,0,[0,0,100,100])else{return false;};
        let mut f=Frame{rax:0,rcx:0,rdx:0,r8:0,r9:0,rip:AUX+0xe00,cs:0,flags:0,rsp:TOP-40,ss:0};
        if !begin_creation(&mut f,h,BASE+32,[0,0,100,100],0,0,BASE,0,0,0,0,0)||GUI.peek(false).is_some(){return false;}
        enter(BASE,50)==1&&EXIT==h as u32&&CREATION_DEPTH==0&&GUI.rect(h).is_some()
    })();GUI_ACTIVE=false;GUI=crate::winwindow::Desktop::new();r
}
unsafe fn clipboard_and_nested_test()->bool{
    GUI=crate::winwindow::Desktop::new();GUI_ACTIVE=true;
    let ok=(||{
        let v=ENV+0x800;let p=phys(v,64,true).unwrap();
        for(i,c)in "FileGroupDescriptorW".encode_utf16().chain(core::iter::once(0)).enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),c);}
        let Ok(a)=clipboard_format(v,true)else{return false;};
        let q=phys(v+64,64,true).unwrap();let name=b"filegroupdescriptorw\0";ptr::copy_nonoverlapping(name.as_ptr(),q,name.len());
        if a!=0xc000||clipboard_format(v+64,false)!=Ok(a)||clipboard_format(1,true).is_ok()||clipboard_format_name(a,v+128,5)!=Ok(4){return false;}
        let out=phys(v+128,10,false).unwrap();if ptr::read_unaligned(out.cast::<u16>())!=b'F' as u16||ptr::read_unaligned(out.add(8).cast::<u16>())!=0{return false;}
        IMAGE_SIZE=4096;ptr::addr_of_mut!(PT0.0).cast::<u64>().write(ptr::addr_of!(IMAGE)as u64|5);
        let Some(atom)=GUI.register(b"Nested",BASE+32)else{return false;};
        let Some(h)=GUI.create_sync(atom,0,[0,0,100,100])else{return false;};
        let Some(ch)=GUI.create_sync(atom,h,[1,2,10,10])else{return false;};
        let mut f=Frame{rax:0,rcx:0,rdx:0,r8:0,r9:0,rip:BASE+100,cs:0,flags:0,rsp:TOP-40,ss:0};
        if !begin_creation(&mut f,h,BASE+32,[0,0,100,100],0,0,BASE,0,0,0,0,0){return false;}
        f.rip=AUX+0xe4a;creation_return(&mut f,1);
        let outer=CREATIONS[0];if outer.phase!=2{return false;}
        f.rsp-=128;f.rip=BASE+200;
        let saved=f.rsp;
        if !begin_creation(&mut f,ch,BASE+32,[1,2,10,10],0x40000000,0,BASE,77,h,0,0,0){return false;}
        f.rip=AUX+0xe4a;creation_return(&mut f,1);f.rip=AUX+0xe4a;creation_return(&mut f,0);
        if CREATION_DEPTH!=1||f.rax!=ch||f.rsp!=saved||f.rip!=BASE+200{return false;}
        f.rip=AUX+0xe4a;creation_return(&mut f,u32::MAX as u64);
        CREATION_DEPTH==0&&f.rax==0&&f.rip==BASE+100&&GUI.rect(h).is_none()&&GUI.rect(ch).is_none()
    })();GUI_ACTIVE=false;GUI=crate::winwindow::Desktop::new();ok
}
unsafe fn session_test()->bool{
    reset();GUI=crate::winwindow::Desktop::new();GUI_ACTIVE=true;LIVE_REQUEST=true;
    let data=ptr::addr_of_mut!(DATA.0).cast::<u8>();let mut a=EMPTY;a.kind=204;a.dn=10;a.dll[..10].copy_from_slice(b"user32.dll");a.nn=11;a.name[..11].copy_from_slice(b"GetMessageW");APIS[0]=a;N=1;
    let code=[0xbbu8,0x39,0,0,0,0x48,0xb9,0x00,0x18,0x20,0,1,0,0,0,0x31,0xd2,0x45,0x31,0xc0,0x45,0x31,0xc9,0x31,0xc0,0xcd,0x81,0x89,0xd8,0xc3];
    ptr::copy_nonoverlapping(code.as_ptr(),data,code.len());
    if enter(AUX,50)!=5{return false;}
    if !GUI.post(crate::winwindow::Message{hwnd:0,id:0x12,wparam:0,lparam:0}){return false;}
    H5_RESUME=1;let status=enter(0,50);let ok=status==1&&EXIT==57&&phys(ENV+0x808,4,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u32>())==0x12);
    GUI_ACTIVE=false;LIVE_REQUEST=false;ok
}
unsafe fn map_fixture_pages(file:&[u8],offset:usize,size:usize)->bool{map_image_pages(file,offset,size,ptr::addr_of!(IMAGE)as u64,ptr::addr_of_mut!(PT0.0).cast::<u64>())}
unsafe fn map_image_pages(file:&[u8],offset:usize,size:usize,raw:u64,table:*mut u64)->bool{
    let Some(pe)=u32at(file,60).map(|v|v as usize)else{return false;};let opt=pe+24;
    let n=u16at(file,pe+6).unwrap_or(0)as usize;let opts=u16at(file,pe+20).unwrap_or(0)as usize;
    let headers=u32at(file,opt+60).unwrap_or(0)as usize;
    if offset+size>LIMIT||offset%4096!=0||headers>size{return false;}
    for i in 0..headers.div_ceil(4096){let j=offset/4096+i;table.add(j).write(raw+j as u64*4096|5|NX);}
    for i in 0..n{let s=opt+opts+i*40;let va=u32at(file,s+12).unwrap_or(u32::MAX)as usize;let span=u32at(file,s+8).unwrap_or(0).max(u32at(file,s+16).unwrap_or(0))as usize;let attr=u32at(file,s+36).unwrap_or(0);
        if va.checked_add(span).is_none_or(|v|v>size){return false;}
        let flags=5|if attr&0x80000000!=0{2}else{0}|if attr&0x20000000==0{NX}else{0};
        for i in va/4096..(va+span).div_ceil(4096){let j=offset/4096+i;table.add(j).write(raw+j as u64*4096|flags);}
    }true
}
const GUI_FIXTURE_EXE:&[u8]=include_bytes!("../target/hi5-fixture/h5gui.exe");
const GUI_FIXTURE_DLL:&[u8]=include_bytes!("../target/hi5-fixture/h5dll.dll");
pub fn run_gui_fixture()->bool{run_gui_fixture_bytes(GUI_FIXTURE_EXE,GUI_FIXTURE_DLL)}
pub fn run_approved_gui_files(exe:&[u8],dll:&[u8])->bool{
    if exe!=GUI_FIXTURE_EXE||dll!=GUI_FIXTURE_DLL{return false;}
    run_gui_fixture_bytes(exe,dll)
}
#[allow(non_snake_case)]
fn run_gui_fixture_bytes(EXE:&[u8],DLL:&[u8])->bool{unsafe{
    const OFF:usize=1024*1024;
    GUI_RECT=None;GUI_DC=0;GUI_ACTIVE=false;GUI=crate::winwindow::Desktop::new();
    if !supported()||!crate::pegraph::no_special_dirs(EXE)||!crate::pegraph::no_special_dirs(DLL){serial::line("H5K: GUI_FIXTURE_LAYOUT");return false;}
    reset();
    let image=&mut *ptr::addr_of_mut!(IMAGE.0);let seen=&mut *ptr::addr_of_mut!(SEEN);
    let (exe,dll)=image.split_at_mut(OFF);
    let er=match relocate::map_at(EXE,exe,seen,Some(BASE)){Ok(r)=>r,Err(e)=>{serial::line(e);return false;}};
    let dr=match relocate::map_dll(DLL,dll,seen,BASE+OFF as u64){Ok(r)=>r,Err(e)=>{serial::line(e);return false;}};
    if imports::inspect(DLL,|_,_|{}).map_or(true,|r|r.functions!=0||r.delayed){return false;}
    let mut ok=true;let mut linked=0;let data=ptr::addr_of_mut!(DATA.0).cast::<u8>();
    let report=imports::inspect_slots(EXE,|module,symbol,slot|{
        let at=slot as usize;if at+8>er.size||at%8!=0{ok=false;return;}
        let target=if module.eq_ignore_ascii_case("h5dll.dll"){
            if let Some(v)=crate::pegraph::export(&dll[..dr.size],symbol){linked+=1;BASE+OFF as u64+v as u64}else{ok=false;return;}
        }else{
            let imports::Symbol::Name(name)=symbol else{ok=false;return;};let k=kind(module,name);let i=N;
            if !(125..=132).contains(&k)||i>=208||module.len()>48||name.len()>128{ok=false;return;}
            let mut a=EMPTY;a.dn=module.len();a.dll[..a.dn].copy_from_slice(module.as_bytes());a.nn=name.len();a.name[..a.nn].copy_from_slice(name.as_bytes());a.kind=k;
            ptr::addr_of_mut!(APIS).cast::<Api>().add(i).write(a);N+=1;let stub=[0xb8,i as u8,0,0,0,0xcd,0x81,0xc3];ptr::copy_nonoverlapping(stub.as_ptr(),data.add(i*16),stub.len());AUX+i as u64*16
        };
        exe[at..at+8].copy_from_slice(&target.to_le_bytes());
    });
    if !ok||linked!=1||report.map_or(true,|r|r.delayed)||!map_fixture_pages(EXE,0,er.size)||!map_fixture_pages(DLL,OFF,dr.size){serial::line("H5K: GUI_FIXTURE_BIND_FAILED");return false;}
    IMAGE_SIZE=OFF+dr.size;let Some(entry)=crate::pegraph::entry(EXE)else{return false;};
    GUI_ACTIVE=true;let status=enter(BASE+entry as u64,300);GUI_ACTIVE=false;
    serial::metric("H5K: GUI_PE_EXIT=",EXIT as u64);serial::metric("H5K: GUI_PE_STATUS=",status);serial::metric("H5K: GUI_PE_FAULT=",H5_TRIAL_FAULT);
    let passed=status==1&&EXIT==42&&GUI_RECT==Some((8,8,172,70))&&GUI_DC==0;
    if passed{serial::line("H5K: GUI_PE_DLL_EXECUTED");}else{GUI_RECT=None;}
    passed
}}
fn api_offset(i:usize)->usize{if i<208{i*16}else{0x3000+(i-208)*16}}
unsafe fn api_stub(i:usize)->u64{
    let id=if i<208{i as u32}else{1024+i as u32};let b=id.to_le_bytes();
    let stub=[0xb8,b[0],b[1],b[2],b[3],0xcd,0x81,0xc3];let at=api_offset(i);
    ptr::copy_nonoverlapping(stub.as_ptr(),ptr::addr_of_mut!(DATA.0).cast::<u8>().add(at),stub.len());AUX+at as u64
}
unsafe fn original_import(module:&str,symbol:imports::Symbol<'_>)->Option<u64>{
    let i=N;if i>=API_LIMIT||module.len()>48{return None;}
    let mut a=EMPTY;a.dn=module.len();a.dll[..a.dn].copy_from_slice(module.as_bytes());
    match symbol{
        imports::Symbol::Name(n)=>{if n.len()>128{return None;}a.nn=n.len();a.name[..a.nn].copy_from_slice(n.as_bytes());a.kind=kind(module,n);},
        imports::Symbol::Ordinal(n)=>{a.name[0]=b'#';for j in 0..4{a.name[1+j]=b"0123456789abcdef"[((n>>(12-j*4))&15)as usize];}a.nn=5;a.kind=kind(module,core::str::from_utf8(&a.name[..5]).ok()?);}
    }
    let name=&a.name[..a.nn];
    let target=if module.eq_ignore_ascii_case("msvcrt.dll"){match name{
        b"_acmdln"=>ENV+0x650,b"__initenv"=>ENV+0x640,b"_commode"=>ENV+0x648,b"_fmode"=>ENV+0x64c,b"_iob"=>ENV+0x700,b"_initterm"=>AUX+0xf00,_=>api_stub(i)
    }}else{api_stub(i)};
    ptr::addr_of_mut!(APIS).cast::<Api>().add(i).write(a);N+=1;Some(target)
}
unsafe fn original_crt_env()->bool{
    let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();
    ptr::write_bytes(d.add(0x1400),0,256);ptr::write_bytes(d.add(0x1500),0,128);ptr::write_bytes(d.add(0x1600),0,64);
    for(i,c)in "C:\\7zFM.exe".encode_utf16().enumerate(){ptr::write_unaligned(d.add(0x1400+i*2).cast::<u16>(),c);}
    let b=b"C:\\7zFM.exe\0";ptr::copy_nonoverlapping(b.as_ptr(),d.add(0x1500),b.len());
    if !write64(ENV+0x600,ENV+0x500)||!write64(ENV+0x650,ENV+0x500)||!write64(ENV+0x640,ENV+0x620){return false;}
    ptr::write_unaligned(d.add(0x1370).cast::<u16>(),22);ptr::write_unaligned(d.add(0x1372).cast::<u16>(),24);
    ARGC=1;
    for(start,end,off)in [(h5_initterm_start as usize,h5_initterm_end as usize,0xf00usize),(h5_cleanup_start as usize,h5_cleanup_end as usize,0xd00usize)]{
        let Some(n)=end.checked_sub(start)else{return false;};if n>256{return false;}ptr::copy_nonoverlapping(start as *const u8,d.add(off),n);
    }true
}
unsafe fn startup_api(f:&mut Frame,k:u8,x:u64,y:u64,z:u64,w:u64){
    match k{
        133=>{if let Some(n)=c_len(x,true){f.rax=n as u64;}else{LAST=87;}},
        134=>{if let Some(p)=phys(x,104,true){ptr::write_bytes(p,0,104);ptr::write_unaligned(p.cast::<u32>(),104);ptr::write_unaligned(p.add(80).cast::<u64>(),u64::MAX);ptr::write_unaligned(p.add(88).cast::<u64>(),1);ptr::write_unaligned(p.add(96).cast::<u64>(),2);}else{LAST=87;}},
        135=>f.rax=0x409, // compatibility locale, not the host locale
        136=>f.rax=0x70000000,
        137=>{if x!=0x70000000||y as u32&!8!=0{LAST=87;return;}let a=allocate(z as usize);if a!=0&&y as u32&8!=0{if let Some(p)=phys(a,(z as usize).max(1),true){ptr::write_bytes(p,0,(z as usize).max(1));}}f.rax=a;},
        138=>{if x==0x70000000&&y as u32==0&&release(z){f.rax=1;}else{LAST=87;}},
        139=>load_library_api(f,x,false),
        140=>{if y!=0||z as u32&!0x1800!=0{LAST=50;}else{load_library_api(f,x,true);}},
        141=>PRNG=x as u32,
        142=>{PRNG=PRNG.wrapping_mul(214013).wrapping_add(2531011);f.rax=((PRNG>>16)&0x7fff)as u64;},
        143=>{let b=b"C:\\Windows";let n=b.len();if y as usize<=n{f.rax=(n+1)as u64;}else if let Some(p)=phys(x,(n+1)*2,true){for(i,v)in b.iter().enumerate(){ptr::write_unaligned(p.add(2*i).cast::<u16>(),*v as u16);}ptr::write_unaligned(p.add(n*2).cast::<u16>(),0);f.rax=n as u64;}else{LAST=87;}},
        144=>{if x==0||path(x).is_some_and(|p|p.bytes().is_empty()){f.rax=3;}else{f.rax=1;}},
        145=>{if x as u32&!0x40!=0{LAST=50;return;}let a=allocate(y as usize);if a!=0&&x as u32&0x40!=0{if let Some(p)=phys(a,(y as usize).max(1),true){ptr::write_bytes(p,0,(y as usize).max(1));}}f.rax=a;},
        146=>{f.rax=if release(x){0}else{LAST=6;x};},
        147=>{if !GUI_ACTIVE{LAST=50;return;}let Some(p)=phys(x,48,false)else{LAST=87;return;};let h=ptr::read_unaligned(p.cast::<u64>());let msg=ptr::read_unaligned(p.add(8).cast::<u32>());let wp=ptr::read_unaligned(p.add(16).cast::<u64>());let lp=ptr::read_unaligned(p.add(24).cast::<u64>());dispatch_window(f,h,msg,wp,lp);},
        148=>{if !GUI_ACTIVE{LAST=87;return;}let Some(lp)=arg(f,40)else{LAST=87;return;};if PANELS.kind(y)==Some(x){panel_message(f,y,z as u32,w,lp);}else if x==crate::wincontrols::TOOLBAR_PROC&&CONTROLS.is_bar(y){toolbar_message(f,y,z as u32,w,lp);}else if executable(x){f.rip=x;f.rcx=y;f.rdx=z as u32 as u64;f.r8=w;f.r9=lp;}else{LAST=87;}},
        _=>LAST=50
    }
}
/// The original executable is pinned, and receives only an isolated RAM namespace.
/// This is an entry-point diagnostic, not a persistent interactive GUI session.
pub fn original_gui_probe()->bool{original_gui_start(false,800,560)}
pub fn original_gui_live(width:usize,height:usize)->bool{original_gui_start(true,width,height)&&live_active()}
fn original_gui_start(live:bool,width:usize,height:usize)->bool{unsafe{
    const EXE:&[u8]=include_bytes!("../target/hi5-fixture/7zfm.exe");
    const DLL:&[u8]=include_bytes!("../target/hi5-fixture/7z.dll");
    const EXE_PIN:&[u8;32]=include_bytes!("../target/hi5-fixture/7zfm.exe.sha256");
    const DLL_PIN:&[u8;32]=include_bytes!("../target/hi5-fixture/7z.dll.sha256");
    GUI_STARTUP_RESULT=0;if live{LIVE_END=None;}
    if sha256(EXE)!=*EXE_PIN||sha256(DLL)!=*DLL_PIN||!self_test(){serial::line("H5K: ORIGINAL_GUI_PIN_OR_CONTAINMENT_FAILED");return false;}
    if relocate::inspect_codec(DLL).is_err(){serial::line("H5K: ORIGINAL_GUI_CODEC_STAGE_FAILED");return false;}
    reset();LIVE_REG=Some(crate::live_registry::Session::new(crate::live_registry::Hive::new()));GUI_RECT=None;GUI_DC=0;GUI=crate::winwindow::Desktop::new();ORIGINAL_GUI=true;LIVE_REQUEST=live;GUI_WORK_WIDTH=width.clamp(640,2048)as i32;GUI_WORK_HEIGHT=height.clamp(400,1536)as i32;
    for name in [b"C:\\Documents".as_slice(),b"C:\\Desktop".as_slice(),b"C:\\AppData".as_slice(),b"C:\\LocalAppData".as_slice()]{if let Some(p)=crate::trialfs::Path::parse(name){let _=fs().mkdir(p);}}
    let result=(||->Result<u64,&'static str>{
        if !original_crt_env(){return Err("GUI CRT setup");}
        let image=&mut *ptr::addr_of_mut!(IMAGE.0);let r=relocate::map_at(EXE,image,&mut *ptr::addr_of_mut!(SEEN),Some(BASE))?;
        // TLS callbacks are not silently skipped. Delay thunks are bound eagerly below.
        let pe=u32at(EXE,60).ok_or("GUI PE")?as usize;let opt=pe+24;
        if u32at(EXE,opt+108).unwrap_or(0)>9&&(u32at(EXE,opt+112+9*8)!=Some(0)||u32at(EXE,opt+116+9*8)!=Some(0)){return Err("GUI TLS unsupported");}
        IMAGE_SIZE=r.size;if !map_fixture_pages(EXE,0,r.size){return Err("GUI page permissions");}
        // Validate the real pinned binary's main menu before attempting its entry point.
        let (off,len)=image_resource(&image[..r.size],4,71).ok_or("Original main menu missing")?;
        let h=MENUS.load(&image[off..off+len]).ok_or("Original main menu parse failed")?;
        let file=MENUS.get(h,0,true).ok_or("Original File menu missing")?;
        if file.id!=500||file.sub==0||MENUS.count(file.sub).unwrap_or(0)<10{return Err("Original File menu structure");}
        MENUS.destroy(h);serial::line("H5K: ORIGINAL_GUI_PINNED_MENU_OK");
        let mut ok=true;
        let mut bind=|module:&str,symbol:imports::Symbol<'_>,slot:u32|{
            let at=slot as usize;if at%8!=0||at.checked_add(8).is_none_or(|n|n>r.size){ok=false;return;}
            let Some(v)=original_import(module,symbol)else{ok=false;return;};image[at..at+8].copy_from_slice(&v.to_le_bytes());
        };
        let report=imports::inspect_slots(EXE,&mut bind)?;
        let delayed=imports::delay_slots(EXE,&mut bind)?;
        if !ok||report.functions!=292||N!=292+delayed as usize{return Err("GUI import layout");}
        serial::metric("H5K: ORIGINAL_GUI_STATIC_IMPORTS=",report.functions as u64);serial::metric("H5K: ORIGINAL_GUI_DELAY_IMPORTS=",delayed as u64);
        serial::line("H5K: ORIGINAL_GUI_ENTER");GUI_ACTIVE=true;
        let status=enter(BASE+crate::pegraph::entry(EXE).ok_or("GUI entry")?as u64,500);
        LIVE=live&&status==5&&LIVE_ROOT!=0&&GUI.visible(LIVE_ROOT)&&CREATION_DEPTH==0;GUI_ACTIVE=LIVE;
        if LIVE{serial::line("H5K: ORIGINAL_GUI_LIVE_WAIT");}
        serial::metric("H5K: ORIGINAL_GUI_STATUS=",status);serial::metric("H5K: ORIGINAL_GUI_CALLS=",CALLS);serial::metric("H5K: ORIGINAL_GUI_EXIT=",EXIT as u64);
        serial::metric("H5K: ORIGINAL_GUI_FAULT=",H5_TRIAL_FAULT);serial::metric("H5K: ORIGINAL_GUI_RIP=",H5_TRIAL_RIP);
        if LAST_API<N{let a=ptr::addr_of!(APIS).cast::<Api>().add(LAST_API).read();serial::write("H5K: ORIGINAL_GUI_LAST_API|");serial::write(core::str::from_utf8(&a.dll[..a.dn]).unwrap_or("?"));serial::write("|");serial::line(core::str::from_utf8(&a.name[..a.nn]).unwrap_or("?"));}
        Ok(CALLS)
    })();
    if !LIVE{ORIGINAL_GUI=false;GUI_ACTIVE=false;GUI_RECT=None;GUI_DC=0;LIVE_REQUEST=false;LIVE_REG=None;}
    match result{Ok(n) if n>0=>{GUI_STARTUP_RESULT=n;serial::line("H5K: ORIGINAL_GUI_RUNTIME_REACHED");true},Ok(_)=>{serial::line("H5K: ORIGINAL_GUI_NO_API_CALLS");false},Err(e)=>{serial::write("H5K: ORIGINAL_GUI_STAGE_ERROR|");serial::line(e);false}}
}}
pub fn original_gui_calls()->u64{unsafe{GUI_STARTUP_RESULT}}
pub fn live_active()->bool{unsafe{LIVE}}
pub fn live_tick(){unsafe{if !LIVE||MSG_BOX.is_some()||DIALOG.is_some(){return;}let now=platform::ticks();let mut sent=false;for t in &mut *ptr::addr_of_mut!(GUI_TIMERS){if t.h!=0&&now.wrapping_sub(t.due)<(1u64<<63){t.due=now.wrapping_add(t.period);if GUI.rect(t.h).is_some(){sent|=GUI.post(crate::winwindow::Message{hwnd:t.h,id:0x113,wparam:t.id,lparam:0});}else{*t=GUI_TIMER;}}}if sent{live_pump();}}}
pub fn live_close(){unsafe{if LIVE{LIVE=false;LIVE_REQUEST=false;ORIGINAL_GUI=false;GUI_ACTIVE=false;H5_RESUME=0;MSG_BOX=None;DIALOG=None;MODAL_SCRATCH=[0;16];COM_REFS=0;COM_MODE=0;LIVE_REG=None;fs().reset();serial::line("H5K: ORIGINAL_GUI_SESSION_DISCARDED");}}}
// Copy only explicitly selected native files into the existing isolated RAM namespace.
// Changes made by Windows APIs are session-local; there is no native disk write-back.
pub fn live_attach_native(native:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,folder:u32)->Result<usize,u32>{unsafe{
    if !LIVE||!ORIGINAL_GUI{return Err(5);}
    let count=fs().attach_native(native,disk,folder)?;
    // Exercise the exact backend reached by FindFirstFileW/CreateFileW/ReadFile.
    let mut cursor=0;let mut entry=fs().matching(b"C:\\Documents\\*",&mut cursor).ok_or(2u32)?;
    while let Some(e)=fs().matching(b"C:\\Documents\\*",&mut cursor){if e.size>entry.size{entry=e;}}
    let p=entry.path;let (h,_)=fs().open(p,0x80000000,1,3)?;
    let mut bytes=[0u8;64];let result=(||->Result<(),u32>{
        let n=fs().read(h,&mut bytes)?;
        if n!=bytes.len().min(entry.size as usize)||fs().size(h)!=Ok(entry.size)||fs().write(h,b"x")!=Err(5)||fs().seek(h,0,0)!=Ok(0)||fs().open(p,0x40000000,1,3)!=Err(5){return Err(23);}
        let mut check=[0u8;64];if fs().read(h,&mut check)!=Ok(n)||bytes[..n]!=check[..n]{return Err(23);}
        if entry.size!=0{
            let mut tail=[0u8;1];
            if fs().seek(h,-1,2)!=Ok(entry.size-1)||fs().read(h,&mut tail)!=Ok(1)||fs().read(h,&mut tail)!=Ok(0){return Err(23);}
            tail.fill(0);
        }
        serial::metric("H5K: COMPAT104_NATIVE_SIZE=",entry.size as u64);
        serial::metric("H5K: COMPAT104_NATIVE_READ_BYTES=",n as u64);
        serial::line("H5K: COMPAT104_NATIVE_HANDLE_OK");Ok(())
    })();
    bytes.fill(0);let close=fs().close(h);result?;close?;Ok(count)
}}
pub fn live_share_file(name:&str,data:&[u8])->bool{unsafe{
    if !LIVE||!ORIGINAL_GUI||name.is_empty()||name.len()>64||name.bytes().any(|b|matches!(b,b'\\'|b'/'))||data.len()>256*1024{return false;}
    let path=alloc::format!("C:\\Documents\\{}",name);
    let Some(p)=crate::trialfs::Path::parse(path.as_bytes())else{return false;};
    if !p.name().eq_ignore_ascii_case(name.as_bytes())||fs().info(p).is_some()||!fs().put(p,data){return false;}
    let Ok((h,_))=fs().open(p,0x80000000,1,3)else{return false;};
    let mut readback=alloc::vec![0u8;data.len()];let ok=fs().read(h,&mut readback)==Ok(data.len())&&readback.as_slice()==data;
    let closed=fs().close(h).is_ok();ok&&closed
}}
fn live_pump(){unsafe{
    if !LIVE{return;}if MSG_BOX.is_some_and(|m|m.result==0)||MSG_BOX.is_none()&&DIALOG.as_ref().is_some_and(|d|d.waiting&&d.choice==0&&d.result.is_none()){return;}H5_RESUME=1;let status=enter(0,100);
    if status==5&&!modal_pending(){for slot in &mut *ptr::addr_of_mut!(MODAL_SCRATCH){if *slot!=0{release(*slot);*slot=0;}}}
    if status!=5{
        let api=if LAST_API<N{ptr::addr_of!(APIS).cast::<Api>().add(LAST_API).read()}else{EMPTY};
        LIVE_END=Some(LiveEnd{status,exit:EXIT,error:LAST,fault:H5_TRIAL_FAULT,rip:H5_TRIAL_RIP,api,detail:ptr::addr_of!(DETAIL).read(),detail_len:DETAIL_LEN.min(192)});
        serial::metric("H5K: ORIGINAL_GUI_LIVE_END=",status);
        serial::metric("H5K: COMPAT103_LIVE_EXIT=",EXIT as u64);serial::metric("H5K: COMPAT103_LIVE_ERROR=",LAST as u64);
        serial::metric("H5K: COMPAT103_LIVE_FAULT=",H5_TRIAL_FAULT);serial::metric("H5K: COMPAT103_LIVE_RIP=",H5_TRIAL_RIP);
        if api.nn!=0{serial::write("H5K: COMPAT103_LAST_API|");serial::write(core::str::from_utf8(&api.dll[..api.dn]).unwrap_or("?"));serial::write("|");serial::line(core::str::from_utf8(&api.name[..api.nn]).unwrap_or("?"));}
        live_close();
    }
}}
pub fn live_list_evidence(){unsafe{if let Some(h)=live_list(){serial::metric("H5K: GUI_LIST_ROWS=",PANELS.count(h)as u64);for i in 0..PANELS.count(h){if let Some(r)=PANELS.row(h,i){let mut b=[0;128];let n=label_ascii(&r.cells[0].buf[..r.cells[0].len],&mut b);serial::write("H5K: GUI_LIST_ROW|");serial::line(core::str::from_utf8(&b[..n]).unwrap_or("?"));}}}}}
pub fn live_key(vk:u32,ch:Option<u8>){unsafe{if !LIVE{return;}LIVE_KEY=vk;live_key_inner(vk,ch);LIVE_KEY=0;}}
unsafe fn live_key_inner(vk:u32,ch:Option<u8>){if !LIVE{return;}if modal_key(vk,ch){return;}if let Some(h)=live_list(){let n=PANELS.count(h);if n>0&&matches!(vk,13|35|36|38|40){let old=PANELS.selected(h);if vk==13{if let Some(i)=old{list_notify(h,i,-114,3,3);if LIVE{live_list_evidence();}}}else{let i=match vk{35=>n-1,36=>0,38=>old.unwrap_or(0).saturating_sub(1),_=>old.map_or(0,|v|(v+1).min(n-1))};list_select(h,i);if LIVE{list_key_notify(h,vk as u16);}}return;}}let h=if GUI.focus()!=0{GUI.focus()}else{LIVE_ROOT};GUI.post(crate::winwindow::Message{hwnd:h,id:0x100,wparam:vk as u64,lparam:1});if let Some(ch)=ch{GUI.post(crate::winwindow::Message{hwnd:h,id:0x102,wparam:ch as u64,lparam:1});}GUI.post(crate::winwindow::Message{hwnd:h,id:0x101,wparam:vk as u64,lparam:0xc0000001});live_pump();}
unsafe fn live_list()->Option<u64>{(0..32).filter_map(|i|GUI.handle_at(i)).find(|h|GUI.visible(*h)&&PANELS.kind(*h)==Some(crate::winpanel::LIST))}
// A real NMHDR/NMLISTVIEW or NMITEMACTIVATE, in guest-owned scratch, delivered through the existing message pump.
unsafe fn list_notify(h:u64,i:usize,code:i32,old:u32,new:u32){if !LIVE||modal_pending(){return;}let Some(row)=PANELS.row(h,i)else{return;};let Some(parent)=GUI.parent(h)else{return;};let id=GUI.id(h).unwrap_or(0);let addr=allocate(80);if addr==0{return;}let Some(p)=phys(addr,80,true)else{return;};ptr::write_bytes(p,0,80);ptr::write_unaligned(p.cast::<u64>(),h);ptr::write_unaligned(p.add(8).cast::<u64>(),id);ptr::write_unaligned(p.add(16).cast::<i32>(),code);ptr::write_unaligned(p.add(24).cast::<i32>(),i as i32);ptr::write_unaligned(p.add(32).cast::<u32>(),new);ptr::write_unaligned(p.add(36).cast::<u32>(),old);ptr::write_unaligned(p.add(40).cast::<u32>(),8);ptr::write_unaligned(p.add(56).cast::<u64>(),row.data);if GUI.post(crate::winwindow::Message{hwnd:parent,id:0x4e,wparam:id,lparam:addr}){serial::metric("H5K: GUI_LIST_NOTIFY=",code as u32 as u64);live_pump();}finish_notify(addr);}
unsafe fn list_key_notify(h:u64,vk:u16){if !LIVE||modal_pending(){return;}let Some(parent)=GUI.parent(h)else{return;};let id=GUI.id(h).unwrap_or(0);let addr=allocate(32);if addr==0{return;}let Some(p)=phys(addr,32,true)else{return;};ptr::write_bytes(p,0,32);ptr::write_unaligned(p.cast::<u64>(),h);ptr::write_unaligned(p.add(8).cast::<u64>(),id);ptr::write_unaligned(p.add(16).cast::<i32>(),-155);ptr::write_unaligned(p.add(24).cast::<u16>(),vk);if GUI.post(crate::winwindow::Message{hwnd:parent,id:0x4e,wparam:id,lparam:addr}){live_pump();}finish_notify(addr);}
unsafe fn list_select(h:u64,i:usize){let old=PANELS.selected(h);if !PANELS.select(h,i){return;}GUI.set_focus(h);if old!=Some(i){if let Some(j)=old{list_notify(h,j,-101,3,0);}list_notify(h,i,-101,0,3);}if LIVE{serial::metric("H5K: GUI_LIST_SELECTED=",i as u64);}}
fn label_ascii(src:&[u16],out:&mut[u8])->usize{let mut n=0;for &v in src{if n==out.len(){break;}if v==38{continue;}out[n]=if (32..127).contains(&v){v as u8}else{b'?'};n+=1;}n}
pub fn live_draw(c:&crate::ui::Canvas,x:usize,y:usize,width:usize,height:usize){unsafe{
    if !LIVE{return;}let right=x.saturating_add(width);let bottom=y.saturating_add(height);c.rect(x,y,width,height,[245,245,245]);
    let menu=GUI.menu(LIVE_ROOT).unwrap_or(0);
    for i in 0..MENUS.count(menu).unwrap_or(0).min(width/100){if let Some(v)=MENUS.get(menu,i as u32,true){let mut b=[0;128];let n=label_ascii(&v.text[..v.len],&mut b);if let Ok(t)=core::str::from_utf8(&b[..n]){c.text_limit(x+i*100+4,y,t,[0,0,0],false,right);}}}
    if let Some(h)=CONTROLS.bar_at(0){for i in 0..CONTROLS.button_count(h).unwrap_or(0).min(width/64){if let Some((v,img))=CONTROLS.button(h,i){
        let bx=x+i*64;let by=y+30;c.rect(bx,by,62,66,[224,224,224]);
        if let Some(img)=img{if img.offset.checked_add(img.len).is_some_and(|e|e<=IMAGE_SIZE){let data=core::slice::from_raw_parts(ptr::addr_of!(IMAGE.0).cast::<u8>().add(img.offset),img.len);if let Some((w,h))=crate::wincontrols::dib_size(data){for yy in 0..h.min(36)as usize{for xx in 0..w.min(48)as usize{if let Some(rgb)=crate::wincontrols::dib_pixel(data,xx,yy){let mask=(rgb[0]as u32)|((rgb[1]as u32)<<8)|((rgb[2]as u32)<<16);if mask!=img.mask&&by+yy+2<bottom{c.pixel(bx+6+xx,by+yy+2,rgb);}}}}}}}
        let mut b=[0;96];let n=label_ascii(&v.text[..v.len],&mut b);if let Ok(t)=core::str::from_utf8(&b[..n]){c.text_limit(bx+2,by+36,t,[0,0,0],false,(bx+62).min(right));}
    }}}
    let list_count=(0..32).filter(|i|GUI.handle_at(*i).is_some_and(|h|GUI.visible(h)&&PANELS.kind(h)==Some(crate::winpanel::LIST))).count();let combo_visible=(0..32).any(|i|GUI.handle_at(i).is_some_and(|h|GUI.visible(h)&&PANELS.kind(h)==Some(crate::winpanel::COMBO)));
    for i in 0..32{let Some(h)=GUI.handle_at(i)else{continue;};if !GUI.visible(h)||PANELS.kind(h)!=Some(crate::winpanel::LIST){continue;}let Some(r)=GUI.screen_rect(h)else{continue;};let Some(root)=GUI.screen_rect(LIVE_ROOT)else{continue;};let (lx,ly,lw,lh)=if list_count==1{let top=y+if combo_visible{124}else{96};(x,top,width,bottom.saturating_sub(top+24))}else{let lx=x+(r[0]-root[0]).max(0)as usize;let ly=(y+(r[1]-root[1]).max(0)as usize).max(y+96);(lx,ly,(r[2]-r[0]).max(0)as usize,(r[3]-r[1]).max(0)as usize)};let rr=lx.saturating_add(lw).min(right);let bb=ly.saturating_add(lh).min(bottom);if rr<=lx||bb<=ly{continue;}
        c.rect(lx,ly,rr-lx,bb-ly,[255,255,255]);let mut cx=lx;for col in 0..PANELS.cols(h){let Some(v)=PANELS.col(h,col)else{break;};let next=if PANELS.cols(h)==1{rr}else{cx.saturating_add(v.width.max(1)as usize).min(rr)};if next<=cx{break;}c.rect(cx,ly,next-cx,24.min(bb-ly),[224,224,224]);let mut b=[0;128];let n=label_ascii(&v.text.buf[..v.text.len],&mut b);if let Ok(t)=core::str::from_utf8(&b[..n]){c.text_limit(cx+2,ly,t,[0,0,0],false,next);}cx=next;}
        for row in 0..PANELS.count(h){let top=ly+24+row*24;if top+24>bb{break;}let Some(v)=PANELS.row(h,row)else{break;};if v.state&2!=0{c.rect(lx,top,rr-lx,24,[201,224,248]);}let mut cx=lx;for col in 0..PANELS.cols(h){let Some(k)=PANELS.col(h,col)else{break;};let next=if PANELS.cols(h)==1{rr}else{cx.saturating_add(k.width.max(1)as usize).min(rr)};if next<=cx{break;}let mut b=[0;128];let n=label_ascii(&v.cells[col].buf[..v.cells[col].len],&mut b);if let Ok(t)=core::str::from_utf8(&b[..n]){c.text_limit(cx+2,top,t,[0,0,0],false,next);}cx=next;}}
    }
    for i in 0..32{let Some(h)=GUI.handle_at(i)else{continue;};if !GUI.visible(h){continue;}let Some(k)=PANELS.kind(h)else{continue;};if !matches!(k,crate::winpanel::COMBO|crate::winpanel::STATUS){continue;}let Some(r)=GUI.screen_rect(h)else{continue;};let Some(root)=GUI.screen_rect(LIVE_ROOT)else{continue;};let (px,py,rr)=if k==crate::winpanel::STATUS{(x,bottom.saturating_sub(24),right)}else if list_count==1{(x,y+98,right)}else{let px=x+(r[0]-root[0]).max(0)as usize;(px,(y+(r[1]-root[1]).max(0)as usize).max(y+96),px.saturating_add((r[2]-r[0]).max(0)as usize).min(right))};if rr<=px||py+24>bottom{continue;}c.rect(px,py,rr-px,24,[232,232,232]);let mut cx=px;if k==crate::winpanel::COMBO{if let Some(t)=PANELS.text(h,None){let mut b=[0;128];let n=label_ascii(&t.buf[..t.len],&mut b);if let Ok(v)=core::str::from_utf8(&b[..n]){c.text_limit(px+2,py,v,[0,0,0],false,rr);}}}else{for j in 0..8{let Some(t)=PANELS.part(h,j,None)else{break;};let edge=PANELS.part_edge(h,j).unwrap_or(-1);let end=if edge<0{rr}else{px.saturating_add(edge as usize).min(rr)};if end<=cx{continue;}let mut b=[0;128];let n=label_ascii(&t.buf[..t.len],&mut b);if let Ok(v)=core::str::from_utf8(&b[..n]){c.text_limit(cx+2,py,v,[0,0,0],false,end);}cx=end;if cx>=rr{break;}}}}
    if LIVE_MENU!=0{let n=MENUS.count(LIVE_MENU).unwrap_or(0).min(height.saturating_sub(30)/25);let mw=width.min(320);c.rect(x,y+30,mw,n*25,[255,255,255]);for i in 0..n{if let Some(v)=MENUS.get(LIVE_MENU,i as u32,true){let mut b=[0;128];let len=label_ascii(&v.text[..v.len],&mut b);if let Ok(t)=core::str::from_utf8(&b[..len]){c.text_limit(x+5,y+30+i*25,t,if v.state&3!=0{[130,130,130]}else{[0,0,0]},false,x+mw);}}}}
    modal_draw(c,x,y,width,height);
}}
pub fn live_click(x:usize,y:usize){unsafe{
    if !LIVE{return;}if modal_click(x,y){return;}let root=LIVE_ROOT;
    if y<30{LIVE_MENU=MENUS.get(GUI.menu(root).unwrap_or(0),(x/100)as u32,true).map_or(0,|v|v.sub);return;}
    if LIVE_MENU!=0{let menu=LIVE_MENU;LIVE_MENU=0;if x<320{if let Some(v)=MENUS.get(menu,((y-30)/25)as u32,true){if v.sub!=0{LIVE_MENU=v.sub;return;}if v.typ&0x800==0&&v.state&3==0{GUI.post(crate::winwindow::Message{hwnd:root,id:0x111,wparam:v.id as u64,lparam:0});live_pump();}}}return;}
    if (30..96).contains(&y){if let Some(h)=CONTROLS.bar_at(0){if let Some((v,_))=CONTROLS.button(h,x/64){if v.state&4!=0{serial::metric("H5K: COMPAT1041_TOOLBAR_COMMAND=",v.command as u16 as u64);GUI.post(crate::winwindow::Message{hwnd:root,id:0x111,wparam:v.command as u16 as u64,lparam:0});live_pump();}else{serial::metric("H5K: COMPAT1041_TOOLBAR_DISABLED=",v.command as u16 as u64);}return;}}}
    if let Some(h)=live_list(){let combo=(0..32).any(|i|GUI.handle_at(i).is_some_and(|a|GUI.visible(a)&&PANELS.kind(a)==Some(crate::winpanel::COMBO)));let top=if combo{124}else{96};if y>=top+24{let i=(y-top-24)/24;if i<PANELS.count(h){let now=platform::ticks();let double=LIVE_LAST_CLICK.0==h&&LIVE_LAST_CLICK.1==i&&now.wrapping_sub(LIVE_LAST_CLICK.2)<=50;LIVE_LAST_CLICK=(h,i,now);list_select(h,i);if LIVE{list_notify(h,i,-2,3,3);}if double&&LIVE{LIVE_LAST_CLICK=(0,0,0);list_notify(h,i,-114,3,3);}return;}}}
    let lp=((x.min(32767)as u64)&0xffff)|((y.min(32767)as u64)<<16);GUI.post(crate::winwindow::Message{hwnd:root,id:0x201,wparam:1,lparam:lp});GUI.post(crate::winwindow::Message{hwnd:root,id:0x202,wparam:0,lparam:lp});live_pump();
}}
unsafe fn abort_import(i:usize){let a=ptr::addr_of!(APIS).cast::<Api>().add(i).read();detail(&a.dll[..a.dn],&a.name[..a.nn]);serial::write("H5K: TRIAL_UNSUPPORTED|");serial::write(core::str::from_utf8(&a.dll[..a.dn]).unwrap_or("?"));serial::write("|");serial::line(core::str::from_utf8(&a.name[..a.nn]).unwrap_or("?"));H5_TRIAL_STATUS=4;}
pub fn diagnostic(out:&mut[u8])->usize{unsafe{let n=DETAIL_LEN.min(out.len());ptr::copy_nonoverlapping(ptr::addr_of!(DETAIL).cast::<u8>(),out.as_mut_ptr(),n);n}}
unsafe fn read_ascii(v:u64,wide:bool,out:&mut[u8])->Option<usize>{
    let step=if wide{2}else{1};for (i,c) in out.iter_mut().enumerate(){
        let p=phys(v.checked_add((i*step)as u64)?,step,false)?;
        let n=if wide{ptr::read_unaligned(p.cast::<u16>())}else{*p as u16};
        if n==0{return Some(i);}if !(32..127).contains(&n){return None;}*c=n as u8;
    }None
}
fn module_id(s:&[u8])->Option<usize>{
    MODULES.iter().position(|m|s.eq_ignore_ascii_case(m.as_bytes())||s.eq_ignore_ascii_case(m.as_bytes().strip_suffix(b".dll").unwrap()))
}
unsafe fn codec_name(v:u64,wide:bool)->bool{
    let mut b=[0u8;128];let Some(n)=read_ascii(v,wide,&mut b)else{return false;};
    b[..n].eq_ignore_ascii_case(b"7z.dll")||b[..n].eq_ignore_ascii_case(b"C:\\7z.dll")
}
unsafe fn load_codec(f:&mut Frame)->Result<(),u32>{
    if CODEC_READY{f.rax=CODEC_BASE;return Ok(());}
    if CODEC_PENDING.is_some()||sha256(CODEC_FILE)!=*CODEC_PIN{return Err(193);}
    let pe=u32at(CODEC_FILE,60).ok_or(193u32)?as usize;let opt=pe+24;
    if u32at(CODEC_FILE,opt+108).unwrap_or(0)>9&&(u32at(CODEC_FILE,opt+184)!=Some(0)||u32at(CODEC_FILE,opt+188)!=Some(0)){return Err(50);}
    let image=&mut *ptr::addr_of_mut!(CODEC_IMAGE.0);
    let result=relocate::map_dll(CODEC_FILE,image,&mut *ptr::addr_of_mut!(SEEN),CODEC_BASE).map_err(|_|193u32)?;
    let mut ok=true;
    let mut bind=|module:&str,symbol:imports::Symbol<'_>,slot:u32|{let at=slot as usize;if at%8!=0||at.checked_add(8).is_none_or(|n|n>result.size){ok=false;return;}
        let Some(v)=original_import(module,symbol)else{ok=false;return;};image[at..at+8].copy_from_slice(&v.to_le_bytes());};
    let report=imports::inspect_slots(CODEC_FILE,&mut bind).map_err(|_|193u32)?;
    imports::delay_slots(CODEC_FILE,&mut bind).map_err(|_|193u32)?;
    if !ok||report.functions!=89||!map_image_pages(CODEC_FILE,0,result.size,ptr::addr_of!(CODEC_IMAGE)as u64,ptr::addr_of_mut!(CODEC_PT.0).cast::<u64>()){return Err(193);}
    CODEC_SIZE=result.size;flush();
    let entry=u32at(CODEC_FILE,opt+16).ok_or(193u32)?as u64;
    if entry==0{CODEC_READY=true;f.rax=CODEC_BASE;return Ok(());}
    let proc=CODEC_BASE+entry;
    if !executable(proc)||f.rsp<STACK+256||f.rsp>TOP{return Err(193);}
    let sp=(f.rsp.checked_sub(96).ok_or(193u32)?&!15)-8;
    if !write64(sp,AUX+0xe60){return Err(193);}
    CODEC_PENDING=Some((f.rsp,f.rip,sp));f.rsp=sp;f.rip=proc;f.rcx=CODEC_BASE;f.rdx=1;f.r8=0;f.r9=0;
    serial::line("H5K: ORIGINAL_CODEC_DLL_ENTRY");Ok(())
}
unsafe fn codec_return(f:&mut Frame,value:u64){
    let Some((sp,rip,cb))=CODEC_PENDING.take()else{H5_TRIAL_STATUS=4;return;};
    if f.rip!=AUX+0xe6a||f.rsp!=cb+8{H5_TRIAL_STATUS=4;return;}
    f.rsp=sp;f.rip=rip;CODEC_READY=value as u32!=0;f.rax=if CODEC_READY{CODEC_BASE}else{LAST=1114;0};
    if CODEC_READY{serial::line("H5K: ORIGINAL_CODEC_DLL_INITIALIZED");}
}
unsafe fn load_library_api(f:&mut Frame,v:u64,wide:bool){
    if v==0{LAST=87;return;}if ORIGINAL_GUI&&codec_name(v,wide){if let Err(e)=load_codec(f){LAST=e;}return;}f.rax=module_handle(v,wide);
}
unsafe fn module_handle(v:u64,wide:bool)->u64{
    if v==0{return BASE;}if ORIGINAL_GUI&&codec_name(v,wide){if CODEC_READY{return CODEC_BASE;}LAST=126;return 0;}let mut b=[0u8;128];let Some(n)=read_ascii(v,wide,&mut b)else{LAST=87;return 0;};
    let s=&b[..n];if (!ORIGINAL_GUI&&s.eq_ignore_ascii_case(b"7za.exe"))||(ORIGINAL_GUI&&s.eq_ignore_ascii_case(b"7zfm.exe")){return BASE;}
    if let Some(i)=module_id(s){return MOD_BASE+0x10000*i as u64;}
    LAST=126;serial::write("H5K: TRIAL_MODULE_MISSING|");serial::line(core::str::from_utf8(s).unwrap_or("?"));0
}
unsafe fn proc_address(h:u64,v:u64)->u64{
    if h==CODEC_BASE&&CODEC_READY{let mut b=[0u8;128];let symbol=if v>0&&v<=0xffff{imports::Symbol::Ordinal(v as u16)}else{let Some(n)=read_ascii(v,false,&mut b)else{LAST=127;return 0;};let Ok(name)=core::str::from_utf8(&b[..n])else{LAST=127;return 0;};imports::Symbol::Name(name)};let image=core::slice::from_raw_parts(ptr::addr_of!(CODEC_IMAGE.0).cast::<u8>(),CODEC_SIZE);if let Some(off)=crate::pegraph::export(image,symbol){let at=CODEC_BASE+off as u64;if executable(at){serial::line("H5K: ORIGINAL_CODEC_EXPORT_RESOLVED");return at;}}LAST=127;return 0;}
    let Some(i)=h.checked_sub(MOD_BASE).filter(|n|n%0x10000==0).map(|n|(n/0x10000)as usize).filter(|i|*i<MODULES.len())else{LAST=6;return 0;};
    let dll=MODULES[i];let mut b=[0u8;128];let Some(n)=read_ascii(v,false,&mut b)else{LAST=127;return 0;};
    let name=core::str::from_utf8(&b[..n]).unwrap_or("");
    serial::write("H5K: TRIAL_DYNAMIC|");serial::write(dll);serial::write("|");serial::line(name);
    // Return only implemented exports, never a successful result for an unknown API.
    for j in 0..N{let a=ptr::addr_of!(APIS).cast::<Api>().add(j).read();
        if a.dll[..a.dn].eq_ignore_ascii_case(dll.as_bytes())&&a.name[..a.nn]==b[..n]&&a.kind!=0{return AUX+api_offset(j)as u64;}
    }
    let k=kind(dll,name);if k==0||N>=if ORIGINAL_GUI{API_LIMIT}else{208}{LAST=127;return 0;}
    let mut a=EMPTY;a.dn=dll.len();a.dll[..a.dn].copy_from_slice(dll.as_bytes());a.nn=n;a.name[..n].copy_from_slice(&b[..n]);a.kind=k;
    let j=N;N+=1;ptr::addr_of_mut!(APIS).cast::<Api>().add(j).write(a);
    api_stub(j)
}
unsafe fn capture(v:u64,n:usize)->bool{
    if n==0{return true;}if n>OUTPUT_CAP-OUT_LEN{return false;}let Some(p)=phys(v,n,false)else{return false;};
    ptr::copy_nonoverlapping(p,ptr::addr_of_mut!(OUT).cast::<u8>().add(OUT_LEN),n);OUT_LEN+=n;true
}
#[no_mangle]unsafe extern "efiapi" fn h5_trial_dispatch(f:*mut Frame){
    let f=&mut *f;
    if DIRECT_ACTIVE{
        let api=f.rax;let rip=f.rip;let rsp=f.rsp;let x=f.rcx;let msg=f.rdx;
        direct_dispatch(f);
        if H5_TRIAL_STATUS==4{
            serial::metric("H5K: DIRECT_STOP_API_ID=",api);
            serial::metric("H5K: DIRECT_STOP_API_RIP=",rip);
            serial::metric("H5K: DIRECT_STOP_API_RSP=",rsp);
            serial::metric("H5K: DIRECT_STOP_API_ARG0=",x);
            serial::metric("H5K: DIRECT_STOP_API_ARG1=",msg);
            serial::metric("H5K: DIRECT_STOP_MSG_DEPTH=",DIRECT_MSG_DEPTH as u64);
            serial::metric("H5K: DIRECT_STOP_CREATE_DEPTH=",DIRECT_CREATE_DEPTH as u64);
            serial::metric("H5K: DIRECT_STOP_POS_DEPTH=",DIRECT_POS_DEPTH as u64);
            serial::metric("H5K: DIRECT_STOP_LAST_ERROR=",LAST as u64);
            if H5_TRIAL_RIP==0{H5_TRIAL_RIP=rip;}
        }
        return;
    }
    let raw=f.rax as usize;let id=if raw>=1232&&raw<1024+API_LIMIT{raw-1024}else{raw};if raw==256{EXIT=f.rcx as u32;H5_TRIAL_STATUS=1;return;}
    if raw==258{let value=f.rcx;creation_return(f,value);return;}
    if raw==259{let value=f.rcx;codec_return(f,value);return;}
    if raw==260{let value=f.rcx;panel_return(f,value);return;}
    if raw==261{dialog_return(f);return;}
    if raw==257{if !CLEANUP_ACTIVE||ONEXIT_LEN!=0{H5_TRIAL_STATUS=4;return;}CLEANUP_ACTIVE=false;if f.rdx==1{EXIT=f.rcx as u32;H5_TRIAL_STATUS=1;}else{f.rax=0;}return;}if id>=N||raw>=208&&raw<256||raw>=258&&raw<1232{H5_TRIAL_STATUS=4;return;}
    CALLS+=1;LAST_API=id;
    let a=ptr::addr_of!(APIS).cast::<Api>().add(id).read();
    if CALLS<=4096{serial::write("H5K: TRIAL_CALL|");serial::write(core::str::from_utf8(&a.dll[..a.dn]).unwrap_or("?"));serial::write("|");serial::line(core::str::from_utf8(&a.name[..a.nn]).unwrap_or("?"));}
    let (x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);f.rax=0;
    if matches!(a.kind,92|93|247|248)&&LIVE_REG.is_some(){let name=core::str::from_utf8(&a.name[..a.nn]).unwrap_or("");f.rax=shared_reg_call(f,name)as u64;return;}
    match a.kind{
        1=>{if &a.name[..a.nn]==b"exit"{if !begin_cleanup(f,true,x as u32){abort_import(id);}}else{EXIT=x as u32;H5_TRIAL_STATUS=1;}},
        2=>f.rax=1,
        3=>LAST=x as u32,
        4=>f.rax=LAST as u64,
        5=>f.rax=ENV+0x400,
        6=>f.rax=match x as u32{0xfffffff5=>1,0xfffffff4=>2,_=>u64::MAX},
        7=>{if x>=0x100{read_write(f,true,x,y,z,w);return;}let sync=f.rsp.checked_add(40).and_then(|v|phys(v,8,false)).map(|p|ptr::read_unaligned(p.cast::<u64>())==0).unwrap_or(false);
            if matches!(x,1|2)&&sync&&phys(w,4,true).is_some()&&capture(y,z as u32 as usize){write32(w,z as u32);f.rax=1;}else{LAST=87;}},
        8=>f.rax=allocate(x as usize),
        9=>{if !release(x){abort_import(id);}},
        10=>{if z<=HEAP_BYTES as u64{if z==0{f.rax=x;}else if let(Some(d),Some(s))=(phys(x,z as usize,true),phys(y,z as usize,false)){ptr::copy(s,d,z as usize);f.rax=x;}else{abort_import(id);}}else{abort_import(id);}},
        11=>{if z<=HEAP_BYTES as u64{if z==0{f.rax=x;}else if let Some(d)=phys(x,z as usize,true){ptr::write_bytes(d,y as u8,z as usize);f.rax=x;}else{abort_import(id);}}else{abort_import(id);}},
        12=>{if let Some(n)=c_len(x,false){f.rax=n as u64;}else{abort_import(id);}},
        13=>{if matches!(x,1|2){APP_TYPE=x as u32;}else{abort_import(id);}},
        14=>{if phys(x,4,true).is_some()&&phys(y,8,true).is_some()&&phys(z,8,true).is_some(){write32(x,ARGC);write64(y,ENV+0x600);write64(z,ENV+0x620);f.rax=0;}else{abort_import(id);}},
        15=>f.rax=platform::ticks().wrapping_mul(10)as u32 as u64,
        16=>f.rax=u64::MAX,
        17=>f.rax=module_handle(x,&a.name[..a.nn]==b"GetModuleHandleW"),
        18=>{if z<=HEAP_BYTES as u64{if z==0{return;}if let (Some(a),Some(b))=(phys(x,z as usize,false),phys(y,z as usize,false)){for i in 0..z as usize{let d=*a.add(i)as i32-*b.add(i)as i32;if d!=0{f.rax=d as u32 as u64;break;}}}else{abort_import(id);}}else{abort_import(id);}},
        19=>f.rax=realloc(x,y as usize),
        20|21=>{if let Some(d)=text_cmp(x,y,a.kind==21){f.rax=d as u32 as u64;}else{abort_import(id);}},
        22=>{if x==0||phys(x,1,false).is_some(){MATH_HANDLER=x;}else{abort_import(id);}},
        23=>f.rax=if x as u32<=2{1}else{0},
        24=>f.rax=match x as u32{1=>1,2=>2,_=>u64::MAX},
        25=>create_file(f,x,y,z,w),
        26=>read_write(f,false,x,y,z,w),
        27=>{if event_close(x)||token_close(x){f.rax=1;}else{let r=fs().close(x);bool_result(f,r);}},
        28=>{if y!=0&&!write32(y,0){LAST=87;f.rax=u32::MAX as u64;return;}match fs().size(x){Ok(v)=>f.rax=v as u64,Err(e)=>{LAST=e;f.rax=u32::MAX as u64;}}},
        29=>{let offset=if z==0{y as u32 as i32 as i64}else{let Some(p)=phys(z,4,true)else{LAST=87;f.rax=u32::MAX as u64;return;};((ptr::read_unaligned(p.cast::<i32>())as i64)<<32)|(y as u32 as i64)};
            match fs().seek(x,offset,w as u32){Ok(v)=>{f.rax=v as u64;if z!=0{write32(z,0);}},Err(e)=>{LAST=e;f.rax=u32::MAX as u64;}}},
        30=>{let r=fs().truncate(x);bool_result(f,r);},
        31|32|33=>{let Some(p)=path(x)else{LAST=123;return;};let r=match a.kind{31 if y==0=>fs().mkdir(p),31=>Err(87),32=>fs().rmdir(p),_=>fs().delete(p)};bool_result(f,r);},
        34=>{let r=path(x).ok_or(123u32).and_then(|p|fs().attrs(p));match r{Ok(v)=>f.rax=v as u64,Err(e)=>{LAST=e;f.rax=u32::MAX as u64;}}},
        35=>{if x<4{f.rax=4;}else if let Some(p)=phys(y,8,true){for(i,v)in [67u16,58,92,0].iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*v);}f.rax=3;}else{LAST=87;}},
        36=>{let stdout=ENV+0x700+48;let stderr=ENV+0x700+96;if y!=stdout&&y!=stderr{abort_import(id);return;}let Some(n)=c_len(x,false)else{abort_import(id);return;};if capture(x,n){f.rax=0;}else{f.rax=u32::MAX as u64;}},
        37=>{let stdout=ENV+0x700+48;let stderr=ENV+0x700+96;if y!=stdout&&y!=stderr{abort_import(id);return;}if OUT_LEN<OUTPUT_CAP{ptr::addr_of_mut!(OUT).cast::<u8>().add(OUT_LEN).write(x as u8);OUT_LEN+=1;f.rax=x as u8 as u64;}else{f.rax=u32::MAX as u64;}},
        38=>{if x!=0&&x!=ENV+0x700+48&&x!=ENV+0x700+96{abort_import(id);}},
        39=>f.rax=0, // GetLargePageMinimum: large pages not supported
        40=>f.rax=437, // narrow OEM code page
        41=>{if !matches!(x,1|2)||!write32(y,CONSOLE_MODE){LAST=87;}else{f.rax=1;}},
        42=>{if matches!(x,1|2)&&y<=3{CONSOLE_MODE=y as u32;f.rax=1;}else{LAST=87;}},
        43=>load_library_api(f,x,true),
        44=>{if !write64(x,100){LAST=87;}else{f.rax=1;}},
        45=>{if !write64(x,platform::ticks()){LAST=87;}else{f.rax=1;}},
        46=>{if x!=u64::MAX||!write64(y,1)||!write64(z,1){LAST=87;}else{f.rax=1;}},
        47=>{if x!=u64::MAX||y!=1{LAST=87;}else{f.rax=1;}},
        48=>{if x!=0{let Some(p)=phys(x,48,true)else{LAST=87;return;};ptr::write_bytes(p,0,48);ptr::write_unaligned(p.cast::<u16>(),9);ptr::write_unaligned(p.add(4).cast::<u32>(),4096);ptr::write_unaligned(p.add(8).cast::<u64>(),BASE);ptr::write_unaligned(p.add(16).cast::<u64>(),HEAP_END-1);ptr::write_unaligned(p.add(24).cast::<u64>(),1);ptr::write_unaligned(p.add(32).cast::<u32>(),1);ptr::write_unaligned(p.add(36).cast::<u32>(),8664);ptr::write_unaligned(p.add(40).cast::<u32>(),65536);}else{abort_import(id);}},
        49=>f.rax=proc_address(x,y),
        50=>{if MODULES.iter().enumerate().any(|(i,_)|x==MOD_BASE+0x10000*i as u64){f.rax=1;}else{LAST=6;}},
        51=>f.rax=platform::ticks().wrapping_mul(10),
        52=>{let path:&[u8]=if ORIGINAL_GUI{b"C:\\7zFM.exe"}else{b"C:\\7za.exe"};let n=path.len();if x!=0&&x!=BASE{LAST=6;return;}let cap=z as u32 as usize;if cap==0{LAST=122;return;}let m=n.min(cap-1);
            if let Some(p)=phys(y,(m+1)*2,true){for(i,c)in path[..m].iter().enumerate(){ptr::write_unaligned(p.add(2*i).cast::<u16>(),*c as u16);}ptr::write_unaligned(p.add(m*2).cast::<u16>(),0);f.rax=if m<n{LAST=122;cap as u64}else{m as u64};}else{LAST=87;}},
        53=>{let Some(sec)=crate::security::now()else{abort_import(id);return;};let ft=sec.checked_add(11644473600).and_then(|v|v.checked_mul(10000000));if ft.is_none()||!write64(x,ft.unwrap()){abort_import(id);}},
        54=>f.rax=1, // GetActiveProcessorCount: one virtual CPU
        55=>{if x==u64::MAX&&write32(y,0){f.rax=1;}else{LAST=87;}},
        56=>{if x==0||ONEXIT_LEN>=64||!executable(x){f.rax=0;}else{ptr::addr_of_mut!(ONEXIT).cast::<u64>().add(ONEXIT_LEN).write(x);ONEXIT_LEN+=1;f.rax=x;}},
        57=>{if &a.name[..a.nn]==b"_cexit"&&!begin_cleanup(f,false,0){abort_import(id);}}, // _c_exit does not run callbacks
        58=>{if x==0&&y!=0&&(z as u32&!0x3000)==0&&z as u32&0x1000!=0&&w==4{let n=(y as usize).checked_add(4095).map(|v|v&!4095);if let Some(n)=n{f.rax=allocate_aligned(n,4096);if f.rax!=0{ptr::write_bytes(phys(f.rax,n,true).unwrap(),0,n);}}}if f.rax==0{LAST=8;}},
        59=>{if y==0&&z==0x8000&&x%4096==0&&release(x){f.rax=1;}else{LAST=87;}},
        60=>{f.rax=processor_feature(x as u32)as u64;serial::metric("H5K: TRIAL_CPU_FEATURE=",x as u32 as u64);serial::metric("H5K: TRIAL_CPU_FEATURE_VALUE=",f.rax);},
        61|62|63|64=>{if !lock_op(x,a.kind-61,0){abort_import(id);}},
        65=>{if lock_op(x,0,y as u32 as u64){f.rax=1;}else{LAST=87;}},
        66=>{f.rax=lock_op(x,1,0)as u64;},
        67=>{if z==0&&lock_op(x,0,y as u32 as u64){f.rax=1;}else{LAST=87;}},
        68=>{if !matches!(x,1|2){LAST=6;return;}let Some(p)=phys(y,22,true)else{LAST=87;return;};
            // Virtual text console, 80x25, cursor from captured printable output.
            let bytes=core::slice::from_raw_parts(ptr::addr_of!(OUT).cast::<u8>(),OUT_LEN);
            let mut row=0u16;let mut col=0u16;for c in bytes{match *c{10=>{row=row.saturating_add(1);col=0;},13=>col=0,32..=126=>{col+=1;if col==80{row=row.saturating_add(1);col=0;}},_=>{}}}
            let fields=[80u16,25,col,row.min(24),7,0,0,79,24,80,25];
            for(i,v)in fields.iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*v);}f.rax=1;},
        69=>{if y==1&&(x==0||executable(x)){CTRL_HANDLER=x;f.rax=1;}else if y==0&&x==CTRL_HANDLER{CTRL_HANDLER=0;f.rax=1;}else{LAST=87;}},
        70=>{if let (Some(nx),Some(ny))=(c_len(x,true),c_len(y,true)){if ny==0{f.rax=x;}else if ny<=nx{for i in 0..=nx-ny{let at=x+2*i as u64;let n=ny*2;if let(Some(a),Some(b))=(phys(at,n,false),phys(y,n,false)){if core::slice::from_raw_parts(a,n)==core::slice::from_raw_parts(b,n){f.rax=at;break;}}}}}else{abort_import(id);}},
        71=>{if x==0{f.rax=0;}else if matches!(x,1|2){f.rax=2;}}, // FILE_TYPE_CHAR for virtual output, unknown otherwise
        72=>{if x==u64::MAX&&y==1{f.rax=1;}else{LAST=87;}}, // single process affinity only
        73=>{f.rax=WIN_VERSION as u64;serial::metric("H5K: TRIAL_COMPAT_VERSION=",f.rax);},
        74=>{if version_info(x,&a.name[..a.nn]!=b"GetVersionExA"){f.rax=1;}else{LAST=87;}},
        75=>{f.rax=if version_info(x,true){0}else{0xc000000d};},
        76=>{FILE_OEM=true;},
        77=>{FILE_OEM=false;},
        78=>f.rax=(!FILE_OEM)as u64,
        79=>f.rax=1252,
        80=>mb_to_wide(f,x,y,z,w),
        81=>wide_to_mb(f,x,y,z,w),
        82=>{let n=match x as u32{0=>0,0xc0000008=>6,0xc000000d=>87,0xc000000f=>2,0xc0000022=>5,0xc0000034=>2,0xc000003a=>3,0xc0000043=>32,0xc000007f=>112,0xc00000bb=>50,_=>317};f.rax=n;},
        83=>{ // GetLogicalDriveStringsW: private C: namespace only
            if x<5{f.rax=5;}else if let Some(p)=phys(y,10,true){for(i,v)in [67u16,58,92,0,0].iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*v);}f.rax=4;}else{LAST=87;}
        },
        84=>{ // GetTempPathW, root of private volatile namespace
            if x<4{f.rax=4;}else if let Some(p)=phys(y,8,true){for(i,v)in [67u16,58,92,0].iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*v);}f.rax=3;}else{LAST=87;}
        },
        85=>{ // LocalFree only accepts pointers from our allocator
            if release(x){f.rax=0;}else{LAST=6;f.rax=x;}
        },
        86=>{ // GetConsoleOutputCP: UTF-8 output capture
            f.rax=65001;
        },
        87=>{match token_open(x,y as u32,z){Ok(())=>f.rax=1,Err(e)=>LAST=e}},
        88=>{match privilege_lookup(x,y,z){Ok(())=>f.rax=1,Err(e)=>LAST=e}},
        89=>{let (Some(prev),Some(ret))=(arg(f,40),arg(f,48))else{LAST=87;return;};
            match adjust_privileges(x,y as u32!=0,z,w as u32,prev,ret){Ok(e)=>{LAST=e;f.rax=1;},Err(e)=>LAST=e}},
        90=>{ // SetDefaultDllDirectories: only built-in modules exist; no current directory loading.
            let flags=x as u32;if flags!=0&&flags&!0x1e00==0{DLL_POLICY=flags;f.rax=1;}else{LAST=87;}},
        91=>{ // RtlGenRandom: use actual CPU entropy or fail closed.
            let n=y as u32 as usize;if n==0{f.rax=1;}else if n<=65536{if let Some(p)=phys(x,n,true){let out=core::slice::from_raw_parts_mut(p,n);if crate::security::random(out){f.rax=1;}else{out.fill(0);}}}},
        92=>f.rax=reg_open(f,x,y,z,w)as u64,
        93=>f.rax=reg_query(f,x,y,z,w)as u64,
        247=>f.rax=reg_close(x)as u64,
        248=>f.rax=6, // no attached private hive
        94=>{ // No raw file security descriptors in this volatile namespace.
            LAST=50;f.rax=0;},
        95=>{ // GetTokenInformation(TokenPrivileges / TokenElevation)
            let Some(access)=token_access(x)else{LAST=6;return;};
            if access&8==0{LAST=5;return;}
            if !matches!(y as u32,3|20){LAST=87;return;}
            let Some(ret)=arg(f,40)else{LAST=87;return;};if !write32(ret,4){LAST=87;return;}
            if w<4{LAST=122;return;}if write32(z,0){f.rax=1;}else{LAST=87;}},
        96=>{match find_first(x,y){Ok(h)=>f.rax=h,Err(e)=>{LAST=e;f.rax=u64::MAX;}}},
        97=>{let r=find_next(x,y);bool_result(f,r);},
        98=>{let r=find_close(x);bool_result(f,r);},
        99=>{let r=file_info(x,y);bool_result(f,r);},
        100=>{let r=path(x).ok_or(123u32).and_then(|p|fs().set_attrs(p,y as u32));bool_result(f,r);},
        101=>{let r=path(x).zip(path(y)).ok_or(123u32).and_then(|(a,b)|fs().rename(a,b));bool_result(f,r);},
        102=>{let mut times=[None;3];for(i,v)in [y,z,w].iter().enumerate(){if *v!=0{let Some(p)=phys(*v,8,false)else{LAST=87;return;};times[i]=Some(ptr::read_unaligned(p.cast::<u64>()));}}let r=fs().set_times(x,times);bool_result(f,r);},
        103=>{if let (Some(p),Some(q))=(phys(x,8,false),phys(y,8,true)){ptr::copy(p,q,8);f.rax=1;}else{LAST=87;}},
        104=>{if let (Some(p),Some(q))=(phys(x,8,false),phys(y,8,false)){let a=ptr::read_unaligned(p.cast::<u64>());let b=ptr::read_unaligned(q.cast::<u64>());f.rax=if a<b{u32::MAX as u64}else if a>b{1}else{0};}else{abort_import(id);}},
        105=>{if x!=0&&path(x).is_none(){LAST=123;return;}let free=fs().free_bytes();for(v,n)in [(y,free),(z,crate::trialfs::QUOTA as u64),(w,free)]{if v!=0&&!write64(v,n){LAST=87;return;}}f.rax=1;},
        106=>{if x!=0&&path(x).is_none(){LAST=123;return;}let Some(total)=arg(f,40)else{LAST=87;return;};for(v,n)in [(y,1),(z,512),(w,(fs().free_bytes()/512)as u32),(total,(crate::trialfs::QUOTA/512)as u32)]{if v!=0&&!write32(v,n){LAST=87;return;}}f.rax=1;},
        107=>{let Some(p)=phys(x,64,true)else{LAST=87;return;};if ptr::read_unaligned(p.cast::<u32>())!=64{LAST=87;return;}ptr::write_bytes(p,0,64);ptr::write_unaligned(p.cast::<u32>(),64);let avail=HEAP_END.saturating_sub(NEXT);
            for(i,n)in [HEAP_BYTES as u64,avail,HEAP_BYTES as u64,avail,HEAP_BYTES as u64,avail,0].iter().enumerate(){ptr::write_unaligned(p.add(8+i*8).cast::<u64>(),*n);}f.rax=1;},
        108=>{if let Some(n)=c_len(x,true){f.rax=bstr_alloc(x,n);}else if x==0{f.rax=0;}},
        109=>f.rax=bstr_alloc(x,y as u32 as usize),
        110=>{if !bstr_free(x){abort_import(id);}},
        111=>{if let Some(n)=bstr_len(x){f.rax=n as u64;}else{abort_import(id);}},
        112=>f.rax=variant_clear(x)as u64,
        113=>f.rax=variant_copy(x,y)as u64,
        114=>{if fs().handle_info(x).is_ok(){f.rax=1;}else{LAST=6;}}, // private RAM flush is immediate
        115=>{if z==0{LAST=87;return;}match fs().seek(x,y as i64,w as u32){Ok(v)=>{if write64(z,v as u64){f.rax=1;}else{LAST=87;}},Err(e)=>LAST=e}},
        116=>{if write32(y,fs().size(x).unwrap_or(0)){if fs().size(x).is_ok()&&write32(y+4,0){f.rax=1;}else{LAST=6;}}else{LAST=87;}},
        117=>{let r=path(x).ok_or(123u32).and_then(|p|fs().info(p).ok_or(2u32));match r{Ok(e)=>{if y!=0{LAST=87;return;}let Some(p)=phys(z,36,true)else{LAST=87;return;};ptr::write_bytes(p,0,36);ptr::write_unaligned(p.cast::<u32>(),e.attrs);for j in 0..3{ptr::write_unaligned(p.add(4+j*8).cast::<u64>(),e.times[j]);}ptr::write_unaligned(p.add(32).cast::<u32>(),e.size);f.rax=1;},Err(e)=>LAST=e}},
        118=>format_message(f,x,y,z,w),
        119..=122=>calendar_api(f,a.kind,x,y,z),
        123=>{match char_prev(x as u16 as u32,y,z,w as u32){Some(v)=>f.rax=v,None=>{LAST=87;f.rax=0;}}},
        124=>{match char_upper(x){Some(v)=>f.rax=v,None=>{LAST=87;f.rax=0;}}},
        125..=132=>gui_api(f,a.kind,x,y,z,w),
        133..=148=>startup_api(f,a.kind,x,y,z,w),
        149=>{match event_create(x,y as u32!=0,z as u32!=0,w,&a.name[..a.nn]==b"CreateEventW"){Ok(h)=>{LAST=0;f.rax=h;},Err(e)=>LAST=e}},
        150|151=>{let r=event_set(x,a.kind==150);bool_result(f,r);},
        152=>{let result=if crate::trialfs::Fs::watch_handle(x){fs().watch_wait(x,y as u32)}else{event_wait(x,y as u32)};match result{Ok(v)=>f.rax=v as u64,Err(e)=>{LAST=e;f.rax=u32::MAX as u64;}}},
        153..=158=>gui_startup_api(f,a.kind,x,y,z,w),
        161..=208=>gui_startup_api(f,a.kind,x,y,z,w),
        209..=219=>shell_api(f,a.kind,x,y,z,w),
        220..=233=>class_api(f,a.kind,x,y,z,w),
        234=>{if GUI_ACTIVE{f.rax=key_state(x as u32,LIVE_MODIFIERS,LIVE_KEY) as i16 as i64 as u64;serial::metric("H5K: COMPAT103_KEYSTATE=",x as u32 as u64);}else{LAST=50;}},
        235=>{let result=path(x).ok_or(123u32).and_then(|p|fs().watch_open(p,y as u32!=0,z as u32));match result{Ok(h)=>{f.rax=h;serial::line("H5K: COMPAT104_WATCH_OPEN");},Err(e)=>{LAST=e;f.rax=u64::MAX;serial::metric("H5K: COMPAT104_WATCH_ERROR=",e as u64);}}},
        236=>{let r=fs().watch_rearm(x);bool_result(f,r);},
        237=>{let r=fs().watch_close(x);bool_result(f,r);},
        238=>message_box(f,x,y,z,w as u32),
        239=>f.rax=com_init(x,2) as u64,
        240=>f.rax=com_init(x,y as u32) as u64,
        241=>com_uninit(),
        242=>volume_info(f,x,y,z,w),
        243=>dialog_box(f,x,y,z,w),
        244=>dialog_end(f,x,y),
        245=>{let Some(h)=GUI.child_id(x,y as u32 as u64)else{LAST=1421;return;};dispatch_window(f,h,0xc,0,z);},
        246=>{let Some(h)=GUI.child_id(x,y as u32 as u64)else{LAST=1421;return;};dispatch_window(f,h,0xd,w,z);},
        159=>f.rax=lsa_open_restricted(y,w) as u64,
        160=>f.rax=lsa_win_error(x as u32) as u64,
        _=>{if &a.name[..a.nn]==b"_CxxThrowException"{serial::metric("H5K: TRIAL_CXX_OBJECT=",x);serial::metric("H5K: TRIAL_CXX_THROWINFO=",y);serial::metric("H5K: TRIAL_CXX_LAST_ERROR=",LAST as u64);if let Some(p)=phys(f.rsp,8,false){serial::metric("H5K: TRIAL_CXX_RETURN=",ptr::read_unaligned(p.cast::<u64>()));}}abort_import(id)}
    }
}
// Isolated trial processes have no authority to open local or remote security policy.
unsafe fn lsa_open_restricted(attributes:u64,out:u64)->u32{
    if !write64(out,0){return 0xc000000d;}
    if phys(attributes,48,false).is_none(){return 0xc000000d;}
    0xc0000022
}
fn lsa_win_error(status:u32)->u32{match status{0=>0,0xc0000022=>5,0xc000000d=>87,_=>317}}
unsafe fn lsa_test()->bool{
    let attr=ENV+0x800;let out=ENV+0x840;
    write32(attr,48)&&write64(out,u64::MAX)&&lsa_open_restricted(attr,out)==0xc0000022
      &&phys(out,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0)
      &&lsa_open_restricted(0,out)==0xc000000d&&lsa_open_restricted(attr,1)==0xc000000d
      &&lsa_win_error(0xc0000022)==5&&lsa_win_error(0xc000000d)==87&&lsa_win_error(0)==0
}
unsafe fn event_index(h:u64)->Option<usize>{
    if h==0{return None;}(&*ptr::addr_of!(EVENTS)).iter().position(|e|e.handle==h)
}
unsafe fn event_create(security:u64,manual:bool,signaled:bool,name:u64,wide:bool)->Result<u64,u32>{
    if security!=0{return Err(50);}
    if name!=0{match c_len(name,wide){Some(0)=>{},Some(_)=>return Err(50),None=>return Err(87)}}
    let i=(&*ptr::addr_of!(EVENTS)).iter().position(|e|e.handle==0).ok_or(4u32)?;
    let h=EVENT_NEXT;if h>=0x50000000{return Err(4);}EVENT_NEXT+=1;
    EVENTS[i]=Event{handle:h,manual,signaled};Ok(h)
}
unsafe fn event_close(h:u64)->bool{
    if let Some(i)=event_index(h){EVENTS[i]=EMPTY_EVENT;true}else{false}
}
unsafe fn event_set(h:u64,signaled:bool)->Result<(),u32>{
    let i=event_index(h).ok_or(6u32)?;EVENTS[i].signaled=signaled;Ok(())
}
unsafe fn event_wait(h:u64,timeout:u32)->Result<u32,u32>{
    let i=event_index(h).ok_or(6u32)?;
    if EVENTS[i].signaled{if !EVENTS[i].manual{EVENTS[i].signaled=false;}return Ok(0);}
    if timeout==0{return Ok(258);}
    // Do not pretend a blocking wait succeeded or manufacture an early timeout.
    Err(120)
}
unsafe fn event_test()->bool{
    let Ok(a)=event_create(0,false,true,0,true)else{return false;};
    let Ok(b)=event_create(0,true,false,0,true)else{return false;};
    if a==b||event_wait(a,0)!=Ok(0)||event_wait(a,0)!=Ok(258)||event_wait(a,u32::MAX)!=Err(120){return false;}
    if event_set(b,true)!=Ok(())||event_wait(b,0)!=Ok(0)||event_wait(b,0)!=Ok(0)||event_set(b,false)!=Ok(())||event_wait(b,0)!=Ok(258){return false;}
    if !event_close(a)||event_close(a)||event_wait(a,0)!=Err(6)||event_set(a,true)!=Err(6)||!event_close(b){return false;}
    let Ok(c)=event_create(0,false,false,0,true)else{return false;};
    c!=a&&event_create(1,false,false,0,true)==Err(50)&&event_close(c)
}
unsafe fn fs()->&'static mut crate::trialfs::Fs{if WORK_ACTIVE{&mut *ptr::addr_of_mut!(WORK)}else{&mut *ptr::addr_of_mut!(FS)}}
unsafe fn path(v:u64)->Option<crate::trialfs::Path>{
    let n=c_len(v,true)?;if n>96{return None;}let mut b=[0u8;96];for i in 0..n{
        let w=ptr::read_unaligned(phys(v+2*i as u64,2,false)?.cast::<u16>());if w>127{return None;}b[i]=w as u8;
    }crate::trialfs::Path::parse(&b[..n])
}
unsafe fn arg(f:&Frame,off:u64)->Option<u64>{Some(ptr::read_unaligned(phys(f.rsp.checked_add(off)?,8,false)?.cast::<u64>()))}
unsafe fn bool_result(f:&mut Frame,r:Result<(),u32>){match r{Ok(())=>f.rax=1,Err(e)=>{LAST=e;f.rax=0;}}}
unsafe fn read_write(f:&mut Frame,write:bool,x:u64,y:u64,z:u64,w:u64){
    let n=z as u32 as usize;
    let result=(||{
        if arg(f,40)!=Some(0)||phys(w,4,true).is_none(){return Err(87u32);}
        // A synchronous read may request more than the entire file. The filesystem
        // returns only bytes available up to EOF, rather than rejecting the request.
        if n>HEAP_BYTES{return Err(87);}
        if n==0{return if write{fs().write(x,&[])}else{fs().read(x,&mut [])};}
        let p=phys(y,n,!write).ok_or(87u32)?;
        if write{fs().write(x,core::slice::from_raw_parts(p,n))}
        else{fs().read(x,core::slice::from_raw_parts_mut(p,n))}
    })();
    match result{Ok(k)=>{write32(w,k as u32);f.rax=1;},Err(e)=>{LAST=e;write32(w,0);serial::metric("H5K: TRIAL_IO_REQUEST=",n as u64);serial::metric("H5K: TRIAL_IO_WRITE=",write as u64);serial::metric("H5K: TRIAL_IO_ERROR=",e as u64);}}
}
unsafe fn realloc(v:u64,n:usize)->u64{
    if v==0{return allocate(n);}if n==0{release(v);return 0;}
    let Some(b)=(&*ptr::addr_of!(BLOCKS)).iter().find(|b|b.used&&b.at==v).copied()else{return 0;};
    if n<=b.len{return v;}let at=allocate(n);if at==0{return 0;}
    if let (Some(a),Some(b))=(phys(at,b.len,true),phys(v,b.len,false)){ptr::copy_nonoverlapping(b,a,n.min((&*ptr::addr_of!(BLOCKS)).iter().find(|q|q.at==v).map_or(0,|q|q.len)));release(v);at}else{release(at);0}
}
unsafe fn text_cmp(x:u64,y:u64,wide:bool)->Option<i32>{
    let step=if wide{2}else{1};for i in 0..65536usize{
        let a=phys(x.checked_add((i*step)as u64)?,step,false)?;let b=phys(y.checked_add((i*step)as u64)?,step,false)?;
        let a=if wide{ptr::read_unaligned(a.cast::<u16>())as i32}else{*a as i32};let b=if wide{ptr::read_unaligned(b.cast::<u16>())as i32}else{*b as i32};
        if a!=b||a==0{return Some(a-b);}
    }None
}
pub fn known_system_module(d:&str)->bool{MODULES.iter().any(|m|m.eq_ignore_ascii_case(d))}
pub fn known_system_api(d:&str,s:imports::Symbol<'_>)->bool{
    match s{imports::Symbol::Name(n)=>kind(d,n)!=0,imports::Symbol::Ordinal(_)=>false}
}
fn kind(d:&str,n:&str)->u8{
    if d.eq_ignore_ascii_case("kernel32.dll"){match n{"ExitProcess"=>1,"GetCurrentProcessId"|"GetCurrentThreadId"=>2,"SetLastError"=>3,"GetLastError"=>4,"GetCommandLineW"=>5,"GetStdHandle"=>6,"WriteFile"=>7,"GetTickCount"=>15,"GetCurrentProcess"=>16,"GetModuleHandleA"|"GetModuleHandleW"=>17,"CreateFileW"=>25,"ReadFile"=>26,"CloseHandle"=>27,"GetFileSize"=>28,"SetFilePointer"=>29,"SetEndOfFile"=>30,"CreateDirectoryW"=>31,"RemoveDirectoryW"=>32,"DeleteFileW"=>33,"GetFileAttributesW"=>34,"GetCurrentDirectoryW"=>35,"GetLargePageMinimum"=>39,"GetOEMCP"=>40,"GetConsoleMode"=>41,"SetConsoleMode"=>42,"LoadLibraryW"=>43,"QueryPerformanceFrequency"=>44,"QueryPerformanceCounter"=>45,"GetProcessAffinityMask"=>46,"SetProcessAffinityMask"=>47,"GetSystemInfo"|"GetNativeSystemInfo"=>48,"GetProcAddress"=>49,"FreeLibrary"=>50,"GetTickCount64"=>51,"GetModuleFileNameW"=>52,"GetSystemTimeAsFileTime"|"GetSystemTimePreciseAsFileTime"=>53,"GetActiveProcessorCount"=>54,"IsWow64Process"=>55,"VirtualAlloc"=>58,"VirtualFree"=>59,"IsProcessorFeaturePresent"=>60,"InitializeCriticalSection"=>61,"EnterCriticalSection"=>62,"LeaveCriticalSection"=>63,"DeleteCriticalSection"=>64,"InitializeCriticalSectionAndSpinCount"=>65,"TryEnterCriticalSection"=>66,"InitializeCriticalSectionEx"=>67,"GetConsoleScreenBufferInfo"=>68,"SetConsoleCtrlHandler"=>69,"GetFileType"=>71,"GetVersion"=>73,"GetVersionExA"|"GetVersionExW"=>74,"SetFileApisToOEM"=>76,"SetFileApisToANSI"=>77,"AreFileApisANSI"=>78,"GetACP"=>79,"MultiByteToWideChar"=>80,"WideCharToMultiByte"=>81,"GetLogicalDriveStringsW"=>83,"GetTempPathW"=>84,"LocalFree"=>85,"GetConsoleOutputCP"=>86,"SetDefaultDllDirectories"=>90,"FindFirstFileW"=>96,"FindNextFileW"=>97,"FindClose"=>98,"GetFileInformationByHandle"=>99,"SetFileAttributesW"=>100,"MoveFileW"=>101,"SetFileTime"=>102,"FileTimeToLocalFileTime"|"LocalFileTimeToFileTime"=>103,"CompareFileTime"=>104,"GetDiskFreeSpaceExW"=>105,"GetDiskFreeSpaceW"=>106,"GlobalMemoryStatusEx"=>107,"FlushFileBuffers"=>114,"SetFilePointerEx"=>115,"GetFileSizeEx"=>116,"GetFileAttributesExW"=>117,"FormatMessageW"=>118,"FileTimeToDosDateTime"=>119,"DosDateTimeToFileTime"=>120,"FileTimeToSystemTime"=>121,"SystemTimeToFileTime"=>122,"lstrlenW"=>133,"GetStartupInfoA"=>134,"GetSystemDefaultLangID"|"GetUserDefaultLangID"=>135,"GetProcessHeap"=>136,"HeapAlloc"=>137,"HeapFree"=>138,"LoadLibraryA"=>139,"LoadLibraryExW"=>140,"GetWindowsDirectoryW"=>143,"GetDriveTypeW"=>144,"LocalAlloc"|"GlobalAlloc"=>145,"GlobalFree"=>146,"CreateEventW"|"CreateEventA"=>149,"SetEvent"=>150,"ResetEvent"=>151,"WaitForSingleObject"=>152,"GetLogicalDrives"=>217,"FindFirstChangeNotificationW"=>235,"FindNextChangeNotification"=>236,"FindCloseChangeNotification"=>237,"GetVolumeInformationW"=>242,_=>0}}
    else if d.eq_ignore_ascii_case("msvcrt.dll"){match n{"exit"|"_exit"=>1,"malloc"=>8,"free"=>9,"memcpy"|"memmove"=>10,"memset"=>11,"strlen"=>12,"__set_app_type"=>13,"__getmainargs"=>14,"memcmp"=>18,"realloc"=>19,"strcmp"=>20,"wcscmp"=>21,"__setusermatherr"=>22,"_isatty"=>23,"_get_osfhandle"=>24,"fputs"=>36,"fputc"=>37,"fflush"=>38,"_onexit"=>56,"_cexit"|"_c_exit"=>57,"wcsstr"=>70,"wcslen"=>133,"srand"=>141,"rand"=>142,_=>0}}else if d.eq_ignore_ascii_case("oleaut32.dll"){match n{"#0002"|"SysAllocString"=>108,"#0004"|"SysAllocStringLen"=>109,"#0006"|"SysFreeString"=>110,"#0007"|"SysStringLen"=>111,"#0009"|"VariantClear"=>112,"#000a"|"VariantCopy"=>113,_=>0}}else if d.eq_ignore_ascii_case("advapi32.dll"){match n{"OpenProcessToken"=>87,"LookupPrivilegeValueW"=>88,"AdjustTokenPrivileges"=>89,"SystemFunction036"=>91,"RegOpenKeyExW"=>92,"RegQueryValueExW"=>93,"RegCloseKey"=>247,"GetFileSecurityW"|"SetFileSecurityW"=>94,"GetTokenInformation"=>95,"LsaOpenPolicy"=>159,"LsaNtStatusToWinError"=>160,_ if crate::live_registry::operation(n).is_some()=>248,_=>0}}else if d.eq_ignore_ascii_case("user32.dll"){match n{"CharPrevExA"=>123,"CharUpperW"=>124,"RegisterClassW"=>125,"CreateWindowExW"=>126,"ShowWindow"=>127,"GetDC"=>128,"ReleaseDC"=>129,"PostMessageW"=>131,"PeekMessageW"=>132,"DispatchMessageW"=>147,"CallWindowProcW"=>148,"GetDialogBaseUnits"=>154,"SystemParametersInfoW"|"SystemParametersInfoA"=>155,"LoadStringW"=>158,"LoadIconW"=>161,"LoadCursorW"=>162,"LoadMenuW"=>163,"LoadAcceleratorsW"=>164,"DefWindowProcW"=>165,"GetClientRect"=>166,"IsWindow"=>167,"IsWindowVisible"=>168,"RegisterClipboardFormatW"=>169,"RegisterClipboardFormatA"=>170,"GetClipboardFormatNameW"=>171,"GetMenu"=>172,"SetMenu"=>173,"GetParent"=>174,"GetDlgCtrlID"=>175,"GetWindowLongPtrW"=>176,"SetWindowLongPtrW"=>177,"GetWindowRect"=>178,"CreateMenu"|"CreatePopupMenu"=>179,"GetSubMenu"=>180,"GetMenuItemCount"=>181,"GetMenuItemInfoW"=>182,"InsertMenuItemW"=>183,"SetMenuItemInfoW"=>184,"DestroyMenu"=>185,"RemoveMenu"=>186,"DeleteMenu"=>187,"GetMenuItemID"=>188,"GetMenuState"=>189,"CheckMenuItem"=>190,"EnableMenuItem"=>191,"MoveWindow"=>192,"SetFocus"=>193,"GetFocus"=>194,"ScreenToClient"=>195,"ClientToScreen"=>196,"SendMessageW"=>197,"LoadBitmapW"=>198,"GetMessageW"=>204,"TranslateMessage"=>205,"PostQuitMessage"=>206,"UpdateWindow"=>207,"InvalidateRect"=>208,"GetClassInfoW"=>220,"GetDlgItem"=>222,"SetWindowTextW"=>223,"GetWindowTextW"=>224,"GetWindowTextLengthW"=>225,"GetSysColor"=>226,"SetTimer"=>228,"KillTimer"=>229,"GetWindowPlacement"=>230,"SetWindowPlacement"=>231,"TranslateAcceleratorW"=>232,"GetKeyState"=>234,"MessageBoxW"=>238,"DialogBoxParamW"=>243,"EndDialog"=>244,"SetDlgItemTextW"=>245,"GetDlgItemTextW"=>246,_=>0}}else if d.eq_ignore_ascii_case("comctl32.dll"){match n{"#0011"|"InitCommonControls"=>153,"ImageList_Create"=>200,"ImageList_GetImageCount"=>201,"ImageList_AddMasked"=>202,"ImageList_Destroy"=>203,"InitCommonControlsEx"=>221,"CreateToolbarEx"=>227,"CreateStatusWindowW"=>233,_=>0}}else if d.eq_ignore_ascii_case("ole32.dll"){match n{"OleInitialize"=>156,"OleUninitialize"=>157,"CoInitialize"=>239,"CoInitializeEx"=>240,"CoUninitialize"=>241,"CoTaskMemFree"=>210,"CoTaskMemAlloc"=>211,"RegisterDragDrop"=>218,"RevokeDragDrop"=>219,_=>0}}else if d.eq_ignore_ascii_case("shell32.dll"){match n{"SHGetSpecialFolderLocation"=>209,"SHGetSpecialFolderPathW"=>212,"SHGetSpecialFolderPathA"=>213,"SHGetPathFromIDListW"=>214,"SHGetFileInfoW"=>215,"SHGetFolderPathW"=>216,_=>0}}else if d.eq_ignore_ascii_case("gdi32.dll"){match n{"Rectangle"=>130,"DeleteObject"=>199,_=>0}}else if d.eq_ignore_ascii_case("ntdll.dll"){match n{"RtlInitializeCriticalSection"=>61,"RtlEnterCriticalSection"=>62,"RtlLeaveCriticalSection"=>63,"RtlDeleteCriticalSection"=>64,"RtlTryEnterCriticalSection"=>66,"RtlGetVersion"=>75,"RtlNtStatusToDosError"=>82,_=>0}}else{0}
}
unsafe fn init_env(){
    let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();
    let set=|o:usize,v:u64|ptr::write_unaligned(d.add(0x1000+o).cast::<u64>(),v);
    set(8,TOP);set(16,STACK);set(0x30,ENV);set(0x40,1);set(0x48,1);set(0x60,ENV+0x200);
    set(0x210,BASE);set(0x220,ENV+0x300);
    for(i,c)in "7za.exe -h".encode_utf16().enumerate(){ptr::write_unaligned(d.add(0x1400+2*i).cast::<u16>(),c);}
    // RTL_USER_PROCESS_PARAMETERS command line UNICODE_STRING at 0x70.
    ptr::write_unaligned(d.add(0x1370).cast::<u16>(),20);ptr::write_unaligned(d.add(0x1372).cast::<u16>(),22);set(0x378,ENV+0x400);
    ptr::copy_nonoverlapping(b"7za.exe\0-h\0".as_ptr(),d.add(0x1500),11);
    set(0x600,ENV+0x500);set(0x608,ENV+0x508);set(0x610,0);set(0x620,0);
    // Narrow legacy CRT stream records: only output via fputs/fputc/fflush is supported.
    for i in 0..3usize{ptr::write_unaligned(d.add(0x1700+i*48+28).cast::<u32>(),i as u32);}

}
unsafe fn reset(){
    direct_storage_reset();
    PRIVATE_REG=None;LIVE_REG=None;REG_HANDLES.clear();REG_NEXT=0x60000000;
    ptr::write_bytes(ptr::addr_of_mut!(DATA.0).cast::<u8>(),0,LIMIT);
    ptr::write_bytes(ptr::addr_of_mut!(PT0.0).cast::<u64>(),0,512);ptr::write_bytes(ptr::addr_of_mut!(PT1.0).cast::<u64>(),0,512);
    WORK_ACTIVE=false;ORIGINAL_GUI=false;COMMON_INIT_SEEN=false;GUI_RESOURCES=[EMPTY_GUI_RESOURCE;64];GUI_RESOURCE_NEXT=0x51000000;GUI_CLASS_MENU=[0;crate::winwindow::CLASS_LIMIT];GUI_CLASS_INFO=[[0;72];crate::winwindow::CLASS_LIMIT];MENUS.reset();CONTROLS.reset();PANELS.reset();GUI_TIMERS=[GUI_TIMER;16];PANEL_CALL=None;SHELL_IDS=[SHELL_EMPTY;32];SHELL_TASK=[0;64];CREATIONS=[NO_CREATION;8];CREATION_DEPTH=0;CLIP_FORMATS=[EMPTY_FORMAT;32];PRNG=1;fs().reset();FIND=[EMPTY_SEARCH;16];ARGC=2;MATH_HANDLER=0;CALLS=0;LAST_API=usize::MAX;HELP_OK=false;DETAIL_LEN=0;ONEXIT_LEN=0;LOCKS=[EMPTY_LOCK;LOCK_LIMIT];CONSOLE_MODE=3;CTRL_HANDLER=0;FILE_OEM=false;TOKENS=[EMPTY_TOKEN;16];TOKEN_NEXT=0x10000;EVENTS=[EMPTY_EVENT;64];EVENT_NEXT=0x40000000;CLEANUP_ACTIVE=false;DLL_POLICY=0;(&mut *ptr::addr_of_mut!(BLOCKS)).clear();NEXT=HEAP;N=0;IMAGE_SIZE=0;OUT_LEN=0;LAST=0;EXIT=0;APP_TYPE=0;
    H5_TRIAL_STATUS=0;H5_TRIAL_FAULT=0;H5_TRIAL_RIP=0;H5_RESUME=0;LIVE_REQUEST=false;LIVE=false;LIVE_ROOT=0;LIVE_LAST_CLICK=(0,0,0);LIVE_MENU=0;LIVE_MODIFIERS=0;LIVE_KEY=0;COM_MODE=0;COM_REFS=0;MSG_BOX=None;DIALOG=None;MODAL_SCRATCH=[0;16];CODEC_READY=false;CODEC_SIZE=0;CODEC_PENDING=None;ptr::write_bytes(ptr::addr_of_mut!(CODEC_PT.0).cast::<u64>(),0,512);
    let d=ptr::addr_of_mut!(DATA.0).cast::<u8>()as u64;
    let t=ptr::addr_of_mut!(PT1.0).cast::<u64>();
    t.write(d|5);t.add(1).write(d+4096|7|NX);t.add(3).write(d+0x3000|5);
    for i in 16..48usize{t.add(i).write(d+i as u64*4096|7|NX);}
    for i in 64..512usize{t.add(i).write(d+i as u64*4096|7|NX);}
    // Reserve the complete dispatch and callback span even outside execution.
    direct_stub_mapping(false);
    let raw=ptr::addr_of!(HEAP_DATA)as u64;
    let tab=ptr::addr_of_mut!(HEAP_PT).cast::<u64>();for i in 0..HEAP_BYTES/4096{tab.add(i).write(raw+i as u64*4096|7|NX);}
    init_env();
}
unsafe fn supported()->bool{
    if !nx_available()||__cpuid(1).edx&(1<<24)==0{return false;}
    for base in [ptr::addr_of!(IMAGE)as u64,ptr::addr_of!(DATA)as u64,ptr::addr_of!(HEAP_DATA)as u64,ptr::addr_of!(CODEC_IMAGE)as u64]{if base+LIMIT as u64>1<<32||!(0..LIMIT).step_by(4096).all(|i|cpu::writable_identity(base+i as u64)){return false;}}
    let h=ptr::addr_of!(HEAP_DATA)as u64;if h+HEAP_BYTES as u64>1<<32||!(0..HEAP_BYTES).step_by(4096).all(|i|cpu::writable_identity(h+i as u64)){return false;}
    [ptr::addr_of!(PT0)as u64,ptr::addr_of!(PT1)as u64,ptr::addr_of!(CODEC_PT)as u64].iter().all(|v|cpu::writable_identity(*v))&&(0..16).all(|i|cpu::writable_identity(ptr::addr_of!(HEAP_PT)as u64+i*4096))
}
unsafe fn enter(ip:u64,budget:u64)->u64{
    let pd=ptr::addr_of_mut!(platform::USER_PD.0).cast::<u64>();let a=pd.read();let b=pd.add(1).read();
    let codec_old=pd.add(18).read();
    let large_data_pd=PE64_LARGE_PD+(PE64_LARGE_DATA_RVA as usize)/0x200000;
    let large_old=[pd.add(PE64_LARGE_PD).read(),pd.add(large_data_pd).read()];
    let large=PE64_LARGE_ACTIVE;
    let direct=DIRECT_ACTIVE;
    let core=direct&&DIRECT_CORE_ACTIVE;
    if core&&!(0..DIRECT_CORE_PDS).all(|i|pd.add(DIRECT_CORE_PD+i).read()==0&&cpu::writable_identity(ptr::addr_of!(DIRECT_CORE_PT)as u64+i as u64*4096)){return 9;}
    let shared=direct&&DIRECT_SHARED_ACTIVE;
    let shared_old=[pd.add(DIRECT_SHARED_PD).read(),pd.add(DIRECT_SHARED_PD+1).read()];
    if shared&&(shared_old!=[0;2]||!(0..2).all(|i|cpu::writable_identity(ptr::addr_of!(DIRECT_SHARED_PT)as u64+i*4096))){return 9;}
    let direct_count=if NATIVE_EDITOR_ACTIVE{5}else{3};
    let mut direct_old=[0u64;5];for i in 0..direct_count{direct_old[i]=pd.add(DIRECT_PD+i).read();}
    if direct&&(large||direct_old.iter().any(|&v|v!=0)||NATIVE_EDITOR_ACTIVE&&shared||!(0..direct_count).all(|i|cpu::writable_identity(ptr::addr_of!(DIRECT_PT)as u64+i as u64*4096))||pd.add(496).read()!=0){return 9;}
    if large&&(large_old!=[0,0]||!(0..2).all(|i|cpu::writable_identity(ptr::addr_of!(PE64_LARGE_PT)as u64+i*4096))){return 9;}
    let previous_root=cpu::cr3();
    let shadow=if direct{match direct_high_root(){Some(v)=>v,None=>return 9}}else{0};
    let oldgs=msr(0xc0000101);let oldfs=msr(0xc0000100);let efer=msr(0xc0000080);
    let cr4:u64;asm!("mov {},cr4",out(reg)cr4,options(nostack));
    // Disable SYSCALL, FSGSBASE and AVX during the single-thread trial.
    set_msr(0xc0000080,(efer|1<<11)&!1);
    asm!("mov cr4,{}",in(reg)(cr4&!((1<<16)|(1<<18))),options(nostack));
    set_msr(0xc0000101,ENV);set_msr(0xc0000100,0);
    let mut old=[0u64;16];for i in 0..16{old[i]=pd.add(i+2).read();pd.add(i+2).write((ptr::addr_of!(HEAP_PT)as u64+i as u64*4096)|7);}
    pd.write(ptr::addr_of!(PT0)as u64|7);pd.add(1).write(ptr::addr_of!(PT1)as u64|7);pd.add(18).write(ptr::addr_of!(CODEC_PT)as u64|7);
    if large{pd.add(PE64_LARGE_PD).write(ptr::addr_of!(PE64_LARGE_PT)as u64|7);pd.add(large_data_pd).write((ptr::addr_of!(PE64_LARGE_PT)as u64+4096)|7);}
    if direct{
        direct_stub_mapping(true);
        for i in 0..direct_count{pd.add(DIRECT_PD+i).write((ptr::addr_of!(DIRECT_PT)as u64+i as u64*4096)|7);}
        if shared{for i in 0..2{pd.add(DIRECT_SHARED_PD+i).write((ptr::addr_of!(DIRECT_SHARED_PT)as u64+i as u64*4096)|7);}}
        if core{for i in 0..DIRECT_CORE_PDS{pd.add(DIRECT_CORE_PD+i).write((ptr::addr_of!(DIRECT_CORE_PT)as u64+i as u64*4096)|7);}}
        asm!("mov cr3,{}",in(reg)shadow,options(nostack,preserves_flags));}
    flush();
    // Windows x64 entry requires a return address and 32-byte caller home area.
    let sp=TOP-40;
    let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();
    if H5_RESUME==0{ptr::write_unaligned(d.add((sp-AUX)as usize).cast::<u64>(),AUX+0xe00);}
    // Return trampoline: propagate the entry point's EAX as exit status.
    let ret=[0x89u8,0xc1,0xb8,0x00,0x01,0x00,0x00,0xcd,0x81,0x0f,0x0b];
    ptr::copy_nonoverlapping(ret.as_ptr(),d.add(0xe00),ret.len());
    // mov rcx,rax; mov eax,258; int 81h; ud2 (return RIP is +10)
    let callback=[0x48u8,0x89,0xc1,0xb8,0x02,0x01,0x00,0x00,0xcd,0x81,0x0f,0x0b];
    ptr::copy_nonoverlapping(callback.as_ptr(),d.add(0xe40),callback.len());
    let codec_return=[0x48u8,0x89,0xc1,0xb8,0x03,0x01,0,0,0xcd,0x81,0x0f,0x0b];ptr::copy_nonoverlapping(codec_return.as_ptr(),d.add(0xe60),codec_return.len());
    let panel_return=[0x48u8,0x89,0xc1,0xb8,0x04,0x01,0,0,0xcd,0x81,0x0f,0x0b];ptr::copy_nonoverlapping(panel_return.as_ptr(),d.add(0xe80),panel_return.len());
    let dialog_ret=[0x48u8,0x89,0xc1,0xb8,0x05,0x01,0,0,0xcd,0x81,0x0f,0x0b];ptr::copy_nonoverlapping(dialog_ret.as_ptr(),d.add(0xea0),dialog_ret.len());
    H5_TRIAL_STATUS=0;H5_TRIAL_BUDGET=budget;H5_TRIAL_ACTIVE=1;h5_trial_enter(ip,sp);H5_TRIAL_ACTIVE=0;
    if direct{asm!("mov cr3,{}",in(reg)previous_root,options(nostack,preserves_flags));direct_stub_mapping(false);for i in 0..direct_count{pd.add(DIRECT_PD+i).write(direct_old[i]);}if shared{for i in 0..2{pd.add(DIRECT_SHARED_PD+i).write(shared_old[i]);}}if core{for i in 0..DIRECT_CORE_PDS{pd.add(DIRECT_CORE_PD+i).write(0);}}}
    if large{pd.add(PE64_LARGE_PD).write(large_old[0]);pd.add(large_data_pd).write(large_old[1]);}
    pd.write(a);pd.add(1).write(b);pd.add(18).write(codec_old);for i in 0..16{pd.add(i+2).write(old[i]);}flush();set_msr(0xc0000101,oldgs);set_msr(0xc0000100,oldfs);set_msr(0xc0000080,efer);
    asm!("mov cr4,{}",in(reg)cr4,options(nostack));
    H5_TRIAL_STATUS
}
// Real CPL3 interrupt / suspend / resume test for MessageBoxW return ABI.
unsafe fn modal_session_test()->bool{
    reset();GUI=crate::winwindow::Desktop::new();GUI_ACTIVE=true;LIVE_REQUEST=true;
    let mut a=EMPTY;a.kind=238;a.dn=10;a.dll[..10].copy_from_slice(b"user32.dll");a.nn=11;a.name[..11].copy_from_slice(b"MessageBoxW");APIS[0]=a;N=1;
    if !shell_write(ENV+0x800,b"Choose Yes or No",true,32){return false;}
    let mut code=alloc::vec![0x31u8,0xc9,0x48,0xba];code.extend_from_slice(&(ENV+0x800).to_le_bytes());
    code.extend_from_slice(&[0x45,0x31,0xc0,0x41,0xb9,4,0,0,0,0x31,0xc0,0xcd,0x81,0xc3]);
    ptr::copy_nonoverlapping(code.as_ptr(),ptr::addr_of_mut!(DATA.0).cast::<u8>(),code.len());
    if enter(AUX,50)!=5||MSG_BOX.is_none(){return false;}
    // Explicit test input, not an automatic success in the production API.
    MSG_BOX.as_mut().unwrap().result=7;H5_RESUME=1;let status=enter(0,50);
    let ok=status==1&&EXIT==7&&MSG_BOX.is_none();GUI_ACTIVE=false;LIVE_REQUEST=false;ok
}
unsafe fn compat1041_test()->bool{
    GUI_ACTIVE=true;LIVE_REQUEST=true;
    let mut f=Frame{rax:0,rcx:0,rdx:0,r8:0,r9:0,rip:AUX+10,cs:0,flags:0,rsp:TOP-128,ss:0};
    if com_init(0,2)!=0||com_init(0,2)!=1||com_init(0,0)!=0x80010106||com_init(1,2)!=0x80070057||COM_REFS!=2{return false;}
    com_uninit();com_uninit();com_uninit();if COM_REFS!=0||com_init(0,0)!=0{return false;}com_uninit();
    let a=ENV+0x800;let b=a+128;let text=a+256;
    if !shell_write(a,b"C:\\",true,32)||!write64(f.rsp+40,b+4)||!write64(f.rsp+48,b+8)||!write64(f.rsp+56,text)||!write64(f.rsp+64,32){return false;}
    volume_info(&mut f,a,b+16,32,b);if f.rax!=1||phys(b+4,4,false).is_none_or(|p|ptr::read_unaligned(p.cast::<u32>())!=96){return false;}
    f.rax=0;volume_info(&mut f,a,b+16,1,b);if f.rax!=0||LAST!=234{return false;}
    PANELS.reset();if !PANELS.create(77,crate::winpanel::LIST)||!shell_write(text,b"Name",true,32){return false;}
    let Some(p)=phys(a,40,true)else{return false;};ptr::write_bytes(p,0,40);
    for(off,val)in [(0,0x0f),(4,1),(8,140),(24,32),(28,3)]{ptr::write_unaligned(p.add(off).cast::<u32>(),val);}
    ptr::write_unaligned(p.add(16).cast::<u64>(),text);
    f.rax=0;list_column(&mut f,77,0x1061,0,a);if f.rax!=0||PANELS.col(77,0).is_none_or(|c|c.width!=140||c.fmt!=1||c.subitem!=3){return false;}
    ptr::write_unaligned(p.add(4).cast::<u32>(),0);ptr::write_unaligned(p.add(8).cast::<u32>(),0);ptr::write_unaligned(p.add(28).cast::<u32>(),0);if let Some(q)=phys(text,64,true){ptr::write_bytes(q,0,64);}else{return false;}
    f.rax=0;list_column(&mut f,77,0x105f,0,a);if f.rax!=1||ptr::read_unaligned(p.add(8).cast::<u32>())!=140||ptr::read_unaligned(p.add(28).cast::<u32>())!=3||c_len(text,true)!=Some(4){return false;}
    if !shell_write(text,b"Test modal",true,32){return false;}LAST_API=0;f.rax=0;f.rip=AUX+10;message_box(&mut f,0,text,0,4);
    if H5_TRIAL_STATUS!=5||MSG_BOX.is_none_or(|m|m.buttons[..m.count]!=[6,7]){return false;}
    if let Some(m)=MSG_BOX.as_mut(){m.result=7;}f.rax=0;message_box(&mut f,0,text,0,4);if f.rax!=7||MSG_BOX.is_some(){return false;}
    // Real standard template: one visible default pushbutton, no extra data.
    let mut bytes=alloc::vec::Vec::new();
    for v in [0x10000000u32,0]{bytes.extend_from_slice(&v.to_le_bytes());}
    for v in [1u16,0,0,100,60,0,0,0]{bytes.extend_from_slice(&v.to_le_bytes());}
    while bytes.len()%4!=0{bytes.push(0);}
    for v in [0x50000001u32,0]{bytes.extend_from_slice(&v.to_le_bytes());}
    for v in [10u16,10,40,15,1,0xffff,0x80,79,75,0,0]{bytes.extend_from_slice(&v.to_le_bytes());}
    let Some(spec)=parse_dialog(&bytes)else{return false;};if spec.items.len()!=1||spec.items[0].id!=1||spec.items[0].kind!=0x80||spec.items[0].text.len!=2{return false;}
    if parse_dialog(&bytes[..bytes.len()-1]).is_some(){return false;}
    PANELS.reset();GUI_ACTIVE=false;LIVE_REQUEST=false;H5_TRIAL_STATUS=0;true
}
pub fn self_test()->bool{unsafe{
    WORK_ACTIVE=false;
    if key_state(0x10,1,0)!=0x8000||key_state(0x11,1,0)!=0||key_state(0x11,2,0)!=0x8000||key_state(0x12,4,0)!=0x8000||key_state(0x28,0,0x28)!=0x8000||key_state(0x28,0,0)!=0{return false;}
    if !supported(){serial::line("H5K: TRIAL_NX_UNAVAILABLE");return false;}
    if !fs().test(){return false;}serial::line("H5K: TRIAL_RAMFS_OK");
    reset();let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();ptr::copy_nonoverlapping([0x0fu8,0x0b].as_ptr(),d,2);
    if enter(AUX,50)!=2{return false;}serial::line("H5K: TRIAL_FAULT_RECOVERED");
    reset();ptr::copy_nonoverlapping([0xebu8,0xfe].as_ptr(),d,2);
    if enter(AUX,10)!=3{return false;}serial::line("H5K: TRIAL_TIMEOUT_RECOVERED");
    reset();
    // Exercise module name lookup and absent export behavior without relying on 7-Zip.
    let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();
    ptr::copy_nonoverlapping(b"kernel32.dll\0".as_ptr(),d.add(0x1800),13);
    ptr::copy_nonoverlapping(b"GetTickCount64\0".as_ptr(),d.add(0x1820),15);
    ptr::copy_nonoverlapping(b"NotARealExport\0".as_ptr(),d.add(0x1840),15);
    let h=module_handle(ENV+0x800,false);
    if h!=MOD_BASE||proc_address(h,ENV+0x820)!=AUX||proc_address(h,ENV+0x840)!=0||LAST!=127{return false;}
    serial::line("H5K: TRIAL_DLL_RESOLVER_OK");
    reset();
    // CPU feature behavior and recursive lock ownership/underflow validation.
    if !processor_feature(9)||processor_feature(39)||processor_feature(22)||processor_feature(0xffffffff){return false;}
    let a=__cpuid(1);if processor_feature(2)!=(a.edx&(1<<8)!=0){return false;}
    serial::line("H5K: TRIAL_CPU_FEATURES_OK");
    let v=ENV+0x900;
    if !lock_op(v,0,0)||lock_op(v,0,0)||!lock_op(v,1,0)||!lock_op(v,1,0)||lock_op(v,3,0){return false;}
    let Some(p)=phys(v,40,false)else{return false;};
    if ptr::read_unaligned(p.add(12).cast::<u32>())!=2||ptr::read_unaligned(p.add(16).cast::<u64>())!=1{return false;}
    if !lock_op(v,2,0)||!lock_op(v,2,0)||lock_op(v,2,0)||!lock_op(v,3,0)||lock_op(v,1,0){return false;}
    serial::line("H5K: TRIAL_CRITICAL_SECTION_OK");
    reset();
    let v=ENV+0x800;if !write32(v,284)||!version_info(v,true){return false;}
    let Some(p)=phys(v,284,false)else{return false;};
    if ptr::read_unaligned(p.add(4).cast::<u32>())!=WIN_MAJOR||ptr::read_unaligned(p.add(8).cast::<u32>())!=WIN_MINOR||ptr::read_unaligned(p.add(12).cast::<u32>())!=WIN_BUILD||WIN_VERSION!=0x1db10106{return false;}
    if !write32(v,1)||version_info(v,true){return false;}
    serial::line("H5K: TRIAL_VERSION_INFO_OK");
    reset();
    let v=ENV+0x800;let state=v+16;let prev=v+64;let ret=v+80;
    if token_open(u64::MAX,0x28,v).is_err()||token_open(u64::MAX,0x100,v)!=Err(5){return false;}
    let Some(p)=phys(v,8,false)else{return false;};let h=ptr::read_unaligned(p.cast::<u64>());
    if !write32(state,1)||!write64(state+4,17)||!write32(state+12,2){return false;}
    if adjust_privileges(h,false,state,4,prev,ret)!=Ok(1300)||adjust_privileges(h,true,0,4,prev,ret)!=Ok(0)||!token_close(h)||token_access(h).is_some(){return false;}
    serial::line("H5K: TRIAL_RESTRICTED_TOKEN_OK");
    reset();
    let a=allocate(1024);let b=allocate(1024);if a!=HEAP||b!=HEAP+1024||!release(a){return false;}
    let small_a=allocate(128);let small_b=allocate(256);if small_a!=a||small_b!=a+128||!release(small_a)||!release(small_b)||!release(b)||NEXT!=HEAP{return false;}
    let a=allocate_aligned(4096,4096);if a!=HEAP||!release(a)||NEXT!=HEAP{return false;}
    serial::line("H5K: TRIAL_HEAP_REUSE_OK");
    reset();if !nls_test(){return false;}serial::line("H5K: TRIAL_NLS_CONVERSION_OK");
    reset();if !file_abi_test(){return false;}serial::line("H5K: TRIAL_FILE_ABI_OK");
    reset();if !archive_io_time_test(){return false;}serial::line("H5K: TRIAL_ARCHIVE_IO_TIME_OK");
    reset();if !user_text_test(){return false;}serial::line("H5K: TRIAL_USER_TEXT_OK");
    reset();if !event_test(){return false;}serial::line("H5K: TRIAL_EVENT_OBJECTS_OK");
    reset();if !gui_startup_test(){return false;}serial::line("H5K: TRIAL_GUI_STARTUP_ABI_OK");
    reset();if !lsa_test(){return false;}serial::line("H5K: TRIAL_RESTRICTED_LSA_OK");
    reset();if !gui_creation_test(){return false;}serial::line("H5K: TRIAL_GUI_CREATION_CALLBACK_OK");
    reset();if !clipboard_and_nested_test(){return false;}serial::line("H5K: TRIAL_CLIPBOARD_NESTED_CREATION_OK");
    if !crate::winmenu::self_test(&mut *ptr::addr_of_mut!(MENUS)){return false;}serial::line("H5K: TRIAL_MENU_TREE_OK");
    if !crate::wincontrols::self_test(&mut *ptr::addr_of_mut!(CONTROLS)){return false;}serial::line("H5K: TRIAL_TOOLBAR_BITMAP_MODEL_OK");
    if !session_test(){return false;}serial::line("H5K: TRIAL_GUI_SESSION_RESUME_OK");
    reset();if !shell_test(){return false;}serial::line("H5K: TRIAL_SHELL_NAMESPACE_OK");
    if !crate::winpanel::test(&mut *ptr::addr_of_mut!(PANELS)){return false;}serial::line("H5K: TRIAL_NATIVE_PANEL_STATE_OK");
    if !class_lookup_test(){return false;}serial::line("H5K: TRIAL_CLASS_QUERY_OK");
    reset();if !compat1041_test(){return false;}serial::line("H5K: COMPAT1041_API_SELFTEST_OK");
    if !modal_session_test(){return false;}serial::line("H5K: COMPAT1041_MODAL_RESUME_OK");
    // The second RX stub page must not collide with the reserved exit/cleanup IDs.
    for i in [256usize,257,API_LIMIT-1]{reset();N=i+1;let mut a=EMPTY;a.kind=2;ptr::addr_of_mut!(APIS).cast::<Api>().add(i).write(a);let entry=api_stub(i);if enter(entry,50)!=1||EXIT!=1{return false;}}
    serial::line("H5K: TRIAL_EXTENDED_STUBS_OK");
    reset();
    // Store into all four x64 home slots, then return 42 through the entry trampoline.
    let code=[0x48u8,0xc7,0x44,0x24,0x08,1,0,0,0,0x48,0xc7,0x44,0x24,0x10,2,0,0,0,0x48,0xc7,0x44,0x24,0x18,3,0,0,0,0x48,0xc7,0x44,0x24,0x20,4,0,0,0,0xb8,42,0,0,0,0xc3];
    ptr::copy_nonoverlapping(code.as_ptr(),ptr::addr_of_mut!(DATA.0).cast::<u8>(),code.len());
    if enter(AUX,50)!=1||EXIT!=42{return false;}serial::line("H5K: TRIAL_WIN64_ENTRY_OK");true
}}
pub const PACKAGE_SIZE:usize=1328640;
pub fn verified(b:&[u8])->bool{b.len()==PACKAGE_SIZE&&sha256(b)==*PIN}
pub fn help_ok()->bool{unsafe{HELP_OK}}
pub const SAMPLE:&[u8]=b"Hi5OS genuine Windows archive qualification\r\nSecond line: ZIP and 7z round trip.\r\n";
pub fn workspace_ready(){unsafe{if !WORK_READY{WORK.reset();WORK_READY=true;}}}
pub fn workspace_load(b:&[u8])->bool{unsafe{workspace_ready();WORK.unpack(b)}}
pub fn workspace_pack(out:&mut[u8])->Option<usize>{unsafe{workspace_ready();WORK.pack(out)}}
pub fn workspace_seed(data:&[u8])->bool{unsafe{workspace_ready();WORK.put(crate::trialfs::Path::parse(b"notes.txt").unwrap(),data)}}
pub fn workspace_large_seed()->bool{unsafe{
    workspace_ready();let p=|v:&[u8]|crate::trialfs::Path::parse(v).unwrap();let dir=p(b"batch");
    if WORK.info(dir).is_none()&&WORK.mkdir(dir).is_err(){return false;}
    let Ok((h,_))=WORK.open(p(b"batch\\large.bin"),0xc0000000,0,2)else{return false;};
    let mut b=[0u8;4096];for i in 0..48usize{for j in 0..b.len(){b[j]=((i*17+j*31+(j>>8))&255)as u8;}if WORK.write(h,&b)!=Ok(b.len()){let _=WORK.close(h);return false;}}
    WORK.close(h).is_ok()&&WORK.put(p(b"batch\\small.txt"),b"Hi5OS multi-file test\r\n")
}}
pub fn workspace_update_seed()->bool{unsafe{workspace_ready();WORK.put(crate::trialfs::Path::parse(b"batch\\small.txt").unwrap(),b"Hi5OS updated content\r\n")}}
pub fn workspace_verify()->bool{unsafe{workspace_ready();let p=|s:&[u8]|crate::trialfs::Path::parse(s).unwrap();let Some(src)=WORK.contents(p(b"notes.txt"))else{return false;};WORK.contents(p(b"outzip\\notes.txt"))==Some(src)&&WORK.contents(p(b"out7z\\notes.txt"))==Some(src)}}
pub fn command_ok()->bool{unsafe{H5_TRIAL_STATUS==1&&EXIT==0}}
pub fn exit_code()->u32{unsafe{EXIT}}
pub fn output_bytes()->&'static[u8]{unsafe{core::slice::from_raw_parts(ptr::addr_of!(OUT).cast::<u8>(),OUT_LEN)}}
unsafe fn set_args(cmd:&[u8])->bool{
    if cmd.len()>108||cmd.iter().any(|c|!(32..127).contains(c)||*c==b'"'){return false;}
    let mut args=cmd.split(|c|*c==b' ').filter(|s|!s.is_empty());if args.next()!=Some(b"7za".as_slice()){return false;}
    let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();ptr::write_bytes(d.add(0x1400),0,256);ptr::write_bytes(d.add(0x1500),0,128);ptr::write_bytes(d.add(0x1600),0,64);
    let mut line=[0u8;120];line[..7].copy_from_slice(b"7za.exe");let mut n=7;let mut pos=0;let mut count=0;
    for arg in core::iter::once(b"7za.exe".as_slice()).chain(args){
        if count>=7||pos+arg.len()+1>128{return false;}
        ptr::copy_nonoverlapping(arg.as_ptr(),d.add(0x1500+pos),arg.len());ptr::write_unaligned(d.add(0x1600+count*8).cast::<u64>(),ENV+0x500+pos as u64);pos+=arg.len()+1;
        if count!=0{if n+1+arg.len()>line.len(){return false;}line[n]=b' ';n+=1;line[n..n+arg.len()].copy_from_slice(arg);n+=arg.len();}count+=1;
    }
    for(i,c)in line[..n].iter().enumerate(){ptr::write_unaligned(d.add(0x1400+2*i).cast::<u16>(),*c as u16);}
    ptr::write_unaligned(d.add(0x1370).cast::<u16>(),(n*2)as u16);ptr::write_unaligned(d.add(0x1372).cast::<u16>(),(n*2+2)as u16);ARGC=count as u32;true
}
pub fn run(b:&[u8])->Result<u64,&'static str>{run_command(b,b"7za -h")}
pub fn run_command(b:&[u8],cmd:&[u8])->Result<u64,&'static str>{unsafe{
    if !verified(b){return Err("Only the pinned official 7-Zip executable is allowed");}
    if !self_test(){return Err("Trial containment checks failed");}
    reset();if !set_args(cmd){return Err("Invalid command arguments");}
    workspace_ready();let backup=&mut *ptr::addr_of_mut!(WORK_BACKUP);let before=WORK.pack(backup).ok_or("Workspace snapshot failed")?;
    WORK.close_all();ptr::write_bytes(ptr::addr_of_mut!(HEAP_DATA.0).cast::<u8>(),0,HEAP_BYTES);
    let image=&mut *ptr::addr_of_mut!(IMAGE.0);let r=relocate::map_at(b,image,&mut *ptr::addr_of_mut!(SEEN),Some(BASE))?;
    IMAGE_SIZE=r.size;
    let pe=u32at(b,60).ok_or("PE")?as usize;let opt=pe+24;let opts=u16at(b,pe+20).ok_or("Optional header")?as usize;let count=u16at(b,pe+6).ok_or("Sections")?as usize;
    let entry=u32at(b,opt+16).ok_or("Entry")?as u64;
    let table=ptr::addr_of_mut!(PT0.0).cast::<u64>();let raw=image.as_mut_ptr()as u64;
    let headers=u32at(b,opt+60).ok_or("Headers")?as usize;for i in 0..headers.div_ceil(4096){table.add(i).write(raw+i as u64*4096|5|NX);}
    for i in 0..count{let s=opt+opts+i*40;let va=u32at(b,s+12).unwrap()as usize;let span=u32at(b,s+8).unwrap().max(u32at(b,s+16).unwrap())as usize;let attr=u32at(b,s+36).unwrap();
        let flags=5|if attr&0x80000000!=0{2}else{0}|if attr&0x20000000==0{NX}else{0};
        for j in va/4096..(va+span).div_ceil(4096){table.add(j).write(raw+j as u64*4096|flags);}
    }
    let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();let mut ok=true;let mut implemented=0;
    let start=h5_initterm_start as usize;let end=h5_initterm_end as usize;let len=end.checked_sub(start).ok_or("CRT stub layout")?;
    if len>256{return Err("CRT stub too large");}ptr::copy_nonoverlapping(start as *const u8,d.add(0xf00),len);
    let start=h5_cleanup_start as usize;let len=(h5_cleanup_end as usize).checked_sub(start).ok_or("Cleanup stub layout")?;
    if len>256{return Err("Cleanup stub too large");}ptr::copy_nonoverlapping(start as *const u8,d.add(0xd00),len);
    let report=imports::inspect_slots(b,|dll,s,slot|{
        let i=N;if i>=208||dll.len()>48||slot as usize+8>r.size||slot%8!=0{ok=false;return;}
        let mut a=EMPTY;a.dn=dll.len();a.dll[..a.dn].copy_from_slice(dll.as_bytes());
        match s{imports::Symbol::Name(n)=>{if n.len()>128{ok=false;return;}a.nn=n.len();a.name[..a.nn].copy_from_slice(n.as_bytes());a.kind=kind(dll,n);},imports::Symbol::Ordinal(n)=>{a.name[0]=b'#';for j in 0..4{a.name[1+j]=b"0123456789abcdef"[((n>>(12-j*4))&15)as usize];}a.nn=5;a.kind=kind(dll,core::str::from_utf8(&a.name[..5]).unwrap_or(""));}}
        ptr::addr_of_mut!(APIS).cast::<Api>().add(i).write(a);N+=1;if a.kind!=0||dll.eq_ignore_ascii_case("msvcrt.dll")&&matches!(&a.name[..a.nn],b"_initterm"){implemented+=1;}
        // Data imports must be data, not executable trampolines. Unsupported data remains unmapped.
        let name=&a.name[..a.nn];let target=if dll.eq_ignore_ascii_case("msvcrt.dll"){
            match name{b"__initenv"=>{let p=ENV+0x640;ptr::write_unaligned(d.add(0x1640).cast::<u64>(),ENV+0x620);p},b"_commode"=>ENV+0x648,b"_fmode"=>ENV+0x64c,b"_iob"=>ENV+0x700,b"_initterm"=>AUX+0xf00,_=>AUX+i as u64*16}
        }else{AUX+i as u64*16};
        let stub=[0xb8,i as u8,0,0,0,0xcd,0x81,0xc3];ptr::copy_nonoverlapping(stub.as_ptr(),d.add(i*16),stub.len());
        image[slot as usize..slot as usize+8].copy_from_slice(&target.to_le_bytes());
    })?;
    if !ok||report.functions!=145||report.delayed{return Err("Pinned import layout mismatch");}
    serial::metric("H5K: TRIAL_SUPPORTED_STATIC=",implemented);serial::line("H5K: TRIAL_ENTER_7ZIP");
    WORK_ACTIVE=true;let status=enter(BASE+entry,3000);
    WORK.close_all();WORK_ACTIVE=false;if status!=1||EXIT!=0{let _=WORK.unpack(&backup[..before]);}
    serial::metric("H5K: TRIAL_RESULT=",status);serial::metric("H5K: TRIAL_EXIT=",EXIT as u64);
    serial::metric("H5K: TRIAL_FAULT_ADDRESS=",H5_TRIAL_FAULT);serial::metric("H5K: TRIAL_FAULT_RIP=",H5_TRIAL_RIP);
    serial::metric("H5K: TRIAL_API_CALLS=",CALLS);
    if DETAIL_LEN==0&&status==2{detail(b"CPU",b"application fault");}else if DETAIL_LEN==0&&status==3{detail(b"CPU",b"execution timeout");}
    if LAST_API<N{let a=ptr::addr_of!(APIS).cast::<Api>().add(LAST_API).read();serial::write("H5K: TRIAL_LAST_API|");serial::write(core::str::from_utf8(&a.dll[..a.dn]).unwrap_or("?"));serial::write("|");serial::line(core::str::from_utf8(&a.name[..a.nn]).unwrap_or("?"));}
    let bytes=core::slice::from_raw_parts(ptr::addr_of!(OUT).cast::<u8>(),OUT_LEN);
    serial::line("H5K: TRIAL_OUTPUT_BEGIN");for line in bytes.split(|c|*c==10){if let Ok(s)=core::str::from_utf8(line){if s.bytes().all(|c|c==13||c==9||(32..127).contains(&c)){serial::line(s);}}}
    serial::line("H5K: TRIAL_OUTPUT_END");
    let help=status==1&&EXIT==0&&bytes.windows(5).any(|w|w==b"7-Zip")&&bytes.windows(6).any(|w|w==b"Usage:");
    HELP_OK=help;if cmd==b"7za i"&&status==1&&EXIT==0&&bytes.windows(7).any(|w|w==b"Formats"){serial::line("H5K: SEVENZIP_FORMATS_OK");}
    if help{serial::line("H5K: SEVENZIP_HELP_OK");}else{serial::line("H5K: SEVENZIP_HELP_NOT_QUALIFIED");}
    serial::line("H5K: TRIAL_RETURNED");Ok(status)
}}
pub fn output(out:&mut[u8])->usize{unsafe{let n=OUT_LEN.min(out.len());ptr::copy_nonoverlapping(ptr::addr_of!(OUT).cast::<u8>(),out.as_mut_ptr(),n);n}}
// SHA-256 pins the exact official build, rather than trusting unauthenticated HTTP or CRC.
pub(crate) fn sha256(b:&[u8])->[u8;32]{
    const K:[u32;64]=[0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2];
    let mut h=[0x6a09e667u32,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19];
    let blocks=(b.len()+9).div_ceil(64);let bits=(b.len()as u64*8).to_be_bytes();
    for i in 0..blocks{let mut block=[0u8;64];for j in 0..64{let p=i*64+j;block[j]=if p<b.len(){b[p]}else if p==b.len(){128}else if p>=blocks*64-8{bits[p-(blocks*64-8)]}else{0};}
        let mut w=[0u32;64];for j in 0..16{w[j]=u32::from_be_bytes(block[j*4..j*4+4].try_into().unwrap());}
        for j in 16..64{let x=w[j-15];let y=w[j-2];w[j]=w[j-16].wrapping_add(x.rotate_right(7)^x.rotate_right(18)^(x>>3)).wrapping_add(w[j-7]).wrapping_add(y.rotate_right(17)^y.rotate_right(19)^(y>>10));}
        let [mut a,mut c,mut d,mut e,mut g,mut j,mut l,mut m]=h;
        for t in 0..64{let t1=m.wrapping_add(g.rotate_right(6)^g.rotate_right(11)^g.rotate_right(25)).wrapping_add((g&j)^(!g&l)).wrapping_add(K[t]).wrapping_add(w[t]);let t2=(a.rotate_right(2)^a.rotate_right(13)^a.rotate_right(22)).wrapping_add((a&c)^(a&d)^(c&d));m=l;l=j;j=g;g=e.wrapping_add(t1);e=d;d=c;c=a;a=t1.wrapping_add(t2);}
        for (x,y) in h.iter_mut().zip([a,c,d,e,g,j,l,m]){*x=x.wrapping_add(y);}
    }let mut result=[0;32];for(i,v)in h.iter().enumerate(){result[i*4..i*4+4].copy_from_slice(&v.to_be_bytes());}result
}

// Independent synthetic PE64 with 304 MiB gap and two file-backed sections.
// Execute through the existing CPL3 trial, not host emulation. Scope: eager
// staging of selected pages; production demand-fault handling is still absent.
pub fn large_pe64_guest_probe()->bool{unsafe{
    if !supported(){return false;}
    let raw=ptr::addr_of_mut!(PE64_LARGE_FRAMES.0).cast::<u8>();
    if !(0..3).all(|i|cpu::writable_identity(raw as u64+i*4096)){return false;}
    let mut file=[0u8;1536];
    fn w16(f:&mut[u8],p:usize,v:u16){f[p..p+2].copy_from_slice(&v.to_le_bytes());}
    fn w32(f:&mut[u8],p:usize,v:u32){f[p..p+4].copy_from_slice(&v.to_le_bytes());}
    fn w64(f:&mut[u8],p:usize,v:u64){f[p..p+8].copy_from_slice(&v.to_le_bytes());}
    file[..2].copy_from_slice(b"MZ");w32(&mut file,60,128);
    file[128..132].copy_from_slice(b"PE\0\0");w16(&mut file,132,0x8664);w16(&mut file,134,2);
    w16(&mut file,148,240);w16(&mut file,150,0x22);
    let o=152;w16(&mut file,o,0x20b);w32(&mut file,o+16,4096);w64(&mut file,o+24,PE64_LARGE_BASE);
    w32(&mut file,o+32,4096);w32(&mut file,o+36,512);
    w32(&mut file,o+56,PE64_LARGE_DATA_RVA+4096);w32(&mut file,o+60,512);w32(&mut file,o+108,16);
    for (s,r,off,flags) in [(392,4096,512,0x60000020),(432,PE64_LARGE_DATA_RVA,1024,0x40000040)]{
        w32(&mut file,s+8,4096);w32(&mut file,s+12,r);w32(&mut file,s+16,512);w32(&mut file,s+20,off);w32(&mut file,s+36,flags);
    }
    let distant=PE64_LARGE_BASE+PE64_LARGE_DATA_RVA as u64;
    // mov rax, distant; mov eax,[rax]; ret
    file[512..514].copy_from_slice(&[0x48,0xb8]);w64(&mut file,514,distant);file[522..525].copy_from_slice(&[0x8b,0x00,0xc3]);
    w32(&mut file,1024,73);
    let read=|off:u64,b:&mut[u8]|->Result<(),&'static str>{
        let s=file.get(off as usize..off as usize+b.len()).ok_or("large fixture source")?;b.copy_from_slice(s);Ok(())
    };
    let Ok(plan)=crate::pe64_pages::Plan::open(file.len()as u64,read)else{return false;};
    if plan.size!=PE64_LARGE_DATA_RVA+4096||plan.access(0x2000).is_ok(){return false;}
    ptr::write_bytes(ptr::addr_of_mut!(PE64_LARGE_PT).cast::<u64>(),0,1024);
    for (i,rva) in [0,4096,PE64_LARGE_DATA_RVA].into_iter().enumerate(){
        let b=&mut *raw.add(i*4096).cast::<[u8;4096]>();
        let Ok(access)=plan.page(rva,b,read)else{return false;};
        let flags=match access{crate::pe64_pages::Access::Read=>5|NX,crate::pe64_pages::Access::ReadExecute=>5,crate::pe64_pages::Access::ReadWrite=>7|NX};
        let table=if i==2{1}else{0};let index=((rva/4096)%512)as usize;
        ptr::addr_of_mut!(PE64_LARGE_PT).cast::<u64>().add(table*512+index).write((raw as u64+i as u64*4096)|flags);
    }
    let pd=ptr::addr_of!(platform::USER_PD.0).cast::<u64>();
    let far=PE64_LARGE_PD+(PE64_LARGE_DATA_RVA as usize)/0x200000;
    let old=[pd.add(PE64_LARGE_PD).read(),pd.add(far).read()];
    if old!=[0,0]{return false;}
    reset();PE64_LARGE_ACTIVE=true;
    let entry=PE64_LARGE_BASE+4096;
    let mut ok=enter(entry,50)==1&&EXIT==73;
    // Execute NX data page; then attempt write to the same read-only page;
    // then access an unmapped virtual hole. All must trap in guest mode.
    H5_TRIAL_FAULT=0;
    ok&=enter(distant,50)==2&&H5_TRIAL_FAULT==distant;
    let code=raw.add(4096);
    // mov rax,distant; mov dword ptr [rax],99; ret
    ptr::copy_nonoverlapping([0xc7u8,0x00,99,0,0,0,0xc3].as_ptr(),code.add(10),7);
    H5_TRIAL_FAULT=0;ok&=enter(entry,50)==2&&H5_TRIAL_FAULT==distant&&ptr::read_unaligned(raw.add(8192).cast::<u32>())==73;
    let hole=PE64_LARGE_BASE+0x2000;
    ptr::write_unaligned(code.add(2).cast::<u64>(),hole);
    ptr::copy_nonoverlapping([0x8bu8,0,0xc3].as_ptr(),code.add(10),3);
    H5_TRIAL_FAULT=0;ok&=enter(entry,50)==2&&H5_TRIAL_FAULT==hole;
    PE64_LARGE_ACTIVE=false;
    ok&=[pd.add(PE64_LARGE_PD).read(),pd.add(far).read()]==old;
    ptr::write_bytes(ptr::addr_of_mut!(PE64_LARGE_PT).cast::<u64>(),0,1024);
    ptr::write_bytes(raw,0,3*4096);reset();
    if ok{
        serial::metric("H5K: PE64_LARGE_VIRTUAL_BYTES=",plan.size as u64);
        serial::metric("H5K: PE64_LARGE_BACKING_BYTES=",3*4096);
        serial::line("H5K: PE64_LARGE_CPL3_RX_RO_NX_GUARD_OK");
    }
    ok
}}

// Only these exact approved Kernel32 exports are bound. Unlike the legacy
// 7-Zip path, the direct diagnostic rejects every other interrupt entry.
fn direct_api(dll:&str,name:&str)->Option<usize>{
    if dll.eq_ignore_ascii_case("uxtheme.dll"){if let Some(i)=DIRECT_NAMES[787..799].iter().position(|&n|n==name){return Some(i+787);}}
    if dll.eq_ignore_ascii_case("imm32.dll"){if let Some(i)=DIRECT_NAMES[799..808].iter().position(|&n|n==name){return Some(i+799);}}
    if dll.eq_ignore_ascii_case("advapi32.dll"){if let Some(i)=DIRECT_NAMES[808..814].iter().position(|&n|n==name){return Some(i+808);}}
    if dll.eq_ignore_ascii_case("comctl32.dll"){if let Some(i)=DIRECT_NAMES[814..822].iter().position(|&n|n==name){return Some(i+814);}}
    if dll.eq_ignore_ascii_case("shell32.dll"){if let Some(i)=DIRECT_NAMES[822..825].iter().position(|&n|n==name){return Some(i+822);}}
    if dll.eq_ignore_ascii_case("msimg32.dll"){if let Some(i)=DIRECT_NAMES[825..826].iter().position(|&n|n==name){return Some(i+825);}}
    if dll.eq_ignore_ascii_case("dbghelp.dll"){if let Some(i)=DIRECT_NAMES[826..827].iter().position(|&n|n==name){return Some(i+826);}}
    if dll.eq_ignore_ascii_case("kernel32.dll")||dll.eq_ignore_ascii_case("kernelbase.dll"){if let Some(i)=DIRECT_NAMES[827..834].iter().position(|&n|n==name){return Some(i+827);}}
    if dll.eq_ignore_ascii_case("user32.dll"){if let Some(i)=DIRECT_NAMES[834..837].iter().position(|&n|n==name){return Some(i+834);}}
    if dll.eq_ignore_ascii_case("user32.dll"){if let Some(i)=DIRECT_NAMES[737..761].iter().position(|&n|n==name){return Some(i+737);}}
    if dll.eq_ignore_ascii_case("kernel32.dll")||dll.eq_ignore_ascii_case("kernelbase.dll"){if let Some(i)=DIRECT_NAMES[761..777].iter().position(|&n|n==name){return Some(i+761);}}
    if dll.eq_ignore_ascii_case("gdi32.dll"){if let Some(i)=DIRECT_NAMES[777..783].iter().position(|&n|n==name){return Some(i+777);}}
    if dll.eq_ignore_ascii_case("ole32.dll"){if let Some(i)=DIRECT_NAMES[783..785].iter().position(|&n|n==name){return Some(i+783);}}
    if dll.eq_ignore_ascii_case("advapi32.dll"){if let Some(i)=DIRECT_NAMES[785..786].iter().position(|&n|n==name){return Some(i+785);}}
    if dll.eq_ignore_ascii_case("comctl32.dll"){if let Some(i)=DIRECT_NAMES[786..787].iter().position(|&n|n==name){return Some(i+786);}}
    if dll.eq_ignore_ascii_case("uxtheme.dll"){if let Some(i)=DIRECT_NAMES[687..688].iter().position(|&n|n==name){return Some(i+687);}}
    if dll.eq_ignore_ascii_case("user32.dll"){if let Some(i)=DIRECT_NAMES[688..707].iter().position(|&n|n==name){return Some(i+688);}}
    if dll.eq_ignore_ascii_case("gdi32.dll"){if let Some(i)=DIRECT_NAMES[707..728].iter().position(|&n|n==name){return Some(i+707);}}
    if dll.eq_ignore_ascii_case("kernel32.dll")||dll.eq_ignore_ascii_case("kernelbase.dll"){if let Some(i)=DIRECT_NAMES[728..734].iter().position(|&n|n==name){return Some(i+728);}}
    if dll.eq_ignore_ascii_case("shlwapi.dll"){if let Some(i)=DIRECT_NAMES[734..737].iter().position(|&n|n==name){return Some(i+734);}}
    if dll.eq_ignore_ascii_case("uxtheme.dll"){return DIRECT_NAMES[498..504].iter().position(|&n|n==name).map(|i|i+498);}
    if dll.eq_ignore_ascii_case("comctl32.dll"){return match name{"#410"|"SetWindowSubclass"=>Some(438),"#411"|"GetWindowSubclass"=>Some(439),"#412"|"RemoveWindowSubclass"=>Some(440),"#413"|"DefSubclassProc"=>Some(441),"InitCommonControlsEx"=>Some(522),"#17"|"#0011"|"InitCommonControls"=>Some(523),"#381"|"LoadIconWithScaleDown"=>Some(534),"#380"|"LoadIconMetric"=>Some(535),_=>DIRECT_NAMES[526..534].iter().position(|&n|n==name).map(|i|i+526).or_else(||DIRECT_NAMES[629..636].iter().position(|&n|n==name).map(|i|i+629))};}
    if dll.eq_ignore_ascii_case("bcryptprimitives.dll"){return if name=="ProcessPrng"{Some(53)}else{None};}
    if dll.eq_ignore_ascii_case("bcrypt.dll"){return DIRECT_NAMES[382..390].iter().position(|&n|n==name).map(|i|i+382);}
    if dll.eq_ignore_ascii_case("wintrust.dll"){return DIRECT_NAMES[414..416].iter().position(|&n|n==name).map(|i|i+414);}
    if dll.eq_ignore_ascii_case("dwmapi.dll"){return DIRECT_NAMES[390..394].iter().position(|&n|n==name).map(|i|i+390);}
    let fiber=dll.eq_ignore_ascii_case("api-ms-win-core-fibers-l1-1-2.dll")||dll.eq_ignore_ascii_case("api-ms-win-core-fibers-l1-1-2");
    if fiber{return if name=="FlsGetValue2"{Some(118)}else{DIRECT_NAMES[20..24].iter().position(|&n|n==name).map(|i|i+20)};}
    if dll.eq_ignore_ascii_case("version.dll"){return DIRECT_NAMES[226..235].iter().position(|&n|n==name).map(|i|i+226);}
    if dll.eq_ignore_ascii_case("winmm.dll"){return DIRECT_NAMES[207..211].iter().position(|&n|n==name).map(|i|i+207);}
    if dll.eq_ignore_ascii_case("advapi32.dll"){return DIRECT_NAMES[172..194].iter().position(|&n|n==name).map(|i|i+172).or_else(||DIRECT_NAMES[248..260].iter().position(|&n|n==name).map(|i|i+248)).or_else(||DIRECT_NAMES[405..414].iter().position(|&n|n==name).map(|i|i+405)).or_else(||DIRECT_NAMES[524..526].iter().position(|&n|n==name).map(|i|i+524));}
    if dll.eq_ignore_ascii_case("ntdll.dll"){return DIRECT_NAMES[194..205].iter().position(|&n|n==name).map(|i|i+194).or_else(||DIRECT_NAMES[266..268].iter().position(|&n|n==name).map(|i|i+266)).or_else(||if name=="RtlCaptureStackBackTrace"{Some(289)}else{None});}
    if dll.eq_ignore_ascii_case("gdi32.dll"){return DIRECT_NAMES[268..274].iter().position(|&n|n==name).map(|i|i+268).or_else(||DIRECT_NAMES[302..312].iter().position(|&n|n==name).map(|i|i+302)).or_else(||DIRECT_NAMES[504..512].iter().position(|&n|n==name).map(|i|i+504)).or_else(||DIRECT_NAMES[520..522].iter().position(|&n|n==name).map(|i|i+520)).or_else(||DIRECT_NAMES[538..540].iter().position(|&n|n==name).map(|i|i+538)).or_else(||DIRECT_NAMES[577..588].iter().position(|&n|n==name).map(|i|i+577)).or_else(||DIRECT_NAMES[685..687].iter().position(|&n|n==name).map(|i|i+685));}
    if dll.eq_ignore_ascii_case("user32.dll"){return DIRECT_NAMES[296..302].iter().position(|&n|n==name).map(|i|i+296).or_else(||DIRECT_NAMES[320..342].iter().position(|&n|n==name).map(|i|i+320)).or_else(||DIRECT_NAMES[370..372].iter().position(|&n|n==name).map(|i|i+370)).or_else(||DIRECT_NAMES[398..405].iter().position(|&n|n==name).map(|i|i+398)).or_else(||DIRECT_NAMES[416..438].iter().position(|&n|n==name).map(|i|i+416)).or_else(||DIRECT_NAMES[442..474].iter().position(|&n|n==name).map(|i|i+442)).or_else(||DIRECT_NAMES[480..496].iter().position(|&n|n==name).map(|i|i+480)).or_else(||DIRECT_NAMES[512..516].iter().position(|&n|n==name).map(|i|i+512)).or_else(||DIRECT_NAMES[536..538].iter().position(|&n|n==name).map(|i|i+536)).or_else(||DIRECT_NAMES[547..577].iter().position(|&n|n==name).map(|i|i+547)).or_else(||DIRECT_NAMES[588..629].iter().position(|&n|n==name).map(|i|i+588)).or_else(||DIRECT_NAMES[636..676].iter().position(|&n|n==name).map(|i|i+636));}
    if dll.eq_ignore_ascii_case("shlwapi.dll"){return DIRECT_NAMES[278..289].iter().position(|&n|n==name).map(|i|i+278).or_else(||DIRECT_NAMES[394..397].iter().position(|&n|n==name).map(|i|i+394));}
    if dll.eq_ignore_ascii_case("shell32.dll"){return DIRECT_NAMES[347..356].iter().position(|&n|n==name).map(|i|i+347).or_else(||if name=="ILFree"{Some(358)}else{None});}
    if dll.eq_ignore_ascii_case("ole32.dll"){return DIRECT_NAMES[356..358].iter().position(|&n|n==name).map(|i|i+356).or_else(||DIRECT_NAMES[474..480].iter().position(|&n|n==name).map(|i|i+474)).or_else(||DIRECT_NAMES[496..498].iter().position(|&n|n==name).map(|i|i+496));}
    if !dll.eq_ignore_ascii_case("kernel32.dll")&&!dll.eq_ignore_ascii_case("kernelbase.dll"){return None;}
    DIRECT_NAMES.iter().position(|&n|n==name).filter(|&i|i!=53&&!(172..205).contains(&i)&&!(207..211).contains(&i)&&!(226..235).contains(&i)&&!(248..260).contains(&i)&&!(268..274).contains(&i)&&!(278..289).contains(&i)&&!(296..312).contains(&i)&&!(320..342).contains(&i)&&!(347..359).contains(&i)&&!(370..372).contains(&i)&&(i<382||i==397||(516..520).contains(&i)||(540..547).contains(&i)||(676..685).contains(&i)))
}
// Reuse the existing native 40-byte RTL_CRITICAL_SECTION64 mirror and
// authoritative table. Reject overlapping structures and unsupported flags.
// Scope: one initial thread; no blocked wait, scheduler or contention claims.
unsafe fn direct_lock(v:u64,op:u8,spin:u64,flags:u32)->bool{
    if v.checked_add(40).is_none()||v%8!=0||phys(v,40,true).is_none(){
        serial::metric("H5K: CHROME64_LOCK_INVALID_ADDRESS=",v);return false;
    }
    if op==0{
        if flags&!0x01000000!=0{serial::metric("H5K: CHROME64_LOCK_INVALID_FLAGS=",flags as u64);return false;}
        if (&*ptr::addr_of!(LOCKS)).iter().any(|l|l.at!=0&&v<l.at+40&&l.at<v+40){
            serial::metric("H5K: CHROME64_LOCK_OVERLAP=",v);return false;
        }
        if (&*ptr::addr_of!(LOCKS)).iter().all(|l|l.at!=0){
            serial::metric("H5K: CHROME64_LOCK_CAPACITY=",LOCK_LIMIT as u64);return false;
        }
    }
    if !lock_op(v,op,spin){return false;}
    if op==0{
        DIRECT_LOCK_INITS+=1;
        DIRECT_LOCK_PEAK=DIRECT_LOCK_PEAK.max((&*ptr::addr_of!(LOCKS)).iter().filter(|l|l.at!=0).count());
    }
    true
}
unsafe fn direct_set_error(e:u32){LAST=e;let _=write32(direct_thread_teb()+0x68,e);}
unsafe fn direct_lock_fixture()->bool{
    // Use a scratch span of the validated guest stack, not launcher memory.
    let at=STACK+0x100;let Some(p)=phys(at,48,true)else{return false;};
    ptr::write_bytes(p,0xa5,48);
    let mut ok=direct_lock(at,0,4000,0x01000000);
    ok&=ptr::read_unaligned(p.add(8).cast::<i32>())==-1&&ptr::read_unaligned(p.add(32).cast::<u64>())==4000;
    ok&=!direct_lock(at+8,0,0,0)&&!direct_lock(at+48,0,0,1);
    ok&=direct_lock(at,1,0,0)&&direct_lock(at,1,0,0);
    ok&=ptr::read_unaligned(p.add(12).cast::<u32>())==2&&!direct_lock(at,3,0,0);
    ok&=direct_lock(at,2,0,0)&&direct_lock(at,2,0,0)&&!direct_lock(at,2,0,0)&&direct_lock(at,3,0,0);
    ok&=ptr::read_unaligned(p.add(40).cast::<u64>())==0xa5a5a5a5a5a5a5a5;
    ptr::write_bytes(p,0,48);
    // Exercise the same service with more concurrent live locks than the
    // combined Chrome images exhausted in Direct 18. Do not bypass overlap
    // checking or clear active companion locks at the launcher transition.
    let many=STACK+0x2000;let bytes=256*48;
    let Some(span)=phys(many,bytes,true)else{return false;};
    ptr::write_bytes(span,0,bytes);
    for i in 0..256u64{ok&=direct_lock(many+i*48,0,4000,0);}
    ok&=DIRECT_LOCK_PEAK>=256&&!direct_lock(many+8,0,0,0);
    for i in 0..256u64{
        let at=many+i*48;ok&=direct_lock(at,1,0,0)&&direct_lock(at,2,0,0)&&direct_lock(at,3,0,0);
    }
    ok&=(&*ptr::addr_of!(LOCKS)).iter().all(|l|l.at==0);
    ptr::write_bytes(span,0,bytes);
    if ok{serial::line("H5K: CHROME64_LOCK_256_LIFECYCLE_OK");}
    LOCKS=[EMPTY_LOCK;LOCK_LIMIT];DIRECT_LOCK_INITS=0;DIRECT_LOCK_PEAK=0;
    ok
}
// One diagnostic thread/fiber only. Store opaque pointer-sized values, never
// dereference them. Validate callback addresses against the staged RX image.
// Callback invocation on freeing a non-null value requires guest re-entry;
// stop explicitly instead of silently skipping it or calling kernel pointers.
unsafe fn direct_callback_valid(v:u64)->bool{
    if v==0{return true;}
    if DIRECT_CORE_ACTIVE&&v>=DIRECT_CORE_BASE&&v-DIRECT_CORE_BASE<DIRECT_CORE_BACKING.1 as u64{
        let e=ptr::addr_of!(DIRECT_CORE_PT).cast::<u64>().add(((v-DIRECT_CORE_BASE)/4096)as usize).read();
        return e&5==5&&e&NX==0;
    }
    if DIRECT_SHARED_ACTIVE&&v>=DIRECT_SHARED_BASE&&v-DIRECT_SHARED_BASE<DIRECT_SHARED_BACKING.1 as u64{
        let e=ptr::addr_of!(DIRECT_SHARED_PT).cast::<u64>().add(((v-DIRECT_SHARED_BASE)/4096)as usize).read();
        return e&5==5&&e&NX==0;
    }
    if v<DIRECT_BASE||v-DIRECT_BASE>=DIRECT_BACKING.1 as u64{return false;}
    let e=ptr::addr_of!(DIRECT_PT).cast::<u64>().add(((v-DIRECT_BASE)/4096)as usize).read();
    e&5==5&&e&NX==0
}
unsafe fn direct_storage(fls:bool,op:u8,x:u64,value:u64)->Option<u64>{
    let table:&mut [DirectStorage]=if fls{&mut *ptr::addr_of_mut!(DIRECT_FLS)}else{&mut *ptr::addr_of_mut!(DIRECT_TLS)};
    if op==0{
        if fls&&!direct_callback_valid(x){direct_set_error(87);return Some(u32::MAX as u64);}
        let Some(i)=table.iter().position(|s|!s.used)else{direct_set_error(8);return Some(u32::MAX as u64);};
        table[i]=DirectStorage{used:true,value:0,callback:if fls{x}else{0}};
        if fls{DIRECT_FLS_ALLOCS+=1;}
        for j in 0..DIRECT_THREAD_LIMIT{if fls{DIRECT_THREAD_FLS[j][i]=0;}else{DIRECT_THREAD_TLS[j][i]=0;}}
        return Some(i as u64);
    }
    let i=x as u32 as usize;
    let Some(slot)=table.get_mut(i).filter(|s|s.used)else{direct_set_error(87);return Some(0);};
    let current=DIRECT_THREAD_CURRENT;
    match op{
        1=>{
            if fls&&slot.callback!=0&&(slot.value!=0||(1..DIRECT_THREAD_LIMIT).any(|j|DIRECT_THREAD_FLS[j][i]!=0)){return None;}
            *slot=DIRECT_EMPTY_STORAGE;for j in 0..DIRECT_THREAD_LIMIT{if fls{DIRECT_THREAD_FLS[j][i]=0;}else{DIRECT_THREAD_TLS[j][i]=0;}}Some(1)
        },
        2=>{direct_set_error(0);Some(if current==0{slot.value}else if fls{DIRECT_THREAD_FLS[current][i]}else{DIRECT_THREAD_TLS[current][i]})},
        3=>{if current==0{slot.value=value;}else if fls{DIRECT_THREAD_FLS[current][i]=value;}else{DIRECT_THREAD_TLS[current][i]=value;}Some(1)},
        _=>None
    }
}
unsafe fn direct_storage_fixture(entry:u64)->bool{
    let mut ok=direct_callback_valid(entry)&&!direct_callback_valid(u64::MAX);
    direct_set_error(4321);
    ok&=direct_storage(true,0,entry,0)==Some(0)&&LAST==4321;
    ok&=direct_storage(false,0,0,0)==Some(0);
    ok&=direct_storage(true,2,0,0)==Some(0)&&LAST==0;
    let wide=0x123456789abcdef0u64;
    ok&=direct_storage(true,3,0,wide)==Some(1)&&direct_storage(true,2,0,0)==Some(wide);
    ok&=direct_storage(false,2,0,0)==Some(0);
    ok&=direct_storage(false,3,0,wide)==Some(1)&&direct_storage(false,2,0,0)==Some(wide);
    ok&=direct_storage(true,1,0,0).is_none(); // non-null destructor must not be skipped
    ok&=direct_storage(true,3,0,0)==Some(1)&&direct_storage(true,1,0,0)==Some(1);
    ok&=direct_storage(true,2,0,0)==Some(0)&&LAST==87;
    ok&=direct_storage(true,0,u64::MAX,0)==Some(u32::MAX as u64)&&LAST==87;
    for i in 0..DIRECT_FLS_LIMIT{ok&=direct_storage(true,0,0,0)==Some(i as u64);}
    ok&=direct_storage(true,0,0,0)==Some(u32::MAX as u64)&&LAST==8;
    ok&=direct_storage(true,1,17,0)==Some(1)&&direct_storage(true,0,0,0)==Some(17);
    ok&=direct_storage(true,2,17,0)==Some(0)&&LAST==0;
    ok&=direct_storage(false,1,0,0)==Some(1)&&direct_storage(false,2,0,0)==Some(0)&&LAST==87;
    direct_storage_reset();
    direct_set_error(0);
    ok
}
// Direct VM aperture shares only the upper 16 MiB of the existing isolated
// trial heap backing. Reserve/commit state lives in kernel-owned records.
// No writable-executable mappings, host handles, kernel addresses or guard pages.
fn direct_page_flags(prot:u32)->Option<u64>{match prot{
    1=>Some(NX),2=>Some(5|NX),4=>Some(7|NX),0x20=>Some(5),_=>None
}}
// Execute-only is not supported by x86 paging; do not claim it is.
fn direct_page_prot(e:u64)->u32{
    if e&1==0{1}else if e&NX==0{0x20}else if e&2!=0{4}else{2}
}
unsafe fn direct_high_next(table:*mut u64,i:usize,create:bool)->Option<*mut u64>{
    let p=table.add(i);let old=p.read();
    if old!=0{
        let a=old&0x000ffffffffff000;
        let base=ptr::addr_of!(DIRECT_HIGH_PT)as u64;
        if old&7!=7||a<base||a>=base+DIRECT_HIGH_USED as u64*4096{return None;}
        return Some(a as *mut u64);
    }
    if !create||DIRECT_HIGH_USED>=DIRECT_HIGH_TABLES{return None;}
    let pte=ptr::addr_of_mut!(DIRECT_HIGH_PT).cast::<u64>().add(DIRECT_HIGH_USED*512);
    if !cpu::writable_identity(pte as u64){return None;}
    ptr::write_bytes(pte,0,512);DIRECT_HIGH_USED+=1;
    p.write(pte as u64|7);Some(pte)
}
unsafe fn direct_high_pte(v:u64,create:bool)->Option<*mut u64>{
    if !(DIRECT_HIGH_MIN..DIRECT_HIGH_END).contains(&v){return None;}
    let l4=((v>>39)&511)as usize;let l3=((v>>30)&511)as usize;let l2=((v>>21)&511)as usize;
    let pdpt=if l4==0{ptr::addr_of_mut!(DIRECT_HIGH_PDPT.0).cast::<u64>()}
    else{direct_high_next(ptr::addr_of_mut!(DIRECT_HIGH_ROOT.0).cast::<u64>(),l4,create)?};
    let pd=direct_high_next(pdpt,l3,create)?;
    let pt=direct_high_next(pd,l2,create)?;
    Some(pt.add(((v>>12)&511)as usize))
}
unsafe fn direct_high_phys(v:u64,n:usize,write:bool)->Option<*mut u8>{
    let end=v.checked_add(n as u64)?;if n==0||DIRECT_HIGH_RAW.is_null(){return None;}
    let start=v&!4095;let first=direct_high_pte(start,false)?.read();
    let raw=first&0x000ffffffffff000;
    let pool=DIRECT_HIGH_RAW as u64;
    if raw<pool||raw>=pool+DIRECT_HIGH_PAGES as u64*4096{return None;}
    for at in (start..end).step_by(4096){
        let e=direct_high_pte(at,false)?.read();
        if e&5!=5||write&&e&2==0||(e&0x000ffffffffff000)!=raw.checked_add(at-start)?{return None;}
        let frame=((e&0x000ffffffffff000)-pool)/4096;
        if frame>=DIRECT_HIGH_PAGES as u64||DIRECT_HIGH_FRAME_VA[frame as usize]!=at{return None;}
    }
    Some((raw+(v-start))as *mut u8)
}
unsafe fn direct_high_commit(start:u64,end:u64,flags:u64)->bool{
    let count=((end-start)/4096)as usize;
    if count>DIRECT_HIGH_PAGES{return false;}
    let mut missing=0usize;
    for v in (start..end).step_by(4096){
        let Some(p)=direct_high_pte(v,true)else{return false;};
        if p.read()==0{missing+=1;}
    }
    if missing==0{return true;}
    if DIRECT_HIGH_RAW.is_null(){
        let layout=alloc::alloc::Layout::from_size_align(DIRECT_HIGH_PAGES*4096,4096).unwrap();
        let p=alloc::alloc::alloc_zeroed(layout);
        if p.is_null(){return false;}
        if p as u64+DIRECT_HIGH_PAGES as u64*4096>1<<32||!(0..DIRECT_HIGH_PAGES).all(|i|cpu::writable_identity(p as u64+i as u64*4096)){
            alloc::alloc::dealloc(p,layout);return false;
        }
        DIRECT_HIGH_RAW=p;
    }
    // Allocate a contiguous physical run for each commit call. Existing
    // committed pages are left untouched; all newly allocated frames are zero.
    let frames=&mut *ptr::addr_of_mut!(DIRECT_HIGH_FRAME_VA);
    let Some(first)=(0..=DIRECT_HIGH_PAGES-missing).find(|&i|frames[i..i+missing].iter().all(|&v|v==0))else{return false;};
    let mut i=first;
    for v in (start..end).step_by(4096){
        let p=direct_high_pte(v,false).unwrap();if p.read()!=0{continue;}
        let raw=DIRECT_HIGH_RAW.add(i*4096);ptr::write_bytes(raw,0,4096);
        frames[i]=v;p.write(raw as u64|flags);i+=1;
    }
    DIRECT_HIGH_COMMITS+=missing as u64;flush();true
}
unsafe fn direct_high_free(start:u64,end:u64){
    let frames=&mut *ptr::addr_of_mut!(DIRECT_HIGH_FRAME_VA);
    for (i,v) in frames.iter_mut().enumerate(){
        if *v>=start&&*v<end{
            if let Some(p)=direct_high_pte(*v,false){p.write(0);}
            ptr::write_bytes(DIRECT_HIGH_RAW.add(i*4096),0,4096);*v=0;
        }
    }
    flush();
}
unsafe fn direct_high_reset(){
    if !DIRECT_HIGH_RAW.is_null(){
        ptr::write_bytes(DIRECT_HIGH_RAW,0,DIRECT_HIGH_PAGES*4096);
        alloc::alloc::dealloc(DIRECT_HIGH_RAW,alloc::alloc::Layout::from_size_align(DIRECT_HIGH_PAGES*4096,4096).unwrap());
        DIRECT_HIGH_RAW=ptr::null_mut();
    }
    DIRECT_HIGH_FRAME_VA=[0;DIRECT_HIGH_PAGES];DIRECT_HIGH_USED=0;
    ptr::write_bytes(ptr::addr_of_mut!(DIRECT_HIGH_PT).cast::<u64>(),0,DIRECT_HIGH_TABLES*512);
    ptr::write_bytes(ptr::addr_of_mut!(DIRECT_HIGH_ROOT.0).cast::<u64>(),0,512);
    ptr::write_bytes(ptr::addr_of_mut!(DIRECT_HIGH_PDPT.0).cast::<u64>(),0,512);
    DIRECT_HIGH_RESERVES=0;DIRECT_HIGH_COMMITS=0;DIRECT_VM_MAX_REQUEST=0;DIRECT_VM_FAILURES=0;
}
unsafe fn direct_high_root()->Option<u64>{
    let old=cpu::cr3()&0x000ffffffffff000;
    let root=ptr::addr_of_mut!(DIRECT_HIGH_ROOT.0).cast::<u64>();
    let pdpt=ptr::addr_of_mut!(DIRECT_HIGH_PDPT.0).cast::<u64>();
    if !cpu::writable_identity(root as u64)||!cpu::writable_identity(pdpt as u64){return None;}
    let source=old as *const u64;
    let p=source.read();if p&7!=7{return None;}
    // The platform owns only PML4[0] and PDPT[0..4]. Verify that
    // assumption before borrowing the supervisor identity branches.
    if (1..512).any(|i|source.add(i).read()!=0){return None;}
    let original=(p&0x000ffffffffff000)as *const u64;
    if (5..512).any(|i|original.add(i).read()!=0){return None;}
    for i in 0..5{pdpt.add(i).write(original.add(i).read());}
    root.write(pdpt as u64|7);Some(root as u64)
}
unsafe fn direct_vm_pte(v:u64)->Option<*mut u64>{
    if v>=DIRECT_VM_BASE&&v<HEAP_END{
        Some(ptr::addr_of_mut!(HEAP_PT).cast::<u64>().add(((v-HEAP)/4096)as usize))
    }else if v>=DIRECT_BASE&&v-DIRECT_BASE<DIRECT_BACKING.1 as u64{
        Some(ptr::addr_of_mut!(DIRECT_PT).cast::<u64>().add(((v-DIRECT_BASE)/4096)as usize))
    }else if DIRECT_SHARED_ACTIVE&&v>=DIRECT_SHARED_BASE&&v-DIRECT_SHARED_BASE<DIRECT_SHARED_BACKING.1 as u64{
        Some(ptr::addr_of_mut!(DIRECT_SHARED_PT).cast::<u64>().add(((v-DIRECT_SHARED_BASE)/4096)as usize))
    }else if DIRECT_CORE_ACTIVE&&v>=DIRECT_CORE_BASE&&v-DIRECT_CORE_BASE<DIRECT_CORE_BACKING.1 as u64{
        Some(ptr::addr_of_mut!(DIRECT_CORE_PT).cast::<u64>().add(((v-DIRECT_CORE_BASE)/4096)as usize))
    }else if v>=DIRECT_HIGH_MIN{direct_high_pte(v,false)}else{None}
}
fn direct_page_span(v:u64,n:u64)->Option<(u64,u64)>{
    if n==0{return None;}
    let start=v&!4095;let end=v.checked_add(n)?.checked_add(4095)?&!4095;
    if end<=start||end>DIRECT_HIGH_END{return None;}Some((start,end))
}
unsafe fn direct_region(v:u64,end:u64)->Option<usize>{
    (&*ptr::addr_of!(DIRECT_REGIONS)).iter().position(|r|r.base!=0&&v>=r.base&&end<=r.base+r.pages as u64*4096)
}
unsafe fn direct_vm_reset(){
    direct_mapping_reset();
    direct_high_reset();
    DIRECT_REGIONS=[DIRECT_EMPTY_REGION;64];
    let table=ptr::addr_of_mut!(HEAP_PT).cast::<u64>();
    ptr::write_bytes(table.add(((DIRECT_VM_BASE-HEAP)/4096)as usize),0,DIRECT_VM_PAGES);
    ptr::write_bytes(ptr::addr_of_mut!(HEAP_DATA.0).cast::<u8>().add((DIRECT_VM_BASE-HEAP)as usize),0,16*1024*1024);
}
unsafe fn direct_protect(v:u64,n:u64,prot:u32,out:u64)->bool{
    let Some(flags)=direct_page_flags(prot)else{direct_set_error(87);return false;};
    let Some((start,end))=direct_page_span(v,n)else{direct_set_error(87);return false;};
    let Some(outp)=phys(out,4,true)else{direct_set_error(998);return false;};
    if end-start>32*1024*1024{direct_set_error(87);return false;}
    let image=start>=DIRECT_BASE&&end<=DIRECT_BASE+DIRECT_BACKING.1 as u64||
        DIRECT_SHARED_ACTIVE&&start>=DIRECT_SHARED_BASE&&end<=DIRECT_SHARED_BASE+DIRECT_SHARED_BACKING.1 as u64||
        DIRECT_CORE_ACTIVE&&start>=DIRECT_CORE_BASE&&end<=DIRECT_CORE_BASE+DIRECT_CORE_BACKING.1 as u64;
    if !image&&direct_region(start,end).is_none(){direct_set_error(487);return false;}
    let Some(first)=direct_vm_pte(start)else{direct_set_error(487);return false;};
    let old=direct_page_prot(first.read());
    for page in (start..end).step_by(4096){
        let Some(p)=direct_vm_pte(page)else{direct_set_error(487);return false;};
        if p.read()&0x000ffffffffff000==0{direct_set_error(487);return false;}
    }
    ptr::write_unaligned(outp.cast::<u32>(),old);
    for page in (start..end).step_by(4096){
        let p=direct_vm_pte(page).unwrap();p.write((p.read()&0x000ffffffffff000)|flags);
    }
    flush();DIRECT_PROTECT_OK+=1;true
}
unsafe fn direct_virtual_alloc(v:u64,n:u64,kind:u32,prot:u32)->u64{
    let Some(flags)=direct_page_flags(prot)else{direct_set_error(87);return 0;};
    if kind&!0x103000!=0||kind&0x3000==0||n==0{direct_set_error(87);return 0;}
    let reserve=kind&0x2000!=0||v==0;
    let commit=kind&0x1000!=0;
    let top_down=kind&0x100000!=0;
    let Some((_,rounded))=direct_page_span(0,n)else{direct_set_error(87);return 0;};
    if commit&&rounded>16*1024*1024{direct_set_error(8);return 0;}
    let (start,end,created)=if reserve{
        let table=&mut *ptr::addr_of_mut!(DIRECT_REGIONS);
        let Some(slot)=table.iter().position(|r|r.base==0)else{direct_set_error(8);return 0;};
        let fits=|at:u64,end:u64|{
            let valid=at>=DIRECT_VM_BASE&&end<=HEAP_END||at>=DIRECT_HIGH_MIN&&end<=DIRECT_HIGH_END;
            valid&&end>at&&table.iter().all(|r|r.base==0||end<=r.base||at>=r.base+r.pages as u64*4096)
        };
        let (at,end)=if v!=0{
            let at=v&!0xffff;
            let Some(end)=v.checked_add(n).and_then(|x|x.checked_add(4095)).map(|x|x&!4095)else{direct_set_error(487);return 0;};
            if !fits(at,end){direct_set_error(487);return 0;}(at,end)
        }else{
            // Preserve the old bounded low aperture for small allocations.
            let low=if !top_down&&rounded<=16*1024*1024{
                (DIRECT_VM_BASE..HEAP_END).step_by(65536).find(|at|at.checked_add(rounded).is_some_and(|e|fits(*at,e)))
            }else{None};
            if let Some(at)=low{(at,at+rounded)}
            else{
                // Search gaps by reservation boundaries, never page-scan the
                // enormous sparse virtual range. Respect 64 KiB granularity.
                let mut candidate=if top_down{DIRECT_HIGH_END.checked_sub(rounded).unwrap_or(0)&!0xffff}else{DIRECT_HIGH_MIN};
                let mut found=None;
                for _ in 0..=64{
                    let Some(end)=candidate.checked_add(rounded)else{break;};
                    if candidate<DIRECT_HIGH_MIN||end>DIRECT_HIGH_END{break;}
                    if fits(candidate,end){found=Some((candidate,end));break;}
                    let overlap=table.iter().filter(|r|r.base!=0&&end>r.base&&candidate<r.base+r.pages as u64*4096);
                    if top_down{
                        let Some(b)=overlap.map(|r|r.base).min()else{break;};
                        let Some(next)=b.checked_sub(rounded)else{break;};candidate=next&!0xffff;
                    }else{
                        let Some(b)=overlap.map(|r|r.base+r.pages as u64*4096).max()else{break;};
                        candidate=(b+65535)&!65535;
                    }
                }
                let Some(span)=found else{direct_set_error(8);return 0;};span
            }
        };
        if commit&&end-at>16*1024*1024{direct_set_error(8);return 0;}
        table[slot]=DirectRegion{base:at,pages:((end-at)/4096)as usize,protect:prot};
        (at,end,Some(slot))
    }else{
        let Some((start,end))=direct_page_span(v,n)else{direct_set_error(87);return 0;};
        if direct_region(start,end).is_none(){direct_set_error(487);return 0;}(start,end,None)
    };
    if commit{
        if start>=DIRECT_HIGH_MIN{
            if !direct_high_commit(start,end,flags){
                if let Some(i)=created{DIRECT_REGIONS[i]=DIRECT_EMPTY_REGION;}
                direct_set_error(8);return 0;
            }
        }else{
            let raw=ptr::addr_of_mut!(HEAP_DATA.0).cast::<u8>();
            for page in (start..end).step_by(4096){
                let p=direct_vm_pte(page).unwrap();
                if p.read()==0{
                    let backing=raw.add((page-HEAP)as usize);ptr::write_bytes(backing,0,4096);
                    p.write(backing as u64|flags);
                }
            }
            flush();
        }
    }
    if created.is_some()&&start>=DIRECT_HIGH_MIN{DIRECT_HIGH_RESERVES+=1;}
    start
}
unsafe fn direct_virtual_free(v:u64,n:u64,kind:u32)->bool{
    let (start,end,i)=if kind==0x8000&&n==0{
        let Some(i)=(&*ptr::addr_of!(DIRECT_REGIONS)).iter().position(|r|r.base!=0&&r.base==v)else{direct_set_error(487);return false;};
        let r=DIRECT_REGIONS[i];if r.base!=v{direct_set_error(487);return false;}(v,v+r.pages as u64*4096,i)
    }else if kind==0x4000{
        let Some((start,end))=direct_page_span(v,n)else{direct_set_error(87);return false;};
        let Some(i)=direct_region(start,end)else{direct_set_error(487);return false;};(start,end,i)
    }else{direct_set_error(87);return false;};
    if start>=DIRECT_HIGH_MIN{direct_high_free(start,end);}
    else{
        let raw=ptr::addr_of_mut!(HEAP_DATA.0).cast::<u8>();
        for page in (start..end).step_by(4096){
            direct_vm_pte(page).unwrap().write(0);ptr::write_bytes(raw.add((page-HEAP)as usize),0,4096);
        }
    }
    if kind==0x8000{DIRECT_REGIONS[i]=DIRECT_EMPTY_REGION;}
    flush();true
}
unsafe fn direct_virtual_query(v:u64,out:u64,n:u64)->u64{
    if n<48{direct_set_error(87);return 0;}
    let Some(p)=phys(out,48,true)else{direct_set_error(998);return 0;};
    let page=v&!4095;
    let (base,limit,alloc,ap,typ)=if page>=DIRECT_BASE&&page<DIRECT_BASE+DIRECT_BACKING.1 as u64{
        (DIRECT_BASE,DIRECT_BASE+DIRECT_BACKING.1 as u64,DIRECT_BASE,0x20u32,0x1000000u32)
    }else if DIRECT_SHARED_ACTIVE&&page>=DIRECT_SHARED_BASE&&page<DIRECT_SHARED_BASE+DIRECT_SHARED_BACKING.1 as u64{
        (DIRECT_SHARED_BASE,DIRECT_SHARED_BASE+DIRECT_SHARED_BACKING.1 as u64,DIRECT_SHARED_BASE,0x20u32,0x1000000u32)
    }else if DIRECT_CORE_ACTIVE&&page>=DIRECT_CORE_BASE&&page<DIRECT_CORE_BASE+DIRECT_CORE_BACKING.1 as u64{
        (DIRECT_CORE_BASE,DIRECT_CORE_BASE+DIRECT_CORE_BACKING.1 as u64,DIRECT_CORE_BASE,0x20u32,0x1000000u32)
    }else if let Some(i)=page.checked_add(4096).and_then(|end|direct_region(page,end)){
        let r=DIRECT_REGIONS[i];(r.base,r.base+r.pages as u64*4096,r.base,r.protect,0x20000)
    }else if page>=DIRECT_VM_BASE&&page<HEAP_END||page>=DIRECT_HIGH_MIN&&page<DIRECT_HIGH_END{
        let (mut low,mut high)=if page>=DIRECT_HIGH_MIN{(DIRECT_HIGH_MIN,DIRECT_HIGH_END)}else{(DIRECT_VM_BASE,HEAP_END)};
        for r in &*ptr::addr_of!(DIRECT_REGIONS){if r.base!=0{
            let end=r.base+r.pages as u64*4096;if end<=page{low=low.max(end);}else if r.base>page{high=high.min(r.base);}
        }}
        (low,high,0,0,0)
    }else{direct_set_error(87);return 0;};
    let state_at=|at:u64|{let e=direct_vm_pte(at).map(|p|p.read()).unwrap_or(0);if alloc==0{(0x10000u32,0u32)}else if e==0{(0x2000,0)}else{(0x1000,direct_page_prot(e))}};
    let (state,prot)=state_at(page);let mut start=page;let mut end=page+4096;
    if alloc==0{start=base;end=limit;}
    else if page>=DIRECT_HIGH_MIN&&state==0x2000{
        start=base;end=limit;
        // Reserved holes may span terabytes. Boundaries are the nearest
        // actual committed frames, never a page-by-page virtual scan.
        for &v in &*ptr::addr_of!(DIRECT_HIGH_FRAME_VA){
            if v>=base&&v<limit{
                if v<page{start=start.max(v+4096);}
                else if v>page{end=end.min(v);}
            }
        }
    }else{
        while start>base&&state_at(start-4096)==(state,prot){start-=4096;}
        while end<limit&&state_at(end)==(state,prot){end+=4096;}
    }
    ptr::write_bytes(p,0,48);ptr::write_unaligned(p.cast::<u64>(),start);ptr::write_unaligned(p.add(8).cast::<u64>(),alloc);
    ptr::write_unaligned(p.add(16).cast::<u32>(),ap);ptr::write_unaligned(p.add(24).cast::<u64>(),end-start);
    ptr::write_unaligned(p.add(32).cast::<u32>(),state);ptr::write_unaligned(p.add(36).cast::<u32>(),prot);ptr::write_unaligned(p.add(40).cast::<u32>(),typ);48
}
unsafe fn direct_heap_size(v:u64)->Option<usize>{(&*ptr::addr_of!(BLOCKS)).iter().find(|b|b.used&&b.at==v&&v<DIRECT_VM_BASE).map(|b|b.len)}
unsafe fn direct_heap_alloc(n:u64)->u64{
    if n>16*1024*1024{return 0;}
    let at=allocate(n as usize);
    if at!=0{let len=direct_heap_size(at).unwrap();if let Some(p)=phys(at,len,true){ptr::write_bytes(p,0,len);}else{release(at);return 0;}}
    at
}
unsafe fn direct_heap_growth_fixture()->bool{
    let old=NEXT;let used=(&*ptr::addr_of!(BLOCKS)).iter().filter(|b|b.used).count();
    let mut addresses=alloc::vec::Vec::new();
    if addresses.try_reserve_exact(6144).is_err(){return false;}
    let mut ok=true;
    for i in 0..6144usize{
        let at=direct_heap_alloc(48);
        if at==0{ok=false;break;}
        addresses.push(at);
        if !write64(at,i as u64^0x484935434f4d5041){ok=false;break;}
    }
    ok&=addresses.len()==6144;
    for (i,&at) in addresses.iter().enumerate(){ok&=phys(at,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==(i as u64^0x484935434f4d5041));}
    for &at in addresses.iter().rev(){ok&=release(at);}
    ok&=NEXT==old&&(&*ptr::addr_of!(BLOCKS)).iter().filter(|b|b.used).count()==used;
    serial::metric("H5K: NOTEPADPP_HEAP_FIXTURE_RECORDS=",addresses.len()as u64);
    serial::metric("H5K: NOTEPADPP_HEAP_DESCRIPTOR_CAPACITY=",(&*ptr::addr_of!(BLOCKS)).len()as u64);
    ok
}
unsafe fn direct_heap_realloc(v:u64,n:u64,flags:u32)->u64{
    let Some(old)=direct_heap_size(v)else{return 0;};
    if n<=old as u64{return v;}
    if flags&0x10!=0{return 0;}
    let at=direct_heap_alloc(n);if at==0{return 0;}
    let (Some(src),Some(dst))=(phys(v,old,false),phys(at,old,true))else{release(at);return 0;};
    ptr::copy_nonoverlapping(src,dst,old);release(v);at
}
// Built-in native module namespace. An opaque handle denotes only the
// implemented Kernel32 facade; it is not a mapped Windows DLL image.
// Other modules, API-set contracts and arbitrary paths fail explicitly.
fn direct_module_name(s:&[u8])->u64{
    let companion=unsafe{DIRECT_COMPANION_PROBE};
    if unsafe{NATIVE_EDITOR_ACTIVE}&&s.eq_ignore_ascii_case(b"notepad++.exe"){return DIRECT_BASE;}
    if unsafe{DIRECT_CORE_ATTACHED}&&(s.eq_ignore_ascii_case(b"chrome.dll")||s.eq_ignore_ascii_case(b"C:\\chrome.dll")||s.eq_ignore_ascii_case(b"chrome")){DIRECT_CORE_BASE}
    else if unsafe{DIRECT_SHARED_ATTACHED}&&s.eq_ignore_ascii_case(b"chrome_elf.dll"){DIRECT_SHARED_BASE}
    else if s.eq_ignore_ascii_case(b"chrome.exe")&&!companion||s.eq_ignore_ascii_case(b"chrome_elf.dll")&&companion{DIRECT_BASE}
    else if s.eq_ignore_ascii_case(b"kernel32.dll")||s.eq_ignore_ascii_case(b"kernel32"){DIRECT_KERNEL32_HANDLE}
    else if s.eq_ignore_ascii_case(b"kernelbase.dll")||s.eq_ignore_ascii_case(b"kernelbase")||s.eq_ignore_ascii_case(b"api-ms-win-core-fibers-l1-1-2")||s.eq_ignore_ascii_case(b"api-ms-win-core-fibers-l1-1-2.dll"){DIRECT_KERNELBASE_HANDLE}
    else if s.eq_ignore_ascii_case(b"bcryptprimitives.dll")||s.eq_ignore_ascii_case(b"bcryptprimitives"){DIRECT_BCRYPT_HANDLE}
    else if s.eq_ignore_ascii_case(b"advapi32.dll")||s.eq_ignore_ascii_case(b"advapi32"){DIRECT_ADVAPI_HANDLE}
    else if s.eq_ignore_ascii_case(b"ntdll.dll")||s.eq_ignore_ascii_case(b"ntdll"){DIRECT_NTDLL_HANDLE}
    else if s.eq_ignore_ascii_case(b"winmm.dll")||s.eq_ignore_ascii_case(b"winmm"){DIRECT_WINMM_HANDLE}
    else if s.eq_ignore_ascii_case(b"version.dll")||s.eq_ignore_ascii_case(b"version"){DIRECT_VERSION_HANDLE}
    else if s.eq_ignore_ascii_case(b"gdi32.dll")||s.eq_ignore_ascii_case(b"gdi32"){DIRECT_GDI_HANDLE}
    else if s.eq_ignore_ascii_case(b"shlwapi.dll")||s.eq_ignore_ascii_case(b"shlwapi"){DIRECT_SHLWAPI_HANDLE}
    else if s.eq_ignore_ascii_case(b"user32.dll")||s.eq_ignore_ascii_case(b"user32"){DIRECT_USER32_HANDLE}
    else if s.eq_ignore_ascii_case(b"shell32.dll")||s.eq_ignore_ascii_case(b"shell32"){DIRECT_SHELL32_HANDLE}
    else if s.eq_ignore_ascii_case(b"ole32.dll")||s.eq_ignore_ascii_case(b"ole32"){DIRECT_OLE32_HANDLE}
    else if s.eq_ignore_ascii_case(b"bcrypt.dll")||s.eq_ignore_ascii_case(b"bcrypt"){DIRECT_CNG_HANDLE}
    else if s.eq_ignore_ascii_case(b"dwmapi.dll")||s.eq_ignore_ascii_case(b"dwmapi"){DIRECT_DWM_HANDLE}
    else if s.eq_ignore_ascii_case(b"wintrust.dll")||s.eq_ignore_ascii_case(b"wintrust"){DIRECT_WINTRUST_HANDLE}
    else if s.eq_ignore_ascii_case(b"comctl32.dll")||s.eq_ignore_ascii_case(b"comctl32"){DIRECT_COMCTL_HANDLE}
    else if s.eq_ignore_ascii_case(b"uxtheme.dll")||s.eq_ignore_ascii_case(b"uxtheme"){DIRECT_UXTHEME_HANDLE}
    else if s.eq_ignore_ascii_case(b"imm32.dll")||s.eq_ignore_ascii_case(b"imm32"){FULL4_IMM_HANDLE}
    else if s.eq_ignore_ascii_case(b"msimg32.dll")||s.eq_ignore_ascii_case(b"msimg32"){FULL4_MSIMG_HANDLE}
    else if s.eq_ignore_ascii_case(b"dbghelp.dll")||s.eq_ignore_ascii_case(b"dbghelp"){FULL4_DBGHELP_HANDLE}
    else{0}
}
unsafe fn direct_module(v:u64,wide:bool)->u64{
    if v==0{return DIRECT_BASE;}
    let mut b=[0u8;260];if let Some(n)=read_ascii(v,wide,&mut b){
        let h=direct_module_name(&b[..n]);if h!=0{return h;}
    }
    direct_set_error(126);0
}
fn direct_facade(h:u64)->Option<&'static str>{match h{
    DIRECT_KERNEL32_HANDLE=>Some("KERNEL32.dll"),DIRECT_KERNELBASE_HANDLE=>Some("KERNELBASE.dll"),DIRECT_BCRYPT_HANDLE=>Some("bcryptprimitives.dll"),DIRECT_ADVAPI_HANDLE=>Some("ADVAPI32.dll"),DIRECT_NTDLL_HANDLE=>Some("ntdll.dll"),DIRECT_WINMM_HANDLE=>Some("WINMM.dll"),DIRECT_VERSION_HANDLE=>Some("VERSION.dll"),DIRECT_GDI_HANDLE=>Some("GDI32.dll"),DIRECT_SHLWAPI_HANDLE=>Some("SHLWAPI.dll"),DIRECT_USER32_HANDLE=>Some("USER32.dll"),DIRECT_SHELL32_HANDLE=>Some("SHELL32.dll"),DIRECT_OLE32_HANDLE=>Some("OLE32.dll"),DIRECT_CNG_HANDLE=>Some("bcrypt.dll"),DIRECT_DWM_HANDLE=>Some("dwmapi.dll"),DIRECT_WINTRUST_HANDLE=>Some("WINTRUST.dll"),DIRECT_COMCTL_HANDLE=>Some("COMCTL32.dll"),DIRECT_UXTHEME_HANDLE=>Some("UxTheme.dll"),FULL4_IMM_HANDLE=>Some("IMM32.dll"),FULL4_MSIMG_HANDLE=>Some("MSIMG32.dll"),FULL4_DBGHELP_HANDLE=>Some("dbghelp.dll"),_=>None
}}
unsafe fn direct_ref(h:u64,pin:bool)->bool{
    let (r,p)=match h{
        DIRECT_KERNEL32_HANDLE=>(ptr::addr_of_mut!(DIRECT_KERNEL32_REFS),ptr::addr_of_mut!(DIRECT_KERNEL32_PINNED)),
        DIRECT_KERNELBASE_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>(),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>()),
        DIRECT_BCRYPT_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(1),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(1)),
        DIRECT_ADVAPI_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(2),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(2)),
        DIRECT_NTDLL_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(3),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(3)),
        DIRECT_WINMM_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(4),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(4)),
        DIRECT_VERSION_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(5),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(5)),
        DIRECT_GDI_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(6),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(6)),
        DIRECT_SHLWAPI_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(7),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(7)),
        DIRECT_USER32_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(8),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(8)),
        DIRECT_SHELL32_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(9),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(9)),
        DIRECT_OLE32_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(10),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(10)),
        DIRECT_CNG_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(11),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(11)),
        DIRECT_DWM_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(12),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(12)),
        DIRECT_WINTRUST_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(13),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(13)),
        DIRECT_COMCTL_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(14),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(14)),
        DIRECT_UXTHEME_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(15),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(15)),
        FULL4_IMM_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(16),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(16)),
        FULL4_MSIMG_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(17),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(17)),
        FULL4_DBGHELP_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(18),ptr::addr_of_mut!(DIRECT_OTHER_PINS).cast::<bool>().add(18)),
        _=>return false
    };
    let Some(next)=(*r).checked_add(1)else{return false;};*r=next;if pin{*p=true;}true
}
unsafe fn direct_library(v:u64,wide:bool,file:u64,flags:u32)->u64{
    DIRECT_LOAD_REQUESTS+=1;
    serial::metric("H5K: CHROME64_DLL_FLAGS=",flags as u64);
    let mut b=[0u8;260];let Some(n)=read_ascii(v,wide,&mut b)else{direct_set_error(87);serial::line("H5K: CHROME64_DLL_REQUEST_INVALID");return 0;};
    let name=&b[..n];
    serial::write("H5K: CHROME64_DLL_REQUEST|");serial::line(core::str::from_utf8(name).unwrap_or("?"));
    // Only safe search flags for this built-in namespace; no file handles,
    // alternate search paths, datafile mappings or DONT_RESOLVE_DLL_REFERENCES.
    if file!=0||flags&!0x1e00!=0{direct_set_error(87);return 0;}
    let h=direct_module_name(name);
    if h==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED{
        let Some(next)=DIRECT_CORE_REFS.checked_add(1)else{direct_set_error(8);return 0;};
        DIRECT_CORE_REFS=next;DIRECT_CORE_LOADS+=1;DIRECT_LOAD_SUCCESSES+=1;
        serial::line("H5K: CHROME64_CORE_REAL_LOADLIBRARY_OK");return h;
    }
    if direct_facade(h).is_none(){direct_set_error(126);serial::line("H5K: CHROME64_DLL_UNAVAILABLE");return 0;}
    if !direct_ref(h,false){direct_set_error(8);return 0;}
    DIRECT_LOAD_SUCCESSES+=1;h
}
unsafe fn direct_free_library(h:u64)->bool{
    if h==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED{
        // Keep the initialised core mapped for the lifetime of this bounded
        // process. A real zero-reference detach is not yet supported.
        if DIRECT_CORE_REFS>1{DIRECT_CORE_REFS-=1;return true;}
        if DIRECT_CORE_PIN{return true;}
        direct_set_error(50);return false;
    }
    let (r,p)=match h{
        DIRECT_KERNEL32_HANDLE=>(ptr::addr_of_mut!(DIRECT_KERNEL32_REFS),DIRECT_KERNEL32_PINNED),
        DIRECT_KERNELBASE_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>(),DIRECT_OTHER_PINS[0]),
        DIRECT_BCRYPT_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(1),DIRECT_OTHER_PINS[1]),
        DIRECT_ADVAPI_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(2),DIRECT_OTHER_PINS[2]),
        DIRECT_NTDLL_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(3),DIRECT_OTHER_PINS[3]),
        DIRECT_WINMM_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(4),DIRECT_OTHER_PINS[4]),
        DIRECT_VERSION_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(5),DIRECT_OTHER_PINS[5]),
        DIRECT_GDI_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(6),DIRECT_OTHER_PINS[6]),
        DIRECT_SHLWAPI_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(7),DIRECT_OTHER_PINS[7]),
        DIRECT_USER32_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(8),DIRECT_OTHER_PINS[8]),
        DIRECT_SHELL32_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(9),DIRECT_OTHER_PINS[9]),
        DIRECT_OLE32_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(10),DIRECT_OTHER_PINS[10]),
        DIRECT_CNG_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(11),DIRECT_OTHER_PINS[11]),
        DIRECT_DWM_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(12),DIRECT_OTHER_PINS[12]),
        DIRECT_WINTRUST_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(13),DIRECT_OTHER_PINS[13]),
        DIRECT_COMCTL_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(14),DIRECT_OTHER_PINS[14]),
        DIRECT_UXTHEME_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(15),DIRECT_OTHER_PINS[15]),
        FULL4_IMM_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(16),DIRECT_OTHER_PINS[16]),
        FULL4_MSIMG_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(17),DIRECT_OTHER_PINS[17]),
        FULL4_DBGHELP_HANDLE=>(ptr::addr_of_mut!(DIRECT_OTHER_REFS).cast::<u32>().add(18),DIRECT_OTHER_PINS[18]),
        _=>{direct_set_error(6);return false;}
    };
    if *r>1{*r-=1;true}else if p{true}else{direct_set_error(6);false}
}
unsafe fn direct_proc(h:u64,v:u64)->u64{
    if direct_facade(h).is_none()&&h!=DIRECT_BASE&&!(h==DIRECT_SHARED_BASE&&DIRECT_SHARED_ATTACHED)&&!(h==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED){direct_set_error(6);return 0;}
    let mut b=[0u8;256];
    let by_ord=v!=0&&v<=65535;
    let name=if by_ord{""}else{
        let Some(n)=read_ascii(v,false,&mut b)else{direct_set_error(127);return 0;};
        let Ok(name)=core::str::from_utf8(&b[..n])else{direct_set_error(127);return 0;};name
    };
    serial::write("H5K: CHROME64_DYNAMIC_REQUEST|");
    serial::write(direct_facade(h).unwrap_or(if h==DIRECT_CORE_BASE{"chrome.dll"}else if DIRECT_COMPANION_PROBE||h==DIRECT_SHARED_BASE{"chrome_elf.dll"}else{"chrome.exe"}));serial::write("|");
    if by_ord{serial::metric("ordinal=",v);}else{serial::line(name);}
    let resolved=if let Some(dll)=direct_facade(h){
        if by_ord{if h==DIRECT_COMCTL_HANDLE&&(410..=413).contains(&v){Some(DIRECT_STUB+(438+v-410)*16)}else if h==DIRECT_COMCTL_HANDLE&&v==17{Some(DIRECT_STUB+523*16)}else if h==DIRECT_COMCTL_HANDLE&&v==381{Some(DIRECT_STUB+534*16)}else if h==DIRECT_COMCTL_HANDLE&&v==380{Some(DIRECT_STUB+535*16)}else{None}}else{direct_api(dll,name).map(|i|DIRECT_STUB+i as u64*16)}
    }else{
        let (src,n)=if h==DIRECT_CORE_BASE{DIRECT_CORE_SOURCE}else if DIRECT_COMPANION_PROBE||h==DIRECT_SHARED_BASE{DIRECT_ELF_SOURCE}else if NATIVE_EDITOR_ACTIVE{NATIVE_EDITOR_SOURCE}else{DIRECT_SOURCE};
        if src.is_null(){None}else{
            let bytes=core::slice::from_raw_parts(src,n);
            let read=|off:u64,out:&mut[u8]|->Result<(),&'static str>{
                let p=usize::try_from(off).map_err(|_|"direct export offset")?;
                let end=p.checked_add(out.len()).ok_or("direct export overflow")?;
                out.copy_from_slice(bytes.get(p..end).ok_or("direct export bounds")?);Ok(())
            };
            crate::pe64_pages::Plan::open(n as u64,read).ok().and_then(|plan|{
                let symbol=if by_ord{crate::pe64_pages::ExportSymbol::Ordinal(v as u32)}else{crate::pe64_pages::ExportSymbol::Name(name)};
                plan.resolve_export(symbol,read).ok().map(|r|h+r as u64).filter(|a|direct_callback_valid(*a))
            })
        }
    };
    if let Some(address)=resolved{
        if h==DIRECT_CORE_BASE&&!by_ord&&name=="ChromeMain"{
            DIRECT_CORE_MAIN_RESOLVED=address;
            serial::metric("H5K: CHROME64_CORE_REAL_CHROMEMAIN_EXPORT=",address-DIRECT_CORE_BASE);
        }
        DIRECT_DYNAMIC_SUCCESSES+=1;address
    }
    else{direct_set_error(127);0}
}
unsafe fn direct_module_ex(flags:u32,v:u64,out:u64,wide:bool)->bool{
    // PIN, UNCHANGED_REFCOUNT and FROM_ADDRESS; reject contradictory flags.
    if flags&!7!=0||flags&3==3||phys(out,8,true).is_none(){direct_set_error(87);return false;}
    let h=if flags&4!=0{
        if DIRECT_CORE_ATTACHED&&v>=DIRECT_CORE_BASE&&v-DIRECT_CORE_BASE<DIRECT_CORE_BACKING.1 as u64&&direct_callback_valid(v){DIRECT_CORE_BASE}
        else if DIRECT_SHARED_ATTACHED&&v>=DIRECT_SHARED_BASE&&v-DIRECT_SHARED_BASE<DIRECT_SHARED_BACKING.1 as u64&&direct_callback_valid(v){DIRECT_SHARED_BASE}
        else if direct_callback_valid(v)&&v>=DIRECT_BASE&&v-DIRECT_BASE<DIRECT_BACKING.1 as u64{DIRECT_BASE}
        else if v>=DIRECT_STUB&&v<DIRECT_STUB+DIRECT_NAMES.len()as u64*16{match (v-DIRECT_STUB)/16{53=>DIRECT_BCRYPT_HANDLE,172..=193|248..=259|405..=413|524..=525=>DIRECT_ADVAPI_HANDLE,194..=204=>DIRECT_NTDLL_HANDLE,207..=210=>DIRECT_WINMM_HANDLE,226..=234=>DIRECT_VERSION_HANDLE,268..=273=>DIRECT_GDI_HANDLE,278..=288=>DIRECT_SHLWAPI_HANDLE,296..=301|320..=341|370..=371=>DIRECT_USER32_HANDLE,302..=311|504..=511|520..=521|538..=539|577..=587|685..=686=>DIRECT_GDI_HANDLE,347..=355|358=>DIRECT_SHELL32_HANDLE,356..=357|474..=479|496..=497=>DIRECT_OLE32_HANDLE,382..=389=>DIRECT_CNG_HANDLE,390..=393=>DIRECT_DWM_HANDLE,394..=396=>DIRECT_SHLWAPI_HANDLE,398..=404|416..=437|442..=473|480..=495|512..=515|536..=537|547..=576|588..=628|636..=675=>DIRECT_USER32_HANDLE,414..=415=>DIRECT_WINTRUST_HANDLE,438..=441|522..=523|526..=535|629..=635=>DIRECT_COMCTL_HANDLE,498..=503|687=>DIRECT_UXTHEME_HANDLE,688..=706=>DIRECT_USER32_HANDLE,707..=727=>DIRECT_GDI_HANDLE,734..=736=>DIRECT_SHLWAPI_HANDLE,737..=760=>DIRECT_USER32_HANDLE,777..=782=>DIRECT_GDI_HANDLE,783..=784=>DIRECT_OLE32_HANDLE,785=>DIRECT_ADVAPI_HANDLE,786|814..=821=>DIRECT_COMCTL_HANDLE,787..=798=>DIRECT_UXTHEME_HANDLE,799..=807=>FULL4_IMM_HANDLE,808..=813=>DIRECT_ADVAPI_HANDLE,822..=824=>DIRECT_SHELL32_HANDLE,825=>FULL4_MSIMG_HANDLE,826=>FULL4_DBGHELP_HANDLE,834..=836=>DIRECT_USER32_HANDLE,_=>DIRECT_KERNEL32_HANDLE}}
        else{0}
    }else{direct_module(v,wide)};
    if h==0{direct_set_error(126);return false;}
    if direct_facade(h).is_some()&&flags&2==0{
        if !direct_ref(h,flags&1!=0){direct_set_error(8);return false;}
    }else if h==DIRECT_CORE_BASE&&flags&2==0{
        let Some(next)=DIRECT_CORE_REFS.checked_add(1)else{direct_set_error(8);return false;};
        DIRECT_CORE_REFS=next;if flags&1!=0{DIRECT_CORE_PIN=true;}
    }else if (h==DIRECT_BASE||h==DIRECT_SHARED_BASE)&&flags&2==0{direct_set_error(50);return false;}
    write64(out,h)
}
unsafe fn direct_loader_reset(){
    (&mut *ptr::addr_of_mut!(FULL3_ENV)).clear();
    (&mut *ptr::addr_of_mut!(DIRECT_GLOBAL)).clear();DIRECT_GLOBAL_NEXT=1;
    DIRECT_PE_RESOURCES=[EMPTY_PE_RESOURCE;128];
    direct_user_reset();
    direct_threads_reset();
    DIRECT_PATH_REMOVE_OK=0;DIRECT_BACKTRACE_OK=0;DIRECT_BACKTRACE_MAX=0;
    (&mut *ptr::addr_of_mut!(DIRECT_BITMAPS)).clear();DIRECT_BITMAP_NEXT=BITMAP_BASE+1;
    (&mut *ptr::addr_of_mut!(DIRECT_GDI)).clear();DIRECT_GDI_OK=0;DIRECT_FONT_CALLS=0;DIRECT_FONT_CREATED=0;DIRECT_TEXT_METRICS_OK=0;DIRECT_TEXT_EXTENTS_OK=0;DIRECT_FORMAT_OK=0;DIRECT_FONT_ENUM_DEPTH=0;DIRECT_FONT_ENUM_FRAMES=[EMPTY_FONT_ENUM;4];DIRECT_FONT_ENUM_OK=0;DIRECT_FONT_ENUM_CALLBACKS=0;DIRECT_INIT_ONCE_OK=0;DIRECT_ONCE_PENDING=[None;8];
    DIRECT_KERNEL32_REFS=1;DIRECT_KERNEL32_PINNED=false;
    DIRECT_OTHER_REFS=[1;19];DIRECT_OTHER_PINS=[false;19];DIRECT_TRUST_CALLS=0;DIRECT_TRUST_REFUSALS=0;DIRECT_DWM_OK=0;DIRECT_COLOR_OK=0;DIRECT_MULDIV_OK=0;DIRECT_MONITOR_OK=0;direct_cng_reset();DIRECT_SHELL_OK=0;DIRECT_SHELL_TASK=[(0,None);64];DIRECT_COPY_ATTEMPTS=0;DIRECT_COPY_OK=0;DIRECT_FILE_INHERIT=[false;32];DIRECT_CONFIG_READ_BYTES=0;DIRECT_TZ_OK=0;DIRECT_DATE_FORMAT_OK=0;DIRECT_TIME_FORMAT_OK=0;direct_exception_reset();
    DIRECT_VERSION_CALLS=0;DIRECT_VERSION_SUCCESSES=0;
    DIRECT_PRODUCT_CALLS=0;DIRECT_PRODUCT_OK=0;DIRECT_ACL_OK=0;DIRECT_MAPPING_OK=0;DIRECT_SID_ALLOCS=[0;64];DIRECT_TOKEN_OK=0;TOKENS=[EMPTY_TOKEN;16];
    DIRECT_TIMER_CALLS=0;DIRECT_TIMER_PERIODS=[0;991];
    DIRECT_CORE_ATTACHED=false;DIRECT_CORE_REFS=0;DIRECT_CORE_PIN=false;DIRECT_CORE_LOADS=0;DIRECT_CORE_MAIN_RESOLVED=0;DIRECT_CORE_LAUNCH_ACTIVE=false;DIRECT_CORE_LAUNCH_CALLS=0;
    DIRECT_CWD=crate::trialfs::Path::empty();DIRECT_CWD_CALLS=0;
    LIVE_REG=None;DIRECT_REG_CALLS=0;DIRECT_REG_GET_CALLS=0;DIRECT_REG_GET_OK=0;DIRECT_USER_PATH_OK=0;DIRECT_NT_LAST=0;DIRECT_RTL_STRINGS=[0;16];DIRECT_EXCEPTION_FILTER=0;DIRECT_FILTER_CALLS=0;
    DIRECT_LOAD_REQUESTS=0;DIRECT_LOAD_SUCCESSES=0;DIRECT_DYNAMIC_SUCCESSES=0;DIRECT_RANDOM_BYTES=0;
    DIRECT_SRW_CALLS=0;DIRECT_SRW_ACQUIRES=0;
    DIRECT_STD=[3,1,2];DIRECT_STD_MODE=[7,3,3];DIRECT_STD_OPEN=[true;3];DIRECT_STD_CALLS=0;DIRECT_STD_VALID=0;DIRECT_CP_OK=0;DIRECT_SLIST_OK=0;DIRECT_ERROR_MODE=0;DIRECT_ENV_BLOCKS=[(0,false);16];
}
unsafe fn direct_loader_fixture()->bool{
    let a=STACK+0x300;let b=STACK+0x340;let w=STACK+0x380;let out=STACK+0x3c0;
    let Some(p)=phys(a,192,true)else{return false;};ptr::write_bytes(p,0,192);
    ptr::copy_nonoverlapping(b"kernel32.dll\0".as_ptr(),p,13);
    ptr::copy_nonoverlapping(b"GetProcessHeap\0".as_ptr(),p.add(64),15);
    for(i,c)in "kernel32.dll".encode_utf16().enumerate(){ptr::write_unaligned(p.add(128+i*2).cast::<u16>(),c);}
    let mut ok=direct_module(a,false)==DIRECT_KERNEL32_HANDLE&&direct_module(0,true)==DIRECT_BASE;
    ok&=direct_library(w,true,0,0x800)==DIRECT_KERNEL32_HANDLE&&DIRECT_KERNEL32_REFS==2;
    ok&=direct_proc(DIRECT_KERNEL32_HANDLE,b)==DIRECT_STUB+33*16;
    ok&=direct_free_library(DIRECT_KERNEL32_HANDLE)&&DIRECT_KERNEL32_REFS==1;
    ok&=!direct_free_library(DIRECT_KERNEL32_HANDLE)&&LAST==6;
    ok&=direct_proc(DIRECT_KERNEL32_HANDLE,1)==0&&LAST==127;
    ok&=direct_library(w,true,1,0)==0&&LAST==87;
    ok&=direct_module_ex(2,w,out,true)&&phys(out,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==DIRECT_KERNEL32_HANDLE);
    ok&=!direct_module_ex(3,w,out,true)&&!direct_module_ex(2,w,u64::MAX,true);
    ptr::write_bytes(p,0,192);ptr::copy_nonoverlapping(b"chrome.dll\0".as_ptr(),p,11);
    ok&=direct_library(a,false,0,0)==0&&LAST==126;
    ptr::write_bytes(p,0,192);ptr::copy_nonoverlapping(b"api-ms-win-core-fibers-l1-1-2\0".as_ptr(),p,30);
    ptr::copy_nonoverlapping(b"FlsAlloc\0".as_ptr(),p.add(64),9);
    ok&=direct_library(a,false,0,0x800)==DIRECT_KERNELBASE_HANDLE&&direct_proc(DIRECT_KERNELBASE_HANDLE,b)==DIRECT_STUB+20*16;
    ok&=direct_free_library(DIRECT_KERNELBASE_HANDLE)&&DIRECT_OTHER_REFS[0]==1;
    ptr::write_bytes(p,0,192);ptr::copy_nonoverlapping(b"bcryptprimitives.dll\0".as_ptr(),p,21);
    ptr::copy_nonoverlapping(b"ProcessPrng\0".as_ptr(),p.add(64),12);
    ok&=direct_library(a,false,0,0)==DIRECT_BCRYPT_HANDLE&&direct_proc(DIRECT_BCRYPT_HANDLE,b)==DIRECT_STUB+53*16;
    ok&=direct_proc(DIRECT_KERNEL32_HANDLE,b)==0&&direct_free_library(DIRECT_BCRYPT_HANDLE);
    ok&=direct_prng(u64::MAX,0)&&!direct_prng(u64::MAX,32)&&!direct_prng(a,65537);
    ptr::write_bytes(p,0xa5,32);
    let random_ok=direct_prng(a,32);
    if random_ok{ok&=crate::security::entropy_status()!=0&&DIRECT_RANDOM_BYTES==32;}
    else{ok&=core::slice::from_raw_parts(p,32).iter().all(|&b|b==0);}
    ptr::write_bytes(p,0,192);let _=write64(out,0);
    direct_loader_reset();direct_set_error(0);ok
}
unsafe fn direct_vm_fixture()->bool{
    let out=STACK+0x200;let info=STACK+0x210;
    let at=direct_virtual_alloc(0,8192,0x2000,4);
    let mut ok=at==DIRECT_VM_BASE&&phys(at,1,true).is_none();
    ok&=direct_virtual_query(at,info,48)==48&&phys(info+32,4,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u32>())==0x2000);
    ok&=direct_virtual_alloc(at,8192,0x1000,4)==at&&write64(at,0x12345678);
    ok&=direct_protect(at+10,8,2,out)&&phys(out,4,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u32>())==4);
    ok&=phys(at,1,false).is_some()&&phys(at,1,true).is_none()&&phys(at+4096,1,true).is_some();
    ok&=!direct_protect(at,4096,0x40,out)&&!direct_protect(at,4096,4,u64::MAX);
    ok&=direct_protect(at,4096,1,out)&&phys(at,1,false).is_none();
    ok&=direct_protect(at,4096,4,out)&&phys(at,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0x12345678);
    ok&=direct_virtual_free(at,4096,0x4000)&&phys(at,1,false).is_none();
    ok&=direct_virtual_alloc(at,4096,0x1000,4)==at&&phys(at,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0);
    ok&=!direct_virtual_free(at+4096,0,0x8000)&&direct_virtual_free(at,0,0x8000)&&phys(at,1,false).is_none();
    let h=direct_heap_alloc(32);ok&=h!=0&&write64(h,0x98765432);
    let h2=direct_heap_realloc(h,128,0);ok&=h2!=0&&phys(h2,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0x98765432);
    ok&=direct_heap_size(h).is_none()&&direct_heap_size(h2).is_some_and(|n|n>=128)&&release(h2);
    DIRECT_PROTECT_OK=0;direct_set_error(0);direct_vm_reset();ok
}
// Exercise the large reservation in the actual CPU page tables, not just
// the kernel's bookkeeping. The RX trampoline writes and reads the high
// committed page from CPL3 and returns through the exact existing exit gate.
unsafe fn direct_high_fixture()->bool{
    let span=64u64*1024*1024*1024;
    let fixed=0x0000200000000000u64;
    let at=direct_virtual_alloc(fixed,span,0x2000,1);
    let info=STACK+0x210;let out=STACK+0x200;
    let target=at+0x200000;
    let root=cpu::cr3();
    let mut ok=at==fixed&&DIRECT_HIGH_RAW.is_null()&&DIRECT_HIGH_USED==0&&phys(at,1,false).is_none();
    ok&=direct_virtual_query(at,info,48)==48&&phys(info+24,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==span);
    ok&=direct_virtual_alloc(target,8192,0x1000,4)==target&&DIRECT_HIGH_COMMITS==2;
    if ok{
        let mut code=alloc::vec![0x48u8,0xb8];code.extend_from_slice(&target.to_le_bytes());
        // mov dword ptr [rax],0x13579bdf; mov eax,[rax]; ret
        code.extend_from_slice(&[0xc7,0x00,0xdf,0x9b,0x57,0x13,0x8b,0x00,0xc3]);
        ptr::copy_nonoverlapping(code.as_ptr(),ptr::addr_of_mut!(DATA.0).cast::<u8>().add(0x3700),code.len());
        DIRECT_ATTACH_ACTIVE=true;EXIT=0;
        let status=enter(AUX+0x3700,100);
        DIRECT_ATTACH_ACTIVE=false;
        ok&=status==1&&EXIT==0x13579bdf&&cpu::cr3()==root&&phys(target,4,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u32>())==0x13579bdf);
        serial::metric("H5K: CHROME64_HIGH_CPL3_STATUS=",status);
        if ok{serial::line("H5K: CHROME64_HIGH_CPL3_RW_OK");}
    }
    ok&=direct_protect(target,4096,2,out)&&phys(target,1,true).is_none()&&phys(target+4096,1,true).is_some();
    ok&=direct_virtual_query(target,info,48)==48&&phys(info+32,4,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u32>())==0x1000);
    ok&=direct_virtual_query(target+8192,info,48)==48&&phys(info+24,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==span-0x202000);
    ok&=direct_virtual_free(target,8192,0x4000)&&phys(target,1,false).is_none();
    ok&=direct_virtual_alloc(target,4096,0x1000,4)==target&&phys(target,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0);
    ok&=direct_virtual_free(at,0,0x8000)&&phys(target,1,false).is_none();
    let top=direct_virtual_alloc(0,span,0x102000,1);
    ok&=top==DIRECT_HIGH_END-span&&direct_virtual_free(top,0,0x8000);
    serial::metric("H5K: CHROME64_HIGH_FIXTURE_RESERVATION_BYTES=",span);
    direct_vm_reset();DIRECT_PROTECT_OK=0;direct_set_error(0);ok
}
// CNG hash providers are private typed handles. No unimplemented crypto
// operation is reported as successful; no synthetic entropy.
use crate::compat_hash::{Algorithm as CngAlgorithm,HashState as CngHashState};
struct CngProvider{handle:u64,alg:Option<CngAlgorithm>,flags:u32}
struct CngHash{handle:u64,alg:CngAlgorithm,digest:Option<CngHashState>,reusable:bool}
static mut DIRECT_CNG_PROVIDERS:alloc::vec::Vec<CngProvider>=alloc::vec::Vec::new();
static mut DIRECT_CNG_HASHES:alloc::vec::Vec<CngHash>=alloc::vec::Vec::new();
static mut DIRECT_CNG_NEXT:u64=0x49700000;
static mut DIRECT_CNG_OK:u64=0;
const CNG_INVALID:u32=0xc000000d;
const CNG_HANDLE:u32=0xc0000008;
const CNG_UNSUPPORTED:u32=0xc00000bb;
const CNG_SMALL:u32=0xc0000023;
const CNG_NOMEM:u32=0xc0000017;
unsafe fn direct_cng_reset(){
    (&mut *ptr::addr_of_mut!(DIRECT_CNG_PROVIDERS)).clear();(&mut *ptr::addr_of_mut!(DIRECT_CNG_HASHES)).clear();
    DIRECT_CNG_NEXT=0x49700000;DIRECT_CNG_OK=0;
}
unsafe fn direct_cng_token()->Result<u64,u32>{let h=DIRECT_CNG_NEXT;DIRECT_CNG_NEXT=h.checked_add(1).ok_or(CNG_NOMEM)?;Ok(h)}
unsafe fn direct_cng_open(out:u64,name:u64,implementation:u64,flags:u32)->Result<(),u32>{
    if phys(out,8,true).is_none(){return Err(CNG_INVALID);}
    let mut b=[0u8;32];let n=read_ascii(name,true,&mut b).ok_or(CNG_INVALID)?;
    if NATIVE_EDITOR_ACTIVE{serial::write("H5K: DIRECT_CNG_ALGORITHM|");serial::line(core::str::from_utf8(&b[..n]).unwrap_or("?"));serial::metric("H5K: DIRECT_CNG_OPEN_FLAGS=",flags as u64);}
    if implementation!=0{
        let mut provider=[0u8;64];let n=read_ascii(implementation,true,&mut provider).ok_or(CNG_INVALID)?;
        if NATIVE_EDITOR_ACTIVE{serial::write("H5K: DIRECT_CNG_IMPLEMENTATION|");serial::line(core::str::from_utf8(&provider[..n]).unwrap_or("?"));}
        if &provider[..n]!=b"Microsoft Primitive Provider"{return Err(CNG_UNSUPPORTED);}
    }
    // HMAC (8) and reusable digest (0x20) are real supported semantics.
    if flags&!0x28!=0{return Err(CNG_UNSUPPORTED);}
    let alg=if &b[..n]==b"RNG"{if flags!=0{return Err(CNG_UNSUPPORTED);}None}else{Some(CngAlgorithm::parse(&b[..n]).ok_or(CNG_UNSUPPORTED)?)};
    let providers=&mut *ptr::addr_of_mut!(DIRECT_CNG_PROVIDERS);
    if providers.len()>=32||providers.try_reserve(1).is_err(){return Err(CNG_NOMEM);}
    let h=direct_cng_token()?;providers.push(CngProvider{handle:h,alg,flags});write64(out,h);Ok(())
}
unsafe fn direct_cng_property(h:u64,name:u64,out:u64,cap:u32,result:u64,flags:u32)->Result<(),u32>{
    if flags!=0||phys(result,4,true).is_none(){return Err(CNG_INVALID);}
    let a=if let Some(p)=(&*ptr::addr_of!(DIRECT_CNG_PROVIDERS)).iter().find(|p|p.handle==h){p.alg}else if let Some(p)=(&*ptr::addr_of!(DIRECT_CNG_HASHES)).iter().find(|p|p.handle==h){Some(p.alg)}else{return Err(CNG_HANDLE);};
    let a=a.ok_or(CNG_UNSUPPORTED)?;let mut b=[0;64];let n=read_ascii(name,true,&mut b).ok_or(CNG_INVALID)?;
    let value=match &b[..n]{b"ObjectLength"=>256,b"HashDigestLength"=>a.len()as u32,b"HashBlockLength"=>64,_=>return Err(CNG_UNSUPPORTED)};
    write32(result,4);if out==0{return Ok(());}if cap<4{return Err(CNG_SMALL);}
    if !write32(out,value){return Err(CNG_INVALID);}Ok(())
}
unsafe fn direct_cng_create(h:u64,out:u64,object:u64,len:u32,secret:u64,secret_len:u32,flags:u32)->Result<(),u32>{
    if flags&!0x20!=0{return Err(CNG_UNSUPPORTED);}
    if phys(out,8,true).is_none()||object==0&&len!=0||object!=0&&(len<256||phys(object,len as usize,true).is_none()){return Err(CNG_INVALID);}
    let p=(&*ptr::addr_of!(DIRECT_CNG_PROVIDERS)).iter().find(|p|p.handle==h).ok_or(CNG_HANDLE)?;
    let alg=p.alg.ok_or(CNG_UNSUPPORTED)?;
    let reusable=(p.flags|flags)&0x20!=0;
    let key=if p.flags&8!=0{
        if secret_len>1024*1024{return Err(CNG_INVALID);}
        if secret_len==0{Some(&[][..])}else{let raw=phys(secret,secret_len as usize,false).ok_or(CNG_INVALID)?;Some(core::slice::from_raw_parts(raw,secret_len as usize))}
    }else{if secret!=0||secret_len!=0{return Err(CNG_INVALID);}None};
    let hashes=&mut *ptr::addr_of_mut!(DIRECT_CNG_HASHES);if hashes.len()>=64||hashes.try_reserve(1).is_err(){return Err(CNG_NOMEM);}
    let handle=direct_cng_token()?;hashes.push(CngHash{handle,alg,digest:Some(CngHashState::new(alg,key)),reusable});write64(out,handle);Ok(())
}
unsafe fn direct_cng_update(h:u64,input:u64,n:u32,flags:u32)->Result<(),u32>{
    if flags!=0{return Err(CNG_INVALID);}
    let p=(&mut *ptr::addr_of_mut!(DIRECT_CNG_HASHES)).iter_mut().find(|p|p.handle==h).ok_or(CNG_HANDLE)?;
    let d=p.digest.as_mut().ok_or(CNG_HANDLE)?;
    if n!=0{let raw=phys(input,n as usize,false).ok_or(CNG_INVALID)?;d.update(core::slice::from_raw_parts(raw,n as usize));}Ok(())
}
unsafe fn direct_cng_finish(h:u64,out:u64,n:u32,flags:u32)->Result<(),u32>{
    if flags!=0{return Err(CNG_INVALID);}
    let p=(&mut *ptr::addr_of_mut!(DIRECT_CNG_HASHES)).iter_mut().find(|p|p.handle==h).ok_or(CNG_HANDLE)?;
    if n as usize!=p.alg.len(){return Err(CNG_INVALID);}
    let raw=phys(out,n as usize,true).ok_or(CNG_INVALID)?;
    let digest=p.digest.as_mut().ok_or(CNG_HANDLE)?.finish();if !p.reusable{p.digest=None;}ptr::copy_nonoverlapping(digest.as_ptr(),raw,n as usize);Ok(())
}
unsafe fn direct_cng_close(h:u64,hash:bool)->Result<(),u32>{
    if hash{let v=&mut *ptr::addr_of_mut!(DIRECT_CNG_HASHES);let i=v.iter().position(|p|p.handle==h).ok_or(CNG_HANDLE)?;v.remove(i);}
    else{let v=&mut *ptr::addr_of_mut!(DIRECT_CNG_PROVIDERS);let i=v.iter().position(|p|p.handle==h).ok_or(CNG_HANDLE)?;v.remove(i);}Ok(())
}
unsafe fn direct_cng_api(id:usize,f:&Frame,x:u64)->Result<(),u32>{
    match id{
        382=>direct_cng_open(x,f.rdx,f.r8,f.r9 as u32),
        383=>direct_cng_property(x,f.rdx,f.r8,f.r9 as u32,arg(f,40).ok_or(CNG_INVALID)?,arg(f,48).ok_or(CNG_INVALID)? as u32),
        384=>if f.rdx as u32==0{direct_cng_close(x,false)}else{Err(CNG_INVALID)},
        385=>direct_cng_close(x,true),
        386=>direct_cng_create(x,f.rdx,f.r8,f.r9 as u32,arg(f,40).ok_or(CNG_INVALID)?,arg(f,48).ok_or(CNG_INVALID)? as u32,arg(f,56).ok_or(CNG_INVALID)? as u32),
        387=>direct_cng_update(x,f.rdx,f.r8 as u32,f.r9 as u32),
        388=>direct_cng_finish(x,f.rdx,f.r8 as u32,f.r9 as u32),
        389=>{if !(x==0&&f.r9 as u32==2||f.r9 as u32==0&&(&*ptr::addr_of!(DIRECT_CNG_PROVIDERS)).iter().any(|p|p.handle==x&&p.alg.is_none())){return Err(CNG_INVALID);}if direct_prng(f.rdx,f.r8 as u32 as u64){Ok(())}else{Err(0xc0000001)}},
        _=>Err(CNG_UNSUPPORTED)
    }
}
unsafe fn direct_cng_fixture()->bool{
    let a=STACK+0x1800;let Some(p)=phys(a,512,true)else{return false;};ptr::write_bytes(p,0,512);
    let mut ok=true;
    for (name,expect) in [(b"MD5".as_slice(),b"\x90\x01\x50\x98\x3c\xd2\x4f\xb0\xd6\x96\x3f\x7d\x28\xe1\x7f\x72".as_slice()),(b"SHA1".as_slice(),b"\xa9\x99\x3e\x36\x47\x06\x81\x6a\xba\x3e\x25\x71\x78\x50\xc2\x6c\x9c\xd0\xd8\x9d".as_slice()),(b"SHA256".as_slice(),b"\xba\x78\x16\xbf\x8f\x01\xcf\xea\x41\x41\x40\xde\x5d\xae\x22\x23\xb0\x03\x61\xa3\x96\x17\x7a\x9c\xb4\x10\xff\x61\xf2\x00\x15\xad".as_slice())]{
        if direct_string(a,32,name,true,false)==0||direct_cng_open(a+64,a,0,0).is_err(){return false;}
        let h=ptr::read_unaligned(p.add(64).cast::<u64>());
        direct_string(a,32,b"HashDigestLength",true,false);
        ok&=direct_cng_property(h,a,a+80,4,a+84,0).is_ok()&&ptr::read_unaligned(p.add(80).cast::<u32>())as usize==expect.len();
        if direct_cng_create(h,a+72,a+128,256,0,0,0).is_err(){return false;}
        let hash=ptr::read_unaligned(p.add(72).cast::<u64>());ptr::copy_nonoverlapping(b"abc".as_ptr(),p.add(96),3);
        ok&=direct_cng_update(hash,a+96,1,0).is_ok()&&direct_cng_update(hash,a+97,2,0).is_ok();
        ok&=direct_cng_finish(hash,a+400,expect.len()as u32,0).is_ok()&&core::slice::from_raw_parts(p.add(400),expect.len())==expect;
        ok&=direct_cng_finish(hash,a+400,expect.len()as u32,0)==Err(CNG_HANDLE)&&direct_cng_close(hash,true).is_ok()&&direct_cng_close(hash,true)==Err(CNG_HANDLE)&&direct_cng_close(h,false).is_ok();
    }
    // HMAC-SHA256 RFC 4231 case 1, including a real reusable reset.
    direct_string(a,32,b"SHA256",true,false);
    if direct_cng_open(a+64,a,0,0x28).is_err(){return false;}
    let h=ptr::read_unaligned(p.add(64).cast::<u64>());ptr::write_bytes(p.add(96),0x0b,20);
    if direct_cng_create(h,a+72,a+128,256,a+96,20,0).is_err(){return false;}
    let hash=ptr::read_unaligned(p.add(72).cast::<u64>());
    ptr::copy_nonoverlapping(b"Hi There".as_ptr(),p.add(384),8);
    let expected=b"\xb0\x34\x4c\x61\xd8\xdb\x38\x53\x5c\xa8\xaf\xce\xaf\x0b\xf1\x2b\x88\x1d\xc2\x00\xc9\x83\x3d\xa7\x26\xe9\x37\x6c\x2e\x32\xcf\xf7";
    for _ in 0..2{ok&=direct_cng_update(hash,a+384,8,0).is_ok()&&direct_cng_finish(hash,a+400,32,0).is_ok()&&core::slice::from_raw_parts(p.add(400),32)==expected;}
    ok&=direct_cng_close(hash,true).is_ok()&&direct_cng_close(h,false).is_ok();
    if ok{serial::line("H5K: NOTEPADPP_CNG_HMAC_REUSE_OK");}
    ptr::write_bytes(p,0,512);direct_cng_reset();ok
}
unsafe fn direct_prng(v:u64,n:u64)->bool{
    if n==0{return true;}
    if n>65536{return false;}
    let Some(p)=phys(v,n as usize,true)else{return false;};
    let out=core::slice::from_raw_parts_mut(p,n as usize);
    if crate::security::random(out){DIRECT_RANDOM_BYTES+=n;true}else{out.fill(0);false}
}
// Windows x64 SRWLOCK is a pointer-sized opaque word. Support the
// uncontended Windows fast-path representation (locked bit 0, shared count
// at bit 4); unknown waiter/contended encodings never become successes.
// Only one guest thread exists here, so blocking contention cannot proceed.
unsafe fn direct_srw(v:u64,op:u8)->Option<u64>{
    if v%8!=0{return None;}
    let p=phys(v,8,true)?.cast::<u64>();
    let old=p.read();
    if op==0{p.write(0);DIRECT_SRW_CALLS+=1;return Some(0);}
    let shared=old>=17&&old&15==1;
    if old!=0&&old!=1&&!shared{return None;}
    let next=match op{
        1|3=>if old==0{1}else if op==3{DIRECT_SRW_CALLS+=1;return Some(0);}else{return None;},
        2=>if old==1{0}else{return None;},
        4|6=>if old==1{
            if op==6{DIRECT_SRW_CALLS+=1;return Some(0);}else{return None;}
        }else if old==0{17}else{old.checked_add(16)?},
        5=>if shared{if old==17{0}else{old-16}}else{return None;},
        _=>return None
    };
    p.write(next);
    DIRECT_SRW_CALLS+=1;
    if matches!(op,1|3|4|6){DIRECT_SRW_ACQUIRES+=1;}
    Some(if matches!(op,3|6){1}else{0})
}
unsafe fn direct_cv(v:u64,init:bool)->bool{
    if v%8!=0{return false;}
    let Some(p)=phys(v,8,true)else{return false;};
    if init{ptr::write_unaligned(p.cast::<u64>(),0);true}
    else{ptr::read_unaligned(p.cast::<u64>())==0} // no waiter in this single-thread session
}
unsafe fn direct_cv_sleep(cv:u64,lock:u64,timeout:u32,flags:u32)->Option<u64>{
    if cv==lock||flags&!1!=0||!direct_cv(cv,false){return None;}
    // No scheduler or other runnable thread: only immediate timeout is
    // representable. Preserve the owned lock exactly (release/reacquire).
    if timeout!=0{return None;}
    let p=phys(lock,8,true)?;if lock%8!=0{return None;}
    let old=ptr::read_unaligned(p.cast::<u64>());
    if flags==0&&old!=1||flags==1&&(old<17||old&15!=1){return None;}
    if flags==0{direct_srw(lock,2)?;direct_srw(lock,1)?;}
    else{direct_srw(lock,5)?;direct_srw(lock,4)?;}
    direct_set_error(1460);Some(0)
}
unsafe fn direct_wait_address(v:u64,compare:u64,n:u64,timeout:u32)->Option<u64>{
    if !matches!(n,1|2|4|8)||v%n!=0{direct_set_error(87);return Some(0);}
    let Some(a)=phys(v,n as usize,false)else{direct_set_error(998);return Some(0);};
    let Some(b)=phys(compare,n as usize,false)else{direct_set_error(998);return Some(0);};
    if core::slice::from_raw_parts(a,n as usize)!=core::slice::from_raw_parts(b,n as usize){return Some(1);}
    if timeout==0{direct_set_error(1460);return Some(0);}
    None // real sleeping requires a multi-thread scheduler
}
unsafe fn direct_sync_fixture()->bool{
    let at=STACK+0x480;let cv=at+8;let cmp=at+16;
    let Some(p)=phys(at,24,true)else{return false;};
    ptr::write_bytes(p,0,24);
    let mut ok=direct_srw(at,3)==Some(1)&&direct_srw(at,3)==Some(0)&&direct_srw(at,6)==Some(0);
    ok&=direct_srw(at,1).is_none()&&direct_srw(at,5).is_none()&&direct_srw(at,2)==Some(0);
    ok&=direct_srw(at,4)==Some(0)&&direct_srw(at,6)==Some(1)&&direct_srw(at,3)==Some(0);
    ok&=ptr::read_unaligned(p.cast::<u64>())==33&&direct_srw(at,5)==Some(0)&&direct_srw(at,5)==Some(0);
    ok&=ptr::read_unaligned(p.cast::<u64>())==0&&direct_srw(at,2).is_none();
    ok&=write64(at,17)&&direct_srw(at,5)==Some(0); // real inline fast path interoperability
    ok&=write64(at,3)&&direct_srw(at,3).is_none()&&direct_srw(at,0)==Some(0);
    ok&=direct_srw(at+1,3).is_none()&&direct_srw(u64::MAX-7,3).is_none();
    ok&=direct_cv(cv,true)&&direct_cv(cv,false)&&direct_srw(at,1)==Some(0);
    ok&=direct_cv_sleep(cv,at,0,0)==Some(0)&&LAST==1460&&ptr::read_unaligned(p.cast::<u64>())==1;
    ok&=direct_cv_sleep(cv,at,1,0).is_none()&&direct_srw(at,2)==Some(0);
    ok&=write64(cmp,1)&&direct_wait_address(at,cmp,8,0)==Some(1);
    ok&=write64(cmp,0)&&direct_wait_address(at,cmp,8,0)==Some(0)&&LAST==1460;
    ok&=direct_wait_address(at,cmp,8,1).is_none()&&direct_wait_address(at,cmp,3,0)==Some(0)&&LAST==87;
    ptr::write_bytes(p,0,24);DIRECT_SRW_CALLS=0;DIRECT_SRW_ACQUIRES=0;direct_set_error(0);ok
}
// The diagnostic process owns private virtual console handles and RAM files.
// No host handles, external files, device paths, or asynchronous I/O.
fn direct_std_slot(v:u32)->Option<usize>{match v{0xfffffff6=>Some(0),0xfffffff5=>Some(1),0xfffffff4=>Some(2),_=>None}}
unsafe fn direct_console_index(h:u64)->Option<usize>{
    let i=match h{3=>0,1=>1,2=>2,_=>return None};
    if DIRECT_STD_OPEN[i]{Some(i)}else{None}
}
unsafe fn direct_getstd(v:u32)->u64{
    DIRECT_STD_CALLS+=1;
    if let Some(i)=direct_std_slot(v){let h=DIRECT_STD[i];if direct_console_index(h).is_some()||fs().handle_info(h).is_ok(){DIRECT_STD_VALID+=1;}h}
    else{direct_set_error(87);u64::MAX}
}
unsafe fn direct_setstd(v:u32,h:u64)->bool{
    let Some(i)=direct_std_slot(v)else{direct_set_error(87);return false;};
    if h!=0&&h!=u64::MAX&&direct_console_index(h).is_none()&&fs().handle_info(h).is_err(){direct_set_error(6);return false;}
    DIRECT_STD[i]=h;true
}
unsafe fn direct_io(f:&mut Frame,write:bool){
    let (h,buf,n,out)=(f.rcx,f.rdx,f.r8 as u32 as usize,f.r9);
    let trace=NATIVE_EDITOR_ACTIVE&&DIRECT_COPY_ATTEMPTS>0;
    if trace{serial::metric("H5K: EDITOR_IO_HANDLE=",h);serial::metric("H5K: EDITOR_IO_REQUEST=",n as u64);serial::metric("H5K: EDITOR_IO_WRITE=",write as u64);}
    if arg(f,40)!=Some(0)||phys(out,4,true).is_none()||n>HEAP_BYTES{if trace{serial::metric("H5K: EDITOR_IO_ERROR=",87);}direct_set_error(87);return;}
    let _=write32(out,0);
    let r=if let Some(i)=direct_console_index(h){
        if write&&i!=0{if capture(buf,n){Ok(n)}else{Err(112)}}
        else if !write&&i==0{if n==0||phys(buf,n,true).is_some(){Ok(0)}else{Err(998)}} // no queued input
        else{Err(5)}
    }else if n==0{if write{fs().write(h,&[])}else{fs().read(h,&mut[])}}
    else if let Some(p)=phys(buf,n,!write){
        if write{fs().write(h,core::slice::from_raw_parts(p,n))}else{fs().read(h,core::slice::from_raw_parts_mut(p,n))}
    }else{Err(998)};
    match r{Ok(k)=>{write32(out,k as u32);f.rax=1;if trace{
        serial::metric("H5K: EDITOR_IO_TRANSFERRED=",k as u64);
        if !write&&fs().handle_info(h).is_ok_and(|v|v.path.name()==b"langs.xml"){DIRECT_CONFIG_READ_BYTES+=k as u64;serial::metric("H5K: EDITOR_LANGS_READ_BYTES=",DIRECT_CONFIG_READ_BYTES);}
    }},Err(e)=>{if trace{serial::metric("H5K: EDITOR_IO_ERROR=",e as u64);}direct_set_error(e)}}
}
unsafe fn direct_close(h:u64)->bool{
    if full3_close(h){return true;}
    if token_close(h){return true;}
    if let Some(ok)=direct_mapping_close(h){return ok;}
    if event_close(h){return true;}
    if let Some(i)=direct_console_index(h){DIRECT_STD_OPEN[i]=false;return true;}
    match fs().close(h){Ok(())=>{if (0x100..0x120).contains(&h){DIRECT_FILE_INHERIT[(h-0x100)as usize]=false;}true},Err(e)=>{direct_set_error(e);false}}
}
unsafe fn direct_path(v:u64,wide:bool)->Option<crate::trialfs::Path>{
    let mut b=[0u8;97];let n=read_ascii(v,wide,&mut b)?;
    if n==0{return None;}
    let path=&b[..n];
    // Absolute drive/root paths remain inside the private volume; relative
    // paths resolve against the process CWD. Drive-relative C:foo, UNC,
    // traversal and device names are deliberately unsupported.
    if n>=2&&path[1]==b':'{
        if n<3||!matches!(path[2],b'\\'|b'/'){return None;}
        return crate::trialfs::Path::parse(path);
    }
    if matches!(path[0],b'\\'|b'/'){return crate::trialfs::Path::parse(path);}
    let cwd=DIRECT_CWD;let mut p=alloc::vec::Vec::from(cwd.bytes());
    if !p.is_empty(){p.push(b'\\');}p.extend_from_slice(path);
    crate::trialfs::Path::parse(&p)
}
unsafe fn direct_cwd_set(v:u64,wide:bool)->bool{
    let Some(p)=direct_path(v,wide)else{direct_set_error(123);return false;};
    if !fs().attrs(p).is_ok_and(|v|v&16!=0){direct_set_error(3);return false;}
    DIRECT_CWD=p;DIRECT_CWD_CALLS+=1;true
}
unsafe fn direct_cwd_get(out:u64,cap:u64,wide:bool)->u64{
    let cwd=DIRECT_CWD;let mut p=alloc::vec::Vec::from(b"C:\\".as_slice());p.extend_from_slice(cwd.bytes());
    direct_string(out,cap,&p,wide,false)
}
unsafe fn direct_attrs_ex(v:u64,level:u32,out:u64,wide:bool)->bool{
    if level!=0{direct_set_error(87);return false;}
    let Some(path)=direct_path(v,wide)else{direct_set_error(123);return false;};
    let Some(info)=fs().info(path)else{direct_set_error(2);return false;};
    let Some(p)=phys(out,36,true)else{direct_set_error(998);return false;};
    ptr::write_bytes(p,0,36);ptr::write_unaligned(p.cast::<u32>(),info.attrs);
    for i in 0..3{ptr::write_unaligned(p.add(4+i*8).cast::<u64>(),info.times[i]);}
    ptr::write_unaligned(p.add(32).cast::<u32>(),info.size);true
}
unsafe fn direct_drive_strings(cap:u64,out:u64,wide:bool)->u64{
    let n=5u64; if cap<n{return n;}
    let Some(p)=phys(out,if wide{10}else{5},true)else{direct_set_error(998);return 0;};
    let bytes=b"C:\\\0\0";
    if wide{for (i,&c) in bytes.iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),c as u16);}}
    else{ptr::copy_nonoverlapping(bytes.as_ptr(),p,5);}
    4
}
unsafe fn direct_path_fixture()->bool{
    let a=STACK+0xd00;let b=a+128;let c=b+128;
    let Some(p)=phys(a,384,true)else{return false;};ptr::write_bytes(p,0,384);
    let d=crate::trialfs::Path::parse(b"C:\\direct20").unwrap();
    let mut ok=fs().mkdir(d).is_ok();
    ok&=direct_string(a,64,b"C:\\direct20",true,false)==11&&direct_cwd_set(a,true);
    ok&=direct_string(a,64,b"example.tmp",true,false)==11&&direct_path(a,true).is_some_and(|v|v.bytes()==b"direct20\\example.tmp");
    ok&=direct_cwd_get(b,64,true)==11&&direct_cwd_get(b,1,true)==12;
    ok&=direct_string(a,64,b".",true,false)==1&&direct_attrs_ex(a,0,c,true);
    ok&=direct_string(a,64,b"C:\\absent",true,false)==9&&!direct_cwd_set(a,true)&&DIRECT_CWD==d;
    ok&=direct_string(a,64,b"C:\\",true,false)==3&&direct_cwd_set(a,true)&&fs().rmdir(d).is_ok();
    ok&=direct_drive_strings(0,0,true)==5&&direct_drive_strings(5,c,true)==4;
    DIRECT_CWD=crate::trialfs::Path::empty();DIRECT_CWD_CALLS=0;ptr::write_bytes(p,0,384);direct_set_error(0);ok
}
static mut DIRECT_FILE_INHERIT:[bool;32]=[false;32];
static mut DIRECT_CONFIG_READ_BYTES:u64=0;
unsafe fn direct_file_security(sa:u64)->Result<bool,u32>{
    if sa==0{return Ok(false);}
    let p=phys(sa,24,false).ok_or(998u32)?;
    if ptr::read_unaligned(p.cast::<u32>())!=24{return Err(87);}
    if ptr::read_unaligned(p.add(8).cast::<u64>())!=0{return Err(50);}
    Ok(ptr::read_unaligned(p.add(16).cast::<u32>())!=0)
}
unsafe fn direct_file_open(path:crate::trialfs::Path,access:u32,share:u32,sa:u64,mode:u32,flags:u32,template:u64)->Result<(u64,u32),u32>{
    let inherit=direct_file_security(sa)?;
    // Default DACL only; no cross-process handle transfer, asynchronous I/O,
    // reparse traversal or security descriptor emulation.
    if template!=0||flags&!0x0e2000a7!=0||access&!0xc0100080!=0{return Err(87);}
    let (h,e)=fs().open(path,access&0xc0000000,share,mode)?;
    if (0x100..0x120).contains(&h){DIRECT_FILE_INHERIT[(h-0x100)as usize]=inherit;}
    else if inherit{let _=fs().close(h);return Err(50);}
    Ok((h,e))
}
unsafe fn direct_create(f:&mut Frame,wide:bool)->u64{
    let mode=arg(f,40).map(|v|v as u32);let flags=arg(f,48).map(|v|v as u32);
    let path=direct_path(f.rcx,wide);
    let trace=NATIVE_EDITOR_ACTIVE&&DIRECT_COPY_ATTEMPTS>0;
    if trace{
        serial::write("H5K: EDITOR_OPEN_PATH|");serial::line(path.as_ref().and_then(|p|core::str::from_utf8(p.bytes()).ok()).unwrap_or("<invalid>"));
        serial::metric("H5K: EDITOR_OPEN_ACCESS=",f.rdx as u32 as u64);
        serial::metric("H5K: EDITOR_OPEN_SHARE=",f.r8 as u32 as u64);
        serial::metric("H5K: EDITOR_OPEN_SECURITY=",f.r9);
        serial::metric("H5K: EDITOR_OPEN_MODE=",mode.unwrap_or(0)as u64);
        serial::metric("H5K: EDITOR_OPEN_FLAGS=",flags.unwrap_or(0)as u64);
    }
    let r=(||{
        direct_file_open(path.ok_or(123u32)?,f.rdx as u32,f.r8 as u32,f.r9,mode.ok_or(87u32)?,flags.ok_or(87u32)?,arg(f,56).ok_or(998u32)?)
    })();
    match r{Ok((h,e))=>{if trace{serial::metric("H5K: EDITOR_OPEN_HANDLE=",h);}direct_set_error(e);h},Err(e)=>{if trace{serial::metric("H5K: EDITOR_OPEN_ERROR=",e as u64);}direct_set_error(e);u64::MAX}}
}
unsafe fn direct_string(dst:u64,cap:u64,value:&[u8],wide:bool,module:bool)->u64{
    let cap=cap as u32 as usize;let n=value.len();
    if cap==0{return if module{direct_set_error(122);0}else{(n+1)as u64};}
    if !module&&cap<=n{return (n+1)as u64;}
    let m=n.min(cap-1);let step=if wide{2}else{1};
    let Some(p)=phys(dst,(m+1)*step,true)else{direct_set_error(998);return 0;};
    for (i,&b) in value[..m].iter().enumerate(){if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),b as u16);}else{p.add(i).write(b);}}
    ptr::write_bytes(p.add(m*step),0,step);
    if m<n{direct_set_error(122);cap as u64}else{m as u64}
}
unsafe fn direct_module_path(h:u64)->Option<&'static [u8]>{
    if h==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED{return Some(b"C:\\chrome.dll");}
    if h==DIRECT_SHARED_BASE&&DIRECT_SHARED_ATTACHED{return Some(b"C:\\chrome_elf.dll");}
    if h==0||h==DIRECT_BASE{return Some(if NATIVE_EDITOR_ACTIVE{b"C:\\notepad++.exe"}else if DIRECT_COMPANION_PROBE{b"C:\\chrome_elf.dll"}else{b"C:\\chrome.exe"});}
    match h{DIRECT_KERNEL32_HANDLE=>Some(b"C:\\Windows\\System32\\kernel32.dll"),DIRECT_KERNELBASE_HANDLE=>Some(b"C:\\Windows\\System32\\kernelbase.dll"),DIRECT_BCRYPT_HANDLE=>Some(b"C:\\Windows\\System32\\bcryptprimitives.dll"),DIRECT_ADVAPI_HANDLE=>Some(b"C:\\Windows\\System32\\advapi32.dll"),DIRECT_NTDLL_HANDLE=>Some(b"C:\\Windows\\System32\\ntdll.dll"),DIRECT_WINMM_HANDLE=>Some(b"C:\\Windows\\System32\\winmm.dll"),DIRECT_VERSION_HANDLE=>Some(b"C:\\Windows\\System32\\version.dll"),DIRECT_GDI_HANDLE=>Some(b"C:\\Windows\\System32\\gdi32.dll"),DIRECT_SHLWAPI_HANDLE=>Some(b"C:\\Windows\\System32\\shlwapi.dll"),DIRECT_USER32_HANDLE=>Some(b"C:\\Windows\\System32\\user32.dll"),DIRECT_SHELL32_HANDLE=>Some(b"C:\\Windows\\System32\\shell32.dll"),DIRECT_OLE32_HANDLE=>Some(b"C:\\Windows\\System32\\ole32.dll"),DIRECT_CNG_HANDLE=>Some(b"C:\\Windows\\System32\\bcrypt.dll"),DIRECT_DWM_HANDLE=>Some(b"C:\\Windows\\System32\\dwmapi.dll"),DIRECT_WINTRUST_HANDLE=>Some(b"C:\\Windows\\System32\\wintrust.dll"),DIRECT_COMCTL_HANDLE=>Some(b"C:\\Windows\\System32\\comctl32.dll"),DIRECT_UXTHEME_HANDLE=>Some(b"C:\\Windows\\System32\\uxtheme.dll"),FULL4_IMM_HANDLE=>Some(b"C:\\Windows\\System32\\imm32.dll"),FULL4_MSIMG_HANDLE=>Some(b"C:\\Windows\\System32\\msimg32.dll"),FULL4_DBGHELP_HANDLE=>Some(b"C:\\Windows\\System32\\dbghelp.dll"),_=>None}
}
unsafe fn direct_system_info(out:u64)->bool{
    let Some(p)=phys(out,48,true)else{return false;};
    ptr::write_bytes(p,0,48);ptr::write_unaligned(p.cast::<u16>(),9);
    ptr::write_unaligned(p.add(4).cast::<u32>(),4096);
    ptr::write_unaligned(p.add(8).cast::<u64>(),65536);
    ptr::write_unaligned(p.add(16).cast::<u64>(),DIRECT_HIGH_END-1);
    ptr::write_unaligned(p.add(24).cast::<u64>(),1);
    ptr::write_unaligned(p.add(32).cast::<u32>(),1);
    ptr::write_unaligned(p.add(36).cast::<u32>(),8664);
    ptr::write_unaligned(p.add(40).cast::<u32>(),65536);true
}
// A deliberately restricted process environment; no host secrets or
// inherited service environment. Only actual private root paths.
const DIRECT_ENV:&[(&[u8],&[u8])]=&[(b"SystemRoot",b"C:\\Windows"),(b"SystemDrive",b"C:"),(b"TEMP",b"C:\\"),(b"TMP",b"C:\\"),(b"PATH",b"C:\\Windows\\System32"),(b"COMSPEC",b"C:\\Windows\\System32\\cmd.exe")];
unsafe fn direct_env_get(name:u64,out:u64,cap:u64,wide:bool)->u64{
    let mut b=[0u8;260];let Some(n)=read_ascii(name,wide,&mut b)else{direct_set_error(87);return 0;};
    if let Some((_,v))=(&*ptr::addr_of!(FULL3_ENV)).iter().find(|(k,_)|k.eq_ignore_ascii_case(&b[..n])){return if let Some(v)=v{direct_string(out,cap,v,wide,false)}else{direct_set_error(203);0};}
    if let Some((_,v))=DIRECT_ENV.iter().find(|(k,_)|k.eq_ignore_ascii_case(&b[..n])){direct_string(out,cap,v,wide,false)}
    else{direct_set_error(203);0}
}
unsafe fn direct_env_block(wide:bool)->u64{
    let Some(slot)=(&*ptr::addr_of!(DIRECT_ENV_BLOCKS)).iter().position(|(h,_)|*h==0)else{direct_set_error(8);return 0;};
    let mut b=alloc::vec::Vec::new();
    for (k,v) in DIRECT_ENV{if !(&*ptr::addr_of!(FULL3_ENV)).iter().any(|(n,_)|n.eq_ignore_ascii_case(k)){b.extend_from_slice(k);b.push(b'=');b.extend_from_slice(v);b.push(0);}}
    for (k,v) in &*ptr::addr_of!(FULL3_ENV){if let Some(v)=v{b.extend_from_slice(k);b.push(b'=');b.extend_from_slice(v);b.push(0);}}
    b.push(0);let step=if wide{2}else{1};let h=direct_heap_alloc((b.len()*step)as u64);
    if h==0{direct_set_error(8);return 0;}
    let Some(p)=phys(h,b.len()*step,true)else{release(h);return 0;};
    for(i,&c)in b.iter().enumerate(){if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),c as u16);}else{p.add(i).write(c);}}
    DIRECT_ENV_BLOCKS[slot]=(h,wide);h
}
unsafe fn direct_env_free(h:u64,wide:bool)->bool{
    let Some(i)=(&*ptr::addr_of!(DIRECT_ENV_BLOCKS)).iter().position(|(v,w)|*v!=0&&*v==h&&*w==wide)else{direct_set_error(87);return false;};
    if !release(h){direct_set_error(87);return false;}
    DIRECT_ENV_BLOCKS[i]=(0,false);true
}
unsafe fn direct_app_fixture()->bool{
    let a=STACK+0x500;let b=a+128;let c=b+128;let Some(p)=phys(a,384,true)else{return false;};
    ptr::write_bytes(p,0,384);
    let mut ok=direct_getstd(0xfffffff6)==3&&direct_getstd(0xfffffff5)==1&&direct_getstd(0xfffffff4)==2;
    ok&=direct_getstd(0)==u64::MAX&&LAST==87&&direct_setstd(0xfffffff5,2)&&direct_getstd(0xfffffff5)==2;
    ok&=direct_setstd(0xfffffff5,1)&&!direct_setstd(0xfffffff5,0xdead);
    ok&=direct_string(a,2,b"abc",true,false)==4&&direct_string(a,8,b"abc",true,false)==3;
    ok&=ptr::read_unaligned(p.cast::<u16>())==97&&ptr::read_unaligned(p.add(6).cast::<u16>())==0;
    ptr::copy_nonoverlapping(b"TEMP\0".as_ptr(),p,5);
    ok&=direct_env_get(a,b,128,false)==3&&phys(b,4,false).is_some_and(|q|core::slice::from_raw_parts(q,4)==b"C:\\\0");
    let env=direct_env_block(true);ok&=env!=0&&direct_heap_size(env).is_some()&&!direct_env_free(env,false)&&direct_env_free(env,true)&&!direct_env_free(env,true);
    let heap=direct_heap_alloc(32);ok&=heap!=0&&!direct_env_free(heap,true)&&release(heap);
    ok&=direct_system_info(c)&&phys(c+16,8,false).is_some_and(|q|ptr::read_unaligned(q.cast::<u64>())==DIRECT_HIGH_END-1);
    let file=crate::trialfs::Path::parse(b"C:\\direct15.tmp").unwrap();
    if let Ok((h,_))=fs().open(file,0xc0000000,0,2){
        let mut out=[0;4];ok&=fs().write(h,b"test")==Ok(4)&&fs().seek(h,0,0)==Ok(0)&&fs().read(h,&mut out)==Ok(4)&&out==*b"test";
        ok&=direct_close(h)&&fs().delete(file)==Ok(())&&fs().handle_info(h).is_err();
    }else{ok=false;}
    ptr::write_bytes(p,0,384);DIRECT_STD=[3,1,2];DIRECT_STD_OPEN=[true;3];DIRECT_STD_CALLS=0;DIRECT_STD_VALID=0;direct_set_error(0);ok
}
// Bounded invariant/en-US locale. The advertised code pages are exactly
// those provided by the shared converters; no fabricated DBCS tables.
unsafe fn direct_cp_info(cp:u32,out:u64,ext:bool,wide:bool)->bool{
    let Some(cp)=codepage(cp)else{direct_set_error(87);return false;};
    let n=if ext{if wide{544}else{284}}else{20};
    let Some(p)=phys(out,n,true)else{direct_set_error(998);return false;};
    ptr::write_bytes(p,0,n);
    ptr::write_unaligned(p.cast::<u32>(),if cp==65001{4}else{1});
    p.add(4).write(b'?');
    if ext{
        ptr::write_unaligned(p.add(18).cast::<u16>(),if cp==65001{0xfffd}else{63});
        ptr::write_unaligned(p.add(20).cast::<u32>(),cp);
        let name=match cp{1252=>b"1252 (ANSI - Latin I)".as_slice(),437=>b"437 (OEM - United States)",_=>b"65001 (UTF-8)"};
        for(i,&b)in name.iter().enumerate(){if wide{ptr::write_unaligned(p.add(24+i*2).cast::<u16>(),b as u16);}else{p.add(24+i).write(b);}}
    }
    DIRECT_CP_OK+=1;true
}
fn direct_lcid(v:u64)->bool{matches!(v as u32,0|0x7f|0x400|0x800|0x409)}
unsafe fn direct_locale_name(v:u64)->bool{
    if v==0{return true;} // user default
    let mut b=[0;86];read_ascii(v,true,&mut b).is_some_and(|n|n==0||b[..n].eq_ignore_ascii_case(b"en-US"))
}
fn direct_locale_value(ty:u32)->Option<&'static [u8]>{Some(match ty{
    1=>b"0409",2=>b"English (United States)",3=>b"ENU",4=>b"English",5=>b"1",6=>b"United States",7=>b"USA",8=>b"United States",9=>b"0409",10=>b"1",11=>b"437",12=>b",",13=>b"0",14=>b".",15=>b",",16=>b"3;0",17=>b"2",18=>b"1",19=>b"0123456789",20=>b"$",21=>b"USD",22=>b".",23=>b",",24=>b"3;0",25|26=>b"2",27|28=>b"0",29=>b"/",30=>b":",31=>b"M/d/yyyy",32=>b"dddd, MMMM d, yyyy",33|34|35|36|37|38|39=>b"0",40=>b"AM",41=>b"PM",0x59=>b"en",0x5a=>b"US",0x5c=>b"en-US",0x1001=>b"English",0x1002=>b"United States",0x1003=>b"h:mm:ss tt",0x1004=>b"1252",0x1005=>b"20000",0x1009=>b"1",0x1010=>b"0",0x100c=>b"1",0x100e=>b"6",_=>return None
})}
unsafe fn direct_locale_info(ty:u32,out:u64,cap:u64,wide:bool)->u64{
    // Return numeric values only for fields with decimal numeric data.
    if ty&0x40000000!=0{
        let field=ty&0xffff;
        let value=if matches!(field,1|9){0x409}else if let Some(v)=direct_locale_value(field){
            let Ok(s)=core::str::from_utf8(v)else{return 0;};
            let Ok(n)=s.parse::<u32>()else{direct_set_error(1004);return 0;};n
        }else{direct_set_error(1004);return 0;};
        let need=if wide{2}else{4};if cap==0{return need;}
        if cap<need||!write32(out,value){direct_set_error(122);return 0;}return need;
    }
    if ty&!0x8000ffff!=0{direct_set_error(1004);return 0;}
    let Some(value)=direct_locale_value(ty&0xffff)else{direct_set_error(1004);return 0;};
    if cap==0{return (value.len()+1)as u64;}
    if cap<=value.len()as u64{direct_set_error(122);return 0;}
    let n=direct_string(out,cap,value,wide,false);if n==0{0}else{n+1}
}
unsafe fn direct_wide_units(v:u64,count:u64)->Option<alloc::vec::Vec<u16>>{
    let count=count as u32 as i32;
    let n=if count==-1{c_len(v,true)?.checked_add(1)?}else if count>0{count as usize}else{return None;};
    if n>65536{return None;}
    let p=phys(v,n*2,false)?;
    Some((0..n).map(|i|ptr::read_unaligned(p.add(i*2).cast::<u16>())).collect())
}
unsafe fn direct_map_string(flags:u32,src:u64,count:u64,dst:u64,cap:u64)->u64{
    // Only case mapping is supported, not linguistic sort keys or
    // normalization. UTF-16 decode rejects isolated surrogates.
    let mode=flags&0x300;
    if !matches!(mode,0x100|0x200)||flags&!0x300!=0{direct_set_error(1004);return 0;}
    let Some(units)=direct_wide_units(src,count)else{direct_set_error(87);return 0;};
    let mut result=alloc::vec::Vec::new();
    for item in core::char::decode_utf16(units){
        let Ok(ch)=item else{direct_set_error(1113);return 0;};
        let mapped:alloc::string::String=if mode==0x100{ch.to_lowercase().collect()}else{ch.to_uppercase().collect()};
        result.extend(mapped.encode_utf16());
    }
    if cap==0{return result.len()as u64;}
    if (cap as u32 as usize)<result.len(){direct_set_error(122);return 0;}
    let Some(p)=phys(dst,result.len()*2,true)else{direct_set_error(998);return 0;};
    for(i,c)in result.iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*c);}
    result.len()as u64
}
unsafe fn direct_compare(a:u64,an:u64,b:u64,bn:u64,ignore:bool)->u64{
    let (Some(mut a),Some(mut b))=(direct_wide_units(a,an),direct_wide_units(b,bn))else{direct_set_error(87);return 0;};
    if an as u32==u32::MAX{a.pop();}if bn as u32==u32::MAX{b.pop();}
    if ignore{
        let fold=|s:alloc::vec::Vec<u16>|->Option<alloc::vec::Vec<u16>>{
            let mut result=alloc::vec::Vec::new();
            for item in core::char::decode_utf16(s){let c=item.ok()?;let upper:alloc::string::String=c.to_uppercase().collect();result.extend(upper.encode_utf16());}Some(result)
        };
        let (Some(x),Some(y))=(fold(a),fold(b))else{direct_set_error(1113);return 0;};a=x;b=y;
    }
    match a.cmp(&b){core::cmp::Ordering::Less=>1,core::cmp::Ordering::Equal=>2,core::cmp::Ordering::Greater=>3}
}
unsafe fn direct_string_type(kind:u32,src:u64,count:u64,out:u64)->bool{
    if kind!=1{direct_set_error(1004);return false;}
    let Some(units)=direct_wide_units(src,count)else{direct_set_error(87);return false;};
    let Some(p)=phys(out,units.len()*2,true)else{direct_set_error(998);return false;};
    for(i,&u)in units.iter().enumerate(){
        let mut flags=0u16;
        if let Some(c)=char::from_u32(u as u32){
            flags=0x200; // defined scalar, bounded CTYPE1 classification
            if c.is_uppercase(){flags|=1;}if c.is_lowercase(){flags|=2;}
            if c.is_ascii_digit(){flags|=4;}if c.is_whitespace(){flags|=8;}
            if c.is_ascii_punctuation(){flags|=16;}if c.is_control(){flags|=32;}
            if c==' '||c=='\t'{flags|=64;}if c.is_ascii_hexdigit(){flags|=128;}if c.is_alphabetic(){flags|=256;}
        }
        ptr::write_unaligned(p.add(i*2).cast::<u16>(),flags);
    }true
}
unsafe fn direct_full_path(src:u64,cap:u64,dst:u64,part:u64,wide:bool)->u64{
    let Some(p)=direct_path(src,wide)else{direct_set_error(123);return 0;};
    let mut value=alloc::vec::Vec::from(b"C:\\".as_slice());value.extend_from_slice(p.bytes());
    if cap==0||cap<=value.len()as u64{return (value.len()+1)as u64;}
    if part!=0&&phys(part,8,true).is_none(){direct_set_error(998);return 0;}
    let n=direct_string(dst,cap,&value,wide,false);
    if n!=0&&part!=0{
        let pos=value.iter().rposition(|&b|b==b'\\').unwrap_or(2)+1;
        let _=write64(part,if pos==value.len(){0}else{dst+pos as u64*if wide{2}else{1}});
    }n
}
unsafe fn direct_expand_env(src:u64,dst:u64,cap:u64,wide:bool)->u64{
    let mut b=[0u8;1024];let Some(n)=read_ascii(src,wide,&mut b)else{direct_set_error(87);return 0;};
    let mut result=alloc::vec::Vec::new();let mut i=0;
    while i<n{
        if b[i]==b'%'{
            if let Some(j)=b[i+1..n].iter().position(|&c|c==b'%'){
                let end=i+1+j;
                if let Some((_,v))=(&*ptr::addr_of!(FULL3_ENV)).iter().find(|(k,_)|k.eq_ignore_ascii_case(&b[i+1..end])){if let Some(v)=v{result.extend_from_slice(v);}else{result.extend_from_slice(&b[i..=end]);}i=end+1;continue;}
                if let Some((_,v))=DIRECT_ENV.iter().find(|(k,_)|k.eq_ignore_ascii_case(&b[i+1..end])){
                    result.extend_from_slice(v);i=end+1;continue;
                }
                result.extend_from_slice(&b[i..=end]);i=end+1;continue;
            }
        }
        result.push(b[i]);i+=1;
    }
    if cap==0||cap<=result.len()as u64{return (result.len()+1)as u64;}
    let n=direct_string(dst,cap,&result,wide,false);
    if n==0&&!result.is_empty(){0}else{n+1}
}
unsafe fn direct_nls_fixture()->bool{
    let a=STACK+0x700;let b=a+640;let c=b+128;
    let Some(p)=phys(a,896,true)else{return false;};ptr::write_bytes(p,0,896);
    let mut ok=direct_cp_info(1252,a,false,false)&&ptr::read_unaligned(p.cast::<u32>())==1;
    ok&=direct_cp_info(65001,a,true,true)&&ptr::read_unaligned(p.cast::<u32>())==4&&ptr::read_unaligned(p.add(20).cast::<u32>())==65001;
    ok&=!direct_cp_info(932,a,false,false)&&LAST==87;
    ok&=direct_locale_info(0x1004,b,0,true)==5&&direct_locale_info(0x1004,b,5,true)==5;
    ok&=direct_locale_info(0x40001004,c,2,true)==2&&phys(c,4,false).is_some_and(|q|ptr::read_unaligned(q.cast::<u32>())==1252);
    ok&=direct_string(b,32,b"aBc",true,false)==3&&direct_map_string(0x200,b,u32::MAX as u64,c,32)==4;
    ok&=direct_compare(b,u32::MAX as u64,c,u32::MAX as u64,true)==2&&direct_compare(b,3,c,3,false)==3;
    ok&=direct_string_type(1,b,3,c)&&phys(c,2,false).is_some_and(|q|ptr::read_unaligned(q.cast::<u16>())&0x102==0x102);
    ok&=direct_string(b,64,b"folder\\name.txt",true,false)==15&&direct_full_path(b,64,c,a,true)==18;
    ok&=direct_string(b,64,b"%TEMP%file",false,false)==10&&direct_expand_env(b,c,64,false)==8;
    ptr::write_bytes(p,0,896);DIRECT_CP_OK=0;direct_set_error(0);ok
}
// Windows x64 HeaderX64 SLIST layout: depth low 16 bits, sequence upper
// 48 bits, and a 16-byte-aligned NextEntry in the second word. The guest
// is single CPU/thread; interrupts cannot schedule another guest thread.
// Check the complete affected chain before any mutation.
unsafe fn direct_slist_header(v:u64)->Option<(*mut u64,u64,u64)>{
    if v%16!=0{return None;}
    let p=phys(v,16,true)?.cast::<u64>();
    let a=p.read();let b=p.add(1).read();
    if b&15!=0||((a&65535)==0)!=(b==0){return None;}
    if b!=0&&(b==v||phys(b,8,false).is_none()){return None;}
    Some((p,a,b))
}
unsafe fn direct_slist_init(v:u64)->bool{
    if v%16!=0{return false;}
    let Some(p)=phys(v,16,true)else{return false;};
    ptr::write_bytes(p,0,16);DIRECT_SLIST_OK+=1;true
}
unsafe fn direct_slist_chain(head:u64,n:usize,exclude:u64)->Option<u64>{
    if n>4096{return None;}
    let mut current=head;let mut last=0;
    for _ in 0..n{
        if current==0||current%16!=0||current==exclude{return None;}
        let next=phys(current,8,false)?.cast::<u64>().read();
        last=current;current=next;
    }
    if current!=0{return None;}Some(last)
}
unsafe fn direct_slist(v:u64,op:u8,entry:u64,end:u64,count:u64)->Option<u64>{
    let (p,a,old)=direct_slist_header(v)?;let depth=(a&65535)as usize;
    if op==4{return Some(depth as u64);}
    if op==2||op==3{
        if depth==0{return Some(0);}
        let _=direct_slist_chain(old,depth,v)?;
        let (next,remaining)=if op==2{(phys(old,8,false)?.cast::<u64>().read(),depth-1)}else{(0,0)};
        let seq=(a>>16).wrapping_add(1)&0xffffffffffff;
        p.write((seq<<16)|remaining as u64);p.add(1).write(next);
        DIRECT_SLIST_OK+=1;return Some(old);
    }
    if op!=1&&op!=5{return None;}
    let n=if op==1{1}else{count as u32 as usize};
    if n==0||n>4096||depth.checked_add(n)?>65535||entry==0||entry%16!=0||entry==v{return None;}
    let last=if op==1{entry}else{let tail=direct_slist_chain(entry,n,v)?;if tail!=end{return None;}tail};
    // Reject overlapping nodes and cyclic chains in the two lists.
    let _=direct_slist_chain(old,depth,v)?;
    let mut a_node=entry;
    for i in 0..n{
        let mut b_node=old;
        for _ in 0..depth{
            if a_node==b_node{return None;}b_node=phys(b_node,8,false)?.cast::<u64>().read();
        }
        if i+1<n{a_node=phys(a_node,8,false)?.cast::<u64>().read();}
    }
    let dst=phys(last,8,true)?.cast::<u64>();dst.write(old);
    let seq=(a>>16).wrapping_add(1)&0xffffffffffff;
    p.write((seq<<16)|(depth+n)as u64);p.add(1).write(entry);DIRECT_SLIST_OK+=1;Some(old)
}
unsafe fn direct_slist_fixture()->bool{
    let h=STACK+0x900;let a=h+16;let b=a+16;let c=b+16;
    let Some(p)=phys(h,64,true)else{return false;};ptr::write_bytes(p,0,64);
    let mut ok=direct_slist_init(h)&&direct_slist(h,4,0,0,0)==Some(0);
    ok&=direct_slist(h,1,a,0,0)==Some(0)&&direct_slist(h,1,b,0,0)==Some(a);
    ok&=direct_slist(h,4,0,0,0)==Some(2)&&direct_slist(h,1,a,0,0).is_none();
    ok&=direct_slist(h,2,0,0,0)==Some(b)&&direct_slist(h,3,0,0,0)==Some(a);
    ok&=direct_slist(h,2,0,0,0)==Some(0)&&direct_slist(h,4,0,0,0)==Some(0);
    ok&=write64(b,c)&&write64(c,0)&&direct_slist(h,5,b,c,2)==Some(0);
    ok&=direct_slist(h,2,0,0,0)==Some(b)&&direct_slist(h,2,0,0,0)==Some(c);
    ok&=!direct_slist_init(h+1)&&direct_slist(h,1,0,0,0).is_none();
    ok&=event_test();ptr::write_bytes(p,0,64);DIRECT_SLIST_OK=0;direct_set_error(0);ok
}
// All registry front ends use the existing architecture-neutral hive.
unsafe fn direct_registry_ready(){
    if LIVE_REG.is_none(){LIVE_REG=Some(crate::live_registry::Session::new(crate::live_registry::Hive::new()));}
}
unsafe fn direct_registry_args(f:&Frame,n:usize)->Option<[u64;9]>{
    let mut a=[0;9];a[..4].copy_from_slice(&[f.rcx,f.rdx,f.r8,f.r9]);
    for i in 4..n{a[i]=arg(f,(i as u64+1)*8)?;}Some(a)
}
unsafe fn direct_winreg(f:&Frame,id:usize)->u32{
    use crate::live_registry as r;
    direct_registry_ready();DIRECT_REG_CALLS+=1;
    if id<190{return shared_reg_call(f,DIRECT_NAMES[id]);}
    let Some(s)=LIVE_REG.as_mut()else{return 6;};
    let mut a=[0;9];
    match id{
        190|191=>{if f.r8 as u32&!0x300!=0||f.r8 as u32&0x300==0x300||f.r9 as u32!=0{return 87;}
            a[0]=f.rcx;a[1]=f.rdx;r::call(s,&RegistryMem64,5,id==191,8,&a)},
        192=>{a[0]=0x80000001;a[3]=f.rcx;a[4]=f.rdx;r::call(s,&RegistryMem64,0,true,8,&a)},
        193=>0, // This private service has no predefined-handle cache.
        _=>50
    }
}
unsafe fn direct_reg_get(f:&Frame,id:usize)->u32{
    direct_registry_ready();DIRECT_REG_CALLS+=1;DIRECT_REG_GET_CALLS+=1;
    let result=match (direct_registry_args(f,7),LIVE_REG.as_ref()){
        (Some(a),Some(s))=>crate::live_registry::get_value(s,&RegistryMem64,id==524,&a,DIRECT_ENV),
        _=>87
    };
    if result==0{DIRECT_REG_GET_OK+=1;}
    serial::write("H5K: DIRECT_REG_GET_GUEST_CALL|");serial::line(DIRECT_NAMES[id]);
    serial::metric("H5K: DIRECT_REG_GET_RESULT=",result as u64);result
}
unsafe fn direct_reg_get_fixture()->bool{
    use crate::live_registry as r;
    let at=STACK+0x2100;let sub=at;let name=at+96;let data=at+128;let out=at+256;let size=at+384;let ty=at+388;let handle=at+400;
    let Some(p)=phys(at,448,true)else{return false;};ptr::write_bytes(p,0,448);
    let mut session=r::Session::new(r::Hive::new());
    let root=0xffffffff80000001u64;
    let mut ok=direct_string(sub,48,b"Software\\Hi5RegGet",true,false)==18
        &&direct_string(name,16,b"Value",true,false)==5;
    let mut a=[0u64;9];a[0]=root;a[1]=sub;a[5]=0x2001f;a[7]=handle;
    ok&=r::call(&mut session,&RegistryMem64,1,true,8,&a)==0;
    let h=ptr::read_unaligned(p.add(400).cast::<u64>());
    a=[h,name,0,4,data,4,0,0,0];
    ok&=h!=0&&write32(data,42)&&r::call(&mut session,&RegistryMem64,2,true,8,&a)==0;
    let mut q=[root,sub,name,16,ty,0,size,0,0];
    let read=|off:usize|ptr::read_unaligned(p.add(off).cast::<u32>());
    ok&=r::get_value(&session,&RegistryMem64,true,&q,DIRECT_ENV)==0&&read(384)==4&&read(388)==4;
    q[5]=out;ok&=write32(size,4)&&r::get_value(&session,&RegistryMem64,true,&q,DIRECT_ENV)==0&&read(256)==42;
    q[3]=0x20000002;
    ok&=write32(size,4)&&r::get_value(&session,&RegistryMem64,true,&q,DIRECT_ENV)==1630&&read(256)==0;
    q[3]=0x20000010;
    ok&=write32(size,2)&&write32(out,0xaabbccdd)&&r::get_value(&session,&RegistryMem64,true,&q,DIRECT_ENV)==234&&read(384)==4&&read(256)==0xaabb0000;
    q[0]=h;q[1]=0;q[3]=0x10;
    ok&=write32(size,4)&&r::get_value(&session,&RegistryMem64,true,&q,DIRECT_ENV)==0&&read(256)==42;
    let n=direct_string(data,64,b"%SystemRoot%\\Test",true,false);
    a=[h,name,0,2,data,(n+1)*2,0,0,0];
    ok&=n==17&&r::call(&mut session,&RegistryMem64,2,true,8,&a)==0;
    q[3]=2;ok&=write32(size,128)&&r::get_value(&session,&RegistryMem64,true,&q,DIRECT_ENV)==0&&read(388)==1&&read(384)==32;
    let eq=|s:&str|s.encode_utf16().chain(core::iter::once(0)).enumerate().all(|(i,c)|ptr::read_unaligned(p.add(256+i*2).cast::<u16>())==c);
    ok&=eq("C:\\Windows\\Test");
    q[3]=0x10000004;ok&=write32(size,128)&&r::get_value(&session,&RegistryMem64,true,&q,DIRECT_ENV)==0&&read(388)==2&&eq("%SystemRoot%\\Test");
    // ANSI query of the same stored value and case-insensitive names.
    ok&=direct_string(name,16,b"vALue",false,false)==5;
    q[3]=2;ok&=write32(size,128)&&r::get_value(&session,&RegistryMem64,false,&q,DIRECT_ENV)==0
        &&core::slice::from_raw_parts(p.add(256),16)==b"C:\\Windows\\Test\0";
    q[0]=h|0x100000000;q[3]=0x20000002;
    ok&=write32(size,16)&&r::get_value(&session,&RegistryMem64,false,&q,DIRECT_ENV)==6&&read(256)==0;
    q[0]=h;q[3]=0;q[6]=0;
    ok&=r::get_value(&session,&RegistryMem64,false,&q,DIRECT_ENV)==87;
    ok&=r::call(&mut session,&RegistryMem64,8,false,8,&[h,0,0,0,0,0,0,0,0])==0&&session.handles_closed()
        &&direct_api("ADVAPI32.dll","RegGetValueW")==Some(524)&&direct_api("KERNEL32.dll","RegGetValueW").is_none();
    ptr::write_bytes(p,0,448);direct_set_error(0);ok
}
unsafe fn direct_ntreg(f:&Frame,op:usize)->u32{
    use crate::live_registry as r;
    direct_registry_ready();DIRECT_REG_CALLS+=1;
    let Some(a)=direct_registry_args(f,r::nt_argc(op))else{return r::nt_status(87);};
    let Some(s)=LIVE_REG.as_mut()else{return r::nt_status(6);};
    let result=r::nt_call64(s,&RegistryMem64,op,&a);
    // NtClose also handles ordinary private file and event handles, but
    // never closes an arbitrary host handle.
    if op==5&&result==r::nt_status(6)&&direct_close(f.rcx){0}else{result}
}
unsafe fn direct_unicode_header(dst:u64,src:u64,n:usize)->bool{
    if n>32766{return false;}
    let Some(p)=phys(dst,16,true)else{return false;};
    ptr::write_bytes(p,0,16);
    if src!=0{
        ptr::write_unaligned(p.cast::<u16>(),(n*2)as u16);
        ptr::write_unaligned(p.add(2).cast::<u16>(),((n+1)*2)as u16);
        ptr::write_unaligned(p.add(8).cast::<u64>(),src);
    }true
}
unsafe fn direct_rtl_user_path(dst:u64)->u32{
    use crate::live_registry as r;
    if phys(dst,16,true).is_none(){return r::nt_status(87);}
    let Some(slot)=(&*ptr::addr_of!(DIRECT_RTL_STRINGS)).iter().position(|&v|v==0)else{return r::nt_status(8);};
    let bytes=r::NT_USER_PATH.as_bytes();let n=bytes.len();let h=direct_heap_alloc(((n+1)*2)as u64);
    if h==0{return r::nt_status(8);}
    if direct_string(h,(n+1)as u64,bytes,true,false)!=n as u64||!direct_unicode_header(dst,h,n){release(h);return r::nt_status(87);}
    DIRECT_RTL_STRINGS[slot]=h;DIRECT_USER_PATH_OK+=1;0
}
unsafe fn direct_rtl_free(dst:u64)->bool{
    let Some(p)=phys(dst,16,true)else{return false;};
    let h=ptr::read_unaligned(p.add(8).cast::<u64>());
    if h==0{ptr::write_bytes(p,0,16);return true;}
    let Some(i)=(&*ptr::addr_of!(DIRECT_RTL_STRINGS)).iter().position(|&v|v==h)else{return false;};
    if !release(h){return false;}
    DIRECT_RTL_STRINGS[i]=0;ptr::write_bytes(p,0,16);true
}
unsafe fn direct_rtl_init(dst:u64,src:u64)->bool{
    if src==0{return direct_unicode_header(dst,0,0);}
    let Some(n)=c_len(src,true)else{return false;};
    if n>32766{return false;}
    direct_unicode_header(dst,src,n)
}
unsafe fn direct_filter(v:u64)->Option<u64>{
    if !direct_callback_valid(v){return None;}
    let old=DIRECT_EXCEPTION_FILTER;DIRECT_EXCEPTION_FILTER=v;DIRECT_FILTER_CALLS+=1;Some(old)
}
unsafe fn direct_registry_fixture(entry:u64)->bool{
    use crate::live_registry as r;
    let a=STACK+0xa00;let path=a+32;let object=a+288;let name=a+352;let chars=a+368;
    let out=a+416;let data=a+448;let query=a+480;let length=a+560;
    let Some(p)=phys(a,640,true)else{return false;};ptr::write_bytes(p,0,640);
    direct_registry_ready();
    let mut ok=direct_rtl_user_path(a)==0;
    let buffer=ptr::read_unaligned(p.add(8).cast::<u64>());
    ok&=buffer!=0&&phys(buffer,r::NT_USER_PATH.len()*2,false).is_some()&&direct_rtl_free(a)&&direct_rtl_free(a);
    let key=alloc::format!("{}\\Software\\Direct18",r::NT_USER_PATH);
    ok&=direct_string(path,128,key.as_bytes(),true,false)==key.len()as u64&&direct_rtl_init(a,path);
    ok&=write32(object,48)&&write64(object+16,a)&&write32(object+24,0x40);
    ok&=direct_string(chars,16,b"Value",true,false)==5&&direct_rtl_init(name,chars)&&write32(data,42);
    let mut args=[0;9];args[0]=out;args[1]=0xf003f;args[2]=object;args[6]=out+8;
    if let Some(session)=LIVE_REG.as_mut(){
        ok&=r::nt_call64(session,&RegistryMem64,1,&args)==0;
        let h=phys(out,8,false).map(|q|ptr::read_unaligned(q.cast::<u64>())).unwrap_or(0);
        let mut w=[0;9];w[0]=h;w[1]=chars;w[3]=4;w[4]=data;w[5]=4;
        ok&=h!=0&&r::call(session,&RegistryMem64,2,true,8,&w)==0;
        let mut q=[0;9];q[0]=h;q[1]=name;q[2]=2;q[3]=query;q[4]=80;q[5]=length;
        ok&=r::nt_call64(session,&RegistryMem64,2,&q)==0&&phys(query+12,4,false).is_some_and(|v|ptr::read_unaligned(v.cast::<u32>())==42);
        q[4]=0;ok&=r::nt_call64(session,&RegistryMem64,2,&q)==r::nt_status(122);
        w[2]=0;w[3]=4;w[4]=data;w[5]=4;ok&=write32(data,77)&&r::nt_call64(session,&RegistryMem64,3,&[h,name,0,4,data,4,0,0,0])==0;
        w[3]=0;w[4]=query;w[5]=length;ok&=write32(length,4)&&r::call(session,&RegistryMem64,3,true,8,&w)==0&&phys(query,4,false).is_some_and(|v|ptr::read_unaligned(v.cast::<u32>())==77);
        ok&=r::nt_call64(session,&RegistryMem64,4,&[h,0,0,0,0,0,0,0,0])==0&&session.handles_closed();
    }else{ok=false;}
    ok&=direct_api("advapi32.dll","RegOpenKeyExW")==Some(173)&&direct_api("ntdll.dll","NtOpenKeyEx")==Some(194)&&direct_api("kernel32.dll","RegOpenKeyExW").is_none();
    ok&=direct_filter(entry)==Some(0)&&direct_filter(0)==Some(entry)&&direct_filter(a).is_none();
    LIVE_REG=None;DIRECT_REG_CALLS=0;DIRECT_REG_GET_CALLS=0;DIRECT_REG_GET_OK=0;DIRECT_USER_PATH_OK=0;DIRECT_NT_LAST=0;DIRECT_FILTER_CALLS=0;DIRECT_EXCEPTION_FILTER=0;
    ptr::write_bytes(p,0,640);direct_set_error(0);ok
}
// Shared PE32 clock conversion: 100Hz PIT, real elapsed milliseconds,
// 32-bit wrap. The diagnostic cannot provide a sub-10ms timer period.
unsafe fn direct_mm_period(period:u32,begin:bool)->u32{
    if !(10..=1000).contains(&period){return 97;}
    let v=&mut DIRECT_TIMER_PERIODS[(period-10)as usize];
    if begin{if let Some(n)=v.checked_add(1){*v=n;0}else{97}}
    else if *v!=0{*v-=1;0}else{97}
}
unsafe fn direct_mm_caps(v:u64,n:u32)->u32{
    if n<8||phys(v,8,true).is_none(){return 97;}
    if write32(v,10)&&write32(v+4,1000){0}else{97}
}
unsafe fn direct_mm_fixture()->bool{
    let v=STACK+0xc80;
    let ok=crate::pe32_startup::tick_count(0)==0&&crate::pe32_startup::tick_count(429496730)==4&&
        direct_mm_caps(v,8)==0&&phys(v,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u32>())==10&&ptr::read_unaligned(p.add(4).cast::<u32>())==1000)&&
        direct_mm_caps(v,7)==97&&direct_mm_caps(1,8)==97&&direct_mm_period(1,true)==97&&direct_mm_period(10,true)==0&&
        direct_mm_period(10,true)==0&&direct_mm_period(10,false)==0&&direct_mm_period(10,false)==0&&direct_mm_period(10,false)==97&&
        direct_api("WINMM.dll","timeGetTime")==Some(207)&&direct_api("KERNEL32.dll","timeGetTime").is_none();
    DIRECT_TIMER_PERIODS=[0;991];ok
}
// Query the original verified source bytes, not fabricated file versions.
// Only the diagnostic's private root and exact bundled image names.
unsafe fn direct_version_resource(v:u64,wide:bool)->Result<&'static[u8],u32>{
    let mut b=[0u8;260];let n=read_ascii(v,wide,&mut b).ok_or(87u32)?;
    serial::write("H5K: CHROME64_VERSION_REQUEST|");serial::line(core::str::from_utf8(&b[..n]).unwrap_or("?"));
    let p=direct_path(v,wide).ok_or(123u32)?;
    let (src,len)=if p.bytes()==b"chrome.exe"{DIRECT_SOURCE}
    else if p.bytes()==b"chrome_elf.dll"{DIRECT_ELF_SOURCE}
    else if p.bytes()==b"chrome.dll"{DIRECT_CORE_SOURCE}
    else{return Err(2);};
    if src.is_null()||len==0{return Err(2);}
    let file=core::slice::from_raw_parts(src,len);
    crate::win_version::resource(file).ok_or(1812)
}
unsafe fn direct_version_size(v:u64,handle:u64,wide:bool,flags:u32)->u64{
    DIRECT_VERSION_CALLS+=1;
    if flags!=0&&flags!=2{direct_set_error(50);return 0;}
    if handle!=0&&!write32(handle,0){direct_set_error(998);return 0;}
    match direct_version_resource(v,wide){
        Ok(b)=>{DIRECT_VERSION_SUCCESSES+=1;b.len()as u64},
        Err(e)=>{direct_set_error(e);0}
    }
}
unsafe fn direct_version_get(v:u64,cap:u64,out:u64,wide:bool,flags:u32)->bool{
    DIRECT_VERSION_CALLS+=1;
    if flags!=0&&flags!=2{direct_set_error(50);return false;}
    let b=match direct_version_resource(v,wide){Ok(b)=>b,Err(e)=>{direct_set_error(e);return false;}};
    if (cap as u32 as usize)<b.len(){direct_set_error(122);return false;}
    let Some(p)=phys(out,b.len(),true)else{direct_set_error(998);return false;};
    ptr::copy_nonoverlapping(b.as_ptr(),p,b.len());DIRECT_VERSION_SUCCESSES+=1;true
}
unsafe fn direct_version_query(block:u64,path:u64,out:u64,len:u64)->bool{
    DIRECT_VERSION_CALLS+=1;
    if phys(out,8,true).is_none()||phys(len,4,true).is_none(){direct_set_error(998);return false;}
    let mut key=[0u8;256];let Some(n)=read_ascii(path,true,&mut key)else{direct_set_error(87);return false;};
    let Some(h)=phys(block,2,false)else{direct_set_error(998);return false;};
    let size=ptr::read_unaligned(h.cast::<u16>())as usize;
    if size<8{direct_set_error(13);return false;}
    let Some(p)=phys(block,size,false)else{direct_set_error(998);return false;};
    let data=core::slice::from_raw_parts(p,size);
    let Some((off,count))=crate::win_version::query(data,&key[..n])else{direct_set_error(1812);return false;};
    let Some(address)=block.checked_add(off as u64)else{direct_set_error(87);return false;};
    if !write64(out,address)||!write32(len,count as u32){direct_set_error(998);return false;}
    DIRECT_VERSION_SUCCESSES+=1;true
}
unsafe fn direct_version_fixture()->bool{
    let (src,n)=DIRECT_SOURCE;if src.is_null(){return false;}
    if !crate::win_version::self_test(core::slice::from_raw_parts(src,n)){return false;}
    let a=STACK+0xf00;let b=a+64;let out=a+128;let len=a+144;
    let Some(p)=phys(a,160,true)else{return false;};ptr::write_bytes(p,0,160);
    let mut ok=direct_string(a,32,b"C:\\chrome.exe",true,false)==13&&direct_string(b,32,b"\\",true,false)==1;
    let size=direct_version_size(a,0,true,0);
    if size==0||size>65536{return false;}
    let h=direct_heap_alloc(size);
    if h==0{return false;}
    ok&=direct_version_get(a,size,h,true,0)&&direct_version_query(h,b,out,len);
    let address=ptr::read_unaligned(p.add(128).cast::<u64>());
    ok&=phys(address,4,false).is_some_and(|q|ptr::read_unaligned(q.cast::<u32>())==0xfeef04bd)&&ptr::read_unaligned(p.add(144).cast::<u32>())>=52;
    ok&=!direct_version_get(a,size-1,h,true,0)&&LAST==122;
    ok&=direct_string(b,32,b"\\missing",true,false)==8&&!direct_version_query(h,b,out,len);
    ok&=direct_string(a,32,b"C:\\unknown.exe",true,false)==14&&direct_version_size(a,0,true,0)==0&&LAST==2;
    ok&=release(h)&&direct_api("version.dll","GetFileVersionInfoSizeW")==Some(226)&&direct_api("kernel32.dll","GetFileVersionInfoSizeW").is_none();
    DIRECT_VERSION_CALLS=0;DIRECT_VERSION_SUCCESSES=0;ptr::write_bytes(p,0,160);direct_set_error(0);ok
}
// Product and version queries expose the existing explicit compatibility
// profile (6.1 build 7601 workstation, service-pack fields zero). This is
// not an assertion that Hi5OS is Windows or implements all Windows features.
unsafe fn direct_product(major:u32,minor:u32,spmajor:u32,spminor:u32,out:u64)->bool{
    DIRECT_PRODUCT_CALLS+=1;
    if phys(out,4,true).is_none(){direct_set_error(998);return false;}
    if major<6||major>10||minor>255||spmajor>65535||spminor>65535{
        write32(out,0);direct_set_error(87);return false;
    }
    // Professional workstation profile; for a Vista target use its
    // corresponding Business product code. No server capability claim.
    let product=if major==6&&minor==0{6}else{0x30};
    if !write32(out,product){return false;}
    DIRECT_PRODUCT_OK+=1;true
}
fn direct_condition(mask:u64,types:u32,cond:u8)->u64{
    if types==0||types&!255!=0||!(1..=7).contains(&cond){return mask;}
    let mut result=mask;
    for i in 0..8{if types&(1<<i)!=0{result=(result&!(7u64<<(i*3)))|((cond as u64)<<(i*3));}}
    result
}
fn direct_compare_version(a:u64,b:u64,op:u64)->Option<bool>{
    Some(match op{1=>a==b,2=>a>b,3=>a>=b,4=>a<b,5=>a<=b,_=>return None})
}
unsafe fn direct_verify_version(v:u64,types:u32,mask:u64,wide:bool)->bool{
    let basic=if wide{276}else{148};let size=basic+8;
    let Some(p)=phys(v,size,false)else{direct_set_error(998);return false;};
    if ptr::read_unaligned(p.cast::<u32>())!=size as u32||types==0||types&!255!=0{direct_set_error(87);return false;}
    let d=|i:usize|ptr::read_unaligned(p.add(i).cast::<u32>())as u64;
    let w=|i:usize|ptr::read_unaligned(p.add(i).cast::<u16>())as u64;
    let wanted=[d(8),d(4),d(12),d(16),w(basic+2),w(basic),w(basic+4),p.add(basic+6).read()as u64];
    let actual=[WIN_MINOR as u64,WIN_MAJOR as u64,WIN_BUILD as u64,2,0,0,0,1];
    // Major/minor/service-pack are hierarchical; support same comparison
    // operator across selected components, explicitly reject mixed modes.
    let mut hierarchy=0u64;let mut left=0u64;let mut right=0u64;
    for i in [1usize,0,5,4]{
        if types&(1<<i)==0{continue;}
        let op=(mask>>(i*3))&7;
        if !(1..=5).contains(&op)||hierarchy!=0&&hierarchy!=op{direct_set_error(87);return false;}
        hierarchy=op;left=(left<<16)|actual[i];if wanted[i]>65535{direct_set_error(87);return false;}right=(right<<16)|wanted[i];
    }
    let mut pass=true;
    if hierarchy!=0{pass&=direct_compare_version(left,right,hierarchy).unwrap_or(false);}
    for i in [2usize,3,6,7]{
        if types&(1<<i)==0{continue;}
        let op=(mask>>(i*3))&7;
        let ok=if i==6{match op{6=>Some(actual[i]&wanted[i]==wanted[i]),7=>Some(wanted[i]==0||actual[i]&wanted[i]!=0),_=>None}}
        else{direct_compare_version(actual[i],wanted[i],op)};
        let Some(ok)=ok else{direct_set_error(87);return false;};pass&=ok;
    }
    if !pass{direct_set_error(1150);}pass
}
unsafe fn direct_system_fields(out:u64,ft:u64)->bool{
    let Some(values)=time_fields(ft)else{direct_set_error(87);return false;};
    let Some(p)=phys(out,16,true)else{direct_set_error(998);return false;};
    for(i,n)in values.iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*n);}true
}
unsafe fn direct_fields_filetime(input:u64,out:u64)->bool{
    let Some(p)=phys(input,16,false)else{direct_set_error(998);return false;};
    let mut values=[0u16;8];for(i,n)in values.iter_mut().enumerate(){*n=ptr::read_unaligned(p.add(i*2).cast::<u16>());}
    let Some(ft)=fields_time(values)else{direct_set_error(87);return false;};
    if !write64(out,ft){direct_set_error(998);return false;}true
}
// The existing Hi5Compat local timezone policy is UTC. Explicit fixed-offset
// TIME_ZONE_INFORMATION records are supported; DST rules are rejected rather
// than silently applying an incorrect offset.
static mut DIRECT_TZ_OK:u64=0;
static mut DIRECT_DATE_FORMAT_OK:u64=0;
static mut DIRECT_TIME_FORMAT_OK:u64=0;
unsafe fn direct_tz_bias(tz:u64)->Result<i64,u32>{
    if tz==0{return Ok(0);}
    let p=phys(tz,172,false).ok_or(998u32)?;
    let bias=ptr::read_unaligned(p.cast::<i32>())as i64;
    let sm=ptr::read_unaligned(p.add(70).cast::<u16>());
    let dm=ptr::read_unaligned(p.add(154).cast::<u16>());
    if sm!=0||dm!=0{return Err(50);}
    if !(-1440..=1440).contains(&bias){return Err(87);}
    Ok(bias)
}
unsafe fn direct_tz_convert(tz:u64,input:u64,out:u64,to_local:bool)->Result<(),u32>{
    let bias=direct_tz_bias(tz)?;
    let p=phys(input,16,false).ok_or(998u32)?;
    let mut values=[0u16;8];for(i,v)in values.iter_mut().enumerate(){*v=ptr::read_unaligned(p.add(i*2).cast::<u16>());}
    let ft=fields_time(values).ok_or(87u32)?;
    let offset=bias*60*FT_SECOND as i64;
    let adjusted=ft.checked_add_signed(if to_local{-offset}else{offset}).ok_or(87u32)?;
    let values=time_fields(adjusted).ok_or(87u32)?;
    let p=phys(out,16,true).ok_or(998u32)?;
    for(i,v)in values.iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*v);}
    Ok(())
}
unsafe fn direct_tz_info(out:u64,dynamic:bool)->Result<u64,u32>{
    let len=if dynamic{432}else{172};
    let p=phys(out,len,true).ok_or(998u32)?;ptr::write_bytes(p,0,len);
    for off in [4usize,88]{for(i,c)in "UTC".encode_utf16().enumerate(){ptr::write_unaligned(p.add(off+i*2).cast::<u16>(),c);}}
    if dynamic{for(i,c)in "UTC".encode_utf16().enumerate(){ptr::write_unaligned(p.add(172+i*2).cast::<u16>(),c);}}
    Ok(0) // TIME_ZONE_ID_UNKNOWN, no DST in this private UTC profile.
}
unsafe fn direct_tz_api(id:usize,f:&mut Frame,x:u64)->Result<u64,u32>{
    match id{
        372|373=>{direct_tz_convert(x,f.rdx,f.r8,id==372)?;DIRECT_TZ_OK+=1;serial::line("H5K: DIRECT_TZ_GUEST_OK");Ok(1)},
        374|375=>direct_tz_info(x,id==375),
        376=>{let ft=crate::security::now().unwrap_or(0).saturating_add(11644473600).saturating_mul(FT_SECOND);if direct_system_fields(x,ft){Ok(0)}else{Err(998)}},
        377|378=>{let p=phys(x,8,false).ok_or(998u32)?;let ft=ptr::read_unaligned(p.cast::<u64>());time_fields(ft).ok_or(87u32)?;if write64(f.rdx,ft){Ok(1)}else{Err(998)}},
        _=>Err(120)
    }
}
// Bounded Gregorian date/time pictures for the existing en-US locale
// profile. Current local time follows the existing UTC policy.
const DIRECT_MONTHS:[&str;12]=["January","February","March","April","May","June","July","August","September","October","November","December"];
const DIRECT_WEEKDAYS:[&str;7]=["Sunday","Monday","Tuesday","Wednesday","Thursday","Friday","Saturday"];
fn direct_calendar_literal(out:&mut[u16],n:&mut usize,s:&str)->Result<(),u32>{
    for c in s.encode_utf16(){direct_format_push(out,n,c)?;}Ok(())
}
fn direct_calendar_number(out:&mut[u16],n:&mut usize,mut v:u16,width:usize)->Result<(),u32>{
    let mut rev=[0u16;5];let mut k=0;
    loop{rev[k]=48+v%10;k+=1;v/=10;if v==0{break;}}
    for _ in k..width{direct_format_push(out,n,48)?;}
    for i in (0..k).rev(){direct_format_push(out,n,rev[i])?;}Ok(())
}
fn direct_calendar_picture(date:bool,pic:&[u16],v:[u16;8],force24:bool,out:&mut[u16])->Result<usize,u32>{
    let (mut i,mut n,mut quoted)=(0usize,0usize,false);
    while i<pic.len(){
        let c=pic[i];i+=1;
        if c==39{
            if pic.get(i)==Some(&39){direct_format_push(out,&mut n,39)?;i+=1;}
            else{quoted=!quoted;}
            continue;
        }
        if quoted{direct_format_push(out,&mut n,c)?;continue;}
        let mut k=1;while pic.get(i)==Some(&c){i+=1;k+=1;}
        match (date,c){
            (true,100)=>match k{1|2=>direct_calendar_number(out,&mut n,v[3],k)?,3|4=>{
                let name=DIRECT_WEEKDAYS[v[2]as usize];direct_calendar_literal(out,&mut n,if k==3{&name[..3]}else{name})?;
            },_=>return Err(87)},
            (true,77)=>match k{1|2=>direct_calendar_number(out,&mut n,v[1],k)?,3|4=>{
                let name=DIRECT_MONTHS[v[1]as usize-1];direct_calendar_literal(out,&mut n,if k==3{&name[..3]}else{name})?;
            },_=>return Err(87)},
            (true,121)=>match k{1|2=>direct_calendar_number(out,&mut n,v[0]%100,k)?,4=>direct_calendar_number(out,&mut n,v[0],4)?,_=>return Err(87)},
            (true,103) if k<=2=>direct_calendar_literal(out,&mut n,"AD")?,
            (false,104|72|109|115) if k<=2=>{
                let h=v[4];let val=match c{104 if !force24=>if h%12==0{12}else{h%12},104|72=>h,109=>v[5],_=>v[6]};
                direct_calendar_number(out,&mut n,val,k)?;
            },
            (false,116) if k<=2=>{let marker=if v[4]<12{"AM"}else{"PM"};direct_calendar_literal(out,&mut n,&marker[..k])?;},
            _=>{for _ in 0..k{direct_format_push(out,&mut n,c)?;}}
        }
    }
    if quoted{return Err(87);}Ok(n)
}
unsafe fn direct_calendar_format(id:usize,locale:u64,flags:u32,input:u64,pattern:u64,dst:u64,capacity:i32)->Result<u64,u32>{
    let date=id<=517;let wide=id%2==0;
    if !direct_lcid(locale)||capacity<0{return Err(87);}
    let mut v=[0u16;8];
    if input==0{
        let ft=crate::security::filetime().ok_or(50u32)?;
        v=time_fields(ft).ok_or(87u32)?;
    }else{
        let p=phys(input,16,false).ok_or(998u32)?;
        for(i,c)in v.iter_mut().enumerate(){*c=ptr::read_unaligned(p.add(i*2).cast::<u16>());}
    }
    if date{
        // Date formatting ignores supplied time and recomputes weekday.
        v[4..].fill(0);v=time_fields(fields_time(v).ok_or(87u32)?).ok_or(87u32)?;
    }else if v[4]>=24||v[5]>=60||v[6]>=60{return Err(87);}
    let mut pic=[0u16;256];let mut count=0usize;
    let mode=flags&!0x80000000;
    if pattern!=0{
        if flags!=0{return Err(1004);}
        let mut done=false;
        for i in 0..pic.len(){let c=direct_format_unit(pattern,i,wide)?;if c==0{done=true;break;}pic[i]=if wide{c}else{direct_font_ansi(c as u8)};count+=1;}
        if !done{return Err(122);}
    }else{
        let p=if date{match mode{0|1=>"M/d/yyyy",2=>"dddd, MMMM d, yyyy",8=>"MMMM yyyy",_=>return Err(1004)}}else{
            if mode&!15!=0{return Err(1004);}
            match (mode&1!=0,mode&2!=0,mode&4!=0){
                (true,_,true)=>"h",(true,_,false)=>"h tt",
                (false,true,true)=>"h:mm",(false,true,false)=>"h:mm tt",
                (false,false,true)=>"h:mm:ss",(false,false,false)=>"h:mm:ss tt"
            }
        };
        for c in p.encode_utf16(){pic[count]=c;count+=1;}
    }
    let mut out=[0u16;512];let n=direct_calendar_picture(date,&pic[..count],v,!date&&mode&8!=0,&mut out)?;
    let need=n+1;if capacity==0{return Ok(need as u64);}
    if (capacity as usize)<need{return Err(122);}
    let step=if wide{2}else{1};let p=phys(dst,need*step,true).ok_or(998u32)?;
    for(i,&c)in out[..need].iter().enumerate(){if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),c);}else{*p.add(i)=direct_format_convert(c,true,false)as u8;}}
    Ok(need as u64)
}
unsafe fn direct_calendar_format_fixture()->bool{
    let at=STACK+0x2100;let pic=at+32;let out=at+128;
    let Some(p)=phys(at,256,true)else{return false;};ptr::write_bytes(p,0,256);
    for(i,v)in [2024u16,2,0,29,13,5,7,0].iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*v);}
    let put=|t:&str|{for(i,c)in t.encode_utf16().chain(core::iter::once(0)).enumerate(){ptr::write_unaligned(p.add(32+i*2).cast::<u16>(),c);}};
    let eq=|t:&str|t.encode_utf16().chain(core::iter::once(0)).enumerate().all(|(i,c)|ptr::read_unaligned(p.add(128+i*2).cast::<u16>())==c);
    let mut ok=direct_calendar_format(516,0x400,0,at,0,0,0)==Ok(10)
        &&direct_calendar_format(516,0x409,0,at,0,out,10)==Ok(10)&&eq("2/29/2024")
        &&direct_calendar_format(516,0x409,2,at,0,out,64)==Ok(28)&&eq("Thursday, February 29, 2024")
        &&direct_calendar_format(516,0x409,0,at,0,out,9)==Err(122)
        &&eq("Thursday, February 29, 2024");
    put("yyyy-MM-dd 'day' ddd");
    ok&=direct_calendar_format(516,0x409,0,at,pic,out,64)==Ok(19)&&eq("2024-02-29 day Thu")
        &&direct_calendar_format(516,0x409,1,at,pic,out,64)==Err(1004);
    put("HH:mm:ss");
    ok&=direct_calendar_format(518,0x409,0,at,pic,out,64)==Ok(9)&&eq("13:05:07")
        &&direct_calendar_format(518,0x409,2,at,0,out,64)==Ok(8)&&eq("1:05 PM")
        &&direct_calendar_format(519,0x409,12,at,0,out,64)==Ok(9)
        &&core::slice::from_raw_parts(p.add(128),9)==b"13:05:07\0"
        &&direct_calendar_format(517,0x409,0,at,0,out,64)==Ok(10)
        &&core::slice::from_raw_parts(p.add(128),10)==b"2/29/2024\0"
        &&direct_calendar_format(516,0x411,0,at,0,out,64)==Err(87)
        &&direct_calendar_format(516,0x409,0,at,0,0,64)==Err(998);
    ptr::write_unaligned(p.add(6).cast::<u16>(),30);
    ok&=direct_calendar_format(516,0x409,0,at,0,out,64)==Err(87)
        &&direct_calendar_format(518,0x409,0,at,0,out,64).is_ok()
        &&direct_api("KERNEL32.dll","GetDateFormatW")==Some(516)
        &&direct_api("USER32.dll","GetDateFormatW").is_none();
    ptr::write_bytes(p,0,256);ok
}
unsafe fn direct_tz_fixture()->bool{
    let a=STACK+0x900;let b=a+16;let tz=b+16;let Some(p)=phys(a,464,true)else{return false;};
    ptr::write_bytes(p,0,464);
    let Some(ft)=fields_time([2024,2,0,29,1,15,42,123])else{return false;};
    if !direct_system_fields(a,ft)||direct_tz_convert(0,a,b,true).is_err(){return false;}
    let expected=core::slice::from_raw_parts(p,16);if expected!=core::slice::from_raw_parts(p.add(16),16){return false;}
    if direct_tz_info(tz,true)!=Ok(0){return false;}
    ptr::write_unaligned(p.add(32).cast::<i32>(),300);
    if direct_tz_convert(tz,a,b,true).is_err(){return false;}
    let shifted=ft-300*60*FT_SECOND;let Some(v)=time_fields(shifted)else{return false;};
    if ptr::read_unaligned(p.add(16+6).cast::<u16>())!=v[3]||ptr::read_unaligned(p.add(16+8).cast::<u16>())!=v[4]{return false;}
    if direct_tz_convert(tz,b,b,false).is_err()||core::slice::from_raw_parts(p,16)!=core::slice::from_raw_parts(p.add(16),16){return false;}
    ptr::write_unaligned(p.add(32+70).cast::<u16>(),3);
    let ok=direct_tz_convert(tz,a,b,true)==Err(50);ptr::write_bytes(p,0,464);ok
}
unsafe fn direct_group_affinity(thread:u64,out:u64)->bool{
    if thread!=u64::MAX-1{direct_set_error(6);return false;}
    let Some(p)=phys(out,16,true)else{direct_set_error(998);return false;};
    ptr::write_bytes(p,0,16);ptr::write_unaligned(p.cast::<u64>(),1);true
}
unsafe fn direct_system_family_fixture()->bool{
    let a=STACK+0x1200;let b=a+320;let Some(p)=phys(a,384,true)else{return false;};
    ptr::write_bytes(p,0,384);
    let mut ok=direct_product(6,1,0,0,b)&&ptr::read_unaligned(p.add(320).cast::<u32>())==0x30;
    ok&=direct_product(6,0,0,0,b)&&ptr::read_unaligned(p.add(320).cast::<u32>())==6;
    ok&=!direct_product(5,1,0,0,b)&&LAST==87&&!direct_product(6,1,0,0,1);
    ok&=write32(a,284)&&version_info(a,true);
    let mask=direct_condition(0,3,3);
    ok&=direct_verify_version(a,3,mask,true)&&write32(a+4,10)&&!direct_verify_version(a,3,mask,true)&&LAST==1150;
    ok&=write32(a+4,6)&&write32(a+8,0)&&direct_verify_version(a,3,mask,true);
    ok&=!direct_verify_version(a,3,direct_condition(mask,1,1),true)&&LAST==87;
    let ft=116444736000000000u64;
    ok&=direct_system_fields(a,ft)&&direct_fields_filetime(a,b)&&phys(b,8,false).is_some_and(|q|ptr::read_unaligned(q.cast::<u64>())==ft);
    ok&=direct_group_affinity(u64::MAX-1,b)&&phys(b,8,false).is_some_and(|q|ptr::read_unaligned(q.cast::<u64>())==1)&&!direct_group_affinity(17,b);
    DIRECT_PRODUCT_CALLS=0;DIRECT_PRODUCT_OK=0;ptr::write_bytes(p,0,384);direct_set_error(0);ok
}

// Every API slot has a full imm32 ID. Unbound IDs reach the same
// fail-closed dispatcher; there is no implicit success for reserved slots.
unsafe fn direct_stub_mapping(active:bool){
    let raw=ptr::addr_of!(DATA.0)as u64;
    let pt=ptr::addr_of_mut!(PT1.0).cast::<u64>();
    for i in 0..DIRECT_STUB_PAGES{
        let offset=DIRECT_STUB_OFFSET+i*4096;
        pt.add(offset/4096).write(if active{(raw+offset as u64)|5}else{0});
    }
}
unsafe fn direct_make_stubs(d:*mut u8){
    assert!(DIRECT_NAMES.len()<=DIRECT_API_CAPACITY);
    ptr::write_bytes(d.add(DIRECT_STUB_OFFSET),0xcc,DIRECT_STUB_PAGES*4096);
    for id in 0..DIRECT_API_CAPACITY{
        let v=(id as u32).to_le_bytes();
        let code=[0xb8u8,v[0],v[1],v[2],v[3],0xcd,0x81,0xc3];
        ptr::copy_nonoverlapping(code.as_ptr(),d.add(DIRECT_STUB_OFFSET+id*16),code.len());
    }
    for (slot,id,wide) in [(0,DIRECT_EXCEPTION_ID,true),(1,DIRECT_MSG_ID,true),(2,DIRECT_WINDOW_ID,true),(3,DIRECT_THREAD_ID,false),(4,DIRECT_ONCE_ID,false),(5,DIRECT_FONT_ENUM_ID,false),(6,DIRECT_POS_ID,false),(7,DIRECT_HOOK_ID,true),(8,FULL3_CALLBACK_ID,true)]{
        let v=(id as u32).to_le_bytes();let p=d.add(DIRECT_GATE_OFFSET+slot*16);
        if wide{
            let code=[0x48u8,0x89,0xc1,0xb8,v[0],v[1],v[2],v[3],0xcd,0x81,0x0f,0x0b];
            ptr::copy_nonoverlapping(code.as_ptr(),p,code.len());
        }else{
            let code=[0x89u8,0xc1,0xb8,v[0],v[1],v[2],v[3],0xcd,0x81,0x0f,0x0b];
            ptr::copy_nonoverlapping(code.as_ptr(),p,code.len());
        }
    }
}
unsafe fn direct_capacity_fixture()->bool{
    let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();
    let pt=ptr::addr_of!(PT1.0).cast::<u64>();
    let root=cpu::cr3();
    let mut ok=DIRECT_API_CAPACITY==4096&&DIRECT_NAMES.len()<=DIRECT_API_CAPACITY
        &&DIRECT_GATE==DIRECT_STUB+65536&&DIRECT_GATE_OFFSET>=0x53000;
    for id in 0..DIRECT_API_CAPACITY{
        let p=d.add(DIRECT_STUB_OFFSET+id*16);
        ok&=*p==0xb8&&ptr::read_unaligned(p.add(1).cast::<u32>())==id as u32
            &&*p.add(5)==0xcd&&*p.add(6)==0x81&&*p.add(7)==0xc3;
    }
    for(slot,id,wide)in [(0,DIRECT_EXCEPTION_ID,true),(1,DIRECT_MSG_ID,true),(2,DIRECT_WINDOW_ID,true),(3,DIRECT_THREAD_ID,false),(4,DIRECT_ONCE_ID,false),(5,DIRECT_FONT_ENUM_ID,false),(6,DIRECT_POS_ID,false),(7,DIRECT_HOOK_ID,true),(8,FULL3_CALLBACK_ID,true)]{
        let p=d.add(DIRECT_GATE_OFFSET+slot*16);let off=if wide{4}else{3};
        ok&=ptr::read_unaligned(p.add(off).cast::<u32>())==id as u32
            &&*p.add(off+4)==0xcd&&*p.add(off+5)==0x81&&*p.add(off+6)==0x0f&&*p.add(off+7)==0x0b;
    }
    direct_stub_mapping(true);
    for i in 0..DIRECT_STUB_PAGES{
        let off=DIRECT_STUB_OFFSET+i*4096;
        ok&=pt.add(off/4096).read()==(d as u64+off as u64)|5
            &&phys(AUX+off as u64,4096,false).is_some()&&phys(AUX+off as u64,1,true).is_none();
    }
    direct_stub_mapping(false);
    ok&=phys(DIRECT_STUB,1,false).is_none()&&phys(DIRECT_GATE,1,false).is_none();
    // Execute the last available slot at genuine CPL3. While unbound,
    // it must reach the dispatcher with ID 4095 and be rejected.
    if ok&&DIRECT_NAMES.len()<DIRECT_API_CAPACITY{
        let last=DIRECT_STUB+(DIRECT_API_CAPACITY as u64-1)*16;
        H5_TRIAL_RIP=0;H5_TRIAL_FAULT=0;DIRECT_LAST_REJECTED_ID=u64::MAX;
        let status=enter(last,100);
        ok&=status==4&&H5_TRIAL_RIP==last+7&&DIRECT_LAST_REJECTED_ID==DIRECT_API_CAPACITY as u64-1&&cpu::cr3()==root;
        if ok{serial::line("H5K: DIRECT_CAPACITY_LAST_SLOT_CPL3_REJECT_OK");}
    }
    // Attempt a real guest write to the final API slot: CPU page
    // protection must fault, and the code byte must remain unchanged.
    if ok{
        let last=DIRECT_STUB+(DIRECT_API_CAPACITY as u64-1)*16;
        let mut code=alloc::vec![0x48u8,0xb8];code.extend_from_slice(&last.to_le_bytes());
        code.extend_from_slice(&[0xc6,0x00,0x90,0xc3]);
        ptr::copy_nonoverlapping(code.as_ptr(),d.add(0x3700),code.len());
        H5_TRIAL_RIP=0;H5_TRIAL_FAULT=0;
        let status=enter(AUX+0x3700,100);
        ok&=status==2&&H5_TRIAL_FAULT==last&&*d.add(DIRECT_STUB_OFFSET+(DIRECT_API_CAPACITY-1)*16)==0xb8&&cpu::cr3()==root;
        ptr::write_bytes(d.add(0x3700),0,code.len());
        if ok{serial::line("H5K: DIRECT_CAPACITY_RX_WRITE_FAULT_OK");}
    }
    for i in 0..DIRECT_STUB_PAGES{ok&=pt.add(DIRECT_STUB_OFFSET/4096+i).read()==0;}
    H5_TRIAL_STATUS=0;H5_TRIAL_RIP=0;H5_TRIAL_FAULT=0;DIRECT_LAST_REJECTED_ID=u64::MAX;
    if ok{
        serial::metric("H5K: DIRECT_API_CAPACITY=",DIRECT_API_CAPACITY as u64);
        serial::metric("H5K: DIRECT_API_BOUND_NAMES=",DIRECT_NAMES.len()as u64);
        serial::metric("H5K: DIRECT_API_RX_PAGES=",DIRECT_STUB_PAGES as u64);
    }
    ok
}
// Win32 guest data structures only. This does NOT grant kernel permissions,
// implement access tokens or apply a Windows DACL to a Hi5FS object.
// Unsupported object/callback ACE formats are rejected rather than trusted.
unsafe fn direct_sid_len(v:u64)->Option<usize>{
    let p=phys(v,8,false)?;
    if *p!=1||*p.add(1)>15{return None;}
    let n=8+4*(*p.add(1)as usize);
    phys(v,n,false)?;Some(n)
}
unsafe fn direct_acl_info(v:u64)->Option<(usize,usize,u16,u8)>{
    if v%4!=0{return None;}
    let h=phys(v,8,false)?;
    let rev=*h;
    let cap=ptr::read_unaligned(h.add(2).cast::<u16>())as usize;
    let count=ptr::read_unaligned(h.add(4).cast::<u16>());
    if !matches!(rev,2|4)||cap<8||cap%4!=0||count as usize>(cap-8)/16{return None;}
    let p=phys(v,cap,false)?;
    let mut at=8usize;
    for _ in 0..count{
        if at+8>cap{return None;}
        let ace=p.add(at);
        let size=ptr::read_unaligned(ace.add(2).cast::<u16>())as usize;
        if !matches!(*ace,0|1)||size<16||size%4!=0||at.checked_add(size)?>cap{return None;}
        if direct_sid_len(v.checked_add((at+8)as u64)?)?!=size-8{return None;}
        at+=size;
    }
    Some((cap,at,count,rev))
}
unsafe fn direct_acl_init(v:u64,n:u32,rev:u32)->Result<u64,u32>{
    if !matches!(rev,2|4){return Err(1305);}
    if v%4!=0||n<8||n>65535||n%4!=0{return Err(87);}
    let p=phys(v,n as usize,true).ok_or(998u32)?;
    ptr::write_bytes(p,0,n as usize);
    *p=rev as u8;ptr::write_unaligned(p.add(2).cast::<u16>(),n as u16);
    Ok(1)
}
unsafe fn direct_acl_add(v:u64,rev:u32,mask:u32,sid:u64,denied:bool)->Result<u64,u32>{
    if !matches!(rev,2|4){return Err(1305);}
    let (cap,used,count,oldrev)=direct_acl_info(v).ok_or(1336u32)?;
    let len=direct_sid_len(sid).ok_or(1337u32)?;
    let size=8+len;
    if used+size>cap{return Err(1344);}
    let mut saved=[0u8;68];
    ptr::copy_nonoverlapping(phys(sid,len,false).ok_or(998u32)?,saved.as_mut_ptr(),len);
    let p=phys(v,cap,true).ok_or(998u32)?;
    let a=p.add(used);
    *a=denied as u8;*a.add(1)=0;
    ptr::write_unaligned(a.add(2).cast::<u16>(),size as u16);
    ptr::write_unaligned(a.add(4).cast::<u32>(),mask);
    ptr::copy_nonoverlapping(saved.as_ptr(),a.add(8),len);
    *p=oldrev.max(rev as u8);
    ptr::write_unaligned(p.add(4).cast::<u16>(),count+1);
    Ok(1)
}
unsafe fn direct_acl_get(v:u64,index:u32,out:u64)->Result<u64,u32>{
    let (cap,_,count,_)=direct_acl_info(v).ok_or(1336u32)?;
    if index>=count as u32{return Err(87);}
    let p=phys(v,cap,false).ok_or(998u32)?;
    let mut at=8usize;
    for _ in 0..index{at+=ptr::read_unaligned(p.add(at+2).cast::<u16>())as usize;}
    if !write64(out,v.checked_add(at as u64).ok_or(87u32)?){return Err(998);}
    Ok(1)
}
unsafe fn direct_sd_init(v:u64,rev:u32)->Result<u64,u32>{
    if rev!=1{return Err(1305);}
    let p=phys(v,40,true).ok_or(998u32)?;
    ptr::write_bytes(p,0,40);*p=1;Ok(1)
}
unsafe fn direct_sd_set(v:u64,present:bool,acl:u64,defaulted:bool)->Result<u64,u32>{
    let p=phys(v,40,true).ok_or(998u32)?;
    let old=ptr::read_unaligned(p.add(2).cast::<u16>());
    if *p!=1||old&0x8000!=0{return Err(1338);}
    if present&&acl!=0&&direct_acl_info(acl).is_none(){return Err(1336);}
    let mut control=old&!0x0004;
    if present{
        control=(control&!0x0008)|4|if defaulted{8}else{0};
        ptr::write_unaligned(p.add(32).cast::<u64>(),acl);
    }
    ptr::write_unaligned(p.add(2).cast::<u16>(),control);Ok(1)
}
unsafe fn direct_sd_get(v:u64,present:u64,acl_out:u64,defaulted:u64)->Result<u64,u32>{
    let p=phys(v,4,false).ok_or(998u32)?;
    if *p!=1{return Err(1338);}
    let control=ptr::read_unaligned(p.add(2).cast::<u16>());
    if phys(present,4,true).is_none()||phys(acl_out,8,true).is_none()||phys(defaulted,4,true).is_none(){return Err(998);}
    if control&4==0{return if write32(present,0){Ok(1)}else{Err(998)};}
    let acl=if control&0x8000!=0{
        let q=phys(v,20,false).ok_or(998u32)?;
        let off=ptr::read_unaligned(q.add(16).cast::<u32>())as u64;
        if off==0{0}else{if off<20||off%4!=0{return Err(1338);}v.checked_add(off).ok_or(1338u32)?}
    }else{
        let q=phys(v,40,false).ok_or(998u32)?;
        ptr::read_unaligned(q.add(32).cast::<u64>())
    };
    if acl!=0&&direct_acl_info(acl).is_none(){return Err(1336);}
    if !write64(acl_out,acl)||!write32(defaulted,(control&8!=0)as u32)||!write32(present,1){return Err(998);}
    Ok(1)
}
unsafe fn direct_sid_init(v:u64,authority:u64,count:u8)->Result<u64,u32>{
    if count>15{return Err(87);}
    let a=phys(authority,6,false).ok_or(998u32)?;
    let mut saved=[0u8;6];ptr::copy_nonoverlapping(a,saved.as_mut_ptr(),6);
    let p=phys(v,8+4*count as usize,true).ok_or(998u32)?;
    *p=1;*p.add(1)=count;ptr::copy_nonoverlapping(saved.as_ptr(),p.add(2),6);
    // Subauthority values are caller-owned, as with InitializeSid.
    Ok(1)
}
// Isolated standard-user security context. No host account mapping or
// filesystem ACL enforcement is implied by these Win32 query adapters.
static mut DIRECT_SID_ALLOCS:[u64;64]=[0;64];
static mut DIRECT_TOKEN_OK:u64=0;
const DIRECT_WORLD_SID:[u8;12]=[1,1,0,0,0,0,0,1,0,0,0,0];
const DIRECT_AUTH_SID:[u8;12]=[1,1,0,0,0,0,0,5,11,0,0,0];
const DIRECT_USERS_SID:[u8;16]=[1,2,0,0,0,0,0,5,32,0,0,0,33,2,0,0];
const DIRECT_USER_SID:[u8;28]=[1,5,0,0,0,0,0,5,21,0,0,0,1,0,0,0,1,0,0,0,1,0,0,0,232,3,0,0];
const DIRECT_INTEGRITY_SID:[u8;12]=[1,1,0,0,0,0,0,16,0,32,0,0];
unsafe fn direct_sid_allocate(authority:u64,count:u8,sub:[u32;8],out:u64)->Result<u64,u32>{
    if count>8{return Err(87);}
    if phys(out,8,true).is_none(){return Err(998);}
    let a=phys(authority,6,false).ok_or(998u32)?;
    let mut auth=[0u8;6];ptr::copy_nonoverlapping(a,auth.as_mut_ptr(),6);
    let i=(&*ptr::addr_of!(DIRECT_SID_ALLOCS)).iter().position(|&h|h==0).ok_or(8u32)?;
    let size=8+4*count as usize;
    let h=direct_heap_alloc(size as u64);if h==0{return Err(8);}
    let Some(p)=phys(h,size,true)else{release(h);return Err(998);};
    *p=1;*p.add(1)=count;ptr::copy_nonoverlapping(auth.as_ptr(),p.add(2),6);
    for j in 0..count as usize{ptr::write_unaligned(p.add(8+j*4).cast::<u32>(),sub[j]);}
    if !write64(out,h){release(h);return Err(998);}
    DIRECT_SID_ALLOCS[i]=h;Ok(1)
}
unsafe fn direct_sid_free(h:u64)->Result<u64,u32>{
    if h==0{return Ok(0);}
    if !(&*ptr::addr_of!(DIRECT_SID_ALLOCS)).contains(&h)||!release(h){return Err(87);}
    Ok(0)
}
unsafe fn direct_sid_member(token:u64,sid:u64,out:u64)->Result<u64,u32>{
    if token!=0{let access=token_access(token).ok_or(6u32)?;if access&8==0{return Err(5);}}
    let n=direct_sid_len(sid).ok_or(1337u32)?;
    let p=phys(sid,n,false).ok_or(998u32)?;
    let b=core::slice::from_raw_parts(p,n);
    let member=[DIRECT_WORLD_SID.as_slice(),DIRECT_AUTH_SID.as_slice(),DIRECT_USERS_SID.as_slice(),DIRECT_USER_SID.as_slice()].contains(&b);
    if !write32(out,member as u32){return Err(998);}Ok(1)
}
unsafe fn direct_token_query(h:u64,class:u32,out:u64,cap:u32,required:u64)->Result<u64,u32>{
    let access=token_access(h).ok_or(6u32)?;if access&8==0{return Err(5);}
    let groups:[&[u8];3]=[&DIRECT_WORLD_SID,&DIRECT_AUTH_SID,&DIRECT_USERS_SID];
    let size:usize=match class{1=>16+DIRECT_USER_SID.len(),2=>8+16*groups.len()+groups.iter().map(|s|s.len()).sum::<usize>(),3|8|18|20=>4,25=>16+DIRECT_INTEGRITY_SID.len(),_=>return Err(50)};
    if !write32(required,size as u32){return Err(998);}
    if (cap as usize)<size{return Err(122);}
    let p=phys(out,size,true).ok_or(998u32)?;ptr::write_bytes(p,0,size);
    match class{
        1|25=>{
            let (sid,attrs):(&[u8],u32)=if class==1{(&DIRECT_USER_SID,0)}else{(&DIRECT_INTEGRITY_SID,0x60)};
            ptr::write_unaligned(p.cast::<u64>(),out+16);
            ptr::write_unaligned(p.add(8).cast::<u32>(),attrs);
            ptr::copy_nonoverlapping(sid.as_ptr(),p.add(16),sid.len());
        },
        2=>{
            ptr::write_unaligned(p.cast::<u32>(),groups.len()as u32);
            let mut offset=8+16*groups.len();
            for(i,sid)in groups.iter().enumerate(){
                let entry=p.add(8+16*i);
                ptr::write_unaligned(entry.cast::<u64>(),out+offset as u64);
                ptr::write_unaligned(entry.add(8).cast::<u32>(),7);
                ptr::copy_nonoverlapping(sid.as_ptr(),p.add(offset),sid.len());offset+=sid.len();
            }
        },
        8|18=>ptr::write_unaligned(p.cast::<u32>(),1), // primary, default elevation type
        3|20=>{}, // no privileges and not elevated
        _=>unreachable!()
    }Ok(1)
}
unsafe fn direct_token_api(id:usize,f:&Frame)->Result<u64,u32>{
    let x=f.rcx;let y=f.rdx;let z=f.r8;
    match id{
        405=>{
            let mut sub=[0u32;8];sub[0]=z as u32;sub[1]=f.r9 as u32;
            for i in 2..8{sub[i]=arg(f,(i as u64+3)*8).ok_or(998u32)? as u32;}
            let out=arg(f,88).ok_or(998u32)?;
            direct_sid_allocate(x,y as u8,sub,out)
        },
        406=>direct_sid_free(x),
        407..=409=>{
            direct_sid_len(x).ok_or(1337u32)?;
            let p=phys(x,8,false).ok_or(998u32)?;
            match id{407=>if (y as u32)<*p.add(1)as u32{Ok(x+8+4*y as u32 as u64)}else{Err(87)},408=>Ok(x+1),_=>Ok(x+2)}
        },
        410=>{
            let n=direct_sid_len(z).ok_or(1337u32)?;
            if (x as u32 as usize)<n{return Err(122);}
            let p=phys(z,n,false).ok_or(998u32)?;let q=phys(y,n,true).ok_or(998u32)?;ptr::copy(p,q,n);Ok(1)
        },
        411=>direct_sid_member(x,y,z),
        412=>token_open(x,y as u32,z).map(|_|1),
        413=>direct_token_query(x,y as u32,z,f.r9 as u32,arg(f,40).ok_or(998u32)?),
        _=>Err(87)
    }
}
unsafe fn direct_token_fixture()->bool{
    let a=STACK+0x1e00;let out=a+8;let result=a+16;let buf=a+32;let required=a+160;
    let Some(p)=phys(a,192,true)else{return false;};ptr::write_bytes(p,0,192);*p.add(5)=5;
    let mut ok=direct_sid_allocate(a,9,[0;8],out)==Err(87)&&direct_sid_allocate(a,2,[32,544,0,0,0,0,0,0],out)==Ok(1);
    let h=ptr::read_unaligned(p.add(8).cast::<u64>());
    ok&=direct_sid_len(h)==Some(16)&&direct_sid_member(0,h,result)==Ok(1)&&ptr::read_unaligned(p.add(16).cast::<u32>())==0;
    ok&=direct_sid_free(h)==Ok(0)&&direct_sid_free(h)==Err(87);
    ok&=direct_sid_allocate(a,2,[32,545,0,0,0,0,0,0],out)==Ok(1);
    let h=ptr::read_unaligned(p.add(8).cast::<u64>());
    ok&=direct_sid_member(0,h,result)==Ok(1)&&ptr::read_unaligned(p.add(16).cast::<u32>())==1&&direct_sid_free(h)==Ok(0);
    ok&=token_open(u64::MAX,0x100,out)==Err(5)&&token_open(u64::MAX,8,out)==Ok(());
    let t=ptr::read_unaligned(p.add(8).cast::<u64>());
    ok&=direct_token_query(t,20,0,0,required)==Err(122)&&ptr::read_unaligned(p.add(160).cast::<u32>())==4;
    ok&=direct_token_query(t,20,buf,4,required)==Ok(1)&&ptr::read_unaligned(p.add(32).cast::<u32>())==0;
    ok&=direct_token_query(t,2,buf,128,required)==Ok(1)&&ptr::read_unaligned(p.add(32).cast::<u32>())==3;
    ok&=direct_token_query(t,1,buf,128,required)==Ok(1)&&direct_sid_len(buf+16)==Some(28);
    ok&=direct_close(t)&&direct_token_query(t,20,buf,4,required)==Err(6);
    ok&=direct_api("ADVAPI32.dll","AllocateAndInitializeSid")==Some(405)&&direct_api("KERNEL32.dll","AllocateAndInitializeSid").is_none();
    ptr::write_bytes(p,0,192);ok
}
// WinTrust ABI boundary. No Authenticode provider or root store is installed.
// Fail closed: verified/pinned boot bytes are NOT an Authenticode verdict.
static mut DIRECT_TRUST_CALLS:u64=0;
static mut DIRECT_TRUST_REFUSALS:u64=0;
const DIRECT_TRUST_PROVIDER_UNKNOWN:u32=0x800b0001;
const DIRECT_TRUST_ACTION_UNKNOWN:u32=0x800b0002;
const DIRECT_TRUST_INVALIDARG:u32=0x80070057;
// WINTRUST_ACTION_GENERIC_VERIFY_V2 in Windows GUID memory order.
const DIRECT_TRUST_GENERIC:[u8;16]=[0x6b,0xc5,0xaa,0x00,0x44,0xcd,0xd0,0x11,0x8c,0xc2,0x00,0xc0,0x4f,0xc2,0x95,0xee];
unsafe fn direct_trust_request(action:u64,data:u64)->u32{
    let Some(g)=phys(action,16,false)else{return DIRECT_TRUST_INVALIDARG;};
    if core::slice::from_raw_parts(g,16)!=DIRECT_TRUST_GENERIC{return DIRECT_TRUST_ACTION_UNKNOWN;}
    let Some(h)=phys(data,4,false)else{return DIRECT_TRUST_INVALIDARG;};
    let size=ptr::read_unaligned(h.cast::<u32>());
    if size!=80&&size!=88{return DIRECT_TRUST_INVALIDARG;}
    let Some(p)=phys(data,size as usize,false)else{return DIRECT_TRUST_INVALIDARG;};
    let state_action=ptr::read_unaligned(p.add(48).cast::<u32>());
    let state=ptr::read_unaligned(p.add(56).cast::<u64>());
    // A close of an empty state is harmless; this is cleanup, not verification.
    if state_action==2{return if state==0{0}else{DIRECT_TRUST_INVALIDARG};}
    if state_action>1||state!=0{return DIRECT_TRUST_INVALIDARG;}
    let choice=ptr::read_unaligned(p.add(32).cast::<u32>());
    if choice==1{
        let file=ptr::read_unaligned(p.add(40).cast::<u64>());
        let Some(q)=phys(file,32,false)else{return DIRECT_TRUST_INVALIDARG;};
        if ptr::read_unaligned(q.cast::<u32>())!=32{return DIRECT_TRUST_INVALIDARG;}
        let path=ptr::read_unaligned(q.add(8).cast::<u64>());
        let handle=ptr::read_unaligned(q.add(16).cast::<u64>());
        if path==0&&handle==0{return DIRECT_TRUST_INVALIDARG;}
        if path!=0&&phys(path,2,false).is_none(){return DIRECT_TRUST_INVALIDARG;}
    }else if !(2..=5).contains(&choice){return DIRECT_TRUST_INVALIDARG;}
    // Every verification request remains untrusted until a real cryptographic
    // provider verifies the signed bytes, certificate chain and policy.
    DIRECT_TRUST_PROVIDER_UNKNOWN
}
unsafe fn direct_trust_fixture()->bool{
    let a=STACK+0x1e00;let data=a+16;let file=a+112;let path=a+144;
    let Some(p)=phys(a,192,true)else{return false;};ptr::write_bytes(p,0,192);
    ptr::copy_nonoverlapping(DIRECT_TRUST_GENERIC.as_ptr(),p,16);
    let mut ok=write32(data,88)&&write32(data+32,1)&&write64(data+40,file)&&write32(file,32)&&write64(file+8,path);
    *p.add(144)=b'x';
    ok&=direct_trust_request(a,data)==DIRECT_TRUST_PROVIDER_UNKNOWN;
    ok&=write32(data+48,1)&&direct_trust_request(a,data)==DIRECT_TRUST_PROVIDER_UNKNOWN;
    ok&=write32(data+48,2)&&direct_trust_request(a,data)==0;
    ok&=write64(data+56,1)&&direct_trust_request(a,data)==DIRECT_TRUST_INVALIDARG;
    ok&=write64(data+56,0)&&write32(data+48,0)&&write32(data,79)&&direct_trust_request(a,data)==DIRECT_TRUST_INVALIDARG;
    ok&=write32(data,80)&&direct_trust_request(a,data)==DIRECT_TRUST_PROVIDER_UNKNOWN;
    *p=0;ok&=direct_trust_request(a,data)==DIRECT_TRUST_ACTION_UNKNOWN;
    ok&=direct_trust_request(0,data)==DIRECT_TRUST_INVALIDARG;
    ok&=direct_api("WINTRUST.dll","WinVerifyTrust")==Some(414)&&direct_api("KERNEL32.dll","WinVerifyTrust").is_none();
    ptr::write_bytes(p,0,192);ok
}
unsafe fn direct_security_call(id:usize,x:u64,y:u64,z:u64,w:u64)->Result<u64,u32>{
    match id{
        248=>direct_acl_init(x,y as u32,z as u32),
        249=>Ok(direct_acl_info(x).is_some()as u64),
        250|251=>direct_acl_add(x,y as u32,z as u32,w,id==251),
        252=>direct_acl_get(x,y as u32,z),
        253=>direct_sd_init(x,y as u32),
        254=>direct_sd_set(x,y as u32!=0,z,w as u32!=0),
        255=>direct_sd_get(x,y,z,w),
        256=>direct_sid_init(x,y,z as u8),
        257=>{
            let Some(n)=direct_sid_len(x)else{return Ok(0);};
            if direct_sid_len(y)!=Some(n){return Ok(0);}
            let a=phys(x,n,false).ok_or(998u32)?;
            let b=phys(y,n,false).ok_or(998u32)?;
            Ok((core::slice::from_raw_parts(a,n)==core::slice::from_raw_parts(b,n))as u64)
        },
        258=>Ok(direct_sid_len(x).is_some()as u64),
        259=>direct_sid_len(x).map(|n|n as u64).ok_or(1337),
        _=>Err(87)
    }
}
unsafe fn direct_security_fixture()->bool{
    let a=STACK+0x1800;let sid=a+128;let second=sid+32;let auth=a+200;
    let sd=a+224;let out=a+288;let acl2=a+336;
    let Some(p)=phys(a,384,true)else{return false;};
    ptr::write_bytes(p,0,384);*p.add(205)=5;*p.add(112)=0xa5;
    let mut ok=direct_security_call(248,a,112,2,0)==Ok(1)
        &&direct_security_call(249,a,0,0,0)==Ok(1)
        &&direct_security_call(248,a,7,2,0)==Err(87)
        &&direct_security_call(248,1,112,2,0)==Err(87)
        &&direct_security_call(248,a,112,9,0)==Err(1305);
    ok&=direct_security_call(256,sid,auth,1,0)==Ok(1)
        &&write32(sid+8,32)
        &&direct_security_call(256,second,auth,1,0)==Ok(1)
        &&write32(second+8,32)
        &&direct_security_call(257,sid,second,0,0)==Ok(1)
        &&direct_security_call(258,sid,0,0,0)==Ok(1)
        &&direct_security_call(259,sid,0,0,0)==Ok(12)
        &&write32(second+8,33)
        &&direct_security_call(257,sid,second,0,0)==Ok(0)
        &&direct_security_call(256,second,auth,16,0)==Err(87)
        &&direct_security_call(258,1,0,0,0)==Ok(0);
    ok&=direct_security_call(251,a,2,0x10,sid)==Ok(1)
        &&direct_security_call(250,a,2,0x20,second)==Ok(1)
        &&direct_security_call(252,a,0,out,0)==Ok(1)
        &&ptr::read_unaligned(p.add(288).cast::<u64>())==a+8
        &&*p.add(8)==1&&ptr::read_unaligned(p.add(12).cast::<u32>())==0x10
        &&direct_security_call(252,a,1,out,0)==Ok(1)
        &&ptr::read_unaligned(p.add(288).cast::<u64>())==a+28
        &&*p.add(28)==0&&ptr::read_unaligned(p.add(32).cast::<u32>())==0x20
        &&direct_security_call(252,a,2,out,0)==Err(87)
        &&direct_security_call(250,a,2,0,1)==Err(1337)
        &&direct_security_call(248,acl2,8,2,0)==Ok(1)
        &&direct_security_call(250,acl2,2,0,sid)==Err(1344)
        &&*p.add(112)==0xa5;
    ok&=direct_security_call(253,sd,1,0,0)==Ok(1)
        &&write64(out+8,0x1234)&&write32(out+16,7)
        &&direct_security_call(255,sd,out,out+8,out+16)==Ok(1)
        &&ptr::read_unaligned(p.add(288).cast::<u32>())==0
        &&ptr::read_unaligned(p.add(296).cast::<u64>())==0x1234
        &&ptr::read_unaligned(p.add(304).cast::<u32>())==7
        &&direct_security_call(254,sd,1,a,1)==Ok(1)
        &&direct_security_call(255,sd,out,out+8,out+16)==Ok(1)
        &&ptr::read_unaligned(p.add(288).cast::<u32>())==1
        &&ptr::read_unaligned(p.add(296).cast::<u64>())==a
        &&ptr::read_unaligned(p.add(304).cast::<u32>())==1
        &&direct_security_call(254,sd,1,0,0)==Ok(1)
        &&direct_security_call(255,sd,out,out+8,out+16)==Ok(1)
        &&ptr::read_unaligned(p.add(296).cast::<u64>())==0
        &&direct_security_call(254,sd,0,1,1)==Ok(1)
        &&direct_security_call(254,sd,1,1,0)==Err(1336)
        &&direct_security_call(253,sd,2,0,0)==Err(1305);
    // Corrupted ACE length must not escape the declared ACL.
    ptr::write_unaligned(p.add(10).cast::<u16>(),0xffff);
    ok&=direct_security_call(249,a,0,0,0)==Ok(0)
        &&direct_security_call(252,a,0,out,0)==Err(1336);
    // Validate high ID encoding and correct DLL resolution after 256 entries.
    let d=ptr::addr_of!(DATA.0).cast::<u8>();
    ok&=ptr::read_unaligned(d.add(DIRECT_STUB_OFFSET+259*16+1).cast::<u32>())==259
        &&direct_api("ADVAPI32.dll","GetLengthSid")==Some(259)
        &&direct_api("KERNEL32.dll","GetLengthSid").is_none();
    ptr::write_bytes(p,0,384);direct_set_error(0);ok
}


// Bounded, private pagefile-backed sections. A single active view per section
// is supported; file-backed, named, inherited, executable and cross-process
// sections are explicitly unsupported. The persistent bytes belong to the
// section, not the handle or the view. No Windows security policy is bypassed.
struct DirectMapping{object:u64,bytes:alloc::vec::Vec<u8>,protect:u32,view:u64,offset:usize,len:usize,writable:bool}
static mut DIRECT_MAPPINGS:alloc::vec::Vec<DirectMapping>=alloc::vec::Vec::new();
static mut DIRECT_MAPPING_NEXT:u64=1;
static mut DIRECT_OBJECTS:crate::compat_objects::Table=crate::compat_objects::Table::new();
unsafe fn direct_mapping_reset(){
    (&mut *ptr::addr_of_mut!(DIRECT_MUTEXES)).clear();DIRECT_MUTEX_NEXT=1;DIRECT_MUTEX_OK=0;
    (&mut *ptr::addr_of_mut!(DIRECT_MAPPINGS)).clear();(&mut *ptr::addr_of_mut!(DIRECT_OBJECTS)).clear();DIRECT_MAPPING_NEXT=1;DIRECT_MAPPING_OK=0;DIRECT_DUPLICATE_OK=0;DIRECT_MODULE_LOOKUP_OK=0;
}
unsafe fn direct_mapping_create(file:u64,sa:u64,prot:u32,high:u32,low:u32,name:u64)->Result<u64,u32>{
    serial::metric("H5K: DIRECT_SECTION_FILE=",file);serial::metric("H5K: DIRECT_SECTION_PROTECT=",prot as u64);
    serial::metric("H5K: DIRECT_SECTION_SIZE=",((high as u64)<<32)|low as u64);
    serial::metric("H5K: DIRECT_SECTION_NAMED=",(name!=0)as u64);
    serial::metric("H5K: DIRECT_SECTION_SECURITY=",(sa!=0)as u64);
    if file!=u64::MAX||name!=0{return Err(50);}
    if !matches!(prot,2|4){return Err(50);}
    if sa!=0{
        let p=phys(sa,24,false).ok_or(998u32)?;
        if ptr::read_unaligned(p.cast::<u32>())!=24{return Err(87);}
        let sd=ptr::read_unaligned(p.add(8).cast::<u64>());
        let inherit=ptr::read_unaligned(p.add(16).cast::<u32>());
        serial::metric("H5K: DIRECT_SECTION_INHERIT=",inherit as u64);
        if inherit!=0{return Err(50);}
        // Private unnamed section, creator receives original handle. An empty
        // DACL denies future opens; no named or inherited handles
        // are supported by this section implementation. Reject any other DACL
        // or security owner/group/SACL policy instead of silently ignoring it.
        if sd!=0{
            let p=phys(sd,40,false).ok_or(998u32)?;
            let ctl=ptr::read_unaligned(p.add(2).cast::<u16>());
            serial::metric("H5K: DIRECT_SECTION_SD_CONTROL=",ctl as u64);
            if *p!=1||ctl&!0x000c!=0||ctl&4==0{return Err(50);}
            if [8,16,24].iter().any(|&i|ptr::read_unaligned(p.add(i).cast::<u64>())!=0){return Err(50);}
            let acl=ptr::read_unaligned(p.add(32).cast::<u64>());
            let (_,_,count,_)=direct_acl_info(acl).ok_or(1336u32)?;
            serial::metric("H5K: DIRECT_SECTION_DACL_ACE_COUNT=",count as u64);
            if count!=0{return Err(50);}
        }
    }
    if high!=0||low==0{return Err(87);}
    let n=low as usize;
    let t=&mut *ptr::addr_of_mut!(DIRECT_MAPPINGS);
    if t.len()>=32||n>8*1024*1024||t.iter().map(|m|m.bytes.len()).sum::<usize>()+n>16*1024*1024{return Err(8);}
    let mut bytes=alloc::vec::Vec::new();bytes.try_reserve_exact(n).map_err(|_|8u32)?;bytes.resize(n,0);
    let object=DIRECT_MAPPING_NEXT;DIRECT_MAPPING_NEXT=DIRECT_MAPPING_NEXT.checked_add(1).ok_or(8u32)?;
    let rights=0x000f0005|if prot==4{2}else{0};
    let h=(&mut *ptr::addr_of_mut!(DIRECT_OBJECTS)).insert(1,object,crate::compat_objects::Kind::Section,rights).map_err(direct_object_error)?;
    t.push(DirectMapping{object,bytes,protect:prot,view:0,offset:0,len:0,writable:false});
    direct_set_error(0);DIRECT_MAPPING_OK+=1;Ok(h)
}
unsafe fn direct_mapping_flags(base:u64,n:usize,prot:u32)->bool{
    let Some(flags)=direct_page_flags(prot)else{return false;};
    let Some((start,end))=direct_page_span(base,n as u64)else{return false;};
    for at in (start..end).step_by(4096){
        if direct_vm_pte(at).is_none_or(|p|p.read()&0x000ffffffffff000==0){return false;}
    }
    for at in (start..end).step_by(4096){let p=direct_vm_pte(at).unwrap();p.write((p.read()&0x000ffffffffff000)|flags);}
    flush();true
}
unsafe fn direct_mapping_view(h:u64,access:u32,high:u32,low:u32,n:u64)->Result<u64,u32>{
    let t=&mut *ptr::addr_of_mut!(DIRECT_MAPPINGS);
    let handle=(&*ptr::addr_of!(DIRECT_OBJECTS)).get(1,h).filter(|v|v.kind==crate::compat_objects::Kind::Section).ok_or(6u32)?;
    let m=t.iter_mut().find(|m|m.object==handle.object).ok_or(6u32)?;
    let writable=matches!(access,2|6|0xf001f);
    let required=if writable{2}else{4};
    if handle.rights&required!=required{return Err(5);}
    if !writable&&access!=4{return Err(50);}
    if writable&&m.protect!=4{return Err(5);}
    if m.view!=0{return Err(50);}
    let off=((high as u64)<<32)|low as u64;
    if off%65536!=0||off>=m.bytes.len()as u64{return Err(1132);}
    let off=off as usize;
    let len=if n==0{m.bytes.len()-off}else{usize::try_from(n).map_err(|_|87u32)?};
    if len==0||off.checked_add(len).is_none_or(|e|e>m.bytes.len()){return Err(87);}
    let base=direct_virtual_alloc(0,len as u64,0x3000,4);
    if base==0{return Err(LAST);}
    for i in (0..len).step_by(4096){
        let count=(len-i).min(4096);
        let Some(p)=phys(base+i as u64,count,true)else{direct_virtual_free(base,0,0x8000);return Err(998);};
        ptr::copy_nonoverlapping(m.bytes.as_ptr().add(off+i),p,count);
    }
    if !writable&&!direct_mapping_flags(base,len,2){direct_virtual_free(base,0,0x8000);return Err(998);}
    m.view=base;m.offset=off;m.len=len;m.writable=writable;Ok(base)
}
unsafe fn direct_mapping_sync(m:&mut DirectMapping,n:usize)->Result<(),u32>{
    if n>m.len{return Err(87);}
    if !m.writable{return Ok(());}
    for i in (0..n).step_by(4096){
        let count=(n-i).min(4096);
        let p=phys(m.view+i as u64,count,false).ok_or(998u32)?;
        ptr::copy_nonoverlapping(p,m.bytes.as_mut_ptr().add(m.offset+i),count);
    }Ok(())
}
unsafe fn direct_mapping_flush(base:u64,n:u64)->Result<u64,u32>{
    let t=&mut *ptr::addr_of_mut!(DIRECT_MAPPINGS);
    let m=t.iter_mut().find(|m|m.view==base&&base!=0).ok_or(487u32)?;
    let len=if n==0{m.len}else{usize::try_from(n).map_err(|_|87u32)?};
    direct_mapping_sync(m,len)?;Ok(1)
}
unsafe fn direct_mapping_unmap(base:u64)->Result<u64,u32>{
    let t=&mut *ptr::addr_of_mut!(DIRECT_MAPPINGS);
    let i=t.iter().position(|m|m.view==base&&base!=0).ok_or(487u32)?;
    let m=&mut t[i];let len=m.len;
    direct_mapping_sync(m,len)?;
    if !direct_virtual_free(base,0,0x8000){return Err(LAST);}
    m.view=0;m.len=0;m.writable=false;
    if (&*ptr::addr_of!(DIRECT_OBJECTS)).references(m.object,crate::compat_objects::Kind::Section)==0{t.remove(i);}Ok(1)
}
fn direct_object_error(e:crate::compat_objects::Error)->u32{
    match e{crate::compat_objects::Error::InvalidHandle=>6,crate::compat_objects::Error::AccessDenied=>5,crate::compat_objects::Error::Capacity=>8}
}
unsafe fn direct_mapping_close(h:u64)->Option<bool>{
    if !(crate::compat_objects::SECTION_HANDLE_BASE..crate::compat_objects::SECTION_HANDLE_BASE+0x10000).contains(&h){return None;}
    let table=&mut *ptr::addr_of_mut!(DIRECT_OBJECTS);
    let entry=match table.close(1,h){Ok(v)=>v,Err(e)=>{direct_set_error(direct_object_error(e));return Some(false);}};
    if entry.kind==crate::compat_objects::Kind::Mutex{
        if table.references(entry.object,entry.kind)==0{
            let mutexes=&mut *ptr::addr_of_mut!(DIRECT_MUTEXES);
            if let Some(i)=mutexes.iter().position(|m|m.id==entry.object){mutexes.swap_remove(i);}
        }
        return Some(true);
    }
    if entry.kind!=crate::compat_objects::Kind::Section{return Some(true);}
    let t=&mut *ptr::addr_of_mut!(DIRECT_MAPPINGS);
    if let Some(i)=t.iter().position(|m|m.object==entry.object&&m.view==0){
        if table.references(entry.object,entry.kind)==0{t.remove(i);}
    }Some(true)
}
unsafe fn direct_duplicate_handle(source_process:u64,source:u64,target_process:u64,out:u64,rights:u32,inherit:bool,options:u32)->Result<u64,u32>{
    serial::metric("H5K: DIRECT_DUP_SOURCE_PROCESS=",source_process);
    serial::metric("H5K: DIRECT_DUP_TARGET_PROCESS=",target_process);
    serial::metric("H5K: DIRECT_DUP_RIGHTS=",rights as u64);
    serial::metric("H5K: DIRECT_DUP_OPTIONS=",options as u64);
    if source_process!=u64::MAX||target_process!=u64::MAX||inherit||options&!3!=0{return Err(50);}
    if phys(out,8,true).is_none(){return Err(998);}
    let result=(&mut *ptr::addr_of_mut!(DIRECT_OBJECTS)).duplicate(1,source,1,if options&2!=0{None}else{Some(rights)});
    if options&1!=0{let _=direct_mapping_close(source);}
    let new=result.map_err(direct_object_error)?;
    if !write64(out,new){let _=direct_mapping_close(new);return Err(998);}
    DIRECT_DUPLICATE_OK+=1;Ok(1)
}
unsafe fn direct_module_containing(pc:u64)->Option<(u64,usize)>{
    for (active,base,size) in [(true,DIRECT_BASE,DIRECT_BACKING.1),(DIRECT_SHARED_ACTIVE,DIRECT_SHARED_BASE,DIRECT_SHARED_BACKING.1),(DIRECT_CORE_ACTIVE,DIRECT_CORE_BASE,DIRECT_CORE_BACKING.1)]{
        if active&&size!=0&&pc>=base&&pc-base<size as u64&&phys(pc,1,false).is_some(){return Some((base,size));}
    }None
}
unsafe fn direct_pc_to_file_header(pc:u64,out:u64)->u64{
    if phys(out,8,true).is_none(){direct_set_error(998);return 0;}
    let base=direct_module_containing(pc).map(|x|x.0).unwrap_or(0);
    if !write64(out,base){return 0;}
    if base!=0{DIRECT_MODULE_LOOKUP_OK+=1;}base
}
// Read loaded PE exception directory; no unwind or exception delivery claim.
unsafe fn direct_lookup_function(pc:u64,out:u64,history:u64)->u64{
    if phys(out,8,true).is_none(){direct_set_error(998);return 0;}
    if history!=0&&phys(history,216,true).is_none(){direct_set_error(998);return 0;}
    let _=write64(out,0);
    let Some((base,size))=direct_module_containing(pc)else{return 0;};
    let (src,n)=if base==DIRECT_CORE_BASE{DIRECT_CORE_SOURCE}else if base==DIRECT_SHARED_BASE||DIRECT_COMPANION_PROBE{DIRECT_ELF_SOURCE}else if NATIVE_EDITOR_ACTIVE{NATIVE_EDITOR_SOURCE}else{DIRECT_SOURCE};
    if src.is_null(){return 0;}
    let bytes=core::slice::from_raw_parts(src,n);
    let read=|off:u64,out:&mut[u8]|->Result<(),&'static str>{
        let p=usize::try_from(off).map_err(|_|"module offset")?;
        let end=p.checked_add(out.len()).ok_or("module overflow")?;
        out.copy_from_slice(bytes.get(p..end).ok_or("module read")?);Ok(())
    };
    let Ok(plan)=crate::pe64_pages::Plan::open(n as u64,read)else{return 0;};
    let (rva,len)=plan.dirs[3];
    if len==0||len%12!=0||len>8*1024*1024||rva.checked_add(len).is_none_or(|e|e as usize>size){return 0;}
    let Some(p)=phys(base+rva as u64,len as usize,false)else{return 0;};
    let count=(len/12)as usize;
    let rel=(pc-base)as u32;
    let mut previous=0u32;
    let mut match_at=None;
    for i in 0..count{
        let q=p.add(i*12);
        let begin=ptr::read_unaligned(q.cast::<u32>());let end=ptr::read_unaligned(q.add(4).cast::<u32>());let unwind=ptr::read_unaligned(q.add(8).cast::<u32>());
        if begin>=end||begin<previous||end as usize>size||unwind==0||unwind as usize>=size||unwind%4!=0{return 0;}
        previous=end;
        if rel>=begin&&rel<end{match_at=Some(base+rva as u64+i as u64*12);}
    }
    let _=write64(out,base);
    match_at.unwrap_or(0)
}
unsafe fn direct_module_fixture(entry:u64)->bool{
    let out=STACK+0x1f00;
    let mut ok=direct_pc_to_file_header(entry,out)==DIRECT_BASE&&phys(out,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==DIRECT_BASE);
    ok&=direct_pc_to_file_header(u64::MAX,out)==0&&phys(out,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0);
    ok&=direct_pc_to_file_header(entry,1)==0;
    let rf=direct_lookup_function(entry,out,0);
    ok&=rf==0||phys(rf,12,false).is_some();
    let _=write64(out,0);DIRECT_MODULE_LOOKUP_OK=0;direct_set_error(0);ok
}
unsafe fn direct_mapping_overlap(v:u64,n:u64)->bool{
    let end=v.saturating_add(n.max(1));
    (&*ptr::addr_of!(DIRECT_MAPPINGS)).iter().any(|m|m.view!=0&&v<m.view+m.len.div_ceil(4096)as u64*4096&&end>m.view)
}
unsafe fn direct_mapping_fixture()->bool{
    let a=STACK+0x1c00;let sd=a+32;let acl=a+80;
    let Some(p)=phys(a,128,true)else{return false;};ptr::write_bytes(p,0,128);
    if !write32(a,24)||!write64(a+8,sd)||direct_sd_init(sd,1)!=Ok(1)||direct_acl_init(acl,32,2)!=Ok(1)||direct_sd_set(sd,true,acl,false)!=Ok(1){return false;}
    let h=match direct_mapping_create(u64::MAX,a,4,0,131072,0){Ok(v)=>v,Err(_)=>return false};
    if direct_mapping_close(h)!=Some(true)||!write32(a+16,1)||direct_mapping_create(u64::MAX,a,4,0,4096,0)!=Err(50){return false;}
    if !write32(a+16,0)||direct_sd_set(sd,true,0,false)!=Ok(1)||direct_mapping_create(u64::MAX,a,4,0,4096,0)!=Err(1336){return false;}
    ptr::write_bytes(p,0,128);
    let h=match direct_mapping_create(u64::MAX,0,4,0,8192,0){Ok(v)=>v,Err(_)=>return false};
    let v=match direct_mapping_view(h,2,0,0,0){Ok(v)=>v,Err(_)=>return false};
    let mut ok=phys(v,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0)
        &&write64(v,0x12345678)&&write32(v+4096,0xfeed)
        &&direct_mapping_view(h,2,0,0,0)==Err(50)
        &&direct_mapping_flush(v,8193)==Err(87)&&direct_mapping_flush(v,0)==Ok(1)
        &&direct_mapping_overlap(v+4096,4096)&&direct_mapping_unmap(v)==Ok(1)
        &&phys(v,1,false).is_none();
    let v2=match direct_mapping_view(h,4,0,0,0){Ok(v)=>v,Err(_)=>return false};
    ok&=phys(v2,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0x12345678)
        &&phys(v2+4096,4,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u32>())==0xfeed)
        &&!write32(v2,0)&&direct_mapping_close(h)==Some(true)
        &&direct_mapping_view(h,4,0,0,0)==Err(6)&&direct_mapping_unmap(v2)==Ok(1)
        &&direct_mapping_create(1,0,4,0,4096,0)==Err(50)
        &&direct_mapping_create(u64::MAX,0,4,0,0,0)==Err(87);
    let h=match direct_mapping_create(u64::MAX,0,4,0,4096,0){Ok(v)=>v,Err(_)=>return false,};
    let out=STACK+0x1d00;
    ok&=crate::compat_objects::self_test()
        &&direct_duplicate_handle(u64::MAX,h,u64::MAX,out,4,false,0)==Ok(1);
    let alias=phys(out,8,false).map(|p|ptr::read_unaligned(p.cast::<u64>())).unwrap_or(0);
    ok&=alias!=0&&alias!=h&&direct_mapping_view(alias,2,0,0,0)==Err(5)
        &&direct_duplicate_handle(u64::MAX,alias,u64::MAX,out,6,false,0)==Err(5)
        &&direct_duplicate_handle(u64::MAX,h,1,out,0,false,2)==Err(50)
        &&direct_mapping_close(h)==Some(true);
    let v=direct_mapping_view(alias,4,0,0,0).unwrap_or(0);
    ok&=v!=0&&direct_mapping_close(alias)==Some(true)&&direct_mapping_unmap(v)==Ok(1);
    let _=write64(out,0);direct_mapping_reset();direct_set_error(0);ok
}


// Device-dependent bitmap backing for the isolated GDI desktop. Real
// COLORREF pixels live in bounded host allocations; only opaque handles
// cross the guest boundary. No screen/window DC presentation is claimed.
const BITMAP_BASE:u64=0x58000000;
struct DirectBitmap{h:u64,w:usize,height:usize,bpp:u16,dimension:[i32;2],pixels:alloc::vec::Vec<u32>}
static mut DIRECT_BITMAPS:alloc::vec::Vec<DirectBitmap>=alloc::vec::Vec::new();
static mut DIRECT_BITMAP_NEXT:u64=BITMAP_BASE+1;
unsafe fn direct_bitmap_index(h:u64)->Option<usize>{
    (&*ptr::addr_of!(DIRECT_BITMAPS)).iter().position(|b|b.h==h)
}
unsafe fn direct_bitmap_create(w:i32,h:i32,bpp:u16,bits:u64)->Result<u64,u32>{
    if w<0||h<0||w>4096||h>4096||!matches!(bpp,1|32){return Err(87);}
    let (w,h,bpp)=if w==0||h==0{(1usize,1usize,1u16)}else{(w as usize,h as usize,bpp)};
    let count=w.checked_mul(h).ok_or(8u32)?;
    let table=&mut *ptr::addr_of_mut!(DIRECT_BITMAPS);
    if table.len()>=256||table.iter().map(|v|v.pixels.len()).sum::<usize>().checked_add(count).is_none_or(|n|n>8*1024*1024){return Err(8);}
    let stride=if bpp==1{((w+15)/16)*2}else{w*4};
    let src=if bits==0{None}else{Some(phys(bits,stride*h,false).ok_or(998u32)?)};
    let mut pixels=alloc::vec::Vec::new();pixels.try_reserve_exact(count).map_err(|_|8u32)?;pixels.resize(count,0);
    if let Some(p)=src{
        for yy in 0..h{for xx in 0..w{
            pixels[yy*w+xx]=if bpp==1{
                if *p.add(yy*stride+xx/8)&(0x80>>(xx%8))!=0{0xffffff}else{0}
            }else{
                let q=p.add(yy*stride+xx*4);*q.add(2)as u32|((*q.add(1)as u32)<<8)|((*q as u32)<<16)
            };
        }}
    }
    table.try_reserve(1).map_err(|_|8u32)?;
    let handle=DIRECT_BITMAP_NEXT;DIRECT_BITMAP_NEXT=handle.checked_add(1).ok_or(8u32)?;
    table.push(DirectBitmap{h:handle,w,height:h,bpp,dimension:[0,0],pixels});
    serial::metric("H5K: DIRECT_BITMAP_WIDTH=",w as u64);serial::metric("H5K: DIRECT_BITMAP_HEIGHT=",h as u64);
    Ok(handle)
}
unsafe fn direct_bitmap_object(h:u64,cap:u64,out:u64)->Result<u64,u32>{
    let (w,height,bpp)=if h==BITMAP_BASE{(1,1,1)}else{
        let b=(&*ptr::addr_of!(DIRECT_BITMAPS)).get(direct_bitmap_index(h).ok_or(6u32)?).ok_or(6u32)?;(b.w,b.height,b.bpp)
    };
    if out==0{return Ok(32);}
    if cap<32{return Err(122);}
    let p=phys(out,32,true).ok_or(998u32)?;ptr::write_bytes(p,0,32);
    for (i,v) in [(4,w as u32),(8,height as u32),(12,if bpp==1{((w+15)/16*2)as u32}else{(w*4)as u32})]{
        ptr::write_unaligned(p.add(i).cast::<u32>(),v);
    }
    ptr::write_unaligned(p.add(16).cast::<u16>(),1);ptr::write_unaligned(p.add(18).cast::<u16>(),bpp);
    // DDB bits are deliberately not exposed as a guest or kernel pointer.
    Ok(32)
}
unsafe fn direct_bitmap_dc(h:u64)->Result<(usize,crate::compat_dc::Dc),u32>{
    let dc=(&*ptr::addr_of!(DIRECT_DC)).get(h,DIRECT_THREAD_CURRENT as u32+1).ok_or(6u32)?;
    if dc.target!=crate::compat_dc::Target::Memory{return Err(50);}
    let i=direct_bitmap_index(dc.state.bitmap).ok_or(50u32)?;
    Ok((i,dc))
}
fn direct_bitmap_color(bpp:u16,v:u32)->u32{if bpp==1{if v&0xffffff==0{0}else{0xffffff}}else{v&0xffffff}}
unsafe fn direct_bitmap_pixel(dc:u64,x:i32,y:i32,color:Option<u32>)->Result<u64,u32>{
    let(i,_)=direct_bitmap_dc(dc)?;
    let b=&mut (&mut *ptr::addr_of_mut!(DIRECT_BITMAPS))[i];
    if x<0||y<0||x as usize>=b.w||y as usize>=b.height{return Err(87);}
    let at=y as usize*b.w+x as usize;
    if let Some(c)=color{b.pixels[at]=direct_bitmap_color(b.bpp,c);}
    Ok(b.pixels[at]as u64)
}
fn direct_bitmap_rop(rop:u32,src:u32,dst:u32,pat:u32)->Option<u32>{
    Some(match rop{0x00cc0020=>src,0x008800c6=>src&dst,0x00ee0086=>src|dst,0x00660046=>src^dst,
        0x00330008=>!src,0x00550009=>!dst,0x00f00021=>pat,0x005a0049=>pat^dst,0x00000042=>0,0x00ff0062=>0xffffff,_=>return None}&0xffffff)
}
unsafe fn direct_bitmap_blit(dst:u64,rect:[i32;4],src:u64,srect:[i32;4],rop:u32)->Result<u64,u32>{
    let(di,dd)=direct_bitmap_dc(dst)?;
    let [x,y,w,h]=rect;let [sx,sy,sw,sh]=srect;
    if w<0||h<0||w>4096||h>4096{return Err(87);}
    if direct_bitmap_rop(rop,0,0,0).is_none(){return Err(50);}
    let needs_src=matches!(rop,0x00cc0020|0x008800c6|0x00ee0086|0x00660046|0x00330008);
    let needs_pat=matches!(rop,0x00f00021|0x005a0049);
    let pat=if needs_pat{match (&*ptr::addr_of!(DIRECT_GDI)).get(dd.state.brush){
        Some(crate::compat_gdi::Object::Brush{style:0,color,..})=>color,_=>return Err(50)
    }}else{0};
    let source=if needs_src{
        if sw<=0||sh<=0||sw>4096||sh>4096{return Err(87);}
        Some(direct_bitmap_dc(src)?)
    }else{None};
    let table=&mut *ptr::addr_of_mut!(DIRECT_BITMAPS);
    let dw=table[di].w as i64;let dh=table[di].height as i64;
    let l=(x as i64).max(0);let t=(y as i64).max(0);let r=(x as i64+w as i64).min(dw);let b=(y as i64+h as i64).min(dh);
    if l>=r||t>=b{return Ok(1);}
    let mut snapshot=alloc::vec::Vec::new();
    if let Some((si,sd))=source{
        snapshot.try_reserve_exact(((r-l)*(b-t))as usize).map_err(|_|8u32)?;
        let bitmap=&table[si];
        for py in t..b{for px in l..r{
            let u=sx as i64+(px-x as i64)*sw as i64/w as i64;
            let v=sy as i64+(py-y as i64)*sh as i64/h as i64;
            if u<0||v<0||u>=bitmap.w as i64||v>=bitmap.height as i64{return Err(87);}
            let c=bitmap.pixels[v as usize*bitmap.w+u as usize];
            // Mono source expands through destination text/background colors;
            // color-to-mono uses the source DC background as the white key.
            let c=if bitmap.bpp==1&&table[di].bpp==32{if c==0{dd.state.text}else{dd.state.background}}
                else if bitmap.bpp==32&&table[di].bpp==1{if c==sd.state.background{0xffffff}else{0}}else{c};
            snapshot.push(c);
        }}
    }
    let d=&mut table[di];let mut i=0;
    for py in t..b{for px in l..r{
        let at=py as usize*d.w+px as usize;
        let c=direct_bitmap_rop(rop,if needs_src{snapshot[i]}else{0},d.pixels[at],pat).ok_or(50u32)?;
        d.pixels[at]=direct_bitmap_color(d.bpp,c);i+=1;
    }}
    Ok(1)
}
unsafe fn direct_bitmap_api(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    let owner=DIRECT_THREAD_CURRENT as u32+1;
    match id{
        577=>{
            let dc=(&*ptr::addr_of!(DIRECT_DC)).get(x,owner).ok_or(6u32)?;
            let bpp=if dc.target==crate::compat_dc::Target::Memory{
                direct_bitmap_index(dc.state.bitmap).map_or(1,|i|(&*ptr::addr_of!(DIRECT_BITMAPS))[i].bpp)
            }else{32};
            direct_bitmap_create(y as i32,z as i32,bpp,0)
        },
        578=>{if z!=1||!matches!(w,1|32){return Err(50);}direct_bitmap_create(x as i32,y as i32,w as u16,arg(f,40).ok_or(998u32)?)},
        579=>direct_bitmap_pixel(x,y as i32,z as i32,None),
        580|581=>{let c=direct_bitmap_pixel(x,y as i32,z as i32,Some(w as u32))?;Ok(if id==581{1}else{c})},
        582|583|584=>{
            let h=arg(f,40).ok_or(998u32)? as i32;
            if id==583{
                let rop=arg(f,48).ok_or(998u32)? as u32;
                return direct_bitmap_blit(x,[y as i32,z as i32,w as i32,h],0,[0;4],rop);
            }
            let src=arg(f,48).ok_or(998u32)?;let sx=arg(f,56).ok_or(998u32)? as i32;let sy=arg(f,64).ok_or(998u32)? as i32;
            let (sw,sh,rop)=if id==582{(w as i32,h,arg(f,72).ok_or(998u32)? as u32)}else{
                let dc=(&*ptr::addr_of!(DIRECT_DC)).get(x,owner).ok_or(6u32)?;
                if dc.state.stretch!=3{return Err(50);}
                (arg(f,72).ok_or(998u32)? as i32,arg(f,80).ok_or(998u32)? as i32,arg(f,88).ok_or(998u32)? as u32)
            };
            direct_bitmap_blit(x,[y as i32,z as i32,w as i32,h],src,[sx,sy,sw,sh],rop)
        },
        585=>{
            if !(1..=4).contains(&y){return Err(87);}
            let d=(&mut *ptr::addr_of_mut!(DIRECT_DC)).get_mut(x,owner).ok_or(6u32)?;
            let old=d.state.stretch;d.state.stretch=y as u32;Ok(old as u64)
        },
        586|587=>{
            let i=direct_bitmap_index(x).ok_or(6u32)?;
            let b=&mut (&mut *ptr::addr_of_mut!(DIRECT_BITMAPS))[i];
            let out=if id==586{y}else{w};
            if id==586||out!=0{
                let p=phys(out,8,true).ok_or(998u32)?;
                ptr::write_unaligned(p.cast::<i32>(),b.dimension[0]);ptr::write_unaligned(p.add(4).cast::<i32>(),b.dimension[1]);
            }
            if id==587{b.dimension=[y as i32,z as i32];}Ok(1)
        },
        _=>Err(87)
    }
}
// Rectangle drawing is bounded to selected memory bitmaps. No display
// presentation is implied; unsupported DCs and brush styles fail explicitly.
unsafe fn direct_rectangle_draw(id:usize,dc:u64,r:[i32;4],brush:u64)->Result<u64,u32>{
    let (i,_)=direct_bitmap_dc(dc)?;
    let color=if id==590{0}else if id==588&&(1..=31).contains(&brush){
        crate::compat_dc::system_color(brush as u32-1).ok_or(87u32)?
    }else{match (&*ptr::addr_of!(DIRECT_GDI)).get(brush){
        Some(crate::compat_gdi::Object::Brush{style:0,color,..})=>color,
        Some(crate::compat_gdi::Object::Brush{style:1,..})=>return Ok(1),
        Some(crate::compat_gdi::Object::Brush{..})=>return Err(50),_=>return Err(6)
    }};
    let b=&mut (&mut *ptr::addr_of_mut!(DIRECT_BITMAPS))[i];
    let [l,t,r,bottom]=r;
    let x0=(l as i64).clamp(0,b.w as i64);let x1=(r as i64).clamp(0,b.w as i64);
    let y0=(t as i64).clamp(0,b.height as i64);let y1=(bottom as i64).clamp(0,b.height as i64);
    for y in y0..y1{for x in x0..x1{
        if id==589&&x!=l as i64&&x!=r as i64-1&&y!=t as i64&&y!=bottom as i64-1{continue;}
        let at=y as usize*b.w+x as usize;
        let v=if id==590{!b.pixels[at]}else{color};
        b.pixels[at]=direct_bitmap_color(b.bpp,v&0xffffff);
    }}
    Ok(1)
}
unsafe fn direct_rectangle_api(id:usize,f:&Frame)->Result<u64,u32>{
    direct_rectangle_draw(id,f.rcx,direct_rect_read(f.rdx)?,f.r8)
}
unsafe fn direct_rectangle_fixture(dc:u64,at:u64)->bool{
    let Some(p)=phys(at,16,true)else{return false;};
    let Some(white)=crate::compat_gdi::Store::stock_handle(0)else{return false;};
    let Some(black)=crate::compat_gdi::Store::stock_handle(4)else{return false;};
    direct_paint_write_rect(p,[0,0,4,4]);
    let mut f=Frame{rcx:dc,rdx:at,r8:white,..EMPTY_THREAD_FRAME};
    let mut ok=direct_rectangle_api(588,&f)==Ok(1)&&direct_bitmap_pixel(dc,3,3,None)==Ok(0xffffff);
    f.r8=black;
    ok&=direct_rectangle_api(589,&f)==Ok(1)&&direct_bitmap_pixel(dc,0,0,None)==Ok(0)&&direct_bitmap_pixel(dc,1,1,None)==Ok(0xffffff);
    direct_paint_write_rect(p,[1,1,3,3]);
    ok&=direct_rectangle_api(590,&f)==Ok(1)&&direct_bitmap_pixel(dc,1,1,None)==Ok(0)
        &&direct_bitmap_pixel(dc,3,3,None)==Ok(0);
    direct_paint_write_rect(p,[-2,-2,1,1]);f.r8=6;
    ok&=direct_rectangle_api(588,&f)==Ok(1)&&direct_bitmap_pixel(dc,0,0,None)==Ok(0xffffff)
        &&direct_bitmap_pixel(dc,1,0,None)==Ok(0);
    f.rdx=0;ok&=direct_rectangle_api(588,&f)==Err(998);
    ok&=direct_rectangle_draw(588,0,[0,0,1,1],white)==Err(6)
        &&direct_rectangle_draw(588,dc,[0,0,1,1],0)==Err(6)
        &&direct_api("USER32.dll","FillRect")==Some(588)&&direct_api("GDI32.dll","FillRect").is_none()
        &&direct_api("USER32.dll","FrameRect")==Some(589)&&direct_api("USER32.dll","InvertRect")==Some(590);
    ok
}
unsafe fn direct_bitmap_fixture()->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,128,true)else{return false;};ptr::write_bytes(p,0,128);
    let Ok(screen)=direct_user_call(296,0,0)else{return false;};
    let Ok(a)=direct_user_call(303,screen,0)else{return false;};
    let Ok(b)=direct_user_call(303,screen,0)else{return false;};
    let mut f=Frame{rcx:screen,rdx:4,r8:4,..EMPTY_THREAD_FRAME};
    let Ok(first)=direct_bitmap_api(577,&f)else{return false;};
    let Ok(second)=direct_bitmap_api(577,&f)else{return false;};
    let mut ok=direct_user_call(305,a,first)==Ok(BITMAP_BASE)
        &&direct_user_call(305,b,first)==Err(170)&&direct_user_call(305,b,second)==Ok(BITMAP_BASE)
        &&direct_gdi_call(271,first,0,0)==Err(170)&&direct_gdi_call(273,first,32,at)==Ok(32)
        &&ptr::read_unaligned(p.add(4).cast::<u32>())==4&&ptr::read_unaligned(p.add(18).cast::<u16>())==32
        &&direct_font_api(506,first,0)==Ok(7)&&direct_font_api(507,a,7)==Ok(first)
        &&direct_bitmap_pixel(a,1,1,Some(0x123456))==Ok(0x123456)
        &&direct_bitmap_blit(b,[0,0,4,4],a,[0,0,4,4],0x00cc0020)==Ok(1)
        &&direct_bitmap_pixel(b,1,1,None)==Ok(0x123456)
        &&direct_bitmap_blit(b,[2,2,2,2],a,[1,1,1,1],0x00cc0020)==Ok(1)
        &&direct_bitmap_pixel(b,3,3,None)==Ok(0x123456)
        &&direct_bitmap_blit(b,[0,0,1,1],0,[0;4],0x00ff0062)==Ok(1)
        &&direct_bitmap_pixel(b,0,0,None)==Ok(0xffffff)
        &&direct_bitmap_blit(b,[0,0,1,1],0,[0;4],0x00f00021)==Ok(1)
        &&direct_bitmap_pixel(b,0,0,None)==Ok(0xffffff)
        &&direct_bitmap_blit(b,[0,0,1,1],a,[0,0,1,1],0xdeadbeef)==Err(50)
        &&direct_bitmap_pixel(b,-1,0,None)==Err(87)
        &&direct_bitmap_pixel(screen,0,0,None)==Err(50);
    ok&=direct_rectangle_fixture(b,at);
    f.rcx=first;f.rdx=100;f.r8=200;f.r9=at+48;
    ok&=direct_bitmap_api(587,&f)==Ok(1);
    f.rdx=at+48;ok&=direct_bitmap_api(586,&f)==Ok(1)&&ptr::read_unaligned(p.add(48).cast::<i32>())==100&&ptr::read_unaligned(p.add(52).cast::<i32>())==200;
    *p.add(80)=0x80;
    if let Ok(mono)=direct_bitmap_create(2,1,1,at+80){
        ok&=direct_user_call(305,a,mono)==Ok(first)&&direct_bitmap_pixel(a,0,0,None)==Ok(0xffffff)
            &&direct_bitmap_pixel(a,1,0,None)==Ok(0)&&direct_user_call(305,a,BITMAP_BASE)==Ok(mono)
            &&direct_gdi_call(271,mono,0,0)==Ok(1);
    }else{ok=false;}
    ok&=direct_user_call(304,a,0)==Ok(1)&&direct_user_call(304,b,0)==Ok(1)&&direct_user_call(297,0,screen)==Ok(1)
        &&direct_gdi_call(271,first,0,0)==Ok(1)&&direct_gdi_call(271,second,0,0)==Ok(1)
        &&direct_bitmap_create(4097,1,32,0)==Err(87)
        &&direct_api("GDI32.dll","CreateCompatibleBitmap")==Some(577)
        &&direct_api("USER32.dll","CreateCompatibleBitmap").is_none();
    ptr::write_bytes(p,0,128);ok
}
unsafe fn direct_gdi_call(id:usize,x:u64,y:u64,z:u64)->Result<u64,u32>{
    use crate::compat_gdi::{Object,Store};
    let t=&mut *ptr::addr_of_mut!(DIRECT_GDI);
    match id{
        268|269|270=>{
            let o=match id{
                268=>Object::Brush{style:0,color:x as u32&0xffffff,hatch:0},
                269=>{if x>5{return Err(87);}Object::Brush{style:2,color:y as u32&0xffffff,hatch:x}},
                _=>{if x>6||(y as i32)<0||y>32767{return Err(87);}Object::Pen{style:x as u32,width:y as i32,color:z as u32&0xffffff}}
            };
            t.create(o).ok_or(8u32)
        },
        271=>if (&*ptr::addr_of!(FULL2_BRUSHES)).iter().any(|v|v.1==x){Ok(1)}else if let Some(i)=(&*ptr::addr_of!(FULL2_REGIONS)).iter().position(|v|v.0==x){(&mut *ptr::addr_of_mut!(FULL2_REGIONS)).swap_remove(i);Ok(1)}else if (&*ptr::addr_of!(DIRECT_DC)).selected(x){Err(170)}else if x==BITMAP_BASE{Ok(1)}else if let Some(i)=direct_bitmap_index(x){(&mut *ptr::addr_of_mut!(DIRECT_BITMAPS)).swap_remove(i);Ok(1)}else if t.delete(x){Ok(1)}else{Err(6)},
        272=>Store::stock_handle(x as u32).ok_or(50u32),
        273=>{
            if x==BITMAP_BASE||direct_bitmap_index(x).is_some(){return direct_bitmap_object(x,y,z);}
            let o=t.get(x).ok_or(6u32)?;
            let n=if matches!(o,Object::Font{..}){92u64}else{16u64};
            if z==0{return Ok(n);}
            if y<n{return Err(122);}
            let p=phys(z,n as usize,true).ok_or(998u32)?;ptr::write_bytes(p,0,n as usize);
            match o{
                Object::Brush{style,color,hatch}=>{ptr::write_unaligned(p.cast::<u32>(),style);ptr::write_unaligned(p.add(4).cast::<u32>(),color);ptr::write_unaligned(p.add(8).cast::<u64>(),hatch);},
                Object::Pen{style,width,color}=>{ptr::write_unaligned(p.cast::<u32>(),style);ptr::write_unaligned(p.add(4).cast::<i32>(),width);ptr::write_unaligned(p.add(12).cast::<u32>(),color);},
                Object::Font{logfont}=>ptr::copy_nonoverlapping(logfont.as_ptr(),p,92)
            }Ok(n)
        },
        _=>Err(87)
    }
}
// LOGFONT is a logical request, not proof that a matching physical face
// exists. Keep the exact wide descriptor and use a bounded CP1252 conversion
// for the ANSI entry point; no font metrics or rasterization are invented.
fn direct_font_ansi(c:u8)->u16{
    const C:[u16;32]=[0x20ac,0x0081,0x201a,0x0192,0x201e,0x2026,0x2020,0x2021,0x02c6,0x2030,0x0160,0x2039,0x0152,0x008d,0x017d,0x008f,0x0090,0x2018,0x2019,0x201c,0x201d,0x2022,0x2013,0x2014,0x02dc,0x2122,0x0161,0x203a,0x0153,0x009d,0x017e,0x0178];
    if (0x80..=0x9f).contains(&c){C[(c-0x80)as usize]}else{c as u16}
}
unsafe fn direct_font_api(id:usize,x:u64,y:u64)->Result<u64,u32>{
    use crate::compat_gdi::Object;
    match id{
        504|505=>{
            let n=if id==504{92}else{60};
            let p=phys(x,n,false).ok_or(998u32)?;
            let mut logfont=[0u8;92];
            ptr::copy_nonoverlapping(p,logfont.as_mut_ptr(),28);
            if id==504{
                ptr::copy_nonoverlapping(p.add(28),logfont.as_mut_ptr().add(28),64);
            }else{
                for i in 0..32{let v=direct_font_ansi(*p.add(28+i));logfont[28+i*2..30+i*2].copy_from_slice(&v.to_le_bytes());}
            }
            // lfFaceName is a fixed 32-WCHAR buffer with a terminator.
            if !(0..32).any(|i|logfont[28+i*2]==0&&logfont[29+i*2]==0){return Err(87);}
            (&mut *ptr::addr_of_mut!(DIRECT_GDI)).create(Object::Font{logfont}).ok_or(8u32)
        },
        506=>{
            use crate::compat_dc::Target;
            if x==BITMAP_BASE||direct_bitmap_index(x).is_some(){return Ok(7);}
            if let Some(o)=(&*ptr::addr_of!(DIRECT_GDI)).get(x){return Ok(match o{Object::Pen{..}=>1,Object::Brush{..}=>2,Object::Font{..}=>6});}
            let dc=(&*ptr::addr_of!(DIRECT_DC)).get(x,DIRECT_THREAD_CURRENT as u32+1).ok_or(6u32)?;
            Ok(if dc.target==Target::Memory{10}else{3})
        },
        507=>{
            let dc=(&*ptr::addr_of!(DIRECT_DC)).get(x,DIRECT_THREAD_CURRENT as u32+1).ok_or(6u32)?;
            match y as u32{1=>Ok(dc.state.pen),2=>Ok(dc.state.brush),6=>Ok(dc.state.font),7 if dc.target==crate::compat_dc::Target::Memory=>Ok(if dc.state.bitmap==0{BITMAP_BASE}else{dc.state.bitmap}),_=>Err(87)}
        },
        _=>Err(87)
    }
}
unsafe fn direct_font_fixture()->bool{
    use crate::compat_gdi::Store;
    let at=STACK+0x2100;let out=at+128;
    let Some(p)=phys(at,256,true)else{return false;};ptr::write_bytes(p,0,256);
    ptr::write_unaligned(p.cast::<i32>(),-18);
    ptr::write_unaligned(p.add(16).cast::<i32>(),700);
    for(i,c)in "Consolas".encode_utf16().enumerate(){ptr::write_unaligned(p.add(28+i*2).cast::<u16>(),c);}
    let Ok(h)=direct_font_api(504,at,0)else{return false;};
    let Ok(dc)=direct_user_call(303,0,0)else{return false;};
    let stock=Store::stock_handle(13).unwrap();
    let mut ok=direct_font_api(506,h,0)==Ok(6)
        &&direct_font_api(506,dc,0)==Ok(10)
        &&direct_gdi_call(273,h,0,0)==Ok(92)
        &&direct_gdi_call(273,h,91,out)==Err(122)
        &&direct_gdi_call(273,h,92,out)==Ok(92)
        &&core::slice::from_raw_parts(p,92)==core::slice::from_raw_parts(p.add(128),92)
        &&direct_font_api(507,dc,6)==Ok(stock)
        &&direct_user_call(305,dc,h)==Ok(stock)
        &&direct_font_api(507,dc,6)==Ok(h)
        &&direct_gdi_call(271,h,0,0)==Err(170)
        &&direct_user_call(305,dc,stock)==Ok(h)
        &&direct_gdi_call(271,h,0,0)==Ok(1)
        &&direct_font_api(506,h,0)==Err(6)
        &&direct_user_call(304,dc,0)==Ok(1)
        &&direct_font_api(504,0,0)==Err(998)
        &&direct_api("GDI32.dll","CreateFontIndirectW")==Some(504)
        &&direct_api("USER32.dll","CreateFontIndirectW").is_none();
    ptr::write_bytes(p,0,256);*p.add(28)=0x80;
    if let Ok(a)=direct_font_api(505,at,0){
        ok&=direct_gdi_call(273,a,92,out)==Ok(92)
            &&ptr::read_unaligned(p.add(128+28).cast::<u16>())==0x20ac
            &&direct_gdi_call(271,a,0,0)==Ok(1);
    }else{ok=false;}
    ptr::write_bytes(p,0,256);direct_set_error(0);ok
}
// Real build-time native font measurements, scaled to a bounded logical
// size. These are metrics for the fallback atlas, not for an installed
// Windows face. Complex shaping and non-ASCII glyphs are not implemented.
struct DirectTextFace{adv:[u32;95],ascent:u32,descent:u32,mono:bool}
unsafe fn direct_text_face(h:u64)->Result<DirectTextFace,u32>{
    let dc=(&*ptr::addr_of!(DIRECT_DC)).get(h,DIRECT_THREAD_CURRENT as u32+1).ok_or(6u32)?;
    let Some(crate::compat_gdi::Object::Font{logfont})=(&*ptr::addr_of!(DIRECT_GDI)).get(dc.state.font)else{return Err(6);};
    let height=i32::from_le_bytes(logfont[..4].try_into().unwrap());
    let width=i32::from_le_bytes(logfont[4..8].try_into().unwrap());
    if height.unsigned_abs()>512||!(0..=512).contains(&width){return Err(87);}
    let mut name=[0u8;32];for i in 0..32{
        let c=u16::from_le_bytes([logfont[28+i*2],logfont[29+i*2]]);
        if c==0{break;}name[i]=if c<128{(c as u8).to_ascii_lowercase()}else{b'?'};
    }
    let mono=logfont[27]&3==1||[b"consolas".as_slice(),b"courier",b"terminal",b"mono",b"fixedsys",b"cascadia"].iter().any(|p|name.windows(p.len()).any(|w|w==*p));
    let (adv,m)=crate::ui::compat_font_atlas(mono);
    let (em,asc,desc)=(m[0]as u32,m[1]as u32,m[2]as u32);
    if em==0||asc==0||desc==0{return Err(50);}
    let (num,den)=if height<0{(height.unsigned_abs(),em)}else if height>0{(height as u32,asc+desc)}else{(1,1)};
    let scale=|v:u32|(v*num+den/2)/den;
    let ascent=scale(asc).max(1);let descent=if height>0{(height as u32).saturating_sub(ascent)}else{scale(desc)};
    let mut widths=[0u32;95];for (i,a) in adv.iter().enumerate(){widths[i]=scale(*a as u32).max(1);}
    if width>0{
        let mean=(widths.iter().sum::<u32>()+47)/95;
        for a in &mut widths{*a=((*a*width as u32+mean/2)/mean).max(1);}
    }
    Ok(DirectTextFace{adv:widths,ascent,descent,mono})
}
unsafe fn direct_text_api(id:usize,h:u64,y:u64,z:u64,w:u64)->Result<u64,u32>{
    let face=direct_text_face(h)?;
    let height=face.ascent+face.descent;
    match id{
        508|509=>{
            let wide=id==508;let n=if wide{60}else{56};
            let p=phys(y,n,true).ok_or(998u32)?;
            let avg=(face.adv.iter().sum::<u32>()+47)/95;
            let max=*face.adv.iter().max().unwrap();
            let values=[height,face.ascent,face.descent,0,0,avg,max,400,0,96,96];
            ptr::write_bytes(p,0,n);
            for(i,v)in values.iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<u32>(),*v);}
            // TEXTMETRICW/A: 11 LONGs, 4 characters, 5 BYTE flags.
            let chars=[32u8,126,b'?',b' '];
            for(i,c)in chars.iter().enumerate(){if wide{ptr::write_unaligned(p.add(44+i*2).cast::<u16>(),*c as u16);}else{*p.add(44+i)=*c;}}
            let flags=if wide{52}else{48};
            // TMPF_FIXED_PITCH is inverted: clear for monospace.
            *p.add(flags+3)=if face.mono{0x30}else{0x21};
            Ok(1)
        },
        510|511=>{
            let count=z as i32;if !(0..=65536).contains(&count){return Err(87);}
            let wide=id==510;let step=if wide{2}else{1};let mut width=0u32;
            if count>0{
                let p=phys(y,count as usize*step,false).ok_or(998u32)?;
                for i in 0..count as usize{
                    let c=if wide{ptr::read_unaligned(p.add(i*2).cast::<u16>())}else{direct_font_ansi(*p.add(i))};
                    // Explicit replacement glyph from the measured ASCII atlas.
                    let index=if (32..=126).contains(&c){(c-32)as usize}else{(b'?'-32)as usize};
                    width=width.checked_add(face.adv[index]).ok_or(87u32)?;
                }
            }
            let p=phys(w,8,true).ok_or(998u32)?;
            ptr::write_unaligned(p.cast::<u32>(),width);ptr::write_unaligned(p.add(4).cast::<u32>(),height);
            Ok(1)
        },
        _=>Err(87)
    }
}
// Win64 GetTextExtentExPoint: measure the entire string and optionally
// return the number of fitting characters and cumulative advances for the
// fitting prefix. Use the same selected font atlas as GetTextExtentPoint32.
// Validate all guest spans before modifying any output; copy measurements
// into owned scratch storage so overlapping guest buffers cannot alter input.
unsafe fn direct_text_extent_ex(id:usize,h:u64,text:u64,count:i32,max:i32,fit:u64,dx:u64,size:u64)->Result<u64,u32>{
    if !(0..=65536).contains(&count)||max<0{return Err(87);}
    let face=direct_text_face(h)?;
    let n=count as usize;let wide=id==538;let step=if wide{2}else{1};
    let input=if n==0{ptr::null_mut()}else{phys(text,n*step,false).ok_or(998u32)?};
    let size_out=phys(size,8,true).ok_or(998u32)?;
    let fit_out=if fit!=0{Some(phys(fit,4,true).ok_or(998u32)?)}else{None};
    let mut advances=alloc::vec::Vec::<u32>::new();
    if dx!=0&&fit!=0{advances.try_reserve_exact(n).map_err(|_|8u32)?;}
    let mut total=0u32;let mut fitting=0u32;
    for i in 0..n{
        let c=if wide{ptr::read_unaligned(input.add(i*2).cast::<u16>())}else{direct_font_ansi(*input.add(i))};
        let index=if (32..=126).contains(&c){(c-32)as usize}else{(b'?'-32)as usize};
        total=total.checked_add(face.adv[index]).filter(|v|*v<=i32::MAX as u32).ok_or(87u32)?;
        if total<=max as u32{fitting+=1;if dx!=0&&fit!=0{advances.push(total);}}
    }
    // lpDx is optional and is only used when lpnFit is supplied.
    let dx_out=if dx!=0&&fit!=0&&!advances.is_empty(){Some(phys(dx,advances.len()*4,true).ok_or(998u32)?)}else{None};
    if let Some(p)=dx_out{for(i,v)in advances.iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<u32>(),*v);}}
    if let Some(p)=fit_out{ptr::write_unaligned(p.cast::<u32>(),fitting);}
    ptr::write_unaligned(size_out.cast::<u32>(),total);
    ptr::write_unaligned(size_out.add(4).cast::<u32>(),face.ascent+face.descent);
    Ok(1)
}
unsafe fn direct_text_fixture()->bool{
    let at=STACK+0x2100;let out=at+128;let txt=at+224;
    let Some(p)=phys(at,256,true)else{return false;};ptr::write_bytes(p,0,256);
    ptr::write_unaligned(p.cast::<i32>(),-16);*p.add(27)=1;
    let Ok(font)=direct_font_api(504,at,0)else{return false;};
    let Ok(dc)=direct_user_call(303,0,0)else{return false;};
    let mut ok=direct_user_call(305,dc,font).is_ok();
    let (adv,m)=crate::ui::compat_font_atlas(true);
    let height=m[1]as u32+m[2]as u32;
    let expected=adv[(b'A'-32)as usize]as u32+adv[(b'B'-32)as usize]as u32;
    let read=|off:usize|ptr::read_unaligned(p.add(off).cast::<u32>());
    ptr::write_unaligned(p.add(224).cast::<u16>(),65);
    ptr::write_unaligned(p.add(226).cast::<u16>(),66);
    ok&=direct_text_api(508,dc,out,0,0)==Ok(1)
        &&read(128)==height&&read(132)==m[1]as u32&&read(136)==m[2]as u32
        &&ptr::read_unaligned(p.add(128+44).cast::<u16>())==32
        &&*p.add(128+55)&1==0
        &&direct_text_api(510,dc,txt,2,out)==Ok(1)&&read(128)==expected&&read(132)==height
        &&direct_text_api(509,dc,out,0,0)==Ok(1)&&*p.add(128+44)==32;
    let a_width=adv[(b'A'-32)as usize]as u32;
    ok&=write32(at+200,0xabcdef01)&&write32(at+204,0xabcdef02)
        &&direct_text_extent_ex(538,dc,txt,2,a_width as i32,at+192,at+200,out)==Ok(1)
        &&read(128)==expected&&read(132)==height&&read(192)==1&&read(200)==a_width&&read(204)==0xabcdef02
        &&direct_text_extent_ex(538,dc,txt,2,i32::MAX,at+192,at+200,out)==Ok(1)
        &&read(192)==2&&read(200)==a_width&&read(204)==expected
        &&direct_text_extent_ex(538,dc,txt,2,0,at+192,at+200,out)==Ok(1)&&read(192)==0&&read(128)==expected
        &&direct_text_extent_ex(538,dc,txt,2,0,0,0,out)==Ok(1)&&read(128)==expected
        &&direct_text_extent_ex(538,dc,0,0,0,at+192,0,out)==Ok(1)&&read(192)==0&&read(128)==0
        &&direct_text_extent_ex(538,dc,txt,-1,0,0,0,out)==Err(87)
        &&direct_text_extent_ex(538,dc,txt,2,100,at+192,1,out)==Err(998)
        &&direct_text_extent_ex(538,dc,txt,2,100,0,0,0)==Err(998)
        &&direct_api("GDI32.dll","GetTextExtentExPointW")==Some(538)
        &&direct_api("GDI32.dll","GetTextExtentExPointA")==Some(539)
        &&direct_api("USER32.dll","GetTextExtentExPointW").is_none();
    *p.add(224)=65;*p.add(225)=66;
    ok&=direct_text_extent_ex(539,dc,txt,2,i32::MAX,at+192,at+200,out)==Ok(1)
        &&read(192)==2&&read(204)==expected&&read(128)==expected
        &&direct_text_api(511,dc,txt,2,out)==Ok(1)&&read(128)==expected
        &&direct_text_api(511,dc,0,0,out)==Ok(1)&&read(128)==0
        &&direct_text_api(508,0,out,0,0)==Err(6)
        &&direct_text_api(508,dc,0,0,0)==Err(998)
        &&direct_text_api(510,dc,txt,u32::MAX as u64,out)==Err(87)
        &&direct_text_api(510,dc,0,1,out)==Err(998)
        &&direct_api("GDI32.dll","GetTextMetricsW")==Some(508)
        &&direct_api("USER32.dll","GetTextMetricsW").is_none()
        &&direct_user_call(304,dc,0)==Ok(1)
        &&direct_gdi_call(271,font,0,0)==Ok(1);
    ptr::write_bytes(p,0,256);direct_set_error(0);ok
}
// Expose only native atlas families, with measured metrics and an honest
// raster-font type. This is not a Windows installed-font database.
const DIRECT_ENUM_FAMILIES:[&str;2]=["DejaVu Sans","DejaVu Sans Mono"];
#[derive(Clone,Copy)]
struct DirectFontEnum{sp:u64,rip:u64,callback_sp:u64,proc:u64,param:u64,owner:usize,id:usize,remaining:u8}
const EMPTY_FONT_ENUM:DirectFontEnum=DirectFontEnum{sp:0,rip:0,callback_sp:0,proc:0,param:0,owner:0,id:0,remaining:0};
static mut DIRECT_FONT_ENUM_FRAMES:[DirectFontEnum;4]=[EMPTY_FONT_ENUM;4];
static mut DIRECT_FONT_ENUM_DEPTH:usize=0;
static mut DIRECT_FONT_ENUM_OK:u64=0;
static mut DIRECT_FONT_ENUM_CALLBACKS:u64=0;
unsafe fn direct_enum_filter(at:u64,wide:bool)->Result<u8,u32>{
    let n=if wide{92}else{60};let p=phys(at,n,false).ok_or(998u32)?;
    // Only the ANSI/default character sets are backed by the ASCII atlas.
    let charset=*p.add(23);
    let mut name=[0u8;32];let mut end=None;
    for i in 0..32{
        let c=if wide{ptr::read_unaligned(p.add(28+i*2).cast::<u16>())}else{*p.add(28+i)as u16};
        if c==0{end=Some(i);break;}name[i]=if c<128{c as u8}else{0xff};
    }
    let len=end.ok_or(87u32)?;
    if charset!=0&&charset!=1{return Ok(0);}
    let mut mask=0;
    for(i,family)in DIRECT_ENUM_FAMILIES.iter().enumerate(){
        if len==0||name[..len].eq_ignore_ascii_case(family.as_bytes()){mask|=1<<i;}
    }Ok(mask)
}
unsafe fn direct_enum_name(p:*mut u8,offset:usize,name:&str,wide:bool){
    for(i,c)in name.bytes().enumerate(){if wide{ptr::write_unaligned(p.add(offset+i*2).cast::<u16>(),c as u16);}else{*p.add(offset+i)=c;}}
}
unsafe fn direct_font_enum_deliver(f:&mut Frame,slot:usize)->bool{
    let mut state=DIRECT_FONT_ENUM_FRAMES[slot];
    if state.remaining==0||state.owner!=DIRECT_THREAD_CURRENT||!direct_callback_valid(state.proc){return false;}
    let index=state.remaining.trailing_zeros()as usize;if index>=DIRECT_ENUM_FAMILIES.len(){return false;}
    state.remaining&=!(1<<index);DIRECT_FONT_ENUM_FRAMES[slot]=state;
    let sp=state.callback_sp;let Some(p)=phys(sp,640,true)else{return false;};ptr::write_bytes(p,0,640);
    if !write64(sp,DIRECT_FONT_ENUM_RETURN){return false;}
    let wide=state.id==520;let mono=index==1;let step=if wide{2}else{1};
    let log=p.add(48);let metric=p.add(416);
    let (adv,m)=crate::ui::compat_font_atlas(mono);
    let height=m[1]as u32+m[2]as u32;
    let avg=(adv.iter().map(|&v|v as u32).sum::<u32>()+47)/95;
    let max=adv.iter().copied().max().unwrap_or(0)as u32;
    ptr::write_unaligned(log.cast::<u32>(),height);
    ptr::write_unaligned(log.add(16).cast::<u32>(),400);
    *log.add(27)=if mono{1}else{2};
    direct_enum_name(log,28,DIRECT_ENUM_FAMILIES[index],wide);
    let full=28+32*step;
    direct_enum_name(log,full,DIRECT_ENUM_FAMILIES[index],wide);
    direct_enum_name(log,full+64*step,"Regular",wide);
    direct_enum_name(log,full+96*step,"Western",wide);
    let values=[height,m[1]as u32,m[2]as u32,0,0,avg,max,400,0,96,96];
    for(i,v)in values.iter().enumerate(){ptr::write_unaligned(metric.add(i*4).cast::<u32>(),*v);}
    for(i,c)in [32u8,126,b'?',b' '].iter().enumerate(){if wide{ptr::write_unaligned(metric.add(44+i*2).cast::<u16>(),*c as u16);}else{*metric.add(44+i)=*c;}}
    *metric.add(if wide{55}else{51})=if mono{0}else{1};
    f.rsp=sp;f.rip=state.proc;f.rcx=sp+48;f.rdx=sp+416;f.r8=1;f.r9=state.param;
    serial::write("H5K: DIRECT_FONT_ENUM_FAMILY|");serial::line(DIRECT_ENUM_FAMILIES[index]);true
}
unsafe fn direct_font_enum_begin(id:usize,f:&mut Frame,flags:u64)->Result<Option<u64>,u32>{
    if flags as u32!=0||f.r8==0||!direct_callback_valid(f.r8){return Err(87);}
    if (&*ptr::addr_of!(DIRECT_DC)).get(f.rcx,DIRECT_THREAD_CURRENT as u32+1).is_none(){return Err(6);}
    let remaining=direct_enum_filter(f.rdx,id==520)?;
    if remaining==0{return Ok(Some(1));}
    if DIRECT_FONT_ENUM_DEPTH>=4{return Err(8);}
    let sp=f.rsp.checked_sub(640).ok_or(998u32)?;let (lo,hi)=direct_thread_bounds();
    if sp%16!=8||sp<lo||f.rsp>hi||phys(sp,640,true).is_none(){return Err(998);}
    let slot=DIRECT_FONT_ENUM_DEPTH;
    DIRECT_FONT_ENUM_FRAMES[slot]=DirectFontEnum{sp:f.rsp,rip:f.rip,callback_sp:sp,proc:f.r8,param:f.r9,owner:DIRECT_THREAD_CURRENT,id,remaining};
    DIRECT_FONT_ENUM_DEPTH+=1;
    if !direct_font_enum_deliver(f,slot){DIRECT_FONT_ENUM_DEPTH-=1;DIRECT_FONT_ENUM_FRAMES[slot]=EMPTY_FONT_ENUM;return Err(998);}
    Ok(None)
}
unsafe fn direct_font_enum_return(f:&mut Frame)->bool{
    if DIRECT_FONT_ENUM_DEPTH==0||f.cs!=0x23{return false;}
    let slot=DIRECT_FONT_ENUM_DEPTH-1;let state=DIRECT_FONT_ENUM_FRAMES[slot];
    if state.owner!=DIRECT_THREAD_CURRENT||f.rsp!=state.callback_sp+8{return false;}
    let result=f.rcx as u32;
    DIRECT_FONT_ENUM_CALLBACKS+=1;serial::line("H5K: DIRECT_FONT_ENUM_CALLBACK_RETURNED");
    if result!=0&&state.remaining!=0{return direct_font_enum_deliver(f,slot);}
    DIRECT_FONT_ENUM_DEPTH-=1;DIRECT_FONT_ENUM_FRAMES[slot]=EMPTY_FONT_ENUM;
    f.rsp=state.sp;f.rip=state.rip;f.rax=result as u64;
    DIRECT_FONT_ENUM_OK+=1;DIRECT_API_CALLS+=1;
    serial::write("H5K: DIRECT_FONT_ENUM_GUEST_OK|");serial::line(DIRECT_NAMES[state.id]);true
}
unsafe fn direct_font_enum_tail(ret:u64,sp:u64)->bool{
    if ret!=DIRECT_FONT_ENUM_RETURN||DIRECT_FONT_ENUM_DEPTH==0{return false;}
    let p=DIRECT_FONT_ENUM_FRAMES[DIRECT_FONT_ENUM_DEPTH-1];
    p.owner==DIRECT_THREAD_CURRENT&&sp==p.callback_sp
}
unsafe fn direct_font_enum_fixture(entry:u64)->bool{
    let at=STACK+0x2100;let Some(p)=phys(at,128,true)else{return false;};ptr::write_bytes(p,0,128);*p.add(23)=1;
    let Ok(dc)=direct_user_call(303,0,0)else{return false;};
    let sp=TOP-0x108;let mut f=Frame{rcx:dc,rdx:at,r8:entry,r9:0x1234,rsp:sp,rip:entry,cs:0x23,..EMPTY_THREAD_FRAME};
    let saved=DIRECT_API_CALLS;
    let mut ok=direct_enum_filter(at,true)==Ok(3)&&direct_enum_filter(at,false)==Ok(3)
        &&direct_font_enum_begin(520,&mut f,1)==Err(87)
        &&direct_font_enum_begin(520,&mut f,0)==Ok(None);
    if DIRECT_FONT_ENUM_DEPTH==1{
        let cs=f.rsp;ok&=f.rip==entry&&f.r9==0x1234&&f.r8==1
            &&direct_font_enum_tail(DIRECT_FONT_ENUM_RETURN,cs)&&!direct_font_enum_tail(DIRECT_FONT_ENUM_RETURN,cs+8)
            &&phys(f.rcx+28,2,false).is_some_and(|q|ptr::read_unaligned(q.cast::<u16>())==68);
        ok&=!direct_font_enum_return(&mut f);
        f.rsp=cs+8;f.rcx=1;ok&=direct_font_enum_return(&mut f)&&f.rsp==cs&&DIRECT_FONT_ENUM_DEPTH==1;
        f.rsp=cs+8;f.rcx=7;ok&=direct_font_enum_return(&mut f)&&f.rsp==sp&&f.rax==7&&DIRECT_FONT_ENUM_DEPTH==0;
    }else{ok=false;}
    f=Frame{rcx:dc,rdx:at,r8:entry,r9:0,rsp:sp,rip:entry,cs:0x23,..EMPTY_THREAD_FRAME};
    ok&=direct_font_enum_begin(521,&mut f,0)==Ok(None);
    if DIRECT_FONT_ENUM_DEPTH==1{
        ok&=phys(f.rcx+28,1,false).is_some_and(|q|*q==68);
        f.rsp+=8;f.rcx=0;ok&=direct_font_enum_return(&mut f)&&f.rax==0&&DIRECT_FONT_ENUM_DEPTH==0;
    }else{ok=false;}
    direct_enum_name(p,28,"DejaVu Sans Mono",true);
    ok&=direct_enum_filter(at,true)==Ok(2);
    *p.add(23)=128;ok&=direct_enum_filter(at,true)==Ok(0);
    ok&=direct_user_call(304,dc,0)==Ok(1)&&direct_api("GDI32.dll","EnumFontFamiliesExW")==Some(520)
        &&direct_api("USER32.dll","EnumFontFamiliesExW").is_none();
    DIRECT_API_CALLS=saved;DIRECT_FONT_ENUM_OK=0;DIRECT_FONT_ENUM_CALLBACKS=0;
    ptr::write_bytes(p,0,128);ok
}
unsafe fn direct_gdi_fixture()->bool{
    if !crate::compat_gdi::self_test(){return false;}
    let out=STACK+0x2100;
    let h=match direct_gdi_call(268,0x123456,0,0){Ok(v)=>v,Err(_)=>return false};
    let ok=direct_gdi_call(273,h,16,out)==Ok(16)&&phys(out+4,4,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u32>())==0x123456)
        &&direct_gdi_call(273,h,4,out)==Err(122)&&direct_gdi_call(271,h,0,0)==Ok(1)&&direct_gdi_call(271,h,0,0)==Err(6);
    (&mut *ptr::addr_of_mut!(DIRECT_GDI)).clear();direct_set_error(0);ok
}
// One-thread synchronous INIT_ONCE; no asynchronous or contended waits.
#[derive(Clone,Copy)]struct DirectOncePending{once:u64,out:u64,scratch:u64,rsp:u64,rip:u64,return_sp:u64}
static mut DIRECT_ONCE_PENDING:[Option<DirectOncePending>;8]=[None;8];
const DIRECT_ONCE_RETURN:u64=DIRECT_GATE+4*16;
unsafe fn direct_once_state(at:u64)->Result<u64,u32>{
    if at%8!=0{return Err(87);}
    let p=phys(at,8,true).ok_or(998u32)?;let state=ptr::read_unaligned(p.cast::<u64>());
    if state==0||state==1||state&3==2{Ok(state)}else{Err(87)}
}
unsafe fn direct_once_begin(at:u64,flags:u32,pending:u64,out:u64)->Result<u64,u32>{
    if !matches!(flags,0|1){return Err(50);}
    if phys(pending,4,true).is_none()||out!=0&&phys(out,8,true).is_none(){return Err(998);}
    let state=direct_once_state(at)?;
    if state&3==2{
        if !write32(pending,0)||out!=0&&!write64(out,state&!3){return Err(998);}return Ok(1);
    }
    if flags==1{return Err(87);}
    if state!=0{return Err(170);}
    if !write32(pending,1)||out!=0&&!write64(out,0)||!write64(at,1){return Err(998);}
    Ok(1)
}
unsafe fn direct_once_complete(at:u64,flags:u32,ctx:u64)->Result<u64,u32>{
    if !matches!(flags,0|4)||ctx&3!=0||flags==4&&ctx!=0{return Err(87);}
    if direct_once_state(at)?!=1{return Err(87);}
    if !write64(at,if flags==4{0}else{ctx|2}){return Err(998);}Ok(1)
}
unsafe fn direct_once_execute(f:&mut Frame)->Result<Option<u64>,u32>{
    let at=f.rcx;let callback=f.rdx;let param=f.r8;let out=f.r9;
    if out!=0&&phys(out,8,true).is_none(){return Err(998);}
    let state=direct_once_state(at)?;
    if state&3==2{if out!=0&&!write64(out,state&!3){return Err(998);}DIRECT_INIT_ONCE_OK+=1;return Ok(Some(1));}
    if state!=0{return Err(170);}
    if callback==0||!direct_callback_valid(callback){return Err(87);}
    let Some(slot)=(&*ptr::addr_of!(DIRECT_ONCE_PENDING)).iter().position(|p|p.is_none())else{return Err(8);};
    let rsp=f.rsp.checked_sub(64).ok_or(998u32)?;
    if rsp%16!=8||rsp<direct_thread_bounds().0||phys(rsp,64,true).is_none(){return Err(998);}
    let scratch=rsp+48;
    if !write64(scratch,0)||!write64(rsp,DIRECT_ONCE_RETURN)||!write64(at,1){return Err(998);}
    DIRECT_ONCE_PENDING[slot]=Some(DirectOncePending{once:at,out,scratch,rsp:f.rsp,rip:f.rip,return_sp:rsp+8});
    f.rsp=rsp;f.rip=callback;f.rcx=at;f.rdx=param;f.r8=scratch;f.r9=0;
    Ok(None)
}
unsafe fn direct_once_return(f:&mut Frame)->bool{
    let Some(i)=(&*ptr::addr_of!(DIRECT_ONCE_PENDING)).iter().rposition(|p|p.is_some())else{return false;};
    let p=DIRECT_ONCE_PENDING[i].unwrap();
    if f.rsp!=p.return_sp||f.cs!=0x23{return false;}
    DIRECT_ONCE_PENDING[i]=None;
    let ctx=phys(p.scratch,8,false).map(|v|ptr::read_unaligned(v.cast::<u64>()));
    let success=f.rcx as u32!=0&&ctx.is_some_and(|v|v&3==0);
    let result=if success{direct_once_complete(p.once,0,ctx.unwrap())}else{direct_once_complete(p.once,4,0)};
    let ok=result.is_ok()&&success&&(p.out==0||write64(p.out,ctx.unwrap()));
    f.rsp=p.rsp;f.rip=p.rip;f.rax=ok as u64;
    if ok{DIRECT_INIT_ONCE_OK+=1;}else if success{direct_set_error(998);}else if f.rcx as u32!=0{direct_set_error(87);}
    DIRECT_API_CALLS+=1;serial::line("H5K: CHROME64_API_COMPLETED|KERNEL32.dll|InitOnceExecuteOnce");
    true
}
unsafe fn direct_once_fixture()->bool{
    let at=STACK+0x2180;let pending=at+8;let out=at+16;
    if !write64(at,0){return false;}
    let ok=direct_once_begin(at,0,pending,out)==Ok(1)
        &&direct_once_state(at)==Ok(1)&&direct_once_begin(at,0,pending,out)==Err(170)
        &&direct_once_complete(at,0,0x1234)==Ok(1)
        &&direct_once_begin(at,1,pending,out)==Ok(1)
        &&phys(out,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0x1234)
        &&direct_once_complete(at,0,0)==Err(87)
        &&write64(at,0)&&direct_once_begin(at,0,pending,out)==Ok(1)
        &&direct_once_complete(at,4,0)==Ok(1)&&direct_once_state(at)==Ok(0);
    direct_set_error(0);ok
}


unsafe fn direct_path_read(v:u64)->Result<alloc::vec::Vec<u16>,u32>{
    if v==0||v%2!=0{return Err(87);}
    let mut out=alloc::vec::Vec::new();
    for i in 0..crate::compat_path::MAX{
        let p=phys(v.checked_add((i*2)as u64).ok_or(998u32)?,2,false).ok_or(998u32)?;
        let c=ptr::read_unaligned(p.cast::<u16>());
        if c==0{return Ok(out);}
        out.push(c);
    }Err(206)
}
unsafe fn direct_path_write(v:u64,p:&[u16])->Result<(),u32>{
    if v==0||v%2!=0||p.len()>=crate::compat_path::MAX{return Err(87);}
    let q=phys(v,(p.len()+1)*2,true).ok_or(998u32)?;
    for (i,&c) in p.iter().enumerate(){ptr::write_unaligned(q.add(i*2).cast::<u16>(),c);}
    ptr::write_unaligned(q.add(p.len()*2).cast::<u16>(),0);Ok(())
}
// Win32 COLORREF byte order and 0..240 HLS domain. Integer arithmetic
// keeps this independent of the guest's floating-point state.
static mut DIRECT_COLOR_OK:u64=0;
fn compat_rgb_hls(c:u32)->[u16;3]{
    let r=(c&255)as i32;let g=((c>>8)&255)as i32;let b=((c>>16)&255)as i32;
    let hi=r.max(g).max(b);let lo=r.min(g).min(b);let sum=hi+lo;let d=hi-lo;
    let l=(sum*240+255)/510;
    if d==0{return [160,l as u16,0];}
    let den=if sum<=255{sum}else{510-sum};
    let sat=(d*240+den/2)/den;
    let rd=((hi-r)*40+d/2)/d;let gd=((hi-g)*40+d/2)/d;let bd=((hi-b)*40+d/2)/d;
    let hue=if r==hi{bd-gd}else if g==hi{80+rd-bd}else{160+gd-rd};
    [hue.rem_euclid(240)as u16,l as u16,sat as u16]
}
fn compat_hls_rgb(h:u16,l:u16,s:u16)->u32{
    let h=(h.min(240)as i32)%240;let l=l.min(240)as i32;let s=s.min(240)as i32;
    // Compute on a 57600 scale until the final RGB quantization.
    let q=if l<=120{l*(240+s)}else{(l+s)*240-l*s};
    let p=2*l*240-q;
    let channel=|phase:i32|->u32{
        let t=phase.rem_euclid(240);
        let n=if t<40{p*40+(q-p)*t}else if t<120{q*40}else if t<160{p*40+(q-p)*(160-t)}else{p*40};
        ((n*255+1152000)/2304000).clamp(0,255)as u32
    };
    channel(h+80)|(channel(h)<<8)|(channel(h-80)<<16)
}
fn compat_adjust_luma(rgb:u32,n:i32,relative:bool)->u32{
    if relative&&n==0{return rgb&0xffffff;}
    let [h,l,s]=compat_rgb_hls(rgb);
    let value=n.clamp(-1000,1000)as i64;
    let l=if relative{l as i64+value*240/1000}else{value*240/1000};
    compat_hls_rgb(h,l.clamp(0,240)as u16,s)
}
unsafe fn direct_color_api(id:usize,x:u64,y:u64,z:u64,w:u64)->Result<u64,u32>{
    match id{
        394=>{
            let outputs=[y,z,w];
            for i in 0..3{
                if phys(outputs[i],2,true).is_none()||outputs[..i].iter().any(|&v|v.abs_diff(outputs[i])<2){return Err(998);}
            }
            let values=compat_rgb_hls(x as u32);
            for i in 0..3{let p=phys(outputs[i],2,true).ok_or(998u32)?;ptr::write_unaligned(p.cast::<u16>(),values[i]);}Ok(0)
        },
        395=>Ok(compat_hls_rgb(x as u16,y as u16,z as u16)as u64),
        396=>Ok(compat_adjust_luma(x as u32,y as i32,z as u32!=0)as u64),
        _=>Err(87)
    }
}
unsafe fn direct_color_fixture()->bool{
    let at=STACK+0x1e00;let Some(p)=phys(at,16,true)else{return false;};ptr::write_bytes(p,0,16);
    let mut ok=true;
    for (rgb,hls) in [(0,[160,0,0]),(0xffffff,[160,240,0]),(0xff,[0,120,240]),(0xff00,[80,120,240]),(0xff0000,[160,120,240]),(0xffff,[40,120,240]),(0xffff00,[120,120,240]),(0xff00ff,[200,120,240])]{
        ok&=compat_rgb_hls(rgb)==hls&&compat_hls_rgb(hls[0],hls[1],hls[2])==rgb;
    }
    for r in (0..=255u32).step_by(17){for g in (0..=255u32).step_by(17){for b in (0..=255u32).step_by(17){
        let c=r|(g<<8)|(b<<16);let [h,l,s]=compat_rgb_hls(c);let back=compat_hls_rgb(h,l,s);
        ok&=[0,8,16].iter().all(|shift|((c>>shift)&255).abs_diff((back>>shift)&255)<=8);
    }}}
    ok&=direct_color_api(394,0xff,at,at+2,at+4)==Ok(0)&&ptr::read_unaligned(p.add(2).cast::<u16>())==120&&ptr::read_unaligned(p.add(4).cast::<u16>())==240;
    ok&=direct_color_api(394,0xff,at,at+1,at+4)==Err(998)&&direct_color_api(394,0xff,1,at+2,at+4)==Err(998);
    ok&=compat_adjust_luma(0x204080,1000,true)==0xffffff&&compat_adjust_luma(0x204080,-1000,true)==0&&compat_adjust_luma(0x204080,0,true)==0x204080;
    ok&=compat_adjust_luma(0xff,0,false)==0&&compat_adjust_luma(0xff,1000,false)==0xffffff;
    ptr::write_bytes(p,0,16);ok
}
unsafe fn direct_shlwapi(id:usize,x:u64,y:u64,z:u64)->Result<u64,u32>{
    use crate::compat_path as p;
    if id==286{let src=direct_path_read(y)?;let out=p::canonical(&src).ok_or(123u32)?;direct_path_write(x,&out)?;return Ok(1);}
    if id==287{
        if y==0&&z==0{return Err(87);}
        let a=if y==0{alloc::vec::Vec::new()}else{direct_path_read(y)?};
        let b=if z==0{alloc::vec::Vec::new()}else{direct_path_read(z)?};
        let out=p::combine(&a,&b).ok_or(123u32)?;direct_path_write(x,&out)?;return Ok(x);
    }
    if id==284&&x==0{return Ok(1);}
    let a=direct_path_read(x)?;
    match id{
        278=>{let n=p::remove_file(&a);if n==a.len(){return Ok(0);}direct_path_write(x,&a[..n])?;Ok(1)},
        279=>Ok(x+(p::filename(&a)*2)as u64),
        280=>Ok(x+(p::extension(&a)*2)as u64),
        281=>{direct_path_write(x,&a[..p::extension(&a)])?;Ok(0)},
        282=>{direct_path_write(x,&a[p::filename(&a)..])?;Ok(0)},
        283=>Ok(p::drive_number(&a).unwrap_or(u32::MAX)as u64),
        284=>Ok(p::relative(&a)as u64),
        285=>Ok(p::network(&a)as u64),
        288=>{
            let b=direct_path_read(y)?;
            let part=if p::network(&b){b.as_slice()}else{let n=b.iter().take_while(|&&c|c==92||c==47).count();&b[n..]};
            let out=p::combine(&a,part).ok_or(123u32)?;direct_path_write(x,&out)?;Ok(1)
        },
        _=>Err(87)
    }
}
unsafe fn direct_shlwapi_fixture()->bool{
    if !crate::compat_path::self_test(){return false;}
    let at=STACK+0x2400;let out=at+0x240;
    let p="C:\\Users\\α.txt".encode_utf16().collect::<alloc::vec::Vec<_>>();
    let root="C:\\Users".encode_utf16().collect::<alloc::vec::Vec<_>>();
    if direct_path_write(at,&p).is_err(){return false;}
    let ok=direct_shlwapi(279,at,0,0)==Ok(at+18)
        &&direct_shlwapi(280,at,0,0)==Ok(at+20)
        &&direct_shlwapi(278,at,0,0)==Ok(1)&&direct_path_read(at)==Ok(root)
        &&direct_shlwapi(286,out,at,0)==Ok(1)
        &&direct_shlwapi(283,at,0,0)==Ok(2)
        &&direct_shlwapi(278,1,0,0)==Err(87);
    direct_set_error(0);ok
}
unsafe fn direct_unwind_record(pc:u64)->Option<(u64,usize,Option<(u32,u32,u32)>)>{
    let (base,size)=direct_module_containing(pc)?;
    let (src,n)=if base==DIRECT_CORE_BASE{DIRECT_CORE_SOURCE}else if base==DIRECT_SHARED_BASE||DIRECT_COMPANION_PROBE{DIRECT_ELF_SOURCE}else if NATIVE_EDITOR_ACTIVE{NATIVE_EDITOR_SOURCE}else{DIRECT_SOURCE};
    if src.is_null(){return None;}
    let bytes=core::slice::from_raw_parts(src,n);
    let read=|off:u64,out:&mut[u8]|->Result<(),&'static str>{
        let p=usize::try_from(off).map_err(|_|"unwind offset")?;
        let end=p.checked_add(out.len()).ok_or("unwind overflow")?;
        out.copy_from_slice(bytes.get(p..end).ok_or("unwind read")?);Ok(())
    };
    let plan=crate::pe64_pages::Plan::open(n as u64,read).ok()?;
    let (rva,len)=plan.dirs[3];
    if len==0{return Some((base,size,None));}
    if len%12!=0||len>8*1024*1024||rva.checked_add(len)? as usize>size{return None;}
    let p=phys(base+rva as u64,len as usize,false)?;
    let rel=(pc-base)as u32;
    let(mut lo,mut hi)=(0usize,(len/12)as usize);
    while lo<hi{
        let mid=lo+(hi-lo)/2;let q=p.add(mid*12);
        let begin=ptr::read_unaligned(q.cast::<u32>());let end=ptr::read_unaligned(q.add(4).cast::<u32>());let info=ptr::read_unaligned(q.add(8).cast::<u32>());
        if begin>=end||end as usize>size||info==0||info%4!=0||info as usize>=size{return None;}
        if rel<begin{hi=mid;}else if rel>=end{lo=mid+1;}else{return Some((base,size,Some((begin,end,info))));}
    }
    Some((base,size,None))
}
unsafe fn direct_capture_backtrace(f:&Frame,ret:u64)->Result<u64,u32>{
    use crate::compat_unwind::{self as u,Context};
    let skip=f.rcx as u32 as usize;let count=f.rdx as u32 as usize;let out=f.r8;let hash=f.r9;
    if count>256||skip>256{return Err(87);}
    if count!=0&&phys(out,count*8,true).is_none()||hash!=0&&phys(hash,4,true).is_none(){return Err(998);}
    let mut regs=[0u64;16];
    for (i,r) in [3,5,6,7,12,13,14,15].iter().enumerate(){regs[*r]=H5_DIRECT_NV[i];}
    let mut c=Context{pc:ret,sp:f.rsp+8,regs};c.regs[4]=c.sp;
    let (bottom,top)=direct_thread_bounds();
    let read=|at:u64|{if at<bottom||at.checked_add(8)?>top{return None;}phys(at,8,false).map(|p|ptr::read_unaligned(p.cast::<u64>()))};
    let mut frames=alloc::vec::Vec::new();
    for i in 0..skip+count{
        if c.pc==0||!direct_callback_valid(c.pc)||c.sp<bottom||c.sp>top{break;}
        if i>=skip{frames.push(c.pc);}
        if i+1==skip+count{break;}
        // Saved PCs point immediately after a call. Use the previous byte to
        // select the caller's unwind entry, avoiding a next-function boundary.
        let Some(pc)=c.pc.checked_sub(1)else{break;};
        let Some((base,size,record))=direct_unwind_record(pc)else{break;};
        let old=c.sp;
        let result=if let Some((begin,_,rva))=record{
            let Some(h)=phys(base+rva as u64,4,false)else{break;};
            let n=4+2*(*h.add(2)as usize);
            if (rva as usize).checked_add(n).is_none_or(|v|v>size){break;}
            let Some(p)=phys(base+rva as u64,n,false)else{break;};
            u::unwind(&mut c,(pc-base-begin as u64)as u32,core::slice::from_raw_parts(p,n),read)
        }else{u::leaf(&mut c,read)};
        if result.is_err()||c.sp<=old||c.sp>top{break;}
    }
    let mut sum=0u32;
    for(i,&pc)in frames.iter().enumerate(){if !write64(out+i as u64*8,pc){return Err(998);}sum=sum.wrapping_add(pc as u32);}
    if hash!=0&&!write32(hash,sum){return Err(998);}
    if !frames.is_empty(){DIRECT_BACKTRACE_OK+=1;DIRECT_BACKTRACE_MAX=DIRECT_BACKTRACE_MAX.max(frames.len()as u64);}
    Ok(frames.len()as u64)
}


// Bounded cooperative Windows thread service for the isolated editor process.
// A guest can run a real worker on an independent stack/TEB. Switches happen
// only at API boundaries, never while a tracked critical section or InitOnce
// callback is active. This is not the general Hi5Runtime preemptive scheduler.
const DIRECT_THREAD_LIMIT:usize=12;
const DIRECT_THREAD_RETURN:u64=DIRECT_GATE+3*16;
const THREAD_FREE:u8=0;const THREAD_READY:u8=1;const THREAD_RUNNING:u8=2;
const THREAD_SUSPENDED:u8=3;const THREAD_WAIT:u8=4;const THREAD_EXITED:u8=5;
const EMPTY_THREAD_FRAME:Frame=Frame{rax:0,rcx:0,rdx:0,r8:0,r9:0,rip:0,cs:0x23,flags:0x202,rsp:0,ss:0x1b};
#[derive(Clone,Copy)]
struct DirectThread{state:u8,frame:Frame,nv:[u64;8],fx:[u8;512],teb:u64,bottom:u64,top:u64,region:u64,size:u64,last:u32,exit:u32,wait:u64,deadline:u64,started:bool}
const EMPTY_THREAD:DirectThread=DirectThread{state:THREAD_FREE,frame:EMPTY_THREAD_FRAME,nv:[0;8],fx:[0;512],teb:0,bottom:0,top:0,region:0,size:0,last:0,exit:259,wait:0,deadline:0,started:false};
static mut DIRECT_THREADS:[DirectThread;DIRECT_THREAD_LIMIT]=[EMPTY_THREAD;DIRECT_THREAD_LIMIT];
static mut DIRECT_THREAD_CURRENT:usize=0;
static mut DIRECT_THREAD_TLS:[[u64;DIRECT_TLS_LIMIT];DIRECT_THREAD_LIMIT]=[[0;DIRECT_TLS_LIMIT];DIRECT_THREAD_LIMIT];
static mut DIRECT_THREAD_FLS:[[u64;DIRECT_FLS_LIMIT];DIRECT_THREAD_LIMIT]=[[0;DIRECT_FLS_LIMIT];DIRECT_THREAD_LIMIT];
static mut DIRECT_THREAD_TEMPLATE:[u8;4096]=[0;4096];
static mut DIRECT_THREAD_TEMPLATE_PRESENT:bool=false;
static mut DIRECT_THREAD_CREATED:u64=0;
static mut DIRECT_THREAD_EXECUTED:u64=0;
static mut DIRECT_THREAD_SWITCHES:u64=0;
static mut DIRECT_THREAD_EXITS:u64=0;
unsafe fn direct_threads_reset(){
    DIRECT_THREADS=[EMPTY_THREAD;DIRECT_THREAD_LIMIT];DIRECT_THREAD_CURRENT=0;
    DIRECT_KEY_STATE=[[0;256];DIRECT_THREAD_LIMIT];
    DIRECT_APARTMENTS=[DIRECT_EMPTY_APARTMENT;DIRECT_THREAD_LIMIT];DIRECT_OLE_CALLS=0;DIRECT_DROP_CALLS=0;
    DIRECT_THREAD_TLS=[[0;DIRECT_TLS_LIMIT];DIRECT_THREAD_LIMIT];DIRECT_THREAD_FLS=[[0;DIRECT_FLS_LIMIT];DIRECT_THREAD_LIMIT];
    DIRECT_THREAD_TEMPLATE_PRESENT=false;DIRECT_THREAD_CREATED=0;DIRECT_THREAD_EXECUTED=0;DIRECT_THREAD_SWITCHES=0;DIRECT_THREAD_EXITS=0;H5_DIRECT_SWITCH=0;
}
unsafe fn direct_threads_start()->bool{
    DIRECT_THREADS[0]=DirectThread{state:THREAD_RUNNING,teb:ENV,bottom:STACK,top:TOP,..EMPTY_THREAD};
    let Some(p)=phys(AUX+0x40000,8,false)else{return false;};
    let template=ptr::read_unaligned(p.cast::<u64>());
    if template!=0{
        let Some(p)=phys(template,4096,false)else{return false;};
        ptr::copy_nonoverlapping(p,ptr::addr_of_mut!(DIRECT_THREAD_TEMPLATE).cast::<u8>(),4096);DIRECT_THREAD_TEMPLATE_PRESENT=true;
    }
    true
}
unsafe fn direct_thread_teb()->u64{if DIRECT_THREAD_CURRENT==0{ENV}else{DIRECT_THREADS[DIRECT_THREAD_CURRENT].teb}}
unsafe fn direct_thread_bounds()->(u64,u64){if DIRECT_THREAD_CURRENT==0{(STACK,TOP)}else{let t=DIRECT_THREADS[DIRECT_THREAD_CURRENT];(t.bottom,t.top)}}
unsafe fn direct_thread_overlap(v:u64,n:u64)->bool{
    let end=v.saturating_add(n.max(1));
    (&*ptr::addr_of!(DIRECT_THREADS)).iter().any(|t|t.region!=0&&v<t.region+t.size&&end>t.region)
}
// Bounded mutex objects in the isolated Win64 process namespace. Handles are
// managed by the existing typed object table, not fabricated success values.
// Cross-process namespace and custom security descriptors are not implemented.
struct DirectMutex{id:u64,name:alloc::vec::Vec<u16>,owner:Option<usize>,depth:u32,abandoned:bool}
static mut DIRECT_MUTEXES:alloc::vec::Vec<DirectMutex>=alloc::vec::Vec::new();
static mut DIRECT_MUTEX_NEXT:u64=1;
static mut DIRECT_MUTEX_OK:u64=0;
const DIRECT_MUTEX_ALL:u32=0x1f0001;
unsafe fn direct_mutex_name(at:u64,wide:bool)->Result<alloc::vec::Vec<u16>,u32>{
    let mut name=alloc::vec::Vec::new();
    if at==0{return Ok(name);}
    name.try_reserve_exact(260).map_err(|_|8u32)?;
    let step=if wide{2}else{1};
    for i in 0..=260usize{
        let p=phys(at.checked_add((i*step)as u64).ok_or(998u32)?,step,false).ok_or(998u32)?;
        let ch=if wide{ptr::read_unaligned(p.cast::<u16>())}else{let c=*p;if c>=128{return Err(1113);}c as u16};
        if ch==0{
            if name.iter().any(|&c|c==92){return Err(50);}
            return Ok(name);
        }
        if i==260{return Err(206);}
        name.push(ch);
    }
    Err(206)
}
unsafe fn direct_mutex_create(sa:u64,initial:bool,at:u64,wide:bool,thread:usize)->Result<(u64,u32),u32>{
    if sa!=0{return Err(50);}
    let name=direct_mutex_name(at,wide)?;
    let table=&mut *ptr::addr_of_mut!(DIRECT_OBJECTS);
    let mutexes=&mut *ptr::addr_of_mut!(DIRECT_MUTEXES);
    if !name.is_empty(){
        if let Some(m)=mutexes.iter().find(|m|m.name==name){
            let h=table.insert(1,m.id,crate::compat_objects::Kind::Mutex,DIRECT_MUTEX_ALL).map_err(direct_object_error)?;
            return Ok((h,183));
        }
    }
    if mutexes.len()>=64{return Err(8);}
    mutexes.try_reserve(1).map_err(|_|8u32)?;
    let id=DIRECT_MUTEX_NEXT;
    let next=id.checked_add(1).ok_or(8u32)?;
    let h=table.insert(1,id,crate::compat_objects::Kind::Mutex,DIRECT_MUTEX_ALL).map_err(direct_object_error)?;
    DIRECT_MUTEX_NEXT=next;
    mutexes.push(DirectMutex{id,name,owner:if initial{Some(thread)}else{None},depth:initial as u32,abandoned:false});
    Ok((h,0))
}
unsafe fn direct_mutex_open(rights:u32,inherit:bool,at:u64,wide:bool)->Result<u64,u32>{
    if inherit||rights&!DIRECT_MUTEX_ALL!=0{return Err(50);}
    let name=direct_mutex_name(at,wide)?;
    if name.is_empty(){return Err(87);}
    let m=(&*ptr::addr_of!(DIRECT_MUTEXES)).iter().find(|m|m.name==name).ok_or(2u32)?;
    (&mut *ptr::addr_of_mut!(DIRECT_OBJECTS)).insert(1,m.id,crate::compat_objects::Kind::Mutex,rights).map_err(direct_object_error)
}
unsafe fn direct_mutex_is(h:u64)->bool{
    (&*ptr::addr_of!(DIRECT_OBJECTS)).get(1,h).is_some_and(|v|v.kind==crate::compat_objects::Kind::Mutex)
}
unsafe fn direct_mutex_object(h:u64,rights:u32)->Result<&'static mut DirectMutex,u32>{
    let v=(&*ptr::addr_of!(DIRECT_OBJECTS)).get(1,h).filter(|v|v.kind==crate::compat_objects::Kind::Mutex).ok_or(6u32)?;
    if v.rights&rights!=rights{return Err(5);}
    (&mut *ptr::addr_of_mut!(DIRECT_MUTEXES)).iter_mut().find(|m|m.id==v.object).ok_or(6u32)
}
unsafe fn direct_mutex_try_wait(h:u64,thread:usize)->Result<u32,u32>{
    let m=direct_mutex_object(h,0x100000)?;
    if m.owner.is_some_and(|t|t!=thread){return Ok(258);}
    m.depth=m.depth.checked_add(1).ok_or(8u32)?;
    m.owner=Some(thread);
    let abandoned=m.abandoned;m.abandoned=false;
    Ok(if abandoned{128}else{0})
}
unsafe fn direct_mutex_release(h:u64,thread:usize)->Result<(),u32>{
    let m=direct_mutex_object(h,1)?;
    if m.owner!=Some(thread)||m.depth==0{return Err(288);}
    m.depth-=1;if m.depth==0{m.owner=None;}Ok(())
}
unsafe fn direct_mutex_abandon(thread:usize){
    for m in &mut *ptr::addr_of_mut!(DIRECT_MUTEXES){
        if m.owner==Some(thread){m.owner=None;m.depth=0;m.abandoned=true;}
    }
}
unsafe fn direct_mutex_fixture()->bool{
    let at=STACK+0x300;let Some(p)=phys(at,64,true)else{return false;};
    ptr::write_bytes(p,0,64);
    for (i,c) in b"Hi5MutexFixture".iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*c as u16);}
    let Ok((a,0))=direct_mutex_create(0,true,at,true,0)else{return false;};
    let Ok((b,183))=direct_mutex_create(0,true,at,true,1)else{return false;};
    let Ok(c)=direct_mutex_open(0x100000,false,at,true)else{return false;};
    let ok=a!=b&&b!=c&&direct_mutex_try_wait(b,1)==Ok(258)
        &&direct_mutex_release(b,1)==Err(288)&&direct_mutex_try_wait(a,0)==Ok(0)
        &&direct_mutex_release(a,0)==Ok(())&&direct_mutex_try_wait(b,1)==Ok(258)
        &&direct_mutex_release(a,0)==Ok(())&&direct_mutex_try_wait(c,1)==Ok(0)
        &&direct_mutex_release(c,1)==Err(5);
    direct_mutex_abandon(1);
    let ok=ok&&direct_mutex_try_wait(b,0)==Ok(128)&&direct_mutex_release(b,0)==Ok(())
        &&direct_close(a)&&direct_close(b)&&direct_close(c)&&!direct_mutex_is(a)
        &&direct_mutex_open(0x100000,false,at,true)==Err(2)
        &&direct_mutex_create(0,false,1,true,0)==Err(998);
    ptr::write_bytes(p,0,64);ok
}
unsafe fn direct_thread_handle(h:u64,rights:u32)->Option<usize>{
    if h==u64::MAX-1{return Some(DIRECT_THREAD_CURRENT);}
    let h=(&*ptr::addr_of!(DIRECT_OBJECTS)).get(1,h)?;
    if h.kind!=crate::compat_objects::Kind::Thread||h.rights&rights!=rights{return None;}
    let i=usize::try_from(h.object.checked_sub(1)?).ok()?;
    if i>=DIRECT_THREAD_LIMIT||DIRECT_THREADS[i].state==THREAD_FREE{return None;}Some(i)
}
unsafe fn direct_thread_create(sa:u64,stack:u64,start:u64,param:u64,flags:u32,out:u64)->Result<u64,u32>{
    serial::metric("H5K: DIRECT_THREAD_STACK_REQUEST=",stack);
    serial::metric("H5K: DIRECT_THREAD_FLAGS=",flags as u64);
    if !NATIVE_EDITOR_ACTIVE||flags&!0x10004!=0||sa!=0{return Err(50);}
    if start==0||!direct_callback_valid(start)||out!=0&&phys(out,4,true).is_none(){return Err(87);}
    let Some(i)=(1..DIRECT_THREAD_LIMIT).find(|&i|DIRECT_THREADS[i].state==THREAD_FREE)else{return Err(8);};
    let stack=stack.max(1024*1024).checked_add(4095).ok_or(8u32)?&!4095;
    if stack>4*1024*1024{return Err(8);}
    let size=stack+0x6000;
    let region=direct_virtual_alloc(0,size,0x2000,4);
    if region==0{return Err(8);}
    let setup=(||->Result<DirectThread,u32>{
        let teb=region+0x1000;let vector=region+0x3000;let block=region+0x4000;let bottom=region+0x6000;let top=bottom+stack;
        if direct_virtual_alloc(teb,0x4000,0x1000,4)!=teb||direct_virtual_alloc(bottom,stack,0x1000,4)!=bottom{return Err(8);}
        if phys(region,1,false).is_some()||phys(bottom-4096,1,false).is_some(){return Err(87);}
        for (at,val) in [(teb+8,top),(teb+16,bottom),(teb+0x30,teb),(teb+0x40,1),(teb+0x48,i as u64+1),(teb+0x58,vector),(teb+0x60,ENV+0x200),(teb+0x1788,region)]{
            if !write64(at,val){return Err(998);}
        }
        if DIRECT_THREAD_TEMPLATE_PRESENT{
            let p=phys(block,4096,true).ok_or(998u32)?;
            ptr::copy_nonoverlapping(ptr::addr_of!(DIRECT_THREAD_TEMPLATE).cast::<u8>(),p,4096);
            if !write64(vector,block){return Err(998);}
        }
        let sp=top-40;if !write64(sp,DIRECT_THREAD_RETURN){return Err(998);}
        let frame=Frame{rip:start,rsp:sp,rcx:param,..EMPTY_THREAD_FRAME};
        Ok(DirectThread{state:if flags&4!=0{THREAD_SUSPENDED}else{THREAD_READY},frame,fx:H5_DIRECT_FX.0,teb,bottom,top,region,size,..EMPTY_THREAD})
    })();
    let t=match setup{Ok(t)=>t,Err(e)=>{let _=direct_virtual_free(region,0,0x8000);return Err(e);}};
    let h=match (&mut *ptr::addr_of_mut!(DIRECT_OBJECTS)).insert(1,i as u64+1,crate::compat_objects::Kind::Thread,0x1fffff){Ok(h)=>h,Err(e)=>{let _=direct_virtual_free(region,0,0x8000);return Err(direct_object_error(e));}};
    if out!=0&&!write32(out,i as u32+1){let _=direct_mapping_close(h);let _=direct_virtual_free(region,0,0x8000);return Err(998);}
    DIRECT_THREADS[i]=t;DIRECT_KEY_STATE[i]=[0;256];DIRECT_THREAD_CREATED+=1;
    serial::metric("H5K: DIRECT_THREAD_CREATED=",i as u64+1);Ok(h)
}
unsafe fn direct_thread_safe_switch()->bool{
    (&*ptr::addr_of!(LOCKS)).iter().all(|l|l.depth==0)&&(&*ptr::addr_of!(DIRECT_ONCE_PENDING)).iter().all(|p|p.is_none())&&DIRECT_CREATE_DEPTH==0&&DIRECT_MSG_DEPTH==0&&DIRECT_FONT_ENUM_DEPTH==0&&DIRECT_POS_DEPTH==0&&DIRECT_HOOK_DEPTH==0&&(&*ptr::addr_of!(FULL3_CALLBACKS)).is_empty()&&DIRECT_EXCEPTION_PENDING.is_none()
}
unsafe fn direct_thread_poll(){
    let now=platform::ticks();
    for i in 0..DIRECT_THREAD_LIMIT{
        let t=DIRECT_THREADS[i];if t.state!=THREAD_WAIT{continue;}
        let result=if t.wait==0{
            if now>=t.deadline{Some(0)}else{None}
        }else if let Some(j)=direct_thread_handle(t.wait,0x100000){
            if DIRECT_THREADS[j].state==THREAD_EXITED{Some(0)}else{None}
        }else if direct_mutex_is(t.wait){
            match direct_mutex_try_wait(t.wait,i){Ok(258)=>None,Ok(v)=>Some(v as u64),Err(_)=>Some(u32::MAX as u64)}
        }else if event_index(t.wait).is_some(){
            if event_wait(t.wait,0)==Ok(0){Some(0)}else{None}
        }else{Some(u32::MAX as u64)};
        let result=result.or_else(||if t.deadline!=u64::MAX&&now>=t.deadline{Some(258)}else{None});
        if let Some(v)=result{DIRECT_THREADS[i].frame.rax=v;DIRECT_THREADS[i].state=THREAD_READY;}
    }
}
unsafe fn direct_thread_schedule(f:&mut Frame,force:bool)->bool{
    if !NATIVE_EDITOR_ACTIVE||DIRECT_THREADS[0].state==THREAD_FREE{return false;}
    let current=DIRECT_THREAD_CURRENT;
    if !direct_thread_safe_switch(){if force{H5_TRIAL_STATUS=4;}return false;}
    let mut state=DIRECT_THREADS[current].state;
    if state==THREAD_RUNNING{
        if !force&&DIRECT_API_CALLS%16!=0{return false;}
        state=THREAD_READY;
    }
    DIRECT_THREADS[current].state=state;
    DIRECT_THREADS[current].frame=*f;DIRECT_THREADS[current].nv=H5_DIRECT_NV;DIRECT_THREADS[current].fx=H5_DIRECT_FX.0;DIRECT_THREADS[current].last=LAST;
    direct_thread_poll();
    let next=(1..=DIRECT_THREAD_LIMIT).map(|n|(current+n)%DIRECT_THREAD_LIMIT).find(|&i|DIRECT_THREADS[i].state==THREAD_READY);
    let Some(next)=next else{
        if (&*ptr::addr_of!(DIRECT_THREADS)).iter().all(|t|matches!(t.state,THREAD_FREE|THREAD_EXITED)){H5_TRIAL_STATUS=1;}
        else{serial::line("H5K: DIRECT_THREAD_NO_RUNNABLE");H5_TRIAL_STATUS=4;}
        return false;
    };
    DIRECT_THREADS[next].state=THREAD_RUNNING;
    *f=DIRECT_THREADS[next].frame;
    if next==current{return false;}
    DIRECT_THREAD_CURRENT=next;LAST=DIRECT_THREADS[next].last;
    H5_DIRECT_NV=DIRECT_THREADS[next].nv;H5_DIRECT_FX.0=DIRECT_THREADS[next].fx;
    set_msr(0xc0000101,direct_thread_teb());H5_DIRECT_SWITCH=1;
    DIRECT_THREAD_SWITCHES+=1;true
}
unsafe fn direct_thread_wait(f:&mut Frame,h:u64,ms:u32)->Result<Option<u64>,u32>{
    let target=direct_thread_handle(h,0x100000);
    if let Some(j)=target{
        if DIRECT_THREADS[j].state==THREAD_EXITED{return Ok(Some(0));}
        if ms==0{return Ok(Some(258));}
    }else if direct_mutex_is(h){
        let r=direct_mutex_try_wait(h,DIRECT_THREAD_CURRENT)?;if r!=258||ms==0{return Ok(Some(r as u64));}
    }else if event_index(h).is_some(){
        let r=event_wait(h,0)?;if r==0||ms==0{return Ok(Some(r as u64));}
    }else{return Err(6);}
    if !NATIVE_EDITOR_ACTIVE||!direct_thread_safe_switch(){return Err(120);}
    if target==Some(DIRECT_THREAD_CURRENT){return Err(120);}
    let deadline=if ms==u32::MAX{u64::MAX}else{platform::ticks().saturating_add((ms as u64).div_ceil(10))};
    DIRECT_THREADS[DIRECT_THREAD_CURRENT].state=THREAD_WAIT;
    DIRECT_THREADS[DIRECT_THREAD_CURRENT].wait=h;DIRECT_THREADS[DIRECT_THREAD_CURRENT].deadline=deadline;
    direct_thread_schedule(f,true);Ok(None)
}
unsafe fn direct_thread_exit(f:&mut Frame,code:u32){
    let i=DIRECT_THREAD_CURRENT;
    if !NATIVE_EDITOR_ACTIVE||i==0||!direct_thread_safe_switch()||(&*ptr::addr_of!(DIRECT_FLS)).iter().enumerate().any(|(n,s)|s.used&&s.callback!=0&&DIRECT_THREAD_FLS[i][n]!=0){
        serial::line("H5K: DIRECT_THREAD_EXIT_UNSUPPORTED");H5_TRIAL_STATUS=4;return;
    }
    direct_mutex_abandon(i);
    DIRECT_APARTMENTS[i]=DIRECT_EMPTY_APARTMENT;
    DIRECT_THREADS[i].state=THREAD_EXITED;DIRECT_THREADS[i].exit=code;DIRECT_THREAD_EXITS+=1;
    direct_thread_schedule(f,true);
}


// Reuse the Win32 Desktop class table shared with the qualified 7-Zip
// path, but keep direct-process class registrations isolated.
static mut DIRECT_DESKTOP:crate::winwindow::Desktop=crate::winwindow::Desktop::new();
static mut DIRECT_CLASS_INFO:[[u8;80];crate::winwindow::CLASS_LIMIT]=[[0;80];crate::winwindow::CLASS_LIMIT];
#[derive(Clone,Copy)]struct DirectWindowExtra{hwnd:u64,len:usize,bytes:[u8;4096]}
const EMPTY_WINDOW_EXTRA:DirectWindowExtra=DirectWindowExtra{hwnd:0,len:0,bytes:[0;4096]};
static mut DIRECT_WINDOW_EXTRA:[DirectWindowExtra;crate::winwindow::WINDOW_LIMIT]=[EMPTY_WINDOW_EXTRA;crate::winwindow::WINDOW_LIMIT];
static mut DIRECT_DC:crate::compat_dc::Table=crate::compat_dc::Table::new();
static mut DIRECT_DISPLAY:(u32,u32)=(0,0);
static mut DIRECT_CAPTURE_FB:Option<crate::boot::Framebuffer>=None;
pub fn set_direct_capture(fb:crate::boot::Framebuffer){unsafe{DIRECT_CAPTURE_FB=Some(fb);}}
static mut DIRECT_GETDC_OK:u64=0;
static mut DIRECT_CLASS_OK:u64=0;
pub fn set_direct_display(width:u32,height:u32){unsafe{DIRECT_DISPLAY=(width,height);}}
unsafe fn direct_user_reset(){
    direct_full4_reset();
    direct_full3_reset();
    direct_full2_reset();
    DIRECT_CAPTIONS=[EMPTY_DIRECT_CAPTION;crate::winwindow::WINDOW_LIMIT];
    (&mut *ptr::addr_of_mut!(DIRECT_SCROLL)).clear();DIRECT_CAPTURE_WINDOW=0;DIRECT_LAST_MSG_TIME=[0;DIRECT_THREAD_LIMIT];
    direct_messages_reset();
    (&mut *ptr::addr_of_mut!(DIRECT_ACCEL)).clear();DIRECT_ACCEL_NEXT=1;
    DIRECT_PREFS=DIRECT_DEFAULT_PREFS;DIRECT_SPI_CALLS=0;
    DIRECT_THEMES=[DIRECT_EMPTY_THEME;crate::winwindow::WINDOW_LIMIT];DIRECT_THEME_CALLS=0;DIRECT_THEME_NOTIFICATIONS=0;
    (&mut *ptr::addr_of_mut!(DIRECT_PAINT)).clear();DIRECT_PAINT_CALLS=0;
    DIRECT_HIERARCHY_CALLS=0;
    DIRECT_POS_DEPTH=0;DIRECT_POS_FRAMES=[EMPTY_POS;8];DIRECT_POS_OK=0;DIRECT_POS_NOTIFY=0;
    DIRECT_CARETS=[DIRECT_EMPTY_CARET;DIRECT_THREAD_LIMIT];DIRECT_CARET_BLINK=530;DIRECT_CARET_CALLS=0;
    (&mut *ptr::addr_of_mut!(DIRECT_CLIP_FORMATS)).clear();DIRECT_CLIP_FORMAT_OK=0;
    (&mut *ptr::addr_of_mut!(DIRECT_MENUS)).reset();DIRECT_CLASS_MENU_IDS=[0;crate::winwindow::CLASS_LIMIT];DIRECT_MENU_CALLS=0;DIRECT_MENU_LOADS=0;
    DIRECT_SUBCLASS_CALLS=0;DIRECT_SUBCLASS_NEXT=1;(&mut *ptr::addr_of_mut!(DIRECT_SUBCLASSES)).clear();
    DIRECT_WINDOW_LONG_OK=0;DIRECT_WINDOW_PROP_OK=0;(&mut *ptr::addr_of_mut!(DIRECT_WINDOW_PROPS)).clear();
    DIRECT_GUI_RESOURCES=[DIRECT_EMPTY_GUI_RESOURCE;128];DIRECT_GUI_RESOURCE_OK=0;
    (&mut *ptr::addr_of_mut!(DIRECT_SCALED_ICONS)).clear();DIRECT_ICON_SCALE_CALLS=0;DIRECT_ICON_SCALE_OK=0;DIRECT_ICON_RESAMPLED=0;
    (&mut *ptr::addr_of_mut!(DIRECT_IMAGE_LISTS)).reset();DIRECT_IMAGE_LIST_CALLS=0;DIRECT_IMAGE_LIST_CREATED=0;DIRECT_IMAGE_LIST_ICON_OK=0;
    for items in &mut *ptr::addr_of_mut!(DIRECT_TAB_ITEMS){items.clear();}
    for items in &mut *ptr::addr_of_mut!(DIRECT_TOOLBAR_BUTTONS){items.clear();}
    for items in &mut *ptr::addr_of_mut!(DIRECT_REBAR_BANDS){items.clear();}
    DIRECT_COMMON_WINDOWS=[EMPTY_COMMON_WINDOW;crate::winwindow::WINDOW_LIMIT];DIRECT_COMMON_MASK=0;DIRECT_COMMON_INIT_OK=0;DIRECT_COMMON_CREATED=0;DIRECT_COMMON_MESSAGES=0;
    DIRECT_DESKTOP=crate::winwindow::Desktop::new();
    DIRECT_CLASS_INFO=[[0;80];crate::winwindow::CLASS_LIMIT];for v in &mut *ptr::addr_of_mut!(DIRECT_WINDOW_EXTRA){*v=EMPTY_WINDOW_EXTRA;}
    (&mut *ptr::addr_of_mut!(DIRECT_DC)).clear();
    DIRECT_GETDC_OK=0;DIRECT_CLASS_OK=0;DIRECT_STRING_OK=0;DIRECT_WINDOW_OK=0;DIRECT_WINDOW_TAIL_CALLS=0;DIRECT_CREATE_DEPTH=0;DIRECT_CREATES=[DIRECT_EMPTY_CREATE;8];
}
// The resource object retains the genuine PE group and selected image RVA.
// Rendering/decoding and file-based image loading are separate services.
#[derive(Clone,Copy)]
struct DirectGuiResource{handle:u64,module:u64,kind:u16,id:u16,child:u16,offset:usize,len:usize,w:u32,h:u32,shared:bool}
const DIRECT_EMPTY_GUI_RESOURCE:DirectGuiResource=DirectGuiResource{handle:0,module:0,kind:0,id:0,child:0,offset:0,len:0,w:0,h:0,shared:false};
static mut DIRECT_GUI_RESOURCES:[DirectGuiResource;128]=[DIRECT_EMPTY_GUI_RESOURCE;128];
static mut DIRECT_GUI_RESOURCE_NEXT:u64=0x52000000;
static mut DIRECT_GUI_RESOURCE_OK:u64=0;
// Private compatibility-desktop registered clipboard format namespace.
// Registration does not imply clipboard data access or host clipboard sharing.
static mut DIRECT_CLIP_FORMATS:alloc::vec::Vec<ClipboardFormat>=alloc::vec::Vec::new();
static mut DIRECT_CLIP_FORMAT_OK:u64=0;
unsafe fn direct_clip_register(at:u64,wide:bool)->Result<u64,u32>{
    if at==0{return Err(87);}
    let mut name=[0u16;256];let step=if wide{2}else{1};
    let mut len=0usize;
    for j in 0..256usize{
        let p=phys(at.checked_add((j*step)as u64).ok_or(998u32)?,step,false).ok_or(998u32)?;
        let c=if wide{ptr::read_unaligned(p.cast::<u16>())}else{legacy_decode(1252,*p)};
        if c==0{len=j;break;}
        if j==255{return Err(206);}
        name[j]=c;
    }
    if len==0{return Err(87);}
    let t=&mut *ptr::addr_of_mut!(DIRECT_CLIP_FORMATS);
    if let Some(i)=t.iter().position(|f|f.len==len&&f.name[..len].iter().zip(name[..len].iter()).all(|(a,b)|upper_unit(*a)==upper_unit(*b))){return Ok(0xc000+i as u64);}
    // Keep a bounded allocation rather than consuming all 16384 atom IDs.
    if t.len()>=1024{return Err(8);}
    t.try_reserve(1).map_err(|_|8u32)?;
    t.push(ClipboardFormat{len,name});Ok(0xc000+(t.len()-1)as u64)
}
unsafe fn direct_clip_name(id:u32,dst:u64,cap:i32,wide:bool)->Result<u64,u32>{
    let i=id.checked_sub(0xc000).ok_or(87u32)?as usize;
    let f=(&*ptr::addr_of!(DIRECT_CLIP_FORMATS)).get(i).ok_or(87u32)?;
    if cap<=0||dst==0{return Err(87);}
    let n=f.len.min(cap as usize-1);let step=if wide{2}else{1};
    let p=phys(dst,(n+1)*step,true).ok_or(998u32)?;
    for j in 0..n{
        if wide{ptr::write_unaligned(p.add(j*2).cast::<u16>(),f.name[j]);}
        else{*p.add(j)=char::from_u32(f.name[j]as u32).and_then(|c|legacy_encode(1252,c)).unwrap_or(b'?');}
    }
    if wide{ptr::write_unaligned(p.add(n*2).cast::<u16>(),0);}else{*p.add(n)=0;}
    Ok(n as u64)
}
unsafe fn direct_clip_fixture()->bool{
    let a=STACK+0x2e00;let b=a+64;let c=b+64;let out=c+64;
    let Some(p)=phys(a,256,true)else{return false;};ptr::write_bytes(p,0,256);
    for(i,ch)in "Hi5Clipboard\u{00e9}".encode_utf16().enumerate(){ptr::write_unaligned(p.add(2*i).cast::<u16>(),ch);}
    let ansi=b"hi5clipboard\xC9\0";ptr::copy_nonoverlapping(ansi.as_ptr(),p.add(64),ansi.len());
    for(i,ch)in "Hi5Other".encode_utf16().enumerate(){ptr::write_unaligned(p.add(128+2*i).cast::<u16>(),ch);}
    let ok=direct_clip_register(a,true)==Ok(0xc000)&&direct_clip_register(b,false)==Ok(0xc000)
        &&direct_clip_register(c,true)==Ok(0xc001)&&direct_clip_register(0,true)==Err(87)
        &&direct_clip_register(1,true)==Err(998)
        &&direct_clip_name(0xc000,out,64,true)==Ok(13)
        &&ptr::read_unaligned(p.add(192+24).cast::<u16>())==0xe9
        &&ptr::read_unaligned(p.add(192+26).cast::<u16>())==0
        &&direct_clip_name(0xc000,out,4,false)==Ok(3)
        &&core::slice::from_raw_parts(p.add(192),4)==b"Hi5\0"
        &&direct_clip_name(1,out,4,true)==Err(87)
        &&direct_clip_name(0xc000,1,4,true)==Err(998)
        &&direct_clip_name(0xc000,out,0,true)==Err(87)
        &&direct_api("USER32.dll","RegisterClipboardFormatW")==Some(462)
        &&direct_api("KERNEL32.dll","RegisterClipboardFormatW").is_none();
    (&mut *ptr::addr_of_mut!(DIRECT_CLIP_FORMATS)).clear();ptr::write_bytes(p,0,256);ok
}
// A private desktop caret preference and one logical caret per GUI thread.
// This stores position, size and visibility accounting; the compositor
// must subsequently render/blink the caret. No host settings are modified.
#[derive(Clone,Copy)]
struct DirectCaret{hwnd:u64,x:i32,y:i32,w:i32,h:i32,gray:bool,hidden:u32}
const DIRECT_EMPTY_CARET:DirectCaret=DirectCaret{hwnd:0,x:0,y:0,w:0,h:0,gray:false,hidden:0};
static mut DIRECT_CARETS:[DirectCaret;DIRECT_THREAD_LIMIT]=[DIRECT_EMPTY_CARET;DIRECT_THREAD_LIMIT];
static mut DIRECT_CARET_BLINK:u32=530;
static mut DIRECT_CARET_CALLS:u64=0;
// Thread-local COM apartment bookkeeping for the isolated native runtime.
// This is the initialization/lifetime layer only: class activation,
// interface marshaling, drag/drop transport and OLE clipboard are separate.
#[derive(Clone,Copy)]
struct DirectApartment{mode:u8,co:u32,ole:u32}
const DIRECT_EMPTY_APARTMENT:DirectApartment=DirectApartment{mode:0,co:0,ole:0};
static mut DIRECT_APARTMENTS:[DirectApartment;DIRECT_THREAD_LIMIT]=[DIRECT_EMPTY_APARTMENT;DIRECT_THREAD_LIMIT];
static mut DIRECT_OLE_CALLS:u64=0;
static mut DIRECT_DROP_CALLS:u64=0;
const DIRECT_DRAG_NOTREGISTERED:u64=0x80040100;
const DIRECT_DRAG_INVALIDHWND:u64=0x80040102;
const DIRECT_E_NOTIMPL:u64=0x80004001;
const DIRECT_RPC_CHANGED_MODE:u64=0x80010106;
const DIRECT_CO_NOT_INITIALIZED:u64=0x800401f0;
const DIRECT_E_INVALIDARG:u64=0x80070057;
const DIRECT_E_OUTOFMEMORY:u64=0x8007000e;
fn direct_apartment_init(a:&mut DirectApartment,mode:u8,ole:bool)->u64{
    if a.mode!=0&&a.mode!=mode{return DIRECT_RPC_CHANGED_MODE;}
    let first=a.mode==0;
    if ole{
        let Some(n)=a.ole.checked_add(1)else{return DIRECT_E_OUTOFMEMORY;};a.ole=n;
    }else{
        let Some(n)=a.co.checked_add(1)else{return DIRECT_E_OUTOFMEMORY;};a.co=n;
    }
    a.mode=mode;
    if first{0}else{1} // S_OK / S_FALSE both require matching cleanup
}
fn direct_apartment_uninit(a:&mut DirectApartment,ole:bool){
    if ole{a.ole=a.ole.saturating_sub(1);}else{a.co=a.co.saturating_sub(1);}
    if a.co==0&&a.ole==0{*a=DIRECT_EMPTY_APARTMENT;}
}
unsafe fn direct_ole_api(id:usize,x:u64,y:u64)->u64{
    let a=&mut DIRECT_APARTMENTS[DIRECT_THREAD_CURRENT];
    match id{
        474=>if x==0{direct_apartment_init(a,1,true)}else{DIRECT_E_INVALIDARG},
        475=>{direct_apartment_uninit(a,true);0},
        476=>if x==0{direct_apartment_init(a,1,false)}else{DIRECT_E_INVALIDARG},
        477=>{
            if x!=0||y&!0x0e!=0{return DIRECT_E_INVALIDARG;}
            direct_apartment_init(a,if y&2!=0{1}else{2},false)
        },
        478=>{direct_apartment_uninit(a,false);0},
        479=>{
            if a.mode==0{return DIRECT_CO_NOT_INITIALIZED;}
            if x==0||y==0||x.abs_diff(y)<4||phys(x,4,true).is_none()||phys(y,4,true).is_none(){return DIRECT_E_INVALIDARG;}
            // STA=0, MTA=1, MAINSTA=3; qualifier NONE=0.
            let kind=if a.mode==2{1}else if DIRECT_THREAD_CURRENT==0{3}else{0};
            if write32(x,kind)&&write32(y,0){0}else{DIRECT_E_INVALIDARG}
        },
        _=>DIRECT_E_INVALIDARG
    }
}
unsafe fn direct_ole_fixture()->bool{
    let a=STACK+0x2e00;let b=a+4;
    let Some(p)=phys(a,8,true)else{return false;};ptr::write_bytes(p,0,8);
    let i=DIRECT_THREAD_CURRENT;
    DIRECT_APARTMENTS[i]=DIRECT_EMPTY_APARTMENT;
    let mut ok=direct_ole_api(479,a,b)==DIRECT_CO_NOT_INITIALIZED
        &&direct_ole_api(474,1,0)==DIRECT_E_INVALIDARG
        &&direct_ole_api(477,0,0x100)==DIRECT_E_INVALIDARG
        &&direct_ole_api(474,0,0)==0
        &&direct_ole_api(474,0,0)==1
        &&direct_ole_api(476,0,0)==1
        &&direct_ole_api(477,0,0)==DIRECT_RPC_CHANGED_MODE
        &&DIRECT_APARTMENTS[i].ole==2&&DIRECT_APARTMENTS[i].co==1
        &&direct_ole_api(479,a,b)==0
        &&ptr::read_unaligned(p.cast::<u32>())==3
        &&ptr::read_unaligned(p.add(4).cast::<u32>())==0
        &&direct_ole_api(479,a,a)==DIRECT_E_INVALIDARG
        &&direct_ole_api(475,0,0)==0&&direct_ole_api(478,0,0)==0
        &&DIRECT_APARTMENTS[i].ole==1&&DIRECT_APARTMENTS[i].mode==1
        &&direct_ole_api(475,0,0)==0&&direct_ole_api(479,a,b)==DIRECT_CO_NOT_INITIALIZED
        &&direct_ole_api(477,0,0)==0&&direct_ole_api(474,0,0)==DIRECT_RPC_CHANGED_MODE
        &&direct_ole_api(479,a,b)==0&&ptr::read_unaligned(p.cast::<u32>())==1
        &&direct_ole_api(478,0,0)==0&&DIRECT_APARTMENTS[i].mode==0;
    let mut other=DIRECT_EMPTY_APARTMENT;
    ok&=direct_apartment_init(&mut other,1,true)==0&&DIRECT_APARTMENTS[i].mode==0
        &&direct_api("OLE32.dll","OleInitialize")==Some(474)
        &&direct_api("USER32.dll","OleInitialize").is_none();
    DIRECT_APARTMENTS[i]=DIRECT_EMPTY_APARTMENT;ptr::write_bytes(p,0,8);ok
}
// OLE drop target admission and explicit unsupported transport result.
// Until AddRef/Release and drag event delivery exist, never claim registration,
// store an unowned interface, invoke a guest pointer, or return S_OK.
unsafe fn direct_drop_api(id:usize,hwnd:u64,target:u64)->u64{
    if id==496&&DIRECT_APARTMENTS[DIRECT_THREAD_CURRENT].ole==0{return DIRECT_E_OUTOFMEMORY;}
    let Some(owner)=direct_window_owner(hwnd)else{return DIRECT_DRAG_INVALIDHWND;};
    if id==497{return DIRECT_DRAG_NOTREGISTERED;}
    if id!=496||owner!=DIRECT_THREAD_CURRENT{return DIRECT_E_INVALIDARG;}
    if target==0||target%8!=0{return DIRECT_E_INVALIDARG;}
    let Some(p)=phys(target,8,false)else{return DIRECT_E_INVALIDARG;};
    let vt=ptr::read_unaligned(p.cast::<u64>());
    if vt==0||vt%8!=0{return DIRECT_E_INVALIDARG;}
    let Some(v)=phys(vt,7*8,false)else{return DIRECT_E_INVALIDARG;};
    // IUnknown + IDropTarget's four methods must be nonnull guest RX targets.
    for i in 0..7{
        let method=ptr::read_unaligned(v.add(i*8).cast::<u64>());
        if method==0||!direct_callback_valid(method){return DIRECT_E_INVALIDARG;}
    }
    DIRECT_E_NOTIMPL
}
unsafe fn direct_drop_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let vt=at+8;
    let Some(p)=phys(at,64,true)else{return false;};ptr::write_bytes(p,0,64);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=d.register(b"Hi5DropFixture",entry)else{return false;};
    let Some(hwnd)=d.create_sync(atom,0,[0,0,100,100])else{return false;};
    let i=DIRECT_THREAD_CURRENT;
    DIRECT_WINDOW_OWNERS[0]=(hwnd,i);
    let old=DIRECT_APARTMENTS[i];DIRECT_APARTMENTS[i]=DIRECT_EMPTY_APARTMENT;
    let mut ok=direct_drop_api(496,hwnd,at)==DIRECT_E_OUTOFMEMORY
        &&direct_ole_api(476,0,0)==0
        &&direct_drop_api(496,hwnd,at)==DIRECT_E_OUTOFMEMORY
        &&direct_ole_api(474,0,0)==1
        &&direct_drop_api(496,0,at)==DIRECT_DRAG_INVALIDHWND
        &&direct_drop_api(496,hwnd,0)==DIRECT_E_INVALIDARG
        &&direct_drop_api(496,hwnd,u64::MAX)==DIRECT_E_INVALIDARG
        &&direct_drop_api(496,hwnd,at)==DIRECT_E_INVALIDARG
        &&write64(at,vt)
        &&direct_drop_api(496,hwnd,at)==DIRECT_E_INVALIDARG;
    for n in 0..7{ok&=write64(vt+n*8,entry);}
    ok&=direct_drop_api(496,hwnd,at)==DIRECT_E_NOTIMPL
        &&direct_drop_api(497,hwnd,0)==DIRECT_DRAG_NOTREGISTERED
        &&direct_drop_api(497,0,0)==DIRECT_DRAG_INVALIDHWND
        &&write64(vt+16,STACK)
        &&direct_drop_api(496,hwnd,at)==DIRECT_E_INVALIDARG
        &&direct_api("OLE32.dll","RegisterDragDrop")==Some(496)
        &&direct_api("ole32.dll","RevokeDragDrop")==Some(497)
        &&direct_api("USER32.dll","RegisterDragDrop").is_none()
        &&direct_api("KERNEL32.dll","RevokeDragDrop").is_none();
    DIRECT_APARTMENTS[i]=old;direct_user_reset();ptr::write_bytes(p,0,64);ok
}
// Classic desktop visual-style policy. Preserve per-window associations,
// including the distinction between NULL and L"", without inventing HTHEME
// handles. A successful SetWindowTheme delivers the actual guest WNDPROC
// notification before returning; themed drawing remains unavailable.
#[derive(Clone,Copy)]
struct DirectTheme{hwnd:u64,app:Option<[u16;128]>,ids:Option<[u16;128]>}
const DIRECT_EMPTY_THEME:DirectTheme=DirectTheme{hwnd:0,app:None,ids:None};
static mut DIRECT_THEMES:[DirectTheme;crate::winwindow::WINDOW_LIMIT]=[DIRECT_EMPTY_THEME;crate::winwindow::WINDOW_LIMIT];
static mut DIRECT_THEME_CALLS:u64=0;
static mut DIRECT_THEME_NOTIFICATIONS:u64=0;
unsafe fn direct_theme_name(at:u64)->Result<Option<[u16;128]>,u64>{
    if at==0{return Ok(None);}
    let mut b=[0u16;128];
    direct_dialog_string(at,true,&mut b).ok_or(DIRECT_E_INVALIDARG)?;
    Ok(Some(b))
}
unsafe fn direct_theme_prepare(hwnd:u64,app:u64,ids:u64)->Result<(usize,DirectTheme),u64>{
    if direct_window_owner(hwnd)!=Some(DIRECT_THREAD_CURRENT){return Err(0x80070578);}
    let app=direct_theme_name(app)?;let ids=direct_theme_name(ids)?;
    let slots=&*ptr::addr_of!(DIRECT_THEMES);
    let i=slots.iter().position(|t|t.hwnd==hwnd).or_else(||slots.iter().position(|t|t.hwnd==0)).ok_or(DIRECT_E_OUTOFMEMORY)?;
    Ok((i,if app.is_none()&&ids.is_none(){DIRECT_EMPTY_THEME}else{DirectTheme{hwnd,app,ids}}))
}
unsafe fn direct_theme_set(f:&mut Frame,hwnd:u64,app:u64,ids:u64)->Result<(),u64>{
    let (i,t)=direct_theme_prepare(hwnd,app,ids)?;
    direct_message_callback(f,DirectMessage{hwnd,id:0x031a,wparam:0,lparam:0},498).map_err(|e|0x80070000u64|e as u64)?;
    DIRECT_THEMES[i]=t;
    Ok(())
}
unsafe fn direct_theme_query(id:usize,x:u64,y:u64)->u64{
    match id{
        499|500=>0, // no visual-style renderer active
        501=>{if direct_window_owner(x).is_none(){direct_set_error(1400);}0},
        502=>{if x!=0&&direct_window_owner(x).is_none(){direct_set_error(1400);}
            else if y==0||direct_theme_name(y).is_err(){direct_set_error(87);}0},
        503=>0x80070006, // no HTHEME was allocated
        _=>DIRECT_E_INVALIDARG
    }
}
unsafe fn direct_theme_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,32,true)else{return false;};ptr::write_bytes(p,0,32);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=d.register(b"Hi5ThemeFixture",entry)else{return false;};
    let Some(hwnd)=d.create_sync(atom,0,[0,0,100,100])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(hwnd,DIRECT_THREAD_CURRENT);
    ptr::write_unaligned(p.cast::<u16>(),69);
    let mut ok=direct_theme_prepare(0,0,0).is_err()
        &&direct_theme_prepare(hwnd,u64::MAX,0).is_err()
        &&direct_theme_name(at+8).is_ok_and(|v|v.is_some_and(|b|b[0]==0))
        &&direct_theme_query(499,0,0)==0&&direct_theme_query(500,0,0)==0
        &&direct_theme_query(501,hwnd,0)==0&&direct_theme_query(502,hwnd,at)==0
        &&direct_theme_query(503,0,0)==0x80070006
        &&direct_window_query(321,hwnd,0x031a,0)==Ok(0)
        &&direct_window_query(321,0,0x031a,0)==Err(1400)
        // Private messages delegated to DefWindowProc are unhandled, not errors.
        &&direct_window_query(321,hwnd,0x7fff,0)==Ok(0)
        // Preserve the negative test using a genuinely unsupported standard message.
        &&direct_window_query(321,hwnd,0x03ff,0)==Err(50)
        &&direct_window_query(321,0,0x7fff,0)==Err(1400)
        &&direct_api("UxTheme.dll","SetWindowTheme")==Some(498)
        &&direct_api("USER32.dll","SetWindowTheme").is_none()
        &&direct_module_name(b"uxtheme.dll")==DIRECT_UXTHEME_HANDLE;
    let mut f=Frame{rsp:TOP-0x108,rip:entry,cs:0x23,..EMPTY_THREAD_FRAME};
    ok&=direct_theme_set(&mut f,hwnd,at,at+8).is_ok();
    if DIRECT_MSG_DEPTH==1{
        ok&=f.rip==entry&&f.rcx==hwnd&&f.rdx==0x031a&&f.r8==0&&f.r9==0
            &&direct_theme_tail_return(DIRECT_MSG_RETURN,f.rsp)
            &&!direct_theme_tail_return(DIRECT_MSG_RETURN,f.rsp+8)
            &&DIRECT_THEMES[0].app.is_some_and(|b|b[0]==69)
            &&DIRECT_THEMES[0].ids.is_some_and(|b|b[0]==0);
        f.rsp+=8;f.rcx=123;let saved=DIRECT_API_CALLS;
        ok&=direct_message_return(&mut f)&&f.rax==0&&f.rsp==TOP-0x108;
        DIRECT_API_CALLS=saved;
    }else{ok=false;}
    ok&=direct_theme_prepare(hwnd,0,0).is_ok_and(|(_,t)|t.hwnd==0);
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(hwnd);
    direct_prune_window_owners();ok&=DIRECT_THEMES[0].hwnd==0;
    direct_user_reset();ptr::write_bytes(p,0,32);ok
}
// Query real private desktop window records, including a control's ID
// while its WM_CREATE callback is still active.
static mut DIRECT_HIERARCHY_CALLS:u64=0;
unsafe fn direct_hierarchy_api(id:usize,x:u64,y:u64,z:u64)->Result<u64,u32>{
    let d=&*ptr::addr_of!(DIRECT_DESKTOP);
    match id{
        480=>Ok(d.id(x).ok_or(1400u32)? as u32 as u64),
        481=>{if d.rect(x).is_none(){return Err(1400);}d.dialog_item(x,y as u32).ok_or(1421)},
        482=>Ok(d.is_child(x,y)as u64),
        483=>{
            if d.rect(x).is_none(){return Err(1400);}
            d.ancestor(x,y as u32).ok_or(87)
        },
        484|485=>{
            let name=d.class_name(x).ok_or(1400u32)?;
            let cap=z as i32;if cap<=0{return Err(87);}
            let n=name.len().min(cap as usize-1);let wide=id==484;let step=if wide{2}else{1};
            let p=phys(y,(n+1)*step,true).ok_or(998u32)?;
            for j in 0..n{if wide{ptr::write_unaligned(p.add(j*2).cast::<u16>(),name[j]as u16);}else{*p.add(j)=name[j];}}
            if wide{ptr::write_unaligned(p.add(n*2).cast::<u16>(),0);}else{*p.add(n)=0;}Ok(n as u64)
        },
        486=>{
            let owner=direct_window_owner(x).ok_or(1400u32)?;
            if y!=0&&!write32(y,1){return Err(998);}
            Ok(owner as u64+1)
        },
        _=>Err(87)
    }
}
// A bounded SetWindowPos transaction. Application WNDPROCs receive the
// mutable WINDOWPOS before commit and the final structure afterwards.
// Native controls without a subclass apply the same logical geometry.
#[derive(Clone,Copy)]
struct DirectPos{sp:u64,rip:u64,callback_sp:u64,hwnd:u64,proc:u64,owner:usize,id:usize,phase:u8}
const EMPTY_POS:DirectPos=DirectPos{sp:0,rip:0,callback_sp:0,hwnd:0,proc:0,owner:0,id:0,phase:0};
static mut DIRECT_POS_FRAMES:[DirectPos;8]=[EMPTY_POS;8];
static mut DIRECT_POS_DEPTH:usize=0;
static mut DIRECT_POS_OK:u64=0;
static mut DIRECT_POS_NOTIFY:u64=0;
fn direct_pos_flags(flags:u32)->bool{flags&!0x27ff==0&&flags&0xc0!=0xc0}
unsafe fn direct_pos_validate(h:u64,after:u64,r:[i32;4],flags:u32)->Result<(),u32>{
    if direct_window_owner(h)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}
    if !direct_pos_flags(flags){return Err(87);}
    if !(&*ptr::addr_of!(DIRECT_DESKTOP)).position_valid(h,after,r,flags){return Err(87);}
    Ok(())
}
unsafe fn direct_pos_commit(h:u64,after:u64,r:[i32;4],flags:u32)->Result<(),u32>{
    direct_pos_validate(h,after,r,flags)?;
    if !(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).position(h,after,r,flags){return Err(87);}
    if flags&8==0{let _=direct_paint_api(487,h,0,0);}
    let actual=(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(h).ok_or(1400u32)?;
    serial::metric("H5K: DIRECT_WINDOW_POSITION_HWND=",h);
    serial::metric("H5K: DIRECT_WINDOW_POSITION_WIDTH=",actual[2]as u64);
    serial::metric("H5K: DIRECT_WINDOW_POSITION_HEIGHT=",actual[3]as u64);
    Ok(())
}
unsafe fn direct_pos_write(at:u64,h:u64,after:u64,r:[i32;4],flags:u32)->bool{
    let Some(p)=phys(at,40,true)else{return false;};ptr::write_bytes(p,0,40);
    ptr::write_unaligned(p.cast::<u64>(),h);ptr::write_unaligned(p.add(8).cast::<u64>(),after);
    for(i,v)in r.iter().enumerate(){ptr::write_unaligned(p.add(16+i*4).cast::<i32>(),*v);}
    ptr::write_unaligned(p.add(32).cast::<u32>(),flags);true
}
unsafe fn direct_pos_read(at:u64,h:u64)->Result<(u64,[i32;4],u32),u32>{
    let p=phys(at,40,false).ok_or(998u32)?;
    if ptr::read_unaligned(p.cast::<u64>())!=h{return Err(87);}
    let mut r=[0;4];for(i,v)in r.iter_mut().enumerate(){*v=ptr::read_unaligned(p.add(16+i*4).cast::<i32>());}
    Ok((ptr::read_unaligned(p.add(8).cast::<u64>()),r,ptr::read_unaligned(p.add(32).cast::<u32>())))
}
unsafe fn direct_pos_deliver(f:&mut Frame,slot:usize,msg:u32)->bool{
    let state=DIRECT_POS_FRAMES[slot];
    if state.owner!=DIRECT_THREAD_CURRENT||!direct_callback_valid(state.proc)||!write64(state.callback_sp,DIRECT_POS_RETURN){return false;}
    f.rsp=state.callback_sp;f.rip=state.proc;f.rcx=state.hwnd;f.rdx=msg as u64;f.r8=0;f.r9=state.callback_sp+48;true
}
unsafe fn direct_pos_begin(id:usize,f:&mut Frame,h:u64,after:u64,r:[i32;4],flags:u32)->Result<Option<u64>,u32>{
    direct_pos_validate(h,after,r,flags)?;
    let proc=(&*ptr::addr_of!(DIRECT_DESKTOP)).procedure(h).ok_or(1400u32)?;
    // Native control position changes are synchronous logical state changes.
    // Native control-specific layout/subclass notifications remain separate.
    if proc==DIRECT_COMMON_PROC{direct_pos_commit(h,after,r,flags)?;return Ok(Some(1));}
    if proc==0||!direct_callback_valid(proc)||DIRECT_POS_DEPTH>=8{return Err(87);}
    let sp=f.rsp.checked_sub(112).ok_or(998u32)?;
    if sp%16!=8||sp<direct_thread_bounds().0||phys(sp,112,true).is_none()||!direct_pos_write(sp+48,h,after,r,flags){return Err(998);}
    let slot=DIRECT_POS_DEPTH;
    let phase=if flags&0x400!=0{2}else{1};
    if phase==2{direct_pos_commit(h,after,r,flags)?;}
    DIRECT_POS_FRAMES[slot]=DirectPos{sp:f.rsp,rip:f.rip,callback_sp:sp,hwnd:h,proc,owner:DIRECT_THREAD_CURRENT,id,phase};
    DIRECT_POS_DEPTH+=1;
    if !direct_pos_deliver(f,slot,if phase==1{0x46}else{0x47}){DIRECT_POS_DEPTH-=1;DIRECT_POS_FRAMES[slot]=EMPTY_POS;return Err(998);}
    Ok(None)
}
unsafe fn direct_pos_return(f:&mut Frame)->bool{
    if DIRECT_POS_DEPTH==0||f.cs!=0x23{return false;}
    let slot=DIRECT_POS_DEPTH-1;let state=DIRECT_POS_FRAMES[slot];
    if state.owner!=DIRECT_THREAD_CURRENT||f.rsp!=state.callback_sp+8{return false;}
    DIRECT_POS_NOTIFY+=1;
    let mut result=Ok(());
    if state.phase==1{
        result=direct_pos_read(state.callback_sp+48,state.hwnd).and_then(|(after,r,flags)|direct_pos_commit(state.hwnd,after,r,flags));
        if result.is_ok(){DIRECT_POS_FRAMES[slot].phase=2;return direct_pos_deliver(f,slot,0x47);}
    }
    DIRECT_POS_DEPTH-=1;DIRECT_POS_FRAMES[slot]=EMPTY_POS;
    f.rsp=state.sp;f.rip=state.rip;f.rax=0;DIRECT_API_CALLS+=1;
    match result{Ok(())=>{f.rax=1;DIRECT_POS_OK+=1;serial::write("H5K: DIRECT_WINDOW_POS_GUEST_OK|");serial::line(DIRECT_NAMES[state.id]);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_WINDOW_POS_ERROR=",e as u64);}}
    true
}
unsafe fn direct_pos_tail(ret:u64,sp:u64)->bool{
    if ret!=DIRECT_POS_RETURN||DIRECT_POS_DEPTH==0{return false;}
    let p=DIRECT_POS_FRAMES[DIRECT_POS_DEPTH-1];p.owner==DIRECT_THREAD_CURRENT&&sp==p.callback_sp
}
unsafe fn direct_pos_api(id:usize,f:&mut Frame)->Result<Option<u64>,u32>{
    let h=f.rcx;
    if id==536{
        let r=[f.r8 as i32,f.r9 as i32,arg(f,40).ok_or(998u32)? as i32,arg(f,48).ok_or(998u32)? as i32];
        let flags=arg(f,56).ok_or(998u32)? as u32;direct_pos_begin(id,f,h,f.rdx,r,flags)
    }else{
        let r=[f.rdx as i32,f.r8 as i32,f.r9 as i32,arg(f,40).ok_or(998u32)? as i32];
        let repaint=arg(f,48).ok_or(998u32)? as u32!=0;direct_pos_begin(id,f,h,0,r,0x14|if repaint{0}else{8})
    }
}
unsafe fn direct_pos_fixture(entry:u64)->bool{
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=d.register(b"Hi5Position",entry)else{return false;};
    let Some(a)=d.create_sync(atom,0,[1,2,100,80])else{return false;};
    let Some(b)=d.create_sync(atom,0,[3,4,30,20])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(a,DIRECT_THREAD_CURRENT);DIRECT_WINDOW_OWNERS[1]=(b,DIRECT_THREAD_CURRENT);
    let saved=DIRECT_API_CALLS;
    let mut ok=direct_pos_commit(a,0,[10,20,120,90],0x54)==Ok(())
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(a)==Some([10,20,120,90])
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).visible(a)
        &&direct_pos_commit(a,0,[0,0,-1,-1],0x17)==Ok(())
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(a)==Some([10,20,120,90])
        &&direct_pos_commit(a,0,[0,0,-1,10],0x14)==Err(87)
        &&direct_pos_commit(a,0,[0,0,20,10],0x8000)==Err(87)
        &&direct_pos_commit(a,u64::MAX,[0;4],0x13)==Ok(())
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).long(a,-20).is_some_and(|v|v&8!=0)
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).z_index(a)>(&*ptr::addr_of!(DIRECT_DESKTOP)).z_index(b)
        &&direct_pos_commit(a,1,[0;4],0x13)==Ok(())
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).z_index(a)<(&*ptr::addr_of!(DIRECT_DESKTOP)).z_index(b);
    let sp=TOP-0x108;let mut f=Frame{rsp:sp,rip:entry,cs:0x23,..EMPTY_THREAD_FRAME};
    ok&=direct_pos_begin(536,&mut f,a,0,[40,50,200,100],0x14)==Ok(None)&&f.rdx==0x46;
    if DIRECT_POS_DEPTH==1{
        let cb=f.rsp;let wp=f.r9;
        ok&=direct_pos_tail(DIRECT_POS_RETURN,cb)&&!direct_pos_tail(DIRECT_POS_RETURN,cb+8)
            &&write32(wp+16,60)&&!direct_pos_return(&mut f);
        f.rsp=cb+8;ok&=direct_pos_return(&mut f)&&f.rdx==0x47&&(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(a)==Some([60,50,200,100]);
        f.rsp=cb+8;ok&=direct_pos_return(&mut f)&&f.rsp==sp&&f.rax==1&&DIRECT_POS_DEPTH==0;
    }else{ok=false;}
    ok&=direct_pos_begin(537,&mut f,a,0,[1,2,30,40],0x414)==Ok(None)&&f.rdx==0x47;
    if DIRECT_POS_DEPTH==1{f.rsp+=8;ok&=direct_pos_return(&mut f)&&f.rax==1;}else{ok=false;}
    ok&=direct_pos_commit(a,0,[0;4],0x97)==Ok(())&&!(&*ptr::addr_of!(DIRECT_DESKTOP)).visible(a)
        &&direct_api("USER32.dll","SetWindowPos")==Some(536)&&direct_api("KERNEL32.dll","SetWindowPos").is_none();
    direct_user_reset();DIRECT_API_CALLS=saved;ok
}
unsafe fn direct_hierarchy_fixture(entry:u64)->bool{
    let a=STACK+0x2e00;let Some(p)=phys(a,128,true)else{return false;};ptr::write_bytes(p,0,128);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=d.register(b"Hi5Hierarchy",entry)else{return false;};
    let Some(root)=d.create_sync(atom,0,[0,0,320,240])else{return false;};
    let Some(child)=d.create_sync(atom,root,[1,2,100,100])else{return false;};
    let Some(grand)=d.create_sync(atom,child,[3,4,20,20])else{return false;};
    let Some(popup)=d.create_sync(atom,root,[0,0,30,30])else{return false;};
    if !d.configure(child,0x40000000,0,77)||!d.configure(grand,0x40000000,0,88)||!d.configure(popup,0x80000000,0,77){return false;}
    DIRECT_WINDOW_OWNERS[0]=(root,DIRECT_THREAD_CURRENT);
    DIRECT_WINDOW_OWNERS[1]=(child,DIRECT_THREAD_CURRENT);
    DIRECT_WINDOW_OWNERS[2]=(grand,DIRECT_THREAD_CURRENT);
    DIRECT_WINDOW_OWNERS[3]=(popup,DIRECT_THREAD_CURRENT);
    let mut ok=direct_hierarchy_api(480,child,0,0)==Ok(77)
        &&direct_hierarchy_api(480,root,0,0)==Ok(0)
        &&direct_hierarchy_api(480,0,0,0)==Err(1400)
        &&direct_hierarchy_api(481,root,77,0)==Ok(child)
        &&direct_hierarchy_api(481,root,88,0)==Err(1421)
        &&direct_hierarchy_api(481,child,88,0)==Ok(grand)
        &&direct_hierarchy_api(482,root,grand,0)==Ok(1)
        &&direct_hierarchy_api(482,root,popup,0)==Ok(0)
        &&direct_hierarchy_api(482,root,root,0)==Ok(0)
        &&direct_hierarchy_api(483,grand,1,0)==Ok(child)
        &&direct_hierarchy_api(483,grand,2,0)==Ok(root)
        &&direct_hierarchy_api(483,popup,2,0)==Ok(popup)
        &&direct_hierarchy_api(483,popup,3,0)==Ok(root)
        &&direct_hierarchy_api(483,root,0,0)==Err(87)
        &&direct_hierarchy_api(484,child,a,64)==Ok(12)
        &&ptr::read_unaligned(p.add(24).cast::<u16>())==0
        &&direct_hierarchy_api(485,child,a,4)==Ok(3)
        &&core::slice::from_raw_parts(p,4)==b"Hi5\0"
        &&direct_hierarchy_api(484,child,1,4)==Err(998)
        &&direct_hierarchy_api(486,child,a,0)==Ok(DIRECT_THREAD_CURRENT as u64+1)
        &&ptr::read_unaligned(p.cast::<u32>())==1
        &&direct_hierarchy_api(486,child,0,0)==Ok(DIRECT_THREAD_CURRENT as u64+1)
        &&direct_api("USER32.dll","GetDlgCtrlID")==Some(480)
        &&direct_api("KERNEL32.dll","GetDlgCtrlID").is_none();
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).set_long(child,-12,99)==Some(77)
        &&direct_hierarchy_api(480,child,0,0)==Ok(99)
        &&direct_hierarchy_api(481,root,99,0)==Ok(child);
    direct_user_reset();ptr::write_bytes(p,0,128);ok
}
// Exact clipped dirty rectangles with bounded per-window region complexity.
// Paint DCs are logical; this layer does not claim pixels were rendered.
type PaintRect=[i32;4];
struct DirectPaint{hwnd:u64,owner:usize,dirty:alloc::vec::Vec<PaintRect>,erase:bool,dc:u64,ps:u64}
static mut DIRECT_PAINT:alloc::vec::Vec<DirectPaint>=alloc::vec::Vec::new();
static mut DIRECT_PAINT_CALLS:u64=0;
fn direct_rect_intersect(a:PaintRect,b:PaintRect)->Option<PaintRect>{
    let r=[a[0].max(b[0]),a[1].max(b[1]),a[2].min(b[2]),a[3].min(b[3])];
    (r[0]<r[2]&&r[1]<r[3]).then_some(r)
}
fn direct_rect_union(a:PaintRect,b:PaintRect)->PaintRect{[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]}
unsafe fn direct_paint_rect(h:u64,at:u64)->Result<Option<PaintRect>,u32>{
    let r=(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(h).ok_or(1400u32)?;
    let client=[0,0,r[2],r[3]];
    if at==0{return Ok(direct_rect_intersect(client,client));}
    let p=phys(at,16,false).ok_or(998u32)?;
    let mut q=[0;4];for(i,v)in q.iter_mut().enumerate(){*v=ptr::read_unaligned(p.add(i*4).cast::<i32>());}
    Ok(direct_rect_intersect(client,q))
}
unsafe fn direct_paint_write_rect(p:*mut u8,r:PaintRect){
    for(i,v)in r.iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<i32>(),*v);}
}
unsafe fn direct_paint_api(id:usize,h:u64,y:u64,z:u64)->Result<u64,u32>{
    let owner=direct_window_owner(h).ok_or(1400u32)?;
    if owner!=DIRECT_THREAD_CURRENT{return Err(50);}
    let region=if matches!(id,487|488){direct_paint_rect(h,y)?}else{None};
    let t=&mut *ptr::addr_of_mut!(DIRECT_PAINT);
    let i=if let Some(i)=t.iter().position(|v|v.hwnd==h){i}else{
        if t.len()>=crate::winwindow::WINDOW_LIMIT{return Err(8);}t.try_reserve(1).map_err(|_|8u32)?;
        t.push(DirectPaint{hwnd:h,owner,dirty:alloc::vec::Vec::new(),erase:false,dc:0,ps:0});t.len()-1
    };
    let q=&mut t[i];
    match id{
        487=>{
            if let Some(r)=region{
                if y==0{q.dirty.clear();}
                if !q.dirty.contains(&r){
                    if q.dirty.len()>=128{return Err(8);}
                    q.dirty.try_reserve(1).map_err(|_|8u32)?;q.dirty.push(r);
                }
                q.erase|=z!=0;
            }Ok(1)
        },
        488=>{
            if y==0{q.dirty.clear();}
            else if let Some(r)=region{
                let mut next=alloc::vec::Vec::new();
                next.try_reserve(q.dirty.len()*4).map_err(|_|8u32)?;
                for &d in &q.dirty{
                    if let Some(v)=direct_rect_intersect(d,r){
                        for p in [[d[0],d[1],d[2],v[1]],[d[0],v[3],d[2],d[3]],[d[0],v[1],v[0],v[3]],[v[2],v[1],d[2],v[3]]]{if p[0]<p[2]&&p[1]<p[3]{next.push(p);}}
                    }else{next.push(d);}
                    if next.len()>128{return Err(8);}
                }q.dirty=next;
            }
            if q.dirty.is_empty(){q.erase=false;}Ok(1)
        },
        489=>{
            let bound=q.dirty.iter().copied().reduce(direct_rect_union);
            if y!=0{let p=phys(y,16,true).ok_or(998u32)?;direct_paint_write_rect(p,bound.unwrap_or([0;4]));}
            // No background erase callback is delivered by a query yet.
            if z!=0&&q.erase{serial::line("H5K: DIRECT_PAINT_ERASE_DEFERRED");}
            Ok(bound.is_some()as u64)
        },
        490=>{
            if q.dc!=0{return Err(170);}
            let p=phys(y,72,true).ok_or(998u32)?;
            let dc=direct_user_call(296,h,0)?;
            let bound=q.dirty.iter().copied().reduce(direct_rect_union).unwrap_or([0;4]);
            ptr::write_bytes(p,0,72);ptr::write_unaligned(p.cast::<u64>(),dc);
            ptr::write_unaligned(p.add(8).cast::<u32>(),q.erase as u32);direct_paint_write_rect(p.add(12),bound);
            q.dirty.clear();q.erase=false;q.dc=dc;q.ps=y;Ok(dc)
        },
        491=>{
            if q.dc==0||q.ps!=y{return Err(87);}
            let p=phys(y,72,false).ok_or(998u32)?;
            if ptr::read_unaligned(p.cast::<u64>())!=q.dc{return Err(6);}
            direct_user_call(297,h,q.dc)?;q.dc=0;q.ps=0;Ok(1)
        },
        _=>Err(87)
    }
}
unsafe fn direct_paint_prune(){
    let t=&mut *ptr::addr_of_mut!(DIRECT_PAINT);
    let d=&*ptr::addr_of!(DIRECT_DESKTOP);
    t.retain(|q|{
        if d.rect(q.hwnd).is_some(){return true;}
        if q.dc!=0{(&mut *ptr::addr_of_mut!(DIRECT_DC)).release(q.dc,q.owner as u32+1,crate::compat_dc::Target::Window(q.hwnd));}
        false
    });
}
unsafe fn direct_pending_paint(hwnd:u64,min:u32,max:u32)->Option<DirectMessage>{
    if hwnd==u64::MAX||!(min==0&&max==0||min<=0x0f&&0x0f<=max){return None;}
    let desk=&*ptr::addr_of!(DIRECT_DESKTOP);
    let q=(&*ptr::addr_of!(DIRECT_PAINT)).iter().find(|q|q.owner==DIRECT_THREAD_CURRENT&&q.dc==0&&!q.dirty.is_empty()&&desk.visible(q.hwnd)&&(hwnd==0||q.hwnd==hwnd||desk.is_child(hwnd,q.hwnd)))?;
    Some(DirectMessage{hwnd:q.hwnd,id:0x0f,wparam:0,lparam:0})
}
unsafe fn direct_paint_fixture(entry:u64)->bool{
    let a=STACK+0x2e00;let b=a+32;let ps=a+64;
    let Some(p)=phys(a,144,true)else{return false;};ptr::write_bytes(p,0,144);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=d.register(b"Hi5PaintFixture",entry)else{return false;};
    let Some(h)=d.create_sync(atom,0,[0,0,100,80])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(h,DIRECT_THREAD_CURRENT);
    direct_paint_write_rect(p,[-10,5,40,30]);
    let mut ok=direct_paint_api(487,h,a,1)==Ok(1)&&direct_paint_api(489,h,b,0)==Ok(1)
        &&ptr::read_unaligned(p.add(32).cast::<i32>())==0&&ptr::read_unaligned(p.add(44).cast::<i32>())==30
        &&direct_pending_paint(h,0,0).is_none();
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).show(h,true)&&direct_pending_paint(h,0,0).is_some_and(|m|m.id==0x0f);
    direct_paint_write_rect(p,[0,5,20,30]);
    ok&=direct_paint_api(488,h,a,0)==Ok(1)&&direct_paint_api(489,h,b,0)==Ok(1)
        &&ptr::read_unaligned(p.add(32).cast::<i32>())==20;
    let dc=direct_paint_api(490,h,ps,0).unwrap_or(0);
    ok&=dc!=0&&ptr::read_unaligned(p.add(64).cast::<u64>())==dc
        &&ptr::read_unaligned(p.add(72).cast::<u32>())==1
        &&ptr::read_unaligned(p.add(76).cast::<i32>())==20
        &&direct_paint_api(489,h,b,0)==Ok(0)&&direct_pending_paint(h,0,0).is_none()
        &&direct_paint_api(491,h,a,0)==Err(87)&&direct_paint_api(491,h,ps,0)==Ok(1)
        &&direct_paint_api(491,h,ps,0)==Err(87)
        &&direct_paint_api(487,h,0,0)==Ok(1)&&direct_paint_api(488,h,0,0)==Ok(1)
        &&direct_paint_api(489,h,0,0)==Ok(0)&&direct_paint_api(487,h,1,0)==Err(998)
        &&direct_api("USER32.dll","InvalidateRect")==Some(487)&&direct_api("KERNEL32.dll","InvalidateRect").is_none();
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(h);
    direct_prune_window_owners();ok&=(&*ptr::addr_of!(DIRECT_PAINT)).is_empty();
    direct_user_reset();ptr::write_bytes(p,0,144);ok
}
// Session-local input preferences. Report unavailable rendering features
// as disabled; no host settings, registry writes or broadcasts are implied.
#[derive(Clone,Copy)]
struct DirectPrefs{lines:u32,chars:u32,double_click:u32,keyboard_delay:u32,keyboard_speed:u32}
const DIRECT_DEFAULT_PREFS:DirectPrefs=DirectPrefs{lines:3,chars:3,double_click:500,keyboard_delay:1,keyboard_speed:31};
static mut DIRECT_PREFS:DirectPrefs=DIRECT_DEFAULT_PREFS;
static mut DIRECT_SPI_CALLS:u64=0;
// Session-local NONCLIENTMETRICS in Windows A/W layouts. Support
// the legacy structure without iPaddedBorderWidth as well as Vista+.
unsafe fn direct_nonclient_metrics(wide:bool,ui:u32,at:u64)->Result<u64,u32>{
    let lf=if wide{92usize}else{60usize};let full=44+5*lf;let old=full-4;
    let header=phys(at,4,false).ok_or(998u32)?;
    let cb=ptr::read_unaligned(header.cast::<u32>())as usize;
    if (cb!=full&&cb!=old)||ui as usize!=cb{return Err(87);}
    let p=phys(at,cb,true).ok_or(998u32)?;
    ptr::write_bytes(p,0,cb);
    let put=|off:usize,value:i32|ptr::write_unaligned(p.add(off).cast::<i32>(),value);
    put(0,cb as i32);put(4,1);put(8,16);put(12,16);put(16,18);put(20,24);
    let small=24+lf;put(small,16);put(small+4,18);
    let menu=small+8+lf;put(menu,18);put(menu+4,22);
    for (off,height,weight) in [(24usize,-16,400),(small+8,-14,400),(menu+8,-16,400),(menu+8+lf,-16,400),(menu+8+2*lf,-16,400)]{
        put(off,height);put(off+16,weight);*p.add(off+23)=1;
        for(i,&v)in b"DejaVu Sans".iter().enumerate(){
            if wide{ptr::write_unaligned(p.add(off+28+i*2).cast::<u16>(),v as u16);}else{*p.add(off+28+i)=v;}
        }
    }
    if cb==full{put(old,1);}
    serial::line("H5K: DIRECT_NONCLIENT_METRICS_OK");Ok(1)
}
unsafe fn direct_spi_api(id:usize,x:u64,y:u64,z:u64,w:u64)->Result<u64,u32>{
    if id==494{return Ok(DIRECT_PREFS.double_click as u64);}
    if id==495{DIRECT_PREFS.double_click=if x as u32==0{500}else{(x as u32).min(5000)};return Ok(1);}
    let action=x as u32;let ui=y as u32;
    if w!=0{return Err(50);} // persistent settings/broadcasts are not implemented
    match action{
        0x29=>return direct_nonclient_metrics(id==492,ui,z),
        0x69|0x6d|0x0b|0x17|0x20=>{
            if z!=0{return Err(87);}
            match action{
                0x69=>DIRECT_PREFS.lines=ui,
                0x6d=>DIRECT_PREFS.chars=ui,
                0x0b=>{if ui>31{return Err(87);}DIRECT_PREFS.keyboard_speed=ui;},
                0x17=>{if ui>3{return Err(87);}DIRECT_PREFS.keyboard_delay=ui;},
                0x20=>DIRECT_PREFS.double_click=if ui==0{500}else{ui.min(5000)},
                _=>unreachable!()
            }return Ok(1)
        },
        0x30=>{
            let rect=direct_monitor_rect().ok_or(50u32)?;
            let p=phys(z,16,true).ok_or(998u32)?;
            direct_paint_write_rect(p,rect);return Ok(1)
        },
        _=>{}
    }
    let value=match action{
        0x68=>DIRECT_PREFS.lines,0x6c=>DIRECT_PREFS.chars,
        0x0a=>DIRECT_PREFS.keyboard_speed,0x16=>DIRECT_PREFS.keyboard_delay,
        0x1020|0x4a|0x1048|0x1024|0x1022=>0,
        0x200c=>1400,0x200a=>1,0x2012=>1,
        _=>return Err(1439)
    };
    if !write32(z,value){return Err(998);}Ok(1)
}
unsafe fn direct_spi_fixture()->bool{
    let a=STACK+0x2e00;let Some(p)=phys(a,32,true)else{return false;};ptr::write_bytes(p,0,32);
    let get=|action:u64,expected:u32|direct_spi_api(492,action,0,a,0)==Ok(1)&&ptr::read_unaligned(p.cast::<u32>())==expected;
    let mut ok=get(0x68,3)&&get(0x6c,3)&&get(0x1020,0)&&get(0x4a,0)&&get(0x200c,1400)
        &&direct_spi_api(493,0x69,u32::MAX as u64,0,0)==Ok(1)&&get(0x68,u32::MAX)
        &&direct_spi_api(492,0x6d,5,0,0)==Ok(1)&&get(0x6c,5)
        &&direct_spi_api(492,0x69,7,0,1)==Err(50)&&get(0x68,u32::MAX)
        &&direct_spi_api(492,0x68,0,1,0)==Err(998)
        &&direct_spi_api(492,0xffff,0,a,0)==Err(1439)
        &&direct_spi_api(494,0,0,0,0)==Ok(500)
        &&direct_spi_api(495,700,0,0,0)==Ok(1)&&direct_spi_api(494,0,0,0,0)==Ok(700)
        &&direct_spi_api(495,9000,0,0,0)==Ok(1)&&direct_spi_api(494,0,0,0,0)==Ok(5000)
        &&direct_spi_api(495,0,0,0,0)==Ok(1)&&direct_spi_api(494,0,0,0,0)==Ok(500)
        &&direct_api("USER32.dll","SystemParametersInfoW")==Some(492)
        &&direct_api("KERNEL32.dll","SystemParametersInfoW").is_none();
    ok&=direct_spi_api(492,0x30,0,a,0)==Ok(1);
    if let Some(rect)=direct_monitor_rect(){for(i,v)in rect.iter().enumerate(){ok&=ptr::read_unaligned(p.add(i*4).cast::<i32>())==*v;}}else{ok=false;}
    let m=STACK+0x3000;
    if let Some(q)=phys(m,508,true){
        ptr::write_bytes(q,0,508);
        ok&=write32(m,504)&&write32(m+504,0x12345678)
            &&direct_spi_api(492,0x29,504,m,0)==Ok(1)
            &&ptr::read_unaligned(q.add(316).cast::<i32>())==-16
            &&ptr::read_unaligned(q.add(344).cast::<u16>())==68
            &&ptr::read_unaligned(q.add(504).cast::<u32>())==0x12345678
            &&write32(m,500)&&direct_spi_api(492,0x29,500,m,0)==Ok(1)
            &&write32(m,344)&&direct_spi_api(493,0x29,344,m,0)==Ok(1)
            &&ptr::read_unaligned(q.add(220).cast::<i32>())==-16
            &&*q.add(248)==68
            &&direct_spi_api(493,0x29,343,m,0)==Err(87)
            &&direct_spi_api(492,0x29,504,0,0)==Err(998);
        ptr::write_bytes(q,0,508);
    }else{ok=false;}
    DIRECT_PREFS=DIRECT_DEFAULT_PREFS;ptr::write_bytes(p,0,32);ok
}
unsafe fn direct_caret_api(id:usize,x:u64,y:u64,z:u64,w:u64)->Result<u64,u32>{
    let c=&mut DIRECT_CARETS[DIRECT_THREAD_CURRENT];
    match id{
        466=>Ok(DIRECT_CARET_BLINK as u64),
        467=>{let ms=x as u32;if ms==0{return Err(87);}DIRECT_CARET_BLINK=ms;Ok(1)},
        468=>{
            if direct_window_owner(x)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}
            // Solid (NULL) and gray (1) carets only. Bitmap decoding is
            // not yet implemented in the direct GDI facade.
            if y>1{return Err(50);}
            let width=z as i32;let height=w as i32;
            if width<0||height<0{return Err(87);}
            *c=DirectCaret{hwnd:x,x:0,y:0,w:width.max(1),h:height.max(1),gray:y==1,hidden:1};Ok(1)
        },
        469=>{if c.hwnd==0{return Err(1400);}*c=DIRECT_EMPTY_CARET;Ok(1)},
        470|471=>{
            if c.hwnd==0||x!=0&&x!=c.hwnd{return Err(1400);}
            if id==470{c.hidden=c.hidden.saturating_sub(1);}else{c.hidden=c.hidden.checked_add(1).ok_or(8u32)?;}Ok(1)
        },
        472=>{if c.hwnd==0{return Err(1400);}c.x=x as i32;c.y=y as i32;Ok(1)},
        473=>{
            if c.hwnd==0{return Err(1400);}
            let p=phys(x,8,true).ok_or(998u32)?;
            ptr::write_unaligned(p.cast::<i32>(),c.x);ptr::write_unaligned(p.add(4).cast::<i32>(),c.y);Ok(1)
        },
        _=>Err(87)
    }
}
unsafe fn direct_caret_fixture(entry:u64)->bool{
    let a=STACK+0x2e00;let Some(p)=phys(a,8,true)else{return false;};ptr::write_bytes(p,0,8);
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=desk.register(b"Hi5CaretFixture",entry)else{return false;};
    let Some(h)=desk.create_sync(atom,0,[0,0,100,100])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(h,DIRECT_THREAD_CURRENT);
    let i=DIRECT_THREAD_CURRENT;
    let mut ok=direct_caret_api(466,0,0,0,0)==Ok(530)
        &&direct_caret_api(467,750,0,0,0)==Ok(1)&&direct_caret_api(466,0,0,0,0)==Ok(750)
        &&direct_caret_api(467,u32::MAX as u64,0,0,0)==Ok(1)&&direct_caret_api(466,0,0,0,0)==Ok(u32::MAX as u64)
        &&direct_caret_api(467,0,0,0,0)==Err(87)
        &&direct_caret_api(468,0,0,2,16)==Err(1400)
        &&direct_caret_api(468,h,2,2,16)==Err(50)
        &&direct_caret_api(468,h,0,2,16)==Ok(1)
        &&DIRECT_CARETS[i].w==2&&DIRECT_CARETS[i].h==16&&!DIRECT_CARETS[i].gray&&DIRECT_CARETS[i].hidden==1
        &&direct_caret_api(470,h,0,0,0)==Ok(1)&&DIRECT_CARETS[i].hidden==0
        &&direct_caret_api(471,h,0,0,0)==Ok(1)&&direct_caret_api(471,0,0,0,0)==Ok(1)
        &&direct_caret_api(470,h,0,0,0)==Ok(1)&&DIRECT_CARETS[i].hidden==1
        &&direct_caret_api(472,(-3i32)as u32 as u64,27,0,0)==Ok(1)
        &&direct_caret_api(473,a,0,0,0)==Ok(1)
        &&ptr::read_unaligned(p.cast::<i32>())==-3&&ptr::read_unaligned(p.add(4).cast::<i32>())==27
        &&direct_caret_api(473,1,0,0,0)==Err(998)
        &&direct_caret_api(469,0,0,0,0)==Ok(1)&&direct_caret_api(469,0,0,0,0)==Err(1400)
        &&direct_caret_api(468,h,1,0,0)==Ok(1)&&DIRECT_CARETS[i].gray&&DIRECT_CARETS[i].w==1
        &&direct_api("USER32.dll","GetCaretBlinkTime")==Some(466)&&direct_api("KERNEL32.dll","GetCaretBlinkTime").is_none();
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(h);
    direct_prune_window_owners();ok&=DIRECT_CARETS[i].hwnd==0;
    direct_user_reset();ptr::write_bytes(p,0,8);ok
}
// General PE resources: HRSRC and HGLOBAL are opaque session handles.
// LockResource exposes only validated read-only image bytes, never a kernel pointer.
#[derive(Clone,Copy,PartialEq,Eq)]
struct DirectPeResource{module:u64,rva:usize,len:usize,loaded:bool}
const EMPTY_PE_RESOURCE:DirectPeResource=DirectPeResource{module:0,rva:0,len:0,loaded:false};
static mut DIRECT_PE_RESOURCES:[DirectPeResource;128]=[EMPTY_PE_RESOURCE;128];
const PE_RSRC_HANDLE:u64=0x56000000;
const PE_DATA_HANDLE:u64=0x56010000;
enum DirectResourceKey{Id(u16),Name([u16;128],usize)}
unsafe fn direct_resource_key(v:u64,wide:bool)->Result<DirectResourceKey,u32>{
    if v<=0xffff{return Ok(DirectResourceKey::Id(v as u16));}
    let mut text=[0u16;128];let n=direct_dialog_string(v,wide,&mut text).ok_or(998u32)?;
    if n==0{return Err(87);}
    if text[0]==35{
        let mut id=0u16;
        if n==1{return Err(87);}
        for &c in &text[1..n]{if !(48..=57).contains(&c){return Err(87);}id=id.checked_mul(10).and_then(|v|v.checked_add(c-48)).ok_or(87u32)?;}
        return Ok(DirectResourceKey::Id(id));
    }
    Ok(DirectResourceKey::Name(text,n))
}
fn direct_resource_key_entry(b:&[u8],root:usize,end:usize,dir:usize,key:&DirectResourceKey)->Option<u32>{
    if let DirectResourceKey::Id(id)=key{return resource_entry(b,root,end,dir,Some(*id));}
    let DirectResourceKey::Name(name,len)=key else{return None;};
    let at=root.checked_add(dir)?;if at.checked_add(16)?>end{return None;}
    let count=u16at(b,at+12)? as usize;
    if at.checked_add(16+count.checked_mul(8)?)?>end{return None;}
    for i in 0..count{
        let p=at+16+i*8;let n=u32at(b,p)?;if n&0x80000000==0{continue;}
        let q=root.checked_add((n&0x7fffffff)as usize)?;
        if q.checked_add(2)?>end{continue;}
        let k=u16at(b,q)? as usize;
        if k!=*len||q.checked_add(2+2*k)?>end{continue;}
        if (0..k).all(|i|u16at(b,q+2+2*i)==Some(name[i])){return u32at(b,p+4);}
    }
    None
}
fn direct_find_resource_bytes(b:&[u8],kind:&DirectResourceKey,name:&DirectResourceKey,language:Option<u16>)->Result<(usize,usize),u32>{
    let pe=u32at(b,60).ok_or(193u32)? as usize;let opt=pe.checked_add(24).ok_or(193u32)?;
    if u16at(b,opt)!=Some(0x20b)||u32at(b,opt+108).unwrap_or(0)<=2{return Err(1812);}
    let root=u32at(b,opt+128).ok_or(1812u32)? as usize;let size=u32at(b,opt+132).ok_or(1812u32)? as usize;
    let end=root.checked_add(size).ok_or(1812u32)?;if root==0||size<16||end>b.len(){return Err(1812);}
    let t=direct_resource_key_entry(b,root,end,0,kind).filter(|v|v&0x80000000!=0).ok_or(1813u32)?;
    let n=direct_resource_key_entry(b,root,end,(t&0x7fffffff)as usize,name).filter(|v|v&0x80000000!=0).ok_or(1814u32)?;
    let dir=(n&0x7fffffff)as usize;
    let l=if let Some(lang)=language.filter(|v|*v!=0){resource_entry(b,root,end,dir,Some(lang))}else{resource_entry(b,root,end,dir,None)}.filter(|v|v&0x80000000==0).ok_or(1815u32)?;
    let p=root.checked_add(l as usize).ok_or(1812u32)?;if p.checked_add(16).is_none_or(|v|v>end){return Err(1812);}
    let rva=u32at(b,p).ok_or(1812u32)? as usize;let len=u32at(b,p+4).ok_or(1812u32)? as usize;
    if rva.checked_add(len).is_none_or(|v|v>b.len()){return Err(1812);}
    Ok((rva,len))
}
unsafe fn direct_pe_resource_api(id:usize,x:u64,y:u64,z:u64,w:u64)->Result<u64,u32>{
    let module=if x==0{DIRECT_BASE}else{x};
    let table=&mut *ptr::addr_of_mut!(DIRECT_PE_RESOURCES);
    match id{
        540|541|546=>{
            let(raw,size)=if module==DIRECT_BASE{DIRECT_BACKING}else if module==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED{DIRECT_CORE_BACKING}else if module==DIRECT_SHARED_BASE&&DIRECT_SHARED_ATTACHED{DIRECT_SHARED_BACKING}else{return Err(6);};
            if raw.is_null()||size==0{return Err(6);}
            let wide=id!=541;
            let (kind,name)=if id==546{(direct_resource_key(y,wide)?,direct_resource_key(z,wide)?)}else{(direct_resource_key(z,wide)?,direct_resource_key(y,wide)?)};
            let b=core::slice::from_raw_parts(raw,size);
            let (rva,len)=direct_find_resource_bytes(b,&kind,&name,if id==546{Some(w as u16)}else{None})?;
            if len!=0&&phys(module+rva as u64,len,false).is_none(){return Err(1812);}
            if let Some(i)=table.iter().position(|r|r.module==module&&r.rva==rva&&r.len==len){return Ok(PE_RSRC_HANDLE+i as u64);}
            let i=table.iter().position(|r|r.module==0).ok_or(8u32)?;
            table[i]=DirectPeResource{module,rva,len,loaded:false};
            serial::metric("H5K: DIRECT_PE_RESOURCE_BYTES=",len as u64);
            Ok(PE_RSRC_HANDLE+i as u64)
        },
        542|544=>{
            let i=y.checked_sub(PE_RSRC_HANDLE).filter(|v|*v<128).ok_or(6u32)? as usize;
            let r=&mut table[i];if r.module!=module{return Err(6);}
            if id==544{return Ok(r.len as u64);}
            r.loaded=true;Ok(PE_DATA_HANDLE+i as u64)
        },
        543|545=>{
            let i=x.checked_sub(PE_DATA_HANDLE).filter(|v|*v<128).ok_or(6u32)? as usize;
            let r=table[i];if r.module==0||!r.loaded{return Err(6);}
            if id==545{return Ok(0);} // Win32 FreeResource is obsolete; image lifetime owns bytes.
            let v=r.module+r.rva as u64;
            if r.len!=0&&phys(v,r.len,false).is_none(){return Err(1812);}
            Ok(v)
        },
        _=>Err(87)
    }
}
unsafe fn direct_pe_resource_fixture()->bool{
    let (raw,size)=DIRECT_BACKING;if raw.is_null(){return false;}
    let b=core::slice::from_raw_parts(raw,size);
    let Some((rva,len))=image_resource(b,4,1500)else{return false;};
    let at=STACK+0x2e00;let Some(p)=phys(at,32,true)else{return false;};ptr::write_bytes(p,0,32);
    for(i,c)in "#1500".encode_utf16().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),c);}
    let Ok(h)=direct_pe_resource_api(540,0,1500,4,0)else{return false;};
    let mut ok=direct_pe_resource_api(540,DIRECT_BASE,at,4,0)==Ok(h)
        &&direct_pe_resource_api(541,0,1500,4,0)==Ok(h)
        &&direct_pe_resource_api(546,0,4,1500,0)==Ok(h)
        &&direct_pe_resource_api(544,0,h,0,0)==Ok(len as u64)
        &&direct_pe_resource_api(543,h,0,0,0)==Err(6)
        &&direct_pe_resource_api(540,0,1500,0xffff,0)==Err(1813)
        &&direct_pe_resource_api(540,0,0xffff,4,0)==Err(1814)
        &&direct_pe_resource_api(542,123,h,0,0)==Err(6);
    if let Ok(data)=direct_pe_resource_api(542,0,h,0,0){
        ok&=direct_pe_resource_api(543,data,0,0,0)==Ok(DIRECT_BASE+rva as u64)
            &&phys(DIRECT_BASE+rva as u64,len,false).is_some_and(|v|core::slice::from_raw_parts(v,len)==&b[rva..rva+len])
            &&direct_pe_resource_api(545,data,0,0,0)==Ok(0)
            &&direct_pe_resource_api(543,data,0,0,0)==Ok(DIRECT_BASE+rva as u64);
    }else{ok=false;}
    ok&=direct_api("KERNEL32.dll","FindResourceW")==Some(540)&&direct_api("USER32.dll","FindResourceW").is_none();
    DIRECT_PE_RESOURCES=[EMPTY_PE_RESOURCE;128];ptr::write_bytes(p,0,32);ok
}
unsafe fn direct_resource_id(v:u64,wide:bool)->Result<u16,u32>{
    if v>0&&v<=0xffff{return Ok(v as u16);}
    if v==0{return Err(87);}
    let mut b=[0u8;32];let n=read_ascii(v,wide,&mut b).ok_or(998u32)?;
    if n<2||b[0]!=b'#'{return Err(1814);}
    let mut id=0u16;for &c in &b[1..n]{if !c.is_ascii_digit(){return Err(1814);}id=id.checked_mul(10).and_then(|v|v.checked_add((c-b'0')as u16)).ok_or(87u32)?;}
    if id==0{Err(87)}else{Ok(id)}
}
fn direct_group_image(b:&[u8],kind:u16,id:u16,w:u32,h:u32)->Option<(u16,usize,usize,u32,u32)>{
    direct_group_image_ranked(b,kind,id,w,h,false)
}
fn direct_group_image_ranked(b:&[u8],kind:u16,id:u16,w:u32,h:u32,scale_down:bool)->Option<(u16,usize,usize,u32,u32)>{
    let(off,len)=image_resource(b,kind,id)?;
    let g=b.get(off..off.checked_add(len)?)?;
    if u16at(g,0)?!=0||u16at(g,2)?!=if kind==14{1}else{2}{return None;}
    let count=u16at(g,4)? as usize;
    if count==0||count>256||6+14*count>len{return None;}
    let mut best=None;let mut score=u64::MAX;
    for i in 0..count{
        let at=6+14*i;
        let (iw,ih)=if kind==14{(if g[at]==0{256}else{g[at]as u32},if g[at+1]==0{256}else{g[at+1]as u32})}else{(u16at(g,at)? as u32,(u16at(g,at+2)? as u32)/2)};
        if iw==0||ih==0{return None;}
        let bytes=u32at(g,at+8)? as usize;let child=u16at(g,at+12)?;
        let(data,actual)=image_resource(b,if kind==14{3}else{1},child)?;
        if bytes==0||bytes!=actual{return None;}
        let dist=iw.abs_diff(w.max(1))as u64+ih.abs_diff(h.max(1))as u64+if scale_down&&(iw<w||ih<h){65536}else{0};
        if dist<score{score=dist;best=Some((child,data,actual,iw,ih));}
    }best
}
unsafe fn direct_gui_load(module:u64,id:u16,kind:u16,w:u32,h:u32,shared:bool)->Result<u64,u32>{
    if !matches!(kind,12|14)||w>4096||h>4096{return Err(87);}
    let (child,offset,len,iw,ih)=if module==0{
        let supported=if kind==14{matches!(id,32512..=32518|32520)}else{matches!(id,32512..=32516|32640..=32646|32648..=32651|32671|32672)};
        if !supported{return Err(1814);}
        (id,0,0,32,32)
    }else{
        let(raw,size)=if module==DIRECT_BASE{DIRECT_BACKING}else if module==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED{DIRECT_CORE_BACKING}else if module==DIRECT_SHARED_BASE&&DIRECT_SHARED_ATTACHED{DIRECT_SHARED_BACKING}else{return Err(6);};
        if raw.is_null()||size==0{return Err(6);}
        let b=core::slice::from_raw_parts(raw,size);
        direct_group_image(b,kind,id,if w==0{32}else{w},if h==0{32}else{h}).ok_or(1814u32)?
    };
    // No claim of image resampling: requested non-native dimensions fail.
    if (w!=0&&w!=iw)||(h!=0&&h!=ih){return Err(50);}
    let table=&mut *ptr::addr_of_mut!(DIRECT_GUI_RESOURCES);
    if shared{if let Some(r)=table.iter().find(|r|r.handle!=0&&r.shared&&r.module==module&&r.kind==kind&&r.id==id&&r.child==child){return Ok(r.handle);}}
    let slot=table.iter_mut().find(|r|r.handle==0).ok_or(8u32)?;
    let handle=DIRECT_GUI_RESOURCE_NEXT;DIRECT_GUI_RESOURCE_NEXT=handle.checked_add(1).ok_or(8u32)?;
    *slot=DirectGuiResource{handle,module,kind,id,child,offset,len,w:iw,h:ih,shared};
    Ok(handle)
}
unsafe fn direct_gui_destroy(h:u64,kind:u16)->Result<u64,u32>{
    let table=&mut *ptr::addr_of_mut!(DIRECT_GUI_RESOURCES);
    let r=table.iter_mut().find(|r|r.handle!=0&&r.handle==h&&r.kind==kind).ok_or(6u32)?;
    if r.shared{return Ok(1);} // shared resources live until process teardown
    *r=DIRECT_EMPTY_GUI_RESOURCE;
    (&mut *ptr::addr_of_mut!(DIRECT_SCALED_ICONS)).retain(|(handle,_)|*handle!=h);Ok(1)
}
// Own resampled icon pixels independently of the PE resource mapping.
static mut DIRECT_SCALED_ICONS:alloc::vec::Vec<(u64,alloc::vec::Vec<u8>)>=alloc::vec::Vec::new();
static mut DIRECT_ICON_SCALE_CALLS:u64=0;
static mut DIRECT_ICON_SCALE_OK:u64=0;
static mut DIRECT_ICON_RESAMPLED:u64=0;
unsafe fn direct_icon_scaled(module:u64,id:u16,w:u32,h:u32)->Result<u64,u32>{
    if w==0||h==0||w>256||h>256{return Err(87);}
    if module==0{return Err(50);} // no actual system icon pixels yet
    let(raw,size)=if module==DIRECT_BASE{DIRECT_BACKING}else if module==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED{DIRECT_CORE_BACKING}else if module==DIRECT_SHARED_BASE&&DIRECT_SHARED_ATTACHED{DIRECT_SHARED_BACKING}else{return Err(6);};
    if raw.is_null()||size==0{return Err(6);}
    let b=core::slice::from_raw_parts(raw,size);
    let (child,offset,len,iw,ih)=direct_group_image_ranked(b,14,id,w,h,true).ok_or(1814u32)?;
    // Exact native size needs no decoder; retain the genuine resource.
    if iw==w&&ih==h{return direct_gui_load(module,id,14,w,h,false);}
    let source=b.get(offset..offset.checked_add(len).ok_or(13u32)?).ok_or(13u32)?;
    let pixels=crate::wincontrols::scale_icon_dib(source,iw,ih,w,h).ok_or(50u32)?;
    let table=&mut *ptr::addr_of_mut!(DIRECT_GUI_RESOURCES);
    let slot=table.iter_mut().find(|r|r.handle==0).ok_or(8u32)?;
    let owned=&mut *ptr::addr_of_mut!(DIRECT_SCALED_ICONS);
    if owned.iter().map(|(_,v)|v.len()).sum::<usize>()+pixels.len()>8*1024*1024{return Err(8);}
    owned.try_reserve(1).map_err(|_|8u32)?;
    let handle=DIRECT_GUI_RESOURCE_NEXT;DIRECT_GUI_RESOURCE_NEXT=handle.checked_add(1).ok_or(8u32)?;
    let len=pixels.len();owned.push((handle,pixels));
    *slot=DirectGuiResource{handle,module,kind:14,id,child,offset:0,len,w,h,shared:false};
    DIRECT_ICON_RESAMPLED+=1;Ok(handle)
}
unsafe fn direct_icon_scale_api(id:usize,module:u64,name:u64,x:u64,y:u64,out:u64)->u64{
    if !write64(out,0){return 0x80004003;}
    let (w,h)=if id==535{match x as u32{0=>(16,16),1=>(32,32),_=>return 0x80070057}}else{(x as u32,y as u32)};
    let result=direct_resource_id(name,true).and_then(|r|direct_icon_scaled(module,r,w,h));
    match result{Ok(icon)=>{if write64(out,icon){0}else{let _=direct_gui_destroy(icon,14);0x80004003}},Err(e)=>0x80070000u64|e as u64}
}
unsafe fn direct_icon_scale_fixture()->bool{
    let at=STACK+0x2100;
    // Two-pixel 32-bit ICO DIB with an opaque red and transparent blue.
    let mut dib=[0u8;52];dib[0]=40;dib[4]=2;dib[8]=2;dib[12]=1;dib[14]=32;
    dib[40..48].copy_from_slice(&[0,0,255,255,255,0,0,0]);dib[48]=0x40;
    let mut ok=crate::wincontrols::scale_icon_dib(&dib,2,1,1,1).is_some_and(|v|v.len()==48&&v[4]==1&&v[8]==2&&v[40..44]==[0,0,255,128])
        &&crate::wincontrols::scale_icon_dib(&dib[..43],2,1,1,1).is_none()
        &&crate::wincontrols::scale_icon_dib(&dib,2,1,0,1).is_none();
    let(raw,size)=DIRECT_BACKING;if raw.is_null(){return false;}
    let b=core::slice::from_raw_parts(raw,size);
    let Some((id,(_,_,_,w,h)))=(1..=4096u16).find_map(|id|direct_group_image_ranked(b,14,id,32,32,true).map(|v|(id,v)))else{return false;};
    ok&=direct_icon_scale_api(534,DIRECT_BASE,id as u64,w as u64,h as u64,at)==0;
    let icon=phys(at,8,false).map(|p|ptr::read_unaligned(p.cast::<u64>())).unwrap_or(0);
    ok&=icon!=0&&(&*ptr::addr_of!(DIRECT_GUI_RESOURCES)).iter().any(|r|r.handle==icon&&r.w==w&&r.h==h&&r.len>0)
        &&direct_gui_destroy(icon,14)==Ok(1);
    ok&=direct_icon_scale_api(534,DIRECT_BASE,id as u64,0,16,at)==0x80070057
        &&phys(at,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0)
        &&direct_icon_scale_api(535,DIRECT_BASE,id as u64,2,0,at)==0x80070057
        &&direct_icon_scale_api(534,DIRECT_BASE,id as u64,w as u64,h as u64,0)==0x80004003
        &&direct_api("COMCTL32.dll","#381")==Some(534)&&direct_api("COMCTL32.dll","LoadIconWithScaleDown")==Some(534)
        &&direct_api("COMCTL32.dll","#380")==Some(535)&&direct_api("USER32.dll","#381").is_none();
    // Exercise genuine resource scaling whenever a supported DIB is present.
    if let Some((id,iw,ih))=(1..=4096u16).find_map(|id|{
        let (_,off,n,iw,ih)=direct_group_image_ranked(b,14,id,32,32,true)?;
        (iw>1&&ih>1&&crate::wincontrols::scale_icon_dib(b.get(off..off.checked_add(n)?)?,iw,ih,iw/2,ih/2).is_some()).then_some((id,iw,ih))
    }){
        // Test the decoder on the vendor DIB independently of the group selector,
        // since the group may already contain an exact smaller icon.
        let (_,off,n,_,_)=direct_group_image_ranked(b,14,id,32,32,true).unwrap();
        ok&=crate::wincontrols::scale_icon_dib(&b[off..off+n],iw,ih,iw/2,ih/2).is_some();
    }
    DIRECT_ICON_RESAMPLED=0;let _=write64(at,0);ok
}
// Real resource-backed bitmap and string loading. Decode supported
// uncompressed DIBs into bounded GDI bitmap storage, never fake a handle.
unsafe fn direct_resource_module(module:u64)->Result<(u64,&'static[u8]),u32>{
    let module=if module==0{DIRECT_BASE}else{module};
    let(raw,size)=if module==DIRECT_BASE{DIRECT_BACKING}else if module==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED{DIRECT_CORE_BACKING}else if module==DIRECT_SHARED_BASE&&DIRECT_SHARED_ATTACHED{DIRECT_SHARED_BACKING}else{return Err(6);};
    if raw.is_null()||size==0{return Err(6);}
    Ok((module,core::slice::from_raw_parts(raw,size)))
}
unsafe fn direct_bitmap_from_dib(data:&[u8],width:u32,height:u32,flags:u32)->Result<u64,u32>{
    let(sw,sh)=crate::wincontrols::dib_size(data).ok_or(13u32)?;
    let(w,h)=(if width==0{sw}else{width},if height==0{sh}else{height});
    if w==0||h==0||w>4096||h>4096||w as u64*h as u64>8*1024*1024{return Err(87);}
    // LR_LOADTRANSPARENT, LR_LOADMAP3DCOLORS and LR_MONOCHROME.
    // DIBSECTION and shared handles are deliberately not claimed here.
    if flags&!0x1021!=0{return Err(50);}
    let first=crate::wincontrols::dib_pixel(data,0,0).ok_or(13u32)?;
    let handle=direct_bitmap_create(w as i32,h as i32,if flags&1!=0{1}else{32},0)?;
    let index=direct_bitmap_index(handle).ok_or(6u32)?;
    let result=(||->Result<(),u32>{
        let bitmap=&mut (*ptr::addr_of_mut!(DIRECT_BITMAPS))[index];
        for y in 0..h as usize{for x in 0..w as usize{
            let mut rgb=crate::wincontrols::dib_pixel(data,x*sw as usize/w as usize,y*sh as usize/h as usize).ok_or(13u32)?;
            if flags&0x20!=0&&rgb==first{rgb=[240,240,240];}
            if flags&0x1000!=0{rgb=match rgb{[192,192,192]=>[240,240,240],[128,128,128]=>[160,160,160],v=>v};}
            let color=rgb[0]as u32|((rgb[1]as u32)<<8)|((rgb[2]as u32)<<16);
            bitmap.pixels[y*w as usize+x]=direct_bitmap_color(bitmap.bpp,color);
        }}Ok(())
    })();
    if let Err(e)=result{let _=direct_gdi_call(271,handle,0,0);return Err(e);}Ok(handle)
}
unsafe fn direct_load_bitmap(module:u64,name:u64,wide:bool,w:u32,h:u32,flags:u32)->Result<u64,u32>{
    let(_,b)=direct_resource_module(module)?;
    let key=direct_resource_key(name,wide)?;
    let(off,len)=direct_find_resource_bytes(b,&DirectResourceKey::Id(2),&key,None)?;
    let data=b.get(off..off.checked_add(len).ok_or(13u32)?).ok_or(13u32)?;
    direct_bitmap_from_dib(data,w,h,flags)
}
unsafe fn direct_load_string(module:u64,id:u32,out:u64,capacity:i32,wide:bool)->Result<u64,u32>{
    if capacity<0||id>0xffff{return Err(87);}
    let(module,b)=direct_resource_module(module)?;
    let(off,len)=direct_find_resource_bytes(b,&DirectResourceKey::Id(6),&DirectResourceKey::Id((id/16+1)as u16),None)?;
    let data=b.get(off..off.checked_add(len).ok_or(13u32)?).ok_or(13u32)?;
    let mut cursor=0usize;
    for i in 0..16{
        let n=u16at(data,cursor).ok_or(13u32)? as usize;cursor+=2;
        let end=cursor.checked_add(n*2).ok_or(13u32)?;
        if end>data.len(){return Err(13);}
        if i==id as usize%16{
            if capacity==0{
                if !wide{return Err(87);}
                let address=module+off as u64+cursor as u64;
                if n>0&&phys(address,n*2,false).is_none(){return Err(998);}
                if !write64(out,address){return Err(998);}return Ok(n as u64);
            }
            let n=n.min(capacity as usize-1);let step=if wide{2}else{1};
            let p=phys(out,(n+1)*step,true).ok_or(998u32)?;
            for k in 0..n{
                let ch=u16at(data,cursor+k*2).ok_or(13u32)?;
                if wide{ptr::write_unaligned(p.add(k*2).cast::<u16>(),ch);}
                else{*p.add(k)=char::from_u32(ch as u32).and_then(|c|legacy_encode(1252,c)).unwrap_or(63);}
            }
            ptr::write_bytes(p.add(n*step),0,step);return Ok(n as u64);
        }cursor=end;
    }Err(13)
}
fn direct_char_case(value:u16,upper:bool)->u16{
    let Some(c)=char::from_u32(value as u32)else{return value;};
    let mapped=if upper{let mut it=c.to_uppercase();let first=it.next();if it.next().is_none(){first}else{None}}
        else{let mut it=c.to_lowercase();let first=it.next();if it.next().is_none(){first}else{None}};
    mapped.filter(|v|(*v as u32)<=0xffff).map_or(value,|v|v as u16)
}
unsafe fn direct_char_api(id:usize,x:u64)->Result<u64,u32>{
    let wide=id%2==0;
    let convert=|ch:u16|if wide{direct_char_case(ch,id>=642)}else{
        let ch=direct_char_case(legacy_decode(1252,ch as u8),id>=642);
        char::from_u32(ch as u32).and_then(|c|legacy_encode(1252,c)).unwrap_or(63)as u16
    };
    if id>=644{
        let ch=if wide{x as u16}else{legacy_decode(1252,x as u8)};
        let result=char::from_u32(ch as u32).is_some_and(|c|match id{644|645=>c.is_alphanumeric(),646|647=>c.is_alphabetic(),648|649=>c.is_lowercase(),650|651=>c.is_uppercase(),_=>false});
        return Ok(result as u64);
    }
    if x<=0xffff{return Ok(convert(x as u16)as u64);}
    let n=c_len(x,wide).ok_or(998u32)?;
    let step=if wide{2}else{1};
    if n>32767{return Err(87);}
    let p=phys(x,(n+1)*step,true).ok_or(998u32)?;
    for i in 0..n{let q=p.add(i*step);if wide{let ch=ptr::read_unaligned(q.cast::<u16>());ptr::write_unaligned(q.cast::<u16>(),convert(ch));}else{*q=convert(*q as u16)as u8;}}
    Ok(x)
}
unsafe fn direct_resource_family_api(id:usize,f:&Frame)->Result<u64,u32>{
    match id{
        636|637=>direct_load_bitmap(f.rcx,f.rdx,id==636,0,0,0),
        638|639=>direct_load_string(f.rcx,f.rdx as u32,f.r8,f.r9 as i32,id==638),
        640..=651=>direct_char_api(id,f.rcx),
        _=>Err(87)
    }
}
unsafe fn direct_resource_family_fixture()->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,128,true)else{return false;};ptr::write_bytes(p,0,128);
    let mut dib=[0u8;48];dib[0]=40;dib[4]=2;dib[8]=1;dib[12]=1;dib[14]=24;dib[40..46].copy_from_slice(&[3,2,1,6,5,4]);
    let Ok(bitmap)=direct_bitmap_from_dib(&dib,0,0,0)else{return false;};
    let mut ok=direct_bitmap_index(bitmap).is_some_and(|i|(*ptr::addr_of!(DIRECT_BITMAPS))[i].pixels==[0x030201,0x060504])
        &&direct_gdi_call(271,bitmap,0,0)==Ok(1)&&direct_bitmap_from_dib(&dib[..40],0,0,0)==Err(13);
    let(_,b)=match direct_resource_module(DIRECT_BASE){Ok(v)=>v,Err(_)=>return false,};
    if let Some(id)=(1..=4096u16).find(|&id|image_resource(b,2,id).and_then(|(o,n)|b.get(o..o+n)).and_then(crate::wincontrols::dib_size).is_some()){
        let mut f=Frame{rcx:DIRECT_BASE,rdx:id as u64,..EMPTY_THREAD_FRAME};
        for api in [636,637]{if let Ok(h)=direct_resource_family_api(api,&f){ok&=direct_gdi_call(271,h,0,0)==Ok(1);}else{ok=false;}}
        f.rdx=0;
    }
    if let Some(id)=(1..=4096u32).find(|&id|direct_find_resource_bytes(b,&DirectResourceKey::Id(6),&DirectResourceKey::Id((id/16+1)as u16),None).ok().is_some()){
        ok&=direct_load_string(DIRECT_BASE,id,at,32,true).is_ok()&&direct_load_string(DIRECT_BASE,id,at,32,false).is_ok();
    }
    for (api,ch,expected) in [(640,65,97),(641,65,97),(642,97,65),(643,97,65),(644,49,1),(645,49,1),(646,65,1),(647,49,0),(648,97,1),(649,65,0),(650,65,1),(651,97,0)]{
        ok&=direct_char_api(api,ch)==Ok(expected);
    }
    ptr::write_unaligned(p.cast::<u16>(),65);ptr::write_unaligned(p.add(2).cast::<u16>(),66);ptr::write_unaligned(p.add(4).cast::<u16>(),0);
    ok&=direct_char_api(640,at)==Ok(at)&&ptr::read_unaligned(p.cast::<u16>())==97&&ptr::read_unaligned(p.add(2).cast::<u16>())==98;
    ptr::write_bytes(p,0,128);
    ok&=direct_api("USER32.dll","LoadBitmapW")==Some(636)&&direct_api("GDI32.dll","LoadBitmapW").is_none();ok
}
unsafe fn direct_gui_resource_api(id:usize,f:&Frame)->Result<u64,u32>{
    match id{
        416..=419=>direct_gui_load(f.rcx,direct_resource_id(f.rdx,id==416||id==418)?,if id<=417{14}else{12},0,0,true),
        420|421=>{
            if f.r8 as u32==0{return direct_load_bitmap(f.rcx,f.rdx,id==420,f.r9 as u32,arg(f,40).ok_or(998u32)? as u32,arg(f,48).ok_or(998u32)? as u32);}
            let kind=match f.r8 as u32{1=>14,2=>12,_=>return Err(50)};
            let h=arg(f,40).ok_or(998u32)? as u32;let flags=arg(f,48).ok_or(998u32)? as u32;
            if flags&!0x8040!=0{return Err(50);} // LR_SHARED, LR_DEFAULTSIZE only
            let mut w=f.r9 as u32;let mut h=h;
            if flags&0x40!=0{if w==0{w=32;}if h==0{h=32;}}
            direct_gui_load(f.rcx,direct_resource_id(f.rdx,id==420)?,kind,w,h,flags&0x8000!=0||f.rcx==0)
        },
        422|423=>direct_gui_destroy(f.rcx,if id==422{14}else{12}),
        _=>Err(87)
    }
}
unsafe fn direct_gui_resource_fixture()->bool{
    let Ok(icon)=direct_gui_load(0,32512,14,0,0,true)else{return false;};
    let Ok(cursor)=direct_gui_load(0,32512,12,0,0,true)else{return false;};
    let mut ok=icon!=cursor&&direct_gui_load(0,32512,14,0,0,true)==Ok(icon)
        &&direct_gui_destroy(icon,12)==Err(6)&&direct_gui_destroy(icon,14)==Ok(1)
        &&direct_gui_load(0,32512,14,0,0,true)==Ok(icon)&&direct_gui_load(0,1,14,0,0,true)==Err(1814);
    let(raw,size)=DIRECT_BACKING;
    if raw.is_null(){return false;}
    let b=core::slice::from_raw_parts(raw,size);
    // Find an actual numeric RT_GROUP_ICON in the mapped vendor PE.
    let first=(1..=4096u16).find(|&i|direct_group_image(b,14,i,32,32).is_some());
    let Some(id)=first else{return false;};
    let Ok(h)=direct_gui_load(DIRECT_BASE,id,14,0,0,false)else{return false;};
    let row=(&*ptr::addr_of!(DIRECT_GUI_RESOURCES)).iter().find(|r|r.handle==h).copied();
    ok&=row.is_some_and(|r|r.len>0&&r.offset>0&&r.w>0&&r.h>0&&r.module==DIRECT_BASE)
        &&direct_gui_destroy(h,14)==Ok(1)&&direct_gui_destroy(h,14)==Err(6)
        &&direct_api("USER32.dll","LoadIconW")==Some(416)&&direct_api("KERNEL32.dll","LoadIconW").is_none();
    DIRECT_GUI_RESOURCES=[DIRECT_EMPTY_GUI_RESOURCE;128];ok
}
// Separate native menu namespace; shares the checked resource parser and
// tree model with the earlier desktop runtime, not its live objects.
static mut DIRECT_MENUS:crate::winmenu::Menus=crate::winmenu::Menus::with_base(0x54000000);
static mut DIRECT_CLASS_MENU_IDS:[u16;crate::winwindow::CLASS_LIMIT]=[0;crate::winwindow::CLASS_LIMIT];
static mut DIRECT_MENU_CALLS:u64=0;
static mut DIRECT_MENU_LOADS:u64=0;
unsafe fn direct_menu_load(module:u64,id:u16)->Result<u64,u32>{
    let(raw,size)=if module==DIRECT_BASE||module==0{DIRECT_BACKING}else if module==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED{DIRECT_CORE_BACKING}else if module==DIRECT_SHARED_BASE&&DIRECT_SHARED_ATTACHED{DIRECT_SHARED_BACKING}else{return Err(6);};
    if raw.is_null()||size==0{return Err(6);}
    let b=core::slice::from_raw_parts(raw,size);
    serial::metric("H5K: DIRECT_MENU_RESOURCE_REQUEST=",id as u64);
    let(off,len)=image_resource(b,4,id).ok_or(1814u32)?;
    let data=b.get(off..off.checked_add(len).ok_or(13u32)?).ok_or(13u32)?;
    serial::metric("H5K: DIRECT_MENU_RESOURCE_LENGTH=",len as u64);
    serial::metric("H5K: DIRECT_MENU_RESOURCE_VERSION=",u16at(data,0).unwrap_or(0xffff)as u64);
    let m=&mut *ptr::addr_of_mut!(DIRECT_MENUS);
    let h=match m.load(data){Some(h)=>h,None=>{serial::line("H5K: DIRECT_MENU_RESOURCE_PARSE_FAILED");return Err(13);}};
    DIRECT_MENU_LOADS+=1;serial::metric("H5K: DIRECT_MENU_RESOURCE_ID=",id as u64);
    serial::metric("H5K: DIRECT_MENU_RESOURCE_ITEMS=",m.count(h).unwrap_or(0)as u64);Ok(h)
}
unsafe fn direct_menu_in_use(menu:u64,except:u64)->bool{
    let desk=&*ptr::addr_of!(DIRECT_DESKTOP);
    (0..crate::winwindow::WINDOW_LIMIT).filter_map(|i|desk.handle_at(i)).any(|h|h!=except&&desk.menu(h)==Some(menu))
}
unsafe fn direct_menu_set(h:u64,menu:u64)->Result<u64,u32>{
    if (&*ptr::addr_of!(DIRECT_DESKTOP)).rect(h).is_none(){return Err(1400);}
    let m=&*ptr::addr_of!(DIRECT_MENUS);
    if menu!=0&&(!m.valid(menu)||m.attached(menu)||direct_menu_in_use(menu,h)){return Err(1401);}
    if !(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).set_menu(h,menu){return Err(1400);}Ok(1)
}
unsafe fn direct_menu_api(id:usize,f:&Frame)->Result<u64,u32>{
    use crate::winmenu::{Item,EMPTY,LABEL};
    let x=f.rcx;let y=f.rdx;let z=f.r8;let w=f.r9;
    match id{
        442=>{let h=(&*ptr::addr_of!(DIRECT_DESKTOP)).menu(x).ok_or(1400u32)?;return Ok(h);},
        443=>return direct_menu_set(x,y),
        451|452=>return direct_menu_load(x,direct_resource_id(y,id==451)?),
        _=>{}
    }
    let m=&mut *ptr::addr_of_mut!(DIRECT_MENUS);
    if matches!(id,448|449){return m.create().ok_or(8);}
    if id==453{return Ok(m.valid(x)as u64);}
    if !m.valid(x){return Err(1401);}
    match id{
        444=>Ok(m.get(x,y as u32,true).map_or(0,|i|i.sub)),
        445=>Ok(m.count(x).unwrap_or(0)as u64),
        446=>Ok(m.get(x,y as u32,true).filter(|i|i.sub==0).map_or(u32::MAX as u64,|i|i.id as u64)),
        447=>{let i=m.get(x,y as u32,z as u32&0x400!=0).ok_or(1456u32)?;Ok((i.typ|i.state|if i.sub!=0{0x10|((m.count(i.sub).unwrap_or(0)as u32)<<8)}else{0})as u64)},
        450=>{if direct_menu_in_use(x,0)||!m.destroy(x){Err(1401)}else{Ok(1)}},
        454|455=>{
            let flags=y as u32;
            if flags&!0x4b7b!=0||flags&0x104!=0{return Err(50);}
            let popup=flags&0x10!=0;let mut i=Item{typ:flags&0x4b60,state:flags&0x0b,id:if popup{0}else{z as u32},sub:if popup{z}else{0},..EMPTY};
            if popup&&direct_menu_in_use(z,0){return Err(1401);}
            if flags&0x800==0{
                if w==0{return Err(87);}
                let wide=id==454;let step=if wide{2}else{1};
                let n=c_len(w,wide).ok_or(998u32)?;if n>=LABEL{return Err(206);}
                for j in 0..n{let p=phys(w+(j*step)as u64,step,false).ok_or(998u32)?;i.text[j]=if wide{ptr::read_unaligned(p.cast::<u16>())}else{legacy_decode(1252,*p)};}i.len=n;
            }
            if m.insert(x,u32::MAX,true,i){Ok(1)}else{Err(1456)}
        },
        456|457=>{if z as u32&!0x400!=0{return Err(87);}if m.remove(x,y as u32,z as u32&0x400!=0,id==457){Ok(1)}else{Err(1456)}},
        458|459=>{
            let flags=z as u32;let mask=if id==458{8}else{3};if flags&!(0x400|mask)!=0{return Err(87);}
            let pos=flags&0x400!=0;let mut i=m.get(x,y as u32,pos).ok_or(1456u32)?;
            let prev=i.state&mask;i.state=(i.state&!mask)|(flags&mask);
            if m.set(x,y as u32,pos,i){Ok(prev as u64)}else{Err(1456)}
        },
        460|461=>{
            let flags=arg(f,40).ok_or(998u32)? as u32;if flags&!0x400!=0{return Err(87);}
            let i=m.get(x,y as u32,flags&0x400!=0).ok_or(1456u32)?;
            let cap=w as i32;if cap<0{return Err(87);}if z==0||cap==0{return Ok(i.len as u64);}
            let n=i.len.min(cap as usize-1);let wide=id==460;let step=if wide{2}else{1};
            let p=phys(z,(n+1)*step,true).ok_or(998u32)?;
            for j in 0..n{if wide{ptr::write_unaligned(p.add(j*2).cast::<u16>(),i.text[j]);}else{*p.add(j)=char::from_u32(i.text[j]as u32).and_then(|c|legacy_encode(1252,c)).unwrap_or(b'?');}}
            if wide{ptr::write_unaligned(p.add(n*2).cast::<u16>(),0);}else{*p.add(n)=0;}Ok(n as u64)
        },
        _=>Err(87)
    }
}
// Extended menu metadata uses the actual bitmap handles and bounded strings.
// Menu presentation and owner-draw rendering are not implied.
unsafe fn direct_menu_bitmap_valid(h:u64)->bool{
    h==0||h==BITMAP_BASE||direct_bitmap_index(h).is_some()
}
unsafe fn direct_menu_item_api(id:usize,f:&Frame)->Result<u64,u32>{
    use crate::winmenu::LABEL;
    let (h,key,z,w)=(f.rcx,f.rdx as u32,f.r8,f.r9);
    let m=&mut *ptr::addr_of_mut!(DIRECT_MENUS);
    if !m.valid(h){return Err(1401);}
    let by_pos=if id==591{if z as u32&!0x400!=0{return Err(87);}z&0x400!=0}else{z!=0};
    let insert=matches!(id,600|601);
    let (menu,pos)=if insert&&by_pos{(h,key)}else{m.locate(h,key,by_pos).ok_or(1456u32)?};
    let mut v=if insert{crate::winmenu::EMPTY}else{m.get(menu,pos,true).ok_or(1456u32)?};
    if id==591{
        let checked=arg(f,40).ok_or(998u32)?;
        if !direct_menu_bitmap_valid(w)||!direct_menu_bitmap_valid(checked){return Err(6);}
        v.unchecked_bitmap=w;v.checked_bitmap=checked;
        return if m.set(menu,pos,true,v){Ok(1)}else{Err(1456)};
    }
    let get=matches!(id,592|593);let wide=matches!(id,592|594|600);
    let p=phys(w,4,false).ok_or(998u32)?;
    let size=ptr::read_unaligned(p.cast::<u32>())as usize;
    if size!=72&&size!=80{return Err(87);}
    let p=phys(w,size,get).ok_or(998u32)?;
    let rd32=|i:usize|ptr::read_unaligned(p.add(i).cast::<u32>());
    let rd64=|i:usize|ptr::read_unaligned(p.add(i).cast::<u64>());
    let mask=rd32(4);
    // MIIM_TYPE is legacy; support modern string/ftype masks explicitly.
    if mask&!0x1ef!=0||(mask&0x80!=0&&size!=80){return Err(50);}
    let text=rd64(56);let cap=rd32(64)as usize;let step=if wide{2}else{1};
    if get{
        if mask&0x40!=0{
            let n=if text==0||cap==0{v.len}else{v.len.min(cap-1)};
            if text!=0&&cap!=0{
                let q=phys(text,(n+1)*step,true).ok_or(998u32)?;
                for i in 0..n{if wide{ptr::write_unaligned(q.add(i*2).cast::<u16>(),v.text[i]);}
                    else{*q.add(i)=char::from_u32(v.text[i]as u32).and_then(|ch|legacy_encode(1252,ch)).unwrap_or(b'?');}}
                ptr::write_bytes(q.add(n*step),0,step);
            }
            ptr::write_unaligned(p.add(64).cast::<u32>(),n as u32);
        }
        for (bit,off,val) in [(0x100,8,v.typ),(1,12,v.state),(2,16,v.id)]{
            if mask&bit!=0{ptr::write_unaligned(p.add(off).cast::<u32>(),val);}
        }
        for (bit,off,val) in [(4,24,v.sub),(8,32,v.checked_bitmap),(8,40,v.unchecked_bitmap),(0x20,48,v.data),(0x80,72,v.bitmap)]{
            if mask&bit!=0{ptr::write_unaligned(p.add(off).cast::<u64>(),val);}
        }
        return Ok(1);
    }
    if mask&0x100!=0{v.typ=rd32(8);}
    if mask&1!=0{v.state=rd32(12);}
    if mask&2!=0{v.id=rd32(16);}
    if mask&4!=0{v.sub=rd64(24);if v.sub!=0&&direct_menu_in_use(v.sub,0){return Err(1401);}}
    if mask&8!=0{
        v.checked_bitmap=rd64(32);v.unchecked_bitmap=rd64(40);
        if !direct_menu_bitmap_valid(v.checked_bitmap)||!direct_menu_bitmap_valid(v.unchecked_bitmap){return Err(6);}
    }
    if mask&0x20!=0{v.data=rd64(48);}
    if mask&0x80!=0{
        v.bitmap=rd64(72);
        if !direct_menu_bitmap_valid(v.bitmap)&&!matches!(v.bitmap,1|2|3|5|6|7|8|9|10|11|u64::MAX){return Err(6);}
    }
    if mask&0x40!=0{
        let n=if text==0{0}else{c_len(text,wide).ok_or(998u32)?};
        if n>=LABEL{return Err(122);}
        v.text=[0;LABEL];v.len=n;
        for i in 0..n{let q=phys(text+(i*step)as u64,step,false).ok_or(998u32)?;
            v.text[i]=if wide{ptr::read_unaligned(q.cast::<u16>())}else{legacy_decode(1252,*q)};}
    }
    let ok=if insert{m.insert(menu,pos,true,v)}else{m.set(menu,pos,true,v)};
    if ok{Ok(1)}else{Err(87)}
}
// Legacy menu mutation supports string, separator and popup items.
// Bitmap and owner-draw mutation are rejected rather than simulated.
unsafe fn direct_menu_mutate_api(id:usize,f:&Frame)->Result<u64,u32>{
    use crate::winmenu::{Item,EMPTY,LABEL};
    let (h,key,flags,value)=(f.rcx,f.rdx as u32,f.r8 as u32,f.r9);
    let data=arg(f,40).ok_or(998u32)?;
    if flags&!0x4f7f!=0{return Err(50);}
    let by_pos=flags&0x400!=0;let insert=matches!(id,596|597);
    let m=&mut *ptr::addr_of_mut!(DIRECT_MENUS);
    if !m.valid(h){return Err(1401);}
    let (menu,pos)=if insert&&(by_pos||key==u32::MAX){(h,key)}else{m.locate(h,key,by_pos).ok_or(1456u32)?};
    let popup=flags&0x10!=0;let bitmap=flags&4!=0;let owner=flags&0x100!=0;let separator=flags&0x800!=0;
    if (bitmap as u8+owner as u8+separator as u8)>1{return Err(87);}
    // The shared menu store models owner-data and bitmap metadata separately.
    // The legacy type bits are retained only where the shared model permits them.
    if bitmap||owner{return Err(50);}
    let mut v=Item{typ:flags&0x4b60,state:flags&0x0b,id:if popup{0}else{value as u32},sub:if popup{value}else{0},..EMPTY};
    if popup&&direct_menu_in_use(value,0){return Err(1401);}
    if !separator&&data!=0{
        let wide=matches!(id,596|598);let step=if wide{2}else{1};
        let n=c_len(data,wide).ok_or(998u32)?;if n>=LABEL{return Err(122);}
        for i in 0..n{let q=phys(data+(i*step)as u64,step,false).ok_or(998u32)?;
            v.text[i]=if wide{ptr::read_unaligned(q.cast::<u16>())}else{legacy_decode(1252,*q)};}
        v.len=n;
    }
    if insert{if m.insert(menu,pos,true,v){Ok(1)}else{Err(1456)}}
    else{
        let old=m.get(menu,pos,true).ok_or(1456u32)?;
        if !m.set(menu,pos,true,v){return Err(1456);}
        if old.sub!=0&&old.sub!=v.sub{m.destroy(old.sub);}
        Ok(1)
    }
}
// DrawMenuBar delivers a non-client paint notification to the real guest
// window procedure. The native compositor is not yet connected.
unsafe fn direct_menu_redraw(f:&mut Frame)->Result<(),u32>{
    let h=f.rcx;
    let menu=(&*ptr::addr_of!(DIRECT_DESKTOP)).menu(h).ok_or(1400u32)?;
    if menu!=0&&!(&*ptr::addr_of!(DIRECT_MENUS)).valid(menu){return Err(1401);}
    if direct_window_owner(h)!=Some(DIRECT_THREAD_CURRENT){return Err(50);}
    direct_message_callback(f,DirectMessage{hwnd:h,id:0x85,wparam:1,lparam:0},602)
}
unsafe fn direct_menu_default_api(id:usize,f:&Frame)->Result<u64,u32>{
    let m=&mut *ptr::addr_of_mut!(DIRECT_MENUS);
    if !m.valid(f.rcx){return Err(1401);}
    match id{
        603=>{if f.r8&!3!=0{return Err(87);}Ok(m.default_item(f.rcx,f.rdx!=0,f.r8 as u32,0).unwrap_or(u32::MAX)as u64)},
        604=>{if m.set_default(f.rcx,f.rdx as u32,f.r8!=0){Ok(1)}else{Err(1456)}},
        _=>Err(87)
    }
}
// One installed en-US keyboard layout, matching the runtime locale.
// No host input, IME, or additional keyboard layout is advertised.
const DIRECT_HKL:u64=0x04090409;
static mut DIRECT_KEY_STATE:[[u8;256];DIRECT_THREAD_LIMIT]=[[0;256];DIRECT_THREAD_LIMIT];
// US set-1 make codes; extended keys preserve the E0 prefix.
const DIRECT_KEY_MAP:&[(u8,u16)]=&[
    (0x1b,0x01),(0x31,0x02),(0x32,0x03),(0x33,0x04),(0x34,0x05),(0x35,0x06),(0x36,0x07),(0x37,0x08),(0x38,0x09),(0x39,0x0a),(0x30,0x0b),
    (0xbd,0x0c),(0xbb,0x0d),(0x08,0x0e),(0x09,0x0f),
    (0x51,0x10),(0x57,0x11),(0x45,0x12),(0x52,0x13),(0x54,0x14),(0x59,0x15),(0x55,0x16),(0x49,0x17),(0x4f,0x18),(0x50,0x19),(0xdb,0x1a),(0xdd,0x1b),(0x0d,0x1c),(0xa2,0x1d),
    (0x41,0x1e),(0x53,0x1f),(0x44,0x20),(0x46,0x21),(0x47,0x22),(0x48,0x23),(0x4a,0x24),(0x4b,0x25),(0x4c,0x26),(0xba,0x27),(0xde,0x28),(0xc0,0x29),(0xa0,0x2a),(0xdc,0x2b),
    (0x5a,0x2c),(0x58,0x2d),(0x43,0x2e),(0x56,0x2f),(0x42,0x30),(0x4e,0x31),(0x4d,0x32),(0xbc,0x33),(0xbe,0x34),(0xbf,0x35),(0xa1,0x36),(0x6a,0x37),(0xa4,0x38),(0x20,0x39),(0x14,0x3a),
    (0x70,0x3b),(0x71,0x3c),(0x72,0x3d),(0x73,0x3e),(0x74,0x3f),(0x75,0x40),(0x76,0x41),(0x77,0x42),(0x78,0x43),(0x79,0x44),(0x90,0x45),(0x91,0x46),
    (0x67,0x47),(0x68,0x48),(0x69,0x49),(0x6d,0x4a),(0x64,0x4b),(0x65,0x4c),(0x66,0x4d),(0x6b,0x4e),(0x61,0x4f),(0x62,0x50),(0x63,0x51),(0x60,0x52),(0x6e,0x53),(0x7a,0x57),(0x7b,0x58),
    (0xa3,0xe01d),(0xa5,0xe038),(0x6f,0xe035),(0x2c,0xe037),(0x24,0xe047),(0x26,0xe048),(0x21,0xe049),(0x25,0xe04b),(0x27,0xe04d),(0x23,0xe04f),(0x28,0xe050),(0x22,0xe051),(0x2d,0xe052),(0x2e,0xe053),(0x5b,0xe05b),(0x5c,0xe05c),(0x5d,0xe05d)
];
const DIRECT_KEY_CHARS:&[(u8,u8,u8)]=&[
    (48,48,41),
    (49,49,33),
    (50,50,64),
    (51,51,35),
    (52,52,36),
    (53,53,37),
    (54,54,94),
    (55,55,38),
    (56,56,42),
    (57,57,40),
    (186,59,58),
    (187,61,43),
    (188,44,60),
    (189,45,95),
    (190,46,62),
    (191,47,63),
    (192,96,126),
    (219,91,123),
    (220,92,124),
    (221,93,125),
    (222,39,34),
    (32,32,32),
    (9,9,9),
    (13,13,13),
    (8,8,8),
    (27,27,27),
];
fn direct_key_scan(ch:u16)->u64{
    if (65..=90).contains(&ch){return (ch|0x100)as u64;}
    if (97..=122).contains(&ch){return (ch-32)as u64;}
    for &(vk,base,shift) in DIRECT_KEY_CHARS{
        if ch==base as u16{return vk as u64;}
        if ch==shift as u16{return (vk as u64)|0x100;}
    }
    if (1..=26).contains(&ch){return (ch as u64+64)|0x200;}
    0xffff
}
fn direct_key_map(code:u32,kind:u32)->Result<u64,u32>{
    match kind{
        0|4=>{
            let vk=match code{0x10=>0xa0,0x11=>0xa2,0x12=>0xa4,_=>code};
            let scan=DIRECT_KEY_MAP.iter().find(|v|v.0 as u32==vk).map_or(0,|v|v.1);
            Ok(if kind==0{(scan&0xff)as u64}else{scan as u64})
        },
        1|3=>{
            if code>0xffff{return Ok(0);}
            let vk=DIRECT_KEY_MAP.iter().find(|v|v.1==code as u16).map_or(0,|v|v.0);
            Ok(if kind==1{(match vk{0xa0|0xa1=>0x10,0xa2|0xa3=>0x11,0xa4|0xa5=>0x12,_=>vk})as u64}else{vk as u64})
        },
        2=>{
            if (0x41..=0x5a).contains(&code){return Ok(code as u64);}
            if (0x60..=0x69).contains(&code){return Ok((code-0x60+0x30)as u64);}
            if let Some(v)=DIRECT_KEY_CHARS.iter().find(|v|v.0 as u32==code){return Ok(v.1 as u64);}
            Ok(match code{0x6a=>42,0x6b=>43,0x6d=>45,0x6e=>46,0x6f=>47,_=>0})
        },
        _=>Err(87)
    }
}
unsafe fn direct_keyboard_api(id:usize,f:&Frame)->Result<u64,u32>{
    let (x,y,z)=(f.rcx,f.rdx,f.r8);
    match id{
        605=>{
            let tid=x as u32;
            if tid!=0&&(tid as usize>DIRECT_THREAD_LIMIT||DIRECT_THREADS[(tid-1)as usize].state==THREAD_FREE){return Err(1444);}
            Ok(DIRECT_HKL)
        },
        606=>{
            if (x as i32)<0{return Err(87);}
            if x as u32==0{return Ok(1);}
            let p=phys(y,8,true).ok_or(998u32)?;ptr::write_unaligned(p.cast::<u64>(),DIRECT_HKL);Ok(1)
        },
        607|608=>{
            let wide=id==607;let step=if wide{2}else{1};
            let p=phys(x,9*step,true).ok_or(998u32)?;
            for (i,&ch) in b"00000409\0".iter().enumerate(){if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),ch as u16);}else{*p.add(i)=ch;}}Ok(1)
        },
        609..=612=>{
            if id>=611&&z!=0&&z!=DIRECT_HKL{return Err(50);}
            direct_key_map(x as u32,y as u32)
        },
        613..=616=>{
            if id>=615&&y!=0&&y!=DIRECT_HKL{return Err(50);}
            let ch=if id==614||id==616{legacy_decode(1252,x as u8)}else{x as u16};
            Ok(direct_key_scan(ch))
        },
        617=>{
            if x>255{return Err(87);}
            let state=(*ptr::addr_of!(DIRECT_KEY_STATE))[DIRECT_THREAD_CURRENT][x as usize];
            Ok((((state as u16&0x80)<<8)|(state as u16&1))as u64)
        },
        618|619=>{
            let p=phys(x,256,id==618).ok_or(998u32)?;
            let state=ptr::addr_of_mut!(DIRECT_KEY_STATE).cast::<u8>().add(DIRECT_THREAD_CURRENT*256);
            if id==618{ptr::copy_nonoverlapping(state,p,256);}
            else{for i in 0..256{*state.add(i)=*p.add(i)&0x81;}}Ok(1)
        },
        _=>Err(87)
    }
}
unsafe fn direct_keyboard_fixture()->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,256,true)else{return false;};
    ptr::write_bytes(p,0,256);
    let mut f=Frame{..EMPTY_THREAD_FRAME};
    let mut ok=direct_keyboard_api(605,&f)==Ok(DIRECT_HKL)&&direct_keyboard_api(606,&f)==Ok(1);
    f.rcx=1;f.rdx=at;ok&=direct_keyboard_api(606,&f)==Ok(1)&&ptr::read_unaligned(p.cast::<u64>())==DIRECT_HKL;
    f.rcx=at;ok&=direct_keyboard_api(607,&f)==Ok(1)&&ptr::read_unaligned(p.add(14).cast::<u16>())==57;
    ok&=direct_keyboard_api(608,&f)==Ok(1)&&core::slice::from_raw_parts(p,9)==b"00000409\0";
    f.rcx=0x41;f.rdx=0;ok&=direct_keyboard_api(609,&f)==Ok(0x1e);
    f.rcx=0x1e;f.rdx=1;ok&=direct_keyboard_api(610,&f)==Ok(0x41);
    f.rcx=0xa3;f.rdx=4;f.r8=DIRECT_HKL;ok&=direct_keyboard_api(611,&f)==Ok(0xe01d);
    f.rcx=0xe01d;f.rdx=3;ok&=direct_keyboard_api(612,&f)==Ok(0xa3);
    f.rcx=65;ok&=direct_keyboard_api(613,&f)==Ok(0x141);
    f.rcx=97;ok&=direct_keyboard_api(614,&f)==Ok(0x41);
    f.rcx=33;f.rdx=DIRECT_HKL;ok&=direct_keyboard_api(615,&f)==Ok(0x131);
    f.rcx=0xff;ok&=direct_keyboard_api(616,&f)==Ok(0xffff);
    ok&=direct_key_scan(36)==0x134&&direct_key_scan(37)==0x135&&direct_key_scan(94)==0x136;
    ok&=direct_key_scan(92)==0xdc&&direct_key_scan(39)==0xde&&direct_key_scan(96)==0xc0;
    ptr::write_bytes(p,0,256);*p.add(65)=0x81;
    f.rcx=at;ok&=direct_keyboard_api(619,&f)==Ok(1);
    f.rcx=65;ok&=direct_keyboard_api(617,&f)==Ok(0x8001);
    ptr::write_bytes(p,0,256);f.rcx=at;ok&=direct_keyboard_api(618,&f)==Ok(1)&&*p.add(65)==0x81;
    ptr::write_bytes(p,0,256);ok&=direct_keyboard_api(619,&f)==Ok(1);
    f.rcx=0;ok&=direct_keyboard_api(618,&f)==Err(998);
    ok&=direct_api("USER32.dll","GetKeyboardLayout")==Some(605)&&direct_api("GDI32.dll","GetKeyboardLayout").is_none();
    ok
}
// Bounded accelerator tables, preserving Win64 ACCEL (6-byte) records.
// Resource loading supports integer RT_ACCELERATOR identifiers; translation
// handles key/character messages with the existing thread-local key state.
#[derive(Clone,Copy)]struct DirectAccel{flags:u8,key:u16,cmd:u16}
struct DirectAccelTable{handle:u64,entries:alloc::vec::Vec<DirectAccel>}
static mut DIRECT_ACCEL:alloc::vec::Vec<DirectAccelTable>=alloc::vec::Vec::new();
static mut DIRECT_ACCEL_NEXT:u64=1;
unsafe fn direct_accel_store(entries:alloc::vec::Vec<DirectAccel>)->Result<u64,u32>{
    if entries.is_empty()||entries.len()>4096{return Err(87);}
    let t=&mut *ptr::addr_of_mut!(DIRECT_ACCEL);
    if t.len()>=64{return Err(8);}
    t.try_reserve(1).map_err(|_|8u32)?;
    let handle=0x5e000000u64.checked_add(DIRECT_ACCEL_NEXT).ok_or(8u32)?;
    DIRECT_ACCEL_NEXT=DIRECT_ACCEL_NEXT.checked_add(1).ok_or(8u32)?;
    t.push(DirectAccelTable{handle,entries});Ok(handle)
}
unsafe fn direct_accel_create(at:u64,count:u64,wide:bool)->Result<u64,u32>{
    if count==0||count>4096{return Err(87);}
    let p=phys(at,count as usize*6,false).ok_or(998u32)?;
    let mut entries=alloc::vec::Vec::new();entries.try_reserve_exact(count as usize).map_err(|_|8u32)?;
    for i in 0..count as usize{
        let q=p.add(i*6);let flags=*q;
        if flags&!0x1f!=0{return Err(87);}
        let mut key=ptr::read_unaligned(q.add(2).cast::<u16>());
        if !wide&&flags&1==0{if key>255{return Err(50);}key=legacy_decode(1252,key as u8);}
        entries.push(DirectAccel{flags,key,cmd:ptr::read_unaligned(q.add(4).cast::<u16>())});
    }
    direct_accel_store(entries)
}
unsafe fn direct_accel_load(module:u64,name:u64,wide:bool)->Result<u64,u32>{
    let id=direct_resource_id(name,wide)?;
    let(raw,size)=if module==DIRECT_BASE||module==0{DIRECT_BACKING}else if module==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED{DIRECT_CORE_BACKING}else if module==DIRECT_SHARED_BASE&&DIRECT_SHARED_ATTACHED{DIRECT_SHARED_BACKING}else{return Err(6);};
    if raw.is_null()||size==0{return Err(6);}
    let b=core::slice::from_raw_parts(raw,size);
    let(off,len)=image_resource(b,9,id).ok_or(1814u32)?;
    if len==0||len%8!=0||len/8>4096{return Err(13);}
    let data=b.get(off..off.checked_add(len).ok_or(13u32)?).ok_or(13u32)?;
    let mut entries=alloc::vec::Vec::new();entries.try_reserve_exact(len/8).map_err(|_|8u32)?;
    for (i,q) in data.chunks_exact(8).enumerate(){
        let flags=u16::from_le_bytes([q[0],q[1]]);
        if flags&!0x9f!=0||(flags&0x80!=0)!=(i+1==len/8){return Err(13);}
        entries.push(DirectAccel{flags:(flags&0x1f)as u8,key:u16::from_le_bytes([q[2],q[3]]),cmd:u16::from_le_bytes([q[4],q[5]])});
    }
    direct_accel_store(entries)
}
unsafe fn direct_accel_api(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z)=(f.rcx,f.rdx,f.r8);
    if matches!(id,620|621){return direct_accel_create(x,y,id==620);}
    if matches!(id,625|626){return direct_accel_load(x,y,id==625);}
    let t=&mut *ptr::addr_of_mut!(DIRECT_ACCEL);
    let index=t.iter().position(|v|v.handle==x).ok_or(6u32)?;
    if id==624{t.remove(index);return Ok(1);}
    if !matches!(id,622|623){return Err(87);}
    let entries=&t[index].entries;
    if y==0{return Ok(entries.len()as u64);}
    if (z as i32)<0{return Err(87);}
    let n=(z as usize).min(entries.len());
    if n==0{return Ok(0);}
    let p=phys(y,n*6,true).ok_or(998u32)?;
    for (i,v) in entries[..n].iter().enumerate(){
        let q=p.add(i*6);let key=if id==623&&v.flags&1==0{char::from_u32(v.key as u32).and_then(|c|legacy_encode(1252,c)).unwrap_or(b'?')as u16}else{v.key};
        ptr::write_bytes(q,0,6);*q=v.flags;
        ptr::write_unaligned(q.add(2).cast::<u16>(),key);
        ptr::write_unaligned(q.add(4).cast::<u16>(),v.cmd);
    }Ok(n as u64)
}
unsafe fn direct_accel_translate(id:usize,f:&mut Frame)->Result<Option<u64>,u32>{
    let (h,table,at)=(f.rcx,f.rdx,f.r8);
    if direct_window_owner(h)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}
    let msg=direct_message_read(at)?;
    let entries=&(&*ptr::addr_of!(DIRECT_ACCEL)).iter().find(|v|v.handle==table).ok_or(6u32)?.entries;
    let state=&(*ptr::addr_of!(DIRECT_KEY_STATE))[DIRECT_THREAD_CURRENT];
    let down=|k:usize|state[k]&0x80!=0;
    let mods=(if down(0x10)||down(0xa0)||down(0xa1){4}else{0})|(if down(0x11)||down(0xa2)||down(0xa3){8}else{0})|(if down(0x12)||down(0xa4)||down(0xa5)||msg.lparam&(1<<29)!=0{16}else{0});
    let key=if id==628&&matches!(msg.id,0x102|0x106){legacy_decode(1252,msg.wparam as u8)}else{msg.wparam as u16};
    let Some(a)=entries.iter().copied().find(|a|a.key==key&&
        if a.flags&1!=0{matches!(msg.id,0x100|0x104)&&a.flags&0x1c==mods}
        else{matches!(msg.id,0x102|0x106)&&a.flags&16==mods&16})else{return Ok(Some(0));};
    // A disabled matching menu command consumes the accelerator without sending
    // WM_COMMAND. Menu-init notifications and system-menu dispatch are pending.
    let d=&*ptr::addr_of!(DIRECT_DESKTOP);
    let menu=d.menu(h).unwrap_or(0);
    let m=&*ptr::addr_of!(DIRECT_MENUS);
    if let Some((mh,pos))=m.locate(menu,a.cmd as u32,false){
        if m.get(mh,pos,true).is_some_and(|v|v.state&3!=0){return Ok(Some(1));}
    }
    direct_message_callback(f,DirectMessage{hwnd:h,id:0x111,wparam:0x10000|a.cmd as u64,lparam:0},id)?;
    Ok(None)
}
unsafe fn direct_accel_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,128,true)else{return false;};
    ptr::write_bytes(p,0,128);
    *p=9;ptr::write_unaligned(p.add(2).cast::<u16>(),65);ptr::write_unaligned(p.add(4).cast::<u16>(),42);
    *p.add(6)=0;ptr::write_unaligned(p.add(8).cast::<u16>(),98);ptr::write_unaligned(p.add(10).cast::<u16>(),43);
    let mut f=Frame{rcx:at,rdx:2,..EMPTY_THREAD_FRAME};
    let Ok(table)=direct_accel_api(620,&f)else{return false;};
    let Ok(other)=direct_accel_api(621,&f)else{return false;};
    f.rcx=table;f.rdx=0;
    let mut ok=direct_accel_api(622,&f)==Ok(2);
    f.rdx=at+16;f.r8=2;
    ok&=direct_accel_api(623,&f)==Ok(2)&&*p.add(16)==9&&ptr::read_unaligned(p.add(20).cast::<u16>())==42;
    ok&=direct_accel_api(622,&f)==Ok(2)&&ptr::read_unaligned(p.add(24).cast::<u16>())==98;
    f.rcx=other;ok&=direct_accel_api(624,&f)==Ok(1)&&direct_accel_api(624,&f)==Err(6);
    f.rcx=DIRECT_BASE;f.rdx=0xffff;
    ok&=direct_accel_api(625,&f).is_err()&&direct_accel_api(626,&f).is_err();
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=d.register(b"Hi5AccelFixture",entry)else{return false;};
    let Some(h)=d.create_sync(atom,0,[0,0,100,80])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(h,DIRECT_THREAD_CURRENT);
    ptr::write_unaligned(p.add(48).cast::<u64>(),h);
    ptr::write_unaligned(p.add(56).cast::<u32>(),0x100);
    ptr::write_unaligned(p.add(64).cast::<u64>(),65);
    f=Frame{rcx:h,rdx:table,r8:at+48,rip:entry,rsp:TOP-40,cs:0x23,..EMPTY_THREAD_FRAME};
    ok&=direct_accel_translate(627,&mut f)==Ok(Some(0));
    DIRECT_KEY_STATE[DIRECT_THREAD_CURRENT][0x11]=0x80;
    let saved=DIRECT_API_CALLS;
    ok&=direct_accel_translate(627,&mut f)==Ok(None)&&f.rdx==0x111&&f.r8==0x1002a&&DIRECT_MSG_DEPTH==1;
    f.rsp+=8;f.rcx=0;ok&=direct_message_return(&mut f)&&f.rax==1&&f.rsp==TOP-40;
    DIRECT_KEY_STATE[DIRECT_THREAD_CURRENT][0x11]=0;
    ptr::write_unaligned(p.add(56).cast::<u32>(),0x102);
    ptr::write_unaligned(p.add(64).cast::<u64>(),98);
    f.rcx=h;f.rdx=table;f.r8=at+48;
    ok&=direct_accel_translate(628,&mut f)==Ok(None)&&f.r8==0x1002b;
    f.rsp+=8;f.rcx=0;ok&=direct_message_return(&mut f)&&f.rax==1;
    f.rcx=table;ok&=direct_accel_api(624,&f)==Ok(1);
    ok&=direct_api("USER32.dll","CreateAcceleratorTableW")==Some(620)&&direct_api("GDI32.dll","CreateAcceleratorTableW").is_none();
    direct_user_reset();DIRECT_API_CALLS=saved;ptr::write_bytes(p,0,128);ok
}
unsafe fn direct_menu_redraw_fixture(entry:u64)->bool{
    use crate::winmenu::{Item,EMPTY};
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=d.register(b"Hi5MenuRedrawFixture",entry)else{return false;};
    let Some(h)=d.create_sync(atom,0,[0,0,100,80])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(h,DIRECT_THREAD_CURRENT);
    let m=&mut *ptr::addr_of_mut!(DIRECT_MENUS);
    let Some(menu)=m.create()else{return false;};
    if !m.insert(menu,0,true,Item{id:42,..EMPTY})||!m.insert(menu,1,true,Item{id:43,state:3,..EMPTY}){return false;}
    let mut ok=direct_menu_set(h,menu)==Ok(1);
    let mut f=Frame{rcx:menu,rdx:42,..EMPTY_THREAD_FRAME};
    ok&=direct_menu_default_api(604,&f)==Ok(1);
    f.rdx=0;ok&=direct_menu_default_api(603,&f)==Ok(42);
    f.rdx=1;ok&=direct_menu_default_api(603,&f)==Ok(0);
    f.rdx=43;ok&=direct_menu_default_api(604,&f)==Ok(1);
    f.rdx=0;ok&=direct_menu_default_api(603,&f)==Ok(u32::MAX as u64);
    f.r8=1;ok&=direct_menu_default_api(603,&f)==Ok(43);
    f.rdx=u32::MAX as u64;f.r8=0;ok&=direct_menu_default_api(604,&f)==Ok(1);
    f.rdx=0;ok&=direct_menu_default_api(603,&f)==Ok(u32::MAX as u64);
    let saved=DIRECT_API_CALLS;
    f=Frame{rcx:h,rip:entry,rsp:TOP-40,cs:0x23,..EMPTY_THREAD_FRAME};
    ok&=direct_menu_redraw(&mut f)==Ok(())&&DIRECT_MSG_DEPTH==1&&f.rcx==h&&f.rdx==0x85&&f.r8==1;
    f.rsp+=8;f.rcx=0;
    ok&=direct_message_return(&mut f)&&f.rax==1&&f.rsp==TOP-40&&DIRECT_MSG_DEPTH==0;
    f.rcx=0;ok&=direct_menu_redraw(&mut f)==Err(1400);
    ok&=direct_api("USER32.dll","DrawMenuBar")==Some(602)&&direct_api("GDI32.dll","DrawMenuBar").is_none();
    direct_user_reset();DIRECT_API_CALLS=saved;ok
}
unsafe fn direct_menu_mutate_fixture()->bool{
    use crate::winmenu::{Item,EMPTY};
    let at=STACK+0x2e00;let Some(p)=phys(at,192,true)else{return false;};
    ptr::write_bytes(p,0,192);
    let m=&mut *ptr::addr_of_mut!(DIRECT_MENUS);
    let Some(root)=m.create()else{return false;};
    let Some(sub)=m.create()else{return false;};
    if !m.insert(root,0,true,Item{sub,..EMPTY})||!m.insert(sub,0,true,Item{id:42,..EMPTY}){return false;}
    let sp=at+128;
    ptr::write_unaligned(p.add(168).cast::<u64>(),at+96);
    ptr::write_unaligned(p.add(96).cast::<u16>(),65);
    let mut f=Frame{rcx:root,rdx:42,r8:0,r9:41,rsp:sp,..EMPTY_THREAD_FRAME};
    let mut ok=direct_menu_mutate_api(596,&f)==Ok(1);
    let get=|key|(&*ptr::addr_of!(DIRECT_MENUS)).get(sub,key,true);
    ok&=get(0).is_some_and(|v|v.id==41&&v.text[0]==65)&&get(1).is_some_and(|v|v.id==42);
    f.rcx=sub;f.rdx=u32::MAX as u64;f.r8=0x400;f.r9=43;
    *p.add(96)=66;*p.add(97)=0;
    ok&=direct_menu_mutate_api(597,&f)==Ok(1)&&get(2).is_some_and(|v|v.id==43&&v.text[0]==66);
    f.rdx=1;f.r9=44;ptr::write_unaligned(p.add(96).cast::<u16>(),67);
    ok&=direct_menu_mutate_api(598,&f)==Ok(1)&&get(1).is_some_and(|v|v.id==44&&v.text[0]==67);
    f.rdx=1;f.r9=45;*p.add(96)=68;*p.add(97)=0;
    ok&=direct_menu_mutate_api(599,&f)==Ok(1)&&get(1).is_some_and(|v|v.id==45&&v.text[0]==68);
    ptr::write_unaligned(p.cast::<u32>(),80);ptr::write_unaligned(p.add(4).cast::<u32>(),0x42);
    ptr::write_unaligned(p.add(16).cast::<u32>(),46);
    ptr::write_unaligned(p.add(56).cast::<u64>(),at+96);
    ptr::write_unaligned(p.add(96).cast::<u16>(),69);
    f.rdx=0;f.r8=1;f.r9=at;
    ok&=direct_menu_item_api(600,&f)==Ok(1)&&get(0).is_some_and(|v|v.id==46&&v.text[0]==69);
    ptr::write_unaligned(p.add(16).cast::<u32>(),47);*p.add(96)=70;*p.add(97)=0;
    ok&=direct_menu_item_api(601,&f)==Ok(1)&&get(0).is_some_and(|v|v.id==47&&v.text[0]==70);
    f.rcx=sub;f.rdx=u32::MAX as u64;f.r8=0;f.r9=48;
    ptr::write_unaligned(p.add(168).cast::<u64>(),0);
    ok&=direct_menu_mutate_api(596,&f)==Ok(1)&&get(5).is_some_and(|v|v.id==48&&v.len==0);
    f.rcx=0;ok&=direct_menu_item_api(601,&f)==Err(1401);
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_MENUS)).destroy(root)
        &&direct_api("USER32.dll","InsertMenuW")==Some(596)&&direct_api("GDI32.dll","InsertMenuW").is_none();
    ptr::write_bytes(p,0,192);ok
}
unsafe fn direct_menu_item_fixture()->bool{
    use crate::winmenu::{Item,EMPTY};
    let at=STACK+0x2e00;let Some(p)=phys(at,128,true)else{return false;};
    ptr::write_bytes(p,0,128);
    let m=&mut *ptr::addr_of_mut!(DIRECT_MENUS);
    let Some(root)=m.create()else{return false;};
    let Some(sub)=m.create()else{return false;};
    if !m.insert(root,0,true,Item{sub,..EMPTY})||!m.insert(sub,0,true,Item{id:42,..EMPTY}){return false;}
    let Ok(bitmap)=direct_bitmap_create(4,4,32,0)else{return false;};
    // SetMenuItemBitmaps fifth argument is in the caller's stack home area.
    let sp=at+80;
    ptr::write_unaligned(p.add(120).cast::<u64>(),bitmap);
    let mut f=Frame{rcx:root,rdx:42,r8:0,r9:bitmap,rsp:sp,..EMPTY_THREAD_FRAME};
    let mut ok=direct_menu_item_api(591,&f)==Ok(1);
    let v=(&*ptr::addr_of!(DIRECT_MENUS)).get(sub,0,true);
    ok&=v.is_some_and(|i|i.checked_bitmap==bitmap&&i.unchecked_bitmap==bitmap);
    f.r9=0xdeadbeef;ok&=direct_menu_item_api(591,&f)==Err(6);
    ptr::write_unaligned(p.cast::<u32>(),80);
    ptr::write_unaligned(p.add(4).cast::<u32>(),0xa8);
    ptr::write_unaligned(p.add(32).cast::<u64>(),bitmap);
    ptr::write_unaligned(p.add(40).cast::<u64>(),0);
    ptr::write_unaligned(p.add(48).cast::<u64>(),1234);
    ptr::write_unaligned(p.add(72).cast::<u64>(),bitmap);
    f.r9=at;
    ok&=direct_menu_item_api(594,&f)==Ok(1);
    ptr::write_bytes(p.add(32),0,48);
    ok&=direct_menu_item_api(592,&f)==Ok(1)
        &&ptr::read_unaligned(p.add(32).cast::<u64>())==bitmap
        &&ptr::read_unaligned(p.add(40).cast::<u64>())==0
        &&ptr::read_unaligned(p.add(48).cast::<u64>())==1234
        &&ptr::read_unaligned(p.add(72).cast::<u64>())==bitmap;
    // ANSI and Unicode strings share the stored UTF-16 menu label.
    ptr::write_unaligned(p.add(4).cast::<u32>(),0x40);
    ptr::write_unaligned(p.add(56).cast::<u64>(),at+80);
    *p.add(80)=b'A';*p.add(81)=0;
    ok&=direct_menu_item_api(595,&f)==Ok(1);
    ptr::write_unaligned(p.add(64).cast::<u32>(),4);
    ok&=direct_menu_item_api(592,&f)==Ok(1)&&ptr::read_unaligned(p.add(80).cast::<u16>())==65;
    ptr::write_unaligned(p.add(64).cast::<u32>(),4);
    ok&=direct_menu_item_api(593,&f)==Ok(1)&&*p.add(80)==65&&*p.add(81)==0;
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_MENUS)).destroy(root)&&direct_gdi_call(271,bitmap,0,0)==Ok(1);
    ok&=direct_api("USER32.dll","SetMenuItemBitmaps")==Some(591)&&direct_api("GDI32.dll","SetMenuItemBitmaps").is_none();
    ptr::write_bytes(p,0,128);ok
}
unsafe fn direct_menu_fixture(entry:u64)->bool{
    let a=STACK+0x2e00;
    let Some(p)=phys(a,128,true)else{return false;};ptr::write_bytes(p,0,128);
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=desk.register(b"Hi5MenuFixture",entry)else{return false;};
    let Some(h)=desk.create_sync(atom,0,[0,0,0,0])else{return false;};
    let mut f=Frame{rcx:h,..EMPTY_THREAD_FRAME};
    let mut ok=direct_menu_api(442,&f)==Ok(0);
    let(raw,size)=DIRECT_BACKING;if raw.is_null(){return false;}
    let bytes=core::slice::from_raw_parts(raw,size);
    // Pinned Notepad++ IDR_M30_MENU (1500), verified in the upstream resource definitions.
    let id=1500u16;
    if image_resource(bytes,4,id).is_none(){serial::line("H5K: DIRECT_MENU_MAIN_RESOURCE_MISSING");return false;}
    let menu=match direct_menu_load(DIRECT_BASE,id){Ok(h)=>h,Err(e)=>{serial::metric("H5K: DIRECT_MENU_FIXTURE_LOAD_ERROR=",e as u64);return false;}};
    ok&=direct_menu_set(h,menu)==Ok(1)&&direct_menu_api(442,&f)==Ok(menu);
    f.rcx=menu;ok&=direct_menu_api(445,&f).is_ok_and(|n|n>=13)&&direct_menu_api(450,&f)==Err(1401);
    // File and Language must be actual nonempty submenus of the vendor menu.
    for index in [0u32,5]{f.rdx=index as u64;ok&=direct_menu_api(444,&f).is_ok_and(|h|h!=0&&(&*ptr::addr_of!(DIRECT_MENUS)).count(h).is_some_and(|n|n>0));}
    serial::metric("H5K: DIRECT_MENU_FIXTURE_VENDOR_OK=",ok as u64);
    ok&=direct_menu_set(h,0)==Ok(1)&&direct_menu_api(450,&f)==Ok(1)&&direct_menu_api(453,&f)==Ok(0);
    f.rcx=0;let Ok(root)=direct_menu_api(448,&f)else{return false;};
    let Ok(sub)=direct_menu_api(449,&f)else{return false;};
    for(i,c)in "File".encode_utf16().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),c);}
    f.rcx=root;f.rdx=0x10;f.r8=sub;f.r9=a;
    ok&=direct_menu_api(454,&f)==Ok(1);f.rdx=0;ok&=direct_menu_api(444,&f)==Ok(sub);
    f.rcx=sub;f.rdx=0;f.r8=42;ok&=direct_menu_api(454,&f)==Ok(1);
    f.rdx=42;f.r8=8;ok&=direct_menu_api(458,&f)==Ok(0)&&direct_menu_api(447,&f)==Ok(8);
    f.rcx=root;ok&=direct_menu_api(450,&f)==Ok(1);f.rcx=sub;ok&=direct_menu_api(453,&f)==Ok(0);
    ok&=direct_api("USER32.dll","GetMenu")==Some(442)&&direct_api("KERNEL32.dll","GetMenu").is_none();
    serial::metric("H5K: DIRECT_MENU_FIXTURE_MUTATION_OK=",ok as u64);
    direct_user_reset();ptr::write_bytes(p,0,128);ok
}
// Common-control class registration and native base-window lifecycle.
// Class-specific drawing and messages are not implied by registration.
const DIRECT_COMMON_PROC:u64=u64::MAX-32;
const DIRECT_COMMON_CLASSES:&[(u32,&[u8])]=&[
    (1,b"SysListView32"),(1,b"SysHeader32"),(2,b"SysTreeView32"),
    (2|4|8,b"tooltips_class32"),(4,b"ToolbarWindow32"),(4,b"msctls_statusbar32"),
    (4,b"msctls_trackbar32"),(8,b"SysTabControl32"),(16,b"msctls_updown32"),
    (32,b"msctls_progress32"),(64,b"msctls_hotkey32"),(128,b"SysAnimate32"),
    (0x100,b"SysDateTimePick32"),(0x100,b"SysMonthCal32"),(0x200,b"ComboBoxEx32"),
    (0x400,b"ReBarWindow32"),(0x800,b"SysIPAddress32"),(0x1000,b"SysPager"),
    (0x2000,b"NativeFontCtl"),(0x4000,b"Button"),(0x4000,b"Edit"),(0x4000,b"Static"),
    (0x4000,b"ListBox"),(0x4000,b"ComboBox"),(0x4000,b"ScrollBar"),(0x8000,b"SysLink")
];
#[derive(Clone,Copy)]
struct DirectCommonWindow{hwnd:u64,font:u64,unicode:bool,enabled:bool,len:usize,text:[u16;128],parts:[i32;16],nparts:usize,status_min_height:i32,tab_ex:u32,tab_item_size:u32,tab_padding:u32,tab_min_width:i32,tab_tooltip:u64,tab_selected:i32,images:u64,toolbar_abi:bool,toolbar_tooltip:u64,toolbar_hot:u64,toolbar_disabled:u64,toolbar_size:u32,toolbar_bitmap:u32,toolbar_padding:u32,toolbar_ex:u32}
const EMPTY_COMMON_WINDOW:DirectCommonWindow=DirectCommonWindow{hwnd:0,font:0,unicode:true,enabled:true,len:0,text:[0;128],parts:[0;16],nparts:0,status_min_height:0,tab_ex:0,tab_item_size:0x00180060,tab_padding:0x00030006,tab_min_width:-1,tab_tooltip:0,tab_selected:-1,images:0,toolbar_abi:false,toolbar_tooltip:0,toolbar_hot:0,toolbar_disabled:0,toolbar_size:0x00160018,toolbar_bitmap:0x00100010,toolbar_padding:0x00060007,toolbar_ex:0};
static mut DIRECT_COMMON_WINDOWS:[DirectCommonWindow;crate::winwindow::WINDOW_LIMIT]=[EMPTY_COMMON_WINDOW;crate::winwindow::WINDOW_LIMIT];
#[derive(Clone,Copy)]
struct DirectTabItem{state:u32,image:i32,param:u64,len:usize,text:[u16;128]}
const EMPTY_TAB_ITEM:DirectTabItem=DirectTabItem{state:0,image:-1,param:0,len:0,text:[0;128]};
static mut DIRECT_TAB_ITEMS:[alloc::vec::Vec<DirectTabItem>;crate::winwindow::WINDOW_LIMIT]=[const {alloc::vec::Vec::new()};crate::winwindow::WINDOW_LIMIT];
#[derive(Clone,Copy)]
struct DirectToolbarButton{image:i32,command:i32,state:u8,style:u8,data:u64,string:u64,text:[u16;128],len:usize}
static mut DIRECT_TOOLBAR_BUTTONS:[alloc::vec::Vec<DirectToolbarButton>;crate::winwindow::WINDOW_LIMIT]=[const {alloc::vec::Vec::new()};crate::winwindow::WINDOW_LIMIT];
#[derive(Clone,Copy)]
struct DirectRebarBand{style:u32,fore:u32,back:u32,text:[u16;128],len:usize,image:i32,child:u64,minw:u32,minh:u32,width:u32,bitmap:u64,id:u32,height:u32,maxh:u32,integral:u32,ideal:u32,param:u64,header:u32}
const EMPTY_REBAR_BAND:DirectRebarBand=DirectRebarBand{style:0,fore:0,back:0,text:[0;128],len:0,image:-1,child:0,minw:0,minh:0,width:0,bitmap:0,id:0,height:0,maxh:0,integral:0,ideal:0,param:0,header:0};
static mut DIRECT_REBAR_BANDS:[alloc::vec::Vec<DirectRebarBand>;crate::winwindow::WINDOW_LIMIT]=[const {alloc::vec::Vec::new()};crate::winwindow::WINDOW_LIMIT];
static mut DIRECT_COMMON_MASK:u32=0;
static mut DIRECT_COMMON_INIT_OK:u64=0;
static mut DIRECT_COMMON_CREATED:u64=0;
static mut DIRECT_COMMON_MESSAGES:u64=0;
unsafe fn direct_common_init(mask:u32)->Result<u64,u32>{
    if mask&!0xffff!=0{return Err(87);}
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let mut needed=0;
    for &(bits,name) in DIRECT_COMMON_CLASSES{
        if mask&bits==0{continue;}
        match desk.atom(name){
            Some(a) if desk.class_proc(a)!=Some(DIRECT_COMMON_PROC)=>return Err(1410),
            Some(_)=>{},None=>needed+=1
        }
    }
    if needed>desk.class_slots_free(){return Err(8);}
    for &(bits,name) in DIRECT_COMMON_CLASSES{
        if mask&bits!=0&&desk.atom(name).is_none(){
            desk.register(name,DIRECT_COMMON_PROC).ok_or(8u32)?;
        }
    }
    DIRECT_COMMON_MASK|=mask;Ok(1)
}
unsafe fn direct_common_api(id:usize,at:u64)->Result<u64,u32>{
    if id==523{return direct_common_init(0xff).map(|_|0);}
    let p=phys(at,8,false).ok_or(998u32)?;
    if ptr::read_unaligned(p.cast::<u32>())!=8{return Err(87);}
    direct_common_init(ptr::read_unaligned(p.add(4).cast::<u32>()))
}
unsafe fn direct_common_text(at:u64,wide:bool)->Result<([u16;128],usize),u32>{
    let mut text=[0u16;128];if at==0{return Ok((text,0));}
    for i in 0..128{
        let c=direct_format_unit(at,i,wide)?;
        if c==0{return Ok((text,i));}text[i]=if wide{c}else{direct_font_ansi(c as u8)};
    }Err(122)
}
unsafe fn direct_common_create(atom:u16,rect:[i32;4],title:u64,style:u32,ex:u32,parent:u64,menu:u64)->Result<u64,u32>{
    if parent!=0&&direct_window_owner(parent)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}
    if style&0x40000000!=0&&parent==0{return Err(1400);}
    let (text,len)=direct_common_text(title,true)?;
    let i=(&*ptr::addr_of!(DIRECT_COMMON_WINDOWS)).iter().position(|v|v.hwnd==0).ok_or(8u32)?;
    let owner=(&*ptr::addr_of!(DIRECT_WINDOW_OWNERS)).iter().position(|v|v.0==0).ok_or(8u32)?;
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    if parent==0&&menu!=0{return Err(50);}
    let h=desk.create_sync(atom,parent,rect).ok_or(1400u32)?;
    if !desk.configure(h,style,ex,menu){desk.discard_tree(h);return Err(1400);}
    DIRECT_WINDOW_OWNERS[owner]=(h,DIRECT_THREAD_CURRENT);
    DIRECT_WINDOW_EXTRA[owner]=DirectWindowExtra{hwnd:h,..EMPTY_WINDOW_EXTRA};
    DIRECT_COMMON_WINDOWS[i]=DirectCommonWindow{hwnd:h,font:0,unicode:true,enabled:style&0x08000000==0,len,text,..EMPTY_COMMON_WINDOW};
    DIRECT_COMMON_CREATED+=1;DIRECT_WINDOW_OK+=1;
    serial::write("H5K: DIRECT_COMMON_WINDOW_CREATED|");serial::line(core::str::from_utf8(desk.class_name(h).unwrap_or(b"?")).unwrap_or("?"));
    Ok(h)
}
static mut DIRECT_IMAGE_LISTS:crate::wincontrols::ImageLists=crate::wincontrols::ImageLists::new();
static mut DIRECT_IMAGE_LIST_CALLS:u64=0;
static mut DIRECT_IMAGE_LIST_CREATED:u64=0;
static mut DIRECT_IMAGE_LIST_ICON_OK:u64=0;
unsafe fn direct_image_icon(list:u64,index:i32,icon:u64)->Result<u64,u32>{
    let r=(&*ptr::addr_of!(DIRECT_GUI_RESOURCES)).iter().find(|r|r.handle==icon&&icon!=0&&r.kind==14).copied().ok_or(6u32)?;
    if let Some((_,bytes))=(&*ptr::addr_of!(DIRECT_SCALED_ICONS)).iter().find(|(h,_)|*h==icon){
        return (&mut *ptr::addr_of_mut!(DIRECT_IMAGE_LISTS)).replace_icon(list,index,r.w,r.h,bytes).map(|v|v as u64);
    }
    // The system icon facade has no bytes yet. Do not insert empty placeholders.
    if r.module==0||r.len==0{return Err(50);}
    let(raw,size)=if r.module==DIRECT_BASE{DIRECT_BACKING}else if r.module==DIRECT_CORE_BASE&&DIRECT_CORE_ATTACHED{DIRECT_CORE_BACKING}else if r.module==DIRECT_SHARED_BASE&&DIRECT_SHARED_ATTACHED{DIRECT_SHARED_BACKING}else{return Err(6);};
    if raw.is_null(){return Err(6);}
    let end=r.offset.checked_add(r.len).ok_or(13u32)?;
    let data=core::slice::from_raw_parts(raw,size).get(r.offset..end).ok_or(13u32)?;
    (&mut *ptr::addr_of_mut!(DIRECT_IMAGE_LISTS)).replace_icon(list,index,r.w,r.h,data).map(|v|v as u64)
}
unsafe fn direct_image_list(id:usize,x:u64,y:u64,z:u64,w:u64,grow:u64)->Result<u64,u32>{
    if matches!(id,527|528|531){full4_invalidate_images(x);}
    let lists=&mut *ptr::addr_of_mut!(DIRECT_IMAGE_LISTS);
    match id{
        526=>lists.create(x as i32,y as i32,z as u32,w as i32,grow as i32),
        527=>{
            if !lists.destroy(x){return Err(6);}
            // Invalidate native control associations without retaining stale handles.
            for c in &mut *ptr::addr_of_mut!(DIRECT_COMMON_WINDOWS){if c.images==x{c.images=0;}if c.toolbar_hot==x{c.toolbar_hot=0;}if c.toolbar_disabled==x{c.toolbar_disabled=0;}}
            Ok(1)
        },
        528=>direct_image_icon(x,y as i32,z),
        529=>lists.count(x).map(|n|n as u64).ok_or(6),
        530=>{
            let (cx,cy)=lists.size(x).ok_or(6u32)?;
            if y.abs_diff(z)<4||phys(y,4,true).is_none()||phys(z,4,true).is_none(){return Err(998);}
            if !write32(y,cx)||!write32(z,cy){return Err(998);}Ok(1)
        },
        531=>lists.remove(x,y as i32).map(|_|1),
        532|533=>lists.background(x,if id==532{Some(y as u32)}else{None}).map(|v|v as u64).ok_or(6),
        _=>Err(87)
    }
}
// Convert real GDI COLORREF bitmap strips into owned 32-bit ICO DIBs.
// Keep transparent mask pixels and avoid retaining caller bitmap handles.
unsafe fn direct_image_bitmap(id:usize,f:&Frame)->Result<u64,u32>{
    use crate::wincontrols::OwnedImage;
    let(list,image,mask,index)=if id==635{(f.rcx,f.r8,f.r9,f.rdx as i32)}else{(f.rcx,f.rdx,f.r8,-1)};
    let lists=&mut *ptr::addr_of_mut!(DIRECT_IMAGE_LISTS);
    let(w,h)=lists.size(list).ok_or(6u32)?;let(w,h)=(w as usize,h as usize);
    let table=&*ptr::addr_of!(DIRECT_BITMAPS);
    let b=&table[direct_bitmap_index(image).ok_or(6u32)?];
    if b.height!=h||b.w<w||b.w%w!=0{return Err(87);}
    let count=b.w/w;
    if count>1024||id==635&&count!=1{return Err(87);}
    if id!=635&&lists.count(list).unwrap_or(1024)+count>1024{return Err(8);}
    let mask_bitmap=if id!=634&&mask!=0{
        let q=&table[direct_bitmap_index(mask).ok_or(6u32)?];
        if q.bpp!=1||q.w!=b.w||q.height!=b.height{return Err(87);}Some(q)
    }else{None};
    let mut images=alloc::vec::Vec::new();images.try_reserve_exact(count).map_err(|_|8u32)?;
    let stride=w.div_ceil(32)*4;let pix=w*h*4;let len=40+pix+stride*h;
    if len.checked_mul(count).is_none_or(|v|v>8*1024*1024){return Err(8);}
    for n in 0..count{
        let mut data=alloc::vec::Vec::new();data.try_reserve_exact(len).map_err(|_|8u32)?;data.resize(len,0u8);
        for (off,v) in [(0,40u32),(4,w as u32),(8,(h*2)as u32),(20,pix as u32)]{data[off..off+4].copy_from_slice(&v.to_le_bytes());}
        data[12]=1;data[14]=32;
        for y in 0..h{for x in 0..w{
            let p=y*b.w+n*w+x;let color=b.pixels[p]&0xffffff;
            let transparent=if id==634{color==mask as u32&0xffffff}else{mask_bitmap.is_some_and(|m|m.pixels[p]!=0)};
            let row=h-1-y;let q=40+(row*w+x)*4;
            data[q]=(color>>16)as u8;data[q+1]=(color>>8)as u8;data[q+2]=color as u8;data[q+3]=if transparent{0}else{255};
            if transparent{data[40+pix+row*stride+x/8]|=0x80>>(x%8);}
        }}
        images.push(OwnedImage{w:w as u32,h:h as u32,bytes:data});
    }
    if id==635{
        if index<0{return Err(87);}
        lists.replace_icon(list,index,w as u32,h as u32,&images[0].bytes)?;Ok(1)
    }else{lists.append_owned(list,images).map(|v|v as u64)}
}
unsafe fn direct_image_extended(id:usize,f:&Frame)->Result<u64,u32>{
    if matches!(id,629|630|633|634|635){full4_invalidate_images(f.rcx);}
    let lists=&mut *ptr::addr_of_mut!(DIRECT_IMAGE_LISTS);
    match id{
        629=>lists.set_size(f.rcx,f.rdx as i32,f.r8 as i32).map(|_|1),
        630=>lists.set_count(f.rcx,f.rdx as u32 as usize).map(|_|1),
        631=>lists.set_overlay(f.rcx,f.rdx as i32,f.r8 as i32).map(|_|1),
        632=>lists.duplicate(f.rcx),
        633..=635=>direct_image_bitmap(id,f),
        _=>Err(87)
    }
}
unsafe fn direct_image_extended_fixture()->bool{
    let Ok(list)=direct_image_list(526,2,2,0x21,0,2)else{return false;};
    let Ok(bitmap)=direct_bitmap_create(4,2,32,0)else{return false;};
    let Ok(mask)=direct_bitmap_create(4,2,1,0)else{return false;};
    let table=&mut *ptr::addr_of_mut!(DIRECT_BITMAPS);
    let Some(b)=table.iter_mut().find(|v|v.h==bitmap)else{return false;};
    b.pixels[0]=0x123456;b.pixels[1]=0x112233;
    let Some(m)=table.iter_mut().find(|v|v.h==mask)else{return false;};m.pixels[1]=0xffffff;
    let mut f=Frame{rcx:list,rdx:bitmap,r8:mask,..EMPTY_THREAD_FRAME};
    let mut ok=direct_image_extended(633,&f)==Ok(0);
    let lists=&*ptr::addr_of!(DIRECT_IMAGE_LISTS);
    ok&=lists.count(list)==Some(2)&&lists.image(list,0).is_some_and(|v|v.bytes.get(48..56)==Some(&[0x12,0x34,0x56,255,0x11,0x22,0x33,0][..]));
    f.r8=0x123456;ok&=direct_image_extended(634,&f)==Ok(2);
    ok&=(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).image(list,2).is_some_and(|v|v.bytes.get(51)==Some(&0));
    f.rdx=2;f.r8=1;ok&=direct_image_extended(631,&f)==Ok(1)&&(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).overlay(list,1)==Some(2);
    let Ok(copy)=direct_image_extended(632,&f)else{return false;};
    ok&=(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).count(copy)==Some(4)&&(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).overlay(copy,1)==Some(2);
    f.rdx=6;ok&=direct_image_extended(630,&f)==Ok(1)&&(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).count(list)==Some(6);
    let Ok(single)=direct_bitmap_create(2,2,32,0)else{return false;};
    f.rdx=5;f.r8=single;f.r9=0;ok&=direct_image_extended(635,&f)==Ok(1)&&(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).image(list,5).is_some_and(|v|!v.bytes.is_empty());
    f.rdx=3;f.r8=3;ok&=direct_image_extended(629,&f)==Ok(1)&&(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).size(list)==Some((3,3))&&(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).count(list)==Some(0)&&(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).overlay(list,1).is_none();
    ok&=(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).count(copy)==Some(4);
    f.rdx=0;ok&=direct_image_extended(629,&f)==Err(87);
    ok&=direct_image_list(527,list,0,0,0,0)==Ok(1)&&direct_image_list(527,copy,0,0,0,0)==Ok(1);
    for h in [bitmap,mask,single]{ok&=direct_gdi_call(271,h,0,0)==Ok(1);}
    ok&=direct_api("COMCTL32.dll","ImageList_SetIconSize")==Some(629)&&direct_api("USER32.dll","ImageList_SetIconSize").is_none();
    ok
}
unsafe fn direct_image_list_fixture(entry:u64)->bool{
    let at=STACK+0x2100;let Some(p)=phys(at,64,true)else{return false;};ptr::write_bytes(p,0,64);
    let Ok(list)=direct_image_list(526,16,16,0x21,4,2)else{return false;};
    let mut ok=direct_image_list(529,list,0,0,0,0)==Ok(0)
        &&direct_image_list(530,list,at,at+4,0,0)==Ok(1)
        &&ptr::read_unaligned(p.cast::<u32>())==16&&ptr::read_unaligned(p.add(4).cast::<u32>())==16
        &&direct_image_list(530,list,at,at,0,0)==Err(998)
        &&direct_image_list(532,list,0x123456,0,0,0)==Ok(0xffffffff)
        &&direct_image_list(533,list,0,0,0,0)==Ok(0x123456)
        &&direct_image_list(526,0,16,0x21,4,2)==Err(87)
        &&direct_image_list(526,16,16,0x1000,4,2)==Err(50)
        &&direct_image_list(528,list,u32::MAX as u64,0,0,0)==Err(6);
    let(raw,size)=DIRECT_BACKING;if raw.is_null(){return false;}
    let data=core::slice::from_raw_parts(raw,size);
    let Some(icon_id)=(1..=4096u16).find(|&i|direct_group_image(data,14,i,32,32).is_some())else{return false;};
    let Ok(icon)=direct_gui_load(DIRECT_BASE,icon_id,14,0,0,false)else{return false;};
    ok&=direct_image_list(528,list,u32::MAX as u64,icon,0,0)==Ok(0)
        &&direct_image_list(528,list,u32::MAX as u64,icon,0,0)==Ok(1)
        &&direct_image_list(528,list,0,icon,0,0)==Ok(0)
        &&direct_image_list(528,list,2,icon,0,0)==Err(87)
        &&direct_gui_destroy(icon,14)==Ok(1)
        &&(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).image(list,0).is_some_and(|v|!v.bytes.is_empty()&&v.w>0&&v.h>0)
        &&direct_image_list(529,list,0,0,0,0)==Ok(2)
        &&direct_image_list(531,list,0,0,0,0)==Ok(1)
        &&direct_image_list(529,list,0,0,0,0)==Ok(1)
        &&direct_image_list(531,list,u32::MAX as u64,0,0,0)==Ok(1)
        &&direct_image_list(529,list,0,0,0,0)==Ok(0);
    ok&=direct_common_init(8)==Ok(1);
    let Some(parent_atom)=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).register(b"Hi5ImageFixture",entry)else{return false;};
    let Some(parent)=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).create_sync(parent_atom,0,[0,0,320,200])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(parent,DIRECT_THREAD_CURRENT);
    let Some(atom)=(&*ptr::addr_of!(DIRECT_DESKTOP)).atom(b"SysTabControl32")else{return false;};
    let Ok(tab)=direct_common_create(atom,[0,0,320,30],0,0x50000000,0,parent,1)else{return false;};
    let msg=|id,lparam|DirectMessage{hwnd:tab,id,wparam:0,lparam};
    ok&=direct_common_message(msg(0x1303,list),true)==Ok(0)
        &&direct_common_message(msg(0x1302,0),true)==Ok(list)
        &&direct_common_message(msg(0x1303,1),true)==Err(6)
        &&direct_common_message(msg(0x1302,0),true)==Ok(list)
        &&direct_image_list(527,list,0,0,0,0)==Ok(1)
        &&direct_common_message(msg(0x1302,0),true)==Ok(0)
        &&direct_image_list(527,list,0,0,0,0)==Err(6)
        &&direct_api("COMCTL32.dll","ImageList_Create")==Some(526)
        &&direct_api("GDI32.dll","ImageList_Create").is_none();
    direct_user_reset();ptr::write_bytes(p,0,64);direct_set_error(0);ok
}
// The x64 TCITEM header is 40 bytes. Store text and application data
// by value, not guest pointers. Callback text and custom extra bytes are
// not supported by this bounded logical implementation.
unsafe fn direct_tab_read_item(at:u64,wide:bool,mut item:DirectTabItem)->Result<DirectTabItem,u32>{
    let p=phys(at,40,false).ok_or(998u32)?;
    let mask=ptr::read_unaligned(p.cast::<u32>());
    if mask&!0x1f!=0{return Err(87);}
    if mask&1!=0{
        let text=ptr::read_unaligned(p.add(16).cast::<u64>());
        if text==u64::MAX{return Err(50);}
        let (v,n)=direct_common_text(text,wide)?;item.text=v;item.len=n;
    }
    if mask&2!=0{item.image=ptr::read_unaligned(p.add(28).cast::<i32>());}
    if mask&8!=0{item.param=ptr::read_unaligned(p.add(32).cast::<u64>());}
    if mask&16!=0{let bits=ptr::read_unaligned(p.add(8).cast::<u32>());let v=ptr::read_unaligned(p.add(4).cast::<u32>());item.state=(item.state&!bits)|(v&bits);}
    Ok(item)
}
unsafe fn direct_tab_write_item(at:u64,wide:bool,item:DirectTabItem)->Result<(),u32>{
    let p=phys(at,40,true).ok_or(998u32)?;
    let mask=ptr::read_unaligned(p.cast::<u32>());
    if mask&!0x1f!=0{return Err(87);}
    if mask&1!=0{
        let cap=ptr::read_unaligned(p.add(24).cast::<i32>());
        if cap<=0{return Err(87);}
        let n=item.len.min(cap as usize-1);let step=if wide{2}else{1};
        let text=ptr::read_unaligned(p.add(16).cast::<u64>());
        let out=phys(text,(n+1)*step,true).ok_or(998u32)?;
        for k in 0..n{if wide{ptr::write_unaligned(out.add(k*2).cast::<u16>(),item.text[k]);}else{*out.add(k)=direct_format_convert(item.text[k],true,false)as u8;}}
        ptr::write_bytes(out.add(n*step),0,step);
    }
    if mask&2!=0{ptr::write_unaligned(p.add(28).cast::<i32>(),item.image);}
    if mask&8!=0{ptr::write_unaligned(p.add(32).cast::<u64>(),item.param);}
    if mask&16!=0{let bits=ptr::read_unaligned(p.add(8).cast::<u32>());ptr::write_unaligned(p.add(4).cast::<u32>(),item.state&bits);}
    Ok(())
}
// A bounded layout model, shared by row count and item rectangles.
// Empty controls have zero rows. Fixed-width and multiline layout use
// current window geometry; variable widths use approximate text metrics.
// This is logical geometry, not compositor rendering.
unsafe fn direct_tab_layout(c:&DirectCommonWindow,items:&[DirectTabItem],target:Option<usize>)->Result<(u64,Option<[i32;4]>),u32>{
    let desk=&*ptr::addr_of!(DIRECT_DESKTOP);
    let rect=desk.rect(c.hwnd).ok_or(1400u32)?;
    let style=desk.long(c.hwnd,-16).ok_or(1400u32)? as u32;
    let vertical=style&0x80!=0;let multi=vertical||style&0x200!=0;
    let fixed=style&0x400!=0;
    let available=if vertical{rect[3]}else{rect[2]}.saturating_sub(4).max(1);
    let height=((c.tab_item_size>>16)as i32).max(1);
    let base_width=(c.tab_item_size&0xffff)as i32;
    let min_width=if c.tab_min_width<0{32}else{c.tab_min_width};
    let mut row=0i32;let mut offset=0i32;let mut found=None;
    for (index,item) in items.iter().enumerate(){
        let image_width=if item.image>=0{(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).size(c.images).map_or(0,|v|v.0 as i32+4)}else{0};
        let width=if fixed{base_width.max(image_width)}else{((item.len as i32)*8+2*(c.tab_padding&0xffff)as i32+image_width).max(min_width)}.max(1);
        if multi&&offset>0&&offset.saturating_add(width)>available{row+=1;offset=0;}
        if target==Some(index){
            let cross=row*height;
            let end=offset+width;
            found=Some(if vertical{[2+cross,2+offset,2+cross+height,2+end]}else{[2+offset,2+cross,2+end,2+cross+height]});
        }
        offset+=width;
    }
    Ok((if items.is_empty(){0}else{(row+1)as u64},found))
}
// Win64 toolbar state and bounded button storage. Tooltip HWNDs are real
// logical common-control windows, created on demand for TBSTYLE_TOOLTIPS.
// Painting, tooltip popup text and hit-testing are separate services.
unsafe fn direct_toolbar_tooltip(i:usize,h:u64)->Result<u64,u32>{
    let old=DIRECT_COMMON_WINDOWS[i].toolbar_tooltip;
    if old!=0&&direct_window_owner(old).is_some(){return Ok(old);}
    DIRECT_COMMON_WINDOWS[i].toolbar_tooltip=0;
    let desk=&*ptr::addr_of!(DIRECT_DESKTOP);
    if desk.long(h,-16).ok_or(1400u32)?&0x100==0{return Ok(0);}
    let atom=desk.atom(b"tooltips_class32").ok_or(1411u32)?;
    let tip=direct_common_create(atom,[0,0,1,1],0,0x80000000,0,h,0)?;
    DIRECT_COMMON_WINDOWS[i].toolbar_tooltip=tip;
    Ok(tip)
}
unsafe fn direct_toolbar_read(at:u64,wide:bool)->Result<DirectToolbarButton,u32>{
    let p=phys(at,32,false).ok_or(998u32)?;
    let string=ptr::read_unaligned(p.add(24).cast::<u64>());
    // iString is either -1, an integer string-table index, or a pointer.
    // Copy pointer-backed strings while keeping integer indices intact.
    let (text,len)=if string==u64::MAX||string<=0xffff{([0;128],0)}else{direct_common_text(string,wide)?};
    Ok(DirectToolbarButton{image:ptr::read_unaligned(p.cast::<i32>()),command:ptr::read_unaligned(p.add(4).cast::<i32>()),state:*p.add(8),style:*p.add(9),data:ptr::read_unaligned(p.add(16).cast::<u64>()),string:if string<=0xffff||string==u64::MAX{string}else{u64::MAX},text,len})
}
// TB_ADDBITMAP accepts an HBITMAP or a module/resource pair. Store
// genuine strip images; invalid resources return -1 without aborting a callback.
unsafe fn direct_toolbar_add_bitmap(i:usize,wp:u64,lp:u64)->Result<u64,u32>{
    let p=phys(lp,16,false).ok_or(998u32)?;
    let instance=ptr::read_unaligned(p.cast::<u64>());
    let resource=ptr::read_unaligned(p.add(8).cast::<u64>());
    serial::metric("H5K: DIRECT_TOOLBAR_BITMAP_INSTANCE=",instance);
    serial::metric("H5K: DIRECT_TOOLBAR_BITMAP_RESOURCE=",resource);
    let (bitmap,owned)=if instance==0{(resource,false)}else if instance==u64::MAX{return Err(50);}else{(direct_load_bitmap(instance,resource,true,0,0,0)?,true)};
    let result=(||->Result<u64,u32>{
        let c=&mut DIRECT_COMMON_WINDOWS[i];
        let(w,h)=((c.toolbar_bitmap&0xffff)as usize,(c.toolbar_bitmap>>16)as usize);
        let b=(&*ptr::addr_of!(DIRECT_BITMAPS)).get(direct_bitmap_index(bitmap).ok_or(6u32)?).ok_or(6u32)?;
        if w==0||h==0||b.height!=h||b.w%w!=0||wp==0||wp as usize>b.w/w{return Err(87);}
        let old=c.images;
        let list=if old==0{direct_image_list(526,w as u64,h as u64,0x21,0,4)?}else{old};
        let f=Frame{rcx:list,rdx:bitmap,r8:0xc0c0c0,..EMPTY_THREAD_FRAME};
        match direct_image_bitmap(634,&f){Ok(v)=>{c.images=list;Ok(v)},Err(e)=>{if old==0{let _=direct_image_list(527,list,0,0,0,0);}Err(e)}}
    })();
    if owned{let _=direct_gdi_call(271,bitmap,0,0);}result
}
unsafe fn direct_toolbar_message(i:usize,m:DirectMessage)->Option<Result<u64,u32>>{
    if m.id==0x413{let r=direct_toolbar_add_bitmap(i,m.wparam,m.lparam);return Some(match r{Ok(v)=>{serial::line("H5K: DIRECT_TOOLBAR_BITMAP_OK");Ok(v)},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_TOOLBAR_BITMAP_ERROR=",e as u64);Ok(u32::MAX as u64)}});}
    if m.id==0x423{
        let r=direct_toolbar_tooltip(i,m.hwnd);
        if r.is_ok(){serial::line("H5K: DIRECT_TOOLBAR_TOOLTIP_OK");}
        return Some(r);
    }
    let c=&mut DIRECT_COMMON_WINDOWS[i];let b=&mut (*ptr::addr_of_mut!(DIRECT_TOOLBAR_BUTTONS))[i];
    let wp=m.wparam;let lp=m.lparam;
    let result=(||->Result<u64,u32>{match m.id{
        0x424=>{
            if wp!=0&&!(&*ptr::addr_of!(DIRECT_DESKTOP)).class_name(wp).is_some_and(|n|n.eq_ignore_ascii_case(b"tooltips_class32")){return Err(1400);}
            c.toolbar_tooltip=wp;Ok(0)
        },
        0x41e=>{if wp!=32{return Err(87);}c.toolbar_abi=true;Ok(0)},
        0x41f|0x420=>{
            let v=lp as u32;if v&0xffff==0||v>>16==0{return Ok(0);}
            if m.id==0x41f{c.toolbar_size=v;}else{c.toolbar_bitmap=v;}Ok(1)
        },
        0x43a=>Ok(c.toolbar_size as u64),
        0x454=>{let old=c.toolbar_ex;let mask=wp as u32;c.toolbar_ex=if mask==0{lp as u32}else{(old&!mask)|(lp as u32&mask)};Ok(old as u64)},
        0x455=>Ok(c.toolbar_ex as u64),
        0x456=>Ok(c.toolbar_padding as u64),
        0x457=>{let old=c.toolbar_padding;c.toolbar_padding=lp as u32;Ok(old as u64)},
        0x434|0x436=>{
            if lp!=0&&!(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).valid(lp){return Err(6);}
            let dst=if m.id==0x434{&mut c.toolbar_hot}else{&mut c.toolbar_disabled};
            let old=*dst;*dst=lp;Ok(old)
        },
        0x435=>Ok(c.toolbar_hot),
        0x437=>Ok(c.toolbar_disabled),
        0x414|0x444|0x415|0x443=>{
            if !c.toolbar_abi{return Err(87);}
            let insert=matches!(m.id,0x415|0x443);
            let count=if insert{1}else{wp as u32 as usize};
            let pos=if insert{wp as u32 as usize}else{b.len()};
            if count==0||pos>b.len()||b.len().checked_add(count).is_none_or(|n|n>256){return Ok(0);}
            let mut pending=alloc::vec::Vec::new();pending.try_reserve_exact(count).map_err(|_|8u32)?;
            for k in 0..count{pending.push(direct_toolbar_read(lp.checked_add(k as u64*32).ok_or(998u32)?,matches!(m.id,0x444|0x443))?);}
            b.try_reserve_exact(count).map_err(|_|8u32)?;
            for (k,v) in pending.into_iter().enumerate(){b.insert(pos+k,v);}
            Ok(1)
        },
        0x416=>{let k=wp as u32 as usize;if k>=b.len(){return Ok(0);}b.remove(k);Ok(1)},
        0x417=>{
            let Some(v)=b.get(wp as u32 as usize)else{return Ok(0);};
            let p=phys(lp,32,true).ok_or(998u32)?;ptr::write_bytes(p,0,32);
            ptr::write_unaligned(p.cast::<i32>(),v.image);ptr::write_unaligned(p.add(4).cast::<i32>(),v.command);
            *p.add(8)=v.state;*p.add(9)=v.style;ptr::write_unaligned(p.add(16).cast::<u64>(),v.data);
            ptr::write_unaligned(p.add(24).cast::<u64>(),v.string);Ok(1)
        },
        0x418=>Ok(b.len()as u64),
        0x419=>Ok(b.iter().position(|v|v.command==wp as i32).map_or(u32::MAX as u64,|n|n as u64)),
        0x401..=0x406|0x409..=0x40e|0x411|0x412=>{
            let Some(v)=b.iter_mut().find(|v|v.command==wp as i32)else{return Ok(if m.id==0x412{u32::MAX as u64}else{0});};
            if m.id==0x411{v.state=lp as u8;return Ok(1);}
            if m.id==0x412{return Ok(v.state as u64);}
            let bit=match m.id{0x401|0x409=>4,0x402|0x40a=>1,0x403|0x40b=>2,0x404|0x40c=>8,0x405|0x40d=>16,_=>128};
            if m.id>=0x409{return Ok((v.state&bit!=0)as u64);}
            if lp&0xffff!=0{v.state|=bit;}else{v.state&=!bit;}Ok(1)
        },
        0x41d|0x433|0x453|0x421=>{
            let target=if m.id==0x41d{Some(wp as u32 as usize)}else if m.id==0x433{b.iter().position(|v|v.command==wp as i32)}else{None};
            let width=(c.toolbar_size&0xffff)as i32;let height=(c.toolbar_size>>16)as i32;
            let mut x=0i32;let mut found=None;
            for (k,v) in b.iter().enumerate(){
                if v.state&8!=0{continue;}
                let bw=if v.style&1!=0{v.image.max(1)}else{width};
                if target==Some(k){found=Some([x,0,x+bw,height]);}
                x+=bw;
            }
            if matches!(m.id,0x41d|0x433){
                let Some(rect)=found else{return Ok(0);};let p=phys(lp,16,true).ok_or(998u32)?;direct_paint_write_rect(p,rect);return Ok(1);
            }
            if m.id==0x453{
                let p=phys(lp,8,true).ok_or(998u32)?;
                ptr::write_unaligned(p.cast::<i32>(),x);ptr::write_unaligned(p.add(4).cast::<i32>(),height);return Ok(1);
            }
            let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);let r=d.rect(m.hwnd).ok_or(1400u32)?;
            let parent_width=d.parent(m.hwnd).and_then(|h|d.rect(h)).map_or(x,|r|r[2]);
            let w=if d.long(m.hwnd,-16).unwrap_or(0)&4!=0{x}else{parent_width.max(0)};
            if !d.move_window(m.hwnd,r[0],r[1],w,height){return Err(87);}Ok(0)
        },
        _=>Err(120)
    }})();
    if result==Err(120){None}else{Some(result)}
}
unsafe fn direct_window_capacity_fixture(entry:u64)->bool{
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=d.register(b"Hi5CapacityWindow",entry)else{return false;};
    let mut handles=[0u64;crate::winwindow::WINDOW_LIMIT];
    for (i,h) in handles.iter_mut().enumerate(){
        let Some(v)=d.create_sync(atom,0,[0,0,10,10])else{return false;};
        *h=v;DIRECT_WINDOW_OWNERS[i]=(v,DIRECT_THREAD_CURRENT);
    }
    let mut ok=d.create_sync(atom,0,[0,0,10,10]).is_none()&&d.handle_at(crate::winwindow::WINDOW_LIMIT-1)==Some(handles[crate::winwindow::WINDOW_LIMIT-1]);
    for h in handles{ok&=direct_window_owner(h)==Some(DIRECT_THREAD_CURRENT)&&(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(h);}
    direct_prune_window_owners();ok&=DIRECT_WINDOW_OWNERS.iter().all(|v|v.0==0);
    direct_user_reset();ok
}
unsafe fn direct_toolbar_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,128,true)else{return false;};ptr::write_bytes(p,0,128);
    if direct_common_init(4)!=Ok(1){return false;}
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(a)=d.register(b"Hi5ToolbarFixture",entry)else{return false;};
    let Some(parent)=d.create_sync(a,0,[0,0,320,200])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(parent,DIRECT_THREAD_CURRENT);
    let Some(atom)=d.atom(b"ToolbarWindow32")else{return false;};
    let Ok(h)=direct_common_create(atom,[0,0,320,30],0,0x50000100,0,parent,1)else{return false;};
    let send=|id,wp,lp|direct_common_message(DirectMessage{hwnd:h,id,wparam:wp,lparam:lp},true);
    let Ok(tip)=send(0x423,0,0)else{return false;};
    let mut ok=tip!=0&&send(0x423,0,0)==Ok(tip)&&(&*ptr::addr_of!(DIRECT_DESKTOP)).class_name(tip).is_some_and(|v|v.eq_ignore_ascii_case(b"tooltips_class32"));
    ok&=send(0x41e,32,0)==Ok(0)&&send(0x41f,0,0x00180020)==Ok(1)&&send(0x43a,0,0)==Ok(0x00180020);
    ok&=send(0x420,0,0x00100010)==Ok(1)&&send(0x454,0,0x8)==Ok(0)&&send(0x455,0,0)==Ok(8);
    ok&=send(0x457,0,0x00040004)==Ok(0x00060007)&&send(0x456,0,0)==Ok(0x00040004);
    ptr::write_unaligned(p.add(4).cast::<i32>(),42);*p.add(8)=4;ptr::write_unaligned(p.add(24).cast::<u64>(),u64::MAX);
    ok&=send(0x444,1,at)==Ok(1)&&send(0x418,0,0)==Ok(1)&&send(0x419,42,0)==Ok(0);
    ok&=send(0x409,42,0)==Ok(1)&&send(0x401,42,0)==Ok(1)&&send(0x409,42,0)==Ok(0);
    ok&=send(0x411,42,4)==Ok(1)&&send(0x412,42,0)==Ok(4)&&send(0x417,0,at+32)==Ok(1)&&ptr::read_unaligned(p.add(36).cast::<i32>())==42;
    ok&=send(0x41d,0,at+64)==Ok(1)&&ptr::read_unaligned(p.add(72).cast::<i32>())==32;
    ok&=send(0x453,0,at+80)==Ok(1)&&ptr::read_unaligned(p.add(80).cast::<i32>())==32&&send(0x421,0,0)==Ok(0);
    ok&=send(0x416,0,0)==Ok(1)&&send(0x418,0,0)==Ok(0)&&send(0x424,1,0)==Err(1400);
    let Ok(bitmap)=direct_bitmap_create(32,16,32,0)else{return false;};
    ptr::write_unaligned(p.add(96).cast::<u64>(),0);ptr::write_unaligned(p.add(104).cast::<u64>(),bitmap);
    ok&=send(0x413,2,at+96)==Ok(0);
    let list=send(0x431,0,0).unwrap_or(0);
    ok&=(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).count(list)==Some(2)&&direct_gdi_call(271,bitmap,0,0)==Ok(1);
    ptr::write_unaligned(p.add(104).cast::<u64>(),0);
    ok&=send(0x413,2,at+96)==Ok(u32::MAX as u64);
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(parent);
    direct_prune_window_owners();ok&=(&*ptr::addr_of!(DIRECT_TOOLBAR_BUTTONS)).iter().all(|v|v.is_empty());
    direct_user_reset();ptr::write_bytes(p,0,128);ok
}
// Bounded x64 REBARBANDINFO state. Validate only fields selected by fMask.
unsafe fn direct_rebar_info(at:u64,wide:bool,get:bool,b:&mut DirectRebarBand)->Result<(),u32>{
    let p=phys(at,8,false).ok_or(998u32)?;
    let size=ptr::read_unaligned(p.cast::<u32>()) as usize;
    let mask=ptr::read_unaligned(p.add(4).cast::<u32>());
    if !matches!(size,76|80|108|112|128)||mask&!0xfff!=0{return Err(87);}
    let p=phys(at,size,get).ok_or(998u32)?;
    macro_rules! field {($bit:expr,$off:expr,$ty:ty,$member:ident)=>{
        if mask&$bit!=0{
            if size<$off+core::mem::size_of::<$ty>(){return Err(87);}
            if get{ptr::write_unaligned(p.add($off).cast::<$ty>(),b.$member);}
            else{b.$member=ptr::read_unaligned(p.add($off).cast::<$ty>());}
        }
    }}
    field!(1,8,u32,style);field!(2,12,u32,fore);field!(2,16,u32,back);
    field!(8,36,i32,image);field!(16,40,u64,child);
    field!(32,48,u32,minw);field!(32,52,u32,minh);
    field!(64,56,u32,width);field!(128,64,u64,bitmap);field!(256,72,u32,id);
    if size>=88{field!(32,76,u32,height);field!(32,80,u32,maxh);field!(32,84,u32,integral);}
    field!(512,88,u32,ideal);field!(1024,96,u64,param);field!(2048,104,u32,header);
    if mask&4!=0{
        let text=ptr::read_unaligned(p.add(24).cast::<u64>());
        if get{
            let cap=ptr::read_unaligned(p.add(32).cast::<u32>())as usize;
            if cap!=0{let n=b.len.min(cap-1);let step=if wide{2}else{1};
                let out=phys(text,(n+1)*step,true).ok_or(998u32)?;
                for k in 0..n{if wide{ptr::write_unaligned(out.add(k*2).cast::<u16>(),b.text[k]);}else{*out.add(k)=direct_format_convert(b.text[k],true,false)as u8;}}
                ptr::write_bytes(out.add(n*step),0,step);
            }
        }else{let (t,n)=direct_common_text(text,wide)?;b.text=t;b.len=n;}
    }
    if !get&&(b.minw>16384||b.minh>16384||b.width>16384||b.height>16384){return Err(87);}
    Ok(())
}
fn direct_rebar_rect(bands:&[DirectRebarBand],index:usize)->Option<[i32;4]>{
    let mut x=0i32;let mut y=0i32;let mut row=0i32;
    for (k,b) in bands.iter().enumerate(){
        if b.style&8!=0{if k==index{return Some([0,0,0,0]);}continue;}
        if b.style&1!=0&&x!=0{y+=row;x=0;row=0;}
        let w=b.width.max(b.minw) as i32;let h=b.height.max(b.minh) as i32;
        if k==index{return Some([x,y,x+w,y+h]);}
        x+=w;row=row.max(h);
    }None
}
unsafe fn direct_rebar_layout(hwnd:u64,bands:&[DirectRebarBand]){
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    for (k,b) in bands.iter().enumerate(){
        if b.child==0||desk.parent(b.child)!=Some(hwnd){continue;}
        if let Some(r)=direct_rebar_rect(bands,k){
            desk.show(b.child,b.style&8==0);
            if b.style&8==0{desk.move_window(b.child,r[0],r[1],r[2]-r[0],r[3]-r[1]);}
        }
    }
}
unsafe fn direct_rebar_message(i:usize,m:DirectMessage)->Option<Result<u64,u32>>{
    if !matches!(m.id,0x401|0x402|0x406|0x409|0x40a|0x40b|0x40c|0x40d|0x40e|0x410|0x41b|0x41c|0x41d|0x423|0x427|0x42c){return None;}
    let bands=&mut (*ptr::addr_of_mut!(DIRECT_REBAR_BANDS))[i];
    let k=m.wparam as u32 as usize;
    let result=(||->Result<u64,u32>{
        let mut changed=false;
        let v=match m.id{
            0x401|0x40a|0x406|0x40b=>{
                let insert=matches!(m.id,0x401|0x40a);
                let idx=if insert&&k==u32::MAX as usize{bands.len()}else{k};
                if insert&&(idx>bands.len()||bands.len()>=64)||!insert&&idx>=bands.len(){return Err(87);}
                let mut b=if insert{EMPTY_REBAR_BAND}else{bands[idx]};
                direct_rebar_info(m.lparam,matches!(m.id,0x40a|0x40b),false,&mut b)?;
                if b.child!=0{
                    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
                    if b.child==m.hwnd||d.rect(b.child).is_none()||d.is_child(b.child,m.hwnd)||bands.iter().enumerate().any(|(j,v)|v.child==b.child&&(insert||j!=idx)){return Err(1400);}
                    if d.parent(b.child)!=Some(m.hwnd){d.reparent(b.child,m.hwnd).ok_or(1400u32)?;}
                }
                if insert{bands.insert(idx,b);}else{bands[idx]=b;}
                changed=true;
                serial::line(if insert{"H5K: DIRECT_REBAR_BAND_INSERTED"}else{"H5K: DIRECT_REBAR_BAND_UPDATED"});1
            },
            0x41c|0x41d=>{let mut b=*bands.get(k).ok_or(87u32)?;direct_rebar_info(m.lparam,m.id==0x41c,true,&mut b)?;1},
            0x402=>{if k>=bands.len(){return Err(87);}bands.remove(k);changed=true;1},
            0x40c=>bands.len()as u64,
            0x410=>bands.iter().position(|b|b.id==m.wparam as u32).map(|v|v as u64).unwrap_or(u64::MAX),
            0x409=>{let r=direct_rebar_rect(bands,k).ok_or(87u32)?;let p=phys(m.lparam,16,true).ok_or(998u32)?;direct_paint_write_rect(p,r);1},
            0x40d|0x40e|0x41b=>{
                let mut rows=0u64;let mut y=-1i32;let mut height=0i32;let mut rowh=0i32;
                for (j,b) in bands.iter().enumerate(){if b.style&8!=0{continue;}let r=direct_rebar_rect(bands,j).unwrap_or([0;4]);
                    if r[1]!=y{rows+=1;y=r[1];}height=height.max(r[3]);if rows==k as u64+1{rowh=rowh.max(r[3]-r[1]);}}
                if m.id==0x40d{rows}else if m.id==0x40e{rowh as u64}else{height as u64}
            },
            0x423=>{let b=bands.get_mut(k).ok_or(87u32)?;if m.lparam!=0{b.style&=!8;}else{b.style|=8;}changed=true;1},
            0x427=>{let to=m.lparam as u32 as usize;if k>=bands.len()||to>=bands.len(){return Err(87);}let b=bands.remove(k);bands.insert(to,b);changed=true;1},
            0x42c=>{let w=m.lparam as u32;if w>16384{return Err(87);}bands.get_mut(k).ok_or(87u32)?.width=w;changed=true;1},
            _=>return Err(120)
        };
        if changed{direct_rebar_layout(m.hwnd,bands);}Ok(v)
    })();
    Some(match result{Ok(v)=>Ok(v),Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_REBAR_BAND_ERROR=",e as u64);Ok(0)}})
}
unsafe fn direct_rebar_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,32,true)else{return false;};ptr::write_bytes(p,0,32);
    if direct_common_init(0x400)!=Ok(1){return false;}
    let Some(a)=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).register(b"Hi5RebarFixture",entry)else{return false;};
    let Some(parent)=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).create_sync(a,0,[0,0,320,200])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(parent,DIRECT_THREAD_CURRENT);
    let Some(atom)=(&*ptr::addr_of!(DIRECT_DESKTOP)).atom(b"ReBarWindow32")else{return false;};
    let Ok(h)=direct_common_create(atom,[0,0,320,30],0,0x50000000,0,parent,1)else{return false;};
    let Ok(h2)=direct_common_create(atom,[0,30,320,30],0,0x50000000,0,parent,2)else{return false;};
    let Ok(list)=direct_image_list(526,16,16,0x21,0,2)else{return false;};
    let send=|hwnd,id|direct_common_message(DirectMessage{hwnd,id,wparam:0,lparam:at},true);
    let read=||ptr::read_unaligned(p.add(8).cast::<u64>());
    let mut ok=write32(at,16)&&write32(at+4,1)&&write64(at+8,list)
        &&send(h,0x404)==Ok(1)&&write64(at+8,0)&&send(h,0x403)==Ok(1)&&read()==list
        &&send(h2,0x403)==Ok(1)&&read()==0;
    ok&=write64(at+8,1)&&send(h,0x404)==Ok(0)&&send(h,0x403)==Ok(1)&&read()==list;
    ok&=write32(at,8)&&send(h,0x404)==Ok(0)&&write32(at,16)&&write32(at+4,2)&&send(h,0x404)==Ok(0);
    ok&=write32(at+4,0)&&write64(at+8,0)&&send(h,0x404)==Ok(1)&&write32(at+4,1)&&send(h,0x403)==Ok(1)&&read()==list;
    ok&=write64(at+8,0)&&send(h,0x404)==Ok(1)&&send(h,0x403)==Ok(1)&&read()==0;
    ok&=write64(at+8,list)&&send(h,0x404)==Ok(1)&&direct_image_list(527,list,0,0,0,0)==Ok(1)
        &&send(h,0x403)==Ok(1)&&read()==0;
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(parent);
    direct_prune_window_owners();direct_user_reset();ptr::write_bytes(p,0,32);direct_set_error(0);ok
}
unsafe fn direct_rebar_band_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,256,true)else{return false;};ptr::write_bytes(p,0,256);
    if direct_common_init(0x404)!=Ok(1){return false;}
    let Some(a)=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).register(b"Hi5BandFixture",entry)else{return false;};
    let Some(parent)=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).create_sync(a,0,[0,0,320,200])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(parent,DIRECT_THREAD_CURRENT);
    let Some(atom)=(&*ptr::addr_of!(DIRECT_DESKTOP)).atom(b"ReBarWindow32")else{return false;};
    let Ok(h)=direct_common_create(atom,[0,0,320,30],0,0x50000000,0,parent,1)else{return false;};
    let Some(t)=(&*ptr::addr_of!(DIRECT_DESKTOP)).atom(b"ToolbarWindow32")else{return false;};
    let Ok(child)=direct_common_create(t,[0,0,100,24],0,0x50000000,0,parent,2)else{return false;};
    let send=|id,wp,lp|direct_common_message(DirectMessage{hwnd:h,id,wparam:wp,lparam:lp},true);
    let mut ok=write32(at,128)&&write32(at+4,0x170)&&write64(at+40,child)&&write32(at+48,80)&&write32(at+52,24)&&write32(at+56,100)&&write32(at+72,42);
    ok&=send(0x40a,u64::MAX,at)==Ok(1)&&send(0x40c,0,0)==Ok(1)&&send(0x410,42,0)==Ok(0)
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).parent(child)==Some(h);
    ok&=write32(at+56,0)&&send(0x41c,0,at)==Ok(1)&&ptr::read_unaligned(p.add(56).cast::<u32>())==100;
    ok&=send(0x409,0,at+128)==Ok(1)&&ptr::read_unaligned(p.add(136).cast::<i32>())==100;
    ok&=send(0x42c,0,120)==Ok(1)&&send(0x41b,0,0)==Ok(24)&&send(0x423,0,0)==Ok(1)&&send(0x40d,0,0)==Ok(0)&&send(0x423,0,1)==Ok(1);
    ok&=write32(at+4,0x160)&&write32(at+56,50)&&write32(at+72,43)&&send(0x40a,u64::MAX,at)==Ok(1)&&send(0x427,1,0)==Ok(1)&&send(0x410,43,0)==Ok(0);
    ok&=send(0x402,0,0)==Ok(1)&&send(0x40c,0,0)==Ok(1)&&send(0x402,9,0)==Ok(0);
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(parent);
    direct_prune_window_owners();ok&=(&*ptr::addr_of!(DIRECT_REBAR_BANDS)).iter().all(|v|v.is_empty());
    direct_user_reset();ptr::write_bytes(p,0,256);direct_set_error(0);ok
}
unsafe fn direct_common_message(m:DirectMessage,wide:bool)->Result<u64,u32>{
    let i=(&*ptr::addr_of!(DIRECT_COMMON_WINDOWS)).iter().position(|v|v.hwnd==m.hwnd&&m.hwnd!=0).ok_or(1400u32)?;
    let name=(&*ptr::addr_of!(DIRECT_DESKTOP)).class_name(m.hwnd).ok_or(1400u32)?;
    let status=name.eq_ignore_ascii_case(b"msctls_statusbar32");
    let tab=name.eq_ignore_ascii_case(b"SysTabControl32");
    let toolbar=name.eq_ignore_ascii_case(b"ToolbarWindow32");
    let rebar=name.eq_ignore_ascii_case(b"ReBarWindow32");
    if rebar{if let Some(result)=direct_rebar_message(i,m){return result;}}
    if toolbar{if let Some(result)=direct_toolbar_message(i,m){if result.is_ok(){serial::metric("H5K: DIRECT_TOOLBAR_MESSAGE_OK=",m.id as u64);}return result;}}
    let c=&mut DIRECT_COMMON_WINDOWS[i];
    let items=&mut (*ptr::addr_of_mut!(DIRECT_TAB_ITEMS))[i];
    match m.id{
        0x000c=>{let (text,len)=direct_common_text(m.lparam,wide)?;c.text=text;c.len=len;Ok(1)},
        0x000d=>{let cap=m.wparam as u32 as usize;if cap==0{return Ok(0);}let n=c.len.min(cap-1);let step=if wide{2}else{1};let p=phys(m.lparam,(n+1)*step,true).ok_or(998u32)?;
            for i in 0..n{if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),c.text[i]);}else{*p.add(i)=direct_format_convert(c.text[i],true,false)as u8;}}ptr::write_bytes(p.add(n*step),0,step);Ok(n as u64)},
        0x000e=>Ok(c.len as u64),
        0x000a=>{c.enabled=m.wparam!=0;Ok(0)},
        0x0030=>{if m.wparam!=0&&!matches!((&*ptr::addr_of!(DIRECT_GDI)).get(m.wparam),Some(crate::compat_gdi::Object::Font{..})){return Err(6);}c.font=m.wparam;Ok(0)},
        0x0031=>Ok(c.font),
        0x2005=>{let old=c.unicode;c.unicode=m.wparam!=0;Ok(old as u64)},
        0x2006=>Ok(c.unicode as u64),
        // RB_GETBARINFO / RB_SETBARINFO: x64 REBARINFO is 16 bytes.
        // The image list is borrowed from the caller, not owned by the rebar.
        0x0403|0x0404 if rebar=>{
            let set=m.id==0x0404;
            let Some(p)=phys(m.lparam,16,false)else{direct_set_error(998);return Ok(0);};
            let size=ptr::read_unaligned(p.cast::<u32>());
            let mask=ptr::read_unaligned(p.add(4).cast::<u32>());
            if size!=16||mask&!1!=0{direct_set_error(87);return Ok(0);}
            if mask&1!=0{
                if set{
                    let list=ptr::read_unaligned(p.add(8).cast::<u64>());
                    if list!=0&&!(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).valid(list){direct_set_error(6);return Ok(0);}
                    c.images=list;
                }else{
                    let Some(out)=phys(m.lparam,16,true)else{direct_set_error(998);return Ok(0);};
                    ptr::write_unaligned(out.add(8).cast::<u64>(),c.images);
                }
            }
            serial::line(if set{"H5K: DIRECT_REBAR_BARINFO_SET"}else{"H5K: DIRECT_REBAR_BARINFO_GET"});
            Ok(1)
        },
        // TCM_SETEXTENDEDSTYLE returns the previous value; zero mask
        // replaces the full style word. Store flags per tab HWND. The
        // appearance and input effects of these flags are separate work.
        0x1334 if tab=>{let old=c.tab_ex;let mask=m.wparam as u32;let style=m.lparam as u32;
            c.tab_ex=if mask==0{style}else{(old&!mask)|(style&mask)};
            serial::line("H5K: DIRECT_TAB_EXTENDED_STYLE_SET");
            serial::metric("H5K: DIRECT_TAB_EXTENDED_STYLE=",c.tab_ex as u64);Ok(old as u64)},
        0x1335 if tab=>Ok(c.tab_ex as u64),
        // TCM_SETITEMSIZE: LPARAM packs width and height in two WORDs.
        // Keep logical requested dimensions per control and return the previous
        // packed size; defaults are provisional until font-aware layout exists.
        0x1329 if tab=>{
            let old=c.tab_item_size;c.tab_item_size=m.lparam as u32;
            serial::line("H5K: DIRECT_TAB_ITEM_SIZE_SET");
            serial::metric("H5K: DIRECT_TAB_ITEM_SIZE_HWND=",m.hwnd);
            serial::metric("H5K: DIRECT_TAB_ITEM_SIZE_PREVIOUS=",old as u64);
            serial::metric("H5K: DIRECT_TAB_ITEM_SIZE_VALUE=",c.tab_item_size as u64);
            Ok(old as u64)
        },
        // TCM_SETPADDING packs horizontal and vertical margins in LPARAM;
        // the documented message has no return value.
        0x132b if tab=>{
            c.tab_padding=m.lparam as u32;
            serial::line("H5K: DIRECT_TAB_PADDING_SET");
            serial::metric("H5K: DIRECT_TAB_PADDING_HWND=",m.hwnd);
            serial::metric("H5K: DIRECT_TAB_PADDING_VALUE=",c.tab_padding as u64);
            Ok(0)
        },
        // TCM_GETTOOLTIPS and TCM_SETTOOLTIPS use actual HWND associations.
        0x132d if tab=>Ok(c.tab_tooltip),
        0x132e if tab=>{
            let h=m.wparam;
            if h!=0&&!(&*ptr::addr_of!(DIRECT_DESKTOP)).class_name(h).is_some_and(|n|n.eq_ignore_ascii_case(b"tooltips_class32")){return Err(1400);}
            c.tab_tooltip=h;
            serial::line("H5K: DIRECT_TAB_TOOLTIP_SET");
            serial::metric("H5K: DIRECT_TAB_TOOLTIP_HWND=",h);
            Ok(0)
        },
        // TCM_SETMINTABWIDTH: -1 restores the default; return prior setting.
        0x1331 if tab=>{
            let width=m.lparam as i32;
            if width < -1{return Err(87);}
            let old=c.tab_min_width;c.tab_min_width=width;
            serial::line("H5K: DIRECT_TAB_MIN_WIDTH_SET");
            Ok(old as i64 as u64)
        },
        0x1304 if tab=>Ok(items.len() as u64),
        // TCM_GETITEM/SETITEM/INSERTITEM have distinct A/W message IDs.
        0x1305|0x133c if tab=>{
            let Some(item)=items.get(m.wparam as u32 as usize).copied()else{return Ok(0);};
            direct_tab_write_item(m.lparam,m.id==0x133c,item)?;Ok(1)
        },
        0x1306|0x133d if tab=>{
            let Some(item)=items.get_mut(m.wparam as u32 as usize)else{return Ok(0);};
            *item=direct_tab_read_item(m.lparam,m.id==0x133d,*item)?;Ok(1)
        },
        0x1307|0x133e if tab=>{
            let index=m.wparam as i32;
            if index<0||items.len()>=128{return Ok(u64::MAX);}
            let item=direct_tab_read_item(m.lparam,m.id==0x133e,EMPTY_TAB_ITEM)?;
            items.try_reserve(1).map_err(|_|8u32)?;
            let index=(index as usize).min(items.len());items.insert(index,item);
            if c.tab_selected<0{c.tab_selected=0;}else if index as i32<=c.tab_selected{c.tab_selected+=1;}
            serial::line("H5K: DIRECT_TAB_ITEM_INSERTED");Ok(index as u64)
        },
        0x1308 if tab=>{
            let index=m.wparam as u32 as usize;if index>=items.len(){return Ok(0);}
            items.remove(index);
            if items.is_empty(){c.tab_selected=-1;}else if (index as i32)<c.tab_selected{c.tab_selected-=1;}else if c.tab_selected>=items.len()as i32{c.tab_selected=items.len()as i32-1;}
            Ok(1)
        },
        0x1309 if tab=>{items.clear();c.tab_selected=-1;Ok(1)},
        0x130a if tab=>{
            let (_,r)=direct_tab_layout(c,items,Some(m.wparam as u32 as usize))?;
            let Some(r)=r else{serial::line("H5K: DIRECT_TAB_ITEM_RECT_EMPTY");return Ok(0);};
            let p=phys(m.lparam,16,true).ok_or(998u32)?;
            for(k,v)in r.iter().enumerate(){ptr::write_unaligned(p.add(k*4).cast::<i32>(),*v);}
            serial::line("H5K: DIRECT_TAB_ITEM_RECT_OK");Ok(1)
        },
        0x130b if tab=>Ok(c.tab_selected as i64 as u64),
        0x130c if tab=>{
            let index=m.wparam as i32;if index < -1||index>=items.len()as i32{return Ok(u64::MAX);}
            let old=c.tab_selected;c.tab_selected=index;Ok(old as i64 as u64)
        },
        0x132c if tab=>{
            let (rows,_)=direct_tab_layout(c,items,None)?;
            serial::line("H5K: DIRECT_TAB_ROW_COUNT_OK");
            serial::metric("H5K: DIRECT_TAB_ROW_COUNT=",rows);
            Ok(rows)
        },
        0x1302 if tab=>Ok(c.images),
        0x0431 if toolbar=>if m.wparam==0{Ok(c.images)}else{Err(50)},
        0x1303 if tab=>{if m.lparam!=0&&!(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).valid(m.lparam){return Err(6);}let old=c.images;c.images=m.lparam;Ok(old)},
        0x0430 if toolbar=>{if m.wparam!=0{return Err(50);}if m.lparam!=0&&!(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).valid(m.lparam){return Err(6);}let old=c.images;c.images=m.lparam;Ok(old)},
        0x0404 if status=>{
            let n=m.wparam as u32 as usize;if n==0||n>16{return Ok(0);}
            let mut parts=[0i32;16];
            let p=phys(m.lparam,n*4,false).ok_or(998u32)?;
            for i in 0..n{parts[i]=ptr::read_unaligned(p.add(i*4).cast::<i32>());}
            // Retain signed right edges during initial zero-width layout.
            // Clamp only when computing the visible rectangle, not on storage.
            c.parts=parts;c.nparts=n;
            serial::line("H5K: DIRECT_STATUS_PARTS_SET");
            serial::metric("H5K: DIRECT_STATUS_PART_COUNT=",n as u64);
            Ok(1)
        },
        0x0406 if status=>{
            let n=(m.wparam as u32 as usize).min(c.nparts);
            if n>0{let p=phys(m.lparam,n*4,true).ok_or(998u32)?;for i in 0..n{ptr::write_unaligned(p.add(i*4).cast::<i32>(),c.parts[i]);}}Ok(c.nparts as u64)
        },
        0x0407 if status=>{
            let p=phys(m.lparam,12,true).ok_or(998u32)?;
            for (i,v) in [1i32,1,2].iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<i32>(),*v);}
            Ok(1)
        },
        0x0408 if status=>{
            let h=m.wparam as i32;if !(0..=4096).contains(&h){return Ok(0);}
            c.status_min_height=h;serial::line("H5K: DIRECT_STATUS_MIN_HEIGHT_SET");Ok(0)
        },
        0x040a if status=>{
            let index=m.wparam as u32 as usize;if index>=c.nparts{return Ok(0);}
            let r=(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(m.hwnd).ok_or(1400u32)?;
            let w=r[2].max(0);let h=r[3].max(0);
            let edge=|i:usize|if c.parts[i]==-1{w}else{c.parts[i].clamp(0,w)};
            let left=if index==0{0}else{edge(index-1)};
            let right=edge(index).max(left);
            let p=phys(m.lparam,16,true).ok_or(998u32)?;
            direct_paint_write_rect(p,[left,0,right,h]);Ok(1)
        },
        0x0005|0x0018|0x0046|0x0047|0x031a=>Ok(0),
        _=>{serial::metric("H5K: DIRECT_COMMON_MESSAGE_UNSUPPORTED=",m.id as u64);Err(120)}
    }
}
unsafe fn direct_common_fixture(entry:u64)->bool{
    let at=STACK+0x2100;let Some(p)=phys(at,128,true)else{return false;};ptr::write_bytes(p,0,128);
    let saved=DIRECT_API_CALLS;
    let mut ok=write32(at,8)&&write32(at+4,4|8)&&direct_common_api(522,at)==Ok(1)
        &&direct_common_api(522,at)==Ok(1)&&DIRECT_COMMON_MASK==12
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).atom(b"SysTabControl32").is_some()
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).atom(b"SysTreeView32").is_none()
        &&write32(at+4,0x10000)&&direct_common_api(522,at)==Err(87)
        &&write32(at,7)&&direct_common_api(522,at)==Err(87)
        &&direct_common_api(522,0)==Err(998);
    let Some(parent_atom)=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).register(b"Hi5CommonFixture",entry)else{return false;};
    let Some(parent)=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).create_sync(parent_atom,0,[0,0,320,200])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(parent,DIRECT_THREAD_CURRENT);
    let Some(atom)=(&*ptr::addr_of!(DIRECT_DESKTOP)).atom(b"msctls_statusbar32")else{return false;};
    let Ok(h)=direct_common_create(atom,[0,170,320,30],0,0x50000000,0,parent,7)else{return false;};
    let msg=|id,wparam,lparam|DirectMessage{hwnd:h,id,wparam,lparam};
    ok&=direct_window_owner(h)==Some(DIRECT_THREAD_CURRENT)
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).dialog_item(parent,7)==Some(h)
        &&write32(at,80)&&write32(at+4,u32::MAX)
        &&direct_common_message(msg(0x404,2,at),true)==Ok(1)
        &&direct_common_message(msg(0x406,2,at+16),true)==Ok(2)
        &&ptr::read_unaligned(p.add(16).cast::<u32>())==80
        &&write32(at,(-10i32)as u32)&&write32(at+4,0)
        &&direct_common_message(msg(0x404,2,at),true)==Ok(1)
        &&direct_common_message(msg(0x406,2,at+16),true)==Ok(2)
        &&ptr::read_unaligned(p.add(16).cast::<i32>())==-10
        &&direct_common_message(msg(0x404,0,0),true)==Ok(0)
        &&direct_common_message(msg(0x407,0,at+32),true)==Ok(1)
        &&ptr::read_unaligned(p.add(40).cast::<u32>())==2
        &&direct_common_message(msg(0x408,24,0),true)==Ok(0)
        &&(&*ptr::addr_of!(DIRECT_COMMON_WINDOWS)).iter().any(|v|v.hwnd==h&&v.status_min_height==24)
        &&direct_common_message(msg(0x40a,0,at+48),true)==Ok(1)
        &&ptr::read_unaligned(p.add(56).cast::<i32>())==0
        &&direct_common_message(msg(0x40a,2,at+48),true)==Ok(0)
        &&direct_common_message(msg(0x2005,0,0),true)==Ok(1)
        &&direct_common_message(msg(0x2006,0,0),true)==Ok(0)
        &&direct_common_message(msg(0x7fff,0,0),true)==Err(120)
        &&direct_api("COMCTL32.dll","InitCommonControlsEx")==Some(522)
        &&direct_api("USER32.dll","InitCommonControlsEx").is_none();
    let Some(tab)=(&*ptr::addr_of!(DIRECT_DESKTOP)).atom(b"SysTabControl32")else{return false;};
    let Ok(t)=direct_common_create(tab,[0,0,320,30],0,0x50000000,0,parent,8)else{return false;};
    let Ok(t2)=direct_common_create(tab,[0,30,80,30],0,0x50000600,0,parent,9)else{return false;};
    let Some(tip_atom)=(&*ptr::addr_of!(DIRECT_DESKTOP)).atom(b"tooltips_class32")else{return false;};
    let Ok(tip)=direct_common_create(tip_atom,[0,0,20,20],0,0x50000000,0,parent,10)else{return false;};
    let tm=|id,wparam,lparam|DirectMessage{hwnd:t,id,wparam,lparam};
    ok&=direct_common_message(tm(0x1335,0,0),true)==Ok(0)
        &&direct_common_message(tm(0x1334,0,3),true)==Ok(0)
        &&direct_common_message(tm(0x1335,0,0),true)==Ok(3)
        &&direct_common_message(tm(0x1334,1,0),true)==Ok(3)
        &&direct_common_message(tm(0x1335,0,0),true)==Ok(2)
        &&direct_common_message(tm(0x1334,0,1),true)==Ok(2)
        &&direct_common_message(tm(0x1335,0,0),true)==Ok(1)
        &&direct_common_message(DirectMessage{hwnd:t2,id:0x1335,wparam:0,lparam:0},true)==Ok(0)
        &&direct_common_message(tm(0x1329,0,0x001e0078),true)==Ok(0x00180060)
        &&direct_common_message(tm(0x1329,0,0x002800a0),false)==Ok(0x001e0078)
        &&direct_common_message(DirectMessage{hwnd:t2,id:0x1329,wparam:0,lparam:0x00200050},true)==Ok(0x00180060)
        &&direct_common_message(tm(0x1329,0,0x00140040),true)==Ok(0x002800a0)
        &&direct_common_message(tm(0x132b,0,0x00040009),true)==Ok(0)
        &&direct_common_message(tm(0x132b,0,0x00020007),false)==Ok(0)
        &&(&*ptr::addr_of!(DIRECT_COMMON_WINDOWS)).iter().any(|v|v.hwnd==t&&v.tab_padding==0x00020007)
        &&(&*ptr::addr_of!(DIRECT_COMMON_WINDOWS)).iter().any(|v|v.hwnd==t2&&v.tab_padding==0x00030006)
        &&direct_common_message(tm(0x132d,0,0),true)==Ok(0)
        &&direct_common_message(tm(0x132e,tip,0),true)==Ok(0)
        &&direct_common_message(tm(0x132d,0,0),true)==Ok(tip)
        &&direct_common_message(DirectMessage{hwnd:t2,id:0x132d,wparam:0,lparam:0},true)==Ok(0)
        &&direct_common_message(tm(0x132e,h,0),true)==Err(1400)
        &&direct_common_message(tm(0x132d,0,0),true)==Ok(tip)
        &&direct_common_message(tm(0x132e,0,0),true)==Ok(0)
        &&direct_common_message(tm(0x132d,0,0),true)==Ok(0)
        &&direct_common_message(tm(0x1331,0,32),true)==Ok(u64::MAX)
        &&direct_common_message(tm(0x1331,0,u64::MAX),true)==Ok(32)
        &&direct_common_message(tm(0x1331,0,0xfffffffe),true)==Err(87)
        &&direct_common_message(msg(0x132b,0,0),true)==Err(120)
        &&direct_common_message(msg(0x1329,0,1),true)==Err(120)
        &&direct_common_message(msg(0x1334,0,1),true)==Err(120)
        &&direct_common_message(tm(0x7fff,0,0),true)==Err(120);
    let tm2=|id,wparam,lparam|DirectMessage{hwnd:t2,id,wparam,lparam};
    ptr::write_bytes(p,0,128);
    // TCIF_TEXT|TCIF_IMAGE|TCIF_PARAM, x64 structure plus a UTF-16 label.
    ok&=write32(at,11)&&write64(at+16,at+64)&&write32(at+28,u32::MAX)&&write64(at+32,0x12345678)
        &&write32(at+64,65)
        &&direct_common_message(tm(0x132c,0,0),true)==Ok(0)
        &&direct_common_message(tm(0x130a,0,at+48),true)==Ok(0)
        &&direct_common_message(tm2(0x133e,0,at),true)==Ok(0)
        &&direct_common_message(tm2(0x133e,1,at),true)==Ok(1)
        &&direct_common_message(tm2(0x1304,0,0),true)==Ok(2)
        &&direct_common_message(tm2(0x132c,0,0),true)==Ok(2)
        &&direct_common_message(tm2(0x130a,1,at+48),true)==Ok(1)
        &&ptr::read_unaligned(p.add(52).cast::<i32>())==34
        &&direct_common_message(tm2(0x130b,0,0),true)==Ok(0)
        &&direct_common_message(tm2(0x130c,1,0),true)==Ok(0)
        &&direct_common_message(tm2(0x130b,0,0),true)==Ok(1)
        &&write32(at+24,8)&&write64(at+16,at+80)&&write64(at+32,0)
        &&direct_common_message(tm2(0x133c,0,at),true)==Ok(1)
        &&ptr::read_unaligned(p.add(80).cast::<u16>())==65
        &&ptr::read_unaligned(p.add(32).cast::<u64>())==0x12345678
        &&direct_common_message(tm2(0x1308,0,0),true)==Ok(1)
        &&direct_common_message(tm2(0x130b,0,0),true)==Ok(0)
        &&direct_common_message(tm2(0x132c,0,0),true)==Ok(1)
        &&direct_common_message(tm2(0x1309,0,0),true)==Ok(1)
        &&direct_common_message(tm2(0x132c,0,0),true)==Ok(0)
        &&direct_common_message(tm(0x1304,0,0),true)==Ok(0)
        &&direct_common_message(msg(0x132c,0,0),true)==Err(120);
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(parent);
    direct_prune_window_owners();ok&=DIRECT_COMMON_WINDOWS.iter().all(|v|v.hwnd==0)
        &&(&*ptr::addr_of!(DIRECT_TAB_ITEMS)).iter().all(|v|v.is_empty());
    direct_user_reset();DIRECT_API_CALLS=saved;ptr::write_bytes(p,0,128);ok
}
unsafe fn direct_register_class(at:u64,ex:bool)->Result<u64,u32>{
    let size=if ex{80}else{72};
    let p=phys(at,size,false).ok_or(998u32)?;
    if ex&&ptr::read_unaligned(p.cast::<u32>())!=80{return Err(87);}
    let read64=|off:usize|ptr::read_unaligned(p.add(off).cast::<u64>());
    let proc=read64(8);
    if proc==0||!direct_callback_valid(proc){return Err(87);}
    let cls=ptr::read_unaligned(p.add(16).cast::<i32>());
    let wnd=ptr::read_unaligned(p.add(20).cast::<i32>());
    if cls<0||wnd<0||cls>4096||wnd>4096{return Err(87);}
    let module=read64(24);
    if module!=DIRECT_BASE{return Err(87);}
    let menu_id=if read64(56)==0{0}else{direct_resource_id(read64(56),true)?};
    let mut name=[0u8;65];
    let n=read_ascii(read64(64),true,&mut name).ok_or(87u32)?;
    if n==0||n>64{return Err(87);}
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    if desk.atom(&name[..n]).is_some(){return Err(1410);}
    let atom=desk.register(&name[..n],proc).ok_or(8u32)?;
    DIRECT_CLASS_MENU_IDS[atom as usize-1]=menu_id;
    let info=&mut DIRECT_CLASS_INFO[atom as usize-1];
    info.fill(0);ptr::copy_nonoverlapping(p,info.as_mut_ptr(),size);
    serial::write("H5K: DIRECT_USER32_CLASS|");serial::line(core::str::from_utf8(&name[..n]).unwrap_or("?"));
    Ok(atom as u64)
}
unsafe fn direct_user_call(id:usize,x:u64,y:u64)->Result<u64,u32>{
    use crate::compat_dc::{self as dc,Target};
    let owner=DIRECT_THREAD_CURRENT as u32+1;
    let t=&mut *ptr::addr_of_mut!(DIRECT_DC);
    let (width,height)=DIRECT_DISPLAY;
    match id{
        296=>{
            if width==0||height==0{return Err(50);}
            let target=if x==0{Target::Screen}else if (&*ptr::addr_of!(DIRECT_DESKTOP)).rect(x).is_some(){Target::Window(x)}else{return Err(1400);};
            t.create(target,owner).ok_or(8u32)
        },
        297=>{
            let target=if x==0{Target::Screen}else{Target::Window(x)};
            if t.release(y,owner,target){(&mut *ptr::addr_of_mut!(FULL2_DCS)).retain(|v|v.h!=y);Ok(1)}else{Err(6)}
        },
        298=>dc::system_color(x as u32).map(|v|v as u64).ok_or(87u32),
        299=>match x as i32{0|78=>Ok(width as u64),1|79=>Ok(height as u64),76|77=>Ok(0),80=>Ok((width!=0&&height!=0)as u64),_=>Err(50)},
        300|301=>direct_register_class(x,id==301),
        302=>{
            let _=t.get(x,owner).ok_or(6u32)?;
            dc::caps(width,height,y as i32).map(|v|v as u64).ok_or(50u32)
        },
        303=>{
            if width==0||height==0{return Err(50);}
            if x!=0&&t.get(x,owner).is_none(){return Err(6);}
            t.create(Target::Memory,owner).ok_or(8u32)
        },
        304=>if t.release(x,owner,Target::Memory){(&mut *ptr::addr_of_mut!(FULL2_DCS)).retain(|v|v.h!=x);Ok(1)}else{Err(6)},
        305=>{
            if y==BITMAP_BASE||direct_bitmap_index(y).is_some(){
                let old=t.get(x,owner).ok_or(6u32)?;
                if old.target!=Target::Memory{return Err(87);}
                if y!=BITMAP_BASE&&old.state.bitmap!=y&&t.selected(y){return Err(170);}
                t.get_mut(x,owner).ok_or(6u32)?.state.bitmap=if y==BITMAP_BASE{0}else{y};
                return Ok(if old.state.bitmap==0{BITMAP_BASE}else{old.state.bitmap});
            }
            t.select(x,owner,y,&*ptr::addr_of!(DIRECT_GDI)).ok_or(6u32)
        },
        306..=311=>{
            let dc=t.get_mut(x,owner).ok_or(6u32)?;
            let v=y as u32;
            let (slot,value)=match id{
                306=>(&mut dc.state.text,v&0xffffff),
                307=>(&mut dc.state.background,v&0xffffff),
                308=>{if !matches!(v,1|2){return Err(87);}(&mut dc.state.mode,v)},
                309=>{if v&!0x11f!=0||v&6==2||v&24==16{return Err(87);}(&mut dc.state.align,v)},
                310=>{if !(1..=16).contains(&v){return Err(87);}(&mut dc.state.rop,v)},
                311=>return Ok(dc.state.rop as u64),
                _=>return Err(87)
            };
            let old=*slot;*slot=value;Ok(old as u64)
        },
        _=>Err(87)
    }
}
unsafe fn direct_user_fixture(entry:u64)->bool{
    if !crate::compat_dc::self_test(){return false;}
    let (w,h)=DIRECT_DISPLAY;if w==0||h==0{return false;}
    let dc=match direct_user_call(296,0,0){Ok(v)=>v,Err(_)=>return false};
    let mem=match direct_user_call(303,dc,0){Ok(v)=>v,Err(_)=>return false};
    let brush=match direct_gdi_call(268,0x123456,0,0){Ok(v)=>v,Err(_)=>return false};
    let mut ok=direct_user_call(302,dc,8)==Ok(w as u64)&&direct_user_call(302,dc,10)==Ok(h as u64)
        &&direct_user_call(302,dc,88)==Ok(96)&&direct_user_call(302,1,88)==Err(6)
        &&direct_user_call(305,mem,brush)==Ok(crate::compat_gdi::Store::stock_handle(0).unwrap())
        &&direct_gdi_call(271,brush,0,0)==Err(170)
        &&direct_user_call(306,mem,0xaabbcc)==Ok(0)
        &&direct_user_call(306,mem,0x112233)==Ok(0xaabbcc)
        &&direct_user_call(297,0,mem)==Err(6)&&direct_user_call(304,dc,0)==Err(6)
        &&direct_user_call(304,mem,0)==Ok(1)&&direct_gdi_call(271,brush,0,0)==Ok(1)
        &&direct_user_call(297,0,dc)==Ok(1)&&direct_user_call(297,0,dc)==Err(6);
    let at=STACK+0x2800;let name=at+96;
    let Some(p)=phys(at,160,true)else{return false;};
    ptr::write_bytes(p,0,160);
    for(i,c)in "Hi5FixtureClass".encode_utf16().enumerate(){ptr::write_unaligned(p.add(96+i*2).cast::<u16>(),c);}
    ok&=write32(at,80)&&write64(at+8,entry)&&write64(at+24,DIRECT_BASE)&&write64(at+64,name)
        &&direct_user_call(301,at,0)==Ok(1)&&direct_user_call(301,at,0)==Err(1410)
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).class_proc(1)==Some(entry);
    ptr::write_bytes(p,0,160);
    direct_user_reset();direct_set_error(0);ok
}


// Bounded lstr* compatibility: all source/destination spans validated,
// preserve raw ANSI bytes and UTF-16 code units without lossy conversion.
unsafe fn direct_lstr(id:usize,x:u64,y:u64,z:u64)->Result<u64,u32>{
    let wide=id%2==1;let step=if wide{2usize}else{1};
    if id==316||id==317{return if x==0{Ok(0)}else{c_len(x,wide).map(|n|n as u64).ok_or(998)};}
    if id==318||id==319{
        let n=c_len(x,wide).ok_or(998u32)?;let m=c_len(y,wide).ok_or(998u32)?;
        let p=phys(x,(n+1)*step,false).ok_or(998u32)?;let q=phys(y,(m+1)*step,false).ok_or(998u32)?;
        // Reuse locale-aware comparison for Unicode; narrow path retains
        // unsigned byte ordering for the currently supported ANSI strings.
        if wide{let r=direct_compare(x,u32::MAX as u64,y,u32::MAX as u64,false);return if r==0{Err(87)}else{Ok((r as i32-2)as u32 as u64)};}
        let a=core::slice::from_raw_parts(p,n);let b=core::slice::from_raw_parts(q,m);
        return Ok(match a.cmp(b){core::cmp::Ordering::Less=>u32::MAX as u64,core::cmp::Ordering::Equal=>0,core::cmp::Ordering::Greater=>1});
    }
    if x==0||y==0{return Err(998);}
    let bounded=id<=313;
    let limit=if bounded{let count=z as i32;if count<=0{return Ok(x);}if count>65536{return Err(87);}count as usize-1}else{65535};
    let mut n=0usize;
    while n<limit{
        let a=y.checked_add((n*step)as u64).ok_or(998u32)?;
        let p=phys(a,step,false).ok_or(998u32)?;
        if if wide{ptr::read_unaligned(p.cast::<u16>())==0}else{*p==0}{break;}
        n+=1;
    }
    if !bounded&&n==limit{
        let p=phys(y.checked_add((n*step)as u64).ok_or(998u32)?,step,false).ok_or(998u32)?;
        if if wide{ptr::read_unaligned(p.cast::<u16>())!=0}else{*p!=0}{return Err(87);}
    }
    let dst=phys(x,(n+1)*step,true).ok_or(998u32)?;
    if n!=0{let src=phys(y,n*step,false).ok_or(998u32)?;ptr::copy(src,dst,n*step);}
    ptr::write_bytes(dst.add(n*step),0,step);Ok(x)
}
// Legacy USER32 formatting has no destination-length argument. Enforce
// a conservative 1024-byte ceiling, validate every guest read, and commit
// the result only after the entire output span is writable.
unsafe fn direct_format_unit(at:u64,i:usize,wide:bool)->Result<u16,u32>{
    let step=if wide{2}else{1};
    let p=phys(at.checked_add((i*step)as u64).ok_or(998u32)?,step,false).ok_or(998u32)?;
    Ok(if wide{ptr::read_unaligned(p.cast::<u16>())}else{*p as u16})
}
fn direct_format_convert(c:u16,src_wide:bool,dst_wide:bool)->u16{
    if src_wide==dst_wide{return c;}
    if dst_wide{return direct_font_ansi(c as u8);}
    if c<128||(0xa0..=0xff).contains(&c){return c;}
    (0x80u8..=0x9f).find(|&v|direct_font_ansi(v)==c).map_or(b'?' as u16,|v|v as u16)
}
fn direct_format_push(out:&mut[u16],n:&mut usize,c:u16)->Result<(),u32>{
    if *n>=out.len()-1{return Err(122);}
    out[*n]=c;*n+=1;Ok(())
}
unsafe fn direct_format_arg(f:&Frame,list:Option<u64>,i:usize)->Result<u64,u32>{
    if i>=64{return Err(87);}
    if let Some(at)=list{
        let p=phys(at.checked_add(i as u64*8).ok_or(998u32)?,8,false).ok_or(998u32)?;
        return Ok(ptr::read_unaligned(p.cast::<u64>()));
    }
    if i==0{return Ok(f.r8);}if i==1{return Ok(f.r9);}
    let off=40+(i as u64-2)*8;
    let (lo,hi)=direct_thread_bounds();let at=f.rsp.checked_add(off).ok_or(998u32)?;
    if at<lo||at.checked_add(8).is_none_or(|v|v>hi){return Err(998);}
    arg(f,off).ok_or(998)
}
unsafe fn direct_format_api(id:usize,f:&Frame)->Result<u64,u32>{
    let wide=id==512||id==514;
    let list=if id>=514{Some(f.r8)}else{None};
    let mut buf=[0u16;1024];let cap=if wide{512}else{1024};let out=&mut buf[..cap];
    let mut fmt=[0u16;1024];let mut len=None;
    for i in 0..fmt.len(){let c=direct_format_unit(f.rdx,i,wide)?;if c==0{len=Some(i);break;}fmt[i]=c;}
    let fmt=&fmt[..len.ok_or(122u32)?];let(mut i,mut n,mut ai)=(0usize,0usize,0usize);
    while i<fmt.len(){
        let c=fmt[i];i+=1;if c!=37{direct_format_push(out,&mut n,c)?;continue;}
        if fmt.get(i)==Some(&37){i+=1;direct_format_push(out,&mut n,37)?;continue;}
        let(mut left,mut zero,mut alt)=(false,false,false);
        loop{match fmt.get(i).copied(){Some(45)=>left=true,Some(48)=>zero=true,Some(35)=>alt=true,_=>break}i+=1;}
        let mut width=0usize;
        while let Some(d @ 48..=57)=fmt.get(i).copied(){width=width*10+(d-48)as usize;if width>=cap{return Err(122);}i+=1;}
        let mut prec=None;
        if fmt.get(i)==Some(&46){i+=1;let mut p=0usize;while let Some(d @ 48..=57)=fmt.get(i).copied(){p=p*10+(d-48)as usize;if p>=cap{return Err(122);}i+=1;}prec=Some(p);}
        let mut size=0u8;
        match fmt.get(i).copied(){
            Some(104)=>{size=1;i+=1;},Some(108|119)=>{size=2;i+=1;},
            Some(73)=>{i+=1;size=3;if fmt.get(i..i+2)==Some(&[54,52]){i+=2;}else if fmt.get(i..i+2)==Some(&[51,50]){i+=2;size=2;}},
            _=>{}
        }
        let ty=*fmt.get(i).ok_or(87u32)?;i+=1;
        if !matches!(ty,99|67|115|83|100|105|117|120|88|112){return Err(50);}
        let v=direct_format_arg(f,list,ai)?;ai+=1;
        let mut field=[0u16;1024];let mut k=0usize;
        let mut sign=false;let mut prefix=0usize;let mut digits=0usize;
        let numeric=matches!(ty,100|105|117|120|88|112);
        if numeric{
            let signed=ty==100||ty==105;
            let bits=if ty==112||size==3{64}else if size==1{16}else{32};
            let val=if bits==64{v}else if bits==16{v&0xffff}else{v&0xffffffff};
            let sv=if bits==64{val as i64}else if bits==16{val as i16 as i64}else{val as i32 as i64};
            sign=signed&&sv<0;let mut mag=if signed{sv.unsigned_abs()}else{val};
            let radix=if matches!(ty,120|88|112){16}else{10};
            let mut rev=[0u16;64];
            loop{let d=(mag%radix)as u16;rev[digits]=if d<10{48+d}else{if ty==88||ty==112{65+d-10}else{97+d-10}};digits+=1;mag/=radix;if mag==0{break;}}
            if prec==Some(0)&&val==0{digits=0;}
            if sign{field[k]=45;k+=1;}
            if alt&&radix==16&&val!=0{field[k]=48;field[k+1]=if ty==88{88}else{120};k+=2;}
            prefix=k;
            let min_digits=prec.unwrap_or(if ty==112{16}else{0}).max(digits);
            for _ in digits..min_digits{direct_format_push(&mut field[..cap],&mut k,48)?;}
            for j in (0..digits).rev(){direct_format_push(&mut field[..cap],&mut k,rev[j])?;}
        }else{
            let src_wide=match size{1=>false,2=>true,_=>if ty==67||ty==83{!wide}else{wide}};
            if ty==99||ty==67{field[0]=direct_format_convert(if src_wide{v as u16}else{v as u8 as u16},src_wide,wide);k=1;}
            else if v==0{for &b in b"(null)".iter().take(prec.unwrap_or(6)){field[k]=b as u16;k+=1;}}
            else{
                let limit=prec.unwrap_or(cap);let mut ended=false;
                for j in 0..limit{
                    let c=direct_format_unit(v,j,src_wide)?;if c==0{ended=true;break;}
                    direct_format_push(&mut field[..cap],&mut k,direct_format_convert(c,src_wide,wide))?;
                }
                if prec.is_none()&&!ended{return Err(122);}
            }
        }
        let pad=width.saturating_sub(k);
        if !left&&!(numeric&&zero&&prec.is_none()){for _ in 0..pad{direct_format_push(out,&mut n,32)?;}}
        if !left&&numeric&&zero&&prec.is_none(){
            for &c in &field[..prefix]{direct_format_push(out,&mut n,c)?;}
            for _ in 0..pad{direct_format_push(out,&mut n,48)?;}
            for &c in &field[prefix..k]{direct_format_push(out,&mut n,c)?;}
        }else{for &c in &field[..k]{direct_format_push(out,&mut n,c)?;}}
        if left{for _ in 0..pad{direct_format_push(out,&mut n,32)?;}}
    }
    let step=if wide{2}else{1};let p=phys(f.rcx,(n+1)*step,true).ok_or(998u32)?;
    for (i,&c) in out[..=n].iter().enumerate(){if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),c);}else{*p.add(i)=c as u8;}}
    Ok(n as u64)
}
unsafe fn direct_format_fixture()->bool{
    let at=STACK+0x2100;let dst=at+128;let src=at+256;let sp=at+384;
    let Some(p)=phys(at,512,true)else{return false;};ptr::write_bytes(p,0,512);
    let put=|off:usize,t:&str|{for(i,c)in t.encode_utf16().chain(core::iter::once(0)).enumerate(){ptr::write_unaligned(p.add(off+i*2).cast::<u16>(),c);}};
    let eq=|t:&str|t.encode_utf16().chain(core::iter::once(0)).enumerate().all(|(i,c)|ptr::read_unaligned(p.add(128+i*2).cast::<u16>())==c);
    put(0,"%s %04d %#X %%");put(256,"Hi5");
    let mut f=Frame{rcx:dst,rdx:at,r8:src,r9:(-7i32)as u32 as u64,rsp:sp,..EMPTY_THREAD_FRAME};
    let mut ok=write64(sp+40,0x2a)&&direct_format_api(512,&f)==Ok(15)&&eq("Hi5 -007 0X2A %");
    put(0,"%I64u %.2s");f.r8=u64::MAX;f.r9=src;
    ok&=direct_format_api(512,&f)==Ok(23)&&eq("18446744073709551615 Hi");
    put(0,"%s:%u");f.r8=sp;
    ok&=write64(sp,src)&&write64(sp+8,42)&&direct_format_api(514,&f)==Ok(6)&&eq("Hi5:42");
    ptr::copy_nonoverlapping(b"%s:%02u\0".as_ptr(),p,8);
    ptr::copy_nonoverlapping(b"Hi5\0".as_ptr(),p.add(256),4);
    f.r8=src;f.r9=7;
    ok&=direct_format_api(513,&f)==Ok(6)&&core::slice::from_raw_parts(p.add(128),7)==b"Hi5:07\0";
    ok&=write64(sp,src)&&write64(sp+8,7);f.r8=sp;
    ok&=direct_format_api(515,&f)==Ok(6);
    put(0,"%n");f.r8=dst;
    ok&=direct_format_api(512,&f)==Err(50)&&*p.add(128)==b'H';
    put(0,"%999s");ok&=direct_format_api(512,&f)==Err(122);
    put(0,"%s");f.r8=0xffffffffffffffff;ok&=direct_format_api(512,&f)==Err(998);
    put(0,"x");f.rcx=0;ok&=direct_format_api(512,&f)==Err(998);
    ok&=direct_api("USER32.dll","wsprintfW")==Some(512)&&direct_api("KERNEL32.dll","wsprintfW").is_none();
    ptr::write_bytes(p,0,512);ok
}
unsafe fn direct_lstr_fixture()->bool{
    let a=STACK+0x2a00;let b=a+64;
    let Some(p)=phys(a,128,true)else{return false;};
    ptr::write_bytes(p,0xa5,128);
    ptr::copy_nonoverlapping(b"Hello\0".as_ptr(),p,6);
    let ok=direct_lstr(312,b,a,4)==Ok(b)&&core::slice::from_raw_parts(p.add(64),5)==b"Hel\0\xa5"
        &&direct_lstr(312,b,a,1)==Ok(b)&&*p.add(64)==0
        &&direct_lstr(312,b,a,0)==Ok(b)&&direct_lstr(312,b,1,4)==Err(998)
        &&direct_lstr(314,b,a,0)==Ok(b)&&direct_lstr(316,b,0,0)==Ok(5);
    let wide=[0x03b1u16,0x4e2d,0];
    for(i,c)in wide.iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*c);}
    let ok=ok&&direct_lstr(313,b,a,2)==Ok(b)&&ptr::read_unaligned(p.add(64).cast::<u16>())==0x03b1&&ptr::read_unaligned(p.add(66).cast::<u16>())==0
        &&direct_lstr(315,b,a,0)==Ok(b)&&direct_lstr(317,b,0,0)==Ok(2);
    ptr::write_bytes(p,0,128);ok
}
static mut DIRECT_STRING_OK:u64=0;
static mut DIRECT_WINDOW_OK:u64=0;
static mut DIRECT_WINDOW_FIXTURE:bool=false;
const DIRECT_WINDOW_RETURN:u64=DIRECT_GATE+2*16;
#[derive(Clone,Copy)]
struct DirectCreate{handle:u64,proc:u64,sp:u64,rip:u64,callback_sp:u64,at:u64,phase:u8,visible:bool,owned_menu:u64}
const DIRECT_EMPTY_CREATE:DirectCreate=DirectCreate{handle:0,proc:0,sp:0,rip:0,callback_sp:0,at:0,phase:0,visible:false,owned_menu:0};
static mut DIRECT_CREATES:[DirectCreate;8]=[DIRECT_EMPTY_CREATE;8];
static mut DIRECT_CREATE_DEPTH:usize=0;
unsafe fn direct_window_begin(f:&mut Frame,rect:[i32;4],class:u64,title:u64,style:u32,ex:u32,parent:u64,menu:u64,instance:u64,param:u64)->Result<(),u32>{
    if DIRECT_CREATE_DEPTH>=8{return Err(87);}
    let (caption,caption_len)=direct_common_text(title,true)?;
    let atom=if class>0&&class<=0xffff{class as u16}else{
        let mut name=[0u8;65];let n=read_ascii(class,true,&mut name).ok_or(87u32)?;
        (&*ptr::addr_of!(DIRECT_DESKTOP)).atom(&name[..n]).ok_or(1407u32)?
    };
    let proc=(&*ptr::addr_of!(DIRECT_DESKTOP)).class_proc(atom).ok_or(1407u32)?;
    if proc==DIRECT_COMMON_PROC{if instance!=0&&instance!=DIRECT_BASE&&instance!=DIRECT_COMCTL_HANDLE{return Err(87);}f.rax=direct_common_create(atom,rect,title,style,ex,parent,menu)?;DIRECT_API_CALLS+=1;return Ok(());}
    if instance!=DIRECT_BASE||proc==0||!direct_callback_valid(proc){return Err(87);}
    let (bottom,top)=direct_thread_bounds();
    let sp=f.rsp.checked_sub(184).map(|v|(v&!15)-8).ok_or(998u32)?;
    if sp<bottom||sp.checked_add(184).is_none_or(|v|v>top)||phys(sp,184,true).is_none(){return Err(998);}
    let at=sp+48;let p=phys(at,80,true).ok_or(998u32)?;
    ptr::write_bytes(p,0,80);
    for(i,v)in [param,instance,menu,parent].iter().enumerate(){ptr::write_unaligned(p.add(i*8).cast::<u64>(),*v);}
    for(i,v)in [rect[3],rect[2],rect[1],rect[0],style as i32].iter().enumerate(){ptr::write_unaligned(p.add(32+i*4).cast::<i32>(),*v);}
    ptr::write_unaligned(p.add(56).cast::<u64>(),title);ptr::write_unaligned(p.add(64).cast::<u64>(),class);ptr::write_unaligned(p.add(72).cast::<u32>(),ex);
    if !write64(sp,DIRECT_WINDOW_RETURN){return Err(998);}
    let top_level=parent==0&&style&0x40000000==0;
    let class_id=DIRECT_CLASS_MENU_IDS[atom as usize-1];
    let own_menu=top_level&&menu==0&&class_id!=0;
    let menu=if own_menu{direct_menu_load(instance,class_id)?}else{menu};
    if top_level&&menu!=0{
        let m=&*ptr::addr_of!(DIRECT_MENUS);
        if !m.valid(menu)||m.attached(menu)||direct_menu_in_use(menu,0){return Err(1401);}
    }
    ptr::write_unaligned(p.add(16).cast::<u64>(),menu);
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(h)=desk.create_sync(atom,parent,rect)else{if own_menu{(&mut *ptr::addr_of_mut!(DIRECT_MENUS)).destroy(menu);}return Err(1400);};
    if let Some(slot)=(&*ptr::addr_of!(DIRECT_WINDOW_OWNERS)).iter().position(|v|v.0==0){
        DIRECT_WINDOW_OWNERS[slot]=(h,DIRECT_THREAD_CURRENT);
        DIRECT_CAPTIONS[slot]=DirectCaption{hwnd:h,text:caption,len:caption_len};
        let info=&DIRECT_CLASS_INFO[atom as usize-1];
        let n=u32::from_le_bytes([info[20],info[21],info[22],info[23]])as usize;
        if n>4096{desk.discard_tree(h);if own_menu{(&mut *ptr::addr_of_mut!(DIRECT_MENUS)).destroy(menu);}direct_prune_window_owners();return Err(87);}
        DIRECT_WINDOW_EXTRA[slot]=DirectWindowExtra{hwnd:h,len:n,..EMPTY_WINDOW_EXTRA};
    }else{desk.discard_tree(h);if own_menu{(&mut *ptr::addr_of_mut!(DIRECT_MENUS)).destroy(menu);}return Err(8);}
    if !desk.configure(h,style&!0x10000000,ex,menu){desk.discard_tree(h);if own_menu{(&mut *ptr::addr_of_mut!(DIRECT_MENUS)).destroy(menu);}direct_prune_window_owners();return Err(1400);}
    DIRECT_CREATES[DIRECT_CREATE_DEPTH]=DirectCreate{handle:h,proc,sp:f.rsp,rip:f.rip,callback_sp:sp,at,phase:1,visible:style&0x10000000!=0,owned_menu:if own_menu{menu}else{0}};
    DIRECT_CREATE_DEPTH+=1;
    f.rsp=sp;f.rip=proc;f.rcx=h;f.rdx=0x81;f.r8=0;f.r9=at;Ok(())
}
// Bounded modeless dialog parser. Coordinates use fallback dialog base
// units; custom class callbacks, creation data and dialog navigation are
// separate work. Never manufacture handles for rejected templates.
struct DirectDialogChild{style:u32,ex:u32,id:u32,rect:[i32;4],class:[u8;64],class_len:usize,text:[u16;128],len:usize}
struct DirectDialogSpec{style:u32,ex:u32,rect:[i32;4],title:[u16;128],len:usize,children:alloc::vec::Vec<DirectDialogChild>}
fn direct_parse_dialog(b:&[u8])->Option<DirectDialogSpec>{
    let mut r=DialogReader{b,at:0};
    let ext=u16at(b,0)==Some(1)&&u16at(b,2)==Some(0xffff);
    let (style,ex)=if ext{r.at=4;r.dword()?;let e=r.dword()?;let s=r.dword()?;(s,e)}else{(r.dword()?,r.dword()?)};
    let n=r.word()? as usize;let rect=r.rect()?;
    if n>31||rect[2]<0||rect[3]<0{return None;}
    let (menu,mt)=r.field()?;let (class,ct)=r.field()?;let (ord,title)=r.field()?;
    if menu!=0||mt.len!=0||class!=0||ct.len!=0||ord!=0||title.len>=128{return None;}
    if style&0x40!=0{r.word()?;if ext{r.word()?;r.word()?;}let (font,_)=r.field()?;if font!=0{return None;}}
    let mut t=[0u16;128];t[..title.len].copy_from_slice(&title.buf[..title.len]);
    let mut children=alloc::vec::Vec::new();children.try_reserve_exact(n).ok()?;
    let scale=|q:[i32;4]|q.map(|v|v*3/2);
    for _ in 0..n{
        r.align()?;
        let (s,e)=if ext{r.dword()?;let e=r.dword()?;let s=r.dword()?;(s,e)}else{(r.dword()?,r.dword()?)};
        let q=r.rect()?;let id=if ext{r.dword()?}else{r.word()? as u32};
        let (kind,cl)=r.field()?;let (ord,text)=r.field()?;
        if q[2]<0||q[3]<0||ord!=0||text.len>=128{return None;}
        let mut name=[0u8;64];
        let k=if kind!=0{
            let v=match kind{0x80=>b"Button".as_slice(),0x81=>b"Edit",0x82=>b"Static",0x83=>b"ListBox",0x84=>b"ScrollBar",0x85=>b"ComboBox",_=>return None};
            name[..v.len()].copy_from_slice(v);v.len()
        }else{
            if cl.len==0||cl.len>64{return None;}
            for(i,&v)in cl.buf[..cl.len].iter().enumerate(){if !(32..127).contains(&v){return None;}name[i]=v as u8;}
            cl.len
        };
        if r.word()?!=0{return None;}
        let mut value=[0u16;128];value[..text.len].copy_from_slice(&text.buf[..text.len]);
        children.push(DirectDialogChild{style:s,ex:e,id,rect:scale(q),class:name,class_len:k,text:value,len:text.len});
    }
    Some(DirectDialogSpec{style,ex,rect:scale(rect),title:t,len:title.len,children})
}
unsafe fn direct_dialog_template(at:u64)->Result<DirectDialogSpec,u32>{
    if at==0{return Err(998);}
    if let Some(row)=(&*ptr::addr_of!(DIRECT_PE_RESOURCES)).iter().find(|v|v.module!=0&&v.module+v.rva as u64==at&&v.loaded){
        if row.len==0||row.len>65536{return Err(13);}
        let p=phys(at,row.len,false).ok_or(998u32)?;
        return direct_parse_dialog(core::slice::from_raw_parts(p,row.len)).ok_or(50);
    }
    // Also accept caller-owned copies, bounded to validated mapped pages.
    let mut bytes=alloc::vec::Vec::new();bytes.try_reserve_exact(16384).map_err(|_|8u32)?;
    let mut off=0usize;
    while off<16384{
        let v=at.checked_add(off as u64).ok_or(998u32)?;
        let n=(4096-(v as usize&4095)).min(16384-off);
        let Some(p)=phys(v,n,false)else{break;};
        bytes.extend_from_slice(core::slice::from_raw_parts(p,n));off+=n;
        if let Some(spec)=direct_parse_dialog(&bytes){return Ok(spec);}
    }
    Err(50)
}
unsafe fn direct_dialog_begin(f:&mut Frame,id:usize,module:u64,template:u64,parent:u64,proc:u64,param:u64)->Result<(),u32>{
    if module!=0&&module!=DIRECT_BASE{return Err(6);}
    if proc==0||!direct_callback_valid(proc)||DIRECT_CREATE_DEPTH>=8{return Err(87);}
    if parent!=0&&direct_window_owner(parent)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}
    let template=if id==548{
        let h=direct_pe_resource_api(540,module,template,5,0)?;
        let d=direct_pe_resource_api(542,module,h,0,0)?;direct_pe_resource_api(543,d,0,0,0)?
    }else{template};
    let spec=direct_dialog_template(template)?;
    if spec.style&0x40000000!=0&&parent==0{return Err(1400);}
    let (bottom,top)=direct_thread_bounds();
    let sp=f.rsp.checked_sub(96).map(|v|(v&!15)-8).ok_or(998u32)?;
    if sp<bottom||sp.checked_add(64).is_none_or(|v|v>top)||phys(sp,64,true).is_none()||!write64(sp,DIRECT_WINDOW_RETURN){return Err(998);}
    direct_common_init(0x4000)?;
    for c in &spec.children{
        let desk=&*ptr::addr_of!(DIRECT_DESKTOP);
        let a=desk.atom(&c.class[..c.class_len]).ok_or(1407u32)?;
        if desk.class_proc(a)!=Some(DIRECT_COMMON_PROC){return Err(50);}
    }
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let atom=desk.atom(b"#32770").or_else(||desk.register(b"#32770",proc)).ok_or(8u32)?;
    let owner=(&*ptr::addr_of!(DIRECT_WINDOW_OWNERS)).iter().position(|v|v.0==0).ok_or(8u32)?;
    let ci=(&*ptr::addr_of!(DIRECT_COMMON_WINDOWS)).iter().position(|v|v.hwnd==0).ok_or(8u32)?;
    let h=desk.create_sync(atom,parent,spec.rect).ok_or(8u32)?;
    if desk.set_proc(h,proc).is_none()||!desk.configure(h,spec.style&!0x10000000,spec.ex,0){desk.discard_tree(h);return Err(1400);}
    DIRECT_WINDOW_OWNERS[owner]=(h,DIRECT_THREAD_CURRENT);
    DIRECT_WINDOW_EXTRA[owner]=DirectWindowExtra{hwnd:h,len:32,..EMPTY_WINDOW_EXTRA};
    DIRECT_COMMON_WINDOWS[ci]=DirectCommonWindow{hwnd:h,len:spec.len,text:spec.title,..EMPTY_COMMON_WINDOW};
    let saved_windows=DIRECT_WINDOW_OK;let saved_common=DIRECT_COMMON_CREATED;
    let mut first=0;
    let result=(||->Result<(),u32>{
        for c in &spec.children{
            let a=(&*ptr::addr_of!(DIRECT_DESKTOP)).atom(&c.class[..c.class_len]).ok_or(1407u32)?;
            let child=direct_common_create(a,c.rect,0,c.style|0x40000000,c.ex,h,c.id as u64)?;
            let item=(&mut *ptr::addr_of_mut!(DIRECT_COMMON_WINDOWS)).iter_mut().find(|v|v.hwnd==child).ok_or(1400u32)?;
            item.text=c.text;item.len=c.len;
            if first==0&&c.style&0x00010000!=0&&c.style&0x08000000==0&&c.style&0x10000000!=0{first=child;}
        }
        Ok(())
    })();
    if let Err(e)=result{(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(h);direct_prune_window_owners();DIRECT_WINDOW_OK=saved_windows;DIRECT_COMMON_CREATED=saved_common;return Err(e);}
    DIRECT_CREATES[DIRECT_CREATE_DEPTH]=DirectCreate{handle:h,proc,sp:f.rsp,rip:f.rip,callback_sp:sp,at:id as u64,phase:3,visible:spec.style&0x10000000!=0,owned_menu:0};
    DIRECT_CREATE_DEPTH+=1;
    serial::metric("H5K: DIRECT_DIALOG_TEMPLATE_CHILDREN=",spec.children.len() as u64);
    serial::metric("H5K: DIRECT_DIALOG_HWND=",h);
    serial::line("H5K: DIRECT_DIALOG_INIT_ENTER");
    f.rsp=sp;f.rip=proc;f.rcx=h;f.rdx=0x110;f.r8=first;f.r9=param;Ok(())
}
unsafe fn direct_dialog_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let mut b=alloc::vec::Vec::new();
    let word=|b:&mut alloc::vec::Vec<u8>,v:u16|b.extend_from_slice(&v.to_le_bytes());
    let dword=|b:&mut alloc::vec::Vec<u8>,v:u32|b.extend_from_slice(&v.to_le_bytes());
    dword(&mut b,0);dword(&mut b,0);word(&mut b,1);
    for v in [0,0,100,50,0,0,68,0]{word(&mut b,v);}
    while b.len()%4!=0{b.push(0);}
    dword(&mut b,0x50000000);dword(&mut b,0);
    for v in [1,2,40,10,77,0xffff,0x82,65,0,0]{word(&mut b,v);}
    let Some(p)=phys(at,b.len(),true)else{return false;};ptr::copy_nonoverlapping(b.as_ptr(),p,b.len());
    let saved=DIRECT_API_CALLS;let mut f=Frame{rip:entry,rsp:TOP-40,..EMPTY_THREAD_FRAME};
    let mut ok=direct_parse_dialog(&b).is_some()&&direct_parse_dialog(&b[..b.len()-1]).is_none()
        &&direct_dialog_begin(&mut f,547,DIRECT_BASE,at,0,entry,0x1234).is_ok();
    let h=f.rcx;let sp=f.rsp;
    ok&=f.rdx==0x110&&f.r9==0x1234&&f.rip==entry&&DIRECT_CREATE_DEPTH==1;
    let child=(&*ptr::addr_of!(DIRECT_DESKTOP)).dialog_item(h,77).unwrap_or(0);
    ok&=child!=0&&(&*ptr::addr_of!(DIRECT_COMMON_WINDOWS)).iter().any(|v|v.hwnd==child&&v.len==1&&v.text[0]==65);
    f.rsp=sp+8;ok&=direct_window_return(&mut f,0)&&f.rax==h&&DIRECT_CREATE_DEPTH==0;
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(h);
    direct_prune_window_owners();direct_user_reset();DIRECT_API_CALLS=saved;ptr::write_bytes(p,0,b.len());ok
}
unsafe fn direct_window_return(f:&mut Frame,value:u64)->bool{
    if DIRECT_CREATE_DEPTH==0||f.cs!=0x23{return false;}
    let i=DIRECT_CREATE_DEPTH-1;let c=DIRECT_CREATES[i];
    if f.rsp!=c.callback_sp+8{return false;}
    if c.phase==3{
        DIRECT_CREATES[i]=DIRECT_EMPTY_CREATE;DIRECT_CREATE_DEPTH-=1;f.rsp=c.sp;f.rip=c.rip;
        let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
        if desk.rect(c.handle).is_none(){f.rax=0;return true;}
        if c.visible&&!desk.show(c.handle,true){desk.discard_tree(c.handle);direct_prune_window_owners();f.rax=0;direct_set_error(8);return true;}
        // FALSE from WM_INITDIALOG is valid, not a creation failure.
        f.rax=c.handle;DIRECT_WINDOW_OK+=1;DIRECT_API_CALLS+=1;
        serial::line("H5K: DIRECT_DIALOG_INIT_RETURNED");
        serial::write("H5K: DIRECT_DIALOG_GUEST_OK|");serial::line(DIRECT_NAMES[c.at as usize]);
        return true;
    }
    if c.phase==1&&value!=0{
        if !write64(c.callback_sp,DIRECT_WINDOW_RETURN){return false;}
        DIRECT_CREATES[i].phase=2;f.rsp=c.callback_sp;f.rip=c.proc;f.rcx=c.handle;f.rdx=1;f.r8=0;f.r9=c.at;
        if !DIRECT_WINDOW_FIXTURE{serial::line("H5K: DIRECT_WINDOW_NCCREATE_RETURNED");}return true;
    }
    let accepted=c.phase==2&&value as u32!=u32::MAX;
    DIRECT_CREATES[i]=DIRECT_EMPTY_CREATE;DIRECT_CREATE_DEPTH-=1;f.rsp=c.sp;f.rip=c.rip;
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    if accepted{
        if c.visible&&!desk.show(c.handle,true){desk.discard_tree(c.handle);if c.owned_menu!=0{(&mut *ptr::addr_of_mut!(DIRECT_MENUS)).destroy(c.owned_menu);}direct_prune_window_owners();f.rax=0;direct_set_error(8);return true;}
        f.rax=c.handle;DIRECT_WINDOW_OK+=1;
        if !DIRECT_WINDOW_FIXTURE{serial::line("H5K: DIRECT_WINDOW_CREATE_RETURNED");}
        if !DIRECT_WINDOW_FIXTURE{serial::line("H5K: CHROME64_API_COMPLETED|USER32.dll|CreateWindowExW");DIRECT_API_CALLS+=1;}
    }else{desk.discard_tree(c.handle);f.rax=0;direct_set_error(1407);}
    if !accepted{if c.owned_menu!=0{(&mut *ptr::addr_of_mut!(DIRECT_MENUS)).destroy(c.owned_menu);}direct_prune_window_owners();}
    true
}
// Native x64 GWLP_USERDATA and window metadata; pointer-sized values must
// round-trip without truncation. No arbitrary host pointer is exposed.
static mut DIRECT_WINDOW_LONG_OK:u64=0;
unsafe fn direct_window_long(id:usize,h:u64,index:i32,value:u64)->Result<u64,u32>{
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    if desk.rect(h).is_none(){return Err(1400);}
    let set=matches!(id,426|427|430|431);let wide_ptr=id<=427;
    if index>=0{
        let slot=(&mut *ptr::addr_of_mut!(DIRECT_WINDOW_EXTRA)).iter_mut().find(|v|v.hwnd==h).ok_or(1413u32)?;
        let at=index as usize;let width=if wide_ptr{8}else{4};
        if at.checked_add(width).is_none_or(|end|end>slot.len){return Err(1413);}
        let mut b=[0u8;8];b[..width].copy_from_slice(&slot.bytes[at..at+width]);
        if set{slot.bytes[at..at+width].copy_from_slice(&value.to_le_bytes()[..width]);}
        return Ok(u64::from_le_bytes(b));
    }
    if !matches!(index,-4|-6|-8|-12|-16|-20|-21){return Err(1413);}
    if !wide_ptr&&matches!(index,-4|-6|-8|-12|-21){return Err(1413);}
    if !set{
        let v=match index{-6=>DIRECT_BASE,-8=>desk.parent(h).ok_or(1400u32)?,_=>desk.long(h,index).ok_or(1413u32)?};
        if index==-4&&v==DIRECT_COMMON_PROC{return Err(50);}
        return Ok(if wide_ptr{v}else{v as u32 as u64});
    }
    match index{
        -4=>{if value==0||!direct_callback_valid(value){return Err(87);}if desk.procedure(h)==Some(DIRECT_COMMON_PROC){return Err(50);}desk.set_proc(h,value).ok_or(87)},
        -21|-12|-16|-20=>desk.set_long(h,index,if wide_ptr{value}else{value as u32 as u64}).ok_or(1413),
        _=>Err(50) // ownership and module changes need dedicated services
    }
}
// Per-HWND property lists contain opaque guest-sized values, never host
// pointers. Named properties are supported; global atom handles require
// the separate atom namespace service and are rejected explicitly.
struct DirectWindowProp{hwnd:u64,name:alloc::vec::Vec<u16>,value:u64}
static mut DIRECT_WINDOW_PROPS:alloc::vec::Vec<DirectWindowProp>=alloc::vec::Vec::new();
static mut DIRECT_WINDOW_PROP_OK:u64=0;
unsafe fn direct_prop_name(at:u64,wide:bool)->Result<alloc::vec::Vec<u16>,u32>{
    if at==0{return Err(87);}
    if at<=0xffff{return Err(50);}
    let mut name=alloc::vec::Vec::new();
    name.try_reserve_exact(255).map_err(|_|8u32)?;
    let step=if wide{2}else{1};
    for i in 0..256usize{
        let p=phys(at.checked_add((i*step)as u64).ok_or(998u32)?,step,false).ok_or(998u32)?;
        let c=if wide{ptr::read_unaligned(p.cast::<u16>())}else{legacy_decode(1252,*p)};
        if c==0{return if name.is_empty(){Err(87)}else{Ok(name)};}
        if i==255{return Err(206);}
        // Match ASCII case independently of locale. Non-ASCII UTF-16
        // is preserved; full Windows invariant casing remains outstanding.
        name.push(if (65..=90).contains(&c){c+32}else{c});
    }Err(87)
}
unsafe fn direct_window_prop(id:usize,h:u64,at:u64,value:u64)->Result<u64,u32>{
    if (&*ptr::addr_of!(DIRECT_DESKTOP)).rect(h).is_none(){return Err(1400);}
    let name=direct_prop_name(at,id%2==0)?;
    let table=&mut *ptr::addr_of_mut!(DIRECT_WINDOW_PROPS);
    let index=table.iter().position(|p|p.hwnd==h&&p.name==name);
    match id{
        432|433=>{
            if let Some(i)=index{table[i].value=value;return Ok(1);}
            if table.len()>=512{return Err(8);}
            table.try_reserve(1).map_err(|_|8u32)?;
            table.push(DirectWindowProp{hwnd:h,name,value});Ok(1)
        },
        434|435=>Ok(index.map(|i|table[i].value).unwrap_or(0)),
        436|437=>Ok(index.map(|i|table.swap_remove(i).value).unwrap_or(0)),
        _=>Err(87)
    }
}
unsafe fn direct_prop_fixture(entry:u64)->bool{
    let a=STACK+0x2d00;let b=a+64;let other=a+96;
    let Some(p)=phys(a,160,true)else{return false;};ptr::write_bytes(p,0,160);
    for(i,c)in "Hi5WindowProperty".encode_utf16().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),c);}
    ptr::copy_nonoverlapping(b"hi5windowproperty\0".as_ptr(),p.add(64),18);
    ptr::copy_nonoverlapping(b"other\0".as_ptr(),p.add(96),6);
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=desk.register(b"Hi5PropertyFixture",entry)else{return false;};
    let Some(h)=desk.create_sync(atom,0,[0,0,0,0])else{return false;};
    let Some(j)=desk.create_sync(atom,0,[0,0,0,0])else{return false;};
    let v=0x123456789abcdef0;
    let mut ok=direct_window_prop(432,h,a,v)==Ok(1)
        &&direct_window_prop(435,h,b,0)==Ok(v)
        &&direct_window_prop(434,j,a,0)==Ok(0)
        &&direct_window_prop(433,j,b,88)==Ok(1)
        &&direct_window_prop(433,h,b,42)==Ok(1)
        &&direct_window_prop(434,h,a,0)==Ok(42)
        &&direct_window_prop(437,h,b,0)==Ok(42)
        &&direct_window_prop(434,h,a,0)==Ok(0)
        &&direct_window_prop(435,j,b,0)==Ok(88)
        &&direct_window_prop(435,j,other,0)==Ok(0)
        &&direct_window_prop(432,0,a,v)==Err(1400)
        &&direct_window_prop(432,h,0,v)==Err(87)
        &&direct_window_prop(432,h,0xc001,v)==Err(50);
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(j);
    direct_prune_window_owners();
    ok&=(&*ptr::addr_of!(DIRECT_WINDOW_PROPS)).is_empty()&&direct_window_prop(434,j,a,0)==Err(1400);
    direct_user_reset();ptr::write_bytes(p,0,160);ok
}
// Per-window common-control subclass registry. Entries are identified by
// (callback, UINT_PTR id). Newest registration is dispatched first.
#[derive(Clone,Copy)]
struct DirectSubclass{hwnd:u64,proc:u64,id:u64,data:u64,seq:u64}
static mut DIRECT_SUBCLASSES:alloc::vec::Vec<DirectSubclass>=alloc::vec::Vec::new();
static mut DIRECT_SUBCLASS_NEXT:u64=1;
static mut DIRECT_SUBCLASS_CALLS:u64=0;
unsafe fn direct_subclass_select(h:u64,before:u64)->Option<DirectSubclass>{
    (&*ptr::addr_of!(DIRECT_SUBCLASSES)).iter().filter(|s|s.hwnd==h&&s.seq<before).max_by_key(|s|s.seq).copied()
}
unsafe fn direct_subclass_api(id:usize,h:u64,proc:u64,key:u64,data:u64)->Result<u64,u32>{
    if (&*ptr::addr_of!(DIRECT_DESKTOP)).rect(h).is_none(){return Err(1400);}
    if direct_window_owner(h)!=Some(DIRECT_THREAD_CURRENT){return Err(5);}
    if !direct_callback_valid(proc){return Err(87);}
    let table=&mut *ptr::addr_of_mut!(DIRECT_SUBCLASSES);
    let i=table.iter().position(|s|s.hwnd==h&&s.proc==proc&&s.id==key);
    match id{
        438=>{
            if let Some(i)=i{table[i].data=data;return Ok(1);}
            if table.len()>=256{return Err(8);}
            table.try_reserve(1).map_err(|_|8u32)?;
            let seq=DIRECT_SUBCLASS_NEXT;DIRECT_SUBCLASS_NEXT=seq.checked_add(1).ok_or(8u32)?;
            table.push(DirectSubclass{hwnd:h,proc,id:key,data,seq});Ok(1)
        },
        439=>{
            // A missing registration is a normal FALSE query, not an error.
            let Some(i)=i else{return Ok(0);};
            if data!=0&&!write64(data,table[i].data){return Err(998);}
            Ok(1)
        },
        440=>{if let Some(i)=i{table.remove(i);Ok(1)}else{Ok(0)}},
        _=>Err(87)
    }
}
unsafe fn direct_subclass_fixture(entry:u64)->bool{
    let a=STACK+0x2e00;
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=desk.register(b"Hi5SubclassFixture",entry)else{return false;};
    let Some(h)=desk.create_sync(atom,0,[0,0,0,0])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(h,DIRECT_THREAD_CURRENT);
    let v=0x123456789abcdef0;
    let mut ok=write64(a,0x55)&&direct_subclass_api(439,h,entry,7,a)==Ok(0)
        &&phys(a,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==0x55)
        &&direct_subclass_api(438,h,entry,7,v)==Ok(1)&&direct_subclass_api(439,h,entry,7,a)==Ok(1)
        &&phys(a,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==v)
        &&direct_subclass_api(438,h,entry,7,33)==Ok(1)
        &&direct_subclass_api(438,h,entry,8,44)==Ok(1)
        &&direct_subclass_select(h,u64::MAX).is_some_and(|s|s.id==8&&s.data==44)
        &&direct_subclass_api(439,h,entry,7,1)==Err(998)
        &&direct_subclass_api(438,h,1,7,0)==Err(87);
    let mut f=Frame{rip:entry,rsp:TOP-40,..EMPTY_THREAD_FRAME};
    let m=DirectMessage{hwnd:h,id:0x400,wparam:12,lparam:34};
    ok&=direct_message_callback(&mut f,m,333).is_ok();
    let first=f.rsp;
    ok&=f.rip==entry&&f.rcx==h&&arg(&f,40)==Some(8)&&arg(&f,48)==Some(44);
    ok&=direct_subclass_continue(&mut f,m).is_ok();
    let second=f.rsp;
    ok&=arg(&f,40)==Some(7)&&arg(&f,48)==Some(33);
    ok&=direct_subclass_continue(&mut f,m).is_ok();
    let third=f.rsp;
    ok&=f.rip==entry&&f.rdx==0x400&&DIRECT_MSG_DEPTH==3;
    f.rsp=third+8;f.rcx=99;ok&=direct_message_return(&mut f)&&f.rax==99;
    f.rsp=second+8;f.rcx=100;ok&=direct_message_return(&mut f)&&f.rax==100;
    f.rsp=first+8;f.rcx=101;ok&=direct_message_return(&mut f)&&f.rax==101&&DIRECT_MSG_DEPTH==0;
    ok&=direct_subclass_api(440,h,entry,8,0)==Ok(1)&&direct_subclass_api(440,h,entry,8,0)==Ok(0)
        &&direct_subclass_api(439,h,entry,8,a)==Ok(0)
        &&direct_api("COMCTL32.dll","#411")==Some(439)&&direct_api("COMCTL32.dll","#413")==Some(441)
        &&direct_api("USER32.dll","GetWindowSubclass").is_none();
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).discard_tree(h);direct_prune_window_owners();
    ok&=(&*ptr::addr_of!(DIRECT_SUBCLASSES)).is_empty();
    // Fixture dispatches must not count as genuine application execution.
    direct_user_reset();write64(a,0);ok
}
unsafe fn direct_create_window(f:&mut Frame)->Result<(),u32>{
    let ex=f.rcx as u32;let class=f.rdx;let title=f.r8;let style=f.r9 as u32;
    let mut a=[0u64;8];for(i,v)in a.iter_mut().enumerate(){*v=arg(f,40+i as u64*8).ok_or(998u32)?;}
    let mut rect=[a[0]as i32,a[1]as i32,a[2]as i32,a[3]as i32];
    let (w,h)=DIRECT_DISPLAY;
    for i in 0..4{if rect[i]==i32::MIN{rect[i]=match i{0|1=>32,2=>(w as i32-64).max(1),_=>(h as i32-96).max(1)};}}
    serial::metric("H5K: DIRECT_CREATE_WINDOW_CLASS=",class);
    serial::metric("H5K: DIRECT_CREATE_WINDOW_STYLE=",style as u64);
    serial::metric("H5K: DIRECT_CREATE_WINDOW_WIDTH=",rect[2]as u32 as u64);
    serial::metric("H5K: DIRECT_CREATE_WINDOW_HEIGHT=",rect[3]as u32 as u64);
    let depth=DIRECT_CREATE_DEPTH;let result=direct_window_begin(f,rect,class,title,style,ex,a[4],a[5],a[6],a[7]);
    match result{Ok(())=>if DIRECT_CREATE_DEPTH>depth{serial::line("H5K: DIRECT_CREATE_WINDOW_CALLBACK_ENTER")}else{serial::line("H5K: DIRECT_CREATE_WINDOW_NATIVE_RETURNED")},Err(e)=>serial::metric("H5K: DIRECT_CREATE_WINDOW_ERROR=",e as u64)}
    result
}
// DWM facade for the actual private compatibility desktop. The desktop
// has a logical system palette and opaque surfaces, but no DWM compositor.
// Report that limitation instead of promising unsupported visual effects.
static mut DIRECT_DWM_OK:u64=0;
const DWM_INVALID:u32=0x80070057;
const DWM_HWND:u32=0x80070578;
const DWM_DISABLED:u32=0x80263001;
unsafe fn direct_dwm_color(out:u64,opaque:u64)->Result<(),u32>{
    if out==opaque||out.abs_diff(opaque)<4||phys(out,4,true).is_none()||phys(opaque,4,true).is_none(){return Err(DWM_INVALID);}
    let c=crate::compat_dc::system_color(13).ok_or(DWM_INVALID)?;
    // Win32 COLORREF is 0x00BBGGRR; DWM colorization is 0xAARRGGBB.
    let argb=0xff000000|((c&255)<<16)|(c&0xff00)|((c>>16)&255);
    if !write32(out,argb)||!write32(opaque,1){return Err(DWM_INVALID);}Ok(())
}
unsafe fn direct_dwm_api(id:usize,x:u64,y:u64,z:u64,n:u64)->Result<(),u32>{
    match id{
        390=>direct_dwm_color(x,y),
        391|392=>{
            let desk=&*ptr::addr_of!(DIRECT_DESKTOP);
            let r=desk.screen_rect(x).ok_or(DWM_HWND)?;
            if n as u32==0||n as u32>128||phys(z,n as u32 as usize,id==392).is_none(){return Err(DWM_INVALID);}
            if id==391{
                // No composition, non-client rendering or dark-mode effects
                // are implemented yet. A real HRESULT enables app fallback.
                serial::metric("H5K: DIRECT_DWM_UNSUPPORTED_ATTRIBUTE=",y as u32 as u64);return Err(DWM_DISABLED);
            }
            match y as u32{
                9 if n as u32==16=>{
                    let p=phys(z,16,true).ok_or(DWM_INVALID)?;
                    let rect=r; // screen_rect already returns left/top/right/bottom
                    for (i,v) in rect.iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<i32>(),*v);}Ok(())
                },
                14 if n as u32==4=>{if write32(z,0){Ok(())}else{Err(DWM_INVALID)}}, // no cloaking on this desktop
                9|14=>Err(DWM_INVALID),
                _=>Err(DWM_DISABLED)
            }
        },
        393=>if write32(x,0){Ok(())}else{Err(DWM_INVALID)},
        _=>Err(0x80004001)
    }
}
unsafe fn direct_dwm_fixture(entry:u64)->bool{
    let at=STACK+0x1c00;let Some(p)=phys(at,64,true)else{return false;};ptr::write_bytes(p,0,64);
    let mut ok=direct_dwm_color(at,at+4)==Ok(())&&ptr::read_unaligned(p.cast::<u32>())==0xff206bc5&&ptr::read_unaligned(p.add(4).cast::<u32>())==1;
    ok&=direct_dwm_color(at,at+2)==Err(DWM_INVALID)&&direct_dwm_color(1,at+4)==Err(DWM_INVALID);
    ok&=direct_dwm_api(393,at+8,0,0,0)==Ok(())&&ptr::read_unaligned(p.add(8).cast::<u32>())==0;
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=desk.register(b"Hi5DwmFixture",entry)else{return false;};
    let Some(h)=desk.create_sync(atom,0,[20,30,320,240])else{return false;};
    ok&=direct_dwm_api(392,h,9,at+16,16)==Ok(())&&[20,30,340,270].iter().enumerate().all(|(i,v)|ptr::read_unaligned(p.add(16+i*4).cast::<i32>())==*v);
    ok&=direct_dwm_api(392,h,14,at+32,4)==Ok(())&&ptr::read_unaligned(p.add(32).cast::<u32>())==0;
    ok&=direct_dwm_api(391,h,20,at+32,4)==Err(DWM_DISABLED)&&direct_dwm_api(392,h,9,at+16,4)==Err(DWM_INVALID);
    ok&=direct_dwm_api(392,u64::MAX,9,at+16,16)==Err(DWM_HWND);
    direct_user_reset();ptr::write_bytes(p,0,64);ok
}
// Win32 signed multiplication/division with a full-width intermediate.
// Round nearest, ties away from zero. Overflow and zero divisor return -1.
static mut DIRECT_MULDIV_OK:u64=0;
static mut DIRECT_MONITOR_OK:u64=0;
const DIRECT_MONITOR:u64=0x49800000;
fn compat_muldiv(a:i32,b:i32,c:i32)->i32{
    if c==0{return -1;}
    let product=a as i64*b as i64;
    let denom=(c as i64).abs();
    let magnitude=(product.abs()+denom/2)/denom;
    let result=if (product<0)^(c<0){-magnitude}else{magnitude};
    i32::try_from(result).unwrap_or(-1)
}
unsafe fn direct_monitor_rect()->Option<[i32;4]>{
    let(w,h)=DIRECT_DISPLAY;
    if w==0||h==0||w>i32::MAX as u32||h>i32::MAX as u32{return None;}
    Some([0,0,w as i32,h as i32])
}
unsafe fn direct_monitor_choose(rect:[i32;4],flags:u32)->Result<u64,u32>{
    if flags>2{return Err(87);}
    let r=direct_monitor_rect().ok_or(50u32)?;
    let intersects=rect[0]<rect[2]&&rect[1]<rect[3]&&rect[0]<r[2]&&rect[2]>r[0]&&rect[1]<r[3]&&rect[3]>r[1];
    Ok(if intersects||flags!=0{DIRECT_MONITOR}else{0})
}
unsafe fn direct_monitor_info(h:u64,out:u64,wide:bool)->Result<u64,u32>{
    if h!=DIRECT_MONITOR{return Err(1461);}
    let raw=phys(out,4,false).ok_or(998u32)?;
    let size=ptr::read_unaligned(raw.cast::<u32>());
    let extended=if wide{104}else{72};
    if size!=40&&size!=extended{return Err(87);}
    let p=phys(out,size as usize,true).ok_or(998u32)?;
    let r=direct_monitor_rect().ok_or(50u32)?;
    // The isolated desktop has no shell/taskbar reservation; work area
    // equals its real framebuffer bounds. No multi-monitor claim.
    for j in 0..2{for(i,v)in r.iter().enumerate(){ptr::write_unaligned(p.add(4+j*16+i*4).cast::<i32>(),*v);}}
    ptr::write_unaligned(p.add(36).cast::<u32>(),1);
    if size==extended{
        ptr::write_bytes(p.add(40),0,(size-40)as usize);
        let name=b"\\\\.\\DISPLAY1";
        if wide{for(i,&c)in name.iter().enumerate(){ptr::write_unaligned(p.add(40+i*2).cast::<u16>(),c as u16);}}
        else{ptr::copy_nonoverlapping(name.as_ptr(),p.add(40),name.len());}
    }Ok(1)
}
unsafe fn direct_monitor_api(id:usize,x:u64,y:u64)->Result<u64,u32>{
    match id{
        398=>{
            let px=x as u32 as i32;let py=(x>>32)as u32 as i32;
            let r=direct_monitor_rect().ok_or(50u32)?;
            let flags=y as u32;if flags>2{return Err(87);}
            Ok(if flags!=0||px>=0&&py>=0&&px<r[2]&&py<r[3]{DIRECT_MONITOR}else{0})
        },
        399=>{
            let p=phys(x,16,false).ok_or(998u32)?;let mut r=[0i32;4];
            for(i,v)in r.iter_mut().enumerate(){*v=ptr::read_unaligned(p.add(i*4).cast::<i32>());}
            direct_monitor_choose(r,y as u32)
        },
        400=>{
            if y as u32>2{return Err(87);}
            let desk=&*ptr::addr_of!(DIRECT_DESKTOP);
            match desk.screen_rect(x){Some(r)=>direct_monitor_choose(r,y as u32),None=>Ok(if y as u32!=0&&direct_monitor_rect().is_some(){DIRECT_MONITOR}else{0})}
        },
        401|402=>direct_monitor_info(x,y,id==401),
        // The existing DC subsystem explicitly exposes 96 logical DPI.
        403=>if (&*ptr::addr_of!(DIRECT_DESKTOP)).rect(x).is_some(){Ok(96)}else{Err(1400)},
        404=>if direct_monitor_rect().is_some(){Ok(96)}else{Err(50)},
        _=>Err(87)
    }
}
unsafe fn direct_display_fixture(entry:u64)->bool{
    let Some(r)=direct_monitor_rect()else{return false;};
    let a=STACK+0x1e00;let Some(p)=phys(a,128,true)else{return false;};ptr::write_bytes(p,0,128);
    let mut ok=true;
    for (x,y,z,v) in [(3,5,2,8),(-3,5,2,-8),(3,5,-2,-8),(-3,-5,-2,-8),(1,1,3,0),(1,1,2,1),(i32::MAX,2,2,i32::MAX),(i32::MIN,1,1,i32::MIN),(i32::MAX,2,1,-1),(1,1,0,-1),(144,96,120,115)]{ok&=compat_muldiv(x,y,z)==v;}
    ok&=direct_monitor_api(398,0,0)==Ok(DIRECT_MONITOR)&&direct_monitor_api(398,u64::MAX,0)==Ok(0)&&direct_monitor_api(398,u64::MAX,2)==Ok(DIRECT_MONITOR);
    for(i,v)in r.iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<i32>(),*v);}
    ok&=direct_monitor_api(399,a,0)==Ok(DIRECT_MONITOR);
    write32(a,104);ok&=direct_monitor_info(DIRECT_MONITOR,a,true)==Ok(1)&&ptr::read_unaligned(p.add(12).cast::<i32>())==r[2]&&ptr::read_unaligned(p.add(16).cast::<i32>())==r[3]&&ptr::read_unaligned(p.add(36).cast::<u32>())==1&&ptr::read_unaligned(p.add(40).cast::<u16>())==92;
    write32(a,72);ok&=direct_monitor_info(DIRECT_MONITOR,a,false)==Ok(1)&&*p.add(40)==92;
    write32(a,39);ok&=direct_monitor_info(DIRECT_MONITOR,a,true)==Err(87)&&direct_monitor_info(0,a,true)==Err(1461);
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=desk.register(b"Hi5MonitorFixture",entry)else{return false;};
    let Some(h)=desk.create_sync(atom,0,[0,0,32,32])else{return false;};
    ok&=direct_monitor_api(400,h,0)==Ok(DIRECT_MONITOR)&&direct_monitor_api(403,h,0)==Ok(96)&&direct_monitor_api(403,0,0)==Err(1400)&&direct_monitor_api(404,0,0)==Ok(96);
    direct_user_reset();ptr::write_bytes(p,0,128);ok
}
// Window text belongs to a HWND, not a fabricated global caption. Native
// controls retain their existing independent text store; application classes
// receive real WM_GETTEXT/WM_SETTEXT callbacks for Unicode API requests.
#[derive(Clone,Copy)]
struct DirectCaption{hwnd:u64,text:[u16;128],len:usize}
const EMPTY_DIRECT_CAPTION:DirectCaption=DirectCaption{hwnd:0,text:[0;128],len:0};
static mut DIRECT_CAPTIONS:[DirectCaption;crate::winwindow::WINDOW_LIMIT]=[EMPTY_DIRECT_CAPTION;crate::winwindow::WINDOW_LIMIT];
unsafe fn direct_caption_message(h:u64,msg:u32,wp:u64,lp:u64,wide:bool)->Result<u64,u32>{
    if direct_window_owner(h).is_none(){return Err(1400);}
    let common=(&mut *ptr::addr_of_mut!(DIRECT_COMMON_WINDOWS)).iter_mut().find(|c|c.hwnd==h);
    if let Some(c)=common{
        match msg{
            0x0c=>{let (t,n)=direct_common_text(lp,wide)?;c.text=t;c.len=n;return Ok(1);},
            0x0e=>return Ok(c.len as u64),
            0x0d=>return direct_caption_copy(&c.text,c.len,wp,lp,wide),
            _=>return Err(50)
        }
    }
    let i=(&*ptr::addr_of!(DIRECT_WINDOW_OWNERS)).iter().position(|v|v.0==h).ok_or(1400u32)?;
    let c=&mut DIRECT_CAPTIONS[i];
    if c.hwnd!=h{*c=DirectCaption{hwnd:h,..EMPTY_DIRECT_CAPTION};}
    match msg{
        0x0c=>{let (t,n)=direct_common_text(lp,wide)?;c.text=t;c.len=n;Ok(1)},
        0x0e=>Ok(c.len as u64),
        0x0d=>direct_caption_copy(&c.text,c.len,wp,lp,wide),
        _=>Err(50)
    }
}
unsafe fn direct_caption_copy(text:&[u16;128],len:usize,cap:u64,at:u64,wide:bool)->Result<u64,u32>{
    let cap=cap as i32;if cap<=0{return Ok(0);}
    let n=len.min(cap as usize-1);let step=if wide{2}else{1};
    let p=phys(at,(n+1)*step,true).ok_or(998u32)?;
    for i in 0..n{
        if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),text[i]);}
        else{*p.add(i)=char::from_u32(text[i]as u32).and_then(|c|legacy_encode(1252,c)).unwrap_or(b'?');}
    }
    ptr::write_bytes(p.add(n*step),0,step);Ok(n as u64)
}
unsafe fn direct_rect_read(at:u64)->Result<[i32;4],u32>{
    let p=phys(at,16,false).ok_or(998u32)?;
    Ok(core::array::from_fn(|i|ptr::read_unaligned(p.add(i*4).cast::<i32>())))
}
fn direct_rect_nonempty(r:[i32;4])->bool{r[2]>r[0]&&r[3]>r[1]}
unsafe fn direct_point_map(from:u64,to:u64,at:u64,count:u32)->Result<u64,u32>{
    let origin=|h:u64|->Result<[i32;2],u32>{
        if h==0{return Ok([0,0]);}
        let r=(&*ptr::addr_of!(DIRECT_DESKTOP)).screen_rect(h).ok_or(1400u32)?;Ok([r[0],r[1]])
    };
    let a=origin(from)?;let b=origin(to)?;
    let dx=a[0].wrapping_sub(b[0]);let dy=a[1].wrapping_sub(b[1]);
    if count>65536{return Err(87);}
    if count!=0{
        let p=phys(at,count as usize*8,true).ok_or(998u32)?;
        for i in 0..count as usize{
            let q=p.add(i*8).cast::<i32>();
            let x=ptr::read_unaligned(q);let y=ptr::read_unaligned(q.add(1));
            ptr::write_unaligned(q,x.wrapping_add(dx));ptr::write_unaligned(q.add(1),y.wrapping_add(dy));
        }
    }
    Ok((dx as u16 as u32|((dy as u16 as u32)<<16))as u64)
}
unsafe fn direct_window_family(id:usize,x:u64,y:u64,z:u64,w:u64)->Result<u64,u32>{
    match id{
        549=>{
            if direct_window_owner(x)!=Some(DIRECT_THREAD_CURRENT)||y!=0&&direct_window_owner(y)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}
            let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
            let old=d.reparent(x,y).ok_or(87u32)?;
            let _=direct_paint_api(487,x,0,0);
            direct_set_error(0);
            serial::metric("H5K: DIRECT_REPARENT_HWND=",x);serial::metric("H5K: DIRECT_REPARENT_OLD=",old);serial::metric("H5K: DIRECT_REPARENT_NEW=",y);
            Ok(old)
        },
        550=>{
            let d=&*ptr::addr_of!(DIRECT_DESKTOP);
            if d.rect(x).is_none(){return Err(1400);}
            d.relative(x,y as u32).ok_or(87)
        },
        551|552=>{
            let d=&*ptr::addr_of!(DIRECT_DESKTOP);
            let h=if id==551{d.active()}else{d.focus()};
            Ok(if direct_window_owner(h)==Some(DIRECT_THREAD_CURRENT){h}else{0})
        },
        553=>(&*ptr::addr_of!(DIRECT_DESKTOP)).enabled(x).map(|v|v as u64).ok_or(1400),
        554|555=>{
            if x==0{return Err(1400);}
            if id==554{direct_point_map(x,0,y,1)?;}else{direct_point_map(0,x,y,1)?;}Ok(1)
        },
        556=>direct_point_map(x,y,z,w as u32),
        557=>direct_caption_message(x,0x0e,0,0,true),
        558|559=>direct_caption_message(x,0x0d,z,y,id==558),
        560=>Ok((direct_rect_read(x)?==direct_rect_read(y)?)as u64),
        561=>{
            let a=direct_rect_read(y)?;let b=direct_rect_read(z)?;
            let r=[a[0].max(b[0]),a[1].max(b[1]),a[2].min(b[2]),a[3].min(b[3])];
            let ok=direct_rect_nonempty(r);
            let p=phys(x,16,true).ok_or(998u32)?;direct_paint_write_rect(p,if ok{r}else{[0;4]});Ok(ok as u64)
        },
        562|563=>{
            let mut r=direct_rect_read(x)?;let dx=y as i32;let dy=z as i32;
            if id==562{r[0]=r[0].wrapping_add(dx);r[1]=r[1].wrapping_add(dy);}
            else{r[0]=r[0].wrapping_sub(dx);r[1]=r[1].wrapping_sub(dy);}
            r[2]=r[2].wrapping_add(dx);r[3]=r[3].wrapping_add(dy);
            let p=phys(x,16,true).ok_or(998u32)?;direct_paint_write_rect(p,r);Ok(1)
        },
        564=>{let r=direct_rect_read(x)?;let px=y as i32;let py=(y>>32)as i32;Ok((px>=r[0]&&py>=r[1]&&px<r[2]&&py<r[3])as u64)},
        565=>{let p=phys(x,16,true).ok_or(998u32)?;direct_paint_write_rect(p,[0;4]);Ok(1)},
        566=>direct_caption_message(x,0x0c,0,y,true),
        _=>Err(87)
    }
}
// Full-import workstream 1: process-local USER32 state and queries.
// Geometry is logical; hardware capture, nonclient painting and mouse
// routing require the host event loop, and are not claimed by these APIs.
static mut DIRECT_CAPTURE_WINDOW:u64=0;
static mut DIRECT_LAST_MSG_TIME:[u32;DIRECT_THREAD_LIMIT]=[0;DIRECT_THREAD_LIMIT];
#[derive(Clone,Copy)]struct DirectScroll{hwnd:u64,bar:u32,min:i32,max:i32,page:u32,pos:i32,track:i32}
static mut DIRECT_SCROLL:alloc::vec::Vec<DirectScroll>=alloc::vec::Vec::new();
fn direct_scroll_clamp(v:&mut DirectScroll){
    let size=(v.max as i64-v.min as i64+1).max(0);
    v.page=(v.page as i64).min(size)as u32;
    let high=(v.max as i64-(v.page.saturating_sub(1)as i64)).max(v.min as i64);
    v.pos=(v.pos as i64).clamp(v.min as i64,high)as i32;
    v.track=(v.track as i64).clamp(v.min as i64,high)as i32;
}
unsafe fn direct_scroll_api(id:usize,f:&Frame)->Result<u64,u32>{
    let h=f.rcx;let bar=f.rdx as u32;
    if direct_window_owner(h).is_none(){return Err(1400);}
    if bar>3||bar==3&&id!=673{return Err(87);}
    if id==673{
        let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
        if bar==2{return if d.show(h,f.r8!=0){Ok(1)}else{Err(8)};}
        let style=d.long(h,-16).ok_or(1400u32)? as u32;
        let bit=match bar{0=>0x00100000,1=>0x00200000,_=>0x00300000};
        let next=if f.r8!=0{style|bit}else{style&!bit};
        d.set_long(h,-16,next as u64).ok_or(1400u32)?;return Ok(1);
    }
    let t=&mut *ptr::addr_of_mut!(DIRECT_SCROLL);
    let mut v=t.iter().find(|v|v.hwnd==h&&v.bar==bar).copied().unwrap_or(DirectScroll{hwnd:h,bar,min:0,max:100,page:0,pos:0,track:0});
    let old=v.pos;
    match id{
        667|670=>{
            let p=phys(f.r8,28,id==667).ok_or(998u32)?;
            if ptr::read_unaligned(p.cast::<u32>())!=28{return Err(87);}
            let mask=ptr::read_unaligned(p.add(4).cast::<u32>());
            if mask==0||mask&!0x1f!=0{return Err(87);}
            if id==667{
                if mask&1!=0{ptr::write_unaligned(p.add(8).cast::<i32>(),v.min);ptr::write_unaligned(p.add(12).cast::<i32>(),v.max);}
                if mask&2!=0{ptr::write_unaligned(p.add(16).cast::<u32>(),v.page);}
                if mask&4!=0{ptr::write_unaligned(p.add(20).cast::<i32>(),v.pos);}
                if mask&16!=0{ptr::write_unaligned(p.add(24).cast::<i32>(),v.track);}return Ok(1);
            }
            if mask&1!=0{v.min=ptr::read_unaligned(p.add(8).cast::<i32>());v.max=ptr::read_unaligned(p.add(12).cast::<i32>());}
            if mask&2!=0{v.page=ptr::read_unaligned(p.add(16).cast::<u32>());}
            if mask&4!=0{v.pos=ptr::read_unaligned(p.add(20).cast::<i32>());}
        },
        668=>return Ok(v.pos as u32 as u64),
        669=>{
            if phys(f.r8,4,true).is_none()||phys(f.r9,4,true).is_none(){return Err(998);}
            if !write32(f.r8,v.min as u32)||!write32(f.r9,v.max as u32){return Err(998);}return Ok(1);
        },
        671=>v.pos=f.r8 as i32,
        672=>{let _=arg(f,40).ok_or(998u32)?;v.min=f.r8 as i32;v.max=f.r9 as i32;},
        _=>return Err(87)
    }
    if v.max<v.min{v.max=v.min;}
    direct_scroll_clamp(&mut v);
    if let Some(row)=t.iter_mut().find(|q|q.hwnd==h&&q.bar==bar){*row=v;}
    else{if t.len()>=crate::winwindow::WINDOW_LIMIT*3{return Err(8);}t.try_reserve(1).map_err(|_|8u32)?;t.push(v);}
    Ok(match id{670=>v.pos as u32 as u64,671=>old as u32 as u64,_=>1})
}
unsafe fn direct_window_search(parent:u64,after:u64,class:u64,title:u64)->Result<u64,u32>{
    let d=&*ptr::addr_of!(DIRECT_DESKTOP);
    if parent!=0&&d.rect(parent).is_none(){return Err(1400);}
    if after!=0&&d.child_parent(after)!=Some(parent){return Err(1400);}
    let class_text=if class>0xffff{Some(direct_common_text(class,true)?)}else{None};
    let title_text=if title!=0{Some(direct_common_text(title,true)?)}else{None};
    let after_z=if after==0{usize::MAX}else{d.z_index(after).ok_or(1400u32)?};
    let mut best=None;
    for h in (0..crate::winwindow::WINDOW_LIMIT).filter_map(|i|d.handle_at(i)){
        if d.child_parent(h)!=Some(parent){continue;}
        let z=d.z_index(h).unwrap_or(0);if z>=after_z{continue;}
        let name=d.class_name(h).unwrap_or(b"");
        if class!=0{
            if let Some((t,n))=&class_text{
                if *n!=name.len()||!t[..*n].iter().zip(name).all(|(&a,&b)|a<=127&&(a as u8).eq_ignore_ascii_case(&b)){continue;}
            }else if d.atom(name)!=Some(class as u16){continue;}
        }
        if let Some((text,n))=&title_text{
            let common=(&*ptr::addr_of!(DIRECT_COMMON_WINDOWS)).iter().find(|c|c.hwnd==h).map(|c|(&c.text,c.len));
            let caption=(&*ptr::addr_of!(DIRECT_CAPTIONS)).iter().find(|c|c.hwnd==h).map(|c|(&c.text,c.len));
            let (actual,len)=common.or(caption).unwrap_or((&EMPTY_DIRECT_CAPTION.text,0));
            if len!=*n||!actual[..len].iter().zip(&text[..*n]).all(|(&a,&b)|direct_char_case(a,false)==direct_char_case(b,false)){continue;}
        }
        if best.is_none_or(|(_,old)|z>old){best=Some((h,z));}
    }Ok(best.map_or(0,|v|v.0))
}
unsafe fn direct_dialog_value(id:usize,f:&Frame)->Result<u64,u32>{
    let h=(&*ptr::addr_of!(DIRECT_DESKTOP)).dialog_item(f.rcx,f.rdx as u32).ok_or(1421u32)?;
    match id{
        654|655=>direct_caption_message(h,0x0d,f.r9,f.r8,id==654),
        656|657=>direct_caption_message(h,0x0c,0,f.r8,id==656),
        658=>{
            if f.r8!=0&&!write32(f.r8,0){return Err(998);}
            let common=(&*ptr::addr_of!(DIRECT_COMMON_WINDOWS)).iter().find(|c|c.hwnd==h).map(|c|(&c.text,c.len));
            let caption=(&*ptr::addr_of!(DIRECT_CAPTIONS)).iter().find(|c|c.hwnd==h).map(|c|(&c.text,c.len));
            let(t,n)=common.or(caption).unwrap_or((&EMPTY_DIRECT_CAPTION.text,0));
            let mut i=0;while i<n&&matches!(t[i],9|32){i+=1;}
            let negative=i<n&&t[i]==45&&f.r9!=0;if negative||i<n&&t[i]==43{i+=1;}
            let start=i;let mut v=0u64;
            while i<n&&(48..=57).contains(&t[i]){v=v.checked_mul(10).and_then(|v|v.checked_add((t[i]-48)as u64)).ok_or(87u32)?;i+=1;}
            let max=if f.r9==0{u32::MAX as u64}else if negative{0x80000000}else{0x7fffffff};
            if start==i||v>max{return Ok(0);}
            if f.r8!=0&&!write32(f.r8,1){return Err(998);}
            Ok(if negative{(0u32.wrapping_sub(v as u32))as u64}else{v})
        },
        659=>{
            let value=if f.r9!=0{alloc::format!("{}",f.r8 as i32)}else{alloc::format!("{}",f.r8 as u32)};
            let mut text=[0u16;128];for(i,ch)in value.encode_utf16().enumerate(){text[i]=ch;}
            if let Some(c)=(&mut *ptr::addr_of_mut!(DIRECT_COMMON_WINDOWS)).iter_mut().find(|v|v.hwnd==h){c.text=text;c.len=value.len();}
            else{let i=(&*ptr::addr_of!(DIRECT_WINDOW_OWNERS)).iter().position(|v|v.0==h).ok_or(1400u32)?;DIRECT_CAPTIONS[i]=DirectCaption{hwnd:h,text,len:value.len()};}
            Ok(1)
        },
        _=>Err(87)
    }
}
unsafe fn direct_hit_test(parent:u64,point:u64,flags:u32)->Result<u64,u32>{
    let d=&*ptr::addr_of!(DIRECT_DESKTOP);
    let(x,y)=(point as i32,(point>>32)as i32);
    let mut best=None;
    for h in (0..crate::winwindow::WINDOW_LIMIT).filter_map(|i|d.handle_at(i)){
        if parent!=0&&d.child_parent(h)!=Some(parent){continue;}
        let style=d.long(h,-16).unwrap_or(0);let ex=d.long(h,-20).unwrap_or(0);
        if flags&1!=0&&!d.visible(h)||flags&2!=0&&style&0x08000000!=0||flags&4!=0&&ex&0x20!=0{continue;}
        let r=if parent==0{d.screen_rect(h)}else{d.rect(h).map(|r|[r[0],r[1],r[0].saturating_add(r[2]),r[1].saturating_add(r[3])])};
        if r.is_some_and(|r|x>=r[0]&&x<r[2]&&y>=r[1]&&y<r[3]){
            let z=d.z_index(h).unwrap_or(0);if best.is_none_or(|(_,old)|z>old){best=Some((h,z));}
        }
    }
    Ok(best.map_or(parent,|v|v.0))
}
unsafe fn direct_user_bulk(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z)=(f.rcx,f.rdx,f.r8);
    match id{
        652=>direct_window_search(0,0,x,y),
        653=>direct_window_search(x,y,z,f.r9),
        654..=659=>direct_dialog_value(id,f),
        660=>Ok(if direct_window_owner(DIRECT_CAPTURE_WINDOW)==Some(DIRECT_THREAD_CURRENT){DIRECT_CAPTURE_WINDOW}else{0}),
        661|662=>{
            let h=if id==661{x}else{0};
            if h!=0&&direct_window_owner(h)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}
            let old=DIRECT_CAPTURE_WINDOW;
            if id==662&&direct_window_owner(old)!=Some(DIRECT_THREAD_CURRENT){return Err(5);}
            if old!=0&&old!=h{if let Some(owner)=direct_window_owner(old){direct_message_post(owner,DirectMessage{hwnd:old,id:0x215,wparam:0,lparam:h})?;}}
            DIRECT_CAPTURE_WINDOW=h;Ok(if id==661{old}else{1})
        },
        663=>Ok(DIRECT_LAST_MSG_TIME[DIRECT_THREAD_CURRENT]as u64),
        664=>direct_user_call(296,x,0),
        665|666=>{let style=(&*ptr::addr_of!(DIRECT_DESKTOP)).long(x,-16).ok_or(1400u32)?;Ok((style&if id==665{0x20000000}else{0x01000000}!=0)as u64)},
        667..=673=>direct_scroll_api(id,f),
        674=>direct_hit_test(0,x,3),
        675=>{
            if z&!7!=0{return Err(87);}
            let r=(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(x).ok_or(1400u32)?;
            let(px,py)=(y as i32,(y>>32)as i32);
            if px<0||py<0||px>=r[2]||py>=r[3]{return Ok(0);}
            direct_hit_test(x,y,z as u32)
        },
        _=>Err(87)
    }
}
// Movable global allocations use owned handles and lock counts. Fixed
// allocations use the existing bounded guest heap. LocalAlloc supports
// fixed blocks only; movable local allocations need matching Local APIs.
struct DirectGlobal{h:u64,ptr:u64,size:u64,locks:u8}
static mut DIRECT_GLOBAL:alloc::vec::Vec<DirectGlobal>=alloc::vec::Vec::new();
static mut DIRECT_GLOBAL_NEXT:u64=1;
unsafe fn direct_kernel_bulk(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z)=(f.rcx,f.rdx,f.r8);
    match id{
        676|677=>{
            if !direct_locale_name(x){return Err(87);}
            if id==676&&arg(f,56).ok_or(998u32)?!=0{return Err(50);}
            direct_calendar_format(if id==676{516}else{518},0x409,y as u32,z,f.r9,arg(f,40).ok_or(998u32)?,arg(f,48).ok_or(998u32)? as i32)
        },
        678=>{if !direct_lcid(x){return Err(87);}let out=arg(f,40).ok_or(998u32)?;Ok(direct_string_type(y as u32,z,f.r9,out)as u64)},
        679|684=>{
            let flags=x as u32;
            if flags&!0x42!=0||id==684&&flags&2!=0{return Err(50);}
            let t=&mut *ptr::addr_of_mut!(DIRECT_GLOBAL);
            if flags&2!=0{if t.len()>=256{return Err(8);}t.try_reserve(1).map_err(|_|8u32)?;}
            let ptr=if flags&2!=0&&y==0{0}else{let p=direct_heap_alloc(y);if p==0{return Err(8);}p};
            if flags&2==0{return Ok(ptr);}
            let h=0x5f000000+DIRECT_GLOBAL_NEXT;DIRECT_GLOBAL_NEXT+=1;t.push(DirectGlobal{h,ptr,size:y,locks:0});Ok(h)
        },
        680..=683=>{
            let t=&mut *ptr::addr_of_mut!(DIRECT_GLOBAL);
            if let Some(i)=t.iter().position(|v|v.h==x){
                let v=&mut t[i];
                match id{
                    680=>{if v.locks!=0{return Err(158);}if v.ptr!=0&&!release(v.ptr){return Err(6);}t.remove(i);Ok(0)},
                    681=>{if v.ptr==0{return Err(157);}v.locks=v.locks.saturating_add(1);Ok(v.ptr)},
                    682=>Ok(v.size),
                    683=>{if v.locks==0{return Err(158);}v.locks-=1;direct_set_error(0);Ok((v.locks!=0)as u64)},
                    _=>Err(87)
                }
            }else if id==680&&x==0{Ok(0)}else{
                let size=direct_heap_size(x).ok_or(6u32)?;
                match id{680=>if release(x){Ok(0)}else{Err(6)},681=>Ok(x),682=>Ok(size as u64),683=>Err(158),_=>Err(87)}
            }
        },
        _=>Err(87)
    }
}
unsafe fn direct_gdi_bulk(id:usize,f:&Frame)->Result<u64,u32>{
    if id==686{return direct_text_api(510,f.rcx,f.rdx,f.r8,f.r9);}
    let mut logfont=[0u8;92];
    for(i,v)in [f.rcx,f.rdx,f.r8,f.r9,arg(f,40).ok_or(998u32)?].iter().enumerate(){logfont[i*4..i*4+4].copy_from_slice(&(*v as u32).to_le_bytes());}
    for i in 0..8{logfont[20+i]=arg(f,48+(i as u64)*8).ok_or(998u32)? as u8;}
    let name=arg(f,112).ok_or(998u32)?;
    if name!=0{let n=c_len(name,true).ok_or(998u32)?.min(31);for i in 0..n{let ch=direct_format_unit(name,i,true)?;logfont[28+i*2..30+i*2].copy_from_slice(&ch.to_le_bytes());}}
    (&mut *ptr::addr_of_mut!(DIRECT_GDI)).create(crate::compat_gdi::Object::Font{logfont}).ok_or(8u32)
}

/* FULL02: bounded private desktop, bitmap DC and process-local services.
   Screen rasterization, host clipboard bridging, and actual restart launch
   are not implied by these logical contracts. */
type Full2Region=alloc::vec::Vec<PaintRect>;
#[derive(Clone)]
struct Full2Dc{origin:[i32;2],brush:[i32;2],point:[i32;2],color:u32,clip:Option<Full2Region>}
impl Full2Dc{fn new()->Self{Self{origin:[0;2],brush:[0;2],point:[0;2],color:0xffffff,clip:None}}}
struct Full2DcSlot{h:u64,state:Full2Dc,saved:alloc::vec::Vec<(crate::compat_dc::State,Full2Dc)>}
static mut FULL2_DCS:alloc::vec::Vec<Full2DcSlot>=alloc::vec::Vec::new();
static mut FULL2_REGIONS:alloc::vec::Vec<(u64,Full2Region)>=alloc::vec::Vec::new();
static mut FULL2_NEXT:u64=0x5e100000;
static mut FULL2_TEXTURE:alloc::vec::Vec<(u64,u32)>=alloc::vec::Vec::new();
static mut FULL2_FOREGROUND:u64=0;
static mut FULL2_PLACEMENT:alloc::vec::Vec<(u64,[u32;11])>=alloc::vec::Vec::new();
static mut FULL2_CLIP_OPEN:Option<(usize,u64)>=None;
static mut FULL2_CLIP_OWNER:u64=0;
static mut FULL2_CLIP_DATA:alloc::vec::Vec<(u32,u64)>=alloc::vec::Vec::new();
static mut FULL2_LISTENERS:alloc::vec::Vec<u64>=alloc::vec::Vec::new();
static mut FULL2_RESTART:Option<(alloc::vec::Vec<u16>,u32)>=None;
static mut FULL2_BRUSHES:alloc::vec::Vec<(u32,u64)>=alloc::vec::Vec::new();
unsafe fn direct_full2_reset(){
    (&mut *ptr::addr_of_mut!(FULL2_DCS)).clear();(&mut *ptr::addr_of_mut!(FULL2_REGIONS)).clear();
    (&mut *ptr::addr_of_mut!(FULL2_TEXTURE)).clear();(&mut *ptr::addr_of_mut!(FULL2_PLACEMENT)).clear();
    (&mut *ptr::addr_of_mut!(FULL2_CLIP_DATA)).clear();(&mut *ptr::addr_of_mut!(FULL2_LISTENERS)).clear();
    (&mut *ptr::addr_of_mut!(FULL2_BRUSHES)).clear();
    FULL2_CLIP_OPEN=None;FULL2_CLIP_OWNER=0;FULL2_FOREGROUND=0;FULL2_RESTART=None;
}
unsafe fn full2_dc(h:u64)->Result<&'static mut Full2DcSlot,u32>{
    if (&*ptr::addr_of!(DIRECT_DC)).get(h,DIRECT_THREAD_CURRENT as u32+1).is_none(){return Err(6);}
    let t=&mut *ptr::addr_of_mut!(FULL2_DCS);
    if let Some(i)=t.iter().position(|v|v.h==h){return Ok(&mut t[i]);}
    if t.len()>=256{return Err(8);}
    t.push(Full2DcSlot{h,state:Full2Dc::new(),saved:alloc::vec::Vec::new()});Ok(t.last_mut().unwrap())
}
unsafe fn full2_region(h:u64)->Result<Full2Region,u32>{
    (&*ptr::addr_of!(FULL2_REGIONS)).iter().find(|r|r.0==h).map(|r|r.1.clone()).ok_or(6)
}
unsafe fn full2_region_set(h:u64,r:Full2Region)->Result<u64,u32>{
    let n=full2_region_kind(&r);let t=&mut *ptr::addr_of_mut!(FULL2_REGIONS);
    let v=t.iter_mut().find(|v|v.0==h).ok_or(6u32)?;v.1=r;Ok(n)
}
fn full2_region_kind(r:&Full2Region)->u64{if r.is_empty(){1}else if r.len()==1{2}else{3}}
fn full2_rect(r:PaintRect)->Full2Region{if direct_rect_nonempty(r){alloc::vec![r]}else{alloc::vec::Vec::new()}}
fn full2_contains(r:&Full2Region,x:i32,y:i32)->bool{r.iter().any(|v|x>=v[0]&&x<v[2]&&y>=v[1]&&y<v[3])}
fn full2_combine(a:&Full2Region,b:&Full2Region,mode:u32)->Result<Full2Region,u32>{
    if mode==5{return Ok(a.clone());}if !(1..=4).contains(&mode){return Err(87);}
    let mut xs=alloc::vec::Vec::new();let mut ys=alloc::vec::Vec::new();
    for r in a.iter().chain(b){xs.extend_from_slice(&[r[0],r[2]]);ys.extend_from_slice(&[r[1],r[3]]);}
    xs.sort_unstable();xs.dedup();ys.sort_unstable();ys.dedup();
    if xs.len()>128||ys.len()>128{return Err(8);}
    let mut out:Full2Region=alloc::vec::Vec::new();
    for yy in ys.windows(2){let mut run:Option<i32>=None;
        for xx in xs.windows(2){let av=full2_contains(a,xx[0],yy[0]);let bv=full2_contains(b,xx[0],yy[0]);
            let yes=match mode{1=>av&&bv,2=>av||bv,3=>av^bv,_=>av&&!bv};
            if yes{if run.is_none(){run=Some(xx[0]);}}else if let Some(left)=run.take(){out.push([left,yy[0],xx[0],yy[1]]);}
        }
        if let Some(left)=run{out.push([left,yy[0],*xs.last().unwrap(),yy[1]]);}
        if out.len()>256{return Err(8);}
    }
    // Merge vertically adjacent equal spans.
    let mut merged:Full2Region=alloc::vec::Vec::new();
    for r in out{if let Some(v)=merged.iter_mut().find(|v|v[0]==r[0]&&v[2]==r[2]&&v[3]==r[1]){v[3]=r[3];}else{merged.push(r);}}
    Ok(merged)
}
unsafe fn full2_region_create(r:Full2Region)->Result<u64,u32>{
    let t=&mut *ptr::addr_of_mut!(FULL2_REGIONS);if t.len()>=256{return Err(8);}
    let h=FULL2_NEXT;FULL2_NEXT=FULL2_NEXT.checked_add(1).ok_or(8u32)?;t.push((h,r));Ok(h)
}
unsafe fn full2_point_out(at:u64,p:[i32;2])->Result<(),u32>{
    if at!=0{let q=phys(at,8,true).ok_or(998u32)?;ptr::write_unaligned(q.cast::<i32>(),p[0]);ptr::write_unaligned(q.add(4).cast::<i32>(),p[1]);}Ok(())
}
unsafe fn full2_surface(h:u64)->Result<PaintRect,u32>{
    let dc=(&*ptr::addr_of!(DIRECT_DC)).get(h,DIRECT_THREAD_CURRENT as u32+1).ok_or(6u32)?;
    match dc.target{
        crate::compat_dc::Target::Memory=>{let (i,_)=direct_bitmap_dc(h)?;let b=&(&*ptr::addr_of!(DIRECT_BITMAPS))[i];Ok([0,0,b.w as i32,b.height as i32])},
        crate::compat_dc::Target::Screen=>Ok([0,0,DIRECT_DISPLAY.0 as i32,DIRECT_DISPLAY.1 as i32]),
        crate::compat_dc::Target::Window(w)=>{let r=(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(w).ok_or(1400u32)?;Ok([0,0,r[2],r[3]])}
    }
}
unsafe fn full2_pixel(h:u64,p:[i32;2],color:u32)->Result<(),u32>{
    let r=full2_surface(h)?;let s=&full2_dc(h)?.state;
    let x=p[0].checked_sub(s.origin[0]).ok_or(87u32)?;let y=p[1].checked_sub(s.origin[1]).ok_or(87u32)?;
    if x>=0&&y>=0&&x<r[2]&&y<r[3]&&s.clip.as_ref().is_none_or(|v|full2_contains(v,x,y)){direct_bitmap_pixel(h,x,y,Some(color))?;}Ok(())
}
unsafe fn full2_pen(h:u64)->Result<Option<u32>,u32>{
    let d=(&*ptr::addr_of!(DIRECT_DC)).get(h,DIRECT_THREAD_CURRENT as u32+1).ok_or(6u32)?;
    match (&*ptr::addr_of!(DIRECT_GDI)).get(d.state.pen){Some(crate::compat_gdi::Object::Pen{style,color,..})=>if style==5{Ok(None)}else if style==0{Ok(Some(color))}else{Err(50)},_=>Err(6)}
}
unsafe fn full2_brush(h:u64)->Result<Option<u32>,u32>{
    let d=(&*ptr::addr_of!(DIRECT_DC)).get(h,DIRECT_THREAD_CURRENT as u32+1).ok_or(6u32)?;
    match (&*ptr::addr_of!(DIRECT_GDI)).get(d.state.brush){Some(crate::compat_gdi::Object::Brush{style,color,..})=>if style==1{Ok(None)}else if style==0{Ok(Some(color))}else{Err(50)},_=>Err(6)}
}
unsafe fn full2_line(h:u64,a:[i32;2],b:[i32;2])->Result<(),u32>{
    let Some(color)=full2_pen(h)? else{return Ok(());};
    if a.iter().chain(b.iter()).any(|v|v.unsigned_abs()>32768){return Err(87);}
    let (mut x,mut y)=(a[0],a[1]);let dx=(b[0]-x).abs();let dy=-(b[1]-y).abs();
    let sx=if x<b[0]{1}else{-1};let sy=if y<b[1]{1}else{-1};let mut e=dx+dy;
    while x!=b[0]||y!=b[1]{full2_pixel(h,[x,y],color)?;let t=2*e;if t>=dy{e+=dy;x+=sx;}if t<=dx{e+=dx;y+=sy;}}
    Ok(())
}
unsafe fn full2_shape(h:u64,r:PaintRect,ellipse:bool)->Result<(),u32>{
    if !direct_rect_nonempty(r)||r.iter().any(|v|v.unsigned_abs()>32768)||r[2]-r[0]>2048||r[3]-r[1]>2048{return Err(87);}
    let pen=full2_pen(h)?;let brush=full2_brush(h)?;
    let w=(r[2]-r[0])as i64;let hh=(r[3]-r[1])as i64;
    for y in r[1]..r[3]{for x in r[0]..r[2]{
        let inside=|x:i32,y:i32|{let dx=2*(x-r[0])as i64+1-w;let dy=2*(y-r[1])as i64+1-hh;dx*dx*hh*hh+dy*dy*w*w<=w*w*hh*hh};
        if ellipse&&!inside(x,y){continue;}
        let edge=if ellipse{!inside(x-1,y)||!inside(x+1,y)||!inside(x,y-1)||!inside(x,y+1)}else{x==r[0]||x==r[2]-1||y==r[1]||y==r[3]-1};
        if let Some(c)=if edge{pen.or(brush)}else{brush}{full2_pixel(h,[x,y],c)?;}
    }}Ok(())
}
unsafe fn full2_polygon(h:u64,at:u64,count:usize,closed:bool)->Result<u64,u32>{
    if !(2..=256).contains(&count){return Err(87);}
    let p=phys(at,count*8,false).ok_or(998u32)?;let mut points=alloc::vec::Vec::new();
    for i in 0..count{let v=[ptr::read_unaligned(p.add(i*8).cast::<i32>()),ptr::read_unaligned(p.add(i*8+4).cast::<i32>())];if v.iter().any(|v|v.unsigned_abs()>32768){return Err(87);}points.push(v);}
    if closed{
        let minx=points.iter().map(|p|p[0]).min().unwrap();let maxx=points.iter().map(|p|p[0]).max().unwrap();
        let miny=points.iter().map(|p|p[1]).min().unwrap();let maxy=points.iter().map(|p|p[1]).max().unwrap();
        if maxx-minx>1024||maxy-miny>1024{return Err(87);}
        if let Some(c)=full2_brush(h)?{for y in miny..maxy{for x in minx..maxx{
            let mut inside=false;for i in 0..count{let a=points[i];let b=points[(i+1)%count];
                if (a[1]>y)!=(b[1]>y){let dy=(b[1]-a[1])as i64;let lhs=(x-a[0])as i64*dy;let rhs=(b[0]-a[0])as i64*(y-a[1])as i64;if if dy>0{lhs<rhs}else{lhs>rhs}{inside=!inside;}}}
            if inside{full2_pixel(h,[x,y],c)?;}
        }}}
    }
    for ab in points.windows(2){full2_line(h,ab[0],ab[1])?;}
    if closed{full2_line(h,points[count-1],points[0])?;}Ok(1)
}
unsafe fn full2_gdi(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    match id{
        707|708|709|712=>{let s=&mut full2_dc(x)?.state;let slot=if id==709{&mut s.brush}else if id==712{&mut s.point}else{&mut s.origin};
            full2_point_out(w,*slot)?;let p=[y as i32,z as i32];*slot=if id==708{[slot[0].wrapping_add(p[0]),slot[1].wrapping_add(p[1])]}else{p};Ok(1)},
        710=>{let s=&mut full2_dc(x)?.state;let old=s.color;s.color=y as u32&0xffffff;Ok(old as u64)},
        711=>{let o=full2_dc(x)?.state.origin;let n=z as u32 as usize;if n>4096{return Err(87);}if n==0{return Ok(1);}let p=phys(y,n*8,true).ok_or(998u32)?;
            for k in 0..n{for j in 0..2{let q=p.add(k*8+j*4).cast::<i32>();ptr::write_unaligned(q,ptr::read_unaligned(q).wrapping_add(o[j]));}}Ok(1)},
        713=>{let a=full2_dc(x)?.state.point;let b=[y as i32,z as i32];full2_line(x,a,b)?;full2_dc(x)?.state.point=b;Ok(1)},
        714|715=>{full2_shape(x,[y as i32,z as i32,w as i32,arg(f,40).ok_or(998u32)? as i32],id==715)?;Ok(1)},
        716|717=>full2_polygon(x,y,z as u32 as usize,id==716),
        718=>full2_region_create(full2_rect(direct_rect_read(x)?)),
        719=>full2_region_create(full2_rect([x as i32,y as i32,z as i32,w as i32])),
        720=>{let r=if y==0{None}else{Some(full2_region(y)?)};let n=r.as_ref().map_or(2,full2_region_kind);full2_dc(x)?.state.clip=r;Ok(n)},
        721|722=>{let surface=full2_surface(x)?;let s=&mut full2_dc(x)?.state;let o=s.origin;
            let r=full2_rect([(y as i32).wrapping_sub(o[0]),(z as i32).wrapping_sub(o[1]),(w as i32).wrapping_sub(o[0]),(arg(f,40).ok_or(998u32)? as i32).wrapping_sub(o[1])]);
            let a=s.clip.clone().unwrap_or_else(||full2_rect(surface));let b=full2_combine(&a,&r,if id==721{4}else{1})?;let n=full2_region_kind(&b);s.clip=Some(b);Ok(n)},
        723=>{let a=full2_region(y)?;let b=if w==5{alloc::vec::Vec::new()}else{full2_region(z)?};full2_region_set(x,full2_combine(&a,&b,w as u32)?)},
        724=>{let Some(r)=full2_dc(x)?.state.clip.clone()else{return Ok(0);};full2_region_set(y,r)?;Ok(1)},
        725=>{let surface=full2_surface(x)?;let s=&full2_dc(x)?.state;let o=s.origin;let r=direct_rect_read(y)?;
            let r=[r[0].wrapping_sub(o[0]),r[1].wrapping_sub(o[1]),r[2].wrapping_sub(o[0]),r[3].wrapping_sub(o[1])];let clip=s.clip.clone().unwrap_or_else(||full2_rect(surface));
            Ok(clip.iter().any(|v|direct_rect_intersect(*v,r).is_some())as u64)},
        726=>{let dc=(&*ptr::addr_of!(DIRECT_DC)).get(x,DIRECT_THREAD_CURRENT as u32+1).ok_or(6u32)?;
            let slot=full2_dc(x)?;if slot.saved.len()>=32{return Err(8);}slot.saved.push((dc.state,slot.state.clone()));Ok(slot.saved.len()as u64)},
        727=>{let slot=full2_dc(x)?;let n=y as i32;let k=if n<0{slot.saved.len()as i32+n}else{n-1};
            if k<0||k as usize>=slot.saved.len(){return Err(87);}let (old,state)=slot.saved[k as usize].clone();
            let t=&mut *ptr::addr_of_mut!(DIRECT_DC);let cur=t.get_mut(x,DIRECT_THREAD_CURRENT as u32+1).ok_or(6u32)?;cur.state=old;slot.state=state;slot.saved.truncate(k as usize);Ok(1)},
        _=>Err(87)
    }
}
unsafe fn full2_notify_clip(){if let Some(&h)=(&*ptr::addr_of!(FULL3_VIEWERS)).first(){if let Some(owner)=direct_window_owner(h){let _=direct_message_post(owner,DirectMessage{hwnd:h,id:0x308,wparam:0,lparam:0});}}for &h in &*ptr::addr_of!(FULL2_LISTENERS){if let Some(owner)=direct_window_owner(h){let _=direct_message_post(owner,DirectMessage{hwnd:h,id:0x031d,wparam:0,lparam:0});}}}
unsafe fn full2_clip_open()->bool{FULL2_CLIP_OPEN.is_some_and(|v|v.0==DIRECT_THREAD_CURRENT)}
unsafe fn full2_user(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    match id{
        688=>{let old=d.long(x,-16).ok_or(1400u32)?;let new=if y==0{old|0x08000000}else{old&!0x08000000};d.set_long(x,-16,new).ok_or(1400u32)?;
            if old!=new{let owner=direct_window_owner(x).ok_or(1400u32)?;direct_message_post(owner,DirectMessage{hwnd:x,id:0x000a,wparam:(y!=0)as u64,lparam:0})?;}Ok((old&0x08000000!=0)as u64)},
        689=>{if x!=0&&direct_window_owner(x)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}let old=d.set_focus(x).ok_or(1400u32)?;
            if old!=x{if let Some(o)=direct_window_owner(old){let _=direct_message_post(o,DirectMessage{hwnd:old,id:8,wparam:x,lparam:0});}
                if let Some(o)=direct_window_owner(x){let _=direct_message_post(o,DirectMessage{hwnd:x,id:7,wparam:old,lparam:0});}}Ok(old)},
        690|691=>{let r=d.rect(x).ok_or(1400u32)?;if !d.position(x,0,r,0x13){return Err(87);}if id==690{FULL2_FOREGROUND=x;}Ok(1)},
        692=>{d.rect(x).ok_or(1400u32)?;Ok(x)}, // owned-popup chains are not modeled
        693|694=>{let r=d.rect(x).ok_or(1400u32)?;let p=phys(y,44,id==693).ok_or(998u32)?;if ptr::read_unaligned(p.cast::<u32>())!=44{return Err(87);}
            let t=&mut *ptr::addr_of_mut!(FULL2_PLACEMENT);
            if id==693{let mut v=t.iter().find(|v|v.0==x).map(|v|v.1).unwrap_or([44,0,1,0,0,0,0,0,0,0,0]);let style=d.long(x,-16).unwrap_or(0);v[2]=if style&0x20000000!=0{2}else if style&0x01000000!=0{3}else if d.visible(x){1}else{0};
                for(j,n)in [r[0],r[1],r[0].saturating_add(r[2]),r[1].saturating_add(r[3])].iter().enumerate(){v[7+j]=*n as u32;}for(j,n)in v.iter().enumerate(){ptr::write_unaligned(p.add(j*4).cast::<u32>(),*n);}Ok(1)
            }else{let mut v=[0u32;11];for(j,n)in v.iter_mut().enumerate(){*n=ptr::read_unaligned(p.add(j*4).cast::<u32>());}
                let ww=(v[9]as i32).checked_sub(v[7]as i32).ok_or(87u32)?;let hh=(v[10]as i32).checked_sub(v[8]as i32).ok_or(87u32)?;
                if v[2]>11||v[1]&!3!=0||!d.move_window(x,v[7]as i32,v[8]as i32,ww,hh){return Err(87);}
                let old=d.long(x,-16).unwrap_or(0)&!0x21000000;d.set_long(x,-16,old|if v[2]==2{0x20000000}else if v[2]==3{0x01000000}else{0});d.show(x,v[2]!=0);
                if let Some(i)=t.iter().position(|a|a.0==x){t[i].1=v;}else if t.len()<128{t.push((x,v));}Ok(1)}
        },
        695=>{if y!=0||z&!0x10003!=0{return Err(50);}direct_user_call(296,x,0)},
        696=>{let color=crate::compat_dc::system_color(x as u32).ok_or(87u32)?;let t=&mut *ptr::addr_of_mut!(FULL2_BRUSHES);
            if let Some(v)=t.iter().find(|v|v.0==x as u32){return Ok(v.1);}let h=direct_gdi_call(268,color as u64,0,0)?;t.push((x as u32,h));Ok(h)},
        697=>{if x!=0&&direct_window_owner(x).is_none(){return Err(1400);}if FULL2_CLIP_OPEN.is_some(){return Err(5);}FULL2_CLIP_OPEN=Some((DIRECT_THREAD_CURRENT,x));Ok(1)},
        698=>{if !full2_clip_open(){return Err(1418);}FULL2_CLIP_OPEN=None;Ok(1)},
        699=>{if !full2_clip_open(){return Err(1418);}let t=&mut *ptr::addr_of_mut!(FULL2_CLIP_DATA);for (_,h) in t.drain(..){let q=Frame{rcx:h,..EMPTY_THREAD_FRAME};let _=direct_kernel_bulk(680,&q);}FULL2_CLIP_OWNER=FULL2_CLIP_OPEN.unwrap().1;full2_notify_clip();Ok(1)},
        700=>{if !full2_clip_open()||FULL2_CLIP_OWNER==0{return Err(1418);}if x==0||x>0xffff||y==0{return Err(87);}
            if !(&*ptr::addr_of!(DIRECT_GLOBAL)).iter().any(|v|v.h==y&&v.ptr!=0&&v.locks==0){return Err(6);}
            let t=&mut *ptr::addr_of_mut!(FULL2_CLIP_DATA);if t.iter().any(|v|v.1==y&&v.0!=x as u32){return Err(87);}
            if let Some(i)=t.iter().position(|v|v.0==x as u32){let old=t[i].1;if old!=y{let q=Frame{rcx:old,..EMPTY_THREAD_FRAME};direct_kernel_bulk(680,&q)?;t[i].1=y;}}
            else{if t.len()>=64{return Err(8);}t.push((x as u32,y));}full2_notify_clip();Ok(y)},
        701=>{if !full2_clip_open(){return Err(1418);}Ok((&*ptr::addr_of!(FULL2_CLIP_DATA)).iter().find(|v|v.0==x as u32).map_or(0,|v|v.1))},
        702=>Ok((&*ptr::addr_of!(FULL2_CLIP_DATA)).iter().any(|v|v.0==x as u32)as u64),
        703|704=>{d.rect(x).ok_or(1400u32)?;let t=&mut *ptr::addr_of_mut!(FULL2_LISTENERS);if id==703{if t.contains(&x){return Err(87);}if t.len()>=64{return Err(8);}t.push(x);}else{let i=t.iter().position(|v|*v==x).ok_or(87u32)?;t.remove(i);}Ok(1)},
        705=>{d.rect(x).ok_or(1400u32)?;let r=(&*ptr::addr_of!(DIRECT_PAINT)).iter().find(|v|v.hwnd==x).map(|v|v.dirty.clone()).unwrap_or_default();full2_region_set(y,r)},
        706=>{if z!=0||w&!0x7ff!=0||w&0x500!=0{return Err(50);}if w&1!=0{direct_paint_api(487,x,y,(w&4!=0)as u64)?;}if w&8!=0{direct_paint_api(488,x,y,0)?;}Ok(1)},
        _=>Err(87)
    }
}
unsafe fn full2_kernel(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z)=(f.rcx,f.rdx,f.r8);
    match id{
        728=>Ok(x.rotate_left(17)^0x5a6c193b1d8e724f),
        729=>Ok((x^0x5a6c193b1d8e724f).rotate_right(17)),
        730=>{if !full3_process(x,0x1000)&&!full3_process(x,0x400){return Err(6);}if !write32(y,259){return Err(998);}Ok(1)},
        731=>{if y&!15!=0{return Err(87);}let mut cmd=alloc::vec::Vec::new();if x!=0{for i in 0..1024{let c=direct_format_unit(x,i,true)?;if c==0{break;}if i==1023{return Err(87);}cmd.push(c);}}
            FULL2_RESTART=Some((cmd,y as u32));Ok(0)},
        732=>{FULL2_RESTART=None;Ok(0)},
        733=>{if !full3_process(x,0x1000)&&!full3_process(x,0x400){return Err(6);}let Some((cmd,flags))=(&*ptr::addr_of!(FULL2_RESTART)).as_ref()else{return Err(1168);};
            let p=phys(z,4,true).ok_or(998u32)?;let cap=ptr::read_unaligned(p.cast::<u32>())as usize;let need=cmd.len()+1;
            if !write32(z,need as u32)||!write32(f.r9,*flags){return Err(998);}if y==0||cap<need{return Err(122);}
            let out=phys(y,need*2,true).ok_or(998u32)?;for(i,c)in cmd.iter().enumerate(){ptr::write_unaligned(out.add(i*2).cast::<u16>(),*c);}ptr::write_unaligned(out.add(cmd.len()*2).cast::<u16>(),0);Ok(0)},
        _=>Err(87)
    }
}
fn full2_match(s:&[u16],pat:&[u16])->bool{
    let(mut i,mut j,mut star,mut retry)=(0,0,None,0);
    while i<s.len(){if j<pat.len()&&(pat[j]==63||upper_unit(pat[j])==upper_unit(s[i])){i+=1;j+=1;}
        else if j<pat.len()&&pat[j]==42{star=Some(j);j+=1;retry=i;}
        else if let Some(k)=star{retry+=1;i=retry;j=k+1;}else{return false;}}
    while j<pat.len()&&pat[j]==42{j+=1;}j==pat.len()
}
unsafe fn full2_read_w(at:u64,limit:usize)->Result<alloc::vec::Vec<u16>,u32>{
    let mut v=alloc::vec::Vec::new();for i in 0..limit{let c=direct_format_unit(at,i,true)?;if c==0{return Ok(v);}v.push(c);}Err(206)
}
unsafe fn full2_write_w(at:u64,v:&[u16])->Result<(),u32>{
    let p=phys(at,(v.len()+1)*2,true).ok_or(998u32)?;for(i,c)in v.iter().enumerate(){ptr::write_unaligned(p.add(i*2).cast::<u16>(),*c);}ptr::write_unaligned(p.add(v.len()*2).cast::<u16>(),0);Ok(())
}
unsafe fn full2_path(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    match id{
        734=>{let a=full2_read_w(x,32768)?;let p=full2_read_w(y,4096)?;Ok(p.split(|c|*c==59).any(|p|p==[42,46,42]||full2_match(&a,p))as u64)},
        735=>{if w!=0||z==0||z>32768{return Err(87);}let a=full2_read_w(y,32768)?;let n=z as usize-1;
            let out=if a.len()<=n{a}else if n<=3{alloc::vec![46;n]}else{let mut b=a[..n-3].to_vec();b.extend_from_slice(&[46,46,46]);b};
            full2_write_w(x,&out)?;Ok(1)},
        736=>{if w!=0{return Err(87);}let a=full2_read_w(x,32768)?;let prefix=[102,105,108,101,58,47,47,47];
            if a.len()<8||!a[..8].iter().zip(prefix).all(|(a,b)|upper_unit(*a)==upper_unit(b)){return Err(87);}
            let mut out=alloc::vec::Vec::new();let mut i=8;while i<a.len(){let c=a[i];if c==37{if i+2>=a.len(){return Err(87);}let hex=|v:u16|->Option<u16>{match v{48..=57=>Some(v-48),65..=70=>Some(v-55),97..=102=>Some(v-87),_=>None}};
                    let d=hex(a[i+1]).ok_or(87u32)?*16+hex(a[i+2]).ok_or(87u32)?;if d==0||d>127{return Err(50);}out.push(if d==47{92}else{d});i+=3;
                }else{if c==35||c==63{return Err(87);}out.push(if c==47{92}else{c});i+=1;}}
            if out.len()<3||out[1]!=58||out[2]!=92{return Err(87);}let p=phys(z,4,true).ok_or(998u32)?;let cap=ptr::read_unaligned(p.cast::<u32>())as usize;
            if cap<=out.len(){write32(z,(out.len()+1)as u32);return Err(122);}full2_write_w(y,&out)?;write32(z,out.len()as u32);Ok(0)},
        _=>Err(87)
    }
}
unsafe fn direct_full2(id:usize,f:&Frame)->Result<u64,u32>{
    match id{
        687=>{if direct_window_owner(f.rcx).is_none(){return Err(1400);}let flags=f.rdx as u32;if flags&!7!=0||flags&1!=0&&flags&6!=0{return Err(87);}
            let t=&mut *ptr::addr_of_mut!(FULL2_TEXTURE);if let Some(i)=t.iter().position(|v|v.0==f.rcx){t[i].1=flags;}else{if t.len()>=128{return Err(8);}t.push((f.rcx,flags));}Ok(0)},
        688..=706=>full2_user(id,f),
        707..=727=>full2_gdi(id,f),
        728..=733=>full2_kernel(id,f),
        734..=736=>full2_path(id,f),
        _=>Err(87)
    }
}

/* FULL03: isolated GUI callbacks, timer queues, private file/process
   metadata and memory bitmap operations. No host input or process access. */
#[derive(Clone,Copy)]
struct Full3Callback{proc:u64,sp:u64,rip:u64,cb:u64,owner:usize,id:usize,args:[u64;4],index:usize,list:[u64;64],len:usize,out:u64}
static mut FULL3_CALLBACKS:alloc::vec::Vec<Full3Callback>=alloc::vec::Vec::new();
static mut FULL3_DEFER:alloc::vec::Vec<(u64,alloc::vec::Vec<(u64,u64,[i32;4],u32)>)>=alloc::vec::Vec::new();
static mut FULL3_NEXT:u64=0x5e200000;
static mut FULL3_LAYER:alloc::vec::Vec<(u64,u32,u8,u32)>=alloc::vec::Vec::new();
static mut FULL3_CURSOR:u64=0;
static mut FULL3_CURSOR_COUNT:i32=0;
static mut FULL3_CURSOR_POS:[i32;2]=[0;2];
#[derive(Clone,Copy)]struct Full3Timer{h:u64,id:u64,owner:usize,period:u64,due:u64}
static mut FULL3_TIMERS:alloc::vec::Vec<Full3Timer>=alloc::vec::Vec::new();
static mut FULL3_VIEWERS:alloc::vec::Vec<u64>=alloc::vec::Vec::new();
static mut FULL3_LOCK:u64=0;
static mut FULL3_TRACK:alloc::vec::Vec<(u64,u32,u32)>=alloc::vec::Vec::new();
static mut FULL3_ENV:alloc::vec::Vec<(alloc::vec::Vec<u8>,Option<alloc::vec::Vec<u8>>)>=alloc::vec::Vec::new();
static mut FULL3_PROCESS:alloc::vec::Vec<(u64,u32)>=alloc::vec::Vec::new();
static mut FULL3_SNAP:alloc::vec::Vec<(u64,bool)>=alloc::vec::Vec::new();
static mut FULL3_STREAMS:alloc::vec::Vec<u64>=alloc::vec::Vec::new();
unsafe fn full3_handle()->Result<u64,u32>{let h=FULL3_NEXT;FULL3_NEXT=h.checked_add(1).ok_or(8u32)?;Ok(h)}
unsafe fn full3_close(h:u64)->bool{
    let p=&mut *ptr::addr_of_mut!(FULL3_PROCESS);if let Some(i)=p.iter().position(|v|v.0==h){p.swap_remove(i);return true;}
    let t=&mut *ptr::addr_of_mut!(FULL3_SNAP);if let Some(i)=t.iter().position(|v|v.0==h){t.swap_remove(i);return true;}false
}
unsafe fn full3_stream_close(h:u64)->bool{let t=&mut *ptr::addr_of_mut!(FULL3_STREAMS);if let Some(i)=t.iter().position(|v|*v==h){t.swap_remove(i);true}else{false}}
unsafe fn direct_full3_reset(){
    (&mut *ptr::addr_of_mut!(FULL3_CALLBACKS)).clear();(&mut *ptr::addr_of_mut!(FULL3_DEFER)).clear();
    (&mut *ptr::addr_of_mut!(FULL3_LAYER)).clear();(&mut *ptr::addr_of_mut!(FULL3_TIMERS)).clear();
    (&mut *ptr::addr_of_mut!(FULL3_VIEWERS)).clear();(&mut *ptr::addr_of_mut!(FULL3_TRACK)).clear();
    (&mut *ptr::addr_of_mut!(FULL3_PROCESS)).clear();(&mut *ptr::addr_of_mut!(FULL3_SNAP)).clear();(&mut *ptr::addr_of_mut!(FULL3_STREAMS)).clear();
    FULL3_CURSOR=0;FULL3_CURSOR_COUNT=0;FULL3_CURSOR_POS=[0;2];FULL3_LOCK=0;
}
unsafe fn full3_prune(){
    (&mut *ptr::addr_of_mut!(FULL3_TIMERS)).retain(|v|v.h==0||direct_window_owner(v.h).is_some());
    (&mut *ptr::addr_of_mut!(FULL3_LAYER)).retain(|v|direct_window_owner(v.0).is_some());
    (&mut *ptr::addr_of_mut!(FULL3_TRACK)).retain(|v|direct_window_owner(v.0).is_some());
    (&mut *ptr::addr_of_mut!(FULL3_VIEWERS)).retain(|v|direct_window_owner(*v).is_some());
    if FULL3_LOCK!=0&&direct_window_owner(FULL3_LOCK).is_none(){FULL3_LOCK=0;}
}
unsafe fn full3_poll_timers(){
    let now=platform::ticks();
    for t in &mut *ptr::addr_of_mut!(FULL3_TIMERS){
        if now<t.due{continue;}
        t.due=now.saturating_add(t.period);
        if !(&*ptr::addr_of!(DIRECT_MSG_QUEUE)).iter().any(|(o,m,_)|*o==t.owner&&m.hwnd==t.h&&m.id==0x113&&m.wparam==t.id){
            let _=direct_message_post(t.owner,DirectMessage{hwnd:t.h,id:0x113,wparam:t.id,lparam:0});
        }
    }
}
unsafe fn full3_callback_deliver(f:&mut Frame)->bool{
    let Some(c)=(&*ptr::addr_of!(FULL3_CALLBACKS)).last()else{return false;};
    let mut a=c.args;if matches!(c.id,737|738){a[0]=c.list[c.index];}
    if !write64(c.cb,FULL3_CALLBACK_RETURN){return false;}
    f.rsp=c.cb;f.rip=c.proc;f.rcx=a[0];f.rdx=a[1];f.r8=a[2];f.r9=a[3];true
}
unsafe fn full3_callback_begin(f:&mut Frame,id:usize,proc:u64,args:[u64;4],list:[u64;64],len:usize,out:u64)->Result<Option<u64>,u32>{
    if proc==0||!direct_callback_valid(proc)||(&*ptr::addr_of!(FULL3_CALLBACKS)).len()>=8{return Err(87);}
    if len==0{return Ok(Some(1));}
    let cb=f.rsp.checked_sub(96).ok_or(998u32)?;
    if cb%16!=8||cb<direct_thread_bounds().0||phys(cb,96,true).is_none(){return Err(998);}
    (&mut *ptr::addr_of_mut!(FULL3_CALLBACKS)).push(Full3Callback{proc,sp:f.rsp,rip:f.rip,cb,owner:DIRECT_THREAD_CURRENT,id,args,index:0,list,len,out});
    if !full3_callback_deliver(f){(&mut *ptr::addr_of_mut!(FULL3_CALLBACKS)).pop();return Err(998);}Ok(None)
}
unsafe fn full3_callback_tail(ret:u64,sp:u64)->bool{
    ret==FULL3_CALLBACK_RETURN&&(&*ptr::addr_of!(FULL3_CALLBACKS)).last().is_some_and(|c|c.cb==sp&&c.owner==DIRECT_THREAD_CURRENT)
}
unsafe fn full3_callback_return(f:&mut Frame)->bool{
    let t=&mut *ptr::addr_of_mut!(FULL3_CALLBACKS);let Some(c)=t.last_mut()else{return false;};
    if c.owner!=DIRECT_THREAD_CURRENT||f.cs!=0x23||f.rsp!=c.cb+8{return false;}
    let result=f.rcx;
    if matches!(c.id,737|738)&&result!=0{
        c.index+=1;
        while c.index<c.len&&direct_window_owner(c.list[c.index]).is_none(){c.index+=1;}
        if c.index<c.len{return full3_callback_deliver(f);}
    }
    let c=t.pop().unwrap();f.rsp=c.sp;f.rip=c.rip;
    f.rax=match c.id{737|833=>1,738|739=>(result!=0)as u64,742=>{if c.out!=0&&!write64(c.out,result){return false;}1},743=>1,_=>result};
    DIRECT_API_CALLS+=1;serial::write("H5K: DIRECT_FULL3_CALLBACK_RETURNED|");serial::line(DIRECT_NAMES[c.id]);true
}
unsafe fn full3_call_window(f:&mut Frame,id:usize,h:u64,msg:u32,wp:u64,lp:u64,out:u64)->Result<Option<u64>,u32>{
    if direct_window_owner(h)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}
    let proc=(&*ptr::addr_of!(DIRECT_DESKTOP)).procedure(h).ok_or(1400u32)?;
    // Reuse synchronous common-control implementation; custom WNDPROC
    // uses the checked callback gate. Subclass dispatch is retained for
    // SendDlgItemMessage through the existing message path.
    if id==741{direct_message_callback(f,DirectMessage{hwnd:h,id:msg,wparam:wp,lparam:lp},741)?;return Ok(None);}
    if proc==DIRECT_COMMON_PROC{
        let v=direct_common_message(DirectMessage{hwnd:h,id:msg,wparam:wp,lparam:lp},true)?;
        if id==742{if out!=0&&!write64(out,v){return Err(998);}return Ok(Some(1));}
        return Ok(Some(if id==743{1}else{v}));
    }
    full3_callback_begin(f,id,proc,[h,msg as u64,wp,lp],[0;64],1,out)
}
unsafe fn full3_user(id:usize,f:&mut Frame)->Result<Option<u64>,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let v=match id{
        737|738=>{
            if id==737&&x!=0&&d.rect(x).is_none(){return Err(1400);}
            if id==738&&(x==0||x>DIRECT_THREAD_LIMIT as u64){return Err(1444);}
            let mut list=[0;64];let mut n=0;
            for i in 0..crate::winwindow::WINDOW_LIMIT{if let Some(h)=d.handle_at(i){
                let yes=if id==737{if x==0{true}else{d.is_child(x,h)}}else{d.parent(h)==Some(0)&&direct_window_owner(h)==Some(x as usize-1)};
                if yes&&h!=x{list[n]=h;n+=1;}
            }}
            return full3_callback_begin(f,id,y,[0,z,0,0],list,n,0)
        },
        739=>{let mut r=direct_monitor_rect().ok_or(50u32)?;
            if x!=0&&(&*ptr::addr_of!(DIRECT_DC)).get(x,DIRECT_THREAD_CURRENT as u32+1).is_none(){return Err(6);}
            if y!=0{let Some(q)=direct_rect_intersect(r,direct_rect_read(y)?)else{return Ok(Some(1));};r=q;}
            let scratch=f.rsp.checked_sub(48).ok_or(998u32)?;let p=phys(scratch,16,true).ok_or(998u32)?;direct_paint_write_rect(p,r);
            return full3_callback_begin(f,id,z,[DIRECT_MONITOR,x,scratch,w],[0;64],1,0)
        },
        740=>{if d.rect(y).is_none(){return Err(1400);}let lp=arg(f,40).ok_or(998u32)?;
            if x==DIRECT_COMMON_PROC{return Ok(Some(direct_common_message(DirectMessage{hwnd:y,id:z as u32,wparam:w,lparam:lp},true)?));}
            return full3_callback_begin(f,id,x,[y,z,w,lp],[0;64],1,0)
        },
        741=>{let h=d.dialog_item(x,y as u32).ok_or(1400u32)?;let lp=arg(f,40).ok_or(998u32)?;return full3_call_window(f,id,h,z as u32,w,lp,0)},
        742=>{let flags=arg(f,40).ok_or(998u32)?;let out=arg(f,56).ok_or(998u32)?;if flags&!0x2b!=0{return Err(87);}if out!=0&&phys(out,8,true).is_none(){return Err(998);}
            return full3_call_window(f,id,x,y as u32,z,w,out)},
        743=>{if d.rect(x).is_none(){return Err(1400);}if direct_pending_paint(x,0,0).is_none(){1}else{return full3_call_window(f,id,x,0x0f,0,0,0)}},
        744=>{if x>64{return Err(87);}let t=&mut *ptr::addr_of_mut!(FULL3_DEFER);if t.len()>=16{return Err(8);}let h=full3_handle()?;let mut v=alloc::vec::Vec::new();v.try_reserve(x as usize).map_err(|_|8u32)?;t.push((h,v));h},
        745=>{let r=[w as i32,arg(f,40).ok_or(998u32)? as i32,arg(f,48).ok_or(998u32)? as i32,arg(f,56).ok_or(998u32)? as i32];let flags=arg(f,64).ok_or(998u32)? as u32;
            direct_pos_validate(y,z,r,flags)?;let t=&mut *ptr::addr_of_mut!(FULL3_DEFER);let q=t.iter_mut().find(|q|q.0==x).ok_or(6u32)?;if q.1.len()>=64{return Err(8);}q.1.push((y,z,r,flags));x},
        746=>{let t=&mut *ptr::addr_of_mut!(FULL3_DEFER);let i=t.iter().position(|q|q.0==x).ok_or(6u32)?;let (_,q)=t.swap_remove(i);for &(h,a,r,flags) in &q{direct_pos_validate(h,a,r,flags)?;}for (h,a,r,flags) in q{direct_pos_commit(h,a,r,flags)?;}1},
        747=>{let mut r=direct_rect_read(x)?;let border=if y&0x00040000!=0{8}else if y&0x00800000!=0{1}else{0};let edge=if w&0x200!=0{2}else{0};let b=border+edge;
            r[0]=r[0].saturating_sub(b);r[2]=r[2].saturating_add(b);r[3]=r[3].saturating_add(b);
            r[1]=r[1].saturating_sub(b+if y&0x00c00000==0x00c00000{23}else{0}+if z!=0{19}else{0});
            let p=phys(x,16,true).ok_or(998u32)?;direct_paint_write_rect(p,r);1},
        748=>{let ex=d.long(x,-20).ok_or(1400u32)?;if ex&0x80000==0||w==0||w&!3!=0{return Err(87);}let t=&mut *ptr::addr_of_mut!(FULL3_LAYER);
            let item=(x,y as u32&0xffffff,z as u8,w as u32);if let Some(i)=t.iter().position(|v|v.0==x){t[i]=item;}else{if t.len()>=64{return Err(8);}t.push(item);}1},
        749=>{if x!=0&&!(&*ptr::addr_of!(DIRECT_GUI_RESOURCES)).iter().any(|r|r.handle==x&&r.kind==12){return Err(6);}let old=FULL3_CURSOR;FULL3_CURSOR=x;old},
        750=>{FULL3_CURSOR_COUNT=if x!=0{FULL3_CURSOR_COUNT.saturating_add(1)}else{FULL3_CURSOR_COUNT.saturating_sub(1)};FULL3_CURSOR_COUNT as i64 as u64},
        751=>{full2_point_out(x,FULL3_CURSOR_POS)?;if x==0{return Err(998);}1},
        752=>{if x!=0&&direct_window_owner(x)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}if w!=0{return Err(50);}
            let period=(z as u32).clamp(10,0x7fffffff)as u64;let period=period.div_ceil(10);let id=if y==0||x==0{full3_handle()?}else{y};
            let t=&mut *ptr::addr_of_mut!(FULL3_TIMERS);let q=Full3Timer{h:x,id,owner:DIRECT_THREAD_CURRENT,period,due:platform::ticks().saturating_add(period)};
            if let Some(i)=t.iter().position(|v|v.h==x&&v.id==id&&v.owner==DIRECT_THREAD_CURRENT){t[i]=q;}else{if t.len()>=128{return Err(8);}t.push(q);}id},
        753=>{let t=&mut *ptr::addr_of_mut!(FULL3_TIMERS);let i=t.iter().position(|v|v.h==x&&v.id==y&&v.owner==DIRECT_THREAD_CURRENT).ok_or(87u32)?;t.swap_remove(i);1},
        754=>{d.rect(x).ok_or(1400u32)?;let t=&mut *ptr::addr_of_mut!(FULL3_VIEWERS);let old=t.first().copied().unwrap_or(0);t.retain(|h|*h!=x);if t.len()>=64{return Err(8);}t.insert(0,x);old},
        755=>{let t=&mut *ptr::addr_of_mut!(FULL3_VIEWERS);let i=t.iter().position(|h|*h==x).ok_or(1400u32)?;if t.get(i+1).copied().unwrap_or(0)!=y{return Err(87);}t.remove(i);1},
        756=>{if x==0{FULL3_LOCK=0;1}else{d.rect(x).ok_or(1400u32)?;if FULL3_LOCK!=0{return Err(170);}FULL3_LOCK=x;1}},
        757=>{let r=d.rect(x).ok_or(1400u32)?;let p=phys(z,60,true).ok_or(998u32)?;if ptr::read_unaligned(p.cast::<u32>())!=60{return Err(87);}
            let bar=match y as i32{-6=>0,-5=>1,-4=>2,_=>return Err(87)};
            let v=(&*ptr::addr_of!(DIRECT_SCROLL)).iter().find(|v|v.hwnd==x&&v.bar==bar).copied().unwrap_or(DirectScroll{hwnd:x,bar,min:0,max:100,page:0,pos:0,track:0});
            let sr=d.screen_rect(x).ok_or(1400u32)?;let horizontal=bar==0;let rect=if horizontal{[sr[0],sr[3]-17,sr[2],sr[3]]}else if bar==1{[sr[2]-17,sr[1],sr[2],sr[3]]}else{sr};
            let length=if horizontal{r[2]}else{r[3]};let track=length.saturating_sub(34).max(0);let total=(v.max as i64-v.min as i64+1).max(1);let thumb=((track as i64*v.page as i64)/total).clamp(0,track as i64)as i32;
            let top=17+(((track-thumb)as i64*(v.pos as i64-v.min as i64).max(0))/total).clamp(0,track as i64)as i32;
            ptr::write_bytes(p.add(4),0,56);direct_paint_write_rect(p.add(4),rect);ptr::write_unaligned(p.add(20).cast::<i32>(),17);ptr::write_unaligned(p.add(24).cast::<i32>(),top);ptr::write_unaligned(p.add(28).cast::<i32>(),top+thumb);1},
        758=>{let r=d.screen_rect(x).ok_or(1400u32)?;let h=d.menu(x).ok_or(1400u32)?;if h==0||y as i32!=-3||z!=0{return Err(87);}let p=phys(w,48,true).ok_or(998u32)?;
            if ptr::read_unaligned(p.cast::<u32>())!=48{return Err(87);}ptr::write_bytes(p.add(4),0,44);direct_paint_write_rect(p.add(4),[r[0],r[1],r[2],r[1].saturating_add(19)]);ptr::write_unaligned(p.add(24).cast::<u64>(),h);1},
        759=>return full3_track(x).map(Some),
        760=>{let flags=arg(f,40).ok_or(998u32)?;if flags&!0x400!=0{return Err(87);}let menu=&mut *ptr::addr_of_mut!(DIRECT_MENUS);let pos=flags&0x400!=0;
            let a=y as u32;let b=z as u32;let check=w as u32;if a>b||b-a>512||check<a||check>b{return Err(87);}
            if menu.get(x,check,pos).is_none(){return Err(1456);}for k in a..=b{if let Some(mut item)=menu.get(x,k,pos){item.state=if k==check{item.state|8}else{item.state&!8};if k==check{item.typ|=0x200;}if !menu.set(x,k,pos,item){return Err(1456);}}}1},
        _=>return Err(87)
    };Ok(Some(v))
}
unsafe fn full3_track(at:u64)->Result<u64,u32>{
    let p=phys(at,24,true).ok_or(998u32)?;if ptr::read_unaligned(p.cast::<u32>())!=24{return Err(87);}
    let flags=ptr::read_unaligned(p.add(4).cast::<u32>());let h=ptr::read_unaligned(p.add(8).cast::<u64>());
    let ms=ptr::read_unaligned(p.add(16).cast::<u32>());if direct_window_owner(h).is_none()||flags&!0xc0000013!=0{return Err(87);}
    let t=&mut *ptr::addr_of_mut!(FULL3_TRACK);
    if flags&0x40000000!=0{let v=t.iter().find(|v|v.0==h).copied().unwrap_or((h,0,0));ptr::write_unaligned(p.add(4).cast::<u32>(),v.1);ptr::write_unaligned(p.add(16).cast::<u32>(),v.2);}
    else if flags&0x80000000!=0{if let Some(i)=t.iter().position(|v|v.0==h){t[i].1&=!(flags&0x13);if t[i].1==0{t.swap_remove(i);}}}
    else{let item=(h,flags&0x13,if ms==u32::MAX{400}else{ms});if item.1==0{return Err(87);}if let Some(i)=t.iter().position(|v|v.0==h){t[i]=item;}else{if t.len()>=64{return Err(8);}t.push(item);}}Ok(1)
}
unsafe fn full3_process(h:u64,rights:u32)->bool{h==u64::MAX||(&*ptr::addr_of!(FULL3_PROCESS)).iter().any(|v|v.0==h&&v.1&rights==rights)}
fn full3_path_bytes(p:crate::trialfs::Path,prefix:&[u8])->alloc::vec::Vec<u8>{let mut v=prefix.to_vec();v.extend_from_slice(p.bytes());v}
unsafe fn full3_format_message(id:usize,f:&Frame)->Result<u64,u32>{
    let wide=id==761;let flags=f.rcx as u32;if flags&!0x1f00!=0||flags&0x2000!=0{return Err(50);}
    let msg=if flags&0x400!=0{
        let n=c_len(f.rdx,wide).ok_or(998u32)?;if n>4096{return Err(87);}let mut v=alloc::vec::Vec::new();for i in 0..n{v.push(direct_format_unit(f.rdx,i,wide)?);}v
    }else if flags&0x1000!=0{
        let msg=match f.r8 as u32{0=>"The operation completed successfully.",2=>"The system cannot find the file specified.",3=>"The system cannot find the path specified.",5=>"Access is denied.",6=>"The handle is invalid.",8=>"Not enough memory resources are available to process this command.",32=>"The process cannot access the file because it is being used by another process.",87=>"The parameter is incorrect.",122=>"The data area passed to a system call is too small.",126=>"The specified module could not be found.",127=>"The specified procedure could not be found.",183=>"Cannot create a file when that file already exists.",998=>"Invalid access to memory location.",_=>return Err(317)};
        let mut v:alloc::vec::Vec<u16>=msg.encode_utf16().collect();v.extend_from_slice(&[13,10]);v
    }else{return Err(87);};
    if flags&0x200==0&&msg.contains(&37){return Err(50);}
    let cap=arg(f,40).ok_or(998u32)? as usize;let step=if wide{2}else{1};
    let allocated=flags&0x100!=0;let need=msg.len()+1;
    let out=if allocated{let h=direct_heap_alloc((need.max(cap)*step)as u64);if h==0{return Err(8);}if !write64(f.r9,h){release(h);return Err(998);}h}else{if cap<need{return Err(122);}f.r9};
    let p=phys(out,need*step,true).ok_or(998u32)?;for(i,c)in msg.iter().enumerate(){if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),*c);}else{*p.add(i)=direct_format_convert(*c,true,false)as u8;}}ptr::write_bytes(p.add(msg.len()*step),0,step);Ok(msg.len()as u64)
}
unsafe fn full3_kernel(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    match id{
        761|762=>full3_format_message(id,f),
        763=>{if w&!8!=0{return Err(50);}let p=fs().handle_info(x)?.path;let path=full3_path_bytes(p,b"\\\\?\\C:\\");let n=direct_string(y,z,&path,true,false);if n==0{return Err(998);}Ok(n)},
        764=>{let p=direct_path(x,true).ok_or(123u32)?;fs().attrs(p)?;let path=full3_path_bytes(p,b"C:\\");let n=direct_string(y,z,&path,true,false);if n==0{return Err(998);}Ok(n)},
        765=>{let e=fs().handle_info(x)?;let (n,kind)=match y as u32{0=>(40,0),1=>(24,1),4=>(8,4),_=>return Err(50)};if w<n{return Err(122);}let p=phys(z,n as usize,true).ok_or(998u32)?;ptr::write_bytes(p,0,n as usize);
            if kind==0{for(i,t)in e.times.iter().enumerate(){ptr::write_unaligned(p.add(i*8).cast::<u64>(),*t);}ptr::write_unaligned(p.add(24).cast::<u64>(),e.times[2]);ptr::write_unaligned(p.add(32).cast::<u32>(),e.attrs);}
            else if kind==1{ptr::write_unaligned(p.cast::<u64>(),(e.size as u64).div_ceil(4096)*4096);ptr::write_unaligned(p.add(8).cast::<u64>(),e.size as u64);ptr::write_unaligned(p.add(16).cast::<u32>(),1);*p.add(21)=(e.attrs&16!=0)as u8;}
            else{ptr::write_unaligned(p.cast::<u32>(),e.attrs);}Ok(1)},
        766=>{if y>1||w!=0||arg(f,40)!=Some(0)||arg(f,48).is_none_or(|v|v&!2!=0){return Err(50);}find_first(x,z)},
        767=>{if y!=0||w!=0{return Err(87);}let p=direct_path(x,true).ok_or(123u32)?;let e=fs().info(p).ok_or(2u32)?;if e.attrs&16!=0{return Err(38);}let q=phys(z,600,true).ok_or(998u32)?;ptr::write_bytes(q,0,600);ptr::write_unaligned(q.cast::<u64>(),e.size as u64);full2_write_w(z+8,&[58,58,36,68,65,84,65])?;
            let t=&mut *ptr::addr_of_mut!(FULL3_STREAMS);if t.len()>=32{return Err(8);}let h=full3_handle()?;t.push(h);Ok(h)},
        768=>{if z!=1||y!=0||x&!0x101411!=0{return Err(5);}let t=&mut *ptr::addr_of_mut!(FULL3_PROCESS);if t.len()>=64{return Err(8);}let h=full3_handle()?;t.push((h,x as u32));Ok(h)},
        769=>{if !full3_process(x,0x1000)&&!full3_process(x,0x400){return Err(5);}if y!=0{return Err(50);}let p=phys(w,4,true).ok_or(998u32)?;let cap=ptr::read_unaligned(p.cast::<u32>()) as u64;let path=direct_module_path(0).ok_or(6u32)?;
            if cap<=path.len()as u64{return Err(122);}let n=direct_string(z,cap,path,true,false);if n==0||!write32(w,n as u32){return Err(998);}Ok(1)},
        770=>{if x&!0x80000002!=0||x&2==0||y>1{return Err(50);}let t=&mut *ptr::addr_of_mut!(FULL3_SNAP);if t.len()>=32{return Err(8);}let h=full3_handle()?;t.push((h,false));Ok(h)},
        771|772=>{let t=&mut *ptr::addr_of_mut!(FULL3_SNAP);let q=t.iter_mut().find(|v|v.0==x).ok_or(6u32)?;if id==772{return Err(18);}
            let p=phys(y,568,true).ok_or(998u32)?;if ptr::read_unaligned(p.cast::<u32>())<568{return Err(24);}ptr::write_bytes(p.add(4),0,564);ptr::write_unaligned(p.add(8).cast::<u32>(),1);ptr::write_unaligned(p.add(28).cast::<u32>(),DIRECT_THREADS.iter().filter(|t|t.state!=THREAD_FREE&&t.state!=THREAD_EXITED).count()as u32);
            let name=if NATIVE_EDITOR_ACTIVE{b"notepad++.exe".as_slice()}else{b"chrome.exe".as_slice()};direct_string(y+44,260,name,true,false);q.1=true;Ok(1)},
        773=>{let mut key=[0u8;260];let n=read_ascii(x,true,&mut key).ok_or(87u32)?;if n==0||key[..n].contains(&b'='){return Err(87);}let val=if y==0{None}else{let mut buf=[0u8;4096];let n=read_ascii(y,true,&mut buf).ok_or(87u32)?;Some(buf[..n].to_vec())};
            let t=&mut *ptr::addr_of_mut!(FULL3_ENV);if let Some(i)=t.iter().position(|v|v.0.eq_ignore_ascii_case(&key[..n])){t[i].1=val;}else{if t.len()>=128{return Err(8);}t.push((key[..n].to_vec(),val));}Ok(1)},
        774=>{if !direct_lcid(x)||!matches!(y,0x100|0x200){return Err(1004);}let n=if w as i32==-1{c_len(z,false).ok_or(998u32)?+1}else if w as i32>0{w as usize}else{return Err(87);};if n>65536{return Err(87);}let p=phys(z,n,false).ok_or(998u32)?;
            let mut v=alloc::vec::Vec::new();for i in 0..n{let c=legacy_decode(1252,*p.add(i));let c=if y==0x100{char::from_u32(c as u32).and_then(|c|c.to_lowercase().next()).unwrap_or('\0')as u16}else{upper_unit(c)};v.push(direct_format_convert(c,true,false)as u8);}
            let dst=arg(f,40).ok_or(998u32)?;let cap=arg(f,48).ok_or(998u32)?;if cap!=0{if cap<n as u64{return Err(122);}let q=phys(dst,n,true).ok_or(998u32)?;ptr::copy_nonoverlapping(v.as_ptr(),q,n);}Ok(n as u64)},
        775=>{if !direct_lcid(x)||y!=1{return Err(1004);}let n=if w as i32==-1{c_len(z,false).ok_or(998u32)?+1}else if w as i32>0{w as usize}else{return Err(87);};if n>65536{return Err(87);}let p=phys(z,n,false).ok_or(998u32)?;let out=arg(f,40).ok_or(998u32)?;let q=phys(out,n*2,true).ok_or(998u32)?;
            for i in 0..n{let u=legacy_decode(1252,*p.add(i));let c=char::from_u32(u as u32).ok_or(1113u32)?;let mut flags=0x200u16;if c.is_uppercase(){flags|=1;}if c.is_lowercase(){flags|=2;}if c.is_ascii_digit(){flags|=4;}if c.is_whitespace(){flags|=8;}if c.is_ascii_punctuation(){flags|=16;}if c.is_control(){flags|=32;}if c==' '||c=='\t'{flags|=64;}if c.is_ascii_hexdigit(){flags|=128;}if c.is_alphabetic(){flags|=256;}ptr::write_unaligned(q.add(i*2).cast::<u16>(),flags);}Ok(1)},
        776=>{fs().handle_info(x)?;Ok(1)}, // synchronous private file service has no pending overlapped operations
        _=>Err(87)
    }
}
unsafe fn full3_dib_header(at:u64)->Result<(usize,usize,bool,usize),u32>{
    let p=phys(at,40,false).ok_or(998u32)?;let size=ptr::read_unaligned(p.cast::<u32>());let w=ptr::read_unaligned(p.add(4).cast::<i32>());let h=ptr::read_unaligned(p.add(8).cast::<i32>());
    let planes=ptr::read_unaligned(p.add(12).cast::<u16>());let bpp=ptr::read_unaligned(p.add(14).cast::<u16>());let compression=ptr::read_unaligned(p.add(16).cast::<u32>());
    if size<40||w<=0||w>4096||h==0||h.unsigned_abs()>4096||planes!=1||!matches!(bpp,24|32)||compression!=0{return Err(50);}Ok((w as usize,h.unsigned_abs()as usize,h<0,bpp as usize/8))
}
unsafe fn full3_dib_color(p:*const u8)->u32{*p.add(2)as u32|((*p.add(1)as u32)<<8)|((*p as u32)<<16)}
unsafe fn full3_gdi(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    match id{
        777|778=>{
            if (&*ptr::addr_of!(DIRECT_DC)).get(x,DIRECT_THREAD_CURRENT as u32+1).is_none(){return Err(6);}
            let bits=arg(f,40).ok_or(998u32)?;let info=arg(f,48).ok_or(998u32)?;if arg(f,56)!=Some(0){return Err(50);}
            let i=direct_bitmap_index(y).ok_or(6u32)?;let b=&mut (&mut *ptr::addr_of_mut!(DIRECT_BITMAPS))[i];
            if id==778&&bits==0{let p=phys(info,40,true).ok_or(998u32)?;if ptr::read_unaligned(p.cast::<u32>())<40{return Err(87);}ptr::write_unaligned(p.add(4).cast::<i32>(),b.w as i32);ptr::write_unaligned(p.add(8).cast::<i32>(),b.height as i32);ptr::write_unaligned(p.add(12).cast::<u16>(),1);ptr::write_unaligned(p.add(14).cast::<u16>(),32);ptr::write_unaligned(p.add(16).cast::<u32>(),0);ptr::write_unaligned(p.add(20).cast::<u32>(),(b.w*b.height*4)as u32);return Ok(b.height as u64);}
            let (ww,hh,top,step)=full3_dib_header(info)?;if ww!=b.w||hh!=b.height||z>=hh as u64{return Err(87);}
            let n=(w as usize).min(hh-z as usize);let stride=(ww*step+3)&!3;let p=phys(bits,n*stride,id==778).ok_or(998u32)?;
            for row in 0..n{let line=if top{z as usize+row}else{hh-1-z as usize-row};for col in 0..ww{let q=p.add(row*stride+col*step);let i=line*ww+col;
                if id==777{b.pixels[i]=direct_bitmap_color(b.bpp,full3_dib_color(q));}else{let c=b.pixels[i];*q=(c>>16)as u8;*q.add(1)=(c>>8)as u8;*q.add(2)=c as u8;if step==4{*q.add(3)=0;}}}}Ok(n as u64)
        },
        779=>{let dh=arg(f,40).ok_or(998u32)? as i32;let sx=arg(f,48).ok_or(998u32)? as i32;let sy=arg(f,56).ok_or(998u32)? as i32;let sw=arg(f,64).ok_or(998u32)? as i32;let sh=arg(f,72).ok_or(998u32)? as i32;
            let bits=arg(f,80).ok_or(998u32)?;let info=arg(f,88).ok_or(998u32)?;if arg(f,96)!=Some(0)||arg(f,104)!=Some(0x00cc0020){return Err(50);}
            let dw=w as i32;let (ww,hh,top,step)=full3_dib_header(info)?;if dw<=0||dh<=0||dw>4096||dh>4096||sx<0||sy<0||sw<=0||sh<=0||sx as i64+sw as i64>ww as i64||sy as i64+sh as i64>hh as i64{return Err(87);}
            let stride=(ww*step+3)&!3;let p=phys(bits,stride*hh,false).ok_or(998u32)?;let (di,_)=direct_bitmap_dc(x)?;
            let b=&mut (&mut *ptr::addr_of_mut!(DIRECT_BITMAPS))[di];for yy in 0..dh{for xx in 0..dw{let dx=y as i32 as i64+xx as i64;let dy=z as i32 as i64+yy as i64;if dx<0||dy<0||dx>=b.w as i64||dy>=b.height as i64{continue;}
                let sr=sy+(yy*sh/dh);let row=if top{sr as usize}else{hh-1-sr as usize};let col=(sx+xx*sw/dw)as usize;let c=full3_dib_color(p.add(row*stride+col*step));b.pixels[dy as usize*b.w+dx as usize]=direct_bitmap_color(b.bpp,c);}}Ok(sh as u64)},
        780=>{if x&!0x1000f!=0||w!=0||arg(f,40)!=Some(0){return Err(50);}let p=phys(z,16,false).ok_or(998u32)?;if ptr::read_unaligned(p.cast::<u32>())!=0{return Err(50);}direct_gdi_call(270,x&15,y,ptr::read_unaligned(p.add(4).cast::<u32>())as u64)},
        781=>{let dh=arg(f,40).ok_or(998u32)? as i32;let src=arg(f,48).ok_or(998u32)?;let sx=arg(f,56).ok_or(998u32)? as i32;let sy=arg(f,64).ok_or(998u32)? as i32;let sw=arg(f,72).ok_or(998u32)? as i32;let sh=arg(f,80).ok_or(998u32)? as i32;let blend=arg(f,88).ok_or(998u32)? as u32;
            if blend&0xff00ffff!=0{return Err(50);}let alpha=(blend>>16)&255;let dw=w as i32;if dw<=0||dh<=0||sw<=0||sh<=0||dw>4096||dh>4096||sw>4096||sh>4096{return Err(87);}
            let (si,_)=direct_bitmap_dc(src)?;let (di,_)=direct_bitmap_dc(x)?;let t=&mut *ptr::addr_of_mut!(DIRECT_BITMAPS);let b=&t[si];if sx<0||sy<0||sx as i64+sw as i64>b.w as i64||sy as i64+sh as i64>b.height as i64{return Err(87);}let mut data=alloc::vec::Vec::new();for yy in 0..sh{let a=(sy+yy)as usize*b.w+sx as usize;data.extend_from_slice(&b.pixels[a..a+sw as usize]);}
            let b=&mut t[di];for yy in 0..dh{for xx in 0..dw{let dx=y as i32 as i64+xx as i64;let dy=z as i32 as i64+yy as i64;if dx<0||dy<0||dx>=b.w as i64||dy>=b.height as i64{continue;}let a=data[(yy*sh/dh)as usize*sw as usize+(xx*sw/dw)as usize];let k=dy as usize*b.w+dx as usize;let old=b.pixels[k];let mut c=0;for shift in [0,8,16]{c|=((((a>>shift)&255)*alpha+((old>>shift)&255)*(255-alpha)+127)/255)<<shift;}b.pixels[k]=direct_bitmap_color(b.bpp,c);}}Ok(1)},
        782=>{let r=[y as i32,z as i32,w as i32,arg(f,40).ok_or(998u32)? as i32];let ew=arg(f,48).ok_or(998u32)? as i32;let eh=arg(f,56).ok_or(998u32)? as i32;
            if !direct_rect_nonempty(r)||r.iter().any(|v|v.unsigned_abs()>32768)||r[2]-r[0]>2048||r[3]-r[1]>2048||ew<0||eh<0{return Err(87);}
            let rw=ew.min(r[2]-r[0])as i64;let rh=eh.min(r[3]-r[1])as i64;let pen=full2_pen(x)?;let brush=full2_brush(x)?;
            let inside=|a:i32,b:i32|{if a<r[0]||a>=r[2]||b<r[1]||b>=r[3]{return false;}if rw==0||rh==0{return true;}let ax=2*(a-r[0])as i64+1;let ay=2*(b-r[1])as i64+1;let ww=2*(r[2]-r[0])as i64;let hh=2*(r[3]-r[1])as i64;
                let dx=(rw-ax).max(ax-(ww-rw)).max(0);let dy=(rh-ay).max(ay-(hh-rh)).max(0);dx*dx*rh*rh+dy*dy*rw*rw<=rw*rw*rh*rh};
            for yy in r[1]..r[3]{for xx in r[0]..r[2]{if !inside(xx,yy){continue;}let edge=!inside(xx-1,yy)||!inside(xx+1,yy)||!inside(xx,yy-1)||!inside(xx,yy+1);if let Some(c)=if edge{pen.or(brush)}else{brush}{full2_pixel(x,[xx,yy],c)?;}}}Ok(1)},
        _=>Err(87)
    }
}
unsafe fn full3_guid(id:usize,f:&Frame)->Result<u64,u32>{
    if id==783{let p=phys(f.rcx,16,true).ok_or(998u32)?;if !direct_prng(f.rcx,16){return Err(50);}*p.add(7)=(*p.add(7)&15)|0x40;*p.add(8)=(*p.add(8)&63)|0x80;return Ok(0);}
    if f.r8<39{return Ok(0);}let p=phys(f.rcx,16,false).ok_or(998u32)?;let a=ptr::read_unaligned(p.cast::<u32>());let b=ptr::read_unaligned(p.add(4).cast::<u16>());let c=ptr::read_unaligned(p.add(6).cast::<u16>());
    let v=alloc::format!("{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",a,b,c,*p.add(8),*p.add(9),*p.add(10),*p.add(11),*p.add(12),*p.add(13),*p.add(14),*p.add(15));
    full2_write_w(f.rdx,&v.encode_utf16().collect::<alloc::vec::Vec<_>>())?;Ok(39)
}
unsafe fn full3_unicode(f:&Frame)->Result<u64,u32>{
    let n=f.rdx as u32 as usize;if n>65536{return Err(87);}let p=phys(f.rcx,n,false).ok_or(998u32)?;
    let requested=if f.r8==0{0xffff}else{let q=phys(f.r8,4,true).ok_or(998u32)?;ptr::read_unaligned(q.cast::<u32>())};
    let mut flags=0u32;if n%2!=0{flags|=0x200;}if n>=2&&*p==0xff&&*p.add(1)==0xfe{flags|=8;}if n>=2&&*p==0xfe&&*p.add(1)==0xff{flags|=0x80;}
    let mut ascii=n>=2;let mut reverse=n>=2;for i in 0..n/2{let a=*p.add(i*2);let b=*p.add(i*2+1);ascii&=a!=0&&a<128&&b==0;reverse&=b!=0&&b<128&&a==0;if a==0&&b==0{flags|=0x1000;}}
    if ascii{flags|=1;}if reverse{flags|=0x10;}flags&=requested;if f.r8!=0&&!write32(f.r8,flags){return Err(998);}Ok((flags&0xf!=0&&flags&0xff0==0)as u64)
}
unsafe fn direct_full3(id:usize,f:&mut Frame)->Result<Option<u64>,u32>{
    if id<=760{return full3_user(id,f);}
    let v=match id{761..=776=>full3_kernel(id,f)?,777..=782=>full3_gdi(id,f)?,783|784=>full3_guid(id,f)?,785=>full3_unicode(f)?,786=>full3_track(f.rcx)?,_=>return Err(87)};Ok(Some(v))
}

/* FULL04. The twelve UxTheme entries explicitly expose the inactive
   visual-style contract; they are NOT a renderer. Other entries implement
   bounded private runtime operations. Unsupported modes fail closed. */
#[derive(Clone)]
struct Full4Ime{h:u64,hwnd:u64,owner:usize,refs:u32,composition:alloc::vec::Vec<u8>,reading:alloc::vec::Vec<u8>,candidate:[u8;32],window:[u8;28],font:[u8;92]}
struct Full4Provider{h:u64}
struct Full4Hash{h:u64,provider:u64,alg:CngAlgorithm,state:Option<CngHashState>,value:Option<[u8;32]>}
struct Full4Drag{image:crate::wincontrols::OwnedImage,hot:[i32;2],pos:[i32;2],window:u64,visible:bool}
static mut FULL4_IMES:alloc::vec::Vec<Full4Ime>=alloc::vec::Vec::new();
static mut FULL4_PROVIDERS:alloc::vec::Vec<Full4Provider>=alloc::vec::Vec::new();
static mut FULL4_HASHES:alloc::vec::Vec<Full4Hash>=alloc::vec::Vec::new();
static mut FULL4_DRAG:Option<Full4Drag>=None;
static mut FULL4_NEXT:u64=0x5e300000;
static mut FULL4_FILTERS:alloc::vec::Vec<(u64,u32,u32)>=alloc::vec::Vec::new();
static mut FULL4_IMAGE_INFO:alloc::vec::Vec<(u64,usize,u64,u64)>=alloc::vec::Vec::new();
unsafe fn full4_handle()->Result<u64,u32>{let h=FULL4_NEXT;FULL4_NEXT=h.checked_add(1).ok_or(8u32)?;Ok(h)}
unsafe fn direct_full4_reset(){
    (&mut *ptr::addr_of_mut!(FULL4_IMES)).clear();(&mut *ptr::addr_of_mut!(FULL4_PROVIDERS)).clear();(&mut *ptr::addr_of_mut!(FULL4_HASHES)).clear();
    (&mut *ptr::addr_of_mut!(FULL4_FILTERS)).clear();(&mut *ptr::addr_of_mut!(FULL4_IMAGE_INFO)).clear();FULL4_DRAG=None;
}
unsafe fn full4_prune(){
    (&mut *ptr::addr_of_mut!(FULL4_IMES)).retain(|v|direct_window_owner(v.hwnd).is_some());
    (&mut *ptr::addr_of_mut!(FULL4_FILTERS)).retain(|v|direct_window_owner(v.0).is_some());
    if (&*ptr::addr_of!(FULL4_DRAG)).as_ref().is_some_and(|v|v.window!=0&&direct_window_owner(v.window).is_none()){FULL4_DRAG=None;}
}
unsafe fn full4_theme(id:usize,f:&Frame)->u64{
    // No HTHEME can be allocated by OpenThemeData on this classic desktop.
    // Return the applicable failure / no-animation contract, not fake pixels.
    match id{
        795=>0, // BufferedPaintRenderAnimation: none rendered
        796=>{let a=arg(f,56).unwrap_or(0);let b=arg(f,64).unwrap_or(0);if a!=0{let _=write64(a,0);}if b!=0{let _=write64(b,0);}0},
        798=>if direct_window_owner(f.rcx).is_some(){0}else{0x80070578},
        792=>if direct_window_owner(f.rcx).is_none(){0x80070578}else{0x80004001},
        _=>0x80070006
    }
}
unsafe fn full4_ime(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);let t=&mut *ptr::addr_of_mut!(FULL4_IMES);
    if id==799{
        if direct_window_owner(x)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}
        if let Some(v)=t.iter_mut().find(|v|v.hwnd==x){v.refs=v.refs.checked_add(1).ok_or(8u32)?;return Ok(v.h);}
        if t.len()>=64{return Err(8);}let h=full4_handle()?;
        t.push(Full4Ime{h,hwnd:x,owner:DIRECT_THREAD_CURRENT,refs:1,composition:alloc::vec::Vec::new(),reading:alloc::vec::Vec::new(),candidate:[0;32],window:[0;28],font:[0;92]});return Ok(h);
    }
    if id==807{let v=t.iter_mut().find(|v|v.hwnd==x&&v.h==y&&v.owner==DIRECT_THREAD_CURRENT&&v.refs!=0).ok_or(6u32)?;v.refs-=1;return Ok(1);}
    let handle=if id==804{y}else{x};let v=t.iter_mut().find(|v|v.h==handle&&v.owner==DIRECT_THREAD_CURRENT&&v.refs!=0).ok_or(6u32)?;
    match id{
        800=>{
            let data=match y{1=>&v.reading,8=>&v.composition,_=>return Ok((-1i32)as u32 as u64)};
            if w==0{return Ok(data.len()as u64);}let n=(w as u32 as usize).min(data.len())&!1;
            if n!=0{let p=phys(z,n,true).ok_or(998u32)?;ptr::copy_nonoverlapping(data.as_ptr(),p,n);}Ok(n as u64)
        },
        801=>{if y!=0x15||!matches!(z,1|4){return Err(50);}v.composition.clear();v.reading.clear();Ok(1)},
        802|805|806=>{let dst:&mut[u8]=if id==802{&mut v.candidate}else if id==805{&mut v.window}else{&mut v.font};
            let p=phys(y,dst.len(),false).ok_or(998u32)?;dst.copy_from_slice(core::slice::from_raw_parts(p,dst.len()));Ok(1)},
        803=>{if y!=9{return Err(50);}let n=w as u32 as usize;let read=arg(f,40).ok_or(998u32)?;let rn=arg(f,48).ok_or(998u32)? as u32 as usize;
            if n>65536||rn>65536||n%2!=0||rn%2!=0{return Err(87);}
            let a=if n==0{alloc::vec::Vec::new()}else{core::slice::from_raw_parts(phys(z,n,false).ok_or(998u32)?,n).to_vec()};
            let b=if rn==0{alloc::vec::Vec::new()}else{core::slice::from_raw_parts(phys(read,rn,false).ok_or(998u32)?,rn).to_vec()};
            v.composition=a;v.reading=b;Ok(1)},
        804=>{if z!=3{return Err(50);}Ok(0)}, // IME_ESC_QUERY_SUPPORT: no vendor escapes
        _=>Err(87)
    }
}
unsafe fn full4_crypto(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    let providers=&mut *ptr::addr_of_mut!(FULL4_PROVIDERS);let hashes=&mut *ptr::addr_of_mut!(FULL4_HASHES);
    match id{
        808=>{let flags=arg(f,40).ok_or(998u32)? as u32;if y!=0||z!=0||!matches!(w,1|24)||flags&0xf0000000!=0xf0000000||flags&!0xf0000040!=0{return Err(50);}
            if providers.len()>=32{return Err(8);}let h=full4_handle()?;if !write64(x,h){return Err(998);}providers.push(Full4Provider{h});Ok(1)},
        809=>{if !providers.iter().any(|p|p.h==x)||z!=0||w!=0{return Err(87);}let alg=match y{0x8003=>CngAlgorithm::Md5,0x8004=>CngAlgorithm::Sha1,0x800c=>CngAlgorithm::Sha256,_=>return Err(50)};
            if hashes.len()>=64{return Err(8);}let h=full4_handle()?;if !write64(arg(f,40).ok_or(998u32)?,h){return Err(998);}hashes.push(Full4Hash{h,provider:x,alg,state:Some(CngHashState::new(alg,None)),value:None});Ok(1)},
        810=>{let h=hashes.iter_mut().find(|h|h.h==x).ok_or(6u32)?;if w!=0{return Err(87);}let d=h.state.as_mut().ok_or(87u32)?;let n=z as u32 as usize;
            if n!=0{let p=phys(y,n,false).ok_or(998u32)?;d.update(core::slice::from_raw_parts(p,n));}Ok(1)},
        811=>{if arg(f,40)!=Some(0){return Err(87);}let h=hashes.iter_mut().find(|h|h.h==x).ok_or(6u32)?;
            let p=phys(w,4,true).ok_or(998u32)?;let cap=ptr::read_unaligned(p.cast::<u32>()) as usize;let need=if y==2{h.alg.len()}else if matches!(y,1|4){4}else{return Err(87);};
            ptr::write_unaligned(p.cast::<u32>(),need as u32);if z==0{return Ok(1);}if cap<need{return Err(234);}
            let dst=phys(z,need,true).ok_or(998u32)?;if y==2{if h.value.is_none(){let mut d=h.state.take().ok_or(87u32)?;h.value=Some(d.finish());}ptr::copy_nonoverlapping(h.value.as_ref().unwrap().as_ptr(),dst,need);}
            else{let n=if y==4{h.alg.len()as u32}else{match h.alg{CngAlgorithm::Md5=>0x8003,CngAlgorithm::Sha1=>0x8004,CngAlgorithm::Sha256=>0x800c}};ptr::write_unaligned(dst.cast::<u32>(),n);}Ok(1)},
        812=>{let i=hashes.iter().position(|h|h.h==x).ok_or(6u32)?;hashes.swap_remove(i);Ok(1)},
        813=>{if y!=0{return Err(87);}let i=providers.iter().position(|p|p.h==x).ok_or(6u32)?;if hashes.iter().any(|h|h.provider==x){return Err(170);}providers.swap_remove(i);Ok(1)},
        _=>Err(87)
    }
}
unsafe fn full4_invalidate_images(list:u64){
    let t=&mut *ptr::addr_of_mut!(FULL4_IMAGE_INFO);let mut i=0;
    while i<t.len(){if t[i].0==list{let (_,_,a,b)=t.swap_remove(i);let _=direct_gdi_call(271,a,0,0);let _=direct_gdi_call(271,b,0,0);}else{i+=1;}}
}
unsafe fn full4_image(list:u64,index:usize)->Result<crate::wincontrols::OwnedImage,u32>{
    let v=(&*ptr::addr_of!(DIRECT_IMAGE_LISTS)).image(list,index).ok_or(87u32)?;
    if v.bytes.is_empty()||v.w==0||v.h==0{return Err(87);}Ok(crate::wincontrols::OwnedImage{w:v.w,h:v.h,bytes:v.bytes.clone()})
}
fn full4_image_pixel(v:&crate::wincontrols::OwnedImage,x:usize,y:usize)->Option<(u32,bool)>{
    let w=v.w as usize;let h=v.h as usize;if x>=w||y>=h||v.bytes.len()<40{return None;}
    let header=u32::from_le_bytes(v.bytes[0..4].try_into().ok()?)as usize;
    let bpp=u16::from_le_bytes(v.bytes[14..16].try_into().ok()?);
    if header<40||!matches!(bpp,24|32){return None;}
    let step=bpp as usize/8;let stride=(w*step+3)&!3;let pix=header+(h-1-y)*stride+x*step;let p=v.bytes.get(pix..pix+step)?;
    let mstride=w.div_ceil(32)*4;let mask=header+stride*h+(h-1-y)*mstride+x/8;
    let transparent=v.bytes.get(mask).is_some_and(|m|m&(0x80>>(x%8))!=0);
    Some((p[2]as u32|(p[1]as u32)<<8|(p[0]as u32)<<16,transparent))
}
unsafe fn full4_image_bitmap(v:&crate::wincontrols::OwnedImage,mask:bool)->Result<u64,u32>{
    let h=direct_bitmap_create(v.w as i32,v.h as i32,if mask{1}else{32},0)?;
    let i=direct_bitmap_index(h).ok_or(6u32)?;let b=&mut (&mut *ptr::addr_of_mut!(DIRECT_BITMAPS))[i];
    for y in 0..v.h as usize{for x in 0..v.w as usize{let Some((c,m))=full4_image_pixel(v,x,y)else{let _=direct_gdi_call(271,h,0,0);return Err(50);};b.pixels[y*b.w+x]=if mask{if m{0xffffff}else{0}}else{c};}}Ok(h)
}
unsafe fn full4_image_api(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    match id{
        814=>{if (&*ptr::addr_of!(FULL4_DRAG)).is_some(){return Err(170);}let image=full4_image(x,y as u32 as usize)?;
            FULL4_DRAG=Some(Full4Drag{image,hot:[z as i32,w as i32],pos:[0;2],window:0,visible:false});Ok(1)},
        815=>{FULL4_DRAG=None;Ok(0)},
        816=>{let v=(&mut *ptr::addr_of_mut!(FULL4_DRAG)).as_mut().ok_or(6u32)?;if x!=0&&direct_window_owner(x).is_none(){return Err(1400);}v.window=x;v.pos=[y as i32,z as i32];v.visible=true;Ok(1)},
        817=>{let v=(&mut *ptr::addr_of_mut!(FULL4_DRAG)).as_mut().ok_or(6u32)?;v.pos=[x as i32,y as i32];Ok(1)},
        818=>{let v=(&mut *ptr::addr_of_mut!(FULL4_DRAG)).as_mut().ok_or(6u32)?;v.visible=x!=0;Ok(1)},
        819=>{if z&!1!=0{return Err(50);}let v=full4_image(x,y as u32 as usize)?;
            let table=&mut *ptr::addr_of_mut!(DIRECT_GUI_RESOURCES);let slot=table.iter_mut().find(|r|r.handle==0).ok_or(8u32)?;
            let owned=&mut *ptr::addr_of_mut!(DIRECT_SCALED_ICONS);if owned.iter().map(|(_,v)|v.len()).sum::<usize>()+v.bytes.len()>8*1024*1024{return Err(8);}
            let h=DIRECT_GUI_RESOURCE_NEXT;DIRECT_GUI_RESOURCE_NEXT=h.checked_add(1).ok_or(8u32)?;
            *slot=DirectGuiResource{handle:h,module:0,kind:14,id:0,child:0,offset:0,len:v.bytes.len(),w:v.w,h:v.h,shared:false};owned.push((h,v.bytes));Ok(h)},
        820=>{let yy=arg(f,40).ok_or(998u32)? as i32;let style=arg(f,48).ok_or(998u32)?;if style&!1!=0{return Err(50);}let v=full4_image(x,y as u32 as usize)?;
            let (di,_)=direct_bitmap_dc(z)?;let b=&mut (&mut *ptr::addr_of_mut!(DIRECT_BITMAPS))[di];let bg=(&mut *ptr::addr_of_mut!(DIRECT_IMAGE_LISTS)).background(x,None).unwrap_or(0xffffffff);
            for j in 0..v.h as usize{for i in 0..v.w as usize{let(c,m)=full4_image_pixel(&v,i,j).ok_or(50u32)?;let dx=w as i32 as i64+i as i64;let dy=yy as i64+j as i64;
                if dx<0||dy<0||dx>=b.w as i64||dy>=b.height as i64{continue;}if m&&(style&1!=0||bg==0xffffffff){continue;}
                let at=dy as usize*b.w+dx as usize;b.pixels[at]=direct_bitmap_color(b.bpp,if m{bg}else{c});}}Ok(1)},
        821=>{let v=full4_image(x,y as u32 as usize)?;let p=phys(z,40,true).ok_or(998u32)?;
            let t=&mut *ptr::addr_of_mut!(FULL4_IMAGE_INFO);
            let cached=t.iter().find(|q|q.0==x&&q.1==y as usize).copied();
            let (bm,mask)=if let Some((_,_,a,b))=cached{if direct_bitmap_index(a).is_some()&&direct_bitmap_index(b).is_some(){(a,b)}else{return Err(6);}}
                else{if t.len()>=128{return Err(8);}let a=full4_image_bitmap(&v,false)?;let b=match full4_image_bitmap(&v,true){Ok(b)=>b,Err(e)=>{let _=direct_gdi_call(271,a,0,0);return Err(e);}};t.push((x,y as usize,a,b));(a,b)};
            ptr::write_bytes(p,0,40);ptr::write_unaligned(p.cast::<u64>(),bm);ptr::write_unaligned(p.add(8).cast::<u64>(),mask);direct_paint_write_rect(p.add(24),[0,0,v.w as i32,v.h as i32]);Ok(1)},
        _=>Err(87)
    }
}
unsafe fn full4_drop(h:u64)->Result<(u64,usize),u32>{
    let v=(&*ptr::addr_of!(DIRECT_GLOBAL)).iter().find(|v|v.h==h&&v.ptr!=0).ok_or(6u32)?;
    if v.size<20||v.size>1024*1024{return Err(87);}Ok((v.ptr,v.size as usize))
}
unsafe fn full4_drop_api(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);let(at,n)=full4_drop(x)?;let p=phys(at,n,false).ok_or(998u32)?;
    match id{
        822=>{let out=phys(y,8,true).ok_or(998u32)?;ptr::copy_nonoverlapping(p.add(4),out,8);Ok((ptr::read_unaligned(p.add(12).cast::<u32>())==0)as u64)},
        823=>{let off=ptr::read_unaligned(p.cast::<u32>())as usize;let wide=ptr::read_unaligned(p.add(16).cast::<u32>())!=0;let step=if wide{2}else{1};if off<20||off>=n||wide&&off%2!=0{return Err(87);}
            let mut names:alloc::vec::Vec<alloc::vec::Vec<u16>>=alloc::vec::Vec::new();let mut name=alloc::vec::Vec::new();let mut pos=off;let mut done=false;
            while pos+step<=n{let c=if wide{ptr::read_unaligned(p.add(pos).cast::<u16>())}else{legacy_decode(1252,*p.add(pos))};pos+=step;
                if c==0{if name.is_empty(){done=true;break;}if names.len()>=4096{return Err(8);}names.push(core::mem::take(&mut name));}else{name.push(c);}}
            if !done{return Err(87);}if y as u32==u32::MAX{return Ok(names.len()as u64);}let name=names.get(y as u32 as usize).ok_or(87u32)?;
            if z==0||w==0{return Ok(name.len()as u64);}let k=name.len().min(w as u32 as usize-1);full2_write_w(z,&name[..k])?;Ok(k as u64)},
        824=>{let q=Frame{rcx:x,..EMPTY_THREAD_FRAME};direct_kernel_bulk(680,&q)?;Ok(0)},
        _=>Err(87)
    }
}
unsafe fn full4_nt_header(base:u64)->Result<u64,u32>{
    let p=phys(base,64,false).ok_or(998u32)?;if ptr::read_unaligned(p.cast::<u16>())!=0x5a4d{return Err(193);}
    let off=ptr::read_unaligned(p.add(60).cast::<u32>())as u64;if off<64||off>16*1024*1024{return Err(193);}
    let nt=base.checked_add(off).ok_or(193u32)?;let p=phys(nt,24,false).ok_or(998u32)?;
    if ptr::read_unaligned(p.cast::<u32>())!=0x4550{return Err(193);}let opt=ptr::read_unaligned(p.add(20).cast::<u16>())as usize;
    if opt<2{return Err(193);}let q=phys(nt+24,opt,false).ok_or(998u32)?;if !matches!(ptr::read_unaligned(q.cast::<u16>()),0x10b|0x20b){return Err(193);}Ok(nt)
}
unsafe fn full4_kernel(id:usize,f:&mut Frame)->Result<Option<u64>,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    match id{
        827=>{let n=x as u32 as usize;if n==0||n>64{return Err(87);}let p=phys(y,n*8,false).ok_or(998u32)?;let mut hs=alloc::vec::Vec::new();
            for i in 0..n{let h=ptr::read_unaligned(p.add(i*8).cast::<u64>());if hs.contains(&h){return Err(87);}if direct_thread_handle(h,0x100000).is_none()&&!direct_mutex_is(h)&&event_index(h).is_none(){return Err(6);}hs.push(h);}
            if n==1{return direct_thread_wait(f,hs[0],w as u32);}
            if z!=0{return Err(50);} // atomic wait-all and multi-object suspension still outstanding
            for(i,h)in hs.iter().enumerate(){let r=if let Some(j)=direct_thread_handle(*h,0x100000){if DIRECT_THREADS[j].state==THREAD_EXITED{0}else{258}}else if direct_mutex_is(*h){direct_mutex_try_wait(*h,DIRECT_THREAD_CURRENT)?}else{event_wait(*h,0)?};
                if r!=258{return Ok(Some(i as u64+r as u64));}}
            if w as u32==0{Ok(Some(258))}else{Err(50)}},
        828=>{if y!=0{return Err(50);}if !NATIVE_EDITOR_ACTIVE||!direct_thread_safe_switch(){return Err(120);}f.rax=0;if x as u32==0{direct_thread_schedule(f,true);return Ok(None);}
            let t=&mut DIRECT_THREADS[DIRECT_THREAD_CURRENT];t.state=THREAD_WAIT;t.wait=0;t.deadline=platform::ticks().saturating_add((x as u32 as u64).div_ceil(10));direct_thread_schedule(f,true);Ok(None)},
        829=>{if z!=0||w&!1!=0||arg(f,40)!=Some(0)||arg(f,48)!=Some(0){return Err(50);}let dst=direct_path(x,true).ok_or(123u32)?;let src=direct_path(y,true).ok_or(123u32)?;if dst==src{return Err(87);}fs().attrs(dst)?;fs().move_replace(src,dst,true)?;Ok(Some(1))},
        830|832=>{if id==832&&!full3_process(x,1){return Err(5);}if !NATIVE_EDITOR_ACTIVE||!direct_thread_safe_switch(){return Err(50);}
            EXIT=if id==830{x as u32}else{y as u32};H5_TRIAL_STATUS=1;Ok(None)},
        831=>{if DIRECT_THREAD_CURRENT==0||!direct_thread_safe_switch(){return Err(50);}if !direct_free_library(x){return Err(6);}direct_thread_exit(f,y as u32);Ok(None)},
        833=>{if y&!3!=0||y==0{return Err(87);}let scratch=f.rsp.checked_sub(48).ok_or(998u32)?;full2_write_w(scratch,&[48,48,48,48,48,52,48,57])?;
            full3_callback_begin(f,id,x,[scratch,0,0,0],[0;64],1,0)},
        _=>Err(87)
    }
}
unsafe fn full4_user(id:usize,f:&Frame)->Result<u64,u32>{
    let(x,y,z,w)=(f.rcx,f.rdx,f.r8,f.r9);
    match id{
        834=>{let r=direct_rect_read(y)?;if !direct_rect_nonempty(r){return Ok(1);}let (i,_)=direct_bitmap_dc(x)?;let b=&mut (&mut *ptr::addr_of_mut!(DIRECT_BITMAPS))[i];
            let l=r[0].max(0);let t=r[1].max(0);let rr=r[2].min(b.w as i32);let bb=r[3].min(b.height as i32);
            for yy in t..bb{for xx in l..rr{if (xx==r[0]||xx==r[2]-1||yy==r[1]||yy==r[3]-1)&&(xx as i64+yy as i64)&1==0{let k=yy as usize*b.w+xx as usize;b.pixels[k]^=0xffffff;}}}Ok(1)},
        835=>{if x>255||y&0x8000!=0||arg(f,40).ok_or(998u32)?&!1!=0{return Ok(0);}let p=phys(z,256,false).ok_or(998u32)?;
            let shift=*p.add(0x10)&0x80!=0;let caps=*p.add(0x14)&1!=0;let ctrl=*p.add(0x11)&0x80!=0;let alt=*p.add(0x12)&0x80!=0;if alt{return Ok(0);}
            let c=if (65..=90).contains(&x){if ctrl{x-64}else if shift^caps{x}else{x+32}}else if let Some((_,a,b))=DIRECT_KEY_CHARS.iter().find(|v|v.0 as u64==x){if shift{*b as u64}else{*a as u64}}else{match x{8|9|13|27|32=>x,_=>return Ok(0)}};
            let q=phys(w,2,true).ok_or(998u32)?;ptr::write_unaligned(q.cast::<u16>(),c as u16);Ok(1)},
        836=>{if direct_window_owner(x)!=Some(DIRECT_THREAD_CURRENT)||y>0xffff||z>2{return Err(87);}let p=if w==0{None}else{let p=phys(w,8,true).ok_or(998u32)?;if ptr::read_unaligned(p.cast::<u32>())!=8{return Err(87);}Some(p)};
            let t=&mut *ptr::addr_of_mut!(FULL4_FILTERS);let old=t.iter().position(|v|v.0==x&&v.1==y as u32);
            let status=if let Some(i)=old{if t[i].2==z as u32{if z==1{1}else{2}}else{if z==0{t.swap_remove(i);}else{t[i].2=z as u32;}0}}else{if z!=0{if t.len()>=256{return Err(8);}t.push((x,y as u32,z as u32));}0};
            if let Some(p)=p{ptr::write_unaligned(p.add(4).cast::<u32>(),status);}Ok(1)},
        _=>Err(87)
    }
}
unsafe fn direct_full4(id:usize,f:&mut Frame)->Result<Option<u64>,u32>{
    if (827..=833).contains(&id){return full4_kernel(id,f);}
    let v=match id{787..=798=>full4_theme(id,f),799..=807=>full4_ime(id,f)?,808..=813=>full4_crypto(id,f)?,814..=821=>full4_image_api(id,f)?,822..=824=>full4_drop_api(id,f)?,825=>full3_gdi(781,f)?,826=>full4_nt_header(f.rcx)?,834..=836=>full4_user(id,f)?,_=>return Err(87)};Ok(Some(v))
}
unsafe fn direct_full4_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,512,true)else{return false;};ptr::write_bytes(p,0,512);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);let Some(a)=d.register(b"Hi5Full4",entry)else{return false;};let Some(h)=d.create_sync(a,0,[0,0,80,80])else{return false;};DIRECT_WINDOW_OWNERS[0]=(h,DIRECT_THREAD_CURRENT);
    let mut f=Frame{rcx:h,..EMPTY_THREAD_FRAME};let Ok(Some(ime))=direct_full4(799,&mut f)else{return false;};
    f.rcx=ime;f.rdx=8;let mut ok=direct_full4(800,&mut f)==Ok(Some(0));f.rcx=h;f.rdx=ime;ok&=direct_full4(807,&mut f)==Ok(Some(1));
    f=Frame{rcx:at,r9:24,rsp:at+256,..EMPTY_THREAD_FRAME};write64(f.rsp+40,0xf0000000);ok&=direct_full4(808,&mut f)==Ok(Some(1));let provider=ptr::read_unaligned(p.cast::<u64>());
    f.rcx=provider;f.rdx=0x800c;f.r9=0;write64(f.rsp+40,at+8);ok&=direct_full4(809,&mut f)==Ok(Some(1));let hash=ptr::read_unaligned(p.add(8).cast::<u64>());
    ptr::copy_nonoverlapping(b"abc".as_ptr(),p.add(32),3);f.rcx=hash;f.rdx=at+32;f.r8=3;ok&=direct_full4(810,&mut f)==Ok(Some(1));
    f.rdx=2;f.r8=at+64;f.r9=at+16;write32(at+16,32);write64(f.rsp+40,0);ok&=direct_full4(811,&mut f)==Ok(Some(1))&&core::slice::from_raw_parts(p.add(64),4)==[0xba,0x78,0x16,0xbf];
    ok&=direct_full4(812,&mut f)==Ok(Some(1));f.rcx=provider;f.rdx=0;ok&=direct_full4(813,&mut f)==Ok(Some(1));
    f=Frame{rcx:at,..EMPTY_THREAD_FRAME};ok&=direct_full4(826,&mut f)==Err(193);
    ok&=direct_api("IMM32.dll","ImmGetContext")==Some(799)&&direct_api("MSIMG32.dll","AlphaBlend")==Some(825)&&direct_api("KERNEL32.dll","ImmGetContext").is_none();
    f.rcx=0;ok&=direct_full4(787,&mut f)==Ok(Some(0x80070006));
    direct_user_reset();ptr::write_bytes(p,0,512);direct_set_error(0);ok
}

unsafe fn direct_full3_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,512,true)else{return false;};ptr::write_bytes(p,0,512);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);let Some(a)=d.register(b"Hi5Full3Fixture",entry)else{return false;};
    let Some(root)=d.create_sync(a,0,[0,0,120,100])else{return false;};let Some(child)=d.create_sync(a,root,[1,2,30,20])else{return false;};let Some(child2)=d.create_sync(a,child,[1,2,10,10])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(root,DIRECT_THREAD_CURRENT);DIRECT_WINDOW_OWNERS[1]=(child,DIRECT_THREAD_CURRENT);DIRECT_WINDOW_OWNERS[2]=(child2,DIRECT_THREAD_CURRENT);
    // Child relationships require WS_CHILD, not merely an owner HWND.
    if !d.configure(root,0x10000000,0,0)||!d.configure(child,0x50000000,0,1)||!d.configure(child2,0x50000000,0,2){return false;}
    let saved=DIRECT_API_CALLS;let sp=TOP-40;let mut f=Frame{rcx:root,rdx:entry,r8:77,rsp:sp,rip:entry,cs:0x23,..EMPTY_THREAD_FRAME};
    let mut ok=direct_full3(737,&mut f)==Ok(None)&&f.rcx==child&&f.rdx==77&&full3_callback_tail(FULL3_CALLBACK_RETURN,f.rsp);
    f.rsp+=8;f.rcx=1;ok&=full3_callback_return(&mut f)&&f.rcx==child2;f.rsp+=8;f.rcx=0;ok&=full3_callback_return(&mut f)&&f.rsp==sp&&f.rax==1;
    serial::metric("H5K: DIRECT_FULL3_ENUM_FIXTURE=",ok as u64);
    f=Frame{rcx:root,rdx:9,r8:20,..EMPTY_THREAD_FRAME};ok&=direct_full3(752,&mut f)==Ok(Some(9))&&direct_full3(753,&mut f)==Ok(Some(1));
    serial::metric("H5K: DIRECT_FULL3_TIMER_FIXTURE=",ok as u64);
    f=Frame{rcx:at,rdx:at+64,..EMPTY_THREAD_FRAME};ok&=full2_write_w(at,&[72,53,67]).is_ok()&&full2_write_w(at+64,&[79,75]).is_ok()&&direct_full3(773,&mut f)==Ok(Some(1))&&direct_env_get(at,at+128,16,true)==2&&ptr::read_unaligned(p.add(128).cast::<u16>())==79;
    (&mut *ptr::addr_of_mut!(FULL3_ENV)).retain(|v|v.0.as_slice()!=b"H5C");
    serial::metric("H5K: DIRECT_FULL3_ENV_FIXTURE=",ok as u64);
    f=Frame{rcx:at,rdx:at+64,r8:39,..EMPTY_THREAD_FRAME};ptr::write_bytes(p,0,16);ok&=direct_full3(784,&mut f)==Ok(Some(39))&&ptr::read_unaligned(p.add(64).cast::<u16>())==123;
    ok&=direct_api("USER32.dll","EnumChildWindows")==Some(737)&&direct_api("KERNEL32.dll","EnumChildWindows").is_none()&&direct_api("GDI32.dll","RoundRect")==Some(782);
    direct_user_reset();DIRECT_API_CALLS=saved;ptr::write_bytes(p,0,512);direct_set_error(0);ok
}

unsafe fn direct_full2_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,512,true)else{return false;};ptr::write_bytes(p,0,512);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(a)=d.register(b"Hi5Full2Fixture",entry)else{return false;};
    let Some(h)=d.create_sync(a,0,[0,0,100,100])else{return false;};DIRECT_WINDOW_OWNERS[0]=(h,DIRECT_THREAD_CURRENT);
    if !d.configure(h,0x10000000,0,0){return false;}
    let mut f=Frame{rcx:h,rdx:2,..EMPTY_THREAD_FRAME};
    let mut ok=direct_full2(687,&f)==Ok(0)&&(&*ptr::addr_of!(FULL2_TEXTURE)).contains(&(h,2));
    f.rdx=0;ok&=direct_full2(688,&f)==Ok(0)&&d.enabled(h)==Some(false);f.rdx=1;ok&=direct_full2(688,&f)==Ok(1)&&d.enabled(h)==Some(true);
    ok&=direct_full2(689,&f).is_ok()&&d.focus()==h;
    let Ok(dc)=direct_user_call(303,0,0)else{return false;};let Ok(bm)=direct_bitmap_create(16,16,32,0)else{return false;};
    let Ok(pen)=direct_gdi_call(270,0,1,0x123456)else{return false;};ok&=direct_user_call(305,dc,bm).is_ok()&&direct_user_call(305,dc,pen).is_ok();f=Frame{rcx:dc,rdx:2,r8:3,r9:at,..EMPTY_THREAD_FRAME};
    ok&=direct_full2(707,&f)==Ok(1)&&direct_full2(726,&f)==Ok(1);
    f.rdx=4;f.r8=5;ok&=direct_full2(708,&f)==Ok(1);f.rdx=u64::MAX;ok&=direct_full2(727,&f)==Ok(1)&&full2_dc(dc).is_ok_and(|v|v.state.origin==[2,3]);
    f.rdx=0;f.r8=0;ok&=direct_full2(707,&f)==Ok(1);
    f=Frame{rcx:0,rdx:0,r8:8,r9:8,..EMPTY_THREAD_FRAME};let Ok(r)=direct_full2(719,&f)else{return false;};
    f.rcx=dc;f.rdx=r;ok&=direct_full2(720,&f)==Ok(2);f.rdx=1;f.r8=1;f.r9=0;ok&=direct_full2(712,&f)==Ok(1);f.rdx=6;ok&=direct_full2(713,&f)==Ok(1)&&direct_bitmap_pixel(dc,2,1,None)==Ok(0x123456);
    f=Frame{rcx:0x12345678,..EMPTY_THREAD_FRAME};let Ok(encoded)=direct_full2(728,&f)else{return false;};f.rcx=encoded;ok&=direct_full2(729,&f)==Ok(0x12345678);
    f=Frame{rcx:u64::MAX,rdx:at,..EMPTY_THREAD_FRAME};ok&=direct_full2(730,&f)==Ok(1)&&ptr::read_unaligned(p.cast::<u32>())==259;
    ok&=full2_write_w(at,&[97,46,116,120,116]).is_ok()&&full2_write_w(at+32,&[42,46,84,88,84]).is_ok();
    f.rcx=at;f.rdx=at+32;ok&=direct_full2(734,&f)==Ok(1);
    ok&=direct_api("UxTheme.dll","EnableThemeDialogTexture")==Some(687)&&direct_api("GDI32.dll","RestoreDC")==Some(727)&&direct_api("USER32.dll","RestoreDC").is_none();
    let _=direct_user_call(304,dc,0);let _=direct_gdi_call(271,bm,0,0);let _=direct_gdi_call(271,pen,0,0);
    direct_user_reset();ptr::write_bytes(p,0,512);direct_set_error(0);ok
}

unsafe fn direct_full_import_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,256,true)else{return false;};ptr::write_bytes(p,0,256);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(a)=d.register(b"Hi5FullImport",entry)else{return false;};
    let Some(root)=d.create_sync(a,0,[0,0,200,100])else{return false;};
    let Some(child)=d.create_sync(a,root,[10,10,50,20])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(root,DIRECT_THREAD_CURRENT);DIRECT_WINDOW_OWNERS[1]=(child,DIRECT_THREAD_CURRENT);
    if !d.configure(root,0x10000000,0,0)||!d.configure(child,0x50000000,0,42){return false;}
    let mut f=Frame{rcx:a as u64,..EMPTY_THREAD_FRAME};
    let mut ok=direct_user_bulk(652,&f)==Ok(root);
    f.rcx=root;f.r8=a as u64;ok&=direct_user_bulk(653,&f)==Ok(child);
    f.rdx=42;f.r8=at;write32(at,65);
    ok&=direct_user_bulk(656,&f)==Ok(1);f.r9=16;ok&=direct_user_bulk(654,&f)==Ok(1);
    *p=66;*p.add(1)=0;ok&=direct_user_bulk(657,&f)==Ok(1)&&direct_user_bulk(655,&f)==Ok(1)&&*p==66;
    f.r8=123;f.r9=0;ok&=direct_user_bulk(659,&f)==Ok(1);f.r8=at+16;ok&=direct_user_bulk(658,&f)==Ok(123)&&ptr::read_unaligned(p.add(16).cast::<u32>())==1;
    f.rcx=child;ok&=direct_user_bulk(661,&f)==Ok(0)&&direct_user_bulk(660,&f)==Ok(child)&&direct_user_bulk(662,&f)==Ok(1)&&direct_user_bulk(660,&f)==Ok(0);
    f.rcx=root;f.rdx=0;f.r8=at;ptr::write_bytes(p,0,28);write32(at,28);write32(at+4,7);write32(at+12,99);write32(at+16,10);write32(at+20,98);
    ok&=direct_user_bulk(670,&f)==Ok(90)&&direct_user_bulk(667,&f)==Ok(1)&&ptr::read_unaligned(p.add(20).cast::<u32>())==90;
    ok&=direct_user_bulk(668,&f)==Ok(90);f.r8=4;ok&=direct_user_bulk(671,&f)==Ok(90);
    f.r8=at+32;f.r9=at+36;ok&=direct_user_bulk(669,&f)==Ok(1)&&ptr::read_unaligned(p.add(36).cast::<u32>())==99;
    f.r8=0;f.r9=100;f.rsp=at+128;write64(f.rsp+40,0);ok&=direct_user_bulk(672,&f)==Ok(1);
    f.r8=1;ok&=direct_user_bulk(673,&f)==Ok(1);f.rcx=15|(15<<32);ok&=direct_user_bulk(674,&f)==Ok(child);
    f.rcx=root;f.rdx=15|(15<<32);f.r8=3;ok&=direct_user_bulk(675,&f)==Ok(child);
    f=Frame{rcx:2,rdx:64,..EMPTY_THREAD_FRAME};
    let Ok(h)=direct_kernel_bulk(679,&f)else{return false;};f.rcx=h;
    ok&=direct_kernel_bulk(682,&f)==Ok(64)&&direct_kernel_bulk(681,&f).is_ok_and(|v|v!=0)&&direct_kernel_bulk(680,&f)==Err(158)&&direct_kernel_bulk(683,&f)==Ok(0)&&direct_kernel_bulk(680,&f)==Ok(0);
    f.rcx=0;f.rdx=32;let Ok(h)=direct_kernel_bulk(684,&f)else{return false;};ok&=release(h);
    ok&=direct_api("USER32.dll","FindWindowW")==Some(652)&&direct_api("KERNEL32.dll","GlobalAlloc")==Some(679)&&direct_api("GDI32.dll","CreateFontW")==Some(685)&&direct_api("KERNEL32.dll","FindWindowW").is_none();
    direct_user_reset();ptr::write_bytes(p,0,256);ok
}
unsafe fn direct_window_family_fixture(entry:u64)->bool{
    let at=STACK+0x2e00;let Some(p)=phys(at,160,true)else{return false;};ptr::write_bytes(p,0,160);
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=d.register(b"Hi5WindowFamily",entry)else{return false;};
    let Some(a)=d.create_sync(atom,0,[10,20,300,200])else{return false;};
    let Some(b)=d.create_sync(atom,0,[100,200,300,200])else{return false;};
    let Some(c)=d.create_sync(atom,a,[5,6,20,30])else{return false;};
    let Some(e)=d.create_sync(atom,a,[8,9,10,10])else{return false;};
    for(i,h)in [a,b,c,e].iter().enumerate(){DIRECT_WINDOW_OWNERS[i]=(*h,DIRECT_THREAD_CURRENT);}
    if !d.configure(c,0x50000000,0,77)||!d.configure(e,0x58000000,0,88){return false;}
    let mut ok=direct_window_family(550,c,0,0,0)==Ok(e)
        &&direct_window_family(550,c,3,0,0)==Ok(e)
        &&direct_window_family(550,a,5,0,0)==Ok(e)
        &&direct_window_family(553,c,0,0,0)==Ok(1)&&direct_window_family(553,e,0,0,0)==Ok(0)
        &&direct_window_family(549,a,c,0,0)==Err(87)
        &&direct_window_family(549,c,9999,0,0)==Err(1400)
        &&direct_window_family(549,c,b,0,0)==Ok(a)
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).screen_rect(c)==Some([15,26,35,56])
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).dialog_item(b,77)==Some(c)
        &&direct_window_family(549,c,a,0,0)==Ok(b);
    ok&=write32(at,1)&&write32(at+4,2)&&direct_window_family(554,c,at,0,0)==Ok(1)
        &&ptr::read_unaligned(p.cast::<i32>())==16&&ptr::read_unaligned(p.add(4).cast::<i32>())==28
        &&direct_window_family(555,c,at,0,0)==Ok(1)
        &&ptr::read_unaligned(p.cast::<i32>())==1&&ptr::read_unaligned(p.add(4).cast::<i32>())==2
        &&direct_window_family(556,a,b,at,1)==Ok(((-90i32)as u16 as u32|(((-180i32)as u16 as u32)<<16))as u64);
    for(i,v)in [65u16,66,0].iter().enumerate(){ptr::write_unaligned(p.add(32+i*2).cast::<u16>(),*v);}
    ok&=direct_window_family(566,c,at+32,0,0)==Ok(1)&&direct_window_family(557,c,0,0,0)==Ok(2)
        &&direct_window_family(558,c,at+48,2,0)==Ok(1)&&ptr::read_unaligned(p.add(48).cast::<u16>())==65&&ptr::read_unaligned(p.add(50).cast::<u16>())==0
        &&direct_window_family(559,c,at+64,3,0)==Ok(2)&&core::slice::from_raw_parts(p.add(64),3)==b"AB\0";
    direct_paint_write_rect(p.add(80),[0,0,10,10]);direct_paint_write_rect(p.add(96),[5,4,15,8]);
    ok&=direct_window_family(560,at+80,at+80,0,0)==Ok(1)
        &&direct_window_family(561,at+112,at+80,at+96,0)==Ok(1)&&direct_rect_read(at+112)==Ok([5,4,10,8])
        &&direct_window_family(562,at+112,2,3,0)==Ok(1)&&direct_rect_read(at+112)==Ok([7,7,12,11])
        &&direct_window_family(563,at+112,2,1,0)==Ok(1)&&direct_rect_read(at+112)==Ok([5,6,14,12])
        &&direct_window_family(564,at+112,5|(6u64<<32),0,0)==Ok(1)
        &&direct_window_family(564,at+112,14|(6u64<<32),0,0)==Ok(0)
        &&direct_window_family(565,at+112,0,0,0)==Ok(1)&&direct_rect_read(at+112)==Ok([0;4])
        &&direct_window_family(554,c,1,0,0)==Err(998)
        &&direct_api("USER32.dll","SetParent")==Some(549)&&direct_api("KERNEL32.dll","SetParent").is_none();
    ok&=(&mut *ptr::addr_of_mut!(DIRECT_DESKTOP)).set_focus(c)==Some(0)&&direct_window_family(552,0,0,0,0)==Ok(c)
        &&direct_window_family(551,0,0,0,0)==Ok(0);
    direct_user_reset();ptr::write_bytes(p,0,160);ok
}
unsafe fn direct_window_query(id:usize,x:u64,y:u64,z:u64)->Result<u64,u32>{
    let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    match id{
        321=>{
            if desk.rect(x).is_none(){return Err(1400);}
            // Only known default message contracts; no paint or close claims.
            match y as u32{0x81=>Ok(1),0x84=>Ok(1),0x0e|0x0d|0x01|0x18|0x05|0x46|0x47|0x85|0x14=>Ok(0),
                // WM_THEMECHANGED has no default themed resources to release on the classic desktop.
                0x031a=>Ok(0),
                // DefWindowProc does not implement application-private
                // protocols. Once the application explicitly delegates an
                // unhandled WM_USER/WM_APP/registered message here, the
                // default result is zero. This is not SendMessage success
                // emulation: actual control procedures and subclass chains
                // still have their own independent dispatch and validation.
                0x0400..=0xffff=>Ok(0),
                _=>{let _=z;Err(50)}}
        },
        322=>{if desk.rect(x).is_none(){return Err(1400);}if y>11{return Err(87);}let old=desk.visible(x);if !desk.show(x,y!=0){return Err(8);}Ok(old as u64)},
        323=>Ok(desk.rect(x).is_some()as u64),
        324=>Ok(desk.visible(x)as u64),
        325|326=>{
            let r=if id==325{let r=desk.rect(x).ok_or(1400u32)?;[0,0,r[2],r[3]]}else{desk.screen_rect(x).ok_or(1400u32)?};
            let p=phys(y,16,true).ok_or(998u32)?;
            for(i,v)in r.iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<i32>(),*v);}Ok(1)
        },
        327=>desk.parent(x).ok_or(1400),
        _=>Err(87)
    }
}
unsafe fn direct_window_fixture(entry:u64)->bool{
    let name=b"Hi5WindowFixture";let desk=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(atom)=desk.register(name,entry)else{return false;};
    let mut f=Frame{rip:entry,rsp:TOP-40,..EMPTY_THREAD_FRAME};
    if direct_window_begin(&mut f,[20,30,320,240],atom as u64,0,0,0,0,0,DIRECT_BASE,123).is_err(){return false;}
    let h=f.rcx;let sp=f.rsp;let at=f.r9;
    let mut ok=f.rdx==0x81&&phys(at,8,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==123);
    DIRECT_WINDOW_FIXTURE=true;f.rsp=sp+8;ok&=direct_window_return(&mut f,1)&&f.rdx==1&&f.rsp==sp;
    f.rsp=sp+8;ok&=direct_window_return(&mut f,0)&&f.rax==h&&f.rsp==TOP-40&&DIRECT_CREATE_DEPTH==0;
    ok&=direct_window_query(323,h,0,0)==Ok(1)&&direct_window_query(325,h,STACK+0x2c00,0)==Ok(1)
        &&direct_window_query(324,h,0,0)==Ok(0)&&direct_window_query(322,h,1,0)==Ok(0)&&direct_window_query(324,h,0,0)==Ok(1);
    // Default dispatch for private messages must not interpret caller
    // arguments as pointers, modify window state or bypass standard-message
    // coverage checks. Include all three private-message namespaces.
    for msg in [0x400,0x7f4,0x7fff,0x8000,0xbfff,0xc000,0xffff]{
        ok&=direct_window_query(321,h,msg,u64::MAX)==Ok(0);
    }
    ok&=direct_window_query(321,h,0x3ff,0)==Err(50)
        &&direct_window_query(321,h,0x10000,0)==Err(50)
        &&direct_window_query(321,0,0x7f4,0)==Err(1400)
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(h)==Some([20,30,320,240])
        &&(&*ptr::addr_of!(DIRECT_DESKTOP)).visible(h);
    if ok{serial::line("H5K: DIRECT_PRIVATE_DEFAULT_FIXTURE_OK");}
    // Second creation mirrors applications that start with a zero-sized
    // hidden top-level window and size it only after WM_CREATE.
    let mut z=Frame{rip:entry,rsp:TOP-40,..EMPTY_THREAD_FRAME};
    ok&=direct_window_begin(&mut z,[0,0,0,0],atom as u64,0,0,0,0,0,DIRECT_BASE,0x123456789abcdef0).is_ok();
    let zh=z.rcx;let zs=z.rsp;
    ok&=z.rdx==0x81&&(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(zh)==Some([0,0,0,0])
        &&direct_window_long(426,zh,-21,0x123456789abcdef0)==Ok(0)
        &&direct_window_long(424,zh,-21,0)==Ok(0x123456789abcdef0)
        &&direct_window_long(428,zh,-21,0)==Err(1413)
        &&direct_window_long(424,zh,-6,0)==Ok(DIRECT_BASE)
        &&direct_window_long(426,zh,-4,1)==Err(87)
        &&direct_window_long(424,0,-21,0)==Err(1400);
    // A real nested child creation, with the parent callback still active.
    // Exercise the exact tail-call dispatch boundary and reject a forged
    // stack location before running the genuine child callback return.
    DIRECT_CLASS_INFO[atom as usize-1][20..24].copy_from_slice(&8u32.to_le_bytes());
    let mut child=Frame{rip:entry,rsp:zs-40,..EMPTY_THREAD_FRAME};
    ok&=direct_window_begin(&mut child,[0,0,100,100],atom as u64,0,0x40000000,0,zh,9,DIRECT_BASE,0).is_ok();
    let ch=child.rcx;let cs=child.rsp;
    ok&=direct_window_long(424,ch,0,0)==Ok(0)&&direct_window_long(426,ch,0,0x123456789abcdef0)==Ok(0)
        &&direct_window_long(424,ch,0,0)==Ok(0x123456789abcdef0)&&direct_window_long(424,ch,1,0)==Err(1413)
        &&direct_window_long(424,zh,0,0)==Err(1413)&&direct_window_long(428,ch,4,0)==Ok(0x12345678);
    ok&=direct_window_tail_return(DIRECT_WINDOW_RETURN,cs)
        &&!direct_window_tail_return(DIRECT_WINDOW_RETURN,cs+8)
        &&!direct_window_tail_return(DIRECT_WINDOW_RETURN,zs)
        &&!direct_window_tail_return(DIRECT_MSG_RETURN,cs);
    let saved_calls=DIRECT_API_CALLS;
    child.rax=321;child.rip=DIRECT_STUB+321*16+7;child.rdx=0x81;
    direct_dispatch(&mut child);
    ok&=child.rax==1&&DIRECT_WINDOW_TAIL_CALLS==1;
    child.rsp=cs+8;ok&=direct_window_return(&mut child,1)&&child.rdx==1;
    child.rsp=cs+8;ok&=direct_window_return(&mut child,0)&&child.rax==ch&&DIRECT_CREATE_DEPTH==1;
    DIRECT_API_CALLS=saved_calls;
    z.rsp=zs+8;ok&=direct_window_return(&mut z,1)&&z.rdx==1;
    z.rsp=zs+8;ok&=direct_window_return(&mut z,0)&&z.rax==zh&&DIRECT_CREATE_DEPTH==0&&!direct_window_tail_return(DIRECT_WINDOW_RETURN,zs);
    if ok{serial::line("H5K: DIRECT_NESTED_WINDOW_TAIL_FIXTURE_OK");}
    if ok{serial::line("H5K: DIRECT_ZERO_WINDOW_FIXTURE_OK");}
    DIRECT_WINDOW_FIXTURE=false;direct_user_reset();direct_set_error(0);ok
}


// Per-session custom message IDs and per-thread FIFO queues. No cross-process
// pointer marshalling, input translation, or blocking host event loop yet.
type DirectMessage=crate::winwindow::Message;
static mut DIRECT_REGISTERED_MESSAGES:alloc::vec::Vec<alloc::vec::Vec<u16>>=alloc::vec::Vec::new();
static mut DIRECT_MSG_QUEUE:alloc::vec::Vec<(usize,DirectMessage,u32)>=alloc::vec::Vec::new();
static mut DIRECT_WINDOW_OWNERS:[(u64,usize);crate::winwindow::WINDOW_LIMIT]=[(0,0);crate::winwindow::WINDOW_LIMIT];
static mut DIRECT_MSG_REGISTER_OK:u64=0;
static mut DIRECT_MSG_DELIVERED:u64=0;
static mut DIRECT_MSG_EMPTY_WAIT:u64=0;
const DIRECT_MSG_RETURN:u64=DIRECT_GATE+1*16;
#[derive(Clone,Copy)]struct DirectMsgFrame{sp:u64,rip:u64,callback_sp:u64,id:usize,hwnd:u64,sub_seq:u64}
const EMPTY_MSG_FRAME:DirectMsgFrame=DirectMsgFrame{sp:0,rip:0,callback_sp:0,id:0,hwnd:0,sub_seq:0};
static mut DIRECT_MSG_FRAMES:[DirectMsgFrame;8]=[EMPTY_MSG_FRAME;8];
static mut DIRECT_MSG_DEPTH:usize=0;
unsafe fn direct_messages_reset(){
    DIRECT_HOOKS=[EMPTY_DIRECT_HOOK;32];DIRECT_HOOK_NEXT=1;DIRECT_HOOK_DEPTH=0;DIRECT_HOOK_FRAMES=[EMPTY_HOOK_FRAME;8];
    (&mut *ptr::addr_of_mut!(DIRECT_REGISTERED_MESSAGES)).clear();
    (&mut *ptr::addr_of_mut!(DIRECT_MSG_QUEUE)).clear();
    DIRECT_WINDOW_OWNERS=[(0,0);crate::winwindow::WINDOW_LIMIT];DIRECT_MSG_DEPTH=0;DIRECT_MSG_FRAMES=[EMPTY_MSG_FRAME;8];
    DIRECT_MSG_REGISTER_OK=0;DIRECT_MSG_DELIVERED=0;DIRECT_MSG_EMPTY_WAIT=0;
}
unsafe fn direct_prune_window_owners(){
    full4_prune();
    full3_prune();
    if direct_window_owner(DIRECT_CAPTURE_WINDOW).is_none(){DIRECT_CAPTURE_WINDOW=0;}
    (&mut *ptr::addr_of_mut!(DIRECT_SCROLL)).retain(|v|direct_window_owner(v.hwnd).is_some());
    direct_paint_prune();
    for (i,c) in (&mut *ptr::addr_of_mut!(DIRECT_COMMON_WINDOWS)).iter_mut().enumerate(){
        if c.hwnd!=0&&direct_window_owner(c.hwnd).is_none(){*c=EMPTY_COMMON_WINDOW;(*ptr::addr_of_mut!(DIRECT_TAB_ITEMS))[i].clear();(*ptr::addr_of_mut!(DIRECT_TOOLBAR_BUTTONS))[i].clear();(*ptr::addr_of_mut!(DIRECT_REBAR_BANDS))[i].clear();}
        else if c.tab_tooltip!=0&&direct_window_owner(c.tab_tooltip).is_none(){c.tab_tooltip=0;}
    }
    for t in &mut *ptr::addr_of_mut!(DIRECT_THEMES){if t.hwnd!=0&&direct_window_owner(t.hwnd).is_none(){*t=DIRECT_EMPTY_THEME;}}
    for c in &mut *ptr::addr_of_mut!(DIRECT_CARETS){if c.hwnd!=0&&(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(c.hwnd).is_none(){*c=DIRECT_EMPTY_CARET;}}
    (&mut *ptr::addr_of_mut!(DIRECT_SUBCLASSES)).retain(|s|(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(s.hwnd).is_some());
    (&mut *ptr::addr_of_mut!(DIRECT_WINDOW_PROPS)).retain(|p|(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(p.hwnd).is_some());
    for(i,v)in (&mut *ptr::addr_of_mut!(DIRECT_WINDOW_OWNERS)).iter_mut().enumerate(){if v.0!=0&&(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(v.0).is_none(){*v=(0,0);DIRECT_WINDOW_EXTRA[i]=EMPTY_WINDOW_EXTRA;DIRECT_CAPTIONS[i]=EMPTY_DIRECT_CAPTION;}}
}
unsafe fn direct_window_owner(h:u64)->Option<usize>{
    if h==0||(&*ptr::addr_of!(DIRECT_DESKTOP)).rect(h).is_none(){return None;}
    (&*ptr::addr_of!(DIRECT_WINDOW_OWNERS)).iter().find(|v|v.0==h).map(|v|v.1)
}
unsafe fn direct_register_message(at:u64,wide:bool)->Result<u64,u32>{
    if at==0{return Err(87);}
    let step=if wide{2}else{1};
    let mut name=alloc::vec::Vec::new();
    name.try_reserve_exact(255).map_err(|_|8u32)?;
    for i in 0..256usize{
        let p=phys(at.checked_add((i*step)as u64).ok_or(998u32)?,step,false).ok_or(998u32)?;
        let ch=if wide{ptr::read_unaligned(p.cast::<u16>())}else{let c=*p;if c>=128{return Err(1113);}c as u16};
        if ch==0{
            if name.is_empty(){return Err(87);}
            let t=&mut *ptr::addr_of_mut!(DIRECT_REGISTERED_MESSAGES);
            if let Some(i)=t.iter().position(|n|*n==name){return Ok(0xc000+i as u64);}
            if t.len()>=1024{return Err(8);}
            t.try_reserve(1).map_err(|_|8u32)?;
            t.push(name);return Ok(0xc000+(t.len()-1)as u64);
        }
        name.push(ch);
    }Err(87)
}
unsafe fn direct_message_post(owner:usize,m:DirectMessage)->Result<u64,u32>{
    let q=&mut *ptr::addr_of_mut!(DIRECT_MSG_QUEUE);
    if q.len()>=1024{return Err(1816);}
    q.try_reserve(1).map_err(|_|8u32)?;
    q.push((owner,m,platform::ticks().wrapping_mul(10)as u32));Ok(1)
}
unsafe fn direct_message_read(at:u64)->Result<DirectMessage,u32>{
    let p=phys(at,48,false).ok_or(998u32)?;
    Ok(DirectMessage{hwnd:ptr::read_unaligned(p.cast::<u64>()),id:ptr::read_unaligned(p.add(8).cast::<u32>()),wparam:ptr::read_unaligned(p.add(16).cast::<u64>()),lparam:ptr::read_unaligned(p.add(24).cast::<u64>())})
}
unsafe fn direct_message_peek(at:u64,hwnd:u64,min:u32,max:u32,remove:bool)->Result<Option<DirectMessage>,u32>{
    full3_poll_timers();
    if hwnd!=0&&hwnd!=u64::MAX&&direct_window_owner(hwnd)!=Some(DIRECT_THREAD_CURRENT){return Err(1400);}
    if min>max&&max!=0{return Err(87);}
    let p=phys(at,48,true).ok_or(998u32)?;
    let q=&mut *ptr::addr_of_mut!(DIRECT_MSG_QUEUE);
    let i=q.iter().position(|(owner,m,_)|*owner==DIRECT_THREAD_CURRENT&&(m.id==0x12||((hwnd==0||hwnd==u64::MAX&&m.hwnd==0||hwnd==m.hwnd)&&(min==0&&max==0||m.id>=min&&m.id<=max))));
    let (m,time)=if let Some(i)=i{let (_,m,time)=q[i];(m,time)}else if let Some(m)=direct_pending_paint(hwnd,min,max){(m,platform::ticks().wrapping_mul(10)as u32)}else{return Ok(None);};
    ptr::write_bytes(p,0,48);ptr::write_unaligned(p.cast::<u64>(),m.hwnd);
    ptr::write_unaligned(p.add(8).cast::<u32>(),m.id);ptr::write_unaligned(p.add(16).cast::<u64>(),m.wparam);
    ptr::write_unaligned(p.add(24).cast::<u64>(),m.lparam);ptr::write_unaligned(p.add(32).cast::<u32>(),time);
    if remove{if let Some(i)=i{q.remove(i);}DIRECT_LAST_MSG_TIME[DIRECT_THREAD_CURRENT]=time;}Ok(Some(m))
}
// Process-local WH_CALLWNDPROC only. No global hook, host input capture,
// remote injection or hook type is admitted without a corresponding service.
#[derive(Clone,Copy)]
struct DirectHook{handle:u64,proc:u64,owner:usize}
const EMPTY_DIRECT_HOOK:DirectHook=DirectHook{handle:0,proc:0,owner:0};
static mut DIRECT_HOOKS:[DirectHook;32]=[EMPTY_DIRECT_HOOK;32];
static mut DIRECT_HOOK_NEXT:u64=1;
#[derive(Clone,Copy)]
struct DirectHookFrame{sp:u64,rip:u64,cb:u64,handle:u64,owner:usize,msg:DirectMessage,id:usize,code:u64,wp:u64,lp:u64,primary:bool}
const EMPTY_HOOK_FRAME:DirectHookFrame=DirectHookFrame{sp:0,rip:0,cb:0,handle:0,owner:0,msg:DirectMessage{hwnd:0,id:0,wparam:0,lparam:0},id:0,code:0,wp:0,lp:0,primary:false};
static mut DIRECT_HOOK_FRAMES:[DirectHookFrame;8]=[EMPTY_HOOK_FRAME;8];
static mut DIRECT_HOOK_DEPTH:usize=0;
unsafe fn direct_hook_select(before:u64)->Option<DirectHook>{
    (&*ptr::addr_of!(DIRECT_HOOKS)).iter().copied().filter(|h|h.handle!=0&&h.handle<before&&h.owner==DIRECT_THREAD_CURRENT).max_by_key(|h|h.handle)
}
unsafe fn direct_hook_register(kind:i32,proc:u64,module:u64,tid:u32)->Result<u64,u32>{
    if kind!=4{return Err(1428);}
    if tid==0||tid as usize!=DIRECT_THREAD_CURRENT+1{return Err(1444);}
    if module!=0&&module!=DIRECT_BASE{return Err(6);}
    if !direct_callback_valid(proc){return Err(87);}
    let slot=(&mut *ptr::addr_of_mut!(DIRECT_HOOKS)).iter_mut().find(|h|h.handle==0).ok_or(8u32)?;
    let h=0x57000000u64.checked_add(DIRECT_HOOK_NEXT).ok_or(8u32)?;
    DIRECT_HOOK_NEXT=DIRECT_HOOK_NEXT.checked_add(1).ok_or(8u32)?;
    *slot=DirectHook{handle:h,proc,owner:DIRECT_THREAD_CURRENT};Ok(h)
}
unsafe fn direct_hook_remove(h:u64)->Result<u64,u32>{
    let slot=(&mut *ptr::addr_of_mut!(DIRECT_HOOKS)).iter_mut().find(|q|q.handle==h&&h!=0&&q.owner==DIRECT_THREAD_CURRENT).ok_or(1404u32)?;
    *slot=EMPTY_DIRECT_HOOK;Ok(1)
}
unsafe fn direct_hook_enter(f:&mut Frame,hook:DirectHook,m:DirectMessage,id:usize,code:u64,wp:u64,lp:u64,primary:bool)->Result<(),u32>{
    if DIRECT_HOOK_DEPTH>=8||!direct_callback_valid(hook.proc){return Err(50);}
    let cb=f.rsp.checked_sub(96).ok_or(998u32)?;
    if cb%16!=8||cb<direct_thread_bounds().0||phys(cb,96,true).is_none()||!write64(cb,DIRECT_HOOK_RETURN){return Err(998);}
    let lp=if primary{
        let at=cb+48;let p=phys(at,32,true).ok_or(998u32)?;
        // x64 CWPSTRUCT: LPARAM, WPARAM, UINT message, padding, HWND.
        ptr::write_bytes(p,0,32);
        ptr::write_unaligned(p.cast::<u64>(),m.lparam);ptr::write_unaligned(p.add(8).cast::<u64>(),m.wparam);
        ptr::write_unaligned(p.add(16).cast::<u32>(),m.id);ptr::write_unaligned(p.add(24).cast::<u64>(),m.hwnd);at
    }else{lp};
    DIRECT_HOOK_FRAMES[DIRECT_HOOK_DEPTH]=DirectHookFrame{sp:f.rsp,rip:f.rip,cb,handle:hook.handle,owner:hook.owner,msg:m,id,code,wp,lp,primary};
    DIRECT_HOOK_DEPTH+=1;f.rsp=cb;f.rip=hook.proc;f.rcx=code;f.rdx=wp;f.r8=lp;
    serial::metric("H5K: DIRECT_HOOK_CALLBACK_MESSAGE=",m.id as u64);Ok(())
}
unsafe fn direct_hook_next(f:&mut Frame)->Result<Option<u64>,u32>{
    if DIRECT_HOOK_DEPTH==0{return Ok(Some(0));}
    let p=DIRECT_HOOK_FRAMES[DIRECT_HOOK_DEPTH-1];
    if p.owner!=DIRECT_THREAD_CURRENT{return Err(50);}
    let (code,wp,lp)=(f.rdx,f.r8,f.r9);
    if code!=p.code||wp!=p.wp||lp!=p.lp{return Err(87);}
    if let Some(h)=direct_hook_select(p.handle){direct_hook_enter(f,h,p.msg,p.id,code,wp,lp,false)?;Ok(None)}else{Ok(Some(0))}
}
unsafe fn direct_hook_return(f:&mut Frame)->bool{
    if DIRECT_HOOK_DEPTH==0||f.cs!=0x23{return false;}
    let i=DIRECT_HOOK_DEPTH-1;let p=DIRECT_HOOK_FRAMES[i];
    if f.rsp!=p.cb+8||p.owner!=DIRECT_THREAD_CURRENT{return false;}
    let value=f.rcx;DIRECT_HOOK_FRAMES[i]=EMPTY_HOOK_FRAME;DIRECT_HOOK_DEPTH-=1;
    f.rsp=p.sp;f.rip=p.rip;f.rax=value;
    serial::line("H5K: DIRECT_HOOK_CALLBACK_RETURNED");
    if p.primary{
        // A WH_CALLWNDPROC hook observes a message; its result does not
        // replace the actual target window procedure's result.
        if let Err(e)=direct_message_callback_at(f,p.msg,p.id,u64::MAX){
            direct_set_error(e);serial::metric("H5K: DIRECT_HOOK_TARGET_ERROR=",e as u64);return false;
        }
    }else{DIRECT_API_CALLS+=1;}
    true
}
unsafe fn direct_hook_tail(ret:u64,sp:u64)->bool{
    if ret!=DIRECT_HOOK_RETURN||DIRECT_HOOK_DEPTH==0{return false;}
    let p=DIRECT_HOOK_FRAMES[DIRECT_HOOK_DEPTH-1];p.cb==sp&&p.owner==DIRECT_THREAD_CURRENT
}
unsafe fn direct_message_callback(f:&mut Frame,m:DirectMessage,id:usize)->Result<(),u32>{
    if direct_window_owner(m.hwnd)!=Some(DIRECT_THREAD_CURRENT){return Err(50);}
    // Only synchronous SendMessage is hooked here. Other notification
    // and input paths need their own qualified delivery integration.
    if matches!(id,332|333){
        if let Some(h)=direct_hook_select(u64::MAX){
            return direct_hook_enter(f,h,m,id,0,1,0,true);
        }
    }
    direct_message_callback_at(f,m,id,u64::MAX)
}
unsafe fn direct_hook_fixture(entry:u64)->bool{
    let d=&mut *ptr::addr_of_mut!(DIRECT_DESKTOP);
    let Some(a)=d.register(b"Hi5HookFixture",entry)else{return false;};
    let Some(h)=d.create_sync(a,0,[0,0,50,50])else{return false;};
    DIRECT_WINDOW_OWNERS[0]=(h,DIRECT_THREAD_CURRENT);
    let tid=DIRECT_THREAD_CURRENT as u32+1;
    let Ok(first)=direct_hook_register(4,entry,DIRECT_BASE,tid)else{return false;};
    let Ok(second)=direct_hook_register(4,entry,0,tid)else{return false;};
    let m=DirectMessage{hwnd:h,id:0x7f4,wparam:123,lparam:456};
    let saved=DIRECT_API_CALLS;let mut f=Frame{rip:entry,rsp:TOP-40,cs:0x23,..EMPTY_THREAD_FRAME};
    let mut ok=direct_hook_register(4,entry,0,0)==Err(1444)
        &&direct_hook_register(14,entry,0,tid)==Err(1428)
        &&direct_hook_register(4,1,0,tid)==Err(87)
        &&direct_hook_select(u64::MAX).is_some_and(|v|v.handle==second)
        &&direct_message_callback(&mut f,m,333).is_ok();
    let cb=f.rsp;let lp=f.r8;
    ok&=DIRECT_HOOK_DEPTH==1&&f.rcx==0&&f.rdx==1&&direct_hook_tail(DIRECT_HOOK_RETURN,cb)
        &&!direct_hook_tail(DIRECT_HOOK_RETURN,cb+8)
        &&phys(lp,32,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==456&&ptr::read_unaligned(p.add(8).cast::<u64>())==123&&ptr::read_unaligned(p.add(16).cast::<u32>())==0x7f4&&ptr::read_unaligned(p.add(24).cast::<u64>())==h);
    f.rcx=second;f.rdx=0;f.r8=1;f.r9=lp;f.rsp=cb-64;
    ok&=direct_hook_next(&mut f)==Ok(None)&&DIRECT_HOOK_DEPTH==2&&DIRECT_HOOK_FRAMES[1].handle==first;
    f.rcx=9;f.rsp+=8;ok&=direct_hook_return(&mut f)&&f.rax==9&&DIRECT_HOOK_DEPTH==1;
    f.rsp=cb+8;f.rcx=9;ok&=direct_hook_return(&mut f)&&DIRECT_HOOK_DEPTH==0&&DIRECT_MSG_DEPTH==1&&f.rdx==0x7f4;
    f.rsp+=8;f.rcx=77;ok&=direct_message_return(&mut f)&&f.rax==77&&f.rsp==TOP-40;
    ok&=direct_hook_remove(second)==Ok(1)&&direct_hook_remove(second)==Err(1404)&&direct_hook_remove(first)==Ok(1)&&direct_hook_select(u64::MAX).is_none();
    direct_user_reset();DIRECT_API_CALLS=saved;ok
}
unsafe fn direct_message_callback_at(f:&mut Frame,m:DirectMessage,id:usize,before:u64)->Result<(),u32>{
    if DIRECT_MSG_DEPTH>=8||direct_window_owner(m.hwnd)!=Some(DIRECT_THREAD_CURRENT){return Err(50);}
    let subclass=direct_subclass_select(m.hwnd,before);
    let proc=match subclass{Some(s)=>s.proc,None=>(&*ptr::addr_of!(DIRECT_DESKTOP)).procedure(m.hwnd).ok_or(1400u32)?};
    if proc==DIRECT_COMMON_PROC{let v=direct_common_message(m,!matches!(id,332|339))?;f.rax=if id==498{0}else if matches!(id,602|627|628){1}else{v};if id==602{serial::line("H5K: DIRECT_MENU_REDRAW_GUEST_OK|DrawMenuBar");}if id==498{DIRECT_THEME_NOTIFICATIONS+=1;serial::line("H5K: DIRECT_THEME_NOTIFICATION_RETURNED");}DIRECT_COMMON_MESSAGES+=1;DIRECT_MSG_DELIVERED+=1;DIRECT_API_CALLS+=1;return Ok(());}
    if proc==0||!direct_callback_valid(proc){return Err(87);}
    let sp=f.rsp.checked_sub(64).ok_or(998u32)?;
    if sp%16!=8||sp<direct_thread_bounds().0||phys(sp,64,true).is_none()||!write64(sp,DIRECT_MSG_RETURN){return Err(998);}
    if let Some(s)=subclass{if !write64(sp+40,s.id)||!write64(sp+48,s.data){return Err(998);}}
    DIRECT_MSG_FRAMES[DIRECT_MSG_DEPTH]=DirectMsgFrame{sp:f.rsp,rip:f.rip,callback_sp:sp,id,hwnd:m.hwnd,sub_seq:subclass.map_or(0,|s|s.seq)};DIRECT_MSG_DEPTH+=1;
    f.rsp=sp;f.rip=proc;f.rcx=m.hwnd;f.rdx=m.id as u64;f.r8=m.wparam;f.r9=m.lparam;Ok(())
}
unsafe fn direct_subclass_continue(f:&mut Frame,m:DirectMessage)->Result<(),u32>{
    if DIRECT_MSG_DEPTH==0{return Err(50);}
    let p=DIRECT_MSG_FRAMES[DIRECT_MSG_DEPTH-1];
    if p.hwnd!=m.hwnd||p.sub_seq==0{return Err(50);}
    direct_message_callback_at(f,m,441,p.sub_seq)
}
unsafe fn direct_message_return(f:&mut Frame)->bool{
    if DIRECT_MSG_DEPTH==0||f.cs!=0x23{return false;}
    let i=DIRECT_MSG_DEPTH-1;let p=DIRECT_MSG_FRAMES[i];
    if f.rsp!=p.callback_sp+8{return false;}
    DIRECT_MSG_DEPTH-=1;DIRECT_MSG_FRAMES[i]=EMPTY_MSG_FRAME;
    f.rsp=p.sp;f.rip=p.rip;f.rax=if p.id==498{0}else if matches!(p.id,602|627|628){1}else{f.rcx};
    if p.id==602{serial::line("H5K: DIRECT_MENU_REDRAW_GUEST_OK|DrawMenuBar");}
    if p.id==498{DIRECT_THEME_NOTIFICATIONS+=1;serial::line("H5K: DIRECT_THEME_NOTIFICATION_RETURNED");}
    DIRECT_MSG_DELIVERED+=1;DIRECT_API_CALLS+=1;
    serial::write(if p.id==441{"H5K: CHROME64_API_COMPLETED|COMCTL32.dll|"}else if p.id==498{"H5K: CHROME64_API_COMPLETED|UxTheme.dll|"}else{"H5K: CHROME64_API_COMPLETED|USER32.dll|"});serial::line(DIRECT_NAMES[p.id]);true
}
unsafe fn direct_message_call(id:usize,f:&mut Frame,x:u64)->Result<Option<u64>,u32>{
    let y=f.rdx;let z=f.r8;let w=f.r9;
    match id{
        328|329=>{let h=direct_register_message(x,id==329)?;DIRECT_MSG_REGISTER_OK+=1;
            // Log independently of the normal 4096-call log ceiling.
            serial::metric("H5K: DIRECT_REGISTERED_MESSAGE_ID=",h);Ok(Some(h))},
        330|331=>{let owner=if x==0{DIRECT_THREAD_CURRENT}else{direct_window_owner(x).ok_or(1400u32)?};
            if owner!=DIRECT_THREAD_CURRENT{return Err(50);}
            direct_message_post(owner,DirectMessage{hwnd:x,id:y as u32,wparam:z,lparam:w}).map(Some)},
        332|333=>{direct_message_callback(f,DirectMessage{hwnd:x,id:y as u32,wparam:z,lparam:w},id)?;Ok(None)},
        334|335=>{let flags=arg(f,40).ok_or(998u32)?;if flags>1{return Err(50);}
            Ok(Some(direct_message_peek(x,y,z as u32,w as u32,flags==1)?.is_some()as u64))},
        336|337=>{
            if let Some(m)=direct_message_peek(x,y,z as u32,w as u32,true)?{return Ok(Some((m.id!=0x12)as u64));}
            // No fabricated WM_QUIT or successful wake. Mark the exact
            // boundary requiring a resumable host-driven event loop.
            DIRECT_MSG_EMPTY_WAIT+=1;serial::line("H5K: DIRECT_MESSAGE_LOOP_NEEDS_HOST_INPUT");
            Err(120)
        },
        338=>{let m=direct_message_read(x)?;if matches!(m.id,0x100|0x104){return Err(120);}Ok(Some(0))},
        339|340=>{let m=direct_message_read(x)?;if m.hwnd==0{return Ok(Some(0));}direct_message_callback(f,m,id)?;Ok(None)},
        341=>{direct_message_post(DIRECT_THREAD_CURRENT,DirectMessage{hwnd:0,id:0x12,wparam:x as u32 as u64,lparam:0})?;Ok(Some(0))},
        _=>Err(87)
    }
}
unsafe fn direct_message_fixture()->bool{
    let a=STACK+0x2d00;let b=a+64;let c=b+64;let out=c+64;
    let Some(p)=phys(a,240,true)else{return false;};ptr::write_bytes(p,0,240);
    ptr::copy_nonoverlapping(b"Hi5Msg\0".as_ptr(),p,7);
    for(i,ch)in "Hi5Msg".encode_utf16().enumerate(){ptr::write_unaligned(p.add(64+2*i).cast::<u16>(),ch);}
    for(i,ch)in "Hi5Other".encode_utf16().enumerate(){ptr::write_unaligned(p.add(128+2*i).cast::<u16>(),ch);}
    let m=DirectMessage{hwnd:0,id:0xc000,wparam:12,lparam:34};
    let q=DirectMessage{hwnd:0,id:0x12,wparam:5,lparam:0};
    let owner=DIRECT_THREAD_CURRENT;
    let ok=direct_register_message(a,false)==Ok(0xc000)&&direct_register_message(b,true)==Ok(0xc000)&&direct_register_message(c,true)==Ok(0xc001)
        &&direct_register_message(1,true)==Err(998)&&direct_message_post(owner,m)==Ok(1)
        &&direct_message_peek(out,0,0,0,false)==Ok(Some(m))&&direct_message_read(out)==Ok(m)
        &&direct_message_peek(out,0,0,0,true)==Ok(Some(m))&&direct_message_peek(out,0,0,0,true)==Ok(None)
        &&direct_message_post(owner,q)==Ok(1)&&direct_message_peek(out,0,0x100,0x101,true)==Ok(Some(q));
    ptr::write_bytes(p,0,240);direct_messages_reset();ok
}

// Current-user folder names use the existing compatibility namespace.
// No host filesystem access, no invented PIDLs for arbitrary shell objects.
static mut DIRECT_SHELL_OK:u64=0;
static mut DIRECT_SHELL_TASK:[(u64,Option<u32>);64]=[(0,None);64];
const SHELL_E_INVALID:u64=0x80070057;
const SHELL_E_NOTIMPL:u64=0x80004001;
const SHELL_E_PATH:u64=0x80070003;
const SHELL_E_MEMORY:u64=0x8007000e;
fn direct_shell_folder(id:u32)->Option<&'static[u8]>{
    match id{
        0x06=>Some(b"C:\\Favorites"),0x07=>Some(b"C:\\Startup"),
        0x08=>Some(b"C:\\Recent"),0x0b=>Some(b"C:\\StartMenu"),
        0x0d=>Some(b"C:\\Music"),0x0e=>Some(b"C:\\Videos"),
        0x20=>Some(b"C:\\Cache"),0x21=>Some(b"C:\\Cookies"),
        0x22=>Some(b"C:\\History"),0x23=>Some(b"C:\\ProgramData"),
        0x24=>Some(b"C:\\Windows"),0x25=>Some(b"C:\\Windows\\System32"),
        0x26=>Some(b"C:\\Program Files"),0x27=>Some(b"C:\\Pictures"),
        0x29=>Some(b"C:\\Windows\\System32"),0x2a=>Some(b"C:\\Program Files (x86)"),
        _=>shell_folder(id)
    }
}
unsafe fn direct_shell_ensure(path:&[u8])->bool{
    // Create one component at a time inside the isolated guest volume.
    for i in 3..=path.len(){
        if i!=path.len()&&path[i]!=b'\\'{continue;}
        let Some(p)=crate::trialfs::Path::parse(&path[..i])else{return false;};
        if fs().attrs(p)==Ok(16){continue;}
        if fs().mkdir(p).is_err(){return false;}
    }
    true
}
unsafe fn direct_shell_resolve(id:u32,default:bool)->Result<&'static[u8],u64>{
    if id&!0xc0ff!=0{return Err(SHELL_E_NOTIMPL);}
    let path=direct_shell_folder(id&0xff).ok_or(SHELL_E_INVALID)?;
    if default||id&0x4000!=0{return Ok(path);}
    let p=crate::trialfs::Path::parse(path).ok_or(SHELL_E_PATH)?;
    if fs().attrs(p)==Ok(16)||id&0x8000!=0&&direct_shell_ensure(path){Ok(path)}else{Err(SHELL_E_PATH)}
}
unsafe fn direct_shell_path(id:u32,default:bool,out:u64,wide:bool)->u64{
    if !shell_write(out,b"",wide,260){return SHELL_E_INVALID;}
    match direct_shell_resolve(id,default){
        Ok(path)=>if shell_write(out,path,wide,260){0}else{SHELL_E_INVALID},
        Err(e)=>e
    }
}
unsafe fn direct_shell_alloc(n:u64,folder:Option<u32>)->u64{
    let Some(i)=(&*ptr::addr_of!(DIRECT_SHELL_TASK)).iter().position(|v|v.0==0)else{return 0;};
    let h=direct_heap_alloc(n.max(1));if h!=0{DIRECT_SHELL_TASK[i]=(h,folder);}h
}
unsafe fn direct_shell_free(h:u64)->bool{
    if h==0{return true;}
    let Some(i)=(&*ptr::addr_of!(DIRECT_SHELL_TASK)).iter().position(|v|v.0==h)else{return false;};
    if !release(h){return false;}DIRECT_SHELL_TASK[i]=(0,None);true
}
unsafe fn direct_shell_pidl(id:u32,out:u64)->u64{
    if !write64(out,0){return SHELL_E_INVALID;}
    if let Err(e)=direct_shell_resolve(id,false){return e;}
    let folder=id&0xff;
    let h=direct_shell_alloc(8,Some(folder));if h==0{return SHELL_E_MEMORY;}
    let Some(p)=phys(h,8,true)else{direct_shell_free(h);return SHELL_E_MEMORY;};
    ptr::write_unaligned(p.cast::<u16>(),6);
    ptr::write_unaligned(p.add(2).cast::<u32>(),folder);
    ptr::write_unaligned(p.add(6).cast::<u16>(),0);
    if !write64(out,h){direct_shell_free(h);return SHELL_E_INVALID;}0
}
unsafe fn direct_shell_pidl_path(h:u64,out:u64,wide:bool)->bool{
    if !shell_write(out,b"",wide,260){return false;}
    let Some(id)=(&*ptr::addr_of!(DIRECT_SHELL_TASK)).iter().find(|v|v.0==h&&h!=0).and_then(|v|v.1)else{return false;};
    let Some(p)=phys(h,8,false)else{return false;};
    if ptr::read_unaligned(p.cast::<u16>())!=6||ptr::read_unaligned(p.add(2).cast::<u32>())!=id||ptr::read_unaligned(p.add(6).cast::<u16>())!=0{return false;}
    direct_shell_path(id,false,out,wide)==0
}
unsafe fn direct_known_folder(guid:u64,flags:u32,token:u64,out:u64)->u64{
    if !write64(out,0){return SHELL_E_INVALID;}
    if token!=0||flags&!0xc400!=0{return SHELL_E_NOTIMPL;}
    let Some(p)=phys(guid,16,false)else{return SHELL_E_INVALID;};
    let id=match core::slice::from_raw_parts(p,16){
        [0x3a,0xcc,0xbf,0xb4,0x2c,0xdb,0x4c,0x42,0xb0,0x29,0x7f,0xe9,0x9a,0x87,0xc6,0x41]=>0x10,
        [0xd0,0x9a,0xd3,0xfd,0x8f,0x23,0xaf,0x46,0xad,0xb4,0x6c,0x85,0x48,0x03,0x69,0xc7]=>0x5,
        [0xdb,0x85,0xb6,0x3e,0xf9,0x65,0xf6,0x4c,0xa0,0x3a,0xe3,0xef,0x65,0x72,0x9f,0x3d]=>0x1a,
        [0x85,0x27,0xb3,0xf1,0xba,0x6f,0xcf,0x4f,0x9d,0x55,0x7b,0x8e,0x7f,0x15,0x70,0x91]=>0x1c,
        [0x82,0x5d,0xab,0x62,0xc1,0xfd,0xc3,0x4d,0xa9,0xdd,0x07,0x0d,0x1d,0x49,0x5d,0x97]=>0x23,
        [0x8f,0x85,0x6c,0x5e,0x22,0x0e,0x60,0x47,0x9a,0xfe,0xea,0x33,0x17,0xb6,0x71,0x73]=>0x28,
        [0x30,0x81,0xe2,0x33,0x1e,0x4e,0x76,0x46,0x83,0x5a,0x98,0x39,0x5c,0x3b,0xc3,0xbb]=>0x27,
        [0x71,0xd5,0xd8,0x4b,0x19,0x6d,0xd3,0x48,0xbe,0x97,0x42,0x22,0x20,0x08,0x0e,0x43]=>0xd,
        [0x1d,0x9b,0x98,0x18,0xb5,0x99,0x5b,0x45,0x84,0x1c,0xab,0x7c,0x74,0xe4,0xdd,0xfc]=>0xe,
        _=>return SHELL_E_NOTIMPL
    };
    let path=match direct_shell_resolve(id|(flags&0xc000),flags&0x400!=0){Ok(p)=>p,Err(e)=>return e};
    let h=direct_shell_alloc(((path.len()+1)*2)as u64,None);if h==0{return SHELL_E_MEMORY;}
    if !shell_write(h,path,true,260)||!write64(out,h){direct_shell_free(h);return SHELL_E_INVALID;}0
}
unsafe fn direct_shell_dispatch(id:usize,f:&mut Frame,x:u64)->u64{
    match id{
        347|348=>{
            let Some(out)=arg(f,40)else{return SHELL_E_INVALID;};
            if f.r8!=0||f.r9>1{return SHELL_E_NOTIMPL;}
            let r=direct_shell_path(f.rdx as u32,f.r9==1,out,id==348);
            if r==0{DIRECT_SHELL_OK+=1;serial::line("H5K: DIRECT_SHELL_FOLDER_GUEST_OK");}
            r
        },
        349|350=>{if f.r9>1{return 0;} (direct_shell_path(f.r8 as u32|if f.r9!=0{0x8000}else{0},false,f.rdx,id==350)==0)as u64},
        351=>direct_known_folder(x,f.rdx as u32,f.r8,f.r9),
        352=>{let Some(out)=arg(f,40)else{return SHELL_E_INVALID;};if f.r8!=0||f.r9!=0{return SHELL_E_NOTIMPL;}direct_shell_pidl(f.rdx as u32,out)},
        353=>direct_shell_pidl(f.rdx as u32,f.r8),
        354|355=>direct_shell_pidl_path(x,f.rdx,id==355)as u64,
        356=>direct_shell_alloc(x,None),
        357|358=>{if !direct_shell_free(x){direct_set_error(6);}0},
        _=>SHELL_E_NOTIMPL
    }
}
unsafe fn direct_shell_fixture()->bool{
    let a=STACK+0x600;let out=a+544;let guid=out+16;
    let Some(p)=phys(a,592,true)else{return false;};
    ptr::write_bytes(p,0,592);
    let ok=direct_shell_path(0x8005,false,a,true)==0
        &&direct_shell_path(0x05,false,a,false)==0
        &&read_ascii(a,false,&mut [0u8;260])==Some(12)
        &&direct_shell_path(0xff,false,a,true)==SHELL_E_INVALID
        &&direct_shell_pidl(5,out)==0;
    let h=phys(out,8,false).map(|q|ptr::read_unaligned(q.cast::<u64>())).unwrap_or(0);
    let ok=ok&&direct_shell_pidl_path(h,a,true)&&direct_shell_free(h)&&!direct_shell_pidl_path(h,a,true);
    // Unsupported GUIDs must fail without allocating or returning a pointer.
    let ok=ok&&direct_known_folder(guid,0,0,out)==SHELL_E_NOTIMPL;
    let g=[0xd0,0x9a,0xd3,0xfd,0x8f,0x23,0xaf,0x46,0xad,0xb4,0x6c,0x85,0x48,0x03,0x69,0xc7];
    ptr::copy_nonoverlapping(g.as_ptr(),phys(guid,16,true).unwrap(),16);
    let ok=ok&&direct_known_folder(guid,0,0,out)==0;
    let h=phys(out,8,false).map(|q|ptr::read_unaligned(q.cast::<u64>())).unwrap_or(0);
    let ok=ok&&h!=0&&direct_shell_free(h);
    ptr::write_bytes(p,0,592);ok
}
unsafe fn direct_shell_seed()->bool{
    [0x10,0x05,0x1a,0x1c,0x23,0x24,0x25,0x26].iter().all(|&id|direct_shell_folder(id).is_some_and(|p|direct_shell_ensure(p)))
}
// File operations use the same private filesystem as the direct Win64 loader.
static mut DIRECT_COPY_ATTEMPTS:u64=0;
static mut DIRECT_COPY_OK:u64=0;
unsafe fn direct_copy_path(src:u64,dst:u64,wide:bool,fail:bool)->Result<(),u32>{
    let a=direct_path(src,wide).ok_or(123u32)?;let b=direct_path(dst,wide).ok_or(123u32)?;
    serial::write("H5K: DIRECT_COPY_SOURCE|");serial::line(core::str::from_utf8(a.bytes()).unwrap_or("?"));
    serial::write("H5K: DIRECT_COPY_DESTINATION|");serial::line(core::str::from_utf8(b.bytes()).unwrap_or("?"));
    fs().copy(a,b,fail)?;
    if NATIVE_EDITOR_ACTIVE{
        let fs=fs();
        if let (Some(src),Some(dst))=(fs.contents(a),fs.contents(b)){
            if src!=dst{return Err(23);}
            serial::metric("H5K: EDITOR_COPY_VERIFIED_BYTES=",dst.len()as u64);
        }else{return Err(2);}
    }Ok(())
}
unsafe fn direct_file_family(id:usize,f:&mut Frame,x:u64)->Result<u64,u32>{
    match id{
        359|360=>{
            DIRECT_COPY_ATTEMPTS+=1;
            let r=direct_copy_path(x,f.rdx,id==360,f.r8 as u32!=0);
            match r{Ok(())=>{DIRECT_COPY_OK+=1;serial::line("H5K: DIRECT_COPYFILE_GUEST_OK");Ok(1)},Err(e)=>{serial::metric("H5K: DIRECT_COPYFILE_GUEST_ERROR=",e as u64);Err(e)}}
        },
        361|362=>{
            // No fake callback delivery. Implement synchronous copies with no progress routine.
            if f.r8!=0{return Err(120);}
            let cancel=arg(f,40).ok_or(998u32)?;
            if cancel!=0{let p=phys(cancel,4,false).ok_or(998u32)?;if ptr::read_unaligned(p.cast::<u32>())!=0{return Err(1235);}}
            let flags=arg(f,48).ok_or(998u32)? as u32;
            if flags&!1!=0{return Err(50);}
            direct_copy_path(x,f.rdx,id==362,flags&1!=0)?;Ok(1)
        },
        363|364=>{
            let flags=f.r8 as u32;if flags&!9!=0{return Err(50);}
            let a=direct_path(x,id==364).ok_or(123u32)?;let b=direct_path(f.rdx,id==364).ok_or(123u32)?;
            fs().move_replace(a,b,flags&1!=0)?;Ok(1)
        },
        365=>{
            let info=fs().handle_info(x)?;
            let args=[f.rdx,f.r8,f.r9];
            if args.iter().any(|&v|v!=0&&phys(v,8,true).is_none()){return Err(998);}
            for (v,t) in args.into_iter().zip(info.times){if v!=0&&!write64(v,t){return Err(998);}}Ok(1)
        },
        366=>{
            let mut times=[None;3];
            for (i,v) in [f.rdx,f.r8,f.r9].into_iter().enumerate(){
                if v!=0{let p=phys(v,8,false).ok_or(998u32)?;let t=ptr::read_unaligned(p.cast::<u64>());if t==u64::MAX{return Err(50);}if t!=0{times[i]=Some(t);}}
            }
            fs().set_times(x,times)?;Ok(1)
        },
        367=>{
            let a=ptr::read_unaligned(phys(x,8,false).ok_or(998u32)?.cast::<u64>());
            let b=ptr::read_unaligned(phys(f.rdx,8,false).ok_or(998u32)?.cast::<u64>());
            Ok(if a<b{u32::MAX as u64}else if a>b{1}else{0})
        },
        368|369=>{
            if x!=0{
                let p=direct_path(x,id==369).ok_or(123u32)?;
                if !fs().attrs(p).is_ok_and(|a|a&16!=0){return Err(3);}
            }
            let free=fs().free_bytes();
            let args=[f.rdx,f.r8,f.r9];
            if args.iter().any(|&v|v!=0&&phys(v,8,true).is_none()){return Err(998);}
            for (v,n) in args.into_iter().zip([free,crate::trialfs::QUOTA as u64,free]){if v!=0&&!write64(v,n){return Err(998);}}Ok(1)
        },
        _=>Err(120)
    }
}
unsafe fn direct_file_fixture()->bool{
    let a=crate::trialfs::Path::parse(b"C:\\hi5-copy-source.tmp").unwrap();
    let b=crate::trialfs::Path::parse(b"C:\\hi5-copy-dest.tmp").unwrap();
    let c=crate::trialfs::Path::parse(b"C:\\hi5-copy-missing.tmp").unwrap();
    let fs=fs();
    let ok=fs.put(a,b"Hi5Compat copy evidence")&&fs.copy(a,b,true)==Ok(())
        &&fs.contents(b)==Some(b"Hi5Compat copy evidence".as_slice())
        &&fs.copy(a,b,true)==Err(80)&&fs.copy(c,b,false)==Err(2)
        &&fs.copy(a,a,false)==Err(5)&&fs.put(a,b"replacement")
        &&fs.copy(a,b,false)==Ok(())&&fs.contents(b)==Some(b"replacement".as_slice())
        &&fs.move_replace(a,b,true)==Ok(())&&fs.info(a).is_none()
        &&fs.contents(b)==Some(b"replacement".as_slice())&&fs.delete(b)==Ok(());
    if !ok{return false;}
    let mut big=alloc::vec::Vec::new();if big.try_reserve_exact(600000).is_err(){return false;}big.resize(600000,0x5a);big[599999]=0xa5;
    if !(fs.put(a,&big)&&fs.copy(a,b,true)==Ok(())&&fs.contents(b)==Some(big.as_slice())){return false;}
    let sa=STACK+0x600;let Some(p)=phys(sa,24,true)else{return false;};
    ptr::write_bytes(p,0,24);ptr::write_unaligned(p.cast::<u32>(),24);ptr::write_unaligned(p.add(16).cast::<u32>(),1);
    let opened=direct_file_open(b,0x80000000,1,sa,3,0x08000080,0);
    let Ok((h,_))=opened else{return false;};
    let ok=DIRECT_FILE_INHERIT[(h-0x100)as usize]&&fs.size(h)==Ok(600000)&&direct_close(h);
    ptr::write_bytes(p,0,24);
    ok&&fs.delete(a)==Ok(())&&fs.delete(b)==Ok(())
}
// The verified release's XML resources remain external to BASE.EFI.
unsafe fn direct_editor_resources()->bool{
    let (p,n)=NATIVE_EDITOR_RESOURCES;
    if p.is_null()||n<8||n>2*1024*1024{return false;}
    let bytes=core::slice::from_raw_parts(p,n);
    if &bytes[..4]!=b"NPR1"{return false;}
    let count=u32::from_le_bytes(bytes[4..8].try_into().unwrap())as usize;
    if count==0||count>12{return false;}
    let mut pos=8usize;let mut names=alloc::vec::Vec::new();
    for _ in 0..count{
        let Some(h)=bytes.get(pos..pos+6)else{return false;};
        let k=u16::from_le_bytes(h[..2].try_into().unwrap())as usize;
        let len=u32::from_le_bytes(h[2..6].try_into().unwrap())as usize;pos+=6;
        if k==0||k>64||len==0||len>crate::trialfs::FILE_CAP{return false;}
        let Some(name)=bytes.get(pos..pos+k)else{return false;};pos+=k;
        let Some(data)=bytes.get(pos..pos+len)else{return false;};pos+=len;
        if !name.ends_with(b".xml")||!name.iter().all(|c|c.is_ascii_alphanumeric()||matches!(*c,b'.'|b'_'|b'-')){return false;}
        let Some(path)=crate::trialfs::Path::parse(name)else{return false;};
        if names.contains(&path)||!fs().put(path,data){return false;}names.push(path);
        serial::write("H5K: NOTEPADPP_RESOURCE_STAGED|");serial::line(core::str::from_utf8(name).unwrap_or("?"));
    }
    if pos!=n{return false;}
    serial::metric("H5K: NOTEPADPP_RESOURCE_COUNT=",count as u64);true
}
unsafe fn direct_dialog_string(at:u64,wide:bool,buf:&mut[u16])->Option<usize>{
    if at==0{return Some(0);}
    let step=if wide{2}else{1};
    for i in 0..buf.len(){
        let p=phys(at.checked_add((i*step)as u64)?,step,false)?;
        let ch=if wide{ptr::read_unaligned(p.cast::<u16>())}else{let b=*p;if b>=128{return None;}b as u16};
        if ch==0{return Some(i);}buf[i]=ch;
    }None
}
unsafe fn direct_message_box(owner:u64,text:u64,title:u64,flags:u32,wide:bool)->Result<(),u32>{
    if !NATIVE_EDITOR_ACTIVE{return Err(120);}
    if owner!=0&&direct_window_owner(owner).is_none(){return Err(1400);}
    let (buttons,count,selected)=message_buttons(flags).ok_or(50u32)?;
    let mut caption=crate::winpanel::TEXT;caption.len=direct_dialog_string(title,wide,&mut caption.buf).ok_or(87u32)?;
    let mut body=[0u16;1024];let len=direct_dialog_string(text,wide,&mut body).ok_or(87u32)?;
    MSG_BOX=Some(MessageBox{title:caption,body,len,buttons,count,selected,result:0,flags});
    serial::write("H5K: NOTEPADPP_DIALOG_TITLE|");serial::line(&alloc::string::String::from_utf16_lossy(&caption.buf[..caption.len]));
    serial::write("H5K: NOTEPADPP_DIALOG_TEXT|");serial::line(&alloc::string::String::from_utf16_lossy(&body[..len]));
    serial::line("H5K: NOTEPADPP_GENUINE_MODAL_PENDING");
    // Do not manufacture a button response. Capture and contain the guest.
    Ok(())
}
// First-chance, bounded software exception service. Registered vectored
// callbacks execute in CPL3. Language-specific SEH/C++ unwind is deliberately
// not fabricated: any remaining exception is contained with stack evidence.
const DIRECT_EXCEPTION_RETURN:u64=DIRECT_GATE+0*16;
#[derive(Clone,Copy)]
struct DirectException{code:u32,flags:u32,count:usize,args:[u64;15],pc:u64}
static mut DIRECT_VEH:[(u64,u64);16]=[(0,0);16];
static mut DIRECT_VEH_LEN:usize=0;
static mut DIRECT_VEH_NEXT:u64=0x49500000;
static mut DIRECT_EXCEPTION_CODE:u32=0;
static mut DIRECT_EXCEPTION_COUNT:u64=0;
static mut DIRECT_EXCEPTION_CONTINUED:u64=0;
static mut DIRECT_EXCEPTION_HANDLERS:u64=0;
#[derive(Clone,Copy)]
struct DirectLanguageFrame{pc:u64,base:u64,function:u64,establisher:u64,handler:u64,data:u64,context:crate::compat_unwind::Context}
struct DirectExceptionPending{record:DirectException,frame:Frame,nv:[u64;8],fx:[u8;512],scratch:u64,sp:u64,handlers:[u64;16],count:usize,index:usize,language:alloc::vec::Vec<DirectLanguageFrame>,language_index:usize,in_language:bool}
static mut DIRECT_LANGUAGE_CALLS:u64=0;
static mut DIRECT_LANGUAGE_RETURNS:u64=0;
static mut DIRECT_EXCEPTION_PENDING:Option<DirectExceptionPending>=None;
unsafe fn direct_exception_reset(){
    DIRECT_VEH=[(0,0);16];DIRECT_VEH_LEN=0;DIRECT_VEH_NEXT=0x49500000;
    DIRECT_EXCEPTION_CODE=0;DIRECT_EXCEPTION_COUNT=0;DIRECT_EXCEPTION_CONTINUED=0;DIRECT_EXCEPTION_HANDLERS=0;DIRECT_EXCEPTION_PENDING=None;DIRECT_LANGUAGE_CALLS=0;DIRECT_LANGUAGE_RETURNS=0;
}
unsafe fn direct_veh_add(first:bool,handler:u64)->Result<u64,u32>{
    if handler==0||!direct_callback_valid(handler){return Err(87);}
    if DIRECT_VEH_LEN==16{return Err(8);}
    let token=DIRECT_VEH_NEXT;DIRECT_VEH_NEXT=DIRECT_VEH_NEXT.checked_add(1).ok_or(8u32)?;
    let i=if first{for j in (0..DIRECT_VEH_LEN).rev(){DIRECT_VEH[j+1]=DIRECT_VEH[j];}0}else{DIRECT_VEH_LEN};
    DIRECT_VEH[i]=(token,handler);DIRECT_VEH_LEN+=1;Ok(token)
}
unsafe fn direct_veh_remove(token:u64)->bool{
    let Some(i)=(0..DIRECT_VEH_LEN).find(|&i|DIRECT_VEH[i].0==token)else{return false;};
    for j in i+1..DIRECT_VEH_LEN{DIRECT_VEH[j-1]=DIRECT_VEH[j];}
    DIRECT_VEH_LEN-=1;DIRECT_VEH[DIRECT_VEH_LEN]=(0,0);true
}
unsafe fn direct_exception_record(code:u32,flags:u32,count:u32,args:u64,pc:u64)->Result<DirectException,u32>{
    if flags&!1!=0||count>15{return Err(87);}
    let mut r=DirectException{code:code&!0x10000000,flags,count:count as usize,args:[0;15],pc};
    if count!=0{
        let p=phys(args,count as usize*8,false).ok_or(998u32)?;
        for i in 0..r.count{r.args[i]=ptr::read_unaligned(p.add(i*8).cast::<u64>());}
    }Ok(r)
}
unsafe fn direct_exception_stack(r:&DirectException,f:&Frame){
    let mut regs=[0u64;16];for(i,j)in [3,5,6,7,12,13,14,15].iter().enumerate(){regs[*j]=H5_DIRECT_NV[i];}
    let mut c=crate::compat_unwind::Context{pc:r.pc,sp:f.rsp+8,regs};c.regs[4]=c.sp;
    let (bottom,top)=direct_thread_bounds();
    let read=|at:u64|{if at<bottom||at.checked_add(8)?>top{return None;}phys(at,8,false).map(|p|ptr::read_unaligned(p.cast::<u64>()))};
    for _ in 0..32{
        let Some(pc)=c.pc.checked_sub(1)else{break;};
        let Some((base,size,record))=direct_unwind_record(pc)else{break;};
        serial::metric("H5K: DIRECT_EXCEPTION_FRAME_RVA=",pc-base);
        let old=c.sp;
        let result=if let Some((begin,_,rva))=record{
            let Some(h)=phys(base+rva as u64,4,false)else{break;};
            let n=4+2*(*h.add(2)as usize);
            let padded=(n+3)&!3;
            let flags=*h>>3;
            if flags&3!=0&&flags&4==0&&rva as usize+padded+4<=size{
                if let Some(p)=phys(base+rva as u64+padded as u64,4,false){
                    let handler=ptr::read_unaligned(p.cast::<u32>());
                    if handler!=0&&(handler as usize)<size&&direct_callback_valid(base+handler as u64){
                        DIRECT_EXCEPTION_HANDLERS+=1;
                        serial::metric("H5K: DIRECT_EXCEPTION_LANGUAGE_HANDLER_RVA=",handler as u64);
                    }
                }
            }
            if rva as usize+n>size{break;}
            let Some(p)=phys(base+rva as u64,n,false)else{break;};
            crate::compat_unwind::unwind(&mut c,(pc-base-begin as u64)as u32,core::slice::from_raw_parts(p,n),read)
        }else{crate::compat_unwind::leaf(&mut c,read)};
        if result.is_err()||c.sp<=old||c.sp>top{break;}
    }
}
unsafe fn direct_exception_contain(r:&DirectException,f:&Frame){
    direct_exception_stack(r,f);
    serial::line("H5K: DIRECT_EXCEPTION_NEEDS_LANGUAGE_DISPATCH");
    H5_TRIAL_RIP=r.pc;H5_TRIAL_FAULT=0;H5_TRIAL_STATUS=6;
}
// Build the ordered first-chance handler list from the actual PE unwind
// directory. Only EHANDLER entries outside their prolog are dispatched.
// Chained entries and unsupported unwind opcodes remain explicit boundaries.
unsafe fn direct_language_frames(r:&DirectException,f:&Frame,base_out:u64)->alloc::vec::Vec<DirectLanguageFrame>{
    let mut result=alloc::vec::Vec::new();
    let mut regs=[0u64;16];for(i,j)in [3,5,6,7,12,13,14,15].iter().enumerate(){regs[*j]=H5_DIRECT_NV[i];}
    let mut c=crate::compat_unwind::Context{pc:r.pc,sp:f.rsp+8,regs};c.regs[4]=c.sp;
    let (bottom,top)=direct_thread_bounds();
    let read=|at:u64|{if at<bottom||at.checked_add(8)?>top{return None;}phys(at,8,false).map(|p|ptr::read_unaligned(p.cast::<u64>()))};
    for _ in 0..32{
        let Some(pc)=c.pc.checked_sub(1)else{break;};
        let Some((base,size,record))=direct_unwind_record(pc)else{break;};
        let old=c.sp;let current=c;
        let step=if let Some((begin,_,rva))=record{
            let Some(h)=phys(base+rva as u64,4,false)else{break;};
            let n=4+2*(*h.add(2)as usize);let padded=(n+3)&!3;
            let flags=*h>>3;let offset=(pc-base-begin as u64)as u32;
            if flags&4!=0||rva as usize+n>size{break;}
            let Some(p)=phys(base+rva as u64,n,false)else{break;};
            let step=crate::compat_unwind::unwind(&mut c,offset,core::slice::from_raw_parts(p,n),read);
            if step.is_ok()&&flags&1!=0&&offset>=*h.add(1)as u32&&rva as usize+padded+4<=size{
                let data=base+rva as u64+padded as u64+4;
                let Some(hp)=phys(data-4,4,false)else{break;};
                let handler=base+ptr::read_unaligned(hp.cast::<u32>())as u64;
                let frame_reg=(*h.add(3)&15)as usize;
                let establisher=if frame_reg==0{current.sp}else{match current.regs[frame_reg].checked_sub((*h.add(3)>>4)as u64*16){Some(v)=>v,None=>break}};
                let function=direct_lookup_function(pc,base_out,0);
                if function==0||establisher<bottom||establisher>=top||handler<base||handler>=base+size as u64||!direct_callback_valid(handler){break;}
                // DISPATCHER_CONTEXT.ContextRecord is the virtual caller context.
                result.push(DirectLanguageFrame{pc:current.pc,base,function,establisher,handler,data,context:c});
            }step
        }else{crate::compat_unwind::leaf(&mut c,read)};
        if step.is_err()||c.sp<=old||c.sp>top{break;}
    }result
}
unsafe fn direct_cpp_type(r:&DirectException){
    // MSVC x64 ThrowInfo and CatchableTypeArray contain image-relative RVAs.
    if r.code!=0xe06d7363||r.count!=4||r.args[0]!=0x19930520{return;}
    let base=r.args[3];let info=r.args[2];
    if direct_module_containing(info).is_none_or(|(b,_)|b!=base){return;}
    let Some(p)=phys(info,16,false)else{return;};
    let read_rva=|v:u64|->Option<u64>{
        let p=phys(v,4,false)?;let off=ptr::read_unaligned(p.cast::<u32>())as u64;
        let at=base.checked_add(off)?;if off==0||direct_module_containing(at).is_none_or(|(b,_)|b!=base){return None;}Some(at)
    };
    let _=p;
    // MSVC std::exception has a diagnostic message pointer following its
    // vtable. Log only a bounded readable string in the isolated guest.
    if let Some(q)=phys(r.args[1],16,false){
        let message=ptr::read_unaligned(q.add(8).cast::<u64>());
        let mut text=[0u8;240];
        if let Some(n)=read_ascii(message,false,&mut text){
            if n!=0&&text[..n].iter().all(|b|(32..127).contains(b)){
                serial::write("H5K: DIRECT_CPP_EXCEPTION_MESSAGE|");serial::line(core::str::from_utf8(&text[..n]).unwrap_or("?"));
            }
        }
    }
    let Some(array)=read_rva(info+12)else{return;};
    let Some(p)=phys(array,4,false)else{return;};let count=ptr::read_unaligned(p.cast::<u32>()).min(16);
    for i in 0..count{
        let Some(ct)=read_rva(array+4+i as u64*4)else{break;};
        let Some(ty)=read_rva(ct+4)else{continue;};
        let mut name=[0u8;256];if let Some(n)=read_ascii(ty+16,false,&mut name){
            serial::write("H5K: DIRECT_CPP_CATCHABLE_TYPE|");serial::line(core::str::from_utf8(&name[..n]).unwrap_or("?"));
        }
    }
}
unsafe fn direct_write_language_context(out:u64,c:crate::compat_unwind::Context,flags:u64)->bool{
    let Some(p)=phys(out,1232,true)else{return false;};ptr::write_bytes(p,0,1232);
    // Integer/control subset. XMM unwind and debug registers not advertised.
    ptr::write_unaligned(p.add(48).cast::<u32>(),0x00100003);
    ptr::write_unaligned(p.add(56).cast::<u16>(),0x23);
    ptr::write_unaligned(p.add(66).cast::<u16>(),0x1b);
    ptr::write_unaligned(p.add(68).cast::<u32>(),flags as u32);
    for i in 0..16{ptr::write_unaligned(p.add(120+i*8).cast::<u64>(),c.regs[i]);}
    ptr::write_unaligned(p.add(152).cast::<u64>(),c.sp);ptr::write_unaligned(p.add(248).cast::<u64>(),c.pc);true
}
unsafe fn direct_language_callback(f:&mut Frame)->bool{
    let Some(p)=DIRECT_EXCEPTION_PENDING.as_ref()else{return false;};
    let Some(l)=p.language.get(p.language_index).copied()else{return false;};
    let dc=p.scratch+2640;let ctx=p.scratch+1408;
    if !direct_write_language_context(ctx,l.context,p.frame.flags)||phys(dc,80,true).is_none()||!write64(p.sp,DIRECT_EXCEPTION_RETURN){return false;}
    for(i,v)in [l.pc,l.base,l.function,l.establisher,0,ctx,l.handler,l.data,0,0].into_iter().enumerate(){if !write64(dc+i as u64*8,v){return false;}}
    f.rip=l.handler;f.rsp=p.sp;f.rcx=p.scratch;f.rdx=l.establisher;f.r8=p.scratch+160;f.r9=dc;
    DIRECT_LANGUAGE_CALLS+=1;
    serial::metric("H5K: DIRECT_LANGUAGE_HANDLER_ENTER=",l.handler-l.base);
    serial::metric("H5K: DIRECT_LANGUAGE_CONTROL_PC=",l.pc-l.base);
    true
}
unsafe fn direct_exception_callback(f:&mut Frame)->bool{
    let Some(p)=DIRECT_EXCEPTION_PENDING.as_ref()else{return false;};
    if p.index>=p.count||!direct_callback_valid(p.handlers[p.index])||!write64(p.sp,DIRECT_EXCEPTION_RETURN){return false;}
    f.rip=p.handlers[p.index];f.rsp=p.sp;f.rcx=p.scratch+1392;f.rdx=0;f.r8=0;f.r9=0;true
}
unsafe fn direct_raise(f:&mut Frame,code:u32,ret:u64)->Result<(),u32>{
    let r=direct_exception_record(code,f.rdx as u32,f.r8 as u32,f.r9,ret)?;
    if DIRECT_EXCEPTION_PENDING.is_some(){return Err(50);}
    DIRECT_EXCEPTION_COUNT+=1;DIRECT_EXCEPTION_CODE=r.code;
    serial::metric("H5K: DIRECT_EXCEPTION_CODE=",r.code as u64);serial::metric("H5K: DIRECT_EXCEPTION_FLAGS=",r.flags as u64);
    serial::metric("H5K: DIRECT_EXCEPTION_PARAMETER_COUNT=",r.count as u64);
    for i in 0..r.count{serial::metric("H5K: DIRECT_EXCEPTION_PARAMETER=",r.args[i]);}
    direct_cpp_type(&r);
    // EXCEPTION_RECORD, original CONTEXT, EXCEPTION_POINTERS, virtual
    // CONTEXT and DISPATCHER_CONTEXT. Scratch is private guest memory.
    let scratch=direct_virtual_alloc(0,4096,0x3000,4);if scratch==0{serial::line("H5K: DIRECT_EXCEPTION_SCRATCH_FAILED");return Err(8);}
    let Some(raw)=phys(scratch,2752,true)else{let _=direct_virtual_free(scratch,0,0x8000);return Err(998);};
    ptr::write_bytes(raw,0,2752);
    let language=direct_language_frames(&r,f,scratch+2720);
    DIRECT_EXCEPTION_HANDLERS+=language.len()as u64;
    if DIRECT_VEH_LEN==0&&language.is_empty(){let _=direct_virtual_free(scratch,0,0x8000);direct_exception_contain(&r,f);return Ok(());}
    ptr::write_unaligned(raw.cast::<u32>(),r.code);
    ptr::write_unaligned(raw.add(4).cast::<u32>(),r.flags);
    ptr::write_unaligned(raw.add(16).cast::<u64>(),r.pc);
    ptr::write_unaligned(raw.add(24).cast::<u32>(),r.count as u32);
    for i in 0..r.count{ptr::write_unaligned(raw.add(32+i*8).cast::<u64>(),r.args[i]);}
    let ctx=raw.add(160);
    // The API boundary captures nonvolatile registers and control state.
    ptr::write_unaligned(ctx.add(48).cast::<u32>(),0x00100001);
    for(i,j)in [3usize,5,6,7,12,13,14,15].iter().enumerate(){ptr::write_unaligned(ctx.add(120+*j*8).cast::<u64>(),H5_DIRECT_NV[i]);}
    ptr::write_unaligned(ctx.add(56).cast::<u16>(),f.cs as u16);
    ptr::write_unaligned(ctx.add(66).cast::<u16>(),f.ss as u16);
    ptr::write_unaligned(ctx.add(68).cast::<u32>(),f.flags as u32);
    ptr::write_unaligned(ctx.add(152).cast::<u64>(),f.rsp+8);
    ptr::write_unaligned(ctx.add(248).cast::<u64>(),ret);
    ptr::write_unaligned(raw.add(1392).cast::<u64>(),scratch);
    ptr::write_unaligned(raw.add(1400).cast::<u64>(),scratch+160);
    let Some(sp)=f.rsp.checked_sub(64).map(|v|(v&!15)-8)else{let _=direct_virtual_free(scratch,0,0x8000);return Err(998);};
    if sp<direct_thread_bounds().0||phys(sp,64,true).is_none(){let _=direct_virtual_free(scratch,0,0x8000);return Err(998);}
    let mut handlers=[0;16];for i in 0..DIRECT_VEH_LEN{handlers[i]=DIRECT_VEH[i].1;}
    let in_language=DIRECT_VEH_LEN==0;
    DIRECT_EXCEPTION_PENDING=Some(DirectExceptionPending{record:r,frame:*f,nv:H5_DIRECT_NV,fx:H5_DIRECT_FX.0,scratch,sp,handlers,count:DIRECT_VEH_LEN,index:0,language,language_index:0,in_language});
    let ok=if in_language{direct_language_callback(f)}else{direct_exception_callback(f)};
    if !ok{DIRECT_EXCEPTION_PENDING=None;let _=direct_virtual_free(scratch,0,0x8000);return Err(998);}Ok(())
}
unsafe fn direct_exception_return(f:&mut Frame)->bool{
    let Some(mut p)=DIRECT_EXCEPTION_PENDING.take()else{return false;};
    if f.cs!=0x23||f.rsp!=p.sp+8{let _=direct_virtual_free(p.scratch,0,0x8000);return false;}
    let disposition=f.rcx as u32;
    if p.in_language{
        DIRECT_LANGUAGE_RETURNS+=1;serial::metric("H5K: DIRECT_LANGUAGE_DISPOSITION=",disposition as u64);
        if disposition==1&&p.language_index+1<p.language.len(){p.language_index+=1;DIRECT_EXCEPTION_PENDING=Some(p);return direct_language_callback(f);}
        // ExceptionContinueSearch with no remaining frame, nested/collided
        // unwind and noncontinuable resumes must not be treated as success.
        *f=p.frame;H5_DIRECT_NV=p.nv;H5_DIRECT_FX.0=p.fx;H5_DIRECT_SWITCH=1;let _=direct_virtual_free(p.scratch,0,0x8000);direct_exception_contain(&p.record,f);return true;
    }
    if disposition==u32::MAX&&p.record.flags&1==0{
        // Only unchanged control context is supported, never arbitrary
        // context injection or noncontinuable exception resumption.
        let ctx=p.scratch+160;
        let unchanged=phys(ctx,1232,false).is_some_and(|q|ptr::read_unaligned(q.add(248).cast::<u64>())==p.record.pc&&ptr::read_unaligned(q.add(152).cast::<u64>())==p.frame.rsp+8&&ptr::read_unaligned(q.add(68).cast::<u32>())==p.frame.flags as u32);
        if unchanged{
            *f=p.frame;H5_DIRECT_NV=p.nv;H5_DIRECT_FX.0=p.fx;H5_DIRECT_SWITCH=1;
            let _=direct_virtual_free(p.scratch,0,0x8000);DIRECT_EXCEPTION_CONTINUED+=1;serial::line("H5K: DIRECT_EXCEPTION_CONTINUED");return true;
        }
    }else if disposition==0&&p.index+1<p.count{
        p.index+=1;DIRECT_EXCEPTION_PENDING=Some(p);return direct_exception_callback(f);
    }
    if disposition==0&&!p.language.is_empty(){p.in_language=true;DIRECT_EXCEPTION_PENDING=Some(p);return direct_language_callback(f);}
    *f=p.frame;H5_DIRECT_NV=p.nv;H5_DIRECT_FX.0=p.fx;H5_DIRECT_SWITCH=1;let _=direct_virtual_free(p.scratch,0,0x8000);
    direct_exception_contain(&p.record,f);true
}
unsafe fn direct_exception_fixture(entry:u64)->bool{
    let at=STACK+0xb00;let Some(p)=phys(at,16,true)else{return false;};
    ptr::write_unaligned(p.cast::<u64>(),0x11223344);ptr::write_unaligned(p.add(8).cast::<u64>(),0x55667788);
    let ok=direct_exception_record(0xe0000001,1,2,at,entry).is_ok_and(|r|r.args[..2]==[0x11223344,0x55667788]&&r.flags==1)
        &&direct_exception_record(1,0,16,at,entry).is_err()&&direct_exception_record(1,0,1,1,entry).is_err();
    let a=direct_veh_add(false,entry).unwrap_or(0);let b=direct_veh_add(true,entry).unwrap_or(0);
    let ok=ok&&a!=0&&b!=0&&a!=b&&DIRECT_VEH[0].0==b&&direct_veh_remove(a)&&direct_veh_remove(b)&&!direct_veh_remove(b);
    ptr::write_bytes(p,0,16);direct_exception_reset();ok
}
// Optimized guest WNDPROCs can tail-call DefWindowProc. A legitimate
// tail-call keeps the controlled callback's return address on its exact
// stack slot. Permit only the currently active matching callback frame,
// not arbitrary jumps to a trampoline or general executable stub pages.
static mut DIRECT_WINDOW_TAIL_CALLS:u64=0;
unsafe fn direct_window_tail_return(ret:u64,sp:u64)->bool{
    if ret!=DIRECT_WINDOW_RETURN||DIRECT_CREATE_DEPTH==0{return false;}
    let c=DIRECT_CREATES[DIRECT_CREATE_DEPTH-1];
    sp==c.callback_sp&&direct_window_owner(c.handle)==Some(DIRECT_THREAD_CURRENT)
}
unsafe fn direct_theme_tail_return(ret:u64,sp:u64)->bool{
    if ret!=DIRECT_MSG_RETURN||DIRECT_MSG_DEPTH==0{return false;}
    let p=DIRECT_MSG_FRAMES[DIRECT_MSG_DEPTH-1];
    p.id==498&&sp==p.callback_sp&&direct_window_owner(p.hwnd)==Some(DIRECT_THREAD_CURRENT)
}
// Keep the large compatibility dispatcher in its own stack frame rather than
// merging its scratch storage with the legacy dispatcher at the interrupt gate.
#[inline(never)]
unsafe fn direct_dispatch(f:&mut Frame){
    if f.rax==FULL3_CALLBACK_ID&&f.rip==FULL3_CALLBACK_RETURN+10{if !full3_callback_return(f){H5_TRIAL_STATUS=4;}return;}
    if f.rax==DIRECT_EXCEPTION_ID&&f.rip==DIRECT_EXCEPTION_RETURN+10{if !direct_exception_return(f){H5_TRIAL_STATUS=4;}return;}
    if f.rax==DIRECT_MSG_ID&&f.rip==DIRECT_MSG_RETURN+10{if !direct_message_return(f){H5_TRIAL_STATUS=4;}return;}
    if f.rax==DIRECT_WINDOW_ID&&f.rip==DIRECT_WINDOW_RETURN+10{let value=f.rcx;if !direct_window_return(f,value){serial::line("H5K: DIRECT_WINDOW_RETURN_INVALID");serial::metric("H5K: DIRECT_WINDOW_RETURN_STACK=",f.rsp);H5_TRIAL_RIP=f.rip;H5_TRIAL_STATUS=4;}return;}
    if NATIVE_EDITOR_ACTIVE&&DIRECT_THREAD_CURRENT!=0&&!DIRECT_THREADS[DIRECT_THREAD_CURRENT].started{DIRECT_THREADS[DIRECT_THREAD_CURRENT].started=true;DIRECT_THREAD_EXECUTED+=1;serial::line("H5K: DIRECT_THREAD_GUEST_EXECUTED");}
    if f.rax==DIRECT_THREAD_ID&&f.rip==DIRECT_THREAD_RETURN+9{let (_,top)=direct_thread_bounds();if DIRECT_THREAD_CURRENT==0||f.rsp!=top-32||f.cs!=0x23{H5_TRIAL_STATUS=4;}else{let code=f.rcx as u32;direct_thread_exit(f,code);}return;}
    if f.rax==DIRECT_ONCE_ID&&f.rip==DIRECT_ONCE_RETURN+9{if !direct_once_return(f){H5_TRIAL_STATUS=4;}return;}
    if f.rax==DIRECT_FONT_ENUM_ID&&f.rip==DIRECT_FONT_ENUM_RETURN+9{if !direct_font_enum_return(f){serial::line("H5K: DIRECT_FONT_ENUM_RETURN_INVALID");H5_TRIAL_STATUS=4;}return;}
    if f.rax==DIRECT_POS_ID&&f.rip==DIRECT_POS_RETURN+9{if !direct_pos_return(f){serial::line("H5K: DIRECT_WINDOW_POS_RETURN_INVALID");H5_TRIAL_STATUS=4;}return;}
    if f.rax==DIRECT_HOOK_ID&&f.rip==DIRECT_HOOK_RETURN+10{if !direct_hook_return(f){serial::line("H5K: DIRECT_HOOK_RETURN_INVALID");H5_TRIAL_STATUS=4;}return;}
    // Only the controlled guest return trampoline can complete a DLL call.
    if (DIRECT_ATTACH_ACTIVE||NATIVE_EDITOR_ACTIVE)&&f.rax==256&&f.rip==AUX+0xe09&&f.cs==0x23&&f.rsp==TOP-32{
        EXIT=f.rcx as u32;H5_TRIAL_STATUS=1;return;
    }
    let id=f.rax as usize;
    if id>=DIRECT_NAMES.len()||f.rip!=DIRECT_STUB+id as u64*16+7||f.cs!=0x23||
       f.rsp<direct_thread_bounds().0||f.rsp.checked_add(8).is_none_or(|v|v>direct_thread_bounds().1){
        serial::metric("H5K: DIRECT_API_REJECTED_ID=",f.rax);
        DIRECT_LAST_REJECTED_ID=f.rax;H5_TRIAL_RIP=f.rip;H5_TRIAL_STATUS=4;return;
    }
    let Some(ret)=phys(f.rsp,8,false).map(|p|ptr::read_unaligned(p.cast::<u64>()))else{H5_TRIAL_STATUS=4;return;};
    let window_tail=direct_window_tail_return(ret,f.rsp);
    if ret==0||!direct_callback_valid(ret)&&!(DIRECT_THREAD_CURRENT!=0&&ret==DIRECT_THREAD_RETURN)&&!window_tail&&!direct_theme_tail_return(ret,f.rsp)&&!direct_font_enum_tail(ret,f.rsp)&&!direct_pos_tail(ret,f.rsp)&&!direct_hook_tail(ret,f.rsp)&&!full3_callback_tail(ret,f.rsp){
        serial::write("H5K: DIRECT_API_INVALID_RETURN|");serial::line(DIRECT_NAMES[id]);
        serial::metric("H5K: DIRECT_API_RETURN_ADDRESS=",ret);
        serial::metric("H5K: DIRECT_API_RETURN_STACK=",f.rsp);
        serial::metric("H5K: DIRECT_API_CREATE_DEPTH=",DIRECT_CREATE_DEPTH as u64);
        H5_TRIAL_RIP=f.rip;H5_TRIAL_FAULT=ret;H5_TRIAL_STATUS=4;return;
    }
    if window_tail{
        DIRECT_WINDOW_TAIL_CALLS+=1;
        serial::write("H5K: DIRECT_WINDOW_TAIL_CALL|");serial::line(DIRECT_NAMES[id]);
    }
    if DIRECT_CORE_LAUNCH_ACTIVE&&ret>=DIRECT_CORE_BASE&&ret-DIRECT_CORE_BASE<DIRECT_CORE_BACKING.1 as u64{
        if DIRECT_CORE_LAUNCH_CALLS==0{serial::line("H5K: CHROME64_CORE_API_FROM_LAUNCHER_OK");}
        DIRECT_CORE_LAUNCH_CALLS+=1;
    }
    let x=f.rcx;f.rax=0;
    let good=match id{
        0|1=>if let Some(time)=crate::security::filetime(){if write64(x,time){DIRECT_TIME_CALLS+=1;true}else{false}}else{false},
        2=>{f.rax=1;true},
        3=>{f.rax=DIRECT_THREAD_CURRENT as u64+1;true},
        4|5=>{let ok=write64(x,if id==4{platform::ticks()}else{100});if ok{f.rax=1;}else{LAST=87;}ok},
        6=>{f.rax=platform::ticks().wrapping_mul(10)as u32 as u64;true},
        7=>{f.rax=platform::ticks().wrapping_mul(10);true},
        8=>{f.rax=u64::MAX;true},
        9=>{f.rax=u64::MAX-1;true},
        10|12=>{
            let flags=if id==10{f.r8 as u32}else{0};
            if direct_lock(x,0,f.rdx as u32 as u64,flags){f.rax=1;true}
            else{direct_set_error(87);false}
        },
        11=>direct_lock(x,0,0,0),
        13|14=>{let ok=direct_lock(x,1,0,0);if ok&&id==14{f.rax=1;}ok},
        15=>direct_lock(x,2,0,0),
        16=>direct_lock(x,3,0,0),
        17=>{f.rax=phys(direct_thread_teb()+0x68,4,false).map(|p|ptr::read_unaligned(p.cast::<u32>())).unwrap_or(LAST)as u64;true},
        18=>{direct_set_error(x as u32);true},
        19=>{f.rax=processor_feature(x as u32)as u64;true},
        20..=27=>{if let Some(v)=direct_storage(id<24,((id-20)%4)as u8,x,f.rdx){f.rax=v;true}else{false}},
        28=>{if direct_mapping_overlap(x,f.rdx)||direct_thread_overlap(x,f.rdx){direct_set_error(87);return;}serial::metric("H5K: CHROME64_PROTECT_ADDRESS=",x);serial::metric("H5K: CHROME64_PROTECT_SIZE=",f.rdx);serial::metric("H5K: CHROME64_PROTECT_FLAGS=",f.r8);f.rax=direct_protect(x,f.rdx,f.r8 as u32,f.r9)as u64;true},
        29=>{
            if x!=0&&(direct_mapping_overlap(x,f.rdx)||direct_thread_overlap(x,f.rdx)){direct_set_error(87);return;}
            DIRECT_VM_MAX_REQUEST=DIRECT_VM_MAX_REQUEST.max(f.rdx);
            serial::metric("H5K: CHROME64_ALLOC_ADDRESS=",x);serial::metric("H5K: CHROME64_ALLOC_SIZE=",f.rdx);
            serial::metric("H5K: CHROME64_ALLOC_TYPE=",f.r8);serial::metric("H5K: CHROME64_ALLOC_PROTECT=",f.r9);
            f.rax=direct_virtual_alloc(x,f.rdx,f.r8 as u32,f.r9 as u32);
            serial::metric("H5K: CHROME64_ALLOC_RESULT=",f.rax);
            if f.rax==0{DIRECT_VM_FAILURES+=1;serial::metric("H5K: CHROME64_ALLOC_ERROR=",LAST as u64);}true
        },
        30=>{if direct_mapping_overlap(x,f.rdx)||direct_thread_overlap(x,f.rdx){direct_set_error(87);}else{f.rax=direct_virtual_free(x,f.rdx,f.r8 as u32)as u64;}true},
        31=>{serial::metric("H5K: CHROME64_QUERY_ADDRESS=",x);f.rax=direct_virtual_query(x,f.rdx,f.r8);serial::metric("H5K: CHROME64_QUERY_RESULT=",f.rax);true},
        32=>{if x==u64::MAX&&(f.rdx==0||f.r8==0||usize::try_from(f.r8).ok().and_then(|n|phys(f.rdx,n,false)).is_some()){
            core::arch::x86_64::__cpuid(0);f.rax=1;
        }else{direct_set_error(87);}true},
        33=>{f.rax=DIRECT_HEAP_HANDLE;true},
        34=>{if x==DIRECT_HEAP_HANDLE&&f.rdx&!8==0{f.rax=direct_heap_alloc(f.r8);if f.rax==0{direct_set_error(8);}}else{direct_set_error(87);}true},
        35=>{if x==DIRECT_HEAP_HANDLE&&f.rdx==0&&direct_heap_size(f.r8).is_some(){f.rax=release(f.r8)as u64;}else{direct_set_error(87);}true},
        36=>{if x==DIRECT_HEAP_HANDLE&&f.rdx&!0x18==0{f.rax=direct_heap_realloc(f.r8,f.r9,f.rdx as u32);if f.rax==0{direct_set_error(8);}}else{direct_set_error(87);}true},
        37=>{f.rax=if x==DIRECT_HEAP_HANDLE&&f.rdx==0{direct_heap_size(f.r8).map(|n|n as u64).unwrap_or(u64::MAX)}else{u64::MAX};true},
        38=>{f.rax=AUX+0x1500;true},
        39=>{f.rax=AUX+0x1400;true},
        40|41=>{f.rax=direct_module(x,id==41);true},
        42|43=>{if let Some(p)=phys(x,104,true){ptr::write_bytes(p,0,104);ptr::write_unaligned(p.cast::<u32>(),104);true}else{false}},
        44=>{f.rax=0;true}, // one emulated diagnostic CPU
        45|46=>{f.rax=direct_library(x,id==45,f.rdx,f.r8 as u32);true},
        47|48=>{f.rax=direct_library(x,id==47,0,0);true},
        49=>{f.rax=direct_proc(x,f.rdx);true},
        50=>{f.rax=direct_free_library(x)as u64;true},
        51|52=>{f.rax=direct_module_ex(x as u32,f.rdx,f.r8,id==51)as u64;true},
        53=>{
            // ProcessPrng uses actual platform entropy. No fake success or
            // predictable fallback when the VM CPU has no entropy capability.
            f.rax=direct_prng(x,f.rdx)as u64;true
        },
        54..=60=>{if let Some(v)=direct_srw(x,(id-54)as u8){f.rax=v;true}else{false}},
        61..=63=>direct_cv(x,id==61),
        64=>{if let Some(v)=direct_cv_sleep(x,f.rdx,f.r8 as u32,f.r9 as u32){f.rax=v;true}else{false}},
        65=>{if let Some(v)=direct_wait_address(x,f.rdx,f.r8,f.r9 as u32){f.rax=v;true}else{false}},
        66|67=>phys(x,1,false).is_some(), // no queued waiters in this diagnostic
        68=>{f.rax=direct_getstd(x as u32);true},
        69=>{f.rax=direct_setstd(x as u32,f.rdx)as u64;true},
        70=>{if direct_console_index(x).is_some(){f.rax=2;direct_set_error(0);}else if fs().handle_info(x).is_ok(){f.rax=1;direct_set_error(0);}else{direct_set_error(6);}true},
        71=>{if let Some(i)=direct_console_index(x){if write32(f.rdx,DIRECT_STD_MODE[i]){f.rax=1;}else{direct_set_error(998);}}else{direct_set_error(6);}true},
        72=>{if let Some(i)=direct_console_index(x){if f.rdx&!0x1ff==0{DIRECT_STD_MODE[i]=f.rdx as u32;f.rax=1;}else{direct_set_error(87);}}else{direct_set_error(6);}true},
        73|74=>{f.rax=65001;true},
        75|76=>{direct_io(f,id==75);true},
        77=>{f.rax=direct_close(x)as u64;true},
        78|79=>{f.rax=direct_create(f,id==78);true},
        80=>{f.rax=u32::MAX as u64;if f.rdx==0||write32(f.rdx,0){match fs().size(x){Ok(n)=>{f.rax=n as u64;direct_set_error(0);},Err(e)=>direct_set_error(e)}}else{direct_set_error(998);}true},
        81=>{match fs().size(x){Ok(n)=>{if write64(f.rdx,n as u64){f.rax=1;}else{direct_set_error(998);}},Err(e)=>direct_set_error(e)}true},
        82=>{if f.r8==0||phys(f.r8,8,true).is_some(){match fs().seek(x,f.rdx as i64,f.r9 as u32){Ok(n)=>{if f.r8!=0{write64(f.r8,n as u64);}f.rax=1;},Err(e)=>direct_set_error(e)}}else{direct_set_error(998);}true},
        83=>{match fs().truncate(x){Ok(())=>f.rax=1,Err(e)=>direct_set_error(e)}true},
        84=>{if fs().handle_info(x).is_ok(){f.rax=1;}else{direct_set_error(6);}true},
        85=>{match file_info(x,f.rdx){Ok(())=>f.rax=1,Err(e)=>direct_set_error(e)}true},
        86|87=>{f.rax=u32::MAX as u64;match direct_path(x,id==86).ok_or(123u32).and_then(|p|fs().attrs(p)){Ok(v)=>f.rax=v as u64,Err(e)=>direct_set_error(e)}true},
        88..=90=>{let r=direct_path(x,true).ok_or(123u32).and_then(|p|match id{88 if f.rdx==0=>fs().mkdir(p),88=>Err(87),89=>fs().rmdir(p),_=>fs().delete(p)});match r{Ok(())=>f.rax=1,Err(e)=>direct_set_error(e)}true},
        91=>{match find_first(x,f.rdx){Ok(h)=>f.rax=h,Err(e)=>{direct_set_error(e);f.rax=u64::MAX;}}true},
        92=>{match find_next(x,f.rdx){Ok(())=>f.rax=1,Err(e)=>direct_set_error(e)}true},
        93=>{match find_close(x){Ok(())=>f.rax=1,Err(e)=>direct_set_error(e)}true},
        94|95=>{f.rax=direct_cwd_get(f.rdx,x,id==94);true},
        96|97=>{f.rax=direct_string(f.rdx,x,b"C:\\",id==96,false);true},
        98|99=>{if let Some(p)=direct_module_path(x){f.rax=direct_string(f.rdx,f.r8,p,id==98,true);}else{direct_set_error(6);}true},
        100|101=>direct_system_info(x),
        102=>{if x as u16==0||x as u16==0xffff{f.rax=1;}else{direct_set_error(87);}true},
        103=>{if x==u64::MAX&&phys(f.rdx,8,true).is_some()&&phys(f.r8,8,true).is_some(){write64(f.rdx,1);write64(f.r8,1);f.rax=1;}else{direct_set_error(87);}true},
        104=>{f.rax=WIN_VERSION as u64;true},
        105|106=>{if version_info(x,id==105){f.rax=1;}else{direct_set_error(87);}true},
        107|108=>{f.rax=direct_env_get(x,f.rdx,f.r8,id==107);true},
        109|110=>{f.rax=direct_env_block(id==109);true},
        111|112=>{f.rax=direct_env_free(x,id==111)as u64;true},
        113=>{f.rax=1252;true},
        114=>{f.rax=437;true},
        115=>{f.rax=matches!(x as u32,437|1252|65001)as u64;true},
        116|117=>{let(y,z,w)=(f.rdx,f.r8,f.r9);if id==116{mb_to_wide(f,x,y,z,w);}else{wide_to_mb(f,x,y,z,w);}if f.rax==0{direct_set_error(LAST);}true},
        118=>{let last=LAST;f.rax=direct_storage(true,2,x,0).unwrap_or(0);direct_set_error(last);true},
        119|120=>{let mut b=[0u8;512];if let Some(n)=read_ascii(x,id==119,&mut b){serial::write("H5K: CHROME64_DEBUG|");serial::line(core::str::from_utf8(&b[..n]).unwrap_or("?"));}true},
        121=>true, // no large physical pages supported
        122=>{if x==u64::MAX{f.rax=1;}else{direct_set_error(6);}true},
        123=>{if let Some(i)=direct_thread_handle(x,0x40){f.rax=i as u64+1;}else{direct_set_error(6);}true},
        124=>{f.rax=direct_cp_info(x as u32,f.rdx,false,false)as u64;true},
        125|126=>{if f.rdx==0{f.rax=direct_cp_info(x as u32,f.r8,true,id==125)as u64;}else{direct_set_error(87);}true},
        127..=131=>{f.rax=0x409;true},
        132|133=>{if f.rdx>=6{let n=direct_string(x,f.rdx,b"en-US",true,false);if n!=0{f.rax=n+1;}}else{direct_set_error(122);}true},
        134|135|136=>{if (id==136&&direct_locale_name(x))||(id!=136&&direct_lcid(x)){f.rax=direct_locale_info(f.rdx as u32,f.r8,f.r9,id!=135);}else{direct_set_error(87);}true},
        137=>{f.rax=(direct_lcid(x)&&matches!(f.rdx as u32,1|2))as u64;true},
        138=>{f.rax=direct_locale_name(x)as u64;true},
        139|140=>{if (id==139&&direct_lcid(x))||(id==140&&direct_locale_name(x)&&arg(f,56)==Some(0)&&arg(f,64)==Some(0)&&arg(f,72)==Some(0)){
            if let (Some(dst),Some(cap))=(arg(f,40),arg(f,48)){f.rax=direct_map_string(f.rdx as u32,f.r8,f.r9,dst,cap);}
        }else{direct_set_error(87);}true},
        141|142=>{if ((id==141&&direct_lcid(x))||(id==142&&direct_locale_name(x)&&arg(f,56)==Some(0)&&arg(f,64)==Some(0)&&arg(f,72)==Some(0)))&&f.rdx&!1==0{
            if let (Some(b),Some(bn))=(arg(f,40),arg(f,48)){f.rax=direct_compare(f.r8,f.r9,b,bn,f.rdx&1!=0);}
        }else{direct_set_error(1004);}true},
        143=>{if let Some(ignore)=arg(f,40){f.rax=direct_compare(x,f.rdx,f.r8,f.r9,ignore as u32!=0);}true},
        144=>{f.rax=direct_string_type(x as u32,f.rdx,f.r8,f.r9)as u64;true},
        145|146=>{if id==146{let n=direct_compare(x,u32::MAX as u64,f.rdx,u32::MAX as u64,true);if n!=0{f.rax=(n as i32-2)as u32 as u64;}else{f.rax=u32::MAX as u64;}}
            else{let mut a=[0u8;4096];let mut b=[0u8;4096];if let (Some(an),Some(bn))=(read_ascii(x,false,&mut a),read_ascii(f.rdx,false,&mut b)){
                a[..an].make_ascii_uppercase();b[..bn].make_ascii_uppercase();f.rax=match a[..an].cmp(&b[..bn]){core::cmp::Ordering::Less=>u32::MAX as u64,core::cmp::Ordering::Equal=>0,_=>1};
            }else{direct_set_error(87);f.rax=u32::MAX as u64;}}true},
        147|148=>{f.rax=direct_full_path(x,f.rdx,f.r8,f.r9,id==147);true},
        149|150=>{f.rax=direct_string(x,f.rdx,if id==149{b"C:\\Windows"}else{b"C:\\Windows\\System32"},true,false);true},
        151|152=>{f.rax=direct_expand_env(x,f.rdx,f.r8,id==151);true},
        153=>{if phys(x,8,true).is_some()&&phys(f.rdx,8,true).is_some(){let (bottom,top)=direct_thread_bounds();write64(x,bottom);write64(f.rdx,top);true}else{false}},
        154=>{if x==u64::MAX&&write32(f.rdx,0){f.rax=1;}else{direct_set_error(87);}true},
        155=>{if x==0{f.rax=3;}else{let mut b=[0u8;16];if read_ascii(x,true,&mut b).is_some_and(|n|b[..n].eq_ignore_ascii_case(b"C:\\")){f.rax=3;}else{f.rax=1;}}true},
        156=>{if x!=0&&(!direct_heap_size(x).is_some()||!release(x)){direct_set_error(6);f.rax=x;}true},
        157=>direct_slist_init(x),
        158..=162=>{if let Some(v)=direct_slist(x,(id-157)as u8,f.rdx,f.r8,f.r9){f.rax=v;true}else{false}},
        163|164=>{match event_create(x,f.rdx as u32!=0,f.r8 as u32!=0,f.r9,id==163){Ok(h)=>f.rax=h,Err(e)=>direct_set_error(e)}true},
        165|166=>{match event_set(x,id==165){Ok(())=>f.rax=1,Err(e)=>direct_set_error(e)}true},
        167|168=>{f.rax=u32::MAX as u64;if id==168&&f.r8!=0{direct_set_error(120);}else if NATIVE_EDITOR_ACTIVE{match direct_thread_wait(f,x,f.rdx as u32){Ok(None)=>{DIRECT_API_CALLS+=1;return;},Ok(Some(v))=>f.rax=v,Err(e)=>direct_set_error(e)}}else if direct_mutex_is(x){match direct_mutex_try_wait(x,DIRECT_THREAD_CURRENT){Ok(258) if f.rdx as u32!=0=>direct_set_error(120),Ok(v)=>f.rax=v as u64,Err(e)=>direct_set_error(e)}}else{match event_wait(x,f.rdx as u32){Ok(v)=>f.rax=v as u64,Err(e)=>direct_set_error(e)}}true},
        169=>{if direct_mutex_is(x)||event_index(x).is_some()||direct_console_index(x).is_some()||fs().handle_info(x).is_ok(){let flags=if (0x100..0x120).contains(&x)&&DIRECT_FILE_INHERIT[(x-0x100)as usize]{1}else{0};if write32(f.rdx,flags){f.rax=1;}else{direct_set_error(998);}}else{direct_set_error(6);}true},
        170=>{f.rax=DIRECT_ERROR_MODE as u64;true},
        171=>{f.rax=DIRECT_ERROR_MODE as u64;DIRECT_ERROR_MODE=x as u32&0x8007;true},
        172..=193=>{f.rax=direct_winreg(f,id)as u64;true},
        194..=199=>{DIRECT_NT_LAST=direct_ntreg(f,id-194);f.rax=DIRECT_NT_LAST as u64;true},
        200=>{DIRECT_NT_LAST=direct_rtl_user_path(x);f.rax=DIRECT_NT_LAST as u64;true},
        201=>direct_rtl_free(x),
        202=>direct_rtl_init(x,f.rdx),
        203=>{f.rax=crate::live_registry::dos_status(x as u32)as u64;true},
        204=>{f.rax=DIRECT_NT_LAST as u64;true},
        205=>{if let Some(v)=direct_filter(x){f.rax=v;true}else{false}},
        206=>true, // no attached guest debugger in this isolated trial
        207=>{DIRECT_TIMER_CALLS+=1;f.rax=crate::pe32_startup::tick_count(platform::ticks())as u64;true},
        208=>{f.rax=direct_mm_caps(x,f.rdx as u32)as u64;true},
        209|210=>{f.rax=direct_mm_period(x as u32,id==209)as u64;true},
        211|212=>{f.rax=direct_cwd_set(x,id==211)as u64;true},
        213|214=>{f.rax=direct_attrs_ex(x,f.rdx as u32,f.r8,id==213)as u64;true},
        215|216=>{let r=direct_path(x,id==215).ok_or(123u32).and_then(|p|fs().set_attrs(p,f.rdx as u32));match r{Ok(())=>f.rax=1,Err(e)=>direct_set_error(e)}true},
        217|218=>{let r=direct_path(x,id==217).zip(direct_path(f.rdx,id==217)).ok_or(123u32).and_then(|(a,b)|fs().rename(a,b));match r{Ok(())=>f.rax=1,Err(e)=>direct_set_error(e)}true},
        219..=221=>{let r=direct_path(x,false).ok_or(123u32).and_then(|p|match id{219 if f.rdx==0=>fs().mkdir(p),219=>Err(87),220=>fs().rmdir(p),_=>fs().delete(p)});match r{Ok(())=>f.rax=1,Err(e)=>direct_set_error(e)}true},
        222=>{f.rax=1;true}, // private ANSI adapters use the ANSI code page
        223=>{f.rax=4;true}, // private C: drive only
        224|225=>{f.rax=direct_drive_strings(x,f.rdx,id==224);true},
        226|227=>{f.rax=direct_version_size(x,f.rdx,id==226,0);true},
        228|229=>{f.rax=direct_version_get(x,f.r8,f.r9,id==228,0)as u64;true},
        230=>{f.rax=direct_version_query(x,f.rdx,f.r8,f.r9)as u64;true},
        231|232=>{f.rax=direct_version_size(f.rdx,f.r8,id==231,x as u32);true},
        233|234=>{if let Some(out)=arg(f,40){f.rax=direct_version_get(f.rdx,f.r9,out,id==233,x as u32)as u64;}else{direct_set_error(87);}true},
        235=>{if let Some(out)=arg(f,40){f.rax=direct_product(x as u32,f.rdx as u32,f.r8 as u32,f.r9 as u32,out)as u64;}else{direct_set_error(87);}true},
        236=>{f.rax=direct_condition(x,f.rdx as u32,f.r8 as u8);true},
        237|238=>{f.rax=direct_verify_version(x,f.rdx as u32,f.r8,id==237)as u64;true},
        239=>{if matches!(x as u16,0|0xffff){f.rax=1;}else{direct_set_error(87);}true},
        240|241=>{f.rax=1;true}, // one presented logical processor group in this diagnostic
        242=>{f.rax=direct_group_affinity(x,f.rdx)as u64;true},
        243|244=>{f.rax=direct_string(x,f.rdx,if id==243{b"C:\\Windows"}else{b"C:\\Windows\\System32"},false,false);true},
        245=>crate::security::filetime().is_some_and(|ft|direct_system_fields(x,ft)),
        246=>{if let Some(p)=phys(x,8,false){f.rax=direct_system_fields(f.rdx,ptr::read_unaligned(p.cast::<u64>()))as u64;}else{direct_set_error(998);}true},
        247=>{f.rax=direct_fields_filetime(x,f.rdx)as u64;true},
        248..=259=>{match direct_security_call(id,x,f.rdx,f.r8,f.r9){Ok(v)=>{f.rax=v;if id==248&&v==1{DIRECT_ACL_OK+=1;}},Err(e)=>direct_set_error(e)}true},
        260|261=>{let result=match (arg(f,40),arg(f,48)){(Some(low),Some(name))=>direct_mapping_create(x,f.rdx,f.r8 as u32,f.r9 as u32,low as u32,name),_=>Err(998)};match result{Ok(v)=>f.rax=v,Err(e)=>{serial::metric("H5K: DIRECT_SECTION_ERROR=",e as u64);direct_set_error(e)}}true},
        262=>{let result=arg(f,40).ok_or(998u32).and_then(|n|direct_mapping_view(x,f.rdx as u32,f.r8 as u32,f.r9 as u32,n));match result{Ok(v)=>f.rax=v,Err(e)=>direct_set_error(e)}true},
        263|264=>{let result=if id==263{direct_mapping_unmap(x)}else{direct_mapping_flush(x,f.rdx)};match result{Ok(v)=>f.rax=v,Err(e)=>direct_set_error(e)}true},
        265=>{let result=match(arg(f,40),arg(f,48),arg(f,56)){(Some(rights),Some(inherit),Some(opts))=>direct_duplicate_handle(x,f.rdx,f.r8,f.r9,rights as u32,inherit as u32!=0,opts as u32),_=>Err(998)};match result{Ok(v)=>f.rax=v,Err(e)=>{serial::metric("H5K: DIRECT_DUP_ERROR=",e as u64);direct_set_error(e)}}true},
        266=>{f.rax=direct_pc_to_file_header(x,f.rdx);true},
        267=>{f.rax=direct_lookup_function(x,f.rdx,f.r8);true},
        268..=273=>{match direct_gdi_call(id,x,f.rdx,f.r8){Ok(v)=>{f.rax=v;if id==268&&v!=0{DIRECT_GDI_OK+=1;}},Err(e)=>direct_set_error(e)}true},
        274=>{if x%8!=0||!write64(x,0){direct_set_error(87);}true},
        275|276=>{let result=if id==275{direct_once_begin(x,f.rdx as u32,f.r8,f.r9)}else{direct_once_complete(x,f.rdx as u32,f.r8)};match result{Ok(v)=>f.rax=v,Err(e)=>direct_set_error(e)}true},
        277=>{match direct_once_execute(f){Ok(None)=>return,Ok(Some(v))=>f.rax=v,Err(e)=>direct_set_error(e)}true},
        278..=288=>{match direct_shlwapi(id,x,f.rdx,f.r8){Ok(v)=>{f.rax=v;if id==278&&v!=0{DIRECT_PATH_REMOVE_OK+=1;}},Err(e)=>{f.rax=if id==283{u32::MAX as u64}else{0};direct_set_error(e)}}true},
        289=>{let mut snapshot=Frame{rax:0,rcx:x,rdx:f.rdx,r8:f.r8,r9:f.r9,rip:f.rip,cs:f.cs,flags:f.flags,rsp:f.rsp,ss:f.ss};match direct_capture_backtrace(&mut snapshot,ret){Ok(v)=>f.rax=v,Err(e)=>direct_set_error(e)}true},
        290=>{let result=match(arg(f,40),arg(f,48)){(Some(flags),Some(out))=>direct_thread_create(x,f.rdx,f.r8,f.r9,flags as u32,out),_=>Err(998)};match result{Ok(v)=>f.rax=v,Err(e)=>{serial::metric("H5K: DIRECT_THREAD_CREATE_ERROR=",e as u64);direct_set_error(e)}}true},
        291=>{direct_thread_exit(f,x as u32);return;},
        292=>{if let Some(i)=direct_thread_handle(x,0x40){if write32(f.rdx,DIRECT_THREADS[i].exit){f.rax=1;}else{direct_set_error(998);}}else{direct_set_error(6);}true},
        293=>{f.rax=u32::MAX as u64;if let Some(i)=direct_thread_handle(x,2){if DIRECT_THREADS[i].state==THREAD_SUSPENDED{DIRECT_THREADS[i].state=THREAD_READY;f.rax=1;}else if matches!(DIRECT_THREADS[i].state,THREAD_READY|THREAD_RUNNING){f.rax=0;}else{direct_set_error(87);}}else{direct_set_error(6);}true},
        294=>{f.rax=(&*ptr::addr_of!(DIRECT_THREADS)).iter().any(|t|t.state==THREAD_READY)as u64;if f.rax!=0{direct_thread_schedule(f,true);return;}true},
        295=>{if !NATIVE_EDITOR_ACTIVE||!direct_thread_safe_switch(){H5_TRIAL_STATUS=4;return;}if x as u32==0{direct_thread_schedule(f,true);return;}let t=&mut DIRECT_THREADS[DIRECT_THREAD_CURRENT];t.state=THREAD_WAIT;t.wait=0;t.deadline=platform::ticks().saturating_add((x as u32 as u64).div_ceil(10));direct_thread_schedule(f,true);return;},
        296..=311=>{match direct_user_call(id,x,f.rdx){Ok(v)=>{f.rax=v;if id==296&&v!=0{DIRECT_GETDC_OK+=1;}if matches!(id,300|301)&&v!=0{DIRECT_CLASS_OK+=1;}},Err(e)=>{if matches!(id,306|307|309){f.rax=u32::MAX as u64;}direct_set_error(e);}}true},
        312..=319=>{match direct_lstr(id,x,f.rdx,f.r8){Ok(v)=>{f.rax=v;if id==312&&v!=0{DIRECT_STRING_OK+=1;}},Err(e)=>direct_set_error(e)}true},
        320=>{f.rax=x;match direct_create_window(f){Ok(())=>return,Err(e)=>{f.rax=0;direct_set_error(e)}}true},
        321..=327=>{let result=if id==321&&matches!(f.rdx as u32,0x0c|0x0d|0x0e){
            direct_caption_message(x,f.rdx as u32,f.r8,f.r9,true)
        }else{direct_window_query(id,x,f.rdx,f.r8)};
        match result{
            Ok(v)=>{f.rax=v;
                if id==321&&f.rdx==0x031a{serial::line("H5K: DIRECT_THEME_DEFAULT_MESSAGE_OK");}
                if id==321&&(0x0400..=0xffff).contains(&(f.rdx as u32)){
                    serial::metric("H5K: DIRECT_PRIVATE_DEFAULT_MESSAGE=",f.rdx as u32 as u64);
                    serial::metric("H5K: DIRECT_PRIVATE_DEFAULT_HWND=",x);
                    serial::metric("H5K: DIRECT_PRIVATE_DEFAULT_RESULT=",v);
                }
            },
            Err(e)=>{direct_set_error(e);if id==321&&e==50{serial::metric("H5K: DIRECT_DEFAULT_WINDOW_MESSAGE_UNSUPPORTED=",f.rdx);H5_TRIAL_RIP=f.rip;H5_TRIAL_STATUS=4;return;}}
        }true},
        328..=341=>{match direct_message_call(id,f,x){Ok(Some(v))=>f.rax=v,Ok(None)=>return,Err(e)=>{direct_set_error(e);if matches!(id,336|337){f.rax=u32::MAX as u64;}if e==120{serial::line("H5K: DIRECT_MESSAGE_UNSUPPORTED");H5_TRIAL_STATUS=4;return;}}}true},
        342|343=>{match direct_mutex_create(x,f.rdx as u32!=0,f.r8,id==343,DIRECT_THREAD_CURRENT){
            Ok((h,e))=>{f.rax=h;direct_set_error(e);DIRECT_MUTEX_OK+=1;serial::line("H5K: DIRECT_MUTEX_GUEST_CREATED");},
            Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_MUTEX_CREATE_ERROR=",e as u64);}
        }true},
        344|345=>{match direct_mutex_open(x as u32,f.rdx as u32!=0,f.r8,id==345){Ok(h)=>f.rax=h,Err(e)=>direct_set_error(e)}true},
        346=>{match direct_mutex_release(x,DIRECT_THREAD_CURRENT){Ok(())=>f.rax=1,Err(e)=>direct_set_error(e)}true},
        347..=358=>{f.rax=direct_shell_dispatch(id,f,x);true},
        359..=369=>{match direct_file_family(id,f,x){Ok(v)=>f.rax=v,Err(e)=>direct_set_error(e)}true},
        370|371=>{match direct_message_box(x,f.rdx,f.r8,f.r9 as u32,id==371){Ok(())=>{DIRECT_API_CALLS+=1;H5_TRIAL_STATUS=5;return;},Err(e)=>direct_set_error(e)}true},
        372..=378=>{match direct_tz_api(id,f,x){Ok(v)=>f.rax=v,Err(e)=>{if id==374||id==375{f.rax=u32::MAX as u64;}direct_set_error(e)}}true},
        379=>{match direct_raise(f,x as u32,ret){Ok(())=>{DIRECT_API_CALLS+=1;return;},Err(e)=>{direct_set_error(e);H5_TRIAL_STATUS=4;return;}}},
        380=>{match direct_veh_add(x as u32!=0,f.rdx){Ok(v)=>f.rax=v,Err(e)=>direct_set_error(e)}true},
        381=>{f.rax=direct_veh_remove(x)as u64;if f.rax==0{direct_set_error(87);}true},
        382..=389=>{match direct_cng_api(id,f,x){Ok(())=>{DIRECT_CNG_OK+=1;serial::write("H5K: DIRECT_CNG_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{f.rax=e as u64;serial::write("H5K: DIRECT_CNG_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_CNG_NTSTATUS=",e as u64);}}true},
        390..=393=>{match direct_dwm_api(id,x,f.rdx,f.r8,f.r9){Ok(())=>{DIRECT_DWM_OK+=1;serial::write("H5K: DIRECT_DWM_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{f.rax=e as u64;serial::write("H5K: DIRECT_DWM_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_DWM_HRESULT=",e as u64);}}true},
        394..=396=>{match direct_color_api(id,x,f.rdx,f.r8,f.r9){Ok(v)=>{f.rax=v;DIRECT_COLOR_OK+=1;serial::write("H5K: DIRECT_COLOR_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>direct_set_error(e)}true},
        397=>{f.rax=compat_muldiv(x as i32,f.rdx as i32,f.r8 as i32)as u32 as u64;DIRECT_MULDIV_OK+=1;serial::line("H5K: DIRECT_MULDIV_GUEST_OK");true},
        398..=404=>{match direct_monitor_api(id,x,f.rdx){Ok(v)=>{f.rax=v;DIRECT_MONITOR_OK+=1;serial::write("H5K: DIRECT_MONITOR_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>direct_set_error(e)}true},
        405..=413=>{match direct_token_api(id,f){Ok(v)=>{f.rax=v;DIRECT_TOKEN_OK+=1;serial::write("H5K: DIRECT_TOKEN_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{if id==406{f.rax=x;}direct_set_error(e);serial::write("H5K: DIRECT_TOKEN_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);}}true},
        414..=415=>{let result=direct_trust_request(f.rdx,f.r8);f.rax=result as u64;DIRECT_TRUST_CALLS+=1;if result!=0{DIRECT_TRUST_REFUSALS+=1;}serial::write("H5K: DIRECT_TRUST_GUEST_CALL|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_TRUST_RESULT=",result as u64);true},
        416..=423=>{match direct_gui_resource_api(id,f){Ok(v)=>{f.rax=v;DIRECT_GUI_RESOURCE_OK+=1;serial::write("H5K: DIRECT_GUI_RESOURCE_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{direct_set_error(e);serial::write("H5K: DIRECT_GUI_RESOURCE_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_GUI_RESOURCE_ERROR=",e as u64);}}true},
        424..=431=>{match direct_window_long(id,x,f.rdx as i32,f.r8){Ok(v)=>{f.rax=v;DIRECT_WINDOW_LONG_OK+=1;serial::write("H5K: DIRECT_WINDOW_LONG_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>direct_set_error(e)}true},
        432..=437=>{match direct_window_prop(id,x,f.rdx,f.r8){Ok(v)=>{f.rax=v;DIRECT_WINDOW_PROP_OK+=1;serial::write("H5K: DIRECT_WINDOW_PROP_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_WINDOW_PROP_ERROR=",e as u64);}}true},
        438..=440=>{match direct_subclass_api(id,x,f.rdx,f.r8,f.r9){Ok(v)=>{f.rax=v;DIRECT_SUBCLASS_CALLS+=1;serial::write("H5K: DIRECT_SUBCLASS_GUEST_CALL|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_SUBCLASS_RESULT=",v);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_SUBCLASS_ERROR=",e as u64);}}true},
        441=>{let m=DirectMessage{hwnd:x,id:f.rdx as u32,wparam:f.r8,lparam:f.r9};match direct_subclass_continue(f,m){Ok(())=>{DIRECT_SUBCLASS_CALLS+=1;return;},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_SUBCLASS_CONTINUE_ERROR=",e as u64);serial::metric("H5K: DIRECT_SUBCLASS_CONTINUE_HWND=",m.hwnd);serial::metric("H5K: DIRECT_SUBCLASS_CONTINUE_MESSAGE=",m.id as u64);H5_TRIAL_STATUS=4;return;}}},
        442..=461=>{match direct_menu_api(id,f){Ok(v)=>{f.rax=v;DIRECT_MENU_CALLS+=1;serial::write("H5K: DIRECT_MENU_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_MENU_RESULT=",v);},Err(e)=>{if matches!(id,445..=447|458|459){f.rax=u32::MAX as u64;}direct_set_error(e);serial::metric("H5K: DIRECT_MENU_ERROR=",e as u64);}}true},
        462..=465=>{let r=if id<=463{direct_clip_register(x,id==462)}else{direct_clip_name(x as u32,f.rdx,f.r8 as i32,id==464)};match r{Ok(v)=>{f.rax=v;DIRECT_CLIP_FORMAT_OK+=1;serial::write("H5K: DIRECT_CLIP_FORMAT_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_CLIP_FORMAT_RESULT=",v);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_CLIP_FORMAT_ERROR=",e as u64);}}true},
        466..=473=>{match direct_caret_api(id,x,f.rdx,f.r8,f.r9){Ok(v)=>{f.rax=v;DIRECT_CARET_CALLS+=1;serial::write("H5K: DIRECT_CARET_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_CARET_RESULT=",v);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_CARET_ERROR=",e as u64);}}true},
        474..=479=>{let v=direct_ole_api(id,x,f.rdx);f.rax=v;DIRECT_OLE_CALLS+=1;serial::write("H5K: DIRECT_OLE_GUEST_CALL|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_OLE_RESULT=",v);true},
        480..=486=>{match direct_hierarchy_api(id,x,f.rdx,f.r8){Ok(v)=>{f.rax=v;DIRECT_HIERARCHY_CALLS+=1;serial::write("H5K: DIRECT_HIERARCHY_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_HIERARCHY_RESULT=",v);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_HIERARCHY_ERROR=",e as u64);}}true},
        487..=491=>{match direct_paint_api(id,x,f.rdx,f.r8){Ok(v)=>{f.rax=v;DIRECT_PAINT_CALLS+=1;serial::write("H5K: DIRECT_PAINT_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_PAINT_RESULT=",v);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_PAINT_ERROR=",e as u64);}}true},
        492..=495=>{match direct_spi_api(id,x,f.rdx,f.r8,f.r9){Ok(v)=>{f.rax=v;DIRECT_SPI_CALLS+=1;serial::write("H5K: DIRECT_SPI_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_SPI_ACTION=",x);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_SPI_ERROR=",e as u64);serial::metric("H5K: DIRECT_SPI_ACTION=",x);}}true},
        496..=497=>{let v=direct_drop_api(id,x,f.rdx);f.rax=v;DIRECT_DROP_CALLS+=1;serial::write("H5K: DIRECT_DROP_GUEST_CALL|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_DROP_RESULT=",v);true},
        498=>{DIRECT_THEME_CALLS+=1;serial::line("H5K: DIRECT_THEME_GUEST_CALL|SetWindowTheme");let app=f.rdx;let ids=f.r8;match direct_theme_set(f,x,app,ids){Ok(())=>return,Err(e)=>{f.rax=e;serial::metric("H5K: DIRECT_THEME_ERROR=",e);}}true},
        499..=503=>{f.rax=direct_theme_query(id,x,f.rdx);DIRECT_THEME_CALLS+=1;serial::write("H5K: DIRECT_THEME_GUEST_CALL|");serial::line(DIRECT_NAMES[id]);true},
        504..=507=>{DIRECT_FONT_CALLS+=1;match direct_font_api(id,x,f.rdx){Ok(v)=>{f.rax=v;if id<=505{DIRECT_FONT_CREATED+=1;}serial::write("H5K: DIRECT_FONT_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_FONT_RESULT=",v);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_FONT_ERROR=",e as u64);}}true},
        508..=511=>{match direct_text_api(id,x,f.rdx,f.r8,f.r9){Ok(v)=>{f.rax=v;if id<=509{DIRECT_TEXT_METRICS_OK+=1;}else{DIRECT_TEXT_EXTENTS_OK+=1;}serial::write("H5K: DIRECT_TEXT_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_TEXT_ERROR=",e as u64);}}true},
        512..=515=>{match direct_format_api(id,f){Ok(v)=>{f.rax=v;DIRECT_FORMAT_OK+=1;serial::write("H5K: DIRECT_FORMAT_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_FORMAT_LENGTH=",v);},Err(e)=>{f.rax=u32::MAX as u64;direct_set_error(e);serial::metric("H5K: DIRECT_FORMAT_ERROR=",e as u64);}}true},
        516..=519=>{let result=match(arg(f,40),arg(f,48)){(Some(out),Some(cap))=>direct_calendar_format(id,x,f.rdx as u32,f.r8,f.r9,out,cap as i32),_=>Err(998)};match result{Ok(v)=>{f.rax=v;if id<=517{DIRECT_DATE_FORMAT_OK+=1;}else{DIRECT_TIME_FORMAT_OK+=1;}serial::write("H5K: DIRECT_CALENDAR_FORMAT_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_CALENDAR_FORMAT_LENGTH=",v);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_CALENDAR_FORMAT_ERROR=",e as u64);}}true},
        520|521=>{let result=match arg(f,40){Some(flags)=>direct_font_enum_begin(id,f,flags),None=>Err(998)};match result{Ok(None)=>return,Ok(Some(v))=>{f.rax=v;DIRECT_FONT_ENUM_OK+=1;serial::line("H5K: DIRECT_FONT_ENUM_EMPTY");},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_FONT_ENUM_ERROR=",e as u64);}}true},
        522|523=>{match direct_common_api(id,x){Ok(v)=>{f.rax=v;DIRECT_COMMON_INIT_OK+=1;serial::write("H5K: DIRECT_COMMON_INIT_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_COMMON_MASK=",DIRECT_COMMON_MASK as u64);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_COMMON_INIT_ERROR=",e as u64);}}true},
        524|525=>{f.rax=direct_reg_get(f,id)as u64;true},
        787..=836=>{match direct_full4(id,f){Ok(None)=>return,Ok(Some(v))=>{f.rax=v;serial::write("H5K: DIRECT_FULL4_GUEST_RETURN|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{f.rax=match id{800=>u32::MAX as u64,827=>u32::MAX as u64,_=>0};direct_set_error(e);serial::write("H5K: DIRECT_FULL4_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_FULL4_ERROR=",e as u64);}}true},
        737..=786=>{match direct_full3(id,f){Ok(None)=>return,Ok(Some(v))=>{f.rax=v;serial::write("H5K: DIRECT_FULL3_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{f.rax=match id{766|767|770=>u64::MAX,783=>0x80070000u64|e as u64,779=>u32::MAX as u64,_=>0};direct_set_error(e);serial::write("H5K: DIRECT_FULL3_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_FULL3_ERROR=",e as u64);}}true},
        687..=736=>{
            match direct_full2(id,f){Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_FULL2_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},
                Err(e)=>{f.rax=match id{687|731..=733=>0x80070000u64|e as u64,710=>u32::MAX as u64,735=>0,736=>0x80070000u64|e as u64,_=>0};direct_set_error(e);serial::write("H5K: DIRECT_FULL2_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_FULL2_ERROR=",e as u64);}}true
        },
        652..=686=>{let result=if id<=675{direct_user_bulk(id,f)}else if id<=684{direct_kernel_bulk(id,f)}else{direct_gdi_bulk(id,f)};match result{Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_FULL_IMPORT_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{if id==680{f.rax=x;}direct_set_error(e);serial::write("H5K: DIRECT_FULL_IMPORT_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_FULL_IMPORT_ERROR=",e as u64);}}true},
        636..=651=>{match direct_resource_family_api(id,f){Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_RESOURCE_FAMILY_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_RESOURCE_FAMILY_ERROR=",e as u64);}}true},
        629..=635=>{DIRECT_IMAGE_LIST_CALLS+=1;match direct_image_extended(id,f){Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_IMAGE_EXTENDED_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{if matches!(id,633|634){f.rax=u32::MAX as u64;}direct_set_error(e);serial::write("H5K: DIRECT_IMAGE_EXTENDED_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_IMAGE_EXTENDED_ERROR=",e as u64);}}true},
        526..=533=>{DIRECT_IMAGE_LIST_CALLS+=1;let result=if id==526{match arg(f,40){Some(g)=>direct_image_list(id,x,f.rdx,f.r8,f.r9,g),None=>Err(998)}}else{direct_image_list(id,x,f.rdx,f.r8,f.r9,0)};match result{Ok(v)=>{f.rax=v;if id==526{DIRECT_IMAGE_LIST_CREATED+=1;}if id==528{DIRECT_IMAGE_LIST_ICON_OK+=1;}serial::write("H5K: DIRECT_IMAGE_LIST_GUEST_OK|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_IMAGE_LIST_RESULT=",v);},Err(e)=>{f.rax=if matches!(id,528|532|533){u32::MAX as u64}else{0};direct_set_error(e);serial::metric("H5K: DIRECT_IMAGE_LIST_ERROR=",e as u64);}}true},
        534|535=>{DIRECT_ICON_SCALE_CALLS+=1;let out=if id==534{arg(f,40)}else{Some(f.r9)};let hr=out.map_or(0x80004003,|p|direct_icon_scale_api(id,x,f.rdx,f.r8,f.r9,p));f.rax=hr;if hr==0{DIRECT_ICON_SCALE_OK+=1;}serial::write("H5K: DIRECT_ICON_SCALE_GUEST_CALL|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_ICON_SCALE_RESULT=",hr);true},
        536|537=>{match direct_pos_api(id,f){Ok(None)=>return,Ok(Some(v))=>{f.rax=v;DIRECT_POS_OK+=1;serial::write("H5K: DIRECT_WINDOW_POS_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_WINDOW_POS_ERROR=",e as u64);}}true},
        620..=628=>{let result=if id>=627{direct_accel_translate(id,f)}else{direct_accel_api(id,f).map(Some)};match result{Ok(None)=>return,Ok(Some(v))=>{f.rax=v;serial::write("H5K: DIRECT_ACCEL_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{direct_set_error(e);serial::write("H5K: DIRECT_ACCEL_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_ACCEL_ERROR=",e as u64);}}true},
        605..=619=>{match direct_keyboard_api(id,f){Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_KEYBOARD_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{if matches!(id,613..=616){f.rax=0xffff;}direct_set_error(e);serial::write("H5K: DIRECT_KEYBOARD_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_KEYBOARD_ERROR=",e as u64);}}true},
        602=>{match direct_menu_redraw(f){Ok(())=>return,Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_MENU_REDRAW_ERROR=",e as u64);}}true},
        603|604=>{match direct_menu_default_api(id,f){Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_MENU_DEFAULT_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{if id==603{f.rax=u32::MAX as u64;}direct_set_error(e);}}true},
        596..=601=>{let result=if id<=599{direct_menu_mutate_api(id,f)}else{direct_menu_item_api(id,f)};match result{Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_MENU_MUTATE_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{direct_set_error(e);serial::write("H5K: DIRECT_MENU_MUTATE_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_MENU_MUTATE_ERROR=",e as u64);serial::metric("H5K: DIRECT_MENU_MUTATE_KEY=",f.rdx);serial::metric("H5K: DIRECT_MENU_MUTATE_FLAGS=",f.r8);}}true},
        591..=595=>{match direct_menu_item_api(id,f){Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_MENU_ITEM_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{direct_set_error(e);serial::write("H5K: DIRECT_MENU_ITEM_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_MENU_ITEM_ERROR=",e as u64);}}true},
        588..=590=>{match direct_rectangle_api(id,f){Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_RECTANGLE_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{direct_set_error(e);serial::write("H5K: DIRECT_RECTANGLE_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_RECTANGLE_ERROR=",e as u64);}}true},
        577..=587=>{
            // Preserve the incoming RCX and remaining Win64 arguments;
            // direct_dispatch has cleared RAX, which is not an argument.
            match direct_bitmap_api(id,f){
                Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_BITMAP_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},
                Err(e)=>{if matches!(id,579|580){f.rax=u32::MAX as u64;}direct_set_error(e);serial::write("H5K: DIRECT_BITMAP_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_BITMAP_ERROR=",e as u64);}
            }true
        },
        567|568|570=>{
            let result=if id==570{direct_hook_remove(x)}else{direct_hook_register(x as i32,f.rdx,f.r8,f.r9 as u32)};
            match result{Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_HOOK_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{direct_set_error(e);serial::metric("H5K: DIRECT_HOOK_ERROR=",e as u64);}}
            true
        },
        569=>{match direct_hook_next(f){Ok(None)=>return,Ok(Some(v))=>f.rax=v,Err(e)=>direct_set_error(e)}true},
        571..=576=>{
            let result=match id{
                571=>match(arg(f,40),phys(x,16,true)){(Some(bottom),Some(p))=>{direct_paint_write_rect(p,[f.rdx as i32,f.r8 as i32,f.r9 as i32,bottom as i32]);Ok(1)},_=>Err(998u32)},
                572=>direct_rect_read(f.rdx).and_then(|r|{let p=phys(x,16,true).ok_or(998u32)?;direct_paint_write_rect(p,r);Ok(1)}),
                573=>direct_rect_read(f.rdx).and_then(|a|direct_rect_read(f.r8).and_then(|b|{let r=if direct_rect_nonempty(a)&&direct_rect_nonempty(b){direct_rect_union(a,b)}else if direct_rect_nonempty(a){a}else if direct_rect_nonempty(b){b}else{[0;4]};let p=phys(x,16,true).ok_or(998u32)?;direct_paint_write_rect(p,r);Ok(direct_rect_nonempty(r)as u64)})),
                574=>direct_rect_read(x).map(|r|(!direct_rect_nonempty(r))as u64),
                575=>{let d=&*ptr::addr_of!(DIRECT_DESKTOP);if x!=0{d.relative(x,5).ok_or(1400u32)}else{Ok((0..crate::winwindow::WINDOW_LIMIT).filter_map(|i|d.handle_at(i)).filter(|h|d.child_parent(*h)==Some(0)).max_by_key(|h|d.z_index(*h).unwrap_or(0)).unwrap_or(0))}},
                _=>direct_caption_message(x,0x0e,0,0,false)
            };
            match result{Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_WINDOW_HELPER_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>direct_set_error(e)}true
        },
        557|558|566=>{
            let m=match id{557=>DirectMessage{hwnd:x,id:0x0e,wparam:0,lparam:0},558=>DirectMessage{hwnd:x,id:0x0d,wparam:f.r8,lparam:f.rdx},_=>DirectMessage{hwnd:x,id:0x0c,wparam:0,lparam:f.rdx}};
            match direct_message_callback(f,m,id){Ok(())=>return,Err(e)=>{direct_set_error(e);f.rax=0;}}true
        },
        549..=556|559..=565=>{
            match direct_window_family(id,x,f.rdx,f.r8,f.r9){
                Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_WINDOW_FAMILY_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},
                Err(e)=>{direct_set_error(e);serial::write("H5K: DIRECT_WINDOW_FAMILY_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_WINDOW_FAMILY_ERROR=",e as u64);}
            }true
        },
        547|548=>{let param=arg(f,40);let (module,template,parent,proc)=(x,f.rdx,f.r8,f.r9);
            match param.ok_or(998u32).and_then(|v|direct_dialog_begin(f,id,module,template,parent,proc,v)){
                Ok(())=>return,Err(e)=>{f.rax=0;direct_set_error(e);serial::metric("H5K: DIRECT_DIALOG_CREATE_ERROR=",e as u64);H5_TRIAL_STATUS=4;return;}
            }},
        540..=546=>{match direct_pe_resource_api(id,x,f.rdx,f.r8,f.r9){
            Ok(v)=>{f.rax=v;serial::write("H5K: DIRECT_PE_RESOURCE_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},
            Err(e)=>{direct_set_error(e);serial::write("H5K: DIRECT_PE_RESOURCE_GUEST_ERROR|");serial::line(DIRECT_NAMES[id]);serial::metric("H5K: DIRECT_PE_RESOURCE_ERROR=",e as u64);}
        }true},
        538|539=>{let result=match(arg(f,40),arg(f,48),arg(f,56)){(Some(fit),Some(dx),Some(size))=>direct_text_extent_ex(id,x,f.rdx,f.r8 as i32,f.r9 as i32,fit,dx,size),_=>Err(998)};
            match result{Ok(v)=>{f.rax=v;DIRECT_TEXT_EXTENTS_OK+=1;serial::write("H5K: DIRECT_TEXT_EXTENT_EX_GUEST_OK|");serial::line(DIRECT_NAMES[id]);},Err(e)=>{f.rax=0;direct_set_error(e);serial::metric("H5K: DIRECT_TEXT_EXTENT_EX_ERROR=",e as u64);}}true},
        _=>false
    };
    if !good{serial::write("H5K: CHROME64_API_REJECTED|");serial::line(DIRECT_NAMES[id]);H5_TRIAL_STATUS=4;return;}
    DIRECT_API_CALLS+=1;
    if DIRECT_API_CALLS<=4096{serial::write("H5K: CHROME64_API_COMPLETED|");serial::write(match id{53=>"bcryptprimitives.dll|",172..=193|248..=259|405..=413|524..=525=>"ADVAPI32.dll|",194..=204=>"ntdll.dll|",207..=210=>"WINMM.dll|",226..=234=>"VERSION.dll|",268..=273=>"GDI32.dll|",278..=288=>"SHLWAPI.dll|",296..=301|320..=341|370..=371=>"USER32.dll|",302..=311|504..=511|520..=521|538..=539|577..=587|685..=686=>"GDI32.dll|",347..=355|358=>"SHELL32.dll|",356..=357|474..=479|496..=497=>"OLE32.dll|",382..=389=>"bcrypt.dll|",390..=393=>"dwmapi.dll|",394..=396=>"SHLWAPI.dll|",398..=404|416..=437|442..=473|480..=495|512..=515|536..=537|547..=576|588..=628|636..=675=>"USER32.dll|",414..=415=>"WINTRUST.dll|",438..=441|522..=523|526..=535|629..=635=>"COMCTL32.dll|",498..=503|687=>"UxTheme.dll|",688..=706=>"USER32.dll|",707..=727=>"GDI32.dll|",734..=736=>"SHLWAPI.dll|",737..=760=>"USER32.dll|",777..=782=>"GDI32.dll|",783..=784=>"OLE32.dll|",785=>"ADVAPI32.dll|",786|814..=821=>"COMCTL32.dll|",787..=798=>"UxTheme.dll|",799..=807=>"IMM32.dll|",808..=813=>"ADVAPI32.dll|",822..=824=>"SHELL32.dll|",825=>"MSIMG32.dll|",826=>"dbghelp.dll|",834..=836=>"USER32.dll|",_=>"KERNEL32.dll|"});serial::line(DIRECT_NAMES[id]);}
    if NATIVE_EDITOR_ACTIVE&&H5_TRIAL_STATUS==0{let force=(id==290&&f.rax!=0||id==293&&f.rax==1)&&direct_thread_safe_switch();direct_thread_schedule(f,force); }
}
// Initialize the genuine static TLS template in the isolated single-thread
// address space. Validate all callback addresses against guest RX pages.
unsafe fn direct_static_tls(plan:&crate::pe64_pages::Plan)->Result<alloc::vec::Vec<u64>,&'static str>{
    direct_static_tls_at(plan,DIRECT_BASE,0)
}
unsafe fn direct_static_tls_at(plan:&crate::pe64_pages::Plan,base:u64,slot:u32)->Result<alloc::vec::Vec<u64>,&'static str>{
    if slot>2{return Err("Direct TLS slot");}
    let (rva,size)=plan.dirs[9];
    let vector=AUX+0x40000;let block=AUX+0x41000+slot as u64*4096;
    let block_cap=if slot==2{65536}else{4096};
    let vecp=phys(vector,4096,true).ok_or("Direct TLS vector")?;
    let blockp=phys(block,block_cap,true).ok_or("Direct TLS block")?;
    if slot==0{ptr::write_bytes(vecp,0,4096);}ptr::write_bytes(blockp,0,block_cap);
    if !write64(ENV+0x58,vector){return Err("Direct TLS TEB");}
    if size==0{return Ok(alloc::vec::Vec::new());}
    if size!=40{return Err("Direct TLS directory size");}
    let p=phys(base+rva as u64,40,false).ok_or("Direct TLS directory read")?;
    let start=ptr::read_unaligned(p.cast::<u64>());let end=ptr::read_unaligned(p.add(8).cast::<u64>());
    let index=ptr::read_unaligned(p.add(16).cast::<u64>());let callbacks=ptr::read_unaligned(p.add(24).cast::<u64>());
    let zero=ptr::read_unaligned(p.add(32).cast::<u32>())as u64;
    let n=end.checked_sub(start).ok_or("Direct TLS template geometry")?;
    let image_end=base+plan.size as u64;
    if start<base||end>image_end||index<base||index.checked_add(4).is_none_or(|v|v>image_end)||n.checked_add(zero).is_none_or(|v|v>block_cap as u64){return Err("Direct TLS image span");}
    if n!=0{let src=phys(start,n as usize,false).ok_or("Direct TLS template access")?;ptr::copy_nonoverlapping(src,blockp,n as usize);}
    if !write32(index,slot)||!write64(vector+slot as u64*8,block){return Err("Direct TLS index/vector write");}
    let mut list=alloc::vec::Vec::new();
    if callbacks!=0{
        for i in 0..64u64{
            let at=callbacks.checked_add(i*8).ok_or("Direct TLS callback offset")?;
            if at<base||at.checked_add(8).is_none_or(|v|v>image_end){return Err("Direct TLS callback range");}
            let ptr=phys(at,8,false).ok_or("Direct TLS callback access")?;
            let target=ptr::read_unaligned(ptr.cast::<u64>());
            if target==0{break;}
            if target<base||target>=image_end||!direct_callback_valid(target)||i==63{return Err("Direct TLS callback target/limit");}
            list.push(target);
        }
    }
    serial::metric("H5K: CHROME64_STATIC_TLS_BYTES=",n+zero);
    serial::metric("H5K: CHROME64_STATIC_TLS_CALLBACKS=",list.len()as u64);
    serial::line("H5K: CHROME64_STATIC_TLS_TEMPLATE_OK");Ok(list)
}
unsafe fn direct_attach_call(target:u64)->u64{direct_attach_at(DIRECT_BASE,target)}
unsafe fn direct_attach_at(base:u64,target:u64)->u64{
    // Windows x64 process attach: (image base, DLL_PROCESS_ATTACH, NULL).
    // Execute from a guest RX trampoline, not from kernel mode.
    let mut code=alloc::vec![0x48u8,0xb9];code.extend_from_slice(&base.to_le_bytes());
    code.extend_from_slice(&[0xba,1,0,0,0,0x45,0x31,0xc0,0x48,0xb8]);
    code.extend_from_slice(&target.to_le_bytes());
    code.extend_from_slice(&[0x48,0x83,0xec,0x28,0xff,0xd0,0x48,0x83,0xc4,0x28,0xc3]);
    ptr::copy_nonoverlapping(code.as_ptr(),ptr::addr_of_mut!(DATA.0).cast::<u8>().add(0x3700),code.len());
    H5_TRIAL_RIP=0;H5_TRIAL_FAULT=0;EXIT=0;DIRECT_ATTACH_ACTIVE=true;
    let status=enter(AUX+0x3700,100);
    DIRECT_ATTACH_ACTIVE=false;status
}
unsafe fn direct_native_fault(raw:*mut u8,size:u32,rip:u64,fault:u64){
    serial::metric("H5K: CHROME64_NATIVE_FAULT_RVA=",rip-DIRECT_BASE);
    serial::metric("H5K: CHROME64_NATIVE_FAULT_ADDRESS=",fault);
    if rip>=DIRECT_BASE&&rip-DIRECT_BASE+16<=size as u64{
        let p=raw.add((rip-DIRECT_BASE)as usize);
        serial::metric("H5K: CHROME64_NATIVE_FAULT_BYTES_LO=",ptr::read_unaligned(p.cast::<u64>()));
        serial::metric("H5K: CHROME64_NATIVE_FAULT_BYTES_HI=",ptr::read_unaligned(p.add(8).cast::<u64>()));
    }
}
// Reuse the proven direct CPL3 aperture for an isolated companion attach
// attempt before the separate launcher probe. No live DLL handle is advertised.
unsafe fn direct_elf_stage()->Result<(),&'static str>{
    let (source,n)=DIRECT_ELF_SOURCE;
    if source.is_null(){return if n==0{Ok(())}else{Err("Direct companion source")};}
    if n!=2895512{return Err("Direct companion source length");}
    let file=core::slice::from_raw_parts(source,n);
    if crate::update_sha::digest(file)!=DIRECT_ELF_PIN{return Err("Direct companion digest");}
    let read=|off:u64,out:&mut[u8]|->Result<(),&'static str>{
        let p=usize::try_from(off).map_err(|_|"Direct companion offset")?;
        let end=p.checked_add(out.len()).ok_or("Direct companion overflow")?;
        out.copy_from_slice(file.get(p..end).ok_or("Direct companion read")?);Ok(())
    };
    let plan=crate::pe64_pages::Plan::open(n as u64,read)?;
    if !plan.dll||plan.size!=3137536{return Err("Direct companion geometry");}
    let base=DIRECT_BASE;
    let mut names:alloc::vec::Vec<(alloc::string::String,alloc::string::String)>=alloc::vec::Vec::new();
    let mut slots=alloc::vec::Vec::new();let mut count=0usize;let mut bound=0usize;let mut invalid=false;
    let mut add=|dll:&str,s:imports::Symbol<'_>,rva:u32|{
        if rva%8!=0||!plan.sections.iter().any(|sec|sec.flags&0x40000000!=0&&sec.flags&0x20000000==0&&rva>=sec.rva&&rva.checked_add(8).is_some_and(|e|e<=sec.rva+sec.raw)){invalid=true;return;}
        let name=match s{imports::Symbol::Name(v)=>alloc::string::String::from(v),imports::Symbol::Ordinal(v)=>alloc::format!("#{}",v)};
        let id=direct_api(dll,&name);
        names.push((alloc::string::String::from(dll),name));
        let value=if let Some(id)=id{bound+=1;DIRECT_STUB+id as u64*16}else{DIRECT_TRAPS+(512+count as u64)*16};
        slots.push(crate::pe64_pages::Patch{rva,value});count+=1;
    };
    let normal=imports::inspect_slots(file,&mut add)?.functions;
    let delayed=imports::delay_slots(file,&mut add)?;
    if invalid||count!=247||normal+delayed!=247{return Err("Direct companion import geometry");}
    slots.sort_unstable_by_key(|p|p.rva);
    let mut reloc=plan.relocations(base,read)?;
    let nr=reloc.len();
    reloc.retain(|p|slots.binary_search_by_key(&p.rva,|s|s.rva).is_err());
    let patches=plan.merge_patches(reloc,&slots)?;
    let layout=alloc::alloc::Layout::from_size_align(plan.size as usize,4096).map_err(|_|"Direct companion layout")?;
    let raw=alloc::alloc::alloc_zeroed(layout);if raw.is_null(){return Err("Direct companion backing");}
    let result=(||->Result<(),&'static str>{
        if raw as u64+plan.size as u64>1<<32{return Err("Direct companion physical range");}
        reset();direct_vm_reset();direct_loader_reset();
        ptr::write_bytes(ptr::addr_of_mut!(HEAP_DATA.0).cast::<u8>(),0,HEAP_BYTES);
        ptr::write_bytes(ptr::addr_of_mut!(DIRECT_PT).cast::<u64>(),0,1536);
        let mut mapped=0u64;
        for rva in (0..plan.size).step_by(4096){
            if plan.access(rva).is_err(){continue;}
            if !cpu::writable_identity(raw as u64+rva as u64){return Err("Direct companion page backing");}
            let page=&mut *raw.add(rva as usize).cast::<[u8;4096]>();
            let access=plan.relocated_page(rva,page,&patches,read)?;
            let flags=match access{crate::pe64_pages::Access::Read=>5|NX,crate::pe64_pages::Access::ReadWrite=>7|NX,crate::pe64_pages::Access::ReadExecute=>5};
            ptr::addr_of_mut!(DIRECT_PT).cast::<u64>().add(rva as usize/4096).write((raw as u64+rva as u64)|flags);
            mapped+=1;
        }
        for p in &slots{if ptr::read_unaligned(raw.add(p.rva as usize).cast::<u64>())!=p.value{return Err("Direct companion IAT verification");}}
        for name in ["GetInstallDetailsPayload","IsBrowserProcess","IsExtensionPointDisableSet","SignalChromeElf","SignalInitializeCrashReporting"]{
            let rva=plan.resolve_export(crate::pe64_pages::ExportSymbol::Name(name),read)?;
            if plan.access(rva&!4095)?!=crate::pe64_pages::Access::ReadExecute{return Err("Direct companion export permissions");}
            serial::write("H5K: CHROME64_ELF_EXPORT|");serial::line(name);
        }
        // Record the real TLS directory as a dependency, not as completed
        // initialization. The loader cannot advertise an attached module yet.
        let (tls,tls_size)=plan.dirs[9];
        if tls_size!=40||tls.checked_add(tls_size).is_none_or(|e|e>plan.size){return Err("Direct companion TLS directory");}
        let dir=raw.add(tls as usize);
        let start=ptr::read_unaligned(dir.cast::<u64>());let end=ptr::read_unaligned(dir.add(8).cast::<u64>());
        let index=ptr::read_unaligned(dir.add(16).cast::<u64>());let callbacks=ptr::read_unaligned(dir.add(24).cast::<u64>());
        let image_end=base+plan.size as u64;
        if start<base||end<start||end>image_end||index<base||index.checked_add(4).is_none_or(|e|e>image_end)||callbacks!=0&&(callbacks<base||callbacks.checked_add(8).is_none_or(|e|e>image_end)){return Err("Direct companion TLS pointers");}
        serial::metric("H5K: CHROME64_ELF_TLS_TEMPLATE_BYTES=",end-start);
        serial::metric("H5K: CHROME64_ELF_TLS_CALLBACK_ARRAY=",callbacks);
        serial::metric("H5K: CHROME64_ELF_ENTRY_RVA=",plan.entry as u64);
        serial::metric("H5K: CHROME64_ELF_STAGED_PAGES=",mapped);
        serial::metric("H5K: CHROME64_ELF_RELOCATIONS=",nr as u64);
        serial::metric("H5K: CHROME64_ELF_BOUND_IMPORTS=",bound as u64);
        serial::metric("H5K: CHROME64_ELF_TRAPPED_IMPORTS=",(count-bound)as u64);
        serial::line("H5K: CHROME64_ELF_NATIVE_STAGE_OK");
        let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();
        ptr::write_unaligned(d.add(0x1210).cast::<u64>(),base);
        ptr::write_unaligned(d.add(0x1230).cast::<u64>(),DIRECT_HEAP_HANDLE);
        direct_make_stubs(d);
        DIRECT_BACKING=(raw,plan.size as usize);DIRECT_ACTIVE=true;DIRECT_COMPANION_PROBE=true;
        DIRECT_API_CALLS=0;DIRECT_TIME_CALLS=0;DIRECT_LOCK_INITS=0;DIRECT_LOCK_PEAK=0;DIRECT_PROTECT_OK=0;
        let callbacks=direct_static_tls(&plan)?;
        let mut completed=0u64;let mut status=1u64;let mut phase="TLS";
        serial::line("H5K: CHROME64_ELF_ATTACH_ATTEMPT_BEGIN");
        for target in callbacks{
            serial::metric("H5K: CHROME64_ELF_TLS_CALLBACK_RVA=",target-base);
            status=direct_attach_call(target);
            if status!=1{break;}
            completed+=1;
        }
        if status==1{
            phase="DllMain";
            serial::line("H5K: CHROME64_ELF_DLLMAIN_ATTEMPT");
            status=direct_attach_call(base+plan.entry as u64);
            if status==1&&EXIT!=0{serial::line("H5K: CHROME64_ELF_DLLMAIN_RETURNED_TRUE");}
            else if status==1{serial::line("H5K: CHROME64_ELF_DLLMAIN_RETURNED_FALSE");}
        }
        serial::write("H5K: CHROME64_ELF_STOP_PHASE|");serial::line(phase);
        serial::metric("H5K: CHROME64_ELF_TLS_CALLBACKS_COMPLETED=",completed);
        serial::metric("H5K: CHROME64_ELF_ATTACH_STATUS=",status);
        serial::metric("H5K: CHROME64_ELF_ATTACH_APIS=",DIRECT_API_CALLS);
        serial::metric("H5K: CHROME64_ELF_SRW_ACQUIRES=",DIRECT_SRW_ACQUIRES);
        serial::metric("H5K: CHROME64_ELF_HIGH_RESERVES=",DIRECT_HIGH_RESERVES);
        serial::metric("H5K: CHROME64_ELF_HIGH_COMMITS=",DIRECT_HIGH_COMMITS);
        serial::metric("H5K: CHROME64_ELF_ALLOC_MAX_REQUEST=",DIRECT_VM_MAX_REQUEST);
        serial::metric("H5K: CHROME64_ELF_ALLOC_FAILURES=",DIRECT_VM_FAILURES);
        serial::metric("H5K: CHROME64_ELF_STD_VALID=",DIRECT_STD_VALID);
        serial::metric("H5K: CHROME64_ELF_CP_OK=",DIRECT_CP_OK);
        serial::metric("H5K: CHROME64_ELF_SLIST_OK=",DIRECT_SLIST_OK);
        serial::metric("H5K: CHROME64_ELF_USER_PATH_OK=",DIRECT_USER_PATH_OK);
        serial::metric("H5K: CHROME64_ELF_REG_CALLS=",DIRECT_REG_CALLS);
        let rip=H5_TRIAL_RIP;let fault=H5_TRIAL_FAULT;
        let trap_start=DIRECT_TRAPS+512*16;
        let trap=status==2&&rip==fault&&rip>=trap_start&&rip<trap_start+names.len()as u64*16&&(rip-trap_start)%16==0;
        let native=status==2&&rip>=base&&rip<base+plan.size as u64;
        if trap{let (dll,name)=&names[((rip-trap_start)/16)as usize];serial::write("H5K: CHROME64_ELF_FIRST_IMPORT|");serial::write(dll);serial::write("|");serial::line(name);}
        else if native{direct_native_fault(raw,plan.size,rip,fault);}
        let pd=ptr::addr_of!(platform::USER_PD.0).cast::<u64>();
        if !(0..3).all(|i|pd.add(DIRECT_PD+i).read()==0)||!(status==1||trap||native)||DIRECT_SRW_ACQUIRES==0||DIRECT_STD_VALID==0||DIRECT_CP_OK==0||DIRECT_SLIST_OK==0||DIRECT_USER_PATH_OK==0{return Err("Direct companion attach containment/registry progression");}
        serial::line("H5K: CHROME64_ELF_ATTACH_ATTEMPT_CONTAINED");Ok(())
    })();
    DIRECT_ACTIVE=false;DIRECT_COMPANION_PROBE=false;DIRECT_ATTACH_ACTIVE=false;DIRECT_BACKING=(ptr::null_mut(),0);
    ptr::write_bytes(ptr::addr_of_mut!(DIRECT_PT).cast::<u64>(),0,1536);
    ptr::write_bytes(raw,0,plan.size as usize);alloc::alloc::dealloc(raw,layout);
    direct_vm_reset();direct_loader_reset();ptr::write_bytes(ptr::addr_of_mut!(HEAP_DATA.0).cast::<u8>(),0,HEAP_BYTES);reset();
    result
}
// Genuine pinned launcher startup diagnostic. No DLL initialization, TLS,
// scheduler, or full process environment. Trap every unresolved import.
// Independent two-image process attempt after the isolated regression
// probes. No publication of a live DLL export until DllMain returns TRUE.
// Full-backed, high-memory diagnostic only. The original core stays in
// firmware-reserved read-only source pages and is never published. Stage
// a relocated image with checked W^X permissions and exact IAT binding.
// Preinitialise the verified engine before the genuine launcher entry.
// Keep it mapped across the launch attempt. No claim of demand loading,
// arbitrary DLL search, detach or complete process-loader semantics.
unsafe fn direct_core_probe(elf:&crate::pe64_pages::Plan,elf_file:&[u8],launch:impl FnOnce()->u64)->Result<(u64,bool),&'static str>{
    let (src,n)=DIRECT_CORE_SOURCE;
    if src.is_null(){return if n==0{Ok((launch(),false))}else{Err("Core source invalid")};}
    if n!=319090328||!DIRECT_SHARED_ATTACHED||!DIRECT_ACTIVE||!DIRECT_SHARED_ACTIVE{return Err("Core source/shared prerequisite");}
    let file=core::slice::from_raw_parts(src,n);
    let pin:[u8;32]=[0x84,0x7c,0xb3,0x6f,0xb8,0x76,0xde,0x2a,0x49,0xd9,0x0b,0xb6,0x15,0x33,0xee,0xc0,0xd2,0xb9,0x8e,0x9f,0x2d,0xb8,0x2f,0x92,0x2a,0x65,0x5a,0x6d,0x37,0x00,0x35,0xf8];
    if crate::update_sha::digest(file)!=pin{return Err("Core source digest");}
    let read=|off:u64,out:&mut[u8]|->Result<(),&'static str>{
        let p=usize::try_from(off).map_err(|_|"Core read offset")?;
        let end=p.checked_add(out.len()).ok_or("Core read overflow")?;
        out.copy_from_slice(file.get(p..end).ok_or("Core read bounds")?);Ok(())
    };
    let read_elf=|off:u64,out:&mut[u8]|->Result<(),&'static str>{
        let p=usize::try_from(off).map_err(|_|"Core companion offset")?;
        let end=p.checked_add(out.len()).ok_or("Core companion overflow")?;
        out.copy_from_slice(elf_file.get(p..end).ok_or("Core companion read")?);Ok(())
    };
    let plan=crate::pe64_pages::Plan::open(n as u64,read)?;
    if !plan.dll||plan.size as usize!=DIRECT_CORE_SIZE||plan.entry!=100652064{return Err("Core image geometry");}
    let mut names:alloc::vec::Vec<(alloc::string::String,alloc::string::String)>=alloc::vec::Vec::new();
    let mut slots=alloc::vec::Vec::new();let mut invalid=false;let mut bound=0u64;let mut local=0u64;
    let mut add=|dll:&str,s:imports::Symbol<'_>,rva:u32|{
        if rva%8!=0||!plan.sections.iter().any(|sec|sec.flags&0x40000000!=0&&sec.flags&0x20000000==0&&rva>=sec.rva&&rva.checked_add(8).is_some_and(|e|e<=sec.rva+sec.raw)){invalid=true;return;}
        let name=match s{imports::Symbol::Name(v)=>alloc::string::String::from(v),imports::Symbol::Ordinal(v)=>alloc::format!("#{}",v)};
        let at=names.len();
        let value=if dll.eq_ignore_ascii_case("chrome_elf.dll"){
            let symbol=match s{imports::Symbol::Name(v)=>crate::pe64_pages::ExportSymbol::Name(v),imports::Symbol::Ordinal(v)=>crate::pe64_pages::ExportSymbol::Ordinal(v as u32)};
            match elf.resolve_export(symbol,read_elf){
                Ok(r) if direct_callback_valid(DIRECT_SHARED_BASE+r as u64)=>{local+=1;DIRECT_SHARED_BASE+r as u64},
                _=>{invalid=true;return;}
            }
        }else if let Some(id)=direct_api(dll,&name){bound+=1;DIRECT_STUB+id as u64*16}
        else{DIRECT_TRAPS+(1024+at as u64)*16};
        names.push((alloc::string::String::from(dll),name));slots.push(crate::pe64_pages::Patch{rva,value});
    };
    let normal=imports::inspect_slots(file,&mut add)?.functions;
    let delayed=imports::delay_slots(file,&mut add)?;
    if invalid||normal+delayed!=1318||names.len()!=1318||local!=17{return Err("Core import geometry");}
    slots.sort_unstable_by_key(|p|p.rva);
    let mut rel=plan.relocations(DIRECT_CORE_BASE,read)?;
    let reloc_count=rel.len();
    rel.retain(|p|slots.binary_search_by_key(&p.rva,|s|s.rva).is_err());
    let patches=plan.merge_patches(rel,&slots)?;
    let layout=alloc::alloc::Layout::from_size_align(plan.size as usize,4096).map_err(|_|"Core layout")?;
    let raw=alloc::alloc::alloc_zeroed(layout);
    if raw.is_null(){return Err("Core full-backed allocation");}
    let result=(||->Result<(u64,bool),&'static str>{
        if raw as u64+plan.size as u64>1<<32{return Err("Core backing physical range");}
        ptr::write_bytes(ptr::addr_of_mut!(DIRECT_CORE_PT).cast::<u64>(),0,DIRECT_CORE_PDS*512);
        let mut mapped=0u64;
        for rva in (0..plan.size).step_by(4096){
            if plan.access(rva).is_err(){continue;}
            let p=raw.add(rva as usize);
            if !cpu::writable_identity(p as u64){return Err("Core physical page");}
            let access=plan.relocated_page(rva,&mut *p.cast::<[u8;4096]>(),&patches,read)?;
            let flags=match access{crate::pe64_pages::Access::Read=>5|NX,crate::pe64_pages::Access::ReadWrite=>7|NX,crate::pe64_pages::Access::ReadExecute=>5};
            ptr::addr_of_mut!(DIRECT_CORE_PT).cast::<u64>().add(rva as usize/4096).write(p as u64|flags);mapped+=1;
        }
        for p in &slots{if ptr::read_unaligned(raw.add(p.rva as usize).cast::<u64>())!=p.value{return Err("Core IAT verification");}}
        serial::metric("H5K: CHROME64_CORE_MAPPED_PAGES=",mapped);
        serial::metric("H5K: CHROME64_CORE_RELOCATIONS=",reloc_count as u64);
        serial::metric("H5K: CHROME64_CORE_BOUND_IMPORTS=",bound);
        serial::metric("H5K: CHROME64_CORE_LOCAL_IAT_BOUND=",local);
        serial::metric("H5K: CHROME64_CORE_TRAPPED_IMPORTS=",names.len()as u64-bound-local);
        serial::line("H5K: CHROME64_CORE_NATIVE_STAGE_OK");
        DIRECT_CORE_BACKING=(raw,plan.size as usize);DIRECT_CORE_ACTIVE=true;
        let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();
        // Actual CPL3 reads of all three genuine PE signatures in one root.
        let mut code=alloc::vec![0x48u8,0xb8];code.extend_from_slice(&DIRECT_BASE.to_le_bytes());
        code.extend_from_slice(&[0x0f,0xb7,0x08,0x48,0xb8]);code.extend_from_slice(&DIRECT_SHARED_BASE.to_le_bytes());
        code.extend_from_slice(&[0x0f,0xb7,0x10,0x01,0xd1,0x48,0xb8]);code.extend_from_slice(&DIRECT_CORE_BASE.to_le_bytes());
        code.extend_from_slice(&[0x0f,0xb7,0x00,0x01,0xc8,0xc3]);
        ptr::copy_nonoverlapping(code.as_ptr(),d.add(0x3700),code.len());
        let root=cpu::cr3();DIRECT_ATTACH_ACTIVE=true;EXIT=0;let test=enter(AUX+0x3700,100);DIRECT_ATTACH_ACTIVE=false;
        if test!=1||EXIT!=0x5a4d*3||cpu::cr3()!=root{return Err("Core triple-image CPL3 read");}
        serial::line("H5K: CHROME64_CORE_CPL3_THREE_IMAGES_OK");
        let callbacks=direct_static_tls_at(&plan,DIRECT_CORE_BASE,2)?;
        let vec=AUX+0x40000;
        if !phys(vec,24,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==AUX+0x41000&&ptr::read_unaligned(p.add(8).cast::<u64>())==AUX+0x42000&&ptr::read_unaligned(p.add(16).cast::<u64>())==AUX+0x43000){return Err("Core TLS vector");}
        serial::line("H5K: CHROME64_CORE_TLS_SLOT_OK");
        let before=DIRECT_API_CALLS;let mut completed=0u64;let mut status=1u64;let mut phase="TLS";
        serial::line("H5K: CHROME64_CORE_CONTROLLED_ATTACH_ATTEMPT");
        for target in callbacks{
            serial::metric("H5K: CHROME64_CORE_TLS_CALLBACK_RVA=",target-DIRECT_CORE_BASE);
            status=direct_attach_at(DIRECT_CORE_BASE,target);
            if status!=1{break;}completed+=1;
        }
        if status==1{
            phase="DllMain";
            serial::line("H5K: CHROME64_CORE_DLLMAIN_ATTEMPT");
            status=direct_attach_at(DIRECT_CORE_BASE,DIRECT_CORE_BASE+plan.entry as u64);
            if status==1&&EXIT!=0{serial::line("H5K: CHROME64_CORE_DLLMAIN_RETURNED_TRUE");}
            else if status==1{serial::line("H5K: CHROME64_CORE_DLLMAIN_RETURNED_FALSE");}
        }
        serial::write("H5K: CHROME64_CORE_STOP_PHASE|");serial::line(phase);
        serial::metric("H5K: CHROME64_CORE_STATUS=",status);
        serial::metric("H5K: CHROME64_CORE_TLS_COMPLETED=",completed);
        serial::metric("H5K: CHROME64_CORE_API_COMPLETIONS=",DIRECT_API_CALLS.saturating_sub(before));
        let rip=H5_TRIAL_RIP;let fault=H5_TRIAL_FAULT;
        let trap_start=DIRECT_TRAPS+1024*16;
        let trap=status==2&&rip==fault&&rip>=trap_start&&rip<trap_start+names.len()as u64*16&&(rip-trap_start)%16==0;
        let native=status==2&&((rip>=DIRECT_CORE_BASE&&rip<DIRECT_CORE_BASE+plan.size as u64)||(rip>=DIRECT_SHARED_BASE&&rip<DIRECT_SHARED_BASE+elf.size as u64));
        if trap{let (dll,name)=&names[((rip-trap_start)/16)as usize];serial::write("H5K: CHROME64_CORE_FIRST_IMPORT|");serial::write(dll);serial::write("|");serial::line(name);}
        else if native{
            serial::metric("H5K: CHROME64_CORE_NATIVE_RIP=",rip);serial::metric("H5K: CHROME64_CORE_NATIVE_FAULT=",fault);
            if rip>=DIRECT_CORE_BASE&&rip-DIRECT_CORE_BASE+16<=plan.size as u64{let p=raw.add((rip-DIRECT_CORE_BASE)as usize);serial::metric("H5K: CHROME64_CORE_FAULT_BYTES_LO=",ptr::read_unaligned(p.cast::<u64>()));serial::metric("H5K: CHROME64_CORE_FAULT_BYTES_HI=",ptr::read_unaligned(p.add(8).cast::<u64>()));}
        }
        let pd=ptr::addr_of!(platform::USER_PD.0).cast::<u64>();
        if cpu::cr3()!=root||!(0..DIRECT_CORE_PDS).all(|i|pd.add(DIRECT_CORE_PD+i).read()==0)||!(0..3).all(|i|pd.add(DIRECT_PD+i).read()==0)||!(0..2).all(|i|pd.add(DIRECT_SHARED_PD+i).read()==0){return Err("Core mapping restoration");}
        if !(status==1||trap||native){return Err("Core attach containment");}
        serial::line("H5K: CHROME64_CORE_ATTEMPT_CONTAINED");
        if status!=1||EXIT==0||phase!="DllMain"{return Err("Core attach must return true before launcher");}
        DIRECT_CORE_ATTACHED=true;DIRECT_CORE_REFS=1;
        let main=plan.resolve_export(crate::pe64_pages::ExportSymbol::Name("ChromeMain"),read)?;
        if !direct_callback_valid(DIRECT_CORE_BASE+main as u64){return Err("Core ChromeMain export RX");}
        serial::metric("H5K: CHROME64_CORE_CHROMEMAIN_PREFLIGHT_RVA=",main as u64);
        // Actual Windows LoadLibrary and GetProcAddress calls from the
        // launcher can now see the real, successfully attached module.
        DIRECT_CORE_LOADS=0;DIRECT_CORE_MAIN_RESOLVED=0;DIRECT_CORE_LAUNCH_CALLS=0;
        DIRECT_CORE_LAUNCH_ACTIVE=true;
        serial::line("H5K: CHROME64_CORE_LIVE_LAUNCH_ATTEMPT");
        let launch_status=launch();
        DIRECT_CORE_LAUNCH_ACTIVE=false;
        let rip=H5_TRIAL_RIP;let fault=H5_TRIAL_FAULT;
        let core_trap=launch_status==2&&rip==fault&&rip>=trap_start&&rip<trap_start+names.len()as u64*16&&(rip-trap_start)%16==0;
        let core_native=launch_status==2&&rip>=DIRECT_CORE_BASE&&rip<DIRECT_CORE_BASE+plan.size as u64;
        if core_trap{let (dll,name)=&names[((rip-trap_start)/16)as usize];serial::write("H5K: CHROME64_CORE_LIVE_FIRST_IMPORT|");serial::write(dll);serial::write("|");serial::line(name);}
        if core_native{serial::metric("H5K: CHROME64_CORE_LIVE_NATIVE_RIP=",rip);serial::metric("H5K: CHROME64_CORE_LIVE_NATIVE_FAULT=",fault);}
        serial::metric("H5K: CHROME64_CORE_LIVE_STATUS=",launch_status);
        serial::metric("H5K: CHROME64_CORE_LIVE_LOADS=",DIRECT_CORE_LOADS);
        serial::metric("H5K: CHROME64_CORE_LIVE_CHROMEMAIN_RESOLVED=",DIRECT_CORE_MAIN_RESOLVED);
        serial::metric("H5K: CHROME64_CORE_LIVE_API_CALLS=",DIRECT_CORE_LAUNCH_CALLS);
        if cpu::cr3()!=root||!(0..DIRECT_CORE_PDS).all(|i|pd.add(DIRECT_CORE_PD+i).read()==0){return Err("Core live launch mapping restoration");}
        serial::line("H5K: CHROME64_CORE_LIVE_LAUNCH_RETURNED_CONTAINED");
        Ok((launch_status,core_trap||core_native))
    })();
    DIRECT_ATTACH_ACTIVE=false;DIRECT_CORE_LAUNCH_ACTIVE=false;DIRECT_CORE_ATTACHED=false;DIRECT_CORE_REFS=0;DIRECT_CORE_PIN=false;DIRECT_CORE_ACTIVE=false;DIRECT_CORE_BACKING=(ptr::null_mut(),0);
    ptr::write_bytes(ptr::addr_of_mut!(DIRECT_CORE_PT).cast::<u64>(),0,DIRECT_CORE_PDS*512);
    ptr::write_bytes(raw,0,plan.size as usize);alloc::alloc::dealloc(raw,layout);
    result
}
unsafe fn direct_shared_probe(
    launcher:&crate::pe64_pages::Plan,launcher_raw:*mut u8,launcher_file:&[u8],
    launcher_patches:&[crate::pe64_pages::Patch],
    symbols:&[(alloc::string::String,alloc::string::String,u32)]
)->Result<(),&'static str>{
    let (src,n)=DIRECT_ELF_SOURCE;
    if src.is_null()||n!=2895512{return Err("Shared companion source");}
    let file=core::slice::from_raw_parts(src,n);
    if crate::update_sha::digest(file)!=DIRECT_ELF_PIN{return Err("Shared companion hash");}
    let read=|off:u64,out:&mut[u8]|->Result<(),&'static str>{
        let p=usize::try_from(off).map_err(|_|"Shared companion offset")?;
        let end=p.checked_add(out.len()).ok_or("Shared companion overflow")?;
        out.copy_from_slice(file.get(p..end).ok_or("Shared companion read")?);Ok(())
    };
    let exe_read=|off:u64,out:&mut[u8]|->Result<(),&'static str>{
        let p=usize::try_from(off).map_err(|_|"Shared launcher offset")?;
        let end=p.checked_add(out.len()).ok_or("Shared launcher overflow")?;
        out.copy_from_slice(launcher_file.get(p..end).ok_or("Shared launcher read")?);Ok(())
    };
    let elf=crate::pe64_pages::Plan::open(n as u64,read)?;
    if !elf.dll||elf.size!=3137536{return Err("Shared companion geometry");}
    let mut names:alloc::vec::Vec<(alloc::string::String,alloc::string::String)>=alloc::vec::Vec::new();
    let mut slots=alloc::vec::Vec::new();let mut invalid=false;
    let mut add=|dll:&str,s:imports::Symbol<'_>,rva:u32|{
        if rva%8!=0||!elf.sections.iter().any(|sec|sec.flags&0x40000000!=0&&sec.flags&0x20000000==0&&rva>=sec.rva&&rva.checked_add(8).is_some_and(|e|e<=sec.rva+sec.raw)){invalid=true;return;}
        let name=match s{imports::Symbol::Name(v)=>alloc::string::String::from(v),imports::Symbol::Ordinal(v)=>alloc::format!("#{}",v)};
        let at=names.len();
        let value=direct_api(dll,&name).map(|i|DIRECT_STUB+i as u64*16).unwrap_or(DIRECT_TRAPS+(512+at as u64)*16);
        names.push((alloc::string::String::from(dll),name));slots.push(crate::pe64_pages::Patch{rva,value});
    };
    let normal=imports::inspect_slots(file,&mut add)?.functions;
    let delay=imports::delay_slots(file,&mut add)?;
    if invalid||normal+delay!=247||names.len()!=247{return Err("Shared companion imports");}
    slots.sort_unstable_by_key(|p|p.rva);
    let mut rel=elf.relocations(DIRECT_SHARED_BASE,read)?;
    rel.retain(|p|slots.binary_search_by_key(&p.rva,|s|s.rva).is_err());
    let patches=elf.merge_patches(rel,&slots)?;
    let layout=alloc::alloc::Layout::from_size_align(elf.size as usize,4096).map_err(|_|"Shared companion layout")?;
    let raw=alloc::alloc::alloc_zeroed(layout);if raw.is_null(){return Err("Shared companion backing");}
    let result=(||->Result<(),&'static str>{
        if raw as u64+elf.size as u64>1<<32{return Err("Shared physical range");}
        reset();direct_vm_reset();direct_loader_reset();
        ptr::write_bytes(ptr::addr_of_mut!(HEAP_DATA.0).cast::<u8>(),0,HEAP_BYTES);
        ptr::write_bytes(ptr::addr_of_mut!(DIRECT_PT).cast::<u64>(),0,1536);
        ptr::write_bytes(ptr::addr_of_mut!(DIRECT_SHARED_PT).cast::<u64>(),0,1024);
        ptr::write_bytes(launcher_raw,0,launcher.size as usize);
        for rva in (0..launcher.size).step_by(4096){
            if launcher.access(rva).is_err(){continue;}
            let p=launcher_raw.add(rva as usize);if !cpu::writable_identity(p as u64){return Err("Shared launcher backing");}
            let access=launcher.relocated_page(rva,&mut *p.cast::<[u8;4096]>(),launcher_patches,exe_read)?;
            let flags=match access{crate::pe64_pages::Access::Read=>5|NX,crate::pe64_pages::Access::ReadWrite=>7|NX,crate::pe64_pages::Access::ReadExecute=>5};
            ptr::addr_of_mut!(DIRECT_PT).cast::<u64>().add(rva as usize/4096).write(p as u64|flags);
        }
        let mut mapped=0u64;
        for rva in (0..elf.size).step_by(4096){
            if elf.access(rva).is_err(){continue;}
            let p=raw.add(rva as usize);if !cpu::writable_identity(p as u64){return Err("Shared companion backing page");}
            let access=elf.relocated_page(rva,&mut *p.cast::<[u8;4096]>(),&patches,read)?;
            let flags=match access{crate::pe64_pages::Access::Read=>5|NX,crate::pe64_pages::Access::ReadWrite=>7|NX,crate::pe64_pages::Access::ReadExecute=>5};
            ptr::addr_of_mut!(DIRECT_SHARED_PT).cast::<u64>().add(rva as usize/4096).write(p as u64|flags);mapped+=1;
        }
        for p in &slots{if ptr::read_unaligned(raw.add(p.rva as usize).cast::<u64>())!=p.value{return Err("Shared companion IAT");}}
        let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();
        ptr::write_unaligned(d.add(0x1210).cast::<u64>(),DIRECT_BASE);
        ptr::write_unaligned(d.add(0x1230).cast::<u64>(),DIRECT_HEAP_HANDLE);
        ptr::write_bytes(d.add(0x1400),0,512);
        for(i,c)in "chrome.exe".encode_utf16().enumerate(){ptr::write_unaligned(d.add(0x1400+i*2).cast::<u16>(),c);}
        ptr::write_unaligned(d.add(0x1370).cast::<u16>(),20);ptr::write_unaligned(d.add(0x1372).cast::<u16>(),22);
        ptr::copy_nonoverlapping(b"chrome.exe\0".as_ptr(),d.add(0x1500),11);
        direct_make_stubs(d);
        DIRECT_BACKING=(launcher_raw,launcher.size as usize);DIRECT_SHARED_BACKING=(raw,elf.size as usize);
        DIRECT_ACTIVE=true;DIRECT_SHARED_ACTIVE=true;DIRECT_SHARED_ATTACHED=false;DIRECT_COMPANION_PROBE=false;
        DIRECT_API_CALLS=0;DIRECT_TIME_CALLS=0;DIRECT_LOCK_INITS=0;DIRECT_LOCK_PEAK=0;DIRECT_PROTECT_OK=0;
        // A real CPL3 read of both genuine PE signatures in one address space.
        let mut code=alloc::vec![0x48u8,0xb8];code.extend_from_slice(&DIRECT_BASE.to_le_bytes());
        code.extend_from_slice(&[0x0f,0xb7,0x08,0x48,0xb8]);code.extend_from_slice(&DIRECT_SHARED_BASE.to_le_bytes());
        code.extend_from_slice(&[0x0f,0xb7,0x00,0xc1,0xe1,0x10,0x09,0xc8,0xc3]);
        ptr::copy_nonoverlapping(code.as_ptr(),d.add(0x3700),code.len());
        let root=cpu::cr3();DIRECT_ATTACH_ACTIVE=true;EXIT=0;let test=enter(AUX+0x3700,100);DIRECT_ATTACH_ACTIVE=false;
        if test!=1||EXIT!=0x5a4d5a4d||cpu::cr3()!=root{return Err("Shared dual-image CPL3 read");}
        serial::metric("H5K: CHROME64_SHARED_COMPANION_PAGES=",mapped);
        serial::line("H5K: CHROME64_SHARED_CPL3_BOTH_IMAGES_OK");
        let exe_callbacks=direct_static_tls_at(launcher,DIRECT_BASE,0)?;
        let elf_callbacks=direct_static_tls_at(&elf,DIRECT_SHARED_BASE,1)?;
        let vec=AUX+0x40000;
        if !phys(vec,16,false).is_some_and(|p|ptr::read_unaligned(p.cast::<u64>())==AUX+0x41000&&ptr::read_unaligned(p.add(8).cast::<u64>())==AUX+0x42000){return Err("Shared TLS vector");}
        serial::line("H5K: CHROME64_SHARED_TLS_SLOTS_OK");
        let mut status=1;let mut completed=0;let mut phase="companion TLS";let mut core_stop=false;
        for target in elf_callbacks{
            status=direct_attach_at(DIRECT_SHARED_BASE,target);
            if status!=1{break;}completed+=1;
        }
        serial::metric("H5K: CHROME64_SHARED_ELF_TLS_COMPLETED=",completed);
        if status==1{
            phase="companion DllMain";
            status=direct_attach_at(DIRECT_SHARED_BASE,DIRECT_SHARED_BASE+elf.entry as u64);
            if status==1&&EXIT!=0{
                DIRECT_SHARED_ATTACHED=true;
                serial::line("H5K: CHROME64_SHARED_DLLMAIN_RETURNED_TRUE");
                // Resolve each genuine local normal or delay IAT slot only now.
                let mut bound=0u64;
                for (dll,name,slot) in symbols{
                    if !dll.eq_ignore_ascii_case("chrome_elf.dll"){continue;}
                    let symbol=crate::pe64_pages::ExportSymbol::Name(name.as_str());
                    let rva=elf.resolve_export(symbol,read)?;
                    let addr=DIRECT_SHARED_BASE+rva as u64;
                    if !direct_callback_valid(addr){return Err("Shared local export RX");}
                    let expected=launcher_patches.binary_search_by_key(slot,|p|p.rva).ok().map(|i|launcher_patches[i].value).ok_or("Shared launcher slot")?;
                    let dst=launcher_raw.add(*slot as usize).cast::<u64>();
                    if ptr::read_unaligned(dst)!=expected{return Err("Shared local IAT changed");}
                    ptr::write_unaligned(dst,addr);bound+=1;
                }
                if bound!=5{return Err("Shared local export count");}
                serial::metric("H5K: CHROME64_SHARED_LOCAL_IAT_BOUND=",bound);
                phase="launcher TLS";
                let mut done=0u64;
                for target in exe_callbacks{status=direct_attach_at(DIRECT_BASE,target);if status!=1{break;}done+=1;}
                serial::metric("H5K: CHROME64_SHARED_LAUNCHER_TLS_COMPLETED=",done);
                if status==1{
                    phase="launcher entry";
                    serial::line("H5K: CHROME64_SHARED_LAUNCHER_ENTRY_ATTEMPT");
                    let outcome=direct_core_probe(&elf,file,||{
                        H5_TRIAL_RIP=0;H5_TRIAL_FAULT=0;enter(DIRECT_BASE+launcher.entry as u64,100)
                    })?;
                    status=outcome.0;core_stop=outcome.1;
                }
            }else if status==1{serial::line("H5K: CHROME64_SHARED_DLLMAIN_RETURNED_FALSE");}
        }
        serial::write("H5K: CHROME64_SHARED_STOP_PHASE|");serial::line(phase);
        serial::metric("H5K: CHROME64_SHARED_STATUS=",status);
        serial::metric("H5K: CHROME64_SHARED_APIS=",DIRECT_API_CALLS);
        serial::metric("H5K: CHROME64_SHARED_TIMER_CALLS=",DIRECT_TIMER_CALLS);
        serial::metric("H5K: CHROME64_SHARED_CWD_CALLS=",DIRECT_CWD_CALLS);
        serial::metric("H5K: CHROME64_SHARED_VERSION_CALLS=",DIRECT_VERSION_CALLS);
        serial::metric("H5K: CHROME64_SHARED_VERSION_SUCCESSES=",DIRECT_VERSION_SUCCESSES);
        serial::metric("H5K: CHROME64_SHARED_PRODUCT_CALLS=",DIRECT_PRODUCT_CALLS);
        serial::metric("H5K: CHROME64_SHARED_PRODUCT_OK=",DIRECT_PRODUCT_OK);
        serial::metric("H5K: CHROME64_SHARED_ACL_OK=",DIRECT_ACL_OK);
        serial::metric("H5K: CHROME64_SHARED_MAPPING_OK=",DIRECT_MAPPING_OK);
        serial::metric("H5K: CHROME64_SHARED_DUPLICATE_OK=",DIRECT_DUPLICATE_OK);
        serial::metric("H5K: CHROME64_SHARED_INIT_ONCE_OK=",DIRECT_INIT_ONCE_OK);
        serial::metric("H5K: CHROME64_SHARED_BACKTRACE_OK=",DIRECT_BACKTRACE_OK);
        serial::metric("H5K: CHROME64_SHARED_BACKTRACE_MAX=",DIRECT_BACKTRACE_MAX);
        serial::metric("H5K: CHROME64_SHARED_CRITICAL_PEAK=",DIRECT_LOCK_PEAK as u64);
        serial::metric("H5K: CHROME64_SHARED_CRITICAL_INITS=",DIRECT_LOCK_INITS);
        serial::metric("H5K: CHROME64_SHARED_LOCK_LIMIT=",LOCK_LIMIT as u64);
        serial::metric("H5K: CHROME64_SHARED_USER_PATH_OK=",DIRECT_USER_PATH_OK);
        serial::metric("H5K: CHROME64_SHARED_REG_CALLS=",DIRECT_REG_CALLS);
        let rip=H5_TRIAL_RIP;let fault=H5_TRIAL_FAULT;
        let t=DIRECT_TRAPS+512*16;
        let elf_trap=rip==fault&&rip>=t&&rip<t+names.len()as u64*16&&(rip-t)%16==0;
        let exe_trap=rip==fault&&rip>=DIRECT_TRAPS&&rip<DIRECT_TRAPS+symbols.len()as u64*16&&(rip-DIRECT_TRAPS)%16==0;
        let native=rip>=DIRECT_BASE&&rip<DIRECT_BASE+launcher.size as u64||rip>=DIRECT_SHARED_BASE&&rip<DIRECT_SHARED_BASE+elf.size as u64;
        if status==2&&elf_trap{let (dll,name)=&names[((rip-t)/16)as usize];serial::write("H5K: CHROME64_SHARED_FIRST_IMPORT|");serial::write(dll);serial::write("|");serial::line(name);}
        else if status==2&&exe_trap{let (dll,name,_)=&symbols[((rip-DIRECT_TRAPS)/16)as usize];serial::write("H5K: CHROME64_SHARED_FIRST_IMPORT|");serial::write(dll);serial::write("|");serial::line(name);}
        else if status==2&&native{serial::metric("H5K: CHROME64_SHARED_NATIVE_RIP=",rip);serial::metric("H5K: CHROME64_SHARED_NATIVE_FAULT=",fault);}
        let pd=ptr::addr_of!(platform::USER_PD.0).cast::<u64>();
        if cpu::cr3()!=root||!(0..3).all(|i|pd.add(DIRECT_PD+i).read()==0)||!(0..2).all(|i|pd.add(DIRECT_SHARED_PD+i).read()==0){return Err("Shared mapping restoration");}
        if !(status==1||status==2&&(elf_trap||exe_trap||native||core_stop)){return Err("Shared attach containment");}
        serial::line("H5K: CHROME64_SHARED_ATTEMPT_CONTAINED");
        if DIRECT_TIMER_CALLS==0||DIRECT_CWD_CALLS==0{return Err("Shared WINMM/current-directory progression");}
        Ok(())
    })();
    DIRECT_ACTIVE=false;DIRECT_SHARED_ACTIVE=false;DIRECT_SHARED_ATTACHED=false;DIRECT_ATTACH_ACTIVE=false;
    DIRECT_BACKING=(ptr::null_mut(),0);DIRECT_SHARED_BACKING=(ptr::null_mut(),0);
    ptr::write_bytes(ptr::addr_of_mut!(DIRECT_SHARED_PT).cast::<u64>(),0,1024);
    ptr::write_bytes(raw,0,elf.size as usize);alloc::alloc::dealloc(raw,layout);
    result
}

// Pinned editor diagnostic: production PE planner and shared direct resolver.
// No native host execution or synthetic window; unsupported imports trap.

// The screenshot is a real boot diagnostic, not a mock application window.
// Hold it briefly after genuine guest execution and before image cleanup so
// QMP can record the framebuffer even when no GUI is available.
unsafe fn direct_editor_capture(status:u64,blocker:Option<(&str,&str)>){
    let Some(fb)=DIRECT_CAPTURE_FB else{return;};
    let mut screen=crate::display::Screen::new(fb);
    screen.note("NOTEPAD++ - GENUINE X64 LAUNCH ATTEMPT");
    screen.note("HI5COMPAT DIAGNOSTICS - NOT THE EDITOR UI");
    screen.number("API CALLS: ",DIRECT_API_CALLS);
    screen.number("WORKER THREADS EXECUTED: ",DIRECT_THREAD_EXECUTED);
    screen.number("WINDOW CLASSES: ",DIRECT_CLASS_OK);
    screen.number("WINDOW OBJECTS: ",DIRECT_WINDOW_OK);
    screen.number("REGISTERED MESSAGE CALLS: ",DIRECT_MSG_REGISTER_OK);
    screen.number("MUTEX CREATION CALLS: ",DIRECT_MUTEX_OK);
    screen.number("SHELL FOLDER CALLS: ",DIRECT_SHELL_OK);
    screen.number("COPYFILE ATTEMPTS: ",DIRECT_COPY_ATTEMPTS);
    screen.number("CONFIG READ BYTES: ",DIRECT_CONFIG_READ_BYTES);
    screen.number("GUEST STOP STATUS: ",status);
    if status==6{screen.note("SOFTWARE EXCEPTION - LANGUAGE DISPATCH PENDING");screen.note(&alloc::format!("EXCEPTION CODE: {:08X}",DIRECT_EXCEPTION_CODE));}
    if let Some((dll,name))=blocker{
        screen.note("NEXT UNSUPPORTED IMPORT:");
        let dll=dll.to_ascii_uppercase();let name=name.to_ascii_uppercase();
        screen.note(&dll);screen.note(&name);
    }
    if DIRECT_WINDOW_OK==0{screen.note("NO APPLICATION WINDOW CREATED");}
    else{screen.note("WINDOW OBJECT CREATED - RENDERING UNQUALIFIED");}
    if status==5&&MSG_BOX.is_some(){
        let canvas=crate::ui::Canvas::new(fb);
        canvas.rect(0,0,fb.width,fb.height,[22,34,48]);
        canvas.text_limit(16,16,"Hi5OS - genuine Notepad++ application message (diagnostic capture)",[255,255,255],false,fb.width);
        modal_draw(&canvas,0,0,fb.width,fb.height);canvas.present();
    }
    serial::line("H5K: NOTEPADPP_ATTEMPT_FRAMEBUFFER_READY");
    let start=platform::ticks();
    // PIT is installed before the PE guest probes. Use a bounded hold.
    while platform::ticks().wrapping_sub(start)<300{platform::wait_tick();}
    serial::line("H5K: NOTEPADPP_ATTEMPT_FRAMEBUFFER_END");
}

unsafe fn native_editor_probe()->bool{
    let (src,n)=NATIVE_EDITOR_SOURCE;
    if src.is_null(){return n==0;}
    let result=(||->Result<(),&'static str>{
        if !supported()||n!=8594928{return Err("Editor source/runtime");}
        let file=core::slice::from_raw_parts(src,n);
        if crate::update_sha::digest(file)!=NATIVE_EDITOR_PIN{return Err("Editor digest");}
        let read=|off:u64,out:&mut[u8]|->Result<(),&'static str>{
            let p=usize::try_from(off).map_err(|_|"Editor offset")?;
            let end=p.checked_add(out.len()).ok_or("Editor read overflow")?;
            out.copy_from_slice(file.get(p..end).ok_or("Editor read")?);Ok(())
        };
        let plan=crate::pe64_pages::Plan::open(n as u64,read)?;
        if plan.dll||plan.size!=8613888||plan.entry!=4213184{return Err("Editor image geometry");}
        let mut symbols=alloc::vec::Vec::new();
        let mut add=|dll:&str,s:imports::Symbol<'_>,rva:u32|{
            let name=match s{imports::Symbol::Name(v)=>alloc::string::String::from(v),imports::Symbol::Ordinal(v)=>alloc::format!("#{}",v)};
            symbols.push((alloc::string::String::from(dll),name,rva));
        };
        let normal=imports::inspect_slots(file,&mut add)?.functions;
        let delay=imports::delay_slots(file,&mut add)?;
        if normal+delay!=633||symbols.len()!=633{return Err("Editor import count");}
        let mut slots=alloc::vec::Vec::new();let mut bound=0usize;
        for(i,(dll,name,rva))in symbols.iter().enumerate(){
            if rva%8!=0||!plan.sections.iter().any(|s|s.flags&0x40000000!=0&&s.flags&0x20000000==0&&*rva>=s.rva&&rva.checked_add(8).is_some_and(|e|e<=s.rva+s.raw)){return Err("Editor IAT geometry");}
            let value=if let Some(id)=direct_api(dll,name){bound+=1;DIRECT_STUB+id as u64*16}else{DIRECT_TRAPS+i as u64*16};
            slots.push(crate::pe64_pages::Patch{rva:*rva,value});
        }
        slots.sort_unstable_by_key(|p|p.rva);
        let mut reloc=plan.relocations(DIRECT_BASE,read)?;
        reloc.retain(|p|slots.binary_search_by_key(&p.rva,|s|s.rva).is_err());
        let patches=plan.merge_patches(reloc,&slots)?;
        let layout=alloc::alloc::Layout::from_size_align(plan.size as usize,4096).map_err(|_|"Editor layout")?;
        let raw=alloc::alloc::alloc_zeroed(layout);if raw.is_null(){return Err("Editor backing");}
        let executed=(||->Result<(),&'static str>{
            if raw as u64+plan.size as u64>1<<32{return Err("Editor physical range");}
            reset();direct_vm_reset();direct_loader_reset();
            ptr::write_bytes(ptr::addr_of_mut!(DIRECT_PT).cast::<u64>(),0,2560);
            let mut mapped=0u64;
            for rva in (0..plan.size).step_by(4096){
                if plan.access(rva).is_err(){continue;}
                let p=raw.add(rva as usize);
                if !cpu::writable_identity(p as u64){return Err("Editor backing access");}
                let access=plan.relocated_page(rva,&mut *p.cast::<[u8;4096]>(),&patches,read)?;
                let flags=match access{crate::pe64_pages::Access::Read=>5|NX,crate::pe64_pages::Access::ReadWrite=>7|NX,crate::pe64_pages::Access::ReadExecute=>5};
                ptr::addr_of_mut!(DIRECT_PT).cast::<u64>().add(rva as usize/4096).write(p as u64|flags);mapped+=1;
            }
            for p in &slots{if ptr::read_unaligned(raw.add(p.rva as usize).cast::<u64>())!=p.value{return Err("Editor IAT verification");}}
            let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();
            ptr::write_unaligned(d.add(0x1210).cast::<u64>(),DIRECT_BASE);
            ptr::write_unaligned(d.add(0x1230).cast::<u64>(),DIRECT_HEAP_HANDLE);
            ptr::write_bytes(d.add(0x1400),0,512);
            for(i,c)in "notepad++.exe".encode_utf16().enumerate(){ptr::write_unaligned(d.add(0x1400+i*2).cast::<u16>(),c);}
            ptr::write_unaligned(d.add(0x1370).cast::<u16>(),26);
            ptr::write_unaligned(d.add(0x1372).cast::<u16>(),28);
            ptr::copy_nonoverlapping(b"notepad++.exe\0".as_ptr(),d.add(0x1500),14);
            direct_make_stubs(d);
            DIRECT_BACKING=(raw,plan.size as usize);DIRECT_ACTIVE=true;NATIVE_EDITOR_ACTIVE=true;DIRECT_API_CALLS=0;
            let callbacks=direct_static_tls(&plan)?;
            serial::metric("H5K: NOTEPADPP_MAPPED_PAGES=",mapped);
            serial::metric("H5K: NOTEPADPP_BOUND_IMPORTS=",bound as u64);
            serial::metric("H5K: NOTEPADPP_TRAPPED_IMPORTS=",(symbols.len()-bound)as u64);
            for (dll,name,_) in &symbols{
                serial::write(if direct_api(dll,name).is_some(){"H5K: NOTEPADPP_IMPORT_BOUND|"}else{"H5K: NOTEPADPP_IMPORT_OUTSTANDING|"});
                serial::write(dll);serial::write("|");serial::line(name);
            }
            serial::metric("H5K: NOTEPADPP_WINDOW_CAPACITY=",crate::winwindow::WINDOW_LIMIT as u64);
            serial::metric("H5K: NOTEPADPP_TLS_CALLBACKS=",callbacks.len()as u64);
            let root=cpu::cr3();let mut status=1u64;let mut phase="tls";
            for target in callbacks{status=direct_attach_at(DIRECT_BASE,target);if status!=1{break;}}
            if status==1{
                phase="entry";H5_TRIAL_RIP=0;H5_TRIAL_FAULT=0;
                if !direct_capacity_fixture(){return Err("Editor 4096 API capacity fixture");}
                serial::line("H5K: NOTEPADPP_API_CAPACITY_FIXTURE_OK");
                if !direct_module_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor module lookup fixture");}
                serial::line("H5K: NOTEPADPP_MODULE_LOOKUP_FIXTURE_OK");
                if !direct_gdi_fixture(){return Err("Editor GDI object fixture");}
                serial::line("H5K: NOTEPADPP_GDI_OBJECT_FIXTURE_OK");
                if !direct_font_fixture(){return Err("Editor GDI font fixture");}
                serial::line("H5K: NOTEPADPP_FONT_FIXTURE_OK");
                if !direct_text_fixture(){return Err("Editor GDI text metrics fixture");}
                serial::line("H5K: NOTEPADPP_TEXT_FIXTURE_OK");
                if !direct_font_enum_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor font enumeration fixture");}
                serial::line("H5K: NOTEPADPP_FONT_ENUM_FIXTURE_OK");
                if !direct_shlwapi_fixture(){return Err("Editor path fixture");}
                serial::line("H5K: NOTEPADPP_PATH_FAMILY_FIXTURE_OK");
                if !direct_user_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor DC/class fixture");}
                serial::line("H5K: NOTEPADPP_USER32_DC_FIXTURE_OK");
                if !direct_lstr_fixture(){return Err("Editor lstr fixture");}
                serial::line("H5K: NOTEPADPP_LSTR_FIXTURE_OK");
                if !direct_format_fixture(){return Err("Editor USER32 formatter fixture");}
                serial::line("H5K: NOTEPADPP_FORMAT_FIXTURE_OK");
                if !direct_window_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor window state fixture");}
                serial::line("H5K: NOTEPADPP_WINDOW_STATE_FIXTURE_OK");
                if !direct_prop_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor named window property fixture");}
                serial::line("H5K: NOTEPADPP_WINDOW_PROP_FIXTURE_OK");
                let saved_calls=DIRECT_API_CALLS;
                if !direct_subclass_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor common-control subclass fixture");}
                DIRECT_API_CALLS=saved_calls;
                serial::line("H5K: NOTEPADPP_SUBCLASS_FIXTURE_OK");
                if !direct_common_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor common control initialization fixture");}
                serial::line("H5K: NOTEPADPP_COMMON_FIXTURE_OK");
                if !direct_image_list_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor image list fixture");}
                serial::line("H5K: NOTEPADPP_IMAGE_LIST_FIXTURE_OK");
                if !direct_icon_scale_fixture(){return Err("Editor icon scale fixture");}
                serial::line("H5K: NOTEPADPP_ICON_SCALE_FIXTURE_OK");
                if !direct_reg_get_fixture(){return Err("Editor registry get-value fixture");}
                serial::line("H5K: NOTEPADPP_REG_GET_FIXTURE_OK");
                if !direct_menu_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor PE menu fixture");}
                serial::line("H5K: NOTEPADPP_MENU_FIXTURE_OK");
                if !direct_clip_fixture(){return Err("Editor clipboard format fixture");}
                serial::line("H5K: NOTEPADPP_CLIP_FORMAT_FIXTURE_OK");
                if !direct_caret_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor caret state fixture");}
                serial::line("H5K: NOTEPADPP_CARET_FIXTURE_OK");
                if !direct_ole_fixture(){return Err("Editor OLE apartment fixture");}
                serial::line("H5K: NOTEPADPP_OLE_FIXTURE_OK");
                if !direct_drop_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor OLE drop admission fixture");}
                serial::line("H5K: NOTEPADPP_DROP_FIXTURE_OK");
                if !direct_theme_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor UxTheme fixture");}
                serial::line("H5K: NOTEPADPP_THEME_FIXTURE_OK");
                if !direct_hierarchy_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor window hierarchy fixture");}
                serial::line("H5K: NOTEPADPP_HIERARCHY_FIXTURE_OK");
                if !direct_pos_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor window positioning fixture");}
                serial::line("H5K: NOTEPADPP_POS_FIXTURE_OK");
                if !direct_paint_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor paint lifecycle fixture");}
                serial::line("H5K: NOTEPADPP_PAINT_FIXTURE_OK");
                if !direct_spi_fixture(){return Err("Editor system parameters fixture");}
                serial::line("H5K: NOTEPADPP_SPI_FIXTURE_OK");
                if !direct_message_fixture(){return Err("Editor message fixture");}
                serial::line("H5K: NOTEPADPP_MESSAGE_FIXTURE_OK");
                if !direct_mutex_fixture(){return Err("Editor mutex fixture");}
                serial::line("H5K: NOTEPADPP_MUTEX_FIXTURE_OK");
                if !direct_shell_fixture(){return Err("Editor shell folder fixture");}
                serial::line("H5K: NOTEPADPP_SHELL_FIXTURE_OK");
                if !direct_shell_seed(){return Err("Editor shell folder initialization");}
                if !direct_file_fixture(){return Err("Editor file family fixture");}
                serial::line("H5K: NOTEPADPP_FILE_FAMILY_FIXTURE_OK");
                if !direct_editor_resources(){return Err("Editor external resource staging");}
                if !direct_tz_fixture(){return Err("Editor calendar conversion fixture");}
                serial::line("H5K: NOTEPADPP_TZ_FIXTURE_OK");
                if !direct_calendar_format_fixture(){return Err("Editor calendar formatting fixture");}
                serial::line("H5K: NOTEPADPP_CALENDAR_FORMAT_FIXTURE_OK");
                if !direct_heap_growth_fixture(){return Err("Editor scalable heap fixture");}
                serial::line("H5K: NOTEPADPP_HEAP_GROWTH_FIXTURE_OK");
                if !direct_exception_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor exception record fixture");}
                serial::line("H5K: NOTEPADPP_EXCEPTION_FIXTURE_OK");
                if !direct_cng_fixture(){return Err("Editor BCrypt digest fixture");}
                serial::line("H5K: NOTEPADPP_CNG_FIXTURE_OK");
                if !direct_dwm_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor DWM appearance fixture");}
                serial::line("H5K: NOTEPADPP_DWM_FIXTURE_OK");
                if !direct_color_fixture(){return Err("Editor RGB/HLS conversion fixture");}
                serial::line("H5K: NOTEPADPP_COLOR_FIXTURE_OK");
                if !direct_display_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor display scaling fixture");}
                serial::line("H5K: NOTEPADPP_DISPLAY_FIXTURE_OK");
                if !direct_token_fixture(){return Err("Editor restricted security token fixture");}
                serial::line("H5K: NOTEPADPP_SECURITY_TOKEN_FIXTURE_OK");
                if !direct_trust_fixture(){return Err("Editor fail-closed WinTrust fixture");}
                serial::line("H5K: NOTEPADPP_TRUST_FIXTURE_OK");
                if !direct_gui_resource_fixture(){return Err("Editor icon and cursor resource fixture");}
                serial::line("H5K: NOTEPADPP_GUI_RESOURCE_FIXTURE_OK");
                if !direct_pe_resource_fixture(){return Err("Editor general PE resource fixture");}
                serial::line("H5K: NOTEPADPP_PE_RESOURCE_FIXTURE_OK");
                if !direct_dialog_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor modeless dialog fixture");}
                serial::line("H5K: NOTEPADPP_DIALOG_TEMPLATE_FIXTURE_OK");
                if !direct_window_family_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor window API family fixture");}
                serial::line("H5K: NOTEPADPP_WINDOW_FAMILY_FIXTURE_OK");
                if !direct_hook_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor thread-local window hook fixture");}
                serial::line("H5K: NOTEPADPP_HOOK_FIXTURE_OK");
                if !direct_bitmap_fixture(){return Err("Editor bitmap pixel surface fixture");}
                serial::line("H5K: NOTEPADPP_BITMAP_FIXTURE_OK");
                if !direct_menu_item_fixture(){return Err("Editor menu bitmap and metadata fixture");}
                serial::line("H5K: NOTEPADPP_MENU_ITEM_FIXTURE_OK");
                if !direct_menu_mutate_fixture(){return Err("Editor dynamic menu mutation fixture");}
                serial::line("H5K: NOTEPADPP_MENU_MUTATE_FIXTURE_OK");
                if !direct_menu_redraw_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor menu redraw callback fixture");}
                serial::line("H5K: NOTEPADPP_MENU_REDRAW_FIXTURE_OK");
                if !direct_keyboard_fixture(){return Err("Editor keyboard layout and state fixture");}
                serial::line("H5K: NOTEPADPP_KEYBOARD_FIXTURE_OK");
                if !direct_accel_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor accelerator table fixture");}
                serial::line("H5K: NOTEPADPP_ACCEL_FIXTURE_OK");
                if !direct_image_extended_fixture(){return Err("Editor extended image list fixture");}
                serial::line("H5K: NOTEPADPP_IMAGE_EXTENDED_FIXTURE_OK");
                if !direct_toolbar_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor toolbar state and tooltip fixture");}
                serial::line("H5K: NOTEPADPP_TOOLBAR_FIXTURE_OK");
                if !direct_resource_family_fixture(){return Err("Editor resource and character family fixture");}
                serial::line("H5K: NOTEPADPP_RESOURCE_FAMILY_FIXTURE_OK");
                if !direct_window_capacity_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor window capacity fixture");}
                serial::line("H5K: NOTEPADPP_WINDOW_CAPACITY_FIXTURE_OK");
                if !direct_full_import_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor full import window and allocation fixture");}
                serial::line("H5K: NOTEPADPP_FULL_IMPORT_1_FIXTURE_OK");
                if !direct_rebar_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor rebar image list fixture");}
                serial::line("H5K: NOTEPADPP_REBAR_FIXTURE_OK");
                if !direct_rebar_band_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor rebar band fixture");}
                serial::line("H5K: NOTEPADPP_REBAR_BAND_FIXTURE_OK");
                if !direct_full2_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor full import batch 2 fixture");}
                serial::line("H5K: NOTEPADPP_FULL_IMPORT_2_FIXTURE_OK");
                if !direct_full3_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor full import batch 3 fixture");}
                serial::line("H5K: NOTEPADPP_FULL_IMPORT_3_FIXTURE_OK");
                if !direct_full4_fixture(DIRECT_BASE+plan.entry as u64){return Err("Editor full import batch 4 fixture");}
                serial::line("H5K: NOTEPADPP_FULL_IMPORT_4_FIXTURE_OK");
                if !direct_threads_start(){return Err("Editor thread initialization");}
                // Full startup parses substantial XML and runs real C++.
                // Keep a finite guest watchdog, separate from fixture budgets.
                const EDITOR_BOOT_TICKS:u64=1500;
                serial::line("H5K: NOTEPADPP_GENUINE_ENTRY_BEGIN");
                serial::metric("H5K: NOTEPADPP_ENTRY_BUDGET_TICKS=",EDITOR_BOOT_TICKS);
                let start=platform::ticks();
                status=enter(DIRECT_BASE+plan.entry as u64,EDITOR_BOOT_TICKS);
                serial::metric("H5K: NOTEPADPP_ENTRY_ELAPSED_TICKS=",platform::ticks().saturating_sub(start));
                if status==3{serial::line("H5K: NOTEPADPP_ENTRY_WATCHDOG_EXPIRED");}
            }
            let rip=H5_TRIAL_RIP;let fault=H5_TRIAL_FAULT;
            serial::write("H5K: NOTEPADPP_STOP_PHASE|");serial::line(phase);
            serial::metric("H5K: NOTEPADPP_STATUS=",status);
            serial::metric("H5K: NOTEPADPP_RIP=",rip);
            serial::metric("H5K: NOTEPADPP_FAULT=",fault);
            serial::metric("H5K: NOTEPADPP_COMPLETED_APIS=",DIRECT_API_CALLS);
            serial::metric("H5K: NOTEPADPP_MODULE_LOOKUP_OK=",DIRECT_MODULE_LOOKUP_OK);
            serial::metric("H5K: NOTEPADPP_GDI_OK=",DIRECT_GDI_OK);
            serial::metric("H5K: NOTEPADPP_FONT_CALLS=",DIRECT_FONT_CALLS);
            serial::metric("H5K: NOTEPADPP_FONT_CREATED=",DIRECT_FONT_CREATED);
            serial::metric("H5K: NOTEPADPP_TEXT_METRICS_OK=",DIRECT_TEXT_METRICS_OK);
            serial::metric("H5K: NOTEPADPP_TEXT_EXTENTS_OK=",DIRECT_TEXT_EXTENTS_OK);
            serial::metric("H5K: NOTEPADPP_FONT_ENUM_OK=",DIRECT_FONT_ENUM_OK);
            serial::metric("H5K: NOTEPADPP_FONT_ENUM_CALLBACKS=",DIRECT_FONT_ENUM_CALLBACKS);
            serial::metric("H5K: NOTEPADPP_FORMAT_OK=",DIRECT_FORMAT_OK);
            serial::metric("H5K: NOTEPADPP_PATH_REMOVE_OK=",DIRECT_PATH_REMOVE_OK);
            serial::metric("H5K: NOTEPADPP_THREADS_CREATED=",DIRECT_THREAD_CREATED);
            serial::metric("H5K: NOTEPADPP_THREADS_EXECUTED=",DIRECT_THREAD_EXECUTED);
            serial::metric("H5K: NOTEPADPP_THREAD_SWITCHES=",DIRECT_THREAD_SWITCHES);
            serial::metric("H5K: NOTEPADPP_THREADS_EXITED=",DIRECT_THREAD_EXITS);
            serial::metric("H5K: NOTEPADPP_GETDC_OK=",DIRECT_GETDC_OK);
            serial::metric("H5K: NOTEPADPP_CLASSES_REGISTERED=",DIRECT_CLASS_OK);
            serial::metric("H5K: NOTEPADPP_LSTR_OK=",DIRECT_STRING_OK);
            serial::metric("H5K: NOTEPADPP_WINDOWS_CREATED=",DIRECT_WINDOW_OK);
            serial::metric("H5K: NOTEPADPP_COMMON_INIT_OK=",DIRECT_COMMON_INIT_OK);
            serial::metric("H5K: NOTEPADPP_COMMON_CLASSES_MASK=",DIRECT_COMMON_MASK as u64);
            serial::metric("H5K: NOTEPADPP_COMMON_WINDOWS_CREATED=",DIRECT_COMMON_CREATED);
            serial::metric("H5K: NOTEPADPP_COMMON_MESSAGES=",DIRECT_COMMON_MESSAGES);
            serial::metric("H5K: NOTEPADPP_IMAGE_LIST_CALLS=",DIRECT_IMAGE_LIST_CALLS);
            serial::metric("H5K: NOTEPADPP_IMAGE_LIST_CREATED=",DIRECT_IMAGE_LIST_CREATED);
            serial::metric("H5K: NOTEPADPP_IMAGE_LIST_ICON_OK=",DIRECT_IMAGE_LIST_ICON_OK);
            serial::metric("H5K: NOTEPADPP_ICON_SCALE_CALLS=",DIRECT_ICON_SCALE_CALLS);
            serial::metric("H5K: NOTEPADPP_ICON_SCALE_OK=",DIRECT_ICON_SCALE_OK);
            serial::metric("H5K: NOTEPADPP_ICON_RESAMPLED=",DIRECT_ICON_RESAMPLED);
            serial::metric("H5K: NOTEPADPP_REG_GET_CALLS=",DIRECT_REG_GET_CALLS);
            serial::metric("H5K: NOTEPADPP_REG_GET_OK=",DIRECT_REG_GET_OK);
            serial::metric("H5K: NOTEPADPP_MUTEX_OK=",DIRECT_MUTEX_OK);
            serial::metric("H5K: NOTEPADPP_SHELL_OK=",DIRECT_SHELL_OK);
            serial::metric("H5K: NOTEPADPP_COPY_ATTEMPTS=",DIRECT_COPY_ATTEMPTS);
            serial::metric("H5K: NOTEPADPP_COPY_OK=",DIRECT_COPY_OK);
            serial::metric("H5K: NOTEPADPP_CONFIG_READ_BYTES=",DIRECT_CONFIG_READ_BYTES);
            serial::metric("H5K: NOTEPADPP_TZ_OK=",DIRECT_TZ_OK);
            serial::metric("H5K: NOTEPADPP_DATE_FORMAT_OK=",DIRECT_DATE_FORMAT_OK);
            serial::metric("H5K: NOTEPADPP_TIME_FORMAT_OK=",DIRECT_TIME_FORMAT_OK);
            serial::metric("H5K: NOTEPADPP_EXCEPTION_COUNT=",DIRECT_EXCEPTION_COUNT);
            serial::metric("H5K: NOTEPADPP_EXCEPTION_CODE=",DIRECT_EXCEPTION_CODE as u64);
            serial::metric("H5K: NOTEPADPP_EXCEPTION_CONTINUED=",DIRECT_EXCEPTION_CONTINUED);
            serial::metric("H5K: NOTEPADPP_EXCEPTION_HANDLERS=",DIRECT_EXCEPTION_HANDLERS);
            serial::metric("H5K: NOTEPADPP_LANGUAGE_CALLS=",DIRECT_LANGUAGE_CALLS);
            serial::metric("H5K: NOTEPADPP_LANGUAGE_RETURNS=",DIRECT_LANGUAGE_RETURNS);
            serial::metric("H5K: NOTEPADPP_HEAP_LIVE_RECORDS=",(&*ptr::addr_of!(BLOCKS)).iter().filter(|b|b.used).count()as u64);
            serial::metric("H5K: NOTEPADPP_HEAP_DESCRIPTOR_CAPACITY=",(&*ptr::addr_of!(BLOCKS)).len()as u64);
            serial::metric("H5K: NOTEPADPP_HEAP_HIGH_WATER_BYTES=",NEXT-HEAP);
            serial::metric("H5K: NOTEPADPP_CNG_OK=",DIRECT_CNG_OK);
            serial::metric("H5K: NOTEPADPP_DWM_OK=",DIRECT_DWM_OK);
            serial::metric("H5K: NOTEPADPP_COLOR_OK=",DIRECT_COLOR_OK);
            serial::metric("H5K: NOTEPADPP_MULDIV_OK=",DIRECT_MULDIV_OK);
            serial::metric("H5K: NOTEPADPP_MONITOR_OK=",DIRECT_MONITOR_OK);
            serial::metric("H5K: NOTEPADPP_SECURITY_TOKEN_OK=",DIRECT_TOKEN_OK);
            serial::metric("H5K: NOTEPADPP_TRUST_CALLS=",DIRECT_TRUST_CALLS);
            serial::metric("H5K: NOTEPADPP_TRUST_REFUSALS=",DIRECT_TRUST_REFUSALS);
            serial::metric("H5K: NOTEPADPP_GUI_RESOURCE_OK=",DIRECT_GUI_RESOURCE_OK);
            serial::metric("H5K: NOTEPADPP_WINDOW_LONG_OK=",DIRECT_WINDOW_LONG_OK);
            serial::metric("H5K: NOTEPADPP_WINDOW_PROP_OK=",DIRECT_WINDOW_PROP_OK);
            serial::metric("H5K: NOTEPADPP_SUBCLASS_CALLS=",DIRECT_SUBCLASS_CALLS);
            serial::metric("H5K: NOTEPADPP_MENU_CALLS=",DIRECT_MENU_CALLS);
            serial::metric("H5K: NOTEPADPP_MENU_LOADS=",DIRECT_MENU_LOADS);
            serial::metric("H5K: NOTEPADPP_WINDOW_TAIL_CALLS=",DIRECT_WINDOW_TAIL_CALLS);
            serial::metric("H5K: NOTEPADPP_CARET_CALLS=",DIRECT_CARET_CALLS);
            serial::metric("H5K: NOTEPADPP_OLE_CALLS=",DIRECT_OLE_CALLS);
            serial::metric("H5K: NOTEPADPP_DROP_CALLS=",DIRECT_DROP_CALLS);
            serial::metric("H5K: NOTEPADPP_THEME_CALLS=",DIRECT_THEME_CALLS);
            serial::metric("H5K: NOTEPADPP_THEME_NOTIFICATIONS=",DIRECT_THEME_NOTIFICATIONS);
            serial::metric("H5K: NOTEPADPP_OLE_DEPTH=",DIRECT_APARTMENTS[0].ole as u64);
            serial::metric("H5K: NOTEPADPP_HIERARCHY_CALLS=",DIRECT_HIERARCHY_CALLS);
            serial::metric("H5K: NOTEPADPP_POS_OK=",DIRECT_POS_OK);
            serial::metric("H5K: NOTEPADPP_POS_NOTIFY=",DIRECT_POS_NOTIFY);
            serial::metric("H5K: NOTEPADPP_PAINT_CALLS=",DIRECT_PAINT_CALLS);
            serial::metric("H5K: NOTEPADPP_SPI_CALLS=",DIRECT_SPI_CALLS);
            serial::metric("H5K: NOTEPADPP_CLIP_FORMAT_OK=",DIRECT_CLIP_FORMAT_OK);
            serial::metric("H5K: NOTEPADPP_CLIP_FORMAT_COUNT=",(&*ptr::addr_of!(DIRECT_CLIP_FORMATS)).len()as u64);
            serial::metric("H5K: NOTEPADPP_THREAD_CAPACITY=",DIRECT_THREAD_LIMIT as u64);
            serial::metric("H5K: NOTEPADPP_REGISTER_MESSAGE_OK=",DIRECT_MSG_REGISTER_OK);
            serial::metric("H5K: NOTEPADPP_MESSAGES_DELIVERED=",DIRECT_MSG_DELIVERED);
            serial::metric("H5K: NOTEPADPP_MESSAGE_EMPTY_WAIT=",DIRECT_MSG_EMPTY_WAIT);
            let trap=rip>=DIRECT_TRAPS&&rip<DIRECT_TRAPS+symbols.len()as u64*16&&rip==fault&&(rip-DIRECT_TRAPS)%16==0;
            let native=rip>=DIRECT_BASE&&rip<DIRECT_BASE+plan.size as u64;
            if status==2&&trap{
                let i=((rip-DIRECT_TRAPS)/16)as usize;
                serial::write("H5K: NOTEPADPP_FIRST_IMPORT|");serial::write(&symbols[i].0);serial::write("|");serial::line(&symbols[i].1);
            }else if status==2&&native{direct_native_fault(raw,plan.size,rip,fault);}
            let blocker=if status==2&&trap{let i=((rip-DIRECT_TRAPS)/16)as usize;Some((symbols[i].0.as_str(),symbols[i].1.as_str()))}else{None};
            if !platform::entry_stack_guard_ok(){return Err("Editor privilege entry stack canary damaged");}
            serial::line("H5K: NOTEPADPP_ENTRY_STACK_CANARY_OK");
            direct_editor_capture(status,blocker);
            let pd=ptr::addr_of!(platform::USER_PD.0).cast::<u64>();
            if cpu::cr3()!=root||!(0..5).all(|i|pd.add(DIRECT_PD+i).read()==0){return Err("Editor mapping restoration");}
            if !(status==1||status==2&&(trap||native)||status==5&&MSG_BOX.is_some()||status==6&&DIRECT_EXCEPTION_COUNT>0){return Err("Editor unexpected stop");}
            serial::line("H5K: NOTEPADPP_NATIVE_EXECUTION_CONTAINED");Ok(())
        })();
        DIRECT_ACTIVE=false;NATIVE_EDITOR_ACTIVE=false;DIRECT_ATTACH_ACTIVE=false;DIRECT_BACKING=(ptr::null_mut(),0);
        ptr::write_bytes(ptr::addr_of_mut!(DIRECT_PT).cast::<u64>(),0,2560);
        ptr::write_bytes(raw,0,plan.size as usize);alloc::alloc::dealloc(raw,layout);
        direct_vm_reset();direct_loader_reset();reset();
        executed
    })();
    match result{Ok(())=>true,Err(e)=>{serial::write("H5K: NOTEPADPP_DIAGNOSTIC_ERROR|");serial::line(e);false}}
}

pub fn direct_launcher_probe()->bool{unsafe{
    if !native_editor_probe(){return false;}
    let (source,n)=DIRECT_SOURCE;
    if source.is_null(){return n==0;}
    let result=(||->Result<(),&'static str>{
        if !supported()||n==0||n>6*1024*1024{return Err("Direct source/runtime");}
        direct_elf_stage()?;
        let file=core::slice::from_raw_parts(source,n);
        if crate::update_sha::digest(file)!=DIRECT_PIN{return Err("Direct source digest");}
        let read=|off:u64,out:&mut[u8]|->Result<(),&'static str>{let p=off as usize;out.copy_from_slice(file.get(p..p+out.len()).ok_or("Direct read")?);Ok(())};
        let plan=crate::pe64_pages::Plan::open(n as u64,read)?;
        if plan.dll||plan.size!=4964352||plan.size>6*1024*1024{return Err("Direct launcher geometry");}
        let mut symbols:alloc::vec::Vec<(alloc::string::String,alloc::string::String,u32)>=alloc::vec::Vec::new();
        let mut add=|dll:&str,s:imports::Symbol<'_>,slot:u32|{
            let name=match s{imports::Symbol::Name(v)=>alloc::string::String::from(v),imports::Symbol::Ordinal(v)=>alloc::format!("#{}",v)};
            symbols.push((alloc::string::String::from(dll),name,slot));
        };
        let normal=imports::inspect_slots(file,&mut add)?.functions;
        let delayed=imports::delay_slots(file,&mut add)?;
        if symbols.len()!=368||normal+delayed!=368{return Err("Direct launcher import count");}
        let mut slots=alloc::vec::Vec::new();let mut bound=0usize;
        for (i,(dll,name,slot)) in symbols.iter().enumerate(){
            if slot%8!=0||!plan.sections.iter().any(|s|s.flags&0x40000000!=0&&s.flags&0x20000000==0&&*slot>=s.rva&&slot.checked_add(8).is_some_and(|e|e<=s.rva+s.raw)){return Err("Direct unsafe IAT slot");}
            let value=if let Some(id)=direct_api(dll,name){bound+=1;DIRECT_STUB+id as u64*16}else{DIRECT_TRAPS+i as u64*16};
            slots.push(crate::pe64_pages::Patch{rva:*slot,value});
        }
        slots.sort_unstable_by_key(|p|p.rva);
        let mut reloc=plan.relocations(DIRECT_BASE,read)?;
        let nr=reloc.len();
        // Eager binding replaces exact relocated delay-IAT words. Any partial
        // overlap is still rejected by merge_patches.
        reloc.retain(|p|slots.binary_search_by_key(&p.rva,|s|s.rva).is_err());
        let patches=plan.merge_patches(reloc,&slots)?;
        let layout=alloc::alloc::Layout::from_size_align(plan.size as usize,4096).map_err(|_|"Direct page layout")?;
        let raw=alloc::alloc::alloc_zeroed(layout);
        if raw.is_null(){return Err("Direct page allocation");}
        let stage=(||->Result<usize,&'static str>{
            let mut mapped=0;
            if raw as u64+plan.size as u64>1<<32{return Err("Direct physical range");}
            ptr::write_bytes(ptr::addr_of_mut!(DIRECT_PT).cast::<u64>(),0,1536);
            for rva in (0..plan.size).step_by(4096){
                if plan.access(rva).is_err(){continue;}
                if !cpu::writable_identity(raw as u64+rva as u64){return Err("Direct physical page not writable");}
                let page=&mut *raw.add(rva as usize).cast::<[u8;4096]>();
                let access=plan.relocated_page(rva,page,&patches,read)?;
                let flags=match access{crate::pe64_pages::Access::Read=>5|NX,crate::pe64_pages::Access::ReadWrite=>7|NX,crate::pe64_pages::Access::ReadExecute=>5};
                ptr::addr_of_mut!(DIRECT_PT).cast::<u64>().add(rva as usize/4096).write((raw as u64+rva as u64)|flags);mapped+=1;
            }
            for p in &slots{if ptr::read_unaligned(raw.add(p.rva as usize).cast::<u64>())!=p.value{return Err("Direct IAT verification");}}
            Ok(mapped)
        })();
        let execution=(||->Result<(),&'static str>{match stage{
            Ok(mapped)=>{
                reset();
                let d=ptr::addr_of_mut!(DATA.0).cast::<u8>();
                ptr::write_unaligned(d.add(0x1210).cast::<u64>(),DIRECT_BASE);
                ptr::write_bytes(d.add(0x1400),0,512);
                for(i,c)in "chrome.exe".encode_utf16().enumerate(){ptr::write_unaligned(d.add(0x1400+i*2).cast::<u16>(),c);}
                ptr::write_unaligned(d.add(0x1370).cast::<u16>(),20);ptr::write_unaligned(d.add(0x1372).cast::<u16>(),22);
                ptr::copy_nonoverlapping(b"chrome.exe\0".as_ptr(),d.add(0x1500),11);
                serial::metric("H5K: CHROME64_MAPPED_PAGES=",mapped as u64);
                serial::metric("H5K: CHROME64_RELOCATIONS=",nr as u64);
                serial::metric("H5K: CHROME64_BOUND_IMPORTS=",bound as u64);
                serial::metric("H5K: CHROME64_TRAPPED_IMPORTS=",(symbols.len()-bound)as u64);
                direct_make_stubs(d);
                DIRECT_BACKING=(raw,plan.size as usize);DIRECT_API_CALLS=0;DIRECT_TIME_CALLS=0;
                if !direct_lock_fixture(){DIRECT_BACKING=(ptr::null_mut(),0);return Err("Direct lock model fixture");}
                serial::line("H5K: CHROME64_CRITICAL_FIXTURE_OK");
                let entry=DIRECT_BASE+plan.entry as u64;
                if !direct_storage_fixture(entry){DIRECT_BACKING=(ptr::null_mut(),0);return Err("Direct FLS/TLS model fixture");}
                serial::line("H5K: CHROME64_STORAGE_FIXTURE_OK");
                ptr::write_bytes(ptr::addr_of_mut!(HEAP_DATA.0).cast::<u8>(),0,HEAP_BYTES);
                direct_vm_reset();DIRECT_ACTIVE=true;
                let vm_ok=direct_vm_fixture();DIRECT_ACTIVE=false;
                if !vm_ok{DIRECT_BACKING=(ptr::null_mut(),0);return Err("Direct VM/heap model fixture");}
                ptr::write_unaligned(d.add(0x1230).cast::<u64>(),DIRECT_HEAP_HANDLE);
                serial::line("H5K: CHROME64_VM_HEAP_FIXTURE_OK");
                direct_loader_reset();DIRECT_ACTIVE=true;
                let loader_ok=direct_loader_fixture();DIRECT_ACTIVE=false;
                if !loader_ok{DIRECT_BACKING=(ptr::null_mut(),0);return Err("Direct module loader model fixture");}
                serial::line("H5K: CHROME64_DLL_FIXTURE_OK");
                DIRECT_ACTIVE=true;let sync_ok=direct_sync_fixture();DIRECT_ACTIVE=false;
                if !sync_ok{return Err("Direct SRW/condition/address fixture");}
                serial::line("H5K: CHROME64_SYNC_FIXTURE_OK");
                DIRECT_ACTIVE=true;let high_ok=direct_high_fixture();DIRECT_ACTIVE=false;
                if !high_ok{return Err("Direct high sparse VM fixture");}
                serial::line("H5K: CHROME64_HIGH_VM_FIXTURE_OK");
                DIRECT_ACTIVE=true;let app_ok=direct_app_fixture();DIRECT_ACTIVE=false;
                if !app_ok{return Err("Direct application runtime fixture");}
                serial::line("H5K: CHROME64_APP_FIXTURE_OK");
                DIRECT_ACTIVE=true;let nls_ok=direct_nls_fixture();DIRECT_ACTIVE=false;
                if !nls_ok{return Err("Direct codepage/locale fixture");}
                serial::line("H5K: CHROME64_NLS_FIXTURE_OK");
                DIRECT_ACTIVE=true;let slist_ok=direct_slist_fixture();DIRECT_ACTIVE=false;
                if !slist_ok{return Err("Direct SLIST/event fixture");}
                serial::line("H5K: CHROME64_SLIST_FIXTURE_OK");
                DIRECT_ACTIVE=true;let registry_ok=direct_registry_fixture(entry);DIRECT_ACTIVE=false;
                if !registry_ok{return Err("Direct shared registry family fixture");}
                serial::line("H5K: CHROME64_REGISTRY_FAMILY_FIXTURE_OK");
                DIRECT_ACTIVE=true;let mm_ok=direct_mm_fixture();DIRECT_ACTIVE=false;
                if !mm_ok{return Err("Direct WINMM fixture");}
                serial::line("H5K: CHROME64_WINMM_FIXTURE_OK");
                DIRECT_ACTIVE=true;let path_ok=direct_path_fixture();DIRECT_ACTIVE=false;
                if !path_ok{return Err("Direct filesystem family fixture");}
                serial::line("H5K: CHROME64_FILESYSTEM_FAMILY_FIXTURE_OK");
                DIRECT_ACTIVE=true;let version_ok=direct_version_fixture();DIRECT_ACTIVE=false;
                if !version_ok{return Err("Direct VERSION family fixture");}
                serial::line("H5K: CHROME64_VERSION_FAMILY_FIXTURE_OK");
                DIRECT_ACTIVE=true;let sys_ok=direct_system_family_fixture();DIRECT_ACTIVE=false;
                if !sys_ok{return Err("Direct system information family fixture");}
                serial::line("H5K: CHROME64_SYSTEM_FAMILY_FIXTURE_OK");
                DIRECT_ACTIVE=true;let security_ok=direct_security_fixture();DIRECT_ACTIVE=false;
                if !security_ok{return Err("Direct security structure family fixture");}
                serial::line("H5K: CHROME64_SECURITY_FAMILY_FIXTURE_OK");
                DIRECT_ACTIVE=true;let section_ok=direct_mapping_fixture();DIRECT_ACTIVE=false;
                if !section_ok{return Err("Direct section family fixture");}
                serial::line("H5K: CHROME64_SECTION_FAMILY_FIXTURE_OK");
                if !direct_once_fixture(){return Err("InitOnce state fixture");}
                serial::line("H5K: CHROME64_INIT_ONCE_FIXTURE_OK");
                if !crate::compat_unwind::self_test(){return Err("AMD64 unwind fixture");}
                serial::line("H5K: CHROME64_UNWIND_FIXTURE_OK");
                DIRECT_ACTIVE=true;let tls=direct_static_tls(&plan);DIRECT_ACTIVE=false;
                let callbacks=tls?;serial::metric("H5K: CHROME64_LAUNCHER_TLS_CALLBACKS_DEFERRED=",callbacks.len()as u64);
                serial::metric("H5K: CHROME64_ENTRY_RVA=",plan.entry as u64);
                H5_TRIAL_RIP=0;H5_TRIAL_FAULT=0;
                DIRECT_ACTIVE=true;
                let status=enter(entry,100);
                DIRECT_ACTIVE=false;DIRECT_BACKING=(ptr::null_mut(),0);
                serial::metric("H5K: CHROME64_COMPLETED_APIS=",DIRECT_API_CALLS);
                serial::metric("H5K: CHROME64_CRITICAL_INITS=",DIRECT_LOCK_INITS);
                serial::metric("H5K: CHROME64_CRITICAL_PEAK=",DIRECT_LOCK_PEAK as u64);
                serial::metric("H5K: CHROME64_FLS_ALLOCS=",DIRECT_FLS_ALLOCS);
                serial::metric("H5K: CHROME64_PROTECT_SUCCESSES=",DIRECT_PROTECT_OK);
                serial::metric("H5K: CHROME64_DLL_REQUESTS=",DIRECT_LOAD_REQUESTS);
                serial::metric("H5K: CHROME64_DLL_SUCCESSES=",DIRECT_LOAD_SUCCESSES);
                serial::metric("H5K: CHROME64_DYNAMIC_SUCCESSES=",DIRECT_DYNAMIC_SUCCESSES);
                serial::metric("H5K: CHROME64_RANDOM_BYTES=",DIRECT_RANDOM_BYTES);
                serial::metric("H5K: CHROME64_SRW_CALLS=",DIRECT_SRW_CALLS);
                serial::metric("H5K: CHROME64_SRW_ACQUIRES=",DIRECT_SRW_ACQUIRES);
                serial::metric("H5K: CHROME64_HIGH_RESERVES=",DIRECT_HIGH_RESERVES);
                serial::metric("H5K: CHROME64_HIGH_COMMITS=",DIRECT_HIGH_COMMITS);
                serial::metric("H5K: CHROME64_ALLOC_MAX_REQUEST=",DIRECT_VM_MAX_REQUEST);
                serial::metric("H5K: CHROME64_ALLOC_FAILURES=",DIRECT_VM_FAILURES);
                serial::metric("H5K: CHROME64_STD_VALID=",DIRECT_STD_VALID);
                serial::metric("H5K: CHROME64_CP_OK=",DIRECT_CP_OK);
                serial::metric("H5K: CHROME64_SLIST_OK=",DIRECT_SLIST_OK);
                serial::metric("H5K: CHROME64_FILTER_CALLS=",DIRECT_FILTER_CALLS);
                let rip=H5_TRIAL_RIP;let fault=H5_TRIAL_FAULT;
                serial::metric("H5K: CHROME64_STATUS=",status);
                serial::metric("H5K: CHROME64_RIP=",rip);
                serial::metric("H5K: CHROME64_FAULT=",fault);
                let trap=rip>=DIRECT_TRAPS&&rip<DIRECT_TRAPS+symbols.len()as u64*16&&rip==fault&&(rip-DIRECT_TRAPS)%16==0;
                let native=rip>=DIRECT_BASE&&rip<DIRECT_BASE+plan.size as u64;
                if status==2&&trap{
                    let i=((rip-DIRECT_TRAPS)/16)as usize;
                    serial::write("H5K: CHROME64_FIRST_IMPORT|");serial::write(&symbols[i].0);serial::write("|");serial::line(&symbols[i].1);
                }else if status==2&&native{direct_native_fault(raw,plan.size,rip,fault);}
                let pd=ptr::addr_of!(platform::USER_PD.0).cast::<u64>();
                if DIRECT_TIME_CALLS==0||DIRECT_LOCK_INITS==0||DIRECT_FLS_ALLOCS==0||DIRECT_PROTECT_OK==0||DIRECT_LOAD_REQUESTS==0||DIRECT_LOAD_SUCCESSES==0||DIRECT_SRW_ACQUIRES==0||DIRECT_STD_VALID==0||DIRECT_CP_OK==0||DIRECT_SLIST_OK==0||DIRECT_FILTER_CALLS==0||status!=2||!(trap||native)||!(0..3).all(|i|pd.add(DIRECT_PD+i).read()==0){Err("Direct API progression/containment/cleanup")}else{serial::line("H5K: CHROME64_TIME_API_PROGRESSION_OK");serial::line("H5K: CHROME64_CRITICAL_API_PROGRESSION_OK");serial::line("H5K: CHROME64_FLS_API_PROGRESSION_OK");serial::line("H5K: CHROME64_VM_API_PROGRESSION_OK");serial::line("H5K: CHROME64_DLL_REQUEST_PROGRESSION_OK");serial::line("H5K: CHROME64_SYNC_PROGRESSION_OK");serial::line("H5K: CHROME64_APP_PROGRESSION_OK");serial::line("H5K: CHROME64_NLS_PROGRESSION_OK");serial::line("H5K: CHROME64_SLIST_PROGRESSION_OK");serial::line("H5K: CHROME64_REGISTRY_FILTER_PROGRESSION_OK");Ok(())}
            },Err(e)=>Err(e)
        }})();
        let execution=execution.and_then(|_|direct_shared_probe(&plan,raw,file,&patches,&symbols));
        DIRECT_ACTIVE=false;DIRECT_BACKING=(ptr::null_mut(),0);
        ptr::write_bytes(ptr::addr_of_mut!(DIRECT_PT).cast::<u64>(),0,1536);
        ptr::write_bytes(raw,0,plan.size as usize);alloc::alloc::dealloc(raw,layout);direct_vm_reset();direct_loader_reset();ptr::write_bytes(ptr::addr_of_mut!(HEAP_DATA.0).cast::<u8>(),0,HEAP_BYTES);reset();
        execution?;
        serial::line("H5K: CHROME64_GENUINE_ENTRY_ATTEMPT_OK");Ok(())
    })();
    match result{Ok(())=>true,Err(e)=>{serial::write("H5K: CHROME64_DIAGNOSTIC_ERROR|");serial::line(e);false}}
}}

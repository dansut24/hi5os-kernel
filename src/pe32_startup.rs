//! Clock ABI for native PE32 sessions. PIT-derived counters are 100 Hz;
// FILETIME is UTC boot RTC + elapsed ticks, not a precision or attested clock.
pub const FIRST:usize=80;
pub const STACK_BYTES:[u8;5]=[4,4,4,0,4];
pub const NAMES:[&str;5]=["GetSystemTimeAsFileTime","QueryPerformanceCounter","QueryPerformanceFrequency","GetTickCount","IsProcessorFeaturePresent"];
pub const FREQUENCY:u64=100;
const UNIX_FILETIME:u64=116444736000000000;
pub fn filetime(epoch:u64,ticks:u64)->Option<u64>{
    epoch.checked_mul(10_000_000)?.checked_add(UNIX_FILETIME)?.checked_add(ticks.checked_mul(100_000)?)
}
pub fn tick_count(ticks:u64)->u32{ticks.wrapping_mul(10)as u32}
pub fn import(dll:&str,symbol:&str)->Option<(usize,u8)>{
    if dll.eq_ignore_ascii_case("winmm.dll"){return (symbol=="timeGetTime").then_some((153,0));}
    if dll.eq_ignore_ascii_case("bcryptprimitives.dll"){return (symbol=="ProcessPrng").then_some((115,8));}
    if dll.eq_ignore_ascii_case("advapi32.dll"){
        let id=crate::pe32::api(dll,symbol)?;
        if !(11..=28).contains(&id){return None;}
        let k=id-11;let op=if k<16{k/2}else{k-8};
        return Some((id,(crate::live_registry::argc(op)*4)as u8));
    }
    if !dll.eq_ignore_ascii_case("kernel32.dll"){return None;}
    if let Some(i)=NAMES.iter().position(|&n|n==symbol){return Some((FIRST+i,STACK_BYTES[i]));}
    if let Some(i)=crate::pe32_critical::NAMES.iter().position(|&n|n==symbol){
        return Some((crate::pe32_critical::FIRST+i,crate::pe32_critical::STACK_BYTES[i]));
    }
    if let Some(i)=crate::pe32_fls::NAMES.iter().position(|&n|n==symbol){
        return Some((crate::pe32_fls::FIRST+i,crate::pe32_fls::STACK_BYTES[i]));
    }
    if let Some(i)=crate::pe32_heap::NAMES.iter().position(|&n|n==symbol){return Some((crate::pe32_heap::FIRST+i,crate::pe32_heap::STACK_BYTES[i]));}
    if let Some(i)=PROCESS_NAMES.iter().position(|&n|n==symbol){return Some((102+i,PROCESS_STACK[i]));}
    if let Some(i)=crate::pe32_modules::NAMES.iter().position(|&n|n==symbol){return Some((crate::pe32_modules::FIRST+i,crate::pe32_modules::STACK_BYTES[i]));}
    if let Some(i)=crate::pe32_srw::NAMES.iter().position(|&n|n==symbol){return Some((crate::pe32_srw::FIRST+i,4));}
    match symbol{
        "GetStartupInfoA"=>Some((127,4)),
        "GetStartupInfoW"=>Some((128,4)),
        "GetStdHandle"=>Some((129,4)),
        "GetACP"=>Some((130,0)),
        "GetOEMCP"=>Some((131,0)),
        "IsValidCodePage"=>Some((132,4)),
        "GetCPInfo"=>Some((133,8)),
        "IsDBCSLeadByteEx"=>Some((134,8)),
        "MultiByteToWideChar"=>Some((135,24)),
        "WideCharToMultiByte"=>Some((136,32)),
        "InitializeSListHead"=>Some((137,4)),
        "InterlockedPushEntrySList"=>Some((138,8)),
        "InterlockedPopEntrySList"=>Some((139,4)),
        "InterlockedFlushSList"=>Some((140,4)),
        "QueryDepthSList"=>Some((141,4)),
        "GetSystemTimePreciseAsFileTime"=>Some((142,4)),
        "InitializeConditionVariable"=>Some((143,4)),
        "WakeConditionVariable"=>Some((144,4)),
        "WakeAllConditionVariable"=>Some((145,4)),
        "SetUnhandledExceptionFilter"=>Some((146,4)),
        "SetDefaultDllDirectories"=>Some((147,4)),
        "GetVersionExA"=>Some((148,4)),
        "GetVersionExW"=>Some((149,4)),
        "GetProductInfo"=>Some((150,20)),
        "GetLogicalProcessorInformationEx"=>Some((151,12)),
        "InitOnceExecuteOnce"=>Some((152,16)),
        "CreateEventA"=>Some((64,16)),
        "CreateEventW"=>Some((65,16)),
        "SetEvent"=>Some((66,4)),
        "ResetEvent"=>Some((67,4)),
        "WaitForSingleObject"=>Some((54,8)),
        "IsWow64Process"=>Some((123,8)),
        "IsWow64Process2"=>Some((124,12)),
        "GetSystemInfo"=>Some((125,4)),
        "GetNativeSystemInfo"=>Some((126,4)),
        "GetProcessId"=>Some((63,4)),
        "GetExitCodeProcess"=>Some((62,8)),
        "ExitProcess"=>Some((0,4)),
        "FlsGetValue2"=>Some((114,4)),
        "GetProcAddress"=>Some((10,8)),
        "TlsAlloc"=>Some((5,0)),
        "TlsFree"=>Some((6,4)),
        "TlsSetValue"=>Some((7,8)),
        "TlsGetValue"=>Some((8,4)),
        "GetModuleHandleA"=>Some((9,4)),
        "VirtualAlloc"=>Some((29,16)),
        "VirtualFree"=>Some((30,12)),
        "VirtualProtect"=>Some((31,16)),
        "VirtualQuery"=>Some((32,12)),
        "GetCurrentProcessId"=>Some((1,0)),
        "GetCurrentThreadId"=>Some((4,0)),
        "GetLastError"=>Some((3,0)),
        "SetLastError"=>Some((2,4)),
        "GetCurrentThread"=>Some((57,0)),
        "GetCurrentProcess"=>Some((61,0)),
        _=>crate::pe32::api(dll,symbol).filter(|id|(33..=51).contains(id)).map(|id|(id,crate::x86_io::STACK_BYTES[id-29]))
    }
}
pub fn self_test()->bool{
    filetime(0,0)==Some(UNIX_FILETIME)&&filetime(1,1)==Some(UNIX_FILETIME+10_100_000)&&
    filetime(u64::MAX,0).is_none()&&filetime(0,u64::MAX).is_none()&&
    tick_count(429496730)==4&&import("KERNEL32.dll","GetSystemTimeAsFileTime")==Some((80,4))&&
    import("other.dll","GetTickCount").is_none()
}

// Windows PF_* numbers per the documented Win32 ABI. Only advertise features
// usable by the current 32-bit session, not all host CPUID bits.
// In particular AVX/XSAVE, FSGSBASE and Windows fast-fail are unavailable.
#[derive(Clone,Copy,Default)]
pub struct Features{
    pub edx:u32,pub ecx:u32,pub ext_edx:u32,pub leaf7_ebx:u32,pub leaf7_ecx:u32,
    pub cr0:u64,pub cr4:u64,pub efer:u64,pub mxcsr_mask:u32
}
impl Features{
    pub fn present(self,id:u32)->bool{
        let fpu=self.edx&1!=0&&self.cr0&((1<<2)|(1<<3))==0;
        let sse=fpu&&self.edx&(1<<24)!=0&&self.edx&(1<<25)!=0&&self.cr4&(1<<9)!=0;
        let sse2=sse&&self.edx&(1<<26)!=0;
        match id{
            2=>self.edx&(1<<8)!=0,
            3=>fpu&&self.edx&(1<<23)!=0,
            6=>sse,
            7=>fpu&&self.ext_edx&(1<<31)!=0,
            8=>self.edx&(1<<4)!=0&&self.cr4&(1<<2)==0,
            9=>self.edx&(1<<6)!=0&&self.cr4&(1<<5)!=0,
            10=>sse2,
            11=>sse&&self.mxcsr_mask&(1<<6)!=0,
            12=>self.ext_edx&(1<<20)!=0&&self.efer&(1<<11)!=0,
            13=>sse2&&self.ecx&1!=0,
            28=>self.ecx&(1<<30)!=0,
            32=>self.ext_edx&(1<<27)!=0&&self.cr4&(1<<2)==0,
            33=>self.leaf7_ecx&(1<<22)!=0,
            36=>sse2&&self.ecx&(1<<9)!=0,
            37=>sse2&&self.ecx&(1<<19)!=0,
            38=>sse2&&self.ecx&(1<<20)!=0,
            42=>self.leaf7_ebx&(1<<9)!=0,
            // No x87 software emulation, no 64-bit-only CMPXCHG16B in PE32,
            // no Windows fast-fail vector or extended xstate support.
            _=>false
        }
    }
}
pub fn feature_test()->bool{
    let none=Features::default();
    if (0..=64).any(|i|none.present(i)){return false;}
    let mut f=Features{edx:u32::MAX,ecx:u32::MAX,ext_edx:u32::MAX,leaf7_ebx:u32::MAX,leaf7_ecx:u32::MAX,
        cr0:0,cr4:(1<<5)|(1<<9),efer:1<<11,mxcsr_mask:0xffff};
    if [2,3,6,7,8,9,10,11,12,13,28,32,33,36,37,38,42].iter().any(|&i|!f.present(i))||
        [0,1,14,15,17,22,23,39,40,41,60,u32::MAX].iter().any(|&i|f.present(i)){return false;}
    f.cr4=1<<2;f.efer=0;f.mxcsr_mask=0;
    if [6,8,9,10,11,12,13,32,36,37,38].iter().any(|&i|f.present(i)){return false;}
    f.cr0=1<<2;!f.present(3)&&!f.present(7)&&f.present(2)
}

pub const PROCESS_NAMES:[&str;7]=["GetCommandLineA","GetCommandLineW","GetModuleFileNameA","GetModuleFileNameW","GetModuleHandleW","GetEnvironmentStringsW","FreeEnvironmentStringsW"];
pub const PROCESS_STACK:[u8;7]=[0,0,12,12,4,0,4];

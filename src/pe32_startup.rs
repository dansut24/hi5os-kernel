//! Clock ABI for native PE32 sessions. PIT-derived counters are 100 Hz;
// FILETIME is UTC boot RTC + elapsed ticks, not a precision or attested clock.
pub const FIRST:usize=80;
pub const STACK_BYTES:[u8;4]=[4,4,4,0];
pub const NAMES:[&str;4]=["GetSystemTimeAsFileTime","QueryPerformanceCounter","QueryPerformanceFrequency","GetTickCount"];
pub const FREQUENCY:u64=100;
const UNIX_FILETIME:u64=116444736000000000;
pub fn filetime(epoch:u64,ticks:u64)->Option<u64>{
    epoch.checked_mul(10_000_000)?.checked_add(UNIX_FILETIME)?.checked_add(ticks.checked_mul(100_000)?)
}
pub fn tick_count(ticks:u64)->u32{ticks.wrapping_mul(10)as u32}
pub fn import(dll:&str,symbol:&str)->Option<(usize,u8)>{
    if !dll.eq_ignore_ascii_case("kernel32.dll"){return None;}
    if let Some(i)=NAMES.iter().position(|&n|n==symbol){return Some((FIRST+i,STACK_BYTES[i]));}
    match symbol{
        "GetCurrentProcessId"=>Some((1,0)),
        "GetCurrentThreadId"=>Some((4,0)),
        "GetLastError"=>Some((3,0)),
        "SetLastError"=>Some((2,4)),
        "GetCurrentThread"=>Some((57,0)),
        "GetCurrentProcess"=>Some((61,0)),
        _=>None
    }
}
pub fn self_test()->bool{
    filetime(0,0)==Some(UNIX_FILETIME)&&filetime(1,1)==Some(UNIX_FILETIME+10_100_000)&&
    filetime(u64::MAX,0).is_none()&&filetime(0,u64::MAX).is_none()&&
    tick_count(429496730)==4&&import("KERNEL32.dll","GetSystemTimeAsFileTime")==Some((80,4))&&
    import("other.dll","GetTickCount").is_none()
}

//! Restricted PE32 image loader for the approved x86 fixture. No vendor execution.
use alloc::vec::Vec;
type R<T>=Result<T,&'static str>;
pub const IMAGE_LIMIT:usize=0x1c0000;
pub const SHIM:usize=IMAGE_LIMIT;
#[derive(Clone,Copy,Debug)]pub struct Section{pub va:usize,pub size:usize,pub attr:u32}
#[derive(Debug)]pub struct Image{pub entry:u32,pub size:usize,pub headers:usize,pub sections:Vec<Section>,pub relocs:usize,pub imports:usize,pub base:u32,pub export:(usize,usize)}
fn u16at(b:&[u8],i:usize)->R<u16>{Ok(u16::from_le_bytes(b.get(i..i.checked_add(2).ok_or("offset")?).ok_or("PE32 truncated")?.try_into().unwrap()))}
fn u32at(b:&[u8],i:usize)->R<u32>{Ok(u32::from_le_bytes(b.get(i..i.checked_add(4).ok_or("offset")?).ok_or("PE32 truncated")?.try_into().unwrap()))}
fn put(b:&mut[u8],i:usize,v:u32)->R<()>{b.get_mut(i..i.checked_add(4).ok_or("offset")?).ok_or("PE32 write range")?.copy_from_slice(&v.to_le_bytes());Ok(())}
fn span(sections:&[Section],headers:usize,off:usize,n:usize)->bool{off.checked_add(n).is_some_and(|z|z<=headers||sections.iter().any(|s|off>=s.va&&z<=s.va+s.size))}
fn str_at<'a>(b:&'a[u8],off:usize,sections:&[Section],headers:usize)->R<&'a str>{let mut end=off;for _ in 0..128{if !span(sections,headers,end,1){return Err("PE32 string unmapped");}if *b.get(end).ok_or("PE32 string range")?==0{return core::str::from_utf8(&b[off..end]).map_err(|_|"PE32 string encoding");}end+=1;}Err("PE32 string limit")}
pub fn api(dll:&str,name:&str)->Option<usize>{
    if dll.eq_ignore_ascii_case("advapi32.dll"){
        let n=name.strip_prefix('_').unwrap_or(name);let n=n.split('@').next()?;
        const NAMES:[&str;18]=["RegOpenKeyExA","RegOpenKeyExW","RegCreateKeyExA","RegCreateKeyExW","RegSetValueExA","RegSetValueExW","RegQueryValueExA","RegQueryValueExW","RegDeleteValueA","RegDeleteValueW","RegDeleteKeyA","RegDeleteKeyW","RegEnumKeyExA","RegEnumKeyExW","RegEnumValueA","RegEnumValueW","RegCloseKey","RegFlushKey"];
        return NAMES.iter().position(|v|*v==n).map(|i|11+i);
    }
    if dll.eq_ignore_ascii_case("msi.dll"){
        let n=name.strip_prefix('_').unwrap_or(name);let n=n.split('@').next()?;
        return ["MsiGetPropertyA","MsiGetPropertyW","MsiSetPropertyA","MsiSetPropertyW"].iter().position(|v|*v==n).map(|i|75+i);
    }
    if dll.eq_ignore_ascii_case("winmm.dll"){return matches!(name,"timeGetTime"|"_timeGetTime@0").then_some(153);}
    if dll.eq_ignore_ascii_case("bcryptprimitives.dll"){return matches!(name,"ProcessPrng"|"_ProcessPrng@8").then_some(115);}
    if !dll.eq_ignore_ascii_case("kernel32.dll"){return None;}Some(match name{
    "ExitProcess"|"_ExitProcess@4"=>0,"GetCurrentProcessId"|"_GetCurrentProcessId@0"=>1,
    "SetLastError"|"_SetLastError@4"=>2,"GetLastError"|"_GetLastError@0"=>3,
    "GetCurrentThreadId"|"_GetCurrentThreadId@0"=>4,"TlsAlloc"|"_TlsAlloc@0"=>5,"TlsFree"|"_TlsFree@4"=>6,"TlsSetValue"|"_TlsSetValue@8"=>7,"TlsGetValue"|"_TlsGetValue@4"=>8,"GetModuleHandleA"|"_GetModuleHandleA@4"=>9,"GetProcAddress"|"_GetProcAddress@8"=>10,
    "VirtualAlloc"|"_VirtualAlloc@16"=>29,
    "VirtualFree"|"_VirtualFree@12"=>30,
    "VirtualProtect"|"_VirtualProtect@16"=>31,
    "VirtualQuery"|"_VirtualQuery@12"=>32,
    "CreateFileA"|"_CreateFileA@28"=>33,
    "CreateFileW"|"_CreateFileW@28"=>34,
    "ReadFile"|"_ReadFile@20"=>35,
    "WriteFile"|"_WriteFile@20"=>36,
    "CloseHandle"|"_CloseHandle@4"=>37,
    "GetFileSize"|"_GetFileSize@8"=>38,
    "SetFilePointer"|"_SetFilePointer@16"=>39,
    "SetEndOfFile"|"_SetEndOfFile@4"=>40,
    "GetFileAttributesA"|"_GetFileAttributesA@4"=>41,
    "GetFileAttributesW"|"_GetFileAttributesW@4"=>42,
    "CreateDirectoryA"|"_CreateDirectoryA@8"=>43,
    "CreateDirectoryW"|"_CreateDirectoryW@8"=>44,
    "DeleteFileA"|"_DeleteFileA@4"=>45,
    "DeleteFileW"|"_DeleteFileW@4"=>46,
    "RemoveDirectoryA"|"_RemoveDirectoryA@4"=>47,
    "RemoveDirectoryW"|"_RemoveDirectoryW@4"=>48,
    "FlushFileBuffers"|"_FlushFileBuffers@4"=>49,
    "GetTempPathA"|"_GetTempPathA@8"=>50,
    "GetTempPathW"|"_GetTempPathW@8"=>51,
    "CreateThread"|"_CreateThread@24"=>52,
    "ExitThread"|"_ExitThread@4"=>53,
    "WaitForSingleObject"|"_WaitForSingleObject@8"=>54,
    "GetExitCodeThread"|"_GetExitCodeThread@8"=>55,
    "Sleep"|"_Sleep@4"=>56,
    "GetCurrentThread"|"_GetCurrentThread@0"=>57,
    "ResumeThread"|"_ResumeThread@4"=>58,
    "CreateProcessA"|"_CreateProcessA@40"=>59,
    "CreateProcessW"|"_CreateProcessW@40"=>60,
    "GetCurrentProcess"|"_GetCurrentProcess@0"=>61,
    "GetExitCodeProcess"|"_GetExitCodeProcess@8"=>62,
    "GetProcessId"|"_GetProcessId@4"=>63,
    "CreateEventA"|"_CreateEventA@16"=>64,
    "CreateEventW"|"_CreateEventW@16"=>65,
    "SetEvent"|"_SetEvent@4"=>66,
    "ResetEvent"|"_ResetEvent@4"=>67,
    "CreateMutexA"|"_CreateMutexA@12"=>68,
    "CreateMutexW"|"_CreateMutexW@12"=>69,
    "ReleaseMutex"|"_ReleaseMutex@4"=>70,
    "CreateSemaphoreA"|"_CreateSemaphoreA@16"=>71,
    "CreateSemaphoreW"|"_CreateSemaphoreW@16"=>72,
    "ReleaseSemaphore"|"_ReleaseSemaphore@12"=>73,
    "WaitForMultipleObjects"|"_WaitForMultipleObjects@16"=>74,
    "GetSystemTimeAsFileTime"|"_GetSystemTimeAsFileTime@4"=>80,
    "QueryPerformanceCounter"|"_QueryPerformanceCounter@4"=>81,
    "QueryPerformanceFrequency"|"_QueryPerformanceFrequency@4"=>82,
    "GetTickCount"|"_GetTickCount@0"=>83,
    "IsProcessorFeaturePresent"|"_IsProcessorFeaturePresent@4"=>84,
    "InitializeCriticalSection"|"_InitializeCriticalSection@4"=>85,
    "InitializeCriticalSectionAndSpinCount"|"_InitializeCriticalSectionAndSpinCount@8"=>86,
    "InitializeCriticalSectionEx"|"_InitializeCriticalSectionEx@12"=>87,
    "EnterCriticalSection"|"_EnterCriticalSection@4"=>88,
    "TryEnterCriticalSection"|"_TryEnterCriticalSection@4"=>89,
    "LeaveCriticalSection"|"_LeaveCriticalSection@4"=>90,
    "DeleteCriticalSection"|"_DeleteCriticalSection@4"=>91,
    "FlsAlloc"|"_FlsAlloc@4"=>92,
    "FlsFree"|"_FlsFree@4"=>93,
    "FlsGetValue"|"_FlsGetValue@4"=>94,
    "FlsSetValue"|"_FlsSetValue@8"=>95,
    "GetProcessHeap"|"_GetProcessHeap@0"=>96,
    "HeapAlloc"|"_HeapAlloc@12"=>97,
    "HeapFree"|"_HeapFree@12"=>98,
    "HeapReAlloc"|"_HeapReAlloc@16"=>99,
    "HeapSize"|"_HeapSize@12"=>100,
    "HeapValidate"|"_HeapValidate@12"=>101,
    "GetCommandLineA"|"_GetCommandLineA@0"=>102,
    "GetCommandLineW"|"_GetCommandLineW@0"=>103,
    "GetModuleFileNameA"|"_GetModuleFileNameA@12"=>104,
    "GetModuleFileNameW"|"_GetModuleFileNameW@12"=>105,
    "GetModuleHandleW"|"_GetModuleHandleW@4"=>106,
    "GetEnvironmentStringsW"|"_GetEnvironmentStringsW@0"=>107,
    "FreeEnvironmentStringsW"|"_FreeEnvironmentStringsW@4"=>108,
    "LoadLibraryA"|"_LoadLibraryA@4"=>109,
    "LoadLibraryW"|"_LoadLibraryW@4"=>110,
    "LoadLibraryExA"|"_LoadLibraryExA@12"=>111,
    "LoadLibraryExW"|"_LoadLibraryExW@12"=>112,
    "FreeLibrary"|"_FreeLibrary@4"=>113,
    "FlsGetValue2"|"_FlsGetValue2@4"=>114,
    "InitializeSRWLock"|"_InitializeSRWLock@4"=>116,
    "AcquireSRWLockExclusive"|"_AcquireSRWLockExclusive@4"=>117,
    "AcquireSRWLockShared"|"_AcquireSRWLockShared@4"=>118,
    "TryAcquireSRWLockExclusive"|"_TryAcquireSRWLockExclusive@4"=>119,
    "TryAcquireSRWLockShared"|"_TryAcquireSRWLockShared@4"=>120,
    "ReleaseSRWLockExclusive"|"_ReleaseSRWLockExclusive@4"=>121,
    "ReleaseSRWLockShared"|"_ReleaseSRWLockShared@4"=>122,
    "IsWow64Process"|"_IsWow64Process@8"=>123,
    "IsWow64Process2"|"_IsWow64Process2@12"=>124,
    "GetSystemInfo"|"_GetSystemInfo@4"=>125,
    "GetNativeSystemInfo"|"_GetNativeSystemInfo@4"=>126,
    "GetStartupInfoA"|"_GetStartupInfoA@4"=>127,
    "GetStartupInfoW"|"_GetStartupInfoW@4"=>128,
    "GetStdHandle"|"_GetStdHandle@4"=>129,
    "GetACP"|"_GetACP@0"=>130,
    "GetOEMCP"|"_GetOEMCP@0"=>131,
    "IsValidCodePage"|"_IsValidCodePage@4"=>132,
    "GetCPInfo"|"_GetCPInfo@8"=>133,
    "IsDBCSLeadByteEx"|"_IsDBCSLeadByteEx@8"=>134,
    "MultiByteToWideChar"|"_MultiByteToWideChar@24"=>135,
    "WideCharToMultiByte"|"_WideCharToMultiByte@32"=>136,
    "InitializeSListHead"|"_InitializeSListHead@4"=>137,
    "InterlockedPushEntrySList"|"_InterlockedPushEntrySList@8"=>138,
    "InterlockedPopEntrySList"|"_InterlockedPopEntrySList@4"=>139,
    "InterlockedFlushSList"|"_InterlockedFlushSList@4"=>140,
    "QueryDepthSList"|"_QueryDepthSList@4"=>141,
    "GetSystemTimePreciseAsFileTime"|"_GetSystemTimePreciseAsFileTime@4"=>142,
    "InitializeConditionVariable"|"_InitializeConditionVariable@4"=>143,
    "WakeConditionVariable"|"_WakeConditionVariable@4"=>144,
    "WakeAllConditionVariable"|"_WakeAllConditionVariable@4"=>145,
    "SetUnhandledExceptionFilter"|"_SetUnhandledExceptionFilter@4"=>146,
    "SetDefaultDllDirectories"|"_SetDefaultDllDirectories@4"=>147,
    "GetVersionExA"|"_GetVersionExA@4"=>148,
    "GetVersionExW"|"_GetVersionExW@4"=>149,
    "GetProductInfo"|"_GetProductInfo@20"=>150,
    "GetLogicalProcessorInformationEx"|"_GetLogicalProcessorInformationEx@12"=>151,
    "InitOnceExecuteOnce"|"_InitOnceExecuteOnce@16"=>152,
    _=>return None})}
#[derive(Clone,Copy)]pub enum Symbol<'a>{Name(&'a str),Ordinal(u16)}
pub fn declared_size(b:&[u8])->R<usize>{if b.get(..2)!=Some(b"MZ"){return Err("PE32 DOS header");}let p=u32at(b,60)?as usize;let n=u32at(b,p.checked_add(80).ok_or("PE32 offset")?)?as usize;if n==0||n>IMAGE_LIMIT||n%4096!=0{return Err("PE32 arena image size");}Ok(n)}
pub fn map(b:&[u8],out:&mut[u8],base:u32)->R<Image>{
    if base%0x200000!=0||out.len()<IMAGE_LIMIT{return Err("PE32 legacy arena alignment");}
    let mut seen=0u8;
    let r=map_module(b,out,base,false,|dll,s|{let Symbol::Name(n)=s else{return None;};let k=api(dll,n)?;if k>=4||seen&(1<<k)!=0{return None;}seen|=1<<k;Some(base+(SHIM+k*16)as u32)})?;
    if seen!=15{return Err("PE32 fixture import set mismatch");}Ok(r)
}
pub fn map_module(b:&[u8],out:&mut[u8],base:u32,dll:bool,mut resolve:impl FnMut(&str,Symbol<'_>)->Option<u32>)->R<Image>{
    if b.len()>IMAGE_LIMIT||base%4096!=0||base>=0x80000000||b.get(..2)!=Some(b"MZ"){return Err("PE32 bounds or DOS header");}
    let pe=u32at(b,60)? as usize;if b.get(pe..pe.checked_add(4).ok_or("offset")?)!=Some(b"PE\0\0")||u16at(b,pe+4)?!=0x14c{return Err("Not PE32 x86");}
    let n=u16at(b,pe+6)? as usize;let opt=pe+24;let opts=u16at(b,pe+20)? as usize;let flags=u16at(b,pe+22)?;
    if n==0||n>16||opts<224||flags&2==0||(flags&0x2000!=0)!=dll||u16at(b,opt)?!=0x10b{return Err("Unsupported PE32 executable");}
    let preferred=u32at(b,opt+28)?;let entry=u32at(b,opt+16)? as usize;let size=u32at(b,opt+56)? as usize;let headers=u32at(b,opt+60)? as usize;
    let st=opt+opts;
    if u32at(b,opt+32)?!=4096||u32at(b,opt+92)?!=16||size==0||size>IMAGE_LIMIT||size>out.len()||base.checked_add(size as u32).is_none_or(|v|v>0x80000000)||size%4096!=0||headers==0||headers>4096||headers>b.len()||st+n*40>headers||preferred.checked_add(size as u32).is_none(){return Err("PE32 image geometry");}
    let mut dirs=[(0usize,0usize);16];for(i,d)in dirs.iter_mut().enumerate(){*d=(u32at(b,opt+96+i*8)? as usize,u32at(b,opt+100+i*8)? as usize);if (d.0==0)!=(d.1==0){return Err("PE32 partial directory");}if d.0!=0&&!matches!(i,0|1|5|12){return Err("PE32 special directory unsupported");}}
    out[..size].fill(0);out[..headers].copy_from_slice(&b[..headers]);let mut sections:Vec<Section>=Vec::new();
    for i in 0..n{let p=st+i*40;let va=u32at(b,p+12)? as usize;let raw=u32at(b,p+16)? as usize;let file=u32at(b,p+20)? as usize;let v=u32at(b,p+8)? as usize;let attr=u32at(b,p+36)?;let bytes=v.max(raw);
        if va<4096||va%4096!=0||bytes==0||va.checked_add(bytes).is_none_or(|end|end>size)||attr&0xa0000000==0xa0000000||attr&0x40000000==0||raw!=0&&(file<headers||file.checked_add(raw).is_none_or(|z|z>b.len())){return Err("PE32 section geometry/permissions");}
        let rounded=bytes.div_ceil(4096)*4096;
        if sections.iter().any(|s|va<s.va+s.size.div_ceil(4096)*4096&&s.va<va+rounded){return Err("PE32 overlapping sections");}
        if raw!=0{out[va..va+raw].copy_from_slice(&b[file..file+raw]);}sections.push(Section{va,size:bytes,attr});
    }
    if !(dll&&entry==0)&&!sections.iter().any(|s|s.attr&0x20000000!=0&&entry>=s.va&&entry<s.va+s.size){return Err("PE32 entry not executable");}
    for &(o,z) in &dirs{if o!=0&&!span(&sections,headers,o,z){return Err("PE32 directory unmapped");}}
    let (rva,len)=dirs[5];if base!=preferred&&len==0{return Err("PE32 relocations required");}
    let mut relocs=Vec::new();let mut at=rva;
    while at<rva+len{if rva+len-at<8{return Err("PE32 relocation header");}let page=u32at(out,at)? as usize;let count=u32at(out,at+4)? as usize;
        if page%4096!=0||count<8||count%4!=0||at.checked_add(count).is_none_or(|z|z>rva+len){return Err("PE32 relocation block");}
        for k in (at+8..at+count).step_by(2){let r=u16at(out,k)?;if r>>12==0{continue;}if r>>12!=3{return Err("PE32 relocation type");}
            let p=page+(r as usize&4095);if relocs.len()>=4096||!span(&sections,headers,p,4)||p<headers||p<rva+len&&rva<p+4||relocs.iter().any(|&x|p<x+4&&x<p+4){return Err("PE32 relocation target");}
            let v=u32at(out,p)?;if v<preferred||v-preferred>=size as u32{return Err("PE32 relocation not image address");}
            relocs.push(p);
        }at+=count;
    }
    for &p in &relocs{let v=u32at(out,p)?;put(out,p,base.checked_add(v-preferred).ok_or("PE32 relocation overflow")?)?;}
    let (imp,len)=dirs[1];if len!=0&&(len<20||len%20!=0){return Err("PE32 import geometry");}let mut slots:Vec<(usize,u32)>=Vec::new();let mut terminated=len==0;
    for d in (imp..imp+len).step_by(20){let lookup=u32at(out,d)? as usize;let name=u32at(out,d+12)? as usize;let iat=u32at(out,d+16)? as usize;
        if out[d..d+20].iter().all(|v|*v==0){terminated=true;break;}
        if lookup==0||iat==0||name==0||u32at(out,d+4)?!=0||u32at(out,d+8)?!=0{return Err("PE32 import descriptor");}
        let dll=str_at(out,name,&sections,headers)?;
        let mut end=false;for j in 0..512{let l=lookup+j*4;let s=iat+j*4;if !span(&sections,headers,l,4)||!span(&sections,headers,s,4){return Err("PE32 thunk unmapped");}
            let v=u32at(out,l)? as usize;if v==0{end=true;break;}
            let sym=if v&0x80000000!=0{if v&0x7fff0000!=0{return Err("PE32 invalid ordinal");}Symbol::Ordinal(v as u16)}else{if !span(&sections,headers,v,2){return Err("PE32 import hint unmapped");}Symbol::Name(str_at(out,v+2,&sections,headers)?)};
            let addr=resolve(dll,sym).filter(|a|*a!=0&&*a<0x80000000).ok_or("PE32 unresolved import")?;
            if slots.len()>=1024||slots.iter().any(|&(x,_)|x==s)||s<headers{return Err("PE32 duplicate/too many import slots");}slots.push((s,addr));
        }if !end{return Err("PE32 unterminated import");}
    }
    if !terminated{return Err("PE32 unterminated imports");}
    for &(s,addr) in &slots{put(out,s,addr)?;}
    Ok(Image{entry:if entry==0{0}else{base+entry as u32},size,headers,sections,relocs:relocs.len(),imports:slots.len(),base,export:dirs[0]})
}

pub fn export(image:&Image,b:&[u8],symbol:Symbol<'_>)->R<u32>{
    let (at,len)=image.export;if len<40||!span(&image.sections,image.headers,at,len){return Err("PE32 export directory missing");}
    let first=u32at(b,at+16)?;let count=u32at(b,at+20)?as usize;let names=u32at(b,at+24)?as usize;
    let funcs=u32at(b,at+28)?as usize;let strs=u32at(b,at+32)?as usize;let ords=u32at(b,at+36)?as usize;
    if count==0||count>4096||names>count||!span(&image.sections,image.headers,funcs,count*4)||names!=0&&(!span(&image.sections,image.headers,strs,names*4)||!span(&image.sections,image.headers,ords,names*2)){return Err("PE32 export table bounds");}
    let index=match symbol{Symbol::Ordinal(n)=>(n as u32).checked_sub(first).ok_or("PE32 export ordinal")?as usize,Symbol::Name(n)=>{let mut found=None;for i in 0..names{let p=u32at(b,strs+i*4)?as usize;let name=str_at(b,p,&image.sections,image.headers)?;let idx=u16at(b,ords+i*2)?as usize;if idx>=count{return Err("PE32 export index");}if name==n{if found.is_some(){return Err("PE32 duplicate export");}found=Some(idx);}}found.ok_or("PE32 export not found")?}};
    if index>=count{return Err("PE32 export ordinal");}let rva=u32at(b,funcs+index*4)?as usize;
    if rva>=at&&rva<at+len{return Err("PE32 forwarded export unsupported");}
    if !image.sections.iter().any(|s|s.attr&0x20000000!=0&&rva>=s.va&&rva<s.va+s.size){return Err("PE32 export not executable");}
    image.base.checked_add(rva as u32).ok_or("PE32 export address overflow")
}

//! Sparse native PE32 image staging for the pinned embedded fixture only.
//! 256 MiB guest VA; preallocated resident pool; bounded polling reads from a verified disk source.
use alloc::{vec::Vec,alloc::{alloc_zeroed,dealloc,Layout}};
use core::{ptr,arch::asm};
use crate::{pe32_pages::{Image,Access,PAGE},platform,cpu,boot::BootInfo};
const WINDOW:u64=256*1024*1024;
const TABLES:usize=128;
const RESIDENT:usize=64;
const NX:u64=1<<63;
const FILE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-sparse.exe");
const VM_FILE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-sparse-vm.exe");
pub const DISK_FILE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-sparse-disk.exe");
struct DiskSource{fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,id:u32,len:u64}
static mut SOURCE:Option<DiskSource>=None;
const CHROME_META:&[u8]=include_bytes!("../target/hi5-fixture/chrome-entry.meta");
const CHROME_FULL_META:&[u8]=include_bytes!("../target/hi5-fixture/chrome-full.meta");
static mut CHROME_FULL:bool=false;
static mut CHROME:&'static [u8]=&[];
pub fn chrome_full_expected()->Option<(usize,[u8;32])>{
    if CHROME_FULL_META.len()!=36{return None;}
    let n=u32::from_le_bytes(CHROME_FULL_META[..4].try_into().ok()?)as usize;
    if n!=175186864+24{return None;}
    Some((n,CHROME_FULL_META[4..].try_into().ok()?))
}
pub fn chrome_full_available()->bool{unsafe{CHROME_FULL}}
pub fn chrome_expected()->Option<(usize,[u8;32])>{
    if CHROME_META.len()!=36{return None;}
    let n=u32::from_le_bytes(CHROME_META[..4].try_into().ok()?)as usize;
    if n==0||n>8*1024*1024{return None;}
    Some((n,CHROME_META[4..].try_into().ok()?))
}
// Called once before ExitBootServices, after exact length and SHA-256 verification.
// LoaderData pages are excluded from the kernel frame allocator.
pub unsafe fn set_chrome_boot_data(p:*const u8,n:usize){
    CHROME=core::slice::from_raw_parts(p,n);CHROME_FULL=n==175186864+24;
}
static mut CHROME_ACTIVE:bool=false;
static mut VM_FIXTURE:bool=false;
pub const CHROME_TRAP_COUNT:usize=512;
pub fn chrome_available()->bool{unsafe{!CHROME.is_empty()}}
fn pack_u32(p:usize)->R<u32>{let bytes=unsafe{CHROME};Ok(u32::from_le_bytes(bytes.get(p..p+4).ok_or("Chrome pack header")?.try_into().unwrap()))}
fn chrome_read(off:u64,b:&mut[u8])->R<()>{
    let end=off.checked_add(b.len()as u64).ok_or("Chrome pack overflow")?;
    let mut at=16usize;
    for _ in 0..pack_u32(12)?{
        let start=pack_u32(at)?as u64;let len=pack_u32(at+4)?as u64;at+=8;
        let next=at.checked_add(len as usize).ok_or("Chrome pack range")?;
        if off>=start&&end<=start+len{
            let i=at+(off-start)as usize;
            b.copy_from_slice(unsafe{CHROME}.get(i..i+b.len()).ok_or("Chrome pack truncated")?);return Ok(());
        }
        at=next;
    }Err("Chrome omitted file range")
}
static mut DYNAMIC:*mut u8=ptr::null_mut();
static mut CAP:usize=RESIDENT;
static mut DISK_READS:usize=0;
static mut DISK_BYTES:usize=0;
type R<T>=Result<T,&'static str>;
#[repr(C,align(4096))]struct Pool([u8;RESIDENT*PAGE]);
static mut POOL:Pool=Pool([0;RESIDENT*PAGE]);
static mut PT:[platform::Table;TABLES]=[const{platform::Table([0;512])};TABLES];
static mut BASE:u64=0;
static mut STATE:Option<Stage>=None;
static mut USED:usize=0;
static mut FAULTS:usize=0;
struct Stage{image:Image,patches:Vec<(u32,u32)>}
fn file_read(off:u64,b:&mut[u8])->R<()>{
    unsafe{if CHROME_ACTIVE{return chrome_read(off,b);}if let Some(s)=SOURCE.as_mut(){
        s.fs.read_at(&mut s.disk,s.id,off,b)?;
        DISK_READS+=1;DISK_BYTES+=b.len();return Ok(());
    }}

    let off=usize::try_from(off).map_err(|_|"PE32 file offset")?;
    let file=if unsafe{VM_FIXTURE}{VM_FILE}else{FILE};
    b.copy_from_slice(file.get(off..off.checked_add(b.len()).ok_or("PE32 file overflow")?).ok_or("PE32 source range")?);Ok(())
}
// Only borrow an unused virtual hole; never replace RAM, firmware code or framebuffer.
// Reserved/MMIO descriptors are not treated as usable memory; no MMIO in guest path.
pub fn select(info:&BootInfo){unsafe{
    for base in (0x80000000u64..0xf0000000).step_by(WINDOW as usize){
        let end=base+WINDOW;
        if info.framebuffer.is_some_and(|f|base<(f.base as u64).saturating_add(f.size as u64)&&(f.base as u64)<end){continue;}
        let mut safe=true;
        for off in (0..info.map_size).step_by(info.descriptor_size){
            let p=info.map.add(off);let kind=ptr::read_unaligned(p.cast::<u32>());
            let lo=ptr::read_unaligned(p.add(8).cast::<u64>());
            let pages=ptr::read_unaligned(p.add(24).cast::<u64>());
            let Some(hi)=pages.checked_mul(4096).and_then(|n|lo.checked_add(n))else{safe=false;break;};
            if base<hi&&lo<end&&!matches!(kind,0|11|12){safe=false;break;}
        }
        if safe{BASE=base;break;}
    }
}}
pub fn base()->u64{unsafe{BASE}}
fn read_rva(img:&Image,rva:u32,out:&mut[u8])->R<()>{
    let mut pos=0;let mut page=[0u8;PAGE];
    while pos<out.len(){
        let at=rva.checked_add(pos as u32).ok_or("PE32 RVA overflow")?;
        let start=at&!4095;let skip=(at-start)as usize;
        img.page(start,&mut page,file_read)?;
        let n=(PAGE-skip).min(out.len()-pos);
        out[pos..pos+n].copy_from_slice(&page[skip..skip+n]);pos+=n;
    }Ok(())
}
fn u32at(img:&Image,rva:u32)->R<u32>{let mut b=[0;4];read_rva(img,rva,&mut b)?;Ok(u32::from_le_bytes(b))}
fn stage(base:u32,shim:u32)->R<Stage>{
    let len=unsafe{if CHROME_ACTIVE{pack_u32(8)?as u64}else if VM_FIXTURE{VM_FILE.len()as u64}else{SOURCE.as_ref().map_or(FILE.len()as u64,|s|s.len)}};
    let img=Image::open(len,file_read)?;
    let chrome=unsafe{CHROME_ACTIVE};
    if img.plan.dll||img.plan.image as u64>WINDOW||img.plan.entry==0||
        (!chrome&&img.plan.image<176*1024*1024)||(chrome&&(img.plan.image!=175292416||img.plan.entry!=0x249cc0||img.plan.imports.len()!=436)){return Err("PE32 sparse image geometry");}
    // Reject unsupported directories rather than pretend they were initialized.
    for(i,d)in img.plan.dirs.iter().enumerate(){
        // The Chrome path is deliberately a raw entry diagnostic, not Windows loader initialization.
        if d.1!=0&&!(if chrome{matches!(i,0|1|2|4|5|6|9|10|12)}else{matches!(i,1|5|12)}){return Err("PE32 sparse unsupported directory");}
    }
    let (rva,len)=img.plan.dirs[5];if len==0||len>1024*1024{return Err("PE32 sparse relocations");}
    let end=rva.checked_add(len).ok_or("PE32 relocation overflow")?;
    let mut pos=rva;let mut patches=Vec::new();
    while pos<end{
        if end-pos<8{return Err("PE32 relocation header");}
        let page=u32at(&img,pos)?;let block=u32at(&img,pos+4)?;
        if page&4095!=0||block<8||block%4!=0||block>end-pos{return Err("PE32 relocation block");}
        for i in (8..block).step_by(2){
            let mut b=[0;2];read_rva(&img,pos+i,&mut b)?;let r=u16::from_le_bytes(b);
            if r>>12==0{continue;}if r>>12!=3{return Err("PE32 relocation type");}
            let target=page.checked_add((r&4095)as u32).ok_or("PE32 relocation target")?;
            if target.checked_add(4).is_none_or(|v|v>img.plan.image)||patches.len()>=65536||
                !img.plan.sections.iter().any(|s|target>=s.rva&&target+4<=s.rva+s.mapped){return Err("PE32 relocation range");}
            let value=u32at(&img,target)?;
            let offset=value.checked_sub(img.plan.preferred).filter(|v|*v<img.plan.image).ok_or("PE32 relocation address")?;
            patches.push((target,base.checked_add(offset).ok_or("PE32 relocation overflow")?));
        }
        pos+=block;
    }
    if patches.is_empty(){return Err("PE32 sparse no relocations");}
    for (index,i) in img.plan.imports.iter().enumerate(){
        if i.delayed||i.slot.checked_add(4).is_none_or(|v|v>img.plan.image){return Err("PE32 sparse unsupported import");}
        let id=if chrome{
            if index>=CHROME_TRAP_COUNT{return Err("Chrome trap slot limit");}index
        }else{
            if i.symbol.starts_with('#'){return Err("PE32 sparse ordinal");}
            crate::pe32::api(&i.dll,&i.symbol).filter(|v|matches!(*v,0|1)||unsafe{VM_FIXTURE}&&matches!(*v,3|31|32)).ok_or("PE32 sparse unresolved import")?
        };
        patches.push((i.slot,shim+(id*16)as u32));
    }
    if !chrome&&img.plan.imports.len()!=if unsafe{VM_FIXTURE}{5}else{2}{return Err("PE32 sparse fixture imports");}
    patches.sort_unstable_by_key(|v|v.0);
    if patches.windows(2).any(|w|w[0].0+4>w[1].0){return Err("PE32 sparse overlapping patches");}
    Ok(Stage{image:img,patches})
}
pub unsafe fn prepare_vm_fixture(shim:u32)->R<u64>{
    if STATE.is_some()||SOURCE.is_some()||CHROME_ACTIVE{return Err("Sparse VM fixture busy");}
    VM_FIXTURE=true;
    let r=prepare(shim);if r.is_err(){VM_FIXTURE=false;}r
}
pub unsafe fn prepare(shim:u32)->R<u64>{
    if BASE==0||STATE.is_some(){return Err("PE32 sparse VA unavailable");}
    let s=stage(BASE as u32,shim)?;
    let entry=BASE+s.image.plan.entry as u64;
    crate::serial::metric("H5K: PE32_SPARSE_IMAGE_BYTES=",s.image.plan.image as u64);
    crate::serial::metric("H5K: PE32_SPARSE_RELOCATIONS=",s.patches.len() as u64);
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,TABLES*512);
    ptr::write_bytes(ptr::addr_of_mut!(POOL).cast::<u8>(),0,RESIDENT*PAGE);
    USED=0;FAULTS=0;STATE=Some(s);Ok(entry)
}
// The diagnostic source must exactly match the build-pinned fixture. Do not authorize arbitrary code.
pub unsafe fn attach_disk(fs:crate::hi5fs::Fs,mut disk:crate::disk::Hi5Disk,id:u32)->R<()>{
    if STATE.is_some()||SOURCE.is_some()||BASE==0{return Err("PE32 disk source busy");}
    if !disk.paging_aperture_safe(BASE,WINDOW){return Err("PE32 disk MMIO overlaps aperture");}
    let e=fs.entry(id).ok_or("PE32 source missing")?;
    if e.dir||e.owner!=1||e.len as usize!=DISK_FILE.len(){return Err("PE32 disk fixture identity");}
    fs.verify_file(&mut disk,id)?;
    let mut b=[0u8;PAGE];
    for (i,expected) in DISK_FILE.chunks(PAGE).enumerate(){
        fs.read_at(&mut disk,id,(i*PAGE)as u64,&mut b[..expected.len()])?;
        if b[..expected.len()]!=*expected{return Err("PE32 disk fixture mismatch");}
    }
    // Select a RAM-scaled cap before entering the guest; never allocate in #PF.
    let cap=if crate::heap::capacity()>=512*1024*1024{4096}else{1024};
    let layout=Layout::from_size_align(cap*PAGE,PAGE).map_err(|_|"PE32 pool layout")?;
    let p=alloc_zeroed(layout);if p.is_null(){return Err("PE32 resident allocation");}
    if (p as u64).checked_add(layout.size()as u64).is_none_or(|v|v>0x1_0000_0000)||
        ((p as u64)<BASE+WINDOW&&BASE<(p as u64)+layout.size()as u64)||
        !(0..cap).all(|i|cpu::writable_identity(p as u64+(i*PAGE)as u64)){
        dealloc(p,layout);return Err("PE32 resident mapping");
    }
    DYNAMIC=p;CAP=cap;SOURCE=Some(DiskSource{fs,disk,id,len:DISK_FILE.len()as u64});Ok(())
}
pub unsafe fn prepare_chrome(shim:u32)->R<u64>{
    if STATE.is_some()||SOURCE.is_some()||CHROME_ACTIVE||!chrome_available()||CHROME.get(..8)!=Some(b"H5CHENT1"){return Err("Chrome startup pack unavailable");}
    let n=pack_u32(12)?;if n==0||n>32||pack_u32(8)?!=175186864{return Err("Chrome startup pack geometry");}
    let mut at=16usize;let mut prior=0u64;
    for _ in 0..n{let o=pack_u32(at)?as u64;let z=pack_u32(at+4)?as u64;at+=8;
        if z==0||o<prior||o+z>175186864{return Err("Chrome startup pack range");}
        prior=o+z;at=at.checked_add(z as usize).ok_or("Chrome startup pack overflow")?;
        if at>CHROME.len(){return Err("Chrome startup pack truncation");}
    }
    if at!=CHROME.len(){return Err("Chrome startup pack trailing bytes");}
    // Increase resident capacity independently of file backing. No allocation in #PF.
    let cap=if crate::heap::capacity()>=512*1024*1024{4096}else{1024};
    let layout=Layout::from_size_align(cap*PAGE,PAGE).map_err(|_|"Chrome pool layout")?;
    let p=alloc_zeroed(layout);if p.is_null(){return Err("Chrome resident allocation");}
    if (p as u64).checked_add(layout.size()as u64).is_none_or(|v|v>0x1_0000_0000)||
        ((p as u64)<BASE+WINDOW&&BASE<(p as u64)+layout.size()as u64)||
        !(0..cap).all(|i|cpu::writable_identity(p as u64+(i*PAGE)as u64)){
        dealloc(p,layout);return Err("Chrome resident mapping");
    }
    DYNAMIC=p;CAP=cap;CHROME_ACTIVE=true;
    let r=prepare(shim);
    if r.is_err(){CHROME_ACTIVE=false;}
    r
}
// Build a bounded initial-thread TLS template from the genuine PE directory.
// VA fields are read in the original preferred-base image; template relocation
// patches are applied before copying to private thread storage.
pub struct StaticTls{pub data:Vec<u8>,pub raw:usize,pub callbacks:Vec<u32>}
pub unsafe fn chrome_static_tls(limit:usize)->R<StaticTls>{
    if !CHROME_ACTIVE{return Err("PE32 TLS source unavailable");}
    let s=STATE.as_mut().ok_or("PE32 TLS stage unavailable")?;
    let img=&s.image;
    let (dir,size)=img.plan.dirs[9];
    if size<24{return Err("PE32 TLS directory missing or truncated");}
    let preferred=img.plan.preferred;
    let rva=|va:u32|va.checked_sub(preferred).filter(|&v|v<img.plan.image).ok_or("PE32 TLS VA");
    let start=u32at(img,dir)?;let end=u32at(img,dir+4)?;
    let raw=end.checked_sub(start).ok_or("PE32 TLS template range")? as usize;
    let zero=u32at(img,dir+16)? as usize;
    let total=raw.checked_add(zero).filter(|&v|v<=limit).ok_or("PE32 TLS template capacity")?;
    let alignment=(u32at(img,dir+20)?>>20)&15;
    if alignment>13{return Err("PE32 TLS alignment unsupported");}
    let mut data=alloc::vec![0u8;total.max(1)];
    if raw!=0{
        let at=rva(start)?;
        let stop=at.checked_add(raw as u32).filter(|&v|v<=img.plan.image).ok_or("PE32 TLS template image range")?;
        if !img.plan.sections.iter().any(|sec|at>=sec.rva&&stop<=sec.rva+sec.mapped&&sec.flags&0x40000000!=0){return Err("PE32 TLS template section");}
        read_rva(img,at,&mut data[..raw])?;
        for &(p,value) in &s.patches{
            if p<stop&&p+4>at{
                if p<at||p+4>stop{return Err("PE32 TLS partial relocation");}
                let off=(p-at)as usize;data[off..off+4].copy_from_slice(&value.to_le_bytes());
            }
        }
    }
    let index=rva(u32at(img,dir+8)?)?;
    if index&3!=0||!img.plan.sections.iter().any(|sec|index>=sec.rva&&index.checked_add(4).is_some_and(|e|e<=sec.rva+sec.mapped)&&sec.flags&0xc0000000==0xc0000000){return Err("PE32 TLS index not writable");}
    if s.patches.iter().any(|&(p,_)|p<index+4&&index<p+4){return Err("PE32 TLS index patch collision");}
    let mut callbacks=Vec::new();
    let cb=u32at(img,dir+12)?;
    if cb!=0{
        let list=rva(cb)?;let mut done=false;
        for i in 0..=32u32{
            let p=list.checked_add(i*4).ok_or("PE32 TLS callback range")?;
            if !img.plan.sections.iter().any(|sec|p>=sec.rva&&p.checked_add(4).is_some_and(|e|e<=sec.rva+sec.mapped)&&sec.flags&0x40000000!=0){return Err("PE32 TLS callback table");}
            let va=u32at(img,p)?;
            if va==0{done=true;break;}
            if i==32{return Err("PE32 TLS callback count");}
            let off=rva(va)?;
            if !img.plan.sections.iter().any(|sec|off>=sec.rva&&off<sec.rva+sec.mapped&&sec.flags&0x20000000!=0){return Err("PE32 TLS callback not executable");}
            callbacks.push((BASE as u32).checked_add(off).ok_or("PE32 TLS callback address")?);
        }
        if !done{return Err("PE32 TLS callback terminator");}
    }
    // Main image is the only real loaded PE module in this startup session.
    // Assign static index zero; the patch is applied when its page is mapped.
    s.patches.push((index,0));s.patches.sort_unstable_by_key(|v|v.0);
    crate::serial::metric("H5K: CHROME_STATIC_TLS_INDEX_RVA=",index as u64);
    crate::serial::metric("H5K: CHROME_STATIC_TLS_RAW_BYTES=",raw as u64);
    crate::serial::metric("H5K: CHROME_STATIC_TLS_ZERO_BYTES=",zero as u64);
    crate::serial::metric("H5K: CHROME_STATIC_TLS_CALLBACK_COUNT=",callbacks.len()as u64);
    Ok(StaticTls{data,raw,callbacks})
}
pub unsafe fn chrome_import(index:usize)->Option<(&'static str,&'static str)>{
    if !CHROME_ACTIVE{return None;}
    let i=STATE.as_ref()?.image.plan.imports.get(index)?;
    Some((i.dll.as_str(),i.symbol.as_str()))
}
pub unsafe fn chrome_executable(addr:u64)->bool{
    CHROME_ACTIVE&&addr.checked_sub(BASE).and_then(|v|u32::try_from(v).ok()).is_some_and(|v|STATE.as_ref().is_some_and(|s|s.image.access(v&!4095)==Ok(Access::ReadExecute)&&effective(v as usize/PAGE,Access::ReadExecute)==0x20))
}
pub unsafe fn reset_io_counts(){DISK_READS=0;DISK_BYTES=0;}
pub unsafe fn io_counts()->(usize,usize){(DISK_READS,DISK_BYTES)}
pub unsafe fn capacity()->usize{CAP}
pub unsafe fn table()->u64{ptr::addr_of!(PT)as u64}
pub unsafe fn resident()->usize{USED}
pub unsafe fn faults()->usize{FAULTS}
pub unsafe fn clear(){
    // Caller has restored kernel mappings; scrub every used physical page.
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,TABLES*512);
    ptr::write_bytes(ptr::addr_of_mut!(POOL).cast::<u8>(),0,RESIDENT*PAGE);
    if !DYNAMIC.is_null(){
        ptr::write_bytes(DYNAMIC,0,CAP*PAGE);
        dealloc(DYNAMIC,Layout::from_size_align_unchecked(CAP*PAGE,PAGE));
        DYNAMIC=ptr::null_mut();
    }
    SOURCE=None;CHROME_ACTIVE=false;VM_FIXTURE=false;CAP=RESIDENT;DISK_READS=0;DISK_BYTES=0;
    STATE=None;USED=0;FAULTS=0;
}
pub unsafe fn handle(addr:u64,error:u64)->bool{
    // Only user, not-present faults; never bypass present-page protection.
    if error&!0x16!=0||error&4==0||USED>=CAP{return false;}
    let Some(s)=STATE.as_ref()else{return false;};
    let Some(off)=addr.checked_sub(BASE).filter(|v|*v<s.image.plan.image as u64)else{return false;};
    let rva=(off as u32)&!4095;
    let Ok(access)=s.image.access(rva)else{return false;};
    if error&2!=0&&access!=Access::ReadWrite||error&16!=0&&access!=Access::ReadExecute{return false;}
    let pte=ptr::addr_of_mut!(PT).cast::<u64>().add(rva as usize/PAGE);
    if pte.read()!=0{return false;}
    let phys=if DYNAMIC.is_null(){ptr::addr_of_mut!(POOL).cast::<u8>()}else{DYNAMIC}.add(USED*PAGE);
    if !cpu::writable_identity(phys as u64){return false;}
    let page=&mut *phys.cast::<[u8;PAGE]>();
    if s.image.page(rva,page,file_read).is_err(){return false;}
    let end=rva+PAGE as u32;
    let first=s.patches.partition_point(|&(at,_)|at+4<=rva);
    for &(at,value) in &s.patches[first..]{
        if at>=end{break;}if at+4<=rva{continue;}
        let lo=at.max(rva);let hi=(at+4).min(end);
        page[(lo-rva)as usize..(hi-rva)as usize].copy_from_slice(&value.to_le_bytes()[(lo-at)as usize..(hi-at)as usize]);
    }
    let flags=match access{Access::Read=>5|NX,Access::ReadWrite=>7|NX,Access::ReadExecute=>5};
    pte.write(phys as u64|flags);asm!("invlpg [{}]",in(reg)(BASE+rva as u64),options(nostack,preserves_flags));
    USED+=1;FAULTS+=1;true
}

// API output buffers can cross pages. Check the complete range and permissions
// before materializing any missing page. Never expose supervisor-only backing.
// This entry is restricted to the already mapped pinned Chrome session.
pub unsafe fn chrome_writable(addr:u32,len:usize)->Option<*mut u8>{
    if !(CHROME_ACTIVE||VM_FIXTURE)||len==0||len>4096{return None;}
    let a=addr as u64;let end=a.checked_add(len as u64)?;
    let s=STATE.as_ref()?;
    if a<BASE||end>BASE+s.image.plan.image as u64{return None;}
    let first=((a-BASE)/PAGE as u64)as usize;
    let last=((end-1-BASE)/PAGE as u64)as usize;
    for i in first..=last{
        let original=s.image.access((i*PAGE)as u32).ok()?;
        if effective(i,original)!=4{return None;}
        let e=ptr::addr_of!(PT).cast::<u64>().add(i).read();
        if e!=0&&(e&7!=7||e&NX==0){return None;}
    }
    for i in first..=last{
        let e=ptr::addr_of!(PT).cast::<u64>().add(i).read();
        if e==0&&!handle(BASE+(i*PAGE)as u64,6){return None;}
        let e=ptr::addr_of!(PT).cast::<u64>().add(i).read();
        if e&7!=7||e&NX==0{return None;}
    }
    Some(a as *mut u8)
}

// The sparse image is one MEM_IMAGE allocation. Protection changes eagerly
// materialize only the requested pages (bounded by the resident pool).
// Page permissions, not guest-provided metadata, are authoritative.
unsafe fn effective(i:usize,initial:Access)->u32{
    let e=ptr::addr_of!(PT).cast::<u64>().add(i).read();
    if e==0{return original_protection(initial);}
    if e&5!=5{1}else if e&2!=0{4}else if e&NX==0{0x20}else{2}
}
fn original_protection(a:Access)->u32{match a{Access::Read=>2,Access::ReadWrite=>4,Access::ReadExecute=>0x20}}
fn protection_flags(p:u32)->u64{match p{1=>1|NX,2=>5|NX,4=>7|NX,0x20=>5,_=>0}}
fn permits(initial:Access,p:u32)->bool{
    match p{1|2=>true,4=>initial!=Access::ReadExecute,0x20=>initial==Access::ReadExecute,_=>false}
}
pub unsafe fn vm_protect(addr:u32,n:u32,p:u32,out:*mut u8)->Result<u32,u32>{
    if !(CHROME_ACTIVE||VM_FIXTURE)||n==0||!matches!(p,1|2|4|0x20){return Err(87);}
    let s=STATE.as_ref().ok_or(487u32)?;
    let lo=(addr as u64).checked_sub(BASE).ok_or(487u32)?;
    let hi=lo.checked_add(n as u64).filter(|&e|e<=s.image.plan.image as u64).ok_or(487u32)?;
    let first=lo as usize/PAGE;let last=(hi as usize-1)/PAGE;
    if last-first+1>CAP{return Err(8);}
    let mut missing=0;
    for i in first..=last{
        let rva=(i*PAGE)as u32;
        let original=s.image.access(rva).map_err(|_|487u32)?;
        // Omitted resources are not available in the Chrome startup pack.
        if CHROME_ACTIVE&&!CHROME_FULL&&s.image.plan.sections.iter().any(|v|v.name==".rsrc"&&rva>=v.rva&&rva<v.rva+v.mapped){return Err(487);}
        if !permits(original,p){return Err(87);}
        if ptr::addr_of!(PT).cast::<u64>().add(i).read()==0{missing+=1;}
    }
    if missing>CAP-USED{return Err(8);}
    let old=effective(first,s.image.access((first*PAGE)as u32).map_err(|_|487u32)?);
    // All range and access checks precede changes. A failed backing read
    // can leave newly resident pages with ORIGINAL protection only.
    for i in first..=last{
        if ptr::addr_of!(PT).cast::<u64>().add(i).read()==0&&!handle(BASE+(i*PAGE)as u64,4){return Err(8);}
    }
    ptr::write_unaligned(out.cast::<u32>(),old);
    for i in first..=last{
        let e=ptr::addr_of_mut!(PT).cast::<u64>().add(i);
        let phys=e.read()&0x000f_ffff_ffff_f000;
        e.write(phys|protection_flags(p));
        asm!("invlpg [{}]",in(reg)(BASE+(i*PAGE)as u64),options(nostack,preserves_flags));
    }
    Ok(1)
}
pub unsafe fn vm_query(addr:u32,out:*mut u8,n:u32)->Result<u32,u32>{
    if !(CHROME_ACTIVE||VM_FIXTURE)||n<28{return Err(87);}
    let s=STATE.as_ref().ok_or(487u32)?;
    let off=(addr as u64).checked_sub(BASE).filter(|&v|v<s.image.plan.image as u64).ok_or(487u32)?;
    let i=off as usize/PAGE;
    let initial=s.image.access((i*PAGE)as u32).map_err(|_|487u32)?;
    let p=effective(i,initial);
    let same=|j:usize|s.image.access((j*PAGE)as u32).ok().is_some_and(|a|a==initial&&effective(j,a)==p);
    let mut lo=i;let mut hi=i+1;
    while lo>0&&same(lo-1){lo-=1;}
    while hi<s.image.plan.image as usize/PAGE&&same(hi){hi+=1;}
    let words=[(BASE+(lo*PAGE)as u64)as u32,BASE as u32,original_protection(initial),((hi-lo)*PAGE)as u32,0x1000,p,0x1000000];
    for (j,v) in words.iter().enumerate(){ptr::write_unaligned(out.add(j*4).cast::<u32>(),*v);}
    Ok(28)
}

pub unsafe fn chrome_readable(addr:u32,len:usize)->Option<*const u8>{
    if !CHROME_ACTIVE||len==0||len>4096{return None;}
    let a=addr as u64;let end=a.checked_add(len as u64)?;
    let s=STATE.as_ref()?;
    if a<BASE||end>BASE+s.image.plan.image as u64{return None;}
    let first=((a-BASE)/PAGE as u64)as usize;let last=((end-1-BASE)/PAGE as u64)as usize;
    for i in first..=last{
        let original=s.image.access((i*PAGE)as u32).ok()?;
        if effective(i,original)==1{return None;}
    }
    for i in first..=last{
        let p=ptr::addr_of!(PT).cast::<u64>().add(i);
        if p.read()==0&&!handle(BASE+(i*PAGE)as u64,4){return None;}
        if p.read()&5!=5{return None;}
    }
    Some(a as *const u8)
}
pub unsafe fn full_resource_check()->R<()>{
    if !CHROME_FULL{return Ok(());}
    let s=STATE.as_ref().ok_or("Full installer state")?;
    let r=s.image.plan.sections.iter().find(|v|v.name==".rsrc").ok_or("Full installer resource section")?;
    if r.raw!=170415616{return Err("Full installer resource geometry");}
    let mut a=[0u8;PAGE];let mut b=[0u8;PAGE];
    // Check actual reconstructed first and final resource page against the
    // verified original file source. No vendor code is executed here.
    for off in [0,(r.raw-1)&!4095]{
        s.image.page(r.rva+off,&mut a,file_read)?;
        b.fill(0);let n=(r.raw-off).min(PAGE as u32)as usize;
        file_read((r.file+off)as u64,&mut b[..n])?;
        if a!=b{return Err("Full installer resource page mismatch");}
    }
    crate::serial::metric("H5K: CHROME_FULL_RESOURCE_BYTES=",r.raw as u64);
    crate::serial::line("H5K: CHROME_FULL_RESOURCE_SOURCE_OK");Ok(())
}


// Synchronously borrow the exact verified original full pack from a user
// workspace. No pointer to this temporary backing escapes the attempt.
pub unsafe fn with_full_pack<T>(pack:&[u8],run:impl FnOnce()->T)->R<T>{
    if STATE.is_some()||CHROME_ACTIVE||SOURCE.is_some(){return Err("Chrome runtime busy");}
    let (size,hash)=chrome_full_expected().ok_or("This build has no approved full installer identity")?;
    if pack.len()!=size||crate::update_sha::digest(pack)!=hash{return Err("Installer does not match the qualified Google payload");}
    let old=CHROME;let old_full=CHROME_FULL;
    CHROME=core::slice::from_raw_parts(pack.as_ptr(),pack.len());CHROME_FULL=true;
    let result=run();
    clear();CHROME=old;CHROME_FULL=old_full;
    Ok(result)
}

//! Bounded native PE32 VM/file services. Private RAM workspace, no native writeback.
use crate::trialfs::{Fs,Path};
use core::{ptr,slice};
pub const STACK_BYTES:[u8;23]=[16,12,16,12,28,28,20,20,4,8,16,4,4,4,8,8,4,4,4,4,4,8,8];
const START:usize=0x200000;
const END:usize=0x1000000;
const N:usize=(END-START)/4096;
const NX:u64=1<<63;
const INVALID:u32=u32::MAX;
type R<T>=Result<T,u32>;
type Guest=unsafe fn(u32,usize,bool)->Option<*mut u8>;
type Map=unsafe fn(usize,u64,bool);
static mut VM_FIRST:usize=0; // pages reserved for the independent startup heap
static mut OWNER:[u16;N]=[0;N];
static mut PROT:[u8;N]=[0;N]; // 0 reserved; other values committed
static mut INITIAL:[u8;N]=[0;N];
static mut FS:Fs=Fs::new();
static mut PERSIST:Option<crate::persistfs::Session<crate::disk::Hi5Disk>>=None;
pub unsafe fn reset(){PERSIST=None;VM_FIRST=0;OWNER.fill(0);PROT.fill(0);INITIAL.fill(0);FS.reset();let _=FS.mkdir(Path::parse(b"C:\\Temp").unwrap());}
// Preserve an attached persistent filesystem; only reset VM metadata.
pub unsafe fn startup_vm_reset(){
    VM_FIRST=(crate::pe32_heap::START+crate::pe32_heap::SIZE-START)/4096;
    OWNER.fill(0);PROT.fill(0);INITIAL.fill(0);
}
pub unsafe fn startup_vm_address(base:u32,a:u32)->bool{
    a.checked_sub(base).is_some_and(|off|(START+VM_FIRST*4096..END).contains(&(off as usize)))
}
pub unsafe fn vm_empty()->bool{OWNER.iter().all(|&v|v==0)}
pub unsafe fn attach_native(fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,folder:u32)->Result<usize,u32>{
    FS.mkdir(Path::parse(b"C:\\Documents").unwrap())?;
    FS.attach_native_large(fs,disk,folder)
}
pub unsafe fn attach_persistent(fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,root:u32,write:bool)->R<()>{
    if PERSIST.is_some(){return Err(5);}
    PERSIST=Some(crate::persistfs::Session::new(fs,disk,root,write)?);Ok(())
}
pub unsafe fn persistent_closed()->bool{PERSIST.as_ref().is_some_and(|s|s.closed())}
fn protection(v:u32)->R<u8>{match v{1|2|4|0x20=>Ok(v as u8),_=>Err(87)}}
fn flags(v:u8)->u64{match v{2=>5|NX,4=>7|NX,0x20=>5,_=>3|NX}}
fn address(base:u32,i:usize)->u32{base+START as u32+(i*4096)as u32}
unsafe fn index(base:u32,a:u32)->R<usize>{let off=a.checked_sub(base).ok_or(487u32)?as usize;if !(START+VM_FIRST*4096..END).contains(&off){return Err(487);}Ok((off-START)/4096)}
unsafe fn span(base:u32,a:u32,n:u32)->R<(usize,usize)>{
    if n==0{return Err(87);}let first=index(base,a)?;
    let last=index(base,a.checked_add(n-1).ok_or(487u32)?)?;
    Ok((first,last+1))
}
unsafe fn region(i:usize)->R<(usize,usize)>{let id=OWNER[i];if id==0{return Err(487);}let start=id as usize-1;let mut end=start;while end<N&&OWNER[end]==id{end+=1;}Ok((start,end))}
unsafe fn alloc(base:u32,a:u32,n:u32,ty:u32,p:u32,map:Map)->R<u32>{
    let p=protection(p)?;
    if n==0||!matches!(ty,0x1000|0x2000|0x3000){return Err(87);}
    let reserve=ty&0x2000!=0||a==0;
    let (lo,hi)=if reserve{
        let pages=(n as usize).div_ceil(4096);if pages>N-VM_FIRST{return Err(8);}
        let (lo,hi)=if a==0{
            let lo=(VM_FIRST..=N-pages).step_by(16).find(|&i|OWNER[i..i+pages].iter().all(|v|*v==0)).ok_or(8u32)?;(lo,lo+pages)
        }else{
            if a&0xffff!=0{return Err(487);}let (lo,hi)=span(base,a,n)?;
            if OWNER[lo..hi].iter().any(|v|*v!=0){return Err(487);}(lo,hi)
        };
        OWNER[lo..hi].fill((lo+1)as u16);INITIAL[lo..hi].fill(p);(lo,hi)
    }else{
        let (lo,hi)=span(base,a,n)?;let (_,end)=region(lo)?;if hi>end{return Err(487);}(lo,hi)
    };
    if ty&0x1000!=0{for i in lo..hi{if PROT[i]==0{map(START+i*4096,flags(p),true);PROT[i]=p;}}}
    Ok(address(base,lo))
}
unsafe fn free(base:u32,a:u32,n:u32,ty:u32,map:Map)->R<u32>{
    if a&0xfff!=0{return Err(487);}let i=index(base,a)?;let (lo,hi)=region(i)?;
    let (start,end)=match ty{
        0x8000 if i==lo&&n==0=>(lo,hi),
        0x4000 if n==0&&i==lo=>(lo,hi),
        0x4000 if n!=0=>{let (s,e)=span(base,a,n)?;if e>hi{return Err(487);}(s,e)},
        _=>return Err(87)
    };
    for j in start..end{if PROT[j]!=0{map(START+j*4096,3|NX,true);PROT[j]=0;}}
    if ty==0x8000{OWNER[lo..hi].fill(0);INITIAL[lo..hi].fill(0);}
    Ok(1)
}
unsafe fn output(g:Guest,a:u32,v:u32)->R<()>{let p=g(a,4,true).ok_or(87u32)?;ptr::write_unaligned(p.cast::<u32>(),v);Ok(())}
unsafe fn protect(base:u32,a:u32,n:u32,p:u32,out:u32,g:Guest,map:Map)->R<u32>{
    let p=protection(p)?;let (lo,hi)=span(base,a,n)?;let (_,end)=region(lo)?;
    if hi>end||PROT[lo..hi].contains(&0){return Err(487);}
    output(g,out,PROT[lo]as u32)?;
    for i in lo..hi{map(START+i*4096,flags(p),false);PROT[i]=p;}
    Ok(1)
}
unsafe fn query(base:u32,a:u32,out:u32,n:u32,g:Guest)->R<u32>{
    if n<28{return Err(87);}let i=index(base,a)?;let id=OWNER[i];let p=PROT[i];
    let mut lo=i;let mut hi=i+1;while lo>VM_FIRST&&OWNER[lo-1]==id&&PROT[lo-1]==p{lo-=1;}
    while hi<N&&OWNER[hi]==id&&PROT[hi]==p{hi+=1;}
    let v=[address(base,lo),if id==0{0}else{address(base,id as usize-1)},INITIAL[i]as u32,((hi-lo)*4096)as u32,if id==0{0x10000}else if p==0{0x2000}else{0x1000},p as u32,if id==0{0}else{0x20000}];
    let dst=g(out,28,true).ok_or(87u32)?;for(j,x)in v.iter().enumerate(){ptr::write_unaligned(dst.add(j*4).cast::<u32>(),*x);}
    Ok(28)
}
unsafe fn path(g:Guest,a:u32,wide:bool)->R<Path>{
    let mut b=[0u8;100];let step=if wide{2}else{1};
    for i in 0..b.len(){let p=g(a.checked_add((i*step)as u32).ok_or(87u32)?,step,false).ok_or(87u32)?;
        let c=if wide{ptr::read_unaligned(p.cast::<u16>())}else{*p as u16};
        if c==0{if PERSIST.is_some(){let raw=core::str::from_utf8(&b[..i]).map_err(|_|123u32)?;crate::wincompat::path(raw).map_err(|_|123u32)?;}return Path::parse(&b[..i]).ok_or(123);}if c>127{return Err(123);}b[i]=c as u8;}
    Err(123)
}
unsafe fn rw(g:Guest,a:&[u32;7],write:bool)->R<u32>{
    if a[4]!=0{return Err(50);}let count=g(a[3],4,true).ok_or(87u32)?;ptr::write_unaligned(count.cast::<u32>(),0);
    let n=a[2]as usize;if n>END{return Err(87);}
    let k=if n==0{
        if let Some(s)=PERSIST.as_mut(){if write{s.write(a[0]as u64,&[])}else{s.read(a[0]as u64,&mut [])}}
        else if write{FS.write(a[0]as u64,&[])}else{FS.read(a[0]as u64,&mut [])}
    }else{
        let p=g(a[1],n,!write).ok_or(87u32)?;
        if let Some(s)=PERSIST.as_mut(){if write{s.write(a[0]as u64,slice::from_raw_parts(p,n))}else{s.read(a[0]as u64,slice::from_raw_parts_mut(p,n))}}
        else if write{FS.write(a[0]as u64,slice::from_raw_parts(p,n))}else{FS.read(a[0]as u64,slice::from_raw_parts_mut(p,n))}
    }?;ptr::write_unaligned(count.cast::<u32>(),k as u32);Ok(1)
}
pub unsafe fn dispatch(id:u32,a:&[u32;7],base:u32,g:Guest,map:Map,mut error:impl FnMut(u32))->u32{
    // The foreground disk backend may wait on PIT completion; only IRQ0 is unmasked.
    // The timer handler does not schedule another task while running at CPL0.
    let disk_io=PERSIST.is_some()&&(33..=49).contains(&id);
    if disk_io{core::arch::asm!("sti",options(nostack));}
    let result=(||->R<u32>{match id{
        29=>alloc(base,a[0],a[1],a[2],a[3],map),
        30=>free(base,a[0],a[1],a[2],map),
        31=>protect(base,a[0],a[1],a[2],a[3],g,map),
        32=>query(base,a[0],a[1],a[2],g),
        33|34=>{if a[3]!=0||a[6]!=0||a[5]&!0x80!=0{return Err(50);}let p=path(g,a[0],id==34)?;let(h,e)=if let Some(s)=PERSIST.as_mut(){s.open(p,a[1],a[2],a[4])}else{FS.open(p,a[1],a[2],a[4])}?;error(e);Ok(h as u32)},
        35|36=>rw(g,a,id==36),
        37=>{if let Some(s)=PERSIST.as_mut(){s.close(a[0]as u64)}else{FS.close(a[0]as u64)}?;Ok(1)},
        38=>{if a[1]!=0{g(a[1],4,true).ok_or(87u32)?;}let n=if let Some(s)=PERSIST.as_ref(){s.size(a[0]as u64)}else{FS.size(a[0]as u64)}?;if a[1]!=0{output(g,a[1],0)?;}Ok(n)},
        39=>{let off=if a[2]==0{a[1]as i32 as i64}else{let p=g(a[2],4,true).ok_or(87u32)?;((ptr::read_unaligned(p.cast::<u32>())as i32 as i64)<<32)|a[1]as i64};
            let n=if let Some(s)=PERSIST.as_mut(){s.seek(a[0]as u64,off,a[3])}else{FS.seek(a[0]as u64,off,a[3])}?;if a[2]!=0{output(g,a[2],0)?;}Ok(n)},
        40=>{if let Some(s)=PERSIST.as_mut(){s.truncate(a[0]as u64)}else{FS.truncate(a[0]as u64)}?;Ok(1)},
        41|42=>{let p=path(g,a[0],id==42)?;if let Some(s)=PERSIST.as_ref(){s.attrs(p)}else{FS.attrs(p)}},
        43|44=>{if a[1]!=0{return Err(50);}let p=path(g,a[0],id==44)?;if let Some(s)=PERSIST.as_mut(){s.mkdir(p)}else{FS.mkdir(p)}?;Ok(1)},
        45|46=>{let p=path(g,a[0],id==46)?;if let Some(s)=PERSIST.as_mut(){s.remove(p,false)}else{FS.delete(p)}?;Ok(1)},
        47|48=>{let p=path(g,a[0],id==48)?;if let Some(s)=PERSIST.as_mut(){s.remove(p,true)}else{FS.rmdir(p)}?;Ok(1)},
        49=>{if let Some(s)=PERSIST.as_mut(){s.flush(a[0]as u64)?;}else{FS.handle_info(a[0]as u64)?;}Ok(1)},
        50|51=>{let b=b"C:\\Temp\\\0";if a[0]<b.len()as u32{return Ok(b.len()as u32);}let step=if id==51{2}else{1};
            let p=g(a[1],b.len()*step,true).ok_or(87u32)?;for(i,v)in b.iter().enumerate(){if step==2{ptr::write_unaligned(p.add(i*2).cast::<u16>(),*v as u16);}else{*p.add(i)=*v;}}Ok((b.len()-1)as u32)},
        _=>Err(120)
    }})();
    if disk_io{core::arch::asm!("cli",options(nostack));}
    match result{Ok(v)=>v,Err(e)=>{error(e);if matches!(id,33|34|38|39|41|42){INVALID}else{0}}}
}

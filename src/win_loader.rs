//! Bounded PE64 page/IAT preparation for the scheduled fixture.
//! Explicit resolver; reject unknown imports, TLS, delay imports and DLLs.
//! No arbitrary executable admission or vendor-specific assumptions.
use alloc::vec::Vec;
use crate::{compat_families::ScheduledApi,pe64_pages::{Plan,Patch,Access}};
pub const BASE:u64=0x1_0001_0000;
pub const STUB:u64=0x1_0000_e000;
const MAX_PAGES:usize=128;
pub const FIXTURE:&[u8]=include_bytes!("../target/hi5-fixture/win-scheduled.exe");
pub struct Image{pub plan:Plan,pub pages:Vec<(u32,Access,[u8;4096])>,pub data_rva:u32}
pub fn prepare(raw:&[u8])->Result<Image,&'static str>{
    let read=|off:u64,out:&mut[u8]|->Result<(),&'static str>{
        let start=usize::try_from(off).map_err(|_|"scheduled PE offset")?;
        let end=start.checked_add(out.len()).ok_or("scheduled PE overflow")?;
        out.copy_from_slice(raw.get(start..end).ok_or("scheduled PE bounds")?);Ok(())
    };
    let plan=Plan::open(raw.len()as u64,read)?;
    if plan.dll||plan.size as usize>MAX_PAGES*4096||plan.dirs[9]!=(0,0)||plan.dirs[13]!=(0,0){return Err("scheduled PE unsupported geometry");}
    let data_rva=plan.sections.iter().find(|s|s.flags&0xa0000000==0x80000000&&s.span>=8).ok_or("scheduled PE data")?.rva;
    let mut bindings=Vec::new();let mut invalid=false;
    let report=crate::imports::inspect_slots(raw,|dll,s,slot|{
        if slot%8!=0||!plan.sections.iter().any(|s|s.flags&0x40000000!=0&&s.flags&0x20000000==0&&slot>=s.rva&&slot.checked_add(8).is_some_and(|e|e<=s.rva+s.raw)){invalid=true;return;}
        let crate::imports::Symbol::Name(name)=s else{invalid=true;return;};
        let Some(api)=ScheduledApi::resolve(dll,name)else{invalid=true;return;};
        if bindings.len()>=128{invalid=true;return;}
        bindings.push(Patch{rva:slot,value:STUB+api.index()as u64*16});
    })?;
    if invalid||report.delayed||report.functions as usize!=bindings.len(){return Err("scheduled PE unresolved import");}
    bindings.sort_unstable_by_key(|p|p.rva);
    let mut reloc=plan.relocations(BASE,read)?;
    reloc.retain(|p|bindings.binary_search_by_key(&p.rva,|b|b.rva).is_err());
    let patches=plan.merge_patches(reloc,&bindings)?;
    let mut pages=Vec::new();pages.try_reserve_exact(plan.size as usize/4096).map_err(|_|"scheduled PE page memory")?;
    for rva in (0..plan.size).step_by(4096){
        if plan.access(rva).is_err(){continue;}
        let mut bytes=[0;4096];let access=plan.relocated_page(rva,&mut bytes,&patches,read)?;
        pages.push((rva,access,bytes));
    }
    if !pages.iter().any(|(r,a,_)|*r==data_rva&&*a==Access::ReadWrite){return Err("scheduled PE writable data absent");}
    Ok(Image{plan,pages,data_rva})
}
pub fn self_test()->bool{
    let Ok(i)=prepare(FIXTURE)else{return false;};
    !i.pages.is_empty()&&i.plan.entry!=0&&i.pages.iter().any(|(r,a,_)|*r==(i.plan.entry&!4095)&&*a==Access::ReadExecute)&&prepare(&FIXTURE[..64]).is_err()
}

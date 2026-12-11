//! Explicit implementation-specific Win32 import catalogues, not blanket DLL claims.
use alloc::{string::String,vec::Vec};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum ScheduledApi{ThreadId,Sleep,ExitThread}
impl ScheduledApi{
    pub fn resolve(module:&str,symbol:&str)->Option<Self>{
        if !module.eq_ignore_ascii_case("kernel32.dll")&&!module.eq_ignore_ascii_case("kernelbase.dll"){return None;}
        match symbol{"GetCurrentThreadId"=>Some(Self::ThreadId),"Sleep"=>Some(Self::Sleep),"ExitThread"=>Some(Self::ExitThread),_=>None}
    }
    pub fn index(self)->usize{match self{Self::ThreadId=>0,Self::Sleep=>1,Self::ExitThread=>2}}
    pub fn from_index(i:usize)->Option<Self>{match i{0=>Some(Self::ThreadId),1=>Some(Self::Sleep),2=>Some(Self::ExitThread),_=>None}}
}
#[derive(Debug)]pub struct Inventory{pub total:usize,pub supported:usize,pub missing:Vec<(String,String)>}
pub fn inventory(raw:&[u8],mut supports:impl FnMut(&str,&str)->bool)->Result<Inventory,&'static str>{
    let mut out=Inventory{total:0,supported:0,missing:Vec::new()};
    let mut add=|dll:&str,s:crate::imports::Symbol<'_>,_slot:u32|{
        let name=match s{crate::imports::Symbol::Name(v)=>String::from(v),crate::imports::Symbol::Ordinal(v)=>alloc::format!("#{}",v)};
        out.total+=1;if supports(dll,&name){out.supported+=1;}else{out.missing.push((dll.to_ascii_lowercase(),name));}
    };
    crate::imports::inspect_slots(raw,&mut add)?;crate::imports::delay_slots(raw,&mut add)?;
    out.missing.sort_unstable();out.missing.dedup();Ok(out)
}
pub fn self_test(raw:&[u8])->bool{
    let Ok(i)=inventory(raw,|d,n|ScheduledApi::resolve(d,n).is_some())else{return false;};
    let Ok(denied)=inventory(raw,|_,_|false)else{return false;};
    i.total==3&&i.supported==3&&i.missing.is_empty()&&denied.missing.len()==3&&ScheduledApi::resolve("user32.dll","Sleep").is_none()&&ScheduledApi::resolve("kernel32.dll","sleep").is_none()
}

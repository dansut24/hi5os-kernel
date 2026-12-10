//! Native MSI Type 1 action session, intentionally restricted to a pinned profile.
use alloc::{string::String,vec::Vec};
use core::ptr;
use crate::{msi_file::{self,Source},msi_actions};
pub const HANDLE:u32=0x65001;
pub const STACK_BYTES:[u8;4]=[16,16,12,12];
pub type Properties=Vec<(String,String)>;
type R<T>=Result<T,&'static str>;
type Guest=unsafe fn(u32,usize,bool)->Option<*mut u8>;
pub struct Session{props:Properties}
impl Session{
    pub fn new(props:Properties)->Self{Self{props}}
    pub fn finish(self)->Properties{self.props}
    fn get(&self,k:&str)->&str{self.props.iter().find(|(n,_)|n==k).map_or("",|(_,v)|v.as_str())}
    fn set(&mut self,k:String,v:String)->Result<(),u32>{
        if matches!(k.as_str(),"HI5PROFILE"|"ProductName"|"ProductCode"|"MODE"){return Err(5);}
        if let Some((_,old))=self.props.iter_mut().find(|(n,_)|*n==k){*old=v;return Ok(());}
        if self.props.len()>=32{return Err(8);}self.props.push((k,v));Ok(())
    }
}
fn key(k:&str)->bool{!k.is_empty()&&k.len()<=64&&k.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'_')}
unsafe fn string(g:Guest,a:u32,wide:bool,limit:usize)->Option<String>{
    let step=if wide{2}else{1};let mut v=String::new();
    for i in 0..=limit{let p=g(a.checked_add((i*step)as u32)?,step,false)?;let c=if wide{ptr::read_unaligned(p.cast::<u16>())}else{*p as u16};if c==0{return Some(v);}if i==limit||!(32..127).contains(&c){return None;}v.push(c as u8 as char);}None
}
pub unsafe fn call(s:&mut Session,id:u32,a:&[u32;4],g:Guest)->u32{
    if a[0]!=HANDLE{return 6;}
    let wide=id==76||id==78;
    let Some(k)=string(g,a[1],wide,64).filter(|v|key(v))else{return 87;};
    if id==77||id==78{
        let v=if a[2]==0{String::new()}else{let Some(v)=string(g,a[2],wide,1024)else{return 87;};v};
        return s.set(k,v).err().unwrap_or(0);
    }
    let value=s.get(&k).as_bytes();
    let Some(n)=g(a[3],4,true)else{return 87;};
    let cap=ptr::read_unaligned(n.cast::<u32>())as usize;
    if cap>4096{return 87;}
    let step=if wide{2}else{1};
    let out=if cap==0{None}else{let Some(p)=g(a[2],cap*step,true)else{return 87;};Some(p)};
    if let Some(p)=out{let count=value.len().min(cap-1);for(i,&c)in value[..count].iter().enumerate(){if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),c as u16);}else{*p.add(i)=c;}}
        if wide{ptr::write_unaligned(p.add(count*2).cast::<u16>(),0);}else{*p.add(count)=0;}}
    ptr::write_unaligned(n.cast::<u32>(),value.len()as u32);
    if value.len()>=cap&&!(cap==0&&value.is_empty()){234}else{0}
}
pub struct Bytes<'a>(pub &'a[u8]);
impl Source for Bytes<'_>{
    fn len(&self)->u64{self.0.len()as u64}
    fn read_at(&mut self,o:u64,b:&mut[u8])->R<()>{let at=usize::try_from(o).map_err(|_|"MSI offset")?;let end=at.checked_add(b.len()).ok_or("MSI range")?;b.copy_from_slice(self.0.get(at..end).ok_or("MSI range")?);Ok(())}
}
pub struct NativePlan{pub props:Properties,pub dll:Vec<u8>,pub target:String}
pub fn plan(src:&mut impl Source,approved:&[u8])->R<NativePlan>{
    let inv=msi_file::inventory(src)?;let p=msi_actions::inventory(&inv)?;
    if p.property("HI5PROFILE")!=Some("NativeAction1")||p.actions.len()!=1||p.steps.len()!=1||p.binary.len()!=1||inv.payloads.len()!=1||
        p.properties.len()>32||p.properties.iter().any(|(k,v)|!key(k)||v.len()>1024||!v.bytes().all(|b|(32..127).contains(&b))){return Err("Unsupported native MSI profile");}
    if inv.tables.iter().any(|t|!matches!(t.name.as_str(),"_Tables"|"_Columns"|"_StringPool"|"_StringData"|"Property"|"CustomAction"|"InstallExecuteSequence"|"Binary")){return Err("Unsupported native MSI table");}
    let a=&p.actions[0];let step=&p.steps[0];
    if a.ty!=1||a.extended!=0||a.source!=p.binary[0]||a.target!="Hi5Action"||step.action!=a.name||!step.condition.is_empty()||step.sequence<=0{return Err("Unsupported native MSI action");}
    let payload=&inv.payloads[0];if payload.name!=alloc::format!("Binary.{}",a.source)||payload.bytes!=approved.len()as u64||payload.bytes>1024*1024{return Err("Unapproved MSI binary size");}
    let mut dll=alloc::vec![0;payload.bytes as usize];payload.read(0,&mut dll,|o,b|src.read_at(o,b))?;
    if dll!=approved{return Err("Unapproved native action binary");}
    Ok(NativePlan{props:p.properties,dll,target:a.target.clone()})
}

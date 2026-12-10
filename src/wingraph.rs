//! Inert PE64 dependency graph: resolve app-local exports, never execute.
use alloc::{string::String,vec,vec::Vec};
use crate::{compat,imports,pegraph,relocate};
type R<T>=Result<T,&'static str>;
const BASE:u64=0x1_2000_0000;
const LIMIT:usize=16*1024*1024;
#[derive(Clone)]enum Sym{Name(String),Ordinal(u16)}
impl Sym{fn borrowed(&self)->imports::Symbol<'_>{match self{Self::Name(n)=>imports::Symbol::Name(n),Self::Ordinal(n)=>imports::Symbol::Ordinal(*n)}}}
struct Import{module:String,symbol:Sym,slot:usize}
struct Module{name:String,base:u64,image:Vec<u8>,imports:Vec<Import>}
#[derive(Debug)]pub struct Report{pub modules:usize,pub local_links:usize,pub system_links:usize,pub image_bytes:usize}
fn dll_name(s:&str)->bool{s.len()<=64&&s.to_ascii_lowercase().ends_with(".dll")&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))&&!s.starts_with('.')}
fn load(name:String,raw:&[u8],index:usize,dll:bool,remaining:usize)->R<Module>{
    if compat::classify(raw)!=compat::Kind::Pe64||!pegraph::no_special_dirs(raw){return Err("Unsupported PE64, TLS or delay-import layout");}
    if dll&&pegraph::entry(raw)!=Some(0){return Err("DLL initialisation not supported in graph");}
    let pe=u32::from_le_bytes(raw[60..64].try_into().unwrap())as usize;
    let size=u32::from_le_bytes(raw[pe+24+56..pe+24+60].try_into().unwrap())as usize;
    if size>remaining||size>8*1024*1024||size==0{return Err("Dependency image budget exceeded");}
    let base=BASE+index as u64*0x0100_0000;
    let mut image=vec![0;size];let mut seen=vec![0;size.div_ceil(8)];
    let result=if dll{relocate::map_dll(raw,&mut image,&mut seen,base)}else{relocate::map_at(raw,&mut image,&mut seen,Some(base))}?;
    let mut list=Vec::new();let mut valid=true;
    let r=imports::inspect_slots(raw,|m,s,slot|{
        if !dll_name(m)||slot as usize%8!=0||slot as usize+8>result.size||list.len()>=512||list.iter().any(|i:&Import|i.slot==slot as usize){valid=false;return;}
        let symbol=match s{imports::Symbol::Name(n)=>Sym::Name(String::from(n)),imports::Symbol::Ordinal(n)=>Sym::Ordinal(n)};
        list.push(Import{module:m.to_ascii_lowercase(),symbol,slot:slot as usize});
    })?;
    if !valid||r.delayed{return Err("Unsupported or duplicate import slots");}
    Ok(Module{name,base,image,imports:list})
}
pub fn inspect(exe:&[u8],mut fetch:impl FnMut(&str)->R<Vec<u8>>)->R<Report>{
    let mut modules=vec![load(String::from("<exe>"),exe,0,false,LIMIT)?];let mut total=modules[0].image.len();
    let mut links=0;let mut systems=0;let mut i=0;let mut patches=Vec::new();
    while i<modules.len(){
        let list=core::mem::take(&mut modules[i].imports);
        for imp in list{
            if links+systems>=512{return Err("Dependency import budget exceeded");}
            if crate::trial::known_system_module(&imp.module){
                if !crate::trial::known_system_api(&imp.module,imp.symbol.borrowed()){return Err("Unimplemented system API in dependency graph");}
                systems+=1;continue; // Native trampoline binding is not part of inert graph.
            }
            let target=if let Some(n)=modules.iter().position(|m|m.name==imp.module){n}else{
                if modules.len()>=8{return Err("Dependency module limit");}
                let raw=fetch(&imp.module)?;let n=modules.len();let m=load(imp.module.clone(),&raw,n,true,LIMIT-total)?;total+=m.image.len();modules.push(m);n
            };
            let m=&modules[target];let rva=pegraph::export(&m.image,imp.symbol.borrowed()).ok_or("DLL export missing or unsupported forwarder")?;
            let addr=m.base+rva as u64;
            patches.push((i,imp.slot,addr));links+=1;
        }i+=1;
    }for (m,slot,addr) in patches{modules[m].image[slot..slot+8].copy_from_slice(&addr.to_le_bytes());}Ok(Report{modules:modules.len(),local_links:links,system_links:systems,image_bytes:total})
}

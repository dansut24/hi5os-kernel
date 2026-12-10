//! Read-only bounded, file-backed PE32 layout/import plan. Not a runnable image.
use alloc::{vec::Vec,string::String};
type R<T>=Result<T,&'static str>;
const LIMIT:u64=256*1024*1024;
#[derive(Debug)]pub struct Section{pub name:String,pub rva:u32,pub mapped:u32,pub raw:u32,pub file:u32,pub flags:u32}
#[derive(Debug)]pub struct Import{pub dll:String,pub symbol:String,pub slot:u32,pub delayed:bool}
#[derive(Debug)]pub struct Plan{pub image:u32,pub entry:u32,pub preferred:u32,pub dll:bool,pub sections:Vec<Section>,pub dirs:[(u32,u32);16],pub imports:Vec<Import>,pub resource_bytes:u32,pub eager_bytes:u64}
fn w(b:&[u8],p:usize)->u16{u16::from_le_bytes(b[p..p+2].try_into().unwrap())}
fn d(b:&[u8],p:usize)->u32{u32::from_le_bytes(b[p..p+4].try_into().unwrap())}
fn checked_read(len:u64,read:&mut impl FnMut(u64,&mut[u8])->R<()>,off:u64,b:&mut[u8])->R<()>{
    if off.checked_add(b.len()as u64).is_none_or(|e|e>len){return Err("PE32 file range");}read(off,b)
}
fn backing(s:&[Section],headers:u32,rva:u32,n:u32)->R<(u64,u32)>{
    let end=rva.checked_add(n).ok_or("PE32 RVA overflow")?;
    if end<=headers{return Ok((rva as u64,headers-rva));}
    let sec=s.iter().find(|v|rva>=v.rva&&end<=v.rva+v.raw).ok_or("PE32 RVA not file backed")?;
    Ok(((sec.file+rva-sec.rva)as u64,sec.rva+sec.raw-rva))
}
fn read_rva(len:u64,read:&mut impl FnMut(u64,&mut[u8])->R<()>,s:&[Section],h:u32,rva:u32,b:&mut[u8])->R<()>{
    let (off,_)=backing(s,h,rva,b.len()as u32)?;checked_read(len,read,off,b)
}
fn name(len:u64,read:&mut impl FnMut(u64,&mut[u8])->R<()>,s:&[Section],h:u32,rva:u32)->R<String>{
    let(off,avail)=backing(s,h,rva,1)?;let n=avail.min(256)as usize;let mut b=[0u8;256];checked_read(len,read,off,&mut b[..n])?;
    let z=b[..n].iter().position(|v|*v==0).ok_or("PE32 unterminated name")?;
    if z==0||b[..z].iter().any(|v|!(33..127).contains(v)){return Err("PE32 invalid import name");}
    Ok(String::from(core::str::from_utf8(&b[..z]).map_err(|_|"PE32 name encoding")?))
}
pub fn inspect(len:u64,mut read:impl FnMut(u64,&mut[u8])->R<()>)->R<Plan>{
    if len<512||len>LIMIT{return Err("PE32 file size limit");}
    let mut dos=[0u8;64];checked_read(len,&mut read,0,&mut dos)?;if &dos[..2]!=b"MZ"{return Err("PE32 DOS header");}
    let pe=d(&dos,60)as u64;let mut coff=[0u8;24];checked_read(len,&mut read,pe,&mut coff)?;
    if &coff[..4]!=b"PE\0\0"||w(&coff,4)!=0x14c||w(&coff,22)&2==0{return Err("PE32 COFF header");}
    let count=w(&coff,6)as usize;let opts=w(&coff,20)as usize;if count==0||count>96||opts<224||opts>4096{return Err("PE32 header limit");}
    let mut opt=alloc::vec![0u8;opts];checked_read(len,&mut read,pe+24,&mut opt)?;
    let image=d(&opt,56);let headers=d(&opt,60);let entry=d(&opt,16);let preferred=d(&opt,28);
    if w(&opt,0)!=0x10b||d(&opt,32)!=4096||d(&opt,92)!=16||image==0||image as u64>LIMIT||image%4096!=0||headers==0||headers>65536||headers as u64>len||preferred.checked_add(image).is_none()||pe+24+opts as u64+count as u64*40>headers as u64{return Err("PE32 image geometry");}
    let mut sections:Vec<Section>=Vec::new();let mut eager=headers.div_ceil(4096)as u64*4096;let mut resource=0;
    for i in 0..count{let mut b=[0u8;40];checked_read(len,&mut read,pe+24+opts as u64+i as u64*40,&mut b)?;
        let z=b[..8].iter().position(|&x|x==0).unwrap_or(8);let name=String::from(core::str::from_utf8(&b[..z]).map_err(|_|"PE32 section name")?);
        let rva=d(&b,12);let raw=d(&b,16);let file=d(&b,20);let flags=d(&b,36);let mapped=d(&b,8).max(raw);
        if rva<headers.div_ceil(4096)*4096||rva%4096!=0||mapped==0||rva.checked_add(mapped).is_none_or(|v|v>image)||raw!=0&&(file<headers||(file as u64+raw as u64)>len)||flags&0xa0000000==0xa0000000{return Err("PE32 section range/permissions");}
        let rounded=mapped.div_ceil(4096)*4096;
        if sections.iter().any(|s|rva<s.rva+s.mapped.div_ceil(4096)*4096&&s.rva<rva+rounded||raw!=0&&s.raw!=0&&file<s.file+s.raw&&s.file<file+raw){return Err("PE32 overlapping sections");}
        if name==".rsrc"&&flags&0xa0000000==0{resource=mapped;}else{eager+=rounded as u64;}
        sections.push(Section{name,rva,mapped,raw,file,flags});
    }
    let dll=w(&coff,22)&0x2000!=0;
    if !(dll&&entry==0)&&!sections.iter().any(|s|s.flags&0x20000000!=0&&entry>=s.rva&&entry<s.rva+s.mapped){return Err("PE32 entry not executable");}
    let mut dirs=[(0u32,0u32);16];
    for (i,v) in dirs.iter_mut().enumerate(){*v=(d(&opt,96+i*8),d(&opt,100+i*8));if (v.0==0)!=(v.1==0){return Err("PE32 partial data directory");}
        if v.0!=0{if i==4{if v.0 as u64+v.1 as u64>len{return Err("PE32 certificate outside file");}}else{backing(&sections,headers,v.0,v.1)?;}}}
    let mut imports:Vec<Import>=Vec::new();
    for delayed in [false,true]{let (at,size)=dirs[if delayed{13}else{1}];if size==0{continue;}let step=if delayed{32}else{20};
        if size<step||size%step!=0||size/step>128{return Err("PE32 import descriptor limit");}
        let mut ended=false;
        for i in 0..size/step{let mut row=[0u8;32];read_rva(len,&mut read,&sections,headers,at+i*step,&mut row[..step as usize])?;
            if row[..step as usize].iter().all(|v|*v==0){ended=true;break;}
            let (dll_rva,lookup,iat)=if delayed{if d(&row,0)!=1{return Err("PE32 delay import VA unsupported");}(d(&row,4),d(&row,16),d(&row,12))}else{let lookup=d(&row,0);(d(&row,12),if lookup==0{d(&row,16)}else{lookup},d(&row,16))};
            if dll_rva==0||lookup==0||iat==0{return Err("PE32 invalid import descriptor");}
            let dll=name(len,&mut read,&sections,headers,dll_rva)?;let mut done=false;
            for j in 0..4096u32{let off=j*4;let mut b=[0u8;4];read_rva(len,&mut read,&sections,headers,lookup.checked_add(off).ok_or("PE32 thunk overflow")?,&mut b)?;
                let value=d(&b,0);if value==0{done=true;break;}
                let slot=iat.checked_add(off).ok_or("PE32 IAT overflow")?;backing(&sections,headers,slot,4)?;
                if imports.len()>=8192||imports.iter().any(|x|x.slot==slot){return Err("PE32 import slot conflict/limit");}
                let symbol=if value&0x80000000!=0{if value&0x7fff0000!=0{return Err("PE32 ordinal invalid");}alloc::format!("#{}",value&0xffff)}else{name(len,&mut read,&sections,headers,value.checked_add(2).ok_or("PE32 hint overflow")?)?};
                imports.push(Import{dll:dll.clone(),symbol,slot,delayed});
            }if !done{return Err("PE32 unterminated thunks");}
        }if !ended{return Err("PE32 unterminated descriptor table");}
    }
    Ok(Plan{image,entry,preferred,dll,sections,dirs,imports,resource_bytes:resource,eager_bytes:eager})
}

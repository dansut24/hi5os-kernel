//! Restricted PE32 image loader for the approved x86 fixture. No vendor execution.
use alloc::vec::Vec;
type R<T>=Result<T,&'static str>;
pub const IMAGE_LIMIT:usize=1024*1024;
pub const SHIM:usize=0x100000;
#[derive(Clone,Copy,Debug)]pub struct Section{pub va:usize,pub size:usize,pub attr:u32}
#[derive(Debug)]pub struct Image{pub entry:u32,pub size:usize,pub headers:usize,pub sections:Vec<Section>,pub relocs:usize,pub imports:usize}
fn u16at(b:&[u8],i:usize)->R<u16>{Ok(u16::from_le_bytes(b.get(i..i.checked_add(2).ok_or("offset")?).ok_or("PE32 truncated")?.try_into().unwrap()))}
fn u32at(b:&[u8],i:usize)->R<u32>{Ok(u32::from_le_bytes(b.get(i..i.checked_add(4).ok_or("offset")?).ok_or("PE32 truncated")?.try_into().unwrap()))}
fn put(b:&mut[u8],i:usize,v:u32)->R<()>{b.get_mut(i..i.checked_add(4).ok_or("offset")?).ok_or("PE32 write range")?.copy_from_slice(&v.to_le_bytes());Ok(())}
fn span(sections:&[Section],headers:usize,off:usize,n:usize)->bool{off.checked_add(n).is_some_and(|z|z<=headers||sections.iter().any(|s|off>=s.va&&z<=s.va+s.size))}
fn str_at<'a>(b:&'a[u8],off:usize,sections:&[Section],headers:usize)->R<&'a str>{let mut end=off;for _ in 0..128{if !span(sections,headers,end,1){return Err("PE32 string unmapped");}if *b.get(end).ok_or("PE32 string range")?==0{return core::str::from_utf8(&b[off..end]).map_err(|_|"PE32 string encoding");}end+=1;}Err("PE32 string limit")}
fn api(dll:&str,name:&str)->Option<usize>{if !dll.eq_ignore_ascii_case("kernel32.dll"){return None;}Some(match name{
    "ExitProcess"|"_ExitProcess@4"=>0,"GetCurrentProcessId"|"_GetCurrentProcessId@0"=>1,
    "SetLastError"|"_SetLastError@4"=>2,"GetLastError"|"_GetLastError@0"=>3,_=>return None})}
pub fn map(b:&[u8],out:&mut[u8],base:u32)->R<Image>{
    if b.len()>IMAGE_LIMIT||out.len()<IMAGE_LIMIT||base%0x200000!=0||base>=0x80000000||b.get(..2)!=Some(b"MZ"){return Err("PE32 bounds or DOS header");}
    let pe=u32at(b,60)? as usize;if b.get(pe..pe.checked_add(4).ok_or("offset")?)!=Some(b"PE\0\0")||u16at(b,pe+4)?!=0x14c{return Err("Not PE32 x86");}
    let n=u16at(b,pe+6)? as usize;let opt=pe+24;let opts=u16at(b,pe+20)? as usize;let flags=u16at(b,pe+22)?;
    if n==0||n>16||opts<224||flags&2==0||flags&0x2000!=0||u16at(b,opt)?!=0x10b{return Err("Unsupported PE32 executable");}
    let preferred=u32at(b,opt+28)?;let entry=u32at(b,opt+16)? as usize;let size=u32at(b,opt+56)? as usize;let headers=u32at(b,opt+60)? as usize;
    let st=opt+opts;
    if u32at(b,opt+32)?!=4096||u32at(b,opt+92)?!=16||size==0||size>IMAGE_LIMIT||size%4096!=0||headers==0||headers>4096||headers>b.len()||st+n*40>headers||preferred.checked_add(size as u32).is_none(){return Err("PE32 image geometry");}
    let mut dirs=[(0usize,0usize);16];for(i,d)in dirs.iter_mut().enumerate(){*d=(u32at(b,opt+96+i*8)? as usize,u32at(b,opt+100+i*8)? as usize);if (d.0==0)!=(d.1==0){return Err("PE32 partial directory");}if d.0!=0&&!matches!(i,1|5|12){return Err("PE32 special directory unsupported");}}
    out[..IMAGE_LIMIT].fill(0);out[..headers].copy_from_slice(&b[..headers]);let mut sections:Vec<Section>=Vec::new();
    for i in 0..n{let p=st+i*40;let va=u32at(b,p+12)? as usize;let raw=u32at(b,p+16)? as usize;let file=u32at(b,p+20)? as usize;let v=u32at(b,p+8)? as usize;let attr=u32at(b,p+36)?;let bytes=v.max(raw);
        if va<4096||va%4096!=0||bytes==0||va.checked_add(bytes).is_none_or(|end|end>size)||attr&0xa0000000==0xa0000000||attr&0x40000000==0||raw!=0&&(file<headers||file.checked_add(raw).is_none_or(|z|z>b.len())){return Err("PE32 section geometry/permissions");}
        let rounded=bytes.div_ceil(4096)*4096;
        if sections.iter().any(|s|va<s.va+s.size.div_ceil(4096)*4096&&s.va<va+rounded){return Err("PE32 overlapping sections");}
        if raw!=0{out[va..va+raw].copy_from_slice(&b[file..file+raw]);}sections.push(Section{va,size:bytes,attr});
    }
    if !sections.iter().any(|s|s.attr&0x20000000!=0&&entry>=s.va&&entry<s.va+s.size){return Err("PE32 entry not executable");}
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
    let (imp,len)=dirs[1];if len<20||len%20!=0{return Err("PE32 import geometry");}let mut seen=0u8;let mut slots=Vec::new();let mut terminated=false;
    for d in (imp..imp+len).step_by(20){let lookup=u32at(out,d)? as usize;let name=u32at(out,d+12)? as usize;let iat=u32at(out,d+16)? as usize;
        if out[d..d+20].iter().all(|v|*v==0){terminated=true;break;}
        if lookup==0||iat==0||name==0||u32at(out,d+4)?!=0||u32at(out,d+8)?!=0{return Err("PE32 import descriptor");}
        let dll=str_at(out,name,&sections,headers)?;
        let mut end=false;for j in 0..64{let l=lookup+j*4;let s=iat+j*4;if !span(&sections,headers,l,4)||!span(&sections,headers,s,4){return Err("PE32 thunk unmapped");}
            let v=u32at(out,l)? as usize;if v==0{end=true;break;}if v&0x80000000!=0||!span(&sections,headers,v,2){return Err("PE32 ordinal unsupported");}
            let name=str_at(out,v+2,&sections,headers)?;let k=api(dll,name).ok_or("PE32 unsupported import")?;
            if seen&(1<<k)!=0||slots.iter().any(|&(x,_)|x==s)||s<headers{return Err("PE32 duplicate import");}seen|=1<<k;slots.push((s,k));
        }if !end{return Err("PE32 unterminated import");}
    }
    if !terminated||seen!=15{return Err("PE32 fixture import set mismatch");}
    for &(s,k) in &slots{put(out,s,base+(SHIM+k*16)as u32)?;}
    Ok(Image{entry:base+entry as u32,size,headers,sections,relocs:relocs.len(),imports:slots.len()})
}

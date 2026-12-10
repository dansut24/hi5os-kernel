//! Read-only, file-backed CFB preflight, not a Windows Installer engine.
//! Bounded metadata allocation; no actions, payload extraction or execution.
use alloc::{vec,vec::Vec,string::String};
pub const MAX_FILE:u64=256*1024*1024;
const FREE:u32=0xffffffff;const END:u32=0xfffffffe;const FAT:u32=0xfffffffd;
type R<T>=Result<T,&'static str>;
pub trait Source{fn len(&self)->u64;fn read_at(&mut self,off:u64,out:&mut[u8])->R<()>;}
fn u16at(b:&[u8],i:usize)->u16{u16::from_le_bytes(b[i..i+2].try_into().unwrap())}
fn u32at(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
fn u64at(b:&[u8],i:usize)->u64{u64::from_le_bytes(b[i..i+8].try_into().unwrap())}
#[derive(Debug,PartialEq,Eq)]pub struct Report{pub major:u16,pub sectors:u32,pub streams:u32,pub bytes:u64,pub largest:u64,pub mini_streams:u32}
fn sector(s:&mut impl Source,n:usize,size:usize,id:u32,out:&mut[u8])->R<()>{
    if id as usize>=n||out.len()!=size{return Err("CFB sector outside file");}
    s.read_at((id as u64+1)*size as u64,out)
}
fn claim(used:&mut[u8],id:u32)->R<()>{
    let i=id as usize;let b=used.get_mut(i).ok_or("CFB chain outside FAT")?;
    if *b!=0{return Err("CFB overlapping or cyclic chains");}*b=1;Ok(())
}
fn chain(fat:&[u32],used:&mut[u8],mut id:u32,expected:Option<usize>,cap:usize)->R<Vec<u32>>{
    let mut out=Vec::new();
    if expected==Some(0){return if id==END||id==FREE{Ok(out)}else{Err("CFB empty stream has chain")};}
    while id!=END{if out.len()>=cap||expected.is_some_and(|v|out.len()>=v){return Err("CFB chain exceeds declared size or limit");}
        claim(used,id)?;out.push(id);id=*fat.get(id as usize).ok_or("CFB FAT missing")?;
    }
    if expected.is_some_and(|v|v!=out.len()){return Err("CFB truncated chain");}Ok(out)
}
fn units(n:u64,size:usize)->R<usize>{usize::try_from(n.checked_add(size as u64-1).ok_or("CFB length overflow")?/size as u64).map_err(|_|"CFB length overflow")}
pub struct Table{pub name:String,pub bytes:Vec<u8>}
pub struct Payload{pub name:String,pub bytes:u64,sector_size:usize,ids:Vec<u32>}
impl Payload{
    pub fn read(&self,off:u64,out:&mut[u8],mut read:impl FnMut(u64,&mut[u8])->R<()>)->R<()>{
        if off.checked_add(out.len()as u64).is_none_or(|n|n>self.bytes){return Err("Payload range outside stream");}
        let mut done=0;while done<out.len(){let pos=off+done as u64;let i=(pos/self.sector_size as u64)as usize;let within=(pos%self.sector_size as u64)as usize;
            let id=*self.ids.get(i).ok_or("Payload chain truncated")?;let mut take=(self.sector_size-within).min(out.len()-done);
            while take<out.len()-done&&(within+take)%self.sector_size==0{
                let step=(within+take)/self.sector_size;
                if self.ids.get(i+step).copied()!=id.checked_add(step as u32){break;}
                take+=(out.len()-done-take).min(self.sector_size);
            }
            read((id as u64+1)*self.sector_size as u64+within as u64,&mut out[done..done+take])?;done+=take;
        }Ok(())
    }
}
pub struct Inventory{pub report:Report,pub tables:Vec<Table>,pub payloads:Vec<Payload>}
fn stream_name(e:&[u8],names:usize)->R<String>{
    let alphabet=b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz._";let mut name=String::new();
    for i in (0..names-2).step_by(2){let c=u16at(e,i);
        if (0x3800..0x4800).contains(&c){let v=(c-0x3800)as usize;name.push(alphabet[v&63]as char);name.push(alphabet[v>>6]as char);}
        else if (0x4800..0x4840).contains(&c){name.push(alphabet[(c-0x4800)as usize]as char);}
        else if c==5|| (32..127).contains(&c){name.push(char::from_u32(c as u32).ok_or("Invalid stream character")?);}
        else{return Err("Unsupported MSI stream name");}
    }Ok(name)
}
fn table_name(e:&[u8],names:usize)->R<Option<String>>{
    if u16at(e,0)!=0x4840{
        let summary:Vec<u16>="\u{5}SummaryInformation".encode_utf16().collect();
        if names/2-1==summary.len()&&summary.iter().enumerate().all(|(i,v)|u16at(e,2*i)==*v){return Ok(None);}
        return Err("Unsupported non-table stream in install profile");
    }
    let alphabet=b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz._";let mut name=String::new();
    for i in (2..names-2).step_by(2){
        let c=u16at(e,i);
        if (0x3800..0x4800).contains(&c){let v=(c-0x3800)as usize;name.push(alphabet[v&63]as char);name.push(alphabet[v>>6]as char);}
        else if (0x4800..0x4840).contains(&c){name.push(alphabet[(c-0x4800)as usize]as char);}
        else{return Err("Unsupported encoded MSI table name");}
    }if name.is_empty(){return Err("Empty MSI table name");}Ok(Some(name))
}
pub fn inspect(s:&mut impl Source)->R<Report>{inspect_inner(s,0).map(|v|v.report)}
pub fn tables(s:&mut impl Source)->R<Vec<Table>>{inspect_inner(s,1).map(|v|v.tables)}
pub fn inventory(s:&mut impl Source)->R<Inventory>{inspect_inner(s,2)}
fn inspect_inner(s:&mut impl Source,mode:u8)->R<Inventory>{
    let len=s.len();if len<1024||len>MAX_FILE{return Err("CFB file size outside preflight limit");}
    let mut h=[0u8;512];s.read_at(0,&mut h)?;
    if &h[..8]!=b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"||u16at(&h,28)!=0xfffe||u16at(&h,32)!=6||u32at(&h,56)!=4096{return Err("Invalid CFB header");}
    let major=u16at(&h,26);let shift=u16at(&h,30);
    if !matches!((major,shift),(3,9)|(4,12)){return Err("Unsupported CFB version");}
    let size=1usize<<shift;if len%size as u64!=0||len<2*size as u64{return Err("CFB incomplete sector");}
    let n=(len/size as u64-1)as usize;
    let count=u32at(&h,44)as usize;
    // Header DIFAT only. Large v4 (4096-byte sector) files can fit 109 FAT sectors.
    if count==0||count>109||u32at(&h,68)!=END||u32at(&h,72)!=0||count*size/4<n{return Err("CFB extended DIFAT or invalid FAT geometry");}
    let mut used=vec![0u8;n];let mut fat=Vec::with_capacity(count*size/4);let mut buf=vec![0u8;size];let mut ids=Vec::new();
    for i in 0..count{let id=u32at(&h,76+4*i);claim(&mut used,id)?;ids.push(id);sector(s,n,size,id,&mut buf)?;for q in buf.chunks_exact(4){fat.push(u32at(q,0));}}
    for id in ids{if fat[id as usize]!=FAT{return Err("CFB FAT sector marker missing");}}
    let dir_expected=if major==4{Some(u32at(&h,40)as usize)}else{if u32at(&h,40)!=0{return Err("CFB v3 directory count invalid");}None};
    let dirs=chain(&fat,&mut used,u32at(&h,48),dir_expected,256)?;
    if dirs.is_empty(){return Err("CFB root directory missing");}
    sector(s,n,size,dirs[0],&mut buf)?;
    if buf[66]!=5{return Err("CFB root entry missing");}
    let root_size=u64at(&buf,120);if root_size>len||root_size%64!=0{return Err("CFB root mini-stream size invalid");}
    let root=chain(&fat,&mut used,u32at(&buf,116),Some(units(root_size,size)?),n)?;
    let mini_count=u32at(&h,64)as usize;
    if mini_count>256{return Err("CFB mini FAT limit");}
    let mini_ids=chain(&fat,&mut used,u32at(&h,60),Some(mini_count),256)?;
    let mut mini=Vec::with_capacity(mini_count*size/4);
    for id in mini_ids{sector(s,n,size,id,&mut buf)?;for q in buf.chunks_exact(4){mini.push(u32at(q,0));}}
    let mini_slots=units(root_size,64)?;
    if mini_slots>mini.len()||mini_slots>262144||root.len()!=units(root_size,size)?{return Err("CFB mini-stream bounds");}
    let mut payloads:Vec<Payload>=Vec::new();let mut tables:Vec<Table>=Vec::new();let mut captured=0usize;let mut mini_used=vec![0u8;mini_slots];let mut report=Report{major,sectors:n as u32,streams:0,bytes:0,largest:0,mini_streams:0};let mut root_seen=false;
    for id in dirs{sector(s,n,size,id,&mut buf)?;
        for e in buf.chunks_exact(128){
            let ty=e[66];if ty==0{continue;}
            if !matches!(ty,1|2|5){return Err("CFB unknown directory entry");}
            let names=u16at(e,64)as usize;if !(2..=64).contains(&names)||names%2!=0||u16at(e,names-2)!=0{return Err("CFB invalid directory name");}
            if ty==5{if root_seen{return Err("CFB duplicate root");}root_seen=true;continue;}
            if ty!=2{if mode!=0{return Err("Nested storage unsupported in install profile");}continue;}
            let bytes=u64at(e,120);let start=u32at(e,116);
            if bytes>len||report.streams>=4096{return Err("CFB stream limit");}
            let small=bytes<4096;
            let ids=if small{report.mini_streams+=1;chain(&mini,&mut mini_used,start,Some(units(bytes,64)?),64)?}
            else{chain(&fat,&mut used,start,Some(units(bytes,size)?),n)?};
            if mode==2&&u16at(e,0)!=0x4840{let name=stream_name(e,names)?;if name.starts_with("Binary."){if small||payloads.len()>=32||payloads.iter().any(|p|p.name==name){return Err("Unsupported or duplicate binary stream");}payloads.push(Payload{name,bytes,sector_size:size,ids});}}else if mode!=0{if let Some(name)=table_name(e,names)?{
                if bytes>65536||captured+bytes as usize>512*1024||tables.len()>=32||tables.iter().any(|t|t.name==name){return Err("MSI table collection limit or duplicate");}
                let mut data=Vec::with_capacity(bytes as usize);let mut scratch=vec![0;size];
                for id in ids{
                    if small{let off=id as usize*64;let sid=*root.get(off/size).ok_or("Mini stream outside root")?;sector(s,n,size,sid,&mut scratch)?;let p=off%size;let take=(bytes as usize-data.len()).min(64);data.extend_from_slice(&scratch[p..p+take]);}
                    else{sector(s,n,size,id,&mut scratch)?;let take=(bytes as usize-data.len()).min(size);data.extend_from_slice(&scratch[..take]);}
                }
                captured+=data.len();tables.push(Table{name,bytes:data});
            }}
            report.streams+=1;report.bytes=report.bytes.checked_add(bytes).ok_or("CFB stream size overflow")?;report.largest=report.largest.max(bytes);
        }
    }
    if !root_seen||report.streams==0||report.bytes>len{return Err("CFB no valid streams");}
    Ok(Inventory{report,tables,payloads})
}

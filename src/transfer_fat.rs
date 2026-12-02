//! Read-only FAT32 exchange media. Explicit HI5TRANSFER label; no sector writes.
//! Root short-name files only; bounded cluster walks, 512-byte sectors, 64 MiB media.
use alloc::{vec::Vec,string::String};
pub const LIMIT:u32=131072;
pub const MAX_FILE:usize=256*1024;
type R<T>=Result<T,&'static str>;
pub trait ReadDisk {fn read_sector(&mut self,lba:u32,out:&mut[u8;512])->bool;}
#[derive(Clone,Debug,PartialEq,Eq)]pub struct File{pub name:String,pub len:u32,cluster:u32}
pub struct Volume{start:u32,end:u32,fat:u32,fat_len:u32,data:u32,spc:u32,count:u32,root:u32}
fn u16at(b:&[u8],i:usize)->u32{u16::from_le_bytes([b[i],b[i+1]]) as u32}
fn u32at(b:&[u8],i:usize)->u32{u32::from_le_bytes([b[i],b[i+1],b[i+2],b[i+3]])}
fn sector(d:&mut impl ReadDisk,lba:u32)->R<[u8;512]>{if lba>=LIMIT{return Err("Transfer LBA exceeds limit");}let mut b=[0;512];if !d.read_sector(lba,&mut b){return Err("Transfer media read failed");}Ok(b)}
fn signature(b:&[u8;512])->bool{b[510..]==[0x55,0xaa]}
fn looks_fat(b:&[u8;512])->bool{signature(b)&&u16at(b,11)==512&&u16at(b,17)==0&&u16at(b,22)==0&&&b[71..82]==b"HI5TRANSFER"}
impl Volume{
    pub fn open(d:&mut impl ReadDisk)->R<Self>{
        let first=sector(d,0)?;
        let (start,limit,b)=if looks_fat(&first){(0,LIMIT,first)}else{
            if !signature(&first){return Err("Not a FAT32 transfer disk");}let mut found=None;
            for i in 0..4{let p=446+i*16;if matches!(first[p+4],0x0b|0x0c){let s=u32at(&first,p+8);let n=u32at(&first,p+12);let e=s.checked_add(n).ok_or("Partition overflow")?;if s==0||n==0||e>LIMIT||found.is_some(){return Err("Unsupported FAT32 partition layout");}found=Some((s,e));}}
            let(s,e)=found.ok_or("No FAT32 partition")?;(s,e,sector(d,s)?)
        };
        if !looks_fat(&b){return Err("Use a FAT32 volume labelled HI5TRANSFER");}
        let spc=b[13] as u32;let reserved=u16at(&b,14);let fats=b[16] as u32;let size=u32at(&b,32);let fl=u32at(&b,36);let flags=u16at(&b,40);let root=u32at(&b,44);
        if !matches!(spc,1|2|4|8|16|32|64|128)||reserved==0||!matches!(fats,1|2)||size==0||u16at(&b,19)!=0||fl==0||flags!=0||u16at(&b,42)!=0{return Err("Unsupported FAT32 geometry");}
        let end=start.checked_add(size).ok_or("Volume overflow")?;let fat=start.checked_add(reserved).ok_or("FAT overflow")?;let data=fat.checked_add(fats.checked_mul(fl).ok_or("FAT overflow")?).ok_or("FAT overflow")?;
        if end>limit||data>=end{return Err("FAT32 outside partition");}
        let count=(end-data)/spc;if count<65525||count>0x0fff_ffed||fl.checked_mul(128).unwrap_or(0)<count+2||root<2||root>=count+2{return Err("Invalid FAT32 cluster count");}
        Ok(Self{start,end,fat,fat_len:fl,data,spc,count,root})
    }
    fn cluster_lba(&self,c:u32)->R<u32>{if c<2||c>=self.count+2{return Err("Invalid FAT32 cluster");}let l=self.data+(c-2)*self.spc;if l+self.spc>self.end{return Err("Cluster outside volume");}Ok(l)}
    fn next(&self,d:&mut impl ReadDisk,c:u32)->R<Option<u32>>{self.cluster_lba(c)?;let l=c/128;if l>=self.fat_len{return Err("FAT entry outside table");}let b=sector(d,self.fat+l)?;let n=u32at(&b,(c%128)as usize*4)&0x0fff_ffff;if n>=0x0fff_fff8{return Ok(None);}if n<2||n>=self.count+2{return Err("Invalid FAT chain");}Ok(Some(n))}
    pub fn list(&self,d:&mut impl ReadDisk)->R<Vec<File>>{let mut out=Vec::new();let mut c=self.root;let mut seen=Vec::new();loop{if seen.contains(&c)||seen.len()>=128{return Err("Root directory cycle or limit");}seen.push(c);let l=self.cluster_lba(c)?;
        for n in 0..self.spc{let b=sector(d,l+n)?;for e in b.chunks_exact(32){if e[0]==0{return Ok(out);}if e[0]==0xe5||e[11]&0x18!=0||e[11]&0xc0!=0{continue;}
            let Some(name)=short_name(&e[..11])else{continue;};let len=u32at(e,28);let cluster=(u16at(e,20)<<16)|u16at(e,26);if len>0{self.cluster_lba(cluster)?;}else if cluster!=0{self.cluster_lba(cluster)?;}
            if out.len()>=256||out.iter().any(|f:&File|f.name.eq_ignore_ascii_case(&name)){return Err("Transfer root too large or duplicate filename");}out.push(File{name,len,cluster});
        }}match self.next(d,c)?{Some(n)=>c=n,None=>return Ok(out)}
    }}
    pub fn read_file(&self,d:&mut impl ReadDisk,name:&str)->R<Vec<u8>>{let f=self.list(d)?.into_iter().find(|f|f.name.eq_ignore_ascii_case(name)).ok_or("Transfer file not found (use short name)")?;if f.len as usize>MAX_FILE{return Err("Transfer file exceeds 256 KiB");}let mut out=Vec::new();if f.len==0{return Ok(out);}let mut c=f.cluster;let mut seen=Vec::new();
        loop{if seen.contains(&c)||seen.len()>=512{return Err("Transfer file cluster cycle");}seen.push(c);let l=self.cluster_lba(c)?;for n in 0..self.spc{let b=sector(d,l+n)?;let take=(f.len as usize-out.len()).min(512);out.extend_from_slice(&b[..take]);if out.len()==f.len as usize{if self.next(d,c)?.is_some(){return Err("Transfer file chain longer than size");}return Ok(out);}}c=self.next(d,c)?.ok_or("Truncated transfer file")?;}
    }
}
fn short_name(b:&[u8])->Option<String>{let stem=core::str::from_utf8(&b[..8]).ok()?.trim_end();let ext=core::str::from_utf8(&b[8..]).ok()?.trim_end();let valid=|s:&str|s.bytes().all(|c|c.is_ascii_alphanumeric()||b"_-$~!#%&'()@^`{}".contains(&c));if stem.is_empty()||!valid(stem)||!valid(ext){return None;}let mut name=String::from(stem);if !ext.is_empty(){name.push('.');name.push_str(ext);}Some(name)}

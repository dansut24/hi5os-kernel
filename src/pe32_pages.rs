//! File-backed PE32 page materialization. No executable mappings or guest entry.
// Each requested page is reconstructed directly from a validated immutable source.
use crate::pe32_plan::{Plan,inspect};
type R<T>=Result<T,&'static str>;
pub const PAGE:usize=4096;
pub struct Image{pub plan:Plan,headers:u32,len:u64}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Access{Read,ReadWrite,ReadExecute}
impl Image{
    pub fn open(len:u64,mut read:impl FnMut(u64,&mut[u8])->R<()>)->R<Self>{
        let plan=inspect(len,&mut read)?;
        let mut dos=[0;64];read(0,&mut dos)?;
        let pe=u32::from_le_bytes(dos[60..64].try_into().unwrap())as u64;
        let mut h=[0;4];read(pe+24+60,&mut h)?;
        let headers=u32::from_le_bytes(h);
        Ok(Self{plan,headers,len})
    }
    pub fn access(&self,rva:u32)->R<Access>{
        if rva%PAGE as u32!=0||rva>=self.plan.image{return Err("PE32 page address");}
        if rva<self.headers.div_ceil(PAGE as u32)*PAGE as u32{return Ok(Access::Read);}
        let sec=self.plan.sections.iter().find(|s|rva>=s.rva&&rva<s.rva+s.mapped).ok_or("PE32 unmapped page")?;
        if sec.flags&0x40000000==0{return Err("PE32 unreadable section");}
        match sec.flags&0xa0000000{0=>Ok(Access::Read),0x80000000=>Ok(Access::ReadWrite),0x20000000=>Ok(Access::ReadExecute),_=>Err("PE32 W+X rejected")}
    }
    // No cache allocation proportional to image size. Caller owns one 4 KiB buffer.
    // This is the initial (unrelocated/unbound) view, not a runnable image.
    pub fn page(&self,rva:u32,out:&mut[u8;PAGE],mut read:impl FnMut(u64,&mut[u8])->R<()>)->R<Access>{
        let access=self.access(rva)?;
        out.fill(0);
        let (off,n)=if rva<self.headers{(rva as u64,(self.headers-rva).min(PAGE as u32))}
        else{let s=self.plan.sections.iter().find(|s|rva>=s.rva&&rva<s.rva+s.mapped).ok_or("PE32 page section")?;
            let delta=rva-s.rva;(s.file as u64+delta as u64,s.raw.saturating_sub(delta).min(PAGE as u32))};
        if n!=0{
            if off.checked_add(n as u64).is_none_or(|v|v>self.len){return Err("PE32 page file bounds");}
            read(off,&mut out[..n as usize])?;
        }
        Ok(access)
    }
}
pub fn self_test()->bool{
    // Independent synthetic PE geometry: 192 MiB image, sparse resource bytes,
    // executable text and BSS tail. Only 1 KiB header and individual pages are read.
    let mut h=[0u8;512];
    fn set(b:&mut[u8],p:usize,v:u32){b[p..p+4].copy_from_slice(&v.to_le_bytes());}
    fn word(b:&mut[u8],p:usize,v:u16){b[p..p+2].copy_from_slice(&v.to_le_bytes());}
    h[..2].copy_from_slice(b"MZ");set(&mut h,60,64);h[64..68].copy_from_slice(b"PE\0\0");
    word(&mut h,68,0x14c);word(&mut h,70,3);word(&mut h,84,224);word(&mut h,86,2);
    let o=88;word(&mut h,o,0x10b);set(&mut h,o+16,0x1000);set(&mut h,o+28,0x400000);set(&mut h,o+32,4096);
    set(&mut h,o+56,0xc000000);set(&mut h,o+60,512);set(&mut h,o+92,16);
    let t=o+224;
    for(i,(name,va,virt,raw,off,flags))in [(b".text".as_slice(),0x1000,4096,512,512,0x60000020),
        (b".rsrc".as_slice(),0x2000,0xbffb000,0xbffb000,1024,0x40000040),
        (b".data".as_slice(),0xbffd000,0x3000,512,0xbffb400,0xc0000040)].into_iter().enumerate(){
        let p=t+i*40;h[p..p+name.len()].copy_from_slice(name);set(&mut h,p+8,virt);set(&mut h,p+12,va);set(&mut h,p+16,raw);set(&mut h,p+20,off);set(&mut h,p+36,flags);
    }
    let len=0xbffb600u64;
    let mut read=|off:u64,b:&mut[u8]|->R<()>{
        if off+b.len()as u64>len||b.len()>PAGE{return Err("test read bound");}
        for(i,x)in b.iter_mut().enumerate(){let p=off+i as u64;*x=if p<512{h[p as usize]}else{(p%251)as u8};}Ok(())
    };
    let Ok(img)=Image::open(len,&mut read)else{return false;};
    if img.plan.image!=0xc000000{return false;}
    let mut b=[0u8;PAGE];
    if img.page(0x1000,&mut b,&mut read)!=Ok(Access::ReadExecute)||b[0]!=(512%251)as u8||b[512..].iter().any(|v|*v!=0){return false;}
    if img.page(0xbffc000,&mut b,&mut read)!=Ok(Access::Read)||b[0]!=((1024u64+0xbffa000)%251)as u8{return false;}
    if img.page(0xbffd000,&mut b,&mut read)!=Ok(Access::ReadWrite)||b[0]!=(0xbffb400u64%251)as u8||b[512..].iter().any(|v|*v!=0){return false;}
    if img.page(0xbffe000,&mut b,&mut read)!=Ok(Access::ReadWrite)||b.iter().any(|v|*v!=0){return false;}
    img.page(0xc000000,&mut b,&mut read).is_err()&&img.page(3,&mut b,&mut read).is_err()
}

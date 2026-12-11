//! Bounded file-backed x64 PE image plan. No guest mappings, imports or execution.
//! The caller owns one page buffer and a read-at source; image size is virtual.
use alloc::vec::Vec;
pub const PAGE:usize=4096;
pub const MAX_IMAGE:u32=512*1024*1024;
type R<T>=Result<T,&'static str>;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Access{Read,ReadWrite,ReadExecute}
#[derive(Clone,Copy)]
pub struct Section{pub rva:u32,pub span:u32,pub raw:u32,pub file:u32,pub flags:u32}
pub struct Plan{pub size:u32,pub base:u64,pub entry:u32,pub headers:u32,pub dll:bool,pub sections:Vec<Section>,pub dirs:[(u32,u32);16],len:u64}
fn word(b:&[u8],p:usize)->R<u16>{Ok(u16::from_le_bytes(b.get(p..p+2).ok_or("PE64 short header")?.try_into().unwrap()))}
fn dword(b:&[u8],p:usize)->R<u32>{Ok(u32::from_le_bytes(b.get(p..p+4).ok_or("PE64 short header")?.try_into().unwrap()))}
fn qword(b:&[u8],p:usize)->R<u64>{Ok(u64::from_le_bytes(b.get(p..p+8).ok_or("PE64 short header")?.try_into().unwrap()))}
fn rounded(v:u32)->R<u32>{v.checked_add(4095).map(|n|n&!4095).ok_or("PE64 page round")}
fn bounded_read(len:u64,off:u64,b:&mut[u8],read:&mut impl FnMut(u64,&mut[u8])->R<()>)->R<()>{
    if off.checked_add(b.len()as u64).is_none_or(|e|e>len){return Err("PE64 file range");}
    read(off,b)
}
impl Plan{
    pub fn open(len:u64,mut read:impl FnMut(u64,&mut[u8])->R<()>)->R<Self>{
        let mut dos=[0u8;64];bounded_read(len,0,&mut dos,&mut read)?;
        if &dos[..2]!=b"MZ"{return Err("PE64 DOS signature");}
        let pe=dword(&dos,60)? as u64;
        if !(64..=65536).contains(&pe){return Err("PE64 header offset");}
        let mut coff=[0u8;24];bounded_read(len,pe,&mut coff,&mut read)?;
        if &coff[..4]!=b"PE\0\0"||word(&coff,4)?!=0x8664{return Err("PE64 machine");}
        let count=word(&coff,6)? as usize;let opt=word(&coff,20)? as usize;let flags=word(&coff,22)?;
        if count==0||count>96||!(112..=4096).contains(&opt)||flags&2==0{return Err("PE64 COFF geometry");}
        let mut h=alloc::vec![0u8;opt+count*40];
        bounded_read(len,pe+24,&mut h,&mut read)?;
        if word(&h,0)?!=0x20b||dword(&h,32)?!=4096{return Err("PE64 optional header");}
        let fa=dword(&h,36)?;let size=dword(&h,56)?;let headers=dword(&h,60)?;let entry=dword(&h,16)?;let base=qword(&h,24)?;
        let dll=flags&0x2000!=0;
        if !fa.is_power_of_two()||!(512..=4096).contains(&fa)||size==0||size>MAX_IMAGE||size&4095!=0||
            base==0||base&65535!=0||base.checked_add(size as u64).is_none()||headers==0||headers%fa!=0||
            headers>size||headers as u64>len||pe+24+h.len()as u64>headers as u64||entry>=size{return Err("PE64 image geometry");}
        let n=dword(&h,108)? as usize;
        if n>16||112+n*8>opt{return Err("PE64 directory table");}
        let mut dirs=[(0,0);16];
        for i in 0..n{
            let r=dword(&h,112+i*8)?;let z=dword(&h,116+i*8)?;
            if (r==0)!=(z==0){return Err("PE64 partial directory");}
            // Security directory is a file offset, not an RVA.
            if r as u64+z as u64>if i==4{len}else{size as u64}{return Err("PE64 directory range");}
            dirs[i]=(r,z);
        }
        let mut sections=Vec::<Section>::with_capacity(count);
        for i in 0..count{
            let s=opt+i*40;let rva=dword(&h,s+12)?;let raw=dword(&h,s+16)?;let file=dword(&h,s+20)?;let span=dword(&h,s+8)?.max(raw);let flags=dword(&h,s+36)?;
            let end=rva.checked_add(rounded(span)?).ok_or("PE64 section overflow")?;
            if rva%4096!=0||rva<rounded(headers)?||span==0||end>size||flags&0xa0000000==0xa0000000||
                raw!=0&&(file<headers||file%fa!=0||file as u64+raw as u64>len){return Err("PE64 section geometry or W+X");}
            if sections.iter().any(|s|rva<s.rva+s.span.div_ceil(4096)*4096&&s.rva<end||
                raw!=0&&s.raw!=0&&(file as u64)<s.file as u64+s.raw as u64&&(s.file as u64)<file as u64+raw as u64){return Err("PE64 overlapping sections");}
            sections.push(Section{rva,span,raw,file,flags});
        }
        if !(dll&&entry==0)&&!sections.iter().any(|s|s.flags&0x20000000!=0&&entry>=s.rva&&entry-s.rva<s.raw){return Err("PE64 entry not file-backed executable");}
        Ok(Self{size,base,entry,headers,dll,sections,dirs,len})
    }
    pub fn access(&self,rva:u32)->R<Access>{
        if rva%4096!=0||rva>=self.size{return Err("PE64 page range");}
        if rva<rounded(self.headers)?{return Ok(Access::Read);}
        let s=self.sections.iter().find(|s|rva>=s.rva&&rva-s.rva<s.span).ok_or("PE64 unmapped page")?;
        if s.flags&0x40000000==0{return Err("PE64 unreadable page");}
        match s.flags&0xa0000000{0=>Ok(Access::Read),0x80000000=>Ok(Access::ReadWrite),0x20000000=>Ok(Access::ReadExecute),_=>Err("PE64 W+X page")}
    }
    pub fn page(&self,rva:u32,out:&mut[u8;PAGE],mut read:impl FnMut(u64,&mut[u8])->R<()>)->R<Access>{
        let access=self.access(rva)?;
        out.fill(0);
        let (off,n)=if rva<self.headers{(rva as u64,(self.headers-rva).min(PAGE as u32))}
        else{
            let s=self.sections.iter().find(|s|rva>=s.rva&&rva-s.rva<s.span).ok_or("PE64 unmapped page")?;
            let delta=rva-s.rva;(s.file as u64+delta as u64,s.raw.saturating_sub(delta).min(PAGE as u32))
        };
        if n!=0{bounded_read(self.len,off,&mut out[..n as usize],&mut read)?;}
        Ok(access)
    }
}

// Sorted, immutable relocation patches. Reconstruct only the requested page;
// a DIR64 word crossing a page boundary is copied into both pages separately.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Patch{pub rva:u32,pub value:u64}
impl Plan{
    fn read_image(&self,rva:u32,out:&mut[u8],read:&mut impl FnMut(u64,&mut[u8])->R<()>)->R<()>{
        let end=rva.checked_add(u32::try_from(out.len()).map_err(|_|"PE64 RVA length")?).ok_or("PE64 RVA overflow")?;
        if end>self.size{return Err("PE64 RVA range");}
        if end<=self.headers{return bounded_read(self.len,rva as u64,out,read);}
        let s=self.sections.iter().find(|s|rva>=s.rva&&end<=s.rva+s.span&&s.flags&0x40000000!=0).ok_or("PE64 RVA unmapped")?;
        let delta=rva-s.rva;
        let n=out.len().min(s.raw.saturating_sub(delta)as usize);
        out.fill(0);
        if n!=0{bounded_read(self.len,s.file as u64+delta as u64,&mut out[..n],read)?;}
        Ok(())
    }
    pub fn relocations(&self,new_base:u64,mut read:impl FnMut(u64,&mut[u8])->R<()>)->R<Vec<Patch>>{
        if new_base==0||new_base&65535!=0||new_base.checked_add(self.size as u64).is_none_or(|e|e>0x0000800000000000){return Err("PE64 relocation base");}
        let (rva,size)=self.dirs[5];
        if size==0{return if new_base==self.base{Ok(Vec::new())}else{Err("PE64 missing relocations")};}
        if size>16*1024*1024{return Err("PE64 relocation directory limit");}
        let mut cursor=0u32;
        let mut patches=Vec::new();
        let delta=new_base.wrapping_sub(self.base);
        while cursor<size{
            if size-cursor<8{return Err("PE64 relocation tail");}
            let mut head=[0u8;8];
            self.read_image(rva+cursor,&mut head,&mut read)?;
            let page=dword(&head,0)?;let block=dword(&head,4)?;
            if page%4096!=0||page>=self.size||block<8||block%2!=0||block>size-cursor||block>8192+8{return Err("PE64 relocation block");}
            let mut entries=alloc::vec![0u8;(block-8)as usize];
            self.read_image(rva+cursor+8,&mut entries,&mut read)?;
            for e in entries.chunks_exact(2){
                let v=u16::from_le_bytes([e[0],e[1]]);
                let kind=v>>12;
                if kind==0{continue;}
                if kind!=10{return Err("PE64 unsupported relocation type");}
                let target=page.checked_add((v&4095)as u32).ok_or("PE64 relocation target")?;
                if target<rounded(self.headers)?||target.checked_add(8).is_none_or(|x|x>self.size){return Err("PE64 relocation target range");}
                if patches.len()>=2_000_000{return Err("PE64 relocation count limit");}
                let mut original=[0u8;8];
                self.read_image(target,&mut original,&mut read)?;
                let value=u64::from_le_bytes(original).wrapping_add(delta);
                patches.push(Patch{rva:target,value});
            }
            cursor+=block;
        }
        patches.sort_unstable_by_key(|p|p.rva);
        if patches.windows(2).any(|w|w[0].rva+8>w[1].rva){return Err("PE64 overlapping relocations");}
        Ok(patches)
    }
    pub fn relocated_page(&self,rva:u32,out:&mut[u8;PAGE],patches:&[Patch],read:impl FnMut(u64,&mut[u8])->R<()>)->R<Access>{
        let access=self.page(rva,out,read)?;
        let end=rva+PAGE as u32;
        let start=patches.partition_point(|p|p.rva.saturating_add(8)<=rva);
        for p in &patches[start..]{
            if p.rva>=end{break;}
            let lo=rva.max(p.rva);let hi=end.min(p.rva+8);
            let value=p.value.to_le_bytes();
            out[(lo-rva)as usize..(hi-rva)as usize].copy_from_slice(&value[(lo-p.rva)as usize..(hi-p.rva)as usize]);
        }
        Ok(access)
    }
}

// File-backed export resolution and IAT patch construction. Neither stage
// trusts caller-supplied export RVAs; forwarded/data exports fail closed.
pub enum ExportSymbol<'a>{Name(&'a str),Ordinal(u32)}
impl Plan{
    fn image_u32(&self,rva:u32,read:&mut impl FnMut(u64,&mut[u8])->R<()>)->R<u32>{
        let mut b=[0u8;4];self.read_image(rva,&mut b,read)?;Ok(u32::from_le_bytes(b))
    }
    fn image_u16(&self,rva:u32,read:&mut impl FnMut(u64,&mut[u8])->R<()>)->R<u16>{
        let mut b=[0u8;2];self.read_image(rva,&mut b,read)?;Ok(u16::from_le_bytes(b))
    }
    fn export_name_eq(&self,rva:u32,name:&[u8],read:&mut impl FnMut(u64,&mut[u8])->R<()>)->R<bool>{
        if name.is_empty()||name.len()>255||name.contains(&0){return Err("PE64 export name length");}
        let mut b=[0u8;256];
        self.read_image(rva,&mut b[..name.len()+1],read)?;
        Ok(&b[..name.len()]==name&&b[name.len()]==0)
    }
    pub fn resolve_export(&self,symbol:ExportSymbol<'_>,mut read:impl FnMut(u64,&mut[u8])->R<()>)->R<u32>{
        let (r,n)=self.dirs[0];if n<40{return Err("PE64 export directory absent");}
        let mut h=[0u8;40];self.read_image(r,&mut h,&mut read)?;
        let ord_base=dword(&h,16)?;let count=dword(&h,20)?;let names=dword(&h,24)?;
        let funcs=dword(&h,28)?;let name_table=dword(&h,32)?;let ord_table=dword(&h,36)?;
        if count==0||count>65536||names>count||funcs==0||names!=0&&(name_table==0||ord_table==0){return Err("PE64 export table bounds");}
        let ix=match symbol{
            ExportSymbol::Ordinal(v)=>v.checked_sub(ord_base).ok_or("PE64 ordinal absent")?,
            ExportSymbol::Name(name)=>{
                let mut found=None;
                for i in 0..names{
                    let p=name_table.checked_add(i*4).ok_or("PE64 name RVA overflow")?;
                    let nr=self.image_u32(p,&mut read)?;
                    if self.export_name_eq(nr,name.as_bytes(),&mut read)?{
                        let j=ord_table.checked_add(i*2).ok_or("PE64 ordinal table overflow")?;
                        found=Some(self.image_u16(j,&mut read)? as u32);break;
                    }
                }
                found.ok_or("PE64 export name absent")?
            }
        };
        if ix>=count{return Err("PE64 export ordinal range");}
        let v=self.image_u32(funcs.checked_add(ix*4).ok_or("PE64 function table overflow")?,&mut read)?;
        if v>=r&&v-r<n{return Err("PE64 forwarded export unsupported");}
        if v==0||!self.sections.iter().any(|s|s.flags&0x20000000!=0&&v>=s.rva&&v-s.rva<s.raw){return Err("PE64 export not executable");}
        Ok(v)
    }
    pub fn import_patch(&self,slot:u32,target:&Plan,target_base:u64,symbol:ExportSymbol<'_>,mut read_target:impl FnMut(u64,&mut[u8])->R<()>)->R<Patch>{
        if slot%8!=0||!self.sections.iter().any(|s|s.flags&0x40000000!=0&&s.flags&0x20000000==0&&slot>=s.rva&&slot.checked_add(8).is_some_and(|e|e<=s.rva+s.raw)){return Err("PE64 IAT slot range");}
        if target_base==0||target_base&65535!=0||target_base.checked_add(target.size as u64).is_none_or(|e|e>0x0000800000000000){return Err("PE64 target base");}
        let rva=target.resolve_export(symbol,&mut read_target)?;
        Ok(Patch{rva:slot,value:target_base+rva as u64})
    }
    pub fn merge_patches(&self,mut reloc:Vec<Patch>,local:&[Patch])->R<Vec<Patch>>{
        reloc.extend_from_slice(local);reloc.sort_unstable_by_key(|p|p.rva);
        if reloc.iter().any(|p|p.rva.checked_add(8).is_none_or(|e|e>self.size))||reloc.windows(2).any(|w|w[0].rva+8>w[1].rva){return Err("PE64 overlapping import/relocation patches");}
        Ok(reloc)
    }
}

//! Restricted ELF64 executable loader for the first native userland ABI.
//! Static ET_EXEC x86-64 images, bounded RX and RW/NX segments.
//! No dynamic linking, relocations, interpreters, overlapping mappings or W+X.
pub const BASE:u64=0x1_0000_0000;
pub const PAGE:usize=4096;
pub const SEG_PAGES:usize=16;
pub const DATA:u64=BASE+0x10000;
pub const STACK_TOP:u64=BASE+0x31000;
pub const HEAP:u64=BASE+0x40000;
pub struct Image<'a>{pub entry:u64,pub code:&'a[u8],pub code_mem:usize,pub ro:&'a[u8],pub ro_mem:usize,pub data:&'a[u8],pub data_mem:usize}
fn u16_at(b:&[u8],o:usize)->Option<u16>{Some(u16::from_le_bytes(b.get(o..o.checked_add(2)?)?.try_into().ok()?))}
fn u32_at(b:&[u8],o:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(o..o.checked_add(4)?)?.try_into().ok()?))}
fn u64_at(b:&[u8],o:usize)->Option<u64>{Some(u64::from_le_bytes(b.get(o..o.checked_add(8)?)?.try_into().ok()?))}
pub const WORKER_DATA:u64=BASE+0x180000;
pub const WORKER_STACK_TOP:u64=BASE+0x1e1000;
pub const WORKER_CODE_PAGES:usize=384; // total reserved RX and R/NX pages
pub const WORKER_RX_PAGES:usize=320;
pub const WORKER_RO_PAGES:usize=64;
pub const WORKER_RO:u64=BASE+(WORKER_RX_PAGES*PAGE)as u64;
pub const WORKER_DATA_PAGES:usize=64;
pub const WORKER_STACK_PAGES:usize=32;
pub fn parse(b:&[u8])->Option<Image<'_>>{parse_layout(b,false)}
pub fn parse_worker(b:&[u8])->Option<Image<'_>>{parse_layout(b,true)}
fn parse_layout(b:&[u8],worker:bool)->Option<Image<'_>>{
    let cap=if worker{2*1024*1024}else{262144};
    let data_base=if worker{WORKER_DATA}else{DATA};
    if b.len()>cap||b.get(..7)?!=b"\x7fELF\x02\x01\x01"||u16_at(b,16)?!=2||u16_at(b,18)?!=62||u32_at(b,20)?!=1||u16_at(b,52)?!=64||u16_at(b,54)?!=56{return None;}
    let entry=u64_at(b,24)?;let ph=usize::try_from(u64_at(b,32)?).ok()?;let count=u16_at(b,56)? as usize;
    if !(1..=8).contains(&count)||ph<64||ph.checked_add(count*56)?>b.len(){return None;}
    let mut code=None;let mut ro=None;let mut data=None;
    for i in 0..count{
        let o=ph+i*56;let ty=u32_at(b,o)?;let flags=u32_at(b,o+4)?;
        if ty==0||ty==0x6474e551{if ty!=0&&flags&1!=0{return None;}continue;}
        if ty!=1{return None;}
        let off=usize::try_from(u64_at(b,o+8)?).ok()?;let va=u64_at(b,o+16)?;
        let fs=usize::try_from(u64_at(b,o+32)?).ok()?;let ms=usize::try_from(u64_at(b,o+40)?).ok()?;
        let align=u64_at(b,o+48)?;
        if align!=4096||off%PAGE!=0||fs>ms||ms==0||ms>PAGE*if worker{WORKER_CODE_PAGES}else{SEG_PAGES}{return None;}
        let bytes=b.get(off..off.checked_add(fs)?)?;
        match (va,flags){(BASE,5)if code.is_none()&&fs>0&&(!worker||ms<=WORKER_RX_PAGES*PAGE)=>code=Some((bytes,ms)),(v,4)if worker&&v==WORKER_RO&&ro.is_none()&&fs>0&&ms<=WORKER_RO_PAGES*PAGE=>ro=Some((bytes,ms)),(v,6)if v==data_base&&data.is_none()&&ms<=PAGE*if worker{WORKER_DATA_PAGES}else{SEG_PAGES}=>data=Some((bytes,ms)),_=>return None}
    }
    let (code,code_mem)=code?;if entry<BASE||entry>=BASE+code.len()as u64{return None;}
    let (ro,ro_mem)=if worker{ro?}else{(&[][..],0)};let (data,data_mem)=data.unwrap_or((&[],0));Some(Image{entry,code,code_mem,ro,ro_mem,data,data_mem})
}
pub const WORKER_FIXTURE:&[u8]=include_bytes!("../target/hi5-fixture/browser-worker.elf");
pub fn worker_test()->bool{
    let Some(i)=parse_worker(WORKER_FIXTURE)else{return false;};
    if i.code_mem<=512*1024||i.data_mem<=64*1024||i.ro_mem==0||i.entry!=BASE||parse(WORKER_FIXTURE).is_some(){return false;}
    let mut bad=WORKER_FIXTURE.to_vec();let ph=u64_at(&bad,32).unwrap_or(0)as usize;
    bad[ph+4..ph+8].copy_from_slice(&7u32.to_le_bytes());if parse_worker(&bad).is_some(){return false;}
    bad.copy_from_slice(WORKER_FIXTURE);bad[ph+40..ph+48].copy_from_slice(&((WORKER_RX_PAGES*PAGE+1)as u64).to_le_bytes());if parse_worker(&bad).is_some(){return false;}bad.copy_from_slice(WORKER_FIXTURE);bad[ph+56+4..ph+56+8].copy_from_slice(&7u32.to_le_bytes());parse_worker(&bad).is_none()
}
pub const FIXTURE:&[u8]=include_bytes!("../target/hi5-fixture/native-user.elf");
pub fn self_test()->bool{
    let Some(i)=parse(FIXTURE)else{return false;};
    if i.code.len()<=PAGE||i.data.len()<8||i.data_mem<=PAGE{return false;}
    for n in [0,4,63,64]{if parse(&FIXTURE[..n]).is_some(){return false;}}
    let mut v=FIXTURE.to_vec();v[18]=3;if parse(&v).is_some(){return false;}
    v.copy_from_slice(FIXTURE);v[24..32].copy_from_slice(&DATA.to_le_bytes());if parse(&v).is_some(){return false;}
    v.copy_from_slice(FIXTURE);let ph=u64_at(&v,32).unwrap_or(0)as usize;v[ph+4..ph+8].copy_from_slice(&7u32.to_le_bytes());if parse(&v).is_some(){return false;}
    v.copy_from_slice(FIXTURE);v[ph+32..ph+40].copy_from_slice(&u64::MAX.to_le_bytes());parse(&v).is_none()
}

// Real Linux syscall ABI fixture, linked in the existing restricted ET_EXEC window.
pub const LINUX_FIXTURE:&[u8]=include_bytes!("../target/hi5-fixture/linux-abi.elf");

 // HLR dynamic-linker experiment: two bundled Linux ET_DYN objects, eager
 // relocation, no arbitrary library search or untrusted executable input.
pub const HLR_PIE:&[u8]=include_bytes!("../target/hi5-fixture/hlr-pie.elf");
pub const HLR_SHARED:&[u8]=include_bytes!("../target/hi5-fixture/libhlr.so");
pub const HLR_LIB_BIAS:u64=BASE+0x100000;
pub struct HlrSegment<'a>{pub va:u64,pub bytes:&'a[u8],pub mem:usize,pub flags:u32}
pub struct HlrObject<'a>{pub entry:u64,pub segments:alloc::vec::Vec<HlrSegment<'a>>,pub relro:(u64,u64),tags:alloc::vec::Vec<(u64,u64)>}
impl<'a> HlrObject<'a>{
    fn tag(&self,n:u64)->Option<u64>{self.tags.iter().find(|x|x.0==n).map(|x|x.1)}
    fn file(&self,va:u64,n:usize)->Option<&'a[u8]>{
        for s in &self.segments{
            if let Some(o)=va.checked_sub(s.va).and_then(|x|usize::try_from(x).ok()){
                if let Some(b)=s.bytes.get(o..o.checked_add(n)?){return Some(b);}
            }
        }
        None
    }
    fn segment(&self,va:u64,n:usize,flags:u32)->bool{
        self.segments.iter().any(|s|s.flags==flags&&va>=s.va&&va.checked_add(n as u64).is_some_and(|end|end<=s.va+s.mem as u64))
    }
    fn string(&self,off:u64)->Option<&'a[u8]>{
        let size=self.tag(10)?;
        if off>=size||size>4096{return None;}
        let b=self.file(self.tag(5)?.checked_add(off)?,usize::try_from(size-off).ok()?)?;
        Some(&b[..b.iter().position(|&x|x==0)?])
    }
    fn sym(&self,index:u64)->Option<(u64,u8,u16,u64)>{
        if self.tag(11)?!=24{return None;}
        let hash=self.file(self.tag(4)?,8)?;
        let count=u32_at(hash,4)? as u64;
        if index>=count||count>256{return None;}
        let s=self.file(self.tag(6)?.checked_add(index.checked_mul(24)?)?,24)?;
        if *s.get(5)?!=0{return None;}
        Some((u32_at(s,0)? as u64,*s.get(4)?,u16_at(s,6)?,u64_at(s,8)?))
    }
}
pub fn hlr_object(b:&[u8],main:bool)->Option<HlrObject<'_>>{
    if b.len()>262144||b.get(..7)?!=b"\x7fELF\x02\x01\x01"||u16_at(b,16)?!=3||u16_at(b,18)?!=62||u32_at(b,20)?!=1||u16_at(b,52)?!=64||u16_at(b,54)?!=56{return None;}
    let entry=u64_at(b,24)?;
    let ph=usize::try_from(u64_at(b,32)?).ok()?;
    let count=u16_at(b,56)? as usize;
    if ph<64||!(1..=12).contains(&count)||ph.checked_add(count*56)?>b.len(){return None;}
    let mut segments=alloc::vec::Vec::new();let mut dynamic=None;let mut relro=None;let mut interp=false;
    for i in 0..count{
        let o=ph+i*56;let ty=u32_at(b,o)?;let flags=u32_at(b,o+4)?;
        let off=usize::try_from(u64_at(b,o+8)?).ok()?;let va=u64_at(b,o+16)?;
        let fs=usize::try_from(u64_at(b,o+32)?).ok()?;let mem=usize::try_from(u64_at(b,o+40)?).ok()?;
        let align=u64_at(b,o+48)?;
        let bytes=b.get(off..off.checked_add(fs)?)?;
        match ty{
            1=>{
                if !matches!(flags,4|5|6)||align!=4096||va%4096!=off as u64%4096||fs>mem||mem==0||va.checked_add(mem as u64)?>0x20000{return None;}
                let first=va/4096;let last=(va+mem as u64-1)/4096;
                if segments.iter().any(|s:&HlrSegment<'_>|first<=(s.va+s.mem as u64-1)/4096&&s.va/4096<=last){return None;}
                segments.push(HlrSegment{va,bytes,mem,flags});
            },
            2 if dynamic.is_none()&&flags==6&&fs==mem&&fs%16==0&&fs<=512=>dynamic=Some((va,bytes)),
            3 if main&&!interp&&bytes==b"/lib64/ld-linux-x86-64.so.2\0"=>interp=true,
            6 if flags==4=>{},
            0x6474e551 if flags==6=>{},
            0x6474e552 if relro.is_none()&&flags==4=>relro=Some((va,va.checked_add(mem as u64)?)),
            _=>return None,
        }
    }
    let (va,dynbytes)=dynamic?;
    let mut obj=HlrObject{entry,segments,relro:relro?,tags:alloc::vec::Vec::new()};
    if interp!=main||!obj.segment(va,dynbytes.len(),6)||obj.file(va,dynbytes.len())?!=dynbytes||!obj.segment(obj.relro.0,usize::try_from(obj.relro.1.checked_sub(obj.relro.0)?).ok()?,6)||obj.relro.1%4096!=0{return None;}
    // Restricted first objects: all writable pages are covered by RELRO.
    for s in &obj.segments{if s.flags==6&&(s.va/4096!=obj.relro.0/4096||s.va+s.mem as u64!=obj.relro.1){return None;}}
    if main{if !obj.segment(entry,1,5){return None;}}else if entry!=0{return None;}
    let mut ended=false;
    for o in (0..dynbytes.len()).step_by(16){
        let t=u64_at(dynbytes,o)?;let v=u64_at(dynbytes,o+8)?;
        if t==0{if v!=0{return None;}ended=true;continue;}
        if ended||obj.tag(t).is_some(){return None;}
        match t{
            1|2|3|4|5|6|7|8|9|10|11|14|20|21|23|30|0x6ffffef5|0x6ffffff9|0x6ffffffb=>{},
            _=>return None,
        }
        obj.tags.push((t,v));
    }
    if !ended||obj.tag(30)?!=8||obj.tag(0x6ffffffb)?!=if main{0x08000001}else{1}{return None;}
    if main{
        if obj.string(obj.tag(1)?)?!=b"libhlr.so"||obj.tag(14).is_some()||obj.tag(20)?!=7||obj.tag(9)?!=24||obj.tag(21)?!=0{return None;}
    }else{
        if obj.string(obj.tag(14)?)?!=b"libhlr.so"||[1,2,3,7,8,9,20,23,0x6ffffff9].iter().any(|&t|obj.tag(t).is_some()){return None;}
    }
    Some(obj)
}
// Resolve the real SysV symbol name and two genuine RELA relocation classes.
// No dependency recursion, IFUNC, symbol versions, TLS or arbitrary ELF input.
pub fn hlr_relocations(main:&HlrObject<'_>,lib:&HlrObject<'_>)->Option<alloc::vec::Vec<(u64,u64)>>{
    let mut out=alloc::vec::Vec::new();
    let count=main.tag(8)?;
    if count!=24||main.tag(2)?!=24||main.tag(0x6ffffff9)?!=1{return None;}
    for (ptr,kind) in [(main.tag(7)?,8u64),(main.tag(23)?,7u64)]{
        let r=main.file(ptr,24)?;let dest=u64_at(r,0)?;let info=u64_at(r,8)?;let add=u64_at(r,16)?;
        if dest%8!=0||dest<main.relro.0||dest.checked_add(8)?>main.relro.1||!main.segment(dest,8,6)||info&0xffffffff!=kind||out.iter().any(|x:&(u64,u64)|x.0==dest){return None;}
        let value=if kind==8{
            if info>>32!=0||!main.segment(add,1,5){return None;}BASE.checked_add(add)?
        }else{
            if add!=0{return None;}
            let (name,info,section,value)=main.sym(info>>32)?;
            if info!=0x12||section!=0||value!=0{return None;}
            let name=main.string(name)?;
            let n=u32_at(lib.file(lib.tag(4)?,8)?,4)? as u64;
            if n>256{return None;}
            let mut resolved=None;
            for i in 1..n{
                let (s,b,sh,va)=lib.sym(i)?;
                if b==0x12&&sh!=0&&sh<0xff00&&lib.string(s)?==name&&lib.segment(va,1,5){
                    if resolved.is_some(){return None;}
                    resolved=HLR_LIB_BIAS.checked_add(va);
                }
            }
            resolved?
        };
        out.push((dest,value));
    }
    Some(out)
}

pub const HLR_MEMORY:&[u8]=include_bytes!("../target/hi5-fixture/hlr-memory.elf");

pub const HLR_SERVICES:&[u8]=include_bytes!("../target/hi5-fixture/hlr-services.elf");

 // Standard high-address static Linux ET_EXEC, linked against genuine musl.
 // No dynamic interpreter, arbitrary user binaries, low identity map or W+X.
pub const HLR_MUSL:&[u8]=include_bytes!("../target/hi5-fixture/hlr-musl.elf");
pub struct HlrStatic<'a>{
    pub entry:u64,pub phdr:u64,pub phnum:u64,pub segments:alloc::vec::Vec<HlrSegment<'a>>,pub relro:Option<(u64,u64)>
}
pub const HLR_GLIBC:&[u8]=include_bytes!("../target/hi5-fixture/hlr-glibc.elf");
pub fn hlr_static(b:&[u8])->Option<HlrStatic<'_>>{hlr_static_layout(b,false)}
pub fn hlr_glibc(b:&[u8])->Option<HlrStatic<'_>>{hlr_static_layout(b,true)}
fn hlr_static_layout(b:&[u8],pie:bool)->Option<HlrStatic<'_>>{
    let bias=if pie{BASE}else{0};let cap=if pie{0x140000}else{0x40000};
    if b.len()>(if pie{2*1024*1024}else{512*1024})||b.get(..7)?!=b"\x7fELF\x02\x01\x01"||u16_at(b,16)?!=(if pie{3}else{2})||u16_at(b,18)?!=62||u32_at(b,20)?!=1||u16_at(b,52)?!=64||u16_at(b,54)?!=56{return None;}
    let entry=u64_at(b,24)?.checked_add(bias)?;
    let ph=usize::try_from(u64_at(b,32)?).ok()?;
    let count=u16_at(b,56)? as usize;
    if ph<64||!(1..=16).contains(&count)||ph.checked_add(count*56)?>b.len(){return None;}
    let mut segments=alloc::vec::Vec::new();
    let mut phdr=None;let mut relro=None;let mut tls=None;let mut nonexec_stack=false;let mut dynamic=None;
    for i in 0..count{
        let o=ph+i*56;
        let ty=u32_at(b,o)?;let flags=u32_at(b,o+4)?;
        let off=usize::try_from(u64_at(b,o+8)?).ok()?;let va=u64_at(b,o+16)?.checked_add(bias)?;
        let fs=usize::try_from(u64_at(b,o+32)?).ok()?;let mem=usize::try_from(u64_at(b,o+40)?).ok()?;
        let align=u64_at(b,o+48)?;
        let bytes=b.get(off..off.checked_add(fs)?)?;
        match ty{
            1=>{
                if !matches!(flags,4|5|6)||align!=4096||va%4096!=off as u64%4096||fs>mem||mem==0||va<BASE||va.checked_add(mem as u64)?>BASE+cap{return None;}
                let first=va/4096;let last=(va+mem as u64-1)/4096;
                if segments.iter().any(|s:&HlrSegment<'_>|first<=(s.va+s.mem as u64-1)/4096&&s.va/4096<=last){return None;}
                if off==0&&flags==4&&fs>=ph+count*56{phdr=Some(va.checked_add(ph as u64)?);}
                segments.push(HlrSegment{va,bytes,mem,flags});
            },
            2 if pie&&dynamic.is_none()&&flags==6&&fs==mem&&fs%16==0&&fs<=4096=>dynamic=Some((va,bytes)),
            4|0x6474e550|0x6474e553 if flags==4=>{}, // notes, unwind header, properties
            6 if flags==4=>{}, // PT_PHDR validated through covering LOAD
            7 if tls.is_none()&&flags==4&&fs<=mem&&mem<=4096&&align.is_power_of_two()&&align<=4096=>tls=Some((va,mem)),
            0x6474e551 if !nonexec_stack&&flags==6=>nonexec_stack=true,
            0x6474e552 if relro.is_none()&&flags==4=>relro=Some((va,va.checked_add(mem as u64)?)),
            _=>return None,
        }
    }
    if !nonexec_stack||!segments.iter().any(|s|s.flags==5&&entry>=s.va&&entry<s.va+s.bytes.len()as u64){return None;}
    let (tv,tm)=tls?;
    if !segments.iter().any(|s|s.flags==6&&tv>=s.va&&tv.checked_add(tm as u64).is_some_and(|end|end<=s.va+s.mem as u64)){return None;}
    if let Some((start,end))=relro{
        if end%4096!=0||!segments.iter().any(|s|s.flags==6&&start>=s.va&&end<=s.va+s.mem as u64){return None;}
    }
    if pie{
        let (va,bytes)=dynamic?;
        if !segments.iter().any(|s|s.flags==6&&va>=s.va&&va.checked_add(bytes.len()as u64).is_some_and(|end|end<=s.va+s.bytes.len()as u64)&&s.bytes.get((va-s.va)as usize..(va-s.va)as usize+bytes.len())==Some(bytes)){return None;}
        let mut ended=false;let mut is_pie=false;
        for n in (0..bytes.len()).step_by(16){
            let t=u64_at(bytes,n)?;let v=u64_at(bytes,n+8)?;
            if t==0{if v!=0{return None;}ended=true;continue;}
            // Glibc owns the actual self-relocation; no external dependencies,
            // interpreter, text relocations, search paths or writable text.
            if ended||matches!(t,1|15|22|29)||t==30&&v&4!=0{return None;}
            if t==0x6ffffffb{is_pie=v&0x08000000!=0;}
        }
        if !ended||!is_pie||relro.is_none(){return None;}
    }
    Some(HlrStatic{entry,phdr:phdr?,phnum:count as u64,segments,relro})
}

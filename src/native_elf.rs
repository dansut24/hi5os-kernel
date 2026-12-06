//! Restricted ELF64 executable loader for the first native userland ABI.
//! Static ET_EXEC x86-64 images, bounded RX and RW/NX segments.
//! Static legacy loaders plus an isolated ET_DYN relative-relocation probe.
//! No external dynamic linking, interpreters, overlapping mappings or W+X.
pub const BASE:u64=0x1_0000_0000;
pub const PAGE:usize=4096;
pub const SEG_PAGES:usize=16;
pub const DATA:u64=BASE+0x10000;
pub const STACK_TOP:u64=BASE+0x31000;
pub const HEAP:u64=BASE+0x40000;
#[derive(Clone,Copy)]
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

// First native PIE subset: exactly two disjoint PT_LOADs and one PT_DYNAMIC.
// Relative relocations only; no symbol binding, PLT, TLS, dependencies or interpreter.
pub const PIE_FIXTURE:&[u8]=include_bytes!("../target/hi5-fixture/native-pie.elf");
const PIE_DATA:u64=DATA-BASE;
pub struct Pie<'a>{pub image:Image<'a>,rela:&'a[u8]}
impl Pie<'_>{
    // Destination is the fresh private RW/NX backing, never a guest pointer.
    pub fn relocate(&self,dst:&mut[u8])->Option<()>{
        if dst.len()<self.image.data_mem{return None;}
        for i in (0..self.rela.len()).step_by(24){
            let o=usize::try_from(u64_at(self.rela,i)?.checked_sub(PIE_DATA)?).ok()?;
            let v=BASE.checked_add(u64_at(self.rela,i+16)?)?;
            dst.get_mut(o..o.checked_add(8)?)?.copy_from_slice(&v.to_le_bytes());
        }
        Some(())
    }
}
pub fn parse_pie(b:&[u8])->Option<Pie<'_>>{
    if b.len()>262144||b.get(..7)?!=b"\x7fELF\x02\x01\x01"||u16_at(b,16)?!=3||u16_at(b,18)?!=62||u32_at(b,20)?!=1||u16_at(b,52)?!=64||u16_at(b,54)?!=56||u16_at(b,56)?!=3{return None;}
    let ph=usize::try_from(u64_at(b,32)?).ok()?;
    if ph<64||ph.checked_add(168)?>b.len(){return None;}
    let mut code=None;let mut data=None;let mut dynamic=None;
    for i in 0..3{
        let o=ph+i*56;let ty=u32_at(b,o)?;let flags=u32_at(b,o+4)?;
        let off=usize::try_from(u64_at(b,o+8)?).ok()?;let va=u64_at(b,o+16)?;
        let fs=usize::try_from(u64_at(b,o+32)?).ok()?;let ms=usize::try_from(u64_at(b,o+40)?).ok()?;
        let align=u64_at(b,o+48)?;
        if fs==0||fs>ms||ms>SEG_PAGES*PAGE{return None;}
        let bytes=b.get(off..off.checked_add(fs)?)?;
        match (ty,va,flags){
            (1,0,5) if code.is_none()&&align==PAGE as u64&&off%PAGE==0=>code=Some((bytes,ms,off)),
            (1,PIE_DATA,6) if data.is_none()&&align==PAGE as u64&&off%PAGE==0=>data=Some((bytes,ms,off)),
            (2,v,6) if dynamic.is_none()&&v>=PIE_DATA&&align==8&&fs==ms&&fs%16==0=>dynamic=Some((bytes,v,off)),
            _=>return None,
        }
    }
    let(code,code_mem,co)=code?;let(data,data_mem,doff)=data?;let(dynbytes,dva,dof)=dynamic?;
    if co<ph+168||doff<ph+168||!(co.checked_add(code.len())?<=doff||doff.checked_add(data.len())?<=co){return None;}
    let drel=usize::try_from(dva.checked_sub(PIE_DATA)?).ok()?;
    if doff.checked_add(drel)?!=dof||drel.checked_add(dynbytes.len())?>data.len(){return None;}
    let mut ra=None;let mut rs=None;let mut re=None;let mut rc=None;let mut seen=[0u64;16];let mut used=0;
    let mut terminated=false;
    for i in (0..dynbytes.len()).step_by(16){
        let tag=u64_at(dynbytes,i)?;let value=u64_at(dynbytes,i+8)?;
        if terminated{if tag!=0||value!=0{return None;}continue;}
        if tag==0{if value!=0{return None;}terminated=true;continue;}
        if used==seen.len()||seen[..used].contains(&tag){return None;}seen[used]=tag;used+=1;
        match tag{
            7=>ra=Some(value),8=>rs=Some(value),9=>re=Some(value),0x6ffffff9=>rc=Some(value),
            0x6ffffffb if value==0x08000000=>{},21 if value==0=>{},
            4|5|6|0x6ffffef5 if value>=PIE_DATA&&value<PIE_DATA+data.len()as u64=>{},
            10 if value<=data.len()as u64=>{},11 if value==24=>{},
            _=>return None,
        }
    }
    if !terminated||re?!=24{return None;}
    let off=usize::try_from(ra?.checked_sub(PIE_DATA)?).ok()?;
    let n=usize::try_from(rs?).ok()?;
    if n==0||n%24!=0||n/24>256||rc.is_some_and(|x|x!=(n/24)as u64)||off<drel.checked_add(dynbytes.len())?{return None;}
    let rela=data.get(off..off.checked_add(n)?)?;
    for i in (0..n).step_by(24){
        let dest=u64_at(rela,i)?;let add=u64_at(rela,i+16)?;
        let rel=usize::try_from(dest.checked_sub(PIE_DATA)?).ok()?;
        // Reject text/metadata writes, unaligned/duplicate targets and nonlocal addends.
        if u64_at(rela,i+8)?!=8||rel%8!=0||rel.checked_add(8)?>drel||
           !(add<code_mem as u64||(add>=PIE_DATA&&add<PIE_DATA+data_mem as u64))||
           (0..i).step_by(24).any(|j|u64_at(rela,j)==Some(dest)){return None;}
    }
    let entry=u64_at(b,24)?;
    if entry>=code.len()as u64{return None;}
    Some(Pie{image:Image{entry:BASE.checked_add(entry)?,code,code_mem,ro:&[],ro_mem:0,data,data_mem},rela})
}
pub fn pie_test()->bool{
    let Some(p)=parse_pie(PIE_FIXTURE)else{return false;};
    if p.image.entry!=BASE||parse(PIE_FIXTURE).is_some(){return false;}
    let mut dst=p.image.data.to_vec();
    dst.resize(p.image.data_mem,0);
    if p.relocate(&mut dst).is_none()||dst==p.image.data{return false;}
    let ph=u64_at(PIE_FIXTURE,32).unwrap_or(0)as usize;
    let mut bad=PIE_FIXTURE.to_vec();
    for (off,value) in [(ph+4,7u32),(ph+56*2,3u32)]{
        bad.copy_from_slice(PIE_FIXTURE);bad[off..off+4].copy_from_slice(&value.to_le_bytes());
        if parse_pie(&bad).is_some(){return false;}
    }
    let roff=p.rela.as_ptr() as usize-PIE_FIXTURE.as_ptr() as usize;
    for (off,value) in [(roff,0u64),(roff+8,1),(roff+16,u64::MAX),(roff,PIE_DATA+1)]{
        bad.copy_from_slice(PIE_FIXTURE);bad[off..off+8].copy_from_slice(&value.to_le_bytes());
        if parse_pie(&bad).is_some(){return false;}
    }
    true
}

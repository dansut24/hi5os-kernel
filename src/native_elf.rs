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

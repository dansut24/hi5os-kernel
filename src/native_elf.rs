//! Restricted ELF64 executable loader for the first native userland ABI.
//! Only static ET_EXEC x86-64 images, one RX code page and optional RW/NX data page.
//! No dynamic linking, relocations, interpreters, overlapping mappings or W+X.
pub const BASE:u64=0x1_0000_0000;
const PAGE:usize=4096;
pub struct Image<'a>{pub entry:u64,pub code:&'a[u8],pub data:&'a[u8]}
fn u16_at(b:&[u8],o:usize)->Option<u16>{Some(u16::from_le_bytes(b.get(o..o.checked_add(2)?)?.try_into().ok()?))}
fn u32_at(b:&[u8],o:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(o..o.checked_add(4)?)?.try_into().ok()?))}
fn u64_at(b:&[u8],o:usize)->Option<u64>{Some(u64::from_le_bytes(b.get(o..o.checked_add(8)?)?.try_into().ok()?))}
pub fn parse(b:&[u8])->Option<Image<'_>>{
    if b.len()>65536||b.get(..7)?!=b"\x7fELF\x02\x01\x01"||u16_at(b,16)?!=2||u16_at(b,18)?!=62||u32_at(b,20)?!=1||u16_at(b,52)?!=64||u16_at(b,54)?!=56{return None;}
    let entry=u64_at(b,24)?;let ph=usize::try_from(u64_at(b,32)?).ok()?;let count=u16_at(b,56)? as usize;
    if !(1..=8).contains(&count)||ph<64||ph.checked_add(count*56)?>b.len(){return None;}
    let mut code=None;let mut data=None;
    for i in 0..count{
        let o=ph+i*56;let ty=u32_at(b,o)?;let flags=u32_at(b,o+4)?;
        if ty==0||ty==0x6474e551{if ty!=0&&flags&1!=0{return None;}continue;}
        if ty!=1{return None;}
        let off=usize::try_from(u64_at(b,o+8)?).ok()?;let va=u64_at(b,o+16)?;
        let fs=usize::try_from(u64_at(b,o+32)?).ok()?;let ms=usize::try_from(u64_at(b,o+40)?).ok()?;
        let align=u64_at(b,o+48)?;
        if align!=4096||off%PAGE!=0||fs>ms||ms==0||ms>PAGE{return None;}
        let bytes=b.get(off..off.checked_add(fs)?)?;
        match (va,flags){(BASE,5)if code.is_none()&&fs>0=>code=Some(bytes),(v,6)if v==BASE+PAGE as u64&&data.is_none()=>data=Some(bytes),_=>return None}
    }
    let code=code?;if entry<BASE||entry>=BASE+code.len()as u64{return None;}
    Some(Image{entry,code,data:data.unwrap_or(&[])})
}
pub const FIXTURE:&[u8]=include_bytes!("../target/hi5-fixture/native-user.elf");
pub fn self_test()->bool{
    let Some(i)=parse(FIXTURE)else{return false;};
    if i.code.is_empty()||i.data.len()<8{return false;}
    for n in [0,4,63,64]{if parse(&FIXTURE[..n]).is_some(){return false;}}
    let mut v=FIXTURE.to_vec();v[18]=3;if parse(&v).is_some(){return false;}
    v.copy_from_slice(FIXTURE);v[24..32].copy_from_slice(&(BASE+4096).to_le_bytes());if parse(&v).is_some(){return false;}
    v.copy_from_slice(FIXTURE);let ph=u64_at(&v,32).unwrap_or(0)as usize;v[ph+4..ph+8].copy_from_slice(&7u32.to_le_bytes());if parse(&v).is_some(){return false;}
    v.copy_from_slice(FIXTURE);v[ph+32..ph+40].copy_from_slice(&u64::MAX.to_le_bytes());parse(&v).is_none()
}

//! Native staging/confirmation. No automatic download or unsigned publisher claim.
use crate::{disk::UpdateDisk,update_format as f};
use core::sync::atomic::{AtomicU32,Ordering};
static BOOT_GEN:AtomicU32=AtomicU32::new(0);
static BOOT_RELEASE:AtomicU32=AtomicU32::new(0);
static mut BOOT_HASH:[u8;32]=[0;32];
pub fn capture_token(b:&[u8]){if b.len()==48&&&b[..8]==f::TOKEN{let gen=u32::from_le_bytes(b[8..12].try_into().unwrap());let rel=u32::from_le_bytes(b[12..16].try_into().unwrap());if gen!=0&&rel!=0{unsafe{core::ptr::addr_of_mut!(BOOT_HASH).write(b[16..48].try_into().unwrap());}BOOT_RELEASE.store(rel,Ordering::Relaxed);BOOT_GEN.store(gen,Ordering::Relaxed);}}}
pub fn candidate_boot()->bool{BOOT_GEN.load(Ordering::Relaxed)!=0}
pub fn token_matches(s:f::State)->bool{BOOT_GEN.load(Ordering::Relaxed)==s.gen&&BOOT_RELEASE.load(Ordering::Relaxed)==s.payload.release&&unsafe{core::ptr::addr_of!(BOOT_HASH).read()}==s.payload.hash}
pub fn state(d:&mut UpdateDisk)->Result<Option<(u64,f::State)>,&'static str>{let mut a=[0;512];let mut b=[0;512];if !d.read_state(1,&mut a)||!d.read_state(2,&mut b){return Err("Update state read failed");}f::read_pair(&a,&b,d.payload)}
fn change(d:&mut UpdateDisk,old:Option<(u64,f::State)>,phase:u8)->Result<(),&'static str>{let(l,s)=f::transition(old,d.payload,phase)?;let b=s.encode();let mut got=[0;512];if !d.write_state(l,&b)||!d.read_state(l,&mut got)||got!=b||state(d)?!=Some((l,s)){return Err("Update state commit failed");}Ok(())}
pub fn stage(d:&mut UpdateDisk,expected:&[u8])->Result<(),&'static str>{
    if candidate_boot(){return Err("Return to recovery kernel before staging");}
    let hash=f::parse_hash(expected).ok_or("Enter 64 trusted SHA-256 hex digits")?;
    if hash!=d.payload.hash{return Err("Trusted digest does not match package");}
    let old=state(d)?;f::transition(old,d.payload,f::STAGED)?;
    if d.digest()!=Some(hash){return Err("Candidate SHA-256 verification failed");}
    change(d,old,f::STAGED)
}
pub fn confirm(d:&mut UpdateDisk)->Result<(),&'static str>{let old=state(d)?;let (_,s)=old.ok_or("No trial boot")?;if s.phase!=f::ATTEMPTED||!token_matches(s){return Err("Not the currently attempted candidate");}change(d,old,f::CONFIRMED)}
pub fn rollback(d:&mut UpdateDisk)->Result<(),&'static str>{let old=state(d)?;change(d,old,f::ROLLED_BACK)}
pub fn self_test()->bool{f::self_test()&&crate::update_sha::digest(b"abc")==f::parse_hash(b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad").unwrap()}

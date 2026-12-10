//! Single local desktop account and bounded session security. Not a kernel security principal or encrypted storage.
use crate::{security,trial::sha256};
pub const ROUNDS:u32=600_000;
#[derive(Clone,Copy,PartialEq,Eq)]pub struct Account{pub name:[u8;32],pub len:u8,pub host:[u8;32],pub host_len:u8,pub region:u8,pub dark:bool,pub salt:[u8;16],pub verifier:[u8;32]}
pub fn valid_name(s:&[u8])->bool{!s.is_empty()&&s.len()<=32&&s[0].is_ascii_alphanumeric()&&s.iter().all(|b|b.is_ascii_alphanumeric()||*b==b'-'||*b==b'_')}
pub fn wipe(s:&mut[u8]){for x in s{unsafe{core::ptr::write_volatile(x,0);}}core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);}
fn hmac(key:&[u8],msg:&[u8])->[u8;32]{
    let mut inner=[0x36u8;96];let mut outer=[0x5cu8;96];
    for(i,k)in key.iter().enumerate(){inner[i]^=*k;outer[i]^=*k;}
    inner[64..64+msg.len()].copy_from_slice(msg);let mut digest=sha256(&inner[..64+msg.len()]);
    outer[64..].copy_from_slice(&digest);let out=sha256(&outer);wipe(&mut digest);wipe(&mut inner);wipe(&mut outer);out
}
fn derive(password:&[u8],salt:&[u8],rounds:u32)->[u8;32]{let mut block=[0u8;32];block[..salt.len()].copy_from_slice(salt);block[salt.len()+3]=1;let mut u=hmac(password,&block[..salt.len()+4]);let mut out=u;for _ in 1..rounds{u=hmac(password,&u);for i in 0..32{out[i]^=u[i];}}wipe(&mut u);out}
pub fn self_test()->bool{derive(b"password",b"salt",2)==[0xae,0x4d,0x0c,0x95,0xaf,0x6b,0x46,0xd3,0x2d,0x0a,0xdf,0xf9,0x28,0xf0,0x6d,0xd0,0x2a,0x30,0x3f,0x8e,0xf3,0xc2,0x51,0xdf,0xd6,0xe2,0xd8,0x5a,0x95,0x47,0x4c,0x43]}
impl Account{
    pub fn new(name:&[u8],host:&[u8],region:u8,dark:bool,password:&[u8])->Option<Self>{if !valid_name(name)||!valid_name(host)||region>1||!(12..=64).contains(&password.len()){return None;}let mut salt=[0;16];if !security::random(&mut salt)||salt==[0;16]{return None;}let mut n=[0;32];n[..name.len()].copy_from_slice(name);let mut h=[0;32];h[..host.len()].copy_from_slice(host);Some(Self{name:n,len:name.len()as u8,host:h,host_len:host.len()as u8,region,dark,salt,verifier:derive(password,&salt,ROUNDS)})}
    pub fn verify(&self,password:&[u8])->bool{if password.len()>64{return false;}let mut got=derive(password,&self.salt,ROUNDS);let mut diff=0;for i in 0..32{diff|=got[i]^self.verifier[i];}wipe(&mut got);diff==0}
    pub fn username(&self)->&str{core::str::from_utf8(&self.name[..self.len as usize]).unwrap_or("?")}
}

pub const IDLE_TICKS:u64=5*60*100;
pub const ADMIN_FRESH_TICKS:u64=10*60*100;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Event{Login,Rejected,Locked,IdleLocked,AdminReauth,AdminAllowed}
impl Event{pub fn label(self)->&'static str{match self{Self::Login=>"Sign-in successful",Self::Rejected=>"Sign-in rejected",Self::Locked=>"Workspace locked",Self::IdleLocked=>"Idle lock",Self::AdminReauth=>"Admin reauthentication required",Self::AdminAllowed=>"Admin action authorised"}}}
#[derive(Clone,Copy)]
pub struct Audit{pub tick:u64,pub event:Event}
pub struct SessionGuard{active:bool,failures:u8,retry:u64,last_input:u64,authenticated:u64,audit:[Option<Audit>;16]}
impl SessionGuard{
    pub const fn new()->Self{Self{active:false,failures:0,retry:0,last_input:0,authenticated:0,audit:[None;16]}}
    pub fn record(&mut self,now:u64,event:Event){self.audit.copy_within(0..15,1);self.audit[0]=Some(Audit{tick:now,event});}
    pub fn audit(&self)->&[Option<Audit>;16]{&self.audit}
    pub fn permitted(&self,now:u64)->bool{!self.active&&now>=self.retry}
    pub fn rejected(&mut self,now:u64)->u64{self.active=false;self.failures=self.failures.saturating_add(1);let delay=(300u64<<self.failures.saturating_sub(1).min(5)).min(6000);self.retry=now.saturating_add(delay);self.record(now,Event::Rejected);delay}
    pub fn signed_in(&mut self,now:u64){self.active=true;self.failures=0;self.retry=0;self.last_input=now;self.authenticated=now;self.record(now,Event::Login);}
    pub fn locked(&mut self,now:u64,event:Event){self.active=false;self.authenticated=0;self.last_input=0;self.record(now,event);}
    pub fn touch(&mut self,now:u64){if self.active{self.last_input=now;}}
    pub fn idle(&self,now:u64)->bool{self.active&&now.saturating_sub(self.last_input)>=IDLE_TICKS}
    pub fn admin_fresh(&self,now:u64)->bool{self.active&&now.saturating_sub(self.authenticated)<ADMIN_FRESH_TICKS}
}
pub fn session_test()->bool{
    let mut g=SessionGuard::new();
    if g.admin_fresh(0)||g.idle(999999)||!g.permitted(0){return false;}
    if g.rejected(10)!=300||g.permitted(309)||!g.permitted(310)||g.rejected(310)!=600||g.permitted(909)||!g.permitted(910){return false;}
    for i in 0..20{g.rejected(1000+i);}
    if g.rejected(2000)!=6000||g.permitted(7999)||!g.permitted(8000){return false;}
    g.signed_in(8000);if !g.admin_fresh(8000)||g.permitted(8000)||g.idle(8000+IDLE_TICKS-1)||!g.idle(8000+IDLE_TICKS){return false;}
    g.touch(9000);if g.idle(9000+IDLE_TICKS-1)||!g.idle(9000+IDLE_TICKS)||g.admin_fresh(8000+ADMIN_FRESH_TICKS){return false;}
    g.locked(40000,Event::IdleLocked);if g.admin_fresh(40000)||g.idle(999999)||!g.permitted(40000){return false;}
    g.signed_in(41000);g.locked(41001,Event::Locked);if g.rejected(41002)!=300{return false;}
    g.audit().iter().flatten().count()==16&&g.audit()[0].is_some_and(|v|v.event==Event::Rejected)&&g.audit()[1].is_some_and(|v|v.event==Event::Locked)
}

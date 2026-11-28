//! Explicitly enrolled, session-scoped native management agent.
//! No remote job execution, unattended control, or unencrypted key persistence.
use crate::{rmm_protocol as wire,net::Nic,platform as p,serial,security};
use alloc::vec;
pub struct Agent{pub entering:bool,pub len:usize,token:[u8;wire::TOKEN_MAX],pub credentials:Option<wire::Credentials>,pub msg:&'static str,pub next:u64}
impl Agent{
 pub fn new()->Self{Self{entering:false,len:0,token:[0;wire::TOKEN_MAX],credentials:None,msg:"Not enrolled - type rmm to start",next:0}}
 pub fn cancel_input(&mut self){wire::wipe(&mut self.token);self.len=0;self.entering=false;}
 pub fn stop(&mut self){self.cancel_input();self.credentials=None;self.next=0;self.msg="Agent stopped locally";serial::line("H5K: RMM_STOPPED");}
 pub fn start(&mut self){self.cancel_input();if self.credentials.is_some(){self.msg="Already enrolled - use rmmstatus or rmmstop";return;}self.entering=true;self.msg="Enter a one-time tenant enrollment token";serial::line("H5K: RMM_INPUT_READY");}
 pub fn input(&mut self,b:u8){if self.len<self.token.len()&&wire::token_byte(b){self.token[self.len]=b;self.len+=1;}}
 pub fn backspace(&mut self){if self.len>0{self.len-=1;self.token[self.len]=0;}}
 pub fn enroll(&mut self,nic:&mut Nic,name:&[u8]){
   if !self.entering||self.len==0||self.credentials.is_some(){self.cancel_input();return;}
   self.entering=false;let mut fingerprint=[0u8;32];let mut hex=[0u8;64];
   if !security::random(&mut fingerprint){self.cancel_input();self.msg="Hardware entropy unavailable";return;}
   for (i,b) in fingerprint.iter().enumerate(){hex[i*2]=b"0123456789abcdef"[(b>>4)as usize];hex[i*2+1]=b"0123456789abcdef"[(b&15)as usize];}
   wire::wipe(&mut fingerprint);
   let request=wire::enroll(&self.token[..self.len],name,&hex);self.cancel_input();
   let Some(request)=request else{self.msg="Invalid enrollment input";return;};
   let mut response=wire::Secret(vec![0;16*1024]);
   let pre=wire::preflight();
   match nic.rmm_request(wire::host().as_bytes(),&pre.0,&mut response.0){
    Ok((200,n))if wire::capability(&response.0[..n])=>{},
    _=>{self.msg="Server has not advertised native Hi5OS support";serial::line("H5K: RMM_CAPABILITY_BLOCKED");return;}
   }
   wire::wipe(&mut response.0);
   match nic.rmm_request(wire::host().as_bytes(),&request.0,&mut response.0){
    Ok((201,n))=>{if let Some(c)=wire::credentials(&response.0[..n]){self.credentials=Some(c);self.msg="Tenant enrollment accepted - session only";self.next=p::ticks()+6000;serial::line("H5K: RMM_ENROLLED");}else{self.msg="Enrollment reply invalid";serial::line("H5K: RMM_ENROLL_REJECTED");}},
    Ok(_)=>{self.msg="Enrollment rejected by server";serial::line("H5K: RMM_ENROLL_REJECTED");},
    Err(_)=>{self.msg="Enrollment transport failed - check network and token";serial::line("H5K: RMM_ENROLL_FAILED");}
   }
 }
 pub fn ping(&mut self,nic:&mut Nic){
   let Some(c)=self.credentials.as_ref()else{self.msg="Enroll first";return;};
   let req=wire::telemetry(c,p::ticks()/100);let mut response=wire::Secret(vec![0;16*1024]);self.next=p::ticks()+6000;
   match nic.rmm_request(wire::host().as_bytes(),&req.0,&mut response.0){
    Ok((200,n))if wire::success(&response.0[..n])=>{self.msg="Authenticated telemetry accepted";serial::line("H5K: RMM_TELEMETRY_OK");},
    Ok((401|403,_))=>{self.credentials=None;self.next=0;self.msg="Device authorization revoked - enroll again";serial::line("H5K: RMM_AUTH_REVOKED");},
    _=>{self.msg="Telemetry failed - retry after 60 seconds";serial::line("H5K: RMM_TELEMETRY_FAILED");}
   }
 }
}

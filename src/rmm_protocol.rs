//! Bounded RMM enrollment/telemetry wire format; no credentials in images or logs.
use alloc::{vec::Vec,format};
pub const TOKEN_MAX:usize=200;
pub const LIVE_HOST:&str="api.hi5central.com";
pub const FIXTURE_HOST:&str="tls.test";
pub fn fixture()->bool{option_env!("HI5_RMM_FIXTURE")==Some("1")}
pub fn host()->&'static str{if fixture(){FIXTURE_HOST}else{LIVE_HOST}}
pub fn build()->&'static str{option_env!("GITHUB_RUN_NUMBER").filter(|v|!v.is_empty()&&v.len()<=16&&v.bytes().all(|b|b.is_ascii_digit())).unwrap_or("local")}
pub fn wipe(v:&mut[u8]){for b in v{unsafe{core::ptr::write_volatile(b,0);}}core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);}
pub struct Secret(pub Vec<u8>);
impl Drop for Secret{fn drop(&mut self){wipe(&mut self.0);}}
pub fn token_byte(b:u8)->bool{b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'|b'.')}
fn token(v:&[u8])->bool{!v.is_empty()&&v.len()<=TOKEN_MAX&&v.iter().copied().all(token_byte)}
fn uuid(v:&[u8])->bool{v.len()==36&&v.iter().enumerate().all(|(i,b)|if [8,13,18,23].contains(&i){*b==b'-'}else{b.is_ascii_hexdigit()})&&v.iter().any(|b|b.is_ascii_hexdigit()&&*b!=b'0')}
fn safe_name(v:&[u8])->bool{!v.is_empty()&&v.len()<=32&&v.iter().all(|b|b.is_ascii_alphanumeric()||matches!(*b,b'-'|b'_'))}
#[derive(Clone,Copy,PartialEq,Eq)]
enum Val<'a>{Str(&'a[u8]),Bool(bool),Null}
struct Cursor<'a>{b:&'a[u8],i:usize}
impl<'a> Cursor<'a>{
 fn ws(&mut self){while self.b.get(self.i).is_some_and(|b|b.is_ascii_whitespace()){self.i+=1;}}
 fn eat(&mut self,b:u8)->bool{self.ws();if self.b.get(self.i)==Some(&b){self.i+=1;true}else{false}}
 fn word(&mut self,s:&[u8])->bool{self.ws();if self.b[self.i..].starts_with(s){self.i+=s.len();true}else{false}}
 fn string(&mut self)->Option<&'a[u8]>{if !self.eat(b'"'){return None;}let start=self.i;while let Some(&b)=self.b.get(self.i){if b==b'"'{let s=&self.b[start..self.i];self.i+=1;return Some(s);}if !(32..127).contains(&b)||b==b'\\'{return None;}self.i+=1;}None}
 fn value(&mut self)->Option<Val<'a>>{self.ws();if self.b.get(self.i)==Some(&b'"'){return Some(Val::Str(self.string()?));}if self.word(b"true"){Some(Val::Bool(true))}else if self.word(b"false"){Some(Val::Bool(false))}else if self.word(b"null"){Some(Val::Null)}else{None}}
}
fn object(b:&[u8])->Option<Vec<(&[u8],Val<'_>)>>{
 if b.len()>8192{return None;}let mut c=Cursor{b,i:0};let mut out=Vec::new();
 if !c.eat(b'{'){return None;}if !c.eat(b'}'){loop{let k=c.string()?;if k.is_empty()||k.len()>64||out.len()>=16||out.iter().any(|(old,_)|*old==k)||!c.eat(b':'){return None;}let v=c.value()?;out.push((k,v));if c.eat(b'}'){break;}if !c.eat(b','){return None;}}}c.ws();(c.i==b.len()).then_some(out)
}
fn field<'a>(o:&[(&[u8],Val<'a>)],key:&[u8])->Option<Val<'a>>{o.iter().find(|(k,_)|*k==key).map(|(_,v)|*v)}
pub fn capability(b:&[u8])->bool{object(b).is_some_and(|o|field(&o,b"success")==Some(Val::Bool(true))&&field(&o,b"hi5os")==Some(Val::Bool(true)))}
pub fn success(b:&[u8])->bool{object(b).is_some_and(|o|field(&o,b"success")==Some(Val::Bool(true)))}
pub struct Credentials{pub id:Vec<u8>,pub tenant:Vec<u8>,pub key:Secret}
pub fn credentials(b:&[u8])->Option<Credentials>{
 let o=object(b)?;if field(&o,b"success")!=Some(Val::Bool(true)){return None;}
 let Val::Str(id)=field(&o,b"device_id")? else{return None;};
 let Val::Str(tenant)=field(&o,b"tenant_id")? else{return None;};
 let Val::Str(key)=field(&o,b"device_key")? else{return None;};
 if !uuid(id)||!uuid(tenant)||!token(key)||key.len()<20{return None;}
 Some(Credentials{id:id.to_vec(),tenant:tenant.to_vec(),key:Secret(key.to_vec())})
}
fn add(v:&mut Vec<u8>,parts:&[&[u8]]){for p in parts{v.extend_from_slice(p);}}
fn request(path:&str,body:Option<&[u8]>,auth:Option<&Credentials>)->Secret{
 let mut r=Secret(Vec::with_capacity(1024));
 let verb=if body.is_some(){b"POST ".as_slice()}else{b"GET ".as_slice()};
 add(&mut r.0,&[verb,path.as_bytes(),b" HTTP/1.1\r\nHost: ",host().as_bytes(),b"\r\nUser-Agent: Hi5OS-Agent/0.1.0\r\nAccept: application/json\r\nAccept-Encoding: identity\r\nConnection: close\r\n"]);
 if let Some(c)=auth{add(&mut r.0,&[b"x-hi5-device-id: ",&c.id,b"\r\nx-hi5-agent-secret: ",&c.key.0,b"\r\n"]);}
 if let Some(b)=body{let len=format!("{}",b.len());add(&mut r.0,&[b"Content-Type: application/json\r\nContent-Length: ",len.as_bytes(),b"\r\n\r\n",b]);}else{r.0.extend_from_slice(b"\r\n");}r
}
pub fn preflight()->Secret{request("/api/v1/agent/capabilities",None,None)}
pub fn enroll(t:&[u8],name:&[u8],fingerprint:&[u8])->Option<Secret>{
 if !token(t)||!safe_name(name)||fingerprint.len()!=64||!fingerprint.iter().all(u8::is_ascii_hexdigit){return None;}
 let mut b=Secret(Vec::with_capacity(768));add(&mut b.0,&[br#"{"enrollmentToken":""#,t,br#"","hostname":""#,name,br#"","platform":"hi5os","architecture":"x86_64","agentVersion":"0.1.0+build."#,build().as_bytes(),br#"","fingerprint":""#,fingerprint,br#"","osBuild":""#,build().as_bytes(),br#""}"#]);
 Some(request("/api/v1/agent/enroll",Some(&b.0),None))
}
pub fn telemetry(c:&Credentials,uptime:u64)->Secret{
 let b=format!(r#"{{"uptimeSeconds":{},"serviceStatus":"running","websocketStatus":"not-connected"}}"#,uptime);
 request("/api/v1/agent/devices/telemetry",Some(b.as_bytes()),Some(c))
}
pub fn self_test()->bool{
 let fp=[b'a';64];let Some(r)=enroll(b"fixture-token",b"Hi5OS-VM",&fp)else{return false;};
 let raw=core::str::from_utf8(&r.0).unwrap_or("");let Some((headers,body))=raw.split_once("\r\n\r\n")else{return false;};
 let expect=format!("Content-Length: {}",body.len());
 if !headers.contains(&expect)||!body.contains(r#""platform":"hi5os""#)||!body.contains(r#""osBuild":""#)||enroll(b"bad\r\n",b"Hi5OS-VM",&fp).is_some()||enroll(b"fixture-token",b"bad\"host",&fp).is_some(){return false;}
 let good=br#"{"success":true,"device_id":"11111111-1111-4111-8111-111111111111","device_key":"fixture_abcdefghijklmnopqrstuvwxyz","tenant_id":"22222222-2222-4222-8222-222222222222","reference":"RMM-1"}"#;
 let Some(c)=credentials(good)else{return false;};let p=telemetry(&c,42);
 capability(br#"{"success":true,"hi5os":true}"#)&&!capability(br#"{"success":true,"hi5os":false}"#)&&!capability(br#"{"success":true,"hi5os":true,"hi5os":false}"#)&&!success(br#"{"success":true} trailing"#)&&credentials(br#"{"success":true,"device_id":"invalid"}"#).is_none()&&p.0.windows(b"x-hi5-agent-secret: fixture_".len()).any(|v|v==b"x-hi5-agent-secret: fixture_")
}

//! Bounded per-application registry and private virtual C: path model.
//! No native association changes, no automatic filesystem or registry API redirection.
use alloc::{string::String,vec::Vec};
type R<T>=Result<T,&'static str>;
pub fn app_id(s:&str)->R<String>{
    if s.is_empty()||s.len()>32||!s.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'||c==b'_'){return Err("Invalid application ID");}
    Ok(s.to_ascii_lowercase())
}
pub fn path(s:&str)->R<Vec<String>>{
    let b=s.as_bytes();if b.len()<3||!b[0].eq_ignore_ascii_case(&b'c')||b[1]!=b':'||!matches!(b[2],b'/'|b'\\')||b.len()>192{return Err("Use absolute C: path");}
    let mut out=Vec::new();
    if b.len()==3{return Ok(out);}
    for part in s[3..].split(['\\','/']){
        if part.is_empty()||part=="."||part==".."||part.len()>64||part.trim()!=part||part.ends_with('.')||!part.bytes().all(|c|(32..127).contains(&c)&&!b":*?\"<>|".contains(&c)){return Err("Invalid virtual path component");}
        let p=part.to_ascii_lowercase();let base=p.split('.').next().unwrap_or("");
        if matches!(base,"con"|"prn"|"aux"|"nul"|"conin$"|"conout$")||base.len()==4&&(base.starts_with("com")||base.starts_with("lpt"))&&matches!(base.as_bytes()[3],b'1'..=b'9'){return Err("Reserved Windows device path");}
        out.push(p);if out.len()>12{return Err("Virtual path too deep");}
    }Ok(out)
}
fn key(s:&str)->R<String>{
    let p=s.replace('\\',"/").to_ascii_lowercase();
    if p.len()>96||!(p.starts_with("hkcu/software/")||p.starts_with("hklm/software/"))||p.split('/').any(|v|v.is_empty()||v=="."||v==".."||v.trim()!=v||!v.bytes().all(|c|c.is_ascii_alphanumeric()||b" _-.".contains(&c))){return Err("Use HKCU/Software/... or HKLM/Software/...");}
    Ok(p)
}
fn name(s:&str)->R<String>{
    if s.is_empty()||s.len()>32||s.trim()!=s||!s.bytes().all(|c|c.is_ascii_alphanumeric()||b" _-.".contains(&c)){return Err("Invalid registry value name");}
    Ok(s.to_ascii_lowercase())
}
#[derive(Clone,Debug,PartialEq,Eq)]pub enum Value{String(String),Dword(u32)}
impl Value{
    pub fn parse(s:&str)->R<Self>{
        if let Some(v)=s.strip_prefix("dword:"){return v.parse::<u32>().map(Self::Dword).map_err(|_|"Invalid DWORD");}
        let v=s.strip_prefix("sz:").ok_or("Use sz:text or dword:number")?;
        if v.len()>256||!v.bytes().all(|c|(32..127).contains(&c)){return Err("Invalid registry string");}
        Ok(Self::String(String::from(v)))
    }
    pub fn display(&self)->String{match self{Self::String(v)=>alloc::format!("REG_SZ: {}",v),Self::Dword(v)=>alloc::format!("REG_DWORD: {}",v)}}
}
#[derive(Clone,Debug,PartialEq,Eq)]struct Entry{key:String,name:String,value:Value}
#[derive(Clone,Debug,PartialEq,Eq)]pub struct Registry{entries:Vec<Entry>}
impl Registry{
    pub fn new()->Self{Self{entries:Vec::new()}}
    pub fn set(&mut self,k:&str,n:&str,v:Value)->R<()>{
        let k=key(k)?;let n=name(n)?;
        if let Value::String(s)=&v{if s.len()>256||!s.bytes().all(|c|(32..127).contains(&c)){return Err("Invalid registry string");}}
        if let Some(e)=self.entries.iter_mut().find(|e|e.key==k&&e.name==n){e.value=v;return Ok(());}
        if self.entries.len()>=32{return Err("Registry entry limit");}
        self.entries.push(Entry{key:k,name:n,value:v});Ok(())
    }
    pub fn has_key(&self,k:&str)->R<bool>{let k=key(k)?;Ok(self.entries.iter().any(|e|e.key==k))}
    pub fn get(&self,k:&str,n:&str)->R<Option<&Value>>{let k=key(k)?;let n=name(n)?;Ok(self.entries.iter().find(|e|e.key==k&&e.name==n).map(|e|&e.value))}
    pub fn encode(&self)->Vec<u8>{
        let mut out=b"H5REG001".to_vec();out.extend_from_slice(&(self.entries.len()as u16).to_le_bytes());
        for e in &self.entries{
            let (ty,v)=match &e.value{Value::String(s)=>(1,s.as_bytes().to_vec()),Value::Dword(v)=>(4,v.to_le_bytes().to_vec())};
            out.extend_from_slice(&[e.key.len()as u8,e.name.len()as u8,ty]);out.extend_from_slice(&(v.len()as u16).to_le_bytes());out.extend_from_slice(e.key.as_bytes());out.extend_from_slice(e.name.as_bytes());out.extend_from_slice(&v);
        }out
    }
    pub fn decode(b:&[u8])->R<Self>{
        if b.len()<10||b.len()>16384||&b[..8]!=b"H5REG001"{return Err("Invalid registry record");}
        let count=u16::from_le_bytes([b[8],b[9]])as usize;if count>32{return Err("Registry entry limit");}
        let mut at=10;let mut r=Self::new();
        for _ in 0..count{let h=b.get(at..at+5).ok_or("Truncated registry record")?;at+=5;
            let (k,n,ty,len)=(h[0]as usize,h[1]as usize,h[2],u16::from_le_bytes([h[3],h[4]])as usize);
            let kb=core::str::from_utf8(b.get(at..at+k).ok_or("Truncated key")?).map_err(|_|"Registry key encoding")?;at+=k;
            let nb=core::str::from_utf8(b.get(at..at+n).ok_or("Truncated name")?).map_err(|_|"Registry name encoding")?;at+=n;
            let v=b.get(at..at+len).ok_or("Truncated value")?;at+=len;
            if key(kb)?!=kb||name(nb)?!=nb||r.get(kb,nb)?.is_some(){return Err("Noncanonical or duplicate registry entry");}
            let value=match ty{1=>Value::String(String::from(core::str::from_utf8(v).map_err(|_|"Registry string encoding")?)),4 if len==4=>Value::Dword(u32::from_le_bytes(v.try_into().unwrap())),_=>return Err("Unsupported registry value")};
            r.set(kb,nb,value)?;
        }if at!=b.len(){return Err("Trailing registry bytes");}Ok(r)
    }
}
pub fn self_test()->bool{
    if app_id("App-1").ok().as_deref()!=Some("app-1")||app_id("../x").is_ok(){return false;}
    if path("C:/Program Files/App").ok().is_none_or(|v|v.len()!=2||v[0]!="program files"){return false;}
    for p in ["C:relative","D:/a","//server/a","C:/../x","C:/a//b","C:/COM9.txt","C:/a:stream","C:/trail."]{if path(p).is_ok(){return false;}}
    let mut r=Registry::new();
    if r.set("HKCU/Software/Test","Version",Value::Dword(42)).is_err()||r.set("HKLM/Software/Test","Label",Value::String(String::from("private"))).is_err(){return false;}
    if r.get("hkcu/software/test","VERSION").ok().flatten()!=Some(&Value::Dword(42))||r.get("hkcu/software/test","label").ok().flatten().is_some(){return false;}
    let mut b=r.encode();if Registry::decode(&b).ok()!=Some(r){return false;}b.push(0);Registry::decode(&b).is_err()
}

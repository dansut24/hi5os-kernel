//! Private Windows registry service shared by PE32 and PE32+. No host registry.
use alloc::{string::String,vec::Vec};
const KEYS:usize=64;const VALUES:usize=96;const MAX_DATA:usize=4096;const MAX_TOTAL:usize=65536;
type R<T>=Result<T,u32>;
const BAD:u32=87;const MISSING:u32=2;const DENIED:u32=5;const HANDLE:u32=6;const FULL:u32=8;
#[derive(Clone,Debug,PartialEq,Eq)]struct Value{key:String,name:String,ty:u32,data:Vec<u8>}
#[derive(Clone,Debug,PartialEq,Eq)]pub struct Hive{keys:Vec<String>,values:Vec<Value>}
fn normalize(s:&str)->R<String>{
    let p=s.replace('\\',"/").to_ascii_lowercase();
    if p.len()>192||p.split('/').any(|v|v.is_empty()||v=="."||v==".."||v.len()>64||v.trim()!=v||!v.bytes().all(|c|(32..127).contains(&c)&&!b"\\/:".contains(&c))){return Err(BAD);}
    if !matches!(p.as_str(),"hkcu"|"hklm"|"hkcu/software"|"hklm/software")&&!p.starts_with("hkcu/software/")&&!p.starts_with("hklm/software/"){return Err(DENIED);}Ok(p)
}
fn value_name(s:&str)->R<String>{if s.len()>64||!s.bytes().all(|c|(32..127).contains(&c)){return Err(BAD);}Ok(s.to_ascii_lowercase())}
fn data_ok(ty:u32,b:&[u8])->bool{
    if b.len()>MAX_DATA{return false;}
    match ty{0|3=>true,4=>b.len()==4,11=>b.len()==8,1|2|7=>b.len()>=2&&b.len()%2==0&&b.ends_with(&[0,0])&&(ty!=7||b.len()>=4&&b.ends_with(&[0,0,0,0]))&&char::decode_utf16(b.chunks_exact(2).map(|v|u16::from_le_bytes([v[0],v[1]]))).all(|c|c.is_ok()),_=>false}
}
impl Hive{
    pub fn new()->Self{Self{keys:["hkcu","hklm","hkcu/software","hklm/software"].iter().map(|v|String::from(*v)).collect(),values:Vec::new()}}
    fn create(&mut self,p:&str)->R<bool>{
        let p=normalize(p)?;if self.keys.contains(&p){return Ok(false);}
        let mut add=Vec::new();for(i,c)in p.char_indices(){if c=='/'&&!self.keys.iter().any(|k|k==&p[..i]){add.push(String::from(&p[..i]));}}add.push(p);
        if self.keys.len()+add.len()>KEYS{return Err(FULL);}self.keys.extend(add);Ok(true)
    }
    fn set(&mut self,k:&str,n:&str,ty:u32,data:Vec<u8>)->R<()>{
        if !data_ok(ty,&data){return Err(BAD);}let name=value_name(n)?;
        if !self.keys.iter().any(|v|v==k){return Err(MISSING);}
        let old=self.values.iter().position(|v|v.key==k&&v.name==name);
        let total:usize=self.values.iter().map(|v|v.data.len()).sum();
        if total-old.map_or(0,|i|self.values[i].data.len())+data.len()>MAX_TOTAL||old.is_none()&&self.values.len()>=VALUES{return Err(FULL);}
        let v=Value{key:String::from(k),name,ty,data};if let Some(i)=old{self.values[i]=v;}else{self.values.push(v);}Ok(())
    }
    fn get(&self,k:&str,n:&str)->R<&Value>{let n=value_name(n)?;self.values.iter().find(|v|v.key==k&&v.name==n).ok_or(MISSING)}
    fn delete_value(&mut self,k:&str,n:&str)->R<()>{let n=value_name(n)?;let i=self.values.iter().position(|v|v.key==k&&v.name==n).ok_or(MISSING)?;self.values.remove(i);Ok(())}
    fn delete_key(&mut self,k:&str)->R<()>{let k=normalize(k)?;if k.matches('/').count()<2{return Err(DENIED);}let i=self.keys.iter().position(|v|v==&k).ok_or(MISSING)?;
        if self.keys.iter().any(|v|v.strip_prefix(&k).is_some_and(|r|r.starts_with('/'))){return Err(DENIED);}self.keys.remove(i);self.values.retain(|v|v.key!=k);Ok(())}
    pub fn encode(&self)->Vec<u8>{let mut b=b"H5LIVE01".to_vec();b.extend_from_slice(&(self.keys.len()as u16).to_le_bytes());b.extend_from_slice(&(self.values.len()as u16).to_le_bytes());
        for k in &self.keys{b.push(k.len()as u8);b.extend_from_slice(k.as_bytes());}
        for v in &self.values{b.push(v.key.len()as u8);b.push(v.name.len()as u8);b.extend_from_slice(&v.ty.to_le_bytes());b.extend_from_slice(&(v.data.len()as u16).to_le_bytes());b.extend_from_slice(v.key.as_bytes());b.extend_from_slice(v.name.as_bytes());b.extend_from_slice(&v.data);}b
    }
    pub fn decode(b:&[u8])->R<Self>{if b.len()<12||b.len()>110000||&b[..8]!=b"H5LIVE01"{return Err(BAD);}
        let nk=u16::from_le_bytes([b[8],b[9]])as usize;let nv=u16::from_le_bytes([b[10],b[11]])as usize;if !(4..=KEYS).contains(&nk)||nv>VALUES{return Err(BAD);}
        let mut at=12;let mut h=Self{keys:Vec::new(),values:Vec::new()};
        fn take<'a>(b:&'a[u8],at:&mut usize,n:usize)->R<&'a[u8]>{let end=at.checked_add(n).ok_or(BAD)?;let v=b.get(*at..end).ok_or(BAD)?;*at=end;Ok(v)}
        fn text<'a>(b:&'a[u8],at:&mut usize,n:usize)->R<&'a str>{core::str::from_utf8(take(b,at,n)?).map_err(|_|BAD)}
        for _ in 0..nk{let n=take(b,&mut at,1)?[0]as usize;let k=text(b,&mut at,n)?;if normalize(k)?!=k||h.keys.iter().any(|v|v==k){return Err(BAD);}h.keys.push(String::from(k));}
        for k in &h.keys{if let Some((parent,_))=k.rsplit_once('/'){if !h.keys.iter().any(|v|v==parent){return Err(BAD);}}}
        if Self::new().keys.iter().any(|k|!h.keys.contains(k)){return Err(BAD);}
        for _ in 0..nv{let r=take(b,&mut at,8)?;let k=text(b,&mut at,r[0]as usize)?;let n=text(b,&mut at,r[1]as usize)?;let ty=u32::from_le_bytes(r[2..6].try_into().unwrap());let len=u16::from_le_bytes(r[6..8].try_into().unwrap())as usize;let data=take(b,&mut at,len)?;
            if normalize(k)?!=k||value_name(n)?!=n||h.get(k,n).is_ok(){return Err(BAD);}h.set(k,n,ty,data.to_vec())?;
        }if at!=b.len(){return Err(BAD);}Ok(h)
    }
}
struct Handle{h:u64,key:String,rights:u32}
pub struct Session{pub hive:Hive,handles:Vec<Handle>,next:u64}
impl Session{
    pub fn new(hive:Hive)->Self{Self{hive,handles:Vec::new(),next:0x70010000}}
    pub fn handles_closed(&self)->bool{self.handles.is_empty()}
    fn root(&self,h:u64,rights:u32)->R<String>{
        let root=h as u32; if h==root as u64||h==(root as i32 as i64)as u64{match root{0x80000000=>return Ok(String::from("hklm/software/classes")),0x80000001=>return Ok(String::from("hkcu")),0x80000002=>return Ok(String::from("hklm")),_=>{}}}
        let e=self.handles.iter().find(|v|v.h==h).ok_or(HANDLE)?;if e.rights&rights!=rights{return Err(DENIED);}if !self.hive.keys.contains(&e.key){return Err(1018);}Ok(e.key.clone())
    }
    fn path(&self,h:u64,sub:&str,rights:u32)->R<String>{let root=self.root(h,rights)?;if sub.is_empty(){Ok(root)}else{normalize(&alloc::format!("{}/{}",root,sub))}}
    fn open(&mut self,h:u64,sub:&str,access:u32,create:bool)->R<(u64,bool)>{
        // WOW64 views deliberately share this isolated hive; never host HKLM.
        let rights=access&!0x300;if access&0x300==0x300||rights==0||rights&!0xf003f!=0{return Err(DENIED);}
        let key=self.path(h,sub,if create{4}else{0})?;
        if self.handles.len()>=32||self.next>=0x70020000{return Err(FULL);}
        let fresh=if create{self.hive.create(&key)?}else{if !self.hive.keys.contains(&key){return Err(MISSING);}false};
        let out=self.next;self.next+=1;self.handles.push(Handle{h:out,key,rights});Ok((out,fresh))
    }
    fn delete_key(&mut self,k:&str)->R<()>{self.hive.delete_key(k)?;self.handles.retain(|v|v.key!=k);Ok(())}
    fn close(&mut self,h:u64)->R<()>{if matches!(h,0x80000000|0x80000001|0x80000002|0xffffffff80000000|0xffffffff80000001|0xffffffff80000002){return Ok(());}let i=self.handles.iter().position(|v|v.h==h).ok_or(HANDLE)?;self.handles.remove(i);Ok(())}
}
// Architecture adapters validate every guest page and provide physical pointers.
// No references to guest memory are retained after an API call.
pub trait Memory{fn ptr(&self,addr:u64,n:usize,write:bool)->Option<*mut u8>;}
fn check(m:&impl Memory,p:u64,n:usize,w:bool)->R<*mut u8>{if n==0||p==0{return Err(BAD);}m.ptr(p,n,w).ok_or(BAD)}
fn load(m:&impl Memory,p:u64,n:usize)->R<Vec<u8>>{if n==0{return Ok(Vec::new());}let p=check(m,p,n,false)?;Ok(unsafe{core::slice::from_raw_parts(p,n)}.to_vec())}
fn store(m:&impl Memory,p:u64,b:&[u8])->R<()>{if b.is_empty(){return Ok(());}let p=check(m,p,b.len(),true)?;unsafe{core::ptr::copy_nonoverlapping(b.as_ptr(),p,b.len());}Ok(())}
fn u32get(m:&impl Memory,p:u64)->R<u32>{Ok(u32::from_le_bytes(load(m,p,4)?.try_into().unwrap()))}
fn u32put(m:&impl Memory,p:u64,v:u32)->R<()>{store(m,p,&v.to_le_bytes())}
fn string(m:&impl Memory,p:u64,wide:bool,max:usize)->R<String>{if p==0{return Ok(String::new());}let mut out=String::new();let step=if wide{2}else{1};
    for i in 0..=max{let addr=p.checked_add((i*step)as u64).ok_or(BAD)?;let b=load(m,addr,step)?;let v=if wide{u16::from_le_bytes([b[0],b[1]])}else{b[0]as u16};if v==0{return Ok(out);}if i==max||!(32..127).contains(&v){return Err(BAD);}out.push(v as u8 as char);}Err(BAD)
}
fn strings(ty:u32,b:Vec<u8>,wide:bool)->R<Vec<u8>>{if wide||!matches!(ty,1|2|7){return Ok(b);}if b.len()>MAX_DATA/2||b.iter().any(|v|*v>=128){return Err(BAD);}Ok(b.into_iter().flat_map(|v|[v,0]).collect())}
fn output_data(v:&Value,wide:bool)->R<Vec<u8>>{if wide||!matches!(v.ty,1|2|7){return Ok(v.data.clone());}let mut b=Vec::new();for c in v.data.chunks_exact(2){if c[1]!=0||c[0]>=128{return Err(1113);}b.push(c[0]);}Ok(b)}
fn chars(s:&str,wide:bool)->Vec<u8>{if wide{s.bytes().chain(core::iter::once(0)).flat_map(|v|[v,0]).collect()}else{s.bytes().chain(core::iter::once(0)).collect()}}
pub const OPS:[&str;10]=["RegOpenKeyEx","RegCreateKeyEx","RegSetValueEx","RegQueryValueEx","RegDeleteValue","RegDeleteKey","RegEnumKeyEx","RegEnumValue","RegCloseKey","RegFlushKey"];
pub fn operation(name:&str)->Option<(usize,bool)>{for(i,n)in OPS.iter().enumerate(){if i>=8{if name==*n{return Some((i,false));}}else if let Some(s)=name.strip_prefix(n){if s=="A"||s=="W"{return Some((i,s=="W"));}}}None}
pub fn argc(op:usize)->usize{[5,9,6,6,2,2,8,8,1,1][op]}
pub fn call(s:&mut Session,m:&impl Memory,op:usize,wide:bool,ptrsize:usize,a:&[u64;9])->u32{
    // Win64 DWORD/REGSAM arguments occupy 64-bit ABI slots but only their
    // low 32 bits are defined. Never truncate pointers or HKEY handles.
    let mut args=*a;
    if ptrsize==8{
        let scalar:&[usize]=match op{0=>&[2,3],1=>&[2,4,5],2=>&[2,3,5],6|7=>&[1],_=>&[]};
        for &i in scalar{args[i]=args[i] as u32 as u64;}
    }
    let a=&args;
    let r=(||->R<()>{
        match op{
            0|1=>{let create=op==1;let (access,out)=if create{if a[2]!=0||a[3]!=0||a[4]!=0||a[6]!=0{return Err(50);}(a[5],a[7])}else{if a[2]!=0{return Err(BAD);}(a[3],a[4])};if access>u32::MAX as u64{return Err(BAD);}
                let sub=string(m,a[1],wide,192)?;check(m,out,ptrsize,true)?;if create&&a[8]!=0{check(m,a[8],4,true)?;}
                store(m,out,&[0;8][..ptrsize])?;let (h,fresh)=s.open(a[0],&sub,access as u32,create)?;store(m,out,&h.to_le_bytes()[..ptrsize])?;if create&&a[8]!=0{u32put(m,a[8],if fresh{1}else{2})?;}Ok(())},
            2=>{if a[2]!=0||a[3]>u32::MAX as u64||a[5]>MAX_DATA as u64{return Err(BAD);}let k=s.root(a[0],2)?;let n=string(m,a[1],wide,64)?;let ty=a[3]as u32;let data=strings(ty,load(m,a[4],a[5]as usize)?,wide)?;s.hive.set(&k,&n,ty,data)},
            3=>{if a[2]!=0{return Err(BAD);}let k=s.root(a[0],1)?;let n=string(m,a[1],wide,64)?;let v=s.hive.get(&k,&n)?;let data=output_data(v,wide)?;let cap=if a[4]!=0{u32get(m,a[5])?as usize}else{0};
                check(m,a[5],4,true)?;if a[3]!=0{check(m,a[3],4,true)?;}if a[4]!=0&&cap>=data.len()&&!data.is_empty(){check(m,a[4],data.len(),true)?;}
                if a[3]!=0{u32put(m,a[3],v.ty)?;}u32put(m,a[5],data.len()as u32)?;if a[4]==0{return Ok(());}if cap<data.len(){return Err(234);}store(m,a[4],&data)},
            4=>{let k=s.root(a[0],2)?;let n=string(m,a[1],wide,64)?;s.hive.delete_value(&k,&n)},
            5=>{let sub=string(m,a[1],wide,192)?;if sub.is_empty(){return Err(BAD);}let k=s.path(a[0],&sub,4)?;s.delete_key(&k)},
            6=>{if a[4]!=0||a[5]!=0||a[6]!=0||a[7]!=0{return Err(50);}let k=s.root(a[0],8)?;
                let child=s.hive.keys.iter().filter_map(|v|v.strip_prefix(&k).and_then(|v|v.strip_prefix('/')).filter(|v|!v.contains('/'))).nth(a[1]as usize).ok_or(259u32)?;
                let cap=u32get(m,a[3])?as usize;if cap<=child.len(){return Err(234);}check(m,a[3],4,true)?;store(m,a[2],&chars(child,wide))?;u32put(m,a[3],child.len()as u32)},
            7=>{if a[4]!=0{return Err(BAD);}let k=s.root(a[0],1)?;let v=s.hive.values.iter().filter(|v|v.key==k).nth(a[1]as usize).ok_or(259u32)?;
                let cap=u32get(m,a[3])?as usize;if cap<=v.name.len(){return Err(234);}let data=output_data(v,wide)?;
                if a[6]!=0&&a[7]==0{return Err(BAD);}if a[7]!=0{let cap=if a[6]!=0{u32get(m,a[7])?as usize}else{0};check(m,a[7],4,true)?;if a[6]!=0&&cap<data.len(){u32put(m,a[7],data.len()as u32)?;return Err(234);}if a[6]!=0&&!data.is_empty(){check(m,a[6],data.len(),true)?;}}
                check(m,a[2],(v.name.len()+1)*if wide{2}else{1},true)?;check(m,a[3],4,true)?;if a[5]!=0{check(m,a[5],4,true)?;u32put(m,a[5],v.ty)?;}
                store(m,a[2],&chars(&v.name,wide))?;u32put(m,a[3],v.name.len()as u32)?;if a[7]!=0{u32put(m,a[7],data.len()as u32)?;}if a[6]!=0{store(m,a[6],&data)?;}Ok(())},
            8=>s.close(a[0]),
            9=>{s.root(a[0],0)?;Err(50)}, // no false durable flush; commit outside guest on successful exit
            _=>Err(50)
        }
    })();r.err().unwrap_or(0)
}
// RegGetValue uses the same private hive and access checks as RegQueryValueEx.
// Expand only the caller-supplied private environment, never host variables.
fn expand_private(data:&[u8],env:&[(&[u8],&[u8])])->R<Vec<u8>>{
    let units:Vec<u16>=data.chunks_exact(2).map(|v|u16::from_le_bytes([v[0],v[1]])).collect();
    let mut out=Vec::new();let mut i=0usize;
    while i<units.len(){
        if units[i]==37{
            if let Some(end)=units[i+1..].iter().position(|&v|v==37).map(|n|i+1+n){
                let name=&units[i+1..end];
                if let Some((_,value))=env.iter().find(|(k,_)|k.len()==name.len()&&k.iter().zip(name).all(|(&a,&b)|b<128&&a.eq_ignore_ascii_case(&(b as u8)))){
                    for &c in *value{out.extend_from_slice(&(c as u16).to_le_bytes());}
                    i=end+1;
                    if out.len()>MAX_DATA{return Err(FULL);}continue;
                }
            }
        }
        out.extend_from_slice(&units[i].to_le_bytes());i+=1;
        if out.len()>MAX_DATA{return Err(FULL);}
    }Ok(out)
}
pub fn get_value(s:&Session,m:&impl Memory,wide:bool,a:&[u64;9],env:&[(&[u8],&[u8])])->u32{
    let flags=a[3]as u32;
    let cap=if a[5]!=0{
        if a[6]==0{return BAD;}
        match u32get(m,a[6]){Ok(n)=>n as usize,Err(e)=>return e}
    }else{0};
    // Bound zero-on-failure work and verify the whole destination before
    // writes. Ordinary size queries need no destination buffer.
    if a[5]!=0&&cap>65536{return BAD;}
    if a[5]!=0&&cap!=0&&flags&0x20000000!=0&&check(m,a[5],cap,true).is_err(){return BAD;}
    let r=(||->R<()>{
        let mask=flags&0xffff;
        if flags&!0x3003ffff!=0||flags&0x30000==0x30000||mask!=0xffff&&mask&!0x7f!=0{return Err(BAD);}
        if a[6]!=0{check(m,a[6],4,true)?;}
        if a[4]!=0{check(m,a[4],4,true)?;}
        let sub=string(m,a[1],wide,192)?;
        let name=string(m,a[2],wide,64)?;
        let key=s.path(a[0],&sub,if sub.is_empty(){1}else{0})?;
        if !s.hive.keys.contains(&key){return Err(MISSING);}
        let v=s.hive.get(&key,&name)?;
        let expand=v.ty==2&&flags&0x10000000==0;
        let ty=if expand{1}else{v.ty};
        let bit=match ty{0=>1,1=>2,2=>4,3=>8,4=>16,7=>32,11=>64,_=>0};
        if mask!=0&&mask!=0xffff&&mask&bit==0{return Err(1630);}
        if ty==3&&((mask==0x18&&v.data.len()!=4)||(mask==0x48&&v.data.len()!=8)){return Err(1630);}
        let data=if expand{
            let value=Value{key:String::new(),name:String::new(),ty:1,data:expand_private(&v.data,env)?};
            output_data(&value,wide)?
        }else{output_data(v,wide)?};
        if a[5]!=0&&cap>=data.len()&&!data.is_empty(){check(m,a[5],data.len(),true)?;}
        if a[4]!=0{u32put(m,a[4],ty)?;}
        if a[6]!=0{u32put(m,a[6],data.len()as u32)?;}
        if a[5]==0{return Ok(());}
        if cap<data.len(){return Err(234);}
        store(m,a[5],&data)
    })();
    let code=r.err().unwrap_or(0);
    if code!=0&&flags&0x20000000!=0&&a[5]!=0&&cap!=0{
        if let Ok(p)=check(m,a[5],cap,true){unsafe{core::ptr::write_bytes(p,0,cap);}}
    }
    code
}
// Native NT registry front end for the very same private hive used by Win32.
// The SID is a namespace identifier for the diagnostic account, NOT a host
// SID or a real OS security token. Do not expose host Registry or HKU.
pub const NT_USER_PATH:&str="\\Registry\\User\\S-1-5-21-1-1-1-1000";
pub fn nt_status(error:u32)->u32{match error{
    0=>0,2=>0xc0000034,3=>0xc000003a,5=>0xc0000022,6=>0xc0000008,
    8=>0xc0000017,87=>0xc000000d,122=>0xc0000023,234=>0x80000005,
    1018=>0xc000017c,50=>0xc00000bb,_=>0xc0000001
}}
pub fn dos_status(status:u32)->u32{match status{
    0=>0,0xc0000034=>2,0xc000003a=>3,0xc0000022=>5,0xc0000008=>6,
    0xc0000017=>8,0xc000000d=>87,0xc0000023=>122,0x80000005=>234,
    0xc000017c=>1018,0xc00000bb=>50,_=>317
}}
fn nt_string(m:&impl Memory,p:u64,max:usize)->R<String>{
    if p==0{return Err(BAD);}
    let b=load(m,p,16)?;let len=u16::from_le_bytes(b[0..2].try_into().unwrap())as usize;
    let cap=u16::from_le_bytes(b[2..4].try_into().unwrap())as usize;
    if len%2!=0||cap%2!=0||len>cap||len/2>max{return Err(BAD);}
    let buf=u64::from_le_bytes(b[8..16].try_into().unwrap());
    let data=load(m,buf,len)?;
    let mut s=String::new();
    for c in data.chunks_exact(2){let n=u16::from_le_bytes([c[0],c[1]]);if !(32..127).contains(&n){return Err(BAD);}s.push(n as u8 as char);}
    Ok(s)
}
fn nt_object(m:&impl Memory,p:u64)->R<(u64,String)>{
    let b=load(m,p,48)?;
    if u32::from_le_bytes(b[..4].try_into().unwrap())!=48{return Err(BAD);}
    let root=u64::from_le_bytes(b[8..16].try_into().unwrap());
    let name=u64::from_le_bytes(b[16..24].try_into().unwrap());
    let attrs=u32::from_le_bytes(b[24..28].try_into().unwrap());
    if attrs&!0x40!=0||b[32..48].iter().any(|v|*v!=0){return Err(50);}
    let path=nt_string(m,name,256)?;
    if root!=0{
        if path.starts_with('\\'){return Err(BAD);}
        return Ok((root,path));
    }
    // Only two absolute registry namespaces map to this isolated hive.
    let lower=path.to_ascii_lowercase();
    let user=NT_USER_PATH.to_ascii_lowercase();
    for (prefix,h) in [(user.as_str(),0x80000001u64),("\\registry\\machine",0x80000002u64)]{
        if lower==prefix{return Ok((h,String::new()));}
        if let Some(rest)=lower.strip_prefix(prefix).and_then(|v|v.strip_prefix('\\')){
            return Ok((h,String::from(rest)));
        }
    }
    Err(DENIED)
}
pub const NT_OPS:[&str;6]=["NtOpenKeyEx","NtCreateKey","NtQueryValueKey","NtSetValueKey","NtDeleteKey","NtClose"];
pub fn nt_argc(op:usize)->usize{[4,7,6,6,1,1][op]}
pub fn nt_call64(s:&mut Session,m:&impl Memory,op:usize,a:&[u64;9])->u32{
    let r=(||->R<()>{
        match op{
            0|1=>{
                let create=op==1;
                if (!create&&a[3]as u32!=0)||(create&&(a[3]as u32!=0||a[4]!=0||a[5]as u32!=0)){return Err(50);}
                let (root,sub)=nt_object(m,a[2])?;
                check(m,a[0],8,true)?;
                if create&&a[6]!=0{check(m,a[6],4,true)?;}
                store(m,a[0],&[0;8])?;
                let (h,fresh)=s.open(root,&sub,a[1]as u32,create)?;
                store(m,a[0],&h.to_le_bytes())?;
                if create&&a[6]!=0{u32put(m,a[6],if fresh{1}else{2})?;}Ok(())
            },
            2=>{
                let k=s.root(a[0],1)?;let name=nt_string(m,a[1],64)?;
                let v=s.hive.get(&k,&name)?;let class=a[2]as u32;let cap=a[4]as u32 as usize;
                let mut b=Vec::new();let name_bytes:Vec<u8>=v.name.bytes().flat_map(|c|[c,0]).collect();
                match class{
                    0=>{b.extend_from_slice(&0u32.to_le_bytes());b.extend_from_slice(&v.ty.to_le_bytes());b.extend_from_slice(&(name_bytes.len()as u32).to_le_bytes());b.extend_from_slice(&name_bytes);},
                    1=>{let off=(20+name_bytes.len()+3)&!3;
                        for x in [0,v.ty,off as u32,v.data.len()as u32,name_bytes.len()as u32]{b.extend_from_slice(&x.to_le_bytes());}
                        b.extend_from_slice(&name_bytes);b.resize(off,0);b.extend_from_slice(&v.data);},
                    2=>{for x in [0,v.ty,v.data.len()as u32]{b.extend_from_slice(&x.to_le_bytes());}b.extend_from_slice(&v.data);},
                    _=>return Err(50)
                }
                check(m,a[5],4,true)?;
                if cap>=b.len(){check(m,a[3],b.len(),true)?;}
                u32put(m,a[5],b.len()as u32)?;
                if cap<b.len(){return Err(122);}
                store(m,a[3],&b)
            },
            3=>{if a[2]as u32!=0||a[5]as u32 as usize>MAX_DATA{return Err(BAD);}
                let k=s.root(a[0],2)?;let name=nt_string(m,a[1],64)?;
                s.hive.set(&k,&name,a[3]as u32,load(m,a[4],a[5]as u32 as usize)?)
            },
            4=>{let k=s.root(a[0],0x10000)?;s.delete_key(&k)},
            5=>s.close(a[0]),
            _=>Err(50)
        }
    })();nt_status(r.err().unwrap_or(0))
}
pub fn self_test()->bool{let mut h=Hive::new();if h.create("HKCU/Software/Foo/Empty")!=Ok(true)||h.create("hkcu/software/foo/empty")!=Ok(false)||h.create("HKCU/System").is_ok(){return false;}
    if h.set("hkcu/software/foo","",4,42u32.to_le_bytes().to_vec()).is_err()||h.delete_key("hkcu/software/foo").is_ok(){return false;}
    let b=h.encode();if Hive::decode(&b).ok()!=Some(h.clone()){return false;}let mut b=b;b.push(0);if Hive::decode(&b).is_ok(){return false;}
    let mut s=Session::new(h);let Ok((h,_))=s.open(0x80000001,"Software/Foo",1,false)else{return false;};if s.root(h,2)!=Err(DENIED){return false;}
    // A Win64 caller may leave the upper DWORD of a stack argument dirty.
    // Permission checks must still reject a write on a read-only HKEY.
    struct NoMemory;
    impl Memory for NoMemory{fn ptr(&self,_:u64,_:usize,_:bool)->Option<*mut u8>{None}}
    let mut a=[0u64;9];a[0]=h;a[2]=0xdeadbeef00000000;a[3]=0xfeedface00000004;a[5]=0x0000000100000004;
    if call(&mut s,&NoMemory,2,true,8,&a)!=DENIED{return false;}
    // Full-width HKEY validation remains mandatory.
    a[0]=h|0x0000000100000000;
    if call(&mut s,&NoMemory,2,true,8,&a)!=HANDLE{return false;}
    if s.close(h).is_err()||s.root(h,1)!=Err(HANDLE){return false;}
    // Both encodings of predefined HKCR refer to the same isolated machine
    // classes store. Do not consult the host registry or pretend a merged view.
    let Ok((h,_))=s.open(0xffffffff80000000,"Hi5Fixture",0x2001f,true)else{return false;};
    if s.root(h,2).as_deref()!=Ok("hklm/software/classes/hi5fixture"){return false;}
    if s.hive.set("hklm/software/classes/hi5fixture","",4,17u32.to_le_bytes().to_vec()).is_err()||s.close(h).is_err(){return false;}
    let Ok((h,_))=s.open(0x80000000,"Hi5Fixture",1,false)else{return false;};
    if s.root(h,1).as_deref()!=Ok("hklm/software/classes/hi5fixture")||s.close(h).is_err()||s.close(0x80000000).is_err()||s.close(0xffffffff80000000).is_err(){return false;}
    if s.open(0x0000000180000000,"Hi5Fixture",1,false).is_ok(){return false;}
    crate::serial::line("H5K: EXE27_HKCR_FIXTURE_OK");true
}

//! Shared, allocation-free update volume format. No authentication claim:
 //! trusted digest is supplied out of band by the local operator.
pub const SECTORS:u64=131072;
pub const START:u64=2048;
pub const MAX:usize=32*1024*1024;
pub const HEADER:&[u8;8]=b"H5UPD001";
const RECORD:&[u8;8]=b"H5UST001";
pub const STAGED:u8=1;pub const ATTEMPTED:u8=2;pub const CONFIRMED:u8=3;pub const ROLLED_BACK:u8=4;
pub const TOKEN:&[u8;8]=b"H5UBOOT1";
pub fn crc(b:&[u8])->u32{let mut c=0xffffffffu32;for x in b{c^=*x as u32;for _ in 0..8{c=(c>>1)^if c&1!=0{0xedb88320}else{0};}}!c}
fn u32at(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
fn put(b:&mut[u8],i:usize,n:u32){b[i..i+4].copy_from_slice(&n.to_le_bytes());}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Payload{pub len:u32,pub release:u32,pub hash:[u8;32]}
impl Payload{
    pub fn decode(b:&[u8;512])->Option<Self>{if &b[..8]!=HEADER||u32at(b,8)!=1||u32at(b,12)!=SECTORS as u32||u32at(b,16)!=START as u32||u32at(b,508)!=crc(&b[..508])||b[60..508].iter().any(|x|*x!=0){return None;}
        let len=u32at(b,20);let release=u32at(b,24);let hash=b[28..60].try_into().ok()?;if len<512||len as usize>MAX||release==0||hash==[0;32]{return None;}Some(Self{len,release,hash})}
    pub fn sectors(self)->usize{(self.len as usize+511)/512}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct State{pub gen:u32,pub phase:u8,pub payload:Payload}
impl State{
    pub fn encode(self)->[u8;512]{let mut b=[0;512];b[..8].copy_from_slice(RECORD);put(&mut b,8,self.gen);b[12]=self.phase;put(&mut b,16,self.payload.len);put(&mut b,20,self.payload.release);b[24..56].copy_from_slice(&self.payload.hash);let c=crc(&b[..508]);put(&mut b,508,c);b}
    pub fn decode(b:&[u8;512],p:Payload)->Option<Self>{let gen=u32at(b,8);let phase=b[12];if &b[..8]!=RECORD||gen==0||!matches!(phase,STAGED|ATTEMPTED|CONFIRMED|ROLLED_BACK)||b[13..16]!=[0;3]||u32at(b,16)!=p.len||u32at(b,20)!=p.release||b[24..56]!=p.hash||b[56..508].iter().any(|x|*x!=0)||u32at(b,508)!=crc(&b[..508]){return None;}Some(Self{gen,phase,payload:p})}
    pub fn token(self)->[u8;48]{let mut b=[0;48];b[..8].copy_from_slice(TOKEN);put(&mut b,8,self.gen);put(&mut b,12,self.payload.release);b[16..48].copy_from_slice(&self.payload.hash);b}
}
pub fn read_pair(a:&[u8;512],b:&[u8;512],p:Payload)->Result<Option<(u64,State)>,&'static str>{
    let x=State::decode(a,p);let y=State::decode(b,p);
    // Any torn nonblank record makes trial state uncertain: never retry blindly.
    if x.is_none()&&a.iter().any(|v|*v!=0)||y.is_none()&&b.iter().any(|v|*v!=0){return Err("Damaged update state; recovery boot only");}
    match(x,y){(Some(x),Some(y))=>{if x.gen==y.gen||x.gen.abs_diff(y.gen)!=1{return Err("Conflicting update state");}Ok(Some(if x.gen>y.gen{(1,x)}else{(2,y)}))},(Some(x),None)=>if x.gen==1{Ok(Some((1,x)))}else{Err("Missing update generation")},(None,Some(y))=>if y.gen==1{Ok(Some((2,y)))}else{Err("Missing update generation")},_=>Ok(None)}
}
pub fn transition(old:Option<(u64,State)>,p:Payload,phase:u8)->Result<(u64,State),&'static str>{
    let allowed=match old.map(|(_,s)|s.phase){None=>phase==STAGED,Some(STAGED)=>matches!(phase,ATTEMPTED|ROLLED_BACK),Some(ATTEMPTED)=>matches!(phase,CONFIRMED|ROLLED_BACK),Some(CONFIRMED)=>phase==ROLLED_BACK,Some(ROLLED_BACK)=>phase==STAGED,_=>false};
    if !allowed{return Err("Invalid update transition");}
    let (lba,gen)=match old{Some((l,s))=>(3-l,s.gen.checked_add(1).ok_or("Update generation exhausted")?),None=>(1,1)};
    Ok((lba,State{gen,phase,payload:p}))
}
pub fn parse_hash(b:&[u8])->Option<[u8;32]>{if b.len()!=64{return None;}let mut v=[0;32];let nibble=|x:u8|match x{b'0'..=b'9'=>Some(x-b'0'),b'a'..=b'f'=>Some(x-b'a'+10),b'A'..=b'F'=>Some(x-b'A'+10),_=>None};for i in 0..32{v[i]=nibble(b[i*2])?*16+nibble(b[i*2+1])?;}Some(v)}
pub fn self_test()->bool{
    let p=Payload{len:1024,release:109,hash:[7;32]};let a=[0;512];let Ok((l,s))=transition(None,p,STAGED)else{return false;};let Ok((m,t))=transition(Some((l,s)),p,ATTEMPTED)else{return false;};
    let mut torn=t.encode();torn[100]^=1;
    l==1&&m==2&&read_pair(&a,&a,p)==Ok(None)&&read_pair(&s.encode(),&a,p)==Ok(Some((1,s)))&&read_pair(&s.encode(),&t.encode(),p)==Ok(Some((2,t)))&&read_pair(&s.encode(),&torn,p).is_err()&&transition(Some((m,t)),p,ATTEMPTED).is_err()&&transition(Some((m,t)),p,CONFIRMED).is_ok()&&transition(Some((m,t)),p,ROLLED_BACK).is_ok()&&parse_hash(b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef").is_some()
}

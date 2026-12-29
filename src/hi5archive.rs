//! Native archive engine. Standard ZIP and ustar; bounded ASCII paths and payloads.
use alloc::{vec,vec::Vec,string::String};
pub const LIMIT:usize=4*1024*1024;
pub const COUNT:usize=32;
type R<T>=Result<T,&'static str>;
#[derive(Debug,PartialEq,Eq)]pub struct Member{pub name:String,pub dir:bool,pub data:Vec<u8>}
fn u16at(b:&[u8],i:usize)->R<u16>{Ok(u16::from_le_bytes(b.get(i..i+2).ok_or("Truncated archive")?.try_into().unwrap()))}
fn u32at(b:&[u8],i:usize)->R<u32>{Ok(u32::from_le_bytes(b.get(i..i+4).ok_or("Truncated archive")?.try_into().unwrap()))}
fn p16(b:&mut Vec<u8>,n:u16){b.extend_from_slice(&n.to_le_bytes());}
fn p32(b:&mut Vec<u8>,n:u32){b.extend_from_slice(&n.to_le_bytes());}
pub fn crc(b:&[u8])->u32{let mut c=!0u32;for v in b{c^=*v as u32;for _ in 0..8{c=(c>>1)^(0xedb88320u32&0u32.wrapping_sub(c&1));}}!c}
fn name(raw:&[u8],dir:bool)->R<String>{
    let s=core::str::from_utf8(raw).map_err(|_|"Unsupported filename encoding")?;
    let s=if dir{s.strip_suffix('/').unwrap_or(s)}else{s};let s=s.strip_prefix("./").unwrap_or(s);
    if s.len()>192||s.split('/').count()>8{return Err("Archive path too long");}
    for p in s.split('/'){if p.is_empty()||p.len()>64||p=="."||p==".."||p.trim()!=p||p.ends_with('.')||p.bytes().any(|c|!(32..127).contains(&c)||b"\\:*?\"<>|".contains(&c)){return Err("Unsafe archive path");}
        let base=p.split('.').next().unwrap_or("").to_ascii_uppercase();
        if matches!(base.as_str(),"CON"|"PRN"|"AUX"|"NUL")||base.len()==4&&(base.starts_with("COM")||base.starts_with("LPT"))&&base.as_bytes()[3].is_ascii_digit(){return Err("Reserved filename");}
    }Ok(String::from(s))
}
pub fn validate(v:&[Member])->R<()>{
    if v.len()>COUNT{return Err("Too many archive members");}let mut total=0usize;
    for(i,m)in v.iter().enumerate(){if name(m.name.as_bytes(),m.dir)?!=m.name||m.dir&&!m.data.is_empty(){return Err("Invalid member");}total=total.checked_add(m.data.len()).ok_or("Archive size overflow")?;if total>LIMIT{return Err("Archive expansion limit");}
        let n=m.name.to_ascii_lowercase();for x in &v[..i]{let p=x.name.to_ascii_lowercase();if p==n||!x.dir&&n.strip_prefix(p.as_str()).is_some_and(|s|s.starts_with('/'))||!m.dir&&p.strip_prefix(n.as_str()).is_some_and(|s|s.starts_with('/')){return Err("Duplicate or conflicting archive paths");}}
    }Ok(())
}
struct Bits<'a>{b:&'a[u8],pos:usize}
impl Bits<'_>{fn get(&mut self,n:usize)->R<u32>{if n>16||self.pos+n>self.b.len()*8{return Err("Truncated DEFLATE");}let mut v=0;for i in 0..n{v|=(((self.b[self.pos/8]>>(self.pos%8))&1)as u32)<<i;self.pos+=1;}Ok(v)}}
struct Huff{counts:[u16;16],symbols:Vec<u16>}
impl Huff{
    fn new(lens:&[u8])->R<Self>{let mut counts=[0u16;16];for &n in lens{if n>15{return Err("Invalid Huffman length");}counts[n as usize]+=1;}let mut left=1i32;for &n in &counts[1..]{left=left*2-n as i32;if left<0{return Err("Oversubscribed Huffman tree");}}
        let mut symbols=Vec::new();for n in 1..16{for(i,&v)in lens.iter().enumerate(){if v==n{symbols.push(i as u16);}}}Ok(Self{counts,symbols})}
    fn symbol(&self,b:&mut Bits)->R<usize>{let(mut code,mut first,mut index)=(0usize,0usize,0usize);for n in 1..16{code=(code<<1)|b.get(1)? as usize;let count=self.counts[n]as usize;if code>=first&&code-first<count{return Ok(self.symbols[index+code-first]as usize);}index+=count;first=(first+count)<<1;}Err("Invalid Huffman code")}
}
const LB:[usize;29]=[3,4,5,6,7,8,9,10,11,13,15,17,19,23,27,31,35,43,51,59,67,83,99,115,131,163,195,227,258];
const LE:[usize;29]=[0,0,0,0,0,0,0,0,1,1,1,1,2,2,2,2,3,3,3,3,4,4,4,4,5,5,5,5,0];
const DB:[usize;30]=[1,2,3,4,5,7,9,13,17,25,33,49,65,97,129,193,257,385,513,769,1025,1537,2049,3073,4097,6145,8193,12289,16385,24577];
fn de(d:usize)->usize{if d<4{0}else{d/2-1}}
pub fn inflate(b:&[u8],cap:usize)->R<Vec<u8>>{let(out,used)=inflate_prefix(b,cap)?;if used!=b.len(){return Err("Trailing DEFLATE data");}Ok(out)}
// Like inflate(), but the stream may be a prefix of b (gzip member framing);
// returns the output and the whole bytes the DEFLATE stream occupied.
pub fn inflate_prefix(b:&[u8],cap:usize)->R<(Vec<u8>,usize)>{
    let mut out=Vec::new();let used=inflate_into(b,cap,&mut out)?;Ok((out,used))
}
// Streaming-parse support (stage 4): decode as much of a truncated
// DEFLATE stream as the bytes received so far allow. The output is a
// preview only; callers must still validate the complete stream
// (CRC/length) before treating the body as final.
pub fn inflate_partial(b:&[u8],cap:usize)->Vec<u8>{
    let mut out=Vec::new();let _=inflate_into(b,cap,&mut out);out
}
fn inflate_into(b:&[u8],cap:usize,out:&mut Vec<u8>)->R<usize>{
    if cap>LIMIT||b.len()>LIMIT{return Err("DEFLATE limit");}let mut bits=Bits{b,pos:0};
    for _ in 0..65536{let last=bits.get(1)?!=0;let kind=bits.get(2)?;
        if kind==0{bits.pos=(bits.pos+7)&!7;let n=bits.get(16)? as usize;let inv=bits.get(16)? as u16;if n as u16!=!inv||out.len()+n>cap{return Err("Stored block length/limit");}let i=bits.pos/8;let avail=b.len().saturating_sub(i).min(n);out.extend_from_slice(&b[i..i+avail]);if avail<n{return Err("Truncated stored block");}bits.pos+=n*8;}
        else{let(lit,dist)=if kind==1{let mut l=[8u8;288];l[144..256].fill(9);l[256..280].fill(7);(Huff::new(&l)?,Huff::new(&[5;32])?)}
            else if kind==2{let nl=bits.get(5)? as usize+257;let nd=bits.get(5)? as usize+1;let nc=bits.get(4)? as usize+4;if nl>286{return Err("Invalid literal count");}let order=[16,17,18,0,8,7,9,6,10,5,11,4,12,3,13,2,14,1,15];let mut cl=[0u8;19];for &i in &order[..nc]{cl[i]=bits.get(3)? as u8;}let h=Huff::new(&cl)?;let mut lens=Vec::new();while lens.len()<nl+nd{let s=h.symbol(&mut bits)?;let(v,n)=match s{0..=15=>(s as u8,1),16=>(*lens.last().ok_or("Missing repeat")?,bits.get(2)? as usize+3),17=>(0,bits.get(3)? as usize+3),18=>(0,bits.get(7)? as usize+11),_=>return Err("Invalid code length")};if lens.len()+n>nl+nd{return Err("Code length overflow");}lens.resize(lens.len()+n,v);}if lens[256]==0{return Err("Missing end code");}(Huff::new(&lens[..nl])?,Huff::new(&lens[nl..])?)}
            else{return Err("Reserved DEFLATE block");};
            loop{match lit.symbol(&mut bits)?{s@0..=255=>{if out.len()==cap{return Err("Expansion limit");}out.push(s as u8);},256=>break,s@257..=285=>{let i=s-257;let n=LB[i]+bits.get(LE[i])? as usize;let d=dist.symbol(&mut bits)?;if d>=30{return Err("Invalid distance");}let back=DB[d]+bits.get(de(d))? as usize;if back>out.len()||out.len()+n>cap{return Err("Invalid backreference/limit");}for _ in 0..n{out.push(out[out.len()-back]);}},_=>return Err("Invalid literal")}}
        }if last{return Ok(bits.pos.div_ceil(8));}
    }Err("Too many DEFLATE blocks")
}
struct Writer{b:Vec<u8>,pos:usize}
impl Writer{fn bits(&mut self,v:usize,n:usize){for i in 0..n{if self.pos%8==0{self.b.push(0);}if v&(1<<i)!=0{let at=self.pos/8;self.b[at]|=1<<(self.pos%8);}self.pos+=1;}}fn code(&mut self,v:usize,n:usize){self.bits(v.reverse_bits()>>(usize::BITS as usize-n),n);}fn literal(&mut self,s:usize){match s{0..=143=>self.code(0x30+s,8),144..=255=>self.code(0x190+s-144,9),256..=279=>self.code(s-256,7),_=>self.code(0xc0+s-280,8)}}}
fn deflate(b:&[u8])->Vec<u8>{let mut w=Writer{b:Vec::new(),pos:0};w.bits(3,3);let mut prev=vec![usize::MAX;65536];let mut i=0;while i<b.len(){let mut n=0;let mut distance=0;if i+2<b.len(){let key=|p:usize|((b[p]as usize*251+b[p+1]as usize)*251+b[p+2]as usize)&65535;let k=key(i);let old=prev[k];prev[k]=i;if old<i&&i-old<=32768{while n<258&&i+n<b.len()&&b[old+n]==b[i+n]{n+=1;}distance=i-old;}if n>=3{let l=(0..29).rev().find(|&j|LB[j]<=n).unwrap();let d=(0..30).rev().find(|&j|DB[j]<=distance).unwrap();w.literal(257+l);w.bits(n-LB[l],LE[l]);w.code(d,5);w.bits(distance-DB[d],de(d));for p in i+1..i+n{if p+2<b.len(){prev[key(p)]=p;}}i+=n;continue;}}
        w.literal(b[i]as usize);i+=1;}w.literal(256);w.b}
fn zip(b:&[u8])->R<Vec<Member>>{
    if b.len()<22{return Err("Missing ZIP end record");}
    let end=(b.len().saturating_sub(65557)..=b.len()-22).rev().find(|&i|b.get(i..i+4)==Some(b"PK\x05\x06")&&u16at(b,i+20).is_ok_and(|n|i+22+n as usize==b.len())).ok_or("Missing ZIP end record")?;
    if u16at(b,end+4)?!=0||u16at(b,end+6)?!=0{return Err("Multi-volume ZIP unsupported");}let n=u16at(b,end+10)? as usize;if n!=u16at(b,end+8)? as usize||n>COUNT{return Err("ZIP member limit");}
    let mut p=u32at(b,end+16)? as usize;let start=p;if p.checked_add(u32at(b,end+12)? as usize)!=Some(end){return Err("Invalid central directory");}
    let mut out=Vec::new();let mut ranges=Vec::new();let mut used=0usize;
    for _ in 0..n{if p+46>end||u32at(b,p)?!=0x02014b50{return Err("Invalid central entry");}
        let flag=u16at(b,p+8)?;let method=u16at(b,p+10)?;if flag&!0x080e!=0||!matches!(method,0|8)||u16at(b,p+34)?!=0{return Err("Unsupported ZIP encryption/method/volume");}
        let sum=u32at(b,p+16)?;let packed=u32at(b,p+20)? as usize;let size=u32at(b,p+24)? as usize;let nl=u16at(b,p+28)? as usize;let xl=u16at(b,p+30)? as usize;let cl=u16at(b,p+32)? as usize;let next=p+46+nl+xl+cl;if next>end{return Err("Truncated central entry");}
        let raw=&b[p+46..p+46+nl];let attr=u32at(b,p+38)?;let unix=u16at(b,p+4)?>>8==3;let typ=(attr>>16)&0xf000;let dir=raw.ends_with(b"/");if unix&&typ!=0&&typ!=(if dir{0x4000}else{0x8000}){return Err("Archive links/special files unsupported");}
        let name=name(raw,dir)?;let l=u32at(b,p+42)? as usize;if l+30>start||u32at(b,l)?!=0x04034b50||u16at(b,l+6)?!=flag||u16at(b,l+8)?!=method{return Err("Local ZIP header mismatch");}
        let ln=u16at(b,l+26)? as usize;let lx=u16at(b,l+28)? as usize;let at=l+30+ln+lx;
        if b.get(l+30..l+30+ln)!=Some(raw)||at.checked_add(packed).is_none_or(|v|v>start)||size>LIMIT-used||dir&&size!=0{return Err("Invalid ZIP member");}let mut stop=at+packed;
        if flag&8==0{if u32at(b,l+14)?!=sum||u32at(b,l+18)? as usize!=packed||u32at(b,l+22)? as usize!=size{return Err("ZIP size/CRC mismatch");}}
        else{if u32at(b,stop)?==0x08074b50{stop+=4;}if stop+12>start||u32at(b,stop)?!=sum||u32at(b,stop+4)? as usize!=packed||u32at(b,stop+8)? as usize!=size{return Err("Invalid ZIP descriptor");}stop+=12;}
        if ranges.iter().any(|&(a,z)|l<z&&a<stop){return Err("Overlapping ZIP entries");}ranges.push((l,stop));
        let data=if method==0{if packed!=size{return Err("ZIP stored size mismatch");}b[at..at+packed].to_vec()}else{inflate(&b[at..at+packed],size)?};
        if data.len()!=size||crc(&data)!=sum{return Err("ZIP CRC/length mismatch");}used+=size;out.push(Member{name,dir,data});p=next;
    }if p!=end{return Err("Central directory length mismatch");}validate(&out)?;Ok(out)
}
pub fn make_zip(v:&[Member])->R<Vec<u8>>{validate(v)?;let mut out=Vec::new();let mut central=Vec::new();for m in v{let n=if m.dir{alloc::format!("{}/",m.name)}else{m.name.clone()};let n=n.as_bytes();let compressed=if m.dir{Vec::new()}else{deflate(&m.data)};let(method,data)=if compressed.len()<m.data.len(){(8,compressed.as_slice())}else{(0,m.data.as_slice())};let offset=out.len()as u32;let sum=crc(&m.data);let packed=data.len()as u32;let size=m.data.len()as u32;
    p32(&mut out,0x04034b50);for x in [20,0,method,0,0x21]{p16(&mut out,x);}for x in [sum,packed,size]{p32(&mut out,x);}p16(&mut out,n.len()as u16);p16(&mut out,0);out.extend_from_slice(n);out.extend_from_slice(data);
    p32(&mut central,0x02014b50);for x in [0x314,20,0,method,0,0x21]{p16(&mut central,x);}for x in [sum,packed,size]{p32(&mut central,x);}for x in [n.len()as u16,0,0,0,0]{p16(&mut central,x);}p32(&mut central,if m.dir{0x41ed0010}else{0x81a40000});p32(&mut central,offset);central.extend_from_slice(n);}
    let offset=out.len()as u32;let len=central.len()as u32;out.extend_from_slice(&central);p32(&mut out,0x06054b50);for x in [0,0,v.len()as u16,v.len()as u16]{p16(&mut out,x);}p32(&mut out,len);p32(&mut out,offset);p16(&mut out,0);if out.len()>LIMIT{return Err("ZIP output limit");}Ok(out)}
fn field(b:&[u8])->&[u8]{&b[..b.iter().position(|&v|v==0).unwrap_or(b.len())]}
fn octal(b:&[u8])->R<usize>{let mut v=0usize;let mut seen=false;let mut end=false;for &c in b{if c==0||c==b' '{if seen{end=true;}continue;}if end||!(b'0'..=b'7').contains(&c){return Err("Invalid TAR number");}seen=true;v=v.checked_mul(8).and_then(|v|v.checked_add((c-b'0')as usize)).ok_or("TAR overflow")?;}Ok(v)}
fn tar(b:&[u8])->R<Vec<Member>>{let mut out=Vec::new();let mut at=0usize;let mut used=0;while at+512<=b.len(){let h=&b[at..at+512];if h.iter().all(|v|*v==0){if b.len()-at<1024||b[at..].iter().any(|v|*v!=0){return Err("Invalid TAR terminator");}validate(&out)?;return Ok(out);}
    if &h[257..263]!=b"ustar\0"&&&h[257..263]!=b"ustar "{return Err("Unsupported TAR header");}let sum:usize=h.iter().enumerate().map(|(i,&v)|if (148..156).contains(&i){32}else{v as usize}).sum();if octal(&h[148..156])?!=sum{return Err("TAR checksum mismatch");}
    let dir=h[156]==b'5';if !dir&&!matches!(h[156],0|b'0'){return Err("TAR links/extensions unsupported");}let n=octal(&h[124..136])?;if n>LIMIT-used||dir&&n!=0||out.len()>=COUNT{return Err("TAR expansion/member limit");}let mut path=field(&h[345..500]).to_vec();if !path.is_empty(){path.push(b'/');}path.extend_from_slice(field(&h[..100]));let name=name(&path,dir)?;at+=512;let data=b.get(at..at+n).ok_or("Truncated TAR member")?.to_vec();at=at+n.div_ceil(512)*512;used+=n;out.push(Member{name,dir,data});}Err("Missing TAR terminator")}
fn put_octal(b:&mut[u8],v:usize){let text=alloc::format!("{:0width$o}",v,width=b.len()-1);b[..text.len()].copy_from_slice(text.as_bytes());}
pub fn make_tar(v:&[Member])->R<Vec<u8>>{validate(v)?;let mut out=Vec::new();for m in v{let mut h=[0u8;512];let path=m.name.as_bytes();if path.len()<=100{h[..path.len()].copy_from_slice(path);}else{let i=m.name.rfind('/').ok_or("TAR filename too long")?;let(pre,n)=(&path[..i],&path[i+1..]);if pre.len()>155||n.len()>100{return Err("TAR filename too long");}h[..n.len()].copy_from_slice(n);h[345..345+pre.len()].copy_from_slice(pre);}put_octal(&mut h[100..108],if m.dir{0o755}else{0o644});put_octal(&mut h[108..116],0);put_octal(&mut h[116..124],0);put_octal(&mut h[124..136],m.data.len());put_octal(&mut h[136..148],0);h[148..156].fill(32);h[156]=if m.dir{b'5'}else{b'0'};h[257..263].copy_from_slice(b"ustar\0");h[263..265].copy_from_slice(b"00");let sum:usize=h.iter().map(|&v|v as usize).sum();let text=alloc::format!("{:06o}",sum);h[148..154].copy_from_slice(text.as_bytes());h[154]=0;h[155]=32;out.extend_from_slice(&h);out.extend_from_slice(&m.data);out.resize(out.len().div_ceil(512)*512,0);}out.resize(out.len()+1024,0);if out.len()>LIMIT{return Err("TAR output limit");}Ok(out)}
pub fn supported(n:&str)->bool{let n=n.to_ascii_lowercase();n.ends_with(".zip")||n.ends_with(".tar")}
pub fn decode(n:&str,b:&[u8])->R<Vec<Member>>{if b.len()>LIMIT{return Err("Archive input limit (4 MiB)");}let n=n.to_ascii_lowercase();if n.ends_with(".zip"){zip(b)}else if n.ends_with(".tar"){tar(b)}else{Err("Archive format not implemented yet")}}
pub fn self_test()->bool{let m=vec![Member{name:String::from("folder"),dir:true,data:Vec::new()},Member{name:String::from("folder/test.txt"),dir:false,data:vec![b'a';4096]}];for (n,f) in [("a.zip",make_zip as fn(&[Member])->R<Vec<u8>>),("a.tar",make_tar)]{let Ok(b)=f(&m)else{return false;};if decode(n,&b)!=Ok(m.iter().map(|e|Member{name:e.name.clone(),dir:e.dir,data:e.data.clone()}).collect())||decode(n,&b[..b.len()-1]).is_ok(){return false;}if n=="a.zip"&&b.len()>=4096{return false;}}name(b"../escape",false).is_err()&&name(b"C:/escape",false).is_err()}

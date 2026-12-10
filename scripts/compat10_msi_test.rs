extern crate alloc;
#[path="../src/msi_file.rs"] mod msi_file;
use msi_file::{Source,inspect};
use std::io::{Read,Seek,SeekFrom};
struct Disk{f:std::fs::File,len:u64,read:u64}
impl Source for Disk{
    fn len(&self)->u64{self.len}
    fn read_at(&mut self,off:u64,b:&mut[u8])->Result<(),&'static str>{
        if b.len()>4096||off.checked_add(b.len()as u64).is_none_or(|n|n>self.len){return Err("Outside source");}
        self.f.seek(SeekFrom::Start(off)).map_err(|_|"Seek")?;self.f.read_exact(b).map_err(|_|"Read")?;self.read+=b.len()as u64;Ok(())
    }
}
#[test]fn actual_msi(){
    let f=std::fs::File::open(std::env::var("COMPAT10_MSI").unwrap()).unwrap();let len=f.metadata().unwrap().len();
    let mut d=Disk{f,len,read:0};assert!(len>4*1024*1024);
    let r=inspect(&mut d).unwrap();assert_eq!(r.largest,5*1024*1024+17);assert!(r.streams>1);assert!(d.read<512*1024);
    println!("actual MSI: {:?}; metadata read {} bytes of {}",r,d.read,len);
}
struct Virtual{head:Vec<u8>,len:u64,read:usize}
impl Source for Virtual{
    fn len(&self)->u64{self.len}
    fn read_at(&mut self,off:u64,b:&mut[u8])->Result<(),&'static str>{let p=off as usize;let e=p.checked_add(b.len()).ok_or("Overflow")?;if b.len()>4096||e>self.head.len(){return Err("Unexpected payload access");}b.copy_from_slice(&self.head[p..e]);self.read+=b.len();Ok(())}
}
fn u16p(b:&mut[u8],i:usize,n:u16){b[i..i+2].copy_from_slice(&n.to_le_bytes());}
fn u32p(b:&mut[u8],i:usize,n:u32){b[i..i+4].copy_from_slice(&n.to_le_bytes());}
fn u64p(b:&mut[u8],i:usize,n:u64){b[i..i+8].copy_from_slice(&n.to_le_bytes());}
fn name(b:&mut[u8],s:&str,ty:u8){for(i,c)in s.encode_utf16().enumerate(){u16p(b,i*2,c);}u16p(b,64,((s.len()+1)*2)as u16);b[66]=ty;}
fn v4()->Virtual{
    const N:usize=43236;const S:usize=4096;const F:usize=43;const END:u32=0xfffffffe;
    let mut b=vec![0u8;(F+2)*S];b[..8].copy_from_slice(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1");
    u16p(&mut b,26,4);u16p(&mut b,28,0xfffe);u16p(&mut b,30,12);u16p(&mut b,32,6);
    for (o,v) in [(40,1),(44,F as u32),(48,F as u32),(56,4096),(60,END),(64,0),(68,END),(72,0)]{u32p(&mut b,o,v);}
    for i in 0..109{u32p(&mut b,76+i*4,if i<F{i as u32}else{u32::MAX});}
    b[S..(F+1)*S].fill(255);
    for i in 0..N{u32p(&mut b,S+i*4,if i<F{0xfffffffd}else if i==F||i==N-1{END}else{(i+1)as u32});}
    let dir=(F+1)*S;name(&mut b[dir..dir+128],"Root Entry",5);u32p(&mut b,dir+116,END);
    name(&mut b[dir+128..dir+256],"Payload",2);u32p(&mut b,dir+128+116,(F+1)as u32);u64p(&mut b,dir+128+120,((N-F-1)*S)as u64);
    Virtual{head:b,len:((N+1)*S)as u64,read:0}
}
#[test]fn large_v4_metadata_and_rejection(){
    let mut d=v4();let r=inspect(&mut d).unwrap();assert_eq!(r.major,4);assert_eq!(r.streams,1);assert!(r.largest>160*1024*1024);assert!(d.read<256*1024);
    let mut d=v4();u32p(&mut d.head,4096+44*4,44);assert!(inspect(&mut d).is_err());
    let mut d=v4();u32p(&mut d.head,80,0);assert!(inspect(&mut d).is_err());
    let mut d=v4();d.len-=1;assert!(inspect(&mut d).is_err());
}

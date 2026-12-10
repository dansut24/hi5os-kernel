extern crate alloc;
#[path="../src/transfer_fat.rs"] mod transfer_fat;
use transfer_fat::{ReadDisk,Volume,LIMIT};
use std::collections::BTreeMap;
struct Disk { sectors:BTreeMap<u32,[u8;512]>,bulk:usize,max_bulk:usize }
impl ReadDisk for Disk {
    fn read_sector(&mut self,lba:u32,b:&mut[u8;512])->bool{if lba>=LIMIT{return false;}*b=self.sectors.get(&lba).copied().unwrap_or([0;512]);true}
    fn read_blocks(&mut self,lba:u32,b:&mut[u8])->bool{if b.len()>65536||b.len()%512!=0{return false;}self.bulk+=1;self.max_bulk=self.max_bulk.max(b.len());for(i,q)in b.chunks_exact_mut(512).enumerate(){if !self.read_sector(lba+i as u32,q.try_into().unwrap()){return false;}}true}
}
fn put16(b:&mut[u8],i:usize,v:u16){b[i..i+2].copy_from_slice(&v.to_le_bytes());}
fn put32(b:&mut[u8],i:usize,v:u32){b[i..i+4].copy_from_slice(&v.to_le_bytes());}
const LEN:usize=1024*1024+17;
const DATA:u32=32+1024;
fn cluster(i:usize)->u32{if i<1024{3+i as u32}else{5000+(i-1024)as u32}}
fn fat(d:&mut Disk,c:u32,next:u32){let b=d.sectors.entry(32+c/128).or_insert([0;512]);put32(b,(c%128)as usize*4,next);}
fn fixture()->Disk{
    let mut d=Disk{sectors:BTreeMap::new(),bulk:0,max_bulk:0};let mut b=[0;512];
    put16(&mut b,11,512);b[13]=1;put16(&mut b,14,32);b[16]=1;put32(&mut b,32,131072);put32(&mut b,36,1024);put32(&mut b,44,2);b[71..82].copy_from_slice(b"HI5TRANSFER");b[510..].copy_from_slice(&[0x55,0xaa]);d.sectors.insert(0,b);
    let mut root=[0;512];root[..11].copy_from_slice(b"BIG     BIN");root[11]=0x20;put16(&mut root,26,3);put32(&mut root,28,LEN as u32);d.sectors.insert(DATA,root);fat(&mut d,2,0x0fff_ffff);
    let n=(LEN+511)/512;
    for i in 0..n{let c=cluster(i);fat(&mut d,c,if i+1==n{0x0fff_ffff}else{cluster(i+1)});let mut b=[0;512];for(j,x)in b.iter_mut().enumerate(){*x=((i*512+j)%251)as u8;}d.sectors.insert(DATA+c-2,b);}
    d
}
#[test]fn fragmented_stream_and_tail(){
    let mut d=fixture();let v=Volume::open(&mut d).unwrap();let mut s=v.stream(&mut d,"big.bin").unwrap();assert_eq!(s.len(),LEN);
    assert!(s.read(&mut d,1,&mut [0;512]).is_err());
    assert!(s.read(&mut d,0,&mut [0;1]).is_err());
    let mut buf=[0;65536];let mut pos=0;
    while pos<LEN{let n=(LEN-pos).min(buf.len());s.read(&mut d,pos as u64,&mut buf[..n]).unwrap();for(i,&x)in buf[..n].iter().enumerate(){assert_eq!(x,((pos+i)%251)as u8);}pos+=n;}
    assert_eq!(d.max_bulk,65536);assert!(d.bulk<40);
    assert!(v.read_file(&mut d,"BIG.BIN").is_err());
}
#[test]fn invalid_chain_rejected_before_data(){
    for next in [3,0,0x0fff_fff7,0x0fff_ffff]{let mut d=fixture();fat(&mut d,3,next);let v=Volume::open(&mut d).unwrap();assert!(v.stream(&mut d,"BIG.BIN").is_err());assert_eq!(d.bulk,0);}
    let mut d=fixture();fat(&mut d,cluster((LEN+511)/512-1),9000);let v=Volume::open(&mut d).unwrap();assert!(v.stream(&mut d,"BIG.BIN").is_err());
}

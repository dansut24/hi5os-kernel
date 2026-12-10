extern crate alloc;
#[path="../src/hi5fs.rs"] mod hi5fs;
use hi5fs::{Device,Fs,FIRST,EXPANSION_LBA,MAX_SECTORS,DOCUMENTS};
use std::collections::BTreeMap;
struct Sparse { blocks:BTreeMap<u32,[u8;512]>,writes:usize,fail:Option<usize> }
impl Sparse { fn new()->Self{Self{blocks:BTreeMap::new(),writes:0,fail:None}} }
impl Device for Sparse {
    fn end(&self)->u32{FIRST+MAX_SECTORS-EXPANSION_LBA-1}
    fn read(&mut self,lba:u32,b:&mut[u8;512])->bool{if !(FIRST..self.end()).contains(&lba){return false;}*b=self.blocks.get(&lba).copied().unwrap_or([0;512]);true}
    fn write(&mut self,lba:u32,b:&[u8;512])->bool{if !(FIRST..self.end()).contains(&lba)||self.fail.is_some_and(|n|self.writes>=n){return false;}self.writes+=1;self.blocks.insert(lba,*b);true}
    fn flush(&mut self)->bool{true}
}
#[test]fn legacy(){assert!(hi5fs::self_test());}
#[test]fn stream_copy_ranges_and_recovery(){
    let mut d=Sparse::new();let mut f=Fs::format(&mut d,"Local",1).unwrap();
    assert_eq!(f.version(),2);assert_eq!(f.max_file(),2*1024*1024*1024);assert!(f.capacity_bytes()>3*1024*1024*1024);
    let len=1024*1024+17;
    let id=f.create_stream(&mut d,DOCUMENTS,"data.bin",len,2,|pos,b|{assert!(b.len()<=65536);for(i,x)in b.iter_mut().enumerate(){*x=((pos+i as u64)%251)as u8;}Ok(())}).unwrap();
    let mut out=[0;1537];f.read_at(&mut d,id,507,&mut out).unwrap();for(i,&b)in out.iter().enumerate(){assert_eq!(b,((507+i)%251)as u8);}
    assert!(f.read_at(&mut d,id,len as u64-1,&mut out).is_err());
    let copy=f.copy(&mut d,id,DOCUMENTS,"copy.bin",3).unwrap();
    assert_eq!(f.read(&mut d,id).unwrap(),f.read(&mut d,copy).unwrap());
    let gen=f.generation();let mut calls=0;
    assert!(f.create_stream(&mut d,DOCUMENTS,"cancel.bin",131072,4,|_,b|{calls+=1;if calls>1{return Err("Cancelled");}b.fill(7);Ok(())}).is_err());
    assert!(f.child(DOCUMENTS,"cancel.bin").is_none());assert_eq!(f.generation(),gen);
    d.fail=Some(d.writes+2);assert!(f.write(&mut d,id,b"new",5).is_err());assert!(f.readonly);d.fail=None;
    let f=Fs::mount(&mut d).unwrap().unwrap();assert_eq!(f.generation(),gen);f.check(&mut d).unwrap();
    assert_eq!(f.entry(id).unwrap().len as usize,len);
}
#[test]fn invalid_geometry_marker(){
    let mut h=[0;512];h[..8].copy_from_slice(b"H5EXP002");assert!(hi5fs::expansion_end(&h,MAX_SECTORS).is_none());
}

#[test]fn atomic_archive_tree(){
    let mut d=Sparse::new();let mut f=Fs::format(&mut d,"Local",1).unwrap();
    let a=vec![7u8;8193];let b=vec![9u8;7777];
    let root=f.create_tree(&mut d,DOCUMENTS,"out",&[("folder/a.bin",false,&a),("folder/b.bin",false,&b),("empty",true,&[])],2).unwrap();
    let folder=f.child(root,"folder").unwrap();assert_eq!(f.read(&mut d,f.child(folder,"a.bin").unwrap()).unwrap(),a);assert_eq!(f.read(&mut d,f.child(folder,"b.bin").unwrap()).unwrap(),b);
    let gen=f.generation();assert!(f.create_tree(&mut d,DOCUMENTS,"bad",&[("ok",false,b"x"),("../outside",false,b"y")],3).is_err());assert!(f.child(DOCUMENTS,"bad").is_none());assert_eq!(f.generation(),gen);
    d.fail=Some(d.writes+20);assert!(f.create_tree(&mut d,DOCUMENTS,"interrupted",&[("a",false,&a),("b",false,&b)],4).is_err());d.fail=None;
    let f=Fs::mount(&mut d).unwrap().unwrap();assert_eq!(f.generation(),gen);assert!(f.child(DOCUMENTS,"interrupted").is_none());f.check(&mut d).unwrap();
}

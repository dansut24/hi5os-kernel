extern crate alloc;
#[path="../src/pe32.rs"]mod pe32;
#[path="../src/pe32_plan.rs"]mod pe32_plan;
#[path="../src/msi_file.rs"]mod msi_file;
use std::{fs::File,io::{Read,Seek,SeekFrom}};
use msi_file::Source;
struct Input{f:File,len:u64}
impl Source for Input{fn len(&self)->u64{self.len}fn read_at(&mut self,o:u64,b:&mut[u8])->Result<(),&'static str>{self.f.seek(SeekFrom::Start(o)).map_err(|_|"seek")?;self.f.read_exact(b).map_err(|_|"read")}}
fn main(){
    let a:Vec<_>=std::env::args().collect();
    let main=std::fs::read(&a[1]).unwrap();let dll=std::fs::read(&a[2]).unwrap();
    let ms=pe32::declared_size(&main).unwrap();let ds=pe32::declared_size(&dll).unwrap();
    let base=0x20000000u32;let db=base+ms as u32+4096;
    let mut mapped=vec![0;ds];let d=pe32::map_module(&dll,&mut mapped,db,true,|_,_|None).unwrap();assert!(d.entry==0&&d.relocs>0);
    let n=pe32::export(&d,&mapped,pe32::Symbol::Name("Hi5Add@4")).unwrap();let o=pe32::export(&d,&mapped,pe32::Symbol::Ordinal(7)).unwrap();assert_ne!(n,o);
    assert!(pe32::export(&d,&mapped,pe32::Symbol::Ordinal(99)).is_err());
    assert!(pe32::export(&d,&mapped,pe32::Symbol::Name("Hi5Ordinal@0")).is_err());
    let mut m=vec![0;ms];let r=pe32::map_module(&main,&mut m,base,false,|dll,s|if dll.eq_ignore_ascii_case("h5x86.dll"){pe32::export(&d,&mapped,s).ok()}else{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|i|base+(pe32::SHIM+i*16)as u32)}).unwrap();assert!(r.imports>=10);
    assert!(pe32::map_module(&main,&mut m,base,false,|_,_|None).is_err());
    assert!(pe32::map_module(&dll,&mut mapped,db,false,|_,_|None).is_err());
    let f=File::open(&a[3]).unwrap();let len=f.metadata().unwrap().len();let mut input=Input{f,len};let inv=msi_file::inventory(&mut input).unwrap();
    for v in &inv.payloads{
        let p=pe32_plan::inspect(v.bytes,|off,b|v.read(off,b,|o,b|input.read_at(o,b))).unwrap();
        println!("PLAN|{}|{}|{}|{}|{}",v.name,p.image,p.resource_bytes,p.eager_bytes,p.imports.len());
        for i in &p.imports{println!("IMPORT|{}|{}|{}|{}",v.name,i.dll,i.symbol,i.delayed);}
    }
    eprintln!("PASS: PE32 named/ordinal export graph, unresolved dependency rejection and actual Chrome file-backed plan");
}

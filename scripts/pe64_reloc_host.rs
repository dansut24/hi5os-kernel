extern crate alloc;
#[path="../src/pe64_pages.rs"] mod pages;
use std::{fs::File,io::{Read,Seek,SeekFrom}};
fn hash(b:&[u8])->u32{b.iter().fold(2166136261u32,|h,x|(h^*x as u32).wrapping_mul(16777619))}
fn main(){
    let p=std::env::args().nth(1).unwrap();
    let mut f=File::open(p).unwrap();let len=f.metadata().unwrap().len();
    let mut read=|off:u64,b:&mut[u8]|->Result<(),&'static str>{
        f.seek(SeekFrom::Start(off)).map_err(|_|"seek")?;
        f.read_exact(b).map_err(|_|"read")
    };
    let plan=pages::Plan::open(len,&mut read).unwrap();
    let new_base=plan.base+0x20000000;
    let patches=plan.relocations(new_base,&mut read).expect("PE64 DIR64 relocation plan");
    let mut digest=2166136261u64;
    for p in &patches{
        for b in p.rva.to_le_bytes().into_iter().chain(p.value.to_le_bytes()){
            digest=(digest^b as u64).wrapping_mul(1099511628211);
        }
    }
    println!("RELOC|{}|{}|{:016x}",new_base,patches.len(),digest);
    assert!(!patches.is_empty());
    let mut samples=vec![];
    for i in [0,patches.len()/4,patches.len()/2,patches.len()*3/4,patches.len()-1]{
        let r=patches[i].rva&!4095;if !samples.contains(&r){samples.push(r);}
    }
    if let Some(p)=patches.iter().find(|p|p.rva%4096>4088){for r in [p.rva&!4095,(p.rva&!4095)+4096]{if !samples.contains(&r){samples.push(r);}}}
    for r in samples{
        let mut b=[0u8;4096];let access=plan.relocated_page(r,&mut b,&patches,&mut read).unwrap();
        println!("PAGE|{}|{:?}|{:08x}",r,access,hash(&b));
    }
    assert!(plan.relocations(1,&mut read).is_err());
}

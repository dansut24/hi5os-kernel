extern crate alloc;
#[path="../src/pe64_pages.rs"] mod pages;
use std::{fs::File,io::{Read,Seek,SeekFrom}};
fn main(){
    let p=std::env::args().nth(1).expect("PE file");
    let mut f=File::open(p).unwrap();
    let len=f.metadata().unwrap().len();
    let mut bytes=0u64;let mut max_read=0usize;
    let mut read=|off:u64,b:&mut[u8]|->Result<(),&'static str>{
        f.seek(SeekFrom::Start(off)).map_err(|_|"seek")?;
        f.read_exact(b).map_err(|_|"read")?;
        bytes+=b.len()as u64;max_read=max_read.max(b.len());Ok(())
    };
    let plan=pages::Plan::open(len,&mut read).expect("file-backed PE64 plan");
    println!("PLAN|{}|{}|{}|{}",plan.size,plan.base,plan.entry,plan.dll);
    let mut samples=vec![0u32];
    for s in &plan.sections{
        if s.flags&0x40000000==0{continue;}
        let last=(s.span-1)/4096;
        for i in [0,last/2,last]{
            let r=s.rva+i*4096;if !samples.contains(&r){samples.push(r);}
        }
    }
    if plan.entry!=0{
        let r=plan.entry&!4095;if !samples.contains(&r){samples.push(r);}
    }
    for r in samples{
        let mut b=[0u8;4096];
        let a=plan.page(r,&mut b,&mut read).expect("file-backed page");
        let h=b.iter().fold(2166136261u32,|h,x|(h^*x as u32).wrapping_mul(16777619));
        println!("PAGE|{}|{:?}|{:08x}",r,a,h);
    }
    assert!(plan.page(plan.size,&mut [0;4096],&mut read).is_err());
    assert!(plan.page(1,&mut [0;4096],&mut read).is_err());
    println!("READ|{}|{}",bytes,max_read);
}

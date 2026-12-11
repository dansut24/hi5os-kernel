extern crate alloc;
#[path="../src/pe64_pages.rs"] mod pages;
use std::{fs::File,io::{Read,Seek,SeekFrom}};
fn read(f:&mut File,off:u64,b:&mut[u8])->Result<(),&'static str>{
    f.seek(SeekFrom::Start(off)).map_err(|_|"seek")?;
    f.read_exact(b).map_err(|_|"read")
}
fn main(){
    let mut a=std::env::args().skip(1);
    let source=a.next().unwrap();let target=a.next().unwrap();
    let base:u64=a.next().unwrap().parse().unwrap();
    let mut sf=File::open(source).unwrap();let slen=sf.metadata().unwrap().len();
    let mut tf=File::open(target).unwrap();let tlen=tf.metadata().unwrap().len();
    let s=pages::Plan::open(slen,|o,b|read(&mut sf,o,b)).unwrap();
    let t=pages::Plan::open(tlen,|o,b|read(&mut tf,o,b)).unwrap();
    assert!(t.dll);
    let mut patches=vec![];
    while let Some(slot)=a.next(){
        let slot:u32=slot.parse().unwrap();let name=a.next().unwrap();
        let sym=if let Some(n)=name.strip_prefix('#'){pages::ExportSymbol::Ordinal(n.parse().unwrap())}else{pages::ExportSymbol::Name(&name)};
        let p=s.import_patch(slot,&t,base,sym,|o,b|read(&mut tf,o,b)).expect("local DLL binding");
        println!("BIND|{}|{}|{}",p.rva,name,p.value);
        patches.push(p);
    }
    assert!(!patches.is_empty());
    assert!(s.import_patch(1,&t,base,pages::ExportSymbol::Name("missing"),|o,b|read(&mut tf,o,b)).is_err());
    assert!(t.resolve_export(pages::ExportSymbol::Name("Hi5NonexistentExport"),|o,b|read(&mut tf,o,b)).is_err());
    assert!(s.merge_patches(vec![],&[patches[0],patches[0]]).is_err());
    let relocated=s.relocations(s.base+0x20000000,|o,b|read(&mut sf,o,b)).unwrap();
    let merged=s.merge_patches(relocated,&patches).expect("nonoverlapping IAT and relocation overlays");
    for p in patches{
        let r=p.rva&!4095;let mut page=[0u8;4096];
        s.relocated_page(r,&mut page,&merged,|o,b|read(&mut sf,o,b)).unwrap();
        let off=(p.rva-r)as usize;
        assert_eq!(u64::from_le_bytes(page[off..off+8].try_into().unwrap()),p.value);
        println!("IAT|{}|{}",p.rva,p.value);
    }
}

extern crate alloc;
#[path="../src/pe32.rs"]mod pe32;
fn main(){
    let path=std::env::args().nth(1).expect("PE32 fixture");
    let file=std::fs::read(path).unwrap();let mut image=vec![0;pe32::IMAGE_LIMIT];
    for base in [0x600000,0x20000000,0x7fe00000]{let r=pe32::map(&file,&mut image,base).unwrap();assert_eq!(r.imports,4);assert!(r.relocs>0);assert_eq!(r.entry,base+0x1000);}
    let mut bad=file.clone();bad[0]=0;assert!(pe32::map(&bad,&mut image,0x600000).is_err());
    let pe=u32::from_le_bytes(file[60..64].try_into().unwrap())as usize;let mut bad=file.clone();bad[pe+4..pe+6].copy_from_slice(&0x8664u16.to_le_bytes());assert!(pe32::map(&bad,&mut image,0x600000).is_err());
    let mut bad=file.clone();let opt=pe+24;let size=u16::from_le_bytes(file[pe+20..pe+22].try_into().unwrap())as usize;let attr=opt+size+36;bad[attr..attr+4].copy_from_slice(&0xe0000020u32.to_le_bytes());assert!(pe32::map(&bad,&mut image,0x600000).is_err());
    assert!(pe32::map(&file[..512],&mut image,0x600000).is_err());
    assert!(pe32::map(&file,&mut image,0x600001).is_err());
    println!("PASS: independent host PE32 mapping, HIGHLOW relocations, four stdcall imports and malformed/W+X rejection");
}

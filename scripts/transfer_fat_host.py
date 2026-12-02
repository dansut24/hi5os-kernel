#!/usr/bin/env python3
"""Host FAT32 qualification using independent mkfs.fat/mtools and Rust reader."""
import pathlib, tempfile, subprocess
ROOT=pathlib.Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory(prefix="hi5-fat-") as td:
    d=pathlib.Path(td)
    img=d/"transfer.img"
    with img.open("wb") as f:f.truncate(64*1024*1024)
    subprocess.run(["mkfs.fat","-F","32","-s","1","-n","HI5TRANSFER",str(img)],check=True)
    payload=b"12.5,2,25\r\n"*200
    src=d/"SAMPLE.CSV";src.write_bytes(payload)
    subprocess.run(["mcopy","-i",str(img),str(src),"::SAMPLE.CSV"],check=True)
    (d/"main.rs").write_text(r'''extern crate alloc;
#[path="'''+str(ROOT/"src/transfer_fat.rs")+r'''"] mod transfer_fat;
use transfer_fat::{ReadDisk,Volume};
struct Disk(Vec<u8>);
impl ReadDisk for Disk{fn read_sector(&mut self,l:u32,b:&mut[u8;512])->bool{let n=l as usize*512;if n+512>self.0.len(){return false;}b.copy_from_slice(&self.0[n..n+512]);true}}
fn main(){
 let a:Vec<String>=std::env::args().collect();let mut d=Disk(std::fs::read(&a[1]).unwrap());let original=d.0.clone();
 let v=Volume::open(&mut d).unwrap();let files=v.list(&mut d).unwrap();assert_eq!(files.len(),1);assert_eq!(files[0].name,"SAMPLE.CSV");
 assert_eq!(v.read_file(&mut d,"sample.csv").unwrap(),std::fs::read(&a[2]).unwrap());assert!(v.read_file(&mut d,"MISSING.TXT").is_err());assert_eq!(d.0,original);
 d.0[71]^=1;assert!(Volume::open(&mut d).is_err());d.0=original;
 let reserved=u16::from_le_bytes(d.0[14..16].try_into().unwrap())as usize;let fat=reserved*512;
 let fl=u32::from_le_bytes(d.0[36..40].try_into().unwrap())as usize;let data=(reserved+d.0[16]as usize*fl)*512;
 let root=u32::from_le_bytes(d.0[44..48].try_into().unwrap())as usize;
 let root_off=data+(root-2)*512;let e=d.0[root_off..root_off+512].chunks_exact(32).find(|e|&e[..11]==b"SAMPLE  CSV").unwrap();
 let c=((u16::from_le_bytes(e[20..22].try_into().unwrap())as usize)<<16)|u16::from_le_bytes(e[26..28].try_into().unwrap())as usize;
 d.0[fat+c*4..fat+c*4+4].copy_from_slice(&(c as u32).to_le_bytes());
 assert!(v.read_file(&mut d,"SAMPLE.CSV").is_err());println!("PASS: independent FAT32 root listing, read-only bytes and corrupt chain rejection");
}
''')
    subprocess.run(["rustc","--edition=2021","-O",str(d/"main.rs"),"-o",str(d/"test")],check=True)
    subprocess.run([str(d/"test"),str(img),str(src)],check=True)

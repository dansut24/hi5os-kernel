//! Offline host-side file transfer. Operates on ordinary raw image files only.
//! Build: rustc --edition=2021 -O scripts/hi5fs_exchange.rs -o hi5fs-exchange
extern crate alloc;
#[path="../src/hi5fs.rs"] mod hi5fs;
use hi5fs::{Device,Fs,FIRST,END};
use std::{fs,io::Write,path::Path};
const HEADER:&[u8]=b"HI5OS-DATA-V1-7D1F6C0284A9E3B5";
const SIZE:usize=16*1024*1024;
type R<T>=Result<T,Box<dyn std::error::Error>>;
struct Disk(Vec<u8>);
impl Device for Disk {
    fn read(&mut self,lba:u32,b:&mut[u8;512])->bool{if !(FIRST..END).contains(&lba){return false;}let n=lba as usize*512;b.copy_from_slice(&self.0[n..n+512]);true}
    fn write(&mut self,lba:u32,b:&[u8;512])->bool{if !(FIRST..END).contains(&lba){return false;}let n=lba as usize*512;self.0[n..n+512].copy_from_slice(b);true}
    fn flush(&mut self)->bool{true}
}
fn ordinary(p:&Path,max:u64)->R<Vec<u8>>{let meta=fs::symlink_metadata(p)?;if !meta.is_file()||meta.len()>max{return Err("Not a bounded ordinary file".into());}let v=fs::read(p)?;if v.len()as u64>max{return Err("File changed or exceeds limit".into());}Ok(v)}
fn load(path:&Path)->R<Disk>{let b=ordinary(path,SIZE as u64)?;if b.len()!=SIZE||!b.starts_with(HEADER)||b[HEADER.len()..512].iter().any(|v|*v!=0){return Err("Expected recognised 16 MiB raw Hi5OS data image (not system image/QCOW2/device)".into());}Ok(Disk(b))}
fn mount(d:&mut Disk)->R<Fs>{let f=Fs::mount(d)?.ok_or("No initialised Hi5FS; initialise the guest first")?;f.check(d)?;Ok(f)}
fn write_new(path:&Path,b:&[u8])->R<()>{let mut file=fs::OpenOptions::new().write(true).create_new(true).open(path)?;file.write_all(b)?;file.sync_all()?;Ok(())}
fn insert(d:&mut Disk,f:&mut Fs,dest:&str,data:&[u8])->R<u32>{if !dest.starts_with('/') {return Err("Use an absolute guest file path".into());}let(parent,name)=f.split_path(hi5fs::ROOT,dest)?;let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();let id=f.create(d,parent,&name,data,now)?;f.check(d)?;if f.read(d,id)?!=data{return Err("Import readback mismatch".into());}Ok(id)}
fn self_test()->R<()>{let mut raw=vec![0;SIZE];raw[..HEADER.len()].copy_from_slice(HEADER);let mut d=Disk(raw.clone());let mut f=Fs::format(&mut d,"Local",0)?;let id=insert(&mut d,&mut f,"/Users/Local/Documents/test.csv",b"1,2\r\n")?;assert_eq!(f.read(&mut d,id)?,b"1,2\r\n");assert!(insert(&mut d,&mut f,"/Users/Local/Documents/test.csv",b"bad").is_err());assert!(insert(&mut d,&mut f,"/System/test.csv",b"bad").is_err());let f=mount(&mut d)?;assert_eq!(f.read(&mut d,id)?,b"1,2\r\n");assert_eq!(&d.0[..FIRST as usize*512],&raw[..FIRST as usize*512]);assert_eq!(&d.0[END as usize*512..],&raw[END as usize*512..]);println!("PASS: offline Hi5FS exchange, duplicate protection and unchanged legacy sectors");Ok(())}
fn run()->R<()>{
    let args:Vec<String>=std::env::args().collect();
    match args.get(1).map(String::as_str){
        Some("--self-test") if args.len()==2=>self_test(),
        Some("list") if args.len()==3=>{let mut d=load(Path::new(&args[2]))?;let f=mount(&mut d)?;for e in f.entries().iter().filter(|e|!e.dir){println!("{} bytes\t{}",e.len,f.path(e.id));}Ok(())},
        Some("extract") if args.len()==5=>{let mut d=load(Path::new(&args[2]))?;let f=mount(&mut d)?;let id=f.resolve(hi5fs::ROOT,&args[3]).ok_or("Guest file not found")?;let b=f.read(&mut d,id)?;write_new(Path::new(&args[4]),&b)?;println!("Extracted {} bytes",b.len());Ok(())},
        Some("import") if args.len()==6=>{let mut d=load(Path::new(&args[2]))?;let original=d.0.clone();let mut f=mount(&mut d)?;let b=ordinary(Path::new(&args[3]),hi5fs::MAX_FILE as u64)?;let id=insert(&mut d,&mut f,&args[4],&b)?;if d.0[..FIRST as usize*512]!=original[..FIRST as usize*512]||d.0[END as usize*512..]!=original[END as usize*512..]{return Err("Non-Hi5FS sectors changed".into());}write_new(Path::new(&args[5]),&d.0)?;println!("Imported {} bytes to {}; original image unchanged",b.len(),f.path(id));Ok(())},
        _=>Err("Usage: hi5fs-exchange list IMAGE | extract IMAGE GUEST_PATH OUTPUT | import IMAGE HOST_FILE GUEST_PATH NEW_IMAGE | --self-test".into())
    }
}
fn main(){if let Err(e)=run(){eprintln!("Error: {e}");std::process::exit(1);}}

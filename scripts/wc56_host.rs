extern crate alloc;
#[path="../src/msi_file.rs"] mod msi_file;
#[path="../src/msi_actions.rs"] mod msi_actions;
#[path="../src/msi_install.rs"] mod msi_install;
#[path="../src/wincompat.rs"] mod wincompat;
use std::{fs::File,io::{Read,Seek,SeekFrom}};
struct Input{file:File,len:u64}
impl Input{fn new(path:&str)->Self{let file=File::open(path).unwrap();let len=file.metadata().unwrap().len();Self{file,len}}}
impl msi_file::Source for Input{
    fn len(&self)->u64{self.len}
    fn read_at(&mut self,off:u64,out:&mut[u8])->Result<(),&'static str>{self.file.seek(SeekFrom::Start(off)).map_err(|_|"seek")?;self.file.read_exact(out).map_err(|_|"read")}
}
fn main(){
    use msi_file::Source;
    let a:Vec<_>=std::env::args().collect();
    let mut chrome=Input::new(&a[1]);let inv=msi_file::inventory(&mut chrome).unwrap();let p=msi_actions::inventory(&inv).unwrap();
    assert_eq!(p.property("ProductName"),Some("Google Chrome"));assert!(p.action("DoInstall").is_some_and(|a|a.ty==3074));assert_eq!(inv.payloads.len(),2);
    assert!(msi_actions::execute(&inv,&p).is_err());
    for v in &inv.payloads{let mut head=[0;64];v.read(0,&mut head,|off,b|chrome.read_at(off,b)).unwrap();assert_eq!(&head[..2],b"MZ");assert!(v.read(v.bytes,&mut [0],|off,b|chrome.read_at(off,b)).is_err());}
    let inv=msi_file::inventory(&mut Input::new(&a[2])).unwrap();let p=msi_actions::inventory(&inv).unwrap();let reg=msi_actions::execute(&inv,&p).unwrap();
    assert_eq!(reg.get("HKCU/Software/Hi5Fixture","Version").unwrap(),Some(&wincompat::Value::Dword(42)));
    assert_eq!(reg.get("HKCU/Software/Hi5Fixture","Label").unwrap(),Some(&wincompat::Value::String("wc6-live".into())));
    let inv=msi_file::inventory(&mut Input::new(&a[3])).unwrap();let p=msi_actions::inventory(&inv).unwrap();assert!(msi_actions::execute(&inv,&p).is_err());
    assert!(msi_install::plan(&mut Input::new(&a[4])).is_ok());
    println!("PASS: native parser actual Chrome tables and PE headers; bounded action fixture, invalid condition and old registry-only profile");
}

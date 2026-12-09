#[path="../src/update_sha.rs"] mod update_sha;
#[path="../src/large_transfer.rs"] mod large_transfer;
use large_transfer::{Source,Staging,Result,CHUNK,copy_verified};
use std::{fs::{self,File,OpenOptions},io::{Read,Write,Seek,SeekFrom,Cursor},path::PathBuf};
struct Input<R>(R);
impl<R:Read> Source for Input<R>{
    fn read(&mut self,b:&mut[u8])->Result<usize>{self.0.read(b).map_err(|_|"Source I/O")}
}
struct Disk {dir:PathBuf, file:Option<File>, limit:u64, len:u64, corrupt:bool, fail_write:bool}
impl Disk {
    fn new(name:&str)->Self{
        let dir=std::env::temp_dir().join(format!("hi5-wc3-{}-{name}",std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self{dir,file:None,limit:512*1024*1024,len:0,corrupt:false,fail_write:false}
    }
    fn pending(&self)->PathBuf{self.dir.join("pending")}
    fn published(&self)->PathBuf{self.dir.join("published")}
}
impl Drop for Disk{fn drop(&mut self){self.file.take();let _=fs::remove_dir_all(&self.dir);}}
impl Staging for Disk{
    fn capacity(&self)->u64{self.limit}
    fn begin(&mut self,len:u64)->Result<()>{
        if self.published().exists(){return Err("Destination already exists");}
        let f=OpenOptions::new().read(true).write(true).create_new(true).open(self.pending()).map_err(|_|"Begin I/O")?;
        self.file=Some(f);self.len=len;Ok(())
    }
    fn write(&mut self,off:u64,b:&[u8])->Result<()>{
        if self.fail_write{return Err("Injected write failure");}
        if off.checked_add(b.len()as u64).map_or(true,|e|e>self.len){return Err("Bounds");}
        let f=self.file.as_mut().ok_or("No stage")?;
        f.seek(SeekFrom::Start(off)).map_err(|_|"Seek")?;
        f.write_all(b).map_err(|_|"Write")
    }
    fn flush(&mut self)->Result<()>{
        let f=self.file.as_mut().ok_or("No stage")?;
        if self.corrupt{f.seek(SeekFrom::Start(0)).map_err(|_|"Seek")?;f.write_all(&[0]).map_err(|_|"Write")?;}
        f.sync_all().map_err(|_|"Flush")
    }
    fn read(&mut self,off:u64,b:&mut[u8])->Result<()>{
        let f=self.file.as_mut().ok_or("No stage")?;
        f.seek(SeekFrom::Start(off)).map_err(|_|"Seek")?;
        f.read_exact(b).map_err(|_|"Read")
    }
    fn publish(&mut self)->Result<()>{
        self.file.take();fs::rename(self.pending(),self.published()).map_err(|_|"Publish")
    }
    fn abort(&mut self){self.file.take();let _=fs::remove_file(self.pending());}
}
#[test]
fn large_real_disk_roundtrip(){
    let path=std::env::var("WC3_FIXTURE").expect("fixture path");
    let hex=std::env::var("WC3_SHA256").expect("independent SHA-256");
    let mut expected=[0u8;32];for (i,b) in expected.iter_mut().enumerate(){*b=u8::from_str_radix(&hex[2*i..2*i+2],16).unwrap();}
    let f=File::open(path).unwrap();let len=f.metadata().unwrap().len();assert!(len>170*1024*1024);
    let mut d=Disk::new("large");let mut buf=vec![0;CHUNK];
    copy_verified(&mut Input(f),&mut d,len,expected,&mut buf,||false).unwrap();
    assert_eq!(fs::metadata(d.published()).unwrap().len(),len);
    assert!(!d.pending().exists());
    let output=std::process::Command::new("sha256sum").arg(d.published()).output().unwrap();
    assert!(output.status.success());assert_eq!(&String::from_utf8(output.stdout).unwrap()[..64],hex);
    println!("WC3_HOST_STREAM_BYTES={len}; BUFFER_BYTES={CHUNK}; independent disk SHA256 PASS");
}
#[test]
fn rejection_and_cleanup(){
    let data=b"test data";let good=update_sha::digest(data);let mut buf=[0u8;3];
    for (i,src,len,hash,expected) in [
        (0,&data[..],10,good,"Truncated or invalid source"),
        (1,&data[..],8,good,"Unexpected trailing bytes"),
        (2,&data[..],9,[0;32],"Source digest mismatch"),
        (3,&data[..],9,good,"Storage digest mismatch"),
        (4,&data[..],9,good,"Injected write failure"),
        (5,&data[..],9,good,"Invalid length or insufficient storage")
    ] {
        let mut d=Disk::new(&format!("failure-{i}"));d.corrupt=i==3;d.fail_write=i==4;if i==5{d.limit=8;}
        assert_eq!(copy_verified(&mut Input(Cursor::new(src)),&mut d,len,hash,&mut buf,||false),Err(expected));
        assert!(!d.pending().exists()&&!d.published().exists());
    }
}
#[test]
fn cancellation_and_existing_file(){
    let mut d=Disk::new("cancel");let data=b"test data";let good=update_sha::digest(data);let mut buf=[0u8;3];let mut checks=0;
    assert_eq!(copy_verified(&mut Input(Cursor::new(data)),&mut d,9,good,&mut buf,||{checks+=1;checks==4}),Err("Cancelled"));
    assert!(!d.pending().exists()&&!d.published().exists());
    fs::write(d.published(),b"previous").unwrap();
    assert_eq!(copy_verified(&mut Input(Cursor::new(data)),&mut d,9,good,&mut buf,||false),Err("Destination already exists"));
    assert_eq!(fs::read(d.published()).unwrap(),b"previous");
}

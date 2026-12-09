//! WC3a: transport-independent bounded streaming and staged-file verification.
//! Not yet connected to native AHCI/Hi5FS, HTTP/TLS or the desktop.
use crate::update_sha::Sha256;
pub const CHUNK:usize=64*1024;
pub type Result<T>=core::result::Result<T,&'static str>;
pub trait Source {
    // Returns zero only at end of stream.
    fn read(&mut self, out:&mut [u8])->Result<usize>;
}
pub trait Staging {
    // Implementations must keep staged bytes inaccessible until publish succeeds.
    fn capacity(&self)->u64;
    fn begin(&mut self, length:u64)->Result<()>;
    fn write(&mut self, offset:u64, bytes:&[u8])->Result<()>;
    fn flush(&mut self)->Result<()>;
    fn read(&mut self, offset:u64, out:&mut [u8])->Result<()>;
    fn publish(&mut self)->Result<()>;
    // Must invalidate the incomplete stage; never remove a previously published file.
    fn abort(&mut self);
}
pub fn copy_verified(source:&mut impl Source, stage:&mut impl Staging,
    length:u64, expected:[u8;32], buffer:&mut [u8], mut cancelled:impl FnMut()->bool)->Result<()> {
    if length==0||length>stage.capacity(){return Err("Invalid length or insufficient storage");}
    if buffer.is_empty()||buffer.len()>CHUNK{return Err("Invalid streaming buffer");}
    if cancelled(){return Err("Cancelled");}
    if let Err(e)=stage.begin(length){stage.abort();return Err(e);}
    let outcome=(||{
        let mut position=0u64;let mut hash=Sha256::new();
        while position<length {
            if cancelled(){return Err("Cancelled");}
            let want=(length-position).min(buffer.len()as u64)as usize;
            let n=source.read(&mut buffer[..want])?;
            if n==0||n>want{return Err("Truncated or invalid source");}
            stage.write(position,&buffer[..n])?;
            hash.update(&buffer[..n]);position+=n as u64;
        }
        if cancelled(){return Err("Cancelled");}
        if source.read(&mut buffer[..1])?!=0{return Err("Unexpected trailing bytes");}
        if hash.finish()!=expected{return Err("Source digest mismatch");}
        stage.flush()?;
        let mut verify=Sha256::new();position=0;
        while position<length {
            if cancelled(){return Err("Cancelled");}
            let n=(length-position).min(buffer.len()as u64)as usize;
            stage.read(position,&mut buffer[..n])?;verify.update(&buffer[..n]);position+=n as u64;
        }
        if verify.finish()!=expected{return Err("Storage digest mismatch");}
        if cancelled(){return Err("Cancelled");}
        stage.publish()
    })();
    if outcome.is_err(){stage.abort();}
    outcome
}

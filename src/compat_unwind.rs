//! Bounded AMD64 UNWIND_INFO v1 interpreter for diagnostic backtraces.
//! Does not execute handlers, unwind a machine frame, or resume exceptions.
//! Guest-memory readers are supplied by the caller; no raw pointers here.
#[derive(Clone,Copy)]
pub struct Context{pub pc:u64,pub sp:u64,pub regs:[u64;16]}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Error{Invalid,Unsupported,Memory}
fn nonvolatile(r:usize)->bool{matches!(r,3|5|6|7|12..=15)}
fn add(a:u64,b:u64)->Result<u64,Error>{a.checked_add(b).ok_or(Error::Invalid)}
fn word(b:&[u8],i:usize)->Result<u16,Error>{let s=b.get(i..i+2).ok_or(Error::Invalid)?;Ok(u16::from_le_bytes([s[0],s[1]]))}
fn dword(b:&[u8],i:usize)->Result<u32,Error>{let s=b.get(i..i+4).ok_or(Error::Invalid)?;Ok(u32::from_le_bytes(s.try_into().map_err(|_|Error::Invalid)?))}
pub fn leaf(c:&mut Context,mut read:impl FnMut(u64)->Option<u64>)->Result<(),Error>{
    c.pc=read(c.sp).ok_or(Error::Memory)?;c.sp=add(c.sp,8)?;c.regs[4]=c.sp;Ok(())
}
pub fn unwind(c:&mut Context,prolog_offset:u32,info:&[u8],mut read:impl FnMut(u64)->Option<u64>)->Result<(),Error>{
    let h=info.get(..4).ok_or(Error::Invalid)?;
    if h[0]&7!=1||h[0]>>3&4!=0{return Err(Error::Unsupported);}
    let count=h[2]as usize;let codes=info.get(4..4+count*2).ok_or(Error::Invalid)?;
    let mut i=0;let mut prev=255u8;let mut x=*c;
    while i<count{
        let at=i*2;let offset=codes[at];let op=codes[at+1]&15;let r=(codes[at+1]>>4)as usize;
        if offset>prev||offset>h[1]{return Err(Error::Invalid);}prev=offset;
        let slots=match op{0|2|3=>1,1 if r==0=>2,1 if r==1=>3,4|8=>2,5|9=>3,_=>return Err(Error::Unsupported)};
        if i+slots>count{return Err(Error::Invalid);}
        if prolog_offset>=offset as u32{
            match op{
                0=>{if !nonvolatile(r){return Err(Error::Invalid);}x.regs[r]=read(x.sp).ok_or(Error::Memory)?;x.sp=add(x.sp,8)?;},
                1=>{let n=if r==0{word(codes,at+2)?as u64*8}else{dword(codes,at+2)?as u64};if n==0||n%8!=0{return Err(Error::Invalid);}x.sp=add(x.sp,n)?;},
                2=>x.sp=add(x.sp,(r as u64+1)*8)?,
                3=>{let reg=(h[3]&15)as usize;if r!=0||!nonvolatile(reg){return Err(Error::Invalid);}x.sp=x.regs[reg].checked_sub((h[3]>>4)as u64*16).ok_or(Error::Invalid)?;},
                4|5=>{if !nonvolatile(r){return Err(Error::Invalid);}let off=if op==4{word(codes,at+2)?as u64*8}else{dword(codes,at+2)?as u64};x.regs[r]=read(add(x.sp,off)?).ok_or(Error::Memory)?;},
                8|9=>{if r<6{return Err(Error::Invalid);}/* XMM restores do not affect integer stack tracing. */},
                _=>return Err(Error::Unsupported)
            }
        }
        i+=slots;
    }
    leaf(&mut x,read)?;*c=x;Ok(())
}
pub fn self_test()->bool{
    let mut c=Context{pc:0x1234,sp:0x1000,regs:[0;16]};
    let info=[1,5,2,0,5,0x32,1,0x30]; // sub rsp,32; push rbx
    let read=|at|match at{0x1020=>Some(0xabcd),0x1028=>Some(0x5678),_=>None};
    if unwind(&mut c,5,&info,read)!=Ok(())||c.pc!=0x5678||c.sp!=0x1030||c.regs[3]!=0xabcd{return false;}
    let mut c=Context{pc:0x1234,sp:0x1020,regs:[0;16]};
    if unwind(&mut c,1,&info,read)!=Ok(())||c.sp!=0x1030{return false;}
    let mut c=Context{pc:0,sp:0x1000,regs:[0;16]};
    if unwind(&mut c,5,&[1,5,2,0,5,0x32],read)!=Err(Error::Invalid)||c.sp!=0x1000{return false;}
    unwind(&mut c,5,&[0x21,0,0,0],read)==Err(Error::Unsupported)
}

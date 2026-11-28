//! Bounded ACPI S5/reset support for x86-64 VM firmware.
//! Copy only validated register descriptions before ExitBootServices.
use core::{arch::asm,ptr};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Config{a:u16,b:u16,sa:u8,sb:u8,reset:u16,rv:u8,smi:u16,enable:u8}
impl Config{const fn empty()->Self{Self{a:0,b:0,sa:0,sb:0,reset:0,rv:0,smi:0,enable:0}}}
static mut CONFIG:Config=Config::empty();
#[derive(Clone,Copy,PartialEq,Eq)]pub enum Action{Restart,Shutdown}
fn sum(b:&[u8])->u8{b.iter().fold(0u8,|a,b|a.wrapping_add(*b))}
fn u32at(b:&[u8],n:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(n..n+4)?.try_into().ok()?))}
fn u64at(b:&[u8],n:usize)->Option<u64>{Some(u64::from_le_bytes(b.get(n..n+8)?.try_into().ok()?))}
fn port(v:u64)->Option<u16>{if (0x100..=0xfffe).contains(&v){Some(v as u16)}else{None}}
fn gas(b:&[u8],off:usize,width:u8)->Option<u16>{let p=b.get(off..off+12)?;if p[0]!=1||p[1]!=width||p[2]!=0||!(p[3]==0||p[3]==if width==8{1}else{2}){return None;}let v=u64at(p,4)?;if width==8&&(0x64..=0xff).contains(&v){Some(v as u16)}else{port(v)}}
fn package_len(b:&[u8])->Option<(usize,usize)>{let h=*b.first()?;let n=(h>>6)as usize;if n==0{return Some(((h&63)as usize,1));}let mut len=(h&15)as usize;for i in 0..n{len|=(*b.get(i+1)? as usize)<<(4+8*i);}Some((len,n+1))}
fn integer(b:&[u8])->Option<(u64,usize)>{match *b.first()?{0=>Some((0,1)),1=>Some((1,1)),0x0a=>Some((*b.get(1)? as u64,2)),0x0b=>Some((u16::from_le_bytes(b.get(1..3)?.try_into().ok()?)as u64,3)),0x0c=>Some((u32at(b,1)? as u64,5)),0x0e=>Some((u64at(b,1)?,9)),_=>None}}
// Static Name(_S5_, Package(...)) only. No arbitrary AML execution.
fn s5(aml:&[u8])->Option<(u8,u8)>{
    let mut result=None;for i in 0..aml.len().saturating_sub(7){if aml[i]!=0x08{continue;}let mut n=i+1;if aml.get(n)==Some(&0x5c){n+=1;}if aml.get(n..n+4)!=Some(b"_S5_")||aml.get(n+4)!=Some(&0x12){continue;}let start=n+5;let Some((len,used))=package_len(&aml[start..])else{continue;};if len<used+3{continue;}let Some(end)=start.checked_add(len)else{continue;};let Some(b)=aml.get(start+used..end)else{continue;};if b[0]<2{continue;}let Some((a,k))=integer(&b[1..])else{continue;};let Some((c,_))=integer(&b[1+k..])else{continue;};if a>7||c>7{continue;}let v=(a as u8,c as u8);if result.is_some_and(|old|old!=v){return None;}result=Some(v);}result
}
fn fadt(f:&[u8],sleep:Option<(u8,u8)>)->Config{
    let mut c=Config::empty();if f.len()<116{return c;}let flags=u32at(f,112).unwrap_or(0);
    // Hardware-reduced ACPI needs a different sleep protocol.
    if flags&(1<<20)!=0{return c;}
    if let Some(v)=u32at(f,48){if (0x64..=0xffff).contains(&v)&&f[52]!=0{c.smi=v as u16;c.enable=f[52];}}
    if f[89]==2{if let Some((sa,sb))=sleep{
        let a=gas(f,172,16).or_else(||port(u32at(f,64).unwrap_or(0)as u64));
        let b=gas(f,184,16).or_else(||port(u32at(f,68).unwrap_or(0)as u64));
        if let Some(a)=a{c.a=a;c.b=b.unwrap_or(0);c.sa=sa;c.sb=sb;}
    }}
    if flags&(1<<10)!=0{if let Some(r)=gas(f,116,8){if let Some(v)=f.get(128){c.reset=r;c.rv=*v;}}}c
}
unsafe fn bytes(addr:u64,n:usize)->Option<&'static[u8]>{if addr<0x1000||n==0||addr.checked_add(n as u64)?>0x1_0000_0000{return None;}Some(core::slice::from_raw_parts(addr as *const u8,n))}
unsafe fn table(addr:u64,signature:&[u8;4])->Option<&'static[u8]>{let h=bytes(addr,36)?;if &h[..4]!=signature{return None;}let n=u32at(h,4)? as usize;if !(36..=1024*1024).contains(&n){return None;}let b=bytes(addr,n)?;if sum(b)!=0{return None;}Some(b)}
unsafe fn discover(rsdp:u64)->Option<Config>{
    let r=bytes(rsdp,20)?;if &r[..8]!=b"RSD PTR "||sum(r)!=0{return None;}
    let mut root=None;let mut size=4;
    if r[15]>=2{let ext=bytes(rsdp,36)?;let n=u32at(ext,20)? as usize;if (36..=4096).contains(&n)&&sum(bytes(rsdp,n)?)==0{root=table(u64at(ext,24)?,b"XSDT");if root.is_some(){size=8;}}}
    if root.is_none(){root=table(u32at(r,16)? as u64,b"RSDT");size=4;}
    let root=root?;if (root.len()-36)%size!=0{return None;}let mut result=None;
    for entry in root[36..].chunks_exact(size).take(256){let p=if size==8{u64at(entry,0)?}else{u32at(entry,0)? as u64};
        let Some(f)=table(p,b"FACP")else{continue;};let dsdt=u64at(f,140).filter(|x|*x!=0).and_then(|p|table(p,b"DSDT")).or_else(||table(u32at(f,40)? as u64,b"DSDT"));
        let c=fadt(f,dsdt.and_then(|d|s5(&d[36..])));if result.is_some(){return None;}result=Some(c);
    }result
}
// UEFI configuration entries: GUID (16 bytes) and vendor table pointer.
pub unsafe fn capture(entries:*const u8,count:usize){
    if entries.is_null()||count>256{return;}
    const ACPI2:[u8;16]=[0x71,0xe8,0x68,0x88,0xf1,0xe4,0xd3,0x11,0xbc,0x22,0,0x80,0xc7,0x3c,0x88,0x81];
    const ACPI1:[u8;16]=[0x30,0x2d,0x9d,0xeb,0x88,0x2d,0xd3,0x11,0x9a,0x16,0,0x90,0x27,0x3f,0xc1,0x4d];
    let mut v2=None;let mut v1=None;for i in 0..count{let p=entries.add(i*24);let id=core::slice::from_raw_parts(p,16);let addr=p.add(16).cast::<u64>().read_unaligned();if id==ACPI2{v2=Some(addr);}else if id==ACPI1{v1=Some(addr);}}
    if let Some(c)=v2.and_then(|a|discover(a)).or_else(||v1.and_then(|a|discover(a))){ptr::addr_of_mut!(CONFIG).write(c);}
}
fn config()->Config{unsafe{ptr::addr_of!(CONFIG).read()}}
fn vm()->bool{crate::boot::vmware()||{let c=unsafe{core::arch::x86_64::__cpuid(0x40000000)};c.ebx.to_le_bytes()==*b"TCGT"&&c.ecx.to_le_bytes()==*b"CGTC"&&c.edx.to_le_bytes()==*b"GTCG"}}
pub fn shutdown_available()->bool{config().a!=0}
pub fn restart_available()->bool{config().reset!=0||vm()}
pub fn report(){let c=config();crate::serial::metric("H5K: ACPI_PM1A=",c.a as u64);crate::serial::metric("H5K: ACPI_S5_TYPE=",c.sa as u64);crate::serial::metric("H5K: ACPI_RESET_PORT=",c.reset as u64);}
fn in16(port:u16)->u16{let v:u16;unsafe{asm!("in ax,dx",in("dx")port,out("ax")v,options(nomem,nostack,preserves_flags));}v}
fn out16(port:u16,v:u16){unsafe{asm!("out dx,ax",in("dx")port,in("ax")v,options(nomem,nostack,preserves_flags));}}
fn delay(){let start=crate::platform::ticks();while crate::platform::ticks().saturating_sub(start)<30{crate::platform::wait_tick();}}
pub fn execute(a:Action)->Result<(),&'static str>{
    let c=config();
    match a{Action::Shutdown=>{if c.a==0{return Err("ACPI S5 shutdown unavailable");}let mut old=in16(c.a);if old&1==0&&c.smi!=0{crate::platform::out(c.smi,c.enable);for _ in 0..10{delay();old=in16(c.a);if old&1!=0{break;}}}if old&1==0{return Err("ACPI SCI not enabled");}let mask=!((7<<10)|(1<<13));let v=(old&mask)|((c.sa as u16)<<10);let vb=if c.b!=0{(in16(c.b)&mask)|((c.sb as u16)<<10)}else{0};out16(c.a,v);if c.b!=0{out16(c.b,vb);out16(c.b,vb|(1<<13));}out16(c.a,v|(1<<13));delay();Err("Firmware did not power off; use VM controls")},
    Action::Restart=>{if c.reset!=0{crate::platform::out(c.reset,c.rv);delay();}if vm(){crate::platform::out(0xcf9,0x02);crate::platform::out(0xcf9,0x06);delay();}Err("Firmware reset unavailable; use VM controls")}}
}
pub fn self_test()->bool{
    let good=[0x08,0x5c,b'_',b'S',b'5',b'_',0x12,0x06,0x02,0x0a,0x05,0x0a,0x05];
    let bad=[0x08,b'_',b'S',b'5',b'_',0x12,0x06,0x02,0x0a,0x08,0x0a,0x05];
    let mut f=[0u8;196];f[89]=2;f[64..68].copy_from_slice(&0x604u32.to_le_bytes());f[112..116].copy_from_slice(&(1u32<<10).to_le_bytes());f[116..120].copy_from_slice(&[1,8,0,1]);f[120..128].copy_from_slice(&0xcf9u64.to_le_bytes());f[128]=6;
    let c=fadt(&f,s5(&good));s5(&good)==Some((5,5))&&s5(&bad).is_none()&&s5(&good[..10]).is_none()&&c.a==0x604&&c.sa==5&&c.reset==0xcf9&&c.rv==6&&fadt(&f,None).a==0
}

//! USB host-controller PCI inventory. No port resets, DMA or USB enumeration.
use alloc::vec::Vec;
use crate::platform as p;
#[derive(Clone,Copy)]pub struct Controller{pub bus:u8,pub device:u8,pub function:u8,pub vendor:u16,pub product:u16,pub kind:&'static str}
fn pci(b:u32,off:u32)->u32{p::out32(0xcf8,b|off);p::input32(0xcfc)}
pub fn scan()->Vec<Controller>{let mut controllers=Vec::new();for bus in 0..=255u32{for dev in 0..32u32{for fun in 0..8u32{
    let b=0x80000000|(bus<<16)|(dev<<11)|(fun<<8);let id=pci(b,0);if id&0xffff==0xffff{if fun==0{break;}continue;}
    let class=pci(b,8)>>8;
    if class>>8==0x0c03{let kind=match class&255{0=>"UHCI",0x10=>"OHCI",0x20=>"EHCI",0x30=>"xHCI",_=>"Other USB"};if controllers.len()<32{controllers.push(Controller{bus:bus as u8,device:dev as u8,function:fun as u8,vendor:id as u16,product:(id>>16)as u16,kind});}}
    if fun==0&&pci(b,12)&(1<<23)==0{break;}
}}}controllers}

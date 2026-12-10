//! Read-only PCI segment-zero inventory and CPUID topology hints.
//! No BAR sizing, device resets, DMA, driver binding or AP startup.
use alloc::vec::Vec;
use core::arch::x86_64::{__cpuid,__cpuid_count};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Device{pub bus:u8,pub device:u8,pub function:u8,pub vendor:u16,pub product:u16,pub class:u32}
impl Device{
    pub fn kind(self)->&'static str{match self.class{
        0x010601=>"SATA AHCI",0x010802=>"NVMe",0x010000=>"SCSI",0x010100..=0x0101ff=>"IDE",
        0x0c0300=>"USB UHCI",0x0c0310=>"USB OHCI",0x0c0320=>"USB EHCI",0x0c0330=>"USB xHCI",
        0x040100..=0x0401ff=>"Audio",0x040300..=0x0403ff=>"HD Audio",
        0x020000..=0x0200ff=>"Ethernet",0x028000..=0x0280ff=>"Other network",
        0x030000..=0x03ffff=>"Display",0x060400..=0x0604ff=>"PCI bridge",
        0x0d1100..=0x0d11ff=>"Bluetooth controller",
        _=>match self.class>>16{1=>"Storage",2=>"Network",4=>"Multimedia",6=>"Bridge",0x0c=>"Serial bus",_=>"PCI device"}
    }}
}
pub struct Inventory{pub devices:Vec<Device>,pub total:usize}
fn scan_with(mut read:impl FnMut(u32,u32)->u32)->Inventory{
    let mut devices=Vec::new();let mut total=0;
    for bus in 0..=255u32{for dev in 0..32u32{for fun in 0..8u32{
        let b=0x80000000|(bus<<16)|(dev<<11)|(fun<<8);
        let id=read(b,0);if id&0xffff==0xffff||id&0xffff==0{if fun==0{break;}continue;}
        let class=read(b,8)>>8;total+=1;
        if devices.len()<256{devices.push(Device{bus:bus as u8,device:dev as u8,function:fun as u8,vendor:id as u16,product:(id>>16)as u16,class});}
        if fun==0&&read(b,12)&(1<<23)==0{break;}
    }}}
    Inventory{devices,total}
}
pub fn scan()->Inventory{scan_with(|b,off|{crate::platform::out32(0xcf8,b|off);crate::platform::input32(0xcfc)})}
#[derive(Clone,Copy)]pub struct Cpu{pub package_logical:u16,pub threads_per_core:u16,pub topology_leaf:u32,pub apic:bool}
pub fn cpu()->Cpu{
    let max=unsafe{__cpuid(0)}.eax;let one=unsafe{__cpuid(1)};
    let fallback=if one.edx&(1<<28)!=0{((one.ebx>>16)&255).max(1)as u16}else{1};
    let mut result=Cpu{package_logical:fallback,threads_per_core:0,topology_leaf:0,apic:one.edx&(1<<9)!=0};
    for leaf in [0x1f,0x0b]{if max<leaf{continue;}let mut logical=0u16;let mut threads=0u16;
        for sub in 0..8{let r=unsafe{__cpuid_count(leaf,sub)};let n=(r.ebx&65535)as u16;let kind=(r.ecx>>8)&255;if kind==0||n==0{break;}logical=logical.max(n);if kind==1{threads=n;}}
        if logical>0{result.package_logical=logical;result.threads_per_core=threads;result.topology_leaf=leaf;break;}
    }result
}
pub fn log(inv:&Inventory){
    use crate::serial;
    let c=cpu();serial::metric("H5K: HW8_PCI_COUNT=",inv.total as u64);
    serial::metric("H5K: HW8_PACKAGE_LOGICAL=",c.package_logical as u64);
    serial::metric("H5K: HW8_ACTIVE_CPUS=",1);
    for (class,marker) in [(0x010601,"H5K: HW8_AHCI_COUNT="),(0x010802,"H5K: HW8_NVME_COUNT="),(0x0c0330,"H5K: HW8_XHCI_COUNT=")]{
        serial::metric(marker,inv.devices.iter().filter(|d|d.class==class).count()as u64);
    }
    serial::line("H5K: HW8_INVENTORY_OK");
}
pub fn self_test()->bool{
    // Multifunction devices, bus >0, absent function and non-multifunction skip.
    let a=scan_with(|b,o|{let key=b&0x00ff_ff00;match(key,o){
        (0x000800,0)=>0x12348086,(0x000800,8)=>0x01060100,(0x000800,12)=>0x00800000,
        (0x000a00,0)=>0x56781b36,(0x000a00,8)=>0x0c033000,(0x000a00,12)=>0,
        (0x010000,0)=>0x00101b36,(0x010000,8)=>0x01080200,(0x010000,12)=>0,
        (0x010100,0)=>0x99991234,_=>u32::MAX}});
    a.total==3&&a.devices.len()==3&&a.devices[0].kind()=="SATA AHCI"&&a.devices[1].function==2&&a.devices[1].kind()=="USB xHCI"&&a.devices[2].bus==1&&a.devices[2].kind()=="NVMe"
}

//! Minimal UEFI 2.x x64 ABI declarations. No firmware calls after handoff.
use crate::{kernel, serial};
use core::{ffi::c_void, ptr};

const ERROR: usize = 1 << (usize::BITS - 1);
const INVALID_PARAMETER: usize = ERROR | 2;
const SYSTEM_SIGNATURE: u64 = 0x5453_5953_2049_4249;
const BOOT_SIGNATURE: u64 = 0x5652_4553_544f_4f42;
const MAP_CAPACITY: usize = 128 * 1024;

#[repr(C)]
struct Header { signature: u64, revision: u32, size: u32, crc32: u32, reserved: u32 }
#[repr(C)]
pub struct SystemTable {
    header: Header,
    firmware_vendor: *const u16,
    firmware_revision: u32,
    console_in_handle: usize,
    console_in: usize,
    console_out_handle: usize,
    console_out: usize,
    stderr_handle: usize,
    stderr: usize,
    runtime_services: usize,
    boot_services: *const BootServices,
    config_count: usize,
    config_table: *const u8,
}

type GetMap = unsafe extern "efiapi" fn(*mut usize, *mut c_void, *mut usize, *mut usize, *mut u32) -> usize;
type ExitBoot = unsafe extern "efiapi" fn(usize, usize) -> usize;
type LocateProtocol = unsafe extern "efiapi" fn(*const Guid, *const c_void, *mut *mut c_void) -> usize;
#[repr(C)]
struct BootServices {
    header: Header,
    before_get_map: [usize; 4],
    get_memory_map: GetMap,
    allocate_pool: usize,
    free_pool: unsafe extern "efiapi" fn(*mut c_void)->usize,
    before_exit: [usize; 19],
    exit_boot_services: ExitBoot,
    before_locate: [usize; 10],
    locate_protocol: LocateProtocol,
}
#[repr(C)]
struct Guid { a: u32, b: u16, c: u16, d: [u8; 8] }
const GOP_GUID: Guid = Guid { a: 0x9042a9de, b: 0x23dc, c: 0x4a38, d: [0x96,0xfb,0x7a,0xde,0xd0,0x80,0x51,0x6a] };
#[repr(C)]
struct Gop { query_mode: unsafe extern "efiapi" fn(*mut Gop,u32,*mut usize,*mut *mut GopInfo)->usize, set_mode: unsafe extern "efiapi" fn(*mut Gop,u32)->usize, blt: usize, mode: *const GopMode }
#[repr(C)]
struct GopMode {
    max_mode: u32, mode: u32, info: *const GopInfo, info_size: usize,
    framebuffer_base: u64, framebuffer_size: usize,
}
#[repr(C)]
struct GopInfo {
    version: u32, width: u32, height: u32, pixel_format: u32,
    pixel_masks: [u32; 4], stride: u32,
}
#[derive(Clone, Copy)]
pub struct Framebuffer { pub base: usize, pub size: usize, pub width: usize, pub height: usize, pub stride: usize, pub format: u32 }
#[repr(align(16))]
struct MapBuffer([u8; MAP_CAPACITY]);
static mut MAP: MapBuffer = MapBuffer([0; MAP_CAPACITY]);

pub struct BootInfo {
    pub map: *const u8,
    pub map_size: usize,
    pub descriptor_size: usize,
    pub descriptor_version: u32,
    pub framebuffer: Option<Framebuffer>,
    pub clock: Option<crate::security::Clock>,
}

// Compile-time ABI guards for the only supported architecture.
const _: () = {
    assert!(core::mem::offset_of!(SystemTable, boot_services) == 96);
    assert!(core::mem::offset_of!(SystemTable, config_table) == 112);
    assert!(core::mem::offset_of!(BootServices, get_memory_map) == 56);
    assert!(core::mem::offset_of!(BootServices, free_pool) == 72);
    assert!(core::mem::offset_of!(BootServices, exit_boot_services) == 232);
    assert!(core::mem::offset_of!(BootServices, locate_protocol) == 320);
    assert!(core::mem::offset_of!(GopMode, framebuffer_base) == 24);
    assert!(core::mem::size_of::<GopInfo>() == 36);
};

unsafe fn graphics(bs: *const BootServices) -> Option<Framebuffer> {
    let mut interface = ptr::null_mut();
    if ((*bs).locate_protocol)(&GOP_GUID, ptr::null(), &mut interface) != 0 || interface.is_null() { return None; }
    let gop=interface.cast::<Gop>();
    if prefer_large_gop(){select_gop(bs,gop);}
    framebuffer(gop)
}
unsafe fn framebuffer(gop:*mut Gop)->Option<Framebuffer>{
    let mode = (*gop).mode;
    if mode.is_null() || (*mode).info.is_null() || (*mode).info_size < core::mem::size_of::<GopInfo>() { return None; }
    let info = &*(*mode).info;
    let fb = Framebuffer { base: (*mode).framebuffer_base as usize, size: (*mode).framebuffer_size, width: info.width as usize, height: info.height as usize, stride: info.stride as usize, format: info.pixel_format };
    let needed = fb.stride.checked_mul(fb.height)?.checked_mul(4)?;
    if fb.base == 0 || fb.base % 4 != 0 || fb.width == 0 || fb.height == 0 || fb.stride < fb.width || fb.format > 1 || needed > fb.size || fb.base.checked_add(needed).is_none() { return None; }
    Some(fb)
}
// VMware and explicit CI-only QEMU vendor opt into firmware mode negotiation.
pub fn vmware()->bool{let b=unsafe{core::arch::x86_64::__cpuid(1)};if b.ecx&(1<<31)==0{return false;}let h=unsafe{core::arch::x86_64::__cpuid(0x40000000)};h.ebx.to_le_bytes()==*b"VMwa"&&h.ecx.to_le_bytes()==*b"reVM"&&h.edx.to_le_bytes()==*b"ware"}
fn prefer_large_gop()->bool{let b=unsafe{core::arch::x86_64::__cpuid(0)};vmware()||(b.ebx.to_le_bytes()==*b"Hi5G"&&b.edx.to_le_bytes()==*b"opTe"&&b.ecx.to_le_bytes()==*b"stVM")}
fn mode_rank(w:u32,h:u32,format:u32,stride:u32)->u64{if w<640||h<480||w>1920||h>1080||stride<w||format>1{return 0;}if w==1920&&h==1080{return u64::MAX;}w as u64*h as u64}
fn viewport_rank(w:u32,h:u32,format:u32,stride:u32)->u64{let r=mode_rank(w,h,format,stride);if r==0{return 0;}if w==1280&&h==720{return u64::MAX;}if w==1024&&h==768{return u64::MAX-1;}if w<=1280&&h<=800{return 10000000+r;}1}
pub fn display_model_test()->bool{viewport_rank(1280,720,1,1280)>viewport_rank(1920,1080,1,1920)&&viewport_rank(1024,768,1,1024)>viewport_rank(1600,900,1,1600)&&mode_rank(1920,1080,1,1920)>mode_rank(1600,900,1,1600)&&mode_rank(2560,1440,1,2560)==0&&mode_rank(1024,768,2,1024)==0&&mode_rank(1024,768,1,1000)==0}
unsafe fn select_gop(bs:*const BootServices,g:*mut Gop){
    let m=(*g).mode;if m.is_null(){return;}
    let old=(*m).mode;let max=(*m).max_mode.min(256);
    let mut best=None;let mut rank=0;
    for i in 0..max{let mut size=0;let mut info=ptr::null_mut();if ((*g).query_mode)(g,i,&mut size,&mut info)!=0||info.is_null(){continue;}
        if size>=core::mem::size_of::<GopInfo>(){let v=&*info;let r=if vmware(){viewport_rank(v.width,v.height,v.pixel_format,v.stride)}else{mode_rank(v.width,v.height,v.pixel_format,v.stride)};if r>rank{rank=r;best=Some(i);}}
        ((*bs).free_pool)(info.cast());
    }
    if let Some(i)=best{if i!=old&&((*g).set_mode)(g,i)!=0{serial::line("H5K: GOP_PREFERRED_MODE_REJECTED");let _=((*g).set_mode)(g,old);}
        if framebuffer(g).is_none(){let _=((*g).set_mode)(g,old);}
    }
    if let Some(f)=framebuffer(g){serial::metric("H5K: GOP_WIDTH=",f.width as u64);serial::metric("H5K: GOP_HEIGHT=",f.height as u64);serial::line("H5K: GOP_PREFERRED_MODE_READY");}
}
// Only before ExitBootServices; no runtime pointer retained.
type GetTime=unsafe extern "efiapi" fn(*mut crate::security::EfiTime,*mut c_void)->usize;
#[repr(C)]struct RuntimeTime{header:Header,get_time:GetTime}
unsafe fn read_clock(table:*const SystemTable)->Option<crate::security::Clock>{
    let rt=(*table).runtime_services as *const RuntimeTime;
    if rt.is_null()||(*rt).header.signature!=0x56524553544e5552||((*rt).header.size as usize)<core::mem::size_of::<RuntimeTime>(){return None;}
    let mut time=crate::security::EfiTime::empty();
    if ((*rt).get_time)(&mut time,ptr::null_mut())!=0{return None;}
    crate::security::convert(time)
}
fn fail(reason: &str, status: usize) -> ! {
    serial::line(reason);
    serial::metric("H5K: EFI_STATUS=", status as u64);
    kernel::halt()
}

// Optional diagnostic file from the same ESP as the immutable boot dispatcher.
// Only an explicitly configured build reads it; no firmware calls after handoff.
#[repr(C)]struct DiagFs{revision:u64,open:unsafe extern "efiapi" fn(*mut DiagFs,*mut *mut DiagFile)->usize}
#[repr(C)]struct DiagFile{revision:u64,open:unsafe extern "efiapi" fn(*mut DiagFile,*mut *mut DiagFile,*const u16,u64,u64)->usize,close:unsafe extern "efiapi" fn(*mut DiagFile)->usize,delete:usize,read:unsafe extern "efiapi" fn(*mut DiagFile,*mut usize,*mut c_void)->usize}
type HandleProtocol=unsafe extern "efiapi" fn(usize,*const Guid,*mut *mut c_void)->usize;
unsafe fn diag_open(hp:HandleProtocol,device:usize,full:bool)->Option<*mut DiagFile>{
    let mut path:[u16;21]=[92,69,70,73,92,66,79,79,84,92,67,72,82,79,77,69,46,80,65,75,0];
    if full{path[17..20].copy_from_slice(&[70,85,76]);}
    diag_open_path(hp,device,&path)
}
unsafe fn diag_open_path(hp:HandleProtocol,device:usize,path:&[u16])->Option<*mut DiagFile>{
    if device==0{return None;}
    let guid=Guid{a:0x964e5b22,b:0x6459,c:0x11d2,d:[0x8e,0x39,0,0xa0,0xc9,0x69,0x72,0x3b]};
    let mut p=ptr::null_mut();if hp(device,&guid,&mut p)!=0||p.is_null(){return None;}
    let fs=p.cast::<DiagFs>();let mut root=ptr::null_mut();
    if ((*fs).open)(fs,&mut root)!=0||root.is_null(){return None;}
    let mut file=ptr::null_mut();let ok=((*root).open)(root,&mut file,path.as_ptr(),1,0)==0&&!file.is_null();
    let _=((*root).close)(root);if ok{Some(file)}else{None}
}
unsafe fn load_chrome_pack(bs:*const BootServices,hp:HandleProtocol,loaded:*mut c_void,g:&Guid)->Result<(),&'static str>{
    let Some(compact)=crate::pe32_sparse::chrome_expected()else{return Ok(());};
    if loaded.is_null(){return Err("Chrome diagnostic loaded image missing");}
    let l=loaded.cast::<u8>();
    let device=l.add(24).cast::<usize>().read();
    let parent=l.add(8).cast::<usize>().read();
    // LoadImage from a memory buffer may not provide a device handle.
    // Its parent is the trusted immutable dispatcher with the ESP handle.
    let parent_device=if parent!=0{
        let mut p=ptr::null_mut();
        if hp(parent,g,&mut p)==0&&!p.is_null(){p.cast::<u8>().add(24).cast::<usize>().read()}else{0}
    }else{0};
    let open=|full|diag_open(hp,device,full).or_else(||diag_open(hp,parent_device,full));
    let full=crate::pe32_sparse::chrome_full_expected().and_then(|m|open(true).map(|f|(f,m)));
    let (file,(size,hash))=if let Some(v)=full{v}else if let Some(f)=open(false){(f,compact)}else{
        // The downloadable manual image intentionally contains no Google bytes.
        // User-approved staged payloads are checked against the embedded digest.
        serial::line("H5K: CHROME_BOOT_PACK_ABSENT_MANUAL_MODE");return Ok(());
    };
    let alloc:unsafe extern "efiapi" fn(u32,u32,usize,*mut u64)->usize=core::mem::transmute((bs as *const usize).add(5).read());
    let free:unsafe extern "efiapi" fn(u64,usize)->usize=core::mem::transmute((bs as *const usize).add(6).read());
    let pages=size.div_ceil(4096);let mut base=0x7fff_ffffu64;
    if alloc(1,2,pages,&mut base)!=0{
        let _=((*file).close)(file);return Err("Chrome diagnostic reserved memory allocation");
    }
    if base==0||base%4096!=0||base.checked_add((pages*4096)as u64).is_none_or(|e|e>0x8000_0000){
        let _=((*file).close)(file);let _=free(base,pages);return Err("Chrome diagnostic memory range");
    }
    let p=base as *mut u8;let mut pos=0;
    while pos<size{
        let requested=(size-pos).min(1024*1024);let mut n=requested;
        if ((*file).read)(file,&mut n,p.add(pos).cast())!=0||n!=requested{break;}
        pos+=n;
    }
    let exact=pos==size;
    let mut tail=0u8;let mut more=1usize;
    let eof=exact&&((*file).read)(file,&mut more,(&mut tail as *mut u8).cast())==0&&more==0;
    let _=((*file).close)(file);
    if !eof||crate::update_sha::digest(core::slice::from_raw_parts(p,size))!=hash{
        ptr::write_bytes(p,0,pages*4096);let _=free(base,pages);return Err("Chrome diagnostic file length or hash mismatch");
    }
    crate::pe32_sparse::set_chrome_boot_data(p,size);
    serial::metric("H5K: CHROME_EXTERNAL_PACK_BYTES=",size as u64);
    serial::line("H5K: CHROME_EXTERNAL_PACK_VERIFIED");
    if crate::pe32_sparse::chrome_full_available(){serial::line("H5K: CHROME_FULL_PACK_VERIFIED");}Ok(())
}

// Explicit CI-only launcher source. Never include vendor bytes in BASE.EFI.
unsafe fn load_direct_source(bs:*const BootServices,hp:HandleProtocol,loaded:*mut c_void,g:&Guid,kind:u8)->Result<(),&'static str>{
    let elf=kind==1;let core=kind==2;let editor=kind==3;let resources=kind==4;
    const CORE_META:[u8;36]=[0x98,0xee,0x4,0x13,0x84,0x7c,0xb3,0x6f,0xb8,0x76,0xde,0x2a,0x49,0xd9,0x0b,0xb6,0x15,0x33,0xee,0xc0,0xd2,0xb9,0x8e,0x9f,0x2d,0xb8,0x2f,0x92,0x2a,0x65,0x5a,0x6d,0x37,0x00,0x35,0xf8];
    if core&&include_bytes!("../target/hi5-fixture/chrome-direct-launcher.meta").is_empty(){return Ok(());}
    let meta:&[u8]=if resources{include_bytes!("../target/hi5-fixture/native-editor-resources.meta")}else if editor{include_bytes!("../target/hi5-fixture/native-editor.meta")}else if core{&CORE_META}else if elf{include_bytes!("../target/hi5-fixture/chrome-direct-elf.meta")}else{include_bytes!("../target/hi5-fixture/chrome-direct-launcher.meta")};
    if meta.is_empty(){return Ok(());}
    if meta.len()!=36||loaded.is_null(){return Err("Chrome direct metadata");}
    let size=u32::from_le_bytes(meta[..4].try_into().unwrap())as usize;
    if size==0||if resources{size>2*1024*1024}else if editor{size!=8594928}else if core{size!=319090328}else{size>6*1024*1024}{return Err("Chrome direct source size");}
    let pin:[u8;32]=if resources{meta[4..].try_into().unwrap()}else if editor{[0x55,0x18,0xad,0x65,0xf5,0x76,0xb9,0x93,0xc4,0x8d,0xa1,0x87,0x8b,0xda,0x83,0xa6,0x2f,0x7a,0x10,0x1d,0x24,0x6a,0xef,0xab,0x47,0x23,0x79,0xca,0x88,0x00,0x39,0x0c]}else if core{[0x84,0x7c,0xb3,0x6f,0xb8,0x76,0xde,0x2a,0x49,0xd9,0x0b,0xb6,0x15,0x33,0xee,0xc0,0xd2,0xb9,0x8e,0x9f,0x2d,0xb8,0x2f,0x92,0x2a,0x65,0x5a,0x6d,0x37,0x00,0x35,0xf8]}else if elf{[0x70,0x6f,0x75,0xf7,0x5d,0x3d,0x13,0x73,0xdd,0x05,0x8a,0xc3,0x3e,0xe8,0x12,0xe7,0x44,0xbc,0x14,0xd8,0x68,0x4d,0x34,0xff,0xb1,0xa8,0x97,0x6a,0xde,0x5d,0xf2,0x57]}else{[0x7f,0x26,0xa3,0x70,0x51,0xac,0x79,0x8b,0xbe,0x82,0xb8,0x70,0xf1,0xeb,0x77,0x43,0x63,0x4a,0xe7,0x99,0x02,0xc6,0x35,0xf3,0x02,0x35,0xc9,0x64,0x51,0xb2,0x03,0xd4]};
    if meta[4..]!=pin{return Err("Chrome direct launcher identity");}
    let l=loaded.cast::<u8>();let device=l.add(24).cast::<usize>().read();let parent=l.add(8).cast::<usize>().read();
    let parent_device=if parent!=0{let mut p=ptr::null_mut();if hp(parent,g,&mut p)==0&&!p.is_null(){p.cast::<u8>().add(24).cast::<usize>().read()}else{0}}else{0};
    let path:&[u16]=if resources{&[92,69,70,73,92,66,79,79,84,92,78,80,80,82,69,83,46,80,65,75,0]}else if editor{&[92,69,70,73,92,66,79,79,84,92,78,80,80,88,54,52,46,69,88,69,0]}else if core{&[92,69,70,73,92,66,79,79,84,92,67,72,82,79,77,67,79,82,46,68,76,76,0]}else if elf{&[92,69,70,73,92,66,79,79,84,92,67,72,82,79,77,69,76,70,46,68,76,76,0]}else{&[92,69,70,73,92,66,79,79,84,92,67,72,82,79,77,69,88,54,52,46,69,88,69,0]};
    let Some(file)=diag_open_path(hp,device,path).or_else(||diag_open_path(hp,parent_device,path))else{
        if core{serial::line("H5K: CHROME64_CORE_SOURCE_ABSENT_LOW_MEMORY_PROFILE");return Ok(());}
        return Err("Chrome direct source absent");
    };
    let alloc:unsafe extern "efiapi" fn(u32,u32,usize,*mut u64)->usize=core::mem::transmute((bs as *const usize).add(5).read());
    let free:unsafe extern "efiapi" fn(u64,usize)->usize=core::mem::transmute((bs as *const usize).add(6).read());
    let pages=size.div_ceil(4096);let mut base=0x7fff_ffffu64;
    if alloc(1,2,pages,&mut base)!=0{let _=((*file).close)(file);return Err("Chrome direct allocation");}
    if base==0||base%4096!=0||base.checked_add((pages*4096)as u64).is_none_or(|e|e>0x8000_0000){let _=((*file).close)(file);let _=free(base,pages);return Err("Chrome direct source range");}
    let p=base as *mut u8;let mut pos=0;
    while pos<size{let requested=(size-pos).min(1024*1024);let mut n=requested;if ((*file).read)(file,&mut n,p.add(pos).cast())!=0||n!=requested{break;}pos+=n;}
    let mut tail=0u8;let mut more=1usize;
    let eof=pos==size&&((*file).read)(file,&mut more,(&mut tail as *mut u8).cast())==0&&more==0;
    let _=((*file).close)(file);
    if !eof||crate::update_sha::digest(core::slice::from_raw_parts(p,size))!=pin{ptr::write_bytes(p,0,pages*4096);let _=free(base,pages);return Err("Chrome direct source length/hash mismatch");}
    if resources{crate::trial::set_native_editor_resources(p,size);serial::line("H5K: NOTEPADPP_RESOURCE_PACK_VERIFIED");}else if editor{crate::trial::set_native_editor(p,size);serial::line("H5K: NOTEPADPP_SOURCE_VERIFIED");}else if core{crate::trial::set_direct_core(p,size);serial::metric("H5K: CHROME64_CORE_SOURCE_BYTES=",size as u64);serial::line("H5K: CHROME64_CORE_SOURCE_VERIFIED");}else if elf{crate::trial::set_direct_elf(p,size);serial::metric("H5K: CHROME64_ELF_SOURCE_BYTES=",size as u64);serial::line("H5K: CHROME64_ELF_SOURCE_VERIFIED");}else{crate::trial::set_direct_launcher(p,size);serial::metric("H5K: CHROME64_SOURCE_BYTES=",size as u64);serial::line("H5K: CHROME64_SOURCE_VERIFIED");}Ok(())
}
pub unsafe fn start(image: usize, table: *mut SystemTable) -> ! {
    if table.is_null() || (*table).header.signature != SYSTEM_SIGNATURE || ((*table).header.size as usize) < core::mem::size_of::<SystemTable>() { fail("H5K: BAD_SYSTEM_TABLE", 0); }
    let bs = (*table).boot_services;
    if bs.is_null() || (*bs).header.signature != BOOT_SIGNATURE || ((*bs).header.size as usize) < core::mem::size_of::<BootServices>() { fail("H5K: BAD_BOOT_SERVICES", 0); }
    // A trusted local dispatcher supplies this only for a candidate image.
    // Confirmation additionally matches the attempted state on the recognised disk.
    type HandleProtocol=unsafe extern "efiapi" fn(usize,*const Guid,*mut *mut c_void)->usize;
    let hp:HandleProtocol=core::mem::transmute((bs as *const usize).add(19).read());
    let g=Guid{a:0x5b1b31a1,b:0x9562,c:0x11d2,d:[0x8e,0x3f,0,0xa0,0xc9,0x69,0x72,0x3b]};
    let mut loaded=ptr::null_mut();
    if hp(image,&g,&mut loaded)==0&&!loaded.is_null(){let p=loaded.cast::<u8>();let n=p.add(48).cast::<u32>().read();let options=p.add(56).cast::<*const u8>().read();if n==48&&!options.is_null(){crate::update::capture_token(core::slice::from_raw_parts(options,48));}}
    if let Err(e)=load_chrome_pack(bs,hp,loaded,&g){fail(e,0);}
    if let Err(e)=load_direct_source(bs,hp,loaded,&g,0){fail(e,0);}
    if let Err(e)=load_direct_source(bs,hp,loaded,&g,1){fail(e,0);}
    if let Err(e)=load_direct_source(bs,hp,loaded,&g,2){fail(e,0);}
    if let Err(e)=load_direct_source(bs,hp,loaded,&g,3){fail(e,0);}
    if let Err(e)=load_direct_source(bs,hp,loaded,&g,4){fail(e,0);}
    // Only a staged, hash-verified editor build can opt into manual preview.
    if !include_bytes!("../target/hi5-fixture/native-editor.meta").is_empty()&&!loaded.is_null(){
        let l=loaded.cast::<u8>();let device=l.add(24).cast::<usize>().read();let parent=l.add(8).cast::<usize>().read();
        let parent_device=if parent!=0{let mut p=ptr::null_mut();if hp(parent,&g,&mut p)==0&&!p.is_null(){p.cast::<u8>().add(24).cast::<usize>().read()}else{0}}else{0};
        let path:&[u16]=&[92,69,70,73,92,66,79,79,84,92,78,80,80,77,65,78,46,70,76,71,0];
        if let Some(file)=diag_open_path(hp,device,path).or_else(||diag_open_path(hp,parent_device,path)){
            let mut bytes=[0u8;19];let mut n=bytes.len();
            let ok=((*file).read)(file,&mut n,bytes.as_mut_ptr().cast())==0&&n==18&&&bytes[..18]==b"HI5-NPP-MANUAL-101";
            let _=((*file).close)(file);
            if ok{crate::trial::set_native_editor_manual();serial::line("H5K: NOTEPADPP_MANUAL_REQUESTED");}
        }
    }
    serial::line(if crate::update::candidate_boot(){"H5K: UPDATE_CANDIDATE_BOOT"}else{"H5K: UPDATE_BASE_BOOT"});
    crate::power::capture((*table).config_table,(*table).config_count);
    let clock=read_clock(table);
    let framebuffer = graphics(bs);
    if framebuffer.is_some() { serial::line("H5K: GOP_FOUND"); } else { serial::line("H5K: GOP_UNAVAILABLE"); }
    let map = ptr::addr_of_mut!(MAP.0).cast::<u8>();
    // No firmware calls other than GetMemoryMap and ExitBootServices from here.
    // The fixed-size preallocated map avoids allocations changing the key.
    for _ in 0..4 {
        let mut size = MAP_CAPACITY;
        let mut key = 0usize;
        let mut stride = 0usize;
        let mut version = 0u32;
        let status = ((*bs).get_memory_map)(&mut size, map.cast(), &mut key, &mut stride, &mut version);
        if status != 0 { fail("H5K: MEMORY_MAP_FAILED", status); }
        if stride < 40 || size == 0 || size > MAP_CAPACITY || size % stride != 0 || version != 1 { fail("H5K: MEMORY_MAP_INVALID", 0); }
        let status = ((*bs).exit_boot_services)(image, key);
        if status == 0 {
            // No firmware boot-service pointers are passed to the kernel.
            core::arch::asm!("cli", options(nomem, nostack));
            kernel::enter(BootInfo { map, map_size: size, descriptor_size: stride, descriptor_version: version, framebuffer, clock });
        }
        if status != INVALID_PARAMETER { fail("H5K: EXIT_FAILED", status); }
    }
    fail("H5K: EXIT_RETRY_EXHAUSTED", INVALID_PARAMETER)
}

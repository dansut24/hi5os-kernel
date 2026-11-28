#![no_std]
#![no_main]
//! Tiny immutable UEFI dispatcher. Only a recognised dedicated update disk can
//! supply a candidate; baseline remains on the system ESP.
#[path="update_format.rs"]mod f;
#[path="update_sha.rs"]mod sha;
use core::{ffi::c_void,ptr,panic::PanicInfo};
type H=usize;type Status=usize;
const ERR:usize=1usize<<63;
#[repr(C)]#[derive(Clone,Copy)]struct Guid{a:u32,b:u16,c:u16,d:[u8;8]}
const LOADED:Guid=Guid{a:0x5b1b31a1,b:0x9562,c:0x11d2,d:[0x8e,0x3f,0,0xa0,0xc9,0x69,0x72,0x3b]};
const SFS:Guid=Guid{a:0x964e5b22,b:0x6459,c:0x11d2,d:[0x8e,0x39,0,0xa0,0xc9,0x69,0x72,0x3b]};
const PCI:Guid=Guid{a:0x4cf5b200,b:0x68b8,c:0x4ca5,d:[0x9e,0xec,0xb2,0x3e,0x3f,0x50,0x02,0x9a]};
const BLOCK:Guid=Guid{a:0x964e5b21,b:0x6459,c:0x11d2,d:[0x8e,0x39,0,0xa0,0xc9,0x69,0x72,0x3b]};
#[repr(C)]struct Loaded{rev:u32,parent:H,system:*mut c_void,device:H,path:*mut c_void,reserved:*mut c_void,options_size:u32,options:*mut c_void}
const _:()={assert!(core::mem::offset_of!(Loaded,device)==24);assert!(core::mem::offset_of!(Loaded,options_size)==48);assert!(core::mem::offset_of!(Loaded,options)==56);};
#[repr(C)]struct Media{id:u32,removable:u8,present:u8,logical:u8,readonly:u8,caching:u8,block:u32,align:u32,last:u64}
#[repr(C)]struct Block{revision:u64,media:*const Media,reset:usize,read:unsafe extern "efiapi" fn(*mut Block,u32,u64,usize,*mut c_void)->Status,write:unsafe extern "efiapi" fn(*mut Block,u32,u64,usize,*const c_void)->Status,flush:unsafe extern "efiapi" fn(*mut Block)->Status}
#[repr(C)]struct Fs{rev:u64,open:unsafe extern "efiapi" fn(*mut Fs,*mut *mut File)->Status}
#[repr(C)]struct File{rev:u64,open:unsafe extern "efiapi" fn(*mut File,*mut *mut File,*const u16,u64,u64)->Status,close:unsafe extern "efiapi" fn(*mut File)->Status,delete:usize,read:unsafe extern "efiapi" fn(*mut File,*mut usize,*mut c_void)->Status}
#[repr(align(4096))]struct Sector([u8;512]);
#[repr(align(4096))]struct Bulk([u8;131072]);
static mut BUF:Bulk=Bulk([0;131072]);
struct Efi{bs:*const usize,image:H}
impl Efi{
    unsafe fn func<T:Copy>(&self,i:usize)->T{let v=self.bs.add(i+3).read();core::mem::transmute_copy(&v)}
    unsafe fn protocol<T>(&self,h:H,g:&Guid)->Option<*mut T>{let fun:unsafe extern "efiapi" fn(H,*const Guid,*mut *mut c_void)->Status=self.func(16);let mut p=ptr::null_mut();if fun(h,g,&mut p)!=0||p.is_null(){None}else{Some(p.cast())}}
    unsafe fn alloc(&self,n:usize)->Option<*mut u8>{let fun:unsafe extern "efiapi" fn(u32,usize,*mut *mut c_void)->Status=self.func(5);let mut p=ptr::null_mut();if fun(2,n,&mut p)!=0||p.is_null(){None}else{Some(p.cast())}}
    unsafe fn free(&self,p:*mut u8){let fun:unsafe extern "efiapi" fn(*mut c_void)->Status=self.func(6);let _=fun(p.cast());}
    unsafe fn load(&self,p:*const u8,n:usize)->Option<H>{let fun:unsafe extern "efiapi" fn(u8,H,*const c_void,*const c_void,usize,*mut H)->Status=self.func(22);let mut h=0;if fun(0,self.image,ptr::null(),p.cast(),n,&mut h)!=0||h==0{None}else{Some(h)}}
    unsafe fn unload(&self,h:H){let fun:unsafe extern "efiapi" fn(H)->Status=self.func(25);let _=fun(h);}
    unsafe fn start(&self,h:H,token:Option<&[u8;48]>)->Status{if let Some(t)=token{let Some(l)=self.protocol::<Loaded>(h,&LOADED)else{self.unload(h);return ERR|1;};(*l).options_size=t.len()as u32;(*l).options=t.as_ptr()as *mut c_void;}let fun:unsafe extern "efiapi" fn(H,*mut usize,*mut *mut u16)->Status=self.func(23);fun(h,ptr::null_mut(),ptr::null_mut())}
    unsafe fn connect_sata(&self){
        // The boot order may have connected only the USB/system device.
        // Connect AHCI controllers through existing firmware drivers, before
        // locating their BlockIO handles. Never connect arbitrary controllers.
        let locate:unsafe extern "efiapi" fn(u32,*const Guid,*const c_void,*mut usize,*mut *mut H)->Status=self.func(36);
        let connect:unsafe extern "efiapi" fn(H,*const H,*const c_void,u8)->Status=self.func(30);
        let mut count=0;let mut handles=ptr::null_mut();if locate(2,&PCI,ptr::null(),&mut count,&mut handles)!=0||handles.is_null(){return;}
        if count<=256{for i in 0..count{let h=handles.add(i).read();let Some(p)=self.protocol::<usize>(h,&PCI)else{continue;};
            // EFI_PCI_IO_PROTOCOL: PollMem/PollIo, Mem and Io pairs, then Pci.Read.
            let read:unsafe extern "efiapi" fn(*mut usize,u32,u32,usize,*mut c_void)->Status=core::mem::transmute(p.add(6).read());
            let mut class=0u32;if read(p,2,8,1,(&mut class as *mut u32).cast())==0&&class>>8==0x010601{let _=connect(h,ptr::null(),ptr::null(),1);}
        }}self.free(handles.cast());
    }
    unsafe fn find(&self)->Option<(*mut Block,f::Payload)>{
        self.connect_sata();
        let fun:unsafe extern "efiapi" fn(u32,*const Guid,*const c_void,*mut usize,*mut *mut H)->Status=self.func(36);let mut n=0;let mut handles=ptr::null_mut();
        if fun(2,&BLOCK,ptr::null(),&mut n,&mut handles)!=0||handles.is_null(){return None;}
        let mut found=None;let mut multiple=false;
        if n<=256{for i in 0..n{let Some(b)=self.protocol::<Block>(handles.add(i).read(),&BLOCK)else{continue;};if (*b).media.is_null(){continue;}let m=&*(*b).media;if m.present==0||m.logical!=0||m.readonly!=0||m.block!=512||m.last!=f::SECTORS-1||m.align>4096||(m.align!=0&&!m.align.is_power_of_two()){continue;}let mut h=Sector([0;512]);if ((*b).read)(b,m.id,0,512,h.0.as_mut_ptr().cast())!=0{continue;}if let Some(p)=f::Payload::decode(&h.0){if found.is_some(){multiple=true;}found=Some((b,p));}}}
        self.free(handles.cast());if multiple{None}else{found}
    }
    unsafe fn baseline(&self)->Status{
        let Some(l)=self.protocol::<Loaded>(self.image,&LOADED)else{return ERR|1;};let Some(fs)=self.protocol::<Fs>((*l).device,&SFS)else{return ERR|1;};let mut root=ptr::null_mut();if ((*fs).open)(fs,&mut root)!=0||root.is_null(){return ERR|1;}
        let path:[u16;19]=[92,69,70,73,92,66,79,79,84,92,66,65,83,69,46,69,70,73,0];
        let mut file=ptr::null_mut();let ok=((*root).open)(root,&mut file,path.as_ptr(),1,0)==0&&!file.is_null();let _=((*root).close)(root);if !ok{return ERR|1;}
        let size=env!("H5_BASE_SIZE").parse::<usize>().unwrap_or(0);let hash=f::parse_hash(env!("H5_BASE_HASH").as_bytes());if size<512||size>f::MAX||hash.is_none(){let _=((*file).close)(file);return ERR|1;}
        let Some(p)=self.alloc(size)else{let _=((*file).close)(file);return ERR|1;};let mut n=size;let ok=((*file).read)(file,&mut n,p.cast())==0&&n==size;let _=((*file).close)(file);
        let valid=ok&&sha::digest(core::slice::from_raw_parts(p,size))==hash.unwrap();let h=if valid{self.load(p,size)}else{None};self.free(p);
        if let Some(h)=h{log("H5B: BASE_BOOT");self.start(h,None)}else{ERR|1}
    }
    unsafe fn candidate(&self){
        let Some((b,p))=self.find()else{return;};
        let Some(old)=read_state(b,p)else{log("H5B: STATE_INVALID");return;};let Some((_,s))=old else{return;};
        if s.phase==f::ATTEMPTED{let _=commit(b,old,p,f::ROLLED_BACK);log("H5B: TRIAL_ROLLBACK");return;}
        if !matches!(s.phase,f::STAGED|f::CONFIRMED){return;}
        let size=p.len as usize;let Some(buf)=self.alloc(size)else{log("H5B: CANDIDATE_MEMORY_FAILED");return;};
        let m=&*(*b).media;let mut off=0;let mut valid=true;let bulk=ptr::addr_of_mut!(BUF.0).cast::<u8>();
        while off<size{let n=(size-off).min(131072);let rounded=(n+511)&!511;if ((*b).read)(b,m.id,f::START+(off/512)as u64,rounded,bulk.cast())!=0{valid=false;break;}ptr::copy_nonoverlapping(bulk,buf.add(off),n);off+=n;}
        valid=valid&&sha::digest(core::slice::from_raw_parts(buf,size))==p.hash;
        let child=if valid{self.load(buf,size)}else{None};self.free(buf);
        let Some(child)=child else{let _=commit(b,old,p,f::ROLLED_BACK);log("H5B: CANDIDATE_REJECTED");return;};
        let state=if s.phase==f::STAGED{match commit(b,old,p,f::ATTEMPTED){Some(s)=>s,None=>{self.unload(child);log("H5B: ATTEMPT_COMMIT_FAILED");return;}}}else{s};
        let token=state.token();log(if state.phase==f::ATTEMPTED{"H5B: TRIAL_BOOT"}else{"H5B: CONFIRMED_BOOT"});
        let _=self.start(child,Some(&token)); // return means ExitBootServices not reached
        let current=read_state(b,p).flatten();if current.is_some(){let _=commit(b,current,p,f::ROLLED_BACK);}log("H5B: CANDIDATE_RETURNED");
    }
}
unsafe fn read_state(b:*mut Block,p:f::Payload)->Option<Option<(u64,f::State)>>{let m=&*(*b).media;let mut a=Sector([0;512]);let mut c=Sector([0;512]);if ((*b).read)(b,m.id,1,512,a.0.as_mut_ptr().cast())!=0||((*b).read)(b,m.id,2,512,c.0.as_mut_ptr().cast())!=0{return None;}f::read_pair(&a.0,&c.0,p).ok()}
unsafe fn commit(b:*mut Block,old:Option<(u64,f::State)>,p:f::Payload,phase:u8)->Option<f::State>{let (l,s)=f::transition(old,p,phase).ok()?;let m=&*(*b).media;let q=Sector(s.encode());if ((*b).write)(b,m.id,l,512,q.0.as_ptr().cast())!=0||((*b).flush)(b)!=0||read_state(b,p)!=Some(Some((l,s))){return None;}Some(s)}
fn out(p:u16,b:u8){unsafe{core::arch::asm!("out dx,al",in("dx")p,in("al")b,options(nomem,nostack,preserves_flags));}}
fn input(p:u16)->u8{let b:u8;unsafe{core::arch::asm!("in al,dx",in("dx")p,out("al")b,options(nomem,nostack,preserves_flags));}b}
fn log(s:&str){for b in s.bytes().chain([13,10]){for _ in 0..10000{if input(0x3fd)&0x20!=0{out(0x3f8,b);break;}}}}
#[no_mangle]pub extern "efiapi" fn efi_main(image:H,table:*const u8)->Status{unsafe{
    if table.is_null(){return ERR|1;}out(0x3f9,0);out(0x3fb,0x80);out(0x3f8,1);out(0x3f9,0);out(0x3fb,3);out(0x3fa,0xc7);out(0x3fc,0x0b);
    let bs=table.add(96).cast::<*const usize>().read();if bs.is_null(){return ERR|1;}let e=Efi{bs,image};e.candidate();e.baseline()
}}
#[panic_handler]fn panic(_: &PanicInfo)->!{log("H5B: PANIC");loop{unsafe{core::arch::asm!("cli","hlt",options(nomem,nostack));}}}

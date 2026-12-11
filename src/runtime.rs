//! Hi5Runtime 2: actual CPL3 CPU contexts, PIT preemption and private page roots.
//! Bundled known programs only. Single BSP. No arbitrary executable loader.
use alloc::{alloc::{alloc_zeroed,dealloc,Layout},vec::Vec};
use core::{arch::{asm,global_asm,x86_64::__cpuid},ptr};
use crate::{platform,cpu,serial};
pub const BASE:u64=0x1_0000_0000;
pub const DATA:u64=BASE+4096;
const NX:u64=1<<63;
const PAGES:usize=10;const PAGE:usize=4096;
pub const LIMIT:usize=32;pub const THREADS:usize=4;
const PRIVATE_LIMIT:usize=8;const WORKER_THREADS:usize=2;
const SLICE:u64=1; // PIT 100 Hz, 10 ms maximum nominal slice
const TIMER:u64=1;const SYSCALL:u64=2;const FAULT:u64=3;
const ERR:u64=u64::MAX;
#[repr(C,align(16))]#[derive(Clone,Copy)]struct Fx([u8;512]);
impl Fx{fn fresh()->Self{let mut f=Self([0;512]);f.0[..2].copy_from_slice(&0x037fu16.to_le_bytes());f.0[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());f}}
#[derive(Clone,Copy)]#[repr(C)]struct Frame{r:[u64;20]}
impl Frame{
    fn new(ip:u64,sp:u64,arg:u64)->Self{let mut r=[0;20];r[2]=arg;r[15]=ip;r[16]=0x23;r[17]=0x202;r[18]=sp;r[19]=0x1b;Self{r}}
}
#[no_mangle]static mut H5_NATIVE_ACTIVE:u64=0;
#[no_mangle]static mut H5_NATIVE_STATUS:u64=0;
#[no_mangle]static mut H5_NATIVE_BUDGET:u64=0;
#[no_mangle]static mut H5_NATIVE_KSP:u64=0;
#[no_mangle]static mut H5_NATIVE_KROOT:u64=0;
#[no_mangle]static mut H5_NATIVE_FRAME:Frame=Frame{r:[0;20]};
#[no_mangle]static mut H5_NATIVE_FX:Fx=Fx([0;512]);
#[no_mangle]static mut H5_NATIVE_KFX:Fx=Fx([0;512]);
// Fixed per-thread user FS base; kernel selector/base restored before Rust resumes.
#[no_mangle]static mut H5_NATIVE_USER_FS:u64=0;
#[no_mangle]static mut H5_NATIVE_KERNEL_FS:u64=0;
#[no_mangle]static mut H5_NATIVE_KERNEL_FS_SEL:u16=0;
global_asm!(r#"
.text
.global h5_native_enter
h5_native_enter:
    pushfq
    cli
    push rbx
    push rbp
    push rsi
    push rdi
    push r12
    push r13
    push r14
    push r15
    fxsave64 [rip+H5_NATIVE_KFX]
    mov [rip+H5_NATIVE_KSP],rsp
    mov rax,cr3
    mov [rip+H5_NATIVE_KROOT],rax
    mov cr3,rcx
    mov ax,fs
    mov word ptr [rip+H5_NATIVE_KERNEL_FS_SEL],ax
    mov ecx,0xc0000100
    rdmsr
    shl rdx,32
    or rax,rdx
    mov [rip+H5_NATIVE_KERNEL_FS],rax
    xor eax,eax
    mov fs,ax
    mov rax,[rip+H5_NATIVE_USER_FS]
    mov rdx,rax
    shr rdx,32
    mov ecx,0xc0000100
    wrmsr
    mov qword ptr [rip+H5_NATIVE_ACTIVE],1
    lea rax,[rip+H5_NATIVE_FRAME]
    push qword ptr [rax+152]
    push qword ptr [rax+144]
    push qword ptr [rax+136]
    push qword ptr [rax+128]
    push qword ptr [rax+120]
    fxrstor64 [rip+H5_NATIVE_FX]
    mov rbx,[rax+8]
    mov rcx,[rax+16]
    mov rdx,[rax+24]
    mov rsi,[rax+32]
    mov rdi,[rax+40]
    mov rbp,[rax+48]
    mov r8,[rax+56]
    mov r9,[rax+64]
    mov r10,[rax+72]
    mov r11,[rax+80]
    mov r12,[rax+88]
    mov r13,[rax+96]
    mov r14,[rax+104]
    mov r15,[rax+112]
    mov rax,[rax]
    iretq
.global h5_native_timer
h5_native_timer:
    cmp qword ptr [rsp+8],0x23
    jne h5_native_timer_done
    dec qword ptr [rip+H5_NATIVE_BUDGET]
    jnz h5_native_timer_done
    mov qword ptr [rip+H5_NATIVE_STATUS],1
    jmp h5_native_save
h5_native_timer_done:
    iretq
.global h5_native_syscall
h5_native_syscall:
    cmp qword ptr [rip+H5_X86_ACTIVE],1
    je h5_x86_fault_noerror
    cmp qword ptr [rip+H5_NATIVE_ACTIVE],1
    jne h5_bad
    cmp qword ptr [rsp+8],0x23
    jne h5_bad
    mov qword ptr [rip+H5_NATIVE_STATUS],2
    jmp h5_native_save
.global h5_native_fault_error
h5_native_fault_error:
    cmp qword ptr [rsp+16],0x23
    jne h5_bad
    add rsp,8
.global h5_native_fault_noerror
h5_native_fault_noerror:
    cmp qword ptr [rsp+8],0x23
    jne h5_bad
    mov qword ptr [rip+H5_NATIVE_STATUS],3
h5_native_save:
    cli
    cld
    push r15
    push r14
    push r13
    push r12
    push r11
    push r10
    push r9
    push r8
    push rbp
    push rdi
    push rsi
    push rdx
    push rcx
    push rbx
    push rax
    fxsave64 [rip+H5_NATIVE_FX]
    mov rsi,rsp
    lea rdi,[rip+H5_NATIVE_FRAME]
    mov ecx,20
    rep movsq
    mov rax,[rip+H5_NATIVE_KROOT]
    mov cr3,rax
    mov ax,word ptr [rip+H5_NATIVE_KERNEL_FS_SEL]
    mov fs,ax
    mov rax,[rip+H5_NATIVE_KERNEL_FS]
    mov rdx,rax
    shr rdx,32
    mov ecx,0xc0000100
    wrmsr
    mov qword ptr [rip+H5_NATIVE_ACTIVE],0
    mov rsp,[rip+H5_NATIVE_KSP]
    fxrstor64 [rip+H5_NATIVE_KFX]
    pop r15
    pop r14
    pop r13
    pop r12
    pop rdi
    pop rsi
    pop rbp
    pop rbx
    popfq
    ret

// Bundled position-independent native samples, copied to read-only user code.
// ABI: INT 82h; RAX syscall, RCX/RDX/R8 arguments. No external relocations.
.global h5_counter_start
.global h5_counter_end
h5_counter_start:
    mov rbx,0x100001000
    mov r12,0x12345678
h5_counter_loop:
    inc r12
    movq xmm1,r12
    inc qword ptr [rbx]
    jmp h5_counter_loop
h5_counter_end:
.global h5_fault_start
.global h5_fault_end
h5_fault_start:
    mov rax,0x100000
    mov rax,[rax]
    ud2
h5_fault_end:
.global h5_exit_start
.global h5_exit_end
h5_exit_start:
    mov eax,1
    mov ecx,42
    int 0x82
    ud2
h5_exit_end:
.global h5_send_start
.global h5_send_end
h5_send_start:
    mov edx,0x4835
    mov eax,4
    int 0x82
    xor ecx,ecx
    mov eax,1
    int 0x82
    ud2
h5_send_end:
.global h5_recv_start
.global h5_recv_end
h5_recv_start:
    mov eax,25
    mov ecx,10
    int 0x82
    cmp rax,-1
    jne h5_recv_got
    jmp h5_recv_start
h5_recv_got:
    mov rbx,0x100001000
    mov [rbx],rax
    mov ecx,eax
    mov eax,1
    int 0x82
    ud2
h5_recv_end:
.global h5_file_start
.global h5_file_end
h5_file_start:
    mov eax,7
    mov ecx,99
    xor edx,edx
    mov r8d,1
    int 0x82
    cmp rax,-1
    jne h5_file_fail
    mov eax,7
    mov ecx,1
    mov edx,4095
    mov r8d,2
    int 0x82
    cmp rax,-1
    jne h5_file_fail
    mov eax,7
    mov ecx,1
    xor edx,edx
    mov r8d,4096
    int 0x82
    cmp rax,-1
    je h5_file_fail
    mov ecx,eax
    mov eax,1
    int 0x82
    ud2
h5_file_fail:
    mov ecx,255
    mov eax,1
    int 0x82
    ud2
h5_file_end:
.global h5_sleep_start
.global h5_sleep_end
h5_sleep_start:
    mov eax,3
    mov ecx,3
    int 0x82
    mov eax,1
    mov ecx,17
    int 0x82
    ud2
h5_sleep_end:
.global h5_service_start
.global h5_service_end
h5_service_start:
    mov rbx,0x100001000
h5_service_loop:
    inc qword ptr [rbx]
    mov eax,3
    mov ecx,5
    int 0x82
    jmp h5_service_loop
h5_service_end:

// Native arena qualification only. Runs at CPL3 under the existing scheduler.
// Touch both sides of a 2 MiB page-table boundary, unmap, reallocate, verify zero.
.global h5_arena_start
.global h5_arena_end
h5_arena_start:
    mov eax,12
    mov ecx,513
    int 0x82
    mov rbx,0x100200000
    cmp rax,rbx
    jne h5_arena_fail
    cmp qword ptr [rbx],0
    jne h5_arena_fail
    cmp qword ptr [rbx+0x200000],0
    jne h5_arena_fail
    mov qword ptr [rbx],0x1234
    mov qword ptr [rbx+0x1ffff8],0x5678
    mov qword ptr [rbx+0x200000],0x1357
    cmp qword ptr [rbx],0x1234
    jne h5_arena_fail
    cmp qword ptr [rbx+0x1ffff8],0x5678
    jne h5_arena_fail
    cmp qword ptr [rbx+0x200000],0x1357
    jne h5_arena_fail
    mov eax,13
    mov rcx,rbx
    int 0x82
    test rax,rax
    jne h5_arena_fail
    mov eax,12
    mov ecx,513
    int 0x82
    cmp rax,rbx
    jne h5_arena_fail
    cmp qword ptr [rbx],0
    jne h5_arena_fail
    cmp qword ptr [rbx+0x1ffff8],0
    jne h5_arena_fail
    cmp qword ptr [rbx+0x200000],0
    jne h5_arena_fail
    mov eax,13
    mov rcx,rbx
    int 0x82
    test rax,rax
    jne h5_arena_fail
    mov eax,1
    mov ecx,74
    int 0x82
    ud2
h5_arena_fail:
    mov eax,1
    mov ecx,255
    int 0x82
    ud2
h5_arena_end:
"#);
extern "efiapi"{fn h5_native_enter(root:u64);fn h5_native_syscall();fn h5_counter_start();fn h5_counter_end();fn h5_fault_start();fn h5_fault_end();fn h5_exit_start();fn h5_exit_end();fn h5_send_start();fn h5_send_end();fn h5_recv_start();fn h5_recv_end();fn h5_file_start();fn h5_file_end();fn h5_sleep_start();fn h5_sleep_end();fn h5_service_start();fn h5_service_end();fn h5_arena_start();fn h5_arena_end();}
pub unsafe fn install_gate(){platform::gate(130,h5_native_syscall as usize,0xee);}
pub(crate) unsafe fn gate_ok()->bool{platform::gate_matches(130,h5_native_syscall as usize,0xee)}
fn supported()->bool{unsafe{__cpuid(0x80000000).eax>=0x80000001&&__cpuid(0x80000001).edx&(1<<20)!=0&&__cpuid(1).edx&(1<<24)!=0}}
unsafe fn msr(n:u32)->u64{let a:u32;let d:u32;asm!("rdmsr",in("ecx")n,out("eax")a,out("edx")d,options(nostack));(d as u64)<<32|a as u64}
unsafe fn set_msr(n:u32,v:u64){asm!("wrmsr",in("ecx")n,in("eax")v as u32,in("edx")(v>>32)as u32,options(nostack));}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Program{Counter,Fault,Exit,Send,Receive,File,Sleep,Service,NativeElf,BrowserWorker}
impl Program{
    pub fn name(self)->&'static str{match self{Self::Counter=>"Counter",Self::Fault=>"Fault probe",Self::Exit=>"Exit probe",Self::Send=>"IPC sender",Self::Receive=>"IPC receiver",Self::File=>"Hi5FS reader",Self::Sleep=>"Sleep probe",Self::Service=>"Heartbeat service",Self::NativeElf=>"Native ELF ABI probe",Self::BrowserWorker=>"Browser worker ABI probe"}}
    fn code(self)->&'static[u8]{let(a,b)=match self{Self::Counter=>(h5_counter_start as usize,h5_counter_end as usize),Self::Fault=>(h5_fault_start as usize,h5_fault_end as usize),Self::Exit=>(h5_exit_start as usize,h5_exit_end as usize),Self::Send=>(h5_send_start as usize,h5_send_end as usize),Self::Receive=>(h5_recv_start as usize,h5_recv_end as usize),Self::File=>(h5_file_start as usize,h5_file_end as usize),Self::Sleep=>(h5_sleep_start as usize,h5_sleep_end as usize),Self::Service=>(h5_service_start as usize,h5_service_end as usize),Self::NativeElf|Self::BrowserWorker=>return &[]};if b<=a||b-a>PAGE{return &[];}unsafe{core::slice::from_raw_parts(a as *const u8,b-a)}}
}
const WORKER_CODE:usize=4;const WORKER_DATA:usize=WORKER_CODE+crate::native_elf::WORKER_CODE_PAGES;const WORKER_STACK:usize=WORKER_DATA+crate::native_elf::WORKER_DATA_PAGES;const WORKER_CHILD_STACK:usize=WORKER_STACK+crate::native_elf::WORKER_STACK_PAGES;
const WORKER_CHILD_STACK_PAGES:usize=16;
const WORKER_CHILD_VPAGE:usize=482; // virtual pages 481 and 498 remain guards
const WORKER_TLS_PHYS:usize=WORKER_CHILD_STACK+WORKER_CHILD_STACK_PAGES;
// TLS pages are RW/NX with unmapped neighbors. Threads share the process
// address space; these are thread-specific storage, not a security boundary.
const WORKER_TLS_VPAGE:usize=500;
const WORKER_PAGES:usize=WORKER_TLS_PHYS+WORKER_THREADS;
fn worker_tls_vpage(slot:usize)->usize{WORKER_TLS_VPAGE+2*slot}
fn worker_tls_base(slot:usize)->u64{BASE+(worker_tls_vpage(slot)*PAGE)as u64}
const ELF_PAGES:usize=68;const ELF_DATA:usize=20;const ELF_STACK:usize=36;const ELF_HEAP:usize=52;
// Separate, opt-in native arena. Legacy ELF address layout and syscalls 10/11
// are untouched. Four private page tables permit at most 8 MiB of RW/NX pages.
// No host pointers or kernel mappings are returned to CPL3.
const ARENA_BASE:u64=BASE+0x200000;
const ARENA_MAX_PAGES:usize=2048;
const WORKER_MESSAGE_CAP:usize=1024*1024;
// Three independent anonymous mapping slots, each separated by an unmapped PDE.
// PD 1..4 remains the legacy IPC arena; PD 5 is its guard.
const LEGACY_REGION_SLOTS:usize=3;
const REGION_SLOTS:usize=8;
const REGION_FIRST_PD:usize=6;
const REGION_PD_STRIDE:usize=5;
const REGION_CAP_BYTES:usize=24*1024*1024;
const QUICKJS_HIGH_CAP_BYTES:usize=74*1024*1024;
// Dedicated stack PDE, beyond all IPC/allocator regions and their guards.
const QUICKJS_STACK_PD:usize=48;
const QUICKJS_STACK_PAGES:usize=256;
const QUICKJS_STACK_TOP:u64=BASE+(QUICKJS_STACK_PD as u64)*0x200000+(QUICKJS_STACK_PAGES*PAGE)as u64;
fn region_pd(slot:usize)->usize{REGION_FIRST_PD+slot*REGION_PD_STRIDE}
fn region_base(slot:usize)->u64{BASE+(region_pd(slot) as u64)*0x200000}
struct Arena{p:*mut u8,pages:usize,tables:usize}
impl Arena{
    fn new(n:usize)->Option<Self>{
        if !(1..=ARENA_MAX_PAGES).contains(&n){return None;}
        let tables=n.div_ceil(512);let pages=n.checked_add(tables)?;
        let layout=Layout::from_size_align(pages.checked_mul(PAGE)?,PAGE).ok()?;
        // Leave the existing desktop/kernel allocation headroom on low-memory VMs.
        if layout.size()>crate::heap::capacity()/4{return None;}
        let p=unsafe{alloc_zeroed(layout)};if p.is_null(){return None;}
        let a=Self{p,pages,tables};
        if (p as u64).checked_add(layout.size()as u64)?>0x1_0000_0000||!(0..pages).all(|i|cpu::writable_identity(a.addr(i))){return None;}
        unsafe{for i in 0..n{
            let pt=a.p.add((i/512)*PAGE).cast::<u64>();
            pt.add(i%512).write(a.addr(tables+i)|7|NX);
        }}
        Some(a)
    }
    fn addr(&self,n:usize)->u64{self.p as u64+(n*PAGE)as u64}
    fn transfer_range(&self,off:u64,len:u64)->Option<(usize,usize)>{
        let off=usize::try_from(off).ok()?;let len=usize::try_from(len).ok()?;
        if len==0||len>WORKER_MESSAGE_CAP||off.checked_add(len)?>(self.pages-self.tables)*PAGE{return None;}
        Some((self.tables*PAGE+off,len))
    }
    fn read_message(&self,off:u64,len:u64)->Option<&[u8]>{let(start,n)=self.transfer_range(off,len)?;Some(unsafe{core::slice::from_raw_parts(self.p.add(start),n)})}
    fn write_message(&mut self,off:u64,data:&[u8])->bool{let Some((start,n))=self.transfer_range(off,data.len()as u64)else{return false;};unsafe{ptr::copy_nonoverlapping(data.as_ptr(),self.p.add(start),n);}true}
}
impl Drop for Arena{fn drop(&mut self){unsafe{ptr::write_bytes(self.p,0,self.pages*PAGE);dealloc(self.p,Layout::from_size_align_unchecked(self.pages*PAGE,PAGE));}}}
struct Space{p:*mut u8,pages:usize,data_page:usize,heap_pages:usize,arena:Option<Arena>,regions:[Option<Arena>;REGION_SLOTS],quickjs_stack:Option<Arena>}
impl Space{
    // A private page root for the Windows ABI fixture. Preserve the normal
    // scheduler's guarded stacks; map PE headers/sections at their own RVAs.
    fn scheduled(image:&crate::win_loader::Image)->Option<Self>{
        let image_pages=image.pages.len();let pages=4+THREADS+1+image_pages;
        let layout=Layout::from_size_align(pages*PAGE,PAGE).ok()?;
        let p=unsafe{alloc_zeroed(layout)};if p.is_null(){return None;}
        let data_index=image.pages.iter().position(|(r,_,_)|*r==image.data_rva);
        let mut s=Self{p,pages,data_page:4+THREADS+1+data_index.unwrap_or(0),heap_pages:0,arena:None,regions:core::array::from_fn(|_|None),quickjs_stack:None};
        data_index?;
        if s.p as u64+pages as u64*4096>1<<32||!(0..pages).all(|i|cpu::writable_identity(s.addr(i))){return None;}
        unsafe{
            s.table(0).write(s.addr(1)|7);crate::platform::native_low_map(s.table(1));
            s.table(1).add(4).write(s.addr(2)|7);s.table(2).write(s.addr(3)|7);
            for j in 0..THREADS{s.table(3).add(3+j*2).write(s.addr(4+j)|7|NX);}
            let stub=4+THREADS;
            for i in 0..3usize{
                let code=[0xb8,i as u8,1,0,0,0xcd,0x82,0xc3];
                ptr::copy_nonoverlapping(code.as_ptr(),s.p.add(stub*PAGE+i*16),code.len());
            }
            s.table(3).add(((crate::win_loader::STUB-BASE)/4096)as usize).write(s.addr(stub)|5);
            for (i,(rva,access,bytes)) in image.pages.iter().enumerate(){
                let v=((crate::win_loader::BASE-BASE)/4096)as usize+*rva as usize/4096;
                if v>=512||s.table(3).add(v).read()!=0{return None;}
                let phys=4+THREADS+1+i;
                ptr::copy_nonoverlapping(bytes.as_ptr(),s.p.add(phys*PAGE),PAGE);
                let flags=match access{crate::pe64_pages::Access::Read=>5|NX,crate::pe64_pages::Access::ReadWrite=>7|NX,crate::pe64_pages::Access::ReadExecute=>5};
                s.table(3).add(v).write(s.addr(phys)|flags);
            }
        }Some(s)
    }
    fn scheduled_call(&self,j:usize,r:&[u64;20])->Option<crate::compat_families::ScheduledApi>{
        let id=usize::try_from(r[0].checked_sub(256)?).ok()?;
        let api=crate::compat_families::ScheduledApi::from_index(id)?;
        if j>=THREADS||r[15]!=crate::win_loader::STUB+id as u64*16+7||r[16]!=0x23{return None;}
        let low=BASE+(3+j as u64*2)*4096;
        let offset=r[18].checked_sub(low)?;
        if offset>4088{return None;}
        unsafe{
            let ret=ptr::read_unaligned(self.p.add((4+j)*PAGE+offset as usize).cast::<u64>());
            if ret<crate::win_loader::BASE||ret>=BASE+512*4096{return None;}
            let e=self.table(3).add(((ret-BASE)/4096)as usize).read();
            if e&5!=5||e&NX!=0{return None;}
        }
        Some(api)
    }
    fn new(program:Program,quickjs_probe:bool)->Option<Self>{
        let worker=program==Program::BrowserWorker;let image=if worker{Some(crate::native_elf::parse_worker(if quickjs_probe{crate::native_elf::QUICKJS_FIXTURE}else{crate::native_elf::WORKER_FIXTURE})?)}else if program==Program::NativeElf{Some(crate::native_elf::parse(crate::native_elf::FIXTURE)?)}else{None};let code=image.as_ref().map_or_else(||program.code(),|i|i.code);if code.is_empty(){return None;}
        let pages=if worker{WORKER_PAGES}else if image.is_some(){ELF_PAGES}else{PAGES};let layout=Layout::from_size_align(pages*PAGE,PAGE).ok()?;let p=unsafe{alloc_zeroed(layout)};if p.is_null(){return None;}let mut s=Self{p,pages,data_page:if worker{WORKER_DATA}else if image.is_some(){ELF_DATA}else{5},heap_pages:0,arena:None,regions:core::array::from_fn(|_|None),quickjs_stack:None};
        if p as usize>=0x1_0000_0000-pages*PAGE||!(0..pages).all(|i|cpu::writable_identity(s.addr(i))){return None;}
        unsafe{
            // PML4, PDPT, PD, PT, read-only code, writable NX data,
            // private stack page for each of four simple-program threads. Missing guard pages.
            s.table(0).write(s.addr(1)|7);
            crate::platform::native_low_map(s.table(1));
            s.table(1).add(4).write(s.addr(2)|7);
            s.table(2).write(s.addr(3)|7);
            if worker{
                let i=image?;
                for n in 0..i.code_mem.div_ceil(PAGE){s.table(3).add(n).write(s.addr(WORKER_CODE+n)|5);}
                for n in 0..i.data_mem.div_ceil(PAGE){s.table(3).add(384+n).write(s.addr(WORKER_DATA+n)|7|NX);}
                // Guard page 448 is unmapped; 449..480 form a 128 KiB stack.
                if quickjs_probe{
                    // Dedicated guarded 1 MiB RW/NX stack, not a guest mapping syscall.
                    if region_pd(REGION_SLOTS-1)+4>=QUICKJS_STACK_PD-1{return None;}
                    let stack=Arena::new(QUICKJS_STACK_PAGES)?;
                    if stack.tables!=1||s.table(2).add(QUICKJS_STACK_PD-1).read()!=0||s.table(2).add(QUICKJS_STACK_PD+1).read()!=0{return None;}
                    s.table(2).add(QUICKJS_STACK_PD).write(stack.addr(0)|7);
                    s.quickjs_stack=Some(stack);
                }else{for n in 0..crate::native_elf::WORKER_STACK_PAGES{s.table(3).add(449+n).write(s.addr(WORKER_STACK+n)|7|NX);}}
                ptr::copy_nonoverlapping(code.as_ptr(),s.p.add(WORKER_CODE*PAGE),code.len());
                ptr::copy_nonoverlapping(i.data.as_ptr(),s.p.add(WORKER_DATA*PAGE),i.data.len());
                s.worker_tls(0,true);
            }else if let Some(i)=image{
                for n in 0..i.code_mem.div_ceil(PAGE){s.table(3).add(n).write(s.addr(4+n)|5);}
                for n in 0..i.data_mem.div_ceil(PAGE){s.table(3).add(16+n).write(s.addr(ELF_DATA+n)|7|NX);}
                // Virtual page 32 is a guard; pages 33..48 form a 64 KiB stack.
                for n in 0..16{s.table(3).add(33+n).write(s.addr(ELF_STACK+n)|7|NX);}
                ptr::copy_nonoverlapping(code.as_ptr(),s.p.add(4*PAGE),code.len());
                ptr::copy_nonoverlapping(i.data.as_ptr(),s.p.add(ELF_DATA*PAGE),i.data.len());
            }else{
                s.table(3).write(s.addr(4)|5);
                s.table(3).add(1).write(s.addr(5)|7|NX);
                for slot in 0..THREADS{s.table(3).add(3+slot*2).write(s.addr(6+slot)|7|NX);}
                ptr::copy_nonoverlapping(code.as_ptr(),s.p.add(4*PAGE),code.len());
            }
        }Some(s)
    }
    fn addr(&self,n:usize)->u64{self.p as u64+(n*PAGE)as u64}
    unsafe fn table(&self,n:usize)->*mut u64{self.p.add(n*PAGE).cast()}
    fn data(&self)->&[u8]{unsafe{core::slice::from_raw_parts(self.p.add(self.data_page*PAGE),PAGE)}}
    fn data_mut(&mut self)->&mut[u8]{unsafe{core::slice::from_raw_parts_mut(self.p.add(self.data_page*PAGE),PAGE)}}
    fn map_heap(&mut self,n:u64)->u64{if self.pages!=ELF_PAGES||self.heap_pages!=0||!(1..=16).contains(&n){return ERR;}let n=n as usize;unsafe{ptr::write_bytes(self.p.add(ELF_HEAP*PAGE),0,n*PAGE);for k in 0..n{self.table(3).add(64+k).write(self.addr(ELF_HEAP+k)|7|NX);}}self.heap_pages=n;crate::native_elf::HEAP}
    fn worker_tls(&mut self,slot:usize,map:bool){
        if self.pages!=WORKER_PAGES||slot>=WORKER_THREADS{return;}
        unsafe{
            let pte=self.table(3).add(worker_tls_vpage(slot));
            pte.write(0);
            let phys=self.p.add((WORKER_TLS_PHYS+slot)*PAGE);
            ptr::write_bytes(phys,0,PAGE);
            if map{
                // Offset zero is a self pointer; offset 8 stores the C errno.
                phys.cast::<u64>().write(worker_tls_base(slot));
                pte.write(self.addr(WORKER_TLS_PHYS+slot)|7|NX);
            }
        }
    }
    // Stack mapped only while the trusted secondary thread exists.
    fn worker_child_stack(&mut self,map:bool){
        if self.pages!=WORKER_PAGES{return;}
        unsafe{
            for k in 0..WORKER_CHILD_STACK_PAGES{
                let pte=self.table(3).add(WORKER_CHILD_VPAGE+k);
                if !map{pte.write(0);}
            }
            ptr::write_bytes(self.p.add(WORKER_CHILD_STACK*PAGE),0,WORKER_CHILD_STACK_PAGES*PAGE);
            if map{for k in 0..WORKER_CHILD_STACK_PAGES{
                self.table(3).add(WORKER_CHILD_VPAGE+k).write(self.addr(WORKER_CHILD_STACK+k)|7|NX);
            }}
        }
    }
    fn anonymous_bytes(&self)->usize{
        (self.arena.as_ref().map_or(0,|a|a.pages)+self.regions.iter().flatten().map(|a|a.pages).sum::<usize>())*PAGE
    }
    fn region_limit(&self)->usize{if self.quickjs_stack.is_some()&&crate::heap::capacity()>=192*1024*1024{REGION_SLOTS}else{LEGACY_REGION_SLOTS}}
    fn can_map(&self,n:usize)->bool{
        if !(1..=ARENA_MAX_PAGES).contains(&n){return false;}
        let bytes=(n+n.div_ceil(512))*PAGE;
        let high=self.quickjs_stack.is_some()&&crate::heap::capacity()>=512*1024*1024;
        let medium=self.quickjs_stack.is_some()&&crate::heap::capacity()>=192*1024*1024;
        let cap=if high{QUICKJS_HIGH_CAP_BYTES}else if medium{40*1024*1024}else{REGION_CAP_BYTES};
        self.anonymous_bytes().checked_add(bytes).is_some_and(|total|total<=cap&&total<=crate::heap::capacity()/4)
    }
    fn map_region(&mut self,n:u64)->u64{
        if self.pages!=WORKER_PAGES{return ERR;}
        let Ok(n)=usize::try_from(n)else{return ERR;};
        if !self.can_map(n){return ERR;}
        let Some(slot)=self.regions[..self.region_limit()].iter().position(|a|a.is_none())else{return ERR;};
        let Some(a)=Arena::new(n)else{return ERR;};
        unsafe{for k in 0..a.tables{self.table(2).add(region_pd(slot)+k).write(a.addr(k)|7);}}
        self.regions[slot]=Some(a);region_base(slot)
    }
    fn unmap_region(&mut self,addr:u64)->u64{
        if self.pages!=WORKER_PAGES{return ERR;}
        let Some(slot)=(0..self.region_limit()).find(|&slot|region_base(slot)==addr)else{return ERR;};
        let Some(a)=self.regions[slot].take()else{return ERR;};
        // Kernel CR3 is active; clear mappings before scrubbing/freeing pages.
        unsafe{for k in 0..a.tables{self.table(2).add(region_pd(slot)+k).write(0);}}
        drop(a);0
    }
    fn map_arena(&mut self,n:u64)->u64{
        if !matches!(self.pages,ELF_PAGES|WORKER_PAGES)||self.arena.is_some(){return ERR;}
        let Ok(n)=usize::try_from(n)else{return ERR;};
        if !self.can_map(n){return ERR;}
        let Some(a)=Arena::new(n)else{return ERR;};
        // The old heap and stack remain in PD entry zero; arena starts at entry one.
        unsafe{for k in 0..a.tables{self.table(2).add(1+k).write(a.addr(k)|7);}}
        self.arena=Some(a);ARENA_BASE
    }
    fn unmap_arena(&mut self,addr:u64)->u64{
        if addr!=ARENA_BASE{return ERR;}
        let Some(a)=self.arena.take()else{return ERR;};
        // Scheduler has already restored the kernel CR3 on syscall return.
        // Remove all PDEs before zeroing/freeing; next user entry reloads CR3.
        unsafe{for k in 0..a.tables{self.table(2).add(1+k).write(0);}}
        drop(a);0
    }
    fn release_quickjs_stack(&mut self){if let Some(stack)=self.quickjs_stack.take(){unsafe{self.table(2).add(QUICKJS_STACK_PD).write(0);}drop(stack);}}
    fn unmap_heap(&mut self,addr:u64)->u64{if self.heap_pages==0||addr!=crate::native_elf::HEAP{return ERR;}unsafe{for k in 0..self.heap_pages{self.table(3).add(64+k).write(0);}ptr::write_bytes(self.p.add(ELF_HEAP*PAGE),0,self.heap_pages*PAGE);}self.heap_pages=0;0}
}
impl Drop for Space{fn drop(&mut self){unsafe{ptr::write_bytes(self.p,0,self.pages*PAGE);dealloc(self.p,Layout::from_size_align_unchecked(self.pages*PAGE,PAGE));}}}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum State{Ready,Sleeping,Suspended,Exited,Faulted}
#[derive(Clone,Copy)]struct Thread{frame:Frame,fx:Fx,state:State,prior:State,due:u64,mail_wait:bool,ticks:u64,slices:u64,preemptions:u64,code:u64}
impl Thread{fn new(slot:usize,arg:u64)->Self{Self{frame:Frame::new(BASE,BASE+(4+slot as u64*2)*4096-16,arg),fx:Fx::fresh(),state:State::Ready,prior:State::Ready,due:0,mail_wait:false,ticks:0,slices:0,preemptions:0,code:0}}}
struct Process{pid:u32,scheduled_token:Option<crate::win_token::Token>,scheduled_calls:u64,program:Program,quickjs_probe:bool,quickjs_live:bool,space:Space,threads:[Option<Thread>;THREADS],mail:Vec<(u32,u64)>,file:Vec<u8>,worker_request:Option<Vec<u8>>,worker_reply:Option<Vec<u8>>,worker_received:bool,allocator_owner:Option<usize>,allocator_poisoned:bool}
#[derive(Clone,Copy)]pub struct Info{pub pid:u32,pub name:&'static str,pub threads:usize,pub state:State,pub ticks:u64,pub slices:u64,pub preemptions:u64,pub value:u64,pub code:u64,pub bytes:usize}
pub struct Runtime{slots:Vec<Option<Process>>,next:u32,cursor:usize,thread_limit:usize,pub switches:u64,pub cpu_ticks:u64,pub faults:u64,pub exits:u64,pub ipc_wakes:u64}
impl Runtime{
    pub fn new()->Self{Self::with_limits(PRIVATE_LIMIT,WORKER_THREADS)}
    pub fn desktop()->Self{Self::with_limits(LIMIT,THREADS)}
    fn with_limits(limit:usize,thread_limit:usize)->Self{Self{slots:(0..limit).map(|_|None).collect(),next:100,cursor:0,thread_limit,switches:0,cpu_ticks:0,faults:0,exits:0,ipc_wakes:0}}
    pub fn capacity(&self)->usize{self.slots.len()}
    pub fn reap_completed(&mut self)->usize{
        // Only desktop callers invoke this; never discard private worker replies.
        let mut count=0;
        for i in 0..self.slots.len(){
            if self.slots[i].as_ref().is_some_and(|p|p.program!=Program::BrowserWorker&&p.threads.iter().flatten().all(|t|matches!(t.state,State::Exited|State::Faulted))){
                let pid=self.slots[i].as_ref().unwrap().pid;if self.terminate(pid){count+=1;}
            }
        }count
    }
    pub fn run_turn(&mut self)->usize{
        let start=platform::ticks();let mut n=0;
        while n<64&&platform::ticks()==start{if !self.run_one(){break;}n+=1;}n
    }
    pub fn spawn(&mut self,program:Program,arg:u64,file:&[u8])->Option<u32>{
        self.spawn_inner(program,arg,file,false)
    }
    // Private boot qualification only, never arbitrary user-selected ELF.
    fn spawn_inner(&mut self,program:Program,arg:u64,file:&[u8],quickjs_probe:bool)->Option<u32>{
        if quickjs_probe&&program!=Program::BrowserWorker{return None;}
        if !supported()||file.len()>PAGE||(!file.is_empty()&&program!=Program::File){return None;}
        let slot=self.slots.iter().position(|p|p.is_none())?;let pid=self.next;self.next=self.next.checked_add(1)?;
        let space=Space::new(program,quickjs_probe)?;let mut initial=Thread::new(0,arg);if program==Program::NativeElf{initial.frame.r[15]=crate::native_elf::parse(crate::native_elf::FIXTURE)?.entry;initial.frame.r[18]=crate::native_elf::STACK_TOP-8;}else if program==Program::BrowserWorker{initial.frame.r[15]=crate::native_elf::parse_worker(if quickjs_probe{crate::native_elf::QUICKJS_FIXTURE}else{crate::native_elf::WORKER_FIXTURE})?.entry;initial.frame.r[18]=if quickjs_probe{QUICKJS_STACK_TOP-8}else{crate::native_elf::WORKER_STACK_TOP-8};}let mut payload=Vec::new();payload.try_reserve_exact(file.len()).ok()?;payload.extend_from_slice(file);
        let mut mail=Vec::new();mail.try_reserve_exact(8).ok()?;
        self.slots[slot]=Some(Process{pid,scheduled_token:None,scheduled_calls:0,program,quickjs_probe,quickjs_live:false,space,threads:[Some(initial),None,None,None],mail,file:payload,worker_request:None,worker_reply:None,worker_received:false,allocator_owner:None,allocator_poisoned:false});Some(pid)
    }
    // Private test admission only: the image is an independently built PE64
    // executable, not a native ELF or a synthetic replacement program.
    fn spawn_scheduled(&mut self,token:crate::win_token::Token)->Option<u32>{
        if !supported(){return None;}
        let image=crate::win_loader::prepare(crate::win_loader::FIXTURE).ok()?;
        let space=Space::scheduled(&image)?;
        let slot=self.slots.iter().position(|p|p.is_none())?;let pid=self.next;self.next=self.next.checked_add(1)?;
        let mut threads=[None;THREADS];
        for j in 0..2{
            let mut t=Thread::new(j,0);
            t.frame=Frame::new(crate::win_loader::BASE+image.plan.entry as u64,BASE+(4+j as u64*2)*4096-40,0);
            threads[j]=Some(t);
        }
        self.slots[slot]=Some(Process{pid,scheduled_token:Some(token),scheduled_calls:0,program:Program::Counter,quickjs_probe:false,quickjs_live:false,space,threads,mail:Vec::new(),file:Vec::new(),worker_request:None,worker_reply:None,worker_received:false,allocator_owner:None,allocator_poisoned:false});Some(pid)
    }
    fn scheduled_terminate(&mut self,caller:u32,target:u32)->bool{
        let Some(a)=self.index(caller).and_then(|i|self.slots[i].as_ref()).and_then(|p|p.scheduled_token)else{return false;};
        let Some(b)=self.index(target).and_then(|i|self.slots[i].as_ref()).and_then(|p|p.scheduled_token)else{return false;};
        if !a.permits(b,crate::win_token::TERMINATE){return false;}
        self.terminate(target)
    }
    fn scheduled_syscall(&mut self,i:usize,j:usize){
        use crate::{compat_families::ScheduledApi,win_token};
        let p=self.slots[i].as_mut().unwrap();
        let r=p.threads[j].unwrap().frame.r;
        let token=p.scheduled_token.unwrap();
        let api=p.space.scheduled_call(j,&r);
        let t=p.threads[j].as_mut().unwrap();
        let Some(api)=api else{t.state=State::Faulted;t.code=ERR;self.faults+=1;return;};
        let right=match api{ScheduledApi::ThreadId=>win_token::QUERY,ScheduledApi::Sleep=>win_token::WAIT,ScheduledApi::ExitThread=>win_token::TERMINATE};
        if !token.permits(token,right){t.state=State::Faulted;t.code=ERR;self.faults+=1;return;}
        p.scheduled_calls+=1;
        match api{
            ScheduledApi::ThreadId=>{t.frame.r[0]=p.pid as u64*16+j as u64+1;},
            ScheduledApi::Sleep=>{
                let ms=r[2]as u32;
                if ms>60000{t.state=State::Faulted;t.code=ERR;self.faults+=1;return;}
                t.frame.r[0]=0;
                if ms!=0{t.due=platform::ticks().saturating_add((ms as u64).div_ceil(10));t.state=State::Sleeping;}
            },
            ScheduledApi::ExitThread=>{t.state=State::Exited;t.code=r[2]as u32 as u64;self.exits+=1;}
        }
    }
    // Dedicated browser realm: same trusted ELF and narrow worker broker.
    pub(crate) fn spawn_quickjs_session(&mut self,limit:usize)->Option<u32>{
        const M:usize=1024*1024;
        let cap=crate::heap::capacity();let max=if cap>=512*M{48*M}else if cap>=256*M{16*M}else if cap>=192*M{12*M}else if cap>=128*M{8*M}else{4*M};
        if !matches!(limit,4194304|8388608|12582912|16777216|25165824|50331648)||limit>max{return None;}
        let pid=self.spawn_inner(Program::BrowserWorker,0,&[],true)?;
        let i=self.index(pid)?;let p=self.slots[i].as_mut()?;
        p.quickjs_live=true;p.threads[0].as_mut()?.frame.r[5]=limit as u64;
        Some(pid)
    }
    // Kernel-side broker: one request/reply transaction at a time. No raw user
    // pointers, cross-process memory handles, ambient sockets or filesystem authority.
    // Trusted local performance probe: fixed compiled-in source only.
    // Measure fresh worker creation, isolated execution and validated IPC.
    pub fn benchmark_js(&mut self,mut cancel:impl FnMut()->bool)->Result<u64,&'static str>{
        let source=include_bytes!("../fixtures/js-perf-loop.js");
        let mut req=Vec::new();
        req.try_reserve_exact(20+source.len()).map_err(|_|"Benchmark allocation failed")?;
        req.extend_from_slice(b"H5JS");req.extend_from_slice(&[1,2,0,0]);
        req.extend_from_slice(&150u32.to_le_bytes());req.extend_from_slice(&50_000u32.to_le_bytes());
        req.extend_from_slice(&(source.len()as u32).to_le_bytes());req.extend_from_slice(source);
        let start=platform::ticks();
        let pid=self.spawn(Program::BrowserWorker,0,&[]).ok_or("Native worker unavailable")?;
        let result=(||{
            if !self.worker_send(pid,&req){return Err("Native benchmark IPC failed");}
            for _ in 0..512{
                if cancel(){return Err("Benchmark cancelled");}
                if platform::ticks().saturating_sub(start)>=300{return Err("Native benchmark deadline");}
                if !self.run_one(){platform::wait_tick();}
                let Some(info)=self.info().into_iter().find(|v|v.pid==pid)else{return Err("Native worker lost");};
                if info.state==State::Faulted{return Err("Native worker fault");}
                if info.state==State::Exited{
                    if info.code!=77{return Err("Native benchmark failed");}
                    let reply=self.worker_take(pid).ok_or("Native benchmark missing reply")?;
                    let mut expected=[0u8;24];expected[..4].copy_from_slice(b"H5JR");
                    expected[4]=1;expected[5]=2;expected[8..12].copy_from_slice(&150u32.to_le_bytes());
                    expected[12..16].copy_from_slice(&8u32.to_le_bytes());
                    expected[16..24].copy_from_slice(&499500.0f64.to_bits().to_le_bytes());
                    if reply.as_slice()!=expected.as_slice(){return Err("Native benchmark result mismatch");}
                    return Ok(platform::ticks().saturating_sub(start));
                }
            }
            Err("Native benchmark dispatch limit")
        })();
        if !self.terminate(pid){return Err("Native benchmark cleanup failed");}
        result
    }
    pub fn worker_send(&mut self,pid:u32,data:&[u8])->bool{
        if data.is_empty()||data.len()>WORKER_MESSAGE_CAP{return false;}
        let Some(i)=self.index(pid)else{return false;};let p=self.slots[i].as_mut().unwrap();
        if p.program!=Program::BrowserWorker||(p.quickjs_probe&&!p.quickjs_live)||p.worker_request.is_some()||p.worker_reply.is_some()||p.worker_received||!p.threads[0].is_some_and(|t|matches!(t.state,State::Ready|State::Sleeping)){return false;}
        let mut request=Vec::new();if request.try_reserve_exact(data.len()).is_err(){return false;}request.extend_from_slice(data);p.worker_request=Some(request);true
    }
    pub fn worker_take(&mut self,pid:u32)->Option<Vec<u8>>{
        let i=self.index(pid)?;let p=self.slots[i].as_mut()?;
        if p.program!=Program::BrowserWorker||(p.quickjs_probe&&!p.quickjs_live){return None;}let reply=p.worker_reply.take()?;p.worker_received=false;Some(reply)
    }
    fn index(&self,pid:u32)->Option<usize>{self.slots.iter().position(|p|p.as_ref().is_some_and(|p|p.pid==pid))}
    pub fn thread(&mut self,pid:u32)->bool{let Some(i)=self.index(pid)else{return false;};let p=self.slots[i].as_mut().unwrap();if p.program!=Program::Counter||!p.threads[0].is_some_and(|t|matches!(t.state,State::Ready|State::Sleeping)){return false;}let Some(slot)=(1..self.thread_limit).find(|&n|p.threads[n].is_none())else{return false;};p.threads[slot]=Some(Thread::new(slot,0));true}
    pub fn suspend(&mut self,pid:u32)->bool{let Some(i)=self.index(pid)else{return false;};let mut ok=false;for t in self.slots[i].as_mut().unwrap().threads.iter_mut().flatten(){if matches!(t.state,State::Ready|State::Sleeping){t.prior=t.state;t.state=State::Suspended;ok=true;}}ok}
    pub fn resume(&mut self,pid:u32)->bool{let Some(i)=self.index(pid)else{return false;};let mut ok=false;for t in self.slots[i].as_mut().unwrap().threads.iter_mut().flatten(){if t.state==State::Suspended{t.state=t.prior;ok=true;}}ok}
    pub fn terminate(&mut self,pid:u32)->bool{let Some(i)=self.index(pid)else{return false;};self.slots[i]=None;for p in self.slots.iter_mut().flatten(){p.mail.retain(|(from,_)|*from!=pid);}true}
    pub fn clear(&mut self){for slot in &mut self.slots{*slot=None;}}
    pub fn info(&self)->Vec<Info>{self.slots.iter().flatten().map(|p|{let t=p.threads[0].unwrap();let state=if p.threads.iter().flatten().any(|t|t.state==State::Ready){State::Ready}else if p.threads.iter().flatten().any(|t|t.state==State::Sleeping){State::Sleeping}else if p.threads.iter().flatten().any(|t|t.state==State::Suspended){State::Suspended}else if p.threads.iter().flatten().any(|t|t.state==State::Faulted){State::Faulted}else{State::Exited};Info{pid:p.pid,name:p.program.name(),threads:p.threads.iter().flatten().count(),state,ticks:p.threads.iter().flatten().map(|t|t.ticks).sum(),slices:p.threads.iter().flatten().map(|t|t.slices).sum(),preemptions:p.threads.iter().flatten().map(|t|t.preemptions).sum(),value:u64::from_le_bytes(p.space.data()[..8].try_into().unwrap()),code:t.code,bytes:p.space.pages*PAGE+p.space.anonymous_bytes()+p.file.capacity()+p.worker_request.as_ref().map_or(0,|b|b.capacity())+p.worker_reply.as_ref().map_or(0,|b|b.capacity())}}).collect()}
    pub fn run_one(&mut self)->bool{
        let now=platform::ticks();
        for p in self.slots.iter_mut().flatten(){
            for t in p.threads.iter_mut().flatten(){
                if t.state!=State::Sleeping{continue;}
                if t.mail_wait{
                    // A timed receive wakes only on delivery or deadline, and
                    // preserves mailbox order. Suspended threads stay suspended.
                    if !p.mail.is_empty(){
                        let (from,value)=p.mail.remove(0);t.frame.r[0]=value;t.frame.r[3]=from as u64;
                        t.mail_wait=false;t.state=State::Ready;self.ipc_wakes=self.ipc_wakes.saturating_add(1);
                    }else if now>=t.due{t.frame.r[0]=ERR;t.mail_wait=false;t.state=State::Ready;}
                }else if now>=t.due{t.state=State::Ready;}
            }
        }
        let mut choice=None;for _ in 0..self.slots.len()*THREADS{let n=self.cursor;self.cursor=(n+1)%(self.slots.len()*THREADS);let(i,j)=(n/THREADS,n%THREADS);if self.slots[i].as_ref().and_then(|p|p.threads[j]).is_some_and(|t|t.state==State::Ready){choice=Some((i,j));break;}}
        let Some((i,j))=choice else{return false;};
        let before=platform::ticks();let p=self.slots[i].as_mut().unwrap();let t=p.threads[j].as_mut().unwrap();
        // Restore all GPRs, RFLAGS, RIP/RSP and x87/SSE state. User page tables
        // contain only this process, plus the supervisor-only low kernel map.
        let status=unsafe{
            ptr::addr_of_mut!(H5_NATIVE_USER_FS).write(if p.program==Program::BrowserWorker{worker_tls_base(j)}else{0});
            let efer=msr(0xc0000080);set_msr(0xc0000080,efer|1<<11);
            ptr::addr_of_mut!(H5_NATIVE_FRAME).write(t.frame);ptr::addr_of_mut!(H5_NATIVE_FX).write(t.fx);
            ptr::addr_of_mut!(H5_NATIVE_BUDGET).write(SLICE);ptr::addr_of_mut!(H5_NATIVE_STATUS).write(0);
            h5_native_enter(p.space.addr(0));
            t.frame=ptr::addr_of!(H5_NATIVE_FRAME).read();t.fx=ptr::addr_of!(H5_NATIVE_FX).read();
            set_msr(0xc0000080,efer);
            ptr::read_volatile(ptr::addr_of!(H5_NATIVE_STATUS))
        };
        let elapsed=platform::ticks().saturating_sub(before);t.ticks=t.ticks.saturating_add(elapsed);self.cpu_ticks=self.cpu_ticks.saturating_add(elapsed);t.slices+=1;self.switches+=1;
        match status{TIMER=>{t.preemptions+=1;},SYSCALL=>self.syscall(i,j),FAULT=>{self.faults=self.faults.saturating_add(1);t.state=State::Faulted;t.code=ERR;serial::metric("H5K: NATIVE_FAULT_PID=",p.pid as u64);},_=>{t.state=State::Faulted;t.code=ERR;}}
        {
            let p=self.slots[i].as_mut().unwrap();
            if p.threads[j].is_some_and(|t|matches!(t.state,State::Exited|State::Faulted)){
                // A dead owner may have partially updated user allocator metadata.
                // Never silently unlock and allow reuse of that allocator.
                if p.allocator_owner==Some(j)||(j==0&&p.allocator_owner.is_some()){
                    p.allocator_owner=None;p.allocator_poisoned=true;
                }
                if j==0{Self::reap_worker_child(p);if p.program==Program::BrowserWorker{p.space.worker_tls(0,false);p.space.release_quickjs_stack();}}
            }
        }
        true
    }
    // Called with kernel CR3 active, after the user context is saved.
    fn reap_worker_child(p:&mut Process){
        if p.program==Program::BrowserWorker&&p.threads[1].is_some(){
            p.threads[1]=None;p.space.worker_child_stack(false);p.space.worker_tls(1,false);
        }
    }
    fn syscall(&mut self,i:usize,j:usize){
        if self.slots[i].as_ref().is_some_and(|p|p.scheduled_token.is_some()){self.scheduled_syscall(i,j);return;}
        let p=self.slots[i].as_ref().unwrap();let pid=p.pid;let r=p.threads[j].unwrap().frame.r;
        // Boot-only QuickJS has no IPC, thread, filesystem or general process authority.
        if p.quickjs_probe&&!matches!(r[0],1|3|8|17|18|21|22|24)&&!(p.quickjs_live&&matches!(r[0],12|13|14|15|16)){
            self.slots[i].as_mut().unwrap().threads[j].as_mut().unwrap().frame.r[0]=ERR;return;
        }
        // Secondary thread has no IPC/broker, file or process authority.
        // Anonymous mapping is allowed only under its allocator lock.
        if p.program==Program::BrowserWorker&&((j!=0&&!matches!(r[0],1|2|3|6|8|9|17|18|21|22|23))||
            (matches!(r[0],17|18)&&(p.allocator_poisoned||
                ((j!=0||p.threads[1].is_some())&&p.allocator_owner!=Some(j))))){
            self.slots[i].as_mut().unwrap().threads[j].as_mut().unwrap().frame.r[0]=ERR;
            return;
        }
        let mut result=ERR;match r[0]{
            1=>{self.exits=self.exits.saturating_add(1);let t=self.slots[i].as_mut().unwrap().threads[j].as_mut().unwrap();t.state=State::Exited;t.code=r[2];serial::metric("H5K: NATIVE_EXIT_PID=",pid as u64);serial::metric("H5K: NATIVE_EXIT_CODE=",r[2]);return;},
            2=>result=0,
            3=>{let p=self.slots[i].as_mut().unwrap();if p.program==Program::Service{let beat=u64::from_le_bytes(p.space.data()[..8].try_into().unwrap());if beat==2||beat%20==0{serial::metric("H5K: RUNTIME2_SERVICE_HEARTBEAT_PID=",p.pid as u64);}}let t=p.threads[j].as_mut().unwrap();t.due=platform::ticks().saturating_add(r[2].clamp(1,6000));t.state=State::Sleeping;result=0;},
            4=>{if let Ok(to)=u32::try_from(r[2]){if let Some(k)=self.index(to){let dst=self.slots[k].as_mut().unwrap();if dst.mail.len()<8&&dst.threads.iter().flatten().any(|t|matches!(t.state,State::Ready|State::Sleeping|State::Suspended)){dst.mail.push((pid,r[3]));result=0;}}}},
            5=>{let p=self.slots[i].as_mut().unwrap();if !p.mail.is_empty(){let(from,value)=p.mail.remove(0);result=value;p.threads[j].as_mut().unwrap().frame.r[3]=from as u64;}},
            6=>result=pid as u64,
            7=>{let p=self.slots[i].as_mut().unwrap();if r[2]==1&&p.program==Program::File&&r[3]<=PAGE as u64&&r[7]<=PAGE as u64&&r[3]+r[7]<=PAGE as u64{let off=r[3]as usize;let n=(r[7]as usize).min(p.file.len());p.space.data_mut()[off..off+n].copy_from_slice(&p.file[..n]);result=n as u64;}},
            8=>result=platform::ticks(), // monotonic 100 Hz ticks
            9=>result=2, // native ABI version
            10=>result=self.slots[i].as_mut().unwrap().space.map_heap(r[2]),
            11=>result=self.slots[i].as_mut().unwrap().space.unmap_heap(r[2]),
            12=>result=self.slots[i].as_mut().unwrap().space.map_arena(r[2]),
            13=>result=self.slots[i].as_mut().unwrap().space.unmap_arena(r[2]),
            14=>{let p=self.slots[i].as_ref().unwrap();if p.program==Program::BrowserWorker{if let Some(req)=&p.worker_request{result=req.len()as u64;}}},
            15=>{let p=self.slots[i].as_mut().unwrap();if p.program==Program::BrowserWorker&&!p.worker_received{
                if let (Some(req),Some(arena))=(&p.worker_request,&mut p.space.arena){
                    if r[3]==req.len()as u64&&arena.write_message(r[2],req){result=req.len()as u64;p.worker_request=None;p.worker_received=true;}
                }
            }},
            16=>{let p=self.slots[i].as_mut().unwrap();if p.program==Program::BrowserWorker&&p.worker_received&&p.worker_reply.is_none(){
                if let Some(data)=p.space.arena.as_ref().and_then(|a|a.read_message(r[2],r[3])){let mut reply=Vec::new();if reply.try_reserve_exact(data.len()).is_ok(){reply.extend_from_slice(data);result=reply.len()as u64;p.worker_reply=Some(reply);}}
            }},
            17=>result=self.slots[i].as_mut().unwrap().space.map_region(r[2]),
            18=>result=self.slots[i].as_mut().unwrap().space.unmap_region(r[2]),
            19=>{ // trusted worker thread start: RX entry, integer argument in SysV RDI
                let p=self.slots[i].as_mut().unwrap();
                if j==0&&p.program==Program::BrowserWorker&&p.threads[1].is_none(){
                    if let Some(image)=crate::native_elf::parse_worker(crate::native_elf::WORKER_FIXTURE){
                        if r[2]>=BASE&&r[2]-BASE<image.code.len()as u64{
                            p.space.worker_child_stack(true);p.space.worker_tls(1,true);
                            let mut t=Thread::new(1,0);
                            t.frame.r[15]=r[2];
                            t.frame.r[18]=BASE+((WORKER_CHILD_VPAGE+WORKER_CHILD_STACK_PAGES)*PAGE)as u64-8;
                            t.frame.r[5]=r[3];p.threads[1]=Some(t);result=1;
                        }
                    }
                }
            },
            20=>{ // join poll: 0 live, 1 exited, 2 faulted, ERR invalid; RDX exit code
                let p=self.slots[i].as_mut().unwrap();
                if j==0&&p.program==Program::BrowserWorker&&r[2]==1{
                    if let Some(t)=p.threads[1]{
                        match t.state{
                            State::Exited|State::Faulted=>{
                                result=if t.state==State::Exited{1}else{2};
                                p.threads[0].as_mut().unwrap().frame.r[3]=t.code;
                                Self::reap_worker_child(p);
                            },
                            _=>result=0,
                        }
                    }
                }
            },
            21=>{ // allocator try-lock: 1 acquired, 0 contended, ERR recursive/poisoned
                let p=self.slots[i].as_mut().unwrap();
                if p.program==Program::BrowserWorker&&r[2]==0&&!p.allocator_poisoned{
                    match p.allocator_owner{
                        None=>{p.allocator_owner=Some(j);result=1;},
                        Some(owner) if owner!=j=>result=0,
                        _=>{}
                    }
                }
            },
            22=>{ // owner-only unlock
                let p=self.slots[i].as_mut().unwrap();
                if p.program==Program::BrowserWorker&&r[2]==0&&!p.allocator_poisoned&&p.allocator_owner==Some(j){
                    p.allocator_owner=None;result=0;
                }
            },
            23=>{if p.program==Program::BrowserWorker&&r[2]==0{result=worker_tls_base(j);}},
            24=>{ // Read-only UTC epoch seconds, with the existing firmware-clock validity policy.
                if j==0&&p.program==Program::BrowserWorker&&r[2]==0{
                    result=crate::security::now().unwrap_or(ERR);
                }
            },
            25=>{ // bounded mailbox wait, initially granted only to the trusted receiver
                let p=self.slots[i].as_mut().unwrap();
                if p.program==Program::Receive&&j==0&&r[2]>=1&&r[2]<=6000{
                    let t=p.threads[j].as_mut().unwrap();
                    if !p.mail.is_empty(){let (from,value)=p.mail.remove(0);result=value;t.frame.r[3]=from as u64;}
                    else{t.mail_wait=true;t.due=platform::ticks().saturating_add(r[2]);t.state=State::Sleeping;}
                }
            },
            _=>{}
        }
        self.slots[i].as_mut().unwrap().threads[j].as_mut().unwrap().frame.r[0]=result;
    }
}
pub fn logical_cpus()->u32{unsafe{let max=__cpuid(0).eax;if max>=0xb{let b=core::arch::x86_64::__cpuid_count(0xb,1);if b.ebx!=0{return b.ebx&0xffff;}}let b=__cpuid(1);if b.edx&(1<<28)!=0{((b.ebx>>16)&255).max(1)}else{1}}}
fn scheduled_self_test()->bool{
    let test=||->Option<()>{
        use crate::win_token::{Token,QUERY,WAIT};
        let mut r=Runtime::new();
        let a=r.spawn_scheduled(Token::standard(1,1)?)?;
        let b=r.spawn_scheduled(Token::standard(2,1)?)?;
        let c=r.spawn_scheduled(Token::standard(1,1)?.restricted(QUERY|WAIT)?)?;
        if r.scheduled_terminate(a,b)||r.scheduled_terminate(c,a){return None;}
        // Kernel reaping is privileged; the restricted test process never runs.
        if !r.terminate(c){return None;}
        let ia=r.index(a)?;let ib=r.index(b)?;
        if r.slots[ia].as_ref()?.space.addr(0)==r.slots[ib].as_ref()?.space.addr(0){return None;}
        serial::line("H5K: SECURITY2_SCHEDULED_CROSS_PRINCIPAL_DENIAL_OK");
        let deadline=platform::ticks().saturating_add(3000);
        while platform::ticks()<deadline{
            if r.slots.iter().flatten().all(|p|p.threads.iter().flatten().all(|t|matches!(t.state,State::Exited|State::Faulted))){break;}
            if !r.run_one(){platform::wait_tick();}
        }
        for idx in [ia,ib]{
            let p=r.slots[idx].as_ref()?;
            if p.scheduled_calls!=16||u64::from_le_bytes(p.space.data()[..8].try_into().ok()?)!=6||
                p.threads.iter().flatten().any(|t|t.state!=State::Exited||t.code!=73||t.preemptions==0){return None;}
        }
        if r.faults!=0||r.exits!=4{return None;}
        serial::metric("H5K: RUNTIME3_PE64_SCHEDULED_SWITCHES=",r.switches);
        serial::metric("H5K: RUNTIME3_PE64_SCHEDULED_PREEMPTIONS=",r.slots.iter().flatten().flat_map(|p|p.threads.iter().flatten()).map(|t|t.preemptions).sum());
        serial::line("H5K: RUNTIME3_PE64_TWO_PROCESSES_FOUR_THREADS_OK");Some(())
    };test().is_some()
}
pub fn self_test()->bool{
    if !scheduled_self_test(){serial::line("H5K: RUNTIME3_PE64_SCHEDULED_FAILED");return false;}
    serial::metric("H5K: NATIVE_CPU_PRESENTED=",logical_cpus()as u64);serial::metric("H5K: NATIVE_CPU_ACTIVE=",1);
    let test=||->Option<()>{
        // Exercise an expanded desktop runtime separately from the existing
        // browser worker ABI/legacy fixture checks. Real CPL3 dispatches.
        {
            let mut d=Runtime::desktop();let a=d.spawn(Program::Counter,0,&[])?;
            for _ in 1..THREADS{if !d.thread(a){return None;}}
            if d.thread(a){return None;}
            let svc=d.spawn(Program::Service,0,&[])?;
            let fault=d.spawn(Program::Fault,0,&[])?;
            let mut others=Vec::new();
            while d.info().len()<d.capacity(){others.push(d.spawn(Program::Counter,0,&[])?);}
            if d.spawn(Program::Counter,0,&[]).is_some(){return None;}
            for _ in 0..(LIMIT*THREADS*2){d.run_one();if d.info().iter().all(|p|p.slices>0){break;}}
            let infos=d.info();if infos.len()!=LIMIT||infos.iter().any(|p|p.slices==0)||d.faults!=1{return None;}
            let p=d.slots[d.index(a)?].as_ref()?;
            if p.threads.iter().flatten().any(|t|t.preemptions==0){return None;}
            for n in 0..THREADS{unsafe{if p.space.table(3).add(2+n*2).read()!=0||p.space.table(3).add(3+n*2).read()!=p.space.addr(6+n)|7|NX{return None;}}}
            if !d.suspend(a){return None;}
            let before=d.info().into_iter().find(|p|p.pid==a)?.value;
            for _ in 0..LIMIT{d.run_one();}
            if d.info().into_iter().find(|p|p.pid==a)?.value!=before||!d.resume(a){return None;}
            if d.reap_completed()!=1||d.index(fault).is_some(){return None;}
            for id in others{if !d.terminate(id){return None;}}
            if !d.terminate(a){return None;}
            let before=d.info().into_iter().find(|p|p.pid==svc)?.value;
            let deadline=platform::ticks().saturating_add(20);
            while platform::ticks()<deadline{if d.run_turn()==0{platform::wait_tick();}if d.info().into_iter().find(|p|p.pid==svc)?.value>before{break;}}
            if d.info().into_iter().find(|p|p.pid==svc)?.value<=before||d.cpu_ticks==0{return None;}
            d.clear();if !d.info().is_empty()||d.run_turn()!=0{return None;}
            serial::line("H5K: RUNTIME2_PROCESS_THREAD_SERVICE_OK");
            let rx=d.spawn(Program::Receive,0,&[])?;
            if !d.run_one()||d.info().iter().find(|p|p.pid==rx)?.state!=State::Sleeping||d.run_turn()!=0{return None;}
            // Suspended waiter must not consume messages until resumed.
            if !d.suspend(rx){return None;}
            let tx=d.spawn(Program::Send,rx as u64,&[])?;
            for _ in 0..3{d.run_one();}
            if d.info().iter().find(|p|p.pid==rx)?.state!=State::Suspended||d.ipc_wakes!=0||!d.resume(rx){return None;}
            for _ in 0..4{d.run_one();}
            if d.info().iter().find(|p|p.pid==rx)?.code!=0x4835||d.info().iter().find(|p|p.pid==tx)?.state!=State::Exited||d.ipc_wakes!=1||d.reap_completed()!=2{return None;}
            // No sender: timeout, re-enter wait without a busy-spin.
            let rx=d.spawn(Program::Receive,0,&[])?;if !d.run_one(){return None;}
            let i=d.index(rx)?;let due=d.slots[i].as_ref()?.threads[0]?.due;
            while platform::ticks()<due{platform::wait_tick();}
            if !d.run_one()||d.slots[i].as_ref()?.threads[0]?.state!=State::Sleeping||d.slots[i].as_ref()?.threads[0]?.due<=due{return None;}
            d.clear();
            serial::line("H5K: RUNTIME2_MAILBOX_WAIT_OK");
        }
        let mut r=Runtime::new();let a=r.spawn(Program::Counter,0,&[])?;let b=r.spawn(Program::Counter,0,&[])?;
        if !r.thread(a)||r.thread(a){return None;}
        for _ in 0..6{if !r.run_one(){return None;}}
        let ia=r.info().into_iter().find(|v|v.pid==a)?;let ib=r.info().into_iter().find(|v|v.pid==b)?;
        if ia.preemptions<4||ib.preemptions<2||ia.value==0||ib.value==0||ia.threads!=2||ia.ticks<4||ib.ticks<2{return None;}
        let pa=r.index(a)?;let pb=r.index(b)?;
        let sa=r.slots[pa].as_ref()?;let sb=r.slots[pb].as_ref()?;
        if sa.space.addr(0)==sb.space.addr(0)||sa.space.addr(5)==sb.space.addr(5)||sa.threads[0]?.frame.r[11]<=0x12345678||sa.threads[1]?.frame.r[11]<=0x12345678||u64::from_le_bytes(sa.threads[0]?.fx.0[176..184].try_into().ok()?)<0x12345678{return None;}
        if !r.suspend(a){return None;}for _ in 0..2{r.run_one();}
        if r.info().into_iter().find(|v|v.pid==a)?.value!=ia.value||!r.resume(a){return None;}
        if !r.terminate(a)||!r.terminate(b){return None;}
        let fault=r.spawn(Program::Fault,0,&[])?;let exit=r.spawn(Program::Exit,0,&[])?;let rx=r.spawn(Program::Receive,0,&[])?;let tx=r.spawn(Program::Send,rx as u64,&[])?;let file=r.spawn(Program::File,0,b"Hi5FS")?;let sleep=r.spawn(Program::Sleep,0,&[])?;
        for _ in 0..50{if !r.run_one(){platform::wait_tick();}if r.info().iter().all(|v|matches!(v.state,State::Exited|State::Faulted)){break;}}
        let infos=r.info();let find=|id|infos.iter().find(|v|v.pid==id);
        if find(fault)?.state!=State::Faulted||find(exit)?.code!=42||find(rx)?.code!=0x4835||find(tx)?.code!=0||find(file)?.code!=5||find(sleep)?.code!=17{return None;}
        if r.slots[r.index(file)?].as_ref()?.space.data()[..5]!=*b"Hi5FS"{return None;}
        if !crate::native_elf::self_test(){serial::line("H5K: NATIVE_ELF_VALIDATION_FAILED");return None;}
        let elf=r.spawn(Program::NativeElf,0,&[])?;for _ in 0..30{if !r.run_one(){platform::wait_tick();}if r.info().iter().any(|v|v.pid==elf&&matches!(v.state,State::Exited|State::Faulted)){break;}}
        let e=r.info().into_iter().find(|v|v.pid==elf)?;if e.state!=State::Exited||e.code!=73||e.value!=0x4835454c46{serial::metric("H5K: NATIVE_ELF_FAILURE_CODE=",e.code);return None;}
        serial::line("H5K: NATIVE_ELF_MEMORY_OK");
        serial::line("H5K: NATIVE_ELF_ABI_OK");
        // Keep the pinned legacy fixture unchanged. Install a small trusted
        // in-tree assembly probe into a fresh, private RX image before entry.
        let probe=r.spawn(Program::NativeElf,0,&[])?;
        {
            let index=r.index(probe)?;let p=r.slots[index].as_mut()?;
            let a=h5_arena_start as usize;let b=h5_arena_end as usize;
            if b<=a||b-a>PAGE{return None;}
            unsafe{ptr::copy_nonoverlapping(a as *const u8,p.space.p.add(4*PAGE),b-a);}
            p.threads[0].as_mut()?.frame.r[15]=BASE;
            if p.space.map_arena(0)!=ERR||p.space.map_arena((ARENA_MAX_PAGES+1)as u64)!=ERR{return None;}
        }
        for _ in 0..50{if !r.run_one(){platform::wait_tick();}if r.info().iter().any(|v|v.pid==probe&&matches!(v.state,State::Exited|State::Faulted)){break;}}
        let info=r.info().into_iter().find(|v|v.pid==probe)?;
        if info.state!=State::Exited||info.code!=74{return None;}
        if r.slots[r.index(probe)?].as_ref()?.space.arena.is_some(){return None;}
        serial::metric("H5K: NATIVE_ARENA_TEST_BYTES=",513*PAGE as u64);
        serial::line("H5K: NATIVE_ARENA_CPL3_OK");
        if !r.terminate(elf)||!r.terminate(probe)||!crate::native_elf::worker_test(){return None;}
        let worker=r.spawn(Program::BrowserWorker,0,&[])?;
        let request:Vec<u8>=(0..WORKER_MESSAGE_CAP).map(|i|((i^(i>>8))&255)as u8).collect();
        if r.worker_send(elf,&request)||r.worker_send(worker,&[])||!r.worker_send(worker,&request)||r.worker_send(worker,&request)||r.worker_take(worker).is_some(){return None;}
        for _ in 0..1600{if !r.run_one(){platform::wait_tick();}if r.info().iter().any(|v|v.pid==worker&&matches!(v.state,State::Exited|State::Faulted)){break;}}
        let result=r.info().into_iter().find(|v|v.pid==worker)?;if result.state!=State::Exited||result.threads!=1||result.code!=75||result.value!=0x483542524f575345{serial::metric("H5K: BROWSER_WORKER_FAILURE=",result.code);return None;}
        {let p=r.slots[r.index(worker)?].as_ref()?;let s=&p.space;
            if !p.allocator_poisoned||p.allocator_owner.is_some(){return None;}
            if s.arena.is_some()||s.regions.iter().any(|a|a.is_some())||s.anonymous_bytes()!=0{return None;}
            for pd in 1..=region_pd(REGION_SLOTS-1)+4{if unsafe{s.table(2).add(pd).read()}!=0{return None;}}
            for page in WORKER_CHILD_VPAGE-1..=WORKER_CHILD_VPAGE+WORKER_CHILD_STACK_PAGES{if unsafe{s.table(3).add(page).read()}!=0{return None;}}
            if !(0..WORKER_CHILD_STACK_PAGES*PAGE).all(|n|unsafe{s.p.add(WORKER_CHILD_STACK*PAGE+n).read()}==0){return None;}
            for slot in 0..WORKER_THREADS{
                for page in worker_tls_vpage(slot)-1..=worker_tls_vpage(slot)+1{if unsafe{s.table(3).add(page).read()}!=0{return None;}}
                if !(0..PAGE).all(|n|unsafe{s.p.add((WORKER_TLS_PHYS+slot)*PAGE+n).read()}==0){return None;}
            }
        }
        serial::line("H5K: BROWSER_WORKER_MULTI_MAP_OK");
        serial::line("H5K: BROWSER_WORKER_LIBC_OK");
        serial::line("H5K: BROWSER_WORKER_THREAD_JOIN_OK");
        serial::line("H5K: BROWSER_WORKER_ALLOCATOR_LOCK_OK");
        serial::line("H5K: BROWSER_WORKER_TLS_OK");
        let reply=r.worker_take(worker)?;if reply.len()!=request.len()||!reply.iter().zip(&request).all(|(&a,&b)|a==b^0xa5)||r.worker_take(worker).is_some(){return None;}
        if !r.terminate(worker){return None;}
        serial::metric("H5K: BROWSER_WORKER_IPC_BYTES=",reply.len()as u64);serial::line("H5K: BROWSER_WORKER_IPC_OK");
        serial::line("H5K: BROWSER_WORKER_NATIVE_ABI_OK");
        // Execute exact linked QuickJS ELF in two fresh CPL3 address spaces.
        for attempt in 0..2{
            let pid=r.spawn_inner(Program::BrowserWorker,0,&[],true)?;
            {
                let p=r.slots[r.index(pid)?].as_ref()?;let s=&p.space;let stack=s.quickjs_stack.as_ref()?;
                if stack.pages!=QUICKJS_STACK_PAGES+1||stack.tables!=1{return None;}
                unsafe{
                    if s.table(2).add(QUICKJS_STACK_PD-1).read()!=0||s.table(2).add(QUICKJS_STACK_PD+1).read()!=0||
                        s.table(2).add(QUICKJS_STACK_PD).read()!=stack.addr(0)|7||
                        s.table(3).add(449).read()!=0||stack.p.cast::<u64>().add(QUICKJS_STACK_PAGES).read()!=0{return None;}
                    for i in 0..QUICKJS_STACK_PAGES{if stack.p.cast::<u64>().add(i).read()!=(stack.addr(1+i)|7|NX){return None;}}
                }
            }
            if r.worker_send(pid,b"untrusted")||r.worker_take(pid).is_some(){return None;}
            let start=platform::ticks();
            for _ in 0..12000{
                if platform::ticks().saturating_sub(start)>=600{break;}
                if !r.run_one(){platform::wait_tick();}
                if r.info().iter().any(|v|v.pid==pid&&matches!(v.state,State::Exited|State::Faulted)){break;}
            }
            let info=r.info().into_iter().find(|v|v.pid==pid)?;
            let clean={
                let p=r.slots[r.index(pid)?].as_ref()?;
                p.space.arena.is_none()&&p.space.regions.iter().all(|a|a.is_none())&&
                p.space.anonymous_bytes()==0&&p.space.quickjs_stack.is_none()&&p.allocator_owner.is_none()&&!p.allocator_poisoned&&
                unsafe{p.space.table(2).add(QUICKJS_STACK_PD).read()}==0&&
                unsafe{p.space.table(3).add(worker_tls_vpage(0)).read()}==0
            };
            if info.state!=State::Exited||info.code!=0||info.threads!=1||!clean{
                serial::metric("H5K: QUICKJS_GUEST_FAILURE_ATTEMPT=",attempt);
                serial::metric("H5K: QUICKJS_GUEST_FAILURE_CODE=",info.code);
                serial::metric("H5K: QUICKJS_GUEST_CLEAN=",clean as u64);
                r.terminate(pid);return None;
            }
            serial::metric("H5K: QUICKJS_GUEST_TICKS=",platform::ticks().saturating_sub(start));
            if !r.terminate(pid){return None;}
        }
        serial::line("H5K: QUICKJS_GUARDED_STACK_OK");
        serial::line("H5K: QUICKJS_NATIVE_CPL3_OK");
        if !crate::webjs::native_session_test(){return None;}
        serial::line("H5K: QUICKJS_NATIVE_SESSION_OK");
        // Exercise actual versioned H5JS bytes through the existing CPL3
        // request/reply transport. The worker acknowledges framing only.
        // No script interpreter or public content executes across it yet.
        let mut packet=[0u8;24];packet[..4].copy_from_slice(b"H5JS");
        packet[4]=1;packet[5]=1;
        packet[8..12].copy_from_slice(&7u32.to_le_bytes());
        packet[12..16].copy_from_slice(&100u32.to_le_bytes());
        packet[16..20].copy_from_slice(&4u32.to_le_bytes());
        packet[20..].copy_from_slice(b"6*7;");
        let mut bad_version=packet;bad_version[4]=2;
        let mut bad_budget=packet;bad_budget[12..16].copy_from_slice(&50001u32.to_le_bytes());
        let mut bad_utf8=packet;bad_utf8[20]=0xff;
        let mut bad_length=packet;bad_length[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        for (bytes,status) in [(&packet[..],0u8),(&bad_version[..],1),(&bad_budget[..],1),(&bad_utf8[..],1),(&bad_length[..],1),(&packet[..23],1)]{
            let pid=r.spawn(Program::BrowserWorker,0,&[])?;
            if !r.worker_send(pid,bytes)||r.worker_send(pid,bytes)||r.worker_take(pid).is_some(){return None;}
            for _ in 0..100{
                if !r.run_one(){platform::wait_tick();}
                if r.info().iter().any(|v|v.pid==pid&&matches!(v.state,State::Exited|State::Faulted)){break;}
            }
            let info=r.info().into_iter().find(|v|v.pid==pid)?;
            if info.state!=State::Exited||info.code!=77||r.worker_send(pid,bytes){
                serial::metric("H5K: HI5SCRIPT_WORKER_WIRE_FAILURE=",info.code);
                r.terminate(pid);return None;
            }
            let p=r.slots[r.index(pid)?].as_ref()?;
            if p.space.arena.is_some()||p.worker_request.is_some(){return None;}
            let reply=r.worker_take(pid)?;
            let mut expected=[0u8;16];expected[..4].copy_from_slice(b"H5JR");expected[4]=1;expected[5]=status;expected[8..12].copy_from_slice(&7u32.to_le_bytes());
            if reply.as_slice()!=expected.as_slice()||r.worker_take(pid).is_some()||!r.terminate(pid){return None;}
        }
        // Terminating a pending transaction must make its request and reply
        // unreachable, including after the next worker reuses the slot.
        let cancelled=r.spawn(Program::BrowserWorker,0,&[])?;
        if !r.worker_send(cancelled,&packet)||!r.terminate(cancelled)||r.worker_take(cancelled).is_some()||r.worker_send(cancelled,&packet){return None;}
        let fresh=r.spawn(Program::BrowserWorker,0,&[])?;
        if fresh==cancelled||r.worker_take(fresh).is_some()||!r.worker_send(fresh,&packet)||!r.terminate(fresh){return None;}
        serial::line("H5K: HI5SCRIPT_WORKER_WIRE_CPL3_OK");
        // Operation 2 invokes the actual original Rust Hi5Script engine in
        // CPL3, never the kernel evaluator. Each request gets a fresh process.
        let cases:[(&[u8],u32,u8,Option<u64>);6]=[
            (b"6*7;",100,2,Some(42.0f64.to_bits())),
            (b"let n=0; while(n<6){n=n+1;} n*7;",5000,2,Some(42.0f64.to_bits())),
            (b"while(true){}",100,4,None),
            (b"[];",100,3,None),
            (b"1/0;",100,3,None),
            (b"\xff;",100,3,None),
        ];
        for (index,(source,fuel,status,bits)) in cases.iter().enumerate(){
            let id=100+index as u32;
            let mut req=Vec::new();req.try_reserve_exact(20+source.len()).ok()?;
            req.extend_from_slice(b"H5JS");req.extend_from_slice(&[1,2,0,0]);
            req.extend_from_slice(&id.to_le_bytes());req.extend_from_slice(&fuel.to_le_bytes());
            req.extend_from_slice(&(source.len()as u32).to_le_bytes());req.extend_from_slice(source);
            let pid=r.spawn(Program::BrowserWorker,0,&[])?;
            if !r.worker_send(pid,&req){return None;}
            for _ in 0..200{
                if !r.run_one(){platform::wait_tick();}
                if r.info().iter().any(|v|v.pid==pid&&matches!(v.state,State::Exited|State::Faulted)){break;}
            }
            let info=r.info().into_iter().find(|v|v.pid==pid)?;
            if info.state!=State::Exited||info.code!=77{
                serial::metric("H5K: HI5SCRIPT_WORKER_EXEC_FAILURE_CASE=",index as u64);
                serial::metric("H5K: HI5SCRIPT_WORKER_EXEC_FAILURE_CODE=",info.code);
                r.terminate(pid);return None;
            }
            let p=r.slots[r.index(pid)?].as_ref()?;
            if p.space.arena.is_some()||p.space.regions.iter().any(|a|a.is_some())||p.space.anonymous_bytes()!=0{return None;}
            let reply=r.worker_take(pid)?;
            let mut expected=Vec::new();expected.extend_from_slice(b"H5JR");
            expected.extend_from_slice(&[1,*status,0,0]);expected.extend_from_slice(&id.to_le_bytes());
            expected.extend_from_slice(&(if bits.is_some(){8u32}else{0u32}).to_le_bytes());
            if let Some(value)=bits{expected.extend_from_slice(&value.to_le_bytes());}
            if reply!=expected{serial::metric("H5K: HI5SCRIPT_WORKER_EXEC_REPLY_MISMATCH=",index as u64);return None;}
            if r.worker_take(pid).is_some()||!r.terminate(pid){return None;}
        }
        serial::line("H5K: HI5SCRIPT_WORKER_EXEC_CPL3_OK");
        // Measure actual isolated native execution, including fresh worker
        // creation and request/reply. No kernel-side script evaluation.
        let source=include_bytes!("../fixtures/js-perf-loop.js");
        let mut req=Vec::new();req.extend_from_slice(b"H5JS");req.extend_from_slice(&[1,2,0,0]);
        req.extend_from_slice(&150u32.to_le_bytes());req.extend_from_slice(&50_000u32.to_le_bytes());
        req.extend_from_slice(&(source.len()as u32).to_le_bytes());req.extend_from_slice(source);
        let start=platform::ticks();
        let pid=r.spawn(Program::BrowserWorker,0,&[])?;
        if !r.worker_send(pid,&req){return None;}
        for _ in 0..200{
            if !r.run_one(){platform::wait_tick();}
            if r.info().iter().any(|v|v.pid==pid&&matches!(v.state,State::Exited|State::Faulted)){break;}
        }
        let info=r.info().into_iter().find(|v|v.pid==pid)?;
        if info.state!=State::Exited||info.code!=77{return None;}
        let reply=r.worker_take(pid)?;
        let mut expected=Vec::new();expected.extend_from_slice(b"H5JR");
        expected.extend_from_slice(&[1,2,0,0]);expected.extend_from_slice(&150u32.to_le_bytes());
        expected.extend_from_slice(&8u32.to_le_bytes());expected.extend_from_slice(&499500.0f64.to_bits().to_le_bytes());
        if reply!=expected||!r.terminate(pid){return None;}
        serial::metric("H5K: JS_PERF_NATIVE_CPL3_LOOP_TICKS=",platform::ticks().saturating_sub(start));
        serial::line("H5K: JS_PERF_NATIVE_CPL3_LOOP_OK");
        // Operation 3: independently verify exact typed scalar bytes from
        // a fresh CPL3 interpreter, never accept a heap pointer or handle.
        let scalar_cases:[(&[u8],u32,u8,&[u8]);11]=[
            (b"undefined;",500,6,&[0]),
            (b"null;",500,6,&[1]),
            (b"false;",500,6,&[2,0]),
            (b"true;",500,6,&[2,1]),
            (b"42;",500,6,&[3,0,0,0,0,0,0,69,64]),
            (b"'Hello'+'!';",500,6,&[4,72,0,101,0,108,0,108,0,111,0,33,0]),
            (b"'\\u0041\\u03a9';",500,6,&[4,65,0,169,3]),
            (b"'';",500,6,&[4]),
            (b"[];",500,3,&[]),
            (b"1/0;",500,3,&[]),
            (b"while(true){}",100,4,&[]),
        ];
        for (index,(source,fuel,status,payload)) in scalar_cases.iter().enumerate(){
            let id=200+index as u32;
            let mut req=Vec::new();req.try_reserve_exact(20+source.len()).ok()?;
            req.extend_from_slice(b"H5JS");req.extend_from_slice(&[1,3,0,0]);
            req.extend_from_slice(&id.to_le_bytes());req.extend_from_slice(&fuel.to_le_bytes());
            req.extend_from_slice(&(source.len()as u32).to_le_bytes());req.extend_from_slice(source);
            let pid=r.spawn(Program::BrowserWorker,0,&[])?;
            if !r.worker_send(pid,&req){return None;}
            for _ in 0..200{
                if !r.run_one(){platform::wait_tick();}
                if r.info().iter().any(|v|v.pid==pid&&matches!(v.state,State::Exited|State::Faulted)){break;}
            }
            let info=r.info().into_iter().find(|v|v.pid==pid)?;
            if info.state!=State::Exited||info.code!=77{
                serial::metric("H5K: HI5SCRIPT_WORKER_SCALAR_FAILURE_CASE=",index as u64);
                serial::metric("H5K: HI5SCRIPT_WORKER_SCALAR_FAILURE_CODE=",info.code);
                r.terminate(pid);return None;
            }
            let p=r.slots[r.index(pid)?].as_ref()?;
            if p.space.arena.is_some()||p.space.regions.iter().any(|a|a.is_some())||p.space.anonymous_bytes()!=0{return None;}
            let reply=r.worker_take(pid)?;
            let mut expected=Vec::new();expected.extend_from_slice(b"H5JR");
            expected.extend_from_slice(&[1,*status,0,0]);expected.extend_from_slice(&id.to_le_bytes());
            expected.extend_from_slice(&(payload.len()as u32).to_le_bytes());expected.extend_from_slice(payload);
            if reply!=expected{serial::metric("H5K: HI5SCRIPT_WORKER_SCALAR_REPLY_MISMATCH=",index as u64);return None;}
            if r.worker_take(pid).is_some()||!r.terminate(pid){return None;}
        }
        serial::line("H5K: HI5SCRIPT_WORKER_SCALAR_CPL3_OK");
        // Operation 4: independently construct and verify document bytes.
        // Do not use the worker's encoder to derive expected guest results.
        fn dom_bytes(nodes:&[(u8,Option<&str>,Option<&str>,Option<&str>,&str)])->Vec<u8>{
            let mut bytes=Vec::new();bytes.extend_from_slice(&(nodes.len()as u16).to_le_bytes());bytes.extend_from_slice(&[0,0]);
            for &(tag,id,class,title,text) in nodes{
                bytes.extend_from_slice(&[tag,0]);
                for field in [id,class,title,Some(text)]{
                    if let Some(v)=field{
                        bytes.extend_from_slice(&(v.encode_utf16().count()as u16).to_le_bytes());
                        for unit in v.encode_utf16(){bytes.extend_from_slice(&unit.to_le_bytes());}
                    }else{bytes.extend_from_slice(&u16::MAX.to_le_bytes());}
                }
            }
            bytes
        }
        let initial=dom_bytes(&[(1,Some("status"),None,None,"Before"),(5,Some("go"),None,None,"Go")]);
        let updated=dom_bytes(&[(1,Some("status"),None,None,"Ready"),(5,Some("go"),None,None,"Go"),(1,None,Some("message"),Some("title"),"Added")]);
        let clicked=dom_bytes(&[(1,Some("status"),None,None,"Clicked"),(5,Some("go"),None,None,"Go")]);
        let mut bad_tag=initial.clone();bad_tag[4]=99;
        let source=b"let s=document.getElementById('status'); Promise.resolve('Ready').then(v=>{s.textContent=v;}); let p=document.createElement('p'); p.setAttribute('class','message'); p.setAttribute('title','title'); p.textContent='Added'; document.body.appendChild(p);";
        let click_source=b"let s=document.getElementById('status'); document.getElementById('go').addEventListener('click',()=>{s.textContent='Clicked';});";
        let dom_cases:[(&[u8],u32,u16,&[u8],u8,&[u8]);7]=[
            (source,5000,0,&initial,7,&updated),
            (click_source,5000,2,&initial,7,&clicked),
            (click_source,5000,1,&initial,3,&[]),
            (source,5000,0,&bad_tag,3,&[]),
            (source,5000,0,&initial[..initial.len()-1],3,&[]),
            (b"document.getElementById('status').textContent='Partial'; document.createElement('script');",5000,0,&initial,3,&[]),
            (b"while(true){}",100,0,&initial,4,&[]),
        ];
        for (index,(source,fuel,click,snapshot,status,payload)) in dom_cases.iter().enumerate(){
            let id=300+index as u32;
            let mut req=Vec::new();req.try_reserve_exact(22+source.len()+snapshot.len()).ok()?;
            req.extend_from_slice(b"H5JS");req.extend_from_slice(&[1,4,0,0]);
            req.extend_from_slice(&id.to_le_bytes());req.extend_from_slice(&fuel.to_le_bytes());
            req.extend_from_slice(&(source.len()as u32).to_le_bytes());req.extend_from_slice(source);
            req.extend_from_slice(&click.to_le_bytes());req.extend_from_slice(snapshot);
            let pid=r.spawn(Program::BrowserWorker,0,&[])?;
            if !r.worker_send(pid,&req){return None;}
            for _ in 0..200{
                if !r.run_one(){platform::wait_tick();}
                if r.info().iter().any(|v|v.pid==pid&&matches!(v.state,State::Exited|State::Faulted)){break;}
            }
            let info=r.info().into_iter().find(|v|v.pid==pid)?;
            if info.state!=State::Exited||info.code!=77{
                serial::metric("H5K: HI5SCRIPT_WORKER_DOM_FAILURE_CASE=",index as u64);
                serial::metric("H5K: HI5SCRIPT_WORKER_DOM_FAILURE_CODE=",info.code);
                r.terminate(pid);return None;
            }
            let p=r.slots[r.index(pid)?].as_ref()?;
            if p.space.arena.is_some()||p.space.regions.iter().any(|a|a.is_some())||p.space.anonymous_bytes()!=0{return None;}
            let reply=r.worker_take(pid)?;
            let mut expected=Vec::new();expected.extend_from_slice(b"H5JR");
            expected.extend_from_slice(&[1,*status,0,0]);expected.extend_from_slice(&id.to_le_bytes());
            expected.extend_from_slice(&(payload.len()as u32).to_le_bytes());expected.extend_from_slice(payload);
            if reply!=expected{serial::metric("H5K: HI5SCRIPT_WORKER_DOM_REPLY_MISMATCH=",index as u64);return None;}
            if r.worker_take(pid).is_some()||!r.terminate(pid){return None;}
        }
        serial::line("H5K: HI5SCRIPT_WORKER_DOM_CPL3_OK");
        // Operations 5/6: exercise multiple requests in the SAME native
        // address space. Two live sessions must never share lexical state.
        fn session_request(op:u8,id:u32,payload:&[u8])->Vec<u8>{
            let mut req=Vec::new();req.extend_from_slice(b"H5JS");req.extend_from_slice(&[1,op,0,0]);
            req.extend_from_slice(&id.to_le_bytes());req.extend_from_slice(&5000u32.to_le_bytes());
            req.extend_from_slice(&0u32.to_le_bytes());req.extend_from_slice(payload);req
        }
        fn session_exchange(r:&mut Runtime,pid:u32,req:&[u8])->Option<Vec<u8>>{
            if !r.worker_send(pid,req)||r.worker_send(pid,req){return None;}
            for _ in 0..400{
                if let Some(reply)=r.worker_take(pid){
                    if r.worker_take(pid).is_some(){return None;}
                    return Some(reply);
                }
                if r.info().iter().any(|v|v.pid==pid&&matches!(v.state,State::Exited|State::Faulted)){return None;}
                if !r.run_one(){platform::wait_tick();}
            }
            None
        }
        fn session_reply(id:u32,status:u8,payload:&[u8])->Vec<u8>{
            let mut out=Vec::new();out.extend_from_slice(b"H5JR");out.extend_from_slice(&[1,status,0,0]);
            out.extend_from_slice(&id.to_le_bytes());out.extend_from_slice(&(payload.len()as u32).to_le_bytes());out.extend_from_slice(payload);out
        }
        let expected_dom=|text:&str|dom_bytes(&[(1,Some("status"),None,None,text),(5,Some("go"),None,None,"Go"),(1,None,None,None,"Hi5Script added once")]);
        let start=session_request(5,1,&initial);
        let first=r.spawn(Program::BrowserWorker,0,&[])?;
        if session_exchange(&mut r,first,&start)?!=session_reply(1,7,&expected_dom("Ready - 0 clicks")){serial::line("H5K: HI5SCRIPT_WORKER_SESSION_START_FAILED");return None;}
        let second=r.spawn(Program::BrowserWorker,0,&[])?;
        if first==second||session_exchange(&mut r,second,&start)?!=session_reply(1,7,&expected_dom("Ready - 0 clicks")){return None;}
        let first_space=r.slots[r.index(first)?].as_ref()?.space.addr(0);
        let second_space=r.slots[r.index(second)?].as_ref()?.space.addr(0);
        if first_space==second_space{return None;}
        for (index,want) in ["1 click","2 clicks","3 clicks","4 or more clicks"].iter().enumerate(){
            let id=index as u32+2;
            let request=session_request(6,id,&2u16.to_le_bytes());
            if session_exchange(&mut r,first,&request)?!=session_reply(id,7,&expected_dom(want)){
                serial::metric("H5K: HI5SCRIPT_WORKER_SESSION_CLICK_FAILED=",id as u64);return None;
            }
            if index==1{
                let req=session_request(6,2,&2u16.to_le_bytes());
                if session_exchange(&mut r,second,&req)?!=session_reply(2,7,&expected_dom("1 click")){return None;}
            }
            let p=r.slots[r.index(first)?].as_ref()?;
            if p.space.addr(0)!=first_space||p.space.arena.is_none()||p.space.regions.iter().all(|v|v.is_none()){return None;}
        }
        // The last event ID cannot be replayed. Failure discards the realm
        // and sends no document payload, then the process cleans up/exits.
        let stale=session_request(6,5,&2u16.to_le_bytes());
        if session_exchange(&mut r,first,&stale)?!=session_reply(5,3,&[]){return None;}
        for _ in 0..100{
            if r.info().iter().any(|v|v.pid==first&&matches!(v.state,State::Exited|State::Faulted)){break;}
            if !r.run_one(){platform::wait_tick();}
        }
        let info=r.info().into_iter().find(|v|v.pid==first)?;
        if info.state!=State::Exited||info.code!=77{return None;}
        let p=r.slots[r.index(first)?].as_ref()?;
        if p.space.arena.is_some()||p.space.regions.iter().any(|a|a.is_some())||p.space.anonymous_bytes()!=0||!r.terminate(first){return None;}
        // The other session continues after the first is destroyed.
        let req=session_request(6,3,&2u16.to_le_bytes());
        if session_exchange(&mut r,second,&req)?!=session_reply(3,7,&expected_dom("2 clicks"))||!r.terminate(second)||r.worker_take(second).is_some()||r.worker_send(second,&req){return None;}
        // Reload uses a new process and a clean counter.
        let fresh=r.spawn(Program::BrowserWorker,0,&[])?;
        if fresh==first||fresh==second||session_exchange(&mut r,fresh,&start)?!=session_reply(1,7,&expected_dom("Ready - 0 clicks"))||!r.terminate(fresh){return None;}
        serial::line("H5K: HI5SCRIPT_WORKER_SESSION_CPL3_OK");
        serial::line("H5K: NATIVE_PREEMPTION_OK");serial::line("H5K: NATIVE_ADDRESS_SPACE_OK");serial::line("H5K: NATIVE_IPC_OK");serial::line("H5K: NATIVE_FAULT_ISOLATION_OK");serial::line("H5K: NATIVE_FILE_HANDLE_OK");serial::line("H5K: NATIVE_THREAD_LIFECYCLE_OK");Some(())
    };test().is_some()
}

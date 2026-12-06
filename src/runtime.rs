//! Hi5Runtime v1: actual CPL3 CPU contexts, PIT preemption and private page roots.
//! Bundled known programs only. Single BSP. No arbitrary executable loader.
use alloc::{alloc::{alloc_zeroed,dealloc,Layout},vec::Vec};
use core::{arch::{asm,global_asm,x86_64::__cpuid},ptr};
use crate::{platform,cpu,serial};
#[path="hlr_jsc.rs"] mod hlr_jsc;
pub const BASE:u64=0x1_0000_0000;
pub const DATA:u64=BASE+4096;
const NX:u64=1<<63;
const PAGES:usize=8;const PAGE:usize=4096;
pub const LIMIT:usize=8;pub const THREADS:usize=2;
// Only the offline JSC process can use extra scheduler slots. Native worker
// stack/TLS layout and legacy two-thread ABI remain unchanged.
const PROCESS_THREADS:usize=8;
const SLICE:u64=1; // PIT 100 Hz, 10 ms maximum nominal slice
const TIMER:u64=1;const SYSCALL:u64=2;const FAULT:u64=3;const LINUX_SYSCALL:u64=4;const PAGE_FAULT:u64=5;
const ERR:u64=u64::MAX;
#[repr(C,align(16))]#[derive(Clone,Copy)]struct Fx([u8;512]);
impl Fx{fn fresh()->Self{let mut f=Self([0;512]);f.0[..2].copy_from_slice(&0x037fu16.to_le_bytes());f.0[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());f}}
#[derive(Clone,Copy)]#[repr(C)]struct Frame{r:[u64;20]}
impl Frame{
    fn new(ip:u64,sp:u64,arg:u64)->Self{let mut r=[0;20];r[2]=arg;r[15]=ip;r[16]=0x23;r[17]=0x202;r[18]=sp;r[19]=0x1b;Self{r}}
}
#[no_mangle]static mut H5_NATIVE_ACTIVE:u64=0;
#[no_mangle]static mut H5_NATIVE_STATUS:u64=0;
#[no_mangle]static mut H5_NATIVE_PF_ADDR:u64=0;
#[no_mangle]static mut H5_NATIVE_PF_ERROR:u64=0;
#[no_mangle]static mut H5_NATIVE_BUDGET:u64=0;
#[no_mangle]static mut H5_NATIVE_KSP:u64=0;
#[no_mangle]static mut H5_NATIVE_KROOT:u64=0;
#[no_mangle]static mut H5_LINUX_USER_RSP:u64=0;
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
    cmp qword ptr [rip+H5_NATIVE_ACTIVE],1
    jne h5_bad
    cmp qword ptr [rsp+8],0x23
    jne h5_bad
    mov qword ptr [rip+H5_NATIVE_STATUS],2
    jmp h5_native_save
// x86-64 SYSCALL leaves RSP untrusted and puts next RIP/RFLAGS in RCX/R11.
 // FMASK has already cleared interrupts and unsafe flags. Use only supervisor
 // storage until the trusted scheduler stack is installed; never push on user RSP.
.global h5_linux_syscall
h5_linux_syscall:
    mov [rip+H5_LINUX_USER_RSP],rsp
    mov rsp,[rip+H5_NATIVE_KSP]
    cmp qword ptr [rip+H5_NATIVE_ACTIVE],1
    jne h5_bad
    push 0x1b
    push qword ptr [rip+H5_LINUX_USER_RSP]
    push r11
    push 0x23
    push rcx
    mov qword ptr [rip+H5_NATIVE_STATUS],4
    jmp h5_native_save
.global h5_native_page_fault
h5_native_page_fault:
    cmp qword ptr [rsp+16],0x23
    jne h5_bad
    push rax
    mov rax,cr2
    mov [rip+H5_NATIVE_PF_ADDR],rax
    mov rax,[rsp+8]
    mov [rip+H5_NATIVE_PF_ERROR],rax
    pop rax
    add rsp,8
    mov qword ptr [rip+H5_NATIVE_STATUS],5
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
    mov eax,5
    int 0x82
    cmp rax,-1
    jne h5_recv_got
    mov eax,2
    int 0x82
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
extern "efiapi"{fn h5_native_enter(root:u64);fn h5_native_syscall();fn h5_linux_syscall();fn h5_counter_start();fn h5_counter_end();fn h5_fault_start();fn h5_fault_end();fn h5_exit_start();fn h5_exit_end();fn h5_send_start();fn h5_send_end();fn h5_recv_start();fn h5_recv_end();fn h5_file_start();fn h5_file_end();fn h5_sleep_start();fn h5_sleep_end();fn h5_arena_start();fn h5_arena_end();}
pub unsafe fn install_gate(){platform::gate(130,h5_native_syscall as usize,0xee);}
fn supported()->bool{unsafe{__cpuid(0x80000000).eax>=0x80000001&&__cpuid(0x80000001).edx&(1<<20)!=0&&__cpuid(1).edx&(1<<24)!=0}}
unsafe fn msr(n:u32)->u64{let a:u32;let d:u32;asm!("rdmsr",in("ecx")n,out("eax")a,out("edx")d,options(nostack));(d as u64)<<32|a as u64}
unsafe fn set_msr(n:u32,v:u64){asm!("wrmsr",in("ecx")n,in("eax")v as u32,in("edx")(v>>32)as u32,options(nostack));}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Program{Counter,Fault,Exit,Send,Receive,File,Sleep,NativeElf,BrowserWorker,LinuxElf}
impl Program{
    pub fn name(self)->&'static str{match self{Self::Counter=>"Counter",Self::Fault=>"Fault probe",Self::Exit=>"Exit probe",Self::Send=>"IPC sender",Self::Receive=>"IPC receiver",Self::File=>"Hi5FS reader",Self::Sleep=>"Sleep probe",Self::NativeElf=>"Native ELF ABI probe",Self::BrowserWorker=>"Browser worker ABI probe",Self::LinuxElf=>"Linux ABI probe"}}
    fn code(self)->&'static[u8]{let(a,b)=match self{Self::Counter=>(h5_counter_start as usize,h5_counter_end as usize),Self::Fault=>(h5_fault_start as usize,h5_fault_end as usize),Self::Exit=>(h5_exit_start as usize,h5_exit_end as usize),Self::Send=>(h5_send_start as usize,h5_send_end as usize),Self::Receive=>(h5_recv_start as usize,h5_recv_end as usize),Self::File=>(h5_file_start as usize,h5_file_end as usize),Self::Sleep=>(h5_sleep_start as usize,h5_sleep_end as usize),Self::NativeElf|Self::BrowserWorker|Self::LinuxElf=>return &[]};if b<=a||b-a>PAGE{return &[];}unsafe{core::slice::from_raw_parts(a as *const u8,b-a)}}
}
const WORKER_CODE:usize=4;const WORKER_DATA:usize=WORKER_CODE+crate::native_elf::WORKER_CODE_PAGES;const WORKER_STACK:usize=WORKER_DATA+crate::native_elf::WORKER_DATA_PAGES;const WORKER_CHILD_STACK:usize=WORKER_STACK+crate::native_elf::WORKER_STACK_PAGES;
const WORKER_CHILD_STACK_PAGES:usize=16;
const WORKER_CHILD_VPAGE:usize=482; // virtual pages 481 and 498 remain guards
const WORKER_TLS_PHYS:usize=WORKER_CHILD_STACK+WORKER_CHILD_STACK_PAGES;
// TLS pages are RW/NX with unmapped neighbors. Threads share the process
// address space; these are thread-specific storage, not a security boundary.
const WORKER_TLS_VPAGE:usize=500;
const WORKER_PAGES:usize=WORKER_TLS_PHYS+THREADS;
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
const REGION_SLOTS:usize=3;
const REGION_FIRST_PD:usize=6;
const REGION_PD_STRIDE:usize=5;
const REGION_CAP_BYTES:usize=24*1024*1024;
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
const HLR_GLIBC_IMAGE_PAGES:usize=320;
const HLR_GLIBC_HEAP_PAGES:usize=128;
const HLR_GLIBC_HEAP_PHYS:usize=4+HLR_GLIBC_IMAGE_PAGES;
const HLR_GLIBC_STACK_PHYS:usize=HLR_GLIBC_HEAP_PHYS+HLR_GLIBC_HEAP_PAGES;
const HLR_GLIBC_PAGES:usize=HLR_GLIBC_STACK_PHYS+16;
const HLR_GLIBC_BRK:u64=BASE+(HLR_GLIBC_IMAGE_PAGES*PAGE)as u64;
struct Space{p:*mut u8,pages:usize,data_page:usize,heap_pages:usize,arena:Option<Arena>,regions:[Option<Arena>;REGION_SLOTS],linux_brk:u64,linux_relro:Option<(u64,u64)>,linux_relro_sealed:bool,jsc_maps:Vec<hlr_jsc::Mapping>,jsc_sparse:Vec<hlr_jsc::Sparse>}
impl Space{
    fn new(program:Program)->Option<Self>{
        let worker=program==Program::BrowserWorker;let image=if worker{Some(crate::native_elf::parse_worker(crate::native_elf::WORKER_FIXTURE)?)}else if program==Program::NativeElf{Some(crate::native_elf::parse(crate::native_elf::FIXTURE)?)}else if program==Program::LinuxElf{Some(crate::native_elf::parse(crate::native_elf::LINUX_FIXTURE)?)}else{None};let code=image.as_ref().map_or_else(||program.code(),|i|i.code);if code.is_empty(){return None;}
        let pages=if worker{WORKER_PAGES}else if image.is_some(){ELF_PAGES}else{PAGES};let layout=Layout::from_size_align(pages*PAGE,PAGE).ok()?;let p=unsafe{alloc_zeroed(layout)};if p.is_null(){return None;}let mut s=Self{p,pages,data_page:if worker{WORKER_DATA}else if image.is_some(){ELF_DATA}else{5},heap_pages:0,arena:None,regions:core::array::from_fn(|_|None),linux_brk:0,linux_relro:None,linux_relro_sealed:false,jsc_maps:Vec::new(),jsc_sparse:Vec::new()};
        if p as usize>=0x1_0000_0000-pages*PAGE||!(0..pages).all(|i|cpu::writable_identity(s.addr(i))){return None;}
        unsafe{
            // PML4, PDPT, PD, PT, read-only code, writable NX data,
            // private stack page for each of two threads. Missing guard pages.
            s.table(0).write(s.addr(1)|7);
            crate::platform::native_low_map(s.table(1));
            s.table(1).add(4).write(s.addr(2)|7);
            s.table(2).write(s.addr(3)|7);
            if worker{
                let i=image?;
                for n in 0..i.code_mem.div_ceil(PAGE){s.table(3).add(n).write(s.addr(WORKER_CODE+n)|5);}
                for n in 0..i.ro_mem.div_ceil(PAGE){let v=crate::native_elf::WORKER_RX_PAGES+n;s.table(3).add(v).write(s.addr(WORKER_CODE+v)|5|NX);}
                for n in 0..i.data_mem.div_ceil(PAGE){s.table(3).add(384+n).write(s.addr(WORKER_DATA+n)|7|NX);}
                // Guard page 448 is unmapped; 449..480 form a 128 KiB stack.
                for n in 0..crate::native_elf::WORKER_STACK_PAGES{s.table(3).add(449+n).write(s.addr(WORKER_STACK+n)|7|NX);}
                ptr::copy_nonoverlapping(code.as_ptr(),s.p.add(WORKER_CODE*PAGE),code.len());
                ptr::copy_nonoverlapping(i.ro.as_ptr(),s.p.add((WORKER_CODE+crate::native_elf::WORKER_RX_PAGES)*PAGE),i.ro.len());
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
                s.table(3).add(3).write(s.addr(6)|7|NX);
                s.table(3).add(5).write(s.addr(7)|7|NX);
                ptr::copy_nonoverlapping(code.as_ptr(),s.p.add(4*PAGE),code.len());
            }
        }Some(s)
    }
    fn addr(&self,n:usize)->u64{self.p as u64+(n*PAGE)as u64}
    unsafe fn table(&self,n:usize)->*mut u64{self.p.add(n*PAGE).cast()}
    // The first Linux fixture uses the restricted native high-address layout.
    // Construct the ordinary x86-64 Linux initial stack, with a minimal auxv.
    // Install two validated ELF objects in a new private space. Retain the
    // existing 64 KiB guard-separated stack, never expose low identity maps.
    fn hlr_dynamic(&mut self)->Option<u64>{
        if self.pages!=ELF_PAGES{return None;}
        let main=crate::native_elf::hlr_object(crate::native_elf::HLR_PIE,true)?;
        let lib=crate::native_elf::hlr_object(crate::native_elf::HLR_SHARED,false)?;
        let relocs=crate::native_elf::hlr_relocations(&main,&lib)?;
        let mut next=4usize;
        unsafe{
            for i in 0..512{if !(33..49).contains(&i){self.table(3).add(i).write(0);}}
            ptr::write_bytes(self.p.add(4*PAGE),0,(ELF_STACK-4)*PAGE);
            for (obj,bias) in [(&main,0u64),(&lib,0x100000)]{
                for s in &obj.segments{
                    let start=(bias+s.va)as usize;
                    let pages=(start%PAGE+s.mem).div_ceil(PAGE);
                    if next.checked_add(pages)?>ELF_STACK{return None;}
                    for i in 0..pages{
                        let v=start/PAGE+i;
                        if self.table(3).add(v).read()!=0{return None;}
                        // RW relocation happens via kernel backing before user entry.
                        // All data pages are sealed R/NX; executable pages are RX.
                        self.table(3).add(v).write(self.addr(next+i)|5|if s.flags==5{0}else{NX});
                    }
                    ptr::copy_nonoverlapping(s.bytes.as_ptr(),self.p.add(next*PAGE+start%PAGE),s.bytes.len());
                    next+=pages;
                }
            }
            for (dest,value) in relocs{
                let v=dest as usize;
                let pte=self.table(3).add(v/PAGE).read();
                if pte&(7|NX)!=(5|NX)||v%PAGE+8>PAGE{return None;}
                let phys=pte&0x000f_ffff_ffff_f000;
                if phys<self.addr(4)||phys>=self.addr(ELF_STACK){return None;}
                self.p.add((phys-self.addr(0))as usize+v%PAGE).cast::<u64>().write(value);
            }
        }
        BASE.checked_add(main.entry)
    }
    // New static-libc process image has independent PT_LOAD placements and
    // a high guarded stack; existing native and HLR fixture layouts unchanged.
    // Separate larger address space for the actual glibc static PIE. Keep
    // normal native and musl layouts intact. The guest's glibc performs its
    // own relocations while data is writable/NX, then seals GNU RELRO.
    fn hlr_glibc(image:&crate::native_elf::HlrStatic<'_>,entropy:&[u8;16])->Option<(Self,u64)>{
        let pages=HLR_GLIBC_PAGES;
        let layout=Layout::from_size_align(pages*PAGE,PAGE).ok()?;
        let (a,b)=image.relro?;
        let p=unsafe{alloc_zeroed(layout)};
        if p.is_null(){return None;}
        let s=Self{p,pages,data_page:4,heap_pages:0,arena:None,regions:core::array::from_fn(|_|None),linux_brk:HLR_GLIBC_BRK,linux_relro:Some((a&!4095,b)),linux_relro_sealed:false,jsc_maps:Vec::new(),jsc_sparse:Vec::new()};
        if p as usize>=0x1_0000_0000-pages*PAGE||!(0..pages).all(|i|cpu::writable_identity(s.addr(i))){return None;}
        let mut next=4usize;
        let sp=BASE+496*PAGE as u64-320;
        unsafe{
            s.table(0).write(s.addr(1)|7);
            crate::platform::native_low_map(s.table(1));
            s.table(1).add(4).write(s.addr(2)|7);
            s.table(2).write(s.addr(3)|7);
            for seg in &image.segments{
                let start=usize::try_from(seg.va.checked_sub(BASE)?).ok()?;
                let count=(start%PAGE+seg.mem).div_ceil(PAGE);
                if next.checked_add(count)?>HLR_GLIBC_HEAP_PHYS{return None;}
                for i in 0..count{
                    let v=start/PAGE+i;
                    if v>=HLR_GLIBC_IMAGE_PAGES||s.table(3).add(v).read()!=0{return None;}
                    let flags=match seg.flags{4=>5|NX,5=>5,6=>7|NX,_=>return None};
                    s.table(3).add(v).write(s.addr(next+i)|flags);
                }
                ptr::copy_nonoverlapping(seg.bytes.as_ptr(),s.p.add(next*PAGE+start%PAGE),seg.bytes.len());
                next+=count;
            }
            for i in 0..16{s.table(3).add(480+i).write(s.addr(HLR_GLIBC_STACK_PHYS+i)|7|NX);}
            let dst=s.p.add((HLR_GLIBC_STACK_PHYS+16)*PAGE-320);
            let words=[1u64,sp+288,0,0,
                3,image.phdr,4,56,5,image.phnum,6,PAGE as u64,9,image.entry,
                11,1000,12,1000,13,1000,14,1000,23,0,25,sp+272,31,sp+288,0,0];
            for (i,w) in words.iter().enumerate(){dst.add(i*8).cast::<u64>().write(*w);}
            ptr::copy_nonoverlapping(entropy.as_ptr(),dst.add(272),16);
            ptr::copy_nonoverlapping(b"hlr-glibc\0".as_ptr(),dst.add(288),10);
        }
        Some((s,sp))
    }
    fn linux_space(&self)->bool{matches!(self.pages,ELF_PAGES|HLR_GLIBC_PAGES)}
    fn linux_brk(&mut self,wanted:u64)->u64{
        if self.pages!=HLR_GLIBC_PAGES{return 0;}
        if wanted<HLR_GLIBC_BRK||wanted>HLR_GLIBC_BRK+(HLR_GLIBC_HEAP_PAGES*PAGE)as u64{return self.linux_brk;}
        let old=((self.linux_brk-HLR_GLIBC_BRK)as usize).div_ceil(PAGE);
        let new=((wanted-HLR_GLIBC_BRK)as usize).div_ceil(PAGE);
        unsafe{
            for n in old..new{
                ptr::write_bytes(self.p.add((HLR_GLIBC_HEAP_PHYS+n)*PAGE),0,PAGE);
                self.table(3).add(HLR_GLIBC_IMAGE_PAGES+n).write(self.addr(HLR_GLIBC_HEAP_PHYS+n)|7|NX);
            }
            for n in new..old{
                self.table(3).add(HLR_GLIBC_IMAGE_PAGES+n).write(0);
                ptr::write_bytes(self.p.add((HLR_GLIBC_HEAP_PHYS+n)*PAGE),0,PAGE);
            }
        }
        self.linux_brk=wanted;wanted
    }
    fn linux_seal_relro(&mut self,addr:u64,len:u64,prot:u64)->bool{
        if self.pages!=HLR_GLIBC_PAGES||prot!=1||self.linux_relro_sealed||self.linux_relro!=addr.checked_add(len).map(|end|(addr,end))||len==0||addr%PAGE as u64!=0||len%PAGE as u64!=0{return false;}
        let first=((addr-BASE)/PAGE as u64)as usize;
        let count=(len/PAGE as u64)as usize;
        if first.checked_add(count).is_none_or(|end|end>HLR_GLIBC_IMAGE_PAGES){return false;}
        unsafe{
            for i in first..first+count{if self.table(3).add(i).read()&(7|NX)!=(7|NX){return false;}}
            for i in first..first+count{let pt=self.table(3).add(i);pt.write(pt.read()&!2);}
        }
        self.linux_relro_sealed=true;true
    }
    fn hlr_musl(&mut self,image:&crate::native_elf::HlrStatic<'_>,entropy:&[u8;16])->Option<u64>{
        if self.pages!=ELF_PAGES{return None;}
        let mut next=4usize;
        let top=BASE+496*PAGE as u64;
        let sp=top-320;
        unsafe{
            for i in 0..512{self.table(3).add(i).write(0);}
            ptr::write_bytes(self.p.add(4*PAGE),0,(ELF_STACK+16-4)*PAGE);
            for s in &image.segments{
                let start=usize::try_from(s.va.checked_sub(BASE)?).ok()?;
                let pages=(start%PAGE+s.mem).div_ceil(PAGE);
                if next.checked_add(pages)?>ELF_STACK{return None;}
                for i in 0..pages{
                    let v=start/PAGE+i;
                    if v>=64||self.table(3).add(v).read()!=0{return None;}
                    let va=BASE+(v*PAGE)as u64;
                    let sealed=image.relro.is_some_and(|(a,b)|va>=a&!4095&&va<b);
                    let flags=match s.flags{5=>5,4=>5|NX,6 if sealed=>5|NX,6=>7|NX,_=>return None};
                    self.table(3).add(v).write(self.addr(next+i)|flags);
                }
                ptr::copy_nonoverlapping(s.bytes.as_ptr(),self.p.add(next*PAGE+start%PAGE),s.bytes.len());
                next+=pages;
            }
            for n in 0..16{self.table(3).add(480+n).write(self.addr(ELF_STACK+n)|7|NX);}
            let dst=self.p.add((ELF_STACK+16)*PAGE-320);
            let words=[1u64,sp+288,0,0,
                3,image.phdr,4,56,5,image.phnum,6,PAGE as u64,9,image.entry,
                11,1000,12,1000,13,1000,14,1000,23,0,25,sp+272,31,sp+288,0,0];
            for (i,w) in words.iter().enumerate(){dst.add(i*8).cast::<u64>().write(*w);}
            ptr::copy_nonoverlapping(entropy.as_ptr(),dst.add(272),16);
            ptr::copy_nonoverlapping(b"hlr-musl\0".as_ptr(),dst.add(288),9);
        }
        Some(sp)
    }
    fn linux_stack(&mut self,entry:u64)->Option<u64>{
        if self.pages!=ELF_PAGES{return None;}
        let sp=crate::native_elf::STACK_TOP-128;
        let arg=sp+96;
        let words=[1u64,arg,0,0,6,PAGE as u64,9,entry,0,0];
        unsafe{
            let dst=self.p.add((ELF_STACK+16)*PAGE-128);
            for (i,w) in words.iter().enumerate(){dst.add(i*8).cast::<u64>().write(*w);}
            ptr::copy_nonoverlapping(b"hi5-linux-probe\0".as_ptr(),dst.add(96),16);
        }
        Some(sp)
    }
    // Never dereference guest virtual pointers in kernel CR3. Walk the bounded
    // private PT, require present+user and backing strictly inside this space.
    fn linux_region_range(&self,addr:u64,len:usize,write:bool)->Option<(*mut u8,usize)>{
        if !self.linux_space()||len==0{return None;}
        for (slot,a) in self.regions.iter().enumerate(){
            let Some(a)=a.as_ref()else{continue;};
            let Some(off)=addr.checked_sub(region_base(slot)).and_then(|x|usize::try_from(x).ok())else{continue;};
            let Some(end)=off.checked_add(len)else{continue;};
            if end>(a.pages-a.tables)*PAGE{continue;}
            for k in off/PAGE..=(end-1)/PAGE{
                let pt=unsafe{a.p.add((k/512)*PAGE).cast::<u64>().add(k%512).read()};
                if pt&5!=5||write&&pt&2==0{return None;}
            }
            return Some((unsafe{a.p.add(a.tables*PAGE+off)},slot));
        }
        None
    }
    fn linux_protect(&mut self,addr:u64,len:u64,prot:u64)->bool{
        if !matches!(prot,1|3){return false;}
        let Some(slot)=(0..REGION_SLOTS).find(|&slot|region_base(slot)==addr)else{return false;};
        let Some(a)=self.regions[slot].as_ref()else{return false;};
        if len!=((a.pages-a.tables)*PAGE)as u64{return false;}
        let flags=if prot==1{5|NX}else{7|NX};
        unsafe{for k in 0..a.pages-a.tables{
            a.p.add((k/512)*PAGE).cast::<u64>().add(k%512).write(a.addr(a.tables+k)|flags);
        }}
        true
    }
    // Private file mappings copy from an immutable bundled capability; the
    // backing is never shared with the kernel file or another process.
    fn linux_file_map(&mut self,len:u64,prot:u64,offset:u64)->u64{
        let file=crate::native_elf::HLR_SERVICES;
        let Ok(off)=usize::try_from(offset)else{return (-22i64)as u64;};
        let Ok(n)=usize::try_from(len)else{return (-22i64)as u64;};
        let Some(end)=off.checked_add(n)else{return (-22i64)as u64;};
        // First subset: whole file-backed pages only. Do not silently emulate
        // SIGBUS semantics for pages beyond EOF.
        if off%PAGE!=0||n==0||n%PAGE!=0||end>file.len()||!matches!(prot,1|3){return (-22i64)as u64;}
        let addr=self.map_region(len/PAGE as u64);
        if addr==ERR{return (-12i64)as u64;}
        let Some((dst,_))=self.linux_region_range(addr,n,true)else{self.unmap_region(addr);return (-14i64)as u64;};
        unsafe{ptr::copy_nonoverlapping(file[off..end].as_ptr(),dst,n);}
        if !self.linux_protect(addr,len,prot){self.unmap_region(addr);return (-22i64)as u64;}
        addr
    }
    fn linux_copy_in(&self,addr:u64,dst:&mut[u8])->bool{
        if !self.linux_space()||dst.len()>256{return false;}
        if dst.is_empty(){return true;}
        if let Some(ok)=self.jsc_sparse_read(addr,dst){return ok;}
        if let Some(src)=self.jsc_range(addr,dst.len(),false){unsafe{ptr::copy_nonoverlapping(src,dst.as_mut_ptr(),dst.len());}return true;}
        if let Some((src,_))=self.linux_region_range(addr,dst.len(),false){unsafe{ptr::copy_nonoverlapping(src,dst.as_mut_ptr(),dst.len());}return true;}
        let Some(end)=addr.checked_add(dst.len()as u64)else{return false;};
        if addr<BASE||end>BASE+0x200000{return false;}
        for (i,byte) in dst.iter_mut().enumerate(){
            let v=(addr-BASE)as usize+i;
            let pte=unsafe{self.table(3).add(v/PAGE).read()};
            if pte&5!=5{return false;}
            let phys=pte&0x000f_ffff_ffff_f000;
            if phys<self.addr(4)||phys>=self.addr(self.pages){return false;}
            *byte=unsafe{self.p.add((phys-self.addr(0))as usize+v%PAGE).read()};
        }
        true
    }
    // Validate the entire destination before writing any bytes, including
    // page permissions and physical backing. Never dereference user VAs.
    fn linux_copy_out(&mut self,addr:u64,src:&[u8])->bool{
        if !self.linux_space()||src.len()>256{return false;}
        if src.is_empty(){return true;}
        if let Some(ok)=self.jsc_sparse_write(addr,src){return ok;}
        if let Some(dst)=self.jsc_range(addr,src.len(),true){unsafe{ptr::copy_nonoverlapping(src.as_ptr(),dst,src.len());}return true;}
        if let Some((dst,_))=self.linux_region_range(addr,src.len(),true){
            unsafe{ptr::copy_nonoverlapping(src.as_ptr(),dst,src.len());}
            return true;
        }
        let Some(end)=addr.checked_add(src.len()as u64)else{return false;};
        if addr<BASE||end>BASE+0x200000{return false;}
        let mut offsets=[0usize;256];
        for (i,off) in offsets[..src.len()].iter_mut().enumerate(){
            let v=(addr-BASE)as usize+i;
            let pte=unsafe{self.table(3).add(v/PAGE).read()};
            if pte&7!=7||pte&NX==0{return false;}
            let phys=pte&0x000f_ffff_ffff_f000;
            if phys<self.addr(4)||phys>=self.addr(self.pages){return false;}
            *off=(phys-self.addr(0))as usize+v%PAGE;
        }
        for (i,&byte) in src.iter().enumerate(){unsafe{self.p.add(offsets[i]).write(byte);}}
        true
    }
    fn linux_fixture_path(&self,addr:u64)->bool{
        let path=b"target/hi5-fixture/hlr-services.elf\0";
        let mut bytes=[0u8;36];
        if path.len()!=bytes.len(){return false;}
        self.linux_copy_in(addr,&mut bytes)&&bytes.as_slice()==path
    }
    fn data(&self)->&[u8]{unsafe{core::slice::from_raw_parts(self.p.add(self.data_page*PAGE),PAGE)}}
    fn data_mut(&mut self)->&mut[u8]{unsafe{core::slice::from_raw_parts_mut(self.p.add(self.data_page*PAGE),PAGE)}}
    fn map_heap(&mut self,n:u64)->u64{if self.pages!=ELF_PAGES||self.heap_pages!=0||!(1..=16).contains(&n){return ERR;}let n=n as usize;unsafe{ptr::write_bytes(self.p.add(ELF_HEAP*PAGE),0,n*PAGE);for k in 0..n{self.table(3).add(64+k).write(self.addr(ELF_HEAP+k)|7|NX);}}self.heap_pages=n;crate::native_elf::HEAP}
    fn worker_tls(&mut self,slot:usize,map:bool){
        if self.pages!=WORKER_PAGES||slot>=THREADS{return;}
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
    fn can_map(&self,n:usize)->bool{
        if !(1..=ARENA_MAX_PAGES).contains(&n){return false;}
        let bytes=(n+n.div_ceil(512))*PAGE;
        self.anonymous_bytes().checked_add(bytes).is_some_and(|total|total<=REGION_CAP_BYTES&&total<=crate::heap::capacity()/4)
    }
    fn map_region(&mut self,n:u64)->u64{
        if !matches!(self.pages,WORKER_PAGES|ELF_PAGES|HLR_GLIBC_PAGES){return ERR;}
        let Ok(n)=usize::try_from(n)else{return ERR;};
        if !self.can_map(n){return ERR;}
        let Some(slot)=self.regions.iter().position(|a|a.is_none())else{return ERR;};
        let Some(a)=Arena::new(n)else{return ERR;};
        unsafe{for k in 0..a.tables{self.table(2).add(region_pd(slot)+k).write(a.addr(k)|7);}}
        self.regions[slot]=Some(a);region_base(slot)
    }
    fn unmap_region(&mut self,addr:u64)->u64{
        if !matches!(self.pages,WORKER_PAGES|ELF_PAGES|HLR_GLIBC_PAGES){return ERR;}
        let Some(slot)=(0..REGION_SLOTS).find(|&slot|region_base(slot)==addr)else{return ERR;};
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
    fn unmap_heap(&mut self,addr:u64)->u64{if self.heap_pages==0||addr!=crate::native_elf::HEAP{return ERR;}unsafe{for k in 0..self.heap_pages{self.table(3).add(64+k).write(0);}ptr::write_bytes(self.p.add(ELF_HEAP*PAGE),0,self.heap_pages*PAGE);}self.heap_pages=0;0}
}
impl Drop for Space{fn drop(&mut self){unsafe{ptr::write_bytes(self.p,0,self.pages*PAGE);dealloc(self.p,Layout::from_size_align_unchecked(self.pages*PAGE,PAGE));}}}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum State{Ready,Sleeping,Suspended,Exited,Faulted}
#[derive(Clone,Copy)]struct Thread{frame:Frame,fx:Fx,linux_fs:u64,linux_tid:u32,linux_futex:Option<u64>,linux_clear_tid:u64,linux_sigmask:u64,state:State,prior:State,due:u64,ticks:u64,slices:u64,preemptions:u64,code:u64}
impl Thread{fn new(slot:usize,arg:u64)->Self{Self{frame:Frame::new(BASE,BASE+(4+slot as u64*2)*4096-16,arg),fx:Fx::fresh(),linux_fs:0,linux_tid:0,linux_futex:None,linux_clear_tid:0,linux_sigmask:0,state:State::Ready,prior:State::Ready,due:0,ticks:0,slices:0,preemptions:0,code:0}}}
struct Process{pid:u32,program:Program,space:Space,linux_fds:[Option<usize>;4],linux_events:[Option<u64>;4],linux_wakes:u64,jsc:Option<hlr_jsc::Session>,threads:[Option<Thread>;PROCESS_THREADS],mail:Vec<(u32,u64)>,file:Vec<u8>,worker_request:Option<Vec<u8>>,worker_reply:Option<Vec<u8>>,worker_received:bool,allocator_owner:Option<usize>,allocator_poisoned:bool}
#[derive(Clone,Copy)]pub struct Info{pub pid:u32,pub name:&'static str,pub threads:usize,pub state:State,pub ticks:u64,pub slices:u64,pub preemptions:u64,pub value:u64,pub code:u64,pub bytes:usize}
pub struct Runtime{slots:Vec<Option<Process>>,next:u32,cursor:usize,pub switches:u64}
impl Runtime{
    pub fn new()->Self{Self{slots:(0..LIMIT).map(|_|None).collect(),next:100,cursor:0,switches:0}}
    pub fn spawn(&mut self,program:Program,arg:u64,file:&[u8])->Option<u32>{
        if !supported()||(program==Program::LinuxElf&&unsafe{__cpuid(0x80000001).edx&(1<<11)==0})||file.len()>PAGE||(!file.is_empty()&&program!=Program::File){return None;}
        let slot=self.slots.iter().position(|p|p.is_none())?;let pid=self.next;self.next=self.next.checked_add(1)?;
        let mut space=Space::new(program)?;let mut initial=Thread::new(0,arg);if program==Program::NativeElf{initial.frame.r[15]=crate::native_elf::parse(crate::native_elf::FIXTURE)?.entry;initial.frame.r[18]=crate::native_elf::STACK_TOP-8;}else if program==Program::LinuxElf{let entry=crate::native_elf::parse(crate::native_elf::LINUX_FIXTURE)?.entry;initial.frame=Frame::new(entry,space.linux_stack(entry)?,0);}else if program==Program::BrowserWorker{initial.frame.r[15]=crate::native_elf::parse_worker(crate::native_elf::WORKER_FIXTURE)?.entry;initial.frame.r[18]=crate::native_elf::WORKER_STACK_TOP-8;}let mut payload=Vec::new();payload.try_reserve_exact(file.len()).ok()?;payload.extend_from_slice(file);
        let mut mail=Vec::new();mail.try_reserve_exact(8).ok()?;
        self.slots[slot]=Some(Process{pid,program,space,linux_fds:[None;4],linux_events:[None;4],linux_wakes:0,jsc:None,threads:core::array::from_fn(|n|if n==0{Some(initial)}else{None}),mail,file:payload,worker_request:None,worker_reply:None,worker_received:false,allocator_owner:None,allocator_poisoned:false});Some(pid)
    }
    // Kernel-side broker: one request/reply transaction at a time. No raw user
    // pointers, cross-process memory handles, ambient sockets or filesystem authority.
    pub fn worker_send(&mut self,pid:u32,data:&[u8])->bool{
        if data.is_empty()||data.len()>WORKER_MESSAGE_CAP{return false;}
        let Some(i)=self.index(pid)else{return false;};let p=self.slots[i].as_mut().unwrap();
        if p.program!=Program::BrowserWorker||p.worker_request.is_some()||p.worker_reply.is_some()||p.worker_received||!p.threads[0].is_some_and(|t|matches!(t.state,State::Ready|State::Sleeping)){return false;}
        let mut request=Vec::new();if request.try_reserve_exact(data.len()).is_err(){return false;}request.extend_from_slice(data);p.worker_request=Some(request);true
    }
    pub fn worker_take(&mut self,pid:u32)->Option<Vec<u8>>{
        let i=self.index(pid)?;let p=self.slots[i].as_mut()?;
        if p.program!=Program::BrowserWorker{return None;}let reply=p.worker_reply.take()?;p.worker_received=false;Some(reply)
    }
    fn index(&self,pid:u32)->Option<usize>{self.slots.iter().position(|p|p.as_ref().is_some_and(|p|p.pid==pid))}
    pub fn thread(&mut self,pid:u32)->bool{let Some(i)=self.index(pid)else{return false;};let p=self.slots[i].as_mut().unwrap();if p.program!=Program::Counter||p.threads[1].is_some()||!p.threads[0].is_some_and(|t|matches!(t.state,State::Ready|State::Sleeping)){return false;}p.threads[1]=Some(Thread::new(1,0));true}
    pub fn suspend(&mut self,pid:u32)->bool{let Some(i)=self.index(pid)else{return false;};let mut ok=false;for t in self.slots[i].as_mut().unwrap().threads.iter_mut().flatten(){if matches!(t.state,State::Ready|State::Sleeping){t.prior=t.state;t.state=State::Suspended;ok=true;}}ok}
    pub fn resume(&mut self,pid:u32)->bool{let Some(i)=self.index(pid)else{return false;};let mut ok=false;for t in self.slots[i].as_mut().unwrap().threads.iter_mut().flatten(){if t.state==State::Suspended{t.state=t.prior;ok=true;}}ok}
    pub fn terminate(&mut self,pid:u32)->bool{let Some(i)=self.index(pid)else{return false;};self.slots[i]=None;for p in self.slots.iter_mut().flatten(){p.mail.retain(|(from,_)|*from!=pid);}true}
    pub fn clear(&mut self){for slot in &mut self.slots{*slot=None;}}
    pub fn info(&self)->Vec<Info>{self.slots.iter().flatten().map(|p|{let t=p.threads[0].unwrap();let state=if p.threads.iter().flatten().any(|t|t.state==State::Ready){State::Ready}else if p.threads.iter().flatten().any(|t|t.state==State::Sleeping){State::Sleeping}else if p.threads.iter().flatten().any(|t|t.state==State::Suspended){State::Suspended}else if p.threads.iter().flatten().any(|t|t.state==State::Faulted){State::Faulted}else{State::Exited};Info{pid:p.pid,name:p.program.name(),threads:p.threads.iter().flatten().count(),state,ticks:p.threads.iter().flatten().map(|t|t.ticks).sum(),slices:p.threads.iter().flatten().map(|t|t.slices).sum(),preemptions:p.threads.iter().flatten().map(|t|t.preemptions).sum(),value:u64::from_le_bytes(p.space.data()[..8].try_into().unwrap()),code:t.code,bytes:p.space.pages*PAGE+p.space.anonymous_bytes()+p.file.capacity()+p.worker_request.as_ref().map_or(0,|b|b.capacity())+p.worker_reply.as_ref().map_or(0,|b|b.capacity())}}).collect()}
    pub fn run_one(&mut self)->bool{
        let now=platform::ticks();
        for p in self.slots.iter_mut().flatten(){for t in p.threads.iter_mut().flatten(){if t.state==State::Sleeping&&t.linux_futex.is_none()&&now>=t.due{t.state=State::Ready;}}}
        let mut choice=None;for _ in 0..LIMIT*PROCESS_THREADS{let n=self.cursor;self.cursor=(n+1)%(LIMIT*PROCESS_THREADS);let(i,j)=(n/PROCESS_THREADS,n%PROCESS_THREADS);if self.slots[i].as_ref().and_then(|p|p.threads[j]).is_some_and(|t|t.state==State::Ready){choice=Some((i,j));break;}}
        let Some((i,j))=choice else{return false;};
        let before=platform::ticks();let p=self.slots[i].as_mut().unwrap();let t=p.threads[j].as_mut().unwrap();
        // Restore all GPRs, RFLAGS, RIP/RSP and x87/SSE state. User page tables
        // contain only this process, plus the supervisor-only low kernel map.
        let status=unsafe{
            ptr::addr_of_mut!(H5_NATIVE_USER_FS).write(if p.program==Program::BrowserWorker{worker_tls_base(j)}else if p.program==Program::LinuxElf{t.linux_fs}else{0});
            let efer=msr(0xc0000080);
            let linux=p.program==Program::LinuxElf;
            let saved=if linux{
                let old=(msr(0xc0000081),msr(0xc0000082),msr(0xc0000084));
                // STAR kernel CS=0x08, SS=0x10. Return uses existing IRET path.
                set_msr(0xc0000081,0x0000_0008_0000_0000);
                set_msr(0xc0000082,h5_linux_syscall as usize as u64);
                set_msr(0xc0000084,0x003f_7fd7);
                Some(old)
            }else{None};
            set_msr(0xc0000080,(efer|1<<11)&!1|if linux{1}else{0});
            ptr::addr_of_mut!(H5_NATIVE_FRAME).write(t.frame);ptr::addr_of_mut!(H5_NATIVE_FX).write(t.fx);
            ptr::addr_of_mut!(H5_NATIVE_BUDGET).write(SLICE);ptr::addr_of_mut!(H5_NATIVE_STATUS).write(0);
            h5_native_enter(p.space.addr(0));
            t.frame=ptr::addr_of!(H5_NATIVE_FRAME).read();t.fx=ptr::addr_of!(H5_NATIVE_FX).read();
            set_msr(0xc0000080,efer&!1);
            if let Some((star,lstar,fmask))=saved{set_msr(0xc0000081,star);set_msr(0xc0000082,lstar);set_msr(0xc0000084,fmask);}
            set_msr(0xc0000080,efer);
            ptr::read_volatile(ptr::addr_of!(H5_NATIVE_STATUS))
        };
        t.ticks=t.ticks.saturating_add(platform::ticks().saturating_sub(before));t.slices+=1;self.switches+=1;
        match status{TIMER=>{t.preemptions+=1;},SYSCALL=>{if p.program==Program::LinuxElf{t.frame.r[0]=(-38i64)as u64;}else{self.syscall(i,j);}},LINUX_SYSCALL=>{if p.program==Program::LinuxElf{self.linux_syscall(i,j);}else{t.state=State::Faulted;t.code=ERR;}},PAGE_FAULT=>{
            let (addr,error)=unsafe{(ptr::read_volatile(ptr::addr_of!(H5_NATIVE_PF_ADDR)),ptr::read_volatile(ptr::addr_of!(H5_NATIVE_PF_ERROR)))};
            if p.jsc.is_none()||!p.space.jsc_demand_fault(addr,error){
                t.state=State::Faulted;t.code=ERR;
                serial::metric("H5K: NATIVE_FAULT_PID=",p.pid as u64);
                if p.jsc.is_some(){serial::metric("H5K: JSC_PAGE_FAULT_ADDR=",addr);serial::metric("H5K: JSC_PAGE_FAULT_ERROR=",error);serial::metric("H5K: JSC_FAULT_THREAD_RIP=",t.frame.r[15]);}
            }
        },FAULT=>{t.state=State::Faulted;t.code=ERR;serial::metric("H5K: NATIVE_FAULT_PID=",p.pid as u64);if p.jsc.is_some(){serial::metric("H5K: JSC_FAULT_THREAD=",if j==0{p.pid as u64}else{t.linux_tid as u64});serial::metric("H5K: JSC_FAULT_THREAD_RIP=",t.frame.r[15]);}},_=>{t.state=State::Faulted;t.code=ERR;}}
        {
            let p=self.slots[i].as_mut().unwrap();
            if p.threads[j].is_some_and(|t|matches!(t.state,State::Exited|State::Faulted)){
                // A dead owner may have partially updated user allocator metadata.
                // Never silently unlock and allow reuse of that allocator.
                if p.allocator_owner==Some(j)||(j==0&&p.allocator_owner.is_some()){
                    p.allocator_owner=None;p.allocator_poisoned=true;
                }
                if j==0{Self::reap_worker_child(p);if p.program==Program::BrowserWorker{p.space.worker_tls(0,false);}}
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
    // Deliberately tiny Linux x86-64 ABI subset. No Linux kernel or host
    // syscall passthrough; default ENOSYS. stdout/stderr captured privately.
    fn linux_syscall(&mut self,i:usize,j:usize){
        let p=self.slots[i].as_mut().unwrap();
        let r=p.threads[j].unwrap().frame.r;
        if let Some(mut session)=p.jsc.take(){
            let tid=if j==0{p.pid}else{p.threads[j].unwrap().linux_tid};
            session.trace(&r,tid);
            let result=session.dispatch(&mut p.space,&r,tid);
            p.jsc=Some(session);
            if let Some(value)=result{serial::metric("H5K: JSC_RETURN=",value);p.threads[j].as_mut().unwrap().frame.r[0]=value;return;}
        }
        let result=match r[0]{
            14 if p.jsc.is_some()=>{ // rt_sigprocmask: genuine per-thread mask state
                if r[9]!=8||r[4]!=0&&!matches!(r[5],0|1|2){(-22i64)as u64}
                else{
                    let old=p.threads[j].unwrap().linux_sigmask;
                    let mut bytes=[0u8;8];
                    if r[4]!=0&&!p.space.linux_copy_in(r[4],&mut bytes){(-14i64)as u64}
                    else if r[3]!=0&&!p.space.linux_copy_out(r[3],&old.to_le_bytes()){(-14i64)as u64}
                    else{
                        if r[4]!=0{
                            let set=u64::from_le_bytes(bytes);
                            let next=match r[5]{0=>old|set,1=>old&!set,2=>set,_=>old}&!((1u64<<8)|(1u64<<18));
                            p.threads[j].as_mut().unwrap().linux_sigmask=next;
                        }
                        0
                    }
                }
            },
            39=>p.pid as u64, // getpid
            186=>if j==0{p.pid as u64}else{p.threads[j].unwrap().linux_tid as u64},
            24=>0, // scheduler round-robin on every syscall
            12 if p.space.pages==HLR_GLIBC_PAGES=>p.space.linux_brk(r[5]),
            102|104|107|108=>1000, // match Linux startup auxiliary-vector identity
            302 if p.space.pages==HLR_GLIBC_PAGES=>{ // prlimit64 RLIMIT_STACK query
                if !matches!(r[5],0)||r[4]!=3||r[3]!=0||r[9]==0{(-22i64)as u64}
                else{
                    let mut lim=[0u8;16];
                    lim[..8].copy_from_slice(&(16u64*PAGE as u64).to_le_bytes());
                    lim[8..].copy_from_slice(&(16u64*PAGE as u64).to_le_bytes());
                    if p.space.linux_copy_out(r[9],&lim){0}else{(-14i64)as u64}
                }
            },
            267 if p.space.pages==HLR_GLIBC_PAGES=>{ // readlinkat /proc/self/exe only
                let mut path=[0u8;15];
                if r[5]as i32!=-100||!p.space.linux_copy_in(r[4],&mut path)||&path!=b"/proc/self/exe\0"{(-2i64)as u64}
                else{
                    let name=b"/hi5os/hlr-glibc";
                    let n=(r[9].min(name.len()as u64))as usize;
                    if n==0{(-22i64)as u64}else if p.space.linux_copy_out(r[3],&name[..n]){n as u64}else{(-14i64)as u64}
                }
            },
            218=>{ // set_tid_address: retain only a validated writable user address.
                let mut old=[0u8;4];
                if r[5]!=0&&(!p.space.linux_copy_in(r[5],&mut old)||!p.space.linux_copy_out(r[5],&old)){(-14i64)as u64}
                else{let t=p.threads[j].as_mut().unwrap();t.linux_clear_tid=r[5];if j==0{p.pid as u64}else{t.linux_tid as u64}}
            },
            318=>{ // getrandom: real existing hardware RNG, never fake entropy.
                if r[3]>1||r[4]>256{(-22i64)as u64}
                else{
                    let mut bytes=[0u8;256];let n=r[4]as usize;
                    let result=if n==0{0}else if !crate::security::random(&mut bytes[..n]){(-11i64)as u64}
                    else if !p.space.linux_copy_out(r[5],&bytes[..n]){(-14i64)as u64}else{n as u64};
                    bytes.fill(0);result
                }
            },
            202=>{ // private futex WAIT/WAKE, process-local, no timeout yet.
                if r[5]%4!=0||(p.space.linux_region_range(r[5],4,true).is_none()&&p.space.jsc_range(r[5],4,true).is_none()&&!p.space.jsc_sparse_writable(r[5],4)){(-14i64)as u64}
                else if (r[4]==128||p.jsc.is_some()&&r[4]==0)&&r[9]==0{
                    let mut bytes=[0u8;4];
                    if !p.space.linux_copy_in(r[5],&mut bytes){(-14i64)as u64}
                    else if u32::from_le_bytes(bytes)!=r[3]as u32{(-11i64)as u64}
                    else{
                        let t=p.threads[j].as_mut().unwrap();
                        t.linux_futex=Some(r[5]);t.state=State::Sleeping;t.due=u64::MAX;0
                    }
                }else if (r[4]==129||p.jsc.is_some()&&r[4]==1)&&r[3]<=i32::MAX as u64{
                    let mut count=0u64;
                    for t in p.threads.iter_mut().flatten(){
                        if count>=r[3]{break;}
                        if t.linux_futex==Some(r[5])&&t.state==State::Sleeping{
                            t.linux_futex=None;t.state=State::Ready;t.due=0;count+=1;
                        }
                    }
                    p.linux_wakes+=count;count
                }else{(-38i64)as u64}
            },
            290=>{ // eventfd2: nonblocking, process-private 64-bit counter.
                if r[5]>u32::MAX as u64||!matches!(r[4],0x800|0x80800){(-22i64)as u64}
                else if let Some(fd)=p.linux_events.iter().position(|v|v.is_none()){
                    p.linux_events[fd]=Some(r[5]);(fd+7)as u64
                }else{(-24i64)as u64}
            },
            7|271=>{ // poll/ppoll immediate readiness subset, never fake blocking.
                let zero=if r[0]==7{r[3]==0}else{
                    let mut ts=[0u8;16];
                    r[3]!=0&&r[9]==0&&p.space.linux_copy_in(r[3],&mut ts)&&ts==[0;16]
                };
                if !zero||r[4]>8{(-22i64)as u64}
                else{
                    let n=r[4]as usize*8;
                    let mut fds=[0u8;64];
                    if !p.space.linux_copy_in(r[5],&mut fds[..n]){(-14i64)as u64}
                    else{
                        let mut ready=0u64;
                        for fd in fds[..n].chunks_exact_mut(8){
                            let number=i32::from_le_bytes(fd[..4].try_into().unwrap());
                            let events=u16::from_le_bytes(fd[4..6].try_into().unwrap());
                            let value=if number<0{0u16}
                            else if let Some(Some(v))=number.checked_sub(7).and_then(|v|usize::try_from(v).ok()).and_then(|v|p.linux_events.get(v)){
                                (if *v>0{events&1}else{0})|(if *v<u64::MAX-1{events&4}else{0})
                            }else if number.checked_sub(3).and_then(|v|usize::try_from(v).ok()).and_then(|v|p.linux_fds.get(v)).is_some_and(|v|v.is_some()){events&1}
                            else{0x20};
                            fd[6..8].copy_from_slice(&value.to_le_bytes());
                            if value!=0{ready+=1;}
                        }
                        if p.space.linux_copy_out(r[5],&fds[..n]){ready}else{(-14i64)as u64}
                    }
                }
            },
            257=>{ // openat: only a single bundled read-only file capability.
                if r[5]as i32 != -100||!matches!(r[3],0|0x8000){(-22i64)as u64}
                else if !p.space.linux_fixture_path(r[4]){(-2i64)as u64}
                else if let Some(fd)=p.linux_fds.iter().position(|f|f.is_none()){
                    p.linux_fds[fd]=Some(0);(fd+3)as u64
                }else{(-24i64)as u64}
            },
            3=>{
                if let Some(fd)=r[5].checked_sub(7).and_then(|x|p.linux_events.get_mut(x as usize)){
                    if fd.take().is_some(){0}else{(-9i64)as u64}
                }else if let Some(fd)=r[5].checked_sub(3).and_then(|x|p.linux_fds.get_mut(x as usize)){
                    if fd.take().is_some(){0}else{(-9i64)as u64}
                }else{(-9i64)as u64}
            },
            0 if (7..11).contains(&r[5])=>{
                let slot=(r[5]-7)as usize;
                match p.linux_events[slot]{
                    None=>(-9i64)as u64,
                    Some(_) if r[3]<8=>(-22i64)as u64,
                    Some(0)=>(-11i64)as u64,
                    Some(v)=>if p.space.linux_copy_out(r[4],&v.to_le_bytes()){
                        p.linux_events[slot]=Some(0);8
                    }else{(-14i64)as u64},
                }
            },
            0|17=>{ // read / pread64, independent per-open offsets.
                let Some(slot)=r[5].checked_sub(3).and_then(|x|usize::try_from(x).ok()).filter(|&x|x<p.linux_fds.len())else{
                    p.threads[j].as_mut().unwrap().frame.r[0]=(-9i64)as u64;return;
                };
                if let Some(pos)=p.linux_fds[slot]{
                    let bytes=crate::native_elf::HLR_SERVICES;
                    let offset=if r[0]==17{r[9]}else{pos as u64};
                    if offset>i64::MAX as u64{(-22i64)as u64}
                    else{
                        let start=offset.min(bytes.len()as u64)as usize;
                        let n=(r[3].min(256)as usize).min(bytes.len()-start);
                        if !p.space.linux_copy_out(r[4],&bytes[start..start+n]){(-14i64)as u64}
                        else{if r[0]==0{p.linux_fds[slot]=Some(pos+n);}n as u64}
                    }
                }else{(-9i64)as u64}
            },
            8=>{ // lseek, bounded to the bundled file; no writes or extension.
                if let Some(fd)=r[5].checked_sub(3).and_then(|x|p.linux_fds.get_mut(x as usize)){
                    if let Some(pos)=*fd{
                        let size=crate::native_elf::HLR_SERVICES.len()as i64;
                        let base=match r[3]{0=>Some(0i64),1=>Some(pos as i64),2=>Some(size),_=>None};
                        if let Some(next)=base.and_then(|x|x.checked_add(r[4]as i64)).filter(|&x|x>=0&&x<=size){
                            *fd=Some(next as usize);next as u64
                        }else{(-22i64)as u64}
                    }else{(-9i64)as u64}
                }else{(-9i64)as u64}
            },
            5=>{ // x86-64 Linux struct stat, deterministic virtual regular file.
                if !r[5].checked_sub(3).and_then(|x|p.linux_fds.get(x as usize)).is_some_and(|fd|fd.is_some()){(-9i64)as u64}
                else{
                    let mut stat=[0u8;144];
                    let size=crate::native_elf::HLR_SERVICES.len()as u64;
                    stat[8..16].copy_from_slice(&1u64.to_le_bytes()); // inode
                    stat[16..24].copy_from_slice(&1u64.to_le_bytes()); // nlink
                    stat[24..28].copy_from_slice(&0o100444u32.to_le_bytes());
                    stat[48..56].copy_from_slice(&size.to_le_bytes());
                    stat[56..64].copy_from_slice(&4096u64.to_le_bytes());
                    stat[64..72].copy_from_slice(&size.div_ceil(512).to_le_bytes());
                    if p.space.linux_copy_out(r[4],&stat){0}else{(-14i64)as u64}
                }
            },
            228=>{ // CLOCK_MONOTONIC, existing 100 Hz PIT, no wall-clock claim.
                if r[5]!=1&&!(p.jsc.is_some()&&r[5]==6){(-22i64)as u64}
                else{
                    let ticks=platform::ticks();
                    let mut ts=[0u8;16];
                    ts[..8].copy_from_slice(&(ticks/100).to_le_bytes());
                    ts[8..].copy_from_slice(&((ticks%100)*10_000_000).to_le_bytes());
                    if p.space.linux_copy_out(r[4],&ts){0}else{(-14i64)as u64}
                }
            },
            60=>{
                let clear=p.threads[j].unwrap().linux_clear_tid;
                if clear!=0&&p.space.linux_copy_out(clear,&[0;4])&&p.jsc.is_some(){
                    // CLONE_CHILD_CLEARTID performs a single futex wake on exit.
                    if let Some(waiter)=p.threads.iter_mut().flatten().find(|t|t.state==State::Sleeping&&t.linux_futex==Some(clear)){
                        waiter.linux_futex=None;waiter.state=State::Ready;waiter.due=0;p.linux_wakes+=1;
                    }
                }
                let t=p.threads[j].as_mut().unwrap();t.state=State::Exited;t.linux_futex=None;t.code=r[5]&255;return;
            },
            231=>{for t in p.threads.iter_mut().flatten(){if !matches!(t.state,State::Exited|State::Faulted){if t.linux_clear_tid!=0{let _=p.space.linux_copy_out(t.linux_clear_tid,&[0;4]);}t.state=State::Exited;t.linux_futex=None;t.code=r[5]&255;}}return;},
            9 if r[9]==2=>{ // MAP_PRIVATE file-backed mapping, no executable pages.
                if r[5]!=0||!r[7].checked_sub(3).and_then(|x|p.linux_fds.get(x as usize)).is_some_and(|fd|fd.is_some()){(-9i64)as u64}
                else{p.space.linux_file_map(r[4],r[3],r[8])}
            },
            9=>{ // mmap(NULL, whole pages, RW or R, PRIVATE|ANONYMOUS, -1, 0)
                if r[5]!=0||r[4]==0||r[4]%PAGE as u64!=0||!matches!(r[3],1|3)||r[9]!=0x22||r[7]!=u64::MAX||r[8]!=0{(-22i64)as u64}
                else{
                    let addr=p.space.map_region(r[4]/PAGE as u64);
                    if addr==ERR{(-12i64)as u64}
                    else if !p.space.linux_protect(addr,r[4],r[3]){p.space.unmap_region(addr);(-22i64)as u64}
                    else{addr}
                }
            },
            10=>{ // mprotect exact range, no JIT or executable pages
                if p.threads[1].is_some(){(-16i64)as u64}
                else if p.space.linux_seal_relro(r[5],r[4],r[3])||p.space.linux_protect(r[5],r[4],r[3]){0}else{(-22i64)as u64}
            },
            11=>{ // munmap exact whole region, disallow thread/TLS lifetime conflicts
                let slot=(0..REGION_SLOTS).find(|&slot|region_base(slot)==r[5]);
                if p.threads[1].is_some()||p.threads.iter().flatten().any(|t|t.linux_fs!=0&&p.space.linux_region_range(t.linux_fs,8,false).is_some_and(|(_,s)|Some(s)==slot)){(-16i64)as u64}
                else if slot.and_then(|s|p.space.regions[s].as_ref()).is_some_and(|a|r[4]==((a.pages-a.tables)*PAGE)as u64)&&p.space.unmap_region(r[5])==0{0}
                else{(-22i64)as u64}
            },
            158=>match r[5]{ // arch_prctl: FS only, mapped user memory or zero
                0x1002=>{let mut check=[0u8;8];if r[4]==0||p.space.linux_copy_in(r[4],&mut check){p.threads[j].as_mut().unwrap().linux_fs=r[4];0}else{(-14i64)as u64}},
                0x1003=>{let fs=p.threads[j].unwrap().linux_fs;if p.space.linux_copy_out(r[4],&fs.to_le_bytes()){0}else{(-14i64)as u64}},
                _=>(-22i64)as u64,
            },
            56 if p.jsc.is_some()=>{ // observed glibc pthread clone fallback
                // CLONE_VM|FS|FILES|SIGHAND|THREAD|SYSVSEM|SETTLS|
                // PARENT_SETTID|CHILD_CLEARTID. No process/fork/namespace flags.
                if r[5]!=0x3d0f00||r[4]<16||r[4]%16!=0||r[3]%4!=0||r[9]%4!=0||r[7]%8!=0{(-22i64)as u64}
                else if p.space.jsc_range(r[4]-16,16,true).is_none()||
                        p.space.jsc_range(r[7],8,true).is_none()||
                        p.space.jsc_range(r[3],4,true).is_none()||
                        p.space.jsc_range(r[9],4,true).is_none(){(-14i64)as u64}
                else if let Some(slot)=(1..PROCESS_THREADS).find(|&n|p.threads[n].is_none()||p.threads[n].is_some_and(|t|t.state==State::Exited)){
                    if let Some(next)=self.next.checked_add(1){
                        let tid=self.next;
                        if !p.space.linux_copy_out(r[3],&tid.to_le_bytes()){(-14i64)as u64}
                        else{
                            self.next=next;
                            let parent=p.threads[j].unwrap();
                            let mut child=Thread::new(slot,0);
                            child.frame=parent.frame;child.fx=parent.fx;
                            child.frame.r[0]=0;child.frame.r[18]=r[4];
                            child.linux_fs=r[7];child.linux_tid=tid;
                            child.linux_sigmask=parent.linux_sigmask;child.linux_clear_tid=r[9];
                            p.threads[slot]=Some(child);
                            serial::metric("H5K: JSC_PTHREAD_CREATED=",tid as u64);
                            tid as u64
                        }
                    }else{(-11i64)as u64}
                }else{(-11i64)as u64}
            },
            56=>{ // constrained clone: one secondary thread, shared VM, explicit TLS
                if j!=0||p.threads[1].is_some()||r[5]!=0xd0f00||r[3]!=0||r[9]!=0||r[4]%16!=0||r[4]<16||
                    p.space.linux_region_range(r[4]-16,16,true).is_none()||p.space.linux_region_range(r[7],8,false).is_none(){(-22i64)as u64}
                else if let Some(next)=self.next.checked_add(1){
                    let tid=self.next;self.next=next;
                    let mut child=Thread::new(1,0);
                    child.frame=p.threads[0].unwrap().frame;
                    child.fx=p.threads[0].unwrap().fx;
                    child.frame.r[0]=0;child.frame.r[18]=r[4];
                    child.linux_fs=r[7];child.linux_tid=tid;child.linux_sigmask=p.threads[0].unwrap().linux_sigmask;
                    p.threads[1]=Some(child);tid as u64
                }else{(-11i64)as u64}
            },
            1 if (7..11).contains(&r[5])=>{
                let slot=(r[5]-7)as usize;
                if let Some(v)=p.linux_events[slot]{
                    if r[3]<8{(-22i64)as u64}
                    else{
                        let mut b=[0u8;8];
                        if !p.space.linux_copy_in(r[4],&mut b){(-14i64)as u64}
                        else{
                            let add=u64::from_le_bytes(b);
                            if add==u64::MAX{(-22i64)as u64}
                            else if let Some(sum)=v.checked_add(add).filter(|&sum|sum<u64::MAX){
                                p.linux_events[slot]=Some(sum);8
                            }else{(-11i64)as u64}
                        }
                    }
                }else{(-9i64)as u64}
            },
            1=>{ // write(fd,buf,count)
                if !matches!(r[5],1|2){(-9i64)as u64}
                else if r[3]>256{(-22i64)as u64}
                else{
                    let n=r[3]as usize;
                    let mut bytes=[0u8;256];
                    if !p.space.linux_copy_in(r[4],&mut bytes[..n]){(-14i64)as u64}
                    else if p.file.len()+n>256||p.file.try_reserve(n).is_err(){(-28i64)as u64}
                    else{p.file.extend_from_slice(&bytes[..n]);n as u64}
                }
            },
            _=>(-38i64)as u64,
        };
        if p.jsc.is_some(){serial::metric("H5K: JSC_RETURN=",result);}
        p.threads[j].as_mut().unwrap().frame.r[0]=result;
    }
    fn syscall(&mut self,i:usize,j:usize){
        let p=self.slots[i].as_ref().unwrap();let pid=p.pid;let r=p.threads[j].unwrap().frame.r;
        // Secondary thread has no IPC/broker, file or process authority.
        // Anonymous mapping is allowed only under its allocator lock.
        if p.program==Program::BrowserWorker&&((j!=0&&!matches!(r[0],1|2|3|6|8|9|17|18|21|22|23))||
            (matches!(r[0],17|18)&&(p.allocator_poisoned||
                ((j!=0||p.threads[1].is_some())&&p.allocator_owner!=Some(j))))){
            self.slots[i].as_mut().unwrap().threads[j].as_mut().unwrap().frame.r[0]=ERR;
            return;
        }
        let mut result=ERR;match r[0]{
            1=>{let t=self.slots[i].as_mut().unwrap().threads[j].as_mut().unwrap();t.state=State::Exited;t.code=r[2];serial::metric("H5K: NATIVE_EXIT_PID=",pid as u64);serial::metric("H5K: NATIVE_EXIT_CODE=",r[2]);return;},
            2=>result=0,
            3=>{let t=self.slots[i].as_mut().unwrap().threads[j].as_mut().unwrap();t.due=platform::ticks().saturating_add(r[2].clamp(1,6000));t.state=State::Sleeping;result=0;},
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
            _=>{}
        }
        self.slots[i].as_mut().unwrap().threads[j].as_mut().unwrap().frame.r[0]=result;
    }
}
pub fn logical_cpus()->u32{unsafe{let max=__cpuid(0).eax;if max>=0xb{let b=core::arch::x86_64::__cpuid_count(0xb,1);if b.ebx!=0{return b.ebx&0xffff;}}let b=__cpuid(1);if b.edx&(1<<28)!=0{((b.ebx>>16)&255).max(1)}else{1}}}
pub fn self_test()->bool{
    serial::metric("H5K: NATIVE_CPU_PRESENTED=",logical_cpus()as u64);serial::metric("H5K: NATIVE_CPU_ACTIVE=",1);
    let test=||->Option<()>{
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
        let linux=r.spawn(Program::LinuxElf,0,&[])?;
        for _ in 0..50{if !r.run_one(){platform::wait_tick();}if r.info().iter().any(|v|v.pid==linux&&matches!(v.state,State::Exited|State::Faulted)){break;}}
        let info=r.info().into_iter().find(|v|v.pid==linux)?;
        let lp=r.slots[r.index(linux)?].as_ref()?;
        if info.state!=State::Exited||info.code!=42||lp.file.as_slice()!=b"Hi5Linux ABI\n"||lp.threads[0]?.frame.r[16]!=0x23{
            serial::metric("H5K: HLR_EXIT_FAILURE=",info.code);return None;
        }
        if !r.terminate(linux){return None;}
        serial::line("H5K: HLR_LINUX_SYSCALL_CPL3_OK");
        let dynpid=r.spawn(Program::LinuxElf,0,&[])?;
        {
            let slot=r.index(dynpid)?;
            let p=r.slots[slot].as_mut()?;
            let entry=p.space.hlr_dynamic()?;
            let stack=p.space.linux_stack(entry)?;
            p.threads[0].as_mut()?.frame=Frame::new(entry,stack,0);
        }
        for _ in 0..50{if !r.run_one(){platform::wait_tick();}if r.info().iter().any(|v|v.pid==dynpid&&matches!(v.state,State::Exited|State::Faulted)){break;}}
        let di=r.info().into_iter().find(|v|v.pid==dynpid)?;
        if di.state!=State::Exited||di.code!=42{serial::metric("H5K: HLR_DYNAMIC_FAILURE=",di.code);return None;}
        if !r.terminate(dynpid){return None;}
        serial::line("H5K: HLR_ELF_PIE_SHARED_CPL3_OK");
        let mempid=r.spawn(Program::LinuxElf,0,&[])?;
        {
            let image=crate::native_elf::parse(crate::native_elf::HLR_MEMORY)?;
            let slot=r.index(mempid)?;
            let p=r.slots[slot].as_mut()?;
            if image.code_mem>PAGE||image.data_mem>PAGE{return None;}
            unsafe{ptr::write_bytes(p.space.p.add(4*PAGE),0,PAGE);ptr::copy_nonoverlapping(image.code.as_ptr(),p.space.p.add(4*PAGE),image.code.len());}
            let stack=p.space.linux_stack(image.entry)?;
            p.threads[0].as_mut()?.frame=Frame::new(image.entry,stack,0);
        }
        for _ in 0..3000{if !r.run_one(){platform::wait_tick();}if r.info().iter().any(|v|v.pid==mempid&&matches!(v.state,State::Exited|State::Faulted)){break;}}
        let mi=r.info().into_iter().find(|v|v.pid==mempid)?;
        let mp=r.slots[r.index(mempid)?].as_ref()?;
        if mi.state!=State::Exited||mi.code!=42||mi.threads!=2||mp.threads[1]?.state!=State::Exited||
            mp.threads[0]?.linux_fs==mp.threads[1]?.linux_fs{
            serial::metric("H5K: HLR_MEMORY_THREAD_FAILURE=",mi.code);return None;
        }
        if !r.terminate(mempid){return None;}
        serial::line("H5K: HLR_MEMORY_THREAD_TLS_CPL3_OK");
        let svc=r.spawn(Program::LinuxElf,0,&[])?;
        {
            let image=crate::native_elf::parse(crate::native_elf::HLR_SERVICES)?;
            let slot=r.index(svc)?;
            let p=r.slots[slot].as_mut()?;
            if image.code_mem>PAGE||image.data_mem>PAGE{return None;}
            unsafe{ptr::write_bytes(p.space.p.add(4*PAGE),0,PAGE);ptr::copy_nonoverlapping(image.code.as_ptr(),p.space.p.add(4*PAGE),image.code.len());}
            let stack=p.space.linux_stack(image.entry)?;
            p.threads[0].as_mut()?.frame=Frame::new(image.entry,stack,0);
        }
        for _ in 0..500{if !r.run_one(){platform::wait_tick();}if r.info().iter().any(|v|v.pid==svc&&matches!(v.state,State::Exited|State::Faulted)){break;}}
        let si=r.info().into_iter().find(|v|v.pid==svc)?;
        let sp=r.slots[r.index(svc)?].as_ref()?;
        if si.state!=State::Exited||si.code!=42||sp.linux_wakes!=1||sp.linux_fds.iter().any(|fd|fd.is_some()){
            serial::metric("H5K: HLR_SERVICES_FAILURE=",si.code);serial::metric("H5K: HLR_FUTEX_WAKES=",sp.linux_wakes);return None;
        }
        if !r.terminate(svc){return None;}
        serial::line("H5K: HLR_FILE_FUTEX_CLOCK_CPL3_OK");
        // musl uses AT_RANDOM for its stack guard. Reject launch rather than
        // substituting predictable values on the no-entropy qualification CPU.
        let image=crate::native_elf::hlr_static(crate::native_elf::HLR_MUSL)?;
        let mut entropy=[0u8;16];
        if crate::security::entropy_status()==0{
            if crate::security::random(&mut entropy)||entropy!=[0;16]{return None;}
            serial::line("H5K: HLR_MUSL_ENTROPY_BLOCKED");
        }else{
            if !crate::security::random(&mut entropy){return None;}
            let libc=r.spawn(Program::LinuxElf,0,&[])?;
            {
                let slot=r.index(libc)?;
                let p=r.slots[slot].as_mut()?;
                let stack=p.space.hlr_musl(&image,&entropy)?;
                p.threads[0].as_mut()?.frame=Frame::new(image.entry,stack,0);
            }
            entropy.fill(0);
            for _ in 0..400{if !r.run_one(){platform::wait_tick();}if r.info().iter().any(|v|v.pid==libc&&matches!(v.state,State::Exited|State::Faulted)){break;}}
            let li=r.info().into_iter().find(|v|v.pid==libc)?;
            let lp=r.slots[r.index(libc)?].as_ref()?;
            if li.state!=State::Exited||li.code!=42||lp.file.as_slice()!=b"Hi5OS genuine musl\n"||lp.threads[0]?.linux_fs==0||lp.linux_events.iter().any(|v|v.is_some())||lp.linux_fds.iter().any(|v|v.is_some())||lp.space.regions.iter().any(|v|v.is_some()){
                serial::metric("H5K: HLR_MUSL_FAILURE=",li.code);return None;
            }
            if !r.terminate(libc){return None;}
            serial::line("H5K: HLR_MUSL_CPL3_OK");
            serial::line("H5K: HLR_MUSL_FILEMAP_EVENT_CPL3_OK");
        }
        serial::line("H5K: HLR_MUSL_POLICY_OK");
        let glibc_image=crate::native_elf::hlr_glibc(crate::native_elf::HLR_GLIBC)?;
        if crate::security::entropy_status()==0{
            serial::line("H5K: HLR_GLIBC_ENTROPY_BLOCKED");
        }else{
            let mut entropy=[0u8;16];
            if !crate::security::random(&mut entropy){return None;}
            let glibc=r.spawn(Program::LinuxElf,0,&[])?;
            {
                let slot=r.index(glibc)?;
                let (space,stack)=Space::hlr_glibc(&glibc_image,&entropy)?;
                let p=r.slots[slot].as_mut()?;
                p.space=space;
                p.threads[0].as_mut()?.frame=Frame::new(glibc_image.entry,stack,0);
            }
            entropy.fill(0);
            for _ in 0..500{if !r.run_one(){platform::wait_tick();}if r.info().iter().any(|v|v.pid==glibc&&matches!(v.state,State::Exited|State::Faulted)){break;}}
            let gi=r.info().into_iter().find(|v|v.pid==glibc)?;
            let gp=r.slots[r.index(glibc)?].as_ref()?;
            if gi.state!=State::Exited||gi.code!=42||gp.file.as_slice()!=b"Hi5OS genuine glibc\n"||gp.threads[0]?.linux_fs==0||!gp.space.linux_relro_sealed||gp.space.linux_brk<=HLR_GLIBC_BRK{
                serial::metric("H5K: HLR_GLIBC_FAILURE=",gi.code);
                serial::metric("H5K: HLR_GLIBC_BRK=",gp.space.linux_brk);
                serial::metric("H5K: HLR_GLIBC_RELRO=",gp.space.linux_relro_sealed as u64);
                return None;
            }
            if !r.terminate(glibc){return None;}
            serial::line("H5K: HLR_GLIBC_STATIC_PIE_CPL3_OK");
        }
        serial::line("H5K: HLR_GLIBC_POLICY_OK");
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
            let image=crate::native_elf::parse_worker(crate::native_elf::WORKER_FIXTURE)?;
            for n in 0..image.ro_mem.div_ceil(PAGE){let v=crate::native_elf::WORKER_RX_PAGES+n;let pte=unsafe{s.table(3).add(v).read()};if pte&(7|NX)!=(5|NX){return None;}}
            if !p.allocator_poisoned||p.allocator_owner.is_some(){return None;}
            if s.arena.is_some()||s.regions.iter().any(|a|a.is_some())||s.anonymous_bytes()!=0{return None;}
            for pd in 1..=region_pd(REGION_SLOTS-1)+4{if unsafe{s.table(2).add(pd).read()}!=0{return None;}}
            for page in WORKER_CHILD_VPAGE-1..=WORKER_CHILD_VPAGE+WORKER_CHILD_STACK_PAGES{if unsafe{s.table(3).add(page).read()}!=0{return None;}}
            if !(0..WORKER_CHILD_STACK_PAGES*PAGE).all(|n|unsafe{s.p.add(WORKER_CHILD_STACK*PAGE+n).read()}==0){return None;}
            for slot in 0..THREADS{
                for page in worker_tls_vpage(slot)-1..=worker_tls_vpage(slot)+1{if unsafe{s.table(3).add(page).read()}!=0{return None;}}
                if !(0..PAGE).all(|n|unsafe{s.p.add((WORKER_TLS_PHYS+slot)*PAGE+n).read()}==0){return None;}
            }
        }
        serial::line("H5K: BROWSER_WORKER_MULTI_MAP_OK");
        serial::line("H5K: BROWSER_WORKER_LIBC_OK");
        serial::line("H5K: WPE_NATIVE_CPP_RO_ABI_OK");
        serial::line("H5K: BROWSER_WORKER_THREAD_JOIN_OK");
        serial::line("H5K: BROWSER_WORKER_ALLOCATOR_LOCK_OK");
        serial::line("H5K: BROWSER_WORKER_TLS_OK");
        let reply=r.worker_take(worker)?;if reply.len()!=request.len()||!reply.iter().zip(&request).all(|(&a,&b)|a==b^0xa5)||r.worker_take(worker).is_some(){return None;}
        if !r.terminate(worker){return None;}
        serial::metric("H5K: BROWSER_WORKER_IPC_BYTES=",reply.len()as u64);serial::line("H5K: BROWSER_WORKER_IPC_OK");
        serial::line("H5K: BROWSER_WORKER_NATIVE_ABI_OK");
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
    };let passed=test().is_some();if passed{hlr_jsc::attempt();}passed
}

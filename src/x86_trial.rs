//! First native x86 compatibility-mode trial. Only the embedded, approved fixture.
//! Isolated low window, no arbitrary PE execution, no process/sandbox claim.
use crate::{cpu,memory,pe32,platform,serial};
use core::{arch::{asm,global_asm,x86_64::__cpuid},ptr};
const WINDOW:usize=0x1000000;
const PAGE_COUNT:usize=WINDOW/4096;
const TEB:usize=0x1c1000;
const PEB:usize=0x1c2000;
const STACK:usize=0x1d0000;
const TOP:usize=0x1e0000;
const TEST:usize=pe32::SHIM+0x800;
const NX:u64=1<<63;
const FIXTURE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-runtime.exe");
static mut BASE:u64=0;
static mut PT:[platform::Table;8]=[const {platform::Table([0;512])};8];
#[repr(C,align(16))]struct Fx([u8;512]);
#[no_mangle]static mut H5_X86_HOST_FX:Fx=Fx([0;512]);
#[no_mangle]static mut H5_X86_GUEST_FX:Fx=Fx([0;512]);
#[no_mangle]static mut H5_X86_ACTIVE:u64=0;
#[no_mangle]static mut H5_X86_STATUS:u64=0;
#[no_mangle]static mut H5_X86_BUDGET:u64=0;
#[no_mangle]static mut H5_X86_RSP:u64=0;
#[no_mangle]static mut H5_X86_FAULT:u64=0;
#[no_mangle]static mut H5_X86_RIP:u64=0;
static mut EXIT:u32=0;
const API_COUNT:usize=154; // 153 public entries plus private action-return gate
const ONCE_API:usize=152;
const ONCE_GATE_ID:u32=0xf00;
const ONCE_GATE:usize=pe32::SHIM+0xf00;
#[derive(Clone,Copy)]
struct OncePending{once:u32,output:u32,sp:u64,caller:u32}
static mut ONCE_PENDING:Option<OncePending>=None;
const MSI_RETURN:usize=79;
const CHROME_TRAPS:usize=0x1c6000;
const CHROME_ID:u32=0x1000;
static mut CHROME_ENTRY_ACTIVE:bool=false;
static mut MANUAL_INSTALL:bool=false;
static mut CHROME_REPORT:Option<alloc::string::String>=None;
static mut STARTUP_FIXTURE:bool=false;
// Process-local top-level exception filter; registration only, no SEH dispatch.
static mut STARTUP_EXCEPTION_FILTER:u32=0;
static mut PROCESS_HEAP:crate::pe32_heap::Heap=crate::pe32_heap::Heap::new();
static mut ENV_BLOCKS:[u32;8]=[0;8];
static mut BUILTIN_MODULES:crate::pe32_modules::Modules=crate::pe32_modules::Modules::new();
static mut DYNAMIC_API:[bool;API_COUNT]=[false;API_COUNT];
static mut DYNAMIC_BLOCK:Option<usize>=None;
const PROCESS_DATA:usize=0x1c8000;
// Dedicated startup-only pages below the guarded stack; no dynamic VM overlap.
const STATIC_TLS_VECTOR:usize=0x1c9000;
const STATIC_TLS_DATA:usize=0x1ca000;
const STATIC_TLS_GATE:usize=0x1cf000;
const STATIC_TLS_LIMIT:usize=STATIC_TLS_GATE-STATIC_TLS_DATA;
const STATIC_TLS_DONE:usize=STATIC_TLS_VECTOR+0x100;
const PROCESS_PATH:&[u8]=b"C:\\Installer.exe";
const PROCESS_COMMAND:&[u8]=b"\"C:\\Installer.exe\"";
const PROCESS_ENV:&[u8]=b"SystemRoot=C:\\Windows\0TEMP=C:\\Temp\0TMP=C:\\Temp\0\0";
static mut SPARSE_VM_FIXTURE:bool=false;
static mut CHROME_BLOCK:usize=usize::MAX;
static mut CHROME_CALLER:u32=0;
static mut CHROME_SERVICED:[u32;API_COUNT]=[0;API_COUNT];
static mut CRITICAL:crate::pe32_critical::Table=crate::pe32_critical::Table::new();
static mut CRITICAL_WAIT:[u32;THREADS]=[0;THREADS];
static mut CRITICAL_WAKES:u32=0;
static mut SRW:crate::pe32_srw::Table=crate::pe32_srw::Table::new();
static mut SRW_WAIT:[Option<(u32,bool)>;THREADS]=[None;THREADS];
static mut SRW_WAKES:u32=0;
static mut FLS:crate::pe32_fls::Table=crate::pe32_fls::Table::new();
const _:()=assert!(THREADS==crate::pe32_fls::CONTEXTS);
static mut MSI_SESSION:Option<crate::msi_native::Session>=None;
static mut MSI_RETURNED:bool=false;
const SYNC_STACK_BYTES:[u8;11]=[16,16,4,4,12,12,4,16,16,12,16];
const PROCESS_STACK_BYTES:[u8;5]=[40,40,0,8,4];
#[no_mangle]static mut H5_X86_PROCESS_ACTIVE:u64=0;
const THREAD_STACK_BYTES:[u8;7]=[24,4,8,8,4,0,4];
#[no_mangle]static mut H5_X86_THREADS_ACTIVE:u64=0;
static mut IO_ACTIVE:bool=false;
#[no_mangle]static mut H5_X86_SPARSE_ACTIVE:u64=0;
static mut REG:Option<crate::live_registry::Session>=None;
static mut CALLS:[u32;API_COUNT]=[0;API_COUNT];
static mut TLS_MASK:u32=0;
static mut MODULE:Option<pe32::Image>=None;
const DLL:&[u8]=include_bytes!("../target/hi5-fixture/h5x86.dll");
const MULTI:&[u8]=include_bytes!("../target/hi5-fixture/pe32-modules.exe");
const TLS_SLOTS:usize=TEB+0xe10;
global_asm!(r#"
.text
.global h5_x86_enter
h5_x86_enter:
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
    mov ax,ds
    movzx eax,ax
    push rax
    mov ax,es
    movzx eax,ax
    push rax
    mov ax,fs
    movzx eax,ax
    push rax
    mov ax,gs
    movzx eax,ax
    push rax
    fxsave64 [rip+H5_X86_HOST_FX]
    mov [rip+H5_X86_RSP],rsp
    mov ax,0x1b
    mov ds,ax
    mov es,ax
    mov ax,0x43
    mov fs,ax
    xor eax,eax
    mov gs,ax
    fxrstor64 [rip+H5_X86_GUEST_FX]
    push 0x1b
    push rdx
    push 0x202
    push 0x3b
    push rcx
    xor eax,eax
    xor ebx,ebx
    xor ecx,ecx
    xor edx,edx
    xor esi,esi
    xor edi,edi
    xor ebp,ebp
    xor r8d,r8d
    xor r9d,r9d
    xor r10d,r10d
    xor r11d,r11d
    xor r12d,r12d
    xor r13d,r13d
    xor r14d,r14d
    xor r15d,r15d
    iretq
.global h5_x86_return
h5_x86_return:
    cli
    cld
    mov rsp,[rip+H5_X86_RSP]
    fxrstor64 [rip+H5_X86_HOST_FX]
    pop rax
    mov gs,ax
    pop rax
    mov fs,ax
    pop rax
    mov es,ax
    pop rax
    mov ds,ax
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
.global h5_x86_page_fault
h5_x86_page_fault:
    cmp qword ptr [rip+H5_X86_SPARSE_ACTIVE],1
    jne h5_x86_fault_error
    cmp qword ptr [rsp+16],0x3b
    jne h5_x86_fault_error
    cld
    fxsave64 [rip+H5_X86_GUEST_FX]
    push rax
    push rcx
    push rdx
    push r8
    push r9
    push r10
    push r11
    mov rcx,cr2
    mov rdx,[rsp+56]
    sub rsp,40
    call h5_x86_sparse_fault
    add rsp,40
    test eax,eax
    jz h5_x86_sparse_reject
    fxrstor64 [rip+H5_X86_GUEST_FX]
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdx
    pop rcx
    pop rax
    add rsp,8
    iretq
h5_x86_sparse_reject:
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdx
    pop rcx
    pop rax
    jmp h5_x86_fault_error
.global h5_x86_fault_error
h5_x86_fault_error:
    test byte ptr [rsp+16],3
    jz h5_bad
    mov rax,[rsp+8]
    mov [rip+H5_X86_RIP],rax
    mov rax,cr2
    mov [rip+H5_X86_FAULT],rax
    mov qword ptr [rip+H5_X86_STATUS],2
    jmp h5_x86_return
.global h5_x86_fault_noerror
h5_x86_fault_noerror:
    test byte ptr [rsp+8],3
    jz h5_bad
    mov rax,[rsp]
    mov [rip+H5_X86_RIP],rax
    mov qword ptr [rip+H5_X86_STATUS],2
    jmp h5_x86_return
.global h5_x86_timer
h5_x86_timer:
    dec qword ptr [rip+H5_X86_BUDGET]
    jnz h5_x86_timer_resume
    mov qword ptr [rip+H5_X86_STATUS],3
    jmp h5_x86_return
h5_x86_timer_resume:
    iretq
.global h5_x86_sys
h5_x86_sys:
    cmp qword ptr [rip+H5_X86_ACTIVE],1
    jne h5_trial_fault_noerror
    cmp qword ptr [rsp+8],0x3b
    jne h5_x86_fault_noerror
    cmp qword ptr [rip+H5_X86_PROCESS_ACTIVE],1
    je h5_x86_thread_sys
    cmp qword ptr [rip+H5_X86_THREADS_ACTIVE],1
    je h5_x86_thread_sys
    cld
    fxsave64 [rip+H5_X86_GUEST_FX]
    push rax
    mov ecx,eax
    mov rdx,[rsp+32]
    mov r8,[rsp+8]
    lea r9,[rsp+8]
    sub rsp,32
    call h5_x86_dispatch_frame
    add rsp,40
    cmp qword ptr [rip+H5_X86_STATUS],0
    jne h5_x86_return
    fxrstor64 [rip+H5_X86_GUEST_FX]
    iretq
h5_x86_thread_sys:
    cld
    fxsave64 [rip+H5_X86_GUEST_FX]
    push rax
    push rbx
    push rcx
    push rdx
    push rsi
    push rdi
    push rbp
    mov rcx,rsp
    sub rsp,32
    call h5_x86_thread_dispatch
    add rsp,32
    cmp qword ptr [rip+H5_X86_STATUS],0
    jne h5_x86_return
    mov ax,0x43
    mov fs,ax
    fxrstor64 [rip+H5_X86_GUEST_FX]
    pop rbp
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rbx
    pop rax
    iretq
"#);
extern "efiapi"{fn h5_x86_enter(ip:u64,sp:u64);fn h5_x86_sys();}
pub(crate) const VECTOR:usize=131; // INT 83h, distinct from native INT 82h and x64 Win32 INT 81h
pub(crate) unsafe fn install_gate(){platform::gate(VECTOR,h5_x86_sys as usize,0xee);}
pub(crate) unsafe fn gate_ok()->bool{platform::gate_matches(VECTOR,h5_x86_sys as usize,0xee)}
pub fn reserve(a:&mut memory::Allocator){unsafe{BASE=a.reserve_x86_window().unwrap_or(0);}}
unsafe fn msr(n:u32)->u64{let a:u32;let d:u32;asm!("rdmsr",in("ecx")n,out("eax")a,out("edx")d,options(nostack));(d as u64)<<32|a as u64}
unsafe fn wrmsr(n:u32,v:u64){asm!("wrmsr",in("ecx")n,in("eax")v as u32,in("edx")(v>>32)as u32,options(nostack));}
unsafe fn put(off:usize,v:u32){ptr::write_unaligned((BASE+off as u64)as *mut u32,v);}
unsafe fn read(off:usize)->u32{ptr::read_unaligned((BASE+off as u64)as *const u32)}
unsafe fn stack_arg(sp:u64,n:usize)->Option<u32>{let off=sp.checked_sub(BASE)? as usize;let p=off.checked_add(n*4)?;let(lo,hi)=thread_stack(current_thread());if off<lo||p.checked_add(4)?>hi{return None;}Some(read(p))}
// Shared implementation: all output is limited to validated guest writable pages.
// Chrome's sparse high-image data is not yet supported as an API output buffer.
unsafe fn processor_feature(id:u32)->bool{
    use core::arch::x86_64::__cpuid_count;
    let max=__cpuid(0).eax;let basic=__cpuid(1);
    let ext=if __cpuid(0x80000000).eax>=0x80000001{__cpuid(0x80000001).edx}else{0};
    let (ebx,ecx)=if max>=7{let v=__cpuid_count(7,0);(v.ebx,v.ecx)}else{(0,0)};
    let cr0:u64;let cr4:u64;
    asm!("mov {},cr0",out(reg)cr0,options(nomem,nostack,preserves_flags));
    asm!("mov {},cr4",out(reg)cr4,options(nomem,nostack,preserves_flags));
    // FXSAVE records the processor MXCSR_MASK in the current saved guest state.
    let mask=ptr::read_unaligned(ptr::addr_of!(H5_X86_GUEST_FX.0).cast::<u8>().add(28).cast::<u32>());
    let f=crate::pe32_startup::Features{edx:basic.edx,ecx:basic.ecx,ext_edx:ext,leaf7_ebx:ebx,leaf7_ecx:ecx,
        cr0,cr4,efer:msr(0xc0000080),mxcsr_mask:if mask==0{0xffbf}else{mask}};
    f.present(id)
}
unsafe fn startup_writable(a:u32,n:usize)->Option<*mut u8>{
    guest_ptr(a,n,true).or_else(||if CHROME_ENTRY_ACTIVE||SPARSE_VM_FIXTURE{crate::pe32_sparse::chrome_writable(a,n)}else{None})
}
unsafe fn critical_mirror(p:*mut u8,e:crate::pe32_critical::Entry){
    for(i,v)in e.words().iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<u32>(),*v);}
}
unsafe fn critical_call(id:usize,sp:u64)->Result<u32,u32>{
    if H5_X86_PROCESS_ACTIVE==1{return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    if a%4!=0{return Err(87);}
    let spin=if matches!(id,86|87){stack_arg(sp,2).ok_or(87u32)?}else{0};
    let flags=if id==87{stack_arg(sp,3).ok_or(87u32)?}else{0};
    let p=startup_writable(a,crate::pe32_critical::BYTES).ok_or(87u32)?;
    let tid=(current_thread()+1)as u32;
    match id{
        85..=87=>{
            let e=match CRITICAL.init(a,spin,flags){
                Ok(e)=>e,
                Err(e)=>{
                    if CHROME_ENTRY_ACTIVE{serial::metric("H5K: CHROME_CRITICAL_INIT_ERROR=",e as u64);serial::metric("H5K: CHROME_CRITICAL_ACTIVE=",CRITICAL.active()as u64);}
                    return Err(e);
                }
            };
            critical_mirror(p,e);Ok(if id==85{0}else{1})
        },
        88|89=>match CRITICAL.enter(a,tid)?{
            Some(e)=>{critical_mirror(p,e);Ok(if id==88{0}else{1})},
            None=>if id==89{Ok(0)}else{Err(1131)}
        },
        90=>{
            let e=CRITICAL.leave(a,tid)?;critical_mirror(p,e);
            if e.owner==0&&H5_X86_THREADS_ACTIVE==1{
                if let Some(i)=(0..THREADS).find(|&i|CRITICAL_WAIT[i]==a&&TH[i].state==WAITING){
                    let e=CRITICAL.enter(a,(i+1)as u32)?.ok_or(1131u32)?;
                    critical_mirror(p,e);CRITICAL_WAIT[i]=0;TH[i].state=READY;TH[i].regs[6]=0;CRITICAL_WAKES+=1;
                }
            }Ok(0)
        },
        91=>{CRITICAL.delete(a)?;ptr::write_bytes(p,0,crate::pe32_critical::BYTES);Ok(0)},
        _=>Err(120)
    }
}
unsafe fn srw_call(id:usize,sp:u64)->Result<u32,u32>{
    if H5_X86_PROCESS_ACTIVE==1{return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    if a==0||a%4!=0{return Err(87);}
    let p=startup_writable(a,4).ok_or(87u32)?.cast::<u32>();
    let tid=(current_thread()+1)as u8;
    let word=ptr::read_unaligned(p);
    match id{
        116=>{SRW.init(a)?;ptr::write_unaligned(p,0);Ok(0)},
        117..=120=>{
            let exclusive=matches!(id,117|119);let try_only=matches!(id,119|120);
            match SRW.acquire(a,word,tid,exclusive)?{
                Some(v)=>{ptr::write_unaligned(p,v);Ok(if try_only{1}else{0})},
                None=>if try_only{Ok(0)}else{Err(1131)}
            }
        },
        121|122=>{
            let mut v=SRW.release(a,word,tid,id==121)?;
            ptr::write_unaligned(p,v);
            // Cooperative transfer: only genuine suspended API callers can wake.
            if H5_X86_THREADS_ACTIVE==1{
                for i in 0..THREADS{
                    if let Some((addr,exclusive))=SRW_WAIT[i]{
                        if addr!=a||TH[i].state!=WAITING{continue;}
                        if let Some(next)=SRW.acquire(a,v,(i+1)as u8,exclusive)?{
                            v=next;ptr::write_unaligned(p,v);
                            SRW_WAIT[i]=None;TH[i].state=READY;TH[i].regs[6]=0;SRW_WAKES+=1;
                        }
                    }
                }
            }Ok(0)
        },
        _=>Err(120)
    }
}
unsafe fn fls_callback_valid(a:u32)->bool{
    if a==0{return true;}
    if CHROME_ENTRY_ACTIVE{return crate::pe32_sparse::chrome_executable(a as u64);}
    let Some(off)=(a as u64).checked_sub(BASE).filter(|&o|o<pe32::IMAGE_LIMIT as u64)else{return false;};
    let e=ptr::addr_of!(PT).cast::<u64>().add(off as usize/4096).read();
    e&5==5&&e&NX==0
}
unsafe fn fls_call(id:usize,sp:u64)->Result<u32,u32>{
    if H5_X86_PROCESS_ACTIVE==1{return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    let context=current_thread();
    match id{
        92=>{if !fls_callback_valid(a){return Err(87);}let i=FLS.alloc(a)?;
            if CHROME_ENTRY_ACTIVE{serial::metric("H5K: CHROME_FLS_INDEX=",i as u64);serial::metric("H5K: CHROME_FLS_CALLBACK_REGISTERED=",u64::from(a!=0));}
            Ok(i)
        },
        93=>FLS.free(a).map(|_|1),
        94=>{let v=FLS.get(a,context)?;put(current_teb()+0x34,0);Ok(v)},
        114=>Ok(FLS.get(a,context).unwrap_or(0)), // no last-error modification
        95=>{let v=stack_arg(sp,2).ok_or(87u32)?;FLS.set(a,context,v).map(|_|1)},
        _=>Err(120)
    }
}
unsafe fn sparse_vm_call(id:usize,sp:u64)->Result<u32,u32>{
    let a=stack_arg(sp,1).ok_or(87u32)?;
    let b=stack_arg(sp,2).ok_or(87u32)?;
    let c=stack_arg(sp,3).ok_or(87u32)?;
    if id==31{
        let d=stack_arg(sp,4).ok_or(87u32)?;
        if CHROME_ENTRY_ACTIVE{
            serial::metric("H5K: CHROME_VM_PROTECT_RVA=", (a as u64).wrapping_sub(crate::pe32_sparse::base()));
            serial::metric("H5K: CHROME_VM_PROTECT_SIZE=",b as u64);
            serial::metric("H5K: CHROME_VM_PROTECT_REQUEST=",c as u64);
        }
        let out=startup_writable(d,4).ok_or(87u32)?;
        crate::pe32_sparse::vm_protect(a,b,c,out)
    }else{
        if c<28{return Err(87);}
        let out=startup_writable(b,28).ok_or(87u32)?;
        crate::pe32_sparse::vm_query(a,out,c)
    }
}
unsafe fn heap_base()->u32{(BASE+crate::pe32_heap::START as u64)as u32}
unsafe fn startup_enabled()->bool{CHROME_ENTRY_ACTIVE||STARTUP_FIXTURE}
unsafe fn setup_startup_data(image:&mut[u8]){
    STARTUP_EXCEPTION_FILTER=0;
    SYNC=SyncTable::new();
    use crate::pe32_heap as h;
    crate::x86_io::startup_vm_reset();
    PROCESS_HEAP=h::Heap::new();ENV_BLOCKS=[0;8];BUILTIN_MODULES=crate::pe32_modules::Modules::new();DYNAMIC_API=[false;API_COUNT];DYNAMIC_BLOCK=None;
    page(PROCESS_DATA,7|NX);
    image[PROCESS_DATA..PROCESS_DATA+PROCESS_COMMAND.len()].copy_from_slice(PROCESS_COMMAND);
    for(i,&v)in PROCESS_COMMAND.iter().enumerate(){image[PROCESS_DATA+256+i*2]=v;}
    put(PEB+0x18,h::HANDLE);
    for off in (h::START..h::START+h::SIZE).step_by(4096){page(off,7|NX);}
}
unsafe fn setup_static_tls(image:&mut[u8],data:&[u8])->Result<(),&'static str>{
    if data.is_empty()||data.len()>STATIC_TLS_LIMIT{return Err("PE32 initial TLS capacity");}
    page(STATIC_TLS_VECTOR,7|NX);
    for off in (STATIC_TLS_DATA..STATIC_TLS_DATA+data.len().div_ceil(4096)*4096).step_by(4096){page(off,7|NX);}
    image[STATIC_TLS_VECTOR..STATIC_TLS_VECTOR+4096].fill(0);
    image[STATIC_TLS_DATA..STATIC_TLS_DATA+data.len()].copy_from_slice(data);
    put(STATIC_TLS_VECTOR,(BASE+STATIC_TLS_DATA as u64)as u32);
    put(TEB+0x2c,(BASE+STATIC_TLS_VECTOR as u64)as u32);
    Ok(())
}
// Execute real process-attach callbacks using the x86 stdcall ABI, before entry.
// No arbitrary DLL/thread attach or exception unwinding is claimed.
unsafe fn tls_entry_gate(image:&mut[u8],base:u32,entry:u32,callbacks:&[u32])->Result<u64,&'static str>{
    if callbacks.len()>32{return Err("PE32 TLS callback limit");}
    let mut code=alloc::vec::Vec::<u8>::new();
    for &cb in callbacks{
        code.extend_from_slice(&[0x6a,0,0x6a,1,0x68]);code.extend_from_slice(&base.to_le_bytes());
        code.push(0xb8);code.extend_from_slice(&cb.to_le_bytes());code.extend_from_slice(&[0xff,0xd0]);
    }
    code.extend_from_slice(&[0xc7,0x05]);code.extend_from_slice(&((BASE+STATIC_TLS_DONE as u64)as u32).to_le_bytes());code.extend_from_slice(&1u32.to_le_bytes());
    code.push(0xb8);code.extend_from_slice(&entry.to_le_bytes());code.extend_from_slice(&[0xff,0xe0]);
    if code.len()>4096{return Err("PE32 TLS gate size");}
    image[STATIC_TLS_GATE..STATIC_TLS_GATE+code.len()].copy_from_slice(&code);page(STATIC_TLS_GATE,5);
    Ok(BASE+STATIC_TLS_GATE as u64)
}
unsafe fn heap_new(n:usize)->Result<u32,u32>{
    let off=PROCESS_HEAP.alloc(n)?;let a=heap_base()+off as u32;
    ptr::write_bytes(a as *mut u8,0,n.max(1));Ok(a)
}
unsafe fn heap_release(a:u32)->Result<(),u32>{
    let off=a.checked_sub(heap_base()).ok_or(87u32)? as usize;
    let len=PROCESS_HEAP.free(off)?;ptr::write_bytes(a as *mut u8,0,len);Ok(())
}
unsafe fn heap_call(id:usize,sp:u64)->Result<u32,u32>{
    use crate::pe32_heap as h;
    if !startup_enabled(){return Err(50);}
    if id==96{return Ok(h::HANDLE);}
    let handle=stack_arg(sp,1).ok_or(87u32)?;
    let flags=stack_arg(sp,2).ok_or(87u32)?;
    let a=stack_arg(sp,3).ok_or(87u32)?;
    if handle!=h::HANDLE{return Err(6);}
    let allowed=match id{97=>9,99=>0x19,_=>1};
    if flags&!allowed!=0{return Err(87);}
    match id{
        97=>heap_new(a as usize),
        98=>{if ENV_BLOCKS.contains(&a)&&a!=0{return Err(87);}heap_release(a)?;Ok(1)},
        99=>{
            if ENV_BLOCKS.contains(&a)&&a!=0{return Err(87);}
            let n=stack_arg(sp,4).ok_or(87u32)? as usize;
            let off=a.checked_sub(heap_base()).ok_or(87u32)? as usize;
            let (dest,previous,old_len,new_len)=PROCESS_HEAP.resize(off,n,flags&16!=0)?;
            let p=(heap_base()+dest as u32)as *mut u8;
            if dest!=off{
                ptr::write_bytes(p,0,new_len);
                ptr::copy_nonoverlapping(a as *const u8,p,previous.min(n));
                ptr::write_bytes(a as *mut u8,0,old_len);
            }else if n>previous{ptr::write_bytes(p.add(previous),0,n-previous);}
            else if old_len>new_len{ptr::write_bytes(p.add(new_len),0,old_len-new_len);}
            Ok(p as u32)
        },
        100=>PROCESS_HEAP.size(a.checked_sub(heap_base()).ok_or(87u32)? as usize).map(|n|n as u32),
        101=>if a==0{Ok(1)}else{PROCESS_HEAP.size(a.checked_sub(heap_base()).ok_or(87u32)? as usize).map(|_|1)},
        _=>Err(120)
    }
}
unsafe fn startup_read(a:u32,n:usize)->Option<*const u8>{
    guest_ptr(a,n,false).map(|p|p as *const u8).or_else(||if CHROME_ENTRY_ACTIVE{crate::pe32_sparse::chrome_readable(a,n)}else{None})
}
unsafe fn startup_name(a:u32,wide:bool,out:&mut[u8])->Option<usize>{
    let step=if wide{2}else{1};
    for i in 0..out.len(){
        let p=startup_read(a.checked_add((i*step)as u32)?,step)?;
        let v=if wide{ptr::read_unaligned(p.cast::<u16>())}else{*p as u16};
        if v==0{return Some(i);}
        if v>127{return None;}out[i]=v as u8;
    }None
}
unsafe fn process_startup_call(id:usize,sp:u64)->Result<u32,u32>{
    if !startup_enabled(){return Err(50);}
    let base=if CHROME_ENTRY_ACTIVE{crate::pe32_sparse::base()as u32}else{BASE as u32};
    match id{
        9|106=>{
            let a=stack_arg(sp,1).ok_or(87u32)?;
            if a==0{return Ok(base);}
            let mut name=[0u8;128];let n=startup_name(a,id==106,&mut name).ok_or(87u32)?;
            if name[..n].eq_ignore_ascii_case(PROCESS_PATH)||name[..n].eq_ignore_ascii_case(b"Installer.exe"){Ok(base)}else{BUILTIN_MODULES.handle(&name[..n])}
        },
        102|103=>Ok((BASE+PROCESS_DATA as u64+if id==103{256}else{0})as u32),
        104|105=>{
            let h=stack_arg(sp,1).ok_or(87u32)?;if h!=0&&h!=base{return Err(6);}
            let a=stack_arg(sp,2).ok_or(87u32)?;
            let cap=stack_arg(sp,3).ok_or(87u32)? as usize;
            if cap==0{return Err(122);}
            let wide=id==105;let n=PROCESS_PATH.len().min(cap-1);let step=if wide{2}else{1};
            let p=startup_writable(a,(n+1)*step).ok_or(87u32)?;
            for i in 0..=n{let v=if i<n{PROCESS_PATH[i]}else{0};if wide{ptr::write_unaligned(p.add(i*2).cast::<u16>(),v as u16);}else{*p.add(i)=v;}}
            if n<PROCESS_PATH.len(){put(current_teb()+0x34,122);Ok(cap as u32)}else{Ok(n as u32)}
        },
        107=>{
            let i=ENV_BLOCKS.iter().position(|&v|v==0).ok_or(8u32)?;
            let a=heap_new(PROCESS_ENV.len()*2)?;
            for(i,&b)in PROCESS_ENV.iter().enumerate(){ptr::write_unaligned((a as *mut u16).add(i),b as u16);}
            ENV_BLOCKS[i]=a;Ok(a)
        },
        108=>{
            let a=stack_arg(sp,1).ok_or(87u32)?;
            let i=ENV_BLOCKS.iter().position(|&v|v==a&&v!=0).ok_or(87u32)?;
            heap_release(a)?;ENV_BLOCKS[i]=0;Ok(1)
        },
        _=>Err(120)
    }
}
unsafe fn dynamic_module_call(id:usize,sp:u64)->Result<u32,u32>{
    if !startup_enabled(){return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    match id{
        109..=112=>{
            let mut name=[0u8;128];let n=startup_name(a,matches!(id,110|112),&mut name).ok_or(87u32)?;
            let flags=if id>=111{
                if stack_arg(sp,2).ok_or(87u32)?!=0{return Err(87);}
                stack_arg(sp,3).ok_or(87u32)?
            }else{0};
            let result=BUILTIN_MODULES.load(&name[..n],flags);
            if CHROME_ENTRY_ACTIVE{
                serial::line(&alloc::format!("H5K: CHROME_DLL_REQUEST|{}|{:#x}|{}",core::str::from_utf8(&name[..n]).unwrap_or("?"),flags,result.as_ref().map(|_|0).unwrap_or_else(|&e|e)));
            }
            result
        },
        113=>BUILTIN_MODULES.free(a).map(|_|1),
        10=>{
            let p=stack_arg(sp,2).ok_or(87u32)?;
            if p<=0xffff{return Err(127);}
            let mut name=[0u8;128];let n=startup_name(p,false,&mut name).ok_or(87u32)?;
            let symbol=core::str::from_utf8(&name[..n]).map_err(|_|87u32)?;
            let resolved=BUILTIN_MODULES.export(a,symbol);
            if CHROME_ENTRY_ACTIVE{
                serial::line(&alloc::format!("H5K: CHROME_DYNAMIC_EXPORT|{}|{}",symbol,resolved.as_ref().map(|_|0).unwrap_or_else(|&e|e)));
            }
            let (api,_)=resolved?;
            if api>=API_COUNT||api==79{return Err(127);}
            DYNAMIC_API[api]=true;
            Ok((BASE+(pe32::SHIM+api*16)as u64)as u32)
        },
        _=>Err(120)
    }
}
unsafe fn loader_error(id:usize,e:u32)->Option<u32>{
    // A missing optional DLL or export is a legitimate Win32 failure result.
    // Do not treat an absent required module as successfully loaded.
    if matches!(id,9|10|106|109..=113|147|148|149|150)&&matches!(e,6|8|87|126|127){
        put(current_teb()+0x34,e);Some(0)
    }else if id==151&&matches!(e,8|50|87|122){put(current_teb()+0x34,e);Some(0)}else if matches!(id,64..=67)&&matches!(e,6|8|50|87){put(current_teb()+0x34,e);Some(0)}else if id==54&&matches!(e,6|50|87){put(current_teb()+0x34,e);Some(u32::MAX)}else if id==37&&e==6{put(current_teb()+0x34,e);Some(0)}else if matches!(id,132..=136)&&matches!(e,87|122|1004|1113){put(current_teb()+0x34,e);Some(0)}else if matches!(id,62|63|123|124)&&matches!(e,6|87){put(current_teb()+0x34,e);Some(0)}else{None}
}
unsafe fn startup_io_ptr(a:u32,n:usize,w:bool)->Option<*mut u8>{
    if w{startup_writable(a,n)}else{startup_read(a,n).map(|p|p as *mut u8)}
}
struct StartupRegistryMem;
impl crate::live_registry::Memory for StartupRegistryMem{
    fn ptr(&self,a:u64,n:usize,w:bool)->Option<*mut u8>{unsafe{startup_io_ptr(u32::try_from(a).ok()?,n,w)}}
}
unsafe fn startup_vm_call(id:usize,sp:u64)->Result<u32,u32>{
    if !startup_enabled(){return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    if matches!(id,31|32)&&CHROME_ENTRY_ACTIVE&&!crate::x86_io::startup_vm_address(BASE as u32,a){
        return sparse_vm_call(id,sp);
    }
    let mut args=[0u32;7];
    for i in 0..crate::x86_io::STACK_BYTES[id-29]as usize/4{args[i]=stack_arg(sp,i+1).ok_or(87u32)?;}
    if CHROME_ENTRY_ACTIVE&&id==29{
        serial::metric("H5K: CHROME_VM_ALLOC_ADDRESS=",args[0]as u64);
        serial::metric("H5K: CHROME_VM_ALLOC_SIZE=",args[1]as u64);
        serial::metric("H5K: CHROME_VM_ALLOC_TYPE=",args[2]as u64);
        serial::metric("H5K: CHROME_VM_ALLOC_PROTECTION=",args[3]as u64);
    }
    let mut error=0u32;
    let v=crate::x86_io::dispatch(id as u32,&args,BASE as u32,startup_io_ptr,vm_page,|e|{error=e;put(current_teb()+0x34,e);});
    if CHROME_ENTRY_ACTIVE{
        serial::metric("H5K: CHROME_PRIVATE_VM_API=",id as u64);
        serial::metric("H5K: CHROME_PRIVATE_VM_RESULT=",v as u64);
        if id==29{
            serial::metric("H5K: CHROME_VM_ALLOC_RESULT=",v as u64);
            if v!=0{serial::line("H5K: CHROME_VM_ALLOC_SUCCESS");}
        }
        if error!=0{serial::metric("H5K: CHROME_PRIVATE_VM_ERROR=",error as u64);}
    }
    Ok(v)
}
unsafe fn startup_file_call(id:usize,sp:u64)->Result<u32,u32>{
    if !CHROME_ENTRY_ACTIVE{return Err(50);}
    let mut a=[0u32;7];for i in 0..crate::x86_io::STACK_BYTES[id-29]as usize/4{a[i]=stack_arg(sp,i+1).ok_or(87u32)?;}
    // File services are independent of the private VM allocation metadata.
    let v=crate::x86_io::dispatch(id as u32,&a,BASE as u32,startup_io_ptr,vm_page,|e|put(current_teb()+0x34,e));
    serial::metric("H5K: CHROME_FILE_API_ID=",id as u64);serial::metric("H5K: CHROME_FILE_API_RETURN=",v as u64);
    Ok(v)
}
unsafe fn startup_registry_call(id:usize,sp:u64)->Result<u32,u32>{
    if !CHROME_ENTRY_ACTIVE{return Err(50);}
    let k=id-11;let op=if k<16{k/2}else{k-8};let wide=k<16&&k%2==1;
    let mut args=[0u64;9];for i in 0..crate::live_registry::argc(op){args[i]=stack_arg(sp,i+1).ok_or(87u32)? as u64;}
    let s=REG.as_mut().ok_or(50u32)?;
    let v=crate::live_registry::call(s,&StartupRegistryMem,op,wide,4,&args);
    serial::metric("H5K: CHROME_REGISTRY_API_ID=",id as u64);serial::metric("H5K: CHROME_REGISTRY_API_RETURN=",v as u64);
    Ok(v)
}
unsafe fn process_prng(sp:u64)->Result<u32,u32>{
    if !startup_enabled(){return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    let n=stack_arg(sp,2).ok_or(87u32)? as usize;
    if n==0{return Ok(1);}
    if n>1024*1024{return Err(87);}
    let p=startup_writable(a,n).ok_or(87u32)?;
    // Use the existing qualified hardware-backed entropy service; no weak fallback.
    if !crate::security::random(core::slice::from_raw_parts_mut(p,n)){return Err(50);}
    if CHROME_ENTRY_ACTIVE{serial::metric("H5K: CHROME_PRNG_BYTES=",n as u64);}
    Ok(1)
}
// Describe this actual 32-bit compatibility process on the x86-64 kernel.
// Only the current process is admitted, not arbitrary Windows process handles.
unsafe fn architecture_call(id:usize,sp:u64)->Result<u32,u32>{
    if !startup_enabled(){return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    if matches!(id,62|63|123|124){
        if a!=SELF_PROCESS{return Err(6);}
        if id==63{return Ok(process_id());}
        let b=stack_arg(sp,2).ok_or(87u32)?;
        if id==124{
            let c=stack_arg(sp,3).ok_or(87u32)?;
            let proc=startup_writable(b,2).ok_or(87u32)?;
            let native=if c==0{None}else{
                if b.abs_diff(c)<2{return Err(87);}
                Some(startup_writable(c,2).ok_or(87u32)?)
            };
            ptr::write_unaligned(proc.cast::<u16>(),0x014c);
            if let Some(p)=native{ptr::write_unaligned(p.cast::<u16>(),0x8664);}
        }else{
            let p=startup_writable(b,4).ok_or(87u32)?;
            ptr::write_unaligned(p.cast::<u32>(),if id==62{259}else{1});
        }
        if CHROME_ENTRY_ACTIVE&&matches!(id,123|124){serial::line("H5K: CHROME_ARCH_X86_ON_X64_OK");}
        return Ok(1);
    }
    if !matches!(id,125|126){return Err(120);}
    let out=startup_writable(a,36).ok_or(87u32)?;
    let cpu=__cpuid(1).eax;
    let base_family=(cpu>>8)&15;
    let family=base_family+if base_family==15{(cpu>>20)&255}else{0};
    let model=((cpu>>4)&15)|if matches!(base_family,6|15){((cpu>>16)&15)<<4}else{0};
    let revision=(model<<8)|(cpu&15);
    // SYSTEM_INFO32: describe the schedulable compatibility CPU, 4 KiB
    // pages and the actual bounded private VirtualAlloc address range.
    let native=id==126;
    let words=[if native{9}else{0},4096,(BASE+0x600000)as u32,(BASE+WINDOW as u64-1)as u32,
        1,1,if native{8664}else{586},65536,(revision<<16)|family];
    for(i,&v)in words.iter().enumerate(){ptr::write_unaligned(out.add(i*4).cast::<u32>(),v);}
    if CHROME_ENTRY_ACTIVE{serial::metric("H5K: CHROME_SYSTEM_INFO_ARCH=",words[0]as u64);}
    Ok(0)
}
// The current controlled launcher supplies no inherited console, window
// overrides, desktop string, reserved CRT data, or inherited file handles.
// Reflect that launch contract in the exact 68-byte PE32 STARTUPINFO ABI.
unsafe fn launch_info_call(id:usize,sp:u64)->Result<u32,u32>{
    if !startup_enabled(){return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    match id{
        127|128=>{
            let p=startup_writable(a,68).ok_or(87u32)?;
            ptr::write_bytes(p,0,68);
            ptr::write_unaligned(p.cast::<u32>(),68);
            if CHROME_ENTRY_ACTIVE{serial::line("H5K: CHROME_STARTUP_INFO_OK");}
            Ok(0)
        },
        129=>{
            if matches!(a,0xfffffff6|0xfffffff5|0xfffffff4){
                // No associated standard stream in this isolated launcher.
                if CHROME_ENTRY_ACTIVE{serial::metric("H5K: CHROME_STD_HANDLE_ABSENT=",a as u64);}
                Ok(0)
            }else{
                put(current_teb()+0x34,87);Ok(u32::MAX)
            }
        },
        _=>Err(120)
    }
}

// PE32 NLS profile matches the existing native PE64 runtime: Windows-1252,
// OEM 437 and UTF-8. Other code pages and unsupported flags fail explicitly.
const CP437:[u16;128]=[0xc7,0xfc,0xe9,0xe2,0xe4,0xe0,0xe5,0xe7,0xea,0xeb,0xe8,0xef,0xee,0xec,0xc4,0xc5,0xc9,0xe6,0xc6,0xf4,0xf6,0xf2,0xfb,0xf9,0xff,0xd6,0xdc,0xa2,0xa3,0xa5,0x20a7,0x192,0xe1,0xed,0xf3,0xfa,0xf1,0xd1,0xaa,0xba,0xbf,0x2310,0xac,0xbd,0xbc,0xa1,0xab,0xbb,0x2591,0x2592,0x2593,0x2502,0x2524,0x2561,0x2562,0x2556,0x2555,0x2563,0x2551,0x2557,0x255d,0x255c,0x255b,0x2510,0x2514,0x2534,0x252c,0x251c,0x2500,0x253c,0x255e,0x255f,0x255a,0x2554,0x2569,0x2566,0x2560,0x2550,0x256c,0x2567,0x2568,0x2564,0x2565,0x2559,0x2558,0x2552,0x2553,0x256b,0x256a,0x2518,0x250c,0x2588,0x2584,0x258c,0x2590,0x2580,0x3b1,0xdf,0x393,0x3c0,0x3a3,0x3c3,0xb5,0x3c4,0x3a6,0x398,0x3a9,0x3b4,0x221e,0x3c6,0x3b5,0x2229,0x2261,0xb1,0x2265,0x2264,0x2320,0x2321,0xf7,0x2248,0xb0,0x2219,0xb7,0x221a,0x207f,0xb2,0x25a0,0xa0];
const CP1252:[u16;32]=[0x20ac,0x81,0x201a,0x192,0x201e,0x2026,0x2020,0x2021,0x2c6,0x2030,0x160,0x2039,0x152,0x8d,0x17d,0x8f,0x90,0x2018,0x2019,0x201c,0x201d,0x2022,0x2013,0x2014,0x2dc,0x2122,0x161,0x203a,0x153,0x9d,0x17e,0x178];
fn codepage(cp:u32)->Option<u32>{match cp{0|3|1252=>Some(1252),1|437=>Some(437),65001=>Some(65001),_=>None}}
fn legacy_decode(cp:u32,v:u8)->u16{
    if cp==437&&v>=128{CP437[(v-128)as usize]}else if cp==1252&&(128..160).contains(&v){CP1252[(v-128)as usize]}else{v as u16}
}
fn legacy_encode(cp:u32,c:char)->Option<u8>{
    let v=c as u32;if v<128{return Some(v as u8);}
    if cp==437{CP437.iter().position(|n|*n as u32==v).map(|i|(128+i)as u8)}
    else if (160..=255).contains(&v){Some(v as u8)}else{CP1252.iter().position(|n|*n as u32==v).map(|i|(128+i)as u8)}
}
fn nls_overlap(a:u32,n:usize,b:u32,m:usize)->bool{
    (a as u64)<b as u64+m as u64&&(b as u64)<a as u64+n as u64
}
unsafe fn nls_count(a:u32,count:u32,step:usize)->Result<usize,u32>{
    if a==0{return Err(87);}
    if count==u32::MAX{
        for i in 0..65536usize{
            let p=startup_read(a.checked_add((i*step)as u32).ok_or(87u32)?,step).ok_or(87u32)?;
            if if step==1{*p==0}else{ptr::read_unaligned(p.cast::<u16>())==0}{return Ok(i+1);}
        }return Err(87);
    }
    if count==0||count>65536{return Err(87);}Ok(count as usize)
}
unsafe fn nls_call(id:usize,sp:u64)->Result<u32,u32>{
    if !startup_enabled(){return Err(50);}
    if id==130{
        if CHROME_ENTRY_ACTIVE{serial::line("H5K: CHROME_ANSI_CODEPAGE_OK");}
        return Ok(1252);
    }
    if id==131{return Ok(437);}
    let arg=|i|stack_arg(sp,i).ok_or(87u32);
    let raw=arg(1)?;
    if id==132{return Ok(matches!(raw,1252|437|65001)as u32);}
    let cp=codepage(raw).ok_or(87u32)?;
    if id==133{
        let p=startup_writable(arg(2)?,20).ok_or(87u32)?;
        ptr::write_bytes(p,0,20);
        ptr::write_unaligned(p.cast::<u32>(),if cp==65001{4}else{1});
        *p.add(4)=b'?';return Ok(1);
    }
    if id==134{let _=arg(2)?;return Ok(0);} // no DBCS page in this profile
    let flags=arg(2)?;let src=arg(3)?;let wide=id==136;
    if id!=135&&!wide{return Err(120);}
    if (!wide&&flags&!8!=0)||(wide&&cp==65001&&flags&!0x80!=0)||(wide&&cp!=65001&&flags&!0x400!=0){return Err(1004);}
    let n=nls_count(src,arg(4)?,if wide{2}else{1})?;
    let dst=arg(5)?;let cap=arg(6)? as i32;
    if cap<0{return Err(87);}
    let input_len=n*if wide{2}else{1};
    let p=startup_read(src,input_len).ok_or(87u32)?;
    if !wide{
        let bytes=core::slice::from_raw_parts(p,n);
        let out:alloc::vec::Vec<u16>=if cp==65001{
            match core::str::from_utf8(bytes){
                Ok(s)=>s.encode_utf16().collect(),
                Err(_) if flags&8!=0=>return Err(1113),
                Err(_)=>alloc::string::String::from_utf8_lossy(bytes).encode_utf16().collect()
            }
        }else{bytes.iter().map(|&v|legacy_decode(cp,v)).collect()};
        if cap==0{return Ok(out.len()as u32);}
        if (cap as usize)<out.len(){return Err(122);}
        if nls_overlap(src,input_len,dst,out.len()*2){return Err(87);}
        let q=startup_writable(dst,out.len()*2).ok_or(87u32)?;
        for(i,&v)in out.iter().enumerate(){ptr::write_unaligned(q.add(i*2).cast::<u16>(),v);}
        return Ok(out.len()as u32);
    }
    let default=arg(7)?;let used=arg(8)?;
    if cp==65001&&(default!=0||used!=0){return Err(87);}
    let fallback=if default==0{b'?'}else{*startup_read(default,1).ok_or(87u32)?};
    let mut out=alloc::vec::Vec::<u8>::new();let mut substituted=false;
    for item in core::char::decode_utf16((0..n).map(|i|ptr::read_unaligned(p.add(i*2).cast::<u16>()))){
        let c=match item{Ok(c)=>c,Err(_) if cp==65001&&flags&0x80!=0=>return Err(1113),Err(_)=>core::char::REPLACEMENT_CHARACTER};
        if cp==65001{let mut buf=[0u8;4];out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());}
        else if let Some(v)=legacy_encode(cp,c){out.push(v);}else{out.push(fallback);substituted=true;}
    }
    if cap!=0&&(cap as usize)<out.len(){return Err(122);}
    if used!=0&&(nls_overlap(src,input_len,used,4)||(cap!=0&&nls_overlap(dst,out.len(),used,4))){return Err(87);}
    let u=if used==0{None}else{Some(startup_writable(used,4).ok_or(87u32)?)};
    if cap!=0{
        if nls_overlap(src,input_len,dst,out.len()){return Err(87);}
        let q=startup_writable(dst,out.len()).ok_or(87u32)?;
        ptr::copy_nonoverlapping(out.as_ptr(),q,out.len());
    }
    if let Some(u)=u{ptr::write_unaligned(u.cast::<u32>(),substituted as u32);}
    Ok(out.len()as u32)
}


 // x86 SLIST_HEADER: 8-byte aligned, next pointer at offset 0, depth
 // at offset 4, sequence at offset 6. Entries have a 32-bit next link.
 // The current startup guest has a single executing CPU; no guest code runs
 // concurrently with this non-yielding kernel dispatch. Do not expose these
 // operations to general multi-CPU guest sessions without a concurrency audit.
unsafe fn slist_call(id:usize,sp:u64)->Result<u32,u32>{
    use core::sync::atomic::{AtomicU64,Ordering};
    if !startup_enabled(){return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    if a==0||a&7!=0{return Err(87);}
    let p=if id==141{startup_read(a,8).ok_or(87u32)?}else{startup_writable(a,8).ok_or(87u32)? as *const u8};
    let header=&*p.cast::<AtomicU64>();
    if id==137{
        header.store(0,Ordering::SeqCst);
        if CHROME_ENTRY_ACTIVE{serial::line("H5K: CHROME_SLIST_INITIALIZED");}
        return Ok(0);
    }
    let old=header.load(Ordering::SeqCst);
    let first=old as u32;
    let depth=(old>>32)as u16;
    let seq=(old>>48)as u16;
    if id==141{return Ok(depth as u32);}
    let valid_entry=|v:u32|v!=0&&v&7==0&&v!=a;
    if first!=0&&!valid_entry(first){return Err(87);}
    let pack=|next:u32,d:u16,s:u16|next as u64|((d as u64)<<32)|((s as u64)<<48);
    match id{
        138=>{
            let entry=stack_arg(sp,2).ok_or(87u32)?;
            if !valid_entry(entry)||entry==first{return Err(87);}
            if first!=0{startup_read(first,4).ok_or(87u32)?;}
            let q=startup_writable(entry,4).ok_or(87u32)?;
            ptr::write_unaligned(q.cast::<u32>(),first);
            header.store(pack(entry,depth.wrapping_add(1),seq.wrapping_add(1)),Ordering::SeqCst);
            Ok(first)
        },
        139=>{
            if first==0{return Ok(0);}
            let q=startup_read(first,4).ok_or(87u32)?;
            let next=ptr::read_unaligned(q.cast::<u32>());
            if next!=0{
                if !valid_entry(next)||next==first{return Err(87);}
                startup_read(next,4).ok_or(87u32)?;
            }
            header.store(pack(next,depth.wrapping_sub(1),seq),Ordering::SeqCst);
            Ok(first)
        },
        140=>{
            if first==0{return Ok(0);}
            startup_read(first,4).ok_or(87u32)?;
            header.store(pack(0,0,seq),Ordering::SeqCst);
            Ok(first)
        },
        _=>Err(120)
    }
}

// CONDITION_VARIABLE is one pointer-sized word in PE32. The current
// initial-thread startup session cannot contain blocked guest waiters.
// Wake calls on empty queues are real successful no-ops; reject any
// nonempty/unknown state instead of falsely reporting a completed wake.
unsafe fn condition_call(id:usize,sp:u64)->Result<u32,u32>{
    if !startup_enabled()||H5_X86_THREADS_ACTIVE!=0||H5_X86_PROCESS_ACTIVE!=0{return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    if a==0||a&3!=0{return Err(87);}
    let p=startup_writable(a,4).ok_or(87u32)?.cast::<core::sync::atomic::AtomicU32>();
    let cv=&*p;
    use core::sync::atomic::Ordering;
    match id{
        143=>{cv.store(0,Ordering::SeqCst);Ok(0)},
        144|145=>{
            if cv.load(Ordering::SeqCst)!=0{return Err(50);}
            if CHROME_ENTRY_ACTIVE{
                serial::metric("H5K: CHROME_CONDITION_EMPTY_WAKE=",id as u64);
            }
            Ok(0)
        },
        _=>Err(120)
    }
}
// Store a validated guest code pointer, never call it in ring zero.
// This API returns the previous filter; null removes the current filter.
// Native faults still use the existing contained diagnostic stop until
// guest EXCEPTION_RECORD/CONTEXT construction and SEH are implemented.
unsafe fn exception_filter_call(sp:u64)->Result<u32,u32>{
    if !startup_enabled()||H5_X86_THREADS_ACTIVE!=0||H5_X86_PROCESS_ACTIVE!=0{return Err(50);}
    let next=stack_arg(sp,1).ok_or(87u32)?;
    if next!=0{
        let valid=if CHROME_ENTRY_ACTIVE{
            crate::pe32_sparse::chrome_executable(next as u64)
        }else{
            let off=(next as u64).checked_sub(BASE).filter(|&v|v<pe32::IMAGE_LIMIT as u64).ok_or(87u32)? as usize;
            let pte=ptr::addr_of!(PT).cast::<u64>().add(off/4096).read();
            pte&5==5&&pte&NX==0&&pte&2==0
        };
        if !valid{return Err(87);}
    }
    let previous=STARTUP_EXCEPTION_FILTER;
    STARTUP_EXCEPTION_FILTER=next;
    if CHROME_ENTRY_ACTIVE{
        serial::metric("H5K: CHROME_EXCEPTION_FILTER_REGISTERED=",(next!=0)as u64);
    }
    Ok(previous)
}
// Reuse real event objects for the isolated initial thread. A zero-time
// poll consumes auto-reset events; finite/infinite blocking waits are
// not implemented in this execution mode and must not fake success.
unsafe fn startup_event_call(id:usize,sp:u64)->Result<u32,u32>{
    if !startup_enabled()||H5_X86_THREADS_ACTIVE!=0||H5_X86_PROCESS_ACTIVE!=0{return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    match id{
        64|65=>{
            let manual=stack_arg(sp,2).ok_or(87u32)?!=0;
            let initial=stack_arg(sp,3).ok_or(87u32)?!=0;
            if a!=0||stack_arg(sp,4).ok_or(87u32)?!=0{return Err(50);}
            let h=SYNC.event(manual,initial)?;
            if CHROME_ENTRY_ACTIVE{serial::metric("H5K: CHROME_EVENT_CREATED=",h as u64);}
            Ok(h)
        },
        66|67=>SYNC.set(a,id==66).map(|_|1),
        37=>SYNC.close(a).map(|_|1),
        54=>{
            let timeout=stack_arg(sp,2).ok_or(87u32)?;
            match SYNC.wait(&[a],false,1)?{
                Some(v)=>Ok(v),None if timeout==0=>Ok(crate::pe32_sync::TIMEOUT),None=>Err(50)
            }
        },
        _=>Err(120)
    }
}
// Explicit Windows 10 ABI target for this isolated compatibility session.
// This is a compatibility profile, not the version or identity of the host OS.
// Reporting a target does not imply all APIs of that Windows version exist.
unsafe fn startup_version_call(id:usize,sp:u64)->Result<u32,u32>{
    if !startup_enabled(){return Err(50);}
    let a=stack_arg(sp,1).ok_or(87u32)?;
    let p=startup_read(a,4).ok_or(87u32)?;
    let len=ptr::read_unaligned(p.cast::<u32>())as usize;
    let basic=if id==149{276}else{148};
    if len!=basic&&len!=basic+8{return Err(87);}
    let p=startup_writable(a,len).ok_or(87u32)?;
    ptr::write_bytes(p,0,len);
    for(i,n)in [len as u32,10,0,19045,2].iter().enumerate(){ptr::write_unaligned(p.add(i*4).cast::<u32>(),*n);}
    if len==basic+8{p.add(basic+6).write(1);}
    if CHROME_ENTRY_ACTIVE{serial::line("H5K: CHROME_WINDOWS_COMPAT_PROFILE|10.0.19045|NOT_HOST_OS");}
    Ok(1)
}
// GetProductInfo reports the compatibility profile's workstation edition,
// not an installed Windows product or license. Only the supported version
// query range is accepted; never infer server or domain-controller support.
unsafe fn startup_product_call(sp:u64)->Result<u32,u32>{
    if !startup_enabled(){return Err(50);}
    let major=stack_arg(sp,1).ok_or(87u32)?;
    let minor=stack_arg(sp,2).ok_or(87u32)?;
    let sp_major=stack_arg(sp,3).ok_or(87u32)?;
    let sp_minor=stack_arg(sp,4).ok_or(87u32)?;
    let a=stack_arg(sp,5).ok_or(87u32)?;
    let p=startup_writable(a,4).ok_or(87u32)?;
    if !(6..=10).contains(&major)||minor>3||sp_major>2||sp_minor>1{
        ptr::write_unaligned(p.cast::<u32>(),0);
        return Err(87);
    }
    // PRODUCT_PROFESSIONAL (0x30): synthetic Win32 client ABI target.
    ptr::write_unaligned(p.cast::<u32>(),0x30);
    if CHROME_ENTRY_ACTIVE{serial::line("H5K: CHROME_PRODUCT_COMPAT_PROFILE|PROFESSIONAL|NOT_HOST_OS");}
    Ok(1)
}
// Expose the schedulable compatibility topology, not the host package size.
// The current Hi5OS scheduler exposes one active CPU, group 0. Deterministic
// cache descriptors are read from actual CPUID where available.
unsafe fn startup_topology_call(sp:u64)->Result<u32,u32>{
    if !startup_enabled(){return Err(50);}
    let relation=stack_arg(sp,1).ok_or(87u32)?;
    let buffer=stack_arg(sp,2).ok_or(87u32)?;
    let length=stack_arg(sp,3).ok_or(87u32)?;
    let lp=startup_writable(length,4).ok_or(87u32)?;
    let capacity=ptr::read_unaligned(lp.cast::<u32>())as usize;
    if !matches!(relation,0..=4|0xffff){return Err(87);}
    let mut records=[0u8;1024];let mut used=0usize;
    let mut append=|kind:u32,len:usize,body:&[u8]|->Result<(),u32>{
        if body.len()!=len-8||used+len>records.len(){return Err(8);}
        records[used..used+4].copy_from_slice(&kind.to_le_bytes());
        records[used+4..used+8].copy_from_slice(&(len as u32).to_le_bytes());
        records[used+8..used+len].copy_from_slice(body);used+=len;Ok(())
    };
    for kind in [0u32,1,3,4]{
        if relation!=kind&&relation!=0xffff{continue;}
        if kind==4{
            let mut b=[0u8;68];b[0]=1;b[2]=1;b[24]=1;b[25]=1;b[64]=1;
            append(kind,76,&b)?;
        }else{
            let mut b=[0u8;36];
            // GroupCount=1, 32-bit GROUP_AFFINITY mask=1, group=0.
            b[22]=1;b[24]=1;
            append(kind,44,&b)?;
        }
    }
    if matches!(relation,2|0xffff){
        use core::arch::x86_64::__cpuid_count;
        let max=__cpuid(0).eax;
        let ext=__cpuid(0x80000000).eax;
        let leaf=if max>=4&&__cpuid_count(4,0).eax&31!=0{4}
            else if ext>=0x8000001d&&__cpuid_count(0x8000001d,0).eax&31!=0{0x8000001d}else{0};
        if leaf!=0{
            for sub in 0..8{
                let r=__cpuid_count(leaf,sub);let kind=r.eax&31;if kind==0{break;}
                let level=(r.eax>>5)&7;let ways=((r.ebx>>22)&1023)+1;
                let partitions=((r.ebx>>12)&1023)+1;let line=(r.ebx&4095)+1;
                let bytes=(ways as u64)*(partitions as u64)*(line as u64)*(r.ecx as u64+1);
                if !matches!(kind,1..=3)||level==0||bytes>u32::MAX as u64{continue;}
                let mut b=[0u8;44];b[0]=level as u8;
                b[1]=if r.eax&(1<<9)!=0{255}else{ways.min(254)as u8};
                b[2..4].copy_from_slice(&(line as u16).to_le_bytes());
                b[4..8].copy_from_slice(&(bytes as u32).to_le_bytes());
                let typ=match kind{1=>2u32,2=>1,_=>0};b[8..12].copy_from_slice(&typ.to_le_bytes());
                b[30]=1;b[32]=1;
                append(2,52,&b)?;
            }
        }
    }
    if used==0{return Err(50);}
    if buffer==0||capacity<used{
        ptr::write_unaligned(lp.cast::<u32>(),used as u32);
        return Err(122);
    }
    if (buffer as u64)<length as u64+4&&(length as u64)<buffer as u64+used as u64{return Err(87);}
    let out=startup_writable(buffer,used).ok_or(87u32)?;
    ptr::copy_nonoverlapping(records.as_ptr(),out,used);
    ptr::write_unaligned(lp.cast::<u32>(),used as u32);
    if CHROME_ENTRY_ACTIVE{serial::metric("H5K: CHROME_TOPOLOGY_RELATION=",relation as u64);serial::metric("H5K: CHROME_TOPOLOGY_BYTES=",used as u64);}
    Ok(1)
}
unsafe fn startup_call(id:usize,sp:u64)->Result<u32,u32>{
    match id{
        0 if CHROME_ENTRY_ACTIVE=>{
            let v=stack_arg(sp,1).ok_or(87u32)?;
            if !FLS.can_exit()||!SRW.empty(){return Err(50);}
            EXIT=v;H5_X86_STATUS=1;Ok(0)
        },
        1=>Ok(process_id()),
        2=>{let v=stack_arg(sp,1).ok_or(87u32)?;put(current_teb()+0x34,v);Ok(0)},
        3=>Ok(read(current_teb()+0x34)),
        4=>Ok(if H5_X86_PROCESS_ACTIVE==1{process_id()}else{(current_thread()+1)as u32}),
        5=>{if TLS_MASK==u32::MAX{return Err(8);}let i=(!TLS_MASK).trailing_zeros();TLS_MASK|=1<<i;clear_tls(i as usize);Ok(i)},
        6=>{let i=stack_arg(sp,1).ok_or(87u32)?;if i>=32||TLS_MASK&(1<<i)==0{return Err(87);}TLS_MASK&=!(1<<i);clear_tls(i as usize);Ok(1)},
        7=>{let i=stack_arg(sp,1).ok_or(87u32)?;let v=stack_arg(sp,2).ok_or(87u32)?;if i>=32||TLS_MASK&(1<<i)==0{return Err(87);}put(current_teb()+0xe10+i as usize*4,v);Ok(1)},
        8=>{let i=stack_arg(sp,1).ok_or(87u32)?;if i>=32||TLS_MASK&(1<<i)==0{return Err(87);}put(current_teb()+0x34,0);Ok(read(current_teb()+0xe10+i as usize*4))},
        9|102..=108=>process_startup_call(id,sp),
        10|109..=113=>dynamic_module_call(id,sp),
        96..=101=>heap_call(id,sp),
        31|32 if SPARSE_VM_FIXTURE=>sparse_vm_call(id,sp),
        29..=32 if startup_enabled()=>startup_vm_call(id,sp),
        57=>Ok(0xffff_fffe),
        61=>Ok(u32::MAX),
        80..=82=>{
            let a=stack_arg(sp,1).ok_or(87u32)?;
            let p=startup_writable(a,8).ok_or(87u32)?;
            let value=match id{
                80=>crate::security::filetime().ok_or(50u32)?,
                81=>platform::ticks(),
                _=>crate::pe32_startup::FREQUENCY
            };
            ptr::write_unaligned(p.cast::<u64>(),value);
            Ok(if id==80{0}else{1})
        },
        // Real RTC/PIT-backed UTC, 10ms resolution until a calibrated precise clock exists.
        142=>{
            let a=stack_arg(sp,1).ok_or(87u32)?;
            let p=startup_writable(a,8).ok_or(87u32)?;
            let v=crate::security::filetime().ok_or(50u32)?;
            ptr::write_unaligned(p.cast::<u64>(),v);
            if CHROME_ENTRY_ACTIVE{serial::line("H5K: CHROME_PRECISE_TIME_COMPAT_OK");}
            Ok(0)
        },
        83=>Ok(crate::pe32_startup::tick_count(platform::ticks())),
        84=>{let feature=stack_arg(sp,1).ok_or(87u32)?;let result=processor_feature(feature);if CHROME_ENTRY_ACTIVE{serial::metric("H5K: CHROME_PROCESSOR_FEATURE_ID=",feature as u64);serial::metric("H5K: CHROME_PROCESSOR_FEATURE_RESULT=",result as u64);}Ok(result as u32)},
        85..=91=>critical_call(id,sp),
        92..=95|114=>fls_call(id,sp),
        115=>process_prng(sp),
        116..=122=>srw_call(id,sp),
        62|63|123..=126=>architecture_call(id,sp),
        127..=129=>launch_info_call(id,sp),
        130..=136=>nls_call(id,sp),
        137..=141=>slist_call(id,sp),
        143..=145=>condition_call(id,sp),
        146=>exception_filter_call(sp),
        148..=149=>startup_version_call(id,sp),
        150=>startup_product_call(sp),
        151=>startup_topology_call(sp),
        153 if startup_enabled()=>{
            let ms=crate::pe32_startup::tick_count(platform::ticks());
            if CHROME_ENTRY_ACTIVE{serial::metric("H5K: CHROME_WINMM_TIME_GET_TIME=",ms as u64);}
            Ok(ms)
        },
        147=>{
            if !startup_enabled(){return Err(50);}
            let flags=stack_arg(sp,1).ok_or(87u32)?;
            BUILTIN_MODULES.set_default_search(flags)?;
            if CHROME_ENTRY_ACTIVE{serial::metric("H5K: CHROME_DLL_DEFAULT_SEARCH=",BUILTIN_MODULES.default_search()as u64);}
            Ok(1)
        },
        11..=28=>startup_registry_call(id,sp),
        64..=67|54=>startup_event_call(id,sp),
        37 if stack_arg(sp,1).is_some_and(crate::pe32_sync::Table::is_handle)=>startup_event_call(id,sp),
        33..=51=>startup_file_call(id,sp),
        _=>Err(120)
    }
}
// Dedicated single-thread InitOnce callback continuation. The guest callback
// runs in CPL3 with stdcall arguments; its result, not a synthetic success,
// commits the one-time state. Other APIs continue through the usual dispatcher.
unsafe fn once_complete_count(){
    if CHROME_ENTRY_ACTIVE{
        CHROME_SERVICED[ONCE_API]+=1;
        serial::line("H5K: CHROME_API_COMPLETED|KERNEL32.dll|InitOnceExecuteOnce");
    }else{CALLS[ONCE_API]+=1;}
}
unsafe fn once_read(a:u32)->Option<u32>{Some(ptr::read_unaligned(startup_read(a,4)?.cast::<u32>()))}
unsafe fn once_write(a:u32,v:u32)->bool{
    if let Some(p)=startup_writable(a,4){ptr::write_unaligned(p.cast::<u32>(),v);true}else{false}
}
unsafe fn once_error(e:u32)->u32{put(current_teb()+0x34,e);0}
unsafe fn once_start(sp:u64,frame:*mut u64)->u32{
    if !startup_enabled()||H5_X86_THREADS_ACTIVE!=0||H5_X86_PROCESS_ACTIVE!=0{return once_error(50);}
    let (Some(caller),Some(once),Some(cb),Some(param),Some(output))=(stack_arg(sp,0),stack_arg(sp,1),stack_arg(sp,2),stack_arg(sp,3),stack_arg(sp,4))else{return once_error(87);};
    if caller==0||!fls_callback_valid(caller)||once==0||once%4!=0||startup_writable(once,4).is_none()||
       (output!=0&&(output%4!=0||output.abs_diff(once)<4||startup_writable(output,4).is_none())){return once_error(87);}
    let Some(state)=once_read(once)else{return once_error(87);};
    if state&3==2{
        if output!=0&&!once_write(output,state&!3){return once_error(87);}
        once_complete_count();return 1;
    }
    if state==1||ONCE_PENDING.is_some(){return once_error(50);}
    if state!=0||cb==0||!fls_callback_valid(cb){return once_error(87);}
    let Some(newsp)=sp.checked_sub(20).filter(|v|*v>=BASE+STACK as u64)else{return once_error(87);};
    if sp+20>BASE+TOP as u64{return once_error(87);}
    let lo=newsp;let hi=sp+20;
    if [once,output].iter().any(|&a|a!=0&&(a as u64)<hi&&(a as u64)+4>lo){return once_error(87);}
    let Some(dst)=startup_writable(newsp as u32,20)else{return once_error(87);};
    if !once_write(once,1){return once_error(87);}
    for(i,v)in [(BASE+ONCE_GATE as u64)as u32,once,param,(sp-4)as u32,0].into_iter().enumerate(){
        ptr::write_unaligned(dst.add(i*4).cast::<u32>(),v);
    }
    ONCE_PENDING=Some(OncePending{once,output,sp,caller});
    frame.write(cb as u64);frame.add(3).write(newsp);
    0
}
unsafe fn once_finish(sp:u64,rip:u64,frame:*mut u64)->u32{
    let Some(p)=ONCE_PENDING else{H5_X86_STATUS=4;return 0;};
    if !startup_enabled()||rip!=BASE+ONCE_GATE as u64+8||sp!=p.sp-8||!fls_callback_valid(p.caller){
        H5_X86_STATUS=4;return 0;
    }
    let (Some(result),Some(context))=(stack_arg(sp,0),stack_arg(sp,1))else{H5_X86_STATUS=4;return 0;};
    if once_read(p.once)!=Some(1)||startup_writable(p.once,4).is_none()||
       (p.output!=0&&startup_writable(p.output,4).is_none()){H5_X86_STATUS=4;return 0;}
    let ok=result!=0&&context&3==0;
    if !once_write(p.once,if ok{context|2}else{0}){H5_X86_STATUS=4;return 0;}
    if ok&&p.output!=0&&!once_write(p.output,context){H5_X86_STATUS=4;return 0;}
    if result!=0&&!ok{put(current_teb()+0x34,87);}
    ONCE_PENDING=None;
    frame.write(p.caller as u64);frame.add(3).write(p.sp+20);
    if ok{if CHROME_ENTRY_ACTIVE{serial::line("H5K: CHROME_INIT_ONCE_CALLBACK_RETURNED");}}
    once_complete_count();
    ok as u32
}
#[no_mangle]extern "efiapi" fn h5_x86_dispatch_frame(id:u32,sp:u64,rip:u64,frame:*mut u64)->u32{unsafe{
    if id==ONCE_GATE_ID{return once_finish(sp,rip,frame);}
    let exact_shim=id==ONCE_API as u32&&rip==BASE+(pe32::SHIM+ONCE_API*16+7)as u64;
    let allowed=if CHROME_ENTRY_ACTIVE{
        if exact_shim&&DYNAMIC_API[ONCE_API]{true}
        else if let Some(index)=id.checked_sub(CHROME_ID).map(|v|v as usize).filter(|&i|i<crate::pe32_sparse::CHROME_TRAP_COUNT){
            rip==BASE+(CHROME_TRAPS+index*16+7)as u64&&crate::pe32_sparse::chrome_import(index).and_then(|(d,s)|crate::pe32_startup::import(d,s)).is_some_and(|(a,_)|a==ONCE_API)
        }else{false}
    }else{STARTUP_FIXTURE&&exact_shim};
    if allowed{return once_start(sp,frame);}
    h5_x86_dispatch(id,sp,rip)
}}
#[no_mangle]extern "efiapi" fn h5_x86_dispatch(id:u32,sp:u64,rip:u64)->u32{unsafe{
    if CHROME_ENTRY_ACTIVE{
        // Dynamic exports use the existing RX shim page. Only previously
        // resolved, explicitly allowed API slots can be invoked by the guest.
        if (id as usize)<API_COUNT&&DYNAMIC_API[id as usize]&&rip==BASE+(pe32::SHIM+id as usize*16+7)as u64{
            let Some(caller)=stack_arg(sp,0)else{H5_X86_STATUS=4;return 0;};
            if !crate::pe32_sparse::chrome_executable(caller as u64){H5_X86_STATUS=4;return 0;}
            let api=id as usize;
            match startup_call(api,sp){
                Ok(v)=>{CHROME_SERVICED[api]+=1;serial::metric("H5K: CHROME_DYNAMIC_API_COMPLETED=",api as u64);return v;},
                Err(e)=>if let Some(v)=loader_error(api,e){serial::metric("H5K: CHROME_DYNAMIC_API_ERROR=",e as u64);return v;}
            }
            DYNAMIC_BLOCK=Some(api);CHROME_CALLER=caller;H5_X86_STATUS=5;return 0;
        }
        // Only explicitly implemented startup calls return; all other imports stop.
        let Some(index)=id.checked_sub(CHROME_ID).map(|v|v as usize).filter(|&i|i<crate::pe32_sparse::CHROME_TRAP_COUNT)else{H5_X86_STATUS=4;return 0;};
        if rip!=BASE+(CHROME_TRAPS+index*16+7)as u64||crate::pe32_sparse::chrome_import(index).is_none(){H5_X86_STATUS=4;return 0;}
        let Some(caller)=stack_arg(sp,0)else{H5_X86_STATUS=4;return 0;};
        if !crate::pe32_sparse::chrome_executable(caller as u64){H5_X86_STATUS=4;return 0;}
        let (dll,symbol)=crate::pe32_sparse::chrome_import(index).unwrap();
        if let Some((api,_))=crate::pe32_startup::import(dll,symbol){
            match startup_call(api,sp){
                Ok(v)=>{
                    CHROME_SERVICED[api]+=1;
                    serial::line(&alloc::format!("H5K: CHROME_API_COMPLETED|{}|{}",dll,symbol));
                    return v;
                },
                Err(e)=>{
                    if let Some(v)=loader_error(api,e){
                        serial::line(&alloc::format!("H5K: CHROME_API_RETURNED_ERROR|{}|{}|{}",dll,symbol,e));
                        return v;
                    }
                    serial::metric("H5K: CHROME_API_UNSUPPORTED_ERROR=",e as u64);
                }
            }
        }
        CHROME_BLOCK=index;CHROME_CALLER=caller;H5_X86_STATUS=5;return 0;
    }
    if id>=API_COUNT as u32||rip!=BASE+(pe32::SHIM+id as usize*16+7)as u64||stack_arg(sp,0).is_none(){H5_X86_STATUS=4;return 0;}
    CALLS[id as usize]+=1;
    serial::metric("H5K: PE32_API_ID=",id as u64);
    match id{
        29..=32 if STARTUP_FIXTURE=>match startup_vm_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);0}},
        31|32 if SPARSE_VM_FIXTURE=>match sparse_vm_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);0}},
        9|10|57|61 if STARTUP_FIXTURE=>match startup_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);0}},
        64..=67|54 if STARTUP_FIXTURE=>match startup_event_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);if id==54{u32::MAX}else{0}}},
        37 if STARTUP_FIXTURE&&stack_arg(sp,1).is_some_and(crate::pe32_sync::Table::is_handle)=>match startup_event_call(37,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);0}},
        153 if STARTUP_FIXTURE=>match startup_call(153,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);0}},
        151 if STARTUP_FIXTURE=>match startup_topology_call(sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);0}},
        150 if STARTUP_FIXTURE=>match startup_product_call(sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);0}},
        148..=149 if STARTUP_FIXTURE=>match startup_version_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);0}},
        147 if STARTUP_FIXTURE=>match startup_call(147,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);0}},
        146 if STARTUP_FIXTURE=>match exception_filter_call(sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);H5_X86_STATUS=4;0}},
        143..=145 if STARTUP_FIXTURE=>match condition_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);H5_X86_STATUS=4;0}},
        142 if STARTUP_FIXTURE=>match startup_call(142,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);H5_X86_STATUS=4;0}},
        137..=141 if STARTUP_FIXTURE=>match slist_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);H5_X86_STATUS=4;0}},
        130..=136 if STARTUP_FIXTURE=>match nls_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);0}},
        127..=129 if STARTUP_FIXTURE=>match launch_info_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);H5_X86_STATUS=4;0}},
        62|63|123..=126 if STARTUP_FIXTURE=>match architecture_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);if matches!(id,125|126){H5_X86_STATUS=4;}0}},
        116..=122=>match srw_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);if !matches!(id,119|120){H5_X86_STATUS=4;}0}},
        96..=115=>match startup_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);if id==100{u32::MAX}else{0}}},
        80..=95=>match startup_call(id as usize,sp){Ok(v)=>v,Err(e)=>{put(current_teb()+0x34,e);if matches!(id,80|85|88|90|91){H5_X86_STATUS=4;}if id==92{u32::MAX}else{0}}},
        0=>{let Some(v)=stack_arg(sp,1)else{H5_X86_STATUS=4;return 0;};if !FLS.can_exit()||!SRW.empty(){serial::line("H5K: PE32_FLS_CALLBACK_CLEANUP_REQUIRED");H5_X86_STATUS=4;return 0;}EXIT=v;H5_X86_STATUS=1;0},
        1=>process_id(), // isolated trial process identifier
        2=>{let Some(v)=stack_arg(sp,1)else{H5_X86_STATUS=4;return 0;};put(current_teb()+0x34,v);0},
        3=>read(current_teb()+0x34),
        4=>if H5_X86_PROCESS_ACTIVE==1{process_id()}else{(current_thread()+1)as u32},
        5=>{if TLS_MASK==u32::MAX{put(current_teb()+0x34,8);u32::MAX}else{let i=(!TLS_MASK).trailing_zeros();TLS_MASK|=1<<i;clear_tls(i as usize);i}},
        6=>{let Some(i)=stack_arg(sp,1)else{H5_X86_STATUS=4;return 0;};if i>=32||TLS_MASK&(1<<i)==0{put(current_teb()+0x34,87);0}else{TLS_MASK&=!(1<<i);clear_tls(i as usize);1}},
        7=>{let (Some(i),Some(v))=(stack_arg(sp,1),stack_arg(sp,2))else{H5_X86_STATUS=4;return 0;};if i>=32||TLS_MASK&(1<<i)==0{put(current_teb()+0x34,87);0}else{put(current_teb()+0xe10+i as usize*4,v);1}},
        8=>{let Some(i)=stack_arg(sp,1)else{H5_X86_STATUS=4;return 0;};if i>=32||TLS_MASK&(1<<i)==0{put(current_teb()+0x34,87);0}else{put(current_teb()+0x34,0);read(current_teb()+0xe10+i as usize*4)}},
        9=>{let Some(p)=stack_arg(sp,1)else{H5_X86_STATUS=4;return 0;};if p==0{return BASE as u32;}
            let mut b=[0u8;128];let Some(n)=guest_name(p,&mut b)else{put(current_teb()+0x34,87);return 0;};
            if b[..n].eq_ignore_ascii_case(b"h5x86.dll"){if let Some(m)=MODULE.as_ref(){return m.base;}}put(current_teb()+0x34,126);0},
        10=>{let (Some(h),Some(p))=(stack_arg(sp,1),stack_arg(sp,2))else{H5_X86_STATUS=4;return 0;};let Some(m)=MODULE.as_ref().filter(|m|m.base==h)else{put(current_teb()+0x34,6);return 0;};
            let mut b=[0u8;128];let sym=if p<=0xffff{pe32::Symbol::Ordinal(p as u16)}else{let Some(n)=guest_name(p,&mut b)else{put(current_teb()+0x34,87);return 0;};let Ok(name)=core::str::from_utf8(&b[..n])else{put(current_teb()+0x34,87);return 0;};pe32::Symbol::Name(name)};
            let bytes=core::slice::from_raw_parts(m.base as *const u8,m.size);
            match pe32::export(m,bytes,sym){Ok(v)=>v,Err(_)=>{put(current_teb()+0x34,127);0}}},
        11..=28=>{
            let k=(id-11)as usize;let op=if k<16{k/2}else{k-8};let wide=k<16&&k%2==1;
            let mut args=[0u64;9];for i in 0..crate::live_registry::argc(op){let Some(v)=stack_arg(sp,i+1)else{H5_X86_STATUS=4;return 0;};args[i]=v as u64;}
            let Some(s)=REG.as_mut()else{return 6;};crate::live_registry::call(s,&RegistryMem32,op,wide,4,&args)
        },
        29..=51=>{if !IO_ACTIVE{put(current_teb()+0x34,120);return 0;}let mut a=[0u32;7];for i in 0..crate::x86_io::STACK_BYTES[(id-29)as usize]as usize/4{let Some(v)=stack_arg(sp,i+1)else{H5_X86_STATUS=4;return 0;};a[i]=v;}
            crate::x86_io::dispatch(id,&a,BASE as u32,guest_ptr,vm_page,|e|put(current_teb()+0x34,e))},
        75..=78=>{
            let mut a=[0u32;4];
            for i in 0..crate::msi_native::STACK_BYTES[(id-75)as usize]as usize/4{let Some(v)=stack_arg(sp,i+1)else{H5_X86_STATUS=4;return 0;};a[i]=v;}
            let Some(session)=MSI_SESSION.as_mut()else{return 6;};crate::msi_native::call(session,id,&a,guest_ptr)
        },
        79=>{
            if MSI_SESSION.is_none()||sp!=BASE+TOP as u64-8||stack_arg(sp,0)!=Some((BASE+TRAMP as u64+8)as u32){H5_X86_STATUS=4;return 0;}
            let Some(v)=stack_arg(sp,1)else{H5_X86_STATUS=4;return 0;};EXIT=v;MSI_RETURNED=true;H5_X86_STATUS=1;0
        },
        _=>{put(current_teb()+0x34,120);if matches!(id,54|58){u32::MAX}else{0}}
    }
}}
// Cooperative native compatibility-mode threads. All threads share the image,
// PEB and TLS allocation bitmap, but never their stack, TEB, or saved CPU context.
const THREADS:usize=3;
const TH_HANDLE:u32=0x62000;
const TH_PSEUDO:u32=0xffff_fffe;
const UNUSED:u8=0;
const READY:u8=1;
const SUSPENDED:u8=2;
const WAITING:u8=3;
const DONE:u8=4;
const TRAMP:usize=pe32::SHIM+0x900;
#[derive(Clone,Copy)]struct Thread{state:u8,handle:bool,wait:usize,exit:u32,regs:[u64;12],fx:[u8;512]}
const EMPTY_THREAD:Thread=Thread{state:UNUSED,handle:false,wait:0,exit:259,regs:[0;12],fx:[0;512]};
static mut TH:[Thread;THREADS]=[EMPTY_THREAD;THREADS];
static mut CURRENT:usize=0;
static mut SWITCHES:usize=0;
unsafe fn current_thread()->usize{if H5_X86_THREADS_ACTIVE==1{CURRENT}else{0}}
fn thread_teb(i:usize)->usize{if i==0{TEB}else{0x1c2000+i*4096}}
unsafe fn current_teb()->usize{thread_teb(current_thread())}
fn thread_stack(i:usize)->(usize,usize){if i==0{(STACK,TOP)}else{let lo=0x1e1000+(i-1)*0x9000;(lo,lo+0x8000)}}
unsafe fn clear_tls(i:usize){
    put(TEB+0xe10+i*4,0);
    if H5_X86_THREADS_ACTIVE==1{for n in 1..THREADS{put(thread_teb(n)+0xe10+i*4,0);}}
}
unsafe fn th_index(h:u32)->Option<usize>{
    if h==TH_PSEUDO{return Some(CURRENT);}
    let i=h.checked_sub(TH_HANDLE)?as usize;
    if i>0&&i<THREADS&&TH[i].handle{Some(i)}else{None}
}
unsafe fn th_error(e:u32,v:u32)->u32{put(current_teb()+0x34,e);v}
unsafe fn th_next()->Option<usize>{(1..THREADS).map(|n|(CURRENT+n)%THREADS).find(|&i|TH[i].state==READY)}
unsafe fn th_switch(frame:&mut[u64;12],next:usize){
    TH[CURRENT].regs=*frame;
    TH[CURRENT].fx=H5_X86_GUEST_FX.0;
    CURRENT=next;*frame=TH[next].regs;H5_X86_GUEST_FX.0=TH[next].fx;
    platform::x86_set_teb((BASE+thread_teb(next)as u64)as u32);
    SWITCHES+=1;
}
unsafe fn th_init(i:usize,start:u32,param:u32,suspended:bool){
    let(lo,hi)=thread_stack(i);let t=thread_teb(i);
    ptr::write_bytes((BASE+t as u64)as *mut u8,0,4096);
    ptr::write_bytes((BASE+lo as u64)as *mut u8,0,hi-lo);
    put(t+4,(BASE+hi as u64)as u32);put(t+8,(BASE+lo as u64)as u32);
    put(t+0x18,(BASE+t as u64)as u32);put(t+0x20,1);put(t+0x24,(i+1)as u32);put(t+0x30,(BASE+PEB as u64)as u32);
    put(hi-8,(BASE+TRAMP as u64)as u32);put(hi-4,param);
    let mut x=EMPTY_THREAD;
    x.state=if suspended{SUSPENDED}else{READY};x.handle=true;
    x.regs[7]=start as u64;x.regs[8]=0x3b;x.regs[9]=0x202;x.regs[10]=BASE+hi as u64-8;x.regs[11]=0x1b;
    x.fx[0..2].copy_from_slice(&0x037fu16.to_le_bytes());x.fx[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());
    TH[i]=x;
}
unsafe fn thread_api(id:u32,frame:&mut[u64;12])->u32{
    let sp=frame[10];let mut a=[0u32;6];
    let count=if id==37{1}else{THREAD_STACK_BYTES[(id-52)as usize]as usize/4};
    for i in 0..count{let Some(v)=stack_arg(sp,i+1)else{H5_X86_STATUS=4;return 0;};a[i]=v;}
    match id{
        37=>{let Some(i)=th_index(a[0]).filter(|_|a[0]!=TH_PSEUDO)else{return th_error(6,0);};TH[i].handle=false;1},
        52=>{
            if a[0]!=0||a[1]>0x8000||a[4]&!4!=0{return th_error(87,0);}
            let Some(off)=(a[2]as u64).checked_sub(BASE).filter(|o|*o<pe32::IMAGE_LIMIT as u64)else{return th_error(87,0);};
            let entry=ptr::addr_of!(PT).cast::<u64>().add(off as usize/4096).read();
            if entry&5!=5||entry&NX!=0{return th_error(87,0);}
            let out=if a[5]==0{None}else{let Some(p)=guest_ptr(a[5],4,true)else{return th_error(87,0);};Some(p)};
            let Some(i)=(1..THREADS).find(|&i|TH[i].state==UNUSED)else{return th_error(8,0);};
            th_init(i,a[2],a[3],a[4]==4);
            if let Some(p)=out{ptr::write_unaligned(p.cast::<u32>(),(i+1)as u32);}
            TH_HANDLE+i as u32
        },
        53=>{
            if CRITICAL.owns((CURRENT+1)as u32)||SRW.owns((CURRENT+1)as u8){H5_X86_STATUS=4;return 0;}
            if FLS.exit_context(CURRENT).is_err(){serial::line("H5K: PE32_FLS_CALLBACK_CLEANUP_REQUIRED");H5_X86_STATUS=4;return 0;}
            TH[CURRENT].state=DONE;TH[CURRENT].exit=a[0];
            if SYNC_ACTIVE{SYNC.abandon((CURRENT+1)as u8);sync_wake();}
            for i in 0..THREADS{if TH[i].state==WAITING&&TH[i].wait==CURRENT{TH[i].state=READY;TH[i].regs[6]=0;}}
            if let Some(next)=th_next(){th_switch(frame,next);return frame[6]as u32;}
            // All threads completed or no runnable thread remains. Do not fake process success.
            if TH.iter().all(|t|matches!(t.state,UNUSED|DONE)){EXIT=a[0];H5_X86_STATUS=1;}else{H5_X86_STATUS=4;}0
        },
        54=>{
            let Some(i)=th_index(a[0])else{return th_error(6,u32::MAX);};
            if TH[i].state==DONE{return 0;}
            if a[1]==0{return 258;}
            if a[1]!=u32::MAX{return th_error(50,u32::MAX);}
            if i==CURRENT{return th_error(1131,u32::MAX);}
            let Some(next)=th_next()else{return th_error(1131,u32::MAX);};
            TH[CURRENT].state=WAITING;TH[CURRENT].wait=i;frame[6]=0;
            th_switch(frame,next);frame[6]as u32
        },
        55=>{
            let Some(i)=th_index(a[0])else{return th_error(6,0);};
            let Some(p)=guest_ptr(a[1],4,true)else{return th_error(87,0);};
            ptr::write_unaligned(p.cast::<u32>(),TH[i].exit);1
        },
        56=>{
            if a[0]!=0{return th_error(50,0);}
            if let Some(next)=th_next(){frame[6]=0;th_switch(frame,next);return frame[6]as u32;}0
        },
        57=>TH_PSEUDO,
        58=>{
            let Some(i)=th_index(a[0])else{return th_error(6,u32::MAX);};
            if TH[i].state==SUSPENDED{TH[i].state=READY;1}else if TH[i].state==DONE{th_error(6,u32::MAX)}else{0}
        },
        _=>th_error(120,0)
    }
}
#[no_mangle]extern "efiapi" fn h5_x86_thread_dispatch(frame:*mut [u64;12]){unsafe{
    let f=&mut *frame;let id=f[6]as u32;
    if id>=API_COUNT as u32||f[7]!=BASE+(pe32::SHIM+id as usize*16+7)as u64||stack_arg(f[10],0).is_none(){H5_X86_STATUS=4;return;}
    let value=if H5_X86_THREADS_ACTIVE==1&&matches!(id,117|118){
        CALLS[id as usize]+=1;serial::metric("H5K: PE32_API_ID=",id as u64);
        match srw_call(id as usize,f[10]){
            Ok(v)=>v,
            Err(1131)=>{
                let Some(a)=stack_arg(f[10],1)else{H5_X86_STATUS=4;return;};
                let Some(next)=th_next()else{H5_X86_STATUS=4;return;};
                SRW_WAIT[CURRENT]=Some((a,id==117));TH[CURRENT].state=WAITING;TH[CURRENT].wait=THREADS+2;
                f[6]=0;th_switch(f,next);f[6]as u32
            },
            Err(e)=>{put(current_teb()+0x34,e);H5_X86_STATUS=4;0}
        }
    }else if H5_X86_THREADS_ACTIVE==1&&id==88{
        // Enter is the only blocking critical-section API. Keep the guest's
        // saved return frame until the current owner releases and transfers ownership.
        CALLS[id as usize]+=1;serial::metric("H5K: PE32_API_ID=",id as u64);
        match critical_call(id as usize,f[10]){
            Ok(v)=>v,
            Err(1131)=>{
                let Some(a)=stack_arg(f[10],1)else{H5_X86_STATUS=4;return;};
                let Some(next)=th_next()else{H5_X86_STATUS=4;return;};
                CRITICAL_WAIT[CURRENT]=a;TH[CURRENT].state=WAITING;TH[CURRENT].wait=THREADS+1;
                f[6]=0;th_switch(f,next);f[6]as u32
            },
            Err(e)=>{put(current_teb()+0x34,e);H5_X86_STATUS=4;0}
        }
    }else if SYNC_ACTIVE&&H5_X86_THREADS_ACTIVE==1&&((64..=74).contains(&id)||matches!(id,37|54)&&stack_arg(f[10],1).is_some_and(crate::pe32_sync::Table::is_handle)){
        CALLS[id as usize]+=1;serial::metric("H5K: PE32_API_ID=",id as u64);sync_api(id,f)
    }else if H5_X86_PROCESS_ACTIVE==1&&matches!(id,0|37|54|55|59..=63){
        CALLS[id as usize]+=1;serial::metric("H5K: PE32_API_ID=",id as u64);process_api(id,f)
    }else if H5_X86_THREADS_ACTIVE==1&&(id==37||(52..59).contains(&id)){
        CALLS[id as usize]+=1;serial::metric("H5K: PE32_API_ID=",id as u64);thread_api(id,f)
    }else{h5_x86_dispatch(id,f[10],f[7])};
    f[6]=value as u64;
}}
pub fn thread_probe()->bool{unsafe{
    const EXE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-threads.exe");
    const GUARD:&[u8]=include_bytes!("../target/hi5-fixture/pe32-threads-guard.exe");
    if BASE==0||H5_X86_ACTIVE!=0{return false;}
    let result=(||->Result<(),&'static str>{
        for guard in [false,true,false]{
            MODULE=None;TH=[EMPTY_THREAD;THREADS];CURRENT=0;SWITCHES=0;TH[0].state=READY;
            let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
            let base=BASE as u32;
            let r=pe32::map_module(if guard{GUARD}else{EXE},image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
            ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
            map_pages(&r);setup_env(image);
            for i in 1..THREADS{page(thread_teb(i),7|NX);let(lo,hi)=thread_stack(i);for p in(lo..hi).step_by(4096){page(p,7|NX);}}
            let target=base+(pe32::SHIM+53*16)as u32;
            // stdcall thread return trampoline: push return code, call ExitThread, UD2.
            let mut code=[0x50,0xb8,0,0,0,0,0xff,0xd0,0x0f,0x0b];
            code[2..6].copy_from_slice(&target.to_le_bytes());image[TRAMP..TRAMP+code.len()].copy_from_slice(&code);
            H5_X86_THREADS_ACTIVE=1;let status=run(r.entry as u64,BASE+TOP as u64-16,200);H5_X86_THREADS_ACTIVE=0;
            serial::metric("H5K: PE32_THREADS_STATUS=",status);serial::metric("H5K: PE32_THREADS_EXIT=",EXIT as u64);serial::metric("H5K: PE32_THREAD_SWITCHES=",SWITCHES as u64);
            if guard{if status!=2||H5_X86_FAULT!=BASE+thread_stack(1).0 as u64-4||CURRENT!=1||SWITCHES!=1{return Err("Native PE32 thread guard fault");}continue;}
            if status!=1||EXIT!=73||SWITCHES<4||CURRENT!=0||TH[1].state!=DONE||TH[2].state!=DONE||TH[1].exit!=41||TH[2].exit!=42||TH[1].handle||TH[2].handle||TLS_MASK!=0||CALLS[52..59].contains(&0){return Err("Native PE32 thread qualification");}
        }Ok(())
    })();
    H5_X86_THREADS_ACTIVE=0;TH=[EMPTY_THREAD;THREADS];CURRENT=0;SWITCHES=0;
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_COOPERATIVE_THREADS_OK");true},Err(e)=>{serial::line(e);false}}
}}
// Process-local synchronization objects, explicitly enabled only for the pinned
// threaded fixture. No shared namespace or cross-process object inheritance.
use crate::pe32_sync::{self as sync,Table as SyncTable};
static mut SYNC_ACTIVE:bool=false;
static mut SYNC:SyncTable=SyncTable::new();
#[derive(Clone,Copy)]struct SyncWait{handles:[u32;sync::MAX_WAIT],len:usize,all:bool}
const NO_WAIT:SyncWait=SyncWait{handles:[0;sync::MAX_WAIT],len:0,all:false};
static mut SYNC_WAIT:[SyncWait;THREADS]=[NO_WAIT;THREADS];
static mut SYNC_WAKE_COUNT:usize=0;
unsafe fn sync_reset(){SYNC=SyncTable::new();SYNC_WAIT=[NO_WAIT;THREADS];SYNC_WAKE_COUNT=0;}
unsafe fn sync_wake(){
    for i in 0..THREADS{
        let w=SYNC_WAIT[i];
        if w.len==0||TH[i].state!=WAITING{continue;}
        match SYNC.wait(&w.handles[..w.len],w.all,(i+1)as u8){
            Ok(Some(v))=>{TH[i].state=READY;TH[i].regs[6]=v as u64;SYNC_WAIT[i]=NO_WAIT;SYNC_WAKE_COUNT+=1;},
            Ok(None)=>{},
            Err(e)=>{put(thread_teb(i)+0x34,e);TH[i].state=READY;TH[i].regs[6]=u32::MAX as u64;SYNC_WAIT[i]=NO_WAIT;}
        }
    }
}
unsafe fn sync_wait(frame:&mut[u64;12],w:SyncWait,timeout:u32)->u32{
    match SYNC.wait(&w.handles[..w.len],w.all,(CURRENT+1)as u8){
        Err(e)=>return th_error(e,u32::MAX),
        Ok(Some(v))=>return v,
        Ok(None)=>{}
    }
    if timeout==0{return sync::TIMEOUT;}
    if timeout!=u32::MAX{return th_error(50,u32::MAX);}
    let Some(next)=th_next()else{return th_error(1131,u32::MAX);};
    TH[CURRENT].state=WAITING;TH[CURRENT].wait=THREADS;SYNC_WAIT[CURRENT]=w;frame[6]=0;
    th_switch(frame,next);frame[6]as u32
}
unsafe fn sync_api(id:u32,frame:&mut[u64;12])->u32{
    let mut a=[0u32;4];
    let count=match id{37=>1,54=>2,64..=74=>SYNC_STACK_BYTES[(id-64)as usize]as usize/4,_=>0};
    for i in 0..count{let Some(v)=stack_arg(frame[10],i+1)else{H5_X86_STATUS=4;return 0;};a[i]=v;}
    let r=match id{
        37=>{
            if SYNC_WAIT.iter().any(|w|w.handles[..w.len].contains(&a[0])){return th_error(170,0);}
            SYNC.close(a[0]).map(|_|1)
        },
        54=>{let mut w=NO_WAIT;w.len=1;w.handles[0]=a[0];return sync_wait(frame,w,a[1]);},
        64|65=>{if a[0]!=0||a[3]!=0{return th_error(50,0);}SYNC.event(a[1]!=0,a[2]!=0)},
        66|67=>SYNC.set(a[0],id==66).map(|_|1),
        68|69=>{if a[0]!=0||a[2]!=0{return th_error(50,0);}SYNC.mutex(if a[1]!=0{(CURRENT+1)as u8}else{0})},
        70=>SYNC.release_mutex(a[0],(CURRENT+1)as u8).map(|_|1),
        71|72=>{if a[0]!=0||a[3]!=0{return th_error(50,0);}SYNC.semaphore(a[1],a[2])},
        73=>{
            let out=if a[2]==0{None}else{let Some(p)=guest_ptr(a[2],4,true)else{return th_error(87,0);};Some(p)};
            SYNC.release_semaphore(a[0],a[1]).map(|old|{if let Some(p)=out{ptr::write_unaligned(p.cast::<u32>(),old);}1})
        },
        74=>{
            let len=a[0]as usize;
            if len==0||len>sync::MAX_WAIT{return th_error(87,u32::MAX);}
            let Some(p)=guest_ptr(a[1],len*4,false)else{return th_error(87,u32::MAX);};
            let mut w=NO_WAIT;w.len=len;w.all=a[2]!=0;
            for i in 0..len{w.handles[i]=ptr::read_unaligned(p.add(i*4).cast::<u32>());}
            return sync_wait(frame,w,a[3]);
        },
        _=>Err(120)
    };
    match r{Ok(v)=>{if matches!(id,66|70|73){sync_wake();}v},Err(e)=>th_error(e,0)}
}
pub fn sync_probe()->bool{unsafe{
    const EXE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-sync.exe");
    if BASE==0||H5_X86_ACTIVE!=0{return false;}
    let result=(||->Result<(),&'static str>{
        for _ in 0..2{
            MODULE=None;TH=[EMPTY_THREAD;THREADS];CURRENT=0;SWITCHES=0;TH[0].state=READY;sync_reset();
            let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
            let base=BASE as u32;
            let r=pe32::map_module(EXE,image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
            ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
            map_pages(&r);setup_env(image);
            for i in 1..THREADS{page(thread_teb(i),7|NX);let(lo,hi)=thread_stack(i);for p in(lo..hi).step_by(4096){page(p,7|NX);}}
            let target=base+(pe32::SHIM+53*16)as u32;
            let mut code=[0x50,0xb8,0,0,0,0,0xff,0xd0,0x0f,0x0b];
            code[2..6].copy_from_slice(&target.to_le_bytes());image[TRAMP..TRAMP+code.len()].copy_from_slice(&code);
            SYNC_ACTIVE=true;H5_X86_THREADS_ACTIVE=1;
            let status=run(r.entry as u64,BASE+TOP as u64-16,300);
            H5_X86_THREADS_ACTIVE=0;SYNC_ACTIVE=false;
            serial::metric("H5K: PE32_SYNC_STATUS=",status);serial::metric("H5K: PE32_SYNC_EXIT=",EXIT as u64);
            serial::metric("H5K: PE32_SYNC_WAKE_COUNT=",SYNC_WAKE_COUNT as u64);
            if status!=1||EXIT!=73||CURRENT!=0||TH[1].state!=DONE||TH[2].state!=DONE||TH[1].exit!=41||TH[2].exit!=42||
                TH[1].handle||TH[2].handle||!SYNC.closed()||SYNC_WAIT.iter().any(|w|w.len!=0)||SYNC_WAKE_COUNT<3||
                CALLS[64..75].contains(&0){return Err("PE32 synchronization qualification");}
        }Ok(())
    })();
    SYNC_ACTIVE=false;H5_X86_THREADS_ACTIVE=0;sync_reset();TH=[EMPTY_THREAD;THREADS];CURRENT=0;SWITCHES=0;
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_SYNC_OBJECTS_OK");true},Err(e)=>{serial::line(e);false}}
}}
// Two independently loaded PE32 instances at the same guest virtual address.
// The parent identity window is replaced by a distinct 2 MiB child backing
// during execution. Only one process is runnable on the CPU at any instant.
const CHILD_BYTES:usize=0x200000;
const PH:u32=0x63001;
const PTH:u32=0x63002;
const SELF_PROCESS:u32=u32::MAX;
static mut PROC_CHILD:bool=false;
static mut PROC_STATE:u8=0; // 0 absent, 1 ready, 2 running, 3 exited
static mut PROC_HANDLE:bool=false;
static mut PROC_THREAD_HANDLE:bool=false;
static mut PROC_EXIT:u32=259;
static mut PROC_SWITCHES:usize=0;
static mut PROC_PARENT_FRAME:[u64;12]=[0;12];
static mut PROC_PARENT_FX:[u8;512]=[0;512];
static mut PROC_PARENT_TLS:u32=0;
static mut PROC_CHILD_ENTRY:u32=0;
static mut PROC_PARENT_PT:[u64;PAGE_COUNT]=[0;PAGE_COUNT];
static mut PROC_CHILD_PT:[u64;PAGE_COUNT]=[0;PAGE_COUNT];
unsafe fn process_id()->u32{if H5_X86_PROCESS_ACTIVE==1&&PROC_CHILD{2}else{1}}
unsafe fn proc_error(e:u32,v:u32)->u32{put(TEB+0x34,e);v}
unsafe fn proc_reset(){
    PROC_CHILD=false;PROC_STATE=0;PROC_HANDLE=false;PROC_THREAD_HANDLE=false;PROC_EXIT=259;
    PROC_SWITCHES=0;PROC_PARENT_FRAME=[0;12];PROC_PARENT_FX=[0;512];PROC_PARENT_TLS=0;PROC_CHILD_ENTRY=0;
    PROC_PARENT_PT.fill(0);PROC_CHILD_PT.fill(0);
}
unsafe fn proc_map(table:*const u64){
    ptr::copy_nonoverlapping(table,ptr::addr_of_mut!(PT).cast::<u64>(),PAGE_COUNT);
    let root=cpu::cr3();asm!("mov cr3,{}",in(reg)root,options(nostack,preserves_flags));
    platform::x86_set_teb((BASE+TEB as u64)as u32);
}
unsafe fn proc_start(frame:&mut[u64;12]){
    PROC_PARENT_FRAME=*frame;PROC_PARENT_FRAME[6]=0;
    PROC_PARENT_FX=H5_X86_GUEST_FX.0;PROC_PARENT_TLS=TLS_MASK;
    ptr::copy_nonoverlapping(ptr::addr_of!(PT).cast::<u64>(),ptr::addr_of_mut!(PROC_PARENT_PT).cast::<u64>(),PAGE_COUNT);
    proc_map(ptr::addr_of!(PROC_CHILD_PT).cast::<u64>());
    PROC_CHILD=true;PROC_STATE=2;PROC_SWITCHES+=1;TLS_MASK=0;
    *frame=[0;12];frame[7]=PROC_CHILD_ENTRY as u64;frame[8]=0x3b;frame[9]=0x202;frame[10]=BASE+TOP as u64-16;frame[11]=0x1b;
    H5_X86_GUEST_FX.0=[0;512];H5_X86_GUEST_FX.0[..2].copy_from_slice(&0x037fu16.to_le_bytes());H5_X86_GUEST_FX.0[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());
}
unsafe fn proc_finish(frame:&mut[u64;12],code:u32){
    proc_map(ptr::addr_of!(PROC_PARENT_PT).cast::<u64>());
    PROC_CHILD=false;PROC_STATE=3;PROC_EXIT=code;PROC_SWITCHES+=1;
    TLS_MASK=PROC_PARENT_TLS;H5_X86_GUEST_FX.0=PROC_PARENT_FX;
    *frame=PROC_PARENT_FRAME;
}
unsafe fn proc_name(a:u32,wide:bool)->Option<bool>{
    let name=b"hi5-child.exe\0";let step=if wide{2}else{1};
    for (i,&expected) in name.iter().enumerate(){
        let p=guest_ptr(a.checked_add((i*step)as u32)?,step,false)?;
        let ch=if wide{ptr::read_unaligned(p.cast::<u16>())}else{*p as u16};
        if ch>127||!(ch as u8).eq_ignore_ascii_case(&expected){return Some(false);}
    }Some(true)
}
unsafe fn process_api(id:u32,frame:&mut[u64;12])->u32{
    let n=match id{0|37|63=>1,54|55|62=>2,59|60=>10,61=>0,_=>0};
    let mut a=[0u32;10];for i in 0..n{let Some(v)=stack_arg(frame[10],i+1)else{H5_X86_STATUS=4;return 0;};a[i]=v;}
    match id{
        0=>{if PROC_CHILD{proc_finish(frame,a[0]);0}else{EXIT=a[0];H5_X86_STATUS=1;0}},
        37=>{
            if PROC_CHILD{return proc_error(6,0);}
            match a[0]{PH if PROC_HANDLE=>{PROC_HANDLE=false;1},PTH if PROC_THREAD_HANDLE=>{PROC_THREAD_HANDLE=false;1},_=>proc_error(6,0)}
        },
        54=>{
            if PROC_CHILD||!(a[0]==PH&&PROC_HANDLE||a[0]==PTH&&PROC_THREAD_HANDLE){return proc_error(6,u32::MAX);}
            if PROC_STATE==3{return 0;}if a[1]==0{return 258;}if a[1]!=u32::MAX{return proc_error(50,u32::MAX);}
            if PROC_STATE!=1{return proc_error(1131,u32::MAX);}
            proc_start(frame);0
        },
        55|62=>{
            let own=if id==55{a[0]==TH_PSEUDO}else{a[0]==SELF_PROCESS};
            let child=!PROC_CHILD&&if id==55{a[0]==PTH&&PROC_THREAD_HANDLE}else{a[0]==PH&&PROC_HANDLE};
            if !own&&!child{return proc_error(6,0);}
            let Some(p)=guest_ptr(a[1],4,true)else{return proc_error(87,0);};
            ptr::write_unaligned(p.cast::<u32>(),if child{PROC_EXIT}else{259});1
        },
        59|60=>{
            if PROC_CHILD{return proc_error(5,0);}
            if a[1..8].iter().any(|&x|x!=0){return proc_error(50,0);}
            match proc_name(a[0],id==60){Some(true)=>{},Some(false)=>return proc_error(2,0),None=>return proc_error(87,0)}
            let Some(si)=guest_ptr(a[8],68,false)else{return proc_error(87,0);};
            if ptr::read_unaligned(si.cast::<u32>())!=68||core::slice::from_raw_parts(si.add(4),64).iter().any(|&b|b!=0){return proc_error(50,0);}
            let Some(pi)=guest_ptr(a[9],16,true)else{return proc_error(87,0);};
            if PROC_STATE!=0{return proc_error(8,0);}
            for (i,v) in [PH,PTH,2,2].into_iter().enumerate(){ptr::write_unaligned(pi.add(i*4).cast::<u32>(),v);}
            PROC_STATE=1;PROC_HANDLE=true;PROC_THREAD_HANDLE=true;1
        },
        61=>SELF_PROCESS,
        63=>{if a[0]==SELF_PROCESS{process_id()}else if !PROC_CHILD&&a[0]==PH&&PROC_HANDLE{2}else{proc_error(6,0)}},
        _=>proc_error(120,0)
    }
}
unsafe fn proc_child_page(phys:u64,off:usize,flags:u64){
    PROC_CHILD_PT[off/4096]=(phys+off as u64)|flags;
}
unsafe fn proc_stage_child(exe:&[u8],phys:u64)->Result<(),&'static str>{
    let image=core::slice::from_raw_parts_mut(phys as *mut u8,CHILD_BYTES);image.fill(0);
    let base=BASE as u32;
    let r=pe32::map_module(exe,image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
    for off in (0..r.headers.div_ceil(4096)*4096).step_by(4096){proc_child_page(phys,off,5|NX);}
    for sec in &r.sections{let flags=5|if sec.attr&0x80000000!=0{2}else{0}|if sec.attr&0x20000000==0{NX}else{0};
        for off in (sec.va..sec.va+sec.size.div_ceil(4096)*4096).step_by(4096){proc_child_page(phys,off,flags);}}
    // Same virtual shim, TEB and PEB layout, copied into distinct physical frames.
    for off in [pe32::SHIM,TEB,PEB]{
        ptr::copy_nonoverlapping((BASE+off as u64)as *const u8,image.as_mut_ptr().add(off),4096);
        proc_child_page(phys,off,if off==pe32::SHIM{5}else{7|NX});
    }
    for off in (STACK..TOP).step_by(4096){proc_child_page(phys,off,7|NX);}
    for (off,v) in [(TEB+0x20,2u32),(TEB+0x24,2u32)]{image[off..off+4].copy_from_slice(&v.to_le_bytes());}
    PROC_CHILD_ENTRY=r.entry;Ok(())
}
pub fn process_probe()->bool{unsafe{
    const A:&[u8]=include_bytes!("../target/hi5-fixture/pe32-process.exe");
    const W:&[u8]=include_bytes!("../target/hi5-fixture/pe32-process-wide.exe");
    if BASE==0||H5_X86_ACTIVE!=0{return false;}
    let layout=alloc::alloc::Layout::from_size_align(CHILD_BYTES,4096).unwrap();
    let child=alloc::alloc::alloc_zeroed(layout);
    if child.is_null(){return false;}
    let phys=child as u64;
    let result=(||->Result<(),&'static str>{
        if phys.checked_add(CHILD_BYTES as u64).is_none_or(|end|end>0x1_0000_0000||phys<BASE+WINDOW as u64&&BASE<end)||
            !(0..CHILD_BYTES).step_by(4096).all(|off|cpu::writable_identity(phys+off as u64)){return Err("PE32 child backing geometry");}
        for exe in [A,W]{
            proc_reset();MODULE=None;
            let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
            let base=BASE as u32;
            let r=pe32::map_module(exe,image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
            ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&r);setup_env(image);
            proc_stage_child(exe,phys)?;
            H5_X86_PROCESS_ACTIVE=1;let status=run(r.entry as u64,BASE+TOP as u64-16,200);H5_X86_PROCESS_ACTIVE=0;
            serial::metric("H5K: PE32_PROCESS_STATUS=",status);serial::metric("H5K: PE32_PROCESS_EXIT=",EXIT as u64);
            serial::metric("H5K: PE32_CHILD_EXIT=",PROC_EXIT as u64);serial::metric("H5K: PE32_PROCESS_SWITCHES=",PROC_SWITCHES as u64);
            if status!=1||EXIT!=73||PROC_CHILD||PROC_STATE!=3||PROC_EXIT!=42||PROC_SWITCHES!=2||
                PROC_HANDLE||PROC_THREAD_HANDLE||TLS_MASK!=0||CALLS[59..64].contains(&0){return Err("PE32 process lifecycle qualification");}
        }Ok(())
    })();
    H5_X86_PROCESS_ACTIVE=0;proc_reset();ptr::write_bytes(child,0,CHILD_BYTES);alloc::alloc::dealloc(child,layout);
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_CHILD_PROCESS_OK");true},Err(e)=>{serial::line(e);false}}
}}
// Execute the extracted, byte-pinned immediate MSI Type 1 DLL action.
// No arbitrary custom-action code or persistent effects are authorized.
unsafe fn msi_run(plan:crate::msi_native::NativePlan)->Result<crate::msi_native::Properties,&'static str>{
    MODULE=None;
    let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
    let base=BASE as u32;
    let dll=pe32::map_module(&plan.dll,image,base,true,|dll,s|{
        let pe32::Symbol::Name(n)=s else{return None;};
        let k=pe32::api(dll,n)?;
        if k!=0&&!(75..79).contains(&k){return None;}Some(base+(pe32::SHIM+k*16)as u32)
    })?;
    if dll.entry!=0{return Err("MSI DLL initializer unsupported");}
    let entry=pe32::export(&dll,image,pe32::Symbol::Name(&plan.target))?;
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&dll);setup_env(image);
    // stdcall action returns EAX=UINT; only this return trampoline marks completion.
    let target=base+(pe32::SHIM+MSI_RETURN*16)as u32;
    let mut code=[0x50,0xb8,0,0,0,0,0xff,0xd0,0x0f,0x0b];
    code[2..6].copy_from_slice(&target.to_le_bytes());image[TRAMP..TRAMP+code.len()].copy_from_slice(&code);
    put(TOP-8,base+TRAMP as u32);put(TOP-4,crate::msi_native::HANDLE);
    MSI_SESSION=Some(crate::msi_native::Session::new(plan.props));MSI_RETURNED=false;
    let status=run(entry as u64,BASE+TOP as u64-8,100);
    let session=MSI_SESSION.take().ok_or("MSI session lost")?;
    serial::metric("H5K: PE32_MSI_STATUS=",status);serial::metric("H5K: PE32_MSI_RETURN=",EXIT as u64);
    if status!=1||!MSI_RETURNED||CALLS[75..79].contains(&0){return Err("MSI action did not return normally");}
    if EXIT!=0{return Err("MSI action returned failure");}
    Ok(session.finish())
}
pub fn msi_native_probe()->bool{unsafe{
    const DLL:&[u8]=include_bytes!("../target/hi5-fixture/pe32-msi-action.dll");
    const GOOD:&[u8]=include_bytes!("../target/hi5-fixture/pe32-msi-success.msi");
    const FAIL:&[u8]=include_bytes!("../target/hi5-fixture/pe32-msi-fail.msi");
    const EXIT0:&[u8]=include_bytes!("../target/hi5-fixture/pe32-msi-exit.msi");
    const FAULT:&[u8]=include_bytes!("../target/hi5-fixture/pe32-msi-xfault.msi");
    const INVALID:&[u8]=include_bytes!("../target/hi5-fixture/pe32-msi-invalid.msi");
    const TAMPERED:&[u8]=include_bytes!("../target/hi5-fixture/pe32-msi-tampered.msi");
    if BASE==0||H5_X86_ACTIVE!=0{return false;}
    let result=(||->Result<(),&'static str>{
        use crate::msi_native::{Bytes,plan};
        if plan(&mut Bytes(INVALID),DLL).is_ok()||plan(&mut Bytes(TAMPERED),DLL).is_ok(){return Err("Unsupported MSI action accepted");}
        for (pkg,expected) in [(GOOD,0u32),(FAIL,1603),(EXIT0,0),(FAULT,0),(GOOD,0)]{
            let p=plan(&mut Bytes(pkg),DLL)?;
            if p.props.iter().any(|(k,_)|k=="RESULT"){return Err("MSI fixture initial state");}
            let r=msi_run(p);
            if core::ptr::eq(pkg,GOOD){
                let props=r?;
                if !props.iter().any(|(k,v)|k=="RESULT"&&v=="native-ok")||EXIT!=0||!MSI_RETURNED{return Err("MSI property commit");}
            }else{
                if r.is_ok()||MSI_SESSION.is_some(){return Err("Failed action committed properties");}
                if core::ptr::eq(pkg,FAIL){if EXIT!=expected||!MSI_RETURNED||H5_X86_STATUS!=1{return Err("MSI failure return");}}
                else if core::ptr::eq(pkg,EXIT0){if EXIT!=0||MSI_RETURNED||H5_X86_STATUS!=1{return Err("MSI direct exit accepted");}}
                else if H5_X86_STATUS!=2||MSI_RETURNED{return Err("MSI fault handling");}
            }
        }Ok(())
    })();
    MSI_SESSION=None;MSI_RETURNED=false;MODULE=None;
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_MSI_NATIVE_ACTION_OK");true},Err(e)=>{serial::line(e);false}}
}}
unsafe fn guest_ptr(a:u32,n:usize,w:bool)->Option<*mut u8>{
    <RegistryMem32 as crate::live_registry::Memory>::ptr(&RegistryMem32,a as u64,n,w)
}
// Private physical backing remains supervisor-accessible while guest access is revoked.
// Every permission transition invalidates the affected guest translation.
unsafe fn vm_page(off:usize,flags:u64,zero:bool){
    let addr=BASE+off as u64;
    if zero{page(off,3|NX);asm!("invlpg [{}]",in(reg)addr,options(nostack,preserves_flags));ptr::write_bytes(addr as *mut u8,0,4096);}
    page(off,flags);asm!("invlpg [{}]",in(reg)addr,options(nostack,preserves_flags));
}
pub fn io_probe()->bool{unsafe{
    const EXE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-io.exe");
    if BASE==0||H5_X86_ACTIVE!=0{return false;}
    let result=(||->Result<(),&'static str>{
        MODULE=None;
        let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
        let base=BASE as u32;
        let r=pe32::map_module(EXE,image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
        ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&r);setup_env(image);
        crate::x86_io::reset();for off in (0x200000..WINDOW).step_by(4096){page(off,3|NX);}
        IO_ACTIVE=true;let status=run(r.entry as u64,BASE+TOP as u64-16,200);IO_ACTIVE=false;
        serial::metric("H5K: PE32_IO_STATUS=",status);serial::metric("H5K: PE32_IO_EXIT=",EXIT as u64);
        if status!=1||EXIT!=73||CALLS[29..52].iter().any(|v|*v==0){return Err("PE32 I/O fixture failed");}
        Ok(())
    })();
    IO_ACTIVE=false;crate::x86_io::reset();ptr::write_bytes(BASE as *mut u8,0,WINDOW);
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_FILES_VM_ABI_OK");true},Err(e)=>{serial::line(e);false}}
}}
// Only the embedded read-only fixture may attach an explicit native share.
pub fn native_file_probe(fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,folder:u32)->Result<(),&'static str>{unsafe{
    const EXE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-native-file.exe");
    if BASE==0||H5_X86_ACTIVE!=0{return Err("Native file guest unavailable");}
    let result=(||->Result<(),&'static str>{
        MODULE=None;
        let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
        let base=BASE as u32;
        let r=pe32::map_module(EXE,image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
        ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&r);setup_env(image);
        crate::x86_io::reset();
        crate::x86_io::attach_native(fs,disk,folder).map_err(|_|"Native large share rejected")?;
        IO_ACTIVE=true;let status=run(r.entry as u64,BASE+TOP as u64-16,300);IO_ACTIVE=false;
        serial::metric("H5K: PE32_NATIVE_FILE_STATUS=",status);serial::metric("H5K: PE32_NATIVE_FILE_EXIT=",EXIT as u64);
        if status!=1||EXIT!=73{return Err("PE32 native file fixture failed");}
        serial::line("H5K: PE32_NATIVE_LARGE_FILE_OK");Ok(())
    })();
    IO_ACTIVE=false;crate::x86_io::reset();ptr::write_bytes(BASE as *mut u8,0,WINDOW);
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);result
}}
#[no_mangle]extern "efiapi" fn h5_x86_sparse_fault(addr:u64,error:u64)->u32{
    unsafe{crate::pe32_sparse::handle(addr,error)as u32}
}
pub fn sparse_probe()->bool{unsafe{
    let high=crate::pe32_sparse::base();
    if BASE==0||H5_X86_ACTIVE!=0{return false;}
    if high==0{serial::line("H5K: PE32_SPARSE_VA_UNAVAILABLE");return true;}
    let result=(||->Result<(),&'static str>{
        // Recreate the image for every test, including after deliberate faults.
        for mode in [0u32,1,2,3,4,0]{
            MODULE=None;
            let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
            ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
            setup_env(image);put(PEB+8,high as u32);put(TEB+0x34,mode);
            let entry=crate::pe32_sparse::prepare((BASE+pe32::SHIM as u64)as u32)?;
            let flags:u64;asm!("pushfq","pop {}",out(reg)flags);asm!("cli",options(nomem,nostack));
            let Some(old)=platform::sparse_map(high,crate::pe32_sparse::table())else{
                asm!("push {}","popfq",in(reg)flags);return Err("PE32 sparse mapping unavailable");
            };
            H5_X86_SPARSE_ACTIVE=1;
            let status=run(entry,BASE+TOP as u64-16,100);
            H5_X86_SPARSE_ACTIVE=0;
            platform::sparse_unmap(high,old);
            asm!("push {}","popfq",in(reg)flags);
            let pages=crate::pe32_sparse::resident();let faults=crate::pe32_sparse::faults();
            serial::metric("H5K: PE32_SPARSE_MODE=",mode as u64);
            serial::metric("H5K: PE32_SPARSE_STATUS=",status);
            serial::metric("H5K: PE32_SPARSE_EXIT=",EXIT as u64);
            serial::metric("H5K: PE32_SPARSE_FAULT_ADDR=",H5_X86_FAULT);
            serial::metric("H5K: PE32_SPARSE_RESIDENT_BYTES=",(pages*4096)as u64);
            crate::pe32_sparse::clear();
            if pages!=faults||pages==0||pages>(if mode==4{64}else{16}){return Err("PE32 sparse resident accounting");}
            if mode==0{
                if status!=1||EXIT!=73||pages<6||CALLS[0]!=1||CALLS[1]!=1{return Err("PE32 sparse guest exit");}
            }else{
                if status!=2||H5_X86_FAULT<high||H5_X86_FAULT>=high+0x10000000{return Err("PE32 sparse containment");}
                if mode==1&&H5_X86_FAULT!=entry{return Err("PE32 sparse code write fault");}
                if mode==3&&H5_X86_FAULT!=high+0xff00000{return Err("PE32 sparse out of image fault");}
                if mode==4&&pages!=64{return Err("PE32 sparse pool bound");}
            }
        }Ok(())
    })();
    crate::pe32_sparse::clear();
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_SPARSE_EXECUTION_OK");true},Err(e)=>{serial::line(e);false}}
}}
pub fn startup_probe()->bool{unsafe{
    const EXE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-startup.exe");
    if !crate::pe32_startup::self_test()||!crate::pe32_startup::feature_test()||BASE==0||H5_X86_ACTIVE!=0{return false;}
    if crate::security::clock_status()==0{serial::line("H5K: PE32_STARTUP_CLOCK_UNAVAILABLE");return true;}
    let result=(||->Result<(),&'static str>{
        MODULE=None;
        let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
        let base=BASE as u32;
        let r=pe32::map_module(EXE,image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
        ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&r);setup_env(image);
        let status=run(r.entry as u64,BASE+TOP as u64-16,100);
        serial::metric("H5K: PE32_STARTUP_EXIT=",EXIT as u64);
        if status!=1||EXIT!=73||CALLS[80..85].contains(&0){return Err("PE32 clock ABI fixture failed");}
        Ok(())
    })();
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_STARTUP_CLOCK_APIS_OK");serial::line("H5K: PE32_PROCESSOR_FEATURE_API_OK");true},Err(e)=>{serial::line(e);false}}
}}
pub fn critical_probe()->bool{unsafe{
    const EXE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-critical.exe");
    if !crate::pe32_critical::self_test()||!crate::pe32_srw::self_test()||BASE==0||H5_X86_ACTIVE!=0{return false;}
    let result=(||->Result<(),&'static str>{
        for _ in 0..2{
            MODULE=None;TH=[EMPTY_THREAD;THREADS];CURRENT=0;SWITCHES=0;TH[0].state=READY;
            let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
            let base=BASE as u32;
            let r=pe32::map_module(EXE,image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
            ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&r);setup_env(image);
            for i in 1..THREADS{page(thread_teb(i),7|NX);let(lo,hi)=thread_stack(i);for p in(lo..hi).step_by(4096){page(p,7|NX);}}
            let target=base+(pe32::SHIM+53*16)as u32;
            let mut code=[0x50,0xb8,0,0,0,0,0xff,0xd0,0x0f,0x0b];
            code[2..6].copy_from_slice(&target.to_le_bytes());image[TRAMP..TRAMP+code.len()].copy_from_slice(&code);
            H5_X86_THREADS_ACTIVE=1;let status=run(r.entry as u64,BASE+TOP as u64-16,300);H5_X86_THREADS_ACTIVE=0;
            serial::metric("H5K: PE32_CRITICAL_EXIT=",EXIT as u64);
            serial::metric("H5K: PE32_CRITICAL_PEAK=",CRITICAL.peak()as u64);
            serial::metric("H5K: PE32_CRITICAL_WAKES=",CRITICAL_WAKES as u64);serial::metric("H5K: PE32_SRW_WAKES=",SRW_WAKES as u64);
            if status!=1||EXIT!=73||CURRENT!=0||TH[1].state!=DONE||TH[1].exit!=41||TH[1].handle||
                !CRITICAL.empty()||CRITICAL.peak()!=256||CRITICAL_WAIT.iter().any(|&a|a!=0)||CRITICAL_WAKES!=1||CALLS[85..92].contains(&0)||TH[2].state!=DONE||TH[2].exit!=42||TH[2].handle||!SRW.empty()||SRW_WAIT.iter().any(|a|a.is_some())||SRW_WAKES!=2||CALLS[116..123].contains(&0){
                return Err("PE32 native critical section qualification");
            }
        }Ok(())
    })();
    H5_X86_THREADS_ACTIVE=0;TH=[EMPTY_THREAD;THREADS];CURRENT=0;SWITCHES=0;
    CRITICAL=crate::pe32_critical::Table::new();CRITICAL_WAIT=[0;THREADS];SRW=crate::pe32_srw::Table::new();SRW_WAIT=[None;THREADS];
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_CRITICAL_SECTIONS_OK");serial::line("H5K: PE32_CRITICAL_CAPACITY_OK");serial::line("H5K: PE32_SRW_LOCKS_OK");true},Err(e)=>{serial::line(e);false}}
}}
pub fn fls_probe()->bool{unsafe{
    const EXE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-fls.exe");
    if !crate::pe32_fls::self_test()||BASE==0||H5_X86_ACTIVE!=0{return false;}
    let result=(||->Result<(),&'static str>{
        for _ in 0..2{
            MODULE=None;TH=[EMPTY_THREAD;THREADS];CURRENT=0;SWITCHES=0;TH[0].state=READY;
            let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
            let base=BASE as u32;
            let r=pe32::map_module(EXE,image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
            ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&r);setup_env(image);
            for i in 1..THREADS{page(thread_teb(i),7|NX);let(lo,hi)=thread_stack(i);for p in(lo..hi).step_by(4096){page(p,7|NX);}}
            let target=base+(pe32::SHIM+53*16)as u32;
            let mut code=[0x50,0xb8,0,0,0,0,0xff,0xd0,0x0f,0x0b];
            code[2..6].copy_from_slice(&target.to_le_bytes());image[TRAMP..TRAMP+code.len()].copy_from_slice(&code);
            H5_X86_THREADS_ACTIVE=1;let status=run(r.entry as u64,BASE+TOP as u64-16,300);H5_X86_THREADS_ACTIVE=0;
            serial::metric("H5K: PE32_FLS_EXIT=",EXIT as u64);
            if status!=1||EXIT!=73||CURRENT!=0||TH[1].state!=DONE||TH[1].exit!=41||TH[1].handle||
                TH[2].state!=DONE||TH[2].exit!=42||TH[2].handle||!FLS.empty()||CALLS[92..96].contains(&0){
                return Err("PE32 native FLS qualification");
            }
        }Ok(())
    })();
    H5_X86_THREADS_ACTIVE=0;TH=[EMPTY_THREAD;THREADS];CURRENT=0;SWITCHES=0;FLS=crate::pe32_fls::Table::new();
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_FLS_APIS_OK");true},Err(e)=>{serial::line(e);false}}
}}
pub fn sparse_vm_probe()->bool{unsafe{
    use crate::pe32_sparse as sparse;
    let high=sparse::base();
    if BASE==0||H5_X86_ACTIVE!=0{return false;}
    if high==0{serial::line("H5K: PE32_SPARSE_VM_UNAVAILABLE");return true;}
    let result=(||->Result<(),&'static str>{
        for mode in [0u32,1,2,0]{
            MODULE=None;
            let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
            ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
            setup_env(image);put(PEB+8,high as u32);put(TEB+0x34,mode);
            let entry=sparse::prepare_vm_fixture((BASE+pe32::SHIM as u64)as u32)?;
            let flags:u64;asm!("pushfq","pop {}",out(reg)flags);asm!("cli",options(nomem,nostack));
            let Some(old)=platform::sparse_map(high,sparse::table())else{
                asm!("push {}","popfq",in(reg)flags);return Err("Sparse VM aperture unavailable");
            };
            H5_X86_SPARSE_ACTIVE=1;SPARSE_VM_FIXTURE=true;
            let status=run(entry,BASE+TOP as u64-16,300);
            SPARSE_VM_FIXTURE=false;H5_X86_SPARSE_ACTIVE=0;
            platform::sparse_unmap(high,old);asm!("push {}","popfq",in(reg)flags);
            serial::metric("H5K: PE32_SPARSE_VM_MODE=",mode as u64);
            serial::metric("H5K: PE32_SPARSE_VM_STATUS=",status);
            serial::metric("H5K: PE32_SPARSE_VM_EXIT=",EXIT as u64);
            let pages=sparse::resident();
            if pages==0||pages!=sparse::faults()||pages>64{return Err("Sparse VM resident accounting");}
            sparse::clear();
            if mode==0{
                if status!=1||EXIT!=73||CALLS[31]<4||CALLS[32]<2||CALLS[1]==0||CALLS[3]==0{return Err("Sparse VM fixture ABI");}
            }else if status!=2||CALLS[31]==0||H5_X86_FAULT<high||H5_X86_FAULT>=high+0x10000000{
                return Err("Sparse VM permission containment");
            }
        }Ok(())
    })();
    SPARSE_VM_FIXTURE=false;H5_X86_SPARSE_ACTIVE=0;sparse::clear();
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_SPARSE_VM_APIS_OK");true},Err(e)=>{serial::line(e);false}}
}}
pub fn installer_startup_probe()->bool{unsafe{
    const EXE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-installer-startup.exe");
    if BASE==0||H5_X86_ACTIVE!=0||!crate::pe32_heap::self_test()||!crate::pe32_modules::self_test(){return false;}
    let result=(||->Result<(),&'static str>{
        for _ in 0..2{
            MODULE=None;
            let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
            let base=BASE as u32;
            let r=pe32::map_module(EXE,image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
            ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&r);setup_env(image);setup_startup_data(image);
            setup_static_tls(image,&[0x78,0x56,0x34,0x12,0,0,0,0])?;
            let fixture_entry=tls_entry_gate(image,base,r.entry,&[])?;
            STARTUP_FIXTURE=true;let status=run(fixture_entry,BASE+TOP as u64-16,300);STARTUP_FIXTURE=false;
            if read(STATIC_TLS_DONE)!=1||read(STATIC_TLS_DATA)!=0xabcdef01{return Err("PE32 static TLS fixture failed");}
            serial::metric("H5K: PE32_INSTALLER_STARTUP_EXIT=",EXIT as u64);
            if status!=1||EXIT!=73||CALLS[96..114].contains(&0)||CALLS[9]==0||CALLS[10]==0||CALLS[114]==0||CALLS[115]==0||!PROCESS_HEAP.empty()||ENV_BLOCKS.iter().any(|&a|a!=0)||!crate::x86_io::vm_empty()||CALLS[29..33].contains(&0)||CALLS[123..154].contains(&0)||ONCE_PENDING.is_some()||CALLS[64..68].contains(&0)||CALLS[54]==0||CALLS[37]==0||!SYNC.closed()||CALLS[62]==0||CALLS[63]==0{return Err("PE32 heap/environment/private VM/architecture fixture");}
        }Ok(())
    })();
    STARTUP_FIXTURE=false;STARTUP_EXCEPTION_FILTER=0;SYNC=SyncTable::new();PROCESS_HEAP=crate::pe32_heap::Heap::new();ENV_BLOCKS=[0;8];
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_INSTALLER_STARTUP_APIS_OK");serial::line("H5K: PE32_DYNAMIC_MODULE_APIS_OK");serial::line("H5K: PE32_INSTALLER_CRYPTO_APIS_OK");serial::line("H5K: PE32_INSTALLER_PRIVATE_VM_OK");serial::line("H5K: PE32_INSTALLER_ARCHITECTURE_OK");serial::line("H5K: PE32_INSTALLER_STARTUP_INFO_OK");serial::line("H5K: PE32_INSTALLER_NLS_OK");serial::line("H5K: PE32_INSTALLER_SLIST_OK");serial::line("H5K: PE32_INSTALLER_PRECISE_TIME_COMPAT_OK");serial::line("H5K: PE32_INSTALLER_STATIC_TLS_OK");serial::line("H5K: PE32_INSTALLER_CONDITION_EMPTY_OK");serial::line("H5K: PE32_INSTALLER_EXCEPTION_FILTER_OK");serial::line("H5K: PE32_INSTALLER_DLL_SEARCH_POLICY_OK");serial::line("H5K: PE32_INSTALLER_EVENTS_OK");serial::line("H5K: PE32_INSTALLER_VERSION_PROFILE_OK");serial::line("H5K: PE32_INSTALLER_PRODUCT_PROFILE_OK");serial::line("H5K: PE32_INSTALLER_TOPOLOGY_OK");serial::line("H5K: PE32_INSTALLER_INIT_ONCE_OK");serial::line("H5K: PE32_INSTALLER_WINMM_TIMER_OK");true},Err(e)=>{serial::line(e);false}}
}}
// Optional CI-only raw entry test of actual Google code, not an installer run.
pub fn chrome_entry_probe()->bool{unsafe{
    use crate::pe32_sparse as sparse;
    if !sparse::chrome_available(){serial::line("H5K: CHROME_ENTRY_DIAGNOSTIC_DISABLED");return true;}
    let high=sparse::base();
    if BASE==0||high==0||H5_X86_ACTIVE!=0{return false;}
    CHROME_REPORT=None;
    if !MANUAL_INSTALL{crate::x86_io::reset();REG=Some(crate::live_registry::Session::new(crate::live_registry::Hive::new()));}
    let result=(||->Result<(),&'static str>{
        MODULE=None;
        let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
        ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
        setup_env(image);setup_startup_data(image);put(PEB+8,high as u32);
        let count=sparse::CHROME_TRAP_COUNT;
        for off in (CHROME_TRAPS..CHROME_TRAPS+count*16).step_by(4096){page(off,5);}
        let entry=sparse::prepare_chrome((BASE+CHROME_TRAPS as u64)as u32)?;
        sparse::full_resource_check()?;
        let tls=sparse::chrome_static_tls(STATIC_TLS_LIMIT)?;
        setup_static_tls(image,&tls.data)?;
        let launch=tls_entry_gate(image,high as u32,entry as u32,&tls.callbacks)?;
        serial::metric("H5K: CHROME_STATIC_TLS_VECTOR=",(BASE+STATIC_TLS_VECTOR as u64));
        serial::metric("H5K: CHROME_STATIC_TLS_TEMPLATE_BYTES=",tls.data.len()as u64);
        serial::line("H5K: CHROME_STATIC_TLS_INITIALIZED");
        for i in 0..count{
            let p=CHROME_TRAPS+i*16;let mut code=[0xb8,0,0,0,0,0xcd,VECTOR as u8,0x0f,0x0b,0];
            if let Some((_,stack))=sparse::chrome_import(i).and_then(|(d,n)|crate::pe32_startup::import(d,n)){
                code[7]=0xc2;code[8]=stack;code[9]=0;
            }
            code[1..5].copy_from_slice(&(CHROME_ID+i as u32).to_le_bytes());
            image[p..p+code.len()].copy_from_slice(&code);
        }
        serial::metric("H5K: CHROME_RAW_ENTRY=",entry);
        CHROME_BLOCK=usize::MAX;CHROME_CALLER=0;CHROME_SERVICED=[0;API_COUNT];
        let flags:u64;asm!("pushfq","pop {}",out(reg)flags);asm!("cli",options(nomem,nostack));
        let Some(old)=platform::sparse_map(high,sparse::table())else{
            asm!("push {}","popfq",in(reg)flags);return Err("Chrome diagnostic aperture unavailable");
        };
        H5_X86_SPARSE_ACTIVE=1;CHROME_ENTRY_ACTIVE=true;
        let status=run(launch,BASE+TOP as u64-16,500);
        if read(STATIC_TLS_DONE)==1{serial::line("H5K: CHROME_STATIC_TLS_ATTACH_COMPLETE");}
        if status==2&&sparse::chrome_executable(H5_X86_RIP){
            let ip=H5_X86_RIP as u32;
            let n=16usize.min(4096-(ip as usize&4095));
            if let Some(p)=sparse::chrome_readable(ip,n){
                let b=core::slice::from_raw_parts(p,n);
                serial::line(&alloc::format!("H5K: CHROME_FAULT_INSTRUCTION_BYTES={:02x?}",b));
            }
        }
        CHROME_ENTRY_ACTIVE=false;H5_X86_SPARSE_ACTIVE=0;
        platform::sparse_unmap(high,old);
        asm!("push {}","popfq",in(reg)flags);
        let resident=sparse::resident();
        let completions=CHROME_SERVICED.iter().map(|&v|v as u64).sum::<u64>();
        serial::metric("H5K: CHROME_CRITICAL_PEAK=",CRITICAL.peak()as u64);
        if CRITICAL.peak()>64{serial::line("H5K: CHROME_CRITICAL_BEYOND_64_OK");}
        serial::metric("H5K: CHROME_RAW_STATUS=",status);serial::metric("H5K: CHROME_RAW_RIP=",H5_X86_RIP);
        serial::metric("H5K: CHROME_RAW_FAULT=",H5_X86_FAULT);serial::metric("H5K: CHROME_RAW_RESIDENT=",resident as u64);
        if resident==0||resident!=sparse::faults(){return Err("No genuine Chrome code page mapped");}
        if status==5{
            if let Some(api)=DYNAMIC_BLOCK{
                CHROME_REPORT=Some(alloc::format!("Installer stopped at dynamic API {} ({} completed calls). Not installed.",api,completions));
                serial::metric("H5K: CHROME_DYNAMIC_BLOCK_API=",api as u64);
            }else{
                let (dll,symbol)=sparse::chrome_import(CHROME_BLOCK).ok_or("Chrome import diagnostic missing")?;
                CHROME_REPORT=Some(alloc::format!("Installer stopped at {}!{} ({} completed calls). Not installed.",dll,symbol,completions));
                serial::line(&alloc::format!("H5K: CHROME_FIRST_IMPORT|{}|{}",dll,symbol));
            }
            serial::metric("H5K: CHROME_IMPORT_CALLER_RVA=",CHROME_CALLER as u64-high);
            serial::line("H5K: CHROME_NATIVE_CODE_REACHED_IMPORT");
        }else if status==1{
            CHROME_REPORT=Some(alloc::format!("Installer returned exit code {} ({} completed calls). MSI transaction not verified.",EXIT,completions));
            serial::metric("H5K: CHROME_BOOTSTRAP_EXIT=",EXIT as u64);
        }else if status==2&&sparse::chrome_executable(H5_X86_RIP){
            CHROME_REPORT=Some(alloc::format!("Installer native fault RVA {:#x} ({} completed calls). Not installed.",H5_X86_RIP-high,completions));
            serial::metric("H5K: CHROME_NATIVE_FAULT_RVA=",H5_X86_RIP-high);
            if H5_X86_RIP!=entry{serial::line("H5K: CHROME_NATIVE_CODE_REACHED_FAULT");}
            else{serial::line("H5K: CHROME_RAW_ENTRY_FAULT");}
        }else{return Err("Chrome entry did not reach a classified stop");}
        if CALLS.iter().any(|&v|v!=0)||[1,4,80,81,84,87,92,95,31,96].iter().any(|&i|CHROME_SERVICED[i]==0){return Err("Chrome startup time/identity/processor API not completed or unapproved dispatch");}
        serial::metric("H5K: CHROME_STARTUP_API_COMPLETIONS=",CHROME_SERVICED.iter().map(|&v|v as u64).sum());
        serial::line("H5K: CHROME_STARTUP_TIME_API_OK");serial::line("H5K: CHROME_STARTUP_CPU_API_OK");serial::line("H5K: CHROME_STARTUP_CRITICAL_API_OK");serial::line("H5K: CHROME_STARTUP_FLS_API_OK");serial::line("H5K: CHROME_STARTUP_VM_API_OK");serial::line("H5K: CHROME_STARTUP_HEAP_API_OK");
        if sparse::chrome_full_available(){serial::line("H5K: CHROME_FULL_INSTALLER_EXECUTION_ATTEMPT_OK");}
        Ok(())
    })();
    CHROME_ENTRY_ACTIVE=false;H5_X86_SPARSE_ACTIVE=0;STARTUP_EXCEPTION_FILTER=0;SYNC=SyncTable::new();
    CRITICAL=crate::pe32_critical::Table::new();CRITICAL_WAIT=[0;THREADS];SRW=crate::pe32_srw::Table::new();SRW_WAIT=[None;THREADS];
    FLS=crate::pe32_fls::Table::new();PROCESS_HEAP=crate::pe32_heap::Heap::new();ENV_BLOCKS=[0;8];BUILTIN_MODULES=crate::pe32_modules::Modules::new();DYNAMIC_API=[false;API_COUNT];DYNAMIC_BLOCK=None;
    sparse::clear();crate::x86_io::reset();if !MANUAL_INSTALL{REG=None;}
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    match result{Ok(())=>{serial::line("H5K: PE32_CHROME_ENTRY_DIAGNOSTIC_OK");true},Err(e)=>{serial::line(e);false}}
}}
// Explicit user-approved, hash-pinned staged installer attempt with private C:.
// Partial filesystem operations remain in the lab namespace. This is NOT an
// MSI transaction and cannot declare the product installed.
pub fn manual_chrome_attempt(pack:&[u8],fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,root:u32,hive:crate::live_registry::Hive)->Result<(alloc::string::String,crate::live_registry::Hive),&'static str>{unsafe{
    if BASE==0||H5_X86_ACTIVE!=0||MANUAL_INSTALL{return Err("Installer runtime unavailable");}
    if crate::security::entropy_status()==0{return Err("Installer requires hardware entropy; enable RDRAND or RDSEED");}
    if !disk.paging_aperture_safe(crate::pe32_sparse::base(),256*1024*1024){return Err("Installer aperture overlaps disk MMIO");}
    crate::x86_io::reset();
    crate::x86_io::attach_persistent(fs,disk,root,true).map_err(|_|"Private installer C drive rejected")?;
    REG=Some(crate::live_registry::Session::new(hive));MANUAL_INSTALL=true;
    let result=crate::pe32_sparse::with_full_pack(pack,||chrome_entry_probe());
    MANUAL_INSTALL=false;crate::x86_io::reset();
    let session=REG.take().ok_or("Installer registry session lost")?;
    let ok=result?;
    let report=CHROME_REPORT.take().unwrap_or_else(||alloc::string::String::from("Installer stopped before a classified result. Not installed."));
    serial::line(if ok{"H5K: CHROME_MANUAL_ATTEMPT_OK"}else{"H5K: CHROME_MANUAL_ATTEMPT_STOPPED"});
    Ok((report,session.hive))
}}
// Disk-backed native execution of the pinned diagnostic only.
pub fn sparse_disk_probe(fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,id:u32)->Result<(),&'static str>{unsafe{
    let high=crate::pe32_sparse::base();
    if BASE==0||high==0||H5_X86_ACTIVE!=0{return Err("Sparse disk runtime unavailable");}
    let result=(||->Result<(),&'static str>{
        MODULE=None;
        let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
        ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
        setup_env(image);put(PEB+8,high as u32);put(TEB+0x34,5);
        crate::pe32_sparse::attach_disk(fs,disk,id)?;
        let entry=crate::pe32_sparse::prepare((BASE+pe32::SHIM as u64)as u32)?;
        crate::pe32_sparse::reset_io_counts();
        let flags:u64;asm!("pushfq","pop {}",out(reg)flags);asm!("cli",options(nomem,nostack));
        let Some(old)=platform::sparse_map(high,crate::pe32_sparse::table())else{
            asm!("push {}","popfq",in(reg)flags);return Err("Sparse disk mapping unavailable");
        };
        H5_X86_SPARSE_ACTIVE=1;
        let status=run(entry,BASE+TOP as u64-16,500);
        H5_X86_SPARSE_ACTIVE=0;
        platform::sparse_unmap(high,old);
        asm!("push {}","popfq",in(reg)flags);
        let pages=crate::pe32_sparse::resident();let faults=crate::pe32_sparse::faults();
        let (reads,bytes)=crate::pe32_sparse::io_counts();
        let cap=crate::pe32_sparse::capacity();
        serial::metric("H5K: PE32_DISK_STATUS=",status);serial::metric("H5K: PE32_DISK_EXIT=",EXIT as u64);
        serial::metric("H5K: PE32_DISK_FAULT_ADDR=",H5_X86_FAULT);
        serial::metric("H5K: PE32_DISK_PAGES=",pages as u64);
        serial::metric("H5K: PE32_DISK_CAPACITY=",cap as u64);
        serial::metric("H5K: PE32_DISK_FAULT_READS=",reads as u64);
        serial::metric("H5K: PE32_DISK_FAULT_BYTES=",bytes as u64);
        if status!=1||EXIT!=73||CALLS[0]!=1||CALLS[1]!=1||pages!=faults||
            pages<513||pages>cap||cap<1024||reads<256||bytes<1024*1024{return Err("Sparse disk guest qualification");}
        Ok(())
    })();
    crate::pe32_sparse::clear();
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    if result.is_ok(){serial::line("H5K: PE32_DISK_DEMAND_EXECUTION_OK");}
    result
}}
// Persistent file writes are available only to the pinned diagnostic fixture.
pub fn persistent_file_probe(fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,root:u32,write:bool)->Result<(),&'static str>{unsafe{
    const WRITE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-persist-write.exe");
    const READ:&[u8]=include_bytes!("../target/hi5-fixture/pe32-persist-read.exe");
    if BASE==0||H5_X86_ACTIVE!=0{return Err("Persistent file runtime unavailable");}
    let result=(||->Result<(),&'static str>{
        MODULE=None;
        let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
        let base=BASE as u32;
        let r=pe32::map_module(if write{WRITE}else{READ},image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
        ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&r);setup_env(image);
        crate::x86_io::reset();for off in (0x200000..WINDOW).step_by(4096){page(off,3|NX);}
        crate::x86_io::attach_persistent(fs,disk,root,write).map_err(|_|"Persistent workspace rejected")?;
        IO_ACTIVE=true;let status=run(r.entry as u64,BASE+TOP as u64-16,500);IO_ACTIVE=false;
        serial::metric("H5K: PE32_PERSIST_STATUS=",status);serial::metric("H5K: PE32_PERSIST_EXIT=",EXIT as u64);
        if status!=1||EXIT!=73||!crate::x86_io::persistent_closed(){return Err("Persistent file fixture failed");}
        if CALLS[35]==0||CALLS[36]==0||write&&(CALLS[49]==0||CALLS[40]==0){return Err("Persistent file ABI coverage");}
        Ok(())
    })();
    IO_ACTIVE=false;crate::x86_io::reset();ptr::write_bytes(BASE as *mut u8,0,WINDOW);
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    if result.is_ok(){serial::line(if write{"H5K: PE32_PERSIST_WRITE_OK"}else{"H5K: PE32_PERSIST_READ_OK"});}
    result
}}
struct RegistryMem32;
impl crate::live_registry::Memory for RegistryMem32{fn ptr(&self,a:u64,n:usize,w:bool)->Option<*mut u8>{unsafe{
    let off=a.checked_sub(BASE)?as usize;let end=off.checked_add(n)?;
    if n==0||end>WINDOW{return None;}for i in off/4096..=(end-1)/4096{let e=ptr::addr_of!(PT).cast::<u64>().add(i).read();if e&5!=5||w&&e&2==0{return None;}}
    Some(a as *mut u8)
}}}
pub fn shared_registry_probe(hive:crate::live_registry::Hive,write:bool)->Result<crate::live_registry::Hive,&'static str>{unsafe{
    const WRITE:&[u8]=include_bytes!("../target/hi5-fixture/registry32-write.exe");
    const READ:&[u8]=include_bytes!("../target/hi5-fixture/registry32-read.exe");
    if BASE==0||H5_X86_ACTIVE!=0{return Err("Registry32 runtime unavailable");}
    let result=(||->Result<crate::live_registry::Hive,&'static str>{
        MODULE=None;let b=if write{WRITE}else{READ};let image=core::slice::from_raw_parts_mut(BASE as*mut u8,WINDOW);image.fill(0);
        let base=BASE as u32;let r=pe32::map_module(b,image,base,false,|dll,s|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)})?;
        ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&r);setup_env(image);
        REG=Some(crate::live_registry::Session::new(hive));let status=run(r.entry as u64,BASE+TOP as u64-16,100);
        serial::metric("H5K: REG32_PROBE_EXIT=",EXIT as u64);let s=REG.take().ok_or("Registry32 session lost")?;
        if status!=1||EXIT!=73||!s.handles_closed(){return Err("Registry32 guest failed");}
        serial::line(if write{"H5K: REG32_WRITE_OK"}else{"H5K: REG32_READ_OK"});Ok(s.hive)
    })();REG=None;ptr::write_bytes(BASE as*mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);result
}}
unsafe fn guest_name(p:u32,b:&mut[u8])->Option<usize>{
    let off=(p as u64).checked_sub(BASE)?as usize;
    for i in 0..b.len(){let pos=off.checked_add(i)?;if pos>=WINDOW||ptr::addr_of!(PT).cast::<u64>().add(pos/4096).read()&5!=5{return None;}let v=*((BASE+pos as u64)as*const u8);if v==0{return Some(i);}if !v.is_ascii(){return None;}b[i]=v;}None
}
unsafe fn page(off:usize,flags:u64){ptr::addr_of_mut!(PT).cast::<u64>().add(off/4096).write((BASE+off as u64)|flags);}
unsafe fn prepare()->Result<pe32::Image,&'static str>{
    MODULE=None;
    let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
    let r=pe32::map(FIXTURE,image,BASE as u32)?;
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    map_pages(&r);setup_env(image);
    Ok(r)
}
unsafe fn map_pages(r:&pe32::Image){
    let start=(r.base as u64-BASE)as usize;
    for off in (0..r.headers.div_ceil(4096)*4096).step_by(4096){page(start+off,5|NX);}
    for s in &r.sections{let flags=5|if s.attr&0x80000000!=0{2}else{0}|if s.attr&0x20000000==0{NX}else{0};for off in (s.va..s.va+s.size.div_ceil(4096)*4096).step_by(4096){page(start+off,flags);}}
}
unsafe fn setup_env(image:&mut[u8]){
    page(pe32::SHIM,5);for off in [TEB,PEB]{page(off,7|NX);}
    for off in (STACK..TOP).step_by(4096){page(off,7|NX);}
    for i in 0..API_COUNT{let p=pe32::SHIM+i*16;let stack=if i<11{[4,0,4,0,0,0,4,8,4,4,8][i]}else{if i<29{let k=i-11;let op=if k<16{k/2}else{k-8};(crate::live_registry::argc(op)*4)as u8}else if i<52{crate::x86_io::STACK_BYTES[i-29]}else if i<59{THREAD_STACK_BYTES[i-52]}else if i<64{PROCESS_STACK_BYTES[i-59]}else if i<75{SYNC_STACK_BYTES[i-64]}else if i<79{crate::msi_native::STACK_BYTES[i-75]}else if i==79{4}else if i<85{crate::pe32_startup::STACK_BYTES[i-80]}else if i<92{crate::pe32_critical::STACK_BYTES[i-85]}else if i<96{crate::pe32_fls::STACK_BYTES[i-92]}else if i<102{crate::pe32_heap::STACK_BYTES[i-96]}else if i<109{crate::pe32_startup::PROCESS_STACK[i-102]}else if i<114{crate::pe32_modules::STACK_BYTES[i-109]}else if i<116{[4,8][i-114]}else if i<123{4}else if i<127{[8,12,4,4][i-123]}else if i<130{4}else if i<137{[0,0,4,8,8,24,32][i-130]}else if i<142{[4,8,4,4,4][i-137]}else if i==150{20}else if i==151{12}else if i==ONCE_API{16}else if i==153{0}else{4}};let code=[0xb8,i as u8,0,0,0,0xcd,VECTOR as u8,0xc2,stack,0];image[p..p+code.len()].copy_from_slice(&code);}
    let gate=[0x50u8,0xb8,0x00,0x0f,0,0,0xcd,VECTOR as u8,0x0f,0x0b];image[ONCE_GATE..ONCE_GATE+gate.len()].copy_from_slice(&gate);
    put(TEB+0x04,(BASE+TOP as u64)as u32);put(TEB+0x08,(BASE+STACK as u64)as u32);
    put(TEB+0x18,(BASE+TEB as u64)as u32);put(TEB+0x20,1);put(TEB+0x24,1);put(TEB+0x30,(BASE+PEB as u64)as u32);put(PEB+8,BASE as u32);
}
unsafe fn prepare_modules()->Result<pe32::Image,&'static str>{
    MODULE=None;let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
    let main_size=pe32::declared_size(MULTI)?;let dll_size=pe32::declared_size(DLL)?;
    let a=crate::pe32_plan::inspect(MULTI.len()as u64,|o,b|{let s=MULTI.get(o as usize..o as usize+b.len()).ok_or("fixture range")?;b.copy_from_slice(s);Ok(())})?;
    let b=crate::pe32_plan::inspect(DLL.len()as u64,|o,b|{let s=DLL.get(o as usize..o as usize+b.len()).ok_or("fixture range")?;b.copy_from_slice(s);Ok(())})?;
    if a.image as usize!=main_size||b.image as usize!=dll_size||a.dll||!b.dll||a.imports.len()!=11||!b.imports.is_empty(){return Err("PE32 module preflight mismatch");}
    serial::line("H5K: PE32_MODULE_PREFLIGHT_OK");
    // First-fit placement after main image with an unmapped guard page.
    let dll_off=main_size.checked_add(4096).ok_or("PE32 module offset")?;
    if dll_off.checked_add(dll_size).is_none_or(|end|end>pe32::IMAGE_LIMIT){return Err("PE32 module arena exhausted");}
    let (main,rest)=image.split_at_mut(dll_off);let module=&mut rest[..dll_size];
    let base=BASE as u32;let host=|dll:&str,s:pe32::Symbol<'_>|{let pe32::Symbol::Name(n)=s else{return None;};pe32::api(dll,n).map(|k|base+(pe32::SHIM+k*16)as u32)};
    let d=pe32::map_module(DLL,module,base+dll_off as u32,true,host)?;
    if d.entry!=0||d.relocs==0{return Err("PE32 DLL requires initializer or relocations");}
    let r=pe32::map_module(MULTI,main,base,false,|name,s|if name.eq_ignore_ascii_case("h5x86.dll"){pe32::export(&d,module,s).ok()}else{host(name,s)})?;
    ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);map_pages(&r);map_pages(&d);
    serial::metric("H5K: PE32_DLL_BASE=",d.base as u64);serial::metric("H5K: PE32_DLL_RELOCS=",d.relocs as u64);
    MODULE=Some(d);setup_env(image);Ok(r)
}
unsafe fn run(ip:u64,sp:u64,budget:u64)->u64{
    let flags:u64;asm!("pushfq","pop {}",out(reg)flags);asm!("cli",options(nomem,nostack));
    let old_fs=msr(0xc0000100);let old_gs=msr(0xc0000101);let efer=msr(0xc0000080);
    let cr4:u64;asm!("mov {},cr4",out(reg)cr4,options(nostack));
    wrmsr(0xc0000080,(efer|1<<11)&!1);asm!("mov cr4,{}",in(reg)(cr4&!((1<<16)|(1<<18))),options(nostack));
    let Some(old)=platform::x86_map(BASE,ptr::addr_of!(PT)as u64,(BASE+TEB as u64)as u32)else{
        wrmsr(0xc0000080,efer);asm!("mov cr4,{}",in(reg)cr4,options(nostack));asm!("push {}","popfq",in(reg)flags);return 9;
    };
    let fx=ptr::addr_of_mut!(H5_X86_GUEST_FX.0).cast::<u8>();ptr::write_bytes(fx,0,512);ptr::write_unaligned(fx.cast::<u16>(),0x037f);ptr::write_unaligned(fx.add(24).cast::<u32>(),0x1f80);
    ONCE_PENDING=None;H5_X86_STATUS=0;H5_X86_BUDGET=budget;H5_X86_RIP=0;H5_X86_FAULT=0;EXIT=0;CALLS=[0;API_COUNT];CRITICAL=crate::pe32_critical::Table::new();CRITICAL_WAIT=[0;THREADS];CRITICAL_WAKES=0;SRW=crate::pe32_srw::Table::new();SRW_WAIT=[None;THREADS];SRW_WAKES=0;FLS=crate::pe32_fls::Table::new();TLS_MASK=0;for i in 0..32{put(TLS_SLOTS+i*4,0);}
    // Prevent legacy SYSENTER from entering any firmware-configured ring-zero target.
    let sep=__cpuid(1).edx&(1<<11)!=0;let sysenter=if sep{let v=msr(0x174);wrmsr(0x174,0);v}else{0};
    H5_X86_ACTIVE=1;h5_x86_enter(ip,sp);H5_X86_ACTIVE=0;
    if sep{wrmsr(0x174,sysenter);}
    platform::x86_unmap(BASE,old);wrmsr(0xc0000100,old_fs);wrmsr(0xc0000101,old_gs);wrmsr(0xc0000080,efer);asm!("mov cr4,{}",in(reg)cr4,options(nostack));
    asm!("push {}","popfq",in(reg)flags);H5_X86_STATUS
}
unsafe fn probe(code:&[u8],status:u64)->bool{ptr::copy_nonoverlapping(code.as_ptr(),(BASE+TEST as u64)as *mut u8,code.len());run(BASE+TEST as u64,BASE+TOP as u64-16,10)==status}
pub fn self_test()->bool{unsafe{
    if !gate_ok()||!crate::runtime::gate_ok(){return false;}
    serial::line("H5K: PE32_DISTINCT_GATES_OK");
    if BASE==0{serial::line("H5K: PE32_WINDOW_UNAVAILABLE");return true;}
    if __cpuid(0x80000000).eax<0x80000001||__cpuid(0x80000001).edx&(1<<20)==0||__cpuid(1).edx&(1<<24)==0{return false;}
    if !cpu::writable_identity(BASE)||!cpu::writable_identity(BASE+WINDOW as u64-4096){return false;}
    let image=match prepare(){Ok(i)=>i,Err(e)=>{serial::write("H5K: PE32_MAP_ERROR|");serial::line(e);return false;}};
    serial::metric("H5K: PE32_BASE=",BASE);serial::metric("H5K: PE32_RELOCS=",image.relocs as u64);serial::metric("H5K: PE32_IMPORTS=",image.imports as u64);
    if image.relocs==0||image.imports!=4||BASE==0x400000{return false;}
    let status=run(image.entry as u64,BASE+TOP as u64-16,50);
    serial::metric("H5K: PE32_STATUS=",status);serial::metric("H5K: PE32_EXIT=",EXIT as u64);serial::metric("H5K: PE32_FAULT=",H5_X86_FAULT);serial::metric("H5K: PE32_RIP=",H5_X86_RIP);
    if status!=1||EXIT!=42||CALLS[..4]!=[1,1,1,1]||CALLS[4..].iter().any(|v|*v!=0){return false;}
    serial::line("H5K: PE32_CPL3_STDCALL_TEB_OK");
    let ip=BASE+TEST as u64;
    if !probe(&[0xfa,0x0f,0x0b],2)||H5_X86_RIP!=ip{return false;} // CLI prohibited
    let mut code=[0xa1,0,0,0,0,0x0f,0x0b];code[1..5].copy_from_slice(&0x1000u32.to_le_bytes());if !probe(&code,2)||H5_X86_RIP!=ip||H5_X86_FAULT!=0x1000{return false;} // supervisor-only low memory
    let dest=BASE+pe32::SHIM as u64;let mut code=[0xc6,0x05,0,0,0,0,0,0x0f,0x0b];code[2..6].copy_from_slice(&(dest as u32).to_le_bytes());if !probe(&code,2)||H5_X86_RIP!=ip||H5_X86_FAULT!=dest{return false;} // read-only executable
    let dest=BASE+STACK as u64;let mut code=[0xb8,0,0,0,0,0xff,0xe0];code[1..5].copy_from_slice(&(dest as u32).to_le_bytes());if !probe(&code,2)||H5_X86_RIP!=dest||H5_X86_FAULT!=dest{return false;} // NX stack
    let dest=BASE+STACK as u64-4;let mut code=[0xa1,0,0,0,0,0x0f,0x0b];code[1..5].copy_from_slice(&(dest as u32).to_le_bytes());if !probe(&code,2)||H5_X86_RIP!=ip||H5_X86_FAULT!=dest{return false;} // stack guard
    if !probe(&[0xeb,0xfe],3){return false;} // watchdog
    if !probe(&[0xcd,0x80,0x0f,0x0b],2)||H5_X86_RIP!=ip+2||!probe(&[0xcd,0x81,0x0f,0x0b],2)||H5_X86_RIP!=ip+2{return false;}
    if !probe(&[0xcd,0x82,0x0f,0x0b],2)||H5_X86_RIP!=ip+2{return false;} // native runtime gate is not accessible to PE32
    if !probe(&[0x31,0xc0,0xcd,VECTOR as u8],4){return false;} // reject unapproved PE32 syscall origin
    serial::line("H5K: PE32_CONTAINMENT_OK");
    // Repeat full fixture after exception paths to prove teardown/reentry.
    let Ok(image)=prepare()else{return false;};if run(image.entry as u64,BASE+TOP as u64-16,50)!=1||EXIT!=42{return false;}
    let multi=match prepare_modules(){Ok(i)=>i,Err(e)=>{serial::write("H5K: PE32_MODULE_ERROR|");serial::line(e);return false;}};
    let status=run(multi.entry as u64,BASE+TOP as u64-16,50);
    serial::metric("H5K: PE32_MODULE_STATUS=",status);serial::metric("H5K: PE32_MODULE_EXIT=",EXIT as u64);
    if status!=1||EXIT!=73||CALLS[4..11].iter().any(|v|*v==0)||CALLS[11..].iter().any(|v|*v!=0)||TLS_MASK!=0{return false;}
    serial::line("H5K: PE32_DLL_EXPORT_TLS_OK");
    // Rebuild the same module graph from scratch and prove no TLS or module handles leak.
    let Ok(multi)=prepare_modules()else{return false;};if run(multi.entry as u64,BASE+TOP as u64-16,50)!=1||EXIT!=73{return false;}
    MODULE=None;ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT).cast::<u64>(),0,PAGE_COUNT);
    if !cpu::writable_identity(BASE){return false;}serial::line("H5K: PE32_RUNTIME_OK");true
}}

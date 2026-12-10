//! First native x86 compatibility-mode trial. Only the embedded, approved fixture.
//! Isolated low window, no arbitrary PE execution, no process/sandbox claim.
use crate::{cpu,memory,pe32,platform,serial};
use core::{arch::{asm,global_asm,x86_64::__cpuid},ptr};
const WINDOW:usize=0x200000;
const TEB:usize=0x101000;
const PEB:usize=0x102000;
const STACK:usize=0x110000;
const TOP:usize=0x120000;
const TEST:usize=pe32::SHIM+0x100;
const NX:u64=1<<63;
const FIXTURE:&[u8]=include_bytes!("../target/hi5-fixture/pe32-runtime.exe");
static mut BASE:u64=0;
static mut PT:platform::Table=platform::Table([0;512]);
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
static mut CALLS:[u32;4]=[0;4];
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
    cld
    fxsave64 [rip+H5_X86_GUEST_FX]
    push rax
    mov ecx,eax
    mov rdx,[rsp+32]
    mov r8,[rsp+8]
    sub rsp,32
    call h5_x86_dispatch
    add rsp,40
    cmp qword ptr [rip+H5_X86_STATUS],0
    jne h5_x86_return
    fxrstor64 [rip+H5_X86_GUEST_FX]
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
unsafe fn stack_arg(sp:u64,n:usize)->Option<u32>{let off=sp.checked_sub(BASE)? as usize;let p=off.checked_add(n*4)?;if off<STACK||p.checked_add(4)?>TOP{return None;}Some(read(p))}
#[no_mangle]extern "efiapi" fn h5_x86_dispatch(id:u32,sp:u64,rip:u64)->u32{unsafe{
    if id>=4||rip!=BASE+(pe32::SHIM+id as usize*16+7)as u64||stack_arg(sp,0).is_none(){H5_X86_STATUS=4;return 0;}
    CALLS[id as usize]+=1;
    serial::metric("H5K: PE32_API_ID=",id as u64);
    match id{
        0=>{let Some(v)=stack_arg(sp,1)else{H5_X86_STATUS=4;return 0;};EXIT=v;H5_X86_STATUS=1;0},
        1=>1, // isolated trial process identifier
        2=>{let Some(v)=stack_arg(sp,1)else{H5_X86_STATUS=4;return 0;};put(TEB+0x34,v);0},
        3=>read(TEB+0x34),
        _=>0
    }
}}
unsafe fn page(off:usize,flags:u64){(*ptr::addr_of_mut!(PT.0))[off/4096]=(BASE+off as u64)|flags;}
unsafe fn prepare()->Result<pe32::Image,&'static str>{
    let image=core::slice::from_raw_parts_mut(BASE as *mut u8,WINDOW);image.fill(0);
    let r=pe32::map(FIXTURE,image,BASE as u32)?;
    ptr::write_bytes(ptr::addr_of_mut!(PT.0).cast::<u64>(),0,512);
    for off in (0..r.headers.div_ceil(4096)*4096).step_by(4096){page(off,5|NX);}
    for s in &r.sections{let flags=5|if s.attr&0x80000000!=0{2}else{0}|if s.attr&0x20000000==0{NX}else{0};for off in (s.va..s.va+s.size.div_ceil(4096)*4096).step_by(4096){page(off,flags);}}
    page(pe32::SHIM,5);for off in [TEB,PEB]{page(off,7|NX);}
    for off in (STACK..TOP).step_by(4096){page(off,7|NX);}
    for i in 0..4{let p=pe32::SHIM+i*16;let stack=if i==0||i==2{4}else{0};let code=[0xb8,i as u8,0,0,0,0xcd,VECTOR as u8,0xc2,stack,0];image[p..p+code.len()].copy_from_slice(&code);}
    put(TEB+0x04,(BASE+TOP as u64)as u32);put(TEB+0x08,(BASE+STACK as u64)as u32);
    put(TEB+0x18,(BASE+TEB as u64)as u32);put(TEB+0x20,1);put(TEB+0x24,1);put(TEB+0x30,(BASE+PEB as u64)as u32);put(PEB+8,BASE as u32);
    Ok(r)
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
    H5_X86_STATUS=0;H5_X86_BUDGET=budget;H5_X86_RIP=0;H5_X86_FAULT=0;EXIT=0;CALLS=[0;4];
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
    if status!=1||EXIT!=42||CALLS!=[1,1,1,1]{return false;}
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
    ptr::write_bytes(BASE as *mut u8,0,WINDOW);ptr::write_bytes(ptr::addr_of_mut!(PT.0).cast::<u64>(),0,512);
    if !cpu::writable_identity(BASE){return false;}serial::line("H5K: PE32_RUNTIME_OK");true
}}

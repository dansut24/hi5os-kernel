//! VM-only x86_64 platform: own GDT, IDT, four-level identity map, ring-3 probe.
use crate::{boot::BootInfo,cpu,serial,kernel};
use core::{arch::{asm,global_asm},ptr};
#[repr(C,align(4096))]
pub(crate) struct Table(pub(crate) [u64;512]);
static mut ROOT:Table=Table([0;512]);
static mut PDPT:Table=Table([0;512]);
static mut PD:[Table;4]=[Table([0;512]),Table([0;512]),Table([0;512]),Table([0;512])];
static mut GUARD:Table=Table([0;512]);
pub(crate) static mut USER_PD:Table=Table([0;512]);
pub(crate) static mut USER_PT:Table=Table([0;512]);
static mut USER_CODE:Table=Table([0;512]);
static mut USER_STACK:Table=Table([0;512]);
const USER_VA:u64=0x1_0000_0000;
#[repr(C,align(4096))]struct PeImage([u8;12288]);
static mut PE_IMAGE:PeImage=PeImage([0;12288]);
static mut PE_SHIM:Table=Table([0;512]);
static mut PE_ENV:Table=Table([0;512]);
const ENV_VA:u64=USER_VA+0x13000;
#[no_mangle] static mut H5_PE_OUTPUT:[u8;128]=[0;128];
#[no_mangle] static mut H5_PE_OUTPUT_LEN:u64=0;
#[no_mangle] static mut H5_PE_ACTIVE:u64=0;
#[no_mangle] static mut H5_PE_EXIT:u64=u64::MAX;
#[no_mangle] static mut H5_PE_LAST_ERROR:u32=0;
#[repr(C,packed)]
struct Dtr {limit:u16,base:u64}
#[repr(C,align(16))]
struct Gdt([u64;9]);
static mut GDT:Gdt=Gdt([0,0x00af9a000000ffff,0x00cf92000000ffff,0x00cff2000000ffff,0x00affa000000ffff,0,0,0x00cffb000000ffff,0]);
#[repr(C,align(16))]
struct Tss([u8;104]);
static mut TSS:Tss=Tss([0;104]);
// CPL3 -> CPL0 entry stack: separate from the main kernel stack and IST1.
// The growing Windows dispatcher needs headroom for nested Rust helpers.
const ENTRY_STACK_BYTES:usize=128*1024;
const ENTRY_STACK_CANARY_BYTES:usize=64;
#[repr(C,align(4096))]
struct EntryStack([u8;ENTRY_STACK_BYTES]);
static mut ENTRY:EntryStack=EntryStack([0;ENTRY_STACK_BYTES]);
pub fn entry_stack_guard_ok()->bool{unsafe{
    let p=ptr::addr_of!(ENTRY).cast::<u8>();
    (0..ENTRY_STACK_CANARY_BYTES).all(|i|p.add(i).read_volatile()==0xa7)
}}
#[repr(C,align(4096))]struct EmergencyStack([u8;16384]);
static mut EMERGENCY:EmergencyStack=EmergencyStack([0;16384]);
#[repr(C)]
#[derive(Clone,Copy)]
struct Gate{lo:u16,sel:u16,ist:u8,attr:u8,mid:u16,hi:u32,zero:u32}
const EMPTY:Gate=Gate{lo:0,sel:0,ist:0,attr:0,mid:0,hi:0,zero:0};
static mut IDT:[Gate;256]=[EMPTY;256];
#[no_mangle] static mut H5_BREAK:u64=0;
#[no_mangle] static mut H5_FAULT:u64=0;
#[no_mangle] static mut H5_EXPECT:u64=0;
#[no_mangle] static mut H5_TICKS:u64=0;
#[no_mangle] static mut H5_SAVED_RSP:u64=0;
#[no_mangle] static mut H5_USER_OK:u64=0;

global_asm!(r#"
.text
.global h5_break
h5_break:
    cmp qword ptr [rip + H5_NATIVE_ACTIVE],1
    je h5_native_fault_noerror
    inc qword ptr [rip + H5_BREAK]
    iretq
.global h5_fault
h5_fault:
    cmp qword ptr [rip + H5_X86_ACTIVE],1
    je h5_x86_page_fault
    cmp qword ptr [rip + H5_NATIVE_ACTIVE],1
    je h5_native_fault_error
    cmp qword ptr [rip + H5_TRIAL_ACTIVE], 1
    jne h5_regular_fault
    cmp qword ptr [rsp + 16], 0x23
    jne h5_regular_fault
    jmp h5_trial_fault_error
h5_regular_fault:
    push rax
    mov rax, cr2
    cmp rax, qword ptr [rip + H5_EXPECT]
    jne h5_bad
    cmp qword ptr [rip + H5_EXPECT], 0
    je h5_bad
    lea rax, [rip + h5_probe_fault_resume]
    mov [rsp + 16], rax
    inc qword ptr [rip + H5_FAULT]
    mov qword ptr [rip + H5_EXPECT], 0
    pop rax
    add rsp, 8
    iretq
.global h5_probe_fault
h5_probe_fault:
    mov qword ptr [rip + H5_EXPECT], rcx
    mov al, byte ptr [rcx]
h5_probe_fault_resume:
    ret
.global h5_timer
h5_timer:
    push rax
    inc qword ptr [rip + H5_TICKS]
    mov al, 0x20
    out 0x20, al
    pop rax
    cmp qword ptr [rip + H5_X86_ACTIVE],1
    jne h5_timer_not_x86
    test byte ptr [rsp+8],3
    jnz h5_x86_timer
h5_timer_not_x86:
    cmp qword ptr [rip + H5_NATIVE_ACTIVE],1
    je h5_native_timer
    cmp qword ptr [rip + H5_TRIAL_ACTIVE], 1
    jne h5_timer_done
    cmp qword ptr [rsp + 8], 0x23
    jne h5_timer_done
    dec qword ptr [rip + H5_TRIAL_BUDGET]
    jnz h5_timer_done
    push rax
    mov rax,[rsp+8]
    mov [rip+H5_TRIAL_RIP],rax
    pop rax
    mov qword ptr [rip + H5_TRIAL_STATUS], 3
    jmp h5_trial_return
h5_timer_done:
    iretq
.global h5_double_fault
h5_double_fault:
    cli
    cld
    and rsp,-16
    sub rsp,32
    call h5_double_fault_report
    ud2
.global h5_bad
h5_bad:
    cli
    and rsp, -16
    sub rsp, 32
    call h5_fatal
    ud2
.global h5_syscall
h5_syscall:
    cmp qword ptr [rip + H5_X86_ACTIVE],1
    je h5_x86_fault_noerror
    cmp qword ptr [rip + H5_NATIVE_ACTIVE],1
    je h5_native_fault_noerror
    cmp qword ptr [rip + H5_TRIAL_ACTIVE], 1
    jne h5_normal_syscall
    cmp qword ptr [rsp + 8], 0x23
    jne h5_bad
    mov qword ptr [rip + H5_TRIAL_STATUS], 4
    jmp h5_trial_return
h5_normal_syscall:
    cmp qword ptr [rsp + 8], 0x23
    jne h5_bad
    cmp qword ptr [rip + H5_PE_ACTIVE], 1
    jne h5_old_probe
    cmp eax, 0x483551
    je h5_get_pid
    cmp eax, 0x483552
    je h5_set_error
    cmp eax, 0x483553
    je h5_get_error
    cmp eax, 0x483554
    je h5_command_line
    cmp eax, 0x483555
    je h5_std_handle
    cmp eax, 0x483556
    je h5_write_file
    cmp eax, 0x483550
    jne h5_bad
    mov eax, ecx
    mov qword ptr [rip + H5_PE_EXIT], rax
    mov rsp, qword ptr [rip + H5_SAVED_RSP]
    jmp h5_user_return
h5_get_pid:
    mov eax, 1
    iretq
h5_set_error:
    mov dword ptr [rip + H5_PE_LAST_ERROR], ecx
    xor eax, eax
    iretq
h5_get_error:
    mov eax, dword ptr [rip + H5_PE_LAST_ERROR]
    iretq
h5_command_line:
    mov rax, 0x100013400
    iretq
h5_std_handle:
    cmp ecx, -11
    jne h5_io_fail
    mov eax, 1
    iretq
h5_write_file:
    # Synchronous stdout only. Read-only image source, stack-only count pointer.
    # RCX handle, RDX buffer, R8D length, R9 count pointer.
    cmp rcx, 1
    jne h5_io_fail
    test r8d, r8d
    jz h5_io_fail
    cmp r8d, 128
    ja h5_io_fail
    mov r10, 0x100002000
    cmp rdx, r10
    jb h5_io_fail
    mov r10, 0x100003000
    cmp rdx, r10
    jae h5_io_fail
    mov r11d, r8d
    add r11, rdx
    cmp r11, r10
    ja h5_io_fail
    mov r10, 0x100011000
    cmp r9, r10
    jb h5_io_fail
    mov r10, 0x100011ffc
    cmp r9, r10
    ja h5_io_fail
    # Validate saved user stack and fifth (overlapped) argument.
    mov r10, qword ptr [rsp + 24]
    mov r11, 0x100011000
    cmp r10, r11
    jb h5_io_fail
    mov r11, 0x100011fd0
    cmp r10, r11
    ja h5_io_fail
    cmp qword ptr [r10 + 40], 0
    jne h5_io_fail
    mov r10, qword ptr [rip + H5_PE_OUTPUT_LEN]
    mov r11d, r8d
    add r11, r10
    cmp r11, 128
    ja h5_io_fail
    # Accept visible ASCII in this first console fixture, not arbitrary binary.
    xor eax, eax
h5_check_output:
    cmp eax, r8d
    jae h5_copy_output_start
    cmp byte ptr [rdx + rax], 32
    jb h5_io_fail
    cmp byte ptr [rdx + rax], 126
    ja h5_io_fail
    inc eax
    jmp h5_check_output
h5_copy_output_start:
    lea r11, [rip + H5_PE_OUTPUT]
    add r11, r10
    xor eax, eax
h5_copy_output:
    cmp eax, r8d
    jae h5_write_done
    mov cl, byte ptr [rdx + rax]
    mov byte ptr [r11 + rax], cl
    inc eax
    jmp h5_copy_output
h5_write_done:
    add r10, rax
    mov qword ptr [rip + H5_PE_OUTPUT_LEN], r10
    mov dword ptr [r9], eax
    mov eax, 1
    iretq
h5_io_fail:
    mov dword ptr [rip + H5_PE_LAST_ERROR], 87
    xor eax, eax
    iretq
h5_old_probe:
    cmp eax, 0x48354b
    jne h5_bad
    cmp qword ptr [rsp + 8], 0x23
    jne h5_bad
    mov qword ptr [rip + H5_USER_OK], 1
    mov rsp, qword ptr [rip + H5_SAVED_RSP]
    jmp h5_user_return
.global h5_run_user
h5_run_user:
    pushfq
    cli
    mov qword ptr [rip + H5_SAVED_RSP], rsp
    push 0x1b
    push rdx
    push 2
    push 0x23
    push rcx
    iretq
h5_user_return:
    popfq
    ret
"#);
extern "efiapi" {
    fn h5_double_fault(); fn h5_break(); fn h5_fault(); fn h5_timer(); fn h5_bad(); fn h5_syscall();
    fn h5_probe_fault(address:u64); fn h5_run_user(ip:u64,sp:u64);
}
#[no_mangle]
extern "efiapi" fn h5_double_fault_report()->! {serial::line("H5K: FAIL DOUBLE_FAULT");kernel::halt()}
#[no_mangle]
extern "efiapi" fn h5_fatal()->! {serial::line("H5K: FAIL UNEXPECTED_CPU_EXCEPTION");kernel::halt()}
fn addr<T>(p:*const T)->u64{p as u64}
pub fn out(port:u16,value:u8){unsafe{asm!("out dx, al",in("dx")port,in("al")value,options(nomem,nostack,preserves_flags));}}
pub fn input(port:u16)->u8{let v:u8;unsafe{asm!("in al, dx",in("dx")port,out("al")v,options(nomem,nostack,preserves_flags));}v}
pub fn out32(port:u16,value:u32){unsafe{asm!("out dx, eax",in("dx")port,in("eax")value,options(nomem,nostack,preserves_flags));}}
pub fn input32(port:u16)->u32{let v:u32;unsafe{asm!("in eax, dx",in("dx")port,out("eax")v,options(nomem,nostack,preserves_flags));}v}
pub(crate) unsafe fn gate(i:usize,handler:usize,attr:u8){
    let a=handler as u64;
    ptr::addr_of_mut!(IDT).cast::<Gate>().add(i).write(Gate{lo:a as u16,sel:8,ist:0,attr,mid:(a>>16)as u16,hi:(a>>32)as u32,zero:0});
}
pub(crate) unsafe fn gate_matches(i:usize,handler:usize,attr:u8)->bool{
    let g=ptr::addr_of!(IDT).cast::<Gate>().add(i).read();
    let address=g.lo as u64|((g.mid as u64)<<16)|((g.hi as u64)<<32);
    address==handler as u64&&g.sel==8&&g.attr==attr&&g.ist==0
}
pub fn init(info:&BootInfo)->Result<(), &'static str>{
    if !cpu::four_level(){return Err("FIVE_LEVEL_UNSUPPORTED");}
    let guard=cpu::stack_base() as u64;
    // Candidate explicitly limited to identity-mapped low 4 GiB VM firmware.
    if guard%4096!=0 || guard>=1<<32 || addr(ptr::addr_of!(ROOT))>=1<<32 ||
       addr(ptr::addr_of!(USER_STACK))+4096>1<<32 ||
       addr(ptr::addr_of!(ENTRY))+ENTRY_STACK_BYTES as u64>1<<32 ||
       addr(ptr::addr_of!(EMERGENCY))+16384>1<<32 ||
       addr(h5_fatal as *const ())>=1<<32 ||
       info.framebuffer.map(|f|(f.base as u64).checked_add(f.size as u64).map_or(true,|e|e>1<<32)).unwrap_or(false) {return Err("ADDRESS_OUTSIDE_VM_MAP");}
    unsafe{
        for p in [addr(ptr::addr_of!(ROOT)),addr(ptr::addr_of!(PDPT)),addr(ptr::addr_of!(PD)),addr(ptr::addr_of!(GUARD)),addr(ptr::addr_of!(USER_PD)),addr(ptr::addr_of!(USER_PT)),addr(ptr::addr_of!(USER_CODE)),addr(ptr::addr_of!(USER_STACK)),guard]{
            if !cpu::writable_identity(p){return Err("BOOTSTRAP_MAPPING_UNSUPPORTED");}
        }
        let entry=addr(ptr::addr_of!(ENTRY));
        for offset in (0..ENTRY_STACK_BYTES).step_by(4096){
            if !cpu::writable_identity(entry+offset as u64){return Err("ENTRY_STACK_MAPPING_UNSUPPORTED");}
        }
        ptr::write_bytes(ptr::addr_of_mut!(ENTRY).cast::<u8>(),0xa7,ENTRY_STACK_CANARY_BYTES);
        let r=ptr::addr_of_mut!(ROOT.0).cast::<u64>();
        let p=ptr::addr_of_mut!(PDPT.0).cast::<u64>();
        r.write(addr(ptr::addr_of!(PDPT))|7);
        for i in 0..4usize{
            let d=ptr::addr_of_mut!(PD).cast::<Table>().add(i);
            p.add(i).write(addr(d)|3);
            for j in 0..512usize{
                let phys=((i*512+j)as u64)<<21;
                let flags=if phys>=0x8000_0000{0x9b}else{0x83};
                (*d).0[j]=phys|flags;
            }
        }
        let gi=(guard>>30)as usize;let gj=((guard>>21)&511)as usize;
        let gp=ptr::addr_of_mut!(GUARD.0).cast::<u64>();
        let base=guard & !0x1f_ffff;
        for j in 0..512usize{let a=base+(j as u64)*4096;gp.add(j).write(if a==guard{0}else{a|3});}
        (*ptr::addr_of_mut!(PD).cast::<Table>().add(gi)).0[gj]=addr(ptr::addr_of!(GUARD))|3;
        p.add(4).write(addr(ptr::addr_of!(USER_PD))|7);
        ptr::addr_of_mut!(USER_PD.0).cast::<u64>().write(addr(ptr::addr_of!(USER_PT))|7);
        let u=ptr::addr_of_mut!(USER_PT.0).cast::<u64>();
        u.write(addr(ptr::addr_of!(USER_CODE))|5);
        u.add(1).write(addr(ptr::addr_of!(USER_STACK))|7);
        // MOV EAX,0x48354b; INT 80h; UD2. No privileged code runs in user mode.
        let code=[0xb8u8,0x4b,0x35,0x48,0,0xcd,0x80,0x0f,0x0b];
        ptr::copy_nonoverlapping(code.as_ptr(),ptr::addr_of_mut!(USER_CODE).cast::<u8>(),code.len());

        let t=ptr::addr_of_mut!(TSS).cast::<u8>();
        ptr::write_unaligned(t.add(4).cast::<u64>(),addr(ptr::addr_of!(ENTRY))+ENTRY_STACK_BYTES as u64);
        serial::metric("H5K: PRIVILEGE_ENTRY_STACK_BYTES=",ENTRY_STACK_BYTES as u64);
        // IST1: independent stack for double faults, including kernel stack overflow.
        ptr::write_unaligned(t.add(36).cast::<u64>(),addr(ptr::addr_of!(EMERGENCY))+16384);
        ptr::write_unaligned(t.add(102).cast::<u16>(),104);
        let tb=addr(t);let g=ptr::addr_of_mut!(GDT.0).cast::<u64>();
        g.add(5).write(103|((tb&0xffffff)<<16)|(0x89<<40)|(((tb>>24)&255)<<56));
        g.add(6).write(tb>>32);
        let gd=Dtr{limit:71,base:addr(g)};
        asm!("lgdt [{}]","push 8","lea rax, [rip + 2f]","push rax","retfq","2:","mov ax, 0x10","mov ds, ax","mov es, ax","mov ss, ax","mov ax, 0x28","ltr ax",in(reg)&gd,out("rax") _,);
        for i in 0..256{gate(i,h5_bad as usize,0x8e);}
        gate(3,h5_break as usize,0x8e);gate(14,h5_fault as usize,0x8e);
        gate(32,h5_timer as usize,0x8e);gate(128,h5_syscall as usize,0xee);
        crate::trial::install_gates();
        crate::x86_trial::install_gate();
        crate::runtime::install_gate();
        if !crate::x86_trial::gate_ok()||!crate::runtime::gate_ok(){return Err("PE32_INTERRUPT_GATE_COLLISION");}
        gate(8,h5_double_fault as usize,0x8e);
        (*ptr::addr_of_mut!(IDT).cast::<Gate>().add(8)).ist=1;
        let id=Dtr{limit:4095,base:addr(ptr::addr_of!(IDT))};
        asm!("lidt [{}]",in(reg)&id,options(readonly,nostack,preserves_flags));
        asm!("int3");
        if ptr::read_volatile(ptr::addr_of!(H5_BREAK))!=1{return Err("BREAKPOINT_TEST");}
        serial::line("H5K: GDT_IDT_BREAKPOINT_OK");
        let root=addr(ptr::addr_of!(ROOT));
        asm!("mov cr3, {}",in(reg)root,options(nostack,preserves_flags));
        // Enable supervisor write protection. No NX or W^X policy in this candidate.
        let mut cr0:u64;asm!("mov {}, cr0",out(reg)cr0,options(nostack,preserves_flags));
        cr0|=1<<16;asm!("mov cr0, {}",in(reg)cr0,options(nostack,preserves_flags));
        if cpu::cr3()&!4095!=root{return Err("CR3_SWITCH");}
        serial::line("H5K: OWN_PAGING_OK");
        h5_probe_fault(guard);
        if ptr::read_volatile(ptr::addr_of!(H5_FAULT))!=1{return Err("GUARD_PAGE_TEST");}
        serial::line("H5K: GUARD_FAULT_OK");
        h5_run_user(USER_VA,USER_VA+8192-16);
        if ptr::read_volatile(ptr::addr_of!(H5_USER_OK))!=1{return Err("USER_MODE_TEST");}
        serial::line("H5K: USER_SYSCALL_OK");
    }
    Ok(())
}
// Called only with interrupts disabled and a permanently reserved aligned window.
pub(crate) unsafe fn x86_set_teb(teb:u32){
    let g=ptr::addr_of_mut!(GDT.0).cast::<u64>();
    *g.add(8)=0xfff|((teb as u64&0xffff)<<16)|(((teb as u64>>16)&255)<<32)|(0xf3<<40)|(4<<52)|(((teb as u64>>24)&255)<<56);
}
pub(crate) unsafe fn x86_map(base:u64,pt:u64,teb:u32)->Option<[u64;10]>{
    if base%0x200000!=0||base<0x400000||base.checked_add(0x1000000)?>0x80000000||pt%4096!=0||base>>30!=(base+0xffffff)>>30{return None;}
    let i=(base>>30)as usize;let j=((base>>21)&511)as usize;
    let p=ptr::addr_of_mut!(PDPT.0).cast::<u64>();
    let d=ptr::addr_of_mut!(PD).cast::<Table>().add(i);
    let mut old=[0u64;10];old[0]=*p.add(i);old[9]=*p.add(4);
    if old[0]&7!=3{return None;}
    for k in 0..8{
        old[k+1]=(*d).0[j+k];
        if (old[k+1]&0x000f_ffff_ffe0_0087)!=((base+k as u64*0x200000)|0x83)||!cpu::writable_identity(pt+k as u64*4096){return None;}
    }
    let g=ptr::addr_of_mut!(GDT.0).cast::<u64>();
    *g.add(8)=0xfff|((teb as u64&0xffff)<<16)|(((teb as u64>>16)&255)<<32)|(0xf3<<40)|(4<<52)|(((teb as u64>>24)&255)<<56);
    *p.add(4)=0;
    for k in 0..8{(*d).0[j+k]=(pt+k as u64*4096)|7;}
    *p.add(i)=old[0]|4;
    let root=cpu::cr3();asm!("mov cr3,{}",in(reg)root,options(nostack,preserves_flags));Some(old)
}
pub(crate) unsafe fn x86_unmap(base:u64,old:[u64;10]){
    let i=(base>>30)as usize;let j=((base>>21)&511)as usize;
    let p=ptr::addr_of_mut!(PDPT.0).cast::<u64>();let d=ptr::addr_of_mut!(PD).cast::<Table>().add(i);
    for k in 0..8{(*d).0[j+k]=old[k+1];}
    *p.add(i)=old[0];*p.add(4)=old[9];*ptr::addr_of_mut!(GDT.0).cast::<u64>().add(8)=0;
    let root=cpu::cr3();asm!("mov cr3,{}",in(reg)root,options(nostack,preserves_flags));
}
// Called only with interrupts disabled. Borrow a prevalidated high virtual hole.
pub(crate) unsafe fn sparse_map(base:u64,pt:u64)->Option<[u64;129]>{
    if base<0x80000000||base>0xe0000000||base%0x10000000!=0||pt%4096!=0{return None;}
    let i=(base>>30)as usize;let j=((base>>21)&511)as usize;
    let p=ptr::addr_of_mut!(PDPT.0).cast::<u64>();let d=ptr::addr_of_mut!(PD).cast::<Table>().add(i);
    let mut old=[0u64;129];old[0]=*p.add(i);
    if old[0]&7!=3{return None;}
    for k in 0..128{
        old[k+1]=(*d).0[j+k];
        if (old[k+1]&0x000f_ffff_ffe0_009f)!=((base+k as u64*0x200000)|0x9b)||!cpu::writable_identity(pt+k as u64*4096){return None;}
    }
    for k in 0..128{(*d).0[j+k]=(pt+k as u64*4096)|7;}
    *p.add(i)=old[0]|4;
    let root=cpu::cr3();asm!("mov cr3,{}",in(reg)root,options(nostack,preserves_flags));Some(old)
}
pub(crate) unsafe fn sparse_unmap(base:u64,old:[u64;129]){
    let i=(base>>30)as usize;let j=((base>>21)&511)as usize;
    let p=ptr::addr_of_mut!(PDPT.0).cast::<u64>();let d=ptr::addr_of_mut!(PD).cast::<Table>().add(i);
    for k in 0..128{(*d).0[j+k]=old[k+1];}
    *p.add(i)=old[0];
    let root=cpu::cr3();asm!("mov cr3,{}",in(reg)root,options(nostack,preserves_flags));
}
pub fn timer_init(){
    // Remap 8259 PIC; only PIT IRQ0 unmasked. PS/2 is polled.
    out(0x20,0x11);out(0xa0,0x11);out(0x21,0x20);out(0xa1,0x28);
    out(0x21,4);out(0xa1,2);out(0x21,1);out(0xa1,1);
    out(0x21,0xfe);out(0xa1,0xff);
    out(0x43,0x36);let divisor=11932u16;out(0x40,divisor as u8);out(0x40,(divisor>>8)as u8);
    // Prevent a stale firmware local-APIC timer interrupt on supported VM CPUs.
    unsafe{asm!("sti",options(nomem,nostack));}
}
pub fn ticks()->u64{unsafe{ptr::read_volatile(ptr::addr_of!(H5_TICKS))}}
pub fn wait_tick(){unsafe{asm!("hlt",options(nomem,nostack));}}

/// Execute only the embedded, independently assembled PE test. Fixed pages, no arbitrary apps.
/// Existing kernel mappings are supervisor-only. No process isolation/fault recovery claim.
pub fn run_pe_fixture()->bool{run_fixture(0)}
pub fn run_runtime_fixture()->bool{run_fixture(1)}
pub fn run_console_fixture()->bool{run_fixture(2)}
pub fn console_output(out:&mut[u8])->usize{unsafe{
    let n=(ptr::read_volatile(ptr::addr_of!(H5_PE_OUTPUT_LEN))as usize).min(128).min(out.len());
    ptr::copy_nonoverlapping(ptr::addr_of!(H5_PE_OUTPUT).cast::<u8>(),out.as_mut_ptr(),n);n
}}
unsafe fn gs_read()->u64{let lo:u32;let hi:u32;asm!("rdmsr",in("ecx")0xc0000101u32,out("eax")lo,out("edx")hi,options(nostack));(hi as u64)<<32|lo as u64}
unsafe fn gs_write(v:u64){asm!("wrmsr",in("ecx")0xc0000101u32,in("eax")v as u32,in("edx")(v>>32)as u32,options(nostack));}
fn run_fixture(mode:u8)->bool{
    let runtime=mode==1;let console=mode==2;
    unsafe{
        let img=ptr::addr_of_mut!(PE_IMAGE.0);let shim=ptr::addr_of_mut!(PE_SHIM.0).cast::<u8>();
        let base=img as u64;
        if base+12288>1<<32||shim as u64+4096>1<<32||!(0..3).all(|i|cpu::writable_identity(base+i*4096))||!cpu::writable_identity(shim as u64){return false;}
        if console{let e=addr(ptr::addr_of!(PE_ENV));if e+4096>1<<32||!cpu::writable_identity(e){return false;}}
        let shim_va=USER_VA+0x10000;
        let result=if console{crate::compat::stage_console(&mut *img,shim_va)}else if runtime{crate::compat::stage_runtime(&mut *img,shim_va)}else{crate::compat::stage_hello(&mut *img,shim_va)};
        let image=match result{Ok(v)=>v,Err(e)=>{serial::line(e);return false;}};
        serial::line(if console{"H5K: PE_CONSOLE_IMPORTS_RESOLVED"}else if runtime{"H5K: PE_RUNTIME_FOUR_IMPORTS_RESOLVED"}else{"H5K: PE_IMPORT_KERNEL32_EXITPROCESS_RESOLVED"});
        let code=[0xb8u8,0x50,0x35,0x48,0,0xcd,0x80,0x0f,0x0b];
        ptr::write_bytes(shim,0,4096);ptr::copy_nonoverlapping(code.as_ptr(),shim,code.len());
        if runtime||console{for i in 1..7usize{let stub=[0xb8,0x50+i as u8,0x35,0x48,0,0xcd,0x80,0xc3];ptr::copy_nonoverlapping(stub.as_ptr(),shim.add(i*16),stub.len());}}
        ptr::write_volatile(ptr::addr_of_mut!(H5_PE_LAST_ERROR),0);
        let pt=ptr::addr_of_mut!(USER_PT.0).cast::<u64>();
        let old0=pt.read();let old1=pt.add(1).read();
        ptr::write_bytes(ptr::addr_of_mut!(USER_STACK.0).cast::<u8>(),0,4096);
        for i in 0..3usize{pt.add(i).write((base+i as u64*4096)|5);}
        pt.add(16).write(shim as u64|5);
        pt.add(17).write(addr(ptr::addr_of!(USER_STACK))|7);
        let env=ptr::addr_of_mut!(PE_ENV.0).cast::<u8>();
        let old_gs=if console{gs_read()}else{0};
        if console{
            // Minimal read-only x64 TEB/PEB fixture fields, not full Windows structures.
            ptr::write_bytes(env,0,4096);
            ptr::write_unaligned(env.add(0x08).cast::<u64>(),USER_VA+0x12000);
            ptr::write_unaligned(env.add(0x10).cast::<u64>(),USER_VA+0x11000);
            ptr::write_unaligned(env.add(0x30).cast::<u64>(),ENV_VA);
            ptr::write_unaligned(env.add(0x40).cast::<u64>(),1);
            ptr::write_unaligned(env.add(0x48).cast::<u64>(),1);
            ptr::write_unaligned(env.add(0x60).cast::<u64>(),ENV_VA+0x200);
            ptr::write_unaligned(env.add(0x210).cast::<u64>(),USER_VA);
            for (i,w) in "hi5-winconsole.exe -h".encode_utf16().enumerate(){ptr::write_unaligned(env.add(0x400+i*2).cast::<u16>(),w);}
            pt.add(19).write(env as u64|5);
            ptr::write_bytes(ptr::addr_of_mut!(H5_PE_OUTPUT).cast::<u8>(),0,128);
            ptr::write_volatile(ptr::addr_of_mut!(H5_PE_OUTPUT_LEN),0);
            gs_write(ENV_VA);
        }
        // Flush stale translations before entering the trusted fixture.
        let cr3=cpu::cr3();asm!("mov cr3, {}",in(reg)cr3,options(nostack,preserves_flags));
        ptr::write_volatile(ptr::addr_of_mut!(H5_PE_ACTIVE),1);ptr::write_volatile(ptr::addr_of_mut!(H5_PE_EXIT),u64::MAX);
        h5_run_user(USER_VA+image.entry as u64,USER_VA+0x12000-8);
        if console{gs_write(old_gs);pt.add(19).write(0);ptr::write_bytes(env,0,4096);}
        let exit=ptr::read_volatile(ptr::addr_of!(H5_PE_EXIT));
        ptr::write_volatile(ptr::addr_of_mut!(H5_PE_ACTIVE),0);
        pt.write(old0);pt.add(1).write(old1);pt.add(2).write(0);pt.add(16).write(0);pt.add(17).write(0);
        asm!("mov cr3, {}",in(reg)cr3,options(nostack,preserves_flags));
        ptr::write_bytes(img.cast::<u8>(),0,12288);ptr::write_bytes(shim,0,4096);
        serial::metric(if console{"H5K: PE_CONSOLE_EXIT="}else if runtime{"H5K: PE_RUNTIME_EXIT="}else{"H5K: PE_EXIT_CODE="},exit);
        if console{let mut text=[0u8;128];let n=console_output(&mut text);if exit!=42||&text[..n]!=b"Hello from Windows console!"{return false;}serial::write("H5K: PE_CONSOLE_OUTPUT=");serial::line(core::str::from_utf8(&text[..n]).unwrap_or(""));serial::line("H5K: PE_CONSOLE_EXECUTED");return true;}
        if exit==42{serial::line(if runtime{"H5K: PE_RUNTIME_EXECUTED"}else{"H5K: PE_WINDOWS_FIXTURE_EXECUTED"});true}else{false}
    }
}

// Copy ONLY the supervisor identity-map branches. Native processes never inherit
// compatibility/user fixture page tables. Caller owns and aligns every table.
pub(crate) unsafe fn native_low_map(pdpt:*mut u64){
    let src=ptr::addr_of!(PDPT.0).cast::<u64>();
    for i in 0..4{pdpt.add(i).write(src.add(i).read()&!4);}
}

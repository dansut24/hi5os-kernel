#![no_std]
#![allow(dead_code)]
extern crate alloc;
#[path = "../src/hi5script.rs"]
mod hi5script;

use core::{alloc::{GlobalAlloc,Layout},sync::atomic::{AtomicUsize,Ordering}};

// Single evaluation in a fresh CPL3 process. The kernel maps and zeroes
// this bounded private arena, and reclaims it on exit/fault/termination.
// No allocator memory is shared with the kernel or another worker.
struct WorkerAlloc;
static BASE:AtomicUsize=AtomicUsize::new(0);
static END:AtomicUsize=AtomicUsize::new(0);
static NEXT:AtomicUsize=AtomicUsize::new(0);
unsafe impl GlobalAlloc for WorkerAlloc{
    unsafe fn alloc(&self,layout:Layout)->*mut u8{
        let mut old=NEXT.load(Ordering::Relaxed);
        if BASE.load(Ordering::Relaxed)==0{return core::ptr::null_mut();}
        loop{
            let Some(start)=old.checked_add(layout.align()-1).map(|n|n&!(layout.align()-1))else{return core::ptr::null_mut();};
            let Some(end)=start.checked_add(layout.size().max(1))else{return core::ptr::null_mut();};
            if end>END.load(Ordering::Relaxed){return core::ptr::null_mut();}
            match NEXT.compare_exchange_weak(old,end,Ordering::Relaxed,Ordering::Relaxed){
                Ok(_)=>return start as *mut u8,Err(next)=>old=next
            }
        }
    }
    // One request only; all storage is reclaimed as a unit at worker exit.
    unsafe fn dealloc(&self,_ptr:*mut u8,_layout:Layout){}
}
#[global_allocator]
static ALLOC:WorkerAlloc=WorkerAlloc;

fn stop()->!{
    unsafe{core::arch::asm!("int 0x82","ud2",in("rax")1u64,in("rcx")78u64,options(noreturn))}
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>)->!{stop()}
// Prebuilt core/alloc may reference unwinding symbols. This worker never
// unwinds across its ABI; an unexpected unwind is a fatal worker failure.
#[no_mangle]
pub extern "C" fn rust_eh_personality(){stop()}
#[no_mangle]
pub extern "C" fn _Unwind_Resume(_:usize)->!{stop()}

// Trusted C entry owns the input, output and freshly mapped heap regions.
// Status 2: finite numeric result, 3: rejected, 4: fuel exhausted,
// 5: cancelled. Header validation is repeated by the Rust engine itself.
#[no_mangle]
pub unsafe extern "C" fn hi5script_worker_eval(input:*const u8,len:usize,heap:usize,bytes:usize,result:*mut u64)->u32{
    if input.is_null()||result.is_null()||len>8212||heap==0||heap&4095!=0||bytes!=1024*1024||BASE.load(Ordering::Relaxed)!=0{return 3;}
    let Some(end)=heap.checked_add(bytes)else{return 3;};
    BASE.store(heap,Ordering::Relaxed);END.store(end,Ordering::Relaxed);NEXT.store(heap,Ordering::Relaxed);
    let request=core::slice::from_raw_parts(input,len);
    match hi5script::worker_execute_numeric(request,&mut ||false){
        Ok((_,bits))=>{result.write(bits);2}
        Err(hi5script::Error::Fuel)=>4,
        Err(hi5script::Error::Cancelled)=>5,
        Err(_)=>3
    }
}

// Operation 3 copies only serialized scalar bytes into a separate bounded
// output region. No VM pointer or object reference crosses the process ABI.
#[no_mangle]
pub unsafe extern "C" fn hi5script_worker_scalar(input:*const u8,len:usize,heap:usize,bytes:usize,out:*mut u8,cap:usize,written:*mut u32)->u32{
    if input.is_null()||out.is_null()||written.is_null()||len>8212||heap==0||heap&4095!=0||bytes!=1024*1024||cap!=hi5script::WORKER_SCALAR_CAP||BASE.load(Ordering::Relaxed)!=0{return 3;}
    let Some(end)=heap.checked_add(bytes)else{return 3;};
    BASE.store(heap,Ordering::Relaxed);END.store(end,Ordering::Relaxed);NEXT.store(heap,Ordering::Relaxed);
    written.write(0);
    let request=core::slice::from_raw_parts(input,len);
    let result=core::slice::from_raw_parts_mut(out,cap);
    match hi5script::worker_execute_scalar(request,result,&mut ||false){
        Ok(n)=>{written.write(n as u32);6}
        Err(hi5script::Error::Fuel)=>4,
        Err(hi5script::Error::Cancelled)=>5,
        Err(_)=>3
    }
}

// Operation 4: execute a bounded document snapshot in the private VM.
// The entire reply is either a validated flat snapshot or no payload.
#[no_mangle]
pub unsafe extern "C" fn hi5script_worker_dom(input:*const u8,len:usize,heap:usize,bytes:usize,out:*mut u8,cap:usize,written:*mut u32)->u32{
    if input.is_null()||out.is_null()||written.is_null()||len>hi5script::WORKER_DOM_REQUEST_CAP||heap==0||heap&4095!=0||bytes!=1024*1024||cap!=hi5script::WORKER_DOM_CAP||BASE.load(Ordering::Relaxed)!=0{return 3;}
    let Some(end)=heap.checked_add(bytes)else{return 3;};
    BASE.store(heap,Ordering::Relaxed);END.store(end,Ordering::Relaxed);NEXT.store(heap,Ordering::Relaxed);
    written.write(0);
    let request=core::slice::from_raw_parts(input,len);
    let result=core::slice::from_raw_parts_mut(out,cap);
    match hi5script::worker_execute_dom(request,result,&mut ||false){
        Ok(n)=>{written.write(n as u32);7}
        Err(hi5script::Error::Fuel)=>4,
        Err(hi5script::Error::Cancelled)=>5,
        Err(_)=>3
    }
}

// Persistent operation 5/6: the original VM and its private heap remain
// alive across IPC transactions. Only the trusted demo can start a realm.
// The worker entry is single-threaded; no user callbacks enter this adapter.
static mut SESSION:Option<hi5script::WorkerDomSession>=None;
#[no_mangle]
pub unsafe extern "C" fn hi5script_worker_session(input:*const u8,len:usize,heap:usize,bytes:usize,out:*mut u8,cap:usize,written:*mut u32)->u32{
    if input.is_null()||out.is_null()||written.is_null()||len<20||len>20+hi5script::WORKER_DOM_CAP||heap==0||heap&4095!=0||bytes!=1024*1024||cap!=hi5script::WORKER_DOM_CAP{return 3;}
    written.write(0);
    let request=core::slice::from_raw_parts(input,len);
    let output=core::slice::from_raw_parts_mut(out,cap);
    let slot=&mut *core::ptr::addr_of_mut!(SESSION);
    let result=match request[5]{
        5 if BASE.load(Ordering::Relaxed)==0&&slot.is_none()=>{
            let Some(end)=heap.checked_add(bytes)else{return 3;};
            BASE.store(heap,Ordering::Relaxed);END.store(end,Ordering::Relaxed);NEXT.store(heap,Ordering::Relaxed);
            hi5script::WorkerDomSession::start(request,output)
        },
        6 if BASE.load(Ordering::Relaxed)==heap=>{
            let Some(realm)=slot.take()else{return 3;};
            realm.click(request,output,&mut ||false)
        },
        _=>{*slot=None;return 3;}
    };
    match result{
        Ok((realm,n))=>{*slot=Some(realm);written.write(n as u32);7},
        Err(hi5script::Error::Fuel)=>4,
        Err(hi5script::Error::Cancelled)=>5,
        Err(_)=>3
    }
}

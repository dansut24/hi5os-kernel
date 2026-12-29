//! Fuel-limited QuickJS-NG WebAssembly adapter. No host filesystem, sockets,
 //! DOM pointers or arbitrary native calls are exposed to the module.
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64,Ordering};
use wasmi::{Caller,Config, Engine, ExternType, Instance, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder, StackLimits, Value};
const WASM:&[u8]=include_bytes!("../target/hi5-js/quickjs.wasm");
// The desktop owns every compatibility session on the BSP. Retain ONLY the
// immutable validated module and its engine, never a Store/Instance/realm.
// Low-memory systems retain the old uncached path to avoid pinned heap use.
static mut COMPILED:Option<(Engine,Module)>=None;
fn compile_module(config:&Config)->Result<(Engine,Module),&'static str>{
    let engine=Engine::new(config);
    let module=Module::new(&engine,WASM).map_err(|_|"invalid WASM module")?;
    Ok((engine,module))
}
fn compiled_module(config:&Config)->Result<&'static (Engine,Module),&'static str>{
    // Session creation runs serially on the desktop/boot BSP, never from
    // interrupts or native worker threads. Once initialized this slot is immutable.
    unsafe{
        let p=core::ptr::addr_of_mut!(COMPILED);
        if (*p).is_none(){
            let compiled=compile_module(config)?;
            p.write(Some(compiled));
            crate::serial::line("H5K: WEB_CORE_JS_MODULE_CACHE_MISS");
        }else{crate::serial::line("H5K: WEB_CORE_JS_MODULE_CACHE_HIT");}
        (&*p).as_ref().ok_or("WASM cache unavailable")
    }
}
const BASE_SOURCE_CAP:usize=512*1024;
pub fn source_cap()->usize{if crate::heap::capacity()>=512*1024*1024{2*1024*1024}else{BASE_SOURCE_CAP}}
pub fn script_candidates()->usize{if crate::heap::capacity()>=768*1024*1024{512}else if crate::heap::capacity()>=512*1024*1024{256}else{96}}
pub fn external_cap(ram_mib:u64)->usize{if crate::heap::capacity()>=768*1024*1024{128}else if crate::heap::capacity()>=512*1024*1024{64}else if ram_mib>=1024{32}else{16}}
pub fn document_source_cap()->usize{if crate::heap::capacity()>=512*1024*1024{16*1024*1024}else{3*1024*1024}}
const FUEL_SMALL:u64=480_000_000;
const FUEL_LARGE:u64=720_000_000;
fn fuel_budget(heap:usize,ram_mib:u64)->u64{if heap>=768*1024*1024{256_000_000_000}else if heap>=512*1024*1024{96_000_000_000}else if heap>=256*1024*1024{3_000_000_000}else if heap>=128*1024*1024{1_600_000_000}else if ram_mib>=384{FUEL_LARGE}else{FUEL_SMALL}}
fn fuel_refill(window:u64,granted:u64,used:u64,ceiling:u64)->u64{window.saturating_sub(granted.saturating_sub(used)).min(ceiling.saturating_sub(granted))}
const CALL_TICKS:u64=1500;
// A checkpoint can complete more short jobs but is still bounded by one
// deadline, an unchanged per-job fuel window and the lifetime ceiling.
// No total job-count limit. A checkpoint retains strict FIFO order, adapts
// its batch size to measured round-trip cost, and has a finite elapsed-time
// watchdog even when an infinite chain keeps producing completed jobs.
pub struct JobCheckpoint{start:u64,batch_start:u64,budget:u64,limit:u32,jobs:u64,batches:u64}
impl JobCheckpoint{
    pub fn new(now:u64,short:bool)->Self{Self::with_budget(now,if short{100}else{12000})}
    // Batch 3 (S1): checkpoint budget is the script's remaining slice,
    // not a fixed 120s, so eval + Promise jobs share one per-script cap.
    pub fn with_budget(now:u64,budget:u64)->Self{Self{start:now,batch_start:now,budget:budget.max(1),limit:32,jobs:0,batches:0}}
    fn check(&self,now:u64)->Result<(),&'static str>{if now.saturating_sub(self.start)>=self.budget{Err("JavaScript Promise checkpoint time budget exceeded")}else{Ok(())}}
    fn begin(&mut self,now:u64)->Result<u32,&'static str>{self.check(now)?;self.batch_start=now;Ok(self.limit)}
    fn accept(&mut self,now:u64,completed:u32,more:bool)->Result<bool,&'static str>{
        self.check(now)?;
        if completed>self.limit||(more&&completed==0){return Err("JavaScript Promise checkpoint made no progress");}
        self.jobs=self.jobs.saturating_add(completed as u64);self.batches=self.batches.saturating_add(1);
        let elapsed=now.saturating_sub(self.batch_start);
        if elapsed>8||completed<self.limit&&more{self.limit=(self.limit/2).max(32);}
        else if elapsed<=4&&completed==self.limit&&more{self.limit=(self.limit*2).min(256);}
        if !more{crate::serial::metric("H5K: WEB_CORE_JS_DEFERRED_JOB_BATCHES=",self.batches);crate::serial::metric("H5K: WEB_CORE_JS_DEFERRED_JOBS=",self.jobs);crate::serial::metric("H5K: WEB_CORE_JS_DEFERRED_CHECKPOINT_TICKS=",now.saturating_sub(self.start));}
        Ok(more)
    }
}
fn clock_ns(id:i32)->Option<u64>{
    let ticks=crate::platform::ticks();
    match id{
        0=>crate::security::now()?.checked_mul(1_000_000_000)?.checked_add((ticks%100)*10_000_000),
        1=>ticks.checked_mul(10_000_000),
        _=>None,
    }
}
fn load_call_ticks(heap:usize)->u64{if heap>=768*1024*1024{12000}else if heap>=512*1024*1024{9000}else if heap>=128*1024*1024{3000}else{CALL_TICKS}}
// Wasmi stack heights are in value slots, not native CPU stack bytes.
// Preserve low-memory defaults; bound growth of both value and call stacks.
// Wasmi 0.31.2 keeps StackLimits fields private. Compute the explicit
// budget locally, then pass it through the public constructor.
fn interpreter_stack_budget(heap:usize)->(usize,usize,usize){
    let factor=if heap>=512*1024*1024{4}else if heap>=128*1024*1024{2}else{1};
    let slot=core::mem::size_of::<wasmi::core::UntypedValue>();
    (1024/slot,1024*1024/slot*factor,1024*factor)
}
// Retained document sessions execute serially on the desktop thread.
static CALL_DEADLINE:AtomicU64=AtomicU64::new(u64::MAX);
fn cooperative_poll()->bool{crate::desktop::browser_poll()||crate::platform::ticks()>=CALL_DEADLINE.load(Ordering::Relaxed)}
fn module_cap()->usize{if crate::heap::capacity()>=512*1024*1024{8*1024*1024}else{2*1024*1024}}
// Choose from the actually reserved heap, not the VM's configured RAM.
// Keep spare capacity for Wasmi metadata, other native applications and allocation growth.
fn memory_budget(heap:usize)->(usize,i32){const M:usize=1024*1024;let(wasm,js)=if heap>=1024*M{(256,128)}else if heap>=768*M{(192,128)}else if heap>=512*M{(128,48)}else if heap>=256*M{(64,24)}else if heap>=192*M{(48,20)}else if heap>=128*M{(32,12)}else if heap>=96*M{(24,8)}else if heap>=40*M{(16,6)}else{(8,3)};(wasm*M,(js*M)as i32)}
pub fn session_limit(heap:usize)->usize{if heap>=128*1024*1024{2}else{1}}
struct Host{limits:StoreLimits,modules:Vec<(Vec<u8>,Vec<u8>)>,bytes:usize,deadline:u64,job_errors:usize}
struct WasmSession{store:Store<Host>,instance:Instance,memory:Memory,call_ticks:u64,slice_cap:u64,fuel_window:u64,fuel_granted:u64,fuel_ceiling:u64}
impl WasmSession{
    pub fn new(ram_mib:u64)->Result<Self,&'static str>{
        let (memory_limit,js_limit)=memory_budget(crate::heap::capacity());
        crate::serial::metric("H5K: WEB_CORE_JS_LINEAR_LIMIT=",memory_limit as u64);crate::serial::metric("H5K: WEB_CORE_JS_HEAP_LIMIT=",js_limit as u64);
        let mut config=Config::default();config.consume_fuel(true);
        let (initial,maximum,depth)=interpreter_stack_budget(crate::heap::capacity());let stack=StackLimits::new(initial,maximum,depth).map_err(|_|"Invalid Wasmi stack budget")?;crate::serial::metric("H5K: WEB_CORE_JS_STACK_SLOTS=",maximum as u64);crate::serial::metric("H5K: WEB_CORE_JS_STACK_DEPTH=",depth as u64);config.set_stack_limits(stack);config.set_cached_stacks(1);
        let started=crate::platform::ticks();
        let local;
        let (engine,module)=if crate::heap::capacity()>=128*1024*1024{
            compiled_module(&config)?
        }else{local=compile_module(&config)?;&local};
        crate::serial::metric("H5K: WEB_CORE_JS_MODULE_PREP_TICKS=",crate::platform::ticks().saturating_sub(started));
        let mut store=Store::new(engine,Host{limits:StoreLimitsBuilder::new().memory_size(memory_limit).table_elements(8192).instances(1).memories(1).tables(1).trap_on_grow_failure(true).build(),modules:Vec::new(),bytes:0,deadline:u64::MAX,job_errors:0});
        let call_ticks=load_call_ticks(crate::heap::capacity());CALL_DEADLINE.store(crate::platform::ticks().saturating_add(call_ticks),Ordering::Relaxed);store.set_hi5_fuel_poll(cooperative_poll);
        store.limiter(|v|&mut v.limits);let fuel=fuel_budget(crate::heap::capacity(),ram_mib);crate::serial::metric("H5K: WEB_CORE_JS_FUEL_BUDGET=",fuel);store.add_fuel(fuel).map_err(|_|"fuel setup")?;
        let mut linker=Linker::<Host>::new(engine);
        for import in module.imports(){
            let ExternType::Func(ty)=import.ty() else{return Err("non-function import");};
            let kind=match (import.module(),import.name()){
                ("env","host_get_timezone_offset")=>0,
                ("env","host_interrupt")=>5,
                ("env","host_promise_rejection")=>0,
                ("env","host_module_normalize")=>3,
                ("env","host_module_load")=>4,
                ("env","host_call")=>0,
                ("wasi_snapshot_preview1","clock_time_get")=>1,
                ("wasi_snapshot_preview1","fd_close"|"fd_fdstat_get"|"fd_seek"|"fd_write"|"random_get")=>2,
                _=>return Err("unknown WASM import"),
            };
            linker.func_new(import.module(),import.name(),ty.clone(),move |mut caller,params,results|{
                // Supply only guest UTC/monotonic time, not host filesystem or entropy.
                if kind==1{
                    let stamp=params.first().and_then(Value::i32).and_then(clock_ns);
                    let errno=if let Some(ns)=stamp{
                        let success=params.get(2).and_then(Value::i32).filter(|v|*v>=0)
                            .and_then(|at|caller.get_export("memory").and_then(|v|v.into_memory()).map(|m|m.write(&mut caller,at as usize,&ns.to_le_bytes()).is_ok())).unwrap_or(false);
                        if success{0}else{21}
                    }else{52};
                    if let Some(out)=results.first_mut(){*out=Value::I32(errno);}
                }else if kind==2{if let Some(out)=results.first_mut(){*out=Value::I32(52);}}else if kind==5{if let Some(out)=results.first_mut(){*out=Value::I32((crate::desktop::browser_poll()||crate::platform::ticks()>=caller.data().deadline) as i32);}}else if kind==3||kind==4{let p=module_host(&mut caller,kind,params).unwrap_or(0);if let Some(out)=results.first_mut(){*out=Value::I32(p);}}
                // The env shims deliberately return typed zero/null defaults.
                Ok(())
            }).map_err(|_|"WASM import setup")?;
        }
        let instance=linker.instantiate(&mut store,module).map_err(|_|"WASM instantiate")?.start(&mut store).map_err(|_|"WASM start")?;
        let memory=instance.get_memory(&store,"memory").ok_or("WASM memory")?;
        let init=instance.get_typed_func::<(),()>(&store,"_initialize").map_err(|_|"WASI initialize export")?;
        init.call(&mut store,()).map_err(|_|"WASI initialize failed")?;
        let init=instance.get_typed_func::<(),i32>(&store,"qjs_init").map_err(|_|"QuickJS init export")?;
        if init.call(&mut store,()).map_err(|_|"QuickJS initialization trapped")?!=0{return Err("QuickJS initialization failed");}
        instance.get_typed_func::<i32,()>(&store,"qjs_set_memory_limit").map_err(|_|"memory limit export")?.call(&mut store,js_limit).map_err(|_|"memory limit setup")?;
        instance.get_typed_func::<i32,()>(&store,"qjs_set_module_loader").map_err(|_|"module loader export")?.call(&mut store,1).map_err(|_|"module loader init")?;
        instance.get_typed_func::<i32,()>(&store,"qjs_set_interrupt_handler").map_err(|_|"interrupt handler export")?.call(&mut store,1).map_err(|_|"interrupt handler init")?;
        crate::serial::metric("H5K: WEB_CORE_JS_SESSION_INIT_TICKS=",crate::platform::ticks().saturating_sub(started));
        Ok(Self{store,instance,memory,call_ticks,slice_cap:u64::MAX,fuel_window:fuel,fuel_granted:fuel,fuel_ceiling:if crate::heap::capacity()>=128*1024*1024{(fuel*8).min(2_000_000_000_000)}else{fuel}})
    }
    fn alloc(&mut self,n:usize)->Result<i32,&'static str>{
        if n==0||n>source_cap()+1{return Err("WASM input limit");}
        let p=self.instance.get_typed_func::<i32,i32>(&self.store,"wasm_malloc").map_err(|_|"malloc export")?.call(&mut self.store,n as i32).map_err(|_|"WASM allocation trap")?;
        if p<=0{return Err("WASM allocation failed");}Ok(p)
    }
    fn free(&mut self,p:i32){if let Ok(f)=self.instance.get_typed_func::<i32,()>(&self.store,"wasm_free"){let _=f.call(&mut self.store,p);}}
    fn input(&mut self,b:&[u8])->Result<i32,&'static str>{let p=self.alloc(b.len()+1)?;self.memory.write(&mut self.store,p as usize,b).map_err(|_|"WASM write")?;self.memory.write(&mut self.store,p as usize+b.len(),&[0]).map_err(|_|"WASM write")?;Ok(p)}
    pub fn short_calls(&mut self,on:bool){self.call_ticks=if on{100}else{load_call_ticks(crate::heap::capacity())};}
    pub fn fuel_used(&self)->u64{self.store.fuel_consumed().unwrap_or(0)}
    fn begin_call(&mut self)->Result<(),&'static str>{let deadline=crate::platform::ticks().saturating_add(self.call_ticks.min(self.slice_cap));self.store.data_mut().deadline=deadline;CALL_DEADLINE.store(deadline,Ordering::Relaxed);self.refill_call()
    }
    // Refill between completed jobs only. Do not extend the wall-clock deadline,
    // increase the window or replenish beyond the original session ceiling.
    fn refill_call(&mut self)->Result<(),&'static str>{
        self.check_call()?;let used=self.store.fuel_consumed().ok_or("fuel metering unavailable")?;let grant=fuel_refill(self.fuel_window,self.fuel_granted,used,self.fuel_ceiling);if grant>0{self.store.add_fuel(grant).map_err(|_|"fuel refill failed")?;self.fuel_granted+=grant;}Ok(())
    }
    fn check_call(&self)->Result<(),&'static str>{if crate::desktop::browser_poll(){Err("JavaScript cancelled")}else if crate::platform::ticks()>=self.store.data().deadline{Err("JavaScript time slice exceeded")}else{Ok(())}}
    fn evaluate(&mut self,src:&[u8])->Result<i32,&'static str>{
        if src.len()>source_cap(){return Err("JS size limit");}self.begin_call()?;self.check_call()?;
        let p=self.input(src)?;let file=self.input(b"hi5web")?;
        let eval=self.instance.get_typed_func::<(i32,i32,i32,i32),i32>(&self.store,"qjs_eval").map_err(|_|"eval export")?;
        self.check_call()?;let v=match eval.call(&mut self.store,(p,src.len()as i32,file,0)){Ok(v)=>v,Err(e)=>{crate::serial::metric("H5K: WEB_CORE_JS_TRAP_SOURCE_BYTES=",src.len() as u64);crate::serial::metric("H5K: WEB_CORE_JS_TRAP_FUEL_USED=",self.fuel_used());crate::serial::line("H5K: WEB_CORE_JS_TRAP_EVALUATE");return Err(trap_message(&e));}};
        self.free(p);self.free(file);
        if v<=0{return Err("JavaScript result allocation");}
        self.check_call()?;let exception=self.instance.get_typed_func::<i32,i32>(&self.store,"qjs_is_exception").map_err(|_|"exception export")?.call(&mut self.store,v).map_err(|_|"exception check trap")?;
        if exception!=0{self.release(v)?;let e=self.instance.get_typed_func::<(),i32>(&self.store,"qjs_get_exception").map_err(|_|"exception retrieval export")?.call(&mut self.store,()).map_err(|_|"exception retrieval trap")?;if e<=0{return Err("Exception allocation failed");}self.release(e)?;return Err("JavaScript exception - unsupported API or syntax");}Ok(v)
    }
    fn release(&mut self,v:i32)->Result<(),&'static str>{self.instance.get_typed_func::<i32,()>(&self.store,"qjs_free_value").map_err(|_|"free value export")?.call(&mut self.store,v).map_err(|_|"free value trap")}
    pub fn add_module(&mut self,name:&[u8],source:Vec<u8>)->bool{
        if name.len()>crate::http::URL_CAP+32||source.len()>source_cap()||source.len()>module_cap().saturating_sub(self.store.data().bytes)||self.store.data().modules.len()>=if crate::heap::capacity()>=512*1024*1024{128}else{32}||core::str::from_utf8(&source).is_err(){return false;}
        if self.store.data().modules.iter().any(|(n,_)|n==name){return true;}let mut key=Vec::new();if key.try_reserve_exact(name.len()).is_err(){return false;}key.extend_from_slice(name);let h=self.store.data_mut();if h.modules.try_reserve(1).is_err(){return false;}h.bytes+=source.len();h.modules.push((key,source));true
    }
    pub fn job_errors(&self)->usize{self.store.data().job_errors}
    pub fn drain_jobs(&mut self)->Result<(),&'static str>{
        self.begin_call()?;
        let pending=self.instance.get_typed_func::<(),i32>(&self.store,"qjs_is_job_pending").map_err(|_|"promise pending export")?;
        let execute=self.instance.get_typed_func::<(),i32>(&self.store,"qjs_execute_pending_job").map_err(|_|"promise job export")?;
        let mut completed=0usize;let mut max_job_fuel=0u64;let mut max_job_ticks=0u64;
        let checkpoint_start=crate::platform::ticks();
        loop{let ordinal=completed;
            self.check_call()?;
            if pending.call(&mut self.store,()).map_err(|e|trap_message(&e))?==0{
                if completed>0{crate::serial::metric("H5K: WEB_CORE_JS_PROMISE_JOBS=",completed as u64);crate::serial::metric("H5K: WEB_CORE_JS_PROMISE_MAX_JOB_FUEL=",max_job_fuel);crate::serial::metric("H5K: WEB_CORE_JS_PROMISE_MAX_JOB_TICKS=",max_job_ticks);crate::serial::metric("H5K: WEB_CORE_JS_PROMISE_CHECKPOINT_TICKS=",crate::platform::ticks().saturating_sub(checkpoint_start));}
                return Ok(());
            }
            self.refill_call()?;let before=self.fuel_used();let job_start=crate::platform::ticks();
            let result=match execute.call(&mut self.store,()){
                Ok(v)=>v,
                Err(e)=>{
                    crate::serial::metric("H5K: WEB_CORE_JS_PROMISE_JOB_ORDINAL=",ordinal as u64);
                    crate::serial::metric("H5K: WEB_CORE_JS_PROMISE_JOB_FUEL=",self.fuel_used().saturating_sub(before));
                    crate::serial::metric("H5K: WEB_CORE_JS_PROMISE_JOB_TICKS=",crate::platform::ticks().saturating_sub(job_start));
                    crate::serial::metric("H5K: WEB_CORE_JS_PROMISE_COMPLETED_BEFORE_TRAP=",completed as u64);
                    crate::serial::metric("H5K: WEB_CORE_JS_TRAP_FUEL_USED=",self.fuel_used());
                    crate::serial::line("H5K: WEB_CORE_JS_TRAP_PROMISE_JOB");return Err(trap_message(&e));
                }
            };
            max_job_fuel=max_job_fuel.max(self.fuel_used().saturating_sub(before));max_job_ticks=max_job_ticks.max(crate::platform::ticks().saturating_sub(job_start));completed+=1;
            if result<0{self.check_call()?;let e=self.instance.get_typed_func::<(),i32>(&self.store,"qjs_get_exception").map_err(|_|"exception retrieval export")?.call(&mut self.store,()).map_err(|e|trap_message(&e))?;if e<=0{return Err("Promise exception allocation failed");}self.release(e)?;self.store.data_mut().job_errors+=1;}
        }

    }
    pub fn exec_module(&mut self,name:&[u8])->Result<(),&'static str>{
        if name.len()>crate::http::URL_CAP+32||!name.iter().all(|b|(33..127).contains(b)&&!matches!(*b,b'"'|b'\\'|b'\'')){return Err("Invalid module name");}
        let mut src=Vec::new();src.extend_from_slice(b"import('");src.extend_from_slice(name);src.extend_from_slice(b"')");
        let v=self.evaluate(&src)?;self.drain_jobs()?;
        let state=self.instance.get_typed_func::<i32,i32>(&self.store,"qjs_promise_state").map_err(|_|"promise state export")?.call(&mut self.store,v).map_err(|_|"module promise trap")?;
        self.release(v)?;if state==1{Ok(())}else{Err("JavaScript exception - unsupported API or syntax")}
    }
    pub fn exec(&mut self,src:&[u8])->Result<(),&'static str>{let v=self.evaluate(src)?;self.release(v)}
    pub fn eval(&mut self,src:&[u8],out:&mut[u8])->Result<usize,&'static str>{
        if out.is_empty(){return Err("JS result buffer");}
        let v=self.evaluate(src)?;let lp=self.alloc(4)?;
        let s=self.instance.get_typed_func::<(i32,i32),i32>(&self.store,"qjs_get_string_len").map_err(|_|"string export")?.call(&mut self.store,(v,lp)).map_err(|_|"JS result conversion trap")?;
        if s<=0{return Err("JavaScript result string");}
        let mut b=[0u8;4];self.memory.read(&self.store,lp as usize,&mut b).map_err(|_|"WASM read")?;let n=u32::from_le_bytes(b)as usize;
        if n>out.len(){return Err("JavaScript result too large");}
        self.memory.read(&self.store,s as usize,&mut out[..n]).map_err(|_|"WASM result read")?;
        self.instance.get_typed_func::<i32,()>(&self.store,"qjs_free_cstring").map_err(|_|"free string export")?.call(&mut self.store,s).map_err(|_|"free string trap")?;
        self.release(v)?;self.free(lp);Ok(n)
    }
}
fn trap_message(e:&wasmi::core::Trap)->&'static str{
    use wasmi::core::TrapCode;
    if crate::desktop::browser_poll(){return "JavaScript cancelled";}if crate::platform::ticks()>=CALL_DEADLINE.load(Ordering::Relaxed){return "JavaScript time slice exceeded";}
    match e.trap_code(){Some(TrapCode::OutOfFuel)=>"JavaScript execution fuel exhausted",Some(TrapCode::MemoryOutOfBounds)=>"JavaScript WASM memory bounds trap",Some(TrapCode::StackOverflow)=>"JavaScript WASM stack overflow",_=>"JavaScript WebAssembly execution trap"}
}
fn guest_string(c:&Caller<'_,Host>,p:i32)->Option<Vec<u8>>{
    if p<=0{return None;}let m=c.get_export("memory")?.into_memory()?;let d=m.data(c);let tail=d.get(p as usize..)?;let len=tail.iter().take(crate::http::URL_CAP+33).position(|v|*v==0)?;if len==0{return None;}let mut s=Vec::new();s.try_reserve_exact(len).ok()?;s.extend_from_slice(&tail[..len]);Some(s)
}
fn guest_alloc(c:&mut Caller<'_,Host>,s:&[u8])->Option<i32>{
    let f=c.get_export("wasm_malloc")?.into_func()?.typed::<i32,i32>(&*c).ok()?;let p=f.call(&mut *c,(s.len()+1)as i32).ok()?;if p<=0{return None;}let m=c.get_export("memory")?.into_memory()?;m.write(&mut *c,p as usize,s).ok()?;m.write(&mut *c,p as usize+s.len(),&[0]).ok()?;Some(p)
}
fn module_name(base:&[u8],name:&[u8])->Option<Vec<u8>>{
    // Only absolute and relative URL specifiers, exact matches in the preloaded registry.
    if name.starts_with(b"https://")||name.starts_with(b"http://"){return Some(name.to_vec());}
    if !(name.starts_with(b"./")||name.starts_with(b"../")||name.starts_with(b"/"))||name.starts_with(b"//"){return None;}
    let scheme=if base.starts_with(b"https://"){8}else if base.starts_with(b"http://"){7}else{return None;};let end=base[scheme..].iter().position(|v|*v==b'/').map_or(base.len(),|n|scheme+n);
    let root=&base[..end];let mut path=Vec::new();if !name.starts_with(b"/"){let p=base.split(|v|matches!(*v,b'?'|b'#')).next()?;let dir=p.iter().rposition(|v|*v==b'/').filter(|n|*n>=end).map_or(b"/".as_slice(),|n|&p[end..=n]);path.extend_from_slice(dir);}path.extend_from_slice(name);
    let mut parts:Vec<&[u8]>=Vec::new();for p in path.split(|v|*v==b'/'){match p{b""|b"."=>{},b".."=>{parts.pop();},_=>parts.push(p)}}
    let mut out=root.to_vec();for p in parts{out.push(b'/');out.extend_from_slice(p);}if out.len()>crate::http::URL_CAP+32{None}else{Some(out)}
}
fn module_host(c:&mut Caller<'_,Host>,kind:i32,params:&[Value])->Option<i32>{
    let a=guest_string(c,params.first()?.i32()?)?;
    if kind==3{let b=guest_string(c,params.get(1)?.i32()?)?;let name=module_name(&a,&b)?;
        if !c.data().modules.iter().any(|(n,_)|*n==name){return None;}guest_alloc(c,&name)
    }else{let ptr=params.get(1)?.i32()?;if ptr<=0{return None;}let (_,src)=c.data().modules.iter().find(|(n,_)|*n==a)?;let mut copy=Vec::new();copy.try_reserve_exact(src.len()).ok()?;copy.extend_from_slice(src);let len=copy.len()as u32;
        let p=guest_alloc(c,&copy)?;let m=c.get_export("memory")?.into_memory()?;m.write(&mut *c,ptr as usize,&len.to_le_bytes()).ok()?;Some(p)}
}
// Fresh isolated compatibility session. Report setup separately from eval.
pub fn benchmark_js(ram_mib:u64)->Result<(u64,u64),&'static str>{
    let start=crate::platform::ticks();
    let mut session=WasmSession::new(ram_mib)?;
    let setup=crate::platform::ticks().saturating_sub(start);
    session.short_calls(true);
    let mut out=[0u8;64];
    let start=crate::platform::ticks();
    let len=session.eval(include_bytes!("../fixtures/js-perf-loop.js"),&mut out)?;
    let elapsed=crate::platform::ticks().saturating_sub(start);
    if len!=6||&out[..len]!=b"499500"{return Err("Compatibility benchmark result mismatch");}
    Ok((setup,elapsed))
}
pub fn self_test()->bool{
    const M:usize=1024*1024;if load_call_ticks(32*M)!=1500||load_call_ticks(128*M)!=3000||load_call_ticks(768*M)!=12000||load_call_ticks(512*M)!=9000{return false;}let low=interpreter_stack_budget(32*M);let medium=interpreter_stack_budget(128*M);let high=interpreter_stack_budget(768*M);if low.2!=1024||medium!=(low.0,low.1*2,2048)||high!=(low.0,low.1*4,4096){return false;}for (initial,maximum,depth) in [low,medium,high]{if StackLimits::new(initial,maximum,depth).is_err(){return false;}}if fuel_refill(100,100,20,800)!=20||fuel_refill(100,790,750,800)!=10||fuel_refill(100,100,20,100)!=0||fuel_refill(100,800,800,800)!=0{return false;}if fuel_budget(32*M,256)!=480_000_000||fuel_budget(128*M,512)!=1_600_000_000||fuel_budget(256*M,2048)!=3_000_000_000{return false;}if session_limit(32*M)!=1||session_limit(96*M)!=1||session_limit(128*M)!=2||session_limit(256*M)!=2{return false;}if memory_budget(32*M)!=(8*M,(3*M)as i32)||memory_budget(128*M)!=(32*M,(12*M)as i32)||memory_budget(256*M)!=(64*M,(24*M)as i32){return false;}
    if memory_budget(512*M)!=(128*M,(48*M)as i32)||memory_budget(768*M)!=(192*M,(128*M)as i32)||memory_budget(1024*M)!=(256*M,(128*M)as i32)||session_limit(768*M)!=2||session_limit(1024*M)!=2||fuel_budget(768*M,2048)!=256_000_000_000||fuel_budget(512*M,2048)!=96_000_000_000{return false;}
    for m in [32,128,256,512,768,1024]{let heap=m*M;if memory_budget(heap).0*session_limit(heap)>heap/2{return false;}}
    let mut s=match WasmSession::new(256){Ok(s)=>s,Err(e)=>{crate::serial::line(e);return false;}};
    let mut out=[0u8;64];
    let a=s.eval(b"let sum=0; for(let i=1;i<=7;i++){sum+=i}; String(sum)",&mut out);
    if a!=Ok(2)||&out[..2]!=b"28"{return false;}
    if crate::heap::capacity()>=512*M{
        match s.eval(b"{let a=new Uint8Array(32*1024*1024);a[0]=19;a[a.length-1]=73;String(a[0]===19&&a[a.length-1]===73&&a[16777216]===0)}",&mut out){
            Ok(4) if &out[..4]==b"true"=>crate::serial::metric("H5K: WEB_CORE_JS_TEST_ALLOC_BYTES=",32*M as u64),
            Err(e)=>{crate::serial::line(e);return false;},
            _=>{crate::serial::line("H5K: WEB_CORE_JS_TEST_ALLOCATION_MISMATCH");return false;}
        }
    }
    // Actual chained Promise callbacks exceed the former 64-job cap.
    if s.exec(b"let h5Chain=0;let h5Promise=Promise.resolve();for(let i=0;i<128;i++)h5Promise=h5Promise.then(()=>{h5Chain++});").is_err()||s.drain_jobs().is_err()||s.eval(b"String(h5Chain)",&mut out)!=Ok(3)||&out[..3]!=b"128"{return false;}
    crate::serial::metric("H5K: WEB_CORE_JS_PROMISE_CHAIN_TEST=",128);
    // One compute-heavy Promise, not many tiny callbacks. Report interpreter cost
    // separately from scheduling and compare this exact workload with a future CPL3 engine.
    // 10,000 integer updates fit the existing minimum fuel and time limits.
    if s.exec(b"let h5Work=0;Promise.resolve().then(()=>{let x=0;for(let i=0;i<10000;i++)x=(x+i)%65521;h5Work=x;});").is_err(){return false;}
    let start=crate::platform::ticks();let before=s.fuel_used();
    if s.drain_jobs().is_err(){return false;}
    crate::serial::metric("H5K: WEB_CORE_JS_SINGLE_JOB_TICKS=",crate::platform::ticks().saturating_sub(start));
    crate::serial::metric("H5K: WEB_CORE_JS_SINGLE_JOB_FUEL=",s.fuel_used().saturating_sub(before));
    if s.eval(b"String(h5Work)",&mut out)!=Ok(4)||&out[..4]!=b"2477"{return false;}
    crate::serial::line("H5K: WEB_CORE_JS_SINGLE_JOB_TEST_OK");

    // Same deterministic source as the CPL3 Hi5Script and native QuickJS
    // host reference. Timing includes source evaluation and result conversion.
    let begin=crate::platform::ticks();let before=s.fuel_used();
    if s.eval(include_bytes!("../fixtures/js-perf-loop.js"),&mut out)!=Ok(6)||&out[..6]!=b"499500"{return false;}
    crate::serial::metric("H5K: JS_PERF_WASM_LOOP_TICKS=",crate::platform::ticks().saturating_sub(begin));
    crate::serial::metric("H5K: JS_PERF_WASM_LOOP_FUEL=",s.fuel_used().saturating_sub(before));
    if crate::heap::capacity()>=128*M{
        // A second instance must get a separate realm, module table, memory,
        // store limits and fuel accounting even though code is reused.
        let mut other=match WasmSession::new(256){Ok(v)=>v,Err(_)=>return false};
        if other.eval(b"typeof h5bench",&mut out)!=Ok(9)||&out[..9]!=b"undefined"{return false;}
        if other.eval(b"let h5bench=7; h5bench",&mut out)!=Ok(1)||&out[..1]!=b"7"{return false;}
        if s.eval(b"String(h5bench)",&mut out)!=Ok(6)||&out[..6]!=b"499500"{return false;}
        crate::serial::line("H5K: WEB_CORE_JS_CACHE_REALM_ISOLATION_OK");
    }
    crate::serial::line("H5K: JS_PERF_WASM_LOOP_OK");
    let b=s.eval(b"const f=(x)=>x*2; String(f(sum))",&mut out);
    b==Ok(2)&&&out[..2]==b"56"&&s.fuel_used()>0&&s.fuel_granted<=s.fuel_ceiling&&s.fuel_granted.saturating_sub(s.fuel_used())<=s.fuel_window&&s.exec(b"throw new Error('fixture')")==Err("JavaScript exception - unsupported API or syntax")&&s.eval(b"String(sum+1)",&mut out)==Ok(2)&&&out[..2]==b"29"
}


// Each document owns its native Runtime. Eviction, reload or closing a tab
// drops all guest memory and pending IPC. The kernel never executes JS itself.
const NATIVE_WIRE:usize=1024*1024;
// Admission uses measured rounded kernel allocator occupancy. This is a
// conservative start budget, not a promise that fragmented RAM is contiguous.
fn native_budget(cap:usize,free:usize)->Option<usize>{
    const M:usize=1024*1024;
    [(512,144,48),(512,80,24),(256,56,16),(192,40,12),(128,24,8),(32,12,4)].into_iter().find(|&(c,f,_)|cap>=c*M&&free>=f*M).map(|(_,_,b)|b*M)
}
struct NativeSession{rt:crate::runtime::Runtime,pid:u32,id:u32,short:bool,errors:usize,budget:usize,deferred:Option<u64>,slice_ms:u32}
impl NativeSession{
    fn new()->Result<Self,&'static str>{
        let capacity=crate::heap::capacity();let free=capacity.saturating_sub(crate::heap::used_bytes());
        let budget=native_budget(capacity,free).ok_or("Native JavaScript memory pressure")?;
        crate::serial::metric("H5K: WEB_CORE_NATIVE_JS_ADMISSION_FREE=",free as u64);
        let mut rt=crate::runtime::Runtime::new();
        let pid=rt.spawn_quickjs_session(budget).ok_or("Native QuickJS worker unavailable")?;
        let mut s=Self{rt,pid,id:0,short:false,errors:0,budget,deferred:None,slice_ms:30000};
        if !s.call(0,b"")?.is_empty(){return Err("Native QuickJS handshake");}
        crate::serial::metric("H5K: WEB_CORE_NATIVE_JS_HEAP_LIMIT=",budget as u64);
        crate::serial::metric("H5K: WEB_CORE_NATIVE_JS_STACK_LIMIT=",768*1024);
        Ok(s)
    }
    fn send_request(&mut self,op:u8,src:&[u8],ms:u32)->Result<u64,&'static str>{
        if src.len()>NATIVE_WIRE-20{return Err("Native JS packet too large");}
        self.id=self.id.checked_add(1).ok_or("Native JS request ID exhausted")?;
        let mut req=Vec::new();req.try_reserve_exact(20+src.len()).map_err(|_|"Native JS request allocation")?;
        req.extend_from_slice(b"H5Q1");req.extend_from_slice(&[1,op,0,0]);
        req.extend_from_slice(&self.id.to_le_bytes());req.extend_from_slice(&(src.len()as u32).to_le_bytes());
        req.extend_from_slice(&ms.to_le_bytes());req.extend_from_slice(src);
        if !self.rt.worker_send(self.pid,&req){return Err("Native JS request rejected");}
        Ok(crate::platform::ticks().saturating_add(ms as u64/10+50))
    }
    fn validate_reply(&self,reply:Vec<u8>)->Result<Vec<u8>,&'static str>{
                if reply.len()<16||&reply[..4]!=b"H5QR"||reply[4]!=1||reply[6]!=0||reply[7]!=0||
                    u32::from_le_bytes(reply[8..12].try_into().unwrap())!=self.id||
                    u32::from_le_bytes(reply[12..16].try_into().unwrap())as usize!=reply.len()-16{return Err("Invalid native JavaScript reply");}
                if reply[5]==1{
                    if reply.len()>176{return Err("Invalid native exception detail");}
                    let mut hex=[0u8;320];let digits=b"0123456789abcdef";
                    for (i,&b) in reply[16..].iter().enumerate(){hex[2*i]=digits[(b>>4)as usize];hex[2*i+1]=digits[(b&15)as usize];}
                    if let Ok(s)=core::str::from_utf8(&hex[..2*(reply.len()-16)]){crate::serial::line(&alloc::format!("H5K: NATIVE_JS_EXCEPTION_HEX={}",s));}
                }else if reply[5]!=0&&reply.len()!=16{return Err("Invalid native JavaScript error reply");}
                return match reply[5]{
                    0=>Ok(reply),
                    1=>Err("JavaScript exception - unsupported API or syntax"),
                    2=>Err("JavaScript time slice exceeded"),
                    4=>Err("JavaScript result too large"),
                    5=>Err("Promise job budget exhausted"),
                    _=>Err("Native JavaScript protocol failure"),
                };
    }
    fn poll_request(&mut self,deadline:u64)->Result<Option<Vec<u8>>,&'static str>{
        if crate::desktop::browser_poll(){return Err("JavaScript cancelled");}
        // A runtime dispatch also returns on every guest syscall, not just PIT
        // preemption. Do not impose a desktop idle tick on every cheap syscall.
        // Bound this burst to one timer tick or 64 dispatches; the next desktop
        // turn can handle input, then resume the same isolated worker.
        let start=crate::platform::ticks();
        for _ in 0..64{
            if crate::platform::ticks()>=deadline{return Err("JavaScript time slice exceeded");}
            if let Some(reply)=self.rt.worker_take(self.pid){return self.validate_reply(reply).map(Some);}
            if crate::platform::ticks()>=deadline{return Err("JavaScript time slice exceeded");}
            if !self.rt.run_one(){
                if !self.rt.info().iter().any(|p|p.pid==self.pid&&matches!(p.state,crate::runtime::State::Ready|crate::runtime::State::Sleeping)){return Err("Native JavaScript worker stopped");}
                break;
            }
            if crate::platform::ticks()!=start{break;}
        }
        Ok(None)
    }
    fn exchange(&mut self,op:u8,src:&[u8])->Result<Vec<u8>,&'static str>{
        if self.deferred.is_some(){return Err("Native JS request already active");}
        let deadline=self.send_request(op,src,(if self.short{1000}else{15000}).min(self.slice_ms))?;
        loop{if let Some(reply)=self.poll_request(deadline)?{return Ok(reply);} }
    }
    // Real guest CPU preemption: one runtime dispatch per poll, retaining the
    // worker's registers and address space until the evaluation replies.
    fn start_deferred(&mut self,op:u8,src:&[u8])->Result<(),&'static str>{
        if self.deferred.is_some(){return Err("Native JS request already active");}
        let mut actual=op;let mut payload=src;
        if op==1{
            if src.len()>source_cap()||core::str::from_utf8(src).is_err(){return Err("JS size or UTF-8 limit");}
            if src.len()>NATIVE_WIRE-20{
                for chunk in src.chunks(NATIVE_WIRE-20){if !self.call(4,chunk)?.is_empty(){return Err("Native JS staging reply");}}
                actual=6;payload=b"";
            }
        }
        // Cycle 2: the per-script slice cap must bound eval/module/job ops.
        // Previously `.min(slice_ms)` bound only to the final else arm, so
        // op 1/10/12 always ran with a 30s worker budget regardless of the
        // armed slice (YouTube 1.26MB bundle stall, ordinal 29/43).
        let ms=(if matches!(op,1|10|12){30000}else if self.short{1000}else{15000}).min(self.slice_ms);
        self.deferred=Some(self.send_request(actual,payload,ms)?);Ok(())
    }
    fn poll_deferred(&mut self)->Result<Option<Vec<u8>>,&'static str>{
        let deadline=self.deferred.ok_or("Native JS request not active")?;
        match self.poll_request(deadline){
            Ok(None)=>Ok(None),
            Ok(Some(mut reply))=>{self.deferred=None;reply.drain(..16);Ok(Some(reply))},
            Err(e)=>{self.deferred=None;if e!="JavaScript exception - unsupported API or syntax"{self.rt.clear();}Err(e)}
        }
    }
    fn call(&mut self,op:u8,src:&[u8])->Result<Vec<u8>,&'static str>{
        let result=self.exchange(op,src);
        match result{
            Ok(mut reply)=>{reply.drain(..16);Ok(reply)},
            Err(e)=>{if e!="JavaScript exception - unsupported API or syntax"{self.rt.clear();}Err(e)}
        }
    }
    fn evaluate(&mut self,op:u8,src:&[u8])->Result<Vec<u8>,&'static str>{
        if src.len()>source_cap()||core::str::from_utf8(src).is_err(){return Err("JS size or UTF-8 limit");}
        if src.len()<=NATIVE_WIRE-20{return self.call(op,src);}
        for chunk in src.chunks(NATIVE_WIRE-20){if !self.call(4,chunk)?.is_empty(){self.rt.clear();return Err("Native JS staging reply");}}
        self.call(op+5,b"")
    }
    fn exec(&mut self,src:&[u8])->Result<(),&'static str>{
        if !self.evaluate(1,src)?.is_empty(){return Err("Invalid native exec reply");}Ok(())
    }
    fn eval(&mut self,src:&[u8],out:&mut[u8])->Result<usize,&'static str>{
        let data=self.evaluate(2,src)?;
        if data.len()>out.len(){return Err("JavaScript result too large");}
        out[..data.len()].copy_from_slice(&data);Ok(data.len())
    }
    fn add_module(&mut self,name:&[u8],source:Vec<u8>)->bool{
        if name.is_empty()||name.len()>crate::http::URL_CAP+32||source.is_empty()||source.len()>source_cap()||core::str::from_utf8(&source).is_err(){return false;}
        let mut payload=Vec::new();let size=4+name.len()+source.len();
        if size>2*1024*1024||payload.try_reserve_exact(size).is_err(){return false;}
        payload.extend_from_slice(&(name.len()as u32).to_le_bytes());payload.extend_from_slice(name);payload.extend_from_slice(&source);
        let result=if size<=NATIVE_WIRE-20{self.call(8,&payload)}else{
            for chunk in payload.chunks(NATIVE_WIRE-20){if !self.call(4,chunk).is_ok_and(|r|r.is_empty()){return false;}}
            self.call(9,b"")
        };result.is_ok_and(|r|r.is_empty())
    }
    fn exec_module(&mut self,name:&[u8])->Result<(),&'static str>{
        if name.is_empty()||name.len()>crate::http::URL_CAP+32{return Err("Invalid native module name");}
        self.start_deferred(12,name)?;
        loop{if let Some(v)=self.poll_deferred()?{if !v.is_empty(){return Err("Invalid native module start reply");}break;}}
        self.drain_jobs()?;
        self.start_deferred(13,b"")?;
        loop{if let Some(v)=self.poll_deferred()?{return if v.is_empty(){Ok(())}else{Err("Invalid native module reply")};}}
    }
    fn start_jobs(&mut self,cp:&mut JobCheckpoint)->Result<(),&'static str>{
        let limit=cp.begin(crate::platform::ticks())?;self.start_deferred(11,&limit.to_le_bytes())
    }
    fn poll_jobs(&mut self,cp:&mut JobCheckpoint)->Result<Option<bool>,&'static str>{
        if let Err(e)=cp.check(crate::platform::ticks()){self.rt.clear();self.deferred=None;return Err(e);}
        let Some(v)=self.poll_deferred()?else{return Ok(None);};
        if v.len()!=12{return Err("Invalid adaptive job reply");}
        let errors=u32::from_le_bytes(v[..4].try_into().unwrap());let jobs=u32::from_le_bytes(v[4..8].try_into().unwrap());let pending=u32::from_le_bytes(v[8..].try_into().unwrap());
        if errors>jobs||pending>1{return Err("Invalid adaptive job count");}
        self.errors=self.errors.saturating_add(errors as usize);
        cp.accept(crate::platform::ticks(),jobs,pending!=0).map(Some)
    }
    fn drain_jobs(&mut self)->Result<(),&'static str>{
        let mut cp=JobCheckpoint::with_budget(crate::platform::ticks(),if self.short{100}else{(self.slice_ms as u64/10).max(50)});
        loop{self.start_jobs(&mut cp)?;loop{if let Some(more)=self.poll_jobs(&mut cp)?{if !more{return Ok(());}break;}}}
    }

}
enum Backend{Wasm(WasmSession),Native(NativeSession)}
pub struct Session{backend:Backend}
impl Session{
    pub fn new(ram_mib:u64)->Result<Self,&'static str>{Ok(Self{backend:Backend::Wasm(WasmSession::new(ram_mib)?)})}
    pub fn for_page(ram_mib:u64,modules:bool)->Result<Self,&'static str>{
        // Low-memory module pages retain WASM; choose before page execution,
        // never replay a partially executed native document on WASM.
        if !modules||crate::heap::capacity()>=128*1024*1024{
            match NativeSession::new(){
                Ok(s)=>{crate::serial::line("H5K: WEB_CORE_NATIVE_QUICKJS_ACTIVE");return Ok(Self{backend:Backend::Native(s)});}
                Err(e)=>{crate::serial::line("H5K: WEB_CORE_NATIVE_QUICKJS_START_FAILED");crate::serial::line(e);if crate::desktop::browser_poll(){return Err("JavaScript cancelled");}}
            }
        }
        crate::serial::line("H5K: WEB_CORE_WASM_QUICKJS_ACTIVE");Self::new(ram_mib)
    }
    pub fn is_native(&self)->bool{matches!(&self.backend,Backend::Native(_))}
    pub fn start_initial_eval(&mut self,src:&[u8])->Result<(),&'static str>{match &mut self.backend{Backend::Native(s)=>s.start_deferred(1,src),_=>Err("Deferred evaluation requires native worker")}}
    pub fn poll_initial_eval(&mut self)->Result<bool,&'static str>{match &mut self.backend{Backend::Native(s)=>match s.poll_deferred()?{None=>Ok(false),Some(v) if v.is_empty()=>Ok(true),_=>Err("Invalid deferred eval reply")},_=>Err("Deferred evaluation requires native worker")}}
    pub fn start_initial_module(&mut self,name:&[u8])->Result<(),&'static str>{
        if name.is_empty()||name.len()>crate::http::URL_CAP+32{return Err("Invalid native module name");}
        match &mut self.backend{Backend::Native(s)=>s.start_deferred(12,name),_=>Err("Deferred module requires native worker")}
    }
    pub fn finish_initial_module(&mut self)->Result<(),&'static str>{match &mut self.backend{Backend::Native(s)=>s.start_deferred(13,b""),_=>Err("Deferred module requires native worker")}}
    pub fn start_job_batch(&mut self,cp:&mut JobCheckpoint)->Result<(),&'static str>{match &mut self.backend{Backend::Native(s)=>s.start_jobs(cp),_=>Err("Deferred jobs require native worker")}}
    pub fn poll_job_batch(&mut self,cp:&mut JobCheckpoint)->Result<Option<bool>,&'static str>{match &mut self.backend{Backend::Native(s)=>s.poll_jobs(cp),_=>Err("Deferred jobs require native worker")}}
    pub fn short_calls(&mut self,on:bool){match &mut self.backend{Backend::Wasm(s)=>s.short_calls(on),Backend::Native(s)=>s.short=on}}
    // Batch 3 (S1): cap the next script's slice (100 Hz ticks) by the
    // remaining page budget. Applies to native eval/module/job ops and
    // to the WASM call deadline; short timer calls stay short.
    pub fn set_slice_ticks(&mut self,ticks:u64){let ticks=ticks.clamp(50,3000);match &mut self.backend{Backend::Wasm(s)=>s.slice_cap=ticks,Backend::Native(s)=>s.slice_ms=(ticks*10)as u32}}
    pub fn fuel_used(&self)->u64{match &self.backend{Backend::Wasm(s)=>s.fuel_used(),Backend::Native(_)=>0}}
    pub fn job_errors(&self)->usize{match &self.backend{Backend::Wasm(s)=>s.job_errors(),Backend::Native(s)=>s.errors}}
    pub fn add_module(&mut self,name:&[u8],source:Vec<u8>)->bool{match &mut self.backend{Backend::Wasm(s)=>s.add_module(name,source),Backend::Native(s)=>s.add_module(name,source)}}
    pub fn exec_module(&mut self,name:&[u8])->Result<(),&'static str>{match &mut self.backend{Backend::Wasm(s)=>s.exec_module(name),Backend::Native(s)=>s.exec_module(name)}}
    pub fn exec(&mut self,src:&[u8])->Result<(),&'static str>{match &mut self.backend{Backend::Wasm(s)=>s.exec(src),Backend::Native(s)=>s.exec(src)}}
    pub fn eval(&mut self,src:&[u8],out:&mut[u8])->Result<usize,&'static str>{match &mut self.backend{Backend::Wasm(s)=>s.eval(src,out),Backend::Native(s)=>s.eval(src,out)}}
    pub fn drain_jobs(&mut self)->Result<(),&'static str>{match &mut self.backend{Backend::Wasm(s)=>s.drain_jobs(),Backend::Native(s)=>s.drain_jobs()}}
}
pub(crate) fn native_session_test()->bool{
    const M:usize=1024*1024;
    for (cap,free,expect) in [(32,12,4),(128,100,8),(192,100,12),(256,180,16),(512,100,24),(768,500,48),(768,30,8),(768,12,4),(768,11,0)]{
        if native_budget(cap*M,free*M).unwrap_or(0)!=expect*M{return false;}
    }
    let test=||->Result<(),&'static str>{
        let mut a=NativeSession::new()?;let mut b=NativeSession::new()?;
        a.exec(b"let count=1;Promise.resolve().then(()=>count+=41);")?;a.drain_jobs()?;
        let mut stack_result=[0u8;16];
        let n=a.eval(b"function nested(n){return n?1+nested(n-1):0};String(nested(400))",&mut stack_result)?;
        if &stack_result[..n]!=b"400"{return Err("Native extended stack recursion");}
        if a.exec(b"nested(1000000)")!=Err("JavaScript exception - unsupported API or syntax"){return Err("Native stack limit not enforced");}
        crate::serial::line("H5K: QUICKJS_DEEP_STACK_RECOVERY_OK");
        b.exec(b"let count=7;")?;
        let mut out=[0u8;16];
        let n=a.eval(b"String(count)",&mut out)?;if &out[..n]!=b"42"{return Err("Native realm A");}
        let n=b.eval(b"String(count)",&mut out)?;if &out[..n]!=b"7"{return Err("Native realm B");}
        if a.exec(b"throw new Error('fixture')")!=Err("JavaScript exception - unsupported API or syntax"){return Err("Native exception handling");}
        let n=a.eval(b"String(++count)",&mut out)?;if &out[..n]!=b"43"{return Err("Native realm recovery");}
        if !a.add_module(b"https://example.test/lib.js",b"export const answer=42".to_vec())||
            !a.add_module(b"https://example.test/main.js",b"import {answer} from './lib.js'; globalThis.moduleAnswer=answer;".to_vec()){return Err("Native module registration");}
        a.exec_module(b"https://example.test/main.js")?;
        let n=a.eval(b"String(moduleAnswer)",&mut out)?;if &out[..n]!=b"42"{return Err("Native relative module import");}
        if a.exec_module(b"https://example.test/missing.js")!=Err("JavaScript exception - unsupported API or syntax"){return Err("Native missing module isolation");}
        // Exercise the same dynamic policy as initial page execution, with
        // no fixed number of batches. Keep the original 600-job regression.
        for target in [600u32,10000,if crate::heap::capacity()>=512*M{100000}else{2048}]{
            let code=alloc::format!("globalThis.h5jobs=0;globalThis.h5next=function(){{if(++h5jobs<{})Promise.resolve().then(h5next)}};Promise.resolve().then(h5next);",target);
            a.start_deferred(1,code.as_bytes())?;
            loop{if let Some(reply)=a.poll_deferred()?{if !reply.is_empty(){return Err("Deferred eval reply");}break;}}
            let mut cp=JobCheckpoint::new(crate::platform::ticks(),false);
            loop{a.start_jobs(&mut cp)?;let more=loop{if let Some(more)=a.poll_jobs(&mut cp)?{break more;}};if !more{break;}}
            let n=a.eval(b"String(h5jobs)",&mut out)?;
            if &out[..n]!=alloc::format!("{}",target).as_bytes()||cp.jobs<target as u64{return Err("Dynamic job chain data integrity");}
            crate::serial::metric("H5K: QUICKJS_DYNAMIC_COMPLETED=",target as u64);
        }
        crate::serial::line("H5K: QUICKJS_DEFERRED_600_JOBS_OK");
        crate::serial::line("H5K: QUICKJS_DYNAMIC_10000_JOBS_OK");
        if crate::heap::capacity()>=512*M{crate::serial::line("H5K: QUICKJS_DYNAMIC_100000_JOBS_OK");}
        // Deterministic policy checks: useful progress expands batches, slow
        // batches contract, zero-progress and elapsed-time exhaustion fail.
        let mut cp=JobCheckpoint::new(0,false);
        if cp.begin(0)?!=32||!cp.accept(1,32,true)?||cp.begin(1)?!=64||!cp.accept(2,64,true)?||cp.begin(2)?!=128||!cp.accept(3,128,true)?||cp.begin(3)?!=256||!cp.accept(20,256,true)?||cp.begin(20)?!=128{return Err("Adaptive batch policy");}
        if cp.accept(21,0,true).is_ok()||cp.check(12000).is_ok(){return Err("Dynamic watchdog policy");}
        crate::serial::line("H5K: QUICKJS_DYNAMIC_WATCHDOG_OK");
        if !a.add_module(b"https://example.test/dynamic.js",b"globalThis.dynamicModuleJobs=0;await new Promise(resolve=>{function next(){if(++dynamicModuleJobs<10000)Promise.resolve().then(next);else resolve()}Promise.resolve().then(next)});".to_vec()){return Err("Dynamic module registration");}
        a.exec_module(b"https://example.test/dynamic.js")?;
        let n=a.eval(b"String(dynamicModuleJobs)",&mut out)?;
        if &out[..n]!=b"10000"{return Err("Dynamic module jobs data integrity");}
        crate::serial::line("H5K: QUICKJS_DYNAMIC_MODULE_10000_OK");
        if a.budget>=12*M&&a.budget<48*M{
            // Actual medium-profile mappings: retained arrays exceed the old 8 MiB heap.
            a.exec(b"globalThis.medium=[];for(let i=0;i<3;i++){let x=new Uint8Array(3*1024*1024);x[0]=i+1;x[x.length-1]=i+4;medium.push(x)}")?;
            let n=a.eval(b"String(medium.reduce((s,x)=>s+x[0]+x[x.length-1],0))",&mut out)?;
            if &out[..n]!=b"21"{return Err("Native medium heap data integrity");}
            a.exec(b"medium=null")?;crate::serial::line("H5K: QUICKJS_MEDIUM_HEAP_9M_OK");
        }
        if crate::heap::capacity()>=512*M{
            if a.budget<48*M{return Err("High-memory qualification requires full native budget");}
            // Touch five independent 5 MiB arrays, forcing real guest mappings
            // beyond the old 16 MiB limit, then verify persistence across RPC.
            a.exec(b"globalThis.h5mem=[];for(let i=0;i<5;i++){let x=new Uint8Array(5*1024*1024);x[0]=i+1;x[x.length-1]=i+11;h5mem.push(x)}")?;
            let n=a.eval(b"String(h5mem.reduce((s,x)=>s+x[0]+x[x.length-1],0))",&mut out)?;
            if &out[..n]!=b"80"{return Err("Native expanded heap data integrity");}
            a.exec(b"h5mem=null")?;
            let n=a.eval(b"String(count)",&mut out)?;if &out[..n]!=b"43"{return Err("Native expanded heap recovery");}
            crate::serial::line("H5K: QUICKJS_HIGH_HEAP_25M_OK");
        }
        // A genuinely self-replenishing microtask queue must be interrupted
        // even though its completed-job count continues to increase.
        a.exec(b"globalThis.h5forever=function(){Promise.resolve().then(h5forever)};Promise.resolve().then(h5forever);")?;
        let mut infinite=JobCheckpoint::new(crate::platform::ticks(),true);
        let stopped=loop{
            if let Err(e)=a.start_jobs(&mut infinite){break e;}
            let result=loop{match a.poll_jobs(&mut infinite){Ok(None)=>{},v=>break v}};
            match result{Err(e)=>break e,Ok(Some(true))=>{},_=>return Err("Infinite chain incorrectly completed")}
        };
        if stopped!="JavaScript Promise checkpoint time budget exceeded"||infinite.jobs==0{return Err("Infinite chain watchdog qualification");}
        drop(a);
        crate::serial::line("H5K: QUICKJS_DYNAMIC_INFINITE_STOP_OK");
        let n=b.eval(b"String(++count)",&mut out)?;if &out[..n]!=b"8"{return Err("Native independent realm");}
        Ok(())
    };
    match test(){Ok(())=>true,Err(e)=>{crate::serial::line("H5K: QUICKJS_NATIVE_SESSION_FAILED");crate::serial::line(e);false}}
}

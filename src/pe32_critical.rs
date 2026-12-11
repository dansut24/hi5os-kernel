//! Process-local bounded PE32 RTL_CRITICAL_SECTION model.
// The kernel table is authoritative; the guest receives a 24-byte ABI mirror.
// Spin counts are retained, not busy-waited by the cooperative runtime.
pub const FIRST:usize=85;
pub const NAMES:[&str;7]=["InitializeCriticalSection","InitializeCriticalSectionAndSpinCount","InitializeCriticalSectionEx","EnterCriticalSection","TryEnterCriticalSection","LeaveCriticalSection","DeleteCriticalSection"];
pub const STACK_BYTES:[u8;7]=[4,8,12,4,4,4,4];
pub const BYTES:usize=24;
use alloc::vec::Vec;
pub const LIMIT:usize=4096;
const GROW:usize=64;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Entry{pub addr:u32,pub owner:u32,pub depth:u32,pub spin:u32}
const EMPTY:Entry=Entry{addr:0,owner:0,depth:0,spin:0};
pub struct Table{entries:Vec<Entry>,active:usize,peak:usize}
impl Entry{
    pub fn words(self)->[u32;6]{
        // No debug block or kernel semaphore exposed. LockCount -1 when unlocked.
        [0,self.depth.wrapping_sub(1),self.depth,self.owner,0,self.spin]
    }
}
impl Table{
    pub const fn new()->Self{Self{entries:Vec::new(),active:0,peak:0}}
    fn index(&self,p:u32)->Result<usize,u32>{if p==0{return Err(87);}self.entries.iter().position(|e|e.addr==p).ok_or(87)}
    pub fn init(&mut self,p:u32,spin:u32,flags:u32)->Result<Entry,u32>{
        if p==0||p%4!=0||p.checked_add(BYTES as u32).is_none()||flags&!0x01000000!=0{return Err(87);}
        if self.entries.iter().any(|e|e.addr!=0&&p<e.addr+BYTES as u32&&e.addr<p+BYTES as u32){return Err(87);}
        let i=if let Some(i)=self.entries.iter().position(|e|e.addr==0){i}else{
            let old=self.entries.len();
            if old>=LIMIT{return Err(8);}
            let grow=GROW.min(LIMIT-old);
            self.entries.try_reserve_exact(grow).map_err(|_|8u32)?;
            self.entries.resize(old+grow,EMPTY);old
        };
        let e=Entry{addr:p,owner:0,depth:0,spin};self.entries[i]=e;self.active+=1;self.peak=self.peak.max(self.active);Ok(e)
    }
    pub fn get(&self,p:u32)->Result<Entry,u32>{Ok(self.entries[self.index(p)?])}
    pub fn enter(&mut self,p:u32,tid:u32)->Result<Option<Entry>,u32>{
        if tid==0{return Err(87);}
        let i=self.index(p)?;let e=&mut self.entries[i];
        if e.owner!=0&&e.owner!=tid{return Ok(None);}
        if e.depth==i32::MAX as u32{return Err(8);}
        e.owner=tid;e.depth+=1;Ok(Some(*e))
    }
    pub fn leave(&mut self,p:u32,tid:u32)->Result<Entry,u32>{
        let i=self.index(p)?;let e=&mut self.entries[i];
        if e.owner!=tid||e.depth==0{return Err(288);}
        e.depth-=1;if e.depth==0{e.owner=0;}Ok(*e)
    }
    pub fn delete(&mut self,p:u32)->Result<(),u32>{
        let i=self.index(p)?;if self.entries[i].depth!=0{return Err(170);}
        self.entries[i]=EMPTY;self.active-=1;Ok(())
    }
    pub fn empty(&self)->bool{self.active==0}
    pub fn active(&self)->usize{self.active}
    pub fn peak(&self)->usize{self.peak}
    pub fn owns(&self,tid:u32)->bool{self.entries.iter().any(|e|e.owner==tid)}
}
pub fn self_test()->bool{
    let mut t=Table::new();let p=0x1000;
    let Ok(e)=t.init(p,4000,0x01000000)else{return false;};
    if e.words()!=[0,u32::MAX,0,0,0,4000]||t.init(p+4,0,0)!=Err(87)||t.init(3,0,0)!=Err(87)||t.init(0x2000,0,1)!=Err(87){return false;}
    if t.enter(p,1).ok().flatten().map(|e|e.depth)!=Some(1)||t.enter(p,1).ok().flatten().map(|e|e.depth)!=Some(2)||t.enter(p,2)!=Ok(None)||t.leave(p,2)!=Err(288)||t.delete(p)!=Err(170){return false;}
    if t.leave(p,1).map(|e|e.depth)!=Ok(1)||t.enter(p,2)!=Ok(None)||t.leave(p,1).map(|e|e.owner)!=Ok(0)||t.enter(p,2).ok().flatten().map(|e|e.owner)!=Some(2){return false;}
    if t.leave(p,2).is_err()||t.delete(p).is_err()||t.get(p)!=Err(87)||!t.empty(){return false;}
    for i in 0..LIMIT{if t.init(p+i as u32*32,0,0).is_err(){return false;}}
    if t.active()!=LIMIT||t.peak()!=LIMIT||t.init(0x40000,0,0)!=Err(8){return false;}
    if t.delete(p+64*32).is_err()||t.init(0x40000,0,0).is_err(){return false;}
    for i in 0..LIMIT{if i!=64&&t.delete(p+i as u32*32).is_err(){return false;}}
    t.delete(0x40000).is_ok()&&t.empty()&&t.peak()==LIMIT
}

//! Process-local SRW lock model for the cooperative PE32 runtime.
//! Zero is the static initializer; active entries track individual owners.
//! Guest words are opaque mirrors, not Windows' internal bit encoding.
//! No mixing with inline native Windows lock manipulation.
pub const FIRST:usize=116;
pub const NAMES:[&str;7]=["InitializeSRWLock","AcquireSRWLockExclusive","AcquireSRWLockShared","TryAcquireSRWLockExclusive","TryAcquireSRWLockShared","ReleaseSRWLockExclusive","ReleaseSRWLockShared"];
const LIMIT:usize=128;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Entry{addr:u32,writer:u8,readers:u8}
const EMPTY:Entry=Entry{addr:0,writer:0,readers:0};
impl Entry{
    fn word(self)->u32{if self.writer!=0{1}else if self.readers!=0{1|((self.readers.count_ones())<<4)}else{0}}
    fn holds(self,tid:u8)->bool{self.writer==tid||self.readers&(1<<(tid-1))!=0}
}
pub struct Table{entries:[Entry;LIMIT]}
impl Table{
    pub const fn new()->Self{Self{entries:[EMPTY;LIMIT]}}
    fn find(&self,p:u32)->Option<usize>{self.entries.iter().position(|e|e.addr==p&&p!=0)}
    fn valid(p:u32,tid:u8)->bool{p!=0&&p%4==0&&(1..=3).contains(&tid)}
    pub fn init(&self,p:u32)->Result<(),u32>{
        if p==0||p%4!=0{return Err(87);}if self.find(p).is_some(){return Err(170);}Ok(())
    }
    pub fn acquire(&mut self,p:u32,word:u32,tid:u8,exclusive:bool)->Result<Option<u32>,u32>{
        if !Self::valid(p,tid){return Err(87);}
        let i=if let Some(i)=self.find(p){i}else{
            if word!=0{return Err(87);}
            self.entries.iter().position(|e|e.addr==0).ok_or(8u32)?
        };
        let mut e=self.entries[i];if e.addr==0{e.addr=p;}
        if word!=e.word(){return Err(87);}
        if e.holds(tid)||e.writer!=0||exclusive&&e.readers!=0{return Ok(None);}
        if exclusive{e.writer=tid;}else{e.readers|=1<<(tid-1);}
        self.entries[i]=e;Ok(Some(e.word()))
    }
    pub fn release(&mut self,p:u32,word:u32,tid:u8,exclusive:bool)->Result<u32,u32>{
        if !Self::valid(p,tid){return Err(87);}
        let i=self.find(p).ok_or(288u32)?;let mut e=self.entries[i];
        if word!=e.word(){return Err(87);}
        if exclusive{if e.writer!=tid{return Err(288);}e.writer=0;}
        else{let bit=1<<(tid-1);if e.readers&bit==0{return Err(288);}e.readers&=!bit;}
        let v=e.word();self.entries[i]=if v==0{EMPTY}else{e};Ok(v)
    }
    pub fn owns(&self,tid:u8)->bool{(1..=3).contains(&tid)&&self.entries.iter().any(|e|e.addr!=0&&e.holds(tid))}
    pub fn empty(&self)->bool{self.entries.iter().all(|e|e.addr==0)}
}
pub fn self_test()->bool{
    let mut t=Table::new();let p=0x1000;
    if t.init(p)!=Ok(())||t.acquire(p,7,1,true)!=Err(87)||t.acquire(p,0,1,true)!=Ok(Some(1))||t.init(p)!=Err(170)||t.acquire(p,1,2,false)!=Ok(None)||t.acquire(p,1,1,true)!=Ok(None)||t.release(p,1,2,true)!=Err(288)||t.release(p,1,1,false)!=Err(288)||t.release(p,1,1,true)!=Ok(0){return false;}
    if t.acquire(p,0,1,false)!=Ok(Some(17))||t.acquire(p,17,2,false)!=Ok(Some(33))||t.acquire(p,33,3,true)!=Ok(None)||t.acquire(p,33,1,true)!=Ok(None)||t.release(p,33,1,false)!=Ok(17)||t.release(p,17,2,false)!=Ok(0)||!t.empty(){return false;}
    for i in 0..LIMIT{if t.acquire(p+i as u32*4,0,1,true)!=Ok(Some(1)){return false;}}
    if t.acquire(0x4000,0,1,true)!=Err(8)||!t.owns(1){return false;}
    for i in 0..LIMIT{if t.release(p+i as u32*4,1,1,true)!=Ok(0){return false;}}
    t.empty()&&!t.owns(1)
}

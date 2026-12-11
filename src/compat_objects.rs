//! Versioned, internal Hi5OS compatibility service contract. These IDs are
//! deliberately unrelated to Windows build-specific NT syscall numbers.
//! This is a typed contract and in-kernel object-table foundation; it is not
//! yet a user-mode syscall transport or a PE ntdll implementation.
use alloc::vec::Vec;
pub const ABI_VERSION:u32=1;
pub const SECTION_HANDLE_BASE:u64=0x48500000;
pub const MAX_HANDLES:usize=256;
#[repr(u32)]
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Service{QueryModule=0x1000,LookupUnwind=0x1001,CloseObject=0x1100,DuplicateObject=0x1101,QueryObject=0x1102}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind{Section,Process,Thread,Event,Mutex,Semaphore,File,RegistryKey}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Handle{pub id:u64,pub owner:u32,pub object:u64,pub kind:Kind,pub rights:u32}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Error{InvalidHandle,AccessDenied,Capacity}
pub struct Table{entries:Vec<Handle>,next:u64}
impl Table{
    pub const fn new()->Self{Self{entries:Vec::new(),next:SECTION_HANDLE_BASE}}
    pub fn clear(&mut self){self.entries.clear();self.next=SECTION_HANDLE_BASE;}
    pub fn get(&self,owner:u32,id:u64)->Option<Handle>{self.entries.iter().copied().find(|h|h.owner==owner&&h.id==id)}
    pub fn insert(&mut self,owner:u32,object:u64,kind:Kind,rights:u32)->Result<u64,Error>{
        if owner==0||object==0||self.entries.len()>=MAX_HANDLES||self.next>=SECTION_HANDLE_BASE+0x10000{return Err(Error::Capacity);}
        self.entries.try_reserve(1).map_err(|_|Error::Capacity)?;
        let id=self.next;self.next+=1;
        self.entries.push(Handle{id,owner,object,kind,rights});Ok(id)
    }
    pub fn duplicate(&mut self,owner:u32,id:u64,target:u32,rights:Option<u32>)->Result<u64,Error>{
        let src=self.get(owner,id).ok_or(Error::InvalidHandle)?;
        // Until a real process authorization service is wired, refuse all
        // cross-process copies, even for an otherwise valid source handle.
        if owner!=target{return Err(Error::AccessDenied);}
        let rights=rights.unwrap_or(src.rights);
        if rights&!src.rights!=0{return Err(Error::AccessDenied);}
        self.insert(target,src.object,src.kind,rights)
    }
    pub fn close(&mut self,owner:u32,id:u64)->Result<Handle,Error>{
        let i=self.entries.iter().position(|h|h.owner==owner&&h.id==id).ok_or(Error::InvalidHandle)?;
        Ok(self.entries.swap_remove(i))
    }
    pub fn references(&self,object:u64,kind:Kind)->usize{self.entries.iter().filter(|h|h.object==object&&h.kind==kind).count()}
}
pub fn self_test()->bool{
    let mut t=Table::new();
    let Ok(a)=t.insert(1,9,Kind::Section,6)else{return false;};
    let Ok(b)=t.duplicate(1,a,1,Some(4))else{return false;};
    if a==b||t.get(1,b).is_none_or(|h|h.rights!=4||h.object!=9)||t.references(9,Kind::Section)!=2{return false;}
    if t.duplicate(1,b,1,Some(6))!=Err(Error::AccessDenied)||t.duplicate(1,a,2,None)!=Err(Error::AccessDenied)||t.get(2,a).is_some(){return false;}
    if t.close(1,a).is_err()||t.close(1,a)!=Err(Error::InvalidHandle)||t.references(9,Kind::Section)!=1||t.close(1,b).is_err()||t.references(9,Kind::Section)!=0{return false;}
    for i in 0..MAX_HANDLES{if t.insert(1,i as u64+1,Kind::Event,1).is_err(){return false;}}
    t.insert(1,1,Kind::Event,1)==Err(Error::Capacity)
}

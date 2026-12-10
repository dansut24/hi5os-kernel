//! Bounded default-fiber storage, one context per cooperative native thread.
// Callbacks are retained as guest addresses, never executed by the kernel.
// Cleanup requiring guest callback execution is explicitly rejected until a
// qualified user-mode callback continuation is available.
pub const FIRST:usize=92;
pub const NAMES:[&str;4]=["FlsAlloc","FlsFree","FlsGetValue","FlsSetValue"];
pub const STACK_BYTES:[u8;4]=[4,4,4,8];
pub const LIMIT:usize=128;
pub const CONTEXTS:usize=3;
#[derive(Clone,Copy)]
struct Slot{used:bool,callback:u32,values:[u32;CONTEXTS]}
const EMPTY:Slot=Slot{used:false,callback:0,values:[0;CONTEXTS]};
pub struct Table{slots:[Slot;LIMIT]}
impl Table{
    pub const fn new()->Self{Self{slots:[EMPTY;LIMIT]}}
    fn slot(&self,index:u32)->Result<&Slot,u32>{
        self.slots.get(index as usize).filter(|s|s.used).ok_or(87)
    }
    fn slot_mut(&mut self,index:u32)->Result<&mut Slot,u32>{
        self.slots.get_mut(index as usize).filter(|s|s.used).ok_or(87)
    }
    pub fn alloc(&mut self,callback:u32)->Result<u32,u32>{
        let i=self.slots.iter().position(|s|!s.used).ok_or(8u32)?;
        self.slots[i]=Slot{used:true,callback,values:[0;CONTEXTS]};Ok(i as u32)
    }
    pub fn get(&self,index:u32,context:usize)->Result<u32,u32>{
        self.slot(index)?.values.get(context).copied().ok_or(87)
    }
    pub fn set(&mut self,index:u32,context:usize,value:u32)->Result<(),u32>{
        *self.slot_mut(index)?.values.get_mut(context).ok_or(87u32)?=value;Ok(())
    }
    pub fn free(&mut self,index:u32)->Result<(),u32>{
        let s=self.slot_mut(index)?;
        if s.callback!=0&&s.values.iter().any(|&v|v!=0){return Err(50);}
        *s=EMPTY;Ok(())
    }
    pub fn exit_context(&mut self,context:usize)->Result<(),u32>{
        if context>=CONTEXTS{return Err(87);}
        if self.slots.iter().any(|s|s.used&&s.callback!=0&&s.values[context]!=0){return Err(50);}
        for s in &mut self.slots{s.values[context]=0;}Ok(())
    }
    pub fn can_exit(&self)->bool{
        !self.slots.iter().any(|s|s.used&&s.callback!=0&&s.values.iter().any(|&v|v!=0))
    }
    pub fn empty(&self)->bool{self.slots.iter().all(|s|!s.used)}
}
pub fn self_test()->bool{
    let mut t=Table::new();
    if t.get(0,0)!=Err(87)||t.free(0)!=Err(87)||t.alloc(0)!=Ok(0)||t.alloc(0x1234)!=Ok(1){return false;}
    if t.set(0,0,0x1111).is_err()||t.set(0,1,0x2222).is_err()||t.get(0,2)!=Ok(0)||
        t.get(0,0)!=Ok(0x1111)||t.get(0,1)!=Ok(0x2222)||t.get(0,3)!=Err(87){return false;}
    if t.set(1,1,7).is_err()||t.free(1)!=Err(50)||t.exit_context(1)!=Err(50)||
        t.can_exit()||t.get(0,1)!=Ok(0x2222)||t.get(1,1)!=Ok(7){return false;}
    if t.set(1,1,0).is_err()||t.exit_context(1).is_err()||t.get(0,1)!=Ok(0)||
        t.get(0,0)!=Ok(0x1111)||t.free(1).is_err()||t.free(0).is_err()||!t.empty(){return false;}
    for i in 0..LIMIT{if t.alloc(0)!=Ok(i as u32){return false;}}
    if t.alloc(0)!=Err(8)||t.free(17).is_err()||t.alloc(0)!=Ok(17)||t.get(17,0)!=Ok(0){return false;}
    true
}

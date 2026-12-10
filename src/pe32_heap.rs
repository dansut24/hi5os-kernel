//! Bounded PE32 process heap. Metadata is kernel-owned, payload guest-only.
pub const FIRST:usize=96;
pub const NAMES:[&str;6]=["GetProcessHeap","HeapAlloc","HeapFree","HeapReAlloc","HeapSize","HeapValidate"];
pub const STACK_BYTES:[u8;6]=[0,12,12,16,12,12];
pub const START:usize=0x200000;
pub const SIZE:usize=4*1024*1024;
pub const HANDLE:u32=0x66001;
const LIMIT:usize=512;
#[derive(Clone,Copy)]
struct Block{off:usize,len:usize,requested:usize}
const EMPTY:Block=Block{off:0,len:0,requested:0};
pub struct Heap{blocks:[Block;LIMIT]}
impl Heap{
    pub const fn new()->Self{Self{blocks:[EMPTY;LIMIT]}}
    fn find(&self,off:usize)->Result<usize,u32>{self.blocks.iter().position(|b|b.len!=0&&b.off==off).ok_or(87)}
    fn room(&self,off:usize,len:usize,skip:usize)->bool{
        off.checked_add(len).is_some_and(|end|end<=SIZE&&self.blocks.iter().enumerate().all(|(i,b)|i==skip||b.len==0||end<=b.off||off>=b.off+b.len))
    }
    fn rounded(n:usize)->Result<usize,u32>{n.max(1).checked_add(7).map(|v|v&!7).filter(|&v|v<=SIZE).ok_or(8)}
    pub fn alloc(&mut self,n:usize)->Result<usize,u32>{
        let len=Self::rounded(n)?;let i=self.blocks.iter().position(|b|b.len==0).ok_or(8u32)?;
        let mut off=0;
        while !self.room(off,len,LIMIT){
            if off+len>SIZE{return Err(8);}
            off=self.blocks.iter().filter(|b|b.len!=0&&off<b.off+b.len&&b.off<off+len).map(|b|b.off+b.len).max().ok_or(8u32)?;
        }
        self.blocks[i]=Block{off,len,requested:n};Ok(off)
    }
    pub fn size(&self,off:usize)->Result<usize,u32>{Ok(self.blocks[self.find(off)?].requested)}
    pub fn free(&mut self,off:usize)->Result<usize,u32>{let i=self.find(off)?;let n=self.blocks[i].len;self.blocks[i]=EMPTY;Ok(n)}
    // Returns new offset, previous requested size, old rounded size and new rounded size.
    pub fn resize(&mut self,off:usize,n:usize,in_place:bool)->Result<(usize,usize,usize,usize),u32>{
        let i=self.find(off)?;let b=self.blocks[i];let len=Self::rounded(n)?;
        if self.room(off,len,i){self.blocks[i]=Block{off,len,requested:n};return Ok((off,b.requested,b.len,len));}
        if in_place{return Err(8);}
        let dest=self.alloc(n)?;self.blocks[i]=EMPTY;Ok((dest,b.requested,b.len,len))
    }
    pub fn empty(&self)->bool{self.blocks.iter().all(|b|b.len==0)}
}
pub fn self_test()->bool{
    let mut h=Heap::new();if h.alloc(0)!=Ok(0)||h.alloc(9)!=Ok(8)||h.size(8)!=Ok(9)||h.free(9)!=Err(87){return false;}
    if h.resize(0,32,true)!=Err(8)||h.resize(0,32,false)!=Ok((24,0,8,32))||h.size(0)!=Err(87){return false;}
    if h.free(8)!=Ok(16)||h.free(24)!=Ok(32)||!h.empty(){return false;}
    h.alloc(SIZE)==Ok(0)&&h.alloc(1)==Err(8)
}

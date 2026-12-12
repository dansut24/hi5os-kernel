//! Shared logical device-context state for the isolated Win32 desktop.
//! Screen DCs use actual boot framebuffer geometry. No compositor writes,
//! drawing, bitmap allocation, or font rendering are implied by these handles.
use crate::compat_gdi::{Object,Store};
#[derive(Clone,Copy,PartialEq,Eq)]pub enum Target{Screen,Window(u64),Memory}
#[derive(Clone,Copy)]pub struct State{pub bitmap:u64,pub stretch:u32,pub brush:u64,pub pen:u64,pub font:u64,pub text:u32,pub background:u32,pub mode:u32,pub align:u32,pub rop:u32}
impl State{
    fn new()->Self{Self{bitmap:0,stretch:1,brush:Store::stock_handle(0).unwrap(),pen:Store::stock_handle(7).unwrap(),font:Store::stock_handle(13).unwrap(),text:0,background:0xffffff,mode:2,align:0,rop:13}}
}
#[derive(Clone,Copy)]pub struct Dc{pub target:Target,pub owner:u32,pub state:State}
pub const BASE:u64=0x48700000;
pub struct Table{slots:alloc::vec::Vec<(u64,Dc)>,next:u64}
impl Table{
    pub const fn new()->Self{Self{slots:alloc::vec::Vec::new(),next:BASE}}
    pub fn clear(&mut self){self.slots.clear();self.next=BASE;}
    pub fn create(&mut self,target:Target,owner:u32)->Option<u64>{
        if self.slots.len()>=128||self.next>=BASE+0x10000{return None;}
        self.slots.try_reserve(1).ok()?;
        let h=self.next;self.next+=1;
        self.slots.push((h,Dc{target,owner,state:State::new()}));Some(h)
    }
    pub fn get(&self,h:u64,owner:u32)->Option<Dc>{self.slots.iter().find(|x|x.0==h&&x.1.owner==owner).map(|x|x.1)}
    pub fn get_mut(&mut self,h:u64,owner:u32)->Option<&mut Dc>{self.slots.iter_mut().find(|x|x.0==h&&x.1.owner==owner).map(|x|&mut x.1)}
    pub fn release(&mut self,h:u64,owner:u32,target:Target)->bool{
        if let Some(i)=self.slots.iter().position(|x|x.0==h&&x.1.owner==owner&&x.1.target==target){self.slots.swap_remove(i);true}else{false}
    }
    pub fn selected(&self,h:u64)->bool{self.slots.iter().any(|x|x.1.state.bitmap==h||x.1.state.brush==h||x.1.state.pen==h||x.1.state.font==h)}
    pub fn select(&mut self,h:u64,owner:u32,obj:u64,gdi:&Store)->Option<u64>{
        let o=gdi.get(obj)?;let dc=self.get_mut(h,owner)?;
        let slot=match o{Object::Brush{..}=>&mut dc.state.brush,Object::Pen{..}=>&mut dc.state.pen,Object::Font{..}=>&mut dc.state.font};
        let old=*slot;*slot=obj;Some(old)
    }
}
// Virtual desktop uses 96 logical DPI. Pixel dimensions come from GOP.
// Unsupported device capabilities are not advertised as supported.
pub fn caps(width:u32,height:u32,index:i32)->Option<u32>{
    Some(match index{0=>0x300,2=>1,8|118=>width,10|117=>height,12=>32,14=>1,24=>0xffffffff,88|90=>96,104=>0,106=>0,108=>0,110=>0,116=>0,_=>return None})
}
pub fn system_color(index:u32)->Option<u32>{
    Some(match index{
        0|4|15=>0xf0f0f0,1=>0,2=>0xc56b20,3=>0xbfbfbf,5|14=>0xffffff,
        6|7|8|12|18|19|23=>0,9|20|24|27=>0xffffff,10|11|16|17=>0xa0a0a0,
        13|26|29=>0xc56b20,21=>0x696969,22=>0xe3e3e3,28=>0xd8e4ec,30=>0xf0f0f0,
        _=>return None
    })
}
pub fn self_test()->bool{
    let mut t=Table::new();let mut g=Store::new();
    let Some(h)=t.create(Target::Screen,1)else{return false;};
    let Some(m)=t.create(Target::Memory,1)else{return false;};
    let Some(b)=g.create(Object::Brush{style:0,color:0x123456,hatch:0})else{return false;};
    h!=m&&t.get(h,2).is_none()&&!t.release(h,1,Target::Memory)
        &&t.select(h,1,b,&g)==Store::stock_handle(0)&&t.selected(b)
        &&t.release(h,1,Target::Screen)&&!t.selected(b)&&!t.release(h,1,Target::Screen)
        &&t.release(m,1,Target::Memory)&&caps(1920,1080,8)==Some(1920)
        &&caps(1920,1080,90)==Some(96)&&caps(1920,1080,-1).is_none()
}

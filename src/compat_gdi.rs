//! Shared bounded GDI object store; no DC or drawing implementation here.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Object{Brush{style:u32,color:u32,hatch:u64},Pen{style:u32,width:i32,color:u32},Font{logfont:[u8;92]}}
pub const BASE:u64=0x48600000;
const STOCK:u64=BASE+0x10000;
pub struct Store{slots:alloc::vec::Vec<(u64,Object)>,next:u64}
impl Store{
    pub const fn new()->Self{Self{slots:alloc::vec::Vec::new(),next:BASE}}
    pub fn clear(&mut self){self.slots.clear();self.next=BASE;}
    pub fn create(&mut self,o:Object)->Option<u64>{
        if self.slots.len()>=256||self.next>=STOCK{return None;}
        self.slots.try_reserve(1).ok()?;
        let h=self.next;self.next+=1;self.slots.push((h,o));Some(h)
    }
    pub fn get(&self,h:u64)->Option<Object>{
        if h>=STOCK{return stock((h-STOCK).try_into().ok()?);}
        self.slots.iter().find(|x|x.0==h).map(|x|x.1)
    }
    pub fn delete(&mut self,h:u64)->bool{
        if h>=STOCK{return self.get(h).is_some();}
        if let Some(i)=self.slots.iter().position(|x|x.0==h){self.slots.swap_remove(i);true}else{false}
    }
    pub fn stock_handle(id:u32)->Option<u64>{stock(id).map(|_|STOCK+id as u64)}
}
fn stock(id:u32)->Option<Object>{
    let brush=|style,color|Object::Brush{style,color,hatch:0};
    let pen=|style,color|Object::Pen{style,width:1,color};
    Some(match id{
        0=>brush(0,0xffffff),1=>brush(0,0xc0c0c0),2=>brush(0,0x808080),3=>brush(0,0x404040),4=>brush(0,0),5=>brush(1,0),
        6=>pen(0,0xffffff),7=>pen(0,0),8=>pen(5,0),
        10|11|12|13|14|16|17=>{
            let mut logfont=[0u8;92];logfont[..4].copy_from_slice(&(-12i32).to_le_bytes());
            logfont[16..20].copy_from_slice(&400i32.to_le_bytes());logfont[23]=1;
            let name=match id{10|16=>"Courier",11=>"Arial",12=>"Courier New",14=>"Terminal",17=>"MS Shell Dlg",_=>"System"};
            for(i,c)in name.encode_utf16().enumerate(){logfont[28+i*2..30+i*2].copy_from_slice(&c.to_le_bytes());}
            Object::Font{logfont}
        },
        _=>return None
    })
}
pub fn self_test()->bool{
    let mut t=Store::new();
    let a=Object::Brush{style:0,color:0x123456,hatch:0};
    let b=Object::Pen{style:0,width:2,color:0xabcdef};
    let Some(h)=t.create(a)else{return false;};
    let Some(k)=t.create(b)else{return false;};
    let Some(stock)=Store::stock_handle(0)else{return false;};
    h!=k&&t.get(h)==Some(a)&&t.get(k)==Some(b)&&t.delete(h)&&!t.delete(h)&&t.get(h).is_none()&&t.delete(stock)&&t.get(stock).is_some()&&Store::stock_handle(17).is_some()&&Store::stock_handle(99).is_none()
}

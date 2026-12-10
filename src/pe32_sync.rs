//! Bounded, process-local Win32 synchronization object table for PE32.
pub const BASE:u32=0x64000;
pub const LIMIT:usize=16;
pub const MAX_WAIT:usize=4;
pub const TIMEOUT:u32=258;
#[derive(Clone,Copy,PartialEq,Eq)]enum Kind{Unused,Event,Mutex,Semaphore}
#[derive(Clone,Copy)]struct Object{kind:Kind,open:bool,manual:bool,signaled:bool,owner:u8,depth:u32,abandoned:bool,count:u32,max:u32}
const EMPTY:Object=Object{kind:Kind::Unused,open:false,manual:false,signaled:false,owner:0,depth:0,abandoned:false,count:0,max:0};
pub struct Table{objects:[Object;LIMIT]}
type R<T>=Result<T,u32>;
impl Table{
    pub const fn new()->Self{Self{objects:[EMPTY;LIMIT]}}
    fn index(&self,h:u32)->R<usize>{let i=h.checked_sub(BASE).filter(|&v|v<LIMIT as u32).ok_or(6u32)?as usize;if !self.objects[i].open{return Err(6);}Ok(i)}
    pub fn is_handle(h:u32)->bool{(BASE..BASE+LIMIT as u32).contains(&h)}
    fn add(&mut self,o:Object)->R<u32>{let i=self.objects.iter().position(|x|x.kind==Kind::Unused).ok_or(8u32)?;self.objects[i]=Object{open:true,..o};Ok(BASE+i as u32)}
    pub fn event(&mut self,manual:bool,initial:bool)->R<u32>{self.add(Object{kind:Kind::Event,manual,signaled:initial,..EMPTY})}
    pub fn mutex(&mut self,owner:u8)->R<u32>{self.add(Object{kind:Kind::Mutex,owner,depth:if owner==0{0}else{1},..EMPTY})}
    pub fn semaphore(&mut self,count:u32,max:u32)->R<u32>{if max==0||max>i32::MAX as u32||count>max{return Err(87);}self.add(Object{kind:Kind::Semaphore,count,max,..EMPTY})}
    pub fn close(&mut self,h:u32)->R<()>{let i=self.index(h)?;self.objects[i].open=false;Ok(())}
    pub fn set(&mut self,h:u32,value:bool)->R<()>{let i=self.index(h)?;let o=&mut self.objects[i];if o.kind!=Kind::Event{return Err(6);}o.signaled=value;Ok(())}
    pub fn release_mutex(&mut self,h:u32,tid:u8)->R<()>{let i=self.index(h)?;let o=&mut self.objects[i];if o.kind!=Kind::Mutex{return Err(6);}if o.owner!=tid||o.depth==0{return Err(288);}o.depth-=1;if o.depth==0{o.owner=0;}Ok(())}
    pub fn release_semaphore(&mut self,h:u32,n:u32)->R<u32>{let i=self.index(h)?;let o=&mut self.objects[i];if o.kind!=Kind::Semaphore{return Err(6);}if n==0||n>i32::MAX as u32{return Err(87);}let count=o.count.checked_add(n).filter(|v|*v<=o.max).ok_or(298u32)?;let old=o.count;o.count=count;Ok(old)}
    pub fn abandon(&mut self,tid:u8){for o in &mut self.objects{if o.open&&o.kind==Kind::Mutex&&o.owner==tid{o.owner=0;o.depth=0;o.abandoned=true;}}}
    fn ready(o:&Object,tid:u8)->bool{match o.kind{Kind::Event=>o.signaled,Kind::Mutex=>o.owner==0||o.owner==tid&&o.depth<u32::MAX,Kind::Semaphore=>o.count!=0,_=>false}}
    fn acquire(o:&mut Object,tid:u8)->bool{match o.kind{Kind::Event=>{if !o.manual{o.signaled=false;}false},Kind::Semaphore=>{o.count-=1;false},Kind::Mutex=>{let abandoned=o.abandoned;o.abandoned=false;o.owner=tid;o.depth+=1;abandoned},_=>false}}
    // Validate the complete set first; wait-all consumes nothing until all are ready.
    pub fn wait(&mut self,handles:&[u32],all:bool,tid:u8)->R<Option<u32>>{
        if handles.is_empty()||handles.len()>MAX_WAIT||tid==0{return Err(87);}
        let mut ix=[0usize;MAX_WAIT];for(i,&h)in handles.iter().enumerate(){ix[i]=self.index(h)?;if ix[..i].contains(&ix[i]){return Err(87);}}
        if all{
            if !ix[..handles.len()].iter().all(|&i|Self::ready(&self.objects[i],tid)){return Ok(None);}
            let mut abandoned=None;
            for(j,&i)in ix[..handles.len()].iter().enumerate(){if Self::acquire(&mut self.objects[i],tid)&&abandoned.is_none(){abandoned=Some(j as u32);}}
            Ok(Some(abandoned.map_or(0,|v|128+v)))
        }else{
            for(j,&i)in ix[..handles.len()].iter().enumerate(){if Self::ready(&self.objects[i],tid){return Ok(Some(j as u32+if Self::acquire(&mut self.objects[i],tid){128}else{0}));}}
            Ok(None)
        }
    }
    pub fn closed(&self)->bool{self.objects.iter().all(|o|!o.open)}
}

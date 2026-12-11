//! Owned software GDI surfaces on the existing window/compositor model.
//! Initial SRCCOPY and solid-fill primitives, not a hardware driver or full GDI.
use crate::{compositor::{Area,Surface},win_token::{Token,GUI}};
pub struct WindowSurface{pid:u32,token:Token,hwnd:u64,surface:Surface}
impl WindowSurface{
    pub fn new(desktop:&crate::winwindow::Desktop,pid:u32,token:Token,hwnd:u64)->Option<Self>{
        if pid==0||!token.permits(token,GUI){return None;}
        let [_,_,w,h]=desktop.rect(hwnd)?;
        if w<=0||h<=0{return None;}
        Some(Self{pid,token,hwnd,surface:Surface::new(w as usize,h as usize)?})
    }
    fn allows(&self,pid:u32,token:Token)->bool{self.pid==pid&&token.permits(self.token,GUI)}
    pub fn fill(&mut self,pid:u32,token:Token,rect:Area,rgb:u32)->bool{
        if !self.allows(pid,token){return false;}
        let a=rect.clipped(self.surface.w,self.surface.h);
        for y in a.y..a.y+a.h{self.surface.row_mut(y)[a.x..a.x+a.w].fill(rgb&0xffffff);}
        true
    }
    pub fn copy(&mut self,pid:u32,token:Token,src:&Self,rect:Area,x:usize,y:usize)->bool{
        if !self.allows(pid,token)||!src.allows(pid,token){return false;}
        let a=rect.clipped(src.surface.w,src.surface.h);
        let d=(Area{x,y,w:a.w,h:a.h}).clipped(self.surface.w,self.surface.h);
        for n in 0..d.h{self.surface.row_mut(d.y+n)[d.x..d.x+d.w].copy_from_slice(&src.surface.row(a.y+n)[a.x..a.x+d.w]);}
        true
    }
    pub fn pixel(&self,pid:u32,token:Token,x:usize,y:usize)->Option<u32>{
        if !self.allows(pid,token)||x>=self.surface.w||y>=self.surface.h{return None;}Some(self.surface.row(y)[x])
    }
}
pub fn self_test()->bool{
    let Some(a)=Token::standard(1,1)else{return false;};let Some(b)=Token::standard(2,1)else{return false;};
    let mut desktop=crate::winwindow::Desktop::new();
    let Some(c)=desktop.register(b"SurfaceProbe",1)else{return false;};
    let Some(h)=desktop.create_sync(c,0,[0,0,8,8])else{return false;};
    let Some(k)=desktop.create_sync(c,0,[0,0,8,8])else{return false;};
    let Some(mut src)=WindowSurface::new(&desktop,100,a,h)else{return false;};
    let Some(mut dst)=WindowSurface::new(&desktop,100,a,k)else{return false;};
    let area=Area{x:2,y:2,w:usize::MAX,h:usize::MAX};
    src.hwnd==h&&dst.hwnd==k&&src.fill(100,a,area,0x123456)&&src.pixel(100,a,7,7)==Some(0x123456)&&src.pixel(100,a,1,1)==Some(0)&&
    !src.fill(101,a,area,0)&&!src.fill(100,b,area,0)&&src.pixel(101,a,2,2).is_none()&&
    dst.copy(100,a,&src,Area{x:2,y:2,w:6,h:6},5,5)&&dst.pixel(100,a,7,7)==Some(0x123456)&&dst.pixel(100,a,4,4)==Some(0)&&
    !dst.copy(101,a,&src,Area{x:0,y:0,w:1,h:1},0,0)&&WindowSurface::new(&desktop,100,a,0).is_none()
}

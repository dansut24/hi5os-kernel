//! Hi5Compositor retained software surfaces for interactive window movement.
//! All buffers are bounded and optional; allocation failure retains immediate rendering.
use alloc::vec::Vec;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Area{pub x:usize,pub y:usize,pub w:usize,pub h:usize}
impl Area{
    pub fn clipped(self,w:usize,h:usize)->Self{let x=self.x.min(w);let y=self.y.min(h);Self{x,y,w:self.w.min(w-x),h:self.h.min(h-y)}}
    pub fn union(self,b:Self)->Self{let x=self.x.min(b.x);let y=self.y.min(b.y);Self{x,y,w:self.x.saturating_add(self.w).max(b.x.saturating_add(b.w))-x,h:self.y.saturating_add(self.h).max(b.y.saturating_add(b.h))-y}}
    pub fn shadow(self)->Self{Self{w:self.w.saturating_add(12),h:self.h.saturating_add(12),..self}}
}
pub struct Surface{pub w:usize,pub h:usize,pixels:Vec<u32>}
impl Surface{
    pub fn fits(w:usize,h:usize)->bool{w.checked_mul(h).is_some_and(|n|n!=0&&n<=2048*1536)}
    fn bounded(w:usize,h:usize,limit:usize)->Option<Self>{let n=w.checked_mul(h)?;if n==0||n>limit{return None;}let mut pixels=Vec::new();pixels.try_reserve_exact(n).ok()?;pixels.resize(n,0);Some(Self{w,h,pixels})}
    pub fn new(w:usize,h:usize)->Option<Self>{Self::bounded(w,h,2048*1536)}
    // A separate cap for temporary supersampled application presentation.
    pub fn presentation_fits(w:usize,h:usize)->bool{w.checked_mul(h).is_some_and(|n|n!=0&&n<=4*1024*1024)}
    // Keep logical dimensions unchanged when supersampling is too expensive.
    pub fn presentation(w:usize,h:usize,preferred:usize)->Option<(Self,usize)>{
        if preferred>1{
            if let Some(surface)=w.checked_mul(preferred).zip(h.checked_mul(preferred)).and_then(|(rw,rh)|Self::bounded(rw,rh,4*1024*1024)){return Some((surface,preferred));}
        }
        Self::new(w,h).map(|surface|(surface,1))
    }
    pub fn row(&self,y:usize)->&[u32]{&self.pixels[y*self.w..(y+1)*self.w]}
    pub fn row_mut(&mut self,y:usize)->&mut[u32]{&mut self.pixels[y*self.w..(y+1)*self.w]}
    /// Center-aligned bilinear sampling. Exactly averages a 2x2 block when
    /// the source is a 2x supersampled client at 100% presentation.
    pub fn filtered_pixel(&self,x:usize,y:usize,w:usize,h:usize)->u32{
        if w==0||h==0||x>=w||y>=h{return 0;}
        if w==self.w&&h==self.h{return self.row(y)[x];}
        let coord=|p:usize,src:usize,dst:usize|((p.saturating_mul(2).saturating_add(1)).saturating_mul(src).saturating_mul(128)/dst).saturating_sub(128).min((src-1)*256);
        let sx=coord(x,self.w,w);let sy=coord(y,self.h,h);
        let (x0,y0)=(sx/256,sy/256);let (x1,y1)=((x0+1).min(self.w-1),(y0+1).min(self.h-1));
        let (fx,fy)=(sx as u32&255,sy as u32&255);
        let a=self.row(y0)[x0];let b=self.row(y0)[x1];let c=self.row(y1)[x0];let d=self.row(y1)[x1];
        if a==b&&a==c&&a==d{return a;}
        let mut out=0u32;
        for shift in [0,8,16]{
            let top=((a>>shift)&255)*(256-fx)+((b>>shift)&255)*fx;
            let bottom=((c>>shift)&255)*(256-fx)+((d>>shift)&255)*fx;
            out|=((top*(256-fy)+bottom*fy+32768)>>16)<<shift;
        }out
    }
}
pub fn inside_round(x:usize,y:usize,w:usize,h:usize,r:usize)->bool{
    if x>=w||y>=h{return false;}let r=r.min(w/2).min(h/2);
    let dx=r.saturating_sub(x.min(w-1-x));let dy=r.saturating_sub(y.min(h-1-y));
    dx*dx+dy*dy<=r*r
}
pub fn span(y:usize,w:usize,h:usize,r:usize)->(usize,usize){
    if y>=h||w==0{return (0,0);}let r=r.min(w/2).min(h/2);let mut start=0;
    while start<r&&!inside_round(start,y,w,h,r){start+=1;}
    (start,w-start)
}
pub struct DragLayer{pub backdrop:Surface,pub window:Surface,pub frames:u64,pub pixels:u64,pub tick:u64}
impl DragLayer{
    // 100 Hz PIT => 2 ticks, at most 50 interactive presents per second.
    pub fn due(&self,now:u64)->bool{now.saturating_sub(self.tick)>=2}
}
pub fn self_test()->bool{
    let a=Area{x:10,y:20,w:80,h:50};let b=Area{x:40,y:10,w:90,h:50};
    if a.union(b)!= (Area{x:10,y:10,w:120,h:60})||a.shadow().clipped(60,50)!=(Area{x:10,y:20,w:50,h:30})||inside_round(0,0,80,50,14)||!inside_round(40,0,80,50,14)||inside_round(80,0,80,50,14){return false;}
    if span(0,80,50,14)!=(14,66)||span(25,80,50,14)!=(0,80){return false;}
    let Some(mut s)=Surface::new(4,3)else{return false;};s.row_mut(2)[3]=0x123456;
    let Some(mut sample)=Surface::new(2,2)else{return false;};sample.row_mut(0)[0]=0xffffff;
    // A 1216x704 FM client now fits the separate 2x presentation cap.
    // A larger client still falls back rather than increasing the normal cap.
    let fallback=Surface::presentation(1600,900,2);
    let fallback_ok=Surface::presentation_fits(2432,1408)&&!Surface::fits(2432,1408)
        &&fallback.as_ref().is_some_and(|(s,scale)|*scale==1&&s.w==1600&&s.h==900);
    drop(fallback);
    let small_ok=Surface::presentation(4,3,2).is_some_and(|(s,scale)|scale==2&&s.w==8&&s.h==6);
    fallback_ok&&small_ok&&s.row(2)[3]==0x123456&&s.row(0)[0]==0&&sample.filtered_pixel(0,0,1,1)==0x404040&&Surface::new(usize::MAX,2).is_none()&&Surface::new(0,3).is_none()
}

//! Browser-only native C++ text engine with trusted FreeType-derived assets.
use crate::ui::{Canvas,Color};
static ATLAS:&[u8]=include_bytes!("generated/web-font-atlas.bin");
#[repr(C)]
#[derive(Clone,Copy,Default)]
struct Glyph{offset:u32,advance:u32,width:u32,height:u32,left:i32,top:i32}
#[link(name="hi5webtext",kind="static")]
extern "C"{
    fn hi5_web_glyph(a:*const u8,l:usize,px:u32,bold:u32,code:u32,out:*mut Glyph)->i32;
    fn hi5_web_measure(a:*const u8,l:usize,px:u32,bold:u32,s:*const u8,n:usize)->usize;
    fn hi5_web_fit(a:*const u8,l:usize,px:u32,bold:u32,s:*const u8,n:usize,avail:usize)->usize;
}
fn glyph(px:u32,bold:bool,b:u8)->Option<Glyph>{
    let mut g=Glyph::default();
    if unsafe{hi5_web_glyph(ATLAS.as_ptr(),ATLAS.len(),px,bold as u32,b as u32,&mut g)}!=1{return None;}
    let end=(g.offset as usize).checked_add((g.width as usize).checked_mul(g.height as usize)?)?;
    if end>ATLAS.len()||g.advance==0||g.advance>64||g.width>64||g.height>64{return None;}Some(g)
}
pub fn glyph_mask(px:u32,bold:bool,b:u8)->Option<(usize,usize,usize,i32,i32,&'static [u8])>{
    let g=glyph(px,bold,b)?;
    Some((g.advance as usize,g.width as usize,g.height as usize,g.left,g.top,&ATLAS[g.offset as usize..g.offset as usize+(g.width*g.height)as usize]))
}
// Tofu sentinels from webpage::ascii_codepoint: 1 = wide .notdef
// (CJK, 1em), 2 = narrow .notdef (Arabic/Hebrew/Indic, 0.6em).
fn tofu_advance(b:u8,px:u32)->Option<usize>{match b{1=>Some(px as usize),2=>Some((px as usize*3/5).max(4)),_=>None}}
pub fn measure(s:&[u8],px:u32,bold:bool)->usize{
    if !s.iter().any(|b|matches!(b,1|2)){return unsafe{hi5_web_measure(ATLAS.as_ptr(),ATLAS.len(),px,bold as u32,s.as_ptr(),s.len())};}
    let(mut total,mut i)=(0usize,0usize);
    while i<s.len(){
        if let Some(a)=tofu_advance(s[i],px){total+=a;i+=1;continue;}
        let start=i;while i<s.len()&&tofu_advance(s[i],px).is_none(){i+=1;}
        total+=unsafe{hi5_web_measure(ATLAS.as_ptr(),ATLAS.len(),px,bold as u32,s[start..i].as_ptr(),i-start)};
    }total
}
pub fn fit(s:&[u8],px:u32,bold:bool,avail:usize)->usize{
    if !s.iter().any(|b|matches!(b,1|2)){
        let n=unsafe{hi5_web_fit(ATLAS.as_ptr(),ATLAS.len(),px,bold as u32,s.as_ptr(),s.len(),avail)};
        return n.min(s.len()).max(usize::from(!s.is_empty()));
    }
    let(mut total,mut n)=(0usize,0usize);
    while n<s.len(){
        let a=tofu_advance(s[n],px).unwrap_or_else(||measure(&s[n..n+1],px,bold));
        if total+a>avail{break;}
        total+=a;n+=1;
    }
    n.max(usize::from(!s.is_empty()))
}
pub fn draw(c:&Canvas,mut x:usize,y:usize,s:&[u8],px:u32,bold:bool,color:Color,right:usize,floor:usize){
    let left=x;
    for &b in s{
        if let Some(adv)=tofu_advance(b,px){
            if x.saturating_add(adv)>right{break;}
            // Hollow .notdef box at cap height.
            let bh=(px as usize*3/4).max(6);let bw=adv.saturating_sub(2).max(3);
            let by=y+2;
            if by+bh<=floor{
                c.rect(x+1,by,bw,1,color);c.rect(x+1,by+bh-1,bw,1,color);
                c.rect(x+1,by,1,bh,color);c.rect(x+bw,by,1,bh,color);
            }
            x+=adv;continue;
        }
        let Some(g)=glyph(px,bold,b)else{break;};
        if x.saturating_add(g.advance as usize)>right{break;}
        let mask=&ATLAS[g.offset as usize..g.offset as usize+(g.width*g.height)as usize];
        for j in 0..g.height as usize{
            let yy=y as i64+g.top as i64+j as i64;
            if yy<y as i64||yy>=floor as i64||yy>=c.fb.height as i64{continue;}
            for i in 0..g.width as usize{
                let xx=x as i64+g.left as i64+i as i64;
                if xx<left as i64||xx>=right as i64||xx>=c.fb.width as i64{continue;}
                let a=mask[j*g.width as usize+i]as u32;if a==0{continue;}
                let (xx,yy)=(xx as usize,yy as usize);
                let bg=c.sample_pixel(xx,yy);
                c.pixel(xx,yy,core::array::from_fn(|k|((color[k]as u32*a+bg[k]as u32*(255-a)+127)/255)as u8));
            }
        }
        x+=g.advance as usize;
    }
}
pub fn self_test()->bool{
    for px in (8..=48).step_by(4){for bold in [false,true]{for b in 32..=126{
        if glyph(px,bold,b).is_none(){return false;}
    }}}
    let s=b"Wide text";let small=measure(s,12,false);let big=measure(s,48,true);
    let Some(g)=glyph(24,true,b'A')else{return false;};
    let mask=&ATLAS[g.offset as usize..g.offset as usize+(g.width*g.height)as usize];
    small>0&&big>small*2&&mask.iter().any(|&a|a>0)&&measure(b"Hello",16,false)==b"Hello".iter().map(|&b|glyph(16,false,b).unwrap().advance as usize).sum::<usize>()&&measure(&[1,1,2],16,false)==16+16+9&&fit(&[1,1,1],16,false,32)==2&&fit(b"hello world",16,false,measure(b"hello wo",16,false))==6&&fit(b"hello",16,false,0)==1
}

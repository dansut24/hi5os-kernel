use std::{fs,mem};
#[repr(C)]
#[derive(Clone,Copy,Default,Debug)]
struct Glyph {glyph:u32,cluster:u32,advance_x:i32,advance_y:i32,offset_x:i32,offset_y:i32,width:u32,rows:u32,coverage:u32}
extern "C" {fn hi5_shape_probe(font:*const u8,font_len:usize,text:*const u8,text_len:usize,px:u32,out:*mut Glyph,cap:usize,written:*mut usize)->i32;}
fn font()->Vec<u8>{fs::read(std::env::var("H5_FONT").unwrap()).unwrap()}
fn shape(font:&[u8],text:&str,px:u32,cap:usize)->(i32,Vec<Glyph>){
    let mut out=vec![Glyph::default();cap];let mut n=999usize;
    let r=unsafe{hi5_shape_probe(font.as_ptr(),font.len(),text.as_ptr(),text.len(),px,out.as_mut_ptr(),out.len(),&mut n)};
    assert!(n<=cap);if r!=0{assert_eq!(n,0);}out.truncate(n);(r,out)
}
#[test]fn latin_ligatures_and_scaling(){
    assert_eq!(mem::size_of::<Glyph>(),36);let f=font();
    let (r,a)=shape(&f,"office",16,32);assert_eq!(r,0);assert!(a.len()<6&&a.len()>0);
    let (r,b)=shape(&f,"office",32,32);assert_eq!(r,0);assert_eq!(a.len(),b.len());
    assert!(a.iter().all(|g|g.glyph!=0&&g.coverage>0));
    let advance=|x:&[Glyph]|x.iter().map(|g|g.advance_x).sum::<i32>();
    assert!(advance(&b)>advance(&a));println!("LATIN_LIGATURES_PASS glyphs={} advances_26_6={}/{}",a.len(),advance(&a),advance(&b));
}
#[test]fn arabic_shaping(){
    let (r,a)=shape(&font(),"سلام",24,32);assert_eq!(r,0);assert!(a.len()>=2&&a.len()<4);
    assert!(a.iter().all(|g|g.glyph!=0&&g.coverage>0&&g.advance_x>0));
    assert!(a.windows(2).all(|w|w[0].cluster>=w[1].cluster));
    println!("ARABIC_SHAPING_PASS glyphs={} nonzero_gray_raster",a.len());
}
#[test]fn reject_bad_input(){
    let f=font();assert_ne!(shape(b"bad","office",16,32).0,0);
    assert_ne!(shape(&f,"office",16,1).0,0);assert_ne!(shape(&f,"office",97,32).0,0);
    assert_ne!(shape(&f,"",16,32).0,0);assert_ne!(shape(&f,&"x".repeat(4097),16,32).0,0);
}


const NATIVE_NAMES:[&str;16]=["Hi5Photos","Hi5Paint","Hi5Capture","Hi5Calculator","Hi5Media","Hi5Mail","Hi5Calendar","Hi5Contacts","Hi5Clock","Hi5Recorder","Hi5Camera","Hi5Archive","Hi5Backup","Hi5Security","Hi5Print","Hi5Notes"];
const NATIVE_DESC:[&str;16]=["Local image viewer","Pixel painting and BMP export","Desktop screenshot","Decimal arithmetic","Local media inspection","Local email drafts","Local appointments","Local contacts","UTC clock and countdown","Microphone readiness","Camera readiness","Archive inspection","Single-file local copy","Security and integrity status","Local print drafts","Local notes and lists"];
const NATIVE_COLORS:[Color;16]=[[51,123,169],[139,80,163],[35,113,121],[47,93,140],[147,67,124],[37,102,167],[176,75,59],[24,119,100],[62,98,147],[164,62,74],[68,90,128],[175,119,35],[40,119,88],[35,107,137],[88,102,125],[179,125,32]];
const NATIVE_FILES:[&str;16]=["","","","","","mail-draft.txt","appointments.txt","contacts.txt","","","","","","","print-draft.txt","notes.txt"];
// Shared RGB image model, bounded by existing Hi5FS and pinned image decoder.
extern "C"{fn hi5_photo_decode(data:*const u8,len:usize,out:*mut u8,cap:usize,w:*mut u32,h:*mut u32)->i32;}
#[derive(Clone)]struct Hi5Image{w:usize,h:usize,rgb:alloc::vec::Vec<u8>}
impl Hi5Image{
    fn decode(b:&[u8])->Option<Self>{
        if b.len()>crate::hi5fs::MAX_FILE{return None;}
        if let Some(p)=crate::webpage::Bitmap::parse(b){
            let w=p.w;let h=p.h;let stride=(w*3+3)&!3;let offset=u32::from_le_bytes(b.get(10..14)?.try_into().ok()?)as usize;
            let bottom=i32::from_le_bytes(b.get(22..26)?.try_into().ok()?)>0;let mut rgb=alloc::vec![0;w*h*3];
            for y in 0..h{for x in 0..w{let i=offset+(if bottom{h-1-y}else{y})*stride+x*3;let j=(y*w+x)*3;rgb[j..j+3].copy_from_slice(&[b[i+2],b[i+1],b[i]]);}}return Some(Self{w,h,rgb});
        }
        if !b.starts_with(b"\x89PNG\r\n\x1a\n")&&!b.starts_with(b"\xff\xd8"){return None;}
        let mut rgb=alloc::vec![0;1024*1024*3];let(mut w,mut h)=(0u32,0u32);
        if unsafe{hi5_photo_decode(b.as_ptr(),b.len(),rgb.as_mut_ptr(),rgb.len(),&mut w,&mut h)}!=1||w==0||h==0||w>1024||h>1024{return None;}
        rgb.truncate(w as usize*h as usize*3);rgb.shrink_to_fit();Some(Self{w:w as usize,h:h as usize,rgb})
    }
    fn view(&self,a:Rect,zoom:usize)->(usize,usize,usize,usize){let fit=(a.w*100/self.w).min(a.h*100/self.h).max(1);let scale=fit.saturating_mul(zoom).max(100);let w=(self.w*scale/10000).max(1);let h=(self.h*scale/10000).max(1);(w,h,w.saturating_sub(a.w)/2,h.saturating_sub(a.h)/2)}
    fn view_point(&self,a:Rect,zoom:usize,x:usize,y:usize)->Option<(usize,usize)>{let(w,h,ox,oy)=self.view(a,zoom);if !a.hit(x,y){return None;}let xx=x-a.x;let yy=y-a.y;if xx>=w.min(a.w)||yy>=h.min(a.h){return None;}Some(((xx+ox)*self.w/w,(yy+oy)*self.h/h))}
    fn draw_view(&self,c:&Canvas,a:Rect,zoom:usize){if a.w==0||a.h==0{return;}let(w,h,ox,oy)=self.view(a,zoom);for y in 0..h.min(a.h){for x in 0..w.min(a.w){c.pixel(a.x+x,a.y+y,self.pixel((x+ox)*self.w/w,(y+oy)*self.h/h));}}}
    // The browser negotiates the image aspect ratio with the remote renderer.
    // Unlike Photos' fit/crop mode, the frame occupies the complete client area.
    fn draw_browser_fill(&self,c:&Canvas,a:Rect){if a.w==0||a.h==0{return;}for y in 0..a.h{let sy=y*self.h/a.h;for x in 0..a.w{c.pixel(a.x+x,a.y+y,self.pixel(x*self.w/a.w,sy));}}}
    fn browser_fill_point(&self,a:Rect,x:usize,y:usize)->Option<(usize,usize)>{if !a.hit(x,y)||a.w==0||a.h==0{return None;}Some(((x-a.x)*self.w/a.w,(y-a.y)*self.h/a.h))}
    fn pixel(&self,x:usize,y:usize)->Color{let n=(y*self.w+x)*3;[self.rgb[n],self.rgb[n+1],self.rgb[n+2]]}
    fn map(&self,w:usize,h:usize,mut src:impl FnMut(usize,usize)->(usize,usize))->Self{
        let mut rgb=alloc::vec![0;w*h*3];for y in 0..h{for x in 0..w{let(a,b)=src(x,y);let n=(y*w+x)*3;rgb[n..n+3].copy_from_slice(&self.pixel(a,b));}}Self{w,h,rgb}
    }
    fn rotate(&self)->Self{self.map(self.h,self.w,|x,y|(y,self.h-1-x))}
    fn crop(&self)->Self{let dx=self.w/8;let dy=self.h/8;self.map(self.w-2*dx,self.h-2*dy,|x,y|(x+dx,y+dy))}
    fn crop_box(&self,x:usize,y:usize,w:usize,h:usize)->Option<Self>{if w==0||h==0||x.checked_add(w)?>self.w||y.checked_add(h)?>self.h{return None;}Some(self.map(w,h,|a,b|(x+a,y+b)))}
    fn resized(&self,w:usize,h:usize)->Option<Self>{if !(1..=1024).contains(&w)||!(1..=1024).contains(&h){return None;}Some(self.map(w,h,|x,y|(x*self.w/w,y*self.h/h)))}
    fn contrast(&mut self,amount:i32){for v in &mut self.rgb{*v=(((*v as i32-128)*amount/100)+128).clamp(0,255)as u8;}}
    fn png(&self)->Option<alloc::vec::Vec<u8>>{
        // Standards-compliant RGB PNG, filter 0 and bounded stored DEFLATE blocks.
        let rawlen=(self.w*3+1).checked_mul(self.h)?;
        if rawlen+rawlen/65535*5+100>crate::hi5fs::MAX_FILE{return None;}
        let mut raw=alloc::vec::Vec::with_capacity(rawlen);
        for row in self.rgb.chunks_exact(self.w*3){raw.push(0);raw.extend_from_slice(row);}
        let mut z=alloc::vec![0x78,0x01];let count=(raw.len()+65534)/65535;
        for(i,b)in raw.chunks(65535).enumerate(){z.push(u8::from(i+1==count));let len=b.len()as u16;z.extend_from_slice(&len.to_le_bytes());z.extend_from_slice(&(!len).to_le_bytes());z.extend_from_slice(b);}
        let(mut a,mut b)=(1u32,0u32);for &v in &raw{a=(a+v as u32)%65521;b=(b+a)%65521;}z.extend_from_slice(&((b<<16)|a).to_be_bytes());
        fn chunk(out:&mut alloc::vec::Vec<u8>,name:&[u8;4],data:&[u8]){out.extend_from_slice(&(data.len()as u32).to_be_bytes());let start=out.len();out.extend_from_slice(name);out.extend_from_slice(data);let crc=crate::office::crc(&out[start..]);out.extend_from_slice(&crc.to_be_bytes());}
        let mut out=b"\x89PNG\r\n\x1a\n".to_vec();let mut h=alloc::vec::Vec::new();h.extend_from_slice(&(self.w as u32).to_be_bytes());h.extend_from_slice(&(self.h as u32).to_be_bytes());h.extend_from_slice(&[8,2,0,0,0]);chunk(&mut out,b"IHDR",&h);chunk(&mut out,b"IDAT",&z);chunk(&mut out,b"IEND",&[]);
        if out.len()<=crate::hi5fs::MAX_FILE{Some(out)}else{None}
    }
    fn half(&self)->Self{self.map((self.w/2).max(1),(self.h/2).max(1),|x,y|(x*2,y*2))}
    fn adjust(&mut self,delta:i16){for v in &mut self.rgb{*v=(*v as i16+delta).clamp(0,255)as u8;}}
    fn grey(&mut self){for p in self.rgb.chunks_exact_mut(3){let v=((p[0]as u32*77+p[1]as u32*150+p[2]as u32*29)/256)as u8;p.fill(v);}}
    fn bmp(&self)->alloc::vec::Vec<u8>{native_bmp(self.w,self.h,|x,y|self.pixel(x,y))}
    fn draw(&self,c:&Canvas,a:Rect,zoom:usize){if a.w==0||a.h==0{return;}let w=(self.w*zoom/100).max(1);let h=(self.h*zoom/100).max(1);
        let(w,h)=if w>a.w||h>a.h{let w=w.min(a.w).min(a.h.saturating_mul(w)/h).max(1);(w,(w*self.h/self.w).max(1).min(a.h))}else{(w,h)};
        for y in 0..h{for x in 0..w{c.pixel(a.x+x,a.y+y,self.pixel(x*self.w/w,y*self.h/h));}}
    }
}
include!("media_core.rs");
const PAINT_COLORS:[Color;6]=[[255,255,255],[22,42,58],[42,107,190],[215,62,69],[31,147,94],[237,172,49]];
struct NativeState{input:alloc::string::String,msg:alloc::string::String,data:alloc::vec::Vec<u8>,file:Option<u32>,dirty:bool,choice:usize,deadline:u64,image:Option<Hi5Image>,zoom:usize,frames:alloc::vec::Vec<alloc::vec::Vec<u8>>,video:alloc::vec::Vec<Hi5Image>,frame:usize,crop_start:Option<(usize,usize)>,crop_mode:bool,resize_mode:bool,undo_image:Option<Hi5Image>}
impl NativeState{fn new()->Self{Self{input:alloc::string::String::new(),msg:alloc::string::String::new(),data:alloc::vec::Vec::new(),file:None,dirty:false,choice:1,deadline:0,image:None,zoom:100,frames:alloc::vec::Vec::new(),video:alloc::vec::Vec::new(),frame:0,crop_start:None,crop_mode:false,resize_mode:false,undo_image:None}}}
fn native_calc(expr:&str)->Option<f64>{
    let e=expr.trim();let(i,op)=e.char_indices().skip(1).find(|(_,c)|matches!(c,'+'|'-'|'*'|'/'))?;
    let a=e[..i].trim().parse::<f64>().ok()?;let b=e[i+1..].trim().parse::<f64>().ok()?;
    let v=match op{'+' => a+b,'-'=>a-b,'*'=>a*b,'/' if b!=0.0=>a/b,_=>return None};
    if a.is_finite()&&b.is_finite()&&v.is_finite(){Some(v)}else{None}
}
fn native_bmp(w:usize,h:usize,mut pixel:impl FnMut(usize,usize)->Color)->alloc::vec::Vec<u8>{
    let stride=(w*3+3)&!3;let size=54+stride*h;
    if w==0||h==0||size>crate::hi5fs::MAX_FILE{return alloc::vec::Vec::new();}
    let mut b=alloc::vec![0u8;size];b[..2].copy_from_slice(b"BM");b[2..6].copy_from_slice(&(size as u32).to_le_bytes());b[10..14].copy_from_slice(&54u32.to_le_bytes());b[14..18].copy_from_slice(&40u32.to_le_bytes());b[18..22].copy_from_slice(&(w as u32).to_le_bytes());b[22..26].copy_from_slice(&(h as i32).to_le_bytes());b[26..28].copy_from_slice(&1u16.to_le_bytes());b[28..30].copy_from_slice(&24u16.to_le_bytes());b[34..38].copy_from_slice(&((stride*h)as u32).to_le_bytes());
    for y in 0..h{for x in 0..w{let c=pixel(x,y);let j=54+(h-1-y)*stride+x*3;b[j..j+3].copy_from_slice(&[c[2],c[1],c[0]]);}}b
}
fn native_test()->bool{
    let png=Hi5Image::decode(include_bytes!("../target/hi5-image/fixture.png"));let jpg=Hi5Image::decode(include_bytes!("../target/hi5-image/fixture.jpg"));
    if !png.as_ref().is_some_and(|p|p.w==16&&p.h==12&&p.pixel(0,0)==[201,47,93])||!jpg.is_some_and(|p|p.w==16&&p.h==12&&p.pixel(0,0).iter().zip([201u8,47,93]).all(|(a,b)|a.abs_diff(b)<=4)){return false;}
    let photo=png.unwrap();let Some(encoded_png)=photo.png()else{return false;};if !Hi5Image::decode(&encoded_png).is_some_and(|p|p.rgb==photo.rgb&&p.w==photo.w&&p.h==photo.h){return false;}if !Hi5Image::decode(include_bytes!("../target/hi5-image/fixture-large.png")).is_some_and(|p|p.w==640&&p.h==480&&p.pixel(639,479)==[201,47,93])||!Hi5Image::decode(include_bytes!("../target/hi5-image/fixture-large.jpg")).is_some_and(|p|p.w==640&&p.h==480&&p.pixel(639,479).iter().zip([201u8,47,93]).all(|(a,b)|a.abs_diff(b)<=4)){return false;}let bmp=photo.bmp();let mut w=crate::office::Word::new();w.insert(b'X');if !w.set_image(bmp.clone()){return false;}
    let encoded=w.encode();if !crate::office::Word::decode(&encoded).is_some_and(|v|v.image==bmp&&v.at(0).0==b'X'&&v.docx().is_some_and(|z|z.windows(bmp.len()).any(|p|p==bmp.as_slice()))){return false;}w.undo();if !w.image.is_empty(){return false;}
    media_test()&&native_calc("12.5*2")==Some(25.0)&&native_calc("9/0").is_none()&&native_calc("-3+2")==Some(-1.0)&&native_calc("abc").is_none()&&
    crate::webpage::Bitmap::parse(&native_bmp(12,8,|_,_|[12,34,56])).is_some_and(|b|b.w==12&&b.h==8)&&
    Hi5Image::decode(&native_bmp(12,8,|_,_|[12,34,56])).is_some_and(|p|{let r=p.rotate();let h=r.half();h.w==4&&h.h==6&&h.pixel(0,0)==[12,34,56]})&&NATIVE_NAMES.iter().enumerate().all(|(i,n)|!NATIVE_NAMES[..i].contains(n)&&App::Native(i as u8).title()==*n)
}
impl Ui{
    fn catalogue(&self)->alloc::vec::Vec<App>{
        let mut v=alloc::vec::Vec::new();let q=&self.search[..self.search_len];
        for(i,a)in LAUNCH.iter().enumerate(){if app_label_matches(LABELS[i],q){v.push(*a);}}
        for (a,name) in [(App::Office,"Hi5Office"),(App::Slides,"Hi5Slides"),(App::Pdf,"Hi5PDF"),(App::TaskManager,"Task Manager")]{
            if app_label_matches(name,q){v.push(a);}
        }
        for(i,name)in NATIVE_NAMES.iter().enumerate(){if app_label_matches(name,q){v.push(App::Native(i as u8));}}
        if q.is_empty(){match self.menu_category{2=>v.retain(|a|matches!(a,App::Native(0|1|2|4|9|10))),3=>v.retain(|a|matches!(a,App::Word|App::Sheet|App::Office|App::Slides|App::Pdf|App::Notepad|App::Native(3|5|6|7|8|15))),4=>v.retain(|a|matches!(a,App::Files|App::System|App::Network|App::Terminal|App::Store|App::TaskManager|App::Native(11|12|13|14))),_=>{}}if self.menu_category!=0{v.sort_by(|a,b|a.title().cmp(b.title()));}}else{v.sort_by(|a,b|a.title().cmp(b.title()));}v
    }
    fn native_icon(&self,i:usize,x:usize,y:usize,bg:Color){
        let c=&self.c;let x=x+6;let y=y+6;
        match i{
            0=>{c.rect(x,y+2,22,20,WHITE);c.rect(x+2,y+4,18,16,bg);c.round(x+13,y+6,5,5,2,WHITE);for j in 0..9{c.rect(x+2+j,y+18-j,2,j+2,WHITE);}},
            1=>{for j in 0..13{c.rect(x+4+j,y+17-j,4,4,WHITE);}c.round(x+1,y+15,8,7,3,[255,205,100]);},
            2=>{for (xx,yy) in [(0,0),(16,0),(0,16),(16,16)]{c.rect(x+xx,y+yy,6,2,WHITE);c.rect(x+xx,y+yy,2,6,WHITE);}c.round(x+7,y+7,8,8,4,WHITE);},
            3=>{c.round(x+3,y,16,23,3,WHITE);c.rect(x+5,y+2,12,5,bg);for j in 0..6{c.rect(x+5+j%3*4,y+10+j/3*5,3,3,bg);}},
            4=>{c.round(x,y,22,22,5,WHITE);for j in 0..8{c.rect(x+8+j,y+4+j,1,15-2*j,bg);}},
            5=>{c.rect(x,y+3,22,16,WHITE);for j in 0..11{c.rect(x+j,y+4+j/2,1,2,bg);c.rect(x+21-j,y+4+j/2,1,2,bg);}},
            6=>{c.round(x,y+2,22,20,3,WHITE);c.rect(x+4,y,2,5,WHITE);c.rect(x+15,y,2,5,WHITE);for j in 0..6{c.rect(x+4+j%3*5,y+9+j/3*5,3,3,bg);}},
            7=>{c.round(x+6,y,10,10,5,WHITE);c.round(x+2,y+12,18,10,5,WHITE);},
            8=>{c.round(x,y,22,22,11,WHITE);c.round(x+2,y+2,18,18,9,bg);c.rect(x+10,y+4,2,8,WHITE);c.rect(x+10,y+10,7,2,WHITE);},
            9=>{c.round(x+7,y,8,15,4,WHITE);c.rect(x+3,y+8,2,9,WHITE);c.rect(x+17,y+8,2,9,WHITE);c.rect(x+5,y+16,12,2,WHITE);c.rect(x+10,y+18,2,4,WHITE);},
            10=>{c.round(x,y+4,22,16,3,WHITE);c.rect(x+4,y+1,8,5,WHITE);c.round(x+6,y+6,10,10,5,bg);c.round(x+9,y+9,4,4,2,WHITE);},
            11=>{c.rect(x+1,y+2,20,20,WHITE);for j in 0..6{c.rect(x+9+j%2*3,y+3+j*2,2,2,bg);}c.rect(x+9,y+16,5,3,bg);},
            12=>{c.round(x,y+2,22,19,4,WHITE);c.rect(x+3,y+5,16,9,bg);c.round(x+15,y+16,3,3,1,bg);},
            13=>{for j in 0..18{let w=20usize.saturating_sub(j/2);c.rect(x+(22-w)/2,y+j,w,1,WHITE);}c.rect(x+9,y+9,2,7,bg);c.rect(x+9,y+12,7,2,bg);},
            14=>{c.rect(x+4,y,14,7,WHITE);c.round(x,y+6,22,12,3,WHITE);c.rect(x+4,y+12,14,10,bg);c.rect(x+6,y+14,10,7,WHITE);},
            _=>{c.rect(x+2,y,18,22,WHITE);for j in 0..4{c.rect(x+5,y+5+j*4,12-j*2,1,bg);}}
        }
    }
    fn native_buttons(i:usize)->&'static [&'static str]{match i{
        0=>&["Open","Rotate","Crop","Resize","Light+","Light-","Grey","Zoom+","Zoom-","Save BMP","Save PNG","Select crop","Size W x H","Contrast+","Undo"],1=>&["Colour","Clear","Save BMP"],2=>&["Capture","Save BMP","Clear","Record","Save AVI"],3=>&["Calculate","Clear"],
        4=>&["Open","Play","Stop","Tone","Devices"],5|6|7|14|15=>&["Save local","Load local","New"],
        8=>&["Start timer","Stop timer","Refresh"],9|10=>&["Devices","USB hosts"],11=>&["Inspect","7-Zip","Explorer"],
        12=>&["Copy file","Explorer"],13=>&["Check files","Lock","Refresh"],_=>&[]}}
    fn native_button(&self,i:usize,j:usize)->Rect{let r=self.win;let n=Self::native_buttons(i).len().max(1);let cols=if i==0{5}else{n};let w=(r.w.saturating_sub(44)/cols).min(145);Rect{x:r.x+22+(j%cols)*w,y:r.y+88+(j/cols)*34,w:w.saturating_sub(5),h:32}}
    fn native_canvas(&self)->Rect{let r=self.win;Rect{x:r.x+22,y:r.y+135,w:r.w.saturating_sub(44),h:r.h.saturating_sub(180)}}
    fn native_draw(&self,i:usize,q:Palette){
        let c=&self.c;let r=self.win;let x=r.x+22;let right=r.x+r.w-22;let y=r.y+58;let state=&self.native[i];let mut area=self.native_canvas();if i==0{area.y+=68;area.h=area.h.saturating_sub(68);}
        c.text_limit(x,y,NATIVE_DESC[i],q.ink,true,right);
        for(j,label)in Self::native_buttons(i).iter().enumerate(){self.button(self.native_button(i,j),label,if j==0{BLUE}else{q.sub},if j==0{WHITE}else{q.ink});}
        c.round(area.x,area.y,area.w,area.h,7,q.sub);
        match i{
            0=>{
                if let Some(b)=&state.image{let a=Rect{x:area.x+8,y:area.y+8,w:area.w.saturating_sub(90),h:area.h.saturating_sub(40)};b.draw_view(c,a,state.zoom);
                    b.draw(c,Rect{x:area.x+area.w.saturating_sub(74),y:area.y+8,w:66,h:48},20);
                    c.text_limit(x+10,area.y+area.h.saturating_sub(32),&alloc::format!("{}x{} | {}% fit | {}",b.w,b.h,state.zoom,state.input),q.ink,false,right-5);
                }else{c.text_limit(x+10,area.y+8,"Type BMP, PNG or JPEG filename in Documents; Enter.",q.ink,false,right-5);c.text_limit(x+10,area.y+36,&state.input,q.ink,false,right-5);}
            },
            2=>{
                if let Some(b)=crate::webpage::Bitmap::parse(&state.data){b.draw(c,area.x+8,area.y+8,area.w.saturating_sub(16),area.h.saturating_sub(52));}
                else{c.text_limit(x+10,area.y+8,"Capture a still, or record four frames into silent AVI.",q.ink,false,right-5);}
                c.text_limit(x+10,area.y+area.h.saturating_sub(29),&alloc::format!("Recording frames: {} / 4",state.frames.len()),q.ink,false,right-5);
            },
            1=>{
                let z=(area.w.saturating_sub(16)/64).min(area.h.saturating_sub(16)/40).max(1);
                for yy in 0..40{for xx in 0..64{let n=state.data.get(yy*64+xx).copied().unwrap_or(0)as usize;c.rect(area.x+8+xx*z,area.y+8+yy*z,z,z,PAINT_COLORS[n.min(5)]);}}
                c.rect(right-24,area.y+8,15,15,PAINT_COLORS[state.choice%6]);
            },
            8=>{
                if let Some(t)=crate::security::now(){let date=date_text(t);c.text_limit(x+10,area.y+12,core::str::from_utf8(&date).unwrap_or(""),q.ink,true,right);c.text_limit(x+10,area.y+50,&alloc::format!("{:02}:{:02}:{:02} UTC",t/3600%24,t/60%60,t%60),q.ink,true,right);}
                else{c.text_limit(x+10,area.y+12,"UTC clock unavailable",q.ink,true,right);}
                let left=state.deadline.saturating_sub(crate::platform::ticks());c.text_limit(x+10,area.y+95,&alloc::format!("Timer: {} s   |   Type seconds: {}",(left+99)/100,state.input),q.ink,false,right-5);
            },
            4=>{if let Some(p)=state.video.get(state.frame){p.draw(c,Rect{x:area.x+8,y:area.y+8,w:area.w.saturating_sub(16),h:area.h.saturating_sub(60)},200);c.text_limit(x+10,area.y+area.h.saturating_sub(52),&alloc::format!("Frame {} / {} | Silent 1 FPS",state.frame+1,state.video.len()),q.ink,false,right-5);}
                else{c.text_limit(x+10,area.y+8,"Open a local AVI or PCM WAV; WAV inspection only.",q.ink,false,right-5);}
                c.text_limit(x+10,area.y+area.h.saturating_sub(28),&state.input,q.ink,false,right-5);},
            9|10=>{c.text_limit(x+10,area.y+12,if i==9{"Audio input driver not implemented"}else{"Camera capture driver not implemented"},q.ink,true,right);c.text_limit(x+10,area.y+52,"No device stream has been opened.",q.muted,false,right);},
            13=>{
                c.text_limit(x+10,area.y+10,crate::security::status_text(),q.ink,false,right);
                c.text_limit(x+10,area.y+38,if crate::security::now().is_some(){"System clock available"}else{"System clock unavailable"},q.ink,false,right);
                c.text_limit(x+10,area.y+66,if self.auth.account.is_some(){"Local account configured"}else{"No local account configured"},q.ink,false,right);
                c.text_limit(x+10,area.y+94,"Antivirus, firewall and encryption not implemented.",q.muted,false,right);
            },
            _=>{
                let hint=match i{3=>"Example: 12.5*2; Enter to calculate",4=>"Type a media filename; no playback engine yet",5=>"Type a draft; local storage only, no sending",6=>"Type dated appointments, one per line",7=>"Type contact name and details, one per line",11=>"Type an archive filename to inspect, or open 7-Zip tools",12=>"Type a Documents filename; creates a separate copy",14=>"Type a print draft; physical printing not available",_=>"Type notes or a list; Ctrl+S saves locally"};
                c.text_limit(x+10,area.y+8,hint,q.muted,false,right-5);
                let maxchars=(area.w.saturating_sub(24)/12).max(1);let maxrows=area.h.saturating_sub(42)/24;
                let rows=crate::office_pages::wrap(&state.input,maxchars);
                for(j,t)in rows.iter().skip(rows.len().saturating_sub(maxrows)).take(maxrows).enumerate(){c.text_limit(x+10,area.y+36+j*24,t,q.ink,false,right-5);}
            }
        }
        let status=if state.msg.is_empty(){"Ready"}else{state.msg.as_str()};c.text_limit(x,r.y+r.h-31,status,q.ink,false,right);
    }
    fn native_read(&mut self,path:&str)->Result<(u32,alloc::vec::Vec<u8>),&'static str>{
        if self.hi5fs.is_none(){self.fs_mount(false);}
        let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;let id=fs.resolve(crate::hi5fs::DOCUMENTS,path).ok_or("File not found")?;
        let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;Ok((id,fs.read(&mut disk,id)?))
    }
    fn native_save(&mut self,name:&str,data:&[u8],existing:Option<u32>)->Result<u32,&'static str>{
        if self.hi5fs.is_none(){self.fs_mount(false);}
        let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;let now=crate::security::now().unwrap_or(0);
        if let Some(id)=existing{if fs.child(crate::hi5fs::DOCUMENTS,name)!=Some(id){return Err("File moved; reload before saving");}fs.write(&mut disk,id,data,now)?;Ok(id)}
        else{fs.create(&mut disk,crate::hi5fs::DOCUMENTS,name,data,now)}
    }
    fn native_new_file(&mut self,prefix:&str,suffix:&str,data:&[u8])->Result<alloc::string::String,&'static str>{
        if self.hi5fs.is_none(){self.fs_mount(false);}
        let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
        for i in 1..=99{let name=alloc::format!("{}{}{}",prefix,i,suffix);if fs.child(crate::hi5fs::DOCUMENTS,&name).is_none(){fs.create(&mut disk,crate::hi5fs::DOCUMENTS,&name,data,crate::security::now().unwrap_or(0))?;return Ok(name);}}
        Err("No free filename")
    }
    fn capture_video_frame(&self)->alloc::vec::Vec<u8>{
        let(w,h)=(self.c.fb.width,self.c.fb.height);let mut data=alloc::vec![0;VIDEO_BYTES];
        for y in 0..VIDEO_H{for x in 0..VIDEO_W{let p=self.c.sample_pixel(x*w/VIDEO_W,y*h/VIDEO_H);let i=((VIDEO_H-1-y)*VIDEO_W+x)*3;data[i..i+3].copy_from_slice(&[p[2],p[1],p[0]]);}}data
    }
    fn media_tick(&mut self,t:u64){
        if self.native[2].deadline!=0&&t>=self.native[2].deadline{if self.auth.stage==0{let frame=self.capture_video_frame();self.native[2].frames.push(frame);}
            if self.native[2].frames.len()>=4||self.auth.stage!=0{self.native[2].deadline=0;self.native[2].msg=alloc::string::String::from("Recording stopped; Save AVI");serial::line("H5K: NATIVE_RECORD_READY");}
            else{self.native[2].deadline=t+100;}if self.app==Some(App::Native(2))&&!self.minimized{self.draw();}}
        if self.native[4].deadline!=0&&t>=self.native[4].deadline{if self.native[4].frame+1<self.native[4].video.len(){self.native[4].frame+=1;self.native[4].deadline=t+100;}else{self.native[4].deadline=0;self.native[4].msg=alloc::string::String::from("Playback complete");serial::line("H5K: NATIVE_AVI_PLAYED");}
            if self.app==Some(App::Native(4))&&!self.minimized{self.draw();}}
        if self.native[9].deadline!=0&&t>=self.native[9].deadline{speaker_off();self.native[9].deadline=0;}
    }
    fn native_action(&mut self,i:usize,j:usize){
        use alloc::string::String;
        let input=self.native[i].input.clone();let msg:String;
        match (i,j){
            (0,0)=>match self.native_read(input.trim()){Ok((_,b))=>{if let Some(p)=Hi5Image::decode(&b){msg=alloc::format!("{} x {} decoded",p.w,p.h);self.native[i].image=Some(p);self.native[i].zoom=100;self.native[i].undo_image=None;self.native[i].crop_mode=false;self.native[i].resize_mode=false;serial::line("H5K: NATIVE_BMP_OPENED");serial::line("H5K: NATIVE_IMAGE_OPENED");if let Some(p)=&self.native[i].image{serial::line(&alloc::format!("H5K: NATIVE_IMAGE_SIZE={}x{}",p.w,p.h));}}else{msg=String::from("Invalid or unsupported image");}},Err(e)=>msg=String::from(e)},
            (0,1..=8)=>{if j<=6{self.native[0].undo_image=self.native[0].image.clone();}self.native[0].crop_mode=false;self.native[0].resize_mode=false;if let Some(p)=self.native[0].image.as_mut(){match j{1=>*p=p.rotate(),2=>*p=p.crop(),3=>*p=p.half(),4=>p.adjust(20),5=>p.adjust(-20),6=>p.grey(),7|8=>{},_=>{}}if j==7{self.native[0].zoom=(self.native[0].zoom+25).min(400);}if j==8{self.native[0].zoom=self.native[0].zoom.saturating_sub(25).max(25);}msg=String::from("Image view updated; Save BMP to keep edits");}else{msg=String::from("Open an image first");}},
            (0,9)=>{if let Some(p)=&self.native[0].image{let b=p.bmp();if b.is_empty(){msg=String::from("Resize image before saving (256 KiB limit)");}else{match self.native_new_file("photo-",".bmp",&b){Ok(n)=>msg=alloc::format!("Saved {}",n),Err(e)=>msg=String::from(e)}}}else{msg=String::from("Open an image first");}},
            (0,10)=>{if let Some(p)=&self.native[0].image{if let Some(b)=p.png(){match self.native_new_file("photo-",".png",&b){Ok(name)=>{msg=alloc::format!("Saved {}",name);serial::line("H5K: NATIVE_PNG_SAVED");},Err(e)=>msg=String::from(e)}}else{msg=String::from("PNG too large for Hi5FS; resize first");}}else{msg=String::from("Open an image first");}},
            (0,11)=>{self.native[0].crop_mode=self.native[0].image.is_some();self.native[0].crop_start=None;self.native[0].resize_mode=false;msg=String::from("Select two opposite corners in the image");},
            (0,12)=>{self.native[0].resize_mode=self.native[0].image.is_some();self.native[0].crop_mode=false;self.native[0].input.clear();msg=String::from("Type widthxheight then Enter (max 1024x1024)");},
            (0,13)=>{self.native[0].undo_image=self.native[0].image.clone();if let Some(p)=self.native[0].image.as_mut(){p.contrast(120);msg=String::from("Contrast increased");}else{msg=String::from("Open an image first");}},
            (0,14)=>{let n=&mut self.native[0];if let Some(previous)=n.undo_image.take(){n.image=Some(previous);n.crop_mode=false;n.resize_mode=false;msg=String::from("Last image edit undone");}else{msg=String::from("No image edit to undo");}},
            (2,2)=>{self.native[i].data.clear();self.native[i].frames.clear();self.native[i].deadline=0;self.native[i].dirty=false;msg=String::from("Cleared");},
            (11,2)|(12,1)=>{self.select(App::Files);self.fs_enter();return;},
            (1,0)=>{self.native[i].choice=(self.native[i].choice+1)%6;msg=alloc::format!("Colour {}",self.native[i].choice+1);},
            (1,1)=>{self.native[i].data.clear();self.native[i].dirty=false;msg=String::from("Canvas cleared");},
            (1,2)=>{let b=native_bmp(256,160,|x,y|PAINT_COLORS[self.native[i].data.get((y/4)*64+x/4).copied().unwrap_or(0).min(5)as usize]);
                match self.native_new_file("painting-",".bmp",&b){Ok(n)=>{msg=alloc::format!("Saved {}",n);self.native[i].dirty=false;serial::line("H5K: NATIVE_BMP_SAVED");},Err(e)=>msg=String::from(e)}},
            (2,0)=>{let w=self.c.fb.width;let h=self.c.fb.height;self.cursor_hide();
                if let Some(p)=self.c.capture(crate::compositor::Area{x:0,y:0,w,h}){let ww=w.min(320);let hh=(h*ww/w).max(1).min(250);let format=self.c.fb.format;let b=native_bmp(ww,hh,|x,y|{let b=p.row(y*p.h/hh)[x*p.w/ww].to_le_bytes();if format==0{[b[0],b[1],b[2]]}else{[b[2],b[1],b[0]]}});self.native[i].data=b;self.native[i].dirty=true;msg=String::from("Desktop still captured (scaled, includes this window)");serial::line("H5K: NATIVE_CAPTURE_READY");}else{msg=String::from("Framebuffer capture unavailable");}},
            (2,1)=>{let b=self.native[i].data.clone();if b.is_empty(){msg=String::from("Capture first");}else{match self.native_new_file("capture-",".bmp",&b){Ok(n)=>{msg=alloc::format!("Saved {}",n);self.native[i].dirty=false;serial::line("H5K: NATIVE_BMP_SAVED");},Err(e)=>msg=String::from(e)}}},
            (2,3)=>{if self.native[2].deadline!=0{msg=String::from("Recording already running");}else{self.native[2].frames.clear();self.native[2].deadline=crate::platform::ticks()+1;self.native[2].dirty=true;msg=String::from("Recording four desktop frames; no audio");}},
            (2,4)=>{if self.native[2].deadline!=0{msg=String::from("Recording still running");}else if let Some(b)=encode_avi(&self.native[2].frames){match self.native_new_file("recording-",".avi",&b){Ok(name)=>{msg=alloc::format!("Saved {}",name);self.native[2].dirty=false;serial::line("H5K: NATIVE_AVI_SAVED");},Err(e)=>msg=String::from(e)}}else{msg=String::from("Record first");}},
            (3,0)=>match native_calc(&input){Some(v)=>{msg=alloc::format!("Result: {}",v);serial::line(&alloc::format!("H5K: NATIVE_CALC={}",v));},None=>msg=String::from("Invalid expression or division by zero")},
            (3,1)=>{self.native[i].input.clear();msg=String::from("Cleared");},
            (4,0)=>{self.native[4].deadline=0;self.native[4].video.clear();match self.native_read(input.trim()){Ok((_,b))=>{if let Some(v)=decode_avi(&b){self.native[4].video=v;self.native[4].frame=0;msg=String::from("Hi5 AVI opened; click Play");serial::line("H5K: NATIVE_AVI_OPENED");}else if let Some((ch,rate,bits,samples,peak))=wav_info(&b){msg=alloc::format!("PCM WAV: {}ch {}Hz {}bit {} samples peak {}",ch,rate,bits,samples,peak);serial::line("H5K: NATIVE_WAV_DECODED");}else{msg=String::from("Unsupported media; Hi5 AVI and PCM WAV inspection only");}},Err(e)=>msg=String::from(e)}},
            (4,1)=>{if self.native[4].video.is_empty(){msg=String::from("Open a Hi5 AVI first");}else{self.native[4].frame=0;self.native[4].deadline=crate::platform::ticks()+100;msg=String::from("Playing silent AVI");}},
            (4,2)=>{self.native[4].deadline=0;self.native[4].frame=0;msg=String::from("Stopped");},
            (4,3)=>{speaker_on();self.native[9].deadline=crate::platform::ticks()+30;msg=String::from("440 Hz legacy PC speaker test; audio not verified");},
            (4,4)=>msg=alloc::format!("PCI multimedia controllers: {} (drivers pending)",media_pci_count()),
            (11,0)=>match self.native_read(input.trim()){Ok((_,b))=>{let kind=if b.starts_with(b"PK\x03\x04"){"ZIP container"}else if b.starts_with(b"7z\xbc\xaf\x27\x1c"){"7z container"}else if b.starts_with(b"RIFF"){"RIFF container"}else if b.starts_with(b"ID3"){"MP3 tag"}else if b.get(4..8)==Some(b"ftyp"){"ISO media container"}else{"Unrecognised header"};msg=alloc::format!("{} | {} bytes (header only)",kind,b.len());},Err(e)=>msg=String::from(e)},
            (5|6|7|14|15,0)=>{let name=NATIVE_FILES[i];match self.native_save(name,input.as_bytes(),self.native[i].file){Ok(id)=>{self.native[i].file=Some(id);self.native[i].dirty=false;msg=alloc::format!("Saved {}",name);serial::line(&alloc::format!("H5K: NATIVE_LOCAL_SAVED={}",NATIVE_NAMES[i]));},Err(e)=>msg=String::from(e)}},
            (5|6|7|14|15,1)=>{if self.native[i].dirty{msg=String::from("Save or clear current draft first");}else{match self.native_read(NATIVE_FILES[i]){Ok((id,b))=>{if b.len()<=4096{if let Ok(t)=String::from_utf8(b){self.native[i].input=t;self.native[i].file=Some(id);msg=String::from("Loaded local file");serial::line(&alloc::format!("H5K: NATIVE_LOCAL_LOADED={}",NATIVE_NAMES[i]));}else{msg=String::from("Not a UTF-8 text file");}}else{msg=String::from("Text exceeds 4096 bytes");}},Err(e)=>msg=String::from(e)}}},
            (5|6|7|14|15,2)=>{if self.native[i].dirty{msg=String::from("Save first; Ctrl+Backspace discards draft");}else{self.native[i].input.clear();msg=String::from("Blank draft");}},
            (8,0)=>{match input.trim().parse::<u64>(){Ok(v) if (1..=86400).contains(&v)=>{self.native[i].deadline=crate::platform::ticks().saturating_add(v*100);msg=String::from("Countdown running");},_=>msg=String::from("Enter 1 to 86400 seconds")}},
            (8,1)=>{self.native[i].deadline=0;msg=String::from("Timer stopped");},
            (9,0)|(10,0)=>msg=alloc::format!("PCI multimedia controllers: {} (not device enumeration)",media_pci_count()),
            (9,1)|(10,1)=>msg=alloc::format!("USB host controllers: {} (device drivers pending)",crate::usb_inventory::scan().len()),
            (11,1)=>{self.select(App::Store);return;},
            (12,0)=>match self.native_read(input.trim()){Ok((_,b))=>{let suffix=input.rsplit_once('.').map_or("bak",|(_,ext)|if !ext.is_empty()&&ext.len()<=8&&ext.bytes().all(|c|c.is_ascii_alphanumeric()){ext}else{"bak"});let suffix=alloc::format!(".{}",suffix);match self.native_new_file("backup-",&suffix,&b){Ok(n)=>{msg=alloc::format!("Copied to {} (same disk)",n);serial::line("H5K: NATIVE_BACKUP_COPIED");},Err(e)=>msg=String::from(e)}},Err(e)=>msg=String::from(e)},
            (13,0)=>{if self.hi5fs.is_none(){self.fs_mount(false);}msg=String::from(match (self.hi5fs.as_ref(),self.store.hi5disk()){(Some(fs),Some(mut d))=>match fs.check(&mut d){Ok(())=>"Hi5FS integrity check passed",Err(e)=>e},_=>"Data volume unavailable"});},
            (13,1)=>{if self.auth.account.is_some(){self.lock_account();return;}msg=String::from("Configure a local account in Settings");},
            _=>msg=String::from("Refreshed")
        }
        self.native[i].msg=msg;self.draw();
    }
    fn native_click(&mut self,i:usize,x:usize,y:usize){for j in 0..Self::native_buttons(i).len(){if self.native_button(i,j).hit(x,y){self.native_action(i,j);return;}}
        if i==0&&self.native[0].crop_mode{let mut a=self.native_canvas();a.y+=68;a.h=a.h.saturating_sub(68);let a=Rect{x:a.x+8,y:a.y+8,w:a.w.saturating_sub(90),h:a.h.saturating_sub(40)};
            let n=&mut self.native[0];if let Some(p)=&n.image{if let Some((xx,yy))=p.view_point(a,n.zoom,x,y){if let Some((sx,sy))=n.crop_start.take(){let x=sx.min(xx);let y=sy.min(yy);let w=sx.abs_diff(xx)+1;let h=sy.abs_diff(yy)+1;if let Some(new)=p.crop_box(x,y,w,h){n.undo_image=n.image.take();n.image=Some(new);n.crop_mode=false;n.zoom=100;n.msg=alloc::string::String::from("Selected crop applied");}}else{n.crop_start=Some((xx,yy));n.msg=alloc::string::String::from("First corner set; select opposite corner");}self.draw();}}return;}
        if i==1{let a=self.native_canvas();let z=(a.w.saturating_sub(16)/64).min(a.h.saturating_sub(16)/40).max(1);if x>=a.x+8&&y>=a.y+8&&x<a.x+8+64*z&&y<a.y+8+40*z{let xx=(x-a.x-8)/z;let yy=(y-a.y-8)/z;let n=&mut self.native[i];n.data.resize(64*40,0);n.data[yy*64+xx]=n.choice as u8;n.dirty=true;self.draw();}}
    }
    fn native_key(&mut self,i:usize,key:u8){
        let editable=matches!(i,0|3|4|5|6|7|8|11|12|14|15);let local=!NATIVE_FILES[i].is_empty();
        if self.ctrl{match key{0x1f if local=>self.native_action(i,0),0x18 if local=>self.native_action(i,1),0x0e if local=>{self.native[i].input.clear();self.native[i].dirty=false;self.native[i].msg=alloc::string::String::from("Draft discarded");self.draw();},0x18 if i==0=>{let n=&mut self.native[0];n.input.clear();n.crop_mode=false;n.resize_mode=false;n.msg=alloc::string::String::from("Type image filename then Enter");self.draw();},0x1f if i==0=>self.native_action(i,10),0x2c if i==0=>self.native_action(i,14),0x1f if i==1=>self.native_action(i,2),0x1f if i==2=>self.native_action(i,1),0x13 if i==2=>self.native_action(i,3),0x12 if i==2=>self.native_action(i,4),0x19 if i==4=>self.native_action(i,1),_=>{}}return;}
        if key==0x1c&&i==0&&self.native[0].resize_mode{let n=&mut self.native[0];let size=n.input.trim().split_once('x').and_then(|(w,h)|Some((w.trim().parse::<usize>().ok()?,h.trim().parse::<usize>().ok()?)));if let Some((w,h))=size{if let Some(new)=n.image.as_ref().and_then(|p|p.resized(w,h)){n.undo_image=n.image.take();n.image=Some(new);n.zoom=100;n.resize_mode=false;n.msg=alloc::string::String::from("Image resized");}else{n.msg=alloc::string::String::from("Invalid size; use 1 to 1024");}}else{n.msg=alloc::string::String::from("Enter widthxheight");}self.draw();return;}
        if key==0x1c&&!local{self.native_action(i,0);return;}
        if !editable{return;}
        let n=&mut self.native[i];if key==0x0e{n.input.pop();}else if key==0x1c&&local&&n.input.len()<4096{n.input.push('\n');}else if let Some(b)=ascii(key,self.term.shift){if n.input.len()<4096{n.input.push(b as char);}}else{return;}
        if local{n.dirty=true;}self.draw();
    }
}

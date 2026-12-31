//! Bounded native document/layout model. No arbitrary script evaluation or network side effects.
use crate::ui::{Canvas,Color};
use crate::http::{Link,EMPTY_LINK};
use crate::hi5webcore::{self as coreweb,Form};
const MAX:usize=4096;
// Page-local deduplicated URL table; zero is the no-link sentinel.
const PAGE_LINK_CAP:usize=1024;
const PAGE_URL_BYTES:usize=512*1024;
const BASE_IMAGES:usize=4;
const IMAGE_LIMIT:usize=128;
const EXTRA_IMAGES:usize=IMAGE_LIMIT-BASE_IMAGES;
fn image_cap()->usize{let h=crate::heap::capacity();if h>=768*1024*1024{IMAGE_LIMIT}else if h>=512*1024*1024{64}else if h>=128*1024*1024{32}else if h>=64*1024*1024{16}else{BASE_IMAGES}}
struct ExtraPhoto{w:usize,h:usize,bytes:alloc::vec::Vec<u8>}
type ExtraSlots=[Option<alloc::rc::Rc<ExtraPhoto>>;EXTRA_IMAGES];
const fn empty_extras()->ExtraSlots{[const {None};EXTRA_IMAGES]}
static mut EXTRA_PHOTOS:ExtraSlots=empty_extras();
static mut TAB_EXTRA_PHOTOS:[ExtraSlots;4]=[const {empty_extras()};4];
static mut IMAGE_SCRATCH:[u8;PIX_CAP]=[0;PIX_CAP];
struct PhotoView<'a>{w:usize,h:usize,bytes:&'a[u8]}
const CSS_LIMIT:usize=32;
fn css_link_cap()->usize{if crate::heap::capacity()>=128*1024*1024{CSS_LIMIT}else{8}}
fn rule_cap()->usize{let h=crate::heap::capacity();if h>=768*1024*1024{32768}else if h>=512*1024*1024{16384}else if h>=128*1024*1024{8192}else{RULE_CAP}}
const PIX_W:usize=480;const PIX_H:usize=270;const PIX_CAP:usize=PIX_W*PIX_H*3;
#[derive(Clone,Copy)]struct Photo{w:usize,h:usize,bytes:[u8;PIX_CAP]}
const NO_PHOTO:Photo=Photo{w:0,h:0,bytes:[0;PIX_CAP]};
static mut PHOTOS:[Photo;BASE_IMAGES]=[NO_PHOTO;BASE_IMAGES];
#[link(name="hi5image",kind="static")]extern "C"{fn hi5_image_decode(data:*const u8,len:usize,out:*mut u8,cap:usize,w:*mut u32,h:*mut u32)->i32;}
#[derive(Clone,Copy)]struct Rule{selector:[u8;256],len:usize,style:Block,spec:u16,important:bool,order:u32,deferred:u32}
const EMPTY_RULE:Rule=Rule{selector:[0;256],len:0,style:EMPTY,spec:0,important:false,order:0,deferred:0};
const RULE_CAP:usize=3072;
static mut RULES:[Rule;RULE_CAP]=[EMPTY_RULE;RULE_CAP];
const TEXT:usize=192;
// Store up to two enclosing horizontal groups, then the innermost group.
// The page cache owns this geometry; it does not rely on another tab's DOM.
#[derive(Clone,Copy)]struct LayoutGroup{id:u16,item:u16,cols:u8,tracks:[u16;4],gap:u8,justify:u8,max_w:u16,center:bool,align:u8,off:u16,wrap:bool,basis_px:u16,basis_pct:u8,grow:u8,colspan:u8}
const NO_GROUP:LayoutGroup=LayoutGroup{id:0,item:0,cols:0,tracks:[0;4],gap:0,justify:0,max_w:0,center:false,align:0,off:0,wrap:false,basis_px:0,basis_pct:0,grow:0,colspan:0};
const GROUP_DEPTH:usize=5;
#[derive(Clone,Copy)]struct Block{buf:[u8;TEXT],len:usize,kind:u8,color:Option<Color>,bg:Option<Color>,id:[u8;32],id_len:usize,link:u16,image:u8,align:u8,padding:u8,margin:u8,hidden:bool,display:Option<bool>,align_set:bool,layout:u8,columns:u8,tracks:[u16;4],gap:u8,group:u16,item:u16,group_cols:u8,group_tracks:[u16;4],group_gap:u8,outer:[LayoutGroup;GROUP_DEPTH-1],outer_len:u8,flow:u16,node:u16,width_px:u16,width_pct:u8,max_px:u16,max_pct:u8,min_h:u16,auto_margin:bool,list_none:bool,abs_pos:bool,fixed_pos:bool,clip_hidden:bool,button:bool,declared:u32,flex_column:bool,inline_display:bool,underline:Option<bool>,font_px:u8,font_bold:Option<bool>,line_h_pct:u16,line_h_px:u16,indent_hidden:bool,float_pack:bool,vis_hidden:bool,opacity_zero:bool,gone:bool,bg2:Option<Color>,border_color:Option<Color>,border_w:u8,radius:u8,shadow:bool,flex_grow:u8,justify:u8,pack_justify:u8,group_justify:u8,group_max:u16,group_center:bool,neg_offset:bool,video:bool,anc_bg:Option<Color>,pad_v:u8,mar_v:u8,push_right:bool,push_left:bool,align_items:u8,group_align:u8,brk:u16,box_sizing:bool,colspan:u8,pos_x:i16,pos_y:i16,pos_flags:u8,z:i16,rel_pos:bool,aspect_w:u16,aspect_h:u16,min_px:u16,js_hidden:bool,nowrap:bool,font_face:u8,canvas:bool,media:u8,space_before:bool,float_right:bool,anc_w:u16,anc_center:bool,bg_pos_x:i16,bg_pos_y:i16,off_x:u16,cont_w:u16,group_off:u16,ord:i8,basis_px:u16,basis_pct:u8,basis_group:u16,flex_wrap:bool,group_wrap:bool,dir_set:bool,wrap_set:bool,grow_set:bool,basis_set:bool}
const EMPTY:Block=Block{buf:[0;TEXT],len:0,kind:0,color:None,bg:None,id:[0;32],id_len:0,link:0,image:0,align:0,padding:0,margin:0,hidden:false,display:None,align_set:false,layout:0,columns:0,tracks:[0;4],gap:0,group:0,item:0,group_cols:0,group_tracks:[0;4],group_gap:0,outer:[NO_GROUP;GROUP_DEPTH-1],outer_len:0,flow:0,node:0,width_px:0,width_pct:0,max_px:0,max_pct:0,min_h:0,auto_margin:false,list_none:false,abs_pos:false,fixed_pos:false,clip_hidden:false,button:false,declared:0,flex_column:false,inline_display:false,underline:None,font_px:0,font_bold:None,line_h_pct:0,line_h_px:0,indent_hidden:false,float_pack:false,vis_hidden:false,opacity_zero:false,gone:false,bg2:None,border_color:None,border_w:0,radius:0,shadow:false,flex_grow:0,justify:0,pack_justify:0,group_justify:0,group_max:0,group_center:false,neg_offset:false,video:false,anc_bg:None,pad_v:0,mar_v:0,push_right:false,push_left:false,align_items:0,group_align:0,brk:0,box_sizing:false,colspan:0,pos_x:0,pos_y:0,pos_flags:0,z:0,rel_pos:false,aspect_w:0,aspect_h:0,min_px:0,js_hidden:false,nowrap:false,font_face:0,canvas:false,media:0,space_before:false,float_right:false,anc_w:0,anc_center:false,bg_pos_x:0,bg_pos_y:0,off_x:0,cont_w:0,group_off:0,ord:0,basis_px:0,basis_pct:0,basis_group:0,flex_wrap:false,group_wrap:false,dir_set:false,wrap_set:false,grow_set:false,basis_set:false};
#[derive(Clone,Copy)]pub struct Page{viewport:usize,links:[(u32,u16);PAGE_LINK_CAP],link_count:usize,link_bytes:[u8;PAGE_URL_BYTES],link_used:usize,blocks:[Block;MAX],pub count:usize,pub styled:usize,pub css_rules:usize,pub images:usize,pub scripts:usize,pub stylesheets:[Link;CSS_LIMIT],pub stylesheet_count:usize,pub image_urls:[Link;IMAGE_LIMIT],pub image_count:usize,pub loaded_images:usize,pub dom_nodes:usize,pub requires_js:bool,pub empty_document:bool,pub truncated:bool,pub form:Form,pub form_focus:bool,title:[u8;96],title_len:usize,pub diag_dropped_selector:usize,pub diag_dropped_at:usize,pub diag_dropped_decl:usize,pub diag_hidden_dropped:usize,pub diag_first_heading:usize,pub diag_rule_cap_dropped:usize,pub bg_image:u8,pub page_bg:Option<Color>,pub media_urls:[Link;8],pub media_flags:[u8;8],pub media_count:usize,pub canvas_count:usize,pub csp_blocked:usize,pub inset_x:u16,pub inset_top:u16}
pub static mut PAGE:Page=Page::new();
// Host-injected document.cookie value for the next JS bootstrap.
static mut COOKIE_INIT:[u8;4096]=[0;4096];static mut COOKIE_INIT_LEN:usize=0;
pub fn set_cookie_init(v:&[u8]){unsafe{let n=v.len().min(4096);(*core::ptr::addr_of_mut!(COOKIE_INIT))[..n].copy_from_slice(&v[..n]);*core::ptr::addr_of_mut!(COOKIE_INIT_LEN)=n;}}
// Stage 10: CSP policies for the current document. Header policy is
// set by the desktop from the response head before parse and kept
// across the CSS reparse; meta policies are collected during parse.
// All policies must allow a load. Tab cache restore re-sets the
// header policy from the desktop's per-tab copy.
static mut HEADER_POLICY:alloc::vec::Vec<crate::webpolicy::Policy>=alloc::vec::Vec::new();
static mut META_POLICIES:alloc::vec::Vec<crate::webpolicy::Policy>=alloc::vec::Vec::new();
pub fn set_header_policy(value:&[u8]){
    unsafe{let list=&mut *core::ptr::addr_of_mut!(HEADER_POLICY);list.clear();
        if let Some(p)=crate::webpolicy::Policy::parse(value){list.push(p);}}
}
pub fn clear_header_policy(){
    unsafe{(*core::ptr::addr_of_mut!(HEADER_POLICY)).clear();}
}
pub fn add_header_policy(value:&[u8]){
    unsafe{let list=&mut *core::ptr::addr_of_mut!(HEADER_POLICY);
        if list.len()<4{if let Some(p)=crate::webpolicy::Policy::parse(value){
            crate::serial::line("H5K: BROWSER_CSP_HEADER");list.push(p);}}}
}
pub fn header_policy_count()->usize{
    unsafe{(*core::ptr::addr_of!(HEADER_POLICY)).len()}
}
pub fn policies()->alloc::vec::Vec<crate::webpolicy::Policy>{
    unsafe{let mut out=(*core::ptr::addr_of!(HEADER_POLICY)).clone();
        out.extend((*core::ptr::addr_of!(META_POLICIES)).iter().cloned());out}
}
fn policy_allows(dest:crate::webpolicy::Dest,page:&[u8],url:&[u8],nonce:Option<&[u8]>)->bool{
    crate::webpolicy::allows_all(&policies(),dest,page,url,nonce)
}
fn inline_hash(content:&[u8])->alloc::string::String{
    crate::webpolicy::b64_encode(&crate::update_sha::digest(content))
}
/// Resolve a subresource URL applying CSP + mixed-content policy.
/// Returns the (possibly https-upgraded) URL, or None when blocked.
/// data:/blob: URLs are returned as-is only when CSP allows them;
/// the caller decides whether it can consume them.
fn subresource_url(base:&[u8],href:&[u8],dest:crate::webpolicy::Dest,nonce:Option<&[u8]>)->Option<Link>{
    let href=trim(href);
    if href.starts_with(b"data:")||href.starts_with(b"blob:"){
        if !policy_allows(dest,base,href,nonce){crate::serial::line("H5K: BROWSER_CSP_BLOCKED");return None;}
        let mut l=EMPTY_LINK;let n=href.len().min(l.url.len());
        if href.len()>l.url.len(){return None;}
        l.url[..n].copy_from_slice(&href[..n]);l.len=n;return Some(l);
    }
    let l=url_raw(base,href)?;
    let pol=policies();
    match crate::webpolicy::mixed_content(base,&l.url[..l.len],dest,&pol){
        crate::webpolicy::Mixed::Block=>{crate::serial::line("H5K: BROWSER_MIXED_BLOCKED");return None;}
        crate::webpolicy::Mixed::Upgrade=>{
            if let Some(up)=crate::webpolicy::upgraded(&l.url[..l.len]){
                if up.len()>crate::http::URL_CAP{return None;}
                let mut out=EMPTY_LINK;out.url[..up.len()].copy_from_slice(&up);out.len=up.len();
                if !crate::webpolicy::allows_all(&pol,dest,base,&out.url[..out.len],nonce){
                    crate::serial::line("H5K: BROWSER_CSP_BLOCKED");return None;
                }
                crate::serial::line("H5K: BROWSER_MIXED_UPGRADED");
                return Some(out);
            }
        }
        crate::webpolicy::Mixed::Allow=>{}
    }
    if !crate::webpolicy::allows_all(&pol,dest,base,&l.url[..l.len],nonce){
        crate::serial::line("H5K: BROWSER_CSP_BLOCKED");return None;
    }
    Some(l)
}
// Cache storage has no initial Page value. Keep multi-MiB tab snapshots in
// zero-fill/uninitialised PE storage rather than four prebuilt .data images.
// Only slots explicitly written by cache_save/cache_move may be read.
static mut TAB_PAGES:[core::mem::MaybeUninit<Page>;4]=[core::mem::MaybeUninit::uninit();4];
static mut TAB_PAGE_VALID:[bool;4]=[false;4];
static mut TAB_PHOTOS:[[Photo;BASE_IMAGES];4]=[[NO_PHOTO;BASE_IMAGES];4];
fn trim(b:&[u8])->&[u8]{let mut a=0;let mut z=b.len();while a<z&&b[a].is_ascii_whitespace(){a+=1;}while z>a&&b[z-1].is_ascii_whitespace(){z-=1;}&b[a..z]}
fn attr<'a>(mut a:&'a[u8],want:&[u8])->Option<&'a[u8]>{
    while !a.is_empty(){a=trim(a);if a.is_empty(){break;}let n=a.iter().position(|b|b.is_ascii_whitespace()||*b==b'=').unwrap_or(a.len());if n==0{return None;}let k=&a[..n];a=trim(&a[n..]);if a.first()!=Some(&b'='){if k.eq_ignore_ascii_case(want){return Some(&[]);}continue;}a=trim(&a[1..]);let q=*a.first()?;let(v,rest)=if q==b'\''||q==b'"'{let e=a[1..].iter().position(|b|*b==q)?+1;(&a[1..e],&a[e+1..])}else{let e=a.iter().position(|b|b.is_ascii_whitespace()).unwrap_or(a.len());(&a[..e],&a[e..])};if k.eq_ignore_ascii_case(want){return Some(v);}a=rest;
    }None
}
fn rgb(s:&[u8])->Option<Color>{let s=trim(s);if let Some(inner)=s.strip_prefix(b"light-dark(").and_then(|v|v.strip_suffix(b")")){let at=css_delimiter(inner,b',')?;return rgb(&inner[..at]);}if let Some(c)=rgb_function(s){return Some(c);}let named=[(b"red".as_slice(),[220,30,30]),(b"blue",[20,90,210]),(b"black",[0,0,0]),(b"white",[255,255,255]),(b"green",[0,128,0]),(b"navy",[0,0,128]),(b"gray",[128,128,128]),(b"grey",[128,128,128]),(b"silver",[192,192,192]),(b"orange",[255,165,0]),(b"yellow",[255,255,0]),(b"purple",[128,0,128]),(b"pink",[255,192,203]),(b"brown",[165,42,42]),(b"cyan",[0,255,255]),(b"magenta",[255,0,255]),(b"lime",[0,255,0]),(b"maroon",[128,0,0]),(b"olive",[128,128,0]),(b"teal",[0,128,128]),(b"aqua",[0,255,255]),(b"fuchsia",[255,0,255]),(b"gold",[255,215,0]),(b"beige",[245,245,220]),(b"ivory",[255,255,240]),(b"coral",[255,127,80]),(b"salmon",[250,128,114]),(b"khaki",[240,230,140]),(b"lavender",[230,230,250]),(b"skyblue",[135,206,235]),(b"lightblue",[173,216,230]),(b"lightgray",[211,211,211]),(b"lightgrey",[211,211,211]),(b"darkgray",[169,169,169]),(b"darkgrey",[169,169,169]),(b"whitesmoke",[245,245,245]),(b"rebeccapurple",[102,51,153])];for(n,c)in named{if s.eq_ignore_ascii_case(n){return Some(c);}}if s.len()==4&&s[0]==b'#'{let mut c=[0;3];for i in 0..3{c[i]=((s[i+1]as char).to_digit(16)?*17)as u8;}return Some(c);}if s.len()!=7||s[0]!=b'#'{return None;}let mut c=[0;3];for i in 0..3{let h=(s[1+i*2]as char).to_digit(16)?;let l=(s[2+i*2]as char).to_digit(16)?;c[i]=(h*16+l)as u8;}Some(c)}
fn rgb_function(s:&[u8])->Option<Color>{
    let inner=s.strip_prefix(b"rgb(").or_else(||s.strip_prefix(b"rgba("))?.strip_suffix(b")")?;
    let mut parts=inner.split(|v|v.is_ascii_whitespace()||*v==b','||*v==b'/').filter(|v|!v.is_empty());let mut c=[0u8;3];
    for v in &mut c{let p=parts.next()?;let percent=p.ends_with(b"%");let p=p.strip_suffix(b"%").unwrap_or(p);if p.is_empty()||p.len()>3||!p.iter().all(u8::is_ascii_digit){return None;}let mut n=0u16;for b in p{n=n*10+(b-48)as u16;}*v=if percent{(n.min(100)*255/100)as u8}else{n.min(255)as u8};}
    // Only opaque colors are returned; alpha compositing is not implemented.
    if let Some(a)=parts.next(){if !matches!(a,b"1"|b"1.0"|b"100%"){return None;}}if parts.next().is_some(){return None;}Some(c)
}
fn gradient_stops(s:&[u8])->Option<(Color,Option<Color>)>{let s=trim(s);if !(s.starts_with(b"linear-gradient(")||s.starts_with(b"radial-gradient(")){return None;}let mut first=None;let mut i=0;while i<s.len(){let c=if s[i]==b'#'&&i+7<=s.len(){rgb(&s[i..i+7]).map(|c|(c,7)).or_else(||if i+4<=s.len(){rgb(&s[i..i+4]).map(|c|(c,4))}else{None})}else if s[i..].starts_with(b"rgb(")||s[i..].starts_with(b"rgba("){s[i..].iter().position(|v|*v==b')').and_then(|e|rgb(&s[i..i+e+1]).map(|c|(c,e+1)))}else{None};match c{Some((c,n))=>{if first.is_none(){first=Some(c);}else if first!=Some(c){return Some((first.unwrap(),Some(c)));}i+=n;}None=>i+=1,}}first.map(|c|(c,None))}
fn background(s:&[u8])->Option<Color>{rgb(s).or_else(||gradient_stops(s).map(|(c,_)|c))}
// Border shorthand subset: width length, style keyword, colour token in any
// order (rgb()/hex/named/currentColor). Per-side declarations share the one
// width/colour model; the last side wins for colour, width is the maximum.
fn border_decl(v:&[u8],cur:Option<Color>)->Option<(u8,Option<Color>)>{let mut w=None;let mut col=None;let mut i=0;while i<v.len(){if v[i]==b'#'&&i+7<=v.len(){if let Some(c)=rgb(&v[i..i+7]){col=Some(c);i+=7;continue;}}if v[i..].starts_with(b"rgb(")||v[i..].starts_with(b"rgba("){if let Some(e)=v[i..].iter().position(|x|*x==b')'){if let Some(c)=rgb(&v[i..i+e+1]){col=Some(c);i+=e+1;continue;}}}i+=1;}for t in v.split(|x|x.is_ascii_whitespace()||*x==b',').filter(|t|!t.is_empty()){if matches!(t,b"none"|b"hidden"){return Some((0,col));}if matches!(t,b"thin"){w=Some(1);}else if matches!(t,b"medium"){w=Some(2);}else if matches!(t,b"thick"){w=Some(3);}else if t.eq_ignore_ascii_case(b"currentColor"){col=cur;}else if let Some(c)=rgb(t){col=Some(c);}else if let Some(n)=length(t){w=Some(n.min(8)as u8);}}if w.is_none()&&col.is_none(){None}else{Some((w.unwrap_or(1),col))}}
// Decimal CSS lengths. rem uses the document root font size when the
// page declares one on html/:root (62.5% pattern); em uses 16px here
// because style() has no parent font context. pt is 4/3px (HN/GOV.UK
// print sizes), vh/vw approximate an 800x1280 viewport, ch/ex ~8px.
static mut ROOT_PX:u32=16;
fn root_px()->u32{unsafe{*core::ptr::addr_of!(ROOT_PX)}}
fn length(s:&[u8])->Option<u16>{
    let s=trim(s);
    let (v,num,uden)=if let Some(v)=s.strip_suffix(b"rem"){(v,root_px(),1u32)}
        else if let Some(v)=s.strip_suffix(b"em"){(v,16,1)}
        else if let Some(v)=s.strip_suffix(b"pt"){(v,4,3)}
        else if let Some(v)=s.strip_suffix(b"pc"){(v,16,1)}
        else if let Some(v)=s.strip_suffix(b"in"){(v,96,1)}
        else if let Some(v)=s.strip_suffix(b"cm"){(v,378,10)}
        else if let Some(v)=s.strip_suffix(b"mm"){(v,378,100)}
        else if let Some(v)=s.strip_suffix(b"vh"){(v,8,1)}
        else if let Some(v)=s.strip_suffix(b"vw"){(v,12,1)}
        else if let Some(v)=s.strip_suffix(b"ch"){(v,8,1)}
        else if let Some(v)=s.strip_suffix(b"ex"){(v,8,1)}
        else{(s.strip_suffix(b"px").unwrap_or(s),1,1)};
    if v.is_empty()||v.len()>24{return None;}let(mut whole,mut frac,mut den,mut dot,mut digits)=(0u32,0u32,1u32,false,0);
    for &b in v{if b==b'.'&&!dot{dot=true;continue;}if !b.is_ascii_digit(){return None;}digits+=1;if dot{if den<10000{frac=frac*10+(b-48)as u32;den*=10;}}else{whole=whole.checked_mul(10)?.checked_add((b-48)as u32)?;if whole>10000{return None;}}}
    if digits==0{return None;}Some(((whole*num+(frac*num+den/2)/den+uden/2)/uden).min(2048)as u16)
}
fn px(s:&[u8])->Option<u8>{Some(length(s)?.min(96)as u8)}
fn spacing(s:&[u8])->Option<u8>{let mut n=0;let mut max=0;for t in s.split(|b|b.is_ascii_whitespace()).filter(|v|!v.is_empty()){if n==4{return None;}max=max.max(px(t)?);n+=1;}if n==0{None}else{Some(max)}}
fn dim(s:&[u8])->Option<u16>{length(s)}
// calc() bounded approximation: a % term wins (calc(60% - 15px) -> 60%,
// calc(100% - 130px) -> 100%), otherwise sum px/rem terms with signs
// (calc(230px + 2rem) -> 262). Returns (px, pct); exactly one non-zero.
fn calc_value(v:&[u8])->Option<(u16,u8)>{
    let inner=trim(v).strip_prefix(b"calc(").and_then(|x|x.strip_suffix(b")"))?;
    let (mut px,mut pct,mut sign)=(0i32,0i32,1i32);
    for t in inner.split(|c|c.is_ascii_whitespace()).filter(|t|!t.is_empty()){
        if t==b"-"{sign=-1;continue;} if t==b"+"{sign=1;continue;}
        if let Some(n)=t.strip_suffix(b"%").and_then(dim){pct+=sign*n as i32;}
        else if let Some(n)=length(t){px+=sign*n as i32;}
        else{return None;}
        sign=1;
    }
    if pct>0{Some((0,pct.min(100)as u8))}else if px>0{Some((px.min(65535)as u16,0))}else{None}
}
fn basis_value(v:&[u8])->Option<(u16,u8)>{
    let v=trim(v);
    if matches!(v,b"auto"|b"content"|b"max-content"|b"min-content"|b"fit-content"){return Some((0,0));}
    if v.starts_with(b"calc("){return calc_value(v);}
    if let Some(n)=v.strip_suffix(b"%").and_then(dim){return Some((0,n.min(100)as u8));}
    dim(v).map(|n|(n,0))
}
// Shorthand spacing split into vertical/horizontal (1-4 values, CSS order).
fn spacing_vh(s:&[u8])->Option<(u8,u8)>{
    let mut vals=[0u8;4];let mut n=0;
    for t in s.split(|b|b.is_ascii_whitespace()).filter(|v|!v.is_empty()){
        if n==4{return None;}vals[n]=if t==b"auto"{0}else{px(t)?};n+=1;
    }
    match n{0=>None,1=>Some((vals[0],vals[0])),2=>Some((vals[0],vals[1])),3=>Some((vals[0],vals[1])),_=>Some((vals[0].max(vals[2]),vals[1].max(vals[3])))}
}
// Bounded explicit grid tracks: integer px/fr, auto and repeat(n, track).
// Unsupported syntax is rejected atomically rather than partially applied.
const FIXED_TRACK:u16=0x8000;
// Batch 5: `auto` is its own sentinel (was silently 1fr); the row former
// resolves it to the item's intrinsic width when feasible, else 1fr.
const AUTO_TRACK:u16=0x4000;
fn track(s:&[u8])->Option<u16>{
    let s=trim(s);
    // In the bounded grid model zero-minimum fractional tracks map to fr.
    // Non-zero minimum and intrinsic sizing still require a full box model.
    let s=if let Some(inner)=s.strip_prefix(b"minmax(").and_then(|v|v.strip_suffix(b")")){
        let at=css_delimiter(inner,b',')?;let min=trim(&inner[..at]);let max=trim(&inner[at+1..]);
        if max==b"auto"{return Some(AUTO_TRACK);}
        let _=min;if !max.ends_with(b"fr"){return None;}max
    }else{s};
    if matches!(s,b"auto"|b"min-content"|b"max-content")||s.starts_with(b"fit-content("){return Some(AUTO_TRACK);}
    if let Some(v)=s.strip_suffix(b"fr"){
        if v.is_empty()||v.len()>4||!v.iter().all(|b|b.is_ascii_digit()||*b==b'.'){return None;}
        // Fractional fr (0.5fr) rounds to 1 in the bounded model.
        let x=length(v).unwrap_or(1).max(1);return Some(x.min(16));
    }
    // Fixed tracks in any CSS length unit (Wikipedia 12.25rem sidebar,
    // 15.5rem header column); % tracks resolve as auto (no viewport
    // basis in style()).
    if s.ends_with(b"%"){return Some(AUTO_TRACK);}
    let x=length(s)?;if x==0||x>2048{return None;}Some(x|FIXED_TRACK)
}
fn grid_tracks(s:&[u8])->Option<(u8,[u16;4])>{
    let s=trim(s);let mut tracks=[0u16;4];let mut n=0;
    if let Some(inner)=s.strip_prefix(b"repeat(").and_then(|v|v.strip_suffix(b")")){
        let comma=inner.iter().position(|b|*b==b',')?;let count=trim(&inner[..comma]);
        if count==b"auto-fill"||count==b"auto-fit"{
            // repeat(auto-fill,minmax(200px,1fr)): bounded 3-col approx;
            // row former wraps remaining items to following rows.
            let t=track(trim(&inner[comma+1..]))?;tracks=[t,t,t,0];return Some((3,tracks));
        }
        // BBC371: 12-col card grids (repeat(12,minmax(0,1fr))) were
        // rejected by the 4-track cap, collapsing cards to one column.
        // Map 5..=12 equal repeats onto the bounded 4-column model.
        let cnt=count.iter().fold(0usize,|a,c|if c.is_ascii_digit(){a*10+(c-48)as usize}else{usize::MAX});
        if !(1..=12).contains(&cnt){return None;}
        n=cnt.min(4);let t=track(trim(&inner[comma+1..]))?;tracks[..n].fill(t);
     }else{
        let mut start=0;let mut depth=0usize;
        for i in 0..=s.len(){
            if i==s.len()||(depth==0&&s[i].is_ascii_whitespace()){
                if i>start{let t=track(&s[start..i])?;if n<4{tracks[n]=t;n+=1;}}start=i+1;
            }else if s[i]==b'(' {depth+=1;}else if s[i]==b')'{depth=depth.checked_sub(1)?;}
        }if depth!=0{return None;}
    }
    (n>0).then_some((n as u8,tracks))
}
fn track_widths(width:usize,gap:usize,count:usize,tracks:[u16;4])->Option<[usize;4]>{
    // Stage A component adoption: Taffy (MIT) computes grid track
    // sizing; semantics preserved (fixed px, fr weights, auto=1fr,
    // <24px track or fixed overflow rejects). See
    // docs/HI5BROWSER-COMPONENTS.md and THIRD_PARTY_NOTICES.md.
    crate::web_components::grid_track_widths(width,gap,count,tracks)
}
// Declaration presence is distinct from a zero/false value. Cascade normal and
// important declarations separately; unsupported declarations never erase valid ones.
const COLOR:u32=1<<0;const BG:u32=1<<1;const MIN_WIDTH:u32=1<<2;const ALIGN:u32=1<<3;
const POSITION:u32=1<<4;const CLIP:u32=1<<5;const WIDTH:u32=1<<6;const MAX_WIDTH:u32=1<<7;
const HEIGHT:u32=1<<8;const LIST:u32=1<<9;const PADDING:u32=1<<10;const MARGIN:u32=1<<11;
const GAP:u32=1<<12;const GRID:u32=1<<13;const DIRECTION:u32=1<<14;const DISPLAY:u32=1<<15;const DECORATION:u32=1<<16;const FONT_SIZE:u32=1<<17;const FONT_WEIGHT:u32=1<<18;const FLOAT:u32=1<<19;const VISIBILITY:u32=1<<20;const OPACITY:u32=1<<21;
const BORDER:u32=1<<22;
const RADIUS:u32=1<<23;
const SHADOW:u32=1<<24;const LINE_HEIGHT:u32=1<<25;const TEXT_INDENT:u32=1<<26;
const FLEX_GROW:u32=1<<27;const JUSTIFY:u32=1<<28;const OFFSET:u32=1<<29;const ALIGN_ITEMS:u32=1<<30;const BOX_SIZING:u32=1<<31;
fn css_delimiter(s:&[u8],wanted:u8)->Option<usize>{
    let(mut quote,mut escaped,mut parens,mut brackets)=(0u8,false,0usize,0usize);
    for(i,&b)in s.iter().enumerate(){if quote!=0{if escaped{escaped=false;}else if b==b'\\'{escaped=true;}else if b==quote{quote=0;}continue;}if matches!(b,b'\''|b'"'){quote=b;continue;}
        if parens==0&&brackets==0&&b==wanted{return Some(i);}match b{b'('=>parens+=1,b')'=>parens=parens.saturating_sub(1),b'['=>brackets+=1,b']'=>brackets=brackets.saturating_sub(1),_=>{}}
    }None
}
struct CssParts<'a>{rest:&'a[u8],separator:u8}
impl<'a> Iterator for CssParts<'a>{type Item=&'a[u8];fn next(&mut self)->Option<Self::Item>{if self.rest.is_empty(){return None;}let n=css_delimiter(self.rest,self.separator).unwrap_or(self.rest.len());let part=&self.rest[..n];self.rest=if n<self.rest.len(){&self.rest[n+1..]}else{&[]};Some(part)}}
fn css_parts(s:&[u8],separator:u8)->CssParts<'_>{CssParts{rest:s,separator}}
fn without_comments(s:&[u8])->alloc::vec::Vec<u8>{
    let mut out=alloc::vec::Vec::new();if out.try_reserve_exact(s.len()).is_err(){return out;}let(mut i,mut quote,mut escaped)=(0,0u8,false);
    while i<s.len(){let b=s[i];if quote==0&&s[i..].starts_with(b"/*"){let Some(end)=s[i+2..].windows(2).position(|v|v==b"*/")else{break;};out.push(b' ');i+=end+4;continue;}
        if quote!=0{if escaped{escaped=false;}else if b==b'\\'{escaped=true;}else if b==quote{quote=0;}}else if matches!(b,b'\''|b'"'){quote=b;}out.push(b);i+=1;
    }out
}
// Bounded inherited CSS custom-property cascade. Resolve against the element's
// final variable map before applying ordinary declarations. No script execution.
use alloc::{vec::Vec as CssVec,rc::Rc as CssRc};
#[derive(Clone)]struct CssVar{name:CssRc<[u8]>,value:Option<CssRc<[u8]>>}
type CssVars=CssVec<CssVar>;
const CSS_VAR_LIMIT:usize=128;
fn css_var_declarations(vars:&mut CssVars,body:&[u8],important:bool){
    for decl in css_parts(body,b';'){
        let Some(at)=css_delimiter(decl,b':')else{continue;};
        let name=trim(&decl[..at]);if name.len()<3||name.len()>64||!name.starts_with(b"--")||!name[2..].iter().all(|b|ident(*b)){continue;}
        let mut value=trim(&decl[at+1..]);
        let imp=css_delimiter(value,b'!').filter(|&n|trim(&value[n+1..]).eq_ignore_ascii_case(b"important"));
        if imp.is_some()!=important{continue;}if let Some(n)=imp{value=trim(&value[..n]);}if value.len()>512{continue;}
        // CSS-wide inheritance is already the starting map. 'initial' is invalid.
        if matches!(value,b"inherit"|b"unset"|b"revert"|b"revert-layer"){continue;}
        let value=if value==b"initial"{None}else{Some(CssRc::from(value))};
        if let Some(v)=vars.iter_mut().find(|v|v.name.as_ref()==name){v.value=value;}
        else if vars.len()<CSS_VAR_LIMIT{vars.push(CssVar{name:CssRc::from(name),value});}
    }
}
fn substitute_vars(s:&[u8],vars:&[CssVar],visiting:&mut CssVec<usize>,depth:usize)->Option<CssVec<u8>>{
    if depth>8||s.len()>8192{return None;}
    let mut out=CssVec::new();let mut at=0usize;let mut quote=0u8;let mut escaped=false;
    while at<s.len(){
        let b=s[at];
        if quote!=0{out.push(b);at+=1;if escaped{escaped=false;}else if b==b'\\'{escaped=true;}else if b==quote{quote=0;}continue;}
        if matches!(b,b'\''|b'"'){quote=b;out.push(b);at+=1;continue;}
        if s[at..].starts_with(b"var("){
            let start=at+4;let mut nested=1usize;let mut end=start;let mut q=0u8;let mut esc=false;
            while end<s.len(){let c=s[end];if q!=0{if esc{esc=false;}else if c==b'\\'{esc=true;}else if c==q{q=0;}}else if matches!(c,b'\''|b'"'){q=c;}else if c==b'(' {nested+=1;}else if c==b')'{nested-=1;if nested==0{break;}}end+=1;}
            if nested!=0{return None;}
            let inside=&s[start..end];let comma=css_delimiter(inside,b',');let key=trim(comma.map_or(inside,|i|&inside[..i]));
            if !key.starts_with(b"--"){return None;}
            let replacement=if let Some(i)=vars.iter().position(|v|v.name.as_ref()==key){
                if visiting.contains(&i){return None;}
                if let Some(value)=&vars[i].value{visiting.push(i);let r=substitute_vars(value,vars,visiting,depth+1);visiting.pop();r}else{None}
            }else{None};
            let replacement=match replacement{Some(v)=>v,None=>substitute_vars(trim(&inside[comma?+1..]),vars,visiting,depth+1)?};
            if out.len().checked_add(replacement.len())?>8192{return None;}out.extend_from_slice(&replacement);at=end+1;
        }else{out.push(b);at+=1;}
        if out.len()>8192{return None;}
    }Some(out)
}
fn resolve_css_vars(vars:&mut CssVars){
    if !vars.iter().any(|v|v.value.as_ref().is_some_and(|v|v.windows(4).any(|w|w==b"var("))){return;}
    let source=vars.clone();
    for (i,var) in vars.iter_mut().enumerate(){
        if let Some(v)=&var.value{if v.windows(4).any(|w|w==b"var("){let mut stack=CssVec::new();stack.push(i);var.value=substitute_vars(v,&source,&mut stack,0).map(|v|CssRc::from(v.into_boxed_slice()));}}
    }
}
// line-height: unitless factor (stored as percent), px/rem/em length, or
// normal. Percentage line-height resolves against font size like unitless.
fn line_height(v:&[u8])->Option<(u16,u16)>{
    let v=trim(v);
    if v==b"normal"{return Some((0,0));}
    if let Some(n)=v.strip_suffix(b"%"){let n=length(n)?;return (10..=400).contains(&n).then_some((n,0));}
    if v.ends_with(b"px")||v.ends_with(b"rem"){
        let n=length(v)?;return (4..=120).contains(&n).then_some((0,n));
    }
    // em is font-relative, like the unitless factor.
    let v=v.strip_suffix(b"em").unwrap_or(v);
    // Unitless factor with up to two decimals: 1.5 -> 150.
    let (mut whole,mut frac,mut den,mut dot,mut digits)=(0u32,0u32,1u32,false,0);
    for &b in v{if b==b'.'&&!dot{dot=true;continue;}if !b.is_ascii_digit(){return None;}digits+=1;
        if dot{if den<100{frac=frac*10+(b-48)as u32;den*=10;}}else{whole=whole*10+(b-48)as u32;if whole>10{return None;}}}
    if digits==0{return None;}
    let pct=whole*100+frac*100/den;
    (10..=400).contains(&pct).then_some((pct as u16,0))
}
// Effective containing-block width cap from a parent's declared
// width/max-width (px, or % of viewport when <100). Cycle 2: children
// previously reset width/max, so a centred max-width container's text
// ran full viewport width.
fn container_cap(parent:&Block,viewport:usize)->u16{
    // Percentage widths resolve against the containing block (the
    // parent's own effective width, carried in max_px), not the
    // viewport: GOV.UK search column is 66% of the 960px container
    // (633px), not 66% of a 1219px viewport (806px).
    let basis=if parent.cont_w>0{(parent.cont_w as usize).min(viewport)}else{viewport};
    let mut cap=0usize;
    for n in [parent.width_px as usize,parent.max_px as usize]{if n>0{cap=if cap==0{n}else{cap.min(n)};}}
    for pct in [parent.width_pct,parent.max_pct]{if pct>0&&pct<100{let n=basis*pct as usize/100;if n>0{cap=if cap==0{n}else{cap.min(n)};}}}
    let cap=cap.saturating_sub(2*parent.padding as usize);if cap<120{0}else{cap.min(65535) as u16}
}
fn style(b:&mut Block,s:&[u8],important:bool,vars:Option<&[CssVar]>){
    // Stage B: vendored cssparser (MPL-2.0) tokenises the declaration
    // list per CSS Syntax; legacy splitter only for non-UTF-8 bodies.
    let decls:alloc::vec::Vec<(alloc::vec::Vec<u8>,alloc::vec::Vec<u8>,bool)>=match crate::web_components::css_declarations(s){Some(d)=>d,None=>css_parts(s,b';').filter_map(|decl|{let i=css_delimiter(decl,b':')?;let k=trim(&decl[..i]);let mut v=trim(&decl[i+1..]);let imp=css_delimiter(v,b'!').filter(|&n|trim(&v[n+1..]).eq_ignore_ascii_case(b"important"));if let Some(n)=imp{v=trim(&v[..n]);}Some((k.to_vec(),v.to_vec(),imp.is_some()))}).collect()};
    for (kb,vb,imp) in &decls{
        let k=trim(kb);let mut v=trim(vb);
        if *imp!=important{continue;}
        let resolved;if v.windows(4).any(|w|w==b"var("){let Some(vars)=vars else{continue;};let Some(r)=substitute_vars(v,vars,&mut CssVec::new(),0)else{continue;};resolved=r;v=trim(&resolved);}
        let bit=if k.eq_ignore_ascii_case(b"color"){if let Some(c)=rgb(v){b.color=Some(c);COLOR}else{0}}
        else if k.eq_ignore_ascii_case(b"background-color"){if v==b"transparent"||v==b"none"{b.bg=None;b.bg2=None;BG}else if let Some(c)=rgb(v){b.bg=Some(c);b.bg2=None;BG}else{0}}
        else if k.eq_ignore_ascii_case(b"background")||k.eq_ignore_ascii_case(b"background-image"){if v==b"transparent"||v==b"none"{b.bg=None;b.bg2=None;BG}else if let Some((c,c2))=gradient_stops(v){b.bg=Some(c);b.bg2=c2;BG}else if let Some(c)=rgb(v){b.bg=Some(c);b.bg2=None;BG}else{0}}
        else if k.eq_ignore_ascii_case(b"fill"){if v==b"none"{COLOR}else if let Some(c)=rgb(v){b.color=Some(c);COLOR}else{0}}
        else if k.eq_ignore_ascii_case(b"background-position")||k.eq_ignore_ascii_case(b"background-position-x")||k.eq_ignore_ascii_case(b"background-position-y"){
            let toks:alloc::vec::Vec<&[u8]>=v.split(|c|c.is_ascii_whitespace()).filter(|t|!t.is_empty()).collect();
            let val=|t:&[u8]|->Option<i16>{if t==b"left"||t==b"top"{Some(0)}else if t==b"center"{Some(0)}else{let neg=t.starts_with(b"-");let n=length(t.strip_prefix(b"-").unwrap_or(t))? as i32;Some((if neg{-n}else{n}).clamp(-2048,2048)as i16)}};
            if k.ends_with(b"-x"){if let Some(n)=toks.first().and_then(|t|val(t)){b.bg_pos_x=n;OFFSET}else{0}}
            else if k.ends_with(b"-y"){if let Some(n)=toks.first().and_then(|t|val(t)){b.bg_pos_y=n;OFFSET}else{0}}
            else if toks.len()>=2{if let (Some(x),Some(y))=(val(toks[0]),val(toks[1])){b.bg_pos_x=x;b.bg_pos_y=y;OFFSET}else{0}}
            else if toks.len()==1{if let Some(x)=val(toks[0]){b.bg_pos_x=x;OFFSET}else{0}}else{0}}
        else if k.eq_ignore_ascii_case(b"font"){
            // font: [style/weight] size[/line-height] family (example.com
            // body{font:16px/1.6 system-ui}); take first size-like token.
            let mut bit=0;
            for t in v.split(|c|c.is_ascii_whitespace()).filter(|t|!t.is_empty()){
                let (sz,lh)=match t.iter().position(|c|*c==b'/'){Some(i)=>(&t[..i],Some(&t[i+1..])),None=>(t,None)};
                if let Some(n)=length(sz).filter(|n|*n>=6&&*n<=96){
                    b.font_px=n.clamp(8,64)as u8;bit=FONT_SIZE;
                    if let Some((pct,pxl))=lh.and_then(line_height){b.line_h_pct=pct;b.line_h_px=pxl;}
                    break;
                }
                if matches!(t,b"bold"|b"bolder"|b"600"|b"700"|b"800"|b"900"){b.font_bold=Some(true);}
            }bit|if bit!=0{LINE_HEIGHT}else{0}}
        else if k.eq_ignore_ascii_case(b"font-family"){let f=crate::webfont::resolve_family(v);if f!=0{b.font_face=f;}FONT_SIZE}
        else if k.eq_ignore_ascii_case(b"font-weight"){if matches!(v,b"bold"|b"bolder"|b"600"|b"700"|b"800"|b"900"){b.font_bold=Some(true);FONT_WEIGHT}else if matches!(v,b"normal"|b"lighter"|b"100"|b"200"|b"300"|b"400"|b"500"){b.font_bold=Some(false);FONT_WEIGHT}else{0}}
        else if k.eq_ignore_ascii_case(b"font-size"){
            // % resolves against 16px reference; keywords map to the
            // CSS absolute-size table; em/rem/pt handled by length().
            let n=if let Some(pct)=v.strip_suffix(b"%").and_then(dim){Some((16*pct/100).max(1))}
                else if v==b"xx-small"{Some(9)}else if v==b"x-small"{Some(10)}
                else if v==b"small"{Some(13)}else if v==b"medium"{Some(16)}
                else if v==b"large"{Some(18)}else if v==b"x-large"{Some(24)}
                else if v==b"xx-large"{Some(32)}else if v==b"smaller"{Some(13)}
                else if v==b"larger"{Some(19)}
                else if let Some(inner)=v.strip_prefix(b"clamp(").and_then(|x|x.strip_suffix(b")")){
                    // clamp(min,preferred,max): desktop takes the max
                    // bound when it is a plain length (BBC headings).
                    css_parts(inner,b',').filter_map(|t|length(trim(t))).max().filter(|n|*n>0)
                }else{length(v).filter(|n|*n>0)};
            if let Some(n)=n{b.font_px=n.clamp(8,64)as u8;FONT_SIZE}else{0}}
        else if k.eq_ignore_ascii_case(b"line-height"){if let Some((pct,px))=line_height(v){b.line_h_pct=pct;b.line_h_px=px;LINE_HEIGHT}else{0}}
        else if k.eq_ignore_ascii_case(b"text-indent"){let neg=v.starts_with(b"-");let n=dim(v.strip_prefix(b"-").unwrap_or(v)).unwrap_or(0);b.indent_hidden=neg&&n>=100;TEXT_INDENT}
        else if k.eq_ignore_ascii_case(b"white-space"){if matches!(v,b"nowrap"|b"pre"){b.nowrap=true;OFFSET}else if matches!(v,b"normal"|b"pre-wrap"|b"pre-line"|b"break-spaces"){b.nowrap=false;OFFSET}else{0}}
        else if k.eq_ignore_ascii_case(b"text-align"){if matches!(v,b"left"|b"start"|b"center"|b"right"|b"end"|b"justify"){b.align_set=true;b.align=if v==b"center"{1}else if matches!(v,b"right"|b"end"){2}else{0};ALIGN}else{0}}
        else if k.eq_ignore_ascii_case(b"text-decoration")||k.eq_ignore_ascii_case(b"text-decoration-line"){if matches!(v,b"none"|b"underline"){b.underline=Some(v==b"underline");DECORATION}else{0}}
        else if k.eq_ignore_ascii_case(b"position"){if matches!(v,b"static"|b"relative"|b"absolute"|b"fixed"|b"sticky"){b.abs_pos=matches!(v,b"absolute"|b"fixed");b.fixed_pos=v==b"fixed";b.rel_pos=matches!(v,b"relative"|b"sticky");POSITION}else{0}}
        else if k.eq_ignore_ascii_case(b"clip")||k.eq_ignore_ascii_case(b"clip-path"){
            // Visually-hidden clip: rect(0 0 0 0) and the equally common
            // rect(1px,1px,1px,1px) (Al Jazeera bypass-block links).
            let rect_tiny=v.strip_prefix(b"rect(").and_then(|r|r.strip_suffix(b")")).is_some_and(|r|{let nums:alloc::vec::Vec<u16>=r.split(|c:&u8|*c==b','||c.is_ascii_whitespace()).filter(|t|!t.is_empty()).filter_map(|t|dim(t.strip_suffix(b"px").unwrap_or(t))).collect();nums.len()>=4&&nums.iter().all(|n|*n<=1)});
            if rect_tiny||v.starts_with(b"inset(50%"){b.clip_hidden=true;CLIP}else if matches!(v,b"auto"|b"none"){b.clip_hidden=false;CLIP}else{0}}
        else if k.eq_ignore_ascii_case(b"width"){if v==b"auto"{b.width_px=0;b.width_pct=0;WIDTH}else if let Some((px,pct))=basis_value(v).filter(|(px,pct)|*px>0||*pct>0){b.width_px=px;b.width_pct=pct;WIDTH}else{0}}
        else if k.eq_ignore_ascii_case(b"max-width"){if v==b"none"{b.max_px=0;b.max_pct=0;MAX_WIDTH}else if let Some((px,pct))=basis_value(v){b.max_px=px;b.max_pct=pct;MAX_WIDTH}else{0}}
        else if k.eq_ignore_ascii_case(b"height")||k.eq_ignore_ascii_case(b"min-height"){if v==b"auto"||v.ends_with(b"%"){b.min_h=0;HEIGHT}else if let Some(n)=dim(v){b.min_h=n.min(600);HEIGHT}else{0}}
        else if k.eq_ignore_ascii_case(b"list-style")||k.eq_ignore_ascii_case(b"list-style-type"){if matches!(v,b"none"|b"disc"|b"circle"|b"square"|b"decimal"){b.list_none=v==b"none";LIST}else{0}}
        else if k.eq_ignore_ascii_case(b"padding-inline"){if let Some(n)=spacing(v){b.padding=n;PADDING}else{0}}
        else if k.eq_ignore_ascii_case(b"padding-block"){if let Some(n)=spacing(v){b.pad_v=n;PADDING}else{0}}
        else if k.eq_ignore_ascii_case(b"padding-left")||k.eq_ignore_ascii_case(b"padding-right")||k.eq_ignore_ascii_case(b"padding-inline-start")||k.eq_ignore_ascii_case(b"padding-inline-end"){if let Some(n)=px(v){b.padding=b.padding.max(n);PADDING}else{0}}
        else if k.eq_ignore_ascii_case(b"padding-top")||k.eq_ignore_ascii_case(b"padding-bottom")||k.eq_ignore_ascii_case(b"padding-block-start")||k.eq_ignore_ascii_case(b"padding-block-end"){if let Some(n)=px(v){b.pad_v=b.pad_v.max(n);PADDING}else{0}}
        else if k.eq_ignore_ascii_case(b"padding"){if let Some((pv,ph))=spacing_vh(v){b.pad_v=pv;b.padding=ph;PADDING}else{0}}
        else if k.eq_ignore_ascii_case(b"margin-left")||k.eq_ignore_ascii_case(b"margin-inline-start"){if v==b"auto"{b.push_right=true;if b.push_left{b.auto_margin=true;}MARGIN}else if let Some(n)=px(v){b.margin=b.margin.max(n);b.push_right=false;MARGIN}else{0}}
        else if k.eq_ignore_ascii_case(b"margin-right")||k.eq_ignore_ascii_case(b"margin-inline-end"){if v==b"auto"{b.push_left=true;if b.push_right{b.auto_margin=true;}MARGIN}else if let Some(n)=px(v){b.margin=b.margin.max(n);b.push_left=false;MARGIN}else{0}}
        else if k.eq_ignore_ascii_case(b"margin-top")||k.eq_ignore_ascii_case(b"margin-bottom")||k.eq_ignore_ascii_case(b"margin-block-start")||k.eq_ignore_ascii_case(b"margin-block-end"){if v==b"auto"{MARGIN}else if let Some(n)=px(v){b.mar_v=b.mar_v.max(n);MARGIN}else{0}}
        else if k.eq_ignore_ascii_case(b"margin"){
            // Shorthand auto positions: "0 auto" centres, a trailing
            // auto in 4-value form is margin-left:auto (push right),
            // second-value auto in 4-value form pushes left.
            let toks:alloc::vec::Vec<&[u8]>=v.split(|c|c.is_ascii_whitespace()).filter(|t|!t.is_empty()).collect();
            if toks.len()==4&&(toks[3]==b"auto"||toks[1]==b"auto"){
                if let Some((mv,mh))=spacing_vh(v){b.mar_v=mv;b.margin=mh;}
                b.push_right=toks[3]==b"auto";b.push_left=toks[1]==b"auto";b.auto_margin=false;MARGIN
            }else if v==b"auto"||v.ends_with(b" auto"){b.margin=0;b.auto_margin=true;if let Some((mv,_))=spacing_vh(v){b.mar_v=mv;}MARGIN}
            else if let Some((mv,mh))=spacing_vh(v){b.mar_v=mv;b.margin=mh;b.auto_margin=false;MARGIN}else{0}}
        else if k.eq_ignore_ascii_case(b"margin-inline"){if v==b"auto"||v==b"auto auto"{b.margin=0;b.auto_margin=true;MARGIN}else if let Some(n)=spacing(v){b.margin=n;b.auto_margin=false;MARGIN}else{0}}
        else if k.eq_ignore_ascii_case(b"gap")||k.eq_ignore_ascii_case(b"grid-gap")||k.eq_ignore_ascii_case(b"column-gap")||k.eq_ignore_ascii_case(b"row-gap"){if let Some(n)=spacing(v){b.gap=n.min(24);GAP}else{0}}
        else if k.eq_ignore_ascii_case(b"grid-column")||k.eq_ignore_ascii_case(b"grid-column-start")||k.eq_ignore_ascii_case(b"grid-column-end"){
            // Bounded 12->4 column mapping: span N, line ranges
            // (Al Jazeera hero grid-column:1/7 = span 6 -> 2 of 4,
            // rail 7/span 3 -> 1, full 1/-1 -> 4), BBC span 6/3.
            let map=|n:usize|if n>=9{4}else if n>=5{2}else{1};
            let side=|t:&[u8]|->(bool,i32){let t=trim(t);let mut span=false;let mut num=0i32;
                for w in t.split(|c:&u8|c.is_ascii_whitespace()){
                    if w==b"span"{span=true;}
                    else if w==b"-1"{num=-1;}
                    else if !w.is_empty()&&w.iter().all(|c|c.is_ascii_digit()){num=w.iter().fold(0i32,|a,c|a*10+(c-48)as i32);}}
                (span,num)};
            let mut parts=v.split(|c|*c==b'/');
            let (s1,n1)=side(parts.next().unwrap_or(b""));
            let second=parts.next().map(side);
            let span=match second{
                Some((true,n)) if n>0=>Some(map(n as usize)),
                Some((_,-1))=>Some(4),
                Some((_,n2)) if n1>0&&n2>n1=>Some(map((n2-n1)as usize)),
                _ if s1&&n1>0=>Some(map(n1 as usize)),
                _=>None,
            };
            if let Some(n)=span{b.colspan=n;GRID}else{0}}
        else if k.eq_ignore_ascii_case(b"grid-template-columns"){if v==b"none"{b.columns=0;b.tracks=[0;4];GRID}else if let Some((n,t))=grid_tracks(v){b.columns=n;b.tracks=t;GRID}else{0}}
        else if k.eq_ignore_ascii_case(b"grid-template"){
            // Shorthand: <rows> / <columns> (Wikipedia page container
            // `min-content 1fr min-content / 12.25rem minmax(0,1fr)`,
            // header `auto / 15.5rem minmax(0,1fr)`, mw-body
            // `... / minmax(0,59.25rem) min-content`). Areas-only form
            // derives the column count from the first quoted row.
            if v==b"none"{b.columns=0;b.tracks=[0;4];GRID}
            else if let Some(at)=css_delimiter(v,b'/'){
                if let Some((n,t))=grid_tracks(trim(&v[at+1..])){b.columns=n;b.tracks=t;GRID}else{0}
            }else if v.first()==Some(&b'\'')||v.first()==Some(&b'"'){
                let q=v[0];let end=v[1..].iter().position(|c|*c==q).map(|e|e+1).unwrap_or(v.len());
                let n=v[1..end].split(|c|c.is_ascii_whitespace()).filter(|t|!t.is_empty()).count();
                if (1..=4).contains(&n){b.columns=n as u8;b.tracks=[1;4];GRID}else{0}
            }else{0}}
        else if k.eq_ignore_ascii_case(b"flex-direction"){if matches!(v,b"row"|b"column"|b"row-reverse"|b"column-reverse"){b.flex_column=v.starts_with(b"column");b.dir_set=true;DIRECTION}else{0}}
        else if k.eq_ignore_ascii_case(b"flex-flow"){
            // PIXEL13: flex-flow carries direction AND wrap tokens in
            // any combination, including wrap alone (CBC
            // .contentListCards{flex-flow:wrap}) and row-reverse wrap
            // (CBC rightImage cards). The old parser only looked for
            // row/column, so wrap-only containers never wrapped.
            let mut any=false;
            for t in v.split(|c|c.is_ascii_whitespace()).filter(|t|!t.is_empty()){
                if matches!(t,b"row"|b"column"|b"row-reverse"|b"column-reverse"){b.flex_column=t.starts_with(b"column");b.dir_set=true;any=true;}
                else if matches!(t,b"wrap"|b"nowrap"|b"wrap-reverse"){b.flex_wrap=t!=b"nowrap";b.wrap_set=true;any=true;}
            }
            if any{DIRECTION}else{0}}
        else if k.eq_ignore_ascii_case(b"float"){if matches!(v,b"left"|b"right"){b.float_pack=true;b.float_right=v==b"right";FLOAT}else if v==b"none"{b.float_pack=false;b.float_right=false;FLOAT}else{0}}
        else if k.eq_ignore_ascii_case(b"visibility"){if matches!(v,b"hidden"|b"collapse"){b.vis_hidden=true;VISIBILITY}else if v==b"visible"{b.vis_hidden=false;VISIBILITY}else{0}}
        else if k.eq_ignore_ascii_case(b"opacity"){let v=v.strip_suffix(b"%").unwrap_or(v);if !v.is_empty()&&v.iter().all(|c|c.is_ascii_digit()||*c==b'.'){b.opacity_zero=!v.iter().any(|c|(b'1'..=b'9').contains(c));OPACITY}else{0}}
        else if k.eq_ignore_ascii_case(b"border")||k.eq_ignore_ascii_case(b"border-top")||k.eq_ignore_ascii_case(b"border-bottom")||k.eq_ignore_ascii_case(b"border-left")||k.eq_ignore_ascii_case(b"border-right")||k.eq_ignore_ascii_case(b"outline"){if let Some((w,c))=border_decl(v,b.color){b.border_w=if k.eq_ignore_ascii_case(b"border")||k.eq_ignore_ascii_case(b"outline"){w}else{b.border_w.max(w)};if c.is_some(){b.border_color=c;}BORDER}else{0}}
        else if k.eq_ignore_ascii_case(b"border-width"){if let Some(n)=spacing(v){b.border_w=n.min(8);BORDER}else{0}}
        else if k.eq_ignore_ascii_case(b"border-color"){if let Some(c)=rgb(v){b.border_color=Some(c);if b.border_w==0{b.border_w=1;}BORDER}else{0}}
        else if k.eq_ignore_ascii_case(b"border-style"){if matches!(v,b"none"|b"hidden"){b.border_w=0;BORDER}else if matches!(v,b"solid"|b"dashed"|b"dotted"|b"double"){if b.border_w==0{b.border_w=1;}BORDER}else{0}}
        else if k.eq_ignore_ascii_case(b"border-radius"){let t=v.split(|x|x.is_ascii_whitespace()||*x==b'/').find(|t|!t.is_empty());match t{Some(t)if t.ends_with(b"%")=>{let n=dim(&t[..t.len()-1]).unwrap_or(0);b.radius=if n>=50{24}else{(n/2).min(24)as u8};RADIUS}Some(t)=>match length(t){Some(n)=>{b.radius=n.min(24)as u8;RADIUS}None=>0}None=>0}}
        else if k.eq_ignore_ascii_case(b"box-shadow"){if v==b"none"{b.shadow=false;SHADOW}else{b.shadow=true;SHADOW}}
        else if k.eq_ignore_ascii_case(b"flex-grow"){if let Some(n)=dim(v){b.flex_grow=n.min(16)as u8;b.grow_set=true;FLEX_GROW}else{0}}
        else if k.eq_ignore_ascii_case(b"flex-basis"){if let Some((px,pct))=basis_value(v){b.basis_px=px;b.basis_pct=pct;b.basis_set=true;FLEX_GROW}else{0}}
        else if k.eq_ignore_ascii_case(b"flex"){
            // flex shorthand: <grow> [<shrink>] [<basis>] in any
            // combination (CBC cards flex:270px / flex:25% /
            // flex:2 460px / flex:1 0 calc(25% - 1rem)). A lone
            // length/% is the basis with grow 1, not grow=270.
            if v==b"none"{b.flex_grow=0;b.basis_px=0;b.basis_pct=0;b.grow_set=true;b.basis_set=true;FLEX_GROW}
            else if v==b"auto"{b.flex_grow=1;b.basis_px=0;b.basis_pct=0;b.grow_set=true;b.basis_set=true;FLEX_GROW}
            else if v==b"initial"{b.flex_grow=0;b.basis_px=0;b.basis_pct=0;b.grow_set=true;b.basis_set=true;FLEX_GROW}
            else{
                let (mut grow,mut nums,mut basis)=(None,0usize,None);
                // calc() contains spaces: split it out first.
                let (calc_part,rest)=match v.windows(5).position(|w|w.eq_ignore_ascii_case(b"calc(")){
                    Some(at)=>{let mut depth=0usize;let mut end=v.len();
                        for i in at..v.len(){match v[i]{b'('=>depth+=1,b')'=>{depth-=1;if depth==0{end=i+1;break;}}_=>{}}}
                        (Some(&v[at..end]),&v[..at])}
                    None=>(None,v),
                };
                if let Some(c)=calc_part{basis=basis_value(c);}
                for t in rest.split(|c|c.is_ascii_whitespace()).filter(|t|!t.is_empty()){
                    if t.iter().all(|c|c.is_ascii_digit()||*c==b'.'){
                        if nums==0{grow=dim(t);}nums+=1;
                    }else if basis.is_none(){basis=basis_value(t);}
                }
                match (grow,basis){
                    (Some(g),Some((px,pct)))=>{b.flex_grow=g.min(16)as u8;b.basis_px=px;b.basis_pct=pct;b.grow_set=true;b.basis_set=true;FLEX_GROW}
                    (Some(g),None)=>{b.flex_grow=g.min(16)as u8;b.basis_px=0;b.basis_pct=0;b.grow_set=true;b.basis_set=true;FLEX_GROW}
                    (None,Some((px,pct)))=>{b.flex_grow=1;b.basis_px=px;b.basis_pct=pct;b.grow_set=true;b.basis_set=true;FLEX_GROW}
                    _=>0,
                }
            }}
        else if k.eq_ignore_ascii_case(b"align-items")||k.eq_ignore_ascii_case(b"align-self"){
            let a=if matches!(v,b"center"){1}else if matches!(v,b"flex-end"|b"end"|b"self-end"){2}
                else if matches!(v,b"flex-start"|b"start"|b"self-start"|b"stretch"|b"normal"|b"baseline"){0}else{255};
            if a!=255{b.align_items=a;ALIGN_ITEMS}else{0}}
        else if k.eq_ignore_ascii_case(b"box-sizing"){if matches!(v,b"border-box"|b"content-box"){b.box_sizing=v==b"border-box";BOX_SIZING}else{0}}
        else if k.eq_ignore_ascii_case(b"justify-content"){let j=if matches!(v,b"center"){1}else if matches!(v,b"flex-end"|b"end"|b"right"){2}else if v==b"space-between"{3}else if matches!(v,b"space-around"|b"space-evenly"){4}else if matches!(v,b"flex-start"|b"start"|b"left"|b"normal"){0}else{255};if j!=255{b.justify=j;JUSTIFY}else{0}}
        else if k.eq_ignore_ascii_case(b"left")||k.eq_ignore_ascii_case(b"top")||k.eq_ignore_ascii_case(b"right")||k.eq_ignore_ascii_case(b"bottom")||k.eq_ignore_ascii_case(b"inset-inline-start")||k.eq_ignore_ascii_case(b"inset-block-start"){
            let neg=v.starts_with(b"-");let n=dim(v.strip_prefix(b"-").unwrap_or(v)).unwrap_or(0);
            let signed=if neg{-(n as i32)}else{n as i32};
            if k.eq_ignore_ascii_case(b"left")||k.eq_ignore_ascii_case(b"inset-inline-start"){b.pos_x=signed.clamp(-2048,2048)as i16;b.pos_flags|=1;}
            else if k.eq_ignore_ascii_case(b"right"){b.pos_x=signed.clamp(-2048,2048)as i16;b.pos_flags|=4;}
            else if k.eq_ignore_ascii_case(b"top")||k.eq_ignore_ascii_case(b"inset-block-start"){b.pos_y=signed.clamp(-2048,2048)as i16;b.pos_flags|=2;}
            else{b.pos_y=signed.clamp(-2048,2048)as i16;b.pos_flags|=8;}
            b.neg_offset=(b.pos_flags&1!=0&&b.pos_x<=-100)||(b.pos_flags&2!=0&&b.pos_y<=-100);
            OFFSET}
        else if k.eq_ignore_ascii_case(b"z-index"){let t=trim(v);let neg=t.starts_with(b"-");let n=dim(t.strip_prefix(b"-").unwrap_or(t)).unwrap_or(0)as i32;b.z=(if neg{-n}else{n}).clamp(-999,999)as i16;OFFSET}
        else if k.eq_ignore_ascii_case(b"aspect-ratio"){
            let mut it=v.split(|c|*c==b'/');let a=it.next().and_then(dim);let bb=it.next().and_then(dim);
            if let (Some(a),Some(bb))=(a,bb){if a>0&&bb>0{b.aspect_w=a;b.aspect_h=bb;OFFSET}else{0}}else{0}}
        else if k.eq_ignore_ascii_case(b"min-width"){if v==b"auto"||v==b"none"{b.min_px=0;MIN_WIDTH}else if let Some((px,_))=basis_value(v){b.min_px=px;MIN_WIDTH}else{0}}
        else if k.eq_ignore_ascii_case(b"max-height"){if let Some(n)=dim(v){if b.min_h>0{b.min_h=b.min_h.min(n.min(600));HEIGHT}else{0}}else{0}}
        else if k.eq_ignore_ascii_case(b"order"){let t=trim(v);let neg=t.starts_with(b"-");let n=t.strip_prefix(b"-").unwrap_or(t).split(|c:&u8|!c.is_ascii_digit()).next().and_then(dim).unwrap_or(0)as i32;b.ord=(if neg{-n}else{n}).clamp(-9,99)as i8;GRID}
        else if k.eq_ignore_ascii_case(b"flex-wrap"){if matches!(v,b"wrap"|b"wrap-reverse"){b.flex_wrap=true;b.wrap_set=true;DIRECTION}else if v==b"nowrap"{b.flex_wrap=false;b.wrap_set=true;DIRECTION}else{0}}
        else if k.eq_ignore_ascii_case(b"transform"){let flat=v.windows(9).any(|w|w.eq_ignore_ascii_case(b"scaleY(0)")||w.eq_ignore_ascii_case(b"scaleX(0)"))||v.windows(8).any(|w|w.eq_ignore_ascii_case(b"scale(0)"));if flat{b.clip_hidden=true;CLIP}else if v==b"none"||v.windows(9).any(|w|w.eq_ignore_ascii_case(b"scaleY(1)")){b.clip_hidden=false;CLIP}else{0}}
        else if k.eq_ignore_ascii_case(b"align-content")||k.eq_ignore_ascii_case(b"object-fit")||k.eq_ignore_ascii_case(b"overflow")||k.eq_ignore_ascii_case(b"overflow-x")||k.eq_ignore_ascii_case(b"overflow-y"){OFFSET}
        else if k.eq_ignore_ascii_case(b"display"){if v==b"none"{b.display=Some(false);b.layout=0;b.inline_display=false;DISPLAY}else if [b"block".as_slice(),b"inline",b"inline-block",b"flex",b"inline-flex",b"grid",b"inline-grid",b"table",b"table-row",b"table-cell",b"list-item",b"contents"].contains(&v){b.display=Some(true);b.inline_display=matches!(v,b"inline"|b"inline-block"|b"inline-flex"|b"inline-grid"|b"table-cell");b.layout=if matches!(v,b"flex"|b"inline-flex"|b"table"|b"table-row"){1}else if matches!(v,b"grid"|b"inline-grid"){2}else if v==b"contents"{4}else{0};DISPLAY}else{0}}
        else{0};b.declared|=bit;
    }
}
fn merge_style(b:&mut Block,s:&Block){
    let f=s.declared;
    if f&COLOR!=0{b.color=s.color;}if f&BG!=0{b.bg=s.bg;b.bg2=s.bg2;}if f&MIN_WIDTH!=0{b.min_px=s.min_px;}
    if f&ALIGN!=0{b.align=s.align;b.align_set=true;}if f&POSITION!=0{b.abs_pos=s.abs_pos;b.fixed_pos=s.fixed_pos;}if f&CLIP!=0{b.clip_hidden=s.clip_hidden;}
    if f&WIDTH!=0{b.width_px=s.width_px;b.width_pct=s.width_pct;}if f&MAX_WIDTH!=0{b.max_px=s.max_px;b.max_pct=s.max_pct;}if f&HEIGHT!=0{b.min_h=s.min_h;}
    if f&LIST!=0{b.list_none=s.list_none;}if f&PADDING!=0{b.padding=s.padding;b.pad_v=s.pad_v;}if f&MARGIN!=0{b.margin=s.margin;b.mar_v=s.mar_v;b.auto_margin=s.auto_margin;b.push_right=s.push_right;b.push_left=s.push_left;}
    if f&GAP!=0{b.gap=s.gap;}if f&GRID!=0{if s.columns>0{b.columns=s.columns;b.tracks=s.tracks;}if s.colspan>0{b.colspan=s.colspan;}if s.ord!=0{b.ord=s.ord;}}if f&DIRECTION!=0{if s.dir_set{b.flex_column=s.flex_column;b.dir_set=true;}if s.wrap_set{b.flex_wrap=s.flex_wrap;b.wrap_set=true;}}
    if f&DECORATION!=0{b.underline=s.underline;}if f&FONT_SIZE!=0{b.font_px=s.font_px;if s.font_face!=0{b.font_face=s.font_face;}}if f&FONT_WEIGHT!=0{b.font_bold=s.font_bold;}if f&LINE_HEIGHT!=0{b.line_h_pct=s.line_h_pct;b.line_h_px=s.line_h_px;}if f&TEXT_INDENT!=0{b.indent_hidden=s.indent_hidden;}if f&DISPLAY!=0{b.display=s.display;b.layout=s.layout;b.inline_display=s.inline_display;}if f&FLOAT!=0{b.float_pack=s.float_pack;b.float_right=s.float_right;}if f&VISIBILITY!=0{b.vis_hidden=s.vis_hidden;}if f&OPACITY!=0{b.opacity_zero=s.opacity_zero;}if f&BORDER!=0{b.border_w=s.border_w;b.border_color=s.border_color;}if f&RADIUS!=0{b.radius=s.radius;}if f&SHADOW!=0{b.shadow=s.shadow;}if f&FLEX_GROW!=0{if s.grow_set{b.flex_grow=s.flex_grow;b.grow_set=true;}if s.basis_set{b.basis_px=s.basis_px;b.basis_pct=s.basis_pct;b.basis_set=true;}}if f&JUSTIFY!=0{b.justify=s.justify;}if f&OFFSET!=0{if s.pos_flags&5!=0{b.pos_x=s.pos_x;b.pos_flags=(b.pos_flags&!5)|(s.pos_flags&5);}if s.pos_flags&10!=0{b.pos_y=s.pos_y;b.pos_flags=(b.pos_flags&!10)|(s.pos_flags&10);}b.neg_offset=(b.pos_flags&1!=0&&b.pos_x<=-100)||(b.pos_flags&2!=0&&b.pos_y<=-100)||s.neg_offset&&(s.pos_flags==0);if s.z!=0{b.z=s.z;}if s.aspect_w>0{b.aspect_w=s.aspect_w;b.aspect_h=s.aspect_h;}}if f&POSITION!=0{b.rel_pos=s.rel_pos;}if f&ALIGN_ITEMS!=0{b.align_items=s.align_items;}if f&BOX_SIZING!=0{b.box_sizing=s.box_sizing;}if f&OFFSET!=0{b.bg_pos_x=s.bg_pos_x;b.bg_pos_y=s.bg_pos_y;}if s.nowrap{b.nowrap=true;}b.declared|=f;
}
#[derive(Clone,Copy)]struct Cell{index:usize,start:usize,end:usize,x:usize,w:usize,last:usize,dy:usize}
const FLOW_CELLS:usize=20;
#[derive(Clone,Copy)]struct LayoutRow{cells:[Cell;FLOW_CELLS],len:usize,h:usize}
const EMPTY_CELL:Cell=Cell{index:0,start:0,end:0,x:0,w:0,last:0,dy:0};
const EMPTY_ROW:LayoutRow=LayoutRow{cells:[EMPTY_CELL;FLOW_CELLS],len:0,h:0};
// Box-tree stage 1 (engine ranking 1): cached top-level layout rows
// keyed by width + content hash. Scroll/repaint/hit reuse the tree;
// any block mutation (parse, JS sync, image load) changes the hash
// and rebuilds. Nested group rows still form on demand in draw_row.
const BOX_ROWS_CAP:usize=1024;
static mut TALL_ROW_REJECTS:u64=0;
static mut BOX_ROWS:[LayoutRow;BOX_ROWS_CAP]=[EMPTY_ROW;BOX_ROWS_CAP];
static mut BOX_KEY:(usize,usize,u64)=(0,0,0);
static mut BOX_LEN:usize=0;
static mut BOX_HITS:u64=0;
static mut BOX_BUILDS:u64=0;
#[derive(Default)]pub struct JsReport{pub executed:usize,pub skipped:usize,pub errors:usize,pub external:usize,pub changes:usize,pub modules:usize,pub module_errors:usize,pub skipped_budget:usize,pub slice_exceeded:usize,pub exec_ticks:u64,pub slice_phase:usize,pub slice_kind:usize,pub slice_index:usize,pub slice_bytes:usize,pub essentials_done:bool}
// Total JavaScript execution budget per page: 6000 PIT ticks = 60s of eval
// plus Promise-job time (fetch time excluded). Batch 3 (S1): every
// script's slice is capped by the remaining budget (essential classics
// and bootstrap keep a 15s floor, lifecycle/sync 5s), essential and
// lifecycle ticks count into exec_ticks, and once the budget is spent
// remaining defer/async/module scripts are skipped, not fetched or run.
// Slice kind codes for diagnostics (S2): 0 essential, 1 defer, 2 async,
// 3 module, 4 bootstrap, 5 lifecycle, 6 DOM sync.
pub struct ApiRequest{pub url:alloc::vec::Vec<u8>,pub method:alloc::vec::Vec<u8>,pub body:alloc::vec::Vec<u8>,pub headers:alloc::vec::Vec<(alloc::vec::Vec<u8>,alloc::vec::Vec<u8>)>,pub creds:bool,pub origin:alloc::vec::Vec<u8>,pub cors:bool}
pub const JS_EXEC_BUDGET_TICKS:u64=6000;
// Batch 5: banner policy. "Partial" is reserved for slice/budget stops;
// skipped-only and error reports after essentials complete are neutral
// status, not a partial-page warning.
pub fn js_banner(r:&JsReport,requires_js:bool)->&'static str{
    if r.slice_exceeded>0&&r.essentials_done{"JavaScript partial - deferred scripts stopped, static page retained"}
    else if r.slice_exceeded>0{"JavaScript partial - script time slice exceeded, static page retained"}
    else if requires_js{"JavaScript pass - website browser APIs still incomplete"}
    else if r.skipped_budget>0{"JavaScript partial - over-budget scripts skipped"}
    else if r.executed==0{"No supported JavaScript executed"}
    else if r.errors>0{"JavaScript active - some scripts reported errors"}
    else if r.skipped>0{"JavaScript active - some unsupported scripts skipped"}
    else{"JavaScript active - limited click and DOM bindings"}
}
// Script kinds in document order: 0 essential classic, 1 defer, 2 async,
// 3 module. Defer/async/module scripts run after the image stage.
pub enum JsStep{Pending,AwaitingImages,Done(JsReport,Option<LivePage>)}
// Active-document initial script pipeline. Each step performs at most one
// script fetch/registration, classic evaluation or module evaluation.
// Phases: 6 DOM bootstrap, 1 essential classics, 7 paused for images,
// 0 module preload, 8 defer/async classics, 2 module execution,
// 3 DOMContentLoaded, 4 load, 5 DOM sync.
pub struct PendingJs{
    session:Option<crate::webjs::Session>,targets:alloc::vec::Vec<usize>,
    snippets:alloc::vec::Vec<(usize,usize,Link,u8)>,report:JsReport,
    total:usize,external:usize,module_keys:alloc::vec::Vec<alloc::vec::Vec<u8>>,
    phase:u8,index:usize,stage_start:u64,work:u8,checkpoint:crate::webjs::JobCheckpoint,
    exec_ticks:u64,script_start:u64,slice_cap:u64,slice_kind:u8,slice_index:usize,slice_bytes:usize,essentials_done:bool,module_bytes:alloc::vec::Vec<usize>,
}
impl PendingJs{
    pub fn worker_slice(&self)->bool{self.phase==6||self.work!=0}
    pub fn progress(&self)->(usize,usize){(self.index,if self.phase==2{self.module_keys.len()}else{self.snippets.len()})}
    pub fn status(&self)->&'static str{match self.phase{6=>"Preparing JavaScript DOM - Esc to stop",1=>"Running page scripts - Esc to stop",7=>"Loading images before deferred scripts - Esc to stop",0=>"Loading JavaScript modules - Esc to stop",8=>"Running deferred scripts - Esc to stop",2=>"Executing JavaScript modules - Esc to stop",_=>"Finalising JavaScript - Esc to stop"}}
    pub fn has_deferred(&self)->bool{self.snippets.iter().any(|s|s.3!=0)}
    pub fn resume_after_images(&mut self){if self.phase==7{self.phase=0;self.index=0;self.stage_start=crate::platform::ticks();}}
}
fn js_slice_dead(e:&str)->bool{matches!(e,"JavaScript time slice exceeded"|"JavaScript Promise checkpoint time budget exceeded"|"Promise job budget exhausted"|"Native JavaScript worker stopped")}
pub struct LivePage{session:crate::webjs::Session,targets:alloc::vec::Vec<usize>,added:[Option<usize>;8],next_timer:Option<u64>,api_pending:bool,navigation:Option<Link>,channel_pending:bool,workers:alloc::vec::Vec<WorkerState>,media:alloc::vec::Vec<MediaState>,added_canvas:[Option<usize>;8],autoload_done:bool}
pub struct WorkerState{id:u64,session:Option<crate::webjs::Session>,started:u64}
pub struct MediaState{bound:usize,info:Option<crate::webmedia::MediaInfo>,bytes:alloc::vec::Vec<u8>,playing:bool,started_tick:u64,offset_ms:u64,frame:usize,looping:bool}
/// Host WebSocket commands/events exchanged with the desktop, which
/// owns the NIC. IDs are JS channel IDs.
pub enum WsCmd{Connect{id:u64,url:alloc::vec::Vec<u8>,protocols:alloc::vec::Vec<alloc::vec::Vec<u8>>},
    Send{id:u64,data:alloc::vec::Vec<u8>,binary:bool},Close{id:u64,code:u16,reason:alloc::vec::Vec<u8>},Poll{id:u64}}
pub enum WsEvent{None,Open(alloc::vec::Vec<u8>),Message(alloc::vec::Vec<u8>,bool),Error,Close(u16,alloc::vec::Vec<u8>)}
impl LivePage{pub fn timer_due(&self,now:u64)->bool{self.next_timer.is_some_and(|t|now>=t)}pub fn api_pending(&self)->bool{self.api_pending||self.channel_pending||!self.workers.is_empty()||self.media_playing()||!self.autoload_done}pub fn take_navigation(&mut self)->Option<Link>{self.navigation.take()}pub fn media_playing(&self)->bool{self.media.iter().any(|m|m.playing)}pub fn channel_busy(&self)->bool{self.api_pending||self.channel_pending||!self.autoload_done}}
// Bounded JSON value parser for canvas ops / channel queue entries
// produced by our own bootstrap (not arbitrary web JSON).
#[derive(Clone,Debug)]
enum JVal{Num(f64),Str(alloc::string::String),Arr(alloc::vec::Vec<JVal>),Obj(alloc::vec::Vec<(alloc::string::String,JVal)>),Bool(bool),Null}
fn jval_parse(b:&[u8])->Option<JVal>{
    fn ws(b:&[u8],p:&mut usize){while *p<b.len()&&b[*p].is_ascii_whitespace(){*p+=1;}}
    fn value(b:&[u8],p:&mut usize,depth:usize)->Option<JVal>{
        if depth>10{return None;}
        ws(b,p);
        match *b.get(*p)?{
            b'{'=>{
                *p+=1;let mut out=alloc::vec::Vec::new();
                loop{
                    ws(b,p);
                    if b.get(*p)==Some(&b'}'){*p+=1;break;}
                    let key=match value(b,p,depth+1)?{JVal::Str(s)=>s,_=>return None};
                    ws(b,p);
                    if b.get(*p)!=Some(&b':'){return None;}
                    *p+=1;
                    let v=value(b,p,depth+1)?;
                    out.push((key,v));
                    if out.len()>512{return None;}
                    ws(b,p);
                    match b.get(*p){Some(b',')=>{*p+=1;}Some(b'}')=>{*p+=1;break;}_=>return None}
                }
                Some(JVal::Obj(out))
            }
            b'['=>{
                *p+=1;let mut out=alloc::vec::Vec::new();
                loop{
                    ws(b,p);
                    if b.get(*p)==Some(&b']'){*p+=1;break;}
                    out.push(value(b,p,depth+1)?);
                    if out.len()>8192{return None;}
                    ws(b,p);
                    match b.get(*p){Some(b',')=>{*p+=1;}Some(b']')=>{*p+=1;break;}_=>return None}
                }
                Some(JVal::Arr(out))
            }
            b'"'=>{
                *p+=1;let mut out=alloc::string::String::new();
                loop{
                    let c=*b.get(*p)?;*p+=1;
                    match c{
                        b'"'=>break,
                        b'\\'=>{
                            let e=*b.get(*p)?;*p+=1;
                            match e{
                                b'n'=>out.push('\n'),b't'=>out.push('\t'),b'r'=>out.push('\r'),
                                b'b'=>out.push('\u{8}'),b'f'=>out.push('\u{c}'),
                                b'u'=>{
                                    let hex=core::str::from_utf8(b.get(*p..*p+4)?).ok()?;
                                    let mut code=u32::from_str_radix(hex,16).ok()?;
                                    *p+=4;
                                    if (0xd800..0xdc00).contains(&code)
                                        &&b.get(*p)==Some(&b'\\')&&b.get(*p+1)==Some(&b'u'){
                                        if let Some(lo)=core::str::from_utf8(b.get(*p+2..*p+6)?).ok()
                                            .and_then(|h|u32::from_str_radix(h,16).ok()){
                                            if (0xdc00..0xe000).contains(&lo){
                                                code=0x10000+((code-0xd800)<<10)+(lo-0xdc00);
                                                *p+=6;
                                            }
                                        }
                                    }
                                    out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                                }
                                _=>out.push(e as char),
                            }
                        }
                        _=>{
                            // UTF-8 passthrough: collect the full sequence.
                            let start=*p-1;
                            let len=if c>=0xf0{4}else if c>=0xe0{3}else if c>=0xc0{2}else{1};
                            let end=(start+len).min(b.len());
                            match core::str::from_utf8(&b[start..end]){
                                Ok(s)=>{out.push_str(s);*p=end;}
                                Err(_)=>out.push('\u{fffd}'),
                            }
                        }
                    }
                    if out.len()>262144{return None;}
                }
                Some(JVal::Str(out))
            }
            b't'=>{if b[*p..].starts_with(b"true"){*p+=4;Some(JVal::Bool(true))}else{None}}
            b'f'=>{if b[*p..].starts_with(b"false"){*p+=5;Some(JVal::Bool(false))}else{None}}
            b'n'=>{if b[*p..].starts_with(b"null"){*p+=4;Some(JVal::Null)}else{None}}
            _=>{
                let start=*p;
                while *p<b.len()&&matches!(b[*p],b'0'..=b'9'|b'-'|b'+'|b'.'|b'e'|b'E'){*p+=1;}
                if start==*p{return None;}
                core::str::from_utf8(&b[start..*p]).ok()?.parse::<f64>().ok().map(JVal::Num)
            }
        }
    }
    let mut p=0usize;
    let v=value(b,&mut p,0)?;
    ws(b,&mut p);
    if p!=b.len(){return None;}
    Some(v)
}
fn jget<'a>(v:&'a JVal,key:&str)->Option<&'a JVal>{
    if let JVal::Obj(fields)=v{fields.iter().find(|(k,_)|k==key).map(|(_,v)|v)}else{None}
}
fn jnum(v:&JVal,key:&str)->Option<f64>{
    match jget(v,key){Some(JVal::Num(n))=>Some(*n),_=>None}
}
fn jstr(v:&JVal,key:&str)->Option<alloc::string::String>{
    match jget(v,key){Some(JVal::Str(s))=>Some(s.clone()),_=>None}
}
fn jbool(v:&JVal,key:&str)->bool{
    matches!(jget(v,key),Some(JVal::Bool(true)))
}
fn jarr_num(v:&JVal,i:usize)->f64{
    match v{JVal::Arr(a)=>match a.get(i){Some(JVal::Num(n))=>*n,_=>0.0},_=>0.0}
}
fn jcolor(v:&JVal)->Option<(Color,f32)>{
    if let JVal::Arr(a)=v{
        if a.len()>=4{
            let c=[jarr_num(v,0),jarr_num(v,1),jarr_num(v,2)];
            let alpha=(jarr_num(v,3)/255.0).clamp(0.0,1.0)as f32;
            return Some(([c[0].clamp(0.0,255.0)as u8,c[1].clamp(0.0,255.0)as u8,c[2].clamp(0.0,255.0)as u8],alpha));
        }
    }
    None
}
// Stage 7 rasteriser: canvas ops -> RGB photo. Reuses the SVG
// polygon fill/stroke; text via the web_text glyph atlas.
fn canvas_rasterize(cw:usize,ch:usize,ops:&JVal,bg:Color)->Option<(usize,usize,alloc::vec::Vec<u8>)>{
    let scale=(PIX_W as f32/cw as f32).min(PIX_H as f32/ch as f32).min(1.0);
    let w=((cw as f32*scale)as usize).clamp(1,PIX_W);
    let h=((ch as f32*scale)as usize).clamp(1,PIX_H);
    let sx=w as f32/cw as f32;let sy=h as f32/ch as f32;
    let mut canvas=SvgCanvas{w,h,px:alloc::vec::Vec::new()};
    canvas.px.try_reserve_exact(w*h*3).ok()?;
    for _ in 0..w*h{canvas.px.extend_from_slice(&bg);}
    let JVal::Arr(ops)=ops else{return None;};
    let rect=|canvas:&mut SvgCanvas,x:f32,y:f32,rw:f32,rh:f32,c:Color,alpha:f32|{
        let x0=svg_floor(x*sx)as i32;let y0=svg_floor(y*sy)as i32;
        let x1=svg_ceil((x+rw)*sx)as i32;let y1=svg_ceil((y+rh)*sy)as i32;
        for yy in y0.max(0)..y1.min(h as i32){
            for xx in x0.max(0)..x1.min(w as i32){
                canvas.blend(xx as usize,yy as usize,c,alpha);
            }
        }
    };
    for op in ops.iter().take(2048){
        let JVal::Arr(op)=op else{continue;};
        let Some(JVal::Str(kind))=op.first()else{continue;};
        let num=|i:usize|match op.get(i){Some(JVal::Num(n))=>*n as f32,_=>0.0};
        match kind.as_str(){
            "fr"=>{
                if let Some((c,a))=op.get(5).and_then(jcolor){
                    rect(&mut canvas,num(1),num(2),num(3),num(4),c,a*num(6));
                }
            }
            "cl"=>{rect(&mut canvas,num(1),num(2),num(3),num(4),bg,1.0);}
            "sr"=>{
                if let Some((c,a))=op.get(5).and_then(jcolor){
                    let lw=(num(7)*sx).max(1.0);
                    let (x,y,rw,rh)=(num(1),num(2),num(3),num(4));
                    let pts=alloc::vec![(x*sx,y*sy),((x+rw)*sx,y*sy),((x+rw)*sx,(y+rh)*sy),(x*sx,(y+rh)*sy)];
                    canvas.stroke_polyline(&pts,true,c,a*num(6),lw);
                }
            }
            "gr"=>{
                // Linear gradient rect: project each pixel on the axis.
                let (x,y,rw,rh)=(num(1),num(2),num(3),num(4));
                let (x0,y0,x1,y1)=(num(5),num(6),num(7),num(8));
                let alpha=num(10);
                let mut stops:alloc::vec::Vec<(f32,Color,f32)>=alloc::vec::Vec::new();
                if let Some(JVal::Arr(list))=op.get(9){
                    for stop in list{
                        if let JVal::Arr(pair)=stop{
                            if let (Some(JVal::Num(off)),Some(color))=(pair.first(),pair.get(1)){
                                if let Some((c,a))=jcolor(color){stops.push((*off as f32,c,a));}
                            }
                        }
                    }
                }
                if stops.is_empty(){continue;}
                stops.sort_by(|a,b|a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
                let dx=x1-x0;let dy=y1-y0;let len2=(dx*dx+dy*dy).max(0.001);
                let px0=svg_floor(x*sx)as i32;let py0=svg_floor(y*sy)as i32;
                let px1=svg_ceil((x+rw)*sx)as i32;let py1=svg_ceil((y+rh)*sy)as i32;
                for yy in py0.max(0)..py1.min(h as i32){
                    for xx in px0.max(0)..px1.min(w as i32){
                        let cx=(xx as f32+0.5)/sx;let cy=(yy as f32+0.5)/sy;
                        let t=(((cx-x0)*dx+(cy-y0)*dy)/len2).clamp(0.0,1.0);
                        let (mut c,mut a)=(stops[0].1,stops[0].2);
                        for pair in stops.windows(2){
                            if t>=pair[0].0&&t<=pair[1].0{
                                let f=if pair[1].0>pair[0].0{(t-pair[0].0)/(pair[1].0-pair[0].0)}else{0.0};
                                c=core::array::from_fn(|k|(pair[0].1[k]as f32*(1.0-f)+pair[1].1[k]as f32*f)as u8);
                                a=pair[0].2*(1.0-f)+pair[1].2*f;
                                break;
                            }
                            if t>pair[1].0{c=pair[1].1;a=pair[1].2;}
                        }
                        canvas.blend(xx as usize,yy as usize,c,a*alpha);
                    }
                }
            }
            "pa"=>{
                let Some(JVal::Arr(subs))=op.get(1)else{continue;};
                let mut polys:alloc::vec::Vec<(alloc::vec::Vec<(f32,f32)>,bool)>=alloc::vec::Vec::new();
                for sub in subs.iter().take(64){
                    if let JVal::Arr(points)=sub{
                        let pts:alloc::vec::Vec<(f32,f32)>=points.iter().take(4096)
                            .filter_map(|p|if let JVal::Arr(pair)=p{
                                Some((jarr_num(p,0)as f32*sx,jarr_num(p,1)as f32*sy))
                            }else{None}).collect();
                        if pts.len()>=2{polys.push((pts,true));}
                    }
                }
                let alpha=num(4);
                if let Some((c,a))=op.get(2).and_then(jcolor){
                    let even_odd=matches!(op.get(6),Some(JVal::Bool(true)));
                    canvas.fill_polygons(&polys,c,a*alpha,even_odd);
                }
                if let Some((c,a))=op.get(3).and_then(jcolor){
                    let lw=(num(5)*sx).max(1.0);
                    let dash:alloc::vec::Vec<f32>=match op.get(7){
                        Some(JVal::Arr(d))=>d.iter().filter_map(|v|if let JVal::Num(n)=v{Some(*n as f32*sx)}else{None}).collect(),
                        _=>alloc::vec::Vec::new(),
                    };
                    for (pts,closed) in &polys{
                        if dash.is_empty()||dash.iter().all(|d|*d<=0.0){
                            canvas.stroke_polyline(pts,*closed,c,a*alpha,lw);
                        }else{
                            // Dashed stroke: walk segments emitting
                            // on-pattern sub-segments.
                            let mut pattern=dash.clone();
                            if pattern.len()%2==1{let copy=pattern.clone();pattern.extend(copy);}
                            let total: f32=pattern.iter().sum();
                            if total<=0.0{canvas.stroke_polyline(pts,*closed,c,a*alpha,lw);continue;}
                            let mut dist=0.0f32;
                            let seg_count=if *closed{pts.len()}else{pts.len().saturating_sub(1)};
                            for i in 0..seg_count{
                                let (x1,y1)=pts[i];let (x2,y2)=pts[(i+1)%pts.len()];
                                let seg=svg_sqrt((x2-x1)*(x2-x1)+(y2-y1)*(y2-y1));
                                if seg<=0.0{continue;}
                                let mut at=0.0f32;
                                while at<seg{
                                    let pos=(dist+at)%total;
                                    let mut acc=0.0f32;let mut on=true;let mut remain=total;
                                    for (di,d) in pattern.iter().enumerate(){
                                        if pos<acc+d{on=di%2==0;remain=acc+d-pos;break;}
                                        acc+=d;
                                    }
                                    let step=remain.min(seg-at);
                                    if on&&step>0.0{
                                        let f0=at/seg;let f1=(at+step)/seg;
                                        canvas.stroke_polyline(
                                            &[(x1+(x2-x1)*f0,y1+(y2-y1)*f0),(x1+(x2-x1)*f1,y1+(y2-y1)*f1)],
                                            false,c,a*alpha,lw);
                                    }
                                    at+=step.max(0.01);
                                }
                                dist+=seg;
                            }
                        }
                    }
                }
            }
            "tx"=>{
                let Some(JVal::Str(text))=op.get(8)else{continue;};
                let Some((c,a))=op.get(6).and_then(jcolor)else{continue;};
                let alpha=a*num(7);
                let px=(num(3)*sy).clamp(8.0,48.0)as u32;
                let bold=num(5)>0.5;
                let bytes=text.as_bytes();
                let width=crate::web_text::measure(bytes,px,bold)as f32;
                let mut x=num(1)*sx;
                match num(4)as i32{1=>x-=width/2.0,2=>x-=width,_=>{}}
                let baseline=num(2)*sy;
                let mut cx=x;
                for &byte in bytes.iter().take(256){
                    let Some((advance,gw,gh,left,top,mask))=
                        crate::web_text::glyph_mask(px,bold,byte)else{continue;};
                    for j in 0..gh{
                        let yy=baseline as i32+top+j as i32;
                        if yy<0||yy>=h as i32{continue;}
                        for i in 0..gw{
                            let xx=cx as i32+left+i as i32;
                            if xx<0||xx>=w as i32{continue;}
                            let m=mask[j*gw+i]as f32/255.0;
                            if m>0.0{canvas.blend(xx as usize,yy as usize,c,alpha*m);}
                        }
                    }
                    cx+=advance as f32;
                }
            }
            _=>{}
        }
    }
    Some((w,h,canvas.px))
}
// Worker global scope bootstrap (stage 8). Separate QuickJS
// session; messages are JSON structured-clone approximations.
fn worker_bootstrap(base:&[u8])->alloc::vec::Vec<u8>{
    let mut out=alloc::vec::Vec::new();
    out.extend_from_slice(b"globalThis.self=globalThis;const __h5out=[];let __h5onmessage=null;const __h5listeners=[];\nglobalThis.postMessage=v=>{if(__h5out.length<32)__h5out.push(JSON.stringify(v===undefined?null:v))};\nObject.defineProperty(globalThis,'onmessage',{get:()=>__h5onmessage,set:f=>{__h5onmessage=f}});\nglobalThis.addEventListener=(t,f)=>{if(t==='message'&&typeof f==='function'&&__h5listeners.length<8)__h5listeners.push(f)};\nglobalThis.removeEventListener=(t,f)=>{const i=__h5listeners.indexOf(f);if(i>=0)__h5listeners.splice(i,1)};\nconst __h5workerDeliver=data=>{const e={type:'message',data};if(typeof __h5onmessage==='function')__h5onmessage(e);for(const f of __h5listeners.slice())f(e)};\nconst __h5workerOutbound=()=>{const o=__h5out.slice();__h5out.length=0;return JSON.stringify(o)};\nglobalThis.console={log(){},warn(){},error(){}};\nglobalThis.close=()=>{};\nglobalThis.importScripts=()=>{throw new Error('importScripts only supported for literal same-origin scripts')};\nglobalThis.navigator={userAgent:'Hi5Browser/0.3.5',language:'en',hardwareConcurrency:4};\nlet __h5now=0,__h5timerId=0;const __h5timers=new Map();\nconst __h5schedule=(repeat,f,ms,args)=>{if(typeof f!=='function'||__h5timers.size>=16)return 0;const d=Math.max(10,Math.min(6000,Math.ceil((Number(ms)||0)/10)));const id=++__h5timerId;__h5timers.set(id,{f,args,d,at:__h5now+d,repeat});return id};\nglobalThis.setTimeout=(f,ms,...args)=>__h5schedule(false,f,ms,args);\nglobalThis.setInterval=(f,ms,...args)=>__h5schedule(true,f,ms,args);\nglobalThis.clearTimeout=globalThis.clearInterval=id=>{__h5timers.delete(Number(id))};\nconst __h5runTimers=now=>{__h5now=Math.max(__h5now,now);let ran=0;for(const[id,t]of Array.from(__h5timers)){if(ran>=4)break;if(!__h5timers.has(id)||t.at>__h5now)continue;if(t.repeat)t.at=__h5now+t.d;else __h5timers.delete(id);ran++;try{t.f.apply(globalThis,t.args)}catch(_){}}return String(ran)};\nglobalThis.location={href:");
    js_quote(&mut out,base);
    out.extend_from_slice(b",origin:''};try{location.origin=new URL(location.href).origin}catch(_){}\n");
    out
}
impl Page{
    pub const fn new()->Self{Self{viewport:1024,links:[(0,0);PAGE_LINK_CAP],link_count:0,link_bytes:[0;PAGE_URL_BYTES],link_used:0,blocks:[EMPTY;MAX],count:0,styled:0,css_rules:0,images:0,scripts:0,stylesheets:[EMPTY_LINK;CSS_LIMIT],stylesheet_count:0,image_urls:[EMPTY_LINK;IMAGE_LIMIT],image_count:0,loaded_images:0,dom_nodes:0,requires_js:false,empty_document:false,truncated:false,form:Form::new(),form_focus:false,title:[0;96],title_len:0,diag_dropped_selector:0,diag_dropped_at:0,diag_dropped_decl:0,diag_hidden_dropped:0,diag_first_heading:usize::MAX,diag_rule_cap_dropped:0,bg_image:0,page_bg:None,media_urls:[EMPTY_LINK;8],media_flags:[0;8],media_count:0,canvas_count:0,csp_blocked:0,inset_x:0,inset_top:0}}
    pub fn clear(&mut self){self.diag_dropped_selector=0;self.diag_dropped_at=0;self.diag_dropped_decl=0;self.diag_hidden_dropped=0;self.diag_rule_cap_dropped=0;self.bg_image=0;self.page_bg=None;self.media_count=0;self.media_flags=[0;8];self.canvas_count=0;self.csp_blocked=0;self.inset_x=0;self.inset_top=0;self.diag_first_heading=usize::MAX;self.link_count=0;self.link_used=0;self.count=0;self.styled=0;self.css_rules=0;self.images=0;self.scripts=0;self.title_len=0;self.stylesheet_count=0;self.image_count=0;self.loaded_images=0;self.dom_nodes=0;self.requires_js=false;self.empty_document=false;self.truncated=false;self.form=Form::new();self.form_focus=false;unsafe{for p in (&mut *core::ptr::addr_of_mut!(PHOTOS)).iter_mut(){p.w=0;p.h=0;}*core::ptr::addr_of_mut!(EXTRA_PHOTOS)=empty_extras();}}
    pub fn cache_save(&self,slot:usize){
        if slot>=4{return;}
        unsafe{
            let valid=core::ptr::addr_of_mut!(TAB_PAGE_VALID).cast::<bool>().add(slot);
            valid.write(false);
            core::ptr::copy_nonoverlapping(self,core::ptr::addr_of_mut!(TAB_PAGES).cast::<Page>().add(slot),1);
            core::ptr::copy_nonoverlapping(core::ptr::addr_of!(PHOTOS),core::ptr::addr_of_mut!(TAB_PHOTOS).cast::<[Photo;BASE_IMAGES]>().add(slot),1);
            (*core::ptr::addr_of_mut!(TAB_EXTRA_PHOTOS))[slot]=(*core::ptr::addr_of!(EXTRA_PHOTOS)).clone();
            valid.write(true);
        }
    }
    pub fn cache_load(&mut self,slot:usize)->bool{
        if slot>=4{return false;}
        unsafe{
            if !core::ptr::addr_of!(TAB_PAGE_VALID).cast::<bool>().add(slot).read(){return false;}
            core::ptr::copy_nonoverlapping(core::ptr::addr_of!(TAB_PAGES).cast::<Page>().add(slot),self,1);
            core::ptr::copy_nonoverlapping(core::ptr::addr_of!(TAB_PHOTOS).cast::<[Photo;BASE_IMAGES]>().add(slot),core::ptr::addr_of_mut!(PHOTOS),1);
            *core::ptr::addr_of_mut!(EXTRA_PHOTOS)=(*core::ptr::addr_of!(TAB_EXTRA_PHOTOS))[slot].clone();
        }true
    }
    pub fn cache_move(from:usize,to:usize){
        if from>=4||to>=4||from==to{return;}
        unsafe{
            let flags=core::ptr::addr_of_mut!(TAB_PAGE_VALID).cast::<bool>();
            if !flags.add(from).read(){Self::cache_discard(to);return;}
            flags.add(to).write(false);
            core::ptr::copy_nonoverlapping(core::ptr::addr_of!(TAB_PAGES).cast::<Page>().add(from),core::ptr::addr_of_mut!(TAB_PAGES).cast::<Page>().add(to),1);
            core::ptr::copy_nonoverlapping(core::ptr::addr_of!(TAB_PHOTOS).cast::<[Photo;BASE_IMAGES]>().add(from),core::ptr::addr_of_mut!(TAB_PHOTOS).cast::<[Photo;BASE_IMAGES]>().add(to),1);
            let slots=&mut *core::ptr::addr_of_mut!(TAB_EXTRA_PHOTOS);
            slots[to]=core::mem::replace(&mut slots[from],empty_extras());
            flags.add(from).write(false);flags.add(to).write(true);
        }
    }
    pub fn cache_discard(slot:usize){
        if slot<4{unsafe{
            core::ptr::addr_of_mut!(TAB_PAGE_VALID).cast::<bool>().add(slot).write(false);
            (*core::ptr::addr_of_mut!(TAB_EXTRA_PHOTOS))[slot]=empty_extras();
        }}
    }
    fn intern_link(&mut self,l:Link)->u16{
        if l.len==0{return 0;}
        if l.len>l.url.len(){return 0;}
        if let Some(i)=self.links[..self.link_count].iter().position(|&(off,len)|usize::from(len)==l.len&&self.link_bytes[off as usize..off as usize+l.len]==l.url[..l.len]){return (i+1) as u16;}
        if self.link_count==PAGE_LINK_CAP||l.len>PAGE_URL_BYTES-self.link_used{crate::serial::line("H5K: BROWSER_PAGE_LINK_LIMIT");return 0;}
        let off=self.link_used;self.link_bytes[off..off+l.len].copy_from_slice(&l.url[..l.len]);self.link_used+=l.len;
        self.links[self.link_count]=(off as u32,l.len as u16);self.link_count+=1;self.link_count as u16
    }
    fn resolve_link(&self,id:u16)->Option<Link>{let i=usize::from(id).checked_sub(1)?;let &(off,len)=self.links[..self.link_count].get(i)?;let len=len as usize;let mut l=EMPTY_LINK;l.url[..len].copy_from_slice(self.link_bytes.get(off as usize..off as usize+len)?);l.len=len;Some(l)}
    pub fn title(&self)->&str{core::str::from_utf8(&self.title[..self.title_len]).unwrap_or("")}
    fn push(&mut self,b:&mut Block){if b.len>0&&trim(&b.buf[..b.len]).len()>0&&b.hidden{self.diag_hidden_dropped+=1;}if b.len>0&&(trim(&b.buf[..b.len]).len()>0||matches!(b.kind,3|4)||(b.kind==2&&b.image>0))&&!b.hidden&&self.count<MAX{if b.color.is_some()||b.bg.is_some(){self.styled+=1;}if b.kind==1&&self.diag_first_heading==usize::MAX{self.diag_first_heading=self.count;}self.blocks[self.count]=*b;self.count+=1;}*b=EMPTY;}
    fn text(&mut self,b:&mut Block,t:&[u8]){
        let mut i=0;while i<t.len()&&self.count<MAX{let mut ch=t[i];let mut step=1;if ch==b'&'{if let Some((v,n))=numeric_entity(&t[i..]){ch=v;step=n;}else{for(s,v)in[(b"&amp;".as_slice(),b'&'),(b"&lt;",b'<'),(b"&gt;",b'>'),(b"&quot;",b'"'),(b"&#39;",b'\''),(b"&nbsp;",b' '),(b"&copy;",b'c')]{if t[i..].starts_with(s){ch=v;step=s.len();break;}}}}
            if ch.is_ascii_whitespace(){ch=b' ';if b.len==0{b.space_before=true;i+=step;continue;}if b.buf[b.len-1]==b' '{i+=step;continue;}}
            if ch>=128{if let Some((v,n))=utf8_ascii(&t[i..]){ch=v;step=n;}else if ch&0xc0==0x80{i+=step;continue;}else{ch=2;}}
            // Tofu sentinels (1 wide / 2 narrow) pass through per glyph.
            if (ch>=32&&ch<127)||matches!(ch,1|2){if b.len==TEXT{
                // Break the 192-byte block at a word boundary, not
                // mid-word: the tail word moves to the continuation
                // block (Wikipedia "collabor/ated" across blocks).
                let mut next=*b;next.len=0;next.id_len=0;
                if let Some(pos)=b.buf[..b.len].iter().rposition(|c|*c==b' ').filter(|pos|*pos>TEXT/2){
                    let tail_len=b.len-pos-1;let mut tail=[0u8;TEXT];
                    tail[..tail_len].copy_from_slice(&b.buf[pos+1..b.len]);
                    b.len=pos;self.push(b);*b=next;
                    b.buf[..tail_len].copy_from_slice(&tail[..tail_len]);b.len=tail_len;
                }else{self.push(b);*b=next;}
            }b.buf[b.len]=ch;b.len+=1;}i+=step;
        }
    }
    pub fn parse(&mut self,src:&[u8]){self.parse_at(src,b"http://example.test/",&[]);}
    pub fn parse_at(&mut self,src:&[u8],base:&[u8],css:&[u8]){self.parse_at_width(src,base,css,1024);}

    // Cycle 3: root font-size for rem scaling. Bounded pre-scan of
    // html/:root rules in external + embedded CSS (last match wins);
    // % resolves against 16px, px/pt directly. Clamped 8..24.
    fn scan_root_px(css:&[u8],src:&[u8]){
        let mut root=16u32;
        for text in [css,src]{
            let mut i=0;
            while i<text.len(){
                let hit=[b"html".as_slice(),b":root"].iter().filter_map(|pat|{
                    text[i..].windows(pat.len()).position(|w|w.eq_ignore_ascii_case(pat)).map(|e|(e,pat.len()))
                }).min_by_key(|(e,_)|*e);
                let Some((e,n))=hit else{break;};
                let at=i+e+n;
                // Selector must be followed (after optional spaces) by { or ,
                let mut j=at;while j<text.len()&&text[j].is_ascii_whitespace(){j+=1;}
                if j<text.len()&&(text[j]==b'{'||text[j]==b','){
                    let end=text[j..].iter().position(|b|*b==b'}').map(|e|j+e).unwrap_or(text.len().min(j+512));
                    let body=&text[j..end.min(text.len())];
                    if let Some(f)=body.windows(9).position(|w|w.eq_ignore_ascii_case(b"font-size")){
                        if let Some(colon)=body[f..].iter().position(|b|*b==b':'){
                            let v=trim(&body[f+colon+1..]);
                            let v=&v[..v.iter().position(|b|matches!(b,b';'|b'}'|b'!')).unwrap_or(v.len())];
                            let v=trim(v);
                            if let Some(pct)=v.strip_suffix(b"%").and_then(dim){root=(16*pct as u32/100).clamp(8,24);}
                            else if let Some(n)=length(v){if n>0{root=(n as u32).clamp(8,24);}}
                        }
                    }
                }
                i=at;
            }
        }
        unsafe{*core::ptr::addr_of_mut!(ROOT_PX)=root;}
    }
    // Cycle 3: page background image (background-image:url cover).
    // Bounded: only rules whose selector targets body/html or a known
    // full-page background container, or that declare
    // background-size:cover, plus Bing's iotdUrl bootstrap variable
    // (labelled site extraction, like YouTube S1). Per-element
    // background images/sprites are not painted as page backgrounds.
    fn scan_page_bg(&mut self,css:&[u8],src:&[u8],base:&[u8]){
        let mut found:Option<Link>=None;
        for text in [css,src]{
            let mut i=0;
            while i<text.len()&&found.is_none(){
                let Some(e)=text[i..].windows(4).position(|w|w.eq_ignore_ascii_case(b"url("))else{break;};
                let at=i+e;
                // Rule context: text since previous } or { (bounded).
                let ctx_start=at.saturating_sub(600);
                let ctx=&text[ctx_start..at];
                let rule_start=ctx.iter().rposition(|b|*b==b'}').map(|r|ctx_start+r+1).unwrap_or(ctx_start);
                let rule=&text[rule_start..at];
                let selector=match rule.iter().rposition(|b|*b==b'{'){Some(b)=>&rule[..b],None=>&[][..]};
                let cover=rule.windows(19).any(|w|w.eq_ignore_ascii_case(b"background-size:cov"))
                    ||rule.windows(20).any(|w|w.eq_ignore_ascii_case(b"background-size: cov"));
                let page_rule=cover||[b"body".as_slice(),b"html",b"img_cont",b"bgdiv",b"hp_body",b"hp_top_cover"]
                    .iter().any(|pat|selector.windows(pat.len()).any(|w|w.eq_ignore_ascii_case(pat)));
                let bg_decl=rule.windows(10).any(|w|w.eq_ignore_ascii_case(b"background"));
                if page_rule&&bg_decl{
                    let rest=&text[at+4..];
                    let end=rest.iter().position(|b|*b==b')').unwrap_or(rest.len().min(512));
                    let raw=trim(&rest[..end.min(rest.len())]);
                    let raw=raw.strip_prefix(b"\"").and_then(|v|v.strip_suffix(b"\""))
                        .or_else(||raw.strip_prefix(b"'").and_then(|v|v.strip_suffix(b"'"))).unwrap_or(raw);
                    if !raw.is_empty()&&!raw.starts_with(b"data:"){
                        found=url(base,raw);
                    }
                }
                i=at+4;
            }
        }
        if found.is_none(){
            if let Some(e)=src.windows(7).position(|w|w.eq_ignore_ascii_case(b"iotdUrl")){
                let rest=&src[e..src.len().min(e+512)];
                if let Some(q)=rest.iter().position(|b|*b==b'"'||*b==b'\''){
                    let quote=rest[q];
                    if let Some(end)=rest[q+1..].iter().position(|b|*b==quote){
                        let raw=&rest[q+1..q+1+end];
                        if [b".jpg".as_slice(),b".webp",b".png",b".jpeg"].iter().any(|ext|raw.windows(ext.len()).any(|w|w.eq_ignore_ascii_case(ext))){
                            // AVIF decode is unsupported; Bing serves
                            // the same image as .jpg. WebP decodes
                            // natively (stage 5) and is kept as-is.
                            let mut owned=alloc::vec::Vec::from(raw);
                            for ext in [b".avif".as_slice()]{
                                if owned.len()>ext.len()&&owned[owned.len()-ext.len()..].eq_ignore_ascii_case(ext){
                                    owned.truncate(owned.len()-ext.len());
                                    owned.extend_from_slice(b".jpg");
                                }
                            }
                            found=url(base,&owned);
                        }
                    }
                }
            }
        }
        if let Some(l)=found{
            if let Some(i)=self.image_urls[..self.image_count].iter().position(|v|v.url[..v.len]==l.url[..l.len]){
                self.bg_image=(i+1)as u8;
            }else if self.image_count<image_cap(){
                self.image_urls[self.image_count]=l;self.image_count+=1;
                self.bg_image=self.image_count as u8;
            }
        }
    }
    pub fn parse_at_width(&mut self,src:&[u8],base_in:&[u8],css:&[u8],viewport:usize){
        self.clear();
        unsafe{(*core::ptr::addr_of_mut!(META_POLICIES)).clear();}
        // Stage 10 pre-scan: <meta http-equiv=content-security-policy>
        // and the first <base href> (base-uri policy checked).
        let mut base_owned:alloc::vec::Vec<u8>=alloc::vec::Vec::new();
        {
            let mut scan=0usize;let mut base_seen=false;
            while scan<src.len(){
                let Some(e)=src[scan..].iter().position(|v|*v==b'<')else{break;};scan+=e;
                let Some(e)=tag_end(&src[scan..])else{break;};
                let raw=trim(&src[scan+1..scan+e]);scan+=e+1;
                let n=raw.iter().position(|v|v.is_ascii_whitespace()||*v==b'/').unwrap_or(raw.len());
                let t=&raw[..n];let a=&raw[n..];
                if t.eq_ignore_ascii_case(b"meta")
                    &&attr(a,b"http-equiv").is_some_and(|v|v.eq_ignore_ascii_case(b"content-security-policy")){
                    if let Some(content)=attr(a,b"content"){
                        if let Some(pol)=crate::webpolicy::Policy::parse(content){
                            unsafe{let list=&mut *core::ptr::addr_of_mut!(META_POLICIES);
                                if list.len()<4{list.push(pol);}}
                            crate::serial::line("H5K: BROWSER_CSP_META");
                        }
                    }
                }
                if !base_seen&&t.eq_ignore_ascii_case(b"base"){
                    if let Some(href)=attr(a,b"href"){
                        base_seen=true;
                        if let Some(l)=url_raw(base_in,href){
                            if policy_allows(crate::webpolicy::Dest::Base,base_in,&l.url[..l.len],None){
                                base_owned=l.url[..l.len].to_vec();
                            }else{self.csp_blocked+=1;crate::serial::line("H5K: BROWSER_CSP_BLOCKED");}
                        }
                    }
                }
                if scan>65536{break;} // head content only, bounded
            }
        }
        let base:&[u8]=if base_owned.is_empty(){base_in}else{&base_owned};Self::scan_root_px(css,src);self.viewport=viewport;self.requires_js=src.windows(b"/httpservice/retry/enablejs".len()).any(|v|v.eq_ignore_ascii_case(b"/httpservice/retry/enablejs"));let mut extra=alloc::vec::Vec::new();let cap=rule_cap();let rules:&mut[Rule]=if cap>RULE_CAP&&extra.try_reserve_exact(cap).is_ok(){extra.resize(cap,EMPTY_RULE);&mut extra[..]}else{unsafe{&mut *core::ptr::addr_of_mut!(RULES)}};let mut nr=0;let mut deferred:CssVec<CssVec<u8>>=CssVec::new();let mut deferred_bytes=0usize;let mut diag=[0usize;4];let cleaned=without_comments(css);css_rules(&cleaned,rules,&mut nr,viewport,0,&mut deferred,&mut deferred_bytes,&mut diag);drop(cleaned);
        // Collect embedded stylesheet blocks and external stylesheet references.
        let mut scan=0;while scan<src.len(){crate::desktop::browser_poll();
            let Some(e)=src[scan..].iter().position(|v|*v==b'<')else{break;};scan+=e;if src[scan..].starts_with(b"<!--"){if let Some(end)=src[scan+4..].windows(3).position(|v|v==b"-->"){scan+=end+7;continue;}break;}
            let Some(e)=tag_end(&src[scan..])else{break;};let raw=trim(&src[scan+1..scan+e]);scan+=e+1;
            let n=raw.iter().position(|v|v.is_ascii_whitespace()||*v==b'/').unwrap_or(raw.len());let t=&raw[..n];let a=&raw[n..];
            if raw.starts_with(b"!--"){if let Some(e)=src[scan..].windows(3).position(|v|v==b"-->"){scan+=e+3;}continue;}
            if t.eq_ignore_ascii_case(b"template")||t.eq_ignore_ascii_case(b"noscript"){
                let stop=if t.eq_ignore_ascii_case(b"template"){b"</template".as_slice()}else{b"</noscript".as_slice()};
                if let Some(end)=src[scan..].windows(stop.len()).position(|v|v.eq_ignore_ascii_case(stop)){scan+=end;continue;}break;
            }
            if t.eq_ignore_ascii_case(b"script")||t.eq_ignore_ascii_case(b"style"){
                let stop=if t.eq_ignore_ascii_case(b"style"){b"</style".as_slice()}else{b"</script".as_slice()};
                let Some(end)=src[scan..].windows(stop.len()).position(|v|v.eq_ignore_ascii_case(stop))else{break;};
                if t.eq_ignore_ascii_case(b"style"){
                    let hash=inline_hash(&src[scan..scan+end]);
                    if crate::webpolicy::allows_inline_all(&policies(),crate::webpolicy::Dest::Style,attr(a,b"nonce"),Some(&hash)){
                        let cleaned=without_comments(&src[scan..scan+end]);css_rules(&cleaned,rules,&mut nr,viewport,0,&mut deferred,&mut deferred_bytes,&mut diag);
                    }else{self.csp_blocked+=1;crate::serial::line("H5K: BROWSER_CSP_BLOCKED");}
                }scan+=end;continue;
            }
            if t.eq_ignore_ascii_case(b"link")&&self.stylesheet_count<css_link_cap()&&attr(a,b"rel").is_some_and(|v|v.split(|c|c.is_ascii_whitespace()).any(|x|x.eq_ignore_ascii_case(b"stylesheet")))&&attr(a,b"media").map_or(true,|v|trim(v).is_empty()||media_applies(v,viewport)){
                if let Some(h)=attr(a,b"href"){if let Some(l)=subresource_url(base,h,crate::webpolicy::Dest::Style,attr(a,b"nonce")){if !self.stylesheets[..self.stylesheet_count].iter().any(|v|v.url[..v.len]==l.url[..l.len]){self.stylesheets[self.stylesheet_count]=l;self.stylesheet_count+=1;}}else{self.csp_blocked+=1;crate::serial::line("H5K: BROWSER_STYLESHEET_URL_REJECTED");}}
            }
        }
        self.css_rules=nr;self.diag_dropped_selector=diag[0];self.diag_dropped_at=diag[1];self.diag_dropped_decl=diag[2];self.diag_rule_cap_dropped=diag[3];
        // Source-order key makes the in-place O(n log n) sort stable in cascade semantics.
        rules[..nr].sort_unstable_by_key(|r|(r.important,r.spec,r.order));
        let mut p=0;let mut b=EMPTY;let mut skip=0u8;let mut active=0u16;
        let dom=unsafe{&mut *core::ptr::addr_of_mut!(coreweb::DOM)};dom.clear();let mut parents=[0usize;coreweb::DEPTH];// Allocate the fixed-depth cascade scratch in the heap, not on the shared kernel stack.
        let mut computed=alloc::vec::Vec::new();if computed.try_reserve_exact(coreweb::DEPTH).is_err(){self.truncated=true;return;}computed.resize(coreweb::DEPTH,EMPTY);let mut variable_scopes:CssVec<CssVars>=CssVec::new();variable_scopes.resize_with(coreweb::DEPTH,CssVars::new);let mut tags=[(0usize,0usize);coreweb::DEPTH];let mut depth=1usize;let mut overflow=0usize;let mut in_form=false;let mut submit=false;let mut placeholders=0usize;let mut picture_source:Option<Link>=None;
        while p<src.len()&&self.count<MAX{crate::desktop::browser_poll();
            if src[p]!=b'<'{let e=src[p..].iter().position(|v|*v==b'<').unwrap_or(src.len()-p);if skip==0&&overflow==0{if e>0&&src[p..p+e].iter().any(|v|!v.is_ascii_whitespace()){let _=dom.append(parents[depth-1],p,e,true);}b.link=active;if !b.hidden{self.text(&mut b,&src[p..p+e]);}else if src[p..p+e].iter().any(|v|!v.is_ascii_whitespace()){self.diag_hidden_dropped+=1;}}else if skip==4{let t=trim(&src[p..p+e]);let n=t.len().min(96);self.title[..n].copy_from_slice(&t[..n]);self.title_len=n;}p+=e;continue;}
            if src[p..].starts_with(b"<!--"){if let Some(e)=src[p+4..].windows(3).position(|v|v==b"-->"){p+=e+7;continue;}break;}
            let Some(e)=tag_end(&src[p..])else{break;};let start=p;let raw=trim(&src[p+1..p+e]);p+=e+1;
            let closing=raw.first()==Some(&b'/');let t=if closing{trim(&raw[1..])}else{raw};let n=t.iter().position(|v|v.is_ascii_whitespace()||*v==b'/').unwrap_or(t.len());let tag=&t[..n];let a=&t[n..];
            let group=if tag.eq_ignore_ascii_case(b"script"){1}else if tag.eq_ignore_ascii_case(b"style"){2}else if tag.eq_ignore_ascii_case(b"head"){3}else if tag.eq_ignore_ascii_case(b"title"){4}else{0};
            if matches!(group,1|2)&&!closing{if group==1{self.scripts+=1;}let stop=if group==1{b"</script".as_slice()}else{b"</style".as_slice()};if let Some(e)=src[p..].windows(stop.len()).position(|v|v.eq_ignore_ascii_case(stop)){let pos=p+e;if let Some(end)=tag_end(&src[pos..]){p=pos+end+1;continue;}}break;}
            if skip==3&&group==4&&!closing{skip=4;continue;}if skip==4&&group==4&&closing{skip=3;continue;}if skip!=0{if group==skip&&closing{skip=0;}continue;}if group!=0&&!closing{if group==1{self.scripts+=1;}skip=group;continue;}
            if tag.is_empty()||tag[0]==b'!'{continue;}
            if !closing&&(tag.eq_ignore_ascii_case(b"template")||tag.eq_ignore_ascii_case(b"noscript"))&&!raw.ends_with(b"/"){
                self.push(&mut b);self.diag_hidden_dropped+=1;
                let stop=if tag.eq_ignore_ascii_case(b"template"){b"</template".as_slice()}else{b"</noscript".as_slice()};
                if let Some(e)=src[p..].windows(stop.len()).position(|v|v.eq_ignore_ascii_case(stop)){let at=p+e;if let Some(end)=tag_end(&src[at..]){p=at+end+1;continue;}}
                break;
            }
            let void=coreweb::void_tag(tag)||raw.ends_with(b"/");
            if overflow>0{if closing{overflow-=1;}else if !void{overflow=overflow.saturating_add(1);}continue;}
            let heading=[b"h1".as_slice(),b"h2",b"h3",b"h4"].iter().any(|v|tag.eq_ignore_ascii_case(v));
            // Each element contributes a bounded box to the current flow renderer.
            if closing{
                if tag.eq_ignore_ascii_case(b"picture"){picture_source=None;}
                if tag.eq_ignore_ascii_case(b"form")&&in_form{self.push(&mut b);if self.form.ready&&!submit{let mut btn=EMPTY;btn.kind=4;btn.align=computed[depth-1].align;btn.width_px=180;btn.flow=computed[depth-1].flow;btn.anc_bg=computed[depth-1].bg.or(computed[depth-1].anc_bg);self.text(&mut btn,b"Search / Submit");self.push(&mut btn);}in_form=false;}
                let found=(1..depth).rev().find(|&i|{let(s,n)=tags[i];src[s..s+n].eq_ignore_ascii_case(tag)});
                if let Some(i)=found{self.push(&mut b);let node=computed[i];if placeholders<96&&node.id_len>0&&!node.hidden&&self.count<MAX&&!self.blocks[..self.count].iter().any(|v|v.id_len>0&&v.node==node.node){self.blocks[self.count]=node;self.count+=1;placeholders+=1;}depth=i;b=computed[depth-1];active=b.link;}continue;
            }
            if depth>=coreweb::DEPTH&&!void{self.push(&mut b);overflow=1;continue;}
            // Keep each source element with explicit parent/child/sibling relationships.
            let node=dom.append(parents[depth-1],start,p-start,false).unwrap_or(parents[depth-1]);
            let mut next=computed[depth-1];next.len=0;next.id_len=0;next.image=0;next.node=node as u16;next.padding=0;next.margin=if inline_tag(tag){computed[depth-1].margin}else{0};next.pad_v=0;next.mar_v=0;next.align_items=0;next.display=None;next.align_set=false;next.declared=0;next.flex_column=false;next.flex_wrap=false;next.dir_set=false;next.wrap_set=false;next.grow_set=false;next.basis_set=false;next.inline_display=false;next.layout=0;next.columns=0;next.tracks=[0;4];next.gap=0;next.width_px=0;next.width_pct=0;next.max_px=0;next.max_pct=0;next.auto_margin=false;next.min_h=0;next.abs_pos=false;next.fixed_pos=false;next.rel_pos=false;next.pos_x=0;next.pos_y=0;next.pos_flags=0;next.z=0;next.min_px=0;next.clip_hidden=false;next.indent_hidden=false;next.opacity_zero=false;next.border_w=0;next.border_color=None;next.radius=0;next.shadow=false;next.justify=0;next.anc_bg={let par=&computed[depth-1];let lum=|c:Color|(299*c[0]as i32+587*c[1]as i32+114*c[2]as i32)/1000;
                // A gradient fading to a much lighter stop (Wikipedia
                // body, Bing top cover) must not flood rows with its
                // dark first stop; the band colour is the light end.
                match par.bg{Some(c)if c!=[255,255,255]=>match par.bg2{Some(c2)if lum(c2)>lum(c)+24=>if c2==[255,255,255]{par.anc_bg}else{Some(c2)},_=>Some(c)},_=>par.anc_bg.or(par.bg)}};
            // Ancestor band geometry: a coloured ancestor with a declared
            // width/max-width (HN 85% table) paints only that span; a
            // full-bleed hero (no width cap) paints the whole row.
            if computed[depth-1].bg.is_some_and(|c|c!=[255,255,255])&&computed[depth-1].declared&BG!=0{
                // Only a declared width on the element that declares
                // the background bounds the band (HN table width=85%).
                // An intermediate column that merely inherits the
                // hero colour (GOV.UK 66% search column inside the
                // full-bleed blue masthead) must not shrink the band
                // to its own width: that was the hero white notch.
                let par=&computed[depth-1];
                next.anc_w=if par.width_px>0{par.width_px}
                    else if par.width_pct>0&&par.width_pct<100{((if par.cont_w>0{par.cont_w as usize}else{self.viewport})*par.width_pct as usize/100)as u16}
                    else if par.anc_w>0{par.anc_w}else{0};
                next.anc_center=par.auto_margin||par.align==1||par.anc_center;
            }else{next.anc_w=computed[depth-1].anc_w;next.anc_center=computed[depth-1].anc_center;}next.neg_offset=false;next.video=false;next.canvas=false;next.media=0;next.space_before=false;next.pack_justify=computed[depth-1].justify;next.button=tag.eq_ignore_ascii_case(b"button");if !void&&!inline_tag(tag){next.flow=node as u16;}let parent=computed[depth-1];if parent.layout==1||parent.layout==2{
                if parent.group!=0&&parent.group!=parent.node{
                    // PIXEL12: parent.group is the container the
                    // parent itself sits in; every layout ancestor
                    // re-pushes it, so duplicates wasted the group
                    // depth and real card grids (nested 4+ layout
                    // levels on AJ/CBC/BBC) lost their container.
                    // Dedupe by id+item; when full, evict the
                    // outermost 1-column wrapper, else the outermost.
                    let g=LayoutGroup{id:parent.group,item:parent.item,cols:parent.group_cols,tracks:parent.group_tracks,gap:parent.group_gap,justify:parent.group_justify,max_w:parent.group_max,center:parent.group_center,align:parent.group_align,off:parent.group_off,wrap:parent.group_wrap,basis_px:parent.basis_px,basis_pct:parent.basis_pct,grow:parent.flex_grow,colspan:parent.colspan};
                    let len=next.outer_len as usize;
                    if !next.outer[..len].iter().any(|v|v.id==g.id&&v.item==g.item){
                        if len<next.outer.len(){next.outer[len]=g;next.outer_len+=1;}
                        else{let evict=next.outer[..len].iter().position(|v|v.cols<2).unwrap_or(0);
                            for i in evict..len-1{next.outer[i]=next.outer[i+1];}
                            next.outer[len-1]=g;}
                    }
                }
                next.group=parent.node;next.item=node as u16;next.group_cols=if parent.layout==2{if parent.columns==0{2}else{parent.columns.min(4)}}else if parent.flex_column{1}else{FLOW_CELLS as u8};next.group_tracks=if parent.layout==2{parent.tracks}else{[0;4]};next.group_gap=parent.gap;next.group_justify=parent.justify;next.group_align=parent.align_items;next.group_max=container_cap(&parent,self.viewport);next.group_center=parent.auto_margin;next.group_off=parent.off_x.saturating_add(parent.padding as u16);next.group_wrap=parent.flex_wrap;next.basis_group=parent.node;next.basis_px=0;next.basis_pct=0;next.flex_grow=0;next.colspan=0;}
            self.push(&mut b);
            if heading||tag.eq_ignore_ascii_case(b"strong"){next.kind=1;}
            // UA heading sizes (h1 2em .. h4 1em); author CSS wins via merge.
            if heading{next.font_px=if tag.eq_ignore_ascii_case(b"h1"){32}else if tag.eq_ignore_ascii_case(b"h2"){24}else if tag.eq_ignore_ascii_case(b"h3"){19}else{16};
                next.mar_v=if tag.eq_ignore_ascii_case(b"h1"){12}else if tag.eq_ignore_ascii_case(b"h2"){10}else{8};}
            // Cycle 3 presentational attributes + table semantics.
            // Applied before the CSS cascade so author CSS wins.
            // Table cells reset inherited text-align (HN <center>
            // centred every story); align attr/CSS may re-set it.
            if [b"table".as_slice(),b"tr",b"td",b"th",b"thead",b"tbody",b"tfoot"].iter().any(|t|tag.eq_ignore_ascii_case(t)){next.align=0;next.align_set=false;}
            if tag.eq_ignore_ascii_case(b"center"){next.align=1;}
            if let Some(v)=attr(a,b"align"){
                if v.eq_ignore_ascii_case(b"center"){next.align=1;if tag.eq_ignore_ascii_case(b"table"){next.auto_margin=true;}}
                else if v.eq_ignore_ascii_case(b"right"){next.align=2;}
                else if v.eq_ignore_ascii_case(b"left"){next.align=0;}
            }
            if let Some(c)=attr(a,b"bgcolor").and_then(rgb){next.bg=Some(c);next.bg2=None;next.declared|=BG;}
            if tag.eq_ignore_ascii_case(b"tr"){next.layout=1;}
            if tag.eq_ignore_ascii_case(b"th"){next.font_bold=Some(true);next.align=1;}
            if tag.eq_ignore_ascii_case(b"table")&&computed[depth-1].align==1{next.auto_margin=true;}
            if [b"table".as_slice(),b"td",b"th"].iter().any(|t|tag.eq_ignore_ascii_case(t)){
                if let Some(v)=attr(a,b"width"){
                    if let Some(pct)=v.strip_suffix(b"%").and_then(dim){next.width_pct=pct.min(100)as u8;}
                    else if let Some(n)=dim(v){next.width_px=n;}
                }
            }
            if let Some(n)=attr(a,b"colspan").and_then(dim){next.colspan=n.clamp(1,12)as u8;}
            if tag.eq_ignore_ascii_case(b"font"){
                if let Some(c)=attr(a,b"color").and_then(rgb){next.color=Some(c);}
                if let Some(n)=attr(a,b"size").and_then(dim){next.font_px=match n{1=>10,2=>13,3=>16,4=>18,5=>24,6=>32,_=>36};}
            }
            if tag.eq_ignore_ascii_case(b"a"){next.link=attr(a,b"href").and_then(|v|url(base,v)).map_or(0,|l|self.intern_link(l));}
            // Match once; custom properties inherit and cascade before normal declarations.
            let mut matched=CssVec::new();
            for (i,rule) in rules[..nr].iter().enumerate(){if selector_match(&rule.selector[..rule.len],tag,a,src,dom,node){matched.push(i);}}
            let mut vars=variable_scopes[depth-1].clone();
            for important in [false,true]{
                for &i in &matched{let rule=&rules[i];if rule.important==important&&rule.deferred>0{css_var_declarations(&mut vars,&deferred[rule.deferred as usize-1],important);}}
                if let Some(v)=attr(a,b"style"){if policies().iter().all(|pol|pol.allows_inline_attr(crate::webpolicy::Dest::Style)){css_var_declarations(&mut vars,v,important);}}
            }
            resolve_css_vars(&mut vars);
            // Author normal, inline normal, author important, inline important.
            for important in [false,true]{
                for &i in &matched{let rule=&rules[i];if rule.important!=important{continue;}
                    if rule.deferred>0{let mut st=EMPTY;style(&mut st,&deferred[rule.deferred as usize-1],important,Some(&vars));merge_style(&mut next,&st);}
                    else{merge_style(&mut next,&rule.style);}
                }
                if let Some(v)=attr(a,b"style"){if policies().iter().all(|pol|pol.allows_inline_attr(crate::webpolicy::Dest::Style)){let mut st=EMPTY;style(&mut st,v,important,Some(&vars));merge_style(&mut next,&st);}}
            }
            if next.layout==1&&next.flex_column{next.layout=3;}if next.layout==4{next.layout=parent.layout;next.columns=parent.columns;next.tracks=parent.tracks;next.gap=parent.gap;next.flex_column=parent.flex_column;next.flow=parent.flow;}else if next.inline_display{next.flow=parent.flow;}else if next.display==Some(true)&&!void{next.flow=if inline_tag(tag)&&next.layout==0&&(parent.float_pack||parent.inline_display){parent.flow}else{node as u16};}
            if let Some(v)=attr(a,b"id"){let n=v.len().min(32);next.id[..n].copy_from_slice(&v[..n]);next.id_len=n;}
            // Cosmetic ad hiding (general, token-based to avoid false
            // positives like "header"/"shadow"): class/id tokens that
            // are exactly ad markers hide the element subtree root.
            {
                let ad_token=|v:&[u8]|v.split(|c|matches!(c,b' '|b'-'|b'_'|b'\t')).any(|t|
                    [b"ad".as_slice(),b"ads",b"advert",b"advertisement",b"adslot",b"adbanner",b"sponsored",b"taboola",b"outbrain"].iter().any(|m|t.eq_ignore_ascii_case(m)));
                if attr(a,b"class").is_some_and(ad_token)||attr(a,b"id").is_some_and(ad_token){
                    next.gone=true;next.hidden=true;
                }
            }
            // aria-hidden affects accessibility, not visual display. An ancestor display:none cannot be overridden by a descendant.
            // Batch 5: visually-hidden (.sr-only) detection no longer requires
            // position:absolute: a clip alone, or a declared 1px width with a
            // declared <=1px height/min-height, is gone. Width/height must be
            // declared on this element (unset is 0/auto, not <=1).
            {
                // Containing-block geometry (pixel burn-down): every
                // element carries its containing width (cont_w), its
                // effective width (max_px) and its absolute left offset
                // (off_x). A centred container (margin:auto + declared
                // width/max-width: GOV.UK 960px, HN 85% table, Bing
                // 596px search, example 26em body) offsets its whole
                // subtree once; descendants inherit that offset instead
                // of each re-centring its own narrower box (which put
                // the GOV.UK logo in the middle of its flex-grow cell
                // and the search column at 66% of the viewport).
                // Nested tables/containers propagate eff width through
                // max_px, so an inner table at width:100% still caps
                // at the outer 85%.
                let parent=&computed[depth-1];
                let containing=if parent.max_px>0{(parent.max_px as usize).saturating_sub(2*parent.padding as usize).max(40)}else{self.viewport};
                let mut eff=containing;
                for n in [next.width_px as usize,next.max_px as usize]{if n>0{eff=eff.min(n);}}
                for pct in [next.width_pct,next.max_pct]{if pct>0&&pct<100{eff=eff.min(containing*pct as usize/100);}}
                if next.min_px>0{eff=eff.max((next.min_px as usize).min(containing));}
                next.cont_w=containing.min(65535) as u16;
                // <center> centres block children too (HN 85% table):
                // parent align==1 without align_set is the center
                // element, not CSS text-align (which would not centre
                // a block box). Declared width only, so full-width
                // children keep offset 0.
                let centre=if eff<containing&&(next.auto_margin||(parent.align==1&&!parent.align_set&&(next.width_px>0||next.width_pct>0&&next.width_pct<100||next.max_px>0||next.max_pct>0&&next.max_pct<100))){(containing-eff)/2}else{0};
                next.off_x=(parent.off_x as usize+parent.padding as usize+centre).min(65535) as u16;
                next.max_px=eff.min(65535) as u16;
            }
            if tag.eq_ignore_ascii_case(b"html")||tag.eq_ignore_ascii_case(b"body"){if let Some(c)=next.bg{self.page_bg=Some(c);}}
            // Body margin/padding is the page inset (UA default 8px when
            // the author declares no body margin: HN; explicit 0: GOV.UK/
            // Wikipedia/Bing; padding 25vh/2em: example.com).
            if tag.eq_ignore_ascii_case(b"body"){
                let declared_margin=next.declared&MARGIN!=0;
                self.inset_x=(if declared_margin{next.margin as u16}else{8})+next.padding as u16;
                self.inset_top=(if declared_margin{next.mar_v as u16}else{8})+next.pad_v as u16;
                if next.auto_margin{self.inset_x=next.padding as u16;}
            }
            next.gone=next.gone||computed[depth-1].gone||next.display==Some(false)||attr(a,b"hidden").is_some()||next.clip_hidden||(next.abs_pos&&next.neg_offset)||(next.width_px==1&&next.min_h<=1&&next.declared&HEIGHT!=0)||(tag.eq_ignore_ascii_case(b"img")&&attr(a,b"width").and_then(dim).is_some_and(|n|n<=1)&&attr(a,b"height").and_then(dim).is_some_and(|n|n<=1));next.hidden=next.gone||next.vis_hidden||next.opacity_zero;
            // Sprite/background-image icon: element with declared small
            // geometry and a background url (Wikipedia mw-ui icons, Bing
            // tool icons) becomes an image block; paint crops the sheet
            // by background-position. Large backgrounds stay page/hero art.
            if !next.hidden&&!void&&matches!(next.width_px,8..=64)&&matches!(next.min_h,8..=64)
                &&!tag.eq_ignore_ascii_case(b"img")&&!tag.eq_ignore_ascii_case(b"svg"){
                let mut bg_url:Option<alloc::vec::Vec<u8>>=None;
                let scan_decl=|decl:&[u8],out:&mut Option<alloc::vec::Vec<u8>>|{
                    if let Some(at)=decl.windows(4).position(|w|w.eq_ignore_ascii_case(b"url(")){
                        let rest=&decl[at+4..];let end=rest.iter().position(|c|*c==b')').unwrap_or(rest.len());
                        let raw=trim(&rest[..end]);
                        let raw=raw.strip_prefix(b"\"").and_then(|v|v.strip_suffix(b"\""))
                            .or_else(||raw.strip_prefix(b"'").and_then(|v|v.strip_suffix(b"'"))).unwrap_or(raw);
                        if !raw.is_empty()&&raw.len()<=512{*out=Some(raw.to_vec());}
                    }
                };
                for &i in &matched{let rule=&rules[i];if rule.deferred>0{scan_decl(&deferred[rule.deferred as usize-1],&mut bg_url);}}
                if let Some(v)=attr(a,b"style"){scan_decl(v,&mut bg_url);}
                if let Some(raw)=bg_url{
                    if let Some(l)=subresource_url(base,&raw,crate::webpolicy::Dest::Img,None){
                        let mut pic=next;pic.kind=2;
                        if let Some(i)=self.image_urls[..self.image_count].iter().position(|v|v.url[..v.len]==l.url[..l.len]){pic.image=(i+1)as u8;}
                        else if self.image_count<image_cap(){self.image_urls[self.image_count]=l;self.image_count+=1;pic.image=self.image_count as u8;}
                        if pic.image>0{self.images+=1;pic.buf[0]=b' ';pic.len=1;self.push(&mut pic);}
                    }
                }
            }
            if tag.eq_ignore_ascii_case(b"form")&&!self.form.ready&&!in_form&&!next.hidden{
                let method=attr(a,b"method").unwrap_or(b"get");let action=match attr(a,b"action"){None|Some(b"")=>url_raw(base,base),Some(v)=>url_raw(base,v)};
                if method.eq_ignore_ascii_case(b"get")||method.eq_ignore_ascii_case(b"post"){if let Some(l)=action{
                    // Stage 10: form-action CSP + mixed content. An
                    // http form on an https page is blocked unless
                    // upgrade-insecure-requests rewrites it.
                    let pol=policies();
                    let mixed=crate::webpolicy::mixed_content(base,&l.url[..l.len],crate::webpolicy::Dest::Form,&pol);
                    let l=match mixed{
                        crate::webpolicy::Mixed::Upgrade=>crate::webpolicy::upgraded(&l.url[..l.len])
                            .filter(|up|up.len()<=crate::http::URL_CAP)
                            .map(|up|{let mut o=EMPTY_LINK;o.url[..up.len()].copy_from_slice(&up);o.len=up.len();o}),
                        crate::webpolicy::Mixed::Allow=>Some(l),
                        crate::webpolicy::Mixed::Block=>None,
                    };
                    if let Some(l)=l{
                        if !crate::webpolicy::allows_all(&pol,crate::webpolicy::Dest::Form,base,&l.url[..l.len],None){
                            self.csp_blocked+=1;crate::serial::line("H5K: BROWSER_CSP_BLOCKED");
                        }else if coreweb::same_origin(base,&l.url[..l.len])||(base.starts_with(b"https://")&&l.url[..l.len].starts_with(b"https://")){self.form=Form::new();self.form.action=l;self.form.post=method.eq_ignore_ascii_case(b"post");in_form=true;submit=false;}
                    }else{self.csp_blocked+=1;crate::serial::line("H5K: BROWSER_MIXED_BLOCKED");}
                }}
            }
            if tag.eq_ignore_ascii_case(b"input")&&in_form&&attr(a,b"type").is_some_and(|v|v.eq_ignore_ascii_case(b"hidden")){
                if let Some(n)=attr(a,b"name"){self.form.add_hidden(n,attr(a,b"value").unwrap_or(&[]));}
            }
            if tag.eq_ignore_ascii_case(b"input")&&in_form&&attr(a,b"type").is_some_and(|v|v.eq_ignore_ascii_case(b"submit"))&&next.hidden{submit=true;}
            if (tag.eq_ignore_ascii_case(b"input")||tag.eq_ignore_ascii_case(b"textarea"))&&in_form&&!next.hidden&&attr(a,b"disabled").is_none()&&attr(a,b"readonly").is_none(){
                let typ=if tag.eq_ignore_ascii_case(b"textarea"){b"text".as_slice()}else{attr(a,b"type").unwrap_or(b"text")};
                if !self.form.ready&&[b"text".as_slice(),b"search",b"email",b"password",b"tel",b"url",b"number"].iter().any(|t|typ.eq_ignore_ascii_case(t)){
                    if let Some(n)=attr(a,b"name"){if !n.is_empty()&&n.len()<=48&&n.iter().all(|v|v.is_ascii_alphanumeric()||matches!(*v,b'_'|b'-')){self.form.name[..n.len()].copy_from_slice(n);self.form.name_len=n.len();self.form.ready=true;if let Some(v)=attr(a,b"value"){for &byte in v{self.form.input(byte);}}let mut field=next;field.kind=3;
                        if field.width_px==0&&field.width_pct==0{if let Some(n)=attr(a,b"size").and_then(dim).filter(|n|(1..=80).contains(n)){field.width_px=n*8+16;}}
                        // Batch 5: no invented placeholder. A single-space
                        // sentinel keeps the blank field in layout/hit-testing
                        // (len-0 blocks are skipped); it paints blank.
                        match attr(a,b"placeholder").filter(|v|!trim(v).is_empty()){Some(v)=>self.text(&mut field,v),None=>{field.buf[0]=b' ';field.len=1;}}
                        self.push(&mut field);}}
                }else if typ.eq_ignore_ascii_case(b"submit")&&self.form.ready&&!submit{let mut btn=next;btn.kind=4;self.text(&mut btn,attr(a,b"value").filter(|v|!v.is_empty()).unwrap_or(b"Submit"));self.push(&mut btn);submit=true;}
            }
            if tag.eq_ignore_ascii_case(b"textarea"){if let Some(e)=src[p..].windows(10).position(|v|v.eq_ignore_ascii_case(b"</textarea")){let at=p+e;if let Some(end)=tag_end(&src[at..]){p=at+end+1;}}b=computed[depth-1];active=b.link;continue;}
            if tag.eq_ignore_ascii_case(b"button")&&in_form&&next.hidden&&attr(a,b"type").map_or(true,|v|v.eq_ignore_ascii_case(b"submit")){submit=true;}
            if tag.eq_ignore_ascii_case(b"button")&&in_form&&self.form.ready&&!submit&&!next.hidden&&attr(a,b"type").map_or(true,|v|v.eq_ignore_ascii_case(b"submit")){next.kind=4;submit=true;}
            if tag.eq_ignore_ascii_case(b"source")&&picture_source.is_none(){
                // <picture> source selection: first candidate whose type
                // this engine decodes (webp/png/jpeg/gif/svg) and whose
                // media matches wins over the img src/srcset.
                let supported=attr(a,b"type").map_or(true,|t|{
                    let t=trim(t.split(|c|*c==b';').next().unwrap_or(t));
                    [b"image/webp".as_slice(),b"image/png",b"image/jpeg",b"image/gif",b"image/svg+xml",b"image/bmp"].iter().any(|m|t.eq_ignore_ascii_case(m))
                });
                if supported&&attr(a,b"media").map_or(true,|v|trim(v).is_empty()||media_applies(v,self.viewport)){
                    picture_source=attr(a,b"srcset").and_then(|v|srcset_url(base,v)).or_else(||attr(a,b"src").and_then(|v|subresource_url(base,v,crate::webpolicy::Dest::Img,None)));
                }
            }
            if tag.eq_ignore_ascii_case(b"img"){
                let mut pic=next;pic.kind=2;if pic.width_px==0&&pic.width_pct==0{pic.width_px=attr(a,b"width").and_then(dim).unwrap_or(0); }if !pic.hidden{self.images+=1;
                // Lazy-load pattern: a data: placeholder src yields
                // to data-src (the real image), as before stage 10
                // when data: URLs were rejected outright.
                let src_candidate=attr(a,b"src").filter(|v|{
                    !v.windows(11).any(|w|w.eq_ignore_ascii_case(b"placeholder"))
                    &&!(v.starts_with(b"data:")&&attr(a,b"data-src").is_some())
                });
                let candidate=picture_source.take()
                    .or_else(||attr(a,b"srcset").and_then(|v|srcset_url(base,v)))
                    .or_else(||src_candidate.and_then(|v|subresource_url(base,v,crate::webpolicy::Dest::Img,None)))
                    .or_else(||attr(a,b"data-src").and_then(|v|subresource_url(base,v,crate::webpolicy::Dest::Img,None)));
                if candidate.is_none()&&(attr(a,b"src").is_some()||attr(a,b"srcset").is_some()){
                    self.csp_blocked+=1;
                }
                if let Some(l)=candidate{
                    // Share exact URL resources within this document. Each element
                    // still owns its layout/alt/link; only network and decoded pixels are shared.
                    if let Some(i)=self.image_urls[..self.image_count].iter().position(|v|v.url[..v.len]==l.url[..l.len]){pic.image=(i+1)as u8;}
                    else if self.image_count<image_cap(){self.image_urls[self.image_count]=l;self.image_count+=1;pic.image=self.image_count as u8;}
                }if pic.aspect_w==0{let w=attr(a,b"width").and_then(dim).unwrap_or(0);let h=attr(a,b"height").and_then(dim).unwrap_or(0);if w>0&&h>0{pic.aspect_w=w.min(2048)as u16;pic.aspect_h=h.min(2048)as u16;}else if pic.image>0{pic.aspect_w=16;pic.aspect_h=9;}}
                self.text(&mut pic,b"[Image] ");if let Some(v)=attr(a,b"alt"){self.text(&mut pic,v);}self.push(&mut pic);}
            }
            if tag.eq_ignore_ascii_case(b"video")||tag.eq_ignore_ascii_case(b"audio"){
                // Stage 9 media element: poster/placeholder + play
                // badge, media URL recorded for demux/metadata and
                // progressive MJPEG frames (desktop media queue).
                // H.264/AAC/VP9/Opus have no decoder: metadata and
                // an honest label, never fake playback.
                let is_video=tag.eq_ignore_ascii_case(b"video");
                let mut pic=next;pic.kind=2;pic.video=is_video;
                if pic.width_px==0&&pic.width_pct==0{pic.width_px=attr(a,b"width").and_then(dim).unwrap_or(0);}
                // Source: src attribute, else first <source src> child.
                let mut media_src=attr(a,b"src").and_then(|v|subresource_url(base,v,crate::webpolicy::Dest::Media,None));
                if media_src.is_none()&&!void{
                    let stop=if is_video{b"</video".as_slice()}else{b"</audio".as_slice()};
                    let inner_end=src[p..].windows(stop.len()).position(|v|v.eq_ignore_ascii_case(stop)).map_or(src.len(),|e|p+e);
                    let inner=&src[p..inner_end];
                    let mut q=0usize;
                    while q<inner.len(){
                        let Some(e)=inner[q..].iter().position(|v|*v==b'<')else{break;};q+=e;
                        let Some(e)=tag_end(&inner[q..])else{break;};
                        let raw=trim(&inner[q+1..q+e]);q+=e+1;
                        let n=raw.iter().position(|v|v.is_ascii_whitespace()||*v==b'/').unwrap_or(raw.len());
                        if raw[..n].eq_ignore_ascii_case(b"source"){
                            if let Some(v)=attr(&raw[n..],b"src"){
                                media_src=subresource_url(base,v,crate::webpolicy::Dest::Media,None);
                                if media_src.is_some(){break;}
                            }
                        }
                    }
                }
                if !pic.hidden{
                    self.images+=1;
                    if let Some(l)=media_src{
                        if self.media_count<self.media_urls.len(){
                            self.media_urls[self.media_count]=l;
                            // bit0 autoplay, bit1 loop, bit2 muted
                            self.media_flags[self.media_count]=
                                (attr(a,b"autoplay").is_some()as u8)
                                |((attr(a,b"loop").is_some()as u8)<<1)
                                |((attr(a,b"muted").is_some()as u8)<<2);
                            self.media_count+=1;
                            pic.media=self.media_count as u8;
                        }
                    }
                    if is_video{
                        if let Some(l)=attr(a,b"poster").and_then(|v|subresource_url(base,v,crate::webpolicy::Dest::Img,None)){
                            if let Some(i)=self.image_urls[..self.image_count].iter().position(|v|v.url[..v.len]==l.url[..l.len]){pic.image=(i+1)as u8;}
                            else if self.image_count<image_cap(){self.image_urls[self.image_count]=l;self.image_count+=1;pic.image=self.image_count as u8;}
                        }
                        if pic.image==0&&pic.min_h<180{pic.min_h=180;}
                    }else if pic.min_h<40{pic.min_h=40;}
                    self.text(&mut pic,if is_video{b"[Video] ".as_slice()}else{b"[Audio] ".as_slice()});
                    if let Some(v)=attr(a,b"aria-label").or_else(||attr(a,b"title")){self.text(&mut pic,v);}
                    self.push(&mut pic);
                }
                // Fallback content inside media elements is not rendered.
                if !void{
                    let stop=if is_video{b"</video".as_slice()}else{b"</audio".as_slice()};
                    if let Some(e)=src[p..].windows(stop.len()).position(|v|v.eq_ignore_ascii_case(stop)){let at=p+e;if let Some(end)=tag_end(&src[at..]){p=at+end+1;}}
                }
                b=computed[depth-1];active=b.link;continue;
            }
            if tag.eq_ignore_ascii_case(b"canvas"){
                // Stage 7 canvas: image block with a URL-less slot;
                // JS 2D ops rasterise into it on DOM sync.
                let mut pic=next;pic.kind=2;pic.canvas=true;
                let cw=attr(a,b"width").and_then(dim).filter(|n|*n>0).unwrap_or(300);
                let ch=attr(a,b"height").and_then(dim).filter(|n|*n>0).unwrap_or(150);
                if pic.width_px==0&&pic.width_pct==0{pic.width_px=cw.min(1024);}
                if pic.min_h==0{pic.min_h=ch.min(600);}
                pic.aspect_w=cw;pic.aspect_h=ch;
                if !pic.hidden{
                    self.canvas_count+=1;
                    if self.image_count<image_cap(){
                        let slot=self.image_count;
                        self.image_urls[slot]=EMPTY_LINK;self.image_count+=1;pic.image=(slot+1)as u8;
                    }
                    self.text(&mut pic,b"[Canvas] ");
                    if let Some(v)=attr(a,b"aria-label").or_else(||attr(a,b"title")){self.text(&mut pic,v);}
                    self.push(&mut pic);
                }
                if !void{
                    if let Some(e)=src[p..].windows(8).position(|v|v.eq_ignore_ascii_case(b"</canvas")){let at=p+e;if let Some(end)=tag_end(&src[at..]){p=at+end+1;}}
                }
                b=computed[depth-1];active=b.link;continue;
            }
            if tag.eq_ignore_ascii_case(b"svg"){
                // Inline SVG (batch 3): capture the subtree (first </svg>
                // closes; nested svg is a bounded-subset limitation) and
                // rasterise it as an image block in place. The slot carries
                // no URL, so the desktop image queue skips fetching it.
                let inner_end=if void{p}else{src[p..].windows(5).position(|v|v.eq_ignore_ascii_case(b"</svg")).map_or(src.len(),|e|p+e)};
                let doc=&src[start..inner_end];
                let mut pic=next;pic.kind=2;
                let mut want_w=if pic.width_px>0{pic.width_px as usize}
                    else if pic.width_pct>0&&pic.width_pct<100{self.viewport*pic.width_pct as usize/100}
                    else if pic.width_pct>=100{0}
                    else{attr(a,b"width").and_then(dim).unwrap_or(0)as usize};
                if pic.max_px>0&&want_w>0{want_w=want_w.min(pic.max_px as usize);}
                if pic.max_pct>0&&want_w>0{want_w=want_w.min(self.viewport*pic.max_pct as usize/100);}
                let want_h=if pic.min_h>0{pic.min_h as usize}else{attr(a,b"height").and_then(dim).unwrap_or(0)as usize};
                let title=attr(a,b"aria-label").filter(|v|!trim(v).is_empty()).or_else(||svg_title(doc));
                let mut rendered=false;
                if !pic.hidden{
                    self.images+=1;
                    if self.image_count<image_cap(){
                        let slot=self.image_count;
                        self.image_urls[slot]=EMPTY_LINK;self.image_count+=1;pic.image=(slot+1)as u8;
                        unsafe{let fills=&mut *core::ptr::addr_of_mut!(SVG_FILLS);let mut fn_=0usize;
                            for rule in &rules[..nr]{let sel=trim(&rule.selector[..rule.len]);
                                // Single class or descendant ending in a class
                                // (.logo .top_l{fill:...}).
                                let cls=sel.rsplit(|c|matches!(c,b' '|b'>'|b'+'|b'~')).next().unwrap_or(sel);
                                if cls.len()>1&&cls[0]==b'.'&&cls[1..].iter().all(|c|ident(*c))&&rule.style.color.is_some()&&fn_<32{
                                    let name=&cls[1..];let n=name.len().min(32);
                                    fills[fn_].0[..n].copy_from_slice(&name[..n]);fills[fn_].1=n;fills[fn_].2=rule.style.color.unwrap();fn_+=1;
                                }}
                            *core::ptr::addr_of_mut!(SVG_FILLS_LEN)=fn_;}
                        if let Some((w,h,px))=svg_rasterize(doc,want_w,want_h,pic.anc_bg.or(pic.bg).unwrap_or([255,255,255]),pic.color.unwrap_or([0,0,0])){
                            rendered=self.store_photo(slot,w,h,&px);
                            if pic.width_px==0&&pic.width_pct==0{pic.width_px=w as u16;}
                        }
                    }
                    if rendered&&computed[depth-1].button&&pic.image>0{
                        // Icon inside a button (GOV.UK search submit):
                        // attach to the button block; control paint
                        // centres it instead of stacking a second row.
                        if b.len>0{b.image=pic.image;}
                        else if self.count>0{let last=&mut self.blocks[self.count-1];if last.button||last.kind==4{last.image=pic.image;}}
                    }else if rendered||title.is_some(){
                        self.text(&mut pic,b"[Image] ");
                        if let Some(v)=title{self.text(&mut pic,v);}
                        self.push(&mut pic);
                    }
                }
                if !void{
                    p=if inner_end<src.len(){tag_end(&src[inner_end..]).map_or(src.len(),|end|inner_end+end+1)}else{src.len()};
                }
                b=computed[depth-1];active=b.link;continue;
            }
            if !void{
                tags[depth]=(tag.as_ptr() as usize-src.as_ptr() as usize,tag.len());parents[depth]=node;computed[depth]=next;variable_scopes[depth]=vars;depth+=1;b=next;active=b.link;
                // Grid/flex items are blockified: no list marker
                // (a marker block also sorted ahead of ordered card
                // media, CI #374 PIXEL8).
                if tag.eq_ignore_ascii_case(b"li")&&!next.list_none&&next.item==0{self.text(&mut b,b"- ");}
            }else{if tag.eq_ignore_ascii_case(b"br"){computed[depth-1].brk=computed[depth-1].brk.wrapping_add(1);}b=computed[depth-1];active=b.link;}

        }
        self.push(&mut b);self.dom_nodes=dom.len.saturating_sub(1);self.truncated=dom.truncated||p<src.len();
        // BBC373: card DOM order is headline-first for accessibility,
        // visual order comes from CSS order/grid-row on the media and
        // text containers. Stable-sort each grid/flex item's blocks by
        // the inherited ord so image precedes headline in the card.
        {let mut i=0;while i<self.count{let item=self.blocks[i].item;if item==0{i+=1;continue;}let mut j=i+1;while j<self.count&&self.blocks[j].item==item{j+=1;}
            if self.blocks[i..j].iter().any(|v|v.ord!=0){self.blocks[i..j].sort_by_key(|v|v.ord);}
            else if (2..=4).contains(&self.blocks[i].group_cols){
                // Card pattern (grid item, one image after a heading):
                // media leads the card visually even when DOM/areas
                // put the headline first and no order is parsed.
                let imgs:alloc::vec::Vec<usize>=(i..j).filter(|&k|self.blocks[k].kind==2&&self.blocks[k].len>0).collect();
                if imgs.len()==1&&imgs[0]>i&&(i..imgs[0]).any(|k|self.blocks[k].kind==1){
                    let img=self.blocks[imgs[0]];self.blocks.copy_within(i..imgs[0],i+1);self.blocks[i]=img;
                }
            }
            i=j;}}
        self.scan_page_bg(css,src,base);
        self.youtube_extract(src,base);
        self.empty_document=self.count==0;
        let complete_doc=src.windows(7).any(|w|w.eq_ignore_ascii_case(b"</body>"))||src.windows(7).any(|w|w.eq_ignore_ascii_case(b"</html>"));
        if (self.empty_document&&complete_doc)||self.requires_js{let mut notice=EMPTY;notice.kind=1;self.text(&mut notice,if self.requires_js{b"Website requires JavaScript".as_slice()}else{b"No visible content in this response".as_slice()});self.push(&mut notice);let mut detail=EMPTY;self.text(&mut detail,if self.requires_js{b"The server returned a JavaScript interstitial, not search results. Website browser APIs may be incomplete.".as_slice()}else{b"HTML received, but no supported visible content was found in the completed document.".as_slice()});self.push(&mut detail);}
    }

    // YouTube stage S1 (site-specific, labelled): the watch/home DOM is
    // custom elements hydrated from ytInitialData / ytInitialPlayerResponse
    // JSON, which the JS wall never reaches. Extract bounded
    // title/thumbnail/related entries natively so the page is readable
    // with poster thumbnails and working watch links. This is NOT video
    // playback and does not claim the YouTube app works.
    fn youtube_extract(&mut self,src:&[u8],base:&[u8]){
        let host_ok=base.windows(11).any(|w|w.eq_ignore_ascii_case(b"youtube.com"));
        if !host_ok{return;}
        fn json_str(src:&[u8],from:usize,pat:&[u8],window:usize)->Option<alloc::vec::Vec<u8>>{
            let end=(from+window).min(src.len());
            let at=src[from..end].windows(pat.len()).position(|w|w==pat)?+from+pat.len();
            let mut out=alloc::vec::Vec::new();let mut i=at;
            while i<src.len()&&out.len()<180{
                match src[i]{
                    b'"'=>break,
                    b'\\'=>{
                        i+=1;if i>=src.len(){break;}
                        match src[i]{
                            b'n'|b't'|b'r'=>out.push(b' '),
                            b'u'=>{
                                if i+4<src.len(){
                                    let hex=&src[i+1..i+5];
                                    let mut cp=0u32;let mut ok=true;
                                    for &h in hex{match (h as char).to_digit(16){Some(d)=>cp=cp*16+d,None=>ok=false}}
                                    if ok{out.push(ascii_codepoint(cp));}
                                    i+=4;
                                }
                            }
                            c=>out.push(c),
                        }
                        i+=1;
                    }
                    c=>{out.push(c);i+=1;}
                }
            }
            let t=trim(&out).to_vec();
            if t.is_empty(){None}else{Some(t)}
        }
        let mut made:alloc::vec::Vec<Block>=alloc::vec::Vec::new();
        let mut seen:alloc::vec::Vec<[u8;11]>=alloc::vec::Vec::new();
        // Watch page: og:title / og:image poster first.
        let is_watch=base.windows(6).any(|w|w==b"/watch");
        if is_watch{
            if let Some(title)=json_str(src,0,b"\"videoDetails\":{\"videoId\":\"",64).and_then(|_|None::<alloc::vec::Vec<u8>>).or_else(||{
                // og:title meta content
                let at=src.windows(8).position(|w|w.eq_ignore_ascii_case(b"og:title"))?;
                json_str(src,at,b"content=\"",256)
            }){
                let mut h=EMPTY;h.kind=1;h.font_px=24;
                self.text(&mut h,&title);made.push(h);
                let mut note=EMPTY;
                self.text(&mut note,b"[Video] Poster and related videos below. Playback is not yet supported in Hi5Browser.");
                made.push(note);
            }
        }
        let mut pos=0usize;
        while made.len()<52&&pos<src.len(){
            let Some(rel)=src[pos..].windows(11).position(|w|w==b"\"videoId\":\"")else{break;};
            let at=pos+rel+11;pos=at;
            if at+11>src.len(){break;}
            let id=&src[at..at+11];
            if !id.iter().all(|c|c.is_ascii_alphanumeric()||matches!(*c,b'-'|b'_')){continue;}
            let mut key=[0u8;11];key.copy_from_slice(id);
            if seen.contains(&key){continue;}
            // Renderer-context gate: bare videoId mentions (menus,
            // concert/event shelves, "hide" actions) produced junk
            // titles in cycle 3. Require a video renderer or a
            // thumbnail object near the id.
            let ctx_from=at.saturating_sub(400);
            let ctx=&src[ctx_from..(at+2500).min(src.len())];
            let renderer=ctx.windows(13).any(|w|w==b"videoRenderer")||ctx.windows(20).any(|w|w==b"compactVideoRenderer")||ctx.windows(11).any(|w|w==b"\"thumbnail\"");
            if !renderer{continue;}
            // Watch page: skip the main video in the related list.
            if is_watch{
                if let Some(vp)=base.windows(2).position(|w|w==b"v="){
                    if base.get(vp+2..vp+13)==Some(id){seen.push(key);continue;}
                }
            }
            // Title near this id (renderer objects put title after id).
            let title=json_str(src,at,b"\"title\":{\"runs\":[{\"text\":\"",3000)
                .or_else(||json_str(src,at,b"\"title\":{\"simpleText\":\"",3000))
                .or_else(||json_str(src,at,b"\"title\":\"",1200));
            let Some(title)=title else{continue;};
            if title.len()<3{continue;}
            // Reject UI-action / shelf labels mistaken for titles.
            if [b"Hide".as_slice(),b"Show more",b"You may also like",b"Nearest event"].iter().any(|j|title.starts_with(j)){continue;}
            seen.push(key);
            let mut watch=alloc::vec::Vec::new();
            watch.extend_from_slice(b"https://www.youtube.com/watch?v=");
            watch.extend_from_slice(id);
            let link=url(base,&watch).map_or(0,|l|self.intern_link(l));
            // Thumbnail: i.ytimg.com URL near the id, else canonical.
            let thumb=json_str(src,at,b"\"url\":\"https://i.ytimg.com/",3000)
                .map(|rest|{let mut u=alloc::vec::Vec::new();u.extend_from_slice(b"https://i.ytimg.com/");u.extend_from_slice(&rest);u})
                .unwrap_or_else(||{let mut u=alloc::vec::Vec::new();u.extend_from_slice(b"https://i.ytimg.com/vi/");u.extend_from_slice(id);u.extend_from_slice(b"/mqdefault.jpg");u});
            let mut pic=EMPTY;pic.kind=2;pic.video=true;pic.link=link;pic.width_px=320;pic.min_h=180;pic.color=Some([0,0,0]);pic.bg=Some([255,255,255]);
            if let Some(l)=url(base,&thumb){
                if let Some(i)=self.image_urls[..self.image_count].iter().position(|v|v.url[..v.len]==l.url[..l.len]){pic.image=(i+1)as u8;}
                else if self.image_count<image_cap(){self.image_urls[self.image_count]=l;self.image_count+=1;pic.image=self.image_count as u8;}
            }
            self.images+=1;
            self.text(&mut pic,b"[Video] ");
            self.text(&mut pic,&title);
            made.push(pic);
            let mut h=EMPTY;h.kind=1;h.font_px=18;h.link=link;h.color=Some([0,0,0]);h.bg=Some([255,255,255]);
            self.text(&mut h,&title);
            made.push(h);
            // Channel / views / duration metadata when present.
            let chan=json_str(src,at,b"\"ownerText\":{\"runs\":[{\"text\":\"",4000)
                .or_else(||json_str(src,at,b"\"shortBylineText\":{\"runs\":[{\"text\":\"",4000))
                .or_else(||json_str(src,at,b"\"longBylineText\":{\"runs\":[{\"text\":\"",4000));
            let views=json_str(src,at,b"\"viewCountText\":{\"simpleText\":\"",4000)
                .or_else(||json_str(src,at,b"\"shortViewCountText\":{\"simpleText\":\"",4000));
            let dur=json_str(src,at,b"\"lengthText\":{\"simpleText\":\"",4000);
            if chan.is_some()||views.is_some()||dur.is_some(){
                let mut meta=EMPTY;meta.color=Some([80,80,80]);meta.bg=Some([255,255,255]);
                let mut first=true;
                for part in [chan,views,dur].into_iter().flatten(){
                    if !first{self.text(&mut meta,b" - ");}
                    first=false;self.text(&mut meta,&part);
                }
                made.push(meta);
            }
        }
        // Lockup schema (current home/search/related): ID is
        // "contentId", title is lockupMetadataViewModel.title.content,
        // thumbnail may precede the ID. Legacy videoRenderer loop
        // above misses these entirely (cycle-3 home extracted 0).
        let mut lpos=0usize;
        while made.len()<52&&lpos<src.len(){
            let Some(rel)=src[lpos..].windows(13).position(|w|w==b"\"contentId\":\"")else{break;};
            let at=lpos+rel+13;lpos=at;
            if at+11>src.len(){break;}
            let id=&src[at..at+11];
            if !id.iter().all(|c|c.is_ascii_alphanumeric()||matches!(*c,b'-'|b'_')){continue;}
            let mut key=[0u8;11];key.copy_from_slice(id);
            if seen.contains(&key){continue;}
            if is_watch{
                if let Some(vp)=base.windows(2).position(|w|w==b"v="){
                    if base.get(vp+2..vp+13)==Some(id){seen.push(key);continue;}
                }
            }
            let title=json_str(src,at,b"\"title\":{\"content\":\"",3000)
                .or_else(||json_str(src,at,b"\"lockupMetadataViewModel\":{\"title\":{\"content\":\"",4000));
            let Some(title)=title else{continue;};
            if title.len()<3{continue;}
            if [b"Hide".as_slice(),b"Show more",b"You may also like",b"Nearest event"].iter().any(|j|title.starts_with(j)){continue;}
            seen.push(key);
            let mut watch=alloc::vec::Vec::new();
            watch.extend_from_slice(b"https://www.youtube.com/watch?v=");
            watch.extend_from_slice(id);
            let link=url(base,&watch).map_or(0,|l|self.intern_link(l));
            let mut thumb=alloc::vec::Vec::new();
            thumb.extend_from_slice(b"https://i.ytimg.com/vi/");
            thumb.extend_from_slice(id);
            thumb.extend_from_slice(b"/mqdefault.jpg");
            let mut pic=EMPTY;pic.kind=2;pic.video=true;pic.link=link;pic.width_px=320;pic.min_h=180;pic.color=Some([0,0,0]);pic.bg=Some([255,255,255]);
            if let Some(l)=url(base,&thumb){
                if let Some(i)=self.image_urls[..self.image_count].iter().position(|v|v.url[..v.len]==l.url[..l.len]){pic.image=(i+1)as u8;}
                else if self.image_count<image_cap(){self.image_urls[self.image_count]=l;self.image_count+=1;pic.image=self.image_count as u8;}
            }
            self.images+=1;
            self.text(&mut pic,b"[Video] ");
            self.text(&mut pic,&title);
            made.push(pic);
            let mut h=EMPTY;h.kind=1;h.font_px=18;h.link=link;h.color=Some([0,0,0]);h.bg=Some([255,255,255]);
            self.text(&mut h,&title);
            made.push(h);
        }
        if !is_watch&&made.len()<4{
            let mut h=EMPTY;h.kind=1;h.font_px=24;h.color=Some([0,0,0]);h.bg=Some([255,255,255]);
            self.text(&mut h,b"YouTube");made.insert(0,h);
            let mut note=EMPTY;note.color=Some([0,0,0]);note.bg=Some([255,255,255]);
            self.text(&mut note,b"[Video] YouTube sent no home feed to this client (no cookies/consent yet). Use search: youtube.com/results?search_query=... or open a watch link. Playback not yet supported.");
            made.insert(1,note);
        }
        if made.is_empty(){return;}
        crate::serial::metric("H5K: BROWSER_YOUTUBE_EXTRACTED=",seen.len() as u64);
        // Insert after any leading nav blocks (cap 4) so content is
        // above the fold; shift existing blocks down.
        let at=0;
        let n=made.len().min(MAX-self.count);
        if n==0{return;}
        let mut i=self.count;
        while i>at{self.blocks[i+n-1]=self.blocks[i-1];i-=1;}
        for (j,b) in made.into_iter().take(n).enumerate(){self.blocks[at+j]=b;}
        self.count+=n;
    }
    // Deliberately tiny, opt-in textContent assignment subset. No eval, loops,
    // functions, networking, native calls, HTML injection or external scripts.
    pub fn literal_update(&mut self,src:&[u8])->usize{
        let mut p=0;let mut changed=0;
        while p<src.len()&&changed<16{
            let Some(i)=src[p..].windows(8).position(|v|v.eq_ignore_ascii_case(b"<script>"))else{break;};p+=i+8;
            let Some(e)=src[p..].windows(9).position(|v|v.eq_ignore_ascii_case(b"</script>"))else{break;};
            let s=trim(&src[p..p+e]);p+=e+9;
            let Some(s)=s.strip_prefix(b"document.getElementById(")else{continue;};
            let Some((id,rest))=literal(s)else{continue;};let Some(rest)=trim(rest).strip_prefix(b").textContent")else{continue;};
            let Some(rest)=trim(rest).strip_prefix(b"=")else{continue;};let mut value=[0u8;TEXT];let Some(n)=string_expression(trim(rest),&mut value)else{continue;};if id.len()>32||n==0{continue;}
            if let Some(b)=self.blocks[..self.count].iter_mut().find(|b|b.id_len==id.len()&&&b.id[..b.id_len]==id){b.buf[..n].copy_from_slice(&value[..n]);b.len=n;changed+=1;}
        }changed
    }

    pub fn run_js(&mut self,src:&[u8],base:&[u8],ram_mib:u64,mut fetch:impl FnMut(&Link)->Option<alloc::vec::Vec<u8>>)->Result<(JsReport,Option<LivePage>),&'static str>{
        match self.begin_js(src,base,ram_mib)?{
            Err(report)=>Ok((report,None)),
            Ok(mut pending)=>loop{
                match self.step_js(&mut pending,src,base,ram_mib,&mut fetch)?{
                    JsStep::Pending=>{},
                    // No image stage in this synchronous path: resume at once.
                    JsStep::AwaitingImages=>pending.resume_after_images(),
                    JsStep::Done(r,live)=>return Ok((r,live)),
                }
            }
        }
    }
    pub fn begin_js(&mut self,src:&[u8],base:&[u8],ram_mib:u64)->Result<Result<PendingJs,JsReport>,&'static str>{
        use alloc::vec::Vec;
        let mut snippets=alloc::vec::Vec::new();let cap=crate::webjs::script_candidates();snippets.try_reserve_exact(cap).map_err(|_|"script list allocation")?;snippets.resize(cap,(0usize,0usize,EMPTY_LINK,0u8));let mut script_count=0usize;let mut pos=0usize;let mut report=JsReport::default();
        while pos<src.len()&&script_count<snippets.len(){
            let Some(i)=src[pos..].iter().position(|b|*b==b'<')else{break;};pos+=i;
            if src[pos..].starts_with(b"<!--"){if let Some(end)=src[pos+4..].windows(3).position(|v|v==b"-->"){pos+=end+7;continue;}break;}
            let Some(e)=tag_end(&src[pos..])else{break;};let raw=trim(&src[pos+1..pos+e]);pos+=e+1;
            let k=raw.iter().position(|b|b.is_ascii_whitespace()||*b==b'/').unwrap_or(raw.len());let tag=&raw[..k];
            if tag.eq_ignore_ascii_case(b"style"){if let Some(end)=src[pos..].windows(7).position(|v|v.eq_ignore_ascii_case(b"</style")){pos+=end;continue;}break;}
            if tag.eq_ignore_ascii_case(b"template")||tag.eq_ignore_ascii_case(b"noscript"){
                let stop=if tag.eq_ignore_ascii_case(b"template"){b"</template".as_slice()}else{b"</noscript".as_slice()};
                if let Some(end)=src[pos..].windows(stop.len()).position(|v|v.eq_ignore_ascii_case(stop)){pos+=end;continue;}break;
            }
            if !tag.eq_ignore_ascii_case(b"script"){continue;}
            let Some(end)=src[pos..].windows(8).position(|v|v.eq_ignore_ascii_case(b"</script"))else{break;};
            let a=&raw[k..];let module=attr(a,b"type").is_some_and(|v|v.eq_ignore_ascii_case(b"module"));let classic=attr(a,b"type").map_or(true,|v|[b"".as_slice(),b"text/javascript",b"application/javascript"].iter().any(|t|v.eq_ignore_ascii_case(t)));
            // defer/async only apply to external classics; async wins if both.
            let kind=if module{3}else if attr(a,b"src").is_some()&&attr(a,b"async").is_some(){2}else if attr(a,b"src").is_some()&&attr(a,b"defer").is_some(){1}else{0};
            if classic||module{
                if classic&&attr(a,b"nomodule").is_some(){report.skipped+=1;}
                else if let Some(href)=attr(a,b"src"){
                    // Integrity-bearing resources require an SRI verifier; credentials are never sent.
                    if attr(a,b"integrity").is_some()||attr(a,b"crossorigin").is_some_and(|v|v.eq_ignore_ascii_case(b"use-credentials")){report.skipped+=1;}
                    else if let Some(l)=subresource_url(base,href,crate::webpolicy::Dest::Script,attr(a,b"nonce")).filter(|l|coreweb::script_allowed(base,&l.url[..l.len])){snippets[script_count]=(0,0,l,kind);script_count+=1;}else{report.skipped+=1;crate::serial::line("H5K: BROWSER_CSP_BLOCKED");}
                }else if end>0{
                    if end>crate::webjs::source_cap(){report.skipped+=1;}
                    else if !crate::webpolicy::allows_inline_all(&policies(),crate::webpolicy::Dest::Script,attr(a,b"nonce"),Some(&inline_hash(&src[pos..pos+end]))){
                        report.skipped+=1;crate::serial::line("H5K: BROWSER_CSP_BLOCKED");
                    }else{snippets[script_count]=(pos,end,EMPTY_LINK,kind);script_count+=1;}
                }
            }
            pos+=end;
        }
        if script_count==snippets.len()&&pos<src.len(){report.skipped+=1;}if script_count==0{return Ok(Err(report));}
        let mut session=crate::webjs::Session::for_page(ram_mib,snippets[..script_count].iter().any(|s|s.3==3))?;
        let mut bootstrap=Vec::with_capacity(8192);
        bootstrap.extend_from_slice(br#"globalThis.window=globalThis;globalThis.self=globalThis;
globalThis.Node=class Node{};globalThis.Element=class Element extends Node{};globalThis.HTMLElement=class HTMLElement extends Element{};
globalThis.HTMLScriptElement=class HTMLScriptElement extends HTMLElement{};globalThis.HTMLInputElement=class HTMLInputElement extends HTMLElement{};
globalThis.HTMLButtonElement=class HTMLButtonElement extends HTMLElement{};globalThis.HTMLAnchorElement=class HTMLAnchorElement extends HTMLElement{};
globalThis.HTMLImageElement=class HTMLImageElement extends HTMLElement{};globalThis.Image=class Image extends HTMLImageElement{};
const __h5nodes=Object.create(null),__h5bound=[],__h5added=[],__h5events=[],__h5tree=[];
let __h5eventErrors=0;
const __h5origin=Date.now();let __h5lastNow=0;
// Guest UTC is anchored to boot time and the 100 Hz PIT; expose reduced precision.
globalThis.performance={timeOrigin:__h5origin,now(){return __h5lastNow=Math.max(__h5lastNow,Date.now()-__h5origin);}};
const __h5tokens=s=>String(s).trim().split(/\s+/).filter(Boolean);
const __h5validateToken=v=>{v=String(v);if(!v||/\s/.test(v))throw new TypeError('Invalid class token');return v;};
const __h5make=(id,text,tag='',classes='')=>{const listeners={};const attributes=Object.create(null);if(id)attributes.id=id;if(classes)attributes.class=classes;return {id,tagName:tag.toUpperCase(),nodeType:1,textContent:text,onclick:null,get className(){return attributes.class||''},set className(v){attributes.class=String(v)},getAttribute(k){k=String(k).toLowerCase();return Object.prototype.hasOwnProperty.call(attributes,k)?attributes[k]:null},hasAttribute(k){return this.getAttribute(k)!==null},hasAttributes(){return Object.keys(attributes).length!==0},getAttributeNames(){return Object.keys(attributes)},toggleAttribute(k,force){k=String(k).toLowerCase();if(!/^[a-z_][a-z0-9_.:-]*$/.test(k))throw new TypeError('Invalid attribute name');const has=this.hasAttribute(k),on=arguments.length>1?Boolean(force):!has;if(on&&!has)this.setAttribute(k,'');if(!on&&has)this.removeAttribute(k);return on},matches(s){if(typeof s!=='string'||s.length>4096)return false;return s.split(',').some(q=>__h5compile(q)(this))},setAttribute(k,v){k=String(k).toLowerCase();attributes[k]=String(v);if(k==='id')this.id=String(v)},removeAttribute(k){k=String(k).toLowerCase();delete attributes[k];if(k==='id')this.id=''},get classList(){const node=this;const read=()=>__h5tokens(node.className);const write=a=>{node.className=a.join(' ')};return {contains(v){return read().includes(__h5validateToken(v))},add(...v){v=v.map(__h5validateToken);write([...new Set(read().concat(v))])},remove(...v){v=v.map(__h5validateToken);write(read().filter(t=>!v.includes(t)))},toggle(v,force){v=__h5validateToken(v);const a=read(),has=a.includes(v),on=arguments.length>1?Boolean(force):!has;if(on&&!has)a.push(v);else if(!on&&has)a.splice(a.indexOf(v),1);write(a);return on},replace(oldToken,newToken){oldToken=__h5validateToken(oldToken);newToken=__h5validateToken(newToken);const a=read(),i=a.indexOf(oldToken);if(i<0)return false;if(oldToken!==newToken){if(a.includes(newToken))a.splice(i,1);else a[i]=newToken;write(a)}return true},item(i){return read()[i]??null},get value(){return node.className},set value(v){node.className=String(v)},get length(){return read().length}}},addEventListener(t,f){t=String(t);if(typeof f!=='function')return;const a=listeners[t]||(listeners[t]=[]);if(a.length<16&&!a.includes(f))a.push(f)},removeEventListener(t,f){const a=listeners[String(t)];if(a){const i=a.indexOf(f);if(i>=0)a.splice(i,1)}},__listeners:listeners,__click(){let handled=false;const e={type:'click',target:this,currentTarget:this,defaultPrevented:false,preventDefault(){this.defaultPrevented=true}};if(typeof this.onclick==='function'){handled=true;this.onclick.call(this,e)}for(const f of (listeners.click||[]).slice()){handled=true;f.call(this,e)}return handled}}};
// Compile each supported selector once, rather than repeatedly parsing it for every node.
const __h5compound=s=>{s=s.trim();if(!s||s.length>4096)return n=>false;let attrs=[];const at=s.indexOf('[');if(at>=0){let rest=s.slice(at);s=s.slice(0,at);while(rest){if(attrs.length>=8)return n=>false;const a=/^\[([a-zA-Z_][a-zA-Z0-9_.:-]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([a-zA-Z0-9_-]+)))?\]/.exec(rest);if(!a)return n=>false;attrs.push([a[1],a[2]??a[3]??a[4]]);rest=rest.slice(a[0].length);}}if(!s||s==='*')return n=>attrs.every(([k,v])=>v===undefined?n.hasAttribute(k):n.getAttribute(k)===v);const m=/^([a-zA-Z][a-zA-Z0-9_-]*)?(#[a-zA-Z0-9_-]+)?(\.[a-zA-Z0-9_-]+)*$/.exec(s);if(!m)return n=>false;const tag=m[1]?.toUpperCase(),id=m[2]?.slice(1),classes=s.split('.').slice(1);return n=>(!tag||n.tagName===tag)&&(!id||n.id===id)&&(!classes.length||classes.every(c=>__h5tokens(n.className).includes(c)))&&attrs.every(([k,v])=>v===undefined?n.hasAttribute(k):n.getAttribute(k)===v)};
// Bounded structural selectors over the actual parsed source hierarchy.
const __h5compile=s=>{
 s=s.trim();if(!s||s.length>4096)return n=>false;
 if(s.includes('[')||!/[>\s]/.test(s))return __h5compound(s);
 const parts=s.replace(/>/g,' > ').split(/\s+/).filter(Boolean),tests=[],direct=[];
 let child=false;
 for(const part of parts){if(part==='>'){if(!tests.length||child)return n=>false;child=true;continue;}
 if(tests.length>=8)return n=>false;tests.push(__h5compound(part));direct.push(child);child=false;}
 if(child||!tests.length)return n=>false;
 return node=>{if(!tests[tests.length-1](node))return false;let n=node;
 for(let i=tests.length-2;i>=0;i--){n=n.parentElement;if(direct[i+1]){if(!n||!tests[i](n))return false;}else{let guard=0;while(n&&!tests[i](n)&&guard++<64)n=n.parentElement;if(!n||guard>64)return false;}}return true;};
};
const __h5strip=h=>String(h).replace(/<script[\s\S]*?<\/script>/gi,' ').replace(/<style[\s\S]*?<\/style>/gi,' ').replace(/<[^>]*>/g,' ').replace(/&amp;/g,'&').replace(/&lt;/g,'<').replace(/&gt;/g,'>').replace(/&quot;/g,'"').replace(/&#39;|&apos;/g,"'").replace(/&nbsp;/g,' ').replace(/\s+/g,' ').trim();
// Bounded HTML fragment parse for insertAdjacentHTML: each top-level
// element becomes its own added node (example.com inserts six
// translation paragraphs plus a heading; merging them into the target
// text truncated at the block cap and lost the heading entirely).
const __h5fragment=html=>{
 const out=[];const re=/<([a-zA-Z][a-zA-Z0-9-]*)((?:\s[^>]*)?)>([\s\S]*?)<\/\1\s*>/g;let m;
 while((m=re.exec(String(html)))!==null&&out.length<8){
  const tag=m[1].toUpperCase();if(tag==='SCRIPT'||tag==='STYLE')continue;
  const text=__h5strip(m[3]);if(!text)continue;
  const attr=(name)=>{const a=new RegExp(name+"\\s*=\\s*(?:\"([^\"]*)\"|'([^']*)'|([^\\s>]+))",'i').exec(m[2]||'');return a?(a[1]??a[2]??a[3]??''):'';};
  const n=__h5decorate(__h5make(attr('id'),text,tag,attr('class')));
  const lang=attr('lang');if(lang){n.setAttribute('lang',lang);n.lang=lang;}
  const href=attr('href');if(href)n.setAttribute('href',href);
  n.__h5frag=1;out.push(n);
 }
 return out;
};
const __h5style=()=>{const s={};const key=k=>String(k).replace(/-([a-z])/g,(_,c)=>c.toUpperCase());s.setProperty=(k,v)=>{s[key(k)]=String(v)};s.getPropertyValue=k=>s[key(k)]||'';s.removeProperty=k=>{const old=s[key(k)]||'';delete s[key(k)];return old};Object.defineProperty(s,'cssText',{get(){return Object.keys(s).filter(k=>typeof s[k]==='string').map(k=>k+':'+s[k]).join(';')},set(v){for(const d of String(v).split(';')){const i=d.indexOf(':');if(i>0)s.setProperty(d.slice(0,i).trim(),d.slice(i+1).trim())}}});return s};
const __h5decorate=n=>{
 if(Object.prototype.hasOwnProperty.call(n,'children'))return n;
 try{Object.setPrototypeOf(n,({SCRIPT:HTMLScriptElement,INPUT:HTMLInputElement,BUTTON:HTMLButtonElement,A:HTMLAnchorElement,IMG:HTMLImageElement,CANVAS:(typeof HTMLCanvasElement!=='undefined'?HTMLCanvasElement:HTMLElement),VIDEO:(typeof HTMLVideoElement!=='undefined'?HTMLVideoElement:HTMLElement),AUDIO:(typeof HTMLAudioElement!=='undefined'?HTMLAudioElement:HTMLElement)}[n.tagName]||HTMLElement).prototype)}catch(_){}
 if(n.tagName==='CANVAS'&&typeof __h5attachCanvas==='function')__h5attachCanvas(n);
 if((n.tagName==='VIDEO'||n.tagName==='AUDIO')&&typeof __h5attachMedia==='function')__h5attachMedia(n);
 n.parentElement=null;n.parentNode=null;n.children=[];
 Object.defineProperties(n,{firstElementChild:{get(){return this.children[0]||null}},lastElementChild:{get(){return this.children[this.children.length-1]||null}},childElementCount:{get(){return this.children.length}},childNodes:{get(){return this.children.slice()}},firstChild:{get(){return this.children[0]||null}},lastChild:{get(){return this.children[this.children.length-1]||null}},nextElementSibling:{get(){const p=this.parentElement;if(!p)return null;return p.children[p.children.indexOf(this)+1]||null}},previousElementSibling:{get(){const p=this.parentElement;if(!p)return null;return p.children[p.children.indexOf(this)-1]||null}}});
 n.contains=function(v){for(let i=0;v&&i<64;i++,v=v.parentElement)if(v===this)return true;return false;};
 n.closest=function(s){const tests=String(s).split(',').map(__h5compile);for(let v=this,i=0;v&&i<64;v=v.parentElement,i++)if(tests.some(f=>f(v)))return v;return null;};
 n.querySelectorAll=function(s){return __h5all(String(s)).filter(v=>v!==this&&this.contains(v))};
 n.querySelector=function(s){return this.querySelectorAll(s)[0]||null};
 const __h5lite=(typeof __h5tree!=='undefined'&&__h5tree.length>700);if(!__h5lite){n.style=__h5style();n.dataset={};}n.shadowRoot=null;
 Object.defineProperties(n,{hidden:{get(){return this.hasAttribute('hidden')},set(v){if(v)this.setAttribute('hidden','');else this.removeAttribute('hidden')}},innerHTML:{get(){return this.textContent},set(v){this.textContent=__h5strip(v)}},outerHTML:{get(){return this.textContent}},offsetWidth:{get(){return globalThis.innerWidth||0}},offsetHeight:{get(){return 100}},clientWidth:{get(){return globalThis.innerWidth||0}},clientHeight:{get(){return 100}},scrollWidth:{get(){return globalThis.innerWidth||0}},scrollHeight:{get(){return 100}}});
 n.getBoundingClientRect=()=>{const w=globalThis.innerWidth||0;return{x:0,y:0,top:0,left:0,right:w,bottom:100,width:w,height:100,toJSON(){return{}}}};
 n.insertAdjacentHTML=function(pos,html){const p=String(pos).toLowerCase();const pre=(p==='beforebegin'||p==='afterbegin');
  const nodes=__h5fragment(html);
  const inlineOnly=nodes.length&&nodes.every(n=>['SPAN','A','EM','STRONG','B','I','SMALL','CODE','U','TIME','LABEL','ABBR'].includes(n.tagName));
  if(nodes.length&&!inlineOnly&&__h5added.length+nodes.length<=8){
   const parent=(p==='beforebegin'||p==='afterend')?(this.parentElement||this):this;
   for(const node of nodes){node.__h5pos=pre?'pre':'post';node.parentElement=parent;node.parentNode=parent;__h5added.push(node);}
   if(pre)parent.children.unshift(...nodes);else parent.children.push(...nodes);
   return;
  }
  const t=__h5strip(html);if(!t)return;this.textContent=(pre?(t+' '+this.textContent):(this.textContent+' '+t)).trim().slice(0,512);};
 n.insertAdjacentText=function(pos,text){this.insertAdjacentHTML(pos,String(text))};
 n.append=function(...nodes){for(const node of nodes){if(typeof node==='string')this.textContent=(this.textContent+' '+node).trim();else if(node&&node.nodeType===3)this.textContent=(this.textContent+' '+node.textContent).trim();else if(node){__h5decorate(node);if(__h5added.length<8&&!__h5added.includes(node)&&!__h5bound.includes(node))__h5added.push(node);node.parentElement=this;node.parentNode=this;this.children.push(node)}}};
 n.prepend=function(...nodes){for(const node of nodes){if(typeof node==='string')this.textContent=(node+' '+this.textContent).trim();else if(node&&node.nodeType===3)this.textContent=(node.textContent+' '+this.textContent).trim();else if(node){__h5decorate(node);if(__h5added.length<8&&!__h5added.includes(node)&&!__h5bound.includes(node))__h5added.push(node);node.parentElement=this;node.parentNode=this;this.children.unshift(node)}}};
 n.appendChild=function(node){this.append(node);return node};
 n.insertBefore=function(node){this.append(node);return node};
 n.remove=function(){this.__removed=true;this.textContent='';if(this.parentElement){const i=this.parentElement.children.indexOf(this);if(i>=0)this.parentElement.children.splice(i,1)}};
 n.replaceWith=function(node){this.textContent=typeof node==='string'?node:String(node?.textContent??'')};
 n.before=function(node){this.textContent=((typeof node==='string'?node:String(node?.textContent??''))+' '+this.textContent).trim()};
 n.after=function(node){this.textContent=(this.textContent+' '+(typeof node==='string'?node:String(node?.textContent??''))).trim()};
 n.attachShadow=function(){if(!this.shadowRoot){const host=this;this.shadowRoot={host,mode:'open',children:[],textContent:'',get innerHTML(){return this.textContent},set innerHTML(v){this.textContent=__h5strip(v);host.textContent=(host.textContent+' '+this.textContent).trim()},appendChild(c){this.children.push(c);if(c&&c.textContent){this.textContent=(this.textContent+' '+c.textContent).trim();host.textContent=(host.textContent+' '+c.textContent).trim()}return c},querySelector(){return null},querySelectorAll(){return[]},addEventListener(){},removeEventListener(){}}}return this.shadowRoot};
 n.dispatchEvent=function(e){if(!e||!e.type)return false;if(e.type==='click')return this.__click();e.target=e.target||this;e.currentTarget=this;const on=this['on'+e.type];if(typeof on==='function')on.call(this,e);for(const f of ((this.__listeners||{})[e.type]||[]).slice())f.call(this,e);return !e.defaultPrevented};
 n.focus=()=>{};n.blur=()=>{};n.click=function(){this.__click()};n.scrollIntoView=()=>{};
 n.cloneNode=function(deep){const c=__h5decorate(__h5make(this.id,deep?this.textContent:'',this.tagName,this.className));return c;};
 n.removeChild=function(child){const i=this.children.indexOf(child);if(i>=0)this.children.splice(i,1);if(child){child.parentElement=null;child.parentNode=null;}return child;};
 n.replaceChild=function(next,old){const i=this.children.indexOf(old);if(i>=0)this.children[i]=next;else this.children.push(next);if(next){next.parentElement=this;next.parentNode=this;}return old;};
 n.insertAdjacentElement=function(pos,el){if(el&&el.nodeType===1){el.__h5frag=1;const p=String(pos).toLowerCase();el.__h5pos=(p==='beforebegin'||p==='afterbegin')?'pre':'post';}this.append(el);return el;};
 n.getAttributeNode=function(k){const v=this.getAttribute(k);return v===null?null:{name:String(k),value:v};};
 n.hasChildNodes=function(){return this.children.length>0||this.textContent.length>0;};
 n.normalize=()=>{};
 Object.defineProperties(n,{nodeName:{get(){return this.tagName}},localName:{get(){return this.tagName.toLowerCase()}},ownerDocument:{get(){return document}},isConnected:{get(){return true}}});
 return n;
};
const __h5attach=(index,parent,n)=>{n=__h5decorate(n);const p=__h5tree[parent]||null;if(p){n.parentNode=p;n.parentElement=p;p.children.push(n)}__h5tree[index]=n;
 if(n.tagName==='HTML')document.documentElement=n;else if(n.tagName==='BODY')document.body=n;else if(n.tagName==='HEAD')document.head=n;return n;};
const __h5selectors=new Map();
const __h5all=s=>{if(typeof s!=='string'||s.length>4096)return [];let matches=__h5selectors.get(s);if(!matches){matches=s.split(',').map(__h5compile);if(__h5selectors.size>=64)__h5selectors.delete(__h5selectors.keys().next().value);__h5selectors.set(s,matches)}const result=[];const seen=new Set();for(const list of [__h5tree,__h5bound,__h5added])for(const n of list){if(!n||n.nodeType!==1||seen.has(n))continue;seen.add(n);for(const f of matches){if(f(n)){result.push(n);break;}}}return result;};
const __h5snapNode=n=>{if(!n)return'';const st=n.style||{};let f='';if(n.__removed||(n.hasAttribute&&n.hasAttribute('hidden'))||st.display==='none'||st.visibility==='hidden')f+='H';const hex=v=>/^#[0-9a-fA-F]{6}$/.test(String(v||'').trim())?String(v).trim().toLowerCase():'';const fs=parseInt(st.fontSize)||0;if(fs>0)f+=';F'+Math.min(48,fs);if(st.fontWeight==='bold'||parseInt(st.fontWeight)>=600)f+=';B';if(st.textAlign)f+=';A'+st.textAlign[0];if(n.__h5frag)f+=';T'+n.tagName+';P'+(n.__h5pos||'post');return String(n.textContent??'').slice(0,192)+'\u001e'+f+hex(st.color)+hex(st.backgroundColor||st.background)};
const __h5snapshot=()=>{const a=[];for(const n of __h5bound)a.push(__h5snapNode(n));for(let i=0;i<8;i++)a.push(__h5snapNode(__h5added[i]));return a.map(v=>v.replace(/\u001f/g,' ')).join('\u001f');};
const __h5byId=id=>{id=String(id);if(!id)return null;const old=__h5nodes[id];if(old&&old.id===id)return old;return __h5tree.concat(__h5bound,__h5added).find(n=>n&&n.id===id)||null;};
const __h5on=(target,t,f)=>{if((t==='DOMContentLoaded'||t==='load')&&typeof f==='function'&&__h5events.length<32&&!__h5events.some(e=>e.target===target&&e.t===t&&e.f===f))__h5events.push({target,t,f})};
const __h5off=(target,t,f)=>{const i=__h5events.findIndex(e=>e.target===target&&e.t===t&&e.f===f);if(i>=0)__h5events.splice(i,1)};
const __h5fire=(t)=>{for(const e of __h5events.slice()){if(e.t!==t)continue;try{e.f.call(e.target,{type:t,target:document,currentTarget:e.target})}catch(err){__h5eventErrors++;}}};
globalThis.document={readyState:'loading',getElementById:__h5byId,querySelector:s=>__h5all(s)[0]||null,querySelectorAll:__h5all,getElementsByClassName:s=>{const classes=__h5tokens(s);return classes.length?__h5all('*').filter(n=>{const tokens=__h5tokens(n.className);return classes.every(c=>tokens.includes(c))}):[]},getElementsByTagName:s=>__h5all('*').filter(n=>s==='*'||n.tagName===String(s).toUpperCase()),createElement:t=>__h5decorate(__h5make('','',String(t))),createTextNode:t=>({nodeType:3,textContent:String(t)}),body:{appendChild(n){if(n&&__h5added.length<8&&!__h5added.includes(n))__h5added.push(n);return n}},addEventListener(t,f){__h5on(this,t,f)},removeEventListener(t,f){__h5off(this,t,f)}};
globalThis.addEventListener=(t,f)=>__h5on(window,t,f);globalThis.removeEventListener=(t,f)=>__h5off(window,t,f);globalThis.console={log(){},warn(){},error(){}};
// Bounded by the native Promise checkpoint; no independent execution thread.
globalThis.queueMicrotask=f=>{if(typeof f!=='function')throw new TypeError('Microtask callback required');Promise.resolve().then(f);};
"#);
        // Cycle 2 DOM shims: custom elements/shadow, observers,
        // performance timing, URL/TextEncoder (bounded, no network).
        bootstrap.extend_from_slice(br#"const __h5ce=new Map();
globalThis.customElements={define(name,ctor){name=String(name).toLowerCase();if(__h5ce.has(name))throw new Error('already defined');__h5ce.set(name,ctor);for(const n of __h5tree.concat(__h5bound,__h5added)){if(n&&n.tagName===name.toUpperCase()){try{Object.setPrototypeOf(n,ctor.prototype)}catch(_){}try{if(n.connectedCallback)n.connectedCallback()}catch(_){}}}},get(name){return __h5ce.get(String(name).toLowerCase())},whenDefined(name){return Promise.resolve(__h5ce.get(String(name).toLowerCase()))},upgrade(){}};
globalThis.IntersectionObserver=class{constructor(cb,opts){this.cb=cb;this.opts=opts;this.root=null;this.rootMargin='0px';this.thresholds=[0]}observe(el){if(el&&el.__h5io)return;if(el)el.__h5io=1;const cb=this.cb;Promise.resolve().then(()=>{try{cb([{target:el,isIntersecting:true,intersectionRatio:1,boundingClientRect:el&&el.getBoundingClientRect?el.getBoundingClientRect():{},intersectionRect:{},rootBounds:null,time:performance.now()}],this)}catch(_){}})}unobserve(){}disconnect(){}takeRecords(){return[]}};
globalThis.MutationObserver=class{constructor(cb){this.cb=cb}observe(){}disconnect(){}takeRecords(){return[]}};
globalThis.ResizeObserver=class{constructor(cb){this.cb=cb}observe(el){if(el&&el.__h5ro)return;if(el)el.__h5ro=1;const cb=this.cb;Promise.resolve().then(()=>{try{cb([{target:el,contentRect:{x:0,y:0,width:globalThis.innerWidth||0,height:100,top:0,left:0,right:globalThis.innerWidth||0,bottom:100}}],this)}catch(_){}})}unobserve(){}disconnect(){}};
globalThis.Event=class Event{constructor(type,opts={}){this.type=String(type);this.bubbles=!!opts.bubbles;this.cancelable=!!opts.cancelable;this.defaultPrevented=false;this.target=null;this.currentTarget=null}preventDefault(){this.defaultPrevented=true}stopPropagation(){}stopImmediatePropagation(){}};
globalThis.CustomEvent=class CustomEvent extends Event{constructor(type,opts={}){super(type,opts);this.detail=opts.detail??null}};
globalThis.dispatchEvent=e=>true;
document.createElementNS=(ns,t)=>__h5decorate(__h5make('','',String(t).split(':').pop()));
document.createDocumentFragment=()=>__h5decorate(__h5make('','','div'));
if(!document.head)document.head=__h5decorate(__h5make('','','head'));
if(!document.documentElement)document.documentElement=__h5decorate(__h5make('','','html'));
performance.timing={navigationStart:__h5origin,fetchStart:__h5origin,responseStart:__h5origin,domLoading:__h5origin,domInteractive:__h5origin,domContentLoadedEventStart:__h5origin,domContentLoadedEventEnd:__h5origin,domComplete:__h5origin,loadEventStart:__h5origin,loadEventEnd:__h5origin};
performance.mark=()=>{};performance.measure=()=>{};performance.getEntries=()=>[];performance.getEntriesByType=()=>[];performance.getEntriesByName=()=>[];performance.clearMarks=()=>{};performance.clearMeasures=()=>{};
globalThis.URLSearchParams=class{constructor(init=''){this._m=new Map();const s=typeof init==='string'?init.replace(/^\?/,''):'';for(const pair of s.split('&')){if(!pair)continue;const i=pair.indexOf('=');const k=decodeURIComponent((i<0?pair:pair.slice(0,i)).replace(/\+/g,' '));const v=i<0?'':decodeURIComponent(pair.slice(i+1).replace(/\+/g,' '));if(!this._m.has(k))this._m.set(k,[]);this._m.get(k).push(v)}}get(k){return this._m.get(String(k))?.[0]??null}getAll(k){return this._m.get(String(k))||[]}has(k){return this._m.has(String(k))}set(k,v){this._m.set(String(k),[String(v)])}append(k,v){if(!this._m.has(String(k)))this._m.set(String(k),[]);this._m.get(String(k)).push(String(v))}delete(k){this._m.delete(String(k))}toString(){const out=[];for(const[k,vs]of this._m)for(const v of vs)out.push(encodeURIComponent(k)+'='+encodeURIComponent(v));return out.join('&')}};
globalThis.URL=class{constructor(url,base){let href=String(url);if(base&&!/^[a-z][a-z0-9+.-]*:/i.test(href)){const b=String(base);href=href.startsWith('//')?b.split(':')[0]+':'+href:href.startsWith('/')?b.replace(/^([a-z]+:\/\/[^/]+).*/i,'$1')+href:b.replace(/[^/]*$/,'')+href}const m=/^([a-z][a-z0-9+.-]*:)\/\/([^/?#]*)([^?#]*)(\?[^#]*)?(#.*)?$/i.exec(href);if(!m)throw new TypeError('Invalid URL');this.href=href;this.protocol=m[1].toLowerCase();this.host=m[2];this.hostname=m[2].split(':')[0];this.port=m[2].split(':')[1]||'';this.origin=this.protocol+'//'+this.host;this.pathname=m[3]||'/';this.search=m[4]||'';this.hash=m[5]||'';this.searchParams=new URLSearchParams(this.search)}toString(){return this.href}};
globalThis.TextEncoder=class{encode(s=''){const out=[];for(const ch of String(s)){const c=ch.codePointAt(0);if(c<128)out.push(c);else if(c<2048)out.push(192|(c>>6),128|(c&63));else if(c<65536)out.push(224|(c>>12),128|((c>>6)&63),128|(c&63));else out.push(240|(c>>18),128|((c>>12)&63),128|((c>>6)&63),128|(c&63))}return new Uint8Array(out)}};
globalThis.TextDecoder=class{decode(b){if(!b)return'';const bytes=b instanceof Uint8Array?b:new Uint8Array(b);let out='';for(let i=0;i<bytes.length;){const c=bytes[i];if(c<128){out+=String.fromCharCode(c);i+=1}else if(c>=240&&i+3<bytes.length){out+=String.fromCodePoint(((c&7)<<18)|((bytes[i+1]&63)<<12)|((bytes[i+2]&63)<<6)|(bytes[i+3]&63));i+=4}else if(c>=224&&i+2<bytes.length){out+=String.fromCharCode(((c&15)<<12)|((bytes[i+1]&63)<<6)|(bytes[i+2]&63));i+=3}else if(i+1<bytes.length){out+=String.fromCharCode(((c&31)<<6)|(bytes[i+1]&63));i+=2}else{out+='?';i+=1}}return out}};
"#);
        // Timer deadlines use the kernel's 100 Hz monotonic tick counter.
        // At most 16 queued callbacks; interval ticks coalesce, no catch-up bursts.
        bootstrap.extend_from_slice(b"let __h5now=0,__h5timerId=0,__h5timerErrors=0;const __h5timers=new Map();const __h5advance=t=>{__h5now=Math.max(__h5now,t)};const __h5schedule=(repeat,f,ms,args)=>{if(typeof f!=='function'||__h5timers.size>=16||__h5timerId>=2147483647)return 0;const d=Math.max(10,Math.min(6000,Math.ceil((Number(ms)||0)/10)));const id=++__h5timerId;__h5timers.set(id,{f,args,d,at:__h5now+d,repeat});return id};globalThis.setTimeout=(f,ms,...args)=>__h5schedule(false,f,ms,args);globalThis.setInterval=(f,ms,...args)=>__h5schedule(true,f,ms,args);globalThis.clearTimeout=globalThis.clearInterval=id=>{__h5timers.delete(Number(id))};const __h5next=()=>{let at=-1;for(const t of __h5timers.values())if(at<0||t.at<at)at=t.at;return String(at)};const __h5runTimers=now=>{__h5advance(now);let ran=0;for(const [id,t] of Array.from(__h5timers)){if(ran>=4)break;if(!__h5timers.has(id)||t.at>__h5now)continue;if(t.repeat)t.at=__h5now+t.d;else __h5timers.delete(id);ran++;try{t.f.apply(window,t.args)}catch(e){__h5timerErrors=Math.min(2147483647,__h5timerErrors+1)}}return String(ran)};");
        // Read-only viewport properties and bounded width media queries.
        bootstrap.extend_from_slice(alloc::format!("globalThis.innerWidth={};", self.viewport).as_bytes());
        bootstrap.extend_from_slice(br#"globalThis.matchMedia=q=>{q=String(q);const evalOne=part=>{part=part.trim().replace(/^(only\s+)?(screen|all)\s+and\s+/i,'');if(part==='screen'||part==='all')return true;if(part==='print')return false;const m=/^\(\s*([a-z-]+)\s*(?::\s*([^)]+))?\)$/.exec(part);if(!m)return false;const feat=m[1],val=(m[2]||'').trim();const len=v=>{const n=parseFloat(v);return /em|rem/.test(v)?n*16:n};switch(feat){case 'min-width':return innerWidth>=len(val);case 'max-width':return innerWidth<=len(val);case 'width':return innerWidth===len(val);case 'min-height':return (globalThis.innerHeight||800)>=len(val);case 'max-height':return (globalThis.innerHeight||800)<=len(val);case 'orientation':return val==='landscape'?innerWidth>=(globalThis.innerHeight||800):innerWidth<(globalThis.innerHeight||800);case 'prefers-color-scheme':return val==='light';case 'prefers-reduced-motion':return val==='no-preference'||val==='';case 'hover':return val==='hover'||val==='';case 'pointer':return val==='fine';case 'min-resolution':case 'max-resolution':return true;default:return false}};const matches=q.split(',').some(alt=>alt.split(/\s+and\s+/i).every(evalOne));const listeners=[];return {media:q,matches,onchange:null,addListener(f){if(typeof f==='function')listeners.push(f)},removeListener(f){const i=listeners.indexOf(f);if(i>=0)listeners.splice(i,1)},addEventListener(t,f){if(t==='change'&&typeof f==='function')listeners.push(f)},removeEventListener(t,f){const i=listeners.indexOf(f);if(i>=0)listeners.splice(i,1)},dispatchEvent(){return true}}};"#);
        // Frame callbacks share the bounded native timer queue and monotonic clock.
        bootstrap.extend_from_slice(b"globalThis.requestAnimationFrame=f=>{if(typeof f!=='function')throw new TypeError('Animation frame callback required');return __h5schedule(false,()=>f(performance.now()),16,[])};globalThis.cancelAnimationFrame=globalThis.clearTimeout;");
        // Network work is queued, never performed inside either isolated JS engine.
        bootstrap.extend_from_slice(br#"const __h5requests=new Map();let __h5requestId=0;
const __h5abortState=new WeakMap();
globalThis.DOMException=class DOMException extends Error{constructor(message='',name='Error'){super(String(message));this.name=String(name)}};
globalThis.AbortSignal=class AbortSignal{
constructor(key){if(key!==__h5abortState)throw new TypeError('Illegal constructor');__h5abortState.set(this,{aborted:false,reason:undefined,ids:new Set(),listeners:[]});this.onabort=null}
get aborted(){return __h5abortState.get(this).aborted}
get reason(){return __h5abortState.get(this).reason}
throwIfAborted(){if(this.aborted)throw this.reason}
addEventListener(t,f){const s=__h5abortState.get(this);if(t==='abort'&&typeof f==='function'&&s.listeners.length<16&&!s.listeners.includes(f))s.listeners.push(f)}
removeEventListener(t,f){const s=__h5abortState.get(this);if(t==='abort')s.listeners=s.listeners.filter(h=>h!==f)}
static abort(reason){const c=new AbortController();c.abort(reason);return c.signal}};
globalThis.AbortController=class AbortController{
constructor(){Object.defineProperty(this,'signal',{value:new AbortSignal(__h5abortState),enumerable:true})}
abort(reason){const signal=this.signal,s=__h5abortState.get(signal);if(s.aborted)return;s.aborted=true;s.reason=reason===undefined?new DOMException('The operation was aborted','AbortError'):reason;
for(const id of s.ids){const r=__h5requests.get(id);if(r){__h5requests.delete(id);r.reject(s.reason)}}s.ids.clear();
const e={type:'abort',target:signal,currentTarget:signal};for(const f of [signal.onabort,...s.listeners.slice()]){if(typeof f==='function')try{f.call(signal,e)}catch(_){}}}};
const __h5response=(status,body,hdrs)=>{const _h=new Map((hdrs||[]).map(([k,v])=>[String(k).toLowerCase(),String(v)]));let used=false;const take=()=>{if(used)return Promise.reject(new TypeError('Body already used'));used=true;return Promise.resolve(body)};
return {status,ok:status>=200&&status<300,url:'',redirected:false,type:'basic',headers:{get(k){return _h.get(String(k).toLowerCase())??null},has(k){return _h.has(String(k).toLowerCase())},forEach(f){for(const[k,v]of _h)f(v,k,this)}},get bodyUsed(){return used},text:take,json:()=>take().then(JSON.parse),arrayBuffer:()=>take().then(t=>new TextEncoder().encode(t).buffer),blob:()=>take().then(t=>new Blob([t])),clone(){if(used)throw new TypeError('Body already used');return __h5response(status,body,hdrs)}}};
const __h5bodyText=b=>{if(b==null)return'';if(typeof b==='string')return b;
if(b instanceof URLSearchParams)return b.toString();
if(typeof FormData!=='undefined'&&b instanceof FormData){const p=new URLSearchParams();for(const[k,v]of b.entries())p.append(k,typeof v==='string'?v:(v&&v._text)||'');return p.toString()}
if(b&&typeof b._text==='string')return b._text;
if(b instanceof ArrayBuffer||ArrayBuffer.isView(b)){const u=b instanceof ArrayBuffer?new Uint8Array(b):new Uint8Array(b.buffer,b.byteOffset,b.byteLength);let t='';for(let i=0;i<u.length;i+=8192)t+=String.fromCharCode.apply(null,u.subarray(i,i+8192));return t}
return String(b)};
const __h5headerPairs=h=>{const out=[];if(!h)return out;
if(typeof h.forEach==='function'){h.forEach((v,k)=>out.push([String(k),String(v)]));return out}
if(Array.isArray(h)){for(const p of h)if(p&&p.length>=2)out.push([String(p[0]),String(p[1])]);return out}
for(const k of Object.keys(h))out.push([k,String(h[k])]);return out};
globalThis.fetch=(input,init={})=>new Promise((resolve,reject)=>{
if(input&&typeof input==='object'){const base={url:input.url||input.href||'',method:input.method,headers:input.headers,body:input.body,credentials:input.credentials,mode:input.mode,signal:input.signal};init=Object.assign(base,init);input=base.url;}
input=String(input);const method=String(init.method||'GET').toUpperCase();
const body=__h5bodyText(init.body);
const creds=init.credentials==='omit'?'omit':(init.credentials==='include'?'include':'same-origin');
if(input.length>2048||!input.length||!['GET','HEAD','POST','PUT','PATCH','DELETE'].includes(method)||((method==='GET'||method==='HEAD')&&body)||body.length>65536||init.mode==='no-cors'||__h5requests.size>=8||__h5requestId>=64){reject(new TypeError('Unsupported request or request budget'));return}
let state=null;if(init.signal!=null){state=__h5abortState.get(init.signal);if(!state){reject(new TypeError('Invalid AbortSignal'));return}if(state.aborted){reject(state.reason);return}}
const headers=__h5headerPairs(init.headers);
if(body&&!headers.some(([k])=>k.toLowerCase()==='content-type')){
  headers.push(['Content-Type',typeof init.body==='string'?'text/plain;charset=UTF-8':(init.body instanceof URLSearchParams||(typeof FormData!=='undefined'&&init.body instanceof FormData))?'application/x-www-form-urlencoded;charset=UTF-8':'application/octet-stream']);}
const id=++__h5requestId;__h5requests.set(id,{url:input,method,headers,body,creds,resolve,reject,state});if(state)state.ids.add(id)});
const __h5requestNext=()=>{for(const [id,r] of __h5requests)return JSON.stringify({id,url:r.url,method:r.method,headers:r.headers,body:r.body,creds:r.creds});return ''};
const __h5requestDone=(id,status,body,hdrs)=>{const r=__h5requests.get(id);if(!r)return;__h5requests.delete(id);if(r.state)r.state.ids.delete(id);if(!status){r.reject(new TypeError('Network or origin policy'));return}r.resolve(__h5response(status,r.method==='HEAD'?'':body,hdrs))};
globalThis.XMLHttpRequest=class{constructor(){this.readyState=0;this.status=0;this.responseText='';this.response=null;this.responseType='';this.onload=null;this.onerror=null;this.onreadystatechange=null;this._listeners={};this._sent=false;this._aborted=false;this._controller=null;this.withCredentials=false;this._method='GET';this._headers={};this._respHeaders=null}
addEventListener(t,f){if(typeof f==='function'&&['load','error','readystatechange','abort'].includes(t)){const a=this._listeners[t]||(this._listeners[t]=[]);if(a.length<8&&!a.includes(f))a.push(f)}}
removeEventListener(t,f){if(this._listeners[t])this._listeners[t]=this._listeners[t].filter(h=>h!==f)}
_fire(t){const e={type:t,target:this,currentTarget:this};const f=this['on'+t];if(typeof f==='function')f.call(this,e);for(const h of (this._listeners[t]||[]).slice())h.call(this,e)}
open(method,url,async=true){const m=String(method).toUpperCase();if(!['GET','HEAD','POST','PUT','PATCH','DELETE'].includes(m)||async===false||this._sent)throw new TypeError('Unsupported XHR method');this._method=m;this._url=String(url);this._headers={};this.readyState=1;this._fire('readystatechange')}
send(body=null){if(this.readyState!==1||this._sent)throw new TypeError('Unsupported XHR request');this._sent=true;this._controller=new AbortController();fetch(this._url,{method:this._method||'GET',body:(this._method==='GET'||this._method==='HEAD')?null:body,headers:this._headers,credentials:this.withCredentials?'include':'same-origin',signal:this._controller.signal}).then(async r=>{const text=await r.text();if(this._aborted)return;this.status=r.status;this._respHeaders=r.headers;this.responseText=text;this.response=this.responseType==='json'?JSON.parse(text):text;this.readyState=4;this._fire('readystatechange');this._fire('load')}).catch(()=>{if(!this._aborted){this.status=0;this.readyState=4;this._fire('readystatechange');this._fire('error')}})}
abort(){if(this._aborted)return;this._aborted=true;if(this._controller)this._controller.abort();this.readyState=0;this.status=0;this._fire('abort')}
setRequestHeader(k,v){this._headers=this._headers||{};const key=String(k);this._headers[key]=this._headers[key]?this._headers[key]+', '+String(v):String(v)}getResponseHeader(k){return this._respHeaders?this._respHeaders.get(k):null}getAllResponseHeaders(){let o='';if(this._respHeaders)this._respHeaders.forEach((v,k)=>o+=k+': '+v+'\r\n');return o}overrideMimeType(){}};
"#);
        bootstrap.extend_from_slice(b"document.title=");js_quote(&mut bootstrap,&self.title[..self.title_len]);bootstrap.extend_from_slice(b";globalThis.location={href:");js_quote(&mut bootstrap,base);bootstrap.extend_from_slice(br#"};{const href=location.href;const m=/^(https?):\/\/([^/?#]+)([^?#]*)(\?[^#]*)?(#.*)?$/.exec(href);if(m){location.protocol=m[1]+':';location.host=m[2];location.hostname=m[2].split(':')[0];location.port=m[2].split(':')[1]||'';location.origin=location.protocol+'//'+location.host;location.pathname=m[3]||'/';location.search=m[4]||'';location.hash=m[5]||'';}document.URL=href;document.documentURI=href;document.baseURI=href;globalThis.navigator={userAgent:'Hi5Browser/0.3.5',language:'en',languages:['en'],platform:'Hi5OS',cookieEnabled:true};}
const __h5location=globalThis.location;let __h5navigation='';
const __h5navigate=v=>{const s=String(v);if(s.length>0&&s.length<=2048)__h5navigation=s};
const __h5readNavigation=()=>{const s=__h5navigation;__h5navigation='';return s};
const __h5href=__h5location.href;
Object.defineProperty(__h5location,'href',{get:()=>__h5href,set:__h5navigate});
__h5location.assign=__h5navigate;__h5location.replace=__h5navigate;__h5location.toString=()=>__h5href;
Object.defineProperty(globalThis,'location',{get:()=>__h5location,set:__h5navigate});
Object.defineProperty(document,'location',{get:()=>__h5location,set:__h5navigate});
"#);
        // Cycle 3 Web APIs (bounded, honest stubs where the platform
        // capability does not exist yet): storage is in-memory per
        // page (not persisted, not shared across pages), history is
        // same-document only, getComputedStyle reflects inline style
        // plus defaults (no cascade), crypto is Math.random-based
        // (NOT cryptographic), Blob/FormData/Headers/Request are
        // data holders, DOMParser returns an empty document shell.
        bootstrap.extend_from_slice(br#"
globalThis.innerHeight=800;globalThis.devicePixelRatio=1;
globalThis.scrollX=0;globalThis.scrollY=0;globalThis.pageXOffset=0;globalThis.pageYOffset=0;
globalThis.scrollTo=()=>{};globalThis.scrollBy=()=>{};globalThis.scroll=()=>{};
globalThis.screen={width:innerWidth,height:800,availWidth:innerWidth,availHeight:800,colorDepth:24,pixelDepth:24,orientation:{type:'landscape-primary',angle:0,addEventListener(){},removeEventListener(){}}};
const __h5storage=()=>{const m=new Map();return{get length(){return m.size},key(i){return [...m.keys()][i]??null},getItem(k){k=String(k);return m.has(k)?m.get(k):null},setItem(k,v){k=String(k);v=String(v);if(m.size>=64&&!m.has(k))throw new DOMException('Quota exceeded','QuotaExceededError');if(v.length>8192)throw new DOMException('Quota exceeded','QuotaExceededError');m.set(k,v)},removeItem(k){m.delete(String(k))},clear(){m.clear()}}};
globalThis.localStorage=__h5storage();globalThis.sessionStorage=__h5storage();
globalThis.history={length:1,state:null,scrollRestoration:'auto',
 pushState(state,title,url){this.state=state;this.length=Math.min(this.length+1,50)},
 replaceState(state,title,url){this.state=state},
 back(){},forward(){},go(){}};
__h5location.reload=()=>{};
Object.assign(navigator,{onLine:true,hardwareConcurrency:4,maxTouchPoints:0,vendor:'',product:'Gecko',appName:'Netscape',appVersion:'5.0',doNotTrack:null,
 sendBeacon(url,data){try{fetch(String(url),{method:'POST',body:data==null?'':data,credentials:'same-origin'}).catch(()=>{});return true}catch(_){return false}},
 clipboard:{writeText(){return Promise.reject(new DOMException('Clipboard unavailable','NotAllowedError'))},readText(){return Promise.reject(new DOMException('Clipboard unavailable','NotAllowedError'))}},
 permissions:{query(){return Promise.resolve({state:'prompt',addEventListener(){},removeEventListener(){}})}}});
globalThis.getComputedStyle=(el)=>{const st=(el&&el.style)||{};const defaults={display:'block',visibility:'visible',opacity:'1',position:'static',color:'rgb(0, 0, 0)',backgroundColor:'rgba(0, 0, 0, 0)',fontSize:'16px',fontFamily:'sans-serif',fontWeight:'400',lineHeight:'normal',width:(innerWidth)+'px',height:'100px',margin:'0px',padding:'0px',overflow:'visible',zIndex:'auto',transform:'none',transition:'none',animation:'none',cursor:'auto',pointerEvents:'auto',textAlign:'left',whiteSpace:'normal',boxSizing:'content-box',borderWidth:'0px',borderStyle:'none',borderColor:'rgb(0, 0, 0)',borderRadius:'0px',flexDirection:'row',justifyContent:'normal',alignItems:'normal',gap:'normal',objectFit:'fill',verticalAlign:'baseline',float:'none',clear:'none',top:'auto',left:'auto',right:'auto',bottom:'auto',maxWidth:'none',minWidth:'0px',maxHeight:'none',minHeight:'0px'};
 const out=Object.assign({},defaults);for(const k of Object.keys(st)){if(typeof st[k]==='string')out[k]=st[k];}
 out.getPropertyValue=k=>{const camel=String(k).replace(/-([a-z])/g,(_,c)=>c.toUpperCase());return out[camel]||''};
 out.getPropertyPriority=()=>'';
 return out;};
globalThis.atob=function(s){s=String(s).replace(/\s+/g,'');const chars='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';let out='';let buf=0;let bits=0;for(let i=0;i<s.length;i++){const c=s.charAt(i);if(c==='=')break;const v=chars.indexOf(c);if(v<0)throw new DOMException('Invalid character','InvalidCharacterError');buf=(buf<<6)|v;bits+=6;if(bits>=8){bits-=8;out+=String.fromCharCode((buf>>bits)&255);}}return out;};
globalThis.btoa=function(s){s=String(s);const chars='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';let out='';for(let i=0;i<s.length;i+=3){const a=s.charCodeAt(i);const hasB=i+1<s.length;const hasC=i+2<s.length;const b=hasB?s.charCodeAt(i+1):0;const c=hasC?s.charCodeAt(i+2):0;if(a>255||b>255||c>255)throw new DOMException('Invalid character','InvalidCharacterError');out+=chars.charAt(a>>2)+chars.charAt(((a&3)<<4)|(b>>4))+(hasB?chars.charAt(((b&15)<<2)|(c>>6)):'=')+(hasC?chars.charAt(c&63):'=');}return out;};
globalThis.crypto={getRandomValues(arr){for(let i=0;i<arr.length;i++)arr[i]=Math.floor(Math.random()*256);return arr;},
 randomUUID(){const h=()=>Math.floor(Math.random()*65536).toString(16).padStart(4,'0');return h()+h()+'-'+h()+'-4'+h().slice(1)+'-'+(8+Math.floor(Math.random()*4)).toString(16)+h().slice(1)+'-'+h()+h()+h();}};
globalThis.Blob=class Blob{constructor(parts=[],opts={}){this._text=(parts||[]).map(p=>typeof p==='string'?p:(p&&p._text)||'').join('');this.type=String(opts.type||'');this.size=this._text.length;}
 text(){return Promise.resolve(this._text)}arrayBuffer(){return Promise.resolve(new TextEncoder().encode(this._text).buffer)}slice(a=0,b=this.size,t=''){return new Blob([this._text.slice(a,b)],{type:t})}};
globalThis.File=class File extends Blob{constructor(parts,name,opts={}){super(parts,opts);this.name=String(name);this.lastModified=Date.now();}};
globalThis.FormData=class FormData{constructor(){this._m=new Map();}
 append(k,v){k=String(k);if(!this._m.has(k))this._m.set(k,[]);this._m.get(k).push(v);}
 set(k,v){this._m.set(String(k),[v]);}get(k){return this._m.get(String(k))?.[0]??null;}
 getAll(k){return this._m.get(String(k))||[];}has(k){return this._m.has(String(k));}
 delete(k){this._m.delete(String(k));}
 *entries(){for(const[k,vs]of this._m)for(const v of vs)yield[k,v];}
 *keys(){for(const k of this._m.keys())yield k;}
 *values(){for(const vs of this._m.values())for(const v of vs)yield v;}
 forEach(f){for(const[k,v]of this.entries())f(v,k,this);}};
globalThis.Headers=class Headers{constructor(init){this._m=new Map();
  if(init&&typeof init==='object'){if(typeof init.forEach==='function')init.forEach((v,k)=>this.set(k,v));else for(const k of Object.keys(init))this.set(k,init[k]);}}
 append(k,v){k=String(k).toLowerCase();this._m.set(k,this._m.has(k)?this._m.get(k)+', '+String(v):String(v));}
 set(k,v){this._m.set(String(k).toLowerCase(),String(v));}
 get(k){return this._m.get(String(k).toLowerCase())??null;}
 has(k){return this._m.has(String(k).toLowerCase());}
 delete(k){this._m.delete(String(k).toLowerCase());}
 forEach(f){for(const[k,v]of this._m)f(v,k,this);}};
globalThis.Request=class Request{constructor(input,init={}){this.url=String(typeof input==='object'?(input.url||input.href||''):input);this.method=String(init.method||'GET').toUpperCase();this.headers=new Headers(init.headers);this.body=init.body??null;this.credentials=init.credentials||'same-origin';this.mode=init.mode||'cors';this.signal=init.signal||null;}
 clone(){return new Request(this.url,{method:this.method,headers:this.headers,body:this.body,credentials:this.credentials,mode:this.mode,signal:this.signal});}};
globalThis.Response=class Response{constructor(body=null,init={}){this._body=body===null?'':String(body);this.status=init.status||200;this.ok=this.status>=200&&this.status<300;this.headers=new Headers(init.headers);this.url='';this.redirected=false;this.type='basic';}
 text(){return Promise.resolve(this._body)}json(){return Promise.resolve().then(()=>JSON.parse(this._body))}
 arrayBuffer(){return Promise.resolve(new TextEncoder().encode(this._body).buffer)}
 blob(){return Promise.resolve(new Blob([this._body]))}
 clone(){return new Response(this._body,{status:this.status});}};
URL.createObjectURL=()=> 'blob:'+location.origin+'/'+Math.floor(Math.random()*1e9);
URL.revokeObjectURL=()=>{};
globalThis.CSS={escape(s){return String(s).replace(/[^a-zA-Z0-9_-]/g,c=>'\\'+c);},
 supports(){return true;}};
globalThis.DOMParser=class DOMParser{parseFromString(html,type){const doc={documentElement:document.documentElement,body:document.body,head:document.head,title:'',querySelector(){return null},querySelectorAll(){return[]},getElementById(){return null}};return doc;}};
globalThis.XMLSerializer=class XMLSerializer{serializeToString(n){return String(n&&n.textContent||'');}};
globalThis.EventTarget=class EventTarget{constructor(){this._l={};}
 addEventListener(t,f){const a=this._l[t]||(this._l[t]=[]);if(typeof f==='function'&&!a.includes(f))a.push(f);}
 removeEventListener(t,f){const a=this._l[t];if(a){const i=a.indexOf(f);if(i>=0)a.splice(i,1);}}
 dispatchEvent(e){e.target=e.target||this;for(const f of (this._l[e.type]||[]).slice())f.call(this,e);return !e.defaultPrevented;}};
for(const name of ['KeyboardEvent','MouseEvent','PointerEvent','InputEvent','FocusEvent','TouchEvent','WheelEvent','DragEvent','ClipboardEvent','UIEvent','HashChangeEvent','PopStateEvent','StorageEvent','MessageEvent','ErrorEvent','ProgressEvent','AnimationEvent','TransitionEvent']){
 globalThis[name]=class extends Event{constructor(type,opts={}){super(type,opts);Object.assign(this,opts);}};}
globalThis.structuredClone=v=>v===undefined?undefined:JSON.parse(JSON.stringify(v));
let __h5cookieCache='';const __h5cookieWrites=[];Object.defineProperty(document,'cookie',{get:()=>__h5cookieCache,set:v=>{v=String(v);if(__h5cookieWrites.length<32)__h5cookieWrites.push(v);const pair=v.split(';')[0];const eq=pair.indexOf('=');if(eq>0){const name=pair.slice(0,eq).trim();const val=pair.slice(eq+1).trim();const kept=__h5cookieCache.split('; ').filter(c=>c&&c.split('=')[0]!==name);if(!/max-age=0/i.test(v))kept.push(name+'='+val);__h5cookieCache=kept.join('; ');}},configurable:true});const __h5cookieInit=v=>{__h5cookieCache=String(v||'')};const __h5takeCookieWrites=()=>{const w=__h5cookieWrites.slice();__h5cookieWrites.length=0;return JSON.stringify(w)};document.referrer='';document.visibilityState='visible';document.hidden=false;
document.activeElement=null;document.forms=[];document.images=[];document.links=[];document.scripts=[];document.styleSheets=[];
document.getElementsByName=n=>__h5all('*').filter(el=>el.getAttribute&&el.getAttribute('name')===String(n));
document.elementFromPoint=()=>null;document.elementsFromPoint=()=>[];
document.hasFocus=()=>true;
document.createRange=()=>({setStart(){},setEnd(){},selectNodeContents(){},collapse(){},cloneRange(){return document.createRange();},getBoundingClientRect(){return{x:0,y:0,top:0,left:0,right:0,bottom:0,width:0,height:0};},createContextualFragment(html){const f=document.createDocumentFragment();f.textContent=__h5strip(html);return f;}});
"#);
        // Stages 7-10 JS surface (canvas/workers/websocket/media/
        // CSP eval gate) from src/web_bootstrap.js.
        bootstrap.extend_from_slice(alloc::format!("const __h5evalAllowed={};",
            crate::webpolicy::allows_eval_all(&policies())).as_bytes());
        bootstrap.extend_from_slice(include_bytes!("web_bootstrap.js"));
        {let (buf,len)=unsafe{(&*core::ptr::addr_of!(COOKIE_INIT),*core::ptr::addr_of!(COOKIE_INIT_LEN))};
         bootstrap.extend_from_slice(b"__h5cookieInit(");js_quote(&mut bootstrap,&buf[..len]);bootstrap.extend_from_slice(b");");}
        let mut targets=[0usize;512];let target_cap=if crate::heap::capacity()>=512*1024*1024{512}else{96};let mut target_count=0;
        // Preserve existing ID targets first, then bind additional visible classed/tagged blocks.
        // Each target maps to one native text block; this is not a full tree DOM.
        for pass in 0..2{for i in 0..self.count{
            let b=&self.blocks[i];if b.hidden||(b.kind>=2&&!b.canvas&&!b.video&&b.media==0)||target_count==target_cap||(pass==0)!=(b.id_len>0){continue;}
            if pass==1&&(b.node==0||targets[..target_count].iter().any(|&k|self.blocks[k].node==b.node)){continue;}
            let id=&b.id[..b.id_len];if !id.iter().all(|v|v.is_ascii_alphanumeric()||matches!(*v,b'-'|b'_'|b'.'|b':'))||(!id.is_empty()&&targets[..target_count].iter().any(|&k|&self.blocks[k].id[..self.blocks[k].id_len]==id)){continue;}
            let dom=unsafe{&*core::ptr::addr_of!(coreweb::DOM)};let raw=dom.nodes.get(b.node as usize).filter(|n|!n.text).and_then(|n|n.start.checked_add(n.len).and_then(|end|src.get(n.start..end))).unwrap_or(&[]);let raw=raw.strip_prefix(b"<").and_then(|v|v.strip_suffix(b">")).unwrap_or(&[]);let raw=trim(raw);let k=raw.iter().position(|v|v.is_ascii_whitespace()||*v==b'/').unwrap_or(raw.len());
            if pass==1&&(k==0||b.len==0){continue;}
            targets[target_count]=i;target_count+=1;bootstrap.extend_from_slice(b"__h5bound.push(__h5make(");js_quote(&mut bootstrap,id);bootstrap.push(b',');js_quote(&mut bootstrap,&b.buf[..b.len]);
            bootstrap.push(b',');js_quote(&mut bootstrap,&raw[..k]);bootstrap.push(b',');js_quote(&mut bootstrap,attr(&raw[k..],b"class").unwrap_or(&[]));bootstrap.extend_from_slice(b"));");
            for key in [b"name".as_slice(),b"type",b"role",b"href",b"src",b"title",b"aria-label",b"width",b"height",b"poster",b"controls",b"autoplay",b"muted",b"loop",b"preload"]{if let Some(value)=attr(&raw[k..],key).filter(|v|v.len()<=crate::http::URL_CAP){bootstrap.extend_from_slice(b"__h5bound[__h5bound.length-1].setAttribute(");js_quote(&mut bootstrap,key);bootstrap.push(b',');js_quote(&mut bootstrap,value);bootstrap.extend_from_slice(b");");}}
            if !id.is_empty(){bootstrap.extend_from_slice(b"__h5nodes[");js_quote(&mut bootstrap,id);bootstrap.extend_from_slice(b"]=__h5bound[__h5bound.length-1];");}
        }}
        bootstrap.extend_from_slice(b"__h5bound.forEach((n,i)=>{n.__h5boundIndex=i;if(n.__h5canvas){const w=parseInt(n.getAttribute('width'));const h=parseInt(n.getAttribute('height'));if(w>0)n.width=w;if(h>0)n.height=h;n.__ops=[];n.__dirty=false;}});");
        // Source hierarchy is separate from the existing bounded renderer projection.
        // Reuse projected node identities; unprojected source nodes are read-only geometry.
        let dom=unsafe{&*core::ptr::addr_of!(coreweb::DOM)};
        let tree_cap=if crate::heap::capacity()>=512*1024*1024{2048}else{512};
        let mut tree_count=0usize;
        for index in 1..dom.len.min(tree_cap+1){
            let node=dom.nodes[index];if node.text{continue;}
            let Some(raw)=src.get(node.start..node.start.saturating_add(node.len))else{continue;};
            let Some(raw)=raw.strip_prefix(b"<").and_then(|v|v.strip_suffix(b">"))else{continue;};
            let raw=trim(raw);let k=raw.iter().position(|v|v.is_ascii_whitespace()||*v==b'/').unwrap_or(raw.len());if k==0{continue;}
            bootstrap.extend_from_slice(alloc::format!("__h5attach({},{},",index,node.parent).as_bytes());
            if let Some(bound)=targets[..target_count].iter().position(|&i|self.blocks[i].node as usize==index){bootstrap.extend_from_slice(alloc::format!("__h5bound[{}]",bound).as_bytes());}
            else{
                bootstrap.extend_from_slice(b"__h5make(");js_quote(&mut bootstrap,attr(&raw[k..],b"id").unwrap_or(&[]));bootstrap.extend_from_slice(b",'' ,");js_quote(&mut bootstrap,&raw[..k]);bootstrap.push(b',');js_quote(&mut bootstrap,attr(&raw[k..],b"class").unwrap_or(&[]));bootstrap.push(b')');
            }
            bootstrap.extend_from_slice(b");");tree_count+=1;
        }
        bootstrap.extend_from_slice(br#"if(document.body&&document.body.nodeType===1){document.body.appendChild=function(n){if(n&&__h5added.length<8&&!__h5added.includes(n)){__h5added.push(n);if(n.nodeType===1){__h5decorate(n);n.parentElement=this;n.parentNode=this;this.children.push(n)}}return n}};"#);
        crate::serial::metric("H5K: WEB_CORE_JS_HIERARCHY_NODES=",tree_count as u64);
        crate::serial::metric("H5K: WEB_CORE_JS_BOUND_BLOCKS=",target_count as u64);
        if bootstrap.len()>crate::webjs::source_cap(){return Err("DOM bootstrap exceeds budget");}
        session.set_slice_ticks(1200);let phase=if session.is_native(){session.start_initial_eval(&bootstrap)?;6}else{session.exec(&bootstrap)?;session.exec(alloc::format!("__h5advance({})",crate::platform::ticks()).as_bytes())?;1};
        snippets.truncate(script_count);
        Ok(Ok(PendingJs{session:Some(session),targets:targets[..target_count].to_vec(),snippets,report,total:0,external:0,module_keys:Vec::new(),phase,index:0,stage_start:crate::platform::ticks(),work:0,checkpoint:crate::webjs::JobCheckpoint::new(crate::platform::ticks(),false),exec_ticks:0,script_start:crate::platform::ticks(),slice_cap:1200,slice_kind:4,slice_index:0,slice_bytes:bootstrap.len(),essentials_done:false,module_bytes:Vec::new()}))
    }
    // A time-slice kill destroys the native worker, so no further script or
    // DOM sync is possible. Finish degraded: the static page (and the image
    // stage, if it has not run yet) still completes cleanly.
    fn js_degraded(p:&mut PendingJs)->JsStep{
        p.report.slice_exceeded+=1;p.report.exec_ticks=p.exec_ticks;
        p.report.slice_phase=p.phase as usize;p.report.slice_kind=p.slice_kind as usize;
        p.report.slice_index=p.slice_index;p.report.slice_bytes=p.slice_bytes;
        p.report.essentials_done=p.essentials_done;
        crate::serial::metric("H5K: WEB_CORE_JS_SLICE_EXCEEDED=",p.report.slice_exceeded as u64);
        crate::serial::metric("H5K: WEB_CORE_JS_SLICE_PHASE=",p.phase as u64);
        crate::serial::metric("H5K: WEB_CORE_JS_SLICE_KIND=",p.slice_kind as u64);
        crate::serial::metric("H5K: WEB_CORE_JS_SLICE_INDEX=",p.slice_index as u64);
        crate::serial::metric("H5K: WEB_CORE_JS_SLICE_BYTES=",p.slice_bytes as u64);
        crate::serial::metric("H5K: WEB_CORE_JS_ESSENTIALS_DONE=",p.essentials_done as u64);
        crate::serial::metric("H5K: WEB_CORE_JS_EXEC_TICKS=",p.exec_ticks);
        JsStep::Done(core::mem::take(&mut p.report),None)
    }
    // S1 slice cap in ticks: remaining budget, with a floor for essential
    // work so a heavy essential phase cannot starve itself to zero.
    fn js_slice_cap(p:&PendingJs,floor:u64)->u64{
        // Cycle 2 containment: 30s per script froze YouTube (1.26MB
        // essential bundle, ordinal 29/43, queue never finished, images
        // never requested). Cap any script at 12s; large bundles get 6s
        // in js_arm_slice. Death finishes degraded, images then load.
        let remaining=JS_EXEC_BUDGET_TICKS.saturating_sub(p.exec_ticks);
        remaining.max(floor).min(2000)
    }
    fn js_arm_slice(p:&mut PendingJs,kind:u8,index:usize,bytes:usize,floor:u64){
        p.slice_kind=kind;p.slice_index=index;p.slice_bytes=bytes;
        p.slice_cap=Self::js_slice_cap(p,floor);if bytes>262144{p.slice_cap=p.slice_cap.min(600);}p.script_start=crate::platform::ticks();
        if let Some(session)=p.session.as_mut(){session.set_slice_ticks(p.slice_cap);}
        crate::serial::metric("H5K: WEB_CORE_JS_SLICE_CAP_TICKS=",p.slice_cap);
    }
    fn js_checkpoint(p:&PendingJs)->crate::webjs::JobCheckpoint{
        let elapsed=crate::platform::ticks().saturating_sub(p.script_start);
        crate::webjs::JobCheckpoint::with_budget(crate::platform::ticks(),p.slice_cap.saturating_sub(elapsed).max(50))
    }
    fn js_script_done(p:&mut PendingJs){
        let ticks=crate::platform::ticks().saturating_sub(p.script_start);
        p.exec_ticks=p.exec_ticks.saturating_add(ticks);
        crate::serial::metric("H5K: WEB_CORE_JS_SCRIPT_TICKS=",ticks);
    }
    // Shared native classic eval + Promise-job work states (phases 1 and 8).
    // Returns Some(step) when the caller must return it, None to continue.
    fn js_classic_work(p:&mut PendingJs)->Result<Option<JsStep>,&'static str>{
        let session=p.session.as_mut().ok_or("JavaScript pipeline already completed")?;
        match p.work{
            1=>{match session.poll_initial_eval(){
                Ok(false)=>{},
                Ok(true)=>{p.report.executed+=1;p.checkpoint=Self::js_checkpoint(p);p.work=2;},
                Err("JavaScript exception - unsupported API or syntax")=>{p.report.errors+=1;Self::js_script_done(p);p.work=0;},
                Err(e)if js_slice_dead(e)=>{Self::js_script_done(p);return Ok(Some(Self::js_degraded(p)));},
                Err(e)=>return Err(e),
            }Ok(Some(JsStep::Pending))}
            2=>{match session.start_job_batch(&mut p.checkpoint){
                Ok(())=>{p.work=3;Ok(Some(JsStep::Pending))},
                Err(e)if js_slice_dead(e)=>{Self::js_script_done(p);Ok(Some(Self::js_degraded(p)))},
                Err(e)=>Err(e),
            }}
            3=>{match session.poll_job_batch(&mut p.checkpoint){
                Ok(Some(true))=>{p.work=2;Ok(Some(JsStep::Pending))},
                Ok(Some(false))=>{Self::js_script_done(p);p.work=0;Ok(Some(JsStep::Pending))},
                Ok(None)=>Ok(Some(JsStep::Pending)),
                Err(e)if js_slice_dead(e)=>{Self::js_script_done(p);Ok(Some(Self::js_degraded(p)))},
                Err(e)=>Err(e),
            }}
            _=>Ok(None),
        }
    }
    pub fn step_js(&mut self,p:&mut PendingJs,src:&[u8],base:&[u8],ram_mib:u64,mut fetch:impl FnMut(&Link)->Option<alloc::vec::Vec<u8>>)->Result<JsStep,&'static str>{
        use alloc::vec::Vec;
        if crate::desktop::browser_poll(){return Err("JavaScript cancelled");}
        if p.session.is_none(){return Err("JavaScript pipeline already completed");}
        // Watchdog: even if the worker interrupt never reports, a slice
        // overrunning its cap by >1s finishes degraded (banner + images
        // + scroll unfreeze) instead of stalling the queue forever.
        if (p.work!=0||p.phase==6)&&crate::platform::ticks().saturating_sub(p.script_start)>p.slice_cap+100{
            crate::serial::line("H5K: WEB_CORE_JS_SLICE_WATCHDOG");
            Self::js_script_done(p);return Ok(Self::js_degraded(p));
        }
        match p.phase{
            6=>{
                let session=p.session.as_mut().unwrap();
                match session.poll_initial_eval(){
                    Ok(false)=>return Ok(JsStep::Pending),
                    Ok(true)=>{
                        match session.exec(alloc::format!("__h5advance({})",crate::platform::ticks()).as_bytes()){
                            Ok(())=>{Self::js_script_done(p);p.phase=1;p.index=0;p.stage_start=crate::platform::ticks();},
                            Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),
                            Err(e)=>return Err(e),
                        }
                    },
                    Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),
                    Err(e)=>return Err(e),
                }
                return Ok(JsStep::Pending);
            }
            7=>return Ok(JsStep::AwaitingImages),
            1|8=>{
                // Native classic eval and its Promise checkpoint yield the CPU
                // between actual guest runtime dispatches, not just between scripts.
                if let Some(step)=Self::js_classic_work(p)?{return Ok(step);}
                let deferred=p.phase==8;
                while p.index<p.snippets.len(){
                    let (start,len,link,kind)=p.snippets[p.index];
                    if deferred&&!matches!(kind,1|2){p.index+=1;continue;}
                    if !deferred&&kind!=0{p.index+=1;continue;}
                    if deferred&&p.exec_ticks>=JS_EXEC_BUDGET_TICKS{
                        // Budget spent: skip every remaining defer/async script.
                        let remaining=p.snippets[p.index..].iter().filter(|s|matches!(s.3,1|2)).count();
                        p.report.skipped_budget+=remaining;
                        crate::serial::metric("H5K: WEB_CORE_JS_SKIPPED_BUDGET=",p.report.skipped_budget as u64);
                        p.index=p.snippets.len();break;
                    }
                    p.index+=1;
                    let downloaded;let source=if link.len>0{
                        if p.external>=crate::webjs::external_cap(ram_mib){p.report.skipped+=1;return Ok(JsStep::Pending);}p.external+=1;
                        downloaded=match fetch(&link){Some(v)=>v,None=>{p.report.skipped+=1;return Ok(JsStep::Pending);}};p.report.external+=1;downloaded.as_slice()
                    }else{src.get(start..start.saturating_add(len)).ok_or("Stale script document")?};
                    if source.len()>crate::webjs::source_cap()||source.len()>crate::webjs::document_source_cap().saturating_sub(p.total)||core::str::from_utf8(source).is_err(){p.report.skipped+=1;return Ok(JsStep::Pending);}p.total+=source.len();
                    crate::serial::metric("H5K: WEB_CORE_JS_SCRIPT_ORDINAL=",(p.report.executed+p.report.errors)as u64);crate::serial::metric("H5K: WEB_CORE_JS_SCRIPT_BYTES=",source.len()as u64);
                    let session=p.session.as_mut().unwrap();
                    if !session.is_native(){crate::serial::metric("H5K: WEB_CORE_JS_FUEL_USED=",session.fuel_used());}
                    Self::js_arm_slice(p,kind,p.index-1,source.len(),if deferred{100}else{800});
                    let session=p.session.as_mut().unwrap();
                    if session.is_native(){
                        match session.start_initial_eval(source){
                            Ok(())=>{p.work=1;crate::serial::line("H5K: BROWSER_JS_NATIVE_EVAL_QUEUED");},
                            Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),
                            Err(e)=>return Err(e),
                        }
                        return Ok(JsStep::Pending);
                    }
                    match session.exec(source){
                        Ok(())=>{p.report.executed+=1;match session.drain_jobs(){Ok(())=>{},Err(e)if js_slice_dead(e)=>{Self::js_script_done(p);return Ok(Self::js_degraded(p));},Err(e)=>return Err(e)}},
                        Err("JavaScript exception - unsupported API or syntax")=>p.report.errors+=1,
                        Err(e)if js_slice_dead(e)=>{Self::js_script_done(p);return Ok(Self::js_degraded(p));},
                        Err(e)=>return Err(e),
                    }
                    Self::js_script_done(p);
                    return Ok(JsStep::Pending);
                }
                if deferred{
                    crate::serial::metric("H5K: WEB_CORE_JS_DEFERRED_TICKS=",crate::platform::ticks().saturating_sub(p.stage_start));
                    p.phase=2;p.index=0;p.stage_start=crate::platform::ticks();
                }else{
                    crate::serial::metric("H5K: WEB_CORE_JS_CLASSIC_TICKS=",crate::platform::ticks().saturating_sub(p.stage_start));
                    let session=p.session.as_mut().unwrap();
                    match session.exec(b"document.readyState='interactive'"){
                        Ok(())=>{},
                        Err("JavaScript exception - unsupported API or syntax")=>p.report.errors+=1,
                        Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),
                        Err(e)=>return Err(e),
                    }
                    p.essentials_done=true;if p.has_deferred(){p.phase=7;return Ok(JsStep::AwaitingImages);}
                    p.phase=3;p.index=0;p.stage_start=crate::platform::ticks();
                }
            }
            0=>{
                // Module preload happens in the deferred stage, after images,
                // never before essential classics.
                if p.exec_ticks>=JS_EXEC_BUDGET_TICKS{
                    let remaining=p.snippets[p.index..].iter().filter(|s|s.3==3).count();
                    if remaining>0{p.report.skipped_budget+=remaining;crate::serial::metric("H5K: WEB_CORE_JS_SKIPPED_BUDGET=",p.report.skipped_budget as u64);}
                    p.index=p.snippets.len();
                }
                while p.index<p.snippets.len(){
                    let ordinal=p.index;let (start,len,link,kind)=p.snippets[ordinal];p.index+=1;
                    if kind!=3{continue;}
                    let mut key=Vec::new();let source=if link.len>0{
                        key.extend_from_slice(&link.url[..link.len]);
                        if p.module_keys.iter().any(|k|k==&key){crate::serial::line("H5K: WEB_CORE_JS_MODULE_REUSED");return Ok(JsStep::Pending);}
                        if p.external>=crate::webjs::external_cap(ram_mib){p.report.skipped+=1;return Ok(JsStep::Pending);}p.external+=1;
                        match fetch(&link){Some(v)=>{p.report.external+=1;v},None=>{p.report.skipped+=1;return Ok(JsStep::Pending);}}
                    }else{key.extend_from_slice(base.split(|v|*v==b'#').next().unwrap_or(base));key.extend_from_slice(b"#h5inline");key.extend_from_slice(alloc::format!("{:03}",ordinal).as_bytes());src.get(start..start.saturating_add(len)).ok_or("Stale script document")?.to_vec()};
                    if source.len()>crate::webjs::source_cap()||source.len()>crate::webjs::document_source_cap().saturating_sub(p.total){p.report.skipped+=1;return Ok(JsStep::Pending);}p.total+=source.len();
                    let session=p.session.as_mut().unwrap();
                    let source_len=source.len();if session.add_module(&key,source){p.module_keys.push(key);p.module_bytes.push(source_len);}else{p.report.skipped+=1;}
                    return Ok(JsStep::Pending);
                }
                crate::serial::metric("H5K: WEB_CORE_JS_PRELOAD_TICKS=",crate::platform::ticks().saturating_sub(p.stage_start));p.phase=8;p.index=0;p.stage_start=crate::platform::ticks();
            }
            2=>{
                let session=p.session.as_mut().unwrap();
                match p.work{
                    1=>{match session.poll_initial_eval(){
                        Ok(false)=>return Ok(JsStep::Pending),
                        Ok(true)=>{p.checkpoint=Self::js_checkpoint(p);p.work=2;},
                        Err("JavaScript exception - unsupported API or syntax")=>{p.report.errors+=1;p.report.module_errors+=1;Self::js_script_done(p);p.work=0;p.index+=1;},
                        Err(e)if js_slice_dead(e)=>{Self::js_script_done(p);return Ok(Self::js_degraded(p));},
                        Err(e)=>return Err(e)
                    }return Ok(JsStep::Pending);}
                    2=>{match session.start_job_batch(&mut p.checkpoint){Ok(())=>p.work=3,Err(e)if js_slice_dead(e)=>{Self::js_script_done(p);return Ok(Self::js_degraded(p));},Err(e)=>return Err(e)}return Ok(JsStep::Pending);}
                    3=>{match session.poll_job_batch(&mut p.checkpoint){Ok(Some(more))=>p.work=if more{2}else{4},Ok(None)=>{},Err(e)if js_slice_dead(e)=>{Self::js_script_done(p);return Ok(Self::js_degraded(p));},Err(e)=>return Err(e)}return Ok(JsStep::Pending);}
                    4=>{match session.finish_initial_module(){Ok(())=>p.work=5,Err(e)if js_slice_dead(e)=>{Self::js_script_done(p);return Ok(Self::js_degraded(p));},Err(e)=>return Err(e)}return Ok(JsStep::Pending);}
                    5=>{match session.poll_initial_eval(){Ok(false)=>return Ok(JsStep::Pending),Ok(true)=>{p.report.executed+=1;p.report.modules+=1;},Err("JavaScript exception - unsupported API or syntax")=>{p.report.errors+=1;p.report.module_errors+=1;},Err(e)if js_slice_dead(e)=>{Self::js_script_done(p);return Ok(Self::js_degraded(p));},Err(e)=>return Err(e)}
                        Self::js_script_done(p);p.work=0;p.index+=1;return Ok(JsStep::Pending);}
                    _=>{}
                }
                if p.index<p.module_keys.len()&&p.exec_ticks>=JS_EXEC_BUDGET_TICKS{
                    p.report.skipped_budget+=p.module_keys.len()-p.index;
                    crate::serial::metric("H5K: WEB_CORE_JS_SKIPPED_BUDGET=",p.report.skipped_budget as u64);
                    p.index=p.module_keys.len();
                }
                if let Some(key)=p.module_keys.get(p.index).cloned(){
                    crate::serial::metric("H5K: WEB_CORE_JS_MODULE_ORDINAL=",p.index as u64);
                    Self::js_arm_slice(p,3,p.index,p.module_bytes.get(p.index).copied().unwrap_or(0),100);
                    let session=p.session.as_mut().unwrap();
                    if session.is_native(){
                        match session.start_initial_module(&key){Ok(())=>p.work=1,Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)}
                        return Ok(JsStep::Pending);
                    }
                    let result=session.exec_module(&key);
                    Self::js_script_done(p);p.index+=1;
                    match result{Ok(())=>{p.report.executed+=1;p.report.modules+=1;},Err("JavaScript exception - unsupported API or syntax")=>{p.report.errors+=1;p.report.module_errors+=1;},Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)}
                    return Ok(JsStep::Pending);
                }
                crate::serial::metric("H5K: WEB_CORE_JS_MODULE_TOTAL_TICKS=",crate::platform::ticks().saturating_sub(p.stage_start));p.phase=3;p.index=0;
            }
            3|4=>{
                let session=p.session.as_mut().unwrap();
                if session.is_native(){match p.work{
                    1=>{match session.poll_initial_eval(){Ok(false)=>return Ok(JsStep::Pending),Ok(true)=>{p.work=2;p.checkpoint=Self::js_checkpoint(p);},Err("JavaScript exception - unsupported API or syntax")=>{p.report.errors+=1;p.work=0;p.phase+=1;},Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)}return Ok(JsStep::Pending);},
                    2=>{match session.start_job_batch(&mut p.checkpoint){Ok(())=>p.work=3,Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)}return Ok(JsStep::Pending);},
                    3=>{match session.poll_job_batch(&mut p.checkpoint){Ok(Some(more))=>{if more{p.work=2;}else{Self::js_script_done(p);p.work=0;p.phase+=1;}},Ok(None)=>{},Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)}return Ok(JsStep::Pending);},_=>{}
                }}
                let code=if p.phase==3{b"document.readyState='interactive';__h5fire('DOMContentLoaded');".as_slice()}else{b"document.readyState='complete';__h5fire('load');".as_slice()};
                Self::js_arm_slice(p,5,if p.phase==3{0}else{1},code.len(),500);
                let session=p.session.as_mut().unwrap();
                if session.is_native(){
                    match session.start_initial_eval(code){Ok(())=>p.work=1,Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)}
                    return Ok(JsStep::Pending);
                }
                match session.exec(code){Ok(())=>match session.drain_jobs(){Ok(())=>{},Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)},Err("JavaScript exception - unsupported API or syntax")=>p.report.errors+=1,Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)}p.phase+=1;
            }
            5=>{
                Self::js_arm_slice(p,6,0,0,500);
                let session=p.session.as_mut().unwrap();
                let mut count=[0u8;32];
                let n=match session.eval(b"String(__h5eventErrors)",&mut count){Ok(n)=>n,Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)};
                let event_errors=core::str::from_utf8(&count[..n]).ok().and_then(|v|v.parse::<usize>().ok()).ok_or("Invalid event error count")?;
                crate::serial::metric("H5K: WEB_CORE_JS_EVENT_ERRORS=",event_errors as u64);
                let session=p.session.as_mut().unwrap();
                if !session.is_native(){crate::serial::metric("H5K: WEB_CORE_JS_FUEL_USED=",session.fuel_used());}
                p.report.errors+=session.job_errors()+event_errors;p.report.essentials_done=p.essentials_done;
                p.report.exec_ticks=p.exec_ticks;
                crate::serial::metric("H5K: WEB_CORE_JS_EXEC_TICKS=",p.exec_ticks);
                let mut live=LivePage{session:p.session.take().ok_or("JavaScript pipeline completed")?,targets:core::mem::take(&mut p.targets),added:[None;8],next_timer:None,api_pending:false,navigation:None,channel_pending:false,workers:alloc::vec::Vec::new(),media:alloc::vec::Vec::new(),added_canvas:[None;8],autoload_done:false};
                p.report.changes=match self.sync_live(&mut live){Ok(n)=>n,Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)};
                match Self::refresh_timer(&mut live){Ok(())=>{},Err(e)if js_slice_dead(e)=>return Ok(Self::js_degraded(p)),Err(e)=>return Err(e)}
                return Ok(JsStep::Done(core::mem::take(&mut p.report),Some(live)));
            }
            _=>return Err("Invalid JavaScript pipeline stage"),
        }Ok(JsStep::Pending)
    }
    // Stage 7: pull dirty canvas op lists from JS and rasterise
    // into the block's photo slot. Ops are the compact arrays
    // recorded by web_bootstrap.js; coordinates are canvas-space
    // and scaled to the 480x270 photo box.
    fn sync_canvas(&mut self,live:&mut LivePage)->usize{
        let mut out=alloc::vec![0u8;524288];
        let n=match live.session.eval(b"__h5canvasSnapshot()",&mut out){Ok(n)=>n,Err(_)=>return 0};
        if n==0{return 0;}
        let Some(JVal::Arr(items))=jval_parse(&out[..n])else{return 0;};
        let mut changed=0usize;
        for item in &items{
            let (Some(id),Some(cw),Some(ch),Some(ops))=
                (jnum(item,"i"),jnum(item,"w"),jnum(item,"h"),jget(item,"ops"))else{continue;};
            let (cw,ch)=(cw as usize,ch as usize);
            if cw==0||ch==0||cw>2048||ch>2048{continue;}
            let block_index=if (id as usize)<1000{
                match live.targets.get(id as usize){Some(&i)=>i,None=>continue}
            }else{
                let slot=(id as usize)-1000;
                if slot>=8{continue;}
                match live.added_canvas[slot]{
                    Some(i)=>i,
                    None=>{
                        if self.count>=MAX{continue;}
                        let index=self.count;
                        let mut block=EMPTY;block.kind=2;block.canvas=true;
                        block.width_px=cw.min(1024)as u16;block.min_h=ch.min(600)as u16;
                        block.aspect_w=cw as u16;block.aspect_h=ch as u16;
                        self.text(&mut block,b"[Canvas] ");
                        self.push(&mut block);
                        if self.count<=index{continue;}
                        live.added_canvas[slot]=Some(index);index
                    }
                }
            };
            if self.blocks[block_index].image==0{
                if self.image_count>=image_cap(){continue;}
                let slot=self.image_count;
                self.image_urls[slot]=EMPTY_LINK;self.image_count+=1;
                self.blocks[block_index].image=(slot+1)as u8;
            }
            let slot=self.blocks[block_index].image as usize-1;
            let bg=self.blocks[block_index].anc_bg.or(self.blocks[block_index].bg)
                .or(self.page_bg).unwrap_or([255,255,255]);
            if let Some((w,h,px))=canvas_rasterize(cw,ch,ops,bg){
                if self.store_photo(slot,w,h,&px){changed+=1;}
            }
        }
        if changed>0{crate::serial::metric("H5K: BROWSER_CANVAS_PAINTED=",changed as u64);}
        changed
    }
    // Stage 8/9 channel dispatch: drain the JS channel queue
    // (worker start/message/terminate, websocket connect/send/
    // close, media load/play/pause/seek), drive workers and media,
    // poll websockets, and deliver events back into the page.
    // `fetch` is the desktop's bounded subresource fetch (same
    // closure shape as step_js external scripts); `ws` is the
    // desktop NIC websocket transport.
    pub fn dispatch_channels(&mut self,live:&mut LivePage,base:&[u8],
        mut fetch:impl FnMut(&Link)->Option<alloc::vec::Vec<u8>>,
        mut ws:impl FnMut(WsCmd)->WsEvent)->Result<usize,&'static str>{
        let mut changed=0usize;
        // Drain up to 16 queued commands per tick.
        for _ in 0..16{
            let mut buf=alloc::vec![0u8;131072];
            let n=live.session.eval(b"__h5channelNext()",&mut buf)?;
            if n==0{break;}
            let Some(entry)=jval_parse(&buf[..n])else{continue;};
            let kind=jstr(&entry,"kind").unwrap_or_default();
            let id=jnum(&entry,"id").unwrap_or(0.0)as u64;
            match kind.as_str(){
                "worker-start"=>{
                    let url=jstr(&entry,"url").unwrap_or_default();
                    let source=jstr(&entry,"source");
                    changed+=self.worker_start(live,base,id,&url,source,&mut fetch);
                }
                "worker-msg"=>{
                    let data=jstr(&entry,"data").unwrap_or_else(||"null".into());
                    self.worker_message(live,id,&data);
                }
                "worker-terminate"=>{
                    live.workers.retain(|w|w.id!=id);
                    crate::serial::line("H5K: BROWSER_WORKER_TERMINATED");
                }
                "ws-connect"=>{
                    let url=jstr(&entry,"url").unwrap_or_default();
                    let protocols=jget(&entry,"protocols")
                        .and_then(|v|if let JVal::Arr(a)=v{Some(a.iter().filter_map(|p|if let JVal::Str(s)=p{Some(s.as_bytes().to_vec())}else{None}).collect())}else{None})
                        .unwrap_or_default();
                    // CSP connect-src + mixed content for websockets.
                    let pol=policies();
                    let mixed=crate::webpolicy::mixed_content(base,url.as_bytes(),crate::webpolicy::Dest::Connect,&pol);
                    let effective=match mixed{
                        crate::webpolicy::Mixed::Block=>None,
                        crate::webpolicy::Mixed::Upgrade=>crate::webpolicy::upgraded(url.as_bytes()),
                        crate::webpolicy::Mixed::Allow=>Some(url.as_bytes().to_vec()),
                    };
                    match effective{
                        Some(eff) if crate::webpolicy::allows_all(&pol,crate::webpolicy::Dest::Connect,base,&eff,None)=>{
                            match ws(WsCmd::Connect{id,url:eff,protocols}){
                                WsEvent::Open(proto)=>{
                                    Self::channel_event(live,id,"ws-open",&proto,false)?;
                                    crate::serial::line("H5K: BROWSER_WS_OPEN");
                                }
                                _=>{
                                    Self::channel_event(live,id,"ws-error",b"",false)?;
                                    Self::channel_event(live,id,"ws-close",b"{\"code\":1006,\"reason\":\"connect failed\"}",false)?;
                                }
                            }
                        }
                        _=>{
                            self.csp_blocked+=1;
                            crate::serial::line("H5K: BROWSER_CSP_BLOCKED");
                            Self::channel_event(live,id,"ws-error",b"",false)?;
                            Self::channel_event(live,id,"ws-close",b"{\"code\":1006,\"reason\":\"blocked by policy\"}",false)?;
                        }
                    }
                }
                "ws-send"=>{
                    let data=jstr(&entry,"data").unwrap_or_default();
                    let binary=jbool(&entry,"binary");
                    let bytes=if binary{
                        crate::webpolicy::b64_decode(data.as_bytes()).unwrap_or_default()
                    }else{data.into_bytes()};
                    let _=ws(WsCmd::Send{id,data:bytes,binary});
                }
                "ws-close"=>{
                    let code=jnum(&entry,"code").unwrap_or(1000.0)as u16;
                    let reason=jstr(&entry,"reason").unwrap_or_default();
                    let _=ws(WsCmd::Close{id,code,reason:reason.into_bytes()});
                }
                "media-load"=>{
                    let bound=jnum(&entry,"bound").unwrap_or(-1.0)as i64;
                    let url=jstr(&entry,"url").unwrap_or_default();
                    if bound>=0{changed+=self.media_load(live,base,bound as usize,&url,&mut fetch);}
                }
                "media-play"=>{
                    let bound=jnum(&entry,"bound").unwrap_or(-1.0)as i64;
                    if bound>=0{changed+=self.media_play(live,base,bound as usize,&mut fetch);}
                }
                "media-pause"=>{
                    let bound=jnum(&entry,"bound").unwrap_or(-1.0)as i64;
                    if bound>=0{
                        if let Some(m)=live.media.iter_mut().find(|m|m.bound==bound as usize){
                            if m.playing{
                                m.offset_ms+=crate::platform::ticks().saturating_sub(m.started_tick)*10;
                                m.playing=false;
                                Self::media_event(live,bound as usize,"pause",None)?;
                            }
                        }
                    }
                }
                "media-seek"=>{
                    let bound=jnum(&entry,"bound").unwrap_or(-1.0)as i64;
                    let time=jnum(&entry,"time").unwrap_or(0.0);
                    if bound>=0{
                        if let Some(m)=live.media.iter_mut().find(|m|m.bound==bound as usize){
                            m.offset_ms=(time*1000.0)as u64;
                            m.started_tick=crate::platform::ticks();
                            m.frame=usize::MAX;
                        }
                        changed+=self.media_tick(live);
                    }
                }
                _=>{}
            }
        }
        // Poll workers for outbound messages / timers.
        let worker_ids:alloc::vec::Vec<u64>=live.workers.iter().map(|w|w.id).collect();
        for id in worker_ids{
            self.worker_poll(live,id);
        }
        // Poll websockets: the desktop transport reports events for
        // ids it holds; JS handler ids are discovered from the
        // channel handler map size via a bounded probe list the
        // desktop maintains itself through Poll with id 0 = any.
        for _ in 0..8{
            match ws(WsCmd::Poll{id:0}){
                WsEvent::None=>break,
                WsEvent::Message(data,binary)=>{
                    // Desktop encodes target id in the first 8 bytes.
                    if data.len()<8{break;}
                    let id=u64::from_le_bytes(data[..8].try_into().unwrap());
                    let payload=&data[8..];
                    if binary{
                        let encoded=crate::webpolicy::b64_encode(payload);
                        Self::channel_event(live,id,"ws-message",encoded.as_bytes(),true)?;
                    }else{
                        Self::channel_event(live,id,"ws-message",payload,false)?;
                    }
                    changed+=1;
                }
                WsEvent::Close(code,reason)=>{
                    if reason.len()<8{break;}
                    let id=u64::from_le_bytes(reason[..8].try_into().unwrap());
                    let text=alloc::format!("{{\"code\":{},\"reason\":{}}}",
                        code,alloc::string::String::from_utf8_lossy(&reason[8..]));
                    // reason embedded as JSON string via channel_event quoting of whole payload:
                    let payload=alloc::format!("{{\"code\":{},\"reason\":\"{}\"}}",code,
                        alloc::string::String::from_utf8_lossy(&reason[8..]).replace('"',""));
                    let _=text;
                    Self::channel_event(live,id,"ws-close",payload.as_bytes(),false)?;
                    changed+=1;
                }
                WsEvent::Error=>{
                    // Desktop encodes id in reason-less error as Poll
                    // returning Error once; JS error event needs an
                    // id, which the desktop supplies via Close.
                    break;
                }
                WsEvent::Open(_)=>break,
            }
        }
        if changed>0{
            live.session.drain_jobs()?;
            changed+=self.sync_live(live)?;
        }
        Self::refresh_timer(live)?;
        Ok(changed)
    }
    fn channel_event(live:&mut LivePage,id:u64,event:&str,data:&[u8],binary:bool)->Result<(),&'static str>{
        let mut cmd=alloc::format!("__h5channelEvent({},",id).into_bytes();
        js_quote(&mut cmd,event.as_bytes());cmd.push(b',');
        js_utf8_quote(&mut cmd,core::str::from_utf8(data).unwrap_or(""));
        cmd.extend_from_slice(if binary{b",true)"}else{b",false)"});
        live.session.exec(&cmd)
    }
    fn media_event(live:&mut LivePage,bound:usize,event:&str,detail:Option<&str>)->Result<(),&'static str>{
        let mut cmd=alloc::format!("__h5mediaEvent({},",bound).into_bytes();
        js_quote(&mut cmd,event.as_bytes());cmd.push(b',');
        cmd.extend_from_slice(detail.unwrap_or("null").as_bytes());
        cmd.push(b')');
        live.session.exec(&cmd)
    }
    fn worker_start(&mut self,live:&mut LivePage,base:&[u8],id:u64,url:&str,source:Option<alloc::string::String>,
        fetch:&mut impl FnMut(&Link)->Option<alloc::vec::Vec<u8>>)->usize{
        if live.workers.len()>=2{
            let _=Self::channel_event(live,id,"worker-error",b"Worker limit reached",false);
            return 0;
        }
        // Resolve source: blob:/data: inline, else same-origin fetch.
        let code:Option<alloc::vec::Vec<u8>>=if let Some(src)=source{
            if crate::webpolicy::allows_all(&policies(),crate::webpolicy::Dest::Worker,base,url.as_bytes(),None){
                Some(src.into_bytes())
            }else{None}
        }else if let Some(rest)=url.strip_prefix("data:"){
            // data:[mime][;base64],payload
            let (meta,payload)=match rest.split_once(','){Some(v)=>v,None=>("",rest)};
            if !crate::webpolicy::allows_all(&policies(),crate::webpolicy::Dest::Worker,base,url.as_bytes(),None){None}
            else if meta.ends_with(";base64"){crate::webpolicy::b64_decode(payload.as_bytes())}
            else{Some(payload.as_bytes().to_vec())}
        }else{
            match subresource_url(base,url.as_bytes(),crate::webpolicy::Dest::Worker,None){
                Some(link) if coreweb::same_origin(base,&link.url[..link.len])=>fetch(&link),
                _=>None,
            }
        };
        let Some(code)=code.filter(|c|!c.is_empty()&&c.len()<=262144)else{
            self.csp_blocked+=1;
            let _=Self::channel_event(live,id,"worker-error",b"Worker script blocked or unavailable",false);
            crate::serial::line("H5K: BROWSER_WORKER_BLOCKED");
            return 0;
        };
        // importScripts literal preload (bounded): fetch same-origin
        // scripts named in importScripts('...') and prepend them.
        let mut full=alloc::vec::Vec::new();
        {
            let text=alloc::string::String::from_utf8_lossy(&code);
            let mut rest=&text[..];
            let mut imports=0;
            while imports<4{
                let Some(at)=rest.find("importScripts")else{break;};
                rest=&rest[at+13..];
                let Some(open)=rest.find('(')else{break;};
                let Some(close)=rest[open..].find(')')else{break;};
                let args=&rest[open+1..open+close];
                for arg in args.split(','){
                    let arg=arg.trim().trim_matches(|c|c=='\''||c=='"');
                    if arg.is_empty(){continue;}
                    if let Some(link)=subresource_url(base,arg.as_bytes(),crate::webpolicy::Dest::Worker,None){
                        if coreweb::same_origin(base,&link.url[..link.len]){
                            if let Some(body)=fetch(&link){
                                if body.len()<=262144{full.extend_from_slice(&body);full.push(b'\n');}
                            }
                        }
                    }
                    imports+=1;
                }
                rest=&rest[open+close..];
            }
        }
        full.extend_from_slice(&code);
        let mut session=match crate::webjs::Session::for_page(512,false){
            Ok(s)=>s,Err(_)=>{
                let _=Self::channel_event(live,id,"worker-error",b"Worker engine unavailable",false);
                return 0;
            }
        };
        session.set_slice_ticks(600);
        let bootstrap=worker_bootstrap(base);
        if session.exec(&bootstrap).is_err()||session.exec(&full).is_err(){
            let _=Self::channel_event(live,id,"worker-error",b"Worker script failed",false);
            return 0;
        }
        let _=session.drain_jobs();
        live.workers.push(WorkerState{id,session:Some(session),started:crate::platform::ticks()});
        crate::serial::line("H5K: BROWSER_WORKER_STARTED");
        self.worker_poll(live,id);
        1
    }
    fn worker_message(&mut self,live:&mut LivePage,id:u64,data:&str){
        let Some(worker)=live.workers.iter_mut().find(|w|w.id==id)else{return;};
        if let Some(session)=worker.session.as_mut(){
            let cmd=alloc::format!("__h5workerDeliver({})",data);
            if session.exec(cmd.as_bytes()).is_ok(){
                let _=session.drain_jobs();
            }
        }
        self.worker_poll(live,id);
    }
    fn worker_poll(&mut self,live:&mut LivePage,id:u64){
        // Run due worker timers, then drain outbound messages.
        let mut outbound:alloc::vec::Vec<alloc::string::String>=alloc::vec::Vec::new();
        if let Some(worker)=live.workers.iter_mut().find(|w|w.id==id){
            if let Some(session)=worker.session.as_mut(){
                let now=crate::platform::ticks();
                let _=session.exec(alloc::format!("__h5runTimers({})",now).as_bytes());
                let _=session.drain_jobs();
                let mut buf=alloc::vec![0u8;131072];
                if let Ok(n)=session.eval(b"__h5workerOutbound()",&mut buf){
                    if let Some(JVal::Arr(items))=jval_parse(&buf[..n]){
                        for item in items{
                            if let JVal::Str(s)=item{outbound.push(s);}
                        }
                    }
                }
            }
        }
        for data in outbound{
            let _=Self::channel_event(live,id,"worker-message",data.as_bytes(),false);
            crate::serial::line("H5K: BROWSER_WORKER_MESSAGE");
        }
    }
    fn media_load(&mut self,live:&mut LivePage,base:&[u8],bound:usize,url:&str,
        fetch:&mut impl FnMut(&Link)->Option<alloc::vec::Vec<u8>>)->usize{
        // Already loaded for this bound element?
        if live.media.iter().any(|m|m.bound==bound&&m.info.is_some()){return 0;}
        let link=match subresource_url(base,url.as_bytes(),crate::webpolicy::Dest::Media,None){
            Some(l)=>l,None=>{
                let _=Self::media_event(live,bound,"error",Some("\"blocked by policy\""));
                return 0;
            }
        };
        let bytes=if link.url[..link.len].starts_with(b"data:"){
            let text=alloc::string::String::from_utf8_lossy(&link.url[..link.len]).into_owned();
            match text.split_once(','){
                Some((meta,payload)) if meta.ends_with(";base64")=>
                    crate::webpolicy::b64_decode(payload.as_bytes()),
                Some((_,payload))=>Some(payload.as_bytes().to_vec()),
                None=>None,
            }
        }else{fetch(&link)};
        let Some(bytes)=bytes.filter(|b:&alloc::vec::Vec<u8>|!b.is_empty()&&b.len()<=4*1024*1024)else{
            let _=Self::media_event(live,bound,"error",Some("\"media fetch failed\""));
            return 0;
        };
        let Some(info)=crate::webmedia::probe(&bytes)else{
            let _=Self::media_event(live,bound,"error",Some("\"unsupported media container\""));
            crate::serial::line("H5K: BROWSER_MEDIA_UNSUPPORTED");
            return 0;
        };
        crate::serial::line(&alloc::format!("H5K: BROWSER_MEDIA_PROBED={}",info.summary()));
        let detail=alloc::format!("{{duration:{},width:{},height:{},renderable:{}}}",
            info.duration_ms as f64/1000.0,info.width,info.height,info.renderable());
        let looping=live.targets.get(bound)
            .and_then(|&i|{let media=self.blocks[i].media;
                if media>0{self.media_flags.get(media as usize-1).copied()}else{None}})
            .is_some_and(|f|f&2!=0);
        live.media.retain(|m|m.bound!=bound);
        live.media.push(MediaState{bound,info:Some(info),bytes,playing:false,
            started_tick:0,offset_ms:0,frame:usize::MAX,looping});
        let _=Self::media_event(live,bound,"loadedmetadata",Some(&detail));
        let renderable=live.media.last().and_then(|m|m.info.as_ref()).is_some_and(|i|i.renderable());
        if renderable{
            let _=Self::media_event(live,bound,"canplay",None);
            // Paint first frame as the poster.
            self.media_paint(live,bound,0);
        }
        1
    }
    fn media_play(&mut self,live:&mut LivePage,base:&[u8],bound:usize,
        fetch:&mut impl FnMut(&Link)->Option<alloc::vec::Vec<u8>>)->usize{
        if !live.media.iter().any(|m|m.bound==bound&&m.info.is_some()){
            // Load from the element's recorded media URL first.
            let url=live.targets.get(bound).and_then(|&i|{
                let media=self.blocks[i].media;
                if media>0{self.media_urls.get(media as usize-1).copied()}else{None}
            });
            if let Some(link)=url{
                let url=alloc::string::String::from_utf8_lossy(&link.url[..link.len]).into_owned();
                self.media_load(live,base,bound,&url,fetch);
            }
        }
        let renderable=live.media.iter().find(|m|m.bound==bound)
            .and_then(|m|m.info.as_ref()).is_some_and(|i|i.renderable());
        if !renderable{
            let _=Self::media_event(live,bound,"error",
                Some("\"no decoder for this codec (metadata only)\""));
            return 0;
        }
        if let Some(m)=live.media.iter_mut().find(|m|m.bound==bound){
            m.playing=true;m.started_tick=crate::platform::ticks();
        }
        let _=Self::media_event(live,bound,"playing",None);
        crate::serial::line("H5K: BROWSER_MEDIA_PLAYING");
        1
    }
    fn media_paint(&mut self,live:&LivePage,bound:usize,frame:usize)->bool{
        let Some(m)=live.media.iter().find(|m|m.bound==bound)else{return false;};
        let Some(info)=m.info.as_ref()else{return false;};
        let Some(sample)=info.frame_samples.get(frame)else{return false;};
        let Some(&block_index)=live.targets.get(bound)else{return false;};
        if self.blocks[block_index].image==0{
            if self.image_count>=image_cap(){return false;}
            let slot=self.image_count;
            self.image_urls[slot]=EMPTY_LINK;self.image_count+=1;
            self.blocks[block_index].image=(slot+1)as u8;
        }
        let slot=self.blocks[block_index].image as usize-1;
        let data=&m.bytes[sample.offset..sample.offset+sample.size];
        self.load_image(slot,data)
    }
    /// Advance playing MJPEG media; called from the desktop timer
    /// tick. Returns changed count for redraw.
    pub fn media_tick(&mut self,live:&mut LivePage)->usize{
        let now=crate::platform::ticks();
        let mut changed=0usize;
        let bounds:alloc::vec::Vec<usize>=live.media.iter()
            .filter(|m|m.playing).map(|m|m.bound).collect();
        for bound in bounds{
            let (frame,ended,time_ms)={
                let Some(m)=live.media.iter_mut().find(|m|m.bound==bound)else{continue;};
                let Some(info)=m.info.as_ref()else{continue;};
                if info.frame_samples.is_empty(){continue;}
                let elapsed=m.offset_ms+now.saturating_sub(m.started_tick)*10;
                if elapsed>=info.duration_ms&&info.duration_ms>0{
                    if m.looping{
                        m.offset_ms=0;m.started_tick=now;m.frame=usize::MAX;
                        (0,false,0)
                    }else{
                        m.playing=false;
                        (info.frame_samples.len()-1,true,info.duration_ms)
                    }
                }else{
                    let frame=info.frame_samples.iter().rposition(|s|s.pts_ms<=elapsed).unwrap_or(0);
                    (frame,false,elapsed)
                }
            };
            let current=live.media.iter().find(|m|m.bound==bound).map(|m|m.frame).unwrap_or(usize::MAX);
            if frame!=current{
                if self.media_paint(live,bound,frame){changed+=1;}
                if let Some(m)=live.media.iter_mut().find(|m|m.bound==bound){m.frame=frame;}
                let detail=alloc::format!("{{time:{}}}",time_ms as f64/1000.0);
                let _=Self::media_event(live,bound,"timeupdate",Some(&detail));
            }
            if ended{
                let _=Self::media_event(live,bound,"ended",None);
                crate::serial::line("H5K: BROWSER_MEDIA_ENDED");
                changed+=1;
            }
        }
        changed
    }
    /// Autoplay/preload driver: load recorded media URLs for bound
    /// media elements (metadata + poster frame), start autoplay
    /// when renderable. Called once after JS settles.
    pub fn media_autoload(&mut self,live:&mut LivePage,base:&[u8],
        mut fetch:impl FnMut(&Link)->Option<alloc::vec::Vec<u8>>)->usize{
        if live.autoload_done{return 0;}
        live.autoload_done=true;
        let mut changed=0usize;
        let targets:alloc::vec::Vec<(usize,Link)>=live.targets.iter().enumerate()
            .filter_map(|(bound,&i)|{
                let b=&self.blocks[i];
                if b.media>0{
                    self.media_urls.get(b.media as usize-1).copied().map(|l|(bound,l))
                }else{None}
            }).collect();
        for (bound,link) in targets{
            let flags=live.targets.get(bound)
                .and_then(|&i|{let media=self.blocks[i].media;
                    if media>0{self.media_flags.get(media as usize-1).copied()}else{None}})
                .unwrap_or(0);
            if !live.media.iter().any(|m|m.bound==bound){
                let url=alloc::string::String::from_utf8_lossy(&link.url[..link.len]).into_owned();
                changed+=self.media_load(live,base,bound,&url,&mut fetch);
            }
            // Autoplay (muted or not: no audio output exists, so the
            // usual audible-autoplay block has nothing to protect).
            if flags&1!=0{
                changed+=self.media_play(live,base,bound,&mut fetch);
            }
        }
        if changed>0{
            let _=live.session.drain_jobs();
            changed+=self.sync_live(live).unwrap_or(0);
        }
        changed
    }
    fn sync_live(&mut self,live:&mut LivePage)->Result<usize,&'static str>{
        use alloc::vec::Vec;
        let mut output=Vec::new();let cap=(live.targets.len()+8)*769;output.try_reserve_exact(cap).map_err(|_|"DOM result buffer allocation")?;output.resize(cap,0);
        let n=live.session.eval(b"__h5snapshot()",&mut output)?;let values:Vec<&[u8]>=output[..n].split(|b|*b==31).collect();
        if values.len()!=live.targets.len()+8{return Err("Invalid DOM result");}
        let mut changed=0;
        // Cycle 2 sync-back: snapshot values are text + RS + flags
        // (H = hidden/removed/display:none, then optional #rrggbb
        // colour and background from element.style).
        let apply=|b:&mut Block,value:&[u8]|->bool{
            let split=value.iter().position(|v|*v==30).unwrap_or(value.len());
            let mut buf=[0u8;TEXT];let len=js_text(&value[..split],&mut buf);
            let flags=&value[split..];
            let mut dirty=false;
            if b.kind<2&&&b.buf[..b.len]!=&buf[..len]{b.buf=buf;b.len=len;dirty=true;}
            // Live DOM stage 2: hidden is reversible when JS set it.
            if flags.contains(&b'H'){if !b.hidden{b.hidden=true;b.gone=true;b.js_hidden=true;dirty=true;}}
            else if b.js_hidden{b.hidden=false;b.gone=false;b.js_hidden=false;dirty=true;}
            for part in flags.split(|v|*v==b';'){
                if part.len()>1&&part[0]==b'F'{
                    if let Ok(px)=core::str::from_utf8(&part[1..]).unwrap_or("").parse::<u8>(){
                        if px>=8&&b.font_px!=px{b.font_px=px;dirty=true;}
                    }
                }else if part==b"B"{if b.font_bold!=Some(true){b.font_bold=Some(true);dirty=true;}}
                else if part.len()==2&&part[0]==b'A'{
                    let a=match part[1]{b'c'=>1,b'r'=>2,_=>0};
                    if b.align!=a{b.align=a;dirty=true;}
                }
            }
            let mut hexes=flags.windows(7).filter(|w|w[0]==b'#'&&w[1..].iter().all(|c|c.is_ascii_hexdigit()));
            if let Some(h)=hexes.next(){if let Some(c)=rgb(h){if b.color!=Some(c){b.color=Some(c);dirty=true;}}}
            if let Some(h)=hexes.next(){if let Some(c)=rgb(h){if b.bg!=Some(c){b.bg=Some(c);dirty=true;}}}
            dirty
        };
        for (&i,value) in live.targets.iter().zip(&values){if apply(&mut self.blocks[i],value){changed+=1;}}
        for (i,value) in values[live.targets.len()..].iter().enumerate(){
            let split=value.iter().position(|v|*v==30).unwrap_or(value.len());
            let mut buf=[0u8;TEXT];let len=js_text(&value[..split],&mut buf);
            if let Some(index)=live.added[i]{if apply(&mut self.blocks[index],value){changed+=1;}}
            else if len>0&&self.count<MAX{
                // Fragment-inserted element (insertAdjacentHTML):
                // keep its tag semantics (H1 is a heading, not body
                // text), inherit the page column geometry/align of
                // the first visible block (example.com centred
                // column), and honour afterbegin/beforebegin order
                // by inserting at the front instead of appending.
                let flags=&value[split..];
                let mut tag:&[u8]=b"";let mut pre=false;
                for part in flags.split(|v|*v==b';'){
                    if part.len()>1&&part[0]==b'T'{tag=&part[1..];}
                    if part==b"Ppre"{pre=true;}
                }
                let mut block=EMPTY;block.buf=buf;block.len=len;
                if !tag.is_empty(){
                    if let Some(first)=self.blocks[..self.count].iter().find(|b|!b.hidden&&b.len>0){
                        block.align=first.align;block.off_x=first.off_x;block.cont_w=first.cont_w;
                        block.anc_bg=first.anc_bg;block.anc_w=first.anc_w;block.anc_center=first.anc_center;
                        block.bg=first.bg;block.color=first.color;block.font_px=first.font_px;
                        block.font_face=first.font_face;block.line_h_pct=first.line_h_pct;
                    }
                    match tag{
                        b"H1"=>{block.kind=1;block.font_px=32;block.mar_v=12;}
                        b"H2"=>{block.kind=1;block.font_px=24;block.mar_v=10;}
                        b"H3"|b"H4"=>{block.kind=1;block.font_px=19;block.mar_v=8;}
                        _=>{}
                    }
                }
                if pre{
                    // Shift existing blocks right; bound targets and
                    // previously added indices follow their blocks.
                    let mut j=self.count;
                    while j>0{self.blocks[j]=self.blocks[j-1];j-=1;}
                    self.blocks[0]=block;self.count+=1;
                    for t in live.targets.iter_mut(){*t+=1;}
                    for a in live.added.iter_mut(){if let Some(x)=a{*x+=1;}}for a in live.added_canvas.iter_mut(){if let Some(x)=a{*x+=1;}}
                    live.added[i]=Some(0);
                    let _=apply(&mut self.blocks[0],value);changed+=1;
                }else{
                    let index=self.count;self.push(&mut block);
                    if self.count>index{live.added[i]=Some(index);let _=apply(&mut self.blocks[index],value);changed+=1;}
                }
            }
        }
        let changed=changed+self.sync_canvas(live);
        Ok(changed)
    }
    fn refresh_timer(live:&mut LivePage)->Result<(),&'static str>{let mut out=[0u8;32];let n=live.session.eval(b"__h5next()",&mut out)?;let text=core::str::from_utf8(&out[..n]).map_err(|_|"Invalid timer deadline")?;live.next_timer=if text=="-1"{None}else{Some(text.parse::<u64>().map_err(|_|"Invalid timer deadline")?)};let n=live.session.eval(b"String(__h5requests.size>0)",&mut out)?;live.api_pending=&out[..n]==b"true";
        let n=live.session.eval(b"String(typeof __h5channelPending==='function'&&__h5channelPending())",&mut out)?;live.channel_pending=&out[..n]==b"true";
        let mut target=[0u8;crate::http::URL_CAP];let n=live.session.eval(b"__h5readNavigation()",&mut target)?;if n>0&&n<=target.len(){let mut link=EMPTY_LINK;link.url[..n].copy_from_slice(&target[..n]);link.len=n;live.navigation=Some(link);}Ok(())}
    // Read one request from the document's private queue. The host validates the URL
    // independently of all JavaScript-visible state. Only bounded UTF-8 text is returned.
    pub fn dispatch_api(&mut self,live:&mut LivePage,base:&[u8],mut fetch:impl FnMut(&ApiRequest)->Option<(u16,alloc::vec::Vec<u8>,alloc::vec::Vec<(alloc::vec::Vec<u8>,alloc::vec::Vec<u8>)>)>,mut cookie_write:impl FnMut(&[u8]))->Result<(bool,usize),&'static str>{
        // Drain document.cookie writes into the host jar first.
        let mut cw=[0u8;8192];if let Ok(n)=live.session.eval(b"__h5takeCookieWrites()", &mut cw){
            if let Ok(text)=core::str::from_utf8(&cw[..n]){
                for w in json_string_array(text){cookie_write(w.as_bytes());}
            }
        }
        let mut request=alloc::vec![0u8;131072];
        let n=live.session.eval(b"__h5requestNext()",&mut request)?;
        if n==0{Self::refresh_timer(live)?;return Ok((false,0));}
        let text=core::str::from_utf8(&request[..n]).map_err(|_|"Invalid API request")?;
        let id=json_num(text,"id").filter(|&id|(1..=64).contains(&id)).ok_or("Invalid API request ID")?;
        let url=json_field(text,"url").ok_or("Invalid API URL")?;
        let method=json_field(text,"method").unwrap_or_else(||alloc::string::String::from("GET"));
        let body=json_field(text,"body").unwrap_or_default();
        let creds_mode=json_field(text,"creds").unwrap_or_else(||alloc::string::String::from("same-origin"));
        let headers=json_header_pairs(text);
        let mut target=[0u8;crate::http::URL_CAP];
        // Stage 10: connect-src + mixed content gate, then CORS for
        // cross-origin fetch/XHR (preflight + ACAO in desktop/net,
        // actual-response check + exposed-header filter here).
        let pol=policies();
        let resolved=crate::http::resolve_url(base,url.as_bytes(),&mut target)
            .map(|n|target[..n].to_vec());
        let resolved=resolved.and_then(|t|{
            match crate::webpolicy::mixed_content(base,&t,crate::webpolicy::Dest::Connect,&pol){
                crate::webpolicy::Mixed::Block=>{crate::serial::line("H5K: BROWSER_MIXED_BLOCKED");None}
                crate::webpolicy::Mixed::Upgrade=>crate::webpolicy::upgraded(&t),
                crate::webpolicy::Mixed::Allow=>Some(t),
            }
        }).filter(|t|{
            let ok=crate::webpolicy::allows_all(&pol,crate::webpolicy::Dest::Connect,base,t,None);
            if !ok{crate::serial::line("H5K: BROWSER_CSP_BLOCKED");}
            ok
        });
        let origin=crate::webpolicy::origin_of(base).unwrap_or_default();
        let mut cors=false;let mut credentialed=false;
        let result=resolved.and_then(|t|{
            let same=crate::hi5webcore::same_origin(base,&t);
            cors=!same;
            credentialed=creds_mode=="include"||(same&&creds_mode!="omit");
            let creds=creds_mode!="omit"&&(same||creds_mode=="include");
            fetch(&ApiRequest{url:t,method:method.clone().into_bytes(),body:body.into_bytes(),
                headers:headers.clone(),creds,origin:origin.clone().into_bytes(),cors})
        });
        let result=result.and_then(|(status,body,hdrs)|{
            if !cors{return Some((status,body,hdrs));}
            if !crate::webpolicy::cors_response_allows(&hdrs,origin.as_bytes(),credentialed){
                crate::serial::line("H5K: BROWSER_CORS_BLOCKED");
                return None;
            }
            crate::serial::line("H5K: BROWSER_CORS_OK");
            let hdrs=crate::webpolicy::cors_exposed_headers(&hdrs,credentialed);
            Some((status,body,hdrs))
        });
        let mut command=alloc::format!("__h5requestDone({},",id).into_bytes();
        let mut success=false;
        if let Some((status,body,hdrs))=result{
            if (200..=599).contains(&status)&&body.len()<=65536{
                if let Ok(text)=core::str::from_utf8(&body){
                    command.extend_from_slice(alloc::format!("{},",status).as_bytes());
                    js_utf8_quote(&mut command,text);
                    command.push(b',');command.push(b'[');
                    for (i,(k,v)) in hdrs.iter().enumerate(){
                        if i>0{command.push(b',');}
                        command.push(b'[');js_quote(&mut command,k);command.push(b',');
                        js_utf8_quote(&mut command,core::str::from_utf8(v).unwrap_or(""));command.push(b']');
                    }
                    command.push(b']');success=true;
                }
            }
        }
        if !success{command.extend_from_slice(b"0,' ',[]");}
        command.push(b')');live.session.exec(&command)?;live.session.drain_jobs()?;let changed=self.sync_live(live)?;Self::refresh_timer(live)?;Ok((success,changed))
    }
    pub fn dispatch_timers(&mut self,live:&mut LivePage,now:u64)->Result<(usize,usize),&'static str>{
        live.session.short_calls(true);
        let result=(||{let cmd=alloc::format!("__h5runTimers({})",now);let mut out=[0u8;8];let n=live.session.eval(cmd.as_bytes(),&mut out)?;let ran=core::str::from_utf8(&out[..n]).ok().and_then(|v|v.parse::<usize>().ok()).filter(|&v|v<=4).ok_or("Invalid timer result")?;live.session.drain_jobs()?;let mut errors=[0u8;32];let n=live.session.eval(b"String(__h5timerErrors)",&mut errors)?;let count=core::str::from_utf8(&errors[..n]).ok().and_then(|v|v.parse::<u32>().ok()).ok_or("Invalid timer error count")?;if count>0{crate::serial::metric("H5K: WEB_CORE_JS_TIMER_ERRORS=",count as u64);live.session.exec(b"__h5timerErrors=0")?;}let changed=if ran>0{self.sync_live(live)?}else{0};Self::refresh_timer(live)?;Ok((ran,changed))})();
        live.session.short_calls(false);result
    }
    pub fn click_id(&self,width:usize,y:usize,floor:usize,scroll:usize,x:usize,click:usize)->Option<([u8;32],usize)>{let b=self.cell_hit(width,y,floor,scroll,x,click)?;if b.id_len==0||b.hidden||b.kind>=2||b.link!=0{return None;}Some((b.id,b.id_len))}
    pub fn first_button(&self)->Option<([u8;32],usize)>{self.blocks[..self.count].iter().find(|b|b.button&&b.id_len>0&&b.len>0&&b.kind<2&&!b.hidden).map(|b|(b.id,b.id_len))}
    pub fn dispatch_click(&mut self,live:&mut LivePage,id:&[u8])->Result<(bool,usize),&'static str>{
        if !live.targets.iter().any(|&i|{let b=&self.blocks[i];&b.id[..b.id_len]==id}){return Ok((false,0));}
        live.session.exec(alloc::format!("__h5advance({})",crate::platform::ticks()).as_bytes())?;
        let mut cmd=alloc::vec::Vec::new();cmd.extend_from_slice(b"String(__h5nodes[");js_quote(&mut cmd,id);cmd.extend_from_slice(b"]?.__click()===true)");
        let mut out=[0u8;8];let n=live.session.eval(&cmd,&mut out)?;if &out[..n]!=b"true"{return Ok((false,0));}
        live.session.drain_jobs()?;let changed=self.sync_live(live)?;Self::refresh_timer(live)?;Ok((true,changed))
    }

    fn store_photo(&mut self,i:usize,w:usize,h:usize,bytes:&[u8])->bool{
        if w==0||h==0||w>PIX_W||h>PIX_H||bytes.len()<w*h*3{return false;}
        let len=w*h*3;
        if i<BASE_IMAGES{let photo=unsafe{&mut (*core::ptr::addr_of_mut!(PHOTOS))[i]};if photo.w==0{self.loaded_images+=1;}photo.bytes[..len].copy_from_slice(&bytes[..len]);photo.w=w;photo.h=h;}
        else{let mut data=alloc::vec::Vec::new();if data.try_reserve_exact(len).is_err(){return false;}data.extend_from_slice(&bytes[..len]);let slot=unsafe{&mut (*core::ptr::addr_of_mut!(EXTRA_PHOTOS))[i-BASE_IMAGES]};if slot.is_none(){self.loaded_images+=1;}*slot=Some(alloc::rc::Rc::new(ExtraPhoto{w,h,bytes:data}));}
        true
    }
    pub fn load_image(&mut self,i:usize,bytes:&[u8])->bool{
        if i>=self.image_count||i>=image_cap(){return false;}
        // External SVG (batch 3): sniff the root element, rasterise with
        // the referencing block's declared size / background / colour.
        let head=&bytes[..bytes.len().min(1024)];
        if head.windows(4).any(|w|w.eq_ignore_ascii_case(b"<svg")){
            let block=self.blocks[..self.count].iter().find(|b|b.image as usize==i+1).copied().unwrap_or(EMPTY);
            let want_w=block.width_px as usize;
            let want_h=block.min_h as usize;
            return match svg_rasterize(bytes,want_w,want_h,block.anc_bg.or(block.bg).unwrap_or([255,255,255]),block.color.unwrap_or([0,0,0])){
                Some((w,h,px))=>self.store_photo(i,w,h,&px),
                None=>false,
            };
        }
        let scratch=unsafe{&mut *core::ptr::addr_of_mut!(IMAGE_SCRATCH)};let mut w=0u32;let mut h=0u32;
        if unsafe{hi5_image_decode(bytes.as_ptr(),bytes.len(),scratch.as_mut_ptr(),PIX_CAP,&mut w,&mut h)}!=1||w==0||h==0||w as usize>PIX_W||h as usize>PIX_H{return false;}
        let(w,h)=(w as usize,h as usize);
        self.store_photo(i,w,h,&scratch[..w*h*3])
    }
    fn cols(b:&Block,width:usize)->usize{if matches!(b.kind,3|4){return TEXT;}(width.saturating_sub((b.padding as usize+b.margin as usize)*2)/if b.kind==1{14}else{9}).clamp(8,TEXT)}
    fn font_size(b:&Block)->u32{if b.font_px>0{let n=(b.font_px as u32).clamp(8,64);if b.kind==1&&n<18{20}else{n}}else if b.kind==1{24}else{16}}
    fn font_bold(b:&Block)->bool{b.font_bold.unwrap_or(b.kind==1)}
    fn text_width(b:&Block,t:&[u8])->usize{crate::webfont::measure(b.font_face,Self::font_bold(b),Self::font_size(b),t).unwrap_or_else(||crate::web_text::measure(t,Self::font_size(b),Self::font_bold(b)))}
    fn height(b:&Block)->usize{
        // Batch 5: line height was 2x font size per wrapped line. Normal
        // is 5/4 of the font size; declared line-height (unitless factor
        // or px/rem length) wins. Controls keep their fixed height.
        let line=if matches!(b.kind,3|4){38}
            else if b.line_h_px>0{b.line_h_px as usize}
            else if b.line_h_pct>0{(Self::font_size(b) as usize*b.line_h_pct as usize/100).max(8)}
            else{(Self::font_size(b) as usize*5/4).max(12)};
        // Glyph cell needs font+4; declared line-height:1 rows clipped
        // HN nav / Bing results text in cycle-1 screenshots.
        let line=if matches!(b.kind,3|4){line}else{line.max(Self::font_size(b) as usize+4)};
        // Controls: the 38px base already includes vertical padding;
        // adding pad_v again made search inputs ~60px tall
        // (Wikipedia). Declared font size still grows the control.
        if matches!(b.kind,3|4){
            if b.min_h>0{return (b.min_h as usize).clamp(24,72)+(2*b.mar_v as usize).min(12);}
            return line.max(Self::font_size(b) as usize+18).clamp(34,52)+(2*b.mar_v as usize).min(12);
        }
        line+(2*(b.pad_v.max(b.padding.min(12)) as usize+b.mar_v as usize)).min(40)
    }
    fn box_width(b:&Block,w:usize)->usize{let mut n=w;if b.width_px>0{n=n.min(b.width_px as usize);}if b.width_pct>0{n=n.min(w*b.width_pct as usize/100);}if b.max_px>0{n=n.min(b.max_px as usize);}if b.max_pct>0{n=n.min(w*b.max_pct as usize/100);}n.max(1)}
    fn photo(b:&Block)->Option<PhotoView<'static>>{let i=(b.image as usize).checked_sub(1)?;if i<BASE_IMAGES{let p=unsafe{&(*core::ptr::addr_of!(PHOTOS))[i]};(p.w>0&&p.h>0).then_some(PhotoView{w:p.w,h:p.h,bytes:&p.bytes})}else{let p=unsafe{(&*core::ptr::addr_of!(EXTRA_PHOTOS)).get(i-BASE_IMAGES)?.as_deref()?};Some(PhotoView{w:p.w,h:p.h,bytes:&p.bytes})}}
    // Batch 4: declared CSS/attribute size is honoured exactly. The old
    // code treated any declared width as "fill the column", so a 16px nav
    // SVG icon (width_px set from CSS or from its raster) displayed at
    // column width. Percentage widths resolve against the column, max-*
    // caps apply, and small intrinsic images are never upscaled.
    fn image_size(b:&Block,p:&PhotoView<'_>,width:usize)->(usize,usize){
        let max=width.saturating_sub(8).max(1);
        // Absolutely-positioned icon sized 100%x100% of its button
        // (GOV.UK search submit): no containing-block geometry in the
        // flat model, so display at intrinsic raster size, never
        // column-wide.
        let mut desired=if b.abs_pos&&b.width_pct>=100&&p.w<=96{p.w.min(max)}
            else if b.width_px>0{(b.width_px as usize).min(max)}
            else if b.width_pct>0{(max*b.width_pct as usize/100).max(1)}
            else{p.w.min(max)};
        if b.max_px>0{desired=desired.min(b.max_px as usize);}
        if b.max_pct>0{desired=desired.min((max*b.max_pct as usize/100).max(1));}
        // Hero/card images may upscale to the caps; icons/logos may not.
        let cap_w=if p.w<=96&&p.h<=96{p.w}else{480};
        let cap_h=if p.w<=96&&p.h<=96{p.h}else{260};
        let w=desired.min(cap_w).min(cap_h*p.w/p.h).max(1);
        (w,(w*p.h/p.w).max(1))
    }
    fn small_image(b:&Block)->bool{
        b.kind==2&&Self::photo(b).is_some_and(|p|p.w<=64&&p.h<=64)
            &&(b.width_px==0||b.width_px<=64)&&(b.width_pct==0||b.width_pct<=25||b.abs_pos)
    }
    // Batch 5: intrinsic (max-content-ish) width for flex/packing/grid-auto.
    // Controls and images were rejected by the flex former and packing, so a
    // search input+button could never share a row. Declared width wins;
    // otherwise placeholder/label/alt text plus control padding, bounded.
    fn intrinsic_width(b:&Block,width:usize)->usize{
        let declared=if b.width_px>0{Some(b.width_px as usize)}
            else if b.width_pct>0&&b.width_pct<100{Some((width*b.width_pct as usize/100).max(1))}
            else{None};
        let mut w=match b.kind{
            2=>declared.unwrap_or_else(||Self::photo(b).map_or_else(||(Self::text_width(b,&b.buf[..b.len])+12).clamp(24,240),|p|Self::image_size(b,&p,width).0+6)),
            3=>declared.unwrap_or_else(||(Self::text_width(b,trim(&b.buf[..b.len]))+28).clamp(140,320)),
            4=>declared.unwrap_or_else(||if b.indent_hidden{50}else{(Self::text_width(b,trim(&b.buf[..b.len]))+36).max(64)}),
            // Plain inline fragments carry no phantom padding: the
            // old +8px per fragment detached punctuation and spaced
            // prose links apart (Wikipedia "Wikipedia ," / "edit .").
            // Draw inset is padding+margin only (CSS text has no
            // phantom 3px inset; that inset plus text+2 dropped the
            // last glyph of every packed fragment, HN/Wikipedia
            // cycle-710c). text+2 leaves a 2px gap to the next cell.
            _=>Self::text_width(b,&b.buf[..b.len])
                +2*(b.padding as usize+b.margin as usize)
                +if b.padding>0||b.margin>0{8}else{2},
        };
        if b.max_px>0{w=w.min(b.max_px as usize);}
        if b.max_pct>0{w=w.min((width*b.max_pct as usize/100).max(1));}
        if b.min_px>0{w=w.max((b.min_px as usize).min(width));}
        w.max(1)
    }
    // Batch 5: control paint uses declared background/colour (contrast
    // guarded) instead of unconditional grey/dark.
    fn control_paint(b:&Block,_focused:bool)->(Color,Color){
        let fill=b.bg.unwrap_or(if b.kind==3{[255,255,255]}else{[227,231,237]});
        let mut ink=b.color.unwrap_or([30,34,40]);
        let lum=|c:Color|(299*c[0]as i32+587*c[1]as i32+114*c[2]as i32)/1000;
        if (lum(ink)-lum(fill)).abs()<45{ink=if lum(fill)>128{[30,34,40]}else{[240,243,247]};}
        (fill,ink)
    }
    fn cell_height(b:&Block,width:usize)->usize{
        if let Some(p)=Self::photo(b){return Self::image_size(b,&p,width).1+8;}
        if b.aspect_w>0&&b.aspect_h>0&&(b.kind==2||b.video){
            let w=if b.width_px>0{(b.width_px as usize).min(width)}else{width.min(480)};
            return (w*b.aspect_h as usize/b.aspect_w as usize).clamp(24,360)+8;
        }
        Self::height(b)
    }
    fn line_end(b:&Block,width:usize,off:usize)->usize{
        if Self::photo(b).is_some()||matches!(b.kind,3|4)||b.nowrap{return b.len;}
        // Poster-less video/image placeholder text wraps like prose.
        let avail=width.saturating_sub(2*(b.padding as usize+b.margin as usize)+2);
        let end=off+crate::webfont::fit(b.font_face,Self::font_bold(b),Self::font_size(b),&b.buf[off..b.len],avail).unwrap_or_else(||crate::web_text::fit(&b.buf[off..b.len],Self::font_size(b),Self::font_bold(b),avail));
        // Wrap at word boundaries: a fit that lands mid-word (visible
        // once real webfont metrics replaced atlas estimates on the
        // GOV.UK hero) backs off to the last space in the line, unless
        // the word itself is longer than the line.
        if end<b.len&&end>off&&b.buf[end]!=b' '&&b.buf[end-1]!=b' '{
            if let Some(sp)=b.buf[off..end].iter().rposition(|c|*c==b' '){
                if sp>0{return off+sp+1;}
            }
        }
        end
    }
    fn group_at(b:&Block,level:usize)->LayoutGroup{
        if level<(b.outer_len as usize){return b.outer[level];}
        if level==b.outer_len as usize{return LayoutGroup{id:b.group,item:b.item,cols:b.group_cols,tracks:b.group_tracks,gap:b.group_gap,justify:b.group_justify,max_w:b.group_max,center:b.group_center,align:b.group_align,off:b.group_off,wrap:b.group_wrap,basis_px:b.basis_px,basis_pct:b.basis_pct,grow:b.flex_grow,colspan:b.colspan};}
        NO_GROUP
    }
    fn card_height(&self,cell:&Cell,level:usize)->usize{
        let(mut i,mut off,mut h)=(cell.index,0,0usize);
        while let Some(row)=self.next_row_in(cell.w,&mut i,&mut off,cell.last,level){h=h.saturating_add(row.h);if h>1600{break;}}
        h
    }
    // A single row iterator is used by rendering, scrolling and hit-testing.
    // Horizontal layout is deliberately limited to simple consecutive one-block siblings.
    fn next_row(&self,width:usize,index:&mut usize,offset:&mut usize)->Option<LayoutRow>{self.next_row_in(width,index,offset,self.count,0)}
    fn next_row_in(&self,width:usize,index:&mut usize,offset:&mut usize,end_index:usize,level:usize)->Option<LayoutRow>{
        while *index<end_index&&self.blocks[*index].len==0{*index+=1;*offset=0;}if *index>=end_index{return None;}let b=&self.blocks[*index];let group=Self::group_at(b,level);
        // PIXEL12: inner flex groups carry cols=FLOW_CELLS(20), so a
        // cols<=4 descent gate blocked every flex card container
        // nested in a 1-column wrapper (AJ topic bar, CBC cards).
        // BBC375: an outer 1-column page grid/flex wrapper must not
        // block descent to the inner card grid. Fixture pixel8 had a
        // single grid level; real markup nests section/card grids
        // inside wrappers, so level 0 saw cols=1 and every card fell
        // back to its own row.
        if *offset==0&&level<GROUP_DEPTH&&(b.outer_len as usize)>level&&group.cols<2&&Self::group_at(b,level+1).id!=0{
            if let Some(inner)=self.next_row_in(width,index,offset,end_index,level+1){return Some(inner);}
        }let mut row=LayoutRow{cells:[Cell{index:*index,start:*offset,end:b.len,x:0,w:width,last:0,dy:0};FLOW_CELLS],len:1,h:Self::cell_height(b,width)};
        if *offset==0&&level<GROUP_DEPTH&&group.id!=0&&group.cols>=2&&width>=160{
            let limit=(group.cols as usize).min(FLOW_CELLS);let mut starts=[0usize;FLOW_CELLS];let mut ends=[0usize;FLOW_CELLS];let mut count=0;let mut at=*index;
            while count<limit&&at<end_index{while at<end_index&&self.blocks[at].len==0{at+=1;}if at>=end_index{break;}let v=Self::group_at(&self.blocks[at],level);if v.id!=group.id||v.item==0{break;}let item=v.item;let begin=at;while at<end_index{let v=Self::group_at(&self.blocks[at],level);if v.id!=group.id||v.item!=item{break;}at+=1;}starts[count]=begin;ends[count]=at;count+=1;}
            // Cycle 3: a single nested item taller than a row (HN
            // story table inside the outer table cell) must surface
            // its inner rows at this level; forming one giant card
            // row broke scrolling and, over the card-height cap,
            // fell back to interleaved packing.
            if count==1&&group.cols as usize==FLOW_CELLS&&level<GROUP_DEPTH
                &&(self.blocks[starts[0]].outer_len as usize)>level{
                let probe=Cell{index:starts[0],start:0,end:self.blocks[starts[0]].len,x:0,w:width,last:ends[0],dy:0};
                if self.card_height(&probe,level+1)>190{
                    let eff=if group.max_w>0{width.min(group.max_w as usize)}else{width};
                    let xoff=if level==0{(group.off as usize).saturating_sub(self.inset_x as usize)}else if group.center{width.saturating_sub(eff)/2}else{0};
                    if let Some(mut inner)=self.next_row_in(eff,index,offset,end_index,level+1){
                        for cell in &mut inner.cells[..inner.len]{cell.x+=xoff;}
                        return Some(inner);
                    }
                }
            }
            // Short-link flex items (nav scopes/tabs) get a readable
            // gap when CSS gap is unset: item padding lives on the
            // li, which the flat block model drops, so intrinsic
            // widths alone jammed Bing scopes together.
            let gap=if group.gap==0{if count>=2&&(0..count).all(|j|{let v=&self.blocks[starts[j]];v.link!=0&&v.len<=40}){12}else{4}}else{group.gap as usize};
            let explicit=group.tracks[0]!=0;let flex=group.cols as usize==FLOW_CELLS;let tracks=if flex{count}else if explicit||group.cols<4{group.cols as usize}else{count};
            if flex&&count>1{
                let eff=if group.max_w>0{width.min(group.max_w as usize)}else{width};
                let xoff=if level==0{(group.off as usize).saturating_sub(self.inset_x as usize)}else if group.center{width.saturating_sub(eff)/2}else{0};
                // Intrinsic-width text-only flex items can share one navigation row.
                // Stop before overflowing; remaining siblings stay available for scrolling.
                let mut x=0usize;let mut accepted=0usize;let mut h=0usize;
                // Stage C: flex-basis card lists form through Taffy
                // flexbox wrap (CBC contentListCards). Basis is
                // carried on descendant blocks with basis_group =
                // this container, so nested rows ignore it.
                let basis_of=|j:usize|->Option<usize>{
                    let g=Self::group_at(&self.blocks[starts[j]],level);
                    if g.basis_px>0{Some((g.basis_px as usize).min(eff))}
                    else if g.basis_pct>0{Some((eff*g.basis_pct as usize/100).max(1))}
                    else{None}
                };
                let taffy_row:alloc::vec::Vec<(usize,usize)>={
                    let items:alloc::vec::Vec<(usize,u8)>=(0..count)
                        .map(|j|(basis_of(j).unwrap_or(eff),Self::group_at(&self.blocks[starts[j]],level).grow)).collect();
                    if items.iter().filter(|(w,_)|*w<eff).count()>=2{
                        crate::web_components::flex_first_row(eff,gap,&items).unwrap_or_default()
                    }else{alloc::vec::Vec::new()}
                };
                for j in 0..count{
                    if !taffy_row.is_empty()&&j>=taffy_row.len(){break;}
                    // Intrinsic item width is its widest text block; multi-block
                    // items (li>a+span) stack inside the cell via card draw.
                    let mut cw=0usize;let mut ok=true;
                    let mut sum=0usize;let mut has_intrinsic=false;
                    let mut first_flow=0u16;let mut same_flow=true;
                    for i in starts[j]..ends[j]{let v=&self.blocks[i];if v.len==0{continue;}
                        // Batch 5: images/controls are intrinsic flex items
                        // (search input+button, logo+label), not rejections.
                        if v.kind>=2{has_intrinsic=true;let iw=Self::intrinsic_width(v,width);cw=cw.max(iw);sum+=iw;continue;}
                        // Declared item width is the cell width (table
                        // cells, sidebars), not a rejection, when it
                        // leaves room for siblings.
                        let declared=if v.width_px>0{Some(v.width_px as usize)}
                            else if v.width_pct>0&&v.width_pct<100{Some(width*v.width_pct as usize/100)}
                            else{None};
                        if declared.is_some_and(|d|d>eff){ok=false;break;}
                        let tw=declared.unwrap_or_else(||Self::text_width(v,&v.buf[..v.len])+2*(v.padding as usize+v.margin as usize+4));
                        if first_flow==0{first_flow=v.flow;}else if v.flow!=first_flow{same_flow=false;}
                        cw=cw.max(tw);sum+=tw;}
                    // Inline fragments in one cell (HN nav links)
                    // sum; stacked block children take the widest.
                    if has_intrinsic||same_flow{cw=sum;}
                    if let Some(basis)=basis_of(j){cw=basis;ok=true;}
                    if j<taffy_row.len(){cw=taffy_row[j].1;ok=true;}
                    let span=Self::group_at(&self.blocks[starts[j]],level).colspan.max(1)as usize;
                    if span>1{cw=(cw*span).min(eff);}
                    if !ok||cw==0||x+cw>eff{break;}
                    let cell_x=if j<taffy_row.len(){taffy_row[j].0}else{x};
                    let cell=Cell{index:starts[j],start:0,end:self.blocks[starts[j]].len,x:cell_x,w:cw,last:if ends[j]==starts[j]+1{0}else{ends[j]},dy:0};
                    let ih=if cell.last==0{Self::cell_height(&self.blocks[starts[j]],cw)}else{self.card_height(&cell,level+1)};
                    if ih>720{unsafe{*core::ptr::addr_of_mut!(TALL_ROW_REJECTS)+=1;}break;}row.cells[j]=cell;h=h.max(ih);x=cell_x+cw+gap;accepted+=1;
                }
                if accepted>=2{
                    // Cycle 2: flex-grow absorbs leftover; otherwise
                    // justify-content positions/distributes the row.
                    let used=x.saturating_sub(gap);let leftover=if taffy_row.is_empty(){eff.saturating_sub(used)}else{0};
                    // Buttons/images keep intrinsic width in a growing
                    // flex row (Wikipedia search button absorbed half
                    // the leftover beside the growing input); they only
                    // grow when no other item can.
                    let search_grow={
                        let has_button=(0..accepted).any(|j|self.blocks[starts[j]].kind==4);
                        let any_grow=(0..accepted).any(|j|Self::group_at(&self.blocks[starts[j]],level).grow>0);
                        if has_button&&!any_grow{
                            (0..accepted).find(|&j|{let v=&self.blocks[starts[j]];
                                v.kind==3&&v.width_px==0&&(v.width_pct==0||v.width_pct>=100)})
                        }else{None}
                    };
                    let grow_of=|j:usize|{let v=&self.blocks[starts[j]];
                        if Some(j)==search_grow{1}
                        else if matches!(v.kind,2|4){0}else{Self::group_at(v,level).grow as usize}};
                    let mut total_grow:usize=(0..accepted).map(grow_of).sum();
                    let grow_fallback=total_grow==0;
                    if grow_fallback{total_grow=(0..accepted).map(|j|Self::group_at(&self.blocks[starts[j]],level).grow as usize).sum();}
                    let push_at=(0..accepted).find(|&j|{let v=&self.blocks[starts[j]];v.push_right||(v.float_pack&&v.float_right)});
                    if leftover>0&&total_grow==0&&push_at.is_some(){
                        let at=push_at.unwrap();
                        for j in 0..accepted{row.cells[j].x+=xoff+if j>=at{leftover}else{0};}
                    }else if leftover>0&&total_grow==0&&group.justify==0&&accepted>1
                        &&self.blocks[starts[accepted-1]].align==2&&self.blocks[starts[0]].align!=2{
                        // Right-aligned final cell (HN login, account
                        // links) takes the leftover as left margin.
                        for j in 0..accepted{row.cells[j].x+=xoff+if j==accepted-1{leftover}else{0};}
                    }else if leftover>0&&total_grow>0{
                        let mut shift=0usize;
                        for j in 0..accepted{let g=if grow_fallback{Self::group_at(&self.blocks[starts[j]],level).grow as usize}else{grow_of(j)};let extra=leftover*g/total_grow;row.cells[j].x+=xoff+shift;row.cells[j].w+=extra;shift+=extra;}
                    }else if leftover>0&&group.justify==3&&accepted>1{
                        for j in 0..accepted{row.cells[j].x+=xoff+leftover*j/(accepted-1);}
                    }else if leftover>0&&group.justify==4{
                        for j in 0..accepted{row.cells[j].x+=xoff+leftover*(2*j+1)/(2*accepted);}
                    }else if leftover>0&&group.justify==0&&accepted>1
                        &&(0..accepted).all(|j|{let v=&self.blocks[starts[j]];v.border_w>0||v.width_pct>0}){
                        // Table auto layout: bordered/declared cells absorb
                        // the row leftover proportionally instead of
                        // leaving a white notch at the right edge.
                        let total:usize=(0..accepted).map(|j|row.cells[j].w).sum::<usize>().max(1);
                        let mut shift=0usize;
                        for j in 0..accepted{let extra=leftover*row.cells[j].w/total;
                            row.cells[j].x+=xoff+shift;row.cells[j].w+=extra;shift+=extra;}
                    }else{
                        let shift=if group.justify==1||(group.justify==0&&(0..accepted).all(|j|self.blocks[starts[j]].align==1)){leftover/2}else if group.justify==2{leftover}else{0};
                        for j in 0..accepted{row.cells[j].x+=xoff+shift;}
                    }
                    row.len=accepted;row.h=h;
                    if group.align==1||group.align==2{
                        for j in 0..accepted{
                            let cell=row.cells[j];
                            let ch=if cell.last==0{Self::cell_height(&self.blocks[cell.index],cell.w)}else{self.card_height(&cell,level+1)};
                            row.cells[j].dy=if group.align==1{h.saturating_sub(ch)/2}else{h.saturating_sub(ch)};
                        }
                    }
                    *index=ends[accepted-1];return Some(row);}
                // Otherwise keep the legacy 4-column equal-track card fallback.
                count=count.min(4);at=ends[count-1];
            }
            let tracks=if flex{count}else{tracks};
            let nested=count>0&&(starts[0]..ends[count-1]).any(|i|Self::group_at(&self.blocks[i],level+1).id!=0);
            if (count>1||explicit||nested)&&count>0{
                // Batch 5: resolve auto tracks to intrinsic item width when
                // feasible (short/control/image items, leaving >=24px per
                // remaining fr/auto track); otherwise auto stays 1fr.
                let mut resolved=group.tracks;
                for i in 0..tracks.min(4){
                    if i>=count||resolved[i]&FIXED_TRACK!=0{continue;}
                    let mut btn:Option<&Block>=None;let mut only=true;
                    for k in starts[i]..ends[i]{let v=&self.blocks[k];if v.len==0{continue;}
                        if v.kind==4&&btn.is_none(){btn=Some(v);}else{only=false;break;}}
                    if only{let iw=Self::intrinsic_width(btn.unwrap(),width).clamp(24,320);
                        resolved[i]=FIXED_TRACK|(iw as u16);}
                }
                if resolved[..tracks.min(4)].contains(&AUTO_TRACK){
                    let mut fixed=gap*(tracks-1);let mut fr=0usize;
                    for &t in &resolved[..tracks.min(4)]{if t&FIXED_TRACK!=0{fixed+=usize::from(t&!FIXED_TRACK);}else{fr+=1;}}
                    for i in 0..tracks.min(4){
                        if resolved[i]!=AUTO_TRACK||i>=count{continue;}
                        let mut iw=0usize;let mut feasible=true;
                        for k in starts[i]..ends[i]{let v=&self.blocks[k];if v.len==0{continue;}
                            if v.kind<=1&&v.len>60{feasible=false;break;}
                            iw=iw.max(Self::intrinsic_width(v,width));}
                        let iw=iw.max(24);
                        if feasible&&iw<=width/2&&fixed+iw+24*(fr-1)<=width{
                            resolved[i]=FIXED_TRACK|(iw.min(2047)as u16);fixed+=iw;fr-=1;
                        }
                    }
                }
                let eff=if group.max_w>0{width.min(group.max_w as usize)}else{width};let xoff=if level==0{(group.off as usize).saturating_sub(self.inset_x as usize)}else if group.center{width.saturating_sub(eff)/2}else{0};
                // A lone visible item in a multi-track grid (Wikipedia
                // content beside a hidden/unpinned sidebar track) spans
                // the container instead of being squeezed into the
                // first fixed track.
                let widths=if count==1&&tracks>1&&(b.len>40||b.kind>=2){let mut w=[0usize;4];w[0]=eff;Some(w)}else{track_widths(eff,gap,tracks,resolved)};
                if let Some(widths)=widths{
                row.len=count;row.h=0;let mut x=xoff;let mut track=0usize;for i in 0..count{let v=&self.blocks[starts[i]];let span=(Self::group_at(v,level).colspan.max(1)as usize).min(tracks.saturating_sub(track).max(1));let cw=(track..(track+span).min(tracks)).map(|t|widths[t]).sum::<usize>()+gap*(span-1);track+=span;let cell=Cell{index:starts[i],start:0,end:v.len,x,w:cw,last:ends[i],dy:0};
                    row.h=row.h.max(self.card_height(&cell,level+1));row.cells[i]=cell;x+=cw+gap;
                }if row.h<=1600{*index=at;return Some(row);}unsafe{*core::ptr::addr_of_mut!(TALL_ROW_REJECTS)+=1;}row=LayoutRow{cells:[Cell{index:*index,start:*offset,end:b.len,x:0,w:width,last:0,dy:0};FLOW_CELLS],len:1,h:Self::cell_height(b,width)};
            }}
        }
        // Pack short text blocks into one row: inline siblings sharing a flow,
        // or floated items (ul>li>a nav) whose blocks sit in different flows.
        // Padding/margin/background are honoured per cell; a centred row
        // (inherited text-align:center) is centred as a unit, not per item.
        // Batch 2: packing is also the fallthrough when a flex/grid group
        // produced no row (single-item ancestor trap: header flex > nav >
        // floated li, display:contents wrappers, narrow widths). Candidates
        // must share b's group+item so packing never crosses flex/grid items.
        // Short headings, width/max-width:100%, any alignment (centred only
        // when every item is centred, right only when every item is right)
        // and len0 id placeholders inside the run no longer break packing.
        // Cycle 3: max_px/max_pct no longer disqualify packing. The
        // container-cap propagation sets max_px on every descendant of
        // a max-width container, which silently disabled inline
        // packing site-wide (Wikipedia welcome fragments each took a
        // full row). Intrinsic width already caps by max-*.
        let packable=|v:&Block|Self::small_image(v)
            ||(matches!(v.kind,3|4)&&v.len>0)
            ||(v.kind==2&&v.len>0&&(Self::photo(v).is_some_and(|p|p.w<=320)||v.len<=32&&(v.width_px==0||v.width_px<=320)))
            ||(v.width_px==0&&(v.width_pct==0||v.width_pct>=100)&&(v.kind==0||(v.kind==1&&v.len<=64))&&v.len>0);
        if *offset==0&&packable(b)&&(b.flow!=0||b.float_pack){
            // Batch 3 (P1): nav-shaped runs may pack across flex/grid items
            // of the same group (or same outer item) when the group row
            // former rejected: each item contributes exactly one short
            // block, at least three items, total intrinsic width fits.
            // This rescues ul{display:flex} li>a>span centred labels under
            // a page-grid/header ancestor, where flows differ per li and
            // items differ per label. Multi-block items (cards) break the
            // run on their second block, so article cards do not pack.
            let mut count=0;let mut used=0usize;let mut at=*index;
            let mut all_center=true;let mut all_right=true;
            let mut nav_used=false;let mut seen_items=[0u16;FLOW_CELLS];
            while count<FLOW_CELLS&&at<end_index{
                if self.blocks[at].len==0{at+=1;continue;}
                let v=&self.blocks[at];let g=Self::group_at(v,level);
                let same_group=if group.id==0{g.id==0}else{g.id==group.id&&g.item==group.item};
                let punct=v.len<=2&&v.buf[..v.len].iter().all(|c|matches!(c,b','|b'.'|b';'|b':'|b'!'|b'?'|b')'|b']'));
                let same_flow=(v.flow==b.flow&&v.brk==b.brk)||(v.float_pack&&b.float_pack)||punct;
                // Table nav (HN): short links in sibling cells of one
                // coloured band share containing geometry even though
                // the level-0 group id is 0 (outer table has no flex
                // ancestor); pack them, story links sit on a different
                // band colour and break the run.
                let band_nav=group.id==0&&v.link!=0&&b.link!=0&&v.len<=40&&b.len<=40
                    &&v.off_x==b.off_x&&v.cont_w==b.cont_w&&v.anc_bg.is_some()&&v.anc_bg==b.anc_bg;
                let nav_shape=(group.id!=0&&g.id==group.id||band_nav)&&(v.len<=40||Self::small_image(v)||matches!(v.kind,3|4))&&(b.len<=40||Self::small_image(b)||matches!(b.kind,3|4));
                if !packable(v)||!(same_group||nav_shape)||!(same_flow||nav_shape){break;}
                // A search/control row must share one containing
                // block: an unrelated short link from a full-width
                // container (Bing '+' shortcut tile) packing beside
                // the 596px search box inflated the row's effective
                // width to the viewport and stretched the input.
                if count>0&&(matches!(v.kind,3|4)||(0..count).any(|j|matches!(self.blocks[row.cells[j].index].kind,3|4)))
                    &&v.cont_w>0&&b.cont_w>0&&(v.cont_w as i32-b.cont_w as i32).abs()>64{break;}
                // A section heading must not pack into a preceding
                // control/image row (GOV.UK "Popular on GOV.UK" joined
                // the search row).
                if count>0&&v.kind==1&&v.font_px>=24&&(0..count).any(|j|self.blocks[row.cells[j].index].kind>=2){break;}
                // A right-aligned fragment ends the packed row (HN login
                // must not pack the next story's rank beside it).
                if count>0&&self.blocks[row.cells[count-1].index].align==2&&v.align!=2&&v.flow!=self.blocks[row.cells[count-1].index].flow{break;}
                if !(same_group&&same_flow){
                    // Cross-item packing is for nav links/controls,
                    // not headings or prose (Wikipedia welcome was
                    // packed into the tabs row).
                    if count>0&&(v.link==0&&v.kind<2&&!v.button||b.link==0&&b.kind<2&&!b.button){break;}
                    // One block per innermost item: at an outer level the
                    // level item is the shared header, so key on v.item
                    // (the li) rather than g.item.
                    let item_key=if v.item!=0{v.item}else{g.item};
                    if item_key!=0&&seen_items[..count].contains(&item_key){break;}
                    nav_used=true;
                }
                let cw=Self::intrinsic_width(v,width);
                if used+cw>width{break;}
                all_center&=v.align==1;all_right&=v.align==2;
                seen_items[count]=if v.item!=0{v.item}else{g.item};
                // Punctuation hugs the previous fragment; a fragment
                // after an opening bracket/quote hugs it too.
                let hug=count>0&&v.kind<2&&(punct
                    ||(v.len>0&&matches!(v.buf[0],b','|b'.'|b';'|b':'|b'!'|b'?'|b')'|b']'|b'%'))
                    ||{
                        let prev=&self.blocks[row.cells[count-1].index];
                        prev.len>0&&matches!(prev.buf[prev.len-1],b'('|b'['|b'{'|b'"')
                    });
                // Inter-fragment whitespace: leading space of a text
                // node was dropped at parse, so packed prose ran
                // together ("freeencyclopedia", Wikipedia 710d).
                // space_before restores one space-width gap.
                // Cross-item nav packing (Bing scopes, Wikipedia tabs):
                // separate li items get a real gap, not jammed text.
                let item_key=if v.item!=0{v.item}else{g.item};
                // Link items in a nav list get a real gap even when
                // they share a flow (Bing scopes jammed together:
                // li margins live on the li, not the link block).
                let nav_gap=count>0&&!hug&&!matches!(v.kind,3|4)&&!matches!(self.blocks[row.cells[count-1].index].kind,3|4)&&item_key!=0&&seen_items[count-1]!=item_key
                    &&(!(same_group&&same_flow)||(v.link!=0&&self.blocks[row.cells[count-1].index].link!=0));
                let gap=if nav_gap{14}else if count>0&&v.space_before&&!hug{(Self::font_size(v)/4).max(3)as usize}else{0};
                // Absolutely-positioned icon inside a button (GOV.UK
                // search submit SVG) overlays the button cell centred
                // instead of consuming its own column beside it.
                let overlay=count>0&&v.abs_pos&&v.kind==2&&self.blocks[row.cells[count-1].index].kind==4;
                let xpos=if overlay{let prev=row.cells[count-1];prev.x+prev.w.saturating_sub(cw)/2}
                    else if hug{used.saturating_sub(5)}else{used+gap};
                row.cells[count]=Cell{index:at,start:0,end:v.len,x:xpos,w:cw,last:0,dy:0};
                if !overlay{used=xpos+cw;}count+=1;at+=1;
            }if count>1&&(!nav_used||count>=3){
                // Containing width/offset of the packed run: the widest
                // containing block among its cells (HN nav links sit in
                // the 85% table even though the logo cell is 18px; GOV.UK
                // search sits in the 633px column at the container edge).
                let eff=(0..count).map(|j|self.blocks[row.cells[j].index].cont_w as usize).max().unwrap_or(0);
                let eff=if eff>0{eff.min(width)}else{width};
                let base=if level==0{(0..count).map(|j|self.blocks[row.cells[j].index].off_x as usize).min().unwrap_or(0).saturating_sub(self.inset_x as usize)}else{0};
                let leftover=eff.saturating_sub(used);
                let grow_at=(0..count).find(|&j|{let v=&self.blocks[row.cells[j].index];v.kind==3&&v.width_pct>=100})
                    .or_else(||{
                        // Search-form pattern: an undeclared-width
                        // text input beside a button absorbs the
                        // leftover (GOV.UK search stayed 140px).
                        let has_button=(0..count).any(|j|self.blocks[row.cells[j].index].kind==4);
                        if !has_button{return None;}
                        (0..count).find(|&j|{let v=&self.blocks[row.cells[j].index];
                            v.kind==3&&v.width_px==0&&v.width_pct==0})
                    });
                if leftover>0&&grow_at.is_some(){
                    let at=grow_at.unwrap();
                    for (j,cell) in row.cells[..count].iter_mut().enumerate(){
                        cell.x+=base+if j>at{leftover}else{0};
                        if j==at{cell.w+=leftover;}
                    }
                }else{
                let push_at=(0..count).find(|&j|self.blocks[row.cells[j].index].push_right);
                let float_at=(0..count).find(|&j|{let v=&self.blocks[row.cells[j].index];v.float_pack&&v.float_right});
                if leftover>0&&float_at.is_some()&&float_at.unwrap()>0{let at=float_at.unwrap();for (j,cell) in row.cells[..count].iter_mut().enumerate(){cell.x+=base+if j>=at{leftover}else{0};}}
                else if leftover>0&&push_at.is_some(){let at=push_at.unwrap();for (j,cell) in row.cells[..count].iter_mut().enumerate(){cell.x+=base+if j>=at{leftover}else{0};}}
                else if leftover>0&&count>1&&self.blocks[row.cells[count-1].index].align==2&&self.blocks[row.cells[0].index].align!=2{
                    // Right-aligned final packed cell (HN login) takes
                    // the leftover as left margin, like the flex former.
                    for (j,cell) in row.cells[..count].iter_mut().enumerate(){cell.x+=base+if j==count-1{leftover}else{0};}
                }
                else if b.pack_justify==3&&count>1{for (j,cell) in row.cells[..count].iter_mut().enumerate(){cell.x+=base+leftover*j/(count-1);}}
                else if b.pack_justify==4{for (j,cell) in row.cells[..count].iter_mut().enumerate(){cell.x+=base+leftover*(2*j+1)/(2*count);}}
                else{let shift=base+if b.pack_justify==1||all_center{leftover/2}else if b.pack_justify==2||all_right{leftover}else{0};for cell in &mut row.cells[..count]{cell.x+=shift;}}
                }
                row.len=count;row.h=(0..count).map(|j|Self::cell_height(&self.blocks[row.cells[j].index],row.cells[j].w)).max().unwrap_or(22);
                if group.align==1{for j in 0..count{let ch=Self::cell_height(&self.blocks[row.cells[j].index],row.cells[j].w);row.cells[j].dy=row.h.saturating_sub(ch)/2;}}
                else if group.align==2{for j in 0..count{let ch=Self::cell_height(&self.blocks[row.cells[j].index],row.cells[j].w);row.cells[j].dy=row.h.saturating_sub(ch);}}
                *index=at;return Some(row);}
            row.cells[0]=Cell{index:*index,start:*offset,end:b.len,x:0,w:width,last:0,dy:0};
        }
        let bw=Self::box_width(b,width);
        let bx=if level==0{
            let base=(b.off_x as usize).saturating_sub(self.inset_x as usize);
            let cont=if b.cont_w>0{b.cont_w as usize}else{width};
            if b.auto_margin&&bw<width{if cont>width{width.saturating_sub(bw)/2}else{base+cont.saturating_sub(bw)/2}}
            else if b.align==1&&matches!(b.kind,2|3|4){base+cont.saturating_sub(bw)/2}
            else if (b.float_right&&b.float_pack)||b.push_right{base+cont.saturating_sub(bw)}
            else{base}
        }else if b.auto_margin||(b.align==1&&matches!(b.kind,2|3|4)){width.saturating_sub(bw)/2}else if b.float_right&&b.float_pack{width.saturating_sub(bw)}else if b.push_right{width.saturating_sub(bw)}else{0};
        let bx=bx.min(width.saturating_sub(bw.min(width)));
        row.cells[0].x=bx;row.cells[0].w=bw;row.h=Self::cell_height(b,bw);
        let end=Self::line_end(b,bw,*offset);if *offset==0&&end==b.len{row.h=row.h.max((b.min_h as usize).min(if b.kind<=1{60}else{180}));}
        row.cells[0].end=end;if end>=b.len{*index+=1;*offset=0;}else{*offset=end;}Some(row)
    }
    // Batch 2 diagnostics: packed per-block layout sample for serial diag.
    // kind | align<<4 | float<<8 | grouped<<9 | inline<<10 | len<<16 |
    // width_pct<<24 | max_pct<<32 | font_px<<40 | padding<<48 | margin<<56
    pub fn diag_block(&self,i:usize)->u64{
        let Some(b)=self.blocks[..self.count].get(i)else{return u64::MAX;};
        u64::from(b.kind)|u64::from(b.align)<<4|u64::from(b.float_pack)<<8
            |u64::from(b.group!=0)<<9|u64::from(b.inline_display)<<10
            |(b.len.min(255) as u64)<<16|u64::from(b.width_pct)<<24
            |u64::from(b.max_pct)<<32|u64::from(b.font_px)<<40
            |u64::from(b.padding)<<48|u64::from(b.margin)<<56
    }
    pub fn diag_image_stats(&self)->(usize,usize){
        let mut n=0;let mut first=self.count;
        for (i,b) in self.blocks[..self.count].iter().enumerate(){if b.kind==2{n+=1;if first==self.count{first=i;}}}
        (n,first)
    }
    pub fn has_video_blocks(&self)->bool{self.blocks[..self.count].iter().any(|b|b.video)}
    // PIXEL13 layout diagnostics: (blocks carrying a flex basis at
    // any group level, blocks carrying a grid colspan at any level,
    // multi-cell rows, max cells in a row, tall-row cap rejections
    // during this measurement). Proves whether card containers form
    // on real markup and what blocks them.
    pub fn diag_layout_stats(&self,width:usize)->(usize,usize,usize,usize,u64){
        let mut basis=0;let mut spans=0;
        for b in &self.blocks[..self.count]{
            let mut has_basis=b.basis_px>0||b.basis_pct>0;
            let mut has_span=b.colspan>1;
            for g in &b.outer[..(b.outer_len as usize).min(GROUP_DEPTH-1)]{
                has_basis|=g.basis_px>0||g.basis_pct>0;has_span|=g.colspan>1;
            }
            if has_basis{basis+=1;}if has_span{spans+=1;}
        }
        unsafe{*core::ptr::addr_of_mut!(TALL_ROW_REJECTS)=0;}
        let width=width.saturating_sub(2*self.inset_x as usize).max(40);
        let(mut i,mut off,mut multi,mut max_cells)=(0,0,0usize,0usize);
        while let Some(r)=self.next_row(width,&mut i,&mut off){
            if r.len>=2{multi+=1;}max_cells=max_cells.max(r.len);
        }
        (basis,spans,multi,max_cells,unsafe{*core::ptr::addr_of!(TALL_ROW_REJECTS)})
    }
    // Geometry instrumentation (100% step 2): serial dump of laid-out
    // rows/cells for reference-geometry diffing. Bounded to first 64
    // rows; text identified by FNV hash + len, never raw content.
    pub fn geometry_dump(&self,width:usize){
        let width=width.saturating_sub(2*self.inset_x as usize).max(40);
        let(mut i,mut off,mut y,mut row)=(0,0,0usize,0usize);
        while row<64{let Some(r)=self.next_row(width,&mut i,&mut off)else{break;};
            for cell in &r.cells[..r.len]{let b=&self.blocks[cell.index];
                let mut h=0xcbf29ce484222325u64;for &c in &b.buf[..b.len]{h^=c as u64;h=h.wrapping_mul(0x100000001b3);}
                crate::serial::metric("H5K: GEOM_CELL=",((row as u64)<<56)|((b.kind as u64)<<48)|((cell.x.min(4095) as u64)<<36)|((y.min(8191) as u64)<<23)|((cell.w.min(2047) as u64)<<12)|(r.h.min(4095) as u64));
                crate::serial::metric("H5K: GEOM_HASH=",h^(b.len as u64));
            }y+=r.h;row+=1;}
        crate::serial::metric("H5K: GEOM_ROWS=",row as u64);
    }
    fn box_hash(&self)->u64{
        let mut h=0xcbf29ce484222325u64;
        let mut mix=|v:u64|{h^=v;h=h.wrapping_mul(0x100000001b3);};
        mix(self.count as u64);mix(self.loaded_images as u64);
        for b in &self.blocks[..self.count]{
            // Geometry/style must be in the key: the CSS reparse has
            // identical text, so a text-only hash reused pre-CSS rows
            // and silently discarded stylesheet layout.
            mix(b.kind as u64|((b.hidden as u64)<<8)|((b.gone as u64)<<9)|((b.js_hidden as u64)<<10)
                |((b.image as u64)<<16)|((b.len as u64)<<24)|((b.align as u64)<<40)
                |((b.padding as u64)<<44)|((b.margin as u64)<<52));
            mix(b.width_px as u64|((b.width_pct as u64)<<16)|((b.max_px as u64)<<24)
                |((b.max_pct as u64)<<40)|((b.min_px as u64)<<48));
            mix(b.group as u64|((b.item as u64)<<16)|((b.group_cols as u64)<<32)
                |((b.flow as u64)<<40)|((b.brk as u64)<<56));
            mix(b.font_px as u64|((b.line_h_pct as u64)<<8)|((b.line_h_px as u64)<<24)
                |((b.pad_v as u64)<<40)|((b.mar_v as u64)<<48)|((b.min_h as u64)<<56));
            mix(b.flex_grow as u64|((b.justify as u64)<<8)|((b.pack_justify as u64)<<16)
                |((b.group_justify as u64)<<24)|((b.align_items as u64)<<32)
                |((b.group_align as u64)<<40)|((b.colspan as u64)<<48)
                |((b.abs_pos as u64)<<56)|((b.nowrap as u64)<<57)
                |((b.button as u64)<<58)|((b.video as u64)<<59)
                |((b.auto_margin as u64)<<60)|((b.push_right as u64)<<61));
            mix(b.off_x as u64|((b.cont_w as u64)<<16)|((b.group_off as u64)<<32));
            mix(b.basis_px as u64|((b.basis_pct as u64)<<16)|((b.basis_group as u64)<<24)|((b.flex_wrap as u64)<<40)|((b.group_wrap as u64)<<41)|(((b.ord as i64)as u64)<<48));
            mix(b.aspect_w as u64|((b.aspect_h as u64)<<16)
                |((b.pos_x as u16 as u64)<<32)|((b.pos_y as u16 as u64)<<48));
            for g in &b.outer[..(b.outer_len as usize).min(GROUP_DEPTH-1)]{
                mix(g.id as u64|((g.item as u64)<<16)|((g.cols as u64)<<32)
                    |((g.gap as u64)<<40)|((g.justify as u64)<<48)|((g.align as u64)<<56));
                mix(g.max_w as u64|((g.center as u64)<<16)
                    |((g.tracks[0] as u64)<<24)|((g.tracks[1] as u64)<<40));
            }
            for &c in &b.buf[..b.len.min(32)]{mix(c as u64);}
        }h
    }
    fn ensure_box_tree(&self,width:usize)->usize{
        let width=width.saturating_sub(2*self.inset_x as usize).max(40);
        let key=(width,self.count,self.box_hash());
        unsafe{
            if *core::ptr::addr_of!(BOX_KEY)==key&&*core::ptr::addr_of!(BOX_LEN)>0{
                *core::ptr::addr_of_mut!(BOX_HITS)+=1;
                return *core::ptr::addr_of!(BOX_LEN);
            }
            let rows=&mut *core::ptr::addr_of_mut!(BOX_ROWS);
            let(mut i,mut off,mut n)=(0,0,0);
            while n<BOX_ROWS_CAP{
                let Some(r)=self.next_row(width,&mut i,&mut off)else{break;};
                rows[n]=r;n+=1;
            }
            *core::ptr::addr_of_mut!(BOX_KEY)=key;
            *core::ptr::addr_of_mut!(BOX_LEN)=n;
            *core::ptr::addr_of_mut!(BOX_BUILDS)+=1;
            crate::serial::metric("H5K: BOX_TREE_ROWS=",n as u64);
            crate::serial::metric("H5K: BOX_TREE_BUILDS=",*core::ptr::addr_of!(BOX_BUILDS));
            n
        }
    }
    pub fn content_height(&self,width:usize)->usize{
        let n=self.ensure_box_tree(width);
        unsafe{(*core::ptr::addr_of!(BOX_ROWS))[..n].iter().map(|r|r.h).sum()}
    }
    pub fn rows(&self,width:usize)->usize{self.ensure_box_tree(width)}
    pub fn control_hit_xy(&self,width:usize,y:usize,floor:usize,scroll:usize,x:usize,click:usize)->u8{self.cell_hit(width,y,floor,scroll,x,click).map_or(0,|b|if matches!(b.kind,3|4){b.kind}else{0})}
    pub fn image_hit(&self,width:usize,y:usize,floor:usize,scroll:usize,x:usize,click:usize)->Option<Link>{let b=self.cell_hit(width,y,floor,scroll,x,click)?;if b.kind!=2||b.image==0{return None;}self.image_urls.get(b.image as usize-1).copied().filter(|l|l.len>0)}
    pub fn first_image(&self)->Option<Link>{self.blocks[..self.count].iter().find_map(|b|if !b.hidden&&b.kind==2&&b.image>0{self.image_urls.get(b.image as usize-1).copied().filter(|l|l.len>0)}else{None})}
    pub fn hit_xy(&self,width:usize,y:usize,floor:usize,scroll:usize,x:usize,click:usize)->Option<Link>{self.cell_hit(width,y,floor,scroll,x,click).and_then(|b|self.resolve_link(b.link))}
    pub fn hit(&self,width:usize,y:usize,floor:usize,scroll:usize,click:usize)->Option<Link>{self.hit_xy(width,y,floor,scroll,0,click)}
    fn hit_row(&self,r:&LayoutRow,y:usize,floor:usize,x:usize,click:usize,level:usize)->Option<&Block>{
        if click<y||click>=floor||click>=y.saturating_add(r.h){return None;}
        for cell in &r.cells[..r.len]{
            if x<cell.x||x>=cell.x+cell.w{continue;}
            if cell.last==0{
                let b=&self.blocks[cell.index];if click>=y+cell.dy&&click<y+cell.dy+Self::cell_height(b,cell.w){return Some(b);}
            }else if level<GROUP_DEPTH{
                let(mut i,mut off,mut cy)=(cell.index,0,y+cell.dy);
                while cy<floor{
                    let Some(child)=self.next_row_in(cell.w,&mut i,&mut off,cell.last,level+1)else{break;};
                    if let Some(b)=self.hit_row(&child,cy,floor,x-cell.x,click,level+1){return Some(b);}
                    cy=cy.saturating_add(child.h);if cy>click{break;}
                }
            }
        }None
    }
    fn cell_hit(&self,width:usize,mut y:usize,floor:usize,scroll:usize,x:usize,click:usize)->Option<&Block>{
        let width=width.saturating_sub(2*self.inset_x as usize).max(40);
        let x=x.saturating_sub(self.inset_x as usize);
        if scroll==0{y=y.saturating_add(self.inset_top as usize);}
        let(mut i,mut off,mut row)=(0,0,0);
        while let Some(r)=self.next_row(width,&mut i,&mut off){
            if row>=scroll{if y>=floor{return None;}if let Some(b)=self.hit_row(&r,y,floor,x,click,0){return Some(b);}y=y.saturating_add(r.h);}
            row+=1;
        }None
    }
    fn sample(p:&PhotoView<'_>,fx:usize,fy:usize,scale:usize)->Color{
        // Bilinear sample at fixed-point coords (scale=256 per pixel).
        let x0=(fx/scale).min(p.w-1);let y0=(fy/scale).min(p.h-1);
        let x1=(x0+1).min(p.w-1);let y1=(y0+1).min(p.h-1);
        let tx=fx%scale;let ty=fy%scale;
        let px=|x:usize,y:usize|{let at=(y*p.w+x)*3;[p.bytes[at]as usize,p.bytes[at+1]as usize,p.bytes[at+2]as usize]};
        let (a,b,c,d)=(px(x0,y0),px(x1,y0),px(x0,y1),px(x1,y1));
        let mut out=[0u8;3];
        for k in 0..3{
            let top=a[k]*(scale-tx)+b[k]*tx;let bot=c[k]*(scale-tx)+d[k]*tx;
            out[k]=((top*(scale-ty)+bot*ty)/(scale*scale))as u8;
        }out
    }
    fn draw_line(&self,c:&Canvas,b:&Block,x:usize,y:usize,width:usize,start:usize,end:usize,floor:usize,ink:Color,sub:Color){
        if y>=floor{return;}let right=x+width;let height=Self::cell_height(b,width);let visible=height.min(floor-y);
        if let Some(p)=Self::photo(b){let(w,h)=Self::image_size(b,&p,width);let ox=if b.align==1{x+(width-w)/2}else if b.align==2{x+width-w}else{x+3.min(width.saturating_sub(w))};if b.shadow{c.rect(ox+2,y+3,w,h.min(floor-y),[198,204,212]);}// Sprite crop: background-position offsets select the source
            // window (icon sheets); otherwise the whole raster scales.
            let (sx,sy)=((-b.bg_pos_x).max(0)as usize,(-b.bg_pos_y).max(0)as usize);
            let sprite=(sx>0||sy>0)&&sx<p.w&&sy<p.h;
            for j in 0..h.min(floor-y){for k in 0..w{let col=if sprite{let px=(sx+k).min(p.w-1);let py=(sy+j).min(p.h-1);let at=(py*p.w+px)*3;[p.bytes[at],p.bytes[at+1],p.bytes[at+2]]}else if w>p.w||h>p.h{Self::sample(&p,k*p.w*256/w,j*p.h*256/h,256)}else{let at=((j*p.h/h)*p.w+k*p.w/w)*3;[p.bytes[at],p.bytes[at+1],p.bytes[at+2]]};c.pixel(ox+k,y+j,col);}}if b.border_w>0{let bc=b.border_color.unwrap_or([120,128,138]);let bw=(b.border_w as usize).min(4);let hh=h.min(floor-y);c.rect(ox,y,w,bw.min(hh),bc);if hh>bw{c.rect(ox,y+hh-bw,w,bw,bc);}c.rect(ox,y,bw.min(w),hh,bc);if w>bw{c.rect(ox+w-bw,y,bw,hh,bc);}}
            if b.video&&w>=48&&h>=32{let bw2=44.min(w);let bh2=32.min(h);let bx=ox+(w-bw2)/2;let by=y+(h.min(floor-y).saturating_sub(bh2))/2;c.round(bx,by,bw2,bh2,6,[20,20,20]);for j in 0..14{let tw=if j<7{j+1}else{14-j};c.rect(bx+bw2/2-4,by+bh2/2-7+j,tw,1,[255,255,255]);}}
            return;}
        // Chrome-lite (batch 3): shadow offset, border frame, radius-clipped
        // background with vertical two-stop gradient when declared.
        if b.shadow&&(b.bg.is_some()||b.border_w>0){c.round(x+2,y+3,width,visible,b.radius as usize,[198,204,212]);}
        let bw=(b.border_w as usize).min(4);
        if bw>0&&width>2*bw&&visible>bw{c.round(x,y,width,visible,b.radius as usize,b.border_color.unwrap_or([120,128,138]));}
        let (ix,iy,iw,ih)=if bw>0&&width>2*bw&&(b.bg.is_some()||b.kind==2){(x+bw,y+bw,width-2*bw,visible.saturating_sub(2*bw))}else{(x,y,width,visible)};
        if let Some(bg)=b.bg{match b.bg2{Some(bg2)=>{for j in 0..ih{let t=if height>1{j*255/(height-1)}else{0};let col=[((bg[0]as usize*(255-t)+bg2[0]as usize*t)/255)as u8,((bg[1]as usize*(255-t)+bg2[1]as usize*t)/255)as u8,((bg[2]as usize*(255-t)+bg2[2]as usize*t)/255)as u8];let r=(b.radius as usize).saturating_sub(bw);let isqrt=|n:usize|{let mut v=0;while (v+1)*(v+1)<=n{v+=1;}v};let inset=if r>0&&j<r{r-isqrt(r*r-(r-j)*(r-j))}else if r>0&&j+1>ih.saturating_sub(r){let d=j+1-(ih-r);r-isqrt(r*r-d*d)}else{0};if iw>2*inset{c.rect(ix+inset,iy+j,iw-2*inset,1,col);}}}None=>c.round(ix,iy,iw,ih,b.radius as usize,bg),}}else if b.kind==2{let pw=if b.width_px>0{iw.min(b.width_px as usize)}else{iw.min(480)};c.round(ix,iy,pw,ih,b.radius as usize,sub);}else if b.button{c.rect(x,y,width,visible,[227,231,237]);}
        if b.video&&Self::photo(b).is_none()&&width>=48&&visible>=32{c.round(x,y,width,visible,6,[24,24,28]);let bw2=44usize;let bh2=32usize;let bx=x+(width-bw2)/2;let by=y+(visible-bh2)/2;c.round(bx,by,bw2,bh2,6,[200,30,30]);for j in 0..14{let tw=if j<7{j+1}else{14-j};c.rect(bx+bw2/2-4,by+bh2/2-7+j,tw,1,[255,255,255]);}}
        if y+height>floor{return;}
        if b.kind==2&&b.image>0&&!b.video{return;} // pending/failed image: grey aspect box, no alt dump (BBC371)
        if let Ok(t)=core::str::from_utf8(trim(&b.buf[start..end])){let mut color=b.color.unwrap_or(if b.link!=0{[31,97,185]}else{ink});let bg=b.bg.or(b.anc_bg).unwrap_or(if b.kind==2{sub}else{[255,255,255]});let lum=|c:Color| (299*c[0]as i32+587*c[1]as i32+114*c[2]as i32)/1000;if (lum(color)-lum(bg)).abs()<45{color=if lum(bg)>128{[30,34,40]}else{[240,243,247]};}let inset=b.padding as usize+b.margin as usize;let tw=Self::text_width(b,t.as_bytes());let tx=if b.align==1{x+width.saturating_sub(tw)/2}else if b.align==2{right.saturating_sub(tw+inset).max(x)}else{x+inset};
            if matches!(b.kind,3|4){let cw=width;let ox=x;if cw<14{return;}let (fill,cink)=Self::control_paint(b,self.form_focus);let edge=if b.kind==3&&self.form_focus{[30,34,40]}else{b.border_color.unwrap_or([120,128,138])};c.round(ox+1,y+1,cw-2,height-2,5,edge);c.round(ox+2,y+2,cw-4,height-4,5,fill);let val=if b.indent_hidden{""}else if b.kind==3&&self.form.len>0{core::str::from_utf8(&self.form.value[..self.form.len]).unwrap_or("")}else{t};
                if b.kind==4&&b.image>0{
                    if let Some(ph)=Self::photo(b){
                        let ih=(height.saturating_sub(12)).min(cw.saturating_sub(12)).max(8);
                        let iw=(ih*ph.w/ph.h.max(1)).min(cw.saturating_sub(8)).max(1);
                        let ix=ox+(cw-iw)/2;let iy=y+(height-ih)/2;
                        for j in 0..ih{for k in 0..iw{
                            c.pixel(ix+k,iy+j,Self::sample(&ph,k*ph.w*256/iw,j*ph.h*256/ih,256));
                        }}
                    }else{c.text_limit(ox+10,y+10,val,cink,false,ox+cw-5);}
                }else if b.kind==4&&b.indent_hidden{
                    // Icon-only submit whose SVG/sprite did not
                    // rasterise (Bing/GOV.UK search): draw a plain
                    // magnifier centred in the button instead of a
                    // blank coloured square.
                    let r=((cw.min(height)/4).clamp(6,12))as i32;
                    let cx=(ox+cw/2)as i32-2;let cy=(y+height/2)as i32-2;
                    for dy in -r-2..=r+2{for dx in -r-2..=r+2{
                        let d=dx*dx+dy*dy;
                        if d<=r*r&&d>=(r-2)*(r-2){c.pixel((cx+dx)as usize,(cy+dy)as usize,cink);}
                    }}
                    for k in 0..r{let hx=cx+r-2+k*2/3;let hy=cy+r-2+k*2/3;
                        c.pixel(hx as usize,hy as usize,cink);c.pixel((hx+1)as usize,hy as usize,cink);
                        c.pixel(hx as usize,(hy+1)as usize,cink);}
                }else{c.text_limit(ox+10,y+10,val,cink,false,ox+cw-5);}}
            else{let vy=y+(b.pad_v as usize+b.mar_v as usize).min(12);if !crate::webfont::draw(b.font_face,Self::font_bold(b),c,tx,vy,t.as_bytes(),Self::font_size(b),color,right,(y+height).min(floor)){crate::web_text::draw(c,tx,vy,t.as_bytes(),Self::font_size(b),Self::font_bold(b),color,right,(y+height).min(floor));}if b.underline.unwrap_or(b.link!=0)&&tx<right{c.rect(tx,y+height-3,tw.min(right-tx),1,color);}}
        }
    }
    fn draw_row(&self,c:&Canvas,r:&LayoutRow,x:usize,y:usize,width:usize,floor:usize,ink:Color,sub:Color,level:usize){
        if y>=floor{return;}
        // Ancestor background approximation: background inherits into
        // blocks, but gaps between packed cells painted white, so a
        // coloured header/hero band broke into islands (GOV.UK blue
        // header). If a non-white background dominates the row's leaf
        // cells by width, paint it across the full row first.
        // Top-level only, and the coloured leaf must be wide: a nested
        // nav row (One/Two chips) otherwise floods its whole card.
        // Cycle 3 ancestor background: a coloured ancestor (hero,
        // header, beige table) paints the full row width behind its
        // cells, so a centred container's band has no white notch and
        // controls inside a hero sit on the hero colour. Skipped when
        // a page background image is present (photo shows through).
        if level<=1&&self.bg_image==0{
            let eff_w=|cell:&Cell|{let b=&self.blocks[cell.index];
                if b.kind==2{if let Some(p)=Self::photo(b){return Self::image_size(b,&p,cell.w).0;}}
                cell.w};
            let mut anc=None;let mut anc_w=0usize;
            for cell in &r.cells[..r.len]{
                if let Some(bg)=self.blocks[cell.index].anc_bg{
                    if bg!=[255,255,255]{
                        let w=r.cells[..r.len].iter().filter(|o|self.blocks[o.index].anc_bg==Some(bg)).map(|o|eff_w(o)).sum::<usize>();
                        if w>anc_w{anc=Some(bg);anc_w=w;}
                    }
                }
            }
            if anc.is_none()&&r.len==1{
                let cell=r.cells[0];let b=&self.blocks[cell.index];
                if let Some(bg)=b.bg{if bg!=[255,255,255]&&cell.w>=width*3/5&&cell.w<width{anc=Some(bg);}}
            }
            if let Some(bg)=anc{
                // Paint only the coloured ancestor's span when it has a
                // declared width cap (HN table); full-bleed otherwise.
                let (mut ax,mut aw)=(x,width);
                // Widest declared ancestor span wins (a logo cell's 18px
                // must not shrink the HN orange band).
                let mut best_w=0usize;let mut best_center=false;
                for cell in &r.cells[..r.len]{let b=&self.blocks[cell.index];
                    if b.anc_bg==Some(bg)&&(b.anc_w as usize)>best_w{best_w=b.anc_w as usize;best_center=b.anc_center;}}
                if best_w==0&&anc_w<width*3/5{
                    // PIXEL12: placeholder bg (AJ .responsive-image
                    // #e0e0e0) must not flood full row; paint only
                    // the coloured cells' span.
                    let minx=r.cells[..r.len].iter().filter(|o|self.blocks[o.index].anc_bg==Some(bg)).map(|o|o.x).min().unwrap_or(0);
                    let maxx=r.cells[..r.len].iter().filter(|o|self.blocks[o.index].anc_bg==Some(bg)).map(|o|o.x+eff_w(o)).max().unwrap_or(width);
                    ax=x+minx;aw=maxx.saturating_sub(minx);
                }else if best_w>0{aw=best_w.min(width);
                    let minx=r.cells[..r.len].iter().filter(|o|self.blocks[o.index].anc_bg==Some(bg)).map(|o|o.x).min().unwrap_or(0);
                    ax=x+if minx>0{minx}else if best_center{width.saturating_sub(aw)/2}else{0};
                    aw=aw.min(width.saturating_sub(ax-x));}
                c.rect(ax,y,aw,r.h.min(floor-y),bg);}
        }
        if level<=1&&r.len>=2{
            let (mut best,mut best_w,mut total)=(None,0usize,0usize);
            for cell in &r.cells[..r.len]{total+=cell.w;
                if let Some(bg)=self.blocks[cell.index].bg{if bg!=[255,255,255]{
                    let w=r.cells[..r.len].iter().filter(|o|self.blocks[o.index].bg==Some(bg)).map(|o|o.w).sum::<usize>();
                    if w>best_w{best=Some(bg);best_w=w;}}}}
            // Dark band flood paints full row width: packed nav cells
            // (HN orange header) otherwise fragment into islands.
            if let Some(bg)=best{let lum=(299*bg[0]as usize+587*bg[1]as usize+114*bg[2]as usize)/1000;if total>0&&best_w>=120&&best_w*20>=total*11&&lum<190{
                // Cap the flood to the coloured ancestor's span (HN
                // orange band is 85% centred, not full-bleed).
                let (mut ax,mut aw)=(x,width);let mut span=0usize;
                for cell in &r.cells[..r.len]{let b=&self.blocks[cell.index];
                    if b.bg==Some(bg)&&(b.anc_w as usize)>span{span=b.anc_w as usize;}}
                if span>0{let minx=r.cells[..r.len].iter().map(|o|o.x).min().unwrap_or(0);
                    ax=x+minx;aw=span.min(width.saturating_sub(minx));}
                c.rect(ax,y,aw,r.h.min(floor-y),bg);}}
        }
        for cell in &r.cells[..r.len]{
            if cell.last==0{self.draw_line(c,&self.blocks[cell.index],x+cell.x,y+cell.dy,cell.w,cell.start,cell.end,floor,ink,sub);}
            else if level<GROUP_DEPTH{
                let(mut i,mut off,mut cy)=(cell.index,0,y+cell.dy);
                while cy<floor{let Some(child)=self.next_row_in(cell.w,&mut i,&mut off,cell.last,level+1)else{break;};
                    self.draw_row(c,&child,x+cell.x,cy,cell.w,floor,ink,sub,level+1);cy=cy.saturating_add(child.h);}
            }
        }
    }
    pub fn draw(&self,c:&Canvas,x:usize,mut y:usize,right:usize,floor:usize,scroll:usize,ink:Color,sub:Color){
        let width=right.saturating_sub(x);if width<40{return;}
        if let Some(bg)=self.page_bg{if bg!=[255,255,255]{c.rect(x,y,width,floor.saturating_sub(y),bg);}}
        // Page background image, cover-fit to the viewport area
        // (fixed: repainted at every scroll position). The decoded
        // photo is bounded to 320x180, so this upscales.
        if self.bg_image>0{
            let mut probe=EMPTY;probe.image=self.bg_image;
            if let Some(ph)=Self::photo(&probe){
                let vh=floor.saturating_sub(y).max(1);
                let scale_w=width*1000/ph.w.max(1);let scale_h=vh*1000/ph.h.max(1);
                let scale=scale_w.max(scale_h).max(1);
                let dw=(ph.w*scale/1000).max(width);let dh=(ph.h*scale/1000).max(vh);
                let ox=(dw-width)/2;let oy=(dh-vh)/2;
                for j in 0..vh{
                    for k in 0..width{
                        c.pixel(x+k,y+j,Self::sample(&ph,(k+ox)*ph.w*256/dw,(j+oy)*ph.h*256/dh,256));
                    }
                }
            }
        }
        let top=y;
        let n=self.ensure_box_tree(width);
        let x=x+self.inset_x as usize;let width=width.saturating_sub(2*self.inset_x as usize).max(40);
        if scroll==0{y=y.saturating_add(self.inset_top as usize);}
        for row in 0..n{
            if row<scroll{continue;}
            if y>=floor{break;}
            let r=unsafe{(*core::ptr::addr_of!(BOX_ROWS))[row]};
            self.draw_row(c,&r,x,y,width,floor,ink,sub,0);y=y.saturating_add(r.h);
        }
        // Positioning overlay (cycle 4): absolutely/fixed positioned leaf
        // blocks with explicit offsets paint above flow content in
        // z-index order, anchored to the viewport top. Bounded count;
        // containing-block geometry beyond the viewport is approximated.
        let mut overlay:[usize;32]=[0;32];let mut on=0usize;
        for (idx,b) in self.blocks[..self.count].iter().enumerate(){
            if b.fixed_pos&&b.pos_flags!=0&&!b.hidden&&b.len>0&&!matches!(b.kind,3|4)&&on<32{overlay[on]=idx;on+=1;}
        }
        // insertion sort by z
        for a in 1..on{let mut b=a;while b>0&&self.blocks[overlay[b-1]].z>self.blocks[overlay[b]].z{overlay.swap(b-1,b);b-=1;}}
        for &idx in &overlay[..on]{
            let b=&self.blocks[idx];
            let bw=Self::intrinsic_width(b,width).min(width);
            let bx=if b.pos_flags&1!=0{x.saturating_add(b.pos_x.max(0)as usize)}
                else if b.pos_flags&4!=0{x+width.saturating_sub(bw+b.pos_x.max(0)as usize)}
                else{x};
            let by=if b.pos_flags&2!=0{top.saturating_add(b.pos_y.max(0)as usize)}
                else if b.pos_flags&8!=0{floor.saturating_sub(Self::cell_height(b,bw)+b.pos_y.max(0)as usize)}
                else{top};
            if by<floor{self.draw_line(c,b,bx.min(x+width.saturating_sub(bw)),by,bw,0,b.len,floor,ink,sub);}
        }
    }


}
// The web font atlas is ASCII-only. Fold Latin diacritics to base
// letters and transliterate Cyrillic/Greek to single ASCII letters
// (lossy: zh->z, kh->h, yu->u) instead of "???" runs. CJK/Arabic/
// Hebrew/Indic still map to '?' until a Unicode font lands.
fn ascii_codepoint(v:u32)->u8{match v{
    32..=126=>v as u8,160=>b' ',
    0x2018|0x2019|0x2032=>b'\'',0x201c|0x201d|0x2033|0xab|0xbb=>b'"',
    0x2010..=0x2015|0x2212=>b'-',0x2022=>b'*',0x2026=>b'.',0xa9=>b'c',0xae=>b'r',
    0xa1=>b'!',0xbf=>b'?',0xa3=>b'#',0x20ac=>b'E',0xa5=>b'Y',0xa2=>b'c',
    0xc0..=0xc5|0xe0..=0xe5|0x100..=0x105=>b'a',
    0xc6|0xe6=>b'a',0xc7|0xe7|0x106..=0x10d=>b'c',
    0xc8..=0xcb|0xe8..=0xeb|0x112..=0x11b=>b'e',
    0xcc..=0xcf|0xec..=0xef|0x12a..=0x131=>b'i',
    0xd0|0xf0|0x10e..=0x111=>b'd',0xd1|0xf1|0x143..=0x14b=>b'n',
    0xd2..=0xd6|0xd8|0xf2..=0xf6|0xf8|0x14c..=0x151=>b'o',
    0xd9..=0xdc|0xf9..=0xfc|0x16a..=0x173=>b'u',
    0xdd|0xfd|0xff|0x176|0x177=>b'y',0xde|0xfe=>b't',0xdf=>b's',
    0x11c..=0x123=>b'g',0x124..=0x127=>b'h',0x134|0x135=>b'j',0x136|0x137=>b'k',
    0x139..=0x142=>b'l',0x154..=0x159=>b'r',0x15a..=0x161=>b's',
    0x162..=0x167=>b't',0x174|0x175=>b'w',0x179..=0x17e=>b'z',
    // Greek (alpha..omega, both cases folded to lower-case letters)
    0x391|0x3b1=>b'a',0x392|0x3b2=>b'b',0x393|0x3b3=>b'g',0x394|0x3b4=>b'd',
    0x395|0x3b5=>b'e',0x396|0x3b6=>b'z',0x397|0x3b7=>b'e',0x398|0x3b8=>b't',
    0x399|0x3b9=>b'i',0x39a|0x3ba=>b'k',0x39b|0x3bb=>b'l',0x39c|0x3bc=>b'm',
    0x39d|0x3bd=>b'n',0x39e|0x3be=>b'x',0x39f|0x3bf=>b'o',0x3a0|0x3c0=>b'p',
    0x3a1|0x3c1=>b'r',0x3a3|0x3c3|0x3c2=>b's',0x3a4|0x3c4=>b't',
    0x3a5|0x3c5=>b'y',0x3a6|0x3c6=>b'f',0x3a7|0x3c7=>b'h',
    0x3a8|0x3c8=>b'p',0x3a9|0x3c9=>b'o',
    // Cyrillic (a..ya)
    0x410=>b'A',0x430=>b'a',0x411|0x431=>b'b',0x412|0x432=>b'v',0x413|0x433=>b'g',
    0x414|0x434=>b'd',0x415|0x435|0x401|0x451=>b'e',0x416|0x436=>b'z',
    0x417|0x437=>b'z',0x418|0x438=>b'i',0x419|0x439=>b'y',0x41a|0x43a=>b'k',
    0x41b|0x43b=>b'l',0x41c=>b'M',0x43c=>b'm',0x41d|0x43d=>b'n',0x41e|0x43e=>b'o',
    0x41f|0x43f=>b'p',0x420|0x440=>b'r',0x421|0x441=>b's',0x422|0x442=>b't',
    0x423|0x443=>b'u',0x424|0x444=>b'f',0x425|0x445=>b'h',0x426|0x446=>b'c',
    0x427|0x447=>b'c',0x428|0x448=>b's',0x429|0x449=>b's',0x42a|0x44a=>b'\'',
    0x42b|0x44b=>b'y',0x42c|0x44c=>b'\'',0x42d|0x44d=>b'e',0x42e|0x44e=>b'u',
    0x42f|0x44f=>b'a',0x404|0x454=>b'e',0x406|0x456=>b'i',0x407|0x457=>b'i',
    0x490|0x491=>b'g',
    // Symbols with a close ASCII rendering (nav arrows, ticks, stars,
    // bullets, dashes, quotes) instead of '?'.
    0x2190|0x21d0=>b'<',0x2192|0x21d2=>b'>',0x2191|0x25b2|0x25b4=>b'^',
    0x2193|0x25bc|0x25be=>b'v',0x2194=>b'-',0x2713|0x2714=>b'v',
    0x2717|0x2718|0xd7=>b'x',0x2605|0x2606=>b'*',0x2022|0xb7|0x2027=>b'.',
    0x2013|0x2014|0x2212=>b'-',0x2018|0x2019=>b'\'',0x201c|0x201d=>b'"',
    0x2026=>b'.',0xa0=>b' ',0x20ac=>b'E',0xa3=>b'L',0xa5=>b'Y',
    0x25aa|0x25a0|0x25a1|0x2610=>b'#',0x2611=>b'v',0x2764=>b'*',
    // Combining marks / joiners / soft hyphen: no glyph of their own.
    0x300..=0x36f|0x200b..=0x200f|0xfeff|0xad=>b' ',
    // Unmapped scripts render as .notdef tofu boxes, not '?' runs
    // (example.com Arabic/Chinese paragraphs): sentinel 1 = wide
    // (CJK/Hangul/fullwidth, 1em advance), 2 = narrow (Arabic,
    // Hebrew, Indic, Thai, ...). web_text draws the box; a loaded
    // webfont draws its own .notdef for these codes.
    0x1100..=0x115f|0x2e80..=0xa4cf|0xac00..=0xd7a3|0xf900..=0xfaff
    |0xfe30..=0xfe6f|0xff00..=0xff60|0x20000..=0x2fffd=>1,
    _=>2}}
fn numeric_entity(s:&[u8])->Option<(u8,usize)>{
    let tail=s.strip_prefix(b"&#")?;let (radix,skip)=if tail.first().is_some_and(|b|matches!(*b,b'x'|b'X')){(16,1)}else{(10,0)};
    let n=tail[skip..].iter().take(9).position(|v|*v==b';')?;if n==0{return None;}let mut cp=0u32;for b in &tail[skip..skip+n]{cp=cp.checked_mul(radix)?.checked_add((*b as char).to_digit(radix)?)?;}if char::from_u32(cp).is_none(){return None;}Some((ascii_codepoint(cp),2+skip+n+1))
}
fn utf8_ascii(s:&[u8])->Option<(u8,usize)>{let first=*s.first()?;let n=match first{0xc2..=0xdf=>2,0xe0..=0xef=>3,0xf0..=0xf4=>4,_=>return None};let c=core::str::from_utf8(s.get(..n)?).ok()?.chars().next()?;Some((ascii_codepoint(c as u32),n))}

fn json_unescape(s:&str)->alloc::string::String{
    let mut out=alloc::string::String::new();let mut chars=s.chars();
    while let Some(c)=chars.next(){
        if c!='\\'{out.push(c);continue;}
        match chars.next(){
            Some('n')=>out.push('\n'),Some('t')=>out.push('\t'),Some('r')=>out.push('\r'),
            Some('u')=>{let hex:alloc::string::String=chars.by_ref().take(4).collect();
                if let Some(cp)=u32::from_str_radix(&hex,16).ok().and_then(char::from_u32){out.push(cp);}}
            Some(other)=>out.push(other),None=>{}
        }
    }out
}
fn json_field(text:&str,key:&str)->Option<alloc::string::String>{
    let pat=alloc::format!("\"{}\":\"",key);
    let at=text.find(&pat)?+pat.len();
    let mut i=at;let bytes=text.as_bytes();
    while i<bytes.len(){
        if bytes[i]==b'\\'{i+=2;continue;}
        if bytes[i]==b'"'{return Some(json_unescape(&text[at..i]));}
        i+=1;
    }None
}
fn json_num(text:&str,key:&str)->Option<u32>{
    let pat=alloc::format!("\"{}\":",key);
    let at=text.find(&pat)?+pat.len();
    let digits:alloc::string::String=text[at..].chars().take_while(|c|c.is_ascii_digit()).collect();
    digits.parse().ok()
}
fn json_string_array(text:&str)->alloc::vec::Vec<alloc::string::String>{
    let mut out=alloc::vec::Vec::new();let bytes=text.as_bytes();let mut i=0;
    while i<bytes.len()&&out.len()<32{
        if bytes[i]==b'"'{
            let start=i+1;i=start;
            while i<bytes.len(){if bytes[i]==b'\\'{i+=2;continue;}if bytes[i]==b'"'{break;}i+=1;}
            if i<bytes.len(){out.push(json_unescape(&text[start..i]));i+=1;continue;}
        }
        i+=1;
    }out
}
fn json_header_pairs(text:&str)->alloc::vec::Vec<(alloc::vec::Vec<u8>,alloc::vec::Vec<u8>)>{
    // headers:[["k","v"],...] — strings after the headers key, paired.
    let Some(at)=text.find("\"headers\":")else{return alloc::vec::Vec::new();};
    let rest=&text[at..];
    let mut depth=0i32;let mut end=rest.len();let mut in_str=false;let mut esc=false;
    for (i,c) in rest.char_indices(){
        if esc{esc=false;continue;}
        if c=='\\'&&in_str{esc=true;continue;}
        match c{'"'=>in_str=!in_str,'[' if !in_str=>depth+=1,']' if !in_str=>{depth-=1;if depth==0{end=i+1;break;}}_=>{}}
    }
    let strings=json_string_array(&rest[..end]);
    // first string is "headers" itself only if quoted in slice; it is.
    let strings=&strings[1.min(strings.len())..];
    let mut out=alloc::vec::Vec::new();
    let mut it=strings.iter();
    while let (Some(k),Some(v))=(it.next(),it.next()){
        if out.len()>=32{break;}
        out.push((k.clone().into_bytes(),v.clone().into_bytes()));
    }out
}
fn js_quote(out:&mut alloc::vec::Vec<u8>,s:&[u8]){out.push(b'"');const H:&[u8;16]=b"0123456789abcdef";for &b in s{match b{b'"'|b'\\'=>{out.push(b'\\');out.push(b);},32..=126=>out.push(b),_=>{out.extend_from_slice(b"\\u00");out.push(H[(b>>4)as usize]);out.push(H[(b&15)as usize]);}}}out.push(b'"');}
fn js_utf8_quote(out:&mut alloc::vec::Vec<u8>,s:&str){
    const H:&[u8;16]=b"0123456789abcdef";out.push(b'"');
    for ch in s.chars(){match ch{'"'|'\\'=>{out.push(b'\\');out.push(ch as u8);},'\u{2028}'|'\u{2029}'=>{out.extend_from_slice(if ch=='\u{2028}'{b"\\u2028"}else{b"\\u2029"});},c if (c as u32)<32=>{let b=c as u8;out.extend_from_slice(b"\\u00");out.push(H[(b>>4)as usize]);out.push(H[(b&15)as usize]);},c=>{let mut tmp=[0;4];out.extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());}}}out.push(b'"');
}
fn js_text(s:&[u8],out:&mut[u8;TEXT])->usize{
    let mut n=0;let mut i=0;
    while i<s.len()&&n<TEXT{
        let b=s[i];
        if b>=128{
            if let Some((v,step))=utf8_ascii(&s[i..]){out[n]=v;n+=1;i+=step;continue;}
            if b&0xc0==0x80{i+=1;continue;}
            out[n]=b'?';n+=1;i+=1;continue;
        }
        out[n]=if b.is_ascii_whitespace(){b' '}else if (32..127).contains(&b){b}else{b'?'};n+=1;i+=1;
    }
    n
}
fn url(base:&[u8],href:&[u8])->Option<Link>{let l=url_raw(base,href)?;if base.starts_with(b"https://")&&!l.url[..l.len].starts_with(b"https://"){return None;}Some(l)}
// Resolve without the https-downgrade rejection: subresource_url
// applies CSP/mixed-content policy (block or upgrade) instead.
fn url_raw(base:&[u8],href:&[u8])->Option<Link>{let mut decoded=[0u8;crate::http::URL_CAP];let(mut i,mut n)=(0,0);while i<href.len(){if n==decoded.len(){return None;}let mut consumed=1;let mut b=href[i];for ent in [b"&amp;".as_slice(),b"&#38;",b"&#x26;"]{if href[i..].starts_with(ent){b=b'&';consumed=ent.len();break;}}decoded[n]=b;n+=1;i+=consumed;}let mut l=EMPTY_LINK;l.len=crate::http::resolve_url(base,&decoded[..n],&mut l.url)?;Some(l)}
fn srcset_url(base:&[u8],srcset:&[u8])->Option<Link>{
    let mut best:Option<(u32,Link)>=None;let mut largest:Option<(u32,Link)>=None;
    for cand in srcset.split(|c|*c==b','){
        let cand=trim(cand);if cand.is_empty(){continue;}
        let mut parts=cand.split(|c|c.is_ascii_whitespace()).filter(|v|!v.is_empty());
        let Some(href)=parts.next()else{continue;};
        let mut w=0u32;
        if let Some(d)=parts.next(){if let Some(n)=d.strip_suffix(b"w"){for &c in n{if c.is_ascii_digit(){w=w.saturating_mul(10)+(c-48)as u32;}}}}
        let Some(l)=subresource_url(base,href,crate::webpolicy::Dest::Img,None)else{continue;};
        if largest.as_ref().is_none_or(|(lw,_)|w>*lw){largest=Some((w,l));}
        if w>=320&&best.as_ref().is_none_or(|(bw,_)|w<*bw){best=Some((w,l));}
    }
    best.or(largest).map(|(_,l)|l)
}
fn tag_end(s:&[u8])->Option<usize>{let mut q=0;for(i,b)in s.iter().enumerate().skip(1){if q!=0{if *b==q{q=0;}}else if *b==b'\''||*b==b'"'{q=*b;}else if *b==b'>'{return Some(i);}}None}
// Bounded compound and descendant selectors; unsupported syntax is rejected rather than partially matched.
fn ident(b:u8)->bool{b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_')}
// A bounded compound selector matcher with presence/equality attributes and
// :root/:link. Reject unknown pseudo classes rather than applying them globally.
fn selector_attribute(s:&[u8])->Option<(&[u8],u8,Option<&[u8]>)>{
    let s=trim(s);let n=s.iter().position(|b|!ident(*b)).unwrap_or(s.len());if n==0{return None;}let name=&s[..n];let rest=trim(&s[n..]);if rest.is_empty(){return Some((name,0,None));}
    let (op,tail)=if let Some(v)=rest.strip_prefix(b"="){(b'=',v)}
        else if rest.len()>=2&&rest[1]==b'='&&matches!(rest[0],b'~'|b'|'|b'^'|b'$'|b'*'){(rest[0],&rest[2..])}else{return None;};
    let val=trim(tail);let v=if let Some(q)=val.first().filter(|&&q|matches!(q,b'\''|b'"')){if val.len()<2||val.last()!=Some(q){return None;}&val[1..val.len()-1]}else{if val.is_empty()||!val.iter().all(|b|ident(*b)){return None;}val};Some((name,op,Some(v)))
}
fn attribute_matches(actual:&[u8],op:u8,value:&[u8])->bool{
    match op{b'='=>actual==value,b'~'=>!value.is_empty()&&actual.split(|b|b.is_ascii_whitespace()).any(|v|v==value),
        b'|'=>actual==value||actual.strip_prefix(value).is_some_and(|tail|tail.starts_with(b"-")),
        b'^'=>!value.is_empty()&&actual.starts_with(value),b'$'=>!value.is_empty()&&actual.ends_with(value),
        b'*'=>!value.is_empty()&&actual.windows(value.len()).any(|v|v==value),_=>false}
}
// Batch 2 selector survival: dynamic pseudo-classes (:hover/:focus/...)
// and pseudo-elements (::before/...) keep their rule but never match a
// static element instead of dropping the whole rule; structural
// pseudo-classes (:first-child/:nth-child(2n+1)/:nth-of-type/:empty/...)
// match against the DOM sibling chain; + and ~ sibling combinators match
// previous element siblings. Unknown pseudos still drop the rule.
#[derive(Clone,Copy)]struct SelCtx<'a>{tag:&'a[u8],attrs:&'a[u8],src:&'a[u8],dom:&'a coreweb::Tree,node:usize}
fn node_tag_attrs<'a>(src:&'a[u8],dom:&coreweb::Tree,node:usize)->Option<(&'a[u8],&'a[u8])>{
    let n=dom.nodes.get(node)?;if n.text||node==0{return None;}
    let raw=trim(src.get(n.start+1..n.start+n.len.saturating_sub(1))?);
    let raw=raw.strip_prefix(b"/").map_or(raw,trim);
    let k=raw.iter().position(|v|v.is_ascii_whitespace()||*v==b'/').unwrap_or(raw.len());
    if k==0{None}else{Some((&raw[..k],&raw[k..]))}
}
fn sibling_pos(ctx:SelCtx,of_type:bool)->Option<(usize,usize)>{
    if ctx.node==0||ctx.node>=ctx.dom.len{return None;}
    let parent=ctx.dom.nodes[ctx.node].parent as usize;
    let mut child=ctx.dom.nodes.get(parent)?.first as usize;
    let(mut pos,mut total,mut seen)=(0usize,0usize,false);
    while child!=0&&child<ctx.dom.len{
        let n=ctx.dom.nodes[child];
        if !n.text&&(!of_type||node_tag_attrs(ctx.src,ctx.dom,child).is_some_and(|(t,_)|t.eq_ignore_ascii_case(ctx.tag))){
            total+=1;if child==ctx.node{pos=total;seen=true;}
        }
        child=n.next as usize;
    }
    seen.then_some((pos,total))
}
fn nth_parse(arg:&[u8])->Option<(i32,i32)>{
    let mut buf=[0u8;24];let mut n=0usize;
    for &b in arg{if b.is_ascii_whitespace(){continue;}if n==buf.len(){return None;}buf[n]=b.to_ascii_lowercase();n+=1;}
    let a=&buf[..n];
    if a==b"odd"{return Some((2,1));}if a==b"even"{return Some((2,0));}
    let int=|t:&[u8]|->Option<i32>{if t.is_empty(){return None;}let (sign,digits)=match t[0]{b'-'=>(-1i32,&t[1..]),b'+'=>(1,&t[1..]),_=> (1,t)};if digits.is_empty()||digits.len()>6||!digits.iter().all(u8::is_ascii_digit){return None;}let mut v=0i32;for &d in digits{v=v*10+(d-48)as i32;}Some(sign*v)};
    if let Some(at)=a.iter().position(|b|*b==b'n'){
        let coef=match &a[..at]{b""|b"+"=>1,b"-"=>-1,t=>int(t)?};
        let rest=&a[at+1..];
        // `of <selector>` nth syntax is not modelled; reject rather than guess.
        if rest.windows(2).any(|w|w==b"of"){return None;}
        let b=if rest.is_empty(){0}else{int(rest)?};
        Some((coef,b))
    }else{Some((0,int(a)?))}
}
fn nth_matches((a,b):(i32,i32),pos:usize)->bool{
    let pos=pos as i32;if a==0{return pos==b;}
    let diff=pos-b;diff%a==0&&diff/a>=0
}
fn compound_spec(s:&[u8],element:Option<SelCtx>)->Option<u16>{compound_spec_depth(s,element,0)}
fn compound_spec_depth(s:&[u8],element:Option<SelCtx>,depth:usize)->Option<u16>{
    if depth>4{return None;}
    let mut score=0u16;let mut i=0;if s.first()==Some(&b'*'){i=1;}else if s.first().is_some_and(|b|ident(*b)){i=s.iter().position(|b|!ident(*b)).unwrap_or(s.len());if element.is_some_and(|el|!el.tag.eq_ignore_ascii_case(&s[..i])){return None;}score+=1;}
    while i<s.len(){let k=s[i];i+=1;
        if k==b'['{let e=i+s[i..].iter().position(|b|*b==b']')?;let (name,op,value)=selector_attribute(&s[i..e])?;if let Some(el)=element{let actual=attr(el.attrs,name)?;if value.is_some_and(|v|!attribute_matches(actual,op,v)){return None;}}i=e+1;score=score.saturating_add(16);continue;}
        if k==b':'&&s.get(i)==Some(&b':'){
            // Pseudo-element: generated content is not modelled, so the
            // rule survives cascade accounting but never matches.
            i+=1;let e=s[i..].iter().position(|b|!ident(*b)).map_or(s.len(),|n|i+n);if e==i{return None;}
            i=e;if s.get(i)==Some(&b'('){let mut nesting=0usize;while i<s.len(){match s[i]{b'('=>nesting+=1,b')'=>{nesting-=1;if nesting==0{i+=1;break;}},_=>{}}i+=1;}if nesting!=0{return None;}}
            if element.is_some(){return None;}score=score.saturating_add(1);continue;
        }
        if !matches!(k,b'.'|b'#'|b':'){return None;}
        // CSS escapes in idents (e.g. .\:focus, .govuk-\!-display-none):
        // scan past escaped chars, compare unescaped below.
        let mut e=i;while e<s.len(){if s[e]==b'\\'&&e+1<s.len(){e+=2;}else if ident(s[e]){e+=1;}else{break;}}
        if e==i{return None;}let v=&s[i..e];
        if k==b':'&&matches!(v,b"is"|b"where"|b"not")&&s.get(e)==Some(&b'('){
            let start=e+1;let mut p=start;let mut nesting=1usize;let mut quote=0u8;let mut escaped=false;
            while p<s.len(){let c=s[p];if quote!=0{if escaped{escaped=false;}else if c==b'\\'{escaped=true;}else if c==quote{quote=0;}}else if matches!(c,b'\''|b'"'){quote=c;}else if c==b'(' {nesting+=1;}else if c==b')'{nesting-=1;if nesting==0{break;}}p+=1;}
            if nesting!=0{return None;}let mut max=0u16;let mut any=false;let mut count=0usize;
            for arg in css_parts(&s[start..p],b','){
                let arg=trim(arg);count+=1;if count>16{return None;}
                let spec=compound_spec_depth(arg,None,depth+1)?;
                max=max.max(spec);
                if let Some(el)=element{any|=compound_spec_depth(arg,Some(el),depth+1).is_some();}
            }
            if count==0{return None;}if element.is_some()&&((v==b"not"&&any)||(v!=b"not"&&!any)){return None;}
            if v!=b"where"{score=score.saturating_add(max);}i=p+1;continue;
        }
        if k==b':'{
            let nth=matches!(v,b"nth-child"|b"nth-last-child"|b"nth-of-type"|b"nth-last-of-type");
            if nth{
                if s.get(e)!=Some(&b'('){return None;}
                let close=e+1+s[e+1..].iter().position(|b|*b==b')')?;
                let formula=nth_parse(&s[e+1..close])?;
                if let Some(el)=element{
                    // Styles match during the single parse pass, before
                    // later siblings exist: nth-last-* cannot be decided
                    // yet and must never match rather than match everything
                    // as if it were last. nth-child depends only on the
                    // already-parsed previous siblings, so it is exact.
                    if v.starts_with(b"nth-last"){return None;}
                    let (pos,_)=sibling_pos(el,v.ends_with(b"of-type"))?;
                    if !nth_matches(formula,pos){return None;}
                }
                score=score.saturating_add(16);i=close+1;continue;
            }
            if matches!(v,b"first-child"|b"last-child"|b"only-child"|b"first-of-type"|b"last-of-type"|b"only-of-type"|b"empty"){
                if let Some(el)=element{
                    // As nth-last-*: last/only/empty depend on unparsed
                    // siblings/children, so they never match in this pass.
                    if !matches!(v,b"first-child"|b"first-of-type"){return None;}
                    let (pos,_)=sibling_pos(el,v.ends_with(b"of-type"))?;
                    if pos!=1{return None;}
                }
                score=score.saturating_add(16);i=e;continue;
            }
            if matches!(v,b"root"|b"link"|b"any-link"){
                if let Some(el)=element{if v==b"root"{if !el.tag.eq_ignore_ascii_case(b"html"){return None;}}else if !el.tag.eq_ignore_ascii_case(b"a")||attr(el.attrs,b"href").is_none(){return None;}}
                score=score.saturating_add(16);i=e;continue;
            }
            // State pseudo-classes decidable from attributes match
            // statically: a checked sidebar-toggle checkbox reveals
            // its panel (Wikipedia), disabled controls grey out.
            if matches!(v,b"checked"|b"disabled"|b"enabled"|b"required"|b"optional"|b"read-only"|b"read-write"|b"placeholder-shown"){
                if let Some(el)=element{
                    let has=|name:&[u8]|attr(el.attrs,name).is_some();let tag_is=|t:&[u8]|el.tag.eq_ignore_ascii_case(t);
                    let ok=match v{
                        b"checked"=>has(b"checked")||has(b"selected"),
                        b"disabled"=>has(b"disabled"),
                        b"enabled"=>(tag_is(b"input")||tag_is(b"button")||tag_is(b"select")||tag_is(b"textarea")||tag_is(b"option"))&&!has(b"disabled"),
                        b"required"=>has(b"required"),
                        b"optional"=>(tag_is(b"input")||tag_is(b"select")||tag_is(b"textarea"))&&!has(b"required"),
                        b"read-only"=>has(b"readonly")||!(tag_is(b"input")||tag_is(b"textarea")),
                        b"read-write"=>(tag_is(b"input")||tag_is(b"textarea"))&&!has(b"readonly")&&!has(b"disabled"),
                        _=>has(b"placeholder")&&attr(el.attrs,b"value").map_or(true,|x|trim(x).is_empty()),
                    };
                    if !ok{return None;}
                }
                score=score.saturating_add(16);i=e;continue;
            }
            // Dynamic/state pseudo-classes never match a static render.
            if matches!(v,b"hover"|b"focus"|b"active"|b"visited"|b"focus-visible"|b"focus-within"|b"target"|b"autofill"|b"valid"|b"invalid"|b"user-valid"|b"user-invalid"|b"in-range"|b"out-of-range"|b"indeterminate"|b"default"|b"fullscreen"|b"modal"|b"paused"|b"playing"|b"muted"|b"locked"|b"open"|b"closed"|b"defined"|b"host"|b"scope"|b"current"|b"past"|b"future"){
                if element.is_some(){return None;}
                score=score.saturating_add(16);i=e;continue;
            }
            return None;
        }
        else if let Some(el)=element{
            let mut unesc=[0u8;64];let mut un=0usize;let mut q=0usize;
            while q<v.len()&&un<64{if v[q]==b'\\'&&q+1<v.len(){q+=1;}unesc[un]=v[q];un+=1;q+=1;}
            let v=&unesc[..un];
            if k==b'.'{if !attr(el.attrs,b"class").is_some_and(|a|a.split(|b|b.is_ascii_whitespace()).any(|x|x==v)){return None;}}else if attr(el.attrs,b"id")!=Some(v){return None;}}
        score=score.saturating_add(if k==b'#'{256}else{16});i=e;
    }(!s.is_empty()).then_some(score)
}
// Combinators before each part: 0 descendant, 1 child, 2 adjacent, 3 general sibling.
fn selector_parts(s:&[u8])->Option<([&[u8];8],[u8;8],usize)>{
    let mut parts=[b"".as_slice();8];let mut comb=[0u8;8];let mut n=0;let mut p=0;let mut pending:Option<u8>=None;
    while p<s.len(){while p<s.len()&&s[p].is_ascii_whitespace(){p+=1;}if p==s.len(){break;}
        if matches!(s[p],b'>'|b'+'|b'~'){if n==0||pending.is_some(){return None;}pending=Some(match s[p]{b'>'=>1,b'+'=>2,_=>3});p+=1;continue;}
        if n==parts.len(){return None;}let start=p;let(mut bracket,mut quote,mut parens)=(false,0u8,0usize);
        while p<s.len(){let v=s[p];if quote!=0{if v==quote{quote=0;}}else if bracket{if matches!(v,b'\''|b'"'){quote=v;}else if v==b']'{bracket=false;}}else if v==b'['{bracket=true;}else if v==b'(' {parens+=1;}else if v==b')'{parens=parens.checked_sub(1)?;}else if parens==0&&(v.is_ascii_whitespace()||matches!(v,b'>'|b'+'|b'~')){break;}p+=1;}
        if bracket||quote!=0||parens!=0||p==start{return None;}parts[n]=&s[start..p];comb[n]=pending.take().unwrap_or(0);n+=1;
    }if n==0||pending.is_some(){None}else{Some((parts,comb,n))}
}
fn selector_spec(s:&[u8])->Option<u16>{
    let (parts,_,n)=selector_parts(s)?;let mut score=0u16;for part in &parts[..n]{score=score.saturating_add(compound_spec(part,None)?);}Some(score)
}
fn selector_match(s:&[u8],tag:&[u8],attrs:&[u8],src:&[u8],dom:&coreweb::Tree,node:usize)->bool{
    let Some((parts,comb,n))=selector_parts(s)else{return false;};
    if compound_spec(parts[n-1],Some(SelCtx{tag:tag,attrs:attrs,src,dom,node:node})).is_none(){return false;}
    let mut current=node;
    for i in (0..n-1).rev(){
        let mut found=None;
        match comb[i+1]{
            1=>{
                let parent=dom.nodes.get(current).map_or(0,|v|v.parent as usize);
                if let Some((t,a))=node_tag_attrs(src,dom,parent){if compound_spec(parts[i],Some(SelCtx{tag:t,attrs:a,src,dom,node:parent})).is_some(){found=Some(parent);}}
            }
            2|3=>{
                // Previous element siblings via the parent's child chain.
                let parent=dom.nodes.get(current).map_or(0,|v|v.parent as usize);
                let mut child=dom.nodes.get(parent).map_or(0,|v|v.first as usize);
                let mut prev=0usize;
                while child!=0&&child<dom.len&&child!=current{
                    if !dom.nodes[child].text{
                        if comb[i+1]==3{
                            if let Some((t,a))=node_tag_attrs(src,dom,child){if compound_spec(parts[i],Some(SelCtx{tag:t,attrs:a,src,dom,node:child})).is_some(){found=Some(child);}}
                        }
                        prev=child;
                    }
                    child=dom.nodes[child].next as usize;
                }
                if comb[i+1]==2&&prev!=0{
                    if let Some((t,a))=node_tag_attrs(src,dom,prev){if compound_spec(parts[i],Some(SelCtx{tag:t,attrs:a,src,dom,node:prev})).is_some(){found=Some(prev);}}
                }
            }
            _=>{
                let mut ancestor=dom.nodes.get(current).map_or(0,|v|v.parent as usize);
                while ancestor!=0&&ancestor<dom.len{
                    if let Some((t,a))=node_tag_attrs(src,dom,ancestor){if compound_spec(parts[i],Some(SelCtx{tag:t,attrs:a,src,dom,node:ancestor})).is_some(){found=Some(ancestor);break;}}
                    ancestor=dom.nodes[ancestor].parent as usize;
                }
            }
        }
        let Some(next)=found else{return false;};current=next;
    }true
}
fn inline_tag(t:&[u8])->bool{[b"a".as_slice(),b"span",b"em",b"strong",b"b",b"i",b"small",b"label",b"abbr",b"code",b"u",b"time",b"button",b"img",b"input",b"select",b"textarea"].iter().any(|v|t.eq_ignore_ascii_case(v))}
// Batch 2 media robustness: rem/em/px widths, range syntax
// ((width >= 600px), (400px <= width <= 800px)), leading `not`, and
// unknown features (hover, prefers-*, orientation, height, ...) ignored
// rather than clause-killing when a width feature decides the clause.
// A clause with only unknown features still does not apply (so a dark
// colour-scheme block is not applied unconditionally); `not` negates.
fn media_length(v:&[u8])->Option<usize>{let v=trim(v);if !(v.ends_with(b"px")||v.ends_with(b"em")){return None;}length(v).map(usize::from)}
fn media_cmp(op:&[u8],lhs:usize,rhs:usize)->bool{match op{b">="=>lhs>=rhs,b"<="=>lhs<=rhs,b">"=>lhs>rhs,b"<"=>lhs<rhs,_=>lhs==rhs}}
// None = feature does not decide this clause (unknown/unsupported).
fn media_feature(s:&[u8],width:usize)->Option<bool>{
    let s=trim(s);
    // Range syntax: operands separated by <, <=, >, >= or =.
    if s.windows(2).any(|w|matches!(w,b">="|b"<="))||s.contains(&b'>')||s.contains(&b'<'){
        let mut parts:[&[u8];3]=[b"";3];let mut ops:[&[u8];2]=[b"";2];let mut n=0usize;let mut at=0usize;let mut i=0usize;
        while i<s.len(){
            if matches!(s[i],b'<'|b'>'|b'='){
                if n>=2{return None;}
                let two=i+1<s.len()&&s[i+1]==b'='&&s[i]!=b'=';
                parts[n]=trim(&s[at..i]);ops[n]=&s[i..i+if two{2}else{1}];n+=1;i+=if two{2}else{1};at=i;
            }else{i+=1;}
        }
        if n==0||n>2{return None;}parts[n]=trim(&s[at..]);
        let value=|t:&[u8]|if trim(t)==b"width"{Some(width)}else{media_length(t)};
        let mut ok=true;
        for j in 0..n{ok&=media_cmp(ops[j],value(parts[j])?,value(parts[j+1])?);}
        // A range over a non-width feature is unknown, not false.
        if !(0..=n).any(|j|trim(parts[j])==b"width"){return None;}
        return Some(ok);
    }
    // PIXEL13: unknown/vendor features FAIL the clause (spec: an
    // unknown media feature makes the query "not all"). The old code
    // ignored them whenever a width feature decided, so Al Jazeera's
    // IE fallback `@media (-ms-high-contrast:none) and
    // (min-width:992px){.container--grid .container__inner
    // {display:block}}` applied on desktop and collapsed the card
    // grid to one column. Known features are evaluated for this
    // desktop viewport (assumed height 800, light, fine pointer).
    let (key,v)=match s.iter().position(|b|*b==b':'){
        Some(i)=>(trim(&s[..i]),trim(&s[i+1..])),
        None=>(s,b"".as_slice()),
    };
    match key{
        b"min-width"=>media_length(v).map(|n|width>=n),
        b"max-width"=>media_length(v).map(|n|width<=n),
        b"width"=>media_length(v).map(|n|width==n),
        b"min-height"=>media_length(v).map(|n|800>=n),
        b"max-height"=>media_length(v).map(|n|800<=n),
        b"height"=>media_length(v).map(|n|800==n),
        b"orientation"=>Some(if v==b"landscape"{width>=800}else if v==b"portrait"{width<800}else{false}),
        b"hover"=>Some(v==b"hover"||v.is_empty()),
        b"any-hover"=>Some(v==b"hover"||v.is_empty()),
        b"pointer"=>Some(v==b"fine"||v.is_empty()),
        b"any-pointer"=>Some(v==b"fine"||v.is_empty()),
        b"prefers-color-scheme"=>Some(v==b"light"),
        b"prefers-reduced-motion"=>Some(v==b"no-preference"),
        b"prefers-contrast"=>Some(v==b"no-preference"),
        b"forced-colors"=>Some(v==b"none"),
        b"color"=>Some(v.is_empty()||dim(v).is_some_and(|n|n<=8)),
        b"min-color"=>Some(dim(v).is_some_and(|n|n<=8)),
        b"max-color"=>Some(dim(v).is_some_and(|n|n>=8)),
        b"monochrome"=>Some(v==b"0"),
        b"min-resolution"|b"max-resolution"|b"resolution"=>{
            // Bounded 1dppx = 96dpi = 37.8dpcm display.
            let num=|t:&[u8]|{let mut n=0usize;let mut seen=false;
                for&c in t{if c.is_ascii_digit(){n=n*10+(c-48)as usize;seen=true;}else if c==b'.'{break;}else{return None;}}
                seen.then_some(n)};
            let limit=if v.ends_with(b"dppx"){num(v).map(|n|n*1000)}
                else if v.ends_with(b"dpi"){num(v).map(|n|n*1000/96)}
                else if v.ends_with(b"dpcm"){num(v).map(|n|n*10000/378)}
                else{None};
            limit.map(|n|match key{b"min-resolution"=>1000>=n,b"max-resolution"=>1000<=n,_=>1000==n})
        }
        _=>Some(false),
    }
}
fn media_clause(s:&[u8],width:usize)->bool{
    // Batch 3 (P5): a leading screen/all no longer decides the clause, so
    // `screen and (prefers-color-scheme: dark)` does not apply
    // unconditionally. Unknown features are ignored only when a width
    // feature decides; an unknown-only clause never applies. `not` with a
    // media type negates the type test and the features must still hold
    // for a non-matching type (`not print and (min-width:900px)` is false
    // at 503, true at 1000); for the matching type it negates the feature
    // result (`not screen and (min-width:900px)` is true at 503).
    let mut q=trim(s);
    let mut negate=false;
    if let Some(v)=q.strip_prefix(b"not "){negate=true;q=trim(v);}
    if let Some(v)=q.strip_prefix(b"only "){q=trim(v);}
    let mut type_match:Option<bool>=None;
    if !q.starts_with(b"("){
        let end=q.iter().position(|b|b.is_ascii_whitespace()).unwrap_or(q.len());
        let kind=&q[..end];
        if kind.is_empty()||!kind.iter().all(|b|ident(*b)){return false;}
        type_match=Some(matches!(kind,b"screen"|b"all"));
        q=trim(&q[end..]);
        if !q.is_empty(){
            let Some(v)=q.strip_prefix(b"and")else{return false;};
            q=trim(v);
            if q.is_empty(){return false;}
        }
    }
    // Feature result: Some(true) every feature holds (or none),
    // Some(false) a feature failed (unknown/vendor features fail,
    // PIXEL13), None only for a range over a non-width feature.
    let mut width_true=false;
    let mut width_false=false;
    let mut unknown=false;
    while !q.is_empty(){
        let Some(v)=q.strip_prefix(b"(")else{return false;};
        let Some(end)=v.iter().position(|b|*b==b')')else{return false;};
        match media_feature(trim(&v[..end]),width){
            Some(true)=>width_true=true,
            Some(false)=>width_false=true,
            None=>unknown=true,
        }
        q=trim(&v[end+1..]);
        if q.is_empty(){break;}
        let Some(v)=q.strip_prefix(b"and")else{return false;};
        q=trim(v);
        if q.is_empty(){return false;}
    }
    let feat=if width_false{Some(false)}else if width_true{Some(true)}else if unknown{None}else{Some(true)};
    match (negate,type_match){
        (false,Some(true))|(false,None)=>feat==Some(true),
        (false,Some(false))=>false,
        (true,Some(true))|(true,None)=>feat==Some(false),
        (true,Some(false))=>feat==Some(true),
    }
}
fn media_applies(s:&[u8],width:usize)->bool{s.split(|b|*b==b',').take(8).any(|q|media_clause(q,width))}
 // Leading CSS imports only; preserve source order and evaluate supported media conditions.
 // Reject unsupported import clauses rather than accidentally applying them globally.
// External script URLs in document order, for parallel prefetch
// (M2b stage 3b). Mirrors begin_js eligibility exactly: classic/module
// types only, integrity-bearing and use-credentials scripts excluded,
// script origin policy applied. Deduplicated, bounded at 32.
pub fn external_script_urls(src:&[u8],base:&[u8])->alloc::vec::Vec<Link>{
    let mut out=alloc::vec::Vec::new();let mut pos=0usize;
    while pos<src.len()&&out.len()<32{
        let Some(i)=src[pos..].iter().position(|b|*b==b'<')else{break;};pos+=i;
        if src[pos..].starts_with(b"<!--"){if let Some(end)=src[pos+4..].windows(3).position(|v|v==b"-->"){pos+=end+7;continue;}break;}
        let Some(e)=tag_end(&src[pos..])else{break;};let raw=trim(&src[pos+1..pos+e]);pos+=e+1;
        let k=raw.iter().position(|b|b.is_ascii_whitespace()||*b==b'/').unwrap_or(raw.len());let tag=&raw[..k];
        if tag.eq_ignore_ascii_case(b"style"){if let Some(end)=src[pos..].windows(7).position(|v|v.eq_ignore_ascii_case(b"</style")){pos+=end;continue;}break;}
        if tag.eq_ignore_ascii_case(b"template")||tag.eq_ignore_ascii_case(b"noscript"){
            let stop=if tag.eq_ignore_ascii_case(b"template"){b"</template".as_slice()}else{b"</noscript".as_slice()};
            if let Some(end)=src[pos..].windows(stop.len()).position(|v|v.eq_ignore_ascii_case(stop)){pos+=end;continue;}break;
        }
        if !tag.eq_ignore_ascii_case(b"script"){continue;}
        let Some(end)=src[pos..].windows(8).position(|v|v.eq_ignore_ascii_case(b"</script"))else{break;};
        let a=&raw[k..];
        let module=attr(a,b"type").is_some_and(|v|v.eq_ignore_ascii_case(b"module"));
        let classic=attr(a,b"type").map_or(true,|v|[b"".as_slice(),b"text/javascript",b"application/javascript"].iter().any(|t|v.eq_ignore_ascii_case(t)));
        if (classic||module)&&!(classic&&attr(a,b"nomodule").is_some()){
            if attr(a,b"integrity").is_none()&&!attr(a,b"crossorigin").is_some_and(|v|v.eq_ignore_ascii_case(b"use-credentials")){
                if let Some(href)=attr(a,b"src"){
                    if let Some(l)=subresource_url(base,href,crate::webpolicy::Dest::Script,attr(a,b"nonce")).filter(|l|coreweb::script_allowed(base,&l.url[..l.len])){
                        if !out.iter().any(|v:&Link|v.url[..v.len]==l.url[..l.len]){out.push(l);}
                    }
                }
            }
        }
        pos+=end;
    }
    out
}
pub fn stylesheet_imports(css:&[u8],base:&[u8],viewport:usize)->alloc::vec::Vec<Link>{
    let cleaned=without_comments(css);let mut rest=trim(&cleaned);let mut out=alloc::vec::Vec::new();
    if out.try_reserve_exact(16).is_err(){return out;}
    for _ in 0..32{
        if rest.starts_with(b"@charset "){let Some(end)=css_delimiter(rest,b';')else{break;};rest=trim(&rest[end+1..]);continue;}
        if !rest.starts_with(b"@import"){break;}
        let Some(end)=css_delimiter(rest,b';')else{break;};let item=trim(&rest[7..end]);rest=trim(&rest[end+1..]);
        let parsed=if item.starts_with(b"url("){
            let Some(close)=item.iter().position(|v|*v==b')')else{continue;};let mut href=trim(&item[4..close]);
            if href.len()>=2&&matches!(href[0],b'\''|b'"')&&href[href.len()-1]==href[0]{href=&href[1..href.len()-1];}
            Some((href,trim(&item[close+1..])))
        }else if item.first().is_some_and(|v|matches!(*v,b'\''|b'"')){
            let Some(close)=item[1..].iter().position(|v|*v==item[0])else{continue;};let close=close+1;Some((&item[1..close],trim(&item[close+1..])))
        }else{None};
        let Some((href,media))=parsed else{continue;};if !media.is_empty()&&!media_applies(media,viewport){continue;}
        if let Some(l)=subresource_url(base,href,crate::webpolicy::Dest::Style,None){if out.len()==16{break;}out.push(l);}
    }out
}
// Bounded @supports: (property: value) tests joined by and/or, optional not.
// A test passes only for properties this renderer actually implements; for
// display the value must also be one the layout model understands.
fn supports_decl(s:&[u8])->bool{
    let s=trim(s);let Some(i)=css_delimiter(s,b':')else{return false;};
    let k=trim(&s[..i]);let v=trim(&s[i+1..]);
    if k.starts_with(b"--"){return true;}
    if k.eq_ignore_ascii_case(b"display"){return [b"block".as_slice(),b"inline",b"inline-block",b"flex",b"inline-flex",b"grid",b"inline-grid",b"table",b"table-row",b"table-cell",b"list-item",b"contents",b"none"].contains(&v);}
    [b"color".as_slice(),b"background",b"background-color",b"font-weight",b"font-size",b"text-align",b"text-decoration",b"position",b"width",b"max-width",b"height",b"min-height",b"list-style",b"list-style-type",b"padding",b"padding-inline",b"padding-block",b"margin",b"margin-inline",b"gap",b"grid-gap",b"grid-template-columns",b"flex-direction",b"flex-flow",b"float",b"visibility",b"opacity",b"clip",b"clip-path",b"border",b"border-width",b"border-color",b"border-style",b"border-radius",b"box-shadow",b"background-image",b"line-height"].iter().any(|p|k.eq_ignore_ascii_case(p))
}
fn supports_applies(mut q:&[u8])->bool{
    let mut negate=false;
    if let Some(v)=q.strip_prefix(b"not "){negate=true;q=trim(v);}
    if q.starts_with(b"selector(")||q.starts_with(b"font-tech(")||q.starts_with(b"font-format("){return negate;}
    // Split top-level and/or chains; mixed chains evaluate left to right.
    let mut result:Option<bool>=None;let mut or_next=false;let mut rest=q;
    loop{
        rest=trim(rest);
        let Some(inner)=rest.strip_prefix(b"(")else{return false;};
        let mut depth=1usize;let mut end=None;
        for(i,&c)in inner.iter().enumerate(){if c==b'(' {depth+=1;}else if c==b')'{depth-=1;if depth==0{end=Some(i);break;}}}
        let Some(end)=end else{return false;};
        let test=supports_decl(&inner[..end]);
        result=Some(match result{None=>test,Some(r)=>if or_next{r||test}else{r&&test}});
        rest=trim(&inner[end+1..]);
        if rest.is_empty(){break;}
        if let Some(v)=rest.strip_prefix(b"and "){or_next=false;rest=v;}
        else if let Some(v)=rest.strip_prefix(b"or "){or_next=true;rest=v;}
        else{return false;}
    }
    result.is_some_and(|r|r!=negate)
}
fn css_rules(mut css:&[u8],out:&mut[Rule],count:&mut usize,viewport:usize,level:usize,deferred:&mut CssVec<CssVec<u8>>,deferred_bytes:&mut usize,diag:&mut[usize;4]){
    // Batch 5: keep scanning after the rule cap so dropped rules are
    // counted (diag[3]) instead of silently truncating the sheet.
    while !css.is_empty(){crate::desktop::browser_poll();
        css=trim(css);if css.starts_with(b"/*"){let Some(e)=css[2..].windows(2).position(|v|v==b"*/")else{break;};css=&css[e+4..];continue;}
        let Some(i)=css_delimiter(css,b'{')else{break;};
        // Statement at-rules such as @charset/import must not swallow the next rule.
        if css.starts_with(b"@") {if let Some(end)=css_delimiter(&css[..i],b';'){css=&css[end+1..];continue;}}
        // Skip balanced nested rules (@media/@supports etc.) rather than treating inner selectors as global.
        let mut depth=1usize;let mut end=None;let mut quote=0u8;let mut escaped=false;
        for (j,&v) in css[i+1..].iter().enumerate(){if quote!=0{if escaped{escaped=false;}else if v==b'\\'{escaped=true;}else if v==quote{quote=0;}continue;}if matches!(v,b'\''|b'"'){quote=v;continue;}if v==b'{'{depth+=1;}else if v==b'}'{depth-=1;if depth==0{end=Some(i+1+j);break;}}}
        let Some(j)=end else{break;};let sel=trim(&css[..i]);let body=&css[i+1..j];css=&css[j+1..];
        if sel.starts_with(b"@"){
            // @layer applies in source order (layer precedence is not modelled);
            // @supports applies only when every tested property is supported.
            let apply=if let Some(q)=sel.strip_prefix(b"@media"){media_applies(q,viewport)}
                else if sel==b"@layer"||sel.starts_with(b"@layer "){true}
                else if let Some(q)=sel.strip_prefix(b"@supports"){supports_applies(trim(q))}
                else{false};
            if apply&&level<4{css_rules(body,out,count,viewport,level+1,deferred,deferred_bytes,diag);}else{diag[1]+=1;}
            continue;
        }
        let has_vars=body.windows(4).any(|w|w==b"var("||w.eq_ignore_ascii_case(b"url("))||css_parts(body,b';').any(|d|trim(d).starts_with(b"--"));
        let raw=if has_vars&&body.len()<=65536&&deferred.len()<4096&&deferred_bytes.saturating_add(body.len())<=1024*1024{*deferred_bytes+=body.len();deferred.push(body.to_vec());deferred.len()as u32}else{0};
        for important in [false,true]{
            let mut b=EMPTY;style(&mut b,body,important,None);if b.declared==0&&raw==0{if !important{diag[2]+=1;}continue;}
            for s in css_parts(sel,b','){let s=trim(s);if s.len()>256{if !important{diag[0]+=1;}continue;}let Some(spec)=selector_spec(s)else{if !important{diag[0]+=1;}continue;};let mut r=EMPTY_RULE;r.selector[..s.len()].copy_from_slice(s);r.len=s.len();r.spec=spec;r.important=important;r.style=b;r.deferred=raw;
                if *count<out.len(){r.order=*count as u32;out[*count]=r;*count+=1;}
                else{
                    // Cap full (small heap): a layout-bearing rule evicts
                    // the earliest cosmetic-only rule instead of being
                    // truncated away (news homepages ship >3072 rules;
                    // grid/skip-link rules often sit late in the sheet).
                    const LAYOUT:u32=DISPLAY|GRID|POSITION|CLIP|VISIBILITY|WIDTH|OFFSET|DIRECTION;
                    let slot=if b.declared&LAYOUT!=0{out[..*count].iter().position(|x|x.style.declared&LAYOUT==0)}else{None};
                    match slot{Some(i)=>{r.order=out[i].order;out[i]=r;diag[3]+=1;}None=>{diag[3]+=1;}}
                }}
        }
    }
}
// Only a bounded string-literal concatenation expression; no arbitrary JS, loops or host calls.
fn string_expression(mut s:&[u8],out:&mut[u8;TEXT])->Option<usize>{let mut n=0;for _ in 0..8{let (v,rest)=literal(trim(s))?;if v.len()>out.len()-n{return None;}out[n..n+v.len()].copy_from_slice(v);n+=v.len();let rest=trim(rest);if matches!(rest,b""|b";"){return Some(n);}s=rest.strip_prefix(b"+")?;}None}
fn literal(s:&[u8])->Option<(&[u8],&[u8])>{let q=*s.first()?;if q!=b'\''&&q!=b'"'{return None;}let e=s[1..].iter().position(|v|*v==q)?+1;let a=&s[1..e];if a.iter().any(|v|*v<32||*v>=127||*v==b'\\'){return None;}Some((a,&s[e+1..]))}
// Uncompressed 24-bit BMP only; bounded dimensions and checked offsets.
// Bounded inline/external SVG subset rasteriser (batch 3). Shapes and
// paths only: rect/circle/ellipse/line/polyline/polygon/path (M L H V C S
// Q T A Z, absolute and relative, curves flattened, arcs as chords), fill
// and stroke with inheritance, viewBox scaling, translate/scale/matrix
// transforms. No script, no external references, no <use>/<image>/<text>:
// unknown elements are skipped, never fetched. Caps: 512 KiB input,
// 1024 shapes, 20000 path points, nesting depth 32, raster <=320x180.
// Fill uses the even-odd rule, which gives letter counters (BBC blocks)
// correctly; overlapping subpaths in one path may hole instead of union.

fn svg_floor(v:f32)->f32{let i=v as i32 as f32;if v<i{i-1.0}else{i}}
fn svg_ceil(v:f32)->f32{let i=v as i32 as f32;if v>i{i+1.0}else{i}}
fn svg_round(v:f32)->f32{svg_floor(v+0.5)}
fn svg_sqrt(v:f32)->f32{if !(v>0.0){return 0.0;}let mut x=if v>1.0{v}else{1.0};for _ in 0..24{x=0.5*(x+v/x);}x}
fn svg_num(s:&[u8])->Option<f32>{
    let s=trim(s);
    if s.is_empty()||s.len()>24{return None;}
    let text=core::str::from_utf8(s).ok()?;
    let v:f32=text.parse().ok()?;
    (v.is_finite()&&v.abs()<=1_000_000.0).then_some(v)
}
fn svg_len(s:&[u8])->Option<f32>{
    let s=trim(s);
    let s=s.strip_suffix(b"px").unwrap_or(s);
    if s.ends_with(b"%"){return None;}
    svg_num(s)
}
fn svg_color(v:&[u8],current:Color)->Option<Option<Color>>{
    let v=trim(v);
    if v.eq_ignore_ascii_case(b"none")||v.eq_ignore_ascii_case(b"transparent"){return Some(None);}
    if v.eq_ignore_ascii_case(b"currentColor"){return Some(Some(current));}
    if let Some(c)=rgb(v){return Some(Some(c));}
    // Extended named colours common in icon sets.
    let named=[(b"grey".as_slice(),[128,128,128]),(b"silver",[192,192,192]),(b"maroon",[128,0,0]),(b"purple",[128,0,128]),(b"fuchsia",[255,0,255]),(b"lime",[0,255,0]),(b"olive",[128,128,0]),(b"yellow",[255,255,0]),(b"aqua",[0,255,255]),(b"teal",[0,128,128]),(b"orange",[255,165,0]),(b"pink",[255,192,203]),(b"brown",[165,42,42]),(b"gold",[255,215,0])];
    for (n,c) in named{if v.eq_ignore_ascii_case(n){return Some(Some(c));}}
    None
}
#[derive(Clone,Copy)]
struct SvgCtx{fill:Option<Color>,stroke:Option<Color>,stroke_w:f32,alpha:f32,m:[f32;6],even_odd:bool}
fn svg_mul(a:[f32;6],b:[f32;6])->[f32;6]{
    [a[0]*b[0]+a[2]*b[1],a[1]*b[0]+a[3]*b[1],a[0]*b[2]+a[2]*b[3],a[1]*b[2]+a[3]*b[3],a[0]*b[4]+a[2]*b[5]+a[4],a[1]*b[4]+a[3]*b[5]+a[5]]
}
fn svg_numbers(s:&[u8],out:&mut alloc::vec::Vec<f32>,cap:usize)->bool{
    let mut i=0;
    while i<s.len(){
        while i<s.len()&&(s[i].is_ascii_whitespace()||s[i]==b','){i+=1;}
        if i>=s.len(){break;}
        let start=i;
        if matches!(s[i],b'-'|b'+'){i+=1;}
        let mut dot=false;
        while i<s.len()&&(s[i].is_ascii_digit()||(s[i]==b'.'&&!dot)){if s[i]==b'.'{dot=true;}i+=1;}
        if i<s.len()&&matches!(s[i],b'e'|b'E'){
            let mut j=i+1;
            if j<s.len()&&matches!(s[j],b'-'|b'+'){j+=1;}
            if j<s.len()&&s[j].is_ascii_digit(){i=j;while i<s.len()&&s[i].is_ascii_digit(){i+=1;}}
        }
        if i==start{return false;}
        match svg_num(&s[start..i]){Some(v)=>{if out.len()>=cap{return false;}out.push(v);}None=>return false}
    }
    true
}
fn svg_transform(v:&[u8])->Option<[f32;6]>{
    let mut m=[1.0,0.0,0.0,1.0,0.0,0.0];
    let mut rest=trim(v);
    let mut count=0;
    while !rest.is_empty(){
        count+=1;if count>8{return None;}
        let open=rest.iter().position(|b|*b==b'(')?;
        let name=trim(&rest[..open]);
        let close=rest.iter().position(|b|*b==b')')?;
        if close<open{return None;}
        let mut nums=alloc::vec::Vec::new();
        if !svg_numbers(&rest[open+1..close],&mut nums,6){return None;}
        let t=if name.eq_ignore_ascii_case(b"translate"){
            if nums.is_empty()||nums.len()>2{return None;}
            [1.0,0.0,0.0,1.0,nums[0],if nums.len()>1{nums[1]}else{0.0}]
        }else if name.eq_ignore_ascii_case(b"scale"){
            if nums.is_empty()||nums.len()>2{return None;}
            let sy=if nums.len()>1{nums[1]}else{nums[0]};
            if nums[0]==0.0||sy==0.0||nums[0].abs()>1000.0||sy.abs()>1000.0{return None;}
            [nums[0],0.0,0.0,sy,0.0,0.0]
        }else if name.eq_ignore_ascii_case(b"rotate"){
            if nums.is_empty()||nums.len()==2{return None;}
            let rad=nums[0]*0.017453292519943295;
            // sin/cos via Taylor after range reduction to [-pi,pi].
            let mut r=rad;while r>3.14159265{r-=6.2831853;}while r< -3.14159265{r+=6.2831853;}
            let sin=r-r*r*r/6.0+r*r*r*r*r/120.0-r*r*r*r*r*r*r/5040.0;
            let cos=1.0-r*r/2.0+r*r*r*r/24.0-r*r*r*r*r*r/720.0;
            let rot=[cos,sin,-sin,cos,0.0,0.0];
            if nums.len()==3{svg_mul(svg_mul([1.0,0.0,0.0,1.0,nums[1],nums[2]],rot),[1.0,0.0,0.0,1.0,-nums[1],-nums[2]])}else{rot}
        }else if name.eq_ignore_ascii_case(b"matrix"){
            if nums.len()!=6{return None;}
            [nums[0],nums[1],nums[2],nums[3],nums[4],nums[5]]
        }else{return None;};
        m=svg_mul(m,t);
        rest=trim(&rest[close+1..]);
    }
    Some(m)
}
struct SvgCanvas{w:usize,h:usize,px:alloc::vec::Vec<u8>}
impl SvgCanvas{
    fn blend(&mut self,x:usize,y:usize,c:Color,alpha:f32){
        if x>=self.w||y>=self.h{return;}
        let at=(y*self.w+x)*3;
        let a=alpha.clamp(0.0,1.0);
        for k in 0..3{self.px[at+k]=(self.px[at+k]as f32*(1.0-a)+c[k]as f32*a)as u8;}
    }
    // Cycle 2: fill all subpaths of one shape together so holes work:
    // even-odd toggles on every crossing, nonzero uses winding direction.
    // Filling subpaths separately painted counters/holes solid (GOV.UK
    // crown) and unioned overlaps that should hole.
    fn fill_polygons(&mut self,polys:&[(alloc::vec::Vec<(f32,f32)>,bool)],c:Color,alpha:f32,even_odd:bool){
        let mut min_y=f32::MAX;let mut max_y=f32::MIN;
        for (pts,_) in polys{for &(_,y) in pts{min_y=min_y.min(y);max_y=max_y.max(y);}}
        if min_y>max_y{return;}
        let y0=(svg_floor(min_y)as i32).max(0);
        let y1=(svg_ceil(max_y)as i32).min(self.h as i32);
        let mut xs:alloc::vec::Vec<(f32,i32)>=alloc::vec::Vec::new();
        for y in y0..y1{
            let cy=y as f32+0.5;
            xs.clear();
            for (pts,_) in polys{
                if pts.len()<3{continue;}
                for i in 0..pts.len(){
                    let (x1,y1e)=pts[i];let (x2,y2e)=pts[(i+1)%pts.len()];
                    if (y1e<=cy&&y2e>cy)||(y2e<=cy&&y1e>cy){
                        xs.push((x1+(cy-y1e)*(x2-x1)/(y2e-y1e),if y2e>y1e{1}else{-1}));
                    }
                }
            }
            for i in 1..xs.len(){let mut j=i;while j>0&&xs[j-1].0>xs[j].0{xs.swap(j-1,j);j-=1;}}
            let mut winding=0i32;let mut inside=false;
            for i in 0..xs.len(){
                if even_odd{inside=!inside;}else{winding+=xs[i].1;inside=winding!=0;}
                if inside&&i+1<xs.len(){
                    let xa=(svg_ceil(xs[i].0)as i32).max(0);
                    let xb=(svg_ceil(xs[i+1].0)as i32).min(self.w as i32);
                    for x in xa..xb{self.blend(x as usize,y as usize,c,alpha);}
                }
            }
        }
    }
    fn stroke_polyline(&mut self,pts:&[(f32,f32)],closed:bool,c:Color,alpha:f32,width:f32){
        if pts.len()<2{return;}
        let brush=(svg_round(width)as i32).clamp(1,16);
        let n=if closed{pts.len()}else{pts.len()-1};
        for i in 0..n{
            let (x1,y1)=pts[i];let (x2,y2)=pts[(i+1)%pts.len()];
            let steps=(svg_ceil((x2-x1).abs().max((y2-y1).abs()))as i32).clamp(1,4096);
            for s in 0..=steps{
                let x=x1+(x2-x1)*s as f32/steps as f32;
                let y=y1+(y2-y1)*s as f32/steps as f32;
                for dy in 0..brush{for dx in 0..brush{
                    let px=svg_round(x)as i32+dx-brush/2;
                    let py=svg_round(y)as i32+dy-brush/2;
                    if px>=0&&py>=0{self.blend(px as usize,py as usize,c,alpha);}
                }}
            }
        }
    }
}
// Parse a path `d` into subpaths (device-space points) plus closed flags.
fn svg_path(d:&[u8],m:[f32;6],budget:&mut usize)->alloc::vec::Vec<(alloc::vec::Vec<(f32,f32)>,bool)>{
    let mut out=alloc::vec::Vec::new();
    let mut cur:alloc::vec::Vec<(f32,f32)>=alloc::vec::Vec::new();
    let mut closed=false;
    let (mut cx,mut cy)=(0.0f32,0.0f32);
    let (mut sx,mut sy)=(0.0f32,0.0f32);
    let (mut pcx,mut pcy)=(0.0f32,0.0f32);
    let mut prev_cmd=0u8;
    let mut i=0usize;
    let xf=|x:f32,y:f32|(m[0]*x+m[2]*y+m[4],m[1]*x+m[3]*y+m[5]);
    let push=|cur:&mut alloc::vec::Vec<(f32,f32)>,budget:&mut usize,x:f32,y:f32|{
        if *budget>0&&x.is_finite()&&y.is_finite(){*budget-=1;cur.push(xf(x,y));}
    };
    while i<d.len(){
        while i<d.len()&&(d[i].is_ascii_whitespace()||d[i]==b','){i+=1;}
        if i>=d.len(){break;}
        if !d[i].is_ascii_alphabetic(){break;}
        let cmd=d[i];i+=1;
        let rel=cmd.is_ascii_lowercase();
        let up=cmd.to_ascii_uppercase();
        if up==b'Z'{
            if cur.len()>1{closed=true;}
            if !cur.is_empty(){out.push((core::mem::take(&mut cur),closed));closed=false;}
            cx=sx;cy=sy;prev_cmd=up;continue;
        }
        // Collect this command's numbers up to the next command letter.
        let start=i;
        while i<d.len(){
            if d[i].is_ascii_alphabetic(){
                // Keep exponent markers (1e3, 1.5e-2) inside the number.
                let exp=matches!(d[i],b'e'|b'E')&&i>start&&(d[i-1].is_ascii_digit()||d[i-1]==b'.')
                    &&(d.get(i+1).is_some_and(|b|b.is_ascii_digit())
                        ||(d.get(i+1).is_some_and(|b|matches!(b,b'-'|b'+'))&&d.get(i+2).is_some_and(|b|b.is_ascii_digit())));
                if !exp{break;}
            }
            i+=1;
        }
        let mut nums=alloc::vec::Vec::new();
        if !svg_numbers(&d[start..i],&mut nums,4096){break;}
        let mut at=0usize;
        let mut first=true;
        loop{
            let need=match up{b'M'|b'L'|b'T'=>2,b'H'|b'V'=>1,b'C'=>6,b'S'|b'Q'=>4,b'A'=>7,_=>0};
            if need==0||at+need>nums.len(){break;}
            let g=&nums[at..at+need];at+=need;
            let (ox,oy)=if rel{(cx,cy)}else{(0.0,0.0)};
            match up{
                b'M'=>{
                    if !cur.is_empty(){out.push((core::mem::take(&mut cur),closed));closed=false;}
                    cx=g[0]+ox;cy=g[1]+oy;sx=cx;sy=cy;
                    push(&mut cur,budget,cx,cy);
                    // Subsequent pairs are implicit lineto.
                    while at+2<=nums.len(){
                        let (lx,ly)=(nums[at]+if rel{cx}else{0.0},nums[at+1]+if rel{cy}else{0.0});
                        at+=2;cx=lx;cy=ly;push(&mut cur,budget,cx,cy);
                    }
                }
                b'L'=>{cx=g[0]+ox;cy=g[1]+oy;push(&mut cur,budget,cx,cy);}
                b'H'=>{cx=g[0]+ox;push(&mut cur,budget,cx,cy);}
                b'V'=>{cy=g[0]+oy;push(&mut cur,budget,cx,cy);}
                b'C'|b'S'=>{
                    let (c1x,c1y,c2x,c2y,ex,ey)=if up==b'C'{
                        (g[0]+ox,g[1]+oy,g[2]+ox,g[3]+oy,g[4]+ox,g[5]+oy)
                    }else{
                        let (rx,ry)=if matches!(prev_cmd,b'C'|b'S'){(2.0*cx-pcx,2.0*cy-pcy)}else{(cx,cy)};
                        (rx,ry,g[0]+ox,g[1]+oy,g[2]+ox,g[3]+oy)
                    };
                    for s in 1..=12{
                        let t=s as f32/12.0;let u=1.0-t;
                        let x=u*u*u*cx+3.0*u*u*t*c1x+3.0*u*t*t*c2x+t*t*t*ex;
                        let y=u*u*u*cy+3.0*u*u*t*c1y+3.0*u*t*t*c2y+t*t*t*ey;
                        push(&mut cur,budget,x,y);
                    }
                    pcx=c2x;pcy=c2y;cx=ex;cy=ey;
                }
                b'Q'|b'T'=>{
                    let (qx,qy,ex,ey)=if up==b'Q'{
                        (g[0]+ox,g[1]+oy,g[2]+ox,g[3]+oy)
                    }else{
                        let (rx,ry)=if matches!(prev_cmd,b'Q'|b'T'){(2.0*cx-pcx,2.0*cy-pcy)}else{(cx,cy)};
                        (rx,ry,g[0]+ox,g[1]+oy)
                    };
                    for s in 1..=8{
                        let t=s as f32/8.0;let u=1.0-t;
                        push(&mut cur,budget,u*u*cx+2.0*u*t*qx+t*t*ex,u*u*cy+2.0*u*t*qy+t*t*ey);
                    }
                    pcx=qx;pcy=qy;cx=ex;cy=ey;
                }
                b'A'=>{cx=g[5]+ox;cy=g[6]+oy;push(&mut cur,budget,cx,cy);}
                _=>{}
            }
            first=false;
            if up==b'M'{break;}
        }
        let _=first;
        if !matches!(up,b'C'|b'S'|b'Q'|b'T'){pcx=cx;pcy=cy;}
        prev_cmd=up;
    }
    if !cur.is_empty(){out.push((cur,closed));}
    out
}
fn svg_style_value(style:&[u8],key:&[u8])->Option<alloc::vec::Vec<u8>>{
    for decl in style.split(|b|*b==b';'){
        if let Some(at)=decl.iter().position(|b|*b==b':'){
            if trim(&decl[..at]).eq_ignore_ascii_case(key){
                return Some(trim(&decl[at+1..]).to_vec());
            }
        }
    }
    None
}
// CSS class fills for inline SVG (Bing logo squares: .top_l{fill:#f25022}
// in an external sheet). Populated from parsed rules before rasterising;
// in-document <style> class fills are merged by svg_rasterize_depth.
static mut SVG_FILLS:[([u8;32],usize,Color);32]=[([0;32],0,[0,0,0]);32];
static mut SVG_FILLS_LEN:usize=0;
fn svg_class_fill(class:&[u8])->Option<Color>{
    unsafe{let n=*core::ptr::addr_of!(SVG_FILLS_LEN);
    for (name,len,c) in &(*core::ptr::addr_of!(SVG_FILLS))[..n.min(32)]{
        if *len>0&&&name[..*len]==class{return Some(*c);}
    }}None
}
fn svg_apply_attrs(ctx:&mut SvgCtx,a:&[u8],current:Color){
    let style=attr(a,b"style");
    let get=|key:&[u8]|->Option<alloc::vec::Vec<u8>>{
        if let Some(st)=style{if let Some(v)=svg_style_value(st,key){return Some(v);}}
        attr(a,key).map(|v|v.to_vec())
    };
    if let Some(v)=get(b"fill"){if let Some(c)=svg_color(&v,current){ctx.fill=c;}}
    else if let Some(cls)=attr(a,b"class"){
        for t in cls.split(|c|c.is_ascii_whitespace()).filter(|t|!t.is_empty()){
            if let Some(c)=svg_class_fill(t){ctx.fill=Some(c);break;}
        }
    }
    if let Some(v)=get(b"stroke"){if let Some(c)=svg_color(&v,current){ctx.stroke=c;}}
    if let Some(v)=get(b"stroke-width"){if let Some(n)=svg_len(&v){ctx.stroke_w=n.clamp(0.0,64.0);}}
    if let Some(v)=get(b"opacity"){if let Some(n)=svg_num(&v){ctx.alpha*=n.clamp(0.0,1.0);}}
    if let Some(v)=get(b"fill-opacity"){if let Some(n)=svg_num(&v){ctx.alpha*=n.clamp(0.0,1.0);}}
    if let Some(v)=attr(a,b"transform"){if let Some(t)=svg_transform(v){ctx.m=svg_mul(ctx.m,t);}}
    if get(b"display").is_some_and(|v|trim(&v).eq_ignore_ascii_case(b"none")){ctx.alpha=0.0;}
    if let Some(v)=get(b"fill-rule"){let v=trim(&v);if v.eq_ignore_ascii_case(b"evenodd"){ctx.even_odd=true;}else if v.eq_ignore_ascii_case(b"nonzero"){ctx.even_odd=false;}}
}
pub fn svg_rasterize(doc:&[u8],want_w:usize,want_h:usize,bg:Color,current:Color)->Option<(usize,usize,alloc::vec::Vec<u8>)>{
    // 2x supersample + box downscale: crown/logo path detail at display
    // size (GOV.UK 162x30 from a 324x60 viewBox) aliased into a blob.
    if want_w>0&&want_w<=240&&want_h<=135{
        if let Some((w,h,px))=svg_rasterize_depth(doc,want_w*2,want_h*2,bg,current,0){
            if w>=2&&h>=2&&w%2==0&&h%2==0{
                let (ow,oh)=(w/2,h/2);let mut out=alloc::vec::Vec::new();
                if out.try_reserve_exact(ow*oh*3).is_ok(){
                    for j in 0..oh{for i in 0..ow{for k in 0..3{
                        let sum=px[((2*j)*w+2*i)*3+k]as usize+px[((2*j)*w+2*i+1)*3+k]as usize
                            +px[((2*j+1)*w+2*i)*3+k]as usize+px[((2*j+1)*w+2*i+1)*3+k]as usize;
                        out.push((sum/4)as u8);
                    }}}
                    return Some((ow,oh,out));
                }
            }
            return Some((w,h,px));
        }
    }
    svg_rasterize_depth(doc,want_w,want_h,bg,current,0)
}
fn svg_find_id<'a>(doc:&'a[u8],id:&[u8])->Option<&'a[u8]>{
    // Find element with id="..." and return its outer XML (bounded).
    let mut p=0usize;
    while p<doc.len(){
        let rel=doc[p..].iter().position(|b|*b==b'<')?;p+=rel;
        let e=tag_end(&doc[p..])?;let raw=trim(&doc[p+1..p+e]);
        if raw.first()==Some(&b'/')||raw.first()==Some(&b'!')||raw.first()==Some(&b'?'){p+=e+1;continue;}
        let n=raw.iter().position(|b|b.is_ascii_whitespace()||*b==b'/').unwrap_or(raw.len());
        let tag=&raw[..n];let attrs=&raw[n..];
        if attr(attrs,b"id").is_some_and(|v|v==id){
            if raw.ends_with(b"/"){return Some(&doc[p..p+e+1]);}
            // Balance nested same-tag elements.
            let mut depth=1usize;let mut q=p+e+1;
            while q<doc.len(){
                let r=doc[q..].iter().position(|b|*b==b'<')?;q+=r;
                let ee=tag_end(&doc[q..])?;let rr=trim(&doc[q+1..q+ee]);
                let closing=rr.first()==Some(&b'/');
                let tt=if closing{trim(&rr[1..])}else{rr};
                let nn=tt.iter().position(|b|b.is_ascii_whitespace()||*b==b'/').unwrap_or(tt.len());
                if tt[..nn].eq_ignore_ascii_case(tag){
                    if closing{depth-=1;if depth==0{return Some(&doc[p..q+ee+1]);}}
                    else if !rr.ends_with(b"/"){depth+=1;}
                }
                q+=ee+1;
            }
            return None;
        }
        p+=e+1;
    }
    None
}
fn svg_rasterize_depth(doc:&[u8],want_w:usize,want_h:usize,bg:Color,current:Color,depth:usize)->Option<(usize,usize,alloc::vec::Vec<u8>)>{
    if depth>4{return None;}
    if doc.len()>512*1024{return None;}
    // Locate the root <svg> tag for viewBox / intrinsic size.
    let root=doc.windows(4).position(|w|w.eq_ignore_ascii_case(b"<svg"))?;
    let tag_end_at=root+tag_end(&doc[root..])?;
    let raw=trim(&doc[root+1..tag_end_at]);
    let n=raw.iter().position(|b|b.is_ascii_whitespace()||*b==b'/').unwrap_or(raw.len());
    let a=&raw[n..];
    let (mut min_x,mut min_y,mut vb_w,mut vb_h)=(0.0f32,0.0f32,0.0f32,0.0f32);
    if let Some(v)=attr(a,b"viewBox"){
        let mut nums=alloc::vec::Vec::new();
        if svg_numbers(v,&mut nums,4)&&nums.len()==4&&nums[2]>0.0&&nums[3]>0.0{
            min_x=nums[0];min_y=nums[1];vb_w=nums[2];vb_h=nums[3];
        }
    }
    let attr_w=attr(a,b"width").and_then(svg_len).filter(|v|*v>0.0);
    let attr_h=attr(a,b"height").and_then(svg_len).filter(|v|*v>0.0);
    if vb_w==0.0{
        vb_w=attr_w.unwrap_or(300.0);vb_h=attr_h.unwrap_or(150.0);
    }
    // Display size: explicit want, else intrinsic capped to the photo box.
    let (mut w,mut h)=if want_w>0{
        let w=want_w.min(PIX_W);
        let h=if want_h>0{want_h}else{(svg_round(w as f32*vb_h/vb_w)as usize).max(1)};
        (w,h.min(PIX_H))
    }else if want_h>0{
        let h=want_h.min(PIX_H);
        ((svg_round(h as f32*vb_w/vb_h)as usize).clamp(1,PIX_W),h)
    }else{
        let iw=attr_w.unwrap_or(vb_w);let ih=attr_h.unwrap_or(vb_h);
        let scale=(PIX_W as f32/iw).min(PIX_H as f32/ih).min(1.0);
        ((svg_round(iw*scale)as usize).clamp(1,PIX_W),(svg_round(ih*scale)as usize).clamp(1,PIX_H))
    };
    if w==0{w=1;}if h==0{h=1;}
    let scale=(w as f32/vb_w).min(h as f32/vb_h);
    if !(scale>0.0&&scale.is_finite()){return None;}
    let ox=(w as f32-vb_w*scale)/2.0-min_x*scale;
    let oy=(h as f32-vb_h*scale)/2.0-min_y*scale;
    let view=[scale,0.0,0.0,scale,ox,oy];
    let mut canvas=SvgCanvas{w,h,px:alloc::vec::Vec::new()};
    if canvas.px.try_reserve_exact(w*h*3).is_err(){return None;}
    for _ in 0..w*h{canvas.px.extend_from_slice(&bg);}
    let base=SvgCtx{fill:Some([0,0,0]),stroke:None,stroke_w:1.0,alpha:1.0,m:view,even_odd:false};
    let mut stack:alloc::vec::Vec<SvgCtx>=alloc::vec::Vec::new();
    let mut root_ctx=base;
    svg_apply_attrs(&mut root_ctx,a,current);
    root_ctx.m=svg_mul(view,svg_transform(attr(a,b"transform").unwrap_or(&[])).unwrap_or([1.0,0.0,0.0,1.0,0.0,0.0]));
    stack.push(root_ctx);
    let mut shapes=0usize;
    let mut budget=20000usize;
    let mut skip_depth=0usize;
    let mut p=tag_end_at+1;
    if raw.ends_with(b"/"){return None;}
    while p<doc.len()&&shapes<1024{
        let Some(rel)=doc[p..].iter().position(|b|*b==b'<')else{break;};
        p+=rel;
        if doc[p..].starts_with(b"<!--"){
            match doc[p+4..].windows(3).position(|v|v==b"-->"){Some(e)=>{p+=e+7;continue;}None=>break}
        }
        let Some(e)=tag_end(&doc[p..])else{break;};
        let raw=trim(&doc[p+1..p+e]);
        p+=e+1;
        let closing=raw.first()==Some(&b'/');
        let t=if closing{trim(&raw[1..])}else{raw};
        let n=t.iter().position(|b|b.is_ascii_whitespace()||*b==b'/').unwrap_or(t.len());
        let tag=&t[..n];
        let attrs=&t[n..];
        let self_closing=raw.ends_with(b"/");
        if tag.eq_ignore_ascii_case(b"svg")&&closing{break;}
        if skip_depth>0{
            if closing{skip_depth-=1;}else if !self_closing{skip_depth+=1;}
            continue;
        }
        if closing{
            if stack.len()>1{stack.pop();}
            continue;
        }
        let skip_tag=[b"defs".as_slice(),b"script",b"style",b"title",b"desc",b"image",b"foreignObject",b"clipPath",b"mask",b"pattern",b"linearGradient",b"radialGradient",b"filter",b"symbol",b"marker"].iter().any(|v|tag.eq_ignore_ascii_case(v));
        if skip_tag{
            if !self_closing{skip_depth=1;}
            continue;
        }
        let parent=*stack.last().unwrap_or(&base);
        let mut ctx=parent;
        svg_apply_attrs(&mut ctx,attrs,current);
        let is_container=tag.eq_ignore_ascii_case(b"g")||tag.eq_ignore_ascii_case(b"a")||tag.eq_ignore_ascii_case(b"svg");
        if is_container{
            if !self_closing&&stack.len()<32{stack.push(ctx);}
            continue;
        }
        if ctx.alpha<=0.01{continue;}
        if tag.eq_ignore_ascii_case(b"use"){
            // Same-document sprite reference: <use href="#id" x y width height>.
            // External references are never fetched.
            let href=attr(attrs,b"href").or_else(||attr(attrs,b"xlink:href"));
            if let Some(id)=href.and_then(|v|trim(v).strip_prefix(b"#")){
                if let Some(el)=svg_find_id(doc,id){
                    // Wrap referenced element; symbol viewBox wins, else
                    // inherit the outer viewBox coordinate space.
                    let mut sub=alloc::vec::Vec::new();
                    let el_trim=trim(el);
                    let is_symbol=el_trim.len()>7&&el_trim[1..7].eq_ignore_ascii_case(b"symbol");
                    let use_w=attr(attrs,b"width").and_then(svg_len).unwrap_or(0.0);
                    let use_h=attr(attrs,b"height").and_then(svg_len).unwrap_or(0.0);
                    let scale_x=(ctx.m[0]*ctx.m[0]+ctx.m[1]*ctx.m[1]);
                    let dev_scale=if scale_x>0.0{svg_sqrt(scale_x)}else{1.0};
                    let (tw,th)=if use_w>0.0&&use_h>0.0{
                        ((use_w*dev_scale)as usize,(use_h*dev_scale)as usize)
                    }else if use_w>0.0{((use_w*dev_scale)as usize,0)}
                    else if use_h>0.0{(0,(use_h*dev_scale)as usize)}
                    else{(w,h)};
                    if is_symbol{
                        // <symbol viewBox=..>..</symbol> -> <svg viewBox=..>..</svg>
                        sub.extend_from_slice(b"<svg");
                        sub.extend_from_slice(&el_trim[7..]);
                        if sub.len()>=8{let l=sub.len();sub[l-8..].copy_from_slice(b"</svg>  ");}
                    }else{
                        sub.extend_from_slice(alloc::format!("<svg viewBox='{} {} {} {}'>",min_x,min_y,vb_w,vb_h).as_bytes());
                        sub.extend_from_slice(el);
                        sub.extend_from_slice(b"</svg>");
                    }
                    if let Some((sw,sh,px))=svg_rasterize_depth(&sub,tw.min(PIX_W),th.min(PIX_H),bg,ctx.fill.unwrap_or(current),depth+1){
                        shapes+=1;
                        let ux=attr(attrs,b"x").and_then(svg_len).unwrap_or(0.0);
                        let uy=attr(attrs,b"y").and_then(svg_len).unwrap_or(0.0);
                        let (ox,oy)=(ctx.m[0]*ux+ctx.m[2]*uy+ctx.m[4],ctx.m[1]*ux+ctx.m[3]*uy+ctx.m[5]);
                        for j in 0..sh{for i in 0..sw{
                            let at=(j*sw+i)*3;let c=[px[at],px[at+1],px[at+2]];
                            if c==bg{continue;}
                            let (dx,dy)=(svg_round(ox+i as f32)as i32,svg_round(oy+j as f32)as i32);
                            if dx>=0&&dy>=0{canvas.blend(dx as usize,dy as usize,c,ctx.alpha);}
                        }}
                    }
                }
            }
            if !self_closing&&stack.len()<32{stack.push(ctx);}
            continue;
        }
        if tag.eq_ignore_ascii_case(b"text"){
            // Bounded <text>: single run, x/y, font-size, fill, anchor.
            // Content is the raw text up to </text> (tspan flattened).
            let close=doc[p..].windows(7).position(|v|v.eq_ignore_ascii_case(b"</text"));
            if let Some(close)=close{
                let inner=&doc[p..p+close];
                let mut text=alloc::vec::Vec::new();let mut q=0usize;
                while q<inner.len(){
                    if inner[q]==b'<'{match tag_end(&inner[q..]){Some(e)=>q+=e+1,None=>break}}
                    else if inner[q]==b'&'{while q<inner.len()&&inner[q]!=b';'{q+=1;}q+=1;text.push(b' ');}
                    else{text.push(inner[q]);q+=1;}
                    if text.len()>=64{break;}
                }
                let text=trim(&text).to_vec();
                if !text.is_empty(){
                    shapes+=1;
                    let fs=attr(attrs,b"font-size").and_then(svg_len)
                        .or_else(||attr(attrs,b"style").and_then(|st|svg_style_value(st,b"font-size")).and_then(|v|svg_len(&v)))
                        .unwrap_or(16.0);
                    let dev_scale=svg_sqrt(ctx.m[0]*ctx.m[0]+ctx.m[1]*ctx.m[1]).max(0.01);
                    let px=((fs*dev_scale)as u32).clamp(6,64);
                    let bold=attr(attrs,b"font-weight").is_some_and(|v|trim(v)==b"bold"||trim(v)==b"700"||trim(v)==b"600");
                    let tx=attr(attrs,b"x").and_then(svg_len).unwrap_or(0.0);
                    let ty=attr(attrs,b"y").and_then(svg_len).unwrap_or(0.0);
                    let (mut ox,oy)=(ctx.m[0]*tx+ctx.m[2]*ty+ctx.m[4],ctx.m[1]*tx+ctx.m[3]*ty+ctx.m[5]);
                    let tw=crate::web_text::measure(&text,px,bold) as f32;
                    let anchor=attr(attrs,b"text-anchor").unwrap_or(b"start");
                    if anchor.eq_ignore_ascii_case(b"middle"){ox-=tw/2.0;}
                    else if anchor.eq_ignore_ascii_case(b"end"){ox-=tw;}
                    let fill=ctx.fill.unwrap_or([0,0,0]);
                    let mut cx=ox;
                    for &b in &text{
                        let Some((adv,gw,gh,left,top,mask))=crate::web_text::glyph_mask(px,bold,b)else{continue;};
                        for j in 0..gh{for i in 0..gw{
                            let a=mask[j*gw+i] as f32/255.0*ctx.alpha;
                            if a<=0.01{continue;}
                            let dx=svg_round(cx+left as f32+i as f32)as i32;
                            let dy=svg_round(oy-px as f32+top as f32+j as f32)as i32;
                            if dx>=0&&dy>=0{canvas.blend(dx as usize,dy as usize,fill,a);}
                        }}
                        cx+=adv as f32;
                    }
                }
                // Skip to after </text>; context stack unchanged.
                p=p+close;
                if let Some(e)=tag_end(&doc[p..]){p+=e+1;}
            }
            continue;
        }
        let xf=|ctx:&SvgCtx,x:f32,y:f32|(ctx.m[0]*x+ctx.m[2]*y+ctx.m[4],ctx.m[1]*x+ctx.m[3]*y+ctx.m[5]);
        let num=|key:&[u8]|attr(attrs,key).and_then(svg_len).unwrap_or(0.0);
        let mut polys:alloc::vec::Vec<(alloc::vec::Vec<(f32,f32)>,bool)>=alloc::vec::Vec::new();
        if tag.eq_ignore_ascii_case(b"rect"){
            let (x,y,rw,rh)=(num(b"x"),num(b"y"),num(b"width"),num(b"height"));
            if rw>0.0&&rh>0.0{
                polys.push((alloc::vec![xf(&ctx,x,y),xf(&ctx,x+rw,y),xf(&ctx,x+rw,y+rh),xf(&ctx,x,y+rh)],true));
            }
        }else if tag.eq_ignore_ascii_case(b"circle")||tag.eq_ignore_ascii_case(b"ellipse"){
            let (cx,cy)=(num(b"cx"),num(b"cy"));
            let (rx,ry)=if tag.eq_ignore_ascii_case(b"circle"){(num(b"r"),num(b"r"))}else{(num(b"rx"),num(b"ry"))};
            if rx>0.0&&ry>0.0{
                let mut pts=alloc::vec::Vec::new();
                // 24-gon via unit circle table steps of 15 degrees.
                const COS:[f32;25]=[1.0,0.966,0.866,0.707,0.5,0.259,0.0,-0.259,-0.5,-0.707,-0.866,-0.966,-1.0,-0.966,-0.866,-0.707,-0.5,-0.259,0.0,0.259,0.5,0.707,0.866,0.966,1.0];
                const SIN:[f32;25]=[0.0,0.259,0.5,0.707,0.866,0.966,1.0,0.966,0.866,0.707,0.5,0.259,0.0,-0.259,-0.5,-0.707,-0.866,-0.966,-1.0,-0.966,-0.866,-0.707,-0.5,-0.259,0.0];
                for i in 0..24{pts.push(xf(&ctx,cx+rx*COS[i],cy+ry*SIN[i]));}
                polys.push((pts,true));
            }
        }else if tag.eq_ignore_ascii_case(b"line"){
            polys.push((alloc::vec![xf(&ctx,num(b"x1"),num(b"y1")),xf(&ctx,num(b"x2"),num(b"y2"))],false));
        }else if tag.eq_ignore_ascii_case(b"polyline")||tag.eq_ignore_ascii_case(b"polygon"){
            if let Some(v)=attr(attrs,b"points"){
                let mut nums=alloc::vec::Vec::new();
                if svg_numbers(v,&mut nums,4096){
                    let mut pts=alloc::vec::Vec::new();
                    let mut i=0;
                    while i+1<nums.len()&&budget>0{budget-=1;pts.push(xf(&ctx,nums[i],nums[i+1]));i+=2;}
                    if pts.len()>=2{polys.push((pts,tag.eq_ignore_ascii_case(b"polygon")));}
                }
            }
        }else if tag.eq_ignore_ascii_case(b"path"){
            if let Some(d)=attr(attrs,b"d"){
                polys=svg_path(d,ctx.m,&mut budget);
            }
        }else{
            continue;
        }
        if polys.is_empty(){continue;}
        shapes+=1;
        let stroke_scale=ctx.m[0].abs().max(ctx.m[1].abs());
        let stroke_px=(ctx.stroke_w*stroke_scale).max(1.0);
        if let Some(fill)=ctx.fill{canvas.fill_polygons(&polys,fill,ctx.alpha,ctx.even_odd);}
        for (pts,closed) in &polys{
            if let Some(stroke)=ctx.stroke{
                canvas.stroke_polyline(pts,*closed,stroke,ctx.alpha,stroke_px);
            }
        }
        if !self_closing&&stack.len()<32{
            // Shape elements with children (rare) keep context balanced.
            stack.push(ctx);
        }
    }
    if shapes==0{None}else{Some((w,h,canvas.px))}
}
fn svg_title(doc:&[u8])->Option<&[u8]>{
    let at=doc.windows(6).position(|w|w.eq_ignore_ascii_case(b"<title"))?;
    let open=at+tag_end(&doc[at..])?+1;
    let close=doc[open..].windows(7).position(|w|w.eq_ignore_ascii_case(b"</title"))?;
    let text=trim(&doc[open..open+close]);
    if text.is_empty(){None}else{Some(text)}
}
pub struct Bitmap<'a>{bytes:&'a[u8],offset:usize,stride:usize,pub w:usize,pub h:usize,bottom:bool}
fn u32at(b:&[u8],n:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(n..n+4)?.try_into().ok()?))}
impl<'a> Bitmap<'a>{pub fn parse(b:&'a[u8])->Option<Self>{if b.get(..2)?!=b"BM"||u32at(b,14)?<40||b.get(26..30)?!=[1,0,24,0]||u32at(b,30)?!=0{return None;}let w=u32at(b,18)?as i32;let h=u32at(b,22)?as i32;if !(1..=2048).contains(&w)||h==0||h==i32::MIN||h.abs()>2048{return None;}let(w,hgt)=(w as usize,h.unsigned_abs()as usize);let stride=(w*3+3)&!3;let offset=u32at(b,10)?as usize;if offset<54||offset.checked_add(stride*hgt)?>b.len(){return None;}Some(Self{bytes:b,offset,stride,w,h:hgt,bottom:h>0})}
    pub fn draw(&self,c:&Canvas,x:usize,y:usize,maxw:usize,maxh:usize){if maxw==0||maxh==0{return;}let w=self.w.min(maxw).min(maxh*self.w/self.h);if w==0{return;}let h=(w*self.h/self.w).max(1);for j in 0..h{let sy=j*self.h/h;let sy=if self.bottom{self.h-1-sy}else{sy};for i in 0..w{let at=self.offset+sy*self.stride+(i*self.w/w)*3;c.pixel(x+i,y+j,[self.bytes[at+2],self.bytes[at+1],self.bytes[at]]);}}}
}
// Exercise the actual parsed native page model with a fixed trusted script.
// The snapshot is intentionally flat and the mapping is fixture-only; no
// arbitrary website scripts are passed into the kernel-resident VM.
pub const HI5SCRIPT_DEMO_HTML:&[u8]=b"<html><body><p id='status'>Before</p><button id='go'>Go</button></body></html>";
pub struct Hi5ScriptDemo{
    realm:crate::hi5script::TrustedSession,
    map:[usize;2],
}
impl Page{
    // The only script accepted here is a compiled-in trusted fixture.
    pub fn start_hi5script_demo(&mut self)->Result<Hi5ScriptDemo,crate::hi5script::Error>{
        use crate::hi5script::{Dom,Error,TrustedSession};
        self.parse(HI5SCRIPT_DEMO_HTML);
        if self.count!=2{return Err(Error::Bytecode);}
        let mut dom=Dom::new()?;
        let mut map=[0usize;2];
        for (i,b) in self.blocks[..self.count].iter().enumerate(){
            let id=core::str::from_utf8(&b.id[..b.id_len]).map_err(|_|Error::Unsupported)?;
            let text=core::str::from_utf8(&b.buf[..b.len]).map_err(|_|Error::Unsupported)?;
            if id!=["status","go"][i]{return Err(Error::Bytecode);}
            map[i]=dom.seed(if i==0{"p"}else{"button"},id,text)?;
        }
        let realm=TrustedSession::start("let s=document.getElementById('status'); let b=document.getElementById('go'); let count=0; Promise.resolve('Ready - 0 clicks').then(v=>{s.textContent=v;}); b.addEventListener('click',()=>{count=count+1; if(count===1){s.textContent='1 click';}else{if(count===2){s.textContent='2 clicks';}else{if(count===3){s.textContent='3 clicks';}else{s.textContent='4 or more clicks';}}}}); let n=document.createElement('p'); n.textContent='Hi5Script added once'; document.body.appendChild(n);",5000,dom)?;
        let demo=Hi5ScriptDemo{realm,map};
        self.project_hi5script_demo(&demo)?;
        Ok(demo)
    }
    pub fn click_hi5script_demo(&mut self,demo:&mut Hi5ScriptDemo)->Result<(),crate::hi5script::Error>{
        demo.realm.click(demo.map[1],5000)?;
        self.project_hi5script_demo(demo)
    }
    fn project_hi5script_demo(&mut self,demo:&Hi5ScriptDemo)->Result<(),crate::hi5script::Error>{
        let dom=demo.realm.dom().ok_or(crate::hi5script::Error::Bytecode)?;
        self.project_demo_snapshot(dom)
    }
    // Validate the entire reply before changing any renderer block. This
    // deliberately accepts only the known local demo's flat inert structure.
    fn project_demo_snapshot(&mut self,dom:&crate::hi5script::Dom)->Result<(),crate::hi5script::Error>{
        use crate::hi5script::Error;
        if dom.order().len()!=3||!(2..=3).contains(&self.count){return Err(Error::Bytecode);}
        for (i,&node) in dom.order().iter().enumerate(){
            if dom.tag(node)!=Some(["P","BUTTON","P"][i]){return Err(Error::Bytecode);}
            if i<2{
                if !dom.id(node).is_some_and(|v|v.iter().copied().eq(["status","go"][i].encode_utf16())){return Err(Error::Bytecode);}
            }else if dom.id(node).is_some(){return Err(Error::Bytecode);}
        }
        for (i,b) in self.blocks[..2].iter().enumerate(){
            if &b.id[..b.id_len]!=[&b"status"[..],&b"go"[..]][i]{return Err(Error::Bytecode);}
        }
        // Stage validated plain text before touching the native renderer.
        let mut staged=[([0u8;TEXT],0usize);3];
        for (i,&node) in dom.order().iter().enumerate(){
            let text=alloc::string::String::from_utf16(dom.text(node).ok_or(Error::Bytecode)?).map_err(|_|Error::Unsupported)?;
            if text.len()>TEXT||text.is_empty(){return Err(Error::Limit);}
            staged[i].1=js_text(text.as_bytes(),&mut staged[i].0);
            if staged[i].1==0{return Err(Error::Bytecode);}
        }
        for (i,(buf,len)) in staged[..2].iter().enumerate(){self.blocks[i].buf=*buf;self.blocks[i].len=*len;}
        if self.count==2{let mut block=EMPTY;block.buf=staged[2].0;block.len=staged[2].1;self.push(&mut block);}
        else{self.blocks[2].buf=staged[2].0;self.blocks[2].len=staged[2].1;}
        Ok(())
    }
}
// Browser-owned capability for one native worker. No interpreter or VM
// pointer is kept in the renderer. The UI must cancel on navigation/close.
// Requests are asynchronous; poll never runs or waits for the scheduler.
pub struct IsolatedDemo{
    pid:Option<u32>,
    pending:Option<(u32,u64)>,
    ready:Option<crate::hi5script::Dom>,
    next:u32,
}
impl IsolatedDemo{
    pub fn pending(&self)->bool{self.pending.is_some()||self.ready.is_some()}
    pub fn alive(&self,rt:&crate::runtime::Runtime)->bool{
        self.pid.is_some_and(|pid|rt.info().iter().any(|v|v.pid==pid&&matches!(v.state,crate::runtime::State::Ready|crate::runtime::State::Sleeping)))
    }
    pub fn cancel(&mut self,rt:&mut crate::runtime::Runtime){
        if let Some(pid)=self.pid.take(){rt.terminate(pid);}
        self.pending=None;self.ready=None;
    }
    fn request(op:u8,id:u32,payload:&[u8])->Result<alloc::vec::Vec<u8>,crate::hi5script::Error>{
        let mut req=alloc::vec::Vec::new();req.try_reserve_exact(20+payload.len()).map_err(|_|crate::hi5script::Error::Limit)?;
        req.extend_from_slice(b"H5JS");req.extend_from_slice(&[1,op,0,0]);
        req.extend_from_slice(&id.to_le_bytes());req.extend_from_slice(&5000u32.to_le_bytes());
        req.extend_from_slice(&0u32.to_le_bytes());req.extend_from_slice(payload);Ok(req)
    }
    pub fn click(&mut self,rt:&mut crate::runtime::Runtime)->Result<(),crate::hi5script::Error>{
        use crate::hi5script::Error;
        if self.pending(){return Err(Error::Unsupported);}
        let pid=self.pid.ok_or(Error::Unsupported)?;
        let id=self.next;let next=id.checked_add(1).ok_or(Error::Limit)?;
        let req=Self::request(6,id,&2u16.to_le_bytes())?;
        if !rt.worker_send(pid,&req){self.cancel(rt);return Err(Error::Unsupported);}
        self.next=next;self.pending=Some((id,crate::platform::ticks().saturating_add(500)));Ok(())
    }
    // Collect on every scheduler tick, even if this tab is not displayed.
    // The decoded snapshot remains owned by its session until that tab is restored.
    pub fn collect(&mut self,rt:&mut crate::runtime::Runtime)->Result<(),crate::hi5script::Error>{
        use crate::hi5script::Error;
        if !self.alive(rt){self.cancel(rt);return Err(Error::Unsupported);}
        let Some((id,deadline))=self.pending else{return Ok(());};
        let result=if crate::platform::ticks()>=deadline{Err(Error::Cancelled)}else if let Some(reply)=self.pid.and_then(|pid|rt.worker_take(pid)){Self::decode_reply(&reply,id).map(Some)}else{Ok(None)};
        match result{Ok(Some(dom))=>{self.pending=None;self.ready=Some(dom);Ok(())},Ok(None)=>Ok(()),Err(e)=>{self.cancel(rt);Err(e)}}
    }
    fn decode_reply(reply:&[u8],id:u32)->Result<crate::hi5script::Dom,crate::hi5script::Error>{
        use crate::hi5script::Error;
        if reply.len()<16||reply.len()>16+crate::hi5script::WORKER_DOM_CAP||&reply[..4]!=b"H5JR"||
            reply[4]!=1||reply[6..8]!=[0,0]||
            u32::from_le_bytes(reply[8..12].try_into().map_err(|_|Error::Bytecode)?)!=id||
            u32::from_le_bytes(reply[12..16].try_into().map_err(|_|Error::Bytecode)?)as usize!=reply.len()-16{return Err(Error::Bytecode);}
        match reply[5]{
            7=>crate::hi5script::decode_worker_dom(&reply[16..]),
            4 if reply.len()==16=>Err(Error::Fuel),
            5 if reply.len()==16=>Err(Error::Cancelled),
            3 if reply.len()==16=>Err(Error::Unsupported),
            _=>Err(Error::Bytecode),
        }
    }
}
impl Page{
    pub fn start_isolated_demo(&mut self,rt:&mut crate::runtime::Runtime)->Result<IsolatedDemo,crate::hi5script::Error>{
        use crate::hi5script::{Dom,Error,WORKER_DOM_CAP,encode_worker_dom};
        self.parse(HI5SCRIPT_DEMO_HTML);
        if self.count!=2{return Err(Error::Bytecode);}
        let mut dom=Dom::new()?;
        for (i,b) in self.blocks[..2].iter().enumerate(){
            let id=core::str::from_utf8(&b.id[..b.id_len]).map_err(|_|Error::Unsupported)?;
            let text=core::str::from_utf8(&b.buf[..b.len]).map_err(|_|Error::Unsupported)?;
            if id!=["status","go"][i]{return Err(Error::Bytecode);}
            dom.seed(if i==0{"p"}else{"button"},id,text)?;
        }
        let mut bytes=alloc::vec::Vec::new();bytes.try_reserve_exact(WORKER_DOM_CAP).map_err(|_|Error::Limit)?;bytes.resize(WORKER_DOM_CAP,0);
        let n=encode_worker_dom(&dom,&mut bytes)?;
        let req=IsolatedDemo::request(5,1,&bytes[..n])?;
        let pid=rt.spawn(crate::runtime::Program::BrowserWorker,0,&[]).ok_or(Error::Limit)?;
        if !rt.worker_send(pid,&req){rt.terminate(pid);return Err(Error::Unsupported);}
        Ok(IsolatedDemo{pid:Some(pid),pending:Some((1,crate::platform::ticks().saturating_add(500))),ready:None,next:2})
    }
    // Evidence is derived from the actual projected document, not a separate counter.
    pub fn isolated_demo_count(&self)->Option<u64>{
        if self.count!=3||&self.blocks[2].buf[..self.blocks[2].len]!=b"Hi5Script added once"{return None;}
        match &self.blocks[0].buf[..self.blocks[0].len]{b"Ready - 0 clicks"=>Some(0),b"1 click"=>Some(1),b"2 clicks"=>Some(2),b"3 clicks"=>Some(3),b"4 or more clicks"=>Some(4),_=>None}
    }
    pub fn poll_isolated_demo(&mut self,rt:&mut crate::runtime::Runtime,session:&mut IsolatedDemo)->Result<bool,crate::hi5script::Error>{
        session.collect(rt)?;
        let Some(dom)=session.ready.take()else{return Ok(false);};
        match self.project_demo_snapshot(&dom){Ok(())=>Ok(true),Err(e)=>{session.cancel(rt);Err(e)}}
    }
}
fn isolated_page_fixture(p:&mut Page)->bool{
    fn wait(p:&mut Page,rt:&mut crate::runtime::Runtime,session:&mut IsolatedDemo)->Result<(),crate::hi5script::Error>{
        for _ in 0..600{
            if p.poll_isolated_demo(rt,session)?{return Ok(());}
            if !rt.run_one(){crate::platform::wait_tick();}
        }
        session.cancel(rt);Err(crate::hi5script::Error::Cancelled)
    }
    fn test(p:&mut Page)->Result<bool,crate::hi5script::Error>{
        let mut rt=crate::runtime::Runtime::new();
        let mut session=p.start_isolated_demo(&mut rt)?;
        if p.count!=2||&p.blocks[0].buf[..p.blocks[0].len]!=b"Before"||!session.pending(){return Ok(false);}
        for (i,want) in ["Ready - 0 clicks","1 click","2 clicks","3 clicks","4 or more clicks"].iter().enumerate(){
            if i>0{session.click(&mut rt)?;}
            wait(p,&mut rt,&mut session)?;
            let Some((id,n))=p.first_button()else{return Ok(false);};
            if &id[..n]!=b"go"||p.count!=3||&p.blocks[0].buf[..p.blocks[0].len]!=want.as_bytes()||&p.blocks[2].buf[..p.blocks[2].len]!=b"Hi5Script added once"||session.pending(){return Ok(false);}
        }
        // Reply validation is independent of worker success: a wrong ID,
        // invalid length or unexpected DOM identity cannot alter the page.
        let mut reply=alloc::vec::Vec::new();reply.extend_from_slice(b"H5JR");reply.extend_from_slice(&[1,7,0,0]);reply.extend_from_slice(&99u32.to_le_bytes());reply.extend_from_slice(&4u32.to_le_bytes());reply.extend_from_slice(&[0,0,0,0]);
        if IsolatedDemo::decode_reply(&reply,1).is_ok(){return Ok(false);}
        let empty=IsolatedDemo::decode_reply(&reply,99)?;
        if p.project_demo_snapshot(&empty).is_ok()||&p.blocks[0].buf[..p.blocks[0].len]!=b"4 or more clicks"{return Ok(false);}
        session.cancel(&mut rt);
        if !rt.info().is_empty(){return Ok(false);}
        let mut fresh=p.start_isolated_demo(&mut rt)?;
        wait(p,&mut rt,&mut fresh)?;
        if &p.blocks[0].buf[..p.blocks[0].len]!=b"Ready - 0 clicks"{return Ok(false);}
        fresh.click(&mut rt)?;
        fresh.cancel(&mut rt);
        Ok(rt.info().is_empty()&&p.count==3&&p.rows(600)>=2)
    }
    let ok=test(p).unwrap_or(false);
    crate::serial::line(if ok{"H5K: HI5SCRIPT_ISOLATED_RENDERER_OK"}else{"H5K: HI5SCRIPT_ISOLATED_RENDERER_FAILED"});
    ok
}
fn hi5script_page_fixture(p:&mut Page)->bool{
    fn test(p:&mut Page)->Result<bool,crate::hi5script::Error>{
        let mut session=p.start_hi5script_demo()?;
        for (i,want) in ["Ready - 0 clicks","1 click","2 clicks","3 clicks","4 or more clicks"].iter().enumerate(){
            if i>0{p.click_hi5script_demo(&mut session)?;}
            let Some((id,n))=p.first_button()else{return Ok(false);};
            if &id[..n]!=b"go"||p.count!=3||&p.blocks[0].buf[..p.blocks[0].len]!=want.as_bytes()||&p.blocks[2].buf[..p.blocks[2].len]!=b"Hi5Script added once"{return Ok(false);}
        }
        // A new document gets a new session; the original realm is independent.
        let mut fresh=p.start_hi5script_demo()?;
        if &p.blocks[0].buf[..p.blocks[0].len]!=b"Ready - 0 clicks"{return Ok(false);}
        p.click_hi5script_demo(&mut fresh)?;
        if &p.blocks[0].buf[..p.blocks[0].len]!=b"1 click"{return Ok(false);}
        p.project_hi5script_demo(&session)?;
        Ok(p.count==3&&&p.blocks[0].buf[..p.blocks[0].len]==b"4 or more clicks"&&p.rows(600)>=2)
    }
    test(p).unwrap_or(false)
}
pub fn self_test()->bool{
    if !crate::web_components::self_test(){return false;}
    if !crate::web_text::self_test(){return false;}
    crate::serial::line("H5K: HYBRID_BROWSER_CPP_TEXT_OK");
    let p=unsafe{&mut *core::ptr::addr_of_mut!(PAGE)};
    p.parse_at(b"<img src='/a.gif' alt='GIF'><img src='/b.bmp' alt='BMP'>",b"https://example.test/",&[]);
    let more_images=p.image_count==2&&p.load_image(0,include_bytes!("../target/hi5-image/fixture.gif"))&&p.load_image(1,include_bytes!("../target/hi5-image/fixture.bmp"))&&p.blocks[..p.count].iter().filter_map(Page::photo).filter(|v|v.w==16&&v.h==12&&v.bytes[..3]==[201,47,93]).count()==2;
    p.clear();if !more_images{return false;}crate::serial::line("H5K: HYBRID_BROWSER_GIF_BMP_OK");
    let s=b"<html><head><title>Hi5 test</title></head><body><h1 style='color:#112233'>Headline</h1><p id='demo'>Before</p><img alt='photo'><script>document.getElementById('demo').textContent = 'After';</script></body></html>";
    p.parse(s);let ok=p.count==3&&p.title()=="Hi5 test"&&p.styled==1&&p.images==1&&p.scripts==1&&p.blocks[0].kind==1&&p.literal_update(s)==1&&&p.blocks[1].buf[..p.blocks[1].len]==b"After"&&p.literal_update(b"<script>document.getElementById('demo').textContent = 'no';alert(1)</script>")==0;
    p.parse_at(b"<h1 class='headline'>A</h1><p><a href='/news'>News</a></p>",b"https://example.test/",b".headline { color: #123456; }");let css_ok=p.styled==1&&p.blocks[0].color==Some([18,52,86])&&p.blocks[1].link!=0&&p.hit(400,0,200,0,72).is_some_and(|l|&l.url[..l.len]==b"https://example.test/news");p.parse_at(b"<center><div style='color:#123456'><span>Nested</span></div><form action='/search'><input name='q'><input type='submit' value='Go'></form></center>",b"https://example.test/",&[]);let form_ok=p.dom_nodes>=7&&p.blocks[0].align==1&&p.blocks[0].color==Some([18,52,86])&&p.form.ready&&p.blocks[..p.count].iter().any(|v|v.kind==3)&&p.blocks[..p.count].iter().any(|v|v.kind==4);p.parse_at(b"<head><title>Search</title></head><body><style>div{display:none}.result{display:block}.result a.link{color:#123456} @media print {a{display:none}}</style><div class='result'><a class='link' href='/article?a=1&amp;b=2' aria-hidden='true'>Real result</a></div><div>Hidden</div></body>",b"https://example.test/",&[]);let result_ok=p.count==1&&p.blocks[0].color==Some([18,52,86])&&&p.blocks[0].buf[..p.blocks[0].len]==b"Real result"&&p.hit(400,0,200,0,10).is_some_and(|l|&l.url[..l.len]==b"https://example.test/article?a=1&b=2");
    p.parse(b"<html><head><title>Google Search</title></head><body><noscript><style>div{display:none}</style><div style='display:block'>Enable JavaScript <a href='/httpservice/retry/enablejs'>here</a></div></noscript><script>void(0)</script></body></html>");let interstitial_ok=p.requires_js&&p.count==2&&p.diag_hidden_dropped>=1;
    p.parse(b"<html><body><div hidden>Not visible</div><script>void(0)</script></body></html>");let empty_ok=p.empty_document&&p.count==2;
    p.parse_at(b"<div style='display:grid;grid-template-columns:1fr 1fr;gap:8px'><a href='/one'>One</a><a href='/two'>Two</a></div>",b"https://example.test/",&[]);let layout_ok=p.count==2&&p.rows(400)==1&&p.hit_xy(400,0,200,0,10,5).is_some_and(|l|&l.url[..l.len]==b"https://example.test/one")&&p.hit_xy(400,0,200,0,300,5).is_some_and(|l|&l.url[..l.len]==b"https://example.test/two");
    p.parse(b"<p id='demo'>Before</p>");let script_ok=p.literal_update(b"<script>document.getElementById('demo').textContent = 'Hi5' + 'Browser';</script>")==1&&&p.blocks[0].buf[..p.blocks[0].len]==b"Hi5Browser"&&p.literal_update(b"<script>document.getElementById('demo').textContent = 'a' + evil();</script>")==0;
    p.parse_at_width(b"<p>Hello <a href='/next'>world</a> again</p><style>@media (max-width: 500px){p{color:#123456}}</style>",b"https://example.test/",&[],400);let responsive_ok=p.count==3&&p.rows(400)==1&&p.blocks[0].color==Some([18,52,86]);
    p.parse_at_width(b"<p>Hello</p><style>@media (max-width: 500px){p{color:#123456}}</style>",b"https://example.test/",&[],900);let wide_ok=p.blocks[0].color.is_none();
    p.parse_at(b"<ul style='list-style:none'><li>News</li></ul><p style='width:50%;margin:auto'>Centered</p>",b"https://example.test/",&[]);let box_ok=p.count==2&&&p.blocks[0].buf[..p.blocks[0].len]==b"News"&&{let(mut i,mut off)=(1,0);p.next_row(400,&mut i,&mut off).is_some_and(|r|r.cells[0].x==100&&r.cells[0].w==200)};
    p.parse_at(b"<div class='nav'><a href='/yes'>Direct</a><span><a href='/no'>Nested</a></span></div><style>.nav>a{color:#123456}</style>",b"https://example.test/",&[]);let child_ok=p.count==2&&p.blocks[0].color==Some([18,52,86])&&p.blocks[1].color.is_none();
    p.parse_at(b"<div style='display:grid;grid-template-columns:repeat(2, 1fr)'><article><h3>First</h3><a href='/one'>One</a></article><article><h3>Second</h3><a href='/two'>Two</a></article></div>",b"https://example.test/",&[]);let grid_ok=p.count==4&&p.rows(600)==1&&p.hit_xy(600,0,200,0,10,45).is_some_and(|l|&l.url[..l.len]==b"https://example.test/one")&&p.hit_xy(600,0,200,0,350,45).is_some_and(|l|&l.url[..l.len]==b"https://example.test/two");
    p.parse(b"<p>It&#x27;s &#39;fine&#39; &amp; &#x2014; OK</p>");let entity_ok=p.count==1&&&p.blocks[0].buf[..p.blocks[0].len]==b"It\'s \'fine\' & - OK";
    let rgb_ok=rgb(b"rgb(18, 52, 86)")==Some([18,52,86])&&rgb(b"rgb(100% 0% 0%)")==Some([255,0,0])&&background(b"linear-gradient(120deg, #112233, #445566)")==Some([17,34,51])&&rgb(b"rgba(1,2,3,0.5)").is_none();
    p.parse_at(b"<div style='display:grid;grid-template-columns:120px 1fr 2fr;gap:10px'><a href='/a'>A</a><a href='/b'>B</a><a href='/c'>C</a><a href='/d'>D</a></div>",b"https://example.test/",&[]);
    let mixed_grid_ok={let(mut i,mut off)=(0,0);let first=p.next_row(500,&mut i,&mut off);let last=p.next_row(500,&mut i,&mut off);first.is_some_and(|r|r.len==3&&r.cells[0].w==120&&r.cells[1].x==130&&r.cells[1].w==120&&r.cells[2].x==260&&r.cells[2].w==240)&&last.is_some_and(|r|r.len==1&&r.cells[0].w==120)&&p.hit_xy(500,0,200,0,300,5).is_some_and(|l|&l.url[..l.len]==b"https://example.test/c")};
    p.parse_at_width(b"<style>@media screen and (min-width: 400px) and (max-width: 800px), (width: 1000px){p{color:#123456}}</style><p>Range</p>",b"https://example.test/",&[],600);
    let media_ok=p.blocks[0].color==Some([18,52,86])&&!media_applies(b"screen and (min-width:400px) and (max-width:800px)",900)&&media_applies(b"print, (width:1000px)",1000)&&!media_applies(b"(prefers-color-scheme:dark)",600);
    let tracks_ok=grid_tracks(b"repeat(3, 2fr)")==Some((3,[2,2,2,0]))&&grid_tracks(b"1fr garbage").is_none()&&track_widths(200,10,2,[FIXED_TRACK|180,1,0,0]).is_none();
    p.parse_at(b"<p id='test' class='item' style='color:#111111;padding:0;margin:0;background:transparent'>Cascade</p><style>#test{color:#222222;padding:20px;margin:auto;background:#112233}.item{color:#123456 ! important}</style>",b"https://example.test/",&[]);
    let cascade_ok=p.count==1&&p.blocks[0].color==Some([18,52,86])&&p.blocks[0].bg.is_none()&&p.blocks[0].padding==0&&p.blocks[0].margin==0&&!p.blocks[0].auto_margin;
    p.parse(b"<p id='test' style='color:#334455 !IMPORTANT'>Inline</p><style>#test{color:#123456!important}</style>");
    let inline_ok=p.blocks[0].color==Some([51,68,85]);
    p.parse(b"<div style='flex-direction:column;display:flex'><p>A</p><p>B</p></div><div style='display:flex;flex-direction:row'><p>C</p><p>D</p></div>");
    let flex_ok=p.count==4&&p.rows(600)==3&&p.blocks[0].group==0&&p.blocks[2].group!=0;
    p.parse_at_width(b"<html><body><p data-mode='news card'>News</p><p data-mode='other'>Other</p></body></html>",b"https://example.test/",b"@charset \"UTF-8\"; :root {color:#112233} @media(min-width:30em){p[data-mode='news card']{color:#123456;padding:0.5rem}}",600);
    let modern_ok=p.count==2&&p.blocks[0].color==Some([18,52,86])&&p.blocks[0].padding==8&&p.blocks[1].color==Some([17,34,51])&&length(b"1.5rem")==Some(24)&&selector_spec(b"a:hover").is_some();
    p.parse_at(b"<div><a class='nav' href='/one'>One</a><a class='nav' href='/two'>Two</a><p data-label='a,b'>Three</p></div>",b"https://example.test/",b"/* before */ .nav {display:inline; background-image:url('a;b'); /* color */ color:#123456} p[data-label='a,b']{color:#223344;padding:2px 8px}");
    let lexical_ok=p.count==3&&p.blocks[0].color==Some([18,52,86])&&p.blocks[1].color==Some([18,52,86])&&p.blocks[2].color==Some([34,51,68])&&p.blocks[2].padding==8&&p.rows(600)==2;
    let images_ok=if image_cap()>BASE_IMAGES{
        const PNG:&[u8]=&[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,2,0,0,0,2,8,2,0,0,0,253,212,154,115,0,0,0,22,73,68,65,84,120,156,99,20,50,9,99,96,96,96,98,96,96,96,96,96,0,0,7,54,0,160,178,172,219,124,0,0,0,0,73,69,78,68,174,66,96,130];
        let mut html=alloc::vec::Vec::new();for i in 0..IMAGE_LIMIT+1{html.extend_from_slice(alloc::format!("<img src='/p{}.png' alt='Photo'>",i).as_bytes());}
        p.parse_at(&html,b"https://example.test/",&[]);let cap=image_cap();
        let decoded=p.image_count==cap&&(0..cap).all(|i|p.load_image(i,PNG))&&p.loaded_images==cap;
        let last=p.blocks[..p.count].iter().find(|b|b.image as usize==cap).copied();
        let pixel=|b:&Block|Page::photo(b).is_some_and(|v|v.w==2&&v.h==2&&v.bytes[..3]==[18,52,86]);
        let before=last.as_ref().is_some_and(pixel);
        p.cache_save(3);p.clear();let cleared=last.as_ref().is_some_and(|b|Page::photo(b).is_none());Page::cache_move(3,2);let restored=!p.cache_load(3)&&p.cache_load(2)&&p.loaded_images==cap&&last.as_ref().is_some_and(pixel);p.clear();Page::cache_discard(2);Page::cache_discard(3);
        let ok=decoded&&before&&cleared&&restored;if ok{crate::serial::metric("H5K: WEB_CORE_HIGH_IMAGE_TEST_COUNT=",cap as u64);}ok
    }else{true};
    let imports=stylesheet_imports(b"@charset \"UTF-8\"; @import 'a.css'; @import url('/b.css') screen; @import 'print.css' print; p{color:red}",b"https://example.test/css/site.css",800);
    p.parse_at_width(b"<link rel='stylesheet extra' href='/site.css'><link rel='stylesheet' href='/site.css'><link rel='stylesheet' media='print' href='/print.css'><img src='data:image/png;base64,AA' data-src='/photo.png'><form action='https://search.example.test/find'><input name='q' type='search'></form><div style='display:flex;flex-flow:column;grid-gap:8px'><p>One</p><p>Two</p></div>",b"https://example.test/",b"",800);
    let expanded=imports.len()==2&&&imports[0].url[..imports[0].len]==b"https://example.test/css/a.css"&&&imports[1].url[..imports[1].len]==b"https://example.test/b.css"&&p.stylesheet_count==1&&p.image_count==1&&&p.image_urls[0].url[..p.image_urls[0].len]==b"https://example.test/photo.png"&&p.form.ready&&&p.form.action.url[..p.form.action.len]==b"https://search.example.test/find";
    crate::serial::line(if expanded{"H5K: BROWSER_RESOURCE_DISCOVERY_OK"}else{"H5K: BROWSER_RESOURCE_DISCOVERY_FAILED"});
    if !expanded{crate::serial::metric("H5K: BROWSER_RESOURCE_DETAIL=",(imports.len()as u64)|((p.stylesheet_count as u64)<<8)|((p.image_count as u64)<<16)|((p.form.ready as u64)<<24)|((p.csp_blocked as u64)<<32));}
    let mut long=alloc::vec::Vec::new();long.extend_from_slice(b"<link rel='stylesheet' href='/");long.extend(core::iter::repeat(b'a').take(1800));long.extend_from_slice(b".css'><p>Long resource</p>");
    p.parse_at(&long,b"https://example.test/",&[]);let long_ok=p.stylesheet_count==1&&p.stylesheets[0].len>1800;
    let mut anchors=alloc::vec::Vec::new();for _ in 0..2{anchors.extend_from_slice(b"<p><a href='/");anchors.extend(core::iter::repeat(b'a').take(1800));anchors.extend_from_slice(b"'>Long link</a></p>");}
    p.parse_at(&anchors,b"https://example.test/",&[]);
    let compact_ok=p.link_count==1&&p.link_used>1800&&p.link_used<1900&&p.count==2&&p.blocks[0].link==p.blocks[1].link&&p.resolve_link(p.blocks[0].link).is_some_and(|l|l.len>1800);
    Page::cache_discard(2);Page::cache_discard(3);
    let invalid_ok=!p.cache_load(3)&&!p.cache_load(4)&&p.link_count==1;
    p.cache_save(3);p.clear();let cleared=p.resolve_link(1).is_none();
    let restored=p.cache_load(3)&&p.link_count==1&&p.hit(600,0,200,0,5).is_some_and(|l|l.len>1800);
    Page::cache_move(3,2);
    let moved=!p.cache_load(3)&&p.cache_load(2)&&p.link_count==1;
    Page::cache_move(3,2); // invalid source must invalidate destination
    let discarded=!p.cache_load(2)&&p.link_count==1;
    p.clear();Page::cache_discard(2);Page::cache_discard(3);
    let restored=restored&&invalid_ok&&moved&&discarded;
    crate::serial::line(if restored{"H5K: BROWSER_CACHE_INITIALISATION_OK"}else{"H5K: BROWSER_CACHE_INITIALISATION_FAILED"});
    let long_ok=long_ok&&compact_ok&&cleared&&restored;
    crate::serial::line(if compact_ok&&cleared&&restored{"H5K: BROWSER_COMPACT_LINK_CACHE_OK"}else{"H5K: BROWSER_COMPACT_LINK_CACHE_FAILED"});
    p.parse(b"<p style='width:50%;margin-inline:auto'>Centred</p>");let margin_ok=p.blocks[0].auto_margin&&p.blocks[0].width_pct==50;
    crate::serial::line(if long_ok&&margin_ok{"H5K: BROWSER_LONG_RESOURCE_LAYOUT_OK"}else{"H5K: BROWSER_LONG_RESOURCE_LAYOUT_FAILED"});
    p.parse(b"<p style='width:600px;max-width:50%;margin:auto'>Responsive</p>");
    let percentage_max_ok={let(mut i,mut off)=(0,0);p.next_row(400,&mut i,&mut off).is_some_and(|r|r.cells[0].w==200&&r.cells[0].x==100)};
    crate::serial::line(if percentage_max_ok{"H5K: BROWSER_RESPONSIVE_PERCENT_MAX_OK"}else{"H5K: BROWSER_RESPONSIVE_PERCENT_MAX_FAILED"});
    p.parse_at_width(b"<div class='cards'><a href='/first' data-kind='nav active'>One</a><a href='/second' data-kind='news'>Two</a></div>",b"https://example.test/",b".cards{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px}a[data-kind~='active']{color:#123456;text-decoration:none}a[href$='second']{color:#445566}",600);
    let modern_grid_ok=p.count==2&&p.rows(600)==1&&p.blocks[0].color==Some([18,52,86])&&p.blocks[0].underline==Some(false)&&p.blocks[1].color==Some([68,85,102])&&grid_tracks(b"minmax(0, 1fr) 2fr")==Some((2,[1,2,0,0]))&&grid_tracks(b"minmax(50px, 1fr)")==Some((1,[1,0,0,0]));
    crate::serial::line(if modern_grid_ok{"H5K: BROWSER_MODERN_GRID_SELECTORS_OK"}else{"H5K: BROWSER_MODERN_GRID_SELECTORS_FAILED"});
    p.parse_at_width(b"<div style='font-size:20px;font-weight:700'><a href='/a'>First</a><span style='font-size:12px;font-weight:400'>Second</span></div>",b"https://example.test/",&[],600);
    let typography_ok=p.count==2&&p.blocks[0].font_px==20&&p.blocks[0].font_bold==Some(true)&&p.blocks[1].font_px==12&&p.blocks[1].font_bold==Some(false)&&Page::height(&p.blocks[0])>Page::height(&p.blocks[1]);
    crate::serial::line(if typography_ok{"H5K: BROWSER_FONT_SIZE_LAYOUT_OK"}else{"H5K: BROWSER_FONT_SIZE_LAYOUT_FAILED"});
    p.parse_at_width(b"<html><body><div class='box'><p>Default</p><p class='alt'>Override</p><p class='fallback'>Fallback</p></div></body></html>",b"https://example.test/",b":root{--ink:#123456;--space:6px} .box{color:var(--ink);padding:var(--space)} p{color:var(--ink)} .alt{--ink:#445566} .fallback{color:var(--missing,#778899)}",600);
    let var_ok=p.count==3&&p.blocks[0].color==Some([18,52,86])&&p.blocks[1].color==Some([68,85,102])&&p.blocks[2].color==Some([119,136,153]);
    p.parse_at_width(b"<nav style='display:flex;gap:4px'><a href='/a'>Home</a><a href='/b'>News</a><a href='/c'>Sport</a><a href='/d'>Weather</a><a href='/e'>Travel</a><a href='/f'>Food</a></nav>",b"https://example.test/",&[],800);
    let nav_ok=p.count==6&&p.rows(800)==1&&{let(mut i,mut off)=(0,0);p.next_row(800,&mut i,&mut off).is_some_and(|r|r.len==6&&p.hit_xy(800,0,200,0,r.cells[5].x+2,5).is_some_and(|l|&l.url[..l.len]==b"https://example.test/f"))};
    crate::serial::line(if var_ok&&nav_ok{"H5K: BROWSER_SCOPED_VARS_NAV_OK"}else{"H5K: BROWSER_SCOPED_VARS_NAV_FAILED"});
    p.parse_at_width(b"<section class='area'><p class='news'>News</p><p class='sports disabled'>Disabled</p><p class='sports'>Sports</p></section>",b"https://example.test/",b":where(.area) p{color:#111111} .area p:is(.news, .sports):not(.disabled){color:#123456}",600);
    let pseudo_ok=p.count==3&&p.blocks[0].color==Some([18,52,86])&&p.blocks[1].color==Some([17,17,17])&&p.blocks[2].color==Some([18,52,86])&&selector_spec(b":where(#one)")==Some(0)&&selector_spec(b":is(p,#one)")==Some(256)&&selector_spec(b"p:hover").is_some();
    crate::serial::line(if pseudo_ok{"H5K: BROWSER_FUNCTIONAL_SELECTORS_OK"}else{"H5K: BROWSER_FUNCTIONAL_SELECTORS_FAILED"});
    p.parse_at_width(b"<div style='display:grid;grid-template-columns:1fr 1fr;gap:10px'><section><h3>Left</h3><nav style='display:flex;gap:4px'><a href='/one'>One</a><a href='/two'>Two</a></nav></section><section><h3>Right</h3><a href='/three'>Three</a></section></div>",b"https://example.test/",&[],600);
    let nested_ok=p.count==5&&p.rows(600)==1&&p.blocks[1].outer_len==1&&p.hit_xy(600,0,200,0,8,45).is_some_and(|l|&l.url[..l.len]==b"https://example.test/one")&&p.hit_xy(600,0,200,0,310,45).is_some_and(|l|&l.url[..l.len]==b"https://example.test/three")&&{let(mut i,mut off)=(1,0);p.next_row_in(295,&mut i,&mut off,3,1).is_some_and(|r|r.len==2&&p.hit_xy(600,0,200,0,r.cells[1].x+2,45).is_some_and(|l|&l.url[..l.len]==b"https://example.test/two"))};
    let mut sized=EMPTY;sized.width_pct=100;let photo=PhotoView{w:320,h:180,bytes:&[]};
    let picture_ok=Page::image_size(&sized,&photo,500)==(462,259)&&Page::image_size(&EMPTY,&photo,500)==(320,180);
    crate::serial::line(if nested_ok&&picture_ok{"H5K: BROWSER_NESTED_LAYOUT_IMAGES_OK"}else{"H5K: BROWSER_NESTED_LAYOUT_IMAGES_FAILED"});
    // BBC failure modes (Build 347): floated/padded/centred nav stacked,
    // @supports/@layer dropped, template/noscript duplicates, height inflation.
    p.parse_at_width(b"<style>ul{list-style:none;text-align:center}li{float:left;padding:8px 12px;background:#123456}</style><ul><li><a href='/home'>Home</a></li><li><a href='/news'>News</a></li><li><a href='/sport'>Sport</a></li><li><a href='/weather'>Weather</a></li></ul><h1>Headline</h1>",b"https://example.test/",&[],503);
    let bbc_nav_ok=p.count==5&&p.rows(503)==2&&p.diag_first_heading==4&&{let(mut i,mut off)=(0,0);p.next_row(503,&mut i,&mut off).is_some_and(|r|r.len==4&&r.cells[0].x>0&&p.hit_xy(503,0,200,0,r.cells[3].x+2,5).is_some_and(|l|&l.url[..l.len]==b"https://example.test/weather"))};
    p.parse_at(b"<style>@layer base{p{color:#111111}} @supports (display:grid){.g{display:grid;grid-template-columns:1fr 1fr}} @supports (aspect-ratio:1){p{color:#ff0000}}</style><div class='g'><a href='/a'>One</a><a href='/b'>Two</a></div><p>Text</p>",b"https://example.test/",&[]);
    let bbc_at_ok=p.count==3&&p.rows(400)==2&&p.blocks[2].color==Some([17,17,17])&&p.diag_dropped_at>=1;
    p.parse(b"<p>Visible</p><template><p>Template text</p></template><noscript><p>Noscript text</p></noscript><p style='visibility:hidden'>Ghost</p><p style='opacity:0'>Faded</p><div style='visibility:hidden'><p style='visibility:visible'>Shown child</p></div>");
    let bbc_hidden_ok=p.count==2&&&p.blocks[0].buf[..p.blocks[0].len]==b"Visible"&&&p.blocks[1].buf[..p.blocks[1].len]==b"Shown child"&&p.diag_hidden_dropped>=4;
    p.parse(b"<p style='padding:40px;margin:40px;min-height:400px'>Tall</p><p>Next</p>");
    let bbc_height_ok={let(mut i,mut off)=(0,0);p.next_row(503,&mut i,&mut off).is_some_and(|r|r.h<=60)};
    p.parse_at(b"<img src='/placeholder.gif' srcset='/small.jpg 240w, /mid.jpg 480w, /big.jpg 960w' alt='x'>",b"https://example.test/",&[]);
    let bbc_srcset_ok=p.image_count==1&&&p.image_urls[0].url[..p.image_urls[0].len]==b"https://example.test/mid.jpg";
    p.parse_at(b"<nav style='display:flex;gap:4px'><span><a href='/a'>Home</a><em>!</em></span><span><a href='/b'>News</a><em>?</em></span></nav>",b"https://example.test/",&[]);
    let bbc_flex_ok=p.count==4&&{let(mut i,mut off)=(0,0);p.next_row(600,&mut i,&mut off).is_some_and(|r|r.len==2&&r.cells[1].x<200)};
    // Batch 2 (Build 352): nav still stacked centred on real BBC while
    // headlines/images rendered. Single-item flex ancestor trap: header
    // flex with one nav child holding floated items must pack.
    p.parse_at_width(b"<style>header{display:flex}ul{list-style:none;text-align:center}li{float:left;padding:8px 12px}</style><header><nav><ul><li><a href='/home'>Home</a></li><li><a href='/news'>News</a></li><li><a href='/sport'>Sport</a></li><li><a href='/weather'>Weather</a></li><li><a href='/iplayer'>iPlayer</a></li></ul></nav></header><h1>Welcome</h1>",b"https://example.test/",&[],503);
    let b2_trap_ok=p.count==6&&p.rows(503)==2&&{let(mut i,mut off)=(0,0);p.next_row(503,&mut i,&mut off).is_some_and(|r|r.len==5&&r.cells[0].x>0&&p.hit_xy(503,0,200,0,r.cells[4].x+2,5).is_some_and(|l|&l.url[..l.len]==b"https://example.test/iplayer"))};
    // display:contents children join the flex parent's layout.
    p.parse_at_width(b"<nav style='display:flex;gap:4px'><div style='display:contents'><a href='/a'>Home</a><a href='/b'>News</a><a href='/c'>Sport</a></div></nav><p>After</p>",b"https://example.test/",&[],503);
    let b2_contents_ok=p.count==4&&p.rows(503)==2&&p.hit_xy(503,0,200,0,120,5).is_some_and(|l|&l.url[..l.len]==b"https://example.test/c");
    // a{display:block} inside inline-block li inherits the li flow; short
    // strong (kind 1), width:100% and right/mixed alignment still pack;
    // a len0 id placeholder between items does not break the run.
    p.parse_at_width(b"<style>ul{list-style:none}li{display:inline-block}li a{display:block;padding:4px 8px}</style><ul><li><a href='/a'>Home</a></li><li id='slot'></li><li><a href='/b'>News</a></li><li><a href='/c'>Sport</a></li></ul>",b"https://example.test/",&[],503);
    let b2_block_a_ok=p.blocks[..p.count].iter().filter(|b|b.len>0).count()==3&&{let(mut i,mut off)=(0,0);p.next_row(503,&mut i,&mut off).is_some_and(|r|r.len==3)};
    p.parse_at_width(b"<div style='text-align:right'><strong>Home</strong><span style='width:100%'>News</span><span style='text-align:left'>Sport</span></div>",b"https://example.test/",&[],503);
    let b2_pack_ok=p.count==3&&{let(mut i,mut off)=(0,0);p.next_row(503,&mut i,&mut off).is_some_and(|r|r.len==3&&r.cells[0].x==0)};
    // Media: rem, range, not, unknown features ignored when width decides;
    // unknown-only clause still does not apply.
    let b2_media_ok=media_applies(b"(min-width: 37.5rem)",600)&&!media_applies(b"(min-width: 37.5rem)",503)
        &&media_applies(b"(width >= 600px) and (hover: hover)",700)
        &&media_applies(b"(400px <= width <= 800px)",503)&&!media_applies(b"(400px <= width <= 800px)",900)
        &&!media_applies(b"screen and (min-width:400px) and (prefers-reduced-motion: reduce)",503)
        &&media_applies(b"screen and (min-width:400px) and (prefers-reduced-motion: no-preference)",503)
        &&!media_applies(b"(prefers-color-scheme: dark)",503)
        &&media_applies(b"not print",503)&&media_applies(b"not screen and (min-width: 900px)",503)
        &&!media_applies(b"screen and (min-width:900px) and (hover:hover)",503);
    // Selectors: hover/pseudo-element rules survive but never match;
    // nth-child/first/last and sibling combinators match; long selector.
    p.parse_at(b"<style>li{color:#111111}li:first-child{color:#123456}li:nth-child(3){color:#234567}li:nth-child(4){color:#345678}li:last-child{color:#ff0000}a:hover{color:#ff0000}li::before{color:#ff0000}h1 + p{color:#456789}h1 ~ span{color:#56789a}</style><h1>Head</h1><p>Intro</p><span>Tail</span><ul><li>One</li><li>Two</li><li>Three</li><li>Four</li></ul>",b"https://example.test/",&[]);
    let b2_selector_ok=p.count==7&&p.blocks[1].color==Some([0x45,0x67,0x89])&&p.blocks[2].color==Some([0x56,0x78,0x9a])
        &&p.blocks[3].color==Some([0x12,0x34,0x56])&&p.blocks[4].color==Some([0x11,0x11,0x11])
        &&p.blocks[5].color==Some([0x23,0x45,0x67])&&p.blocks[6].color==Some([0x34,0x56,0x78])
        &&selector_spec(b"div.a-very-long-class-name-for-a-navigation-container ul li a.navigation-link-with-a-long-name:hover").is_some();
    crate::serial::metric("H5K: BROWSER_BBC_SELECTOR_DETAIL=",(p.count as u64)
        |u64::from(p.blocks[1].color==Some([0x45,0x67,0x89]))<<8
        |u64::from(p.blocks[2].color==Some([0x56,0x78,0x9a]))<<9
        |u64::from(p.blocks[3].color==Some([0x12,0x34,0x56]))<<10
        |u64::from(p.blocks[4].color==Some([0x11,0x11,0x11]))<<11
        |u64::from(p.blocks[5].color==Some([0x23,0x45,0x67]))<<12
        |u64::from(p.blocks[6].color==Some([0x34,0x56,0x78]))<<13
        |u64::from(selector_spec(b"div.a-very-long-class-name-for-a-navigation-container ul li a.navigation-link-with-a-long-name:hover").is_some())<<14);
    // Batch 3 (Build 353): page-grid ancestor + flex li>a>span centred
    // labels must pack (P1); media unknown-feature bug (P5); inline and
    // external SVG subset; border/radius/shadow/gradient chrome.
    p.parse_at_width(b"<style>.page{display:grid;grid-template-columns:1fr}ul{display:flex;list-style:none;text-align:center}li a span{display:block;padding:4px 8px}</style><div class='page'><header><nav><ul><li><a href='/home'><span>Home</span></a></li><li><a href='/news'><span>News</span></a></li><li><a href='/sport'><span>Sport</span></a></li><li><a href='/weather'><span>Weather</span></a></li><li><a href='/iplayer'><span>iPlayer</span></a></li></ul></nav></header></div><h1>Welcome</h1>",b"https://example.test/",&[],739);
    let b3_nav_ok=p.count==6&&p.rows(739)==2&&{let(mut i,mut off)=(0,0);p.next_row(739,&mut i,&mut off).is_some_and(|r|r.len==5&&r.cells[0].x>0&&p.hit_xy(739,0,200,0,r.cells[4].x+2,5).is_some_and(|l|&l.url[..l.len]==b"https://example.test/iplayer"))};
    let b3_media_ok=!media_applies(b"screen and (prefers-color-scheme: dark)",739)
        &&!media_applies(b"screen and (orientation: landscape)",739)
        &&media_applies(b"screen and (min-width:400px) and (hover:hover)",503)
        &&!media_applies(b"not print and (min-width:900px)",503)
        &&media_applies(b"not print and (min-width:900px)",1000)
        &&!media_applies(b"not (hover:hover)",739)
        &&media_applies(b"screen",739)&&!media_applies(b"print",739);
    p.parse_at(b"<header><svg width='90' height='30' viewBox='0 0 90 30' role='img'><title>BBC</title><rect x='0' y='0' width='90' height='30' fill='#000000'/><path d='M10 5 L30 5 L20 25 Z' fill='#ff0000'/><circle cx='75' cy='15' r='10' fill='#ffffff'/></svg></header><p>After</p>",b"https://example.test/",&[]);
    let b3_svg_inline=p.count==2&&p.image_count==1&&p.loaded_images==1&&Page::photo(&p.blocks[0]).is_some_and(|v|v.w==90&&v.h==30&&v.bytes[(10*90+20)*3..(10*90+20)*3+3]==[255,0,0]&&v.bytes[(15*90+75)*3..(15*90+75)*3+3]==[255,255,255]&&v.bytes[0..3]==[0,0,0]);
    p.parse_at(b"<img src='/logo.svg' alt='Logo' width='40' height='20'>",b"https://example.test/",&[]);
    let b3_svg_external=p.image_count==1&&p.load_image(0,b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 20'><rect width='40' height='20' fill='#00ff00'/></svg>")&&Page::photo(&p.blocks[0]).is_some_and(|v|v.w==40&&v.h==20&&v.bytes[0..3]==[0,255,0]);
    p.parse(b"<svg><script>alert(1)</script></svg><p>After</p>");
    let b3_svg_safe=p.count==1&&&p.blocks[0].buf[..p.blocks[0].len]==b"After";
    let b3_svg_ok=b3_svg_inline&&b3_svg_external&&b3_svg_safe;
    p.parse_at(b"<div style='border:2px solid #123456;border-radius:8px;box-shadow:0 2px 4px #000000;background:linear-gradient(#112233,#445566)'>Card</div><p style='background-image:linear-gradient(90deg,rgb(1,2,3),#aabbcc)'>Grad</p>",b"https://example.test/",&[]);
    let b3_chrome_ok=p.count==2&&p.blocks[0].border_w==2&&p.blocks[0].border_color==Some([0x12,0x34,0x56])&&p.blocks[0].radius==8&&p.blocks[0].shadow&&p.blocks[0].bg==Some([0x11,0x22,0x33])&&p.blocks[0].bg2==Some([0x44,0x55,0x66])&&p.blocks[1].bg==Some([1,2,3])&&p.blocks[1].bg2==Some([0xaa,0xbb,0xcc]);

    // Batch 4 (Build 354): SVG icons must display at declared size (the
    // old image_size filled the column), <use>/<text> logo, icon+label
    // nav packs in one row, search field present.
    p.parse_at(b"<style>svg.ic{width:1em;height:1em}</style><p><svg class='ic' viewBox='0 0 32 32'><rect width='32' height='32' fill='#ff0000'/></svg>News</p>",b"https://example.test/",&[]);
    let b4_size_ok=p.blocks[..p.count].iter().any(|b|b.kind==2&&Page::photo(b).is_some_and(|v|Page::image_size(b,&v,911)==(16,16)));
    p.parse_at(b"<header><svg width='84' height='28' viewBox='0 0 84 28' role='img'><title>BBC</title><defs><symbol id='blk' viewBox='0 0 24 24'><rect width='24' height='24' fill='#000000'/><text x='12' y='18' fill='#ffffff' font-size='16' font-weight='bold' text-anchor='middle'>B</text></symbol></defs><use href='#blk' width='24' height='24'/><use href='#blk' x='28' width='24' height='24'/><use href='#blk' x='56' width='24' height='24'/></svg></header>",b"https://example.test/",&[]);
    let b4_logo_ok=p.count>=1&&Page::photo(&p.blocks[0]).is_some_and(|v|v.w==84&&v.h==28&&v.bytes[0..3]==[0,0,0]&&v.bytes.chunks(3).any(|c|c[0]>200&&c[1]>200&&c[2]>200));
    p.parse_at_width(b"<style>header{display:flex;gap:12px}ul{display:flex;list-style:none;gap:16px}li a{display:flex;gap:4px}svg.ic{width:1em;height:1em}</style><header><a href='/signin'>Sign in</a><nav><ul><li><a href='/news'><svg class='ic' viewBox='0 0 32 32'><rect width='32' height='32' fill='#eb0000'/></svg><span>News</span></a></li><li><a href='/sport'><svg class='ic' viewBox='0 0 32 32'><rect width='32' height='32' fill='#ffd230'/></svg><span>Sport</span></a></li><li><a href='/weather'><svg class='ic' viewBox='0 0 32 32'><rect width='32' height='32' fill='#149edc'/></svg><span>Weather</span></a></li><li><a href='/iplayer'><svg class='ic' viewBox='0 0 32 32'><rect width='32' height='32' fill='#f54997'/></svg><span>iPlayer</span></a></li></ul></nav><form action='/search'><input name='q' placeholder='Search BBC'></form></header><h1>Welcome to the BBC</h1>",b"https://example.test/",&[],911);
    let b4_nav_ok=p.rows(911)<=4&&p.blocks[..p.count].iter().filter(|b|b.kind==2).count()==4
        &&p.blocks[..p.count].iter().filter(|b|b.kind==2).all(|b|Page::photo(b).is_some_and(|v|Page::image_size(b,&v,911).1<=20));
    let b4_search_ok=p.blocks[..p.count].iter().any(|b|&b.buf[..b.len]==b"Search BBC");

    // Batch 5 (layout/JS quick wins): line-height, image cap, control
    // paint/placeholder, visually-hidden + rule-cap diag, JS banner,
    // flex/packing controls, grid auto/small tracks.
    p.parse_at(b"<p style='font-size:20px'>Plain</p><p style='font-size:20px;line-height:1.5'>Unitless</p><p style='font-size:20px;line-height:44px'>Pixels</p><div style='line-height:2'><p style='font-size:10px'>Inherited</p></div><p style='font-size:16px;line-height:1.25rem'>Rem</p>",b"https://example.test/",&[]);
    let b5_line_ok=p.count==5&&Page::height(&p.blocks[0])==25&&Page::height(&p.blocks[1])==30
        &&Page::height(&p.blocks[2])==44&&Page::height(&p.blocks[3])==20&&Page::height(&p.blocks[4])==20
        &&line_height(b"normal")==Some((0,0))&&line_height(b"150%")==Some((150,0))&&line_height(b"1.5em")==Some((150,0))&&line_height(b"bogus").is_none();
    let wide_photo=PhotoView{w:320,h:100,bytes:&[]};let mut wide_block=EMPTY;wide_block.width_px=600;
    let tall_photo=PhotoView{w:100,h:320,bytes:&[]};
    let b5_image_ok=Page::image_size(&wide_block,&wide_photo,1000)==(480,150)
        &&Page::image_size(&wide_block,&tall_photo,1000)==(81,259);
    p.parse_at(b"<form action='/search'><input name='q' style='width:600px;background:#123456;color:#ffffff'><input type='submit' value='Go' style='width:300px;background:#eb0000;color:#ffffff'></form>",b"https://example.test/",&[]);
    let b5_control_ok=p.count==2&&trim(&p.blocks[0].buf[..p.blocks[0].len]).is_empty()
        &&!p.blocks[..p.count].iter().any(|b|&b.buf[..b.len]==b"Enter search text")
        &&Page::control_paint(&p.blocks[0],false)==([0x12,0x34,0x56],[255,255,255])
        &&Page::control_paint(&p.blocks[1],false)==([0xeb,0,0],[255,255,255])
        &&{let(mut i,mut off)=(0,0);p.next_row(1000,&mut i,&mut off).is_some_and(|r|r.len==2&&r.cells[0].w==600&&r.cells[1].w==300&&r.cells[1].x>=600)};
    p.parse_at(b"<p>Visible</p><span style='clip:rect(0 0 0 0)'>Clip only</span><span style='width:1px;height:1px'>One pixel</span><span style='width:1px'>Narrow but visible</span><img src='/t.gif' width='1' height='1' alt='tracker'><p>Tail</p>",b"https://example.test/",&[]);
    let b5_hidden_parse=p.blocks[..p.count].iter().any(|b|&b.buf[..b.len]==b"Visible")
        &&p.blocks[..p.count].iter().any(|b|&b.buf[..b.len]==b"Narrow but visible")
        &&!p.blocks[..p.count].iter().any(|b|&b.buf[..b.len]==b"Clip only"||&b.buf[..b.len]==b"One pixel")
        &&p.blocks[..p.count].iter().filter(|b|b.kind==2).count()==0;
    let b5_rule_cap={let mut out=[EMPTY_RULE;2];let mut n=0usize;let mut def:CssVec<CssVec<u8>>=CssVec::new();let mut def_bytes=0usize;let mut diag=[0usize;4];
        css_rules(b"p{color:#111111}a{color:#222222}span{color:#333333}div{color:#444444}",&mut out,&mut n,800,0,&mut def,&mut def_bytes,&mut diag);
        n==2&&diag[3]==2};
    let b5_hidden_ok=b5_hidden_parse&&b5_rule_cap;
    let b5_banner_ok={
        let mut r=JsReport::default();r.executed=3;r.skipped=2;r.essentials_done=true;
        let skipped_only=js_banner(&r,false)=="JavaScript active - some unsupported scripts skipped";
        r.errors=1;let errors_neutral=!js_banner(&r,false).contains("partial");
        r.skipped_budget=1;let budget_partial=js_banner(&r,false).contains("partial");
        r.skipped_budget=0;r.slice_exceeded=1;let slice_partial=js_banner(&r,false).contains("partial");
        r.essentials_done=false;let slice_dead=js_banner(&r,false)=="JavaScript partial - script time slice exceeded, static page retained";
        r.slice_exceeded=0;r.executed=0;r.errors=1;let none_executed=js_banner(&r,false)=="No supported JavaScript executed";
        skipped_only&&errors_neutral&&budget_partial&&slice_partial&&slice_dead&&none_executed};
    p.parse_at_width(b"<form action='/search' style='display:flex;gap:8px'><input name='q' placeholder='Search BBC'><button type='submit'>Search</button></form><p>After</p>",b"https://example.test/",&[],911);
    let b5_flex_search=p.rows(911)==2&&{let(mut i,mut off)=(0,0);p.next_row(911,&mut i,&mut off).is_some_and(|r|r.len==2&&r.cells[0].w>=140&&r.cells[1].x>r.cells[0].w&&p.control_hit_xy(911,0,200,0,r.cells[1].x+2,5)==4)};
    p.parse_at_width(b"<form action='/search'><input name='q' placeholder='Search BBC'><input type='submit' value='Search'></form><p>After</p>",b"https://example.test/",&[],911);
    let b5_pack_search=p.rows(911)==2&&{let(mut i,mut off)=(0,0);p.next_row(911,&mut i,&mut off).is_some_and(|r|r.len==2)};
    p.parse_at_width(b"<div style='display:flex;gap:8px'><img src='/logo.png' width='90' alt='Logo'><a href='/news'>News</a><a href='/sport'>Sport</a></div>",b"https://example.test/",&[],911);
    let b5_flex_image={let(mut i,mut off)=(0,0);p.next_row(911,&mut i,&mut off).is_some_and(|r|r.len==3&&r.cells[0].w==90)};
    let b5_flex_ok=b5_flex_search&&b5_pack_search&&b5_flex_image;
    p.parse_at_width(b"<div style='display:grid;grid-template-columns:auto 1fr;gap:10px'><span>BBC</span><p>Headline text that wraps in the remaining column width</p></div>",b"https://example.test/",&[],600);
    let b5_grid_auto={let(mut i,mut off)=(0,0);p.next_row(600,&mut i,&mut off).is_some_and(|r|r.len==2&&r.cells[0].w<100&&r.cells[1].w>400)};
    p.parse_at_width(b"<div style='display:grid;grid-template-columns:40px 1fr;gap:10px'><span>Icon</span><p>Label</p></div>",b"https://example.test/",&[],400);
    let b5_grid_small={let(mut i,mut off)=(0,0);p.next_row(400,&mut i,&mut off).is_some_and(|r|r.len==2&&r.cells[0].w==40&&r.cells[1].w==350)};
    let b5_grid_ok=b5_grid_auto&&b5_grid_small
        &&grid_tracks(b"auto 1fr")==Some((2,[AUTO_TRACK,1,0,0]))
        &&track_widths(200,10,2,[FIXED_TRACK|40,1,0,0])==Some([40,150,0,0])
        &&track_widths(200,10,2,[FIXED_TRACK|180,1,0,0]).is_none();
    p.parse_at_width(b"<style>.wrap{display:table;width:100%}.cell{display:table-cell}.go{width:50px;height:50px;text-indent:-5000px;overflow:hidden}.ic{position:absolute;width:100%;height:100%}h2{font-size:32px}</style><form action='/search'><label>Search</label><div class='wrap'><div class='cell'><input name='q'></div><div class='cell'><button class='go' type='submit'>Search GOV.UK</button></div></div></form><h2>Popular</h2>",b"https://example.test/",&[],911);
    let b5_govuk_ok={let rows=p.rows(911);let btn=p.blocks[..p.count].iter().find(|b|b.kind==4);let inp=p.blocks[..p.count].iter().find(|b|b.kind==3);
        rows>=2&&btn.is_some_and(|b|b.indent_hidden&&Page::intrinsic_width(b,911)==50)&&inp.is_some()};

    // Cycle 2: flex-grow/justify/container max, skip-link, SVG fill-rule
    // crown, video poster, YouTube extraction, JS DOM shims/sync-back.
    p.parse_at_width(b"<div style='display:flex;justify-content:space-between;max-width:600px;margin:auto'><a href='/a'>Left</a><a href='/b'>Right</a></div>",b"https://example.test/",&[],911);
    let c2_justify={let(mut i,mut off)=(0,0);p.next_row(911,&mut i,&mut off).is_some_and(|r|r.len==2&&r.cells[0].x>=140&&r.cells[0].x<180&&r.cells[1].x+r.cells[1].w>700&&r.cells[1].x+r.cells[1].w<=760)};
    p.parse_at_width(b"<div style='display:flex;gap:0'><span>Logo</span><span style='flex-grow:1'>Search area</span><span>Sign in</span></div>",b"https://example.test/",&[],911);
    let c2_grow={let(mut i,mut off)=(0,0);p.next_row(911,&mut i,&mut off).is_some_and(|r|r.len==3&&r.cells[1].w>500&&r.cells[2].x+r.cells[2].w>=900)};
    p.parse_at_width(b"<div style='max-width:600px;margin:auto'><p>Centred container text</p></div>",b"https://example.test/",&[],911);
    let c2_container={let(mut i,mut off)=(0,0);p.next_row(911,&mut i,&mut off).is_some_and(|r|r.cells[0].x==155&&r.cells[0].w==600)};
    let c2_flex_ok=c2_justify&&c2_grow&&c2_container;
    p.parse_at(b"<style>.skip{position:absolute;left:-9999px;top:auto;width:1px;height:1px;overflow:hidden}.skip2:not(:focus):not(:active){position:absolute;width:1px;height:1px;clip:rect(0 0 0 0)}</style><a class='skip' href='#main'>Skip to main content</a><a class='skip2' href='#main'>Skip two</a><h1 id='main'>Heading</h1>",b"https://example.test/",&[]);
    let c2_skip_ok=p.count==1&&&p.blocks[0].buf[..p.blocks[0].len]==b"Heading";
    // Crown-like combined subpaths: outer ring + inner hole. Even-odd and
    // reversed-winding nonzero must both leave the centre unfilled;
    // same-winding nonzero fills it.
    let crown=|rule:&[u8],inner:&[u8]|{
        let mut doc=alloc::vec::Vec::new();
        doc.extend_from_slice(b"<svg width='40' height='40' viewBox='0 0 40 40'><path fill='#000000' fill-rule='");
        doc.extend_from_slice(rule);doc.extend_from_slice(b"' d='M2 2 H38 V38 H2 Z ");
        doc.extend_from_slice(inner);doc.extend_from_slice(b"'/></svg>");
        svg_rasterize(&doc,40,40,[255,255,255],[0,0,0])
    };
    let centre=|r:&Option<(usize,usize,alloc::vec::Vec<u8>)>|r.as_ref().map(|(w,_,px)|px[(20*w+20)*3]);
    let c2_svg_ok=centre(&crown(b"evenodd",b"M12 12 H28 V28 H12 Z"))==Some(255)
        &&centre(&crown(b"nonzero",b"M12 12 V28 H28 V12 Z"))==Some(255)
        &&centre(&crown(b"nonzero",b"M12 12 H28 V28 H12 Z"))==Some(0);
    p.parse_at(b"<video poster='/poster.jpg' width='320' aria-label='Clip title'><source src='/v.mp4'></video><video aria-label='No poster'></video><p>After</p>",b"https://example.test/",&[]);
    let c2_video_ok=p.blocks[..p.count].iter().filter(|b|b.video).count()==2
        &&p.image_count==1
        &&p.blocks[..p.count].iter().any(|b|b.video&&b.image>0)
        &&p.blocks[..p.count].iter().any(|b|b.video&&b.image==0&&b.min_h>=180);
    p.parse_at(b"<html><head><title>YouTube</title></head><body><ytd-app></ytd-app><script>var ytInitialData={\"contents\":[{\"videoRenderer\":{\"videoId\":\"dQw4w9WgXcQ\",\"thumbnail\":{\"thumbnails\":[{\"url\":\"https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg\"}]},\"title\":{\"runs\":[{\"text\":\"Fixture Video Title\"}]}}},{\"videoRenderer\":{\"videoId\":\"abcdefghijk\",\"title\":{\"simpleText\":\"Second Fixture\"}}}]};</script></body></html>",b"https://www.youtube.com/",&[]);
    let c2_yt_ok=p.blocks[..p.count].iter().any(|b|b.video&&b.image>0)
        &&p.blocks[..p.count].iter().any(|b|&b.buf[..b.len]==b"Fixture Video Title"&&b.link!=0)
        &&p.blocks[..p.count].iter().any(|b|&b.buf[..b.len]==b"Second Fixture");
    p.parse_at(b"<h1 id='t'>Before</h1><p id='gone'>Hide me</p><div id='host'></div><script>document.getElementById('t').insertAdjacentHTML('beforeend','<span>After</span>');document.getElementById('gone').style.display='none';document.getElementById('t').style.color='#123456';customElements.define('x-fixture',class extends HTMLElement{connectedCallback(){this.textContent='Upgraded'}});const host=document.getElementById('host');host.attachShadow({mode:'open'}).innerHTML='<p>Shadow text</p>';new IntersectionObserver(es=>{host.textContent='Observed '+es[0].isIntersecting}).observe(host);new MutationObserver(()=>{}).observe(document.body,{});new ResizeObserver(()=>{}).observe(host);performance.mark('x');const u=new URL('/watch?v=1','https://www.youtube.com/');if(u.searchParams.get('v')!=='1')throw new Error('url');</script>",b"https://example.test/",&[]);
    let c2_js_ok=match p.run_js(b"<h1 id='t'>Before</h1><p id='gone'>Hide me</p><div id='host'></div><script>document.getElementById('t').insertAdjacentHTML('beforeend','<span>After</span>');document.getElementById('gone').style.display='none';document.getElementById('t').style.color='#123456';customElements.define('x-fixture',class extends HTMLElement{connectedCallback(){this.textContent='Upgraded'}});const host=document.getElementById('host');host.attachShadow({mode:'open'}).innerHTML='<p>Shadow text</p>';new IntersectionObserver(es=>{host.textContent='Observed '+es[0].isIntersecting}).observe(host);new MutationObserver(()=>{}).observe(document.body,{});new ResizeObserver(()=>{}).observe(host);performance.mark('x');const u=new URL('/watch?v=1','https://www.youtube.com/');if(u.searchParams.get('v')!=='1')throw new Error('url');</script>",b"https://example.test/",2048,|_|None){
        Ok((r,_))=>r.errors==0&&p.blocks[..p.count].iter().any(|b|&b.buf[..b.len]==b"Before After"&&b.color==Some([0x12,0x34,0x56]))
            &&p.blocks[..p.count].iter().any(|b|&b.buf[..b.len]==b"Hide me"&&b.hidden),
        Err(_)=>false,
    };

    // Cycle 3 fixtures (bits 34-41).
    p.parse_at(b"<div style='max-width:600px;margin:0 auto;text-align:center'><h1>Welcome to <a href='/wiki'>Wikipedia</a></h1>,<div>the <a href='/free'>free</a> encyclopedia</div></div><p>one<br>two</p>",b"https://example.test/",&[]);
    let c3_inline_ok={
        let(mut i,mut off)=(0,0);
        let r1=p.next_row(1200,&mut i,&mut off);
        // Welcome fragments pack into one centred row despite the
        // max-width container cap; comma joins as punctuation.
        let welcome=r1.is_some_and(|r|r.len>=2);
        // br separates: "one" and "two" never share a row.
        let mut br_ok=true;
        let(mut i2,mut off2)=(0,0);
        while let Some(r)=p.next_row(1200,&mut i2,&mut off2){
            let texts:alloc::vec::Vec<&[u8]>=(0..r.len).map(|j|&p.blocks[r.cells[j].index].buf[..p.blocks[r.cells[j].index].len]).collect();
            if texts.iter().any(|t|trim(t)==b"one")&&texts.iter().any(|t|trim(t)==b"two"){br_ok=false;}
        }
        welcome&&br_ok
    };
    p.parse_at(b"<center><table width='85%' bgcolor='#f6f6ef'><tr><td bgcolor='#ff6600'><table width='100%'><tr><td><span><b><a href='/news'>Hacker News</a></b> <a href='/new'>new</a></span></td><td style='text-align:right'><a href='/login'>login</a></td></tr></table></td></tr><tr><td align='right'><span>1.</span></td><td></td><td><span><a href='/s'>Story title</a> <span>(example.com)</span></span></td></tr></table></center>",b"https://example.test/",&[]);
    let c3_table_ok={
        let hn=p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"Hacker News");
        let login=p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"login");
        let rank=p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"1.");
        let story=p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"Story title");
        // Orange header bg inherited, beige ancestor, left align reset.
        let colours=hn.is_some_and(|b|b.bg==Some([255,102,0])&&b.align==0)
            &&story.is_some_and(|b|b.align==0&&b.anc_bg==Some([246,246,239]))
            &&rank.is_some_and(|b|b.align==2);
        // Header is a nested-table card at level 0; login cell is
        // right-aligned inside it (visual gate verifies position).
        let(mut i,mut off)=(0,0);
        let header=p.next_row(1200,&mut i,&mut off);
        let login_right=header.is_some_and(|r|r.len>=1)
            &&login.is_some_and(|b|b.align==2);
        // Story row: rank and title share a row.
        let mut story_row=false;
        while let Some(r)=p.next_row(1200,&mut i,&mut off){
            let texts:alloc::vec::Vec<&[u8]>=(0..r.len).map(|j|trim(&p.blocks[r.cells[j].index].buf[..p.blocks[r.cells[j].index].len])).collect();
            if texts.contains(&b"1.".as_slice())&&texts.contains(&b"Story title".as_slice()){story_row=true;}
        }
        colours&&login_right&&story_row&&login.is_some()
    };
    p.parse_at(b"<div style='display:flex;align-items:center'><div style='flex-grow:1'><a href='/'>Logo</a></div><button>Menu</button><a href='/s' style='margin-left:auto'>Search</a></div>",b"https://example.test/",&[]);
    let c3_flex_ok={
        let(mut i,mut off)=(0,0);
        p.next_row(1200,&mut i,&mut off).is_some_and(|r|{
            r.len>=3&&r.cells[r.len-1].x+r.cells[r.len-1].w>1000
        })
    };
    p.parse_at(b"<div style='background:#1d70b8;box-sizing:border-box;padding:20px 0'><div style='max-width:960px;margin:0 auto'><h1 style='color:#ffffff'>Hero heading</h1></div></div>",b"https://example.test/",&[]);
    let c3_container_ok=p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Hero heading"
        &&b.anc_bg==Some([0x1d,0x70,0xb8])&&b.max_px==960&&b.off_x==32);
    p.parse_at(b"<html><head><style>body{background-image:url('/wall.jpg');background-size:cover}.icon{background-image:url('/sprite.png')}</style></head><body><p>Hi</p></body></html>",b"https://example.test/",&[]);
    let c3_bg_css=p.bg_image>0&&p.image_urls[..p.image_count].iter().any(|l|&l.url[..l.len]==b"https://example.test/wall.jpg");
    p.parse_at(b"<html><body><div class='icon' style='background-image:url(/sprite.png)'>x</div><script>var iotdUrl=\"/th?id=OHR.Test_1920x1080.webp\";</script></body></html>",b"https://www.bing.com/",&[]);
    // Stage 5: Bing iotd WebP is kept (decodes natively), not rewritten.
    let c3_bg_ok=c3_bg_css&&p.bg_image>0
        &&p.image_urls[..p.image_count].iter().any(|l|l.url[..l.len].windows(5).any(|w|w==b".webp"));
    p.parse_at(b"<html><head><style>html{font-size:62.5%}</style></head><body><p style='font-size:1.6rem'>Rem</p><p style='font-size:10pt'>Points</p><p style='font-size:small'>Small</p><p>Caf\xc3\xa9 \xd0\x9c\xd0\xbe\xd1\x81\xd0\xba\xd0\xb2\xd0\xb0</p></body></html>",b"https://example.test/",&[]);
    let c3_type_ok={
        let find=|t:&[u8]|p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==t).map(|b|b.font_px);
        // 62.5% root => 1.6rem = 16px; 10pt = 13px; small = 13px.
        let folded=p.blocks[..p.count].iter().any(|b|&b.buf[..b.len]==b"Cafe Moskva");
        find(b"Rem")==Some(16)&&find(b"Points")==Some(13)&&find(b"Small")==Some(13)&&folded
    };
    p.parse_at(b"<form action='/search'><input name='q' type='search'><input type='submit' value='Go' style='display:none'></form>",b"https://example.test/",&[]);
    let c3_submit_ok=p.form.ready&&!p.blocks[..p.count].iter().any(|b|b.kind==4);
    let c3_js_src=b"<h1 id='t'>Before</h1><script>const step=(name,f)=>{try{f()}catch(e){document.getElementById('t').textContent='FAIL '+name+' '+(e&&e.message);throw e;}};step('storage',()=>{localStorage.setItem('k','v');if(localStorage.getItem('k')!=='v')throw new Error('storage');sessionStorage.setItem('a','1');});step('history',()=>{history.pushState({x:1},'','/next');if(history.state.x!==1)throw new Error('history');});step('gcs',()=>{const cs=getComputedStyle(document.getElementById('t'));if(cs.display!=='block')throw new Error('gcs');});step('b64',()=>{if(atob(btoa('hi'))!=='hi')throw new Error('b64');});step('uuid',()=>{if(!crypto.randomUUID())throw new Error('uuid');});step('fd',()=>{const fd=new FormData();fd.append('q','x');if(fd.get('q')!=='x')throw new Error('fd');});step('headers',()=>{const h=new Headers({a:'1'});if(h.get('A')!=='1')throw new Error('headers');});step('req',()=>{const req=new Request('/api',{headers:{x:'1'}});if(req.url!=='/api')throw new Error('req');});step('mm',()=>{if(!matchMedia('(min-width: 600px) and (orientation: landscape)').matches)throw new Error('mm');});step('css',()=>{if(CSS.escape('a:b')!=='a\\\\:b')throw new Error('css '+CSS.escape('a:b'));});step('event',()=>{const el=document.getElementById('t');let heard=0;el.addEventListener('custom',()=>heard++);el.dispatchEvent(new CustomEvent('custom'));if(heard!==1)throw new Error('event');});document.getElementById('t').textContent='APIs OK';</script>";
    p.parse_at(c3_js_src,b"https://example.test/",&[]);
    let c3_js_ok=match p.run_js(c3_js_src,b"https://example.test/",2048,|_|None){
        Ok((r,_))=>r.errors==0&&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"APIs OK"),
        Err(_)=>false,
    };
    // Cycle 4: cookies/adblock, lockup extraction, POST form + hidden
    // fields, positioning offsets/z, grid auto-fill, aspect-ratio,
    // cosmetic ad hiding, fetch POST queue shape.
    let c4_cookie_ok=crate::cookies::self_test();
    let yt_lockup=b"<html><body><script>var ytInitialData={\"contents\":[{\"lockupViewModel\":{\"contentId\":\"abcdefghijk\",\"contentImage\":{\"thumbnailViewModel\":{\"image\":{\"sources\":[{\"url\":\"https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg\"}]}}},\"metadata\":{\"lockupMetadataViewModel\":{\"title\":{\"content\":\"Lockup Video Title\"},\"metadata\":{\"contentMetadataViewModel\":{\"metadataRows\":[{\"metadataParts\":[{\"text\":{\"content\":\"1.2M views\"}}]}]}}}}}}]};</script></body></html>";
    p.parse_at(yt_lockup,b"https://www.youtube.com/",&[]);
    let c4_lockup_ok=p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Lockup Video Title")
        &&p.image_urls[..p.image_count].iter().any(|l|l.url[..l.len].windows(13).any(|w|w==b"mqdefault.jpg"));
    p.parse_at(b"<form method='post' action='/login'><input type='hidden' name='csrf' value='tok123'><input type='email' name='user' value='a@b.c'><input type='submit' value='Sign in'></form>",b"https://example.test/",&[]);
    let c4_form_ok=p.form.ready&&p.form.post&&p.form.hidden_count==1
        &&p.form.body()==b"csrf=tok123&user=a%40b.c";
    p.parse_at(b"<div style='position:absolute;left:20px;top:30px;z-index:5'>Overlay</div><p style='position:relative;left:4px'>Rel</p>",b"https://example.test/",&[]);
    let c4_pos_ok=p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Overlay"&&b.abs_pos&&b.pos_x==20&&b.pos_y==30&&b.z==5&&b.pos_flags==3)
        &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Rel"&&b.rel_pos);
    let c4_grid_ok=grid_tracks(b"repeat(auto-fill,minmax(200px,1fr))").is_some_and(|(n,_)|n==3);
    p.parse_at(b"<div style='aspect-ratio:16/9;width:320px'><img src='/t.jpg' alt='Thumb'></div>",b"https://example.test/",&[]);
    let c4_aspect_ok=p.blocks[..p.count].iter().any(|b|b.aspect_w==16&&b.aspect_h==9);
    p.parse_at(b"<div class='ad-slot'>Buy things</div><div class='header'>Site header</div><div id='sponsored-box'>Promo</div>",b"https://example.test/",&[]);
    let c4_cosmetic_ok=!p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Buy things"||trim(&b.buf[..b.len])==b"Promo")
        &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Site header");
    let c4_js_src=b"<h1 id='t'>Before</h1><script>document.cookie='a=1; Path=/';if(document.cookie.indexOf('a=1')<0)throw new Error('cookie');fetch('/api',{method:'POST',headers:{'Content-Type':'application/json','X-Test':'1'},body:JSON.stringify({q:1}),credentials:'include'}).then(r=>{if(r.status!==201)throw new Error('status');if(r.headers.get('x-reply')!=='yes')throw new Error('hdr');return r.text();}).then(t=>{document.getElementById('t').textContent='POST '+t;});</script>";
    p.parse_at(c4_js_src,b"https://example.test/",&[]);
    let c4_fetch_ok={
        let mut ok=false;
        if let Ok(Ok(mut pending))=p.begin_js(c4_js_src,b"https://example.test/",2048){
            loop{
                match p.step_js(&mut pending,c4_js_src,b"https://example.test/",2048,|_|None){
                    Ok(JsStep::Pending)=>{},
                    Ok(JsStep::AwaitingImages)=>pending.resume_after_images(),
                    Ok(JsStep::Done(r,Some(mut live)))=>{
                        let mut cookie_writes=0usize;
                        for _ in 0..4{
                            let _=p.dispatch_api(&mut live,b"https://example.test/",|req|{
                                if req.method==b"POST"&&req.body==b"{\"q\":1}"&&req.creds
                                    &&req.headers.iter().any(|(k,v)|k.eq_ignore_ascii_case(b"x-test")&&v==b"1"){
                                    Some((201,b"ok".to_vec(),alloc::vec![(b"x-reply".to_vec(),b"yes".to_vec())]))
                                }else{None}
                            },|_|cookie_writes+=1);
                        }
                        ok=r.errors==0&&cookie_writes>=1
                            &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"POST ok");
                        break;
                    },
                    _=>break,
                }
            }
        }
        ok
    };
    p.parse_at(b"<p>One</p><p>Two</p><p>Three</p>",b"https://example.test/",&[]);
    let c5_box_ok=p.rows(800)==3&&p.rows(800)==3&&p.content_height(800)>0
        &&{p.parse_at(b"<p>Only</p>",b"https://example.test/",&[]);p.rows(800)==1};
    let c5_live_src=b"<h1 id='t'>Hi</h1><script>const e=document.getElementById('t');e.style.display='none';e.style.fontSize='20px';e.style.fontWeight='bold';e.style.textAlign='center';setTimeout(()=>{e.style.display='block';},10);</script>";
    p.parse_at(c5_live_src,b"https://example.test/",&[]);
    let c5_live_ok=match p.run_js(c5_live_src,b"https://example.test/",2048,|_|None){
        Ok((r,Some(mut live)))=>{
            let hidden_first=p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Hi"&&b.hidden&&b.font_px==20&&b.align==1);
            let _=p.dispatch_timers(&mut live,100000);
            hidden_first&&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Hi"&&!b.hidden)
        },
        _=>false,
    };
    // Stage 4 streaming parse: a truncated document prefix parses to
    // paintable blocks and discovers subresources before the rest of
    // the body arrives; the full parse then supersedes it.
    let stream_src=b"<html><head><link rel='stylesheet' href='/s.css'><title>Stream</title></head><body><h1>First paint headline</h1><p>Above the fold text that arrives early in the document body.</p><img src='/hero.png' alt='Hero'>";
    p.parse_at(stream_src,b"https://example.test/",&[]);
    let c6_stream_ok=p.count>=2&&p.stylesheet_count==1&&p.image_count==1
        &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"First paint headline");
    // Pixel: long prose chunks at word boundaries, never mid-word.
    let mut prose=alloc::vec::Vec::new();prose.extend_from_slice(b"<p>");
    for _ in 0..12{prose.extend_from_slice(b"collaborated families ");}prose.extend_from_slice(b"</p>");
    p.parse_at(&prose,b"https://example.test/",&[]);
    let c6_word_ok=p.count>=2&&p.blocks[..p.count].iter().all(|b|{
        let t=trim(&b.buf[..b.len]);
        t.split(|c|*c==b' ').all(|w|w==b"collaborated"||w==b"families")
    });
    // Pixel: control height does not double-count vertical padding;
    // box-tree key changes when CSS geometry changes under same text.
    p.parse_at(b"<form action='/s'><input name='q' style='padding:20px 8px;font-size:16px'><input type='submit' value='Go' style='padding:20px'></form>",b"https://example.test/",&[]);
    let c6_control_ok=p.blocks[..p.count].iter().filter(|b|matches!(b.kind,3|4))
        .all(|b|Page::height(b)<=52)&&p.count>=2;
    p.parse_at(b"<p>Same text</p><p>Second</p>",b"https://example.test/",&[]);
    let hash_plain=p.box_hash();
    p.parse_at(b"<p style='font-size:28px;padding:12px'>Same text</p><p>Second</p>",b"https://example.test/",&[]);
    let c6_boxhash_ok=p.box_hash()!=hash_plain;
    // Pixel: example.com-shaped card (centred fixed-width div, h1+p+link).
    p.parse_at_width(b"<html><head><title>Example Domain</title><meta charset='utf-8'><meta name='viewport' content='width=device-width, initial-scale=1'><style>body{background-color:#f0f0f2;margin:0;padding:0;font-family:sans-serif}div{width:600px;margin:5em auto;padding:2em;background-color:#fdfdff;border-radius:0.5em;box-shadow:2px 3px 7px 2px rgba(0,0,0,0.02)}a:link,a:visited{color:#38488f;text-decoration:none}@media (max-width:700px){div{margin:0 auto;width:auto}}</style></head><body><div><h1>Example Domain</h1><p>This domain is for use in documentation examples.</p><p><a href='https://iana.org/domains/example'>More information...</a></p></div></body></html>",b"https://example.com/",&[],1231);
    let c6_card_ok=p.count>=3
        &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Example Domain")
        &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"More information...");
    // BBC Build369: streaming head-only prefix must not paint empty notice;
    // absolute card media stays in flow, only fixed paints in overlay.
    p.parse_at(b"<html><head><title>BBC</title><style>.x{color:red}</style></head>",b"https://www.bbc.co.uk/",&[]);
    let bbc369_stream_ok=p.empty_document&&p.count==0;
    p.parse_at(b"<style>.card{position:relative}.card img{position:absolute;left:0;top:0}.bar{position:fixed;left:0;top:0}</style><div class='bar'>Bar</div><div class='card'><img src='/hero.jpg' alt='Hero'></div>",b"https://www.bbc.co.uk/",&[]);
    let bbc369_pos_ok=p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Bar"&&b.fixed_pos)
        &&p.blocks[..p.count].iter().filter(|b|b.kind==2).all(|b|!b.fixed_pos);
    let c4_ok=c4_cookie_ok&&c4_lockup_ok&&c4_form_ok&&c4_pos_ok&&c4_grid_ok&&c4_aspect_ok&&c4_cosmetic_ok&&c4_fetch_ok;
    let bbc_ok=bbc_nav_ok&&bbc_at_ok&&bbc_hidden_ok&&bbc_height_ok&&bbc_srcset_ok&&bbc_flex_ok
        &&b2_trap_ok&&b2_contents_ok&&b2_block_a_ok&&b2_pack_ok&&b2_media_ok&&b2_selector_ok
        &&b3_nav_ok&&b3_media_ok&&b3_svg_ok&&b3_chrome_ok&&b4_size_ok&&b4_logo_ok&&b4_nav_ok&&b4_search_ok
        &&b5_line_ok&&b5_image_ok&&b5_control_ok&&b5_hidden_ok&&b5_banner_ok&&b5_flex_ok&&b5_grid_ok&&b5_govuk_ok
        &&c2_flex_ok&&c2_skip_ok&&c2_svg_ok&&c2_video_ok&&c2_yt_ok&&c2_js_ok
        &&c3_inline_ok&&c3_table_ok&&c3_flex_ok&&c3_container_ok&&c3_bg_ok&&c3_type_ok&&c3_submit_ok&&c3_js_ok&&c4_ok&&c5_box_ok&&c5_live_ok&&c6_stream_ok&&c6_word_ok&&c6_control_ok&&c6_boxhash_ok&&c6_card_ok&&bbc369_stream_ok&&bbc369_pos_ok;
    crate::serial::metric("H5K: BROWSER_BBC_LAYOUT_DETAIL=",(bbc_nav_ok as u64)|((bbc_at_ok as u64)<<1)|((bbc_hidden_ok as u64)<<2)|((bbc_height_ok as u64)<<3)|((bbc_srcset_ok as u64)<<4)|((bbc_flex_ok as u64)<<5)|((b2_trap_ok as u64)<<6)|((b2_contents_ok as u64)<<7)|((b2_block_a_ok as u64)<<8)|((b2_pack_ok as u64)<<9)|((b2_media_ok as u64)<<10)|((b2_selector_ok as u64)<<11)|((b3_nav_ok as u64)<<12)|((b3_media_ok as u64)<<13)|((b3_svg_ok as u64)<<14)|((b3_chrome_ok as u64)<<15)|((b4_size_ok as u64)<<16)|((b4_logo_ok as u64)<<17)|((b4_nav_ok as u64)<<18)|((b4_search_ok as u64)<<19)|((b5_line_ok as u64)<<20)|((b5_image_ok as u64)<<21)|((b5_control_ok as u64)<<22)|((b5_hidden_ok as u64)<<23)|((b5_banner_ok as u64)<<24)|((b5_flex_ok as u64)<<25)|((b5_grid_ok as u64)<<26)|((b5_govuk_ok as u64)<<27)|((c2_flex_ok as u64)<<28)|((c2_skip_ok as u64)<<29)|((c2_svg_ok as u64)<<30)|((c2_video_ok as u64)<<31)|((c2_yt_ok as u64)<<32)|((c2_js_ok as u64)<<33)|((c3_inline_ok as u64)<<34)|((c3_table_ok as u64)<<35)|((c3_flex_ok as u64)<<36)|((c3_container_ok as u64)<<37)|((c3_bg_ok as u64)<<38)|((c3_type_ok as u64)<<39)|((c3_submit_ok as u64)<<40)|((c3_js_ok as u64)<<41)|((c4_cookie_ok as u64)<<42)|((c4_lockup_ok as u64)<<43)|((c4_form_ok as u64)<<44)|((c4_pos_ok as u64)<<45)|((c4_grid_ok as u64)<<46)|((c4_aspect_ok as u64)<<47)|((c4_cosmetic_ok as u64)<<48)|((c4_fetch_ok as u64)<<49)|((c5_box_ok as u64)<<50)|((c5_live_ok as u64)<<51)|((c6_stream_ok as u64)<<52)|((c6_word_ok as u64)<<53)|((c6_control_ok as u64)<<54)|((c6_boxhash_ok as u64)<<55)|((c6_card_ok as u64)<<56)|((bbc369_stream_ok as u64)<<57)|((bbc369_pos_ok as u64)<<58));
    crate::serial::line(if bbc_ok{"H5K: BROWSER_BBC_LAYOUT_OK"}else{"H5K: BROWSER_BBC_LAYOUT_FAILED"});
    let hi5script_ok=hi5script_page_fixture(p)&&isolated_page_fixture(p);p.clear();
    // Pixel-exact burn-down: white-space:nowrap, symbol glyph mapping,
    // unmapped-glyph run collapse.
    p.parse_at("<p style='white-space:nowrap'>alpha beta gamma delta</p><p>up \u{25b2} down \u{25bc} \u{4e2d}\u{6587}\u{5b57} end</p>".as_bytes(),b"https://example.test/",&[]);
    let pixel_ok=p.blocks[..p.count].iter().any(|b|b.nowrap&&trim(&b.buf[..b.len])==b"alpha beta gamma delta")
        &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"up ^ down v \x01\x01\x01 end");
    // Stage 5 WebP: lossy, lossless, alpha-composited and large scaled
    // fixtures decode through the same load_image path as PNG/JPEG;
    // <picture> picks the first supported source type (webp over png,
    // avif skipped), and img srcset wins over src.
    p.parse_at(b"<picture><source type='image/avif' srcset='/a.avif'><source type='image/webp' srcset='/a.webp'><img src='/a.png' alt='A'></picture><img src='/b.png' srcset='/b.webp 480w' alt='B'><img src='/c.webp' alt='C'><img src='/d.webp' alt='D'>",b"https://example.test/",&[]);
    let webp_ok=p.image_count==4
        &&p.image_urls[0].url[..p.image_urls[0].len].ends_with(b"/a.webp")
        &&p.image_urls[1].url[..p.image_urls[1].len].ends_with(b"/b.webp")
        &&p.load_image(0,include_bytes!("../target/hi5-image/fixture-lossy.webp"))
        &&p.load_image(1,include_bytes!("../target/hi5-image/fixture-lossless.webp"))
        &&p.load_image(2,include_bytes!("../target/hi5-image/fixture-alpha.webp"))
        &&p.load_image(3,include_bytes!("../target/hi5-image/fixture-large.webp"))
        &&p.blocks[..p.count].iter().filter_map(Page::photo).filter(|v|v.w==16&&v.h==12).count()==3
        &&p.blocks[..p.count].iter().filter_map(Page::photo).any(|v|v.w==360&&v.h==270)
        &&!p.load_image(0,b"RIFFxxxxWEBPVP8 garbagegarbage");
    crate::serial::line(if webp_ok{"H5K: BROWSER_WEBP_OK"}else{"H5K: BROWSER_WEBP_FAILED"});
    // Stage 6 @font-face: synthetic sfnt/WOFF parse, cmap, glyf raster,
    // family resolution and source preference (see webfont::self_test).
    let webfont_ok=crate::webfont::self_test();
    crate::serial::line(if webfont_ok{"H5K: BROWSER_WEBFONT_OK"}else{"H5K: BROWSER_WEBFONT_FAILED"});
    // Pixel burn-down shapes: HN nav (14 inline blocks incl. separators)
    // packs on one row; a 100%x100% SVG search icon rasterises at
    // intrinsic size, not viewport-wide; a button-only grid track keeps
    // intrinsic width beside a growing input.
    p.parse_at(b"<table width='85%' bgcolor='#ff6600'><tr><td><b>Hacker News</b> <a href='/new'>new</a> | <a href='/past'>past</a> | <a href='/comments'>comments</a> | <a href='/ask'>ask</a> | <a href='/show'>show</a> | <a href='/jobs'>jobs</a> | <a href='/submit'>submit</a></td><td align='right'><a href='/login'>login</a></td></tr></table>",b"https://news.ycombinator.com/",&[]);
    let hn_ok={let(mut i,mut off)=(0,0);p.next_row(1231,&mut i,&mut off).is_some_and(|r|r.len>=2&&r.h<=40)};
    p.parse_at(b"<style>.go{width:50px;height:50px}.ic{position:absolute;width:100%;height:100%}</style><form action='/search'><button class='go' type='submit'><svg class='ic' viewBox='0 0 36 36'><circle cx='14' cy='14' r='10' fill='#ffffff'/></svg>Search</button></form>",b"https://www.gov.uk/",&[]);
    let govuk_ok=p.blocks[..p.count].iter().filter_map(Page::photo).all(|v|v.w<=64&&v.h<=64);
    p.parse_at_width(b"<style>.wrap{display:grid;grid-template-columns:1fr auto}.q{width:100%}</style><form class='wrap' action='/search'><input class='q' name='search' placeholder='Search Wikipedia'><button type='submit'>Search</button></form>",b"https://en.wikipedia.org/",&[],600);
    let wiki_ok={let(mut i,mut off)=(0,0);p.next_row(600,&mut i,&mut off).is_some_and(|r|r.len==2&&r.cells[1].w<=140&&r.cells[0].w>r.cells[1].w)};
    let pixel_targets_ok=hn_ok&&govuk_ok&&wiki_ok;
    crate::serial::line(if pixel_targets_ok{"H5K: BROWSER_PIXEL_TARGETS_OK"}else{"H5K: BROWSER_PIXEL_TARGETS_FAILED"});

    // Stages 7-10 fixtures: canvas parse+raster, media element
    // recording, CSP meta/mixed-content, worker+websocket+media JS
    // through the real channel dispatch.
    p.parse_at(b"<canvas id='cv' width='200' height='100' aria-label='Chart'></canvas><video src='/v.mp4' poster='/p.jpg' width='320' height='180'></video><audio src='/a.mp3'></audio><p>After</p>",b"https://example.test/",&[]);
    let s7_parse_ok=p.canvas_count==1&&p.media_count==2
        &&p.blocks[..p.count].iter().any(|b|b.canvas&&b.image>0)
        &&p.blocks[..p.count].iter().any(|b|b.video&&b.media>0)
        &&&p.media_urls[0].url[..p.media_urls[0].len]==b"https://example.test/v.mp4";
    let s7_raster_ok={
        let ops=jval_parse(br#"[["fr",0,0,100,50,[255,0,0,255],1],["pa",[[[10,10],[40,10],[25,40]]],[0,0,255,255],null,1,1,false],["tx",50,40,20,1,1,[0,0,0,255],1,"Hi"]]"#);
        ops.and_then(|o|canvas_rasterize(100,50,&o,[255,255,255]))
            .is_some_and(|(w,h,px)|w==100&&h==50&&px[0..3]==[255,0,0]
                &&px[(15*w+25)*3..(15*w+25)*3+3]==[0,0,255])
    };
    let s7_ok=s7_parse_ok&&s7_raster_ok;
    crate::serial::line(if s7_ok{"H5K: BROWSER_CANVAS_OK"}else{"H5K: BROWSER_CANVAS_FAILED"});
    p.parse_at(b"<html><head><meta http-equiv='Content-Security-Policy' content=\"img-src 'none'; style-src 'self'\"></head><body><img src='/x.png' alt='X'><link rel='stylesheet' href='https://cdn.example.test/s.css'><p>Text</p></body></html>",b"https://example.test/",&[]);
    let s10_csp_ok=p.image_count==0&&p.stylesheet_count==0&&p.csp_blocked>=2;
    p.parse_at(b"<img src='http://example.test/x.png' alt='X'><script src='http://example.test/x.js'></script>",b"https://example.test/",&[]);
    let s10_mixed_ok=p.image_count==1
        &&&p.image_urls[0].url[..p.image_urls[0].len]==b"https://example.test/x.png"
        &&external_script_urls(b"<script src='http://example.test/x.js'></script>",b"https://example.test/").is_empty();
    clear_header_policy();
    set_header_policy(b"default-src 'self'; img-src https://cdn.example.test");
    p.parse_at(b"<img src='https://cdn.example.test/a.png' alt='A'><img src='https://other.example.test/b.png' alt='B'>",b"https://example.test/",&[]);
    let s10_header_ok=p.image_count==1
        &&&p.image_urls[0].url[..p.image_urls[0].len]==b"https://cdn.example.test/a.png";
    clear_header_policy();
    let s10_ok=s10_csp_ok&&s10_mixed_ok&&s10_header_ok;
    crate::serial::line(if s10_ok{"H5K: BROWSER_CSP_OK"}else{"H5K: BROWSER_CSP_FAILED"});
    if !s10_ok{crate::serial::metric("H5K: BROWSER_CSP_DETAIL=",(s10_csp_ok as u64)|((s10_mixed_ok as u64)<<1)|((s10_header_ok as u64)<<2)|((p.image_count as u64)<<8)|((p.csp_blocked as u64)<<16));}
    let s8_src=b"<h1 id='t'>Before</h1><video id='v'></video><script>const w=new Worker(URL.createObjectURL(new Blob(['onmessage=function(e){postMessage(e.data*2)};'])));w.onmessage=e=>{document.getElementById('t').textContent='Worker '+e.data;};w.postMessage(21);const ws=new WebSocket('wss://example.test/socket',['chat']);ws.onopen=()=>{ws.send('ping');};ws.onmessage=e=>{document.getElementById('t').textContent+=' WS '+e.data;};const v=document.getElementById('v');if(v.canPlayType('video/mp4; codecs=\"avc1.640028\"')!=='')throw new Error('canplay avc');if(v.canPlayType('video/mp4; codecs=\"jpeg\"')!=='probably')throw new Error('canplay jpeg');</script>";
    p.parse_at(s8_src,b"https://example.test/",&[]);
    let s8_ok=match p.run_js(s8_src,b"https://example.test/",2048,|_|None){
        Ok((r,Some(mut live)))=>{
            let mut ws_sent=false;
            let mut ws_id=0u64;
            for _ in 0..4{
                let _=p.dispatch_channels(&mut live,b"https://example.test/",|_|None,|cmd|{
                    match cmd{
                        WsCmd::Connect{id,..}=>{ws_id=id;WsEvent::Open(b"chat".to_vec())}
                        WsCmd::Send{data,..}=>{ws_sent=data==b"ping";WsEvent::None}
                        WsCmd::Poll{..}=>{
                            if ws_sent{
                                ws_sent=false;
                                let mut out=ws_id.to_le_bytes().to_vec();
                                out.extend_from_slice(b"pong");
                                WsEvent::Message(out,false)
                            }else{WsEvent::None}
                        }
                        WsCmd::Close{..}=>WsEvent::None,
                    }
                });
            }
            let worker_text=p.blocks[..p.count].iter().any(|b|b.buf[..b.len].windows(9).any(|w|w==b"Worker 42"));
            let ws_text=p.blocks[..p.count].iter().any(|b|b.buf[..b.len].windows(7).any(|w|w==b"WS pong"));
            crate::serial::metric("H5K: BROWSER_WORKER_WS_DETAIL=",
                (r.errors as u64)|((worker_text as u64)<<8)|((ws_text as u64)<<9)|((r.executed as u64)<<16));
            r.errors==0&&worker_text&&ws_text
        },
        _=>false,
    };
    crate::serial::line(if s8_ok{"H5K: BROWSER_WORKER_WS_OK"}else{"H5K: BROWSER_WORKER_WS_FAILED"});
    // Stage 9: MJPEG MP4 through media_load paints a frame and
    // reports metadata; H.264 metadata is honest (not renderable).
    let s9_src=b"<video id='v' src='/clip.mp4' width='320' height='180'></video><p id='t'>Before</p><script>const v=document.getElementById('v');v.addEventListener('loadedmetadata',()=>{document.getElementById('t').textContent='Meta '+v.videoWidth+'x'+v.videoHeight;});</script>";
    p.parse_at(s9_src,b"https://example.test/",&[]);
    let s9_ok=match p.run_js(s9_src,b"https://example.test/",2048,|_|None){
        Ok((r,Some(mut live)))=>{
            const PNG:&[u8]=&[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,2,0,0,0,2,8,2,0,0,0,253,212,154,115,0,0,0,22,73,68,65,84,120,156,99,20,50,9,99,96,96,96,98,96,96,96,96,96,0,0,7,54,0,160,178,172,219,124,0,0,0,0,73,69,78,68,174,66,96,130];
            let mp4=crate::webmedia::build_mjpeg_mp4(&[PNG,PNG],2,2,10);
            let changed=p.media_autoload(&mut live,b"https://example.test/",|_|Some(mp4.clone()));
            let _=p.dispatch_channels(&mut live,b"https://example.test/",|_|None,|_|WsEvent::None);
            r.errors==0&&changed>0
                &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Meta 2x2")
                &&p.blocks[..p.count].iter().any(|b|b.video&&Page::photo(b).is_some())
        },
        _=>false,
    };
    crate::serial::line(if s9_ok{"H5K: BROWSER_MEDIA_OK"}else{"H5K: BROWSER_MEDIA_FAILED"});

    // Pixel: inline punctuation hugs, prose link gaps are one
    // space, search input grows beside its button.
    p.parse_at(b"<p>Welcome to <a href='/wiki'>Wikipedia</a>, the <a href='/free'>free</a> encyclopedia.</p>",b"https://example.test/",&[]);
    let pixel_inline_ok={
        let(mut i,mut off)=(0,0);
        let mut ok=false;
        while let Some(r)=p.next_row(900,&mut i,&mut off){
            if r.len>=3{
                // Comma cell starts within 2px of the link cell end.
                for j in 1..r.len{
                    let b=&p.blocks[r.cells[j].index];
                    if trim(&b.buf[..b.len]).starts_with(b","){
                        ok=r.cells[j].x<=r.cells[j-1].x+r.cells[j-1].w+2;
                    }
                }
            }
        }
        ok
    };
    p.parse_at_width(b"<form action='/search' style='display:flex;gap:8px'><input name='q' placeholder='Search'><button type='submit'>Go</button></form>",b"https://example.test/",&[],900);
    let pixel_search_ok={
        let(mut i,mut off)=(0,0);
        p.next_row(900,&mut i,&mut off).is_some_and(|r|
            r.len==2&&r.cells[0].w>600&&r.cells[1].x+r.cells[1].w<=900)
    };
    // Pixel3: margin longhand centring, body inset, float-right cluster,
    // heading UA size + 4rem hero, search button/icon overlay geometry,
    // sprite background-position, SVG class fill, HN anc band span.
p.parse_at_width(b"<style>.wrap{max-width:960px;margin-right:auto;margin-left:auto}h1{font-size:4rem}</style><div class='wrap'><h1>Hero</h1><p>Body text</p></div>",b"https://www.gov.uk/",&[],1219);
    let p3_center={let(mut i,mut off)=(0,0);p.next_row(1219,&mut i,&mut off).is_some_and(|r|r.cells[0].x>=120&&r.cells[0].x<=140&&r.cells[0].w<=960)}
        &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Hero"&&b.font_px==64);
    p.parse_at(b"<html><head><style>body{font:16px/1.6 system-ui;max-width:26em;margin:auto;padding:25vh 2em 2em;text-align:center}</style></head><body><p>Centred</p></body></html>",b"https://example.com/",&[]);
    let p3_body_dbg=(p.inset_x,p.inset_top,p.count);let p3_body=p.inset_x==32&&p.inset_top>=96&&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Centred"&&b.font_px==16&&b.line_h_pct==160);
    p.parse_at(b"<body><center><table width='85%' bgcolor='#f6f6ef'><tr><td bgcolor='#ff6600'><a href='/'>Hacker News</a></td><td align='right'><a href='/login'>login</a></td></tr></table></center></body>",b"https://news.ycombinator.com/",&[]);
    let p3_hn=p.inset_x==8&&p.blocks[..p.count].iter().any(|b|b.anc_bg==Some([255,102,0])&&b.anc_w>800&&b.anc_center);
    p.parse_at_width(b"<div><a href='/'>Logo</a> <span style='float:right'><a href='/donate'>Donate</a> <a href='/login'>Log in</a></span></div>",b"https://en.wikipedia.org/",&[],1000);
    let p3_float={let(mut i,mut off)=(0,0);let mut ok=false;
        while let Some(r)=p.next_row(1000,&mut i,&mut off){
            if r.len>=3{let last=r.cells[r.len-1];ok=last.x+last.w>900&&r.cells[0].x<60;}
        }ok};
    p.parse_at_width(b"<style>.go{width:50px;height:50px;text-indent:-5000px}.ic{position:absolute;width:100%;height:100%}</style><form action='/search' style='display:flex'><input name='q'><button class='go' type='submit'>Search<svg class='ic' viewBox='0 0 36 36'><circle cx='14' cy='14' r='10' fill='#1d70b8'/></svg></button></form>",b"https://www.gov.uk/",&[],900);
    let p3_search=p.blocks[..p.count].iter().find(|b|b.kind==4).is_some_and(|b|Page::height(b)==50&&Page::intrinsic_width(b,900)==50)
        &&p.blocks[..p.count].iter().any(|b|b.kind==4&&b.image>0&&Page::photo(b).is_some());
    p.parse_at(b"<style>.ic{display:inline-block;width:20px;height:20px;background-image:url('/sprite.png');background-position:-40px -60px}.top_l{fill:#f25022}.top_r{fill:#7fba00}</style><p><span class='ic'></span>Label</p><svg viewBox='0 0 24 24' width='24' height='24'><path class='top_l' d='M0 0h11v11H0z'/><path class='top_r' d='M12 0h12v11H12z'/></svg>",b"https://www.bing.com/",&[]);
    let p3_sprite=p.image_count>=2&&p.blocks[..p.count].iter().any(|b|b.kind==2&&b.bg_pos_x==-40&&b.bg_pos_y==-60&&b.width_px==20)
        &&p.blocks[..p.count].iter().filter_map(Page::photo).any(|v|v.w==24&&v.bytes[0..3]==[242,80,34]);
    p.parse_at(b"<h1>One</h1><h2>Two</h2><h3>Three</h3>",b"https://example.test/",&[]);
    let p3_head=p.blocks[..p.count].iter().filter(|b|b.kind==1).map(|b|b.font_px).collect::<alloc::vec::Vec<_>>()==alloc::vec![32,24,19];
    // Pixel4: containing-block offsets (nested-table 85% cap, GOV.UK
    // flex header logo-left/menu-right + 66% search column, Wikipedia
    // grid-template container, Bing centred search), tofu glyphs.
    {
        // Tall like real HN so the single-item surfacing path (not the
        // card fallback) forms the nav row at top level.
        let mut src=alloc::vec::Vec::new();
        src.extend_from_slice(b"<body><center><table id='hnmain' width='85%' bgcolor='#f6f6ef'><tr><td bgcolor='#ff6600'><table width='100%'><tr><td style='width:18px'>Y</td><td><a href='/'>Hacker News</a> <a href='/new'>new</a></td><td align='right'><a href='/login'>login</a></td></tr></table></td></tr><tr><td><table>");
        for n in 0..30{src.extend_from_slice(b"<tr><td>1.</td><td><a href='/s'>Story title here</a></td></tr>");}
        src.extend_from_slice(b"</table></td></tr></table></center></body>");
        p.parse_at_width(&src,b"https://news.ycombinator.com/",b".rotate180{-ms-filter:\"progid:DXImageTransform.Microsoft.Matrix(M11=-1, sizingMethod='auto expand')\"} @media only screen\nand (min-width : 300px)\nand (max-width : 750px) {#hnmain { width: 100%; min-width: 0; } body { padding: 0; margin: 0; width: 100%; }}",1219);
    }
    let mut p4_hn_dbg=0u64;
    let p4_hn={let(mut i,mut off)=(0,0);let mut ok=false;
        while let Some(r)=p.next_row(1203,&mut i,&mut off){
            // First row is the outer-table card: x at the centred 85%
            // offset, width capped at 85% (nested inner table at
            // width:100% inherits the cap), not full viewport width.
            if r.cells[0].index==0{
                p4_hn_dbg=(r.cells[0].x as u64)|(((r.cells[0].x+r.cells[0].w) as u64)<<16)|((r.len as u64)<<32);
                ok=r.cells[0].x>=70&&r.cells[0].x<=110&&r.cells[0].w>=1000&&r.cells[0].w<=1070;
            }
            // Story rows below the card must also sit at the centred
            // offset (real HN beige band was full-width: <center>
            // offset was not propagated to the table subtree).
            if trim(&p.blocks[r.cells[0].index].buf[..p.blocks[r.cells[0].index].len])==b"1."{
                ok=ok&&r.cells[0].x>=70&&r.cells[0].x<=110;
            }
        }ok};
    if let Some(b)=p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"login"){p4_hn_dbg|=((b.off_x as u64)<<40)|((b.cont_w as u64)<<52);}
    p.parse_at_width(b"<style>.wrap{max-width:960px;margin:0 auto}.nav{display:flex;flex-wrap:wrap}.logo{flex-grow:1}@media(min-width:20em){.search{box-sizing:border-box;width:100%;padding:0 15px}@media(min-width:40.0625em){.search{width:66.6666666667%;float:left}}}</style><div class='wrap'><nav class='nav'><div class='logo'><a href='/'>GOV.UK</a></div><div><button>Menu</button></div></nav><div class='search'><form style='display:flex'><input name='q' placeholder='Search'><button type='submit'>Go</button></form></div></div>",b"https://www.gov.uk/",&[],1219);
    let p4_gov={let(mut i,mut off)=(0,0);let mut logo_ok=false;let mut search_ok=false;
        while let Some(r)=p.next_row(1219,&mut i,&mut off){
            for j in 0..r.len{let b=&p.blocks[r.cells[j].index];let t=trim(&b.buf[..b.len]);
                if t==b"GOV.UK"{logo_ok=r.cells[j].x>=120&&r.cells[j].x<=145;}
                if t==b"Menu"{logo_ok=logo_ok&&r.cells[j].x+r.cells[j].w>=1040;}
                if b.kind==3{search_ok=r.cells[j].x>=135&&r.cells[j].x<=160&&r.cells[j].w>=520&&r.cells[j].w<=600;}
            }
        }logo_ok&&search_ok};
    p.parse_at_width(b"<style>.inner{display:grid;column-gap:24px;grid-template:min-content 1fr min-content / 12.25rem minmax(0,1fr)}.hdr{display:grid;column-gap:24px;grid-template:auto / 15.5rem minmax(0,1fr)}</style><header class='hdr'><div><a href='/'>Wikipedia</a></div><div><a href='/login'>Log in</a></div></header><div class='inner'><div>Sidebar links</div><div>Article content column text</div></div>",b"https://en.wikipedia.org/",&[],1219);
    let p4_wiki={let(mut i,mut off)=(0,0);let mut hdr_ok=false;let mut grid_ok=false;
        while let Some(r)=p.next_row(1219,&mut i,&mut off){
            if r.len>=2{
                let texts:alloc::vec::Vec<&[u8]>=(0..r.len).map(|j|trim(&p.blocks[r.cells[j].index].buf[..p.blocks[r.cells[j].index].len])).collect();
                if texts.iter().any(|t|*t==b"Wikipedia"){hdr_ok=r.cells[1].x>=240&&r.cells[1].x<=290;}
                if texts.iter().any(|t|t.starts_with(b"Sidebar")){grid_ok=r.cells[0].w>=180&&r.cells[0].w<=215&&r.cells[1].x>=210&&r.cells[1].x<=235&&r.cells[1].w>800;}
            }
        }hdr_ok&&grid_ok};
    p.parse_at_width(b"<style>.sbox{width:62.4%;min-width:580px;max-width:596px;position:fixed;top:20%}.centralized{left:0;right:0;margin:0 auto}form{display:inline-flex;width:100%}</style><div class='sbox centralized'><form action='/search'><input name='q' placeholder='Search the web'><button type='submit'>Go</button></form></div>",b"https://www.bing.com/",&[],1219);
    let p4_bing={let(mut i,mut off)=(0,0);let mut ok=false;
        while let Some(r)=p.next_row(1219,&mut i,&mut off){
            for j in 0..r.len{if p.blocks[r.cells[j].index].kind==3{
                ok=r.cells[j].x>=290&&r.cells[j].x<=340&&r.cells[j].x+r.cells[j].w<=920;
            }}
        }ok};
    p.parse_at("<p>\u{5b66}\u{4e60} \u{627}\u{644}\u{639}\u{631}\u{628}\u{64a}\u{629}</p>".as_bytes(),b"https://example.com/",&[]);
    let p4_tofu=p.blocks[..p.count].iter().any(|b|b.buf[..b.len].contains(&1)&&b.buf[..b.len].contains(&2)&&!b.buf[..b.len].contains(&b'?'));
    let pixel4_ok=p4_hn&&p4_gov&&p4_wiki&&p4_bing&&p4_tofu;
    crate::serial::line(if pixel4_ok{"H5K: BROWSER_PIXEL4_OK"}else{"H5K: BROWSER_PIXEL4_FAILED"});
    if !pixel4_ok{crate::serial::metric("H5K: BROWSER_PIXEL4_DETAIL=",(p4_hn as u64)|((p4_gov as u64)<<1)|((p4_wiki as u64)<<2)|((p4_bing as u64)<<3)|((p4_tofu as u64)<<4));crate::serial::metric("H5K: BROWSER_PIXEL4_HN_GEOM=",p4_hn_dbg);}
    // Pixel5: real-page isolations. HN #hnmain{min-width:796px} in a
    // separate rule must not erase width=85% (min-width shared the
    // WIDTH declared bit and merge zeroed width_pct: beige/orange
    // bands went full-bleed, login at the viewport edge). GOV.UK
    // masthead band must stay full-bleed around the 66% search
    // column (inherited-bg column bounded anc_w: white hero notch).
    // Wikipedia checked-toggle sidebar + gradient body anc. Bing
    // scope gaps + search containing block. Example JS fragment
    // paragraphs + heading insertion order.
    {
        let mut src=alloc::vec::Vec::new();
        src.extend_from_slice(b"<html><head><link rel='stylesheet' href='news.css'></head><body><center><table id='hnmain' border='0' cellpadding='0' cellspacing='0' width='85%' bgcolor='#f6f6ef'><tr><td bgcolor='#ff6600'><table border='0' cellpadding='0' cellspacing='0' width='100%' style='padding:2px'><tr><td style='width:18px;padding-right:4px'>Y</td><td style='line-height:12pt;height:10px'><span class='pagetop'><b class='hnname'><a href='news'>Hacker News</a></b> <a href='newest'>new</a> | <a href='front'>past</a></span></td><td style='text-align:right;padding-right:4px'><span class='pagetop'><a href='login'>login</a></span></td></tr></table></td></tr><tr><td><table border='0' cellpadding='0' cellspacing='0' class='itemlist'>");
        for n in 0..30{src.extend_from_slice(b"<tr class='athing'><td align='right' valign='top' class='title'><span class='rank'>1.</span></td><td valign='top' class='votelinks'></td><td class='title'><span class='titleline'><a href='/s'>Story title here</a></span></td></tr>");}
        src.extend_from_slice(b"</table></td></tr></table></center></body></html>");
        p.parse_at_width(&src,b"https://news.ycombinator.com/",b"body{font-size:10pt;color:#828282}td{font-size:10pt;color:#828282}.pagetop{font-size:10pt;color:#222222;line-height:12px}.hnname{margin-left:1px;margin-right:5px}#hnmain{min-width:796px}@media only screen and (min-width:300px) and (max-width:750px){#hnmain{width:100%;min-width:0}body{padding:0;margin:0;width:100%}}",1215);
    }
    let p5_hn=p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"login")
        .is_some_and(|b|b.cont_w>=1000&&b.cont_w<=1070&&b.off_x>=70&&b.off_x<=110&&b.anc_w>=1000&&b.anc_w<=1070)
        &&p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"1.")
            .is_some_and(|b|b.off_x>=70&&b.off_x<=110);
    p.parse_at_width(b"<style>.mast{background:#1d70b8}.wrap{max-width:960px;margin:0 auto}.search{width:66.6666%;float:left}.go{width:50px;height:50px;text-indent:-5000px;background:#1d70b8}</style><div class='mast'><div class='wrap'><h1>The best place</h1><div class='search'><label>Search</label><form style='display:flex' action='/search'><input name='q' placeholder='Search'><button class='go' type='submit'>Search</button></form></div></div></div>",b"https://www.gov.uk/",&[],1215);
    let p5_gov=p.blocks[..p.count].iter().find(|b|b.kind==3).is_some_and(|b|b.anc_bg==Some([0x1d,0x70,0xb8])&&b.anc_w==0)
        &&p.blocks[..p.count].iter().find(|b|b.kind==4).is_some_and(|b|b.anc_w==0&&Page::intrinsic_width(b,1215)==50);
    p.parse_at_width(b"<style>.side{display:none}#tog:checked~.wrap .side{display:block}.body{background:linear-gradient(#d8d8d8,#ffffff)}</style><input type='checkbox' id='tog' checked><div class='wrap'><nav class='side'><a href='/'>Main Page</a> <a href='/c'>Contents</a></nav><div class='body'><p>Welcome to Wikipedia</p></div></div>",b"https://en.wikipedia.org/",&[],1215);
    let p5_wiki=p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Main Page"&&!b.hidden)
        &&p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"Welcome to Wikipedia")
            .is_some_and(|b|b.anc_bg!=Some([216,216,216]));
    p.parse_at_width(b"<style>.scopes{display:flex;list-style:none}.sbox{width:62.4%;min-width:580px;max-width:596px;margin:0 auto}form{display:flex;width:100%}</style><ul class='scopes'><li><a href='/i'>Images</a></li><li><a href='/v'>Videos</a></li><li><a href='/s'>Shopping</a></li></ul><a href='/add'>+</a><div class='sbox'><form action='/search'><input name='q' placeholder='Search the web'><button type='submit'>Go</button></form></div><footer><a href='/p'>Privacy</a> <a href='/t'>Terms</a></footer>",b"https://www.bing.com/",&[],1215);
    let (p5_bing,p5_bing_dbg)={
        let(mut i,mut off)=(0,0);let mut nav_gap_ok=false;let mut search_ok=false;
        while let Some(r)=p.next_row(1215,&mut i,&mut off){
            let texts:alloc::vec::Vec<&[u8]>=(0..r.len).map(|j|trim(&p.blocks[r.cells[j].index].buf[..p.blocks[r.cells[j].index].len])).collect();
            if texts.iter().any(|t|*t==b"Images")&&texts.iter().any(|t|*t==b"Videos"){
                if let (Some(a),Some(b))=(texts.iter().position(|t|*t==b"Images"),texts.iter().position(|t|*t==b"Videos")){
                    nav_gap_ok=r.cells[b].x>=r.cells[a].x+r.cells[a].w+8;
                }
            }
            for j in 0..r.len{if p.blocks[r.cells[j].index].kind==3{
                search_ok=r.cells[j].x>=280&&r.cells[j].x<=350&&r.cells[j].w>=450&&r.cells[j].w<=570;
            }}
        }
        let footer_ok=p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Privacy");
        (nav_gap_ok&&search_ok&&footer_ok,(nav_gap_ok as u64)|((search_ok as u64)<<1)|((footer_ok as u64)<<2))
    };
    let p5_example={
        let src=b"<html><head><style>body{font:16px/1.6 system-ui;max-width:26em;margin:auto;padding:25vh 2em 2em;text-align:center}</style></head><body><p>This domain is for use in documentation examples.</p><script>var B=document.body;B.children[0].insertAdjacentHTML('afterend',\"<p lang='ar'>Arabic text here</p><p lang='fr'>French text here</p><p><a href='https://iana.org'>Learn more</a></p>\");B.insertAdjacentHTML('afterbegin','<h1>Example Domain</h1>');</script></body></html>";
        p.parse_at_width(src,b"https://example.com/",&[],1215);
        let ran=p.run_js(src,b"https://example.com/",2048,|_|None).is_ok();
        ran&&p.count>=5&&p.blocks[0].kind==1&&trim(&p.blocks[0].buf[..p.blocks[0].len])==b"Example Domain"
            &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"This domain is for use in documentation examples.")
            &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"French text here")
            &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"Learn more")
    };
    let pixel5_ok=p5_hn&&p5_gov&&p5_wiki&&p5_bing&&p5_example;
    crate::serial::line(if pixel5_ok{"H5K: BROWSER_PIXEL5_OK"}else{"H5K: BROWSER_PIXEL5_FAILED"});
    if !pixel5_ok{crate::serial::metric("H5K: BROWSER_PIXEL5_DETAIL=",(p5_hn as u64)|((p5_gov as u64)<<1)|((p5_wiki as u64)<<2)|((p5_bing as u64)<<3)|((p5_example as u64)<<4)|(p5_bing_dbg<<8));}
    // Pixel6: geometry instrumentation + attached search submit
    // (nav_gap must not detach input/button), HN name gap.
    p.parse_at_width(b"<style>.go{width:50px;height:50px;text-indent:-5000px}</style><form style='display:flex' action='/search'><input name='q'><button class='go' type='submit'>Search</button></form>",b"https://www.gov.uk/",&[],900);
    let p6_gov=p.blocks[..p.count].iter().find(|b|b.kind==3).is_some_and(|i|p.blocks[..p.count].iter().find(|b|b.kind==4).is_some_and(|b|b.cont_w==i.cont_w&&b.off_x==i.off_x&&Page::intrinsic_width(b,900)==50));
    p.parse_at_width(b"<style>.hnname{margin-right:5px}</style><div><span><b class='hnname'><a href='/'>Hacker News</a></b> <a href='/new'>new</a> | <a href='/past'>past</a></span></div>",b"https://news.ycombinator.com/",&[],900);
    let p6_hn=p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"Hacker News").is_some_and(|b|b.margin>=5)
        &&p.blocks[..p.count].iter().any(|b|trim(&b.buf[..b.len])==b"new");
    let pixel7_ok=grid_tracks(b"repeat(12,minmax(0,1fr))").is_some_and(|(n,_)|n==4)&&grid_tracks(b"repeat(6,1fr)").is_some_and(|(n,_)|n==4);let pixel6_ok=p6_gov&&p6_hn;
    // BBC373: 12-col card grid, headline-first DOM, media order,
    // tall cards side-by-side (200px row cap rejected them).
    p.parse_at_width(b"<style>.g{display:grid;grid-template-columns:repeat(12,minmax(0,1fr));gap:16px}.hero{grid-column:span 6}.card{grid-column:span 3}.m{order:1;aspect-ratio:16/9}.t{order:2}h2{font-size:20px}</style><ul class='g'><li class='hero'><a href='/a'><div class='t'><h2>Hero headline here</h2><p>Summary text</p></div><div class='m'><img alt='Hero image' width='640' height='360'></div></a></li><li class='card'><a href='/b'><div class='t'><h2>Second headline</h2></div><div class='m'><img alt='Second image' width='320' height='180'></div></a></li><li class='card'><a href='/c'><div class='t'><h2>Third headline</h2></div><div class='m'><img alt='Third image' width='320' height='180'></div></a></li></ul>",b"https://www.bbc.co.uk/",&[],1024);
    let pixel8_ok=p.count>=6&&p.blocks[0].kind==2&&p.rows(1024)==1;
    // BBC375: real-markup mirror — page wrapper grid, hashed classes,
    // display/template/order/span in SEPARATE rules (Emotion splits
    // them), @media rem breakpoints, card link flex-column with
    // media order before text, clamp() heading size.
    p.parse_at_width(b"<style>.css-a1{display:grid;grid-template-columns:1fr}.css-b2{display:grid;list-style:none}@media (min-width:37.5rem){.css-b2{grid-template-columns:repeat(12,minmax(0,1fr));gap:1rem}}.css-c3{grid-column:span 12}@media (min-width:63rem){.css-c3{grid-column:span 6}.css-d4{grid-column:span 3}}.css-e5{display:flex;flex-direction:column}.css-f6{order:2}.css-g7{order:1}h2{font-size:clamp(1.25rem,2vw,1.75rem)}</style><div class='css-a1'><section><h2>News headlines</h2><ul class='css-b2'><li class='css-c3'><div><a class='css-e5' href='/a'><div class='css-f6'><h2>Hero headline here</h2><p>Summary</p></div><div class='css-g7'><img alt='Hero' width='640' height='360'></div></a></div></li><li class='css-d4'><div><a class='css-e5' href='/b'><div class='css-f6'><h2>Second headline</h2></div><div class='css-g7'><img alt='Second' width='320' height='180'></div></a></div></li><li class='css-d4'><div><a class='css-e5' href='/c'><div class='css-f6'><h2>Third headline</h2></div><div class='css-g7'><img alt='Third' width='320' height='180'></div></a></div></li></ul></section></div>",b"https://www.bbc.co.uk/",&[],1219);
    let pixel9_ok=p.blocks[..p.count].iter().position(|b|b.kind==2).is_some_and(|i|i>0&&p.blocks[i-1].kind!=1||i==1)&&p.rows(1219)<=4&&p.blocks[..p.count].iter().any(|b|b.kind==1&&b.font_px>=20);
    crate::serial::line(if pixel9_ok{"H5K: BROWSER_PIXEL9_OK"}else{"H5K: BROWSER_PIXEL9_FAILED"});
    if !pixel9_ok{crate::serial::metric("H5K: BROWSER_PIXEL9_DETAIL=",(p.count as u64)|((p.rows(1219) as u64)<<16)|((p.blocks[..p.count].iter().find(|b|b.kind==2).map_or(0,|b|b.group_cols) as u64)<<32)|((p.blocks[..p.count].iter().filter(|b|b.kind==1).map(|b|b.font_px).max().unwrap_or(0) as u64)<<40));}
    // PIXEL10: Al Jazeera clip:rect(1px,1px,1px,1px) bypass links,
    // CBC left:-10000px with top in a SEPARATE rule, stacked 1-col
    // wrappers around a card grid, rule-cap layout prioritisation.
    p.parse_at_width(b"<style>.bypass{position:absolute;clip:rect(1px,1px,1px,1px)}.feed .links>a{position:absolute;left:-10000px}.feed .links.global>a{top:45px}.w1{display:grid;grid-template-columns:1fr}.w2{display:grid;grid-template-columns:1fr}.g{display:grid;grid-template-columns:1fr 1fr;gap:12px}</style><body class='feed'><nav class='bypass'><a href='#f'>Skip to Featured Content</a></nav><div class='links global'><a href='#c'>Skip to Main Content</a></div><div class='w1'><div class='w2'><ul class='g'><li><h2>Card one headline</h2></li><li><h2>Card two headline</h2></li></ul></div></div></body>",b"https://www.aljazeera.com/",&[],1219);
    let pixel10_skip=p.blocks[..p.count].iter().all(|b|!trim(&b.buf[..b.len]).starts_with(b"Skip to"));
    let pixel10_grid=p.rows(1219)<=2&&p.blocks[..p.count].iter().filter(|b|b.kind==1).count()>=2;
    let pixel10_cap={let mut out=[EMPTY_RULE;4];let mut n=0usize;let mut def:CssVec<CssVec<u8>>=CssVec::new();let mut def_bytes=0usize;let mut diag=[0usize;4];
        css_rules(b".a{color:#111111}.b{color:#222222}.c{font-weight:bold}.d{color:#333333}.g{display:grid;grid-template-columns:1fr 1fr}.s{position:absolute;left:-10000px}",&mut out,&mut n,1219,0,&mut def,&mut def_bytes,&mut diag);
        n==4&&out[..n].iter().any(|r|&r.selector[..r.len]==b".g")&&out[..n].iter().any(|r|&r.selector[..r.len]==b".s")};
    let pixel10_ok=pixel10_skip&&pixel10_grid&&pixel10_cap;
    crate::serial::line(if pixel10_ok{"H5K: BROWSER_PIXEL10_OK"}else{"H5K: BROWSER_PIXEL10_FAILED"});
    if !pixel10_ok{crate::serial::metric("H5K: BROWSER_PIXEL10_DETAIL=",(pixel10_skip as u64)|((pixel10_grid as u64)<<1)|((pixel10_cap as u64)<<2)|((p.count as u64)<<8)|((p.rows(1219) as u64)<<24));}
    // PIXEL11: real AJ/CBC/BBC card formation. CBC contentListCards
    // is flex-wrap with flex:270px cards (basis, not grow=270);
    // AJ three-col grid items use grid-column line ranges 1/7 and
    // 7/span 3; AJ dropdown hides via transform:scaleY(0).
    p.parse_at_width(b"<style>.cards{display:flex;flex-flow:wrap;gap:16px}.card{flex:270px}.card h3{font-size:18px}.sub{visibility:hidden;opacity:0;height:0;transform:scaleY(0)}</style><div class='cards'><article class='card'><img alt='One' width='320' height='180'><h3>First card headline text here</h3><p>Summary one</p></article><article class='card'><img alt='Two' width='320' height='180'><h3>Second card headline text</h3><p>Summary two</p></article><article class='card'><img alt='Three' width='320' height='180'><h3>Third card headline text</h3><p>Summary three</p></article><article class='card'><img alt='Four' width='320' height='180'><h3>Fourth card headline</h3><p>Summary four</p></article></div><ul class='sub'><li><a href='/x'>Middle East</a></li></ul>",b"https://www.cbc.ca/news",b"",1219);
    let pixel11_cbc={let(mut i,mut off)=(0,0);p.next_row(1219,&mut i,&mut off).is_some_and(|r|r.len>=3&&r.cells[1].x>r.cells[0].x+200)}
        &&p.blocks[..p.count].iter().all(|b|trim(&b.buf[..b.len])!=b"Middle East");
    p.parse_at_width(b"<style>.stories{display:grid;grid-template-columns:repeat(12,minmax(0,5fr));grid-column-gap:30px}.hero{grid-column:1/7;grid-row:1/-1}.rail{grid-column:7/span 3;grid-row:1/-1}.side{grid-column:10/span 3}</style><div class='stories'><article class='hero'><img alt='Hero' width='640' height='360'><h2>Hero headline</h2></article><section class='rail'><h3>Rail headline</h3><p>Rail summary</p></section><section class='side'><h3>Side headline</h3></section></div>",b"https://www.aljazeera.com/",b"",1219);
    let pixel11_aj={let(mut i,mut off)=(0,0);p.next_row(1219,&mut i,&mut off).is_some_and(|r|r.len>=2&&r.cells[0].w>r.cells[1].w+100)};
    let pixel11_ok=pixel11_cbc&&pixel11_aj;
    crate::serial::line(if pixel11_ok{"H5K: BROWSER_PIXEL11_OK"}else{"H5K: BROWSER_PIXEL11_FAILED"});
    if !pixel11_ok{crate::serial::metric("H5K: BROWSER_PIXEL11_DETAIL=",(pixel11_cbc as u64)|((pixel11_aj as u64)<<1)|((p.count as u64)<<8)|((p.rows(1219) as u64)<<24));}
    // PIXEL12: deep real-markup nesting. Page flex > section
    // grid(1fr) > div flex > ul flex-wrap cards > li > a flex-col.
    // Duplicate outer-group pushes used to exhaust GROUP_DEPTH
    // before the card container was recorded.
    p.parse_at_width(b"<style>.page{display:flex}.sec{display:grid;grid-template-columns:1fr}.wrap{display:flex}.cards{display:flex;flex-flow:wrap;gap:16px;list-style:none}.card{flex:270px}.card a{display:flex;flex-direction:column}</style><div class='page'><section class='sec'><div class='wrap'><ul class='cards'><li class='card'><a href='/1'><img alt='One' width='320' height='180'><h3>Deep card one headline</h3></a></li><li class='card'><a href='/2'><img alt='Two' width='320' height='180'><h3>Deep card two headline</h3></a></li><li class='card'><a href='/3'><img alt='Three' width='320' height='180'><h3>Deep card three headline</h3></a></li><li class='card'><a href='/4'><img alt='Four' width='320' height='180'><h3>Deep card four headline</h3></a></li></ul></div></section></div>",b"https://www.cbc.ca/news",b"",1219);
    let pixel12_ok={let(mut i,mut off)=(0,0);let mut found=false;while let Some(r)=p.next_row(1219,&mut i,&mut off){if r.len>=3&&r.cells[1].x>r.cells[0].x+200{found=true;break;}}found};
    crate::serial::line(if pixel12_ok{"H5K: BROWSER_PIXEL12_OK"}else{"H5K: BROWSER_PIXEL12_FAILED"});
    if !pixel12_ok{let b=p.blocks[0];crate::serial::metric("H5K: BROWSER_PIXEL12_DETAIL=",(p.count as u64)|((p.rows(1219) as u64)<<8)|((b.outer_len as u64)<<16)|((b.outer[0].cols as u64)<<20)|((b.outer[1].cols as u64)<<25)|((b.outer[2].cols as u64)<<30)|((b.outer[3].cols as u64)<<35)|((b.group_cols as u64)<<40)|((b.basis_px as u64)<<45));}
    // PIXEL13: real CBC/AJ card formation blockers.
    // (a) CBC cards are flex themselves with nested flex wrappers
    // (.card{display:flex;flex:270px} > .contentWrapper{display:flex}
    // > .card-content{display:flex;flex-direction:column}), inside a
    // flex-flow:wrap list; the headline block's basis_group pointed
    // at an inner container, so flex:270px never reached the row
    // former and cards stacked full-width.
    // (b) AJ ships an IE fallback that must NOT apply on desktop:
    // @media (-ms-high-contrast:none) and (min-width:992px)
    // {.container--grid .container__inner{display:block}} — unknown
    // media features were ignored when a width feature decided.
    // (c) flex-direction/flex-wrap and flex-grow/flex-basis split
    // across separate rules must merge, not overwrite each other.
    p.parse_at_width(b"<style>.feed .cards{display:flex;flex-flow:wrap}.feed .card{display:flex;flex:270px;margin:8px}.feed .card .wrap{display:flex;width:100%}.feed .card .content{display:flex;flex-direction:column}.feed .card .content{flex-wrap:wrap}.feed .card h3{flex-grow:1}.feed .card h3{font-size:18px}</style><body class='feed'><div class='cards'><a class='card' href='/1'><div class='wrap'><div class='content'><img alt='One' width='320' height='180'><h3>Nested card one headline</h3><p>Summary one text</p></div></div></a><a class='card' href='/2'><div class='wrap'><div class='content'><img alt='Two' width='320' height='180'><h3>Nested card two headline</h3><p>Summary two text</p></div></div></a><a class='card' href='/3'><div class='wrap'><div class='content'><img alt='Three' width='320' height='180'><h3>Nested card three headline</h3><p>Summary three text</p></div></div></a><a class='card' href='/4'><div class='wrap'><div class='content'><img alt='Four' width='320' height='180'><h3>Nested card four headline</h3><p>Summary four text</p></div></div></a></div></body>",b"https://www.cbc.ca/news",b"",1219);
    let pixel13_cbc={let(mut i,mut off)=(0,0);let mut found=false;while let Some(r)=p.next_row(1219,&mut i,&mut off){if r.len>=3&&r.cells[1].x>r.cells[0].x+200&&r.cells[0].w<420{found=true;break;}}found};
    p.parse_at_width(b"<style>.container--grid .container__inner{width:100%;display:grid;grid-gap:30px;grid-template-columns:repeat(12,minmax(0,5fr))}@media (-ms-high-contrast:none)and (min-width:992px),screen and (-ms-high-contrast:active)and (min-width:992px){.container--grid .container__inner{display:block}}.hero{grid-column:1/7}.rail{grid-column:7/span 3}.side{grid-column:10/span 3}</style><div class='container container--grid'><div class='container__inner'><article class='hero'><img alt='Hero' width='640' height='360'><h2>Hero headline here</h2></article><section class='rail'><h3>Rail headline</h3><p>Rail summary</p></section><section class='side'><h3>Side headline</h3></section></div></div>",b"https://www.aljazeera.com/",b"",1219);
    let pixel13_aj={let(mut i,mut off)=(0,0);p.next_row(1219,&mut i,&mut off).is_some_and(|r|r.len>=2&&r.cells[0].w>r.cells[1].w+100)}
        &&!media_applies(b"(-ms-high-contrast:none) and (min-width:992px)",1219)
        &&!media_applies(b"screen and (-webkit-min-device-pixel-ratio:0) and (min-resolution:0.001dpcm)",1219)
        &&media_applies(b"(min-width:992px) and (hover:hover) and (pointer:fine)",1219)
        &&!media_applies(b"(min-width:992px) and (pointer:coarse)",1219);
    let pixel13_ok=pixel13_cbc&&pixel13_aj;
    crate::serial::line(if pixel13_ok{"H5K: BROWSER_PIXEL13_OK"}else{"H5K: BROWSER_PIXEL13_FAILED"});
    if !pixel13_ok{crate::serial::metric("H5K: BROWSER_PIXEL13_DETAIL=",(pixel13_cbc as u64)|((pixel13_aj as u64)<<1)|((p.count as u64)<<8)|((p.rows(1219) as u64)<<24));}
    crate::serial::line(if pixel8_ok{"H5K: BROWSER_PIXEL8_OK"}else{"H5K: BROWSER_PIXEL8_FAILED"});
    if !pixel8_ok{crate::serial::metric("H5K: BROWSER_PIXEL8_DETAIL=",(p.count as u64)|((p.rows(1024) as u64)<<16)|((p.blocks[0].kind as u64)<<32)|((p.blocks[0].colspan as u64)<<40)|((p.blocks[0].group_cols as u64)<<48));}
    crate::serial::line(if pixel6_ok{"H5K: BROWSER_PIXEL6_OK"}else{"H5K: BROWSER_PIXEL6_FAILED"});
    if !pixel6_ok{crate::serial::metric("H5K: BROWSER_PIXEL6_DETAIL=",(p6_gov as u64)|((p6_hn as u64)<<1)|((p.count as u64)<<8)|((p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"Hacker News").map_or(0,|b|b.margin) as u64)<<16)|((p.blocks[..p.count].iter().find(|b|trim(&b.buf[..b.len])==b"new").map_or(0,|b|b.space_before as u8) as u64)<<24));}
    let pixel3_ok=p3_center&&p3_body&&p3_hn&&p3_float&&p3_search&&p3_sprite&&p3_head;
    crate::serial::line(if pixel3_ok{"H5K: BROWSER_PIXEL3_OK"}else{"H5K: BROWSER_PIXEL3_FAILED"});
    if !pixel3_ok{crate::serial::metric("H5K: BROWSER_PIXEL3_DETAIL=",(p3_center as u64)|((p3_body as u64)<<1)|((p3_hn as u64)<<2)|((p3_float as u64)<<3)|((p3_search as u64)<<4)|((p3_sprite as u64)<<5)|((p3_head as u64)<<6)|((p3_body_dbg.0 as u64)<<16)|((p3_body_dbg.1 as u64)<<24)|((p3_body_dbg.2 as u64)<<32));}
    let pixel2_ok=pixel_inline_ok&&pixel_search_ok;
    crate::serial::line(if pixel2_ok{"H5K: BROWSER_PIXEL_INLINE_OK"}else{"H5K: BROWSER_PIXEL_INLINE_FAILED"});
    if !pixel2_ok{crate::serial::metric("H5K: BROWSER_PIXEL_INLINE_DETAIL=",(pixel_inline_ok as u64)|((pixel_search_ok as u64)<<1));}
    crate::serial::metric("H5K: BROWSER_SELFTEST_DETAIL=",(nested_ok as u64)|((picture_ok as u64)<<1)|((pseudo_ok as u64)<<2)|((var_ok as u64)<<3)|((nav_ok as u64)<<4)|((typography_ok as u64)<<5)|((modern_grid_ok as u64)<<6)|((percentage_max_ok as u64)<<7)|((long_ok as u64)<<8)|((margin_ok as u64)<<9)|((expanded as u64)<<10)|((hi5script_ok as u64)<<11)|((images_ok as u64)<<12)|((lexical_ok as u64)<<13)|((modern_ok as u64)<<14)|((cascade_ok as u64)<<15)|((inline_ok as u64)<<16)|((flex_ok as u64)<<17)|((mixed_grid_ok as u64)<<18)|((media_ok as u64)<<19)|((tracks_ok as u64)<<20)|((ok as u64)<<21)|((css_ok as u64)<<22)|((form_ok as u64)<<23)|((result_ok as u64)<<24)|((interstitial_ok as u64)<<25)|((empty_ok as u64)<<26)|((layout_ok as u64)<<27)|((script_ok as u64)<<28)|((responsive_ok as u64)<<29)|((wide_ok as u64)<<30)|((box_ok as u64)<<31)|((child_ok as u64)<<32)|((grid_ok as u64)<<33)|((entity_ok as u64)<<34)|((rgb_ok as u64)<<35)|((coreweb::self_test() as u64)<<36)|((webp_ok as u64)<<37)|((webfont_ok as u64)<<38)|((pixel_targets_ok as u64)<<39)|((pixel_ok as u64)<<40)|((s7_ok as u64)<<41)|((s8_ok as u64)<<42)|((s9_ok as u64)<<43)|((s10_ok as u64)<<44)|((pixel2_ok as u64)<<45)|((pixel3_ok as u64)<<46)|((pixel4_ok as u64)<<47)|((pixel5_ok as u64)<<48)|((pixel6_ok as u64)<<49));
    bbc_ok&&nested_ok&&picture_ok&&pseudo_ok&&var_ok&&nav_ok&&typography_ok&&modern_grid_ok&&percentage_max_ok&&long_ok&&margin_ok&&expanded&&hi5script_ok&&images_ok&&lexical_ok&&modern_ok&&cascade_ok&&inline_ok&&flex_ok&&mixed_grid_ok&&media_ok&&tracks_ok&&ok&&css_ok&&form_ok&&result_ok&&interstitial_ok&&empty_ok&&layout_ok&&script_ok&&responsive_ok&&wide_ok&&box_ok&&child_ok&&grid_ok&&entity_ok&&rgb_ok&&coreweb::self_test()&&pixel_ok&&webp_ok&&webfont_ok&&pixel_targets_ok&&s7_ok&&s8_ok&&s9_ok&&s10_ok&&pixel2_ok&&pixel3_ok&&pixel4_ok&&pixel5_ok&&pixel6_ok&&pixel7_ok&&pixel8_ok&&pixel9_ok&&pixel10_ok&&pixel11_ok&&pixel12_ok&&pixel13_ok&&Bitmap::parse(b"BM").is_none()
}

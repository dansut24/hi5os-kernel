//! Hi5Desktop v0.3.4 — native software GUI; single foreground window.
use crate::{boot::Framebuffer,ui::{Canvas,Color},platform as p,services::{Files,Tasks},serial,disk::{Store,CAP,FILE_COUNT,NAMES}};
use core::ptr;
use crate::net::{Nic,MAX_RESPONSE};
use crate::ui::{Palette,palette,ACCENT as BLUE,TEAL};
const WHITE:Color=[255,255,255];const GOLD:Color=[234,178,66];
#[derive(Clone,Copy,PartialEq)]enum App{System,Files,Network,Terminal,Notepad,Browser,Sheet,Store,WinDemo,WinLive,WinCopied,Word,TaskManager,Office,Slides,Pdf,Native(u8)}
impl App{fn title(self)->&'static str{match self{Self::System=>"Settings",Self::Files=>"Hi5Explorer",Self::Network=>"Network",Self::Terminal=>"Terminal",Self::Notepad=>"Notepad",Self::Browser=>"Hi5Browser",Self::Sheet=>"Hi5Office | Hi5Sheet",Self::Store=>"Hi5Store",Self::WinDemo=>"Windows GUI test",Self::WinLive=>"7-Zip File Manager",Self::WinCopied=>"Windows application",Self::Word=>"Hi5Office | Hi5Word",Self::TaskManager=>"Hi5TaskManager",Self::Office=>"Hi5Office",Self::Slides=>"Hi5Office | Hi5Slides",Self::Pdf=>"Hi5Office | Hi5PDF",Self::Native(i)=>NATIVE_NAMES[i as usize]}}}
const APPS:[App;7]=[App::System,App::Files,App::Network,App::Terminal,App::Notepad,App::Browser,App::Word];
const LAUNCH:[App;9]=[App::Word,App::Sheet,App::Browser,App::Files,App::Notepad,App::Store,App::System,App::Network,App::Terminal];
const LABELS:[&str;9]=["Hi5Word","Hi5Sheet","Browser","Files","Notepad","Hi5Store","Settings","Network","Terminal"];
include!("native_apps.rs");
include!("archive_ui.rs");
const PINNED:[App;6]=[App::Files,App::Browser,App::Word,App::Sheet,App::Store,App::System];
fn pin_layout_test()->bool{let r=Rect{x:12,y:20,w:456,h:392};(0..9).all(|i|{let t=Ui::menu_tile(r,i);let p=Ui::menu_pin_rect(t);p.x>=t.x&&p.y>=t.y&&p.x+p.w<=t.x+t.w&&p.y+p.h<=t.y+t.h&&!p.hit(t.x+t.w/2,t.y+t.h/2)})&&(0..6).all(|i|{let s=Ui::pin_slot_rect(r,i);s.x>=r.x&&s.x+s.w<=r.x+r.w&&s.y+s.h<=Ui::pin_cancel_rect(r).y})}
const RAIL:[&str;7]=["Home","Hi5Central","Hi5Browser","Hi5Word","Hi5Sheet","Hi5Office","More Apps"];
const GLASS:Color=[7,31,51];const RIM:Color=[37,120,153];const SOFT:Color=[179,216,234];
const HI5_NAVY:Color=[7,38,54];const HI5_SURFACE:Color=[13,60,75];const HI5_MINT:Color=[55,229,208];const HI5_CORAL:Color=[255,135,118];const HI5_PALE:Color=[199,234,236];
fn start_tile(w:usize,i:usize)->(usize,usize){let unit=w.saturating_sub(70)/3;(12+i*unit,unit.saturating_sub(8))}
fn workspace_layout_test()->bool{[532usize,560,640,800,1024,1920].iter().all(|&w|{let(a,aw)=start_tile(w,0);let(b,bw)=start_tile(w,1);let(c,cw)=start_tile(w,2);aw>=140&&a+aw<=b&&b+bw<=c&&c+cw<=w-44})}
fn footer_height(h:usize)->usize{if h>=700{54}else{0}}
fn dock_top(h:usize)->usize{h.saturating_sub(footer_height(h)+60)}
fn date_text(t:u64)->[u8;10]{let mut days=t/86400;let mut year=1970u64;let leap=|y:u64|y%4==0&&(y%100!=0||y%400==0);while year<9999{let n=365+leap(year)as u64;if days<n{break;}days-=n;year+=1;}let mut month=1u64;for n in [31,28+leap(year)as u64,31,30,31,30,31,31,30,31,30,31]{if days<n{break;}days-=n;month+=1;}let day=(days+1).min(31);let dig=|v:u64|b'0'+(v%10)as u8;[dig(year/1000),dig(year/100),dig(year/10),dig(year),b'-',dig(month/10),dig(month),b'-',dig(day/10),dig(day)]}
fn app_label_matches(label:&str,q:&[u8])->bool{q.is_empty()||label.as_bytes().windows(q.len()).any(|w|w.eq_ignore_ascii_case(q))}
fn card_rect(w:usize,by:usize,i:usize)->Rect{let top=56;let avail=by.saturating_sub(top+8);let wide=w>=900&&by>=540;let width=if wide{310}else{(w/3).clamp(206,282)};let (start,end)=if wide{let boundaries=[0,3,7,10,12];(avail*boundaries[i]/12,avail*boundaries[i+1]/12)}else{(avail*i/4,avail*(i+1)/4)};Rect{x:w-width-12,y:top+start,w:width,h:end.saturating_sub(start+7)}}
fn cards_fit(w:usize,by:usize)->bool{w>=640&&by>=360}
pub fn shell_test()->bool{pin_layout_test()&&native_test()&&ribbon_layout_test()&&workspace_layout_test()&&[640usize,800,1024,1280,1920].iter().all(|&w|[420usize,480,606,660,966].iter().all(|&by|{let a=card_rect(w,by,0);let b=card_rect(w,by,3);a.x>=120&&a.x+a.w<=w&&b.y+b.h<=by&&(0..3).all(|i|{let a=card_rect(w,by,i);let b=card_rect(w,by,i+1);a.y+a.h<=b.y})}))&&[480usize,600,720,768,1080].iter().all(|&h|dock_top(h)+60+footer_height(h)==h)&&date_text(0)==*b"1970-01-01"&&date_text(951782400)==*b"2000-02-29"&&app_label_matches("Hi5Word",b"word")&&!app_label_matches("Hi5Word",b"slides")}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]struct Rect{x:usize,y:usize,w:usize,h:usize}
// Shared geometry for painting and hit testing at every supported width.
fn ribbon_command_rect(r:Rect,n:usize,i:usize)->Rect{
    let w=(r.w.saturating_sub(44)/n.max(1)).min(108);
    Rect{x:r.x+22+i*w,y:r.y+110,w:w.saturating_sub(2),h:62}
}
fn ribbon_layout_test()->bool{
    [532usize,560,640,800,1024,1440,1920].iter().all(|&w|{
        let r=Rect{x:10,y:20,w,h:365};
        [App::Word,App::Sheet,App::Slides,App::Pdf].iter().all(|&a|{
            Ui::ribbon_tabs(a).iter().enumerate().all(|(t,_)|{
                let cmds=Ui::ribbon_commands(a,t);
                !cmds.is_empty()&&cmds.iter().enumerate().all(|(i,(_,_,id))|{
                    let b=ribbon_command_rect(r,cmds.len(),i);
                    b.w>=45&&b.x>=r.x&&b.x+b.w<=r.x+r.w-14&&b.y+b.h<=r.y+172&&
                    (i==0||{let p=ribbon_command_rect(r,cmds.len(),i-1);p.x+p.w<=b.x})&&
                    !cmds[..i].iter().any(|c|c.2==*id)
                })
            })
        })
    })
}
#[derive(Clone,Copy)]struct Resize{old:Rect,x:usize,y:usize,edges:u8}
#[derive(Clone,Copy)]struct Motion{from:Rect,to:Rect,start:u64,last:Option<Rect>}
fn interpolate_rect(a:Rect,b:Rect,n:usize)->Rect{
    let f=|x:usize,y:usize|((x as i64+(y as i64-x as i64)*n.min(12)as i64/12).max(0))as usize;
    Rect{x:f(a.x,b.x),y:f(a.y,b.y),w:f(a.w,b.w),h:f(a.h,b.h)}
}
const LEFT:u8=1;const RIGHT:u8=2;const TOP:u8=4;const BOTTOM:u8=8;
fn office_app(a:App)->bool{matches!(a,App::Office|App::Word|App::Sheet|App::Slides|App::Pdf)}
// Window capabilities are style-driven, never executable-name-driven.
// WS_THICKFRAME, WS_SYSMENU, WS_MINIMIZEBOX and WS_MAXIMIZEBOX.
#[derive(Clone,Copy)]
struct GuestWindowPolicy{resize:bool,minimize:bool,maximize:bool,close:bool}
impl GuestWindowPolicy{
    fn from_style(style:u32)->Self{
        let system=style&0x00080000!=0;
        Self{resize:style&0x00040000!=0,minimize:system&&style&0x00020000!=0,maximize:system&&style&0x00010000!=0,close:system}
    }
    fn native()->Self{Self{resize:true,minimize:true,maximize:true,close:true}}
    fn snap(self)->bool{self.resize&&self.maximize}
    fn mask(self)->u64{self.resize as u64|((self.minimize as u64)<<1)|((self.maximize as u64)<<2)|((self.close as u64)<<3)}
}
fn copied_client_fit(sw:usize,sh:usize,aw:usize,ah:usize)->(usize,usize){if sw==0||sh==0||aw==0||ah==0{return (0,0);}let w=aw.min(ah.saturating_mul(sw)/sh).max(1);let h=(sh.saturating_mul(w)/sw).max(1).min(ah);(w,h)}
fn office_default(w:usize,h:usize)->Rect{let mw=560.min(w.saturating_sub(24));let mh=365.min(h.saturating_sub(12));let ww=(w*75/100).max(mw).min(w.saturating_sub(24));let hh=(h*80/100).max(mh).min(h.saturating_sub(12));Rect{x:(w-ww)/2,y:(h-hh)/2,w:ww,h:hh}}
// Browser first-open (batch 3, W1): maximised window with the Office
// default as the restore rect, so the first parse viewport is the full
// desktop width instead of a legacy/office width behind breakpoints.
fn browser_first_open(w:usize,bar_y:usize)->(Rect,Rect){(office_default(w,bar_y),Rect{x:6,y:6,w:w.saturating_sub(12),h:bar_y.saturating_sub(12)})}
fn minimum(w:usize,h:usize)->(usize,usize){(560.min(w.saturating_sub(108)),365.min(h.saturating_sub(12)))}
fn resize_rect(s:Resize,x:usize,y:usize,w:usize,h:usize)->Rect{
    let (mw,mh)=minimum(w,h);let dx=x as isize-s.x as isize;let dy=y as isize-s.y as isize;
    let r=s.old;let mut l=r.x;let mut t=r.y;let mut rr=r.x+r.w;let mut bb=r.y+r.h;
    if s.edges&LEFT!=0{l=(r.x as isize+dx).clamp(0,rr.saturating_sub(mw)as isize)as usize;}
    if s.edges&RIGHT!=0{rr=(rr as isize+dx).clamp((l+mw).min(w)as isize,w as isize)as usize;}
    if s.edges&TOP!=0{t=(r.y as isize+dy).clamp(0,bb.saturating_sub(mh)as isize)as usize;}
    if s.edges&BOTTOM!=0{bb=(bb as isize+dy).clamp((t+mh).min(h)as isize,h as isize)as usize;}
    Rect{x:l,y:t,w:rr-l,h:bb-t}
}
fn snap_rect(w:usize,h:usize,side:u8)->Option<Rect>{
    let (mw,mh)=minimum(w,h);let half=(w.saturating_sub(18))/2;let hh=h.saturating_sub(18)/2;
    let r=match side{0=>Rect{x:6,y:6,w:w-12,h:h-12},1=>Rect{x:6,y:6,w:half,h:h-12},2=>Rect{x:w-half-6,y:6,w:half,h:h-12},3..=6=>Rect{x:if side==3||side==5{6}else{w-half-6},y:if side<=4{6}else{h-hh-6},w:half,h:hh},_=>return None};
    (r.w>=mw&&r.h>=mh).then_some(r)
}
pub fn window_refinement_test()->bool{
    let s=Resize{old:Rect{x:100,y:90,w:560,h:365},x:659,y:454,edges:RIGHT|BOTTOM};
    GuestWindowPolicy::from_style(0x80c80080).mask()==8
    &&GuestWindowPolicy::from_style(0x00cf0000).mask()==15
    &&GuestWindowPolicy::from_style(0x00ca0000).mask()==10
    &&!GuestWindowPolicy::from_style(0x80c80080).snap()
    &&GuestWindowPolicy::from_style(0x00cf0000).snap()
    &&copied_client_fit(480,360,800,600)==(800,600)&&copied_client_fit(450,378,1892,936)==(1114,935)&&copied_client_fit(480,360,240,400)==(240,180)&&copied_client_fit(480,360,800,180)==(240,180)&&office_default(1920,966)==(Rect{x:240,y:97,w:1440,h:772})&&office_default(640,420).w==560&&browser_first_open(800,528)==(office_default(800,528),Rect{x:6,y:6,w:788,h:516})&&browser_first_open(1920,966).1.w==1908&&resize_rect(s,800,550,1024,654)==(Rect{x:100,y:90,w:701,h:461})
    &&resize_rect(s,300,300,1024,654)==s.old
    &&interpolate_rect(s.old,Rect{x:0,y:0,w:40,h:30},12)==(Rect{x:0,y:0,w:40,h:30})&&snap_rect(1024,654,1).is_none()
    &&snap_rect(1280,606,2).is_some_and(|r|r.x+r.w==1274&&r.w>=560)
    &&snap_rect(1920,966,3).is_some_and(|r|r.x==6&&r.y==6&&r.w>=560&&r.h>=365)&&snap_rect(1920,966,6).is_some_and(|r|r.x+r.w==1914&&r.y+r.h==960)&&snap_rect(1280,606,3).is_none()
}

impl Rect{fn hit(self,x:usize,y:usize)->bool{x>=self.x&&x<self.x+self.w&&y>=self.y&&y<self.y+self.h}}
struct Terminal{buf:[u8;112],len:usize,last:[u8;112],last_len:usize,result:u8,shift:bool,scroll:usize,workspace:bool}
impl Terminal{fn new()->Self{Self{buf:[0;112],len:0,last:[0;112],last_len:0,result:0,shift:false,scroll:0,workspace:false}}}
#[derive(Clone,Copy)]struct FileSlot{data:[u8;CAP],len:usize,present:bool}
const EMPTY_FILE:FileSlot=FileSlot{data:[0;CAP],len:0,present:false};
// The large response buffer is image-owned static memory, not the 64 KiB kernel stack.
static mut WEB_BUFFER:[u8;MAX_RESPONSE]=[0;MAX_RESPONSE];
static mut WEB_ASSET:[u8;MAX_RESPONSE]=[0;MAX_RESPONSE];
static mut WEB_CSS:[u8;1024*1024]=[0;1024*1024];
static mut WORK_BUFFER:[u8;crate::trialfs::SNAP_CAP]=[0;crate::trialfs::SNAP_CAP];
static mut APP_BUFFER:[u8;crate::trial::PACKAGE_SIZE]=[0;crate::trial::PACKAGE_SIZE];
#[derive(Clone,Copy)]struct WindowSlot{app:App,win:Rect,restore:Rect,maximized:bool,minimized:bool}
struct Auth{stage:u8,account:Option<crate::account::Account>,region:u8,dark:bool,name:[u8;32],host:[u8;32],len:usize,host_len:usize,password:[u8;64],pass_len:usize,confirm:[u8;64],confirm_len:usize,guard:crate::account::SessionGuard,msg:&'static str}
impl Auth{fn new(store:&Store)->Self{let (stage,account,msg)=match store.account(){Ok(Some(a))=>(7,Some(a),"Enter your password"),Ok(None)if store.setup_requested()=>(1,None,"Choose regional preferences"),Ok(None)=>(0,None,""),Err(())=>(8,None,"Account data unreadable. Recovery required.")};Self{stage,account,region:account.map_or(0,|a|a.region),dark:account.map_or(stage==1,|a|a.dark),name:[0;32],host:[0;32],len:0,host_len:0,password:[0;64],pass_len:0,confirm:[0;64],confirm_len:0,guard:crate::account::SessionGuard::new(),msg}}fn clear_password(&mut self){crate::account::wipe(&mut self.password);crate::account::wipe(&mut self.confirm);self.pass_len=0;self.confirm_len=0;}}
#[derive(Clone,Copy)]struct BrowserHistory{links:[crate::http::Link;16],len:usize,pos:usize}
const EMPTY_HISTORY:BrowserHistory=BrowserHistory{links:[crate::http::EMPTY_LINK;16],len:0,pos:0};
static mut TAB_HISTORIES:[BrowserHistory;4]=[EMPTY_HISTORY;4];
const CACHE_CAP:usize=1536*1024;
#[derive(Clone,Copy)]struct CachedWeb{valid:bool,len:usize,source:crate::http::Link,status:u16,links:[crate::http::Link;8],link_count:usize,scroll:usize,msg:&'static str}
const EMPTY_WEB:CachedWeb=CachedWeb{valid:false,len:0,source:crate::http::EMPTY_LINK,status:0,links:[crate::http::EMPTY_LINK;8],link_count:0,scroll:0,msg:""};
static mut WEB_CACHE:[CachedWeb;4]=[EMPTY_WEB;4];
static mut WEB_CACHE_BYTES:[[u8;CACHE_CAP];4]=[[0;CACHE_CAP];4];
#[derive(Clone,Copy,PartialEq,Eq)]enum OfficeFile{Word,Sheet,Docx,Xlsx,Csv,OpenWord,OpenSheet,Slides,Pptx,SlidesPdf,Pdf,OpenSlides,OpenPdf,GuestOpen,GuestSave,GuestFolder}
impl OfficeFile{
    fn ext(self)->&'static str{match self{Self::Word|Self::OpenWord=>".h5doc",Self::Sheet|Self::OpenSheet=>".h5sheet",Self::Docx=>".docx",Self::Xlsx=>".xlsx",Self::Csv=>".csv",Self::Slides|Self::OpenSlides=>".h5slide",Self::Pptx=>".pptx",Self::SlidesPdf|Self::Pdf|Self::OpenPdf=>".pdf",Self::GuestOpen|Self::GuestSave|Self::GuestFolder=>""}}
    fn accepts(self,name:&str)->bool{let n=name.to_ascii_lowercase();n.ends_with(self.ext())||(self==Self::OpenSheet&&(n.ends_with(".xlsx")||n.ends_with(".csv")))||(self==Self::OpenSlides&&n.ends_with(".pptx"))}
    fn opening(self)->bool{matches!(self,Self::OpenWord|Self::OpenSheet|Self::OpenSlides|Self::OpenPdf|Self::GuestOpen)}
    fn guest(self)->bool{matches!(self,Self::GuestOpen|Self::GuestSave|Self::GuestFolder)}
    fn title(self)->&'static str{match self{Self::Word|Self::Sheet|Self::Slides|Self::Pdf=>"Save As",Self::Pptx=>"Export PowerPoint",Self::SlidesPdf=>"Export presentation PDF",Self::Docx=>"Export Word document",Self::Xlsx=>"Export Excel workbook",Self::Csv=>"Export CSV values",Self::GuestSave=>"Choose file path (read-only pilot)",Self::GuestFolder=>"Choose folder — Hi5FS",_=>"Open file"}}
}
struct OfficePicker{mode:OfficeFile,folder:u32,name:alloc::string::String,replace_name:bool,scroll:usize,selected:Option<u32>,overwrite:Option<u32>,msg:&'static str}
struct PendingImages{next:usize,end:usize,start:u64,image_ticks:u64,next_tick:u64,status:&'static str}
struct PendingBrowserJs{work:crate::webpage::PendingJs,start:u64,fetch_ticks:u64,fetch_count:u64}
struct Exe20Approval{id:u32,path:alloc::string::String,data:alloc::vec::Vec<u8>,hash:alloc::string::String}
struct Ui{exe20_approval:Option<Exe20Approval>,exe20_last_click:Option<(u32,u64)>,copied_window:Option<crate::trial::CopiedWindowSurface>,pending_js:Option<PendingBrowserJs>,deferred_graphics:Option<(usize,u64,u64,bool)>,pending_images:Option<PendingImages>,image_queue_active:bool,native:[NativeState;16],menu_page:usize,menu_category:usize,pins:[Option<App>;6],pin_target:Option<App>,ribbon_hover:Option<(App,usize)>,office_menu:Option<u8>,native_tick:u64,picker:Option<OfficePicker>,office_zoom:[usize;4],ribbon_tab:[usize;4],slides:crate::office_pages::Pages,pdf:crate::office_pages::Pages,slides_native:Option<u32>,pdf_native:Option<u32>,slides_title:bool,pdf_title:bool,slides_present:bool,pages_msg:&'static str,rmm:crate::rmm_agent::Agent,power_menu:bool,power_pending:Option<crate::power::Action>,power_msg:&'static str,sheet_changed:bool,sheet_native:Option<u32>,update_info:Option<(crate::update_format::Payload,Option<crate::update_format::State>)>,update_hash:[u8;64],update_len:usize,update_msg:&'static str,update_rollback_pending:bool,runtime:crate::runtime::Runtime,rt_selected:Option<u32>,rt_scroll:usize,rt_msg:&'static str,rt_refresh:u64,hi5fs:Option<crate::hi5fs::Fs>,fs_view:bool,fs_cwd:u32,fs_selected:Option<u32>,fs_scroll:usize,fs_line:[u8;192],fs_len:usize,fs_msg:&'static str,fs_preview:alloc::vec::Vec<u8>,fs_confirm:Option<u32>,file_clip:Option<(u32,bool)>,word_native:Option<u32>,word_find:bool,word_query:[u8;64],word_query_len:usize,motion:Option<Motion>,explorer_grid:bool,file_search:[u8;32],file_search_len:usize,file_search_focus:bool,resize:Option<Resize>,outline:Option<Rect>,context:Option<(Rect,bool)>,image_context:Option<crate::http::Link>,notifications:bool,notices:[Option<&'static str>;6],task_switch:bool,alt:bool,alt_apps:[Option<App>;12],alt_index:usize,drag_layer:Option<crate::compositor::DragLayer>,drag_target:Option<(usize,usize)>,mode_preview:Option<(usize,usize,u64)>,net_status:&'static str,net_auto_done:bool,damage:Option<Rect>,alternate_wall:bool,settings_tab:usize,hardware:crate::hardware::Inventory,hardware_scroll:usize,hardware_capacity:Option<u64>,explorer_tab:usize,search:[u8;32],search_len:usize,search_focus:bool,shell_notice:Option<&'static str>,last_minute:u64,word_clip:alloc::vec::Vec<(u8,u8)>,word:crate::office::Word,word_slot:usize,word_loaded:bool,word_msg:&'static str,word_scroll:usize,auth:Auth,auto_graphics:bool,auto_script:bool,adblock:bool,pending_post:Option<alloc::vec::Vec<u8>>,script_nav_depth:u8,browser_settings:bool,browser_diagnostics:bool,tabs:[crate::http::Link;4],tab_csp:[alloc::vec::Vec<alloc::vec::Vec<u8>>;4],tab_count:usize,tab_index:usize,page:&'static mut crate::webpage::Page,live_js:[Option<crate::webpage::LivePage>;4],hi5script:[Option<crate::webpage::IsolatedDemo>;4],live_used:[u64;4],live_clock:u64,history:[crate::http::Link;16],history_len:usize,history_pos:usize,history_replay:bool,web_status:u16,web_links:[crate::http::Link;8],web_link_count:usize,web_scroll:usize,web_text:bool,background:[Option<WindowSlot>;11],display_msg:&'static str,package_installed:bool,store_msg:&'static str,c:Canvas,app:Option<App>,minimized:bool,menu:bool,dark:bool,ram:u64,nics:u32,files:Files,tasks:Tasks,mx:usize,my:usize,mouse:bool,saved:[u32;256],saved_valid:bool,win:Rect,restore:Rect,maximized:bool,drag:Option<(usize,usize)>,term:Terminal,sheet:crate::sheet::Sheet,sheet_result:i64,sheet_cell:usize,sheet_edit:[u8;crate::sheet::INPUT],sheet_len:usize,sheet_msg:&'static str,pe_report:crate::imports::Report,rebase:crate::relocate::Report,store:Store,note:[u8;CAP],note_len:usize,dirty:bool,save_status:u8,ctrl:bool,file:usize,cache:[FileSlot;FILE_COUNT],nic:Option<Nic>,url:[u8;crate::http::URL_CAP],url_len:usize,web:&'static mut [u8;MAX_RESPONSE],source:[u8;crate::http::URL_CAP],source_len:usize,web_len:usize,web_photo:Option<Hi5Image>,web_ok:bool,web_msg:&'static str}
// Single-CPU cooperative input pump. Only called from the desktop or its
// synchronous browser work, never from interrupt context. No nested UI actions.
struct PointerPacket{bytes:[u8;3],pos:usize,down:bool,right:bool}
static mut POINTER_PACKET:PointerPacket=PointerPacket{bytes:[0;3],pos:0,down:false,right:false};
pub(crate) fn mouse_byte(b:u8)->Option<(isize,isize,bool,bool,bool,bool)>{
    if crate::pointer::active(){return None;}
    let p=unsafe{&mut *ptr::addr_of_mut!(POINTER_PACKET)};
    if p.pos==0&&b&8==0{return None;}p.bytes[p.pos]=b;p.pos+=1;if p.pos!=3{return None;}p.pos=0;
    let flags=p.bytes[0];if flags&0xc0!=0{return None;}
    let dx=p.bytes[1]as isize-if flags&0x10!=0{256}else{0};let dy=p.bytes[2]as isize-if flags&0x20!=0{256}else{0};
    let pressed=flags&1!=0;let was=p.down;p.down=pressed;let right=flags&2!=0;let right_was=p.right;p.right=right;Some((dx,dy,pressed,was,right,right_was))
}
fn busy_pointer(b:&mut BusyCursor,e:crate::pointer::Event){let (x,y)=e.position(b.x,b.y,b.canvas.fb.width,b.canvas.fb.height);if x==b.x&&y==b.y{return;}busy_hide(b);b.visible=true;b.x=x;b.y=y;busy_show(b);if !b.moved{b.moved=true;serial::line("H5K: BROWSER_BUSY_POINTER_MOVED");}}
static mut PENDING_CTRL_K:bool=false;
struct BusyCursor{canvas:Canvas,x:usize,y:usize,visible:bool,cancelled:bool,moved:bool,last:u64,ext:bool,progress:Option<Rect>,scroll:i32,ctrl:bool,ctrl_l:bool,ctrl_k:bool}
static mut BUSY_CURSOR:Option<BusyCursor>=None;
fn busy_hide(b:&BusyCursor){if b.visible&&b.canvas.buffered{for y in 0..16{for x in 0..16{b.canvas.restore_pixel(b.x+x,b.y+y);}}}}
fn busy_show(b:&BusyCursor){if b.visible&&b.canvas.buffered{for y in 0..14{for x in 0..=y/2{b.canvas.front_pixel(b.x+x,b.y+y,if x==0||x==y/2||y==13{[22,32,43]}else{WHITE});}}}}
// Returns true if Escape cancelled this operation. Other clicks/keys are
// deliberately consumed rather than replayed against a different document,
// except scroll keys: they are recorded and applied by browser_busy_end
// while the cooperative image queue is active. Without this, removing the
// artificial inter-image delay left no scheduler gap in which a scroll key
// could be processed -- every PgDn arriving during a synchronous image
// fetch was discarded here (CI runs #348-#351 browse-step failures).
pub fn browser_poll()->bool{
    let state=unsafe{&mut *ptr::addr_of_mut!(BUSY_CURSOR)};let Some(b)=state.as_mut()else{return false;};
    let now=p::ticks();if now==b.last{return b.cancelled;}b.last=now;
    for _ in 0..64{let st=p::input(0x64);if st&1==0{break;}let v=p::input(0x60);
        if st&0x20!=0{if let Some((dx,dy,_,_,_,_))=mouse_byte(v){if dx!=0||dy!=0{busy_hide(b);b.visible=true;b.x=(b.x as isize+dx).clamp(0,b.canvas.fb.width as isize-1)as usize;b.y=(b.y as isize-dy).clamp(0,b.canvas.fb.height as isize-1)as usize;busy_show(b);if !b.moved{b.moved=true;serial::line("H5K: BROWSER_BUSY_POINTER_MOVED");}}}}
        else if v==0xe0{b.ext=true;}else{
            if !b.ext&&v==0x1d{b.ctrl=true;}
            else if !b.ext&&v==0x9d{b.ctrl=false;}
            // Ctrl+L during synchronous browser work is recorded and
            // replayed by browser_busy_end (like scroll keys): the
            // stage 8/9 API tick otherwise eats the address shortcut
            // and typed text appends to the old URL.
            else if !b.ext&&b.ctrl&&v==0x26{b.ctrl_l=true;}
            else if !b.ext&&b.ctrl&&v==0x25{b.ctrl_k=true;}
            if b.ext&&v&0x80==0{b.scroll=(b.scroll+match v{0x51=>5,0x49=>-5,0x50=>1,0x48=>-1,_=>0}).clamp(-25,25);}else if !b.ext&&v==0x01&&!b.cancelled{b.cancelled=true;serial::line("H5K: BROWSER_CANCEL_REQUESTED");}b.ext=false;}
    }
    for _ in 0..32{let Some(e)=crate::pointer::next()else{break;};busy_pointer(b,e);}
    b.cancelled
}
pub fn browser_download_progress(received:usize,total:Option<usize>,saving:bool){
    let Some(b)=(unsafe{(&mut *ptr::addr_of_mut!(BUSY_CURSOR)).as_mut()})else{return;};
    let Some(r)=b.progress else{return;};
    busy_hide(b);
    b.canvas.rect(r.x,r.y,r.w,r.h,[35,47,64]);
    let label=if let Some(total)=total.filter(|v|*v>0){alloc::format!("{} {} / {} KiB ({}%) - Esc to stop",if saving{"Saving"}else{"Receiving"},received/1024,total.div_ceil(1024),received.saturating_mul(100).checked_div(total).unwrap_or(0).min(100))}
        else{alloc::format!("Received {} KiB - Esc to stop",received/1024)};
    b.canvas.text_limit(r.x+6,r.y+2,&label,WHITE,false,r.x+r.w-4);
    b.canvas.present_rect(r.x,r.y,r.w,r.h);busy_show(b);
}
impl Ui{
    fn browser_download_progress_enable(&self){
        let r=self.win;
        if let Some(b)=unsafe{(&mut *ptr::addr_of_mut!(BUSY_CURSOR)).as_mut()}{
            b.progress=Some(Rect{x:r.x+22,y:r.y+r.h.saturating_sub(50),w:r.w.saturating_sub(44),h:25});
        }
    }
    fn browser_busy_begin(&mut self){
        // Drawing is complete before this snapshot; no back-buffer mutation
        // or desktop dispatch until browser_busy_end restores the cursor.
        let c=Canvas{fb:self.c.fb,physical:self.c.physical,scale:self.c.scale,buffered:self.c.buffered};
        unsafe{*ptr::addr_of_mut!(BUSY_CURSOR)=Some(BusyCursor{canvas:c,x:self.mx,y:self.my,visible:self.mouse,cancelled:false,moved:false,last:u64::MAX,ext:false,progress:None,scroll:0,ctrl:self.ctrl,ctrl_l:false,ctrl_k:false});}
        serial::line("H5K: BROWSER_BUSY_BEGIN");
    }
    fn browser_busy_end(&mut self)->bool{
        browser_poll();let state=unsafe{(&mut *ptr::addr_of_mut!(BUSY_CURSOR)).take()};
        if let Some(b)=state{busy_hide(&b);self.mx=b.x;self.my=b.y;self.mouse=b.visible;self.saved_valid=false;self.ctrl=b.ctrl;self.alt=false;self.term.shift=false;self.cursor_show();serial::line("H5K: BROWSER_BUSY_END");
            // Scroll keys recorded during a synchronous queued-image fetch
            // take effect between requests, as if processed in the gap.
            if b.ctrl_k&&self.app==Some(App::Browser){
                // Defer: busy_end may run inside the API tick while
                // the live session is taken out of live_js.
                unsafe{*ptr::addr_of_mut!(PENDING_CTRL_K)=true;}
            }
            if b.ctrl_l&&self.app==Some(App::Browser){
                self.page.form_focus=false;self.url_len=0;
                serial::line("H5K: BROWSER_ADDRESS_CLEARED_BUSY");
                self.draw();
            }
            if b.scroll!=0&&self.image_queue_active&&self.app==Some(App::Browser)&&self.web_text{
                let before=self.web_scroll;let max=self.page.rows(self.win.w.saturating_sub(49)).saturating_sub(1);
                self.web_scroll=if b.scroll>0{self.web_scroll.saturating_add(b.scroll as usize).min(max)}else{self.web_scroll.saturating_sub(b.scroll.unsigned_abs() as usize)};
                if self.web_scroll!=before{serial::line("H5K: BROWSER_IMAGE_QUEUE_SCROLL_OK");self.draw();}
            }
            b.cancelled}else{false}
    }
    fn cursor_hide(&mut self){if !self.saved_valid{return;}for y in 0..16{for x in 0..16{self.c.restore_pixel(self.mx+x,self.my+y);}}self.saved_valid=false;}
    fn cursor_show(&mut self){if !self.mouse{return;}for y in 0..14{for x in 0..=y/2{self.c.front_pixel(self.mx+x,self.my+y,if x==0||x==y/2||y==13{[22,32,43]}else{WHITE});}}self.saved_valid=true;}
    fn bar_y(&self)->usize{dock_top(self.c.fb.height)}
    fn full_window(&self)->Rect{Rect{x:6,y:6,w:self.c.fb.width.saturating_sub(12),h:self.bar_y().saturating_sub(12)}}
    fn save_display(&mut self){if let Some(i)=crate::display::MODES.iter().position(|m|m.0==self.c.physical.width&&m.1==self.c.physical.height){if self.store.save_display(i,self.c.scale){serial::line("H5K: DISPLAY_SETTINGS_SAVED");}}}
    fn reflow(&mut self){let fb=self.c.fb;self.mx=self.mx.min(fb.width-1);self.my=self.my.min(fb.height-1);self.saved_valid=false;self.drag=None;self.motion=None;self.resize=None;self.outline=None;self.context=None;self.notifications=false;self.task_switch=false;self.drag_layer=None;self.drag_target=None;let w=if crate::boot::vmware(){900}else{560}.min(fb.width.saturating_sub(108));let h=if crate::boot::vmware(){640}else{365}.min(dock_top(fb.height).saturating_sub(12));let legacy=Rect{x:(fb.width-w)/2+20,y:(dock_top(fb.height).saturating_sub(h))/2,w,h};let office=office_default(fb.width,self.bar_y());let copied=self.copied_preferred_window();self.restore=if self.app==Some(App::WinCopied){copied.unwrap_or(legacy)}else if fb.width>=1600||self.app.is_some_and(|a|office_app(a)||a==App::Browser){office}else{legacy};self.win=if self.maximized{self.full_window()}else{self.restore};let full=self.full_window();for slot in self.background.iter_mut().flatten(){slot.restore=if slot.app==App::WinCopied{copied.unwrap_or(legacy)}else if fb.width>=1600||office_app(slot.app)||slot.app==App::Browser{office}else{legacy};slot.win=if slot.maximized{full}else{slot.restore};}}
    fn apply_display(&mut self,i:usize){
        if self.mode_preview.is_some(){return;}
        self.cursor_hide();let previous=self.c.physical;let scale=self.c.scale;
        let native=crate::display::native_preview(previous);
        // Rollback must have a known previous mode.
        let old=crate::display::MODES.iter().position(|m|m.0==previous.width&&m.1==previous.height);
        if native&&old.is_none(){self.display_msg="Unlisted boot mode - native changes disabled";self.draw();return;}
        if let Some(fb)=crate::display::set_mode(previous,i){
            self.c=Canvas::scaled(fb,scale);self.reflow();
            if native&&old!=Some(i){self.mode_preview=Some((old.unwrap(),scale,p::ticks().saturating_add(1500)));self.display_msg="Preview: Enter to keep, Esc to restore (15 seconds)";}
            else{if !native{self.save_display();}self.display_msg="Resolution applied";}
            self.draw();serial::metric("H5K: GRAPHICS_WIDTH=",fb.width as u64);serial::metric("H5K: GRAPHICS_HEIGHT=",fb.height as u64);serial::line("H5K: GRAPHICS_MODE_OK");
        }else{self.display_msg="Mode unavailable - previous resolution retained";self.draw();serial::line("H5K: GRAPHICS_MODE_UNAVAILABLE");}
    }
    fn finish_mode(&mut self,keep:bool){if let Some((old,scale,_))=self.mode_preview.take(){
        if keep{self.display_msg="Mode kept for this session; reboot restores firmware";serial::line("H5K: SVGA2_PREVIEW_KEPT");}
        else{self.cursor_hide();if let Some(fb)=crate::display::set_mode(self.c.physical,old){self.c=Canvas::scaled(fb,scale);self.reflow();self.display_msg="Previous resolution restored";serial::line("H5K: SVGA2_PREVIEW_REVERTED");}else{self.display_msg="Rollback failed - restart VM to restore firmware";serial::line("H5K: SVGA2_PREVIEW_REVERT_FAILED");}}
        self.draw();
    }}
    fn apply_scale(&mut self,scale:usize){if self.mode_preview.is_some(){return;}if !Canvas::supported(self.c.physical,scale){self.display_msg="Scale needs a larger resolution";self.draw();return;}self.cursor_hide();self.c=Canvas::scaled(self.c.physical,scale);self.reflow();self.save_display();self.display_msg="Interface scale applied";self.draw();serial::metric("H5K: DISPLAY_SCALE=",scale as u64);}
    fn park_window(&mut self){if let Some(a)=self.app{if a==App::WinLive{return;}let slot=WindowSlot{app:a,win:self.win,restore:self.restore,maximized:self.maximized,minimized:self.minimized};if let Some(i)=self.background.iter().position(|s|s.is_none()){self.background[i]=Some(slot);}}}
    fn take_window(&mut self,a:App)->Option<WindowSlot>{let i=self.background.iter().position(|s|s.is_some_and(|v|v.app==a))?;let out=self.background[i];for j in i..self.background.len()-1{self.background[j]=self.background[j+1];}self.background[self.background.len()-1]=None;out}
    fn dock_count(&self)->usize{if self.dock_x()+350<=self.c.fb.width.saturating_sub(146){7}else{6}}
    fn dock_apps(&self)->[Option<App>;7]{let mut p=[None;7];p[..6].copy_from_slice(&self.pins);let count=self.dock_count();for a in self.running_apps().into_iter().flatten(){if !p[..count].contains(&Some(a)){if let Some(i)=p[..count].iter().position(Option::is_none){p[i]=Some(a);}else if a==App::WinCopied{p[count-1]=Some(a);}}}p}
    fn pin_toggle(&mut self,a:App){
        self.pin_target=None;if a==App::WinCopied{return;}
        if let Some(i)=self.pins.iter().position(|p|*p==Some(a)){self.pins[i]=None;serial::line(&alloc::format!("H5K: TASKBAR_UNPIN={}",a.title()));self.notify("Application unpinned");}
        else if let Some(i)=self.pins.iter().position(Option::is_none){self.pin_set(a,i);}
        else{self.pin_target=Some(a);self.menu=true;self.search_focus=false;serial::line("H5K: TASKBAR_PIN_CHOOSER");}
        self.draw();
    }
    fn pin_set(&mut self,a:App,i:usize){if i>=self.pins.len(){return;}if let Some(old)=self.pins.iter().position(|p|*p==Some(a)){self.pins[old]=None;}self.pins[i]=Some(a);self.pin_target=None;serial::line(&alloc::format!("H5K: TASKBAR_PIN={}",a.title()));self.notify("Application pinned for this session");}
    fn menu_pin_rect(t:Rect)->Rect{Rect{x:t.x+t.w-34,y:t.y+2,w:32,h:32}}
    fn pin_slot_rect(r:Rect,i:usize)->Rect{Rect{x:r.x+20+(i%2)*209,y:r.y+91+(i/2)*74,w:200,h:64}}
    fn pin_cancel_rect(r:Rect)->Rect{Rect{x:r.x+20,y:r.y+325,w:r.w-40,h:43}}
    fn pin_panel(&self,r:Rect,a:App){let c=&self.c;c.round(r.x+12,r.y+44,r.w-24,r.h-56,10,[15,40,60]);
        c.text_limit(r.x+24,r.y+52,&alloc::format!("Pin {} - choose slot",a.title()),WHITE,false,r.x+r.w-18);
        for i in 0..6{let t=Self::pin_slot_rect(r,i);c.round(t.x,t.y,t.w,t.h,8,[24,58,80]);if let Some(old)=self.pins[i]{self.icon(old,t.x+6,t.y+13);c.text_limit(t.x+46,t.y+8,old.title(),WHITE,false,t.x+t.w-5);}else{c.text_limit(t.x+46,t.y+8,"Empty",WHITE,false,t.x+t.w-5);}c.text_limit(t.x+46,t.y+33,&alloc::format!("Replace slot {}",i+1),SOFT,false,t.x+t.w-5);}
        self.button(Self::pin_cancel_rect(r),"Cancel",[24,58,80],WHITE);
    }
    fn dock_x(&self)->usize{if self.c.fb.width>=960{self.c.fb.width/2-76}else{self.c.fb.width.saturating_sub(300)/2}}
    fn search_rect(&self)->Rect{let w=self.c.fb.width;Rect{x:70,y:self.bar_y()+11,w:if w>=960{self.dock_x().saturating_sub(86)}else{80},h:38}}
    fn rail_rect(&self,i:usize)->Rect{let step=((self.bar_y().saturating_sub(70))/7).min(78);Rect{x:14,y:58+i*step,w:102,h:step}}
    fn widget_rect(&self,i:usize)->Rect{card_rect(self.c.fb.width,self.bar_y(),i)}
    fn show_notice(&mut self,t:&'static str){self.context=None;self.notifications=false;self.task_switch=false;serial::line("H5K: SHELL_NOTICE_OPEN");self.menu=false;self.search_focus=false;self.shell_notice=Some(t);self.draw();}
    fn toggle_menu(&mut self,search:bool){self.pin_target=None;self.context=None;self.notifications=false;self.task_switch=false;self.shell_notice=None;self.menu=if search{true}else{!self.menu};self.search_focus=search;self.search_len=0;self.menu_page=0;self.menu_category=0;serial::line("H5K: GUI_MENU_TOGGLED");self.draw();}
    fn launch_rail(&mut self,i:usize){match i{0=>self.select(App::Files),1=>self.show_notice("Hi5Central is not enrolled on this device."),2=>self.select(App::Browser),3=>self.select(App::Word),4=>self.select(App::Sheet),5=>self.select(App::Office),_=>self.toggle_menu(false)}}
    fn menu_rect(&self)->Rect{Rect{x:12,y:self.bar_y().saturating_sub(400),w:456,h:392}}
    fn menu_tile(r:Rect,i:usize)->Rect{Rect{x:r.x+20+(i%3)*139,y:r.y+88+(i/3)*75,w:132,h:68}}
    fn button(&self,r:Rect,t:&str,fill:Color,ink:Color){self.c.control(r.x,r.y,r.w,r.h,t,fill,ink);}
    fn icon(&self,a:App,x:usize,y:usize){let c=&self.c;
        let tile=match a{App::System=>[38,103,169],App::Files=>[176,117,34],App::Network=>[17,119,133],App::Terminal=>[19,38,56],App::Notepad=>[90,112,146],App::Browser=>[16,128,142],App::Word=>[38,103,169],App::Office=>[13,100,111],App::Slides=>[190,96,39],App::Pdf=>[176,57,67],App::Sheet=>[13,137,126],App::Native(i)=>NATIVE_COLORS[i as usize],_=>[61,88,143]};
        c.tile_gradient(x,y,34,34,core::array::from_fn(|i|(tile[i]as u16+55).min(255)as u8),tile);c.round(x+5,y+2,24,2,1,[125,180,209]);
        match a{
            App::Native(i)=>self.native_icon(i as usize,x,y,tile),
            App::System=>{c.round(x+5,y+6,24,17,3,WHITE);c.rect(x+7,y+8,20,12,tile);c.rect(x+15,y+23,4,4,WHITE);c.rect(x+10,y+27,14,2,WHITE);}
            App::Files=>{c.round(x+5,y+11,24,17,3,[255,219,143]);c.round(x+5,y+7,13,9,3,GOLD);c.rect(x+7,y+14,20,2,[255,239,193]);}
            App::TaskManager=>{c.round(x+5,y+6,24,21,4,WHITE);c.rect(x+7,y+8,20,17,tile);for (i,h)in [5,12,8,15].iter().enumerate(){c.rect(x+9+i*4,y+24-h,3,*h,TEAL);}},
            App::Network=>{for i in 0..3{let h=7+i*5;c.round(x+6+i*8,y+28-h,5,h,2,WHITE);}}
            App::Terminal=>{c.text(x+6,y+5,">_",TEAL);}
            App::Notepad|App::Word=>{c.round(x+8,y+4,18,26,3,WHITE);if a==App::Word{for i in 0..3{c.rect(x+12,y+10+i*5,10-i*2,2,tile);}}else{for i in 0..4{c.rect(x+11,y+9+i*4,12,1,tile);}}}
            App::Browser=>{c.round(x+5,y+5,24,24,12,WHITE);c.round(x+8,y+8,18,18,9,tile);c.rect(x+6,y+16,22,2,WHITE);c.rect(x+16,y+7,2,20,WHITE);}
            App::Office=>{c.brand(x+1,y+1,HI5_MINT);},
            App::Sheet=>{c.round(x+6,y+6,22,22,3,WHITE);for i in 1..3{c.rect(x+6+i*7,y+6,1,22,tile);c.rect(x+6,y+6+i*7,22,1,tile);}}
            _=>{c.round(x+7,y+11,20,17,3,WHITE);c.round(x+12,y+6,10,8,3,WHITE);c.round(x+14,y+8,6,5,2,tile);}
        }
    }
    fn draw(&mut self){
        self.outline=None;self.motion=None;self.drag_layer=None;self.drag_target=None;
        if self.auth.stage!=0{self.draw_auth();return;}
        self.cursor_hide();self.saved_valid=false;self.paint_scene(true);self.picker_draw();self.power_draw();self.exe20_draw();self.copied_message_draw();
        self.last_minute=crate::security::now().map_or(u64::MAX,|t|t/60);if let Some(r)=self.damage.take(){self.c.present_rect(r.x,r.y,r.w,r.h);}else{self.c.present();}self.cursor_show();
    }
    fn paint_scene(&mut self,foreground:bool){
        let c=&self.c;let w=c.fb.width;let h=c.fb.height;let q=palette(self.dark);let chrome=palette(true);let by=self.bar_y();
        c.wallpaper(h,self.alternate_wall);
        c.round(2,2,w-4,2,1,RIM);c.rect(2,4,1,h-8,RIM);c.rect(w-3,4,1,h-8,RIM);c.rect(2,h-3,w-4,1,RIM);
        c.brand(16,12,TEAL);c.title(56,12,"Hi5OS",WHITE);
        let profile=self.auth.account.as_ref().map_or("Local",|a|a.username());
        c.search_mark(w-156,18,SOFT);
        c.round(w-112,18,18,15,6,SOFT);c.round(w-110,19,14,11,5,GLASS);c.rect(w-114,32,22,2,SOFT);
        c.round(w-62,11,36,36,18,BLUE);c.text_limit(w-52,17,profile.get(..1).unwrap_or("U"),WHITE,false,w-28);
        for i in 0..7{let t=self.rail_rect(i);let ix=t.x+(t.w-34)/2;let iy=t.y+2;
            match i{0=>self.icon(App::Files,ix,iy),1=>{c.round(ix,iy,34,34,9,[17,66,94]);c.brand(ix+1,iy+1,TEAL);},2=>self.icon(App::Browser,ix,iy),3=>self.icon(App::Word,ix,iy),4=>self.icon(App::Sheet,ix,iy),5=>self.icon(App::Office,ix,iy),_=>{c.round(ix,iy,34,34,9,[22,52,74]);c.grid_mark(ix+8,iy+8,SOFT);}}
            if t.h>=54{let label=RAIL[i];let tx=t.x+t.w.saturating_sub(c.text_width(label))/2;c.text_limit(tx,iy+35,label,WHITE,false,t.x+t.w);}
        }
        let clear=(self.app.is_none()||self.minimized)&&self.background.iter().all(|s|s.is_none()||s.is_some_and(|v|v.minimized));
        if cards_fit(w,by)&&clear{
            let connected=self.nic.as_ref().is_some_and(|n|n.config().0!=[0;4]);
            for i in 0..4{let a=self.widget_rect(i);c.frost(a.x,a.y,a.w,a.h,14,GLASS,RIM);let x=a.x+12;let y=a.y+6;let right=a.x+a.w-10;let large=a.w>=300&&a.h>=94;
                match i{
                    0=>{if large{c.brand(x,y+5,TEAL);c.title(x+42,y,"Hi5Central",WHITE);c.text_limit(x+42,y+30,"IT Operations & Support",SOFT,false,right);c.text_limit(x+42,y+55,"Not enrolled",SOFT,false,right);}else{c.text_limit(x,y,"Hi5Central",WHITE,false,right);c.text_limit(x,y+24,"Not enrolled",SOFT,false,right);}},
                    1=>{c.text_limit(x,y,"Device (RMM)",WHITE,large,right);c.text_limit(x,y+27,if connected{"Network: connected"}else{"Network: offline"},if connected{chrome.green}else{SOFT},false,right);if a.h>=76{c.text_limit(x,y+49,if self.store.attached(){"Storage: attached"}else{"Storage: RAM only"},SOFT,false,right);}if a.h>=108{c.text_limit(x,y+72,"Security / patches: unverified",SOFT,false,right);}if a.h>=132{c.text_limit(x,y+96,"Remote access: not enrolled",SOFT,false,right);}},
                    2=>{c.text_limit(x,y,"Company Resources",WHITE,large,right);if a.h>=90&&large{for(j,label)in ["Support","Request","Knowledge"].iter().enumerate(){c.control(x+j*96,y+40,92,36,label,[24,58,80],SOFT);}}else{c.text_limit(x,y+26,"Support / Request / KB",SOFT,false,right);}},
                    _=>{c.text_limit(x,y,"Announcements",WHITE,false,right);c.text_limit(x,y+25,"Company feed not connected",SOFT,false,right);}
                }
            }
        }
        let saved=self.win;for i in 0..self.background.len(){if let Some(s)=self.background[i]{if !s.minimized{self.win=s.win;self.draw_window(s.app,q);}}}self.win=saved;if foreground{if let Some(a)=self.app{if !self.minimized{self.draw_window(a,q);}}}
        if foreground&&!self.minimized&&!self.menu&&!self.task_switch&&self.picker.is_none()&&!self.power_menu{if let Some((a,i))=self.ribbon_hover{if self.app==Some(a){let cmds=Self::ribbon_commands(a,self.ribbon_current(a));if let Some((label,group,_))=cmds.get(i){let b=ribbon_command_rect(self.win,cmds.len(),i);let t=alloc::format!("{} - {}",group,label);let tw=(c.text_width(&t)+22).min(self.win.w-24);let x=b.x.min(self.win.x+self.win.w-tw-8);c.round(x,b.y+b.h+4,tw,28,5,[24,42,61]);c.text_limit(x+7,b.y+b.h+6,&t,WHITE,false,x+tw-3);}}}}
        if foreground&&self.app==Some(App::Word)&&!self.minimized&&!self.menu&&!self.power_menu&&self.picker.is_none(){if let Some(id)=self.office_menu{self.office_menu_draw(id);}}
        // Always draw shell controls last, above all application surfaces.
        c.frost(8,by+3,w-16,54,16,[6,30,48],RIM);
        c.round(15,by+10,44,40,11,[16,76,103]);c.grid_mark(27,by+20,TEAL);
        let sr=self.search_rect();c.round(sr.x,sr.y,sr.w,sr.h,14,[18,47,69]);c.search_mark(sr.x+10,sr.y+9,SOFT);
        if w>=960{c.text_limit(sr.x+37,sr.y+9,if self.search_len>0{core::str::from_utf8(&self.search[..self.search_len]).unwrap_or("")}else{"Search apps..."},SOFT,false,sr.x+sr.w-8);}
        let dock=self.dock_x();for(i,slot)in self.dock_apps().iter().take(self.dock_count()).enumerate(){let x=dock+i*50;if let Some(a)=*slot{if self.app==Some(a)||self.background.iter().any(|s|s.is_some_and(|v|v.app==a)){c.round(x,by+8,46,44,9,[23,66,86]);c.round(x+14,by+49,18,3,1,TEAL);}self.icon(a,x+6,by+11);if self.pins.contains(&Some(a)){c.round(x+35,by+9,7,7,3,[255,215,121]);}}}
        let tray=w.saturating_sub(146);let online=self.nic.as_ref().is_some_and(|n|n.config().0!=[0;4]);
        c.round(tray,by+17,8,8,4,if online{chrome.green}else{SOFT});if w<960||crate::security::now().is_none(){c.text(tray+14,by+9,if online{"Online"}else{"Offline"},SOFT);}
        if let Some(t)=crate::security::now(){let min=t/60%60;let hour=t/3600%24;let v=[b'0'+(hour/10)as u8,b'0'+(hour%10)as u8,b':',b'0'+(min/10)as u8,b'0'+(min%10)as u8];c.text(tray+14,by+29,core::str::from_utf8(&v).unwrap_or("--:--"),WHITE);if w>=960{c.text_limit(tray+62,by+29,if online{"Online"}else{"Offline"},SOFT,false,w-12);}if w>=960{let date=date_text(t);c.text_limit(tray+14,by+9,core::str::from_utf8(&date).unwrap_or(""),SOFT,false,w-12);}}else{c.text(tray+14,by+29,"--:--",WHITE);}
        if footer_height(h)>0{c.rect(3,by+60,w-6,footer_height(h)-3,[5,25,43]);let labels=["Enterprise Security","Integrated IT (Hi5Central)","High Productivity","Unified Workspace"];for(i,label)in labels.iter().enumerate(){let x=14+i*(w-28)/4;if i>0{c.rect(x-8,by+69,1,34,RIM);}c.text_limit(x,by+67,label,WHITE,false,x+(w-28)/4-8);c.text_limit(x,by+88,["Security foundations","Company enrolment planned","Native productivity apps","Local business desktop"][i],SOFT,false,x+(w-28)/4-8);}}
        if self.menu{let r=self.menu_rect();c.frost(r.x,r.y,r.w,r.h,18,GLASS,RIM);c.brand(r.x+18,r.y+14,TEAL);c.title(r.x+60,r.y+11,"Hi5OS",WHITE);
            c.round(r.x+18,r.y+48,r.w-36,34,10,[18,47,69]);c.search_mark(r.x+28,r.y+55,SOFT);c.text_limit(r.x+52,r.y+54,if self.search_len>0{core::str::from_utf8(&self.search[..self.search_len]).unwrap_or("")}else{"Search installed apps"},SOFT,false,r.x+r.w-24);
             let apps=self.catalogue();let pages=(apps.len()+8)/9;let page=self.menu_page.min(pages.saturating_sub(1));
             self.button(Rect{x:r.x+148,y:r.y+12,w:98,h:28},["All","A-Z","Media","Work","System"][self.menu_category],[24,58,80],WHITE);
             self.button(Rect{x:r.x+251,y:r.y+12,w:44,h:28},"<",[24,58,80],WHITE);
             self.button(Rect{x:r.x+300,y:r.y+12,w:138,h:28},&alloc::format!("Apps {}/{} >",page+1,pages.max(1)),[24,58,80],WHITE);
             for(i,a)in apps.iter().skip(page*9).take(9).enumerate(){let t=Self::menu_tile(r,i);c.round(t.x,t.y,t.w,t.h,10,[23,54,76]);self.icon(*a,t.x+(t.w-34)/2,t.y+5);let label=match a{App::Word=>"Hi5Word",App::Sheet=>"Hi5Sheet",App::Slides=>"Hi5Slides",App::Pdf=>"Hi5PDF",_=>a.title()};c.text_limit(t.x+t.w.saturating_sub(c.text_width(label))/2,t.y+40,label,WHITE,false,t.x+t.w-3);let pin=Self::menu_pin_rect(t);let pinned=self.pins.contains(&Some(*a));self.button(pin,if pinned{"-"}else{"+"},if pinned{[45,112,102]}else{[42,78,105]},WHITE);}
             if apps.is_empty(){c.text(r.x+24,r.y+110,"No matching apps",SOFT);}
            c.rect(r.x+18,r.y+325,r.w-36,1,RIM);
            self.button(Rect{x:r.x+20,y:r.y+338,w:178,h:38},if self.dark{"Light appearance (T)"}else{"Dark appearance (T)"},[24,58,80],WHITE);
            self.button(Rect{x:r.x+208,y:r.y+338,w:108,h:38},if self.auth.account.is_some(){"Lock"}else{"Settings"},[24,58,80],WHITE);
            self.button(Rect{x:r.x+326,y:r.y+338,w:110,h:38},"Power",BLUE,WHITE);if let Some(a)=self.pin_target{self.pin_panel(r,a);}
        }
        if self.mode_preview.is_some(){let x=(w-456)/2;let y=(by.saturating_sub(164))/2;c.frost(x,y,456,164,18,GLASS,RIM);c.title(x+20,y+12,"Keep this display mode?",WHITE);c.text_limit(x+20,y+52,"Automatic rollback after 15 seconds.",SOFT,false,x+436);c.control(x+20,y+106,192,38,"Restore (Esc)",[24,58,80],WHITE);c.control(x+244,y+106,192,38,"Keep (Enter)",BLUE,WHITE);}
        if let Some((r,window))=self.context{c.frost(r.x,r.y,r.w,r.h,12,GLASS,RIM);let labels=if self.image_context.is_some(){["Open image","Save image","Save & open in Hi5Photos","Image source in address","Cancel"]}else if window{["Minimise","Maximise / restore","Snap left","Snap right","Close window"]}else{["Open Hi5Explorer","Display settings","Switch appearance","Change wallpaper","Running applications"]};for(i,label)in labels.iter().enumerate(){let y=r.y+7+i*30;c.round(r.x+7,y,r.w-14,28,5,[24,58,80]);c.text_limit(r.x+14,y+2,label,if window&&self.image_context.is_none()&&!self.window_command_allowed(i){[132,150,162]}else{WHITE},false,r.x+r.w-12);}}
        if self.notifications{let r=self.notification_rect();c.frost(r.x,r.y,r.w,r.h,14,GLASS,RIM);c.title(r.x+14,r.y+8,"Notifications",WHITE);for(i,msg)in self.notices.iter().flatten().enumerate(){c.text_limit(r.x+14,r.y+44+i*29,msg,SOFT,false,r.x+r.w-10);}if self.notices[0].is_none(){c.text(r.x+14,r.y+44,"No local notifications",SOFT);}c.control(r.x+12,r.y+r.h-38,r.w-24,30,"Clear local notifications",[24,58,80],WHITE);}
        if self.task_switch{let r=self.task_rect();c.frost(r.x,r.y,r.w,r.h,14,GLASS,RIM);c.text_limit(r.x+14,r.y+12,"Running applications",WHITE,true,r.x+r.w-150);c.control(r.x+r.w-143,r.y+6,133,32,"Task Manager",BLUE,WHITE);for(i,a)in self.running_apps().iter().flatten().enumerate(){let x=r.x+6+(i%2)*(r.w/2);let y=r.y+44+(i/2)*52;let ww=r.w/2-12;c.round(x,y,ww,46,8,[24,58,80]);self.icon(*a,x+5,y+6);c.text_limit(x+43,y+12,a.title(),WHITE,false,x+ww-4);}}
        if let Some(msg)=self.shell_notice{let x=(w-456)/2;let y=(by.saturating_sub(164))/2;c.glass(x,y,456,164,18,GLASS,RIM);c.title(x+20,y+12,"Hi5OS workspace",WHITE);c.text_limit(x+20,y+58,msg,SOFT,false,x+436);c.control(x+294,y+106,142,38,"Close",BLUE,WHITE);}
    }
    fn draw_auth(&mut self){self.cursor_hide();self.damage=None;self.saved_valid=false;let c=&self.c;let q=palette(self.auth.dark);let w=c.fb.width;let h=c.fb.height;let x=(w-520)/2;let y=(h-400)/2;c.wallpaper(h,self.alternate_wall);c.frost(x,y,520,400,20,if self.auth.dark{GLASS}else{[235,244,250]},RIM);c.brand(x+24,y+16,TEAL);c.title(x+68,y+16,if self.auth.stage==7{"Welcome to Hi5OS"}else{"Set up Hi5OS"},q.ink);c.rect(x+24,y+54,472,1,q.edge);
        if h>=620{c.brand(24,22,TEAL);c.title(66,22,"Hi5OS",WHITE);c.text(24,52,"Secure local workspace",SOFT);}
        let a=&self.auth;let (heading,hint,value)=match a.stage{1=>("1 / 6  Language and region","1: English (UK)   2: English (US)",if a.region==0{"English (UK)"}else{"English (US)"}),2=>("2 / 6  Local username","Letters, digits, hyphen or underscore",core::str::from_utf8(&a.name[..a.len]).unwrap_or("")),3=>("3 / 6  Computer name","Letters, digits, hyphen or underscore",core::str::from_utf8(&a.host[..a.host_len]).unwrap_or("")),4=>("4 / 6  Create password","Use at least 12 characters (max 64)",""),5=>("5 / 6  Confirm password","Enter the same password again",""),6=>("6 / 6  Appearance","1: Light   2: Dark",if a.dark{"Dark"}else{"Light"}),7=>("Local account",a.account.as_ref().map_or("",|v|v.username()),""),_=>("Recovery required","Account data cannot be verified","")};
        c.title(x+24,y+68,heading,q.ink);c.text_limit(x+24,y+112,hint,q.muted,false,x+496);c.round(x+24,y+152,472,52,9,q.edge);c.round(x+25,y+153,470,50,8,q.sub);if a.stage==7{c.round(x+456,y+72,38,38,19,BLUE);c.round(x+469,y+79,12,12,6,WHITE);c.round(x+464,y+94,22,10,5,WHITE);}
        if matches!(a.stage,1|6){let options=if a.stage==1{["English (UK)","English (US)"]}else{["Light","Dark"]};let selected=if a.stage==1{a.region as usize}else{a.dark as usize};for(i,label)in options.iter().enumerate(){self.button(Rect{x:x+29+i*234,y:y+157,w:228,h:42},label,if i==selected{BLUE}else{q.panel},if i==selected{WHITE}else{q.ink});}}else if matches!(a.stage,4|5|7){let n=if a.stage==5{a.confirm_len}else{a.pass_len};let stars=[b'*';64];c.text_limit(x+36,y+165,core::str::from_utf8(&stars[..n]).unwrap_or(""),q.ink,false,x+488);}else{c.text_limit(x+36,y+165,value,q.ink,false,x+488);}
        c.text_limit(x+24,y+226,a.msg,q.muted,false,x+496);c.text_limit(x+24,y+256,"Local account - disk is not encrypted",q.muted,false,x+496);if (1..=6).contains(&a.stage){for i in 0..6{c.round(x+24+i*79,y+291,72,4,2,if i<a.stage as usize{TEAL}else{q.edge});}}else if a.stage==7{c.text_limit(x+24,y+281,"Hi5Central enrolment not available yet",q.muted,false,x+496);}
        if a.stage!=8{self.button(Rect{x:x+24,y:y+308,w:472,h:48},if a.stage==7{"Sign in (Enter)"}else if a.stage==6{"Create account (Enter)"}else{"Next (Enter)"},BLUE,WHITE);}
        self.button(Rect{x:x+368,y:y+364,w:128,h:28},"Power",[24,58,80],WHITE);self.power_draw();c.present();self.cursor_show();
    }
    fn auth_enter(&mut self){match self.auth.stage{
        1=>{self.auth.stage=2;self.auth.msg="Choose your local username";},
        2=>{if crate::account::valid_name(&self.auth.name[..self.auth.len]){self.auth.stage=3;self.auth.msg="Choose a computer name";}else{self.auth.msg="Invalid username";}},
        3=>{if crate::account::valid_name(&self.auth.host[..self.auth.host_len]){self.auth.stage=4;self.auth.msg="Create a unique test password";}else{self.auth.msg="Invalid computer name";}},
        4=>{if self.auth.pass_len>=12{self.auth.stage=5;self.auth.msg="Confirm password";}else{self.auth.msg="Minimum 12 characters";}},
        5=>{if self.auth.pass_len==self.auth.confirm_len&&self.auth.password[..self.auth.pass_len]==self.auth.confirm[..self.auth.confirm_len]{crate::account::wipe(&mut self.auth.confirm);self.auth.confirm_len=0;self.auth.stage=6;self.auth.msg="Choose appearance";}else{self.auth.clear_password();self.auth.stage=4;self.auth.msg="Passwords did not match - retry";}},
        6=>{self.auth.msg="Creating account - password derivation";self.draw();let a=crate::account::Account::new(&self.auth.name[..self.auth.len],&self.auth.host[..self.auth.host_len],self.auth.region,self.auth.dark,&self.auth.password[..self.auth.pass_len]);self.auth.clear_password();if let Some(a)=a{if self.store.create_account(&a){self.auth.account=Some(a);self.hi5fs=None;self.word_native=None;self.word_loaded=false;self.fs_view=false;self.auth.stage=7;self.auth.msg="Account created - sign in";serial::line("H5K: ACCOUNT_CREATED");}else{self.auth=Auth::new(&self.store);if self.auth.stage==0{self.auth.stage=1;}self.auth.msg="Account save failed - check data disk";}}else{self.auth.stage=4;self.auth.msg="Hardware entropy required - check VM CPU";}},
        7=>{if !self.auth.guard.permitted(p::ticks()){self.auth.clear_password();self.auth.msg="Wait before retrying - password cleared";serial::line("H5K: SECURITY2_LOGIN_BACKOFF_BLOCKED");self.draw();return;}self.auth.msg="Verifying password";self.draw();let ok=self.auth.account.is_some_and(|a|a.verify(&self.auth.password[..self.auth.pass_len]));self.auth.clear_password();let now=p::ticks();if ok{self.auth.guard.signed_in(now);self.auth.stage=0;self.dark=self.auth.dark;serial::line("H5K: ACCOUNT_LOGIN_OK");}else{let delay=self.auth.guard.rejected(now);self.auth.msg=match delay{300=>"Incorrect password - retry in 3 seconds",600=>"Incorrect password - retry in 6 seconds",1200=>"Incorrect password - retry in 12 seconds",2400=>"Incorrect password - retry in 24 seconds",4800=>"Incorrect password - retry in 48 seconds",_=>"Incorrect password - retry in 60 seconds"};serial::metric("H5K: SECURITY2_LOGIN_BACKOFF_TICKS=",delay);serial::line("H5K: ACCOUNT_LOGIN_REJECTED");}},
        _=>{}}
        self.draw();
    }
    fn auth_key(&mut self,key:u8){if key==0x1c{self.auth_enter();return;}let a=&mut self.auth;let ch=ascii(key,self.term.shift);if matches!(a.stage,1|6){if let Some(b'1'|b'2')=ch{let second=ch==Some(b'2');if a.stage==1{a.region=second as u8;}else{a.dark=second;}}}else{let (buf,len):(&mut[u8],&mut usize)=match a.stage{2=>(&mut a.name,&mut a.len),3=>(&mut a.host,&mut a.host_len),4|7=>(&mut a.password,&mut a.pass_len),5=>(&mut a.confirm,&mut a.confirm_len),_=>return};if key==0x0e{if *len>0{*len-=1;buf[*len]=0;}}else if let Some(b)=ch{if *len<buf.len(){buf[*len]=b;*len+=1;}}}self.draw();}
    fn lock_account(&mut self){self.lock_account_for(crate::account::Event::Locked);}
    fn lock_account_for(&mut self,reason:crate::account::Event){if self.auth.account.is_none()||self.auth.stage!=0{return;}self.exe20_approval=None;self.exe20_last_click=None;self.auth.guard.locked(p::ticks(),reason);self.power_menu=false;self.power_pending=None;if self.mode_preview.is_some(){self.finish_mode(false);}self.ctrl=false;self.alt=false;self.term.shift=false;self.notices=[None;6];self.pin_target=None;self.office_menu=None;if self.native[9].deadline!=0{speaker_off();self.native[9].deadline=0;}self.native[2].deadline=0;self.native[4].deadline=0;self.picker=None;self.slides_present=false;self.clear_browser_scripts();self.rmm.stop();self.runtime.clear();self.rt_selected=None;self.update_len=0;self.update_hash.fill(0);self.update_rollback_pending=false;self.context=None;self.notifications=false;self.task_switch=false;self.resize=None;self.file_search_focus=false;self.fs_len=0;self.fs_line.fill(0);self.fs_preview.clear();self.fs_confirm=None;self.motion=None;self.alt=false;self.alt_apps=[None;12];crate::trial::copied_session_close();self.copied_window=None;let _=self.take_window(App::WinCopied);if self.app==Some(App::WinCopied){self.app=None;}if self.app==Some(App::WinLive){crate::trial::live_close();self.app=None;}self.menu=false;self.search_focus=false;self.search_len=0;self.shell_notice=None;self.drag=None;self.word_clip.fill((0,0));self.word_clip.clear();self.file_clip=None;self.auth.clear_password();self.auth.stage=7;self.auth.msg="Enter your password";serial::line("H5K: ACCOUNT_LOCKED");if reason==crate::account::Event::IdleLocked{serial::line("H5K: SECURITY2_IDLE_LOCK");}self.draw();}
    // Legacy no-account VM mode is intentionally unchanged for development.
    // Authenticated installations require a recent sign-in for selected
    // privileged operations; stale sessions lock and require explicit retry.
    fn admin_action(&mut self)->bool{
        if self.auth.stage!=0{return false;}
        if self.auth.account.is_none(){return true;}
        let now=p::ticks();
        if !self.auth.guard.admin_fresh(now){self.lock_account_for(crate::account::Event::AdminReauth);self.auth.msg="Sign in again, then retry administrative action";serial::line("H5K: SECURITY2_ADMIN_REAUTH");self.draw();return false;}
        self.auth.guard.record(now,crate::account::Event::AdminAllowed);serial::line("H5K: SECURITY2_ADMIN_ALLOWED");true
    }
    fn hardware_open(&mut self){self.select(App::System);self.settings_tab=6;self.hardware_scroll=0;serial::line("H5K: HW8_DEVICE_MANAGER_OPEN");self.draw();}
    fn hardware_refresh(&mut self){self.hardware=crate::hardware::scan();self.hardware_capacity=self.store.data_capacity_bytes();self.hardware_scroll=0;crate::hardware::log(&self.hardware);self.draw();}
    fn hardware_rows(&self)->usize{self.win.h.saturating_sub(225).checked_div(24).unwrap_or(0).max(1)}
    fn hardware_draw(&self,q:Palette,x:usize,y:usize,right:usize){let c=&self.c;let cpu=crate::hardware::cpu();c.title(x,y,"Hi5 Device Manager",q.ink);c.text_limit(x,y+33,&alloc::format!("CPU package logical IDs: {} | Active: 1",cpu.package_logical),q.ink,false,right);
        c.text_limit(x,y+58,&alloc::format!("PCI devices: {} | APIC: {}",self.hardware.total,if cpu.apic{"yes"}else{"no"}),q.muted,false,right);
        c.text_limit(x,y+83,&self.hardware_capacity.map_or(alloc::string::String::from("No recognised SATA data disk"),|n|alloc::format!("Recognised SATA disk: {} MiB",n/1048576)),q.muted,false,right);
        c.text_limit(x,y+108,"PCI detection only; R refresh | PgUp/PgDn",q.muted,false,right);
        for(i,d)in self.hardware.devices.iter().skip(self.hardware_scroll).take(self.hardware_rows()).enumerate(){let line=alloc::format!("{:02x}:{:02x}.{} {:04x}:{:04x} {}",d.bus,d.device,d.function,d.vendor,d.product,d.kind());c.text_limit(x,y+137+i*24,&line,q.ink,false,right);}
        if self.hardware.total>self.hardware.devices.len(){c.text_limit(x,self.win.y+self.win.h-30,"Inventory display capped at 256 entries",q.muted,false,right);}
    }
    fn security_open(&mut self){self.select(App::System);self.settings_tab=4;serial::line("H5K: SECURITY2_DASHBOARD_OPEN");self.draw();}
    fn power_rect(&self)->Rect{let w=440.min(self.c.fb.width-20);let h=252;Rect{x:(self.c.fb.width-w)/2,y:(self.c.fb.height-h)/2,w,h}}
    fn unsaved_work(&self)->bool{self.native.iter().any(|n|n.dirty)||self.dirty||self.save_status==2||self.word.dirty||self.sheet_changed||self.sheet_len>0||self.slides.dirty||self.pdf.dirty||self.auth.stage>0&&self.auth.stage<7||self.app==Some(App::WinLive)}
    fn open_power(&mut self){self.pin_target=None;if self.native[9].deadline!=0{speaker_off();self.native[9].deadline=0;}self.native[2].deadline=0;self.native[4].deadline=0;self.rmm.cancel_input();
        if self.resize.is_some(){self.finish_resize(false);}if self.drag.is_some(){self.finish_drag();}
        if self.mode_preview.is_some(){self.finish_mode(false);}
        self.cancel_motion();self.context=None;self.notifications=false;self.task_switch=false;self.shell_notice=None;self.menu=false;self.search_focus=false;
        self.power_menu=true;self.power_pending=None;self.power_msg="Choose a power action";serial::line("H5K: GUI_POWER_MENU");self.draw();
    }
    fn power_request(&mut self,a:crate::power::Action){
        if (a==crate::power::Action::Restart&&!crate::power::restart_available())||(a==crate::power::Action::Shutdown&&!crate::power::shutdown_available()){
            self.power_msg="This firmware does not expose a supported power action";self.draw();return;
        }
        self.power_pending=Some(a);self.power_msg=if self.unsaved_work(){"Unsaved work will be lost. Cancel to save."}else{"Saved data will be retained. Continue?"};
        serial::line("H5K: GUI_POWER_CONFIRM");if self.unsaved_work(){serial::line("H5K: GUI_POWER_UNSAVED");}self.draw();
    }
    fn power_cancel(&mut self){self.power_menu=false;self.power_pending=None;serial::line("H5K: GUI_POWER_CANCELLED");self.draw();}
    fn power_commit(&mut self){
        let Some(a)=self.power_pending.take()else{return;};
        // Every persistent operation is synchronous; explicitly flush the
        // recognised data disk once more before discarding volatile state.
        if !self.store.flush_for_power(){self.power_msg="Data disk flush failed. Power action cancelled.";serial::line("H5K: POWER_FLUSH_FAILED");self.draw();return;}
        self.power_msg=if a==crate::power::Action::Restart{"Restarting Hi5OS..."}else{"Shutting down Hi5OS..."};self.draw();
        serial::line("H5K: POWER_STORAGE_FLUSHED");
        self.runtime.clear();self.rt_selected=None;self.rmm.stop();self.auth.clear_password();
        if self.app==Some(App::WinLive){crate::trial::live_close();self.app=None;}
        serial::line(if a==crate::power::Action::Restart{"H5K: POWER_RESTART_REQUEST"}else{"H5K: POWER_SHUTDOWN_REQUEST"});
        // Success never returns. If firmware declines, keep desktop usable.
        if let Err(e)=crate::power::execute(a){self.power_msg=e;serial::line("H5K: POWER_FIRMWARE_RETURNED");self.draw();}
    }
    fn power_draw(&self){
        if !self.power_menu{return;}let r=self.power_rect();let c=&self.c;
        c.frost(r.x,r.y,r.w,r.h,16,GLASS,RIM);c.title(r.x+18,r.y+10,match self.power_pending{Some(crate::power::Action::Restart)=>"Restart Hi5OS?",Some(crate::power::Action::Shutdown)=>"Shut down Hi5OS?",None=>"Power & session"},WHITE);
        c.text_limit(r.x+18,r.y+49,self.power_msg,SOFT,false,r.x+r.w-12);
        if self.power_pending.is_some(){
            c.text_limit(r.x+18,r.y+84,if self.unsaved_work(){"Save Notepad and Word first; Sheet is RAM-only."}else{"Native processes will stop and storage is flushed."},SOFT,false,r.x+r.w-12);
            c.control(r.x+18,r.y+164,190,42,"Cancel (Esc)",[24,58,80],WHITE);c.control(r.x+224,r.y+164,r.w-242,42,"Continue (Enter)",BLUE,WHITE);
        }else{
            c.control(r.x+18,r.y+80,190,38,"Restart (R)",if crate::power::restart_available(){BLUE}else{[24,58,80]},if crate::power::restart_available(){WHITE}else{SOFT});
            c.control(r.x+224,r.y+80,r.w-242,38,"Shut down (S)",if crate::power::shutdown_available(){BLUE}else{[24,58,80]},if crate::power::shutdown_available(){WHITE}else{SOFT});
            c.control(r.x+18,r.y+130,190,38,"Lock (L)",[24,58,80],if self.auth.stage==0&&self.auth.account.is_some(){WHITE}else{SOFT});
            c.control(r.x+224,r.y+130,r.w-242,38,"Cancel (Esc)",[24,58,80],WHITE);
            c.text_limit(r.x+18,r.y+190,"Sleep / hibernate not supported yet.",SOFT,false,r.x+r.w-12);
        }
    }
    fn power_key(&mut self,key:u8){if key==1{self.power_cancel();return;}if self.power_pending.is_some(){if key==0x1c{self.power_commit();}return;}match key{0x13=>self.power_request(crate::power::Action::Restart),0x1f=>self.power_request(crate::power::Action::Shutdown),0x26 if self.auth.stage==0&&self.auth.account.is_some()=>{self.power_cancel();self.lock_account();},_=>{}}}
    fn power_click(&mut self,x:usize,y:usize){let r=self.power_rect();if !r.hit(x,y){return;}let lx=x-r.x;let ly=y-r.y;if self.power_pending.is_some(){if (164..206).contains(&ly){if (18..208).contains(&lx){self.power_cancel();}else if lx>=224&&lx<r.w-18{self.power_commit();}}}else if (80..118).contains(&ly){if (18..208).contains(&lx){self.power_request(crate::power::Action::Restart);}else if lx>=224&&lx<r.w-18{self.power_request(crate::power::Action::Shutdown);}}else if (130..168).contains(&ly){if (18..208).contains(&lx)&&self.auth.stage==0&&self.auth.account.is_some(){self.power_cancel();self.lock_account();}else if lx>=224&&lx<r.w-18{self.power_cancel();}}}
    fn update_refresh(&mut self){
        self.update_rollback_pending=false;
        self.update_info=None;
        self.update_msg=match self.store.update_disk(){Ok(mut disk)=>match crate::update::state(&mut disk){Ok(s)=>{self.update_info=Some((disk.payload,s.map(|(_,s)|s))); "Update volume detected; verify trusted digest"},Err(e)=>e},Err(e)=>e};
    }
    fn update_open(&mut self){self.select(App::System);self.settings_tab=5;self.update_len=0;self.update_hash.fill(0);self.update_refresh();serial::line("H5K: HI5UPDATE_OPEN");self.draw();}
    fn update_draw(&self,q:Palette,x:usize,y:usize,right:usize){
        use crate::update_format as f;
        let c=&self.c;
        c.title(x,y,"Hi5Update",q.ink);self.button(Rect{x:right-112,y,w:106,h:29},"Restart",BLUE,WHITE);
        c.text_limit(x,y+32,if crate::update::candidate_boot(){"Running verified candidate"}else{"Running recovery baseline"},q.ink,false,right);
        if let Some((p,s))=self.update_info{
            c.text_limit(x,y+59,"Candidate release:",q.muted,false,x+170);c.num(x+172,y+59,p.release as u64,q.ink);
            c.text_limit(x,y+83,match s.map(|s|s.phase){None=>"Not staged",Some(f::STAGED)=>"Staged - restart VM to trial",Some(f::ATTEMPTED)=>"Trial - confirm or restart to roll back",Some(f::CONFIRMED)=>"Confirmed - retained on restart",Some(f::ROLLED_BACK)=>"Rolled back to immutable baseline",_=>"Unknown state"},q.ink,false,right);
        }else{c.text_limit(x,y+59,"No usable update volume",q.muted,false,right);}
        c.text_limit(x,y+111,"Enter trusted SHA-256 (64 hex characters)",q.muted,false,right);
        c.round(x,y+138,right-x-6,52,5,q.sub);let n=self.update_len.min(32);let m=self.update_len.saturating_sub(32);c.text_limit(x+6,y+140,core::str::from_utf8(&self.update_hash[..n]).unwrap_or(""),q.ink,false,right-8);c.text_limit(x+6,y+164,core::str::from_utf8(&self.update_hash[32..32+m]).unwrap_or(""),q.ink,false,right-8);
        let bw=((right-x-8)/4).max(1);for(i,t)in ["Refresh","Stage","Confirm","Rollback"].iter().enumerate(){self.button(Rect{x:x+i*bw,y:y+201,w:bw-3,h:31},t,if i==1{BLUE}else{q.sub},if i==1{WHITE}else{q.ink});}
        c.text_limit(x,y+242,self.update_msg,q.ink,false,right);
        c.text_limit(x,y+268,"Enter: stage | Ctrl+C: confirm | Ctrl+R: rollback",q.muted,false,right);
    }
    fn update_action(&mut self,action:u8){
        if self.auth.stage!=0{return;}
        if action==0{self.update_refresh();self.draw();return;}
        if !self.admin_action(){return;}
        if action==3&&!self.update_rollback_pending{self.update_rollback_pending=true;self.update_msg="Press Rollback again to restore baseline";self.draw();return;}
        self.update_rollback_pending=false;
        if action==1{
            self.update_msg="Verifying candidate SHA-256 - please do not power off";self.draw();
        }
        let result=(||->Result<(),&'static str>{
            let mut disk=self.store.update_disk()?;
            match action{1=>crate::update::stage(&mut disk,&self.update_hash[..self.update_len]),2=>crate::update::confirm(&mut disk),3=>crate::update::rollback(&mut disk),_=>Err("Unknown action")}
        })();
        self.update_refresh();
        self.update_msg=match result{Ok(())=>{let (msg,marker)=match action{1=>("Verified and staged. Restart the VM to trial.","H5K: HI5UPDATE_STAGED"),2=>("Trial confirmed. Candidate retained.","H5K: HI5UPDATE_CONFIRMED"),_=>("Rollback recorded. Restart the VM.","H5K: HI5UPDATE_ROLLBACK")};serial::line(marker);self.notify(msg);msg},Err(e)=>{serial::line("H5K: HI5UPDATE_REJECTED");e}};
        self.update_len=0;self.update_hash.fill(0);self.draw();
    }
    fn update_key(&mut self,key:u8){
        if self.ctrl{match key{0x2e=>self.update_action(2),0x13=>self.update_action(3),0x16=>self.update_action(0),_=>{}}return;}
        if key==0x1c{self.update_action(1);return;}self.update_rollback_pending=false;
        if key==0x0e{self.update_len=self.update_len.saturating_sub(1);}else if let Some(b)=ascii(key,self.term.shift){if b.is_ascii_hexdigit()&&self.update_len<64{self.update_hash[self.update_len]=b;self.update_len+=1;}}self.draw();
    }
    fn settings_sidebar(&self)->bool{self.win.w>=740}
    fn content_x(&self,a:App)->usize{self.win.x+22+if a==App::System&&self.settings_sidebar(){174}else{0}}
    fn runtime_rows(&self)->usize{self.win.h.saturating_sub(284).checked_div(27).unwrap_or(0).max(1).min(crate::runtime::LIMIT)}
    fn runtime_draw(&self,q:Palette){
        use crate::runtime::State;
        let c=&self.c;let r=self.win;let x=r.x+22;let y=r.y+58;let right=r.x+r.w-14;
        c.title(x,y,"Hi5Runtime 2.0",q.ink);
        c.text_limit(x+220,y+4,"Native processes",q.muted,false,right);
        c.text_limit(x,y+32,"CPU detected:",q.muted,false,x+140);c.num(x+145,y+32,crate::runtime::logical_cpus()as u64,q.ink);
        c.text_limit(x+210,y+32,"Active cores: 1",q.ink,false,right);
        let infos=self.runtime.info();let summary=alloc::format!("Processes: {}/{} | Threads: {} | Faults: {}",infos.len(),self.runtime.capacity(),infos.iter().map(|p|p.threads).sum::<usize>(),self.runtime.faults);c.text_limit(x,y+56,&summary,q.muted,false,right);
        let bw=(r.w-48)/6;for(i,t)in ["Counter","Thread","Pause","Resume","End","Fault"].iter().enumerate(){self.button(Rect{x:x+i*bw,y:y+82,w:bw-3,h:29},t,if i==0{BLUE}else{q.sub},if i==0{WHITE}else{q.ink});}
        c.text_limit(x,y+116,"PID / name",q.muted,false,x+170);c.text_limit(x+180,y+116,"State / threads",q.muted,false,x+320);c.text_limit(x+327,y+116,"Ticks",q.muted,false,x+396);c.text_limit(x+410,y+116,"KiB",q.muted,false,right);
        for(i,a)in infos.iter().skip(self.rt_scroll).take(self.runtime_rows()).enumerate(){let yy=y+140+i*27;c.round(x,yy,r.w-44,25,4,if self.rt_selected==Some(a.pid){q.edge}else{q.sub});
            c.num(x+4,yy+1,a.pid as u64,q.ink);c.text_limit(x+45,yy+1,a.name,q.ink,false,x+178);let state=match a.state{State::Ready=>"Ready",State::Sleeping=>"Sleep",State::Suspended=>"Paused",State::Exited=>"Exited",State::Faulted=>"Fault"};
            c.text_limit(x+182,yy+1,state,q.ink,false,x+273);c.num(x+282,yy+1,a.threads as u64,q.ink);c.num(x+329,yy+1,a.ticks,q.ink);c.num(x+410,yy+1,(a.bytes as u64+1023)/1024,q.ink);
        }
        if infos.is_empty(){c.text_limit(x,y+140,"No native processes - launch Counter",q.muted,false,right);}
        let sy=r.y+r.h-60;if let Some(a)=infos.iter().find(|a|Some(a.pid)==self.rt_selected){c.text_limit(x,sy-26,"Preemptions:",q.muted,false,x+125);c.num(x+128,sy-26,a.preemptions,q.ink);c.text_limit(x+230,sy-26,if matches!(a.state,State::Exited){"Exit:"}else{"Value:"},q.muted,false,x+303);c.num(x+305,sy-26,if a.state==State::Exited{a.code}else{a.value},q.ink);}
        c.text_limit(x,sy,self.rt_msg,q.muted,false,right);c.text_limit(x,sy+25,"B: service | Z: reap | I: IPC | P: sleep | PgUp/Dn",q.muted,false,right);
    }
    fn runtime_spawn(&mut self,p:crate::runtime::Program,arg:u64,file:&[u8])->Option<u32>{let pid=self.runtime.spawn(p,arg,file);if let Some(pid)=pid{self.rt_selected=Some(pid);self.rt_scroll=self.runtime.info().len().saturating_sub(self.runtime_rows());self.rt_msg="Native process launched";serial::metric("H5K: NATIVE_PROCESS_CREATED=",pid as u64);}else{self.rt_msg="Native process limit or allocation failure";}pid}
    fn runtime_key(&mut self,key:u8){
        use crate::runtime::Program;
        match key{
            0x2e=>{self.runtime_spawn(Program::Counter,0,&[]);},
            0x21=>{self.runtime_spawn(Program::Fault,0,&[]);},
            0x19=>{self.runtime_spawn(Program::Sleep,0,&[]);},
            0x30=>{if self.runtime_spawn(Program::Service,0,&[]).is_some(){self.rt_msg="Background heartbeat service launched";serial::line("H5K: RUNTIME2_SERVICE_LAUNCHED");}},
            0x2c=>{let n=self.runtime.reap_completed();if self.rt_selected.is_some_and(|id|!self.runtime.info().iter().any(|a|a.pid==id)){self.rt_selected=None;}self.rt_scroll=self.rt_scroll.min(self.runtime.info().len().saturating_sub(self.runtime_rows()));self.rt_msg=if n>0{"Completed processes reaped"}else{"No completed processes"};serial::metric("H5K: RUNTIME2_REAPED=",n as u64);},
            0x17=>{if let Some(pid)=self.runtime_spawn(Program::Receive,0,&[]){if self.runtime_spawn(Program::Send,pid as u64,&[]).is_none(){self.runtime.terminate(pid);self.rt_selected=None;}else{self.rt_selected=Some(pid);self.rt_msg="IPC sender/receiver launched";}}},
            0x14|0x1f|0x13|0x25=>{if let Some(pid)=self.rt_selected{let ok=match key{0x14=>self.runtime.thread(pid),0x1f=>self.runtime.suspend(pid),0x13=>self.runtime.resume(pid),_=>self.runtime.terminate(pid)};self.rt_msg=if ok{match key{0x14=>"Native thread created",0x1f=>"Process suspended",0x13=>"Process resumed",_=>"Process terminated; resources released"}}else{"Operation not available for this process"};if ok{serial::line(match key{0x14=>"H5K: NATIVE_THREAD_CREATED",0x1f=>"H5K: NATIVE_SUSPENDED",0x13=>"H5K: NATIVE_RESUMED",_=>"H5K: NATIVE_TERMINATED"});if key==0x25{self.rt_selected=None;self.rt_scroll=self.rt_scroll.min(self.runtime.info().len().saturating_sub(self.runtime_rows()));}}}},
            _=>{}
        }self.draw();
    }
    fn runtime_click(&mut self,x:usize,y:usize){let r=self.win;let bx=r.x+22;let yy=r.y+58;if x<bx{return;}if y>=yy+82&&y<yy+111{let bw=(r.w-48)/6;if let Some(k)=[0x2e,0x14,0x1f,0x13,0x25,0x21].get((x-bx)/bw){self.runtime_key(*k);return;}}
        if y>=yy+140&&y<yy+140+self.runtime_rows()*27{if let Some(a)=self.runtime.info().get(self.rt_scroll+(y-yy-140)/27){self.rt_selected=Some(a.pid);self.draw();}}
    }
    fn runtime_file(&mut self,path:&str){
        let result=(||->Result<alloc::vec::Vec<u8>,&'static str>{let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;let id=fs.resolve(self.fs_cwd,path).ok_or("File not found")?;let e=fs.entry(id).ok_or("File not found")?;if e.dir||e.len>4096{return Err("Reader supports files up to 4096 bytes");}let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;fs.read(&mut disk,id)})();
        match result{Ok(data)=>{if self.runtime_spawn(crate::runtime::Program::File,0,&data).is_some(){self.select(App::TaskManager);self.rt_msg="Native reader granted a read-only Hi5FS snapshot";serial::line("H5K: NATIVE_HI5FS_CAPABILITY");}else{self.fs_msg=self.rt_msg;}},Err(e)=>self.fs_msg=e}
    }
    fn fs_mount(&mut self,format:bool){self.exe20_approval=None;self.exe20_last_click=None;self.file_clip=None;
        if self.auth.stage!=0{return;}
        let Some(mut disk)=self.store.hi5disk()else{self.fs_msg="Recognised data disk required";return;};
        if self.native.iter().any(|n|n.dirty&&n.file.is_some())||self.word_native.is_some()&&self.word.dirty||self.sheet_native.is_some()&&self.sheet_changed||self.slides_native.is_some()&&self.slides.dirty||self.pdf_native.is_some()&&self.pdf.dirty{self.fs_msg="Save native Office changes before remount";return;}for n in self.native.iter_mut(){n.file=None;}self.native[11].archive_dir=crate::hi5fs::DOCUMENTS;self.native[11].archive_selected=None;self.native[11].archive_preview.clear();self.native[11].archive_page=0;self.native[11].archive_member_page=0;self.sheet_native=None;self.slides_native=None;self.pdf_native=None;if self.word_native.take().is_some(){self.word_loaded=false;}self.hi5fs=None;self.fs_selected=None;self.fs_confirm=None;self.fs_preview.clear();self.fs_scroll=0;self.fs_cwd=crate::hi5fs::HOME;
        let result=if format{crate::hi5fs::Fs::format(&mut disk,self.auth.account.as_ref().map_or("Local",|a|a.username()),crate::security::now().unwrap_or(0)).map(Some)}else{crate::hi5fs::Fs::mount(&mut disk)};
        match result{Ok(Some(fs))=>{let user=self.auth.account.as_ref().map_or("Local",|a|a.username());if !fs.entry(crate::hi5fs::HOME).is_some_and(|e|e.name()==user){self.fs_msg="Volume belongs to a different local workspace";return;}self.fs_msg=if fs.recovered{"Recovered previous valid generation"}else{"Hi5FS mounted - type help for commands"};serial::line(if fs.recovered{"H5K: HI5FS_RECOVERED"}else{"H5K: HI5FS_MOUNTED"});serial::metric("H5K: HI5FS_GENERATION=",fs.generation()as u64);serial::metric("H5K: HI5FS_VOLUME_VERSION=",fs.version()as u64);self.hi5fs=Some(fs);},Ok(None)=>self.fs_msg="Blank Hi5FS area - type init to create",Err(e)=>self.fs_msg=e}
    }
    fn fs_enter(&mut self){self.fs_view=true;self.file_search_focus=false;self.fs_len=0;self.fs_confirm=None;self.fs_preview.clear();if self.hi5fs.is_none(){self.fs_mount(false);}serial::line("H5K: HI5FS_EXPLORER");self.draw();}
    fn fs_ids(&self)->alloc::vec::Vec<u32>{let Some(fs)=&self.hi5fs else{return alloc::vec::Vec::new();};let mut entries:alloc::vec::Vec<_>=fs.entries().iter().filter(|e|e.parent==self.fs_cwd).collect();entries.sort_unstable_by(|a,b|b.dir.cmp(&a.dir).then(a.name().cmp(b.name())));entries.iter().map(|e|e.id).collect()}
    fn fs_rows(&self)->usize{self.win.h.saturating_sub(264).checked_div(27).unwrap_or(0).max(2).min(12)}
    fn fs_toolbar(&self,i:usize)->Rect{let r=self.win;let w=r.w.saturating_sub(44)/6;Rect{x:r.x+22+i*w,y:r.y+116,w:w.saturating_sub(5),h:28}}
    fn fs_draw(&self,q:Palette){
        let c=&self.c;let r=self.win;let x=r.x+22;let y=r.y+58;let right=r.x+r.w-14;
        c.title(x,y,match self.hi5fs.as_ref().map(|f|f.version()){Some(3)=>"Hi5FS 3.0",Some(2)=>"Hi5FS 2.0",_=>"Hi5FS"},q.ink);self.button(Rect{x:right-108,y,w:100,h:29},"Legacy",q.sub,q.ink);self.button(Rect{x:right-224,y,w:108,h:29},"Transfer",q.sub,q.ink);
        if let Some(fs)=&self.hi5fs{let path=fs.path(self.fs_cwd);c.text_limit(x,y+32,&path,q.ink,false,right);
            for(i,label)in ["Up","Home","Open","Import","Check","Archive"].iter().enumerate(){self.button(self.fs_toolbar(i),label,if i==2{BLUE}else{q.sub},if i==2{WHITE}else{q.ink});}
            if self.fs_preview.is_empty(){let ids=self.fs_ids();for(row,id)in ids.iter().skip(self.fs_scroll).take(self.fs_rows()).enumerate(){let e=fs.entry(*id).unwrap();let yy=y+91+row*27;c.round(x,yy,r.w-44,25,5,if self.fs_selected==Some(*id){q.edge}else{q.sub});c.text_limit(x+7,yy+1,if e.dir{"[DIR]"}else{"[FILE]"},q.muted,false,x+65);c.text_limit(x+65,yy+1,e.name(),q.ink,false,right-104);if !e.dir{c.num(right-93,yy+1,e.len as u64,q.muted);}else{c.text_limit(right-93,yy+1,"Folder",q.muted,false,right);}}}
            else{let text=core::str::from_utf8(&self.fs_preview).unwrap_or("Binary file - use Hi5Word for .h5doc");for(i,line)in text.lines().take(self.fs_rows()).enumerate(){c.text_limit(x,y+91+i*27,line,q.ink,false,right);}}
            let sy=r.y+r.h-114;let info=alloc::format!("{} MiB used / {} MiB total",fs.used_blocks()as u64*512/1048576,fs.capacity_bytes()/1048576);c.text_limit(x,sy,if fs.readonly{"Read-only after I/O failure; remount"}else{&info},q.muted,false,right);
        }else{c.text_limit(x,y+39,"Native volume is not mounted.",q.ink,false,right);self.button(Rect{x,y:y+75,w:140,h:34},"Mount",BLUE,WHITE);self.button(Rect{x:x+150,y:y+75,w:150,h:34},"Initialise",q.sub,q.ink);c.text_limit(x,y+126,"Initialise only a completely blank reserved area.",q.muted,false,right);c.text_limit(x,y+152,"Existing documents and system data are untouched.",q.muted,false,right);}
        let sy=r.y+r.h-82;c.round(x,sy,r.w-44,31,6,q.sub);c.text_limit(x+7,sy+4,if self.fs_len==0{"Command: help | Ctrl+C/X/V files"}else{core::str::from_utf8(&self.fs_line[..self.fs_len]).unwrap_or("")},q.ink,false,right-4);
        c.text_limit(x,r.y+r.h-43,self.fs_msg,q.muted,false,right);
    }
    fn fs_open_id(&mut self,id:u32){
        let Some(fs)=&self.hi5fs else{return;};let Some(e)=fs.entry(id).copied()else{return;};
        self.fs_confirm=None;self.fs_preview.clear();
        if e.dir{self.fs_cwd=id;self.fs_selected=None;self.fs_scroll=0;self.fs_msg="Directory opened";self.exe20_click_points();serial::line("H5K: HI5FS_DIRECTORY_OPEN");return;}
        if e.name().to_ascii_lowercase().ends_with(".exe"){
            self.fs_selected=Some(id);
            self.exe20_request(id);return;
        }
        if e.name().to_ascii_lowercase().ends_with(".msi"){
            self.fs_preview=b"MSI package: experimental Hi5Compat installer\nFor the exact qualified Chrome MSI only:\nwininit chrome\nmsiplan chrome; documents/chrome.msi\nmsiprepare chrome; documents/chrome.msi\nchromeinstall\nThis is an isolated installation attempt, not a completed MSI transaction.".to_vec();self.fs_msg="MSI selected - inspect and explicitly launch";return;
        }
        if crate::hi5archive::supported(e.name()){self.archive_open(Some(id),e.parent,true);return;}
        let Some(mut disk)=self.store.hi5disk()else{self.fs_msg="Data disk unavailable";return;};
        if e.len as usize>crate::hi5fs::BUFFERED_MAX{let mut preview=[0u8;1024];match fs.read_at(&mut disk,id,0,&mut preview){Ok(())=>{self.fs_preview=preview.iter().map(|&b|if b==10||(32..127).contains(&b){b}else{b'.'}).collect();self.fs_msg="Large file preview (unverified range); use check for checksum";},Err(e)=>self.fs_msg=e}return;}
        match fs.read(&mut disk,id){Ok(v)=>{if e.name().to_ascii_lowercase().ends_with(".h5doc"){
                if self.word.dirty{self.fs_msg="Save current Hi5Word document first";return;}
                if let Some(word)=crate::office::Word::decode(&v){self.word=word;self.word_loaded=true;self.word_native=Some(id);self.word_scroll=0;self.word_msg="Native Hi5FS document opened";serial::line("H5K: HI5FS_WORD_OPEN");self.select(App::Word);return;}self.fs_msg="Invalid .h5doc document";
            }else if [".bmp",".png",".jpg",".jpeg"].iter().any(|ext|e.name().to_ascii_lowercase().ends_with(ext)){
                if let Some(image)=Hi5Image::decode(&v){self.native[0].input=alloc::string::String::from(e.name());self.native[0].image=Some(image);self.native[0].zoom=100;self.native[0].undo_image=None;self.native[0].crop_mode=false;self.native[0].resize_mode=false;self.native[0].msg=alloc::string::String::from("Image opened from Hi5Explorer");self.select(App::Native(0));return;}self.fs_msg="Unsupported or damaged image";
            }else if e.name().to_ascii_lowercase().ends_with(".h5slide"){
                if self.slides.dirty{self.fs_msg="Save current presentation first";return;}if let Some(p)=crate::office_pages::Pages::decode(&v){self.slides=p;self.slides_native=Some(id);self.pages_msg="Presentation opened";serial::line("H5K: OFFICE_SLIDES_LOADED");self.select(App::Slides);return;}self.fs_msg="Invalid presentation";
            }else if e.name().to_ascii_lowercase().ends_with(".pdf"){
                if self.pdf.dirty{self.fs_msg="Save current PDF first";return;}if let Some(p)=crate::office_pages::Pages::from_pdf(&v){self.pdf=p;self.pdf_native=Some(id);self.pages_msg="PDF opened";serial::line("H5K: OFFICE_PDF_LOADED");self.select(App::Pdf);return;}self.fs_msg="Unsupported PDF - only Hi5PDF generated files";
            }else if e.name().to_ascii_lowercase().ends_with(".pptx"){if self.slides.dirty{self.fs_msg="Save current presentation first";return;}if let Some(p)=crate::office_pages::Pages::from_pptx(&v){self.slides=p;self.slides_native=None;self.pages_msg="PPTX opened - Save As native presentation";serial::line("H5K: OFFICE_PPTX_LOADED");self.select(App::Slides);return;}self.fs_msg="Unsupported or damaged PPTX - Hi5Slides exports only";
            }else if e.name().to_ascii_lowercase().ends_with(".csv"){
                if self.sheet_changed||self.sheet_len>0{self.fs_msg="Save current workbook first";return;}
                match crate::sheet::Sheet::from_csv(&v){Ok(sheet)=>{self.sheet=sheet;self.sheet_native=None;self.sheet_cell=0;self.sheet_len=0;self.sheet_changed=false;self.sheet_msg="CSV opened as values - Save As native workbook";serial::line("H5K: OFFICE_CSV_OPENED");self.select(App::Sheet);return;},Err(e)=>self.fs_msg=e}
            }else if e.name().to_ascii_lowercase().ends_with(".xlsx"){
                if self.sheet_changed||self.sheet_len>0{self.fs_msg="Save current workbook first";return;}
                match crate::sheet::Sheet::from_xlsx(&v){Ok(sheet)=>{self.sheet=sheet;self.sheet_native=None;self.sheet_cell=0;self.sheet_len=0;self.sheet_changed=false;self.sheet_msg="XLSX opened - Save As native workbook";serial::line("H5K: OFFICE_XLSX_OPENED");let encoded=self.sheet.encode();serial::metric("H5K: OFFICE_XLSX_IMPORT_CRC=",crate::office::crc(&encoded[..encoded.len()-4])as u64);self.select(App::Sheet);return;},Err(e)=>self.fs_msg=e}
            }else if e.name().to_ascii_lowercase().ends_with(".h5sheet"){
                if self.sheet_changed||self.sheet_len>0{self.fs_msg="Save current workbook first";return;}
                if let Some(sheet)=crate::sheet::Sheet::decode(&v){self.sheet=sheet;self.sheet_native=Some(id);self.sheet_cell=0;self.sheet_len=0;self.sheet_changed=false;self.sheet_msg="Workbook opened from Hi5FS";serial::line("H5K: OFFICE_SHEET_LOADED");self.select(App::Sheet);return;}self.fs_msg="Invalid .h5sheet workbook";
            }else{self.fs_preview=v.into_iter().take(1024).map(|b|if b==10||(32..127).contains(&b){b}else{b'.'}).collect();self.fs_msg="File preview (first 1024 bytes); type ls to return";serial::line("H5K: HI5FS_FILE_READ");}},Err(e)=>self.fs_msg=e}
    }
    fn fs_import(&mut self)->Result<(),&'static str>{
        let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;let now=crate::security::now().unwrap_or(0);
        let folder=match fs.child(crate::hi5fs::DOCUMENTS,"Legacy"){Some(id)=>{if !fs.entry(id).is_some_and(|e|e.dir){return Err("Legacy name already occupied");}id},None=>fs.mkdir(&mut disk,crate::hi5fs::DOCUMENTS,"Legacy",now)?};
        for i in 0..FILE_COUNT{if fs.child(folder,NAMES[i]).is_none(){if let Some(data)=self.store.legacy_note(i){fs.create(&mut disk,folder,NAMES[i],&data,now)?;}}}
        let mut b=alloc::vec![0u8;131072];for i in 0..4{for docx in [false,true]{let name=if docx{crate::office::DOCX_NAMES[i]}else{crate::office::NAMES[i]};if fs.child(folder,name).is_none(){if let Some(n)=self.store.load_office(i,docx,&mut b){fs.create(&mut disk,folder,name,&b[..n],now)?;}}}}
        self.fs_cwd=folder;self.fs_scroll=0;self.fs_selected=None;serial::line("H5K: HI5FS_LEGACY_IMPORTED");Ok(())
    }
    // Read-only PE32 preflight on a CRC-verified native file. Does not map or execute it.
    // Run approved guest registry fixtures in a private app namespace. Commit only
    // after the full x86/x64 round-trip succeeds, never from inside an interrupt.
    fn live_registry_action(&mut self,arg:&str){
        if self.auth.stage!=0{return;}
        self.fs_preview.clear();self.fs_scroll=0;
        let result=(||->Result<&'static str,&'static str>{
            let (app,mode)=arg.split_once(';').ok_or("Usage: regliveprobe app; write/read")?;
            let app=crate::wincompat::app_id(app.trim())?;let mode=mode.trim();
            if !matches!(mode,"write"|"read"){return Err("Use write or read");}
            if mode=="write"&&!self.admin_action(){return Err("Reauthenticate first");}
            let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let root=fs.child(crate::hi5fs::HOME,"WinCompat").ok_or("Run wininit first")?;
            let folder=fs.child(root,&app).filter(|id|fs.entry(*id).is_some_and(|e|e.dir&&e.owner==1)).ok_or("Run wininit app first")?;
            let existing=fs.child(folder,"live-registry.h5r");
            let hive=if let Some(id)=existing{if !fs.entry(id).is_some_and(|e|!e.dir&&e.owner==1&&e.len<=110000){return Err("Invalid live registry file");}
                crate::live_registry::Hive::decode(&fs.read(&mut disk,id)?).map_err(|_|"Invalid live registry record")?
            }else{crate::live_registry::Hive::new()};
            if mode=="write"&&existing.is_some(){return Err("Registry already exists; use read or a fresh test app");}
            if mode=="read"&&existing.is_none(){return Err("No live registry installed");}
            let before=hive.encode();
            let hive=crate::x86_trial::shared_registry_probe(hive,mode=="write")?;
            let hive=crate::trial::shared_registry_probe(hive)?;
            let hive=crate::x86_trial::shared_registry_probe(hive,false)?;
            let bytes=hive.encode();
            if mode=="write"{
                let id=fs.create(&mut disk,folder,"live-registry.h5r",&bytes,crate::security::now().unwrap_or(0))?;
                if fs.read(&mut disk,id)?!=bytes{return Err("Live registry readback mismatch");}
                serial::line("H5K: LIVE_REGISTRY_COMMITTED");Ok("x86/x64 private registry committed")
            }else{if bytes!=before{return Err("Read probe changed the hive");}
                serial::line("H5K: LIVE_REGISTRY_REOPEN_OK");Ok("x86/x64 private registry verified; no persistent changes")}
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::write("H5K: LIVE_REGISTRY_REJECTED|");serial::line(e);e}};
    }
    fn exe21_persist_action(&mut self,arg:&str){
        if self.auth.stage!=0{return;}
        if arg=="write"&&!self.admin_action(){return;}
        let result=(||->Result<&'static str,&'static str>{
            if !matches!(arg,"write"|"read"){return Err("Use exe21persist write/read");}
            let user=self.auth.account.as_ref().map_or("Local",|a|a.username());
            let disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;
            if !fs.entry(crate::hi5fs::HOME).is_some_and(|e|e.name()==user){return Err("Wrong workspace");}
            let top=fs.child(crate::hi5fs::HOME,"WinCompat").ok_or("Run wininit fileprobe first")?;
            let app=fs.child(top,"fileprobe").ok_or("Run wininit fileprobe first")?;
            let root=fs.child(app,"drive-c").ok_or("Private C drive missing")?;
            let fs=self.hi5fs.take().ok_or("Mount Hi5FS first")?;
            let result=crate::trial::persistent_file_probe64(fs,disk,root,arg=="write");
            let mut disk=self.store.hi5disk().ok_or("Remount data disk")?;
            self.hi5fs=crate::hi5fs::Fs::mount(&mut disk)?;
            if self.hi5fs.is_none(){return Err("Persistent x64 remount failed");}
            self.fs_cwd=crate::hi5fs::HOME;self.fs_selected=None;self.file_clip=None;
            result?;serial::line("H5K: EXE21_REMOUNT_OK");Ok("Persistent x64 file diagnostic passed")
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::write("H5K: EXE21_ERROR|");serial::line(e);e}};
    }
    fn pe32_persist_action(&mut self,arg:&str){
        if self.auth.stage!=0{return;}
        if arg=="write"&&!self.admin_action(){return;}
        let result=(||->Result<&'static str,&'static str>{
            if !matches!(arg,"write"|"read"){return Err("Use pe32persist write/read");}
            let user=self.auth.account.as_ref().map_or("Local",|a|a.username());
            let disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;
            if !fs.entry(crate::hi5fs::HOME).is_some_and(|e|e.name()==user){return Err("Volume belongs to another workspace");}
            let top=fs.child(crate::hi5fs::HOME,"WinCompat").ok_or("Run wininit fileprobe first")?;
            let app=fs.child(top,"fileprobe").ok_or("Run wininit fileprobe first")?;
            let root=fs.child(app,"drive-c").ok_or("Private C drive missing")?;
            // Transfer sole catalogue ownership to foreground session. Remount even on failure,
            // so no stale desktop catalogue can overwrite a committed guest transaction.
            let fs=self.hi5fs.take().ok_or("Mount Hi5FS first")?;
            let trial=crate::x86_trial::persistent_file_probe(fs,disk,root,arg=="write");
            let mut disk=self.store.hi5disk().ok_or("Remount Hi5FS after native trial")?;
            self.hi5fs=crate::hi5fs::Fs::mount(&mut disk)?;
            if self.hi5fs.is_none(){return Err("Native volume remount failed");}
            self.fs_cwd=crate::hi5fs::HOME;self.fs_selected=None;self.file_clip=None;
            trial?;
            serial::line("H5K: PE32_PERSIST_REMOUNT_OK");
            Ok("Persistent native file diagnostic passed")
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::write("H5K: PE32_PERSIST_REJECTED|");serial::line(e);e}};
    }
    fn pe32_disk_probe_action(&mut self,arg:&str){
        if self.auth.stage!=0{return;}
        if arg=="prepare"&&!self.admin_action(){return;}
        let result=(||->Result<&'static str,&'static str>{
            let user=self.auth.account.as_ref().map_or("Local",|a|a.username());
            let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            if arg=="prepare"{
                let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;
                if !fs.entry(crate::hi5fs::HOME).is_some_and(|e|e.name()==user){return Err("Volume belongs to another workspace");}
                let name="pe32-disk-probe.exe";
                if fs.child(crate::hi5fs::DOCUMENTS,name).is_some(){return Err("Fixture already exists");}
                let id=fs.create(&mut disk,crate::hi5fs::DOCUMENTS,name,crate::pe32_sparse::DISK_FILE,crate::security::now().unwrap_or(0))?;
                fs.verify_file(&mut disk,id)?;
                serial::line("H5K: PE32_DISK_FIXTURE_COMMITTED");return Ok("Pinned sparse diagnostic stored");
            }
            if arg!="run"{return Err("Use pe32diskprobe prepare/run");}
            let fs=crate::hi5fs::Fs::mount(&mut disk)?.ok_or("Mount Hi5FS first")?;
            if !fs.entry(crate::hi5fs::HOME).is_some_and(|e|e.name()==user){return Err("Volume belongs to another workspace");}
            let id=fs.child(crate::hi5fs::DOCUMENTS,"pe32-disk-probe.exe").ok_or("Prepare sparse disk fixture first")?;
            crate::x86_trial::sparse_disk_probe(fs,disk,id)?;
            Ok("Native disk-backed PE32 diagnostic passed")
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::write("H5K: PE32_DISK_PROBE_REJECTED|");serial::line(e);e}};
    }
    fn pe32_native_file_action(&mut self){
        if self.auth.stage!=0{return;}
        let result=(||->Result<&'static str,&'static str>{
            let user=self.auth.account.as_ref().map_or("Local",|a|a.username());
            let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let fs=crate::hi5fs::Fs::mount(&mut disk)?.ok_or("Mount Hi5FS first")?;
            if !fs.entry(crate::hi5fs::HOME).is_some_and(|e|e.name()==user){return Err("Volume belongs to another workspace");}
            let folder=fs.child(crate::hi5fs::DOCUMENTS,"hi5share").ok_or("Create Documents/hi5share first")?;
            crate::x86_trial::native_file_probe(fs,disk,folder)?;
            Ok("Native x86 streamed file fixture passed")
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::write("H5K: PE32_NATIVE_FILE_REJECTED|");serial::line(e);e}};
    }
    fn pe32_plan_action(&mut self,arg:&str){
        if self.auth.stage!=0{return;}self.fs_preview.clear();self.fs_scroll=0;
        let result=(||->Result<&'static str,&'static str>{
            let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;
            let id=fs.resolve(self.fs_cwd,arg.trim()).ok_or("PE32 file not found")?;
            let e=fs.entry(id).ok_or("PE32 file missing")?;if e.dir||e.owner!=1{return Err("Select a user PE32 file");}
            let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;fs.verify_file(&mut disk,id)?;
            let staged=crate::pe32_pages::Image::open(e.len as u64,|off,b|fs.read_at(&mut disk,id,off,b))?;
            let mut page=[0u8;4096];let mut samples=0u64;
            for section in &staged.plan.sections{
                if section.flags&0x40000000==0{continue;}
                for rva in [section.rva,section.rva+((section.mapped-1)/4096)*4096]{
                    staged.page(rva,&mut page,|off,b|fs.read_at(&mut disk,id,off,b))?;samples+=1;
                }
            }
            serial::metric("H5K: PE32_FILE_PAGE_SAMPLES=",samples);
            let p=staged.plan;
            let supported=p.imports.iter().filter(|i|!i.delayed&&crate::pe32::api(&i.dll,&i.symbol).is_some()).count();
            use core::fmt::Write;
            let mut preview=alloc::format!("PE32 read-only plan | {}\nImage {} bytes | {} imports ({} bridge matches)\nResources {} bytes | proposed eager {} bytes\nNot mapped or executable\n",e.name(),p.image,p.imports.len(),supported,p.resource_bytes,p.eager_bytes);
            for i in p.imports.iter().take(64){let _=writeln!(preview,"{}!{}{}",i.dll,i.symbol,if i.delayed{" (delay)"}else{""});}
            serial::metric("H5K: PE32_PLAN_IMAGE=",p.image as u64);serial::metric("H5K: PE32_PLAN_IMPORTS=",p.imports.len()as u64);serial::metric("H5K: PE32_PLAN_RESOURCE=",p.resource_bytes as u64);
            serial::line("H5K: PE32_PLAN_OK");self.fs_preview=preview.into_bytes();Ok("PE32 plan inspected; execution not authorised")
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::write("H5K: PE32_PLAN_REJECTED|");serial::line(e);e}};
    }
    fn chrome_install_action(&mut self,arg:&str){
        if self.auth.stage!=0||!self.admin_action(){return;}
        self.fs_preview.clear();self.fs_scroll=0;
        let result=(||->Result<&'static str,&'static str>{
            if !arg.is_empty(){return Err("Stage the MSI with msiprepare chrome; path, then type chromeinstall");}
            if crate::security::entropy_status()==0{return Err("Installer requires CPU entropy (RDRAND/RDSEED)");}
            if crate::heap::capacity()<512*1024*1024{return Err("Installer attempt needs a larger VM (2 GiB or more)");}
            let user=self.auth.account.as_ref().map_or("Local",|a|a.username());
            let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;
            if !fs.entry(crate::hi5fs::HOME).is_some_and(|e|e.name()==user){return Err("Volume belongs to another workspace");}
            let top=fs.child(crate::hi5fs::HOME,"WinCompat").ok_or("Run wininit chrome first")?;
            let app=fs.child(top,"chrome").ok_or("Run wininit chrome first")?;
            if !fs.entry(app).is_some_and(|e|e.dir&&e.owner==1){return Err("Invalid Chrome workspace");}
            let root=fs.child(app,"drive-c").ok_or("Private installer C drive missing")?;
            let staged=fs.child(app,"chrome-bootstrap.exe").ok_or("Run msiprepare chrome; path first")?;
            if !fs.entry(staged).is_some_and(|e|!e.dir&&e.owner==1&&e.len==175186864){return Err("Unexpected staged installer length");}
            if fs.child(app,"chrome-stage.txt").is_none(){return Err("MSI staging not completed");}
            fs.verify_file(&mut disk,staged)?;
            let (size,expected)=crate::pe32_sparse::chrome_full_expected().ok_or("No qualified full installer identity")?;
            let mut pack=alloc::vec::Vec::new();
            pack.try_reserve_exact(size).map_err(|_|"Insufficient RAM for original installer backing")?;
            pack.extend_from_slice(b"H5CHENT1");
            for v in [175186864u32,1,0,175186864]{pack.extend_from_slice(&v.to_le_bytes());}
            pack.resize(size,0);
            for (i,b) in pack[24..].chunks_mut(64*1024).enumerate(){fs.read_at(&mut disk,staged,(i*64*1024)as u64,b)?;}
            if crate::update_sha::digest(&pack)!=expected{return Err("Staged installer changed; exact qualified MSI required");}
            serial::line("H5K: CHROME_MANUAL_SOURCE_VERIFIED");
            let now=crate::security::now().unwrap_or(0);
            // The projected executable path refers to the exact verified staged PE.
            let exe=if let Some(id)=fs.child(root,"installer.exe"){
                if !fs.entry(id).is_some_and(|e|!e.dir&&e.owner==1&&e.len==175186864){return Err("Existing private installer invalid");}
                fs.verify_file(&mut disk,id)?;
                let mut sha=crate::update_sha::Sha256::new();sha.update(&pack[..24]);
                let mut b=[0u8;4096];let mut off=0usize;
                while off<175186864{let n=(175186864-off).min(b.len());fs.read_at(&mut disk,id,off as u64,&mut b[..n])?;sha.update(&b[..n]);off+=n;}
                if sha.finish()!=expected{return Err("Existing private installer differs from pinned source");}
                id
            }else{fs.create_stream(&mut disk,root,"installer.exe",175186864,now,|off,b|{
                let a=24+off as usize;b.copy_from_slice(pack.get(a..a+b.len()).ok_or("Installer backing range")?);Ok(())
            })?};
            fs.verify_file(&mut disk,exe)?;
            let hive=if let Some(id)=fs.child(app,"installer-attempt.h5r"){
                if !fs.entry(id).is_some_and(|e|!e.dir&&e.owner==1&&e.len<=110000){return Err("Private installer hive invalid");}
                crate::live_registry::Hive::decode(&fs.read(&mut disk,id)?).map_err(|_|"Private installer hive invalid")?
            }else{crate::live_registry::Hive::new()};
            // Transfer ownership of the catalogue; remount even on rejection.
            let fs=self.hi5fs.take().ok_or("Mount Hi5FS first")?;
            serial::line("H5K: CHROME_MANUAL_ATTEMPT_BEGIN");
            let attempt=crate::x86_trial::manual_chrome_attempt(&pack,fs,disk,root,hive);
            drop(pack);
            let mut disk=self.store.hi5disk().ok_or("Remount Hi5FS after installer attempt")?;
            self.hi5fs=crate::hi5fs::Fs::mount(&mut disk)?;
            let fs=self.hi5fs.as_mut().ok_or("Installer volume remount failed")?;
            self.fs_cwd=crate::hi5fs::HOME;self.fs_selected=None;self.file_clip=None;
            let (report,hive)=attempt?;
            let bytes=hive.encode();
            if let Some(id)=fs.child(app,"installer-attempt.h5r"){fs.write(&mut disk,id,&bytes,now)?;}else{fs.create(&mut disk,app,"installer-attempt.h5r",&bytes,now)?;}
            let text=alloc::format!("Chrome installer attempt (not an MSI transaction)\n{}\nPrivate C drive and diagnostic hive retained.\nChrome is NOT registered as installed.\n",report);
            if let Some(id)=fs.child(app,"installer-attempt.txt"){fs.write(&mut disk,id,text.as_bytes(),now)?;}else{fs.create(&mut disk,app,"installer-attempt.txt",text.as_bytes(),now)?;}
            self.fs_preview=text.into_bytes();
            serial::line("H5K: CHROME_MANUAL_REPORT_SAVED");Ok("Installer attempt recorded; see report (not installed)")
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::write("H5K: CHROME_MANUAL_REJECTED|");serial::line(e);e}};
    }
    fn wc56_action(&mut self,cmd:&str,arg:&str){
        if self.auth.stage!=0{return;}
        if matches!(cmd,"msiprepare"|"msiactions")&&!self.admin_action(){return;}
        self.fs_preview.clear();self.fs_scroll=0;
        let result=(||->Result<&'static str,&'static str>{
            let (app,source)=arg.split_once(';').unwrap_or((arg,""));let app=crate::wincompat::app_id(app.trim())?;
            let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let root=fs.child(crate::hi5fs::HOME,"WinCompat").ok_or("Run wininit first")?;
            let folder=fs.child(root,&app).filter(|&id|fs.entry(id).is_some_and(|e|e.dir&&e.owner==1)).ok_or("Run wininit app first")?;
            if cmd=="msiregprobe"{
                if !source.trim().is_empty(){return Err("Unexpected probe argument");}
                let id=fs.child(folder,"msi-registry.h5r").ok_or("Install declarative fixture first")?;
                let reg=crate::wincompat::Registry::decode(&fs.read(&mut disk,id)?)?;
                if !crate::trial::registry_probe(reg){return Err("Live registry probe failed");}
                serial::line("H5K: WC6_LIVE_REGISTRY_OK");return Ok("Private installed registry read through guest API");
            }
            let id=fs.resolve(self.fs_cwd,source.trim()).ok_or("MSI file not found")?;
            let e=*fs.entry(id).ok_or("MSI file missing")?;if e.dir||e.owner!=1{return Err("Select a user MSI");}
            fs.verify_file(&mut disk,id)?;
            struct Input<'a>{fs:&'a crate::hi5fs::Fs,disk:&'a mut crate::disk::Hi5Disk,id:u32,len:u64}
            impl crate::msi_file::Source for Input<'_>{fn len(&self)->u64{self.len}fn read_at(&mut self,off:u64,out:&mut[u8])->Result<(),&'static str>{self.fs.read_at(self.disk,self.id,off,out)}}
            let inv=crate::msi_file::inventory(&mut Input{fs,disk:&mut disk,id,len:e.len as u64})?;
            let p=crate::msi_actions::inventory(&inv)?;
            if cmd=="msiactions"{
                if fs.child(folder,"msi-registry.h5r").is_some(){return Err("Package already installed");}
                let reg=crate::msi_actions::execute(&inv,&p)?;
                fs.create(&mut disk,folder,"msi-registry.h5r",&reg.encode(),crate::security::now().unwrap_or(0))?;
                serial::line("H5K: WC6_ACTIONS_COMMITTED");return Ok("Restricted declarative actions applied");
            }
            use core::fmt::Write;
            let mut preview=alloc::format!("{} | MSI action inventory (not installed)\n{} sequence rows | {} custom actions\n",p.property("ProductName").unwrap_or("Unnamed"),p.steps.len(),p.actions.len());
            serial::metric("H5K: WC5_ACTIONS=",p.actions.len()as u64);serial::metric("H5K: WC5_STEPS=",p.steps.len()as u64);
            for a in &p.actions{let _=writeln!(preview,"{} (type {})",a.name,a.ty);serial::line(&alloc::format!("H5K: WC5_ACTION|{}|{}",a.name,a.ty));}
            for step in &p.steps{serial::line(&alloc::format!("H5K: WC5_SEQUENCE|{}|{}",step.action,step.sequence));}
            for v in &inv.payloads{serial::line(&alloc::format!("H5K: WC5_BINARY|{}|{}",v.name,v.bytes));}
            self.fs_preview=preview.into_bytes();
            if cmd=="msiplan"{serial::line("H5K: WC5_PLAN_OK");return Ok("MSI plan inspected; no actions executed");}
            // Stage only the two actual embedded PE payloads named in this lab.
            // No executable/custom-action execution or installed-state mutation.
            if app!="chrome"||p.property("ProductName")!=Some("Google Chrome")||p.binary.len()!=2||!p.actions.iter().any(|a|a.name=="DoInstall"&&a.ty==3074&&a.source=="GoogleChromeInstaller"){return Err("Not the expected Chrome installer plan");}
            let wanted=[("Binary.GoogleChromeInstaller","chrome-bootstrap.exe"),("Binary.MsiInstallerCustomActionDll","chrome-action.dll")];
            if fs.child(folder,"chrome-stage.txt").is_some(){return Err("Already staged; use a fresh lab workspace");}
            for (stream,name) in wanted{
                if fs.child(folder,name).is_some(){return Err("Existing staged file; use fresh workspace");}
                let v=inv.payloads.iter().find(|v|v.name==stream).ok_or("Missing embedded installer")?;
                let mut head=[0u8;64];v.read(0,&mut head,|off,b|fs.read_at(&mut disk,id,off,b))?;
                if &head[..2]!=b"MZ"{return Err("Embedded payload is not PE");}let pe=u32::from_le_bytes(head[60..64].try_into().unwrap())as u64;
                let mut h=[0u8;26];v.read(pe,&mut h,|off,b|fs.read_at(&mut disk,id,off,b))?;
                if &h[..4]!=b"PE\0\0"||!matches!(u16::from_le_bytes([h[4],h[5]]),0x14c|0x8664)||!matches!(u16::from_le_bytes([h[24],h[25]]),0x10b|0x20b){return Err("Unsupported embedded PE header");}
                serial::line(&alloc::format!("H5K: WC6_PE|{}|{:04x}|{}",name,u16::from_le_bytes([h[4],h[5]]),v.bytes));
                let mut sha=crate::update_sha::Sha256::new();
                let new=fs.create_derived(&mut disk,id,folder,name,v.bytes as usize,crate::security::now().unwrap_or(0),|pos,out,reader|{v.read(pos,out,reader)?;sha.update(out);Ok(())})?;
                let mut hash=alloc::string::String::new();for b in sha.finish(){let _=write!(hash,"{:02x}",b);}
                fs.verify_file(&mut disk,new)?;
                serial::line(&alloc::format!("H5K: WC6_PAYLOAD|{}|{}",name,hash));
            }
            fs.create(&mut disk,folder,"chrome-stage.txt",b"STAGED ONLY - NOT INSTALLED\nNative runtime approval and custom action execution pending.\n",crate::security::now().unwrap_or(0))?;
            serial::line("H5K: WC6_STAGED");Ok("Chrome payloads staged; execution remains blocked")
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::write("H5K: WC56_REJECTED|");serial::line(e);e}};
    }
    fn msi_action(&mut self,cmd:&str,arg:&str){
        if self.auth.stage!=0{return;}
        if matches!(cmd,"msiapply"|"msiremove")&&!self.admin_action(){return;}
        self.fs_preview.clear();self.fs_scroll=0;
        let result=(||->Result<&'static str,&'static str>{
            let (app,rest)=arg.split_once(';').unwrap_or((arg,""));let app=crate::wincompat::app_id(app.trim())?;
            let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let root=fs.child(crate::hi5fs::HOME,"WinCompat").ok_or("Run wininit first")?;
            let folder=fs.child(root,&app).filter(|&id|fs.entry(id).is_some_and(|e|e.dir&&e.owner==1)).ok_or("Run wininit app first")?;
            let installed=fs.child(folder,"msi-registry.h5r");
            if cmd=="msiapply"{
                if installed.is_some(){return Err("Package already installed; remove first");}
                let id=fs.resolve(self.fs_cwd,rest.trim()).ok_or("MSI file not found")?;
                let e=*fs.entry(id).ok_or("MSI file missing")?;
                if e.dir||e.len>1024*1024{return Err("Registry-only MSI must be at most 1 MiB");}
                fs.verify_file(&mut disk,id)?;
                struct Input<'a>{fs:&'a crate::hi5fs::Fs,disk:&'a mut crate::disk::Hi5Disk,id:u32,len:u64}
                impl crate::msi_file::Source for Input<'_>{fn len(&self)->u64{self.len}fn read_at(&mut self,off:u64,out:&mut[u8])->Result<(),&'static str>{self.fs.read_at(self.disk,self.id,off,out)}}
                let plan=crate::msi_install::plan(&mut Input{fs,disk:&mut disk,id,len:e.len as u64})?;
                let payload=plan.registry.encode();
                fs.create(&mut disk,folder,"msi-registry.h5r",&payload,crate::security::now().unwrap_or(0))?;
                self.fs_preview=alloc::format!("Installed registry-only MSI: {}\nRegistry values: {}\nNo executable or system changes",plan.product,plan.values).into_bytes();
                serial::metric("H5K: COMPAT102_MSI_VALUES=",plan.values as u64);serial::line("H5K: COMPAT102_MSI_INSTALLED");return Ok("Registry-only MSI applied");
            }
            let Some(id)=installed else{if cmd=="msistatus"{serial::line("H5K: COMPAT102_MSI_ABSENT");return Ok("No registry-only MSI installed");}return Err("No registry-only MSI installed");};
            let reg=crate::wincompat::Registry::decode(&fs.read(&mut disk,id)?)?;
            let product=reg.get("HKCU/Software/Hi5CompatInstall","ProductName")?.ok_or("Install record invalid")?;
            if cmd=="msiremove"{if !rest.is_empty(){return Err("Unexpected remove argument");}fs.remove(&mut disk,id)?;serial::line("H5K: COMPAT102_MSI_REMOVED");return Ok("Registry-only MSI removed; other files retained");}
            if cmd=="msistatus"{if !rest.is_empty(){return Err("Unexpected status argument");}self.fs_preview=product.display().into_bytes();serial::line("H5K: COMPAT102_MSI_PRESENT");return Ok("Registry-only MSI installed");}
            let (key,name)=rest.split_once(';').ok_or("Usage: msiget app; key; value")?;
            let v=reg.get(key.trim(),name.trim())?.ok_or("Installed registry value missing")?;
            self.fs_preview=v.display().into_bytes();if let crate::wincompat::Value::Dword(n)=v{serial::metric("H5K: COMPAT102_MSI_DWORD=",*n as u64);}
            serial::line("H5K: COMPAT102_MSI_READ");Ok("Installed registry value")
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::line("H5K: COMPAT102_MSI_REJECTED");serial::line(e);e}};
    }
    fn win_namespace(&mut self,cmd:&str,arg:&str){
        if self.auth.stage!=0{return;}
        if matches!(cmd,"wininit"|"winwrite"|"regset")&&!self.admin_action(){return;}
        self.fs_preview.clear();self.fs_scroll=0;
        let result=(||->Result<&'static str,&'static str>{
            let mut fields=arg.splitn(4,';').map(str::trim);
            let app=crate::wincompat::app_id(fields.next().unwrap_or(""))?;
            let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;let now=crate::security::now().unwrap_or(0);
            fn dir(fs:&crate::hi5fs::Fs,parent:u32,name:&str)->Result<u32,&'static str>{
                fs.child(parent,name).filter(|&id|fs.entry(id).is_some_and(|e|e.dir&&e.owner==1)).ok_or("Private compatibility directory missing")
            }
            fn ensure(fs:&mut crate::hi5fs::Fs,disk:&mut crate::disk::Hi5Disk,parent:u32,name:&str,now:u64)->Result<u32,&'static str>{
                if fs.child(parent,name).is_some(){dir(fs,parent,name)}else{fs.mkdir(disk,parent,name,now)}
            }
            if cmd=="wininit"{
                if fields.next().is_some(){return Err("Usage: wininit app");}
                let root=ensure(fs,&mut disk,crate::hi5fs::HOME,"WinCompat",now)?;
                let appdir=ensure(fs,&mut disk,root,&app,now)?;
                let drive=ensure(fs,&mut disk,appdir,"drive-c",now)?;
                for n in ["program files","program files (x86)","windows","programdata","users","temp"]{ensure(fs,&mut disk,drive,n,now)?;}
                serial::line("H5K: COMPAT101_NAMESPACE_READY");return Ok("Private C: workspace ready (not live Win32 mount)");
            }
            let root=dir(fs,crate::hi5fs::HOME,"WinCompat")?;let appdir=dir(fs,root,&app)?;
            if matches!(cmd,"regset"|"regget"){
                let key=fields.next().ok_or("Registry key required")?;let name=fields.next().ok_or("Registry value name required")?;
                let existing=fs.child(appdir,"registry.h5r");
                let mut reg=if let Some(id)=existing{
                    if !fs.entry(id).is_some_and(|e|!e.dir&&e.owner==1&&e.len<=16384){return Err("Invalid compatibility registry file");}
                    crate::wincompat::Registry::decode(&fs.read(&mut disk,id)?)?
                }else{crate::wincompat::Registry::new()};
                if cmd=="regset"{
                    reg.set(key,name,crate::wincompat::Value::parse(fields.next().ok_or("Registry value required")?)?)?;
                    let bytes=reg.encode();
                    if let Some(id)=existing{fs.write(&mut disk,id,&bytes,now)?;}else{fs.create(&mut disk,appdir,"registry.h5r",&bytes,now)?;}
                    serial::line("H5K: COMPAT101_REGISTRY_SAVED");return Ok("Private registry saved");
                }
                if fields.next().is_some(){return Err("Unexpected registry argument");}
                let v=reg.get(key,name)?.ok_or("Registry value not found")?;self.fs_preview=v.display().into_bytes();
                if let crate::wincompat::Value::Dword(n)=v{serial::metric("H5K: COMPAT101_REGISTRY_DWORD=",*n as u64);}
                serial::line("H5K: COMPAT101_REGISTRY_READ");return Ok("Private registry value");
            }
            let mut parent=dir(fs,appdir,"drive-c")?;
            let path=crate::wincompat::path(fields.next().ok_or("Virtual C: path required")?)?;
            let (last,parents)=path.split_last().ok_or("Choose a file or directory below C:")?;
            for n in parents{parent=dir(fs,parent,n)?;}
            if cmd=="winwrite"{
                let text=fields.next().ok_or("File text required")?;
                if fields.next().is_some(){return Err("Unexpected file argument");}
                if text.len()>4096{return Err("Private text write too large");}
                if let Some(id)=fs.child(parent,last){fs.write(&mut disk,id,text.as_bytes(),now)?;}else{fs.create(&mut disk,parent,last,text.as_bytes(),now)?;}
                serial::line("H5K: COMPAT101_FILE_WRITTEN");return Ok("Private virtual file saved");
            }
            if fields.next().is_some(){return Err("Unexpected path argument");}
            let id=fs.child(parent,last).ok_or("Private path not found")?;
            if cmd=="winpath"{self.fs_preview=fs.path(id).into_bytes();serial::line("H5K: COMPAT101_PATH_RESOLVED");return Ok("Mapped private Hi5FS path");}
            if !fs.entry(id).is_some_and(|e|!e.dir&&e.owner==1&&e.len<=4096){return Err("Not a bounded private text file");}
            self.fs_preview=fs.read(&mut disk,id)?;
            serial::metric("H5K: COMPAT101_FILE_BYTES=",self.fs_preview.len()as u64);
            serial::line("H5K: COMPAT101_FILE_READ");Ok("Private virtual file read")
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::line("H5K: COMPAT101_NAMESPACE_REJECTED");serial::line(e);e}};
    }
    fn compat_graph(&mut self,cmd:&str,arg:&str){
        if self.auth.stage!=0{return;}
        self.fs_preview.clear();self.fs_scroll=0;
        let result=(||->Result<&'static str,&'static str>{
            let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;
            let id=fs.resolve(self.fs_cwd,arg).ok_or("Executable missing")?;let e=fs.entry(id).ok_or("Executable missing")?;
            let parent=e.parent;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let exe=fs.read(&mut disk,id)?;
            let mut fetch=|name:&str|->Result<alloc::vec::Vec<u8>,&'static str>{
                let id=fs.child(parent,name).ok_or("App-local DLL missing")?;fs.read(&mut disk,id)
            };
            if cmd=="pkgrungui"{
                let dll=fetch("h5dll.dll")?;
                if !crate::trial::run_approved_gui_files(&exe,&dll){return Err("Only exact approved GUI EXE and DLL pair may execute");}
                serial::line("H5K: COMPAT101_DISK_GUI_EXECUTED");return Ok("Approved disk EXE and DLL ran successfully");
            }
            let report=crate::wingraph::inspect(&exe,&mut fetch)?;
            self.fs_preview=alloc::format!("Inert dependency plan (not execution)\nModules: {}\nLocal DLL links: {}\nKnown system API links: {}\nMapped image bytes: {}",report.modules,report.local_links,report.system_links,report.image_bytes).into_bytes();
            serial::metric("H5K: COMPAT101_GRAPH_MODULES=",report.modules as u64);
            serial::metric("H5K: COMPAT101_GRAPH_LOCAL=",report.local_links as u64);
            serial::metric("H5K: COMPAT101_GRAPH_SYSTEM=",report.system_links as u64);
            serial::line("H5K: COMPAT101_GRAPH_OK");Ok("App-local dependency graph resolved; inert only")
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::line("H5K: COMPAT101_GRAPH_REJECTED");serial::line(e);e}};
    }
    fn compat_file(&mut self,cmd:&str,arg:&str){
        if self.auth.stage!=0{return;}
        if matches!(cmd,"pkginstall"|"pkgrepair"|"pkgremove")&&!self.admin_action(){return;}
        self.fs_preview.clear();self.fs_scroll=0;
        let result=(||->Result<&'static str,&'static str>{
            if cmd=="pkgremove"{if !self.store.uninstall_7zip(){return Err("Package removal failed");}self.package_installed=false;serial::line("H5K: COMPAT10_REMOVED");return Ok("7-Zip disabled; user data retained");}
            if cmd=="pkgstatus"{let buf=unsafe{&mut *ptr::addr_of_mut!(APP_BUFFER)};self.package_installed=self.store.load_7zip(buf).is_some();serial::line(if self.package_installed{"H5K: COMPAT10_INSTALLED"}else{"H5K: COMPAT10_NOT_INSTALLED"});return Ok(if self.package_installed{"7-Zip installed; SHA256 verified"}else{"No verified installed 7-Zip"});}
            let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;
            let id=fs.resolve(self.fs_cwd,arg).ok_or("Package file not found")?;let e=fs.entry(id).ok_or("Package entry missing")?;
            if e.dir{return Err("Select a file, not a directory");}
            let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            if matches!(cmd,"pkginstall"|"pkgrepair"){
                if e.len as usize!=crate::trial::PACKAGE_SIZE{return Err("Only exact approved 7za.exe is installable");}
                let data=fs.read(&mut disk,id)?;
                if !crate::trial::verified(&data){return Err("Executable SHA256 does not match approved 7-Zip");}
                if !self.store.install_7zip(&data){return Err("Verified package transaction failed");}
                self.package_installed=true;serial::line(if cmd=="pkgrepair"{"H5K: COMPAT10_REPAIRED"}else{"H5K: COMPAT10_INSTALLED_FROM_FILE"});return Ok("Verified portable 7-Zip installed");
            }
            let mut magic=[0;8];if e.len<8{return Err("Package header truncated");}fs.read_at(&mut disk,id,0,&mut magic)?;
            let cfb=magic==[0xd0,0xcf,0x11,0xe0,0xa1,0xb1,0x1a,0xe1];
            if cfb&&e.len as u64>crate::msi_file::MAX_FILE{return Err("CFB exceeds 256 MiB preflight limit");}
            if !cfb&&(!magic.starts_with(b"MZ")||e.len as usize>crate::hi5fs::BUFFERED_MAX){return Err("Unsupported package or PE exceeds 4 MiB inventory limit");}
            fs.verify_file(&mut disk,id)?;
            let mut sha=crate::update_sha::Sha256::new();let mut buf=alloc::vec![0;65536];let mut pos=0u64;
            while pos<e.len as u64{let n=buf.len().min((e.len as u64-pos)as usize);fs.read_at(&mut disk,id,pos,&mut buf[..n])?;sha.update(&buf[..n]);pos+=n as u64;}
            use core::fmt::Write;let mut hash=alloc::string::String::new();for b in sha.finish(){let _=write!(hash,"{:02x}",b);}
            if magic==[0xd0,0xcf,0x11,0xe0,0xa1,0xb1,0x1a,0xe1]{
                struct Input<'a>{fs:&'a crate::hi5fs::Fs,disk:&'a mut crate::disk::Hi5Disk,id:u32,len:u64}
                impl crate::msi_file::Source for Input<'_>{fn len(&self)->u64{self.len}fn read_at(&mut self,off:u64,out:&mut[u8])->Result<(),&'static str>{self.fs.read_at(self.disk,self.id,off,out)}}
                let mut input=Input{fs,disk:&mut disk,id,len:e.len as u64};let report=crate::msi_file::inspect(&mut input)?;
                self.fs_preview=alloc::format!("CFB v{} package inventory (not installation)\nStreams: {} | Small streams: {}\nLargest: {} bytes\nSHA256: {}",report.major,report.streams,report.mini_streams,report.largest,hash).into_bytes();
                serial::metric("H5K: COMPAT10_CFB_STREAMS=",report.streams as u64);serial::metric("H5K: COMPAT10_CFB_LARGEST=",report.largest);serial::line(&alloc::format!("H5K: COMPAT10_FILE_SHA256={}",hash));serial::line("H5K: COMPAT10_CFB_PREFLIGHT_OK");Ok("Compound package chains verified; execution blocked")
            }else if magic.starts_with(b"MZ"){
                let data=fs.read(&mut disk,id)?;let r=crate::imports::inspect(&data,|_,_|{})?;
                self.fs_preview=alloc::format!("PE64 import inventory\nDLLs: {} | Imports: {}\nDelay imports: {} | Relocations: {}\nSHA256: {}",r.dlls,r.functions,r.delayed,r.reloc,hash).into_bytes();
                serial::metric("H5K: COMPAT10_PE_IMPORTS=",r.functions as u64);serial::line(&alloc::format!("H5K: COMPAT10_FILE_SHA256={}",hash));serial::line("H5K: COMPAT10_PE_PREFLIGHT_OK");Ok("PE64 inspected; only approved portable executable can run")
            }else{Err("Not a supported Windows package")}
        })();
        self.fs_msg=match result{Ok(v)=>v,Err(e)=>{serial::line("H5K: COMPAT10_REJECTED");serial::line(e);e}};
    }
    fn window_policy(&self,a:App)->GuestWindowPolicy{
        if a==App::WinCopied{self.copied_window.as_ref().map_or(GuestWindowPolicy::from_style(0),|s|GuestWindowPolicy::from_style(s.style))}else{GuestWindowPolicy::native()}
    }
    fn window_command_allowed(&self,row:usize)->bool{
        let policy=self.app.map_or(GuestWindowPolicy::native(),|a|self.window_policy(a));
        match row{0=>policy.minimize,1=>policy.maximize,2|3=>policy.snap(),4=>policy.close,_=>false}
    }
    fn copied_client_rect(&self)->Option<(Rect,usize,usize)>{
        let s=self.copied_window.as_ref()?;let r=self.win;
        let aw=r.w.saturating_sub(16);let ah=r.h.saturating_sub(58);let (w,h)=copied_client_fit(s.logical_w,s.logical_h,aw,ah);
        if w==0||h==0{return None;}
        Some((Rect{x:r.x+8+(aw-w)/2,y:r.y+49+(ah-h)/2,w,h},s.logical_w,s.logical_h))
    }
    fn copied_geometry_metric(&self){
        if let Some((r,sw,sh))=self.copied_client_rect(){
            serial::metric("H5K: EXE16C_CLIENT_SIZE=",((r.w as u64)<<32)|r.h as u64);
            serial::metric("H5K: EXE16C_LOGICAL_SIZE=",((sw as u64)<<32)|sh as u64);
            serial::metric("H5K: EXE16C_FRAME_POS=",((self.win.x as u64)<<32)|self.win.y as u64);
            serial::metric("H5K: EXE16C_FRAME_SIZE=",((self.win.w as u64)<<32)|self.win.h as u64);
            serial::metric("H5K: EXE16D_WINDOW_CAPABILITIES=",self.window_policy(App::WinCopied).mask());
        }
    }
    fn copied_preferred_window(&self)->Option<Rect>{
        let s=self.copied_window.as_ref()?;
        // On HD desktops use a larger initial presentation, without changing
        // the actual fixed-size guest dialog or its input coordinates.
        // Fixed dialogs follow desktop logical DPI, not monitor resolution.
        // Resizable windows retain the previous HD presentation preference.
        let zoom=if GuestWindowPolicy::from_style(s.style).resize&&self.c.fb.width>=1600{2}else{1};
        let (cw,ch)=copied_client_fit(s.logical_w,s.logical_h,s.logical_w.saturating_mul(zoom).min(self.c.fb.width.saturating_sub(36)),s.logical_h.saturating_mul(zoom).min(self.bar_y().saturating_sub(78)));
        let w=(cw+16).max(320).min(self.c.fb.width.saturating_sub(20));
        let h=(ch+58).max(220).min(self.bar_y().saturating_sub(20));
        Some(Rect{x:(self.c.fb.width-w)/2,y:(self.bar_y()-h)/2,w,h})
    }
    fn copied_list_targets(&self){
        if let Some((r,sw,sh))=self.copied_client_rect(){
            if let Some((x,y))=crate::trial::copied_report_target(){serial::metric("H5K: EXE29T_REPORT_POINT=",(((r.x+x*r.w/sw)as u64)<<32)|(r.y+y*r.h/sh)as u64);}
            let [combo,row,list]=crate::trial::copied_list_targets();
            for (target,marker) in [(combo,"H5K: EXE16_TEST_COMBO_POINT="),(row,"H5K: EXE16_TEST_ROW_POINT="),(list,"H5K: EXE16_TEST_LIST_POINT=")]{
                if let Some((x,y))=target{serial::metric(marker,(((r.x+x*r.w/sw)as u64)<<32)|(r.y+y*r.h/sh)as u64);}
            }
        }
    }
    fn copied_modal_targets(&self){
        if let Some((r,sw,sh))=self.copied_client_rect(){
            if let Some((x,y))=crate::trial::copied_installer_target(){serial::metric("H5K: EXE24_INSTALL_POINT=",(((r.x+x*r.w/sw)as u64)<<32)|(r.y+y*r.h/sh)as u64);}
            let [about,close]=crate::trial::copied_modal_targets();
            for (target,marker) in [(about,"H5K: EXE16B_TEST_ABOUT_POINT="),(close,"H5K: EXE16B_TEST_CLOSE_POINT=")]{
                if let Some((x,y))=target{serial::metric(marker,(((r.x+x*r.w/sw)as u64)<<32)|(r.y+y*r.h/sh)as u64);}
            }
        }
    }
    fn copied_surface_update(&mut self,surface:crate::trial::CopiedWindowSurface){
        let changed=self.copied_window.as_ref().is_some_and(|old|old.hwnd!=surface.hwnd||old.logical_w!=surface.logical_w||old.logical_h!=surface.logical_h);
        let previous=self.win;
        self.copied_window=Some(surface);
        let policy=self.window_policy(App::WinCopied);
        if changed||self.maximized&&!policy.maximize{
            if let Some(mut r)=self.copied_preferred_window(){
                r.x=(previous.x+previous.w/2).saturating_sub(r.w/2).min(self.c.fb.width.saturating_sub(r.w));
                r.y=(previous.y+previous.h/2).saturating_sub(r.h/2).min(self.bar_y().saturating_sub(r.h));
                self.win=r;self.restore=r;self.maximized=false;
                serial::line("H5K: EXE16D_GUEST_FRAME_REFIT");
            }
        }
    }
    fn window_close_command(&mut self){
        if !self.window_command_allowed(4){serial::line("H5K: EXE16D_CLOSE_BLOCKED");self.draw();return;}
        if self.app==Some(App::WinCopied)&&crate::trial::copied_modal_active(){
            let result=crate::trial::copied_modal_close();self.copied_input_result(result);
        }else{self.close();}
    }
    fn copied_picker_targets(&self){
        if let Some((r,sw,sh))=self.copied_client_rect(){
            let [logging,browse]=crate::trial::copied_picker_targets();
            for(target,marker)in [(logging,"H5K: EXE16E_LOGGING_POINT="),(browse,"H5K: EXE16E_BROWSE_POINT=")]{
                if let Some((x,y))=target{serial::metric(marker,(((r.x+x*r.w/sw)as u64)<<32)|(r.y+y*r.h/sh)as u64);}
            }
        }
    }
    fn copied_picker_begin(&mut self){
        let Some(req)=crate::trial::copied_file_request()else{return;};
        if self.picker.is_some(){return;}
        let status=self.picker_mount(false);
        let folder=if req.folder{self.hi5fs.as_ref().and_then(|fs|{
            let relative=req.name.strip_prefix("C:\\").or_else(||req.name.strip_prefix("c:\\")).unwrap_or("");
            fs.resolve(crate::hi5fs::HOME,&relative.replace('\\',"/")).filter(|id|fs.entry(*id).is_some_and(|e|e.dir))
        }).unwrap_or(crate::hi5fs::HOME)}else{crate::hi5fs::DOCUMENTS};
        self.picker=Some(OfficePicker{mode:if req.folder{OfficeFile::GuestFolder}else if req.save{OfficeFile::GuestSave}else{OfficeFile::GuestOpen},folder,name:if req.folder{alloc::string::String::new()}else{req.name},replace_name:true,scroll:0,selected:None,overwrite:None,msg:status.err().unwrap_or(if req.folder{"Select a destination folder"}else if req.save{"Choose path; persistent guest writes not yet enabled"}else{"Choose one existing file (read-only)"})});
        self.menu=false;self.context=None;self.notifications=false;self.task_switch=false;
        serial::line("H5K: EXE16E_HI5FS_PICKER_OPEN");
        self.draw();self.exe30f_picker_metrics();
    }
    fn picker_cancel(&mut self){
        let guest=self.picker.take().is_some_and(|d|d.mode.guest());
        if guest{let result=crate::trial::copied_file_complete(None);self.copied_input_result(result);}else{self.draw();}
    }
    fn copied_picker_commit(&mut self,mut d:OfficePicker){
        let result=(||->Result<alloc::string::String,&'static str>{
            if d.mode==OfficeFile::GuestFolder{
                let fs=self.hi5fs.as_ref().ok_or("No mounted data disk")?;
                let home=fs.path(crate::hi5fs::HOME);let path=fs.path(d.folder);
                if !fs.entry(d.folder).is_some_and(|e|e.dir){return Err("Select an existing folder");}
                let relative=if path==home{""}else{path.strip_prefix(home.as_str()).and_then(|v|v.strip_prefix('/')).ok_or("Outside local workspace")?};
                let win=alloc::format!("C:\\{}",relative.replace('/',"\\"));
                if crate::trialfs::Path::parse(win.as_bytes()).is_none(){return Err("Unsupported Windows folder path");}
                return Ok(win);
            }
            let name=d.name.trim();
            if name.is_empty()||name.len()>64||name.contains('/')||name.contains('\\'){return Err("Enter a valid filename");}
            let fs=self.hi5fs.as_ref().ok_or("No mounted data disk")?;
            let home=fs.path(crate::hi5fs::HOME);let folder=fs.path(d.folder);
            if folder!=home&&!folder.starts_with(alloc::format!("{}/",home).as_str()){return Err("Outside local workspace");}
            let selected=fs.child(d.folder,name);
            if selected.is_some_and(|id|!fs.entry(id).is_some_and(|e|!e.dir&&e.owner==1)){return Err("Select a user file");}
            if d.mode.opening()&&selected.is_none(){return Err("File not found");}
            let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let native=crate::hi5fs::Fs::mount(&mut disk)?.ok_or("No mounted data disk")?;
            if native.generation()!=fs.generation(){return Err("Volume changed; retry");}
            crate::trial::copied_file_grant(native,disk,d.folder,selected,name)
        })();
        match result{
            Ok(path)=>{let result=crate::trial::copied_file_complete(Some(path));self.copied_input_result(result);},
            Err(e)=>{serial::write("H5K: EXE16F_PICKER_ERROR|");serial::line(e);d.msg=e;self.picker=Some(d);self.draw();}
        }
    }
    fn copied_shared_refresh(&mut self){
        let Some(mut disk)=self.store.hi5disk()else{self.hi5fs=None;return;};
        match crate::hi5fs::Fs::mount(&mut disk){
            Ok(Some(fs))=>{self.hi5fs=Some(fs);serial::line("H5K: EXE24_NATIVE_CATALOGUE_REFRESHED");},
            _=>{self.hi5fs=None;self.fs_msg="Shared Hi5FS remount failed";serial::line("H5K: EXE24_NATIVE_REMOUNT_FAILED");}
        }
    }
    fn copied_message_rect(&self,m:&crate::trial::CopiedMessageView)->Rect{
        let w=560.min(self.c.fb.width.saturating_sub(20));let h=(92+m.lines.len().min(8)*20+m.labels.len()*34).min(self.bar_y().saturating_sub(12));
        Rect{x:(self.c.fb.width-w)/2,y:self.bar_y().saturating_sub(h)/2,w,h}
    }
    fn copied_message_draw(&self){
        if self.app!=Some(App::WinCopied)||self.minimized{return;}
        let Some(m)=crate::trial::copied_message_view()else{return;};
        let r=self.copied_message_rect(&m);let c=&self.c;let q=palette(self.dark);
        c.panel(r.x,r.y,r.w,r.h,10,q);c.title(r.x+14,r.y+10,&m.title,q.ink);
        for(i,line)in m.lines.iter().take(8).enumerate(){c.text_limit(r.x+14,r.y+42+i*20,line,q.ink,false,r.x+r.w-14);}
        let top=r.y+58+m.lines.len().min(8)*20;
        for(i,label)in m.labels.iter().enumerate(){self.button(Rect{x:r.x+14,y:top+i*34,w:r.w-28,h:30},label,if i==m.selected{BLUE}else{q.sub},if i==m.selected{WHITE}else{q.ink});}
    }
    fn copied_input_result(&mut self,result:Result<bool,&'static str>){
        if crate::trial::copied_shared_active(){self.copied_shared_refresh();}
        if let Some(code)=crate::trial::copied_installer_exit(){self.fs_preview=alloc::format!("Windows installer exited with code {}",code).into_bytes();self.fs_msg="Installer process exited";self.close();return;}
        match result{
            Ok(true)=>{if let Some(surface)=crate::trial::take_copied_window(){self.copied_surface_update(surface);}self.draw();self.copied_list_targets();self.copied_modal_targets();self.copied_geometry_metric();self.copied_picker_targets();self.copied_picker_begin();serial::line("H5K: EXE14_NATIVE_REPAINT");},
            Ok(false)=>{},
            Err(e)=>{self.fs_msg=e;let detail=crate::trial::copied_failure_detail();self.fs_preview=alloc::format!("{}\n{}",e,detail).into_bytes();serial::write("H5K: EXE14_INPUT_ERROR|");serial::line(e);self.close();}
        }
    }
    fn copied_window_open(&mut self,surface:crate::trial::CopiedWindowSurface){
        self.copied_window=Some(surface);
        let _=self.take_window(App::WinCopied);
        if self.app!=Some(App::WinCopied){self.park_window();}
        self.win=self.copied_preferred_window().unwrap_or(self.restore);
        self.restore=self.win;self.maximized=false;self.minimized=false;
        self.app=Some(App::WinCopied);self.menu=false;self.context=None;self.task_switch=false;
        self.damage=None;self.draw();
        serial::metric("H5K: EXE12_NATIVE_WINDOW_X=",self.win.x as u64);
        serial::metric("H5K: EXE12_NATIVE_WINDOW_Y=",self.win.y as u64);
        serial::metric("H5K: EXE12_NATIVE_WINDOW_W=",self.win.w as u64);
        serial::metric("H5K: EXE12_NATIVE_WINDOW_H=",self.win.h as u64);
        serial::metric("H5K: EXE12_NATIVE_DOCK_Y=",self.bar_y() as u64);
        if self.background.iter().flatten().any(|s|s.app==App::Files){serial::line("H5K: EXE12_EXPLORER_RETAINED");}
        if let (Some((r,sw,sh)),Some((x,y)))=(self.copied_client_rect(),crate::trial::copied_edit_target()){
            let px=r.x+x*r.w/sw;let py=r.y+y*r.h/sh;
            serial::metric("H5K: EXE14_TEST_EDIT_POINT=",((px as u64)<<32)|py as u64);
        }
        if let Some((r,sw,sh))=self.copied_client_rect(){
            let [radio,tree]=crate::trial::copied_controls_targets();
            for (target,marker) in [(radio,"H5K: EXE15_TEST_RADIO_POINT="),(tree,"H5K: EXE15_TEST_TREE_POINT=")]{
                if let Some((x,y))=target{serial::metric(marker,(((r.x+x*r.w/sw)as u64)<<32)|(r.y+y*r.h/sh)as u64);}
            }
        }
        if let Some((r,sw,sh))=self.copied_client_rect(){
            let [original,other]=crate::trial::copied_category_targets();
            for (target,marker) in [(original,"H5K: EXE15B_TEST_ORIGINAL_POINT="),(other,"H5K: EXE15B_TEST_OTHER_POINT=")]{
                if let Some((x,y))=target{serial::metric(marker,(((r.x+x*r.w/sw)as u64)<<32)|(r.y+y*r.h/sh)as u64);}
            }
        }
        serial::metric("H5K: EXE14_POINTER=",((self.mx as u64)<<32)|self.my as u64);
        self.copied_list_targets();self.copied_modal_targets();self.copied_geometry_metric();
        self.copied_picker_targets();serial::line("H5K: EXE12_NATIVE_WINDOW_PRESENTED");
    }
    // This shell stage validates the actual PE bytes and retains the exact
    // approved snapshot. It does not grant filesystem or registry writes.
    fn exe20_request(&mut self,id:u32){
        self.exe20_last_click=None;
        if self.auth.stage!=0||self.exe20_approval.is_some(){return;}
        let result=(||->Result<Exe20Approval,&'static str>{
            let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;
            let e=fs.entry(id).ok_or("Executable not found")?;
            if e.dir||e.owner!=1||e.parent!=self.fs_cwd||!e.name().to_ascii_lowercase().ends_with(".exe")||e.len as usize>crate::hi5fs::BUFFERED_MAX{return Err("Select a local user EXE no larger than 4 MiB");}
            let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let data=fs.read(&mut disk,id)?;
            let plan=crate::pe64_pages::Plan::open(data.len() as u64,|off,out|{
                let start=usize::try_from(off).map_err(|_|"EXE offset")?;
                let end=start.checked_add(out.len()).ok_or("EXE range")?;
                out.copy_from_slice(data.get(start..end).ok_or("EXE range")?);Ok(())
            })?;
            if plan.dll||plan.dirs[14]!=(0,0){return Err("Only native Windows x64 EXEs are supported");}
            let hash=crate::update_sha::digest(&data).iter().map(|b|alloc::format!("{:02x}",b)).collect::<alloc::vec::Vec<_>>().join("");
            serial::line("H5K: EXE20_PE64_VALIDATED");
            serial::line(&alloc::format!("H5K: EXE20_APPROVAL_SHA256={}",hash));
            Ok(Exe20Approval{id,path:fs.path(id),data,hash})
        })();
        match result{
            Ok(pending)=>{self.exe20_approval=Some(pending);self.fs_msg="Awaiting explicit execution approval";serial::line("H5K: EXE20_APPROVAL_OPEN");},
            Err(e)=>{self.fs_msg=e;serial::write("H5K: EXE20_PE_REJECTED|");serial::line(e);}
        }
    }
    fn exe20_rect(&self)->Rect{let w=560.min(self.c.fb.width.saturating_sub(20));let h=236;Rect{x:(self.c.fb.width-w)/2,y:self.bar_y().saturating_sub(h)/2,w,h}}
    fn exe20_draw(&self){
        let Some(a)=&self.exe20_approval else{return;};
        let r=self.exe20_rect();let c=&self.c;let q=palette(self.dark);
        c.panel(r.x,r.y,r.w,r.h,14,q);
        c.title(r.x+20,r.y+12,"Run Windows executable?",q.ink);
        c.text_limit(r.x+20,r.y+49,&a.path,q.ink,false,r.x+r.w-20);
        c.text_limit(r.x+20,r.y+78,"Native x64 PE - publisher signature not verified",q.muted,false,r.x+r.w-20);
        c.text_limit(r.x+20,r.y+106,"SHA-256 (exact file snapshot):",q.ink,false,r.x+r.w-20);
        c.text_limit(r.x+20,r.y+132,&a.hash[..32],q.muted,false,r.x+r.w-20);
        c.text_limit(r.x+20,r.y+154,&a.hash[32..],q.muted,false,r.x+r.w-20);
        self.button(Rect{x:r.x+20,y:r.y+190,w:144,h:34},"Cancel",q.sub,q.ink);
        self.button(Rect{x:r.x+r.w-164,y:r.y+190,w:144,h:34},"Run",BLUE,WHITE);
    }
    fn exe20_finish(&mut self,approved:bool){
        let Some(a)=self.exe20_approval.take()else{return;};
        if !approved||self.auth.stage!=0{
            self.fs_msg="Execution cancelled";serial::line("H5K: EXE20_APPROVAL_CANCELLED");self.draw();return;
        }
        serial::line(&alloc::format!("H5K: EXE20_APPROVED_SHA256={}",a.hash));
        let installer=a.hash=="9b697f65ecc2d9b0152f5ee96d72dde522a7827690349d9307935dacf40f42ec";
        let installed=a.hash=="a12710799d5cb9b3076b86dd0f92d4a503b7062bc3efac62b7f4cb8a74e05931";
        // Exact hash admission remains mandatory; no generic EXE execution.
        if !installer&&!installed&&a.hash!="d01fdb5aae8f112526040a39b0bfb9e27d813003178645e65f8d1cfdb2a26c87"{
            self.fs_msg="Approved EXE - runtime not yet qualified for this file";
            serial::line("H5K: EXE20_RUNTIME_NOT_READY");self.draw();return;
        }
        serial::metric("H5K: COPIED_EXE_HI5FS_BYTES=",a.data.len()as u64);
        serial::line(&alloc::format!("H5K: COPIED_EXE_SHA256={}",a.hash));
        crate::trial::set_direct_display(self.c.physical.width as u32,self.c.physical.height as u32);
        crate::trial::set_direct_capture(self.c.physical);
        let result=if installer||installed{
            (||->Result<alloc::string::String,&'static str>{
                let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
                let native=crate::hi5fs::Fs::mount(&mut disk)?.ok_or("Mount Hi5FS first")?;
                if installed{crate::trial::copied_installed_attempt(&a.data,native,disk,a.id)}else{crate::trial::copied_installer_attempt(&a.data,native,disk,a.id)}
            })()
        }else{crate::trial::copied_exe_attempt(&a.data)};
        if installer||installed{self.copied_shared_refresh();}
        match result{
            Ok(report)=>{self.fs_preview=report.into_bytes();self.fs_msg="EXE attempt returned to Hi5Explorer";if let Some(surface)=crate::trial::take_copied_window(){self.copied_window_open(surface);}serial::line("H5K: COPIED_EXE_EXPLORER_RETURN");},
            Err(e)=>{self.fs_msg=e;self.fs_preview=alloc::format!("EXE launch refused or blocked\n{}",e).into_bytes();serial::write("H5K: COPIED_EXE_ERROR|");serial::line(e);}
        }
        self.draw();
    }
    fn exe20_click_points(&self){
        if !self.fs_preview.is_empty(){return;}
        let Some(fs)=&self.hi5fs else{return;};
        let ids=self.fs_ids();
        if let Some((row,_))=ids.iter().skip(self.fs_scroll).take(self.fs_rows()).enumerate().find(|(_,id)|fs.entry(**id).is_some_and(|e|!e.dir&&e.name().eq_ignore_ascii_case("7zfm.exe"))){
            let x=self.win.x+120;let y=self.win.y+149+row*27+12;
            serial::metric("H5K: EXE28_FM_POINT=",((x as u64)<<32)|y as u64);
        }
        if let Some((row,_))=ids.iter().skip(self.fs_scroll).take(self.fs_rows()).enumerate().find(|(_,id)|fs.entry(**id).is_some_and(|e|!e.dir&&e.name().to_ascii_lowercase().ends_with(".exe"))){
            let x=self.win.x+120;let y=self.win.y+149+row*27+12;
            serial::metric("H5K: EXE20_FILE_POINT=",((x as u64)<<32)|y as u64);
            serial::metric("H5K: EXE20_POINTER=",((self.mx as u64)<<32)|self.my as u64);
        }
    }
    fn copied_exe_action(&mut self,path:&str){
        if self.auth.stage!=0{return;}
        self.fs_preview.clear();self.fs_scroll=0;
        let result=(||->Result<alloc::string::String,&'static str>{
            let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;
            let id=if path.is_empty(){self.fs_selected}else{fs.resolve(self.fs_cwd,path)}.ok_or("Select a copied EXE first")?;
            let e=fs.entry(id).ok_or("File not found")?;
            if e.dir||e.owner!=1||!e.name().to_ascii_lowercase().ends_with(".exe")||e.len as usize>crate::hi5fs::BUFFERED_MAX{return Err("Select a user EXE no larger than 4 MiB");}
            let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let data=fs.read(&mut disk,id)?;
            serial::metric("H5K: COPIED_EXE_HI5FS_BYTES=",data.len()as u64);
            let hash=crate::update_sha::digest(&data);
            serial::line(&alloc::format!("H5K: COPIED_EXE_SHA256={}",hash.iter().map(|b|alloc::format!("{:02x}",b)).collect::<alloc::vec::Vec<_>>().join("")));
            crate::trial::set_direct_display(self.c.physical.width as u32,self.c.physical.height as u32);
            crate::trial::set_direct_capture(self.c.physical);
            crate::trial::copied_exe_attempt(&data)
        })();
        match result{
            Ok(report)=>{self.fs_preview=report.into_bytes();self.fs_msg="EXE attempt returned to Hi5Explorer";if let Some(surface)=crate::trial::take_copied_window(){self.copied_window_open(surface);}serial::line("H5K: COPIED_EXE_EXPLORER_RETURN");},
            Err(e)=>{self.fs_msg=e;self.fs_preview=alloc::format!("EXE launch refused or blocked\n{}",e).into_bytes();serial::write("H5K: COPIED_EXE_ERROR|");serial::line(e);}
        }
    }
    fn fs_run(&mut self,line:&str){
        self.exe20_last_click=None;
        let line=line.trim();let (cmd,arg)=line.split_once(' ').unwrap_or((line,""));let arg=arg.trim();
        if cmd!="confirm"{self.fs_confirm=None;}
        if cmd=="runexe"{self.copied_exe_action(arg);return;}
        if cmd=="regliveprobe"{self.live_registry_action(arg);return;}
        if cmd=="pe32plan"{self.pe32_plan_action(arg);return;}
        if cmd=="pe32nativefile"{self.pe32_native_file_action();return;}
        if cmd=="pe32diskprobe"{self.pe32_disk_probe_action(arg);return;}
        if cmd=="exe21persist"{self.exe21_persist_action(arg);return;}
        if cmd=="pe32persist"{self.pe32_persist_action(arg);return;}
        if cmd=="chromeinstall"{self.chrome_install_action(arg);return;}
        if matches!(cmd,"msiplan"|"msiprepare"|"msiactions"|"msiregprobe"){self.wc56_action(cmd,arg);return;}
        if matches!(cmd,"msiapply"|"msistatus"|"msiget"|"msiremove"){self.msi_action(cmd,arg);return;}
        if matches!(cmd,"wininit"|"winwrite"|"winread"|"winpath"|"regset"|"regget"){self.win_namespace(cmd,arg);return;}
        if matches!(cmd,"pkggraph"|"pkgrungui"){self.compat_graph(cmd,arg);return;}
        if matches!(cmd,"pkginspect"|"pkginstall"|"pkgrepair"|"pkgstatus"|"pkgremove"){self.compat_file(cmd,arg);return;}
        match cmd{
            "help"=>{self.fs_msg="mkdir/new/write/cd/open/copy/move/rename/delete/saveword/savesheet/check";self.fs_preview=b"mkdir path | new path | cd path | open path\nwrite path; text | copy path; destination\nmove path; destination | rename path; name\ndelete path then confirm | saveword path.h5doc\nsavesheet path.h5sheet | exportsheet path.xlsx\nimport | download name | run path | check | ls | up | home\nrunexe [path] (trusted x64 Windows EXE attempt)\nusbinfo | transfer | getmedia FILE.EXT; destination\ninit | mount | legacy | PgUp/PgDn\nvolume | mkpattern path; bytes (diagnostic file)\nselect path | clipcopy | clipcut | paste [destination]\nfind filename (all mounted entries)\npkginspect path | pkginstall path | pkgrepair path\npkgstatus | pkgremove (approved 7-Zip only)\npkggraph path | pkgrungui path (approved pair only)\nwininit app | winpath app; C:/path\nwinwrite app; C:/path; text | winread app; C:/path\nregset app; HKCU/Software/key; name; dword:42\nregget app; HKCU/Software/key; name\nmsiapply app; path | msistatus app | msiremove app\nmsiget app; HKCU/Software/key; name (registry-only MSI)\nmsiplan/msiprepare chrome; path\nchromeinstall (staged, hash-pinned Chrome attempt)".to_vec();return;},
            "usbinfo"=>{use core::fmt::Write;let controllers=crate::usb_inventory::scan();let mut report=alloc::string::String::from("USB host controllers (PCI inventory only)\n");for c in &controllers{let _=writeln!(report,"{} {:02x}:{:02x}.{} {:04x}:{:04x}",c.kind,c.bus,c.device,c.function,c.vendor,c.product);if c.kind=="xHCI"{serial::line("H5K: USB_XHCI_FOUND");}}self.fs_preview=report.into_bytes();self.fs_scroll=0;self.fs_msg=if controllers.is_empty(){"No USB controllers detected"}else{"Controllers detected; USB device driver not yet available"};return;},
            "transfer"=>{self.fs_preview.clear();match self.store.transfer_list(){Ok(files)=>{let mut lines=alloc::string::String::from("HI5TRANSFER (read-only SATA)\ngetmedia FILE.EXT; destination\n");for f in files.iter().take(256){use core::fmt::Write;let _=writeln!(lines,"{}  {} bytes",f.name,f.len);}self.fs_preview=lines.into_bytes();self.fs_msg="Transfer disk listed; use getmedia to copy a file";serial::line("H5K: TRANSFER_LIST_OK");},Err(e)=>self.fs_msg=e}self.fs_scroll=0;return;},
            "getmedia"=>{let result=(||->Result<(),&'static str>{let(src,dst)=arg.split_once(';').ok_or("Usage: getmedia FILE.EXT; destination")?;let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let(p,n)=fs.split_path(self.fs_cwd,dst.trim())?;if fs.child(p,&n).is_some(){return Err("Destination exists; choose another name");}let len=self.store.transfer_import(fs,p,&n,src.trim(),crate::security::now().unwrap_or(0))?;serial::metric("H5K: HW8_TRANSFER_BYTES=",len as u64);serial::line("H5K: TRANSFER_IMPORTED");Ok(())})();self.fs_msg=match result{Ok(())=>"Transfer imported and verified",Err(e)=>{serial::write("H5K: TRANSFER_ERROR|");serial::line(e);e}};self.fs_preview.clear();self.fs_scroll=0;self.exe20_click_points();return;},
            "run"=>{self.runtime_file(arg);return;},"mount"=>{self.fs_mount(false);return;},"init"=>{self.fs_mount(true);return;},
            "legacy"=>{self.fs_view=false;self.fs_preview.clear();return;},
            "volume"=>{if let Some(fs)=&self.hi5fs{self.fs_preview=alloc::format!("Hi5FS version {}\nCapacity: {} bytes\nUsed by current files: {} bytes\nMaximum file: {} bytes\nCatalogue: {} / {} entries\nGeneration: {}",fs.version(),fs.capacity_bytes(),fs.used_blocks()as u64*512,fs.max_file(),fs.entries().len(),fs.catalogue_limit(),fs.generation()).into_bytes();serial::metric("H5K: HI5FS_VOLUME_VERSION=",fs.version()as u64);serial::metric("H5K: HI5FS_VOLUME_BYTES=",fs.capacity_bytes());self.fs_msg="Volume information";}else{self.fs_msg="Mount Hi5FS first";}return;},
            "find"=>{if arg.is_empty(){self.fs_msg="Usage: find filename";return;}if let Some(fs)=&self.hi5fs{use core::fmt::Write;let mut out=alloc::string::String::new();let mut count=0;for e in fs.entries(){if app_label_matches(e.name(),arg.as_bytes()){let _=writeln!(out,"{}",fs.path(e.id));count+=1;}}self.fs_preview=out.into_bytes();self.fs_scroll=0;self.fs_msg=if count==0{"No matching entries"}else{"Search results - select or open a path"};serial::metric("H5K: DESKTOP2_FILE_SEARCH_COUNT=",count);}else{self.fs_msg="Mount Hi5FS first";}return;},
            "select"=>{self.fs_selected=self.hi5fs.as_ref().and_then(|f|f.resolve(self.fs_cwd,arg));self.fs_msg=if self.fs_selected.is_some(){"Entry selected"}else{"Entry not found"};if self.fs_selected.is_some(){serial::line("H5K: DESKTOP2_FILE_SELECTED");}return;},
            "clipcopy"|"clipcut"=>{let id=self.hi5fs.as_ref().and_then(|f|if arg.is_empty(){self.fs_selected}else{f.resolve(self.fs_cwd,arg)});if let Some(id)=id.filter(|&id|self.hi5fs.as_ref().and_then(|f|f.entry(id)).is_some_and(|e|!e.dir&&e.owner==1)){self.file_clip=Some((id,cmd=="clipcut"));self.fs_msg=if cmd=="clipcut"{"File marked for move; paste into destination"}else{"File copied to clipboard"};serial::line("H5K: DESKTOP2_FILE_CLIPBOARD");}else{self.fs_msg="Select a writable file first";}return;},
            "ls"=>{self.fs_preview.clear();self.fs_msg="Directory listing";return;},
            "home"=>{self.fs_cwd=crate::hi5fs::HOME;self.fs_scroll=0;self.fs_preview.clear();self.fs_selected=None;return;},
            "up"=>{if let Some(f)=&self.hi5fs{self.fs_cwd=f.entry(self.fs_cwd).map_or(crate::hi5fs::ROOT,|e|e.parent.max(crate::hi5fs::ROOT));}self.fs_scroll=0;self.fs_preview.clear();self.fs_selected=None;return;},
            "open"|"cd"=>{let id=self.hi5fs.as_ref().and_then(|f|if arg.is_empty(){self.fs_selected}else{f.resolve(self.fs_cwd,arg)});if let Some(id)=id{if cmd=="cd"&&!self.hi5fs.as_ref().and_then(|f|f.entry(id)).is_some_and(|e|e.dir){self.fs_msg="Not a directory";}else{self.fs_open_id(id);}}else{self.fs_msg="Path not found";}return;},
            "import"=>{self.fs_msg=match self.fs_import(){Ok(())=>"Legacy copies imported; originals retained",Err(e)=>e};return;},_=>{}
        }
        let result=(||->Result<&'static str,&'static str>{
            let fs=self.hi5fs.as_mut().ok_or("Mount or initialise Hi5FS first")?;
            let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;let now=crate::security::now().unwrap_or(0);let cwd=self.fs_cwd;
            match cmd{
                "mkpattern"=>{let(path,len)=arg.split_once(';').ok_or("Usage: mkpattern path; bytes")?;let len=len.trim().parse::<usize>().map_err(|_|"Invalid size")?;let(p,n)=fs.split_path(cwd,path.trim())?;let id=fs.create_stream(&mut disk,p,&n,len,now,|pos,buf|{for(i,b)in buf.iter_mut().enumerate(){*b=((pos+i as u64)%251)as u8;}Ok(())})?;self.fs_selected=Some(id);serial::metric("H5K: HI5FS_STREAM_FILE_BYTES=",len as u64);},
                "mkdir"=>{let (p,n)=fs.split_path(cwd,arg)?;fs.mkdir(&mut disk,p,&n,now)?;},
                "new"=>{let(p,n)=fs.split_path(cwd,arg)?;let v=if n.to_ascii_lowercase().ends_with(".h5doc"){crate::office::Word::new().encode()}else if n.to_ascii_lowercase().ends_with(".h5sheet"){crate::sheet::Sheet::new().encode()}else{alloc::vec::Vec::new()};self.fs_selected=Some(fs.create(&mut disk,p,&n,&v,now)?);},
                "write"=>{let(path,data)=arg.split_once(';').ok_or("Usage: write path; text")?;let path=path.trim();if path.to_ascii_lowercase().ends_with(".h5doc")||path.to_ascii_lowercase().ends_with(".h5sheet"){return Err("Use Hi5Office for native documents");}if let Some(id)=fs.resolve(cwd,path){fs.write(&mut disk,id,data.trim_start().as_bytes(),now)?;}else{let(p,n)=fs.split_path(cwd,path)?;fs.create(&mut disk,p,&n,data.trim_start().as_bytes(),now)?;}},
                "paste"=>{let(id,cut)=self.file_clip.ok_or("File clipboard empty")?;let e=*fs.entry(id).ok_or("Clipboard source missing")?;if e.dir||e.owner!=1{return Err("Clipboard source unavailable");}if cut&&(Some(id)==self.word_native||Some(id)==self.sheet_native||Some(id)==self.slides_native||Some(id)==self.pdf_native){return Err("Close current Office document before move");}let(p,n)=if arg.is_empty(){(cwd,alloc::string::String::from(e.name()))}else{fs.split_path(cwd,arg)?};if fs.child(p,&n).is_some(){return Err("Destination exists; choose another name");}if cut{fs.relocate(&mut disk,id,p,&n,now)?;self.file_clip=None;self.fs_selected=Some(id);}else{self.fs_selected=Some(fs.copy(&mut disk,id,p,&n,now)?);}serial::line("H5K: DESKTOP2_FILE_PASTE_OK");},
                "copy"|"move"|"rename"=>{let(src,dst)=arg.split_once(';').ok_or("Usage: command source; destination")?;let id=fs.resolve(cwd,src.trim()).ok_or("Source not found")?;let(p,n)=if cmd=="rename"{(fs.entry(id).ok_or("Missing source")?.parent,alloc::string::String::from(dst.trim()))}else{fs.split_path(cwd,dst.trim())?};if cmd=="copy"{fs.copy(&mut disk,id,p,&n,now)?;}else{fs.relocate(&mut disk,id,p,&n,now)?;}},
                "delete"=>{let id=if arg.is_empty(){self.fs_selected}else{fs.resolve(cwd,arg)}.ok_or("Entry not found")?;if id==cwd||Some(id)==self.word_native||Some(id)==self.sheet_native||Some(id)==self.slides_native||Some(id)==self.pdf_native{return Err("Close or switch current document/directory first");}if !fs.entry(id).is_some_and(|e|e.owner==1){return Err("Protected entry");}self.fs_confirm=Some(id);serial::line("H5K: DESKTOP2_DELETE_PENDING");return Ok("Type confirm to delete selected entry");},
                "confirm"=>{let id=self.fs_confirm.take().ok_or("No pending deletion")?;fs.remove(&mut disk,id)?;self.fs_selected=None;if self.file_clip.is_some_and(|v|v.0==id){self.file_clip=None;}},
                "check"=>{fs.check(&mut disk)?;serial::line("H5K: HI5FS_CHECK_OK");return Ok("Catalogue and file checksums valid");},
                "saveword"=>{if !arg.to_ascii_lowercase().ends_with(".h5doc"){return Err("Choose a .h5doc path");}let(p,n)=fs.split_path(cwd,arg)?;let data=self.word.encode();let id=fs.create(&mut disk,p,&n,&data,now)?;self.word_native=Some(id);self.word_loaded=true;self.word.dirty=false;self.word_msg="Saved to Hi5FS";serial::line("H5K: HI5FS_WORD_SAVED");},
                "savesheet"=>{if self.sheet_len>0{return Err("Apply pending cell edit first");}if !arg.to_ascii_lowercase().ends_with(".h5sheet"){return Err("Choose a .h5sheet path");}let(p,n)=fs.split_path(cwd,arg)?;let data=self.sheet.encode();let id=fs.create(&mut disk,p,&n,&data,now)?;self.sheet_native=Some(id);self.sheet_changed=false;self.sheet_msg="Workbook saved to Hi5FS";serial::line("H5K: OFFICE_SHEET_SAVED");},
                "exportsheet"=>{if self.sheet_len>0{return Err("Apply pending cell edit first");}if !arg.to_ascii_lowercase().ends_with(".xlsx"){return Err("Choose an .xlsx path");}let(p,n)=fs.split_path(cwd,arg)?;let data=self.sheet.xlsx().ok_or("XLSX export exceeds limit")?;fs.create(&mut disk,p,&n,&data,now)?;self.sheet_msg="Excel workbook exported";serial::line("H5K: OFFICE_XLSX_SAVED");},
                "download"=>{let(p,n)=fs.split_path(cwd,arg)?;let mut data=alloc::vec![0u8;crate::disk::DL_CAP];let r=self.store.load_download(&mut data).ok_or("No saved browser download")?;fs.create(&mut disk,p,&n,&data[..r.len],now)?;},
                _=>return Err("Unknown command - type help")
            }
            serial::line("H5K: HI5FS_TRANSACTION_OK");serial::metric("H5K: HI5FS_GENERATION=",fs.generation()as u64);Ok("Transaction committed and verified")
        })();self.fs_msg=match result{Ok(s)=>s,Err(s)=>s};self.fs_preview.clear();self.fs_scroll=0;
    }
    fn fs_key(&mut self,key:u8){
        self.exe20_last_click=None;
        if self.ctrl&&self.term.shift&&key==0x1e{self.archive_open(self.fs_selected,self.fs_cwd,false);return;}
        if self.ctrl&&matches!(key,0x2e|0x2d|0x2f){let cmd=match key{0x2e=>"clipcopy",0x2d=>"clipcut",_=>"paste"};self.fs_run(cmd);self.draw();return;}
        if key==1{if self.fs_len>0||self.fs_confirm.is_some()||!self.fs_preview.is_empty(){self.fs_len=0;self.fs_confirm=None;self.fs_preview.clear();}else{self.fs_view=false;}self.draw();return;}
        if key==0x1c{let line=alloc::string::String::from(core::str::from_utf8(&self.fs_line[..self.fs_len]).unwrap_or(""));self.fs_len=0;self.fs_line.fill(0);self.fs_run(&line);self.draw();return;}
        if key==0x0e{self.fs_len=self.fs_len.saturating_sub(1);}else if !self.ctrl{if let Some(b)=ascii(key,self.term.shift){if self.fs_len<self.fs_line.len(){self.fs_line[self.fs_len]=b;self.fs_len+=1;}}}self.draw();
    }
    fn fs_click(&mut self,x:usize,y:usize){
        let r=self.win;let bx=r.x+22;let yy=r.y+58;let right=r.x+r.w-14;
        if x>=right-108&&y>=yy&&y<yy+29{self.fs_view=false;self.draw();return;}if x>=right-224&&x<right-116&&y>=yy&&y<yy+29{self.fs_run("transfer");self.draw();return;}
        if self.hi5fs.is_none(){if y>=yy+75&&y<yy+109{if x>=bx&&x<bx+140{self.fs_mount(false);}else if x>=bx+150&&x<bx+300{self.fs_mount(true);}}self.draw();return;}
        for i in 0..6{if self.fs_toolbar(i).hit(x,y){if i==5{self.archive_open(self.fs_selected,self.fs_cwd,false);return;}self.fs_run(["up","home","open","import","check"][i]);self.draw();return;}}
        if y>=yy+91&&y<yy+91+self.fs_rows()*27&&x>=bx&&x<right&&self.fs_preview.is_empty(){
            let ids=self.fs_ids();
            if let Some(&id)=ids.get(self.fs_scroll+(y-yy-91)/27){
                self.fs_confirm=None;
                let exe=self.hi5fs.as_ref().and_then(|fs|fs.entry(id)).is_some_and(|e|!e.dir&&e.name().to_ascii_lowercase().ends_with(".exe"));
                if exe{
                    let now=p::ticks();let double=self.exe20_last_click.is_some_and(|(last,t)|last==id&&now.saturating_sub(t)<=50);
                    self.fs_selected=Some(id);self.fs_preview.clear();
                    if double{self.exe20_last_click=None;serial::line("H5K: EXE20_DOUBLE_CLICK");self.fs_open_id(id);}
                    else{self.exe20_last_click=Some((id,now));self.fs_msg="Executable selected - double-click or Open";serial::line("H5K: EXE20_SINGLE_CLICK");}
                }else{
                    self.exe20_last_click=None;
                    if self.fs_selected==Some(id){self.fs_open_id(id);}else{self.fs_selected=Some(id);self.fs_preview.clear();}
                }
            }else{self.exe20_last_click=None;}
            self.draw();
        }else{self.exe20_last_click=None;}
    }
    fn explorer_cell(&self,i:usize)->Rect{let r=self.win;let x=r.x+22;let y=r.y+146;if self.explorer_grid{let cw=(r.w-50)/2;Rect{x:x+(i%2)*cw,y:y+(i/2)*62,w:cw-5,h:56}}else{Rect{x,y:y+i*31,w:r.w-44,h:29}}}
    fn file_matches(&self,i:usize)->bool{let name=if self.explorer_tab==1{crate::office::NAMES[i]}else{NAMES[i]};app_label_matches(name,&self.file_search[..self.file_search_len])}
    fn draw_window(&self,a:App,q:Palette){
        let c=&self.c;let r=self.win;
        c.panel(r.x,r.y,r.w,r.h,14,q);
        c.round(r.x+1,r.y+1,r.w-2,42,13,q.bar);c.rect(r.x+1,r.y+35,r.w-2,8,q.bar);c.rect(r.x+1,r.y+42,r.w-2,1,q.edge);
        self.icon(a,r.x+8,r.y+4);let title=if a==App::WinCopied{self.copied_window.as_ref().map_or(a.title(),|v|v.title.as_str())}else{a.title()};c.text_limit(r.x+52,r.y+11,title,q.ink,false,r.x+r.w-116);
        let policy=self.window_policy(a);
        if policy.minimize{c.window_control(r.x+r.w-108,r.y+5,0,q);}
        if policy.maximize{c.window_control(r.x+r.w-73,r.y+5,1,q);}
        if policy.close{c.window_control(r.x+r.w-38,r.y+5,2,q);}
        if !self.maximized&&a!=App::WinLive&&policy.resize{for i in 0..3{c.rect(r.x+r.w-4-i*3,r.y+r.h-3-i*3,2,2,q.muted);}}
        let x=self.content_x(a);let y=r.y+58;let right=r.x+r.w-14;
        match a{
            App::Native(i)=>self.native_draw(i as usize,q),
            App::WinLive=>{crate::trial::live_draw(c,x,y,right.saturating_sub(x),(r.y+r.h).saturating_sub(y+8));},
            App::WinCopied=>{if let Some(v)=&self.copied_window{let s=&v.client;if let Some((rect,_,_))=self.copied_client_rect(){for dy in 0..rect.h{for dx in 0..rect.w{let p=s.filtered_pixel(dx,dy,rect.w,rect.h);c.pixel(rect.x+dx,rect.y+dy,[p as u8,(p>>8)as u8,(p>>16)as u8]);}}}}},
            App::WinDemo=>{
                c.title(x,y,"Compiled Windows PE GUI fixture",q.ink);
                c.text_limit(x,y+38,"USER32/GDI32 calls through Hi5Compat",q.muted,false,right);
                c.text_limit(x,y+62,self.store_msg,q.ink,false,right);
                if let Some((xx,yy,ww,hh))=crate::trial::gui_rect(){let left=x+xx as usize;let top=y+90+yy as usize;let width=(ww as usize).min(right.saturating_sub(left));let height=(hh as usize).min((r.y+r.h).saturating_sub(top+20));if width>2&&height>2{c.rect(left,top,width,height,q.ink);c.rect(left+1,top+1,width-2,height-2,q.sub);}}
                c.text_limit(x,y+242,"Original 7-Zip File Manager not launched",q.muted,false,right);
            }
            App::Store=>{
                c.title(x,y,"Hi5Store - verified offline catalogue",q.ink);
                c.text_limit(x,y+40,"7-Zip 26.06 x64 - File Manager and console",q.ink,false,right);
                c.text_limit(x,y+65,if self.package_installed{"Installed - pinned SHA-256 verified"}else{"Not installed"},q.muted,false,right);
                self.button(Rect{x,y:y+98,w:110,h:34},"Install",BLUE,WHITE);
                self.button(Rect{x:x+120,y:y+98,w:110,h:34},"Uninstall",q.sub,q.ink);
                self.button(Rect{x,y:y+144,w:230,h:34},"Open terminal",q.sub,q.ink);self.button(Rect{x:x+240,y:y+144,w:215,h:34},"Open File Manager",if self.package_installed{BLUE}else{q.sub},if self.package_installed{WHITE}else{q.muted});
                c.text_limit(x,y+192,self.store_msg,q.muted,false,right);
                c.text_limit(x,y+220,"I: install   U: uninstall   G: File Manager",q.muted,false,right);
                if let Some(report)=crate::trial::live_exit_report(){for(i,line)in report.iter().enumerate(){c.text_limit(x,y+246+i*22,line,q.ink,false,right);}}
                else{c.text_limit(x,y+246,"H: open with Documents/hi5share copies (8 small files max)",q.muted,false,right);c.text_limit(x,y+268,"J: open live read-only Hi5FS share (4 MiB/file)",q.muted,false,right);c.text_limit(x,y+290,"Native files are not modified",q.muted,false,right);}
            }
            App::System=>{
                if self.settings_sidebar(){c.round(r.x+12,y,158,r.h.saturating_sub(70),10,q.sub);for(i,label)in ["Display","Personalisation","Network","Account","Security","Updates","Devices"].iter().enumerate(){self.button(Rect{x:r.x+18,y:y+8+i*37,w:146,h:32},label,if i==self.settings_tab{BLUE}else{q.sub},if i==self.settings_tab{WHITE}else{q.ink});}}
                if self.settings_tab==5{self.update_draw(q,x,y,right);return;}if self.settings_tab==6{self.hardware_draw(q,x,y,right);return;}
                if self.settings_tab!=0&&(self.settings_sidebar()||self.settings_tab==4){
                    match self.settings_tab{
                    1=>{c.title(x,y,"Personalisation",q.ink);c.text(x,y+42,"Application appearance",q.muted);self.button(Rect{x,y:y+72,w:180,h:36},if self.dark{"Use light theme"}else{"Use dark theme"},BLUE,WHITE);c.text(x,y+130,"Desktop wallpaper",q.muted);self.button(Rect{x,y:y+162,w:140,h:36},"Aurora",if !self.alternate_wall{BLUE}else{q.sub},if !self.alternate_wall{WHITE}else{q.ink});self.button(Rect{x:x+150,y:y+162,w:140,h:36},"Midnight",if self.alternate_wall{BLUE}else{q.sub},if self.alternate_wall{WHITE}else{q.ink});c.text_limit(x,y+218,"Preferences saved to attached data disk.",q.muted,false,right);},
                    2=>{c.title(x,y,"Network",q.ink);c.text(x,y+44,"Open network configuration.",q.muted);self.button(Rect{x,y:y+82,w:180,h:36},"Open Network",BLUE,WHITE);},
                    3=>{c.title(x,y,"Local account",q.ink);c.text_limit(x,y+44,self.auth.account.as_ref().map_or("No account configured",|a|a.username()),q.ink,false,right);self.button(Rect{x,y:y+82,w:180,h:36},if self.auth.account.is_some(){"Lock workspace"}else{"Set up account"},BLUE,WHITE);},
                    4=>{c.title(x,y,"Hi5Security 2.0",q.ink);c.text_limit(x,y+36,if self.auth.account.is_some(){"Authenticated local administrator"}else{"Unprotected development mode - set up account"},q.ink,false,right);
                        c.text_limit(x,y+62,"Idle lock: 5 min | Admin reauth: 10 min",q.muted,false,right);
                        c.text_limit(x,y+88,"Sign-in backoff: 3 to 60 seconds",q.muted,false,right);
                        c.text_limit(x,y+114,"Disk encryption / multi-user isolation unavailable",q.muted,false,right);
                        c.text_limit(x,y+143,"Recent session audit (RAM only)",q.ink,true,right);
                        for(i,a)in self.auth.guard.audit().iter().flatten().take(4).enumerate(){let label=alloc::format!("{}s  {}",a.tick/100,a.event.label());c.text_limit(x,y+169+i*24,&label,q.muted,false,right);}
                        },
                    _=>{}
                    }
                    return;
                }
                c.title(x,y,"Display & appearance",q.ink);c.text_limit(x+260,y+5,"SYSTEM / DISPLAY",q.muted,false,right);c.rect(x,y+32,right.saturating_sub(x),1,q.edge);
                c.text(x,y+38,"Current resolution:",q.muted);c.num(x+170,y+38,c.physical.width as u64,q.ink);c.text(x+224,y+38,"x",q.muted);c.num(x+242,y+38,c.physical.height as u64,q.ink);
                c.text_limit(x,y+67,crate::display::backend(c.physical),q.muted,false,right);
                for (i,&(w,h,label)) in crate::display::MODES.iter().enumerate(){
                    let active=w==c.physical.width&&h==c.physical.height;let enabled=crate::display::mode_available(c.physical,i);
                    self.button(Rect{x:x+(i%3)*142,y:y+96+(i/3)*38,w:134,h:34},label,if active{BLUE}else{q.sub},if active{WHITE}else if enabled{q.ink}else{q.muted});
                }
                c.text_limit(x,y+176,self.display_msg,q.muted,false,right);
                c.text(x,y+202,"Interface scaling (Ctrl+Shift+1 to 5)",q.muted);
                for (i,(scale,label)) in [(100,"100%"),(125,"125%"),(150,"150%"),(175,"175%"),(200,"200%")].into_iter().enumerate(){let active=scale==c.scale;self.button(Rect{x:x+i*83,y:y+228,w:79,h:32},label,if active{BLUE}else{q.sub},if active{WHITE}else if Canvas::supported(c.physical,scale){q.ink}else{q.muted});}
                self.button(Rect{x,y:y+266,w:180,h:30},if self.dark{"Use light theme"}else{"Use dark theme"},q.sub,q.ink);if !self.settings_sidebar(){self.button(Rect{x:x+190,y:y+266,w:120,h:30},"Updates",BLUE,WHITE);}else{c.text_limit(x+186,y+270,if self.auth.account.is_some(){"Ctrl+Shift+L: Lock"}else{"Ctrl+Shift+L: Account setup"},q.muted,false,right);}
            }
            App::Files=>{
                if self.fs_view{self.fs_draw(q);return;}
                self.button(Rect{x:right-96,y,w:90,h:29},"Hi5FS",BLUE,WHITE);c.title(x,y,"Hi5Explorer",q.ink);c.text_limit(x+180,y+5,if self.explorer_tab==1{"Workspace / Office"}else{"Workspace / Notes"},q.muted,false,right-102);
                c.rect(x,y+32,r.w-44,1,q.edge);
                if self.explorer_tab==1{self.button(Rect{x,y:y+43,w:106,h:34},"Notes",q.sub,q.ink);self.button(Rect{x:x+116,y:y+43,w:130,h:34},"Office",BLUE,WHITE);}
                else{self.button(Rect{x,y:y+43,w:106,h:34},"New note",BLUE,WHITE);self.button(Rect{x:x+116,y:y+43,w:90,h:34},"Delete",q.sub,q.ink);self.button(Rect{x:x+216,y:y+43,w:130,h:34},"Office",q.sub,q.ink);}
                self.button(Rect{x:x+356,y:y+43,w:100,h:34},if self.explorer_grid{"List view"}else{"Grid view"},q.sub,q.ink);
                for i in 0..FILE_COUNT{if !self.file_matches(i){continue;}let cell=self.explorer_cell(i);let selected=self.explorer_tab==0&&i==self.file;let name=if self.explorer_tab==1{crate::office::NAMES[i]}else{NAMES[i]};let detail=if self.explorer_tab==1{"Open in Hi5Word"}else if self.cache[i].present{"Document"}else{"Empty slot"};c.round(cell.x,cell.y,cell.w,cell.h,6,if selected{q.edge}else{q.sub});
                    if self.explorer_grid{self.icon(if self.explorer_tab==1{App::Word}else{App::Notepad},cell.x+7,cell.y+10);c.text_limit(cell.x+47,cell.y+5,name,q.ink,false,cell.x+cell.w-4);c.text_limit(cell.x+47,cell.y+29,detail,q.muted,false,cell.x+cell.w-4);}
                    else{c.text_limit(cell.x+8,cell.y+1,name,q.ink,false,cell.x+155);c.text_limit(cell.x+156,cell.y+1,detail,q.muted,false,cell.x+cell.w-6);if self.explorer_tab==0&&self.cache[i].present&&cell.w>=390{c.num(cell.x+315,cell.y+1,self.cache[i].len as u64,q.ink);c.text(cell.x+354,cell.y+1,"B",q.muted);}}
                }
                c.round(x,y+216,r.w-44,28,6,if self.file_search_focus{q.edge}else{q.sub});c.text_limit(x+8,y+218,if self.file_search_len==0{"Search slots (Ctrl+F)"}else{core::str::from_utf8(&self.file_search[..self.file_search_len]).unwrap_or("")},q.ink,false,right);
                c.text_limit(x,y+250,if self.file_search_focus{"Enter: apply   Esc: clear"}else if self.explorer_tab==1{"Native Office slots - select to open"}else if self.store.attached(){"Local data disk - four note slots"}else{"RAM workspace - not persistent"},q.muted,false,right);
            }
            App::Network=>{
                c.title(x,y,"Network status",q.ink);c.round(x,y+44,r.w-44,91,8,q.sub);c.text(x+16,y+55,crate::net::adapter_label(),q.ink);
                c.text(x+16,y+83,"Detected PCI network devices:",q.muted);c.num(x+260,y+83,self.nics as u64,q.ink);
                if let Some(n)=&self.nic{let (ip,gw,dns)=n.config();for (i,(label,value)) in [("IP address",ip),("Gateway",gw),("DNS server",dns)].iter().enumerate(){let yy=y+148+i*24;c.text(x,yy,label,q.muted);draw_ip(c,x+140,yy,*value,q.ink);}}
                self.button(Rect{x,y:y+229,w:190,h:34},"Connect / DHCP (C)",BLUE,WHITE);c.text_limit(x,y+267,self.net_status,q.muted,false,right);
            }
            App::Browser=>{
                // Chrome-inspired native browser chrome with theme-aware tabs.
                let strip=if self.dark{[39,43,48]}else{[222,230,241]};
                let active=if self.dark{[57,61,67]}else{[250,252,255]};
                let idle=if self.dark{[45,49,55]}else{[213,223,237]};
                let field=if self.dark{[38,41,47]}else{[236,241,248]};
                let ink=if self.dark{[231,234,239]}else{[40,49,61]};
                let muted=if self.dark{[175,184,196]}else{[93,108,126]};
                c.round(x-8,y-7,r.w-28,113,10,strip);
                c.round(x-8,y+29,r.w-28,77,8,active);
                let tw=self.tab_width();
                for i in 0..self.tab_count{let tx=x+i*tw;let selected=i==self.tab_index;c.round(tx,y,tw-4,28,8,if selected{active}else{idle});let u=&self.tabs[i];let label=if u.len==0{"New tab"}else{let raw=&u.url[..u.len];let host=raw.strip_prefix(b"https://").or_else(||raw.strip_prefix(b"http://")).unwrap_or(raw);let host=host.split(|v|matches!(*v,b'/'|b'?')).next().unwrap_or(host);core::str::from_utf8(host).unwrap_or("Website")};let ti=if selected{ink}else{muted};c.text_limit(tx+8,y+4,label,ti,false,tx+tw-25);c.text(tx+tw-20,y+4,"x",ti);}
                self.button(Rect{x:x+self.tab_count*tw,y,w:35,h:28},"+",strip,ink);
                for (ox,w,label) in [(0,35,"<"),(39,35,">"),(78,65,"Reload"),(147,59,"Home"),(210,81,"Assets"),(295,80,"Settings")]{self.button(Rect{x:x+ox,y:y+33,w,h:30},label,active,ink);}
                if r.w>=540{self.button(Rect{x:x+379,y:y+33,w:90,h:30},"Downloads",active,ink);}
                c.round(x,y+69,r.w-132,32,16,field);
                let https=self.url[..self.url_len].starts_with(b"https://");c.text(x+9,y+74,if https{"HTTPS"}else{"URL"},muted);c.rect(x+66,y+76,1,18,muted);
                if self.url_len==0{c.text_limit(x+76,y+74,"Search or enter website",muted,false,right-90);}
                else if let Ok(t)=core::str::from_utf8(&self.url[..self.url_len]){c.text_limit(x+76,y+74,t,ink,false,right-90);}
                self.button(Rect{x:r.x+r.w-95,y:y+69,w:72,h:32},"Go",BLUE,WHITE);
                c.text_limit(x,y+106,self.web_msg,q.muted,false,right);
                let top=y+130;let floor=r.y+r.h-25;
                if self.browser_settings{
                    c.rect(x,top,right.saturating_sub(x),floor.saturating_sub(top),q.sub);c.text_limit(x+10,top+3,"Browser settings",q.ink,false,right);
                    for (i,label,on) in [(0,"Automatic images and CSS",self.auto_graphics),(1,"JavaScript (automatic)",self.auto_script),(2,"Show technical diagnostics",self.browser_diagnostics),(3,"Block ads and trackers",self.adblock)]{let ty=top+27+i*32;if ty+29<=floor{c.text_limit(x+10,ty+5,label,q.ink,false,right-88);self.button(Rect{x:right-78,y:ty,w:68,h:27},if on{"On"}else{"Off"},if on{BLUE}else{q.panel},if on{WHITE}else{q.ink});}}
                    if top+183<=floor{c.text_limit(x+10,top+159,crate::browser_engine::status(),q.muted,false,right);}
                    if top+207<=floor{c.text_limit(x+10,top+183,"Websites: native QuickJS / compatibility fallback | Hi5Script: local.",q.muted,false,right);}
                    if top+239<=floor{self.button(Rect{x:x+10,y:top+210,w:180,h:28},"Hi5Script local test",BLUE,WHITE);}
                }else if self.web_ok{
                    let mut top=top;if self.browser_diagnostics{c.text(x,top,"HTTP",q.muted);c.num(x+48,top,self.web_status as u64,q.ink);c.text(x+100,top,"Bytes",q.muted);c.num(x+155,top,self.web_len as u64,q.ink);c.text(x+252,top,"DOM",q.muted);c.num(x+298,top,self.page.dom_nodes as u64,q.ink);top+=24;}
                    let kind=match crate::compat::classify(&self.web[..self.web_len]){crate::compat::Kind::Pe64=>"PE64 executable candidate",crate::compat::Kind::Pe32=>"PE32 executable candidate",crate::compat::Kind::Compound=>"OLE compound-file candidate",_=>"Text or unknown binary"};
                    if self.web_text{
                        let w=right.saturating_sub(x+13);c.rect(x,top,w,floor.saturating_sub(top),WHITE);
                        self.page.draw(c,x,top+3,x+w,floor,self.web_scroll,[30,34,40],[235,238,242]);
                        let rows=self.page.rows(w).max(1);let h=floor.saturating_sub(top);if h>20{c.rect(right-10,top,9,h,q.sub);let thumb=(h*6/rows).clamp(14,h);let offset=(h-thumb)*self.web_scroll.min(rows-1)/rows.saturating_sub(1).max(1);c.round(right-10,top+offset,9,thumb,3,BLUE);}
                    }else if let Some(photo)=&self.web_photo{
                        let bw=(r.w.saturating_sub(50)/2).min(170);self.button(Rect{x,y:top+2,w:bw,h:30},"Save image (F9)",q.sub,q.ink);self.button(Rect{x:x+bw+6,y:top+2,w:bw,h:30},"Save & open",BLUE,WHITE);
                        c.text_limit(x,top+37,&alloc::format!("{} x {} | {} bytes | original file",photo.w,photo.h,self.web_len),q.muted,false,right);
                        photo.draw_view(c,Rect{x,y:top+62,w:right.saturating_sub(x),h:floor.saturating_sub(top+66)},100);
                    }else if let Some(bitmap)=crate::webpage::Bitmap::parse(&self.web[..self.web_len]){bitmap.draw(c,x,top+3,r.w-44,floor.saturating_sub(top+6));}else{
                        c.text_limit(x,top+2,kind,q.ink,false,right);c.text_limit(x,top+26,"Binary preview - execution disabled",q.muted,false,right);
                        let src=&self.source[..self.source_len];let path=src.split(|b|*b==b'?').next().unwrap_or(&[]);let name=path.rsplit(|b|*b==b'/').next().unwrap_or(&[]);if let Ok(t)=core::str::from_utf8(name){c.text_limit(x,top+50,t,q.ink,false,right);}
                        if self.web_status==200&&top+108<=floor{self.button(Rect{x,y:top+74,w:180,h:30},"Save download (F9)",q.sub,q.ink);}
                    }
                }else{
                    c.round(x,top,right.saturating_sub(x),floor.saturating_sub(top),12,HI5_NAVY);
                    if top+34<=floor{c.text_limit(x+12,top+9,"Hi5Browser | Your workspace",HI5_MINT,true,right-8);}
                    if top+76<=floor{for(i,label)in ["Web search","Hi5Central","Hi5Office"].iter().enumerate(){let(dx,w)=start_tile(r.w,i);self.button(Rect{x:x+dx,y:top+40,w,h:30},label,if i==0{HI5_MINT}else{HI5_SURFACE},if i==0{HI5_NAVY}else{WHITE});}}
                    if top+108<=floor{c.text_limit(x+12,top+83,"Enter a website, search term or images cats.",HI5_PALE,false,right-8);}
                    if top+132<=floor{c.text_limit(x+12,top+108,"Local workspace | Ctrl+L address | Ctrl+T new tab",HI5_PALE,false,right-8);}
                }
            }
            App::Office=>self.office_draw(),
            App::Slides=>self.pages_draw(false),
            App::Pdf=>self.pages_draw(true),
            App::Word=>self.word_draw(q),
            App::TaskManager=>self.runtime_draw(q),
            App::Notepad=>{
                self.button(Rect{x,y:y+1,w:82,h:33},"Save",BLUE,WHITE);
                self.button(Rect{x:x+92,y:y+1,w:82,h:33},"Clear",q.sub,q.ink);
                c.text_limit(x+186,y+6,if self.save_status==2{"RAM only / save failed"}else if self.dirty{"Unsaved changes"}else if self.save_status==1{"Saved to data disk"}else{NAMES[self.file]},q.muted,false,right);
                c.round(x,y+44,r.w-44,r.h.saturating_sub(162),6,q.sub);
                let mut yy=y+52;
                for line in self.note[..self.note_len].split(|b|*b==10){
                    if line.is_empty(){yy+=20;continue;}
                    for part in line.chunks(38){if yy>=r.y+r.h-48{break;}if let Ok(t)=core::str::from_utf8(part){c.text_limit(x+8,yy,t,q.ink,false,right-8);}yy+=20;}
                    if yy>=r.y+r.h-48{break;}
                }
                c.text_limit(x,r.y+r.h-33,"F6 / Ctrl+S save - F7 next file - Esc close",q.muted,false,right);
            }
            App::Sheet=>self.sheet_draw(),
            App::Terminal=>{
                c.rect(r.x+8,r.y+49,r.w-16,r.h-57,[22,32,43]);let fg=[220,234,247];let green=[112,220,164];
                c.text_limit(x,y,"Hi5Shell - native diagnostic console",fg,false,right);
                c.text_limit(x,y+29,"Type help or rmmstatus for device management.",fg,false,right);
                if self.rmm.entering{c.text_limit(x,y+91,"Tenant enrollment token (masked)",fg,false,right);let stars=[b'*';crate::rmm_protocol::TOKEN_MAX];c.text_limit(x,y+133,core::str::from_utf8(&stars[..self.rmm.len]).unwrap_or(""),green,false,right);c.text_limit(x,y+174,"Enter: enroll | Esc: cancel",fg,false,right);return;}
                if self.term.last_len>0{c.text(x,y+63,">",green);if let Ok(t)=core::str::from_utf8(&self.term.last[..self.term.last_len]){c.text_limit(x+16,y+63,t,fg,false,right);}}
                if self.term.result==24{
                    c.text_limit(x,y+91,if crate::trial::help_ok(){"7-Zip help qualified"}else if crate::trial::command_ok(){"7-Zip command completed"}else{"7-Zip command stopped"},fg,false,right);
                    if crate::trial::command_ok(){c.text(x,y+111,"Exit code:",fg);c.num(x+95,y+111,crate::trial::exit_code()as u64,green);}else{c.text_limit(x,y+111,"Execution failed or interrupted",fg,false,right);}
                    let mut err=[0u8;192];let n=crate::trial::diagnostic(&mut err);let mut row=y+133;
                    if n!=0{if let Ok(s)=core::str::from_utf8(&err[..n]){c.text_limit(x,row,s,fg,false,right);}row+=20;}
                    let bottom=r.y+r.h;let maxrows=bottom.saturating_sub(row+58)/20;
                    let raw=crate::trial::output_bytes();let text=core::str::from_utf8(raw).unwrap_or("Non UTF-8 output");
                    for (i,line) in text.lines().skip(self.term.scroll).take(maxrows).enumerate(){c.text_limit(x,row+i*20,line,fg,false,right);}
                    let prompt=bottom.saturating_sub(48);c.text(x,prompt,">",green);
                    if let Ok(t)=core::str::from_utf8(&self.term.buf[..self.term.len]){c.text_limit(x+16,prompt,t,fg,false,right);}
                    c.text_limit(x,bottom.saturating_sub(25),"PgUp/PgDn: scroll | Esc: close",fg,false,right);return;
                }
                match self.term.result{
                    1=>{c.text_limit(x,y+91,"F12: Hi5Store | Ctrl+F6: fixture | 7zlive: live trial",fg,false,right);c.text_limit(x,y+111,"rmm | rmmstatus | rmmping | rmmstop",fg,false,right);}
                    36=>{c.text_limit(x,y+91,self.rmm.msg,fg,false,right);c.text_limit(x,y+111,"Session only - no remote commands",fg,false,right);}
                    2=>{c.text(x,y+91,"Managed MiB:",fg);c.num(x+126,y+91,self.ram,green);}
                    3=>c.text(x,y+91,concat!("Hi5OS ",env!("CARGO_PKG_VERSION")),fg),
                    4=>{for i in 0..FILE_COUNT{if self.cache[i].present{c.text(x+i*110,y+91,NAMES[i],fg);}}},
                    5=>c.text(x,y+91,"Appearance changed",fg),
                    6=>c.text(x,y+91,"Unknown command",fg),7=>c.text_limit(x,y+91,"PE32/PE64 + OLE probe only; no execution",fg,false,right),
                    8=>{c.text_limit(x,y+91,crate::security::status_text(),fg,false,right);if let Some(t)=crate::security::now(){c.text(x,y+111,"UTC epoch:",fg);c.num(x+105,y+111,t,green);}else{c.text(x,y+111,"Clock unavailable",fg);}},
                    9=>{c.text_limit(x,y+91,"Hi5Sheet: set a1 12 / get a1 / SUM",fg,false,right);c.text_limit(x,y+111,"F11: workbook | Ctrl+S save to Hi5FS",fg,false,right);},
                    10=>{c.text(x,y+91,"Cell value:",fg);let v=self.sheet_result;if v<0{c.text(x+105,y+91,"-",green);}c.num(x+119,y+91,v.unsigned_abs(),green);},
                    11=>c.text_limit(x,y+91,"Invalid cell, formula, cycle or overflow",fg,false,right),
                    12=>{c.text_limit(x,y+91,"Windows PE64 fixture exited successfully",fg,false,right);c.text(x,y+111,"ExitProcess result: 42",green);},
                    13=>c.text_limit(x,y+91,"Windows PE fixture failed",fg,false,right),
                    14=>{c.text(x,y+91,"Imported DLLs:",fg);c.num(x+150,y+91,self.pe_report.dlls as u64,green);c.text(x+230,y+91,"Functions:",fg);c.num(x+330,y+91,self.pe_report.functions as u64,green);c.text_limit(x,y+111,"Read-only inventory; external execution blocked",fg,false,right);},
                    15=>c.text_limit(x,y+91,"No valid PE64 download or unsupported imports",fg,false,right),
                    16=>{c.text_limit(x,y+91,"Four Windows API calls verified",fg,false,right);c.text(x,y+111,"Runtime exit code: 42",green);},
                    17=>c.text_limit(x,y+91,"Windows runtime test failed",fg,false,right),
                    18=>{c.text(x,y+91,"DIR64 relocations:",fg);c.num(x+185,y+91,self.rebase.count as u64,green);c.text_limit(x,y+111,"Inert image mapped; execution disabled",fg,false,right);},
                    19=>c.text_limit(x,y+91,"No supported relocatable PE64 download",fg,false,right),
                    20=>{let mut b=[0u8;128];let n=crate::platform::console_output(&mut b);if let Ok(t)=core::str::from_utf8(&b[..n]){c.text_limit(x,y+91,t,fg,false,right);}c.text(x,y+111,"Console exit code: 42",green);},
                    21=>c.text_limit(x,y+91,"Windows console test failed",fg,false,right),
                    22=>c.text_limit(x,y+91,"User fault and timeout recovered",green,false,right),23=>c.text_limit(x,y+91,"Trial containment unavailable or failed",fg,false,right),
                    24=>{},
                    25=>c.text_limit(x,y+91,"Trial blocked: verified 7za.exe required",fg,false,right),26=>c.text_limit(x,y+91,"7-Zip portable package installed on data disk",green,false,right),27=>c.text_limit(x,y+91,"Install requires Hi5OS data disk",fg,false,right),28=>c.text_limit(x,y+91,"Archive workspace source saved",green,false,right),29=>c.text_limit(x,y+91,"Archive workspace operation failed",fg,false,right),30=>c.text_limit(x,y+91,"ZIP and 7z extracted bytes match source",green,false,right),31=>c.text_limit(x,y+91,"MSI compound streams verified; install not executed",green,false,right),32=>c.text_limit(x,y+91,"MSI container unsupported or invalid",fg,false,right),33=>c.text_limit(x,y+91,"Portable package uninstalled; files retained",green,false,right),34=>{c.text_limit(x,y+91,"Original 7-Zip GUI runtime reached (diagnostic)",green,false,right);c.text(x,y+111,"API calls:",fg);c.num(x+120,y+111,crate::trial::original_gui_calls(),green);},35=>c.text_limit(x,y+91,"Original GUI startup blocked; see serial log",fg,false,right),_=>{}
                }
                c.text(x,y+133,">",green);
                if let Ok(t)=core::str::from_utf8(&self.term.buf[..self.term.len]){c.text_limit(x+16,y+133,t,fg,false,right);}
                c.text(x,y+174,"Esc: close terminal",fg);
            }
        }
    }
    fn select(&mut self,a:App){if self.auth.stage!=0||a==App::WinCopied&&self.copied_window.is_none(){return;}self.exe20_approval=None;self.exe20_last_click=None;self.pin_target=None;self.ribbon_hover=None;self.office_menu=None;self.slides_present=false;self.rmm.cancel_input();let animate=a!=App::WinLive&&(self.app.is_none()||self.minimized||self.app!=Some(a));self.file_search_focus=false;self.context=None;self.notifications=false;self.task_switch=false;if a==App::Files&&self.app!=Some(a)&&!self.background.iter().flatten().any(|s|s.app==a){self.explorer_tab=0;self.file_search_len=0;}if a==App::System&&self.app!=Some(a)&&!self.background.iter().flatten().any(|s|s.app==a){self.settings_tab=0;}self.search_focus=false;self.search_len=0;self.shell_notice=None;if self.app!=Some(a){let previous=self.app;if previous==Some(App::WinLive){crate::trial::live_close();}else{self.park_window();}if let Some(s)=self.take_window(a){self.win=s.win;self.restore=s.restore;self.maximized=s.maximized;}else if a==App::Browser{let(restore,win)=browser_first_open(self.c.fb.width,self.bar_y());self.restore=restore;self.win=win;self.maximized=true;serial::line("H5K: BROWSER_WINDOW_MAXIMISED_FIRST_OPEN");}else{if office_app(a)||matches!(a,App::Native(_))||self.c.fb.width>=1600{self.win=office_default(self.c.fb.width,self.bar_y());}else if previous.is_some_and(|p|office_app(p)||p==App::Browser){let w=if crate::boot::vmware(){900}else{560}.min(self.c.fb.width.saturating_sub(108));let h=if crate::boot::vmware(){640}else{365}.min(self.bar_y().saturating_sub(12));self.win=Rect{x:((self.c.fb.width-w)/2+44).min(self.c.fb.width-w),y:((self.bar_y().saturating_sub(h))/2+18).min(self.bar_y().saturating_sub(h)),w,h};}else{self.win=self.restore;self.win.x=(self.win.x+24).min(self.c.fb.width.saturating_sub(self.win.w));self.win.y=(self.win.y+18).min(self.bar_y().saturating_sub(self.win.h));}self.restore=self.win;self.maximized=false;}serial::line("H5K: GUI_WINDOW_FOCUSED");if office_app(a){serial::metric("H5K: OFFICE_WINDOW_WIDTH=",self.win.w as u64);serial::metric("H5K: OFFICE_WINDOW_HEIGHT=",self.win.h as u64);}}if a==App::WinLive&&!self.maximized{self.restore=self.win;self.win=self.full_window();self.maximized=true;}if a==App::WinDemo{self.store_msg=if crate::trial::run_gui_fixture(){"PE/DLL and Win32 drawing fixture passed"}else{"PE GUI fixture failed"};}if a==App::Store{let b=unsafe{&mut *ptr::addr_of_mut!(APP_BUFFER)};self.package_installed=self.store.load_7zip(b).is_some();}if a==App::Native(11)&&self.hi5fs.is_none(){self.fs_mount(false);}if a==App::Notepad&&!self.dirty{self.load_note();}if a==App::Word&&!self.word_loaded{self.word_open(0);self.word_loaded=true;}self.app=Some(a);self.minimized=false;self.menu=false;if a==App::WinLive{serial::metric("H5K: COMPAT1041_POINTER=",((self.mx as u64)<<32)|self.my as u64);serial::metric("H5K: COMPAT1041_GUI_ORIGIN=",((self.content_x(a)as u64)<<32)|(self.win.y+58)as u64);}serial::line(match a{App::System=>"H5K: GUI_SYSTEM_OPEN",App::Files=>"H5K: GUI_FILES_OPEN",App::Network=>"H5K: GUI_NETWORK_OPEN",App::Terminal=>"H5K: GUI_TERMINAL_OPEN",App::Notepad=>"H5K: GUI_NOTEPAD_OPEN",App::Browser=>"H5K: GUI_BROWSER_OPEN",App::Sheet=>"H5K: GUI_SHEET_OPEN",App::Store=>"H5K: GUI_STORE_OPEN",App::WinDemo=>"H5K: GUI_WINDEMO_OPEN",App::WinLive=>"H5K: GUI_WINLIVE_OPEN",App::WinCopied=>"H5K: EXE12_NATIVE_WINDOW_FOCUSED",App::Word=>"H5K: GUI_WORD_OPEN",App::TaskManager=>"H5K: GUI_TASKMANAGER_OPEN",App::Office=>"H5K: GUI_OFFICE_OPEN",App::Slides=>"H5K: GUI_SLIDES_OPEN",App::Pdf=>"H5K: GUI_PDF_OPEN",App::Native(_)=>"H5K: GUI_NATIVE_OPEN"});if let App::Native(i)=a{serial::line(&alloc::format!("H5K: NATIVE_APP_OPEN={}",NATIVE_NAMES[i as usize]));}self.draw();if animate{self.animate_window(self.win,true);}}
    fn persist_appearance(&mut self){self.auth.dark=self.dark;if self.store.save_appearance(self.dark as u8|((self.alternate_wall as u8)<<1)){serial::line("H5K: APPEARANCE_SAVED");self.notify("Appearance preferences saved");}}
    fn theme(&mut self){self.dark=!self.dark;self.persist_appearance();serial::line(if self.dark{"H5K: GUI_THEME_DARK"}else{"H5K: GUI_THEME_LIGHT"});self.draw();}
    fn cache_current(&mut self){let s=&mut self.cache[self.file];s.data=self.files.data;s.len=self.files.len;s.present=self.files.present;}
    fn switch_file(&mut self,i:usize){
        if i>=FILE_COUNT||i==self.file{return;}
        if self.dirty{serial::line("H5K: FILE_SWITCH_UNSAVED");return;}
        self.cache_current();self.file=i;
        if self.store.attached(){let _=self.store.load(i);}
        let s=self.cache[i];self.files.data=s.data;self.files.len=s.len;self.files.present=s.present;
        self.load_note();self.save_status=0;serial::metric("H5K: GUI_FILE_SELECTED=",i as u64);self.draw();
    }
    // The picker has its own location; it never changes Explorer's current folder.
    // Initialise only the verified blank reserved Hi5FS region on a recognised disk.
    fn picker_mount(&mut self,allow_create:bool)->Result<(),&'static str>{
        if self.hi5fs.is_some(){return Ok(());}
        let mut disk=self.store.hi5disk().ok_or("No data disk: attach the Hi5OS SATA/AHCI data image")?;
        let user=self.auth.account.as_ref().map_or("Local",|a|a.username());
        let fs=match crate::hi5fs::Fs::mount(&mut disk)?{
            Some(fs)=>fs,None if allow_create=>{let fs=crate::hi5fs::Fs::format(&mut disk,user,crate::security::now().unwrap_or(0))?;serial::line("H5K: OFFICE_STORAGE_INITIALISED");fs},
            None=>return Err("No saved files yet. Save a new document first.")
        };
        if !fs.entry(crate::hi5fs::HOME).is_some_and(|e|e.name()==user){return Err("Volume belongs to a different local workspace");}
        serial::line(if fs.recovered{"H5K: HI5FS_RECOVERED"}else{"H5K: HI5FS_MOUNTED"});self.hi5fs=Some(fs);Ok(())
    }
    fn picker_open(&mut self,mode:OfficeFile){
        use alloc::string::String;
        if matches!(mode,OfficeFile::Sheet|OfficeFile::Xlsx|OfficeFile::Csv|OfficeFile::OpenSheet)&&self.sheet_len>0{self.sheet_msg="Apply pending cell edit first";self.draw();return;}
        if mode==OfficeFile::OpenWord&&self.word.dirty||mode==OfficeFile::OpenSheet&&self.sheet_changed||mode==OfficeFile::OpenSlides&&self.slides.dirty||mode==OfficeFile::OpenPdf&&self.pdf.dirty{self.show_notice("Save current changes before opening another file.");return;}
        let status=self.picker_mount(!mode.opening());
        let current=match mode{OfficeFile::Word|OfficeFile::Docx|OfficeFile::OpenWord=>self.word_native,OfficeFile::Slides|OfficeFile::Pptx|OfficeFile::SlidesPdf|OfficeFile::OpenSlides=>self.slides_native,OfficeFile::Pdf|OfficeFile::OpenPdf=>self.pdf_native,_=>self.sheet_native};
        let entry=current.and_then(|id|self.hi5fs.as_ref().and_then(|f|f.entry(id)));
        let folder=entry.map_or(crate::hi5fs::DOCUMENTS,|e|e.parent);
        let mut name=String::new();
        if !mode.opening(){let stem=entry.map_or(match mode{OfficeFile::Word|OfficeFile::Docx=>"Document",OfficeFile::Slides|OfficeFile::Pptx|OfficeFile::SlidesPdf=>"Presentation",OfficeFile::Pdf=>"PDF document",_=>"Workbook"},|e|e.name().rsplit_once('.').map_or(e.name(),|(a,_)|a));name.push_str(stem);name.push_str(mode.ext());}
        self.picker=Some(OfficePicker{mode,folder,name,replace_name:true,scroll:0,selected:None,overwrite:None,msg:status.err().unwrap_or("Choose folder and filename | Enter: save/open")});
        self.menu=false;self.context=None;self.notifications=false;self.task_switch=false;self.word_find=false;serial::line("H5K: OFFICE_FILE_DIALOG_OPEN");self.draw();
    }
    fn picker_rect(&self)->Rect{let w=self.c.fb.width.saturating_sub(32).min(640);let h=self.bar_y().saturating_sub(20).min(390);Rect{x:(self.c.fb.width-w)/2,y:(self.bar_y()-h)/2,w,h}}
    fn picker_rows(&self)->usize{self.picker_rect().h.saturating_sub(190)/25}
    fn picker_entries(&self,d:&OfficePicker)->alloc::vec::Vec<u32>{
        let Some(fs)=&self.hi5fs else{return alloc::vec::Vec::new();};let mut entries:alloc::vec::Vec<_>=fs.entries().iter().filter(|e|e.parent==d.folder&&(e.dir||d.mode!=OfficeFile::GuestFolder&&d.mode.accepts(e.name()))).collect();
        entries.sort_unstable_by(|a,b|b.dir.cmp(&a.dir).then(a.name().cmp(b.name())));entries.iter().map(|e|e.id).collect()
    }
    fn picker_draw(&self){
        let Some(d)=&self.picker else{return;};let r=self.picker_rect();let c=&self.c;let x=r.x+14;let right=r.x+r.w-14;let y=r.y;let bottom=y+r.h;
        c.round(r.x,r.y,r.w,r.h,12,HI5_SURFACE);c.round(r.x+1,r.y+1,r.w-2,r.h-2,11,HI5_NAVY);
        c.text_limit(x,y+8,d.mode.title(),WHITE,true,right);
        self.button(Rect{x:right-75,y:y+4,w:75,h:30},"Cancel",HI5_SURFACE,HI5_PALE);
        if let Some(fs)=&self.hi5fs{
            let path=fs.path(d.folder);c.text_limit(x,y+38,&path,HI5_PALE,false,right);
            let bw=(r.w-36)/5;
            for(i,label)in ["Up","Home","Desktop","Documents","Downloads"].iter().enumerate(){self.button(Rect{x:x+i*bw,y:y+63,w:bw-4,h:27},label,HI5_SURFACE,HI5_PALE);}
            let ids=self.picker_entries(d);
            for (i,id) in ids.iter().skip(d.scroll).take(self.picker_rows()).enumerate(){if let Some(e)=fs.entry(*id){let yy=y+95+i*25;c.round(x,yy,right-x,23,4,if d.selected==Some(*id){[24,104,108]}else{HI5_SURFACE});c.text_limit(x+6,yy+1,if e.dir{"DIR"}else{"FILE"},HI5_MINT,false,x+53);c.text_limit(x+56,yy+1,e.name(),WHITE,false,right-5);}}
        }else{c.text_limit(x,y+54,"Storage is unavailable. No file has been saved.",HI5_CORAL,false,right);c.text_limit(x,y+82,"Attach the persistent Hi5OS data disk and retry.",HI5_PALE,false,right);}
        if d.mode==OfficeFile::GuestFolder{c.text_limit(x,bottom-94,"Destination folder",HI5_PALE,false,right);}
        else{c.text_limit(x,bottom-94,"Filename",HI5_PALE,false,x+100);c.round(x+102,bottom-97,right-x-102,29,5,if d.replace_name{[24,104,108]}else{HI5_SURFACE});c.text_limit(x+108,bottom-94,&d.name,WHITE,false,right-4);}
        let msg=if d.overwrite.is_some(){"File exists. Confirm Replace or cancel."}else{d.msg};c.text_limit(x,bottom-62,msg,if d.overwrite.is_some()||self.hi5fs.is_none(){HI5_CORAL}else{HI5_PALE},false,right);
        if !d.mode.opening()&&!d.mode.guest()&&self.hi5fs.is_some(){self.button(Rect{x,y:bottom-34,w:115,h:27},"New folder",HI5_SURFACE,HI5_PALE);}
        if self.hi5fs.is_some(){self.button(Rect{x:right-145,y:bottom-34,w:145,h:27},if d.overwrite.is_some(){"Replace"}else if d.mode.opening(){"Open"}else if d.mode==OfficeFile::GuestFolder{"Select folder"}else if d.mode.guest(){"Choose path"}else{"Save"},HI5_MINT,HI5_NAVY);}
    }
    fn picker_folder(&mut self,id:u32){if let Some(d)=self.picker.as_mut(){if self.hi5fs.as_ref().is_some_and(|f|f.entry(id).is_some_and(|e|e.dir)&&(id==crate::hi5fs::HOME||f.path(id).starts_with(alloc::format!("{}/",f.path(crate::hi5fs::HOME)).as_str()))){d.folder=id;d.scroll=0;d.selected=None;d.overwrite=None;d.msg=if d.mode==OfficeFile::GuestFolder{"Select this destination folder"}else{"Choose folder and filename | Enter: save/open"};}}self.draw();self.exe30f_picker_metrics();}
    fn exe30f_picker_metrics(&self){
        if !self.picker.as_ref().is_some_and(|d|d.mode==OfficeFile::GuestFolder){return;}
        let r=self.picker_rect();let x=r.x+14;let bw=(r.w-36)/5;let right=r.x+r.w-14;
        serial::metric("H5K: EXE30F_PICKER_DOWNLOADS_POINT=",(((x+4*bw+(bw-4)/2)as u64)<<32)|(r.y+76)as u64);
        serial::metric("H5K: EXE30F_PICKER_SELECT_POINT=",(((right-72)as u64)<<32)|(r.y+r.h-21)as u64);
        if let Some(d)=self.picker.as_ref(){serial::metric("H5K: EXE30F_PICKER_FOLDER=",d.folder as u64);}
    }
    fn picker_choose(&mut self,id:u32){let Some(e)=self.hi5fs.as_ref().and_then(|f|f.entry(id)).copied()else{return;};if e.dir{self.picker_folder(id);}else if let Some(d)=self.picker.as_mut(){d.name=alloc::string::String::from(e.name());d.selected=Some(id);d.replace_name=true;d.overwrite=None;self.draw();}}
    fn picker_mkdir(&mut self){
        let Some(d)=self.picker.as_mut()else{return;};let name=d.name.trim();
        if name.is_empty()||name.contains('/')||name.to_ascii_lowercase().ends_with(d.mode.ext()){d.msg="Type a folder name in Filename, then New folder";self.draw();return;}
        let result=(||{let fs=self.hi5fs.as_mut().ok_or("No data disk")?;let mut disk=self.store.hi5disk().ok_or("No data disk")?;fs.mkdir(&mut disk,d.folder,name,crate::security::now().unwrap_or(0))})();
        match result{Ok(id)=>{d.name.clear();d.replace_name=true;serial::line("H5K: OFFICE_FOLDER_CREATED");self.picker_folder(id);},Err(e)=>{d.msg=e;self.draw();}}
    }
    fn picker_commit(&mut self){
        let Some(mut d)=self.picker.take()else{return;};
        if d.mode.guest(){self.copied_picker_commit(d);return;}
        let result=(||->Result<(),&'static str>{
            let name=d.name.trim();if name.is_empty()||name.contains('/')||name=="."||name==".."{return Err("Enter a filename, not a path");}
            let mut name=alloc::string::String::from(name);
            if !d.mode.accepts(&name){name.push_str(d.mode.ext());}
            if name.len()>64{return Err("Filename exceeds 64 ASCII characters");}
            let fs=self.hi5fs.as_mut().ok_or("No mounted data disk; file not saved")?;let mut disk=self.store.hi5disk().ok_or("No data disk; file not saved")?;
            let existing=fs.child(d.folder,&name);
            if d.mode.opening(){let id=existing.ok_or("File not found")?;let bytes=fs.read(&mut disk,id)?;
                if d.mode==OfficeFile::OpenWord{let word=crate::office::Word::decode(&bytes).ok_or("Invalid native document")?;self.word=word;self.word_loaded=true;self.word_native=Some(id);self.word_scroll=0;self.word_msg="Document opened";serial::line("H5K: HI5FS_WORD_OPEN");}
                else if d.mode==OfficeFile::OpenSlides{let pptx=name.to_ascii_lowercase().ends_with(".pptx");self.slides=if pptx{crate::office_pages::Pages::from_pptx(&bytes).ok_or("Unsupported or damaged PPTX - Hi5Slides exports only")?}else{crate::office_pages::Pages::decode(&bytes).ok_or("Invalid presentation")?};self.slides_native=if pptx{None}else{Some(id)};self.pages_msg=if pptx{"PPTX opened - Save As native presentation"}else{"Presentation opened"};serial::line(if pptx{"H5K: OFFICE_PPTX_LOADED"}else{"H5K: OFFICE_SLIDES_LOADED"});}
                else if d.mode==OfficeFile::OpenPdf{self.pdf=crate::office_pages::Pages::from_pdf(&bytes).ok_or("Unsupported PDF - only Hi5PDF generated files")?;self.pdf_native=Some(id);self.pages_msg="PDF opened";serial::line("H5K: OFFICE_PDF_LOADED");}
                else{let xlsx=name.to_ascii_lowercase().ends_with(".xlsx");let csv=name.to_ascii_lowercase().ends_with(".csv");let sheet=if xlsx{crate::sheet::Sheet::from_xlsx(&bytes)?}else if csv{crate::sheet::Sheet::from_csv(&bytes)?}else{crate::sheet::Sheet::decode(&bytes).ok_or("Invalid native workbook")?};self.sheet=sheet;self.sheet_native=if xlsx||csv{None}else{Some(id)};self.sheet_changed=false;self.sheet_cell=0;self.sheet_len=0;self.sheet_msg=if xlsx{"XLSX opened - Save As native workbook"}else if csv{"CSV opened as values - Save As native workbook"}else{"Workbook opened"};serial::line(if xlsx{"H5K: OFFICE_XLSX_OPENED"}else if csv{"H5K: OFFICE_CSV_OPENED"}else{"H5K: OFFICE_SHEET_LOADED"});if xlsx{let encoded=self.sheet.encode();serial::metric("H5K: OFFICE_XLSX_IMPORT_CRC=",crate::office::crc(&encoded[..encoded.len()-4])as u64);}}
                return Ok(());
            }
            if let Some(id)=existing{
                if fs.entry(id).is_some_and(|e|e.dir){return Err("That name belongs to a folder");}
                if d.overwrite!=Some(id){d.overwrite=Some(id);d.name=name;return Err("Confirm replacement");}
            }
            let data=match d.mode{OfficeFile::Word=>self.word.encode(),OfficeFile::Sheet=>self.sheet.encode(),OfficeFile::Docx=>self.word.docx().ok_or("DOCX export exceeds limit")?,OfficeFile::Xlsx=>self.sheet.xlsx().ok_or("XLSX export exceeds limit")?,OfficeFile::Csv=>self.sheet.csv()?,OfficeFile::Slides=>self.slides.encode(),OfficeFile::Pptx=>self.slides.pptx().ok_or("PPTX export exceeds limit")?,OfficeFile::SlidesPdf=>self.slides.pdf().ok_or("PDF export failed")?,OfficeFile::Pdf=>self.pdf.pdf().ok_or("PDF save failed")?,_=>return Err("Unsupported operation")};
            let now=crate::security::now().unwrap_or(0);let id=if let Some(id)=existing{fs.write(&mut disk,id,&data,now)?;id}else{fs.create(&mut disk,d.folder,&name,&data,now)?};
            match d.mode{OfficeFile::Word=>{self.word_native=Some(id);self.word_loaded=true;self.word.dirty=false;self.word_msg="Document saved to Hi5FS";serial::line("H5K: HI5FS_WORD_SAVED");},OfficeFile::Sheet=>{self.sheet_native=Some(id);self.sheet_changed=false;self.sheet_msg="Workbook saved to Hi5FS";serial::line("H5K: OFFICE_SHEET_SAVED");},OfficeFile::Docx=>{self.word_msg="DOCX exported to Hi5FS";serial::line("H5K: HI5FS_DOCX_SAVED");},OfficeFile::Xlsx=>{self.sheet_msg="XLSX exported to Hi5FS";serial::line("H5K: OFFICE_XLSX_SAVED");},OfficeFile::Csv=>{self.sheet_msg="CSV values exported to Hi5FS";serial::line("H5K: OFFICE_CSV_SAVED");},OfficeFile::Slides=>{self.slides_native=Some(id);self.slides.dirty=false;self.pages_msg="Presentation saved";serial::line("H5K: OFFICE_SLIDES_SAVED");},OfficeFile::Pptx=>{self.pages_msg="PowerPoint exported";serial::line("H5K: OFFICE_PPTX_SAVED");},OfficeFile::SlidesPdf=>{self.pages_msg="Presentation PDF exported";serial::line("H5K: OFFICE_SLIDES_PDF_SAVED");},OfficeFile::Pdf=>{self.pdf_native=Some(id);self.pdf.dirty=false;self.pages_msg="PDF saved";serial::line("H5K: OFFICE_PDF_SAVED");},_=>{}}
            serial::line("H5K: OFFICE_FILE_DIALOG_SAVED");Ok(())
        })();
        if let Err(e)=result{d.msg=e;if e!="Confirm replacement"{d.overwrite=None;}self.picker=Some(d);serial::line("H5K: OFFICE_FILE_DIALOG_PENDING");}
        else if !d.mode.opening()&&!d.mode.guest(){self.notify("Office file saved to selected folder");}
        self.draw();
    }
    fn picker_key(&mut self,key:u8){
        if key==1{self.picker_cancel();return;}if key==0x1c{self.picker_commit();return;}if key==0x3c&&self.picker.as_ref().is_some_and(|d|!d.mode.opening()&&!d.mode.guest()){self.picker_mkdir();return;}
        if key==0x0f{let id=self.picker.as_ref().and_then(|d|d.selected);if let Some(id)=id{self.picker_choose(id);}return;}
        let Some(d)=self.picker.as_mut()else{return;};
        if d.mode==OfficeFile::GuestFolder{return;}
        if self.ctrl&&key==0x1e{d.replace_name=true;d.overwrite=None;}
        else if !self.ctrl&&!self.alt{if key==0x0e{if d.replace_name{d.name.clear();d.replace_name=false;}else{d.name.pop();}d.overwrite=None;}
            else if let Some(b)=ascii(key,self.term.shift){if d.replace_name{d.name.clear();d.replace_name=false;}if d.name.len()<64{d.name.push(b as char);}d.overwrite=None;}}
        self.draw();
    }
    fn picker_extended(&mut self,key:u8){
        let rows=self.picker_rows().max(1);let Some(d)=self.picker.as_ref()else{return;};let ids=self.picker_entries(d);
        if key==0x4b{let parent=self.hi5fs.as_ref().and_then(|f|f.entry(d.folder)).map(|e|e.parent);if let Some(id)=parent{self.picker_folder(id);}return;}
        if key==0x4d{if let Some(id)=d.selected{self.picker_choose(id);}return;}
        if ids.is_empty(){return;}let cur=d.selected.and_then(|id|ids.iter().position(|v|*v==id));
        let n=match key{0x48=>cur.unwrap_or(0).saturating_sub(1),0x50=>cur.map_or(0,|i|(i+1).min(ids.len()-1)),0x49=>cur.unwrap_or(0).saturating_sub(rows),0x51=>(cur.unwrap_or(0)+rows).min(ids.len()-1),_=>return};
        if let Some(d)=self.picker.as_mut(){d.selected=Some(ids[n]);d.overwrite=None;if n<d.scroll{d.scroll=n;}else if n>=d.scroll+rows{d.scroll=n+1-rows;}}self.draw();
    }
    fn picker_click(&mut self,x:usize,y:usize){
        let r=self.picker_rect();if !r.hit(x,y){return;}let bx=r.x+14;let right=r.x+r.w-14;let bottom=r.y+r.h;
        if x>=right-75&&y<r.y+34{self.picker_cancel();return;}
        let Some(d)=self.picker.as_ref()else{return;};if self.hi5fs.is_none(){return;}
        if y>=bottom-34&&y<bottom-7{if x>=right-145{self.picker_commit();}else if x<bx+115&&!d.mode.opening()&&!d.mode.guest(){self.picker_mkdir();}return;}
        if y>=bottom-97&&y<bottom-68&&x>=bx+102{if let Some(d)=self.picker.as_mut(){d.replace_name=true;d.overwrite=None;}self.draw();return;}
        if y>=r.y+63&&y<r.y+90&&x>=bx{let i=(x-bx)/((r.w-36)/5);let folder=match i{0=>self.hi5fs.as_ref().and_then(|f|f.entry(d.folder)).map(|e|e.parent),1=>Some(crate::hi5fs::HOME),2=>Some(6),3=>Some(7),4=>Some(8),_=>None};if let Some(id)=folder{self.picker_folder(id);}return;}
        if y>=r.y+95&&y<r.y+95+self.picker_rows()*25&&x>=bx&&x<right{let ids=self.picker_entries(d);if let Some(&id)=ids.get(d.scroll+(y-r.y-95)/25){self.picker_choose(id);}}
    }
    fn word_open(&mut self,slot:usize){
        if self.word.dirty{self.word_msg="Save current changes before opening another slot";return;}
        self.word_native=None;let mut b=alloc::vec![0u8;20+crate::office::MAX*2];
        if let Some(n)=self.store.load_office(slot,false,&mut b){if let Some(w)=crate::office::Word::decode(&b[..n]){self.word_slot=slot;self.word_scroll=0;self.word=w;self.word_msg="Native document opened";serial::line("H5K: OFFICE_WORD_LOADED");serial::metric("H5K: OFFICE_WORD_CRC=",crate::office::crc(&b[..n-4])as u64);return;}self.word_msg="Invalid native document";return;}
        self.word_slot=slot;self.word_scroll=0;self.word=crate::office::Word::new();self.word_msg="New document";
    }
    fn word_save(&mut self){if self.word_native.is_some(){self.word_save_legacy();}else{self.picker_open(OfficeFile::Word);}}
    fn word_save_legacy(&mut self){let data=self.word.encode();if let Some(id)=self.word_native{let result=(||{let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;fs.write(&mut disk,id,&data,crate::security::now().unwrap_or(0))})();match result{Ok(())=>{self.word.dirty=false;self.word_msg="Saved to Hi5FS";self.notify("Hi5Word document saved to Hi5FS");serial::line("H5K: HI5FS_WORD_SAVED");},Err(e)=>self.word_msg=e}return;}if self.store.save_office(self.word_slot,false,&data){self.word.dirty=false;self.word_msg="Saved .h5doc";self.notify("Hi5Word document saved");serial::line("H5K: OFFICE_WORD_SAVED");serial::metric("H5K: OFFICE_WORD_CRC=",crate::office::crc(&data[..data.len()-4])as u64);}else{self.word_msg="Save failed - data disk required";}}
    fn word_export(&mut self){self.picker_open(OfficeFile::Docx);}
    fn word_export_legacy(&mut self){if let Some(data)=self.word.docx(){if let Some(id)=self.word_native{let result=(||{let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let e=fs.entry(id).copied().ok_or("Native file missing")?;let mut name=alloc::string::String::from(e.name().strip_suffix(".h5doc").unwrap_or(e.name()));name.push_str(".docx");let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;let now=crate::security::now().unwrap_or(0);if let Some(existing)=fs.child(e.parent,&name){let old=fs.read(&mut disk,existing)?;if !old.starts_with(b"PK\x03\x04"){return Err("Existing export name belongs to another file");}fs.write(&mut disk,existing,&data,now)?;}else{fs.create(&mut disk,e.parent,&name,&data,now)?;}Ok::<(),&'static str>(())})();match result{Ok(())=>{self.word_msg="DOCX exported to Hi5FS";serial::line("H5K: HI5FS_DOCX_SAVED");},Err(e)=>self.word_msg=e}return;}if self.store.save_office(self.word_slot,true,&data){self.word_msg="DOCX export saved in matching slot";self.notify("Word document exported to DOCX");serial::line("H5K: OFFICE_DOCX_SAVED");return;}}self.word_msg="DOCX export failed - size or disk limit";}
    fn word_import(&mut self){
        if self.word.dirty{self.word_msg="Save changes before importing";return;}
        let mut data=alloc::vec![0u8;crate::disk::DL_CAP];let Some(r)=self.store.load_download(&mut data)else{self.word_msg="No saved browser download";return;};
        let path=&r.url[..r.url_len];let file=path.split(|b|*b==b'?').next().unwrap_or(path);
        let w=if file.ends_with(b".h5doc"){crate::office::Word::decode(&data[..r.len])}else if file.ends_with(b".txt"){crate::office::Word::text_import(&data[..r.len])}else{None};
        if let Some(mut w)=w{w.dirty=true;self.word=w;self.word_scroll=0;self.word_msg="Imported - save to native slot";}else{self.word_msg="Import supports ASCII TXT and valid .h5doc only";}
    }
    fn word_key(&mut self,key:u8){
        use crate::office::{BOLD,ITALIC,UNDER,LARGE};
        if self.word_find{
            if key==1{self.word_find=false;self.word_msg="Find closed";}
            else if key==0x1c{self.word_find=false;self.word_msg=if self.word.find_next(&self.word_query[..self.word_query_len]){"Match selected - type or paste to replace"}else{"No matching text"};}
            else if key==0x0e{self.word_query_len=self.word_query_len.saturating_sub(1);}
            else if !self.ctrl{if let Some(b)=ascii(key,self.term.shift){if self.word_query_len<64{self.word_query[self.word_query_len]=b;self.word_query_len+=1;}}}
            self.word_follow();self.draw();return;
        }
        if self.ctrl&&key==0x21{self.word_find=true;self.word_query_len=0;self.word_msg="Find text: Enter to search";self.draw();return;}
        if key==0x3d{self.word_msg=if self.word.find_next(&self.word_query[..self.word_query_len]){"Match selected - type or paste to replace"}else{"No matching text"};self.word_follow();self.draw();return;}
        if self.ctrl{match key{0x1f if self.alt=>self.word_save_legacy(),0x12 if self.alt=>self.word_export_legacy(),0x1f if self.term.shift=>{self.picker_open(OfficeFile::Word);return;},0x18=>{self.picker_open(OfficeFile::OpenWord);return;},0x1f=>self.word_save(),0x12=>self.word_export(),0x17 if self.term.shift=>self.word_import(),0x30=>self.word.toggle_style(BOLD),0x16=>self.word.toggle_style(UNDER),0x26=>self.word.alignment(0),0x2e if self.term.shift=>self.word.alignment(1),0x13=>self.word.alignment(2),0x17=>self.word.toggle_style(ITALIC),0x14=>self.word.toggle_style(ITALIC),0x22=>self.word.toggle_style(LARGE),0x2c=>self.word.undo(),0x15=>self.word.redo(),0x31=>self.word.clear(),0x1e=>self.word.select_all(),0x2e=>{if let Some(v)=self.word.copy(){self.word_clip=v;serial::metric("H5K: DESKTOP2_WORD_COPY_BYTES=",self.word_clip.len()as u64);self.word_msg="Selection copied";}},0x2d=>{if let Some(v)=self.word.cut(){self.word_clip=v;serial::metric("H5K: DESKTOP2_WORD_COPY_BYTES=",self.word_clip.len()as u64);self.word_msg="Selection cut";}},0x2f=>{if self.word.paste(&self.word_clip){serial::metric("H5K: DESKTOP2_WORD_PASTE_BYTES=",self.word_clip.len()as u64);self.word_msg="Selection pasted";}},0x02..=0x05=>self.word_open((key-2)as usize),_=>{}}}
        else if key==0x0e{self.word.backspace();}else if key==0x1c{if !self.word.insert(10){self.word_msg="Document size limit";}}else if let Some(b)=ascii(key,self.term.shift){if !self.word.insert(b){self.word_msg="Document size limit";}}
        self.word_follow();self.draw();
    }
    fn word_extended(&mut self,key:u8){let extend=self.term.shift;let cur=self.word.cursor;let target=match key{0x4b=>Some(if !extend{self.word.selection().map_or(cur.saturating_sub(1),|v|v.0)}else{cur.saturating_sub(1)}),0x4d=>Some(if !extend{self.word.selection().map_or((cur+1).min(self.word.len()),|v|v.1)}else{(cur+1).min(self.word.len())}),0x47=>Some(0),0x4f=>Some(self.word.len()),0x53=>{self.word.delete();None},0x48|0x50=>{let rows=self.word_rows();let i=self.word_row_index(&rows);let col=cur-rows[i].0;let next=if key==0x48{i.saturating_sub(1)}else{(i+1).min(rows.len()-1)};Some((rows[next].0+col).min(rows[next].1))},0x49=>{self.word_scroll=self.word_scroll.saturating_sub(4);None},0x51=>{self.word_scroll=(self.word_scroll+4).min(self.word_rows().len()-1);None},_=>None};if let Some(pos)=target{self.word.move_to(pos,extend);}if !matches!(key,0x49|0x51){self.word_follow();}self.draw();}
    // Shared Office visual language: opaque fast surfaces, restrained gradients
    // and real local state rather than illustrative mockup data.
    fn zoom_index(a:App)->Option<usize>{match a{App::Word=>Some(0),App::Sheet=>Some(1),App::Slides=>Some(2),App::Pdf=>Some(3),_=>None}}
    fn zoom(&self,a:App)->usize{Self::zoom_index(a).map_or(100,|i|self.office_zoom[i])}
    // A command has one label, group and stable application-local dispatch ID.
    fn ribbon_tabs(a:App)->&'static [&'static str]{match a{
        App::Word=>&["File","Home","Edit","Format","Insert","View","Paragraph"],App::Sheet=>&["File","Home","Formulas","View"],
        App::Slides=>&["File","Home","Design","Present","View"],App::Pdf=>&["File","Home","View"],_=>&[]}}
    fn ribbon_commands(a:App,t:usize)->&'static [(&'static str,&'static str,u8)]{match (a,t){
        (App::Word,0)=>&[("New","Document",0),("Open","Document",3),("Save","Document",1),("Save As","Document",4),("DOCX","Export",2),("Office","Suite",6)],
        (App::Word,1)=>&[("Bold","Font",10),("Italic","Font",11),("Underline","Font",12),("18pt","Font",13),("Left","Paragraph",14),("Center","Paragraph",15),("Right","Paragraph",16),("Find","Editing",5)],
        (App::Word,2)=>&[("Cut","Clipboard",20),("Copy","Clipboard",21),("Paste","Clipboard",22),("Select all","Selection",23),("Undo","History",17),("Redo","History",18)],
        (App::Word,3)=>&[("Font","Typeface",42),("Size","Typeface",43),("Black","Colour",34),("Blue","Colour",35),("Red","Colour",36),("Green","Colour",37),("Highlight","Marker",38)],
        (App::Word,4)=>&[("Picture","From Photos",40),("Remove","Picture",41),("Date","Text",48),("Line","Text",49)],
        (App::Word,6)=>&[("Bullet","List prefix",44),("Number","List prefix",45),("Clear style","Formatting",46),("Indent","Paragraph",47),("Left","Alignment",14),("Center","Alignment",15),("Right","Alignment",16)],
        (App::Sheet,0)=>&[("New","Workbook",0),("Open","Workbook",3),("Save","Workbook",1),("Save As","Workbook",4),("XLSX","Export",2),("CSV","Export",5),("Office","Suite",6)],
        (App::Sheet,1)=>&[("Save","Workbook",1),("Apply","Editing",10),("Cancel","Editing",11),("Previous","Navigate",12),("Next","Navigate",13)],
        (App::Sheet,2)=>&[("AutoSum","Functions",20),("Average","Functions",21),("Count","Functions",22),("Minimum","Functions",23),("Maximum","Functions",24)],
        (App::Slides,0)=>&[("Open","File",3),("Save","File",2),("Save As","File",11),("PPTX","Export",5),("To PDF","Export",7)],
        (App::Slides,1)=>&[("Add","Slides",0),("Remove","Slides",1),("Copy","Slides",8),("Earlier","Arrange",9),("Later","Arrange",10)],
        (App::Slides,2)=>&[("Theme","Appearance",4)],
        (App::Slides,3)=>&[("Present","Slideshow",6)],
        (App::Pdf,0)=>&[("New","Document",6),("Open","Document",3),("Save","Document",2),("Save As","Document",4),("Office","Suite",5)],
        (App::Pdf,1)=>&[("Add","Pages",0),("Remove","Pages",1),("Copy","Pages",7),("Earlier","Arrange",8),("Later","Arrange",9)],
        _=>&[("Zoom out","Zoom",90),("100%","Zoom",91),("Zoom in","Zoom",92)]}}
    fn ribbon_current(&self,a:App)->usize{Self::zoom_index(a).map_or(0,|i|self.ribbon_tab[i])}
    fn ribbon_tab_rect(&self,a:App,i:usize)->Rect{let r=self.win;let w=(r.w.saturating_sub(44)/Self::ribbon_tabs(a).len().max(1)).min(98);Rect{x:r.x+22+i*w,y:r.y+83,w:w.saturating_sub(2),h:25}}
    fn ribbon_accent(a:App)->Color{match a{App::Word=>[42,97,174],App::Sheet=>[23,119,86],App::Slides=>[181,79,50],_=>[147,65,150]}}
    fn ribbon_icon(&self,label:&str,x:usize,y:usize,ink:Color,bg:Color){
        let c=&self.c;
        match label{
            "Add"|"New"|"Zoom in"=>{c.rect(x+7,y+1,3,16,ink);c.rect(x+1,y+7,16,3,ink);},
            "Remove"=>{c.rect(x+4,y+5,12,13,ink);c.rect(x+6,y+7,8,9,bg);c.rect(x+2,y+2,16,2,ink);c.rect(x+7,y,6,2,ink);},
            "Save"|"Save As"=>{c.rect(x+1,y+1,18,18,ink);c.rect(x+5,y+2,10,6,bg);c.rect(x+5,y+11,10,7,bg);if label=="Save As"{c.rect(x+13,y+2,2,5,ink);}},
            "Open"=>{c.rect(x+1,y+3,9,4,ink);c.rect(x+1,y+7,18,11,ink);c.rect(x+3,y+9,14,7,bg);},
            "Copy"=>{c.rect(x+1,y+1,12,12,ink);c.rect(x+3,y+3,8,8,bg);c.rect(x+7,y+7,12,12,ink);c.rect(x+9,y+9,8,8,bg);},
            "Paste"=>{c.rect(x+3,y+3,14,16,ink);c.rect(x+5,y+6,10,11,bg);c.rect(x+6,y,8,5,ink);},
            "Cut"=>{for i in 0..10{c.rect(x+4+i,y+1+i,2,2,ink);c.rect(x+14-i,y+1+i,2,2,ink);}c.round(x+1,y+11,8,8,4,ink);c.round(x+3,y+13,4,4,2,bg);c.round(x+11,y+11,8,8,4,ink);c.round(x+13,y+13,4,4,2,bg);},
            "Earlier"|"Later"|"Previous"|"Next"=>{let up=label=="Earlier"||label=="Previous";for i in 0..7{let yy=if up{y+2+i}else{y+16-i};c.rect(x+9-i,yy,2+i*2,1,ink);}c.rect(x+8,y+6,4,8,ink);},
            "Present"=>{c.rect(x,y+1,20,14,ink);c.rect(x+2,y+3,16,10,bg);c.rect(x+9,y+15,2,5,ink);c.rect(x+5,y+18,10,2,ink);},
            "Find"=>{c.round(x+1,y+1,13,13,6,ink);c.round(x+3,y+3,9,9,4,bg);for i in 0..6{c.rect(x+11+i,y+11+i,2,2,ink);}},
            "Theme"=>{c.round(x,y+2,20,15,7,ink);for(i,col)in [[255,135,118],[55,229,208],[112,169,245]].iter().enumerate(){c.round(x+3+i*5,y+6,4,4,2,*col);}},
            "Office"=>{for i in 0..4{c.rect(x+1+(i%2)*10,y+1+(i/2)*10,8,8,ink);}},
            "Left"|"Center"|"Right"=>{for i in 0..4{let w=if i%2==0{18}else{10};let xx=match label{"Center"=>x+(18-w)/2,"Right"=>x+18-w,_=>x};c.rect(xx,y+2+i*5,w,2,ink);}},
            "Undo"|"Redo"=>{let left=label=="Undo";c.rect(x+5,y+5,10,3,ink);c.rect(if left{x+14}else{x+3},y+7,3,8,ink);c.rect(x+5,y+14,10,3,ink);for i in 0..5{let xx=if left{x+i}else{x+18-i};c.rect(xx,y+6-i,2,2,ink);c.rect(xx,y+6+i,2,2,ink);}},
            "Picture"=>{c.rect(x,y+1,20,18,ink);c.rect(x+2,y+3,16,14,bg);c.round(x+12,y+4,4,4,2,[234,178,66]);for i in 0..8{c.rect(x+2+i,y+16-i,2,i+1,ink);}},
            "Black"|"Blue"|"Red"|"Green"=>{let color=match label{"Blue"=>[24,90,189],"Red"=>[181,45,53],"Green"=>[19,117,79],_=>[27,43,61]};c.round(x+2,y+2,16,16,3,color);},
            "Highlight"=>{c.rect(x+2,y+14,16,5,[255,218,45]);for j in 0..12{c.rect(x+3+j,y+14-j,4,3,ink);}},
            "Font"|"Size"|"Sans"|"Mono"|"12pt"=>{c.text_limit(x+1,y,if label=="Mono"{"M"}else if label=="12pt"||label=="Size"{"12"}else{"Aa"},ink,true,x+22);},
            "Zoom out"=>c.rect(x+1,y+8,17,3,ink),
            "Bold"|"Italic"|"Underline"|"18pt"=>{let glyph=match label{"Bold"=>"B","Italic"=>"I","Underline"=>"U",_=>"A+"};c.text_limit(x+2,y,glyph,ink,true,x+21);if label=="Underline"{c.rect(x+2,y+18,14,2,ink);}},
            "Apply"=>{for i in 0..5{c.rect(x+1+i,y+9+i,2,2,ink);}for i in 0..11{c.rect(x+6+i,y+13-i,2,2,ink);}},
            "Cancel"=>{for i in 0..16{c.rect(x+2+i,y+2+i,2,2,ink);c.rect(x+17-i,y+2+i,2,2,ink);}},
            "AutoSum"|"Average"|"Count"|"Minimum"|"Maximum"=>{c.text_limit(x+1,y,"fx",ink,true,x+22);},
            "Select all"=>{c.rect(x+1,y+1,18,18,ink);c.rect(x+3,y+3,14,14,bg);c.rect(x+6,y+6,8,8,ink);},
            "100%"=>{c.round(x+1,y+1,13,13,6,ink);c.round(x+3,y+3,9,9,4,bg);c.rect(x+12,y+12,7,3,ink);},
            _=>{c.rect(x+3,y+1,14,18,ink);c.rect(x+5,y+3,10,14,bg);c.rect(x+7,y+7,6,2,ink);c.rect(x+7,y+12,6,2,ink);}
        }
    }
    fn ribbon_draw(&self,a:App){
        let c=&self.c;let r=self.win;let accent=Self::ribbon_accent(a);let current=self.ribbon_current(a);
        let paper:Color=[248,250,252];let ink:Color=[35,53,67];let edge:Color=[203,215,224];
        c.round(r.x+14,r.y+81,r.w.saturating_sub(28),94,7,paper);
        for(i,label)in Self::ribbon_tabs(a).iter().enumerate(){let b=self.ribbon_tab_rect(a,i);let active=i==current;
            if active{c.rect(b.x,b.y,b.w,b.h,[230,238,244]);c.rect(b.x,b.y+b.h-3,b.w,3,accent);}
            c.text_limit(b.x+6,b.y+3,label,if active{accent}else{ink},false,b.x+b.w-2);
        }
        let cmds=Self::ribbon_commands(a,current);
        for(i,(label,group,id))in cmds.iter().enumerate(){
            let b=ribbon_command_rect(r,cmds.len(),i);
            let active=a==App::Word&&match *id{10..=13=>self.word.style&(1<<(*id-10))!=0,14..=16=>self.word.align==*id-14,30=>self.word.style&crate::office::MONO==0,31=>self.word.style&crate::office::MONO!=0,32=>self.word.style&crate::office::LARGE==0,33=>self.word.style&crate::office::LARGE!=0,34..=37=>self.word.style>>6==*id-34,38=>self.word.style&crate::office::HIGHLIGHT!=0,_=>false};
            let hovered=self.app==Some(a)&&!self.minimized&&self.ribbon_hover==Some((a,i));let bg=if active{[220,235,250]}else if hovered{[232,241,247]}else{paper};let fg=if active{accent}else{ink};
            c.round(b.x,b.y,b.w,43,4,bg);
            if active{c.rect(b.x,b.y,b.w,2,accent);}
            self.ribbon_icon(label,b.x+b.w.saturating_sub(20)/2,b.y+2,fg,bg);
            let shown=if a==App::Word&&*id==42{if self.word.style&crate::office::MONO!=0{"Mono v"}else{"Sans v"}}else if a==App::Word&&*id==43{if self.word.style&crate::office::LARGE!=0{"18pt v"}else{"12pt v"}}else{*label};
            let short=if b.w<75{match shown{"Highlight"=>"Mark","Underline"=>"Under","Previous"=>"Prev","Select all"=>"Select","Zoom out"=>"Out","Zoom in"=>"In","Minimum"=>"Min","Maximum"=>"Max",_=>shown}}else{shown};
            let tw=Canvas::measure_text(short.as_bytes(),false);
            c.text_limit(b.x+b.w.saturating_sub(tw)/2,b.y+22,short,fg,false,b.x+b.w);
            if i==0||cmds[i-1].1!=*group{
                let n=cmds[i..].iter().take_while(|v|v.1==*group).count();
                let end=ribbon_command_rect(r,cmds.len(),i+n-1);let gw=end.x+end.w-b.x;
                let tw=Canvas::measure_text(group.as_bytes(),false);
                c.text_limit(b.x+gw.saturating_sub(tw)/2,b.y+44,group,[96,111,124],false,end.x+end.w);
                if i>0{c.rect(b.x-2,b.y+3,1,55,edge);}
            }
        }
    }
    fn office_menu_rect(&self,id:u8)->Rect{let cmds=Self::ribbon_commands(App::Word,3);let i=if id==42{0}else{1};let b=ribbon_command_rect(self.win,cmds.len(),i);Rect{x:b.x,y:b.y+45,w:190.min(self.win.x+self.win.w-b.x-8),h:68}}
    fn office_menu_draw(&self,id:u8){let r=self.office_menu_rect(id);let c=&self.c;c.round(r.x,r.y,r.w,r.h,6,[248,250,252]);c.rect(r.x,r.y,r.w,2,[42,97,174]);let labels=if id==42{["DejaVu Sans","DejaVu Sans Mono"]}else{["12 pt","18 pt"]};for(i,label)in labels.iter().enumerate(){let a=Rect{x:r.x+3,y:r.y+4+i*30,w:r.w-6,h:28};let selected=if id==42{usize::from(self.word.style&crate::office::MONO!=0)==i}else{usize::from(self.word.style&crate::office::LARGE!=0)==i};self.button(a,label,if selected{[220,235,250]}else{[248,250,252]},[35,53,67]);}}
    fn ribbon_click(&mut self,a:App,x:usize,y:usize)->bool{
        for i in 0..Self::ribbon_tabs(a).len(){if self.ribbon_tab_rect(a,i).hit(x,y){
            if let Some(j)=Self::zoom_index(a){self.ribbon_tab[j]=i;}self.ribbon_hover=None;self.office_menu=None;
            serial::metric("H5K: OFFICE_RIBBON_TAB=",i as u64);self.draw();return true;
        }}
        let cmds=Self::ribbon_commands(a,self.ribbon_current(a));
        for(i,(_,_,id))in cmds.iter().enumerate(){let b=ribbon_command_rect(self.win,cmds.len(),i);
            if b.hit(x,y){serial::metric("H5K: OFFICE_RIBBON_COMMAND=",*id as u64);self.ribbon_action(a,*id);return true;}
        }
        false
    }
    fn ribbon_action(&mut self,a:App,id:u8){
        if id>=90{self.zoom_change(a,match id{90=>-1,92=>1,_=>0});return;}
        match a{
            App::Word=>{
                match id{
                    0=>self.word.clear(),1=>self.word_save(),2=>self.word_export(),3=>self.picker_open(OfficeFile::OpenWord),4=>self.picker_open(OfficeFile::Word),
                    5=>{self.word_find=true;self.word_query_len=0;self.word_msg="Find text: Enter to search";},6=>{self.select(App::Office);return;},
                    10..=13=>self.word.toggle_style(1<<(id-10)),14..=16=>self.word.alignment(id-14),17=>self.word.undo(),18=>self.word.redo(),
                    20=>{if let Some(v)=self.word.cut(){self.word_clip=v;serial::metric("H5K: DESKTOP2_WORD_COPY_BYTES=",self.word_clip.len()as u64);self.word_msg="Selection cut";}},
                    21=>{if let Some(v)=self.word.copy(){self.word_clip=v;serial::metric("H5K: DESKTOP2_WORD_COPY_BYTES=",self.word_clip.len()as u64);self.word_msg="Selection copied";}},
                    22=>{if self.word.paste(&self.word_clip){serial::metric("H5K: DESKTOP2_WORD_PASTE_BYTES=",self.word_clip.len()as u64);self.word_msg="Selection pasted";}},
                    23=>self.word.select_all(),30|31=>self.word.set_style(crate::office::MONO,if id==31{crate::office::MONO}else{0}),
                    32|33=>self.word.set_style(crate::office::LARGE,if id==33{crate::office::LARGE}else{0}),
                    34..=37=>self.word.set_style(crate::office::COLOR_MASK,(id-34)<<6),38=>self.word.toggle_style(crate::office::HIGHLIGHT),
                    40=>{if let Some(p)=&self.native[0].image{let w=p.w.min(160).min((90*p.w/p.h).max(1));let h=(w*p.h/p.w).max(1).min(90);let b=p.map(w,h,|x,y|(x*p.w/w,y*p.h/h)).bmp();if self.word.set_image(b){self.word_msg="Picture embedded from Hi5Photos";serial::line("H5K: OFFICE_WORD_IMAGE_INSERTED");}}else{self.word_msg="Open an image in Hi5Photos first";}},
                    41=>{self.word.set_image(alloc::vec::Vec::new());self.word_msg="Picture removed";},42|43=>{self.office_menu=Some(id);self.ribbon_hover=None;},44=>{self.word.prefix_paragraph(b"- ");},45=>{self.word.prefix_paragraph(b"1. ");},46=>self.word.set_style(255,0),47=>{self.word.prefix_paragraph(b"    ");},48=>{if let Some(t)=crate::security::now(){let date=date_text(t);self.word.insert_text(&date);}else{self.word_msg="System date unavailable";}},49=>{self.word.insert_text(b"\n");},_=>{}
                }self.word_follow();self.draw();
            },
            App::Sheet=>{
                match id{
                    3=>{self.picker_open(OfficeFile::OpenSheet);return;},4=>{self.picker_open(OfficeFile::Sheet);return;},5=>{self.picker_open(OfficeFile::Csv);return;},
                    6=>{self.select(App::Office);return;},
                    0|1|2|10=>{let ctrl=self.ctrl;let shift=self.term.shift;self.ctrl=id!=10;self.term.shift=false;
                        self.sheet_key(match id{0=>0x31,1=>0x1f,2=>0x12,_=>0x1c});self.ctrl=ctrl;self.term.shift=shift;return;},
                    11=>{self.sheet_len=0;self.sheet_msg="Pending edit cancelled";},
                    12|13=>{if self.sheet_len>0{self.sheet_msg="Apply pending edit first";}else{self.sheet_cell=if id==12{(self.sheet_cell+crate::sheet::CELLS-1)%crate::sheet::CELLS}else{(self.sheet_cell+1)%crate::sheet::CELLS};}},
                    20..=24=>{
                        if self.sheet_len>0{self.sheet_msg="Apply pending edit first";}else{
                            let(row,col)=crate::sheet::coords(self.sheet_cell);
                            let range=if row>0{Some((crate::sheet::at(0,col),crate::sheet::at(row-1,col)))}else if col>0{Some((crate::sheet::at(0,0),crate::sheet::at(0,col-1)))}else{None};
                            if let Some((first,last))=range{
                                let func=["SUM","AVERAGE","COUNT","MIN","MAX"][(id-20)as usize];
                                let expr=alloc::format!("={}({}:{})",func,crate::sheet::Sheet::cell_name(first),crate::sheet::Sheet::cell_name(last));
                                if expr.len()<=self.sheet_edit.len(){self.sheet_edit[..expr.len()].copy_from_slice(expr.as_bytes());self.sheet_len=expr.len();self.sheet_msg="Review formula, then Apply or Enter";}
                            }else{self.sheet_msg="Select a cell below or beside your values";}
                        }
                    },_=>{}
                }self.draw();
            },
            App::Slides=>self.pages_action(id as usize,false),App::Pdf=>self.pages_action(id as usize,true),_=>{}
        }
    }
    fn zoom_draw(&self,a:App){let z=self.zoom(a);let r=self.win;let x=r.x+r.w.saturating_sub(174);let y=r.y+r.h-27;self.button(Rect{x,y,w:39,h:24},"-",HI5_SURFACE,WHITE);self.button(Rect{x:x+42,y,w:74,h:24},&alloc::format!("{}%",z),HI5_SURFACE,WHITE);self.button(Rect{x:x+119,y,w:39,h:24},"+",HI5_SURFACE,WHITE);}
    fn zoom_change(&mut self,a:App,change:i8){if let Some(i)=Self::zoom_index(a){let z=self.office_zoom[i];self.office_zoom[i]=if change==0{100}else if change<0{z.saturating_sub(25).max(50)}else{(z+25).min(200)};if a==App::Word{self.word_follow();}serial::metric("H5K: OFFICE_ZOOM=",self.office_zoom[i]as u64);self.draw();}}
    fn zoom_click(&mut self,a:App,x:usize,y:usize)->bool{let r=self.win;let left=r.x+r.w.saturating_sub(174);let top=r.y+r.h-27;if y>=top&&y<top+24&&x>=left&&x<left+158{self.zoom_change(a,if x<left+42{-1}else if x>=left+119{1}else{0});true}else{false}}
    fn office_background(&self){let r=self.win;self.c.rect(r.x+8,r.y+45,r.w-16,r.h.saturating_sub(53),HI5_NAVY);}
    fn office_card(&self,i:usize)->Rect{
        let r=self.win;let cols=if r.w>=1000{4}else{2};let side=if r.w>=1000{152}else{0};let x=r.x+22+side;let w=(r.w-44-side-(cols-1)*10)/cols;let h=if r.h>=500{105}else{r.h.saturating_sub(135).div_ceil(2).clamp(52,76)};
        Rect{x:x+(i%cols)*(w+10),y:r.y+110+(i/cols)*(h+8),w,h}
    }
    fn office_draw(&self){
        self.office_background();let c=&self.c;let r=self.win;let right=r.x+r.w-22;let wide=r.w>=1000;let x=r.x+22+if wide{152}else{0};let y=r.y+58;
        if wide{c.round(r.x+16,y-4,140,r.h.saturating_sub(76),9,HI5_SURFACE);self.button(Rect{x:r.x+22,y,w:128,h:30},"Home",HI5_MINT,HI5_NAVY);self.button(Rect{x:r.x+22,y:y+40,w:128,h:30},"Local files",HI5_SURFACE,HI5_PALE);c.text_limit(r.x+28,y+84,"Hi5Office",HI5_PALE,false,r.x+151);}
        c.text_limit(x,y,"Create. Analyse. Present.",HI5_MINT,true,right);
        c.text_limit(x,y+27,"Your local productivity workspace",HI5_PALE,false,right);
        for (i,(name,detail,color)) in [("Hi5Word","Documents",[24,90,149]),("Hi5Sheet","Workbooks",[13,106,93]),("Hi5Slides","Presentations",[153,77,39]),("Hi5PDF","PDF documents",[151,62,69])].iter().enumerate(){
            let t=self.office_card(i);c.round(t.x,t.y,t.w,t.h,10,*color);c.text_limit(t.x+10,t.y+10,name,WHITE,true,t.x+t.w-7);if t.h>=66{c.text_limit(t.x+10,t.y+38,detail,HI5_PALE,false,t.x+t.w-7);}if t.h>=100{c.text_limit(t.x+10,t.y+71,"Open workspace",HI5_MINT,false,t.x+t.w-7);}
        }
        let bottom=self.office_card(3).y+self.office_card(3).h+12;
        if bottom+64<r.y+r.h-12{
            c.round(x,bottom,right-x,58,8,HI5_SURFACE);
            c.text_limit(x+10,bottom+4,"Current local workspace",HI5_MINT,false,right-8);
            let text=alloc::format!("Word: {} words | Sheet: {}",self.word.word_count(),if self.sheet_changed||self.sheet_len>0{"unsaved edits"}else{"no unsaved edits"});
            c.text_limit(x+10,bottom+29,&text,WHITE,false,right-8);
        }
        if bottom+110<r.y+r.h-12{self.button(Rect{x,y:bottom+67,w:(right-x).min(180),h:30},"Browse local files",HI5_SURFACE,HI5_PALE);}
    }
    fn office_click(&mut self,x:usize,y:usize){
        for i in 0..4{if self.office_card(i).hit(x,y){match i{0=>self.select(App::Word),1=>self.select(App::Sheet),2=>self.select(App::Slides),_=>self.select(App::Pdf)}return;}}
        let r=self.win;let bx=r.x+22+if r.w>=1000{152}else{0};let bottom=self.office_card(3).y+self.office_card(3).h+12;
        if (r.w>=1000&&(Rect{x:r.x+22,y:r.y+98,w:128,h:30}).hit(x,y))||(bottom+110<r.y+r.h-12&&(Rect{x:bx,y:bottom+67,w:(r.x+r.w-22-bx).min(180),h:30}).hit(x,y)){self.select(App::Files);}
    }
    fn pages_model(&self,pdf:bool)->&crate::office_pages::Pages{if pdf{&self.pdf}else{&self.slides}}
    fn pages_model_mut(&mut self,pdf:bool)->&mut crate::office_pages::Pages{if pdf{&mut self.pdf}else{&mut self.slides}}
    fn pages_top(&self,_pdf:bool)->usize{184}
    fn pages_count(&self,pdf:bool)->usize{self.win.h.saturating_sub(self.pages_top(pdf)+52).checked_div(46).unwrap_or(0)}
    fn pages_area(&self,pdf:bool)->Rect{let r=self.win;let presenting=!pdf&&self.slides_present&&self.app==Some(App::Slides);let side=if presenting{0}else{108};let top=if presenting{54}else{self.pages_top(pdf)};let avail_w=r.w.saturating_sub(44+side);let avail_h=r.h.saturating_sub(top+51);let w=avail_w.min(avail_h.saturating_mul(if pdf{792}else{16})/if pdf{612}else{9});let h=w.saturating_mul(if pdf{612}else{9})/if pdf{792}else{16};Rect{x:r.x+22+side+(avail_w-w)/2,y:r.y+top+(avail_h-h)/2,w,h}}
    fn pages_draw(&self,pdf:bool){
        self.office_background();let c=&self.c;let r=self.win;let right=r.x+r.w-22;let x=r.x+22;let y=r.y+58;let pages=self.pages_model(pdf);let p=&pages.pages[pages.current];let present=!pdf&&self.slides_present&&self.app==Some(App::Slides);
        if !present{
            let id=if pdf{self.pdf_native}else{self.slides_native};
            let name=id.and_then(|id|self.hi5fs.as_ref().and_then(|f|f.entry(id))).map_or(if pdf{"Untitled PDF"}else{"Untitled presentation"},|e|e.name());
            c.text_limit(x,y,name,WHITE,true,right-110);if pages.dirty{c.text_limit(right-105,y,"Unsaved",HI5_CORAL,false,right);}
            self.ribbon_draw(if pdf{App::Pdf}else{App::Slides});
            let count=self.pages_count(pdf);let start=(pages.current/count.max(1))*count.max(1);
            for(i,p)in pages.pages.iter().enumerate().skip(start).take(count){let yy=r.y+self.pages_top(pdf)+(i-start)*46;c.round(x,yy,96,40,6,if i==pages.current{[24,104,108]}else{HI5_SURFACE});c.text_limit(x+5,yy+2,&alloc::format!("{}",i+1),HI5_MINT,false,x+30);c.text_limit(x+27,yy+2,&p.title,WHITE,false,x+93);}
        }
        let a=self.pages_area(pdf);let bg=if pdf{WHITE}else{[[255,255,255],HI5_NAVY,[228,244,240]][p.theme as usize]};let fg=if !pdf&&p.theme==1{WHITE}else{HI5_NAVY};c.rect(a.x,a.y,a.w,a.h,bg);
        let title=if pdf{self.pdf_title}else{self.slides_title};let z=if present{100}else{self.zoom(if pdf{App::Pdf}else{App::Slides})};let inset=12;let title_y=a.y+8;let body_y=a.y+8+37*z/100;
        if a.h>=45{if !present&&title{c.rect(a.x+3,title_y-2,3,24.min(a.h.saturating_sub(6)),HI5_MINT);}c.office_text_zoom(a.x+inset,title_y,&p.title,crate::office::LARGE,fg,a.x+a.w-5,a.y+a.h,z);}
        if a.h>=70&&body_y<a.y+a.h{if !present&&!title{c.rect(a.x+3,body_y,3,23.min(a.y+a.h-body_y),HI5_MINT);}let chars=(a.w.saturating_sub(26)/(10*z/100).max(1)).max(1);for(i,line)in crate::office_pages::wrap(&p.body,chars).iter().enumerate(){let yy=body_y+i*(24*z/100);if yy+23*z/100>a.y+a.h{break;}c.office_text_zoom(a.x+inset,yy,line,0,fg,a.x+a.w-6,a.y+a.h,z);}}
        let status=alloc::format!("{} {} / {} | {}",if pdf{"Page"}else{"Slide"},pages.current+1,pages.pages.len(),if present{"Left/Right: navigate | Esc: exit"}else{self.pages_msg});c.text_limit(x,r.y+r.h-43,&status,HI5_PALE,false,right);
        if !present{c.text_limit(x,r.y+r.h-22,if pdf{"Tab: title/body | Ctrl+N: add"}else{"Tab: title/body | To PDF: export"},HI5_PALE,false,right.saturating_sub(164));self.zoom_draw(if pdf{App::Pdf}else{App::Slides});}
    }
    fn pages_action(&mut self,i:usize,pdf:bool){
        match i{
            0=>{self.pages_msg=if self.pages_model_mut(pdf).add(){"Page added"}else{"Maximum 12 pages"};},
            1=>{self.pages_msg=if self.pages_model_mut(pdf).remove(){"Page removed"}else{"Keep at least one page"};},
            2=>{self.pages_save(pdf,false);return;},
            3=>{self.picker_open(if pdf{OfficeFile::OpenPdf}else{OfficeFile::OpenSlides});return;},
            4=>{if !pdf{self.slides.theme();self.pages_msg="Theme changed";}else{self.pages_save(true,true);return;}},
            5=>{if pdf{self.select(App::Office);}else{self.picker_open(OfficeFile::Pptx);}return;},
            6=>{if pdf{if self.pdf.dirty{self.pages_msg="Save PDF first";}else{self.pdf=crate::office_pages::Pages::new();self.pdf_native=None;}}else{self.slides_present=true;self.pages_msg="Presentation preview";}},
            7 if !pdf=>{self.picker_open(OfficeFile::SlidesPdf);return;},
            7 if pdf=>{self.pages_msg=if self.pdf.duplicate(){serial::line("H5K: OFFICE_PAGE_DUPLICATED");"Page duplicated"}else{"Maximum 12 pages"};},
            8 if pdf=>{self.pages_msg=if self.pdf.move_page(false){serial::line("H5K: OFFICE_PAGE_REORDERED");"Page moved earlier"}else{"Already first page"};},
            9 if pdf=>{self.pages_msg=if self.pdf.move_page(true){serial::line("H5K: OFFICE_PAGE_REORDERED");"Page moved later"}else{"Already last page"};},
            8=>{self.pages_msg=if self.slides.duplicate(){serial::line("H5K: OFFICE_PAGE_DUPLICATED");"Slide duplicated"}else{"Maximum 12 slides"};},
            9=>{self.pages_msg=if self.slides.move_page(false){serial::line("H5K: OFFICE_PAGE_REORDERED");"Slide moved earlier"}else{"Already first slide"};},
            10=>{self.pages_msg=if self.slides.move_page(true){serial::line("H5K: OFFICE_PAGE_REORDERED");"Slide moved later"}else{"Already last slide"};},
            11=>{self.pages_save(false,true);return;},
            _=>{}
        }self.draw();
    }
    fn pages_save(&mut self,pdf:bool,copy:bool){
        let id=if pdf{self.pdf_native}else{self.slides_native};
        if !copy{if let Some(id)=id{
            let result=(||{let data=if pdf{self.pdf.pdf().ok_or("PDF save failed")?}else{self.slides.encode()};let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;fs.write(&mut disk,id,&data,crate::security::now().unwrap_or(0))})();
            match result{Ok(())=>{self.pages_model_mut(pdf).dirty=false;self.pages_msg="Saved";serial::line(if pdf{"H5K: OFFICE_PDF_SAVED"}else{"H5K: OFFICE_SLIDES_SAVED"});},Err(e)=>self.pages_msg=e}self.draw();return;
        }}
        self.picker_open(if pdf{OfficeFile::Pdf}else{OfficeFile::Slides});
    }
    fn pages_click(&mut self,x:usize,y:usize,pdf:bool){if (pdf||!self.slides_present)&&self.zoom_click(if pdf{App::Pdf}else{App::Slides},x,y){return;}let r=self.win;let bx=r.x+22;if !pdf&&self.slides_present{self.slides.step(true);self.draw();return;}
        if self.ribbon_click(if pdf{App::Pdf}else{App::Slides},x,y){return;}
        let count=self.pages_count(pdf);let a=self.pages_model(pdf);let start=(a.current/count.max(1))*count.max(1);let top=r.y+self.pages_top(pdf);
        if x>=bx&&x<bx+96&&y>=top{let i=start+(y-top)/46;if i<a.pages.len()&&i<start+count{self.pages_model_mut(pdf).current=i;self.draw();}return;}
        let area=self.pages_area(pdf);if area.hit(x,y){let z=self.zoom(if pdf{App::Pdf}else{App::Slides});let title=y<area.y+8+37*z/100;if pdf{self.pdf_title=title;}else{self.slides_title=title;}self.draw();}
    }
    fn pages_key(&mut self,key:u8,pdf:bool){
        if !pdf&&self.slides_present{match key{1=>self.slides_present=false,0x39|0x1c=>self.slides.step(true),_=>{}}self.draw();return;}
        if self.ctrl{match key{0x31 if self.term.shift=>{if self.pages_model(pdf).dirty{self.pages_msg="Save current work first";}else{*self.pages_model_mut(pdf)=crate::office_pages::Pages::new();if pdf{self.pdf_native=None;self.pdf_title=true;}else{self.slides_native=None;self.slides_title=true;}}self.draw();},0x31=>self.pages_action(0,pdf),0x1f=>self.pages_save(pdf,self.term.shift),0x18=>self.pages_action(3,pdf),0x12 if !pdf=>self.picker_open(if self.term.shift{OfficeFile::SlidesPdf}else{OfficeFile::Pptx}),0x20=>self.pages_action(if pdf{7}else{8},pdf),_=>{}}return;}
        if key==0x3f&&!pdf{self.slides_present=true;self.draw();return;}
        if key==0x0f{if pdf{self.pdf_title=!self.pdf_title;}else{self.slides_title=!self.slides_title;}self.draw();return;}
        let title=if pdf{self.pdf_title}else{self.slides_title};if key==0x0e{self.pages_model_mut(pdf).edit(title,None);}else if key==0x1c{self.pages_model_mut(pdf).edit(title,Some(10));}else if let Some(b)=ascii(key,self.term.shift){self.pages_model_mut(pdf).edit(title,Some(b));}self.draw();
    }
    fn sheet_grid(&self)->(Rect,usize,usize,usize,usize){
        let r=self.win;let side=if r.w>=1050{246}else{0};let w=r.w.saturating_sub(84+side);let h=r.h.saturating_sub(282);let z=self.zoom(App::Sheet);let rh=(27*z/100).max(16);
        let cols=(w/(88*z/100).max(30)).clamp(1,crate::sheet::COLS);let rows=(h/rh).clamp(1,crate::sheet::ROWS);
        let(row,col)=crate::sheet::coords(self.sheet_cell);
        let row0=(row/rows)*rows;let col0=(col/cols)*cols;
        (Rect{x:r.x+58,y:r.y+226,w:w/cols*cols,h:rows*rh},rows,cols,row0,col0)
    }
    fn sheet_draw(&self){
        self.office_background();let c=&self.c;let r=self.win;let x=r.x+22;let y=r.y+58;let right=r.x+r.w-22;
        let name=self.sheet_native.and_then(|id|self.hi5fs.as_ref().and_then(|fs|fs.entry(id))).map_or("Untitled workbook",|e|e.name());
        let title=if r.w>=1050{self.sheet_native.and_then(|id|self.hi5fs.as_ref().map(|fs|fs.path(id))).unwrap_or_else(||alloc::string::String::from(name))}else{alloc::string::String::from(name)};
        c.text_limit(x,y,&title,WHITE,true,right.saturating_sub(105));if self.sheet_changed||self.sheet_len>0{c.text_limit(right.saturating_sub(100),y,"Unsaved",HI5_CORAL,false,right);}
        self.ribbon_draw(App::Sheet);
        let(g,rows,cols,row0,col0)=self.sheet_grid();let cw=g.w/cols;let rh=g.h/rows;let z=self.zoom(App::Sheet);
        let cell=crate::sheet::Sheet::cell_name(self.sheet_cell).to_ascii_uppercase();c.text_limit(x,y+122,&cell,HI5_MINT,false,x+45);c.round(x+48,y+119,right-x-48,28,6,HI5_SURFACE);
        let expr=if self.sheet_len==0{self.sheet.expression(self.sheet_cell)}else{alloc::string::String::from(core::str::from_utf8(&self.sheet_edit[..self.sheet_len]).unwrap_or(""))};
        c.text_limit(x+55,y+122,&expr,WHITE,false,right-4);
        let grid_line=[202,222,226];let grid_ink=[25,48,60];let soft=[237,248,249];
        for col in 0..cols{if col0+col>=crate::sheet::COLS{break;}let xx=g.x+col*cw;let b=[b'A'+(col0+col)as u8];c.rect(xx,g.y-19,cw-1,19,HI5_SURFACE);c.text_limit(xx+5,g.y-19,core::str::from_utf8(&b).unwrap_or(""),HI5_PALE,false,xx+cw-2);}
        for row in 0..rows{if row0+row>=crate::sheet::ROWS{break;}let yy=g.y+row*rh;let label=alloc::format!("{}",row0+row+1);c.text_limit(x,yy+2,&label,HI5_PALE,false,g.x-3);
            for col in 0..cols{if col0+col>=crate::sheet::COLS{break;}let i=crate::sheet::at(row0+row,col0+col);let xx=g.x+col*cw;let selected=i==self.sheet_cell;
                c.rect(xx,yy,cw,rh,if selected{[16,140,130]}else{grid_line});c.rect(xx+1,yy+1,cw.saturating_sub(2),rh.saturating_sub(2),if selected{[194,241,232]}else if row%2==0{WHITE}else{soft});
                c.office_text_zoom(xx+4,yy+1,&self.sheet.display(i),0,grid_ink,xx+cw.saturating_sub(3),yy+rh-1,z);
            }}
        if r.w>=1050{let ix=g.x+g.w+12;let iw=right.saturating_sub(ix);c.round(ix,g.y-19,iw,g.h+19,8,HI5_SURFACE);c.text_limit(ix+10,g.y-12,"Insights",HI5_MINT,true,right-7);
            let col=crate::sheet::coords(self.sheet_cell).1;let values:alloc::vec::Vec<i128>=(0..crate::sheet::ROWS).filter_map(|r|self.sheet.value(crate::sheet::at(r,col))).collect();
            let count=values.len();let sum: i128=values.iter().map(|v|*v as i128).sum();let stats=alloc::format!("Count: {}",count);c.text_limit(ix+10,g.y+22,&stats,HI5_PALE,false,right-7);let total=alloc::format!("Sum: {}",crate::sheet::format_decimal(sum));c.text_limit(ix+10,g.y+49,&total,WHITE,false,right-7);
            if g.h>=140{let max=values.iter().map(|v|v.unsigned_abs()).max().unwrap_or(1).max(1);for(i,v)in values.iter().take(((g.h-98)/19).min(10)).enumerate(){let ww=((v.unsigned_abs()as u128*iw.saturating_sub(20)as u128)/max as u128)as usize;c.round(ix+10,g.y+82+i*19,ww,11,3,if *v<0{HI5_CORAL}else{HI5_MINT});}}
        }
        let sy=r.y+r.h-47;self.button(Rect{x,y:sy,w:90,h:24},"Sheet 1",HI5_MINT,HI5_NAVY);c.text_limit(x+100,sy+2,self.sheet_msg,HI5_PALE,false,right);c.text_limit(x,sy+24,"Arrows / Tab: navigate | Enter: apply",HI5_PALE,false,right.saturating_sub(164));self.zoom_draw(App::Sheet);
    }
    fn sheet_click(&mut self,x:usize,y:usize){
        if self.zoom_click(App::Sheet,x,y){return;}
        if self.ribbon_click(App::Sheet,x,y){return;}
        let(g,rows,cols,row0,col0)=self.sheet_grid();if g.hit(x,y){let row=(y-g.y)/(g.h/rows).max(1);let col=(x-g.x)/(g.w/cols).max(1);if row<rows&&col<cols&&row0+row<crate::sheet::ROWS&&col0+col<crate::sheet::COLS{if self.sheet_len>0{self.sheet_msg="Apply pending edit first";}else{self.sheet_cell=crate::sheet::at(row0+row,col0+col);}self.draw();}}
    }
    fn word_panels(&self)->(Rect,Rect){
        let p=self.word_paper();let x=self.win.x+22;let right=self.win.x+self.win.w-14;let rx=p.x+p.w+13;
        (Rect{x,y:p.y,w:p.x.saturating_sub(x+9),h:p.h},Rect{x:rx,y:p.y,w:right.saturating_sub(rx),h:p.h})
    }
    fn word_property(&self,i:usize)->Rect{
        let (_,p)=self.word_panels();
        if i<4{let w=p.w.saturating_sub(25)/4;Rect{x:p.x+8+i*(w+3),y:p.y+61,w,h:28}}
        else if i<7{let w=p.w.saturating_sub(24)/3;Rect{x:p.x+8+(i-4)*(w+4),y:p.y+122,w,h:28}}
        else{Rect{x:p.x+8,y:p.y+165,w:p.w.saturating_sub(16),h:28}}
    }
    fn word_paper(&self)->Rect{let r=self.win;let wide=r.w>=1000;let w=(r.w.saturating_sub(if wide{410}else{64})).min(820);Rect{x:r.x+if wide{(r.w-w-62)/2}else{(r.w-w)/2},y:r.y+184,w,h:r.h.saturating_sub(217)}}
    fn word_text_area(&self)->Rect{let mut p=self.word_paper();if !self.word.image.is_empty(){let h=(p.h/3).min(115);p.y+=h;p.h-=h;}p}
    fn word_advance(&self,i:usize)->usize{let(b,s)=self.word.at(i);Canvas::office_advance(b,s,self.zoom(App::Word))}
    fn word_rows(&self)->alloc::vec::Vec<(usize,usize,usize)>{let width=self.word_paper().w.saturating_sub(32).max(1);let mut rows=alloc::vec::Vec::new();let mut start=0;let mut i=0;let mut used=0;while i<self.word.len(){if self.word.at(i).0==10{rows.push((start,i,used));i+=1;start=i;used=0;continue;}let adv=self.word_advance(i);if i>start&&used+adv>width{let split=(start..i).rev().find(|&j|self.word.at(j).0==b' ').map(|j|j+1).filter(|&j|j>start&&j<i).unwrap_or(i);let left=(start..split).map(|j|self.word_advance(j)).sum();rows.push((start,split,left));start=split;used=(start..i).map(|j|self.word_advance(j)).sum();}used+=adv;i+=1;}rows.push((start,i,used));rows}
    fn word_row_index(&self,rows:&[(usize,usize,usize)])->usize{rows.iter().rposition(|r|r.0<=self.word.cursor).unwrap_or(0)}
    fn word_line_height(&self)->usize{34*self.zoom(App::Word)/100}
    fn word_follow(&mut self){let rows=self.word_rows();let row=self.word_row_index(&rows);let visible=(self.word_text_area().h.saturating_sub(20)/self.word_line_height()).max(1);if row<self.word_scroll{self.word_scroll=row;}else if row>=self.word_scroll+visible{self.word_scroll=row+1-visible;}self.word_scroll=self.word_scroll.min(rows.len()-1);}
    fn word_row_x(&self,p:Rect,width:usize)->usize{let usable=p.w.saturating_sub(32);p.x+16+match self.word.align{1=>usable.saturating_sub(width)/2,2=>usable.saturating_sub(width),_=>0}}
    fn word_draw(&self,q:Palette){self.office_background();let c=&self.c;let r=self.win;let x=r.x+22;let y=r.y+58;let right=r.x+r.w-14;
        c.text_limit(x,y,self.word_native.and_then(|id|self.hi5fs.as_ref().and_then(|f|f.entry(id))).map_or(crate::office::NAMES[self.word_slot],|e|e.name()),WHITE,false,right.saturating_sub(105));
        if self.word.dirty{c.text_limit(right.saturating_sub(100),y,"Unsaved",HI5_CORAL,false,right);}
        self.ribbon_draw(App::Word);
        let paper=self.word_paper();c.round(x-7,paper.y-7,r.w-30,paper.h+14,8,HI5_SURFACE);c.rect(paper.x+3,paper.y+4,paper.w,paper.h,q.edge);c.rect(paper.x,paper.y,paper.w,paper.h,WHITE);
        if r.w>=1000&&paper.h>=120{
            let (left,props)=self.word_panels();c.round(left.x,left.y,left.w,left.h,8,HI5_NAVY);c.round(props.x,props.y,props.w,props.h,8,HI5_NAVY);
            c.text_limit(left.x+8,left.y+8,"Outline",HI5_MINT,false,left.x+left.w-4);
            let rows=self.word_rows();for (i,&(start,end,_)) in rows.iter().enumerate().take(left.h.saturating_sub(42)/35){
                let t=Rect{x:left.x+5,y:left.y+35+i*35,w:left.w-10,h:31};if i==self.word_row_index(&rows){c.round(t.x,t.y,t.w,t.h,5,HI5_SURFACE);}
                let label:alloc::string::String=(start..end).take(24).map(|j|self.word.at(j).0 as char).collect();
                let text=if label.is_empty(){alloc::format!("Line {}",i+1)}else{label};c.text_limit(t.x+5,t.y+3,&text,HI5_PALE,false,t.x+t.w-2);
            }
            c.text_limit(props.x+10,props.y+8,"Properties",HI5_MINT,true,props.x+props.w-5);
            if props.h>=172{
                c.text_limit(props.x+10,props.y+38,"Text style",HI5_PALE,false,props.x+props.w-5);
                for(i,label)in ["B","I","U","18pt"].iter().enumerate(){let t=self.word_property(i);self.button(t,label,if self.word.style&(1<<i)!=0{HI5_MINT}else{HI5_SURFACE},if self.word.style&(1<<i)!=0{HI5_NAVY}else{HI5_PALE});}
                c.text_limit(props.x+10,props.y+98,"Alignment",HI5_PALE,false,props.x+props.w-5);
                for(i,label)in ["Left","Centre","Right"].iter().enumerate(){let t=self.word_property(i+4);self.button(t,label,if self.word.align as usize==i{HI5_MINT}else{HI5_SURFACE},if self.word.align as usize==i{HI5_NAVY}else{HI5_PALE});}
            }
            if props.h>=252{let t=self.word_property(7);self.button(t,"Find text",HI5_SURFACE,HI5_PALE);c.text_limit(props.x+10,props.y+205,if self.word.dirty{"Unsaved changes"}else{"No unsaved edits"},if self.word.dirty{HI5_CORAL}else{HI5_PALE},false,props.x+props.w-5);}
        }
        let body=self.word_text_area();if let Some(pic)=crate::webpage::Bitmap::parse(&self.word.image){pic.draw(c,paper.x+16,paper.y+8,paper.w.saturating_sub(32),body.y.saturating_sub(paper.y+12));}
        let paper=body;let rows=self.word_rows();let cursor_row=self.word_row_index(&rows);let floor=paper.y+paper.h;let zh=self.word_line_height();let z=self.zoom(App::Word);for (ri,&(start,end,width))in rows.iter().enumerate().skip(self.word_scroll){let py=paper.y+10+(ri-self.word_scroll)*zh;if py+zh>floor{break;}let mut px=self.word_row_x(paper,width);for i in start..end{if self.word.selection().is_some_and(|(a,b)|a<=i&&i<b){c.rect(px,py+1,self.word_advance(i).max(1),zh.saturating_sub(2),[192,218,247]);}if ri==cursor_row&&i==self.word.cursor{c.rect(px,py+3,1,zh.saturating_sub(6),BLUE);}let(b,s)=self.word.at(i);if s&crate::office::HIGHLIGHT!=0&&!self.word.selection().is_some_and(|(a,b)|a<=i&&i<b){c.rect(px,py+2,self.word_advance(i),zh.saturating_sub(4),[255,241,132]);}let ink=[[27,43,61],[24,90,189],[181,45,53],[19,117,79]][(s>>6)as usize];c.office_glyph_zoom(px,py,b,s,ink,paper.x+paper.w-10,floor,z);px+=self.word_advance(i);}if ri==cursor_row&&self.word.cursor==end{c.rect(px,py+3,1,zh.saturating_sub(6),BLUE);}}
        let sy=r.y+r.h-27;c.rect(x,sy-5,r.w-44,1,HI5_SURFACE);if self.word_find{let query=core::str::from_utf8(&self.word_query[..self.word_query_len]).unwrap_or("");let label=alloc::format!("Find: {} | Enter",query);c.text_limit(x,sy,&label,WHITE,false,right.saturating_sub(275));}else{c.text_limit(x,sy,self.word_msg,HI5_PALE,false,right.saturating_sub(275));}c.text_limit(right.saturating_sub(270),sy,&alloc::format!("{} words",self.word.word_count()),HI5_PALE,false,right.saturating_sub(165));self.zoom_draw(App::Word);
    }
    fn word_click(&mut self,x:usize,y:usize){if let Some(id)=self.office_menu.take(){let r=self.office_menu_rect(id);if r.hit(x,y)&&y>=r.y+4&&y<r.y+64{let i=(y-r.y-4)/30;self.ribbon_action(App::Word,if id==42{30+i as u8}else{32+i as u8});}else{self.draw();}return;}if self.zoom_click(App::Word,x,y){return;}let r=self.win;if r.w>=1000&&self.word_paper().h>=120{let(l,p)=self.word_panels();if l.hit(x,y)&&y>=l.y+35{let i=(y-l.y-35)/35;let rows=self.word_rows();if i<rows.len()&&i<l.h.saturating_sub(42)/35{self.word.move_to(rows[i].0,false);self.word_follow();self.draw();}return;}if p.hit(x,y){if p.h>=172{for i in 0..7{if self.word_property(i).hit(x,y){if i<4{self.word.toggle_style(1<<i);}else{self.word.alignment((i-4)as u8);}self.word_follow();self.draw();return;}}}if p.h>=252&&self.word_property(7).hit(x,y){self.word_find=true;self.word_query_len=0;self.word_msg="Find text: Enter to search";self.draw();}return;}}if self.ribbon_click(App::Word,x,y){return;}let p=self.word_text_area();if p.hit(x,y){let rows=self.word_rows();let ri=(self.word_scroll+y.saturating_sub(p.y+10)/self.word_line_height()).min(rows.len()-1);let(start,end,width)=rows[ri];let mut px=self.word_row_x(p,width);let mut pos=end;for i in start..end{let adv=self.word_advance(i);if x<px+adv/2{pos=i;break;}px+=adv;}self.word.move_to(pos,self.term.shift);}self.word_follow();self.draw();}

    fn load_note(&mut self){self.note.fill(0);self.note_len=0;if let Some(b)=self.files.read(){self.note[..b.len()].copy_from_slice(b);self.note_len=b.len();}}
    fn save_note(&mut self){if self.files.write(&self.note[..self.note_len]){
        self.cache_current();if self.store.save(true,&self.note[..self.note_len]){self.save_status=1;self.dirty=false;serial::line("H5K: GUI_NOTE_SAVED");self.notify("Notepad document saved");}
        else{self.save_status=2;self.dirty=false;serial::line("H5K: GUI_NOTE_RAM_ONLY");}
    }self.draw();}
    fn clear_note(&mut self){self.note.fill(0);self.note_len=0;self.dirty=true;self.save_status=0;self.draw();}
    fn notepad_key(&mut self,key:u8){if key==0x40||(self.ctrl&&key==0x1f){self.save_note();return;}if self.ctrl{
        match key{
            0x2e|0x2d if self.note_len>0=>{self.word_clip=self.note[..self.note_len].iter().map(|&b|(b,0)).collect();serial::metric("H5K: DESKTOP2_NOTE_COPY_BYTES=",self.word_clip.len()as u64);if key==0x2d{self.note.fill(0);self.note_len=0;self.dirty=true;self.save_status=0;serial::line("H5K: DESKTOP2_NOTE_CUT_OK");}self.notify("Notepad entire text copied");},
            0x2f=>{if !self.word_clip.is_empty()&&self.word_clip.len()<=CAP-self.note_len&&self.word_clip.iter().all(|&(b,_)|b==10||(32..127).contains(&b)){for &(b,_) in &self.word_clip{self.note[self.note_len]=b;self.note_len+=1;}self.dirty=true;self.save_status=0;serial::metric("H5K: DESKTOP2_NOTE_PASTE_BYTES=",self.word_clip.len()as u64);self.notify("Clipboard text pasted");}else{self.notify("Clipboard empty or text does not fit");}},
            _=>{}
        }self.draw();return;}
        if key==0x0e{self.note_len=self.note_len.saturating_sub(1);self.dirty=true;self.save_status=0;self.draw();return;}
        let b=if key==0x1c{Some(10)}else{ascii(key,self.term.shift)};
        if let Some(b)=b{if self.note_len<CAP{self.note[self.note_len]=b;self.note_len+=1;self.dirty=true;self.save_status=0;self.draw();}}
    }
    fn new_file(&mut self){self.files.write(b"New Hi5OS note");self.cache_current();if self.store.attached(){self.store.save(true,b"New Hi5OS note");}self.dirty=false;self.save_status=0;serial::line("H5K: GUI_FILE_CREATED");self.draw();}
    fn delete_file(&mut self){self.files.remove();self.cache_current();if self.store.attached(){self.store.save(false,&[]);}self.dirty=false;self.note_len=0;self.save_status=0;serial::line("H5K: GUI_FILE_DELETED");self.draw();}
    fn close(&mut self){
        // Restore the parked launching Explorer window after the copied
        // guest is released. Do not manufacture a new Explorer or remount
        // the filesystem: preserve the actual native window and folder.
        let restore_explorer=self.app==Some(App::WinCopied)&&self.background.iter().flatten().any(|s|s.app==App::Files&&!s.minimized);
        if self.app==Some(App::WinCopied){crate::trial::copied_session_close();self.copied_window=None;serial::line("H5K: EXE12_NATIVE_WINDOW_CLOSED");}self.pin_target=None;if self.app==Some(App::Browser){self.clear_browser_scripts();}self.rmm.cancel_input();let animate=self.app.is_some()&&!self.minimized&&self.app!=Some(App::WinLive);let old=self.win;self.file_search_focus=false;self.context=None;self.notifications=false;self.task_switch=false;if self.app==Some(App::WinLive){crate::trial::live_close();}self.app=None;self.minimized=false;self.menu=false;self.search_focus=false;self.search_len=0;self.shell_notice=None;self.drag=None;serial::line("H5K: GUI_HOME");self.draw();if animate{self.animate_window(old,false);}
        if restore_explorer{
            self.select(App::Files);
            if self.app==Some(App::Files)&&self.fs_view{
                self.fs_len=0;self.fs_confirm=None;
                serial::metric("H5K: EXE15C_EXPLORER_CWD=",self.fs_cwd as u64);
                serial::line("H5K: EXE15C_EXPLORER_RESTORED");
            }
        }
    }
    fn maximize(&mut self){if !self.window_command_allowed(1){serial::line("H5K: EXE16D_MAXIMIZE_BLOCKED");self.draw();if self.app==Some(App::WinCopied){self.copied_geometry_metric();}return;}if self.maximized{self.win=self.restore;}else{self.restore=self.win;self.win=Rect{x:6,y:6,w:self.c.fb.width.saturating_sub(12),h:self.bar_y().saturating_sub(12)};}self.maximized=!self.maximized;serial::line(if self.maximized{"H5K: GUI_MAXIMIZED"}else{"H5K: GUI_RESTORED"});self.draw();if self.app==Some(App::WinCopied){self.copied_geometry_metric();self.copied_list_targets();self.copied_modal_targets();}}
    fn load_workspace(&mut self){if !self.term.workspace{let b=unsafe{&mut *ptr::addr_of_mut!(WORK_BUFFER)};if let Some(n)=self.store.load_workspace(b){let _=crate::trial::workspace_load(&b[..n]);}else{crate::trial::workspace_ready();}self.term.workspace=true;}}
    fn save_workspace(&mut self)->bool{let b=unsafe{&mut *ptr::addr_of_mut!(WORK_BUFFER)};if let Some(n)=crate::trial::workspace_pack(b){self.store.save_workspace(&b[..n])}else{false}}
    fn rmm_key(&mut self,key:u8){
        match key{
            1=>{self.rmm.cancel_input();self.rmm.msg="Enrollment cancelled";self.draw();},
            0x0e=>{self.rmm.backspace();self.draw();},
            0x1c=>{
                if self.rmm.len==0{self.rmm.cancel_input();self.rmm.msg="Enrollment cancelled";self.draw();return;}
                if self.auth.account.is_none()&&!crate::rmm_protocol::fixture(){self.rmm.cancel_input();self.rmm.msg="Create and sign into a local account first";self.draw();return;}
                let account=self.auth.account;let name=account.as_ref().map(|a|&a.host[..a.host_len as usize]).unwrap_or(b"hi5os-vm");
                self.rmm.entering=false;self.rmm.msg="Verifying RMM server and enrolling - Esc to cancel";self.draw();self.rmm.entering=true;
                self.browser_busy_begin();if self.nic.is_none(){self.nic=Nic::open();if let Some(nic)=&mut self.nic{nic.adblock=self.adblock;}}
                if let Some(n)=&mut self.nic{self.rmm.enroll(n,name);}else{self.rmm.cancel_input();self.rmm.msg="Supported network adapter required";}
                self.browser_busy_end();self.rmm.cancel_input();self.draw();
            },
            _=>{if let Some(b)=ascii(key,self.term.shift){self.rmm.input(b);self.draw();}}
        }
    }
    fn rmm_ping(&mut self,show:bool){
        if self.rmm.credentials.is_none(){if show{self.rmm.msg="Enroll first";self.draw();}return;}
        self.browser_busy_begin();if self.nic.is_none(){self.nic=Nic::open();if let Some(nic)=&mut self.nic{nic.adblock=self.adblock;}}
        if let Some(n)=&mut self.nic{self.rmm.ping(n);}else{self.rmm.next=p::ticks()+6000;self.rmm.msg="Network unavailable - retry in 60 seconds";}
        self.browser_busy_end();if show{self.draw();}
    }
    fn terminal_key(&mut self,key:u8){
        match key{
            0x1c=>{
                let cmd_copy=self.term.buf;let cmd=&cmd_copy[..self.term.len];if matches!(cmd,b"install7zip"|b"uninstall7zip")&&!self.admin_action(){self.term.len=0;return;}if matches!(cmd,b"rmm"|b"rmmstatus"|b"rmmping"|b"rmmstop"){
                    self.term.last=self.term.buf;self.term.last_len=self.term.len;self.term.len=0;self.term.result=36;self.term.scroll=0;
                    match cmd{b"rmm"=>self.rmm.start(),b"rmmstop"=>self.rmm.stop(),b"rmmping"=>{self.rmm_ping(true);return;},_=>{}}
                    self.draw();return;
                }if matches!(cmd,b"power"|b"restart"|b"reboot"|b"shutdown"|b"poweroff"|b"lock"){self.term.len=0;if cmd==b"lock"&&self.auth.account.is_some(){self.lock_account();return;}self.open_power();if matches!(cmd,b"restart"|b"reboot"){self.power_request(crate::power::Action::Restart);}else if matches!(cmd,b"shutdown"|b"poweroff"){self.power_request(crate::power::Action::Shutdown);}return;}let result=match cmd{b"help"=>1,b"mem"=>2,b"ver"=>3,b"ls"=>4,b"theme"=>5,b"clear"=>0,b"compat"=>7,b"security"=>8,b"sheet"=>9,b"winhello"=>{if crate::platform::run_pe_fixture(){12}else{13}},b"winfault"=>{if crate::trial::self_test(){22}else{23}},b"install7zip"=>{let src=if self.web_ok&&crate::trial::verified(&self.web[..self.web_len]){&self.web[..self.web_len]}else{crate::trial::BUNDLED};if self.store.install_7zip(src){26}else{27}},b"arcbig"=>{self.load_workspace();if crate::trial::workspace_large_seed()&&self.save_workspace(){28}else{29}},b"arcupdate"=>{self.load_workspace();if crate::trial::workspace_update_seed()&&self.save_workspace(){28}else{29}},b"uninstall7zip"=>{if self.store.uninstall_7zip(){33}else{27}},b"7zfm"=>{if crate::trial::original_gui_probe(){34}else{35}},b"7zlive"=>{if crate::trial::original_gui_live(self.c.fb.width.saturating_sub(48),self.bar_y().saturating_sub(78)){self.select(App::WinLive);serial::line("H5K: SHELL_ORIGINAL_GUI_LIVE");34}else{serial::line("H5K: SHELL_ORIGINAL_GUI_LIVE_BLOCKED");35}},b"arcseed"=>{self.load_workspace();if crate::trial::workspace_seed(crate::trial::SAMPLE)&&self.save_workspace(){28}else{29}},b"arcimport"=>{self.load_workspace();let s=self.cache[self.file];if s.present&&crate::trial::workspace_seed(&s.data[..s.len])&&self.save_workspace(){28}else{29}},b"msiinfo"=>{if self.web_ok&&crate::msi::inspect(&self.web[..self.web_len]).is_some(){31}else{32}},b"arcverify"=>{self.load_workspace();if crate::trial::workspace_verify(){30}else{29}},_ if cmd.starts_with(b"7za ")=>{self.load_workspace();let buf=unsafe{&mut *ptr::addr_of_mut!(APP_BUFFER)};let r=if let Some(n)=self.store.load_7zip(buf){crate::trial::run_command(&buf[..n],cmd)}else{Err("Install verified 7za.exe via Hi5Store first")};match r{Ok(_)=>{if crate::trial::command_ok()&&cmd!=b"7za -h"&&cmd!=b"7za i"&&!self.save_workspace(){serial::line("H5K: WORKSPACE_SAVE_FAILED");29}else{24}},Err(e)=>{serial::line(e);25}}},b"winconsole"=>{if crate::platform::run_console_fixture(){20}else{21}},b"winruntime"=>{if crate::platform::run_runtime_fixture(){16}else{17}},b"pereloc"=>{if self.web_ok{match crate::relocate::inspect(&self.web[..self.web_len]){Ok(r)=>{self.rebase=r;18},Err(e)=>{serial::line(e);19}}}else{19}},b"pehello"=>{match crate::imports::log(crate::compat::HELLO){Ok(r)=>{self.pe_report=r;14},Err(_)=>15}},b"peinfo"=>{if self.web_ok{match crate::imports::log(&self.web[..self.web_len]){Ok(r)=>{self.pe_report=r;14},Err(e)=>{serial::line(e);15}}}else{15}},_ if cmd.starts_with(b"set ")||cmd.starts_with(b"get ")=>{if let Some(v)=self.sheet.command(cmd){if cmd.starts_with(b"set "){self.sheet_changed=true;}self.sheet_result=v;10}else{11}},_=>6};
                self.term.last=self.term.buf;self.term.last_len=if result==0{0}else{self.term.len};self.term.len=0;self.term.result=result;self.term.scroll=0;
                serial::line(match result{1=>"H5K: SHELL_HELP_OK",2=>"H5K: SHELL_MEM_OK",3=>"H5K: SHELL_VER_OK",4=>"H5K: SHELL_LS_OK",5=>"H5K: SHELL_THEME_OK",0=>"H5K: SHELL_CLEAR_OK",7=>"H5K: SHELL_COMPAT_OK",8=>"H5K: SHELL_SECURITY_OK",9=>"H5K: SHELL_SHEET_OK",10=>"H5K: SHELL_CELL_OK",11=>"H5K: SHELL_CELL_REJECTED",12=>"H5K: SHELL_WINHELLO_OK",13=>"H5K: SHELL_WINHELLO_FAILED",14=>"H5K: SHELL_PEINFO_OK",15=>"H5K: SHELL_PEINFO_FAILED",16=>"H5K: SHELL_WINRUNTIME_OK",17=>"H5K: SHELL_WINRUNTIME_FAILED",18=>"H5K: SHELL_PERELOC_OK",19=>"H5K: SHELL_PERELOC_FAILED",20=>"H5K: SHELL_WINCONSOLE_OK",21=>"H5K: SHELL_WINCONSOLE_FAILED",22=>"H5K: SHELL_WINFAULT_OK",23=>"H5K: SHELL_WINFAULT_FAILED",24=>"H5K: SHELL_7ZIP_RETURNED",25=>"H5K: SHELL_7ZIP_BLOCKED",26=>"H5K: SHELL_INSTALL7ZIP_OK",27=>"H5K: SHELL_INSTALL7ZIP_FAILED",28=>"H5K: SHELL_ARCSEED_OK",29=>"H5K: SHELL_WORKSPACE_FAILED",30=>"H5K: SHELL_ARCHIVE_VERIFY_OK",31=>"H5K: SHELL_MSIINFO_OK",32=>"H5K: SHELL_MSIINFO_FAILED",33=>"H5K: SHELL_UNINSTALL7ZIP_OK",34=>"H5K: SHELL_ORIGINAL_GUI_PROBED",35=>"H5K: SHELL_ORIGINAL_GUI_BLOCKED",_=>"H5K: SHELL_UNKNOWN"});
                if result==10{serial::metric("H5K: SHEET_RESULT=",self.sheet_result as u64);}
                if result==5{self.theme();}else{self.draw();}
            }
            0x0e=>{self.term.len=self.term.len.saturating_sub(1);self.draw();}
            _=>{if let Some(b)=ascii(key,self.term.shift){if self.term.len<self.term.buf.len(){self.term.buf[self.term.len]=b;self.term.len+=1;self.draw();}}}
        }
    }
    fn connect_net(&mut self){
        self.net_auto_done=true;self.net_status="Connecting via DHCP - Esc to cancel";self.draw();
        self.browser_busy_begin();
        if self.nic.is_none(){self.nic=Nic::open();if let Some(nic)=&mut self.nic{nic.adblock=self.adblock;}}
        self.net_status=if let Some(n)=&mut self.nic{match n.configure(){Ok(())=>if n.link_up(){"IPv4 configured - link up"}else{"IPv4 configured - link down"},Err(e)=>{serial::line("H5K: DHCP_CONNECT_FAILED");serial::line(e);e}}}else{if crate::net::adapter_supported(){"Intel E1000 initialisation failed"}else{"Unsupported or missing network adapter"}};
        if self.browser_busy_end(){self.net_status="Network connection cancelled";}self.notify(self.net_status);self.draw();
    }
    fn reopen_web(&mut self){self.stop_pending_images();self.cancel_hi5script(self.tab_index);self.web_photo=None;self.live_js[self.tab_index]=None;
        if let Some(d)=self.store.load_download(self.web){
            self.web_len=d.len;self.web_ok=true;self.web_status=200;self.source.fill(0);self.source[..d.url_len].copy_from_slice(&d.url[..d.url_len]);self.source_len=d.url_len;self.url=self.source;self.url_len=d.url_len;
            self.web_msg=if d.url_len==0{"Recovered legacy download - source unknown"}else{"Recovered saved download - not authenticated"};
            self.classify_web();serial::line("H5K: GUI_DOWNLOAD_REOPENED");
        }else{self.web_ok=false;self.web_len=0;self.web_msg="No valid saved download";}self.draw();
    }
    fn classify_web(&mut self){self.classify_document(crate::http::Metadata::UNKNOWN);}
    fn classify_document(&mut self,meta:crate::http::Metadata){let parse_start=p::ticks();self.stop_pending_images();self.cancel_hi5script(self.tab_index);self.web_photo=None;self.live_js[self.tab_index]=None;self.page.clear();self.web_scroll=0;self.web_link_count=0;self.web_text=false;use crate::http::Media;if self.web_ok&&!meta.attachment{match meta.media{Media::Html|Media::Css|Media::Text=>{match crate::http::decode_text(&self.web[..self.web_len],meta.charset,crate::net::MAX_BODY){Ok(bytes)=>{self.web_len=bytes.len();self.web[..bytes.len()].copy_from_slice(&bytes);self.web_text=true;serial::line("H5K: BROWSER_DOCUMENT_DECODED");},Err(e)=>{self.web_msg=e;serial::line("H5K: BROWSER_DOCUMENT_DECODE_FAILED");}}},Media::Unknown=>{self.web_text=self.web[..self.web_len].iter().all(|b|*b==9||*b==10||*b==13||*b>=32)&&core::str::from_utf8(&self.web[..self.web_len]).is_ok();},Media::Binary=>{serial::line("H5K: BROWSER_BINARY_MIME");}}}if self.web_text{self.page.parse_at_width(&self.web[..self.web_len],&self.source[..self.source_len],&[],self.win.w.saturating_sub(49));serial::metric("H5K: BROWSER_LAYOUT_BLOCKS=",self.page.count as u64);serial::metric("H5K: WEB_CORE_DOM_NODES=",self.page.dom_nodes as u64);self.web_document_diagnostics();if self.page.form.ready{serial::line("H5K: WEB_CORE_FORM_READY");}serial::metric("H5K: BROWSER_STYLE_BLOCKS=",self.page.styled as u64);self.web_link_count=crate::http::links(&self.web[..self.web_len],&self.source[..self.source_len],&mut self.web_links);serial::line("H5K: BROWSER_PAGE_RENDERED");serial::metric("H5K: BROWSER_LINKS=",self.web_link_count as u64);serial::metric("H5K: BROWSER_PARSE_TICKS=",p::ticks().saturating_sub(parse_start)); }else if self.web_ok&&self.web_status==200{if crate::webpage::Bitmap::parse(&self.web[..self.web_len]).is_some(){serial::line("H5K: BROWSER_BITMAP_RENDERED");}if let Some(photo)=Hi5Image::decode(&self.web[..self.web_len]){serial::line(&alloc::format!("H5K: BROWSER_IMAGE_READY={}x{}",photo.w,photo.h));self.web_photo=Some(photo);}}}
    fn web_document_diagnostics(&mut self){serial::metric("H5K: WEB_CORE_SCRIPTS=",self.page.scripts as u64);if self.page.requires_js{self.web_msg="Website requires JavaScript - search results not supplied";serial::line("H5K: WEB_CORE_JS_REQUIRED");}else if self.page.empty_document{self.web_msg="HTML received - no supported visible content";serial::line("H5K: WEB_CORE_EMPTY_DOCUMENT");}if self.page.truncated{serial::line("H5K: WEB_CORE_DOCUMENT_TRUNCATED");}}
    fn follow_link(&mut self,i:usize){if i>=self.web_link_count{return;}let l=self.web_links[i];self.url=l.url;self.url_len=l.len;serial::line("H5K: BROWSER_LINK_OPENED");self.fetch_web();}
    fn remember_page(&mut self){if self.history_replay||!self.web_ok{return;}let l=crate::http::Link{url:self.source,len:self.source_len};if self.history_len>0&&self.history[self.history_pos].url[..self.history[self.history_pos].len]==l.url[..l.len]{return;}if self.history_len>0{self.history_len=self.history_pos+1;}if self.history_len==16{self.history.copy_within(1..16,0);self.history_len=15;}self.history[self.history_len]=l;self.history_pos=self.history_len;self.history_len+=1;}
    fn history_go(&mut self,forward:bool){if self.history_len==0{return;}let next=if forward{(self.history_pos+1).min(self.history_len-1)}else if self.url_len==0{self.history_pos}else{self.history_pos.saturating_sub(1)};if next==self.history_pos&&!(self.url_len==0&&!forward){return;}self.history_pos=next;let l=self.history[next];self.url=l.url;self.url_len=l.len;self.history_replay=true;self.fetch_web();self.history_replay=false;serial::line("H5K: BROWSER_HISTORY_NAVIGATED");}
    fn literal_preview(&mut self){self.stop_pending_images();if self.is_hi5script_demo(){return;}if !self.web_text{return;}self.live_js[self.tab_index]=None;let n=self.page.literal_update(&self.web[..self.web_len]);self.web_msg=if n>0{"Limited textContent update applied"}else{"No supported script update (general JS disabled)"};serial::metric("H5K: BROWSER_LITERAL_UPDATES=",n as u64);self.draw();}
    fn cancel_hi5script(&mut self,i:usize){if let Some(mut session)=self.hi5script[i].take(){session.cancel(&mut self.runtime);serial::line("H5K: HI5SCRIPT_BROWSER_WORKER_CANCELLED");}}
    fn clear_browser_scripts(&mut self){self.stop_pending_images();for i in 0..4{self.cancel_hi5script(i);self.live_js[i]=None;self.live_used[i]=0;self.mark_static_tab(i);}if self.is_hi5script_demo(){self.web_msg="Hi5Script session stopped - reload to restart";}}
    fn mark_static_tab(&mut self,i:usize){
        unsafe{let c=&mut (*ptr::addr_of_mut!(WEB_CACHE))[i];if c.valid{c.msg="Cached page - run JavaScript again to restore interaction";}}
    }
    fn touch_script(&mut self,i:usize){self.live_clock=self.live_clock.saturating_add(1);self.live_used[i]=self.live_clock;}
    fn reserve_script_slot(&mut self){
        let i=self.tab_index;self.live_js[i]=None;self.live_used[i]=0;
        let cap=crate::webjs::session_limit(crate::heap::capacity());
        while self.live_js.iter().filter(|x|x.is_some()).count()>=cap{
            let Some(victim)=(0..4).filter(|&k|k!=i&&self.live_js[k].is_some()).min_by_key(|&k|self.live_used[k])else{break;};
            self.live_js[victim]=None;self.live_used[victim]=0;self.mark_static_tab(victim);serial::metric("H5K: WEB_CORE_JS_TAB_EVICTED=",victim as u64);
        }
    }
    fn script_report(&mut self,result:Result<(crate::webpage::JsReport,Option<crate::webpage::LivePage>),&'static str>){
        match result{Ok((r,live))=>{self.live_js[self.tab_index]=live;if self.live_js[self.tab_index].is_some(){self.touch_script(self.tab_index);}serial::metric("H5K: WEB_CORE_JS_LIVE_TABS=",self.live_js.iter().filter(|v|v.is_some()).count()as u64);
            self.web_msg=crate::webpage::js_banner(&r,self.page.requires_js);
            serial::metric("H5K: WEB_CORE_JS_EXECUTED=",r.executed as u64);serial::metric("H5K: WEB_CORE_JS_DOM_UPDATES=",r.changes as u64);serial::metric("H5K: WEB_CORE_JS_EXTERNAL=",r.external as u64);serial::metric("H5K: WEB_CORE_JS_SKIPPED=",r.skipped as u64);serial::metric("H5K: WEB_CORE_JS_ERRORS=",r.errors as u64);serial::metric("H5K: WEB_CORE_JS_MODULES=",r.modules as u64);serial::metric("H5K: WEB_CORE_JS_MODULE_ERRORS=",r.module_errors as u64);serial::metric("H5K: WEB_CORE_JS_SKIPPED_BUDGET=",r.skipped_budget as u64);serial::metric("H5K: WEB_CORE_JS_SLICE_EXCEEDED=",r.slice_exceeded as u64);serial::metric("H5K: WEB_CORE_JS_EXEC_TICKS=",r.exec_ticks);serial::metric("H5K: WEB_CORE_JS_SLICE_PHASE=",r.slice_phase as u64);serial::metric("H5K: WEB_CORE_JS_SLICE_KIND=",r.slice_kind as u64);serial::metric("H5K: WEB_CORE_JS_SLICE_INDEX=",r.slice_index as u64);serial::metric("H5K: WEB_CORE_JS_SLICE_BYTES=",r.slice_bytes as u64);serial::metric("H5K: WEB_CORE_JS_ESSENTIALS_DONE=",r.essentials_done as u64);
        },Err(e)=>{self.web_msg=e;serial::line("H5K: WEB_CORE_JS_FAILED");serial::line(e);}}self.draw();
    }
    fn dynamic_preview(&mut self){
        if self.is_hi5script_demo(){return;}
        if !self.web_text||self.page.scripts==0||!self.web_ok{return;}
        self.stop_pending_images();self.reserve_script_slot();
        self.web_msg="Preparing JavaScript - Esc to stop";self.draw();self.browser_busy_begin();
        if let Some(nic)=&self.nic{crate::webpage::set_cookie_init(nic.document_cookie(&self.source[..self.source_len]).as_bytes());}
        // M2b stage 3b: prefetch external scripts in parallel (priority 1)
        // so execution-order fetches hit the prefetch cache. Policy and
        // execution order are unchanged.
        {
            let urls:alloc::vec::Vec<alloc::vec::Vec<u8>>=crate::webpage::external_script_urls(&self.web[..self.web_len],&self.source[..self.source_len])
                .iter().map(|l|l.url[..l.len].to_vec()).collect();
            if urls.len()>1{
                let base=self.source[..self.source_len].to_vec();
                if let Some(nic)=&mut self.nic{nic.prefetch_scripts(&base,&urls);}
            }
        }
        let start=p::ticks();let result=self.page.begin_js(&self.web[..self.web_len],&self.source[..self.source_len],self.ram);
        if self.browser_busy_end(){self.web_msg="JavaScript stopped - static page retained";self.draw();return;}
        match result{
            Ok(Ok(work))=>{self.web_msg=work.status();self.pending_js=Some(PendingBrowserJs{work,start,fetch_ticks:0,fetch_count:0});serial::line("H5K: BROWSER_JS_QUEUE_STARTED");self.draw();}
            Ok(Err(report))=>self.script_report(Ok((report,None))),
            Err(e)=>self.script_report(Err(e)),
        }
    }
    fn browser_js_tick(&mut self){
        if self.pending_js.is_none()||self.pending_images.is_some()||self.auth.stage!=0||self.power_menu||self.rmm.entering||self.app!=Some(App::Browser)||self.minimized||!self.web_ok||!self.web_text||self.browser_settings||self.drag.is_some()||self.resize.is_some()||self.motion.is_some()||self.mode_preview.is_some()||self.context.is_some()||self.menu||self.notifications||self.task_switch||self.shell_notice.is_some(){return;}
        let Some(mut pending)=self.pending_js.take()else{return;};
        let prior=pending.work.status();let busy=!pending.work.worker_slice();if busy{self.browser_busy_begin();}
        let base=&self.source[..self.source_len];let nic=&mut self.nic;let mut fetch_ticks=0u64;let mut fetch_count=0u64;
        let result=self.page.step_js(&mut pending.work,&self.web[..self.web_len],base,self.ram,|l|{
            if browser_poll(){return None;}let nic=nic.as_mut()?;let buffer=unsafe{&mut *ptr::addr_of_mut!(WEB_ASSET)};
            let t=p::ticks();let fetched=nic.get_script(base,&l.url[..l.len],buffer);fetch_ticks=fetch_ticks.saturating_add(p::ticks().saturating_sub(t));fetch_count+=1;
            let n=fetched.ok()?;if n==0||n>crate::webjs::source_cap(){return None;}
            let mut out=alloc::vec::Vec::new();out.try_reserve_exact(n).ok()?;out.extend_from_slice(&buffer[..n]);Some(out)
        });
        let stopped=busy&&self.browser_busy_end();pending.fetch_ticks=pending.fetch_ticks.saturating_add(fetch_ticks);pending.fetch_count+=fetch_count;
        if !stopped&&matches!(&result,Ok(crate::webpage::JsStep::Pending)){
            let status=pending.work.status();self.pending_js=Some(pending);
            if prior!=status{self.web_msg=status;self.draw();}return;
        }
        if !stopped&&matches!(&result,Ok(crate::webpage::JsStep::AwaitingImages)){
            // Essential scripts done; defer/async/module scripts wait until
            // the remaining images have loaded.
            serial::line("H5K: BROWSER_JS_DEFERRED_AFTER_IMAGES");
            match self.deferred_graphics{
                Some((early,start,image_ticks,false))=>{
                    self.pending_js=Some(pending);
                    self.start_remaining_images(early,start,image_ticks,"Loading deferred scripts - Esc to stop",true);
                }
                _=>{
                    // Standalone JS run (no graphics stage): resume at once.
                    pending.work.resume_after_images();self.pending_js=Some(pending);
                }
            }
            return;
        }
        serial::metric("H5K: BROWSER_NATIVE_SCRIPT_TICKS=",p::ticks().saturating_sub(pending.start));serial::metric("H5K: BROWSER_NATIVE_SCRIPT_FETCH_TICKS=",pending.fetch_ticks);serial::metric("H5K: BROWSER_NATIVE_SCRIPT_FETCH_COUNT=",pending.fetch_count);
        if stopped{
            self.web_msg="JavaScript stopped - static page retained";self.draw();
            if let Some((early,start,image_ticks,false))=self.deferred_graphics.take(){self.start_remaining_images(early,start,image_ticks,"JavaScript stopped - static page retained",false);}
            return;
        }
        match result{Ok(crate::webpage::JsStep::Done(report,live))=>self.script_report(Ok((report,live))),Err(e)=>self.script_report(Err(e)),_=>{}}
        serial::line("H5K: BROWSER_JS_QUEUE_FINISHED");
        if let Some((early,start,image_ticks,images_done))=self.deferred_graphics.take(){
            let status=self.web_msg;
            if images_done{self.finish_image_stage(start,image_ticks,status,false);}
            else{self.start_remaining_images(early,start,image_ticks,status,false);}
        }
    }
    fn is_hi5script_demo(&self)->bool{
        self.web_ok&&self.web_text&& &self.source[..self.source_len]==b"hi5:script"&& &self.web[..self.web_len]==crate::webpage::HI5SCRIPT_DEMO_HTML
    }
    fn browser_engine_benchmark(&mut self){
        self.stop_pending_images();
        self.cancel_hi5script(self.tab_index);
        self.reserve_script_slot();
        self.web_photo=None;
        crate::webpage::Page::cache_discard(self.tab_index);
        unsafe{(*ptr::addr_of_mut!(WEB_CACHE))[self.tab_index]=EMPTY_WEB;}
        self.browser_settings=false;self.web_scroll=0;self.web_link_count=0;
        self.url.fill(0);self.url[..9].copy_from_slice(b"hi5:bench");self.url_len=9;
        self.source=self.url;self.source_len=self.url_len;
        let intro=b"<html><h1>Hi5Browser engine benchmark</h1><p>Trusted local test. No website or server required.</p><p>Computing sum of integers 0 through 999.</p></html>";
        self.web[..intro.len()].copy_from_slice(intro);self.web_len=intro.len();self.web_ok=true;self.web_text=true;self.web_status=200;
        self.page.parse_at_width(intro,b"hi5:bench",&[],self.win.w.saturating_sub(49));
        let mut report=alloc::string::String::from("<html><h1>Hi5Browser engine benchmark</h1><p>Expected result: 499500</p>");
        if !self.auto_script{
            report.push_str("<p>JavaScript disabled. Enable it in Settings, then Reload.</p>");
            self.web_msg="Benchmark not run - JavaScript disabled";
        }else{
            self.web_msg="Benchmark: native Hi5Script - Esc to stop";self.draw();self.browser_busy_begin();
            let native=self.runtime.benchmark_js(browser_poll);
            let stopped=self.browser_busy_end();
            if let Ok(t)=native{
                serial::metric("H5K: JS_BENCH_NATIVE_TICKS=",t);
                report.push_str(&alloc::format!("<p>Hi5Script native CPL3: {} ms (spawn, execution, IPC)</p>",t.saturating_mul(10)));
            }else{report.push_str("<p>Hi5Script native CPL3: failed or cancelled.</p>");}
            let mut success=false;
            if !stopped{
                self.web_msg="Benchmark: QuickJS WASM - Esc to stop";self.draw();self.browser_busy_begin();
                let first=crate::webjs::benchmark_js(self.ram);
                let stopped=self.browser_busy_end();
                if let Ok((setup,eval))=first{
                    serial::metric("H5K: JS_BENCH_WASM_SETUP_TICKS=",setup);
                    serial::metric("H5K: JS_BENCH_WASM_EVAL_TICKS=",eval);
                    report.push_str(&alloc::format!("<p>QuickJS WASM setup: {} ms; evaluation: {} ms</p>",setup.saturating_mul(10),eval.saturating_mul(10)));
                    if !stopped{
                        self.web_msg="Benchmark: repeated QuickJS session";self.draw();self.browser_busy_begin();
                        let second=crate::webjs::benchmark_js(self.ram);
                        let stopped=self.browser_busy_end();
                        if let Ok((setup,eval))=second{
                            serial::metric("H5K: JS_BENCH_WASM_REPEAT_SETUP_TICKS=",setup);
                            serial::metric("H5K: JS_BENCH_WASM_REPEAT_EVAL_TICKS=",eval);
                            report.push_str(&alloc::format!("<p>Repeated WASM setup: {} ms; evaluation: {} ms</p>",setup.saturating_mul(10),eval.saturating_mul(10)));
                            success=native.is_ok()&&!stopped;
                        }else{report.push_str("<p>Repeated WASM benchmark failed or cancelled.</p>");}
                    }
                }else{report.push_str("<p>QuickJS WASM benchmark failed or cancelled.</p>");}
            }
            self.web_msg=if success{"Local benchmark complete - all results verified"}else{"Benchmark incomplete - see results"};
            if success{serial::line("H5K: JS_BENCH_BROWSER_OK");}
        }
        report.push_str("<p>Clock resolution: 10 ms. A zero reading means below clock resolution.</p><p>Native includes worker startup and IPC; WASM setup and evaluation are separate. This small loop is not a website benchmark.</p><p>Website scripts and preloaded modules use native QuickJS when available. This benchmark compares the legacy engines. Reload to repeat.</p></html>");
        let bytes=report.as_bytes();
        self.web[..bytes.len()].copy_from_slice(bytes);self.web_len=bytes.len();
        self.page.parse_at_width(bytes,b"hi5:bench",&[],self.win.w.saturating_sub(49));
        self.remember_page();self.tab_save();self.draw();
    }
    // hi5:engine — local stage 7/8/9/10 exercise page: Canvas2D
    // painting, a blob Worker round-trip, progressive MJPEG-in-MP4
    // video (data URL), and honest canPlayType reporting. No network.
    fn browser_engine_demo(&mut self){
        self.stop_pending_images();
        self.cancel_hi5script(self.tab_index);
        self.reserve_script_slot();
        self.web_photo=None;
        crate::webpage::Page::cache_discard(self.tab_index);
        unsafe{(*ptr::addr_of_mut!(WEB_CACHE))[self.tab_index]=EMPTY_WEB;}
        crate::webpage::clear_header_policy();
        self.tab_csp[self.tab_index].clear();
        if let Some(nic)=&mut self.nic{nic.ws_close_all();nic.set_top(b"hi5:engine");}
        self.browser_settings=false;self.web_scroll=0;self.web_link_count=0;
        self.url.fill(0);self.url[..9].copy_from_slice(b"hi5:engine");self.url_len=9;
        self.source=self.url;self.source_len=self.url_len;
        // Tiny solid-colour PNG frames (stored zlib) as MP4 samples;
        // the image decoder sniffs content, so PNG samples in a
        // jpeg-labelled track still paint. 4x2, 6 frames, 3fps.
        fn png_frame(rgb:[u8;3])->alloc::vec::Vec<u8>{
            fn crc32(data:&[u8])->u32{
                let mut crc=0xffff_ffffu32;
                for &b in data{
                    crc^=b as u32;
                    for _ in 0..8{crc=if crc&1!=0{0xedb8_8320^(crc>>1)}else{crc>>1};}
                }
                !crc
            }
            fn chunk(out:&mut alloc::vec::Vec<u8>,kind:&[u8;4],body:&[u8]){
                out.extend_from_slice(&(body.len()as u32).to_be_bytes());
                out.extend_from_slice(kind);
                out.extend_from_slice(body);
                let mut crc_data=kind.to_vec();
                crc_data.extend_from_slice(body);
                out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
            }
            let (w,h)=(4u32,2u32);
            let mut raw=alloc::vec::Vec::new();
            for _ in 0..h{
                raw.push(0);
                for _ in 0..w{raw.extend_from_slice(&rgb);}
            }
            let mut idat=alloc::vec![0x78,0x01,0x01];
            idat.extend_from_slice(&(raw.len()as u16).to_le_bytes());
            idat.extend_from_slice(&(!(raw.len()as u16)).to_le_bytes());
            idat.extend_from_slice(&raw);
            let (mut a,mut b)=(1u32,0u32);
            for &byte in &raw{a=(a+byte as u32)%65521;b=(b+a)%65521;}
            idat.extend_from_slice(&((b<<16)|a).to_be_bytes());
            let mut out=alloc::vec![137,80,78,71,13,10,26,10];
            let mut ihdr=alloc::vec::Vec::new();
            ihdr.extend_from_slice(&w.to_be_bytes());
            ihdr.extend_from_slice(&h.to_be_bytes());
            ihdr.extend_from_slice(&[8,2,0,0,0]);
            chunk(&mut out,b"IHDR",&ihdr);
            chunk(&mut out,b"IDAT",&idat);
            chunk(&mut out,b"IEND",&[]);
            out
        }
        let frames:alloc::vec::Vec<alloc::vec::Vec<u8>>=
            [[220,40,40],[40,180,60],[40,80,220],[230,180,30],[160,60,200],[30,180,190]]
            .iter().map(|c|png_frame(*c)).collect();
        let refs:alloc::vec::Vec<&[u8]>=frames.iter().map(|f|f.as_slice()).collect();
        let mp4=crate::webmedia::build_mjpeg_mp4(&refs,4,2,3);
        let data_url=alloc::format!("data:video/mp4;base64,{}",
            crate::webpolicy::b64_encode(&mp4));
        let html=alloc::format!(r##"<html><head><title>Hi5Browser engine stages</title>
<style>body{{font-family:sans-serif;background:#f4f6f8;color:#18222c}}h1{{color:#0b4f8a}}</style></head>
<body><h1>Hi5Browser engine stages 7-10</h1>
<p>Canvas2D, Workers, media and policy checks running locally. No network needed.</p>
<canvas id="cv" width="480" height="240"></canvas>
<p id="worker">Worker: starting...</p>
<p id="media">Media: probing...</p>
<video id="vid" width="320" height="160" autoplay muted loop src="{data_url}"></video>
<script>
var cv=document.getElementById('cv'),x=cv.getContext('2d');
var g=x.createLinearGradient(0,0,480,240);
g.addColorStop(0,'#0b4f8a');g.addColorStop(1,'#19a7a0');
x.fillStyle=g;x.fillRect(0,0,480,240);
x.fillStyle='#ffffff';x.beginPath();x.arc(110,110,64,0,6.283);x.fill();
x.fillStyle='#e8a33d';x.beginPath();x.arc(110,110,40,0,6.283);x.fill();
x.strokeStyle='#ffffff';x.lineWidth=6;x.strokeRect(230,40,200,120);
x.fillStyle='#ffffff';x.font='bold 34px sans-serif';x.textAlign='center';
x.fillText('Canvas2D',330,112);
x.font='20px sans-serif';x.fillText('Hi5Browser stage 7',240,212);
var src='onmessage=function(e){{var n=e.data,total=0;for(var i=1;i<=n;i++)total+=i;postMessage(total);}};';
var w=new Worker(URL.createObjectURL(new Blob([src])));
w.onmessage=function(e){{
  document.getElementById('worker').textContent='Worker: sum 1..100 = '+e.data+' (stage 8)';
}};
w.onerror=function(){{
  document.getElementById('worker').textContent='Worker: failed';
}};
w.postMessage(100);
var v=document.getElementById('vid');
var m=document.getElementById('media');
m.textContent='Media: canPlayType avc1="'+v.canPlayType('video/mp4; codecs="avc1.640028"')+
  '" jpeg-mp4="'+v.canPlayType('video/mp4; codecs="jpeg"')+'" (stage 9, honest)';
v.addEventListener('loadedmetadata',function(){{
  m.textContent='Media: '+v.videoWidth+'x'+v.videoHeight+' duration '+v.duration+
    's, MJPEG frames playing (stage 9)';
}});
v.addEventListener('error',function(){{
  m.textContent='Media: error - see serial log';
}});
</script></body></html>"##);
        let bytes=html.as_bytes();
        self.web[..bytes.len()].copy_from_slice(bytes);self.web_len=bytes.len();
        self.web_ok=true;self.web_text=true;self.web_status=200;
        self.page.parse_at_width(bytes,b"hi5:engine",&[],self.win.w.saturating_sub(49));
        self.web_msg="Engine stages demo - canvas, worker, media";
        serial::line("H5K: BROWSER_ENGINE_DEMO");
        self.remember_page();self.tab_save();self.draw();
        if self.auto_script{self.dynamic_preview();}
    }
    fn browser_hi5script_demo(&mut self){
        self.stop_pending_images();
        self.cancel_hi5script(self.tab_index);
        let html=crate::webpage::HI5SCRIPT_DEMO_HTML;
        self.web_photo=None;self.live_js[self.tab_index]=None;
        crate::webpage::Page::cache_discard(self.tab_index);
        unsafe{(*ptr::addr_of_mut!(WEB_CACHE))[self.tab_index]=EMPTY_WEB;}
        self.browser_settings=false;self.web_scroll=0;self.web_link_count=0;
        self.url.fill(0);self.url[..10].copy_from_slice(b"hi5:script");self.url_len=10;
        self.source=self.url;self.source_len=self.url_len;
        self.web[..html.len()].copy_from_slice(html);self.web_len=html.len();
        self.web_ok=true;self.web_text=true;self.web_status=200;
        if !self.auto_script{
            self.page.parse(html);self.web_msg="JavaScript disabled - enable in Settings and reload";
        }else{match self.page.start_isolated_demo(&mut self.runtime){
            Ok(session)=>{self.hi5script[self.tab_index]=Some(session);self.web_msg="Starting isolated Hi5Script worker...";serial::line("H5K: HI5SCRIPT_BROWSER_WORKER_REQUEST");}
            Err(e)=>{self.page.parse(html);self.web_msg="Hi5Script fixture failed - static page retained";serial::line(&alloc::format!("H5K: HI5SCRIPT_BROWSER_LOCAL_FAILED={:?}",e));}
        }}
        self.remember_page();self.tab_save();self.draw();
    }
    fn browser_click_script(&mut self,id:&[u8])->bool{
        if self.is_hi5script_demo(){
            if id!=b"go"{return false;}
            if !self.auto_script{self.web_msg="JavaScript disabled - enable in Settings and reload";self.draw();return true;}
            let Some(mut session)=self.hi5script[self.tab_index].take()else{self.web_msg="Hi5Script session stopped - reload to restart";self.draw();return true;};
            if session.pending(){self.hi5script[self.tab_index]=Some(session);return true;}
            match session.click(&mut self.runtime){
                Ok(())=>{self.hi5script[self.tab_index]=Some(session);self.web_msg="Isolated Hi5Script callback pending";serial::line("H5K: HI5SCRIPT_BROWSER_WORKER_REQUEST");}
                Err(e)=>{session.cancel(&mut self.runtime);self.web_msg="Hi5Script event stopped - last valid page retained";serial::line(&alloc::format!("H5K: HI5SCRIPT_BROWSER_LOCAL_FAILED={:?}",e));}
            }
            self.draw();return true;
        }
        let Some(mut live)=self.live_js[self.tab_index].take()else{return false;};
        self.browser_busy_begin();let result=self.page.dispatch_click(&mut live,id);
        serial::metric("H5K: BROWSER_CLICK_RESULT=",match &result{Ok((h,c))=>(*h as u64)|((*c as u64)<<8),Err(_)=>0xff});let cancelled=self.browser_busy_end();
        if cancelled{self.web_msg="JavaScript stopped - static page retained";self.draw();return true;}
        match result{Ok((handled,changed))=>{self.live_js[self.tab_index]=Some(live);self.touch_script(self.tab_index);if handled{self.web_msg="JavaScript click event handled";serial::line("H5K: WEB_CORE_JS_CLICK");serial::metric("H5K: WEB_CORE_JS_CLICK_UPDATES=",changed as u64);self.draw();}handled},Err(e)=>{self.web_msg=e;serial::line("H5K: WEB_CORE_JS_EVENT_FAILED");self.draw();true}}
    }
    fn isolated_browser_tick(&mut self){
        // Drain replies without changing inactive cached pages or running the scheduler here.
        for i in 0..4{
            let failed=self.hi5script[i].as_mut().is_some_and(|s|s.collect(&mut self.runtime).is_err());
            if failed{self.cancel_hi5script(i);self.mark_static_tab(i);if i==self.tab_index&&self.is_hi5script_demo(){self.web_msg="Isolated Hi5Script stopped - reload to restart";}serial::line("H5K: HI5SCRIPT_BROWSER_WORKER_FAILED");}
        }
        if self.auth.stage!=0||self.power_menu||self.app!=Some(App::Browser)||self.minimized||self.browser_settings||self.drag.is_some()||self.resize.is_some()||self.motion.is_some()||self.mode_preview.is_some()||self.context.is_some()||self.menu||self.notifications||self.task_switch||!self.is_hi5script_demo(){return;}
        let i=self.tab_index;
        let Some(mut session)=self.hi5script[i].take()else{return;};
        let starting=self.page.count==2;
        match self.page.poll_isolated_demo(&mut self.runtime,&mut session){
            Ok(changed)=>{self.hi5script[i]=Some(session);if changed{self.web_msg="Isolated Hi5Script worker - click Go";serial::line(if starting{"H5K: HI5SCRIPT_BROWSER_PERSISTENT_READY"}else{"H5K: HI5SCRIPT_BROWSER_PERSISTENT_CLICK"});if let Some(n)=self.page.isolated_demo_count(){serial::metric("H5K: HI5SCRIPT_BROWSER_RENDERED_COUNT=",n);}self.draw();}},
            Err(e)=>{session.cancel(&mut self.runtime);self.web_msg="Isolated Hi5Script stopped - last valid page retained";serial::line(&alloc::format!("H5K: HI5SCRIPT_BROWSER_LOCAL_FAILED={:?}",e));self.draw();}
        }
    }
    fn browser_timer_tick(&mut self){
        if unsafe{*ptr::addr_of!(PENDING_CTRL_K)}&&self.app==Some(App::Browser)
            &&self.live_js[self.tab_index].is_some(){
            unsafe{*ptr::addr_of_mut!(PENDING_CTRL_K)=false;}
            if let Some((id,n))=self.page.first_button(){self.browser_click_script(&id[..n]);}
        }
        let now=p::ticks();
        if self.auth.stage!=0||self.power_menu||self.rmm.entering||self.app!=Some(App::Browser)||self.minimized||!self.web_ok||!self.web_text||self.browser_settings||self.drag.is_some()||self.resize.is_some()||self.motion.is_some()||self.mode_preview.is_some()||self.context.is_some()||self.menu||self.notifications||self.task_switch||self.shell_notice.is_some(){return;}
        let i=self.tab_index;
        // Process navigation outside the interpreter and outside busy callbacks.
        // A bounded same-origin subset; no credentials or cross-origin script navigation.
        if let Some(link)=self.live_js[i].as_mut().and_then(|v|v.take_navigation()){
            let base=&self.source[..self.source_len];let mut target=[0u8;crate::http::URL_CAP];
            if self.script_nav_depth<3{
                if let Some(n)=crate::http::resolve_url(base,&link.url[..link.len],&mut target).filter(|&n|crate::hi5webcore::same_origin(base,&target[..n])&&&target[..n]!=base){
                    self.script_nav_depth+=1;self.url=target;self.url_len=n;serial::line("H5K: WEB_CORE_JS_NAVIGATION");self.fetch_web_inner();return;
                }
            }
            serial::line("H5K: WEB_CORE_JS_NAVIGATION_BLOCKED");
        }
        if self.live_js[i].as_ref().is_some_and(|v|v.api_pending())
            ||self.nic.as_ref().is_some_and(|n|n.ws_count()>0)
            ||self.live_js[i].as_ref().is_some_and(|v|v.media_playing()){
            self.browser_api_tick();return;
        }if !self.live_js[i].as_ref().is_some_and(|v|v.timer_due(now)){return;}
        let Some(mut live)=self.live_js[i].take()else{return;};
        self.browser_busy_begin();let result=self.page.dispatch_timers(&mut live,now);let cancelled=self.browser_busy_end();
        if cancelled{self.web_msg="JavaScript timers stopped - static page retained";self.draw();return;}
        match result{Ok((ran,changed))=>{self.live_js[i]=Some(live);if ran>0{self.touch_script(i);serial::metric("H5K: WEB_CORE_JS_TIMER_CALLBACKS=",ran as u64);serial::metric("H5K: WEB_CORE_JS_TIMER_UPDATES=",changed as u64);}if changed>0{self.web_msg="JavaScript timer updated page";self.draw();}},Err(e)=>{self.web_msg=e;serial::line("H5K: WEB_CORE_JS_TIMER_FAILED");self.draw();}}
    }
    fn browser_api_tick(&mut self){
        let i=self.tab_index;let Some(mut live)=self.live_js[i].take()else{return;};
        // Busy span only when a fetch/worker/ws dispatch may block:
        // media-playing ticks run every frame and must not eat
        // address-bar keystrokes through browser_poll.
        let busy=live.channel_busy();
        if busy{self.browser_busy_begin();}
        let base=&self.source[..self.source_len];let nic=&mut self.nic;
        let base_owned=base.to_vec();let nic_cell=core::cell::RefCell::new(nic);
        let result=self.page.dispatch_api(&mut live,base,|req|{
            if browser_poll(){return None;}let mut nic_guard=nic_cell.borrow_mut();let nic=nic_guard.as_mut()?;let buffer=unsafe{&mut *ptr::addr_of_mut!(WEB_ASSET)};
            let mut hdrs:alloc::vec::Vec<(&[u8],&[u8])>=req.headers.iter().map(|(k,v)|(k.as_slice(),v.as_slice())).collect();
            if req.cors{hdrs.push((b"Origin".as_slice(),req.origin.as_slice()));}
            let (n,status,resp_hdrs)=nic.web_api(&base_owned,&req.url,&req.method,&req.body,&hdrs,req.creds,&req.origin,req.cors,buffer).ok()?;
            if n>65536{return None;}
            let mut out=alloc::vec::Vec::new();out.try_reserve_exact(n).ok()?;out.extend_from_slice(&buffer[..n]);
            Some((status,out,resp_hdrs))
        },|value|{
            if let Some(nic)=nic_cell.borrow_mut().as_mut(){nic.store_js_cookie(&base_owned,value);}
        });
        // Stage 8/9: workers, websockets and media share the API tick.
        let mut channel_changed=0usize;
        if !browser_poll(){
            let base2=self.source[..self.source_len].to_vec();
            let origin=crate::webpolicy::origin_of(&base2).unwrap_or_default().into_bytes();
            let nic_cell2=core::cell::RefCell::new(&mut self.nic);
            let fetch=|l:&crate::http::Link|->Option<alloc::vec::Vec<u8>>{
                if browser_poll(){return None;}
                let mut guard=nic_cell2.borrow_mut();
                let nic=guard.as_mut()?;
                let buffer=unsafe{&mut *ptr::addr_of_mut!(WEB_ASSET)};
                let (n,final_url,len,status,_)=nic.get_subresource(&l.url[..l.len],buffer).ok()?;
                if status!=200{return None;}
                if base2.starts_with(b"https://")&&!final_url[..len].starts_with(b"https://"){return None;}
                if n>4*1024*1024{return None;}
                let mut out=alloc::vec::Vec::new();
                out.try_reserve_exact(n).ok()?;
                out.extend_from_slice(&buffer[..n]);
                Some(out)
            };
            let ws=|cmd:crate::webpage::WsCmd|->crate::webpage::WsEvent{
                use crate::webpage::{WsCmd,WsEvent};
                let mut guard=nic_cell2.borrow_mut();
                let Some(nic)=guard.as_mut()else{return WsEvent::Error;};
                match cmd{
                    WsCmd::Connect{id,url,protocols}=>
                        match nic.ws_connect(id,&url,&protocols,&origin){
                            Some(proto)=>WsEvent::Open(proto),
                            None=>WsEvent::Error,
                        },
                    WsCmd::Send{id,data,binary}=>
                        if nic.ws_send(id,&data,binary){WsEvent::None}else{WsEvent::Error},
                    WsCmd::Close{id,code,reason}=>{
                        nic.ws_close(id,code,&reason);WsEvent::None
                    }
                    WsCmd::Poll{..}=>{
                        match nic.ws_poll(){
                            None=>WsEvent::None,
                            Some((id,1,data))=>{
                                let mut out=id.to_le_bytes().to_vec();
                                out.extend_from_slice(&data);
                                WsEvent::Message(out,false)
                            }
                            Some((id,2,data))=>{
                                let mut out=id.to_le_bytes().to_vec();
                                out.extend_from_slice(&data);
                                WsEvent::Message(out,true)
                            }
                            Some((id,_,data))=>{
                                let code=if data.len()>=2{u16::from_be_bytes([data[0],data[1]])}else{1006};
                                let mut reason=id.to_le_bytes().to_vec();
                                reason.extend_from_slice(if data.len()>2{&data[2..]}else{b""});
                                WsEvent::Close(code,reason)
                            }
                        }
                    }
                }
            };
            // Two closures share nic_cell2; dispatch_channels takes
            // them by value, so wrap in RefCell-shared adapters.
            let fetch_cell=core::cell::RefCell::new(fetch);
            let ws_cell=core::cell::RefCell::new(ws);
            let base3=base2.clone();
            channel_changed=self.page.media_autoload(&mut live,&base3,|l|fetch_cell.borrow_mut()(l));
            match self.page.dispatch_channels(&mut live,&base3,
                |l|fetch_cell.borrow_mut()(l),
                |cmd|ws_cell.borrow_mut()(cmd)){
                Ok(changed)=>channel_changed+=changed,
                Err(e)=>{serial::line("H5K: BROWSER_CHANNEL_FAILED");serial::line(e);}
            }
            channel_changed+=self.page.media_tick(&mut live);
        }
        let cancelled=busy&&self.browser_busy_end();if cancelled{self.web_msg="Website request stopped - static page retained";self.draw();return;}
        match result{Ok((ok,changed))=>{self.live_js[i]=Some(live);self.touch_script(i);serial::metric("H5K: WEB_CORE_API_RESULT=",ok as u64);serial::metric("H5K: WEB_CORE_API_UPDATES=",(changed+channel_changed)as u64);if changed+channel_changed>0{self.web_msg="Website API updated page";self.draw();}},Err(e)=>{self.web_msg=e;serial::line("H5K: WEB_CORE_API_FAILED");self.draw();}}
    }
    // Imported styles are processed before their importing sheet. Bound both depth and requests;
    // repeated/cyclic imports cannot run without limit. No credentials or HTTPS downgrade.
    fn load_stylesheet(nic:&mut Nic,l:&crate::http::Link,buffer:&mut[u8;MAX_RESPONSE],css:&mut[u8],used:&mut usize,sheets:&mut usize,attempted:&mut usize,viewport:usize,depth:usize,secure:bool){
        if browser_poll()||depth>3||*attempted>=48||*used>=css.len().saturating_sub(1){return;}
        *attempted+=1;
        let (bytes,final_url,len)=match nic.get_subresource(&l.url[..l.len],buffer){
            Ok((n,final_url,len,200,meta)) if (!secure||final_url[..len].starts_with(b"https://"))&&!meta.attachment&&matches!(meta.media,crate::http::Media::Css|crate::http::Media::Unknown)=>{
                match crate::http::decode_text(&buffer[..n],meta.charset,css.len().saturating_sub(*used+1)){Ok(bytes)=>(bytes,final_url,len),Err(_)=>{serial::line("H5K: BROWSER_STYLESHEET_ENCODING_OR_LIMIT");return;}}
            },Ok(_)=>{serial::line("H5K: BROWSER_STYLESHEET_STATUS_OR_MIME_REJECTED");return;},
            Err(e)=>{serial::line("H5K: BROWSER_STYLESHEET_REQUEST_FAILED");serial::line(e);return;}
        };
        Self::accept_stylesheet(nic,&bytes,&final_url[..len],buffer,css,used,sheets,attempted,viewport,depth,secure);
    }
    // Imports are processed before their importing sheet, then the sheet
    // itself is appended: cascade order is document order regardless of
    // the order parallel fetches completed in.
    fn accept_stylesheet(nic:&mut Nic,bytes:&[u8],final_url:&[u8],buffer:&mut[u8;MAX_RESPONSE],css:&mut[u8],used:&mut usize,sheets:&mut usize,attempted:&mut usize,viewport:usize,depth:usize,secure:bool){
        for child in crate::webpage::stylesheet_imports(bytes,final_url,viewport){
            if browser_poll(){return;}Self::load_stylesheet(nic,&child,buffer,css,used,sheets,attempted,viewport,depth+1,secure);
        }
        if bytes.len()<css.len().saturating_sub(*used){css[*used..*used+bytes.len()].copy_from_slice(bytes);*used+=bytes.len();css[*used]=b'\n';*used+=1;*sheets+=1;serial::line("H5K: BROWSER_STYLESHEET_ACCEPTED");}
        else{serial::line("H5K: BROWSER_STYLESHEET_ENCODING_OR_LIMIT");}
    }
    // M2b stage 3b: top-level stylesheets fetch in parallel (priority 0,
    // per-host cap 2, per-connection TLS contexts); results are applied
    // in document order. @import children still load through the
    // sequential path once their parent sheet is known.
    fn load_stylesheets_parallel(nic:&mut Nic,links:&[crate::http::Link],buffer:&mut[u8;MAX_RESPONSE],css:&mut[u8],used:&mut usize,sheets:&mut usize,attempted:&mut usize,viewport:usize,secure:bool){
        let mut jobs:alloc::vec::Vec<crate::net::ParJob>=alloc::vec::Vec::new();
        for l in links{
            if *attempted>=48{break;}
            *attempted+=1;
            jobs.push(crate::net::ParJob{url:l.url[..l.len].to_vec(),prio:0,kind:1,base:alloc::vec::Vec::new(),result:None});
        }
        serial::metric("H5K: BROWSER_CSS_PARALLEL_JOBS=",jobs.len()as u64);
        nic.get_parallel(&mut jobs);
        for job in jobs{
            if browser_poll(){return;}
            match job.result{
                Some(Ok(out)) if out.status==200&&(!secure||out.final_url.starts_with(b"https://"))&&!out.meta.attachment&&matches!(out.meta.media,crate::http::Media::Css|crate::http::Media::Unknown)=>{
                    match crate::http::decode_text(&out.body,out.meta.charset,css.len().saturating_sub(*used+1)){
                        Ok(bytes)=>Self::accept_stylesheet(nic,&bytes,&out.final_url,buffer,css,used,sheets,attempted,viewport,0,secure),
                        Err(_)=>serial::line("H5K: BROWSER_STYLESHEET_ENCODING_OR_LIMIT"),
                    }
                },
                Some(Ok(_))=>serial::line("H5K: BROWSER_STYLESHEET_STATUS_OR_MIME_REJECTED"),
                Some(Err(e))=>{serial::line("H5K: BROWSER_STYLESHEET_REQUEST_FAILED");serial::line(e);},
                None=>{},
            }
        }
    }
    fn load_page_image(&mut self,i:usize)->bool{
        // Inline SVG slots are rasterised at parse time and carry no URL.
        if self.page.image_urls[i].len==0{return false;}
        self.browser_busy_begin();
        {
            let nic=self.nic.as_mut().unwrap();
            let buffer=unsafe{&mut *ptr::addr_of_mut!(WEB_ASSET)};
            let l=self.page.image_urls[i];
            if let Ok((n,final_url,len,status,_))=nic.get_subresource(&l.url[..l.len],buffer){if status==200&&(!self.source[..self.source_len].starts_with(b"https://")||final_url[..len].starts_with(b"https://")){self.page.load_image(i,&buffer[..n]);}}
        }
        self.browser_busy_end()
    }
    // M2b stage 3b: fetch a batch of page images in parallel (priority 2,
    // per-host cap 2) and decode them in document order. Returns true if
    // Esc cancelled the batch; scroll keys recorded during the batch are
    // applied by browser_busy_end as with single-image fetches.
    fn load_page_images_batch(&mut self,first:usize,count:usize)->bool{
        let mut indices:alloc::vec::Vec<usize>=alloc::vec::Vec::new();
        let mut jobs:alloc::vec::Vec<crate::net::ParJob>=alloc::vec::Vec::new();
        for i in first..first+count{
            if self.page.image_urls[i].len==0{continue;}
            let l=self.page.image_urls[i];
            indices.push(i);
            jobs.push(crate::net::ParJob{url:l.url[..l.len].to_vec(),prio:2,kind:1,base:alloc::vec::Vec::new(),result:None});
        }
        if jobs.len()<=1{
            // Single image: sequential path keeps pooled-connection reuse.
            return if indices.is_empty(){false}else{self.load_page_image(indices[0])};
        }
        self.browser_busy_begin();
        {
            let nic=self.nic.as_mut().unwrap();
            nic.get_parallel(&mut jobs);
        }
        let secure=self.source[..self.source_len].starts_with(b"https://");
        for (job,i) in jobs.into_iter().zip(indices){
            if let Some(Ok(out))=job.result{
                if out.status==200&&(!secure||out.final_url.starts_with(b"https://")){
                    self.page.load_image(i,&out.body);
                }
            }
        }
        self.browser_busy_end()
    }
    fn stop_pending_images(&mut self){self.image_queue_active=false;if self.pending_js.take().is_some(){self.web_msg="JavaScript stopped - static page retained";serial::line("H5K: BROWSER_JS_QUEUE_CANCELLED");}self.deferred_graphics=None;if self.pending_images.take().is_some(){self.web_msg="Graphics stopped - partial page retained";serial::line("H5K: BROWSER_IMAGE_QUEUE_CANCELLED");}}
    fn finish_image_stage(&mut self,start:u64,image_ticks:u64,status:&'static str,cancelled:bool){
        serial::metric("H5K: BROWSER_NATIVE_IMAGE_TICKS=",image_ticks);
        self.web_msg=if cancelled{"Graphics stopped - partial page retained"}else{status};
        if !cancelled{self.web_document_diagnostics();}
        serial::metric("H5K: BROWSER_IMAGES_LOADED=",self.page.loaded_images as u64);
        serial::metric("H5K: BROWSER_NATIVE_TOTAL_ASSET_TICKS=",p::ticks().saturating_sub(start));
        serial::metric("H5K: BROWSER_KERNEL_HEAP_USED_BYTES=",crate::heap::used_bytes()as u64);
        serial::metric("H5K: BROWSER_KERNEL_HEAP_PEAK_BYTES=",crate::heap::peak_bytes()as u64);self.draw();
    }
    fn browser_image_tick(&mut self){
        if self.pending_images.is_none()||self.auth.stage!=0||self.power_menu||self.rmm.entering||self.app!=Some(App::Browser)||self.minimized||!self.web_ok||!self.web_text||self.browser_settings||self.drag.is_some()||self.resize.is_some()||self.motion.is_some()||self.mode_preview.is_some()||self.context.is_some()||self.menu||self.notifications||self.task_switch||self.shell_notice.is_some(){return;}
        let now=p::ticks();if self.pending_images.as_ref().is_some_and(|q|now<q.next_tick){return;}
        let Some(mut q)=self.pending_images.take()else{return;};
        if q.next>=q.end||q.end!=self.page.image_count||self.nic.is_none(){self.image_stage_done(q.start,q.image_ticks,q.status,true);return;}
        let t=p::ticks();let batch=(q.end-q.next).min(4);let stopped=self.load_page_images_batch(q.next,batch);q.image_ticks=q.image_ticks.saturating_add(p::ticks().saturating_sub(t));q.next+=batch;
        self.draw();serial::metric("H5K: BROWSER_NATIVE_PAINT_IMAGES=",self.page.loaded_images as u64);
        if stopped||q.next==q.end{serial::line(if stopped{"H5K: BROWSER_IMAGE_QUEUE_CANCELLED"}else{"H5K: BROWSER_IMAGE_QUEUE_COMPLETE"});self.image_stage_done(q.start,q.image_ticks,q.status,stopped);}
        else{q.next_tick=p::ticks();self.pending_images=Some(q);}
    }
    fn load_graphics(&mut self){self.load_graphics_staged(false);}
    fn load_graphics_staged(&mut self,run_script:bool){
        self.stop_pending_images();
        if self.is_hi5script_demo()||!self.web_ok||!self.web_text||self.web_status!=200||self.nic.is_none(){return;}
        self.live_js[self.tab_index]=None;
        let start=crate::platform::ticks();
        let(mut used,mut sheets)=(0usize,0usize);
        self.web_msg="Loading stylesheets - Esc to stop";self.draw();self.browser_busy_begin();
        {
            let nic=self.nic.as_mut().unwrap();
            let buffer=unsafe{&mut *ptr::addr_of_mut!(WEB_ASSET)};let mut extra=alloc::vec::Vec::new();let css_cap=if crate::heap::capacity()>=512*1024*1024{8*1024*1024}else if crate::heap::capacity()>=128*1024*1024{4*1024*1024}else{0};let css:&mut[u8]=if css_cap>0&&extra.try_reserve_exact(css_cap).is_ok(){extra.resize(css_cap,0u8);&mut extra[..]}else{unsafe{&mut *ptr::addr_of_mut!(WEB_CSS)}};
            let mut attempted=0usize;let viewport=self.win.w.saturating_sub(49);
            let secure=self.source[..self.source_len].starts_with(b"https://");
            if self.page.stylesheet_count>1{
                let links=self.page.stylesheets[..self.page.stylesheet_count].to_vec();
                Self::load_stylesheets_parallel(nic,&links,buffer,css,&mut used,&mut sheets,&mut attempted,viewport,secure);
            }else{
                for i in 0..self.page.stylesheet_count{if browser_poll(){break;}let l=self.page.stylesheets[i];Self::load_stylesheet(nic,&l,buffer,css,&mut used,&mut sheets,&mut attempted,viewport,0,secure);}
            }
            // Stage 6 @font-face: fetch declared faces (WOFF/TTF/OTF glyf)
            // before the CSS reparse so font-family resolves to loaded
            // faces. WOFF2-only faces are skipped at extraction.
            crate::webfont::clear();
            let mut decls=crate::webfont::font_faces(&css[..used],&self.source[..self.source_len]);
            for d in crate::webfont::font_faces(&self.web[..self.web_len],&self.source[..self.source_len]){
                if decls.len()<crate::webfont::MAX_FACES&&!decls.iter().any(|x|x.family.eq_ignore_ascii_case(&d.family)&&x.bold==d.bold&&x.italic==d.italic){decls.push(d);}
            }
            serial::metric("H5K: BROWSER_FONT_FACES_DECLARED=",decls.len()as u64);
            for decl in &decls{
                if browser_poll(){break;}
                // Stage 10: font-src + mixed content gate.
                let font_url={
                    let pol=crate::webpage::policies();
                    let base=&self.source[..self.source_len];
                    let target=&decl.url.url[..decl.url.len];
                    match crate::webpolicy::mixed_content(base,target,crate::webpolicy::Dest::Font,&pol){
                        crate::webpolicy::Mixed::Block=>None,
                        crate::webpolicy::Mixed::Upgrade=>crate::webpolicy::upgraded(target),
                        crate::webpolicy::Mixed::Allow=>Some(target.to_vec()),
                    }.filter(|t|crate::webpolicy::allows_all(&pol,crate::webpolicy::Dest::Font,base,t,None))
                };
                let Some(font_url)=font_url else{
                    serial::line("H5K: BROWSER_CSP_BLOCKED");continue;
                };
                if let Ok((n,final_url,len,status,_))=nic.get_subresource(&font_url,buffer){
                    if status==200&&(!secure||final_url[..len].starts_with(b"https://")){
                        crate::webfont::register(decl,&buffer[..n]);
                    }
                }
            }
            serial::metric("H5K: BROWSER_FONT_FACES_LOADED=",crate::webfont::loaded_count()as u64);
            serial::metric("H5K: BROWSER_GRAPHICS_STACK_HEADROOM=",crate::cpu::stack_headroom()as u64);serial::line("H5K: BROWSER_EXTERNAL_CSS_PARSE_BEGIN");
            self.page.parse_at_width(&self.web[..self.web_len],&self.source[..self.source_len],&css[..used],viewport);serial::line("H5K: BROWSER_EXTERNAL_CSS_PARSE_END");
        }
        let cancelled=self.browser_busy_end();
        self.web_scroll=0;
        self.web_msg=if cancelled{"Graphics stopped - partial page retained"}else if run_script{"Styles applied - loading page scripts"}else{"Styles applied - loading images"};
        serial::metric("H5K: BROWSER_STYLESHEETS_DECLARED=",self.page.stylesheet_count as u64);serial::metric("H5K: BROWSER_CSS_RULES_ACCEPTED=",self.page.css_rules as u64);serial::metric("H5K: BROWSER_CSS_BYTES=",used as u64);serial::metric("H5K: BROWSER_STYLESHEETS_LOADED=",sheets as u64);serial::metric("H5K: BROWSER_STYLE_BLOCKS=",self.page.styled as u64);
        serial::metric("H5K: BROWSER_DIAG_DROPPED_SELECTOR=",self.page.diag_dropped_selector as u64);
        serial::metric("H5K: BROWSER_DIAG_DROPPED_AT_RULE=",self.page.diag_dropped_at as u64);
        serial::metric("H5K: BROWSER_DIAG_DROPPED_DECL=",self.page.diag_dropped_decl as u64);
        serial::metric("H5K: BROWSER_DIAG_HIDDEN_DROPPED=",self.page.diag_hidden_dropped as u64);
        serial::metric("H5K: BROWSER_DIAG_FIRST_HEADING=",self.page.diag_first_heading.min(self.page.count) as u64);
        serial::metric("H5K: BROWSER_DIAG_LAYOUT_BLOCKS=",self.page.count as u64);
        serial::metric("H5K: BROWSER_DIAG_TOTAL_ROWS=",self.page.rows(self.win.w.saturating_sub(49)) as u64);
        serial::metric("H5K: BROWSER_DIAG_VIEWPORT_W=",self.win.w.saturating_sub(49) as u64);
        serial::metric("H5K: BROWSER_DIAG_DRAW_W=",self.win.w.saturating_sub(49) as u64);
        serial::metric("H5K: BROWSER_DIAG_CONTENT_H=",self.win.h.saturating_sub(213) as u64);
        let (diag_images,diag_first_image)=self.page.diag_image_stats();
        serial::metric("H5K: BROWSER_DIAG_IMAGE_BLOCKS=",diag_images as u64);
        serial::metric("H5K: BROWSER_DIAG_FIRST_IMAGE=",diag_first_image as u64);
        for i in 0..8{serial::metric(match i{0=>"H5K: BROWSER_DIAG_BLOCK0=",1=>"H5K: BROWSER_DIAG_BLOCK1=",2=>"H5K: BROWSER_DIAG_BLOCK2=",3=>"H5K: BROWSER_DIAG_BLOCK3=",4=>"H5K: BROWSER_DIAG_BLOCK4=",5=>"H5K: BROWSER_DIAG_BLOCK5=",6=>"H5K: BROWSER_DIAG_BLOCK6=",_=>"H5K: BROWSER_DIAG_BLOCK7="},self.page.diag_block(i));}
        serial::metric("H5K: BROWSER_DIAG_RULE_CAP_DROPPED=",self.page.diag_rule_cap_dropped as u64);
        let (diag_basis,diag_spans,diag_multi,diag_max_cells,diag_tall)=self.page.diag_layout_stats(self.win.w.saturating_sub(49));
        serial::metric("H5K: BROWSER_DIAG_BASIS_BLOCKS=",diag_basis as u64);
        serial::metric("H5K: BROWSER_DIAG_SPAN_BLOCKS=",diag_spans as u64);
        serial::metric("H5K: BROWSER_DIAG_MULTI_ROWS=",diag_multi as u64);
        serial::metric("H5K: BROWSER_DIAG_MAX_CELLS=",diag_max_cells as u64);
        serial::metric("H5K: BROWSER_DIAG_TALL_REJECTS=",diag_tall);
        if self.browser_diagnostics{self.page.geometry_dump(self.win.w.saturating_sub(49));}
        self.draw();
        if cancelled{return;}
        serial::line("H5K: BROWSER_NATIVE_PAINT_CSS");serial::metric("H5K: BROWSER_NATIVE_CSS_TICKS=",crate::platform::ticks().saturating_sub(start));
        // For a script-heavy document show a bounded initial image batch
        // before JS downloads/execution. Preserve the legacy script-first path
        // for small pages, and never repeat an already attempted resource.
        let early=if run_script&&(self.page.scripts>=8||self.page.has_video_blocks()){self.page.image_count.min(12)}else{0};
        let mut image_ticks=0u64;
        if early>0{
            self.web_msg="Loading initial images - Esc to stop";self.draw();
            let t=crate::platform::ticks();
            let mut i=0;
            while i<early{
                let batch=(early-i).min(4);
                if self.load_page_images_batch(i,batch){self.web_msg="Graphics stopped - partial page retained";self.draw();return;}
                i+=batch;
                self.draw();serial::metric("H5K: BROWSER_NATIVE_EARLY_IMAGE_PAINT=",self.page.loaded_images as u64);
            }
            image_ticks=crate::platform::ticks().saturating_sub(t);
            serial::metric("H5K: BROWSER_NATIVE_EARLY_IMAGE_TICKS=",image_ticks);
        }
        if run_script&&self.page.scripts>0{
            serial::line(if early==0{"H5K: BROWSER_NATIVE_SCRIPT_BEFORE_IMAGES"}else{"H5K: BROWSER_NATIVE_SCRIPT_AFTER_EARLY_IMAGES"});
            self.dynamic_preview();
            if self.web_msg=="JavaScript stopped - static page retained"{return;}
            if self.pending_js.is_some(){self.deferred_graphics=Some((early,start,image_ticks,false));return;}
        }
        let script_status=if run_script&&self.page.scripts>0{self.web_msg}else{"Graphics pass complete - limited CSS and images"};
        self.start_remaining_images(early,start,image_ticks,script_status,false);
    }
    // Image stage finished: resume deferred scripts if they were waiting on
    // it, otherwise close out the graphics pass.
    fn image_stage_done(&mut self,start:u64,image_ticks:u64,status:&'static str,cancelled:bool){self.image_queue_active=false;
        if self.pending_js.is_some(){
            if let Some((early,_,_,false))=self.deferred_graphics{
                self.deferred_graphics=Some((early,start,image_ticks,true));
                if let Some(pending)=&mut self.pending_js{pending.work.resume_after_images();}
                serial::line("H5K: BROWSER_JS_DEFERRED_RESUMED");
                self.web_msg="Loading deferred scripts - Esc to stop";self.draw();return;
            }
        }
        self.finish_image_stage(start,image_ticks,status,cancelled);
    }
    fn start_remaining_images(&mut self,early:usize,start:u64,mut image_ticks:u64,script_status:&'static str,queue_always:bool){
        // Cooperative active-document queue: the existing NIC remains synchronous
        // per request, but each resource returns to the desktop scheduler.
        // No artificial delay between queued images.
        if (early>0||queue_always)&&self.page.image_count>early{
            self.pending_images=Some(PendingImages{next:early,end:self.page.image_count,start,image_ticks,next_tick:p::ticks(),status:script_status});self.image_queue_active=true;
            self.web_msg="Loading remaining images - Esc to stop";self.draw();
            serial::line("H5K: BROWSER_NATIVE_IMAGES_BEGIN");serial::metric("H5K: BROWSER_IMAGE_QUEUE_PENDING=",(self.page.image_count-early)as u64);return;
        }
        if queue_always{
            // Nothing left to load: deferred scripts resume immediately.
            self.image_stage_done(start,image_ticks,script_status,false);return;
        }
        let mut cancelled=false;
        if self.page.image_count>0{
            self.web_msg="Loading images progressively - Esc to stop";self.draw();
            serial::line("H5K: BROWSER_NATIVE_IMAGES_BEGIN");
            // Parallel batches of four; repaint between batches, preserve
            // TLS verification and Esc cancellation.
            let t=crate::platform::ticks();
            let mut i=early;
            while i<self.page.image_count{
                let batch=(self.page.image_count-i).min(4);
                cancelled=self.load_page_images_batch(i,batch);
                i+=batch;
                self.draw();serial::metric("H5K: BROWSER_NATIVE_PAINT_IMAGES=",self.page.loaded_images as u64);
                if cancelled{break;}
            }
            image_ticks=image_ticks.saturating_add(crate::platform::ticks().saturating_sub(t));
        }
        self.image_stage_done(start,image_ticks,script_status,cancelled);
    }
    fn tab_save(&mut self){self.tabs[self.tab_index]=crate::http::Link{url:self.url,len:self.url_len};unsafe{(*ptr::addr_of_mut!(TAB_HISTORIES))[self.tab_index]=BrowserHistory{links:self.history,len:self.history_len,pos:self.history_pos};}}
    fn tab_cache_save(&mut self){self.stop_pending_images();let i=self.tab_index;unsafe{(*ptr::addr_of_mut!(WEB_CACHE))[i]=EMPTY_WEB;}if !self.web_ok||!self.web_text||self.web_len>CACHE_CAP||self.source_len==0{crate::webpage::Page::cache_discard(i);self.cancel_hi5script(i);self.live_js[i]=None;self.live_used[i]=0;return;}self.page.cache_save(i);unsafe{ptr::copy_nonoverlapping(self.web.as_ptr(),ptr::addr_of_mut!(WEB_CACHE_BYTES).cast::<[u8;CACHE_CAP]>().add(i).cast::<u8>(),self.web_len);(*ptr::addr_of_mut!(WEB_CACHE))[i]=CachedWeb{valid:true,len:self.web_len,source:crate::http::Link{url:self.source,len:self.source_len},status:self.web_status,links:self.web_links,link_count:self.web_link_count,scroll:self.web_scroll,msg:self.web_msg};}}
    fn tab_cache_load(&mut self)->bool{let i=self.tab_index;
        crate::webpage::clear_header_policy();
        for v in self.tab_csp[i].clone(){crate::webpage::add_header_policy(&v);}
        if let Some(nic)=&mut self.nic{nic.ws_close_all();nic.set_top(&self.tabs[i].url[..self.tabs[i].len]);}let c=unsafe{(*ptr::addr_of!(WEB_CACHE))[i]};let t=self.tabs[i];if !c.valid||t.url[..t.len]!=c.source.url[..c.source.len]{self.cancel_hi5script(i);self.live_js[i]=None;self.live_used[i]=0;return false;}if !self.page.cache_load(i){unsafe{(*ptr::addr_of_mut!(WEB_CACHE))[i]=EMPTY_WEB;}self.cancel_hi5script(i);self.live_js[i]=None;self.live_used[i]=0;return false;}self.page.form_focus=false;unsafe{ptr::copy_nonoverlapping(ptr::addr_of!(WEB_CACHE_BYTES).cast::<[u8;CACHE_CAP]>().add(i).cast::<u8>(),self.web.as_mut_ptr(),c.len);}self.web_len=c.len;self.web_ok=true;self.web_text=true;self.source=c.source.url;self.source_len=c.source.len;self.url=c.source.url;self.url_len=c.source.len;self.web_status=c.status;self.web_links=c.links;self.web_link_count=c.link_count;self.web_scroll=c.scroll;self.web_msg=c.msg;if self.is_hi5script_demo()&&self.hi5script[i].is_none(){self.web_msg="Hi5Script session stopped - reload to restart";}if self.live_js[i].is_some(){self.touch_script(i);serial::metric("H5K: WEB_CORE_JS_TAB_RESTORED=",i as u64);}serial::line("H5K: BROWSER_TAB_CACHE_RESTORED");if self.is_hi5script_demo(){if let Some(n)=self.page.isolated_demo_count(){serial::metric("H5K: HI5SCRIPT_BROWSER_RESTORED_COUNT=",n);}}self.draw();true}
    fn tab_switch(&mut self,i:usize){if i>=self.tab_count||i==self.tab_index{return;}if self.web_ok{self.url=self.source;self.url_len=self.source_len;}self.tab_save();self.tab_cache_save();self.tab_index=i;self.tab_open();}
    fn tab_width(&self)->usize{(self.win.w.saturating_sub(96)/self.tab_count.max(1)).clamp(65,180)}
    fn browser_settings_toggle(&mut self){self.browser_settings=!self.browser_settings;self.page.form_focus=false;serial::line(if self.browser_settings{"H5K: BROWSER_SETTINGS_OPEN"}else{"H5K: BROWSER_SETTINGS_CLOSED"});self.draw();}
    fn browser_google(&mut self){let u=b"https://www.google.com/";self.url[..u.len()].copy_from_slice(u);self.url_len=u.len();self.browser_settings=false;self.fetch_web();}
    fn browser_home(&mut self){self.stop_pending_images();self.cancel_hi5script(self.tab_index);self.web_photo=None;crate::webpage::Page::cache_discard(self.tab_index);self.live_js[self.tab_index]=None;self.browser_settings=false;self.page.clear();self.url_len=0;self.source_len=0;self.web_len=0;self.web_ok=false;self.web_text=false;self.web_status=0;self.web_link_count=0;self.web_scroll=0;self.web_msg="Hi5 workspace - enter address or choose a shortcut";unsafe{(*ptr::addr_of_mut!(WEB_CACHE))[self.tab_index]=EMPTY_WEB;}self.tab_save();serial::line("H5K: HI5_BROWSER_WORKSPACE_HOME");self.draw();}
    fn browser_central(&mut self){let u=b"https://hi5central.com/";self.url[..u.len()].copy_from_slice(u);self.url_len=u.len();self.fetch_web();}
    fn persist_browser_settings(&self){let flags=self.auto_graphics as u8|((self.browser_diagnostics as u8)<<1)|((!self.auto_script as u8)<<2)|((!self.auto_graphics as u8)<<3)|((!self.adblock as u8)<<4);if self.store.save_browser_settings(flags){serial::line("H5K: BROWSER_SETTINGS_SAVED");}}
    fn browser_toggle(&mut self,i:usize){match i{0=>{self.auto_graphics=!self.auto_graphics;serial::metric("H5K: BROWSER_AUTO_GRAPHICS=",self.auto_graphics as u64);self.persist_browser_settings();},1=>{self.auto_script=!self.auto_script;if !self.auto_script{self.clear_browser_scripts();}serial::metric("H5K: BROWSER_AUTO_SCRIPT=",self.auto_script as u64);self.persist_browser_settings();},2=>{self.browser_diagnostics=!self.browser_diagnostics;serial::metric("H5K: BROWSER_DIAGNOSTICS=",self.browser_diagnostics as u64);self.persist_browser_settings();},3=>{self.adblock=!self.adblock;if let Some(nic)=&mut self.nic{nic.adblock=self.adblock;}serial::metric("H5K: BROWSER_ADBLOCK=",self.adblock as u64);self.persist_browser_settings();},_=>{}}self.draw();}
    fn tab_open(&mut self){self.web_photo=None;self.browser_settings=false;let h=unsafe{(*ptr::addr_of!(TAB_HISTORIES))[self.tab_index]};self.history=h.links;self.history_len=h.len;self.history_pos=h.pos;self.page.form_focus=false;if self.tab_cache_load(){}else if self.tabs[self.tab_index].len>0{let t=self.tabs[self.tab_index];self.url=t.url;self.url_len=t.len;self.history_replay=true;self.fetch_web();self.history_replay=false;}else{self.url_len=0;self.web_ok=false;self.web_len=0;self.web_status=0;self.web_text=false;self.web_link_count=0;self.page.clear();self.web_msg="New tab - enter address";self.draw();}serial::metric("H5K: BROWSER_TAB_COUNT=",self.tab_count as u64);serial::metric("H5K: BROWSER_TAB_ACTIVE=",self.tab_index as u64);}
    fn tab_new(&mut self){if self.tab_count==4{return;}if self.web_ok{self.url=self.source;self.url_len=self.source_len;}self.tab_save();self.tab_cache_save();self.tab_index=self.tab_count;self.tab_count+=1;crate::webpage::Page::cache_discard(self.tab_index);self.cancel_hi5script(self.tab_index);self.live_js[self.tab_index]=None;self.live_used[self.tab_index]=0;self.tabs[self.tab_index]=crate::http::EMPTY_LINK;unsafe{(*ptr::addr_of_mut!(TAB_HISTORIES))[self.tab_index]=EMPTY_HISTORY;(*ptr::addr_of_mut!(WEB_CACHE))[self.tab_index]=EMPTY_WEB;}self.tab_open();}
    fn tab_next(&mut self){if self.tab_count<2{return;}self.tab_switch((self.tab_index+1)%self.tab_count);}
    fn tab_close(&mut self){self.tab_close_at(self.tab_index);}
    fn tab_close_at(&mut self,index:usize){if self.tab_count<=1||index>=self.tab_count{return;}self.tab_save();self.tab_cache_save();let active=self.tab_index;self.cancel_hi5script(index);self.live_js[index]=None;self.live_used[index]=0;let histories=unsafe{&mut *ptr::addr_of_mut!(TAB_HISTORIES)};for i in index..self.tab_count-1{let session=self.hi5script[i+1].take();self.hi5script[i]=session;let moved=self.live_js[i+1].take();self.live_js[i]=moved;self.live_used[i]=self.live_used[i+1];self.tabs[i]=self.tabs[i+1];self.tab_csp[i]=core::mem::take(&mut self.tab_csp[i+1]);histories[i]=histories[i+1];crate::webpage::Page::cache_move(i+1,i);unsafe{(*ptr::addr_of_mut!(WEB_CACHE))[i]=(*ptr::addr_of!(WEB_CACHE))[i+1];ptr::copy_nonoverlapping(ptr::addr_of!(WEB_CACHE_BYTES).cast::<[u8;CACHE_CAP]>().add(i+1),ptr::addr_of_mut!(WEB_CACHE_BYTES).cast::<[u8;CACHE_CAP]>().add(i),1);}}self.tab_count-=1;crate::webpage::Page::cache_discard(self.tab_count);self.cancel_hi5script(self.tab_count);self.live_js[self.tab_count]=None;self.live_used[self.tab_count]=0;self.tabs[self.tab_count]=crate::http::EMPTY_LINK;histories[self.tab_count]=EMPTY_HISTORY;unsafe{(*ptr::addr_of_mut!(WEB_CACHE))[self.tab_count]=EMPTY_WEB;}self.tab_index=if index<active{active-1}else{active.min(self.tab_count-1)};if index==active{self.tab_open();}else{serial::metric("H5K: BROWSER_TAB_COUNT=",self.tab_count as u64);self.draw();}}
    fn submit_form(&mut self){
        if self.page.form.post{
            let action=self.page.form.action;let body=self.page.form.body();
            if action.len==0{self.web_msg="Unsupported form";self.draw();return;}
            self.page.form_focus=false;self.url=action.url;self.url_len=action.len;
            serial::line("H5K: WEB_CORE_FORM_POST_SUBMITTED");
            self.pending_post=Some(body);self.fetch_web();return;
        }
        let Some(l)=self.page.form.target()else{self.web_msg="Search URL too long or unsupported form";self.draw();return;};self.page.form_focus=false;self.url=l.url;self.url_len=l.len;serial::line("H5K: WEB_CORE_FORM_SUBMITTED");self.fetch_web();
    }
    fn fetch_web(&mut self){self.script_nav_depth=0;self.fetch_web_inner();}
    fn fetch_web_inner(&mut self){
        self.stop_pending_images();
        if &self.url[..self.url_len]==b"hi5:script"{self.browser_hi5script_demo();return;}
        if &self.url[..self.url_len]==b"hi5:bench"{self.browser_engine_benchmark();return;}
        if self.url[..self.url_len].trim_ascii()==b"hi5:engine"{self.browser_engine_demo();return;}
        self.cancel_hi5script(self.tab_index);self.web_photo=None;
        crate::webpage::Page::cache_discard(self.tab_index);self.page.clear();self.live_js[self.tab_index]=None;
        // Native renderer remains active until the advanced backend is actually linked and qualified.
        debug_assert!(crate::browser_engine::select(crate::browser_engine::Request::Automatic)==crate::browser_engine::Engine::Native);
        self.browser_settings=false;unsafe{(*ptr::addr_of_mut!(WEB_CACHE))[self.tab_index]=EMPTY_WEB;}self.web_ok=false;self.web_len=0;self.web_status=0;self.web_text=false;self.web_link_count=0;self.web_msg="Connecting - Esc to stop";self.draw();
        if self.url_len==0{self.web_msg="Enter a website or search term";self.draw();return;}
        let raw=&self.url[..self.url_len];if let Some(query)=raw.strip_prefix(b"images "){let mut form=crate::hi5webcore::Form::new();let prefix=b"https://www.google.com/search";form.action.url[..prefix.len()].copy_from_slice(prefix);form.action.len=prefix.len();form.name[0]=b'q';form.name_len=1;form.ready=true;if query.is_empty()||query.len()>form.value.len(){self.web_msg="Enter images followed by a search term";self.draw();return;}for &v in query{form.input(v);}let Some(mut l)=form.target()else{self.web_msg="Image search URL too long";self.draw();return;};let suffix=b"&tbm=isch";if l.len+suffix.len()>l.url.len(){self.web_msg="Image search URL too long";self.draw();return;}l.url[l.len..l.len+suffix.len()].copy_from_slice(suffix);l.len+=suffix.len();self.url=l.url;self.url_len=l.len;serial::line("H5K: BROWSER_GOOGLE_IMAGES_REQUEST");}
        let raw=&self.url[..self.url_len];if !raw.starts_with(b"http://")&&!raw.starts_with(b"https://")&&(raw.contains(&b' ')||(!raw.contains(&b'.')&&!raw.contains(&b'/')&&!raw.contains(&b':'))){
            let mut form=crate::hi5webcore::Form::new();let prefix=b"https://www.google.com/search";form.action.url[..prefix.len()].copy_from_slice(prefix);form.action.len=prefix.len();form.name[0]=b'q';form.name_len=1;form.ready=true;if raw.len()>form.value.len(){self.web_msg="Search text too long";self.draw();return;}for &v in raw{form.input(v);}let Some(l)=form.target()else{self.web_msg="Encoded search URL too long";self.draw();return;};self.url=l.url;self.url_len=l.len;
        }
        if !self.url[..self.url_len].starts_with(b"http://")&&!self.url[..self.url_len].starts_with(b"https://")&&self.url_len+8<=self.url.len(){self.url.copy_within(..self.url_len,8);self.url[..8].copy_from_slice(b"https://");self.url_len+=8;}
        let nav_start=p::ticks();self.browser_busy_begin();self.browser_download_progress_enable();if self.nic.is_none(){self.nic=Nic::open();if let Some(nic)=&mut self.nic{nic.adblock=self.adblock;}}
        // Stage 10: previous page is the SameSite initiator for this
        // top-level navigation; sockets belong to the old page.
        if let Some(nic)=&mut self.nic{
            nic.ws_close_all();
            nic.set_initiator(&self.source[..self.source_len]);
        }
        crate::webpage::clear_header_policy();
        self.tab_csp[self.tab_index].clear();
        let mut metadata=crate::http::Metadata::UNKNOWN;
        // Stage 4 streaming parse: paint decoded document prefixes as
        // they arrive (throttled in net.rs) and record subresources
        // discovered early. Preview only: classify_document reparses
        // the validated final body, and a failed/cancelled download
        // never retains the preview as the document.
        let mut stream_paints=0usize;let mut stream_css=0usize;let mut stream_images=0usize;let mut stream_first=0u64;
        if let Some(nic)=&mut self.nic{
            let win=self.win;let dark=self.dark;
            let mut hook=|url:&[u8],partial:&[u8],_status:u16,meta:crate::http::Metadata|{
                if meta.attachment||matches!(meta.media,crate::http::Media::Binary|crate::http::Media::Css){return;}
                let src=&partial[..partial.len().min(1024*1024)];
                if !src.contains(&b'<'){return;}
                self.page.parse_at_width(src,url,&[],win.w.saturating_sub(49));
                stream_css=stream_css.max(self.page.stylesheet_count);
                stream_images=stream_images.max(self.page.image_count);
                if self.page.count==0{return;}
                if stream_paints==0{stream_first=p::ticks().saturating_sub(nav_start);serial::metric("H5K: BROWSER_STREAM_FIRST_PAINT_TICKS=",stream_first);}
                stream_paints+=1;
                serial::metric("H5K: BROWSER_STREAM_PAINT_BLOCKS=",self.page.count as u64);
                let c=&self.c;let x=win.x+22;let y=win.y+58;let right=win.x+win.w-14;
                let top=y+130;let floor=win.y+win.h-25;let w=right.saturating_sub(x+13);
                if w<40||floor<=top{return;}
                if let Some(b)=unsafe{(&mut *ptr::addr_of_mut!(BUSY_CURSOR)).as_mut()}{busy_hide(b);}
                let strip=if dark{[57,61,67]}else{[250,252,255]};
                let muted=if dark{[175,184,196]}else{[93,108,126]};
                c.rect(x,y+104,right.saturating_sub(x),22,strip);
                c.text_limit(x,y+106,"Loading page - first content shown - Esc to stop",muted,false,right);
                c.rect(x,top,w,floor.saturating_sub(top),WHITE);
                self.page.draw(c,x,top+3,x+w,floor,0,[30,34,40],[235,238,242]);
                c.present_rect(x,y+104,right.saturating_sub(x),floor.saturating_sub(y+104));
                if let Some(b)=unsafe{(&mut *ptr::addr_of_mut!(BUSY_CURSOR)).as_mut()}{busy_show(b);}
            };
            match match self.pending_post.take(){Some(body)=>nic.post_document(&self.url[..self.url_len],&body,b"application/x-www-form-urlencoded",self.web,Some(&mut hook as crate::net::StreamHook)),None=>nic.get_document_streaming(&self.url[..self.url_len],self.web,Some(&mut hook as crate::net::StreamHook))}{Ok((n,url,len,status,meta))=>{metadata=meta;self.web_len=n;self.web_ok=true;self.web_status=status;self.source=url;self.source_len=len;self.url=url;self.url_len=len;self.web_msg=if status!=200{"Server returned an HTTP error page"}else if url[..len].starts_with(b"https://"){"HTTPS - certificate validated"}else{"HTTP response complete - not authenticated"};},Err(e)=>{self.web_msg=e;if !browser_poll(){serial::line("H5K: HTTP_DOWNLOAD_FAILED");serial::line(e);}}}}else{self.web_msg=if crate::net::adapter_supported(){"Intel E1000 initialisation failed - check serial log"}else{"No supported E1000 network adapter"};}
        serial::metric("H5K: BROWSER_DOCUMENT_FETCH_TICKS=",p::ticks().saturating_sub(nav_start));
        serial::metric("H5K: BROWSER_STREAM_PAINTS=",stream_paints as u64);
        serial::metric("H5K: BROWSER_STREAM_DISCOVERED_CSS=",stream_css as u64);
        serial::metric("H5K: BROWSER_STREAM_DISCOVERED_IMAGES=",stream_images as u64);
        let mut download_handled=false;
        if self.web_ok&&self.web_status==200&&!browser_poll(){
            match crate::http::download_name(metadata,&self.source[..self.source_len]){
                Ok(Some(name))=>{
                    download_handled=true;
                    self.web_msg=match self.persist_web_download(&name){Ok(())=>"Download complete - open Downloads in Hi5Explorer",Err(e)=>{serial::write("H5K: EXE19_DOWNLOAD_ERROR|");serial::line(e);e}};
                },
                Err(e)=>{download_handled=true;self.web_msg=e;serial::write("H5K: EXE19_DOWNLOAD_ERROR|");serial::line(e);},
                Ok(None)=>{}
            }
        }
        if self.web_ok{
            if let Some(nic)=&mut self.nic{
                nic.set_top(&self.source[..self.source_len]);
                self.tab_csp[self.tab_index]=nic.take_csp();
            }
            crate::webpage::clear_header_policy();
            for v in self.tab_csp[self.tab_index].clone(){crate::webpage::add_header_policy(&v);}
            if crate::webpage::header_policy_count()>0{
                serial::metric("H5K: BROWSER_CSP_POLICIES=",crate::webpage::header_policy_count()as u64);
            }
        }
        if !download_handled{self.classify_document(metadata);}
        let cancelled=self.browser_busy_end();self.remember_page();self.tab_save();if cancelled{self.web_msg="Navigation stopped";self.web_ok=false;self.web_len=0;serial::line("H5K: EXE19_DOWNLOAD_CANCELLED");}let paint_start=p::ticks();self.draw();serial::metric("H5K: BROWSER_FIRST_PAINT_TICKS=",p::ticks().saturating_sub(paint_start));serial::metric("H5K: BROWSER_NAV_FIRST_PAINT_TICKS=",p::ticks().saturating_sub(nav_start));if cancelled||download_handled{return;}
        if self.web_text{
            serial::line("H5K: BROWSER_NATIVE_PAINT_HTML");
            if self.auto_graphics&&(self.page.stylesheet_count>0||self.page.image_count>0){self.load_graphics_staged(self.auto_script);}
            else if self.auto_script{self.dynamic_preview();}
        }
    }
    fn persist_web_download(&mut self,name:&str)->Result<(),&'static str>{
        if self.auth.stage!=0||!self.web_ok||self.web_status!=200||!self.source[..self.source_len].starts_with(b"https://"){return Err("Download requires verified HTTPS and local workspace");}
        if self.web_len==0||self.web_len>crate::net::MAX_BODY{return Err("Empty or oversized download");}
        self.picker_mount(false)?;
        let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
        let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;
        if fs.child(crate::hi5fs::DOWNLOADS,name).is_some(){return Err("File already exists in Downloads; no overwrite");}
        if self.web_len>fs.max_file(){return Err("Download exceeds Hi5FS volume limit");}
        let bytes=&self.web[..self.web_len];let total=bytes.len();
        let expected=crate::update_sha::digest(bytes);
        if browser_poll(){return Err("Download cancelled");}
        let id=fs.create_stream(&mut disk,crate::hi5fs::DOWNLOADS,name,total,crate::security::now().unwrap_or(0),|pos,out|{
            if browser_poll(){return Err("Download cancelled");}
            let start=pos as usize;out.copy_from_slice(&bytes[start..start+out.len()]);
            browser_download_progress(start+out.len(),Some(total),true);Ok(())
        })?;
        let saved=fs.read(&mut disk,id)?;
        if crate::update_sha::digest(&saved)!=expected{return Err("Download readback digest mismatch");}
        serial::write("H5K: EXE19_DOWNLOAD_NAME|");serial::line(name);
        serial::metric("H5K: EXE19_DOWNLOAD_BYTES=",total as u64);
        serial::line(&alloc::format!("H5K: EXE19_DOWNLOAD_SHA256={}",expected.iter().map(|v|alloc::format!("{:02x}",v)).collect::<alloc::vec::Vec<_>>().join("")));
        serial::line("H5K: EXE19_DOWNLOAD_PERSISTED");
        self.web_ok=false;self.web_len=0;self.web_text=false;Ok(())
    }
    fn open_native_downloads(&mut self){
        if let Err(e)=self.picker_mount(false){self.web_msg=e;self.draw();return;}
        self.select(App::Files);self.fs_view=true;self.fs_cwd=crate::hi5fs::DOWNLOADS;
        self.fs_selected=None;self.fs_preview.clear();self.fs_scroll=0;self.fs_len=0;self.fs_confirm=None;
        self.fs_msg="Downloaded files";serial::line("H5K: EXE19_DOWNLOADS_OPEN");self.exe20_click_points();self.draw();
    }
    fn previous_download(&mut self){self.stop_pending_images();self.web_photo=None;if let Some(d)=self.store.load_previous_download(self.web){self.web_len=d.len;self.web_ok=true;self.web_status=200;self.source.fill(0);self.source[..d.url_len].copy_from_slice(&d.url[..d.url_len]);self.source_len=d.url_len;self.url=self.source;self.url_len=d.url_len;self.web_msg="Previous saved download - not authenticated";self.classify_web();serial::line("H5K: BROWSER_PREVIOUS_DOWNLOAD");}else{self.web_msg="No previous valid download";}self.draw();}
    fn open_web_image(&mut self,l:crate::http::Link){if l.len==0{return;}self.url=l.url;self.url_len=l.len;serial::line("H5K: BROWSER_IMAGE_LINK_OPENED");self.fetch_web();}
    fn save_web_photo(&mut self,open:bool){
        if !self.web_ok||self.web_text||self.web_status!=200||self.web_photo.is_none(){self.web_msg="Open a supported image first";self.draw();return;}
        let raw=&self.web[..self.web_len];let ext=if raw.starts_with(b"\x89PNG\r\n\x1a\n"){".png"}else if raw.starts_with(b"\xff\xd8"){".jpg"}else if raw.starts_with(b"BM"){".bmp"}else{self.web_msg="Unsupported image format";self.draw();return;};
        if raw.len()>crate::hi5fs::MAX_FILE{self.web_msg="Image exceeds Hi5FS file limit";self.draw();return;}
        let bytes=raw.to_vec();self.store_web_photo(bytes,ext,open);
    }
    fn save_link_photo(&mut self,l:crate::http::Link,open:bool){
        if self.web_ok&&!self.web_text&&self.web_photo.is_some()&&self.source[..self.source_len]==l.url[..l.len]{self.save_web_photo(open);return;}
        self.web_msg="Downloading original image - Esc to stop";self.draw();self.browser_busy_begin();
        let buffer=unsafe{&mut *ptr::addr_of_mut!(WEB_ASSET)};let result=self.nic.as_mut().ok_or("Network unavailable").and_then(|nic|nic.get_follow(&l.url[..l.len],buffer));
        let cancelled=self.browser_busy_end();if cancelled{self.web_msg="Image download stopped";self.draw();return;}
        let bytes=match result{Ok((n,final_url,len,200)) if (!self.source[..self.source_len].starts_with(b"https://")||final_url[..len].starts_with(b"https://"))&&n<=crate::hi5fs::MAX_FILE=>buffer[..n].to_vec(),_=>{self.web_msg="Image request failed, insecure redirect or file too large";self.draw();return;}};
        let ext=if bytes.starts_with(b"\x89PNG\r\n\x1a\n"){".png"}else if bytes.starts_with(b"\xff\xd8"){".jpg"}else if bytes.starts_with(b"BM"){".bmp"}else{self.web_msg="Unsupported image format";self.draw();return;};
        if Hi5Image::decode(&bytes).is_none(){self.web_msg="Image failed validation";self.draw();return;}self.store_web_photo(bytes,ext,open);
    }
    fn store_web_photo(&mut self,bytes:alloc::vec::Vec<u8>,ext:&str,open:bool){
        match self.native_new_file("web-image-",ext,&bytes){
            Ok(name)=>{serial::line(&alloc::format!("H5K: BROWSER_PHOTO_SAVED={}",name));self.web_msg="Original image saved in Documents";self.native[0].msg=alloc::format!("Saved Documents/{}",name);
                if open{match self.native_read(&name){Ok((_,data)) if data==bytes=>{if let Some(image)=Hi5Image::decode(&data){self.native[0].image=Some(image);self.native[0].input=name;self.native[0].zoom=100;self.native[0].undo_image=None;self.native[0].crop_mode=false;self.native[0].resize_mode=false;serial::line("H5K: BROWSER_PHOTO_REOPENED");self.select(App::Native(0));return;}},_=>{}}self.web_msg="Saved, but image reopen failed";}
            },Err(e)=>self.web_msg=e
        }self.draw();
    }
    fn save_web(&mut self){if self.is_hi5script_demo(){self.web_msg="Local test - no download to save";self.draw();return;}if self.web_photo.is_some()&&self.web_ok&&!self.web_text{self.save_web_photo(false);return;}if self.web_ok&&self.web_status==200{if self.web_len>crate::disk::DL_CAP{self.web_msg="Save limit 1 MiB - preview only";self.draw();return;}if self.source_len>128{self.web_msg="Download source exceeds legacy disk format - image save remains available";self.draw();return;}self.web_msg=if self.store.save_download(&self.web[..self.web_len],&self.source[..self.source_len]){"Saved binary download to data disk"}else{"Save failed - data disk required"};self.draw();}}
    fn browser_key(&mut self,key:u8){
        if self.ctrl&&self.term.shift&&key==0x1f&&!self.browser_settings{self.save_web_photo(true);return;}if self.ctrl&&key==0x1f{self.browser_settings_toggle();return;}if self.browser_settings{if key==0x01{self.browser_settings_toggle();}else if (0x02..=0x05).contains(&key){self.browser_toggle((key-2)as usize);}else if key==0x06{self.browser_hi5script_demo();}return;}
        if key==0x1c{if self.page.form_focus{self.submit_form();}else{self.fetch_web();}return;}if key==0x43{self.save_web();return;}if key==0x44{self.reopen_web();return;}
        if self.ctrl{if key==0x26{self.page.form_focus=false;self.url_len=0;self.draw();}else if key==0x14{self.tab_new();}else if key==0x0f{self.tab_next();}else if key==0x11{self.tab_close();}else if key==0x22{if self.page.form.ready{self.page.form_focus=true;serial::line("H5K: WEB_CORE_FORM_FOCUSED");}else{self.web_msg="No supported search form in current document";serial::line("H5K: WEB_CORE_FORM_FOCUS_UNAVAILABLE");}self.draw();}else if key==0x17&&self.term.shift{self.auto_graphics=!self.auto_graphics;self.persist_browser_settings();self.web_msg=if self.auto_graphics{"Automatic graphics enabled"}else{"Automatic graphics disabled"};self.draw();}else if key==0x24{if self.term.shift{self.literal_preview();}else{self.dynamic_preview();}}else if key==0x25{
            // PS/2 typematic repeat while Ctrl+K is held must not
            // dispatch extra clicks (api ticks no longer eat them).
            static mut LAST_CTRL_K:u64=0;
            let now=p::ticks();
            if now.saturating_sub(unsafe{*ptr::addr_of!(LAST_CTRL_K)})>=30{
                unsafe{*ptr::addr_of_mut!(LAST_CTRL_K)=now;}
                if let Some((id,n))=self.page.first_button(){self.browser_click_script(&id[..n]);}
            }
        }else if key==0x32&&self.web_text{if let Some(l)=self.page.first_image(){if self.term.shift{self.image_menu(l);}else{self.open_web_image(l);}}}else if key==0x17{self.load_graphics();}else if key==0x30{self.history_go(false);}else if key==0x21{self.history_go(true);}else if key==0x13{self.fetch_web();}else if key==0x20{self.open_native_downloads();}else if (0x02..=0x09).contains(&key){self.follow_link((key-2)as usize);}return;}
        if key==0x0f&&self.page.form.ready{self.page.form_focus=!self.page.form_focus;self.draw();return;}
        if self.page.form_focus{if key==0x0e{self.page.form.backspace();}else if let Some(ch)=ascii(key,self.term.shift){self.page.form.input(ch);}self.draw();return;}
        if key==0x0e{self.url_len=self.url_len.saturating_sub(1);self.draw();return;}
        if let Some(b)=ascii(key,self.term.shift){if self.url_len<self.url.len(){self.url[self.url_len]=b;self.url_len+=1;self.draw();}}
    }
    fn sheet_extended(&mut self,key:u8){
        if self.sheet_len>0{self.sheet_msg="Apply pending edit first";self.draw();return;}
        let(row,col)=crate::sheet::coords(self.sheet_cell);let(r,c)=match key{
            0x48=>(row.saturating_sub(1),col),0x50=>((row+1).min(crate::sheet::ROWS-1),col),
            0x4b=>(row,col.saturating_sub(1)),0x4d=>(row,(col+1).min(crate::sheet::COLS-1)),
            0x49=>(row.saturating_sub(4),col),0x51=>((row+4).min(crate::sheet::ROWS-1),col),
            0x47=>(0,0),0x4f=>(crate::sheet::ROWS-1,crate::sheet::COLS-1),
            0x53=>{let name=crate::sheet::Sheet::cell_name(self.sheet_cell);if self.sheet.set(name.as_bytes(),b"empty"){self.sheet_changed=true;self.sheet_msg="Cell cleared";}else{self.sheet_msg="Cannot clear cell";}self.draw();return;},
            _=>return
        };self.sheet_cell=crate::sheet::at(r,c);self.draw();
    }
    fn sheet_key(&mut self,key:u8){
        if self.ctrl{
            match key{
                0x1f if self.term.shift=>{self.picker_open(OfficeFile::Sheet);return;},
                0x18=>{self.picker_open(OfficeFile::OpenSheet);return;},
                0x1f=>{if self.sheet_len>0{self.sheet_msg="Apply pending cell edit first";}else if let Some(id)=self.sheet_native{
                    let data=self.sheet.encode();let result=(||{let fs=self.hi5fs.as_mut().ok_or("Mount Hi5FS first")?;let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;fs.write(&mut disk,id,&data,crate::security::now().unwrap_or(0))})();
                    match result{Ok(())=>{self.sheet_changed=false;self.sheet_msg="Workbook saved";serial::line("H5K: OFFICE_SHEET_SAVED");},Err(e)=>self.sheet_msg=e}
                }else{self.picker_open(OfficeFile::Sheet);return;}},
                0x12=>{self.picker_open(if self.term.shift{OfficeFile::Csv}else{OfficeFile::Xlsx});return;},
                0x31=>{if self.sheet_changed||self.sheet_len>0{self.sheet_msg="Save workbook before creating another";}else{self.sheet=crate::sheet::Sheet::new();self.sheet_native=None;self.sheet_cell=0;self.sheet_msg="New workbook";}},
                _=>{}
            }self.draw();return;
        }
        match key{
            0x0f=>{if self.sheet_len>0{self.sheet_msg="Apply pending edit first";}else{self.sheet_cell=if self.term.shift{(self.sheet_cell+crate::sheet::CELLS-1)%crate::sheet::CELLS}else{(self.sheet_cell+1)%crate::sheet::CELLS};}},
            0x1c=>{let name=crate::sheet::Sheet::cell_name(self.sheet_cell);
                if self.sheet_len==0{self.sheet_msg="Type value, formula or empty to clear";self.draw();return;}if self.sheet.set(name.as_bytes(),&self.sheet_edit[..self.sheet_len]){
                    self.sheet_changed=true;self.sheet_msg="Cell updated";serial::line("H5K: GUI_SHEET_CELL_OK");if let Some(n)=self.sheet.get(name.as_bytes()){serial::metric("H5K: GUI_SHEET_VALUE=",n as u64);}serial::line(&alloc::format!("H5K: GUI_SHEET_DISPLAY={}",self.sheet.display(self.sheet_cell)));self.sheet_len=0;
                }else{self.sheet_msg="Invalid formula or value";serial::line("H5K: GUI_SHEET_REJECTED");}},
            0x0e=>self.sheet_len=self.sheet_len.saturating_sub(1),
            _=>{if let Some(b)=ascii(key,self.term.shift){if self.sheet_len<self.sheet_edit.len(){self.sheet_edit[self.sheet_len]=b;self.sheet_len+=1;}}}
        }self.draw();
    }
    fn key(&mut self,key:u8){
        match key{0x38=>{if !self.alt{self.alt_apps=self.running_apps();self.alt_index=0;}self.alt=true;return;},0xb8=>{self.alt=false;return;},0x1d=>{self.ctrl=true;return;},0x9d=>{self.ctrl=false;return;},0x2a|0x36=>{self.term.shift=true;return;},0xaa|0xb6=>{self.term.shift=false;return;},_=>{}}
        if key&0x80!=0{return;}
        if self.exe20_approval.is_some()&&self.auth.stage==0{
            self.auth.guard.touch(p::ticks());
            if self.ctrl&&self.term.shift&&key==0x26&&self.auth.account.is_some(){self.lock_account();return;}
            if key==1||key==0x1c{self.exe20_finish(key==0x1c&&!self.ctrl&&!self.alt);}return;
        }
        if self.auth.stage==0{self.auth.guard.touch(p::ticks());if self.ctrl&&self.term.shift&&key==0x26&&self.auth.account.is_some(){self.lock_account();return;}}
        if self.app==Some(App::WinCopied)&&!self.minimized&&self.auth.stage==0&&crate::trial::copied_message_view().is_some(){
            match key{0x0f|0x48|0x50|0x4b|0x4d=>{crate::trial::copied_message_move(self.term.shift||matches!(key,0x48|0x4b));self.draw();},1|0x1c=>{let result=crate::trial::copied_message_answer(None,key==1);self.copied_input_result(result);},_=>{}}return;
        }
        if self.picker.is_some(){self.picker_key(key);return;}
        if self.ctrl&&self.auth.stage==0&&!self.minimized&&!self.menu&&matches!(key,0x0c|0x0d|0x0b){if let Some(a)=self.app{if Self::zoom_index(a).is_some(){self.zoom_change(a,match key{0x0c=>-1,0x0d=>1,_=>0});return;}}}
        if self.power_menu{self.power_key(key);return;}
        if self.ctrl&&self.alt&&key==0x19{self.open_power();return;}
        if self.ctrl&&self.alt&&self.auth.stage==0&&!self.menu&&!self.minimized&&self.app.is_some()&&(0x02..=0x07).contains(&key){self.snap(key-1);return;}
        if self.auth.stage!=0{if self.ctrl&&self.alt&&key==0x18{serial::line("H5K: HW8_LOCKED_SHORTCUT_BLOCKED");return;}self.auth_key(key);return;}
        if self.ctrl&&self.alt&&key==0x18{self.select(App::Office);return;}
        if self.rmm.entering{self.rmm_key(key);return;}
        self.cancel_motion();
        if self.resize.is_some(){self.finish_resize(false);return;}if self.drag.is_some(){self.finish_drag();}
        if self.mode_preview.is_some(){if key==1||key==0x1c{self.finish_mode(key==0x1c);}return;}
        if self.shell_notice.is_some(){if key==1||key==0x1c{self.shell_notice=None;self.draw();}return;}
        if self.alt&&key==0x0f{self.cycle_task();return;}
        if self.ctrl&&self.term.shift&&key==1{self.select(App::TaskManager);return;}
        if self.ctrl&&self.alt&&key==0x16{self.update_open();return;}
        if self.ctrl&&self.alt&&key==0x1f&&self.app!=Some(App::Word){self.security_open();return;}
        if self.ctrl&&self.alt&&key==0x23{self.hardware_open();return;}
        if self.app==Some(App::System)&&self.settings_tab==6&&!self.menu&&!self.minimized&&!self.ctrl&&!self.alt&&key==0x13{self.hardware_refresh();return;}
        if self.ctrl&&self.alt&&key==0x14{self.toggle_tasks();return;}
        if self.ctrl&&self.alt&&key==0x1e{self.toggle_menu(true);return;}
        if self.ctrl&&self.alt&&key==0x17{if let Some(a)=self.app{self.pin_toggle(a);}return;}
        if self.menu{if let Some(a)=self.pin_target{if key==1{self.pin_target=None;self.draw();}else if (2..=7).contains(&key){self.pin_set(a,(key-2)as usize);self.draw();}return;}}
        if self.ctrl&&self.alt&&key==0x31{self.menu=false;self.context=None;self.task_switch=false;self.notifications=!self.notifications;serial::line("H5K: GUI_NOTIFICATION_CENTER");self.draw();return;}
        if self.context.is_some()||self.notifications||self.task_switch{if key==1{self.context=None;self.image_context=None;self.notifications=false;self.task_switch=false;self.draw();}else if self.context.is_some()&&self.image_context.is_some()&&(0x02..=0x06).contains(&key){self.context_action((key-2)as usize,true);}return;}
        if self.app==Some(App::TaskManager)&&!self.minimized&&!self.menu&&key!=1&&key<0x3b&&!self.ctrl{self.runtime_key(key);return;}
        if self.app==Some(App::Files)&&!self.minimized&&!self.menu{if self.ctrl&&key==0x23{if self.fs_view{self.fs_view=false;self.draw();}else{self.fs_enter();}return;}if self.fs_view&&!self.alt&&key<0x3b&&!(self.ctrl&&self.term.shift&&key==0x26){self.fs_key(key);return;}if self.ctrl&&key==0x21{self.file_search_focus=true;self.draw();return;}if self.file_search_focus{if key==1{self.file_search_len=0;self.file_search_focus=false;}else if key==0x1c{self.file_search_focus=false;}else if key==0x0e{self.file_search_len=self.file_search_len.saturating_sub(1);}else if !self.ctrl{if let Some(b)=ascii(key,self.term.shift){if self.file_search_len<32{self.file_search[self.file_search_len]=b;self.file_search_len+=1;}}}self.draw();return;}}
        if self.menu&&self.search_focus{if key==1{self.menu=false;self.search_focus=false;self.search_len=0;}else if key==0x1c{let apps=self.catalogue();if let Some(a)=apps.get(self.menu_page*9).copied().or_else(||apps.first().copied()){self.select(a);return;}}else if key==0x0e{self.search_len=self.search_len.saturating_sub(1);self.menu_page=0;}else if let Some(b)=ascii(key,self.term.shift){if self.search_len<32{self.search[self.search_len]=b;self.search_len+=1;self.menu_page=0;}}self.draw();return;}
        if self.ctrl&&self.term.shift&&key==0x26{if self.auth.account.is_some(){self.lock_account();}else if self.app==Some(App::System)&&self.store.attached(){self.auth.stage=1;self.auth.dark=true;self.auth.msg="Choose regional preferences";self.draw();}return;}
        if self.app==Some(App::System)&&self.settings_tab==5&&!self.minimized&&!self.menu&&key!=1&&key<0x3b&&!(self.ctrl&&(0x02..=0x07).contains(&key)){self.update_key(key);return;}
        if self.app==Some(App::System)&&self.ctrl&&(0x02..=0x07).contains(&key){self.settings_tab=0;if self.term.shift{if key<=6{self.apply_scale([100,125,150,175,200][(key-2)as usize]);}}else{self.apply_display((key-2)as usize);}return;}
        if self.app==Some(App::WinLive){if key==1&&self.ctrl{self.close();return;}let ch=ascii(key,self.term.shift);let vk=match key{0x01=>27,0x0e=>8,0x0f=>9,0x1c=>13,0x3b..=0x44=>112+(key-0x3b)as u32,_=>ch.map_or(0,|v|v.to_ascii_uppercase()as u32)};if vk!=0{crate::trial::live_modifiers(self.term.shift,self.ctrl,self.alt);crate::trial::live_key(vk,ch);if !crate::trial::live_active(){self.winlive_finished();}else{self.draw();}}return;}
        if self.app==Some(App::Slides)&&self.slides_present&&!self.minimized&&!self.menu&&matches!(key,1|0x39|0x1c){self.pages_key(key,false);return;}
        if self.app==Some(App::Slides)&&!self.minimized&&!self.menu&&key==0x3f{self.pages_key(key,false);return;}
        if key==0x01&&self.office_menu.is_some(){self.office_menu=None;self.draw();return;}
        if key==0x01&&self.app==Some(App::Word)&&self.word_find&&!self.minimized&&!self.menu{self.word_key(key);return;}
        if key==0x01&&self.app==Some(App::Browser)&&(self.pending_images.is_some()||self.pending_js.is_some())&&!self.browser_settings&&!self.menu{if self.pending_js.is_some(){serial::line("H5K: BROWSER_JS_QUEUE_ESCAPE");}self.stop_pending_images();self.draw();return;}
        if self.app==Some(App::WinCopied)&&!self.minimized&&!self.menu&&crate::trial::copied_modal_active()&&matches!(key,1|0x1c){
            let result=crate::trial::copied_modal_key(if key==1{27}else{13});self.copied_input_result(result);return;
        }
        if key==0x01{if self.app==Some(App::Browser)&&self.browser_settings{self.browser_settings_toggle();}else if self.menu{self.menu=false;self.search_focus=false;self.search_len=0;self.draw();}else{self.close();}return;}
        if !self.menu&&!self.minimized{if let Some(App::Native(i))=self.app{self.native_key(i as usize,key);return;}}
        if key==0x41&&(self.app==Some(App::Files)||self.app==Some(App::Notepad)){self.switch_file((self.file+1)%FILE_COUNT);return;}
        // Preserve F6 as the existing Notepad save shortcut. GUI fixture is Ctrl+F6.
        if key==0x40&&self.ctrl{self.select(App::WinDemo);return;}
        if key==0x58{if self.app==Some(App::WinCopied){self.close();self.select(App::Files);}else{self.select(App::Store);}return;}
        if self.app==Some(App::WinCopied)&&!self.minimized&&!self.menu&&!self.ctrl&&!self.alt&&!self.term.shift&&matches!(key,0x3b..=0x44){
            let result=crate::trial::copied_function_key(key);if !matches!(result,Ok(false)){self.copied_input_result(result);return;}
        }
        if self.app==Some(App::WinCopied)&&!self.minimized&&!self.menu&&key<0x3b{
            if key==0x0f&&!self.ctrl&&!self.alt{
                match crate::trial::copied_session_tab(self.term.shift){
                    Ok(())=>{if let Some(surface)=crate::trial::take_copied_window(){self.copied_surface_update(surface);}self.draw();self.copied_geometry_metric();serial::line("H5K: EXE13_NATIVE_REPAINT");},
                    Err(e)=>{self.fs_msg=e;serial::write("H5K: EXE13_INPUT_ERROR|");serial::line(e);self.close();}
                }
            }else if !self.ctrl&&!self.alt{
                let result=crate::trial::copied_edit_key(key,self.term.shift);self.copied_input_result(result);
            }return;
        }
        if self.app==Some(App::Store)&&!self.menu&&!self.minimized{match key{0x17=>self.package_action(true),0x16=>self.package_action(false),0x22=>self.launch_registered(),0x23=>self.launch_registered_shared(true),0x24=>self.launch_registered_native(),0x3c=>self.select(App::Files),0x1c=>self.select(App::Terminal),_=>{}}return;}
        if self.ctrl&&self.term.shift&&key==0x11{self.select(App::Word);return;}
        if self.app==Some(App::Word)&&!self.menu&&!self.minimized{self.word_key(key);return;}
        if self.app==Some(App::Office)&&!self.menu&&!self.minimized{match key{2=>self.select(App::Word),3=>self.select(App::Sheet),4=>self.select(App::Slides),5=>self.select(App::Pdf),_=>{}}return;}
        if key==0x57{self.select(App::Sheet);return;}
        if key==0x42{self.select(App::Browser);return;}
        if key>=0x3b&&key<=0x3f{self.select(APPS[(key-0x3b)as usize]);return;}
        if self.app==Some(App::Sheet)&&!self.menu&&!self.minimized{self.sheet_key(key);return;}
        if matches!(self.app,Some(App::Slides|App::Pdf))&&!self.menu&&!self.minimized{self.pages_key(key,self.app==Some(App::Pdf));return;}
        if self.app==Some(App::Browser)&&!self.menu&&!self.minimized{self.browser_key(key);return;}
        if self.app==Some(App::Notepad)&&!self.menu&&!self.minimized{self.notepad_key(key);return;}
        if self.app==Some(App::Terminal)&&!self.menu&&!self.minimized{self.terminal_key(key);return;}
        match key{
            0x02..=0x08=>self.select(APPS[(key-2)as usize]),0x32=>self.toggle_menu(false),
            0x2e if self.app==Some(App::Network)=>self.connect_net(),0x14=>self.theme(),0x2d if self.app.is_some()=>self.maximize(),
            0x12 if self.app==Some(App::Files)=>self.select(App::Notepad),0x31 if self.app==Some(App::Files)=>self.new_file(),0x20 if self.app==Some(App::Files)=>self.delete_file(),_=>{}
        }
    }
    fn launch_registered(&mut self){self.launch_registered_shared(false);}
    fn shared_7zip_files(&mut self)->Result<alloc::vec::Vec<(alloc::string::String,alloc::vec::Vec<u8>)>,&'static str>{
        self.picker_mount(false)?;
        let fs=self.hi5fs.as_ref().ok_or("Mount Hi5FS first")?;
        let user=self.auth.account.as_ref().map_or("Local",|a|a.username());
        if !fs.entry(crate::hi5fs::HOME).is_some_and(|e|e.name()==user){return Err("Volume belongs to another workspace");}
        let folder=fs.child(crate::hi5fs::DOCUMENTS,"hi5share").ok_or("Create Documents/hi5share and copy test files into it first")?;
        if !fs.entry(folder).is_some_and(|e|e.dir&&e.owner==1){return Err("Shared folder is not a user directory");}
        let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
        let mut files=alloc::vec::Vec::new();
        for e in fs.entries().iter().filter(|e|e.parent==folder){
            if e.dir||e.owner!=1||e.len as usize>256*1024||files.len()>=8{return Err("Share accepts at most 8 regular user files, 256 KiB each");}
            let data=fs.read(&mut disk,e.id)?;
            files.push((alloc::string::String::from(e.name()),data));
        }
        if files.is_empty(){return Err("Copy at least one file to Documents/hi5share first");}
        Ok(files)
    }
    fn launch_registered_shared(&mut self,shared:bool){
        let buf=unsafe{&mut *ptr::addr_of_mut!(APP_BUFFER)};
        if self.store.load_7zip(buf).is_none(){self.store_msg="Install the verified package first";self.draw();return;}
        let mut files=if shared{match self.shared_7zip_files(){Ok(v)=>v,Err(e)=>{self.store_msg=e;self.draw();return;}}}else{alloc::vec::Vec::new()};
        if !crate::trial::original_gui_live(self.c.fb.width.saturating_sub(48),self.bar_y().saturating_sub(78)){self.store_msg="Original GUI startup blocked";self.draw();return;}
        let mut ok=true;let mut bytes=0usize;
        for(name,data)in &mut files{if ok{ok=crate::trial::live_share_file(name,data);bytes+=data.len();}data.fill(0);}
        if !ok{crate::trial::live_close();self.store_msg="Shared file import rejected; native files unchanged";self.draw();return;}
        if shared{serial::metric("H5K: COMPAT103_SHARED_FILES=",files.len()as u64);serial::metric("H5K: COMPAT103_SHARED_BYTES=",bytes as u64);serial::line("H5K: COMPAT103_SHARE_READBACK_OK");}
        self.store_msg=if shared{"Opened with temporary shared copies"}else{"Opened isolated File Manager"};
        self.select(App::WinLive);serial::line("H5K: STORE_GUI_LAUNCHED");
    }
    fn launch_registered_native(&mut self){
        let buf=unsafe{&mut *ptr::addr_of_mut!(APP_BUFFER)};
        if self.store.load_7zip(buf).is_none(){self.store_msg="Install the verified package first";self.draw();return;}
        let native=(||->Result<(crate::hi5fs::Fs,crate::disk::Hi5Disk,u32),&'static str>{
            let mut disk=self.store.hi5disk().ok_or("Data disk unavailable")?;
            let fs=crate::hi5fs::Fs::mount(&mut disk)?.ok_or("Mount Hi5FS first")?;
            let user=self.auth.account.as_ref().map_or("Local",|a|a.username());
            if !fs.entry(crate::hi5fs::HOME).is_some_and(|e|e.name()==user){return Err("Volume belongs to another workspace");}
            let folder=fs.child(crate::hi5fs::DOCUMENTS,"hi5share").ok_or("Create Documents/hi5share first")?;
            Ok((fs,disk,folder))
        })();
        let (fs,disk,folder)=match native{Ok(v)=>v,Err(e)=>{self.store_msg=e;self.draw();return;}};
        if !crate::trial::original_gui_live(self.c.fb.width.saturating_sub(48),self.bar_y().saturating_sub(78)){self.store_msg="Original GUI startup blocked";self.draw();return;}
        match crate::trial::live_attach_native(fs,disk,folder){
            Ok(count)=>{serial::metric("H5K: COMPAT104_NATIVE_FILES=",count as u64);self.store_msg="Opened live read-only Hi5FS share";self.select(App::WinLive);serial::line("H5K: STORE_GUI_LAUNCHED");},
            Err(e)=>{serial::metric("H5K: COMPAT104_NATIVE_ATTACH_ERROR=",e as u64);crate::trial::live_close();self.store_msg="Native share rejected - use flat user files <=4 MiB";self.draw();}
        }
    }
    fn winlive_finished(&mut self){
        self.close();
        self.store_msg="Windows application stopped - diagnostic below";
        self.select(App::Store);
        serial::line("H5K: COMPAT103_EXIT_REPORT_VISIBLE");
    }
    fn package_action(&mut self,install:bool){if !self.admin_action(){return;}let ok=if install{self.store.install_7zip(crate::trial::BUNDLED)}else{self.store.uninstall_7zip()};if ok{self.package_installed=install;}self.store_msg=if ok{if install{"Portable package installed"}else{"Package disabled; user files retained"}}else{"Package transaction failed"};serial::line(if ok{if install{"H5K: STORE_INSTALL_OK"}else{"H5K: STORE_UNINSTALL_OK"}}else{"H5K: STORE_ACTION_FAILED"});self.draw();}
    fn click(&mut self){
        let x=self.mx;let y=self.my;if self.exe20_approval.is_some(){
            let r=self.exe20_rect();
            if y>=r.y+190&&y<r.y+224{
                if x>=r.x+20&&x<r.x+164{self.exe20_finish(false);}
                else if x>=r.x+r.w-164&&x<r.x+r.w-20{self.exe20_finish(true);}
            }return;
        }
        if self.app==Some(App::WinCopied)&&!self.minimized&&self.auth.stage==0{if let Some(m)=crate::trial::copied_message_view(){let r=self.copied_message_rect(&m);let top=r.y+58+m.lines.len().min(8)*20;if x>=r.x+14&&x<r.x+r.w-14&&y>=top{let i=(y-top)/34;if i<m.labels.len()&&(y-top)%34<30{let result=crate::trial::copied_message_answer(Some(i),false);self.copied_input_result(result);}}return;}}
        if self.picker.is_some(){self.picker_click(x,y);return;}if self.power_menu{self.power_click(x,y);return;}if self.auth.stage!=0{let ox=(self.c.fb.width-520)/2;let oy=(self.c.fb.height-400)/2;if x>=ox+368&&x<ox+496&&y>=oy+364&&y<oy+392{self.open_power();return;}if x>=ox+29&&x<ox+491&&y>=oy+157&&y<oy+199&&matches!(self.auth.stage,1|6){let second=x>=ox+263;if self.auth.stage==1{self.auth.region=second as u8;serial::metric("H5K: SETUP_REGION_SELECTED=",second as u64);}else{self.auth.dark=second;serial::metric("H5K: SETUP_THEME_SELECTED=",second as u64);}self.draw();}else if x>=ox+24&&x<ox+496&&y>=oy+308&&y<oy+356{self.auth_enter();}return;}let by=self.bar_y();let dock=self.dock_x();
        if self.mode_preview.is_some(){let nx=(self.c.fb.width-456)/2;let ny=by.saturating_sub(164)/2;if y>=ny+106&&y<ny+144{if x>=nx+20&&x<nx+212{self.finish_mode(false);}else if x>=nx+244&&x<nx+436{self.finish_mode(true);}}return;}
        if self.shell_notice.is_some(){let nx=(self.c.fb.width-456)/2;let ny=by.saturating_sub(164)/2;if x>=nx+294&&x<nx+436&&y>=ny+106&&y<ny+144{self.shell_notice=None;self.draw();}return;}
        if let Some((r,window))=self.context{if r.hit(x,y)&&y>=r.y+7&&y<r.y+157{self.context_action((y-r.y-7)/30,window);}else{self.context=None;self.draw();}return;}
        if self.notifications{let r=self.notification_rect();if r.hit(x,y)&&y>=r.y+r.h-40{self.notices=[None;6];self.draw();}else{self.notifications=false;self.draw();}return;}
        if self.task_switch{let r=self.task_rect();if r.hit(x,y)&&x>=r.x+r.w-143&&y>=r.y+6&&y<r.y+38{self.select(App::TaskManager);return;}if r.hit(x,y)&&y>=r.y+44{let apps=self.running_apps();let col=(x-r.x)/ (r.w/2);let row=(y-r.y-44)/52;if col<2&&row<6{if let Some(a)=apps[row*2+col]{self.focus_task(a);return;}}}self.task_switch=false;self.draw();return;}
        if y>=by&&y<by+60{if x<65{self.toggle_menu(false);return;}if self.search_rect().hit(x,y){self.toggle_menu(true);return;}if x>=dock&&x<dock+self.dock_count()*50{let apps=self.dock_apps();if let Some(a)=apps[(x-dock)/50]{if self.app==Some(a)&&!self.minimized{self.minimize_window();}else{self.select(a);}}return;}return;}
        if y>=by{return;}
        if self.menu{let m=self.menu_rect();if let Some(a)=self.pin_target{for i in 0..6{if Self::pin_slot_rect(m,i).hit(x,y){self.pin_set(a,i);self.draw();return;}}if Self::pin_cancel_rect(m).hit(x,y)||!m.hit(x,y){self.pin_target=None;self.draw();}return;}if m.hit(x,y){
            if y>=m.y+12&&y<m.y+40&&x>=m.x+148&&x<m.x+246{self.menu_category=(self.menu_category+1)%5;self.menu_page=0;self.draw();return;}
            if y>=m.y+12&&y<m.y+40&&x>=m.x+251&&x<m.x+438{let pages=(self.catalogue().len()+8)/9;self.menu_page=if x<m.x+295{self.menu_page.saturating_sub(1)}else{(self.menu_page+1)%pages.max(1)};self.draw();return;}
            if y>=m.y+48&&y<m.y+82{self.search_focus=true;self.draw();return;}
            let apps=self.catalogue();for(i,a)in apps.iter().skip(self.menu_page*9).take(9).enumerate(){let t=Self::menu_tile(m,i);if Self::menu_pin_rect(t).hit(x,y){self.pin_toggle(*a);return;}if t.hit(x,y){self.select(*a);return;}}
            if y>=m.y+338&&y<m.y+376{if x>=m.x+20&&x<m.x+198{self.menu=false;self.search_focus=false;self.search_len=0;self.theme();}else if x>=m.x+208&&x<m.x+316{self.menu=false;if self.auth.account.is_some(){self.lock_account();}else{self.select(App::System);}}else if x>=m.x+326&&x<m.x+436{self.open_power();}}return;}self.menu=false;self.search_focus=false;self.search_len=0;self.draw();}
        if let Some(a)=self.app{let r=self.win;if !self.minimized&&r.hit(x,y){
            if !self.maximized&&a!=App::WinLive{let edges=(if x<r.x+5{LEFT}else{0})|(if x>=r.x+r.w-5{RIGHT}else{0})|(if y<r.y+4{TOP}else{0})|(if y>=r.y+r.h-5{BOTTOM}else{0});if edges!=0{if !self.window_policy(a).resize{serial::line("H5K: EXE16D_RESIZE_BLOCKED");self.copied_geometry_metric();return;}self.resize=Some(Resize{old:r,x,y,edges});self.resize_preview();return;}}
            if y<r.y+42{if x>=r.x+r.w-38{self.window_close_command();}else if x>=r.x+r.w-73{self.maximize();}else if x>=r.x+r.w-108{self.minimize_window();}else if !self.maximized{self.begin_drag(x-r.x,y-r.y);}return;}
            let bx=self.content_x(a);let yy=r.y+58;
            if a==App::WinCopied{
                if let Some((r,sw,sh))=self.copied_client_rect(){if r.hit(x,y){
                    let result=crate::trial::copied_edit_pointer((x-r.x)*sw/r.w,(y-r.y)*sh/r.h);self.copied_input_result(result);
                }}return;
            }
            if a==App::WinLive{if x>=bx&&y>=yy{crate::trial::live_modifiers(self.term.shift,self.ctrl,self.alt);crate::trial::live_click(x-bx,y-yy);if !crate::trial::live_active(){self.winlive_finished();}else{self.draw();}}return;}
            if a==App::Store&&x>=bx+240&&x<bx+455&&y>=yy+144&&y<yy+178{self.launch_registered();return;}
            if a==App::Store&&x>=bx&&x<bx+230{if y>=yy+98&&y<yy+132{self.package_action(x<bx+120);return;}if y>=yy+144&&y<yy+178{self.select(App::Terminal);return;}}
            if let App::Native(i)=a{self.native_click(i as usize,x,y);return;}
             if a==App::Office{self.office_click(x,y);return;}
            if matches!(a,App::Slides|App::Pdf){self.pages_click(x,y,a==App::Pdf);return;}
            if a==App::Sheet{self.sheet_click(x,y);return;}
            if a==App::Network&&y>=yy+229&&y<yy+263&&x>=bx&&x<bx+190{self.connect_net();return;}
            if a==App::Browser{
                let right=r.x+r.w-22;let floor=r.y+r.h-25;let top=yy+130;
                if y>=yy&&y<yy+28&&x>=bx{let tw=self.tab_width();let offset=x-bx;let i=offset/tw;if i<self.tab_count{if offset%tw>=tw-24{self.tab_close_at(i);}else{self.tab_switch(i);}}else if offset<self.tab_count*tw+35{self.tab_new();}return;}
                if y>=yy+33&&y<yy+63&&x>=bx{let ox=x-bx;match ox{0..=34=>self.history_go(false),39..=73=>self.history_go(true),78..=142=>self.fetch_web(),147..=205=>self.browser_home(),210..=290=>self.load_graphics(),295..=374=>self.browser_settings_toggle(),379..=468 if r.w>=540=>self.open_native_downloads(),_=>{}}return;}
                if y>=yy+69&&y<yy+101&&x>=bx{if x>=r.x+r.w-95{self.fetch_web();}else{self.browser_settings=false;self.page.form_focus=false;self.url_len=0;self.draw();}return;}
                if self.browser_settings{if x>=bx&&x<right&&y>=top+27&&y<top+155{self.browser_toggle(((y-top-27)/32).min(3));}else if top+239<=floor&&x>=bx+10&&x<bx+190&&y>=top+210&&y<top+238{self.browser_hi5script_demo();}return;}
                let top=top+if self.web_ok&&self.browser_diagnostics{24}else{0};
                if self.web_text&&y>=top&&y<floor&&x>=bx&&x<right{let w=right.saturating_sub(bx+13);if x>=right-10{let rows=self.page.rows(w).max(1);self.web_scroll=((y-top)*rows/floor.saturating_sub(top).max(1)).min(rows-1);self.draw();return;}let control=self.page.control_hit_xy(w,top+3,floor,self.web_scroll,x-bx,y);if control==3{self.page.form_focus=true;self.draw();return;}if control==4{self.submit_form();return;}if let Some((id,n))=self.page.click_id(w,top+3,floor,self.web_scroll,x-bx,y){if self.browser_click_script(&id[..n]){return;}}if let Some(l)=self.page.image_hit(w,top+3,floor,self.web_scroll,x-bx,y){self.open_web_image(l);return;}if let Some(l)=self.page.hit_xy(w,top+3,floor,self.web_scroll,x-bx,y){self.url=l.url;self.url_len=l.len;serial::line("H5K: BROWSER_INLINE_LINK");self.fetch_web();return;}}
                if self.web_ok&&!self.web_text&&self.web_status==200&&self.web_photo.is_some(){let bw=(r.w.saturating_sub(50)/2).min(170);if y>=top+2&&y<top+32{if x>=bx&&x<bx+bw{self.save_web_photo(false);}else if x>=bx+bw+6&&x<bx+2*bw+6{self.save_web_photo(true);}}return;}
                if self.web_ok&&!self.web_text&&self.web_status==200&&crate::webpage::Bitmap::parse(&self.web[..self.web_len]).is_none()&&y>=top+74&&y<top+104&&x>=bx&&x<bx+180{self.save_web();return;}
                if !self.web_ok&&top+76<=floor&&y>=top+40&&y<top+70{for i in 0..3{let(dx,w)=start_tile(r.w,i);if x>=bx+dx&&x<bx+dx+w{match i{0=>self.browser_google(),1=>self.browser_central(),_=>self.select(App::Word)}return;}}}
                return;
            }
            if a==App::Word{self.word_click(x,y);return;}
            if a==App::Notepad&&y>=yy+1&&y<yy+34{if x>=bx&&x<bx+82{self.save_note();}else if x>=bx+92&&x<bx+174{self.clear_note();}return;}
            if a==App::TaskManager{self.runtime_click(x,y);return;}
            if a==App::Files{
                if self.fs_view{self.fs_click(x,y);return;}if y>=yy&&y<yy+29&&x>=r.x+r.w-110{self.fs_enter();return;}
                if x>=bx&&x<r.x+r.w-14&&y>=yy+216&&y<yy+244{self.file_search_focus=true;self.draw();return;}
                if x>=bx&&y>=yy+43&&y<yy+77{if x>=bx+356&&x<bx+456{self.explorer_grid=!self.explorer_grid;serial::line("H5K: GUI_EXPLORER_VIEW");self.draw();return;}
                    if self.explorer_tab==1{if x<bx+106{self.explorer_tab=0;self.file_search_len=0;self.draw();}}else if x<bx+106{self.new_file();}else if x>=bx+116&&x<bx+206{self.delete_file();}else if x>=bx+216&&x<bx+346{self.explorer_tab=1;self.file_search_len=0;self.draw();}return;
                }
                for i in 0..FILE_COUNT{if self.explorer_cell(i).hit(x,y)&&self.file_matches(i){if self.explorer_tab==1{self.select(App::Word);self.word_open(i);self.draw();}else if i==self.file{self.select(App::Notepad);}else{self.switch_file(i);}return;}}
                return;
            }
            if a==App::System{
                if self.settings_sidebar()&&x>=r.x+18&&x<r.x+164&&y>=yy+8&&y<yy+267{self.settings_tab=(y-yy-8)/37;if self.settings_tab==5{self.update_refresh();serial::line("H5K: HI5UPDATE_OPEN");}else if self.settings_tab==6{self.hardware_scroll=0;serial::line("H5K: HW8_DEVICE_MANAGER_OPEN");}self.draw();return;}
                if self.settings_tab==6{return;}if self.settings_tab==5{let right=r.x+r.w-14;if x>=right-112&&x<right&&y>=yy&&y<yy+29{self.open_power();self.power_request(crate::power::Action::Restart);return;}if x>=bx&&x<right&&y>=yy+201&&y<yy+232{let bw=((right-bx-8)/4).max(1);let i=(x-bx)/bw;if i<4{self.update_action(i as u8);}}return;}
                if !self.settings_sidebar()&&x>=bx+190&&x<bx+310&&y>=yy+266&&y<yy+296{self.update_open();return;}
                if self.settings_sidebar(){
                    if self.settings_tab!=0{match self.settings_tab{1=>{if x>=bx&&x<bx+180&&y>=yy+72&&y<yy+108{self.theme();return;}if x>=bx&&x<bx+290&&y>=yy+162&&y<yy+198{self.alternate_wall=x>=bx+150;self.persist_appearance();self.draw();return;}},2=>{if x>=bx&&x<bx+180&&y>=yy+82&&y<yy+118{self.select(App::Network);return;}},3=>{if x>=bx&&x<bx+180&&y>=yy+82&&y<yy+118{if self.auth.account.is_some(){self.lock_account();}else if self.store.attached(){self.auth.stage=1;self.auth.dark=true;self.draw();}return;}},_=>{}}return;}
                }
                if x>=bx&&x<bx+426&&y>=yy+96&&y<yy+168{let row=(y-yy-96)/38;let col=(x-bx)/142;if (x-bx)%142<134&&(y-yy-96)%38<34{self.apply_display(row*3+col);return;}}
                if x>=bx&&x<bx+415&&y>=yy+228&&y<yy+260{self.apply_scale([100,125,150,175,200][(x-bx)/83]);return;}if x>=bx&&x<bx+180&&y>=yy+266&&y<yy+296{self.theme();}
            }return;
        }}
        if let Some(s)=self.background.iter().rev().flatten().find(|s|!s.minimized&&s.win.hit(x,y)).copied(){self.select(s.app);return;}
        if y<52&&x>=self.c.fb.width.saturating_sub(170){if x<self.c.fb.width-120{self.toggle_menu(true);}else if x<self.c.fb.width-70{self.notifications=true;serial::line("H5K: GUI_NOTIFICATION_CENTER");self.draw();}else if self.auth.account.is_some(){self.lock_account();}else{self.select(App::System);}return;}
        for i in 0..7{if self.rail_rect(i).hit(x,y){self.launch_rail(i);return;}}
        if cards_fit(self.c.fb.width,by)&&(self.app.is_none()||self.minimized)&&self.background.iter().all(|s|s.is_none()||s.is_some_and(|v|v.minimized)){for i in 0..4{if self.widget_rect(i).hit(x,y){match i{0=>self.show_notice("Hi5Central is not enrolled on this device."),1=>self.select(App::Network),2=>self.show_notice("Company resources require Hi5Central enrolment."),_=>self.show_notice("Company announcements are not connected.")}return;}}}
    }
    fn move_pointer(&mut self,dx:isize,dy:isize,pressed:bool,was:bool,right:bool,right_was:bool){self.pointer_event(crate::pointer::Event{x:dx as i64,y:dy as i64,absolute:false,pressed,was,right,right_was});}
    fn animate_window(&mut self,r:Rect,opening:bool){
        if !self.c.buffered||self.auth.stage!=0{return;}
        let dock=Rect{x:self.dock_x().min(self.c.fb.width-40),y:self.bar_y()-38,w:36,h:34};
        let (from,to)=if opening{(dock,r)}else{(r,dock)};
        self.motion=Some(Motion{from,to,start:p::ticks(),last:None});
    }
    fn cancel_motion(&mut self){
        if let Some(m)=self.motion.take(){self.cursor_hide();if let Some(r)=m.last{self.outline_pixels(r,true);}self.cursor_show();}
    }
    fn motion_tick(&mut self){
        let Some(mut m)=self.motion.take()else{return;};let elapsed=p::ticks().saturating_sub(m.start).min(12)as usize;
        let r=interpolate_rect(m.from,m.to,elapsed);
        if elapsed<12&&m.last==Some(r){self.motion=Some(m);return;}
        self.cursor_hide();if let Some(old)=m.last{self.outline_pixels(old,true);}
        if elapsed<12{self.outline_pixels(r,false);m.last=Some(r);self.motion=Some(m);}
        self.cursor_show();
    }
    fn outline_pixels(&self,r:Rect,erase:bool){
        if !self.c.buffered||r.w<2||r.h<2{return;}
        let right=(r.x+r.w-1).min(self.c.fb.width-1);let bottom=(r.y+r.h-1).min(self.bar_y()-1);
        let pixel=|x,y|{if erase{self.c.restore_pixel(x,y);}else{self.c.front_pixel(x,y,TEAL);}};
        for x in r.x..=right{pixel(x,r.y);pixel(x,bottom);}
        for y in r.y..=bottom{pixel(r.x,y);pixel(right,y);}
    }
    fn resize_preview(&mut self){if let Some(s)=self.resize{let r=resize_rect(s,self.mx,self.my,self.c.fb.width,self.bar_y());if self.outline!=Some(r){if let Some(old)=self.outline.take(){self.outline_pixels(old,true);}self.outline_pixels(r,false);self.outline=Some(r);}}}
    fn finish_resize(&mut self,commit:bool){if let Some(s)=self.resize.take(){self.cursor_hide();if let Some(r)=self.outline.take(){self.outline_pixels(r,true);}if commit&&self.app.is_some_and(|a|self.window_policy(a).resize){self.win=resize_rect(s,self.mx,self.my,self.c.fb.width,self.bar_y());self.restore=self.win;serial::metric("H5K: GUI_WINDOW_WIDTH=",self.win.w as u64);serial::metric("H5K: GUI_WINDOW_HEIGHT=",self.win.h as u64);serial::line("H5K: GUI_WINDOW_RESIZED");}self.draw();if self.app==Some(App::WinCopied){self.copied_geometry_metric();self.copied_list_targets();self.copied_modal_targets();}}}
    fn snap(&mut self,side:u8){if self.app.is_none()||self.minimized||self.app==Some(App::WinLive){return;}if !self.window_command_allowed(2){self.restore=self.win;serial::line("H5K: EXE16D_SNAP_BLOCKED");self.draw();if self.app==Some(App::WinCopied){self.copied_geometry_metric();}return;}if let Some(r)=snap_rect(self.c.fb.width,self.bar_y(),side){if !self.maximized{self.restore=self.win;}self.win=r;self.maximized=side==0;serial::metric("H5K: GUI_SNAP_SIDE=",side as u64);serial::line("H5K: GUI_WINDOW_SNAPPED");self.notify("Window layout changed");self.draw();}else{self.notify("Display too narrow for side-by-side windows");self.draw();}}
    fn notify(&mut self,msg:&'static str){if self.notices[0]==Some(msg){return;}for i in (1..6).rev(){self.notices[i]=self.notices[i-1];}self.notices[0]=Some(msg);}
    fn notification_rect(&self)->Rect{let w=340.min(self.c.fb.width-20);Rect{x:self.c.fb.width-w-10,y:53,w,h:(self.bar_y()-63).min(286)}}
    fn running_apps(&self)->[Option<App>;12]{let mut v=[None;12];let mut n=0;if let Some(a)=self.app{v[n]=Some(a);n+=1;}for s in self.background.iter().rev().flatten(){if n<12{v[n]=Some(s.app);n+=1;}}v}
    fn task_rect(&self)->Rect{let w=440.min(self.c.fb.width-20);let h=390.min(self.bar_y()-20);Rect{x:(self.c.fb.width-w)/2,y:(self.bar_y()-h)/2,w,h}}
    fn toggle_tasks(&mut self){self.context=None;self.notifications=false;self.menu=false;self.task_switch=!self.task_switch;serial::line("H5K: GUI_TASK_SWITCHER");self.draw();}
    fn cycle_task(&mut self){let n=self.alt_apps.iter().flatten().count();if n==0{return;}self.alt_index=(self.alt_index+1)%n;if let Some(a)=self.alt_apps[self.alt_index]{self.focus_task(a);serial::line("H5K: GUI_ALT_TAB");}}
    fn focus_task(&mut self,a:App){self.task_switch=false;self.context=None;self.notifications=false;self.select(a);}
    fn minimize_window(&mut self){if !self.window_command_allowed(0){serial::line("H5K: EXE16D_MINIMIZE_BLOCKED");self.draw();if self.app==Some(App::WinCopied){self.copied_geometry_metric();}return;}if self.app.is_some()&&!self.minimized{self.minimized=true;serial::line("H5K: GUI_MINIMIZED");let r=self.win;let animate=self.app!=Some(App::WinLive);self.draw();if animate{self.animate_window(r,false);}}}
    fn image_menu(&mut self,l:crate::http::Link){let w=242;let h=164;self.menu=false;self.notifications=false;self.task_switch=false;self.image_context=Some(l);self.context=Some((Rect{x:self.mx.min(self.c.fb.width.saturating_sub(w+4)),y:self.my.min(self.bar_y().saturating_sub(h+4)),w,h},true));serial::line("H5K: BROWSER_IMAGE_CONTEXT");self.draw();}
    fn right_click(&mut self){self.exe20_last_click=None;if self.exe20_approval.is_some()||self.picker.is_some()||self.power_menu||self.auth.stage!=0||self.mode_preview.is_some()||self.shell_notice.is_some()||self.drag.is_some()||self.resize.is_some(){return;}
        if self.app==Some(App::WinLive)&&!self.minimized{return;}
        if self.menu{if self.pin_target.is_some(){return;}let m=self.menu_rect();let apps=self.catalogue();for(i,a)in apps.iter().skip(self.menu_page*9).take(9).enumerate(){if Self::menu_tile(m,i).hit(self.mx,self.my){self.pin_toggle(*a);return;}}}
        self.menu=false;self.search_focus=false;self.notifications=false;self.task_switch=false;
        self.image_context=None;
        if self.app==Some(App::Browser)&&!self.minimized&&self.web_ok&&self.web_status==200&&!self.browser_settings{let r=self.win;let x=r.x+22;let right=r.x+r.w-14;let top=r.y+58+130+if self.browser_diagnostics{24}else{0};let floor=r.y+r.h-25;if self.mx>=x&&self.mx<right&&self.my>=top&&self.my<floor{let l=if self.web_text{self.page.image_hit(right.saturating_sub(x+13),top+3,floor,self.web_scroll,self.mx-x,self.my)}else if self.web_photo.is_some()&&self.source_len>0{Some(crate::http::Link{url:self.source,len:self.source_len})}else{None};if let Some(l)=l{self.image_menu(l);return;}}}
        let in_window=self.app.is_some()&&!self.minimized&&self.win.hit(self.mx,self.my);
        let w=242;let h=164;
        self.context=Some((Rect{x:self.mx.min(self.c.fb.width-w-4),y:self.my.min(self.bar_y()-h-4),w,h},in_window));
        serial::line("H5K: GUI_CONTEXT_MENU");self.draw();
    }
    fn context_action(&mut self,row:usize,window:bool){self.context=None;if let Some(l)=self.image_context.take(){match row{0=>self.open_web_image(l),1=>self.save_link_photo(l,false),2=>self.save_link_photo(l,true),3=>{self.url=l.url;self.url_len=l.len;self.page.form_focus=false;self.draw();},_=>self.draw()}return;}if window{match row{0=>self.minimize_window(),1=>self.maximize(),2=>self.snap(1),3=>self.snap(2),4=>self.window_close_command(),_=>self.draw()}}else{match row{0=>self.select(App::Files),1=>self.select(App::System),2=>self.theme(),3=>{self.alternate_wall=!self.alternate_wall;self.persist_appearance();self.draw();},4=>self.toggle_tasks(),_=>self.draw()}}}
    fn begin_drag(&mut self,ox:usize,oy:usize){
        use crate::compositor::{Area,DragLayer};
        self.drag=Some((ox,oy));self.drag_target=None;self.drag_layer=None;
        let r=self.win;let by=self.bar_y();
        if self.app==Some(App::WinLive)||!self.c.buffered||self.menu||self.shell_notice.is_some()||self.mode_preview.is_some(){return;}
        let Some(window)=self.c.capture(Area{x:r.x,y:r.y,w:r.w,h:r.h})else{return;};
        self.paint_scene(false);
        let Some(backdrop)=self.c.capture(Area{x:0,y:0,w:self.c.fb.width,h:by})else{self.draw();return;};
        // Rebuild the back buffer under the existing window. The dock stays
        // outside the cached region; normal drawing resumes on release.
        self.c.compose_window(&window,r.x,r.y,by,palette(self.dark));
        self.drag_layer=Some(DragLayer{backdrop,window,frames:0,pixels:0,tick:p::ticks().saturating_sub(2)});
        serial::line("H5K: COMPOSITOR_SURFACE_READY");
    }
    fn drag_frame(&mut self,force:bool){
        use crate::compositor::Area;
        let Some((nx,ny))=self.drag_target else{return;};
        if nx==self.win.x&&ny==self.win.y{self.drag_target=None;return;}
        let now=p::ticks();
        if self.drag_layer.as_ref().is_some_and(|l|!force&&!l.due(now)){return;}
        self.drag_target=None;self.cursor_hide();
        let old=self.win;let by=self.bar_y();
        let a=Area{x:old.x,y:old.y,w:old.w,h:old.h}.shadow().union(Area{x:nx,y:ny,w:old.w,h:old.h}.shadow()).clipped(self.c.fb.width,by);
        self.win.x=nx;self.win.y=ny;
        if let Some(l)=self.drag_layer.as_mut(){
            self.c.restore_area(&l.backdrop,a);self.c.compose_window(&l.window,nx,ny,by,palette(self.dark));self.c.present_rect(a.x,a.y,a.w,a.h);
            l.tick=now;l.frames+=1;l.pixels=l.pixels.saturating_add((a.w*a.h)as u64);
            if l.frames==1{serial::line("H5K: COMPOSITOR_CACHED_FRAME");}
            self.cursor_show();
        }else{
            self.damage=None;self.draw();
        }
    }
    fn finish_drag(&mut self){
        self.drag_frame(true);
        if let Some(l)=self.drag_layer.take(){serial::metric("H5K: COMPOSITOR_DRAG_FRAMES=",l.frames);serial::metric("H5K: COMPOSITOR_DAMAGE_PIXELS=",l.pixels);}
        self.drag_target=None;self.drag=None;serial::line("H5K: GUI_WINDOW_MOVED");if self.my<=5{self.snap(0);}else if self.mx<=5&&snap_rect(self.c.fb.width,self.bar_y(),1).is_some(){self.snap(1);}else if self.mx+6>=self.c.fb.width&&snap_rect(self.c.fb.width,self.bar_y(),2).is_some(){self.snap(2);}else{self.restore=self.win;self.draw();}
    }
    fn pointer_event(&mut self,e:crate::pointer::Event){
        self.cursor_hide();self.mouse=true;let (x,y)=e.position(self.mx,self.my,self.c.fb.width,self.c.fb.height);if self.app==Some(App::Browser)&&self.pending_js.as_ref().is_some_and(|p|p.work.worker_slice())&&(x!=self.mx||y!=self.my){serial::line("H5K: BROWSER_JS_QUEUE_POINTER_MOVED");}if self.auth.stage==0&&(x!=self.mx||y!=self.my||e.pressed&&!e.was||e.right&&!e.right_was){self.auth.guard.touch(p::ticks());}self.mx=x;self.my=y;if self.app==Some(App::WinLive){serial::metric("H5K: COMPAT1041_POINTER=",((x as u64)<<32)|y as u64);}let (pressed,was)=(e.pressed,e.was);
        if self.app==Some(App::Files)&&self.fs_view{serial::metric("H5K: EXE20_POINTER=",((x as u64)<<32)|y as u64);}
        if self.app==Some(App::WinCopied){
            serial::metric("H5K: EXE14_POINTER=",((x as u64)<<32)|y as u64);
            if !pressed&&was&&crate::trial::copied_message_view().is_none()&&!self.minimized&&!self.menu&&self.auth.stage==0&&self.drag.is_none()&&self.resize.is_none()&&!self.power_menu&&self.picker.is_none(){
                let point=self.copied_client_rect().and_then(|(r,sw,sh)|if r.hit(x,y){Some(((x-r.x)*sw/r.w,(y-r.y)*sh/r.h))}else{None});
                let result=crate::trial::copied_edit_release(point);self.copied_input_result(result);
            }
        }
        if (e.right&&!e.right_was)||(pressed&&!was){self.cancel_motion();self.cursor_hide();}
        if e.right&&!e.right_was{self.right_click();if !self.saved_valid{self.cursor_show();}return;}
        if self.resize.is_some(){if !pressed&&was{self.finish_resize(true);return;}if pressed{self.resize_preview();}if !self.saved_valid{self.cursor_show();}return;}
        if pressed&&!was{self.click();}
        if (pressed&&was)||(!pressed&&was){if let Some((ox,oy))=self.drag{let nx=self.mx.saturating_sub(ox).min(self.c.fb.width.saturating_sub(self.win.w));let ny=self.my.saturating_sub(oy).min(self.bar_y().saturating_sub(self.win.h));self.drag_target=Some((nx,ny));if pressed{self.drag_frame(false);}else{self.finish_drag();return;}}}
        if !pressed&&self.office_menu.is_none()&&self.drag.is_none()&&self.resize.is_none()&&!self.menu&&!self.minimized&&self.picker.is_none()&&!self.power_menu&&self.auth.stage==0{
            let hover=self.app.filter(|a|Self::zoom_index(*a).is_some()).and_then(|a|{let cmds=Self::ribbon_commands(a,self.ribbon_current(a));(0..cmds.len()).find(|&i|ribbon_command_rect(self.win,cmds.len(),i).hit(x,y)).map(|i|(a,i))});
            if hover!=self.ribbon_hover{self.ribbon_hover=hover;self.draw();}
        }
        if !self.saved_valid{self.cursor_show();}
    }
}
fn draw_ip(c:&Canvas,x:usize,y:usize,ip:[u8;4],color:Color){let mut b=[0u8;15];let mut n=0;for(i,v)in ip.iter().enumerate(){if i!=0{b[n]=b'.';n+=1;}if *v>=100{b[n]=b'0'+*v/100;n+=1;}if *v>=10{b[n]=b'0'+(*v/10)%10;n+=1;}b[n]=b'0'+*v%10;n+=1;}if let Ok(s)=core::str::from_utf8(&b[..n]){c.text(x,y,s,color);}}
fn ascii(key:u8,shift:bool)->Option<u8>{
    let mut b=match key{0x02..=0x0b=>b"1234567890"[(key-2)as usize],0x10..=0x19=>b"qwertyuiop"[(key-0x10)as usize],0x1e..=0x26=>b"asdfghjkl"[(key-0x1e)as usize],0x2c..=0x32=>b"zxcvbnm"[(key-0x2c)as usize],0x39=>b' ',0x0c=>b'-',0x0d=>b'=',0x33=>b',',0x34=>b'.',0x35=>b'/',0x27=>b';',0x28=>b'\'',_=>return None};
    if shift{b=match b{b'a'..=b'z'=>b.to_ascii_uppercase(),b'1'=>b'!',b'2'=>b'"',b'3'=>b'#',b'4'=>b'$',b'5'=>b'%',b'6'=>b'^',b'7'=>b'&',b'8'=>b'*',b'9'=>b'(',b'0'=>b')',b'-'=>b'_',b'='=>b'+',b','=>b'<',b'.'=>b'>',b'/'=>b'?',b';'=>b':',b'\''=>b'@',_=>b};}Some(b)
}
fn wait_write()->bool{for _ in 0..10000{if p::input(0x64)&2==0{return true;}}false}
fn command(b:u8)->bool{if wait_write(){p::out(0x64,b);true}else{false}}
fn data(b:u8)->bool{if wait_write(){p::out(0x60,b);true}else{false}}
fn mouse_cmd(b:u8)->bool{if !command(0xd4)||!data(b){return false;}for _ in 0..100000{let status=p::input(0x64);if status&1!=0{let v=p::input(0x60);if status&0x20!=0{return v==0xfa;}}}false}
fn init_input()->bool{
    for _ in 0..64{if p::input(0x64)&1==0{break;}p::input(0x60);}
    command(0xae);command(0xa8);
    // UEFI Q35 commonly leaves set-1 translation enabled. Explicitly set it.
    if command(0x20){for _ in 0..10000{if p::input(0x64)&1!=0{let cfg=p::input(0x60);if command(0x60){data((cfg|0x40)&!0x33);}break;}}}
    mouse_cmd(0xf6)&&mouse_cmd(0xf4)
}

pub fn run(fb:Framebuffer,ram:u64,nics:u32,files:Files,tasks:Tasks,mut store:Store)->!{
    let mut canvas=Canvas::new(fb);if let Some((mode,scale))=store.display_settings(){if let Some(actual)=(if crate::display::native_preview(fb){Some(fb)}else{crate::display::set_mode(fb,mode)}).or_else(||if Canvas::supported(fb,scale){Some(fb)}else{None}){canvas=Canvas::scaled(actual,scale);serial::line("H5K: DISPLAY_SETTINGS_RESTORED");serial::metric("H5K: DISPLAY_SCALE=",canvas.scale as u64);}}else if crate::boot::vmware()&&fb.width>=1600&&Canvas::supported(fb,125){canvas=Canvas::scaled(fb,125);}let fb=canvas.fb;
    if fb.width<640||fb.height<480{serial::line("H5K: FAIL DESKTOP_RESOLUTION");crate::kernel::halt();}
    let w=if crate::boot::vmware(){900}else{560}.min(fb.width.saturating_sub(108));let h=if crate::boot::vmware(){640}else{365}.min(dock_top(fb.height).saturating_sub(12));let win=if fb.width>=1600{office_default(fb.width,dock_top(fb.height))}else{Rect{x:(fb.width-w)/2+20,y:(dock_top(fb.height).saturating_sub(h))/2,w,h}};
    let mut cache=[EMPTY_FILE;FILE_COUNT];cache[0]=FileSlot{data:files.data,len:files.len,present:files.present};
    for i in 1..FILE_COUNT{if let Some((present,data,len))=store.load(i){cache[i]=FileSlot{data,len,present};}}
    let _=store.load(0);
    let mut url=[0;crate::http::URL_CAP];let default=b"http://10.0.2.200:8080/hello.exe";url[..default.len()].copy_from_slice(default);
    if !crate::hardware::self_test(){serial::line("H5K: FAIL HW8_INVENTORY_MODEL");crate::kernel::halt();}let hardware=crate::hardware::scan();crate::hardware::log(&hardware);let hardware_capacity=store.data_capacity_bytes();
    let auth=Auth::new(&store);let prefs=store.browser_settings();let appearance=store.appearance();let mut auth=auth;if let Some(flags)=appearance{auth.dark=flags&1!=0;}let mut ui=Ui{exe20_approval:None,exe20_last_click:None,copied_window:None,pending_js:None,deferred_graphics:None,pending_images:None,image_queue_active:false,native:core::array::from_fn(|_|NativeState::new()),menu_page:0,menu_category:0,pins:PINNED.map(Some),pin_target:None,ribbon_hover:None,office_menu:None,native_tick:0,picker:None,office_zoom:[100;4],ribbon_tab:[1;4],slides:crate::office_pages::Pages::new(),pdf:crate::office_pages::Pages::new(),slides_native:None,pdf_native:None,slides_title:true,pdf_title:true,slides_present:false,pages_msg:"Type title or body; Tab switches field",rmm:crate::rmm_agent::Agent::new(),power_menu:false,power_pending:None,power_msg:"Choose a power action",sheet_changed:false,sheet_native:None,update_info:None,update_hash:[0;64],update_len:0,update_msg:"Attach optional Hi5Update media while powered off",update_rollback_pending:false,runtime:crate::runtime::Runtime::desktop(),rt_selected:None,rt_scroll:0,rt_msg:"Launch a native sample to test the runtime",rt_refresh:0,hi5fs:None,fs_view:false,fs_cwd:crate::hi5fs::DOCUMENTS,fs_selected:None,fs_scroll:0,fs_line:[0;192],fs_len:0,fs_msg:"Mount or initialise the native volume",fs_preview:alloc::vec::Vec::new(),fs_confirm:None,file_clip:None,word_native:None,word_find:false,word_query:[0;64],word_query_len:0,motion:None,explorer_grid:false,file_search:[0;32],file_search_len:0,file_search_focus:false,resize:None,outline:None,context:None,image_context:None,notifications:false,notices:[None;6],task_switch:false,alt:false,alt_apps:[None;12],alt_index:0,drag_layer:None,drag_target:None,mode_preview:None,net_status:"Network not configured",net_auto_done:false,damage:None,alternate_wall:appearance.is_some_and(|f|f&2!=0),settings_tab:0,hardware,hardware_scroll:0,hardware_capacity,explorer_tab:0,search:[0;32],search_len:0,search_focus:false,shell_notice:None,last_minute:u64::MAX,word_clip:alloc::vec::Vec::new(),word:crate::office::Word::new(),word_slot:0,word_loaded:false,word_msg:"New document",word_scroll:0,auth,auto_graphics:prefs&8==0,auto_script:prefs&4==0,adblock:prefs&16==0,pending_post:None,script_nav_depth:0,browser_settings:false,browser_diagnostics:prefs&2!=0,tabs:[crate::http::EMPTY_LINK;4],tab_csp:core::array::from_fn(|_|alloc::vec::Vec::new()),tab_count:1,tab_index:0,page:unsafe{&mut *ptr::addr_of_mut!(crate::webpage::PAGE)},live_js:core::array::from_fn(|_|None),hi5script:core::array::from_fn(|_|None),live_used:[0;4],live_clock:0,history:[crate::http::EMPTY_LINK;16],history_len:0,history_pos:0,history_replay:false,web_status:0,web_links:[crate::http::EMPTY_LINK;8],web_link_count:0,web_scroll:0,web_text:false,background:[None;11],display_msg:"Select a supported display mode",package_installed:false,store_msg:"F12 opens Hi5Store",c:canvas,app:None,minimized:false,menu:false,dark:appearance.is_some_and(|f|f&1!=0),ram,nics,files,tasks,mx:fb.width/2,my:fb.height/2,mouse:false,saved:[0;256],saved_valid:false,win,restore:win,maximized:false,drag:None,term:Terminal::new(),sheet:crate::sheet::Sheet::new(),sheet_result:0,sheet_cell:0,sheet_edit:[0;crate::sheet::INPUT],sheet_len:0,sheet_msg:"Select cell and type value or formula",pe_report:crate::imports::Report::default(),rebase:crate::relocate::Report::default(),store,note:[0;CAP],note_len:0,dirty:false,save_status:0,ctrl:false,file:0,cache,nic:None,url,url_len:default.len(),web:unsafe{&mut *ptr::addr_of_mut!(WEB_BUFFER)},source:[0;crate::http::URL_CAP],source_len:0,web_len:0,web_photo:None,web_ok:false,web_msg:"Offline until Go is pressed"};
    crate::display::log_adapter();crate::display::log_runtime(ui.c.physical);crate::net::log_adapters();if appearance.is_some(){serial::line("H5K: APPEARANCE_RESTORED");}
    ui.mouse=init_input();serial::line(if ui.mouse{"H5K: PS2_MOUSE_ACK"}else{"H5K: PS2_MOUSE_UNAVAILABLE"});
    if crate::pointer::init(){ui.mouse=true;serial::line("H5K: ABS_POINTER_READY");}else{serial::line("H5K: REL_POINTER_READY");}
    serial::line(if ui.c.buffered{"H5K: DOUBLE_BUFFER_OK"}else{"H5K: DIRECT_RENDER_FALLBACK"});
    ui.draw();if ui.auth.stage==1{serial::line("H5K: ACCOUNT_SETUP_READY");}else if ui.auth.stage==7{serial::line("H5K: ACCOUNT_LOGIN_READY");}serial::line("H5K: FRAMEBUFFER_OK");serial::line("H5K: DESKTOP_READY");
    p::timer_init();let start=p::ticks();while p::ticks().wrapping_sub(start)<3{p::wait_tick();}
    serial::line("H5K: TIMER_IRQ_OK");if !crate::trial::direct_launcher_probe(){serial::line("H5K: FAIL CHROME64_ENTRY_TEST");crate::kernel::halt();}if !crate::x86_trial::self_test(){serial::line("H5K: FAIL PE32_RUNTIME_TEST");crate::kernel::halt();}
    if !crate::live_registry::self_test()||crate::x86_trial::shared_registry_probe(crate::live_registry::Hive::new(),true).and_then(crate::trial::shared_registry_probe).and_then(|h|crate::x86_trial::shared_registry_probe(h,false)).is_err(){serial::line("H5K: FAIL LIVE_REGISTRY_TEST");crate::kernel::halt();}
    serial::line("H5K: SHARED_REGISTRY_ABI_OK");
    if !crate::pe32_pages::self_test(){serial::line("H5K: FAIL PE32_PAGES_TEST");crate::kernel::halt();}
    serial::line("H5K: PE32_SPARSE_PAGES_OK");
    if !crate::x86_trial::sparse_probe(){serial::line("H5K: FAIL PE32_SPARSE_EXECUTION_TEST");crate::kernel::halt();}
    if !crate::x86_trial::io_probe(){serial::line("H5K: FAIL PE32_FILES_VM_TEST");crate::kernel::halt();}
    if !crate::x86_trial::thread_probe(){serial::line("H5K: FAIL PE32_THREAD_TEST");crate::kernel::halt();}
    if !crate::x86_trial::process_probe(){serial::line("H5K: FAIL PE32_CHILD_PROCESS_TEST");crate::kernel::halt();}
    if !crate::x86_trial::sync_probe(){serial::line("H5K: FAIL PE32_SYNC_OBJECT_TEST");crate::kernel::halt();}
    if !crate::x86_trial::msi_native_probe(){serial::line("H5K: FAIL PE32_MSI_NATIVE_ACTION_TEST");crate::kernel::halt();}
    if !crate::x86_trial::startup_probe(){serial::line("H5K: FAIL PE32_STARTUP_CLOCK_API_TEST");crate::kernel::halt();}
    if !crate::x86_trial::critical_probe(){serial::line("H5K: FAIL PE32_CRITICAL_SECTION_TEST");crate::kernel::halt();}
    if !crate::x86_trial::fls_probe(){serial::line("H5K: FAIL PE32_FLS_API_TEST");crate::kernel::halt();}
    if !crate::x86_trial::sparse_vm_probe(){serial::line("H5K: FAIL PE32_SPARSE_VM_TEST");crate::kernel::halt();}
    if !crate::x86_trial::installer_startup_probe(){serial::line("H5K: FAIL PE32_INSTALLER_STARTUP_TEST");crate::kernel::halt();}
    if !crate::x86_trial::chrome_entry_probe(){serial::line("H5K: FAIL PE32_CHROME_ENTRY_DIAGNOSTIC");crate::kernel::halt();}
    if !crate::runtime::self_test(){serial::line("H5K: FAIL NATIVE_RUNTIME_TEST");crate::kernel::halt();}serial::line("H5K: NATIVE_RUNTIME_OK");if !crate::net::self_test()||!crate::http::navigation_test()||!crate::account::self_test()||!crate::account::session_test()||!crate::webpage::self_test()||!crate::webpolicy::self_test()||!crate::webmedia::self_test()||!crate::cookies::self_test(){serial::line("H5K: FAIL NETWORK_FORMAT_TEST");crate::kernel::halt();}serial::line("H5K: SECURITY2_SESSION_POLICY_OK");serial::line("H5K: NET_FORMAT_TEST_OK");serial::line("H5K: HI5SCRIPT_NATIVE_PAGE_OK");serial::line("H5K: BROWSER_LAYOUT_SELFTEST_OK");if crate::heap::capacity()>=512*1024*1024{serial::line("H5K: WEB_CORE_JS_HIGH_MEMORY_BEGIN");if !crate::webjs::self_test(){serial::line("H5K: FAIL WEB_CORE_JS_HIGH_MEMORY_TEST");crate::kernel::halt();}serial::line("H5K: WEB_CORE_JS_HIGH_MEMORY_OK");}if !crate::rmm_protocol::self_test(){serial::line("H5K: FAIL RMM_PROTOCOL");crate::kernel::halt();}serial::line("H5K: RMM_PROTOCOL_OK");serial::line("H5K: KERNEL_READY");
    let mut ext=false;
    loop{if ui.auth.stage==0&&ui.auth.account.is_some()&&ui.auth.guard.idle(p::ticks()){ui.lock_account_for(crate::account::Event::IdleLocked);}match ui.tasks.dispatch(){
        0=>{for _ in 0..32{let st=p::input(0x64);if st&1==0{break;}let b=p::input(0x60);if st&0x20!=0{
            if let Some((dx,dy,pressed,was,right,right_was))=mouse_byte(b){ui.move_pointer(dx,dy,pressed,was,right,right_was);}
        }else if b==0xe0{ext=true;}else{if !ext{ui.key(b);}else if ui.picker.is_some(){if b&0x80==0{ui.picker_extended(b);}}else if b==0x53&&ui.ctrl&&ui.alt&&ui.app!=Some(App::WinLive){ui.open_power();}else if ui.power_menu||ui.auth.stage!=0{ }else if ui.app==Some(App::WinLive)&&b&0x80==0{let vk=match b{0x48=>38,0x50=>40,0x4b=>37,0x4d=>39,0x47=>36,0x4f=>35,0x49=>33,0x51=>34,0x53=>46,_=>0};if vk!=0{crate::trial::live_modifiers(ui.term.shift,ui.ctrl,ui.alt);crate::trial::live_key(vk,None);if !crate::trial::live_active(){ui.winlive_finished();}else{ui.draw();}}}else if ui.app==Some(App::System)&&ui.settings_tab==6&&b&0x80==0{ui.auth.guard.touch(p::ticks());if b==0x49||b==0x48{ui.hardware_scroll=ui.hardware_scroll.saturating_sub(if b==0x49{ui.hardware_rows()}else{1});ui.draw();}else if b==0x51||b==0x50{ui.hardware_scroll=(ui.hardware_scroll+if b==0x51{ui.hardware_rows()}else{1}).min(ui.hardware.devices.len().saturating_sub(ui.hardware_rows()));ui.draw();}}else if ui.app==Some(App::TaskManager)&&b&0x80==0{if b==0x49||b==0x48{ui.rt_scroll=ui.rt_scroll.saturating_sub(if b==0x49{ui.runtime_rows()}else{1});ui.draw();}else if b==0x51||b==0x50{ui.rt_scroll=(ui.rt_scroll+if b==0x51{ui.runtime_rows()}else{1}).min(ui.runtime.info().len().saturating_sub(ui.runtime_rows()));ui.draw();}}else if ui.app==Some(App::Files)&&ui.fs_view&&b&0x80==0{if b==0x49||b==0x48{ui.fs_scroll=ui.fs_scroll.saturating_sub(if b==0x49{ui.fs_rows()}else{1});ui.draw();ui.exe20_click_points();serial::metric("H5K: EXE28_FM_PAGE=",ui.fs_scroll as u64);}else if b==0x51||b==0x50{ui.fs_scroll=(ui.fs_scroll+if b==0x51{ui.fs_rows()}else{1}).min(ui.fs_ids().len().saturating_sub(ui.fs_rows()));ui.draw();ui.exe20_click_points();serial::metric("H5K: EXE28_FM_PAGE=",ui.fs_scroll as u64);}}else if ui.app==Some(App::Word)&&b&0x80==0&&!ui.word_find{ui.word_extended(b);}else if ui.app==Some(App::Sheet)&&b&0x80==0&&!ui.minimized&&!ui.menu{ui.sheet_extended(b);}else if matches!(ui.app,Some(App::Slides|App::Pdf))&&b&0x80==0&&!ui.minimized&&!ui.menu{if matches!(b,0x48|0x4b|0x49|0x50|0x4d|0x51){let pdf=ui.app==Some(App::Pdf);let later=matches!(b,0x50|0x4d|0x51);if ui.ctrl&&!ui.slides_present&&matches!(b,0x48|0x50){ui.pages_action(if pdf{if later{9}else{8}}else if later{10}else{9},pdf);}else{ui.pages_model_mut(pdf).step(later);ui.draw();}}}else if ui.app==Some(App::Browser)&&ui.web_text&&b&0x80==0{if b==0x49||b==0x48{ui.web_scroll=ui.web_scroll.saturating_sub(if b==0x49{5}else{1});ui.draw();}else if b==0x51||b==0x50{let before=ui.web_scroll;ui.web_scroll=(ui.web_scroll+if b==0x51{5}else{1}).min(ui.page.rows(ui.win.w.saturating_sub(49)).saturating_sub(1));if ui.pending_js.is_some()&&ui.web_scroll!=before{serial::line("H5K: BROWSER_JS_QUEUE_SCROLL_OK");}if ui.pending_images.is_some()&&ui.web_scroll!=before{serial::line("H5K: BROWSER_IMAGE_QUEUE_SCROLL_OK");}ui.draw();}}else if ui.app==Some(App::Terminal)&&ui.term.result==24{if b==0x49{ui.term.scroll=ui.term.scroll.saturating_sub(5);ui.draw();}else if b==0x51{let n=crate::trial::output_bytes().iter().filter(|c|**c==10).count();ui.term.scroll=(ui.term.scroll+5).min(n.saturating_sub(1));ui.draw();}}ext=false;}}}
        1=>{if ui.mode_preview.is_some_and(|v|p::ticks()>=v.2){ui.finish_mode(false);}
            if ui.drag.is_some(){ui.drag_frame(false);}else if ui.resize.is_none(){ui.motion_tick();}
            for _ in 0..32{let Some(e)=crate::pointer::next()else{break;};ui.pointer_event(e);}
            if crate::boot::vmware()&&ui.auth.stage==0&&!ui.power_menu&&!ui.net_auto_done&&ui.mode_preview.is_none(){ui.net_auto_done=true;if crate::net::adapter_supported(){ui.connect_net();}else{ui.net_status="No supported Intel E1000 adapter";ui.draw();}}
            if ui.auth.stage==0&&ui.drag.is_none()&&ui.resize.is_none(){
                let tick=crate::platform::ticks();ui.media_tick(tick);if ui.native[8].deadline>0&&tick>=ui.native[8].deadline{ui.native[8].deadline=0;ui.native[8].msg=alloc::string::String::from("Timer complete");ui.notify("Hi5Clock timer complete");ui.draw();}
                if ui.app==Some(App::Native(8))&&!ui.minimized&&tick/100!=ui.native_tick{ui.native_tick=tick/100;ui.draw();}
                else if ui.app!=Some(App::WinLive)&&crate::security::now().is_some_and(|t|t/60!=ui.last_minute){ui.draw();}
            }
            if ui.auth.stage==0&&!ui.power_menu&&!ui.rmm.entering&&ui.rmm.credentials.is_some()&&p::ticks()>=ui.rmm.next&&ui.drag.is_none()&&ui.resize.is_none()&&ui.mode_preview.is_none()&&ui.app!=Some(App::WinLive){ui.rmm_ping(false);}
            if ui.auth.stage==0&&!ui.power_menu{ui.runtime.run_turn();if ui.app==Some(App::TaskManager)&&!ui.minimized&&ui.drag.is_none()&&ui.resize.is_none()&&ui.mode_preview.is_none()&&ui.context.is_none()&&!ui.menu&&!ui.notifications&&!ui.task_switch&&p::ticks().saturating_sub(ui.rt_refresh)>=50{ui.rt_refresh=p::ticks();ui.draw();}}
            ui.isolated_browser_tick();ui.browser_js_tick();ui.browser_timer_tick();ui.browser_image_tick();
            if ui.auth.stage==0&&!ui.power_menu&&ui.app==Some(App::WinLive){crate::trial::live_modifiers(ui.term.shift,ui.ctrl,ui.alt);crate::trial::live_tick();if !crate::trial::live_active(){ui.winlive_finished();}}else{core::hint::spin_loop();}},_=>p::wait_tick(),
    }}
}

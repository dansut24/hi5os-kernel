//! Bounded single-thread Win32 object/message foundation; no fabricated GUI rendering.
#[derive(Clone,Copy)]struct Class{atom:u16,proc:u64,name:[u8;64],len:usize}
const CLASS:Class=Class{atom:0,proc:0,name:[0;64],len:0};
#[derive(Clone,Copy)]struct Window{handle:u64,atom:u16,parent:u64,rect:[i32;4],visible:bool,menu:u64,id:u64,user:u64,style:u32,ex:u32,proc:u64,topmost:bool}
const WINDOW:Window=Window{handle:0,atom:0,parent:0,rect:[0;4],visible:false,menu:0,id:0,user:0,style:0,ex:0,proc:0,topmost:false};
#[derive(Clone,Copy,PartialEq,Debug)]pub struct Message{pub hwnd:u64,pub id:u32,pub wparam:u64,pub lparam:u64}
const MSG:Message=Message{hwnd:0,id:0,wparam:0,lparam:0};
pub const CLASS_LIMIT:usize=64;
pub const WINDOW_LIMIT:usize=64;
pub struct Desktop{classes:[Class;CLASS_LIMIT],windows:[Window;WINDOW_LIMIT],q:[Message;128],head:usize,len:usize,next:u64,focus:u64,zorder:[u64;WINDOW_LIMIT],active:u64}
impl Desktop{
    pub const fn new()->Self{Self{classes:[CLASS;CLASS_LIMIT],windows:[WINDOW;WINDOW_LIMIT],q:[MSG;128],head:0,len:0,next:1,focus:0,zorder:[0;WINDOW_LIMIT],active:0}}
    pub fn register(&mut self,name:&[u8],proc:u64)->Option<u16>{
        if name.is_empty()||name.len()>64||!name.iter().all(|c|(32..127).contains(c))||proc==0||self.classes.iter().any(|c|c.atom!=0&&c.name[..c.len].eq_ignore_ascii_case(name)){return None;}
        let i=self.classes.iter().position(|c|c.atom==0)?;let atom=(i+1)as u16;let c=&mut self.classes[i];c.atom=atom;c.proc=proc;c.len=name.len();c.name[..name.len()].copy_from_slice(name);Some(atom)
    }
    /// Remove a registered class only when no live windows reference it.
    pub fn unregister(&mut self,atom:u16)->Result<(),u32>{
        let i=self.classes.iter().position(|c|atom!=0&&c.atom==atom).ok_or(1411u32)?;
        if self.windows.iter().any(|w|w.handle!=0&&w.atom==atom){return Err(1412);}
        self.classes[i]=CLASS;Ok(())
    }
    pub fn class_slots_free(&self)->usize{self.classes.iter().filter(|c|c.atom==0).count()}
    pub fn atom(&self,name:&[u8])->Option<u16>{self.classes.iter().find(|c|c.atom!=0&&c.name[..c.len].eq_ignore_ascii_case(name)).map(|c|c.atom)}
    pub fn visible(&self,h:u64)->bool{self.window(h).is_some_and(|i|self.windows[i].visible)}
    fn window(&self,h:u64)->Option<usize>{if h==0{return None;}self.windows.iter().position(|w|w.handle==h)}
    pub fn create(&mut self,atom:u16,parent:u64,rect:[i32;4])->Option<u64>{
        self.create_mode(atom,parent,rect,true)
    }
    pub fn create_sync(&mut self,atom:u16,parent:u64,rect:[i32;4])->Option<u64>{
        self.create_mode(atom,parent,rect,false)
    }
    fn create_mode(&mut self,atom:u16,parent:u64,rect:[i32;4],queued:bool)->Option<u64>{
        if atom==0||!self.classes.iter().any(|c|c.atom==atom)||parent!=0&&self.window(parent).is_none()||rect[2]<0||rect[3]<0||rect[2]>16384||rect[3]>16384||self.len==128{return None;}
        let i=self.windows.iter().position(|w|w.handle==0)?;let h=self.next;self.next=self.next.checked_add(1)?;
        self.windows[i]=Window{handle:h,atom,parent,rect,visible:false,..WINDOW};let n=self.zorder.iter().position(|v|*v==0)?;self.zorder[n]=h;if queued{self.post(Message{hwnd:h,id:1,wparam:0,lparam:0});}Some(h)
    }
    pub fn class_proc(&self,a:u16)->Option<u64>{self.classes.iter().find(|c|c.atom==a&&a!=0).map(|c|c.proc)}
    pub fn procedure(&self,h:u64)->Option<u64>{let w=self.windows[self.window(h)?];if w.proc!=0{Some(w.proc)}else{self.class_proc(w.atom)}}
    pub fn set_proc(&mut self,h:u64,proc:u64)->Option<u64>{if proc==0{return None;}let old=self.procedure(h)?;let i=self.window(h)?;self.windows[i].proc=proc;Some(old)}
    pub fn set_long(&mut self,h:u64,index:i32,value:u64)->Option<u64>{let i=self.window(h)?;let w=&mut self.windows[i];match index{-21=>{let old=w.user;w.user=value;Some(old)},-16=>{let old=w.style;w.style=value as u32;w.visible=w.style&0x10000000!=0;Some(old as u64)},-20=>{let old=w.ex;w.ex=value as u32;Some(old as u64)},-12=>{let old=w.id;w.id=value;Some(old)},_=>None}}
    pub fn child_id(&self,h:u64,id:u64)->Option<u64>{self.windows.iter().find(|w|w.handle!=0&&w.parent==h&&w.id==id).map(|w|w.handle)}
    pub fn handle_at(&self,i:usize)->Option<u64>{self.windows.get(i).map(|w|w.handle).filter(|h|*h!=0)}
    pub fn show(&mut self,h:u64,visible:bool)->bool{
        let Some(i)=self.window(h)else{return false;};if self.len==128{return false;}
        // ShowWindow/SetWindowPlacement and GWL_STYLE share one visibility
        // state. Otherwise a later unrelated style change (e.g. disabling
        // an owner for a modal dialog) can silently hide a shown window.
        let w=&mut self.windows[i];w.visible=visible;
        if visible{w.style|=0x10000000;}else{w.style&=!0x10000000;if self.active==h{self.active=0;}}
        self.post(Message{hwnd:h,id:0x18,wparam:visible as u64,lparam:0})
    }
    pub fn rect(&self,h:u64)->Option<[i32;4]>{Some(self.windows[self.window(h)?].rect)}
    pub fn configure(&mut self,h:u64,style:u32,ex:u32,menu_or_id:u64)->bool{
        let Some(i)=self.window(h)else{return false;};let w=&mut self.windows[i];
        w.style=style;w.ex=ex;w.visible=style&0x10000000!=0;w.topmost=ex&8!=0;
        if w.parent==0{w.menu=menu_or_id;}else{w.id=menu_or_id;}true
    }
    pub fn parent(&self,h:u64)->Option<u64>{Some(self.windows[self.window(h)?].parent)}
    // Retain the old screen origin while changing the logical parent.
    // Reject all relationship cycles before mutating any window record.
    pub fn reparent(&mut self,h:u64,parent:u64)->Option<u64>{
        let i=self.window(h)?;let old=self.windows[i].parent;
        if parent==old{return Some(old);}
        let mut cur=parent;
        for _ in 0..WINDOW_LIMIT{
            if cur==0{break;}if cur==h{return None;}
            cur=self.windows[self.window(cur)?].parent;
        }
        if cur!=0{return None;}
        let screen=self.screen_rect(h)?;
        let origin=if parent==0{[0,0]}else{let p=self.screen_rect(parent)?;[p[0],p[1]]};
        let x=screen[0].checked_sub(origin[0])?;let y=screen[1].checked_sub(origin[1])?;
        let w=&mut self.windows[i];w.parent=parent;w.rect[0]=x;w.rect[1]=y;
        Some(old)
    }
    pub fn enabled(&self,h:u64)->Option<bool>{Some(self.windows[self.window(h)?].style&0x08000000==0)}
    pub fn relative(&self,h:u64,rel:u32)->Option<u64>{
        let i=self.window(h)?;let w=self.windows[i];
        let group=if w.style&0x40000000!=0{w.parent}else{0};
        let same=|v:u64|self.window(v).is_some_and(|j|{let q=self.windows[j];(if q.style&0x40000000!=0{q.parent}else{0})==group});
        let pos=self.z_index(h)?;
        Some(match rel{
            0=>self.zorder.iter().rev().copied().find(|v|same(*v)).unwrap_or(0),
            1=>self.zorder.iter().copied().find(|v|same(*v)).unwrap_or(0),
            2=>self.zorder[..pos].iter().rev().copied().find(|v|same(*v)).unwrap_or(0),
            3=>self.zorder[pos+1..].iter().copied().find(|v|same(*v)).unwrap_or(0),
            4=>if w.style&0x40000000==0{w.parent}else{0},
            5=>self.zorder.iter().rev().copied().find(|v|self.child_parent(*v)==Some(h)).unwrap_or(0),
            6=>self.zorder.iter().rev().copied().find(|v|self.window(*v).is_some_and(|j|{let q=self.windows[j];q.parent==h&&q.style&0x40000000==0&&q.visible&&q.style&0x08000000==0})).unwrap_or(0),
            _=>return None,
        })
    }
    pub fn menu(&self,h:u64)->Option<u64>{Some(self.windows[self.window(h)?].menu)}
    pub fn set_menu(&mut self,h:u64,menu:u64)->bool{let Some(i)=self.window(h)else{return false;};if self.windows[i].parent!=0{return false;}self.windows[i].menu=menu;true}
    pub fn id(&self,h:u64)->Option<u64>{Some(self.windows[self.window(h)?].id)}
    pub fn class_name(&self,h:u64)->Option<&[u8]>{
        let atom=self.windows[self.window(h)?].atom;
        self.classes.iter().find(|c|c.atom==atom).map(|c|&c.name[..c.len])
    }
    // A WS_CHILD relationship is distinct from a top-level popup owner.
    pub fn child_parent(&self,h:u64)->Option<u64>{
        let w=&self.windows[self.window(h)?];Some(if w.style&0x40000000!=0{w.parent}else{0})
    }
    pub fn is_child(&self,parent:u64,child:u64)->bool{
        if self.window(parent).is_none()||parent==child{return false;}
        let mut h=child;for _ in 0..WINDOW_LIMIT{
            let Some(p)=self.child_parent(h)else{return false;};
            if p==0{return false;}if p==parent{return true;}h=p;
        }false
    }
    pub fn ancestor(&self,h:u64,kind:u32)->Option<u64>{
        self.window(h)?;
        if kind==1{return self.child_parent(h);}
        if !matches!(kind,2|3){return None;}
        let mut cur=h;for _ in 0..WINDOW_LIMIT{
            let p=if kind==2{self.child_parent(cur)?}else{self.parent(cur)?};
            if p==0{return Some(cur);}cur=p;
        }None
    }
    pub fn dialog_item(&self,h:u64,id:u32)->Option<u64>{
        self.window(h)?;
        self.windows.iter().find(|w|w.handle!=0&&w.parent==h&&w.style&0x40000000!=0&&w.id as u32==id).map(|w|w.handle)
    }
    pub fn long(&self,h:u64,index:i32)->Option<u64>{if index==-4{return self.procedure(h);}let w=self.windows[self.window(h)?];match index{-21=>Some(w.user),-16=>Some(w.style as u64),-20=>Some(w.ex as u64),-12=>Some(w.id),_=>None}}
    pub fn set_user(&mut self,h:u64,value:u64)->Option<u64>{let i=self.window(h)?;let old=self.windows[i].user;self.windows[i].user=value;Some(old)}
    pub fn screen_rect(&self,h:u64)->Option<[i32;4]>{
        let w=self.windows[self.window(h)?];let mut x=w.rect[0];let mut y=w.rect[1];let mut parent=w.parent;
        for _ in 0..WINDOW_LIMIT{if parent==0{return Some([x,y,x.checked_add(w.rect[2])?,y.checked_add(w.rect[3])?]);}let p=self.windows[self.window(parent)?];x=x.checked_add(p.rect[0])?;y=y.checked_add(p.rect[1])?;parent=p.parent;}None
    }
    // Roll back a rejected creation subtree without claiming WM_DESTROY delivery.
    pub fn discard_tree(&mut self,h:u64)->bool{
        if self.window(h).is_none(){return false;}
        while let Some(child)=self.windows.iter().find(|w|w.handle!=0&&w.parent==h).map(|w|w.handle){if !self.discard_tree(child){return false;}}
        self.destroy(h)
    }
    // Geometry and focus state only; resize/focus notification delivery and paint remain separate.
    pub fn move_window(&mut self,h:u64,x:i32,y:i32,w:i32,height:i32)->bool{
        let Some(i)=self.window(h)else{return false;};if w<0||height<0||w>16384||height>16384{return false;}
        self.windows[i].rect=[x,y,w,height];true
    }
    // Logical z-order is bottom to top. Only sibling-relative insertion is allowed.
    pub fn position_valid(&self,h:u64,after:u64,r:[i32;4],flags:u32)->bool{
        let Some(i)=self.window(h)else{return false;};let w=&self.windows[i];
        if flags&1==0&&(r[2]<0||r[3]<0||r[2]>16384||r[3]>16384){return false;}
        if flags&2==0&&(r[0].checked_add(if flags&1!=0{w.rect[2]}else{r[2]}).is_none()||r[1].checked_add(if flags&1!=0{w.rect[3]}else{r[3]}).is_none()){return false;}
        if flags&4==0&&!matches!(after,0|1|u64::MAX|0xfffffffffffffffe|0xffffffff|0xfffffffe){
            if after==h||self.window(after).is_none_or(|j|self.windows[j].parent!=w.parent){return false;}
        }true
    }
    pub fn position(&mut self,h:u64,after:u64,r:[i32;4],flags:u32)->bool{
        if !self.position_valid(h,after,r,flags){return false;}
        let i=self.window(h).unwrap();let parent=self.windows[i].parent;
        if flags&4==0{
            let Some(old)=self.zorder.iter().position(|v|*v==h)else{return false;};
            self.zorder.copy_within(old+1..WINDOW_LIMIT,old);self.zorder[WINDOW_LIMIT-1]=0;
            let n=self.zorder.iter().position(|v|*v==0).unwrap_or(WINDOW_LIMIT-1);
            let topmost=match after{u64::MAX|0xffffffff=>true,1|0xfffffffffffffffe|0xfffffffe=>false,0=>self.windows[i].topmost,_=>self.window(after).is_some_and(|j|self.windows[j].topmost)};
            let at=match after{
                1=>0,
                0|u64::MAX|0xfffffffffffffffe|0xffffffff|0xfffffffe=>{
                    if topmost{n}else{self.zorder[..n].iter().position(|v|self.window(*v).is_some_and(|j|self.windows[j].parent==parent&&self.windows[j].topmost)).unwrap_or(n)}
                },
                _=>self.zorder[..n].iter().position(|v|*v==after).unwrap_or(n)
            };
            self.zorder.copy_within(at..n,at+1);self.zorder[at]=h;
            self.windows[i].topmost=topmost;if topmost{self.windows[i].ex|=8;}else{self.windows[i].ex&=!8;}
        }
        let w=&mut self.windows[i];if flags&2==0{w.rect[..2].copy_from_slice(&r[..2]);}if flags&1==0{w.rect[2..].copy_from_slice(&r[2..]);}
        if flags&0x80!=0{w.visible=false;w.style&=!0x10000000;}else if flags&0x40!=0{w.visible=true;w.style|=0x10000000;}
        if flags&0x10==0&&w.visible&&w.style&0x40000000==0{self.active=h;}
        if self.active==h&&!w.visible{self.active=0;}true
    }
    pub fn z_index(&self,h:u64)->Option<usize>{self.zorder.iter().position(|v|*v==h&&h!=0)}
    pub fn active(&self)->u64{self.active}
    pub fn focus(&self)->u64{self.focus}
    pub fn set_focus(&mut self,h:u64)->Option<u64>{if h!=0&&self.window(h).is_none(){return None;}let old=self.focus;self.focus=h;Some(old)}
    pub fn post(&mut self,m:Message)->bool{
        if self.len==128||m.hwnd!=0&&self.window(m.hwnd).is_none(){return false;}
        self.q[(self.head+self.len)%128]=m;self.len+=1;true
    }
    pub fn peek(&mut self,remove:bool)->Option<Message>{if self.len==0{return None;}let m=self.q[self.head];if remove{self.head=(self.head+1)%128;self.len-=1;}Some(m)}
    pub fn destroy(&mut self,h:u64)->bool{
        let Some(i)=self.window(h)else{return false;};if self.windows.iter().any(|w|w.handle!=0&&w.parent==h){return false;}
        // Do not deliver stale messages for destroyed handles; no callback dispatched here.
        let count=self.len;for _ in 0..count{let m=self.peek(true).unwrap();if m.hwnd!=h{self.post(m);}}
        if self.focus==h{self.focus=0;}if self.active==h{self.active=0;}if let Some(at)=self.zorder.iter().position(|v|*v==h){self.zorder.copy_within(at+1..WINDOW_LIMIT,at);self.zorder[WINDOW_LIMIT-1]=0;}self.windows[i]=WINDOW;true
    }
}
pub fn self_test()->bool{
    let mut d=Desktop::new();let Some(a)=d.register(b"Hi5Window",0x1000)else{return false;};
    if d.register(b"hi5window",0x2000).is_some(){return false;}
    // Win32 permits an initially zero-sized top-level window that is
    // positioned and sized by the application later.
    let Some(z)=d.create_sync(a,0,[0,0,0,0])else{return false;};
    if d.rect(z)!=Some([0,0,0,0])||d.visible(z)||!d.move_window(z,10,20,320,240)||d.screen_rect(z)!=Some([10,20,330,260])||!d.destroy(z)||d.create_sync(a,0,[0,0,-1,0]).is_some(){return false;}
    let Some(h)=d.create(a,0,[0,0,320,240])else{return false;};
    let Some(child)=d.create(a,h,[1,1,20,20])else{return false;};
    if d.procedure(h)!=Some(0x1000)||d.rect(h)!=Some([0,0,320,240])||d.destroy(h)||!d.show(h,true){return false;}
    if !d.visible(h)||d.long(h,-16)!=Some(0x10000000)
        ||d.set_long(h,-16,0x18000000)!=Some(0x10000000)||!d.visible(h)
        ||d.set_long(h,-16,0x10000000)!=Some(0x18000000)||!d.visible(h)
        ||!d.show(h,false)||d.visible(h)||d.long(h,-16)!=Some(0)
        ||!d.show(h,true)||!d.visible(h)||d.long(h,-16)!=Some(0x10000000){return false;}
    if !d.configure(child,0x50000000,0,77)||d.parent(child)!=Some(h)||d.id(child)!=Some(77)||d.screen_rect(child)!=Some([1,1,21,21])||d.set_user(child,88)!=Some(0)||d.long(child,-21)!=Some(88){return false;}
    if d.set_proc(child,0x2000)!=Some(0x1000)||d.long(child,-4)!=Some(0x2000)||d.set_long(child,-16,0x50000004)!=Some(0x50000000)||d.child_id(h,77)!=Some(child){return false;}
    if d.set_focus(child)!=Some(0)||d.focus()!=child||!d.move_window(child,2,3,30,40)||d.screen_rect(child)!=Some([2,3,32,43]){return false;}
    if d.class_name(child)!=Some(&b"Hi5Window"[..])||!d.is_child(h,child)||d.is_child(child,h)||d.is_child(h,h)||d.dialog_item(h,77)!=Some(child)||d.ancestor(child,1)!=Some(h)||d.ancestor(child,2)!=Some(h){return false;}
    let Some(first)=d.peek(false)else{return false;};if first.id!=1||d.peek(true)!=Some(first){return false;}
    if !d.destroy(child)||!d.destroy(h)||d.peek(true).is_some()||d.post(Message{hwnd:h,id:0,wparam:0,lparam:0}){return false;}
    for i in 0..128{if !d.post(Message{hwnd:0,id:i,wparam:0,lparam:0}){return false;}}
    !d.post(MSG)&&(0..128).all(|i|d.peek(true).is_some_and(|m|m.id==i))&&d.peek(true).is_none()
}

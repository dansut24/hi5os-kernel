//! Volatile, single-process private file namespace for the pinned Windows trial.
//! Default RAM namespace; optional explicitly mounted read-only native share. No host/network access.
//! Sixteen on-demand file slots (1 MiB maximum each), sixteen directories, 32 handles, aggregate 2.75 MiB quota.
use alloc::vec::Vec;
const FC:usize=16;const DC:usize=16;const HC:usize=32;pub const FILE_CAP:usize=1024*1024;const CAP:usize=FILE_CAP;
pub const QUOTA:usize=2883584;
pub const INVALID:u64=u64::MAX;
#[derive(Clone,Copy,PartialEq,Eq)]pub struct Path{bytes:[u8;96],len:usize}
impl Path{
    pub const fn empty()->Self{Self{bytes:[0;96],len:0}}
    pub fn parse(s:&[u8])->Option<Self>{
        let mut p=Self::empty();let mut start=0;
        if s.len()>=2&&s[1]==b':'{if !s[0].eq_ignore_ascii_case(&b'c'){return None;}start=2;}
        // Only C:\ or a relative path under private root. Reject UNC, .., ADS and device syntax.
        if s.get(start)==Some(&b'\\')||s.get(start)==Some(&b'/'){start+=1;}
        if s.get(start)==Some(&b'\\')||s.get(start)==Some(&b'/'){return None;}
        for part in s[start..].split(|c|*c==b'\\'||*c==b'/'){
            if part.is_empty()||part==b"."{continue;}
            if part==b".."||part.last()==Some(&b'.')||part.last()==Some(&b' ')||part.iter().any(|c|!(32..127).contains(c)||b":*?\"<>|".contains(c)){return None;}
            let base=part.split(|c|*c==b'.').next().unwrap_or(&[]);
            if [b"con".as_slice(),b"prn",b"aux",b"nul",b"com1",b"lpt1"].iter().any(|x|base.eq_ignore_ascii_case(x)){return None;}
            if p.len!=0{if p.len>=96{return None;}p.bytes[p.len]=b'\\';p.len+=1;}
            if p.len+part.len()>96{return None;}
            for c in part{p.bytes[p.len]=c.to_ascii_lowercase();p.len+=1;}
        }Some(p)
    }
    pub fn name(&self)->&[u8]{let n=self.bytes[..self.len].iter().rposition(|c|*c==b'\\').map_or(0,|i|i+1);&self.bytes[n..self.len]}
    pub fn bytes(&self)->&[u8]{&self.bytes[..self.len]}
    fn parent(self)->Self{let mut p=Self::empty();if let Some(n)=self.bytes[..self.len].iter().rposition(|c|*c==b'\\'){p.bytes[..n].copy_from_slice(&self.bytes[..n]);p.len=n;}p}
    fn child(self,parent:Self)->bool{if parent.len==0{return self.len!=0;}self.len>parent.len&&self.bytes[..parent.len]==parent.bytes[..parent.len]&&self.bytes[parent.len]==b'\\'}
}
#[derive(Clone,Copy)]struct File{path:Path,used:bool,len:usize,times:[u64;3],attrs:u32}
const FILE:File=File{path:Path::empty(),used:false,len:0,times:[0;3],attrs:128};
#[derive(Clone,Copy)]struct Dir{path:Path,used:bool}
const DIR:Dir=Dir{path:Path::empty(),used:false};
#[derive(Clone,Copy)]struct Handle{file:usize,pos:usize,read:bool,write:bool,used:bool,share:u32}
const HANDLE:Handle=Handle{file:0,pos:0,read:false,write:false,used:false,share:0};
#[derive(Clone,Copy)]pub struct Info{pub path:Path,pub size:u32,pub attrs:u32,pub times:[u64;3]}
pub const SNAP_CAP:usize=QUOTA+8192;
const WATCH_BASE:u64=0x30000;
#[derive(Clone,Copy)]struct Watch{handle:u64,path:Path,subtree:bool,filter:u32,signaled:bool}
const WATCH:Watch=Watch{handle:0,path:Path::empty(),subtree:false,filter:0,signaled:false};
const NATIVE_BASE:u64=0x31000;
#[derive(Clone,Copy)]struct NativeHandle{used:bool,id:u32,pos:u32,read:bool,share:u32}
const NATIVE_HANDLE:NativeHandle=NativeHandle{used:false,id:0,pos:0,read:false,share:0};
struct Native{fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,folder:u32,limit:u32,selected:Option<u32>,root:Path,handles:[NativeHandle;16]}
fn docs()->Path{Path::parse(b"C:\\Documents").unwrap()}
impl Native{
    fn entry(&self,p:Path)->Option<crate::hi5fs::Entry>{
        if p.parent()!=self.root||p==self.root{return None;}
        let name=core::str::from_utf8(p.name()).ok()?;
        let e=*self.fs.entry(self.fs.child(self.folder,name)?)?;
        if e.dir||e.owner!=1||e.len>self.limit||self.selected.is_some_and(|id|id!=e.id){return None;}Some(e)
    }
    fn info(&self,p:Path)->Option<Info>{let e=self.entry(p)?;let stamp=|t:u64|t.saturating_add(11644473600).saturating_mul(10000000);
        Some(Info{path:p,size:e.len,attrs:129,times:[stamp(e.created),stamp(e.modified),stamp(e.modified)]})}
    fn index(&self,h:u64)->Result<usize,u32>{let i=h.checked_sub(NATIVE_BASE).filter(|n|*n<16).ok_or(6u32)? as usize;if !self.handles[i].used{Err(6)}else{Ok(i)}}
    fn open(&mut self,p:Path,access:u32,share:u32,mode:u32)->Result<(u64,u32),u32>{
        if mode!=3||access&!0x80000000!=0{return Err(5);}if share&!7!=0{return Err(87);}
        let e=self.entry(p).ok_or(2u32)?;let read=access&0x80000000!=0;
        if self.handles.iter().any(|h|h.used&&h.id==e.id&&(read&&h.share&1==0||h.read&&share&1==0)){return Err(32);}
        let i=self.handles.iter().position(|h|!h.used).ok_or(4u32)?;
        self.fs.verify_file(&mut self.disk,e.id).map_err(|_|23u32)?;
        self.handles[i]=NativeHandle{used:true,id:e.id,pos:0,read,share};
        Ok((NATIVE_BASE+i as u64,0))
    }
    fn read(&mut self,h:u64,out:&mut[u8])->Result<usize,u32>{
        let i=self.index(h)?;let a=self.handles[i];if !a.read{return Err(5);}
        let size=self.fs.entry(a.id).ok_or(6u32)?.len;let n=out.len().min(size.saturating_sub(a.pos) as usize);
        if n!=0{self.fs.read_at(&mut self.disk,a.id,a.pos as u64,&mut out[..n]).map_err(|_|23u32)?;self.handles[i].pos+=n as u32;}Ok(n)
    }
    fn handle_info(&self,h:u64)->Result<Info,u32>{let a=self.handles[self.index(h)?];let e=self.fs.entry(a.id).ok_or(6u32)?;let p=Path::parse(alloc::format!("C:\\{}\\{}",core::str::from_utf8(self.root.bytes()).map_err(|_|6u32)?,e.name()).as_bytes()).ok_or(6u32)?;self.info(p).ok_or(6)}
}
pub struct Fs{files:[File;FC],dirs:[Dir;DC],handles:[Handle;HC],data:[Vec<u8>;FC],watches:[Watch;16],watch_next:u64,native:Option<Native>,persistent:Option<crate::persistfs::Session<crate::disk::Hi5Disk>>}
impl Fs{
    pub const fn new()->Self{Self{files:[FILE;FC],dirs:[DIR;DC],handles:[HANDLE;HC],data:[const {Vec::new()};FC],watches:[WATCH;16],watch_next:WATCH_BASE,native:None,persistent:None}}
    pub fn reset(&mut self){self.persistent=None;self.native=None;self.watches.fill(WATCH);self.watch_next=WATCH_BASE;self.files.fill(FILE);self.dirs.fill(DIR);self.handles.fill(HANDLE);for b in &mut self.data{b.fill(0);*b=Vec::new();}self.dirs[0]=Dir{path:Path::empty(),used:true};}
    // The caller transfers exclusive catalogue ownership until reset.
    // Never silently fall back to RAM when a persistent session is attached.
    pub fn attach_persistent(&mut self,fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,root:u32,write:bool)->Result<(),u32>{
        if self.native.is_some()||self.persistent.is_some(){return Err(32);}
        self.persistent=Some(crate::persistfs::Session::new(fs,disk,root,write)?);Ok(())
    }
    pub fn attach_shared(&mut self,fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,source:u32,installed:bool)->Result<(),u32>{
        if self.native.is_some()||self.persistent.is_some(){return Err(32);}
        self.persistent=Some(crate::persistfs::Session::shared(fs,disk,source,installed)?);Ok(())
    }
    pub fn registry_load(&mut self)->Result<crate::live_registry::Hive,u32>{self.persistent.as_mut().ok_or(5u32)?.registry_load()}
    pub fn registry_save(&mut self,hive:&crate::live_registry::Hive)->Result<(),u32>{self.persistent.as_mut().ok_or(5u32)?.registry_save(hive)}
    pub fn refresh_persistent(&mut self)->Result<(),u32>{if let Some(s)=self.persistent.as_mut(){s.refresh()?;}Ok(())}
    pub fn persistent_closed(&self)->bool{self.persistent.as_ref().is_some_and(|s|s.closed())}
    pub fn flush(&mut self,h:u64)->Result<(),u32>{
        if let Some(s)=self.persistent.as_mut(){return s.flush(h);}
        self.handle_info(h).map(|_|())
    }
    // Native catalogue is owned by the foreground trial only; no writeback.
    pub fn attach_native(&mut self,fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,folder:u32)->Result<usize,u32>{
        self.attach_native_limit(fs,disk,folder,4*1024*1024)
    }
    pub fn attach_native_large(&mut self,fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,folder:u32)->Result<usize,u32>{
        self.attach_native_limit(fs,disk,folder,256*1024*1024)
    }
    fn attach_native_limit(&mut self,fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,folder:u32,limit:u32)->Result<usize,u32>{if self.persistent.is_some(){return Err(5);}
        if self.native.is_some()||!self.dir(docs())||!fs.entry(folder).is_some_and(|e|e.dir&&e.owner==1&&e.parent==crate::hi5fs::DOCUMENTS&&e.name().eq_ignore_ascii_case("hi5share")){return Err(5);}
        let mut count=0;for e in fs.entries().iter().filter(|e|e.parent==folder){
            let p=Path::parse(alloc::format!("C:\\Documents\\{}",e.name()).as_bytes()).ok_or(123u32)?;
            if e.dir||e.owner!=1||e.len>limit||p.parent()!=docs()||!p.name().eq_ignore_ascii_case(e.name().as_bytes())||self.info(p).is_some(){return Err(5);}count+=1;
        }
        if count==0{return Err(2);}
        self.native=Some(Native{fs,disk,folder,limit,selected:None,root:docs(),handles:[NATIVE_HANDLE;16]});Ok(count)
    }
    // Explicit selection only. No sibling access or persistent writes.
    pub fn attach_selected(&mut self,fs:crate::hi5fs::Fs,disk:crate::disk::Hi5Disk,folder:u32,selected:Option<u32>)->Result<(),u32>{if self.persistent.is_some(){return Err(5);}
        let root=Path::parse(b"C:\\Hi5FS").ok_or(87u32)?;
        let id=selected.unwrap_or(0);
        // Formatted workspace directories (HOME, Documents, Downloads, etc.)
        // have owner 0. Their ancestry, not the leaf owner, determines
        // whether they are eligible. Files must still be user-owned.
        let mut current=folder;let mut in_home=false;
        for _ in 0..64{
            let e=fs.entry(current).ok_or(3u32)?;
            if !e.dir{return Err(5);}
            if current==crate::hi5fs::HOME{in_home=true;break;}
            if e.parent==current||e.parent==0{break;}
            current=e.parent;
        }
        if !in_home{return Err(5);}
        if id!=0&&!fs.entry(id).is_some_and(|e|e.owner==1&&!e.dir&&e.parent==folder&&e.len<=4*1024*1024){return Err(5);}
        if let Some(n)=self.native.as_ref(){
            return if n.root==root&&n.folder==folder&&n.selected==Some(id){Ok(())}else{Err(32)};
        }
        if self.info(root).is_some(){return Err(5);}
        self.mkdir(root)?;
        self.native=Some(Native{fs,disk,folder,limit:4*1024*1024,selected:Some(id),root,handles:[NATIVE_HANDLE;16]});Ok(())
    }
    fn native_path(&self,p:Path)->bool{self.native.as_ref().is_some_and(|n|p==n.root||p.child(n.root))}
    fn native_handle(h:u64)->bool{(NATIVE_BASE..NATIVE_BASE+16).contains(&h)}
    pub fn watch_handle(h:u64)->bool{(WATCH_BASE..NATIVE_BASE).contains(&h)}
    pub fn watch_open(&mut self,p:Path,subtree:bool,filter:u32)->Result<u64,u32>{
        // File/dir names, attributes, size, last-write, last-access, creation and security flags.
        if filter==0||filter&!0x17f!=0{return Err(87);}if !self.attrs(p).is_ok_and(|a|a&16!=0){return Err(3);}
        let i=self.watches.iter().position(|w|w.handle==0).ok_or(4u32)?;
        let h=self.watch_next;if h>=NATIVE_BASE{return Err(4);}self.watch_next+=1;
        self.watches[i]=Watch{handle:h,path:p,subtree,filter,signaled:false};Ok(h)
    }
    fn watch_index(&self,h:u64)->Result<usize,u32>{if h==0{return Err(6);}self.watches.iter().position(|w|w.handle==h).ok_or(6)}
    pub fn watch_rearm(&mut self,h:u64)->Result<(),u32>{let i=self.watch_index(h)?;self.watches[i].signaled=false;Ok(())}
    pub fn watch_close(&mut self,h:u64)->Result<(),u32>{let i=self.watch_index(h)?;self.watches[i]=WATCH;Ok(())}
    pub fn watch_wait(&self,h:u64,timeout:u32)->Result<u32,u32>{let i=self.watch_index(h)?;if self.watches[i].signaled{Ok(0)}else if timeout==0{Ok(258)}else{Err(120)}}
    fn changed(&mut self,p:Path,mask:u32){for w in &mut self.watches{if w.handle!=0&&w.filter&mask!=0&&(p.parent()==w.path||w.subtree&&p.child(w.path)){w.signaled=true;}}}
    fn dir(&self,p:Path)->bool{self.dirs.iter().any(|d|d.used&&d.path==p)}
    fn file(&self,p:Path)->Option<usize>{self.files.iter().position(|f|f.used&&f.path==p)}
    pub fn mkdir(&mut self,p:Path)->Result<(),u32>{if let Some(s)=self.persistent.as_mut(){s.mkdir(p)?;self.changed(p,2);return Ok(());}if self.native_path(p){return Err(5);}if self.dir(p)||self.file(p).is_some(){return Err(183);}if !self.dir(p.parent()){return Err(3);}let d=self.dirs.iter_mut().find(|d|!d.used).ok_or(112u32)?;*d=Dir{path:p,used:true};self.changed(p,2);Ok(())}
    pub fn rmdir(&mut self,p:Path)->Result<(),u32>{if let Some(s)=self.persistent.as_mut(){s.remove(p,true)?;self.changed(p,2);return Ok(());}if p.len==0||self.native_path(p){return Err(5);}let i=self.dirs.iter().position(|d|d.used&&d.path==p).ok_or(3u32)?;
        if self.dirs.iter().any(|d|d.used&&d.path.child(p))||self.files.iter().any(|f|f.used&&f.path.child(p)){return Err(145);}self.dirs[i]=DIR;self.changed(p,2);Ok(())}
    pub fn delete(&mut self,p:Path)->Result<(),u32>{if let Some(s)=self.persistent.as_mut(){s.remove(p,false)?;self.changed(p,1);return Ok(());}if self.native_path(p){return Err(5);}let i=self.file(p).ok_or(2u32)?;if self.handles.iter().any(|h|h.used&&h.file==i){return Err(32);}self.files[i]=FILE;self.data[i].fill(0);self.data[i]=Vec::new();self.changed(p,1);Ok(())}
    pub fn attrs(&self,p:Path)->Result<u32,u32>{self.info(p).map(|e|e.attrs).ok_or(2)}
    pub fn open(&mut self,p:Path,access:u32,share:u32,mode:u32)->Result<(u64,u32),u32>{if let Some(s)=self.persistent.as_mut(){let existed=s.info(p).is_some();let v=s.open(p,access,share,mode)?;if !existed{self.changed(p,1);}else if matches!(mode,2|5){self.changed(p,8|16);}return Ok(v);}
        if p.len==0||self.dir(p){return Err(5);}if self.native_path(p){return self.native.as_mut().ok_or(5u32)?.open(p,access,share,mode);}if !self.dir(p.parent()){return Err(3);}
        if access&!0xc0000000!=0||share&!7!=0||!(1..=5).contains(&mode){return Err(87);}
        let read=access&0x80000000!=0;let write=access&0x40000000!=0;
        let h=self.handles.iter().position(|h|!h.used).ok_or(4u32)?;
        let exists=self.file(p);
        if mode==1&&exists.is_some(){return Err(80);}if matches!(mode,3|5)&&exists.is_none(){return Err(2);}
        if matches!(mode,2|5)&&!write{return Err(5);}
        if let Some(i)=exists{for other in self.handles.iter().filter(|h|h.used&&h.file==i){
            if read&&other.share&1==0||write&&other.share&2==0||other.read&&share&1==0||other.write&&share&2==0{return Err(32);}
        }}
        let i=if let Some(i)=exists{i}else{let i=self.files.iter().position(|f|!f.used).ok_or(112u32)?;
            self.files[i]=File{path:p,used:true,len:0,times:[stamp();3],attrs:128};self.data[i].fill(0);self.data[i]=Vec::new();i};
        if matches!(mode,2|5){self.files[i].len=0;self.data[i].fill(0);self.data[i]=Vec::new();}
        self.handles[h]=Handle{file:i,pos:0,read,write,used:true,share};
        if exists.is_none(){self.changed(p,1|0x40);}else if matches!(mode,2|5){self.changed(p,8|16);}Ok((0x100+h as u64,if exists.is_some()&&matches!(mode,2|4){183}else{0}))
    }
    fn index(&self,h:u64)->Result<usize,u32>{let i=h.checked_sub(0x100).ok_or(6u32)? as usize;if i>=HC||!self.handles[i].used{Err(6)}else{Ok(i)}}
    pub fn close(&mut self,h:u64)->Result<(),u32>{if let Some(s)=self.persistent.as_mut(){return s.close(h);}if Self::native_handle(h){let n=self.native.as_mut().ok_or(6u32)?;let i=n.index(h)?;n.handles[i]=NATIVE_HANDLE;return Ok(());}let i=self.index(h)?;self.handles[i]=HANDLE;Ok(())}
    pub fn size(&self,h:u64)->Result<u32,u32>{if let Some(s)=self.persistent.as_ref(){return s.size(h);}if Self::native_handle(h){return self.native.as_ref().ok_or(6u32)?.handle_info(h).map(|e|e.size);}let i=self.index(h)?;Ok(self.files[self.handles[i].file].len as u32)}
    pub fn seek(&mut self,h:u64,off:i64,origin:u32)->Result<u32,u32>{if let Some(s)=self.persistent.as_mut(){return s.seek(h,off,origin);}
        if Self::native_handle(h){let n=self.native.as_mut().ok_or(6u32)?;let i=n.index(h)?;let a=n.handles[i];let size=n.fs.entry(a.id).ok_or(6u32)?.len;let base=match origin{0=>0,1=>a.pos as i64,2=>size as i64,_=>return Err(87)};let pos=base.checked_add(off).filter(|v|(0..=u32::MAX as i64).contains(v)).ok_or(131u32)? as u32;n.handles[i].pos=pos;return Ok(pos);}
        let i=self.index(h)?;let a=self.handles[i];let b=match origin{0=>0,1=>a.pos as i64,2=>self.files[a.file].len as i64,_=>return Err(87)};
        let pos=b.checked_add(off).ok_or(131u32)?;if !(0..=CAP as i64).contains(&pos){return Err(131);}self.handles[i].pos=pos as usize;Ok(pos as u32)}
    pub fn truncate(&mut self,h:u64)->Result<(),u32>{if let Some(s)=self.persistent.as_mut(){let e=s.handle_info(h)?;s.truncate(h)?;self.changed(e.path,8|16);return Ok(());}if Self::native_handle(h){return Err(5);}let i=self.index(h)?;let a=self.handles[i];if !a.write{return Err(5);}if a.pos.saturating_sub(self.files[a.file].len)>self.free_bytes()as usize{return Err(112);}let f=&mut self.files[a.file];
        let b=&mut self.data[a.file];if a.pos>b.len(){b.try_reserve_exact(a.pos-b.len()).map_err(|_|112u32)?;b.resize(a.pos,0);}else{b[a.pos..].fill(0);b.truncate(a.pos);}f.len=a.pos;let p=f.path;self.changed(p,8|16);Ok(())}
    pub fn read(&mut self,h:u64,out:&mut[u8])->Result<usize,u32>{if let Some(s)=self.persistent.as_mut(){return s.read(h,out);}if Self::native_handle(h){return self.native.as_mut().ok_or(6u32)?.read(h,out);}let i=self.index(h)?;let a=self.handles[i];if !a.read{return Err(5);}let n=out.len().min(self.files[a.file].len.saturating_sub(a.pos));
        if n!=0{out[..n].copy_from_slice(&self.data[a.file][a.pos..a.pos+n]);self.handles[i].pos+=n;}Ok(n)}
    pub fn write(&mut self,h:u64,src:&[u8])->Result<usize,u32>{if let Some(s)=self.persistent.as_mut(){let e=s.handle_info(h)?;let n=s.write(h,src)?;let size=s.size(h)?;if n!=0{self.changed(e.path,16|if e.size!=size{8}else{0});}return Ok(n);}if Self::native_handle(h){return Err(5);}let i=self.index(h)?;let a=self.handles[i];if !a.write{return Err(5);}let end=a.pos.checked_add(src.len()).ok_or(112u32)?;
        if end>CAP||end.saturating_sub(self.files[a.file].len)>self.free_bytes()as usize{return Err(112);}let f=&mut self.files[a.file];let b=&mut self.data[a.file];if end>b.len(){b.try_reserve_exact(end-b.len()).map_err(|_|112u32)?;b.resize(end,0);}b[a.pos..end].copy_from_slice(src);let old=f.len;f.len=f.len.max(end);let p=f.path;let mask=16|if old!=f.len{8}else{0};self.handles[i].pos=end;if !src.is_empty(){self.changed(p,mask);}Ok(src.len())}
    pub fn close_all(&mut self){if let Some(s)=self.persistent.as_mut(){s.close_all();self.watches.fill(WATCH);return;}self.handles.fill(HANDLE);self.watches.fill(WATCH);if let Some(n)=self.native.as_mut(){n.handles.fill(NATIVE_HANDLE);}}
    pub fn info(&self,p:Path)->Option<Info>{if let Some(s)=self.persistent.as_ref(){return s.info(p);}if self.native.as_ref().is_some_and(|n|p.child(n.root)){return self.native.as_ref()?.info(p);}if let Some(i)=self.file(p){let f=self.files[i];Some(Info{path:p,size:f.len as u32,attrs:f.attrs,times:f.times})}else if self.dir(p){Some(Info{path:p,size:0,attrs:16,times:[stamp();3]})}else{None}}
    pub fn handle_info(&self,h:u64)->Result<Info,u32>{if let Some(s)=self.persistent.as_ref(){return s.handle_info(h);}if Self::native_handle(h){return self.native.as_ref().ok_or(6u32)?.handle_info(h);}let i=self.index(h)?;self.info(self.files[self.handles[i].file].path).ok_or(6)}
    pub fn set_times(&mut self,h:u64,t:[Option<u64>;3])->Result<(),u32>{if self.persistent.is_some(){return Err(50);}if Self::native_handle(h){return Err(5);}let i=self.index(h)?;let a=self.handles[i];if !a.write{return Err(5);}for (j,v) in t.iter().enumerate(){if let Some(v)=v{self.files[a.file].times[j]=*v;}}let p=self.files[a.file].path;let mask=(if t[0].is_some(){0x40}else{0})|(if t[1].is_some(){0x20}else{0})|(if t[2].is_some(){0x10}else{0});self.changed(p,mask);Ok(())}
    pub fn set_attrs(&mut self,p:Path,attrs:u32)->Result<(),u32>{if let Some(s)=self.persistent.as_mut(){s.set_attrs(p,attrs)?;self.changed(p,4);return Ok(());}if self.native_path(p){return Err(5);}let i=self.file(p).ok_or(2u32)?;if attrs&!0x27!=0&&attrs!=128{return Err(87);}self.files[i].attrs=if attrs==0{128}else{attrs};self.changed(p,4);Ok(())}
    // Private volume only. Preflight all failures before modifying destination.
    pub fn copy(&mut self,src:Path,dst:Path,fail_if_exists:bool)->Result<(),u32>{if self.persistent.is_some(){return Err(50);}
        if self.native_path(src)||self.native_path(dst)||src==dst{return Err(5);}
        let i=self.file(src).ok_or(if self.dir(src){5u32}else{2u32})?;
        if self.handles.iter().any(|h|h.used&&h.file==i&&h.share&1==0){return Err(32);}
        if !self.dir(dst.parent()){return Err(3);}
        if self.dir(dst){return Err(5);}
        let existing=self.file(dst);
        if fail_if_exists&&existing.is_some(){return Err(80);}
        if let Some(j)=existing{
            if self.files[j].attrs&3!=0{return Err(5);}
            if self.handles.iter().any(|h|h.used&&h.file==j){return Err(32);}
        }
        let n=self.files[i].len;
        if n.saturating_sub(existing.map_or(0,|j|self.files[j].len))>self.free_bytes()as usize{return Err(112);}
        let j=existing.or_else(||self.files.iter().position(|f|!f.used)).ok_or(112u32)?;
        let file=self.files[i];
        let mut data=Vec::new();data.try_reserve_exact(n).map_err(|_|112u32)?;data.extend_from_slice(&self.data[i][..n]);
        self.data[j].fill(0);self.data[j]=data;
        self.files[j]=File{path:dst,times:[stamp(),file.times[1],file.times[2]],..file};
        self.changed(dst,if existing.is_some(){4|8|16}else{1|0x40});Ok(())
    }
    pub fn move_replace(&mut self,src:Path,dst:Path,replace:bool)->Result<(),u32>{if let Some(s)=self.persistent.as_mut(){s.move_replace(src,dst,replace)?;self.changed(src,1);self.changed(dst,1);return Ok(());}
        if !replace||self.file(dst).is_none(){return self.rename(src,dst);}
        if src==dst||self.native_path(src)||self.native_path(dst){return Err(5);}
        let i=self.file(src).ok_or(2u32)?;let j=self.file(dst).ok_or(2u32)?;
        if self.files[j].attrs&1!=0{return Err(5);}
        if self.handles.iter().any(|h|h.used&&(h.file==i||h.file==j)){return Err(32);}
        self.files[j]=FILE;self.data[j].fill(0);self.data[j]=Vec::new();self.files[i].path=dst;
        self.changed(src,1);self.changed(dst,1|8|16);Ok(())
    }
    pub fn rename(&mut self,src:Path,dst:Path)->Result<(),u32>{if self.persistent.is_some(){return self.move_replace(src,dst,false);}if self.native_path(src)||self.native_path(dst){return Err(5);}let i=self.file(src).ok_or(2u32)?;if self.info(dst).is_some(){return Err(183);}if !self.dir(dst.parent()){return Err(3);}if self.handles.iter().any(|h|h.used&&h.file==i){return Err(32);}self.files[i].path=dst;self.changed(src,1);self.changed(dst,1);Ok(())}
    pub fn entry(&self,i:usize)->Option<Info>{if let Some(s)=self.persistent.as_ref(){return s.catalogue_entry(i);}if i<FC{let f=self.files[i];if f.used{return self.info(f.path);}}else if i<FC+DC{let d=self.dirs[i-FC];if d.used&&d.path.len!=0{return self.info(d.path);}}else if let Some(n)=self.native.as_ref(){let e=n.fs.entries().get(i-FC-DC)?;if e.parent==n.folder{let p=Path::parse(alloc::format!("C:\\{}\\{}",core::str::from_utf8(n.root.bytes()).ok()?,e.name()).as_bytes())?;return n.info(p);}}None}
    pub fn matching(&self,pattern:&[u8],cursor:&mut usize)->Option<Info>{
        let cut=pattern.iter().rposition(|c|*c==b'\\'||*c==b'/');
        let (prefix,pat)=if let Some(i)=cut{(&pattern[..i],&pattern[i+1..])}else if pattern.len()>=2&&pattern[1]==b':'{(&pattern[..2],&pattern[2..])}else{(&b""[..],pattern)};
        let parent=Path::parse(prefix)?;
        if pat.is_empty()||pat.iter().any(|c|!(32..127).contains(c)||b":\"<>|".contains(c)){return None;}
        let limit=self.persistent.as_ref().map_or_else(||FC+DC+self.native.as_ref().map_or(0,|n|n.fs.entries().len()),|s|s.catalogue_len());
        while *cursor<limit{let i=*cursor;*cursor+=1;if let Some(e)=self.entry(i){if e.path.parent()==parent&&wildcard(pat,e.path.name()){return Some(e);}}}None
    }
    pub fn contents(&self,p:Path)->Option<&[u8]>{if self.persistent.is_some(){return None;}let i=self.file(p)?;Some(&self.data[i][..self.files[i].len])}
    pub fn put(&mut self,p:Path,b:&[u8])->bool{if self.persistent.is_some(){return false;}if b.len()>CAP||b.len().saturating_sub(self.file(p).map_or(0,|i|self.files[i].len))>self.free_bytes()as usize{return false;}let Ok((h,_))=self.open(p,0xc0000000,0,2)else{return false;};let ok=self.write(h,b)==Ok(b.len());let _=self.close(h);ok}
    pub fn space_bytes(&self)->(u64,u64){if let Some(s)=self.persistent.as_ref(){s.space_bytes()}else{(self.free_bytes(),QUOTA as u64)}}
    pub fn free_bytes(&self)->u64{QUOTA.saturating_sub(self.files.iter().filter(|f|f.used).map(|f|f.len).sum::<usize>())as u64}
    // Portable bounded snapshot: magic, count, per-record path length, flags, size, times, bytes.
    // Only the private workspace is serialized; real OS notes and downloads never become writable.
    pub fn pack(&self,out:&mut[u8])->Option<usize>{if self.persistent.is_some(){return None;}
        if out.len()<12{return None;}out[..8].copy_from_slice(b"H5WFS001");let mut at=12;let mut count=0u32;
        // Directories first, ordered by depth, then files.
        for depth in 0..96{for d in self.dirs.iter().filter(|d|d.used&&d.path.len!=0&&d.path.bytes().iter().filter(|c|**c==b'\\').count()==depth){
            let e=self.info(d.path)?;at=record(out,at,e,&[])?;count+=1;}}
        for f in self.files.iter().filter(|f|f.used){let e=self.info(f.path)?;at=record(out,at,e,self.contents(f.path)?)?;count+=1;}
        out[8..12].copy_from_slice(&count.to_le_bytes());Some(at)
    }
    pub fn unpack(&mut self,b:&[u8])->bool{
        self.reset();let ok=self.unpack_inner(b);if !ok{self.reset();}ok
    }
    fn unpack_inner(&mut self,b:&[u8])->bool{
        if b.len()<12||&b[..8]!=b"H5WFS001"{return false;}let count=u32::from_le_bytes(b[8..12].try_into().unwrap())as usize;if count>FC+DC-1{return false;}let mut at=12usize;
        for _ in 0..count{
            let Some(h)=b.get(at..at+36)else{return false;};let n=u32::from_le_bytes(h[..4].try_into().unwrap())as usize;let attr=u32::from_le_bytes(h[4..8].try_into().unwrap());let len=u32::from_le_bytes(h[8..12].try_into().unwrap())as usize;
            if n==0||n>96||len>CAP||len>self.free_bytes()as usize{return false;}let Some(name)=b.get(at+36..at+36+n)else{return false;};let Some(p)=Path::parse(name)else{return false;};if p.bytes()!=name||self.info(p).is_some(){return false;}
            let Some(data)=b.get(at+36+n..at+36+n+len)else{return false;};
            if attr==16{if len!=0||self.mkdir(p).is_err(){return false;}}else{if !self.put(p,data)||self.set_attrs(p,attr).is_err(){return false;}let i=self.file(p).unwrap();for j in 0..3{self.files[i].times[j]=u64::from_le_bytes(h[12+j*8..20+j*8].try_into().unwrap());}}
            at+=36+n+len;
        }at==b.len()
    }
    pub fn test(&mut self)->bool{
        self.reset();let Some(dir)=Path::parse(b"C:\\lab")else{return false;};let Some(file)=Path::parse(b"lab\\Test.txt")else{return false;};
        if Path::parse(b"../secret").is_some()||Path::parse(b"\\\\server\\share").is_some()||Path::parse(b"X:\\bad").is_some()||self.mkdir(dir).is_err(){return false;}
        let Ok((h,_))=self.open(file,0xc0000000,0,2)else{return false;};
        if self.write(h,b"Hi5 file")!=Ok(8)||self.size(h)!=Ok(8)||self.open(file,0x80000000,1,3)!=Err(32)||self.seek(h,0,0)!=Ok(0){return false;}
        let mut out=[0u8;8];if self.read(h,&mut out)!=Ok(8)||&out!=b"Hi5 file"||self.rmdir(dir)!=Err(145)||self.delete(file)!=Err(32){return false;}
        if self.seek(h,3,0)!=Ok(3)||self.truncate(h).is_err()||self.size(h)!=Ok(3)||self.close(h).is_err()||self.delete(file).is_err()||self.rmdir(dir).is_err(){return false;}
        self.reset();
        let root=Path::empty();let d=Path::parse(b"lab").unwrap();let nested=Path::parse(b"lab\\nested").unwrap();let f=Path::parse(b"lab\\nested\\one.txt").unwrap();
        let Ok(a)=self.watch_open(root,true,1|2|8|16)else{return false;};let Ok(b)=self.watch_open(root,false,1)else{return false;};
        if self.watch_wait(a,0)!=Ok(258)||self.watch_wait(a,10)!=Err(120)||self.mkdir(d).is_err()||self.watch_wait(a,0)!=Ok(0)||self.watch_wait(b,0)!=Ok(258)||self.watch_rearm(a).is_err()||self.mkdir(nested).is_err()||self.watch_wait(a,0)!=Ok(0)||self.watch_rearm(a).is_err()||!self.put(f,b"hello")||self.watch_wait(a,0)!=Ok(0)||self.watch_wait(b,0)!=Ok(258)||self.watch_rearm(a).is_err(){return false;}
        let Ok((h,_))=self.open(f,0x40000000,0,3)else{return false;};
        if self.write(h,b"world")!=Ok(5)||self.watch_wait(a,0)!=Ok(0)||self.close(h).is_err()||self.watch_close(a).is_err()||self.watch_wait(a,0)!=Err(6)||self.watch_rearm(a)!=Err(6)||self.watch_close(b).is_err(){return false;}
        self.reset();true
    }
}

fn stamp()->u64{crate::security::now().unwrap_or(0).saturating_add(11644473600).saturating_mul(10000000)}
fn record(out:&mut[u8],at:usize,e:Info,data:&[u8])->Option<usize>{
    let n=e.path.len;let end=at.checked_add(36+n+data.len())?;let h=out.get_mut(at..end)?;
    h[..4].copy_from_slice(&(n as u32).to_le_bytes());h[4..8].copy_from_slice(&e.attrs.to_le_bytes());h[8..12].copy_from_slice(&(data.len()as u32).to_le_bytes());for j in 0..3{h[12+j*8..20+j*8].copy_from_slice(&e.times[j].to_le_bytes());}
    h[36..36+n].copy_from_slice(e.path.bytes());h[36+n..].copy_from_slice(data);Some(end)
}
fn wildcard(pat:&[u8],name:&[u8])->bool{
    if pat==b"*.*"{return true;}let(mut p,mut n,mut star,mut back)=(0usize,0usize,None,0usize);
    while n<name.len(){if p<pat.len()&&(pat[p]==b'?'||pat[p].eq_ignore_ascii_case(&name[n])){p+=1;n+=1;}else if p<pat.len()&&pat[p]==b'*'{star=Some(p);p+=1;back=n;}else if let Some(s)=star{back+=1;n=back;p=s+1;}else{return false;}}
    while p<pat.len()&&pat[p]==b'*'{p+=1;}p==pat.len()
}

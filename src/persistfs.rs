//! Foreground, app-private persistent C: file service for the approved PE32 trial.
use crate::{hi5fs::{Device,Fs,Entry},trialfs::Path};
use alloc::vec::Vec;
type R<T>=Result<T,u32>;
const MAX:usize=256*1024*1024;
const BASE:u64=0x51000;
const REGISTRY_FILE:&str="hi5compat-registry.h5r";
#[derive(Clone,Copy)]struct Handle{id:u32,pos:usize,read:bool,write:bool,share:u32}
pub struct Session<D:Device>{fs:Fs,disk:D,root:u32,write:bool,source:Option<u32>,source_parent:u32,companion:Option<u32>,handles:[Option<Handle>;16]}
fn io(e: &'static str)->u32{crate::serial::write("H5K: PERSISTFS_ERROR|");crate::serial::line(e);if e.contains("full")||e.contains("space"){112}else{29}}
fn now()->u64{crate::security::now().unwrap_or(0)}
impl<D:Device> Session<D>{
    pub fn new(fs:Fs,disk:D,root:u32,write:bool)->R<Self>{
        let e=fs.entry(root).filter(|e|e.dir&&e.owner==1&&e.name()=="drive-c").ok_or(5u32)?;
        let app=fs.entry(e.parent).filter(|e|e.dir&&e.owner==1).ok_or(5u32)?;
        let top=fs.entry(app.parent).filter(|e|e.dir&&e.owner==1&&e.name().eq_ignore_ascii_case("wincompat")&&e.parent==crate::hi5fs::HOME).ok_or(5u32)?;
        let _=top;
        if !matches!(fs.version(),2|3)||fs.readonly{return Err(5);}
        Ok(Self{fs,disk,root,write,source:None,source_parent:0,companion:None,handles:[None;16]})
    }
    // Shared C: is a view of the existing native user workspace.
    pub fn shared(fs:Fs,disk:D,source:u32,installed:bool)->R<Self>{
        let root=crate::hi5fs::HOME;
        let source_parent=if installed{fs.child(root,"7-zip").filter(|id|fs.entry(*id).is_some_and(|e|e.dir&&e.owner==1)).ok_or(5u32)?}else{crate::hi5fs::DOWNLOADS};
        let companion=if installed{Some(fs.child(source_parent,"7z.dll").filter(|id|fs.entry(*id).is_some_and(|e|!e.dir&&e.owner==1)).ok_or(5u32)?)}else{None};
        if !matches!(fs.version(),2|3)||fs.readonly||!fs.entry(root).is_some_and(|e|e.dir)||
            !fs.entry(source).is_some_and(|e|!e.dir&&e.owner==1&&e.parent==source_parent){return Err(5);}
        Ok(Self{fs,disk,root,write:true,source:Some(source),source_parent,companion,handles:[None;16]})
    }
    // Refresh at each guest resume; native and guest execute serially.
    pub fn refresh(&mut self)->R<()>{
        if let Some(source)=self.source{
            let fresh=Fs::mount(&mut self.disk).map_err(io)?.ok_or(29u32)?;
            if !matches!(fresh.version(),2|3)||fresh.readonly||!fresh.entry(self.root).is_some_and(|e|e.dir)||
                !fresh.entry(source).is_some_and(|e|!e.dir&&e.owner==1&&e.parent==self.source_parent)||
                self.companion.is_some_and(|id|!fresh.entry(id).is_some_and(|e|!e.dir&&e.owner==1&&e.parent==self.source_parent))||
                self.handles.iter().flatten().any(|h|!fresh.entry(h.id).is_some_and(|e|!e.dir&&e.owner==1)){return Err(5);}
            self.fs=fresh;
        }Ok(())
    }
    fn allowed(&self,e:&Entry)->bool{
        if self.source.is_some()&&e.parent==self.root&&e.name().eq_ignore_ascii_case(REGISTRY_FILE){return false;}
        e.owner==1||self.source.is_some()&&e.dir&&(e.id==self.root||matches!(e.id,6..=11)&&e.parent==self.root)
    }
    fn parts(p:Path)->R<Vec<alloc::string::String>>{
        let text=core::str::from_utf8(p.bytes()).map_err(|_|123u32)?;
        crate::wincompat::path(&alloc::format!("C:\\{}",text)).map_err(|_|123)
    }
    fn walk(&self,parts:&[alloc::string::String])->R<u32>{
        let mut id=self.root;
        for n in parts{
            if !self.fs.entry(id).is_some_and(|e|e.dir&&self.allowed(e)){return Err(3);}
            id=self.fs.child(id,n).filter(|i|self.fs.entry(*i).is_some_and(|e|self.allowed(e))).ok_or(3u32)?;
        }Ok(id)
    }
    fn locate(&self,p:Path)->R<Entry>{let parts=Self::parts(p)?;let id=self.walk(&parts).map_err(|e|if e==3{2}else{e})?;self.fs.entry(id).copied().ok_or(2)}
    fn parent(&self,p:Path)->R<(u32,alloc::string::String)>{
        let mut parts=Self::parts(p)?;let name=parts.pop().ok_or(5u32)?;
        let id=self.walk(&parts)?;
        if self.source.is_some()&&id==self.root&&name.eq_ignore_ascii_case(REGISTRY_FILE){return Err(5);}
        if !self.fs.entry(id).is_some_and(|e|e.dir&&self.allowed(e)){return Err(3);}
        Ok((id,name))
    }
    fn handle(&self,h:u64)->R<(usize,Handle)>{
        let i=h.checked_sub(BASE).filter(|i|*i<16).ok_or(6u32)?as usize;
        Ok((i,self.handles[i].ok_or(6u32)?))
    }
    fn writable(&self)->R<()>{if !self.write||self.fs.readonly{Err(5)}else{Ok(())}}
    fn length(&self,id:u32)->R<usize>{Ok(self.fs.entry(id).ok_or(6u32)?.len as usize)}
    pub fn open(&mut self,p:Path,access:u32,share:u32,mode:u32)->R<(u64,u32)>{
        if access&!0xc0000000!=0||share&!7!=0||!(1..=5).contains(&mode){return Err(87);}
        let read=access&0x80000000!=0;let write=access&0x40000000!=0;
        if write||mode!=3{self.writable()?;}
        if mode!=3&&!write{return Err(5);}
        let i=self.handles.iter().position(|h|h.is_none()).ok_or(4u32)?;
        let(parent,name)=self.parent(p)?;
        let existing=self.fs.child(parent,&name);
        if existing.is_some()&&(existing==self.source||existing==self.companion)&&(write||mode!=3){return Err(5);}
        if mode==1&&existing.is_some(){return Err(80);}
        if matches!(mode,3|5)&&existing.is_none(){return Err(2);}
        let id=if let Some(id)=existing{
            if !self.fs.entry(id).is_some_and(|e|!e.dir&&e.owner==1&&e.len as usize<=MAX){return Err(5);}
            if write&&self.fs.entry(id).is_some_and(|e|e.windows_attrs()&1!=0){return Err(5);}
            if self.handles.iter().flatten().any(|h|h.id==id&&(read&&h.share&1==0||write&&h.share&2==0||h.read&&share&1==0||h.write&&share&2==0)){return Err(32);}
            if matches!(mode,2|5){
                if self.handles.iter().flatten().any(|h|h.id==id){return Err(32);}
                self.fs.rewrite_range(&mut self.disk,id,0,0,&[],now()).map_err(io)?;
            }else{self.fs.verify_file(&mut self.disk,id).map_err(io)?;}
            id
        }else{self.fs.create(&mut self.disk,parent,&name,&[],now()).map_err(io)?};
        self.handles[i]=Some(Handle{id,pos:0,read,write,share});
        Ok((BASE+i as u64,if existing.is_some()&&matches!(mode,2|4){183}else{0}))
    }
    pub fn close(&mut self,h:u64)->R<()>{let(i,_)=self.handle(h)?;self.handles[i]=None;Ok(())}
    pub fn size(&self,h:u64)->R<u32>{let(_,a)=self.handle(h)?;Ok(self.length(a.id)? as u32)}
    pub fn seek(&mut self,h:u64,off:i64,origin:u32)->R<u32>{
        let(i,a)=self.handle(h)?;let base=match origin{0=>0,1=>a.pos as i64,2=>self.length(a.id)? as i64,_=>return Err(87)};
        let pos=base.checked_add(off).filter(|v|(0..=MAX as i64).contains(v)).ok_or(131u32)? as usize;
        self.handles[i].as_mut().unwrap().pos=pos;Ok(pos as u32)
    }
    pub fn read(&mut self,h:u64,out:&mut[u8])->R<usize>{
        let(i,a)=self.handle(h)?;if !a.read{return Err(5);}
        let n=out.len().min(self.length(a.id)?.saturating_sub(a.pos));
        if n!=0{self.fs.read_at(&mut self.disk,a.id,a.pos as u64,&mut out[..n]).map_err(io)?;self.handles[i].as_mut().unwrap().pos+=n;}Ok(n)
    }
    pub fn write(&mut self,h:u64,data:&[u8])->R<usize>{
        self.writable()?;let(i,a)=self.handle(h)?;if !a.write{return Err(5);}
        if data.is_empty(){return Ok(0);}
        let end=a.pos.checked_add(data.len()).filter(|v|*v<=MAX).ok_or(112u32)?;
        let len=end.max(self.length(a.id)?);
        self.fs.rewrite_range(&mut self.disk,a.id,len,a.pos,data,now()).map_err(io)?;
        self.handles[i].as_mut().unwrap().pos=end;
        if self.source.is_some(){crate::serial::metric("H5K: EXE24_SHARED_WRITE_ID=",a.id as u64);crate::serial::metric("H5K: EXE24_SHARED_WRITE_BYTES=",data.len()as u64);}
        Ok(data.len())
    }
    pub fn truncate(&mut self,h:u64)->R<()>{
        self.writable()?;let(_,a)=self.handle(h)?;if !a.write{return Err(5);}
        self.fs.rewrite_range(&mut self.disk,a.id,a.pos,0,&[],now()).map_err(io)
    }
    pub fn attrs(&self,p:Path)->R<u32>{let e=self.locate(p)?;Ok(e.windows_attrs())}
    pub fn set_attrs(&mut self,p:Path,attrs:u32)->R<()>{
        self.writable()?;let e=self.locate(p)?;
        if e.owner!=1||self.source==Some(e.id)||self.companion==Some(e.id){return Err(5);}
        let flags=crate::hi5fs::normalize_windows_attrs(e.dir,attrs).ok_or(87u32)?;
        if self.fs.version()<3&&flags!=0{return Err(50);}
        self.fs.set_windows_attrs(&mut self.disk,e.id,attrs).map_err(io)
    }
    pub fn mkdir(&mut self,p:Path)->R<()>{
        self.writable()?;let(parent,name)=self.parent(p)?;
        if self.fs.child(parent,&name).is_some(){return Err(183);}
        self.fs.mkdir(&mut self.disk,parent,&name,now()).map_err(io)?;Ok(())
    }
    pub fn remove(&mut self,p:Path,dir:bool)->R<()>{
        self.writable()?;let e=self.locate(p)?;
        if e.id==self.root||e.dir!=dir||e.owner!=1||e.windows_attrs()&1!=0||(self.source==Some(e.id)||self.companion==Some(e.id)){return Err(5);}
        if self.handles.iter().flatten().any(|h|h.id==e.id){return Err(32);}
        if dir&&self.fs.entries().iter().any(|c|c.parent==e.id){return Err(145);}
        self.fs.remove(&mut self.disk,e.id).map_err(io)
    }
    pub fn move_replace(&mut self,src:Path,dst:Path,replace:bool)->R<()>{
        self.writable()?;let e=self.locate(src)?;
        if e.dir||e.owner!=1||e.id==self.root||self.source==Some(e.id)||self.companion==Some(e.id)||self.handles.iter().flatten().any(|h|h.id==e.id){return Err(5);}
        let (parent,name)=self.parent(dst)?;if self.fs.child(parent,&name).is_some(){return Err(if replace{50}else{183});}
        self.fs.relocate(&mut self.disk,e.id,parent,&name,now()).map_err(io)
    }
    pub fn flush(&mut self,h:u64)->R<()>{self.writable()?;let(_,a)=self.handle(h)?;if !a.write{return Err(5);}
        if !self.disk.flush(){return Err(29);}self.fs.verify_file(&mut self.disk,a.id).map_err(io)
    }
    pub fn info(&self,p:Path)->Option<crate::trialfs::Info>{
        let e=self.locate(p).ok()?;
        let stamp=|t:u64|t.saturating_add(11644473600).saturating_mul(10000000);
        Some(crate::trialfs::Info{path:p,size:e.len,attrs:e.windows_attrs(),times:[stamp(e.created),stamp(e.modified),stamp(e.modified)]})
    }
    pub fn space_bytes(&self)->(u64,u64){let total=self.fs.capacity_bytes();(total.saturating_sub(self.fs.used_blocks()as u64*512),total)}
    pub fn catalogue_len(&self)->usize{self.fs.entries().len()}
    pub fn catalogue_entry(&self,index:usize)->Option<crate::trialfs::Info>{
        let e=self.fs.entries().get(index)?;
        if e.id==self.root||!self.allowed(e){return None;}
        let mut id=e.id;let mut names=Vec::new();
        for _ in 0..12{
            if id==self.root{
                names.reverse();let p=Path::parse(names.join("\\").as_bytes())?;
                return self.info(p);
            }
            let e=self.fs.entry(id)?;
            if !self.allowed(e){return None;}
            names.push(e.name());id=e.parent;
        }None
    }
    pub fn handle_info(&self,h:u64)->R<crate::trialfs::Info>{
        let(_,a)=self.handle(h)?;let mut id=a.id;let mut names=Vec::new();
        for _ in 0..12{
            if id==self.root{
                names.reverse();let p=Path::parse(names.join("\\").as_bytes()).ok_or(6u32)?;
                return self.info(p).ok_or(6);
            }
            let e=self.fs.entry(id).ok_or(6u32)?;names.push(e.name());id=e.parent;
        }Err(6)
    }
    // Registry state shares the same native catalogue but is not writable
    // via guest CreateFile/DeleteFile. Native workspace owners can back it up.
    pub fn registry_load(&mut self)->R<crate::live_registry::Hive>{
        if self.source.is_none(){return Err(5);}
        let Some(id)=self.fs.child(self.root,REGISTRY_FILE)else{return Ok(crate::live_registry::Hive::new());};
        if !self.fs.entry(id).is_some_and(|e|!e.dir&&e.owner==1&&e.len<=110000){return Err(5);}
        let bytes=self.fs.read(&mut self.disk,id).map_err(io)?;
        crate::live_registry::Hive::decode(&bytes)
    }
    pub fn registry_save(&mut self,hive:&crate::live_registry::Hive)->R<()>{
        if self.source.is_none(){return Err(5);}
        self.writable()?;
        if self.registry_load()?==*hive{return Ok(());}
        let bytes=hive.encode();
        if crate::live_registry::Hive::decode(&bytes)?!=*hive{return Err(87);}
        let id=if let Some(id)=self.fs.child(self.root,REGISTRY_FILE){
            self.fs.write(&mut self.disk,id,&bytes,now()).map_err(io)?;id
        }else{self.fs.create(&mut self.disk,self.root,REGISTRY_FILE,&bytes,now()).map_err(io)?};
        if self.fs.read(&mut self.disk,id).map_err(io)?!=bytes||self.registry_load()?!=*hive{return Err(29);}
        crate::serial::metric("H5K: EXE27_REGISTRY_BYTES=",bytes.len()as u64);
        crate::serial::line("H5K: EXE27_REGISTRY_COMMITTED");Ok(())
    }
    pub fn close_all(&mut self){self.handles.fill(None);}
    pub fn closed(&self)->bool{self.handles.iter().all(Option::is_none)}
}

//! Explicit built-in Win32 module resolver. No Windows binaries are impersonated
//! as mapped PE images: these are opaque handles to native Hi5Compat services.
//! Unsupported libraries/exports report normal loader errors, never fake success.
pub const FIRST:usize=109;
pub const NAMES:[&str;5]=["LoadLibraryA","LoadLibraryW","LoadLibraryExA","LoadLibraryExW","FreeLibrary"];
pub const STACK_BYTES:[u8;5]=[4,4,12,12,4];
const BASE:u32=0x67000;
const LIBS:[&[u8];8]=[b"kernel32.dll",b"kernelbase.dll",b"api-ms-win-core-synch-l1-2-0.dll",b"api-ms-win-core-fibers-l1-1-1.dll",b"api-ms-win-core-heap-l1-1-0.dll",b"api-ms-win-core-fibers-l1-1-2.dll",b"bcryptprimitives.dll",b"winmm.dll"];
pub struct Modules{refs:[u16;LIBS.len()],default_search:u32}
impl Modules{
    pub const fn new()->Self{Self{refs:[1,1,0,0,0,0,0,0],default_search:0}}
    fn index(h:u32)->Result<usize,u32>{h.checked_sub(BASE).map(|v|v as usize).filter(|&i|i<LIBS.len()).ok_or(6)}
    fn find(name:&[u8])->Option<usize>{
        let name=if name.len()>=20&&name[..20].eq_ignore_ascii_case(b"C:\\Windows\\System32\\"){&name[20..]}else{name};
        LIBS.iter().position(|n|name.eq_ignore_ascii_case(n)||n.ends_with(b".dll")&&name.eq_ignore_ascii_case(&n[..n.len()-4]))
    }
    pub fn set_default_search(&mut self,flags:u32)->Result<(),u32>{
        // Default-directory policy accepts APPLICATION_DIR, USER_DIRS,
        // SYSTEM32 and DEFAULT_DIRS, not LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR.
        if flags==0||flags&!0x1e00!=0{return Err(87);}
        self.default_search=flags;Ok(())
    }
    pub fn default_search(&self)->u32{self.default_search}
    pub fn load(&mut self,name:&[u8],flags:u32)->Result<u32,u32>{
        // Only standard load and search-scope flags; no datafile/image-resource
        // mapping, altered search path, or external filesystem resolution.
        if flags&!0x1e00!=0{return Err(87);}
        let scope=if flags==0{self.default_search}else{flags};
        // Known built-in modules correspond to the System32/API-set namespace.
        // Explicit paths to that namespace and already loaded modules remain
        // accessible. No current directory, arbitrary disk or user-dir search.
        let i=Self::find(name).ok_or(126u32)?;
        let explicit=name.len()>=20&&name[..20].eq_ignore_ascii_case(b"C:\\Windows\\System32\\");
        if scope!=0&&scope&0x1800==0&&self.refs[i]==0&&!explicit{return Err(126);}
        self.refs[i]=self.refs[i].checked_add(1).ok_or(8u32)?;
        Ok(BASE+i as u32)
    }
    pub fn handle(&self,name:&[u8])->Result<u32,u32>{
        let i=Self::find(name).ok_or(126u32)?;
        if self.refs[i]==0{return Err(126);}Ok(BASE+i as u32)
    }
    pub fn free(&mut self,h:u32)->Result<(),u32>{
        let i=Self::index(h)?;
        if self.refs[i]==0{return Err(6);}
        if i>=2||self.refs[i]>1{self.refs[i]-=1;}Ok(())
    }
    pub fn name(&self,h:u32)->Result<&'static [u8],u32>{
        let i=Self::index(h)?;if self.refs[i]==0{return Err(6);}Ok(LIBS[i])
    }
    pub fn export(&self,h:u32,name:&str)->Result<(usize,u8),u32>{
        let i=Self::index(h)?;if self.refs[i]==0{return Err(6);}
        let (api,stack)=crate::pe32_startup::import(match i{6=>"bcryptprimitives.dll",7=>"winmm.dll",_=>"kernel32.dll"},name).ok_or(127u32)?;
        let allowed=match i{0|1=>true,2=>matches!(api,85..=91|116..=122),3=>matches!(api,92..=95),4=>matches!(api,96..=101),5=>matches!(api,92..=95|114),6=>api==115,7=>api==153,_=>false};
        if !allowed{return Err(127);}Ok((api,stack))
    }
}
pub fn self_test()->bool{
    let mut m=Modules::new();
    if m.default_search()!=0||m.set_default_search(0)!=Err(87)||m.set_default_search(0x100)!=Err(87)||m.set_default_search(0x400)!=Ok(())||m.load(b"bcryptprimitives.dll",0)!=Err(126)||m.default_search()!=0x400||m.set_default_search(0x1000)!=Ok(())||m.default_search()!=0x1000{return false;}
    let Ok(h)=m.load(b"Kernel32",0x800)else{return false;};
    if m.handle(b"KERNEL32.DLL")!=Ok(h)||m.export(h,"GetProcessHeap")!=Ok((96,0))||
        m.export(h,"NotAnExport")!=Err(127)||m.load(b"missing.dll",0)!=Err(126)||
        m.load(b"kernel32.dll",2)!=Err(87)||m.free(h).is_err(){return false;}
    let Ok(f)=m.load(b"api-ms-win-core-fibers-l1-1-1.dll",0)else{return false;};
    m.export(f,"FlsAlloc")==Ok((92,4))&&m.export(f,"HeapAlloc")==Err(127)&&m.free(f).is_ok()&&m.name(f)==Err(6)
}

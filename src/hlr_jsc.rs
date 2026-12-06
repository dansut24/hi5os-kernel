//! Engine-first offline experiment. Only a QEMU-injected read-only bundle
//! enables the attempt; no production file/device authority or host calls.
use super::*;
use crate::native_elf::{HlrStatic,HlrSegment};
const PREFIX:&[u8]=b"opt/hi5os/jsc/";
const LIBDIR:&[u8]=b"/hi5/lib/";
const MAX_FILE:usize=64*1024*1024;
// Build 301's actual allocator request was 128 MiB. Keep the separate
// immutable file limit and aggregate physical-backing limits unchanged.
const MAX_ANON:usize=128*1024*1024;
const MAX_SPARSE:u64=8*1024*1024*1024;
const SPARSE_TOTAL:u64=32*1024*1024*1024;
const SPARSE_FIRST:usize=64;
const GIB:u64=1<<30;
const MAX_TOTAL:usize=256*1024*1024;
const MAP_FIRST:usize=32;
// Synthetic read-only character-device capability, never a host device handle.
const RANDOM_FILE:usize=usize::MAX;
// Linux x86-64 kernel sigaction: handler, flags, restorer, 64-bit mask.
const SIGACTION_BYTES:usize=32;
const UNBLOCKABLE:u64=(1u64<<(9-1))|(1u64<<(19-1));
const SIGACTION_FLAGS:u64=0xdc000007;
const LD_BASE:u64=BASE+0x80000;
const RESULT:&[u8]=b"HI5_JSC_RESULT={\"sum\":42,\"caught\":7,\"regexp\":true}\n";
fn err(n:i64)->u64{(-n)as u64}
// Linux mmap takes an int fd. Only the low 32 bits are significant;
// the real glibc loader passes -1 as zero-extended 0x00000000ffffffff.
const fn anonymous_fd(fd:u64)->bool{fd as i32 == -1}
// Compile-time regression of the exact Build 297 syscall argument and
// the sign-extended encoding used by earlier assembly fixtures.
const _: () = {
    assert!(anonymous_fd(0x00000000ffffffff));
    assert!(anonymous_fd(u64::MAX));
    assert!(!anonymous_fd(0));
    assert!(!anonymous_fd(3));
    assert!(!anonymous_fd(0xfffffffe));
};
fn select(n:u16){unsafe{asm!("out dx, ax",in("dx")0x510u16,in("ax")n,options(nomem,nostack,preserves_flags));}}
fn read_port(dst:&mut[u8]){unsafe{asm!("cld","rep insb",in("dx")0x511u16,inout("rdi")dst.as_mut_ptr()=>_,inout("rcx")dst.len()=>_,options(nostack));}}
fn u16le(b:&[u8],o:usize)->Option<u16>{Some(u16::from_le_bytes(b.get(o..o.checked_add(2)?)?.try_into().ok()?))}
fn u32le(b:&[u8],o:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(o..o.checked_add(4)?)?.try_into().ok()?))}
fn u64le(b:&[u8],o:usize)->Option<u64>{Some(u64::from_le_bytes(b.get(o..o.checked_add(8)?)?.try_into().ok()?))}
struct File{key:u16,size:usize,name:[u8;56],len:usize,bytes:Option<Vec<u8>>}
impl File{
    fn name(&self)->&[u8]{&self.name[..self.len]}
    fn load(&mut self)->Option<&[u8]>{
        if self.bytes.is_none(){
            let mut b=Vec::new();b.try_reserve_exact(self.size).ok()?;b.resize(self.size,0);
            select(self.key);read_port(&mut b);
            self.bytes=Some(b);
        }
        self.bytes.as_deref()
    }
}
pub(super) struct Session{files:Vec<File>,fds:[Option<(usize,usize)>;32],stdout:Vec<u8>,stderr:Vec<u8>,calls:u64,signal_actions:[[u8;SIGACTION_BYTES];64]}
impl Session{
    fn discover()->Option<Self>{
        let mut sig=[0;4];select(0);read_port(&mut sig);if &sig!=b"QEMU"{return None;}
        select(0x19);read_port(&mut sig);let count=u32::from_be_bytes(sig);
        if count>512{return None;}
        let mut files=Vec::new();let mut total=0usize;
        for _ in 0..count{
            let mut entry=[0;64];read_port(&mut entry);
            let name=&entry[8..];let end=name.iter().position(|&b|b==0).unwrap_or(name.len());
            let Some(suffix)=name[..end].strip_prefix(PREFIX)else{continue;};
            if suffix.is_empty()||suffix.len()>40||!suffix[0].is_ascii_alphanumeric()||!suffix.iter().all(|b|b.is_ascii_alphanumeric()||matches!(*b,b'.'|b'-'|b'_'|b'+')){return None;}
            let size=u32::from_be_bytes(entry[..4].try_into().ok()?)as usize;
            let key=u16::from_be_bytes(entry[4..6].try_into().ok()?);
            if size==0||size>MAX_FILE||key<0x20||files.len()>=64{return None;}
            total=total.checked_add(size)?;if total>MAX_TOTAL{return None;}
            if files.iter().any(|f:&File|f.name()==suffix||f.key==key){return None;}
            let mut n=[0;56];n[..suffix.len()].copy_from_slice(suffix);
            files.push(File{key,size,name:n,len:suffix.len(),bytes:None});
        }
        if !files.iter().any(|f|f.name()==b"probe"){return None;}
        Some(Self{files,fds:[None;32],stdout:Vec::new(),stderr:Vec::new(),calls:0,signal_actions:[[0;SIGACTION_BYTES];64]})
    }
    fn lookup(&self,name:&[u8])->Option<usize>{self.files.iter().position(|f|f.name()==name)}
    fn path_lookup(&self,path:&[u8])->Option<usize>{
        if path==b"/dev/urandom"{return Some(RANDOM_FILE);}
        if path==b"/hi5/jsc-probe"{return self.lookup(b"probe");}
        if path==b"/lib64/ld-linux-x86-64.so.2"{return self.lookup(b"ld-linux-x86-64.so.2");}
        self.lookup(path.strip_prefix(LIBDIR)?)
    }
    fn fd(&self,n:u64)->Option<(usize,usize,usize)>{let slot=usize::try_from(n.checked_sub(3)?).ok()?;let (file,offset)=*self.fds.get(slot)?.as_ref()?;Some((slot,file,offset))}
    pub(super) fn trace(&mut self,r:&[u64;20],tid:u32){
        self.calls+=1;
        if self.calls<=512{
            serial::write("H5K: JSC_SYSCALL=");serial::hex(r[0]);
            for n in [5,4,3,9,7,8]{serial::write(" ");serial::hex(r[n]);}
            serial::write(" RIP=");serial::hex(r[15]);serial::write(" TID=");serial::hex(tid as u64);serial::write("\r\n");
        }
    }
    fn path(space:&Space,addr:u64)->Option<Vec<u8>>{
        let mut path=Vec::new();path.try_reserve_exact(256).ok()?;
        for n in 0..256u64{
            let mut b=[0];
            if !space.linux_copy_in(addr.checked_add(n)?,&mut b){return None;}
            if b[0]==0{return Some(path);}
            path.push(b[0]);
        }
        None
    }
    fn path_log(path:&[u8]){
        if let Ok(s)=core::str::from_utf8(path){if s.bytes().all(|b|(32..127).contains(&b)){serial::write("H5K: JSC_PATH=");serial::line(s);}}
    }
    fn write_out(space:&mut Space,addr:u64,bytes:&[u8])->bool{
        for (i,b) in bytes.chunks(256).enumerate(){
            let Some(dest)=addr.checked_add((i*256)as u64)else{return false;};
            if !space.linux_copy_out(dest,b){return false;}
        }true
    }
    fn capture(&mut self,space:&Space,fd:u64,addr:u64,count:u64)->u64{
        if !matches!(fd,1|2){return err(9);}
        let Ok(n)=usize::try_from(count)else{return err(22);};
        if n>8192{return err(22);}
        let out=if fd==1{&mut self.stdout}else{&mut self.stderr};
        if out.len().checked_add(n).is_none_or(|end|end>8192)||out.try_reserve(n).is_err(){return err(28);}
        let mut b=[0u8;256];let mut pos=0;
        while pos<n{
            let k=(n-pos).min(256);
            if addr.checked_add(pos as u64).is_none_or(|a|!space.linux_copy_in(a,&mut b[..k])){return if pos==0{err(14)}else{pos as u64};}
            out.extend_from_slice(&b[..k]);pos+=k;
        }n as u64
    }
    fn stat(&self,space:&mut Space,file:Option<usize>,dir:bool,addr:u64)->u64{
        if file.is_none()&&!dir{return err(2);}
        let random=file==Some(RANDOM_FILE);
        let mut b=[0u8;144];let size=if random{0}else{file.map_or(0,|i|self.files[i].size as u64)};
        let inode=if random{0x1000u64}else{file.map_or(1,|i|i as u64+2)};
        b[8..16].copy_from_slice(&inode.to_le_bytes());
        b[16..24].copy_from_slice(&1u64.to_le_bytes());
        b[24..28].copy_from_slice(&(if dir{0o40555u32}else if random{0o020444u32}else{0o100444u32}).to_le_bytes());
        b[28..32].copy_from_slice(&1000u32.to_le_bytes());b[32..36].copy_from_slice(&1000u32.to_le_bytes());
        if random{b[40..48].copy_from_slice(&0x109u64.to_le_bytes());}
        b[48..56].copy_from_slice(&size.to_le_bytes());b[56..64].copy_from_slice(&4096u64.to_le_bytes());b[64..72].copy_from_slice(&size.div_ceil(512).to_le_bytes());
        if space.linux_copy_out(addr,&b){0}else{err(14)}
    }
    // Actual registration/query semantics, not signal delivery. This offline
    // engine experiment may store actions; delivery and sigreturn remain
    // unsupported and must be implemented before any untrusted browsing.
    fn sigaction(&mut self,space:&mut Space,sig:u64,new:u64,old:u64,size:u64)->u64{
        if !(1..=64).contains(&sig)||size!=8||matches!(sig,9|19)&&new!=0{return err(22);}
        let slot=(sig-1)as usize;
        let mut action=[0u8;SIGACTION_BYTES];
        if new!=0{
            if !space.linux_copy_in(new,&mut action){return err(14);}
            let handler=u64::from_le_bytes(action[..8].try_into().unwrap());
            let flags=u64::from_le_bytes(action[8..16].try_into().unwrap());
            let restorer=u64::from_le_bytes(action[16..24].try_into().unwrap());
            if flags&!SIGACTION_FLAGS!=0{return err(22);}
            if handler>1&&!space.jsc_executable(handler){return err(14);}
            if flags&0x04000000!=0&&!space.jsc_executable(restorer){return err(14);}
            let mask=u64::from_le_bytes(action[24..32].try_into().unwrap())&!UNBLOCKABLE;
            action[24..32].copy_from_slice(&mask.to_le_bytes());
        }
        if old!=0&&!space.linux_copy_out(old,&self.signal_actions[slot]){return err(14);}
        if new!=0{
            self.signal_actions[slot]=action;
            serial::metric("H5K: JSC_SIGNAL_ACTION_REGISTERED=",sig);
        }
        0
    }
    pub(super) fn dispatch(&mut self,space:&mut Space,r:&[u64;20],tid:u32)->Option<u64>{
        let (n,a,b,c,d,e,f)=(r[0],r[5],r[4],r[3],r[9],r[7],r[8]);
        Some(match n{
            13=>self.sigaction(space,a,b,c,d),
            2|257=>{
                let (path,flags)=if n==257{if a as i32 != -100{return Some(err(9));}(b,c)}else{(a,b)};
                if flags&!(0x80000|0x8000|0x100)!=0{return Some(err(22));}
                let Some(path)=Self::path(space,path)else{return Some(err(14));};Self::path_log(&path);
                let Some(file)=self.path_lookup(&path)else{return Some(err(2));};
                if file==RANDOM_FILE&&crate::security::entropy_status()==0{return Some(err(11));}
                let Some(slot)=self.fds.iter().position(|x|x.is_none())else{return Some(err(24));};
                self.fds[slot]=Some((file,0));(slot+3)as u64
            },
            3=>if let Some((slot,_,_))=self.fd(a){self.fds[slot]=None;0}else{err(9)},
            0|17=>{
                let Some((slot,file,pos))=self.fd(a)else{return Some(err(9));};
                if file==RANDOM_FILE{
                    if n==17{return Some(err(29));}
                    // Bounded reads; valid short reads, never predictable fallback.
                    let mut bytes=[0u8;256];let len=c.min(bytes.len()as u64)as usize;
                    let ret=if len==0{0}else if !crate::security::random(&mut bytes[..len]){err(11)}
                    else if !space.linux_copy_out(b,&bytes[..len]){err(14)}else{len as u64};
                    bytes.fill(0);return Some(ret);
                }
                let offset=if n==17{d}else{pos as u64};if offset>i64::MAX as u64{return Some(err(22));}
                let Some(bytes)=self.files[file].load()else{return Some(err(12));};
                let start=offset.min(bytes.len()as u64)as usize;let len=(c.min(1024*1024)as usize).min(bytes.len()-start);
                if !Self::write_out(space,b,&bytes[start..start+len]){err(14)}
                else{if n==0{self.fds[slot]=Some((file,pos+len));}len as u64}
            },
            5=>{let Some((_,file,_))=self.fd(a)else{return Some(err(9));};self.stat(space,Some(file),false,b)},
            4|6|262=>{
                let (path,out,flags)=if n==262{(b,c,d)}else{(a,b,0)};
                if flags&!0x1100!=0{return Some(err(22));}
                let path=if path==0&&flags&0x1000!=0{Vec::new()}else{let Some(v)=Self::path(space,path)else{return Some(err(14));};v};
                Self::path_log(&path);
                if n==262&&path.is_empty()&&flags&0x1000!=0{
                    let Some((_,file,_))=self.fd(a)else{return Some(err(9));};self.stat(space,Some(file),false,out)
                }else if n==262&&a as i32!=-100{err(9)}
                else{self.stat(space,self.path_lookup(&path),path==b"/hi5/lib"||path==b"/hi5/lib/",out)}
            },
            21|269|439=>{
                let ptr=if n==21{a}else{b};let mode=if n==21{b}else{c};
                let Some(path)=Self::path(space,ptr)else{return Some(err(14));};Self::path_log(&path);
                if self.path_lookup(&path).is_some()||path==b"/hi5/lib"||path==b"/hi5/lib/"{if mode&2!=0{err(13)}else{0}}else{err(2)}
            },
            8=>{
                let Some((slot,file,pos))=self.fd(a)else{return Some(err(9));};
                if file==RANDOM_FILE{return Some(err(29));}
                let base=match c{0=>0,1=>pos as i64,2=>self.files[file].size as i64,_=>return Some(err(22))};
                if let Some(next)=base.checked_add(b as i64).filter(|&v|v>=0){self.fds[slot]=Some((file,next as usize));next as u64}else{err(22)}
            },
            9=>{
                // Only private anonymous/file mappings, fixed replacement
                // within an existing private reserve; no writable executable pages.
                if d&2==0||d&!(2|0x10|0x20|0x800|0x4000|0x20000)!=0||!matches!(c,0|1|3|5)||b==0{return Some(err(22));}
                let fixed=d&0x10!=0;
                if d&0x20!=0&&d&0x4000!=0&&(!fixed&&b>=32*1024*1024||fixed&&space.jsc_sparse_contains(a)){
                    if !anonymous_fd(e)||f!=0||c==5{return Some(err(22));}
                    return Some(space.jsc_sparse_map(a,b,c,fixed));
                }
                if fixed&&space.jsc_sparse_contains(a){
                    if d&0x20==0||!anonymous_fd(e)||f!=0||c==5{return Some(err(22));}
                    return Some(space.jsc_sparse_map(a,b,c,true));
                }
                let limit=if d&0x20!=0{MAX_ANON}else{MAX_FILE};
                if b>limit as u64{return Some(err(12));}
                if d&0x20!=0{
                    if !anonymous_fd(e)||f!=0||c==5{return Some(err(22));}
                    space.jsc_map(a,b,c,fixed,None)
                }else{
                    let Some((_,file,_))=self.fd(e)else{return Some(err(9));};
                    if file==RANDOM_FILE{return Some(err(19));}
                    if f%PAGE as u64!=0{return Some(err(22));}
                    let Some(bytes)=self.files[file].load()else{return Some(err(12));};
                    let Ok(off)=usize::try_from(f)else{return Some(err(22));};
                    if off>=bytes.len(){return Some(err(22));}
                    space.jsc_map(a,b,c,fixed,Some(&bytes[off..]))
                }
            },
            10=>{
                if space.jsc_sparse_contains(a){if space.jsc_sparse_protect(a,b,c){0}else{err(22)}}
                else if space.jsc_protect(a,b,c){0}
                else if c==1&&space.jsc_seal_initial(a,b){0}
                else{err(22)}
            },
            11=>if space.jsc_sparse_contains(a){if space.jsc_sparse_unmap(a,b){0}else{err(22)}}else if space.jsc_unmap(a,b){0}else{err(22)},
            1=>self.capture(space,a,b,c),
            20=>{
                if c>16{return Some(err(22));}
                let mut total=0;
                for i in 0..c{
                    let mut v=[0;16];if b.checked_add(i*16).is_none_or(|addr|!space.linux_copy_in(addr,&mut v)){return Some(if total==0{err(14)}else{total});}
                    let ptr=u64::from_le_bytes(v[..8].try_into().unwrap());let len=u64::from_le_bytes(v[8..].try_into().unwrap());
                    let ret=self.capture(space,a,ptr,len);
                    if (ret as i64)<0{return Some(if total==0{ret}else{total});}
                    total+=ret;if ret!=len{break;}
                }total
            },
            204=>{ // sched_getaffinity: scheduler currently runs only BSP CPU 0.
                // Linux raw syscall returns the number of bytes written, not libc's 0.
                // No other process or host affinity is exposed.
                if a as i32!=0&&a as i32!=tid as i32{return Some(err(3));}
                if b<8||b%8!=0{return Some(err(22));}
                if space.linux_copy_out(c,&1u64.to_le_bytes()){8}else{err(14)}
            },
            96=>{ // gettimeofday: existing validated firmware wall clock
                if b!=0{return Some(err(22));}
                let Some(seconds)=crate::security::now()else{return Some(err(5));};
                let mut tv=[0u8;16];tv[..8].copy_from_slice(&seconds.to_le_bytes());
                if a==0||space.linux_copy_out(a,&tv){0}else{err(14)}
            },
            228 if a==0=>{ // CLOCK_REALTIME from existing validated firmware UTC clock.
                let Some(seconds)=crate::security::now()else{return Some(err(5));};
                // The boot clock records whole seconds. Expose honest second
                // resolution rather than inventing a subsecond wall clock.
                let mut ts=[0u8;16];ts[..8].copy_from_slice(&seconds.to_le_bytes());
                if space.linux_copy_out(b,&ts){0}else{err(14)}
            },
            89|267=>{
                let (path,buf,len)=if n==89{(a,b,c)}else{(b,c,d)};
                let Some(path)=Self::path(space,path)else{return Some(err(14));};Self::path_log(&path);
                if path!=b"/proc/self/exe"{err(2)}else{let name=b"/hi5/jsc-probe";let k=len.min(name.len()as u64)as usize;if k==0{err(22)}else if space.linux_copy_out(buf,&name[..k]){k as u64}else{err(14)}}
            },
            // Other existing Linux services still use the common dispatcher.
            _=>return None,
        })
    }
}
// Backing memory is allocated in kernel-owned low physical memory, never
// user-visible page-table pages. Each mapping reserves a disjoint PD extent.
pub(super) struct Mapping{pd:usize,arena:Arena,states:Vec<u8>}
impl Mapping{
    fn base(&self)->u64{BASE+self.pd as u64*0x200000}
    fn span(&self)->usize{self.states.len()*PAGE}
    fn locate(&self,addr:u64,len:usize)->Option<usize>{let off=usize::try_from(addr.checked_sub(self.base())?).ok()?;if len==0||off.checked_add(len)?>self.span(){None}else{Some(off)}}
    fn pte(&self,k:usize)->*mut u64{unsafe{self.arena.p.add((k/512)*PAGE).cast::<u64>().add(k%512)}}
    fn backing(&self,off:usize)->*mut u8{unsafe{self.arena.p.add(self.arena.tables*PAGE+off)}}
    fn set(&mut self,k:usize,state:u8){
        self.states[k]=state;
        let flags=match state{2=>5|NX,4=>7|NX,6=>5,_=>0};
        unsafe{self.pte(k).write(if flags==0{0}else{self.arena.addr(self.arena.tables+k)|flags});}
    }
}
// Sparse reservations occupy otherwise unused PDPT entries, starting at
// 64 GiB. No PTE or backing is installed until a permitted data access.
// Separate owned page tables and zeroed data pages are released on unmap.
pub(super) struct Sparse{
    first:usize,states:Vec<u8>,pds:Vec<(usize,Arena)>,pts:Vec<(usize,Arena)>,data:Vec<(usize,Arena)>
}
impl Sparse{
    fn base(&self)->u64{self.first as u64*GIB}
    fn span(&self)->u64{self.states.len()as u64*PAGE as u64}
    fn locate(&self,a:u64,n:usize)->Option<usize>{
        let off=usize::try_from(a.checked_sub(self.base())?).ok()?;
        if n==0||off.checked_add(n)?>self.states.len()*PAGE{return None;}Some(off)
    }
    fn pd_count(&self)->usize{self.states.len().div_ceil(512*512)}
    fn valid(&self,off:usize,n:usize,write:bool)->bool{
        (off/PAGE..=(off+n-1)/PAGE).all(|i|self.states[i]==4||!write&&self.states[i]==2)
    }
    fn table_page()->Option<Arena>{
        let layout=Layout::from_size_align(PAGE,PAGE).ok()?;
        let p=unsafe{alloc_zeroed(layout)};if p.is_null(){return None;}
        let a=Arena{p,pages:1,tables:0};
        if a.addr(1)>0x1_0000_0000||!cpu::writable_identity(a.addr(0)){return None;}Some(a)
    }
    fn pte(&self,k:usize)->Option<*mut u64>{
        let (_,table)=self.pts.iter().find(|(i,_)|*i==k/512)?;
        Some(unsafe{table.p.cast::<u64>().add(k%512)})
    }
    fn backing(&self,k:usize)->Option<*mut u8>{
        self.data.iter().find(|(i,_)|*i==k).map(|(_,a)|a.p)
    }
    fn update(&self,k:usize){
        if let Some(pte)=self.pte(k){
            let flags=match self.states[k]{2=>5|NX,4=>7|NX,_=>0};
            let phys=self.backing(k).map_or(0,|p|p as u64);
            unsafe{pte.write(if flags==0||phys==0{0}else{phys|flags});}
        }
    }
    fn clear_pages(&mut self,first:usize,end:usize){
        let mut i=0;
        while i<self.data.len(){
            let k=self.data[i].0;
            if k>=first&&k<end{
                if let Some(pte)=self.pte(k){unsafe{pte.write(0);}}
                self.data.swap_remove(i);
            }else{i+=1;}
        }
    }
    fn physical_bytes(&self)->usize{(self.pds.len()+self.pts.len()+self.data.len())*PAGE}
}
impl Space{
    fn jsc_physical_bytes(&self)->usize{
        self.jsc_maps.iter().map(|m|m.arena.pages*PAGE).sum::<usize>()
            +self.jsc_sparse.iter().map(|m|m.physical_bytes()+m.states.capacity()).sum::<usize>()
    }
    fn jsc_sparse_contains(&self,addr:u64)->bool{self.jsc_sparse.iter().any(|m|m.locate(addr,1).is_some())}
    pub(super) fn jsc_sparse_writable(&self,addr:u64,len:usize)->bool{
        self.jsc_sparse.iter().any(|m|m.locate(addr,len).is_some_and(|off|m.valid(off,len,true)))
    }
    fn jsc_sparse_map(&mut self,a:u64,b:u64,prot:u64,fixed:bool)->u64{
        if b==0||!matches!(prot,0|1|3){return err(22);}
        if b>MAX_SPARSE{return err(12);}
        let n=b.div_ceil(PAGE as u64)as usize;
        if fixed{
            if a%PAGE as u64!=0{return err(22);}
            let Some(m)=self.jsc_sparse.iter_mut().find(|m|m.locate(a,n*PAGE).is_some())else{return err(22);};
            let start=((a-m.base())/PAGE as u64)as usize;
            m.clear_pages(start,start+n);
            m.states[start..start+n].fill(prot as u8+1);
            return a;
        }
        if self.jsc_sparse.len()>=32||self.jsc_sparse.iter().map(|m|m.span()).sum::<u64>()+n as u64*PAGE as u64>SPARSE_TOTAL{return err(12);}
        let count=n.div_ceil(512*512);
        let mut first=SPARSE_FIRST;
        while first+count<=512&&self.jsc_sparse.iter().any(|m|first<m.first+m.pd_count()&&m.first<first+count){first+=1;}
        if first+count>512{return err(12);}
        if self.jsc_physical_bytes().checked_add(n).is_none_or(|v|v>MAX_TOTAL||v>crate::heap::capacity()/3){return err(12);}
        let mut states=Vec::new();if states.try_reserve_exact(n).is_err()||self.jsc_sparse.try_reserve(1).is_err(){return err(12);}
        states.resize(n,prot as u8+1);
        let m=Sparse{first,states,pds:Vec::new(),pts:Vec::new(),data:Vec::new()};
        let base=m.base();serial::metric("H5K: JSC_SPARSE_RESERVED_BYTES=",m.span());serial::metric("H5K: JSC_SPARSE_BASE=",base);
        self.jsc_sparse.push(m);base
    }
    fn jsc_sparse_protect(&mut self,a:u64,b:u64,prot:u64)->bool{
        if a%PAGE as u64!=0||b==0||b>MAX_SPARSE||!matches!(prot,0|1|3){return false;}
        let n=b.div_ceil(PAGE as u64)as usize;
        let Some(m)=self.jsc_sparse.iter_mut().find(|m|m.locate(a,n*PAGE).is_some())else{return false;};
        let first=((a-m.base())/PAGE as u64)as usize;
        if m.states[first..first+n].contains(&0){return false;}
        m.states[first..first+n].fill(prot as u8+1);
        for (k,_) in &m.data{if *k>=first&&*k<first+n{m.update(*k);}}true
    }
    fn jsc_sparse_unmap(&mut self,a:u64,b:u64)->bool{
        if a%PAGE as u64!=0||b==0||b>MAX_SPARSE{return false;}
        let n=b.div_ceil(PAGE as u64)as usize;
        let Some(i)=self.jsc_sparse.iter().position(|m|m.locate(a,n*PAGE).is_some())else{return false;};
        let m=&mut self.jsc_sparse[i];
        let first=((a-m.base())/PAGE as u64)as usize;
        m.clear_pages(first,first+n);m.states[first..first+n].fill(0);
        if m.states.iter().all(|&s|s==0){
            let m=self.jsc_sparse.remove(i);
            unsafe{for k in 0..m.pd_count(){self.table(1).add(m.first+k).write(0);}}
            drop(m);
        }true
    }
    fn jsc_sparse_commit(&mut self,i:usize,k:usize)->Option<*mut u8>{
        if let Some(p)=self.jsc_sparse.get(i)?.backing(k){return Some(p);}
        if self.jsc_physical_bytes().checked_add(3*PAGE).is_none_or(|v|v>MAX_TOTAL||v>crate::heap::capacity()/3){return None;}
        let pdpt=unsafe{self.table(1)};
        let m=self.jsc_sparse.get_mut(i)?;
        if !matches!(*m.states.get(k)?,2|4){return None;}
        let pd_index=k/(512*512);let pt_index=k/512;
        let pd=if let Some((_,a))=m.pds.iter().find(|(n,_)|*n==pd_index){a.p}
        else{
            m.pds.try_reserve(1).ok()?;let a=Sparse::table_page()?;let p=a.p;
            unsafe{pdpt.add(m.first+pd_index).write(a.addr(0)|7);}
            m.pds.push((pd_index,a));p
        };
        if !m.pts.iter().any(|(n,_)|*n==pt_index){
            m.pts.try_reserve(1).ok()?;let a=Sparse::table_page()?;
            unsafe{pd.cast::<u64>().add(pt_index%512).write(a.addr(0)|7);}
            m.pts.push((pt_index,a));
        }
        m.data.try_reserve(1).ok()?;
        let a=Sparse::table_page()?;let p=a.p;m.data.push((k,a));m.update(k);
        if m.data.len()==1{serial::metric("H5K: JSC_SPARSE_FIRST_COMMIT=",m.base()+k as u64*PAGE as u64);}
        Some(p)
    }
    pub(super) fn jsc_demand_fault(&mut self,addr:u64,error:u64)->bool{
        // Only ring-3 non-present data faults, never protection/execute faults.
        if error&!6!=0||error&4==0{return false;}
        let Some(i)=self.jsc_sparse.iter().position(|m|m.locate(addr,1).is_some())else{return false;};
        let m=&self.jsc_sparse[i];let k=((addr-m.base())/PAGE as u64)as usize;
        if !m.valid(k*PAGE,1,error&2!=0)||m.backing(k).is_some(){return false;}
        self.jsc_sparse_commit(i,k).is_some()
    }
    pub(super) fn jsc_sparse_read(&self,a:u64,out:&mut[u8])->Option<bool>{
        let m=self.jsc_sparse.iter().find(|m|m.locate(a,1).is_some())?;
        let Some(off)=m.locate(a,out.len())else{return Some(false);};
        if !m.valid(off,out.len(),false){return Some(false);}
        for (i,b) in out.iter_mut().enumerate(){
            let pos=off+i;*b=m.backing(pos/PAGE).map_or(0,|p|unsafe{p.add(pos%PAGE).read()});
        }Some(true)
    }
    pub(super) fn jsc_sparse_write(&mut self,a:u64,src:&[u8])->Option<bool>{
        let i=self.jsc_sparse.iter().position(|m|m.locate(a,1).is_some())?;
        let m=&self.jsc_sparse[i];let Some(off)=m.locate(a,src.len())else{return Some(false);};
        if !m.valid(off,src.len(),true){return Some(false);}
        for k in off/PAGE..=(off+src.len()-1)/PAGE{if self.jsc_sparse_commit(i,k).is_none(){return Some(false);}}
        let m=&self.jsc_sparse[i];
        for (j,&b) in src.iter().enumerate(){let pos=off+j;unsafe{m.backing(pos/PAGE).unwrap().add(pos%PAGE).write(b);}}
        Some(true)
    }
    fn jsc_executable(&self,addr:u64)->bool{
        if let Some(m)=self.jsc_maps.iter().find(|m|m.locate(addr,1).is_some()){
            return m.states[((addr-m.base())as usize)/PAGE]==6;
        }
        if !(BASE..BASE+0x200000).contains(&addr){return false;}
        let pt=unsafe{self.table(3).add(((addr-BASE)as usize)/PAGE).read()};
        pt&(7|NX)==5
    }
    pub(super) fn jsc_range(&self,addr:u64,len:usize,write:bool)->Option<*mut u8>{
        for m in &self.jsc_maps{
            if let Some(off)=m.locate(addr,len){
                if (off/PAGE..=(off+len-1)/PAGE).all(|i|matches!(m.states[i],2|4|6)&&(!write||m.states[i]==4)){return Some(m.backing(off));}
                return None;
            }
        }None
    }
    fn jsc_map(&mut self,addr:u64,len:u64,prot:u64,fixed:bool,file:Option<&[u8]>)->u64{
        let Ok(n)=usize::try_from(len)else{return err(22);};let pages=n.div_ceil(PAGE);
        let limit=if file.is_some(){MAX_FILE}else{MAX_ANON};
        if pages==0||!matches!(prot,0|1|3|5)||prot==5&&file.is_none(){return err(22);}
        if pages>limit/PAGE{return err(12);}
        let span=pages*PAGE;
        let slot=if fixed{
            if addr%PAGE as u64!=0{return err(22);}
            let Some(i)=self.jsc_maps.iter().position(|m|m.locate(addr,span).is_some())else{return err(22);};i
        }else{
            let tables=pages.div_ceil(512);
            let mut pd=MAP_FIRST;
            while pd+tables<=512&&self.jsc_maps.iter().any(|m|pd<m.pd+m.arena.tables&&m.pd<pd+tables){pd+=1;}
            if pd+tables>512||self.jsc_maps.len()>=64{return err(12);}
            let allocated=(pages+tables)*PAGE;
            if pages>MAX_FILE/PAGE{serial::metric("H5K: JSC_LARGE_ANON_REQUEST_BYTES=",span as u64);}
            if self.jsc_physical_bytes().checked_add(allocated).is_none_or(|n|n>MAX_TOTAL||n>crate::heap::capacity()/3){return err(12);}
            let Ok(layout)=Layout::from_size_align(allocated,PAGE)else{return err(12);};
            let mut states=Vec::new();if states.try_reserve_exact(pages).is_err()||self.jsc_maps.try_reserve(1).is_err(){return err(12);}states.resize(pages,0);
            let p=unsafe{alloc_zeroed(layout)};if p.is_null(){return err(12);}
            let arena=Arena{p,pages:pages+tables,tables};
            if arena.addr(arena.pages)>0x1_0000_0000||!(0..arena.pages).all(|i|cpu::writable_identity(arena.addr(i))){return err(12);}
            unsafe{for k in 0..tables{self.table(2).add(pd+k).write(arena.addr(k)|7);}}
            self.jsc_maps.push(Mapping{pd,arena,states});self.jsc_maps.len()-1
        };
        let m=&mut self.jsc_maps[slot];let start=if fixed{(addr-m.base())as usize}else{0};
        unsafe{ptr::write_bytes(m.backing(start),0,span);}
        let copied=file.map_or(0,|bytes|{let k=bytes.len().min(span);unsafe{ptr::copy_nonoverlapping(bytes.as_ptr(),m.backing(start),k);}k});
        let first=start/PAGE;
        for i in 0..pages{
            // Pages wholly beyond EOF remain inaccessible. Fixed mappings
            // may later replace those reserved pages with zero-filled BSS.
            let state=if file.is_some()&&i>=copied.div_ceil(PAGE){1}else{prot as u8+1};
            m.set(first+i,state);
        }
        if file.is_none()&&span>MAX_FILE{serial::metric("H5K: JSC_LARGE_ANON_MAPPED_BYTES=",span as u64);}
        m.base()+start as u64
    }
    fn jsc_protect(&mut self,addr:u64,len:u64,prot:u64)->bool{
        if addr%PAGE as u64!=0||len==0||!matches!(prot,0|1|3|5){return false;}
        let Ok(n)=usize::try_from(len)else{return false;};let Some(span)=n.div_ceil(PAGE).checked_mul(PAGE)else{return false;};
        let Some(m)=self.jsc_maps.iter_mut().find(|m|m.locate(addr,span).is_some())else{return false;};
        let first=((addr-m.base())as usize)/PAGE;let end=first+span/PAGE;
        if m.states[first..end].iter().any(|&s|s==0||prot==5&&s!=6){return false;}
        for i in first..end{m.set(i,prot as u8+1);}true
    }
    fn jsc_unmap(&mut self,addr:u64,len:u64)->bool{
        if addr%PAGE as u64!=0||len==0{return false;}
        let Ok(n)=usize::try_from(len)else{return false;};let Some(span)=n.div_ceil(PAGE).checked_mul(PAGE)else{return false;};
        let Some(i)=self.jsc_maps.iter().position(|m|m.locate(addr,span).is_some())else{return false;};
        let m=&mut self.jsc_maps[i];let first=((addr-m.base())as usize)/PAGE;
        for k in first..first+span/PAGE{m.set(k,0);unsafe{ptr::write_bytes(m.backing(k*PAGE),0,PAGE);}}
        if m.states.iter().all(|&s|s==0){
            let m=self.jsc_maps.remove(i);unsafe{for k in 0..m.arena.tables{self.table(2).add(m.pd+k).write(0);}}drop(m);
        }true
    }
    fn jsc_seal_initial(&mut self,addr:u64,len:u64)->bool{
        if addr<BASE||addr%PAGE as u64!=0||len==0||len%PAGE as u64!=0||addr.checked_add(len).is_none_or(|end|end>HLR_GLIBC_BRK){return false;}
        let first=((addr-BASE)/PAGE as u64)as usize;let count=(len/PAGE as u64)as usize;
        unsafe{
            for i in first..first+count{let pt=self.table(3).add(i).read();if pt&(7|NX)!=(7|NX){return false;}}
            for i in first..first+count{let pt=self.table(3).add(i);pt.write(pt.read()&!2);}
        }true
    }
}
fn parse(b:&[u8],bias:u64,cap:u64,main:bool)->Option<HlrStatic<'_>>{
    if b.len()>2*1024*1024||b.get(..7)?!=b"\x7fELF\x02\x01\x01"||u16le(b,16)?!=3||u16le(b,18)?!=62||u32le(b,20)?!=1||u16le(b,52)?!=64||u16le(b,54)?!=56{return None;}
    let entry=bias.checked_add(u64le(b,24)?)?;let ph=usize::try_from(u64le(b,32)?).ok()?;let count=u16le(b,56)?as usize;
    if ph<64||!(1..=32).contains(&count)||ph.checked_add(count*56)?>b.len(){return None;}
    let mut segments=Vec::new();let mut phdr=None;let mut relro=None;let mut interp=false;let mut stack=false;let mut dynamic=false;
    for i in 0..count{
        let o=ph+i*56;let ty=u32le(b,o)?;let flags=u32le(b,o+4)?;
        let off=usize::try_from(u64le(b,o+8)?).ok()?;let va=bias.checked_add(u64le(b,o+16)?)?;
        let fs=usize::try_from(u64le(b,o+32)?).ok()?;let mem=usize::try_from(u64le(b,o+40)?).ok()?;
        let bytes=b.get(off..off.checked_add(fs)?)?;
        match ty{
            1=>{
                if !matches!(flags,4|5|6)||u64le(b,o+48)?!=4096||va%4096!=off as u64%4096||fs>mem||mem==0||va.checked_add(mem as u64)?>bias+cap{return None;}
                if segments.iter().any(|s:&HlrSegment<'_>|va/4096<=(s.va+s.mem as u64-1)/4096&&s.va/4096<=(va+mem as u64-1)/4096){return None;}
                if off==0&&flags==4&&fs>=ph+count*56{phdr=Some(va.checked_add(ph as u64)?);}
                segments.push(HlrSegment{va,bytes,mem,flags});
            },
            2 if !dynamic&&flags==6=>dynamic=true,
            3 if main&&!interp&&bytes==b"/lib64/ld-linux-x86-64.so.2\0"=>interp=true,
            4|6|7|0x6474e550|0x6474e553 if flags==4=>{},
            0x6474e551 if !stack&&flags==6=>stack=true,
            0x6474e552 if relro.is_none()&&flags==4=>relro=Some((va,va.checked_add(mem as u64)?)),
            _=>return None,
        }
    }
    if interp!=main||!dynamic||!segments.iter().any(|s|s.flags==5&&entry>=s.va&&entry<s.va+s.bytes.len()as u64){return None;}
    // Some distro ld.so builds omit GNU_STACK. No executable stack is ever mapped.
    if main&&!stack{return None;}
    let (a,z)=relro?;
    if z%4096!=0||!segments.iter().any(|s|s.flags==6&&a>=s.va&&z<=s.va+s.mem as u64){return None;}
    Some(HlrStatic{entry,phdr:phdr?,phnum:count as u64,segments,relro})
}
fn launch(r:&mut Runtime,mut session:Session)->Option<u32>{
    let probe=session.lookup(b"probe")?;let loader=session.lookup(b"ld-linux-x86-64.so.2")?;
    if session.lookup(b"libjavascriptcoregtk-4.1.so.0").is_none(){serial::line("H5K: JSC_ENGINE_FILE_MISSING");return None;}
    let pbytes=session.files[probe].load()?.to_vec();
    let lbytes=session.files[loader].load()?.to_vec();
    let Some(mut image)=parse(&pbytes,BASE,0x80000,true)else{serial::line("H5K: JSC_PROBE_ELF_REJECTED");return None;};
    let Some(ld)=parse(&lbytes,LD_BASE,0x80000,false)else{serial::line("H5K: JSC_LOADER_ELF_REJECTED");return None;};
    let ld_entry=ld.entry;image.segments.extend(ld.segments);
    let mut entropy=[0u8;16];if !crate::security::random(&mut entropy){serial::line("H5K: JSC_ENTROPY_BLOCKED");return None;}
    let (mut space,_)=Space::hlr_glibc(&image,&entropy)?;
    let sp=BASE+496*PAGE as u64-512;
    // Real Linux initial stack: main program PHDR/ENTRY and ld.so AT_BASE,
    // isolated bundle library search path and JIT-disabled engine policy.
    let argv=sp+352;let env1=sp+384;let env2=sp+416;let env3=sp+448;let rnd=sp+480;
    let words=[1u64,argv,0,env1,env2,env3,0,
        3,image.phdr,4,56,5,image.phnum,6,PAGE as u64,7,LD_BASE,9,image.entry,
        11,1000,12,1000,13,1000,14,1000,23,0,25,rnd,31,argv,0,0];
    let mut buf=[0u8;512];
    for(i,w)in words.iter().enumerate(){buf[i*8..i*8+8].copy_from_slice(&w.to_le_bytes());}
    let path=b"/hi5/jsc-probe\0";buf[352..352+path.len()].copy_from_slice(path);
    let env=b"LD_LIBRARY_PATH=/hi5/lib\0";buf[384..384+env.len()].copy_from_slice(env);
    let jit=b"JSC_useJIT=false\0";buf[416..416+jit.len()].copy_from_slice(jit);
    // Diagnostic only: upstream WebKit 2.52.6 supports this setting.
    // The offline test cannot yet reserve the 128 GiB sparse cage.
    // This is NOT a qualified security profile for website browsing.
    let cage=b"GIGACAGE_ENABLED=0\0";buf[448..448+cage.len()].copy_from_slice(cage);
    buf[480..496].copy_from_slice(&entropy);entropy.fill(0);
    if !Session::write_out(&mut space,sp,&buf){return None;}buf.fill(0);
    let pid=r.spawn(Program::LinuxElf,0,&[])?;let slot=r.index(pid)?;
    let p=r.slots[slot].as_mut()?;p.space=space;p.jsc=Some(session);p.threads[0].as_mut()?.frame=Frame::new(ld_entry,sp,0);
    serial::metric("H5K: JSC_LOADER_ENTRY=",ld_entry);
    serial::metric("H5K: JSC_PROBE_ENTRY=",image.entry);
    Some(pid)
}
pub(super) fn attempt(){
    let Some(session)=Session::discover()else{return;};
    serial::line("H5K: JSC_ATTEMPT_BEGIN");
    serial::metric("H5K: JSC_BUNDLE_FILES=",session.files.len()as u64);
    serial::line("H5K: JSC_OFFLINE_DIAGNOSTIC_JIT_AND_GIGACAGE_DISABLED");
    // The scheduler currently preserves only x87/SSE state. Never launch
    // this experiment when CPUID advertises AVX or XSAVE state support.
    let features=unsafe{core::arch::x86_64::__cpuid(1)};
    serial::metric("H5K: JSC_CPU_CPUID1_ECX=",features.ecx as u64);
    if features.ecx&((1<<12)|(1<<26)|(1<<27)|(1<<28)|(1<<29))!=0||features.edx&(1<<26)==0{
        serial::line("H5K: JSC_CPU_PROFILE_UNSUPPORTED");
        serial::line("H5K: JSC_ATTEMPT_BLOCKED");serial::line("H5K: JSC_ATTEMPT_DONE");return;
    }
    serial::line("H5K: JSC_CPU_SSE_PROFILE_OK");
    let mut r=Runtime::new();
    let Some(pid)=launch(&mut r,session)else{serial::line("H5K: JSC_ATTEMPT_BLOCKED");serial::line("H5K: JSC_ATTEMPT_DONE");return;};
    for _ in 0..4096{
        if !r.run_one(){platform::wait_tick();}
        let Some(p)=r.index(pid).and_then(|i|r.slots[i].as_ref())else{break;};
        if p.threads.iter().flatten().any(|t|t.state==State::Faulted)||p.threads.iter().flatten().all(|t|t.state==State::Exited){break;}
    }
    if let Some(p)=r.index(pid).and_then(|i|r.slots[i].as_ref()){
        if let (Some(t),Some(s))=(p.threads[0],p.jsc.as_ref()){
            serial::metric("H5K: JSC_GUEST_SYSCALLS=",s.calls);
            serial::metric("H5K: JSC_GUEST_EXIT=",t.code);
            serial::metric("H5K: JSC_GUEST_LAST_RIP=",t.frame.r[15]);
            if let Some(t)=p.threads.iter().flatten().find(|t|t.state==State::Faulted){
                // Capture actual fault instruction bytes (not guessed fault type).
                let mut instruction=[0u8;16];
                if p.space.linux_copy_in(t.frame.r[15],&mut instruction){
                    serial::write("H5K: JSC_FAULT_INSTRUCTION=");
                    for byte in instruction{serial::hex(byte as u64);serial::write(" ");}serial::write("\r\n");
                }
                for (i,value) in t.frame.r.iter().enumerate(){serial::write("H5K: JSC_FAULT_REG ");serial::hex(i as u64);serial::write("=");serial::hex(*value);serial::write("\r\n");}
                serial::metric("H5K: JSC_FAULT_FS=",t.linux_fs);
            }
            serial::write("H5K: JSC_GUEST_STDOUT=");if let Ok(x)=core::str::from_utf8(&s.stdout){serial::line(x);}else{serial::line("(non-UTF8)");}
            serial::write("H5K: JSC_GUEST_STDERR=");if let Ok(x)=core::str::from_utf8(&s.stderr){serial::line(x);}else{serial::line("(non-UTF8)");}
            if t.state==State::Exited&&t.code==42&&p.threads.iter().flatten().all(|t|t.state==State::Exited)&&s.stdout.as_slice()==RESULT&&s.calls>0&&s.files.iter().any(|f|f.name()==b"libjavascriptcoregtk-4.1.so.0"&&f.bytes.is_some()){
                serial::line("H5K: HLR_NATIVE_JAVASCRIPTCORE_CPL3_OK");
            }else{serial::line("H5K: JSC_ATTEMPT_BLOCKED");}
        }
    }
    r.terminate(pid);
    serial::line("H5K: JSC_ATTEMPT_DONE");
}

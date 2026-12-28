//! Hi5FS v1/v2 unchanged on disk; v3 opt-in 1024-entry expansion with copy-on-write metadata.
//! No legacy sector is ever written. One authenticated local workspace, not OS-level ACL isolation.
use alloc::{vec,vec::Vec,string::String};
pub const FIRST:u32=6466;
pub const END:u32=8192;
const META:u32=16;
const BANK:u32=META+1;
const DATA:u32=FIRST+2*BANK;
pub const BLOCKS:usize=(END-DATA)as usize;
pub const MAX_FILE:usize=256*1024; // legacy application/volume limit
pub const LARGE_MAX:usize=2*1024*1024*1024;
pub const BUFFERED_MAX:usize=4*1024*1024;
pub const CHUNK:usize=64*1024;
pub const EXPANSION_LBA:u32=32768;
pub const EXPANSION_MAGIC:&[u8;8]=b"H5EXP002";
pub const EXPANSION_V3_MAGIC:&[u8;8]=b"H5EXP003";
const V3_META:u32=256;
fn meta(version:u32)->u32{if version==3{V3_META}else{META}}
fn bank_size(version:u32)->u32{meta(version)+1}
fn data_start(version:u32)->u32{FIRST+2*bank_size(version)}
fn count_limit(version:u32)->usize{meta(version)as usize*512/RECORD}
pub const MAX_SECTORS:u32=8*1024*1024; // 4 GiB physical volume
pub fn expansion_end(h:&[u8;512],sectors:u32)->Option<u32>{
    let version=get(h,8);
    if !((&h[..8]==EXPANSION_MAGIC&&version==2)||(&h[..8]==EXPANSION_V3_MAGIC&&version==3))||get(h,12)!=sectors||sectors<=EXPANSION_LBA+bank_size(version)*2+1||sectors>MAX_SECTORS||h[16..508].iter().any(|v|*v!=0)||get(h,508)!=crc(&h[..508]){return None;}
    FIRST.checked_add(sectors-EXPANSION_LBA-1)
}
const RECORD:usize=128;
const MAGIC:&[u8;8]=b"H5FS0001";
pub const ROOT:u32=1;
pub const HOME:u32=5;
pub const DOCUMENTS:u32=7;
pub const DOWNLOADS:u32=8;
type R<T>=Result<T,&'static str>;
pub trait Device{
    fn read(&mut self,lba:u32,b:&mut[u8;512])->bool;
    fn write(&mut self,lba:u32,b:&[u8;512])->bool;
    fn flush(&mut self)->bool;
    fn end(&self)->u32{END}
    fn version(&self)->u32{if self.end()==END{1}else{2}}
    fn read_blocks(&mut self,lba:u32,b:&mut[u8])->bool{
        if b.is_empty()||b.len()>CHUNK||b.len()%512!=0||lba<FIRST||lba as u64+b.len()as u64/512>self.end()as u64{return false;}
        for (i,q) in b.chunks_exact_mut(512).enumerate(){if !self.read(lba+i as u32,q.try_into().unwrap()){return false;}}true
    }
    fn write_blocks(&mut self,lba:u32,b:&[u8])->bool{
        if b.is_empty()||b.len()>CHUNK||b.len()%512!=0||lba<FIRST||lba as u64+b.len()as u64/512>self.end()as u64{return false;}
        for (i,q) in b.chunks_exact(512).enumerate(){if !self.write(lba+i as u32,q.try_into().unwrap()){return false;}}true
    }
}
const fn crc_table()->[u32;256]{let mut t=[0;256];let mut i=0;while i<256{let mut v=i as u32;let mut j=0;while j<8{v=(v>>1)^if v&1!=0{0xedb88320}else{0};j+=1;}t[i]=v;i+=1;}t}
const CRC_TABLE:[u32;256]=crc_table();
fn crc_step(mut v:u32,b:&[u8])->u32{for &x in b{v=(v>>8)^CRC_TABLE[((v as u8)^x)as usize];}v}
fn crc(b:&[u8])->u32{!crc_step(0xffffffff,b)}
fn limit(end:u32)->usize{if end==END{MAX_FILE}else{LARGE_MAX}}
fn extent_limit(end:u32,version:u32)->usize{end.saturating_sub(data_start(version))as usize}
fn geometry(end:u32)->bool{end==END||(end>END&&end<=FIRST+MAX_SECTORS-EXPANSION_LBA-1)}
fn get(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
fn put(b:&mut[u8],i:usize,v:u32){b[i..i+4].copy_from_slice(&v.to_le_bytes());}
fn get64(b:&[u8],i:usize)->u64{u64::from_le_bytes(b[i..i+8].try_into().unwrap())}
fn put64(b:&mut[u8],i:usize,v:u64){b[i..i+8].copy_from_slice(&v.to_le_bytes());}
// 7-Zip's archive attribute word can carry POSIX mode in its high
// 16 bits, signalled by 0x8000. Store the mode as metadata, never
// create special files or apply privileged permission bits.
pub fn normalize_windows_attrs(dir:bool,attrs:u32)->Option<u32>{
    let unix=attrs&0x8000!=0;
    let low=attrs&0xffff;
    let mode=attrs>>16;
    let w=low&!0x8000;
    if w&!0xb7!=0||!dir&&w&16!=0||w&128!=0&&w&!128!=0{return None;}
    let mut flags=w&0x27;
    if unix{
        let kind=mode&0xf000;
        if mode&0x0e00!=0||kind!=0&&kind!=if dir{0x4000}else{0x8000}{return None;}
        if !dir&&mode&0x80==0{flags|=1;}
        Some((mode<<16)|0x8000|flags)
    }else if mode!=0{None}else{Some(flags)}
}
fn name_ok(n:&str)->bool{!n.is_empty()&&n.len()<=64&&n!="."&&n!=".."&&n.trim()==n&&n.bytes().all(|b|(32..127).contains(&b)&&!b"\\/:*?\"<>|".contains(&b))}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Entry{pub id:u32,pub parent:u32,pub dir:bool,pub owner:u8,pub len:u32,pub created:u64,pub modified:u64,win_attrs:u32,start:u32,sum:u32,name:[u8;64],n:u8}
impl Entry{
    fn new(id:u32,parent:u32,dir:bool,owner:u8,name:&str,now:u64)->Self{let mut b=[0;64];b[..name.len()].copy_from_slice(name.as_bytes());Self{id,parent,dir,owner,len:0,created:now,modified:now,win_attrs:0,start:0,sum:crc(&[]),name:b,n:name.len()as u8}}
    pub fn windows_attrs(&self)->u32{let flags=self.win_attrs&0x27;if self.dir{16|flags}else if flags==0{128}else{flags}}
    pub fn name(&self)->&str{core::str::from_utf8(&self.name[..self.n as usize]).unwrap_or("")}
    fn blocks(&self)->usize{(self.len as usize+511)/512}
    fn encode(&self,b:&mut[u8]){put(b,0,self.id);put(b,4,self.parent);b[8]=if self.dir{1}else{2};b[9]=self.owner;b[10]=self.n;put(b,12,self.len);put(b,16,self.start);put(b,20,self.sum);put64(b,24,self.created);put64(b,32,self.modified);b[40..104].copy_from_slice(&self.name);put(b,104,self.win_attrs);}
    fn decode(b:&[u8],end:u32,version:u32)->R<Self>{let id=get(b,0);let parent=get(b,4);let kind=b[8];let owner=b[9];let n=b[10];if id==0||!matches!(kind,1|2)||owner>1||n>64||b[11]!=0||b[108..].iter().any(|v|*v!=0)||normalize_windows_attrs(kind==1,get(b,104))!=Some(get(b,104))||version<3&&get(b,104)!=0||owner==0&&get(b,104)!=0{return Err("Invalid entry");}let name:[u8;64]=b[40..104].try_into().unwrap();let s=core::str::from_utf8(&name[..n as usize]).map_err(|_|"Invalid name")?;if name[n as usize..].iter().any(|v|*v!=0)||if id==ROOT{n!=0}else{!name_ok(s)}{return Err("Invalid name");}let e=Self{id,parent,dir:kind==1,owner,len:get(b,12),start:get(b,16),sum:get(b,20),created:get64(b,24),modified:get64(b,32),win_attrs:get(b,104),name,n};if e.len as usize>limit(end)||(e.dir&&e.len!=0)||(e.len==0&&(e.start!=0||e.sum!=crc(&[])))||e.blocks()>extent_limit(end,version)||(e.blocks()>0&&(e.start as usize>=extent_limit(end,version)||e.start as usize+e.blocks()>extent_limit(end,version))){return Err("Invalid extent");}Ok(e)}
}
#[derive(Clone,Debug,PartialEq,Eq)]struct Catalog{gen:u32,next:u32,entries:Vec<Entry>}
impl Catalog{
    fn find(&self,id:u32)->Option<&Entry>{self.entries.iter().find(|e|e.id==id)}
    fn child(&self,p:u32,n:&str)->Option<&Entry>{self.entries.iter().find(|e|e.parent==p&&e.name().eq_ignore_ascii_case(n))}
    fn validate(&self,end:u32,version:u32)->R<()>{
        if self.gen==0||self.next<14||self.entries.len()>count_limit(version){return Err("Bad catalogue");}
        let r=self.find(ROOT).ok_or("Root missing")?;if r.parent!=0||!r.dir||r.owner!=0||r.n!=0{return Err("Bad root");}
        let home=self.find(HOME).ok_or("Home missing")?;if !home.dir||home.owner!=0||home.parent!=4{return Err("Bad home");}
        for (id,parent,name) in [(2,1,"System"),(3,1,"Applications"),(4,1,"Users"),(6,5,"Desktop"),(7,5,"Documents"),(8,5,"Downloads"),(9,5,"Pictures"),(10,5,"Music"),(11,5,"Videos"),(12,1,"ProgramData"),(13,1,"Recovery"),(14,1,"Temp")]{
            let e=self.find(id).ok_or("System directory missing")?;if e.parent!=parent||!e.dir||e.owner!=0||e.name()!=name{return Err("System directory invalid");}
        }
        let mut used:Vec<(u32,u32)>=Vec::new();
        for (i,e)in self.entries.iter().enumerate(){
            if normalize_windows_attrs(e.dir,e.win_attrs)!=Some(e.win_attrs)||version<3&&e.win_attrs!=0||e.owner==0&&e.win_attrs!=0{return Err("Invalid Windows attributes");}
            if e.id>=self.next||(e.id>14&&e.owner!=1)||self.entries[..i].iter().any(|v|v.id==e.id||(v.parent==e.parent&&v.name().eq_ignore_ascii_case(e.name()))){return Err("Duplicate entry");}
            if e.id!=ROOT{if !self.find(e.parent).is_some_and(|v|v.dir){return Err("Missing parent");}let mut p=e.parent;let mut writable=false;for _ in 0..count_limit(version){if p==HOME||matches!(p,6..=11){writable=true;}if p==ROOT{break;}p=self.find(p).ok_or("Missing ancestor")?.parent;}if p!=ROOT||e.owner==1&&!writable{return Err("Directory loop or protected parent");}}
            if e.len as usize>limit(end)||e.start as usize+e.blocks()>extent_limit(end,version){return Err("Invalid extent");}if e.blocks()>0{used.push((e.start,e.start+e.blocks()as u32));}
        }used.sort_unstable();if used.windows(2).any(|v|v[0].1>v[1].0){return Err("Overlapping extents");}Ok(())
    }
    fn bytes(&self,version:u32)->Vec<u8>{let mut b=vec![0;meta(version) as usize*512];for(i,e)in self.entries.iter().enumerate(){e.encode(&mut b[i*RECORD..(i+1)*RECORD]);}b}
    fn from_bytes(gen:u32,next:u32,count:usize,b:&[u8],end:u32,version:u32)->R<Self>{if count>count_limit(version)||b.len()!=count_limit(version)*RECORD||b[count*RECORD..].iter().any(|x|*x!=0){return Err("Bad catalogue length");}let mut entries=Vec::new();for i in 0..count{entries.push(Entry::decode(&b[i*RECORD..(i+1)*RECORD],end,version)?);}let c=Self{gen,next,entries};c.validate(end,version)?;Ok(c)}
    fn writable_parent(&self,id:u32)->bool{self.find(id).is_some_and(|e|e.dir&&(e.owner==1||id==HOME||matches!(id,6..=11)))}
}
fn read_range(d:&mut impl Device,e:&Entry,offset:u64,out:&mut[u8])->R<()>{
    if e.dir||offset>e.len as u64||out.len()as u64>e.len as u64-offset{return Err("File range outside extent");}
    let mut done=0usize;
    while done<out.len(){
        let pos=offset+done as u64;let lba=data_start(d.version())+e.start+(pos/512)as u32;let skip=(pos%512)as usize;
        let remaining=out.len()-done;
        if skip==0&&remaining>=512{let n=(remaining/512*512).min(CHUNK);if !d.read_blocks(lba,&mut out[done..done+n]){return Err("File read failed");}done+=n;}
        else{let mut b=[0;512];if !d.read(lba,&mut b){return Err("File read failed");}let n=remaining.min(512-skip);out[done..done+n].copy_from_slice(&b[skip..skip+n]);done+=n;}
    }Ok(())
}
fn verify_data(d:&mut impl Device,e:&Entry)->R<()>{
    if e.dir{return Err("Directory is not a file");}
    let mut buf=vec![0;CHUNK.min(e.len as usize)];let mut pos=0u64;let mut sum=0xffffffff;
    while pos<e.len as u64{let n=buf.len().min((e.len as u64-pos)as usize);read_range(d,e,pos,&mut buf[..n])?;sum=crc_step(sum,&buf[..n]);pos+=n as u64;}
    if !sum!=e.sum{return Err("File checksum failed");}Ok(())
}
fn read_data(d:&mut impl Device,e:&Entry)->R<Vec<u8>>{
    if e.dir{return Err("Directory is not a file");}
    if e.len as usize>BUFFERED_MAX{return Err("Large file - use streaming access or copy");}
    let mut v=vec![0;e.len as usize];read_range(d,e,0,&mut v)?;if crc(&v)!=e.sum{return Err("File checksum failed");}Ok(v)
}
fn bank(d:&mut impl Device,base:u32)->R<Option<Catalog>>{let end=d.end();let version=d.version();let mut h=[0;512];if !d.read(base,&mut h){return Err("Metadata read failed");}if &h[..8]!=MAGIC||get(&h,508)!=crc(&h[..508])||get(&h,8)!=version||get(&h,28)!=data_start(version)||get(&h,32)!=end{return Ok(None);}
    let mut b=vec![0;meta(version) as usize*512];for(i,c)in b.chunks_mut(CHUNK).enumerate(){if !d.read_blocks(base+1+(i*CHUNK/512)as u32,c){return Err("Metadata read failed");}}
    if crc(&b)!=get(&h,24){return Ok(None);}let Ok(c)=Catalog::from_bytes(get(&h,12),get(&h,16),get(&h,20)as usize,&b,end,version)else{return Ok(None);};
    if end==END{for e in c.entries.iter().filter(|e|!e.dir){if verify_data(d,e).is_err(){return Ok(None);}}}Ok(Some(c))
}
fn write_bank(d:&mut impl Device,base:u32,c:&Catalog)->R<()>{
    let end=d.end();let version=d.version();c.validate(end,version)?;let b=c.bytes(version);for(i,part)in b.chunks(CHUNK).enumerate(){if !d.write_blocks(base+1+(i*CHUNK/512)as u32,part){return Err("Metadata write failed");}}
    if !d.flush(){return Err("Metadata flush failed");}let mut h=[0;512];h[..8].copy_from_slice(MAGIC);put(&mut h,8,version);put(&mut h,12,c.gen);put(&mut h,16,c.next);put(&mut h,20,c.entries.len()as u32);put(&mut h,24,crc(&b));put(&mut h,28,data_start(version));put(&mut h,32,end);let sum=crc(&h[..508]);put(&mut h,508,sum);
    if !d.write(base,&h)||!d.flush(){return Err("Commit failed");}
    if bank(d,base)?.as_ref()!=Some(c){return Err("Commit readback failed");}Ok(())
}
pub struct Fs{end:u32,version:u32,cat:Catalog,old:Option<Catalog>,base:u32,pub recovered:bool,pub readonly:bool}
impl Fs{
    pub fn mount(d:&mut impl Device)->R<Option<Self>>{
        let end=d.end();let version=d.version();if !geometry(end)||!matches!((version,end==END),(1,true)|(2,false)|(3,false))||end<=data_start(version){return Err("Invalid volume geometry");}let a=bank(d,FIRST)?;let b=bank(d,FIRST+bank_size(version))?;
        let (cat,old,base)=match(a,b){(Some(a),Some(b))=>{if a.gen==b.gen&&a!=b{return Err("Conflicting catalogue generations");}if a.gen>=b.gen{(a,Some(b),FIRST)}else{(b,Some(a),FIRST+bank_size(version))}},(Some(a),None)=>(a,None,FIRST),(None,Some(b))=>(b,None,FIRST+bank_size(version)),(None,None)=>{let mut h=[0;512];for lba in FIRST..(if end==END{END}else{data_start(version)}){if !d.read(lba,&mut h){return Err("Volume scan failed");}if h.iter().any(|x|*x!=0){return Err("Unrecognised or damaged Hi5FS - no writes");}}return Ok(None);}};
        let mut h=[0;512];let other=if base==FIRST{FIRST+bank_size(version)}else{FIRST};let recovered=old.is_none()&&d.read(other,&mut h)&&h.iter().any(|b|*b!=0);
        Ok(Some(Self{end,version,cat,old,base,recovered,readonly:false}))
    }
    pub fn format(d:&mut impl Device,username:&str,now:u64)->R<Self>{
        let end=d.end();let version=d.version();if Self::mount(d)?.is_some(){return Err("Volume already exists");}
        let home=if name_ok(username){username}else{"Local"};let mut entries=Vec::new();
        for(id,p,n)in [(1,0,""),(2,1,"System"),(3,1,"Applications"),(4,1,"Users"),(5,4,home),(6,5,"Desktop"),(7,5,"Documents"),(8,5,"Downloads"),(9,5,"Pictures"),(10,5,"Music"),(11,5,"Videos"),(12,1,"ProgramData"),(13,1,"Recovery"),(14,1,"Temp")]{entries.push(Entry::new(id,p,true,0,n,now));}
        let cat=Catalog{gen:1,next:15,entries};write_bank(d,FIRST,&cat)?;Ok(Self{end,version,cat,old:None,base:FIRST,recovered:false,readonly:false})
    }
    pub fn entries(&self)->&[Entry]{&self.cat.entries}
    pub fn entry(&self,id:u32)->Option<&Entry>{self.cat.find(id)}
    pub fn child(&self,p:u32,n:&str)->Option<u32>{self.cat.child(p,n).map(|e|e.id)}
    pub fn resolve(&self,cwd:u32,path:&str)->Option<u32>{let mut p=if path.starts_with('/'){ROOT}else{cwd};for n in path.split('/').filter(|n|!n.is_empty()){if n=="."{continue;}if n==".."{p=self.entry(p)?.parent.max(ROOT);}else{p=self.child(p,n)?;}}Some(p)}
    pub fn split_path(&self,cwd:u32,path:&str)->R<(u32,String)>{let (p,n)=match path.rsplit_once('/') {Some((p,n))=>(self.resolve(cwd,if p.is_empty(){"/"}else{p}).ok_or("Parent not found")?,n),None=>(cwd,path)};if !name_ok(n){return Err("Invalid name (1-64 ASCII characters)");}Ok((p,String::from(n)))}
    pub fn path(&self,id:u32)->String{let mut names=Vec::new();let mut p=id;for _ in 0..self.catalogue_limit(){if p==ROOT{break;}let Some(e)=self.entry(p)else{return String::from("?");};names.push(e.name());p=e.parent;}let mut s=String::new();for n in names.iter().rev(){s.push('/');s.push_str(n);}if s.is_empty(){s.push('/');}s}
    pub fn generation(&self)->u32{self.cat.gen}
    pub fn used_blocks(&self)->usize{self.cat.entries.iter().map(|e|e.blocks()).sum()}
    pub fn version(&self)->u32{self.version}
    pub fn catalogue_limit(&self)->usize{count_limit(self.version)}
    pub fn capacity_bytes(&self)->u64{extent_limit(self.end,self.version)as u64*512}
    pub fn max_file(&self)->usize{limit(self.end)}
    fn disk_ok(&self,d:&impl Device)->R<()>{if d.end()!=self.end||d.version()!=self.version{Err("Volume geometry changed; remount")}else{Ok(())}}
    fn alloc_reserved(&self,n:usize,extra:&[Entry])->R<u32>{
        if n==0{return Ok(0);}let mut used:Vec<(u32,u32)>=Vec::new();
        for c in core::iter::once(&self.cat).chain(self.old.iter()){for e in &c.entries{if e.blocks()>0{used.push((e.start,e.start+e.blocks()as u32));}}}
        for e in extra{if e.blocks()>0{used.push((e.start,e.start+e.blocks()as u32));}}
        used.sort_unstable();let mut cursor=0u32;
        for (a,b) in used{if a>=cursor&&a as usize-cursor as usize>=n{return Ok(cursor);}cursor=cursor.max(b);}
        if extent_limit(self.end,self.version).saturating_sub(cursor as usize)>=n{Ok(cursor)}else{Err("No contiguous space (previous generation retained)")}
    }
    fn commit(&mut self,d:&mut impl Device,mut c:Catalog)->R<()>{self.disk_ok(d)?;if self.readonly{return Err("Volume read-only; reopen");}c.gen=self.cat.gen.checked_add(1).ok_or("Generation exhausted")?;c.validate(self.end,self.version)?;let base=if self.base==FIRST{FIRST+bank_size(self.version)}else{FIRST};if let Err(e)=write_bank(d,base,&c){self.readonly=true;return Err(e);}self.old=Some(core::mem::replace(&mut self.cat,c));self.base=base;self.recovered=false;Ok(())}
    pub fn read(&self,d:&mut impl Device,id:u32)->R<Vec<u8>>{self.disk_ok(d)?;read_data(d,self.entry(id).ok_or("File missing")?)}
    // Raw range access: no whole-file CRC claim; use check for integrity.
    pub fn read_at(&self,d:&mut impl Device,id:u32,offset:u64,out:&mut[u8])->R<()>{self.disk_ok(d)?;read_range(d,self.entry(id).ok_or("File missing")?,offset,out)}
    pub fn verify_file(&self,d:&mut impl Device,id:u32)->R<()>{self.disk_ok(d)?;verify_data(d,self.entry(id).ok_or("File missing")?)}
    pub fn mkdir(&mut self,d:&mut impl Device,parent:u32,name:&str,now:u64)->R<u32>{self.add(d,parent,name,true,&[],now)}
    pub fn create(&mut self,d:&mut impl Device,parent:u32,name:&str,data:&[u8],now:u64)->R<u32>{self.add(d,parent,name,false,data,now)}
    fn add(&mut self,d:&mut impl Device,parent:u32,name:&str,dir:bool,data:&[u8],now:u64)->R<u32>{if !self.cat.writable_parent(parent){return Err("Protected directory");}if !name_ok(name)||self.child(parent,name).is_some(){return Err("Invalid or duplicate name");}if self.cat.entries.len()>=self.catalogue_limit(){return Err("Catalogue full");}let mut c=self.cat.clone();let id=c.next;c.next=c.next.checked_add(1).ok_or("ID exhausted")?;let mut e=Entry::new(id,parent,dir,1,name,now);if !dir{self.payload(d,&mut e,data)?;}c.entries.push(e);self.commit(d,c)?;Ok(id)}
    fn payload(&mut self,d:&mut impl Device,e:&mut Entry,data:&[u8])->R<()>{
        self.stage(d,e,data.len(),None,|_,pos,out|{out.copy_from_slice(&data[pos as usize..pos as usize+out.len()]);Ok(())})
    }
    fn stage<D:Device>(&mut self,d:&mut D,e:&mut Entry,length:usize,expected:Option<u32>,fill:impl FnMut(&mut D,u64,&mut[u8])->R<()>)->R<()>{self.stage_reserved(d,e,length,expected,&[],fill)}
    fn stage_reserved<D:Device>(&mut self,d:&mut D,e:&mut Entry,length:usize,expected:Option<u32>,extra:&[Entry],mut fill:impl FnMut(&mut D,u64,&mut[u8])->R<()>)->R<()>{
        self.disk_ok(d)?;if self.readonly{return Err("Volume read-only; reopen");}
        if length>self.max_file(){return Err("File exceeds volume limit");}
        let start=self.alloc_reserved((length+511)/512,extra)?;let mut buf=vec![0;CHUNK];let mut pos=0usize;let mut sum=0xffffffff;
        while pos<length{
            let n=(length-pos).min(CHUNK);let padded=(n+511)/512*512;
            fill(d,pos as u64,&mut buf[..n])?;sum=crc_step(sum,&buf[..n]);buf[n..padded].fill(0);
            if !d.write_blocks(data_start(self.version)+start+(pos/512)as u32,&buf[..padded]){self.readonly=true;return Err("Data write failed");}pos+=n;
        }
        if expected.is_some_and(|v|v!=!sum){return Err("Source checksum failed");}
        if !d.flush(){self.readonly=true;return Err("Data flush failed");}
        e.start=start;e.len=length as u32;e.sum=!sum;
        if verify_data(d,e).is_err(){self.readonly=true;return Err("Data readback failed");}Ok(())
    }
    fn create_from<D:Device>(&mut self,d:&mut D,parent:u32,name:&str,length:usize,now:u64,expected:Option<u32>,fill:impl FnMut(&mut D,u64,&mut[u8])->R<()>)->R<u32>{
        if !self.cat.writable_parent(parent)||!name_ok(name)||self.child(parent,name).is_some(){return Err("Protected directory or invalid name");}
        if self.cat.entries.len()>=self.catalogue_limit(){return Err("Catalogue full");}
        let mut c=self.cat.clone();let id=c.next;c.next=c.next.checked_add(1).ok_or("ID exhausted")?;
        let mut e=Entry::new(id,parent,false,1,name,now);self.stage(d,&mut e,length,expected,fill)?;
        c.entries.push(e);self.commit(d,c)?;Ok(id)
    }
    // Derived file from an immutable, CRC-verified source on the same disk.
    pub fn create_derived<D:Device>(&mut self,d:&mut D,source:u32,parent:u32,name:&str,length:usize,now:u64,mut fill:impl FnMut(u64,&mut[u8],&mut dyn FnMut(u64,&mut[u8])->R<()>)->R<()>)->R<u32>{
        let e=*self.entry(source).ok_or("Source missing")?;if e.dir||e.owner!=1{return Err("Invalid source");}self.verify_file(d,source)?;
        self.create_from(d,parent,name,length,now,None,|disk,pos,out|{let mut reader=|off,b:&mut[u8]|read_range(disk,&e,off,b);fill(pos,out,&mut reader)})
    }
    pub fn create_stream(&mut self,d:&mut impl Device,parent:u32,name:&str,length:usize,now:u64,mut fill:impl FnMut(u64,&mut[u8])->R<()>)->R<u32>{
        self.create_from(d,parent,name,length,now,None,|_,pos,b|fill(pos,b))
    }
    // Windows flags live in the existing V3 catalogue transaction, not
    // a process-local table. A no-op on an older volume is permitted.
    pub fn set_windows_attrs(&mut self,d:&mut impl Device,id:u32,attrs:u32)->R<()>{
        let old=*self.entry(id).ok_or("Entry missing")?;
        if old.owner!=1{return Err("Protected Windows attributes");}
        let flags=normalize_windows_attrs(old.dir,attrs).ok_or("Invalid Windows attributes")?;
        if flags==old.win_attrs{return Ok(());}
        if self.version<3{return Err("Windows attributes require V3");}
        let mut c=self.cat.clone();let e=c.entries.iter_mut().find(|e|e.id==id).ok_or("Entry missing")?;
        e.win_attrs=flags;self.commit(d,c)
    }
    pub fn write(&mut self,d:&mut impl Device,id:u32,data:&[u8],now:u64)->R<()>{let mut c=self.cat.clone();let e=c.entries.iter_mut().find(|e|e.id==id).ok_or("File missing")?;if e.dir||e.owner!=1||e.win_attrs&1!=0{return Err("Protected or not a file");}self.payload(d,e,data)?;e.modified=now;self.commit(d,c)}
    // Replace a range/length by staging a fresh extent, preserving unaffected bytes.
    // The old generation remains intact until a verified new catalogue commits.
    pub fn rewrite_range<D:Device>(&mut self,d:&mut D,id:u32,length:usize,offset:usize,data:&[u8],now:u64)->R<()>{
        let old=*self.entry(id).ok_or("File missing")?;
        if old.dir||old.owner!=1||old.win_attrs&1!=0||offset.checked_add(data.len()).is_none_or(|v|v>length){return Err("Invalid rewrite range");}
        if length>self.max_file(){return Err("File exceeds volume limit");}
        self.verify_file(d,id)?;
        let mut c=self.cat.clone();let e=c.entries.iter_mut().find(|e|e.id==id).ok_or("File missing")?;
        self.stage(d,e,length,None,|disk,pos,out|{
            let pos=pos as usize;let end=pos+out.len();out.fill(0);
            let preserved=end.min(old.len as usize).saturating_sub(pos);
            if preserved!=0{read_range(disk,&old,pos as u64,&mut out[..preserved])?;}
            let lo=pos.max(offset);let hi=end.min(offset+data.len());
            if lo<hi{out[lo-pos..hi-pos].copy_from_slice(&data[lo-offset..hi-offset]);}
            Ok(())
        })?;
        e.modified=now;self.commit(d,c)
    }
    pub fn copy(&mut self,d:&mut impl Device,id:u32,parent:u32,name:&str,now:u64)->R<u32>{let source=*self.entry(id).ok_or("File missing")?;if source.dir{return Err("Directory copy unsupported");}self.create_from(d,parent,name,source.len as usize,now,Some(source.sum),|disk,pos,b|read_range(disk,&source,pos,b))}
    pub fn relocate(&mut self,d:&mut impl Device,id:u32,parent:u32,name:&str,now:u64)->R<()>{if !self.cat.writable_parent(parent)||!name_ok(name)||self.child(parent,name).is_some_and(|v|v!=id){return Err("Protected parent or duplicate name");}let mut c=self.cat.clone();let e=c.entries.iter_mut().find(|e|e.id==id).ok_or("Entry missing")?;if e.owner!=1{return Err("Protected entry");}let mut n=[0;64];n[..name.len()].copy_from_slice(name.as_bytes());e.parent=parent;e.name=n;e.n=name.len()as u8;e.modified=now;self.commit(d,c)}
    pub fn remove(&mut self,d:&mut impl Device,id:u32)->R<()>{if !self.entry(id).is_some_and(|e|e.owner==1&&e.win_attrs&1==0){return Err("Protected or missing entry");}if self.cat.entries.iter().any(|e|e.parent==id){return Err("Directory not empty");}let mut c=self.cat.clone();c.entries.retain(|e|e.id!=id);self.commit(d,c)}
    // All output appears in one catalogue commit. No existing entry is changed.
    // Failed staging leaves only unreferenced payload sectors.
    pub fn create_tree<D:Device>(&mut self,d:&mut D,parent:u32,name:&str,items:&[(&str,bool,&[u8])],now:u64)->R<u32>{
        if !self.cat.writable_parent(parent)||!name_ok(name)||self.child(parent,name).is_some(){return Err("Destination exists or protected");}
        let mut c=self.cat.clone();
        fn add(c:&mut Catalog,parent:u32,name:&str,dir:bool,now:u64,capacity:usize)->R<u32>{if !name_ok(name)||c.entries.len()>=capacity||c.child(parent,name).is_some(){return Err("Invalid, duplicate or full archive destination");}let id=c.next;c.next=c.next.checked_add(1).ok_or("ID exhausted")?;c.entries.push(Entry::new(id,parent,dir,1,name,now));Ok(id)}
        let root=add(&mut c,parent,name,true,now,self.catalogue_limit())?;
        let mut payloads=Vec::new();
        for &(path,dir,data) in items{
            if path.is_empty()||path.len()>192||path.split('/').count()>8||dir&&!data.is_empty(){return Err("Invalid archive member");}
            let mut parts=path.split('/').peekable();let mut p=root;
            while let Some(n)=parts.next(){if !name_ok(n){return Err("Unsafe archive path");}let last=parts.peek().is_none();let is_dir=!last||dir;
                if let Some(e)=c.child(p,n){if !is_dir||!e.dir{return Err("Archive member conflict");}p=e.id;}
                else{p=add(&mut c,p,n,is_dir,now,self.catalogue_limit())?;if !is_dir{if data.len()>self.max_file(){return Err("File exceeds volume limit");}payloads.push((p,data));}}
            }
        }
        // Validate and allocate against both retained catalogues and staged extents.
        c.validate(self.end,self.version)?;
        for (id,data) in payloads{let i=c.entries.iter().position(|e|e.id==id).ok_or("Missing archive entry")?;let mut e=c.entries[i];
            self.stage_reserved(d,&mut e,data.len(),None,&c.entries,|_,pos,out|{out.copy_from_slice(&data[pos as usize..pos as usize+out.len()]);Ok(())})?;c.entries[i]=e;}
        self.commit(d,c)?;Ok(root)
    }
    pub fn check(&self,d:&mut impl Device)->R<()>{self.disk_ok(d)?;self.cat.validate(self.end,self.version)?;for e in self.entries().iter().filter(|e|!e.dir){verify_data(d,e)?;}Ok(())}
}
pub struct MemoryDisk{data:Vec<u8>,pub writes:usize,pub fail_after:Option<usize>}
impl MemoryDisk{pub fn new()->Self{Self{data:vec![0;(END-FIRST)as usize*512],writes:0,fail_after:None}}pub fn corrupt(&mut self,lba:u32){self.data[(lba-FIRST)as usize*512]^=1;}}
impl Device for MemoryDisk{fn end(&self)->u32{FIRST+(self.data.len()/512)as u32}fn version(&self)->u32{if self.end()==END{1}else{3}}fn read(&mut self,lba:u32,b:&mut[u8;512])->bool{if !(FIRST..self.end()).contains(&lba){return false;}let i=(lba-FIRST)as usize*512;b.copy_from_slice(&self.data[i..i+512]);true}fn write(&mut self,lba:u32,b:&[u8;512])->bool{if !(FIRST..self.end()).contains(&lba)||self.fail_after.is_some_and(|n|self.writes>=n){return false;}self.writes+=1;let i=(lba-FIRST)as usize*512;self.data[i..i+512].copy_from_slice(b);true}fn flush(&mut self)->bool{true}}
pub fn self_test()->bool{
    let test=||->R<()>{
        let mut d=MemoryDisk::new();let mut f=Fs::format(&mut d,"tester",1)?;
        let p=f.mkdir(&mut d,DOCUMENTS,"Work",2)?;if f.mkdir(&mut d,DOCUMENTS,"work",2).is_ok()||f.create(&mut d,p,"bad/name",b"",2).is_ok()||f.create(&mut d,p,"large",&vec![0;MAX_FILE+1],2).is_ok(){return Err("Invalid create");}let data=vec![0x5a;8193];let id=f.create(&mut d,p,"sample.bin",&data,3)?;
        let empty=f.create(&mut d,p,"empty.txt",&[],3)?;if !f.read(&mut d,empty)?.is_empty(){return Err("Empty file");}f.remove(&mut d,empty)?;let q=f.copy(&mut d,id,DOCUMENTS,"copy.bin",4)?;f.relocate(&mut d,q,p,"renamed.bin",5)?;
        if f.resolve(ROOT,"/Users/tester/Documents/Work/renamed.bin")!=Some(q)||f.read(&mut d,id)?!=data||f.remove(&mut d,p).is_ok()||f.relocate(&mut d,p,p,"loop",6).is_ok()||f.mkdir(&mut d,ROOT,"bad",6).is_ok(){return Err("Operations");}
        f.remove(&mut d,q)?;f.write(&mut d,id,b"current",7)?;let gen=f.generation();let active=f.base;let mut backup=MemoryDisk{data:d.data.clone(),writes:0,fail_after:None};backup.corrupt(active);let older=Fs::mount(&mut backup)?.ok_or("Missing previous generation")?;if older.generation()!=gen-1||!older.recovered||older.read(&mut backup,id)?!=data{return Err("Corruption fallback");}drop(older);drop(backup);drop(f);
        let mut f=Fs::mount(&mut d)?.ok_or("Missing mount")?;if f.generation()!=gen||f.read(&mut d,id)?!=b"current"{return Err("Mount");}
        d.fail_after=Some(d.writes+2);if f.write(&mut d,id,b"torn",8).is_ok()||!f.readonly{return Err("Torn write");}d.fail_after=None;drop(f);
        let f=Fs::mount(&mut d)?.ok_or("Missing recovery")?;if f.read(&mut d,id)?!=b"current"{return Err("Rollback");}drop(f);
        d.corrupt(active);let other=if active==FIRST{FIRST+BANK}else{FIRST};if let Ok(Some(older))=Fs::mount(&mut d){if older.generation()>=gen||!older.recovered{return Err("Fallback generation");}}d.corrupt(other);if Fs::mount(&mut d).is_ok(){return Err("Both generations corrupt should fail closed");}
        let mut d=MemoryDisk::new();let mut f=Fs::format(&mut d,"tester",1)?;
        let id=f.create(&mut d,DOCUMENTS,"range.bin",b"abcdefgh",2)?;
        f.rewrite_range(&mut d,id,16,6,b"XY",3)?;
        let expected=b"abcdefXY\0\0\0\0\0\0\0\0";
        if f.read(&mut d,id)?!=expected{return Err("Range rewrite");}
        let gen=f.generation();
        d.fail_after=Some(d.writes+1);
        if f.rewrite_range(&mut d,id,4096,100,b"torn",4).is_ok(){return Err("Range rewrite must fail");}
        d.fail_after=None;drop(f);
        let mut f=Fs::mount(&mut d)?.ok_or("Range remount")?;
        if f.generation()!=gen||f.read(&mut d,id)?!=expected{return Err("Range rollback");}
        f.rewrite_range(&mut d,id,7,0,&[],5)?;
        if f.read(&mut d,id)?!=b"abcdefX"{return Err("Range truncation");}
        let mut d=MemoryDisk{data:vec![0;2*1024*1024],writes:0,fail_after:None};
        let mut f=Fs::format(&mut d,"tester",1)?;
        if f.version()!=3||f.catalogue_limit()!=1024{return Err("V3 geometry");}
        let folder=f.mkdir(&mut d,DOCUMENTS,"many",2)?;
        for i in 0..80{let name=alloc::format!("file{:03}.txt",i);f.create(&mut d,folder,&name,&[i as u8],3)?;}
        let gen=f.generation();let id=f.child(folder,"file079.txt").ok_or("V3 child")?;
        drop(f);let mut f=Fs::mount(&mut d)?.ok_or("V3 mount")?;
        if f.entries().len()!=95||f.generation()!=gen||f.read(&mut d,id)?.as_slice()!=[79]{return Err("V3 persistence");}
        f.check(&mut d)?;
        d.fail_after=Some(d.writes+2);
        if f.write(&mut d,id,b"torn",4).is_ok(){return Err("V3 torn commit");}
        d.fail_after=None;drop(f);
        let f=Fs::mount(&mut d)?.ok_or("V3 recovery")?;
        if f.generation()!=gen||f.read(&mut d,id)?.as_slice()!=[79]{return Err("V3 rollback");}
        let mut f=f;
        f.set_windows_attrs(&mut d,id,0x21)?;
        if f.entry(id).map(|e|e.windows_attrs())!=Some(0x21)||f.write(&mut d,id,b"no",5).is_ok()||f.remove(&mut d,id).is_ok(){return Err("V3 Windows read-only");}
        drop(f);let mut f=Fs::mount(&mut d)?.ok_or("V3 attribute remount")?;
        if f.entry(id).map(|e|e.windows_attrs())!=Some(0x21)||f.read(&mut d,id)?.as_slice()!=[79]{return Err("V3 attribute persistence");}
        f.set_windows_attrs(&mut d,id,128)?;
        if f.entry(id).map(|e|e.windows_attrs())!=Some(128)||f.set_windows_attrs(&mut d,id,0x400).is_ok(){return Err("V3 attribute reset/validation");}
        #[cfg(not(hi5fs_host))]crate::serial::line("H5K: EXE30G_ATTRIBUTES_FIXTURE_OK");
        f.set_windows_attrs(&mut d,id,0x01808000)?;
        if f.entry(id).map(|e|e.windows_attrs())!=Some(128){return Err("Unix writable mode");}
        drop(f);let mut f=Fs::mount(&mut d)?.ok_or("Unix metadata remount")?;
        if f.entry(id).map(|e|e.win_attrs)!=Some(0x01808000)||f.read(&mut d,id)?.as_slice()!=[79]{return Err("Unix mode persistence");}
        f.set_windows_attrs(&mut d,id,0x01008000)?;
        if f.entry(id).map(|e|e.windows_attrs())!=Some(1)||f.remove(&mut d,id).is_ok(){return Err("Unix readonly mapping");}
        if f.set_windows_attrs(&mut d,id,0xa1ff8000).is_ok()||f.set_windows_attrs(&mut d,id,0x09808000).is_ok(){return Err("Unsafe Unix mode accepted");}
        f.set_windows_attrs(&mut d,id,128)?;
        #[cfg(not(hi5fs_host))]crate::serial::line("H5K: EXE30H_ARCHIVE_ATTRIBUTES_FIXTURE_OK");
        #[cfg(not(hi5fs_host))]crate::serial::line("H5K: EXE25_V3_CATALOGUE_FIXTURE_OK");
        Ok(())
    };test().is_ok()
}

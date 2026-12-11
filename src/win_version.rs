//! Bounded VERSION resource lookup in genuine PE64 file bytes.
//! No synthetic version values, host filesystem access or MUI merging.
use crate::pe64_pages::Plan;
fn u16at(b:&[u8],p:usize)->Option<u16>{Some(u16::from_le_bytes(b.get(p..p.checked_add(2)?)?.try_into().ok()?))}
fn u32at(b:&[u8],p:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(p..p.checked_add(4)?)?.try_into().ok()?))}
fn raw_at<'a>(b:&'a[u8],p:&Plan,rva:u32,n:u32)->Option<&'a[u8]>{
    let end=rva.checked_add(n)?;
    if end<=p.headers{return b.get(rva as usize..end as usize);}
    let s=p.sections.iter().find(|s|rva>=s.rva&&end<=s.rva.checked_add(s.raw).unwrap_or(0))?;
    let o=s.file.checked_add(rva-s.rva)? as usize;
    b.get(o..o.checked_add(n as usize)?)
}
fn entry(b:&[u8],off:usize,want:Option<u32>,dir:bool)->Option<usize>{
    let names=u16at(b,off.checked_add(12)?)? as usize;
    let ids=u16at(b,off.checked_add(14)?)? as usize;
    let count=names.checked_add(ids)?;
    if count>4096{return None;}
    let start=off.checked_add(16)?;
    b.get(start..start.checked_add(count.checked_mul(8)?)?)?;
    let mut first=None;
    for i in 0..count{
        let p=start+i*8;let key=u32at(b,p)?;let v=u32at(b,p+4)?;
        if (v>>31!=0)!=dir{continue;}
        let next=(v&0x7fffffff)as usize;
        if next>=b.len(){return None;}
        if key&0x80000000==0{
            if want==Some(key){return Some(next);}
            if first.is_none(){first=Some(next);}
        }
    }
    if want.is_none(){first}else{None}
}
pub fn resource(b:&[u8])->Option<&[u8]>{
    let read=|o:u64,out:&mut[u8]|->Result<(),&'static str>{
        let p=usize::try_from(o).map_err(|_|"version offset")?;
        out.copy_from_slice(b.get(p..p.checked_add(out.len()).ok_or("version range")?).ok_or("version read")?);Ok(())
    };
    let p=Plan::open(b.len()as u64,read).ok()?;
    let (rva,n)=p.dirs[2];if rva==0||n<16||n>16*1024*1024{return None;}
    let tree=raw_at(b,&p,rva,n)?;
    let kind=entry(tree,0,Some(16),true)?;
    let name=entry(tree,kind,Some(1),true).or_else(||entry(tree,kind,None,true))?;
    let lang=entry(tree,name,Some(0x409),false).or_else(||entry(tree,name,Some(0),false)).or_else(||entry(tree,name,None,false))?;
    let data=u32at(tree,lang)?;let size=u32at(tree,lang+4)?;
    if size<6||size>65536{return None;}
    let raw=raw_at(b,&p,data,size)?;
    let root=node(raw,0,raw.len())?;
    if !key_matches(raw,&root,b"VS_VERSION_INFO")||root.value_bytes<52||u32at(raw,root.value)!=Some(0xfeef04bd){return None;}
    Some(raw)
}
struct Node{end:usize,key:usize,key_len:usize,value:usize,value_len:usize,value_bytes:usize,children:usize}
fn align4(v:usize)->Option<usize>{Some(v.checked_add(3)?&!3)}
fn node(b:&[u8],p:usize,limit:usize)->Option<Node>{
    let len=u16at(b,p)? as usize;let value_len=u16at(b,p+2)? as usize;let kind=u16at(b,p+4)?;
    let end=p.checked_add(len)?;
    if len<8||end>limit||end>b.len()||kind>1{return None;}
    let key=p+6;let mut k=key;
    loop{if k.checked_add(2)?>end{return None;}if u16at(b,k)?==0{break;}k+=2;}
    let value=align4(k+2)?;
    let value_bytes=value_len.checked_mul(if kind==1{2}else{1})?;
    let v_end=value.checked_add(value_bytes)?;
    if value_bytes!=0&&v_end>end{return None;}
    Some(Node{end,key,key_len:(k-key)/2,value,value_len,value_bytes,children:align4(v_end)?})
}
fn key_matches(b:&[u8],n:&Node,key:&[u8])->bool{
    n.key_len==key.len()&&key.iter().enumerate().all(|(i,c)|u16at(b,n.key+i*2).is_some_and(|v|v<=127&&(v as u8).eq_ignore_ascii_case(c)))
}
/// Return an offset and Windows length (UTF-16 code units for string values,
/// bytes for binary values). Caller must validate the entire guest block.
pub fn query(b:&[u8],path:&[u8])->Option<(usize,usize)>{
    if path.first()!=Some(&b'\\')||path.len()>255{return None;}
    let mut n=node(b,0,b.len())?;
    if !key_matches(b,&n,b"VS_VERSION_INFO"){return None;}
    if path.len()>1{
        for key in path[1..].split(|c|*c==b'\\'){
            if key.is_empty(){return None;}
            let mut child=n.children;let mut found=None;
            for _ in 0..1024{
                if child>=n.end{break;}
                let c=node(b,child,n.end)?;
                if key_matches(b,&c,key){found=Some(c);break;}
                child=align4(c.end)?;
            }
            n=found?;
        }
    }
    if n.value_bytes==0||n.value.checked_add(n.value_bytes)?>n.end{return None;}
    Some((n.value,n.value_len))
}
pub fn self_test(b:&[u8])->bool{
    let Some(raw)=resource(b)else{return false;};
    let Some((o,n))=query(raw,b"\\")else{return false;};
    n>=52&&u32at(raw,o)==Some(0xfeef04bd)&&query(raw,b"\\missing").is_none()&&query(&raw[..6],b"\\").is_none()&&resource(&b[..64.min(b.len())]).is_none()
}

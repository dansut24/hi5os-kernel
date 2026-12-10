//! Read-only MSI action inventory plus explicitly authored, fail-closed declarative executor.
use alloc::{string::String,vec::Vec};
use crate::{msi_file::{Inventory,Table},wincompat::{Registry,Value}};
type R<T>=Result<T,&'static str>;
fn get<'a>(t:&'a[Table],n:&str)->R<&'a[u8]>{t.iter().find(|v|v.name==n).map(|v|v.bytes.as_slice()).ok_or("MSI table missing")}
fn u16at(b:&[u8],i:usize)->u16{u16::from_le_bytes(b[i..i+2].try_into().unwrap())}
struct Strings<'a>{v:Vec<Option<&'a str>>}
impl<'a> Strings<'a>{
    fn new(t:&'a[Table])->R<Self>{let pool=get(t,"_StringPool")?;let data=get(t,"_StringData")?;if pool.len()<4||pool.len()%4!=0||pool.len()>16384||u16at(pool,2)&0x8000!=0{return Err("MSI string pool unsupported");}
        let mut v=alloc::vec![None];let mut at=0;for row in pool[4..].chunks_exact(4){let n=u16at(row,0)as usize;let refs=u16at(row,2);if n==0{if refs!=0{return Err("MSI long string unsupported");}v.push(None);continue;}let b=data.get(at..at+n).ok_or("MSI strings truncated")?;at+=n;v.push(Some(core::str::from_utf8(b).map_err(|_|"MSI string encoding unsupported")?));}if at!=data.len(){return Err("MSI string data length mismatch");}Ok(Self{v})}
    fn s(&self,n:u32)->R<&'a str>{if n==0{return Ok("");}self.v.get(n as usize).and_then(|v|*v).ok_or("MSI string reference invalid")}
}
fn rows(b:&[u8],width:usize)->R<usize>{if b.len()%width!=0||b.len()/width>512{return Err("MSI row geometry/limit");}Ok(b.len()/width)}
fn cell(b:&[u8],n:usize,row:usize,width:&[usize],col:usize)->u32{let off=width[..col].iter().sum::<usize>()*n+row*width[col];if width[col]==2{u16at(b,off)as u32}else{u32::from_le_bytes(b[off..off+4].try_into().unwrap())}}
fn schema(t:&[Table],s:&Strings<'_>,table:&str,names:&[&str],width:&[usize],strings:&[bool])->R<()>{
    let b=get(t,"_Columns")?;let n=rows(b,8)?;let mut seen=0u32;
    for i in 0..n{if s.s(cell(b,n,i,&[2;4],0))?!=table{continue;}let j=cell(b,n,i,&[2;4],1).checked_sub(0x8001).ok_or("Invalid column index")?as usize;
        if j>=names.len()||s.s(cell(b,n,i,&[2;4],2))?!=names[j]||seen&(1<<j)!=0{return Err("MSI schema mismatch");}
        let ty=cell(b,n,i,&[2;4],3).checked_sub(0x8000).ok_or("Invalid column type")?;
        if strings[j] {if ty&0x0800==0{return Err("Expected MSI string column");}}else if ty&0x0800!=0||ty&255!=width[j]as u32{return Err("MSI integer column mismatch");}
        seen|=1<<j;
    }if seen!=(1<<names.len())-1{return Err("MSI schema incomplete");}Ok(())
}
fn id(s:&str)->bool{!s.is_empty()&&s.len()<=72&&s.bytes().all(|c|c.is_ascii_alphanumeric()||b"._-".contains(&c))}
#[derive(Debug)]pub struct Action{pub name:String,pub ty:u16,pub source:String,pub target:String,pub extended:u32}
#[derive(Debug)]pub struct Step{pub action:String,pub condition:String,pub sequence:i32}
#[derive(Debug)]pub struct Plan{pub properties:Vec<(String,String)>,pub actions:Vec<Action>,pub steps:Vec<Step>,pub binary:Vec<String>}
impl Plan{
    pub fn property(&self,k:&str)->Option<&str>{self.properties.iter().find(|v|v.0==k).map(|v|v.1.as_str())}
    pub fn action(&self,k:&str)->Option<&Action>{self.actions.iter().find(|a|a.name==k)}
}
pub fn inventory(i:&Inventory)->R<Plan>{
    let t=&i.tables;let s=Strings::new(t)?;
    schema(t,&s,"Property",&["Property","Value"],&[2,2],&[true,true])?;
    schema(t,&s,"CustomAction",&["Action","Type","Source","Target","ExtendedType"],&[2,2,2,2,4],&[true,false,true,true,false])?;
    schema(t,&s,"InstallExecuteSequence",&["Action","Condition","Sequence"],&[2;3],&[true,true,false])?;
    let b=get(t,"Property")?;let n=rows(b,4)?;let mut properties:Vec<(String,String)>=Vec::new();
    for r in 0..n{let k=s.s(cell(b,n,r,&[2;2],0))?;let v=s.s(cell(b,n,r,&[2;2],1))?;if !id(k)||properties.iter().any(|(a,_)|a==k)||v.len()>4096{return Err("Invalid MSI property");}properties.push((String::from(k),String::from(v)));}
    let b=get(t,"CustomAction")?;let w=[2,2,2,2,4];let n=rows(b,12)?;let mut actions:Vec<Action>=Vec::new();
    for r in 0..n{let name=s.s(cell(b,n,r,&w,0))?;let ty=cell(b,n,r,&w,1).checked_sub(0x8000).ok_or("Custom action type missing")?as u16;let source=s.s(cell(b,n,r,&w,2))?;let target=s.s(cell(b,n,r,&w,3))?;let ex=cell(b,n,r,&w,4);let extended=if ex==0{0}else{ex^0x80000000};
        if !id(name)||actions.iter().any(|a|a.name==name)||source.len()>72||target.len()>4096{return Err("Invalid MSI custom action");}
        actions.push(Action{name:String::from(name),ty,source:String::from(source),target:String::from(target),extended});}
    let b=get(t,"InstallExecuteSequence")?;let n=rows(b,6)?;let mut steps:Vec<Step>=Vec::new();
    for r in 0..n{let action=s.s(cell(b,n,r,&[2;3],0))?;let condition=s.s(cell(b,n,r,&[2;3],1))?;let sequence=cell(b,n,r,&[2;3],2)as i32-0x8000;
        if !id(action)||steps.iter().any(|v|v.action==action)||condition.len()>4096{return Err("Invalid MSI sequence");}
        steps.push(Step{action:String::from(action),condition:String::from(condition),sequence});}
    steps.sort_by_key(|a|a.sequence);
    let mut binary:Vec<String>=Vec::new();
    if let Ok(b)=get(t,"Binary"){let n=rows(b,4)?;for r in 0..n{let k=s.s(cell(b,n,r,&[2;2],0))?;if !id(k)||binary.iter().any(|v|v==k){return Err("Invalid Binary table key");}
        let name=alloc::format!("Binary.{}",k);if !i.payloads.iter().any(|p|p.name==name){return Err("Binary payload missing");}binary.push(String::from(k));}}
    for a in &actions{if matches!(a.ty&63,1|2)&&!binary.contains(&a.source){return Err("Custom action binary not in Binary table");}}
    Ok(Plan{properties,actions,steps,binary})
}
fn expand(s:&str,props:&[(String,String)])->R<String>{let mut out=String::new();let mut rest=s;while let Some(at)=rest.find('['){out.push_str(&rest[..at]);let end=rest[at+1..].find(']').ok_or("Invalid formatted property")?+at+1;let key=&rest[at+1..end];if !id(key){return Err("Unsupported formatted expression");}let val=props.iter().find(|(k,_)|k==key).ok_or("Unknown formatted property")?;out.push_str(&val.1);rest=&rest[end+1..];if out.len()>4096{return Err("Formatted value too long");}}if rest.contains(']'){return Err("Invalid formatted value");}out.push_str(rest);if out.len()>4096{return Err("Formatted value too long");}Ok(out)}
// Only the explicit ActionRegistry1 profile; no executable, deferred, machine, conditional,
// standard installer lifecycle or unknown table/action support. Validate all before committing.
pub fn execute(i:&Inventory,p:&Plan)->R<Registry>{
    if p.property("HI5PROFILE")!=Some("ActionRegistry1")||!i.payloads.is_empty()||!p.binary.is_empty(){return Err("Not an approved declarative action profile");}
    for t in &i.tables{if !matches!(t.name.as_str(),"_Tables"|"_Columns"|"_StringPool"|"_StringData"|"Property"|"CustomAction"|"InstallExecuteSequence"|"Registry"){return Err("Unsupported declarative table");}}
    let s=Strings::new(&i.tables)?;let t=&i.tables;
    let tables=get(t,"_Tables")?;let n=rows(tables,2)?;let mut seen=0;
    for r in 0..n{let bit=match s.s(cell(tables,n,r,&[2],0))?{"Property"=>1,"CustomAction"=>2,"InstallExecuteSequence"=>4,"Registry"=>8,_=>return Err("Unsupported declarative schema")};if seen&bit!=0{return Err("Duplicate table");}seen|=bit;}if seen!=15{return Err("Missing profile table");}
    schema(t,&s,"Registry",&["Registry","Root","Key","Name","Value","Component_"],&[2;6],&[true,false,true,true,true,true])?;
    if p.steps.len()!=p.actions.len()+1||p.actions.iter().any(|a|a.ty!=51||a.extended!=0||!id(&a.source)){return Err("Only immediate property actions supported");}
    let mut props=p.properties.clone();let mut reg=Registry::new();let mut wrote=false;let mut prior=0;
    for step in &p.steps{if !step.condition.is_empty()||step.sequence<=prior||step.sequence<=0||wrote{return Err("Unsupported action sequence or condition");}prior=step.sequence;
        if step.action=="WriteRegistryValues"{let b=get(t,"Registry")?;let n=rows(b,12)?;if n==0||n>30{return Err("Registry row limit");}
            for r in 0..n{let w=[2;6];if cell(b,n,r,&w,1)!=0x8001||s.s(cell(b,n,r,&w,5))?!="Hi5Registry"{return Err("Private HKCU registry only");}
                let key=s.s(cell(b,n,r,&w,2))?;let name=s.s(cell(b,n,r,&w,3))?;let value=expand(s.s(cell(b,n,r,&w,4))?,&props)?;
                if !key.to_ascii_lowercase().starts_with("software\\")||key.contains(['[',']'])||name.contains(['[',']']){return Err("Invalid registry target");}let key=alloc::format!("HKCU/{}",key);
                if key.replace('\\',"/").eq_ignore_ascii_case("HKCU/Software/Hi5CompatInstall")||reg.get(&key,name)?.is_some(){return Err("Duplicate/reserved registry target");}
                let v=if let Some(v)=value.strip_prefix('#'){Value::Dword(v.parse().map_err(|_|"Invalid DWORD")?)}else{Value::String(value)};reg.set(&key,name,v)?;
            }wrote=true;
        }else{let a=p.action(&step.action).ok_or("Unknown action")?;if matches!(a.source.as_str(),"HI5PROFILE"|"ProductName"|"ProductCode"){return Err("Protected property");}let value=expand(&a.target,&props)?;if let Some(v)=props.iter_mut().find(|v|v.0==a.source){v.1=value;}else{if props.len()>=128{return Err("Property limit");}props.push((a.source.clone(),value));}}
    }if !wrote{return Err("Missing registry action");}
    reg.set("HKCU/Software/Hi5CompatInstall","ProductName",Value::String(String::from(p.property("ProductName").ok_or("Product name missing")?)))?;
    reg.set("HKCU/Software/Hi5CompatInstall","ProductCode",Value::String(String::from(p.property("ProductCode").ok_or("Product code missing")?)))?;Ok(reg)
}

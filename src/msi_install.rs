//! Restricted declarative MSI registry profile. No custom actions, executable
//! payloads, conditions, component selection, file installation or system writes.
use alloc::{string::String,vec::Vec};
use crate::{msi_file::{self,Table},wincompat::{Registry,Value}};
type R<T>=Result<T,&'static str>;
fn u16at(b:&[u8],i:usize)->u16{u16::from_le_bytes(b[i..i+2].try_into().unwrap())}
fn get<'a>(tables:&'a[Table],name:&str)->R<&'a[u8]>{tables.iter().find(|t|t.name==name).map(|t|t.bytes.as_slice()).ok_or("MSI required table missing")}
struct Strings<'a>{items:Vec<Option<&'a str>>}
impl<'a> Strings<'a>{
    fn new(pool:&[u8],data:&'a[u8])->R<Self>{
        if pool.len()<4||pool.len()%4!=0||pool.len()>16384||u16at(pool,2)&0x8000!=0{return Err("Unsupported MSI string pool");}
        let mut items=alloc::vec![None];let mut pos=0usize;
        for e in pool[4..].chunks_exact(4){
            let n=u16at(e,0)as usize;let refs=u16at(e,2);
            if n==0{if refs!=0{return Err("Long MSI strings unsupported");}items.push(None);continue;}
            let bytes=data.get(pos..pos+n).ok_or("MSI string pool truncated")?;pos+=n;
            if !bytes.iter().all(|&b|(32..127).contains(&b)){return Err("Only ASCII MSI strings supported");}
            items.push(Some(core::str::from_utf8(bytes).map_err(|_|"MSI string encoding")?));
        }if pos!=data.len(){return Err("MSI string data length mismatch");}Ok(Self{items})
    }
    fn s(&self,id:u16)->R<&'a str>{self.items.get(id as usize).and_then(|s|*s).ok_or("Missing MSI string reference")}
}
fn rows(b:&[u8],cols:usize)->R<usize>{if b.len()%(2*cols)!=0||b.len()/(2*cols)>128{return Err("MSI table row limit or geometry");}Ok(b.len()/(2*cols))}
fn cell(b:&[u8],n:usize,row:usize,col:usize)->u16{u16at(b,2*(col*n+row))}
fn schema(tables:&[Table],strs:&Strings<'_>)->R<()>{
    let t=get(tables,"_Tables")?;let n=rows(t,1)?;
    if n!=2{return Err("Only Property and Registry tables supported");}
    let mut seen=0u8;
    for i in 0..n{let bit=match strs.s(cell(t,n,i,0))?{"Property"=>1,"Registry"=>2,_=>return Err("Unsupported MSI action/table")};if seen&bit!=0{return Err("Duplicate MSI table");}seen|=bit;}
    if seen!=3{return Err("Missing MSI profile tables");}
    let c=get(tables,"_Columns")?;let n=rows(c,4)?;if n!=8{return Err("MSI profile column count mismatch");}
    let mut mask=0u16;
    for i in 0..n{
        let table=strs.s(cell(c,n,i,0))?;let index=cell(c,n,i,1).checked_sub(0x8001).ok_or("Invalid column number")?as usize;
        let name=strs.s(cell(c,n,i,2))?;let ty=cell(c,n,i,3).checked_sub(0x8000).ok_or("Invalid column type")?;
        let (base,names)=match table{"Property"=>(0,&["Property","Value"][..]),"Registry"=>(2,&["Registry","Root","Key","Name","Value","Component_"][..]),_=>return Err("Unsupported MSI schema")};
        if names.get(index)!=Some(&name){return Err("Unexpected MSI column");}
        let integer=table=="Registry"&&index==1;
        if if integer{ty&0x0800!=0||ty&255!=2}else{ty&0x0800==0}{return Err("Unexpected MSI column type");}
        let bit=1u16<<(base+index);if mask&bit!=0{return Err("Duplicate MSI column");}mask|=bit;
    }if mask!=255{return Err("Incomplete MSI schema");}Ok(())
}
pub struct Plan{pub product:String,pub registry:Registry,pub values:usize}
pub fn plan(s:&mut impl msi_file::Source)->R<Plan>{
    let tables=msi_file::tables(s)?;
    for t in &tables{if !matches!(t.name.as_str(),"_StringPool"|"_StringData"|"_Tables"|"_Columns"|"Property"|"Registry"){return Err("Unsupported MSI table or action");}}
    let strs=Strings::new(get(&tables,"_StringPool")?,get(&tables,"_StringData")?)?;
    schema(&tables,&strs)?;
    let p=get(&tables,"Property")?;let n=rows(p,2)?;let mut properties=Vec::new();
    for i in 0..n{
        let k=strs.s(cell(p,n,i,0))?;let v=strs.s(cell(p,n,i,1))?;
        if properties.iter().any(|(a,_)|*a==k)||!matches!(k,"HI5PROFILE"|"ProductName"|"ProductCode"|"ProductVersion"|"Manufacturer"|"ProductLanguage"){return Err("Unsupported or duplicate MSI property");}
        properties.push((k,v));
    }
    let property=|name:&str|properties.iter().find(|(k,_)|*k==name).map(|(_,v)|*v).ok_or("MSI profile property missing");
    if property("HI5PROFILE")?!="RegistryOnly1"{return Err("MSI not explicitly authored for restricted registry profile");}
    let product=property("ProductName")?;if product.len()>64||product.is_empty(){return Err("Invalid product name");}
    let code=property("ProductCode")?;if code.len()!=38||!code.starts_with('{')||!code.ends_with('}')||!code[1..37].bytes().enumerate().all(|(i,b)|if [8,13,18,23].contains(&i){b==b'-'}else{b.is_ascii_hexdigit()}){return Err("Invalid ProductCode");}
    let r=get(&tables,"Registry")?;let n=rows(r,6)?;if n==0||n>30{return Err("MSI registry row limit");}
    let mut registry=Registry::new();let mut ids=Vec::new();
    for i in 0..n{
        let id=strs.s(cell(r,n,i,0))?;if ids.contains(&id){return Err("Duplicate MSI registry row");}ids.push(id);
        if cell(r,n,i,1)!=0x8001||strs.s(cell(r,n,i,5))?!="Hi5Registry"{return Err("Only private HKCU registry component supported");}
        let key=strs.s(cell(r,n,i,2))?;let name=strs.s(cell(r,n,i,3))?;let value=strs.s(cell(r,n,i,4))?;
        if !key.to_ascii_lowercase().starts_with("software\\")||key.contains(['[',']'])||value.contains(['[',']'])||name.contains(['[',']'])||matches!(name,"+"|"-"|"*"){return Err("Formatted or unsupported registry row");}
        let key=alloc::format!("HKCU/{}",key);
        if key.replace('\\',"/").eq_ignore_ascii_case("HKCU/Software/Hi5CompatInstall"){return Err("Reserved metadata key");}
        if registry.get(&key,name)?.is_some(){return Err("Duplicate registry target");}
        let value=if let Some(v)=value.strip_prefix('#'){Value::Dword(v.parse::<u32>().map_err(|_|"Unsupported registry integer")?)}else{Value::String(String::from(value))};
        registry.set(&key,name,value)?;
    }
    registry.set("HKCU/Software/Hi5CompatInstall","ProductName",Value::String(String::from(product)))?;
    registry.set("HKCU/Software/Hi5CompatInstall","ProductCode",Value::String(String::from(code)))?;
    Ok(Plan{product:String::from(product),registry,values:n})
}

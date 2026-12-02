//! Bounded native presentation and text-PDF foundation. No external engines.
use alloc::{string::String,vec::Vec};
use core::fmt::Write;
const MAX:usize=12;
pub const TITLE:usize=40;
pub const BODY:usize=220;
#[derive(Clone,PartialEq,Eq)]pub struct Page{pub title:String,pub body:String,pub theme:u8}
impl Page{fn new()->Self{Self{title:String::new(),body:String::new(),theme:0}}}
pub struct Pages{pub pages:Vec<Page>,pub current:usize,pub dirty:bool}
impl Pages{
    pub fn new()->Self{Self{pages:alloc::vec![Page::new()],current:0,dirty:false}}
    pub fn add(&mut self)->bool{if self.pages.len()>=MAX{return false;}self.pages.insert(self.current+1,Page::new());self.current+=1;self.dirty=true;true}
    pub fn remove(&mut self)->bool{if self.pages.len()==1{return false;}self.pages.remove(self.current);self.current=self.current.min(self.pages.len()-1);self.dirty=true;true}
    pub fn step(&mut self,forward:bool){self.current=if forward{(self.current+1).min(self.pages.len()-1)}else{self.current.saturating_sub(1)};}
    pub fn theme(&mut self){let p=&mut self.pages[self.current];p.theme=(p.theme+1)%3;self.dirty=true;}
    pub fn edit(&mut self,title:bool,b:Option<u8>){let p=&mut self.pages[self.current];let s=if title{&mut p.title}else{&mut p.body};match b{None=>{if s.pop().is_some(){self.dirty=true;}},Some(v) if ((32..127).contains(&v)||v==10&&!title)&&s.len()<if title{TITLE}else{BODY}=>{s.push(v as char);self.dirty=true;},_=>{}}}
    pub fn encode(&self)->Vec<u8>{let mut b=b"H5SLD001".to_vec();b.push(self.pages.len()as u8);for p in &self.pages{b.extend_from_slice(&[p.theme,p.title.len()as u8,p.body.len()as u8]);b.extend_from_slice(p.title.as_bytes());b.extend_from_slice(p.body.as_bytes());}let crc=crate::office::crc(&b);b.extend_from_slice(&crc.to_le_bytes());b}
    pub fn decode(b:&[u8])->Option<Self>{if b.len()<13||b.len()>13+MAX*(3+TITLE+BODY)||b.get(..8)?!=b"H5SLD001"||crate::office::crc(&b[..b.len()-4])!=u32::from_le_bytes(b[b.len()-4..].try_into().ok()?){return None;}let n=b[8]as usize;if !(1..=MAX).contains(&n){return None;}let mut p=9;let mut pages=Vec::new();for _ in 0..n{let theme=*b.get(p)?;let a=*b.get(p+1)? as usize;let z=*b.get(p+2)? as usize;p+=3;if theme>2||a>TITLE||z>BODY||p+a+z>b.len()-4{return None;}let t=&b[p..p+a];let v=&b[p+a..p+a+z];if t.iter().any(|b|!(32..127).contains(b))||v.iter().any(|b|*b!=10&&!(32..127).contains(b)){return None;}pages.push(Page{title:core::str::from_utf8(t).ok()?.into(),body:core::str::from_utf8(v).ok()?.into(),theme});p+=a+z;}if p!=b.len()-4{return None;}Some(Self{pages,current:0,dirty:false})}
    /// Genuine PDF 1.4, standard Helvetica, explicit page tree and xref.
    /// Canonical own-file reopen uses embedded bounded native data; external edits
    /// are rejected by exact regeneration instead of being silently discarded.
    pub fn pdf(&self)->Option<Vec<u8>>{
        let mut s=String::from("%PDF-1.4\n%Hi5Pages:");for v in self.encode(){write!(s,"{:02x}",v).ok()?;}s.push('\n');
        let mut offsets=Vec::new();let mut kids=String::new();for i in 0..self.pages.len(){write!(kids,"{} 0 R ",4+i*2).ok()?;}
        let mut objects=alloc::vec![String::from("<< /Type /Catalog /Pages 2 0 R >>"),alloc::format!("<< /Type /Pages /Count {} /Kids [{}] >>",self.pages.len(),kids),String::from("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")];
        for(i,p)in self.pages.iter().enumerate(){
            let mut stream=String::from("BT /F1 22 Tf 48 530 Td (");pdf_escape(&mut stream,&p.title);stream.push_str(") Tj ET\nBT /F1 14 Tf 48 482 Td 21 TL\n");
            for line in wrap(&p.body,54){stream.push('(');pdf_escape(&mut stream,&line);stream.push_str(") Tj T*\n");}stream.push_str("ET\n");
            objects.push(alloc::format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 792 612] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",5+i*2));
            objects.push(alloc::format!("<< /Length {} >>\nstream\n{}endstream",stream.len(),stream));
        }
        for(i,o)in objects.iter().enumerate(){offsets.push(s.len());write!(s,"{} 0 obj\n{}\nendobj\n",i+1,o).ok()?;}
        let xref=s.len();write!(s,"xref\n0 {}\n0000000000 65535 f \n",offsets.len()+1).ok()?;for off in offsets{write!(s,"{:010} 00000 n \n",off).ok()?;}write!(s,"trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",objects.len()+1,xref).ok()?;
        Some(s.into_bytes())
    }
    pub fn from_pdf(b:&[u8])->Option<Self>{if b.len()>65536{return None;}let s=core::str::from_utf8(b).ok()?.strip_prefix("%PDF-1.4\n%Hi5Pages:")?;let hex=s.split_once('\n')?.0;if hex.len()%2!=0||hex.len()>2*(13+MAX*(3+TITLE+BODY)){return None;}let mut v=Vec::new();for pair in hex.as_bytes().chunks_exact(2){v.push(u8::from_str_radix(core::str::from_utf8(pair).ok()?,16).ok()?);}let p=Self::decode(&v)?;if p.pdf().as_deref()!=Some(b){return None;}Some(p)}
}
pub fn wrap(s:&str,width:usize)->Vec<String>{let width=width.max(1);let mut out=Vec::new();for line in s.split('\n'){if line.is_empty(){out.push(String::new());}else{for part in line.as_bytes().chunks(width){out.push(core::str::from_utf8(part).unwrap_or("").into());}}}out}
fn pdf_escape(s:&mut String,v:&str){for c in v.chars(){if matches!(c,'('|')'|'\\'){s.push('\\');}s.push(c);}}
pub fn self_test()->bool{let mut p=Pages::new();for b in b"Hi5 (test)"{p.edit(true,Some(*b));}for b in b"Text & <data>\\\nLine 2"{p.edit(false,Some(*b));}p.theme();p.add();p.edit(true,Some(b'B'));let b=p.encode();if Pages::decode(&b).map(|v|v.encode())!=Some(b.clone()){return false;}let Some(pdf)=p.pdf()else{return false;};if Pages::from_pdf(&pdf).map(|v|v.encode())!=Some(b){return false;}let mut corrupt=pdf;let n=corrupt.len()-1;corrupt[n]^=1;if Pages::from_pdf(&corrupt).is_some(){return false;}crate::serial::line("H5K: OFFICE_SLIDES_PDF_MODEL_OK");true}

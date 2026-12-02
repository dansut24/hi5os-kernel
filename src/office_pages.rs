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
    pub fn duplicate(&mut self)->bool{if self.pages.len()>=MAX{return false;}let p=self.pages[self.current].clone();self.pages.insert(self.current+1,p);self.current+=1;self.dirty=true;true}
    pub fn move_page(&mut self,later:bool)->bool{let target=if later{(self.current+1).min(self.pages.len()-1)}else{self.current.saturating_sub(1)};if target==self.current{return false;}self.pages.swap(self.current,target);self.current=target;self.dirty=true;true}
    pub fn step(&mut self,forward:bool){self.current=if forward{(self.current+1).min(self.pages.len()-1)}else{self.current.saturating_sub(1)};}
    pub fn theme(&mut self){let p=&mut self.pages[self.current];p.theme=(p.theme+1)%3;self.dirty=true;}
    pub fn edit(&mut self,title:bool,b:Option<u8>){let p=&mut self.pages[self.current];let s=if title{&mut p.title}else{&mut p.body};match b{None=>{if s.pop().is_some(){self.dirty=true;}},Some(v) if ((32..127).contains(&v)||v==10&&!title)&&s.len()<if title{TITLE}else{BODY}=>{s.push(v as char);self.dirty=true;},_=>{}}}
    pub fn encode(&self)->Vec<u8>{let mut b=b"H5SLD001".to_vec();b.push(self.pages.len()as u8);for p in &self.pages{b.extend_from_slice(&[p.theme,p.title.len()as u8,p.body.len()as u8]);b.extend_from_slice(p.title.as_bytes());b.extend_from_slice(p.body.as_bytes());}let crc=crate::office::crc(&b);b.extend_from_slice(&crc.to_le_bytes());b}
    pub fn decode(b:&[u8])->Option<Self>{if b.len()<13||b.len()>13+MAX*(3+TITLE+BODY)||b.get(..8)?!=b"H5SLD001"||crate::office::crc(&b[..b.len()-4])!=u32::from_le_bytes(b[b.len()-4..].try_into().ok()?){return None;}let n=b[8]as usize;if !(1..=MAX).contains(&n){return None;}let mut p=9;let mut pages=Vec::new();for _ in 0..n{let theme=*b.get(p)?;let a=*b.get(p+1)? as usize;let z=*b.get(p+2)? as usize;p+=3;if theme>2||a>TITLE||z>BODY||p+a+z>b.len()-4{return None;}let t=&b[p..p+a];let v=&b[p+a..p+a+z];if t.iter().any(|b|!(32..127).contains(b))||v.iter().any(|b|*b!=10&&!(32..127).contains(b)){return None;}pages.push(Page{title:core::str::from_utf8(t).ok()?.into(),body:core::str::from_utf8(v).ok()?.into(),theme});p+=a+z;}if p!=b.len()-4{return None;}Some(Self{pages,current:0,dirty:false})}
    /// PowerPoint OOXML package with independent text boxes on each slide.
    pub fn pptx(&self)->Option<Vec<u8>>{
        let mut parts:Vec<(String,String)>=Vec::new();
        let mut types=String::from(r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#);
        let mut ids=String::new();let mut rel=String::new();
        for(i,p)in self.pages.iter().enumerate(){let n=i+1;
            write!(types,r#"<Override PartName="/ppt/slides/slide{}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#,n).ok()?;
            write!(ids,r#"<p:sldId id="{}" r:id="rId{}"/>"#,256+i,n+1).ok()?;
            write!(rel,r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{}.xml"/>"#,n+1,n).ok()?;
            let bg=["FFFFFF","102F3C","E4F4F0"][p.theme as usize];let fg=if p.theme==1{"FFFFFF"}else{"102F3C"};
            let mut shapes=String::new();textbox(&mut shapes,2,"Title",&p.title,457200,457200,11277600,914400,3200,fg)?;textbox(&mut shapes,3,"Body",&p.body,457200,1600200,11277600,4572000,1800,fg)?;
            parts.push((alloc::format!("ppt/slides/slide{}.xml",n),alloc::format!(r#"<p:sld {}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="{}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#,NS,bg,GROUP,shapes)));
            parts.push((alloc::format!("ppt/slides/_rels/slide{}.xml.rels",n),rels(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#)));
        }
        types.push_str("</Types>");parts.push(("[Content_Types].xml".into(),types));parts.push(("_rels/.rels".into(),rels(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>"#)));
        parts.push(("ppt/presentation.xml".into(),alloc::format!(r#"<p:presentation {}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{}</p:sldIdLst><p:sldSz cx="12192000" cy="6858000" type="screen16x9"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#,NS,ids)));
        parts.push(("ppt/_rels/presentation.xml.rels".into(),rels(&alloc::format!(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>{}"#,rel))));
        parts.push(("ppt/slideMasters/slideMaster1.xml".into(),alloc::format!(r#"<p:sldMaster {}><p:cSld><p:spTree>{}</p:spTree></p:cSld><p:clrMap accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" bg1="lt1" bg2="lt2" folHlink="folHlink" hlink="hlink" tx1="dk1" tx2="dk2"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#,NS,GROUP)));
        parts.push(("ppt/slideMasters/_rels/slideMaster1.xml.rels".into(),rels(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>"#)));
        parts.push(("ppt/slideLayouts/slideLayout1.xml".into(),alloc::format!(r#"<p:sldLayout {} type="blank" preserve="1"><p:cSld name="Blank"><p:spTree>{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,NS,GROUP)));
        parts.push(("ppt/slideLayouts/_rels/slideLayout1.xml.rels".into(),rels(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>"#)));
        let mut theme=String::from(r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Hi5"><a:themeElements><a:clrScheme name="Hi5">"#);
        for(n,c)in [("dk1","102F3C"),("lt1","FFFFFF"),("dk2","143F4F"),("lt2","E4F4F0"),("accent1","168C82"),("accent2","FF8776"),("accent3","185ABD"),("accent4","107C41"),("accent5","C43E1C"),("accent6","8039A0"),("hlink","185ABD"),("folHlink","8039A0")]{write!(theme,r#"<a:{}><a:srgbClr val="{}"/></a:{}>"#,n,c,n).ok()?;}
        theme.push_str(r#"</a:clrScheme><a:fontScheme name="Hi5"><a:majorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Hi5"><a:fillStyleLst>"#);
        for _ in 0..3{theme.push_str(r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#);}theme.push_str("</a:fillStyleLst><a:lnStyleLst>");for w in [6350,12700,19050]{write!(theme,r#"<a:ln w="{}"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#,w).ok()?;}theme.push_str("</a:lnStyleLst><a:effectStyleLst>");for _ in 0..3{theme.push_str("<a:effectStyle><a:effectLst/></a:effectStyle>");}theme.push_str("</a:effectStyleLst><a:bgFillStyleLst>");for _ in 0..3{theme.push_str(r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#);}theme.push_str("</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>");parts.push(("ppt/theme/theme1.xml".into(),theme));
        let views:Vec<(&[u8],&[u8])>=parts.iter().map(|(n,d)|(n.as_bytes(),d.as_bytes())).collect();crate::office::zip_store(&views)
    }
    /// Lossless reopen of our own uncompressed PPTX packages. Reject arbitrary
    /// packages instead of dropping unsupported shapes, animations or metadata.
    pub fn from_pptx(b:&[u8])->Option<Self>{
        if b.len()>130560{return None;}
        fn u16at(b:&[u8],i:usize)->Option<u16>{Some(u16::from_le_bytes(b.get(i..i+2)?.try_into().ok()?))}
        fn u32at(b:&[u8],i:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(i..i+4)?.try_into().ok()?))}
        let mut at=0usize;let mut pages=Vec::new();let mut parts=0usize;
        while u32at(b,at)?==0x04034b50{
            parts+=1;if parts>40||u16at(b,at+6)?!=0||u16at(b,at+8)?!=0||u16at(b,at+28)?!=0{return None;}
            let len=u32at(b,at+18)? as usize;if len>130560||len!=u32at(b,at+22)? as usize{return None;}
            let n=u16at(b,at+26)? as usize;let start=at+30+n;let name=core::str::from_utf8(b.get(at+30..start)?).ok()?;let end=start.checked_add(len)?;let data=b.get(start..end)?;
            if crate::office::crc(data)!=u32at(b,at+14)?{return None;}
            if name==alloc::format!("ppt/slides/slide{}.xml",pages.len()+1){
                if pages.len()>=MAX{return None;}let s=core::str::from_utf8(data).ok()?;
                let (_,bg)=s.split_once("<p:bgPr><a:solidFill><a:srgbClr val=\"")?;
                let theme=match bg.split_once('"')?.0{"FFFFFF"=>0,"102F3C"=>1,"E4F4F0"=>2,_=>return None};
                let mut sections=s.split("<p:txBody>").skip(1);
                let title=read_textbox(sections.next()?.split_once("</p:txBody>")?.0,TITLE)?;
                let body=read_textbox(sections.next()?.split_once("</p:txBody>")?.0,BODY)?;
                if title.contains('\n')||sections.next().is_some(){return None;}
                pages.push(Page{title,body,theme});
            }
            at=end;
        }
        if pages.is_empty()||u32at(b,at)?!=0x02014b50{return None;}
        let p=Self{pages,current:0,dirty:false};if p.pptx().as_deref()!=Some(b){return None;}Some(p)
    }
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
const NS:&str=r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const GROUP:&str=r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;
fn rels(body:&str)->String{alloc::format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#,body)}
fn xml(s:&mut String,text:&str){for c in text.chars(){match c{'&'=>s.push_str("&amp;"),'<'=>s.push_str("&lt;"),'>'=>s.push_str("&gt;"),_=>s.push(c)}}}
fn read_textbox(s:&str,max:usize)->Option<String>{
    let mut out=String::new();let mut first=true;
    for part in s.split("<a:t>").skip(1){
        if !first{out.push('\n');}first=false;
        let(mut t,_)=part.split_once("</a:t>")?;
        while !t.is_empty(){let b=t.as_bytes()[0];if b==b'&'{let (c,n)=if t.starts_with("&amp;"){('&',5)}else if t.starts_with("&lt;"){('<',4)}else if t.starts_with("&gt;"){('>',4)}else{return None;};out.push(c);t=&t[n..];}
            else{if !(32..127).contains(&b)||b==b'<'||b==b'>'{return None;}out.push(b as char);t=&t[1..];}if out.len()>max{return None;}
        }
    }if first||out.len()>max{return None;}Some(out)
}
fn textbox(s:&mut String,id:u32,name:&str,text:&str,x:u32,y:u32,w:u32,h:u32,size:u32,fg:&str)->Option<()>{
    write!(s,r#"<p:sp><p:nvSpPr><p:cNvPr id="{}" name="{}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap="square"/><a:lstStyle/>"#,id,name,x,y,w,h).ok()?;
    for line in text.split('\n'){write!(s,r#"<a:p><a:r><a:rPr lang="en-GB" sz="{}"><a:solidFill><a:srgbClr val="{}"/></a:solidFill></a:rPr><a:t>"#,size,fg).ok()?;xml(s,line);s.push_str("</a:t></a:r></a:p>");}s.push_str("</p:txBody></p:sp>");Some(())
}
pub fn wrap(s:&str,width:usize)->Vec<String>{let width=width.max(1);let mut out=Vec::new();for line in s.split('\n'){if line.is_empty(){out.push(String::new());}else{for part in line.as_bytes().chunks(width){out.push(core::str::from_utf8(part).unwrap_or("").into());}}}out}
fn pdf_escape(s:&mut String,v:&str){for c in v.chars(){if matches!(c,'('|')'|'\\'){s.push('\\');}s.push(c);}}
pub fn self_test()->bool{let mut p=Pages::new();for b in b"Hi5 (test)"{p.edit(true,Some(*b));}for b in b"Text & <data>\\\nLine 2"{p.edit(false,Some(*b));}p.theme();p.add();p.edit(true,Some(b'B'));let b=p.encode();if Pages::decode(&b).map(|v|v.encode())!=Some(b.clone()){return false;}let Some(pptx)=p.pptx()else{return false;};if !pptx.starts_with(b"PK")||!pptx.windows(21).any(|v|v==b"ppt/slides/slide2.xml"){return false;}if Pages::from_pptx(&pptx).map(|v|v.encode())!=Some(b.clone()){return false;}let Some(pdf)=p.pdf()else{return false;};if Pages::from_pdf(&pdf).map(|v|v.encode())!=Some(b){return false;}let mut corrupt=pdf;let n=corrupt.len()-1;corrupt[n]^=1;if Pages::from_pdf(&corrupt).is_some(){return false;}let mut tools=Pages::new();tools.edit(true,Some(b'A'));tools.add();tools.edit(true,Some(b'B'));if !tools.duplicate()||tools.pages.len()!=3||tools.pages[2].title!="B"||!tools.move_page(false)||!tools.move_page(false)||tools.pages[0].title!="B"||tools.pages[1].title!="A"||tools.move_page(false)||!tools.move_page(true)||!tools.remove()||tools.pages.len()!=2||tools.pages[0].title!="A"||tools.pages[1].title!="B"{return false;}let data=tools.encode();if Pages::decode(&data).map(|v|v.encode())!=Some(data){return false;}crate::serial::line("H5K: OFFICE_PAGE_TOOLS_OK");crate::serial::line("H5K: OFFICE_SLIDES_PDF_MODEL_OK");true}

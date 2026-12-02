//! Bounded 16-column, 64-row workbook; tile order preserves the original A1:D4 UI.
//! Checked fixed-point decimal arithmetic, text, dependency validation and native persistence.
use alloc::{string::String,vec::Vec};
pub const COLS:usize=16;pub const ROWS:usize=64;pub const CELLS:usize=COLS*ROWS;
pub const INPUT:usize=96;
const MAGIC:&[u8;8]=b"H5SHT002";
#[derive(Clone)]enum Cell{Empty,Number(i128),Text(String),Formula(String)}
pub struct Sheet{cells:Vec<Cell>,values:Vec<i128>}
// Six decimal places, exact results only. Preserve the legacy signed-i64
// whole-number range and legacy on-disk numeric strings.
pub const SCALE:i128=1_000_000;
fn bounded(n:i128)->Option<i128>{if n>=i64::MIN as i128*SCALE&&n<=i64::MAX as i128*SCALE{Some(n)}else{None}}
fn decimal(s:&str)->Option<i128>{
    let neg=s.starts_with('-');let s=s.strip_prefix('-').or_else(||s.strip_prefix('+')).unwrap_or(s);
    let (whole,frac)=s.split_once('.').unwrap_or((s,""));
    if whole.is_empty()&&frac.is_empty()||frac.len()>6||!whole.bytes().all(|b|b.is_ascii_digit())||!frac.bytes().all(|b|b.is_ascii_digit()){return None;}
    let w=if whole.is_empty(){0}else{whole.parse::<i128>().ok()?};
    let f=if frac.is_empty(){0}else{frac.parse::<i128>().ok()?.checked_mul(10i128.pow((6-frac.len())as u32))?};
    let n=w.checked_mul(SCALE)?.checked_add(f)?;bounded(if neg{n.checked_neg()?}else{n})
}
pub fn format_decimal(n:i128)->String{
    let sign=if n<0{"-"}else{""};let n=n.unsigned_abs();let w=n/SCALE as u128;let f=n%SCALE as u128;
    if f==0{return alloc::format!("{}{}",sign,w);}
    let frac=alloc::format!("{:06}",f);alloc::format!("{}{}.{}",sign,w,frac.trim_end_matches('0'))
}
fn exact_div(n:i128,d:i128)->Option<i128>{if d==0||n.checked_rem(d)?!=0{return None;}bounded(n.checked_div(d)?)}
fn mul(a:i128,b:i128)->Option<i128>{
    // Reduce the scale before multiplication to avoid rejecting valid large integers.
    let g=gcd(a.unsigned_abs(),SCALE as u128)as i128;let a=a/g;let d=SCALE/g;
    let g=gcd(b.unsigned_abs(),d as u128)as i128;let b=b/g;let d=d/g;
    exact_div(a.checked_mul(b)?,d)
}
fn gcd(mut a:u128,mut b:u128)->u128{while b!=0{let r=a%b;a=b;b=r;}a}
fn trim(s:&[u8])->&[u8]{let a=s.iter().position(|b|!b.is_ascii_whitespace()).unwrap_or(s.len());let s=&s[a..];let z=s.iter().rposition(|b|!b.is_ascii_whitespace()).map_or(0,|n|n+1);&s[..z]}
pub fn coords(i:usize)->(usize,usize){let tile=i/16;((tile/4)*4+(i%16)/4,(tile%4)*4+i%4)}
pub fn at(row:usize,col:usize)->usize{((row/4)*4+col/4)*16+(row%4)*4+col%4}
fn index(s:&[u8])->Option<usize>{
    let s=trim(s);if !(2..=3).contains(&s.len()){return None;}let col=s[0].to_ascii_lowercase();if !(b'a'..=b'p').contains(&col){return None;}
    let row=core::str::from_utf8(&s[1..]).ok()?.parse::<usize>().ok()?;if !(1..=ROWS).contains(&row){return None;}Some(at(row-1,(col-b'a')as usize))
}
impl Sheet{
    pub fn new()->Self{Self{cells:alloc::vec![Cell::Empty;CELLS],values:alloc::vec![0;CELLS]}}
    fn parse(value:&[u8])->Option<Cell>{
        if value.len()>INPUT||value.iter().any(|b|!(32..127).contains(b)){return None;}
        let s=core::str::from_utf8(value).ok()?;
        if s.is_empty()||s.eq_ignore_ascii_case("empty"){return Some(Cell::Empty);}
        if s.starts_with('='){return Some(Cell::Formula(s.into()));}
        if let Some(n)=decimal(s){return Some(Cell::Number(n));}
        // Numeric-looking overflow must not silently become text.
        // Reject unrepresentable decimal-looking values instead of silently storing text.
        if s.contains('.')&&s.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'.'|b'+'|b'-')){return None;}
        let digits=s.strip_prefix('-').or_else(||s.strip_prefix('+')).unwrap_or(s);
        if !digits.is_empty()&&digits.bytes().all(|b|b.is_ascii_digit()){return None;}
        Some(Cell::Text(s.strip_prefix('\'').unwrap_or(s).into()))
    }
    pub fn set(&mut self,cell:&[u8],value:&[u8])->bool{
        let Some(i)=index(cell)else{return false;};let Some(v)=Self::parse(value)else{return false;};
        let old=core::mem::replace(&mut self.cells[i],v);
        if !self.recalc(){self.cells[i]=old;return false;}true
    }
    fn recalc(&mut self)->bool{
        let mut states=alloc::vec![0u8;CELLS];let mut vals=alloc::vec![0i128;CELLS];
        let mut budget=200_000usize;
        for i in 0..CELLS{if self.eval(i,&mut states,&mut vals,0,&mut budget).is_none(){return false;}}
        self.values=vals;true
    }
    fn eval(&self,i:usize,states:&mut[u8],vals:&mut[i128],depth:usize,budget:&mut usize)->Option<i128>{
        if depth>=48||*budget==0{return None;}*budget-=1;
        if states[i]==2{return Some(vals[i]);}if states[i]==1{return None;}states[i]=1;
        let v=match &self.cells[i]{Cell::Empty|Cell::Text(_)=>0,Cell::Number(v)=>*v,Cell::Formula(s)=>{
            let mut p=Parser{src:&s.as_bytes()[1..],pos:0,sheet:self,states,vals,budget,depth:depth+1};
            let n=p.expr(0)?;p.space();if p.pos!=p.src.len(){return None;}n
        }};let v=bounded(v)?;states[i]=2;vals[i]=v;Some(v)
    }
    pub fn expression(&self,i:usize)->String{match self.cells.get(i){Some(Cell::Number(v))=>format_decimal(*v),Some(Cell::Text(s))=>s.clone(),Some(Cell::Formula(s))=>s.to_ascii_uppercase().replace(" ", ""),_=>String::new()}}
    pub fn cell_name(i:usize)->String{let(r,c)=coords(i);alloc::format!("{}{}",(b'a'+c as u8)as char,r+1)}
    pub fn display(&self,i:usize)->String{match self.cells.get(i){Some(Cell::Text(s))=>s.clone(),Some(Cell::Number(_)|Cell::Formula(_))=>format_decimal(self.values[i]),_=>String::new()}}
    pub fn value(&self,i:usize)->Option<i128>{match self.cells.get(i)?{Cell::Number(_)|Cell::Formula(_)=>Some(self.values[i]),_=>None}}
    pub fn get(&self,cell:&[u8])->Option<i64>{let n=self.values[index(cell)?];if n%SCALE!=0{return None;}i64::try_from(n/SCALE).ok()}
    pub fn command(&mut self,cmd:&[u8])->Option<i64>{let mut p=cmd.splitn(3,|b|*b==b' ');let op=p.next()?;let cell=p.next()?;
        if op==b"set"{if !self.set(cell,p.next()?){return None;}self.get(cell)}else if op==b"get"&&p.next().is_none(){self.get(cell)}else{None}}
    pub fn encode(&self)->Vec<u8>{
        let mut out=Vec::new();out.extend_from_slice(MAGIC);out.extend_from_slice(&(CELLS as u16).to_le_bytes());
        for c in &self.cells{let (tag,s)=match c{Cell::Empty=>(0,String::new()),Cell::Number(v)=>(1,format_decimal(*v)),Cell::Text(v)=>(2,v.clone()),Cell::Formula(v)=>(3,v.clone())};out.push(tag);out.push(s.len()as u8);out.extend_from_slice(s.as_bytes());}
        let crc=crate::office::crc(&out);out.extend_from_slice(&crc.to_le_bytes());out
    }
    pub fn decode(b:&[u8])->Option<Self>{
        if b.len()<14||b.len()>14+CELLS*(INPUT+2)||b.get(..8)?!=MAGIC||u16::from_le_bytes(b[8..10].try_into().ok()?)as usize!=CELLS||crate::office::crc(&b[..b.len()-4])!=u32::from_le_bytes(b[b.len()-4..].try_into().ok()?){return None;}
        let mut s=Self::new();let mut p=10;for i in 0..CELLS{let tag=*b.get(p)?;let n=*b.get(p+1)? as usize;p+=2;if n>INPUT||p+n>b.len()-4{return None;}let v=&b[p..p+n];p+=n;
            let text=core::str::from_utf8(v).ok()?;if v.iter().any(|v|!(32..127).contains(v)){return None;}
            s.cells[i]=match tag{0 if n==0=>Cell::Empty,1=>Cell::Number(decimal(text)?),2=>Cell::Text(text.into()),3 if text.starts_with('=')=>Cell::Formula(text.into()),_=>return None};
        }if p!=b.len()-4||!s.recalc(){return None;}Some(s)
    }
    /// First-stage XLSX import: lossless round trip of the canonical, uncompressed
    /// Hi5Sheet export. Reject anything not representable instead of losing content.
    /// No XML DTDs, external links, decompression or macro execution.
    pub fn from_xlsx(bytes:&[u8])->Result<Self,&'static str>{
        const ERR:&str="Unsupported or damaged XLSX; only Hi5Sheet exports supported";
        if bytes.len()>130560{return Err(ERR);}
        let xml=stored_sheet(bytes).ok_or(ERR)?;
        let xml=core::str::from_utf8(xml).map_err(|_|ERR)?;
        let mut sheet=Self::new();let mut seen=alloc::vec![false;CELLS];
        let (_,rest)=xml.split_once("<sheetData>").ok_or(ERR)?;
        let (data,_)=rest.split_once("</sheetData>").ok_or(ERR)?;
        let mut remaining=data;
        while !remaining.is_empty(){
            let after=remaining.strip_prefix("<row r=\"").ok_or(ERR)?;
            let (row,after)=after.split_once("\">").ok_or(ERR)?;
            let row=row.parse::<usize>().map_err(|_|ERR)?;
            if !(1..=ROWS).contains(&row){return Err(ERR);}
            let (mut cells,tail)=after.split_once("</row>").ok_or(ERR)?;remaining=tail;
            while !cells.is_empty(){
                let after=cells.strip_prefix("<c r=\"").ok_or(ERR)?;
                let (address,after)=after.split_once('"').ok_or(ERR)?;
                let i=index(address.as_bytes()).ok_or(ERR)?;
                if coords(i).0+1!=row||seen[i]{return Err(ERR);}seen[i]=true;
                let (attributes,after)=after.split_once('>').ok_or(ERR)?;
                let (body,tail)=after.split_once("</c>").ok_or(ERR)?;cells=tail;
                sheet.cells[i]=match attributes{
                    " t=\"inlineStr\""=>{let text=body.strip_prefix("<is><t xml:space=\"preserve\">").and_then(|v|v.strip_suffix("</t></is>")).ok_or(ERR)?;Cell::Text(unescape(text).ok_or(ERR)?)},
                    ""=>{if let Some(formula)=body.strip_prefix("<f>"){
                        let (formula,cached)=formula.split_once("</f>").ok_or(ERR)?;
                        let _=decimal(cached.strip_prefix("<v>").and_then(|v|v.strip_suffix("</v>")).ok_or(ERR)?).ok_or(ERR)?;
                        let mut expr=String::from("=");expr.push_str(&unescape(formula).ok_or(ERR)?);
                        if expr.len()>INPUT{return Err(ERR);}Cell::Formula(expr)
                    }else{let v=body.strip_prefix("<v>").and_then(|v|v.strip_suffix("</v>")).ok_or(ERR)?;Cell::Number(decimal(v).ok_or(ERR)?)}},
                    _=>return Err(ERR),
                };
            }
        }
        if !sheet.recalc(){return Err("XLSX contains unsupported or invalid formulas");}
        // This exact canonical check validates the full ZIP directory, all parts,
        // cached values and layout. It also rules out hidden, unsupported features.
        if sheet.xlsx().as_deref()!=Some(bytes){return Err(ERR);}
        Ok(sheet)
    }
    // CSV is a values-only interchange format. Import never evaluates formulas.
    // Explicit text is quoted, numbers are unquoted, and formula results are exported.
    // Refuse formula-like text on export rather than create an executable CSV cell.
    pub fn csv(&self)->Result<Vec<u8>,&'static str>{
        let mut last_row=0;let mut last_col=0;
        for i in 0..CELLS{if !matches!(self.cells[i],Cell::Empty){let (r,c)=coords(i);last_row=last_row.max(r);last_col=last_col.max(c);}}
        let mut out=String::new();
        for r in 0..=last_row{for c in 0..=last_col{if c>0{out.push(',');}let i=at(r,c);match &self.cells[i]{
            Cell::Empty=>{},Cell::Number(_)|Cell::Formula(_)=>out.push_str(&format_decimal(self.values[i])),
            Cell::Text(s)=>{if s.trim_start().as_bytes().first().is_some_and(|b|matches!(*b,b'='|b'+'|b'-'|b'@')){return Err("CSV export blocked: formula-like text; use XLSX instead");}
                out.push('"');for ch in s.chars(){if ch=='"'{out.push('"');}out.push(ch);}out.push('"');}
        }}out.push_str("\r\n");}
        Ok(out.into_bytes())
    }
    pub fn from_csv(input:&[u8])->Result<Self,&'static str>{
        const ERR:&str="Unsupported CSV: ASCII, 64 rows, 16 columns, 96 chars per cell";
        if input.len()>256*1024{return Err(ERR);}
        let input=input.strip_prefix(b"\xef\xbb\xbf").unwrap_or(input);
        let mut sheet=Self::new();if input.is_empty(){return Ok(sheet);}
        let(mut p,mut row,mut col)=(0usize,0usize,0usize);
        loop{
            if row>=ROWS||col>=COLS{return Err(ERR);}
            let mut field=Vec::new();let quoted=input.get(p)==Some(&b'"');
            if quoted{
                p+=1;loop{let b=*input.get(p).ok_or(ERR)?;p+=1;if b==b'"'{if input.get(p)==Some(&b'"'){p+=1;field.push(b'"');}else{break;}}else if (32..127).contains(&b){field.push(b);}else{return Err(ERR);}if field.len()>INPUT{return Err(ERR);}}
            }else{while let Some(&b)=input.get(p){if matches!(b,b','|b'\r'|b'\n'){break;}if !(32..127).contains(&b)||b==b'"'{return Err(ERR);}field.push(b);p+=1;if field.len()>INPUT{return Err(ERR);}}}
            let text=core::str::from_utf8(&field).map_err(|_|ERR)?;
            sheet.cells[at(row,col)]=if quoted{Cell::Text(text.into())}else if text.is_empty(){Cell::Empty}else if let Some(n)=decimal(text){Cell::Number(n)}else{Cell::Text(text.into())};
            match input.get(p){
                None=>break,
                Some(b',')=>{p+=1;col+=1;},
                Some(b'\n')=>{p+=1;row+=1;col=0;if p==input.len(){break;}},
                Some(b'\r') if input.get(p+1)==Some(&b'\n')=>{p+=2;row+=1;col=0;if p==input.len(){break;}},
                _=>return Err(ERR)
            }
        }
        if !sheet.recalc(){return Err(ERR);}Ok(sheet)
    }
    pub fn xlsx(&self)->Option<Vec<u8>>{
        use core::fmt::Write;
        let mut xml=String::from(r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#);
        for row in 0..ROWS{write!(xml,"<row r=\"{}\">",row+1).ok()?;for col in 0..COLS{let i=at(row,col);let name=Self::cell_name(i).to_ascii_uppercase();match &self.cells[i]{
            Cell::Empty=>{},Cell::Number(n)=>write!(xml,"<c r=\"{}\"><v>{}</v></c>",name,format_decimal(*n)).ok()?,
            Cell::Text(s)=>{write!(xml,"<c r=\"{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">",name).ok()?;escape(&mut xml,s);xml.push_str("</t></is></c>");},
            Cell::Formula(s)=>{write!(xml,"<c r=\"{}\"><f>",name).ok()?;escape(&mut xml,&s[1..]);write!(xml,"</f><v>{}</v></c>",format_decimal(self.values[i])).ok()?;}
        }if xml.len()>120*1024{return None;}}xml.push_str("</row>");}xml.push_str("</sheetData></worksheet>");
        let types=br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
        let rels=br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
        let book=br#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets><calcPr fullCalcOnLoad="1"/></workbook>"#;
        let bookrels=br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
        crate::office::zip_store(&[(b"[Content_Types].xml",types),(b"_rels/.rels",rels),(b"xl/workbook.xml",book),(b"xl/_rels/workbook.xml.rels",bookrels),(b"xl/worksheets/sheet1.xml",xml.as_bytes())])
    }
}
fn stored_sheet(b:&[u8])->Option<&[u8]>{
    fn u16at(b:&[u8],i:usize)->Option<u16>{Some(u16::from_le_bytes(b.get(i..i+2)?.try_into().ok()?))}
    fn u32at(b:&[u8],i:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(i..i+4)?.try_into().ok()?))}
    let mut p=0usize;let mut sheet=None;
    for _ in 0..5{
        if u32at(b,p)?!=0x04034b50||u16at(b,p+6)?!=0||u16at(b,p+8)?!=0{return None;}
        let n=u32at(b,p+18)? as usize;if n!=u32at(b,p+22)? as usize||n>130560{return None;}
        let name_len=u16at(b,p+26)? as usize;let extra=u16at(b,p+28)? as usize;if extra!=0{return None;}
        let name=b.get(p+30..p+30+name_len)?;let start=p+30+name_len;let end=start.checked_add(n)?;let data=b.get(start..end)?;
        if crate::office::crc(data)!=u32at(b,p+14)?{return None;}
        if name==b"xl/worksheets/sheet1.xml"{if sheet.is_some(){return None;}sheet=Some(data);}
        p=end;
    }
    if u32at(b,p)?!=0x02014b50{return None;}sheet
}
fn unescape(mut s:&str)->Option<String>{
    let mut out=String::new();while !s.is_empty(){
        let b=s.as_bytes()[0];if b==b'&'{let (value,n)=if s.starts_with("&amp;"){('&',5)}else if s.starts_with("&lt;"){('<',4)}else if s.starts_with("&gt;"){('>',4)}else{return None;};out.push(value);s=&s[n..];}
        else{if !(32..127).contains(&b)||b==b'<'||b==b'>'{return None;}out.push(b as char);s=&s[1..];}
        if out.len()>INPUT{return None;}
    }Some(out)
}
fn escape(out:&mut String,s:&str){for ch in s.chars(){match ch{'&'=>out.push_str("&amp;"),'<'=>out.push_str("&lt;"),'>'=>out.push_str("&gt;"),_=>out.push(ch)}}}
struct Parser<'a,'b>{src:&'a[u8],pos:usize,sheet:&'a Sheet,states:&'b mut[u8],vals:&'b mut[i128],budget:&'b mut usize,depth:usize}
impl Parser<'_,'_>{
    fn space(&mut self){while self.src.get(self.pos).is_some_and(|b|b.is_ascii_whitespace()){self.pos+=1;}}
    fn eat(&mut self,b:u8)->bool{self.space();if self.src.get(self.pos)==Some(&b){self.pos+=1;true}else{false}}
    fn expr(&mut self,d:usize)->Option<i128>{if d>16{return None;}let mut n=self.term(d)?;loop{if self.eat(b'+'){n=bounded(n.checked_add(self.term(d)?)?)?;}else if self.eat(b'-'){n=bounded(n.checked_sub(self.term(d)?)?)?;}else{return Some(n);}}}
    fn term(&mut self,d:usize)->Option<i128>{let mut n=self.atom(d)?;loop{if self.eat(b'*'){n=mul(n,self.atom(d)?)?;}else if self.eat(b'/'){let rhs=self.atom(d)?;n=exact_div(n.checked_mul(SCALE)?,rhs)?;}else{return Some(n);}}}
    fn word(&mut self)->&[u8]{self.space();let start=self.pos;while self.src.get(self.pos).is_some_and(|b|b.is_ascii_alphanumeric()||*b==b'.'){self.pos+=1;}&self.src[start..self.pos]}
    fn atom(&mut self,d:usize)->Option<i128>{
        if d>16{return None;}if self.eat(b'-'){return bounded(self.atom(d+1)?.checked_neg()?);}if self.eat(b'+'){return self.atom(d+1);}if self.eat(b'('){let n=self.expr(d+1)?;return if self.eat(b')'){Some(n)}else{None};}
        let token=self.word().to_vec();if token.is_empty(){return None;}if let Some(v)=decimal(core::str::from_utf8(&token).ok()?){return Some(v);}
        if self.eat(b'('){
            let func=token.to_ascii_uppercase();let a=index(self.word())?;if !self.eat(b':'){return None;}let z=index(self.word())?;if !self.eat(b')'){return None;}
            let (r,c)=coords(a);let (rz,cz)=coords(z);if r>rz||c>cz{return None;}
            let mut n=0i128;let mut count=0i128;let mut lo=None::<i128>;let mut hi=None::<i128>;
            for row in r..=rz{for col in c..=cz{let i=at(row,col);let v=self.sheet.eval(i,self.states,self.vals,self.depth,self.budget)?;
                if matches!(&self.sheet.cells[i],Cell::Empty|Cell::Text(_)){continue;}
                if matches!(func.as_slice(),b"SUM"|b"AVERAGE"){n=bounded(n.checked_add(v)?)?;}count+=1;lo=Some(lo.map_or(v,|x|x.min(v)));hi=Some(hi.map_or(v,|x|x.max(v)));
            }}
            return match func.as_slice(){b"SUM"=>Some(n),b"COUNT"=>Some(count*SCALE),b"AVERAGE"=>exact_div(n,count),b"MIN"=>Some(lo.unwrap_or(0)),b"MAX"=>Some(hi.unwrap_or(0)),_=>None};
        }
        let i=index(&token)?;if matches!(&self.sheet.cells[i],Cell::Text(_)){return None;}self.sheet.eval(i,self.states,self.vals,self.depth,self.budget)
    }
}
pub fn self_test()->bool{
    let mut s=Sheet::new();
    if !(s.set(b"a1",b"12")&&s.set(b"a2",b"30")&&s.set(b"b1",b"=sum(a1:a2)")&&s.get(b"b1")==Some(42)&&s.set(b"a1",b"-2")&&s.get(b"b1")==Some(28)&&!s.set(b"a1",b"=sum(b1:b1)")&&s.get(b"a1")==Some(-2)&&!s.set(b"a2",b"-9223372036854775808")&&s.get(b"a2")==Some(30)&&s.command(b"get b1")==Some(28)&&s.expression(1)=="=SUM(A1:A2)"&&s.expression(0)=="-2"&&s.expression(15).is_empty()){return false;}
    if !(s.set(b"p64",b"=2*(a2+5)")&&s.get(b"p64")==Some(70)&&s.set(b"c1",b"Costs & <Revenue>")&&s.display(2)=="Costs & <Revenue>"&&s.set(b"d1",b"=MAX(a1:a2)")&&s.get(b"d1")==Some(30)&&s.set(b"d2",b"=COUNT(a1:c2)")&&s.get(b"d2")==Some(3)&&!s.set(b"p64",b"1.1234567")&&!s.set(b"p64",b"=1/3")&&s.get(b"p64")==Some(70)&&!s.set(b"a2",b"=p64")){return false;}
    let bytes=s.encode();let Some(r)=Sheet::decode(&bytes)else{return false;};if r.encode()!=bytes||r.get(b"p64")!=Some(70){return false;}let mut bad=bytes;bad[12]^=1;if Sheet::decode(&bad).is_some(){return false;}
    let Some(x)=r.xlsx()else{return false;};if !x.starts_with(b"PK\x03\x04")||!x.windows(5).any(|b|b==b"&amp;"){return false;}
    let Ok(imported)=Sheet::from_xlsx(&x)else{return false;};
    if imported.encode()!=r.encode()||imported.get(b"p64")!=Some(70){return false;}
    let mut corrupt=x.clone();let end=corrupt.len()-1;corrupt[end]^=1;
    if Sheet::from_xlsx(&corrupt).is_ok()||Sheet::from_xlsx(&x[..x.len()/2]).is_ok()||Sheet::from_xlsx(b"not a zip").is_ok(){return false;}
    let mut empty=Sheet::new();if !empty.set(b"a1",b"'empty")||!empty.set(b"b1",b"'=literal")||!empty.set(b"c1",b"'12"){return false;}
    let Some(z)=empty.xlsx()else{return false;};if Sheet::from_xlsx(&z).ok().map(|s|s.encode())!=Some(empty.encode()){return false;}
    let mut d=Sheet::new();
    if !d.set(b"a1",b"12.50")||!d.set(b"b1",b"0.25")||!d.set(b"c1",b"=a1*b1")||d.display(2)!="3.125"||!d.set(b"d1",b"=AVERAGE(a1:b1)")||d.display(3)!="6.375"||!d.set(b"a2",b"=1/2")||d.display(4)!="0.5"||d.set(b"a2",b"=1/3")||d.display(4)!="0.5"{return false;}
    let Some(z)=d.xlsx()else{return false;};if Sheet::from_xlsx(&z).ok().map(|s|s.encode())!=Some(d.encode())||Sheet::decode(&d.encode()).map(|s|s.encode())!=Some(d.encode()){return false;}
    let mut csv=Sheet::new();if !csv.set(b"a1",b"12.5")||!csv.set(b"b1",b"some, \"text\"")||!csv.set(b"c1",b"=a1/2"){return false;}
    let Ok(data)=csv.csv()else{return false;};let Ok(read)=Sheet::from_csv(&data)else{return false;};
    if read.display(0)!="12.5"||read.display(1)!="some, \"text\""||read.display(2)!="6.25"||read.expression(2)!="6.25"||Sheet::from_csv(b"\"unterminated").is_ok(){return false;}
    let Ok(literal)=Sheet::from_csv(b"=1+2,3\r\n")else{return false;};if literal.display(0)!="=1+2"||literal.value(0).is_some()||literal.csv().is_ok(){return false;}
    crate::serial::line("H5K: OFFICE_CSV_OK");
    crate::serial::line("H5K: OFFICE_DECIMALS_OK");
    crate::serial::line("H5K: OFFICE_XLSX_ROUNDTRIP_OK");
    crate::serial::line("H5K: OFFICE_SHEET_WORKBOOK_OK");true
}

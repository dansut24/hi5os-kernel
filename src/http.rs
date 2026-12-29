//! Bounded HTTP body framing. Never treats an incomplete close-delimited response as complete.
use crate::net::MAX_BODY;
const HEADER_LIMIT:usize=16*1024;
pub fn status_code(b:&[u8])->Option<u16>{let l=b.split(|v|*v==10).next()?;if !(l.starts_with(b"HTTP/1.0 ")||l.starts_with(b"HTTP/1.1 "))||l.get(12).is_some_and(|v|!matches!(*v,b' '|b'\r')){return None;}let n=l.get(9..12)?;if !n.iter().all(u8::is_ascii_digit){return None;}let code=(n[0]-48)as u16*100+(n[1]-48)as u16*10+(n[2]-48)as u16;(100..600).contains(&code).then_some(code)}
#[derive(Clone,Copy)]enum Frame{Length(usize),Close,Chunked}
fn trim(mut b:&[u8])->&[u8]{while b.first().is_some_and(|c|*c==b' '||*c==b'\t'){b=&b[1..];}while b.last().is_some_and(|c|*c==b' '||*c==b'\t'){b=&b[..b.len()-1];}b}
#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Media{Unknown,Html,Css,Text,Binary}
#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Charset{Unspecified,Utf8,Windows1252,Utf16Le,Utf16Be,Unsupported}
#[derive(Clone,Copy)]
pub struct Metadata{pub media:Media,pub charset:Charset,pub attachment:bool,pub filename:[u8;64],pub filename_len:usize,pub filename_invalid:bool}
impl Metadata{pub const UNKNOWN:Self=Self{media:Media::Unknown,charset:Charset::Unspecified,attachment:false,filename:[0;64],filename_len:0,filename_invalid:false};}
pub fn metadata(b:&[u8])->Metadata{
    let Some(end)=b.windows(4).position(|v|v==b"\r\n\r\n")else{return Metadata::UNKNOWN;};
    if end>HEADER_LIMIT{return Metadata::UNKNOWN;}
    let mut m=Metadata::UNKNOWN;let mut seen=false;
    for line in b[..end].split(|v|*v==b'\n').skip(1){
        let line=line.strip_suffix(b"\r").unwrap_or(line);let Some(i)=line.iter().position(|v|*v==b':')else{continue;};
        let key=&line[..i];let value=trim(&line[i+1..]);
        if key.eq_ignore_ascii_case(b"content-disposition"){
            let mut parts=value.split(|v|*v==b';');
            m.attachment|=trim(parts.next().unwrap_or(&[])).eq_ignore_ascii_case(b"attachment");
            for part in parts{
                let Some(eq)=part.iter().position(|b|*b==b'=')else{continue;};
                if !trim(&part[..eq]).eq_ignore_ascii_case(b"filename"){continue;}
                let mut v=trim(&part[eq+1..]);
                if v.first()==Some(&b'"')&&v.last()==Some(&b'"')&&v.len()>=2{v=&v[1..v.len()-1];}
                if m.filename_len!=0||!safe_download_name(v){m.filename_invalid=true;continue;}
                m.filename[..v.len()].copy_from_slice(v);m.filename_len=v.len();
            }
        }
        if !key.eq_ignore_ascii_case(b"content-type"){continue;}
        if seen{m.media=Media::Binary;m.charset=Charset::Unsupported;return m;}seen=true;
        let mut parts=value.split(|v|*v==b';');let mime=trim(parts.next().unwrap_or(&[]));
        m.media=if mime.eq_ignore_ascii_case(b"text/html")||mime.eq_ignore_ascii_case(b"application/xhtml+xml"){Media::Html}
        else if mime.eq_ignore_ascii_case(b"text/css"){Media::Css}
        else if mime.eq_ignore_ascii_case(b"text/plain"){Media::Text}else{Media::Binary};
        for part in parts{let Some(eq)=part.iter().position(|v|*v==b'=')else{continue;};
            if !trim(&part[..eq]).eq_ignore_ascii_case(b"charset"){continue;}
            let mut v=trim(&part[eq+1..]);if v.len()>=2&&v[0]==b'"'&&v[v.len()-1]==b'"'{v=&v[1..v.len()-1];}
            m.charset=if v.eq_ignore_ascii_case(b"utf-8")||v.eq_ignore_ascii_case(b"utf8"){Charset::Utf8}
            else if [b"windows-1252".as_slice(),b"iso-8859-1",b"latin1",b"us-ascii"].iter().any(|x|v.eq_ignore_ascii_case(x)){Charset::Windows1252}
            else if v.eq_ignore_ascii_case(b"utf-16le"){Charset::Utf16Le}
            else if v.eq_ignore_ascii_case(b"utf-16be"){Charset::Utf16Be}else{Charset::Unsupported};
        }
    }m
}
// Decode only declared document/style text, never executable or image downloads.
// Keep a bounded output and leave the original buffer unchanged on failure.
pub fn decode_text(b:&[u8],charset:Charset,cap:usize)->Result<alloc::vec::Vec<u8>,&'static str>{
    let (b,charset)=if let Some(v)=b.strip_prefix(&[0xef,0xbb,0xbf]){(v,Charset::Utf8)}
    else if let Some(v)=b.strip_prefix(&[0xff,0xfe]){(v,Charset::Utf16Le)}
    else if let Some(v)=b.strip_prefix(&[0xfe,0xff]){(v,Charset::Utf16Be)}else{(b,charset)};
    if charset==Charset::Unsupported{return Err("Unsupported document character encoding");}
    let charset=if charset==Charset::Unspecified{if core::str::from_utf8(b).is_ok(){Charset::Utf8}else{Charset::Windows1252}}else{charset};
    let mut out=alloc::vec::Vec::new();
    let reserve=b.len().checked_mul(3).ok_or("Document encoding limit")?.min(cap);
    out.try_reserve_exact(reserve).map_err(|_|"Document encoding allocation failed")?;
    fn put(out:&mut alloc::vec::Vec<u8>,c:char,cap:usize)->Result<(),&'static str>{
        let c=if c=='\0'{'\u{fffd}'}else{c};let mut tmp=[0;4];let s=c.encode_utf8(&mut tmp).as_bytes();
        if out.len().saturating_add(s.len())>cap{return Err("Decoded document exceeds limit");}
        if out.capacity()-out.len()<s.len(){out.try_reserve_exact(s.len()).map_err(|_|"Document encoding allocation failed")?;}
        out.extend_from_slice(s);Ok(())
    }
    match charset{
        Charset::Utf8=>{let s=core::str::from_utf8(b).map_err(|_|"Invalid UTF-8 document")?;for c in s.chars(){put(&mut out,c,cap)?;}},
        Charset::Windows1252=>{const C:[u16;32]=[0x20ac,0x81,0x201a,0x192,0x201e,0x2026,0x2020,0x2021,0x2c6,0x2030,0x160,0x2039,0x152,0x8d,0x17d,0x8f,0x90,0x2018,0x2019,0x201c,0x201d,0x2022,0x2013,0x2014,0x2dc,0x2122,0x161,0x203a,0x153,0x9d,0x17e,0x178];for &v in b{let n=if (0x80..0xa0).contains(&v){C[(v-0x80)as usize]as u32}else{v as u32};put(&mut out,char::from_u32(n).unwrap_or('\u{fffd}'),cap)?;}},
        Charset::Utf16Le|Charset::Utf16Be=>{if b.len()%2!=0{return Err("Incomplete UTF-16 document");}let units=b.chunks_exact(2).map(|v|if charset==Charset::Utf16Le{u16::from_le_bytes([v[0],v[1]])}else{u16::from_be_bytes([v[0],v[1]])});for c in char::decode_utf16(units){put(&mut out,c.unwrap_or('\u{fffd}'),cap)?;}},
        _=>return Err("Unsupported document character encoding"),
    }Ok(out)
}
fn safe_download_name(v:&[u8])->bool{
    if v.is_empty()||v.len()>64||v[0]==b'.'||v.last()==Some(&b'.')||v.first()==Some(&b' ')||v.last()==Some(&b' '){return false;}
    if !v.iter().all(|b|b.is_ascii_alphanumeric()||matches!(*b,b'.'|b'-'|b'_'|b' '|b'('|b')')){return false;}
    let stem=v.split(|b|*b==b'.').next().unwrap_or(&[]);
    ![b"con".as_slice(),b"prn",b"aux",b"nul"].iter().any(|x|stem.eq_ignore_ascii_case(x))
        &&!(stem.len()==4&&(stem[..3].eq_ignore_ascii_case(b"com")||stem[..3].eq_ignore_ascii_case(b"lpt"))&&stem[3].is_ascii_digit())
}
pub fn download_name(meta:Metadata,url:&[u8])->Result<Option<alloc::string::String>,&'static str>{
    let path=url.split(|b|matches!(*b,b'?'|b'#')).next().unwrap_or(&[]);
    let leaf=path.rsplit(|b|*b==b'/').next().unwrap_or(&[]);
    let name=if meta.filename_len!=0{&meta.filename[..meta.filename_len]}else{leaf};
    let binary_extension=|v:&[u8]|[b"exe".as_slice(),b"msi",b"msix",b"appx",b"zip",b"7z",b"tar",b"gz",b"iso",b"pdf"].iter().any(|ext|v.rsplit(|b|*b==b'.').next().is_some_and(|s|s.eq_ignore_ascii_case(ext))&&v.contains(&b'.'));
    if !(meta.attachment||meta.media==Media::Binary&&binary_extension(name)){return Ok(None);}
    if meta.filename_invalid||!safe_download_name(name){return Err("Unsafe or unsupported download filename");}
    if !url.starts_with(b"https://"){return Err("Downloads require verified HTTPS");}
    Ok(Some(alloc::string::String::from(core::str::from_utf8(name).map_err(|_|"Invalid filename")?)))
}
pub fn download_total(header_bytes:&[u8])->Option<usize>{
    match header(header_bytes).ok().flatten()?.1{Frame::Length(n)=>Some(n),_=>None}
}
// RFC 1952 gzip, possibly multi-member, over the archive DEFLATE engine.
// Output is capped at MAX_BODY across all members; CRC32 and ISIZE are
// verified per member, so a zip bomb fails instead of expanding.
fn gunzip(b:&[u8])->Result<alloc::vec::Vec<u8>,&'static str>{
    if b.is_empty(){return Err("Empty gzip body");}
    let mut out=alloc::vec::Vec::new();let mut at=0;
    while at<b.len(){
        let h=&b[at..];
        if h.len()<18||h[0]!=0x1f||h[1]!=0x8b||h[2]!=8{return Err("Invalid gzip member");}
        let flag=h[3];if flag&0xe0!=0{return Err("Reserved gzip flag");}
        let mut p=10;
        if flag&4!=0{let x=h.get(p..p+2).ok_or("Truncated gzip header")?;p+=2+u16::from_le_bytes(x.try_into().unwrap())as usize;if p>h.len(){return Err("Truncated gzip header");}}
        for bit in [8,16]{if flag&bit!=0{let e=h[p..].iter().position(|v|*v==0).ok_or("Truncated gzip header")?;p+=e+1;}}
        if flag&2!=0{let want=u16::from_le_bytes(h.get(p..p+2).ok_or("Truncated gzip header")?.try_into().unwrap());if want!=crate::hi5archive::crc(&h[..p])as u16{return Err("Gzip header CRC mismatch");}p+=2;}
        let (data,used)=crate::hi5archive::inflate_prefix(&h[p..],MAX_BODY-out.len()).map_err(|_|"Invalid gzip data or over 4 MiB")?;
        let t=h.get(p+used..p+used+8).ok_or("Truncated gzip trailer")?;
        if u32::from_le_bytes(t[..4].try_into().unwrap())!=crate::hi5archive::crc(&data)
            ||u32::from_le_bytes(t[4..].try_into().unwrap())!=data.len()as u32{return Err("Gzip CRC/length mismatch");}
        out.extend_from_slice(&data);at+=p+used+8;
    }Ok(out)
}
fn download_test()->bool{
    let m=metadata(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"7z2606-x64.exe\"\r\n\r\n");
    download_name(m,b"https://release.example/asset?signature=abc").is_ok_and(|v|v.as_deref()==Some("7z2606-x64.exe"))
    &&download_name(m,b"http://release.example/asset").is_err()
    &&download_name(metadata(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"../bad.exe\"\r\n\r\n"),b"https://example/file.exe").is_err()
    &&download_name(metadata(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\r\n"),b"https://example/setup.exe?x=y").is_ok_and(|v|v.as_deref()==Some("setup.exe"))
    &&download_name(metadata(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n"),b"https://example/setup.exe").is_ok_and(|v|v.is_none())
    &&download_name(metadata(b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\n\r\n"),b"https://example/image.png").is_ok_and(|v|v.is_none())
    &&!safe_download_name(b"CON.exe")&&!safe_download_name(b"file%2f.exe")
}
fn document_metadata_test()->bool{
    let m=metadata(b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=windows-1252\r\n\r\n");
    m.media==Media::Html&&m.charset==Charset::Windows1252&&!m.attachment&&
    decode_text(b"<p>caf\xe9</p>",m.charset,128).is_ok_and(|v|v=="<p>café</p>".as_bytes())&&
    decode_text(&[0xff,0xfe,0x41,0,0x42,0],Charset::Unspecified,8).is_ok_and(|v|v==b"AB")&&
    decode_text(&[0xef,0xbb,0xbf,b'A'],Charset::Unspecified,8).is_ok_and(|v|v==b"A")&&
    decode_text(&[0xe9],Charset::Windows1252,1).is_err()&&
    decode_text(&[0xff],Charset::Utf8,8).is_err()&&
    metadata(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment\r\n\r\n").attachment&&
    metadata(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Type: text/plain\r\n\r\n").media==Media::Binary
}
pub fn script_headers(b:&[u8],origin:Option<&[u8]>)->bool{
    let Some(end)=b.windows(4).position(|v|v==b"\r\n\r\n")else{return false;};if end>HEADER_LIMIT{return false;}
    let mut mime=None;let mut cors=None;
    for line in b[..end].split(|v|*v==b'\n').skip(1){let line=line.strip_suffix(b"\r").unwrap_or(line);let Some(i)=line.iter().position(|v|*v==b':')else{return false;};
        let key=&line[..i];let value=trim(&line[i+1..]);if key.eq_ignore_ascii_case(b"content-type"){if mime.is_some(){return false;}mime=Some(trim(value.split(|b|*b==b';').next().unwrap_or(&[])));}
        if key.eq_ignore_ascii_case(b"access-control-allow-origin"){if cors.is_some(){return false;}cors=Some(value);}
    }
    mime.is_some_and(|m|[b"application/javascript".as_slice(),b"text/javascript",b"application/ecmascript",b"text/ecmascript"].iter().any(|v|m.eq_ignore_ascii_case(v)))&&origin.map_or(true,|o|cors.is_some_and(|c|c==b"*"||c==o))
}
fn number(b:&[u8],base:usize)->Option<usize>{
    if b.is_empty(){return None;}let mut n=0usize;
    for x in b{let d=match x{b'0'..=b'9'=>(*x-b'0')as usize,b'a'..=b'f' if base==16=>(*x-b'a'+10)as usize,b'A'..=b'F' if base==16=>(*x-b'A'+10)as usize,_=>return None};
        if d>=base{return None;}n=n.checked_mul(base)?.checked_add(d)?;if n>MAX_BODY{return None;}}
    Some(n)
}
// Returns (body start, framing, connection reusable per HTTP version and
// Connection header, body is gzip content-encoded).
fn header(b:&[u8])->Result<Option<(usize,Frame,bool,bool)>,&'static str>{
    let Some(i)=b.windows(4).position(|w|w==b"\r\n\r\n")else{if b.len()>HEADER_LIMIT{return Err("HTTP header too large");}return Ok(None);};
    if i>HEADER_LIMIT{return Err("HTTP header too large");}
    let mut lines=b[..i].split(|x|*x==10);let status=lines.next().ok_or("Missing HTTP status")?;
    let code=status_code(status).ok_or("Invalid HTTP status")?;
    if code<200||code==304{return Err("Unsupported HTTP status");}
    let mut reusable=status.starts_with(b"HTTP/1.1 ");
    let mut length=None;let mut chunk=false;let mut encoding=None;
    for line in lines{
        let l=line.strip_suffix(b"\r").unwrap_or(line);
        let col=l.iter().position(|x|*x==b':').ok_or("Invalid HTTP header")?;
        let key=&l[..col];let value=trim(&l[col+1..]);
        if key.eq_ignore_ascii_case(b"content-length"){if length.is_some(){return Err("Duplicate Content-Length");}length=Some(number(value,10).ok_or("Invalid length or over 4 MiB")?);}
        if key.eq_ignore_ascii_case(b"transfer-encoding"){if chunk||!value.eq_ignore_ascii_case(b"chunked"){return Err("Unsupported transfer encoding");}chunk=true;}
        if key.eq_ignore_ascii_case(b"content-encoding"){if encoding.is_some(){return Err("Duplicate Content-Encoding");}
            encoding=Some(if value.eq_ignore_ascii_case(b"identity"){false}
                else if value.eq_ignore_ascii_case(b"gzip")||value.eq_ignore_ascii_case(b"x-gzip"){true}
                else{return Err("Compressed response unsupported");});}
        if key.eq_ignore_ascii_case(b"connection"){for token in value.split(|x|*x==b','){let token=trim(token);if token.eq_ignore_ascii_case(b"close"){reusable=false;}else if token.eq_ignore_ascii_case(b"keep-alive"){reusable=true;}}}
    }
    if chunk&&length.is_some(){return Err("Conflicting HTTP body framing");}
    if code==204{return Ok(Some((i+4,Frame::Length(0),reusable,false)));}
    let frame=if chunk{Frame::Chunked}else if let Some(n)=length{Frame::Length(n)}else{Frame::Close};
    Ok(Some((i+4,frame,reusable&&!matches!(frame,Frame::Close),encoding.unwrap_or(false))))
}
// Returns total decoded length only once every chunk and the final trailer line are complete.
// This is a validation pass; the caller compacts the data only after success.
// Returns (decoded length, bytes consumed including trailers); trailing bytes belong to the next response.
fn chunks(b:&[u8])->Result<Option<(usize,usize)>,&'static str>{
    let mut p=0;let mut total=0;
    loop{
        let Some(e)=b[p..].windows(2).position(|w|w==b"\r\n")else{return if b.len()-p>128{Err("Chunk header too long")}else{Ok(None)};};
        if e>128{return Err("Chunk header too long");}
        let line=&b[p..p+e];let size=number(line.split(|x|*x==b';').next().unwrap_or(&[]),16).ok_or("Invalid chunk size")?;
        p+=e+2;
        if size==0{
            let mut trailers=0;
            loop{let Some(e)=b[p..].windows(2).position(|w|w==b"\r\n")else{return if b.len()-p>512{Err("Chunk trailer too long")}else{Ok(None)};};
                if e==0{return Ok(Some((total,p+2)));}
                trailers+=e+2;if trailers>512||!b[p..p+e].contains(&b':'){return Err("Invalid chunk trailer");}p+=e+2;
            }
        }
        total+=size;if total>MAX_BODY{return Err("Body exceeds 4 MiB");}
        if p+size+2>b.len(){return Ok(None);}
        if &b[p+size..p+size+2]!=b"\r\n"{return Err("Invalid chunk terminator");}p+=size+2;
    }
}
// Like complete(), but also reports wire bytes consumed, whether the
// connection may be reused, and the coalesced next-response bytes, which are
// relocated to b[len..len+left] (the decoded body may be longer than the
// wire body, so they cannot stay at b[consumed..used]). If they do not fit
// after the body, left is 0 and reuse is refused. A peer FIN forbids reuse.
pub fn complete_reuse(b:&mut[u8],used:usize,fin:bool)->Result<Option<(usize,u8,usize,usize,bool)>,&'static str>{
    if used>b.len(){return Err("Response exceeds buffer");}
    let Some((start,fr,reusable,gzip))=header(&b[..used])?else{return if fin{Err("Incomplete HTTP header")}else{Ok(None)};};
    let count=used-start;
    let (wire,mode,consumed)=match fr{
        Frame::Length(len)=>{if count<len{return if fin{Err("Incomplete HTTP body")}else{Ok(None)};}b.copy_within(start..start+len,0);(len,0,start+len)},
        Frame::Close=>{if count>MAX_BODY{return Err("Body exceeds 4 MiB");}if !fin{return Ok(None);}b.copy_within(start..used,0);(count,1,used)},
        Frame::Chunked=>{let Some((total,consumed))=chunks(&b[start..used])?else{return if fin{Err("Incomplete chunked body")}else{Ok(None)};};
            let mut p=start;let mut dst=0;
            loop{let e=b[p..used].windows(2).position(|w|w==b"\r\n").ok_or("Invalid chunk")?;
                let size=number(b[p..p+e].split(|x|*x==b';').next().unwrap_or(&[]),16).ok_or("Invalid chunk size")?;p+=e+2;if size==0{break;}
                b.copy_within(p..p+size,dst);dst+=size;p+=size+2;
            }(total,2,start+consumed)
        }
    };
    // Wire body is compacted at b[..wire]; next-response bytes still sit at
    // b[consumed..used]. Decode before relocating them: the decoded body
    // would otherwise overwrite them, and they would overwrite the wire body.
    let decoded=if gzip{Some(gunzip(&b[..wire])?)}else{None};
    let len=decoded.as_ref().map_or(wire,|v|v.len());
    if len>b.len(){return Err("Decoded body exceeds buffer");}
    let left=used-consumed;
    let fits=len.checked_add(left).is_some_and(|n|n<=b.len());
    if fits&&left>0{b.copy_within(consumed..used,len);}
    if let Some(v)=decoded{
        crate::serial::metric("H5K: HTTP_GZIP_WIRE_BYTES=",wire as u64);
        crate::serial::metric("H5K: HTTP_GZIP_DECODED_BYTES=",len as u64);
        crate::serial::line("H5K: HTTP_GZIP_OK");
        b[..len].copy_from_slice(&v);
    }
    Ok(Some((len,mode,consumed,if fits{left}else{0},reusable&&!fin&&fits)))
}
// Stage 4 streaming parse: decode the body bytes received so far from a
// possibly-incomplete response, without mutating the wire buffer. Returns
// None until the header is complete and valid. The result is a preview
// for first paint / subresource discovery only: complete_reuse() remains
// the sole authority on framing, gzip CRC and final length, and a
// preview must never be saved, executed or treated as the document.
pub fn partial_body(b:&[u8],used:usize)->Option<alloc::vec::Vec<u8>>{
    if used>b.len(){return None;}
    let (start,fr,_,gzip)=header(&b[..used]).ok()??;
    let wire=&b[start..used];
    let raw:alloc::vec::Vec<u8>=match fr{
        Frame::Length(len)=>wire[..wire.len().min(len)].to_vec(),
        Frame::Close=>wire.to_vec(),
        Frame::Chunked=>{
            let mut out=alloc::vec::Vec::new();let mut p=0usize;
            loop{
                let Some(e)=wire[p..].windows(2).position(|w|w==b"\r\n")else{break;};
                if e>128{break;}
                let Some(size)=number(wire[p..p+e].split(|x|*x==b';').next().unwrap_or(&[]),16)else{break;};
                p+=e+2;
                if size==0{break;}
                let take=wire.len().saturating_sub(p).min(size);
                out.extend_from_slice(&wire[p..p+take]);
                if take<size||out.len()>MAX_BODY{break;}
                p+=size;
                if wire.get(p..p+2)!=Some(b"\r\n".as_slice()){break;}
                p+=2;
            }
            out
        }
    };
    if raw.len()>MAX_BODY{return None;}
    if gzip{Some(gunzip_partial(&raw))}else{Some(raw)}
}
// Tolerant gzip for streaming preview: complete members decode fully,
// a truncated final member decodes as far as its DEFLATE stream allows.
// No CRC/length verification here (complete_reuse does that at the end).
fn gunzip_partial(b:&[u8])->alloc::vec::Vec<u8>{
    let mut out=alloc::vec::Vec::new();let mut at=0usize;
    while at<b.len()&&out.len()<MAX_BODY{
        let h=&b[at..];
        if h.len()<10||h[0]!=0x1f||h[1]!=0x8b||h[2]!=8||h[3]&0xe0!=0{break;}
        let flag=h[3];let mut p=10usize;let mut bad=false;
        if flag&4!=0{match h.get(p..p+2){Some(x)=>{p+=2+u16::from_le_bytes(x.try_into().unwrap())as usize;},None=>bad=true}}
        if !bad{for bit in [8u8,16]{if flag&bit!=0{match h[p.min(h.len())..].iter().position(|v|*v==0){Some(e)=>p+=e+1,None=>bad=true}}}}
        if flag&2!=0{p+=2;}
        if bad||p>h.len(){break;}
        match crate::hi5archive::inflate_prefix(&h[p..],MAX_BODY-out.len()){
            Ok((data,used))=>{
                out.extend_from_slice(&data);
                // Skip trailer; stop if it has not arrived yet.
                if p+used+8>h.len(){break;}
                at+=p+used+8;
            },
            Err(_)=>{
                out.extend_from_slice(&crate::hi5archive::inflate_partial(&h[p..],MAX_BODY-out.len()));
                break;
            }
        }
    }
    out
}
pub fn complete(b:&mut[u8],used:usize,fin:bool)->Result<Option<(usize,u8)>,&'static str>{
    match complete_reuse(b,used,fin)?{
        Some((len,mode,consumed,_,_))=>if consumed!=used{Err("Unexpected trailing bytes")}else{Ok(Some((len,mode)))},
        None=>Ok(None),
    }
}
// Text-only HTML preview. No script execution, remote resources, CSS, forms or navigation.
// Strip tags and script/style/head regions; preserve simple block boundaries and basic entities.
pub fn preview(src:&[u8],out:&mut[u8])->usize{
    let mut i=0;let mut n=0;let mut skip=0u8;
    while i<src.len()&&n<out.len(){
        let c=src[i];
        if c==b'<'{
            let Some(e)=src[i..].iter().position(|b|*b==b'>')else{break;};
            let raw=trim(&src[i+1..i+e]);let close=raw.first()==Some(&b'/');let t=if close{trim(&raw[1..])}else{raw};
            let tag=t.split(|b|b.is_ascii_whitespace()||*b==b'/').next().unwrap_or(&[]);
            let group=if tag.eq_ignore_ascii_case(b"script"){1}else if tag.eq_ignore_ascii_case(b"style"){2}else if tag.eq_ignore_ascii_case(b"head"){3}else{0};
            if skip!=0{if close&&group==skip{skip=0;}}else if group!=0&&!close{skip=group;}else if [b"p".as_slice(),b"h1",b"h2",b"h3",b"br",b"div",b"li"].iter().any(|a|tag.eq_ignore_ascii_case(a)){if n>0&&out[n-1]!=b'\n'{out[n]=b'\n';n+=1;}}
            i+=e+1;continue;
        }
        if skip!=0{i+=1;continue;}
        if c==b'&'{let mut found=false;for (s,v) in [(b"&amp;".as_slice(),b'&'),(b"&lt;",b'<'),(b"&gt;",b'>'),(b"&quot;",b'"'),(b"&#39;",b'\''),(b"&nbsp;",b' ')]{if src[i..].starts_with(s){out[n]=v;n+=1;i+=s.len();found=true;break;}}if found{continue;}}
        if c.is_ascii_whitespace(){if n>0&&out[n-1]!=b' '&&out[n-1]!=b'\n'{out[n]=b' ';n+=1;}}
        else if (32..127).contains(&c){out[n]=c;n+=1;}i+=1;
    }n
}
fn reuse_test()->bool{
    fn check(src:&[u8],fin:bool,want:Option<(usize,u8,usize,usize,bool)>,payload:&[u8],rest:&[u8])->bool{
        let mut b=[0;512];b[..src.len()].copy_from_slice(src);
        match complete_reuse(&mut b,src.len(),fin){Ok(got)=>got==want&&&b[..payload.len()]==payload&&want.map_or(true,|w|&b[w.0..w.0+w.3]==rest),Err(_)=>false}
    }
    let next=b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nxy";
    let mut joined=[0;512];let first=b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc";
    joined[..first.len()].copy_from_slice(first);joined[first.len()..first.len()+next.len()].copy_from_slice(next);
    check(&joined[..first.len()+next.len()],false,Some((3,0,first.len(),next.len(),true)),b"abc",next)&&
    check(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc",false,Some((3,0,60,0,false)),b"abc",b"")&&
    check(b"HTTP/1.0 200 OK\r\nContent-Length: 3\r\n\r\nabc",false,Some((3,0,41,0,false)),b"abc",b"")&&
    check(b"HTTP/1.0 200 OK\r\nContent-Length: 3\r\nConnection: keep-alive\r\n\r\nabc",false,Some((3,0,65,0,true)),b"abc",b"")&&
    check(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n0\r\nX-T: 1\r\n\r\nNEXT",false,Some((2,2,67,4,true)),b"ab",b"NEXT")&&
    check(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc",true,Some((3,0,41,0,false)),b"abc",b"")&&
    check(b"HTTP/1.1 200 OK\r\n\r\nabc",true,Some((3,1,22,0,false)),b"abc",b"")
}
// Vectors generated with Python zlib (raw DEFLATE in RFC 1952 framing) at
// levels 0/1/6/9; the 239-byte vector is a dynamic-Huffman stream.
fn gzip_test()->bool{
    const SMALL:&[u8]=b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\xff\xcb\x48\xcd\xc9\xc9\x57\x48\xaf\xca\x2c\x50\x28\xcf\x2f\xca\x49\xe1\x02\x00\x3e\x56\x00\xe8\x11\x00\x00\x00";
    const STORED:&[u8]=b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\xff\x01\x15\x00\xea\xff\x73\x74\x6f\x72\x65\x64\x20\x62\x6c\x6f\x63\x6b\x20\x70\x61\x79\x6c\x6f\x61\x64\x21\x97\x84\x83\xc2\x15\x00\x00\x00";
    const NAMED:&[u8]=b"\x1f\x8b\x08\x1e\x00\x00\x00\x00\x00\xff\x04\x00\x01\x02\x03\x04\x70\x61\x67\x65\x2e\x68\x74\x6d\x6c\x00\x68\x69\x35\x00\x9f\x55\xcb\x4b\xcc\x4d\x4d\x51\xc8\x4d\xcd\x4d\x4a\x2d\x02\x00\xac\xb7\x3b\x43\x0c\x00\x00\x00";
    const FIRST:&[u8]=b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\xff\x4b\xcb\x2c\x2a\x2e\xd1\x05\x00\x41\x06\x40\x62\x06\x00\x00\x00";
    const SECOND:&[u8]=b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\xff\x2b\x4e\x4d\xce\xcf\x4b\x01\x00\x69\x11\x1f\xb6\x06\x00\x00\x00";
    const DYNAMIC:&[u8]=b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\xff\x75\x52\x4b\x12\xc2\x20\x0c\xdd\x7b\x0a\x2e\xe1\x85\x6c\x63\xcb\xa8\x50\x81\x4e\xd5\xd3\x3b\x79\xa1\x24\xad\x75\x01\x0c\x49\xde\x27\x81\x5c\xde\x77\x72\xcf\xd9\x77\x37\x57\x46\x72\xb9\x4b\x7e\x2a\x6e\xf4\xe7\x4b\x8a\x4b\xa6\xe4\xae\xf1\x85\xc5\xf7\xb0\xe6\x05\x90\x01\xae\xa1\x3c\x11\xf5\x35\xd1\xc7\x6e\x7e\x50\x28\x2e\x51\xe8\x29\xf9\x30\x80\x9c\x97\x14\xac\xa4\x02\x6a\xe5\x70\x80\x10\x92\x95\xf8\x57\x45\x69\xb9\x2e\x50\x59\x62\x32\xaa\xc6\x3d\x33\x6e\x9c\x2b\x74\xf8\xf8\xc9\x96\x4a\x19\x13\x22\x23\x46\x65\x57\x90\xdc\x51\x80\xed\x9f\x66\x55\x5b\xad\xd9\xe1\xec\xc9\x24\x67\xf0\xd2\x70\x63\xde\xea\x98\xc1\x98\x57\x03\x82\x53\x86\x46\x27\xbd\xd7\x35\x45\xcd\x20\x18\x20\x25\x73\xd0\x16\xa1\x88\xb4\xf5\xb8\x79\x1b\xf3\x89\x9a\x51\x09\xd6\xd9\xa3\xc5\x8a\xd1\xcf\xb4\x8a\x1f\x3a\x3b\x78\x76\x75\x02\x63\xdc\x39\x87\xf8\x44\xe0\x90\x47\xc7\xa0\xd6\x84\x74\xd7\x5d\x75\x73\xfa\x02\xc0\xa1\x12\x9c\x13\x03\x00\x00";
    fn response(head:&[u8],body:&[u8],rest:&[u8])->alloc::vec::Vec<u8>{let mut v=head.to_vec();v.extend_from_slice(body);v.extend_from_slice(rest);v}
    fn check(src:&[u8],fin:bool,want:Result<Option<(usize,u8,usize,usize,bool)>,&'static str>,payload:&[u8],rest:&[u8])->bool{
        let mut b=alloc::vec![0;src.len()+1024];b[..src.len()].copy_from_slice(src);
        match complete_reuse(&mut b,src.len(),fin){Ok(got)=>want==Ok(got)&&&b[..payload.len()]==payload&&want.ok().flatten().map_or(true,|w|&b[w.0..w.0+w.3]==rest),Err(e)=>want==Err(e)}
    }
    let next=b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nxy";
    let length=alloc::format!("HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",SMALL.len());
    let joined=response(length.as_bytes(),SMALL,next);
    // Decoded body (17) is shorter than the wire body here; DYNAMIC below
    // covers decoded longer than wire with coalesced next-response bytes.
    let dynamic=alloc::format!("HTTP/1.1 200 OK\r\nContent-Encoding: x-gzip\r\nContent-Length: {}\r\n\r\n",DYNAMIC.len());
    let dynamic=response(dynamic.as_bytes(),DYNAMIC,next);
    let mut dynamic_ok=false;
    {let mut b=alloc::vec![0;dynamic.len()+1024];b[..dynamic.len()].copy_from_slice(&dynamic);
     if let Ok(Some((len,0,consumed,left,true)))=complete_reuse(&mut b,dynamic.len(),false){
        dynamic_ok=len==787&&consumed==dynamic.len()-next.len()&&left==next.len()
            &&crate::hi5archive::crc(&b[..len])==0x9c12a1c0&&&b[len..len+left]==next;}}
    let chunked=response(b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nTransfer-Encoding: chunked\r\n\r\n25\r\n",SMALL,b"\r\n0\r\n\r\n");
    let close=response(b"HTTP/1.0 200 OK\r\nContent-Encoding: GZIP\r\n\r\n",STORED,b"");
    let multi=response(alloc::format!("HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",FIRST.len()+SECOND.len()).as_bytes(),&[FIRST,SECOND].concat(),b"");
    let named=response(alloc::format!("HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",NAMED.len()).as_bytes(),NAMED,b"");
    let mut corrupt=SMALL.to_vec();let n=corrupt.len();corrupt[n-8]^=0xff;
    let corrupt=response(length.as_bytes(),&corrupt,b"");
    let truncated=response(alloc::format!("HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",SMALL.len()-4).as_bytes(),&SMALL[..SMALL.len()-4],b"");
    let mut reserved=SMALL.to_vec();reserved[3]|=0x20;
    let reserved=response(length.as_bytes(),&reserved,b"");
    // 65 members of 64 KiB zeros expand past the 4 MiB cap from ~6 KiB wire.
    const ZEROS:&[u8]=b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\xff\xed\xc1\x01\x01\x00\x00\x00\x80\x90\xfe\xaf\xee\x08\x0a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x6a\xeb\x8e\x97\xd7\x00\x00\x01\x00";
    let bomb=response(alloc::format!("HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",ZEROS.len()*65).as_bytes(),&ZEROS.repeat(65),b"");
    check(&joined,false,Ok(Some((17,0,joined.len()-next.len(),next.len(),true))),b"hello gzip world\n",next)&&
    dynamic_ok&&
    check(&chunked,false,Ok(Some((17,2,chunked.len(),0,true))),b"hello gzip world\n",b"")&&
    check(&close,true,Ok(Some((21,1,close.len(),0,false))),b"stored block payload!",b"")&&
    check(&multi,false,Ok(Some((12,0,multi.len(),0,true))),b"first-second",b"")&&
    check(&named,false,Ok(Some((12,0,named.len(),0,true))),b"named member",b"")&&
    check(&corrupt,false,Err("Gzip CRC/length mismatch"),b"",b"")&&
    check(&truncated,false,Err("Truncated gzip trailer"),b"",b"")&&
    check(&reserved,false,Err("Reserved gzip flag"),b"",b"")&&
    check(&bomb,false,Err("Invalid gzip data or over 4 MiB"),b"",b"")&&
    check(b"HTTP/1.1 200 OK\r\nContent-Encoding: br\r\nContent-Length: 3\r\n\r\nabc",false,Err("Compressed response unsupported"),b"",b"")&&
    check(b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip, br\r\nContent-Length: 3\r\n\r\nabc",false,Err("Compressed response unsupported"),b"",b"")&&
    check(b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Encoding: gzip\r\nContent-Length: 3\r\n\r\nabc",false,Err("Duplicate Content-Encoding"),b"",b"")&&
    {let full=response(length.as_bytes(),SMALL,b"");
     partial_body(&full,full.len()-10).is_some_and(|v|v.len()<=17)
     &&partial_body(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\nhello",44).is_some_and(|v|v==b"hello")
     &&partial_body(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n5\r\n wor",64).is_some_and(|v|v==b"hello wor")
     &&partial_body(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n",36).is_none()
     &&{let part=partial_body(&dynamic,dynamic.len()/2).unwrap_or_default();
         !part.is_empty()&&part.len()<787}}&&
    check(b"HTTP/1.1 200 OK\r\nContent-Encoding: identity\r\nContent-Length: 3\r\n\r\nabc",false,Ok(Some((3,0,69,0,true))),b"abc",b"")
}
pub fn self_test()->bool{
    fn test(src:&[u8],fin:bool,want:Result<Option<(usize,u8)>,&'static str>,payload:&[u8])->bool{
        let mut b=[0;512];b[..src.len()].copy_from_slice(src);let got=complete(&mut b,src.len(),fin);got==want&&(payload.is_empty()||&b[..payload.len()]==payload)
    }
    let c=b"HTTP/1.0 200 OK\r\n\r\nabc";
    let k=b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n1\r\nc\r\n0\r\n\r\n";
    let mut text=[0;64];let n=preview(b"<html><head><title>hidden</title></head><body><h1>Hello</h1><p>A &amp; B</p><script>bad()</script></body></html>",&mut text);
    test(b"HTTP/1.0 200 OK\r\nContent-Length: 3\r\n\r\nabc",false,Ok(Some((3,0))),b"abc")&&
    test(c,false,Ok(None),b"")&&test(c,true,Ok(Some((3,1))),b"abc")&&
    test(k,false,Ok(Some((3,2))),b"abc")&&test(&k[..k.len()-1],false,Ok(None),b"")&&
    test(&k[..k.len()-1],true,Err("Incomplete chunked body"),b"")&&
    test(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 2\r\n\r\n",false,Err("Conflicting HTTP body framing"),b"")&&
    reuse_test()&&
    &text[..n]==b"Hello\nA & B\n"&&{let ok=document_metadata_test()&&download_test();crate::serial::line(if ok{"H5K: HTTP_DOCUMENT_METADATA_OK"}else{"H5K: HTTP_DOCUMENT_METADATA_FAILED"});ok}&&
    {let ok=gzip_test();crate::serial::line(if ok{"H5K: HTTP_GZIP_SELFTEST_OK"}else{"H5K: HTTP_GZIP_SELFTEST_FAILED"});ok}
}

// Bounded navigation: HTTP only. Never reinterpret HTTPS as plaintext.
pub const URL_CAP:usize=2048;
pub fn resolve_url(base:&[u8],href:&[u8],out:&mut[u8])->Option<usize>{
    let href=trim(href);if href.is_empty()||href[0]==b'#'||href.iter().any(|b|!(33..127).contains(b)||matches!(*b,b'<'|b'>'|b'"'|b'\''|b'\\')){return None;}
    let href=href.split(|b|*b==b'#').next()?;if href.is_empty(){return None;}
    let (scheme,origin)=if let Some(v)=base.strip_prefix(b"https://"){(b"https:".as_slice(),v)}else{(b"http:".as_slice(),base.strip_prefix(b"http://")?)};let end=origin.iter().position(|b|matches!(*b,b'/'|b'?')).unwrap_or(origin.len())+scheme.len()+2;
    let prefix=if href.starts_with(b"http://")||href.starts_with(b"https://"){b"".as_slice()}else if href.starts_with(b"//"){scheme}else if href.split(|b|*b==b'/').next()?.contains(&b':'){return None;}else if href[0]==b'/'{&base[..end]}else if href[0]==b'?'{base.split(|b|*b==b'?').next()?}else{let path=base.split(|b|*b==b'?').next()?;if path.len()==end{let n=base.len().checked_add(1)?.checked_add(href.len())?;if n>out.len(){return None;}out[..base.len()].copy_from_slice(base);out[base.len()]=b'/';out[base.len()+1..n].copy_from_slice(href);return Some(n);}let slash=path.iter().rposition(|b|*b==b'/')?;&path[..slash+1]};
    let n=prefix.len().checked_add(href.len())?;if n>out.len(){return None;}out[..prefix.len()].copy_from_slice(prefix);out[prefix.len()..n].copy_from_slice(href);Some(n)
}
pub fn redirect(b:&[u8])->Result<Option<&[u8]>,&'static str>{
    let Some(end)=b.windows(4).position(|w|w==b"\r\n\r\n")else{return Ok(None);};if end>HEADER_LIMIT{return Err("HTTP header too large");}
    let mut lines=b[..end].split(|x|*x==10);let status=lines.next().ok_or("Missing HTTP status")?;
    if ![b"301".as_slice(),b"302",b"303",b"307",b"308"].iter().any(|v|status.get(9..12)==Some(*v)){return Ok(None);}
    let mut loc=None;for line in lines{let Some(i)=line.iter().position(|b|*b==b':')else{return Err("Invalid redirect header");};if line[..i].eq_ignore_ascii_case(b"location"){if loc.is_some(){return Err("Duplicate redirect Location");}loc=Some(trim(line[i+1..].strip_suffix(b"\r").unwrap_or(&line[i+1..])));}}
    loc.map(Some).ok_or("Redirect missing Location")
}
#[derive(Clone,Copy)]pub struct Link{pub url:[u8;URL_CAP],pub len:usize}
pub const EMPTY_LINK:Link=Link{url:[0;URL_CAP],len:0};
pub fn links(src:&[u8],base:&[u8],out:&mut[Link;8])->usize{
    out.fill(EMPTY_LINK);let mut at=0;let mut n=0;let mut skip=0;
    while at<src.len()&&n<out.len(){let Some(rel)=src[at..].iter().position(|b|*b==b'<')else{break;};at+=rel+1;let Some(e)=src[at..].iter().position(|b|*b==b'>')else{break;};let raw=trim(&src[at..at+e]);at+=e+1;
        let name=raw.split(|b|b.is_ascii_whitespace()).next().unwrap_or(&[]);if name.eq_ignore_ascii_case(b"script"){skip=1;continue;}if name.eq_ignore_ascii_case(b"style"){skip=2;continue;}if skip!=0{if skip==1&&name.eq_ignore_ascii_case(b"/script")||skip==2&&name.eq_ignore_ascii_case(b"/style"){skip=0;}continue;}if !name.eq_ignore_ascii_case(b"a"){continue;}
        let mut attrs=&raw[name.len()..];while !attrs.is_empty(){attrs=trim(attrs);if attrs.is_empty(){break;}let k=attrs.iter().position(|b|b.is_ascii_whitespace()||*b==b'=').unwrap_or(attrs.len());if k==0{break;}let key=&attrs[..k];attrs=trim(&attrs[k..]);if attrs.first()!=Some(&b'='){continue;}attrs=trim(&attrs[1..]);if attrs.is_empty(){break;}let q=attrs[0];let (value,rest)=if q==b'"'||q==b'\''{let Some(e)=attrs[1..].iter().position(|b|*b==q)else{break;};(&attrs[1..1+e],&attrs[2+e..])}else{let e=attrs.iter().position(|b|b.is_ascii_whitespace()).unwrap_or(attrs.len());(&attrs[..e],&attrs[e..])};attrs=rest;if key.eq_ignore_ascii_case(b"href"){let mut url=[0;URL_CAP];if let Some(len)=resolve_url(base,value,&mut url){if !out[..n].iter().any(|v|v.url[..v.len]==url[..len]){out[n]=Link{url,len};n+=1;}}break;}
        }
    }n
}
pub fn navigation_test()->bool{let mut a=[0;URL_CAP];let mut long=[b'a';2000];long[0]=b'/';if !resolve_url(b"https://example.test/",&long,&mut a).is_some_and(|n|n==2020&&a[20..n]==long){return false;}let base=b"http://example.test/dir/index.html";let mut l=[EMPTY_LINK;8];resolve_url(base,b"/setup.exe",&mut a).is_some_and(|n|&a[..n]==b"http://example.test/setup.exe")&&resolve_url(base,b"https://example.test/setup.exe",&mut a).is_some_and(|n|&a[..n]==b"https://example.test/setup.exe")&&resolve_url(b"https://example.test/a",b"//example.test/b",&mut a).is_some_and(|n|&a[..n]==b"https://example.test/b")&&resolve_url(base,b"other.msi",&mut a).is_some_and(|n|&a[..n]==b"http://example.test/dir/other.msi")&&redirect(b"HTTP/1.1 302 Found\r\nLocation: /setup.exe\r\n\r\n")==Ok(Some(b"/setup.exe".as_slice()))&&{let mut r=b"HTTP/1.1 302 Found\r\nLocation: /sorry/index?continue=x\r\n".to_vec();for _ in 0..40{r.extend_from_slice(b"Set-Cookie: pad=0123456789abcdef0123456789abcdef0123456789abcdef; Path=/; Secure\r\n");}r.extend_from_slice(b"Content-Length: 0\r\n\r\n");r.len()>2048&&redirect(&r[..2048])==Ok(None)&&redirect(&r)==Ok(Some(b"/sorry/index?continue=x".as_slice()))}&&links(b"<a href='/setup.exe'>EXE</a><a href=\"other.msi\">MSI</a><script><a href='/bad'></script>",base,&mut l)==2}

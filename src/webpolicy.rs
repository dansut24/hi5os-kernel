//! Stage 10 security policy: CSP, mixed content, CORS and site
//! computation. Pure and bounded; enforcement points live in
//! webpage.rs (scripts/styles/images/media/connect/worker/form/base),
//! net.rs (CORS preflight/response, cookie sending context) and
//! cookies.rs (SameSite storage). No report-only enforcement: a
//! Content-Security-Policy-Report-Only header is never parsed here,
//! matching spec. Residual gaps are documented in
//! docs/HI5BROWSER-BBC-FIX.md (stage 10 section): no frame-ancestors
//! (no frames), no sandbox directive, no trusted-types, hash sources
//! cover sha256 only, public-suffix list is the cookies.rs denylist
//! plus the two-label rule.
use alloc::{string::{String,ToString},vec::Vec};

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Dest{Script,Style,Img,Font,Media,Connect,Worker,Frame,Object,Form,Base,Manifest}

fn lower(b:&[u8])->String{String::from_utf8_lossy(b).to_ascii_lowercase()}
fn trim(b:&[u8])->&[u8]{let mut a=0;let mut z=b.len();while a<z&&(b[a]==b' '||b[a]==b'\t'||b[a]==b'\r'||b[a]==b'\n'){a+=1;}while z>a&&(b[z-1]==b' '||b[z-1]==b'\t'||b[z-1]==b'\r'||b[z-1]==b'\n'){z-=1;}&b[a..z]}

/// Split an absolute URL into (scheme, host, port, path). Host is
/// lower-cased; port is the explicit port or the scheme default.
pub fn split_url(url:&[u8])->Option<(String,String,u16,String)>{
    let text=String::from_utf8_lossy(url);
    let (scheme,rest)=text.split_once("://")?;
    let scheme=scheme.to_ascii_lowercase();
    if scheme.is_empty()||!scheme.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'+'|b'-'|b'.')){return None;}
    let end=rest.find(|c|matches!(c,'/'|'?'|'#')).unwrap_or(rest.len());
    let authority=&rest[..end];
    let authority=authority.rsplit('@').next().unwrap_or(authority);
    let (host,port)=match authority.rsplit_once(':'){
        Some((h,p)) if !p.is_empty()&&p.bytes().all(|c|c.is_ascii_digit())=>(h,p.parse::<u16>().ok()?),
        _=>(authority,match scheme.as_str(){"https"|"wss"=>443,"http"|"ws"=>80,"ftp"=>21,_=>0}),
    };
    if host.is_empty(){return None;}
    let path=if end<rest.len()&&rest.as_bytes()[end]==b'/'{rest[end..].split(['?','#']).next().unwrap_or("/").to_string()}else{String::from("/")};
    Some((scheme,host.to_ascii_lowercase(),port,path))
}
pub fn origin_of(url:&[u8])->Option<String>{
    let (scheme,host,port,_)=split_url(url)?;
    let default=match scheme.as_str(){"https"|"wss"=>443,"http"|"ws"=>80,_=>0};
    Some(if port==default||port==0{alloc::format!("{}://{}",scheme,host)}else{alloc::format!("{}://{}:{}",scheme,host,port)})
}
pub fn same_origin(a:&[u8],b:&[u8])->bool{
    match (split_url(a),split_url(b)){
        (Some((sa,ha,pa,_)),Some((sb,hb,pb,_)))=>sa==sb&&ha==hb&&pa==pb,
        _=>false,
    }
}
const PSL_DENY:&[&str]=&["co.uk","org.uk","ac.uk","gov.uk","com.au","net.au","co.nz","co.jp","com.br","co.in","com.cn","co.za","com.mx","co.kr","com.tr","com.pl","co.il","com.sg","com.hk","com.tw","com.ar","com.co","github.io","appspot.com","s3.amazonaws.com"];
/// Registrable-domain approximation: last two labels, or three when
/// the last two are a known public suffix. IP literals are their own
/// site. This is the SameSite "site" unit.
pub fn site_of(host:&str)->String{
    let host=host.to_ascii_lowercase();
    if host.bytes().all(|c|c.is_ascii_digit()||c==b'.'){return host;}
    let labels:Vec<&str>=host.split('.').filter(|l|!l.is_empty()).collect();
    if labels.len()<=2{return host;}
    let last2=alloc::format!("{}.{}",labels[labels.len()-2],labels[labels.len()-1]);
    if PSL_DENY.contains(&last2.as_str())&&labels.len()>=3{
        alloc::format!("{}.{}",labels[labels.len()-3],last2)
    }else{last2}
}
pub fn same_site(a_url:&[u8],b_url:&[u8])->bool{
    match (split_url(a_url),split_url(b_url)){
        (Some((sa,ha,_,_)),Some((sb,hb,_,_)))=>{
            // Schemeful same-site: scheme must match (http/https are
            // different sites), registrable domain must match.
            let norm=|s:&str|match s{"ws"=>"http","wss"=>"https",other=>other}.to_string();
            norm(&sa)==norm(&sb)&&site_of(&ha)==site_of(&hb)
        }
        _=>false,
    }
}

#[derive(Clone,Default)]
pub struct Policy{
    directives:Vec<(String,Vec<String>)>,
    pub upgrade_insecure:bool,
    pub block_mixed:bool,
}
impl Policy{
    pub fn is_empty(&self)->bool{self.directives.is_empty()&&!self.upgrade_insecure&&!self.block_mixed}
    /// Parse one CSP header value / meta content. Bounded: at most 32
    /// directives, 64 sources each, 8 KiB total. Unknown directives
    /// are kept (they may be fallback targets) but never match.
    pub fn parse(value:&[u8])->Option<Policy>{
        if value.len()>8192{return None;}
        let mut policy=Policy::default();
        for part in value.split(|b|*b==b';'){
            let part=trim(part);if part.is_empty(){continue;}
            let mut tokens=part.split(|b|b.is_ascii_whitespace()).filter(|t|!t.is_empty());
            let Some(name)=tokens.next()else{continue;};
            let name=lower(name);
            if !name.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'){continue;}
            match name.as_str(){
                "upgrade-insecure-requests"=>{policy.upgrade_insecure=true;continue;}
                "block-all-mixed-content"=>{policy.block_mixed=true;continue;}
                "report-uri"|"report-to"=>continue,
                _=>{}
            }
            if policy.directives.len()>=32{break;}
            if policy.directives.iter().any(|(n,_)|*n==name){continue;} // first wins
            let sources:Vec<String>=tokens.take(64).map(|t|String::from_utf8_lossy(t).to_string()).collect();
            policy.directives.push((name,sources));
        }
        if policy.is_empty(){None}else{Some(policy)}
    }
    fn sources(&self,dest:Dest)->Option<&Vec<String>>{
        let chain:&[&str]=match dest{
            Dest::Script=>&["script-src-elem","script-src","default-src"],
            Dest::Style=>&["style-src-elem","style-src","default-src"],
            Dest::Img=>&["img-src","default-src"],
            Dest::Font=>&["font-src","default-src"],
            Dest::Media=>&["media-src","default-src"],
            Dest::Connect=>&["connect-src","default-src"],
            Dest::Worker=>&["worker-src","child-src","script-src","default-src"],
            Dest::Frame=>&["frame-src","child-src","default-src"],
            Dest::Object=>&["object-src","default-src"],
            Dest::Manifest=>&["manifest-src","default-src"],
            Dest::Form=>&["form-action"],
            Dest::Base=>&["base-uri"],
        };
        for name in chain{
            if let Some((_,sources))=self.directives.iter().find(|(n,_)|n==name){return Some(sources);}
        }
        None
    }
    fn script_sources(&self)->Option<&Vec<String>>{self.sources(Dest::Script)}
    /// 'unsafe-eval' gate for eval()/Function()/setTimeout(string).
    pub fn allows_eval(&self)->bool{
        match self.script_sources(){
            None=>true,
            Some(s)=>s.iter().any(|v|v.eq_ignore_ascii_case("'unsafe-eval'")),
        }
    }
    /// Inline script/style element. `nonce` is the element's nonce
    /// attribute; `hash_b64` is base64(sha256(content)) without the
    /// 'sha256-' prefix. Per spec, 'unsafe-inline' is ignored when a
    /// nonce or hash source is present in the list.
    pub fn allows_inline(&self,dest:Dest,nonce:Option<&[u8]>,hash_b64:Option<&str>)->bool{
        let Some(sources)=self.sources(dest)else{return true;};
        let mut unsafe_inline=false;let mut has_nonce_or_hash=false;
        for source in sources{
            let s=source.as_str();
            if s.eq_ignore_ascii_case("'unsafe-inline'"){unsafe_inline=true;continue;}
            if let Some(want)=s.strip_prefix("'nonce-").and_then(|v|v.strip_suffix('\'')){
                has_nonce_or_hash=true;
                if nonce.is_some_and(|n|n==want.as_bytes()){return true;}
            }
            if let Some(want)=s.strip_prefix("'sha256-").and_then(|v|v.strip_suffix('\'')){
                has_nonce_or_hash=true;
                if hash_b64.is_some_and(|h|h==want){return true;}
            }
        }
        unsafe_inline&&!has_nonce_or_hash
    }
    /// Inline event-handler / style attributes: only 'unsafe-inline'
    /// (or no directive) allows them; nonces/hashes do not apply.
    pub fn allows_inline_attr(&self,dest:Dest)->bool{
        let chain:&[&str]=match dest{
            Dest::Script=>&["script-src-attr","script-src","default-src"],
            _=>&["style-src-attr","style-src","default-src"],
        };
        for name in chain{
            if let Some((_,sources))=self.directives.iter().find(|(n,_)|n==name){
                return sources.iter().any(|v|v.eq_ignore_ascii_case("'unsafe-inline'"));
            }
        }
        true
    }
    /// External resource load. `page` is the document URL (for 'self'
    /// and scheme-relative host sources); `nonce` applies to script
    /// and style elements carrying a nonce attribute.
    pub fn allows(&self,dest:Dest,page:&[u8],url:&[u8],nonce:Option<&[u8]>)->bool{
        let Some(sources)=self.sources(dest)else{return true;};
        if sources.len()==1&&sources[0].eq_ignore_ascii_case("'none'"){return false;}
        let strict_dynamic=dest==Dest::Script&&sources.iter().any(|v|v.eq_ignore_ascii_case("'strict-dynamic'"));
        for source in sources{
            let s=source.as_str();
            if s.starts_with('\''){
                if s.eq_ignore_ascii_case("'self'"){
                    if !strict_dynamic&&self_match(page,url){return true;}
                }else if let Some(want)=s.strip_prefix("'nonce-").and_then(|v|v.strip_suffix('\'')){
                    if nonce.is_some_and(|n|n==want.as_bytes()){return true;}
                }
                continue;
            }
            if strict_dynamic{continue;} // host allowlist ignored under strict-dynamic
            if source_match(s,page,url){return true;}
        }
        false
    }
}
fn self_match(page:&[u8],url:&[u8])->bool{
    if same_origin(page,url){return true;}
    // 'self' also matches the https upgrade of an http page origin.
    match (split_url(page),split_url(url)){
        (Some((ps,ph,pp,_)),Some((us,uh,up,_)))=>{
            ph==uh&&((ps=="http"&&us=="https"&&(pp==80||pp==up))||(ps=="ws"&&us=="wss"))
        }
        _=>false,
    }
}
fn source_match(source:&str,page:&[u8],url:&[u8])->bool{
    // data:/blob:/filesystem: URLs match only an explicit scheme source.
    let url_text=String::from_utf8_lossy(url);
    for scheme in ["data:","blob:","filesystem:","about:"]{
        if url_text.to_ascii_lowercase().starts_with(scheme){
            return source.eq_ignore_ascii_case(scheme);
        }
    }
    let Some((uscheme,uhost,uport,upath))=split_url(url)else{return false;};
    if source=="*"{
        return matches!(uscheme.as_str(),"http"|"https"|"ws"|"wss");
    }
    // Scheme source: "https:" (a bare scheme followed by ':').
    if let Some(scheme)=source.strip_suffix(':'){
        if !scheme.contains('/')&&scheme.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'+'|b'-'|b'.')){
            let want=scheme.to_ascii_lowercase();
            return uscheme==want||(want=="http"&&uscheme=="https")||(want=="ws"&&uscheme=="wss");
        }
    }
    // Host source: [scheme://]host[:port][/path], host may be *.host.
    let (want_scheme,rest)=match source.split_once("://"){
        Some((s,r))=>(Some(s.to_ascii_lowercase()),r),
        None=>(None,source),
    };
    if let Some(want)=&want_scheme{
        if !(uscheme==*want||(want=="http"&&uscheme=="https")||(want=="ws"&&uscheme=="wss")){return false;}
    }else{
        // Scheme-less host source inherits the page scheme (https
        // upgrade of an http page also matches).
        if let Some((pscheme,_,_,_))=split_url(page){
            if !(uscheme==pscheme||(pscheme=="http"&&uscheme=="https")||(pscheme=="ws"&&uscheme=="wss")){return false;}
        }
    }
    let (authority,want_path)=match rest.find('/'){
        Some(i)=>(&rest[..i],Some(&rest[i..])),
        None=>(rest,None),
    };
    let (want_host,want_port)=match authority.rsplit_once(':'){
        Some((h,p)) if p=="*"=>(h,None),
        Some((h,p)) if !p.is_empty()&&p.bytes().all(|c|c.is_ascii_digit())=>(h,p.parse::<u16>().ok()),
        _=>(authority,None),
    };
    let want_host=want_host.to_ascii_lowercase();
    let host_ok=if let Some(suffix)=want_host.strip_prefix("*."){
        uhost.len()>suffix.len()+1&&uhost.ends_with(suffix)&&uhost.as_bytes()[uhost.len()-suffix.len()-1]==b'.'
    }else{uhost==want_host};
    if !host_ok{return false;}
    if let Some(port)=want_port{
        if uport!=port{return false;}
    }else if want_scheme.is_some()||authority.contains(':'){
        // Explicit scheme without port: default port only. (A bare
        // host source matches any port per CSP3 host-source rules
        // only when no port part is present at all; browsers match
        // the default port for scheme-ful sources.)
        let default=match uscheme.as_str(){"https"|"wss"=>443,"http"|"ws"=>80,_=>0};
        if uport!=default{return false;}
    }
    if let Some(path)=want_path{
        if path.ends_with('/'){
            if !upath.starts_with(path){return false;}
        }else if upath!=path{return false;}
    }
    true
}

/// All policies (header + meta) must allow the load.
pub fn allows_all(policies:&[Policy],dest:Dest,page:&[u8],url:&[u8],nonce:Option<&[u8]>)->bool{
    policies.iter().all(|p|p.allows(dest,page,url,nonce))
}
pub fn allows_inline_all(policies:&[Policy],dest:Dest,nonce:Option<&[u8]>,hash_b64:Option<&str>)->bool{
    policies.iter().all(|p|p.allows_inline(dest,nonce,hash_b64))
}
pub fn allows_eval_all(policies:&[Policy])->bool{policies.iter().all(|p|p.allows_eval())}

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Mixed{Allow,Block,Upgrade}
/// Mixed-content decision for a subresource/fetch/worker load.
/// https page + http/ws target: upgrade-insecure-requests upgrades
/// everything; block-all-mixed-content blocks everything; otherwise
/// passive content (img/media) auto-upgrades like Chrome, active
/// content (script/style/font/connect/worker/frame/object) blocks.
pub fn mixed_content(page:&[u8],url:&[u8],dest:Dest,policies:&[Policy])->Mixed{
    let page_secure=page.starts_with(b"https://")||page.starts_with(b"wss://");
    if !page_secure{return Mixed::Allow;}
    let insecure=url.starts_with(b"http://")||url.starts_with(b"ws://");
    if !insecure{return Mixed::Allow;}
    if policies.iter().any(|p|p.block_mixed){return Mixed::Block;}
    if policies.iter().any(|p|p.upgrade_insecure){return Mixed::Upgrade;}
    match dest{Dest::Img|Dest::Media=>Mixed::Upgrade,_=>Mixed::Block}
}
/// Rewrite http:// -> https:// (or ws:// -> wss://) in place.
pub fn upgraded(url:&[u8])->Option<Vec<u8>>{
    if let Some(rest)=url.strip_prefix(b"http://"){
        let mut out=Vec::from(&b"https://"[..]);out.extend_from_slice(rest);Some(out)
    }else if let Some(rest)=url.strip_prefix(b"ws://"){
        let mut out=Vec::from(&b"wss://"[..]);out.extend_from_slice(rest);Some(out)
    }else{None}
}

// ---- CORS ----
const SAFELISTED_HEADERS:&[&str]=&["accept","accept-language","content-language","content-type","range"];
const SAFELISTED_CONTENT_TYPES:&[&str]=&["application/x-www-form-urlencoded","multipart/form-data","text/plain"];
pub fn cors_simple(method:&[u8],headers:&[(Vec<u8>,Vec<u8>)])->bool{
    if ![b"GET".as_slice(),b"HEAD",b"POST"].iter().any(|m|method.eq_ignore_ascii_case(m)){return false;}
    for (name,value) in headers{
        let name=lower(name);
        if !SAFELISTED_HEADERS.contains(&name.as_str()){return false;}
        if name=="content-type"{
            let value=lower(value);
            let mime=value.split(';').next().unwrap_or("").trim();
            if !SAFELISTED_CONTENT_TYPES.contains(&mime){return false;}
        }
        if name=="range"{
            // Only a single byte range is safelisted.
            let value=String::from_utf8_lossy(value);
            if !value.starts_with("bytes=")||value.contains(','){return false;}
        }
    }
    true
}
fn header_value<'a>(headers:&'a [(Vec<u8>,Vec<u8>)],name:&str)->Option<&'a [u8]>{
    headers.iter().find(|(n,_)|n.eq_ignore_ascii_case(name.as_bytes())).map(|(_,v)|trim(v))
}
fn acao_allows(headers:&[(Vec<u8>,Vec<u8>)],origin:&[u8],credentials:bool)->bool{
    let Some(acao)=header_value(headers,"access-control-allow-origin")else{return false;};
    if credentials{
        if acao!=origin{return false;}
        header_value(headers,"access-control-allow-credentials").is_some_and(|v|v.eq_ignore_ascii_case(b"true"))
    }else{
        acao==b"*"||acao==origin
    }
}
/// Actual-response CORS check for fetch/XHR.
pub fn cors_response_allows(headers:&[(Vec<u8>,Vec<u8>)],origin:&[u8],credentials:bool)->bool{
    acao_allows(headers,origin,credentials)
}
/// Preflight-response check: ACAO (+credentials), method listed,
/// every non-safelisted request header listed ('*' only counts for
/// non-credentialed requests, per Fetch spec).
pub fn cors_preflight_allows(headers:&[(Vec<u8>,Vec<u8>)],origin:&[u8],credentials:bool,method:&[u8],req_headers:&[(Vec<u8>,Vec<u8>)])->bool{
    if !acao_allows(headers,origin,credentials){return false;}
    let Some(methods)=header_value(headers,"access-control-allow-methods")else{return false;};
    let method_ok=methods.split(|b|*b==b',').any(|m|{
        let m=trim(m);m.eq_ignore_ascii_case(method)||(m==b"*"&&!credentials)
    });
    if !method_ok{return false;}
    let allowed:Vec<String>=header_value(headers,"access-control-allow-headers")
        .map(|v|v.split(|b|*b==b',').map(|h|lower(trim(h))).collect())
        .unwrap_or_default();
    for (name,value) in req_headers{
        let name_l=lower(name);
        let safelisted=SAFELISTED_HEADERS.contains(&name_l.as_str())
            &&(name_l!="content-type"||{
                let v=lower(value);SAFELISTED_CONTENT_TYPES.contains(&v.split(';').next().unwrap_or("").trim())
            });
        if safelisted{continue;}
        if allowed.iter().any(|h|h==&name_l||(h=="*"&&!credentials)){continue;}
        return false;
    }
    true
}
const EXPOSED_SAFELIST:&[&str]=&["cache-control","content-language","content-length","content-type","expires","last-modified","pragma"];
/// Filter response headers to what JS may read cross-origin:
/// CORS-safelisted response headers plus Access-Control-Expose-Headers
/// ('*' only for non-credentialed). Set-Cookie is never exposed.
pub fn cors_exposed_headers(headers:&[(Vec<u8>,Vec<u8>)],credentials:bool)->Vec<(Vec<u8>,Vec<u8>)>{
    let exposed:Vec<String>=header_value(headers,"access-control-expose-headers")
        .map(|v|v.split(|b|*b==b',').map(|h|lower(trim(h))).collect())
        .unwrap_or_default();
    headers.iter().filter(|(name,_)|{
        let name_l=lower(name);
        if name_l=="set-cookie"||name_l=="set-cookie2"{return false;}
        EXPOSED_SAFELIST.contains(&name_l.as_str())
            ||exposed.iter().any(|h|h==&name_l||(h=="*"&&!credentials))
    }).cloned().collect()
}

// ---- SHA-1 (WebSocket accept) + base64 ----
pub fn sha1(data:&[u8])->[u8;20]{
    let mut h:[u32;5]=[0x67452301,0xefcdab89,0x98badcfe,0x10325476,0xc3d2e1f0];
    let bits=(data.len() as u64).wrapping_mul(8);
    let mut msg=Vec::from(data);
    msg.push(0x80);
    while msg.len()%64!=56{msg.push(0);}
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.chunks_exact(64){
        let mut w=[0u32;80];
        for i in 0..16{w[i]=u32::from_be_bytes(block[i*4..i*4+4].try_into().unwrap());}
        for i in 16..80{w[i]=(w[i-3]^w[i-8]^w[i-14]^w[i-16]).rotate_left(1);}
        let (mut a,mut b,mut c,mut d,mut e)=(h[0],h[1],h[2],h[3],h[4]);
        for i in 0..80{
            let (f,k)=match i{
                0..=19=>((b&c)|((!b)&d),0x5a827999u32),
                20..=39=>(b^c^d,0x6ed9eba1),
                40..=59=>((b&c)|(b&d)|(c&d),0x8f1bbcdc),
                _=>(b^c^d,0xca62c1d6),
            };
            let tmp=a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(w[i]);
            e=d;d=c;c=b.rotate_left(30);b=a;a=tmp;
        }
        h[0]=h[0].wrapping_add(a);h[1]=h[1].wrapping_add(b);h[2]=h[2].wrapping_add(c);
        h[3]=h[3].wrapping_add(d);h[4]=h[4].wrapping_add(e);
    }
    let mut out=[0u8;20];
    for (i,v) in h.iter().enumerate(){out[i*4..i*4+4].copy_from_slice(&v.to_be_bytes());}
    out
}
pub fn b64_encode(data:&[u8])->String{
    const T:&[u8;64]=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out=String::new();
    for chunk in data.chunks(3){
        let b=[chunk[0],*chunk.get(1).unwrap_or(&0),*chunk.get(2).unwrap_or(&0)];
        out.push(T[(b[0]>>2)as usize]as char);
        out.push(T[(((b[0]&3)<<4)|(b[1]>>4))as usize]as char);
        out.push(if chunk.len()>1{T[(((b[1]&15)<<2)|(b[2]>>6))as usize]as char}else{'='});
        out.push(if chunk.len()>2{T[(b[2]&63)as usize]as char}else{'='});
    }
    out
}
pub fn b64_decode(text:&[u8])->Option<Vec<u8>>{
    fn val(c:u8)->Option<u32>{
        match c{b'A'..=b'Z'=>Some((c-b'A')as u32),b'a'..=b'z'=>Some((c-b'a'+26)as u32),
            b'0'..=b'9'=>Some((c-b'0'+52)as u32),b'+'=>Some(62),b'/'=>Some(63),_=>None}
    }
    let clean:Vec<u8>=text.iter().copied().filter(|c|!c.is_ascii_whitespace()).collect();
    if clean.is_empty()||clean.len()%4!=0{return None;}
    let mut out=Vec::new();
    for chunk in clean.chunks_exact(4){
        let pad=chunk.iter().filter(|c|**c==b'=').count();
        if pad>2{return None;}
        let mut acc=0u32;
        for (i,c) in chunk.iter().enumerate(){
            acc<<=6;
            if *c!=b'='{acc|=val(*c)?;}
            else if i<2{return None;}
        }
        out.push((acc>>16)as u8);
        if pad<2{out.push((acc>>8)as u8);}
        if pad<1{out.push(acc as u8);}
    }
    Some(out)
}

pub fn self_test()->bool{
    let page=b"https://example.test/dir/page";
    let p=Policy::parse(b"default-src 'self'; script-src 'self' https://cdn.test 'nonce-abc'; img-src * data:; connect-src 'none'; upgrade-insecure-requests").unwrap();
    let ok=p.allows(Dest::Script,page,b"https://example.test/a.js",None)
        &&p.allows(Dest::Script,page,b"https://cdn.test/a.js",None)
        &&!p.allows(Dest::Script,page,b"https://evil.test/a.js",None)
        &&p.allows(Dest::Script,page,b"https://evil.test/a.js",Some(b"abc"))
        &&!p.allows(Dest::Connect,page,b"https://example.test/api",None)
        &&p.allows(Dest::Img,page,b"https://anything.test/i.png",None)
        &&p.allows(Dest::Img,page,b"data:image/png;base64,AAAA",None)
        &&!p.allows_inline(Dest::Script,None,None)
        &&p.allows_inline(Dest::Script,Some(b"abc"),None)
        &&!p.allows_eval()
        &&p.upgrade_insecure;
    let p2=Policy::parse(b"script-src 'unsafe-inline' 'unsafe-eval'; style-src *.example.test").unwrap();
    let ok=ok&&p2.allows_inline(Dest::Script,None,None)&&p2.allows_eval()
        &&p2.allows(Dest::Style,page,b"https://sub.example.test/a.css",None)
        &&!p2.allows(Dest::Style,page,b"https://example.test/a.css",None)
        &&!p2.allows(Dest::Style,page,b"http://sub.example.test/a.css",None)
        &&p2.allows(Dest::Img,page,b"https://anything.test/i.png",None); // no img/default directive
    // unsafe-inline ignored when a hash is present
    let hash=b64_encode(&crate::update_sha::digest(b"alert(1)"));
    let p3=Policy::parse(alloc::format!("script-src 'unsafe-inline' 'sha256-{}'",hash).as_bytes()).unwrap();
    let ok=ok&&!p3.allows_inline(Dest::Script,None,None)&&p3.allows_inline(Dest::Script,None,Some(&hash));
    let ok=ok&&mixed_content(page,b"http://example.test/a.js",Dest::Script,&[])==Mixed::Block
        &&mixed_content(page,b"http://example.test/i.png",Dest::Img,&[])==Mixed::Upgrade
        &&mixed_content(page,b"http://example.test/i.png",Dest::Img,&[p.clone()])==Mixed::Upgrade
        &&mixed_content(b"http://example.test/",b"http://example.test/a.js",Dest::Script,&[])==Mixed::Allow
        &&upgraded(b"ws://example.test/s").as_deref()==Some(&b"wss://example.test/s"[..]);
    let ok=ok&&same_site(b"https://www.example.co.uk/a",b"https://shop.example.co.uk/b")
        &&!same_site(b"https://example.co.uk/a",b"https://other.co.uk/b")
        &&!same_site(b"http://example.test/a",b"https://example.test/b")
        &&same_site(b"https://a.example.test/",b"https://b.example.test/");
    let hdrs=alloc::vec![(b"access-control-allow-origin".to_vec(),b"https://example.test".to_vec()),
        (b"access-control-allow-credentials".to_vec(),b"true".to_vec()),
        (b"access-control-allow-methods".to_vec(),b"PUT, DELETE".to_vec()),
        (b"access-control-allow-headers".to_vec(),b"x-token, content-type".to_vec()),
        (b"content-type".to_vec(),b"text/plain".to_vec()),
        (b"x-secret".to_vec(),b"1".to_vec())];
    let req=alloc::vec![(b"x-token".to_vec(),b"v".to_vec()),(b"content-type".to_vec(),b"application/json".to_vec())];
    let ok=ok&&!cors_simple(b"PUT",&req)&&cors_simple(b"GET",&[])
        &&cors_preflight_allows(&hdrs,b"https://example.test",true,b"PUT",&req)
        &&!cors_preflight_allows(&hdrs,b"https://other.test",true,b"PUT",&req)
        &&cors_response_allows(&hdrs,b"https://example.test",true)
        &&cors_exposed_headers(&hdrs,true).len()==1;
    // RFC 6455 accept-key example.
    let accept=b64_encode(&sha1(b"dGhlIHNhbXBsZSBub25jZQ==258EAFA5-E914-47DA-95CA-C5AB0DC85B11"));
    let ok=ok&&accept=="s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        &&b64_decode(b"aGVsbG8=").as_deref()==Some(&b"hello"[..]);
    if ok{crate::serial::line("H5K: BROWSER_POLICY_OK");}
    ok
}

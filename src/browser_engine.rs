//! The shipping OS retains Hi5WebCore. The dedicated UTM lab selects
//! the qualified remote Chromium engine by default and fails closed.
#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Engine{Native,ChromiumRemote}
#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Request{Automatic,Native,Advanced}
pub const fn utm()->bool{matches!(option_env!("HI5_CHROMIUM_UTM"),Some("1"))}
pub fn select(request:Request)->Engine{
    if utm()&&request!=Request::Native{Engine::ChromiumRemote}else{Engine::Native}
}
pub fn status()->&'static str{
    if utm(){"Chromium UTM B14 | remote engine"}else{"Active engine: Hi5WebCore (native)"}
}
#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Site{Google,Search,Images,Bbc,News}
impl Site{
    pub fn endpoint(self)->&'static [u8]{match self{
        Self::Google=>b"http://10.0.2.200:8080/site/google",
        Self::Search=>b"http://10.0.2.200:8080/site/search",
        Self::Images=>b"http://10.0.2.200:8080/site/images",
        Self::Bbc=>b"http://10.0.2.200:8080/site/bbc",
        Self::News=>b"http://10.0.2.200:8080/site/news",
    }}
    pub fn canonical(self)->&'static [u8]{match self{
        Self::Google=>b"https://www.google.com/",
        Self::Search=>b"https://www.google.com/search?q=bbc+news",
        Self::Images=>b"https://www.google.com/search?q=mountains&tbm=isch",
        Self::Bbc=>b"https://www.bbc.com/",
        Self::News=>b"https://www.bbc.com/news",
    }}
}
fn any(v:&[u8],list:&[&[u8]])->bool{list.iter().any(|p|v.eq_ignore_ascii_case(p))}
/// Aliases are normalized to an exact, fixed service operation. Unknown
/// paths and query values are NOT forwarded, rewritten to unrelated content,
/// or passed to the native engine in UTM mode.
pub fn approved_site(mut raw:&[u8])->Option<Site>{
    while raw.first().is_some_and(|v|v.is_ascii_whitespace()){raw=&raw[1..];}
    while raw.last().is_some_and(|v|v.is_ascii_whitespace()){raw=&raw[..raw.len()-1];}
    if raw.get(..8).is_some_and(|v|v.eq_ignore_ascii_case(b"https://")){raw=&raw[8..];}
    else if raw.get(..7).is_some_and(|v|v.eq_ignore_ascii_case(b"http://")){raw=&raw[7..];}
    let end=raw.iter().position(|b|matches!(*b,b'/'|b'?'|b'#')).unwrap_or(raw.len());
    let(host,tail)=raw.split_at(end);
    if any(host,&[b"bbc.com",b"www.bbc.com",b"bbc.co.uk",b"www.bbc.co.uk"]){
        return match tail{b""|b"/"=>Some(Site::Bbc),b"/news"|b"/news/"=>Some(Site::News),_=>None};
    }
    if !any(host,&[b"google.com",b"www.google.com",b"google.co.uk",b"www.google.co.uk"]){return None;}
    match tail{
        b""|b"/"|b"/webhp"|b"/webhp/"=>Some(Site::Google),
        b"/search?q=bbc+news"|b"/search?q=bbc%20news"=>Some(Site::Search),
        b"/search?q=mountains&tbm=isch"|b"/search?tbm=isch&q=mountains"|b"/search?q=mountains&udm=2"|b"/search?udm=2&q=mountains"=>Some(Site::Images),
        _=>None
    }
}
pub fn shortcut(raw:&[u8])->Option<Site>{match raw{
    b"hi5:bbc"=>Some(Site::Bbc),b"hi5:news"=>Some(Site::News),b"hi5:google"=>Some(Site::Google),
    b"hi5:search"=>Some(Site::Search),b"hi5:images"=>Some(Site::Images),_=>None
}}
pub fn self_test()->bool{
    let expected=if utm(){Engine::ChromiumRemote}else{Engine::Native};
    if select(Request::Automatic)!=expected||select(Request::Advanced)!=expected||select(Request::Native)!=Engine::Native{return false;}
    for (input,site) in [
        (b"https://www.bbc.com/news".as_slice(),Site::News),
        (b" BBC.CO.UK/news/ ",Site::News),(b"http://www.bbc.co.uk/",Site::Bbc),
        (b"https://google.co.uk",Site::Google),(b"HTTPS://WWW.GOOGLE.COM/",Site::Google),
        (b"https://www.google.co.uk/search?q=bbc%20news",Site::Search),
        (b"https://google.com/search?udm=2&q=mountains",Site::Images),
    ]{if approved_site(input)!=Some(site)||approved_site(site.canonical())!=Some(site){return false;}}
    for input in [b"https://bbc.com.evil.test/".as_slice(),b"https://www.bbc.com@evil.test/news",b"https://www.bbc.com:443/news",b"https://www.bbc.com/news/article-123",b"https://www.google.com/search?q=other",b"ftp://bbc.com",b"https://http://bbc.com",b"https://google.com/search?q=mountains&udm=2&extra=1"]{
        if approved_site(input).is_some(){return false;}
    }
    shortcut(b"hi5:news")==Some(Site::News)&&shortcut(b"hi5:other").is_none()
}

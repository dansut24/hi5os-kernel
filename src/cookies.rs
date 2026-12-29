//! Session cookie jar + network ad/tracker blocking (cycle 4, general).
//! Cookies are session-only (never persisted), bounded, host-only by
//! default; Domain must suffix-match, Secure cookies are https-only and
//! rejected when set over http, HttpOnly is hidden from document.cookie.
//! No public-suffix list exists in-tree: a small denylist plus the
//! two-label rule is the pragmatic minimum (documented residual risk).
use alloc::{string::{String,ToString},vec::Vec};

#[derive(Clone)]
struct Cookie{name:String,value:String,domain:String,host_only:bool,path:String,secure:bool,http_only:bool,expires:u64,same_site:u8}
// SameSite modes: 0=Lax (default when attribute absent), 1=Strict, 2=None.
pub struct Jar{cookies:Vec<Cookie>}
const MAX_COOKIES:usize=128;
const MAX_PER_DOMAIN:usize=32;
const MAX_HEADER:usize=4096;
const PSL_DENY:&[&str]=&["co.uk","org.uk","ac.uk","com.au","net.au","co.nz","co.jp","com.br","co.in","com.cn","co.za","com.mx","co.kr","com.tr","com.pl","co.il","com.sg","com.hk","com.tw","com.ar","com.co"];

fn lower(b:&[u8])->String{String::from_utf8_lossy(b).to_ascii_lowercase()}
fn trim(b:&[u8])->&[u8]{let mut a=0;let mut z=b.len();while a<z&&(b[a]==b' '||b[a]==b'\t'){a+=1;}while z>a&&(b[z-1]==b' '||b[z-1]==b'\t'||b[z-1]==b'\r'){z-=1;}&b[a..z]}
fn valid_name(n:&[u8])->bool{!n.is_empty()&&n.len()<=128&&n.iter().all(|c|c.is_ascii_graphic()&&!matches!(c,b'('|b')'|b'<'|b'>'|b'@'|b','|b';'|b':'|b'\\'|b'"'|b'/'|b'['|b']'|b'?'|b'='|b'{'|b'}'))}
fn valid_value(v:&[u8])->bool{v.len()<=2048&&v.iter().all(|c|(0x21..=0x7e).contains(c)&&!matches!(c,b'"'|b','|b';'|b'\\'))}
fn domain_ok(host:&str,domain:&str)->bool{
    if domain.is_empty()||domain.len()>253||!domain.contains('.'){return false;}
    if PSL_DENY.contains(&domain){return false;}
    if domain.bytes().all(|c|c.is_ascii_digit()||c==b'.'){return false;}
    host==domain||host.strip_suffix(domain).is_some_and(|p|p.ends_with('.'))
}
fn default_path(path:&str)->String{
    if !path.starts_with('/')||path=="/"{return String::from("/");}
    match path.rfind('/'){Some(0)|None=>String::from("/"),Some(i)=>String::from(&path[..i])}
}
fn path_match(req:&str,cookie:&str)->bool{
    if req==cookie{return true;}
    req.starts_with(cookie)&&(cookie.ends_with('/')||req.as_bytes().get(cookie.len())==Some(&b'/'))
}
// IMF-fixdate / RFC850-ish: extract day, month name, year, time.
fn parse_expires(v:&[u8])->Option<u64>{
    let s=String::from_utf8_lossy(v);
    let months=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];
    let mut day=None;let mut mon=None;let mut year=None;let mut hms=(0u64,0u64,0u64);
    for tok in s.split(|c:char|!c.is_ascii_alphanumeric()&&c!=':'){
        if tok.is_empty(){continue;}
        if let Some(m)=months.iter().position(|m|tok.eq_ignore_ascii_case(m)){mon=Some(m as u64+1);continue;}
        if tok.contains(':'){let p:Vec<&str>=tok.split(':').collect();if p.len()==3{hms=(p[0].parse().ok()?,p[1].parse().ok()?,p[2].parse().ok()?);}continue;}
        if let Ok(n)=tok.parse::<u64>(){
            if n>1900&&year.is_none(){year=Some(n);}
            else if (1..=31).contains(&n)&&day.is_none(){day=Some(n);}
            else if n<100&&year.is_none(){year=Some(if n<70{2000+n}else{1900+n});}
        }
    }
    let (d,m,y)=(day?,mon?,year?);
    if !(1..=12).contains(&m)||d>31{return None;}
    // days from civil (Howard Hinnant algorithm)
    let yy=if m<=2{y-1}else{y};let era=yy.div_euclid(400);let yoe=yy.rem_euclid(400);
    let mp=(m+9)%12;let doy=(153*mp+2)/5+d-1;let doe=yoe*365+yoe/4-yoe/100+doy;
    let days=era*146097+doe-719468;
    if days<0{return Some(0);}
    Some(days as u64*86400+hms.0*3600+hms.1*60+hms.2)
}

impl Jar{
    pub fn new()->Self{Self{cookies:Vec::new()}}
    pub fn len(&self)->usize{self.cookies.len()}
    /// Store cookies from a response head. `host`/`path` are the request's,
    /// `secure` = https, `now` = epoch seconds (0 = clock unknown).
    pub fn store_head(&mut self,head:&[u8],host:&[u8],path:&[u8],secure:bool,now:u64)->usize{
        let mut stored=0;
        for line in head.split(|v|*v==b'\n'){
            let line=trim(line);
            let Some(i)=line.iter().position(|v|*v==b':')else{continue;};
            if !line[..i].eq_ignore_ascii_case(b"set-cookie"){continue;}
            if stored>=16{break;}
            if self.store_one(trim(&line[i+1..]),host,path,secure,now,false){stored+=1;}
        }
        stored
    }
    /// document.cookie setter path (JS cannot set HttpOnly).
    pub fn store_js(&mut self,value:&[u8],host:&[u8],path:&[u8],secure:bool,now:u64)->bool{
        self.store_one(trim(value),host,path,secure,now,true)
    }
    fn store_one(&mut self,v:&[u8],host_b:&[u8],path_b:&[u8],secure:bool,now:u64,from_js:bool)->bool{
        let host=lower(host_b);
        let req_path=String::from_utf8_lossy(path_b).split('?').next().unwrap_or("/").to_string();
        let mut parts=v.split(|c|*c==b';');
        let Some(first)=parts.next()else{return false;};
        let Some(eq)=first.iter().position(|c|*c==b'=')else{return false;};
        let name=trim(&first[..eq]);let mut value=trim(&first[eq+1..]);
        if value.len()>=2&&value[0]==b'"'&&value[value.len()-1]==b'"'{value=&value[1..value.len()-1];}
        if !valid_name(name)||!valid_value(value){return false;}
        let name=String::from_utf8_lossy(name).to_string();
        let value=String::from_utf8_lossy(value).to_string();
        let (mut domain,mut host_only)=(host.clone(),true);
        let mut cpath=default_path(&req_path);
        let (mut csecure,mut http_only)=(false,false);let mut same_site=0u8;
        let mut expires:Option<u64>=None;let mut max_age:Option<i64>=None;
        for attr in parts{
            let attr=trim(attr);if attr.is_empty(){continue;}
            let (k,val)=match attr.iter().position(|c|*c==b'='){Some(i)=>(trim(&attr[..i]),trim(&attr[i+1..])),None=>(attr,&[][..])};
            if k.eq_ignore_ascii_case(b"domain"){
                let d=lower(val.strip_prefix(b".").unwrap_or(val));
                if !domain_ok(&host,&d){return false;}
                domain=d;host_only=false;
            }else if k.eq_ignore_ascii_case(b"path"){
                if val.starts_with(b"/")&&val.len()<=512{cpath=String::from_utf8_lossy(val).to_string();}
            }else if k.eq_ignore_ascii_case(b"samesite"){
                same_site=if val.eq_ignore_ascii_case(b"strict"){1}
                    else if val.eq_ignore_ascii_case(b"none"){2}
                    else if val.eq_ignore_ascii_case(b"lax"){0}
                    else{0};
            }else if k.eq_ignore_ascii_case(b"secure"){csecure=true;}
            else if k.eq_ignore_ascii_case(b"httponly"){http_only=true;}
            else if k.eq_ignore_ascii_case(b"max-age"){max_age=String::from_utf8_lossy(val).parse().ok();}
            else if k.eq_ignore_ascii_case(b"expires"){expires=parse_expires(val);}
        }
        if from_js&&http_only{return false;}
        if csecure&&!secure{return false;}
        // SameSite=None requires Secure (Chrome/Firefox reject otherwise).
        if same_site==2&&!csecure{return false;}
        if name.starts_with("__Secure-")&&!csecure{return false;}
        if name.starts_with("__Host-")&&(!csecure||!host_only||cpath!="/"){return false;}
        let expiry=if let Some(ma)=max_age{
            if ma<=0{0}else if now>0{now.saturating_add((ma as u64).min(400*86400))}else{u64::MAX}
        }else if let Some(e)=expires{
            if now>0{e.min(now+400*86400)}else{u64::MAX}
        }else{u64::MAX};
        self.cookies.retain(|c|!(c.name==name&&c.domain==domain&&c.path==cpath));
        if expiry==0||(now>0&&expiry<=now){return true;}
        let per_domain=self.cookies.iter().filter(|c|c.domain==domain).count();
        if per_domain>=MAX_PER_DOMAIN{
            if let Some(i)=self.cookies.iter().position(|c|c.domain==domain){self.cookies.remove(i);}
        }
        if self.cookies.len()>=MAX_COOKIES{self.cookies.remove(0);}
        self.cookies.push(Cookie{name,value,domain,host_only,path:cpath,secure:csecure,http_only,expires:expiry,same_site});
        true
    }
    fn matching<'a>(&'a self,host:&str,path:&str,secure:bool,now:u64,js_visible_only:bool)->Vec<&'a Cookie>{
        let mut out:Vec<&Cookie>=self.cookies.iter().filter(|c|{
            if now>0&&c.expires<=now{return false;}
            if c.secure&&!secure{return false;}
            if js_visible_only&&c.http_only{return false;}
            let host_ok=if c.host_only{host==c.domain}else{domain_ok(host,&c.domain)||host==c.domain};
            host_ok&&path_match(path,&c.path)
        }).collect();
        out.sort_by(|a,b|b.path.len().cmp(&a.path.len()));
        out
    }
    /// Cookie header value for a request, or None. Same-site context
    /// (no top-level site known): every matching cookie is sent.
    pub fn header(&self,host_b:&[u8],path_b:&[u8],secure:bool,now:u64)->Option<String>{
        self.header_ctx(host_b,path_b,secure,now,None,b"GET",false)
    }
    /// SameSite-aware Cookie header. `top_host` is the top-level
    /// document host initiating the request (None = browser-initiated
    /// navigation / same-site). Cross-site rules: Strict never sent,
    /// Lax only on top-level GET/HEAD navigations, None always
    /// (Secure was required at store time). Site = registrable
    /// domain via webpolicy::site_of. The 2-minute Lax-Allow-Unsafe
    /// POST window is not implemented (documented gap).
    pub fn header_ctx(&self,host_b:&[u8],path_b:&[u8],secure:bool,now:u64,top_host:Option<&[u8]>,method:&[u8],top_level:bool)->Option<String>{
        let host=lower(host_b);
        let path=String::from_utf8_lossy(path_b).split('?').next().unwrap_or("/").to_string();
        let cross_site=top_host.is_some_and(|top|{
            crate::webpolicy::site_of(&lower(top))!=crate::webpolicy::site_of(&host)
        });
        let mut out=String::new();
        for c in self.matching(&host,&path,secure,now,false){
            if cross_site{
                match c.same_site{
                    1=>continue,
                    2=>{},
                    _=>{if !(top_level&&(method.eq_ignore_ascii_case(b"GET")||method.eq_ignore_ascii_case(b"HEAD"))){continue;}}
                }
            }
            let pair=alloc::format!("{}={}",c.name,c.value);
            if out.len()+pair.len()+2>MAX_HEADER{break;}
            if !out.is_empty(){out.push_str("; ");}
            out.push_str(&pair);
        }
        if out.is_empty(){None}else{Some(out)}
    }
    /// document.cookie getter (non-HttpOnly only).
    pub fn document_cookie(&self,host_b:&[u8],path_b:&[u8],secure:bool,now:u64)->String{
        let host=lower(host_b);
        let path=String::from_utf8_lossy(path_b).split('?').next().unwrap_or("/").to_string();
        self.matching(&host,&path,secure,now,true).iter().map(|c|alloc::format!("{}={}",c.name,c.value)).collect::<Vec<_>>().join("; ")
    }
    pub fn clear(&mut self){self.cookies.clear();}
}

/// Network-level ad/tracker host blocking (Daniel-directed product
/// feature, user-controllable in Browser settings). Suffix match on a
/// curated known ad/tracker host list; top-level navigation is never
/// blocked (the user asked for that page), subresources are.
const AD_HOSTS:&[&str]=&[
    "doubleclick.net","googlesyndication.com","googleadservices.com","googletagmanager.com","google-analytics.com","analytics.google.com",
    "adservice.google.com","pagead2.googlesyndication.com","tpc.googlesyndication.com","adnxs.com","adsrvr.org","amazon-adsystem.com",
    "criteo.com","criteo.net","taboola.com","outbrain.com","scorecardresearch.com","quantserve.com","moatads.com","pubmatic.com",
    "rubiconproject.com","openx.net","smartadserver.com","adform.net","yieldmo.com","sharethrough.com","teads.tv","smaato.net",
    "inmobi.com","applovin.com","unityads.unity3d.com","vungle.com","chartboost.com","mopub.com","adcolony.com","ironsrc.com",
    "facebook.net","connect.facebook.net","ads.yahoo.com","advertising.com","aolcloud.net","bidswitch.net","casalemedia.com",
    "contextweb.com","districtm.io","emxdgt.com","gumgum.com","indexww.com","kargo.com","lijit.com","medianet.com","nativo.com",
    "onesignal.com","optimizely.com","hotjar.com","fullstory.com","mixpanel.com","segment.io","segment.com","amplitude.com",
    "heap.io","intercom.io","drift.com","crisp.chat","tawk.to","zdassets.com","newrelic.com","nr-data.net","sentry.io",
    "bugsnag.com","loggly.com","mouseflow.com","clarity.ms","bat.bing.com","ads.microsoft.com","analytics.twitter.com",
    "ads-twitter.com","ads.linkedin.com","snap.licdn.com","analytics.tiktok.com","ads.tiktok.com","business-api.tiktok.com",
    "tr.snapchat.com","sc-static.net","pinterest.com","ct.pinterest.com","redditstatic.com","events.reddit.com",
    "adroll.com","perfectaudience.com","quantcast.com","bluekai.com","demdex.net","krxd.net","rlcdn.com","agkn.com",
    "exelator.com","eyeota.net","id5-sync.com","liveramp.com","tapad.com","thetradedesk.com","ttd.com","adsrv.org",
    "adition.com","adscale.de","adtech.de","bannerflow.com","clicktale.net","comscore.com","dianomi.com","e-planning.net",
    "flashtalking.com","g.doubleclick.net","gemius.pl","hybrid.ai","improvedigital.com","justpremium.com","loopme.com",
    "mgid.com","ntv.io","plista.com","revcontent.com","seedtag.com","simpli.fi","sovrn.com","spotxchange.com","spotx.tv",
    "springserve.com","stickyadstv.com","triplelift.com","trustx.org","undertone.com","unrulyx.com","videoplaza.com",
    "w55c.net","xandr.com","zemanta.com","zqtk.net","ad.gt","adlooxtracking.com","admedo.com","admixer.net","adnami.io",
    "adsafeprotected.com","adskeeper.co.uk","adspirit.de","adsterr.com","advertserve.com","affiliatefuture.com","awin1.com",
    "bidtheatre.com","blismedia.com","brightcom.com","buysellads.com","carbonads.com","conversantmedia.com","digi.com",
    "doubleverify.com","dyntrk.com","eproof.com","fwmrm.net","goldbach.com","grapeshot.co.uk","iasds01.com","impact.com",
    "innovid.com","integralads.com","ipredictive.com","jivox.com","kiosked.com","lotame.com","marfeel.com","mbrsrv.com",
    "media.net","mediavine.com","monetate.net","nielsen.com","optmnstr.com","permutive.com","playwire.com","prebid.org",
    "primis.tech","pubgalaxy.com","richaudience.com","rtbhouse.com","semasio.net","shareasale.com","sirdata.com","sklik.cz",
    "sparteo.com","static.ads-twitter.com","strossle.com","superawesome.tv","tagcommander.com","taplytics.com","targeting.unrulymedia.com",
    "tradedoubler.com","tremorhub.com","trueffect.com","userzoom.com","viglink.com","weborama.com","yieldlab.net","yieldpartners.com",
];
pub fn ad_host_blocked(host:&[u8])->bool{
    let h=lower(host);
    AD_HOSTS.iter().any(|d|h==*d||h.strip_suffix(d).is_some_and(|p|p.ends_with('.')))
}

pub fn self_test()->bool{
    let mut jar=Jar::new();
    let head=b"HTTP/1.1 200 OK\r\nSet-Cookie: sid=abc; Path=/; HttpOnly\r\nSet-Cookie: pref=dark; Domain=example.com; Path=/app\r\nSet-Cookie: bad=1; Secure\r\nSet-Cookie: evil=1; Domain=other.com\r\n\r\n";
    // http: Secure cookie rejected, foreign domain rejected
    if jar.store_head(head,b"www.example.com",b"/app/page",false,1000)!=2{return false;}
    let h=jar.header(b"www.example.com",b"/app/page",false,1000).unwrap_or_default();
    if !h.contains("sid=abc")||!h.contains("pref=dark"){return false;}
    // host-only sid not sent to sibling; domain pref is
    let h2=jar.header(b"api.example.com",b"/app/x",false,1000).unwrap_or_default();
    if h2.contains("sid=")||!h2.contains("pref=dark"){return false;}
    // document.cookie hides HttpOnly
    let dc=jar.document_cookie(b"www.example.com",b"/app/page",false,1000);
    if dc.contains("sid=")||!dc.contains("pref=dark"){return false;}
    // JS set + delete via Max-Age=0
    if !jar.store_js(b"consent=yes; Path=/",b"www.example.com",b"/",false,1000){return false;}
    if !jar.header(b"www.example.com",b"/",false,1000).unwrap_or_default().contains("consent=yes"){return false;}
    if !jar.store_js(b"consent=; Path=/; Max-Age=0",b"www.example.com",b"/",false,1000){return false;}
    if jar.header(b"www.example.com",b"/",false,1000).unwrap_or_default().contains("consent="){return false;}
    // expiry parse: Wed, 01 Jan 2031 00:00:00 GMT = 1924992000
    if parse_expires(b"Wed, 01 Jan 2031 00:00:00 GMT")!=Some(1924992000){return false;}
    // SameSite: default Lax, Strict, None(+Secure required)
    let mut jar2=Jar::new();
    let head2=b"HTTP/1.1 200 OK\r\nSet-Cookie: lax=1; Path=/\r\nSet-Cookie: strict=1; Path=/; SameSite=Strict\r\nSet-Cookie: none=1; Path=/; SameSite=None; Secure\r\nSet-Cookie: badnone=1; Path=/; SameSite=None\r\n\r\n";
    if jar2.store_head(head2,b"api.example.com",b"/",true,1000)!=3{return false;}
    let cross_sub=jar2.header_ctx(b"api.example.com",b"/",true,1000,Some(b"other.test"),b"GET",false).unwrap_or_default();
    if cross_sub.contains("lax=")||cross_sub.contains("strict=")||!cross_sub.contains("none="){return false;}
    let cross_nav=jar2.header_ctx(b"api.example.com",b"/",true,1000,Some(b"other.test"),b"GET",true).unwrap_or_default();
    if !cross_nav.contains("lax=")||cross_nav.contains("strict=")||!cross_nav.contains("none="){return false;}
    let cross_post=jar2.header_ctx(b"api.example.com",b"/",true,1000,Some(b"other.test"),b"POST",true).unwrap_or_default();
    if cross_post.contains("lax="){return false;}
    let same=jar2.header_ctx(b"api.example.com",b"/",true,1000,Some(b"www.example.com"),b"POST",false).unwrap_or_default();
    if !same.contains("lax=")||!same.contains("strict=")||!same.contains("none="){return false;}
    crate::serial::line("H5K: BROWSER_SAMESITE_OK");
    // ad hosts
    ad_host_blocked(b"pagead2.googlesyndication.com")&&ad_host_blocked(b"www.google-analytics.com")
        &&!ad_host_blocked(b"www.bbc.co.uk")&&!ad_host_blocked(b"en.wikipedia.org")
        &&!ad_host_blocked(b"notdoubleclick.net.example.com")
}

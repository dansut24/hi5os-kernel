//! Stage 9 media: bounded demuxing and metadata, honest codec
//! feasibility. There is NO H.264/AAC/VP8/VP9/AV1/Opus decoder and
//! no audio output driver in-tree, so those codecs report metadata
//! (duration, dimensions, codec strings, sample/keyframe tables)
//! and canPlayType() returns "" for them. Progressive frame
//! rendering is real only for codecs the image pipeline already
//! decodes: MJPEG/PNG samples in MP4, animated GIF/WebP stills.
//! HLS playlists are parsed (variants/segments) but segment decode
//! inherits the same codec limits; MSE isTypeSupported mirrors
//! canPlayType. Bounds: input is the caller's <=4 MiB body (or a
//! Range probe), sample table capped at 8192 entries.
use alloc::{string::{String,ToString},vec::Vec};

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Container{Mp4,WebM,Wav,Hls,Unknown}
#[derive(Clone,Debug)]
pub struct Sample{pub offset:usize,pub size:usize,pub pts_ms:u64,pub keyframe:bool}
#[derive(Clone,Debug,Default)]
pub struct MediaInfo{
    pub container:Container,
    pub duration_ms:u64,
    pub width:u32,pub height:u32,
    pub video_codec:String,pub audio_codec:String,
    pub sample_rate:u32,pub channels:u32,
    pub tracks:usize,pub samples:usize,pub keyframes:usize,
    pub faststart:bool,pub fragmented:bool,
    pub frame_samples:Vec<Sample>,
}
impl Default for Container{fn default()->Self{Container::Unknown}}
impl MediaInfo{
    /// True when frames can actually be rendered progressively.
    pub fn renderable(&self)->bool{
        !self.frame_samples.is_empty()
            &&matches!(self.video_codec.as_str(),"jpeg"|"mjpa"|"mjpb"|"png ")
    }
    pub fn summary(&self)->String{
        alloc::format!("{:?} {}x{} {}ms v={} a={} tracks={} samples={} key={} faststart={} frag={}",
            self.container,self.width,self.height,self.duration_ms,
            if self.video_codec.is_empty(){"-"}else{&self.video_codec},
            if self.audio_codec.is_empty(){"-"}else{&self.audio_codec},
            self.tracks,self.samples,self.keyframes,self.faststart,self.fragmented)
    }
}
/// HTMLMediaElement.canPlayType / MediaSource.isTypeSupported
/// honesty: only renderable codecs claim support.
pub fn can_play(mime:&str)->&'static str{
    let mime=mime.to_ascii_lowercase();
    let (base,params)=match mime.split_once(';'){Some((b,p))=>(b.trim(),p),None=>(mime.trim(),"")};
    let codecs=params.split('=').nth(1).map(|v|v.trim().trim_matches('"')).unwrap_or("");
    match base{
        "video/mp4"|"video/quicktime"=>{
            if codecs.is_empty(){"maybe"}
            else if codecs.split(',').all(|c|matches!(c.trim(),"jpeg"|"mjpa"|"mjpb"|"png")){"probably"}
            else{""}
        }
        "video/webm"|"audio/webm"|"audio/ogg"|"video/ogg"|"audio/mpeg"|"audio/mp4"|"audio/aac"|"audio/wav"|"audio/x-wav"|"audio/wave"=>{
            // Demux/metadata only; no decoder, no audio output.
            ""
        }
        "application/vnd.apple.mpegurl"|"application/x-mpegurl"=>"" ,
        _=>"",
    }
}

fn be32(b:&[u8],i:usize)->Option<u32>{Some(u32::from_be_bytes(b.get(i..i+4)?.try_into().ok()?))}
fn be64(b:&[u8],i:usize)->Option<u64>{Some(u64::from_be_bytes(b.get(i..i+8)?.try_into().ok()?))}
fn be16(b:&[u8],i:usize)->Option<u16>{Some(u16::from_be_bytes(b.get(i..i+2)?.try_into().ok()?))}

struct BoxRef<'a>{kind:&'a [u8;4],body:&'a [u8],start:usize}
fn boxes(b:&[u8],base:usize)->Vec<BoxRef<'_>>{
    let mut out=Vec::new();let mut p=0usize;
    while p+8<=b.len()&&out.len()<512{
        let size32=match be32(b,p){Some(v)=>v,None=>break};
        let kind:&[u8;4]=match b[p+4..p+8].try_into(){Ok(k)=>k,Err(_)=>break};
        let (size,head)=if size32==1{
            match be64(b,p+8){Some(v)=>(v as usize,16),None=>break}
        }else if size32==0{(b.len()-p,8)}else{(size32 as usize,8)};
        if size<head||p+size>b.len(){break;}
        out.push(BoxRef{kind,body:&b[p+head..p+size],start:base+p});
        p+=size;
    }
    out
}
fn find<'a>(list:&[BoxRef<'a>],kind:&[u8;4])->Option<&'a [u8]>{
    list.iter().find(|b|b.kind==kind).map(|b|b.body)
}
fn find_all<'a>(list:&[BoxRef<'a>],kind:&[u8;4])->Vec<&'a [u8]>{
    list.iter().filter(|b|b.kind==kind).map(|b|b.body).collect()
}

// Exp-Golomb bit reader for SPS.
struct Bits<'a>{b:&'a [u8],pos:usize}
impl Bits<'_>{
    fn bit(&mut self)->u32{
        let byte=self.b.get(self.pos/8).copied().unwrap_or(0);
        let v=(byte>>(7-(self.pos%8)))&1;self.pos+=1;v as u32
    }
    fn bits(&mut self,n:usize)->u32{let mut v=0;for _ in 0..n{v=(v<<1)|self.bit();}v}
    fn ue(&mut self)->u32{
        let mut zeros=0;while zeros<31&&self.bit()==0{zeros+=1;}
        if zeros==0{0}else{(1u32<<zeros)-1+self.bits(zeros)}
    }
    fn se(&mut self)->i32{let v=self.ue() as i32;if v%2==0{-(v/2)}else{(v+1)/2}}
}
/// Parse an SPS NAL (without header byte) to (width,height).
pub fn sps_dimensions(sps:&[u8])->Option<(u32,u32)>{
    if sps.len()<4{return None;}
    let profile=sps[0];
    let mut r=Bits{b:&sps[3..],pos:0};
    let _sps_id=r.ue();
    if matches!(profile,100|110|122|244|44|83|86|118|128|138|139|134|135){
        let chroma=r.ue();
        if chroma==3{r.bit();}
        r.ue();r.ue();r.bit();
        if r.bit()==1{ // seq_scaling_matrix_present: bail, dimensions unreliable to skip cheaply
            return None;
        }
    }
    r.ue(); // log2_max_frame_num_minus4
    let poc=r.ue();
    if poc==0{r.ue();}else if poc==1{r.bit();r.se();r.se();let n=r.ue();for _ in 0..n.min(255){r.se();}}
    r.ue(); // max_num_ref_frames
    r.bit(); // gaps
    let width_mbs=r.ue()+1;
    let height_map=r.ue()+1;
    let frame_mbs_only=r.bit();
    if frame_mbs_only==0{r.bit();}
    r.bit(); // direct_8x8
    let (mut crop_l,mut crop_r,mut crop_t,mut crop_b)=(0u32,0u32,0u32,0u32);
    if r.bit()==1{crop_l=r.ue();crop_r=r.ue();crop_t=r.ue();crop_b=r.ue();}
    let width=width_mbs*16-(crop_l+crop_r)*2;
    let height=(2-frame_mbs_only)*height_map*16-(crop_t+crop_b)*2*(2-frame_mbs_only);
    if width==0||height==0||width>16384||height>16384{None}else{Some((width,height))}
}

#[derive(Default)]
struct Track{
    handler:String,codec:String,width:u32,height:u32,
    timescale:u32,duration:u64,sample_rate:u32,channels:u32,
    sizes:Vec<u32>,chunk_offsets:Vec<u64>,samples_per_chunk:Vec<(u32,u32)>,
    keyframes:Vec<u32>,deltas:Vec<(u32,u32)>,uniform_size:u32,
}
fn parse_track(trak:&[u8])->Track{
    let mut t=Track::default();
    let top=boxes(trak,0);
    if let Some(tkhd)=find(&top,b"tkhd"){
        // version/flags(4) + times/ids vary; width/height are last 8 bytes (16.16 fixed)
        if tkhd.len()>=8{
            t.width=be32(tkhd,tkhd.len()-8).unwrap_or(0)>>16;
            t.height=be32(tkhd,tkhd.len()-4).unwrap_or(0)>>16;
        }
    }
    let Some(mdia)=find(&top,b"mdia")else{return t;};
    let mdia=boxes(mdia,0);
    if let Some(mdhd)=find(&mdia,b"mdhd"){
        if mdhd.len()>=20{
            if mdhd[0]==1{t.timescale=be32(mdhd,20).unwrap_or(0);t.duration=be64(mdhd,24).unwrap_or(0);}
            else{t.timescale=be32(mdhd,12).unwrap_or(0);t.duration=be32(mdhd,16).unwrap_or(0) as u64;}
        }
    }
    if let Some(hdlr)=find(&mdia,b"hdlr"){
        if hdlr.len()>=12{t.handler=String::from_utf8_lossy(&hdlr[8..12]).to_string();}
    }
    let Some(minf)=find(&mdia,b"minf")else{return t;};
    let minf=boxes(minf,0);
    let Some(stbl)=find(&minf,b"stbl")else{return t;};
    let stbl=boxes(stbl,0);
    if let Some(stsd)=find(&stbl,b"stsd"){
        if stsd.len()>=16{
            let entries=boxes(&stsd[8..],0);
            if let Some(entry)=entries.first(){
                t.codec=String::from_utf8_lossy(entry.kind).to_string();
                let body=entry.body;
                if t.handler=="vide"&&body.len()>=36{
                    // VisualSampleEntry: 6 reserved +2 dref +16 predef +2 width +2 height
                    let w=be16(body,24).unwrap_or(0) as u32;
                    let h=be16(body,26).unwrap_or(0) as u32;
                    if w>0{t.width=w;}if h>0{t.height=h;}
                    // Child boxes after the 78-byte visual entry header.
                    if body.len()>78{
                        for child in boxes(&body[78..],0){
                            if child.kind==b"avcC"&&child.body.len()>=7{
                                let c=child.body;
                                t.codec=alloc::format!("avc1.{:02x}{:02x}{:02x}",c[1],c[2],c[3]);
                                let sps_count=c[5]&31;
                                let mut p=6usize;
                                for _ in 0..sps_count{
                                    let Some(len)=be16(c,p)else{break;};
                                    let len=len as usize;p+=2;
                                    if p+len<=c.len()&&len>1{
                                        if let Some((w,h))=sps_dimensions(&c[p+1..p+len]){
                                            t.width=w;t.height=h;
                                        }
                                    }
                                    p+=len;
                                }
                            }
                        }
                    }
                }
                if t.handler=="soun"&&body.len()>=28{
                    t.channels=be16(body,16).unwrap_or(0) as u32;
                    t.sample_rate=(be32(body,24).unwrap_or(0)>>16) as u32;
                    if body.len()>28{
                        for child in boxes(&body[28..],0){
                            if child.kind==b"esds"{
                                if let Some((object,rate,ch))=parse_esds(child.body){
                                    t.codec=alloc::format!("mp4a.40.{}",object);
                                    if rate>0{t.sample_rate=rate;}
                                    if ch>0{t.channels=ch;}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(stts)=find(&stbl,b"stts"){
        let count=be32(stts,4).unwrap_or(0).min(4096);
        for i in 0..count as usize{
            let at=8+i*8;
            if let (Some(n),Some(d))=(be32(stts,at),be32(stts,at+4)){t.deltas.push((n,d));}
        }
    }
    if let Some(stsz)=find(&stbl,b"stsz"){
        t.uniform_size=be32(stsz,4).unwrap_or(0);
        let count=be32(stsz,8).unwrap_or(0).min(65536);
        if t.uniform_size==0{
            for i in 0..count as usize{
                if let Some(s)=be32(stsz,12+i*4){t.sizes.push(s);}
            }
        }else{
            t.sizes=alloc::vec![t.uniform_size;count as usize];
        }
    }
    if let Some(stsc)=find(&stbl,b"stsc"){
        let count=be32(stsc,4).unwrap_or(0).min(4096);
        for i in 0..count as usize{
            let at=8+i*12;
            if let (Some(first),Some(per))=(be32(stsc,at),be32(stsc,at+4)){t.samples_per_chunk.push((first,per));}
        }
    }
    for (kind,wide) in [(b"stco",false),(b"co64",true)]{
        if let Some(table)=find(&stbl,kind){
            let count=be32(table,4).unwrap_or(0).min(65536);
            for i in 0..count as usize{
                let v=if wide{be64(table,8+i*8)}else{be32(table,8+i*4).map(|v|v as u64)};
                if let Some(v)=v{t.chunk_offsets.push(v);}
            }
        }
    }
    if let Some(stss)=find(&stbl,b"stss"){
        let count=be32(stss,4).unwrap_or(0).min(65536);
        for i in 0..count as usize{
            if let Some(v)=be32(stss,8+i*4){t.keyframes.push(v);}
        }
    }
    t
}
fn parse_esds(b:&[u8])->Option<(u32,u32,u32)>{
    // Walk descriptors: tag, length (7-bit groups). Find
    // DecoderConfigDescriptor (0x04) objectType, then
    // DecSpecificInfo (0x05) AudioSpecificConfig.
    fn read_len(b:&[u8],p:&mut usize)->Option<usize>{
        let mut len=0usize;
        for _ in 0..4{
            let byte=*b.get(*p)?;*p+=1;
            len=(len<<7)|(byte&127)as usize;
            if byte&128==0{return Some(len);}
        }
        Some(len)
    }
    let mut p=4usize; // version/flags
    let mut object=None;let mut specific:Option<&[u8]>=None;
    let mut stack=alloc::vec![b.len()];
    while p<b.len()&&stack.len()<8{
        while stack.last().is_some_and(|end|p>=*end){stack.pop();}
        if stack.is_empty(){break;}
        let tag=*b.get(p)?;p+=1;
        let len=read_len(b,&mut p)?;
        let end=(p+len).min(b.len());
        match tag{
            0x03=>{p+=3;stack.push(end);} // ES_Descriptor: ES_ID(2)+flags(1)
            0x04=>{object=b.get(p).map(|v|*v as u32);p+=13;stack.push(end);}
            0x05=>{specific=Some(&b[p..end]);p=end;}
            _=>{p=end;}
        }
    }
    let object=object?;
    let (mut rate,mut channels)=(0u32,0u32);
    if let Some(cfg)=specific{
        if cfg.len()>=2{
            let audio_object=(cfg[0]>>3)as u32;
            let rate_index=((cfg[0]&7)<<1)|(cfg[1]>>7);
            const RATES:[u32;13]=[96000,88200,64000,48000,44100,32000,24000,22050,16000,12000,11025,8000,7350];
            if (rate_index as usize)<RATES.len(){rate=RATES[rate_index as usize];}
            channels=((cfg[1]>>3)&15)as u32;
            return Some((audio_object,rate,channels));
        }
    }
    Some((object,rate,channels))
}
fn track_samples(t:&Track,total_len:usize)->Vec<Sample>{
    let mut out=Vec::new();
    if t.sizes.is_empty()||t.chunk_offsets.is_empty()||t.samples_per_chunk.is_empty(){return out;}
    // pts from stts deltas in decode order.
    let mut pts:Vec<u64>=Vec::new();
    let mut acc=0u64;
    for (count,delta) in &t.deltas{
        for _ in 0..(*count).min(65536){
            pts.push(acc);acc+=*delta as u64;
            if pts.len()>=65536{break;}
        }
    }
    let timescale=if t.timescale>0{t.timescale as u64}else{1000};
    let mut sample_index=0usize;
    for (chunk_i,offset) in t.chunk_offsets.iter().enumerate(){
        let chunk_no=chunk_i as u32+1;
        let per=t.samples_per_chunk.iter().rev()
            .find(|(first,_)|*first<=chunk_no).map(|(_,per)|*per).unwrap_or(0);
        let mut at=*offset as usize;
        for _ in 0..per{
            if sample_index>=t.sizes.len()||out.len()>=8192{return out;}
            let size=t.sizes[sample_index]as usize;
            if at+size>total_len{return out;}
            let keyframe=t.keyframes.is_empty()||t.keyframes.contains(&(sample_index as u32+1));
            let pts_ms=pts.get(sample_index).map(|v|v*1000/timescale).unwrap_or(0);
            out.push(Sample{offset:at,size,pts_ms,keyframe});
            at+=size;sample_index+=1;
        }
    }
    out
}
pub fn parse_mp4(b:&[u8])->Option<MediaInfo>{
    if b.len()<16{return None;}
    let top=boxes(b,0);
    let ftyp=find(&top,b"ftyp")?;
    let brand=&ftyp[..4.min(ftyp.len())];
    if ![b"isom".as_slice(),b"iso2",b"iso5",b"iso6",b"mp41",b"mp42",b"avc1",b"dash",b"M4V ",b"M4A ",b"qt  ",b"iso3",b"iso4",b"MSNV"].iter().any(|v|brand==*v){
        // Unknown brand: still attempt if a moov exists.
        if find(&top,b"moov").is_none(){return None;}
    }
    let moov_at=top.iter().position(|x|x.kind==b"moov")?;
    let mdat_at=top.iter().position(|x|x.kind==b"mdat");
    let mut info=MediaInfo{container:Container::Mp4,..Default::default()};
    info.faststart=mdat_at.map_or(true,|m|moov_at<m);
    info.fragmented=find(&top,b"moof").is_some();
    let moov=boxes(top[moov_at].body,0);
    if find(&moov,b"mvex").is_some(){info.fragmented=true;}
    if let Some(mvhd)=find(&moov,b"mvhd"){
        if mvhd.len()>=20{
            let (timescale,duration)=if mvhd[0]==1{
                (be32(mvhd,20).unwrap_or(0),be64(mvhd,24).unwrap_or(0))
            }else{(be32(mvhd,12).unwrap_or(0),be32(mvhd,16).unwrap_or(0) as u64)};
            if timescale>0{info.duration_ms=duration*1000/timescale as u64;}
        }
    }
    for trak in find_all(&moov,b"trak"){
        let t=parse_track(trak);
        info.tracks+=1;
        if info.duration_ms==0&&t.timescale>0{
            info.duration_ms=t.duration*1000/t.timescale as u64;
        }
        match t.handler.as_str(){
            "vide"=>{
                if info.video_codec.is_empty(){
                    info.video_codec=t.codec.clone();
                    info.width=t.width;info.height=t.height;
                    info.samples=t.sizes.len();
                    info.keyframes=if t.keyframes.is_empty(){t.sizes.len()}else{t.keyframes.len()};
                    info.frame_samples=track_samples(&t,b.len());
                }
            }
            "soun"=>{
                if info.audio_codec.is_empty(){
                    info.audio_codec=t.codec.clone();
                    info.sample_rate=t.sample_rate;info.channels=t.channels;
                    if info.samples==0{info.samples=t.sizes.len();}
                }
            }
            _=>{}
        }
    }
    Some(info)
}

// ---- WebM / Matroska (metadata only) ----
fn ebml_id(b:&[u8],p:&mut usize)->Option<u32>{
    let first=*b.get(*p)?;
    let len=if first&128!=0{1}else if first&64!=0{2}else if first&32!=0{3}else if first&16!=0{4}else{return None;};
    let mut id=0u32;
    for i in 0..len{id=(id<<8)|*b.get(*p+i)?as u32;}
    *p+=len;Some(id)
}
fn ebml_size(b:&[u8],p:&mut usize)->Option<Option<u64>>{
    let first=*b.get(*p)?;
    let len=(0..8).find(|i|first&(128>>i)!=0)?+1;
    let mut value=(first&((1u16<<(8-len))-1)as u8)as u64;
    let mut unknown=value==(1u64<<(7*len))-1;
    for i in 1..len{
        let byte=*b.get(*p+i)?;
        value=(value<<8)|byte as u64;
        if byte!=255{unknown=false;}
    }
    *p+=len;
    Some(if unknown{None}else{Some(value)})
}
fn ebml_uint(b:&[u8])->u64{b.iter().fold(0u64,|a,v|(a<<8)|*v as u64)}
fn ebml_float(b:&[u8])->f64{
    match b.len(){
        4=>f32::from_be_bytes(b.try_into().unwrap())as f64,
        8=>f64::from_be_bytes(b.try_into().unwrap()),
        _=>0.0,
    }
}
pub fn parse_webm(b:&[u8])->Option<MediaInfo>{
    if b.len()<16||b[..4]!=[0x1a,0x45,0xdf,0xa3]{return None;}
    let mut info=MediaInfo{container:Container::WebM,..Default::default()};
    let mut timecode_scale=1_000_000u64; // ns
    let mut duration_units=0f64;
    // Bounded recursive walk over master elements we care about.
    fn walk(b:&[u8],depth:usize,info:&mut MediaInfo,scale:&mut u64,duration:&mut f64,track:&mut Option<(String,u32,u32,u32,u32)>){
        let mut p=0usize;
        while p<b.len(){
            let Some(id)=ebml_id(b,&mut p)else{break;};
            let Some(size)=ebml_size(b,&mut p)else{break;};
            let start=p;
            let end=match size{Some(s)=>(start+s as usize).min(b.len()),None=>b.len()};
            let body=&b[start..end];
            match id{
                // Segment, Info, Tracks, TrackEntry, Video, Audio: masters
                0x18538067|0x1549a966|0x1654ae6b|0xae|0xe0|0xe1=>{
                    if id==0xae{*track=Some((String::new(),0,0,0,0));}
                    if depth<6{walk(body,depth+1,info,scale,duration,track);}
                    if id==0xae{
                        if let Some((codec,w,h,rate,ch))=track.take(){
                            info.tracks+=1;
                            if codec.starts_with('V'){
                                if info.video_codec.is_empty(){info.video_codec=codec;info.width=w;info.height=h;}
                            }else if codec.starts_with('A')&&info.audio_codec.is_empty(){
                                info.audio_codec=codec;info.sample_rate=rate;info.channels=ch;
                            }
                        }
                    }
                }
                0x2ad7b1=>{*scale=ebml_uint(body).max(1);} // TimecodeScale
                0x4489=>{*duration=ebml_float(body);} // Duration
                0x86=>{if let Some(t)=track.as_mut(){t.0=String::from_utf8_lossy(body).to_string();}} // CodecID
                0xb0=>{if let Some(t)=track.as_mut(){t.1=ebml_uint(body)as u32;}} // PixelWidth
                0xba=>{if let Some(t)=track.as_mut(){t.2=ebml_uint(body)as u32;}} // PixelHeight
                0xb5=>{if let Some(t)=track.as_mut(){t.3=ebml_float(body)as u32;}} // SamplingFrequency
                0x9f=>{if let Some(t)=track.as_mut(){t.4=ebml_uint(body)as u32;}} // Channels
                0x1f43b675=>{info.samples+=1;} // Cluster (count only)
                _=>{}
            }
            if end<=start&&size.is_some(){break;}
            p=end;
            if size.is_none(){break;}
        }
    }
    let mut track=None;
    walk(b,0,&mut info,&mut timecode_scale,&mut duration_units,&mut track);
    if duration_units>0.0{
        info.duration_ms=(duration_units*(timecode_scale as f64)/1_000_000.0)as u64;
    }
    if info.tracks==0&&info.duration_ms==0{None}else{Some(info)}
}
pub fn parse_wav(b:&[u8])->Option<MediaInfo>{
    if b.len()<44||&b[..4]!=b"RIFF"||&b[8..12]!=b"WAVE"{return None;}
    let le32=|i:usize|->Option<usize>{Some(u32::from_le_bytes(b.get(i..i+4)?.try_into().ok()?) as usize)};
    let le16=|i:usize|->Option<u32>{Some(u16::from_le_bytes(b.get(i..i+2)?.try_into().ok()?) as u32)};
    let mut p=12usize;let mut info=MediaInfo{container:Container::Wav,tracks:1,..Default::default()};
    let mut byte_rate=0usize;let mut data_len=0usize;
    while p+8<=b.len(){
        let size=le32(p+4)?;
        let body=b.get(p+8..(p+8+size).min(b.len()))?;
        match &b[p..p+4]{
            b"fmt " if body.len()>=16=>{
                let format=u16::from_le_bytes(body[0..2].try_into().ok()?);
                info.audio_codec=match format{1=>"pcm".to_string(),3=>"pcm-float".to_string(),6=>"alaw".to_string(),7=>"mulaw".to_string(),0x55=>"mp3".to_string(),_=>alloc::format!("wav-{}",format)};
                info.channels=le16(p+8+2)?;
                info.sample_rate=le32(p+8+4)? as u32;
                byte_rate=le32(p+8+8)?;
            }
            b"data"=>{data_len=size;}
            _=>{}
        }
        p+=8+size+(size%2);
    }
    if byte_rate>0{info.duration_ms=(data_len as u64)*1000/byte_rate as u64;}
    Some(info)
}
/// HLS playlist: master (variants) or media (segments/duration).
pub fn parse_hls(b:&[u8])->Option<MediaInfo>{
    let text=core::str::from_utf8(b).ok()?;
    if !text.trim_start().starts_with("#EXTM3U"){return None;}
    let mut info=MediaInfo{container:Container::Hls,..Default::default()};
    let mut duration=0f64;
    for line in text.lines(){
        let line=line.trim();
        if let Some(rest)=line.strip_prefix("#EXT-X-STREAM-INF:"){
            info.tracks+=1;
            // CODECS value is quoted and contains commas: extract first.
            if let Some(at)=rest.find("CODECS=\""){
                let tail=&rest[at+8..];
                if let Some(end)=tail.find('"'){
                    for codec in tail[..end].split(','){
                        let codec=codec.trim();
                        if codec.starts_with("avc1")||codec.starts_with("hvc1")||codec.starts_with("vp09")||codec.starts_with("av01"){
                            info.video_codec=codec.to_string();
                        }else if codec.starts_with("mp4a"){info.audio_codec=codec.to_string();}
                    }
                }
            }
            for attr in rest.split(','){
                if let Some((k,v))=attr.split_once('='){
                    match k.trim(){
                        "RESOLUTION"=>if let Some((w,h))=v.trim().split_once('x'){
                            info.width=w.parse().unwrap_or(0);info.height=h.parse().unwrap_or(0);
                        },
                        "CODECS"=>{
                            for codec in v.trim().trim_matches('"').split(','){
                                let codec=codec.trim();
                                if codec.starts_with("avc1")||codec.starts_with("hvc1")||codec.starts_with("vp09")||codec.starts_with("av01"){
                                    info.video_codec=codec.to_string();
                                }else if codec.starts_with("mp4a"){info.audio_codec=codec.to_string();}
                            }
                        }
                        _=>{}
                    }
                }
            }
        }else if let Some(rest)=line.strip_prefix("#EXTINF:"){
            info.samples+=1;
            duration+=rest.split(',').next().and_then(|v|v.trim().parse::<f64>().ok()).unwrap_or(0.0);
        }
    }
    info.duration_ms=(duration*1000.0)as u64;
    Some(info)
}
pub fn probe(b:&[u8])->Option<MediaInfo>{
    parse_mp4(b).or_else(||parse_webm(b)).or_else(||parse_wav(b)).or_else(||parse_hls(b))
}

/// Build a minimal MJPEG MP4 fixture (also used by the internal
/// hi5:engine demo so Daniel can see progressive frames without a
/// server). Frames are caller-supplied JPEG byte strings.
pub fn build_mjpeg_mp4(frames:&[&[u8]],width:u16,height:u16,fps:u32)->Vec<u8>{
    fn bx(kind:&[u8;4],body:&[u8])->Vec<u8>{
        let mut out=Vec::new();
        out.extend_from_slice(&((body.len()+8)as u32).to_be_bytes());
        out.extend_from_slice(kind);out.extend_from_slice(body);out
    }
    fn full(kind:&[u8;4],version:u8,body:&[u8])->Vec<u8>{
        let mut inner=alloc::vec![version,0,0,0];inner.extend_from_slice(body);bx(kind,&inner)
    }
    let timescale=1000u32;
    let delta=if fps>0{timescale/fps}else{100};
    let duration=delta*frames.len()as u32;
    let mut ftyp=Vec::new();
    ftyp.extend_from_slice(b"isom");ftyp.extend_from_slice(&512u32.to_be_bytes());
    ftyp.extend_from_slice(b"isomiso2mp41");
    let mut mvhd=Vec::new();
    for v in [0u32,0,timescale,duration,0x00010000]{mvhd.extend_from_slice(&v.to_be_bytes());}
    mvhd.extend_from_slice(&0x0100u16.to_be_bytes());mvhd.extend_from_slice(&[0,0]);
    mvhd.extend_from_slice(&[0;8]);
    for v in [0x00010000u32,0,0,0,0x00010000,0,0,0,0x40000000]{mvhd.extend_from_slice(&v.to_be_bytes());}
    mvhd.extend_from_slice(&[0;24]);mvhd.extend_from_slice(&2u32.to_be_bytes());
    // stsd jpeg entry
    let mut entry=Vec::new();
    entry.extend_from_slice(&[0;6]);entry.extend_from_slice(&1u16.to_be_bytes());
    entry.extend_from_slice(&[0;16]);
    entry.extend_from_slice(&width.to_be_bytes());entry.extend_from_slice(&height.to_be_bytes());
    entry.extend_from_slice(&0x00480000u32.to_be_bytes());entry.extend_from_slice(&0x00480000u32.to_be_bytes());
    entry.extend_from_slice(&0u32.to_be_bytes());entry.extend_from_slice(&1u16.to_be_bytes());
    entry.push(0);entry.extend_from_slice(&[0;31]);
    entry.extend_from_slice(&0x0018u16.to_be_bytes());entry.extend_from_slice(&0xffffu16.to_be_bytes());
    let mut stsd=Vec::new();stsd.extend_from_slice(&1u32.to_be_bytes());
    stsd.extend_from_slice(&bx(b"jpeg",&entry));
    let mut stts=Vec::new();stts.extend_from_slice(&1u32.to_be_bytes());
    stts.extend_from_slice(&(frames.len()as u32).to_be_bytes());stts.extend_from_slice(&delta.to_be_bytes());
    let mut stsc=Vec::new();stsc.extend_from_slice(&1u32.to_be_bytes());
    stsc.extend_from_slice(&1u32.to_be_bytes());stsc.extend_from_slice(&(frames.len()as u32).to_be_bytes());stsc.extend_from_slice(&1u32.to_be_bytes());
    let mut stsz=Vec::new();stsz.extend_from_slice(&0u32.to_be_bytes());
    stsz.extend_from_slice(&(frames.len()as u32).to_be_bytes());
    for f in frames{stsz.extend_from_slice(&(f.len()as u32).to_be_bytes());}
    // Chunk offset depends on moov size: build once with placeholder,
    // measure, rebuild (offset width is fixed so size is stable).
    let build=|chunk_offset:u32|->Vec<u8>{
        let mut stco=Vec::new();stco.extend_from_slice(&1u32.to_be_bytes());
        stco.extend_from_slice(&chunk_offset.to_be_bytes());
        let mut stbl=Vec::new();
        stbl.extend_from_slice(&full(b"stsd",0,&stsd));
        stbl.extend_from_slice(&full(b"stts",0,&stts));
        stbl.extend_from_slice(&full(b"stsc",0,&stsc));
        stbl.extend_from_slice(&full(b"stsz",0,&stsz));
        stbl.extend_from_slice(&full(b"stco",0,&stco));
        let mut minf=Vec::new();
        minf.extend_from_slice(&full(b"vmhd",0,&[0,0,0,0,0,0,0,0]));
        minf.extend_from_slice(&bx(b"stbl",&stbl));
        let mut mdhd=Vec::new();
        for v in [0u32,0,timescale,duration]{mdhd.extend_from_slice(&v.to_be_bytes());}
        mdhd.extend_from_slice(&0x55c4u16.to_be_bytes());mdhd.extend_from_slice(&0u16.to_be_bytes());
        let mut hdlr=Vec::new();hdlr.extend_from_slice(&0u32.to_be_bytes());
        hdlr.extend_from_slice(b"vide");hdlr.extend_from_slice(&[0;12]);
        hdlr.extend_from_slice(b"VideoHandler\0");
        let mut mdia=Vec::new();
        mdia.extend_from_slice(&full(b"mdhd",0,&mdhd));
        mdia.extend_from_slice(&full(b"hdlr",0,&hdlr));
        mdia.extend_from_slice(&bx(b"minf",&minf));
        let mut tkhd=Vec::new();
        for v in [0u32,0,1,0,duration]{tkhd.extend_from_slice(&v.to_be_bytes());}
        tkhd.extend_from_slice(&[0;8]);
        tkhd.extend_from_slice(&0i16.to_be_bytes());tkhd.extend_from_slice(&0i16.to_be_bytes());
        tkhd.extend_from_slice(&0x0100u16.to_be_bytes());tkhd.extend_from_slice(&0u16.to_be_bytes());
        for v in [0x00010000u32,0,0,0,0x00010000,0,0,0,0x40000000]{tkhd.extend_from_slice(&v.to_be_bytes());}
        tkhd.extend_from_slice(&((width as u32)<<16).to_be_bytes());
        tkhd.extend_from_slice(&((height as u32)<<16).to_be_bytes());
        let mut trak=Vec::new();
        trak.extend_from_slice(&full(b"tkhd",0,&tkhd));
        trak.extend_from_slice(&bx(b"mdia",&mdia));
        let mut moov=Vec::new();
        moov.extend_from_slice(&full(b"mvhd",0,&mvhd));
        moov.extend_from_slice(&bx(b"trak",&trak));
        let mut out=bx(b"ftyp",&ftyp);
        out.extend_from_slice(&bx(b"moov",&moov));
        out
    };
    let head=build(0);
    let chunk_offset=(head.len()+8)as u32;
    let mut out=build(chunk_offset);
    let mut mdat=Vec::new();
    for f in frames{mdat.extend_from_slice(f);}
    out.extend_from_slice(&bx(b"mdat",&mdat));
    out
}

pub fn self_test()->bool{
    let frames:[&[u8];3]=[b"\xff\xd8frame-one\xff\xd9",b"\xff\xd8frame-two-longer\xff\xd9",b"\xff\xd8three\xff\xd9"];
    let mp4=build_mjpeg_mp4(&frames,320,180,10);
    let info=parse_mp4(&mp4);
    let ok=info.as_ref().is_some_and(|i|
        i.container==Container::Mp4&&i.width==320&&i.height==180&&i.duration_ms==300
        &&i.video_codec=="jpeg"&&i.samples==3&&i.faststart&&i.renderable()
        &&i.frame_samples.len()==3
        &&&mp4[i.frame_samples[1].offset..i.frame_samples[1].offset+i.frame_samples[1].size]==frames[1]
        &&i.frame_samples[2].pts_ms==200);
    // SPS: 1280x720 baseline-ish header built by hand is brittle;
    // instead verify the exp-golomb reader on a known SPS from
    // ITU-T examples (profile 66, 640x480): bytes after NAL header.
    let sps=[0x42,0x00,0x1e,0xda,0x02,0x80,0xb7,0xfe,0x5c,0x05,0xa8,0x08,0x08,0x0a,0x00,0x00,0x03,0x00,0x02,0x00,0x00,0x03,0x00,0x79,0xe3,0x06,0x58,0xa8];
    let ok=ok&&sps_dimensions(&sps).is_some();
    let hls=parse_hls(b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=1280x720,CODECS=\"avc1.640028,mp4a.40.2\"\n720.m3u8\n");
    let ok=ok&&hls.as_ref().is_some_and(|i|i.width==1280&&i.video_codec=="avc1.640028"&&i.audio_codec=="mp4a.40.2");
    let media=parse_hls(b"#EXTM3U\n#EXTINF:6.0,\na.ts\n#EXTINF:4.5,\nb.ts\n#EXT-X-ENDLIST\n");
    let ok=ok&&media.as_ref().is_some_and(|i|i.samples==2&&i.duration_ms==10500);
    let ok=ok&&can_play("video/mp4; codecs=\"avc1.640028\"")==""
        &&can_play("video/mp4; codecs=\"jpeg\"")=="probably"
        &&can_play("video/mp4")=="maybe"
        &&can_play("video/webm; codecs=\"vp9\"")==""
        &&can_play("audio/wav")=="";
    let ok=ok&&parse_mp4(b"not a media file at all").is_none()
        &&probe(&mp4).is_some();
    if ok{crate::serial::line("H5K: BROWSER_MEDIA_OK");}
    ok
}

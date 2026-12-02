// Bounded 160x90 silent AVI clips; no general-purpose media codec or sound card driver.
const VIDEO_W:usize=160;const VIDEO_H:usize=90;const VIDEO_BYTES:usize=VIDEO_W*VIDEO_H*3;
fn m32(b:&[u8],i:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?))}
fn m16(b:&[u8],i:usize)->Option<u16>{Some(u16::from_le_bytes(b.get(i..i.checked_add(2)?)?.try_into().ok()?))}
fn put32(b:&mut alloc::vec::Vec<u8>,v:u32){b.extend_from_slice(&v.to_le_bytes());}
fn media_chunk(b:&mut alloc::vec::Vec<u8>,k:&[u8;4],d:&[u8]){b.extend_from_slice(k);put32(b,d.len()as u32);b.extend_from_slice(d);if d.len()%2!=0{b.push(0);}}
fn media_list(b:&mut alloc::vec::Vec<u8>,k:&[u8;4],d:&[u8]){let mut v=k.to_vec();v.extend_from_slice(d);media_chunk(b,b"LIST",&v);}
fn encode_avi(frames:&[alloc::vec::Vec<u8>])->Option<alloc::vec::Vec<u8>>{
    if frames.is_empty()||frames.len()>4||frames.iter().any(|f|f.len()!=VIDEO_BYTES){return None;}
    let count=frames.len()as u32;let mut hd=alloc::vec::Vec::new();let mut av=alloc::vec::Vec::new();
    for v in [1_000_000u32,VIDEO_BYTES as u32,0,0x10,count,0,1,VIDEO_BYTES as u32,VIDEO_W as u32,VIDEO_H as u32,0,0,0,0]{put32(&mut av,v);}
    media_chunk(&mut hd,b"avih",&av);
    let mut sh=b"vidsDIB ".to_vec();for v in [0u32,0,0,1,1,0,count,VIDEO_BYTES as u32,u32::MAX,0]{put32(&mut sh,v);}
    for v in [0i16,0,VIDEO_W as i16,VIDEO_H as i16]{sh.extend_from_slice(&v.to_le_bytes());}
    let mut sf=alloc::vec::Vec::new();for v in [40u32,VIDEO_W as u32,VIDEO_H as u32]{put32(&mut sf,v);}sf.extend_from_slice(&1u16.to_le_bytes());sf.extend_from_slice(&24u16.to_le_bytes());for v in [0u32,VIDEO_BYTES as u32,0,0,0,0]{put32(&mut sf,v);}
    let mut stream=alloc::vec::Vec::new();media_chunk(&mut stream,b"strh",&sh);media_chunk(&mut stream,b"strf",&sf);media_list(&mut hd,b"strl",&stream);
    let mut body=b"AVI ".to_vec();media_list(&mut body,b"hdrl",&hd);
    let mut movi=alloc::vec::Vec::new();let mut index=alloc::vec::Vec::new();
    for f in frames{index.extend_from_slice(b"00db");for v in [0x10,4+movi.len()as u32,VIDEO_BYTES as u32]{put32(&mut index,v);}media_chunk(&mut movi,b"00db",f);}
    media_list(&mut body,b"movi",&movi);media_chunk(&mut body,b"idx1",&index);
    let mut out=alloc::vec::Vec::new();media_chunk(&mut out,b"RIFF",&body);if out.len()>crate::hi5fs::MAX_FILE{None}else{Some(out)}
}
fn decode_avi(b:&[u8])->Option<alloc::vec::Vec<Hi5Image>>{
    if b.len()>crate::hi5fs::MAX_FILE||b.get(..4)?!=b"RIFF"||b.get(8..12)?!=b"AVI "||m32(b,4)? as usize+8!=b.len(){return None;}
    let mut p=12;let mut frames=alloc::vec::Vec::new();
    while p+8<=b.len(){let len=m32(b,p+4)?as usize;let end=p.checked_add(8)?.checked_add(len)?;let chunk=b.get(p+8..end)?;
        if b.get(p..p+4)?==b"LIST"&&chunk.get(..4)?==b"movi"{let mut q=4;while q+8<=chunk.len(){let n=m32(chunk,q+4)?as usize;let e=q.checked_add(8)?.checked_add(n)?;let raw=chunk.get(q+8..e)?;if chunk.get(q..q+4)?!=b"00db"||n!=VIDEO_BYTES||frames.len()>=4{return None;}
            let mut rgb=alloc::vec![0;VIDEO_BYTES];for y in 0..VIDEO_H{for x in 0..VIDEO_W{let i=((VIDEO_H-1-y)*VIDEO_W+x)*3;let j=(y*VIDEO_W+x)*3;rgb[j..j+3].copy_from_slice(&[raw[i+2],raw[i+1],raw[i]]);}}frames.push(Hi5Image{w:VIDEO_W,h:VIDEO_H,rgb});q=e+(n%2);
        }if q!=chunk.len(){return None;}}p=end+(len%2);
    }
    if frames.is_empty()||p!=b.len(){return None;}
    let raw:alloc::vec::Vec<_>=frames.iter().map(|f|f.bmp()[54..].to_vec()).collect();if encode_avi(&raw)?.as_slice()!=b{return None;}Some(frames)
}
fn wav_info(b:&[u8])->Option<(u16,u32,u16,usize,u32)>{
    if b.get(..4)?!=b"RIFF"||b.get(8..12)?!=b"WAVE"||m32(b,4)? as usize+8>b.len(){return None;}let mut p=12;let mut fmt=None;let mut data=None;
    while p+8<=b.len(){let n=m32(b,p+4)?as usize;let end=p.checked_add(8)?.checked_add(n)?;let v=b.get(p+8..end)?;
        if b.get(p..p+4)?==b"fmt "&&n>=16&&m16(v,0)?==1{let ch=m16(v,2)?;let rate=m32(v,4)?;let bits=m16(v,14)?;if !(1..=2).contains(&ch)||!(8000..=96000).contains(&rate)||!matches!(bits,8|16)||m16(v,12)?!=ch*(bits/8){return None;}fmt=Some((ch,rate,bits));}
        if b.get(p..p+4)?==b"data"{data=Some(v);}p=end+(n%2);
    }
    let(ch,rate,bits)=fmt?;let v=data?;let block=ch as usize*bits as usize/8;if v.len()%block!=0{return None;}
    let peak=if bits==8{v.iter().map(|&x|(x as i32-128).unsigned_abs()*256).max().unwrap_or(0)}else{v.chunks_exact(2).map(|x|(i16::from_le_bytes([x[0],x[1]])as i32).unsigned_abs()).max().unwrap_or(0)};
    Some((ch,rate,bits,v.len()/block,peak))
}
fn media_pci_count()->usize{
    let mut n=0;for bus in 0..=255u32{for dev in 0..32u32{for fun in 0..8u32{let b=0x80000000|(bus<<16)|(dev<<11)|(fun<<8);crate::platform::out32(0xcf8,b);let id=crate::platform::input32(0xcfc);if id&0xffff==0xffff{if fun==0{break;}continue;}crate::platform::out32(0xcf8,b|8);let class=crate::platform::input32(0xcfc)>>24;if class==4{n+=1;}crate::platform::out32(0xcf8,b|12);if fun==0&&crate::platform::input32(0xcfc)&(1<<23)==0{break;}}}}n
}
fn speaker_on(){let div=1193182u32/440;crate::platform::out(0x43,0xb6);crate::platform::out(0x42,div as u8);crate::platform::out(0x42,(div>>8)as u8);let v=crate::platform::input(0x61);crate::platform::out(0x61,v|3);}
fn speaker_off(){let v=crate::platform::input(0x61);crate::platform::out(0x61,v&!3);}
fn media_test()->bool{
    let mut fmt=alloc::vec::Vec::new();fmt.extend_from_slice(&1u16.to_le_bytes());fmt.extend_from_slice(&1u16.to_le_bytes());for v in [8000u32,16000]{put32(&mut fmt,v);}fmt.extend_from_slice(&2u16.to_le_bytes());fmt.extend_from_slice(&16u16.to_le_bytes());let mut body=b"WAVE".to_vec();media_chunk(&mut body,b"fmt ",&fmt);media_chunk(&mut body,b"data",&[0,0,0,128]);let mut wav=alloc::vec::Vec::new();media_chunk(&mut wav,b"RIFF",&body);if wav_info(&wav)!=Some((1,8000,16,2,32768)){return false;}
    let frames=alloc::vec![alloc::vec![17;VIDEO_BYTES],alloc::vec![42;VIDEO_BYTES]];let Some(b)=encode_avi(&frames)else{return false;};
    decode_avi(&b).is_some_and(|v|v.len()==2&&v[0].pixel(0,0)==[17;3]&&v[1].pixel(VIDEO_W-1,VIDEO_H-1)==[42;3])&&decode_avi(&b[..b.len()-1]).is_none()
}

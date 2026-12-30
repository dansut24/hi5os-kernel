//! Hi5Net: experimental polled E1000 with a TCP connection table and RX
//! demultiplexing. M2b stage 3b adds a cooperative parallel fetch
//! scheduler (per-connection BearSSL contexts, priority order, per-host
//! cap) on top of the stage 1 table. DHCP, DNS A lookup, IPv4 routing.
use crate::{platform as p,serial};
use core::{ptr,sync::atomic::{fence,Ordering}};
const N:usize=16;
const B:usize=2048;
const ZERO:[u8;4]=[0;4];
pub const MAX_BODY:usize=4*1024*1024;
pub const MAX_RESPONSE:usize=MAX_BODY+128*1024;
// Stage 4 streaming parse hook: called with (request URL, decoded body
// prefix, status, metadata) as document bytes arrive, throttled by
// decoded growth. Preview only; see http::partial_body.
pub type StreamHook<'a>=&'a mut dyn FnMut(&[u8],&[u8],u16,crate::http::Metadata);
#[repr(C,align(128))]struct Descs([u8;N*16]);
#[repr(C,align(4096))]struct Buffers([u8;N*B]);
static mut RX:Descs=Descs([0;N*16]);
static mut TX:Descs=Descs([0;N*16]);
static mut RB:Buffers=Buffers([0;N*B]);
static mut TB:Buffers=Buffers([0;N*B]);
fn rd(a:usize)->u32{unsafe{ptr::read_volatile(a as *const u32)}}
fn wr(a:usize,v:u32){unsafe{ptr::write_volatile(a as *mut u32,v)}}
fn pci(b:u32,o:u32)->u32{p::out32(0xcf8,b|o);p::input32(0xcfc)}
fn pci_wr(b:u32,o:u32,v:u32){p::out32(0xcf8,b|o);p::out32(0xcfc,v);}
fn be16(b:&[u8],i:usize)->u16{u16::from_be_bytes([b[i],b[i+1]])}
fn be32(b:&[u8],i:usize)->u32{u32::from_be_bytes([b[i],b[i+1],b[i+2],b[i+3]])}
fn put16(b:&mut[u8],i:usize,v:u16){b[i..i+2].copy_from_slice(&v.to_be_bytes());}
fn put32(b:&mut[u8],i:usize,v:u32){b[i..i+4].copy_from_slice(&v.to_be_bytes());}
fn sum(b:&[u8])->u32{let mut s=0;let mut i=0;while i+1<b.len(){s+=be16(b,i)as u32;i+=2;}if i<b.len(){s+=(b[i]as u32)<<8;}s}
fn fold(mut s:u32)->u16{while s>>16!=0{s=(s&65535)+(s>>16);}!(s as u16)}
fn tcp_sum(src:[u8;4],dst:[u8;4],b:&[u8])->u16{fold(sum(&src)+sum(&dst)+6+b.len()as u32+sum(b))}
fn before(deadline:u64)->bool{!crate::desktop::browser_poll()&&p::ticks()<deadline}
const E1000_82540:u32=0x100e8086;
const E1000_82545:u32=0x100f8086;
pub fn supported_adapter(id:u32)->bool{matches!(id,E1000_82540|E1000_82545)}
pub fn adapter_supported()->bool{adapter_id().is_some_and(supported_adapter)}
pub fn adapter_id()->Option<u32>{let mut found=None;for d in 0..32u32{for f in 0..8u32{let b=0x80000000|(d<<11)|(f<<8);let id=pci(b,0);if id&0xffff==0xffff||pci(b,8)>>24!=2{continue;}if supported_adapter(id){return Some(id);}if found.is_none(){found=Some(id);}}}found}
pub fn adapter_label()->&'static str{match adapter_id(){Some(E1000_82540)=>"Intel E1000 82540EM (supported)",Some(E1000_82545)=>"Intel E1000 82545EM (supported)",Some(0x10d38086)=>"Intel E1000E (not supported yet)",Some(0x07b015ad)=>"VMXNET3 (not supported yet)",Some(_)=>"Other network adapter (unsupported)",None=>"No network adapter detected"}}
pub fn log_adapters(){for d in 0..32u32{for f in 0..8u32{let b=0x80000000|(d<<11)|(f<<8);let id=pci(b,0);if id&0xffff!=0xffff&&pci(b,8)>>24==2{serial::metric("H5K: NETWORK_PCI_ID=",id as u64);}}}serial::line(adapter_label());}
fn valid_mac(mac:[u8;6])->bool{mac!=[0;6]&&mac!=[255;6]&&mac[0]&1==0}
fn rar_mac(base:usize)->Option<[u8;6]>{let a=rd(base+0x5400).to_le_bytes();let b=rd(base+0x5404);let mac=[a[0],a[1],a[2],a[3],b as u8,(b>>8)as u8];(b&(1<<31)!=0&&valid_mac(mac)).then_some(mac)}
// Only low, identity-mapped MMIO; accept a 64-bit BAR if its high word is zero.
fn mmio_base(bar:u32,high:u32)->Option<usize>{let base=(bar&!15)as usize;if bar&1!=0||!matches!(bar&6,0|4)||(bar&6==4&&high!=0)||base<0x8000_0000||base>0xfffe_0000||base&0x1ffff!=0{return None;}Some(base)}
#[derive(Clone,Copy)]struct DnsEntry{host:[u8;253],len:usize,ip:[u8;4],expires:u64}
const EMPTY_DNS:DnsEntry=DnsEntry{host:[0;253],len:0,ip:[0;4],expires:0};
const DNS_CACHE_CAP:usize=16;
fn dns_cached(entries:&[DnsEntry],host:&[u8],now:u64)->Option<[u8;4]>{entries.iter().find(|e|e.len>0&&e.expires>now&&e.host[..e.len].eq_ignore_ascii_case(host)).map(|e|e.ip)}
fn dns_store(entries:&mut[DnsEntry],host:&[u8],ip:[u8;4],ttl:u32,now:u64){
    if host.is_empty()||host.len()>253||ttl==0||entries.is_empty(){return;}
    let i=entries.iter().position(|e|e.host[..e.len].eq_ignore_ascii_case(host)).or_else(||entries.iter().position(|e|e.len==0||e.expires<=now)).unwrap_or_else(||entries.iter().enumerate().min_by_key(|(_,e)|e.expires).unwrap().0);
    let mut e=EMPTY_DNS;e.host[..host.len()].copy_from_slice(host);e.len=host.len();e.ip=ip;e.expires=now.saturating_add(u64::from(ttl.min(300))*100);entries[i]=e;
}
// One idle keep-alive connection (M2a). Since M2b stage 3b the TLS
// session lives in its own BearSSL context (tls_id, -1 when plain), so a
// parked secure connection survives other handshakes and parallel fetches.
struct CachedConn{host:[u8;253],host_len:usize,port:u16,secure:bool,mac:[u8;6],ip:[u8;4],local_port:u16,seq:u32,remote:u32,stash:[u8;B],stash_pos:usize,stash_len:usize,left:[u8;B],left_len:usize,expires:u64,tls_id:i32}
// M2b stage 1 connection table. Conn is plain state with no borrow of Nic;
// Nic::poll() is the only reader of the RX ring and demultiplexes segments
// by (local_port, remote_ip, remote_port) into per-connection buffers.
// Tcp is an index handle into this table. Still one active fetch: the
// scheduler that drives several table entries at once is M2b stage 2, and
// the parked keep-alive connection stays in CachedConn until stage 6.
const MAX_CONN:usize=4;
const RX_CAP:usize=8192;
#[derive(Clone,Copy,PartialEq)]enum ConnState{Closed,SynSent,Established,FinWait}
struct Conn{state:ConnState,local_port:u16,remote_ip:[u8;4],remote_port:u16,mac:[u8;6],seq:u32,acked:u32,remote:u32,peer_fin:bool,fin_acked:bool,rst:bool,synack:bool,ack_failed:bool,rx:[u8;RX_CAP],rx_pos:usize,rx_len:usize}
const EMPTY_CONN:Conn=Conn{state:ConnState::Closed,local_port:0,remote_ip:ZERO,remote_port:0,mac:[0;6],seq:0,acked:0,remote:0,peer_fin:false,fin_acked:false,rst:false,synack:false,ack_failed:false,rx:[0;RX_CAP],rx_pos:0,rx_len:0};
fn conn_index(conns:&[Conn;MAX_CONN],local_port:u16,ip:[u8;4],port:u16)->Option<usize>{conns.iter().position(|c|c.state!=ConnState::Closed&&c.local_port==local_port&&c.remote_ip==ip&&c.remote_port==port)}
struct CacheEntry{url:alloc::vec::Vec<u8>,body:alloc::vec::Vec<u8>,expires:u64,etag:alloc::vec::Vec<u8>,meta:crate::http::Metadata}
struct WsConn{id:u64,conn:usize,tls:i32,secure:bool,open:bool,rx:alloc::vec::Vec<u8>,out:alloc::vec::Vec<u8>,frag:alloc::vec::Vec<u8>,frag_op:u8,events:alloc::vec::Vec<(u8,alloc::vec::Vec<u8>)>,close_sent:bool,dead:bool}
fn ws_frame(opcode:u8,payload:&[u8])->alloc::vec::Vec<u8>{
    let mut mask=[0u8;4];
    if !crate::security::random(&mut mask){mask=[0x48,0x69,0x35,0x21];}
    let mut out=alloc::vec::Vec::with_capacity(payload.len()+14);
    out.push(0x80|opcode);
    if payload.len()<126{out.push(0x80|payload.len()as u8);}
    else if payload.len()<=65535{out.push(0x80|126);out.extend_from_slice(&(payload.len()as u16).to_be_bytes());}
    else{out.push(0x80|127);out.extend_from_slice(&(payload.len()as u64).to_be_bytes());}
    out.extend_from_slice(&mask);
    for (i,b) in payload.iter().enumerate(){out.push(b^mask[i%4]);}
    out
}
pub struct Nic{pub jar:crate::cookies::Jar,pub adblock:bool,pub blocked:u64,cache:alloc::vec::Vec<CacheEntry>,pub cache_hits:u64,last_headers:alloc::vec::Vec<(alloc::vec::Vec<u8>,alloc::vec::Vec<u8>)>,last_redirect_preserve:bool,dns_cache:[DnsEntry;DNS_CACHE_CAP],cached:Option<CachedConn>,prefetch:alloc::vec::Vec<(alloc::vec::Vec<u8>,alloc::vec::Vec<u8>)>,conns:[Conn;MAX_CONN],base:usize,mac:[u8;6],rx:usize,tx:usize,next_seq:u32,next_port:u16,ip:[u8;4],mask:[u8;4],gateway:[u8;4],dns:[u8;4],until:u64,fetch_seq:u64,t_dns:u64,t_dns_hit:bool,t_arp:u64,t_tcp:u64,top_url:alloc::vec::Vec<u8>,initiator_url:alloc::vec::Vec<u8>,last_csp:alloc::vec::Vec<alloc::vec::Vec<u8>>,ws:alloc::vec::Vec<WsConn>}
impl Nic{
    pub fn open()->Option<Self>{
        for d in 0..32u32{for f in 0..8u32{
            let b=0x80000000|(d<<11)|(f<<8);
            let id=pci(b,0);if !supported_adapter(id)||pci(b,8)>>24!=2{continue;}
            let bar=pci(b,0x10);let high=if bar&6==4{pci(b,0x14)}else{0};
            let Some(base)=mmio_base(bar,high)else{serial::line("H5K: E1000_BAR_UNSUPPORTED");continue;};
            serial::metric("H5K: E1000_SELECTED_PCI_ID=",id as u64);
            serial::metric("H5K: E1000_MMIO_BASE=",base as u64);
            let command=pci(b,4);pci_wr(b,4,(command&0xffff)|6);
            let before_reset=if id==E1000_82545{rar_mac(base)}else{None};
            wr(base+0xd8,u32::MAX);let _=rd(base+0xc0);
            wr(base,rd(base)|(1<<26));let mut reset=false;
            for _ in 0..2_000_000{if rd(base)&(1<<26)==0{reset=true;break;}}
            if !reset{serial::line("H5K: E1000_RESET_TIMEOUT");return None;}
            wr(base+0xd8,u32::MAX);let _=rd(base+0xc0);
            // VMware 82545EM can expose its assigned MAC directly in RAR0.
            // Prefer that source instead of assuming the 82540 EEPROM model.
            let mac=if let Some(mac)=if id==E1000_82545{rar_mac(base).or(before_reset)}else{None}{serial::line("H5K: E1000_MAC_FROM_RAR");mac}else{
                let mut mac=[0;6];let mut eeprom=true;
                for i in 0..3{wr(base+0x14,1|((i as u32)<<8));let mut done=false;for _ in 0..100000{let v=rd(base+0x14);if v&16!=0{mac[i*2]=(v>>16)as u8;mac[i*2+1]=(v>>24)as u8;done=true;break;}}if !done{eeprom=false;break;}}
                if eeprom&&valid_mac(mac){serial::line("H5K: E1000_MAC_FROM_EEPROM");mac}else if let Some(mac)=rar_mac(base){serial::line("H5K: E1000_MAC_FROM_RAR");mac}else{serial::line("H5K: E1000_MAC_UNAVAILABLE");return None;}
            };
            wr(base+0x5400,u32::from_le_bytes([mac[0],mac[1],mac[2],mac[3]]));
            wr(base+0x5404,u16::from_le_bytes([mac[4],mac[5]])as u32|(1<<31));
            unsafe{
                let rx=ptr::addr_of_mut!(RX.0).cast::<u8>();let tx=ptr::addr_of_mut!(TX.0).cast::<u8>();
                let rb=ptr::addr_of_mut!(RB.0).cast::<u8>();let tb=ptr::addr_of_mut!(TB.0).cast::<u8>();
                if [rx,tx,rb,tb].iter().any(|v|*v as usize>0xffff_0000){return None;}
                ptr::write_bytes(rx,0,N*16);ptr::write_bytes(tx,0,N*16);
                for i in 0..N{ptr::write_unaligned(rx.add(i*16).cast::<u64>(),rb.add(i*B)as u64);ptr::write_unaligned(tx.add(i*16).cast::<u64>(),tb.add(i*B)as u64);tx.add(i*16+12).write(1);}
                fence(Ordering::SeqCst);
                wr(base+0x2800,rx as u32);wr(base+0x2804,0);wr(base+0x2808,(N*16)as u32);wr(base+0x2810,0);wr(base+0x2818,(N-1)as u32);
                wr(base+0x3800,tx as u32);wr(base+0x3804,0);wr(base+0x3808,(N*16)as u32);wr(base+0x3810,0);wr(base+0x3818,0);
            }
            wr(base+0x400,0);for i in 0..128{wr(base+0x5200+i*4,0);}
            wr(base,rd(base)|(1<<6)); // set link up
            wr(base+0x410,0x0060200a);
            wr(base+0x400,2|8|(0x10<<4)|(0x40<<12)); // TCTL
            wr(base+0x100,2|(1<<15)|(1<<26)); // RCTL: 2048 buffers, broadcast, strip CRC
            serial::line("H5K: E1000_READY");serial::line(if rd(base+8)&2!=0{"H5K: E1000_LINK_UP"}else{"H5K: E1000_LINK_DOWN"});return Some(Self{jar:crate::cookies::Jar::new(),adblock:true,blocked:0,cache:alloc::vec::Vec::new(),cache_hits:0,last_headers:alloc::vec::Vec::new(),last_redirect_preserve:false,dns_cache:[EMPTY_DNS;DNS_CACHE_CAP],cached:None,prefetch:alloc::vec::Vec::new(),conns:core::array::from_fn(|_|EMPTY_CONN),base,mac,rx:0,tx:0,next_seq:0x48350000,next_port:49152,ip:ZERO,mask:ZERO,gateway:ZERO,dns:ZERO,until:0,fetch_seq:0,t_dns:0,t_dns_hit:false,t_arp:0,t_tcp:0,top_url:alloc::vec::Vec::new(),initiator_url:alloc::vec::Vec::new(),last_csp:alloc::vec::Vec::new(),ws:alloc::vec::Vec::new()});
        }}None
    }
    fn send(&mut self,b:&[u8])->bool{
        if b.len()>1514{return false;}
        unsafe{
            let d=ptr::addr_of_mut!(TX.0).cast::<u8>().add(self.tx*16);
            let t=ptr::addr_of_mut!(TB.0).cast::<u8>().add(self.tx*B);
            let end=p::ticks()+100;
            while ptr::read_volatile(d.add(12))&1==0{if !before(end){return false;}p::wait_tick();}
            ptr::copy_nonoverlapping(b.as_ptr(),t,b.len());let len=b.len().max(60);if len>b.len(){ptr::write_bytes(t.add(b.len()),0,len-b.len());}
            ptr::write_unaligned(d.add(8).cast::<u16>(),len as u16);d.add(10).write(0);d.add(11).write(0x0b);ptr::write_volatile(d.add(12),0);
            fence(Ordering::SeqCst);self.tx=(self.tx+1)%N;wr(self.base+0x3818,self.tx as u32);
        }true
    }
    fn recv(&mut self,b:&mut[u8;B])->usize{
        unsafe{
            let d=ptr::addr_of_mut!(RX.0).cast::<u8>().add(self.rx*16);
            let status=ptr::read_volatile(d.add(12));if status&1==0{return 0;}
            fence(Ordering::SeqCst);
            let len=ptr::read_unaligned(d.add(8).cast::<u16>())as usize;
            let valid=status&2!=0&&ptr::read_volatile(d.add(13))==0&&len<=B&&len>=14;
            if valid{ptr::copy_nonoverlapping(ptr::addr_of!(RB.0).cast::<u8>().add(self.rx*B),b.as_mut_ptr(),len);}
            ptr::write_volatile(d.add(12),0);fence(Ordering::SeqCst);wr(self.base+0x2818,self.rx as u32);self.rx=(self.rx+1)%N;
            if valid{len}else{0}
        }
    }
    // Receive one frame, answering ARP and demultiplexing any TCP segment
    // into the connection table. Used by the ARP/DNS/DHCP wait loops so a
    // lookup issued while parallel connections are active cannot consume
    // (and lose) their segments.
    fn recv_dispatch(&mut self,r:&mut[u8;B])->usize{
        let n=self.recv(r);if n==0{return 0;}
        self.answer_arp(&r[..n]);
        if let Some((src,src_port,dst_port,seq,ack,flags,off,len))=self.parse_tcp(&r[..n]){
            if let Some(i)=conn_index(&self.conns,dst_port,src,src_port){
                let mut data=[0;B];data[..len].copy_from_slice(&r[off..off+len]);
                self.process(i,seq,ack,flags,&data[..len]);
            }
        }
        n
    }
    fn arp(&mut self,ip:[u8;4])->Option<[u8;6]>{
        let mut b=[0u8;42];b[..6].fill(255);b[6..12].copy_from_slice(&self.mac);put16(&mut b,12,0x806);
        put16(&mut b,14,1);put16(&mut b,16,0x800);b[18]=6;b[19]=4;put16(&mut b,20,1);b[22..28].copy_from_slice(&self.mac);b[28..32].copy_from_slice(&self.ip);b[38..42].copy_from_slice(&ip);
        let mut r=[0;B];
        for _ in 0..3{if !self.send(&b){return None;}let end=p::ticks()+100;
            while before(end){let n=self.recv_dispatch(&mut r);if n>=42&&be16(&r,12)==0x806&&be16(&r,14)==1&&be16(&r,16)==0x800&&r[18]==6&&r[19]==4&&be16(&r,20)==2&&r[28..32]==ip&&r[38..42]==self.ip&&r[32..38]==self.mac&&r[6..12]==r[22..28]{let mut m=[0;6];m.copy_from_slice(&r[22..28]);if m[0]&1==0&&m!=[0;6]{return Some(m);}}if n==0{p::wait_tick();}}
        }None
    }
    fn answer_arp(&mut self,r:&[u8]){
        if r.len()<42||be16(r,12)!=0x806||be16(r,14)!=1||be16(r,16)!=0x800||r[18]!=6||r[19]!=4||be16(r,20)!=1||r[38..42]!=self.ip||r[6..12]!=r[22..28]{return;}
        let mut a=[0u8;42];a[..6].copy_from_slice(&r[22..28]);a[6..12].copy_from_slice(&self.mac);put16(&mut a,12,0x806);put16(&mut a,14,1);put16(&mut a,16,0x800);a[18]=6;a[19]=4;put16(&mut a,20,2);a[22..28].copy_from_slice(&self.mac);a[28..32].copy_from_slice(&self.ip);a[32..42].copy_from_slice(&r[22..32]);let _=self.send(&a);
    }
    fn packet(&mut self,mac:[u8;6],ip:[u8;4],port:u16,local_port:u16,seq:u32,ack:u32,flags:u8,data:&[u8])->bool{
        if data.len()>1000{return false;}let mut b=[0u8;1054];let n=54+data.len();b[..6].copy_from_slice(&mac);b[6..12].copy_from_slice(&self.mac);put16(&mut b,12,0x800);
        b[14]=0x45;put16(&mut b,16,(40+data.len())as u16);put16(&mut b,20,0x4000);b[22]=64;b[23]=6;b[26..30].copy_from_slice(&self.ip);b[30..34].copy_from_slice(&ip);let cs=fold(sum(&b[14..34]));put16(&mut b,24,cs);
        put16(&mut b,34,local_port);put16(&mut b,36,port);put32(&mut b,38,seq);put32(&mut b,42,ack);b[46]=0x50;b[47]=flags;put16(&mut b,48,4096);b[54..n].copy_from_slice(data);
        let cs=tcp_sum(self.ip,ip,&b[34..n]);put16(&mut b,50,cs);self.send(&b[..n])
    }
    // Validate one inbound TCP segment and report its demultiplexing key
    // (source ip/port, destination local port) plus seq/ack/flags and the
    // payload range within the frame. Same checks the old per-connection
    // segment() applied, minus the tuple match, which conn_index now does.
    fn parse_tcp(&self,r:&[u8])->Option<([u8;4],u16,u16,u32,u32,u8,usize,usize)>{
        if r.len()<54||r[..6]!=self.mac||be16(r,12)!=0x800||r[14]>>4!=4||r[23]!=6||r[30..34]!=self.ip||be16(r,20)&0x3fff!=0{return None;}
        let ih=(r[14]&15)as usize*4;let total=be16(r,16)as usize;
        if ih<20||total<ih+20||14+total>r.len()||fold(sum(&r[14..14+ih]))!=0{return None;}
        let src:[u8;4]=r[26..30].try_into().ok()?;
        let t=&r[14+ih..14+total];let h=(t[12]>>4)as usize*4;
        if h<20||h>t.len()||tcp_sum(src,self.ip,t)!=0{return None;}
        Some((src,be16(t,0),be16(t,2),be32(t,4),be32(t,8),t[13],14+ih+h,total-ih-h))
    }
    // Drain the RX ring once (bounded by the ring depth), answer ARP and
    // demultiplex TCP segments into connection-table entries. Callers
    // never read the ring directly. Segments matching no entry are dropped
    // with no reply, as before. Stops early when an established entry's
    // buffer is nearly full so its reader can drain before more is taken
    // off the ring; the rest stays queued in the ring.
    fn poll(&mut self)->bool{
        let mut any=false;let mut r=[0;B];
        for _ in 0..N{
            if self.conns.iter().any(|c|c.state==ConnState::Established&&c.rx_len-c.rx_pos>RX_CAP-B){break;}
            let n=self.recv(&mut r);if n==0{break;}any=true;
            self.answer_arp(&r[..n]);
            if let Some((src,src_port,dst_port,seq,ack,flags,off,len))=self.parse_tcp(&r[..n]){
                if let Some(i)=conn_index(&self.conns,dst_port,src,src_port){
                    let mut data=[0;B];data[..len].copy_from_slice(&r[off..off+len]);
                    self.process(i,seq,ack,flags,&data[..len]);
                }
            }
        }any
    }
    // Per-connection segment handling with the pre-M2b semantics: in-order
    // data only, dup-ACK on a gap while established, established data must
    // acknowledge everything sent so far, close-wait data is discarded.
    fn process(&mut self,i:usize,s:u32,a:u32,f:u8,data:&[u8]){
        let c=&mut self.conns[i];
        let (mac,ip,port,local)=(c.mac,c.remote_ip,c.remote_port,c.local_port);
        match c.state{
            ConnState::SynSent=>{
                if f&4!=0&&f&16!=0&&a==c.seq.wrapping_add(1){c.rst=true;}
                else if f&0x12==0x12&&a==c.seq.wrapping_add(1){c.remote=s.wrapping_add(1);c.synack=true;c.state=ConnState::Established;}
            },
            ConnState::Established|ConnState::FinWait=>{
                if f&16!=0&&(a.wrapping_sub(c.acked)as i32)>0&&(a.wrapping_sub(c.seq)as i32)<=0{c.acked=a;}
                if f&4!=0{
                    if c.state==ConnState::FinWait||(f&16!=0&&a==c.seq){c.rst=true;}
                    return;
                }
                if c.state==ConnState::FinWait&&f&16!=0&&a==c.seq{c.fin_acked=true;}
                if c.state==ConnState::Established&&(f&16==0||(a.wrapping_sub(c.seq)as i32)>0){return;}
                if s!=c.remote{
                    if c.state==ConnState::Established{let (seq,remote)=(c.seq,c.remote);let _=self.packet(mac,ip,port,local,seq,remote,0x10,&[]);}
                    return;
                }
                if c.peer_fin{return;}
                let fin=f&1!=0;
                if data.is_empty()&&!fin{return;}
                if c.state==ConnState::Established{
                    if c.rx_pos>0{c.rx.copy_within(c.rx_pos..c.rx_len,0);c.rx_len-=c.rx_pos;c.rx_pos=0;}
                    if data.len()>RX_CAP-c.rx_len{
                        let (seq,remote)=(c.seq,c.remote);let _=self.packet(mac,ip,port,local,seq,remote,0x10,&[]);return;
                    }
                    c.rx[c.rx_len..c.rx_len+data.len()].copy_from_slice(data);c.rx_len+=data.len();
                }
                c.remote=c.remote.wrapping_add(data.len()as u32);
                if fin{c.remote=c.remote.wrapping_add(1);c.peer_fin=true;}
                let (seq,remote)=(c.seq,c.remote);
                if !self.packet(mac,ip,port,local,seq,remote,0x10,&[]){self.conns[i].ack_failed=true;}
            },
            ConnState::Closed=>{},
        }
    }
    fn alloc_conn(&mut self,state:ConnState,local_port:u16,mac:[u8;6],ip:[u8;4],port:u16,seq:u32,remote:u32)->Option<usize>{
        let i=self.conns.iter().position(|c|c.state==ConnState::Closed)?;
        self.conns[i]=Conn{state,local_port,remote_ip:ip,remote_port:port,mac,seq,acked:seq,remote,..EMPTY_CONN};
        Some(i)
    }
    pub fn link_up(&self)->bool{rd(self.base+8)&2!=0}
    pub fn config(&self)->([u8;4],[u8;4],[u8;4]){(self.ip,self.gateway,self.dns)}
    fn udp_send(&mut self,mac:[u8;6],src:[u8;4],dst:[u8;4],sp:u16,dp:u16,data:&[u8])->bool{
        if data.len()>1200{return false;}let mut b=[0;1242];let n=42+data.len();
        b[..6].copy_from_slice(&mac);b[6..12].copy_from_slice(&self.mac);put16(&mut b,12,0x800);b[14]=0x45;
        put16(&mut b,16,(28+data.len())as u16);b[22]=64;b[23]=17;b[26..30].copy_from_slice(&src);b[30..34].copy_from_slice(&dst);
        let c=fold(sum(&b[14..34]));put16(&mut b,24,c);put16(&mut b,34,sp);put16(&mut b,36,dp);put16(&mut b,38,(8+data.len())as u16);b[42..n].copy_from_slice(data);
        let c=fold(sum(&src)+sum(&dst)+17+(8+data.len())as u32+sum(&b[34..n]));put16(&mut b,40,if c==0{65535}else{c});self.send(&b[..n])
    }
    fn dhcp_send(&mut self,xid:u32,offer:Option<Lease>)->bool{
        let mut b=[0;300];b[0]=1;b[1]=1;b[2]=6;put32(&mut b,4,xid);put16(&mut b,10,0x8000);b[28..34].copy_from_slice(&self.mac);b[236..240].copy_from_slice(&[99,130,83,99]);
        let mut i=240;b[i..i+3].copy_from_slice(&[53,1,if offer.is_some(){3}else{1}]);i+=3;
        if let Some(v)=offer{b[i..i+2].copy_from_slice(&[50,4]);b[i+2..i+6].copy_from_slice(&v.ip);i+=6;b[i..i+2].copy_from_slice(&[54,4]);b[i+2..i+6].copy_from_slice(&v.server);i+=6;}
        b[i..i+6].copy_from_slice(&[55,4,1,3,6,51]);i+=6;b[i]=255;self.udp_send([255;6],ZERO,[255;4],68,67,&b)
    }
    fn dhcp_wait(&mut self,xid:u32,kind:u8,offer:Option<Lease>)->Option<Lease>{
        let mut r=[0;B];let end=p::ticks()+250;while before(end){let n=self.recv_dispatch(&mut r);if n==0{p::wait_tick();continue;}
            if r[..6]!=self.mac&&r[..6]!=[255;6]{continue;}
            if let Some((_,_,67,68,b))=udp(&r[..n]){if let Some(v)=lease(b,xid,self.mac,kind){if offer.map_or(true,|a|a.ip==v.ip&&a.server==v.server){return Some(v);}}}
        }None
    }
    pub fn configure(&mut self)->Result<(),&'static str>{
        if self.ip!=ZERO&&before(self.until){return Ok(());}
        self.ip=ZERO;self.mask=ZERO;self.gateway=ZERO;self.dns=ZERO;self.dns_cache=[EMPTY_DNS;DNS_CACHE_CAP];self.drop_cached();self.prefetch.clear();self.ws_close_all();for c in &mut self.conns{*c=EMPTY_CONN;}
        let xid=0x48354448^(p::ticks()as u32).rotate_left(9)^u32::from_be_bytes([self.mac[2],self.mac[3],self.mac[4],self.mac[5]]);
        let mut offer=None;for _ in 0..2{if !self.dhcp_send(xid,None){return Err("DHCP send failed");}if let Some(v)=self.dhcp_wait(xid,2,None){offer=Some(v);break;}}
        let o=offer.ok_or("DHCP offer timeout")?;serial::line("H5K: DHCP_OFFER_OK");
        for _ in 0..2{if !self.dhcp_send(xid,Some(o)){return Err("DHCP request failed");}if let Some(v)=self.dhcp_wait(xid,5,Some(o)){
            self.ip=v.ip;self.mask=v.mask;self.gateway=v.gateway;self.dns=v.dns;self.until=p::ticks()+u64::from(v.seconds.clamp(1,86400))*80;
            serial::metric("H5K: DHCP_IPV4=",u32::from_be_bytes(self.ip)as u64);serial::metric("H5K: DHCP_GATEWAY=",u32::from_be_bytes(self.gateway)as u64);serial::metric("H5K: DHCP_DNS=",u32::from_be_bytes(self.dns)as u64);serial::line("H5K: DHCP_ACK_OK");return Ok(());
        }}Err("DHCP acknowledgement timeout")
    }
    fn hop(&self,ip:[u8;4])->Option<[u8;4]>{
        let m=u32::from_be_bytes(self.mask);let a=u32::from_be_bytes(self.ip);let b=u32::from_be_bytes(ip);
        if m==0||b==(a&m)||b==((a&m)|!m){return None;}
        if a&m==b&m{Some(ip)}else if valid(self.gateway){Some(self.gateway)}else{None}
    }
    fn resolve(&mut self,host:&[u8])->Result<[u8;4],&'static str>{
        let dns=self.dns;if !valid(dns){return Err("No DHCP DNS server");}
        if let Some(ip)=dns_cached(&self.dns_cache,host,p::ticks()){self.t_dns_hit=true;serial::line("H5K: DNS_CACHE_HIT");return Ok(ip);}
        let hop=self.hop(dns).ok_or("No DNS route")?;let mac=self.arp(hop).ok_or("DNS ARP timeout")?;
        let id=(p::ticks()as u16).wrapping_add(self.next_port);let sp=53000+id%1000;
        let mut q=[0;272];put16(&mut q,0,id);put16(&mut q,2,0x100);put16(&mut q,4,1);let mut end=12;
        for label in host.split(|b|*b==b'.'){if label.is_empty()||label.len()>63||end+label.len()+6>q.len(){return Err("Invalid DNS name");}q[end]=label.len()as u8;end+=1;q[end..end+label.len()].copy_from_slice(label);end+=label.len();}
        end+=1;put16(&mut q,end,1);put16(&mut q,end+2,1);end+=4;
        let mut r=[0;B];for _ in 0..2{if !self.udp_send(mac,self.ip,dns,sp,53,&q[..end]){return Err("DNS send failed");}let until=p::ticks()+250;
            while before(until){let n=self.recv_dispatch(&mut r);if n==0{p::wait_tick();continue;}if r[..6]!=self.mac{continue;}
                if let Some((s,d,53,dp,b))=udp(&r[..n]){if s==dns&&d==self.ip&&dp==sp{if let Some((ip,ttl))=dns_answer(b,&q[..end]){dns_store(&mut self.dns_cache,host,ip,ttl,p::ticks());serial::metric("H5K: DNS_IPV4=",u32::from_be_bytes(ip)as u64);serial::line("H5K: DNS_A_OK");return Ok(ip);}}}
            }
        }Err("DNS A lookup failed")
    }
    pub fn connect(&mut self,host:&[u8],port:u16)->Result<Tcp<'_>,&'static str>{self.connect_policy(host,port,false)}
    fn connect_policy(&mut self,host:&[u8],port:u16,public_only:bool)->Result<Tcp<'_>,&'static str>{
        self.t_dns=0;self.t_dns_hit=false;self.t_arp=0;self.t_tcp=0;
        self.configure()?;
        let dns_start=p::ticks();
        let ip=match numeric(host){Some(ip)=>ip,None=>self.resolve(host)?};
        self.t_dns=p::ticks().saturating_sub(dns_start);
        if !valid(ip)||ip==self.ip||(public_only&&!public_resource_ip(ip)){return Err("Unsupported destination");}
        let hop=self.hop(ip).ok_or("No route to destination")?;
        if !self.conns.iter().any(|c|c.state==ConnState::Closed){return Err("TCP connection table full");}
        self.next_port=if self.next_port==65535{49152}else{self.next_port+1};self.next_seq=self.next_seq.wrapping_add(0x10001);
        let (local_port,seq)=(self.next_port,self.next_seq);
        let arp_start=p::ticks();let mac=self.arp(hop).ok_or("ARP timeout")?;self.t_arp=p::ticks().saturating_sub(arp_start);serial::line("H5K: NET_ARP_OK");
        let tcp_start=p::ticks();
        let idx=self.alloc_conn(ConnState::SynSent,local_port,mac,ip,port,seq,0).ok_or("TCP connection table full")?;
        let mut connected=false;
        for _ in 0..2{
            if !self.packet(mac,ip,port,local_port,seq,0,2,&[]){self.conns[idx]=EMPTY_CONN;return Err("TX timeout");}
            let end=p::ticks()+200;
            while before(end){
                if self.conns[idx].rst{self.conns[idx]=EMPTY_CONN;return Err("TCP reset");}
                if self.conns[idx].synack{connected=true;break;}
                if !self.poll(){p::wait_tick();}
            }
            if self.conns[idx].synack{connected=true;}
            if connected{break;}
        }
        if !connected{self.conns[idx]=EMPTY_CONN;return Err("TCP connect timeout");}
        self.conns[idx].seq=seq.wrapping_add(1);self.conns[idx].acked=seq.wrapping_add(1);let remote=self.conns[idx].remote;
        if !self.packet(mac,ip,port,local_port,seq.wrapping_add(1),remote,0x10,&[]){self.conns[idx]=EMPTY_CONN;return Err("ACK failed");}
        self.t_tcp=p::ticks().saturating_sub(tcp_start);serial::line("H5K: NET_TCP_OK");
        // Per-phase fetch timings (10 ms ticks). Emitted here because the
        // returned Tcp borrows the Nic; corpus groups markers by FETCH_SEQ.
        serial::metric("H5K: FETCH_DNS_TICKS=",self.t_dns);serial::metric("H5K: FETCH_DNS_CACHE_HIT=",self.t_dns_hit as u64);serial::metric("H5K: FETCH_ARP_TICKS=",self.t_arp);serial::metric("H5K: FETCH_TCP_TICKS=",self.t_tcp);
        Ok(Tcp{nic:self,conn:idx,closed:false})
    }

    // Per-connection BearSSL context pool (M2b stage 3b). If every context
    // is in use and one is held by the parked connection, evict the parked
    // connection rather than failing the fetch.
    fn tls_alloc(&mut self)->Option<i32>{
        let id=unsafe{hi5_tls_alloc()};
        if id>=0{return Some(id);}
        if self.cached.as_ref().is_some_and(|c|c.secure){
            self.drop_cached();
            let id=unsafe{hi5_tls_alloc()};
            if id>=0{return Some(id);}
        }
        None
    }
    fn drop_cached(&mut self){
        if let Some(c)=self.cached.take(){
            if c.tls_id>=0{unsafe{hi5_tls_free(c.tls_id);}}
        }
    }
    // Private RMM transport, separate from browser state. Exact HTTPS origin,
    // verified CA and hostname, bounded response, no redirects or auth forwarding.
    pub fn rmm_request(&mut self,host:&[u8],req:&[u8],response:&mut[u8])->Result<(u16,usize),&'static str>{
        if host!=crate::rmm_protocol::host().as_bytes()||req.is_empty()||req.len()>2048||response.len()>16384{return Err("RMM request policy");}
        let epoch=crate::security::now().ok_or("RMM requires UTC clock")?;
        let mut name=[0u8;254];name[..host.len()].copy_from_slice(host);
        let tls_id=self.tls_alloc().ok_or("TLS context pool exhausted")?;
        let tcp=match self.connect_policy(host,443,!crate::rmm_protocol::fixture()){Ok(t)=>t,Err(e)=>{unsafe{hi5_tls_free(tls_id);}return Err(e);}};
        let mut seed=[0;48];if !crate::security::random(&mut seed){crate::account::wipe(&mut seed);unsafe{hi5_tls_free(tls_id);}return Err("RMM requires hardware entropy");}
        let mut tls=TlsSocket{tcp,tls:tls_id,stash:[0;B],pos:0,len:0,deadline:p::ticks()+1200};
        let code=unsafe{hi5_tls_request(tls_id,(&mut tls as *mut TlsSocket).cast(),name.as_ptr(),epoch,seed.as_ptr(),req.as_ptr(),req.len())};
        crate::account::wipe(&mut seed);if code!=0{return Err("RMM TLS verification failed");}
        let mut stream=WebStream::Secure(tls);let end=p::ticks()+1200;let mut used=0;let mut buf=[0u8;B];let mut head:alloc::vec::Vec<u8>=alloc::vec::Vec::new();
        let result=(||{loop{
            if crate::desktop::browser_poll(){return Err("RMM operation cancelled");}
            let(n,fin)=stream.read(&mut buf,end)?;if n>response.len().saturating_sub(used){return Err("RMM response too large");}
            response[used..used+n].copy_from_slice(&buf[..n]);used+=n;
            let status=crate::http::status_code(&response[..used]);
            if status.is_some_and(|s|(300..400).contains(&s)){return Err("RMM redirects prohibited");}
            if let Some((len,_))=crate::http::complete(response,used,fin)?{return Ok((status.ok_or("RMM invalid status")?,len));}
            if fin{return Err("RMM incomplete response");}
        }})();crate::account::wipe(&mut buf);stream.finish();result
    }

    // Re-enter a parked keep-alive connection into the table. Allocators
    // resume from its local port/seq, as they did when Nic owned them.
    fn tcp_from_cached(&mut self,c:&CachedConn)->Option<Tcp<'_>>{
        self.next_port=c.local_port;self.next_seq=c.seq;
        let idx=self.alloc_conn(ConnState::Established,c.local_port,c.mac,c.ip,c.port,c.seq,c.remote)?;
        Some(Tcp{nic:self,conn:idx,closed:false})
    }
    fn take_cached(&mut self,host:&[u8],port:u16,secure:bool)->Option<CachedConn>{
        let c=self.cached.take()?;
        if c.secure==secure&&c.port==port&&c.host[..c.host_len].eq_ignore_ascii_case(host)&&before(c.expires){Some(c)}
        else if before(c.expires){self.cached=Some(c);None}
        else{if c.tls_id>=0{unsafe{hi5_tls_free(c.tls_id);}}None}
    }

    // Cycle 4 general request core: method/body/headers/credentials.
    // kind: 0 document, 1 subresource, 2 script, 3 api.
    // creds: send/store cookies (document + same-origin api/subresource).
    fn request(&mut self,url:&[u8],response:&mut[u8;MAX_RESPONSE],method:&[u8],body:&[u8],headers:&[(&[u8],&[u8])],kind:u8,creds:bool,script:Option<Option<&[u8]>>,mut stream:Option<StreamHook>)->Result<Result<(usize,u16,crate::http::Metadata),([u8;crate::http::URL_CAP],usize)>,&'static str>{
        let idempotent=method==b"GET"||method==b"HEAD";
        match self.request_inner(url,response,method,body,headers,kind,creds,script,true,stream.as_deref_mut().map(|h|h as StreamHook)){
            Err("Hi5 stale pooled connection")if idempotent=>{serial::line("H5K: HTTP_CONN_STALE_RETRY");self.request_inner(url,response,method,body,headers,kind,creds,script,false,stream)},
            Err("TLS response incomplete or invalid")if idempotent&&kind==0=>{serial::line("H5K: HTTP_TLS_RETRY");self.cached=None;self.request_inner(url,response,method,body,headers,kind,creds,script,false,stream)},
            r=>r,
        }
    }
    pub fn post_document(&mut self,url:&[u8],body:&[u8],content_type:&[u8],response:&mut[u8;MAX_RESPONSE],mut stream:Option<StreamHook>)->Result<(usize,[u8;crate::http::URL_CAP],usize,u16,crate::http::Metadata),&'static str>{
        if url.len()>crate::http::URL_CAP||body.len()>65536{return Err("POST too large");}
        let mut current=[0;crate::http::URL_CAP];current[..url.len()].copy_from_slice(url);let mut n=url.len();
        let mut method:&[u8]=b"POST";let mut payload:alloc::vec::Vec<u8>=body.to_vec();
        for _ in 0..5{
            let hdrs:[(&[u8],&[u8]);1]=[(b"Content-Type",content_type)];
            match self.request(&current[..n],response,method,&payload,&hdrs,0,true,None,stream.as_deref_mut().map(|h|h as StreamHook))?{
                Ok((size,status,meta))=>return Ok((size,current,n,status,meta)),
                Err((next,len))=>{
                    if current[..n].starts_with(b"https://")&&!next[..len].starts_with(b"https://"){return Err("HTTPS downgrade blocked");}
                    // 301/302/303 semantics handled by status in redirect marker:
                    // request() only returns redirect for 3xx; POST becomes GET
                    // except 307/308 which http::redirect_status distinguishes.
                    current=next;n=len;serial::line("H5K: HTTP_REDIRECT_FOLLOWED");
                    if !self.last_redirect_preserve{method=b"GET";payload.clear();}
                }
            }
        }Err("HTTP redirect limit")
    }
    pub fn web_api(&mut self,base:&[u8],url:&[u8],method:&[u8],body:&[u8],headers:&[(&[u8],&[u8])],creds:bool,origin:&[u8],cors:bool,response:&mut[u8;MAX_RESPONSE])->Result<(usize,u16,alloc::vec::Vec<(alloc::vec::Vec<u8>,alloc::vec::Vec<u8>)>),&'static str>{
        if url.len()>crate::http::URL_CAP{return Err("API URL too long");}
        if !cors&&!crate::hi5webcore::same_origin(base,url){return Err("API origin policy");}
        if body.len()>65536{return Err("API body too large");}
        // Stage 10 CORS preflight for non-simple cross-origin requests.
        if cors{
            let owned:alloc::vec::Vec<(alloc::vec::Vec<u8>,alloc::vec::Vec<u8>)>=
                headers.iter().map(|(k,v)|(k.to_vec(),v.to_vec())).collect();
            if !crate::webpolicy::cors_simple(method,&owned){
                let mut acrh=alloc::vec::Vec::new();
                for (k,_) in &owned{
                    if !acrh.is_empty(){acrh.extend_from_slice(b", ");}
                    acrh.extend_from_slice(k);
                }
                let hdrs:[(&[u8],&[u8]);3]=[(b"Origin",origin),
                    (b"Access-Control-Request-Method",method),
                    (b"Access-Control-Request-Headers",acrh.as_slice())];
                match self.request(url,response,b"OPTIONS",&[],&hdrs,3,false,None,None)?{
                    Ok((_,status,_))=>{
                        if !(200..300).contains(&status)
                            ||!crate::webpolicy::cors_preflight_allows(&self.last_headers,origin,creds,method,&owned){
                            serial::line("H5K: BROWSER_CORS_PREFLIGHT_BLOCKED");
                            return Err("CORS preflight failed");
                        }
                        serial::line("H5K: BROWSER_CORS_PREFLIGHT_OK");
                    }
                    Err(_)=>return Err("CORS preflight redirect blocked"),
                }
            }
        }
        let mut current=[0u8;crate::http::URL_CAP];let mut len=url.len();current[..len].copy_from_slice(url);
        let mut m:alloc::vec::Vec<u8>=method.to_vec();let mut payload:alloc::vec::Vec<u8>=body.to_vec();
        for _ in 0..3{
            match self.request(&current[..len],response,&m,&payload,headers,3,creds,None,None)?{
                Ok((n,status,_))=>return Ok((n,status,core::mem::take(&mut self.last_headers))),
                Err((next,n))=>{
                    if next[..n]==current[..len]
                        ||(current[..len].starts_with(b"https://")&&!next[..n].starts_with(b"https://"))
                        ||(!cors&&!crate::hi5webcore::same_origin(base,&next[..n])){return Err("API redirect blocked");}
                    current=next;len=n;
                    if !self.last_redirect_preserve{m=b"GET".to_vec();payload.clear();}
                }
            }
        }Err("API redirect limit")
    }
    pub fn get_range(&mut self,url:&[u8],start:u64,end:u64,response:&mut[u8;MAX_RESPONSE])->Result<(usize,u16),&'static str>{
        let range=alloc::format!("bytes={}-{}",start,end);
        let hdrs:[(&[u8],&[u8]);1]=[(b"Range",range.as_bytes())];
        match self.request(url,response,b"GET",&[],&hdrs,1,false,None,None)?{
            Ok((n,status,_))=>Ok((n,status)),
            Err(_)=>Err("Range redirect unsupported"),
        }
    }
    pub fn document_cookie(&self,url:&[u8])->alloc::string::String{
        let secure=url.starts_with(b"https://");
        match parse_url(url){Some((host,_,path))=>self.jar.document_cookie(host,path,secure,crate::security::now().unwrap_or(0)),None=>alloc::string::String::new()}
    }
    pub fn store_js_cookie(&mut self,url:&[u8],value:&[u8])->bool{
        let secure=url.starts_with(b"https://");
        match parse_url(url){Some((host,_,path))=>self.jar.store_js(value,host,path,secure,crate::security::now().unwrap_or(0)),None=>false}
    }
    // Subresource GET (CSS/images) with bounded HTTP cache (M2c stage):
    // Cache-Control max-age honoured, no-store/private/Set-Cookie never
    // stored, ETag revalidation via If-None-Match. 32 entries, 512KiB
    // per body, session only.
    pub fn get_subresource(&mut self,url:&[u8],response:&mut[u8;MAX_RESPONSE])->Result<(usize,[u8;crate::http::URL_CAP],usize,u16,crate::http::Metadata),&'static str>{
        let now=crate::security::now().unwrap_or(0);
        if now>0{
            if let Some(e)=self.cache.iter().find(|e|e.url==url){
                if e.expires>now&&e.body.len()<=response.len(){
                    response[..e.body.len()].copy_from_slice(&e.body);
                    self.cache_hits+=1;serial::metric("H5K: HTTP_CACHE_HITS=",self.cache_hits);
                    let mut u=[0;crate::http::URL_CAP];u[..url.len()].copy_from_slice(url);
                    return Ok((e.body.len(),u,url.len(),200,e.meta));
                }
            }
        }
        let etag=self.cache.iter().find(|e|e.url==url).map(|e|e.etag.clone()).unwrap_or_default();
        let mut current=[0;crate::http::URL_CAP];if url.len()>current.len(){return Err("URL too long");}
        current[..url.len()].copy_from_slice(url);let mut n=url.len();
        for hop in 0..5{
            let hdrs:[(&[u8],&[u8]);1]=[(b"If-None-Match",etag.as_slice())];
            let headers:&[(&[u8],&[u8])]=if hop==0&&!etag.is_empty(){&hdrs}else{&[]};
            match self.request(&current[..n],response,b"GET",&[],headers,1,true,None,None)?{
                Ok((size,status,meta))=>{
                    if status==304{
                        if let Some(e)=self.cache.iter().find(|e|e.url==url){
                            if e.body.len()<=response.len(){
                                let body=e.body.clone();let meta=e.meta;response[..body.len()].copy_from_slice(&body);
                                self.cache_hits+=1;serial::metric("H5K: HTTP_CACHE_REVALIDATED=",self.cache_hits);
                                return Ok((body.len(),current,n,200,meta));
                            }
                        }
                        return Err("Cache revalidation without entry");
                    }
                    if status==200&&size<=512*1024&&now>0{
                        let mut max_age:Option<u64>=None;let mut store=true;let mut new_etag=alloc::vec::Vec::new();
                        for (k,v) in &self.last_headers{
                            if k==b"cache-control"{
                                let text=alloc::string::String::from_utf8_lossy(v).to_ascii_lowercase();
                                if text.contains("no-store")||text.contains("private")||text.contains("no-cache"){store=false;}
                                if let Some(i)=text.find("max-age="){
                                    max_age=text[i+8..].split(|c:char|!c.is_ascii_digit()).next().and_then(|d|d.parse().ok());
                                }
                            }else if k==b"etag"{new_etag=v.clone();}
                            else if k==b"set-cookie"{store=false;}
                        }
                        if store{
                            if let Some(ma)=max_age.filter(|ma|*ma>0){
                                self.cache.retain(|e|e.url!=url);
                                if self.cache.len()>=32{self.cache.remove(0);}
                                self.cache.push(CacheEntry{url:url.to_vec(),body:response[..size].to_vec(),expires:now+ma.min(86400),etag:new_etag,meta});
                                serial::metric("H5K: HTTP_CACHE_ENTRIES=",self.cache.len() as u64);
                            }
                        }
                    }
                    return Ok((size,current,n,status,meta));
                },
                Err((next,len))=>{
                    if current[..n].starts_with(b"https://")&&!next[..len].starts_with(b"https://"){return Err("HTTPS downgrade blocked");}
                    if next[..len]==current[..n]{return Err("HTTP redirect loop");}
                    current=next;n=len;
                }
            }
        }
        Err("HTTP redirect limit")
    }
    pub fn get_follow(&mut self,url:&[u8],response:&mut[u8;MAX_RESPONSE])->Result<(usize,[u8;crate::http::URL_CAP],usize,u16),&'static str>{self.get_document(url,response).map(|(n,u,l,s,_)|(n,u,l,s))}
    pub fn get_document(&mut self,url:&[u8],response:&mut[u8;MAX_RESPONSE])->Result<(usize,[u8;crate::http::URL_CAP],usize,u16,crate::http::Metadata),&'static str>{
        self.get_document_streaming(url,response,None)
    }
    pub fn get_document_streaming(&mut self,url:&[u8],response:&mut[u8;MAX_RESPONSE],mut stream:Option<StreamHook>)->Result<(usize,[u8;crate::http::URL_CAP],usize,u16,crate::http::Metadata),&'static str>{
        self.prefetch.clear();
        if url.len()>crate::http::URL_CAP{return Err("URL too long");}let mut current=[0;crate::http::URL_CAP];current[..url.len()].copy_from_slice(url);let mut n=url.len();
        for _ in 0..5{match self.request(&current[..n],response,b"GET",&[],&[],0,true,None,stream.as_deref_mut().map(|h|h as StreamHook))?{Ok((size,status,meta))=>return Ok((size,current,n,status,meta)),Err((next,len))=>{if current[..n].starts_with(b"https://")&&!next[..len].starts_with(b"https://"){return Err("HTTPS downgrade blocked");}if next[..len]==current[..n]{return Err("HTTP redirect loop");}current=next;n=len;serial::line("H5K: HTTP_REDIRECT_FOLLOWED");}}}Err("HTTP redirect limit")
    }
    // Declared script resources only: cross-origin requires HTTPS, public IPv4,
    // verified TLS, explicit CORS response, JS MIME and same-resource-origin redirects.
    // No credentials or arbitrary requests from JS.
    pub fn get_script(&mut self,base:&[u8],url:&[u8],response:&mut[u8;MAX_RESPONSE])->Result<usize,&'static str>{
        if url.len()>crate::http::URL_CAP||!crate::hi5webcore::script_allowed(base,url){return Err("Script origin policy");}
        if let Some(i)=self.prefetch.iter().position(|(u,_)|u.as_slice()==url){
            let (_,body)=self.prefetch.remove(i);
            if body.len()<=response.len(){response[..body.len()].copy_from_slice(&body);serial::line("H5K: SCRIPT_PREFETCH_HIT");return Ok(body.len());}
        }
        let mut current=[0u8;crate::http::URL_CAP];let mut len=url.len();current[..len].copy_from_slice(url);
        let cross=!crate::hi5webcore::same_origin(base,url);
        let origin=if cross{Some(crate::hi5webcore::origin(base).ok_or("Document origin")?)}else{None};
        for _ in 0..3{match self.request(&current[..len],response,b"GET",&[],&[],2,origin.is_none(),Some(origin),None)?{
            Ok((n,200,_))=>return Ok(n),Ok(_)=>return Err("Script HTTP status"),
            Err((next,n))=>{if !crate::hi5webcore::same_origin(url,&next[..n])||next[..n]==current[..len]{return Err("Script redirect blocked");}current=next;len=n;}
        }}Err("Script redirect limit")
    }
    // Same-origin credential-free browser API GET. Check every redirect before sending.
    pub fn get_web_api(&mut self,base:&[u8],url:&[u8],response:&mut[u8;MAX_RESPONSE])->Result<(usize,u16),&'static str>{
        if url.len()>crate::http::URL_CAP||!crate::hi5webcore::same_origin(base,url){return Err("API origin policy");}
        let mut current=[0u8;crate::http::URL_CAP];let mut len=url.len();current[..len].copy_from_slice(url);
        for _ in 0..3{match self.request(&current[..len],response,b"GET",&[],&[],3,true,None,None)?{
            Ok((n,status,_))=>return Ok((n,status)),
            Err((next,n))=>{if !crate::hi5webcore::same_origin(base,&next[..n])||next[..n]==current[..len]{return Err("API redirect blocked");}current=next;len=n;}
        }}Err("API redirect limit")
    }
    pub fn get(&mut self,url:&[u8],response:&mut[u8;MAX_RESPONSE])->Result<usize,&'static str>{self.get_follow(url,response).and_then(|v|if v.3==200{Ok(v.0)}else{Err("HTTP response not successful")})}
    fn request_inner(&mut self,url:&[u8],response:&mut[u8;MAX_RESPONSE],method:&[u8],body:&[u8],headers:&[(&[u8],&[u8])],kind:u8,creds:bool,script:Option<Option<&[u8]>>,allow_reuse:bool,mut hook_in:Option<StreamHook>)->Result<Result<(usize,u16,crate::http::Metadata),([u8;crate::http::URL_CAP],usize)>,&'static str>{
        let fetch_start=p::ticks();self.fetch_seq+=1;
        serial::metric("H5K: FETCH_SEQ=",self.fetch_seq);
        if crate::desktop::browser_poll(){return Err("Navigation cancelled");}let secure=url.starts_with(b"https://");
        serial::metric("H5K: FETCH_SECURE=",secure as u64);let (host,port,path)=parse_url(url).ok_or("Use http:// or https://host/path")?;let scheme=if secure{8}else{7};
        // Ad/tracker blocking: subresources only, never top-level navigation.
        if self.adblock&&kind!=0&&crate::cookies::ad_host_blocked(host){
            self.blocked+=1;serial::metric("H5K: ADBLOCK_BLOCKED=",self.blocked);
            return Err("Blocked by ad/tracker filter");
        }
        let mut req:alloc::vec::Vec<u8>=alloc::vec::Vec::new();
        let hostport=&url[scheme..url.iter().enumerate().skip(scheme).find(|(_,b)|**b==b'/').map(|(i,_)|i).unwrap_or(url.len())];
        req.extend_from_slice(method);req.push(b' ');req.extend_from_slice(path);
        req.extend_from_slice(b" HTTP/1.1\r\nHost: ");req.extend_from_slice(hostport);
        req.extend_from_slice(b"\r\nUser-Agent: Hi5Browser/0.3.5\r\nAccept: ");
        req.extend_from_slice(if kind==3{b"*/*".as_slice()}else{b"text/html,application/xhtml+xml,image/webp,image/png,image/jpeg,image/gif,image/svg+xml,application/octet-stream,*/*;q=0.8".as_slice()});
        req.extend_from_slice(b"\r\nAccept-Encoding: gzip\r\nConnection: keep-alive\r\n");
        let cors=script.flatten();
        if let Some(origin)=cors{req.extend_from_slice(b"Origin: ");req.extend_from_slice(origin);req.extend_from_slice(b"\r\n");}
        // Caller headers: validated, forbidden names dropped (never trusted).
        for (name,value) in headers{
            let forbidden=[b"host".as_slice(),b"content-length",b"connection",b"cookie",b"transfer-encoding",b"accept-encoding"].iter().any(|f|name.eq_ignore_ascii_case(f))
                ||name.to_ascii_lowercase().starts_with(b"sec-")||name.to_ascii_lowercase().starts_with(b"proxy-");
            let valid=!name.is_empty()&&name.len()<=64&&name.iter().all(|c|c.is_ascii_graphic()&&*c!=b':')
                &&value.len()<=2048&&!value.iter().any(|c|matches!(c,b'\r'|b'\n'|0));
            if forbidden||!valid{continue;}
            req.extend_from_slice(name);req.extend_from_slice(b": ");req.extend_from_slice(value);req.extend_from_slice(b"\r\n");
        }
        if creds{
            // SameSite: document requests are top-level navigations
            // initiated by the previous page; everything else is a
            // subresource of the current top document.
            let top=if kind==0{
                parse_url(&self.initiator_url).map(|(h,_,_)|h.to_vec())
            }else{self.top_host()};
            if let Some(cookie)=self.jar.header_ctx(host,path,secure,crate::security::now().unwrap_or(0),top.as_deref(),method,kind==0){
                req.extend_from_slice(b"Cookie: ");req.extend_from_slice(cookie.as_bytes());req.extend_from_slice(b"\r\n");
                serial::line("H5K: COOKIE_SENT");
            }
        }
        if !body.is_empty()||method==b"POST"||method==b"PUT"||method==b"PATCH"{
            req.extend_from_slice(alloc::format!("Content-Length: {}\r\n",body.len()).as_bytes());
        }
        req.extend_from_slice(b"\r\n");
        if req.len()>16384{return Err("Request head too large");}
        req.extend_from_slice(body);
        let k=req.len();
        let budget=if kind==3{1000}else if script.is_some(){3000}else{24000};
        let mut initial=0;let mut reused=false;
        let pooled=if allow_reuse{self.take_cached(host,port,secure)}else{None};
        let mut stream=match pooled{
            Some(c)=>{
                reused=true;initial=c.left_len;response[..initial].copy_from_slice(&c.left[..initial]);
                let tcp=self.tcp_from_cached(&c).ok_or("Hi5 stale pooled connection")?;
                let mut s=if c.secure{WebStream::Secure(TlsSocket{tcp,tls:c.tls_id,stash:c.stash,pos:c.stash_pos,len:c.stash_len,deadline:p::ticks()+budget})}else{WebStream::Plain(tcp)};
                if s.write_all(&req[..k],p::ticks()+budget).is_err(){return Err("Hi5 stale pooled connection");}
                serial::line("H5K: HTTP_CONN_REUSED");
                serial::metric("H5K: FETCH_REUSED=",1);serial::metric("H5K: FETCH_DNS_TICKS=",0);serial::metric("H5K: FETCH_DNS_CACHE_HIT=",0);serial::metric("H5K: FETCH_ARP_TICKS=",0);serial::metric("H5K: FETCH_TCP_TICKS=",0);serial::metric("H5K: FETCH_TLS_TICKS=",0);s
            },
            None=>{
                if secure{
                    if numeric(host).is_some(){return Err("HTTPS requires a DNS hostname");}
                    // Per-connection context: a fresh handshake no longer
                    // disturbs a parked secure connection.
                    let mut seed=[0;48];if !crate::security::random(&mut seed){return Err("HTTPS requires hardware entropy");}
                    let epoch=crate::security::now().ok_or("HTTPS requires a valid UTC clock")?;
                    let mut name=[0u8;254];name[..host.len()].copy_from_slice(host);
                    let tls_id=self.tls_alloc().ok_or("TLS context pool exhausted")?;
                    let tcp=match self.connect_policy(host,port,cors.is_some()){Ok(t)=>t,Err(e)=>{unsafe{hi5_tls_free(tls_id);}return Err(e);}};
                    let mut tls=TlsSocket{tcp,tls:tls_id,stash:[0;B],pos:0,len:0,deadline:p::ticks()+budget};
                    let tls_start=p::ticks();
                    let code=unsafe{hi5_tls_request(tls_id,(&mut tls as *mut TlsSocket).cast(),name.as_ptr(),epoch,seed.as_ptr(),req.as_ptr(),k)};
                    crate::account::wipe(&mut seed);
                    // Includes handshake, verification and request write.
                    serial::metric("H5K: FETCH_TLS_TICKS=",p::ticks().saturating_sub(tls_start));
                    if code!=0{serial::metric("H5K: TLS_ERROR=",code as u64);return Err("TLS handshake or certificate verification failed");}
                    serial::line("H5K: TLS_VERIFIED");serial::metric("H5K: FETCH_REUSED=",0);WebStream::Secure(tls)
                }else{
                    let tcp=self.connect(host,port)?;
                    let mut s=WebStream::Plain(tcp);
                    if crate::desktop::browser_poll(){return Err("Navigation cancelled");}
                    s.write_all(&req[..k],p::ticks()+budget)?;
                    serial::metric("H5K: FETCH_REUSED=",0);serial::metric("H5K: FETCH_TLS_TICKS=",0);
                    s
                }
            }
        };
        let overall=p::ticks()+budget;let request_sent=p::ticks();let mut first_byte=if initial>0{Some(request_sent)}else{None};let mut decode_ticks=0u64;let mut headers_checked=false;let mut used=initial;let mut next_log=65536;let mut status=0u16;
        let mut buf=[0u8;B];let mut head:alloc::vec::Vec<u8>=alloc::vec::Vec::new();
        enum Outcome{Done(usize,u16,crate::http::Metadata,usize,bool),Redirect([u8;crate::http::URL_CAP],usize)}
        // Done carries the left-byte count: coalesced next-response bytes
        // sit at response[len..len+left], after the decoded body.
        let outcome={
            let stream=&mut stream;let response=&mut *response;let head=&mut head;let used=&mut used;let first_byte=&mut first_byte;let decode_ticks=&mut decode_ticks;
            let hook=&mut hook_in;
            // Stage 4: first preview at 8 KiB decoded, then doubling
            // thresholds (bounded reparses, no O(n^2) paint storm).
            let mut stream_next=8192usize;let mut stream_paints=0usize;
            let mut first=true;
            (||->Result<Outcome,&'static str>{loop{
                if crate::desktop::browser_poll(){return Err("Navigation cancelled");}
                let fin=if first&&*used>0{false}else{
                    let (n,fin)=match stream.read(&mut buf,overall){Ok(v)=>v,Err(e)=>{
                        // TLS close/truncation after a complete framed body
                        // (Content-Length/chunked already buffered) is not
                        // a failed navigation: treat as FIN and let the
                        // completeness check below decide.
                        if *used>0&&crate::http::complete_reuse(response,*used,true).ok().flatten().is_some(){serial::line("H5K: HTTP_TLS_SALVAGE_COMPLETE");(0,true)}else{return Err(e);}
                    }};
                    if *used+n>response.len(){return Err("Response exceeds preview limit");}
                    if n>0&&first_byte.is_none(){*first_byte=Some(p::ticks());}
                    response[*used..*used+n].copy_from_slice(&buf[..n]);*used+=n;fin
                };first=false;
                if *used>=next_log{
                    serial::metric("H5K: HTTP_WIRE_PROGRESS=",*used as u64);next_log+=65536;
                    let received=response[..*used].windows(4).position(|v|v==b"\r\n\r\n").map_or(0,|i|*used-i-4);
                    crate::desktop::browser_download_progress(received,crate::http::download_total(&response[..*used]),false);
                }
                if fin{serial::metric("H5K: HTTP_FIN_BYTES=",*used as u64);}
                if status==0&&response[..*used].windows(2).any(|w|w==b"\r\n"){status=crate::http::status_code(&response[..*used]).ok_or("Invalid HTTP status")?;serial::metric("H5K: HTTP_STATUS=",status as u64);}
                if head.is_empty(){if let Some(e)=response[..*used].windows(4).position(|v|v==b"\r\n\r\n"){head.extend_from_slice(&response[..e+4]);}}
                if let Some(location)=crate::http::redirect(&response[..*used])?{let mut next=[0;crate::http::URL_CAP];let n=crate::http::resolve_url(url,location,&mut next).ok_or("Redirect invalid or too long")?;return Ok(Outcome::Redirect(next,n));}
                if let Some(origin)=script{if !headers_checked&&status==200&&response[..*used].windows(4).any(|v|v==b"\r\n\r\n"){if !crate::http::script_headers(&response[..*used],origin){return Err("Script MIME/CORS policy");}headers_checked=true;}}
                let meta=crate::http::metadata(&response[..*used]);
                let decode_start=p::ticks();
                let complete=crate::http::complete_reuse(response,*used,fin)?;
                if complete.is_none()&&kind==0&&status==200&&stream_paints<10{
                    if let Some(h)=hook.as_deref_mut(){
                        if let Some(partial)=crate::http::partial_body(response,*used){
                            if partial.len()>=stream_next{
                                stream_next=partial.len().saturating_mul(2).max(stream_next+8192);
                                stream_paints+=1;
                                serial::metric("H5K: FETCH_STREAM_PARTIAL_BYTES=",partial.len() as u64);
                                h(url,&partial,status,meta);
                            }
                        }
                    }
                }
                if complete.is_some(){*decode_ticks=p::ticks().saturating_sub(decode_start);}
                if let Some((len,mode,_consumed,left,reusable))=complete{
                    serial::line(match mode{0=>"H5K: HTTP_LENGTH_OK",1=>"H5K: HTTP_CLOSE_OK",_=>"H5K: HTTP_CHUNKED_OK"});
                    serial::metric("H5K: HTTP_DOWNLOAD_BYTES=",len as u64);
                    return Ok(Outcome::Done(len,status,meta,left,reusable));
                }
                if fin{return Err("Incomplete HTTP body");}
            }})()
        };
        let emit_timings=|body:usize|{
            let now=p::ticks();let fb=first_byte.unwrap_or(now);
            serial::metric("H5K: FETCH_TTFB_TICKS=",fb.saturating_sub(request_sent));
            serial::metric("H5K: FETCH_DOWNLOAD_TICKS=",now.saturating_sub(fb));
            serial::metric("H5K: FETCH_DECODE_TICKS=",decode_ticks);
            serial::metric("H5K: FETCH_WIRE_BYTES=",used as u64);
            serial::metric("H5K: FETCH_BODY_BYTES=",body as u64);
            serial::metric("H5K: FETCH_TOTAL_TICKS=",now.saturating_sub(fetch_start));
        };
        let result=match outcome{
            Ok(Outcome::Done(len,status,meta,left,reusable))=>{
                emit_timings(len);
                if reusable&&left<=B{park_conn(&mut stream,host,port,secure,&response[len..len+left]);}
                else{stream.finish();}
                // Completion marker after close/park, as before M2a: callers
                // (and the network harness) act on it immediately.
                if status==200{serial::line("H5K: HTTP_DOWNLOAD_OK");}else{serial::line("H5K: HTTP_ERROR_PAGE");}
                Ok(Ok((len,status,meta)))
            },
            Ok(Outcome::Redirect(next,n))=>{emit_timings(0);stream.finish();Ok(Err((next,n)))},
            Err(e)=>{
                emit_timings(0);
                if reused&&used==initial&&e!="Navigation cancelled"{Err("Hi5 stale pooled connection")}else{Err(e)}
            }
        };
        drop(stream);
        // Cookies + response headers captured from the head before body
        // compaction destroyed it. Store only when credentials allowed
        // (document / same-origin); third-party Set-Cookie is dropped.
        if creds&&!head.is_empty(){
            let stored=self.jar.store_head(&head,host,path,secure,crate::security::now().unwrap_or(0));
            if stored>0{serial::metric("H5K: COOKIE_STORED=",stored as u64);}
        }
        self.last_redirect_preserve=matches!(status,307|308);
        self.last_headers.clear();
        if kind==0{self.last_csp.clear();}
        for line in head.split(|v|*v==b'\n').skip(1){
            let line=line.strip_suffix(b"\r").unwrap_or(line);
            if let Some(i)=line.iter().position(|v|*v==b':'){
                let name=&line[..i];
                let mut v=&line[i+1..];while v.first()==Some(&b' '){v=&v[1..];}
                // Stage 10: capture enforcing CSP for documents
                // (report-only is deliberately not captured).
                if kind==0&&name.eq_ignore_ascii_case(b"content-security-policy"){
                    if self.last_csp.len()<4&&v.len()<=8192{self.last_csp.push(v.to_vec());}
                }
                if kind==1||kind==2||kind==3{
                    if name.eq_ignore_ascii_case(b"set-cookie"){continue;}
                    if self.last_headers.len()<64{self.last_headers.push((name.to_ascii_lowercase(),v.to_vec()));}
                }
            }
        }
        result
    }
    // ---- Stage 8: WebSocket client (RFC 6455) ----
    // Persistent connections live in the conn table (index handle,
    // no Tcp borrow) with an optional BearSSL context for wss://.
    // Connect is bounded-blocking (TCP+TLS+upgrade, ~8s, Esc
    // cancels); afterwards ws_poll is non-blocking and driven from
    // the desktop API tick. Max 2 sockets, 64KiB messages.
    pub fn ws_connect(&mut self,id:u64,url:&[u8],protocols:&[alloc::vec::Vec<u8>],origin:&[u8])->Option<alloc::vec::Vec<u8>>{
        if self.ws.len()>=2||self.ws.iter().any(|w|w.id==id){return None;}
        let secure=url.starts_with(b"wss://");
        if !secure&&!url.starts_with(b"ws://"){return None;}
        // Reuse http URL parsing by scheme swap.
        let mut http=alloc::vec::Vec::new();
        http.extend_from_slice(if secure{b"https://"}else{b"http://"});
        http.extend_from_slice(&url[if secure{6}else{5}..]);
        let (host,port,path)=parse_url(&http)?;
        let host=host.to_vec();let path=path.to_vec();
        if self.adblock&&crate::cookies::ad_host_blocked(&host){
            self.blocked+=1;serial::metric("H5K: ADBLOCK_BLOCKED=",self.blocked);
            return None;
        }
        let tcp=self.connect_policy(&host,port,false).ok()?;
        let conn=tcp.conn;
        core::mem::forget(tcp);
        let mut tls=-1i32;
        if secure{
            if numeric(&host).is_some(){self.ws_drop_conn(conn);return None;}
            let mut seed=[0;48];
            if !crate::security::random(&mut seed){self.ws_drop_conn(conn);return None;}
            let epoch=match crate::security::now(){Some(e)=>e,None=>{self.ws_drop_conn(conn);return None;}};
            let mut name=[0u8;254];name[..host.len()].copy_from_slice(&host);
            tls=match self.tls_alloc(){Some(t)=>t,None=>{self.ws_drop_conn(conn);return None;}};
            let code=unsafe{hi5_tls_start(tls,name.as_ptr(),epoch,seed.as_ptr())};
            crate::account::wipe(&mut seed);
            if code!=0{unsafe{hi5_tls_free(tls);}self.ws_drop_conn(conn);return None;}
        }
        // Upgrade request.
        let mut key_raw=[0u8;16];
        if !crate::security::random(&mut key_raw){key_raw=[0x48,0x69,0x35,0x57,0x53,0x4b,0x65,0x79,0x31,0x32,0x33,0x34,0x35,0x36,0x37,0x38];}
        let key=crate::webpolicy::b64_encode(&key_raw);
        let hostport=&http[if secure{8}else{7}..http.iter().enumerate().skip(if secure{8}else{7}).find(|(_,b)|**b==b'/').map(|(i,_)|i).unwrap_or(http.len())];
        let mut req=alloc::vec::Vec::new();
        req.extend_from_slice(b"GET ");req.extend_from_slice(&path);
        req.extend_from_slice(b" HTTP/1.1\r\nHost: ");req.extend_from_slice(hostport);
        req.extend_from_slice(b"\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: ");
        req.extend_from_slice(key.as_bytes());
        req.extend_from_slice(b"\r\nSec-WebSocket-Version: 13\r\nUser-Agent: Hi5Browser/0.3.5\r\n");
        if !origin.is_empty(){
            req.extend_from_slice(b"Origin: ");req.extend_from_slice(origin);req.extend_from_slice(b"\r\n");
        }
        let valid_protocols:alloc::vec::Vec<&[u8]>=protocols.iter().map(|p|p.as_slice())
            .filter(|p|!p.is_empty()&&p.len()<=64&&p.iter().all(|c|c.is_ascii_graphic()&&!matches!(c,b','|b'(' |b')'|b'<'|b'>'|b'@'|b';'|b':'|b'\\'|b'"'|b'/'|b'['|b']'|b'?'|b'='|b'{'|b'}')))
            .collect();
        if !valid_protocols.is_empty(){
            req.extend_from_slice(b"Sec-WebSocket-Protocol: ");
            for (i,p) in valid_protocols.iter().enumerate(){
                if i>0{req.extend_from_slice(b", ");}
                req.extend_from_slice(p);
            }
            req.extend_from_slice(b"\r\n");
        }
        // SameSite: websocket is a subresource of the top document;
        // cookies only for same-site or SameSite=None;Secure.
        {
            let top_host=self.top_host();
            if let Some(cookie)=self.jar.header_ctx(&host,&path,secure,
                crate::security::now().unwrap_or(0),top_host.as_deref(),b"GET",false){
                req.extend_from_slice(b"Cookie: ");req.extend_from_slice(cookie.as_bytes());
                req.extend_from_slice(b"\r\n");
            }
        }
        req.extend_from_slice(b"\r\n");
        self.ws.push(WsConn{id,conn,tls,secure,open:false,rx:alloc::vec::Vec::new(),
            out:req,frag:alloc::vec::Vec::new(),frag_op:0,events:alloc::vec::Vec::new(),
            close_sent:false,dead:false});
        // Drive until response head arrives or deadline.
        let deadline=p::ticks()+800;
        let mut head_end=None;
        while before(deadline){
            self.ws_drive(id);
            let idx=self.ws.iter().position(|w|w.id==id)?;
            if self.ws[idx].dead{break;}
            if let Some(pos)=self.ws[idx].rx.windows(4).position(|w|w==b"\r\n\r\n"){
                head_end=Some(pos+4);break;
            }
            if self.ws[idx].rx.len()>16384{break;}
            p::wait_tick();
        }
        let idx=self.ws.iter().position(|w|w.id==id)?;
        let Some(head_end)=head_end else{
            self.ws_remove(id);
            return None;
        };
        let head=self.ws[idx].rx[..head_end].to_vec();
        self.ws[idx].rx.drain(..head_end);
        // Verify 101 + Sec-WebSocket-Accept + selected protocol.
        let status_ok=head.starts_with(b"HTTP/1.1 101")||head.starts_with(b"HTTP/1.0 101");
        let mut accept_ok=false;
        let mut selected:alloc::vec::Vec<u8>=alloc::vec::Vec::new();
        let expected={
            let mut data=key.clone().into_bytes();
            data.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
            crate::webpolicy::b64_encode(&crate::webpolicy::sha1(&data))
        };
        for line in head.split(|b|*b==b'\n').skip(1){
            let line=line.strip_suffix(b"\r").unwrap_or(line);
            if let Some(i)=line.iter().position(|b|*b==b':'){
                let name=&line[..i];
                let mut v=&line[i+1..];while v.first()==Some(&b' '){v=&v[1..];}
                if name.eq_ignore_ascii_case(b"sec-websocket-accept"){
                    accept_ok=v==expected.as_bytes();
                }else if name.eq_ignore_ascii_case(b"sec-websocket-protocol"){
                    selected=v.to_vec();
                }
            }
        }
        let protocol_ok=selected.is_empty()
            ||valid_protocols.iter().any(|p|*p==selected.as_slice());
        if !status_ok||!accept_ok||!protocol_ok{
            serial::line("H5K: BROWSER_WS_HANDSHAKE_FAILED");
            self.ws_remove(id);
            return None;
        }
        self.ws[idx].open=true;
        serial::line("H5K: BROWSER_WS_CONNECTED");
        self.ws_parse_frames(id);
        Some(selected)
    }
    fn ws_drop_conn(&mut self,conn:usize){
        let c=&self.conns[conn];
        let (mac,ip,port,local,seq,remote)=(c.mac,c.remote_ip,c.remote_port,c.local_port,c.seq,c.remote);
        self.conns[conn]=EMPTY_CONN;
        let _=self.packet(mac,ip,port,local,seq,remote,0x14,&[]);
    }
    fn ws_remove(&mut self,id:u64){
        if let Some(i)=self.ws.iter().position(|w|w.id==id){
            let w=self.ws.remove(i);
            if w.tls>=0{unsafe{hi5_tls_free(w.tls);}}
            self.ws_drop_conn(w.conn);
        }
    }
    pub fn ws_close_all(&mut self){
        let ids:alloc::vec::Vec<u64>=self.ws.iter().map(|w|w.id).collect();
        for id in ids{self.ws_remove(id);}
    }
    pub fn ws_send(&mut self,id:u64,data:&[u8],binary:bool)->bool{
        if data.len()>65536{return false;}
        let Some(idx)=self.ws.iter().position(|w|w.id==id&&w.open&&!w.close_sent)else{return false;};
        let frame=ws_frame(if binary{2}else{1},data);
        if self.ws[idx].out.len()+frame.len()>131072{return false;}
        self.ws[idx].out.extend_from_slice(&frame);
        self.ws_drive(id);
        true
    }
    pub fn ws_close(&mut self,id:u64,code:u16,reason:&[u8]){
        let Some(idx)=self.ws.iter().position(|w|w.id==id)else{return;};
        if !self.ws[idx].close_sent{
            let mut payload=code.to_be_bytes().to_vec();
            payload.extend_from_slice(&reason[..reason.len().min(123)]);
            let frame=ws_frame(8,&payload);
            self.ws[idx].out.extend_from_slice(&frame);
            self.ws[idx].close_sent=true;
        }
        self.ws_drive(id);
        // Bounded wait for the peer's close echo, then drop.
        let deadline=p::ticks()+100;
        while before(deadline){
            self.ws_drive(id);
            let Some(idx)=self.ws.iter().position(|w|w.id==id)else{return;};
            if self.ws[idx].dead||self.ws[idx].events.iter().any(|(k,_)|*k==3){break;}
            p::wait_tick();
        }
        self.ws_remove(id);
    }
    /// Poll all sockets; return one queued event:
    /// (id, kind, payload) kind 1=text 2=binary 3=close(code BE+reason).
    pub fn ws_poll(&mut self)->Option<(u64,u8,alloc::vec::Vec<u8>)>{
        let ids:alloc::vec::Vec<u64>=self.ws.iter().map(|w|w.id).collect();
        for id in &ids{
            self.ws_drive(*id);
            self.ws_parse_frames(*id);
        }
        for i in 0..self.ws.len(){
            if !self.ws[i].events.is_empty(){
                let (kind,payload)=self.ws[i].events.remove(0);
                let id=self.ws[i].id;
                if kind==3{self.ws_remove(id);}
                return Some((id,kind,payload));
            }
            if self.ws[i].dead{
                let id=self.ws[i].id;
                self.ws_remove(id);
                return Some((id,3,1006u16.to_be_bytes().to_vec()));
            }
        }
        None
    }
    fn ws_drive(&mut self,id:u64){
        self.poll();
        let Some(idx)=self.ws.iter().position(|w|w.id==id)else{return;};
        let conn=self.ws[idx].conn;
        if self.conns[conn].rst{self.ws[idx].dead=true;return;}
        if !self.ws[idx].secure{
            // Send queued bytes, one outstanding write at a time.
            while !self.ws[idx].out.is_empty()&&self.conns[conn].acked==self.conns[conn].seq{
                let n=self.ws[idx].out.len().min(1000);
                let chunk=self.ws[idx].out[..n].to_vec();
                if !self.conn_send(conn,&chunk){self.ws[idx].dead=true;return;}
                self.ws[idx].out.drain(..n);
            }
            let mut buf=[0u8;B];
            loop{
                let (n,fin,rst)=self.conn_drain(conn,&mut buf);
                if n>0{
                    if self.ws[idx].rx.len()+n>131072{self.ws[idx].dead=true;return;}
                    self.ws[idx].rx.extend_from_slice(&buf[..n]);
                }
                if rst{self.ws[idx].dead=true;return;}
                if fin&&n==0{
                    if self.ws[idx].open{self.ws[idx].dead=true;}
                    return;
                }
                if n==0{break;}
            }
            return;
        }
        // wss: drive the BearSSL engine (same pattern as par_step_tls).
        let tls=self.ws[idx].tls;
        for _ in 0..64{
            let state=unsafe{hi5_tls_state(tls)};
            if state&1!=0{self.ws[idx].dead=true;return;}
            let mut progressed=false;
            if state&2!=0{
                if self.conns[conn].acked!=self.conns[conn].seq{return;}
                let mut len=0usize;
                let ptr=unsafe{hi5_tls_sendrec_buf(tls,&mut len)};
                if ptr.is_null()||len==0{return;}
                let n=len.min(1000);
                let chunk=unsafe{core::slice::from_raw_parts(ptr,n)}.to_vec();
                if !self.conn_send(conn,&chunk){self.ws[idx].dead=true;return;}
                unsafe{hi5_tls_sendrec_ack(tls,n);}
                progressed=true;
            }
            if state&8!=0&&!self.ws[idx].out.is_empty(){
                let mut len=0usize;
                let ptr=unsafe{hi5_tls_sendapp_buf(tls,&mut len)};
                if ptr.is_null()||len==0{return;}
                let n=len.min(self.ws[idx].out.len());
                unsafe{core::ptr::copy_nonoverlapping(self.ws[idx].out.as_ptr(),ptr,n);hi5_tls_sendapp_ack(tls,n);}
                self.ws[idx].out.drain(..n);
                if self.ws[idx].out.is_empty(){unsafe{hi5_tls_flush(tls);}}
                progressed=true;
            }
            if state&16!=0{
                let mut len=0usize;
                let ptr=unsafe{hi5_tls_recvapp_buf(tls,&mut len)};
                if ptr.is_null()||len==0{return;}
                if self.ws[idx].rx.len()+len>131072{self.ws[idx].dead=true;return;}
                let src=unsafe{core::slice::from_raw_parts(ptr,len)};
                self.ws[idx].rx.extend_from_slice(src);
                unsafe{hi5_tls_recvapp_ack(tls,len);}
                progressed=true;
            }
            if state&4!=0{
                let mut len=0usize;
                let ptr=unsafe{hi5_tls_recvrec_buf(tls,&mut len)};
                if ptr.is_null()||len==0{return;}
                let out=unsafe{core::slice::from_raw_parts_mut(ptr,len)};
                let (n,fin,rst)=self.conn_drain(conn,out);
                if n>0{
                    unsafe{hi5_tls_recvrec_ack(tls,n);}
                    progressed=true;
                }else if rst||fin{
                    self.ws[idx].dead=true;return;
                }else{
                    return;
                }
            }
            if !progressed{return;}
        }
    }
    fn ws_parse_frames(&mut self,id:u64){
        loop{
            let Some(idx)=self.ws.iter().position(|w|w.id==id)else{return;};
            if !self.ws[idx].open{return;}
            let rx=&self.ws[idx].rx;
            if rx.len()<2{return;}
            let fin=rx[0]&0x80!=0;
            let opcode=rx[0]&0x0f;
            let masked=rx[1]&0x80!=0;
            let mut len=(rx[1]&0x7f)as usize;
            let mut head=2usize;
            if len==126{
                if rx.len()<4{return;}
                len=be16(rx,2)as usize;head=4;
            }else if len==127{
                if rx.len()<10{return;}
                let hi=be32(rx,2);let lo=be32(rx,6);
                if hi!=0||lo>65536{self.ws[idx].dead=true;return;}
                len=lo as usize;head=10;
            }
            if masked||len>65536{
                // Server frames must not be masked (RFC 6455 §5.1).
                self.ws[idx].dead=true;return;
            }
            if rx.len()<head+len{return;}
            let payload=rx[head..head+len].to_vec();
            self.ws[idx].rx.drain(..head+len);
            match opcode{
                0|1|2=>{
                    if opcode!=0{
                        if self.ws[idx].frag_op!=0{self.ws[idx].dead=true;return;}
                        self.ws[idx].frag_op=opcode;
                    }else if self.ws[idx].frag_op==0{
                        self.ws[idx].dead=true;return;
                    }
                    if self.ws[idx].frag.len()+payload.len()>65536{self.ws[idx].dead=true;return;}
                    self.ws[idx].frag.extend_from_slice(&payload);
                    if fin{
                        let op=self.ws[idx].frag_op;
                        let data=core::mem::take(&mut self.ws[idx].frag);
                        self.ws[idx].frag_op=0;
                        if op==1&&core::str::from_utf8(&data).is_err(){
                            self.ws[idx].dead=true;return;
                        }
                        if self.ws[idx].events.len()<16{
                            self.ws[idx].events.push((op,data));
                        }
                    }
                }
                8=>{
                    // Close: echo once, queue event with code+reason.
                    if !self.ws[idx].close_sent{
                        let frame=ws_frame(8,&payload[..payload.len().min(125)]);
                        self.ws[idx].out.extend_from_slice(&frame);
                        self.ws[idx].close_sent=true;
                        self.ws_drive(id);
                    }
                    let event=if payload.len()>=2{payload}else{1005u16.to_be_bytes().to_vec()};
                    self.ws[idx].events.push((3,event));
                    return;
                }
                9=>{
                    // Ping -> pong with identical payload.
                    let frame=ws_frame(10,&payload);
                    self.ws[idx].out.extend_from_slice(&frame);
                    self.ws_drive(id);
                }
                10=>{}
                _=>{self.ws[idx].dead=true;return;}
            }
        }
    }
    fn top_host(&self)->Option<alloc::vec::Vec<u8>>{
        parse_url(&self.top_url).map(|(h,_,_)|h.to_vec())
    }
    pub fn set_top(&mut self,url:&[u8]){self.top_url=url.to_vec();}
    pub fn set_initiator(&mut self,url:&[u8]){self.initiator_url=url.to_vec();}
    pub fn ws_count(&self)->usize{self.ws.len()}
    pub fn take_csp(&mut self)->alloc::vec::Vec<alloc::vec::Vec<u8>>{
        core::mem::take(&mut self.last_csp)
    }
    // ---- M2b stage 3b: cooperative parallel fetch scheduler ----
    // Jobs are GET subresources (kind 1, CSS/images) or scripts (kind 2).
    // Admission is in priority order (lower prio first: CSS 0, JS 1,
    // images 2) under a global cap of MAX_CONN and a per-host cap of 2.
    // Each active job is an explicit state machine stepped once per
    // scheduler round after a single Nic::poll() demultiplexes the RX
    // ring; secure jobs drive their own BearSSL context through the
    // non-blocking engine API, so handshakes and downloads genuinely
    // overlap. No threads, no async runtime; Esc cancellation is polled
    // every round and aborts every job without parking half-read state.
    pub fn get_parallel(&mut self,jobs:&mut[ParJob]){
        if jobs.is_empty(){return;}
        let batch_start=p::ticks();
        serial::metric("H5K: PARALLEL_JOBS=",jobs.len()as u64);
        serial::metric("H5K: PARALLEL_PER_HOST_CAP=",PAR_PER_HOST as u64);
        if let Err(e)=self.configure(){
            for j in jobs.iter_mut(){j.result=Some(Err(e));}
            return;
        }
        // Per-job waiting state: current URL (redirects rewrite it), hop
        // count, cache validator, fallback flag.
        let mut waits:alloc::vec::Vec<Option<ParWait>>=alloc::vec::Vec::new();
        for j in jobs.iter_mut(){
            j.result=None;
            let mut wait=ParWait{current:j.url.clone(),hop:0,etag:alloc::vec::Vec::new(),fallback:false};
            if j.url.len()>crate::http::URL_CAP{j.result=Some(Err("URL too long"));}
            else if j.kind==2&&!crate::hi5webcore::script_allowed(&j.base,&j.url){j.result=Some(Err("Script origin policy"));}
            else if self.adblock&&parse_url(&j.url).is_some_and(|(h,_,_)|crate::cookies::ad_host_blocked(h)){
                self.blocked+=1;serial::metric("H5K: ADBLOCK_BLOCKED=",self.blocked);
                j.result=Some(Err("Blocked by ad/tracker filter"));
            }else if j.kind==1{
                // HTTP cache (stage 3a) is consulted before any connection.
                let now=crate::security::now().unwrap_or(0);
                if now>0{
                    if let Some(e)=self.cache.iter().find(|e|e.url==j.url){
                        if e.expires>now{
                            let body=e.body.clone();let meta=e.meta;
                            self.cache_hits+=1;serial::metric("H5K: HTTP_CACHE_HITS=",self.cache_hits);
                            j.result=Some(Ok(ParOut{body,final_url:j.url.clone(),status:200,meta}));
                        }
                    }
                }
                if j.result.is_none(){
                    wait.etag=self.cache.iter().find(|e|e.url==j.url).map(|e|e.etag.clone()).unwrap_or_default();
                }
            }
            waits.push(if j.result.is_some(){None}else{Some(wait)});
        }
        let mut active:alloc::vec::Vec<Option<ParActive>>=alloc::vec::Vec::new();
        let mut max_active=0usize;let mut max_secure=0usize;let mut done=0usize;
        let mut cancelled=false;
        loop{
            if waits.iter().all(|w|w.is_none())&&active.iter().all(|a|a.is_none()){break;}
            if crate::desktop::browser_poll(){cancelled=true;break;}
            // Admission, highest priority first.
            let mut order:alloc::vec::Vec<usize>=(0..jobs.len()).filter(|&i|waits[i].is_some()).collect();
            order.sort_by_key(|&i|(jobs[i].prio,i));
            for i in order{
                let active_count=active.iter().filter(|a|a.is_some()).count();
                if active_count>=MAX_CONN{break;}
                let Some(wait)=waits[i].as_ref()else{continue;};
                let Some((host,port,_))=parse_url(&wait.current)else{
                    jobs[i].result=Some(Err("Use http:// or https://host/path"));waits[i]=None;done+=1;continue;
                };
                let host=host.to_vec();
                let active_hosts:alloc::vec::Vec<&[u8]>=active.iter().filter_map(|a|a.as_ref().map(|a|a.host.as_slice())).collect();
                if !par_admit(active_count,&active_hosts,&host){continue;}
                let secure=wait.current.starts_with(b"https://");
                if secure&&numeric(&host).is_some(){
                    jobs[i].result=Some(Err("HTTPS requires a DNS hostname"));waits[i]=None;done+=1;continue;
                }
                // Reserve a TLS context before connecting; if the pool is
                // exhausted by other jobs, wait for a slot to free.
                let tls=if secure{
                    match self.tls_alloc(){Some(id)=>id,None=>continue}
                }else{-1};
                let wait=waits[i].take().unwrap();
                match self.par_start(i,&jobs[i],wait,host,port,secure,tls){
                    Ok(a)=>{
                        serial::metric("H5K: PARALLEL_JOB_BEGIN=",i as u64);
                        serial::metric("H5K: PARALLEL_JOB_PRIO=",jobs[i].prio as u64);
                        if let Some(slot)=active.iter_mut().find(|s|s.is_none()){*slot=Some(a);}
                        else{active.push(Some(a));}
                    },
                    Err((e,wait))=>{
                        if tls>=0{unsafe{hi5_tls_free(tls);}}
                        // A redirect target that fails to start is a job
                        // error; the waiting state is discarded.
                        let _=wait;
                        jobs[i].result=Some(Err(e));done+=1;
                    }
                }
            }
            let active_count=active.iter().filter(|a|a.is_some()).count();
            let secure_count=active.iter().filter_map(|a|a.as_ref()).filter(|a|a.secure).count();
            max_active=max_active.max(active_count);
            max_secure=max_secure.max(secure_count);
            if active_count==0{
                if waits.iter().all(|w|w.is_none()){break;}
                // Waiting jobs could not be admitted (TLS pool held by a
                // parked connection was already evicted in tls_alloc, so
                // this is a genuine stall): fail them rather than spin.
                serial::line("H5K: PARALLEL_STALL");
                for i in 0..jobs.len(){
                    if waits[i].is_some(){jobs[i].result=Some(Err("Parallel scheduler stall"));waits[i]=None;done+=1;}
                }
                break;
            }
            let any=self.poll();
            let mut progressed=any;
            for slot in 0..active.len(){
                let Some(mut a)=active[slot].take()else{continue;};
                match self.par_step(&mut a){
                    ParStep::Pending=>{active[slot]=Some(a);},
                    ParStep::Done(result)=>{
                        progressed=true;done+=1;
                        serial::metric("H5K: PARALLEL_JOB_END=",a.job as u64);
                        jobs[a.job].result=Some(result);
                    },
                    ParStep::Redirect(next)=>{
                        progressed=true;
                        serial::metric("H5K: PARALLEL_JOB_REDIRECT=",a.job as u64);
                        let hop=a.hop+1;
                        waits[a.job]=Some(ParWait{current:next,hop,etag:alloc::vec::Vec::new(),fallback:false});
                    },
                    ParStep::Fallback=>{
                        progressed=true;
                        serial::metric("H5K: PARALLEL_JOB_FALLBACK=",a.job as u64);
                        waits[a.job]=Some(ParWait{current:a.current.clone(),hop:a.hop,etag:a.etag.clone(),fallback:true});
                    }
                }
            }
            if !progressed{p::wait_tick();}
        }
        if cancelled{
            serial::line("H5K: PARALLEL_CANCELLED");
            for slot in active.iter_mut(){
                if let Some(mut a)=slot.take(){self.par_close(&mut a,false,&[]);}
            }
            for i in 0..jobs.len(){
                if jobs[i].result.is_none(){jobs[i].result=Some(Err("Navigation cancelled"));}
            }
        }
        // Oversize responses fall back to the sequential path, which has
        // the full MAX_RESPONSE buffer and pooled-connection reuse.
        for i in 0..jobs.len(){
            let fallback=waits.get(i).and_then(|w|w.as_ref()).is_some_and(|w|w.fallback);
            if !fallback||cancelled{continue;}
            serial::metric("H5K: PARALLEL_FALLBACK_RUN=",i as u64);
            let mut buf=alloc::vec::Vec::new();
            if buf.try_reserve_exact(MAX_RESPONSE).is_err(){jobs[i].result=Some(Err("Response exceeds preview limit"));continue;}
            buf.resize(MAX_RESPONSE,0);
            let response:&mut[u8;MAX_RESPONSE]=buf.as_mut_slice().try_into().unwrap();
            jobs[i].result=Some(if jobs[i].kind==2{
                let base=jobs[i].base.clone();let url=jobs[i].url.clone();
                self.get_script(&base,&url,response).map(|n|ParOut{body:response[..n].to_vec(),final_url:url,status:200,meta:crate::http::Metadata::UNKNOWN})
            }else{
                let url=jobs[i].url.clone();
                self.get_subresource(&url,response).map(|(n,final_url,len,status,meta)|ParOut{body:response[..n].to_vec(),final_url:final_url[..len].to_vec(),status,meta})
            });
            done+=1;
        }
        serial::metric("H5K: PARALLEL_MAX_ACTIVE=",max_active as u64);
        serial::metric("H5K: PARALLEL_MAX_SECURE=",max_secure as u64);
        serial::metric("H5K: PARALLEL_DONE=",done as u64);
        serial::metric("H5K: PARALLEL_TICKS=",p::ticks().saturating_sub(batch_start));
        if max_active>=2{serial::line("H5K: PARALLEL_OVERLAP_OK");}
    }
    // Resolve, ARP and SYN one job. DNS/ARP waits dispatch TCP segments
    // for already-active jobs (recv_dispatch), so starting a job does not
    // lose their data.
    fn par_start(&mut self,job:usize,spec:&ParJob,wait:ParWait,host:alloc::vec::Vec<u8>,port:u16,secure:bool,tls:i32)->Result<ParActive,(&'static str,ParWait)>{
        let cross=spec.kind==2&&!crate::hi5webcore::same_origin(&spec.base,&spec.url);
        let ip=match numeric(&host){Some(ip)=>ip,None=>match self.resolve(&host){Ok(ip)=>ip,Err(e)=>return Err((e,wait))}};
        if !valid(ip)||ip==self.ip||(cross&&!public_resource_ip(ip)){return Err(("Unsupported destination",wait));}
        let hop=match self.hop(ip){Some(h)=>h,None=>return Err(("No route to destination",wait))};
        let mac=match self.arp(hop){Some(m)=>m,None=>return Err(("ARP timeout",wait))};
        serial::line("H5K: NET_ARP_OK");
        if !self.conns.iter().any(|c|c.state==ConnState::Closed){return Err(("TCP connection table full",wait));}
        self.next_port=if self.next_port==65535{49152}else{self.next_port+1};
        self.next_seq=self.next_seq.wrapping_add(0x10001);
        let (local_port,seq)=(self.next_port,self.next_seq);
        let conn=match self.alloc_conn(ConnState::SynSent,local_port,mac,ip,port,seq,0){Some(c)=>c,None=>return Err(("TCP connection table full",wait))};
        // Build the GET request exactly as request_inner does for kind 1/2.
        let req=match self.par_request(spec,&wait,secure){Ok(r)=>r,Err(e)=>{self.conns[conn]=EMPTY_CONN;return Err((e,wait));}};
        if !self.packet(mac,ip,port,local_port,seq,0,2,&[]){
            self.conns[conn]=EMPTY_CONN;
            return Err(("TX timeout",wait));
        }
        self.fetch_seq+=1;
        serial::metric("H5K: FETCH_SEQ=",self.fetch_seq);
        serial::metric("H5K: FETCH_SECURE=",secure as u64);
        let budget=if spec.kind==2{3000}else{24000};
        let mut wire=alloc::vec::Vec::new();
        if wire.try_reserve_exact(PAR_WIRE).is_err(){self.conns[conn]=EMPTY_CONN;return Err(("Parallel buffer allocation",wait));}
        wire.resize(PAR_WIRE,0);
        Ok(ParActive{
            job,kind:spec.kind,prio:spec.prio,orig:spec.url.clone(),base:spec.base.clone(),
            current:wait.current,hop:wait.hop,etag:wait.etag,host,port,secure,conn,tls,
            phase:ParPhase::Connecting,retries:1,req,req_off:0,req_flushed:false,
            wire,used:0,head:alloc::vec::Vec::new(),status:0,headers_checked:false,
            verified:false,fetch_start:p::ticks(),request_sent:0,first_byte:None,
            deadline:p::ticks()+budget,last_progress:p::ticks(),syn_deadline:p::ticks()+200,
        })
    }
    fn par_request(&mut self,spec:&ParJob,wait:&ParWait,secure:bool)->Result<alloc::vec::Vec<u8>,&'static str>{
        let url=&wait.current;
        let (host,_,path)=parse_url(url).ok_or("Use http:// or https://host/path")?;
        let scheme=if secure{8}else{7};
        let hostport=&url[scheme..url.iter().enumerate().skip(scheme).find(|(_,b)|**b==b'/').map(|(i,_)|i).unwrap_or(url.len())];
        let mut req=alloc::vec::Vec::new();
        req.extend_from_slice(b"GET ");req.extend_from_slice(path);
        req.extend_from_slice(b" HTTP/1.1\r\nHost: ");req.extend_from_slice(hostport);
        req.extend_from_slice(b"\r\nUser-Agent: Hi5Browser/0.3.5\r\nAccept: text/html,application/xhtml+xml,image/webp,image/png,image/jpeg,image/gif,image/svg+xml,application/octet-stream,*/*;q=0.8\r\nAccept-Encoding: gzip\r\nConnection: keep-alive\r\n");
        let cross=spec.kind==2&&!crate::hi5webcore::same_origin(&spec.base,&spec.url);
        if cross{
            let origin=crate::hi5webcore::origin(&spec.base).ok_or("Document origin")?;
            req.extend_from_slice(b"Origin: ");req.extend_from_slice(origin);req.extend_from_slice(b"\r\n");
        }
        if wait.hop==0&&!wait.etag.is_empty(){
            req.extend_from_slice(b"If-None-Match: ");req.extend_from_slice(&wait.etag);req.extend_from_slice(b"\r\n");
        }
        let creds=spec.kind==1||!cross;
        if creds{
            let top=self.top_host();
            if let Some(cookie)=self.jar.header_ctx(host,path,secure,crate::security::now().unwrap_or(0),top.as_deref(),b"GET",false){
                req.extend_from_slice(b"Cookie: ");req.extend_from_slice(cookie.as_bytes());req.extend_from_slice(b"\r\n");
                serial::line("H5K: COOKIE_SENT");
            }
        }
        req.extend_from_slice(b"\r\n");
        if req.len()>16384{return Err("Request head too large");}
        Ok(req)
    }
    fn conn_send(&mut self,conn:usize,data:&[u8])->bool{
        if data.is_empty()||data.len()>1000{return false;}
        let c=&self.conns[conn];
        let (mac,ip,port,local,seq,remote)=(c.mac,c.remote_ip,c.remote_port,c.local_port,c.seq,c.remote);
        if !self.packet(mac,ip,port,local,seq,remote,0x18,data){return false;}
        self.conns[conn].seq=seq.wrapping_add(data.len()as u32);
        true
    }
    // Drain in-order bytes from a connection buffer. Returns (n, fin, rst).
    fn conn_drain(&mut self,conn:usize,out:&mut[u8])->(usize,bool,bool){
        let c=&mut self.conns[conn];
        if c.rx_pos<c.rx_len{
            let n=(c.rx_len-c.rx_pos).min(out.len());
            out[..n].copy_from_slice(&c.rx[c.rx_pos..c.rx_pos+n]);
            c.rx_pos+=n;
            let fin=c.peer_fin&&c.rx_pos==c.rx_len;
            if c.rx_pos==c.rx_len{c.rx_pos=0;c.rx_len=0;}
            return (n,fin,false);
        }
        (0,c.peer_fin,c.rst)
    }
    fn par_step(&mut self,a:&mut ParActive)->ParStep{
        let now=p::ticks();
        if now>=a.deadline{
            self.par_close(a,false,&[]);
            return ParStep::Done(Err("Parallel fetch deadline"));
        }
        match a.phase{
            ParPhase::Connecting=>{
                if self.conns[a.conn].rst{self.par_close(a,false,&[]);return ParStep::Done(Err("TCP reset"));}
                if self.conns[a.conn].synack{
                    let c=&mut self.conns[a.conn];
                    c.seq=c.seq.wrapping_add(1);c.acked=c.seq;
                    let (mac,ip,port,local,seq,remote)=(c.mac,c.remote_ip,c.remote_port,c.local_port,c.seq,c.remote);
                    if !self.packet(mac,ip,port,local,seq,remote,0x10,&[]){
                        self.par_close(a,false,&[]);return ParStep::Done(Err("ACK failed"));
                    }
                    serial::line("H5K: NET_TCP_OK");
                    a.last_progress=now;
                    if a.secure{
                        // Start this job's own BearSSL context.
                        let mut seed=[0;48];
                        if !crate::security::random(&mut seed){self.par_close(a,false,&[]);return ParStep::Done(Err("HTTPS requires hardware entropy"));}
                        let epoch=match crate::security::now(){Some(e)=>e,None=>{crate::account::wipe(&mut seed);self.par_close(a,false,&[]);return ParStep::Done(Err("HTTPS requires a valid UTC clock"));}};
                        let mut name=[0u8;254];name[..a.host.len()].copy_from_slice(&a.host);
                        let code=unsafe{hi5_tls_start(a.tls,name.as_ptr(),epoch,seed.as_ptr())};
                        crate::account::wipe(&mut seed);
                        if code!=0{serial::metric("H5K: TLS_ERROR=",code as u64);self.par_close(a,false,&[]);return ParStep::Done(Err("TLS handshake or certificate verification failed"));}
                        a.phase=ParPhase::Tls;
                    }else{
                        a.phase=ParPhase::Send;
                    }
                    return ParStep::Pending;
                }
                if now>=a.syn_deadline{
                    if a.retries==0{self.par_close(a,false,&[]);return ParStep::Done(Err("TCP connect timeout"));}
                    a.retries-=1;a.syn_deadline=now+200;
                    let c=&self.conns[a.conn];
                    let (mac,ip,port,local,seq)=(c.mac,c.remote_ip,c.remote_port,c.local_port,c.seq);
                    if !self.packet(mac,ip,port,local,seq,0,2,&[]){self.par_close(a,false,&[]);return ParStep::Done(Err("TX timeout"));}
                }
                ParStep::Pending
            },
            ParPhase::Send=>{
                // One outstanding write: wait until the peer ACKs what we
                // sent, as the demux drops data acking beyond our seq.
                if self.conns[a.conn].acked==self.conns[a.conn].seq&&a.req_off<a.req.len(){
                    let end=(a.req_off+1000).min(a.req.len());
                    let chunk=a.req[a.req_off..end].to_vec();
                    if !self.conn_send(a.conn,&chunk){self.par_close(a,false,&[]);return ParStep::Done(Err("Request failed"));}
                    a.req_off=end;a.last_progress=now;
                    if a.req_off>=a.req.len(){a.request_sent=now;a.phase=ParPhase::Read;}
                }
                ParStep::Pending
            },
            ParPhase::Read=>{
                let mut buf=[0u8;B];
                let (n,fin,rst)=self.conn_drain(a.conn,&mut buf);
                if rst&&n==0{self.par_close(a,false,&[]);return ParStep::Done(Err("TCP reset"));}
                if n>0{
                    if a.used+n>PAR_WIRE{self.par_close(a,false,&[]);return ParStep::Fallback;}
                    a.wire[a.used..a.used+n].copy_from_slice(&buf[..n]);a.used+=n;
                    if a.first_byte.is_none(){a.first_byte=Some(now);}
                    a.last_progress=now;
                    if let Some(step)=self.par_check(a,fin){return step;}
                }else if fin{
                    if let Some(step)=self.par_check(a,true){return step;}
                    self.par_close(a,false,&[]);return ParStep::Done(Err("Incomplete HTTP body"));
                }else if now.saturating_sub(a.last_progress)>1000{
                    self.par_close(a,false,&[]);return ParStep::Done(Err("TCP read timeout"));
                }
                ParStep::Pending
            },
            ParPhase::Tls=>self.par_step_tls(a),
        }
    }
    // Drive one BearSSL engine until it needs network input we do not
    // have, our one outstanding TCP write is unacked, or the HTTP
    // response completes. Bounded iterations keep other jobs moving.
    fn par_step_tls(&mut self,a:&mut ParActive)->ParStep{
        for _ in 0..64{
            let now=p::ticks();
            let state=unsafe{hi5_tls_state(a.tls)};
            if state&1!=0{
                // BR_SSL_CLOSED
                let err=unsafe{hi5_tls_error(a.tls)};
                if err!=0{
                    serial::metric("H5K: TLS_ERROR=",err as u64);
                    self.par_close(a,false,&[]);
                    return ParStep::Done(Err("TLS handshake or certificate verification failed"));
                }
                if let Some(step)=self.par_check(a,true){return step;}
                self.par_close(a,false,&[]);
                return ParStep::Done(Err("Incomplete HTTP body"));
            }
            if !a.verified&&state&(8|16)!=0{
                a.verified=true;serial::line("H5K: TLS_VERIFIED");
            }
            let mut progressed=false;
            if state&2!=0{
                // SENDREC: one outstanding TCP write at a time.
                if self.conns[a.conn].acked!=self.conns[a.conn].seq{return ParStep::Pending;}
                let mut len=0usize;
                let ptr=unsafe{hi5_tls_sendrec_buf(a.tls,&mut len)};
                if ptr.is_null()||len==0{return ParStep::Pending;}
                let n=len.min(1000);
                let chunk=unsafe{core::slice::from_raw_parts(ptr,n)}.to_vec();
                if !self.conn_send(a.conn,&chunk){self.par_close(a,false,&[]);return ParStep::Done(Err("Request failed"));}
                unsafe{hi5_tls_sendrec_ack(a.tls,n);}
                a.last_progress=now;progressed=true;
            }
            // SENDAPP before RECVREC: both bits are set after the
            // handshake, and waiting for record input first would
            // starve the request queue forever (GOV.UK CSS timeout).
            if state&8!=0&&a.req_off<a.req.len(){
                // SENDAPP: queue the HTTP request once the handshake allows.
                let mut len=0usize;
                let ptr=unsafe{hi5_tls_sendapp_buf(a.tls,&mut len)};
                if ptr.is_null()||len==0{return ParStep::Pending;}
                let n=len.min(a.req.len()-a.req_off);
                unsafe{core::ptr::copy_nonoverlapping(a.req.as_ptr().add(a.req_off),ptr,n);hi5_tls_sendapp_ack(a.tls,n);}
                a.req_off+=n;progressed=true;
                if a.req_off>=a.req.len()&&!a.req_flushed{
                    unsafe{hi5_tls_flush(a.tls);}
                    a.req_flushed=true;a.request_sent=now;
                }
            }
            if state&16!=0{
                // RECVAPP: decrypted response bytes.
                let mut len=0usize;
                let ptr=unsafe{hi5_tls_recvapp_buf(a.tls,&mut len)};
                if ptr.is_null()||len==0{return ParStep::Pending;}
                if a.used+len>PAR_WIRE{self.par_close(a,false,&[]);return ParStep::Fallback;}
                let src=unsafe{core::slice::from_raw_parts(ptr,len)};
                a.wire[a.used..a.used+len].copy_from_slice(src);
                a.used+=len;
                unsafe{hi5_tls_recvapp_ack(a.tls,len);}
                if a.first_byte.is_none(){a.first_byte=Some(now);}
                a.last_progress=now;progressed=true;
                if let Some(step)=self.par_check(a,false){return step;}
            }
            if state&4!=0{
                // RECVREC: feed decrypted-record input from the conn buffer.
                let mut len=0usize;
                let ptr=unsafe{hi5_tls_recvrec_buf(a.tls,&mut len)};
                if ptr.is_null()||len==0{return ParStep::Pending;}
                let out=unsafe{core::slice::from_raw_parts_mut(ptr,len)};
                let (n,fin,rst)=self.conn_drain(a.conn,out);
                if n>0{
                    unsafe{hi5_tls_recvrec_ack(a.tls,n);}
                    a.last_progress=now;progressed=true;
                }else if rst{
                    self.par_close(a,false,&[]);return ParStep::Done(Err("TCP reset"));
                }else if fin{
                    if let Some(step)=self.par_check(a,true){return step;}
                    self.par_close(a,false,&[]);return ParStep::Done(Err("Incomplete HTTP body"));
                }else if now.saturating_sub(a.last_progress)>1000{
                    self.par_close(a,false,&[]);return ParStep::Done(Err("TCP read timeout"));
                }else{
                    return ParStep::Pending;
                }
            }
            if !progressed{return ParStep::Pending;}
        }
        ParStep::Pending
    }
    // HTTP completion / redirect / policy checks over the wire buffer,
    // mirroring request_inner. Returns Some only on a terminal outcome.
    fn par_check(&mut self,a:&mut ParActive,fin:bool)->Option<ParStep>{
        if a.status==0&&a.wire[..a.used].windows(2).any(|w|w==b"\r\n"){
            match crate::http::status_code(&a.wire[..a.used]){
                Some(s)=>{a.status=s;serial::metric("H5K: HTTP_STATUS=",s as u64);},
                None=>{self.par_close(a,false,&[]);return Some(ParStep::Done(Err("Invalid HTTP status")));}
            }
        }
        if a.head.is_empty(){
            if let Some(e)=a.wire[..a.used].windows(4).position(|v|v==b"\r\n\r\n"){
                a.head.extend_from_slice(&a.wire[..e+4]);
            }
        }
        match crate::http::redirect(&a.wire[..a.used]){
            Ok(Some(location))=>{
                let mut next=[0;crate::http::URL_CAP];
                let n=match crate::http::resolve_url(&a.current,location,&mut next){Some(n)=>n,None=>{self.par_close(a,false,&[]);return Some(ParStep::Done(Err("Redirect invalid or too long")));}};
                let next=next[..n].to_vec();
                let limit=if a.kind==2{3}else{5};
                let blocked=a.hop+1>=limit
                    ||(a.current.starts_with(b"https://")&&!next.starts_with(b"https://"))
                    ||next==a.current
                    ||(a.kind==2&&!crate::hi5webcore::same_origin(&a.orig,&next));
                self.par_close(a,false,&[]);
                if blocked{return Some(ParStep::Done(Err("HTTP redirect blocked or limit")));}
                serial::line("H5K: HTTP_REDIRECT_FOLLOWED");
                return Some(ParStep::Redirect(next));
            },
            Ok(None)=>{},
            Err(e)=>{self.par_close(a,false,&[]);return Some(ParStep::Done(Err(e)));}
        }
        if a.kind==2&&!a.headers_checked&&a.status==200&&!a.head.is_empty(){
            let cross=!crate::hi5webcore::same_origin(&a.base,&a.orig);
            let origin=if cross{crate::hi5webcore::origin(&a.base)}else{None};
            if !crate::http::script_headers(&a.wire[..a.used],origin){
                self.par_close(a,false,&[]);
                return Some(ParStep::Done(Err("Script MIME/CORS policy")));
            }
            a.headers_checked=true;
        }
        let meta=crate::http::metadata(&a.wire[..a.used]);
        match crate::http::complete_reuse(&mut a.wire,a.used,fin){
            Ok(Some((len,mode,_consumed,left,reusable)))=>{
                serial::line(match mode{0=>"H5K: HTTP_LENGTH_OK",1=>"H5K: HTTP_CLOSE_OK",_=>"H5K: HTTP_CHUNKED_OK"});
                serial::metric("H5K: HTTP_DOWNLOAD_BYTES=",len as u64);
                let body=a.wire[..len].to_vec();
                let left_bytes=if left<=B{a.wire[len..len+left].to_vec()}else{alloc::vec::Vec::new()};
                let now=p::ticks();
                let fb=a.first_byte.unwrap_or(now);
                serial::metric("H5K: FETCH_TTFB_TICKS=",fb.saturating_sub(a.request_sent));
                serial::metric("H5K: FETCH_DOWNLOAD_TICKS=",now.saturating_sub(fb));
                serial::metric("H5K: FETCH_WIRE_BYTES=",a.used as u64);
                serial::metric("H5K: FETCH_BODY_BYTES=",len as u64);
                serial::metric("H5K: FETCH_TOTAL_TICKS=",now.saturating_sub(a.fetch_start));
                // Cookies from the captured head, same policy as sequential.
                let cross=a.kind==2&&!crate::hi5webcore::same_origin(&a.base,&a.orig);
                if (a.kind==1||!cross)&&!a.head.is_empty(){
                    if let Some((host,_,path))=parse_url(&a.current){
                        let host=host.to_vec();let path=path.to_vec();
                        let stored=self.jar.store_head(&a.head,&host,&path,a.secure,crate::security::now().unwrap_or(0));
                        if stored>0{serial::metric("H5K: COOKIE_STORED=",stored as u64);}
                    }
                }
                let out=self.par_finalize(a,body,a.status,meta);
                // Park only when nothing decrypted/encrypted is stranded
                // in the engine or conn buffer beyond the left bytes.
                let stranded=self.conns[a.conn].rx_pos<self.conns[a.conn].rx_len
                    ||(a.secure&&unsafe{hi5_tls_state(a.tls)}&16!=0);
                self.par_close(a,reusable&&left<=B&&!stranded,&left_bytes);
                if a.status==200{serial::line("H5K: HTTP_DOWNLOAD_OK");}else{serial::line("H5K: HTTP_ERROR_PAGE");}
                Some(ParStep::Done(out))
            },
            Ok(None)=>{
                if fin{self.par_close(a,false,&[]);Some(ParStep::Done(Err("Incomplete HTTP body")))}
                else{None}
            },
            Err(e)=>{
                // A gzip body that expands past the parallel wire cap is
                // retried on the sequential full-size path.
                self.par_close(a,false,&[]);
                if e=="Decoded body exceeds buffer"{Some(ParStep::Fallback)}
                else{Some(ParStep::Done(Err(e)))}
            }
        }
    }
    // Cache store / 304 revalidation / script status, as get_subresource
    // and get_script apply on the sequential path.
    fn par_finalize(&mut self,a:&ParActive,body:alloc::vec::Vec<u8>,status:u16,meta:crate::http::Metadata)->Result<ParOut,&'static str>{
        if a.kind==2{
            if status!=200{return Err("Script HTTP status");}
            return Ok(ParOut{body,final_url:a.current.clone(),status,meta});
        }
        if status==304{
            if let Some(e)=self.cache.iter().find(|e|e.url==a.orig){
                let body=e.body.clone();let meta=e.meta;
                self.cache_hits+=1;serial::metric("H5K: HTTP_CACHE_REVALIDATED=",self.cache_hits);
                return Ok(ParOut{body,final_url:a.current.clone(),status:200,meta});
            }
            return Err("Cache revalidation without entry");
        }
        let now=crate::security::now().unwrap_or(0);
        if status==200&&body.len()<=512*1024&&now>0{
            let mut max_age:Option<u64>=None;let mut store=true;let mut new_etag=alloc::vec::Vec::new();
            for line in a.head.split(|v|*v==b'\n').skip(1){
                let line=line.strip_suffix(b"\r").unwrap_or(line);
                let Some(i)=line.iter().position(|v|*v==b':')else{continue;};
                let name=&line[..i];let mut v=&line[i+1..];
                while v.first()==Some(&b' '){v=&v[1..];}
                if name.eq_ignore_ascii_case(b"cache-control"){
                    let text=alloc::string::String::from_utf8_lossy(v).to_ascii_lowercase();
                    if text.contains("no-store")||text.contains("private")||text.contains("no-cache"){store=false;}
                    if let Some(i)=text.find("max-age="){
                        max_age=text[i+8..].split(|c:char|!c.is_ascii_digit()).next().and_then(|d|d.parse().ok());
                    }
                }else if name.eq_ignore_ascii_case(b"etag"){new_etag=v.to_vec();}
                else if name.eq_ignore_ascii_case(b"set-cookie"){store=false;}
            }
            if store{
                if let Some(ma)=max_age.filter(|ma|*ma>0){
                    self.cache.retain(|e|e.url!=a.orig);
                    if self.cache.len()>=32{self.cache.remove(0);}
                    self.cache.push(CacheEntry{url:a.orig.clone(),body:body.clone(),expires:now+ma.min(86400),etag:new_etag,meta});
                    serial::metric("H5K: HTTP_CACHE_ENTRIES=",self.cache.len() as u64);
                }
            }
        }
        Ok(ParOut{body,final_url:a.current.clone(),status,meta})
    }
    // Close one parallel connection: park it for keep-alive reuse when
    // asked and the pool slot is free, else FIN (plus TLS close_notify
    // when it can be sent immediately) and free the context.
    fn par_close(&mut self,a:&mut ParActive,park:bool,left:&[u8]){
        let conn=a.conn;
        if park&&left.len()<=B&&a.host.len()<=253&&self.cached.is_none(){
            let e=&self.conns[conn];
            let mut c=CachedConn{host:[0;253],host_len:a.host.len(),port:a.port,secure:a.secure,mac:e.mac,ip:e.remote_ip,local_port:e.local_port,seq:e.seq,remote:e.remote,stash:[0;B],stash_pos:0,stash_len:0,left:[0;B],left_len:left.len(),expires:p::ticks()+3000,tls_id:a.tls};
            c.host[..a.host.len()].copy_from_slice(&a.host);
            c.left[..left.len()].copy_from_slice(left);
            a.tls=-1;
            self.cached=Some(c);
            self.conns[conn]=EMPTY_CONN;
            serial::line("H5K: HTTP_CONN_POOLED");
            return;
        }
        if a.secure&&a.tls>=0{
            unsafe{hi5_tls_engine_close(a.tls);}
            // Best-effort close_notify: send one record if the engine
            // offers it and no write is outstanding. Never blocks.
            if self.conns[conn].acked==self.conns[conn].seq&&unsafe{hi5_tls_state(a.tls)}&2!=0{
                let mut len=0usize;
                let ptr=unsafe{hi5_tls_sendrec_buf(a.tls,&mut len)};
                if !ptr.is_null()&&len>0{
                    let n=len.min(1000);
                    let chunk=unsafe{core::slice::from_raw_parts(ptr,n)}.to_vec();
                    let _=self.conn_send(conn,&chunk);
                }
            }
            unsafe{hi5_tls_free(a.tls);}
            a.tls=-1;
        }
        let c=&self.conns[conn];
        let (mac,ip,port,local,seq,remote)=(c.mac,c.remote_ip,c.remote_port,c.local_port,c.seq,c.remote);
        // Do not rewind the port/seq allocators to this connection:
        // a still-active parallel job may own local+1, and the next
        // par_start would collide with it (queued-photo9 RST).
        self.conns[conn]=EMPTY_CONN;
        let _=self.packet(mac,ip,port,local,seq,remote,0x11,&[]);
    }
    // Prefetch external scripts in parallel (priority 1) into a bounded
    // cache that get_script consumes in execution order. Execution order
    // and policy are unchanged; only the network waits overlap.
    pub fn prefetch_scripts(&mut self,base:&[u8],urls:&[alloc::vec::Vec<u8>]){
        let job_urls:alloc::vec::Vec<alloc::vec::Vec<u8>>=urls.iter()
            .filter(|u|!self.prefetch.iter().any(|(p,_)|p==*u))
            .take(32).cloned().collect();
        let mut jobs:alloc::vec::Vec<ParJob>=job_urls.iter()
            .map(|u|ParJob{url:u.clone(),prio:1,kind:2,base:base.to_vec(),result:None})
            .collect();
        if jobs.len()<2{return;}
        serial::metric("H5K: SCRIPT_PREFETCH_JOBS=",jobs.len()as u64);
        self.get_parallel(&mut jobs);
        let mut stored=0usize;let mut bytes=0usize;
        for (job,url) in jobs.into_iter().zip(job_urls.iter()){
            if let Some(Ok(out))=job.result{
                bytes+=out.body.len();
                if bytes<=8*1024*1024&&self.prefetch.len()<32{
                    self.prefetch.push((url.clone(),out.body));stored+=1;
                }
            }
        }
        serial::metric("H5K: SCRIPT_PREFETCH_STORED=",stored as u64);
    }
}
// M2b stage 3b parallel fetch types. Priority: CSS 0, JS 1, images 2.
pub const PAR_PER_HOST:usize=2;
const PAR_WIRE:usize=1024*1024+128*1024;
pub struct ParJob{pub url:alloc::vec::Vec<u8>,pub prio:u8,pub kind:u8,pub base:alloc::vec::Vec<u8>,pub result:Option<Result<ParOut,&'static str>>}
pub struct ParOut{pub body:alloc::vec::Vec<u8>,pub final_url:alloc::vec::Vec<u8>,pub status:u16,pub meta:crate::http::Metadata}
struct ParWait{current:alloc::vec::Vec<u8>,hop:u8,etag:alloc::vec::Vec<u8>,fallback:bool}
#[derive(Clone,Copy,PartialEq)]
enum ParPhase{Connecting,Send,Read,Tls}
struct ParActive{
    job:usize,kind:u8,prio:u8,orig:alloc::vec::Vec<u8>,base:alloc::vec::Vec<u8>,
    current:alloc::vec::Vec<u8>,hop:u8,etag:alloc::vec::Vec<u8>,
    host:alloc::vec::Vec<u8>,port:u16,secure:bool,conn:usize,tls:i32,
    phase:ParPhase,retries:u8,req:alloc::vec::Vec<u8>,req_off:usize,req_flushed:bool,
    wire:alloc::vec::Vec<u8>,used:usize,head:alloc::vec::Vec<u8>,status:u16,
    headers_checked:bool,verified:bool,fetch_start:u64,request_sent:u64,
    first_byte:Option<u64>,deadline:u64,last_progress:u64,syn_deadline:u64,
}
enum ParStep{Pending,Done(Result<ParOut,&'static str>),Redirect(alloc::vec::Vec<u8>),Fallback}
// Scheduler admission: global cap MAX_CONN, per-host cap PAR_PER_HOST
// (host comparison case-insensitive, as DNS names are).
fn par_admit(active_total:usize,active_hosts:&[&[u8]],host:&[u8])->bool{
    active_total<MAX_CONN
        &&active_hosts.iter().filter(|h|h.eq_ignore_ascii_case(host)).count()<PAR_PER_HOST
}
// Park a reusable connection in the Nic instead of closing it. Tcp::drop
// would reset it, so closed is set without sending FIN/RST.
fn park_conn(stream:&mut WebStream,host:&[u8],port:u16,secure:bool,left:&[u8]){
    if host.len()>253||left.len()>B{stream.finish();return;}
    let mut c=CachedConn{host:[0;253],host_len:host.len(),port,secure,mac:[0;6],ip:ZERO,local_port:0,seq:0,remote:0,stash:[0;B],stash_pos:0,stash_len:0,left:[0;B],left_len:left.len(),expires:p::ticks()+3000,tls_id:-1};
    c.host[..host.len()].copy_from_slice(host);c.left[..left.len()].copy_from_slice(left);
    match stream{
        WebStream::Plain(t)=>{let e=&t.nic.conns[t.conn];c.mac=e.mac;c.ip=e.remote_ip;c.remote=e.remote;c.local_port=e.local_port;c.seq=e.seq;t.closed=true;t.nic.drop_cached();t.nic.cached=Some(c);},
        WebStream::Secure(s)=>{let e=&s.tcp.nic.conns[s.tcp.conn];c.mac=e.mac;c.ip=e.remote_ip;c.remote=e.remote;c.local_port=e.local_port;c.seq=e.seq;c.stash=s.stash;c.stash_pos=s.pos;c.stash_len=s.len;c.tls_id=s.tls;s.tls=-1;s.tcp.closed=true;s.tcp.nic.drop_cached();s.tcp.nic.cached=Some(c);},
    }
    serial::line("H5K: HTTP_CONN_POOLED");
}
/// Bounded, single-outstanding-write transport handle: an index into the
/// Nic connection table. Not yet a general TCP socket: no congestion
/// control, write retransmission, partial ACKs or reassembly. The borrow
/// of Nic remains until the stage 2 scheduler drives several handles.
pub struct Tcp<'a>{nic:&'a mut Nic,conn:usize,closed:bool}
impl Tcp<'_>{
    pub fn write_request(&mut self,data:&[u8])->Result<(),&'static str>{
        if self.closed||data.is_empty()||data.len()>1000{return Err("TCP write bounds");}
        let c=&self.nic.conns[self.conn];
        let (mac,ip,port,local,seq,remote)=(c.mac,c.remote_ip,c.remote_port,c.local_port,c.seq,c.remote);
        if !self.nic.packet(mac,ip,port,local,seq,remote,0x18,data){return Err("Request failed");}
        self.nic.conns[self.conn].seq=seq.wrapping_add(data.len()as u32);Ok(())
    }
    // Complete a normal HTTP connection instead of unconditionally resetting it.
    // Bound the close wait; no close failure can manufacture a successful HTTP body.
    fn finish(&mut self){
        if self.closed{return;}
        let c=&self.nic.conns[self.conn];
        let (mac,ip,port,local,seq,remote)=(c.mac,c.remote_ip,c.remote_port,c.local_port,c.seq,c.remote);
        self.nic.conns[self.conn].state=ConnState::FinWait;
        if !self.nic.packet(mac,ip,port,local,seq,remote,0x11,&[]){return;}
        self.nic.conns[self.conn].seq=seq.wrapping_add(1);
        let end=p::ticks()+100;
        loop{
            let c=&self.nic.conns[self.conn];
            if c.rst{self.closed=true;return;}
            if c.fin_acked&&c.peer_fin{self.closed=true;serial::line("H5K: NET_TCP_CLOSE_OK");return;}
            if !before(end){break;}
            if !self.nic.poll(){p::wait_tick();}
        }
        serial::line("H5K: NET_TCP_CLOSE_TIMEOUT");
        // Drop sends an abort only if graceful close did not complete.
    }
    pub fn read(&mut self,out:&mut[u8;B],overall:u64)->Result<(usize,bool),&'static str>{
        if self.closed{return Ok((0,true));}
        let end=p::ticks()+1000;
        loop{
            {
                let c=&mut self.nic.conns[self.conn];
                if c.rx_pos<c.rx_len{
                    let n=(c.rx_len-c.rx_pos).min(B);
                    out[..n].copy_from_slice(&c.rx[c.rx_pos..c.rx_pos+n]);
                    c.rx_pos+=n;
                    let fin=c.peer_fin&&c.rx_pos==c.rx_len;
                    if c.rx_pos==c.rx_len{c.rx_pos=0;c.rx_len=0;}
                    return Ok((n,fin));
                }
                if c.ack_failed{return Err("TCP ACK failed");}
                if c.rst{return Err("TCP reset");}
                if c.peer_fin{return Ok((0,true));}
            }
            if !before(end)||!before(overall){return Err("TCP read timeout");}
            if !self.nic.poll(){p::wait_tick();}
        }
    }
}
impl Drop for Tcp<'_>{
    fn drop(&mut self){
        let c=&self.nic.conns[self.conn];
        let (mac,ip,port,local,seq,remote)=(c.mac,c.remote_ip,c.remote_port,c.local_port,c.seq,c.remote);
        // Allocators resume from this connection, as when Nic owned seq/port.
        self.nic.next_port=local;self.nic.next_seq=seq;
        self.nic.conns[self.conn]=EMPTY_CONN;
        if !self.closed{let _=self.nic.packet(mac,ip,port,local,seq,remote,0x14,&[]);}
        self.closed=true;
    }
}

#[derive(Clone,Copy)]struct Lease{ip:[u8;4],mask:[u8;4],gateway:[u8;4],dns:[u8;4],server:[u8;4],seconds:u32}
fn valid(ip:[u8;4])->bool{ip[0]!=0&&ip[0]!=127&&ip[0]<224}
fn numeric(s:&[u8])->Option<[u8;4]>{let mut it=s.split(|b|*b==b'.');let mut ip=[0;4];for x in &mut ip{*x=decimal(it.next()?,255)? as u8;}if it.next().is_some(){return None;}Some(ip)}
fn public_resource_ip(ip:[u8;4])->bool{let[a,b,c,_]=ip;!matches!(a,0|10|127|224..=255)&&!(a==100&&(64..=127).contains(&b))&&!(a==169&&b==254)&&!(a==172&&(16..=31).contains(&b))&&!(a==192&&(b==168||b==0||(b==88&&c==99)))&&!(a==198&&(b==18||b==19||(b==51&&c==100)))&&!(a==203&&b==0&&c==113)}
fn parse_url(url:&[u8])->Option<(&[u8],u16,&[u8])>{
    let (r,default_port)=if let Some(r)=url.strip_prefix(b"https://"){(r,443)}else{(url.strip_prefix(b"http://")?,80)};let i=r.iter().position(|b|*b==b'/').unwrap_or(r.len());let path=if i==r.len(){b"/".as_slice()}else{&r[i..]};
    if path.len()>crate::http::URL_CAP||!path.iter().all(|b|(33..127).contains(b)&&*b!=b'#'){return None;}
    let mut s=r[..i].split(|b|*b==b':');let h=s.next()?;let p=match s.next(){Some(v)=>decimal(v,65535)? as u16,None=>default_port};
    if p==0||s.next().is_some()||h.len()>253||!h.split(|b|*b==b'.').all(|l|!l.is_empty()&&l.len()<=63&&l[0]!=b'-'&&l[l.len()-1]!=b'-'&&l.iter().all(|b|b.is_ascii_alphanumeric()||*b==b'-')){return None;}
    if let Some(ip)=numeric(h){if !valid(ip){return None;}}Some((h,p,path))
}
fn udp(r:&[u8])->Option<([u8;4],[u8;4],u16,u16,&[u8])>{
    if r.len()<42||be16(r,12)!=0x800||r[14]>>4!=4||r[23]!=17||be16(r,20)&0x3fff!=0{return None;}
    let ih=(r[14]&15)as usize*4;let t=be16(r,16)as usize;if ih<20||t<ih+8||14+t>r.len()||fold(sum(&r[14..14+ih]))!=0{return None;}
    let u=&r[14+ih..14+t];let len=be16(u,4)as usize;if len!=u.len()||len<8{return None;}
    let s:[u8;4]=r[26..30].try_into().ok()?;let d:[u8;4]=r[30..34].try_into().ok()?;
    if be16(u,6)!=0&&fold(sum(&s)+sum(&d)+17+len as u32+sum(u))!=0{return None;}
    Some((s,d,be16(u,0),be16(u,2),&u[8..]))
}
fn lease(b:&[u8],xid:u32,mac:[u8;6],kind:u8)->Option<Lease>{
    if b.len()<240||b[..3]!=[2,1,6]||be32(b,4)!=xid||b[28..34]!=mac||b[236..240]!=[99,130,83,99]{return None;}
    let mut v=Lease{ip:b[16..20].try_into().ok()?,mask:ZERO,gateway:ZERO,dns:ZERO,server:ZERO,seconds:3600};
    let mut i=240;let mut msg=0;let mut end=false;
    while i<b.len(){let k=b[i];i+=1;if k==0{continue;}if k==255{end=true;break;}let n=*b.get(i)? as usize;i+=1;let s=b.get(i..i.checked_add(n)?)?;i+=n;
        match(k,n){(53,1)=>msg=s[0],(1,4)=>v.mask=s.try_into().ok()?,(3,n) if n>=4&&n%4==0=>v.gateway=s[..4].try_into().ok()?,(6,n) if n>=4&&n%4==0=>v.dns=s[..4].try_into().ok()?,(54,4)=>v.server=s.try_into().ok()?,(51,4)=>v.seconds=be32(s,0),_=>{}}
    }
    let m=u32::from_be_bytes(v.mask);let inv=!m;let ip=u32::from_be_bytes(v.ip);
    if !end||msg!=kind||!valid(v.ip)||!valid(v.server)||m==0||inv==0||inv&(inv.wrapping_add(1))!=0||ip&inv==0||ip&inv==inv{return None;}
    if v.gateway!=ZERO&&(!valid(v.gateway)||u32::from_be_bytes(v.gateway)&m!=ip&m){return None;}Some(v)
}
fn name(b:&[u8],start:usize,out:&mut[u8;253])->Option<(usize,usize)>{
    let mut p=start;let mut next=None;let mut n=0;let mut jumps=0;
    loop{let k=*b.get(p)?;p+=1;if k==0{return Some((n,next.unwrap_or(p)));}
        if k&0xc0==0xc0{let to=(((k&63)as usize)<<8)|*b.get(p)? as usize;if to>=p-1||jumps>=16{return None;}if next.is_none(){next=Some(p+1);}p=to;jumps+=1;continue;}
        if k>63{return None;}let part=b.get(p..p.checked_add(k as usize)?)?;p+=k as usize;
        if n>0{*out.get_mut(n)?=b'.';n+=1;}for ch in part{*out.get_mut(n)?=ch.to_ascii_lowercase();n+=1;}
    }
}
fn dns_answer(b:&[u8],q:&[u8])->Option<([u8;4],u32)>{
    if b.len()<12||q.len()<12||be16(b,0)!=be16(q,0)||be16(b,2)&0xfa0f!=0x8000||be16(b,4)!=1{return None;}
    let mut target=[0;253];let (mut tl,qe)=name(q,12,&mut target)?;let mut owner=[0;253];let (ol,p)=name(b,12,&mut owner)?;
    if target[..tl]!=owner[..ol]||b.get(p..p+4)!=q.get(qe..qe+4){return None;}let count=be16(b,6)as usize;if count>32{return None;}
    let mut ttl=u32::MAX;
    for _ in 0..8{let mut at=p+4;let mut alias=None;
        for _ in 0..count{let (ol,e)=name(b,at,&mut owner)?;let h=b.get(e..e+10)?;let typ=be16(h,0);let class=be16(h,2);let len=be16(h,8)as usize;let off=e+10;let val=b.get(off..off.checked_add(len)?)?;at=off+len;
            if class!=1||target[..tl]!=owner[..ol]{continue;}
            if typ==1&&len==4{let ip:[u8;4]=val.try_into().ok()?;if valid(ip){return Some((ip,ttl.min(be32(h,4))));}}
            if typ==5{let mut a=[0;253];let (al,finish)=name(b,off,&mut a)?;if finish!=off+len{return None;}alias=Some((a,al,be32(h,4)));}
        }let(a,al,t)=alias?;target=a;tl=al;ttl=ttl.min(t);
    }None
}
fn decimal(b:&[u8],max:usize)->Option<usize>{if b.is_empty(){return None;}let mut n=0usize;for x in b{if !x.is_ascii_digit(){return None;}n=n.checked_mul(10)?.checked_add((x-b'0')as usize)?;if n>max{return None;}}Some(n)}
pub fn self_test()->bool{
    if !supported_adapter(E1000_82540)||!supported_adapter(E1000_82545)||supported_adapter(0x10d38086)||supported_adapter(0x07b015ad)||mmio_base(0xfebc0000,0)!=Some(0xfebc0000)||mmio_base(0xfebc0004,0)!=Some(0xfebc0000)||mmio_base(0xfebc0004,1).is_some()||mmio_base(0xfebc0001,0).is_some()||mmio_base(0x1000,0).is_some(){return false;}
    let mut longer=[b'x';2000];let prefix=b"https://example.com/";longer[..prefix.len()].copy_from_slice(prefix);if !parse_url(&longer).is_some_and(|(_,_,p)|p.len()==2000-prefix.len()+1){return false;}
    if parse_url(b"http://10.0.2.100:8080/a")!=Some((b"10.0.2.100".as_slice(),8080,b"/a".as_slice()))||parse_url(b"https://example.com/")!=Some((b"example.com".as_slice(),443,b"/".as_slice()))||parse_url(b"http://127.0.0.1/").is_some()||parse_url(b"http://example.com/").is_none(){return false;}
    if !crate::http::self_test(){return false;}
    let q=b"\x12\x34\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x03lab\x04test\x00\x00\x01\x00\x01";
    let mut r=[0;64];r[..q.len()].copy_from_slice(q);r[2]=0x81;r[3]=0x80;r[7]=1;let o=q.len();let ans=[0xc0,12,0,1,0,1,0,0,0,60,0,4,192,0,2,77];r[o..o+ans.len()].copy_from_slice(&ans);
    let mut cache=[EMPTY_DNS;DNS_CACHE_CAP];dns_store(&mut cache,b"lab.test",[192,0,2,77],60,10);
    let ok=dns_cached(&cache,b"LAB.TEST",11)==Some([192,0,2,77])&&dns_cached(&cache,b"lab.test",6010).is_none()&&dns_cached(&cache,b"other.test",11).is_none();
    dns_store(&mut cache,b"zero.test",[192,0,2,77],0,10);
    let ok=ok&&dns_cached(&cache,b"zero.test",11).is_none()&&dns_answer(&r[..o+ans.len()],q)==Some(([192,0,2,77],60))&&dns_answer(&r[..o+5],q).is_none();
    let mut conns:[Conn;MAX_CONN]=core::array::from_fn(|_|EMPTY_CONN);
    conns[1]=Conn{state:ConnState::Established,local_port:49153,remote_ip:[192,0,2,1],remote_port:80,..EMPTY_CONN};
    conns[3]=Conn{state:ConnState::SynSent,local_port:49154,remote_ip:[192,0,2,1],remote_port:443,..EMPTY_CONN};
    let ok=ok&&conn_index(&conns,49153,[192,0,2,1],80)==Some(1)&&conn_index(&conns,49154,[192,0,2,1],443)==Some(3)
        &&conn_index(&conns,49153,[192,0,2,1],443).is_none()&&conn_index(&conns,49153,[192,0,2,2],80).is_none()
        &&conn_index(&conns,49155,[192,0,2,1],80).is_none();
    // M2b stage 3b scheduler admission: priority order is the caller's
    // iteration order; admission enforces the global and per-host caps.
    let hosts:[&[u8];3]=[b"a.test",b"a.test",b"b.test"];
    let ok=ok&&par_admit(0,&hosts[..0],b"a.test")&&par_admit(3,&hosts,b"b.test")
        &&!par_admit(3,&hosts,b"a.test")&&!par_admit(4,&hosts[..0],b"c.test")
        &&par_admit(2,&hosts[..2],b"A.TEST")==false;
    // Per-connection TLS context pool: four independent contexts, fifth
    // refused, freed context reusable. Runs before any network use.
    let mut ids=[-1i32;4];let mut pool_ok=true;
    for i in 0..4{ids[i]=unsafe{hi5_tls_alloc()};if ids[i]<0{pool_ok=false;}}
    if unsafe{hi5_tls_alloc()}>=0{pool_ok=false;}
    for i in 0..4{if ids[..i].contains(&ids[i]){pool_ok=false;}}
    unsafe{hi5_tls_free(ids[1]);}
    let again=unsafe{hi5_tls_alloc()};if again!=ids[1]{pool_ok=false;}
    for i in 0..4{unsafe{hi5_tls_free(ids[i]);}}
    let ok=ok&&pool_ok;
    if ok{serial::line("H5K: DNS_TTL_CACHE_OK");serial::line("H5K: NET_CONN_DEMUX_OK");serial::line("H5K: PARALLEL_SCHED_OK");serial::line("H5K: TLS_CTX_POOL_OK");}ok
}

// Native TLS transport: BearSSL owns record and X.509 processing. No proxy,
// no verification bypass. M2b stage 3b: a pool of per-connection contexts;
// each TlsSocket owns one context id and frees it on drop (park_conn
// transfers ownership to the CachedConn by setting tls=-1).
#[link(name="hi5tls",kind="static")]
extern "C" {
    fn hi5_tls_alloc()->i32;
    fn hi5_tls_free(id:i32);
    fn hi5_tls_request(id:i32,ctx:*mut core::ffi::c_void,host:*const u8,epoch:u64,seed:*const u8,request:*const u8,len:usize)->i32;
    fn hi5_tls_read(id:i32,ctx:*mut core::ffi::c_void,out:*mut u8,len:usize)->i32;
    fn hi5_tls_write(id:i32,ctx:*mut core::ffi::c_void,request:*const u8,len:usize)->i32;
    fn hi5_tls_close(id:i32,ctx:*mut core::ffi::c_void);
    fn hi5_tls_start(id:i32,host:*const u8,epoch:u64,seed:*const u8)->i32;
    fn hi5_tls_state(id:i32)->i32;
    fn hi5_tls_error(id:i32)->i32;
    fn hi5_tls_sendrec_buf(id:i32,len:*mut usize)->*mut u8;
    fn hi5_tls_sendrec_ack(id:i32,len:usize);
    fn hi5_tls_recvrec_buf(id:i32,len:*mut usize)->*mut u8;
    fn hi5_tls_recvrec_ack(id:i32,len:usize);
    fn hi5_tls_sendapp_buf(id:i32,len:*mut usize)->*mut u8;
    fn hi5_tls_sendapp_ack(id:i32,len:usize);
    fn hi5_tls_recvapp_buf(id:i32,len:*mut usize)->*mut u8;
    fn hi5_tls_recvapp_ack(id:i32,len:usize);
    fn hi5_tls_flush(id:i32);
    fn hi5_tls_engine_close(id:i32);
}
struct TlsSocket<'a>{tcp:Tcp<'a>,tls:i32,stash:[u8;B],pos:usize,len:usize,deadline:u64}
impl Drop for TlsSocket<'_>{
    fn drop(&mut self){if self.tls>=0{unsafe{hi5_tls_free(self.tls);}self.tls=-1;}}
}
#[no_mangle]
unsafe extern "C" fn hi5_tls_recv(ctx:*mut core::ffi::c_void,dst:*mut u8,len:usize)->i32{
    let s=&mut *ctx.cast::<TlsSocket>();if len==0{return 0;}
    if s.pos==s.len{match s.tcp.read(&mut s.stash,s.deadline){Ok((n,_))if n>0=>{s.pos=0;s.len=n;},_=>return -1}}
    let n=(s.len-s.pos).min(len);ptr::copy_nonoverlapping(s.stash.as_ptr().add(s.pos),dst,n);s.pos+=n;n as i32
}
#[no_mangle]
unsafe extern "C" fn hi5_tls_send(ctx:*mut core::ffi::c_void,src:*const u8,len:usize)->i32{
    let s=&mut *ctx.cast::<TlsSocket>();let n=len.min(1000);if n==0{return 0;}if s.tcp.write_request(core::slice::from_raw_parts(src,n)).is_ok(){n as i32}else{-1}
}
enum WebStream<'a>{Plain(Tcp<'a>),Secure(TlsSocket<'a>)}
impl WebStream<'_>{
    fn write_all(&mut self,data:&[u8],deadline:u64)->Result<(),&'static str>{match self{
        Self::Plain(t)=>{for part in data.chunks(1000){t.write_request(part)?;}Ok(())},
        Self::Secure(s)=>{s.deadline=deadline;let code=unsafe{hi5_tls_write(s.tls,(s as *mut TlsSocket).cast(),data.as_ptr(),data.len())};if code!=0{serial::metric("H5K: TLS_WRITE_ERROR=",code as u64);Err("TLS write failed")}else{Ok(())}},
    }}
    fn read(&mut self,out:&mut[u8;B],deadline:u64)->Result<(usize,bool),&'static str>{match self{Self::Plain(t)=>t.read(out,deadline),Self::Secure(s)=>{s.deadline=deadline;let n=unsafe{hi5_tls_read(s.tls,(s as *mut TlsSocket).cast(),out.as_mut_ptr(),out.len())};if n<0{serial::metric("H5K: TLS_READ_ERROR=",(-n)as u64);Err("TLS response incomplete or invalid")}else{Ok((n as usize,n==0))}}}}
    fn finish(&mut self){match self{Self::Plain(t)=>t.finish(),Self::Secure(s)=>{s.deadline=p::ticks()+100;unsafe{hi5_tls_close(s.tls,(s as *mut TlsSocket).cast());hi5_tls_free(s.tls);}s.tls=-1;s.tcp.finish();}}}
}

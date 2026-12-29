//! Hi5Net: experimental polled E1000 with a TCP connection table and RX
//! demultiplexing (M2b stage 1: still one active fetch, behaviour-preserving).
//! DHCP, DNS A lookup and IPv4 routing. Bounded HTTP preview.
use crate::{platform as p,serial};
use core::{ptr,sync::atomic::{fence,Ordering}};
const N:usize=16;
const B:usize=2048;
const ZERO:[u8;4]=[0;4];
pub const MAX_BODY:usize=4*1024*1024;
pub const MAX_RESPONSE:usize=MAX_BODY+128*1024;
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
// One idle keep-alive connection (M2a). The TLS session itself lives in the
// static BearSSL client, so a parked secure connection is only valid until
// the next fresh TLS handshake; get_once and rmm_request invalidate it then.
struct CachedConn{host:[u8;253],host_len:usize,port:u16,secure:bool,mac:[u8;6],ip:[u8;4],local_port:u16,seq:u32,remote:u32,stash:[u8;B],stash_pos:usize,stash_len:usize,left:[u8;B],left_len:usize,expires:u64}
// M2b stage 1 connection table. Conn is plain state with no borrow of Nic;
// Nic::poll() is the only reader of the RX ring and demultiplexes segments
// by (local_port, remote_ip, remote_port) into per-connection buffers.
// Tcp is an index handle into this table. Still one active fetch: the
// scheduler that drives several table entries at once is M2b stage 2, and
// the parked keep-alive connection stays in CachedConn until stage 6.
const MAX_CONN:usize=4;
const RX_CAP:usize=8192;
#[derive(Clone,Copy,PartialEq)]enum ConnState{Closed,SynSent,Established,FinWait}
struct Conn{state:ConnState,local_port:u16,remote_ip:[u8;4],remote_port:u16,mac:[u8;6],seq:u32,remote:u32,peer_fin:bool,fin_acked:bool,rst:bool,synack:bool,ack_failed:bool,rx:[u8;RX_CAP],rx_pos:usize,rx_len:usize}
const EMPTY_CONN:Conn=Conn{state:ConnState::Closed,local_port:0,remote_ip:ZERO,remote_port:0,mac:[0;6],seq:0,remote:0,peer_fin:false,fin_acked:false,rst:false,synack:false,ack_failed:false,rx:[0;RX_CAP],rx_pos:0,rx_len:0};
fn conn_index(conns:&[Conn;MAX_CONN],local_port:u16,ip:[u8;4],port:u16)->Option<usize>{conns.iter().position(|c|c.state!=ConnState::Closed&&c.local_port==local_port&&c.remote_ip==ip&&c.remote_port==port)}
struct CacheEntry{url:alloc::vec::Vec<u8>,body:alloc::vec::Vec<u8>,expires:u64,etag:alloc::vec::Vec<u8>,meta:crate::http::Metadata}
pub struct Nic{pub jar:crate::cookies::Jar,pub adblock:bool,pub blocked:u64,cache:alloc::vec::Vec<CacheEntry>,pub cache_hits:u64,last_headers:alloc::vec::Vec<(alloc::vec::Vec<u8>,alloc::vec::Vec<u8>)>,last_redirect_preserve:bool,dns_cache:[DnsEntry;DNS_CACHE_CAP],cached:Option<CachedConn>,conns:[Conn;MAX_CONN],base:usize,mac:[u8;6],rx:usize,tx:usize,next_seq:u32,next_port:u16,ip:[u8;4],mask:[u8;4],gateway:[u8;4],dns:[u8;4],until:u64,fetch_seq:u64,t_dns:u64,t_dns_hit:bool,t_arp:u64,t_tcp:u64}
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
            serial::line("H5K: E1000_READY");serial::line(if rd(base+8)&2!=0{"H5K: E1000_LINK_UP"}else{"H5K: E1000_LINK_DOWN"});return Some(Self{jar:crate::cookies::Jar::new(),adblock:true,blocked:0,cache:alloc::vec::Vec::new(),cache_hits:0,last_headers:alloc::vec::Vec::new(),last_redirect_preserve:false,dns_cache:[EMPTY_DNS;DNS_CACHE_CAP],cached:None,conns:core::array::from_fn(|_|EMPTY_CONN),base,mac,rx:0,tx:0,next_seq:0x48350000,next_port:49152,ip:ZERO,mask:ZERO,gateway:ZERO,dns:ZERO,until:0,fetch_seq:0,t_dns:0,t_dns_hit:false,t_arp:0,t_tcp:0});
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
    fn arp(&mut self,ip:[u8;4])->Option<[u8;6]>{
        let mut b=[0u8;42];b[..6].fill(255);b[6..12].copy_from_slice(&self.mac);put16(&mut b,12,0x806);
        put16(&mut b,14,1);put16(&mut b,16,0x800);b[18]=6;b[19]=4;put16(&mut b,20,1);b[22..28].copy_from_slice(&self.mac);b[28..32].copy_from_slice(&self.ip);b[38..42].copy_from_slice(&ip);
        let mut r=[0;B];
        for _ in 0..3{if !self.send(&b){return None;}let end=p::ticks()+100;
            while before(end){let n=self.recv(&mut r);if n>=42&&be16(&r,12)==0x806&&be16(&r,14)==1&&be16(&r,16)==0x800&&r[18]==6&&r[19]==4&&be16(&r,20)==2&&r[28..32]==ip&&r[38..42]==self.ip&&r[32..38]==self.mac&&r[6..12]==r[22..28]{let mut m=[0;6];m.copy_from_slice(&r[22..28]);if m[0]&1==0&&m!=[0;6]{return Some(m);}}if n==0{p::wait_tick();}}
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
                if f&4!=0{
                    if c.state==ConnState::FinWait||(f&16!=0&&a==c.seq){c.rst=true;}
                    return;
                }
                if c.state==ConnState::FinWait&&f&16!=0&&a==c.seq{c.fin_acked=true;}
                if c.state==ConnState::Established&&(f&16==0||a!=c.seq){return;}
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
        self.conns[i]=Conn{state,local_port,remote_ip:ip,remote_port:port,mac,seq,remote,..EMPTY_CONN};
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
        let mut r=[0;B];let end=p::ticks()+250;while before(end){let n=self.recv(&mut r);if n==0{p::wait_tick();continue;}
            if r[..6]!=self.mac&&r[..6]!=[255;6]{continue;}
            if let Some((_,_,67,68,b))=udp(&r[..n]){if let Some(v)=lease(b,xid,self.mac,kind){if offer.map_or(true,|a|a.ip==v.ip&&a.server==v.server){return Some(v);}}}
        }None
    }
    pub fn configure(&mut self)->Result<(),&'static str>{
        if self.ip!=ZERO&&before(self.until){return Ok(());}
        self.ip=ZERO;self.mask=ZERO;self.gateway=ZERO;self.dns=ZERO;self.dns_cache=[EMPTY_DNS;DNS_CACHE_CAP];self.cached=None;for c in &mut self.conns{*c=EMPTY_CONN;}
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
            while before(until){let n=self.recv(&mut r);if n==0{p::wait_tick();continue;}self.answer_arp(&r[..n]);if r[..6]!=self.mac{continue;}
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
        self.conns[idx].seq=seq.wrapping_add(1);let remote=self.conns[idx].remote;
        if !self.packet(mac,ip,port,local_port,seq.wrapping_add(1),remote,0x10,&[]){self.conns[idx]=EMPTY_CONN;return Err("ACK failed");}
        self.t_tcp=p::ticks().saturating_sub(tcp_start);serial::line("H5K: NET_TCP_OK");
        // Per-phase fetch timings (10 ms ticks). Emitted here because the
        // returned Tcp borrows the Nic; corpus groups markers by FETCH_SEQ.
        serial::metric("H5K: FETCH_DNS_TICKS=",self.t_dns);serial::metric("H5K: FETCH_DNS_CACHE_HIT=",self.t_dns_hit as u64);serial::metric("H5K: FETCH_ARP_TICKS=",self.t_arp);serial::metric("H5K: FETCH_TCP_TICKS=",self.t_tcp);
        Ok(Tcp{nic:self,conn:idx,closed:false})
    }

    // Private RMM transport, separate from browser state. Exact HTTPS origin,
    // verified CA and hostname, bounded response, no redirects or auth forwarding.
    pub fn rmm_request(&mut self,host:&[u8],req:&[u8],response:&mut[u8])->Result<(u16,usize),&'static str>{
        if self.cached.as_ref().is_some_and(|c|c.secure){self.cached=None;}
        if host!=crate::rmm_protocol::host().as_bytes()||req.is_empty()||req.len()>2048||response.len()>16384{return Err("RMM request policy");}
        let epoch=crate::security::now().ok_or("RMM requires UTC clock")?;
        let mut name=[0u8;254];name[..host.len()].copy_from_slice(host);
        let tcp=self.connect_policy(host,443,!crate::rmm_protocol::fixture())?;
        let mut seed=[0;48];if !crate::security::random(&mut seed){crate::account::wipe(&mut seed);return Err("RMM requires hardware entropy");}
        let mut tls=TlsSocket{tcp,stash:[0;B],pos:0,len:0,deadline:p::ticks()+1200};
        let code=unsafe{hi5_tls_request((&mut tls as *mut TlsSocket).cast(),name.as_ptr(),epoch,seed.as_ptr(),req.as_ptr(),req.len())};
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
        else{if before(c.expires){self.cached=Some(c);}None}
    }

    // Cycle 4 general request core: method/body/headers/credentials.
    // kind: 0 document, 1 subresource, 2 script, 3 api.
    // creds: send/store cookies (document + same-origin api/subresource).
    fn request(&mut self,url:&[u8],response:&mut[u8;MAX_RESPONSE],method:&[u8],body:&[u8],headers:&[(&[u8],&[u8])],kind:u8,creds:bool,script:Option<Option<&[u8]>>)->Result<Result<(usize,u16,crate::http::Metadata),([u8;crate::http::URL_CAP],usize)>,&'static str>{
        let idempotent=method==b"GET"||method==b"HEAD";
        match self.request_inner(url,response,method,body,headers,kind,creds,script,true){
            Err("Hi5 stale pooled connection")if idempotent=>{serial::line("H5K: HTTP_CONN_STALE_RETRY");self.request_inner(url,response,method,body,headers,kind,creds,script,false)},
            r=>r,
        }
    }
    pub fn post_document(&mut self,url:&[u8],body:&[u8],content_type:&[u8],response:&mut[u8;MAX_RESPONSE])->Result<(usize,[u8;crate::http::URL_CAP],usize,u16,crate::http::Metadata),&'static str>{
        if url.len()>crate::http::URL_CAP||body.len()>65536{return Err("POST too large");}
        let mut current=[0;crate::http::URL_CAP];current[..url.len()].copy_from_slice(url);let mut n=url.len();
        let mut method:&[u8]=b"POST";let mut payload:alloc::vec::Vec<u8>=body.to_vec();
        for _ in 0..5{
            let hdrs:[(&[u8],&[u8]);1]=[(b"Content-Type",content_type)];
            match self.request(&current[..n],response,method,&payload,&hdrs,0,true,None)?{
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
    pub fn web_api(&mut self,base:&[u8],url:&[u8],method:&[u8],body:&[u8],headers:&[(&[u8],&[u8])],creds:bool,response:&mut[u8;MAX_RESPONSE])->Result<(usize,u16,alloc::vec::Vec<(alloc::vec::Vec<u8>,alloc::vec::Vec<u8>)>),&'static str>{
        if url.len()>crate::http::URL_CAP||!crate::hi5webcore::same_origin(base,url){return Err("API origin policy");}
        if body.len()>65536{return Err("API body too large");}
        let mut current=[0u8;crate::http::URL_CAP];let mut len=url.len();current[..len].copy_from_slice(url);
        let mut m:alloc::vec::Vec<u8>=method.to_vec();let mut payload:alloc::vec::Vec<u8>=body.to_vec();
        for _ in 0..3{
            match self.request(&current[..len],response,&m,&payload,headers,3,creds,None)?{
                Ok((n,status,_))=>return Ok((n,status,core::mem::take(&mut self.last_headers))),
                Err((next,n))=>{
                    if !crate::hi5webcore::same_origin(base,&next[..n])||next[..n]==current[..len]{return Err("API redirect blocked");}
                    current=next;len=n;
                    if !self.last_redirect_preserve{m=b"GET".to_vec();payload.clear();}
                }
            }
        }Err("API redirect limit")
    }
    pub fn get_range(&mut self,url:&[u8],start:u64,end:u64,response:&mut[u8;MAX_RESPONSE])->Result<(usize,u16),&'static str>{
        let range=alloc::format!("bytes={}-{}",start,end);
        let hdrs:[(&[u8],&[u8]);1]=[(b"Range",range.as_bytes())];
        match self.request(url,response,b"GET",&[],&hdrs,1,false,None)?{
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
            match self.request(&current[..n],response,b"GET",&[],headers,1,true,None)?{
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
        if url.len()>crate::http::URL_CAP{return Err("URL too long");}let mut current=[0;crate::http::URL_CAP];current[..url.len()].copy_from_slice(url);let mut n=url.len();
        for _ in 0..5{match self.request(&current[..n],response,b"GET",&[],&[],0,true,None)?{Ok((size,status,meta))=>return Ok((size,current,n,status,meta)),Err((next,len))=>{if current[..n].starts_with(b"https://")&&!next[..len].starts_with(b"https://"){return Err("HTTPS downgrade blocked");}if next[..len]==current[..n]{return Err("HTTP redirect loop");}current=next;n=len;serial::line("H5K: HTTP_REDIRECT_FOLLOWED");}}}Err("HTTP redirect limit")
    }
    // Declared script resources only: cross-origin requires HTTPS, public IPv4,
    // verified TLS, explicit CORS response, JS MIME and same-resource-origin redirects.
    // No credentials or arbitrary requests from JS.
    pub fn get_script(&mut self,base:&[u8],url:&[u8],response:&mut[u8;MAX_RESPONSE])->Result<usize,&'static str>{
        if url.len()>crate::http::URL_CAP||!crate::hi5webcore::script_allowed(base,url){return Err("Script origin policy");}
        let mut current=[0u8;crate::http::URL_CAP];let mut len=url.len();current[..len].copy_from_slice(url);
        let cross=!crate::hi5webcore::same_origin(base,url);
        let origin=if cross{Some(crate::hi5webcore::origin(base).ok_or("Document origin")?)}else{None};
        for _ in 0..3{match self.request(&current[..len],response,b"GET",&[],&[],2,origin.is_none(),Some(origin))?{
            Ok((n,200,_))=>return Ok(n),Ok(_)=>return Err("Script HTTP status"),
            Err((next,n))=>{if !crate::hi5webcore::same_origin(url,&next[..n])||next[..n]==current[..len]{return Err("Script redirect blocked");}current=next;len=n;}
        }}Err("Script redirect limit")
    }
    // Same-origin credential-free browser API GET. Check every redirect before sending.
    pub fn get_web_api(&mut self,base:&[u8],url:&[u8],response:&mut[u8;MAX_RESPONSE])->Result<(usize,u16),&'static str>{
        if url.len()>crate::http::URL_CAP||!crate::hi5webcore::same_origin(base,url){return Err("API origin policy");}
        let mut current=[0u8;crate::http::URL_CAP];let mut len=url.len();current[..len].copy_from_slice(url);
        for _ in 0..3{match self.request(&current[..len],response,b"GET",&[],&[],3,true,None)?{
            Ok((n,status,_))=>return Ok((n,status)),
            Err((next,n))=>{if !crate::hi5webcore::same_origin(base,&next[..n])||next[..n]==current[..len]{return Err("API redirect blocked");}current=next;len=n;}
        }}Err("API redirect limit")
    }
    pub fn get(&mut self,url:&[u8],response:&mut[u8;MAX_RESPONSE])->Result<usize,&'static str>{self.get_follow(url,response).and_then(|v|if v.3==200{Ok(v.0)}else{Err("HTTP response not successful")})}
    fn request_inner(&mut self,url:&[u8],response:&mut[u8;MAX_RESPONSE],method:&[u8],body:&[u8],headers:&[(&[u8],&[u8])],kind:u8,creds:bool,script:Option<Option<&[u8]>>,allow_reuse:bool)->Result<Result<(usize,u16,crate::http::Metadata),([u8;crate::http::URL_CAP],usize)>,&'static str>{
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
        req.extend_from_slice(if kind==3{b"*/*".as_slice()}else{b"text/html,application/xhtml+xml,application/octet-stream,*/*".as_slice()});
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
            if let Some(cookie)=self.jar.header(host,path,secure,crate::security::now().unwrap_or(0)){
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
                let mut s=if c.secure{WebStream::Secure(TlsSocket{tcp,stash:c.stash,pos:c.stash_pos,len:c.stash_len,deadline:p::ticks()+budget})}else{WebStream::Plain(tcp)};
                if s.write_all(&req[..k],p::ticks()+budget).is_err(){return Err("Hi5 stale pooled connection");}
                serial::line("H5K: HTTP_CONN_REUSED");
                serial::metric("H5K: FETCH_REUSED=",1);serial::metric("H5K: FETCH_DNS_TICKS=",0);serial::metric("H5K: FETCH_DNS_CACHE_HIT=",0);serial::metric("H5K: FETCH_ARP_TICKS=",0);serial::metric("H5K: FETCH_TCP_TICKS=",0);serial::metric("H5K: FETCH_TLS_TICKS=",0);s
            },
            None=>{
                if secure{
                    if numeric(host).is_some(){return Err("HTTPS requires a DNS hostname");}
                    // A fresh handshake reuses the static BearSSL client and
                    // would corrupt a parked secure connection.
                    if self.cached.as_ref().is_some_and(|c|c.secure){self.cached=None;}
                    let mut seed=[0;48];if !crate::security::random(&mut seed){return Err("HTTPS requires hardware entropy");}
                    let epoch=crate::security::now().ok_or("HTTPS requires a valid UTC clock")?;
                    let mut name=[0u8;254];name[..host.len()].copy_from_slice(host);
                    let tcp=self.connect_policy(host,port,cors.is_some())?;
                    let mut tls=TlsSocket{tcp,stash:[0;B],pos:0,len:0,deadline:p::ticks()+budget};
                    let tls_start=p::ticks();
                    let code=unsafe{hi5_tls_request((&mut tls as *mut TlsSocket).cast(),name.as_ptr(),epoch,seed.as_ptr(),req.as_ptr(),k)};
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
            let mut first=true;
            (||->Result<Outcome,&'static str>{loop{
                if crate::desktop::browser_poll(){return Err("Navigation cancelled");}
                let fin=if first&&*used>0{false}else{
                    let (n,fin)=stream.read(&mut buf,overall)?;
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
        if kind==1||kind==2||kind==3{
            for line in head.split(|v|*v==b'\n').skip(1){
                let line=line.strip_suffix(b"\r").unwrap_or(line);
                if let Some(i)=line.iter().position(|v|*v==b':'){
                    let name=&line[..i];
                    if name.eq_ignore_ascii_case(b"set-cookie"){continue;}
                    let mut v=&line[i+1..];while v.first()==Some(&b' '){v=&v[1..];}
                    if self.last_headers.len()<64{self.last_headers.push((name.to_ascii_lowercase(),v.to_vec()));}
                }
            }
        }
        result
    }
}
// Park a reusable connection in the Nic instead of closing it. Tcp::drop
// would reset it, so closed is set without sending FIN/RST.
fn park_conn(stream:&mut WebStream,host:&[u8],port:u16,secure:bool,left:&[u8]){
    if host.len()>253||left.len()>B{stream.finish();return;}
    let mut c=CachedConn{host:[0;253],host_len:host.len(),port,secure,mac:[0;6],ip:ZERO,local_port:0,seq:0,remote:0,stash:[0;B],stash_pos:0,stash_len:0,left:[0;B],left_len:left.len(),expires:p::ticks()+3000};
    c.host[..host.len()].copy_from_slice(host);c.left[..left.len()].copy_from_slice(left);
    match stream{
        WebStream::Plain(t)=>{let e=&t.nic.conns[t.conn];c.mac=e.mac;c.ip=e.remote_ip;c.remote=e.remote;c.local_port=e.local_port;c.seq=e.seq;t.closed=true;t.nic.cached=Some(c);},
        WebStream::Secure(s)=>{let e=&s.tcp.nic.conns[s.tcp.conn];c.mac=e.mac;c.ip=e.remote_ip;c.remote=e.remote;c.local_port=e.local_port;c.seq=e.seq;c.stash=s.stash;c.stash_pos=s.pos;c.stash_len=s.len;s.tcp.closed=true;s.tcp.nic.cached=Some(c);},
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
    if ok{serial::line("H5K: DNS_TTL_CACHE_OK");serial::line("H5K: NET_CONN_DEMUX_OK");}ok
}

// Native TLS transport: BearSSL owns record and X.509 processing. No proxy, no verification bypass.
// One synchronous TLS session at a time, matching the existing single-socket browser.
#[link(name="hi5tls",kind="static")]
extern "C" {
    fn hi5_tls_request(ctx:*mut core::ffi::c_void,host:*const u8,epoch:u64,seed:*const u8,request:*const u8,len:usize)->i32;
    fn hi5_tls_read(ctx:*mut core::ffi::c_void,out:*mut u8,len:usize)->i32;
    fn hi5_tls_write(ctx:*mut core::ffi::c_void,request:*const u8,len:usize)->i32;
    fn hi5_tls_close(ctx:*mut core::ffi::c_void);
}
struct TlsSocket<'a>{tcp:Tcp<'a>,stash:[u8;B],pos:usize,len:usize,deadline:u64}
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
        Self::Secure(s)=>{s.deadline=deadline;let code=unsafe{hi5_tls_write((s as *mut TlsSocket).cast(),data.as_ptr(),data.len())};if code!=0{serial::metric("H5K: TLS_WRITE_ERROR=",code as u64);Err("TLS write failed")}else{Ok(())}},
    }}
    fn read(&mut self,out:&mut[u8;B],deadline:u64)->Result<(usize,bool),&'static str>{match self{Self::Plain(t)=>t.read(out,deadline),Self::Secure(s)=>{s.deadline=deadline;let n=unsafe{hi5_tls_read((s as *mut TlsSocket).cast(),out.as_mut_ptr(),out.len())};if n<0{serial::metric("H5K: TLS_READ_ERROR=",(-n)as u64);Err("TLS response incomplete or invalid")}else{Ok((n as usize,n==0))}}}}
    fn finish(&mut self){match self{Self::Plain(t)=>t.finish(),Self::Secure(s)=>{s.deadline=p::ticks()+100;unsafe{hi5_tls_close((s as *mut TlsSocket).cast());}s.tcp.finish();}}}
}

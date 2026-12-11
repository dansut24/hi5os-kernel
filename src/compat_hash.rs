//! Incremental digest support for the private CNG compatibility provider.
//! MD5 and SHA-1 are legacy interoperability digests, not security policy.
#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Algorithm{Md5,Sha1,Sha256}
impl Algorithm{
    pub fn parse(s:&[u8])->Option<Self>{match s{b"MD5"=>Some(Self::Md5),b"SHA1"=>Some(Self::Sha1),b"SHA256"=>Some(Self::Sha256),_=>None}}
    pub fn len(self)->usize{match self{Self::Md5=>16,Self::Sha1=>20,Self::Sha256=>32}}
}
pub enum Digest{Legacy(Legacy),Sha256(crate::update_sha::Sha256)}
pub struct Legacy{alg:Algorithm,h:[u32;5],block:[u8;64],used:usize,bytes:u64}
impl Digest{
    pub fn new(a:Algorithm)->Self{if a==Algorithm::Sha256{Self::Sha256(crate::update_sha::Sha256::new())}else{Self::Legacy(Legacy{alg:a,h:[0x67452301,0xefcdab89,0x98badcfe,0x10325476,0xc3d2e1f0],block:[0;64],used:0,bytes:0})}}
    pub fn update(&mut self,b:&[u8]){match self{Self::Legacy(x)=>x.update(b),Self::Sha256(x)=>x.update(b)}}
    pub fn finish(self)->[u8;32]{match self{Self::Legacy(x)=>x.finish(),Self::Sha256(x)=>x.finish()}}
}
impl Legacy{
    fn compress(&mut self,b:&[u8;64]){
        if self.alg==Algorithm::Md5{
            const K:[u32;64]=[0xd76aa478,0xe8c7b756,0x242070db,0xc1bdceee,0xf57c0faf,0x4787c62a,0xa8304613,0xfd469501,0x698098d8,0x8b44f7af,0xffff5bb1,0x895cd7be,0x6b901122,0xfd987193,0xa679438e,0x49b40821,0xf61e2562,0xc040b340,0x265e5a51,0xe9b6c7aa,0xd62f105d,0x02441453,0xd8a1e681,0xe7d3fbc8,0x21e1cde6,0xc33707d6,0xf4d50d87,0x455a14ed,0xa9e3e905,0xfcefa3f8,0x676f02d9,0x8d2a4c8a,0xfffa3942,0x8771f681,0x6d9d6122,0xfde5380c,0xa4beea44,0x4bdecfa9,0xf6bb4b60,0xbebfbc70,0x289b7ec6,0xeaa127fa,0xd4ef3085,0x04881d05,0xd9d4d039,0xe6db99e5,0x1fa27cf8,0xc4ac5665,0xf4292244,0x432aff97,0xab9423a7,0xfc93a039,0x655b59c3,0x8f0ccc92,0xffeff47d,0x85845dd1,0x6fa87e4f,0xfe2ce6e0,0xa3014314,0x4e0811a1,0xf7537e82,0xbd3af235,0x2ad7d2bb,0xeb86d391];
            let mut w=[0u32;16];for i in 0..16{w[i]=u32::from_le_bytes(b[i*4..i*4+4].try_into().unwrap());}
            let [mut a,mut b,mut c,mut d,_]=self.h;
            for i in 0..64{let (f,j,shift)=match i{0..=15=>((b&c)|(!b&d),i,[7,12,17,22][i%4]),16..=31=>((d&b)|(!d&c),(5*i+1)%16,[5,9,14,20][i%4]),32..=47=>(b^c^d,(3*i+5)%16,[4,11,16,23][i%4]),_=>(c^(b|!d),(7*i)%16,[6,10,15,21][i%4])};let x=b.wrapping_add(a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(w[j]).rotate_left(shift));a=d;d=c;c=b;b=x;}
            for(i,v)in [a,b,c,d].into_iter().enumerate(){self.h[i]=self.h[i].wrapping_add(v);}
        }else{
            let mut w=[0u32;80];for i in 0..16{w[i]=u32::from_be_bytes(b[i*4..i*4+4].try_into().unwrap());}for i in 16..80{w[i]=(w[i-3]^w[i-8]^w[i-14]^w[i-16]).rotate_left(1);}
            let [mut a,mut b,mut c,mut d,mut e]=self.h;
            for i in 0..80{let(f,k)=match i{0..=19=>((b&c)|(!b&d),0x5a827999),20..=39=>(b^c^d,0x6ed9eba1),40..=59=>((b&c)|(b&d)|(c&d),0x8f1bbcdc),_=>(b^c^d,0xca62c1d6)};let t=a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(w[i]);e=d;d=c;c=b.rotate_left(30);b=a;a=t;}
            for(i,v)in [a,b,c,d,e].into_iter().enumerate(){self.h[i]=self.h[i].wrapping_add(v);}
        }
    }
    fn update(&mut self,mut b:&[u8]){
        self.bytes=self.bytes.wrapping_add(b.len()as u64);
        if self.used!=0{let n=(64-self.used).min(b.len());self.block[self.used..self.used+n].copy_from_slice(&b[..n]);self.used+=n;b=&b[n..];if self.used<64{return;}let block=self.block;self.compress(&block);self.used=0;}
        while b.len()>=64{self.compress(b[..64].try_into().unwrap());b=&b[64..];}
        self.block[..b.len()].copy_from_slice(b);self.used=b.len();
    }
    fn finish(mut self)->[u8;32]{
        let n=self.bytes.wrapping_mul(8);let bits=if self.alg==Algorithm::Md5{n.to_le_bytes()}else{n.to_be_bytes()};
        self.block[self.used]=0x80;self.block[self.used+1..].fill(0);if self.used>=56{let b=self.block;self.compress(&b);self.block.fill(0);}
        self.block[56..].copy_from_slice(&bits);let b=self.block;self.compress(&b);let mut out=[0;32];
        for i in 0..self.alg.len()/4{let v=if self.alg==Algorithm::Md5{self.h[i].to_le_bytes()}else{self.h[i].to_be_bytes()};out[i*4..i*4+4].copy_from_slice(&v);}out
    }
}

// HMAC per RFC 2104: the inner and outer pads are independent of the
// message, so a reusable object can restart using the original key.
pub struct HashState{alg:Algorithm,inner:Digest,pads:Option<([u8;64],[u8;64])>}
impl HashState{
    pub fn new(alg:Algorithm,key:Option<&[u8]>)->Self{
        let pads=key.map(|k|{
            let mut normalized=[0u8;64];
            if k.len()>64{let mut d=Digest::new(alg);d.update(k);let v=d.finish();normalized[..alg.len()].copy_from_slice(&v[..alg.len()]);}else{normalized[..k.len()].copy_from_slice(k);}
            let mut i=[0x36;64];let mut o=[0x5c;64];for n in 0..64{i[n]^=normalized[n];o[n]^=normalized[n];}(i,o)
        });
        let mut inner=Digest::new(alg);if let Some((i,_))=&pads{inner.update(i);}Self{alg,inner,pads}
    }
    pub fn update(&mut self,b:&[u8]){self.inner.update(b);}
    pub fn finish(&mut self)->[u8;32]{
        let mut fresh=Digest::new(self.alg);if let Some((i,_))=&self.pads{fresh.update(i);}
        let v=core::mem::replace(&mut self.inner,fresh).finish();
        if let Some((_,o))=&self.pads{let mut d=Digest::new(self.alg);d.update(o);d.update(&v[..self.alg.len()]);d.finish()}else{v}
    }
}

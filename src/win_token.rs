//! Initial kernel-owned access-token policy; no claim of full Windows SID/ACL semantics.
//! Tokens are never accepted as user-supplied structs. Deny by default.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Token{principal:u32,session:u32,rights:u32}
pub const QUERY:u32=1;pub const WAIT:u32=2;pub const TERMINATE:u32=4;pub const GUI:u32=8;pub const IPC:u32=16;
const ALL:u32=QUERY|WAIT|TERMINATE|GUI|IPC;
impl Token{
    pub(crate) fn standard(principal:u32,session:u32)->Option<Self>{if principal==0||session==0{return None;}Some(Self{principal,session,rights:ALL})}
    pub fn restricted(self,rights:u32)->Option<Self>{if rights&!self.rights!=0{return None;}Some(Self{rights,..self})}
    pub fn permits(self,target:Self,requested:u32)->bool{requested!=0&&requested&!ALL==0&&requested&!self.rights==0&&self.principal==target.principal&&self.session==target.session}
}
pub fn self_test()->bool{
    let a=Token::standard(1,1).unwrap();let b=Token::standard(2,1).unwrap();let c=Token::standard(1,2).unwrap();let r=a.restricted(QUERY|WAIT).unwrap();
    a.permits(a,GUI|IPC)&&r.permits(a,QUERY)&&!r.permits(a,TERMINATE)&&!r.permits(b,QUERY)&&!r.permits(c,WAIT)&&r.restricted(ALL).is_none()&&!a.permits(a,0)&&!a.permits(a,1<<31)&&Token::standard(0,1).is_none()
}

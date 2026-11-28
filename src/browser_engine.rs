//! Rendering backend policy. No Servo code is linked into the kernel.
#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Engine{Native,Servo}
#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Request{Automatic,Native,Advanced}
#[derive(Clone,Copy)]
struct Readiness{linked:bool,isolated:bool,platform:bool,qualified:bool}
impl Readiness{fn ready(self)->bool{self.linked&&self.isolated&&self.platform&&self.qualified}}
const NATIVE_SERVO:Readiness=Readiness{linked:false,isolated:false,platform:false,qualified:false};
fn choose(request:Request,readiness:Readiness)->Engine{
    if request!=Request::Native&&readiness.ready(){Engine::Servo}else{Engine::Native}
}
pub fn select(request:Request)->Engine{choose(request,NATIVE_SERVO)}
pub fn status()->&'static str{"Active engine: Hi5WebCore (native)"}
pub fn self_test()->bool{
    for bits in 0..16{let r=Readiness{linked:bits&1!=0,isolated:bits&2!=0,platform:bits&4!=0,qualified:bits&8!=0};for request in [Request::Automatic,Request::Native,Request::Advanced]{let expected=if bits==15&&request!=Request::Native{Engine::Servo}else{Engine::Native};if choose(request,r)!=expected{return false;}}}
    [Request::Automatic,Request::Native,Request::Advanced].iter().all(|&r|select(r)==Engine::Native)
}

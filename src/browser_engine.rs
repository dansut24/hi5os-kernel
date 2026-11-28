//! Hi5Browser uses its own native HTML/CSS/layout engine exclusively.
//! No advanced external rendering backend is selected in the shipping OS.
#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Engine{Native}
#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Request{Automatic,Native,Advanced}
pub fn select(_request:Request)->Engine{Engine::Native}
pub fn status()->&'static str{"Active engine: Hi5WebCore (native)"}
pub fn self_test()->bool{[Request::Automatic,Request::Native,Request::Advanced].iter().all(|&r|select(r)==Engine::Native)}

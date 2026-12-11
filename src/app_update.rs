//! Hi5Update application policy foundation. Pure state transitions, no network,
//! signature verifier, persistence or installer side effects. Evidence must
//! come from trusted verifiers, never from a downloaded manifest's own claims.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum App{Chrome,LibreOffice,Vlc,PowerShell,SevenZip,Hi5Office,Hi5Browser,Hi5Compat}
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub struct Version(pub [u32;4]);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Channel{Stable,Preview,Development}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Release{pub app:App,pub version:Version,pub digest:[u8;32],pub abi:[u8;32],pub channel:Channel}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Evidence{
    pub release:Release,
    pub trusted_source:bool,pub publisher_verified:bool,pub digest_verified:bool,
    pub dependency_inventory:bool,pub install_test:bool,pub launch_test:bool,
    pub functional_test:bool,pub update_test:bool,pub rollback_test:bool,
    pub revoked:bool
}
impl Evidence{
    fn qualified(self,r:Release)->bool{
        self.release==r&&r.digest!=[0;32]&&r.abi!=[0;32]&&
        self.trusted_source&&self.publisher_verified&&self.digest_verified&&self.dependency_inventory&&
        self.install_test&&self.launch_test&&self.functional_test&&self.update_test&&self.rollback_test&&!self.revoked
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Policy{pub automatic:bool,pub channel:Channel,pub approved:bool,pub in_window:bool,pub security_deadline:bool}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Decision{Current,HoldEvidence,HoldPolicy,HoldVersion,HoldAbi,SecurityHold,Stage}
pub fn decide(installed:Option<Release>,candidate:Release,ev:Evidence,abi:[u8;32],p:Policy)->Decision{
    let hold=|d|if p.security_deadline{Decision::SecurityHold}else{d};
    if candidate.abi!=abi||abi==[0;32]{return hold(Decision::HoldAbi);}
    if !ev.qualified(candidate){return hold(Decision::HoldEvidence);}
    if let Some(old)=installed{
        if old.app!=candidate.app||candidate.version<old.version{return hold(Decision::HoldVersion);}
        if candidate.version==old.version{
            return if old.digest==candidate.digest{Decision::Current}else{hold(Decision::HoldVersion)};
        }
    }
    let allowed=match p.channel{Channel::Stable=>candidate.channel==Channel::Stable,
        Channel::Preview=>candidate.channel!=Channel::Development,Channel::Development=>true};
    if !allowed||!p.automatic||!p.approved||!p.in_window{return hold(Decision::HoldPolicy);}
    Decision::Stage
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Phase{Staged,Attempted,Confirmed,RolledBack,Quarantined}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Transaction{pub previous:Option<Release>,pub candidate:Release,pub phase:Phase}
impl Transaction{
    pub fn stage(old:Option<Release>,candidate:Release,ev:Evidence,abi:[u8;32],p:Policy)->Option<Self>{
        if decide(old,candidate,ev,abi,p)!=Decision::Stage{return None;}
        Some(Self{previous:old,candidate,phase:Phase::Staged})
    }
    pub fn attempt(&mut self)->bool{
        if self.phase!=Phase::Staged{return false;}
        self.phase=Phase::Attempted;true
    }
    pub fn confirm(&mut self,observed:Release,health_ok:bool)->bool{
        if self.phase!=Phase::Attempted||observed!=self.candidate||!health_ok{return false;}
        self.phase=Phase::Confirmed;true
    }
    // A failed candidate may only roll back to an exact, still-qualified
    // non-revoked previous release for the current compatibility ABI.
    pub fn recover(&mut self,previous_evidence:Option<Evidence>,abi:[u8;32])->bool{
        if self.phase!=Phase::Attempted{return false;}
        self.phase=match (self.previous,previous_evidence){
            (Some(old),Some(ev)) if old.abi==abi&&ev.qualified(old)=>Phase::RolledBack,
            _=>Phase::Quarantined
        };true
    }
}
pub fn self_test()->bool{
    let abi=[9;32];
    let old=Release{app:App::Chrome,version:Version([159,0,1,0]),digest:[1;32],abi,channel:Channel::Stable};
    let new=Release{version:Version([159,0,2,0]),digest:[2;32],..old};
    let good=Evidence{release:new,trusted_source:true,publisher_verified:true,digest_verified:true,dependency_inventory:true,
        install_test:true,launch_test:true,functional_test:true,update_test:true,rollback_test:true,revoked:false};
    let p=Policy{automatic:true,channel:Channel::Stable,approved:true,in_window:true,security_deadline:false};
    let previous=Evidence{release:old,..good};
    if decide(Some(old),new,good,abi,p)!=Decision::Stage||
       decide(Some(old),new,Evidence{publisher_verified:false,..good},abi,p)!=Decision::HoldEvidence||
       decide(Some(old),new,Evidence{functional_test:false,..good},abi,p)!=Decision::HoldEvidence||
       decide(Some(old),new,good,[7;32],p)!=Decision::HoldAbi||
       decide(Some(old),new,good,abi,Policy{approved:false,..p})!=Decision::HoldPolicy||
       decide(Some(old),new,good,abi,Policy{in_window:false,..p})!=Decision::HoldPolicy||
       decide(Some(old),new,Evidence{revoked:true,..good},abi,Policy{security_deadline:true,..p})!=Decision::SecurityHold||
       decide(Some(old),old,previous,abi,p)!=Decision::Current||
       decide(Some(new),old,previous,abi,p)!=Decision::HoldVersion{return false;}
    let repack=Release{digest:[3;32],..old};
    if decide(Some(old),repack,Evidence{release:repack,..good},abi,p)!=Decision::HoldVersion{return false;}
    let preview=Release{channel:Channel::Preview,..new};
    if decide(Some(old),preview,Evidence{release:preview,..good},abi,p)!=Decision::HoldPolicy{return false;}
    let Some(mut t)=Transaction::stage(Some(old),new,good,abi,p)else{return false;};
    if t.confirm(new,true)||!t.attempt()||t.attempt()||t.confirm(old,true)||t.confirm(new,false)||!t.confirm(new,true)||t.recover(Some(previous),abi){return false;}
    let Some(mut t)=Transaction::stage(Some(old),new,good,abi,p)else{return false;};
    if !t.attempt()||!t.recover(Some(previous),abi)||t.phase!=Phase::RolledBack{return false;}
    let Some(mut t)=Transaction::stage(Some(old),new,good,abi,p)else{return false;};
    t.attempt();t.recover(Some(Evidence{revoked:true,..previous}),abi);
    t.phase==Phase::Quarantined
}

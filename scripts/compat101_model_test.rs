extern crate alloc;
#[path="../src/wincompat.rs"] mod wincompat;
use wincompat::{Registry,Value};
#[test]fn model(){assert!(wincompat::self_test());}
#[test]fn bounds_and_round_trip(){
    let mut r=Registry::new();
    for i in 0..32 {r.set("HKCU/Software/Example",&format!("Value{i}"),Value::Dword(i)).unwrap();}
    assert!(r.set("HKCU/Software/Example","extra",Value::Dword(0)).is_err());
    r.set("hkcu/software/example","VALUE1",Value::Dword(99)).unwrap();
    assert_eq!(r.get("HKCU/Software/Example","value1").unwrap(),Some(&Value::Dword(99)));
    let b=r.encode();assert_eq!(Registry::decode(&b).unwrap(),r);
    for n in 0..b.len(){assert!(Registry::decode(&b[..n]).is_err());}
    let mut b=b;b[10]=255;assert!(Registry::decode(&b).is_err());
}
#[test]fn path_denial(){
    for p in ["C:/../native","C:/Windows/../../native","C:/COM2","C:/LPT9.txt","C:/file:ads","C:/foo. ","C:/foo//bar","\\\\?\\C:\\foo","C:foo","C:/CONIN$","C:/NUL.txt"]{assert!(wincompat::path(p).is_err(),"{p}");}
    assert_eq!(wincompat::path("C:\\Program Files\\MyApp").unwrap(),vec!["program files","myapp"]);
    assert!(wincompat::path("C:/").unwrap().is_empty());
    assert!(wincompat::app_id("..").is_err());
}

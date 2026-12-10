#[path="../src/pe32_sync.rs"]mod pe32_sync;
use pe32_sync::{Table,LIMIT};
fn main(){
    let mut t=Table::new();
    let a=t.event(false,true).unwrap();let b=t.semaphore(0,2).unwrap();
    assert_eq!(t.wait(&[a,b],true,1),Ok(None));
    assert_eq!(t.release_semaphore(b,1),Ok(0));
    assert_eq!(t.wait(&[a,b],true,1),Ok(Some(0)));
    assert_eq!(t.wait(&[a,b],false,1),Ok(None));
    let m=t.mutex(1).unwrap();assert_eq!(t.wait(&[m],false,1),Ok(Some(0)));
    assert_eq!(t.release_mutex(m,2),Err(288));
    assert_eq!(t.release_mutex(m,1),Ok(()));assert_eq!(t.wait(&[m],false,2),Ok(None));
    t.abandon(1);assert_eq!(t.wait(&[m],false,2),Ok(Some(128)));
    assert_eq!(t.release_mutex(m,2),Ok(()));assert_eq!(t.wait(&[m],false,1),Ok(Some(0)));
    assert_eq!(t.wait(&[a,a],true,1),Err(87));
    assert_eq!(t.release_semaphore(b,3),Err(298));
    assert_eq!(t.close(a),Ok(()));assert_eq!(t.wait(&[a],false,1),Err(6));
    for _ in 3..LIMIT{assert!(t.event(true,false).is_ok());}
    assert_eq!(t.event(true,true),Err(8));
    assert!(!t.closed());assert!(Table::new().closed());
    println!("PASS: host Win32 sync object model, atomic wait, abandonment and capacity");
}

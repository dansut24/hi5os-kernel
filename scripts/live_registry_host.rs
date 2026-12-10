extern crate alloc;
#[path="../src/live_registry.rs"]mod live_registry;
fn main(){assert!(live_registry::self_test());println!("PASS: private registry hierarchy, rights, codec and invalid record rejection");}

#[path="../src/app_update.rs"] mod app_update;
#[test]
fn application_policy(){assert!(app_update::self_test());}

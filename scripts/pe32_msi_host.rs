extern crate alloc;
#[path="../src/msi_file.rs"]mod msi_file;
#[path="../src/msi_actions.rs"]mod msi_actions;
#[path="../src/wincompat.rs"]mod wincompat;
#[path="../src/msi_native.rs"]mod msi_native;
fn main(){
    let dir=std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    let dll=std::fs::read(dir.join("pe32-msi-action.dll")).unwrap();
    for mode in ["success","fail","exit","xfault"]{
        let bytes=std::fs::read(dir.join(format!("pe32-msi-{mode}.msi"))).unwrap();
        let p=msi_native::plan(&mut msi_native::Bytes(&bytes),&dll).unwrap();
        assert_eq!(p.target,"Hi5Action");
        assert_eq!(p.dll,dll);
        assert!(p.props.iter().any(|(k,v)|k=="MODE"&&v==&mode.to_uppercase()));
    }
    for mode in ["invalid","tampered"]{
        let bytes=std::fs::read(dir.join(format!("pe32-msi-{mode}.msi"))).unwrap();
        assert!(msi_native::plan(&mut msi_native::Bytes(&bytes),&dll).is_err());
    }
    let bytes=std::fs::read(dir.join("pe32-msi-success.msi")).unwrap();
    assert!(msi_native::plan(&mut msi_native::Bytes(&bytes[..bytes.len()-512]),&dll).is_err());
    println!("PASS: MSI binary extraction, native profile validation, action type, tampering and truncation");
}

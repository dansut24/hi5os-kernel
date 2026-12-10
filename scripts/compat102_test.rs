extern crate alloc;
#[path="../src/msi_file.rs"] mod msi_file;
#[path="../src/wincompat.rs"] mod wincompat;
#[path="../src/msi_install.rs"] mod msi_install;
struct Bytes(Vec<u8>);
impl msi_file::Source for Bytes{
    fn len(&self)->u64{self.0.len()as u64}
    fn read_at(&mut self,off:u64,b:&mut[u8])->Result<(),&'static str>{let p=off as usize;let e=p.checked_add(b.len()).ok_or("Overflow")?;b.copy_from_slice(self.0.get(p..e).ok_or("Outside file")?);Ok(())}
}
#[test]fn actual_registry_package(){
    let b=std::fs::read(std::env::var("COMPAT102_MSI").unwrap()).unwrap();
    let mut input=Bytes(b.clone());let p=msi_install::plan(&mut input).unwrap();
    assert_eq!(p.product,"Hi5 Registry Test");assert_eq!(p.values,2);
    assert_eq!(p.registry.get("HKCU/Software/Hi5Fixture","Version").unwrap(),Some(&wincompat::Value::Dword(42)));
    assert_eq!(p.registry.get("HKCU/Software/Hi5Fixture","Label").unwrap(),Some(&wincompat::Value::String("manual-test".into())));
    for n in [0,512,b.len()-1]{assert!(msi_install::plan(&mut Bytes(b[..n].to_vec())).is_err());}
    let b=std::fs::read(std::env::var("COMPAT102_UNSUPPORTED").unwrap()).unwrap();
    assert!(msi_install::plan(&mut Bytes(b)).is_err());
}

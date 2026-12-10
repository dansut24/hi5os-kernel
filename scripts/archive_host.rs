extern crate alloc;
#[path="../src/hi5archive.rs"] mod archive;
use archive::{Member,decode,make_zip,make_tar};
use std::{fs,path::PathBuf};
fn main(){
    let p=PathBuf::from(std::env::args().nth(1).expect("fixture directory"));
    let expected=fs::read(p.join("payload.bin")).unwrap();
    assert!(archive::self_test());
    for n in ["python.zip","stored.zip","python.tar"]{
        let entries=decode(n,&fs::read(p.join(n)).unwrap()).unwrap();
        assert_eq!(entries.len(),2);assert_eq!(entries.iter().find(|e|e.name=="docs/data.bin").unwrap().data,expected);
    }
    for n in ["traversal.zip","link.zip","duplicate.zip","corrupt.zip","link.tar","bomb.zip"]{
        assert!(decode(n,&fs::read(p.join(n)).unwrap()).is_err(),"{n} should reject");
    }
    let members=vec![Member{name:"docs".into(),dir:true,data:vec![]},Member{name:"docs/data.bin".into(),dir:false,data:expected.clone()}];
    fs::write(p.join("hi5.zip"),make_zip(&members).unwrap()).unwrap();
    fs::write(p.join("hi5.tar"),make_tar(&members).unwrap()).unwrap();
    assert!(fs::metadata(p.join("hi5.zip")).unwrap().len()<expected.len() as u64);
    println!("PASS: native codec reads independent stored/DEFLATE/ustar fixtures, rejects unsafe archives and creates compressed ZIP");
}

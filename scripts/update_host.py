#!/usr/bin/env python3
"""Test shared SHA and update state independently of firmware."""
import pathlib, tempfile, subprocess, hashlib
root=pathlib.Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as t:
    d=pathlib.Path(t)
    source=f'#[path="{root}/src/update_format.rs"] mod f;\n#[path="{root}/src/update_sha.rs"] mod sha;\n'
    source+='fn main(){assert!(f::self_test());let data:Vec<u8>=(0..131105).map(|n|(n%251)as u8).collect();let expected=f::parse_hash(b"'+hashlib.sha256(bytes(n%251 for n in range(131105))).hexdigest()+'").unwrap();assert_eq!(sha::digest(&data),expected);for n in [1,7,55,56,63,64,65,511,512,65536]{let mut s=sha::Sha256::new();for b in data.chunks(n){s.update(b);}assert_eq!(s.finish(),expected);}for n in [0,1,55,56,63,64,65]{let b=vec![97u8;n];let mut s=sha::Sha256::new();for c in b.chunks(3){s.update(c);}assert_eq!(s.finish(),sha::digest(&b));}println!("PASS: incremental SHA-256 and fail-closed update state");}'
    # fix escaped Rust char literal in generated source
    source=source.replace("\\'","'")
    (d/"main.rs").write_text(source)
    subprocess.run(["rustc","--edition=2021","-O",str(d/"main.rs"),"-o",str(d/"test")],check=True)
    subprocess.run([str(d/"test")],check=True)

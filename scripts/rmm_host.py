#!/usr/bin/env python3
"""Compile and run the same Rust protocol model used by the guest."""
import pathlib, tempfile, subprocess
root=pathlib.Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory(prefix="hi5-rmm-host-") as t:
    d=pathlib.Path(t)
    (d/"main.rs").write_text(f'extern crate alloc;\n#[path="{root}/src/rmm_protocol.rs"] mod rmm_protocol;\nfn main(){{assert!(rmm_protocol::self_test());println!("PASS: bounded RMM enrollment, capability gate, credential parsing and authenticated telemetry format");}}\n')
    subprocess.run(["rustc","--edition=2021",str(d/"main.rs"),"-o",str(d/"test")],check=True)
    subprocess.run([str(d/"test")],check=True)

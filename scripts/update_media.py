#!/usr/bin/env python3
"""Create optional Hi5Update candidate media. Never writes an existing disk."""
import argparse, pathlib, hashlib, struct, zlib, json, os
SECTORS=131072
START=2048
MAX=32*1024*1024
def make(efi,out,release):
    data=efi.read_bytes()
    if not 512<=len(data)<=MAX or data[:2]!=b"MZ" or not 1<=release<=0xffffffff:raise ValueError("Invalid bounded UEFI payload")
    out.mkdir(parents=True,exist_ok=False)
    digest=hashlib.sha256(data).digest()
    h=bytearray(512);struct.pack_into("<8sIIIII32s",h,0,b"H5UPD001",1,SECTORS,START,len(data),release,digest);struct.pack_into("<I",h,508,zlib.crc32(h[:508]))
    flat=out/"Hi5Update-flat.vmdk"
    with flat.open("xb") as f:f.truncate(SECTORS*512);f.write(h);f.seek(START*512);f.write(data)
    desc=out/"Hi5Update.vmdk"
    desc.write_text(f'# Disk DescriptorFile\nversion=1\nencoding="UTF-8"\nCID={digest.hex()[:8]}\nparentCID=ffffffff\ncreateType="monolithicFlat"\n\nRW {SECTORS} FLAT "Hi5Update-flat.vmdk" 0\n\nddb.adapterType = "ide"\nddb.geometry.cylinders = "130"\nddb.geometry.heads = "16"\nddb.geometry.sectors = "63"\nddb.virtualHWVersion = "17"\n',encoding="ascii")
    manifest={"schema":1,"release":release,"commit":os.environ.get("GITHUB_SHA","local"),"payload_size":len(data),"payload_sha256":digest.hex()}
    (out/"update-manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
    (out/"README.txt").write_text("Optional Hi5Update qualification media. Power off VM, back up VM, attach Hi5Update.vmdk as an EXTRA SATA disk; do not replace system or data disk. Boot the Build 109+ Hi5Boot system disk. Open Settings > Updates or Ctrl+Alt+U. Obtain the expected SHA-256 from the independently published release manifest; enter all 64 digits and Stage. Restart VM; confirm from Updates only after verifying boot and applications. Restart without confirmation automatically selects the immutable base. Rollback twice requests baseline on restart. Detach optional disk while powered off for recovery. Do not replace the currently active confirmed media until rolled back. SHA-256 pinning is not publisher signing. Test media may contain same kernel as baseline.\n")
    with flat.open("rb") as f:assert f.read(512)==h;f.seek(START*512);assert hashlib.sha256(f.read(len(data))).digest()==digest
    print("Hi5Update payload SHA-256:",digest.hex());return digest.hex()
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("efi",type=pathlib.Path);p.add_argument("out",type=pathlib.Path);p.add_argument("--release",type=int,required=True);a=p.parse_args();make(a.efi,a.out,a.release)

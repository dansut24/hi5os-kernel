"""Cross-check Hi5Archive with Python standard ZIP/TAR implementations."""
import io, pathlib, sys, tarfile, zipfile, stat
p=pathlib.Path(sys.argv[1]); phase=sys.argv[2];p.mkdir(parents=True,exist_ok=True)
if phase=="create":
    data=(b"Hi5Archive interoperability test\n"*3000)+bytes(range(251))*400
    (p/"payload.bin").write_bytes(data)
    for n,method in [("python.zip",zipfile.ZIP_DEFLATED),("stored.zip",zipfile.ZIP_STORED)]:
        with zipfile.ZipFile(p/n,"w",compression=method) as z:
            z.writestr("docs/",b"");z.writestr("docs/data.bin",data)
    with tarfile.open(p/"python.tar","w",format=tarfile.USTAR_FORMAT) as t:
        d=tarfile.TarInfo("docs");d.type=tarfile.DIRTYPE;t.addfile(d)
        f=tarfile.TarInfo("docs/data.bin");f.size=len(data);t.addfile(f,io.BytesIO(data))
    with zipfile.ZipFile(p/"traversal.zip","w") as z:z.writestr("../escape.txt",b"bad")
    with zipfile.ZipFile(p/"link.zip","w") as z:
        a=zipfile.ZipInfo("link");a.create_system=3;a.external_attr=(stat.S_IFLNK|0o777)<<16;z.writestr(a,"../escape")
    with zipfile.ZipFile(p/"duplicate.zip","w") as z:z.writestr("A.txt","a");z.writestr("a.txt","b")
    b=bytearray((p/"stored.zip").read_bytes());idx=b.index(data);b[idx]^=1;(p/"corrupt.zip").write_bytes(b)
    with zipfile.ZipFile(p/"bomb.zip","w",compression=zipfile.ZIP_DEFLATED) as z:z.writestr("big.bin",b"x"*(4*1024*1024+1))
    with tarfile.open(p/"link.tar","w",format=tarfile.USTAR_FORMAT) as t:
        a=tarfile.TarInfo("link");a.type=tarfile.SYMTYPE;a.linkname="../escape";t.addfile(a)
else:
    data=(p/"payload.bin").read_bytes()
    with zipfile.ZipFile(p/"hi5.zip") as z:
        assert z.testzip() is None and z.read("docs/data.bin")==data
        assert z.getinfo("docs/data.bin").compress_type==zipfile.ZIP_DEFLATED
    with tarfile.open(p/"hi5.tar") as t:assert t.extractfile("docs/data.bin").read()==data
    print("PASS: independent Python readers validate native ZIP DEFLATE and TAR outputs")

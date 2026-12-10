"""Independent PE geometry validation for the native sparse execution fixture."""
import pathlib, sys, pefile
p = pathlib.Path(sys.argv[1])
assert p.stat().st_size < 64*1024
pe = pefile.PE(str(p))
assert pe.FILE_HEADER.Machine == 0x14c and pe.OPTIONAL_HEADER.Magic == 0x10b
assert 192*1024*1024 <= pe.OPTIONAL_HEADER.SizeOfImage <= 256*1024*1024
assert any(s.Misc_VirtualSize - s.SizeOfRawData >= 192*1024*1024
           and s.Characteristics & 0x80000000
           and not s.Characteristics & 0x20000000 for s in pe.sections)
imports = {(d.dll.lower(), i.name) for d in pe.DIRECTORY_ENTRY_IMPORT for i in d.imports}
assert imports == {(b'kernel32.dll', b'_ExitProcess@4'), (b'kernel32.dll', b'_GetCurrentProcessId@0')}
relocs = [e for d in pe.DIRECTORY_ENTRY_BASERELOC for e in d.entries if e.type]
assert len(relocs) >= 15 and all(e.type == 3 for e in relocs)
print(f"PASS: independent sparse PE32 geometry, {p.stat().st_size} file bytes, "
      f"{pe.OPTIONAL_HEADER.SizeOfImage} virtual image bytes, {len(relocs)} HIGHLOW fixups")

if len(sys.argv)>2:
    p=pathlib.Path(sys.argv[2])
    assert 1024*1024 < p.stat().st_size < 2*1024*1024
    pe=pefile.PE(str(p))
    assert pe.FILE_HEADER.Machine==0x14c and pe.OPTIONAL_HEADER.Magic==0x10b
    assert 192*1024*1024 < pe.OPTIONAL_HEADER.SizeOfImage <= 256*1024*1024
    assert any(s.Misc_VirtualSize-s.SizeOfRawData>=192*1024*1024 and s.Characteristics&0x80000000 and not s.Characteristics&0x20000000 for s in pe.sections)
    imports={(d.dll.lower(),i.name) for d in pe.DIRECTORY_ENTRY_IMPORT for i in d.imports}
    assert imports=={(b'kernel32.dll',b'_ExitProcess@4'),(b'kernel32.dll',b'_GetCurrentProcessId@0')}
    raw=next(s for s in pe.sections if s.Name.rstrip(b"\0")==b".rdata")
    data=raw.get_data()
    assert len(data)>=1024*1024
    assert all(data[i*4096:i*4096+4]==i.to_bytes(4,"little") for i in range(256))
    print("PASS: independent disk fixture PE geometry, imports and 256 distinct source pages")

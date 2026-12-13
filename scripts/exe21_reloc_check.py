#!/usr/bin/env python3
"""Fail the build if an EXE21 guest cannot satisfy the strict DIR64 loader."""
import pathlib
import struct
import sys

def check(path):
    b = pathlib.Path(path).read_bytes()
    def u16(p):
        return struct.unpack_from("<H", b, p)[0]
    def u32(p):
        return struct.unpack_from("<I", b, p)[0]
    def u64(p):
        return struct.unpack_from("<Q", b, p)[0]
    assert b[:2] == b"MZ", path
    pe = u32(60)
    opt = pe + 24
    assert b[pe:pe+4] == b"PE\0\0" and u16(pe+4) == 0x8664, path
    assert u16(opt) == 0x20b and u32(opt+108) >= 6, path
    assert not u16(pe+22) & 1, (path, "relocations stripped")
    preferred = u64(opt+24)
    size = u32(opt+56)
    rr, rn = struct.unpack_from("<II", b, opt+112+5*8)
    assert rr and rn >= 8 and rr+rn <= size, (path, "missing relocation directory")
    sections = []
    for i in range(u16(pe+6)):
        p = opt+u16(pe+20)+i*40
        vs, va, raw, rp = struct.unpack_from("<IIII", b, p+8)
        sections.append((va, max(vs, raw), raw, rp))
    def file_offset(rva, n):
        for va, _, raw, rp in sections:
            if va <= rva and rva+n <= va+raw:
                pos = rp+rva-va
                assert pos+n <= len(b), path
                return pos
        raise AssertionError((path, "not file backed", rva, n))
    start = file_offset(rr, rn)
    at, end = start, start+rn
    seen = set()
    while at < end:
        page, length = struct.unpack_from("<II", b, at)
        assert page % 4096 == 0 and page < size and length >= 8 and length % 4 == 0 and at+length <= end, path
        for pos in range(at+8, at+length, 2):
            value = u16(pos)
            kind, target = value >> 12, page+(value & 4095)
            if kind == 0:
                continue
            assert kind == 10 and target+8 <= size and not (target < rr+rn and rr < target+8), path
            assert not any(target+i in seen for i in range(8)), path
            seen.update(target+i for i in range(8))
            pointer = u64(file_offset(target, 8))
            assert preferred <= pointer < preferred+size, (path, "not an in-image VA")
        at += length
    assert at == end and seen, (path, "no real DIR64 relocations")
    print("EXE21_DIR64_PREFLIGHT_OK", path, len(seen)//8, flush=True)

if __name__ == "__main__":
    assert len(sys.argv) == 3
    for path in sys.argv[1:]:
        check(path)

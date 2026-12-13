from pathlib import Path
import sys, zlib
with Path(sys.argv[1]).open("xb") as f:
    f.write(b"HI5OS-DATA-V1-7D1F6C0284A9E3B5".ljust(512,b"\0"))
    size=4*1024**3 if "--large" in sys.argv[2:] else 16*1024**2
    f.truncate(size)
    if "--large" in sys.argv[2:]:
        version=3 if "--catalogue-v3" in sys.argv[2:] else 2
        h=bytearray(512);h[:8]=b"H5EXP003" if version==3 else b"H5EXP002";h[8:12]=version.to_bytes(4,"little");h[12:16]=(size//512).to_bytes(4,"little");h[508:]=zlib.crc32(h[:508]).to_bytes(4,"little")
        f.seek(32768*512);f.write(h)
    if "--setup" in sys.argv[2:]:
        b=bytearray(512);b[:8]=b"H5SETUP1";b[508:]=zlib.crc32(b[:508]).to_bytes(4,"little");f.seek(14*512);f.write(b)

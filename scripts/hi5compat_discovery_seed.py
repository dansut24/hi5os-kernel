#!/usr/bin/env python3
"""Prepare the pinned DISC01 sample without executing any installer."""
import hashlib
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import zlib

root = pathlib.Path(sys.argv[1])
root.mkdir(parents=True, exist_ok=True)
for app, name, url, digest in [
    ("PuTTY", "putty.exe", "https://the.earth.li/~sgtatham/putty/0.85/w64/putty.exe",
     "d01fdb5aae8f112526040a39b0bfb9e27d813003178645e65f8d1cfdb2a26c87"),
    ("7-Zip", "7z2606-x64.exe", "https://tinyurl.com/455jy6x2",
     "9b697f65ecc2d9b0152f5ee96d72dde522a7827690349d9307935dacf40f42ec")]:
    target = root/app
    target.mkdir(exist_ok=False)
    dest = target/name
    subprocess.run(["curl", "--fail", "--silent", "--show-error", "--location", "--proto", "=https",
                    "--proto-redir", "=https", "--max-filesize", "4194304", "--max-time", "120", url, "-o", str(dest)], check=True)
    payload = dest.read_bytes()
    if hashlib.sha256(payload).hexdigest() != digest:
        raise ValueError("Pinned source hash mismatch: " + name)
    if app == "7-Zip":
        candidates = []
        for m in re.finditer(b"\x37\x7a\xbc\xaf\x27\x1c", payload):
            off = m.start()
            if off+32 > len(payload):
                continue
            startcrc, offset, size, crc = struct.unpack_from("<IQQI", payload, off+8)
            end = off+32+offset+size
            if end <= len(payload) and zlib.crc32(payload[off+12:off+32]) == startcrc and zlib.crc32(payload[off+32+offset:end]) == crc:
                candidates.append(payload[off:end])
        if len(candidates) != 1:
            raise ValueError("Unique embedded archive not found")
        archive = root/"reference.7z"
        archive.write_bytes(candidates[0])
        out = target/"installed"
        subprocess.run(["7z", "x", "-y", "-o"+str(out), str(archive)], check=True)
        archive.unlink()
        if not (out/"7zFM.exe").is_file() or not (out/"7z.dll").is_file():
            raise ValueError("Missing original FM or companion")
    print("DISC01_PIN_VERIFIED", app, digest)

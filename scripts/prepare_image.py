#!/usr/bin/env python3
"""Pin upstream image decoders: stb_image by commit/blob, libwebp by release digest."""
import pathlib,subprocess,hashlib,tarfile
ROOT=pathlib.Path(__file__).resolve().parents[1]
OUT=ROOT/"target/hi5-image";OUT.mkdir(parents=True,exist_ok=True)
H=OUT/"stb_image.h"
if not H.exists():subprocess.run(["curl","--fail","--location","--retry","2","https://raw.githubusercontent.com/nothings/stb/31c1ad37456438565541f4919958214b6e762fb4/stb_image.h","-o",str(H)],check=True)
b=H.read_bytes();assert hashlib.sha1(b"blob "+str(len(b)).encode()+b"\0"+b).hexdigest()=="9eedabedc45b3e6fd88fae6f14a160b4d53272ec","stb_image pinned blob mismatch"
# libwebp 1.4.0 decode subset only (no encoder/mux/demux/SIMD/threading):
# VP8 lossy + VP8L lossless + alpha. Same pinned-tarball pattern as BearSSL.
WEBP_ARCHIVE=OUT/"libwebp-1.4.0.tar.gz"
if not WEBP_ARCHIVE.exists():subprocess.run(["curl","--fail","--location","--retry","2","https://storage.googleapis.com/downloads.webmproject.org/releases/webp/libwebp-1.4.0.tar.gz","-o",str(WEBP_ARCHIVE)],check=True)
assert hashlib.sha256(WEBP_ARCHIVE.read_bytes()).hexdigest()=="61f873ec69e3be1b99535634340d5bde750b2e4447caa1db9f61be3fd49ab1e5","libwebp digest mismatch"
WEBP_SRC=OUT/"libwebp-1.4.0"
if not WEBP_SRC.exists():
    with tarfile.open(WEBP_ARCHIVE) as f:f.extractall(OUT,filter="data")
# Freestanding config: no SIMD, no threading, little-endian x86-64.
(WEBP_SRC/"src/webp/config.h").write_text("#define HAVE_BUILTIN_BSWAP16 1\n#define HAVE_BUILTIN_BSWAP32 1\n#define HAVE_BUILTIN_BSWAP64 1\n")
flags=["clang","--target=x86_64-pc-windows-msvc","-ffreestanding","-fno-builtin","-fno-stack-protector","-mno-stack-arg-probe","-O2","-DNDEBUG","-DHAVE_CONFIG_H","-I"+str(ROOT/"native/tls/include"),"-I"+str(ROOT/"native/image/include"),"-I"+str(OUT),"-I"+str(WEBP_SRC)]
webp_sources=sorted((WEBP_SRC/"src/dec").glob("*.c"))+[WEBP_SRC/f"src/dsp/{n}.c" for n in "alpha_processing cpu dec dec_clip_tables filters lossless rescaler upsampling yuv".split()]+[WEBP_SRC/f"src/utils/{n}.c" for n in "bit_reader_utils color_cache_utils filters_utils huffman_utils palette quant_levels_dec_utils random_utils rescaler_utils thread_utils utils".split()]
objects=[]
for src in webp_sources:
    o=OUT/f"webp-{src.parent.name}-{src.stem}.obj";objects.append(o)
    subprocess.run(flags+["-c",str(src),"-o",str(o)],check=True)
obj=OUT/"hi5image.obj"
subprocess.run(flags+["-c",str(ROOT/"native/image/hi5_image.c"),"-o",str(obj)],check=True)
subprocess.run(["lld-link","/lib","/machine:x64","/out:"+str(OUT/"hi5image.lib"),str(obj)]+[str(o) for o in objects],check=True)
# Link the decoder independently before building the full kernel. This is a
# link-only probe, not a bootable image or a runtime decoding test.
probe=OUT/"image-link-probe.efi"
subprocess.run(["lld-link","/entry:hi5_image_decode","/subsystem:efi_application","/nodefaultlib","/machine:x64","/out:"+str(probe),str(OUT/"hi5image.lib")],check=True)
probe.unlink()
# The upstream header contains the complete dual-license notice.
license_text=H.read_text();start=license_text.rfind("ALTERNATIVE A - MIT License");assert start>=0,"Upstream license marker missing";(OUT/"STB-LICENSE.txt").write_text(license_text[start:])
(OUT/"WEBP-LICENSE.txt").write_text((WEBP_SRC/"COPYING").read_text())
print("Pinned PNG/JPEG/WebP decoders built")

# Independently encode small colour fixtures for boot-time PNG/JPEG pixel checks.
from PIL import Image
fixture=Image.new("RGB",(16,12),(201,47,93))
fixture.save(OUT/"fixture.png")
fixture.save(OUT/"fixture.jpg",quality=95,subsampling=0)

large=Image.new("RGB",(640,480),(201,47,93))
large.save(OUT/"fixture-large.png")
large.save(OUT/"fixture-large.jpg",quality=95,subsampling=0)

# Browser regression assets; independent host encoder, exact solid RGB colour.
fixture.save(OUT/"fixture.bmp")
fixture.save(OUT/"fixture.gif")
# WebP fixtures: lossy, lossless, alpha (half-transparent over white
# composites to a known colour), and a large lossy hero for scaling.
fixture.save(OUT/"fixture-lossy.webp",quality=95)
fixture.save(OUT/"fixture-lossless.webp",lossless=True)
alpha=Image.new("RGBA",(16,12),(201,47,93,128))
alpha.save(OUT/"fixture-alpha.webp",lossless=True)
large.save(OUT/"fixture-large.webp",quality=90)

#!/usr/bin/env bash
# Source-level port experiment, not a guest engine or release qualification.
set -euo pipefail
root="$(realpath "$1")"
mkdir -p "$root/evidence"
out="$root/evidence"
src="$root/wpewebkit-2.54.0"
build="$root/build"
archive="$root/wpewebkit-2.54.0.tar.xz"
printf '%s\n' 'scope=SOURCE_PORT_LAB' 'native_jsc=NOT_TESTED' 'native_webkit=NOT_TESTED' 'public_browsing=NOT_TESTED' > "$out/scope.txt"
curl --fail --location --retry 2 --max-time 240 https://wpewebkit.org/releases/wpewebkit-2.54.0.tar.xz -o "$archive"
echo "efa9bcc3cb891c2d88f50eec710d9ccee71cbdf1040420361eb98c17355eb452  $archive" | sha256sum -c | tee "$out/source-checksum.txt"
tar -xJf "$archive" -C "$root"
test -f "$src/Source/cmake/OptionsJSCOnly.cmake"
test -f "$src/Source/WTF/wtf/PlatformOS.h"
# Introduce an explicit OS classification in genuine upstream source; do
# not pretend the target is Linux or define POSIX services that do not exist.
python3 - "$src" "$out" <<'PY'
import pathlib,sys,difflib
src,out=map(pathlib.Path,sys.argv[1:])
p=src/"Source/WTF/wtf/PlatformOS.h"
before=p.read_text()
anchor="/* OS(LINUX) - Linux */"
assert before.count(anchor)==1
after=before.replace(anchor,'''/* OS(HI5OS) - experimental native Hi5OS source port. */
#if defined(__hi5os__)
#define WTF_OS_HI5OS 1
#endif

'''+anchor)
p.write_text(after)
(out/"platform-os.patch").write_text("".join(difflib.unified_diff(before.splitlines(True),after.splitlines(True),fromfile="a/Source/WTF/wtf/PlatformOS.h",tofile="b/Source/WTF/wtf/PlatformOS.h")))
# Inventory exact OS-dependent implementation areas from this pinned source.
paths=[]
for directory in ("Source/WTF/wtf","Source/JavaScriptCore","Source/WebKit/WPEPlatform"):
    for f in sorted((src/directory).rglob("*")):
        if f.suffix not in (".h",".cpp",".c",".cmake") or not f.is_file():continue
        try: lines=f.read_text(errors="replace").splitlines()
        except OSError:continue
        for i,line in enumerate(lines,1):
            if any(t in line for t in ("OS(LINUX)","OS(UNIX)","OS(POSIX)","OS(HI5OS)")):
                paths.append(f"{f.relative_to(src)}:{i}:{line.strip()}")
(out/"platform-source-sites.txt").write_text("\n".join(paths)+"\n")
PY
# Compile against the actual patched upstream platform header with a
# freestanding non-Linux target. No host libc or fake Linux OS macros.
cat > "$root/target-check.cpp" <<'CPP'
#define WTF_PLATFORM_GUARD_AGAINST_INDIRECT_INCLUSION 1
#include "PlatformOS.h"
#if !OS(HI5OS) || OS(LINUX) || OS(UNIX)
#error Hi5OS must not inherit Linux or Unix feature assumptions
#endif
extern "C" unsigned hi5_webkit_platform_identity() { return 0x48354f53u; }
CPP
clang++ --target=x86_64-unknown-none-elf -D__hi5os__=1 -ffreestanding -fno-exceptions -fno-rtti -fno-stack-protector -mno-red-zone -I"$src/Source/WTF/wtf" -c "$root/target-check.cpp" -o "$root/target-check.o"
readelf -h -s "$root/target-check.o" > "$out/target-object.txt"
if nm -u "$root/target-check.o" | grep -q .; then echo "Unexpected host import"; exit 1; fi
echo 'PASS: actual upstream OS header recognises freestanding Hi5OS without Linux/Unix' | tee "$out/target-check.txt"
# Build a deliberately smaller SOURCE reference using the official JSCOnly
# port and generic event loop. The host build uses real host libc and ICU;
# it does NOT assert that those services exist in Hi5OS.
cmake -S "$src" -B "$build" -G Ninja \
  -DPORT=JSCOnly -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ \
  -DCMAKE_C_FLAGS_RELEASE="-O1 -DNDEBUG" -DCMAKE_CXX_FLAGS_RELEASE="-O1 -DNDEBUG" \
  -DENABLE_JIT=OFF -DENABLE_DFG_JIT=OFF -DENABLE_FTL_JIT=OFF -DENABLE_C_LOOP=ON \
  -DENABLE_SAMPLING_PROFILER=OFF -DENABLE_WEBASSEMBLY=OFF -DUSE_SYSTEM_MALLOC=ON \
  -DENABLE_JSC_GLIB_API=OFF -DEVENT_LOOP_TYPE=Generic -DENABLE_STATIC_JSC=ON \
  -DENABLE_TOOLS=ON -DUSE_HEADER_MAPS=OFF 2>&1 | tee "$out/configure.log"
cp "$build/CMakeCache.txt" "$out/CMakeCache.txt"
for option in ENABLE_JIT:OFF ENABLE_C_LOOP:ON USE_SYSTEM_MALLOC:ON ENABLE_WEBASSEMBLY:OFF ENABLE_STATIC_JSC:ON; do
  name="${option%:*}"; value="${option#*:}"
  grep -Eq "^${name}:(BOOL|INTERNAL)=${value}$" "$build/CMakeCache.txt"
done
cmake --build "$build" --target jsc --parallel 3 2>&1 | tee "$out/build.log"
jsc="$(find "$build" -type f -name jsc -executable -print -quit)"
test -n "$jsc"
readelf -W -h -d "$jsc" > "$out/host-executable.txt"
ldd "$jsc" | tee "$out/host-dependencies.txt"
! grep -q 'not found' "$out/host-dependencies.txt"
"$jsc" "$(pwd)/fixtures/hi5-source-jsc.js" | tee "$out/host-js-result.txt"
grep -Fx 'HI5_SOURCE_JSC={"sum":42,"caught":7,"regexp":true}' "$out/host-js-result.txt"
printf '%s\n' 'source_jsc_host=PASS' 'native_jsc=NOT_TESTED' 'native_webkit=NOT_TESTED' > "$out/result.txt"
echo 'PASS: source-built JSCOnly executed real JavaScript on Linux; native source port incomplete.'

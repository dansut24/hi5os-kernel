#!/usr/bin/env python3
"""Compile and run the existing pinned QuickJS revision natively on Linux CI.
Host-only evidence; does not link or run the engine in Hi5OS."""
import pathlib,subprocess,os
ROOT=pathlib.Path(__file__).resolve().parents[1]
OUT=ROOT/"target"/"native-quickjs-host";OUT.mkdir(parents=True,exist_ok=True)
PIN="d7215b0ad3fc2c562e8317fd9bca058fd4863804"
src=OUT/"quickjs"
def run(*args,timeout=180):
    subprocess.run(list(map(str,args)),check=True,timeout=timeout)
if not src.exists():
    run("git","init",src)
    run("git","-C",src,"remote","add","origin","https://github.com/quickjs-ng/quickjs.git")
    run("git","-C",src,"fetch","--depth=1","origin",PIN)
    run("git","-C",src,"checkout","--detach","FETCH_HEAD")
assert subprocess.check_output(["git","-C",str(src),"rev-parse","HEAD"],text=True).strip()==PIN
assert not subprocess.check_output(["git","-C",str(src),"status","--porcelain"],text=True).strip()
(OUT/"CMakeLists.txt").write_text("""cmake_minimum_required(VERSION 3.16)
project(Hi5NativeQuickJS C)
set(QJS_ENABLE_INSTALL OFF CACHE BOOL "" FORCE)
set(QJS_BUILD_LIBC OFF CACHE BOOL "" FORCE)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
add_subdirectory(quickjs)
add_executable(hi5_native_js """+str(ROOT/"fixtures"/"native-quickjs-host.c")+""")
target_include_directories(hi5_native_js PRIVATE quickjs)
target_link_libraries(hi5_native_js PRIVATE qjs)
""")
run("cmake","-S",OUT,"-B",OUT/"build","-DCMAKE_BUILD_TYPE=Release")
run("cmake","--build",OUT/"build","--target","hi5_native_js","--parallel","2")
result=subprocess.run([str(OUT/"build"/"hi5_native_js"),str(ROOT/"fixtures"/"js-perf-loop.js")],check=True,timeout=20,capture_output=True,text=True)
print(result.stdout)
(OUT/"qualification.txt").write_text("target=linux-x86_64-host\ncommit="+PIN+"\n"+result.stdout)

# Native port prerequisite: actual unresolved imports of the pinned engine
# archive, subtracting symbols provided by other objects in the same archive.
# Linux host build only; this is an inventory, not a Hi5OS link or port.
archives=list((OUT/"build").rglob("libqjs.a"))
assert len(archives)==1,archives
def symbols(flag):
    raw=subprocess.check_output(["nm","-g",flag,"--format=posix",str(archives[0])],text=True)
    return {line.split()[0] for line in raw.splitlines() if len(line.split())>=2 and len(line.split()[1])==1}
imports=sorted(symbols("--undefined-only")-symbols("--defined-only"))
assert imports,"Unexpected empty native dependency audit"
(OUT/"qualification.txt").open("a").write("\nNative engine external dependency inventory (Linux x86_64 archive; not guest ABI):\n"+"\n".join(imports)+"\n")
print("Native QuickJS external dependency inventory:",len(imports),"symbols")

# Compile the actual Hi5OS freestanding libc, then partially link with all
# objects of the pinned QuickJS archive. This is a real object-level closure
# audit, not a guest executable. Do NOT execute this Linux-built engine.
libc=OUT/"hi5-libc.o"
run("clang","--target=x86_64-unknown-none-elf","-ffreestanding","-fno-builtin",
    "-fno-stack-protector","-fpie","-mno-red-zone","-O2","-c",
    ROOT/"native/browser/libc.c","-o",libc)
partial=OUT/"quickjs-hi5-closure.o"
run("ld.lld","-r","--whole-archive",archives[0],"--no-whole-archive",libc,"-o",partial)
def object_undefined(path):
    raw=subprocess.check_output(["nm","-g","--undefined-only","--format=posix",str(path)],text=True)
    return {line.split()[0] for line in raw.splitlines() if len(line.split())>=2 and len(line.split()[1])==1}
remaining=sorted(object_undefined(partial))
provided=sorted(set(imports)-set(remaining))
assert remaining,"Unexpected complete native link; require a separate reviewed guest gate"
assert len(provided)>0,provided
with (OUT/"qualification.txt").open("a") as report:
    report.write("\nActual Hi5OS libc + pinned engine relocatable link audit (not runnable):\n")
    report.write("Resolved imports:\n"+"\n".join(provided)+"\n")
    report.write("Remaining imports:\n"+"\n".join(remaining)+"\n")
    report.write("Partial object bytes: "+str(partial.stat().st_size)+"\n")
print("Native link audit: resolved",len(provided),"remaining",len(remaining),"imports")

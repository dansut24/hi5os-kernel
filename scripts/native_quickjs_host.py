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

# Build the portable Rust math runtime against the exact already-locked libm
# dependency. No Linux libm link, no guest execution or shipping yet.
# Use a standalone locked project because prepare_wasmi has not run here.
import tomllib
locked=tomllib.loads((ROOT/"Cargo.lock").read_text())["package"]
pin=next(pkg for pkg in locked if pkg["name"]=="libm")
assert pin["version"]=="0.2.16" and pin["checksum"]=="b6d2cec3eae94f9f509c767b45932f1ada8350c4bdb85af2fcab4a3c14807981"
math_dir=OUT/"hi5-math";(math_dir/"src").mkdir(parents=True,exist_ok=True)
(math_dir/"Cargo.toml").write_text("""[package]
name = "hi5_native_math"
version = "0.1.0"
edition = "2021"
[lib]
crate-type = ["staticlib"]
[dependencies]
libm = { version = "=0.2.16", default-features = false }
[profile.release]
panic = "abort"
opt-level = 2
""")
(math_dir/"Cargo.lock").write_text("""version = 4

[[package]]
name = "hi5_native_math"
version = "0.1.0"
dependencies = [
 "libm",
]

[[package]]
name = "libm"
version = "0.2.16"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "b6d2cec3eae94f9f509c767b45932f1ada8350c4bdb85af2fcab4a3c14807981"
""")
unary="acos acosh asin asinh atan atanh cbrt cos cosh exp expm1 log log10 log1p log2 round sin sinh sqrt tan tanh trunc".split()
binary="atan2 fmod hypot pow".split()
math_source="""#![no_std]
use core::panic::PanicInfo;
extern "C" { fn abort() -> !; }
#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! { unsafe { abort() } }
#[no_mangle]
pub extern "C" fn rust_eh_personality() { unsafe { abort() } }
"""
for name in unary:
    math_source+=f'#[no_mangle]\npub extern "C" fn {name}(x:f64)->f64 {{ libm::{name}(x) }}\n'
for name in binary:
    math_source+=f'#[no_mangle]\npub extern "C" fn {name}(x:f64,y:f64)->f64 {{ libm::{name}(x,y) }}\n'
math_source+="""
#[no_mangle]
pub extern "C" fn scalbn(x:f64,n:i32)->f64 { libm::scalbn(x,n) }
#[no_mangle]
pub unsafe extern "C" fn frexp(x:f64,n:*mut i32)->f64 {
    let (f,e)=libm::frexp(x); n.write(e); f
}
#[no_mangle]
pub unsafe extern "C" fn modf(x:f64,n:*mut f64)->f64 {
    let (f,i)=libm::modf(x); n.write(i); f
}
"""
# Additional imports exposed by the actual Clang candidate in Build 316.
# Keep the baseline import audit separate (some were compiler intrinsics in GCC).
candidate_numeric={"abs","ceil","copysign","fabs","floor","lrint"}
math_source+="""
#[no_mangle]
pub extern "C" fn abs(x:i32)->i32 { x.wrapping_abs() }
#[no_mangle]
pub extern "C" fn ceil(x:f64)->f64 { libm::ceil(x) }
#[no_mangle]
pub extern "C" fn floor(x:f64)->f64 { libm::floor(x) }
#[no_mangle]
pub extern "C" fn fabs(x:f64)->f64 { f64::from_bits(x.to_bits() & 0x7fff_ffff_ffff_ffff) }
#[no_mangle]
pub extern "C" fn copysign(x:f64,y:f64)->f64 {
    f64::from_bits((x.to_bits() & 0x7fff_ffff_ffff_ffff) | (y.to_bits() & 0x8000_0000_0000_0000))
}
// x86-64 SysV long is i64. SSE2 conversion respects the current MXCSR
// rounding mode and raises the hardware invalid/inexact exceptions as usual.
#[no_mangle]
pub extern "C" fn lrint(x:f64)->i64 {
    let result:i64;
    unsafe { core::arch::asm!("cvtsd2si {result}, {value}",
        result=out(reg) result, value=in(xmm_reg) x,
        options(nomem,nostack,preserves_flags)); }
    result
}
"""
(math_dir/"src/lib.rs").write_text(math_source)
env=os.environ.copy()
env["RUSTFLAGS"]="-C no-redzone=yes -C relocation-model=pic -C panic=abort"
subprocess.run(["cargo","build","--locked","--release","--target","x86_64-unknown-linux-gnu","--manifest-path",str(math_dir/"Cargo.toml"),"--target-dir",str(math_dir/"target")],env=env,check=True,timeout=180)
math_archive=math_dir/"target/x86_64-unknown-linux-gnu/release/libhi5_native_math.a"
# Independently exercise the C calling convention and numerical edge cases
# on the Linux test host. Do not link -lm; these are the actual Rust exports.
probe=math_dir/"probe.c"
probe.write_text("""
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
int main(void) {
    volatile double zero=0.0, negzero=-0.0, two=2.0, three=3.0, minus=-1.0;
    int e=99; double i=99.0;
    if(sqrt(4.0)!=two || pow(two,three)!=8.0 || fmod(7.0,two)!=1.0) return 1;
    if(!isnan(sqrt(minus)) || !signbit(sqrt(negzero)) || !isinf(log(zero))) return 2;
    if(frexp(8.0,&e)!=0.5 || e!=4 || modf(-3.25,&i)!=-0.25 || i!=-3.0) return 3;
    if(scalbn(0.5,4)!=8.0 || round(-2.5)!=-3.0 || trunc(-2.9)!=-2.0) return 4;
    double s=sin(0.5)-0.479425538604203, a=atan2(1.0,1.0)-0.7853981633974483;
    if(!(s>=-1e-12 && s<=1e-12 && a>=-1e-12 && a<=1e-12)) return 5;
    if(exp(zero)!=1.0 || expm1(zero)!=zero || log(two)<=zero || hypot(three,4.0)!=5.0) return 6;
    if(abs(-42)!=42 || ceil(-2.25)!=-2.0 || floor(-2.25)!=-3.0 || fabs(minus)!=1.0) return 7;
    if(!signbit(ceil(-0.25)) || !signbit(floor(negzero)) || signbit(fabs(negzero))) return 8;
    if(!signbit(copysign(two,negzero)) || copysign(minus,two)!=1.0) return 9;
    if(lrint(2.5)!=2 || lrint(3.5)!=4 || lrint(-2.5)!=-2 || lrint(-3.5)!=-4) return 10;
    puts("PASS: native Rust math C ABI and numeric edge cases (Linux host)");
    puts("PASS: six candidate numeric ABI functions, signed zero and nearest-even rounding");
    return 0;
}
""")
run("clang","-fno-builtin",probe,math_archive,"-o",math_dir/"probe")
run(math_dir/"probe",timeout=10)
# Prove the probe linked our definitions rather than silently using Linux libc.
assert candidate_numeric.issubset(object_defined := {
    line.split()[0] for line in subprocess.check_output(
        ["nm","-g","--defined-only","--format=posix",str(math_dir/"probe")],text=True
    ).splitlines() if len(line.split())>=2
}), sorted(candidate_numeric-object_defined)
math_partial=OUT/"quickjs-hi5-math-closure.o"
run("ld.lld","-r",partial,math_archive,"-o",math_partial)
math_remaining=sorted(object_undefined(math_partial))
expected_math=set(unary+binary+["scalbn","frexp","modf"])
assert expected_math.issubset(set(remaining)),sorted(expected_math-set(remaining))
assert not expected_math.intersection(math_remaining),sorted(expected_math.intersection(math_remaining))
math_resolved=sorted(set(remaining)-set(math_remaining))
with (OUT/"qualification.txt").open("a") as report:
    report.write("\nPinned Rust libm C ABI math qualification: PASS (Linux host; not guest)\n")
    report.write("Newly resolved original imports:\n"+"\n".join(math_resolved)+"\n")
    report.write("Remaining imports after math (including any new toolchain imports):\n"+"\n".join(math_remaining)+"\n")
    report.write("Partial object bytes: "+str(math_partial.stat().st_size)+"\n")
print("Native math link audit: resolved",len(math_resolved),"additional original imports; remaining",len(math_remaining))

# Native single-thread candidate, separate from the hardened Linux baseline.
# Linux headers are used for declarations only. No Linux libc is linked into
# the relocatable candidate. Disable atomics (and hence pthread-backed Atomics).
# No libc OS modules, dynamic loading, or guest execution.
candidate=OUT/"single-thread-candidate"
candidate.mkdir(exist_ok=True)
flags=["clang","--target=x86_64-linux-gnu","-std=gnu11","-D_GNU_SOURCE",
       "-D__STDC_NO_ATOMICS__=1","-DNDEBUG","-U_FORTIFY_SOURCE","-D_FORTIFY_SOURCE=0",
       "-ffreestanding","-fno-builtin","-fno-stack-protector","-fpie",
       "-mno-red-zone","-ffunction-sections","-fdata-sections","-Os"]
# Candidate-only source adaptation: retain upstream's JSON number grammar,
# but use its own already-pinned decimal converter instead of libc strtod.
# Do not mutate the source checkout or bypass upstream syntax validation.
old="    s->token.u.num.val = js_float64(strtod((const char *)p_start, NULL));"
new="""    JSATODTempMem tmp;
    const char *end;
    double number = js_atod((const char *)p_start, &end, 10, 0, &tmp);
    if (end != (const char *)p)
        return json_parse_error(s, p, "Invalid number conversion");
    s->token.u.num.val = js_float64(number);"""
source=(src/"quickjs.c").read_text()
assert source.count(old)==1, "Pinned JSON parser anchor changed"
adapted=candidate/"quickjs.c"
adapted.write_text(source.replace(old,new))
objects=[]
for name in ("quickjs.c","dtoa.c","libregexp.c","libunicode.c"):
    obj=candidate/(name+".o")
    run(*flags,"-I",src,"-c",adapted if name=="quickjs.c" else src/name,"-o",obj)
    objects.append(obj)
# Execute this exact candidate engine on the Linux host, with the host OS
# services only for the reference fixture. Never advertise a guest pass.
candidate_exe=candidate/"candidate-host"
run("clang","-DHI5_SINGLE_THREAD_CANDIDATE","-I",src,ROOT/"fixtures/native-quickjs-host.c",
    *objects,math_archive,"-lm","-o",candidate_exe)
# Verify the same real numeric runtime is used in the candidate executable.
candidate_defs=set(line.split()[0] for line in subprocess.check_output(
    ["nm","-g","--defined-only","--format=posix",str(candidate_exe)],text=True
).splitlines() if len(line.split())>=2)
assert candidate_numeric.issubset(candidate_defs), sorted(candidate_numeric-candidate_defs)
run(candidate_exe,ROOT/"fixtures/js-perf-loop.js",timeout=20)
candidate_partial=candidate/"quickjs-hi5.o"
run("ld.lld","-r",*objects,libc,math_archive,"-o",candidate_partial)
candidate_remaining=sorted(object_undefined(candidate_partial))
assert not any(s.startswith("pthread_") for s in candidate_remaining),candidate_remaining
assert not any(s in ("__stack_chk_fail","__fprintf_chk","__printf_chk","__snprintf_chk","__vsnprintf_chk") for s in candidate_remaining),candidate_remaining
assert not expected_math.intersection(candidate_remaining),candidate_remaining
assert not (candidate_numeric|{"strtod"}).intersection(candidate_remaining),candidate_remaining
# The remaining port surface must stay explicit; no fake clock or stdio shims.
assert set(candidate_remaining).issubset({"abort","clock_gettime","gettimeofday","localtime_r","fprintf","printf","snprintf","vsnprintf","_GLOBAL_OFFSET_TABLE_"}),candidate_remaining
# Record all unresolved symbols, never substitute fake implementations.
with (OUT/"qualification.txt").open("a") as report:
    report.write("\nSingle-thread x86_64 candidate machine code: Linux host fixture PASS\n")
    report.write("No pthread or host fortify imports in candidate closure\n")
    report.write("Six numeric imports closed and candidate JSON parsing uses pinned js_atod\n")
    report.write("Remaining imports (not yet a guest executable):\n"+"\n".join(candidate_remaining)+"\n")
    report.write("Candidate relocatable bytes: "+str(candidate_partial.stat().st_size)+"\n")
print("Native single-thread candidate: remaining",len(candidate_remaining),"imports (not guest)")

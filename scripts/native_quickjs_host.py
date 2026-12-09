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

# Candidate-only freestanding formatter. Compare against libc using a
# renamed reference-test build, then use the exact same source with C ABI names.
formatter=candidate/"hi5-format.c"
formatter.write_text("/* Restricted freestanding formatter for the pinned native QuickJS candidate.\n * Integer, string, char, pointer and percent conversions only.\n * Explicit error for unsupported syntax (no %n, floats or locale).\n * No allocations, streams, files or system calls; max 1 MiB work per call.\n * It is not a general replacement for ISO C printf. */\n#include <stddef.h>\n#include <stdint.h>\n#include <stdarg.h>\n#include <limits.h>\n#define LIMIT 1048576\ntypedef struct {char *dst;size_t cap,n;int bad;} Out;\nstatic void put(Out *o,char c){\n    if(o->n>=LIMIT){o->bad=1;return;}\n    if(o->cap && o->n<o->cap-1)o->dst[o->n]=c;\n    o->n++;\n}\nstatic void fill(Out *o,char c,int n){while(n-->0&&!o->bad)put(o,c);}\nstatic void bytes(Out *o,const char *s,size_t n){for(size_t i=0;i<n&&!o->bad;i++)put(o,s[i]);}\nstatic int digits(const char **p){\n    int n=0;\n    while(**p>='0'&&**p<='9'){\n        if(n>(LIMIT-(**p-'0'))/10)return -1;\n        n=n*10+(*(*p)++-'0');\n    }\n    return n;\n}\nint vsnprintf(char *dst,size_t cap,const char *fmt,va_list args){\n    Out o={dst,cap,0,0};va_list ap;va_copy(ap,args);\n    while(*fmt&&!o.bad){\n        if(*fmt!='%'){put(&o,*fmt++);continue;}\n        fmt++;\n        if(*fmt=='%'){put(&o,*fmt++);continue;}\n        int left=0,plus=0,space=0,zero=0,alt=0;\n        for(;;){\n            if(*fmt=='-')left=1;else if(*fmt=='+')plus=1;else if(*fmt==' ')space=1;\n            else if(*fmt=='0')zero=1;else if(*fmt=='#')alt=1;else break;\n            fmt++;\n        }\n        int width=0,prec=-1,kind=0;\n        if(*fmt=='*'){fmt++;width=va_arg(ap,int);if(width<0){left=1;if(width<-LIMIT){o.bad=1;break;}width=-width;}}\n        else{width=digits(&fmt);if(width<0){o.bad=1;break;}}\n        if(*fmt=='.'){\n            fmt++;if(*fmt=='*'){fmt++;prec=va_arg(ap,int);if(prec<0)prec=-1;}\n            else{prec=digits(&fmt);if(prec<0){o.bad=1;break;}}\n        }\n        if(width>LIMIT||prec>LIMIT){o.bad=1;break;}\n        if(*fmt=='l'){fmt++;kind=1;if(*fmt=='l'){fmt++;kind=2;}}\n        else if(*fmt=='z'){fmt++;kind=3;}\n        else if(*fmt=='h'){fmt++;kind=4;if(*fmt=='h'){fmt++;kind=5;}}\n        else if(*fmt=='j'){fmt++;kind=6;}\n        else if(*fmt=='t'){fmt++;kind=7;}\n        char cv=*fmt;if(!cv){o.bad=1;break;}fmt++;\n        if(cv=='s'||cv=='c'){\n            if(kind){o.bad=1;break;}\n            char ch=0;const char *s;size_t n=0;\n            if(cv=='c'){ch=(char)va_arg(ap,int);s=&ch;n=1;}\n            else{s=va_arg(ap,const char*);if(!s)s=\"(null)\";\n                size_t bound=prec>=0?(size_t)prec:(size_t)LIMIT;\n                while(n<bound&&s[n])n++;\n                if(prec<0&&n==LIMIT){o.bad=1;break;}}\n            int pad=width>(int)n?width-(int)n:0;\n            if(!left)fill(&o,' ',pad);bytes(&o,s,n);if(left)fill(&o,' ',pad);\n            continue;\n        }\n        if(cv=='p'){\n            if(kind){o.bad=1;break;}\n            uintptr_t ptr=(uintptr_t)va_arg(ap,void*);\n            if(!ptr){int pad=width>5?width-5:0;if(!left)fill(&o,' ',pad);bytes(&o,\"(nil)\",5);if(left)fill(&o,' ',pad);continue;}\n            /* pointers are hexadecimal with a 0x prefix */\n            char rev[2*sizeof(uintptr_t)];int n=0;while(ptr){rev[n++]=\"0123456789abcdef\"[ptr&15];ptr>>=4;}\n            int pad=width>n+2?width-n-2:0;\n            if(!left&&!zero)fill(&o,' ',pad);bytes(&o,\"0x\",2);if(!left&&zero)fill(&o,'0',pad);\n            while(n>0)put(&o,rev[--n]);if(left)fill(&o,' ',pad);continue;\n        }\n        if(cv!='d'&&cv!='i'&&cv!='u'&&cv!='x'&&cv!='X'&&cv!='o'){o.bad=1;break;}\n        int sign=(cv=='d'||cv=='i'),neg=0;uint64_t v;\n        if(sign){\n            int64_t x;\n            switch(kind){\n              case 1:x=va_arg(ap,long);break;case 2:x=va_arg(ap,long long);break;\n              case 3:case 7:x=va_arg(ap,ptrdiff_t);break;case 6:x=va_arg(ap,intmax_t);break;\n              case 4:x=(short)va_arg(ap,int);break;case 5:x=(signed char)va_arg(ap,int);break;\n              default:x=va_arg(ap,int);break;\n            }\n            neg=x<0;v=neg?0-(uint64_t)x:(uint64_t)x;\n        }else{\n            switch(kind){\n              case 1:v=va_arg(ap,unsigned long);break;case 2:v=va_arg(ap,unsigned long long);break;\n              case 3:case 7:v=va_arg(ap,size_t);break;case 6:v=va_arg(ap,uintmax_t);break;\n              case 4:v=(unsigned short)va_arg(ap,int);break;case 5:v=(unsigned char)va_arg(ap,int);break;\n              default:v=va_arg(ap,unsigned int);break;\n            }\n        }\n        int radix=(cv=='x'||cv=='X')?16:cv=='o'?8:10;\n        const char *alphabet=cv=='X'?\"0123456789ABCDEF\":\"0123456789abcdef\";\n        char rev[64],prefix[3];int n=0,pn=0;\n        uint64_t original=v;\n        if(v||prec!=0){do{rev[n++]=alphabet[v%(unsigned)radix];v/=(unsigned)radix;}while(v);}\n        if(sign){if(neg)prefix[pn++]='-';else if(plus)prefix[pn++]='+';else if(space)prefix[pn++]=' ';}\n        if(alt&&radix==16&&original){prefix[pn++]='0';prefix[pn++]=cv;}\n        if(alt&&radix==8&&(n==0||rev[n-1]!='0')&&prec<=n)prec=n+1;\n        int zeros=prec>n?prec-n:0;\n        int pad=width>pn+n+zeros?width-pn-n-zeros:0;\n        if(!left&&(!zero||prec>=0))fill(&o,' ',pad);\n        bytes(&o,prefix,(size_t)pn);\n        if(!left&&zero&&prec<0)fill(&o,'0',pad);\n        fill(&o,'0',zeros);while(n>0&&!o.bad)put(&o,rev[--n]);\n        if(left)fill(&o,' ',pad);\n    }\n    va_end(ap);\n    if(cap)dst[o.n<cap?o.n:cap-1]=0;\n    return o.bad?-1:(int)o.n;\n}\nint snprintf(char *dst,size_t cap,const char *fmt,...){\n    va_list ap;va_start(ap,fmt);int n=vsnprintf(dst,cap,fmt,ap);va_end(ap);return n;\n}\n")
formatter_probe=candidate/"format-probe.c"
formatter_probe.write_text("#include <stdio.h>\n#include <stdint.h>\n#include <stddef.h>\n#include <string.h>\n#include <limits.h>\n#include <stdarg.h>\nextern int hi5_snprintf(char*,size_t,const char*,...);\n#define CMP(fmt,...) do { \\\n  for(size_t cap=0;cap<=96;cap++){ \\\n    char a[100],b[100];memset(a,0x5a,sizeof a);memset(b,0x5a,sizeof b); \\\n    int x=snprintf(a,cap,fmt,__VA_ARGS__);int y=hi5_snprintf(b,cap,fmt,__VA_ARGS__); \\\n    if(x!=y||memcmp(a,b,sizeof a)){fprintf(stderr,\"formatter mismatch: %s cap=%zu, lengths %d %d\\n\",fmt,cap,x,y);return 1;} \\\n  } \\\n} while(0)\nint main(void){\n    CMP(\"%s %.*s %.3s %c\", \"Hi5OS\",4,\"Browser\",\"Wednesday\",'Z');\n    CMP(\"%02d %04x %+07d %0*d\",2,0xab,-42,6,-7);\n    CMP(\"%d %ld %lld %zu %td\",INT_MIN,LONG_MIN,LLONG_MIN,SIZE_MAX,(ptrdiff_t)-22);\n    CMP(\"%#x %#08X %#o %u\",0x2aU,0xabU,9U,UINT_MAX);\n    CMP(\"%-12s % 8d %-*.*s\",\"Hi5\",42,12,3,\"Browser\");\n    CMP(\"%.*d %.0u %#.0o\",5,-42,0U,0U);\n    CMP(\"%hhd %hd %hhu %hu\",127,-321,250,65535);\n    CMP(\"%p %14p\",(void*)(uintptr_t)0x1234,(void*)0);\n    CMP(\"%.3s, %02d %.3s %0*d %02d:%02d:%02d GMT\",\"Tue\",8,\"Dec\",4,2026,18,35,22);\n    CMP(\"error %.*s at %d:%d; 100%%\",4,\"token\",2,7);\n    char b[8];int written=123;\n    if(hi5_snprintf(NULL,0,\"%s\",\"hello\")!=5 ||\n       hi5_snprintf(b,sizeof b,\"%n\",&written)!=-1 || written!=123 ||\n       hi5_snprintf(b,sizeof b,\"%f\",1.5)!=-1 ||\n       hi5_snprintf(b,sizeof b,\"%*s\",INT_MIN,\"x\")!=-1 ||\n       hi5_snprintf(b,sizeof b,\"%999999999s\",\"x\")!=-1)return 2;\n    puts(\"PASS: native formatter vs host snprintf, truncation, integer extremes and unsupported specifiers\");\n    return 0;\n}")
renamed=candidate/"format-probe.o"
run(*flags,"-Dsnprintf=hi5_snprintf","-Dvsnprintf=hi5_vsnprintf","-c",formatter,"-o",renamed)
run("clang","-fno-builtin",formatter_probe,renamed,"-o",candidate/"format-probe")
run(candidate/"format-probe",timeout=10)
format_obj=candidate/"hi5-format.o"
run(*flags,"-c",formatter,"-o",format_obj)
assert not object_undefined(format_obj), object_undefined(format_obj)

# Test the exact clock/calendar/exit code from the real native worker libc.
# Only the syscall transport is substituted; the real guest probe exercises op24.
time_source=(ROOT/"native/browser/libc.c").read_text()
begin=time_source.index("/* H5_TIME_ABI_BEGIN")
end=time_source.index("/* H5_TIME_ABI_END */")+len("/* H5_TIME_ABI_END */")
time_obj=candidate/"time-probe.o"
time_c=candidate/"time-probe-lib.c"
time_c.write_text("#include <stddef.h>\n#include <stdint.h>\n#define ERR UINT64_MAX\nextern int *__errno_location(void);\nextern uint64_t hi5_test_call(uint64_t,uint64_t);\n#define h5_call hi5_test_call\n"+time_source[begin:end])
time_probe=candidate/"time-probe.c"
time_probe.write_text("#define _GNU_SOURCE\n#include <stdio.h>\n#include <stdint.h>\n#include <stddef.h>\n#include <stdlib.h>\n#include <errno.h>\n#include <time.h>\n#include <sys/time.h>\n#include <string.h>\n#include <sys/wait.h>\n#include <unistd.h>\nextern int hi5_clock_gettime(int,struct timespec*);\nextern int hi5_gettimeofday(struct timeval*,void*);\nextern struct tm *hi5_localtime_r(const int64_t*,struct tm*);\nextern void hi5_abort(void);\nuint64_t fake_ticks=12345,fake_epoch=1796756400;\nuint64_t hi5_test_call(uint64_t op,uint64_t arg){\n    if(op==1&&arg==134)_exit(134);\n    if(arg)return UINT64_MAX;\n    if(op==8)return fake_ticks;\n    if(op==24)return fake_epoch;\n    return UINT64_MAX;\n}\nint main(void){\n    struct timespec t;struct timeval v;\n    if(hi5_clock_gettime(1,&t)||t.tv_sec!=123||t.tv_nsec!=450000000)return 1;\n    if(hi5_clock_gettime(0,&t)||t.tv_sec!=(int64_t)fake_epoch||t.tv_nsec)return 2;\n    if(hi5_gettimeofday(&v,NULL)||v.tv_sec!=(int64_t)fake_epoch||v.tv_usec)return 3;\n    fake_epoch=UINT64_MAX;errno=0;if(hi5_gettimeofday(&v,NULL)!=-1||errno!=EIO)return 4;\n    errno=0;if(hi5_clock_gettime(99,&t)!=-1||errno!=EINVAL)return 5;\n    int64_t dates[]={-8640000000000LL,-62198755200LL,-2203891200LL,-86401,-1,0,1,951782400,2147483648LL,253402300799LL,8640000000000LL};\n    for(size_t i=0;i<sizeof(dates)/sizeof(dates[0]);i++){\n        struct tm a,b;time_t time=(time_t)dates[i];\n        if(!gmtime_r(&time,&a)||!hi5_localtime_r(&dates[i],&b)||\n            a.tm_sec!=b.tm_sec||a.tm_min!=b.tm_min||a.tm_hour!=b.tm_hour||a.tm_mday!=b.tm_mday||\n            a.tm_mon!=b.tm_mon||a.tm_year!=b.tm_year||a.tm_yday!=b.tm_yday||a.tm_wday!=b.tm_wday||\n            b.tm_isdst||b.tm_gmtoff||strcmp(b.tm_zone,\"UTC\")){\n            fprintf(stderr,\"UTC differential mismatch at index %zu, epoch seconds %lld\\n\",i,(long long)dates[i]);return 6;\n        }\n    }\n    struct tm invalid;int64_t outside=8640000000001LL;\n    errno=0;if(hi5_localtime_r(&outside,&invalid)!=NULL||errno!=EOVERFLOW)return 9;\n    outside=-8640000000001LL;errno=0;if(hi5_localtime_r(&outside,&invalid)!=NULL||errno!=EOVERFLOW)return 10;\n    pid_t pid=fork();if(pid<0)return 7;\n    if(pid==0)hi5_abort();\n    int status;if(waitpid(pid,&status,0)!=pid||!WIFEXITED(status)||WEXITSTATUS(status)!=134)return 8;\n    puts(\"PASS: worker clock ABI, UTC calendar differential and exit dispatch (host broker fixture)\");\n    return 0;\n}")
run(*flags,"-Dclock_gettime=hi5_clock_gettime","-Dgettimeofday=hi5_gettimeofday","-Dlocaltime_r=hi5_localtime_r","-Dabort=hi5_abort","-c",time_c,"-o",time_obj)
run("clang","-fno-builtin",time_probe,time_obj,"-o",candidate/"time-probe")
run(candidate/"time-probe",timeout=10)
candidate_exe=candidate/"candidate-host"
run("clang","-DHI5_SINGLE_THREAD_CANDIDATE","-I",src,ROOT/"fixtures/native-quickjs-host.c",
    *objects,format_obj,math_archive,"-lm","-o",candidate_exe)
# Verify the same real numeric runtime is used in the candidate executable.
candidate_defs=set(line.split()[0] for line in subprocess.check_output(
    ["nm","-g","--defined-only","--format=posix",str(candidate_exe)],text=True
).splitlines() if len(line.split())>=2)
assert (candidate_numeric|{"snprintf","vsnprintf"}).issubset(candidate_defs), sorted((candidate_numeric|{"snprintf","vsnprintf"})-candidate_defs)
run(candidate_exe,ROOT/"fixtures/js-perf-loop.js",timeout=20)
candidate_partial=candidate/"quickjs-hi5.o"
run("ld.lld","-r",*objects,libc,format_obj,math_archive,"-o",candidate_partial)
candidate_remaining=sorted(object_undefined(candidate_partial))
assert not any(s.startswith("pthread_") for s in candidate_remaining),candidate_remaining
assert not any(s in ("__stack_chk_fail","__fprintf_chk","__printf_chk","__snprintf_chk","__vsnprintf_chk") for s in candidate_remaining),candidate_remaining
assert not expected_math.intersection(candidate_remaining),candidate_remaining
assert not (candidate_numeric|{"strtod"}).intersection(candidate_remaining),candidate_remaining
# The remaining port surface must stay explicit; no fake clock or stdio shims.
assert set(candidate_remaining)=={"fprintf","printf"},candidate_remaining
# Record all unresolved symbols, never substitute fake implementations.
with (OUT/"qualification.txt").open("a") as report:
    report.write("\nSingle-thread x86_64 candidate machine code: Linux host fixture PASS\n")
    report.write("No pthread or host fortify imports in candidate closure\n")
    report.write("Six numeric imports closed and candidate JSON parsing uses pinned js_atod\n")
    report.write("Candidate bounded snprintf/vsnprintf closure and host differential fixtures PASS\n")
    report.write("Actual worker time/UTC/abort C ABI linked; differential host broker tests PASS\n")
    report.write("Remaining imports (not yet a guest executable):\n"+"\n".join(candidate_remaining)+"\n")
    report.write("Candidate relocatable bytes: "+str(candidate_partial.stat().st_size)+"\n")
print("Native single-thread candidate: remaining",len(candidate_remaining),"imports (not guest)")


# Build 321: guest-specific port, separate from unchanged host reference.
guest=candidate/"guest"
guest.mkdir(exist_ok=True)
source=adapted.read_text()
# Remove only host FILE-based memory printing; structured memory usage remains.
a="void JS_DumpMemoryUsage(FILE *fp, const JSMemoryUsage *s, JSRuntime *rt)"
b="JSValue JS_GetGlobalObject(JSContext *ctx)"
assert source.count(a)==1 and source.count(b)==1
i=source.index(a);j=source.index(b,i)
assert "fprintf(fp," in source[i:j] and source[i:j].rstrip().endswith("}")
guest_c=guest/"quickjs.c"
guest_c.write_text(source[:i]+source[j:])
guest_objects=[]
for name in ("quickjs.c","dtoa.c","libregexp.c","libunicode.c"):
    obj=guest/(name+".o")
    run(*flags,"-Dprintf=hi5_diag_printf","-I",src,"-c",
        guest_c if name=="quickjs.c" else src/name,"-o",obj)
    guest_objects.append(obj)
diag=guest/"diagnostic.c"
diag.write_text(r"""
#include <stddef.h>
#include <stdarg.h>
extern int vsnprintf(char *,size_t,const char *,va_list);
/* Private last diagnostic, not a host stream. No I/O or IPC authority. */
static char diagnostic[1024];
const char *hi5_diag_last(void){return diagnostic;}
int hi5_diag_printf(const char *fmt,...){
    va_list ap;va_start(ap,fmt);
    int n=vsnprintf(diagnostic,sizeof diagnostic,fmt,ap);va_end(ap);
    if(n<0||(size_t)n>=sizeof diagnostic){diagnostic[0]=0;return -1;}
    return n;
}
""")
diag_obj=guest/"diagnostic.o"
run(*flags,"-c",diag,"-o",diag_obj)
guest_objects.append(diag_obj)
test=guest/"diagnostic-test.c"
test.write_text(r"""
#include <string.h>
extern int hi5_diag_printf(const char *,...);
extern const char *hi5_diag_last(void);
int main(void){
    if(hi5_diag_printf("native %d %s",42,"Hi5")!=13||
       strcmp(hi5_diag_last(),"native 42 Hi5"))return 1;
    if(hi5_diag_printf("%2048s","x")!=-1||*hi5_diag_last())return 2;
    int n=42;
    if(hi5_diag_printf("%n",&n)!=-1||n!=42||*hi5_diag_last())return 3;
    return 0;
}
""")
run("clang","-fno-builtin",test,diag_obj,format_obj,"-o",guest/"diagnostic-test")
run(guest/"diagnostic-test",timeout=10)
# Run the adapted engine on Linux only; this still uses host allocation/time.
host=guest/"guest-adapted-host"
run("clang","-DHI5_SINGLE_THREAD_CANDIDATE","-I",src,
    ROOT/"fixtures/native-quickjs-host.c",*guest_objects,format_obj,math_archive,"-lm","-o",host)
run(host,ROOT/"fixtures/js-perf-loop.js",timeout=20)
guest_partial=guest/"closure.o"
run("ld.lld","-r",*guest_objects,libc,format_obj,math_archive,"-o",guest_partial)
guest_remaining=sorted(object_undefined(guest_partial))
assert not guest_remaining,guest_remaining

# Static guest entry. The OS boot test embeds this exact ELF; host CI never executes it.
entry=guest/"entry.c"
entry.write_text(r"""
#include "quickjs.h"
#include <stdint.h>
#include <stddef.h>
 #include <string.h>
#include <stdlib.h>
extern uint64_t hi5_monotonic_ns(void);
extern int hi5_diag_printf(const char *,...);
extern const char *hi5_diag_last(void);
struct hi5_timespec {int64_t sec,nsec;};
extern int clock_gettime(int,struct hi5_timespec *);
__attribute__((section(".data.marker"),used)) static volatile uint64_t marker=0x12345678ULL;
static int interrupt(JSContext *ctx,void *p){
    (void)ctx;return hi5_monotonic_ns()>=*(uint64_t*)p;
}
static int evaluate(JSContext *ctx,const char *source,int expected){
    JSValue v=JS_Eval(ctx,source,strlen(source),"hi5-guest.js",JS_EVAL_TYPE_GLOBAL);
    int32_t n=0;
    int ok=!JS_IsException(v)&&JS_ToInt32(ctx,&n,v)==0&&n==expected;
    JS_FreeValue(ctx,v);return ok;
}
static uint64_t guest_call(uint64_t op,uint64_t arg){
    register uint64_t a __asm__("rax")=op;
    register uint64_t c __asm__("rcx")=arg;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c)::"memory","cc");return a;
}
static int probe(void){
    if(guest_call(4,100)!=UINT64_MAX||guest_call(7,1)!=UINT64_MAX||
       guest_call(14,0)!=UINT64_MAX||guest_call(19,0)!=UINT64_MAX||
       guest_call(23,0)!=UINT64_MAX)return 18;
    struct hi5_timespec wall;
    if(marker!=0x12345678ULL||clock_gettime(0,&wall)!=0)return 10;
    if(hi5_diag_printf("Hi5 %d",42)!=6||strcmp(hi5_diag_last(),"Hi5 42"))return 11;
    JSRuntime *rt=JS_NewRuntime();if(!rt)return 12;
    JS_SetMemoryLimit(rt,4*1024*1024);
    JS_SetMaxStackSize(rt,64*1024);
    uint64_t deadline=hi5_monotonic_ns()+3000000000ULL;
    JS_SetInterruptHandler(rt,interrupt,&deadline);
    JSContext *ctx=JS_NewContext(rt);if(!ctx){JS_FreeRuntime(rt);return 13;}
    int status=0;
    if(!evaluate(ctx,"JSON.parse('42')",42))status=14;
    else if(!evaluate(ctx,"let total=0;Promise.resolve().then(()=>{total=42});0",0))status=15;
    else {
        int jobs=0;JSContext *job_ctx=NULL;
        while(JS_IsJobPending(rt)){
            if(++jobs>16||JS_ExecutePendingJob(rt,&job_ctx)<=0){status=16;break;}
        }
        if(!status&&!evaluate(ctx,"total",42))status=17;
    }
    if(!status&&!evaluate(ctx,"Math.hypot(3,4)+new Uint8Array([37])[0]",42))status=19;
    if(!status){
        const char *src="new Uint8Array(8388608)";
        JSValue v=JS_Eval(ctx,src,strlen(src),"hi5-guest.js",JS_EVAL_TYPE_GLOBAL);
        if(!JS_IsException(v))status=20;
        JS_FreeValue(ctx,v);
        if(!status){v=JS_GetException(ctx);JS_FreeValue(ctx,v);}
    }
    if(!status){
        deadline=hi5_monotonic_ns()+100000000ULL;
        const char *src="while(true){}";
        JSValue v=JS_Eval(ctx,src,strlen(src),"hi5-guest.js",JS_EVAL_TYPE_GLOBAL);
        if(!JS_IsException(v))status=21;
        JS_FreeValue(ctx,v);
        if(!status){v=JS_GetException(ctx);JS_FreeValue(ctx,v);}
        deadline=hi5_monotonic_ns()+3000000000ULL;
        if(!status&&!evaluate(ctx,"6*7",42))status=22;
    }
    JS_FreeContext(ctx);JS_FreeRuntime(rt);return status;
}

/* Live document RPC: one request/reply at a time, no guest pointers. */
extern void hi5_libc_browser_region_minimum(size_t);
extern void hi5_libc_browser_large_heap(void);
static uint64_t transfer(uint64_t op,uint64_t off,uint64_t len){
    register uint64_t a __asm__("rax")=op;
    register uint64_t c __asm__("rcx")=off;
    register uint64_t d __asm__("rdx")=len;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c),"+d"(d)::"memory","cc");return a;
}
static uint32_t get32(const unsigned char *p){
    return (uint32_t)p[0]|((uint32_t)p[1]<<8)|((uint32_t)p[2]<<16)|((uint32_t)p[3]<<24);
}
static void put32(unsigned char *p,uint32_t v){for(unsigned i=0;i<4;i++)p[i]=(unsigned char)(v>>(i*8));}
/* Bound and hex-encode at the broker; exception text never becomes a log marker. */
static size_t value_text(JSContext *ctx,JSValueConst e,unsigned char *out){
    size_t len=0;const char *s=JS_ToCStringLen(ctx,&len,e);
    if(s){if(len>160)len=160;memcpy(out,s,len);JS_FreeCString(ctx,s);}
    else{JSValue secondary=JS_GetException(ctx);JS_FreeValue(ctx,secondary);len=0;}
    return len;
}
static size_t exception_text(JSContext *ctx,unsigned char *out){JSValue e=JS_GetException(ctx);size_t n=value_text(ctx,e,out);JS_FreeValue(ctx,e);return n;}
static size_t literal_error(unsigned char *out,const char *msg){size_t n=strlen(msg);if(n>160)n=160;memcpy(out,msg,n);return n;}
#define WIRE (1024U*1024U)
#define SOURCE (2U*1024U*1024U)
#define MODULE_NAME 2080U
#define MODULE_COUNT 128U
/* Private preloaded registry. No guest network requests, no filesystem.
 * Allocation is independently bounded and also subject to kernel map caps. */
typedef struct {char *name;char *source;size_t len;} ModuleSource;
typedef struct {ModuleSource items[MODULE_COUNT];size_t count,bytes,cap;unsigned char *pool;size_t pool_used,pool_cap;} ModuleRegistry;
static ModuleRegistry modules;
static ModuleSource *module_find(const char *name){
    for(size_t i=0;i<modules.count;i++)if(!strcmp(modules.items[i].name,name))return &modules.items[i];
    return NULL;
}
static int starts(const char *s,const char *p){return !strncmp(s,p,strlen(p));}
static int absolute_name(const char *s){return starts(s,"https://")||starts(s,"http://");}
static char *registered_name(JSContext *ctx,const char *name){
    if(!module_find(name)){JS_ThrowReferenceError(ctx,"Module not preloaded");return NULL;}
    size_t n=strlen(name);char *out=js_malloc(ctx,n+1);if(out)memcpy(out,name,n+1);return out;
}
static char *normalize_module(JSContext *ctx,const char *base,const char *name,void *opaque){
    (void)opaque;
    if(absolute_name(name))return registered_name(ctx,name);
    if(!absolute_name(base)||!(starts(name,"./")||starts(name,"../")||name[0]=='/')||starts(name,"//")){
        JS_ThrowReferenceError(ctx,"Unsupported module specifier");return NULL;
    }
    size_t bn=strlen(base),nn=strlen(name);if(bn>MODULE_NAME||nn>MODULE_NAME){JS_ThrowReferenceError(ctx,"Module URL limit");return NULL;}
    size_t root=starts(base,"https://")?8:7;
    while(root<bn&&base[root]!='/'&&base[root]!='?'&&base[root]!='#')root++;
    size_t end=root;
    if(name[0]!='/'){
        size_t stop=root;while(stop<bn&&base[stop]!='?'&&base[stop]!='#')stop++;
        for(size_t i=root;i<stop;i++)if(base[i]=='/')end=i+1;
    }
    char path[2*MODULE_NAME+2];size_t pn=0;
    if(end>root){pn=end-root;memcpy(path,base+root,pn);}
    memcpy(path+pn,name,nn+1);pn+=nn;
    char result[MODULE_NAME+1];memcpy(result,base,root);size_t out=root;
    for(size_t at=0;at<pn;){
        size_t start=at;while(at<pn&&path[at]!='/')at++;size_t n=at-start;at++;
        if(!n||(n==1&&path[start]=='.'))continue;
        if(n==2&&path[start]=='.'&&path[start+1]=='.'){while(out>root&&result[out-1]!='/')out--;if(out>root)out--;continue;}
        if(out+1+n>MODULE_NAME){JS_ThrowReferenceError(ctx,"Module URL limit");return NULL;}
        result[out++]='/';memcpy(result+out,path+start,n);out+=n;
    }
    result[out]=0;return registered_name(ctx,result);
}
static JSModuleDef *load_module(JSContext *ctx,const char *name,void *opaque){
    (void)opaque;ModuleSource *m=module_find(name);
    if(!m){JS_ThrowReferenceError(ctx,"Module not preloaded");return NULL;}
    JSValue v=JS_Eval(ctx,m->source,m->len,name,JS_EVAL_TYPE_MODULE|JS_EVAL_FLAG_COMPILE_ONLY);
    if(JS_IsException(v))return NULL;
    JSModuleDef *def=JS_VALUE_GET_PTR(v);JS_FreeValue(ctx,v);return def;
}
static int register_module(const unsigned char *data,size_t count){
    if(count<5)return 0;
    size_t n=get32(data),len=count-4;if(!n||n>MODULE_NAME||n>=len)return 0;
    len-=n;const unsigned char *name=data+4,*src=name+n;
    char key[MODULE_NAME+1];for(size_t i=0;i<n;i++){if(name[i]<=32||name[i]>=127||name[i]=='"'||name[i]=='\''||name[i]=='\\')return 0;key[i]=(char)name[i];}key[n]=0;
    if(!absolute_name(key))return 0;
    if(module_find(key))return 1;
    if(modules.count>=MODULE_COUNT||len>modules.cap-modules.bytes||len>SOURCE)return 0;
    char *k,*s;
    if(modules.pool){size_t need=n+1+len+1;if(need>modules.pool_cap-modules.pool_used)return 0;k=(char*)modules.pool+modules.pool_used;s=k+n+1;modules.pool_used+=need;}
    else{k=malloc(n+1);s=malloc(len+1);if(!k||!s){free(k);free(s);return 0;}}
    memcpy(k,key,n+1);memcpy(s,src,len);s[len]=0;
    modules.items[modules.count++]=(ModuleSource){k,s,len};modules.bytes+=len;return 1;
}
static int live_session(size_t budget){
    if(budget!=4U*1024*1024&&budget!=8U*1024*1024&&budget!=12U*1024*1024&&budget!=16U*1024*1024&&budget!=24U*1024*1024&&budget!=48U*1024*1024)return 30;
    struct hi5_timespec wall;if(clock_gettime(0,&wall)!=0)return 31;
    if(budget>=12U*1024*1024){hi5_libc_browser_region_minimum(budget>=24U*1024*1024?8U*1024*1024:4U*1024*1024);hi5_libc_browser_large_heap();}else hi5_libc_browser_region_minimum(budget/2);
    uint64_t addr=guest_call(12,budget>=16U*1024*1024?2048:769);
    if(addr!=0x100200000ULL)return 32;
    unsigned char *p=(unsigned char*)(uintptr_t)addr,*staged=p+WIRE;
    JSRuntime *rt=JS_NewRuntime();if(!rt)return 33;
    JS_SetMemoryLimit(rt,budget);JS_SetMaxStackSize(rt,768*1024);
    uint64_t deadline=UINT64_MAX;JS_SetInterruptHandler(rt,interrupt,&deadline);
    JSContext *ctx=JS_NewContext(rt);if(!ctx){JS_FreeRuntime(rt);return 34;}
    modules.cap=budget>=16U*1024*1024?4U*1024*1024:2U*1024*1024;
    if(budget>=16U*1024*1024){modules.pool=p+WIRE+SOURCE+4096;modules.pool_cap=8U*1024*1024-WIRE-SOURCE-4096;}
    JS_SetModuleLoaderFunc(rt,normalize_module,load_module,NULL);
    uint32_t last=0;size_t staged_len=0;int code=35;JSValue module_pending=JS_UNDEFINED;int module_active=0;
    for(;;){
        uint64_t n=guest_call(14,0);
        if(n==UINT64_MAX){guest_call(3,1);continue;}
        if(n<20||n>WIRE||transfer(15,0,n)!=n)break;
        uint32_t id=get32(p+8),len=get32(p+12),ms=get32(p+16);
        unsigned op=p[5],status=0;size_t written=0;
        if(memcmp(p,"H5Q1",4)||p[4]!=1||p[6]||p[7]||!id||id<=last||n!=20ULL+len||ms<10||ms>30000)break;
        last=id;deadline=hi5_monotonic_ns()+(uint64_t)ms*1000000ULL;
        if(op==0){if(len||staged_len)status=3;}
        else if(op==4){
            if(!len||len>SOURCE-staged_len)status=3;
            else{memcpy(staged+staged_len,p+20,len);staged_len+=len;}
        }else if(op==8||op==9){
            const unsigned char *data=op==9?staged:p+20;size_t count=op==9?staged_len:len;
            if((op==9&&len)||(op==8&&staged_len)||!register_module(data,count)){status=1;written=literal_error(p+16,"Module registry rejected: source, name or capacity limit");}
            staged_len=0;
        }else if(op==12){
            if(!len||len>MODULE_NAME||staged_len||module_active)status=3;
            else{
                char name[MODULE_NAME+1];memcpy(name,p+20,len);name[len]=0;
                if(!module_find(name)){status=1;written=literal_error(p+16,"Module not preloaded");}
                else{
                    module_pending=JS_LoadModule(ctx,"hi5web",name,JS_UNDEFINED);
                    if(JS_IsException(module_pending)){written=exception_text(ctx,p+16);status=1;module_pending=JS_UNDEFINED;}
                    else module_active=1;
                }
            }
        }else if(op==13){
            if(len||staged_len||!module_active||JS_IsJobPending(rt))status=3;
            else{
                int state=JS_PromiseState(ctx,module_pending);
                if(state!=JS_PROMISE_FULFILLED){status=1;if(state==JS_PROMISE_REJECTED){JSValue reason=JS_PromiseResult(ctx,module_pending);written=value_text(ctx,reason,p+16);JS_FreeValue(ctx,reason);}else written=literal_error(p+16,"Module awaits unsupported asynchronous dependency");}
                JS_FreeValue(ctx,module_pending);module_pending=JS_UNDEFINED;module_active=0;
            }
        }else if(op==10){
            if(!len||len>MODULE_NAME||staged_len)status=3;
            else{
                char name[MODULE_NAME+1];memcpy(name,p+20,len);name[len]=0;
                if(!module_find(name)){status=1;written=literal_error(p+16,"Module not preloaded");}
                else{
                    JSValue v=JS_LoadModule(ctx,"hi5web",name,JS_UNDEFINED);
                    if(JS_IsException(v)){written=exception_text(ctx,p+16);status=1;}
                    else{
                        unsigned jobs=0;JSContext *job_ctx=NULL;
                        while(JS_IsJobPending(rt)&&jobs<256&&hi5_monotonic_ns()<deadline){
                            jobs++;if(JS_ExecutePendingJob(rt,&job_ctx)<0){
                                if(job_ctx)written=exception_text(job_ctx,p+16);status=1;break;
                            }
                        }
                        if(!status&&JS_IsJobPending(rt))status=5;
                        else if(!status&&JS_PromiseState(ctx,v)!=JS_PROMISE_FULFILLED){status=1;if(JS_PromiseState(ctx,v)==JS_PROMISE_REJECTED){JSValue reason=JS_PromiseResult(ctx,v);written=value_text(ctx,reason,p+16);JS_FreeValue(ctx,reason);}else{written=literal_error(p+16,"Module did not settle within synchronous job checkpoint");}}
                    }
                    JS_FreeValue(ctx,v);
                }
            }
        }else if(op==1||op==2||op==6||op==7){
            const unsigned char *source=p+20;size_t count=len;
            if(op>=6){if(len||!staged_len)status=3;source=staged;count=staged_len;}
            else if(staged_len)status=3;
            if(!status){
                ((unsigned char*)source)[count]=0;
                JSValue v=JS_Eval(ctx,(const char*)source,count,"hi5web",JS_EVAL_TYPE_GLOBAL);
                if(JS_IsException(v)){written=exception_text(ctx,p+16);status=1;}
                else if(op==2||op==7){
                    size_t size=0;const char *str=JS_ToCStringLen(ctx,&size,v);
                    if(!str){written=exception_text(ctx,p+16);status=1;}
                    else{if(size>WIRE-16)status=4;else{memcpy(p+16,str,size);written=size;}JS_FreeCString(ctx,str);}
                }
                JS_FreeValue(ctx,v);
            }
            staged_len=0;
        }else if(op==3||op==11){
            uint32_t limit=op==11&&len==4?get32(p+20):256U;
            if(staged_len||(op==3&&len)||(op==11&&(len!=4||limit<32||limit>256)))status=3;
            else{
                uint32_t errors=0;unsigned jobs=0;JSContext *job_ctx=NULL;
                uint64_t soft=hi5_monotonic_ns()+40000000ULL;
                while(JS_IsJobPending(rt)&&jobs<limit){
                    // The guest clock is a syscall. Check every 8 completed
                    // jobs instead of twice per job; QuickJS's interrupt hook
                    // still enforces the hard deadline within executing JS.
                    if((jobs&7U)==0){
                        uint64_t now=hi5_monotonic_ns();
                        if(now>=deadline||(op==11&&jobs&&now>=soft))break;
                    }
                    jobs++;
                    if(JS_ExecutePendingJob(rt,&job_ctx)<0){
                        if(!job_ctx){status=3;break;}
                        JSValue e=JS_GetException(job_ctx);JS_FreeValue(job_ctx,e);errors++;
                    }
                }
                if(!status&&op==3&&JS_IsJobPending(rt))status=5;
                if(!status){put32(p+16,errors);written=4;if(op==11){put32(p+20,jobs);put32(p+24,JS_IsJobPending(rt)?1:0);written=12;}}
            }
        }else status=3;
        if(hi5_monotonic_ns()>=deadline)status=2;
        if(status!=0&&status!=1)written=0;
        memcpy(p,"H5QR",4);p[4]=1;p[5]=(unsigned char)status;p[6]=p[7]=0;
        put32(p+8,id);put32(p+12,(uint32_t)written);
        if(transfer(16,0,16+written)!=16+written)break;
        if(status>=2)break;
    }
    if(module_active)JS_FreeValue(ctx,module_pending);JS_FreeContext(ctx);JS_FreeRuntime(rt);if(!modules.pool)for(size_t i=0;i<modules.count;i++){free(modules.items[i].name);free(modules.items[i].source);}guest_call(13,addr);return code;
}
__attribute__((section(".text.entry"),noreturn,used,force_align_arg_pointer))
void hi5_entry(uint64_t mode){
    uint64_t code=(uint64_t)(mode?live_session((size_t)mode):probe());
    register uint64_t a __asm__("rax")=1;
    register uint64_t c __asm__("rcx")=code;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c)::"memory","cc");
    __asm__ volatile("ud2");__builtin_unreachable();
}
""")
entry_obj=guest/"entry.o"
run(*flags,"-I",src,"-c",entry,"-o",entry_obj)
linker=guest/"guest.ld"
linker.write_text("""
ENTRY(hi5_entry)
PHDRS { text PT_LOAD FLAGS(5); data PT_LOAD FLAGS(6); }
SECTIONS {
 . = 0x100000000;
 .text : { KEEP(*(.text.entry)) *(.text*) *(.ltext*) *(.rodata*) *(.lrodata*) *(.gcc_except_table*) } :text
 ASSERT(. <= 0x100180000, "guest text exceeds worker RX capacity")
 . = 0x100180000;
 .data : { KEEP(*(.data.marker)) *(.data*) *(.ldata*) *(.got*) *(.sdata*) } :data
 .bss : { *(.bss*) *(.lbss*) *(.sbss*) *(COMMON) } :data
 ASSERT(. <= 0x1001c0000, "guest data exceeds worker RW capacity")
 /DISCARD/ : { *(.eh_frame*) *(.comment*) *(.note*) }
}
""")
elf=guest/"quickjs-worker.elf"
run("ld.lld","--gc-sections","--no-undefined","--fatal-warnings","-z","max-page-size=4096",
    "-T",linker,entry_obj,*guest_objects,libc,format_obj,math_archive,"-o",elf)
assert not object_undefined(elf),object_undefined(elf)
# Validate actual binary independently against existing worker loader bounds.
import struct,hashlib
blob=elf.read_bytes()
assert len(blob)<=2*1024*1024 and blob[:7]==b"\x7fELF\x02\x01\x01"
h=struct.unpack_from("<16sHHIQQQIHHHHHH",blob)
assert h[1:4]==(2,62,1) and h[4]==0x100000000 and h[8:11]==(64,56,2)
ph=[struct.unpack_from("<IIQQQQQQ",blob,h[5]+i*56) for i in range(2)]
for p,flags_,addr,cap in zip(ph,(5,6),(0x100000000,0x100180000),(1536*1024,256*1024)):
    typ,fl,off,va,pa,fs,ms,align=p
    assert (typ,fl,va,align)==(1,flags_,addr,4096)
    assert off%4096==0 and 0<fs<=ms<=cap and off+fs<=len(blob)
assert struct.unpack_from("<Q",blob,ph[1][2])[0]==0x12345678
assert h[11]==64 and h[12]>0 and h[6]+h[11]*h[12]<=len(blob)
for i in range(h[12]):
    name,typ,fl,addr,off,size,link,info,align,entsize=struct.unpack_from("<IIQQQQIIQQ",blob,h[6]+i*64)
    assert typ not in (4,6,9)
    if fl&2 and size:
        assert fl&5!=5
        owners=[p for p in ph if p[3]<=addr and addr+size<=p[3]+p[6]]
        assert len(owners)==1
        assert not(fl&1) or owners[0][1]==6
        assert not(fl&4) or owners[0][1]==5
with (OUT/"qualification.txt").open("a") as report:
    report.write("\nBuild 321 guest-specific static link: PASS (not executed in Hi5OS)\n")
    report.write("Guest-adapted host engine and bounded private diagnostics: PASS\n")
    report.write("Guest unresolved imports: 0; no dynamic loader, relocation sections or W+X\n")
    report.write(f"Static worker ELF bytes={len(blob)} RX={ph[0][6]} RW={ph[1][6]} sha256={hashlib.sha256(blob).hexdigest()}\n")
    report.write("Guest execution is qualified separately by the mandatory VM boot marker, never by this host report. Live browser IPC is qualified by separate mandatory guest and browser tests.\n")
print("PASS: static guest QuickJS ELF link and existing worker layout; guest execution NOT TESTED")

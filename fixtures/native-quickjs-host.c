/* Host-only native QuickJS-NG qualification. No std/os modules registered.
 * Only deterministic fixtures; no network or website content. */
#include "quickjs.h"
#include <stdio.h>
#include <stdint.h>
#include <time.h>
#include <string.h>
#include <stdlib.h>
static uint64_t now_ms(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return (uint64_t)t.tv_sec*1000+t.tv_nsec/1000000;}
static int interrupt(JSContext *ctx,void *opaque){(void)ctx;return now_ms()>=*(uint64_t*)opaque;}
static JSValue run(JSContext *ctx,const char *s){return JS_Eval(ctx,s,strlen(s),"hi5-fixture.js",JS_EVAL_TYPE_GLOBAL);}
static int result(JSContext *ctx,const char *s,int expected){JSValue v=run(ctx,s);int32_t n=0;int ok=!JS_IsException(v)&&JS_ToInt32(ctx,&n,v)==0&&n==expected;JS_FreeValue(ctx,v);return ok;}
int main(int argc,char **argv){
    JSRuntime *rt=JS_NewRuntime();if(!rt)return 1;
    JS_SetMemoryLimit(rt,64*1024*1024);JS_SetMaxStackSize(rt,512*1024);
    uint64_t deadline=now_ms()+10000;JS_SetInterruptHandler(rt,interrupt,&deadline);
    JSContext *ctx=JS_NewContext(rt);if(!ctx)return 2;
    if(!result(ctx,"let a=new Uint8Array(32*1024*1024);a[0]=17;a[a.length-1]=25;a[0]+a[a.length-1]",42))return 3;
    uint64_t start=now_ms();JSValue v=run(ctx,"let total=0;let p=Promise.resolve();for(let i=0;i<128;i++)p=p.then(()=>{total++});p=p.then(()=>{for(let i=0;i<1000000;i++)total+=i%2})");
    if(JS_IsException(v))return 4;JS_FreeValue(ctx,v);
    int jobs=0;JSContext *job_ctx=NULL;
    while(JS_IsJobPending(rt)){if(++jobs>512||JS_ExecutePendingJob(rt,&job_ctx)<=0)return 5;}
    if(!result(ctx,"total",500128))return 6;
    printf("PASS: native Promise chain and million-iteration job, jobs=%d elapsed_ms=%llu\n",jobs,(unsigned long long)(now_ms()-start));
    v=run(ctx,"new Uint8Array(128*1024*1024)");if(!JS_IsException(v))return 7;JS_FreeValue(ctx,v);v=JS_GetException(ctx);JS_FreeValue(ctx,v);
    puts("PASS: native allocation limit rejected oversized buffer");
    deadline=now_ms()+100;v=run(ctx,"while(true){}");if(!JS_IsException(v))return 8;JS_FreeValue(ctx,v);v=JS_GetException(ctx);JS_FreeValue(ctx,v);
    deadline=now_ms()+10000;if(!result(ctx,"6*7",42))return 9;
    puts("PASS: native execution interruption and subsequent recovery");
    if(argc!=2)return 10;
    FILE *fixture=fopen(argv[1],"rb");if(!fixture)return 11;
    char source[1024];size_t size=fread(source,1,sizeof(source)-1,fixture);
    if(ferror(fixture)||!feof(fixture)||!size){fclose(fixture);return 12;}
    fclose(fixture);source[size]=0;
    deadline=now_ms()+10000;
    uint64_t begin=now_ms();
    if(!result(ctx,source,499500))return 13;
    printf("PASS: shared numeric loop, native Linux QuickJS elapsed_ms=%llu (not guest)\n",(unsigned long long)(now_ms()-begin));
#ifdef HI5_SINGLE_THREAD_CANDIDATE
    if(!result(ctx,"typeof Atomics==='undefined'?1:0",1))return 14;
    if(!result(ctx,"JSON.parse('{\"a\":42,\"b\":-1.25e2}').a",42))return 15;
    if(!result(ctx,"JSON.parse('-1.25e2')",-125))return 16;
    if(!result(ctx,"(()=>{let cases=['-0','0','-0.0','1e309','-1e-400','5e-324','2.2250738585072014e-308','9007199254740993','0.10000000000000001','-123456789.987654321e-12'];return cases.every(s=>Object.is(JSON.parse(s),Number(s)))?42:0})()",42))return 23;
    if(!result(ctx,"(()=>{for(const s of ['01','1.','1e','1e+','0x10','NaN','Infinity']){try{JSON.parse(s);return 0}catch(e){if(!(e instanceof SyntaxError))return 0}}return 42})()",42))return 24;
    if(!result(ctx,"JSON.parse('[1.25,-0,42]').length",3))return 25;
    puts("PASS: JSON decimal rounding, signed zero, overflow, subnormal and invalid syntax");
    if(!result(ctx,"new Date(Date.UTC(2026,11,8,18,35,22)).toISOString()==='2026-12-08T18:35:22.000Z'?42:0",42))return 26;
    if(!result(ctx,"new Date(-62198755200000).toISOString()==='-000001-01-01T00:00:00.000Z'?42:0",42))return 27;
    if(!result(ctx,"(()=>{try{h5_missing_variable}catch(e){return e instanceof ReferenceError&&e.message.includes('h5_missing_variable')&&e.stack.includes('hi5-fixture.js')?42:0}return 0})()",42))return 28;
    if(!result(ctx,"JSON.stringify('\\u0001')==='\"\\\\u0001\"'?42:0",42))return 29;
    puts("PASS: candidate formatter date ISO strings, reference errors, stack traces and JSON escaping");
    if(!result(ctx,"new Uint8ClampedArray([2.5,3.5])[0]+new Uint8ClampedArray([2.5,3.5])[1]",6))return 17;
    if(!result(ctx,"/Hi5[A-Z]+/.test('Hi5OS')?42:0",42))return 18;
    if(!result(ctx,"Math.hypot(3,4)+Math.pow(2,3)",13))return 19;
    JSRuntime *other=JS_NewRuntime();if(!other)return 20;
    JS_SetMemoryLimit(other,4*1024*1024);JSContext *other_ctx=JS_NewContext(other);if(!other_ctx)return 21;
    if(!result(other_ctx,"typeof h5bench==='undefined'?42:0",42))return 22;
    JS_FreeContext(other_ctx);JS_FreeRuntime(other);
    puts("PASS: single-thread native candidate JSON, RegExp, maths, typed arrays and realm separation");
#endif
    JS_FreeContext(ctx);JS_FreeRuntime(rt);return 0;
}

/* Genuine JavaScriptCore C API, Linux reference only. */
#include <JavaScriptCore/JavaScript.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(void) {
    JSGlobalContextRef ctx=JSGlobalContextCreate(NULL);
    if(!ctx)return 1;
    JSStringRef script=JSStringCreateWithUTF8CString(
      "(()=>{const a=[1,2,3,4].map(x=>x*x);"
      "class Box{constructor(v){this.v=v}};"
      "const m=new Map([['total',a.reduce((x,y)=>x+y,0)]]);"
      "const b=new Box(m.get('total'));"
      "const typed=new Uint8Array([10,2]);"
      "let caught=0;try{throw 7}catch(e){caught=e}"
      "return JSON.stringify({sum:b.v+typed[0]+typed[1],caught,regexp:/hi5/i.test('HI5')});})()");
    JSValueRef exception=NULL;
    JSValueRef value=JSEvaluateScript(ctx,script,NULL,NULL,1,&exception);
    JSStringRelease(script);
    if(!value||exception){JSGlobalContextRelease(ctx);return 2;}
    JSStringRef result=JSValueToStringCopy(ctx,value,&exception);
    if(!result||exception){JSGlobalContextRelease(ctx);return 3;}
    char buffer[512];
    size_t n=JSStringGetUTF8CString(result,buffer,sizeof buffer);
    JSStringRelease(result);
    JSGlobalContextRelease(ctx);
    if(!n||strcmp(buffer,"{\"sum\":42,\"caught\":7,\"regexp\":true}"))return 4;
    puts(buffer);
    return 0;
}

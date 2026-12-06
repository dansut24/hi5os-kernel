/* Real distro JavaScriptCore; no replacement engine or host IPC. */
#include <JavaScriptCore/JavaScript.h>
#include <string.h>
#include <unistd.h>
int main(void) {
    const char main_marker[]="HI5_JSC_STAGE=main_entered\n";
    (void)write(2,main_marker,sizeof main_marker-1);
    JSGlobalContextRef ctx=JSGlobalContextCreate(NULL);
    if(!ctx)return 1;
    const char context_marker[]="HI5_JSC_STAGE=context_created\n";
    (void)write(2,context_marker,sizeof context_marker-1);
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
    const char evaluation_marker[]="HI5_JSC_STAGE=script_evaluated\n";
    (void)write(2,evaluation_marker,sizeof evaluation_marker-1);
    JSStringRef result=JSValueToStringCopy(ctx,value,&exception);
    if(!result||exception){JSGlobalContextRelease(ctx);return 3;}
    char buffer[512];size_t n=JSStringGetUTF8CString(result,buffer,sizeof buffer);
    JSStringRelease(result);JSGlobalContextRelease(ctx);
    if(!n||strcmp(buffer,"{\"sum\":42,\"caught\":7,\"regexp\":true}"))return 4;
    const char prefix[]="HI5_JSC_RESULT=";
    if(write(1,prefix,sizeof prefix-1)!=sizeof prefix-1||write(1,buffer,n-1)!=(ssize_t)(n-1)||write(1,"\n",1)!=1)return 5;
    return 42;
}

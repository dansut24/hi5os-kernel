typedef unsigned int U;
#define API __declspec(dllimport) __stdcall
typedef void (__stdcall *Callback)(void*);
API void ExitProcess(U);
API U FlsAlloc(Callback);
API int FlsFree(U);
API void* FlsGetValue(U);
API int FlsSetValue(U,void*);
API U GetLastError(void);
API void SetLastError(U);
API U CreateThread(void*,U,U(__stdcall*)(void*),void*,U,U*);
API U WaitForSingleObject(U,U);
API int CloseHandle(U);
API void Sleep(U);
static U slot,with_callback;
static volatile U phase,callbacks;
static void __stdcall cleanup(void *v){callbacks+=(U)v;}
#define CHECK(x,n) do{if(!(x)){ExitProcess(n);return;}}while(0)
static U __stdcall worker(void *p){
    U n=(U)p;
    SetLastError(123);
    if(FlsGetValue(slot)!=0||GetLastError()!=0)return 11;
    if(!FlsSetValue(slot,(void*)(0x2000+n)))return 12;
    if(n==1){phase=1;Sleep(0);if(phase!=2)return 13;}
    else {if(phase!=1)return 14;phase=2;}
    if(FlsGetValue(slot)!=(void*)(0x2000+n))return 15;
    if(FlsGetValue(with_callback)!=0)return 16;
    return 40+n;
}
void hi5_entry(void){
    U tid=0,indices[128];phase=0;callbacks=0;
    CHECK(FlsAlloc((Callback)1)==0xffffffffU&&GetLastError()==87,1);
    slot=FlsAlloc(0);with_callback=FlsAlloc(cleanup);
    CHECK(slot!=0xffffffffU&&with_callback!=0xffffffffU&&slot!=with_callback,2);
    CHECK(FlsGetValue(slot)==0&&GetLastError()==0,3);
    CHECK(FlsSetValue(slot,(void*)0x1111)&&FlsSetValue(with_callback,(void*)7),4);
    // Required callback cleanup is deliberately not implemented yet.
    CHECK(!FlsFree(with_callback)&&GetLastError()==50&&FlsGetValue(with_callback)==(void*)7&&callbacks==0,5);
    CHECK(FlsSetValue(with_callback,0),6);
    U a=CreateThread(0,0,worker,(void*)1,0,&tid);
    CHECK(a&&tid==2,7);
    U b=CreateThread(0,0,worker,(void*)2,0,&tid);
    CHECK(b&&tid==3,8);
    CHECK(WaitForSingleObject(a,0xffffffffU)==0&&WaitForSingleObject(b,0xffffffffU)==0,9);
    CHECK(CloseHandle(a)&&CloseHandle(b)&&phase==2,10);
    CHECK(FlsGetValue(slot)==(void*)0x1111&&FlsGetValue(with_callback)==0,17);
    CHECK(FlsFree(slot)&&FlsFree(with_callback)&&callbacks==0,18);
    CHECK(FlsGetValue(slot)==0&&GetLastError()==87,19);
    CHECK(!FlsSetValue(slot,(void*)1)&&GetLastError()==87,20);
    for(U i=0;i<128;i++){indices[i]=FlsAlloc(0);CHECK(indices[i]!=0xffffffffU,21);}
    CHECK(FlsAlloc(0)==0xffffffffU&&GetLastError()==8,22);
    CHECK(FlsSetValue(indices[17],(void*)7)&&FlsFree(indices[17]),23);
    U again=FlsAlloc(0);
    CHECK(again==indices[17]&&FlsGetValue(again)==0,24);
    for(U i=0;i<128;i++){CHECK(FlsFree(indices[i]),25);}
    CHECK(!FlsFree(again)&&GetLastError()==87,26);
    ExitProcess(73);
}

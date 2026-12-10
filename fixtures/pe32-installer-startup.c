typedef unsigned int U;
typedef unsigned short W;
#define API __declspec(dllimport) __stdcall
API void ExitProcess(U);
API U GetProcessHeap(void);
API void* HeapAlloc(U,U,U);
API int HeapFree(U,U,void*);
API void* HeapReAlloc(U,U,void*,U);
API U HeapSize(U,U,void*);
API int HeapValidate(U,U,void*);
API char* GetCommandLineA(void);
API W* GetCommandLineW(void);
API U GetModuleFileNameA(U,char*,U);
API U GetModuleFileNameW(U,W*,U);
API U GetModuleHandleW(W*);
API W* GetEnvironmentStringsW(void);
API int FreeEnvironmentStringsW(W*);
API U GetLastError(void);
#define CHECK(x,n) do{if(!(x)){ExitProcess(n);return;}}while(0)
void hi5_entry(void){
    U h=GetProcessHeap();
    CHECK(h&&HeapValidate(h,0,0),1);
    unsigned char *a=HeapAlloc(h,8,13),*b=HeapAlloc(h,0,16);
    CHECK(a&&b&&a!=b&&HeapSize(h,0,a)==13&&HeapValidate(h,0,a),2);
    for(U i=0;i<13;i++){CHECK(a[i]==0,3);a[i]=(unsigned char)(i+1);}
    CHECK(!HeapReAlloc(h,16,a,64)&&HeapSize(h,0,a)==13,4);
    unsigned char *c=HeapReAlloc(h,8,a,64);
    CHECK(c&&c!=a&&HeapSize(h,0,c)==64,5);
    for(U i=0;i<64;i++)CHECK(c[i]==(i<13?i+1:0),6);
    CHECK(!HeapFree(h,0,a)&&!HeapFree(h,0,c+1),7);
    CHECK(HeapFree(h,0,b)&&HeapFree(h,0,c)&&HeapValidate(h,0,0),8);
    CHECK(!HeapAlloc(h,0,0xffffffffU)&&GetLastError()==8,9);
    CHECK(!HeapAlloc(h+1,0,1)&&GetLastError()==6,10);
    char *cmd=GetCommandLineA();W *wide=GetCommandLineW();
    CHECK(cmd&&wide&&cmd[0]=='"'&&wide[0]=='"',11);
    U i=0;while(cmd[i]){CHECK(wide[i]==(unsigned char)cmd[i]&&i<128,12);i++;}
    CHECK(wide[i]==0,13);
    U mod=GetModuleHandleW(0);char path[128];W wp[128];
    CHECK(mod&&GetModuleFileNameA(mod,path,128)>0&&GetModuleFileNameW(0,wp,128)>0,14);
    for(i=0;path[i];i++){CHECK(i<127&&wp[i]==(unsigned char)path[i],15);}
    CHECK(wp[i]==0&&path[0]=='C'&&path[1]==':',16);
    CHECK(GetModuleFileNameA(0,path,2)==2&&path[1]==0&&GetLastError()==122,17);
    W *env=GetEnvironmentStringsW(),*env2=GetEnvironmentStringsW();
    CHECK(env&&env2&&env!=env2&&env[0]=='S',18);
    CHECK(!HeapFree(h,0,env)&&FreeEnvironmentStringsW(env)&&FreeEnvironmentStringsW(env2),19);
    CHECK(!FreeEnvironmentStringsW(env)&&GetLastError()==87,20);
    ExitProcess(73);
}

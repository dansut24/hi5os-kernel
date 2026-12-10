typedef unsigned int U;
typedef unsigned long long Q;
#define API __declspec(dllimport) __stdcall
typedef struct {U debug,lock,depth,owner,semaphore,spin;} CS;
API void ExitProcess(U);
API void InitializeCriticalSection(CS*);
API int InitializeCriticalSectionAndSpinCount(CS*,U);
API int InitializeCriticalSectionEx(CS*,U,U);
API void EnterCriticalSection(CS*);
API int TryEnterCriticalSection(CS*);
API void LeaveCriticalSection(CS*);
API void DeleteCriticalSection(CS*);
API U CreateThread(void*,U,U(__stdcall*)(void*),void*,U,U*);
API U WaitForSingleObject(U,U);
API int CloseHandle(U);
API void Sleep(U);
API U GetLastError(void);
static CS section,other;
static volatile U phase;
#define CHECK(x,n) do{if(!(x)){ExitProcess(n);return;}}while(0)
static U __stdcall worker(void *p){
    if(p!=(void*)&section||phase!=1||TryEnterCriticalSection(&section))return 11;
    phase=2;
    EnterCriticalSection(&section);
    if(phase!=3||section.owner!=2||section.depth!=1)return 12;
    if(!TryEnterCriticalSection(&section)||section.depth!=2)return 13;
    LeaveCriticalSection(&section);
    LeaveCriticalSection(&section);
    phase=4;return 41;
}
void hi5_entry(void){
    U tid=0;phase=0;
    InitializeCriticalSection(&other);
    CHECK(other.lock==0xffffffffU&&other.depth==0&&other.owner==0,1);
    DeleteCriticalSection(&other);
    CHECK(InitializeCriticalSectionAndSpinCount(&other,123)&&other.spin==123,2);
    DeleteCriticalSection(&other);
    CHECK(!InitializeCriticalSectionEx(&other,0,1)&&GetLastError()==87,3);
    CHECK(!InitializeCriticalSectionEx((CS*)1,0,0)&&GetLastError()==87,4);
    CHECK(InitializeCriticalSectionEx(&section,4000,0x01000000)&&section.spin==4000,5);
    CHECK(!InitializeCriticalSectionEx(&section,0,0)&&GetLastError()==87,6);
    EnterCriticalSection(&section);
    CHECK(TryEnterCriticalSection(&section)&&section.depth==2&&section.owner==1,7);
    U h=CreateThread(0,0,worker,&section,0,&tid);
    CHECK(h&&tid==2,8);
    phase=1;Sleep(0);
    CHECK(phase==2&&section.depth==2&&section.owner==1,9);
    LeaveCriticalSection(&section);
    CHECK(section.depth==1&&section.owner==1,10);
    phase=3;LeaveCriticalSection(&section);
    CHECK(WaitForSingleObject(h,0xffffffffU)==0&&phase==4,14);
    CHECK(section.depth==0&&section.owner==0&&section.lock==0xffffffffU,15);
    CHECK(CloseHandle(h),16);
    DeleteCriticalSection(&section);
    CHECK(!TryEnterCriticalSection(&section)&&GetLastError()==87,17);
    CHECK(InitializeCriticalSectionEx(&section,0,0),18);
    DeleteCriticalSection(&section);
    ExitProcess(73);
}

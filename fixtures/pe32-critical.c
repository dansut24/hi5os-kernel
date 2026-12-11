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
API void InitializeSRWLock(U*);
API void AcquireSRWLockExclusive(U*);
API void AcquireSRWLockShared(U*);
API unsigned char TryAcquireSRWLockExclusive(U*);
API unsigned char TryAcquireSRWLockShared(U*);
API void ReleaseSRWLockExclusive(U*);
API void ReleaseSRWLockShared(U*);
API void SetLastError(U);
static CS section,other,bulk[256];
static U rw,static_rw;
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
static U __stdcall rw_worker(void *p){
    if(p!=&rw||phase!=5||TryAcquireSRWLockShared(&rw)||TryAcquireSRWLockExclusive(&rw))return 51;
    phase=6;AcquireSRWLockShared(&rw);
    if(phase!=7||TryAcquireSRWLockExclusive(&rw))return 52;
    phase=8;ReleaseSRWLockShared(&rw);
    AcquireSRWLockExclusive(&rw);
    if(phase!=9||TryAcquireSRWLockExclusive(&rw))return 53;
    ReleaseSRWLockExclusive(&rw);phase=10;return 42;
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
    CHECK(TryAcquireSRWLockExclusive(&static_rw),20);
    SetLastError(543);
    CHECK(!TryAcquireSRWLockExclusive(&static_rw)&&GetLastError()==543,21);
    ReleaseSRWLockExclusive(&static_rw);
    CHECK(static_rw==0&&TryAcquireSRWLockShared(&static_rw),22);
    ReleaseSRWLockShared(&static_rw);
    CHECK(!TryAcquireSRWLockShared((U*)1)&&GetLastError()==87,23);
    InitializeSRWLock(&rw);
    AcquireSRWLockExclusive(&rw);
    h=CreateThread(0,0,rw_worker,&rw,0,&tid);
    CHECK(h&&tid==3,24);
    phase=5;Sleep(0);
    CHECK(phase==6,25);
    phase=7;ReleaseSRWLockExclusive(&rw);
    CHECK(TryAcquireSRWLockShared(&rw)&&!TryAcquireSRWLockExclusive(&rw),26);
    Sleep(0);CHECK(phase==8,27);
    phase=9;ReleaseSRWLockShared(&rw);
    CHECK(WaitForSingleObject(h,0xffffffffU)==0&&phase==10&&rw==0,28);
    CHECK(CloseHandle(h),29);
    // More than the old 64 simultaneous initialized objects. Verify each
    // distinct address and retained spin count through growth and slot reuse.
    for(U i=0;i<256;i++){
        CHECK(InitializeCriticalSectionEx(&bulk[i],i,0),30);
        CHECK(bulk[i].lock==0xffffffffU&&bulk[i].spin==i,31);
    }
    for(U i=0;i<256;i++){
        CHECK(TryEnterCriticalSection(&bulk[i])&&bulk[i].owner==1&&bulk[i].depth==1,32);
    }
    for(U i=256;i>0;i--){
        LeaveCriticalSection(&bulk[i-1]);
        CHECK(bulk[i-1].depth==0&&bulk[i-1].owner==0&&bulk[i-1].spin==i-1,33);
        DeleteCriticalSection(&bulk[i-1]);
    }
    CHECK(InitializeCriticalSectionEx(&bulk[64],987,0)&&bulk[64].spin==987,34);
    DeleteCriticalSection(&bulk[64]);
    ExitProcess(73);
}

/* Independently compiled native PE32 synchronization fixture. */
typedef unsigned int U;
typedef int I;
typedef unsigned short W;
typedef void *H;
#define API __declspec(dllimport) __stdcall
#define OK(x,n) do{if(!(x)){ExitProcess(n);return;}}while(0)
#define CHECK(x,n) do{if(!(x)){ExitProcess(n);return 0;}}while(0)
#define INF (~0U)
#define TIMEOUT 258U
API void ExitProcess(U);
API void ExitThread(U);
API U GetLastError(void);
typedef U (__stdcall *Start)(void*);
API H CreateThread(void*,U,Start,void*,U,U*);
API U WaitForSingleObject(H,U);
API U WaitForMultipleObjects(U,const H*,I,U);
API I GetExitCodeThread(H,U*);
API I CloseHandle(H);
API void Sleep(U);
API H CreateEventA(void*,I,I,const char*);
API H CreateEventW(void*,I,I,const W*);
API I SetEvent(H);
API I ResetEvent(H);
API H CreateMutexA(void*,I,const char*);
API H CreateMutexW(void*,I,const W*);
API I ReleaseMutex(H);
API H CreateSemaphoreA(void*,I,I,const char*);
API H CreateSemaphoreW(void*,I,I,const W*);
API I ReleaseSemaphore(H,I,I*);
static H manual,automatic,mutex,sem;
static volatile U phase,arrived;
static U __stdcall first(void *arg){
    CHECK((U)arg==11,31);
    CHECK(!ReleaseMutex(mutex)&&GetLastError()==288,32);
    arrived|=1;
    CHECK(WaitForSingleObject(manual,INF)==0,33);
    CHECK(phase==1,34);
    CHECK(WaitForSingleObject(automatic,INF)==0,35);
    CHECK(phase==2,36);
    CHECK(WaitForSingleObject(mutex,INF)==128,37);
    CHECK(ReleaseMutex(mutex),38);
    CHECK(WaitForSingleObject(sem,0)==0,39);
    phase=3;
    return 41;
}
static U __stdcall second(void *arg){
    CHECK((U)arg==22,41);
    arrived|=2;
    CHECK(WaitForSingleObject(manual,INF)==0,42);
    CHECK(phase==1&&WaitForSingleObject(manual,0)==0,43);
    CHECK(WaitForSingleObject(mutex,0)==0,44);
    phase=2;
    CHECK(SetEvent(automatic),45);
    CHECK(ReleaseSemaphore(sem,1,0),46);
    ExitThread(42);return 0;
}
void hi5_entry(void){
    I previous=-1;
    U code=0;
    OK(!CreateEventA(0,0,0,"named")&&GetLastError()==50,1);
    OK(!CreateSemaphoreA(0,2,1,0)&&GetLastError()==87,2);
    manual=CreateEventA(0,1,0,0);
    automatic=CreateEventW(0,0,0,0);
    mutex=CreateMutexA(0,1,0);
    sem=CreateSemaphoreW(0,0,2,0);
    H other=CreateMutexW(0,0,0);
    H extra=CreateSemaphoreA(0,0,1,0);
    OK(manual&&automatic&&mutex&&sem&&other&&extra,3);
    OK(WaitForSingleObject(other,0)==0&&ReleaseMutex(other)&&CloseHandle(other),4);
    OK(WaitForSingleObject(mutex,0)==0,5); // recursive acquisition
    OK(WaitForSingleObject(manual,0)==TIMEOUT,6);
    OK(WaitForSingleObject(automatic,0)==TIMEOUT,7);
    OK(SetEvent(automatic),8);
    H all[2]={automatic,extra};
    OK(WaitForMultipleObjects(2,all,1,0)==TIMEOUT,9);
    OK(ReleaseSemaphore(extra,1,&previous)&&previous==0,10);
    OK(WaitForMultipleObjects(2,all,1,0)==0,11); // atomic consume both
    OK(WaitForSingleObject(automatic,0)==TIMEOUT&&WaitForSingleObject(extra,0)==TIMEOUT,12);
    OK(ReleaseSemaphore(extra,1,&previous)&&previous==0,13);
    OK(!ReleaseSemaphore(extra,1,&previous)&&GetLastError()==298,14);
    OK(WaitForMultipleObjects(2,all,0,0)==1,15);
    OK(CloseHandle(extra)&&!CloseHandle(extra)&&GetLastError()==6,16);
    H duplicate[2]={manual,manual};
    OK(WaitForMultipleObjects(2,duplicate,0,0)==INF&&GetLastError()==87,17);
    H a=CreateThread(0,0,first,(void*)11,0,0);
    H b=CreateThread(0,0,second,(void*)22,0,0);
    OK(a&&b,18);
    Sleep(0); // both workers block on manual event
    OK(arrived==3&&phase==0,19);
    OK(!CloseHandle(manual)&&GetLastError()==170,20);
    phase=1;
    OK(SetEvent(manual)&&ReleaseMutex(mutex)&&ReleaseMutex(mutex),21);
    OK(WaitForSingleObject(a,INF)==0&&phase==3,22);
    OK(WaitForSingleObject(b,0)==0,23);
    OK(GetExitCodeThread(a,&code)&&code==41&&GetExitCodeThread(b,&code)&&code==42,24);
    OK(WaitForSingleObject(automatic,0)==TIMEOUT&&WaitForSingleObject(sem,0)==TIMEOUT,25);
    OK(WaitForSingleObject(manual,0)==0&&ResetEvent(manual)&&WaitForSingleObject(manual,0)==TIMEOUT,26);
    OK(WaitForSingleObject(manual,1)==INF&&GetLastError()==50,27);
    OK(WaitForSingleObject(manual,INF)==INF&&GetLastError()==1131,28);
    OK(CloseHandle(a)&&CloseHandle(b)&&CloseHandle(manual)&&CloseHandle(automatic)&&CloseHandle(mutex)&&CloseHandle(sem),29);
    OK(!SetEvent(manual)&&GetLastError()==6,30);
    ExitProcess(73);
}

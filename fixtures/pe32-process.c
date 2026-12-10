/* Parent and child are separately loaded instances of the same PE32 image.
 * Identical virtual addresses must refer to different physical memory. */
typedef unsigned int U;
typedef int I;
typedef unsigned short W;
typedef void *H;
#define API __declspec(dllimport) __stdcall
#define OK(x,n) do{if(!(x)){ExitProcess(n);return;}}while(0)
typedef struct {U cb; U rest[16];} STARTUP;
typedef struct {H process,thread;U pid,tid;} PROCESS;
API void ExitProcess(U);
API U GetCurrentProcessId(void);
API U GetCurrentThreadId(void);
API H GetCurrentProcess(void);
API U GetProcessId(H);
API I GetExitCodeProcess(H,U*);
API I GetExitCodeThread(H,U*);
API I CreateProcessA(const char*,char*,void*,void*,I,U,void*,const char*,STARTUP*,PROCESS*);
API I CreateProcessW(const W*,W*,void*,void*,I,U,void*,const W*,STARTUP*,PROCESS*);
API I CloseHandle(H);
API U WaitForSingleObject(H,U);
API void SetLastError(U);
API U GetLastError(void);
API U TlsAlloc(void);
API I TlsFree(U);
API I TlsSetValue(U,void*);
API void *TlsGetValue(U);
static volatile U data=0x13572468;
static volatile U zero;
static U teb(void){U v;__asm__ volatile("movl %%fs:0x18,%0":"=r"(v));return v;}
static U pid(void){U v;__asm__ volatile("movl %%fs:0x20,%0":"=r"(v));return v;}
static U tid(void){U v;__asm__ volatile("movl %%fs:0x24,%0":"=r"(v));return v;}
void hi5_entry(void){
    U self=GetCurrentProcessId();
    if(self==2){
        OK(pid()==2&&GetCurrentThreadId()==2&&tid()==2,31);
        OK(GetProcessId(GetCurrentProcess())==2,32);
        OK(data==0x13572468&&zero==0&&GetLastError()==0,33);
        U t=TlsAlloc();OK(t==0&&TlsGetValue(t)==0,34);
        OK(TlsSetValue(t,(void*)0x2222),35);
        data=0xabcdef01;zero=88;SetLastError(222);
        OK(data==0xabcdef01&&zero==88&&GetLastError()==222,36);
        OK(TlsGetValue(t)==(void*)0x2222&&TlsFree(t),37);
        ExitProcess(42);return;
    }
    OK(self==1&&pid()==1&&tid()==1&&GetCurrentThreadId()==1,1);
    OK(GetCurrentProcess()==(H)~0U&&GetProcessId(GetCurrentProcess())==1,2);
    U code=0;OK(GetExitCodeProcess(GetCurrentProcess(),&code)&&code==259,3);
    static STARTUP si;si.cb=sizeof(si);PROCESS pi;
    OK(!CreateProcessA("unknown.exe",0,0,0,0,0,0,0,&si,&pi)&&GetLastError()==2,4);
    OK(!CreateProcessW(L"hi5-child.exe",0,0,0,1,0,0,0,&si,&pi)&&GetLastError()==50,5);
    OK(!CreateProcessA("hi5-child.exe",0,0,0,0,0,0,0,&si,(PROCESS*)1)&&GetLastError()==87,6);
    data=0x11112222;zero=99;
    U t=TlsAlloc();OK(t==0&&TlsSetValue(t,(void*)0x1111),7);
    volatile U local=0x99887766;U before=teb();
#ifdef WIDE_TEST
    OK(CreateProcessW(L"hi5-child.exe",0,0,0,0,0,0,0,&si,&pi),8);
#else
    OK(CreateProcessA("hi5-child.exe",0,0,0,0,0,0,0,&si,&pi),8);
#endif
    OK(pi.process&&pi.thread&&pi.process!=pi.thread&&pi.pid==2&&pi.tid==2,9);
    OK(GetProcessId(pi.process)==2&&GetExitCodeProcess(pi.process,&code)&&code==259,10);
    OK(GetExitCodeThread(pi.thread,&code)&&code==259,11);
    OK(WaitForSingleObject(pi.process,0)==258,12);
    OK(!CreateProcessA("hi5-child.exe",0,0,0,0,0,0,0,&si,&pi)&&GetLastError()==8,13);
    SetLastError(111);
    OK(WaitForSingleObject(pi.process,~0U)==0,14);
    OK(GetLastError()==111&&local==0x99887766&&teb()==before&&pid()==1,15);
    OK(data==0x11112222&&zero==99&&TlsGetValue(t)==(void*)0x1111,16);
    OK(GetExitCodeProcess(pi.process,&code)&&code==42,17);
    OK(GetExitCodeThread(pi.thread,&code)&&code==42&&WaitForSingleObject(pi.thread,0)==0,18);
    OK(CloseHandle(pi.thread)&&CloseHandle(pi.process),19);
    OK(!GetExitCodeProcess(pi.process,&code)&&GetLastError()==6,20);
    OK(TlsFree(t),21);
    ExitProcess(73);
}

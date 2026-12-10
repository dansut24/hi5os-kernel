/* Independent x86 Windows thread ABI qualification. */
typedef unsigned int U;
typedef int I;
typedef void *H;
#define API __declspec(dllimport) __stdcall
#define OK(x,n) do { if(!(x)){ExitProcess(n);return;} }while(0)
#define CHECK(x,n) do { if(!(x)){ExitProcess(n);return 0;} }while(0)
API void ExitProcess(U);
API void ExitThread(U);
API U GetCurrentProcessId(void);
API U GetCurrentThreadId(void);
API H GetCurrentThread(void);
API void SetLastError(U);
API U GetLastError(void);
API U TlsAlloc(void);
API I TlsFree(U);
API I TlsSetValue(U,void *);
API void *TlsGetValue(U);
typedef U (__stdcall *Start)(void *);
API H CreateThread(void*,U,Start,void*,U,U*);
API U ResumeThread(H);
API U WaitForSingleObject(H,U);
API I GetExitCodeThread(H,U*);
API I CloseHandle(H);
API void Sleep(U);
static volatile U tls,phase;
static volatile U tebs[3],stacks[3];
static U teb(void){U p;__asm__ volatile("movl %%fs:0x18,%0":"=r"(p));return p;}
static U stack_low(void){U p;__asm__ volatile("movl %%fs:0x08,%0":"=r"(p));return p;}
static U stack_high(void){U p;__asm__ volatile("movl %%fs:0x04,%0":"=r"(p));return p;}
static U tid(void){U p;__asm__ volatile("movl %%fs:0x24,%0":"=r"(p));return p;}
static U peb(void){U p;__asm__ volatile("movl %%fs:0x30,%0":"=r"(p));return p;}
static volatile U shared_peb;
static U __stdcall first(void *p){
    volatile U local=0x12345678;
    CHECK((U)p==11&&GetCurrentThreadId()==2&&tid()==2&&GetCurrentProcessId()==1,21);
    tebs[1]=teb();stacks[1]=(U)&local;
    CHECK(stacks[1]>=stack_low()&&stacks[1]<stack_high()&&peb()==shared_peb,22);
    CHECK(TlsGetValue(tls)==0,23);
    CHECK(TlsSetValue(tls,(void*)0x2222),24);
    SetLastError(222);
    CHECK(phase==0,25);phase=1;
    Sleep(0);
    CHECK(GetLastError()==222&&local==0x12345678&&phase==2,26);
    CHECK(TlsGetValue(tls)==(void*)0x2222&&GetCurrentThreadId()==2,27);
    phase=3;return 41;
}
static U __stdcall second(void *p){
    volatile U local=0xabcdef01;
    CHECK((U)p==22&&GetCurrentThreadId()==3&&tid()==3&&GetCurrentProcessId()==1,31);
    tebs[2]=teb();stacks[2]=(U)&local;
    CHECK(stacks[2]>=stack_low()&&stacks[2]<stack_high()&&peb()==shared_peb,32);
    CHECK(phase==1&&TlsGetValue(tls)==0,33);
    CHECK(TlsSetValue(tls,(void*)0x3333),34);
    SetLastError(333);
    CHECK(GetLastError()==333&&local==0xabcdef01,35);
    phase=2;ExitThread(42);return 99;
}
#ifdef GUARD_TEST
static U __stdcall guard(void *p){
    (void)p;
    *(volatile U *)(stack_low()-4)=1;
    return 99;
}
#endif
void hi5_entry(void){
    U id1=0,id2=0,code=0;
#ifdef GUARD_TEST
    H h=CreateThread(0,0,guard,0,0,&id1);
    OK(h!=0,60);
    WaitForSingleObject(h,~0U);
    ExitProcess(61);
#else
    volatile U local=0x98765432;
    tebs[0]=teb();stacks[0]=(U)&local;shared_peb=peb();
    OK(GetCurrentThreadId()==1&&tid()==1&&GetCurrentProcessId()==1,1);
    OK(GetCurrentThread()==(H)0xfffffffeU,2);
    OK(GetExitCodeThread(GetCurrentThread(),&code)&&code==259,3);
    OK(WaitForSingleObject(GetCurrentThread(),0)==258,4);
    OK(WaitForSingleObject(GetCurrentThread(),~0U)==~0U&&GetLastError()==1131,5);
    tls=TlsAlloc();OK(tls==0&&TlsSetValue(tls,(void*)0x1111),6);
    OK(!CreateThread(0,0,(Start)&phase,0,0,0)&&GetLastError()==87,7);
    H a=CreateThread(0,0,first,(void*)11,4,&id1);
    H b=CreateThread(0,0,second,(void*)22,0,&id2);
    OK(a&&b&&a!=b&&id1==2&&id2==3,8);
    OK(!CreateThread(0,0,first,0,0,0)&&GetLastError()==8,9);
    OK(GetExitCodeThread(a,&code)&&code==259&&WaitForSingleObject(a,0)==258,10);
    OK(ResumeThread(a)==1&&ResumeThread(a)==0,11);
    SetLastError(111);
    OK(WaitForSingleObject(a,~0U)==0&&GetLastError()==111&&phase==3&&local==0x98765432,12);
    OK(WaitForSingleObject(b,0)==0&&GetExitCodeThread(a,&code)&&code==41,13);
    OK(GetExitCodeThread(b,&code)&&code==42,14);
    OK(TlsGetValue(tls)==(void*)0x1111&&GetCurrentThreadId()==1,15);
    OK(tebs[0]!=tebs[1]&&tebs[0]!=tebs[2]&&tebs[1]!=tebs[2],16);
    OK((stacks[0]>>12)!=(stacks[1]>>12)&&(stacks[0]>>12)!=(stacks[2]>>12)&&(stacks[1]>>12)!=(stacks[2]>>12),17);
    OK(CloseHandle(a)&&CloseHandle(b),18);
    OK(!GetExitCodeThread(a,&code)&&GetLastError()==6,19);
    OK(TlsFree(tls),20);
    ExitProcess(73);
#endif
}

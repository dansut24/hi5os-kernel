typedef unsigned int U;
#define API __declspec(dllimport) __stdcall
API void ExitProcess(U);
API U GetCurrentProcessId(void);
API U GetLastError(void);
API int VirtualProtect(void*,U,U,U*);
API U VirtualQuery(void*,void*,U);
typedef struct {U base,allocation,initial,size,state,protect,type;} MBI;
__declspec(allocate(".rdata")) static const U ro[1024]={0x13572468};
__declspec(align(4096)) static volatile unsigned char arena[0xc000000];
#define CHECK(x,n) do{if(!(x)){ExitProcess(n);return;}}while(0)
void hi5_entry(void){
    U mode,old=0;MBI q;
    __asm__ volatile("movl %%fs:0x34,%0":"=r"(mode));
    volatile U *r=(volatile U*)ro;
    volatile U *p=(volatile U*)&arena[0x6001000];
    if(mode==1){
        CHECK(VirtualProtect((void*)p,4,2,&old)&&old==4,31);
        *p=7;ExitProcess(32);return;
    }
    if(mode==2){
        CHECK(VirtualProtect((void*)p,4,1,&old)&&old==4,33);
        ExitProcess(*p);return;
    }
    CHECK(GetCurrentProcessId()==1,1);
    CHECK(VirtualQuery((void*)r,&q,sizeof(q))==28&&q.protect==2&&q.type==0x1000000,2);
    CHECK(*r==0x13572468,3);
    CHECK(VirtualProtect((void*)r,4,4,&old)&&old==2,4);
    *r=0xaabbccdd;CHECK(*r==0xaabbccdd,5);
    CHECK(VirtualProtect((void*)r,4,2,&old)&&old==4,6);
    CHECK(VirtualQuery((void*)r,&q,sizeof(q))==28&&q.protect==2&&q.initial==2,7);
    CHECK(VirtualProtect((void*)p,4100,2,&old)&&old==4,8);
    CHECK(VirtualQuery((void*)p,&q,sizeof(q))==28&&q.protect==2&&q.size>=8192,9);
    CHECK(VirtualProtect((void*)p,4100,4,&old)&&old==2,10);
    *p=0x11223344;p[1024]=0x55667788;
    CHECK(*p==0x11223344&&p[1024]==0x55667788,11);
    CHECK(!VirtualProtect((void*)p,4,0x40,&old)&&GetLastError()==87,12);
    CHECK(!VirtualProtect((void*)hi5_entry,4,4,&old)&&GetLastError()==87,13);
    CHECK(!VirtualProtect((void*)p,4,0x20,&old)&&GetLastError()==87,14);
    CHECK(!VirtualProtect((void*)p,4,2,(U*)1)&&GetLastError()==87,15);
    CHECK(!VirtualProtect((void*)p,0,2,&old)&&GetLastError()==87,16);
    CHECK(!VirtualQuery((void*)p,&q,27)&&GetLastError()==87,17);
    CHECK(VirtualProtect((void*)p,4,1,&old)&&old==4,18);
    CHECK(VirtualQuery((void*)p,&q,sizeof(q))==28&&q.protect==1,19);
    CHECK(VirtualProtect((void*)p,4,4,&old)&&old==1&&*p==0x11223344,20);
    ExitProcess(73);
}

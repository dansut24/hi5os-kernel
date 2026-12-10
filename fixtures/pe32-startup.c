typedef unsigned int U;
typedef unsigned long long Q;
#define API __declspec(dllimport) __stdcall
API void ExitProcess(U);
API void GetSystemTimeAsFileTime(Q*);
API int QueryPerformanceCounter(Q*);
API int QueryPerformanceFrequency(Q*);
API U GetTickCount(void);
API U GetLastError(void);
API int IsProcessorFeaturePresent(U);
API void SetLastError(U);
#define CHECK(x,n) do{if(!(x)){ExitProcess(n);return;}}while(0)
void hi5_entry(void){
    Q a=0,b=0,f=0,c=0,d=0;
    SetLastError(123);
    GetSystemTimeAsFileTime(&a);
    CHECK(a>=116444736000000000ULL&&GetLastError()==123,1);
    CHECK(QueryPerformanceFrequency(&f)&&f==100,2);
    CHECK(QueryPerformanceCounter(&c),3);
    U t=GetTickCount();
    CHECK(QueryPerformanceCounter(&d)&&d>=c,4);
    CHECK((U)(t-(U)c*10)<=(U)(d-c)*10,5);
    GetSystemTimeAsFileTime(&b);
    CHECK(b>=a,6);
    CHECK(!QueryPerformanceCounter((Q*)1)&&GetLastError()==87,7);
    CHECK(!QueryPerformanceFrequency((Q*)0)&&GetLastError()==87,8);
    // Compare the Windows ABI against CPUID executed independently in the guest.
    U eax,ebx,ecx,edx;
    __asm__ volatile("cpuid":"=a"(eax),"=b"(ebx),"=c"(ecx),"=d"(edx):"a"(1),"c"(0));
    SetLastError(321);
    CHECK(IsProcessorFeaturePresent(2)==(int)((edx>>8)&1),9);
    CHECK(IsProcessorFeaturePresent(3)==(int)((edx>>23)&1),10);
    CHECK(IsProcessorFeaturePresent(6)==(int)((edx>>25)&1),11);
    CHECK(IsProcessorFeaturePresent(10)==(int)((edx>>26)&1),12);
    CHECK(IsProcessorFeaturePresent(13)==(int)((ecx>>0)&1),13);
    CHECK(IsProcessorFeaturePresent(36)==(int)((ecx>>9)&1),14);
    CHECK(IsProcessorFeaturePresent(37)==(int)((ecx>>19)&1),15);
    CHECK(IsProcessorFeaturePresent(38)==(int)((ecx>>20)&1),16);
    CHECK(IsProcessorFeaturePresent(28)==(int)((ecx>>30)&1),17);
    CHECK(IsProcessorFeaturePresent(9)&&IsProcessorFeaturePresent(12),18);
    CHECK(!IsProcessorFeaturePresent(17)&&!IsProcessorFeaturePresent(22)&&!IsProcessorFeaturePresent(23),19);
    CHECK(!IsProcessorFeaturePresent(39)&&!IsProcessorFeaturePresent(40)&&!IsProcessorFeaturePresent(41),20);
    CHECK(!IsProcessorFeaturePresent(0xffffffffU)&&GetLastError()==321,21);
    ExitProcess(73);
}

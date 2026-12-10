typedef unsigned int U;
typedef unsigned long long Q;
#define API __declspec(dllimport) __stdcall
API void ExitProcess(U);
API void GetSystemTimeAsFileTime(Q*);
API int QueryPerformanceCounter(Q*);
API int QueryPerformanceFrequency(Q*);
API U GetTickCount(void);
API U GetLastError(void);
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
    ExitProcess(73);
}

/* Native x86 Windows guest reads a real Hi5FS file across the 4 MiB boundary. */
typedef unsigned int U;
typedef int I;
typedef unsigned short W;
typedef void *H;
#define API __declspec(dllimport) __stdcall
API void ExitProcess(U);
API U GetLastError(void);
API H CreateFileW(const W *,U,U,void *,U,U,H);
API I ReadFile(H,void *,U,U *,void *);
API I WriteFile(H,const void *,U,U *,void *);
API I CloseHandle(H);
API U GetFileSize(H,U *);
API U SetFilePointer(H,I,I *,U);
API I DeleteFileW(const W *);
#define OK(x,n) do { if (!(x)) { ExitProcess(n); return; } } while (0)
#define BAD ((H)(~0U))
static const W path[]=L"C:\\Documents\\large.bin";
static const W *volatile p=path;
#define SIZE (8U*1024*1024+17)
static I check(const unsigned char *b,U pos,U n){for(U i=0;i<n;i++)if(b[i]!=(pos+i)%251)return 0;return 1;}
void hi5_entry(void){
    unsigned char b[64];U n=0,hi=99;H h=CreateFileW(p,0x80000000,1,0,3,0x80,0);
    OK(h!=BAD,10);
    OK(GetFileSize(h,&hi)==SIZE&&hi==0,11);
    OK(ReadFile(h,b,64,&n,0)&&n==64&&check(b,0,64),12);
    OK(SetFilePointer(h,4*1024*1024-13,0,0)==4*1024*1024-13,13);
    OK(ReadFile(h,b,64,&n,0)&&n==64&&check(b,4*1024*1024-13,64),14);
    OK(SetFilePointer(h,-17,0,2)==SIZE-17,15);
    OK(ReadFile(h,b,64,&n,0)&&n==17&&check(b,SIZE-17,17),16);
    OK(ReadFile(h,b,64,&n,0)&&n==0,17);
    OK(!WriteFile(h,b,1,&n,0)&&GetLastError()==5,18);
    OK(CloseHandle(h),19);
    OK(CreateFileW(p,0x40000000,1,0,3,0x80,0)==BAD&&GetLastError()==5,20);
    OK(!DeleteFileW(p)&&GetLastError()==5,21);
    ExitProcess(73);
}

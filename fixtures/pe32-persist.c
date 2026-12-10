/* Independent Win32 ABI fixture for app-private persistent Hi5FS. */
typedef unsigned int U;
typedef int I;
typedef unsigned short W;
typedef void *H;
#define API __declspec(dllimport) __stdcall
API void ExitProcess(U);
API U GetLastError(void);
API void *VirtualAlloc(void *,U,U,U);
API I VirtualFree(void *,U,U);
API H CreateFileA(const char *,U,U,void *,U,U,H);
API H CreateFileW(const W *,U,U,void *,U,U,H);
API I ReadFile(H,void *,U,U *,void *);
API I WriteFile(H,const void *,U,U *,void *);
API I CloseHandle(H);
API U GetFileSize(H,U *);
API U SetFilePointer(H,I,I *,U);
API I SetEndOfFile(H);
API I FlushFileBuffers(H);
API U GetFileAttributesW(const W *);
API I CreateDirectoryA(const char *,void *);
API I CreateDirectoryW(const W *,void *);
API I DeleteFileA(const char *);
API I RemoveDirectoryW(const W *);
#define OK(x,n) do { if (!(x)) { ExitProcess(n); return; } } while (0)
#define BAD ((H)(~0U))
#define R 0x80000000U
#define WRT 0x40000000U
#define M (1024U*1024)
#define SIZE (2*M+17)
static const W file[]=L"C:\\Program Files\\Hi5Probe\\payload.bin";
static const W dir[]=L"C:\\Program Files\\Hi5Probe";
static const W tempdir[]=L"C:\\Temp\\scratch";
static const char tmp[]="C:\\Temp\\scratch\\tmp.bin";
static unsigned char expected(U off){
    if(off>=2*M)return (unsigned char)(0xa0+off-2*M);
    if(off>=M)return 0;
    if(off>=4090&&off<4154)return 0x5a;
    return (unsigned char)(off%251);
}
void hi5_entry(void){
    U n=0,hi=99;
#ifndef READ_ONLY
    unsigned char *buf=(unsigned char *)VirtualAlloc(0,M,0x3000,4);
    OK(buf!=0,10);
    OK(CreateDirectoryW(dir,0),11);
    OK(!CreateDirectoryW(dir,0)&&GetLastError()==183,12);
    OK(CreateDirectoryA("C:\\Temp\\scratch",0),13);
    H t=CreateFileA(tmp,R|WRT,0,0,1,0x80,0);OK(t!=BAD,14);
    OK(!DeleteFileA(tmp)&&GetLastError()==32,15);
    OK(CloseHandle(t)&&DeleteFileA(tmp)&&RemoveDirectoryW(tempdir),16);
    H h=CreateFileW(file,R|WRT,0,0,1,0x80,0);OK(h!=BAD,17);
    OK(CreateFileW(file,R,1,0,3,0x80,0)==BAD&&GetLastError()==32,18);
    for(U i=0;i<M;i++)buf[i]=(unsigned char)(i%251);
    OK(WriteFile(h,buf,M,&n,0)&&n==M,19);
    OK(SetFilePointer(h,2*M,0,0)==2*M,20);
    for(U i=0;i<32;i++)buf[i]=(unsigned char)(0xa0+i);
    OK(WriteFile(h,buf,32,&n,0)&&n==32,21);
    OK(SetFilePointer(h,4090,0,0)==4090,22);
    for(U i=0;i<64;i++)buf[i]=0x5a;
    OK(WriteFile(h,buf,64,&n,0)&&n==64,23);
    OK(SetFilePointer(h,SIZE,0,0)==SIZE&&SetEndOfFile(h),24);
    OK(FlushFileBuffers(h),25);
    OK(CloseHandle(h),26);
    OK(VirtualFree(buf,0,0x8000),27);
    OK(!RemoveDirectoryW(dir)&&GetLastError()==145,28);
#else
    OK(CreateFileW(file,WRT,1,0,3,0x80,0)==BAD&&GetLastError()==5,29);
    OK(!DeleteFileA("C:\\Program Files\\Hi5Probe\\payload.bin")&&GetLastError()==5,30);
    OK(!CreateDirectoryW(tempdir,0)&&GetLastError()==5,31);
#endif
    OK(GetFileAttributesW(dir)==16&&GetFileAttributesW(file)==128,32);
    OK(CreateFileA("C:\\..\\Documents\\large.bin",R,1,0,3,0x80,0)==BAD&&GetLastError()==123,33);
    OK(CreateFileA("C:\\COM9.txt",R,1,0,3,0x80,0)==BAD&&GetLastError()==123,34);
    H r=CreateFileW(file,R,1,0,3,0x80,0);OK(r!=BAD,35);
    OK(GetFileSize(r,&hi)==SIZE&&hi==0,36);
    unsigned char b[128];
    const U offsets[]={0,4050,M-32,M,2*M-32,2*M};
    for(U j=0;j<6;j++){
        U off=offsets[j],want=SIZE-off<128?SIZE-off:128;
        OK(SetFilePointer(r,off,0,0)==off,37);
        OK(ReadFile(r,b,128,&n,0)&&n==want,38);
        for(U i=0;i<n;i++)OK(b[i]==expected(off+i),39);
    }
    OK(ReadFile(r,b,128,&n,0)&&n==0,40);
    OK(!WriteFile(r,b,1,&n,0)&&GetLastError()==5,41);
    OK(CloseHandle(r),42);
    ExitProcess(73);
}

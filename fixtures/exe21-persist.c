/* Independent native Windows x64 file ABI fixture, not a vendor installer. */
typedef unsigned int U;
typedef int I;
typedef unsigned short W;
typedef void *H;
#define API __declspec(dllimport)
API void ExitProcess(U);
API U GetLastError(void);
API H CreateFileW(const W *,U,U,void *,U,U,H);
API I ReadFile(H,void *,U,U *,void *);
API I WriteFile(H,const void *,U,U *,void *);
API I CloseHandle(H);
API U GetFileSize(H,U *);
API U SetFilePointer(H,I,I *,U);
API I SetEndOfFile(H);
API I FlushFileBuffers(H);
API U GetFileAttributesW(const W *);
API I CreateDirectoryW(const W *,void *);
API I DeleteFileW(const W *);
#define OK(x,n) do {if(!(x)){ExitProcess(n);return;}}while(0)
#define BAD ((H)(~0ULL))
#define R 0x80000000U
#define RW 0xc0000000U
#define END (2U*1024U*1024U)
static const W dir[]=L"C:\\Program Files\\Hi5Probe64";
static const W file[]=L"C:\\Program Files\\Hi5Probe64\\payload.bin";
/* Used by both variants: force a real DIR64 relocation, not a dummy section. */
static const W *volatile fileptr=file;
static const W invalid[]=L"C:\\..\\Documents\\escape.bin";
static const W temp[]=L"C:\\Temp\\Hi5Probe64";
static const W users[]=L"C:\\Users\\Hi5Probe64";
static const W appdata[]=L"C:\\Users\\Hi5Probe64\\AppData";
void hi5_entry(void){
    U n=0,hi=99;unsigned char b[16];
#ifndef READ_ONLY
    OK(CreateDirectoryW(dir,0),10);
    OK(CreateDirectoryW(temp,0)&&CreateDirectoryW(users,0)&&CreateDirectoryW(appdata,0),11);
    H h=CreateFileW(file,RW,0,0,1,0x80,0);OK(h!=BAD,12);
    OK(WriteFile(h,"H5EXE21A",8,&n,0)&&n==8,13);
    OK(SetFilePointer(h,END,0,0)==END,14);
    OK(WriteFile(h,"tail",4,&n,0)&&n==4,15);
    OK(SetFilePointer(h,END+3,0,0)==END+3&&SetEndOfFile(h),16);
    OK(FlushFileBuffers(h)&&CloseHandle(h),17);
#else
    OK(CreateFileW(file,RW,1,0,3,0x80,0)==BAD&&GetLastError()==5,18);
    OK(!DeleteFileW(file)&&GetLastError()==5,19);
#endif
    OK(GetFileAttributesW(dir)==16&&GetFileAttributesW(temp)==16&&GetFileAttributesW(appdata)==16,20);
    OK(CreateFileW(invalid,R,1,0,3,0x80,0)==BAD&&GetLastError()==123,21);
    H h2=CreateFileW(fileptr,R,1,0,3,0x80,0);OK(h2!=BAD,22);
    OK(GetFileSize(h2,&hi)==END+3&&hi==0,23);
    OK(ReadFile(h2,b,16,&n,0)&&n==16,24);
    const char *head="H5EXE21A";
    for(U i=0;i<16;i++)OK(b[i]==(i<8?(unsigned char)head[i]:0),25);
    OK(SetFilePointer(h2,END-4,0,0)==END-4,26);
    OK(ReadFile(h2,b,16,&n,0)&&n==7,27);
    OK(b[0]==0&&b[1]==0&&b[2]==0&&b[3]==0&&b[4]=='t'&&b[5]=='a'&&b[6]=='i',28);
    OK(ReadFile(h2,b,16,&n,0)&&n==0,29);
    OK(CloseHandle(h2),30);
    ExitProcess(73);
}

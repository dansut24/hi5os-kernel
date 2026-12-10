/* Independently compiled Windows EXE: real stdcall/Win64 imports, no CRT. */
typedef unsigned int U;
typedef void *H;
#ifdef H5_WIDE
typedef unsigned short C;
#define T(x) L##x
#define FN(x) x##W
#else
typedef char C;
#define T(x) x
#define FN(x) x##A
#endif
#define API __declspec(dllimport) long __stdcall
API FN(RegCreateKeyEx)(H,const C*,U,C*,U,U,void*,H*,U*);
API FN(RegOpenKeyEx)(H,const C*,U,U,H*);
API FN(RegSetValueEx)(H,const C*,U,U,const void*,U);
API FN(RegQueryValueEx)(H,const C*,U*,U*,void*,U*);
API FN(RegDeleteValue)(H,const C*);
API FN(RegDeleteKey)(H,const C*);
API FN(RegEnumKeyEx)(H,U,C*,U*,U*,C*,U*,void*);
API FN(RegEnumValue)(H,U,C*,U*,U*,U*,void*,U*);
API RegCloseKey(H);
API RegFlushKey(H);
__declspec(dllimport) void __stdcall ExitProcess(U);
#define ROOT ((H)(unsigned long long)0x80000001)
#define OK(x,n) do {if(!(x)){ExitProcess(n);return;}}while(0)
static const C key[]=T("Software\\Hi5RegistryProbe");
static const C *volatile keyptr=key; /* force actual base relocation on PE64 too */
void hi5_entry(void){
 H h=0,child=0,ro=0;U disp=0,ty=0,n=0,v=42;C name[64];C text[32];
#ifdef H5_WRITE
 OK(FN(RegCreateKeyEx)(ROOT,keyptr,0,0,0,0x2001f,0,&h,&disp)==0 && disp==1,10);
 OK(FN(RegSetValueEx)(h,T("Version"),0,4,&v,4)==0,11);
 static const C label[]=T("shared-registry");
 OK(FN(RegSetValueEx)(h,T("Label"),0,1,label,sizeof(label))==0,12);
 OK(FN(RegCreateKeyEx)(h,T("Empty"),0,0,0,0x2001f,0,&child,&disp)==0 && disp==1,13);
 OK(RegCloseKey(child)==0,14);
 OK(FN(RegSetValueEx)(h,T("Temporary"),0,4,&v,4)==0,15);
 OK(FN(RegDeleteValue)(h,T("Temporary"))==0,16);
 OK(FN(RegCreateKeyEx)(h,T("Remove"),0,0,0,0x2001f,0,&child,&disp)==0,17);
 OK(RegCloseKey(child)==0 && FN(RegDeleteKey)(h,T("Remove"))==0,18);
 OK(RegFlushKey(h)==50,19);
 OK(RegCloseKey(h)==0,20);
#endif
 /* Read before any write: cold boot proves existing registry state. */
 OK(FN(RegOpenKeyEx)(ROOT,keyptr,0,0x20019,&h)==0,21);
 n=0;OK(FN(RegQueryValueEx)(h,T("Version"),0,&ty,0,&n)==0&&ty==4&&n==4,22);
 n=1;v=0;OK(FN(RegQueryValueEx)(h,T("Version"),0,&ty,&v,&n)==234&&n==4&&v==0,23);
 n=4;OK(FN(RegQueryValueEx)(h,T("Version"),0,&ty,&v,&n)==0&&v==42,24);
 n=sizeof(text);OK(FN(RegQueryValueEx)(h,T("Label"),0,&ty,text,&n)==0&&ty==1&&n==16*sizeof(C),25);
 static const C expected[]=T("shared-registry");for(U i=0;i<16;i++){OK(text[i]==expected[i],26);}
 n=64;OK(FN(RegEnumKeyEx)(h,0,name,&n,0,0,0,0)==0&&n==5&&name[0]=='e',27);
 n=64;OK(FN(RegEnumKeyEx)(h,1,name,&n,0,0,0,0)==259,28);
 n=64;U bytes=4;v=0;OK(FN(RegEnumValue)(h,0,name,&n,0,&ty,&v,&bytes)==0&&n==7&&v==42&&ty==4,29);
 OK(FN(RegOpenKeyEx)(h,T("Empty"),0,0x20019,&child)==0&&RegCloseKey(child)==0,30);
 OK(FN(RegSetValueEx)(h,T("Version"),0,4,&v,4)==5,31);
 OK(FN(RegCreateKeyEx)(ROOT,keyptr,0,0,0,0x20019,0,&ro,&disp)==0&&disp==2,32);
 OK(RegCloseKey(ro)==0&&RegCloseKey(ro)==6,33);
 OK(RegCloseKey(h)==0,34);
#ifdef H5_WIDE
 /* Exercise Win64 create/set/delete as well without changing final persisted bytes. */
 OK(FN(RegCreateKeyEx)(ROOT,T("Software\\Hi5RegistryTemp"),0,0,0,0x2001f,0,&h,&disp)==0&&disp==1,35);
 OK(FN(RegSetValueEx)(h,T(""),0,4,&v,4)==0,36);
 OK(FN(RegDeleteValue)(h,T(""))==0&&RegCloseKey(h)==0,37);
 OK(FN(RegDeleteKey)(ROOT,T("Software\\Hi5RegistryTemp"))==0,38);
#endif
 ExitProcess(73);
}

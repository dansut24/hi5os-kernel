/* Native Type 1 DLL action: UINT __stdcall action(MSIHANDLE). */
typedef unsigned int U;
typedef unsigned short W;
#define API __declspec(dllimport) __stdcall
API U MsiGetPropertyA(U,const char*,char*,U*);
API U MsiGetPropertyW(U,const W*,W*,U*);
API U MsiSetPropertyA(U,const char*,const char*);
API U MsiSetPropertyW(U,const W*,const W*);
API void ExitProcess(U);
#define OK(x,n) do{if(!(x))return n;}while(0)
U __stdcall Hi5Action(U h){
    char b[32];W w[32];U n=0;
    OK(MsiGetPropertyA(h,"INPUT",0,&n)==234&&n==7,101);
    n=4;OK(MsiGetPropertyA(h,"INPUT",b,&n)==234&&n==7&&b[0]=='p'&&b[2]=='y'&&b[3]==0,102);
    n=32;OK(MsiGetPropertyW(h,L"INPUT",w,&n)==0&&n==7&&w[0]=='p'&&w[6]=='d'&&w[7]==0,103);
    n=32;OK(MsiGetPropertyA(h,"MISSING",b,&n)==0&&n==0&&b[0]==0,104);
    OK(MsiSetPropertyA(0,"RESULT","bad")==6,105);
    OK(MsiSetPropertyA(h,"HI5PROFILE","bad")==5,106);
    OK(MsiSetPropertyA(h,"RESULT","stage")==0,107);
    OK(MsiSetPropertyW(h,L"RESULT",L"native-ok")==0,108);
    n=32;OK(MsiGetPropertyA(h,"RESULT",b,&n)==0&&n==9&&b[0]=='n'&&b[8]=='k'&&b[9]==0,109);
    n=32;OK(MsiGetPropertyA(h,"MODE",b,&n)==0,110);
    if(b[0]=='F')return 1603;
    if(b[0]=='E'){ExitProcess(0);return 111;}
    if(b[0]=='X'){__asm__ volatile("ud2");return 112;}
    return 0;
}

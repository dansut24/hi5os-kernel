/* Trusted independently linked x86-64 Hi5OS user-mode worker ABI fixture.
 * No engine yet; exercises >512KiB text span, >64KiB BSS and stack, private arena. */
typedef unsigned long long u64;
extern int hi5_libc_probe(void);
__attribute__((section(".data.marker"))) static volatile u64 marker=0x12345678ULL;
static volatile unsigned char bss[128*1024];
static inline u64 call(u64 op,u64 arg){
    register u64 a __asm__("rax")=op;
    register u64 c __asm__("rcx")=arg;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c)::"memory","cc");return a;
}
static inline u64 transfer(u64 op,u64 off,u64 len){
    register u64 a __asm__("rax")=op;
    register u64 c __asm__("rcx")=off;
    register u64 d __asm__("rdx")=len;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c),"+d"(d)::"memory","cc");return a;
}
/* Actual guest anonymous memory checks; use volatile accesses to force loads/stores. */
static int mapping_probe(void){
    const u64 err=~0ULL;
    if(call(17,0)!=err||call(17,2049)!=err||call(18,0)!=err)return 0;
    u64 a=call(17,513),b=call(17,17),c=call(17,1);
    if(a!=0x100c00000ULL||b!=0x101600000ULL||c!=0x102000000ULL||call(17,1)!=err)return 0;
    volatile unsigned char *x=(volatile unsigned char*)a,*y=(volatile unsigned char*)b,*z=(volatile unsigned char*)c;
    if(x[0]||x[513*4096-1]||y[0]||y[17*4096-1]||z[0])return 0;
    x[0]=0x17;x[513*4096-1]=0x42;y[0]=0x68;y[17*4096-1]=0x91;z[0]=0x32;
    if(call(18,b+4096)!=err||call(18,b)!=0||call(18,b)!=err)return 0;
    u64 d=call(17,17);
    if(d!=b)return 0;
    volatile unsigned char *w=(volatile unsigned char*)d;
    for(u64 i=0;i<17*4096;i++)if(w[i])return 0;
    if(x[0]!=0x17||x[513*4096-1]!=0x42||z[0]!=0x32)return 0;
    return call(18,a)==0&&call(18,d)==0&&call(18,c)==0;
}
__attribute__((section(".far_text"),noinline,used)) static u64 far_probe(volatile unsigned char *s){
    s[0]=11;s[73727]=22;return (u64)s[0]+s[73727];
}
__attribute__((section(".text.entry"),noreturn,used)) void hi5_entry(void){
    volatile unsigned char stack[73728];
    u64 code=250;
    if(marker==0x12345678ULL&&bss[0]==0&&bss[sizeof(bss)-1]==0&&call(9,0)==2&&call(999,0)==~0ULL){
        bss[sizeof(bss)-1]=42;
        code=251;
        if(far_probe(stack)==33&&stack[73727]==22&&bss[sizeof(bss)-1]==42){
            u64 addr=call(12,513);code=252;
            if(addr==0x100200000ULL){
                volatile unsigned char *p=(volatile unsigned char*)addr;
                if(p[0]==0&&p[513*4096-1]==0){p[0]=7;p[513*4096-1]=19;
                    if(p[0]+p[513*4096-1]==26){
                        const u64 n=1024*1024;
                        code=253;
                        if(call(14,0)==n && transfer(15,~0ULL,n)==~0ULL &&
                           transfer(15,0,n-1)==~0ULL && transfer(16,0,n)==~0ULL &&
                           transfer(15,0,n)==n && call(14,0)==~0ULL &&
                           transfer(15,0,n)==~0ULL){
                            code=254;
                            u64 i;
                            for(i=0;i<n;i++){
                                unsigned char expected=(unsigned char)(i^(i>>8));
                                if(p[i]!=expected)break;
                                p[i]=expected^0xa5;
                            }
                            if(i==n && transfer(16,~0ULL,n)==~0ULL &&
                               transfer(16,0,n+1)==~0ULL && transfer(16,0,n)==n &&
                               transfer(16,0,n)==~0ULL && call(13,addr)==0){
                                code=255;
                                if(mapping_probe()){
                                    code=256;
                                    if(hi5_libc_probe()){
                                        marker=0x483542524f575345ULL;code=75;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    call(1,code);__asm__ volatile("ud2");__builtin_unreachable();
}

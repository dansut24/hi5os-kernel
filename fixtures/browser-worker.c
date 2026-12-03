/* Trusted independently linked x86-64 Hi5OS user-mode worker ABI fixture.
 * No engine yet; exercises >512KiB text span, >64KiB BSS and stack, private arena. */
typedef unsigned long long u64;
__attribute__((section(".data.marker"))) static volatile u64 marker=0x12345678ULL;
static volatile unsigned char bss[128*1024];
static inline u64 call(u64 op,u64 arg){
    register u64 a __asm__("rax")=op;
    register u64 c __asm__("rcx")=arg;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c)::"memory","cc");return a;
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
                    if(p[0]+p[513*4096-1]==26&&call(13,addr)==0){marker=0x483542524f575345ULL;code=75;}
                }
            }
        }
    }
    call(1,code);__asm__ volatile("ud2");__builtin_unreachable();
}

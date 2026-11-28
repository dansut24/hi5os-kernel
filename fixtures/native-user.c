/* Hi5OS native ABI 2, independent C fixture. No Linux syscalls. */
typedef unsigned long long u64;
__attribute__((section(".data.marker"))) static volatile u64 marker = 0x12345678ULL;
static volatile unsigned char zeros[8192];
static inline u64 call(u64 op,u64 arg) {
    register u64 a __asm__("rax")=op;
    register u64 c __asm__("rcx")=arg;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c)::"memory","cc");
    return a;
}
__attribute__((noinline,used,aligned(4096),section(".text.far"))) static u64 far_probe(volatile unsigned char *p) {
    p[0]=31; p[8191]=42;
    return (u64)p[0]+p[8191];
}
__attribute__((noreturn,used,section(".text.entry"))) void hi5_entry(void) {
    volatile unsigned char stack[8192];
    u64 result=255;
    if(marker==0x12345678ULL && call(9,0)==2 && call(6,0)>=100 && call(999,0)==~0ULL){
        u64 before=call(8,0);
        if(call(3,3)==0 && call(8,0)-before>=3){
            result=254;
            if(zeros[0]==0 && zeros[8191]==0){
                zeros[8191]=19; u64 stack_result=far_probe(stack);
                result=253;
                if(stack_result==73 && zeros[8191]==19 && stack[0]==31 && stack[8191]==42 && call(10,17)==~0ULL){
                    u64 addr=call(10,3);
                    result=252;
                    if(addr==0x100040000ULL){
                        volatile unsigned char *mem=(volatile unsigned char*)addr;
                        if(mem[0]==0 && mem[12287]==0 && call(10,1)==~0ULL){
                            mem[0]=11; mem[12287]=22;
                            if(mem[0]==11 && mem[12287]==22 && call(11,addr)==0 && call(11,addr)==~0ULL && call(10,3)==addr && mem[0]==0 && mem[12287]==0 && call(11,addr)==0){
                                marker=0x4835454c46ULL; result=73;
                            }
                        }
                    }
                }
            }
        }
    }
    call(1,result);
    __asm__ volatile("ud2");
    __builtin_unreachable();
}

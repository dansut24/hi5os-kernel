/* Hi5OS native ABI 1, independently compiled freestanding C. */
typedef unsigned long long u64;
volatile u64 marker = 0x12345678ULL;
static inline u64 call(u64 op,u64 arg) {
    register u64 a __asm__("rax")=op;
    register u64 c __asm__("rcx")=arg;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c)::"memory","cc");
    return a;
}
__attribute__((noreturn,used,section(".text.entry"))) void hi5_entry(void) {
    u64 result=255;
    if(marker==0x12345678ULL && call(9,0)==1 && call(6,0)>=100 && call(999,0)==~0ULL){
        u64 before=call(8,0);
        if(call(3,3)==0 && call(8,0)-before>=3){
            marker=0x4835454c46ULL;
            result=73;
        }
    }
    call(1,result);
    __asm__ volatile("ud2");
    __builtin_unreachable();
}

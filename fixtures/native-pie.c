/* Independent ET_DYN fixture: the volatile pointer needs a loader relocation. */
typedef unsigned long long u64;
static volatile u64 target=0x4835504945ULL;
static volatile u64 *volatile pointer=&target;
__attribute__((noreturn,section(".text.entry"))) void hi5_entry(void){
    volatile u64 *p=pointer;
    u64 code=77;
    if(p==&target && *p==0x4835504945ULL){*p=0x12345678; if(target==0x12345678)code=76;}
    register u64 a __asm__("rax")=1;
    register u64 c __asm__("rcx")=code;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c)::"memory","cc");
    __asm__ volatile("ud2");__builtin_unreachable();
}

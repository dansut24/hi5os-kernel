/* Trusted independently linked x86-64 Hi5OS user-mode worker ABI fixture.
 * No engine yet; exercises >512KiB text span, >64KiB BSS and stack, private arena. */
typedef unsigned long long u64;
#include <stddef.h>
extern void *malloc(size_t);
extern void *calloc(size_t,size_t);
extern void *realloc(void *,size_t);
extern void free(void *);
extern int hi5_libc_probe(void);
extern int hi5_cpp_probe(void);
extern void hi5_cpp_init(void);
extern int *__errno_location(void);
#include <stdint.h>
extern uint64_t hi5_monotonic_ns(void);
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
/* One secondary thread with explicit exit and guarded stack. */
static unsigned int sync_word;
static inline u64 join_poll(u64 *code){
    register u64 a __asm__("rax")=20;
    register u64 c __asm__("rcx")=1;
    register u64 d __asm__("rdx")=0;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c),"+d"(d)::"memory","cc");
    *code=d;return a;
}
__attribute__((noreturn,noinline,used)) static void child(u64 arg){
    volatile unsigned char stack[4096];
    stack[0]=17;stack[4095]=29;
    u64 code=81;
    if((u64)&stack[0]>=0x1001e2000ULL&&(u64)&stack[4095]<0x1001f2000ULL&&arg==0x4835&&
       call(17,1)==~0ULL&&call(19,0)==~0ULL&&call(20,1)==~0ULL){
        __atomic_store_n(&sync_word,1,__ATOMIC_RELEASE);
        for(unsigned i=0;i<20;i++){
            if(__atomic_load_n(&sync_word,__ATOMIC_ACQUIRE)==2){
                if(stack[0]==17&&stack[4095]==29){__atomic_store_n(&sync_word,3,__ATOMIC_RELEASE);code=77;}
                break;
            }
            call(3,1);
        }
    }
    call(1,code);__asm__ volatile("ud2");__builtin_unreachable();
}
__attribute__((noreturn,noinline,used)) static void child_fault(u64 arg){
    (void)arg;
    volatile unsigned char *guard=(volatile unsigned char*)0x1001e1000ULL;
    call(1,*guard);__asm__ volatile("ud2");__builtin_unreachable();
}
static int thread_probe(void){
    const u64 err=~0ULL;u64 code=0;
    if(join_poll(&code)!=err||transfer(19,0,0)!=err||transfer(19,0x100180000ULL,0)!=err)return 0;
    __atomic_store_n(&sync_word,0,__ATOMIC_RELEASE);
    if(transfer(19,(u64)child,0x4835)!=1||transfer(19,(u64)child,0)!=err)return 0;
    int saw_ready=0,joined=0;
    for(unsigned i=0;i<30;i++){
        if(__atomic_load_n(&sync_word,__ATOMIC_ACQUIRE)==1){
            if(join_poll(&code)!=0)return 0;
            __atomic_store_n(&sync_word,2,__ATOMIC_RELEASE);saw_ready=1;
        }
        u64 state=join_poll(&code);
        if(state==1){joined=code==77;break;}
        if(state!=0)return 0;
        call(3,1);
    }
    if(!saw_ready||!joined||__atomic_load_n(&sync_word,__ATOMIC_ACQUIRE)!=3||join_poll(&code)!=err)return 0;
    if(transfer(19,(u64)child_fault,0)!=1)return 0;
    for(unsigned i=0;i<30;i++){
        u64 state=join_poll(&code);
        if(state==2)return code==err&&join_poll(&code)==err;
        if(state!=0)return 0;
        call(3,1);
    }
    return 0;
}
/* Exercise contention and cross-thread ownership transfer using atomics.
 * Both live threads allocate; the original thread guard tests remain intact. */
static unsigned char *handoff;
static int wait_word(unsigned value){
    for(unsigned i=0;i<100;i++){
        if(__atomic_load_n(&sync_word,__ATOMIC_ACQUIRE)==value)return 1;
        call(3,1);
    }
    return 0;
}
__attribute__((noreturn,noinline,used)) static void alloc_child(u64 arg){
    u64 code=91;
    if(arg==1&&call(21,0)==0&&call(22,0)==~0ULL&&call(17,1)==~0ULL){
        __atomic_store_n(&sync_word,10,__ATOMIC_RELEASE);
        if(wait_word(11)){
            unsigned char *p=calloc(1,96*1024);
            if(p&&p[0]==0&&p[96*1024-1]==0){
                p[0]=0xa3;p[96*1024-1]=0x5c;
                if(handoff&&handoff[0]==0x21&&handoff[4095]==0x43){
                    free(handoff);handoff=p;
                    __atomic_store_n(&sync_word,12,__ATOMIC_RELEASE);
                    if(wait_word(13))code=78;
                }
            }
        }
    }
    call(1,code);__asm__ volatile("ud2");__builtin_unreachable();
}
__attribute__((noreturn,noinline,used)) static void lock_fault(u64 arg){
    (void)arg;
    if(call(21,0)!=1){call(1,92);__builtin_unreachable();}
    volatile unsigned char *guard=(volatile unsigned char*)0x1001e1000ULL;
    call(1,*guard);__asm__ volatile("ud2");__builtin_unreachable();
}
static int allocator_thread_probe(void){
    const u64 err=~0ULL;u64 code=0;
    unsigned char *p=malloc(4096);
    if(!p)return 0;
    p[0]=0x21;p[4095]=0x43;handoff=p;
    __atomic_store_n(&sync_word,0,__ATOMIC_RELEASE);
    if(call(21,0)!=1||call(21,0)!=err||transfer(19,(u64)alloc_child,1)!=1)return 0;
    if(!wait_word(10)||call(22,0)!=0)return 0;
    __atomic_store_n(&sync_word,11,__ATOMIC_RELEASE);
    unsigned char *q=malloc(32768);
    if(!q)return 0;
    q[0]=0x71;q[32767]=0x82;
    if(!wait_word(12)||handoff[0]!=0xa3||handoff[96*1024-1]!=0x5c)return 0;
    unsigned char *grown=realloc(handoff,128*1024);
    if(!grown||grown[0]!=0xa3||grown[96*1024-1]!=0x5c||q[0]!=0x71||q[32767]!=0x82)return 0;
    free(grown);free(q);handoff=0;
    __atomic_store_n(&sync_word,13,__ATOMIC_RELEASE);
    int joined=0;
    for(unsigned i=0;i<100;i++){
        u64 state=join_poll(&code);
        if(state==1){joined=code==78;break;}
        if(state!=0)return 0;
        call(3,1);
    }
    if(!joined||call(22,0)!=err||transfer(19,(u64)lock_fault,0)!=1)return 0;
    for(unsigned i=0;i<100;i++){
        u64 state=join_poll(&code);
        if(state==2)return code==err&&call(21,0)==err&&call(17,1)==err&&malloc(16)==0;
        if(state!=0)return 0;
        call(3,1);
    }
    return 0;
}
/* Verify actual FS-based thread-local data over scheduler switches and reuse. */
static inline u64 tls_self(void){
    u64 n;__asm__ volatile("movq %%fs:0,%0":"=r"(n)::"memory");return n;
}
static inline u64 tls_cookie(void){
    u64 n;__asm__ volatile("movq %%fs:16,%0":"=r"(n)::"memory");return n;
}
static inline void tls_set(u64 n){
    __asm__ volatile("movq %0,%%fs:16"::"r"(n):"memory");
}
__attribute__((noreturn,noinline,used)) static void tls_child(u64 arg){
    u64 code=93;
    if(call(23,0)==0x1001f6000ULL&&tls_self()==0x1001f6000ULL&&
       (u64)__errno_location()==tls_self()+8&&*__errno_location()==0&&tls_cookie()==0){
        *__errno_location()=41;tls_set(arg);
        __atomic_store_n(&sync_word,20,__ATOMIC_RELEASE);
        if(wait_word(21)&&tls_cookie()==arg&&*__errno_location()==41&&tls_self()==0x1001f6000ULL){
            code=79;
        }
    }
    call(1,code);__asm__ volatile("ud2");__builtin_unreachable();
}
static int tls_probe(void){
    u64 code=0;
    if(call(23,0)!=0x1001f4000ULL||call(23,1)!=~0ULL||tls_self()!=0x1001f4000ULL||
       (u64)__errno_location()!=tls_self()+8||*__errno_location()!=0||tls_cookie()!=0)return 0;
    *__errno_location()=17;tls_set(0x4835);
    for(unsigned run=0;run<2;run++){
        __atomic_store_n(&sync_word,0,__ATOMIC_RELEASE);
        if(transfer(19,(u64)tls_child,0x1234+run)!=1||!wait_word(20))return 0;
        uint64_t t=hi5_monotonic_ns();call(3,2);
        if(hi5_monotonic_ns()<t||tls_self()!=0x1001f4000ULL||tls_cookie()!=0x4835||*__errno_location()!=17)return 0;
        __atomic_store_n(&sync_word,21,__ATOMIC_RELEASE);
        int joined=0;
        for(unsigned i=0;i<100;i++){
            u64 state=join_poll(&code);
            if(state==1){joined=code==79;break;}
            if(state!=0)return 0;
            call(3,1);
        }
        if(!joined||tls_cookie()!=0x4835||*__errno_location()!=17)return 0;
    }
    return 1;
}
/* A child must fault on a write into an explicitly read-only mapping.
 * Then the parent must restore RW, retain the data and cleanly unmap. */
__attribute__((noreturn,noinline,used)) static void protect_child(u64 addr){
    volatile unsigned char *p=(volatile unsigned char*)addr;
    if(p[0]!=0x37||p[8191]!=0x48){call(1,94);__builtin_unreachable();}
    p[8191]=0x99;
    call(1,95);__builtin_unreachable();
}
static int protection_probe(void){
    const u64 err=~0ULL;u64 code=0;
    u64 a=call(17,2);
    if(a==err)return 0;
    volatile unsigned char *p=(volatile unsigned char*)a;
    p[0]=0x37;p[8191]=0x48;
    if(transfer(24,a+4096,1)!=err||transfer(24,a,0)!=err||
       transfer(24,a,5)!=err||transfer(24,a,7)!=err||transfer(24,a,1)!=0||
       p[0]!=0x37||p[8191]!=0x48||transfer(19,(u64)protect_child,a)!=1)return 0;
    int faulted=0;
    for(unsigned i=0;i<100;i++){
        u64 state=join_poll(&code);
        if(state==2){faulted=code==err;break;}
        if(state!=0)return 0;
        call(3,1);
    }
    if(!faulted||p[8191]!=0x48||transfer(24,a,3)!=0)return 0;
    p[8191]=0x59;
    return p[0]==0x37&&p[8191]==0x59&&call(18,a)==0&&transfer(24,a,1)==err;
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
/* H5JS operation 1 remains the ASCII framing-only handshake. Operation 2
 * invokes the original Rust Hi5Script engine in this private process. */
extern unsigned int hi5script_worker_eval(const unsigned char *,size_t,size_t,size_t,u64 *);
extern unsigned int hi5script_worker_scalar(const unsigned char *,size_t,size_t,size_t,unsigned char *,size_t,unsigned int *);
extern unsigned int hi5script_worker_dom(const unsigned char *,size_t,size_t,size_t,unsigned char *,size_t,unsigned int *);
extern unsigned int hi5script_worker_session(const unsigned char *,size_t,size_t,size_t,unsigned char *,size_t,unsigned int *);
static unsigned int wire32(const unsigned char *p){
    return (unsigned int)p[0]|((unsigned int)p[1]<<8)|((unsigned int)p[2]<<16)|((unsigned int)p[3]<<24);
}
static void put32(unsigned char *p,unsigned int n){
    for(unsigned i=0;i<4;i++)p[i]=(unsigned char)(n>>(8*i));
}
/* Keep the same address space and allocator alive for the local demo.
 * No new request is accepted by the kernel until its previous reply is taken.
 * The kernel owns the lifetime and may terminate this worker at any point. */
__attribute__((noreturn,noinline)) static void persistent_probe(u64 addr,u64 n){
    unsigned char *p=(unsigned char*)addr;
    unsigned char *out=p+24640;
    u64 heap=call(17,256),code=79;
    if(heap!=~0ULL){
        for(;;){
            unsigned int id=n>=12?wire32(p+8):0,written=0;
            unsigned int status=hi5script_worker_session(p,(size_t)n,(size_t)heap,1024*1024,out,16384,&written);
            if((status==7&&(written<4||written>16384))||(status!=7&&written!=0))break;
            p[0]='H';p[1]='5';p[2]='J';p[3]='R';p[4]=1;p[5]=(unsigned char)status;p[6]=0;p[7]=0;
            put32(p+8,id);put32(p+12,written);
            for(unsigned int i=0;i<written;i++)p[16+i]=out[i];
            if(transfer(16,0,16+written)!=16+written)break;
            if(status!=7){code=77;break;}
            do{
                n=call(14,0);
                if(n==~0ULL)call(3,1);
            }while(n==~0ULL);
            if(n<20||n>16404||transfer(15,0,n)!=n)break;
        }
        if(call(18,heap)!=0)code=79;
    }
    if(call(13,addr)!=0)code=79;
    call(1,code);__asm__ volatile("ud2");__builtin_unreachable();
}
__attribute__((noreturn,noinline)) static void script_wire_probe(u64 n){
    u64 code=76;
    if(n>0&&n<=24598){
        u64 addr=call(12,11);
        if(addr==0x100200000ULL){
            unsigned char *p=(unsigned char*)addr;
            if(transfer(15,0,n)==n){
                if(n>=20&&p[5]==5)persistent_probe(addr,n);
                unsigned int id=n>=12?wire32(p+8):0;
                int valid=n>=20&&p[0]=='H'&&p[1]=='5'&&p[2]=='J'&&p[3]=='S'&&
                    p[4]==1&&p[5]==1&&p[6]==0&&p[7]==0&&id!=0&&
                    wire32(p+12)>0&&wire32(p+12)<=50000&&wire32(p+16)>0&&
                    wire32(p+16)<=8192&&n==20ULL+wire32(p+16);
                if(valid)for(u64 i=20;i<n;i++)if(p[i]>=128||p[i]==0){valid=0;break;}
                unsigned int status=valid?0:1;
                u64 bits=0,out_len=16;
                unsigned int scalar_len=0;
                unsigned char *scalar=p+24640;
                if(n>=6&&p[5]==2){
                    u64 heap=call(17,256);
                    if(heap==~0ULL){call(1,79);__builtin_unreachable();}
                    status=hi5script_worker_eval(p,(size_t)n,(size_t)heap,1024*1024,&bits);
                    if(call(18,heap)!=0){call(1,79);__builtin_unreachable();}
                    if(status==2)out_len=24;
                }else if(n>=6&&p[5]==3){
                    u64 heap=call(17,256);
                    if(heap==~0ULL){call(1,79);__builtin_unreachable();}
                    status=hi5script_worker_scalar(p,(size_t)n,(size_t)heap,1024*1024,scalar,4097,&scalar_len);
                    if(call(18,heap)!=0){call(1,79);__builtin_unreachable();}
                    if(status==6){
                        if(scalar_len==0||scalar_len>4097){call(1,79);__builtin_unreachable();}
                        out_len=16+scalar_len;
                    }else if(scalar_len!=0){call(1,79);__builtin_unreachable();}
                }else if(n>=6&&p[5]==4){
                    u64 heap=call(17,256);
                    if(heap==~0ULL){call(1,79);__builtin_unreachable();}
                    status=hi5script_worker_dom(p,(size_t)n,(size_t)heap,1024*1024,scalar,16384,&scalar_len);
                    if(call(18,heap)!=0){call(1,79);__builtin_unreachable();}
                    if(status==7){
                        if(scalar_len<4||scalar_len>16384){call(1,79);__builtin_unreachable();}
                        out_len=16+scalar_len;
                    }else if(scalar_len!=0){call(1,79);__builtin_unreachable();}
                }
                p[0]='H';p[1]='5';p[2]='J';p[3]='R';p[4]=1;p[5]=(unsigned char)status;p[6]=0;p[7]=0;
                put32(p+8,id);put32(p+12,(unsigned int)(out_len-16));
                if(status==2)for(unsigned i=0;i<8;i++)p[16+i]=(unsigned char)(bits>>(8*i));
                if(status==6||status==7)for(unsigned i=0;i<scalar_len;i++)p[16+i]=scalar[i];
                if(transfer(16,0,out_len)==out_len&&transfer(16,0,out_len)==~0ULL&&call(13,addr)==0)code=77;
            }
        }
    }
    call(1,code);__asm__ volatile("ud2");__builtin_unreachable();
}
__attribute__((noreturn,noinline)) static void legacy_probe(void){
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
                                if(mapping_probe()&&protection_probe()){
                                    code=256;
                                    if(hi5_libc_probe()&&hi5_cpp_probe()){
                                        code=257;
                                        if(thread_probe()){
                                            code=258;
                                            if(tls_probe()){
                                                code=259;
                                                if(allocator_thread_probe()){marker=0x483542524f575345ULL;code=75;}
                                            }
                                        }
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

__attribute__((section(".text.entry"),noreturn,used)) void hi5_entry(void){
    hi5_cpp_init();
    u64 request_len=call(14,0);
    if(request_len!=1024*1024)script_wire_probe(request_len);
    legacy_probe();
}

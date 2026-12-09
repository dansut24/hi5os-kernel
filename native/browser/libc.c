/* Bounded freestanding C runtime for the trusted Hi5OS CPL3 browser worker.
 * Allocator serialized by kernel-owned per-worker lock. No filesystem/network/JIT privileges.
 * This is a bootstrap allocator and memory/string subset, not a complete libc. */
#include <stddef.h>
#include <stdint.h>

#define PAGE 4096UL
#define MAX_MAP (2048UL * PAGE)
#define MIN_MAP (16UL * PAGE)
#define REGIONS 8
#define LEGACY_REGIONS 3
#define ALIGN 16UL
#define ERR UINT64_MAX

static uint64_t h5_call(uint64_t op,uint64_t arg) {
    register uint64_t a __asm__("rax")=op;
    register uint64_t c __asm__("rcx")=arg;
    __asm__ volatile("int $0x82":"+a"(a),"+c"(c)::"memory","cc");
    return a;
}
/* Fixed native TCB ABI: self pointer at FS:0, errno at FS:8.
 * Not ELF compiler TLS or pthreads. */
int *__errno_location(void){
    uintptr_t base;
    __asm__ volatile("movq %%fs:0,%0":"=r"(base)::"memory");
    return (int*)(base+8);
}
uint64_t hi5_monotonic_ns(void){
    uint64_t ticks=h5_call(8,0);
    return ticks>UINT64_MAX/10000000ULL?UINT64_MAX:ticks*10000000ULL;
}
/* H5_TIME_ABI_BEGIN
 * x86-64 LP64 time ABI used by the pinned QuickJS candidate.
 * Realtime is firmware-derived UTC, seconds resolution; monotonic is 10 ms.
 * No host timezone database, DST, clock setting or other process access. */
struct hi5_timespec {int64_t tv_sec,tv_nsec;};
struct hi5_timeval {int64_t tv_sec,tv_usec;};
struct hi5_tm {int tm_sec,tm_min,tm_hour,tm_mday,tm_mon,tm_year,tm_wday,tm_yday,tm_isdst;long tm_gmtoff;const char *tm_zone;};
_Static_assert(sizeof(struct hi5_timespec)==16 && sizeof(struct hi5_timeval)==16,"LP64 time ABI");
_Static_assert(sizeof(struct hi5_tm)==56 && offsetof(struct hi5_tm,tm_gmtoff)==40 && offsetof(struct hi5_tm,tm_zone)==48,"LP64 tm ABI");
static int clock_error(int e){*__errno_location()=e;return -1;}
int clock_gettime(int id,struct hi5_timespec *out){
    if(!out)return clock_error(22);
    uint64_t t;
    if(id==0){
        t=h5_call(24,0);
        if(t==ERR||t>INT64_MAX)return clock_error(5);
        out->tv_sec=(int64_t)t;out->tv_nsec=0;return 0;
    }
    if(id==1){
        t=h5_call(8,0);
        if(t==ERR)return clock_error(5);
        out->tv_sec=(int64_t)(t/100);out->tv_nsec=(int64_t)(t%100)*10000000;
        return 0;
    }
    return clock_error(22);
}
int gettimeofday(struct hi5_timeval *out,void *zone){
    if(!out||zone)return clock_error(22);
    struct hi5_timespec t;
    if(clock_gettime(0,&t))return -1;
    out->tv_sec=t.tv_sec;out->tv_usec=t.tv_nsec/1000;return 0;
}
/* Proleptic Gregorian conversion, supporting the full ECMAScript Date range.
 * Hi5OS initially exposes UTC as local time; this is an explicit policy. */
struct hi5_tm *localtime_r(const int64_t *input,struct hi5_tm *out){
    if(!input||!out){clock_error(22);return NULL;}
    int64_t seconds=*input;
    if(seconds < -8640000000000LL || seconds > 8640000000000LL){clock_error(75);return NULL;}
    int64_t day=seconds/86400,rem=seconds%86400;
    if(rem<0){day--;rem+=86400;}
    int64_t z=day+719468,era=(z>=0?z:z-146096)/146097;
    unsigned doe=(unsigned)(z-era*146097),yoe=(doe-doe/1460+doe/36524-doe/146096)/365;
    int64_t y=(int64_t)yoe+era*400;
    unsigned doy=doe-(365*yoe+yoe/4-yoe/100),mp=(5*doy+2)/153;
    unsigned m=mp<10?mp+3:mp-9,dom=doy-(153*mp+2)/5+1;
    y+=m<=2;
    static const int cumulative[]={0,31,59,90,120,151,181,212,243,273,304,334};
    int wd=(int)((day+4)%7);if(wd<0)wd+=7;
    int leap=y%4==0&&(y%100!=0||y%400==0);
    *out=(struct hi5_tm){(int)(rem%60),(int)(rem/60%60),(int)(rem/3600),(int)dom,
        (int)m-1,(int)(y-1900),wd,cumulative[m-1]+(int)dom-1+(m>2&&leap),0,0,"UTC"};
    return out;
}
__attribute__((noreturn)) void abort(void){
    h5_call(1,134); /* Existing private worker exit, not a kernel halt. */
    __asm__ volatile("ud2");__builtin_unreachable();
}
/* H5_TIME_ABI_END */
void *memset(void *dst,int c,size_t n) {
    unsigned char *d=dst;
    for(size_t i=0;i<n;i++)d[i]=(unsigned char)c;
    return dst;
}
void *memcpy(void *dst,const void *src,size_t n) {
    unsigned char *d=dst;const unsigned char *s=src;
    for(size_t i=0;i<n;i++)d[i]=s[i];
    return dst;
}
void *memmove(void *dst,const void *src,size_t n) {
    unsigned char *d=dst;const unsigned char *s=src;
    if((uintptr_t)d>(uintptr_t)s && (uintptr_t)d-(uintptr_t)s<n){
        while(n){--n;d[n]=s[n];}
    }else for(size_t i=0;i<n;i++)d[i]=s[i];
    return dst;
}
int memcmp(const void *a,const void *b,size_t n) {
    const unsigned char *x=a,*y=b;
    for(size_t i=0;i<n;i++)if(x[i]!=y[i])return (int)x[i]-(int)y[i];
    return 0;
}
/* LLVM/Rust may lower slice equality to bcmp. Only zero/nonzero is
 * promised; use the existing freestanding byte comparison implementation. */
int bcmp(const void *a,const void *b,size_t n){
    return memcmp(a,b,n);
}
size_t strlen(const char *s){size_t n=0;while(s[n])n++;return n;}
int strcmp(const char *a,const char *b){
    while(*a && *a==*b){a++;b++;}
    return (int)(unsigned char)*a-(int)(unsigned char)*b;
}

/* Portable string/memory helpers needed by the native JavaScript port.
 * Same byte semantics as libc; no OS facilities or ambient privileges. */
void *memchr(const void *src,int ch,size_t n){
    const unsigned char *p=src;
    for(size_t i=0;i<n;i++)if(p[i]==(unsigned char)ch)return (void*)(p+i);
    return NULL;
}
char *strchr(const char *s,int ch){
    const unsigned char wanted=(unsigned char)ch;
    for(;;s++){if((unsigned char)*s==wanted)return (char*)s;if(!*s)return NULL;}
}
char *strrchr(const char *s,int ch){
    const char *last=NULL;const unsigned char wanted=(unsigned char)ch;
    do{if((unsigned char)*s==wanted)last=s;}while(*s++);
    return (char*)last;
}
int strncmp(const char *a,const char *b,size_t n){
    for(size_t i=0;i<n;i++){
        const unsigned char x=(unsigned char)a[i],y=(unsigned char)b[i];
        if(x!=y)return (int)x-(int)y;
        if(!x)return 0;
    }
    return 0;
}
size_t strnlen(const char *s,size_t n){
    size_t i=0;while(i<n&&s[i])i++;return i;
}
char *strstr(const char *haystack,const char *needle){
    if(!*needle)return (char*)haystack;
    for(;*haystack;haystack++){
        size_t i=0;while(needle[i]&&haystack[i]&&haystack[i]==needle[i])i++;
        if(!needle[i])return (char*)haystack;
    }
    return NULL;
}

typedef struct {size_t span,requested;} Block; /* requested==0: free */
typedef struct {unsigned char *base;size_t bytes;} Region;
_Static_assert(sizeof(Block)==ALIGN,"aligned allocation header");
static Region regions[REGIONS];
/* Private live QuickJS allocator tuning; boot and legacy probes keep 64 KiB. */
static size_t region_minimum=MIN_MAP;
static size_t region_limit=LEGACY_REGIONS;
void hi5_libc_browser_region_minimum(size_t bytes){if(bytes==2*1024*1024UL||bytes==4*1024*1024UL||bytes==8*1024*1024UL)region_minimum=bytes;}
void hi5_libc_browser_large_heap(void){region_limit=REGIONS;}

static int allocator_lock(void){
    for(unsigned i=0;i<100;i++){
        uint64_t state=h5_call(21,0);
        if(state==1)return 1;
        if(state!=0)return 0;
        h5_call(3,1);
    }
    return 0;
}
static void allocator_unlock(void){
    if(h5_call(22,0)!=0){h5_call(1,258);__asm__ volatile("ud2");__builtin_unreachable();}
}

static void *take(Region *r,size_t n,size_t aligned){
    if(!r->base)return NULL;
    for(size_t off=0;off<r->bytes;){
        Block *b=(Block*)(r->base+off);
        if(!b->span || b->span>r->bytes-off-sizeof(Block))return NULL;
        if(!b->requested && b->span>=aligned){
            if(b->span-aligned>=sizeof(Block)+ALIGN){
                Block *next=(Block*)((unsigned char*)(b+1)+aligned);
                next->span=b->span-aligned-sizeof(Block);
                next->requested=0;b->span=aligned;
            }
            b->requested=n;return b+1;
        }
        off+=sizeof(Block)+b->span;
    }
    return NULL;
}
static void *malloc_locked(size_t n){
    if(!n)n=1;
    if(n>MAX_MAP-sizeof(Block))return NULL;
    size_t aligned=(n+ALIGN-1)&~(ALIGN-1);
    if(aligned>MAX_MAP-sizeof(Block))return NULL;
    for(size_t i=0;i<REGIONS;i++){
        void *p=take(&regions[i],n,aligned);if(p)return p;
    }
    for(size_t i=0;i<region_limit;i++)if(!regions[i].base){
        size_t bytes=(aligned+sizeof(Block)+PAGE-1)&~(PAGE-1);
        if(bytes<region_minimum)bytes=region_minimum;
        uint64_t addr=h5_call(17,bytes/PAGE);
        if(addr==ERR)return NULL;
        regions[i]=(Region){(unsigned char*)(uintptr_t)addr,bytes};
        Block *b=(Block*)regions[i].base;b->span=bytes-sizeof(Block);b->requested=0;
        return take(&regions[i],n,aligned);
    }
    return NULL;
}
static Block *find(void *p,Region **out){
    if(!p)return NULL;
    for(size_t i=0;i<REGIONS;i++){
        Region *r=&regions[i];
        if(!r->base)continue;
        uintptr_t a=(uintptr_t)p,base=(uintptr_t)r->base;
        if(a<base || a-base>=r->bytes)continue;
        for(size_t off=0;off<r->bytes;){
            Block *b=(Block*)(r->base+off);
            if(!b->span||b->span>r->bytes-off-sizeof(Block))return NULL;
            if((void*)(b+1)==p&&b->requested){*out=r;return b;}
            off+=sizeof(Block)+b->span;
        }
    }
    return NULL;
}
/* QuickJS-NG cutils.h uses malloc_usable_size for allocation accounting.
 * Return the actual private, aligned live block span; never expose headers,
 * another process's allocation, or bytes beyond the allocation. */
size_t malloc_usable_size(void *p){
    if(!p||!allocator_lock())return 0;
    Region *r=NULL;Block *b=find(p,&r);
    size_t n=b?b->span:0;
    allocator_unlock();
    return n;
}
static void free_locked(void *p){
    Region *r=NULL;Block *b=find(p,&r);if(!b)return;
    memset(b+1,0,b->span);b->requested=0;
    for(size_t off=0;off<r->bytes;){
        Block *x=(Block*)(r->base+off);
        size_t next=off+sizeof(Block)+x->span;
        if(!x->requested&&next<r->bytes){
            Block *y=(Block*)(r->base+next);
            if(!y->requested){x->span+=sizeof(Block)+y->span;continue;}
        }
        off=next;
    }
    Block *first=(Block*)r->base;
    if(!first->requested&&first->span==r->bytes-sizeof(Block)){
        if(h5_call(18,(uintptr_t)r->base)==0)*r=(Region){0,0};
    }
}
void *malloc(size_t n){
    if(!allocator_lock())return NULL;
    void *p=malloc_locked(n);allocator_unlock();return p;
}
void free(void *p){
    if(!p)return;
    if(!allocator_lock())return;
    free_locked(p);allocator_unlock();
}
void *calloc(size_t n,size_t size){
    if(size&&n>SIZE_MAX/size)return NULL;
    size_t bytes=n*size;void *p=malloc(bytes);
    if(p)memset(p,0,bytes);
    return p;
}
void *realloc(void *p,size_t n){
    if(!p)return malloc(n);
    if(!allocator_lock())return NULL;
    void *q=NULL;
    if(!n){free_locked(p);}
    else{
        Region *r=NULL;Block *b=find(p,&r);
        if(b){
            if(n<=b->span){b->requested=n;q=p;}
            else{
                q=malloc_locked(n);
                if(q){memcpy(q,p,b->requested);free_locked(p);}
            }
        }
    }
    allocator_unlock();return q;
}

/* Called from the real CPL3 worker after the original mapping/IPC tests. */
int hi5_libc_probe(void){
    /* Test equal, unequal, embedded NUL and zero-length comparisons. */
    static const unsigned char equal_a[]={0,1,0,255};
    static const unsigned char equal_b[]={0,1,0,255};
    static const unsigned char different[]={0,1,0,254};
    if(bcmp(equal_a,equal_b,sizeof equal_a)!=0||
       bcmp(equal_a,different,sizeof equal_a)==0||
       bcmp(equal_a,different,3)!=0||
       bcmp(equal_a,different,0)!=0)return 0;
    static const char words[]="Hi5Browser Hi5OS";
    static const unsigned char raw[]={0,255,17,255};
    if(memchr(raw,255,4)!=(void*)(raw+1)||memchr(raw,17,2)!=NULL||memchr(raw,0,0)!=NULL||
       strchr(words,'5')!=words+2||strchr(words,0)!=words+16||strchr(words,'z')!=NULL||
       strrchr(words,'5')!=words+13||strrchr(words,0)!=words+16||strrchr(words,'z')!=NULL||
       strncmp("Hi5","Hi5OS",3)!=0||strncmp("Hi5","Hi5OS",4)>=0||
       strncmp("\xff","\x01",1)<=0||strncmp("x","y",0)!=0||
       strnlen(words,5)!=5||strnlen(words,32)!=16||strnlen(words,0)!=0||
       strstr(words,"Browser")!=words+3||strstr(words,"Hi5OS")!=words+11||
       strstr(words,"")==NULL||strstr(words,"Hi5OS!")!=NULL)return 0;
    unsigned char v[16];memset(v,0x31,sizeof v);
    memcpy(v,"abcdef",6);memmove(v+1,v,6);
    if(memcmp(v,"aabcdef",7)||v[7]!=0x31)return 0;
    memmove(v,v+1,6);
    if(memcmp(v,"abcdef",6)||strlen("Hi5OS")!=5||strcmp("Hi5OS","Hi5OS")||strcmp("a","b")>=0)return 0;
    unsigned char *p[96];
    for(size_t i=0;i<96;i++){
        size_t n=17*i+1;p[i]=malloc(n);
        if(!p[i]||((uintptr_t)p[i]&15))return 0;
        size_t usable=malloc_usable_size(p[i]);
        if(usable<n||usable>MAX_MAP-sizeof(Block)||usable%ALIGN)return 0;
        memset(p[i],(int)(i+1),n);
    }
    for(size_t i=0;i<96;i++)for(size_t j=0;j<17*i+1;j++)if(p[i][j]!=(unsigned char)(i+1))return 0;
    for(size_t i=0;i<96;i+=2)free(p[i]);
    for(size_t i=1;i<96;i+=2){if(p[i][17*i]!=(unsigned char)(i+1))return 0;free(p[i]);}
    unsigned char *a=calloc(256,1024);
    if(!a||malloc_usable_size(a)<256*1024||malloc_usable_size(NULL)!=0)return 0;
    for(size_t i=0;i<256*1024;i++)if(a[i])return 0;
    a[0]=13;a[256*1024-1]=79;
    if(realloc(a,SIZE_MAX)!=NULL||a[0]!=13||a[256*1024-1]!=79)return 0;
    unsigned char *b=realloc(a,512*1024);
    if(!b||malloc_usable_size(b)<512*1024||b[0]!=13||b[256*1024-1]!=79)return 0;
    free(b);free(NULL);
    volatile size_t huge=SIZE_MAX;
    if(calloc(huge,2)!=NULL||malloc(huge)!=NULL)return 0;
    for(size_t i=0;i<REGIONS;i++)if(regions[i].base)return 0;
    uint64_t t=h5_call(8,0);if(h5_call(8,0)<t)return 0;
    /* Error-path tests must not leave errno changed for the independent TLS probe. */
    int *const error_slot=__errno_location();const int saved_error=*error_slot;
    struct hi5_timespec mt,rt;struct hi5_timeval tv;
    if(clock_gettime(1,&mt)||mt.tv_sec<0||mt.tv_nsec<0||mt.tv_nsec>=1000000000||mt.tv_nsec%10000000)return 0;
    uint64_t epoch=h5_call(24,0);
    if(epoch==ERR){if(clock_gettime(0,&rt)!=-1||*error_slot!=5||gettimeofday(&tv,NULL)!=-1||*error_slot!=5)return 0;}
    else{if(clock_gettime(0,&rt)||gettimeofday(&tv,NULL)||rt.tv_sec<(int64_t)epoch||tv.tv_sec<rt.tv_sec||rt.tv_nsec||tv.tv_usec)return 0;}
    if(clock_gettime(7,&mt)!=-1||*error_slot!=22||h5_call(24,1)!=ERR)return 0;
    struct hi5_tm calendar;int64_t date=-1;
    if(!localtime_r(&date,&calendar)||calendar.tm_year!=69||calendar.tm_mon!=11||calendar.tm_mday!=31||calendar.tm_hour!=23||calendar.tm_min!=59||calendar.tm_sec!=59||calendar.tm_wday!=3||calendar.tm_yday!=364||calendar.tm_gmtoff!=0)return 0;
    date=951782400;if(!localtime_r(&date,&calendar)||calendar.tm_year!=100||calendar.tm_mon!=1||calendar.tm_mday!=29||calendar.tm_yday!=59)return 0;
    date=8640000000001LL;if(localtime_r(&date,&calendar)||*error_slot!=75)return 0;
    date=-8640000000001LL;if(localtime_r(&date,&calendar)||*error_slot!=75)return 0;
    *error_slot=saved_error;
    return 1;
}

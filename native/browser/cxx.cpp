// Minimal freestanding C++ ABI foundation for a trusted Hi5OS worker.
// Not libstdc++, not a WebKit port. No exceptions, RTTI or global destruction.
#include <stddef.h>
extern "C" void *malloc(size_t);
extern "C" void free(void *);
void *operator new(size_t n) { void *p=malloc(n?n:1);if(!p)__builtin_trap();return p; }
void *operator new[](size_t n) { return ::operator new(n); }
void operator delete(void *p) noexcept { free(p); }
void operator delete[](void *p) noexcept { free(p); }
void operator delete(void *p,size_t) noexcept { free(p); }
void operator delete[](void *p,size_t) noexcept { free(p); }
extern "C" [[noreturn]] void __cxa_pure_virtual(){__builtin_trap();}
using Init=void(*)();
extern "C" Init __hi5_init_begin[],__hi5_init_end[];
extern "C" void hi5_cpp_init(){
    for(Init *p=__hi5_init_begin;p!=__hi5_init_end;++p)(*p)();
}
static volatile unsigned seed=0;
struct Startup { Startup(){seed=0x4835;} };
static Startup startup;
struct Value { virtual unsigned get()const=0; virtual ~Value()=default; };
struct Concrete final:Value {
    unsigned value;
    explicit Concrete(unsigned v):value(v){}
    unsigned get()const override{return value+seed;}
};
__attribute__((noinline)) static unsigned dispatch(Value *v){return v->get();}
extern "C" int hi5_cpp_probe(){
    if(seed!=0x4835)return 0;
    Value *v=new Concrete(42);
    unsigned result=dispatch(v);
    delete v;
    auto *a=new unsigned[32];
    for(unsigned i=0;i<32;i++)a[i]=i^seed;
    unsigned last=a[31];
    delete[] a;
    return result==0x4835+42 && last==(31^0x4835);
}

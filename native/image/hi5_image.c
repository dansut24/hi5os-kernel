/* Pinned stb_image (PNG/JPEG/GIF/BMP) + pinned libwebp 1.4.0 decode
 * subset (VP8 lossy, VP8L lossless, alpha; animated WebP decodes its
 * first frame through the still-image path). Bounded freestanding
 * scratch arena. No file I/O, no SIMD, no external heap or scripting. */
#include <stddef.h>
#include <stdint.h>
#define HI5_STRING_IMPL
#include <string.h>
_Alignas(16) static union{uint64_t align;unsigned char bytes[16*1024*1024];} arena;
static size_t used;
static void *alloc_image(size_t n){size_t at=(used+15)&~(size_t)15;if(n>sizeof arena.bytes-at)return 0;used=at+n;return arena.bytes+at;}
static void *resize_image(void *p,size_t old,size_t n){void *q=alloc_image(n);if(q&&p)memcpy(q,p,old<n?old:n);return q;}
/* libwebp allocation: same reset-per-decode arena, size header for
 * realloc; free is a no-op because the arena resets on the next decode.
 * A decode never retains pointers past return, so this cannot leak
 * across images. */
void *malloc(size_t n){
    size_t *h=alloc_image(n+16);if(!h)return 0;h[0]=n;h[1]=0x48493557u;return h+2;
}
void *calloc(size_t n,size_t s){
    if(s&&n>(size_t)-1/s)return 0;void *p=malloc(n*s);if(p)memset(p,0,n*s);return p;
}
void free(void *p){(void)p;}
void *realloc(void *p,size_t n){
    if(!p)return malloc(n);size_t *h=(size_t*)p-2;
    if(h[1]!=0x48493557u)return 0;void *q=malloc(n);
    if(q)memcpy(q,p,h[0]<n?h[0]:n);return q;
}
/* Heapsort for libwebp palette ordering: bounded, no recursion,
 * element size capped (palette entries are 4 bytes). */
void qsort(void *base,size_t n,size_t size,int (*cmp)(const void*,const void*)){
    unsigned char *b=base;unsigned char tmp[64];
    if(n<2||!size||size>sizeof tmp)return;
    #define QS_SWAP(i,j) do{memcpy(tmp,b+(i)*size,size);memcpy(b+(i)*size,b+(j)*size,size);memcpy(b+(j)*size,tmp,size);}while(0)
    for(size_t start=n/2;start>0;){start--;size_t root=start;
        for(;;){size_t child=2*root+1;if(child>=n)break;
            if(child+1<n&&cmp(b+child*size,b+(child+1)*size)<0)child++;
            if(cmp(b+root*size,b+child*size)>=0)break;
            QS_SWAP(root,child);root=child;}}
    for(size_t end=n-1;end>0;end--){QS_SWAP(0,end);size_t root=0;
        for(;;){size_t child=2*root+1;if(child>=end)break;
            if(child+1<end&&cmp(b+child*size,b+(child+1)*size)<0)child++;
            if(cmp(b+root*size,b+child*size)>=0)break;
            QS_SWAP(root,child);root=child;}}
    #undef QS_SWAP
}
/* Real symbols for compiler-emitted calls in libwebp objects (the
 * string.h shim only provides static-inline versions) and the MSVC
 * floating-point marker referenced by frame/random code. */
void *memcpy(void *d,const void *s,size_t n){unsigned char *a=d;const unsigned char *b=s;for(size_t i=0;i<n;i++)a[i]=b[i];return d;}
void *memmove(void *d,const void *s,size_t n){unsigned char *a=d;const unsigned char *b=s;if(a<b){for(size_t i=0;i<n;i++)a[i]=b[i];}else{while(n){n--;a[n]=b[n];}}return d;}
void *memset(void *d,int v,size_t n){unsigned char *a=d;for(size_t i=0;i<n;i++)a[i]=(unsigned char)v;return d;}
int memcmp(const void *a,const void *b,size_t n){const unsigned char *x=a,*y=b;for(size_t i=0;i<n;i++)if(x[i]!=y[i])return (int)x[i]-(int)y[i];return 0;}
int _fltused=0;
#include "src/webp/decode.h"
/* WebP still decode scaled to the photo box by libwebp's rescaler, so
 * a 1920px hero never materialises a full RGBA frame in the arena.
 * Alpha composites over white, matching the stb_image path. */
static int hi5_webp_decode(const unsigned char *data,size_t len,unsigned char *out,size_t cap,uint32_t *ow,uint32_t *oh,unsigned int max_w,unsigned int max_h){
    int w=0,h=0;used=0;*ow=*oh=0;
    if(!len||len>4*1024*1024||!WebPGetInfo(data,len,&w,&h)||w<=0||h<=0||w>4096||h>4096)return 0;
    if((size_t)w*(size_t)h>1920u*1200u)return 0;
    unsigned int dw=(unsigned)w,dh=(unsigned)h;
    if(dw>max_w){dh=dh*max_w/dw;dw=max_w;}if(dh>max_h){dw=dw*max_h/dh;dh=max_h;}
    if(!dw)dw=1;if(!dh)dh=1;
    if((size_t)dw*dh*3>cap)return 0;
    WebPDecoderConfig config;if(!WebPInitDecoderConfig(&config))return 0;
    config.options.use_scaling=1;config.options.scaled_width=(int)dw;config.options.scaled_height=(int)dh;
    config.options.no_fancy_upsampling=1;
    config.output.colorspace=MODE_RGBA;
    unsigned char *rgba=alloc_image((size_t)dw*dh*4);if(!rgba)return 0;
    config.output.u.RGBA.rgba=rgba;config.output.u.RGBA.stride=(int)(dw*4);
    config.output.u.RGBA.size=(size_t)dw*dh*4;config.output.is_external_memory=1;
    if(WebPDecode(data,len,&config)!=VP8_STATUS_OK)return 0;
    for(size_t i=0;i<(size_t)dw*dh;i++)for(int k=0;k<3;k++)
        out[i*3+k]=(unsigned char)((rgba[i*4+k]*rgba[i*4+3]+255*(255-rgba[i*4+3])+127)/255);
    *ow=dw;*oh=dh;return 1;
}
static int is_webp(const unsigned char *d,size_t n){
    return n>=12&&!memcmp(d,"RIFF",4)&&!memcmp(d+8,"WEBP",4);
}
#define STB_IMAGE_IMPLEMENTATION
#define STBI_NO_STDIO
/* Hi5Browser decodes synchronously; no Windows TLS runtime is available. */
#define STBI_NO_THREAD_LOCALS
#define STBI_NO_SIMD
#define STBI_NO_HDR
#define STBI_NO_LINEAR
#define STBI_ONLY_PNG
#define STBI_ONLY_JPEG
#define STBI_ONLY_GIF
#define STBI_ONLY_BMP
#define STBI_MAX_DIMENSIONS 2048
#define STBI_MALLOC(n) alloc_image(n)
#define STBI_REALLOC_SIZED(p,o,n) resize_image(p,o,n)
#define STBI_FREE(p) ((void)(p))
#define STBI_ASSERT(x) ((void)0)
#include "stb_image.h"
int hi5_image_decode(const unsigned char *data,size_t len,unsigned char *out,size_t cap,uint32_t *ow,uint32_t *oh){
    if(is_webp(data,len))return hi5_webp_decode(data,len,out,cap,ow,oh,480,270);
    int w,h,n;used=0;*ow=*oh=0;
    if(!len||len>4*1024*1024||!stbi_info_from_memory(data,(int)len,&w,&h,&n)||w<=0||h<=0||w>2048||h>2048)return 0;
    used=0;unsigned char *p=stbi_load_from_memory(data,(int)len,&w,&h,&n,4);
    if(!p)return 0;unsigned int dw=(unsigned)w,dh=(unsigned)h;
    if(dw>480){dh=dh*480/dw;dw=480;}if(dh>270){dw=dw*270/dh;dh=270;}if(!dw)dw=1;if(!dh)dh=1;
    if((size_t)dw*dh*3>cap)return 0;
    for(unsigned int y=0;y<dh;y++)for(unsigned int x=0;x<dw;x++){
        const unsigned char *s=p+((size_t)(y*(unsigned)h/dh)*(unsigned)w+x*(unsigned)w/dw)*4;unsigned char *d=out+((size_t)y*dw+x)*3;
        for(int k=0;k<3;k++)d[k]=(unsigned char)((s[k]*s[3]+255*(255-s[3])+127)/255);
    }*ow=dw;*oh=dh;return 1;
}

/* Native Photos: preserve source pixels up to 1024x1024, bounded arena. */
int hi5_photo_decode(const unsigned char *data,size_t len,unsigned char *out,size_t cap,uint32_t *ow,uint32_t *oh){
    if(is_webp(data,len))return hi5_webp_decode(data,len,out,cap,ow,oh,1024,1024);
    int w,h,n;used=0;*ow=*oh=0;
    if(!len||len>256*1024||!stbi_info_from_memory(data,(int)len,&w,&h,&n)||w<=0||h<=0||w>1024||h>1024||(size_t)w*h*3>cap)return 0;
    used=0;unsigned char *p=stbi_load_from_memory(data,(int)len,&w,&h,&n,4);
    if(!p)return 0;
    for(size_t i=0;i<(size_t)w*h;i++)for(int k=0;k<3;k++)out[i*3+k]=(unsigned char)((p[i*4+k]*p[i*4+3]+255*(255-p[i*4+3])+127)/255);
    *ow=(uint32_t)w;*oh=(uint32_t)h;return 1;
}

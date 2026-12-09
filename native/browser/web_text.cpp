// Native freestanding C++ browser text/layout component.
// Input atlas is trusted, immutable build data. No allocation, exceptions,
// host C++ runtime, filesystem, network or untrusted font parsing.
#include <stdint.h>
#include <stddef.h>
struct H5Glyph {uint32_t offset,advance,width,height;int32_t left,top;};
static_assert(sizeof(H5Glyph)==24,"C ABI");
static constexpr size_t header=22*95*12;
extern "C" int hi5_web_glyph(const uint8_t *atlas,size_t len,uint32_t px,uint32_t bold,uint32_t code,H5Glyph *out){
    if(!atlas||!out||len<header||px<8||px>48||bold>1)return 0;
    unsigned tier=(px-8+2)/4;
    unsigned index=code>=32&&code<=126?code-32:31;
    const uint8_t *r=atlas+((tier*2+bold)*95+index)*12;
    uint32_t offset=uint32_t(r[0])|(uint32_t(r[1])<<8)|(uint32_t(r[2])<<16)|(uint32_t(r[3])<<24);
    uint32_t advance=r[4],w=r[5],h=r[6];
    if(!advance||advance>64||w>64||h>64||offset<header||offset>len||size_t(w)*h>len-offset)return 0;
    *out={offset,advance,w,h,int32_t(int8_t(r[7])),int32_t(int8_t(r[8]))};return 1;
}
extern "C" size_t hi5_web_measure(const uint8_t *atlas,size_t len,uint32_t px,uint32_t bold,const uint8_t *s,size_t n){
    if(!s||n>4096)return 0;
    size_t width=0;H5Glyph g;
    for(size_t i=0;i<n;i++){if(!hi5_web_glyph(atlas,len,px,bold,s[i],&g))return 0;width+=g.advance;}
    return width;
}
extern "C" size_t hi5_web_fit(const uint8_t *atlas,size_t len,uint32_t px,uint32_t bold,const uint8_t *s,size_t n,size_t avail){
    if(!s||n>4096)return 0;
    size_t width=0,end=0,last_space=0;H5Glyph g;
    for(;end<n;end++){
        if(!hi5_web_glyph(atlas,len,px,bold,s[end],&g))return 0;
        if(end>0&&width+g.advance>avail)break;
        width+=g.advance;if(s[end]==' '&&end>0)last_space=end+1;
    }
    return end<n&&last_space?last_space:end;
}

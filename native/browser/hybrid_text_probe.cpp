// Hybrid browser pilot: C ABI over HarfBuzz (C++) and FreeType (C).
// Host qualification only. Do not link into the kernel or accept web fonts in
// a privileged process. Future guest port must use an isolated worker.
#include <stdint.h>
#include <stddef.h>
#include <ft2build.h>
#include FT_FREETYPE_H
#include <hb.h>
#include <hb-ft.h>
struct H5Glyph {
    uint32_t glyph, cluster;
    int32_t advance_x, advance_y, offset_x, offset_y;
    uint32_t width, rows, coverage;
};
struct Context {
    FT_Library lib=nullptr;
    FT_Face face=nullptr;
    hb_font_t *font=nullptr;
    hb_buffer_t *buffer=nullptr;
    ~Context(){
        if(buffer) hb_buffer_destroy(buffer);
        if(font) hb_font_destroy(font);
        if(face) FT_Done_Face(face);
        if(lib) FT_Done_FreeType(lib);
    }
};
extern "C" int32_t hi5_shape_probe(const uint8_t *font, size_t font_len,
    const uint8_t *text, size_t text_len, uint32_t px,
    H5Glyph *out, size_t cap, size_t *written) {
    if(!written) return -1;
    *written=0;
    if(!font||!text||!out||font_len==0||font_len>8*1024*1024||
       text_len==0||text_len>4096||px<8||px>96||cap==0||cap>4096) return -1;
    Context c;
    if(FT_Init_FreeType(&c.lib)||FT_New_Memory_Face(c.lib,font,(FT_Long)font_len,0,&c.face)||
       FT_Set_Pixel_Sizes(c.face,0,px)) return -2;
    c.font=hb_ft_font_create_referenced(c.face);
    c.buffer=hb_buffer_create();
    if(!c.font||!c.buffer||!hb_buffer_allocation_successful(c.buffer)) return -3;
    hb_buffer_add_utf8(c.buffer,reinterpret_cast<const char*>(text),int(text_len),0,int(text_len));
    hb_buffer_guess_segment_properties(c.buffer);
    hb_shape(c.font,c.buffer,nullptr,0);
    if(!hb_buffer_allocation_successful(c.buffer)) return -3;
    unsigned n=0, np=0;
    auto *info=hb_buffer_get_glyph_infos(c.buffer,&n);
    auto *pos=hb_buffer_get_glyph_positions(c.buffer,&np);
    if(!info||!pos||n!=np||n==0||n>cap) return -4;
    for(unsigned i=0;i<n;i++){
        if(info[i].cluster>=text_len||FT_Load_Glyph(c.face,info[i].codepoint,FT_LOAD_DEFAULT)||
           FT_Render_Glyph(c.face->glyph,FT_RENDER_MODE_NORMAL)) return -5;
        const FT_Bitmap &b=c.face->glyph->bitmap;
        if(b.width>512||b.rows>512||b.pitch<0||uint32_t(b.pitch)>4096) return -6;
        uint32_t sum=0;
        if(b.width&&b.rows){
            if(b.pixel_mode!=FT_PIXEL_MODE_GRAY||!b.buffer||uint32_t(b.pitch)<b.width) return -6;
            for(unsigned y=0;y<b.rows;y++)for(unsigned x=0;x<b.width;x++)
                sum+=b.buffer[size_t(y)*size_t(b.pitch)+x];
        }
        out[i]={info[i].codepoint,info[i].cluster,pos[i].x_advance,pos[i].y_advance,
                pos[i].x_offset,pos[i].y_offset,b.width,b.rows,sum};
    }
    *written=n;return 0;
}
static_assert(sizeof(H5Glyph)==36,"Stable C ABI glyph record");

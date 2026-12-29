#ifndef HI5_ASSERT_H
#define HI5_ASSERT_H
/* Freestanding: decoder inputs are bounds-checked by libwebp itself;
 * assertions are compiled out (NDEBUG) like the stb_image build. */
#define assert(x) ((void)0)
#endif

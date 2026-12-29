#ifndef HI5_STDLIB_H
#define HI5_STDLIB_H
#include <stddef.h>
#include <stdint.h>
/* Arena-backed allocation provided by hi5_image.c (reset per decode). */
void *malloc(size_t n);
void *calloc(size_t n,size_t s);
void *realloc(void *p,size_t n);
void free(void *p);
void qsort(void *base,size_t n,size_t size,int (*cmp)(const void*,const void*));
/* Saturate INT32_MIN: malformed BMP heights fail the dimension cap
 * instead of overflowing; all valid values unchanged. */
static inline int abs(int n){return n==(-2147483647-1)?2147483647:(n<0?-n:n);}
#endif

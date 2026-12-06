/* Genuine musl libc, linked from distribution archive, no Hi5OS libc shim. */
#define _GNU_SOURCE
#include <errno.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/random.h>
#include <time.h>
#include <unistd.h>
static _Thread_local volatile unsigned long tls_value=0x11223344;
int main(int argc,char **argv){
    if(argc!=1||!argv||!argv[0]||tls_value!=0x11223344)return 43;
    tls_value=0x55667788;
    if(tls_value!=0x55667788||getpid()<=0)return 44;
    char *end=NULL;
    if(strtol("42!",&end,10)!=42||!end||*end!='!')return 45;
    errno=0;
    if(read(-1,&end,1)!=-1||errno!=EBADF)return 46;
    struct timespec ts;
    if(clock_gettime(CLOCK_MONOTONIC,&ts)||ts.tv_nsec<0||ts.tv_nsec>=1000000000L)return 47;
    unsigned char entropy[16];
    if(getrandom(entropy,sizeof entropy,0)!=sizeof entropy)return 48;
    char *p=mmap(NULL,8192,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);
    if(p==MAP_FAILED)return 49;
    if(p[0]||p[8191])return 50;
    const char message[]="Hi5OS genuine musl\n";
    memcpy(p,message,sizeof message);
    p[8191]=17;
    if(mprotect(p,8192,PROT_READ)||memcmp(p,message,sizeof message)||p[8191]!=17)return 51;
    if(write(1,p,sizeof message-1)!=sizeof message-1)return 52;
    if(munmap(p,8192))return 53;
    return 42;
}

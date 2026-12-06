/* Genuine musl libc, linked from distribution archive, no Hi5OS libc shim. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <sys/eventfd.h>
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
    // Map a real bundled ELF via the standard C-library mmap interface.
    int fd=openat(AT_FDCWD,"target/hi5-fixture/hlr-services.elf",O_RDONLY);
    if(fd<0)return 54;
    unsigned char *elf=mmap(NULL,4096,PROT_READ|PROT_WRITE,MAP_PRIVATE,fd,0);
    if(elf==MAP_FAILED)return 55;
    if(memcmp(elf,"\177ELF",4))return 56;
    elf[0]=0;
    unsigned char magic=0;
    if(pread(fd,&magic,1,0)!=1||magic!=0x7f)return 57;
    if(mprotect(elf,4096,PROT_READ)||munmap(elf,4096)||close(fd))return 58;
    // Actual Linux eventfd and ppoll semantics via musl, no fake success.
    int ev=eventfd(0,EFD_NONBLOCK|EFD_CLOEXEC);
    if(ev<0)return 59;
    struct pollfd f={.fd=ev,.events=POLLIN,.revents=0};
    struct timespec zero={0,0};
    if(ppoll(&f,1,&zero,NULL)!=0||f.revents)return 60;
    uint64_t value=0;
    errno=0;
    if(read(ev,&value,sizeof value)!=-1||errno!=EAGAIN)return 61;
    value=9;
    if(write(ev,&value,sizeof value)!=sizeof value)return 62;
    value=33;
    if(write(ev,&value,sizeof value)!=sizeof value)return 63;
    if(ppoll(&f,1,&zero,NULL)!=1||!(f.revents&POLLIN))return 64;
    value=0;
    if(read(ev,&value,sizeof value)!=sizeof value||value!=42)return 65;
    if(ppoll(&f,1,&zero,NULL)!=0||f.revents)return 66;
    if(close(ev))return 67;
    f.revents=0;
    if(ppoll(&f,1,&zero,NULL)!=1||!(f.revents&POLLNVAL))return 68;
    return 42;
}

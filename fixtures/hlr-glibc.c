/* Genuine glibc static PIE, with its own startup and self-relocation. */
#define _GNU_SOURCE
#include <errno.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <sys/random.h>
#include <unistd.h>
static __thread volatile unsigned long value=17;
int main(int argc,char **argv){
 if(argc!=1||!argv||!argv[0]||value!=17)return 43;
 value=42;
 if(getpid()<=0||value!=42)return 44;
 char *end=NULL;
 if(strtol("42!",&end,10)!=42||*end!='!')return 45;
 errno=0;if(read(-1,&end,1)!=-1||errno!=EBADF)return 46;
 struct timespec ts;if(clock_gettime(CLOCK_MONOTONIC,&ts)||ts.tv_nsec<0||ts.tv_nsec>=1000000000L)return 47;
 unsigned char rnd[16];if(getrandom(rnd,sizeof rnd,0)!=sizeof rnd)return 48;
 char *p=malloc(8192);if(!p)return 49;
 memset(p,0x5a,8192);if(p[8191]!=0x5a)return 50;
 char *q=realloc(p,16384);if(!q){free(p);return 51;}
 if(q[8191]!=0x5a)return 52;
 free(q);
 const char msg[]="Hi5OS genuine glibc\n";
 if(write(1,msg,sizeof msg-1)!=sizeof msg-1)return 53;
 return 42;
}

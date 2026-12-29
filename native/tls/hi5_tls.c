/* Hi5OS native TLS adapter. BearSSL supplies TLS and X.509; no verification bypass.
 *
 * M2b stage 3b: per-connection contexts. A fixed pool of HI5_TLS_CTX_MAX
 * independent BearSSL client/validator/buffer triples replaces the single
 * static session, so several HTTPS connections (active or parked
 * keep-alive) can coexist. Each context is owned by exactly one Rust
 * TlsSocket / CachedConn / parallel job at a time; hi5_tls_alloc/free
 * manage ownership. The blocking sslio API (request/write/read/close)
 * keeps its previous semantics per context. The engine-stepping API
 * (start/state/*_buf/*_ack/flush/engine_close) exposes BearSSL's
 * non-blocking record engine so the Rust cooperative scheduler can
 * interleave several handshakes/downloads without any callback blocking
 * on the NIC.
 */
#include "bearssl.h"
extern int hi5_tls_recv(void *, unsigned char *, size_t);
extern int hi5_tls_send(void *, const unsigned char *, size_t);
#include "roots.h"
#define HI5_TLS_CTX_MAX 4
typedef struct {
    br_ssl_client_context client;
    br_x509_minimal_context validator;
    unsigned char buffer[BR_SSL_BUFSIZE_BIDI];
    int used;
} hi5_tls_ctx;
static hi5_tls_ctx contexts[HI5_TLS_CTX_MAX];
static const uint16_t suites[]={
    BR_TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
    BR_TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
    BR_TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
    BR_TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
    BR_TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
    BR_TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256
};
int hi5_tls_alloc(void){
    int i;
    for(i=0;i<HI5_TLS_CTX_MAX;i++){
        if(!contexts[i].used){contexts[i].used=1;return i;}
    }
    return -1;
}
void hi5_tls_free(int id){
    if(id>=0&&id<HI5_TLS_CTX_MAX)contexts[id].used=0;
}
int hi5_tls_ctx_max(void){return HI5_TLS_CTX_MAX;}
static hi5_tls_ctx *get_ctx(int id){
    if(id<0||id>=HI5_TLS_CTX_MAX||!contexts[id].used)return 0;
    return &contexts[id];
}
static void io_init(hi5_tls_ctx *c,br_sslio_context *io,void *ctx){
    br_sslio_init(io,&c->client.eng,hi5_tls_recv,ctx,hi5_tls_send,ctx);
}
static int error_code(hi5_tls_ctx *c){int e=br_ssl_engine_last_error(&c->client.eng);return e?e:255;}
/* Shared client setup: identical policy for blocking and stepped paths.
   TLS 1.2 only, pinned suites, no renegotiation, X.509 minimal validator
   with the distribution roots, hostname checked by br_ssl_client_reset. */
static int client_setup(hi5_tls_ctx *c,const unsigned char *host,uint64_t epoch,const unsigned char *seed){
    if(!host||!*host||!seed||epoch<1577836800ULL||epoch>4102444800ULL||!ROOT_COUNT)return 254;
    br_ssl_client_init_full(&c->client,&c->validator,ROOTS,ROOT_COUNT);
    br_ssl_engine_set_versions(&c->client.eng,BR_TLS12,BR_TLS12);
    br_ssl_engine_set_suites(&c->client.eng,suites,sizeof suites/sizeof suites[0]);
    br_ssl_engine_add_flags(&c->client.eng,BR_OPT_NO_RENEGOTIATION);
    br_x509_minimal_set_time(&c->validator,(uint32_t)(epoch/86400+719528),(uint32_t)(epoch%86400));
    br_x509_minimal_set_hash(&c->validator,br_sha1_ID,0);
    br_x509_minimal_set_hash(&c->validator,br_md5_ID,0);
    br_x509_minimal_set_minrsa(&c->validator,256);
    br_ssl_engine_set_buffer(&c->client.eng,c->buffer,sizeof c->buffer,1);
    br_ssl_engine_inject_entropy(&c->client.eng,seed,48);
    if(!br_ssl_client_reset(&c->client,(const char*)host,0))return error_code(c);
    return 0;
}
int hi5_tls_request(int id,void *ctx,const unsigned char *host,uint64_t epoch,const unsigned char *seed,const unsigned char *request,size_t len){
    hi5_tls_ctx *c=get_ctx(id);br_sslio_context io;int rc;
    if(!c)return 254;
    rc=client_setup(c,host,epoch,seed);if(rc)return rc;
    io_init(c,&io,ctx);
    if(br_sslio_write_all(&io,request,len)<0||br_sslio_flush(&io)<0)return error_code(c);
    return 0;
}
/* Write a further request on the established session (HTTP keep-alive reuse).
   Fails closed if the engine is closed or in error; never renegotiates. */
int hi5_tls_write(int id,void *ctx,const unsigned char *request,size_t len){
    hi5_tls_ctx *c=get_ctx(id);br_sslio_context io;
    if(!c||!request||!len)return 254;
    if(br_ssl_engine_current_state(&c->client.eng)&BR_SSL_CLOSED)return error_code(c);
    io_init(c,&io,ctx);
    if(br_sslio_write_all(&io,request,len)<0||br_sslio_flush(&io)<0)return error_code(c);
    return 0;
}
int hi5_tls_read(int id,void *ctx,unsigned char *out,size_t len){
    hi5_tls_ctx *c=get_ctx(id);br_sslio_context io;int n;
    if(!c)return -254;
    io_init(c,&io,ctx);
    n=br_sslio_read(&io,out,len);
    if(n>=0)return n;
    if((br_ssl_engine_current_state(&c->client.eng)&BR_SSL_CLOSED)&&br_ssl_engine_last_error(&c->client.eng)==0)return 0;
    return -error_code(c);
}
/* Bounded graceful close. br_sslio_close() loops while the engine is not
   CLOSED and ignores run_until() failure, so a failed record write after
   shutdown_recv (or any failure that leaves the engine unclosed) spins
   forever with unread application data buffered -- the empty-body 302
   hang (first read filled the 2048-byte buffer, redirect found, then
   finish() never returned). Discard incoming app data through
   br_sslio_read instead: every failure path returns <0 and breaks, the
   recv callback deadline bounds the wait for peer close_notify, and the
   iteration cap bounds buffered-data discard. TCP FIN follows in Rust. */
void hi5_tls_close(int id,void *ctx){
    hi5_tls_ctx *c=get_ctx(id);br_sslio_context io;unsigned char scratch[512];int i;
    if(!c)return;
    io_init(c,&io,ctx);
    br_ssl_engine_close(&c->client.eng);
    for(i=0;i<64;i++){
        if(br_ssl_engine_current_state(&c->client.eng)==BR_SSL_CLOSED)break;
        if(br_sslio_read(&io,scratch,sizeof scratch)<0)break;
    }
}
/* ---- Non-blocking engine stepping (parallel scheduler) ----
   State bits are BearSSL's: BR_SSL_CLOSED=1, SENDREC=2, RECVREC=4,
   SENDAPP=8, RECVAPP=16. The caller moves record bytes between the
   engine buffers and its own TCP connection; no callback is involved,
   so stepping one context never blocks another. Buffer pointers are
   only valid until the matching ack call. */
int hi5_tls_start(int id,const unsigned char *host,uint64_t epoch,const unsigned char *seed){
    hi5_tls_ctx *c=get_ctx(id);
    if(!c)return 254;
    return client_setup(c,host,epoch,seed);
}
int hi5_tls_state(int id){
    hi5_tls_ctx *c=get_ctx(id);
    if(!c)return BR_SSL_CLOSED;
    return br_ssl_engine_current_state(&c->client.eng);
}
int hi5_tls_error(int id){
    hi5_tls_ctx *c=get_ctx(id);
    if(!c)return 254;
    return br_ssl_engine_last_error(&c->client.eng);
}
unsigned char *hi5_tls_sendrec_buf(int id,size_t *len){
    hi5_tls_ctx *c=get_ctx(id);
    if(!c){*len=0;return 0;}
    return br_ssl_engine_sendrec_buf(&c->client.eng,len);
}
void hi5_tls_sendrec_ack(int id,size_t len){
    hi5_tls_ctx *c=get_ctx(id);
    if(c)br_ssl_engine_sendrec_ack(&c->client.eng,len);
}
unsigned char *hi5_tls_recvrec_buf(int id,size_t *len){
    hi5_tls_ctx *c=get_ctx(id);
    if(!c){*len=0;return 0;}
    return br_ssl_engine_recvrec_buf(&c->client.eng,len);
}
void hi5_tls_recvrec_ack(int id,size_t len){
    hi5_tls_ctx *c=get_ctx(id);
    if(c)br_ssl_engine_recvrec_ack(&c->client.eng,len);
}
unsigned char *hi5_tls_sendapp_buf(int id,size_t *len){
    hi5_tls_ctx *c=get_ctx(id);
    if(!c){*len=0;return 0;}
    return br_ssl_engine_sendapp_buf(&c->client.eng,len);
}
void hi5_tls_sendapp_ack(int id,size_t len){
    hi5_tls_ctx *c=get_ctx(id);
    if(c)br_ssl_engine_sendapp_ack(&c->client.eng,len);
}
unsigned char *hi5_tls_recvapp_buf(int id,size_t *len){
    hi5_tls_ctx *c=get_ctx(id);
    if(!c){*len=0;return 0;}
    return br_ssl_engine_recvapp_buf(&c->client.eng,len);
}
void hi5_tls_recvapp_ack(int id,size_t len){
    hi5_tls_ctx *c=get_ctx(id);
    if(c)br_ssl_engine_recvapp_ack(&c->client.eng,len);
}
void hi5_tls_flush(int id){
    hi5_tls_ctx *c=get_ctx(id);
    if(c)br_ssl_engine_flush(&c->client.eng,0);
}
void hi5_tls_engine_close(int id){
    hi5_tls_ctx *c=get_ctx(id);
    if(c)br_ssl_engine_close(&c->client.eng);
}

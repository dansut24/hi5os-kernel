# M2b parallel connections — audit and implementation plan

Base: `dev/hi5browser-keepalive-rebased` (EXE30I + keep-alive + gzip +
per-phase timings). Goal: overlap subresource fetches (CSS, scripts,
images) instead of paying DNS/TCP/TLS/TTFB strictly in sequence, as
measured by the `FETCH_*` markers in docs/HI5BROWSER-TIMINGS.md.

## Audit of the current types (src/net.rs, native/tls/hi5_tls.c)

1. `Tcp<'a>` holds `&'a mut Nic`. While a connection exists, nothing
   else can use the NIC. This is the core blocker: the borrow, not any
   single function.
2. Connection state is split: `Nic` owns `seq` and local `port`;
   `Tcp` owns `mac/ip/port/remote/closed/peer_fin`. `packet()` always
   sends from `self.port`; `segment()` only accepts segments addressed
   to `self.port`. Demultiplexing by local port does not exist.
3. RX is polled per-connection: `Tcp::read` drains the 16x2KiB ring
   and drops (dup-ACKs) segments not at the expected sequence.
   Segments for another connection would be consumed and lost by
   whichever connection reads first.
4. TCP is minimal: advertised window 4096, writes capped at 1000
   bytes/packet, `read` requires `ack == nic.seq`, no retransmission,
   no out-of-order reassembly, no congestion control, no RTT estimate.
   One outstanding write only (`write_request`).
5. TLS is a single static BearSSL client/validator/buffer in
   `hi5_tls.c`. A second concurrent HTTPS connection, or even a second
   parked secure connection, is impossible until contexts become
   per-connection. This is why a fresh handshake invalidates the
   pooled secure connection today.
6. One pooled idle connection (`CachedConn` in `Nic`), 30 s expiry,
   leftover bytes + TLS stash preserved. Redirects close.
7. Desktop fetches synchronously inline (`get_document/get_script/
   get_web_api`, image queue cooperative around a blocking core).
   There is no broker/scheduler yet (that is M2c).
8. Invariants to preserve: `public_resource_ip` SSRF guard, script/API
   origin policy, bounded buffers, fail-closed errors, cancellation
   via `browser_poll` in deadline checks, completion marker after
   close/park, stale pooled GET retried once fresh.

## Design

### Connection table in Nic

`Nic` owns `conns: [Option<Conn>; MAX_CONN]` (start `MAX_CONN = 4`;
browsers use ~6/host, memory and ring pressure argue for 4 first).
`Conn` is plain state, no borrow of `Nic`:

```
struct Conn {
    state: Closed|SynSent|Established|FinWait|TimeWait-ish (bounded),
    local_port, remote_ip, remote_port, mac,
    seq, ack_expected (remote), peer_fin, closed,
    rx_buf: [u8; 8192], rx_pos, rx_len,   // in-order stream buffer
    reorder: small fixed slots for out-of-order segments (stage 3),
    tx_unacked: [u8; 2048], tx_len, tx_deadline, retries,
    host: [u8;253], host_len, secure,     // pool identity
    tls: Option<TlsCtxId>,                // stage 4
    leftover/stash for pooled reuse, expires,
}
```

All NIC operations become `Nic` methods taking a conn index:
`poll()` drains the RX ring once, demultiplexes by
(local_port, remote_ip, remote_port) into per-conn buffers, answers
ARP, sends ACKs. Callers never read the ring directly. This is the
single most important structural change; everything else follows.

### Scheduler shape (no async runtime)

Cooperative, explicit: a fetch job is a small state machine
(Connecting -> Tls -> Sending -> Reading -> Done/Error) advanced by
`Nic::poll()` + `job.step()`. Desktop's staged loaders (CSS, script,
images) submit jobs with priority and step them in a loop that also
polls input/cancellation and paints progress. No threads, no waker
machinery; deadlines stay tick-based and `browser_poll` cancellation
is checked in the same places as today.

Priority order for a page load: document > CSS (render-blocking) >
scripts (parser-blocking subset) > images (visible first). Cap
per-host concurrency at 2 initially (politeness + ring pressure),
global cap `MAX_CONN`.

### Pool

Generalise `CachedConn` to the idle entries of the table: up to
`MAX_CONN` parked connections keyed by (host, port, secure), same
30 s expiry, leftover/stash preserved, stale GET retried once.
Evict least-recently-parked. A fresh TLS handshake must no longer
invalidate other parked secure connections once TLS contexts are
per-connection (stage 4); before that, secure parallelism is capped
at 1 active + 1 parked, exactly as today.

### TLS per connection (stage 4, the expensive one)

Move BearSSL client/validator/buffer from statics into a fixed pool
of contexts in C (`hi5_tls_ctx_new/free` over a static array, e.g. 4
contexts; check RAM: `BR_SSL_BUFSIZE_BIDI` per context). Rust
`TlsSocket` holds a context id. Certificate verification, hostname,
epoch and entropy requirements unchanged per connection. Session
resumption stays out of scope (separate win, separate risk).

### TCP robustness scope decisions

Parallelism multiplies loss/reorder exposure, so decide explicitly:

- Stage 2 (demux) keeps today's semantics per connection: in-order
  only, dup-ACK on gap. Acceptable on QEMU user networking; measure
  with timings + corpus before adding complexity.
- Stage 3 adds: bounded reorder buffer (e.g. 4 segments / 8 KiB per
  conn), write retransmission with fixed RTO (e.g. 50 ticks, max 5
  retries, exponential backoff), SYN retransmission (already 2 tries),
  advertised window raised to rx_buf size. No congestion control
  beyond a fixed inflight cap (e.g. 4 segments) — document as a known
  limitation for real networks, revisit with evidence.
- Keep MSS/write chunk at 1000 bytes until retransmission exists;
  raising it before that only loses more per drop.

## Staged commits, each with a qualification gate

1. **Conn table + demux, still one active fetch.** Move seq/port into
   `Conn`, `Nic::poll()` demultiplexes, `Tcp` becomes an index handle.
   Behaviour identical. Gate: host tests, build, smoke, network
   length/browse fixture counts unchanged (pooled/reused/stale/gzip),
   timings markers unchanged in shape.
2. **Two concurrent plain-HTTP fetches** in a fixture-only path:
   scheduler + job state machines, per-host cap 2. Gate: fixture
   server with artificial per-request delay proves overlap
   (wall ticks for 2 fetches < 1.5x single), no marker-order
   regressions, cancellation still works.
3. **Reorder + retransmission** as scoped above. Gate: lossy fixture
   (drop/reorder injection at the host fixture or pcap-verified)
   completes; clean fixture counts unchanged.
4. **Per-connection TLS contexts**, secure parallelism cap raised.
   Gate: tls_qualify, two concurrent HTTPS fixture fetches (local
   TLS fixture if available, else CI diagnostics), pooled secure
   connections survive other handshakes.
5. **Desktop integration**: CSS/script/image stages submit parallel
   jobs with priority; paint progress between steps. Gate: corpus
   per-phase totals vs pre-M2b baseline on same profile (fetch phase
   sum vs wall), network browse harness, public-web gate pattern
   unchanged (google/images/default-bbc known red).
6. **Pool generalisation + redirect reuse** if timings justify.
   Gate: reuse counts rise on corpus, stale retries stay bounded.

## Risks

- RX ring is only 16x2KiB: parallel bulk downloads can overrun it
  before `poll()` drains. Mitigate with per-host cap 2, window =
  rx_buf, and polling inside every wait loop (already the pattern).
- BearSSL context RAM x4 and stack headroom in the graphics stage;
  measure heap markers (`BROWSER_KERNEL_HEAP_*`) at stage 4.
- Marker/harness contracts: completion ordering, browse assertions
  counting connections, image paint order. Audit assertions at each
  stage (they encode serial behaviour today).
- Cancellation: Esc during parallel stage must abort all jobs and
  leave the pool consistent (no parked half-read connections).
- SSRF/origin policy must be checked per job at submit time, not
  inherited from the document fetch.

## First implementable slice (next push)

Stage 1 only: connection table + RX demultiplexing with a single
active fetch, behaviour-preserving. It is the enabling refactor,
sized for one push, and its gate is "nothing changed" measured by
existing fixture counts and timing-marker shape. Do not combine it
with scheduler or TLS work.

## Stage 1 status (2026-12-28)

Implemented in `src/net.rs` after CI run #346 (build-and-boot green,
overall failure only on the known public-browser google/images/
default-bbc gate): `Nic` owns `conns: [Conn; MAX_CONN]` with
`MAX_CONN = 4`; `Conn` is plain state (state, local/remote tuple, MAC,
seq, remote ACK expectation, peer-FIN, 8 KiB in-order RX buffer);
`Nic::poll()` is the only RX-ring reader and demultiplexes by
(local_port, remote_ip, remote_port), answering ARP; `Tcp` is an index
handle into the table. Still one active fetch, and the parked
keep-alive connection stays in `CachedConn` until stage 6. Preserved
semantics: local port/ISN allocation sequence, in-order-only data with
dup-ACK on a gap, established data must acknowledge all bytes sent,
close-wait discards data, completion marker after close/park, stale
pooled GET retried once. `poll()` is bounded by the ring depth and
stops early when an established buffer is nearly full so its reader
drains first; segments matching no table entry are dropped unanswered,
as before.

Local qualification (pinned Rust 1.85.1): host tests 46/46, Hi5FS host
PASS, full UEFI build exit 0, smoke 512 PASS (incl. new
`NET_CONN_DEMUX_OK` self-test), network length PASS, network browse
against a keep-alive+gzip fixture (keep-alive on every response, gzip
on `/index.html`, fixture reverted after) PASS with counts identical
to the pre-stage-1 fixture run: 53 fetches, pooled x51, reused x50,
stale x0, gzip x8, download-ok x50, close-ok x2, close-timeout x0;
`FETCH_*` marker shape (14 markers x53) and the fetch body-size
sequence identical. No speed claim: this stage is behaviour-preserving
by design. CI qualification is the next kernel.yml run on this branch.

## Stage 3b status (2026-12-29): per-connection TLS + parallel scheduler

Implemented on top of stage 3a (HTTP cache):

- `native/tls/hi5_tls.c`: fixed pool of 4 independent BearSSL
  client/validator/buffer contexts (`hi5_tls_alloc/free`). The blocking
  sslio API is unchanged per context; a new non-blocking engine-stepping
  API (`hi5_tls_start/state/*_buf/*_ack/flush/engine_close`) exposes
  SENDREC/RECVREC/SENDAPP/RECVAPP so the scheduler can interleave
  handshakes. Certificate/hostname/epoch/entropy policy is identical on
  both paths (shared `client_setup`).
- `src/net.rs`: `TlsSocket`/`CachedConn` own a context id; a fresh
  handshake no longer invalidates a parked secure connection (pool
  exhaustion evicts the parked connection instead). `Conn` tracks the
  peer ACK (`acked`) and accepts data whose ACK lags our sends.
  ARP/DNS/DHCP waits dispatch TCP segments into the table
  (`recv_dispatch`) so lookups cannot lose active connections' data.
- Cooperative scheduler `Nic::get_parallel`: GET subresource/script
  jobs admitted in priority order (CSS 0 > JS 1 > images 2), global cap
  `MAX_CONN` (4), per-host cap 2. Each job is a Connecting/Tls/Send/Read
  state machine stepped after one `poll()` demultiplex; one outstanding
  TCP write per connection. Redirects (same limits/policy as sequential,
  HTTPS downgrade blocked, script same-origin), ad blocking, cookies,
  HTTP cache lookup/store/304 revalidation, script MIME/CORS checks and
  Esc cancellation (aborts all, parks nothing half-read) are preserved.
  One reusable connection is parked per batch when nothing is stranded
  in the engine/conn buffers. Responses over the 1.125 MiB parallel wire
  cap (or gzip expanding past it) fall back to the sequential
  full-buffer path (`PARALLEL_FALLBACK_RUN`).
- Desktop: top-level stylesheets fetch in parallel and apply in
  document order (@import children sequential after their parent);
  image stages fetch in batches of 4 and paint between batches (queued
  stage keeps its cooperative queue/scroll semantics); external scripts
  are prefetched in parallel before JS execution and consumed in
  execution order via `get_script` (`SCRIPT_PREFETCH_HIT`). Single
  stylesheet/image keeps the sequential pooled-reuse path.
- Markers: `PARALLEL_JOBS/PER_HOST_CAP/JOB_BEGIN/JOB_PRIO/JOB_END/
  JOB_REDIRECT/JOB_FALLBACK/FALLBACK_RUN/MAX_ACTIVE/MAX_SECURE/DONE/
  TICKS`, `PARALLEL_OVERLAP_OK` when max active >= 2,
  `PARALLEL_SCHED_OK` + `TLS_CTX_POOL_OK` boot self-tests,
  `SCRIPT_PREFETCH_JOBS/STORED/HIT`, `BROWSER_CSS_PARALLEL_JOBS`.

Known gaps: DNS/ARP for a newly admitted job still resolve sequentially
(segments for active jobs are dispatched, not lost); module-graph
imports are not prefetched (discovered during execution); only one
parked keep-alive connection (pool generalisation is stage 6); no
reorder/retransmission beyond dup-ACK (stage 3 of the original plan);
parallel jobs do not reuse the parked connection.

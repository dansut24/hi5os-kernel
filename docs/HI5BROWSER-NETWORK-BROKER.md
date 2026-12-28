# Hi5Browser network broker (programme milestone M2) — audit and design

Baseline: Build 52 / NT49 (`001600e`). Judged against the M1 corpus
baseline on the same CI profile.

## Implementation status

M2a keep-alive implemented locally 2026-12-13 against EXE29T2 (`677d0da`),
not yet pushed or CI-qualified: `http::complete_reuse` reports consumed
bytes and reusability (version + Connection header, FIN forbids reuse);
one idle connection is pooled in `Nic` with leftover bytes and TLS stash;
`hi5_tls_write` writes further requests on the established BearSSL
session; a stale pooled connection is retried once fresh (GET only).
Serial evidence: `HTTP_CONN_POOLED` / `HTTP_CONN_REUSED` /
`HTTP_CONN_STALE_RETRY`, counted by the corpus harness. Redirects still
close the connection; M2a.1 gzip and M2b parallelism remain.

## Audit findings (src/net.rs, src/http.rs, src/desktop.rs)

1. **Single connection is architectural, not incidental.** `Tcp<'a>` holds
   `&'a mut Nic`; `Nic` has one `seq` and one `port`. While a connection
   exists nothing else can use the NIC. Every resource — document, CSS,
   each script, each image — pays full DNS (cached), TCP handshake and
   TLS handshake, strictly in sequence.
2. **TCP is minimal.** No retransmission, no out-of-order reassembly
   (segments not at the expected sequence are ACKed and dropped), writes
   capped at 1000 bytes per packet, reads one segment at a time from a
   16-descriptor x 2KiB RX ring. QEMU user networking forgives this;
   real networks and CDNs will not.
3. **HTTP is HTTP/1.0-style, one request per connection.** `http.rs`
   frames Content-Length and chunked bodies and parses redirects, but
   there is no keep-alive, no cache, no conditional revalidation, and
   response caps are fixed (`MAX_BODY` 4MiB, header limit 16KiB).
4. **TLS is one session at a time** (BearSSL via C ABI, certificate
   validation enforced, no bypass). No session resumption, so repeat
   connections to the same host repeat the full handshake.
5. **Security invariants worth preserving:** public-resource IP policy
   (`public_resource_ip` rejects private/reserved ranges — SSRF guard),
   origin checks for scripts/APIs, bounded everything, fail-closed
   errors, cancellation via `browser_poll` in deadline checks.
6. **Desktop owns networking synchronously.** `desktop.rs` calls
   `nic.get_document/get_script/get_web_api` inline; cooperative image
   queueing (Build 334) is scheduling around a blocking core.

## Design: staged, each stage independently qualifiable

### M2a — Keep-alive reuse (smallest first increment)
Keep the single-connection model; add HTTP/1.1 with `Connection:
keep-alive`, parse `Content-Length`/chunked framing to find exact
response boundaries (already in `http.rs::complete`), and reuse the
connection + TLS session for subsequent same-origin requests. Fall back
to a fresh connection on any framing ambiguity, `Connection: close`,
or error — never guess a boundary.
Gate: corpus BBC/wikipedia total time improves on same profile; fixture
server test proves two requests on one connection and safe fallback;
all existing TLS/origin/SSRF gates unchanged.

### M2b — Multi-connection TCP
Refactor: `Nic` owns a fixed table of connection states (local port,
remote ip/port, seq/ack, state, small reorder buffer); RX demultiplexes
by port; per-connection retransmission timer and bounded out-of-order
buffering. `Tcp` becomes a handle (index + generation), not a borrow.
Cap: 8 connections total, 6 per host, matching browser norms and the
RX ring budget; enlarge RX ring if measurements demand it.
Gate: parallel fixture (6 concurrent downloads, byte-verified),
packet-loss/reorder fixture, existing single-connection regressions.

### M2c — Broker + scheduler + cache
A broker owns the connection table; renderer/JS submit bounded fetch
requests over IPC with priority (document > blocking CSS/JS > fonts >
images > prefetch), origin and policy checks in the broker, cancellation
on navigation. HTTP cache with `Cache-Control`/ETag revalidation,
origin-separated, size-bounded, persistent only where policy allows.
TLS session resumption per host.
Gate: corpus median load and time-to-first-paint budgets; input latency
during load measured; cache correctness fixtures (stale, revalidate,
no-store, cross-origin isolation).

## Non-goals for M2
HTTP/2 and HTTP/3 (revisit after M2c measurements; HTTP/1.1 parallelism
is the bigger win at this scale), WebSockets (separate milestone),
proxy support, weakening any existing security policy for speed.

## Risks
- Reorder/retransmission bugs corrupt streams silently: byte-verify
  fixtures and corpus screenshot evidence are mandatory, not optional.
- RX ring exhaustion under parallel load: measure drops, size from data.
- Keep-alive framing errors poison reused connections: fail closed to a
  fresh connection on any ambiguity.

## Addendum: framing and compression (local audit, 2026-12-12)
- Requests already use HTTP/1.1 but send `Connection: close` and
  `Accept-Encoding: identity` (src/net.rs request builder).
- `http::complete` rejects trailing bytes, so a coalesced next response
  in the same TCP segment currently fails. M2a must return consumed
  length + leftover handling and a reusable flag, failing closed on
  duplicate Content-Length, chunked+length, or unsupported encoding.
  `scripts/keepalive_spec.py` + `scripts/test_keepalive_spec.py` are the
  host-tested reference specification for that change (19 tests with the
  corpus suite, passing locally, unpushed).
- Gzip is unsupported (`Content-Encoding` other than identity is an
  error), so text resources transfer uncompressed — typically 3-5x the
  bytes for HTML/CSS/JS. Add bounded gzip/deflate decoding (streaming,
  output cap = existing MAX_BODY, zip-bomb safe) as M2a.1 once keep-alive
  lands; measure on the corpus before/after.

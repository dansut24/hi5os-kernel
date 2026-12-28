# Hi5Browser per-phase timings

Guest serial markers, 10 ms ticks (PIT ~100 Hz). A zero reading means
below clock resolution, not zero cost. Markers are emitted per fetch
(document, stylesheet, script, image, API) and grouped by sequence.

## Fetch markers (src/net.rs)

Block: `FETCH_SEQ` ... `FETCH_TOTAL_TICKS`. All values hex via
`serial::metric`, like existing markers.

| Marker | Meaning |
|---|---|
| `FETCH_SEQ` | Monotonic fetch counter in `Nic`; starts a block |
| `FETCH_SECURE` | 1 for HTTPS, 0 for HTTP |
| `FETCH_DNS_TICKS` | DNS A lookup incl. ARP for DNS server; 0 on cache hit / numeric / reuse |
| `FETCH_DNS_CACHE_HIT` | 1 if served from the TTL DNS cache |
| `FETCH_ARP_TICKS` | ARP for the next hop; 0 on reuse |
| `FETCH_TCP_TICKS` | SYN to handshake ACK sent; 0 on reuse |
| `FETCH_TLS_TICKS` | BearSSL handshake + verification + request write (`hi5_tls_request`); 0 for HTTP/reuse |
| `FETCH_REUSED` | 1 if the pooled keep-alive connection served this fetch |
| `FETCH_TTFB_TICKS` | Request sent (end of TLS phase for HTTPS) to first response byte; 0 if coalesced leftover bytes were already buffered |
| `FETCH_DOWNLOAD_TICKS` | First byte to complete framed body |
| `FETCH_DECODE_TICKS` | Final `complete_reuse` call: framing compaction + gzip decode |
| `FETCH_WIRE_BYTES` | Response bytes received incl. headers and any coalesced next-response bytes |
| `FETCH_BODY_BYTES` | Decoded body bytes (0 for redirect/error blocks) |
| `FETCH_TOTAL_TICKS` | Fetch start to complete body; excludes close/park, which still happens before `HTTP_DOWNLOAD_OK` |

Notes and ordering contracts:

- Timing markers are emitted before `HTTP_DOWNLOAD_OK` /
  `HTTP_ERROR_PAGE`, preserving the completion-marker-after-close/park
  contract the network harness depends on.
- A stale pooled connection emits its own block, then the fresh retry
  emits the next `FETCH_SEQ`. Both count; that is the real cost.
- Redirect hops are separate fetches/blocks.
- A failure before a stream exists (e.g. TLS verification) may leave a
  block without `FETCH_TOTAL_TICKS`; parsers must ignore incomplete
  blocks. RMM connect emits DNS/ARP/TCP markers without a `FETCH_SEQ`
  block; parsers must ignore stray markers outside a block.
- Phases do not sum exactly to total: request construction, DHCP
  configure, entropy/clock checks and serial logging sit between them.
  That gap is itself a signal.

## Page markers (src/desktop.rs)

| Marker | Meaning |
|---|---|
| `BROWSER_DOCUMENT_FETCH_TICKS` | Navigation start to document fetch complete (all redirect hops) |
| `BROWSER_PARSE_TICKS` | Charset decode + HTML parse/layout + link scan in `classify_document` |
| `BROWSER_FIRST_PAINT_TICKS` | Duration of the first `draw()` after classification |
| `BROWSER_NAV_FIRST_PAINT_TICKS` | Navigation start to first paint complete |
| `BROWSER_NATIVE_CSS_TICKS` | Existing: stylesheet fetch+parse stage |
| `BROWSER_NATIVE_SCRIPT_TICKS` | Existing: script stage (fetch ticks separate) |
| `BROWSER_NATIVE_IMAGE_TICKS` | Existing: image fetch/decode stage |
| `BROWSER_NATIVE_TOTAL_ASSET_TICKS` | Existing: graphics stage total |

## Corpus reporting

`scripts/public_corpus.py: extract_fetch_timings` groups blocks,
ignores incomplete/stray markers, and reports per-fetch records plus
phase totals in ticks and ms, wire/body bytes, fetch and reuse counts.
`extract_metrics` also surfaces the page tick markers (last + max).
Host tests: `scripts/test_public_corpus.py` (`FetchTimingTests`).

## Reading the numbers

- Compare like with like: same site, same RAM profile, cold vs warm
  (DNS cache / pooled connection state differs).
- Fixture numbers prove instrumentation engages; they are not real-site
  speed claims. Real-site qualification remains the corpus/public-web
  gate, which is currently blocked by google/images/default-bbc.
- Expected first-order findings to check: TLS handshake share on cold
  fetches, TTFB vs download split on large pages, subresource fetch
  count (serialisation cost M2b attacks), parse vs paint on heavy DOM.

# Build 128 — CSS tokenisation, inline flow and bounded JS credit

Build 127 required CI green. Public diagnostics (continue-on-error) still report BBC fuel exhaustion with 380 accepted embedded rules, zero declared external sheets and 16 images, and Google JavaScript interstitial. Do not count them as qualified.

Replace naive separator splitting in supported CSS parser with quote/parenthesis/bracket-aware token scanning, remove CSS comments outside strings, preserve selectors containing commas in quoted attributes, skip statement at-rules, handle simple spacing shorthands (uniform maximum approximation) and respect explicit inline display flow. Add boot fixture for quoted attribute, semicolon in url, comments and actual inline row placement. Not a full CSS parser or full box model.

JS uses bounded rolling fuel at host-controlled call boundaries, keeping the Build 127 per-call credit and all wall-clock/cancel limits, up to 8 times the initial total credit on heaps >=128 MiB. No refill inside guest, no recovery after a trap, low memory retains old limit. Instrument executed script bytes and consumed fuel without logging script source. This addresses cumulative document fuel exhaustion, not unsupported DOM APIs or single-call exhaustion. Full qualification pending. No production changes.

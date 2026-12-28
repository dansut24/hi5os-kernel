# Hi5Browser rendering (programme milestone M4) — audit and plan

Baseline: Build 52 / NT49 (`001600e`). Local audit, not yet implemented.

## Audit findings (src/webpage.rs, src/desktop.rs)

1. **The document model is a flat block list, not a DOM tree.**
   `Page` holds up to 4096 `Block`s, each with a fixed 192-byte text
   buffer, style fields, and layout-group metadata (grid/flex tracks,
   depth 3). The JavaScript DOM is a shim injected into QuickJS
   (`__h5make` objects with id/tag/classes/attributes/listeners), synced
   back to blocks. This is pragmatic and bounded, but it caps fidelity:
   text truncates at 192 bytes per block, nesting is approximated by
   groups, and selector/layout behaviour diverges from spec in ways
   real sites notice.
2. **Hard caps everywhere:** 3072 CSS rules, 32 stylesheets, 128 CSS
   variables, 1024 links, 128 images decoded at max 320x180. Modern
   pages exceed several of these; hitting a cap must degrade visibly in
   diagnostics, not silently.
3. **Parse is whole-document.** `desktop.rs` downloads the full body
   (up to 4MiB), decodes, then `parse_at_width` lays out. First paint
   waits for the slowest byte and the full parse; the cooperative image
   queue (Build 334) and early-paint ordering are mitigations, not
   incremental rendering.
4. **Layout/paint live in the desktop/kernel**, sharing the BSP with
   input and networking. A long layout or script directly taxes input
   latency; there is no display list, so repaint re-derives geometry.
5. **What already works and should be kept:** bounded fail-closed
   parsing, CSS variables/specificity/`!important`, grid/flex basics,
   forms, image decode via the pinned C decoder, screenshot/serial
   qualification evidence.

## Plan, staged

### M4a — Streaming parse + early paint
Feed the parser as body bytes arrive (broker M2c provides chunks);
paint after head + first body blocks, re-layout incrementally as more
arrives. Parser must be resumable at arbitrary byte boundaries —
fixture-test every split point of a representative document.
Gate: corpus time-to-first-paint budget; split-point fixture green.

### M4b — Display list + invalidation
Layout produces a retained display list (rects, text runs, images with
geometry); paint walks the list; DOM/style mutations invalidate only
affected blocks. Scroll becomes list translation, not re-layout.
Gate: scroll/input latency during load on corpus; screenshot diffs
against pre-change rendering for fixture pages.

### M4c — Raise caps from data
Use M1 corpus diagnostics to rank which caps actually bite (blocks,
text length, rules, images) and raise/replace them with heap-budgeted
allocations, keeping hard ceilings per memory tier. Text buffers become
owned strings with a per-page byte budget.
Gate: corpus cap-hit counters published; no cap raised without a
memory-tier budget and a malformed-input fixture.

### M4d — Renderer process boundary
Move parse/layout/JS into the CPL3 renderer (native QuickJS worker is
the seed); kernel/desktop keep compositing, input, broker IPC. DOM shim
becomes real bindings over the block model first, tree model only if
corpus evidence demands it.
Gate: renderer crash/fuel exhaustion leaves shell responsive; existing
isolation gates re-qualified.

## Non-goals
Pixel-perfect spec layout, GPU compositing, WebGL/canvas parity.
Fidelity follows corpus evidence, not spec completeness.

# Hi5Browser BBC fix batch (Build 347 follow-up)

Daniel's Build 347 UTM test of https://www.bbc.co.uk/ (run #347,
https://github.com/dansut24/hi5os-kernel/actions/runs/52290617779):
first content ~15s, ~5 minutes total, scroll worked, nav stacked and
centred, no headlines/images/CSS layout in the viewport, banner
"JavaScript time slice exceeded".

## Diagnosis

- Load order was fully serial: document, parse, paint, all CSS, reparse,
  3 early images, **all** JavaScript (defer/async/module attributes
  ignored, modules preloaded before classics), then remaining images with
  a 250ms artificial delay each. One 30s script slice exceed aborted the
  whole JS pipeline and killed the worker; DOM sync never ran. There was
  no total JS budget and no per-script timing.
- Layout: BBC uses no external sheets and ~430 accepted inline rules, so
  caps were not binding. `ul>li>a` nav stacked because flex grouping only
  covered direct children, float was unimplemented, and inline packing was
  gated shut by padding/margin/background/centred alignment. Row height
  inflation (padding+margin up to +160px/block, min-height to 180px)
  pushed headlines screens below the fold. `@supports`/`@layer` rules
  were skipped entirely; `<template>`/`<noscript>` content was rendered
  as duplicates; `visibility`/`opacity` were ignored.

## Changes

Script policy (`src/webpage.rs`, `src/desktop.rs`):

- Scripts are classified essential classic / defer / async / module.
  Essential classics run before images as before; defer, async and module
  scripts (including module preload) run **after** the remaining-image
  stage, defer/async in document order, then modules. Standalone JS runs
  with no graphics stage resume immediately.
- The 250ms artificial image-queue delay (and the 500ms first gap) is
  removed; the queue still steps cooperatively through the scheduler.
- Per-script execution ticks (`WEB_CORE_JS_SCRIPT_TICKS`, eval + Promise
  jobs) and a total execution budget of 6000 ticks (60s, fetch excluded).
  Essential classics and lifecycle events are exempt; once the budget is
  spent, remaining defer/async/module scripts are skipped unfetched and
  counted (`WEB_CORE_JS_SKIPPED_BUDGET`).
- A time-slice kill destroys the native worker, so remaining scripts and
  DOM sync cannot run. The pipeline now finishes degraded instead of
  aborting: static page retained, image stage still completes, banner
  "JavaScript time slice exceeded - static page retained",
  `WEB_CORE_JS_SLICE_EXCEEDED` / `WEB_CORE_JS_EXEC_TICKS` markers.
  Worker restart with DOM re-bootstrap (interrupt survival) is a later
  stage, not attempted here.

Layout (`src/webpage.rs`):

- Row height: vertical padding+margin contribution capped at 28px per
  row; min-height capped at 60px for text blocks (180px otherwise).
- Inline packing relaxed: padding/margin/background allowed per cell,
  centred rows centred as a unit, and `float:left/right` items pack
  across flows (`ul>li>a` nav). Flex items may contain multiple blocks.
- `<template>` and `<noscript>` subtrees are skipped (scripts enabled);
  `visibility:hidden/collapse` and `opacity:0` hide, with
  `visibility:visible` children shown again; `display:none` still sticks.
- `@layer` recurses in source order (layer precedence not modelled);
  `@supports` recurses when every tested property is implemented
  (display values checked against the layout model).
- Image `srcset`: smallest candidate at least 320w, else largest;
  placeholder `src` falls through to `data-src`/`srcset`.
- Diagnostics markers after CSS parse: `BROWSER_DIAG_DROPPED_SELECTOR`,
  `BROWSER_DIAG_DROPPED_AT_RULE`, `BROWSER_DIAG_DROPPED_DECL`,
  `BROWSER_DIAG_HIDDEN_DROPPED`, `BROWSER_DIAG_FIRST_HEADING`,
  `BROWSER_DIAG_LAYOUT_BLOCKS`, `BROWSER_DIAG_TOTAL_ROWS`.

Fixtures: webpage self-tests reproduce the BBC modes (floated/padded/
centred nav packs one row at 503px, `@supports` grid + `@layer`,
template/noscript/visibility/opacity, height cap, srcset, multi-block
flex) under `BROWSER_BBC_LAYOUT_OK`; the browse harness adds a defer
ordering page (essential, then image, then deferred script) and the
queued-image scroll check now uses server latency instead of the removed
client delay.

Deferred, with reasons: wider default browser window (560px legacy
window is shared by all apps and many fixtures; browser-specific sizing
needs its own pass), `<picture>`/`<source>` selection, M2b stage 2+
(parallel connections give no BBC gain until script policy lands; this
batch is that policy), HTTP cache, incremental paint/box tree, TCP
window, JS interrupt survival. No real-site speed claim is made; BBC
timing is Daniel's retest.

## Batch 2 (Build 352 follow-up)

Daniel's Build 352 UTM retest (run #352,
https://github.com/dansut24/hi5os-kernel/actions/runs/52346727285):
load a lot faster, Welcome heading + hero image + headline card (black
background, white headline, summary, News label) render on scroll —
images/headlines/CSS work. Remaining defect: nav
Home/News/Sport/Weather/iPlayer stacked vertically centred, pushing
content down; oversized type/image, single-column density.

Diagnosis (code audit; BBC fetch blocked in the sandbox): the batch-1
fixture nav packs via floated `li` with no flex ancestor at 503px, but
real BBC markup likely hits (1) the single-item flex/grid ancestor trap
— a group id disabled inline packing and a one-item group forms no row,
with `display:contents` making it worse; (2) the 503px viewport (560px
window) sitting behind desktop `min-width` breakpoints, so a mobile
stack may be correct CSS for that width, with only ~152px content
height; (3) packable gates (width/max-width, heading kind, alignment
mismatch/right, `a{display:block}` distinct flow, len-0 id placeholders
breaking runs); (4) selector drops (pseudo-classes, sibling combinators,
96-byte cap); (5) media parser rejecting rem/`not`/range/unknown
features and killing the whole clause.

Changes (`src/webpage.rs` unless noted):

- A. Packing is now the fallthrough when a flex/grid group produces no
  row (single-item trap, narrow width), constrained to the same
  group+item so it never crosses flex/grid items. Len-0 id placeholders
  are skipped in pack runs, flex intrinsic sizing and group item
  collection. `display:contents` children promote to the grandparent's
  layout/group/flow context.
- B. Packable relaxations: short heading-kind blocks, `width`/`max-width`
  100%, any alignment (centred only if all centred, right only if all
  right), and explicit `display:block` on an inline tag inherits the
  parent flow when the parent floats or is inline-block
  (`li{display:inline-block} > a{display:block}` nav).
- C. Media: rem widths, range syntax (`(width >= 600px)`,
  `(400px <= width <= 800px)`), leading `not`, and unknown features
  (hover/prefers-*/orientation/height) ignored rather than
  clause-killing when a width feature decides; an unknown-only clause
  still does not apply.
- D. Selectors: dynamic pseudo-classes (`:hover`/`:focus`/...) and
  pseudo-elements (`::before`/...) keep their rule but never match;
  structural pseudo-classes (`:first-child`, `:nth-child(2n+1)`,
  `:nth-of-type`, ...) match the DOM sibling chain (`:last-child`/`:only-child`/`:nth-last-*`/`:empty` never match: styles are matched during the single parse pass before later siblings/children exist, so matching them would match everything); `+`/`~`
  sibling combinators match previous element siblings; selector cap
  96 -> 256 bytes.
- E. Browser window (`src/desktop.rs`): first open uses the Office
  default size (75% x 80% of the desktop) instead of the 560px legacy
  window; switching away to a legacy app shrinks back. Parse width is
  aligned to draw width (`win.w-49`, was `win.w-57` parse vs `win.w-49`
  draw, hit-testing fixed to match). Density caps: font size max 36px
  (was 48), displayed image height max 260px. Reparse on maximise is
  deferred: CSS bytes/JS/image state are not retained for a reparse, so
  layout reflows at the new draw width but media-query selection is
  stale until reload (maximise, then reload, for the wide layout).
- F. Diagnostics appended after the existing markers (order preserved):
  `BROWSER_DIAG_VIEWPORT_W`, `BROWSER_DIAG_DRAW_W`,
  `BROWSER_DIAG_CONTENT_H`, `BROWSER_DIAG_IMAGE_BLOCKS`,
  `BROWSER_DIAG_FIRST_IMAGE`, `BROWSER_DIAG_BLOCK0..7` (packed
  kind/align/float/group/inline/len/width%/max%/font/padding/margin).

Fixtures: webpage self-tests add the single-item flex trap (5-item nav
packs one centred row at 503px), `display:contents` flex promotion,
block-`a` in inline-block `li` with an id placeholder in the run,
short-strong/width-100%/mixed-align packing, media rem/range/not/
unknown, and selector hover/pseudo-element survival + nth-child +
sibling combinators + long selector, under `BROWSER_BBC_LAYOUT_OK`
(detail bits 6-11). No real-site claim: BBC nav/density is Daniel's
retest on the next UTM artifact, ideally maximised-then-reloaded as
well as at the new default size.

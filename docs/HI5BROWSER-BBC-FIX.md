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

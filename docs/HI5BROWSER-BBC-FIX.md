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

## Batch 3 (Build 353 follow-up): visual identity + nav/JS fixes

Daniel's Build 353 test: window near-full/maximised in both builds, nav
still stacked centred, JS banner back to "time slice exceeded". Diagnosis
(ranked code-path hypotheses, BBC HTML unavailable in sandbox): packing
could not cross flex/grid items or differing flows (flex-item nav, not
floated), batch 2 introduced a media bug (`screen and
(prefers-color-scheme: dark)` applied unconditionally), first-open sizing
was bypassed by maximised/parked windows and `reflow()` never included
Browser, and the 60s JS budget did not bound a single script (30s eval +
120s Promise checkpoint, essentials exempt).

Changes:

- Nav (P1/P5, `src/webpage.rs`): packing fallthrough now packs
  nav-shaped runs across flex/grid items of the same group (or same outer
  item): each item contributes exactly one short (<=40 chars) block, at
  least three items, total intrinsic width fits; differing flows are
  allowed for this case only. Multi-block items (cards) break the run on
  their second block, so article cards do not pack. Flex intrinsic sizing
  accepts `width:100%` items. Media clauses: a leading `screen`/`all` no
  longer decides the clause; unknown features (prefers-*, orientation,
  hover, ...) are ignored only when a width feature decides, an
  unknown-only clause never applies, and `not` with a media type negates
  the type test with features still required for a non-matching type
  (`not print and (min-width:900px)` false at 503, true at 1000;
  `not screen and (min-width:900px)` true at 503).
- Window (W1/W2, `src/desktop.rs`): Browser first open is maximised
  (`BROWSER_WINDOW_MAXIMISED_FIRST_OPEN`) with the Office default as the
  restore rect, so the first parse viewport is the full desktop width.
  `reflow()` (display/scale change) now includes Browser for the
  foreground window and parked slots instead of resetting it to the
  560px legacy rect. Parked-window restore still preserves a deliberate
  size/maximised state (no user-sized flag yet).
- JS (S1/S2, `src/webpage.rs`, `src/webjs.rs`): each script's slice is
  capped by the remaining 60s page budget — defer/async/module
  `min(30s, remaining)`, essential classics and bootstrap keep a 15s
  floor, lifecycle/DOM-sync 5s — and eval + Promise checkpoint share the
  cap (checkpoint budget is the remaining slice, not a fixed 120s).
  Essential, bootstrap and lifecycle ticks count into `exec_ticks`.
  Slice death records phase/kind/index/bytes
  (`WEB_CORE_JS_SLICE_PHASE/KIND/INDEX/BYTES`, kind 0 essential, 1 defer,
  2 async, 3 module, 4 bootstrap, 5 lifecycle, 6 sync) plus
  `WEB_CORE_JS_ESSENTIALS_DONE` and per-script
  `WEB_CORE_JS_SLICE_CAP_TICKS`. If the slice dies after essentials
  completed, the banner degrades to "JavaScript partial - deferred
  scripts stopped, static page retained" instead of implying total
  failure. Worker restart after a slice kill is still deferred.
- SVG subset (`src/webpage.rs`): inline `<svg>` and external `.svg`
  images rasterise as image blocks. Bounded safe parser: rect, circle,
  ellipse, line, polyline, polygon and path (M L H V C S Q T A Z,
  absolute/relative, curves flattened, arcs as chords), fill/stroke with
  inheritance and `currentColor`, opacity, viewBox scaling,
  translate/scale/matrix transforms. No script, no external references,
  no `<use>`/`<image>`/`<text>`; unknown elements are skipped. Caps:
  512 KiB input, 1024 shapes, 20000 points, depth 32, raster <=320x180,
  even-odd fill. Inline slots carry no URL, so the desktop image queue
  does not fetch them. Nested `<svg>` truncates at the first `</svg>`.
- Colour fidelity (`src/webpage.rs`): `border`/`border-*`/`outline`
  (width/style/colour, one width+colour model), `border-radius`,
  `box-shadow` presence (fixed offset shadow), and two-stop
  `linear-gradient`/`radial-gradient` backgrounds including
  `background-image: linear-gradient(...)` (vertical blend; direction
  ignored). `background-image: url(...)` is still not fetched.

Fixtures: webpage self-tests add the page-grid ancestor +
`ul{display:flex} li>a>span` centred-label nav packing at 739px, the P5
media cases, inline SVG logo pixels (rect/path/circle) + external SVG
image + script-only SVG dropped, and border/radius/shadow/gradient
fields, under `BROWSER_BBC_LAYOUT_OK` (detail bits 12-15, so
`BROWSER_BBC_LAYOUT_DETAIL=0xffff` when all pass).

Deferred, with reasons: JS worker restart + DOM re-bootstrap, JS
style/class mutation sync-back, background-image url() fetch, `<use>` /
`<text>` / arc-accurate SVG, per-side box model and positioning/overflow
rows, cookies/storage/POST, picture/source, M2b stage 2+ / M2c cache /
M4 incremental paint, video playback (programme-level). No real-site
claim: BBC nav/logo/banner is Daniel's retest on the next UTM artifact.

## Batch 4 (Build 354 retest): SVG icon sizing, use/text

Daniel's Build 354 screenshots: banner improved to "JavaScript partial -
deferred scripts stopped", hero black panel/headline/summary/Live render,
but SVG nav icons rasterised enormous (red News / blue Sport shapes fill
the viewport, each nav item a screen tall) and the BBC logo was three
black squares with no letters.

Root cause: `image_size()` treated any declared width as "fill the
column" (`desired = max.min(600)`), and inline SVG blocks always carry
`width_px` (CSS, attribute, or the raster size), so a 16px icon
displayed at column width, capped only by the 480x260 hero caps.

Fixes (`src/webpage.rs`, `src/web_text.rs`):
- Declared CSS/attribute image size honoured exactly; percentage widths
  resolve against the column; `max-width` caps apply; small intrinsic
  images (<=96px, icons/logos) are never upscaled. Hero/card caps
  (480x260) unchanged for large images.
- Inline SVG want-size resolves `width:%` against the viewport and
  honours `max-width` (px and %); em/rem already resolved via `length()`.
- Small image blocks (<=64px) are packable inline items and flex
  intrinsic items, so icon+label nav items pack in one row; packed row
  height uses cell height.
- SVG `<use href="#id">` same-document sprite references (symbol
  viewBox honoured, x/y/width/height, depth-capped, external refs never
  fetched) and bounded `<text>` (x/y, font-size, weight, fill,
  text-anchor, glyph-mask raster via web_text). `rotate()` transforms.
- Fixture: BBC-like header (logo blocks+letters via use/text, sign-in,
  icon+label nav, search field) under BROWSER_BBC_LAYOUT_DETAIL bits
  16-19 (0xfffff when all pass).

Note: `src/web_text.rs` is outside the focused-CI allowlist and the next
run number is a multiple of 5, so batch 4 CI is a full checkpoint.
Deferred: SVG external sprite files, tspan positioning, textPath,
fill-rule nonzero, background-image url(), positioning/box model,
cookies/storage, video (programme).

## Batch 5 (layout/JS quick wins, audit follow-up)

Six audit findings, no real-site claim (BBC retest is Daniel's):

1. Line height: row height was `2 * font_size` per wrapped line and
   `line-height` was unparsed. Normal is now 5/4 of font size (16px text
   20px/line, headings unchanged at 30px); `line-height` parses unitless
   factors, percentages, and px/rem/em lengths, inherits (unitless as a
   factor, lengths as px), and `normal` resets. The `font:` shorthand
   slash form is still not parsed.
2. Image cap: `image_size` capped width by `cap_w * aspect`, which does
   not cap wide images at all. Now `min(desired, cap_w, cap_h * aspect)`;
   a 600px-declared 320x100 image displays 480x150, not 600x187.
3. Controls: input/button paint capped at 420/180px grey with dark text
   regardless of declared colours, and a missing placeholder invented
   "Enter search text". Paint now uses the cell width and declared
   background/colour (contrast-guarded, focus tint only when no declared
   background); no placeholder paints blank (single-space sentinel keeps
   the field in layout/hit-testing), and the `size` attribute gives an
   intrinsic width when CSS declares none.
4. Visually-hidden: `.sr-only` detection required `position:absolute`
   plus clip or exactly 1x1. Now a clip alone, or declared 1px width with
   declared <=1px height/min-height, or a 1x1 `img` attribute pair, is
   gone; unset width/height (0/auto) never counts. CSS rule-cap drops
   are counted (`BROWSER_DIAG_RULE_CAP_DROPPED`, appended after the
   BLOCK0..7 markers) instead of silently truncating the sheet; scanning
   continues after the cap so the count is real (per-rule, per-selector
   once the cap fills mid-rule).
5. JS banner: any skipped/error script reported "JavaScript partial".
   The policy is now a pure `js_banner` in `webpage.rs`: "partial" is
   reserved for slice-exceeded and budget-skipped stops; skipped-only
   and errors-after-essentials are neutral "JavaScript active - ..."
   status, and executed==0 stays "No supported JavaScript executed".
6. Flex/grid: the flex former and inline packing rejected
   images/controls, so a search input+button could never share a row.
   Both now accept kind 2/3/4 at intrinsic width (declared width, else
   placeholder/label/alt text plus padding, bounded; multi-block flex
   items containing a control/image sum their blocks). `button`/`img`/
   form controls are inline-level for flow packing. Grid `auto` is a
   sentinel resolved to the item's intrinsic width when feasible (short,
   control or image items, leaving >=24px per remaining fr track),
   otherwise 1fr; `minmax(..., auto)` also maps to auto. Track minimum
   drops 80px -> 24px, so icon columns (40px 1fr) form.

Fixtures: webpage self-tests add one bit per item under
`BROWSER_BBC_LAYOUT_OK` (detail bits 20-26, so
`BROWSER_BBC_LAYOUT_DETAIL=0x7ffffff` when all pass): line-height
plain/unitless/px/inherited/rem, wide+tall image caps, blank
placeholder + declared control colours + 600/300px packed cells,
clip-only/1x1/tracker hidden with narrow-visible retained + rule-cap
count, banner skipped/errors/budget/slice policy, flex and packed
search rows + flex logo row, grid auto intrinsic + 40px track.

Deferred unchanged: M2b stage 2+ / M2c cache / M4 incremental paint,
JS worker restart, background-image url(), positioning/box model,
cookies/storage/POST, picture/source, video (programme).

Batch 5 addendum (screenshot-loop cycle 1, corpus 2026-12-28):
- Empty-body 302 hang (Google Images): first TLS read filled the
  2048-byte buffer, redirect was found, then `stream.finish()` never
  returned. Root cause is BearSSL `br_sslio_close()`: it loops while
  the engine is not CLOSED and ignores `run_until()` failure, so a
  failed record write after `shutdown_recv` (or any failure leaving
  the engine unclosed with unread app data buffered) spins forever.
  `hi5_tls_close` is now a bounded discard loop over `br_sslio_read`
  (64 iterations, recv-callback deadline bounds the close_notify
  wait, every failure breaks); TCP FIN follows in Rust as before.
  Fixture: `navigation_test` covers an empty-body 302 whose headers
  exceed one 2048-byte read (partial headers -> no redirect yet,
  complete headers -> Location). No Google claim: the redirect target
  is the /sorry/ bot wall, recorded not chased.
- example.com: current HTML has no H1 and no link at all (one
  paragraph + `/s.js`); the translations and "Learn more" link are
  JS-injected via `insertAdjacentHTML`, which does not exist yet
  (Batch C innerHTML/fragment work). `LAYOUT_BLOCKS=1`/`LINKS=0` is
  correct static parse, not a layout defect. The misleading
  "JavaScript partial" banner is fixed by item 5 above: the script
  errors with executed==0, so the banner is now "No supported
  JavaScript executed" (fixture added to the banner self-test).
- GOV.UK screenshot-gate follow-up (Daniel ask, same batch): compared
  against live gov.uk HTML/CSS. Fixes: `display:table/table-row` is a
  flex row and `table-cell` an inline item (search item-wrapper);
  `text-indent:-5000px` hides the submit label (was truncated "Sea");
  absolutely-positioned 100%x100% SVG icon displays at intrinsic raster
  size, never column-wide (giant magnifier band); a section heading no
  longer packs into a preceding control/image row ("Popular on GOV.UK"
  joined the search row); dominant non-white row background paints
  across the full row (ancestor-bg approximation: blue header band was
  islands on white); `HTMLElement`/`HTMLScriptElement`/`Element`/
  `Node`/`HTMLInputElement`/`HTMLButtonElement`/`HTMLAnchorElement`/
  `HTMLImageElement`/`Image` globals exist and bound nodes carry the
  matching prototype (GOV.UK scripts died on `HTMLElement is not
  defined`). Fixture bit 27 (detail `0xfffffff`): table search row,
  indent-hidden 50px submit, heading separation; browse api fixture
  asserts `instanceof HTMLElement`. Ranked next, not this cycle:
  flex-grow/max-width container centring (Menu/search right-aligned),
  skip-link `:not(:focus)` visually-hidden, SVG even-odd counters in
  the crown, cookie-banner JS sync-back, `insertAdjacentHTML`.

Cycle 2 (2026-12-29, Daniel priority HTML/CSS/JS + YouTube staged):
- JS eval containment: root cause of the YouTube stall (1.26MB bundle,
  ordinal 29/43, queue never finished, no thumbnails requested) was
  operator precedence in `NativeSession::start_deferred`: `.min(slice_ms)`
  bound only to the final else arm, so eval/module/job ops always ran
  with a 30s worker budget regardless of the armed slice. Fixed in
  webjs.rs (also sync exchange, deadline slack 200->50 ticks, deadline
  checked inside the poll loop). Per-script cap 30s->12s, >256KB
  bundles 6s, essential floor 15s->8s, plus a step_js watchdog that
  finishes degraded (banner, image stage, scroll) if a slice overruns
  its cap by >1s even if the worker interrupt never reports.
- Layout: flex-grow/flex shorthand, justify-content
  (center/end/space-between/space-around/evenly) in flex rows and
  packing, container max-width/width propagation to children (centred
  containers no longer run full viewport width), group max/centre in
  grid/equal tracks.
- Skip-link: `left/top:-9999px` absolute pattern hides; `:not(:focus)`
  already matched correctly (fixture covers both).
- SVG: combined-subpath fill with fill-rule evenodd/nonzero (winding),
  so counters/holes (GOV.UK crown) no longer paint solid.
- Video stage 1: `<video poster>` image block + play badge, dark
  placeholder + badge without poster. No playback claim.
- JS DOM: insertAdjacentHTML/Text, innerHTML text-level, append/
  prepend/remove/replaceWith/before/after, style object + dataset +
  hidden, sync-back of hidden/display:none/visibility and style
  colour/background. customElements define/upgrade, attachShadow,
  Intersection/Mutation/ResizeObserver shims, Event/CustomEvent,
  performance timing/mark/measure, URL/URLSearchParams,
  TextEncoder/Decoder, geometry stubs.
- YouTube S1 (site-specific, labelled): native ytInitialData
  extraction of bounded title/thumbnail/related entries with watch
  links; watch page og:title + poster/related + honest
  playback-not-supported note. Not the YouTube app, not playback.
Fixtures: detail bits 28-33 (flex/justify/container, skip-link, SVG
fill-rule crown, video poster, YouTube extraction, JS DOM shims +
sync-back), detail 0x3ffffffff when all pass.
Qualification (final code): host 46/46, Hi5FS PASS, UEFI build exit 0,
smoke 512 PASS detail 0x3ffffffff, network length PASS, plain browse
PASS 10, perturbed-latency (queued-image 0.35s->1.0s) browse PASS 10
(network.py restored hash-identical).
Screenshot gate after-cycle2 (GOV.UK, example, HN, Wikipedia, Bing,
YouTube home/watch): GOV.UK skip-link gone (escaped-ident selector
fix for :not(.\:focus)), crown detailed, search restored, Popular
3-col; example insertAdjacentHTML runs; YouTube watch title/poster
thumbnails with play badge/related + honest note, queue finishes
degraded with slice death reported and images loaded; YouTube home
signed-out feed has no video list for this client, honest note shown,
queue finishes degraded (was blank JS wall, queue never finished).
Known: Wikipedia RL bundle now dies in slice (executed 0, static
readable, images loaded) - containment holds, execution regression
recorded for next cycle. No playback claim.

Cycle 3 (2026-12-29, reference-audit ranked fixes 1-6 + typography +
Web APIs; local only at time of writing, CI #357 cycle-2 gate separate):
- 1 Inline formatting: root cause was cycle-2 container-cap
  propagation setting max_px on every descendant, which silently
  disqualified inline packing site-wide. Packing now ignores
  max-*, punctuation fragments join their line, <br> separates
  lines (break generation), and cross-item nav packing is limited
  to links/controls/images so headings/prose are not packed into
  nav rows. Wikipedia welcome/counts/article text and HN rows now
  form single lines.
- 2 Table layout: tr is a flex row, td/th/table reset inherited
  text-align, presentational bgcolor/width/align/colspan honoured
  (CSS wins), flex item width sums inline fragments and takes
  declared cell widths, right-aligned final cell takes leftover
  (HN login), and a single nested item taller than a row surfaces
  its inner rows instead of one giant card (HN story table).
  HN: orange header, beige body, left-aligned ranked rows inline.
- 3 Flex header: margin-left/right:auto (incl. 4-value shorthand)
  pushes items, flex-grow inherits from item container to its
  first text block (GOV.UK Menu/search right), align-items/
  align-self centre/end via cell dy offset in flex and packed
  rows, justify-content already present. Bing nav horizontal,
  Wikipedia tabs/account links on rows.
- 4 Container: ancestor background (nearest non-white ancestor)
  paints the full row behind centred containers (GOV.UK hero has
  no white notch, search row sits inside the hero), html/body
  background fills the viewport, box-sizing parsed (model is
  border-box), padding/margin split vertical/horizontal with
  longhands. Note: GOV.UK's current header is brand blue
  (#1d70b8), not black; the audit's black-header expectation was
  outdated, verified against live CSS.
- 5 Backgrounds: page background-image url() with cover fit for
  body/html/full-page-container selectors or background-size:
  cover rules, plus labelled Bing iotdUrl extraction (.jpg
  variant; WebP decode unsupported). Per-element background
  images/sprites are not page backgrounds. Decoded photo is
  bounded 320x180, so cover upscales (pixelated on Bing).
- 6 Positioning: hidden submit controls are recorded so no
  synthetic full-width "Search / Submit" bar is added (Bing);
  synthetic submit is bounded width. Absolute/fixed headers and
  footers still lay out in flow; no overlay/z-index model yet.
- Typography: pt/pc/in/cm/mm/vh/vw/ch/ex lengths, root font-size
  pre-scan for rem scaling (62.5% pattern), font-size %/keywords,
  light-dark() and more named colours, Latin diacritic folding
  and Cyrillic/Greek transliteration instead of "???" (CJK/
  Arabic/Hebrew/Indic still "?" until a Unicode font lands).
- Web APIs added (bounded, honest stubs): localStorage/
  sessionStorage (in-memory per page, not persisted), history
  push/replaceState (same-document), getComputedStyle (inline
  style + defaults, no cascade), extended matchMedia
  (height/orientation/prefers-*/hover/pointer, and/comma/em),
  generic element event listeners + dispatchEvent, fetch with
  headers/Request/URL input and Response headers/arrayBuffer/
  blob, XHR setRequestHeader/getResponseHeader, atob/btoa,
  crypto.getRandomValues/randomUUID (Math.random-based, NOT
  cryptographic), Blob/File/FormData/Headers/Request/Response,
  URL.createObjectURL, CSS.escape/supports, DOMParser/
  XMLSerializer shells, EventTarget + UI event classes,
  structuredClone, document cookie/referrer/visibility/
  collections/getElementsByName/createRange, element
  cloneNode/removeChild/replaceChild/insertAdjacentElement,
  navigator onLine/hardwareConcurrency/clipboard/permissions/
  sendBeacon stubs, screen/scroll/innerHeight/devicePixelRatio.
Fixtures: detail bits 34-41 (inline pack + br, HN table, flex
grow/push, container ancestor bg, page bg CSS + iotd, typography
+ folding, hidden submit, JS APIs), detail 0x3ffffffffff when
all pass.
Screenshot gate after-cycle3 (GOV.UK, HN, Wikipedia, Bing,
example, YouTube home/watch) vs after-cycle2 and the reference
audit: GOV.UK Menu right + hero full width + search inside hero;
HN orange/beige/left rows; Wikipedia welcome one line, article
inline; Bing photo cover + horizontal nav, no giant submit;
example grey page background. Remaining honest gaps: GOV.UK
search input/button geometry and type scale, Wikipedia sidebar/
two-column boxes and account cluster, Bing logo/footer/search
pill and photo resolution, example CJK/Arabic "???", YouTube
app shell/playback (unchanged tier), absolute/fixed overlay
model, per-element background images, WebP decode.

## Cycle 4 + YouTube Y2/Y3 + ad blocking (2026-12-29)

General engine work only; the two labelled site-specific
extractions remain YouTube (ytInitialData) and Bing iotdUrl.

- Request core (net.rs): method/body/headers on the wire with
  Rust-side header validation and forbidden-header dropping,
  response-head capture before body compaction, redirect
  semantics (301/302/303 POST->GET, 307/308 preserve), no
  stale-pool retry for non-idempotent methods, Range requests
  (`get_range`, for media), HEAD sent as HEAD with body blanked
  in the JS layer (transport framing of HEAD Content-Length is
  a known residual).
- Cookie jar (src/cookies.rs, session-only, never persisted):
  Set-Cookie store/send, host-only default, Domain suffix
  match with public-suffix denylist, Secure https-only and
  rejected over http, HttpOnly hidden from document.cookie,
  Max-Age/Expires, __Secure-/__Host- prefixes, bounded
  128/32-per-domain. document.cookie getter/setter wired
  through the jar; cookieEnabled true. Cross-origin scripts
  and API calls send/store no cookies; same-origin and
  top-level navigation do.
- fetch/XHR: POST/PUT/PATCH/DELETE with bodies (string,
  URLSearchParams, FormData urlencoded, Blob text), real
  request headers, credentials omit/same-origin/include
  (include honoured same-origin; cross-origin API remains
  blocked until CORS preflight exists), real response headers,
  XHR setRequestHeader/getResponseHeader(s)/withCredentials,
  sendBeacon POST fire-and-forget. Binary bodies corrupt
  through the text path (documented limit).
- Forms: method=post, hidden fields (CSRF) captured even when
  CSS-hidden, email/password/tel/url/number main field,
  urlencoded body, POST navigation with redirect handling.
  Single visible field + hidden fields; multi-field editing
  and password masking are next.
- Ad/tracker blocking (Daniel-directed product feature):
  network-level suffix match against a curated known
  ad/tracker host list in src/cookies.rs, blocked before
  connect for scripts/API/subresources (top-level navigation
  never blocked), cosmetic hiding of ad-token class/id
  elements, user-controllable in Browser settings ("Block ads
  and trackers", default on, persisted), serial
  ADBLOCK_BLOCKED=<count>. This blocks ad requests; it is not
  YouTube ad-skip via client impersonation (separate decision,
  not implemented).
- YouTube Y2: lockupViewModel extraction (current home/
  search/related schema), renderer-context gate, junk-title
  rejection, main-video dedupe, channel/views/duration,
  mqdefault 320x180 thumbnails, thumbnail prioritisation
  (early image batch 12 when video blocks present). Still
  extraction, not the Polymer app; no playback/MSE/codecs.
- Layout: positioning offsets (left/top/right/bottom,
  z-index, relative/sticky flags) with a bounded overlay
  paint pass for absolutely/fixed positioned leaf blocks in
  z order; grid repeat(auto-fill/auto-fit,minmax(..)) and
  minmax with non-zero minimum; aspect-ratio (inherited to
  thumbnail child); min-width; max-height; image decode cap
  320x180 -> 480x270 with bilinear upscale for images and
  page background (Bing photo less pixelated; WebP decode
  still absent - stb_image has no WebP).
Fixtures: detail bits 42-49 (cookies/adblock, lockup, POST
form+hidden, positioning, grid auto-fill, aspect-ratio,
cosmetic hiding, fetch POST queue+cookie write).

## Stage 4 streaming parse + pixel burn-down (2026-12-29, local only)

- Streaming parse: `http::partial_body` decodes the body prefix
  received so far (Content-Length / chunked incl. partial chunk /
  close-delimited; gzip via tolerant `inflate_partial`, multi-member
  aware) without mutating the wire buffer. `complete_reuse` remains
  the sole authority on framing/CRC/final length; previews are never
  saved, executed or retained as the document (failed/cancelled
  downloads keep the workspace, classify reparses the final body).
- net.rs `StreamHook` threaded through document GET/POST (redirects
  and stale-pool retry included), throttled at 8 KiB decoded then
  doubling thresholds, max 10 paints. Desktop hook parses the prefix
  (1 MiB cap), paints content + "first content shown" status, and
  records early subresource discovery
  (`BROWSER_STREAM_PAINTS/FIRST_PAINT_TICKS/DISCOVERED_CSS/IMAGES`).
  Evidence (after-stage4 corpus): GOV.UK 3 paints (2->5->75 blocks),
  first paint tick 170 vs document complete 190, 2 CSS + 3 images
  discovered early; Wikipedia 4 paints, first 195 vs complete 347,
  2 CSS + 20 images; HN 1 paint; example.com served a 577-byte
  variant in one read (0 paints, correct).
  Remaining stage-4 depth: preload *fetching* interleaved with the
  document download needs the document as a parallel-scheduler job
  (the synchronous Tcp/TlsSocket borrows the Nic); discovery is
  early, fetching still starts at document-complete.
- Pixel: 192-byte text blocks now break at word boundaries (tail
  word moves to the continuation block) — Wikipedia
  "collabor/ated" and "argue/d" fixed in after-stage4 screenshot.
- Pixel: control height no longer double-counts vertical padding
  (38px base already includes it; Wikipedia/GOV.UK search inputs
  were ~60px, now <=52px, more content above the fold).
- Pixel: box-tree cache key now hashes geometry/style (width,
  group/flow, font, padding, flex, aspect, position, outer groups),
  not just text — the CSS reparse previously reused pre-CSS rows
  under identical text, silently discarding stylesheet layout.
- Fixtures: detail bits 52-56 (streaming prefix parse + discovery,
  word-boundary chunking, control height, box-hash geometry,
  example.com-shaped card h1+p+link). Detail 0x01ffffffffffffff.
- Qualification: UEFI build OK, smoke 512 + 256 PASS, network
  length PASS, network browse PASS. Screenshot gate
  after-stage4 (GOV.UK, Wikipedia, HN, example) vs after-stage3b:
  Wikipedia prose/control fixes visible, GOV.UK/HN unchanged apart
  from shorter controls, example unchanged (served variant has a
  single block; card fixture proves h1/link parse). Known next
  pixel targets: GOV.UK pale icon bars + clipped header logo,
  Wikipedia search width/account cluster, HN submit wrap.
  Not pushed.

## Stage 5 WebP + image pipeline, stage 6 @font-face, pixel burn-down (2026-12-29, local only)

- Stage 5 WebP decode: pinned libwebp 1.4.0 (release tarball sha256
  in scripts/prepare_image.py, same pattern as BearSSL/stb_image),
  decode subset only (src/dec + portable DSP/utils; no encoder, mux,
  demux, SIMD or threading; generated freestanding config.h). VP8
  lossy, VP8L lossless and alpha decode; animated WebP renders its
  first frame through the still path. Scaling to the 480x270 photo
  box (1024x1024 for Photos) happens inside libwebp's rescaler so a
  1920px hero never materialises a full RGBA frame; alpha composites
  over white like the stb_image path. Bounds: 4 MiB input, 4096px per
  side, 1920x1200 pixels, reset-per-decode 16 MiB arena (malloc/calloc/
  realloc/free + heapsort qsort shims in native/image/hi5_image.c).
  WEBP-LICENSE.txt ships in dist alongside STB-LICENSE.txt.
- Image pipeline: Accept now advertises image/webp (plus png/jpeg/
  gif/svg) on sequential and parallel subresource fetches; Bing
  iotdUrl .webp is kept instead of rewritten to .jpg (only .avif
  still rewrites); <picture> source selection picks the first source
  whose type decodes (webp/png/jpeg/gif/svg/bmp) and whose media
  matches, ahead of img srcset, which now wins over src per spec.
- Stage 6 @font-face (src/webfont.rs, bounded general): declarations
  extracted from external CSS and inline <style>, best supported
  source fetched before the CSS reparse (woff preferred over
  truetype/opentype; woff2-only faces skipped, never fetched and
  dropped), sfnt/WOFF1 table parse (head/maxp/hhea/hmtx/cmap
  format 4+12/loca/glyf), simple + composite TrueType outlines
  rasterised unhinted with nonzero-winding 4x4 supersampling, glyph
  mask cache (512). font-family resolves through the registry with
  weight-variant selection; measure/fit/draw use the webfont, atlas
  fallback otherwise. Bounds: 6 faces, 1 MiB/file, 8192 glyphs,
  2048 points/glyph, composite depth 4. Honest gaps: WOFF2 (needs
  Brotli), CFF-flavoured OpenType (needs CharString interpreter),
  hinting, kerning/ligatures/shaping, unicode-range subsetting,
  local() sources, variable-font axes. Serial:
  BROWSER_FONT_FACES_DECLARED/LOADED.
- Pixel: FLOW_CELLS 12->20 (HN nav is 14 inline blocks including
  separators; "submit" wrapped to a second orange row). SVG with
  width:100% rasterises at intrinsic viewBox size instead of
  viewport-wide, and its canvas takes the ancestor band colour
  (GOV.UK search-icon pale bars over the logo/hero). A grid/fr track
  containing only a button resolves to intrinsic width (Wikipedia
  search button stretched to half the search container).
- Fixtures: BROWSER_WEBP_OK (lossy/lossless/alpha/large-scaled
  decode + picture/srcset selection + garbage rejection),
  BROWSER_WEBFONT_OK (synthetic sfnt + WOFF parse/cmap/glyf raster/
  family resolution/source preference, no binary fixture),
  BROWSER_PIXEL_TARGETS_OK (HN nav row, GOV.UK icon size, Wikipedia
  search tracks). Detail bits 37-40; BBC detail bit 38 fixture now
  expects .webp kept. Not pushed.
- Qualification (final code): host 46/46, Hi5FS PASS, UEFI build
  exit 0 (BASE.EFI 21,893,632 bytes), smoke 512 + 256 PASS detail
  0x1ffffffffff, BBC detail 0x1ffffffffffffff, network length PASS,
  plain browse PASS, perturbed-latency (queued-image 0.35s->1.0s)
  browse PASS (network.py restored hash-identical). Screenshot gate
  after-stage56 (GOV.UK, Wikipedia, HN, Bing, example): GOV.UK pale
  icon bars gone, logo visible, hero wraps at word boundary in real
  GDS Transport (font faces declared 2 / loaded 2); Wikipedia search
  button intrinsic beside growing input; HN submit on the orange
  nav row; example unchanged. Bing capture was taken while JS was
  still preparing (fetch count 4, no photo/nav completion) - not a
  WebP decode failure (fixture + GOV.UK/HN images pass), but Bing
  needs a longer-wait recapture before claiming parity with cycle 4.
  Remaining honest gaps: GOV.UK header still blue not black, search
  input narrow with pale button, search icon overlaps crown;
  Wikipedia sidebar/account cluster; WOFF2/CFF fonts; AVIF.

## Stages 7-10 + pixel burn-down (2026-12-29, local only, not pushed)

CI baseline: #364 build-and-boot green, google/images gate only
https://github.com/dansut24/hi5os-kernel/actions/runs/52544589936

- Stage 7 Canvas2D (`src/web_bootstrap.js` op recording +
  `webpage::canvas_rasterize`): HTMLCanvasElement /
  CanvasRenderingContext2D / ImageData / Path2D; state, transforms,
  paths (arc/ellipse/quad/bezier flattened), fill even-odd, dashed
  stroke, linear gradients (radial/conic approximated as linear),
  shadow silhouette (no blur), fillText/strokeText via web_text
  glyph atlas, measureText approximate. Ops (max 2048) snapshot-sync
  into the block photo slot (480x270 cap) on every DOM sync, so rAF
  animation paints. Honest gaps: drawImage only from another canvas
  (no decoded-pixel readback for img/video), getImageData returns
  zeros, putImageData RLE-rect approximation capped 256x256,
  toDataURL/toBlob stubs, pattern = grey solid, no WebGL
  (getContext('webgl') returns null).
- Stage 8 Workers/WebSocket: Worker (blob/data/same-origin script,
  max 2, separate QuickJS session, JSON structured-clone approx,
  timers, literal importScripts preload of same-origin scripts,
  terminate), SharedWorker throws NotSupported. WebSocket client in
  net.rs: ws/wss (per-connection BearSSL), RFC 6455 handshake with
  accept verification, Origin + subprotocol validation, masked
  frames, fragmentation reassembly, ping/pong, close handshake,
  UTF-8 validation, 64 KiB messages, max 2 sockets, non-blocking
  poll from the API tick, closed on navigation/tab switch.
- Stage 9 media (`src/webmedia.rs`): MP4 demux (ftyp/moov/mdat,
  mvhd/tkhd/mdhd/hdlr, stsd avcC SPS dimensions, esds AAC,
  stts/stsz/stsc/stco/co64/stss sample table, faststart/fragmented
  detection), WebM/Matroska EBML metadata, WAV metadata, HLS
  master/media playlist metadata. HTMLMediaElement/Video/Audio JS
  API with honest canPlayType (avc/aac/vp9/opus = "" — no decoder
  and no audio output driver in-tree; MJPEG/PNG-sample MP4 =
  "probably"). Progressive playback only for decodable sample
  codecs (jpeg/mjpa/mjpb/png): frames decoded through the image
  pipeline, PTS advance, seek/loop/ended/timeupdate. MSE:
  MediaSource.isTypeSupported always false, addSourceBuffer throws
  NotSupported. H.264/AAC/VP9/Opus decode and audio output remain
  the honest stage-9 gap; metadata/demux is not playback.
- Stage 10 policy (`src/webpolicy.rs` + wiring): CSP header
  (captured in net.rs, per-tab restore) and meta policies, bounded
  parser, fallback chains, nonce/sha256-hash inline script/style,
  unsafe-inline/eval rules, strict-dynamic basic, scheme/host/
  wildcard/port/path sources; enforced for script (inline+external+
  prefetch), style (link/@import/inline/attr), img/srcset/picture,
  font (@font-face), media, connect (fetch/XHR/WebSocket), worker,
  form-action, base-uri. Mixed content: block-all /
  upgrade-insecure-requests / Chrome-style auto-upgrade for
  img/media, block active. SameSite: Strict/Lax(default)/None
  (+Secure required), header_ctx wired with top/initiator context
  in request core, parallel fetch and WebSocket; Lax-Allow-Unsafe
  2-minute POST window not implemented. CORS: cross-origin
  fetch/XHR with Origin, preflight for non-simple requests,
  ACAO/credentials validation, exposed-header filtering; credential
  modes omit/same-origin/include honoured. Public-suffix handling
  is a denylist + two-label approximation. No frame-ancestors
  (no frames), sandbox directive or trusted-types.
- Pixel burn-down: plain inline fragments no longer carry +8px
  phantom padding (Wikipedia "Wikipedia ," / "edit ." detached
  punctuation), punctuation/opening-bracket fragments hug the
  previous fragment in packing, and an undeclared-width search
  input beside a button absorbs leftover width in packed and flex
  rows (GOV.UK search input stayed 140px).
- hi5:engine local demo page: canvas painting, blob worker
  round-trip, MJPEG MP4 data-URL video, honest canPlayType text.
- Fixtures: BROWSER_POLICY_OK, BROWSER_MEDIA_OK (demux),
  BROWSER_SAMESITE_OK, BROWSER_CANVAS_OK, BROWSER_CSP_OK,
  BROWSER_WORKER_WS_OK, BROWSER_MEDIA_OK (element), 
  BROWSER_PIXEL_INLINE_OK; detail bits 41-45. Network browse
  fixture /stage710.html (canvas+worker+ws echo+MJPEG+CSP img
  block) and /csp.html (header script-src 'none').
- Qualification 2026-12-29 (local, not pushed): host 46/46,
  Hi5FS PASS, UEFI build exit 0, smoke 512+256 PASS
  (SELFTEST_DETAIL=0x00003fffffffffff bits 0-45,
  BBC_LAYOUT_DETAIL=0x01ffffffffffffff), network length PASS,
  browse plain PASS, browse perturbed (queued-image latency
  0.35s->1.0s) PASS, network.py restored hash-identical.
  Fixes found by qualification: parallel-fetch port allocator
  collision (queued-photo9), busy-span Ctrl+L/Ctrl+K replay +
  debounce, channel_busy narrowing, media autoplay/loop flags,
  img data: placeholder yielding to data-src, CSP img block
  counting, worker fixture channel-id capture.
- Screenshot gate: first stage710 captures invalid (shot-build
  TLS trust stale after sandbox CA rotation, TLS_ERROR=0x3e);
  prepare_tls.py rerun in shot-build only + relink fixed it.
  Valid 710c captures: GOV.UK search input now full width
  (grow works), button pale with magnifier outside, crown/search
  icon overlap, hero blue behind search row, content columns
  white on grey; example.com grey full area, no white card/h1/
  link visible, CJK/Arabic ???.
- Pixel regression found in 710c HN/Wikipedia: last glyph of
  every packed fragment dropped (draw inset padding+margin+3
  with intrinsic text+2; glyph advance must fit cell). Fix:
  draw inset is padding+margin only, line_end avail adjusted.
  Awaiting 710d recapture + requalification.
- 710d/710e captures (valid, TLS fixed): clipping fix verified
  HN/Wikipedia; inter-fragment spaces then lost
  ("freeencyclopedia") because leading text-node whitespace was
  dropped at parse. Fix: Block.space_before recorded in text(),
  packing adds one space-width gap (punctuation still hugs).
  710e Wikipedia spaces restored, punctuation hugs
  ("anyone can edit.", "the Holocaust."). Bing background photo
  paints with longer wait; nav dark box, logo black squares,
  search left-of-centre, blue square button, no footer remain.
  GOV.UK hero one line, search input full width; button pale,
  magnifier outside, crown/search overlap, hero blue behind
  search row, columns white-on-grey remain. example.com card/
  h1/link still missing, CJK/Arabic ???. hi5:engine typed URL
  does not submit via harness Enter (route trim added; demo
  still not visually verified, guest/network fixtures cover it).
- Requalification after inset/space_before fixes: host 46/46,
  Hi5FS PASS, smoke 512+256 PASS (detail 0x00003fffffffffff,
  BBC 0x01ffffffffffffff), network length PASS, browse plain
  PASS incl. stage710 canvas/worker/ws/MJPEG/CSP lines.
- Browse perturbed (0.35s->1.0s) PASS, network.py restored sha256 2603a228...698. Nothing pushed.

## Pixel4 containing-block burn-down (2026-12-29, local, not pushed)
- Containing-block geometry: every element carries cont_w (containing
  width), effective width in max_px, and off_x (absolute left offset).
  A centred container (margin:auto, or a declared-width child of
  <center>) offsets its subtree once; descendants inherit off_x
  instead of re-centring narrower boxes. Percentage widths/max-widths
  resolve against the containing block, not the viewport. Nested
  tables propagate the cap (HN inner width:100% table inside the 85%
  outer table). Ancestor/dark band floods cap to the coloured
  ancestor span and start at the first cell x.
- Grid: grid-template shorthand (rows/columns and areas-only),
  rem/em/min-content/max-content/fit-content/fractional-fr tracks,
  column-gap/row-gap; a lone long/media grid item spans the container
  instead of squeezing into the first fixed track (Wikipedia content
  when sidebar items are hidden; short lone links keep track width).
- Packing: cross-item nav gap 14px, right-aligned final packed cell
  takes leftover (HN login), right-aligned fragment ends a packed
  row across table-cell boundaries, band-nav packing for short links
  in sibling cells of one coloured band.
- length() cap raised 10->24 chars: GOV.UK width:66.6666666667% was
  rejected, leaving width:100% in force (search full container).
  Nested @media fixture covers the homepage search column.
- Tofu glyphs: unmapped scripts render .notdef boxes (wide CJK,
  narrow Arabic/Hebrew/etc.) instead of ???; combining marks/joiners
  collapse to space. No real Arabic/CJK shaping or glyph coverage.
- Fixture BROWSER_PIXEL4 (detail bit 47): HN nested 85% table card +
  story-row offset + mobile media query not applying at 1219px,
  GOV.UK flex logo-left/menu-right + nested-media 66% search column,
  Wikipedia grid-template header/page, Bing centred 596px search,
  Arabic/CJK tofu. Older pixel fixture updated to tofu sentinels;
  mixed-grid lone short link keeps 120px track.
- Qualification: UEFI build exit 0, BASE.EFI 22329344 bytes,
  smoke 512 PASS and smoke 256 PASS, BROWSER_PIXEL4_OK,
  BROWSER_PIXEL3_OK, BBC_LAYOUT_OK detail 0x01ffffffffffffff,
  SELFTEST_DETAIL 0x0000ffffffffffff (all 48 bits), no FAIL.
  Host/network browse suites not rerun this cycle.
- Screenshot gate (shot-build only; sandbox CA rotated at the 21:00
  environment restart, prepare_tls.py rerun in shot-build + relink):
  pixel4 captures HN/GOV.UK/Wikipedia/Bing/example, pixel4b HN/GOV.UK
  after <center>/length fixes. GOV.UK logo left, Menu right, search
  now in the 66% column. Wikipedia header logo/search/account spread,
  content full width, Welcome box fragment remains. Bing photo +
  search still left-of-centre/too wide, nav jammed in dark box, blue
  square button, no footer. example.com centred paragraph with tofu
  boxes, other language paragraphs/link missing. HN real page still
  paints near full width (diag: cont_w 1215, anc_w 0, off_x ~2, as
  if the max-width:750px mobile width:100% rule applied) although
  the fixture with the same media query at 1219px passes; cause not
  yet isolated. Nothing pushed.

## Pixel5 real-page isolation (2026-12-29, local, not pushed)
- HN 85% cap root cause (not the mobile media query): news.css
  `#hnmain{min-width:796px}` in a separate rule erased width=85%
  because min-width reused the WIDTH declared bit and merge_style
  copied zero width_px/width_pct from the min-width-only block.
  min-width now has its own declared bit (reused unused FONT bit);
  max-height no longer zeroes a height from another rule.
  Screenshot: beige/orange bands centred at 85%, login inside the
  band, ranks offset, stray orange square gone. Remaining: "Hacker
  Newsnew" jammed (hnname margin), vote arrows missing, subtext
  not indented under titles, Y logo tiny.
- GOV.UK hero notch: anc_w was bounded by any coloured ancestor's
  declared width, including the 66% search column that merely
  inherits masthead blue. Only an element declaring the background
  itself bounds the band now (bgcolor sets BG declared).
  Screenshot: blue full-bleed around Search/input row, magnifier
  visible. Remaining: submit not solid 50x50 attached button,
  label/input gap, tiny header search icon.
- Ancestor gradient: band colour uses the lighter stop when it is
  >24 luminance lighter; fading to white keeps prior anc instead
  of flooding dark grey (Wikipedia/Bing nav).
- Static state pseudo-classes :checked/:disabled/:enabled/
  :required/:optional/:read-only/:read-write/:placeholder-shown
  match from attributes. Wikipedia screenshot: logo/search/tabs
  present, gradient flood reduced; sidebar still absent on the
  real page and Welcome box still fragmented (fixture passes).
- Bing: packed control rows break when containing widths differ
  >64px (stray "+" tile no longer inflates the 596px search row);
  cross-item link packing and short-link flex rows (unset gap)
  get nav gaps; icon-only indent-hidden submit draws a magnifier
  fallback. Screenshot: search centred ~596px, photo present.
  Remaining: scopes still tight on real page, dark nav band,
  blue square button without visible icon, no right nav/sign-in,
  no footer/image credit in scroll captures.
- example.com JS: insertAdjacentHTML with block-level fragments
  creates separate added nodes (tag/position synced; headings get
  heading kind/size; pre fragments insert at front; inline-only
  fragments still merge into target text). Screenshot: English
  paragraph intact, French/Russian/Spanish separate, Learn more
  visible. Remaining: H1 still missing on real page, fragment
  paragraphs full-width, Arabic tofu, Learn more not a live link.
- Dark-band flood threshold raised 40%->55% of row width: two
  equal grid cards (network browse layout.html) flooded the row
  with one card colour.
- Fixture BROWSER_PIXEL5 (detail bit 48): HN min-width/85%,
  GOV.UK anc band, Wikipedia checked sidebar + gradient, Bing
  scope gap/search/footer, example fragment paragraphs + H1.
- Qualification: host 46/46, Hi5FS PASS, UEFI build exit 0
  BASE.EFI 22355456, smoke 512+256 PASS, BROWSER_PIXEL5_OK,
  BROWSER_PIXEL4_OK, BBC_LAYOUT_OK 0x01ffffffffffffff,
  SELFTEST_DETAIL 0x0001ffffffffffff (49 bits), network length
  PASS, network browse PASS (12 PASS lines, incl. layout grid
  cards after flood fix). Screenshot gate prefix
  2026-12-29-after-pixel5 (HN/Bing/Wikipedia/GOV.UK/example,
  shot-build only; sandbox CA rotated at restart, prepare_tls.py
  rerun in shot-build + relink; local QEMU romfile wrapper).
  Nothing pushed, no CI run.

## Pixel6 geometry instrumentation (2026-12-30)
- Geometry dump: Page::geometry_dump emits bounded GEOM_CELL/GEOM_HASH/
  GEOM_ROWS serial markers (row/kind/x/y/w/h + text hash) when browser
  diagnostics enabled, for reference-geometry diffing (100% step 2).
- Packed-row nav gap no longer detaches form controls (input/button
  stay attached, GOV.UK search submit).
- Inline ancestor margin propagates to inline children (HN .hnname
  margin-right reaches the link block).
- Fixture BROWSER_PIXEL6 (detail bit 49). Screenshot gate attempted:
  sandbox egress CA rotated at restart and guest TLS verification
  fails (TLS_ERROR 62) even after prepare_tls rerun in shot-build, so
  pixel6 corpus captures are TLS error pages, not rendering evidence;
  pixel5 set remains latest valid corpus. BBC via Daniel UTM.

## BBC Build369 retest fixes (2026-12-30)
Daniel UTM screenshots: (1) first paint "No visible content...
Scripts are disabled", (2) nav row + small icons + Search BBC
render, logo partially overlapped by hero images, headlines/images
render, JS slice banner, overlap/truncation, (3) /news TLS
response incomplete/invalid -> workspace fallback.
- Streaming first paint: empty-document notice only for a completed
  document (</body>/</html> present); a head-only streaming prefix
  paints nothing instead of the misleading scripts-disabled notice.
  Wording no longer claims scripts are disabled.
- Overlap/z-order: position:absolute blocks stay in flow (approx
  containing block) and no longer also paint in the viewport-top
  overlay (duplicate hero images over the logo/nav). Only
  position:fixed paints in the overlay (new fixed_pos flag).
- TLS: a read error after a complete framed body is salvaged as
  FIN; an idempotent document GET failing TLS-incomplete retries
  once on a fresh connection (pool dropped).
- Fixtures detail bits 57-58 (streaming empty, fixed vs absolute).

## CI #372 browse-harness fix (2026-12-30)
Run #372 (ae31650, BBC371 early image batch of 12) failed
build-and-boot in the browse harness at the queued.html image
queue scroll stage: the fixture had only 10 images, so all of
them loaded in the early batch, no cooperative queue formed,
and BROWSER_IMAGE_QUEUE_PENDING=7 was never emitted. The
fixture now serves 19 queued images (12 early + 7 queued),
preserving the scroll-during-queue check and the pending=7
assertion; the loaded-images expectation is 19 (0x13). Guest
code unchanged. Local qualification: host tests 46/46,
smoke 512 PASS, network browse PASS (12 checks incl. queued
scroll).

## BBC Build373 retest fixes (2026-12-30)
Daniel UTM: images load (hero), nav row + logo render, but single
column, headline above image, tiny type, slice banner, no sign-in.
- Grid/flex card row height cap 200 -> 720: tall image cards were
  rejected by the row former and collapsed to one column.
- CSS order/grid-row/grid-area parsed into inherited ord; blocks
  stable-sorted within each grid/flex item (card DOM is
  headline-first, media leads visually). Fallback card pattern:
  grid item with one image after a heading moves media first.
- merge_style now copies colspan/ord (span was lost in cascade);
  grid placement is span-aware across tracks.
- Heading font floor 20px when declared size resolves tiny
  (rem/root mismatch); slice banner demoted to JavaScript partial.
- Fixture BROWSER_PIXEL8: 12-col grid, span hero + cards,
  headline-first DOM, media first, one row at 1024.
- Sign-in still open (no BBC DOM access in sandbox; Daniel UTM).

## CI #374 PIXEL8 fix (2026-12-30)
Run #374 (4d31198) failed Qualify 512 MiB VM in 10s:
BROWSER_PIXEL8_FAILED detail 0x000402000001000a (count 10,
rows 1, first block kind 0). The `<li>` "- " marker block
(ord 0) sorted ahead of the ordered card media (order:1).
Grid/flex items are blockified in CSS, so no list marker is
emitted for them now (next.item!=0). Reproduced locally
before the fix; re-qualified after (see GOAL.md).

## BBC Build375 retest: fixture passed, real BBC didn't (2026-12-30)
Daniel UTM still single column, headline above image, tiny type,
no sign-in. CI #375 bbc diagnostics: viewport 1219, 345 blocks,
306 rows, 951 CSS rules, 138 at-rules dropped — grid never formed
on real markup. Owning it: PIXEL8 was a single-level grid fixture
and did not mirror real nesting/rule splitting.
- Real-markup mirror fixture BROWSER_PIXEL9: page wrapper grid
  (1fr), hashed classes, display/template/order/span in separate
  Emotion-style rules, @media rem breakpoints, card link
  flex-column with media order before text, clamp() heading.
  Reproduced: 8 blocks, 8 rows.
- Root causes (general): (1) row former started at the outermost
  group; a 1-column page wrapper blocked descent to the inner
  card grid — now descends when outer cols<2 and inner is a
  2..4-col grid (flex nav packing unchanged, b3_nav). (2)
  merge_style GRID bit: an order/span-only rule merged
  columns=0/tracks=[0;4], wiping grid-template-columns from an
  earlier rule — now only copies when columns>0. (3) font-size
  clamp() unparsed, headings fell back tiny — now takes the max
  length bound.
- Sign-in still open; no real-BBC claim until Daniel retest.

## BBC/Al Jazeera/CBC rule-cap + skip-link + grid (2026-12-30)
Al Jazeera and CBC News added to the corpus as locally testable
BBC-equivalent news homepages (BBC/Guardian/Sky egress-blocked in
the sandbox; BBC remains Daniel's UTM gate). Before captures:
Al Jazeera 5,148 CSS rules accepted, CBC 4,570, rule-cap dropped 0
(heap-scaled cap), but skip links painted and cards single-column.
- CSS rule cap: heap-scaled (8,192 @128MiB, 16,384 @512MiB,
  32,768 @768MiB+; 3,072 static floor for small heaps). When the
  cap is full, a layout-bearing rule (display/grid/position/clip/
  visibility/width/offset/direction) evicts the earliest
  cosmetic-only rule instead of being truncated away.
- Skip links: clip:rect(1px,1px,1px,1px) is visually-hidden
  (Al Jazeera bypass-block links; only rect(0...) was recognised).
  merge_style OFFSET is per-axis: CBC's separate top:45px rule no
  longer wipes left:-10000px/neg_offset (same class as the GRID
  merge bug). Within a rule, top no longer clears a negative left.
- Grid container: row former descends through stacked 1-column
  wrappers (inner cols<=4) to the card grid, not just one wrapper.
- Fixture BROWSER_PIXEL10 mirrors all three patterns plus cap
  prioritisation. Corpus: aljazeera + cbc in public_corpus.py.
- CI #377 (f98c340) failed at Build UEFI image (exit 101): the
  PIXEL10 push omitted the new web_components module it calls
  (src/main.rs mod line, src/web_components.rs, Cargo.toml/lock
  taffy dependency, licence notices). Local tree compiled because
  the files existed locally. Fix push adds exactly that omitted
  set; no rendering code change. Qualified locally: cargo UEFI
  build, smoke 512 + 256 PASS (WEB_COMPONENTS_OK, PIXEL10_OK,
  BBC_LAYOUT_DETAIL 0x07ffffffffffffff); Al Jazeera/CBC/GOV.UK
  after-pixel10 captures already cover this rendering code.

## Stage B cssparser (2026-12-30)
Vendored cssparser 0.38.0 (MPL-2.0, vendor/cssparser, no_std+alloc
fork, MODIFICATIONS.md) parses declaration lists for webpage::style
via web_components::css_declarations (bounded 512/128/8192, legacy
splitter only for non-UTF-8). Strings, url(data:...) semicolons,
nested repeat()/calc(), !important and spec error recovery now
tokenise correctly. Qualified: host 46/46, cargo UEFI build,
smoke 512+256 PASS (WEB_COMPONENTS_OK, PIXEL10_OK,
BBC_LAYOUT_DETAIL 0x07ffffffffffffff), Al Jazeera/CBC/GOV.UK
after-stageb screenshots (no regression; card grid defects remain).

## PIXEL11 card formation (2026-12-30)
Real-markup diagnosis from Al Jazeera/CBC HTML+CSS (BBC proxies):
CBC cards are flex-wrap (flex:270px / flex:25%), not grid — the flex
shorthand misparsed a lone length as flex-grow and basis/max-width
were lost, so cards stacked. Al Jazeera hero/rail use grid-column
line ranges (1/7, 7/span 3) the parser ignored, and grid-row was
wrongly treated as order. Dropdown submenu hides via
transform:scaleY(0) (unparsed). Nav labels clipped because
horizontal padding was used as the vertical text offset. CBC
all-italic was webfont face selection preferring an italic face.
Pending-image grey placeholders flooded full cell width.
Fixes (general engine): flex/flex-basis/flex-wrap parsing with
basis carried per container (basis_group), Taffy flexbox wrap forms
flex-basis card rows (web_components::flex_first_row), grid-column
line ranges map onto the bounded 4-column model, order only from
the order property, calc() widths approximate to the % term,
scaleY(0)/scaleX(0) hides, vertical text offset from pad_v/mar_v,
webfont upright-face preference, placeholder width capped at
declared width or 480px. Fixture BROWSER_PIXEL11 mirrors CBC
flex-wrap cards, AJ line-range grid and the scaleY dropdown.
Selectors Stage C assessed GO conditional (see
HI5BROWSER-COMPONENTS.md): future-gate :last-child/:has against the
partial DOM, parsed-selector side table, shadow mode before flip.

## PIXEL12 card formation / group depth (2026-12-30)
Real AJ/CBC cards still stacked after PIXEL11. Root causes:
(1) duplicate outer-group pushes wasted GROUP_DEPTH (raised to 5,
dedupe by id+item, evict outermost 1-column wrapper when full);
(2) row-former descent into an inner container was gated
cols<=4, but flex groups carry cols=FLOW_CELLS(20), so a flex
card container nested in a 1-column wrapper never formed (AJ
topic bar is the visible case: flex>flex>flex>ul flex-nowrap;
the real News dropdown was already correctly hidden);
(3) flex-direction:column groups recorded as horizontal;
(4) height:100% read as 100px; (5) AJ hero grey flood:
.responsive-image #e0e0e0 anc_bg painted full row (now only the
coloured span unless it dominates) and abs-positioned width:100%
hero images pinned to intrinsic srcset size (icon cap now only
<=96px). Centred flex nav (align center) keeps centring.
Fixture BROWSER_PIXEL12 mirrors deep nesting page flex > section
grid(1fr) > div flex > ul flex-wrap cards > li > a flex-column.
CI #381 bbc-2048 failure triaged: diagnostic passed, evidence
upload ECONNRESET (actions/upload-artifact finalize), no code
fix; overall red is known google/images gate + that flake.
Selectors vendoring stage 1: selectors 0.44 + servo_arc 0.7 +
precomputed-hash 0.1.1 vendored MPL/MIT no_std forks in vendor/
(292 changed lines, hashbrown/derive_more need no forks), anchor
self-test in web_components, unwired pending DOM glue/shadow mode.

## PIXEL13 media/basis/tall-grid (2026-12-31, local only, not pushed)
AJ/CBC cards still stacked after PIXEL12; diagnosed on real markup
(AJ/CBC are BBC proxies, BBC sandbox-blocked). Root causes, all
general engine:
(1) Unknown/vendor media features were ignored when a width
feature decided, so AJ's IE fallback
`@media (-ms-high-contrast:none) and (min-width:992px)
{.container--grid .container__inner{display:block}}` applied on
desktop and collapsed the card grid. Unknown features now fail
the clause (spec "not all"); known features (hover, pointer,
prefers-*, orientation, height, resolution, color) evaluate for
the desktop viewport. The b2 self-test expectation that encoded
ignore-unknown for prefers-reduced-motion:reduce was corrected.
(2) flex-basis/flex-grow/grid-column were read from whichever
descendant block came first; real CBC cards are flex themselves
with nested flex wrappers, so the headline's basis_group pointed
at an inner container and flex:270px never reached the row
former. LayoutGroup now carries per-level item basis/grow/
colspan; a new layout item resets them (not inherited
properties), outer levels retain theirs.
(3) flex-flow only parsed row/column: wrap-only (CBC
.contentListCards{flex-flow:wrap}) and row-reverse wrap were
dropped. flex-direction/flex-wrap and flex-grow/flex-basis
split across separate rules overwrote each other in merge;
tri-state declared flags fix both.
(4) New DIAG markers (BASIS/SPAN/MULTI/MAX_CELLS/TALL_REJECTS)
proved the 720px card-height cap was the AJ grid blocker
(130 tall rejections, 2 multi-cell rows in 156). Grid rows cap
at 1600 now (flex card rows keep 720); scroll is row-index
based, so a >viewport row's middle is skipped — pixel
scrolling remains stage-1 work.
(5) Image-cell anc_bg (AJ #e0e0e0 placeholder, CBC video black)
painted the full cell/row width; it now paints only the drawn
image span.
Fixture BROWSER_PIXEL13 mirrors CBC nested-flex cards in a
flex-flow:wrap list and the AJ IE media fallback over a 12-col
grid. Local qualification and AJ/CBC/GOV.UK captures:
2026-12-31-after-pixel13-*.png. Not CI-qualified; BBC retest on
Build 382 still outstanding, push decision pending.

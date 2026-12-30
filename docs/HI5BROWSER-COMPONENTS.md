# Hi5Browser third-party component adoption

Decision (Daniel, 2026-12-30): reusing components is OK provided the
licence is referenced. This supersedes the same-day "every line
original, oracles only" position. Servo/Ladybird/Chromium as whole
engines remain reference oracles only; adoption is component-level,
staged, each stage behind local qualification + corpus screenshots +
CI. Licence notices: THIRD_PARTY_NOTICES.md (repo root).

## Stage A — landed in this change

- **Taffy 0.17.0** (MIT, no_std + alloc; features alloc, taffy_tree,
  flexbox, grid, block_layout, calc, content_size). Verified building
  for x86_64-unknown-uefi under Rust 1.85.1 before integration.
  Real path: `webpage::track_widths` delegates grid track sizing to
  `web_components::grid_track_widths` (same semantics: fixed px, fr
  weights, auto = 1fr, <24px or fixed-overflow rejects).
- Self-test: `web_components::self_test` runs first in
  `webpage::self_test`, emits `H5K: WEB_COMPONENTS_OK/FAILED`
  (BBC-like 4-track grid, mixed fixed/fr, overflow/narrow rejection,
  Taffy flex-row fit for nav packing).
- Transitive deps: smallvec, slotmap, rustc-hash. All pinned in
  Cargo.lock.

## Alloc/std audit result (2026-12-30, Rust 1.85.1, x86_64-unknown-uefi)

- **Taffy 0.17**: no_std + alloc, links into the kernel. Adopted.
- **cssparser 0.38** (MPL-2.0): compiles for the UEFI target (which
  ships std) but is std-only upstream (no no_std cfg); linking into
  the #![no_std] kernel fails with duplicate `panic_impl` lang item
  from std. NOT adopted as a crates.io dependency. Options: vendor a
  modified MPL-2.0 copy in-repo with #![no_std]/alloc port (std usage
  is small: fmt/ops/borrow/rc/error paths, ~6.5k lines) with source
  published in this repo, or wait for upstream no_std support.
  Vendoring is the recommended Stage B route, Daniel to confirm
  carrying vendored MPL source in-tree.
- **selectors 0.44** (MPL-2.0): std gate plus 6 let-chain sites, so
  it does not compile on Rust 1.85.1 at all. Fork probe (selectors +
  servo_arc + precomputed-hash, ~310 diff lines) links at +51 KiB
  anchor; real cost is SelectorImpl/Element DOM glue (32 methods).
- **html5ever 0.40.1 / markup5ever 0.40.0** (MIT OR Apache-2.0,
  elect MIT): std gate; fork stack (5 crates, ~720 diff lines)
  compiles no_std but final-crate UEFI codegen SIGILLs in the local
  sandbox (also unmodified std build) — must be reproduced/explained
  in CI before adoption. Host delta ~+795 KiB; TreeSink DOM glue and
  string_cache global locking need kernel-grade review. Adopt last.
- Fork probes prove all three are mechanically portable; diffs are
  mostly std::->core::/alloc::. MPL source duty is satisfied by
  vendoring in this public repo with notices kept.

## Stage B — cssparser landed; selectors next, gated on audit

- **cssparser 0.38.0** (MPL-2.0): Daniel approved vendoring
  2026-12-30. Vendored in `vendor/cssparser/` as a no_std + alloc
  fork (std paths -> core/alloc, optional features dropped, float
  helpers for round/fract/pow10; see
  `vendor/cssparser/MODIFICATIONS.md`, licence in
  `vendor/cssparser/LICENSE`). Real path:
  `web_components::css_declarations` (RuleBodyParser, bounded
  512 declarations / 128-byte names / 8192-byte values) feeds
  `webpage::style`; legacy splitter retained only for non-UTF-8
  bodies. Self-test covers strings, url(data:...) semicolons,
  repeat(), !important and error recovery.
- **selectors 0.44** (MPL-2.0): selector parsing/matching to replace
  hand-rolled matching. Gate: alloc/std audit for the no_std kernel
  (deps include hashbrown, servo_arc, derive_more) and a DOM-trait
  adapter design that does not disturb the bounded block model.
- **html5ever 0.40** (MIT OR Apache-2.0): spec HTML parsing into the
  existing DOM. Gate: same audit (markup5ever, memchr, typed-arena)
  plus tree-sink mapping and caps parity (block/node limits must be
  enforced in the sink, not after).

## Stage C — layout depth (in progress, PIXEL11)

- Taffy flexbox wrap now forms flex-basis card rows
  (`web_components::flex_first_row`): CBC contentListCards
  (flex:270px / flex:25% cards) and similar lists. flex shorthand
  and flex-basis parse properly (a lone length is the basis, not
  flex-grow), calc() widths approximate to their % term, grid-column
  line ranges (1/7, 7/span 3, 1/-1) map onto the bounded 4-column
  model for Al Jazeera/BBC grids, transform:scaleY(0) hides
  dropdown submenus. Corpus-gated (Al Jazeera/CBC proxies locally,
  BBC via Daniel's UTM retest).

## Selectors assessment (2026-12-30, GO conditional)

- Mechanical port probe-proven (~310 diff lines across selectors +
  servo_arc + precomputed-hash, +51 KiB anchor floor, budget
  <= +200 KiB UTM). Fork must depend on vendored cssparser by path
  (crates.io cssparser would clash panic_impl and type identity).
- Hazard: matching runs during the single HTML parse pass against a
  partial DOM, so :last-child/:only-child/:nth-last-*/:has must be
  future-gated at selector-store parse time (never match, rule
  survives) until two-pass style resolution; :empty stubbed false.
- Integration: parsed-selector side table (Rule stays Copy, gains
  sel index, spec u16 -> u32 correct 10-bit packing), per-part
  parsing preserved (one invalid selector must not kill the list),
  cap eviction replaces store slots in place, SVG fill extraction
  via rightmost-class store API.
- Staged: vendor+anchor self-test, glue+table tests unwired, one
  shadow-mode CI cycle comparing dropped/match disagreements, then
  flip and delete the legacy matcher. No-go: semantic patches in
  selectors, hashbrown/derive_more needing forks, alloc unbounded,
  or shadow mode showing gated rules load-bearing (then two-pass
  styling moves ahead of the flip).

## Rules

- Pin exact versions; upgrade deliberately with re-qualification.
- Keep licence notices current in THIRD_PARTY_NOTICES.md; MPL
  modifications are published in-tree under MPL-2.0 with a
  MODIFICATIONS.md in the vendored directory.
- No whole-engine embedding (Servo/Ladybird/Chromium) without a new
  decision; they remain geometry/reference oracles.
- Size budget: watch UTM artifact growth and 256 MiB qualification
  at each stage.

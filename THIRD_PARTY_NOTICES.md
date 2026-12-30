# Third-party notices

Hi5OS/Hi5Browser includes the following third-party components, adopted
with licence attribution (see docs/HI5BROWSER-COMPONENTS.md). Each
component remains under its own licence; Hi5OS code outside those
components is not relicensed by their inclusion.

## Taffy 0.17.0 — MIT

Flexbox/grid/block layout library (https://github.com/DioxusLabs/taffy),
used via `src/web_components.rs` for CSS grid track sizing.
Declared licence in its Cargo.toml: MIT. (The published crate archive
does not bundle a licence file; the MIT terms below apply.)

MIT License. Copyright (c) 2018 Visly Inc. / Copyright (c) 2026
Taffy Authors (upstream LICENSE; fetch byte-for-byte at v0.17.0
when vendoring).
Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files, to deal in
the Software without restriction, including without limitation the
rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies, subject to including this copyright notice and
permission notice in all copies or substantial portions. THE SOFTWARE
IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND.

Transitive dependencies: smallvec (MIT OR Apache-2.0), slotmap
(Zlib), rustc-hash (MIT OR Apache-2.0).

## cssparser 0.38.0 — MPL-2.0 (vendored fork)

CSS Syntax Level 3 parser (https://github.com/servo/rust-cssparser),
vendored in `vendor/cssparser/` with a no_std + alloc port; see
`vendor/cssparser/LICENSE` (full MPL-2.0 text) and
`vendor/cssparser/MODIFICATIONS.md` for the exact changes. The
modified source is published in this repository, satisfying the
MPL-2.0 source-availability duty; each vendored file retains its
upstream MPL notice. Used via `src/web_components.rs`
(`css_declarations`) for declaration-list parsing in
`webpage::style`. Transitive dependencies: dtoa-short (MIT OR
Apache-2.0), dtoa (MIT OR Apache-2.0), itoa (MIT OR Apache-2.0),
smallvec (MIT OR Apache-2.0, already present via Taffy).

## selectors 0.44.0 + servo_arc 0.7.0 + precomputed-hash 0.1.1 — vendored forks

Selector parsing/matching (https://github.com/servo/servo,
components/selectors), vendored in `vendor/selectors/` with a
no_std + alloc port (292 changed lines incl. Cargo.toml; see
`vendor/selectors/LICENSE` MPL-2.0 text and
`vendor/selectors/MODIFICATIONS.md`). Dependencies vendored
likewise: `vendor/servo_arc/` (MIT OR Apache-2.0, licences in
directory) and `vendor/precomputed-hash/` (MPL-2.0, licence in
directory), each with MODIFICATIONS.md. Modified source is
published in this repository. Stage 1 anchor only
(`web_components::selectors_anchor` self-test, unwired); real DOM
glue is a later stage. Transitive: bitflags, derive_more,
hashbrown, log, new_debug_unreachable, rustc-hash, smallvec,
stable_deref_trait (MIT OR Apache-2.0 family).

## Not yet adopted

html5ever (MIT OR Apache-2.0) is not yet adopted: std-only
upstream, gated on the alloc/std audit; see
docs/HI5BROWSER-COMPONENTS.md. Servo, Ladybird and Chromium remain
reference oracles only.

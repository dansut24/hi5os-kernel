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

## Not yet adopted

cssparser (MPL-2.0), selectors (MPL-2.0) and html5ever
(MIT OR Apache-2.0) are not yet adopted: std-only upstream, gated on
the alloc/std audit and a possible vendored MPL-2.0 copy; see
docs/HI5BROWSER-COMPONENTS.md. Servo, Ladybird and Chromium remain
reference oracles only.

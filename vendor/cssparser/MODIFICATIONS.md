# Vendored cssparser — modifications

This directory is a vendored copy of **cssparser 0.38.0**
(https://github.com/servo/rust-cssparser, crates.io cssparser 0.38.0),
licensed under the Mozilla Public License 2.0 — see `LICENSE` in this
directory. The MPL-2.0 source-availability duty is satisfied by
publishing this modified source in this public repository; each file
retains its upstream MPL notice.

Modifications by Hi5OS (2026-12-30, Daniel approved component reuse
with licence referenced):

1. `no_std + alloc` port: `#![no_std]` + `extern crate alloc`;
   `std::` paths rewritten to `core::`/`alloc::`
   (fmt/ops/char/mem/str/ascii/convert/marker/error → core;
   borrow/rc → alloc). No parsing behaviour changed.
2. Optional upstream features removed (fast_match_byte/phf colour map,
   serde, malloc_size_of, bench); the non-phf
   `ascii_case_insensitive_map!` fallback and plain `match_byte!`
   macro are used instead. Dependencies reduced to dtoa-short, itoa
   (no_std) and smallvec (no_std).
3. Upstream test modules (`src/tests.rs`, `src/size_of_tests.rs`) and
   the macros/color workspace members are not vendored; integration
   is qualified by the Hi5Browser self-tests and corpus instead.
4. Cargo.toml rewritten for the vendored path dependency
   (edition 2021, publish = false); version kept at 0.38.0 to match
   the upstream source this fork derives from.

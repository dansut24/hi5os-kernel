# Vendored selectors — modifications

This directory is a vendored copy of **selectors 0.44.0**
(https://github.com/servo/stylo, crates.io selectors 0.44.0),
licensed under the Mozilla Public License 2.0 — see `LICENSE` in this
directory (the upstream crate ships no LICENSE file; each source file
retains its upstream MPL notice). The MPL-2.0 source-availability duty
is satisfied by publishing this modified source in this public
repository.

Modifications by Hi5OS (2026-12-30, Daniel approved component reuse
with licence referenced):

1. `no_std + alloc` port: `#![no_std]` + `extern crate alloc`
   (`#[cfg(test)] extern crate std` so upstream tests still run on the
   host); `std::` paths rewritten to `core::`/`alloc::`
   (fmt/cmp/slice/iter/mem/hash/ptr/marker/ops/borrow → core;
   borrow::Cow/ToOwned, boxed::Box, string::String, vec::Vec → alloc).
   No parsing or matching behaviour changed.
2. Five let-chains (stable only from Rust 1.88) rewritten for the
   pinned Rust 1.85.1: four as nested `if let` in `matching.rs`, one
   as `empty.then(|| parser.default_namespace()).flatten()` in
   `parser.rs` (default namespace still only queried when `empty`).
   Edition stays 2024, which 1.85.1 supports.
3. Dependencies pinned to no_std feature sets, none needing a fork:
   bitflags/derive_more (add, add_assign)/hashbrown (alloc only, no
   default hasher)/log/rustc-hash/smallvec with
   `default-features = false`; cssparser, servo_arc and
   precomputed-hash are the vendored forks in sibling directories,
   depended on by path (crates.io cssparser would clash on
   `panic_impl` and type identity).
4. Optional upstream features removed (to_shmem/to_shmem_derive,
   bench): the feature names are retained as empty stubs so the
   `cfg` gates in the source stay untouched, but enabling them is
   unsupported. Upstream `Cargo.lock`, `CHANGES.md` and
   `.cargo_vcs_info.json` are not vendored; upstream unit tests are
   retained and pass on the host.
5. Cargo.toml rewritten for the vendored path dependency
   (publish = false); version kept at 0.44.0 to match the upstream
   source this fork derives from.

Integration note (not a change to this crate): matching runs during
the single HTML parse pass against a partial DOM, so
`:last-child`/`:only-child`/`:nth-last-*`/`:has` must be future-gated
in Hi5Browser glue at selector-store parse time (never match, rule
survives) until two-pass style resolution. This crate parses and
matches them normally; the gate belongs in the glue, not here.

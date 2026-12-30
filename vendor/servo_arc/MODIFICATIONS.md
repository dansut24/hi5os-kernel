# Vendored servo_arc — modifications

This directory is a vendored copy of **servo_arc 0.7.0**
(https://github.com/servo/stylo, crates.io servo_arc 0.7.0),
licensed under MIT OR Apache-2.0 — see `LICENSE-MIT` and
`LICENSE-APACHE` in this directory.

Modifications by Hi5OS (2026-12-30, Daniel approved component reuse
with licence referenced):

1. `no_std + alloc` port: `#![no_std]` + `extern crate alloc`
   (`#[cfg(test)] extern crate std` so upstream tests still run on
   the host); `std::` paths rewritten to `core::`/`alloc::`
   (cmp/ffi/fmt/hash/marker/mem/ops/ptr/slice/sync::atomic → core;
   alloc::Layout, borrow, and the allocator functions
   `alloc::alloc::{alloc,dealloc,handle_alloc_error}` → alloc).
   `alloc::alloc::{self, Layout}` could not be kept because the
   imported name `alloc` clashes with `extern crate alloc`, so the
   seven allocator call sites are fully qualified instead.
2. `std::process::abort()` on refcount overflow replaced with
   `panic!("servo_arc refcount overflow")`: core has no abort, and
   the kernel profile is `panic = "abort"`, so behaviour is
   preserved. This is the only behavioural-adjacent change.
3. Optional upstream features removed (servo/serde,
   gecko_refcount_logging): the feature names are retained as empty
   stubs so the `cfg` gates in the source stay untouched, but
   enabling them is unsupported (gecko logging would also fail to
   link). `track_alloc_size` stays on: HeaderSlice/ThinArc
   deallocation needs the tracked layout size. The only dependency,
   stable_deref_trait, is used with `default-features = false` and
   needs no fork.
4. Cargo.toml rewritten for the vendored path dependency
   (publish = false); version kept at 0.7.0 to match the upstream
   source this fork derives from. Upstream `Cargo.lock` and
   `.cargo_vcs_info.json` are not vendored; upstream unit tests are
   retained and pass on the host.

# Vendored precomputed-hash — modifications

This directory is a vendored copy of **precomputed-hash 0.1.1**
(https://github.com/emilio/precomputed-hash, crates.io
precomputed-hash 0.1.1), licensed under MIT — see `LICENSE` in this
directory.

Modifications by Hi5OS (2026-12-30, Daniel approved component reuse
with licence referenced):

1. `#![no_std]` added (the crate was already core-only; no `alloc`
   needed). No other source change.
2. Cargo.toml rewritten for the vendored path dependency
   (edition 2021, publish = false); version kept at 0.1.1 to match
   the upstream source this fork derives from. Upstream `.gitignore`
   is not vendored.

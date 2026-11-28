# Build 116 — correct Clang ELF layout and expand native memory

Build 115 compiled but failed the 256 MiB boot. The retained BASE.EFI contains the actual fixture ELF: a single RX PT_LOAD with 4104 bytes because Clang -mcmodel=large generated orphan .ldata. Loader correctly rejected it. Fix explicit .ldata/.lbss/.lrodata/.ltext placement and validate actual linked executable before kernel compilation; do not relax W^X.

New ABI 2 native fixture: up to 64 KiB RX and 64 KiB RW/NX static image segments, 64 KiB guarded stack, bounded 64 KiB RW/NX reserved heap, map/unmap with zeroing and one live allocation. Existing built-in processes retain original layout. Actual CPL3 fixture exercises multi-page executable text, zeroed multi-page BSS, stack, heap, invalid calls, reallocation zeroing and exit. Required guest markers NATIVE_ELF_MEMORY_OK and NATIVE_ELF_ABI_OK. Failed boots print final serial lines.

Still not a general POSIX runtime or native Servo. Single BSP, bounded address space, no general loader UI, arbitrary file execution, full mmap, TLS, futex, dynamic linking, sockets or Rust std. No production changes; all old CI and Servo host gates remain.

# Build 115 — Native executable ABI milestone

Build 114 both CI jobs passed (real Servo v0.8.0 host fixture and Hi5OS VM). Servo itself is still Linux-host-only.

Build 115 adds a restricted static ELF64 x86-64 loader for an independently compiled C userland fixture. It validates executable and data segments, bounds, entry, permissions and rejects unsupported program headers. Runtime maps existing RX code and RW/NX data/stack pages; calls ABI version, PID, monotonic ticks, sleep, unknown syscall and exit through existing CPL3 gate. Guest must report NATIVE_ELF_ABI_OK including data initialization and writeback. Existing boot/VM and Servo gates remain required.

No arbitrary file launch, dynamic ELF, general virtual memory, libc, Rust std, POSIX compatibility or Servo native code yet. This intentionally uses existing 4 KiB code/data and two small guarded stacks rather than generalizing the whole address space in one change. Next: multi-segment page allocator, larger user stack, thread/TLS/futex and platform ABI, then actual Servo dependency builds. No production changes.

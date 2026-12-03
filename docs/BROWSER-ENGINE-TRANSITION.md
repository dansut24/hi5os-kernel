# Hi5Browser native engine transition

Baseline: Build 239. Shipping engine remains Hi5WebCore + QuickJS-NG WASM. Google search failure was a Wasmi out-of-fuel trap in the first Promise job (8 billion fuel window). No fuel/security limits are removed.

## Stage 1: native QuickJS feasibility
- Same pinned QuickJS-NG commit as existing WASM adapter, compiled on Linux host without registering std/os JS modules.
- Required host fixtures: 32 MiB typed array, 128 chained promises and a million-iteration asynchronous job, allocation rejection and execution interruption/recovery.
- Separate actual Hi5OS CPL3 worker ABI fixture: RX text span over 512 KiB, 128 KiB BSS, 128 KiB guarded stack, existing bounded RW/NX arena, unchanged legacy ABI. No engine linked in this worker yet.
- Native worker is a trusted fixture, not a general executable loader. Existing kernel browser and file formats unchanged.
- Do not activate native engine until target libc/platform adaptation, isolated IPC, deadlines, cancellation, and real guest JS tests pass.

## Stage 2: native guest engine
Port a minimal C runtime for the pinned QuickJS source and compiler runtime; extend worker executable/heap budget only after measuring real binaries. Implement allocation, clock/entropy, stack, exception recovery and typed bounded request/response transport. No std/os JS modules or ambient file/network privileges. Browser broker handles validated network requests and DOM messages. Test untrusted JS only in isolated renderer processes after the security gate.

## Stage 3: compatibility engine
Chromium preferred for mainstream web compatibility. Study Chromium Embedded Framework and Ozone integration versus POSIX-compatible userland. Required: processes/threads, VM mappings, IPC/shared memory, libc, filesystem, sockets, clocks/entropy, fonts, software surfaces, input, sandbox and update maintenance. Servo remains an alternative, not a shipping engine. No remote VPS renderer, no production changes. A successful Linux host test is not a native Hi5OS browser port.

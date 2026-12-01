# Build 138 — native JavaScript preparation and browser compatibility

Baseline: Build 137, 411fc579f871a0628415cf35fe150ebb032cad29. The first Google Promise job exhausted its 8-billion-fuel window. BBC remained partially rendered. This is not evidence that simply increasing limits or the number of jobs will work.

## Implemented
- Add a private CPL3 native arena for the bundled ELF program only, with a separate virtual range, up to 8 MiB RW/NX, a per-allocation heap-share check, zero initialization, explicit unmap and zeroing on release. Existing ELF ABI and legacy heap calls remain intact. New syscalls 12/13. The mandatory native runtime self-test executes a trusted assembly probe at CPL3 across a 2 MiB page-table boundary (513 pages), verifies contents and reallocation zeroing, and checks the cap.
- Retain Wasmi fuel/time limits and existing sandbox. Instrument elapsed guest PIT ticks, fuel per Promise job and completed jobs before trap. Add a deterministic single-job computation (10,000 iterations; result 2477) to the existing JavaScript self-test, alongside the 128-job chain.
- Reduce repeated selector parsing; add bounded selector input, basic classList and attribute mutations, and a reduced-precision guest-clock performance.now/timeOrigin approximation. Correct lifecycle checkpoints so microtasks from DOMContentLoaded finish before load, and count caught lifecycle handler errors. Existing controlled network fixture checks these APIs and phase ordering.

## Qualification
All existing VM, filesystem, compatibility and browser gates remain required. Inspect NATIVE_ARENA_CPL3_OK, WEB_CORE_JS_SINGLE_JOB_TEST_OK, WEB_CORE_JS_SINGLE_JOB_TICKS/FUEL, and Promise job ticks/fuel/completion metrics. Manual UTM test should use actual Google and BBC responses; do not bypass challenge pages or rewrite server content. Google results and full BBC dynamic behaviour are not yet qualified.

## Remaining native engine prerequisites
The native ELF loader still has 64 KiB RX and RW segment caps and a 64 KiB stack; the new arena is not a general process allocator, libc, QuickJS port, or full browser process sandbox. Expand executable mapping and stack, native allocator/libc and bounded IPC, then build pinned QuickJS-NG as a CPL3 renderer with no ambient filesystem/network access and measured cancellation, memory and fault isolation. Compare the same single-job workload and real browsing traces against Wasmi. Do not run untrusted native JavaScript in the kernel. No production or EU environment changes.

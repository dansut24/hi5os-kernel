# Build 130 — high-memory JavaScript boot qualification

Build 129 compiled and passed 256/512/1024 MiB VM tests. The 2048 MiB VM reached KERNEL_READY and passed heap validation, but the JavaScript success marker was missing: webjs::self_test was not invoked at boot. The 4096 MiB test was not reached.

Invoke the actual self-test after timer and browser layout initialization on heaps >=512 MiB, before KERNEL_READY. Verify 32 MiB typed-array endpoint writes and zero-initialized interior; emit allocation metric only after success and overall completion only after all checks. Require ordered begin/allocation/completion/ready markers. Add four validator and wiring tests and print serial evidence on failure. Keep larger heap/resource limits and all previous CI gates. No production changes. Full VM qualification pending.

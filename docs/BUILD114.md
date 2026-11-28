# Build 114 — Servo qualification and native engine gate

Candidate Servo v0.8.0, official x86_64 Linux release, SHA-256 pinned in kernel workflow.
Run the upstream real engine on a disposable CI Linux host with loopback-only networking after download. WebDriver exercises external CSS grid, external JS, actual click, fetch, DOM update, cookie and screenshot pixels. Logs, PNG and JSON are retained separately. A green Linux result is NOT native Hi5OS compatibility.

Native Hi5OS still runs its existing Hi5WebCore. The engine readiness policy requires linked backend, isolated user process, platform support and qualification before selection; all four are false. Settings shows real active engine and host-only candidate. Boot tests all 48 readiness/request combinations. No remote renderer, proxy, live credentials or production changes.

Native port blockers: freestanding x86_64-unknown-uefi no_std kernel, Rust 1.85.1, no general user executable loader, limited syscalls and address spaces, thread/TLS/futex/clock/entropy/files/socket/IPC support, SpiderMonkey native build and executable-memory policy, graphics/font/compositor support. Evaluate separate userland Rust std target and C ABI, software rendering first, brokered network/files and process sandbox. Do not link full Servo into the privileged kernel or report it as available until proven.

Next gate: actual Hi5OS user-mode executable with platform ABI and isolation; then Servo embedding dependency builds, first native render with mouse/keyboard and page navigation, Web Platform Tests and real website compatibility. Keep Hi5Office and all existing VM regressions intact.

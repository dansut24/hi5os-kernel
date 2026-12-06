# Hi5Linux Runtime — experimental custom-kernel path

Preserve Hi5OS custom Rust kernel, desktop, office, filesystems and Windows compatibility work. Separate branch from qualified Build 283. Linux Lab and WPE native port remain independent experiments.

## First gate
An independently assembled Linux x86-64 ELF runs with the same bytes on the Linux host and in Hi5OS CPL3. It issues the real SYSCALL instruction (not INT 82h), with Linux registers and errno semantics: getpid, bounded write, exit, ENOSYS, EBADF and EFAULT. Existing restricted high-address ET_EXEC layout is used; the fixture is specifically linked for that window, not an arbitrary distribution binary. The initial stack has argc/argv, empty env and minimal auxv. Guest write output is captured privately and checked, never passed through to the host or used as a serial gate directly. No Linux kernel or virtual machine inside Hi5OS.

The entry uses the trusted scheduler stack and existing context save/IRET path. EFER/STAR/LSTAR/FMASK changes are scoped to this experiment; other runtime programs cannot use the new Linux syscall dispatcher. All kernel changes require the existing full VM regression. This is not a general-purpose executable loader or a security audit.

## Next milestones
Normal Linux ELF address space (including lower addresses without exposing supervisor mappings), PIE and dynamic loader, complete process stack/auxv, mmap/mprotect, TLS, futexes, signals, filesystem, sockets and IPC. Use measured Linux WebKit dependency/syscall evidence to choose minimal implementation; qualify JavaScriptCore and WebKit rendering before changing Hi5Browser. Reconsider architecture at each gate, including source port or existing compatibility components where appropriate. No manual browser release until actual guest WebKit is demonstrated. Production hardening and Wine compatibility remain future work.

## Milestone 287 — initial dynamic linking
Two actual Linux ELF objects are built once: an ET_DYN PIE executable with an interpreter and a DT_NEEDED shared library, and a shared object exporting a function. Linux executes them using its own dynamic loader; Hi5OS implements a restricted independent eager linker and executes the same objects in CPL3. Handles disjoint R/RX/RW PT_LOAD segments, R_X86_64_RELATIVE and JUMP_SLOT symbol resolution, GNU RELRO sealing, private mapping. Restricted to bundled objects, fixed high biases, exactly two relocations, all data RELRO, no general Linux ld.so, arbitrary binaries, TLS or library search. Gate HLR_ELF_PIE_SHARED_CPL3_OK. No browser engine change.

## Milestone 288 — initial Linux memory and threading
Adds a limited anonymous mmap/munmap/mprotect subset (whole ranges only, RW or R/NX, no MAP_FIXED or file mapping), FS arch_prctl, a single additional clone thread with explicit stack and TLS, gettid, sched_yield and exit_group. Test the same Linux executable on host and CPL3: mapping zero-fill/read/write, protection transitions, unmapping, distinct parent/child FS values and child ID. No general POSIX libc, futex, signal, fork, process loader or JIT yet. Required HLR_MEMORY_THREAD_TLS_CPL3_OK marker. Preserve baseline and PIE gates.

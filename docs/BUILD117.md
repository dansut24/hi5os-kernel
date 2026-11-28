# Build 117 — correct high-address Clang relocations

Build 116 failed at ld.lld before kernel compilation: R_X86_64_32 references to marker at 0x100010000 cannot fit in 32 bits. Servo Linux host qualification still passed. Corrected the independently compiled C fixture to use a private marker and small-code-model position-independent compilation, statically linked at the existing virtual address. This preserves the isolated RX/RW layout, no runtime relocations, and ABI 2 multi-page execution and heap tests. No kernel security relaxation or removal of tests.

Local Clang 17/LLD successfully linked the corrected fixture, with PC-relative references and no final ELF relocations. Expanded the pre-build check to reject dynamic/relocation sections and allocated sections outside or inconsistent with segment permissions. Full CI compiler version and guest execution remain to be qualified. Servo still runs only in Linux host qualification, not natively in Hi5OS. No production changes.

# Build 121 — adaptive heap qualification harness correction

Build 120 compiled the UEFI kernel and the 256 MiB guest reached KERNEL_READY, passed the ordered boot-marker checks and completed the keyboard/desktop test. The Python qualification harness then failed with NameError because conditional imports of re inside main shadowed the module-level import used by the nested heap validator.

Move re/datetime imports to module scope, extract validate_heap as a directly testable function, retain all heap tier, actual reservation and physical frame accounting checks, and add seven regression tests for expected tiers, missing evidence, incorrect tiers/targets/accounting, low-memory fallback and minimum reservations. No kernel, memory limit, JS limit, browser engine or production changes from Build 120. The 512/1024 MiB guest and 7 MiB typed-array qualification remain outstanding until CI passes.

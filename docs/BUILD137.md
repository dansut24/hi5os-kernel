# Build 137 — Promise checkpoint and guest clock correctness

Build 136 is green, with native script navigation, real destination HTTP 200 and cross-origin rejection qualified. BBC 4 GiB diagnostic: 74 images, 263 bound blocks, 56 scripts, 2 errors, zero dynamic DOM updates. Google still returns a JS interstitial; the stack overflow was not reproduced, but a Promise job trapped after about 8.85 billion cumulative fuel units.

Changes:
- Replace synthetic zero WASI clock with actual guest UTC and monotonic clocks, using the existing security clock and 100 Hz ticks. Missing clock or unsupported clock ID returns an error; no host filesystem or entropy capability granted.
- Refill the existing fuel window between completed Promise jobs, keeping the original session lifetime ceiling and a single wall-clock deadline per checkpoint. No trapped execution is resumed and no per-job fuel increase. Expand bounded checkpoint job count 64 to 256. Record actual job ordinal and fuel delta on trap, plus completed count and maximum successful job cost.
- Initial queueMicrotask support via Promise jobs (exceptions currently become Promise rejections rather than browser error events). Native test chains 128 actual jobs; existing browser DOM fixture now tests queued microtask updates.

No native thread scheduling or interpreter speedup yet, and a single expensive Promise job may still trap. No Google response rewriting, spoofing or challenge bypass. Public results are not considered qualified until genuine results render. Retain Build 136 baseline and existing UTM/4 GiB qualification. No production changes.

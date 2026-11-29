# Build 133 — anonymous native DOM targets and JavaScript trap diagnostics

Build 132 passed required CI. BBC completed its diagnostic with 69 decoded images, 386 accepted CSS rules (zero declared external stylesheets), 58 successful scripts, 2 script errors including 1 module error, and no DOM updates. Google still returned an interstitial and its script exhausted fuel. Neither is fully qualified.

Bind visible native text blocks without IDs as well as the existing ID targets. Use separate indexed bindings for native synchronization, avoiding synthetic IDs. Preserve ID targets first, use a 96-target budget on smaller heaps and 512 on high-memory heaps. The native 512 MiB network fixture now requires a fifth DOM update through an actual anonymous class selector. This is still a flat, limited DOM, not a complete standards implementation. Add trap-stage and cumulative fuel metrics without logging script contents or increasing fuel limits. Existing 4 GiB public diagnostics and cancellation remain unchanged.

No physical allocator, production, or Google challenge-bypass changes. Preserve Build 132 as known-good baseline.

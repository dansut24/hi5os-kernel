# Build 132 — first public-site compatibility pass

Build 131 is independently green, including actual 128-image decode/cache qualification. BBC public script timed out and Google returned an enable-JavaScript interstitial. Previous public tests used 512 MiB; run both in a 4096 MiB guest, matching the VMware test configuration. Actual reserved heap remains 768 MiB on the qualified configuration.

- High-memory initial script calls get a bounded 30-second window; low-memory limits and the existing short timer window, fuel ceilings, and Escape cancellation remain. Not asynchronous scheduling.
- Expand simple tag/class/ID selectors and read-only source id/class attributes for the existing bound visible nodes, and element/text creation for bounded body insertion. Distinguish DOMContentLoaded and load events, expose document URL and truthful Hi5Browser navigator/location information. This is still a limited DOM, not a standards-complete implementation.
- Add native network fixture assertions for selectors, event target/readyState, source class, location and browser identity. Record script ordinal for diagnosing failures.
- Google interstitial now gets an explicit script diagnostic and screenshot, but still fails qualification; no spoofing or challenge bypass. BBC still requires successful script completion. Neither public site is claimed working before evidence.

No physical allocator or production changes. Keep Build 131 as baseline.

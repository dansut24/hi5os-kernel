# Hi5Browser native responsive development

Baseline: Build 281, e30298494e6fc9f16918364d68c03e0d18eb39eb (green CI; manual Google search/images and full BBC compatibility failed). Separate branch dev/hi5browser-native-responsive. Preserve Chromium lab and production VPS unchanged.

The native browser uses local HTML/CSS parsing, native raster/layout, direct certificate-validated HTTPS, QuickJS compiled to WebAssembly and interpreted by Wasmi for general website scripts. Proprietary Hi5Script has a separately qualified native isolated local demo and DOM bridge, not full general site JavaScript compatibility.

Initial change: Chrome-inspired neutral tab strip, active tab and rounded address field with existing control hit targets retained. The native page paints after HTML, paints again after stylesheets, runs automatic JavaScript before image downloads, and repaints images in groups. Existing origin/TLS/budget checks and manual graphics button remain. Timing/ordering markers and a real QEMU HTTP fixture test qualify the new pipeline.

Limitations: network and CSS/JS execution are still synchronous and may block. This is not incremental HTML parsing, parallel fetching, a complete standards compliant scheduler, or a guarantee that real Google/BBC will load correctly. No increased script limits, weakened security, or server streaming. Browser UI layout is a first pass, not complete Chrome feature parity.

Next milestones: bounded resource scheduler with cancellable nonblocking transport, prioritized stylesheet/script fetch and correct async/defer semantics, cache with HTTP validation and origin separation, incremental layout/paint, native JavaScript performance and Web API compatibility, then manual public website qualification (site challenges reported separately). Measure time-to-first-paint, styled paint, script readiness, input latency and image completion on the same fixture and hardware.

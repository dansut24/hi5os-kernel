# Build 134 — bounded interpreter stack and native script navigation

Build 133 is green. Manual UTM evidence: Google homepage, HTTPS, logo, search input and form submission pass; search response is an interstitial and JS times out. Build 133 4 GiB public Google diagnostic trapped in a roughly 62 KiB script with a Wasmi stack overflow. BBC completed with 69 images, 58 scripts, 235 bound native blocks, zero DOM updates.

- Expand the Wasmi value stack and nested-call limits 2x on >=128 MiB kernel heaps and 4x on >=512 MiB heaps; retain low-memory defaults. No native kernel stack change. Keep fuel and memory limits, existing cooperative Escape cancellation and one-second timer execution.
- Initial JS call windows: 15s low heap, 30s medium, 60s high; this is a bounded compatibility allowance, not an interpreter speedup or background scheduling.
- Add standard location.href assignment, location.assign/replace and document.location assignment to a native queued same-origin navigation subset. Up to three distinct script-driven navigations per manual navigation. Never fabricate content; HTTPS validation remains in the existing network path. Replace currently uses ordinary history behavior.
- New native local-server qualification requires a real second document to load and an attempted cross-origin script navigation to be rejected.
- Google public diagnostic checks the final document if native navigation occurred, retains screenshots and rejects persistent interstitials. Visible content still requires visual confirmation of genuine results. Public-site checks remain non-blocking due to external dependencies.
- No Google-specific response rewriting, browser impersonation, challenge bypass, production or physical allocator changes. Build 133 remains baseline; full Google compatibility is not established until native public and manual tests succeed.

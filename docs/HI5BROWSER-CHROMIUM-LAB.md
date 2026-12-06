# Hi5Browser Chromium qualification

Build 1 (c7914bf): verified real Chromium fixture rendering, click/Fetch and independent Hi5OS before/after framebuffer pixels. Google, search, images, BBC and BBC News returned HTTP 200 on the Linux host; screenshots are observations, not full site qualification.

Build 2: preserves all Build 1 gates and adds guest-originated navigation to a second local page, text input into Chromium via real Playwright keyboard events, and actual wheel scrolling. Each action requires fresh remote screenshots, DOM/URL/scroll verification and independently matched Hi5OS pixels. The address-bar command paths are a lab transport, not transparent native mouse/keyboard routing or arbitrary website access. No public URLs in the guest fixture. Public reference remains independent and sandboxed. No kernel changes, production deployment or credentials. Next: native viewport input/address integration and a securely isolated public website trial before manual installation.

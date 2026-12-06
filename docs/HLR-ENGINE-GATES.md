# Engine integration acceptance gates

This separate audit branch produces real JavaScriptCore host dependency and syscall evidence, not guest execution. Interpreter-only JSC is the initial target, with JIT kept off until safe executable-memory policy is qualified. Debian 13 JavaScriptCoreGTK is a reference for Linux ABI discovery, not a claim of equivalence to every WPE build. Compare the actual WPE payload separately.

The following are sequential release gates, not completed work:
- 289: real JavaScriptCore compiled or loaded for Hi5OS CPL3, executes a JavaScript fixture, mandatory evidence from guest. Host results do not satisfy it.
- 290: genuine WebKit page rendering inside Hi5OS including CSS layout, image, Canvas and DOM event mutation, actual pixel/frame evidence.
- 291: native Hi5Browser window displays actual engine framebuffer; typed input, click, scrolling, navigation, independent tabs, process isolation.
- 292: public Google home/search/Images and BBC plus controlled HTTPS/JS/CSS/images/fonts fixture. No optional or non-blocking external diagnostic may be interpreted as successful manual qualification. Preserve existing desktop, filesystem, Windows compatibility and security tests.

Do not publish a browser-qualified release until native engine and integration gates are implemented and pass. A controlled local fixture and manual public-site testing are both needed; public site availability varies. No substitution of existing Hi5WebCore or host rendering for native WebKit.

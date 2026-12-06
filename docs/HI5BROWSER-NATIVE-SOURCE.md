# Hi5Browser native source-port laboratory

Separate from custom/hi5linux-runtime (Build 305 preserved). Base: qualified Build 285. No production service or installation release.

Source target: WPE WebKit 2.54.0, verified upstream release SHA-256 efa9bcc3cb891c2d88f50eec710d9ccee71cbdf1040420361eb98c17355eb452. Source OS identification adds OS(HI5OS) without claiming OS(LINUX) or OS(UNIX). Compile actual patched upstream OS header with clang freestanding target, require ELF and no unresolved imports. The source-built JSCOnly generic event-loop C-loop, static JSC, system allocator, no JIT/WebAssembly profile is a host reference only, designed to reduce platform-specific requirements. A successful source-built Linux script result is not a native JavaScript result.

Next: implement a native C/C++ target sysroot and genuine source adaptations for memory/clock/threading/file/ICU; build and execute the engine under Hi5OS. Then WPEPlatform custom display/view and software buffer integration; process isolation, networking/TLS, graphics/fonts, storage, IPC and full website tests. Target-specific compilation of PlatformOS.h is not a finished port. Native browser remains Hi5WebCore until a separate secure qualification. No binary package from this workflow is a release. Production security and current upstream security updates are mandatory before untrusted web use.

Upstream release: https://wpewebkit.org/release/wpewebkit-2.54.0.html
WPEPlatform: https://wpewebkit.org/blog/2026-10-06-wpe-platform.html

## Source laboratory run 2
Run 1 passed the pinned source checksum and actual freestanding target header compilation; host CMake configuration reached bmalloc then failed because the release archive does not ship Tools/Scripts/hmaptool. Upstream Source/cmake/WebKitHeaderMap.cmake defines USE_HEADER_MAPS and WebKitMacros.cmake guards generation behind that option. Disable this optional Clang include optimisation. Source-built host JavaScript execution and the actual native engine remain unqualified.

# Hi5OS platform foundations — five parallel development tracks

Baseline: qualified Direct 19 (30bcd0013f5d2db8e831a97213c1bef7b2292f04), separate from Direct 20 while that diagnostic was under qualification. Direct 20 subsequently passed (48839273026); merge qualified changes after platform CI. Next Chrome blocker VERSION.dll GetFileVersionInfoSizeW. Wine remains an external application-compatibility reference only.

| Track | Foundation 01 | Next promotion gate |
| --- | --- | --- |
| Hi5Runtime 3.0 | Independent PE64 x64 fixture, actual PIT preemption, two process roots, four threads, imported GetCurrentThreadId/Sleep/ExitThread | CreateThread, waitable handles, TEB/PEB/TLS, process creation, IPC |
| Hi5Graphics 2.0 | Owned software surfaces backed by existing Desktop/Surface, clipped fill and SRCCOPY, cross-owner denial | USER32/GDI32 guest callback/presentation and input, VMware SVGA II mode qualification, then acceleration |
| Hi5Security 2.0 | Kernel-owned principal/session/rights tokens, restriction and denial; scheduled broker enforces rights and cross-principal termination denial | Account binding, SID/ACL semantics, token handles, restricted tokens/job objects, filesystem/object permissions |
| Hi5Compat Families | Exact production Direct 19 resolver inventory of 1,933 import slots across three pinned Chrome modules; unique missing DLL/symbol list | Merge qualified Direct 20, reuse across ABI adapters, behavior tests by family |
| Hi5Loader 2.0 | Bounded PE64 page/IAT preparation, validated entry/W^X, unsupported import/DLL/TLS/delay rejection | General EXE/DLL graph, safe local attach/detach, file-backed demand paging |

Foundation 01 admits only the independently linked bundled Windows fixture to the scheduler. No arbitrary Windows programs or full Windows token semantics. Four real initial contexts across two private roots are not CreateThread. CPU scheduler remains BSP-only. Graphics primitives are not yet exposed to untrusted Windows applications and no new hardware driver is claimed. Keep original native boot gates and actual timer preemption on each context. CI uses QEMU 512 MiB/2 GiB, four CPUs presented in 2 GiB lane, not SMP execution. Vendor-free platform image VMDK for manual VMware. VMware: UEFI, 4 vCPU, 8 GiB RAM, snapshots, offline for incomplete security tests. Keep UTM compatibility. No VMware test claimed until independently evidenced.

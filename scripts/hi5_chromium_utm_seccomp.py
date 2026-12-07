#!/usr/bin/env python3
"""Adapt pinned Playwright Docker seccomp profile for Chromium's namespace chroot.
No added container capabilities, no unconfined mode, no disabled browser sandbox.
"""
import json,pathlib,sys
def main():
    src,dst=map(pathlib.Path,sys.argv[1:])
    p=json.loads(src.read_text())
    assert p["defaultAction"]=="SCMP_ACT_ERRNO"
    rules=p["syscalls"]
    assert any({"clone","setns","unshare"}<=set(r.get("names",[])) and r["action"]=="SCMP_ACT_ALLOW" for r in rules)
    # The baseline Docker rule allows chroot only when the outer container has
    # CAP_SYS_CHROOT. Chromium acquires that capability inside its own user
    # namespace, not the outer container. Seccomp still evaluates the outer
    # profile, so permit this one syscall and leave the kernel capability check
    # in place. All other rules remain byte-for-byte equivalent as JSON objects.
    old=[r for r in rules if "chroot" in r.get("names",[]) and r["action"]=="SCMP_ACT_ALLOW"]
    assert old and all(r.get("includes",{}).get("caps")==["CAP_SYS_CHROOT"] for r in old),old
    rules.append({"names":["chroot"],"action":"SCMP_ACT_ALLOW","args":[],"comment":"Chromium user namespace filesystem confinement"})
    dst.write_text(json.dumps(p,indent=2)+"\n")
    print("PASS: added only chroot syscall allowance; all capability-gated and default-deny rules retained",flush=True)
if __name__=="__main__":main()

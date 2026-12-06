#!/usr/bin/env python3
"""Summarise actual Linux JSC traces for HLR development; never native qualification."""
import collections
import json
import pathlib
import re
import sys

out=pathlib.Path(sys.argv[1])
implemented={"write","getpid","gettid","exit","exit_group","sched_yield"}
restricted={"mmap","munmap","mprotect","arch_prctl","clone"}
report={"scope":"LINUX_HOST_REFERENCE_ONLY","native_jsc":"NOT_TESTED","native_webkit":"NOT_TESTED","profiles":{}}
for mode in ("interpreter","default"):
    counts=collections.Counter()
    for file in sorted(out.glob(mode+".trace*")):
        for line in file.read_text(errors="replace").splitlines():
            m=re.match(r"^([a-zA-Z0-9_]+)\(",line)
            if m:counts[m.group(1)]+=1
    if not counts:raise RuntimeError("No real trace for "+mode)
    report["profiles"][mode]={"syscalls":dict(sorted(counts.items())),
        "known_initial_abi":sorted(set(counts)&implemented),
        "known_restricted_abi":sorted(set(counts)&restricted),
        "not_in_initial_abi":sorted(set(counts)-implemented-restricted)}
(out/"hlr-jsc-dependency-report.json").write_text(json.dumps(report,indent=2)+"\n")
print(json.dumps(report,indent=2))

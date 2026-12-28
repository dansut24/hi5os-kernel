#!/usr/bin/env python3
"""Site-corpus qualification harness for Hi5Browser (programme milestone M1).

Generalises scripts/public_web.py (BBC/Google only) into a parameterised
corpus run: boot the guest once per site, navigate via QMP keystrokes,
observe serial markers with host timestamps, capture a screenshot, and
emit a JSON results table. A site is never declared working on markers
alone: verdicts distinguish rendered content from interstitials, script
failure, download failure, empty documents and timeouts, and every run
retains screenshot + serial log evidence for visual inspection.

No proxy, cookies or credentials. Public sites only; challenge or
interstitial responses are recorded as such, never bypassed.
"""
import argparse
import json
import pathlib
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time

from smoke import ROOT, firmware, validate

# Corpus v1: representative Tier 1 daily-browsing targets. Keep this list
# stable so results are comparable between runs; add sites, do not swap.
CORPUS = [
    {"name": "bbc", "url": "https://www.bbc.co.uk/"},
    {"name": "wikipedia", "url": "https://en.wikipedia.org/wiki/Main_Page"},
    {"name": "govuk", "url": "https://www.gov.uk/"},
    {"name": "hacker-news", "url": "https://news.ycombinator.com/"},
    {"name": "github", "url": "https://github.com/"},
    {"name": "mdn", "url": "https://developer.mozilla.org/"},
    {"name": "stack-overflow", "url": "https://stackoverflow.com/"},
    {"name": "example", "url": "https://example.com/"},
]

# Serial markers that delimit load phases, in expected order. Host-side
# first-observation timestamps give phase timings without guest changes.
PHASE_MARKERS = [
    ("kernel_ready", b"H5K: KERNEL_READY"),
    ("tls_verified", b"TLS_VERIFIED"),
    ("http_status", b"HTTP_STATUS="),
    ("page_rendered", b"BROWSER_PAGE_RENDERED"),
    ("images_loaded", b"BROWSER_IMAGES_LOADED="),
    ("js_modules", b"WEB_CORE_JS_MODULE_ERRORS="),
    ("js_executed", b"WEB_CORE_JS_EXECUTED"),
]

KEYMAP = {
    ":": "shift-semicolon", "/": "slash", ".": "dot", " ": "spc",
    "-": "minus", "_": "shift-minus", "?": "shift-slash",
    "=": "equal", "&": "shift-7", "%": "shift-5", "#": "shift-3",
}


def key_for(ch):
    return KEYMAP.get(ch, ch)


def extract_metrics(log):
    """Pull numeric serial metrics (hex) into a plain dict."""
    metrics = {}
    for name in (b"HTTP_STATUS", b"BROWSER_IMAGES_LOADED",
                 b"WEB_CORE_JS_MODULE_ERRORS", b"WEB_CORE_JS_ERRORS",
                 b"BROWSER_NATIVE_TOTAL_ASSET_TICKS"):
        values = [int(v, 16) for v in
                  re.findall(name + rb"=(0x[0-9a-fA-F]+)", log)]
        if values:
            metrics[name.decode().lower()] = values[-1]
            metrics[name.decode().lower() + "_max"] = max(values)
    for name in (b"HTTP_CONN_POOLED", b"HTTP_CONN_REUSED",
                 b"HTTP_CONN_STALE_RETRY", b"TLS_VERIFIED"):
        metrics[name.decode().lower() + "_count"] = log.count(name)
    return metrics


def classify(log, timed_out):
    """Verdict from serial evidence. Order matters: failure first."""
    if b"HTTP_DOWNLOAD_FAILED" in log:
        return "download_failed"
    if b"WEB_CORE_JS_FAILED" in log:
        return "js_failed"
    if b"WEB_CORE_JS_REQUIRED" in log:
        return "interstitial"
    if b"WEB_CORE_EMPTY_DOCUMENT" in log:
        return "empty_document"
    if b"BROWSER_PAGE_RENDERED" in log and b"TLS_VERIFIED" in log:
        return "rendered"
    if timed_out:
        return "timeout"
    return "incomplete"


def run_site(site, ram, timeout, out_dir):
    code, var = firmware()
    result = {"name": site["name"], "url": site["url"], "ram_mib": ram,
              "phases_s": {}, "metrics": {}, "verdict": "incomplete"}
    with tempfile.TemporaryDirectory(prefix="hi5-corpus-") as td:
        t = pathlib.Path(td)
        vars_fd = t / "vars.fd"
        shutil.copyfile(var, vars_fd)
        qmp = t / "qmp.sock"
        log = out_dir / f"{site['name']}.log"
        log.unlink(missing_ok=True)
        cmd = ["qemu-system-x86_64", "-machine", "q35,accel=tcg",
               "-cpu", "max,+rdrand", "-m", str(ram), "-smp", "1",
               "-drive", f"if=pflash,format=raw,readonly=on,file={code}",
               "-drive", f"if=pflash,format=raw,file={vars_fd}",
               "-drive", "if=none,id=os,format=raw,readonly=on,file="
               + str(ROOT / "dist/hi5os-v0.3.4.img"),
               "-device", "qemu-xhci",
               "-device", "usb-storage,drive=os,bootindex=1",
               "-netdev", "user,id=n0",
               "-device", "e1000,netdev=n0,mac=52:54:00:12:34:56",
               "-vga", "std", "-monitor", "none", "-no-reboot",
               "-serial", f"file:{log}", "-display", "none",
               "-qmp", f"unix:{qmp},server=on,wait=off"]
        proc = subprocess.Popen(cmd)
        started = time.monotonic()
        seen = {}
        try:
            def poll_log():
                data = log.read_bytes() if log.exists() else b""
                now = time.monotonic() - started
                for phase, marker in PHASE_MARKERS:
                    if phase not in seen and marker in data:
                        seen[phase] = round(now, 2)
                return data

            deadline = started + 60
            while time.monotonic() < deadline:
                if b"H5K: KERNEL_READY" in poll_log():
                    break
                if proc.poll() is not None:
                    raise RuntimeError("VM exited during boot")
                time.sleep(0.1)
            validate(poll_log())

            with socket.socket(socket.AF_UNIX) as sock:
                sock.settimeout(5)
                sock.connect(str(qmp))
                stream = sock.makefile("rwb")
                json.loads(stream.readline())

                def call(name, args=None):
                    stream.write((json.dumps(
                        {"execute": name,
                         **({"arguments": args} if args else {})})
                        + "\n").encode())
                    stream.flush()
                    while True:
                        reply = json.loads(stream.readline())
                        if "error" in reply:
                            raise RuntimeError(reply["error"])
                        if "return" in reply:
                            return reply["return"]

                call("qmp_capabilities")

                def key(k):
                    call("human-monitor-command",
                         {"command-line": "sendkey " + k})
                    time.sleep(0.25)

                nav_started = time.monotonic()
                key("6")
                key("ctrl-l")
                for ch in site["url"]:
                    key(key_for(ch))
                key("ret")
                result["navigate_s"] = round(time.monotonic() - started, 2)

                timed_out = True
                deadline = time.monotonic() + timeout
                while time.monotonic() < deadline:
                    data = poll_log()
                    idle = (data.count(b"BROWSER_BUSY_BEGIN")
                            <= data.count(b"BROWSER_BUSY_END"))
                    if (b"BROWSER_PAGE_RENDERED" in data and idle
                            and time.monotonic() - nav_started > 5):
                        timed_out = False
                        break
                    if b"HTTP_DOWNLOAD_FAILED" in data:
                        timed_out = False
                        break
                    if proc.poll() is not None:
                        break
                    time.sleep(0.2)
                poll_log()
                shot = out_dir / f"{site['name']}.ppm"
                call("screendump", {"filename": str(shot)})
                result["screenshot"] = str(shot)
                call("quit")
            data = log.read_bytes() if log.exists() else b""
            result["phases_s"] = seen
            result["metrics"] = extract_metrics(data)
            result["verdict"] = classify(data, timed_out)
            result["total_s"] = round(time.monotonic() - started, 2)
            result["log"] = str(log)
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ram", type=int, default=2048,
                        choices=(512, 1024, 2048, 4096))
    parser.add_argument("--timeout", type=int, default=180,
                        help="per-site navigation timeout, seconds")
    parser.add_argument("--only", help="comma-separated corpus names")
    parser.add_argument("--out", default=str(ROOT / "dist" / "corpus"))
    args = parser.parse_args()

    sites = CORPUS
    if args.only:
        wanted = set(args.only.split(","))
        sites = [s for s in CORPUS if s["name"] in wanted]
        if not sites:
            parser.error(f"no corpus sites match {args.only!r}")
    out_dir = pathlib.Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)

    results = []
    for site in sites:
        print(f"Corpus: {site['name']} {site['url']} "
              f"({args.ram} MiB, one vCPU)", flush=True)
        try:
            result = run_site(site, args.ram, args.timeout, out_dir)
        except Exception as exc:  # keep the corpus running; record failure
            result = {"name": site["name"], "url": site["url"],
                      "verdict": "harness_error", "error": str(exc)}
        print(f"  verdict={result['verdict']} "
              f"total={result.get('total_s')}s "
              f"phases={result.get('phases_s')}", flush=True)
        results.append(result)

    summary = {"ram_mib": args.ram, "results": results,
               "rendered": sum(r["verdict"] == "rendered" for r in results),
               "total": len(results)}
    (out_dir / "results.json").write_text(json.dumps(summary, indent=2))
    print(f"Corpus: {summary['rendered']}/{summary['total']} rendered; "
          f"evidence in {out_dir}")
    # Non-zero unless every site rendered, so CI can gate on it when the
    # corpus is promoted from diagnostic to required.
    return 0 if summary["rendered"] == summary["total"] else 1


if __name__ == "__main__":
    sys.exit(main())

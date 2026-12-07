#!/usr/bin/env bash
set -euo pipefail
profile="$1"; out="$2"
test "$(id -u)" -ne 0
umask 077
tmp="$(mktemp -d)"
proxy_pid=""
cleanup() { if [ -n "$proxy_pid" ]; then kill "$proxy_pid" 2>/dev/null || true; wait "$proxy_pid" 2>/dev/null || true; fi; rm -rf "$tmp"; }
trap cleanup EXIT
python3 scripts/hi5_chromium_utm_egress.py "$tmp/proxy.sock" >"$out/proxy.log" 2>&1 &
proxy_pid=$!
for i in $(seq 1 50); do [ -S "$tmp/proxy.sock" ] && break; sleep .1; done
test -S "$tmp/proxy.sock"
docker run --rm --init --network none --read-only --cap-drop ALL --security-opt no-new-privileges:true \
  --security-opt "seccomp=$profile" --memory 1g --memory-swap 1g --cpus 2 --pids-limit 256 \
  --shm-size 128m --tmpfs /tmp:rw,nosuid,nodev,size=256m --user "$(id -u):$(id -g)" \
  -e HOME=/tmp -e XDG_CACHE_HOME=/tmp/cache -e DEBUG=pw:browser --mount "type=bind,src=$tmp,dst=/egress,readonly" \
  --mount "type=bind,src=$out,dst=/evidence" hi5browser-utm-renderer:ci \
  python /app/hi5_chromium_utm_isolated_smoke.py 2>&1 | tee "$out/worker.log"

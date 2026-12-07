#!/usr/bin/env bash
set -euo pipefail
profile="$1"; out="$2"
test "$(id -u)" -ne 0
umask 077
tmp="$(mktemp -d)"; mkdir "$tmp/egress" "$tmp/session"
worker="hi5-utm-ingress-ci-$$"; proxy_pid=""
cleanup() { docker rm -f "$worker" >/dev/null 2>&1 || true; if [ -n "$proxy_pid" ]; then kill "$proxy_pid" 2>/dev/null || true; wait "$proxy_pid" 2>/dev/null || true; fi; rm -rf "$tmp"; }
trap cleanup EXIT
python3 -c 'import secrets;print(secrets.token_hex(16))' >"$tmp/session/token"
python3 scripts/hi5_chromium_utm_egress.py "$tmp/egress/proxy.sock" >"$out/ingress-proxy.log" 2>&1 &
proxy_pid=$!
for i in $(seq 1 50); do [ -S "$tmp/egress/proxy.sock" ] && break; sleep .1; done
test -S "$tmp/egress/proxy.sock"
docker run -d --name "$worker" --init --network none --read-only --cap-drop ALL --security-opt no-new-privileges:true \
  --security-opt "seccomp=$profile" --memory 1g --memory-swap 1g --cpus 2 --pids-limit 256 \
  --shm-size 128m --tmpfs /tmp:rw,nosuid,nodev,size=256m --user "$(id -u):$(id -g)" \
  -e HOME=/tmp -e XDG_CACHE_HOME=/tmp/cache --mount "type=bind,src=$tmp/egress,dst=/egress,readonly" \
  --mount "type=bind,src=$tmp/session,dst=/session" hi5browser-utm-renderer:ci \
  python /app/hi5_chromium_utm_session.py --ttl 180
for i in $(seq 1 100); do [ -S "$tmp/session/api.sock" ] && break; sleep .1; done
test -S "$tmp/session/api.sock"
python3 scripts/test_hi5_chromium_utm_ingress.py "$tmp/session" "$out"
docker logs "$worker" >"$out/ingress-worker.log" 2>&1

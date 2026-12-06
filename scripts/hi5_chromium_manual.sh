#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
test -x .venv/bin/python || { echo "Install prerequisites and the local venv using README.md first"; exit 1; }
if [ "$(id -u)" = 0 ]; then echo "Run as a normal desktop user, not root"; exit 1; fi
exec .venv/bin/python scripts/hi5_chromium_public_guest.py evidence --manual

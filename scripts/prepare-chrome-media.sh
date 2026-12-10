#!/usr/bin/env bash
set -euo pipefail
# Linux/WSL/macOS with curl, dosfstools and mtools. Do not redistribute the MSI.
out="${1:-hi5-chrome-transfer.img}"
test ! -e "$out"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
curl --fail --show-error --silent --location --proto '=https' --proto-redir '=https' --max-filesize 268435456 --retry 2 --max-time 300 'https://dl.google.com/dl/chrome/install/googlechromestandaloneenterprise64.msi' -o "$tmp/chrome.msi"
# The kernel checks the exact extracted original executable's SHA-256 itself.
# Do not alter the pin or bypass a rejection if Google changes the installer.
truncate -s 512M "$out"
mkfs.vfat -F 32 -s 8 -n HI5TRANSFER "$out"
mcopy -i "$out" "$tmp/chrome.msi" ::/CHROME.MSI
echo "Created $out; attach as a separate SATA transfer disk."

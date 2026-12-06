#!/usr/bin/env bash
set -euo pipefail
out="$(realpath "$1")"
bundle="$2"
mkdir -p "$out" "$bundle"
# The GitHub-hosted runner is disposable. Do not run inside Docker and do not
# disable WebKit's sandbox, AppArmor or namespace restrictions.
sudo apt-get update -qq
sudo apt-get install -y --no-install-recommends bubblewrap xdg-dbus-proxy dbus \
  ca-certificates fonts-dejavu-core fonts-liberation libegl1 libgl1-mesa-dri
{
  uname -a
  id
  sysctl kernel.unprivileged_userns_clone user.max_user_namespaces 2>/dev/null || true
  echo "Checking unprivileged user, PID and network namespaces:"
  bwrap --unshare-user --unshare-pid --unshare-net --ro-bind / / --proc /proc --dev /dev /bin/true
  echo "PASS: Bubblewrap namespace preflight"
} 2>&1 | tee "$out/sandbox-preflight.txt"
# Official upstream universal bundle, pinned to a published revision and checksum.
archive='MiniBrowser_wpe_328035@main.tar.xz'
url="https://wpewebkit.org/built-products/x86_64/release/nightly/MiniBrowser/$archive"
curl --fail --location --retry 2 --max-time 240 "$url" -o "$bundle/$archive"
echo "a2ec170c7c91ab630b3f91de114bb59a9af48bc048901674fe0269e58c736651  $archive" > "$bundle/SHA256SUMS"
(cd "$bundle" && sha256sum -c SHA256SUMS) | tee "$out/bundle-checksum.txt"
mkdir -p "$bundle/extracted"
tar -xJf "$bundle/$archive" -C "$bundle/extracted"
# Upstream bundles expose executable launch wrappers, which configure their
# bundled library loader; do not use ldd on shell wrappers.
browser="$(find "$bundle/extracted" -name MiniBrowser -type f -executable -printf '%d %p\n' | sort -n | head -n1 | cut -d' ' -f2-)"
driver="$(find "$bundle/extracted" -name WPEWebDriver -type f -executable -printf '%d %p\n' | sort -n | head -n1 | cut -d' ' -f2-)"
test -n "$browser" && test -n "$driver"
printf '%s\n%s\n' "$browser" "$driver" > "$out/bundle-paths.txt"
export HI5_WPE_BROWSER="$browser" HI5_WPE_DRIVER="$driver"
export LIBGL_ALWAYS_SOFTWARE=1
export XDG_RUNTIME_DIR="$bundle/runtime"
install -d -m 0700 "$XDG_RUNTIME_DIR"
dbus-run-session -- python3 scripts/wpe_reference.py "$out"

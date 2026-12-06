#!/usr/bin/env bash
set -euo pipefail
out="$(realpath "$1")"
bundle="$2"
mkdir -p "$out" "$bundle"
# The runner is disposable. The universal bundle may not provide the internal
# WebKit sandbox: independently isolate it with Bubblewrap and no external network.
# This host reference must not be used for ordinary public browsing.
sudo apt-get update -qq
sudo apt-get install -y --no-install-recommends bubblewrap xdg-dbus-proxy dbus binutils \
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
# Audit the actual payload, not just the executable wrapper, before host tests.
python3 scripts/wpe_reference_abi_audit.py "$bundle/extracted" "$out"
# Upstream bundles expose executable launch wrappers (including static ELF),
# which configure their bundled library loader. Do not apply host ldd to them.
browser="$(find "$bundle/extracted" -name MiniBrowser -type f -executable -printf '%d %p\n' | sort -n | head -n1 | cut -d' ' -f2-)"
driver="$(find "$bundle/extracted" -name WPEWebDriver -type f -executable -printf '%d %p\n' | sort -n | head -n1 | cut -d' ' -f2-)"
test -n "$browser" && test -n "$driver"
printf '%s\n%s\n' "$browser" "$driver" > "$out/bundle-paths.txt"
# Bind only system dependencies, the checked bundle, read-only test scripts and
# evidence output. No runner home, workspace credentials or external network.
# Bubblewrap initializes loopback in its new network namespace.
bwrap --die-with-parent --new-session --unshare-user --unshare-pid --unshare-net --unshare-ipc --unshare-uts \
  --clearenv --ro-bind /usr /usr --ro-bind /bin /bin --ro-bind /lib /lib --ro-bind /lib64 /lib64 \
  --ro-bind /etc /etc --ro-bind /sys /sys --dev /dev --tmpfs /dev/shm --proc /proc --tmpfs /tmp --tmpfs /run \
  --ro-bind "$bundle/extracted" /bundle --ro-bind "$PWD/scripts" /tests --ro-bind "$PWD" /work --bind "$out" /out \
  --chdir /tmp --setenv PATH /usr/bin:/bin --setenv HOME /tmp/home --setenv XDG_RUNTIME_DIR /tmp/runtime \
  --setenv HI5_CLOUD_PROOF 1 --setenv LIBGL_ALWAYS_SOFTWARE 1 --setenv WPE_PLATFORM headless --setenv HI5_WPE_BUNDLE 1 --setenv HI5_WPE_FIXTURE_ONLY 1 \
  --setenv HI5_WPE_BROWSER "/bundle/${browser#"$bundle/extracted/"}" \
  --setenv HI5_WPE_DRIVER "/bundle/${driver#"$bundle/extracted/"}" \
  /bin/sh -ec 'mkdir -m 700 "$HOME" "$XDG_RUNTIME_DIR"; python3 -c "import socket;s=socket.socket();s.bind((\"127.0.0.1\",0));s.listen(1);c=socket.create_connection(s.getsockname(),2);c.close();s.close();print(\"PASS: isolated loopback\")"; exec dbus-run-session -- python3 /tests/wpe_reference.py /out'

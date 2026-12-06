#!/bin/sh
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --install-recommends python3 wpewebkit-webdriver libwpewebkit-2.0-1 \
  libwpebackend-fdo-1.0-1 libwpe-1.0-1 libatk-bridge2.0-0t64 \
  ca-certificates fonts-dejavu-core fonts-liberation dbus libgl1-mesa-dri libegl-mesa0 \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good
dpkg-query -W 'libwpewebkit*' 'wpewebkit*' 'libwpebackend-fdo*' 'libwpe-1.0*' 'libatk-bridge2.0*' > /out/packages.txt
useradd --create-home --shell /bin/sh reference
chown reference /out
install -d -m 0700 -o reference -g reference /run/user/$(id -u reference)
# Never override certificate validation or disable the WebKit sandbox.
runuser -u reference -- env XDG_RUNTIME_DIR=/run/user/$(id -u reference) LIBGL_ALWAYS_SOFTWARE=1 \
  dbus-run-session -- python3 /work/scripts/wpe_reference.py /out

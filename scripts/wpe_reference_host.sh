#!/bin/sh
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends python3 wpewebkit-webdriver libwpewebkit-2.0-1 \
  ca-certificates fonts-dejavu-core fonts-liberation dbus libgl1-mesa-dri libegl-mesa0 \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good
dpkg-query -W 'libwpewebkit*' 'wpewebkit*' > /out/packages.txt
useradd --create-home --shell /bin/sh reference
chown reference /out
# Never override certificate validation or disable the WebKit sandbox.
runuser -u reference -- env WPE_PLATFORM=headless LIBGL_ALWAYS_SOFTWARE=1 \
  dbus-run-session -- python3 /work/scripts/wpe_reference.py /out

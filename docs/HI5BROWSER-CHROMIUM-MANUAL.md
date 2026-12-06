# Hi5Browser Chromium manual test kit — Linux x86_64 QEMU

Experimental, local-only. Genuine Chromium runs on your Linux PC; the Hi5OS guest receives screenshots and forwards bounded input. It is not a native Chromium installation. Do not use credentials, sensitive queries, downloads or production data. No production VPS, no shared remote proxy, no installation onto a physical disk.

## Requirements
Ubuntu 22.04/24.04 x86_64 desktop with graphical session, approximately 4 GB free RAM, Internet access and a user account with sudo for dependency installation. QEMU uses software emulation. Windows/VMware and iOS UTM are not qualified with this kit; a guest image alone cannot access Chromium. Extract to a path without spaces or commas.

Verify the kit and install dependencies from its extracted directory:

    sha256sum -c SHA256SUMS
    sudo apt-get update
    sudo apt-get install -y qemu-system-x86 qemu-system-gui ovmf python3-pil python3-venv
    /usr/bin/python3 -m venv --system-site-packages .venv
    .venv/bin/python -m pip install playwright==1.65.3
    .venv/bin/python -m playwright install --with-deps --only-shell chromium
    bash launch.sh

Never run the browser as root; sandbox startup failure is fatal (no insecure fallback).

## Manual qualification
Open Hi5Browser (F8 or desktop browser shortcut). Enter one approved address in its address bar (Ctrl+L, then Enter):
- https://www.google.com/
- https://www.google.com/search?q=bbc+news
- https://www.google.com/search?q=mountains&tbm=isch
- https://www.bbc.com/
- https://www.bbc.com/news

Click inside the visible webpage to focus. Google search field accepts printable keys, Backspace, Tab and Enter; other inputs are intentionally restricted. Click public links within allowed origins, use Page Down/Up to scroll. A normal Google traffic challenge is a BLOCKED result, not PASS. Do not attempt to circumvent it. Use Ctrl+L to navigate again to an approved address. Other arbitrary URLs still use the legacy path and are not enabled in restricted QEMU networking.

Report each: Google homepage, Google search input, results, image results, BBC homepage, BBC article links, Page Down/Up, responsiveness, screenshots, and any challenge/error. This package is a snapshot lab, not full browser release. Public manual click/keyboard extension needs real-user testing; automated tests cover the preserved public frame/scroll proof and offline direct input independently.

Close QEMU to stop the local worker; temporary guest data is removed. Evidence is under evidence/ (public screenshots and logs); no automatic upload. Existing data disks and production systems are untouched.

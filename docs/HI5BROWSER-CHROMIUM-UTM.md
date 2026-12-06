# Hi5Browser Chromium UTM client — experimental

The x86_64 UEFI guest now has a separate UTM transport option. It requires an active external renderer, not a Linux worker on the iPhone. Use UTM Emulated VLAN with an Intel E1000 network adapter and a working Internet connection. Keep existing data media; use a separate disposable test VM if possible. The boot image alone cannot render Chromium pages.

In Hi5Browser enter hi5:pair then Enter. Type the 32-character pairing code using the keyboard (the code is hidden) and Enter. This stores the code in RAM only. Authentication happens on the first approved navigation, not when entering the code. Use hi5:unpair to clear it; closing the browser or locking the account also clears it. Do not enter personal information or site credentials.

The fixed HTTPS origin is downloads.hi5central.com, path /hi5browser-lab/v1/. This endpoint is deliberately not deployed yet. It requires a disposable renderer, restricted outbound network, verified TLS reverse proxy, a single expiring session and memory headroom. Never expose the worker directly. No arbitrary URLs, account access, downloads or production data. The guest refuses unpaired requests; POST uses a bearer header, not URL or disk storage; redirects are prohibited.

Approved initial addresses: https://www.google.com/, https://www.google.com/search?q=bbc+news, https://www.google.com/search?q=mountains&tbm=isch, https://www.bbc.com/, https://www.bbc.com/news. Click, printable Google search input, PageUp/PageDown are restricted experimental operations. Challenges are recorded as blocked; do not bypass them.

Automated qualification covers guest boot and masked code entry/unpair and local mocked authorization/routing; actual Internet TLS, UTM timing and service deployment remain separate acceptance gates. No production service change is authorized by the build itself.

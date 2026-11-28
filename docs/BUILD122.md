# Build 122 — Live native browser click events

Build 121 fully green, with 32/128/256 MiB adaptive heap reservations and 7 MiB JavaScript allocation fixture. Retain proprietary Hi5WebCore and bounded QuickJS/Wasmi.

Retain a single active document JavaScript context, with bounded element click listeners, onclick, removeEventListener, click event object and Promise job drainage. Desktop click hit-testing dispatches to identified non-link/non-form elements; Ctrl+K activates the first identified button for keyboard access and deterministic guest tests. DOM text updates and appended text persist across repeated clicks; added nodes updated in place. Guest HTTP fixture requires two updates then zero updates on third click to demonstrate retained closure state. Existing JS tests remain.

Context discarded on navigation, document reparse, graphics reload, tab changes, lock, disabling automatic scripts, errors or cancellation. One context initially to bound aggregate memory and qualify lifecycle before multi-tab eviction. Scripts remain opt-in, fuel and memory budgets unchanged. No arbitrary HTML injection, timers, fetch, cookies, full DOM/CSS events or network credentials. Not full modern website compatibility. No production changes.

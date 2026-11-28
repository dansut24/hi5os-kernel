# Build 119 — Native CSS cascade and flex direction

Build 118 VM qualification fully green; optional Servo comparison skipped as designed. This build retains proprietary Hi5WebCore and the existing QuickJS/Wasmi adapter.

Changes: track declaration presence independently of zero values, cascade author normal/inline normal/author important/inline important, stable specificity ordering; explicit resets for padding, margin, background, width/max-width, display, clipping, position, list style, gap and grid tracks within supported subset. Flex row/column direction is independent of declaration order; inline-flex/grid recognised. Prevent unintended max-width and auto-margin inheritance. Boot renderer self-tests add important priority, explicit reset and flex direction coverage; previous grid/media/link tests retained.

Limitations: supported declaration subset only, simplified text sizing and layout, no general Flexbox sizing/alignment/positioning algorithm, no complete CSS parser or WPT compliance. No new JavaScript API or native renderer isolation. Next: bounded live DOM events and per-tab script state, then origin-scoped networking/storage. No production changes.

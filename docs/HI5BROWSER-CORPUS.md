# Hi5Browser site corpus (programme milestone M1)

Baseline: Build 52 / NT49 (`001600e`). Measurement before optimisation:
no browser performance or compatibility claim without corpus evidence.

`scripts/public_corpus.py` generalises `scripts/public_web.py`
(BBC/Google only) into a parameterised corpus run. Per site it boots the
guest, navigates by QMP keystrokes, timestamps serial phase markers on
the host (kernel ready, TLS verified, HTTP status, page rendered, images
loaded, JS modules), captures a screenshot, and writes
`dist/corpus/results.json` plus per-site serial logs.

Verdicts: `rendered`, `interstitial`, `js_failed`, `download_failed`,
`empty_document`, `timeout`, `incomplete`, `harness_error`. A rendered
verdict requires TLS verification and page paint with no failure,
interstitial or empty-document marker; visual layout still requires
screenshot inspection. Challenge responses are recorded, never bypassed.
No proxy, cookies or credentials.

Corpus v1 (stable for comparability; add sites, do not swap): BBC,
Wikipedia, GOV.UK, Hacker News, GitHub, MDN, Stack Overflow, example.com.

Run after a normal image build:

    python3 scripts/public_corpus.py --ram 2048
    python3 scripts/public_corpus.py --only bbc,wikipedia

Exit status is non-zero unless every selected site renders, so CI can
promote the corpus from diagnostic to required gate once the baseline is
known. Host logic tests: `python3 -m unittest discover -s scripts -p
'test_public_corpus.py'`.

Next: publish the first corpus baseline table, then M2 (async network
broker) is judged against it on the same profile.

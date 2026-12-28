#!/usr/bin/env python3
"""Host tests for the corpus harness verdict/metric logic (no VM needed)."""
import unittest

import public_corpus as corpus


class ClassifyTests(unittest.TestCase):
    def test_rendered_requires_tls_and_paint(self):
        log = b"TLS_VERIFIED\r\nBROWSER_PAGE_RENDERED\r\n"
        self.assertEqual(corpus.classify(log, False), "rendered")

    def test_interstitial_is_not_rendered(self):
        log = b"TLS_VERIFIED BROWSER_PAGE_RENDERED WEB_CORE_JS_REQUIRED"
        self.assertEqual(corpus.classify(log, False), "interstitial")

    def test_js_failure_wins_over_render(self):
        log = b"TLS_VERIFIED BROWSER_PAGE_RENDERED WEB_CORE_JS_FAILED"
        self.assertEqual(corpus.classify(log, False), "js_failed")

    def test_download_failure(self):
        self.assertEqual(
            corpus.classify(b"HTTP_DOWNLOAD_FAILED", False),
            "download_failed")

    def test_empty_document(self):
        log = b"TLS_VERIFIED BROWSER_PAGE_RENDERED WEB_CORE_EMPTY_DOCUMENT"
        self.assertEqual(corpus.classify(log, False), "empty_document")

    def test_timeout_and_incomplete(self):
        self.assertEqual(corpus.classify(b"", True), "timeout")
        self.assertEqual(corpus.classify(b"", False), "incomplete")


class MetricTests(unittest.TestCase):
    def test_hex_metrics_last_and_max(self):
        log = (b"HTTP_STATUS=0x00000000000000c8\r\n"
               b"BROWSER_IMAGES_LOADED=0x0000000000000003\r\n"
               b"BROWSER_IMAGES_LOADED=0x000000000000000a\r\n"
               b"WEB_CORE_JS_MODULE_ERRORS=0x0000000000000000\r\n")
        metrics = corpus.extract_metrics(log)
        self.assertEqual(metrics["http_status"], 200)
        self.assertEqual(metrics["browser_images_loaded"], 10)
        self.assertEqual(metrics["browser_images_loaded_max"], 10)
        self.assertEqual(metrics["web_core_js_module_errors"], 0)

    def test_no_metrics(self):
        metrics = corpus.extract_metrics(b"nothing")
        self.assertEqual(metrics["http_conn_pooled_count"], 0)
        self.assertEqual(metrics["tls_verified_count"], 0)
        self.assertEqual(metrics["fetch_timings"]["fetches"], [])
        self.assertEqual(metrics["fetch_timings"]["totals_ticks"]["total"], 0)


def fetch_log(seq, dns, tcp, tls, ttfb, download, total, reused=0):
    fields = [("FETCH_SEQ", seq), ("FETCH_SECURE", 1),
              ("FETCH_DNS_TICKS", dns), ("FETCH_DNS_CACHE_HIT", 0),
              ("FETCH_ARP_TICKS", 1), ("FETCH_TCP_TICKS", tcp),
              ("FETCH_TLS_TICKS", tls), ("FETCH_REUSED", reused),
              ("FETCH_TTFB_TICKS", ttfb),
              ("FETCH_DOWNLOAD_TICKS", download),
              ("FETCH_DECODE_TICKS", 2), ("FETCH_WIRE_BYTES", 1000),
              ("FETCH_BODY_BYTES", 4000), ("FETCH_TOTAL_TICKS", total)]
    return b"".join(b"H5K: %s=0x%016x\r\n" % (k.encode(), v)
                    for k, v in fields)


class FetchTimingTests(unittest.TestCase):
    def test_grouping_and_totals(self):
        log = (b"H5K: FETCH_DNS_TICKS=0x0000000000000063\r\n"  # stray RMM
               + fetch_log(1, 5, 3, 40, 10, 20, 80)
               + fetch_log(2, 0, 0, 0, 2, 5, 8, reused=1))
        timings = corpus.extract_fetch_timings(log)
        self.assertEqual(len(timings["fetches"]), 2)
        self.assertEqual(timings["fetches"][1]["reused"], 1)
        self.assertEqual(timings["totals_ticks"]["dns"], 5)
        self.assertEqual(timings["totals_ticks"]["tls"], 40)
        self.assertEqual(timings["totals_ticks"]["total"], 88)
        self.assertEqual(timings["totals_ms"]["total"], 880)
        self.assertEqual(timings["totals_ticks"]["wire_bytes"], 2000)
        self.assertEqual(timings["totals_ticks"]["reused"], 1)

    def test_incomplete_block_ignored(self):
        log = fetch_log(1, 5, 3, 40, 10, 20, 80)
        log += b"H5K: FETCH_SEQ=0x0000000000000002\r\n"
        log += b"H5K: FETCH_TLS_TICKS=0x0000000000000009\r\n"
        timings = corpus.extract_fetch_timings(log)
        self.assertEqual(len(timings["fetches"]), 1)


class KeymapTests(unittest.TestCase):
    def test_url_characters(self):
        url = "https://en.wikipedia.org/wiki/Main_Page"
        keys = [corpus.key_for(ch) for ch in url]
        self.assertIn("shift-semicolon", keys)
        self.assertIn("slash", keys)
        self.assertIn("shift-minus", keys)
        self.assertTrue(all(keys))


class CorpusTests(unittest.TestCase):
    def test_corpus_names_unique_and_https(self):
        names = [s["name"] for s in corpus.CORPUS]
        self.assertEqual(len(names), len(set(names)))
        self.assertTrue(all(s["url"].startswith("https://")
                            for s in corpus.CORPUS))


if __name__ == "__main__":
    unittest.main()

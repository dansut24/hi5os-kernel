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
        self.assertEqual(corpus.extract_metrics(b"nothing"),
                         {"http_conn_pooled_count": 0, "http_conn_reused_count": 0,
                          "http_conn_stale_retry_count": 0, "tls_verified_count": 0})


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

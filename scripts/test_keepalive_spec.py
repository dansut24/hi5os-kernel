#!/usr/bin/env python3
"""Host tests for the M2a keep-alive framing specification."""
import unittest

from keepalive_spec import FramingError, parse_response

OK = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello"
NEXT = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok"


class KeepAliveSpecTests(unittest.TestCase):
    def test_length_response_reusable(self):
        status, _, body, consumed, reusable = parse_response(OK)
        self.assertEqual((status, body, consumed, reusable),
                         (200, b"hello", len(OK), True))

    def test_coalesced_next_response_not_consumed(self):
        # The case http::complete currently rejects as trailing bytes.
        _, _, body, consumed, reusable = parse_response(OK + NEXT)
        self.assertEqual(body, b"hello")
        self.assertEqual(consumed, len(OK))
        self.assertTrue(reusable)
        _, _, body2, _, _ = parse_response((OK + NEXT)[consumed:])
        self.assertEqual(body2, b"ok")

    def test_connection_close_not_reusable(self):
        raw = (b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n"
               b"Connection: close\r\n\r\nhello")
        self.assertFalse(parse_response(raw)[4])

    def test_http10_needs_explicit_keep_alive(self):
        raw = b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\n\r\nhello"
        self.assertFalse(parse_response(raw)[4])
        raw = (b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\n"
               b"Connection: keep-alive\r\n\r\nhello")
        self.assertTrue(parse_response(raw)[4])

    def test_chunked_with_trailers_and_next_response(self):
        raw = (b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"
               b"5\r\nhello\r\n0\r\nX-Trailer: 1\r\n\r\n") + NEXT
        _, _, body, consumed, reusable = parse_response(raw)
        self.assertEqual(body, b"hello")
        self.assertTrue(reusable)
        self.assertEqual(raw[consumed:], NEXT)

    def test_incomplete_needs_more_bytes(self):
        self.assertIsNone(parse_response(OK[:20]))
        self.assertIsNone(parse_response(OK[:-2]))
        with self.assertRaises(FramingError):
            parse_response(OK[:-2], fin=True)

    def test_close_delimited_never_reusable(self):
        raw = b"HTTP/1.1 200 OK\r\n\r\nhello"
        self.assertIsNone(parse_response(raw))
        _, _, body, _, reusable = parse_response(raw, fin=True)
        self.assertEqual(body, b"hello")
        self.assertFalse(reusable)

    def test_ambiguous_framing_fails_closed(self):
        dup = (b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n"
               b"Content-Length: 5\r\n\r\nhello")
        with self.assertRaises(FramingError):
            parse_response(dup)
        both = (b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n"
                b"Transfer-Encoding: chunked\r\n\r\n0\r\n\r\n")
        with self.assertRaises(FramingError):
            parse_response(both)
        gzip = (b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n"
                b"Content-Encoding: gzip\r\n\r\nhello")
        with self.assertRaises(FramingError):
            parse_response(gzip)

    def test_no_content(self):
        raw = b"HTTP/1.1 204 No Content\r\n\r\n" + NEXT
        status, _, body, consumed, reusable = parse_response(raw)
        self.assertEqual((status, body, reusable), (204, b"", True))
        self.assertEqual(raw[consumed:], NEXT)


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""Reference spec for M2a keep-alive response framing.

Mirrors the semantics src/http.rs must gain for connection reuse:
parse exactly one response from a buffer that may already contain the
next response (coalesced TCP segment), report bytes consumed, and say
whether the connection may be reused. Fail closed: any framing
ambiguity means not reusable, never guess a boundary.

Current guest code (http::complete) rejects trailing bytes, which is
correct for one-request-per-connection and wrong for keep-alive; this
module is the testable specification for its replacement. Host-only.
"""
MAX_BODY = 4 * 1024 * 1024
HEADER_LIMIT = 16 * 1024


class FramingError(ValueError):
    pass


def parse_response(buf, fin=False):
    """Return (status, headers, body, consumed, reusable) or None if
    more bytes are needed. Raise FramingError on ambiguity."""
    end = buf.find(b"\r\n\r\n")
    if end < 0:
        if len(buf) > HEADER_LIMIT:
            raise FramingError("HTTP header too large")
        if fin:
            raise FramingError("Incomplete HTTP header")
        return None
    if end > HEADER_LIMIT:
        raise FramingError("HTTP header too large")
    lines = buf[:end].split(b"\r\n")
    status_line = lines[0]
    if not (status_line.startswith(b"HTTP/1.0 ")
            or status_line.startswith(b"HTTP/1.1 ")):
        raise FramingError("Invalid HTTP status")
    try:
        status = int(status_line[9:12])
    except ValueError:
        raise FramingError("Invalid HTTP status")
    if not 100 <= status < 600 or status < 200 or status == 304:
        raise FramingError("Unsupported HTTP status")

    headers = {}
    for line in lines[1:]:
        if b":" not in line:
            raise FramingError("Invalid HTTP header")
        key, value = line.split(b":", 1)
        key = key.strip().lower()
        value = value.strip()
        if key in headers:
            raise FramingError("Duplicate header: " + key.decode())
        headers[key] = value

    if headers.get(b"content-encoding", b"identity").lower() != b"identity":
        raise FramingError("Compressed response unsupported")
    connection_close = headers.get(b"connection", b"").lower() == b"close"
    http10 = status_line.startswith(b"HTTP/1.0 ")
    keep_alive = headers.get(b"connection", b"").lower() == b"keep-alive"
    reusable = not connection_close and (keep_alive or not http10)

    start = end + 4
    if status == 204:
        return status, headers, b"", start, reusable

    chunked = headers.get(b"transfer-encoding", b"").lower() == b"chunked"
    if b"transfer-encoding" in headers and not chunked:
        raise FramingError("Unsupported transfer encoding")
    length = None
    if b"content-length" in headers:
        try:
            length = int(headers[b"content-length"])
        except ValueError:
            raise FramingError("Invalid length")
        if length < 0 or length > MAX_BODY:
            raise FramingError("Invalid length or over 4 MiB")
    if chunked and length is not None:
        raise FramingError("Conflicting HTTP body framing")

    if chunked:
        body, consumed = _parse_chunks(buf, start, fin)
        if body is None:
            return None
        return status, headers, body, consumed, reusable
    if length is not None:
        if len(buf) - start < length:
            if fin:
                raise FramingError("Incomplete HTTP body")
            return None
        return (status, headers, buf[start:start + length],
                start + length, reusable)
    # Close-delimited: reusable never, complete only at FIN.
    if not fin:
        return None
    body = buf[start:]
    if len(body) > MAX_BODY:
        raise FramingError("Body exceeds 4 MiB")
    return status, headers, body, len(buf), False


def _parse_chunks(buf, pos, fin):
    body = bytearray()
    while True:
        eol = buf.find(b"\r\n", pos)
        if eol < 0:
            if len(buf) - pos > 128:
                raise FramingError("Chunk header too long")
            if fin:
                raise FramingError("Incomplete chunked body")
            return None, None
        size_field = buf[pos:eol].split(b";", 1)[0]
        try:
            size = int(size_field, 16)
        except ValueError:
            raise FramingError("Invalid chunk size")
        pos = eol + 2
        if size == 0:
            # Trailers until empty line; bytes after belong to the
            # next response and are reported via consumed.
            while True:
                eol = buf.find(b"\r\n", pos)
                if eol < 0:
                    if fin:
                        raise FramingError("Incomplete chunked body")
                    return None, None
                if eol == pos:
                    return bytes(body), pos + 2
                if b":" not in buf[pos:eol]:
                    raise FramingError("Invalid chunk trailer")
                pos = eol + 2
        if len(body) + size > MAX_BODY:
            raise FramingError("Body exceeds 4 MiB")
        if len(buf) < pos + size + 2:
            if fin:
                raise FramingError("Incomplete chunked body")
            return None, None
        if buf[pos + size:pos + size + 2] != b"\r\n":
            raise FramingError("Invalid chunk terminator")
        body += buf[pos:pos + size]
        pos += size + 2

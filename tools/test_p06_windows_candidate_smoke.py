"""Negative tests for the opt-in candidate-only archive qualification tool.

The download tests use stand-in openers; nothing here touches the network.
"""

import contextlib
import hashlib
import http.client
import io
from pathlib import Path
import ssl
import stat
import tempfile
import unittest
import urllib.error
import urllib.request
import zipfile

from p06_windows_candidate_smoke import (
    CandidateRejected,
    DOWNLOAD_BUDGET_SECONDS,
    DOWNLOAD_STALL_SECONDS,
    HttpsRedirectsOnly,
    selected_members,
    validate_archive_path,
    verified_download,
    verified_extract,
)


BODY = b"reviewed bytes of a pinned file"
BODY_SHA256 = hashlib.sha256(BODY).hexdigest()
URL = "https://example.org/releases/pinned.bin?token=not-for-the-log"


class Socket:
    """The one method `http.client.HTTPResponse` asks of a socket."""

    def __init__(self, data: bytes):
        self.data = data

    def makefile(self, _mode):
        return io.BytesIO(self.data)


def answered(body: bytes, declared: int | None = None) -> http.client.HTTPResponse:
    """A real 200 response declaring `declared` bytes and then closing after `body`."""
    declared = len(body) if declared is None else declared
    head = f"HTTP/1.1 200 OK\r\nContent-Length: {declared}\r\n\r\n".encode()
    response = http.client.HTTPResponse(Socket(head + body))
    response.begin()
    response.url = URL
    return response


class Stalls:
    """A response that gives its first bytes and then times out."""

    headers: dict[str, str] = {}

    def __init__(self):
        self.given = False

    def __enter__(self):
        return self

    def __exit__(self, *_):
        return False

    def geturl(self):
        return URL

    def read1(self, _size):
        if self.given:
            raise TimeoutError("The read operation timed out")
        self.given = True
        return BODY[:5]


def status(code: int) -> urllib.error.HTTPError:
    return urllib.error.HTTPError(URL, code, "stand-in", {}, None)


class Opener:
    """Answers each try with the next outcome: a response, or an error to raise."""

    def __init__(self, *outcomes):
        self.outcomes = list(outcomes)
        self.tries = 0
        self.timeouts: list[float] = []

    def open(self, request, timeout):
        self.tries += 1
        self.timeouts.append(timeout)
        outcome = self.outcomes.pop(0)
        if isinstance(outcome, Exception):
            raise outcome
        return outcome


class DownloadTests(unittest.TestCase):
    def fetch(self, *outcomes, clock=lambda: 0.0):
        """One download against the stand-in: (the error or None, the opener, the log, the waits, the file)."""
        opener = Opener(*outcomes)
        waits: list[float] = []
        log = io.StringIO()
        error = None
        with tempfile.TemporaryDirectory() as temporary:
            destination = Path(temporary) / "pinned.bin"
            with contextlib.redirect_stderr(log):
                try:
                    verified_download(URL, destination, len(BODY), BODY_SHA256,
                                      opener=opener, sleep=waits.append, clock=clock)
                except CandidateRejected as rejected:
                    error = str(rejected)
            content = destination.read_bytes() if destination.exists() else None
        return error, opener, log.getvalue(), waits, content

    def test_a_stall_then_success(self):
        for stalled in (Stalls(), TimeoutError("timed out"), urllib.error.URLError(TimeoutError("timed out"))):
            with self.subTest(stalled=type(stalled).__name__):
                error, opener, log, waits, content = self.fetch(stalled, answered(BODY))
                self.assertIsNone(error)
                self.assertEqual(content, BODY, "the second try started with an empty file")
                self.assertEqual(waits, [10])
                self.assertEqual(opener.timeouts, [DOWNLOAD_STALL_SECONDS] * 2)
                self.assertIn("download retry: pinned.bin: the connection timed out; try 1 of 3 failed", log)
                self.assertNotIn("token", log)

    def test_a_server_error_or_a_lost_connection_then_success(self):
        for failure, reason in (
            (status(504), "HTTP 504"),
            (status(500), "HTTP 500"),
            (urllib.error.URLError(ConnectionRefusedError()), "ConnectionRefusedError"),
            (http.client.RemoteDisconnected("closed"), "RemoteDisconnected"),
        ):
            with self.subTest(reason=reason):
                error, opener, log, _, content = self.fetch(failure, answered(BODY))
                self.assertIsNone(error)
                self.assertEqual((content, opener.tries), (BODY, 2))
                self.assertIn(reason, log)

    def test_an_early_end_then_success(self):
        error, opener, log, _, content = self.fetch(answered(BODY[:7], declared=len(BODY)), answered(BODY))
        self.assertIsNone(error)
        self.assertEqual((content, opener.tries), (BODY, 2))
        self.assertIn(f"ended early, at 7 of {len(BODY)} bytes", log)

    def test_every_try_failing_fails_clearly_and_keeps_no_file(self):
        error, opener, log, waits, content = self.fetch(status(504), Stalls(), answered(BODY[:7], declared=len(BODY)))
        self.assertIn("HTTPS transfer failed: pinned.bin: the download ended early", error)
        self.assertIn("try 3 of 3", error)
        self.assertEqual((content, opener.tries, waits), (None, 3, [10, 30]))
        self.assertEqual(log.count("download retry:"), 2)
        self.assertNotIn("token", log + error)

    def test_bytes_that_are_wrong_fail_at_once(self):
        wrong = BODY[:-1] + b"?"
        unsized = answered(BODY + b"more")
        del unsized.headers["Content-Length"]
        unsized.length = None
        for response, reason in (
            (answered(wrong), "SHA-256 mismatch"),
            (unsized, "exceeds reviewed size"),
            (answered(BODY + b"more"), "unexpected Content-Length"),
        ):
            with self.subTest(reason=reason):
                error, opener, log, waits, content = self.fetch(response)
                self.assertIn(reason, error)
                self.assertEqual((content, opener.tries, waits, log), (None, 1, [], ""))

    def test_a_refusal_or_a_bad_certificate_is_not_tried_again(self):
        for failure, reason in (
            (status(404), "HTTP 404"),
            (status(403), "HTTP 403"),
            (status(429), "HTTP 429"),
            (urllib.error.URLError(ssl.SSLCertVerificationError("expired")), "certificate"),
        ):
            with self.subTest(reason=reason):
                error, opener, log, _, content = self.fetch(failure)
                self.assertIn(reason, error)
                self.assertEqual((content, opener.tries, log), (None, 1, ""))

    def test_all_tries_of_a_file_share_one_budget(self):
        # The clock is read once for the deadline and once before a wait: here the
        # first try used up all but five seconds, so no ten-second wait follows.
        times = iter([0.0, DOWNLOAD_BUDGET_SECONDS - 5.0])
        error, opener, _, waits, _ = self.fetch(status(504), clock=lambda: next(times))
        self.assertIn("try 1 of 3", error)
        self.assertEqual((opener.tries, waits), (1, []))
        # A try still running at the deadline is stopped there.
        times = iter([0.0, DOWNLOAD_BUDGET_SECONDS + 1.0])
        error, opener, _, _, content = self.fetch(answered(BODY), clock=lambda: next(times))
        self.assertIn("not finished within", error)
        self.assertEqual((content, opener.tries), (None, 1))

    def test_a_file_that_was_already_there_is_left_alone(self):
        with tempfile.TemporaryDirectory() as temporary:
            destination = Path(temporary) / "pinned.bin"
            destination.write_bytes(b"not ours")
            with self.assertRaises(FileExistsError):
                verified_download(URL, destination, len(BODY), BODY_SHA256, opener=Opener(answered(BODY)))
            self.assertEqual(destination.read_bytes(), b"not ours")


def archive_with_entries(entries: list[tuple[str, bytes, int]]) -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as archive:
        for name, payload, file_type in entries:
            info = zipfile.ZipInfo(name)
            info.create_system = 3
            info.external_attr = (file_type | 0o644) << 16
            archive.writestr(info, payload)
    return buffer.getvalue()


class CandidateArchiveTests(unittest.TestCase):
    def test_rejects_ambiguous_paths(self):
        for name in ("../escape", "/absolute", "C:/drive", "a\\b", "a/./b", "a/../b"):
            with self.subTest(name=name), self.assertRaises(CandidateRejected):
                validate_archive_path(name)

    def test_rejects_duplicate_casefolded_entry(self):
        data = archive_with_entries([
            ("Release/tool.exe", b"good", stat.S_IFREG),
            ("release/TOOL.exe", b"evil", stat.S_IFREG),
        ])
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            with self.assertRaisesRegex(CandidateRejected, "duplicate"):
                selected_members(archive, "none", {"tool.exe": (4, "unused")})

    def test_rejects_symlink_even_if_not_selected(self):
        data = archive_with_entries([
            ("Release/tool.exe", b"good", stat.S_IFREG),
            ("Release/link", b"target", stat.S_IFLNK),
        ])
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            with self.assertRaisesRegex(CandidateRejected, "special"):
                selected_members(archive, "none", {"tool.exe": (4, "unused")})

    def test_rejects_missing_and_oversized_selected_file(self):
        data = archive_with_entries([("Release/tool.exe", b"good", stat.S_IFREG)])
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            with self.assertRaisesRegex(CandidateRejected, "missing"):
                selected_members(archive, "none", {"missing.exe": (4, "unused")})
            with self.assertRaisesRegex(CandidateRejected, "size"):
                selected_members(archive, "none", {"tool.exe": (3, "unused")})

    def test_extracts_only_reviewed_hash_and_rejects_mismatch(self):
        data = archive_with_entries([
            ("Release/tool.exe", b"good", stat.S_IFREG),
            ("Release/unrelated.exe", b"unrelated", stat.S_IFREG),
        ])
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive_path = root / "candidate.zip"
            archive_path.write_bytes(data)
            expected = {"tool.exe": (4, hashlib.sha256(b"good").hexdigest())}
            verified_extract(archive_path, root / "accepted", "none", expected)
            self.assertEqual((root / "accepted/tool.exe").read_bytes(), b"good")
            self.assertFalse((root / "accepted/unrelated.exe").exists())
            with self.assertRaisesRegex(CandidateRejected, "integrity"):
                verified_extract(archive_path, root / "rejected", "none",
                                 {"tool.exe": (4, hashlib.sha256(b"evil").hexdigest())})

    def test_https_redirect_rejects_downgrade_or_credentials(self):
        handler = HttpsRedirectsOnly()
        request = urllib.request.Request("https://example.org")
        for url in ("http://example.org/file", "https://user:pass@example.org/file"):
            with self.subTest(url=url), self.assertRaises(CandidateRejected):
                handler.redirect_request(request, None, 302, "Found", {}, url)


if __name__ == "__main__":
    unittest.main()

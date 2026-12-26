"""The online-video component review parses sums strictly and fails closed."""

from __future__ import annotations

import contextlib
import hashlib
import io
from pathlib import Path
import stat
import tarfile
import tempfile
import unittest
from unittest import mock
import urllib.error
import zipfile

import online_video_component_review as review
import p06_windows_candidate_smoke as p06
from p06_windows_candidate_smoke import CandidateRejected


DIGEST = "57fb976d662123be366065e364f0f4a8924007c2988c7b1ca3b309201333cc7a"


class PhraseCheckTests(unittest.TestCase):
    def test_phrases_come_from_the_table_with_their_escapes_read(self) -> None:
        source = (
            'pub const YTDLP_PHRASES: [(SourceFetchReason, &[&str]); 2] = [\n'
            '    (SourceFetchReason::Drm, &["DRM protected"]),\n'
            '    (SourceFetchReason::BotCheck, &["you\\u{2019}re not a bot"]),\n'
            '];\n'
            'const OTHER: &str = "not a phrase";\n'
        )
        self.assertEqual(review.reviewed_phrases(source),
                         ["DRM protected", "you\u2019re not a bot"])

    def test_both_lists_are_read_and_comments_are_not_phrases(self) -> None:
        source = (
            'pub const SITE_PHRASES: [(SourceFetchReason, &[&str]); 1] = [\n'
            '    // From the "site" itself.\n'
            '    (SourceFetchReason::Drm, &["a site phrase"]),\n'
            '];\n'
        )
        self.assertEqual(review.reviewed_phrases(source, "SITE_PHRASES"), ["a site phrase"])

    def test_the_lists_are_held_to_their_rules(self) -> None:
        self.assertFalse(any(review.phrase_failures(["ours"], ["theirs"], "ours").values()))
        failures = review.phrase_failures(["gone", "both"], ["both", "here"], "here")
        self.assertEqual(failures["phrases"], ["gone", "both"])
        self.assertEqual(failures["in_both_lists"], ["both"])
        self.assertEqual(failures["site_phrases_in_source"], ["here"])

    def test_a_phrase_counts_in_code_and_not_in_a_comment(self) -> None:
        comment = "x = 1  # unlike \"you're not a bot\":\ny = '#kept'\n"
        self.assertEqual(review.without_comments(comment), "x = 1  \ny = '#kept'\n")
        phrase = ["you're not a bot"]
        for source, in_code in ((comment, False), ("raise_it(\"you're not a bot\")\n", True)):
            code = review.without_comments(source)
            as_site = review.phrase_failures([], phrase, code)
            self.assertEqual(as_site["site_phrases_in_source"], phrase if in_code else [])
            as_checked = review.phrase_failures(phrase, [], code)
            self.assertEqual(as_checked["phrases"], [] if in_code else phrase)

    def test_a_form_feed_does_not_shift_the_blanked_line(self) -> None:
        source = "\f\nx = 'kept'\ny = 1  # gone\n"
        self.assertEqual(review.without_comments(source), "\f\nx = 'kept'\ny = 1  \n")

    def test_a_string_with_a_trailing_comment_keeps_the_string(self) -> None:
        self.assertEqual(review.without_comments("x = 'not a bot'  # not a bot\n"),
                         "x = 'not a bot'  \n")

    def test_a_file_that_cannot_be_read_as_python_is_checked_whole(self) -> None:
        broken = "x = (  # not a bot\n"
        self.assertEqual(review.without_comments(broken), broken)

    def test_the_real_lists_hold_six_site_phrases(self) -> None:
        refusals = review.REFUSAL_SOURCE.read_text(encoding="utf-8")
        self.assertEqual(len(review.reviewed_phrases(refusals, "SITE_PHRASES")), 6)

    def test_origins_are_bounded_and_name_the_line(self) -> None:
        origins = review.fragment_origins({"a.py": "x\nnot a bot here\n"}, ("not a bot", "none"))
        self.assertEqual(origins, {"not a bot": ["a.py:2: not a bot here"], "none": []})

    def test_the_real_table_and_flags_are_read(self) -> None:
        phrases = review.reviewed_phrases(review.REFUSAL_SOURCE.read_text(encoding="utf-8"))
        flags = review.reviewed_flags(review.ACQUISITION_SOURCE.read_text(encoding="utf-8"))
        site = review.reviewed_phrases(review.REFUSAL_SOURCE.read_text(encoding="utf-8"),
                                       "SITE_PHRASES")
        self.assertIn("Sign in to confirm you\u2019re not a bot", site)
        self.assertIn("407 Proxy Authentication Required", site)
        self.assertIn("HTTP Error 403", phrases)
        for flag in ("--ignore-config", "--no-js-runtimes", "--match-filters", "--simulate"):
            self.assertIn(flag, flags)

    def test_the_probe_video_has_the_streams_the_selection_names(self) -> None:
        info = review.probe_info(8443, "/audio.m4a")
        self.assertEqual([item["format_id"] for item in info["formats"]], ["137", "140"])
        self.assertTrue(review.PROBE_BODY[4:8] == b"ftyp")
        self.assertTrue(all(item["url"].startswith("https://127.0.0.1:8443/")
                            for item in info["formats"]))

    def test_one_check_failing_does_not_hide_the_other(self) -> None:
        def failing(text: str) -> dict:
            raise CandidateRejected(text)

        with self.assertRaisesRegex(CandidateRejected, "first; second"):
            review.all_checks(lambda: failing("first"), lambda: failing("second"))
        self.assertEqual(review.all_checks(lambda: {"a": 1}, lambda: {"b": 2}),
                         [{"a": 1}, {"b": 2}])

    def test_a_planted_configuration_is_where_ytdlp_would_look(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary)
            review.plant_configuration(folder, folder / "marker")
            self.assertTrue((folder / "yt-dlp.conf").is_file())
            self.assertTrue(next((folder / "yt-dlp-plugins").rglob("planted.py")).is_file())

    def test_a_missing_phrase_is_named(self) -> None:
        self.assertEqual(review.missing_from(["a", "b"], "only a here"), ["b"])

    def test_the_source_archive_is_read_in_place(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary)
            (folder / "extractor.py").write_text("Private video", encoding="utf-8")
            (folder / "ignored.bin").write_text("ignored", encoding="utf-8")
            archive = folder / "source.tar.gz"
            with tarfile.open(archive, "w:gz") as tar:
                tar.add(folder / "extractor.py", arcname="yt-dlp/yt_dlp/extractor.py")
                tar.add(folder / "ignored.bin", arcname="yt-dlp/ignored.bin")
            files = review.source_archive_files(archive)
        self.assertEqual(files, {"yt-dlp/yt_dlp/extractor.py": "Private video"})


class SumsTests(unittest.TestCase):
    def test_reads_names_and_digests(self) -> None:
        sums = review.parse_sums(f"{DIGEST}  yt-dlp_linux\n{'0' * 64}  *yt-dlp.exe\n\n")
        self.assertEqual(sums, {"yt-dlp_linux": DIGEST, "yt-dlp.exe": "0" * 64})

    def test_refuses_malformed_duplicate_and_path_lines(self) -> None:
        for text in (
            f"{DIGEST} yt-dlp_linux",
            f"{DIGEST.upper()}  yt-dlp_linux",
            f"{DIGEST[:-1]}  yt-dlp_linux",
            f"{DIGEST}  ",
            f"{DIGEST}  dir/yt-dlp_linux",
            f"{DIGEST}  yt-dlp_linux\n{'0' * 64}  yt-dlp_linux",
        ):
            with self.subTest(text=text), self.assertRaises(CandidateRejected):
                review.parse_sums(text)

    def test_every_system_has_its_own_well_formed_pins(self) -> None:
        self.assertEqual(set(review.TARGETS), {"linux", "win32", "darwin"})
        digests = [digest for target in review.TARGETS.values() for digest in (
            target.yt_dlp_sha256, target.folder_zip[2], target.deno_zip_sha256,
            target.deno_zip_sum[1], target.deno_inner_sum[1])]
        self.assertEqual(len(set(digests)), 15)
        for digest in digests:
            self.assertRegex(digest, r"\A[0-9a-f]{64}\Z")
        self.assertEqual(review.TARGETS["linux"].yt_dlp_sha256, DIGEST)
        self.assertEqual(review.TARGETS["win32"].deno_entry, "deno.exe")
        self.assertEqual(review.TARGETS["darwin"].deno_entry, "deno")

    def test_reads_both_forms_of_denos_published_digest(self) -> None:
        self.assertEqual(review.deno_published_digest(f"{DIGEST}  deno\n", "deno"), DIGEST)
        listed = ("\r\nAlgorithm : SHA256\r\n"
                  f"Hash      : {DIGEST.upper()}\r\n"
                  "Path      : D:\\a\\deno\\deno.exe\r\n\r\n")
        self.assertEqual(review.deno_published_digest(listed, "deno.exe"), DIGEST)

    def test_refuses_a_published_digest_of_another_file_or_kind(self) -> None:
        listed = f"Algorithm : SHA256\nHash : {DIGEST}\nPath : D:\\a\\deno.exe\n"
        for text, name in ((listed, "other.exe"),
                           (listed.replace("SHA256", "SHA1"), "deno.exe"),
                           (listed.replace(DIGEST, DIGEST[:-1]), "deno.exe"),
                           (f"{DIGEST}  other\n", "deno")):
            with self.subTest(name=name), self.assertRaises(CandidateRejected):
                review.deno_published_digest(text, name)


class StartMeasurementTests(unittest.TestCase):
    def test_the_environment_holds_private_folders_and_fixed_switches_only(self) -> None:
        names = {"TMPDIR", "TEMP", "TMP", "HOME", "YTDLP_NO_PLUGINS", "DENO_NO_UPDATE_CHECK",
                 "NO_COLOR"}
        with mock.patch.dict("os.environ", {"SystemRoot": "C:\\Windows", "SECRET": "x"}):
            with mock.patch.object(review.sys, "platform", "linux"):
                self.assertEqual(set(review.tool_environment(Path("t"))), names)
            with mock.patch.object(review.sys, "platform", "win32"):
                self.assertEqual(set(review.tool_environment(Path("t"))), names | {"SystemRoot"})

    def test_a_folder_is_counted_with_its_subfolders(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary)
            (folder / "inner").mkdir()
            (folder / "one").write_bytes(b"123")
            (folder / "inner" / "two").write_bytes(b"45")
            self.assertEqual(review.folder_contents(folder), (2, 5))

    def test_what_a_start_leaves_is_reported(self) -> None:
        def start(_: Path, temporary: Path) -> float:
            temporary.mkdir(parents=True)
            if temporary.name == "start-3":
                (temporary / "left").write_bytes(b"x")
            return 1.0

        nothing = {"files": 0, "bytes": 0}
        with tempfile.TemporaryDirectory() as temporary, \
                mock.patch.object(review, "timed_start", start), \
                mock.patch.object(review, "unpacked_at_peak", lambda *_: nothing), \
                mock.patch.object(review, "left_after_stop", lambda *_: nothing), \
                mock.patch.object(review.time, "sleep", lambda _: None):
            result = review.measure_starts(Path("yt-dlp"), Path(temporary))
        self.assertEqual(result["left_after_exit"],
                         [{"start": 3, "files": 1, "still_there_after_3_s": True}])
        self.assertEqual(result["later_seconds"]["count"], review.START_COUNT)

    def test_a_missing_system_tool_is_recorded_not_raised(self) -> None:
        self.assertEqual(review.observe(["vsift-no-such-tool"]),
                         {"unavailable": "FileNotFoundError"})


class GitBlobTests(unittest.TestCase):
    def test_matches_git_hash_object(self) -> None:
        # `printf 'hello\n' | git hash-object --stdin`
        self.assertEqual(review.git_blob_identity(b"hello\n"),
                         "ce013625030ba8dba906f756967f9e9ca394464a")


def write_zip(path: Path, entries: list[tuple[str, bytes, int]]) -> None:
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for name, content, mode in entries:
            info = zipfile.ZipInfo(name)
            info.external_attr = mode << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(info, content)


class BundledLibrariesTests(unittest.TestCase):
    def test_reads_the_line_that_names_the_libraries(self) -> None:
        line = "[debug] Optional libraries: brotli-1.2.1, certifi-2026.10.19"
        self.assertEqual(review.libraries_named(f"[debug] a\n{line}\n[debug] b\n"), line)
        with self.assertRaises(CandidateRejected):
            review.libraries_named("[debug] a\n")


class ZipInventoryTests(unittest.TestCase):
    def test_lists_the_one_entry_with_its_digest_and_mode(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "runtime.zip"
            write_zip(path, [("deno", b"runtime bytes", stat.S_IFREG | 0o755)])
            result = review.inventory_one_entry_zip(path)
        self.assertEqual(result["entries"], 1)
        member = result["members"][0]
        self.assertEqual(member["path"], "deno")
        self.assertEqual(member["kind"], "file")
        self.assertEqual(member["bytes"], len(b"runtime bytes"))
        self.assertEqual(member["mode"], oct(stat.S_IFREG | 0o755))
        self.assertEqual(member["sha256"], hashlib.sha256(b"runtime bytes").hexdigest())

    def test_a_link_is_listed_as_other_and_never_read(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "runtime.zip"
            write_zip(path, [("deno", b"/etc/passwd", stat.S_IFLNK | 0o777)])
            result = review.inventory_one_entry_zip(path)
        self.assertEqual(result["members"][0]["kind"], "other")

    def test_refuses_a_traversing_path_and_too_many_entries(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "runtime.zip"
            write_zip(path, [("../deno", b"x", stat.S_IFREG | 0o755)])
            with self.assertRaises(CandidateRejected):
                review.inventory_one_entry_zip(path)
            crowded = Path(temporary) / "crowded.zip"
            write_zip(crowded, [(f"file{index}", b"x", stat.S_IFREG | 0o644)
                                for index in range(review.DENO_MAX_ENTRIES + 1)])
            with self.assertRaises(CandidateRejected):
                review.inventory_one_entry_zip(crowded)


class SigningKeyFetchTests(unittest.TestCase):
    """The key's fetch once failed after one try, without saying why."""

    def fetch_with(self, answers: list) -> tuple[bytes, str]:
        opener = mock.Mock()
        opener.open.side_effect = answers
        with tempfile.TemporaryDirectory() as temporary, \
                mock.patch("urllib.request.build_opener", return_value=opener), \
                mock.patch.object(p06, "DOWNLOAD_WAITS_SECONDS", (0, 0)), \
                contextlib.redirect_stderr(io.StringIO()) as log:
            path = Path(temporary) / "public.key"
            review.fetch("https://example.invalid/public.key", path, 3, lambda _digest: None)
            return path.read_bytes(), log.getvalue()

    def test_a_lost_connection_is_tried_again(self) -> None:
        response = mock.MagicMock()
        response.geturl.return_value = "https://example.invalid/public.key"
        response.headers = {"Content-Length": "3"}
        response.read1.side_effect = [b"key", b""]
        content, log = self.fetch_with([urllib.error.URLError(ConnectionResetError()), response])
        self.assertEqual(content, b"key")
        self.assertIn("download retry: public.key: the connection failed (ConnectionResetError)", log)

    def test_a_refusal_names_the_answer(self) -> None:
        refusal = urllib.error.HTTPError("https://example.invalid/public.key", 429, "", {}, None)
        with self.assertRaisesRegex(CandidateRejected, "HTTP 429"):
            self.fetch_with([refusal])


class RunnerOnlyTests(unittest.TestCase):
    def test_refuses_to_fetch_outside_an_actions_runner(self) -> None:
        with mock.patch.dict("os.environ", {}, clear=True), \
                self.assertRaises(CandidateRejected):
            review.main([])


if __name__ == "__main__":
    unittest.main()

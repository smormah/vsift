"""Archive guardrails for the opt-in Ubuntu candidate experiment."""

from __future__ import annotations

import hashlib
import io
from contextlib import redirect_stdout
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest import mock

import p06_ubuntu_candidate_smoke as smoke
from p06_ubuntu_candidate_smoke import CandidateRejected, extract_candidate, safe_observed_line


def regular(name: str, content: bytes) -> tuple[tarfile.TarInfo, io.BytesIO]:
    member = tarfile.TarInfo(name)
    member.size = len(content)
    member.mode = 0o755
    return member, io.BytesIO(content)


def link(name: str, target: str) -> tuple[tarfile.TarInfo, None]:
    member = tarfile.TarInfo(name)
    member.type = tarfile.SYMTYPE
    member.linkname = target
    return member, None


def dynamic_section(*libraries: str) -> str:
    """What ``readelf -d`` prints for a program that names these libraries."""
    lines = ["Dynamic section at offset 0x8b1d5c8 contains 38 entries:",
             "  Tag        Type                         Name/Value"]
    lines += [f" 0x0000000000000001 (NEEDED)             Shared library: [{name}]" for name in libraries]
    lines += [" 0x000000000000000e (SONAME)             Library soname: [not-loaded.so]",
              " 0x000000000000001d (RUNPATH)            Library runpath: [/not/loaded]"]
    return "\n".join(lines)


class LoadedLibraryTests(unittest.TestCase):
    def report(self, answers: dict[str, str]) -> str:
        """`report_loads` over builds `new` and `old`, `readelf` answering from `answers`.

        Only the program is a stand-in: the real `run_bounded` runs it, with the folder, limit
        and log it was given, because it refuses a log that exists already.
        """
        bounded = smoke.run_bounded

        def readelf(command: list[str], cwd: Path, timeout: int, log_path: Path) -> str:
            program = Path(command[-1])
            answer = answers[f"{program.parts[0]}/{program.name}"]
            return bounded([sys.executable, "-c", f"print({answer!r})"], cwd, timeout, log_path)

        printed = io.StringIO()
        with (tempfile.TemporaryDirectory() as work, redirect_stdout(printed),
              mock.patch.object(smoke, "run_bounded", readelf)):
            smoke.report_loads(Path("new"), Path("old"), Path(work))
        return printed.getvalue()

    def test_only_needed_entries_are_libraries_a_program_loads(self) -> None:
        self.assertEqual(smoke.needed_libraries(dynamic_section("libm.so.6", "libc.so.6")),
                         ["libm.so.6", "libc.so.6"])
        self.assertEqual(smoke.needed_libraries("There is no dynamic section in this file."), [])

    def test_both_programs_of_both_builds_are_printed_with_their_difference(self) -> None:
        before = dynamic_section("libm.so.6", "libold.so.1")
        after = dynamic_section("libm.so.6", "libresolv.so.2")
        self.assertEqual(self.report({"new/ffmpeg": after, "old/ffmpeg": before,
                                      "new/ffprobe": before, "old/ffprobe": before}).splitlines(), [
            "ffmpeg of the pinned build loads: libm.so.6, libresolv.so.2",
            "ffmpeg of the earlier build loads: libm.so.6, libold.so.1",
            "ffmpeg: newly loaded: libresolv.so.2 | no longer loaded: libold.so.1",
            "ffprobe of the pinned build loads: libm.so.6, libold.so.1",
            "ffprobe of the earlier build loads: libm.so.6, libold.so.1",
            "ffprobe: newly loaded: none | no longer loaded: none",
        ])

    def test_each_program_of_each_build_has_its_own_log(self) -> None:
        logs = []

        def readelf(_command: list[str], _cwd: Path, _timeout: int, log_path: Path) -> str:
            logs.append(log_path)
            return dynamic_section("libc.so.6")

        with redirect_stdout(io.StringIO()), mock.patch.object(smoke, "run_bounded", readelf):
            smoke.report_loads(Path("new"), Path("old"), Path("work"))
        self.assertEqual(sorted(log.name for log in logs), [
            "readelf-earlier-ffmpeg.log", "readelf-earlier-ffprobe.log",
            "readelf-pinned-ffmpeg.log", "readelf-pinned-ffprobe.log"])
        self.assertEqual({log.parent for log in logs}, {Path("work")})

    def test_a_program_that_could_not_be_read_fails_the_check(self) -> None:
        read = dynamic_section("libc.so.6")
        with self.assertRaisesRegex(CandidateRejected, "ffprobe of the earlier build"):
            self.report({"new/ffmpeg": read, "old/ffmpeg": read, "new/ffprobe": read,
                         "old/ffprobe": "readelf: Error: not an ELF file"})


class CandidateExtractionTests(unittest.TestCase):
    def test_hosted_diagnostic_line_is_printable_and_bounded(self) -> None:
        self.assertEqual(safe_observed_line("safe\x1b[31m\nnext", 8), "safe?[31")

    def make_archive(self, path: Path, members: list[tuple[tarfile.TarInfo, io.BytesIO | None]]) -> None:
        with tarfile.open(path, "w:gz") as archive:
            for member, content in members:
                archive.addfile(member, content)

    def test_selected_file_and_reviewed_alias_become_regular_files(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = root / "candidate.tar.gz"
            self.make_archive(archive, [
                regular("release/libname.so.1", b"library"),
                link("release/libname.so", "libname.so.1"),
            ])
            expected = {"libname.so.1": (7, hashlib.sha256(b"library").hexdigest())}
            extract_candidate(archive, root / "out", expected,
                              {"libname.so": "libname.so.1"})
            alias = root / "out/libname.so"
            self.assertTrue(alias.is_file())
            self.assertFalse(alias.is_symlink())
            self.assertEqual(alias.read_bytes(), b"library")

    def test_rejects_traversal_duplicate_and_unreviewed_link(self) -> None:
        cases = [
            [regular("release/../escape", b"bad")],
            [regular("release/file", b"one"), regular("release/file", b"two")],
            [link("release/file", "../../outside")],
        ]
        for members in cases:
            with self.subTest(members=[member.name for member, _ in members]):
                with tempfile.TemporaryDirectory() as temporary:
                    root = Path(temporary)
                    archive = root / "candidate.tar.gz"
                    self.make_archive(archive, members)
                    with self.assertRaises(CandidateRejected):
                        extract_candidate(archive, root / "out", {}, {})

    def test_rejects_changed_file_and_missing_alias(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = root / "candidate.tar.gz"
            self.make_archive(archive, [regular("release/file", b"changed")])
            expected = {"file": (7, hashlib.sha256(b"trusted").hexdigest())}
            with self.assertRaises(CandidateRejected):
                extract_candidate(archive, root / "out", expected, {})

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = root / "candidate.tar.gz"
            self.make_archive(archive, [regular("release/file", b"trusted")])
            expected = {"file": (7, hashlib.sha256(b"trusted").hexdigest())}
            with self.assertRaises(CandidateRejected):
                extract_candidate(archive, root / "out", expected,
                                  {"alias": "file"})

    def test_does_not_extract_unselected_executable(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = root / "candidate.tar.gz"
            self.make_archive(archive, [
                regular("release/selected", b"trusted"),
                regular("release/unwanted-tool", b"untrusted"),
            ])
            expected = {"selected": (7, hashlib.sha256(b"trusted").hexdigest())}
            extract_candidate(archive, root / "out", expected, {})
            self.assertFalse((root / "out/unwanted-tool").exists())


if __name__ == "__main__":
    unittest.main()

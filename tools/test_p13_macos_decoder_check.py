"""The macOS decoder check: the pin it reads and the archive it accepts."""

from __future__ import annotations

import io
from pathlib import Path
import tarfile
import tempfile
import unittest

import p13_macos_decoder_check as macos


def archive_of(folder: Path, names: list[str]) -> Path:
    path = folder / "engine.tar.gz"
    with tarfile.open(path, "w:gz") as opened:
        for name in names:
            member = tarfile.TarInfo(name)
            member.size = 4
            opened.addfile(member, io.BytesIO(b"tool"))
    return path


class MacosDecoderCheckTests(unittest.TestCase):
    def test_the_pin_is_read_from_the_catalogue(self) -> None:
        address, size, digest = macos.pinned_engine(macos.CATALOGUE.read_text(encoding="utf-8"))
        self.assertTrue(address.startswith("https://github.com/smormah/vsift/releases/download/ffmpeg-macos-v"))
        self.assertTrue(address.endswith("-macos-arm64.tar.gz"))
        self.assertGreater(size, 1_000_000)
        self.assertEqual(len(digest), 64)

    def test_a_catalogue_without_the_pin_is_refused(self) -> None:
        with self.assertRaises(macos.CandidateRejected):
            macos.pinned_engine("const OTHER: u8 = 1;")

    def test_both_programs_are_extracted_and_nothing_else(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary)
            archive = archive_of(folder, ["e/LICENSE.md", "e/bin/ffmpeg", "e/bin/ffprobe", "e/lib/ffmpeg"])
            programs = macos.extract_programs(archive, folder)
            self.assertEqual(sorted(programs), ["ffmpeg", "ffprobe"])
            self.assertEqual(sorted(path.name for path in folder.iterdir()), ["engine.tar.gz", "ffmpeg", "ffprobe"])

    def test_a_missing_or_repeated_program_is_refused(self) -> None:
        for names in (["bin/ffmpeg"], ["a/bin/ffmpeg", "b/bin/ffmpeg", "bin/ffprobe"]):
            with self.subTest(names=names), tempfile.TemporaryDirectory() as temporary:
                with self.assertRaises(macos.CandidateRejected):
                    macos.extract_programs(archive_of(Path(temporary), names), Path(temporary))


if __name__ == "__main__":
    unittest.main()

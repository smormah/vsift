"""The AV1 check against a stand-in build: no FFmpeg runs here."""

from __future__ import annotations

from pathlib import Path
import tempfile
import unittest
from unittest import mock

import p06_av1_check as check


GOOD = b"#format: frame checksums\n" + b"".join(b"0, %d, picture\n" % index for index in range(check.FRAMES))


class Av1CheckTests(unittest.TestCase):
    def outcome(self, *, picked="libdav1d", output=GOOD, damage=(1, b""), probe=b'{"streams":[{"codec_name":"av1"}]}'):
        def stand_in(tool: Path, arguments: list[str], work: Path) -> tuple[int, bytes, str]:
            if tool.name == "ffprobe":
                return 0, probe, ""
            if "libaom-av1" in arguments and "lavfi" in arguments:
                (work / "av1.mkv").write_bytes(bytes(2_000))
                return 0, b"", ""
            if any("av1-damaged" in str(argument) for argument in arguments):
                return damage[0], damage[1], "the last line"
            decoder = "libaom-av1" if "libaom-av1" in arguments else picked
            mapping = f"  Stream #0:0 -> #0:0 (av1 ({decoder}) -> rawvideo (native))"
            return 0, GOOD if decoder == "libaom-av1" else output, mapping

        with tempfile.TemporaryDirectory() as temporary, mock.patch.object(check, "_run", stand_in), \
                mock.patch("builtins.print"):
            return check.check_av1(Path("ffmpeg"), Path("ffprobe"), Path(temporary), Path("earlier"))

    def test_a_build_that_agrees_with_libaom_passes_and_damage_is_only_reported(self) -> None:
        self.assertEqual(self.outcome(), [])

    def test_a_picture_that_differs_fails(self) -> None:
        self.assertEqual(len(self.outcome(output=GOOD.replace(b"0, 7, picture", b"0, 7, other"))), 1)

    def test_another_decoder_fails(self) -> None:
        self.assertIn("not libdav1d", self.outcome(picked="av1")[0])

    def test_a_probe_that_does_not_name_av1_fails(self) -> None:
        self.assertEqual(self.outcome(probe=b"{}"), ["the probe does not name av1"])

    def test_a_crash_on_a_damaged_copy_fails_on_both_systems(self) -> None:
        for code in (-11, 0xC0000005):
            self.assertEqual(len(self.outcome(damage=(code, b""))), len(check.DAMAGED_AT))
        self.assertFalse(check.crashed(0xBEBBB1B7))  # AVERROR_INVALIDDATA, as Windows reports it.

    def test_damage_keeps_the_length_and_changes_only_its_bytes(self) -> None:
        copy = check.damaged(bytes(2_000), 5)
        self.assertEqual((len(copy), copy.count(0xFF)), (2_000, check.DAMAGED_BYTES))


if __name__ == "__main__":
    unittest.main()

"""The AV1 check against a stand-in build: no FFmpeg runs here."""

from __future__ import annotations

from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import p06_av1_check as check


GOOD = b"#format: frame checksums\n" + b"".join(b"0, %d, picture\n" % index for index in range(check.FRAMES))


class Av1CheckTests(unittest.TestCase):
    def outcome(self, *, picked="libdav1d", output=GOOD, damage=1, probe=b'{"streams":[{"codec_name":"av1"}]}',
                encoders=b" V....D libaom-av1 x\n V....D libsvtav1 x\n", hangs=""):
        def stand_in(tool: Path, arguments: list[str], work: Path) -> tuple[int, bytes, str]:
            if "-encoders" in arguments:
                return 0, encoders, ""
            if tool.name == "ffprobe":
                return 0, probe, ""
            if "lavfi" in arguments:
                Path(arguments[-1]).write_bytes(bytes(2_000))
                return 0, b"", ""
            if any("damaged" in str(argument) for argument in arguments):
                return damage, b"", "the last line"
            if hangs and any(hangs in str(argument) for argument in arguments):
                raise subprocess.TimeoutExpired("ffmpeg", 30)
            decoder = "libaom-av1" if "libaom-av1" in arguments else picked
            mapping = f"  Stream #0:0 -> #0:0 (av1 ({decoder}) -> rawvideo (native))"
            return 0, GOOD if decoder == "libaom-av1" else output, mapping

        with tempfile.TemporaryDirectory() as temporary, mock.patch.object(check, "_run", stand_in), \
                mock.patch("builtins.print"):
            return check.check_av1(Path("ffmpeg"), Path("ffprobe"), Path(temporary), Path("earlier"))

    def test_a_build_that_agrees_with_libaom_passes_and_damage_is_only_reported(self) -> None:
        self.assertEqual(self.outcome(), [])

    def test_a_picture_that_differs_fails_on_both_clips(self) -> None:
        self.assertEqual(len(self.outcome(output=GOOD.replace(b"0, 7, picture", b"0, 7, other"))), 2)

    def test_another_decoder_fails(self) -> None:
        self.assertIn("not libdav1d", self.outcome(picked="av1")[0])

    def test_a_probe_that_does_not_name_av1_fails(self) -> None:
        self.assertIn("the probe does not name av1", self.outcome(probe=b"{}")[0])

    def test_a_crash_on_a_damaged_copy_fails_on_both_systems(self) -> None:
        for code in (-11, 0xC0000005):
            self.assertEqual(len(self.outcome(damage=code)), len(check.CLIPS) * len(check.DAMAGED_AT))
        self.assertFalse(check.crashed(0xBEBBB1B7))  # AVERROR_INVALIDDATA, as Windows reports it.

    def test_a_hang_fails_and_the_other_clip_still_runs(self) -> None:
        self.assertEqual(self.outcome(hangs="av1-aom"), ["av1-aom.mkv: a run did not end in time"])

    def test_the_second_encoder_may_be_missing_and_the_first_may_not(self) -> None:
        self.assertEqual(self.outcome(encoders=b" V....D libaom-av1 x\n"), [])
        self.assertEqual(len(self.outcome(encoders=b"")), 1)

    def test_the_mp4_clip_gets_the_options_vsift_adds_for_it_before_its_input(self) -> None:
        arguments = check.decoding_arguments(Path("clip.mp4"), "mov")
        self.assertEqual(arguments[arguments.index("-i") - 6:arguments.index("-i") + 2],
                         ["-enable_drefs", "0", "-use_absolute_path", "0", "-f", "mov", "-i", "clip.mp4"])
        self.assertIn("-codec_whitelist", arguments)
        self.assertNotIn("matroska", arguments)

    def test_damage_keeps_the_length_and_changes_only_its_bytes(self) -> None:
        copy = check.damaged(bytes(2_000), 5)
        self.assertEqual((len(copy), copy.count(0xFF)), (2_000, check.DAMAGED_BYTES))


if __name__ == "__main__":
    unittest.main()

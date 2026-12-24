"""The ARIB caption decoder check: its file, its argument sets against VSift's code, its verdict."""

from __future__ import annotations

from pathlib import Path
import re
import tempfile
import unittest
from unittest import mock

import p06_caption_decoder_check as check


SOURCES = Path(__file__).resolve().parents[1] / "crates/vsift-infrastructure/src"
MEDIA = (SOURCES / "ffmpeg_media.rs").read_text(encoding="utf-8")
EVIDENCE = (SOURCES / "ffmpeg_media/evidence.rs").read_text(encoding="utf-8")
PAGES = (SOURCES / "page_acquisition.rs").read_text(encoding="utf-8")
SOURCE = Path("source.mkv")


def rust_literals(code: str, function: str, start: str, end: str) -> list[str]:
    """The string literals of one Rust function between two markers, without format strings."""
    body = code[code.index(f"fn {function}("):]
    body = body[body.index(start):]
    return [text for text in re.findall(r'"([^"]*)"', body[:body.index(end)]) if "{" not in text]


def fixed(arguments: list[str]) -> list[str]:
    return [value for value in arguments if not isinstance(value, check.Computed)]


def elements(data: bytes) -> list[tuple[str, bytes]]:
    """The EBML elements of `data`, written with the eight-byte sizes the check uses."""
    found, offset = [], 0
    while offset < len(data):
        length = 1
        while not data[offset] & (0x80 >> (length - 1)):
            length += 1
        identifier = data[offset:offset + length].hex()
        offset += length
        size = int.from_bytes(data[offset:offset + 8], "big") & ((1 << 56) - 1)
        offset += 8
        assert offset + size <= len(data), "an element runs past its parent"
        found.append((identifier, data[offset:offset + size]))
        offset += size
    return found


class ArgumentSetTests(unittest.TestCase):
    """Each set here holds the literals of the Rust code that builds it, in order."""

    def test_the_whole_commands_built_in_one_function(self) -> None:
        for function, arguments in (
            ("probe", check.probe_arguments(SOURCE)),
            ("frame", check.frame_arguments(SOURCE)),
            ("visual_samples", check.candidate_arguments(SOURCE)),
            ("decode_pcm", check.audio_arguments(SOURCE)),
        ):
            with self.subTest(function=function):
                self.assertEqual(rust_literals(MEDIA, function, "Self::request(", ".run_provider("),
                                 fixed(arguments))

    def test_the_evidence_commands(self) -> None:
        self.assertEqual(rust_literals(EVIDENCE, "evidence_request", "Self::request(", "\n    }\n"),
                         fixed(check.evidence_head(SOURCE)))
        for function, tail in (("list_frame_times", check.listing_tail()), ("extract", check.image_tail())):
            with self.subTest(function=function):
                self.assertEqual(rust_literals(EVIDENCE, function, "evidence_request(", ".run_provider("),
                                 fixed(tail))

    def test_the_page_join(self) -> None:
        one_input = ["-protocol_whitelist", "file", "-f",
                     "-enable_drefs", "0", "-use_absolute_path", "0", "-i", "mp4", "matroska"]
        self.assertEqual(rust_literals(PAGES, "join_arguments", "{", "\n}\n"),
                         [*check.JOIN_HEAD, *one_input, *check.JOIN_TAIL])
        self.assertEqual(fixed(check.join_arguments(SOURCE, Path("out"))).count("-i"), 2)

    def test_no_other_input_exists_in_the_adapter(self) -> None:
        # A new command must be added to `argument_sets` before this number changes.
        self.assertEqual([code.count('"-i"') for code in (MEDIA, EVIDENCE, PAGES)], [4, 1, 1])
        self.assertEqual(len(check.argument_sets(SOURCE, Path("out"))), 7)

    def test_an_option_goes_before_every_input(self) -> None:
        self.assertEqual(check.before_each_input(["-a", "-i", "x", "-i", "y"], ["-o", "1"]),
                         ["-a", "-o", "1", "-i", "x", "-o", "1", "-i", "y"])

    def test_the_list_holds_neither_arib_decoder(self) -> None:
        self.assertNotIn("arib", check.ALLOWED)


class SyntheticFileTests(unittest.TestCase):
    def test_the_file_declares_a_profile_a_arib_caption_track_beside_video_and_audio(self) -> None:
        top = elements(check.caption_matroska())
        self.assertEqual([name for name, _ in top], ["1a45dfa3", "18538067"])
        segment = dict(elements(top[1][1]))
        tracks = [dict(elements(payload)) for _, payload in elements(segment["1654ae6b"])]
        self.assertEqual([track["86"] for track in tracks], [b"V_UNCOMPRESSED", b"A_PCM/INT/LIT", b"S_ARIBSUB"])
        self.assertEqual([track["83"][0] for track in tracks], [1, 2, 17])
        self.assertEqual(tracks[2]["63a2"], bytes([0x30, 0x00, 0x08]))
        blocks = [payload for name, payload in elements(segment["1f43b675"]) if name == "a3"]
        self.assertEqual({payload[0] & 0x7F for payload in blocks}, {1, 2, 3})
        captions = [payload[4:] for payload in blocks if payload[0] == 0x83]
        self.assertEqual(captions, [bytes(16)] * check.FRAMES)


class VerdictTests(unittest.TestCase):
    CONTROLS = {"ffprobe": ["libaribb24"], "ffmpeg": ["libaribb24"]}

    def test_names_come_from_the_refusal_message_only(self) -> None:
        log = ("[libaribcaption @ 0x1] Codec (libaribcaption) not on whitelist 'rawvideo,pcm_s16le'\n"
               "libaribb24 mentioned elsewhere\n"
               "[libaribcaption @ 0x1] Codec (libaribcaption) not on whitelist 'rawvideo,pcm_s16le'\n")
        self.assertEqual(check.refused_decoders(log), ["libaribcaption"])
        self.assertEqual(check.refused_decoders("nothing"), [])

    def test_passes_only_when_the_other_library_is_named_and_the_controls_name_this_one(self) -> None:
        self.assertEqual(check.problems({"probe": ["libaribcaption"]}, self.CONTROLS), [])

    def test_fails_when_an_argument_set_picks_the_affected_library(self) -> None:
        found = check.problems({"probe": ["libaribcaption"], "audio": ["libaribb24"]}, self.CONTROLS)
        self.assertEqual(found, ["VSift's audio arguments pick libaribb24"])

    def test_fails_when_nothing_was_named(self) -> None:
        self.assertEqual(len(check.problems({"probe": []}, self.CONTROLS)), 1)

    def test_fails_when_a_control_does_not_name_the_affected_library(self) -> None:
        for decoders in ([], ["libaribcaption"], ["libaribb24", "libaribcaption"]):
            with self.subTest(decoders=decoders):
                self.assertEqual(len(check.problems({"probe": ["libaribcaption"]},
                                                    {"ffprobe": decoders, "ffmpeg": ["libaribb24"]})), 1)


class WholeCheckTests(unittest.TestCase):
    """The check over a stand-in for FFmpeg, which picks what `picks` says unless a decoder is named."""

    def outcome(self, picks: str, codec: str = "arib_caption") -> tuple[list[str], list[list[str]]]:
        calls: list[list[str]] = []

        def stand_in(_tool, arguments, _work):
            calls.append([str(value) for value in arguments])
            named = arguments[arguments.index("-c:s") + 1] if "-c:s" in arguments else picks
            log = f"Codec ({named}) not on whitelist 'x'" if "-codec_whitelist" in arguments else ""
            return 0, '{"streams": [{"codec_name": "%s"}]}' % codec, log

        with tempfile.TemporaryDirectory() as temporary, mock.patch.object(check, "_run", stand_in), \
                mock.patch("builtins.print"):
            return check.check_caption_decoder(Path("ffmpeg"), Path("ffprobe"), Path(temporary)), calls

    def test_a_build_that_prefers_the_other_library_passes(self) -> None:
        found, calls = self.outcome("libaribcaption")
        self.assertEqual(found, [])
        # Seven sets, each as VSift runs it and restricted, and two controls.
        self.assertEqual(len(calls), 16)
        self.assertEqual(sum("-c:s" in call for call in calls), 2)
        self.assertTrue(all("-codec_whitelist" in call for call in calls if "-c:s" in call),
                        "no run may open the affected library")

    def test_a_build_that_prefers_the_affected_library_fails_for_every_set(self) -> None:
        self.assertEqual(len(self.outcome("libaribb24")[0]), 7)

    def test_a_file_whose_caption_stream_was_not_read_fails(self) -> None:
        self.assertEqual(len(self.outcome("libaribcaption", codec="subrip")[0]), 1)


if __name__ == "__main__":
    unittest.main()

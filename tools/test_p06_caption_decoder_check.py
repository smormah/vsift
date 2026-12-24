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
LIST = "h264,aac"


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
            ("probe", check.probe_arguments(SOURCE, LIST)),
            ("frame", check.frame_arguments(SOURCE, LIST)),
            ("visual_samples", check.candidate_arguments(SOURCE, LIST)),
            ("decode_pcm", check.audio_arguments(SOURCE, LIST)),
        ):
            with self.subTest(function=function):
                self.assertEqual(rust_literals(MEDIA, function, "Self::request(", ".run_provider("),
                                 fixed(arguments))

    def test_the_evidence_commands(self) -> None:
        self.assertEqual(rust_literals(EVIDENCE, "evidence_request", "Self::request(", "\n    }\n"),
                         fixed(check.evidence_head(SOURCE, LIST)))
        for function, tail in (("list_frame_times", check.listing_tail()), ("extract", check.image_tail())):
            with self.subTest(function=function):
                self.assertEqual(rust_literals(EVIDENCE, function, "evidence_request(", ".run_provider("),
                                 fixed(tail))

    def test_the_page_join(self) -> None:
        one_input = ["-protocol_whitelist", "file", "-codec_whitelist", "-f",
                     "-enable_drefs", "0", "-use_absolute_path", "0", "-i", "mp4", "matroska"]
        self.assertEqual(rust_literals(PAGES, "join_arguments", "{", "\n}\n"),
                         [*check.JOIN_HEAD, *one_input, *check.JOIN_TAIL])
        self.assertEqual(check.join_arguments(SOURCE, Path("out"), LIST).count("-i"), 2)

    def test_no_other_input_exists_in_the_adapter(self) -> None:
        # A new command must be added to `argument_sets` before this number changes.
        self.assertEqual([code.count('"-i"') for code in (MEDIA, EVIDENCE, PAGES)], [4, 1, 1])
        self.assertEqual(len(check.argument_sets(SOURCE, Path("out"), LIST)), 7)

    def test_an_option_goes_before_every_input(self) -> None:
        self.assertEqual(check.before_each_input(["-a", "-i", "x", "-i", "y"], ["-o", "1"]),
                         ["-a", "-o", "1", "-i", "x", "-o", "1", "-i", "y"])

    def test_the_shared_restriction_is_the_one_the_adapter_adds(self) -> None:
        for demuxer in ("mov", "matroska"):
            with self.subTest(demuxer=demuxer):
                literals = rust_literals(MEDIA, "restrict_input", "{", "\n}\n")
                self.assertEqual(literals, ["-codec_whitelist", "-enable_drefs", "0", "-use_absolute_path", "0"])
                expected = ["-codec_whitelist", LIST, *(literals[1:] if demuxer == "mov" else [])]
                self.assertEqual(check.restricted(LIST, demuxer), expected)

    def test_every_input_of_every_set_carries_the_list_before_it(self) -> None:
        for name, (_, arguments) in check.argument_sets(SOURCE, Path("out"), LIST).items():
            with self.subTest(name=name):
                inputs = [at for at, value in enumerate(arguments) if value == "-i"]
                lists = [at for at, value in enumerate(arguments) if value == "-codec_whitelist"]
                self.assertEqual(len(lists), len(inputs))
                self.assertTrue(all(before < at for before, at in zip(lists, inputs)))
                self.assertTrue(all(arguments[at + 1] == LIST for at in lists))

    def test_the_list_is_read_from_the_rust_code_without_the_affected_library(self) -> None:
        names = check.allowed_decoders().split(",")
        self.assertEqual(len(names), len(set(names)))
        self.assertGreater(len(names), 600)
        self.assertNotIn(check.AFFECTED, names)
        self.assertIn(check.OTHER, names)
        self.assertTrue(all(re.fullmatch(r"[A-Za-z0-9_.-]{1,64}", name) for name in names))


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

    def test_the_second_file_differs_only_in_the_caption_tracks_type(self) -> None:
        subtitle, metadata = check.caption_matroska(), check.caption_matroska(check.METADATA_TRACK)
        self.assertEqual(len(subtitle), len(metadata))
        changed = [(a, b) for a, b in zip(subtitle, metadata) if a != b]
        self.assertEqual(changed, [(0x11, 0x21)])


class VerdictTests(unittest.TestCase):
    def test_names_come_from_the_refusal_message_only(self) -> None:
        log = ("[libaribcaption @ 0x1] Codec (libaribcaption) not on whitelist 'rawvideo,pcm_s16le'\n"
               "libaribb24 mentioned elsewhere\n"
               "[libaribcaption @ 0x1] Codec (libaribcaption) not on whitelist 'rawvideo,pcm_s16le'\n")
        self.assertEqual(check.refused_decoders(log), ["libaribcaption"])
        self.assertEqual(check.refused_decoders("nothing"), [])

    def test_the_decoders_a_build_prints_are_the_second_column(self) -> None:
        printed = "Decoders:\n V..... = Video\n ------\n V....D 012v   Uncompressed 4:2:2 10-bit\n S..... srt  SubRip\n"
        self.assertEqual(check.listed_decoders(printed), ["012v", "srt"])
        self.assertEqual(check.listed_decoders("no table"), [])

    def test_only_the_affected_library_may_be_missing(self) -> None:
        self.assertEqual(check.missing_decoders(["h264", "libaribb24"], "h264,aac"), [])
        self.assertEqual(check.missing_decoders(["h264", "newer"], "h264,aac"), ["newer"])

    def test_a_choice_must_be_named_and_must_not_be_the_affected_library(self) -> None:
        self.assertEqual(check.choice_problems({"probe": ["libaribcaption"]}), [])
        self.assertEqual(check.choice_problems({"audio": ["libaribb24"]}),
                         ["VSift's audio arguments would pick libaribb24 without the block"])
        self.assertEqual(len(check.choice_problems({"probe": []})), 1)

    def test_a_block_must_refuse_the_affected_library_by_name(self) -> None:
        self.assertEqual(check.block_problems("probe", "ffprobe", 1, ["libaribb24"]), [])
        self.assertEqual(check.block_problems("frame", "ffmpeg", 0, ["libaribb24"]), [])
        for tool, exit_code, refused in (("ffprobe", 0, ["libaribb24"]), ("ffmpeg", 0, []),
                                         ("ffmpeg", 0, ["libaribcaption"])):
            with self.subTest(tool=tool, refused=refused):
                self.assertEqual(len(check.block_problems("set", tool, exit_code, refused)), 1)

    def test_the_control_must_open_the_affected_library(self) -> None:
        self.assertEqual(check.control_problems(0, []), [])
        for ending in ((1, []), (1, ["libaribb24"])):
            with self.subTest(ending=ending):
                self.assertEqual(len(check.control_problems(*ending)), 1)

    def test_the_metadata_track_may_only_fail_in_the_preferred_decoder_for_want_of_a_profile(self) -> None:
        problems = check.metadata_track_problems
        runs = [(1, f"[libaribcaption @ {address}] {check.NO_PROFILE}.\n") for address in ("0x55cf", "00000173AC01")]
        self.assertEqual(problems("probe", "file", runs), [])
        self.assertEqual(problems("audio", "file", [(0, ""), (0, "")]), [])
        self.assertEqual(problems("probe", "file", [runs[0], (1, "Invalid data\n")]),
                         ["probe fails on the file for another reason: Invalid data"])
        self.assertEqual(len(problems("probe", "file", [runs[0], (1, f"[libaribb24 @ 0x1] {check.NO_PROFILE}")])), 1)
        self.assertEqual(len(problems("probe", "file", [(0, ""), (0, "")])), 1)


class WholeCheckTests(unittest.TestCase):
    """The check over a stand-in for a build, which picks `picks` for captions unless one is named."""

    def outcome(self, picks: str = "libaribcaption", built: str = "h264 libaribcaption libaribb24",
                codecs: str = "arib_caption prores ac3 mov_text mpeg4 subrip aac mjpeg",
                blocks: bool = True, unopened: str = f"arib-{check.METADATA_TRACK}.mkv",
                list_opens_it: bool = False,
                reason: str = f"[libaribcaption @ 0x1] {check.NO_PROFILE}.") -> tuple[list[str], list[list[str]]]:
        calls: list[list[str]] = []

        def stand_in(tool, arguments, _work):
            arguments = [str(value) for value in arguments]
            calls.append(arguments)
            if "-decoders" in arguments:
                return 0, (" ------\n" + "".join(f" V..... {name} x\n" for name in built.split())).encode(), ""
            answer = ('{"streams": [%s]}' % ", ".join('{"codec_name": "%s"}' % name for name in codecs.split())).encode()
            listed = "-codec_whitelist" in arguments
            if tool.name == "ffprobe" and arguments[-1].endswith(unopened) and not (listed and list_opens_it):
                # A build that cannot open the file prints the start of an answer and fails.
                log = f"{reason}\nCould not open codec for input stream 2"
                if listed and picks not in arguments[arguments.index("-codec_whitelist") + 1].split(","):
                    log = f"Codec ({picks}) not on whitelist 'x'\n{log}"
                return 1, b"{\n\n", log
            if not listed or not any("arib-" in value for value in arguments):
                return 0, answer, ""
            named = arguments[arguments.index("-c:s") + 1] if "-c:s" in arguments else picks
            allowed = arguments[arguments.index("-codec_whitelist") + 1].split(",")
            if named in allowed or not blocks:
                return 0, answer, ""
            return int(tool.name == "ffprobe"), answer, f"Codec ({named}) not on whitelist 'x'"

        with tempfile.TemporaryDirectory() as temporary, mock.patch.object(check, "_run", stand_in), \
                mock.patch("builtins.print"):
            return check.check_caption_decoder(Path("ffmpeg"), Path("ffprobe"), Path(temporary)), calls

    def test_a_build_the_list_covers_passes(self) -> None:
        found, calls = self.outcome()
        self.assertEqual(found, [])
        named = [call for call in calls if "-c:s" in call and check.AFFECTED in call]
        self.assertEqual(sum("-codec_whitelist" in call for call in named), 7)
        self.assertEqual(sum("-codec_whitelist" not in call for call in named), 1,
                         "only the one control may open the affected library")

    def test_a_build_that_prefers_the_affected_library_fails_for_every_set_and_file(self) -> None:
        # Refused as VSift runs it, so the list changes the run, and named as the choice.
        self.assertEqual(sum("would pick libaribb24" in problem for problem in self.outcome("libaribb24")[0]), 14)

    def test_a_block_that_does_not_hold_fails(self) -> None:
        found = self.outcome(blocks=False)[0]
        self.assertEqual(sum("names libaribb24 under VSift's list" in problem for problem in found), 8)

    def test_a_decoder_the_list_leaves_out_fails_for_both_programs(self) -> None:
        found = self.outcome(built="h264 newer libaribb24")[0]
        self.assertEqual(found, [f"VSift's list leaves out newer, which {tool} has" for tool in ("ffmpeg", "ffprobe")])

    def test_a_file_ffprobe_cannot_open_either_way_is_no_problem_but_a_change_by_the_list_is(self) -> None:
        self.assertEqual(self.outcome()[0], [])
        label = "caption codec on a metadata track"
        self.assertEqual(self.outcome(list_opens_it=True)[0],
                         [f"VSift's list changes probe on the {label}",
                          f"the probe opens the {label}, which it was seen to refuse"])
        self.assertEqual(self.outcome(reason="Something else")[0],
                         [f"probe fails on the {label} for another reason: Could not open codec for input stream 2"] * 2)

    def test_a_caption_track_that_does_not_open_fails_and_the_later_parts_still_run(self) -> None:
        found, calls = self.outcome(unopened=f"arib-{check.SUBTITLE_TRACK}.mkv")
        self.assertIn("probe does not open the caption track", found)
        self.assertIn("the caption stream of the caption track was not read as ARIB captions", found)
        self.assertTrue(any("-c:s" in call and check.AFFECTED in call for call in calls))

    def test_files_whose_streams_were_not_read_fail(self) -> None:
        # The three ordinary files, and the one that declares a caption track.
        self.assertEqual(len(self.outcome(codecs="h264")[0]), 4)


if __name__ == "__main__":
    unittest.main()

"""The information-phase search accepts plain public links only and tells a pair from one file."""

from __future__ import annotations

import pathlib
import unittest

import search_formats as search


VIDEO_ONLY = {"format_id": "v", "protocol": "https", "ext": "mp4", "vcodec": "avc1", "acodec": "none"}
AUDIO_ONLY = {"format_id": "a", "protocol": "https", "ext": "m4a", "vcodec": "none", "acodec": "mp4a"}
COMBINED = {"format_id": "c", "protocol": "https", "ext": "mp4", "vcodec": "avc1", "acodec": "mp4a"}


class CandidateTests(unittest.TestCase):
    def test_plain_page_links_pass(self) -> None:
        for link in (
            "https://video.example.org/videos/watch/abc",
            "https://www.example.com/watch?v=abc123",
        ):
            self.assertEqual(search.check_candidate(link), link)

    def test_links_with_credentials_tokens_or_other_shapes_are_refused(self) -> None:
        for link in (
            "http://video.example.org/a",
            "https://user:pass@video.example.org/a",
            "https://video.example.org:8443/a",
            "https://video.example.org/a?token=abc",
            "https://video.example.org/a?v=1&sig=abc",
            "https://video.example.org/a#t=3",
            "https://127.0.0.1/a",
            "https://localhost/a",
        ):
            with self.assertRaises(search.CandidateRefused, msg=link):
                search.check_candidate(link)


class ClassifyTests(unittest.TestCase):
    def test_separate_audio_and_video_are_a_pair(self) -> None:
        verdict = search.classify({"requested_formats": [VIDEO_ONLY, AUDIO_ONLY]})
        self.assertEqual(verdict["verdict"], "PAIR")

    def test_a_page_where_nothing_was_selected_is_not_a_single_file(self) -> None:
        dropped = {"_type": "video", "extractor_key": "Facebook", "formats": [COMBINED]}
        verdict = search.classify(dropped)
        self.assertEqual(verdict["verdict"], "NOTHING_SELECTED")
        self.assertEqual(verdict["selected"], [])

    def test_a_playlist_is_its_own_verdict(self) -> None:
        for page in ({"_type": "playlist"}, {"_type": "video", "entries": []}):
            self.assertEqual(search.classify({**COMBINED, **page})["verdict"], "PLAYLIST")

    def test_the_size_is_the_sum_when_every_stream_says_it(self) -> None:
        sized = [{**VIDEO_ONLY, "filesize": 5}, {**AUDIO_ONLY, "filesize_approx": 7}]
        self.assertEqual(search.classify({"requested_formats": sized})["total_bytes"], 12)
        unsized = [{**VIDEO_ONLY, "filesize": 5}, AUDIO_ONLY]
        self.assertIsNone(search.classify({"requested_formats": unsized})["total_bytes"])

    def test_a_combined_file_is_one_file(self) -> None:
        self.assertEqual(search.classify(COMBINED)["verdict"], "SINGLE_FILE")
        self.assertEqual(
            search.classify({"requested_formats": [COMBINED]})["verdict"], "SINGLE_FILE"
        )

    def test_two_video_streams_are_not_a_pair(self) -> None:
        verdict = search.classify({"requested_formats": [VIDEO_ONLY, VIDEO_ONLY]})
        self.assertEqual(verdict["verdict"], "SINGLE_FILE")

    def test_offered_shapes_name_kind_protocol_and_container(self) -> None:
        shapes = search.available_shapes({"formats": [VIDEO_ONLY, AUDIO_ONLY, COMBINED, COMBINED]})
        self.assertEqual(
            shapes,
            {"video-only https mp4": 1, "audio-only https m4a": 1, "combined https mp4": 2},
        )


class ProductSyncTests(unittest.TestCase):
    """The script's arguments are the product's, so its verdicts mean what the product would do."""

    @classmethod
    def setUpClass(cls) -> None:
        source = (
            pathlib.Path(__file__).resolve().parents[2]
            / "crates/vsift-infrastructure/src/page_acquisition.rs"
        )
        cls.product = source.read_text(encoding="utf-8")

    def test_the_selection_and_the_filter_are_the_products(self) -> None:
        self.assertIn(f'"{search.FORMAT_SELECTION}"', self.product)
        self.assertIn(f'"{search.MATCH_FILTER}"', self.product)

    def test_every_argument_is_one_the_product_has(self) -> None:
        for argument in [*search.FIXED_ARGUMENTS, *search.RUNTIME_WITHOUT_JIT]:
            if argument != search.MATCH_FILTER:
                self.assertIn(f'"{argument}"', self.product, argument)

    def test_a_runtime_runs_without_its_jit_compilers(self) -> None:
        self.assertEqual(search.runtime_arguments(None), ["--no-js-runtimes"])
        self.assertEqual(
            search.runtime_arguments("/opt/deno"),
            ["--no-js-runtimes", "--js-runtimes", "deno:/opt/deno", *search.RUNTIME_WITHOUT_JIT],
        )

    def test_the_arguments_the_note_removed_are_not_here(self) -> None:
        self.assertNotIn("--max-downloads", search.FIXED_ARGUMENTS)


if __name__ == "__main__":
    unittest.main()

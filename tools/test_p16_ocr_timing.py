"""Guardrails for the OCR timing jobs: the fixture's layout, the protocol reading and the summary."""

from __future__ import annotations

import json
import unittest

import p16_ocr_timing as timing
from p16_ocr_timing import TimingError


class FixtureTests(unittest.TestCase):
    def test_screens_are_deterministic_dense_and_inside_the_frame(self) -> None:
        for width, height in timing.SIZES:
            first = timing.screen_lines(width, height, 0)
            self.assertEqual(first, timing.screen_lines(width, height, 0))
            self.assertNotEqual(first, timing.screen_lines(width, height, 1))
            self.assertEqual(first[0]["text"], timing.CAPTION)
            self.assertGreaterEqual(len(first), 80)
            for line in first:
                self.assertLess(line["x"], width)
                self.assertLessEqual(line["y"] + line["size"] + timing.MARGIN, height)
                self.assertIn(line["size"], (20, *timing.FONT_SIZES))

    def test_frames_are_listed_in_a_fixed_order(self) -> None:
        truth = {"sizes": {"1920x1080": {"screens": [{"image": "1920x1080/screen-0.png", "index": 0}]},
                           "2560x1440": {"screens": [{"image": "2560x1440/screen-0.png", "index": 0}]}}}
        self.assertEqual(timing.frames_of(truth), [("1920x1080", "1920x1080/screen-0.png", 0),
                                                    ("2560x1440", "2560x1440/screen-0.png", 0)])


class ThreadListTests(unittest.TestCase):
    def test_vsift_thread_counts_may_name_the_default(self) -> None:
        # 0.4.1 (Q8): the end-to-end timing also runs `ocr` with no `--threads`.
        self.assertEqual(timing.parse_vsift_threads("2,3,4,default"), [2, 3, 4, None])
        for value in ("", "0", "two", "2,fast"):
            with self.assertRaises((TimingError, ValueError)):
                timing.parse_vsift_threads(value)


class ProtocolTests(unittest.TestCase):
    def test_each_images_lines_are_read_in_order(self) -> None:
        stdout = "\n".join(json.dumps(record) for record in [
            {"record": "runner"}, {"record": "line", "text": "a"}, {"record": "image"},
            {"record": "image"}, {"record": "line", "text": "b"}, {"record": "line", "text": "c"},
            {"record": "image"}])
        self.assertEqual(timing.read_lines(stdout, 3), [["a"], [], ["b", "c"]])

    def test_an_error_record_or_a_short_answer_is_refused(self) -> None:
        with self.assertRaises(TimingError):
            timing.read_lines(json.dumps({"record": "line", "text": "a"}), 1)
        error = "\n".join(json.dumps(record) for record in [{"record": "runner"}, {"record": "error"}])
        with self.assertRaises(TimingError):
            timing.read_lines(error, 1)
        with self.assertRaises(TimingError):
            timing.read_lines(json.dumps({"record": "runner"}), 1)

    def test_thread_lists_hold_positive_numbers_only(self) -> None:
        self.assertEqual(timing.parse_numbers("1,2,4"), [1, 2, 4])
        for wrong in ("", "0", "2,-1"):
            with self.assertRaises(TimingError):
                timing.parse_numbers(wrong)


class SummaryTests(unittest.TestCase):
    def test_a_line_counts_when_read_exactly_or_whole_inside_a_longer_line(self) -> None:
        expected = [{"text": "Rate 12.5%", "size": 11}, {"text": "Build 7", "size": 14}, {"text": "Disk 9", "size": 14}]
        score = timing.exact_found(expected, ["Rate 12.5% Build 7", "Disk 8"])
        self.assertEqual(score["found"], 2)
        self.assertEqual(score["by_size"], {"11": [1, 1], "14": [1, 2]})
        self.assertEqual(timing.exact_found([{"text": "Build 7", "size": 14}], ["Build 77"])["found"], 0)

    def test_variants_are_held_to_the_shipped_pipeline_of_the_same_size(self) -> None:
        truth = {"sizes": {size: {"screens": [{"image": f"{size}/screen-0.png", "lines": [
            {"text": "Rate 1", "size": 11}]}]} for size in ("1920x1080", "2560x1440")}}

        def frame(width: int, max_side: int, text: str, total: float) -> dict:
            return {"record": "frame", "image": "screen-0.png", "width": width, "height": width * 9 // 16,
                    "threads": 4, "max_side": max_side, "batching": "single", "map_width": 32, "map_height": 32,
                    "boxes": 1, "recogniser_calls": 1, "total_ms": total, "stages_ms": {"detect": total / 2},
                    "lines": [{"text": text}]}

        report = {"records": [{"record": "build"}, frame(1920, 2000, "Rate 1", 900.0),
                              frame(2560, 2000, "Rate 2", 1500.0), frame(1920, 1280, "Rate 1", 500.0),
                              frame(2560, 1280, "Rate 3", 700.0)]}
        rows = {(row["size"], row["max_side"]): row for row in timing.summarise_example(report, truth)}
        self.assertEqual(rows[("1920x1080", 1280)]["same_as_shipped"], "1/1")
        self.assertEqual(rows[("1920x1080", 1280)]["exact_lines"], "1/1")
        self.assertEqual(rows[("2560x1440", 1280)]["same_as_shipped"], "0/1")
        self.assertEqual(rows[("2560x1440", 2000)]["exact_lines"], "0/1")
        self.assertEqual(rows[("1920x1080", 2000)]["total_ms"], 900.0)


if __name__ == "__main__":
    unittest.main()

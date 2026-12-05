"""Guardrails for the OCR repeats job: the rebuilt read plan and the counts it reports."""

from __future__ import annotations

import json
import unittest

import p16_ocr_repeats as repeats
from p16_ocr_repeats import RepeatsError

COUNTS = {"record": "repeats", "batch": 8, "batches": 2,
          "frames": {"total": 10, "repeat_in_batch": 2, "repeat_in_call": 3},
          "lines": {"total": 200, "repeat_in_batch": 80, "repeat_in_call": 120},
          "recogniser_width": {"total": 100000, "repeat_in_batch": 30000, "repeat_in_call": 50000}}


class PlanTests(unittest.TestCase):
    def test_periodic_reads_start_at_zero_and_stop_before_the_end(self) -> None:
        self.assertEqual(repeats.period_times(25 * repeats.SECOND),
                         [0, 10 * repeats.SECOND, 20 * repeats.SECOND])
        self.assertEqual(repeats.period_times(20 * repeats.SECOND), [0, 10 * repeats.SECOND])
        with self.assertRaises(RepeatsError):
            repeats.period_times(0)

    def test_candidates_come_first_then_the_periodic_times(self) -> None:
        requests = repeats.plan_requests([{"candidate_id": "vca_1", "representative_us": 1_500_000}],
                                         [0, 10 * repeats.SECOND])
        self.assertEqual(requests, [("candidate", 1_500_000), ("period", 0), ("period", 10_000_000)])

    def test_no_session_is_asked_for_more_frames_than_its_evidence_slots_answer(self) -> None:
        # Run 47571206491: RM03's 193rd `frame get` in one session was RESOURCE_LIMIT.
        requests = [("period", number) for number in range(400)]
        groups = repeats.sessions_of(requests)
        self.assertEqual([len(group) for group in groups], [180, 180, 40])
        self.assertTrue(all(len(group) < 192 for group in groups))
        self.assertEqual([request for group in groups for request in group], requests)
        with self.assertRaises(RepeatsError):
            repeats.sessions_of(requests, 0)

    def test_reads_of_one_frame_are_one_read_in_time_order(self) -> None:
        frames = [{"pts": 30, "time_us": 1_000_000, "source": "a"},
                  {"pts": 0, "time_us": 0, "source": "b"},
                  {"pts": 30, "time_us": 1_000_000, "source": "c"}]
        self.assertEqual([frame["source"] for frame in repeats.unique_in_time_order(frames)], ["b", "a"])


class ReportTests(unittest.TestCase):
    def test_the_examples_one_record_is_read(self) -> None:
        self.assertEqual(repeats.parse_example(json.dumps(COUNTS) + "\n"), COUNTS)
        for stdout in ("", json.dumps(COUNTS) + "\n" + json.dumps(COUNTS), json.dumps({"record": "frame"})):
            with self.assertRaises(RepeatsError):
                repeats.parse_example(stdout)

    def test_shares_are_of_each_kinds_own_total(self) -> None:
        summary = repeats.summarise("RM01", 12, 10, COUNTS)
        self.assertEqual(summary["lines"]["share_in_batch"], 0.4)
        self.assertEqual(summary["lines"]["share_in_call"], 0.6)
        self.assertEqual(summary["recogniser_width"]["share_in_batch"], 0.3)
        self.assertEqual(summary["frames"]["share_in_batch"], 0.2)
        with self.assertRaises(RepeatsError):
            repeats.summarise("RM01", 12, 10, {"record": "repeats"})

    def test_no_lines_is_no_share(self) -> None:
        empty = {**COUNTS, "lines": {"total": 0, "repeat_in_batch": 0, "repeat_in_call": 0}}
        self.assertIsNone(repeats.summarise("RM01", 1, 1, empty)["lines"]["share_in_batch"])

    def test_the_table_has_a_row_an_item_and_no_text(self) -> None:
        table = repeats.markdown([repeats.summarise("RM01", 12, 10, COUNTS),
                                  repeats.summarise("RM03", 700, 690, COUNTS)])
        self.assertEqual(len(table.strip().splitlines()), 4)
        self.assertIn("| RM03 | 700 | 690 |", table)
        self.assertIn("80 (40.0%)", table)


if __name__ == "__main__":
    unittest.main()

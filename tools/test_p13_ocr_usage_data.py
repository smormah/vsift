"""Tests of the OCR runner's usage-data check (no network, no runner)."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
import zlib
from pathlib import Path
from unittest import mock

import p13_ocr_usage_data as tool


class UsageDataTests(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name)
        self.folder = tool.usage_data_folder("linux", self.home)
        for quiet in (contextlib.redirect_stdout, contextlib.redirect_stderr):
            silenced = quiet(io.StringIO())
            silenced.__enter__()
            self.addCleanup(silenced.__exit__, None, None, None)

    def control(self, reading) -> list[list[str]]:
        """`control` with the runner replaced by `reading`; the environments it was given."""
        environments: list[list[str]] = []

        def read_once(prefix, runner, image, environment) -> None:
            self.assertEqual(prefix, ["cut"])
            self.assertTrue(image.read_bytes().startswith(b"\x89PNG"))
            environments.append(environment)
            reading(environment)

        with (
            mock.patch.object(tool, "without_network", return_value=["cut"]),
            mock.patch.object(tool, "require_no_network"),
            mock.patch.object(tool, "read_once", read_once),
        ):
            tool.control("linux", self.folder, self.home / "runner")
        return environments

    def leave_a_folder(self) -> None:
        self.folder.mkdir(parents=True)
        (self.folder / "deviceid").write_text("secret", encoding="utf-8")

    def test_the_folder_is_the_one_the_library_uses(self) -> None:
        home = Path("/home/someone")
        self.assertEqual(
            tool.usage_data_folder("linux", home),
            home / ".cache/Microsoft/DeveloperTools/.onnxruntime",
        )
        self.assertEqual(
            tool.usage_data_folder("darwin", home),
            home / "Library/Application Support/Microsoft/DeveloperTools/.onnxruntime",
        )
        with self.assertRaises(tool.CheckError):
            tool.usage_data_folder("win32", home)

    def test_a_folder_fails_the_check_and_its_contents_are_not_printed(self) -> None:
        tool.require_absent(self.folder, "now")
        self.leave_a_folder()
        with self.assertRaises(tool.CheckError) as failure:
            tool.require_absent(self.folder, "now")
        self.assertIn("deviceid (6 bytes)", str(failure.exception))
        self.assertNotIn("secret", str(failure.exception))

    def test_the_control_passes_only_when_the_variable_makes_the_difference(self) -> None:
        environments = self.control(lambda given: None if given else self.leave_a_folder())
        self.assertEqual(environments, [["ORT_DISABLE_TELEMETRY=1"], []])
        self.assertFalse(self.folder.exists(), "what the control queued is deleted")

    def test_the_runners_path_is_found_in_what_waits(self) -> None:
        runner = self.home / "managed" / tool.RUNNER_NAME
        self.leave_a_folder()
        self.assertFalse(tool.names_the_runner(self.folder, runner))
        waiting = b"\x00event\x01" + os.fsencode(runner) + b"\x00"
        (self.folder / "onnxruntime.db").write_bytes(waiting)
        self.assertTrue(tool.names_the_runner(self.folder, runner))

    def test_a_control_that_shows_nothing_fails(self) -> None:
        with self.assertRaisesRegex(tool.CheckError, "cannot see the fault"):
            self.control(lambda given: None)

    def test_a_variable_that_does_not_work_fails(self) -> None:
        with self.assertRaisesRegex(tool.CheckError, "with VSift's variable"):
            self.control(lambda given: self.leave_a_folder())

    def test_the_control_is_not_run_when_the_network_is_not_cut(self) -> None:
        with self.assertRaisesRegex(tool.CheckError, "not cut off"):
            tool.require_no_network([])

    def test_exactly_one_installed_runner_is_taken(self) -> None:
        with self.assertRaises(tool.CheckError):
            tool.installed_runner(self.home)
        for number in (1, 2):
            version = self.home / f"vsift-p13-real-ocr-{number}" / "managed"
            version.mkdir(parents=True)
            (version / tool.RUNNER_NAME).write_bytes(b"x")
            if number == 1:
                self.assertEqual(tool.installed_runner(self.home), version / tool.RUNNER_NAME)
        with self.assertRaises(tool.CheckError):
            tool.installed_runner(self.home)

    def test_the_picture_is_a_whole_png(self) -> None:
        png = tool.blank_png(32, 12)
        start = png.index(b"IDAT")
        length = int.from_bytes(png[start - 4 : start], "big")
        rows = zlib.decompress(png[start + 4 : start + 4 + length])
        self.assertEqual(len(rows), 12 * (1 + 3 * 32))

    def test_it_refuses_a_persons_machine(self) -> None:
        with mock.patch.dict(os.environ, {"RUNNER_ENVIRONMENT": ""}):
            self.assertEqual(tool.main(["absent"]), 2)


if __name__ == "__main__":
    unittest.main()

"""How often a call's line images repeat on real recordings (`P16 OCR runner`, its `repeats` job).

Only a disposable GitHub Actions runner may run this (0.4.1, story Q8). It decides
whether reading each identical line once is worth a runner release. For one
recording of the test-media set:

1. the commit's `vsift` ingests it and lists every visual candidate, as an `ocr`
   call plans them;
2. the plan is rebuilt as `vsift ocr` makes it by default: every candidate's
   representative frame, and one frame every 10 s from the start; reads that
   resolve to the same frame are one read; all of them in time order;
3. each planned frame is extracted with `vsift frame get`, as `ocr` extracts it;
4. the runner crate's `ocr_repeats` example runs the runner's own detection and
   line crops on them, in groups of eight (one runner process a group), and
   counts the frames and line images equal to an earlier one.

The report holds counts only: no frame, line image or text that was on screen
leaves the runner, and the extracted frames are deleted before the step ends.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
from typing import Sequence

import p16_ocr_evaluation as evaluation

SECOND = 1_000_000
DEFAULT_PERIOD_US = 10 * SECOND
BATCH = 8
# A session answers 384 evidence slots and a frame takes two, so at most 192
# `frame get`s a session (`session_evidence_budget`); a fresh session every 180.
FRAMES_PER_SESSION = 180
EXAMPLE_TIMEOUT_S = 3600


class RepeatsError(Exception):
    """A step of the measurement could not be completed."""


def period_times(duration_us: int, period_us: int = DEFAULT_PERIOD_US) -> list[int]:
    """The periodic reads of a whole-video `ocr` call: every multiple of the period before the end."""
    if duration_us <= 0 or period_us <= 0:
        raise RepeatsError("the duration and the period are positive")
    return list(range(0, duration_us, period_us))


def plan_requests(candidates: Sequence[dict], times_us: Sequence[int]) -> list[tuple[str, int]]:
    """The reads of a plan as (kind, time): each candidate's representative frame, then each periodic time.

    A candidate is read at its representative frame's own time, which resolves to
    that frame, so the reads do not depend on the session that found the candidates.
    """
    requests = [("candidate", int(candidate["representative_us"])) for candidate in candidates]
    requests += [("period", time_us) for time_us in times_us]
    return requests


def sessions_of(requests: Sequence[tuple[str, int]], size: int = FRAMES_PER_SESSION) -> list[list[tuple[str, int]]]:
    """The reads split so that no session is asked for more frames than its evidence slots answer."""
    if size <= 0:
        raise RepeatsError("a session reads at least one frame")
    return [list(requests[start:start + size]) for start in range(0, len(requests), size)]


def unique_in_time_order(frames: Sequence[dict]) -> list[dict]:
    """One entry a resolved frame (by its pts), in time order: reads of the same frame share one reading."""
    kept: dict[int, dict] = {}
    for frame in frames:
        kept.setdefault(frame["pts"], frame)
    return sorted(kept.values(), key=lambda frame: (frame["time_us"], frame["pts"]))


def share(part: int, whole: int) -> float | None:
    return round(part / whole, 4) if whole else None


def summarise(item: str, planned: int, frames: int, counts: dict) -> dict:
    """The example's counts with the shares the bar is read from."""
    for key in ("frames", "lines", "recogniser_width"):
        if not isinstance(counts.get(key), dict):
            raise RepeatsError(f"the example's report has no {key}")
    summary = {"item": item, "planned_reads": planned, "frames_read": frames, "batch": counts.get("batch"),
               "batches": counts.get("batches")}
    for key in ("frames", "lines", "recogniser_width"):
        entry = counts[key]
        total = int(entry["total"])
        summary[key] = {"total": total, "repeat_in_batch": int(entry["repeat_in_batch"]),
                        "repeat_in_call": int(entry["repeat_in_call"]),
                        "share_in_batch": share(int(entry["repeat_in_batch"]), total),
                        "share_in_call": share(int(entry["repeat_in_call"]), total)}
    return summary


def parse_example(stdout: str) -> dict:
    records = [json.loads(line) for line in stdout.splitlines() if line.strip()]
    if len(records) != 1 or records[0].get("record") != "repeats":
        raise RepeatsError("the example did not answer one repeats record")
    return records[0]


def measure(vsift: evaluation.Vsift, item: str, video: Path, duration_us: int, example: Path,
            runner_folder: Path, threads: int, scratch: Path) -> dict:
    session = vsift("ingest", ["ingest", str(video)])["data"]["session_id"]
    candidates, _gaps = evaluation.all_candidates(vsift, session, duration_us, ())
    vsift("session close", ["session", "close", session])
    requests = plan_requests(candidates, period_times(duration_us))
    scratch.mkdir(mode=0o700, parents=True, exist_ok=False)
    try:
        resolved = []
        unresolved = 0
        number = 0
        for group in sessions_of(requests):
            session = vsift("ingest", ["ingest", str(video)])["data"]["session_id"]
            for kind, time_us in group:
                number += 1
                try:
                    data = vsift(f"frame get {number}", ["frame", "get", session, "--at", str(time_us)])["data"]
                except evaluation.EvaluationError:
                    # A periodic time past the last displayed frame: `ocr` counts it unresolved.
                    if kind != "period":
                        raise
                    unresolved += 1
                    continue
                frame = data["items"][0]["frame"]
                target = scratch / f"pts-{frame['pts']}.png"
                if not target.exists():
                    shutil.copyfile(data["files"][0]["path"], target)
                resolved.append({"pts": frame["pts"], "time_us": frame["time_us"], "source": str(target)})
            vsift("session close", ["session", "close", session])
        frames = unique_in_time_order(resolved)
        paths = [frame["source"] for frame in frames]
        result = subprocess.run([str(example), str(runner_folder), "--threads", str(threads), "--batch", str(BATCH),
                                 *paths], capture_output=True, text=True, timeout=EXAMPLE_TIMEOUT_S, check=False)
        if result.returncode != 0:
            raise RepeatsError(f"the example failed: {result.stderr.strip()[:400]}")
        summary = summarise(item, len(requests), len(frames), parse_example(result.stdout))
        summary["unresolved"] = unresolved
        return summary
    finally:
        shutil.rmtree(scratch, ignore_errors=True)


def markdown(summaries: Sequence[dict]) -> str:
    rows = ["| Item | Planned reads | Frames | Frames repeated in a batch | Lines | Lines repeated in a batch | "
            "Recogniser width repeated in a batch | Lines repeated in the call |",
            "| --- | --- | --- | --- | --- | --- | --- | --- |"]
    for summary in summaries:
        def cell(key: str, kind: str) -> str:
            entry = summary[key]
            value = entry[f"share_{kind}"]
            return f"{entry[f'repeat_{kind}']} ({value:.1%})" if value is not None else "n/a"
        rows.append(f"| {summary['item']} | {summary['planned_reads']} | {summary['frames_read']} | "
                    f"{cell('frames', 'in_batch')} | {summary['lines']['total']} | {cell('lines', 'in_batch')} | "
                    f"{cell('recogniser_width', 'in_batch')} | {cell('lines', 'in_call')} |")
    return "\n".join(rows) + "\n"


def command_measure(arguments: argparse.Namespace) -> int:
    work = Path(arguments.work)
    vsift = evaluation.Vsift(Path(arguments.vsift), work / "root", work / "user")
    vsift.user.mkdir(parents=True, exist_ok=True)
    if not (work / "configured").exists():
        vsift("setup configure ffmpeg", ["setup", "configure", "ffmpeg", "--executable", arguments.ffmpeg])
        vsift("setup configure ffprobe", ["setup", "configure", "ffprobe", "--executable", arguments.ffprobe])
        (work / "configured").write_text("yes\n", encoding="utf-8")
    summary = measure(vsift, arguments.item, Path(arguments.video), int(arguments.duration_us),
                      Path(arguments.example), Path(arguments.runner_folder), int(arguments.threads),
                      work / f"frames-{arguments.item}")
    Path(arguments.report).write_text(json.dumps(summary, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(summary))
    return 0


def command_summarise(arguments: argparse.Namespace) -> int:
    summaries = [json.loads(Path(path).read_text(encoding="utf-8")) for path in arguments.reports]
    text = markdown(summaries)
    Path(arguments.out).write_text(text, encoding="utf-8")
    print(text)
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    measured = commands.add_parser("measure")
    for name in ("--vsift", "--ffmpeg", "--ffprobe", "--example", "--runner-folder", "--work", "--item", "--video",
                 "--duration-us", "--report"):
        measured.add_argument(name, required=True)
    measured.add_argument("--threads", default="4")
    measured.set_defaults(handler=command_measure)
    summary = commands.add_parser("summarise")
    summary.add_argument("--out", required=True)
    summary.add_argument("reports", nargs="+")
    summary.set_defaults(handler=command_summarise)
    arguments = parser.parse_args(argv)
    return arguments.handler(arguments)


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (RepeatsError, evaluation.EvaluationError, OSError, ValueError, KeyError,
            subprocess.TimeoutExpired) as error:
        print(f"P16 OCR repeats failed: {error}", file=sys.stderr)
        sys.exit(1)

"""Where OCR's time goes, on a hosted runner only (`P16 OCR runner`, its `timing` jobs).

Only a disposable GitHub Actions runner may run this. It measures one OCR reading
on synthetic, screen-like frames at 1920x1080 and 2560x1440, whose text is known:

- `synthesize`: dense screens (three or four columns of interface-like lines at
  11 to 20 px, one dark screen in four), each as a lossless PNG and, per size, an
  H.264 video that holds each screen for three seconds; `truth.json` beside them.
- `runner`: the runner as VSift runs it, wall-clocked from outside: `describe`
  (start, hashing and the runtime's load), `read` of one frame at a time, and
  `read` of all the frames in one run, at each thread count.
- `example`: `ocr_timing` (the runner crate's measurement example) on the same
  frames: each step of a reading timed inside one process, at each thread count,
  and the variants (a smaller detection input, same-width recognition batches).
- `vsift`: the commit's `vsift` over each video: `ingest`, `candidates` (the visual
  analysis an `ocr` call needs first) and `ocr` over every screen, wall-clocked.
- `summarise`: one report and a Markdown summary; each variant's lines are held
  to the shipped pipeline's and to the truth.

Nothing here is a real recording: the frames and their text are this tool's own.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import time
from typing import Callable, Sequence

import p16_ocr_evaluation as evaluation

SECOND = 1_000_000
SIZES = ((1920, 1080), (2560, 1440))
SCREENS_PER_SIZE = 4
SCREEN_HOLD_S = 3
# Interface-like type: 11 to 20 px, the sizes of desktop applications' text.
FONT_SIZES = (11, 12, 13, 14, 16, 18, 20)
COLUMN_WIDTH = 620
MARGIN = 24
DARK_EVERY = 4
RUN_TIMEOUT_S = 900
# The caption every screen carries at 20 px, so an exact-caption check never depends on small type.
CAPTION = "Build 4471 failed: error ZX-5 in stage deploy-eu-west"


class TimingError(Exception):
    """A step of the measurement failed; the job fails with it."""


def size_name(width: int, height: int) -> str:
    return f"{width}x{height}"


def line_seed(size: str, screen: int, column: int, row: int) -> int:
    digest = hashlib.sha256(f"p16-ocr-timing-v1/{size}/{screen}/{column}/{row}".encode("ascii")).digest()
    return int.from_bytes(digest[:8], "big")


def screen_lines(width: int, height: int, screen: int) -> list[dict]:
    """The deterministic lines of one dense screen: the caption, then columns of lines."""
    size = size_name(width, height)
    lines = [{"size": 20, "column": -1, "x": MARGIN, "y": MARGIN, "text": CAPTION}]
    columns = max(1, (width - MARGIN) // COLUMN_WIDTH)
    for column in range(columns):
        x = MARGIN + column * COLUMN_WIDTH
        y = MARGIN + 48
        row = 0
        while True:
            font = FONT_SIZES[row % len(FONT_SIZES)]
            if y + font + MARGIN > height:
                break
            seed = line_seed(size, screen, column, row)
            label = evaluation.LABELS[seed % len(evaluation.LABELS)]
            lines.append({"size": font, "column": column, "x": x, "y": y,
                          "text": f"{label} {evaluation.number_text(seed // len(evaluation.LABELS))}"})
            y += round(font * 1.6) + 8
            row += 1
    return lines


def synthesize(out: Path, ffmpeg: Path, font: Path, run: Callable[[list[str], Path], None]) -> dict:
    """Render every screen of every size, encode one video a size and write `truth.json`."""
    out.mkdir(parents=True, exist_ok=False)
    truth: dict = {"hold_us": SCREEN_HOLD_S * SECOND, "caption": CAPTION, "font": font.name, "sizes": {}}
    for width, height in SIZES:
        size = size_name(width, height)
        screens_dir = out / size
        text_dir = out / "text" / size
        screens_dir.mkdir()
        text_dir.mkdir(parents=True)
        screens = []
        for screen in range(SCREENS_PER_SIZE):
            lines = screen_lines(width, height, screen)
            dark = screen % DARK_EVERY == DARK_EVERY - 1
            background, colour = ("0x1e1e1e", "0xe6e6e6") if dark else ("white", "black")
            text_files = []
            for index, line in enumerate(lines):
                text_file = Path("text") / size / f"screen-{screen}-line-{index:03d}.txt"
                (out / text_file).write_text(line["text"], encoding="utf-8")
                text_files.append(text_file)
            image = screens_dir / f"screen-{screen}.png"
            run([str(ffmpeg), "-nostdin", "-v", "error", "-f", "lavfi", "-i",
                 f"color=c={background}:s={size}:d=1", "-vf",
                 drawtext_filter(lines, font, text_files, colour), "-frames:v", "1", str(image)], out)
            screens.append({"index": screen, "dark": dark, "image": f"{size}/{image.name}", "lines": lines,
                            "start_us": screen * SCREEN_HOLD_S * SECOND,
                            "end_us": (screen + 1) * SCREEN_HOLD_S * SECOND})
        video = out / f"timing-{size}.mp4"
        run([str(ffmpeg), "-nostdin", "-v", "error", "-framerate", f"1/{SCREEN_HOLD_S}",
             "-i", str(screens_dir / "screen-%d.png"), "-r", "30", "-c:v", "libx264", "-preset", "medium",
             "-crf", "23", "-g", "150", "-pix_fmt", "yuv420p", "-t", str(SCREENS_PER_SIZE * SCREEN_HOLD_S),
             str(video)], out)
        truth["sizes"][size] = {"width": width, "height": height, "video": video.name, "screens": screens}
    (out / "truth.json").write_text(json.dumps(truth, indent=1) + "\n", encoding="utf-8")
    return truth


def drawtext_filter(lines: list[dict], font: Path, text_files: list[Path], colour: str) -> str:
    """The evaluation's filter chain, each line from its own text file, never expanded."""
    return evaluation.drawtext_filter(lines, font, text_files, colour)


def frames_of(truth: dict) -> list[tuple[str, str, int]]:
    """Every screen image as (size, relative path, screen index), in a fixed order."""
    return [(size, screen["image"], screen["index"])
            for size, entry in truth["sizes"].items() for screen in entry["screens"]]


# --- running things ---------------------------------------------------------------------------

def run_timed(command: list[str], environment: dict[str, str] | None = None) -> tuple[int, str, float]:
    """`command` with an explicit argument list and no shell: its status, standard output and wall seconds."""
    started = time.monotonic()
    completed = subprocess.run(command, capture_output=True, text=True, timeout=RUN_TIMEOUT_S, check=False,
                               env=environment, encoding="utf-8")
    seconds = time.monotonic() - started
    if completed.stderr.strip():
        print(completed.stderr.strip()[-2000:], file=sys.stderr)
    return completed.returncode, completed.stdout, seconds


def runner_environment() -> dict[str, str]:
    """The runner's empty environment, as VSift gives it (Windows keeps `SystemRoot`)."""
    return {"SystemRoot": os.environ["SystemRoot"]} if "SystemRoot" in os.environ else {}


def read_lines(stdout: str, count: int) -> list[list[str]]:
    """Each image's line texts from a runner `read`, the protocol checked loosely (the parity job checks it)."""
    records = [json.loads(line) for line in stdout.splitlines() if line.strip()]
    if not records or records[0].get("record") != "runner":
        raise TimingError("read did not start with its runner record")
    images: list[list[str]] = []
    current: list[str] = []
    for record in records[1:]:
        if record.get("record") == "line":
            current.append(str(record["text"]))
        elif record.get("record") == "image":
            images.append(current)
            current = []
        else:
            raise TimingError(f"read wrote a {record.get('record')} record")
    if len(images) != count:
        raise TimingError(f"read answered {len(images)} of {count} images")
    return images


def command_runner(arguments: argparse.Namespace) -> int:
    fixture = Path(arguments.fixture)
    truth = json.loads((fixture / "truth.json").read_text(encoding="utf-8"))
    frames = frames_of(truth)
    runner = str(Path(arguments.runner))
    environment = runner_environment()
    report: dict = {"platform": arguments.platform, "cpus": os.cpu_count(), "machine": platform.machine(),
                    "describe_s": [], "threads": {}}
    for _ in range(3):
        status, _stdout, seconds = run_timed([runner, "describe"], environment)
        if status != 0:
            raise TimingError(f"describe exited {status}")
        report["describe_s"].append(round(seconds, 3))
    for threads in parse_numbers(arguments.threads):
        entry: dict = {"one_at_a_time": [], "all_in_one_run": None, "lines": {}}
        for size, relative, _index in frames:
            status, stdout, seconds = run_timed(
                [runner, "read", "--threads", str(threads), "--max-lines", "256", str(fixture / relative)],
                environment)
            if status != 0:
                raise TimingError(f"read exited {status}")
            entry["one_at_a_time"].append({"size": size, "image": relative, "seconds": round(seconds, 3)})
            entry["lines"][relative] = read_lines(stdout, 1)[0]
        paths = [str(fixture / relative) for _size, relative, _index in frames]
        status, stdout, seconds = run_timed(
            [runner, "read", "--threads", str(threads), "--max-lines", "256", *paths], environment)
        if status != 0:
            raise TimingError(f"read of every frame exited {status}")
        together = read_lines(stdout, len(paths))
        entry["all_in_one_run"] = {"images": len(paths), "seconds": round(seconds, 3)}
        entry["same_lines_alone_and_together"] = all(
            entry["lines"][relative] == lines for (_size, relative, _index), lines in zip(frames, together))
        report["threads"][str(threads)] = entry
    Path(arguments.report).write_text(json.dumps(report, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    return 0


def parse_vsift_threads(value: str) -> list[int | None]:
    """`vsift ocr`'s thread counts: positive numbers, and `default` for a call that names none."""
    items = [item.strip() for item in value.split(",") if item.strip()]
    if not items:
        raise TimingError(f"{value} names no thread count")
    return [None if item == "default" else parse_numbers(item)[0] for item in items]


def parse_numbers(value: str) -> list[int]:
    numbers = [int(item) for item in value.split(",") if item.strip()]
    if not numbers or any(number <= 0 for number in numbers):
        raise TimingError(f"{value} is not a list of positive numbers")
    return numbers


def command_example(arguments: argparse.Namespace) -> int:
    fixture = Path(arguments.fixture)
    truth = json.loads((fixture / "truth.json").read_text(encoding="utf-8"))
    paths = [str(fixture / relative) for _size, relative, _index in frames_of(truth)]
    command = [str(Path(arguments.example)), str(Path(arguments.runner_folder)), "--threads", arguments.threads,
               "--max-side", arguments.max_side, "--batching", arguments.batching, *paths]
    status, stdout, seconds = run_timed(command)
    if status != 0:
        raise TimingError(f"ocr_timing exited {status}")
    records = [json.loads(line) for line in stdout.splitlines() if line.strip()]
    report = {"platform": arguments.platform, "seconds": round(seconds, 1), "records": records}
    Path(arguments.report).write_text(json.dumps(report, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    return 0


def command_vsift(arguments: argparse.Namespace) -> int:
    fixture = Path(arguments.fixture)
    truth = json.loads((fixture / "truth.json").read_text(encoding="utf-8"))
    work = Path(arguments.work)
    vsift = evaluation.Vsift(Path(arguments.vsift), work / "root", work / "user")
    vsift.user.mkdir(parents=True, exist_ok=True)
    vsift("setup configure ffmpeg", ["setup", "configure", "ffmpeg", "--executable", arguments.ffmpeg])
    vsift("setup configure ffprobe", ["setup", "configure", "ffprobe", "--executable", arguments.ffprobe])
    report: dict = {"platform": arguments.platform, "cpus": os.cpu_count(), "runs": []}
    for size, entry in truth["sizes"].items():
        for threads in parse_vsift_threads(arguments.threads):
            report["runs"].append(vsift_run(vsift, fixture / entry["video"], size, Path(arguments.runner), threads))
    report["steps"] = vsift.steps
    Path(arguments.report).write_text(json.dumps(report, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    return 0


def vsift_run(vsift: evaluation.Vsift, video: Path, size: str, runner: Path, threads: int | None) -> dict:
    """One fresh session: ingest, every candidate, then `ocr` at a one-second period until complete.

    `threads` None names no `--threads`, so the call reads with VSift's default.
    """
    chosen = [] if threads is None else ["--threads", str(threads)]
    started = time.monotonic()
    session = vsift("ingest", ["ingest", str(video)])["data"]["session_id"]
    ingest_s = time.monotonic() - started
    started = time.monotonic()
    duration_us = SCREENS_PER_SIZE * SCREEN_HOLD_S * SECOND
    candidates, _gaps = evaluation.all_candidates(vsift, session, duration_us, ())
    candidates_s = time.monotonic() - started
    calls = []
    frames = 0
    for number in range(4):
        started = time.monotonic()
        answer = vsift(f"ocr call {number + 1}", ["ocr", session, "--runner", str(runner), "--max-frames", "200",
                                                   "--period-us", str(SECOND), *chosen])
        seconds = time.monotonic() - started
        read_now = answer["data"]["read_now"]
        frames += read_now
        calls.append({"seconds": round(seconds, 2), "read_now": read_now, "status": answer["status"]})
        if answer["status"] == "complete" or read_now == 0:
            break
    hits = vsift("ocr search", ["ocr", "search", session, "--query=ZX-5", "--limit", "100"])["data"]["hits"]
    vsift("session close", ["session", "close", session])
    ocr_s = sum(call["seconds"] for call in calls)
    return {"size": size, "threads": "default" if threads is None else threads, "ingest_s": round(ingest_s, 2), "candidates": len(candidates),
            "candidates_s": round(candidates_s, 2), "ocr_s": round(ocr_s, 2), "frames": frames,
            "ocr_s_per_frame": round(ocr_s / frames, 3) if frames else None, "calls": calls,
            "caption_hits": len(hits)}


# --- the summary ------------------------------------------------------------------------------

def truth_lines(truth: dict) -> dict[str, list[dict]]:
    return {screen["image"]: screen["lines"] for entry in truth["sizes"].values() for screen in entry["screens"]}


def exact_found(expected: list[dict], read: Sequence[str]) -> dict:
    """How many expected lines were read exactly (a read line equal to the line, or holding it as a whole)."""
    texts = [text.strip() for text in read]
    by_size: dict[str, list[int]] = {}
    for line in expected:
        hit = any(text == line["text"] or f" {line['text']} " in f" {text} " for text in texts)
        counts = by_size.setdefault(str(line["size"]), [0, 0])
        counts[0] += int(hit)
        counts[1] += 1
    found = sum(found for found, _ in by_size.values())
    total = sum(total for _, total in by_size.values())
    return {"found": found, "lines": total, "by_size": by_size}


def median(values: Sequence[float]) -> float | None:
    return round(statistics.median(values), 1) if values else None


def summarise_example(report: dict, truth: dict) -> list[dict]:
    """Per variant and size: median stage times (the first frame of each run left out) and accuracy."""
    expected = truth_lines(truth)
    frames = [record for record in report["records"] if record["record"] == "frame"]
    def size_of(record: dict) -> str:
        return f"{record['width']}x{record['height']}"

    baseline = {(size_of(record), record["image"], record["threads"]): record["lines"] for record in frames
                if record["max_side"] == 2000 and record["batching"] == "single"}
    groups: dict[tuple, list[dict]] = {}
    for record in frames:
        size = size_of(record)
        groups.setdefault((size, record["threads"], record["max_side"], record["batching"]), []).append(record)
    rows = []
    for (size, threads, max_side, batching), records in sorted(groups.items()):
        warm = records[1:] if len(records) > 1 else records
        stages = sorted({stage for record in warm for stage in record["stages_ms"]})
        found = lines = 0
        same = 0
        for record in records:
            image = f"{size}/{record['image']}" if f"{size}/{record['image']}" in expected else None
            texts = [line["text"] for line in record["lines"]]
            if image is not None:
                score = exact_found(expected[image], texts)
                found += score["found"]
                lines += score["lines"]
            reference = baseline.get((size, record["image"], threads))
            if reference is not None and [line["text"] for line in reference] == texts:
                same += 1
        rows.append({"size": size, "threads": threads, "max_side": max_side, "batching": batching,
                     "frames": len(records), "total_ms": median([record["total_ms"] for record in warm]),
                     "stages_ms": {stage: median([record["stages_ms"][stage] for record in warm]) for stage in stages},
                     "map": f"{warm[0]['map_width']}x{warm[0]['map_height']}" if warm else None,
                     "boxes": median([record["boxes"] for record in warm]),
                     "recogniser_calls": median([record["recogniser_calls"] for record in warm]),
                     "exact_lines": f"{found}/{lines}", "same_as_shipped": f"{same}/{len(records)}"})
    return rows


def markdown(summary: dict) -> str:
    out = [f"## OCR timing, {summary['platform']} ({summary.get('cpus')} CPUs)", ""]
    runner = summary.get("runner")
    if runner:
        out.append(f"`describe` (start, hashing, runtime load): median {median(runner['describe_s'])} s")
        out.append("")
        out.append("| Threads | One frame a run, median s (1080p / 1440p) | All frames in one run, s a frame | "
                   "Same lines alone and together |")
        out.append("| --- | --- | --- | --- |")
        for threads, entry in runner["threads"].items():
            alone = {}
            for item in entry["one_at_a_time"]:
                alone.setdefault(item["size"], []).append(item["seconds"])
            per = " / ".join(str(round(statistics.median(values), 2)) for values in alone.values())
            together = entry["all_in_one_run"]
            out.append(f"| {threads} | {per} | {round(together['seconds'] / together['images'], 2)} | "
                       f"{entry['same_lines_alone_and_together']} |")
        out.append("")
    for name in ("example_threads", "example_variants"):
        rows = summary.get(name)
        if not rows:
            continue
        out.append(f"### {name.replace('_', ' ')} (median ms a frame, first frame of each run left out)")
        out.append("")
        stages = sorted({stage for row in rows for stage in row["stages_ms"]})
        out.append("| Size | Threads | Max side | Batching | Map | Boxes | Calls | Total | "
                   + " | ".join(stages) + " | Exact lines | Same as shipped |")
        out.append("| " + " | ".join(["---"] * (10 + len(stages))) + " |")
        for row in rows:
            out.append(f"| {row['size']} | {row['threads']} | {row['max_side']} | {row['batching']} | {row['map']} | "
                       f"{row['boxes']} | {row['recogniser_calls']} | {row['total_ms']} | "
                       + " | ".join(str(row["stages_ms"].get(stage)) for stage in stages)
                       + f" | {row['exact_lines']} | {row['same_as_shipped']} |")
        out.append("")
    vsift = summary.get("vsift")
    if vsift:
        out.append("### vsift end to end")
        out.append("")
        out.append("| Size | Threads | ingest s | candidates (s) | ocr s | frames | s a frame | caption hits |")
        out.append("| --- | --- | --- | --- | --- | --- | --- | --- |")
        for run in vsift["runs"]:
            out.append(f"| {run['size']} | {run['threads']} | {run['ingest_s']} | {run['candidates']} "
                       f"({run['candidates_s']}) | {run['ocr_s']} | {run['frames']} | {run['ocr_s_per_frame']} | "
                       f"{run['caption_hits']} |")
        out.append("")
    return "\n".join(out) + "\n"


def command_summarise(arguments: argparse.Namespace) -> int:
    truth = json.loads((Path(arguments.fixture) / "truth.json").read_text(encoding="utf-8"))
    summary: dict = {"platform": arguments.platform, "cpus": os.cpu_count()}
    # The summary runs after a failed step too, with whatever reports exist.
    if arguments.runner_report and Path(arguments.runner_report).is_file():
        summary["runner"] = json.loads(Path(arguments.runner_report).read_text(encoding="utf-8"))
    for name, path in (("example_threads", arguments.threads_report), ("example_variants", arguments.variants_report)):
        if path and Path(path).is_file():
            report = json.loads(Path(path).read_text(encoding="utf-8"))
            summary[name] = summarise_example(report, truth)
            summary[f"{name}_build"] = [record for record in report["records"] if record["record"] != "frame"]
    if arguments.vsift_report and Path(arguments.vsift_report).is_file():
        summary["vsift"] = json.loads(Path(arguments.vsift_report).read_text(encoding="utf-8"))
    Path(arguments.out).write_text(json.dumps(summary, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    text = markdown(summary)
    print(text)
    step_summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if step_summary:
        with open(step_summary, "a", encoding="utf-8") as handle:
            handle.write(text)
    return 0


def command_synthesize(arguments: argparse.Namespace) -> int:
    truth = synthesize(Path(arguments.out), Path(arguments.ffmpeg), Path(arguments.font), evaluation.run_checked)
    counts = {size: [len(screen["lines"]) for screen in entry["screens"]] for size, entry in truth["sizes"].items()}
    print(f"lines a screen: {counts}")
    return 0


def command_stage_ffmpeg(arguments: argparse.Namespace) -> int:
    """The repository's pinned FFmpeg and FFprobe for vsift, on Linux or Windows x64 (P07's pins)."""
    import p07_local_asr_tools as staging  # noqa: PLC0415 - hosted only

    work = Path(arguments.out)
    work.mkdir(mode=0o700, parents=True, exist_ok=False)
    if sys.platform == "linux":
        ffmpeg_bin, _whisper = staging.stage_linux(work)
        suffix = ""
    elif os.name == "nt":
        ffmpeg_bin, _whisper = staging.stage_windows(work)
        suffix = ".exe"
    else:
        raise TimingError("no pinned FFmpeg for vsift on this system")
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as env_file:
        env_file.write(f"VSIFT_TIMING_FFMPEG={ffmpeg_bin / ('ffmpeg' + suffix)}\n")
        env_file.write(f"VSIFT_TIMING_FFPROBE={ffmpeg_bin / ('ffprobe' + suffix)}\n")
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    synth = commands.add_parser("synthesize")
    synth.add_argument("--out", required=True)
    synth.add_argument("--ffmpeg", required=True)
    synth.add_argument("--font", required=True)
    synth.set_defaults(handler=command_synthesize)
    stage = commands.add_parser("stage-ffmpeg")
    stage.add_argument("--out", required=True)
    stage.set_defaults(handler=command_stage_ffmpeg)
    runner = commands.add_parser("runner")
    runner.add_argument("--runner", required=True)
    runner.add_argument("--fixture", required=True)
    runner.add_argument("--threads", required=True)
    runner.add_argument("--platform", required=True)
    runner.add_argument("--report", required=True)
    runner.set_defaults(handler=command_runner)
    example = commands.add_parser("example")
    example.add_argument("--example", required=True)
    example.add_argument("--runner-folder", required=True)
    example.add_argument("--fixture", required=True)
    example.add_argument("--threads", required=True)
    example.add_argument("--max-side", default="2000")
    example.add_argument("--batching", default="single")
    example.add_argument("--platform", required=True)
    example.add_argument("--report", required=True)
    example.set_defaults(handler=command_example)
    vsift = commands.add_parser("vsift")
    vsift.add_argument("--vsift", required=True)
    vsift.add_argument("--ffmpeg", required=True)
    vsift.add_argument("--ffprobe", required=True)
    vsift.add_argument("--runner", required=True)
    vsift.add_argument("--fixture", required=True)
    vsift.add_argument("--work", required=True)
    vsift.add_argument("--threads", required=True)
    vsift.add_argument("--platform", required=True)
    vsift.add_argument("--report", required=True)
    vsift.set_defaults(handler=command_vsift)
    summary = commands.add_parser("summarise")
    summary.add_argument("--fixture", required=True)
    summary.add_argument("--platform", required=True)
    summary.add_argument("--runner-report")
    summary.add_argument("--threads-report")
    summary.add_argument("--variants-report")
    summary.add_argument("--vsift-report")
    summary.add_argument("--out", required=True)
    summary.set_defaults(handler=command_summarise)
    arguments = parser.parse_args(argv)
    return arguments.handler(arguments)


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (TimingError, evaluation.EvaluationError, OSError, ValueError, KeyError) as error:
        print(f"P16 OCR timing failed: {error}", file=sys.stderr)
        sys.exit(1)

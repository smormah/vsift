"""Information phase only: which candidate pages serve a real pair of separate https streams.

This is #409's platform qualification, step 1 (ADR 0028 section 4.7, "Phase 1"). For each
public page named in CANDIDATES (space-separated, at most eight) it runs the pinned yt-dlp with
phase 1's fixed arguments, the same format selection and the same live filter, and prints what
VSift would have chosen: one file, a pair of separate streams, or the reason there is none.
Nothing is downloaded and no media is written. No cookie, token, sign-in or client trick is
used; a bot wall or a login wall is reported as it comes and never engineered round.

It also reads one video's size before a real fetch: give the link in CANDIDATES and the
selected formats' `bytes` and `total_bytes` are the size the fetch would take (null when the
site does not say). Usage: search_formats.py <path to the pinned yt-dlp> [<path to a Deno>]
The second argument is the runtime some sites need. It has run only on Linux so far; its
Windows branch (the environment it passes) is untested.

The arguments are phase 1's, as ADR 0028's note of 2026-11-01 sets them and
`crates/vsift-infrastructure/src/page_acquisition.rs` has them; a unit test reads that file and
fails if the selection, the live filter or an argument here is not in it.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from urllib.parse import urlsplit

# ADR 0028 section 4.7, "The format and live filter", as the note of 2026-11-01 keeps them.
FORMAT_SELECTION = (
    "bv*[protocol=https][ext=mp4]+ba[protocol=https][ext=m4a]"
    "/b[protocol=https][ext=mp4]"
    "/bv*[protocol=https][ext=webm]+ba[protocol=https][ext=webm]"
    "/b[protocol=https][ext=webm]"
)
# The order ADR 0028's note of 2026-12-27 (picture size and codec) puts before yt-dlp's own.
FORMAT_ORDER = "lang,res:1080,vcodec:h264"
# `!=?` passes a site that reports no status; plain `!=` is false for it and drops the page.
MATCH_FILTER = "!is_live & !was_live & live_status!=?is_upcoming & live_status!=?post_live"

# The note's "Every run" arguments that matter to an information read. No `--max-downloads`:
# with `--simulate --dump-single-json` it ends in exit 101 and no JSON.
FIXED_ARGUMENTS = [
    "--ignore-config",
    "--no-plugin-dirs",
    "--no-update",
    "--no-remote-components",
    "--no-cookies",
    "--no-cookies-from-browser",
    "--no-playlist",
    "--no-batch-file",
    "--playlist-items",
    "1",
    "--abort-on-error",
    "--no-exec",
    "--restrict-filenames",
    "--no-mtime",
    "--no-part",
    "--no-continue",
    "--downloader",
    "native",
    "--no-check-formats",
    "--socket-timeout",
    "30",
    "--no-progress",
    "--fixup",
    "never",
    "--match-filters",
    MATCH_FILTER,
]

# What VSift adds when it gives a runtime: no JIT compilers in it (ADR 0028's note of 2026-12-29).
RUNTIME_WITHOUT_JIT = ["--extractor-args", "youtube-ejs:jitless=true"]

MAX_CANDIDATES = 8
PHASE_TIMEOUT_SECONDS = 120


class CandidateRefused(ValueError):
    """A candidate that is not a plain public https page link."""


def check_candidate(link: str) -> str:
    """Return the link when it is a plain https page link with no credentials or tokens."""
    parts = urlsplit(link)
    if parts.scheme != "https" or not parts.hostname or "." not in parts.hostname:
        raise CandidateRefused("only https links to a named host are searched")
    if parts.username or parts.password or parts.port or parts.fragment:
        raise CandidateRefused("a link with credentials, a port or a fragment is not searched")
    if parts.hostname.replace(".", "").isdigit():
        raise CandidateRefused("a host written as an address is not searched")
    query = [pair.split("=", 1)[0] for pair in parts.query.split("&") if pair]
    if any(name != "v" for name in query):
        raise CandidateRefused("only a plain `v` query is allowed, so no token is searched")
    return link


def is_audio_only(entry: dict) -> bool:
    return entry.get("vcodec") == "none"


def is_video_only(entry: dict) -> bool:
    return entry.get("acodec") == "none"


def describe(entry: dict) -> dict:
    return {
        "format_id": entry.get("format_id"),
        "protocol": entry.get("protocol"),
        "ext": entry.get("ext"),
        "vcodec": entry.get("vcodec"),
        "acodec": entry.get("acodec"),
        "bytes": entry.get("filesize") or entry.get("filesize_approx"),
    }


def classify(info: dict) -> dict:
    """What phase 1 selected, read as the product reads it.

    A pair is `requested_formats` with one video-only and one audio-only stream; one file is a
    single `requested_formats` entry or a top-level `format_id`; a playlist is refused; and a
    page where no format was selected (the live filter dropped it, or nothing matched) is
    `NOTHING_SELECTED`, never a default.
    """
    common = {
        "extractor_key": info.get("extractor_key"),
        "type": info.get("_type"),
        "availability": info.get("availability"),
        "duration_s": info.get("duration"),
        "license": info.get("license"),
    }
    if info.get("_type") not in (None, "video") or info.get("entries") is not None:
        return {"verdict": "PLAYLIST", **common, "selected": []}
    requested = info.get("requested_formats")
    if requested:
        selected = requested
    elif info.get("format_id") and info.get("protocol"):
        selected = [info]
    else:
        return {"verdict": "NOTHING_SELECTED", **common, "selected": []}
    chosen = [describe(entry) for entry in selected]
    pair = (
        len(selected) == 2
        and any(is_video_only(entry) for entry in selected)
        and any(is_audio_only(entry) for entry in selected)
    )
    sizes = [entry["bytes"] for entry in chosen]
    return {
        "verdict": "PAIR" if pair else "SINGLE_FILE",
        "total_bytes": None if None in sizes else sum(sizes),
        **common,
        "selected": chosen,
    }


def available_shapes(info: dict) -> dict:
    """Every offered format, grouped by protocol and kind, so a near miss is visible."""
    shapes: dict[str, int] = {}
    for entry in info.get("formats") or []:
        if is_audio_only(entry):
            kind = "audio-only"
        elif is_video_only(entry):
            kind = "video-only"
        else:
            kind = "combined"
        key = f"{kind} {entry.get('protocol')} {entry.get('ext')}"
        shapes[key] = shapes.get(key, 0) + 1
    return shapes


def runtime_arguments(runtime: str | None) -> list[str]:
    """No runtime found on PATH is ever used: none, or exactly the one given."""
    if not runtime:
        return ["--no-js-runtimes"]
    return ["--no-js-runtimes", "--js-runtimes", f"deno:{runtime}", *RUNTIME_WITHOUT_JIT]


def run_yt_dlp(
    executable: str, arguments: list[str], home: str, runtime: str | None
) -> subprocess.CompletedProcess:
    environment = {
        "HOME": home,
        "TMPDIR": home,
        "TEMP": home,
        "TMP": home,
        "YTDLP_NO_PLUGINS": "1",
    }
    if os.name == "nt":
        environment["SystemRoot"] = os.environ.get("SystemRoot", "")
    else:
        environment["PATH"] = "/usr/bin:/bin"
    return subprocess.run(
        [executable, *FIXED_ARGUMENTS, *runtime_arguments(runtime), *arguments],
        env=environment,
        capture_output=True,
        text=True,
        timeout=PHASE_TIMEOUT_SECONDS,
        check=False,
    )


def one_line(text: str, limit: int = 300) -> str:
    return " ".join(text.split())[:limit]


def search_one(executable: str, link: str, home: str, runtime: str | None) -> dict:
    result: dict = {"link": link}
    try:
        phase_one = run_yt_dlp(
            executable,
            [
                "-f",
                FORMAT_SELECTION,
                "--format-sort",
                FORMAT_ORDER,
                "--simulate",
                "--dump-single-json",
                "--",
                link,
            ],
            home,
            runtime,
        )
    except subprocess.TimeoutExpired:
        result.update(verdict="TIMEOUT")
        return result
    result["exit_code"] = phase_one.returncode
    if phase_one.returncode == 0:
        try:
            info = json.loads(phase_one.stdout)
        except json.JSONDecodeError:
            result.update(verdict="NOT_JSON")
            return result
        result.update(classify(info))
        result["offered"] = available_shapes(info)
        return result
    result["verdict"] = "REFUSED"
    result["error"] = one_line(phase_one.stderr) or f"exit {phase_one.returncode}, no error text"
    # The selection found nothing: read the page again without it, to see what is offered.
    if "format is not available" in phase_one.stderr:
        try:
            plain = run_yt_dlp(
                executable, ["--simulate", "--dump-single-json", "--", link], home, runtime
            )
        except subprocess.TimeoutExpired:
            return result
        if plain.returncode == 0:
            try:
                result["offered"] = available_shapes(json.loads(plain.stdout))
            except json.JSONDecodeError:
                pass
    return result


def main(argv: list[str]) -> int:
    if len(argv) not in (2, 3):
        print(__doc__)
        return 2
    executable = argv[1]
    runtime = argv[2] if len(argv) == 3 else None
    links = os.environ.get("CANDIDATES", "").split()
    if not links or len(links) > MAX_CANDIDATES:
        print(f"give between 1 and {MAX_CANDIDATES} candidates")
        return 2
    try:
        links = [check_candidate(link) for link in links]
    except CandidateRefused as refusal:
        print(f"refused: {refusal}")
        return 2
    results = []
    with tempfile.TemporaryDirectory(prefix="vsift-search-") as home:
        for link in links:
            results.append(search_one(executable, link, home, runtime))
    report = json.dumps(results, indent=2, sort_keys=True)
    print(report)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as handle:
            handle.write("```json\n" + report + "\n```\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

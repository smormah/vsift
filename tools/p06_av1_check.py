"""AV1 through a real FFmpeg build, as VSift reads it (the rehearsal of L-321's re-pin).

FFmpeg decodes AV1 with dav1d, which the build after `n9.1-7` moves from 1.5.5 to
1.6.0: a rewritten, mostly lock-free task scheduler, and errors reported that 1.5.5
dropped. VSift reads frames from AV1 and stops on a decoder's error (`-xerror`), and no
fixture of the corpus is AV1. So this makes two small clips with the build's own encoders, an
8-bit Matroska file by `libaom` and a 10-bit MP4 by `libsvtav1`, and shows for each:

- **the choice:** VSift's arguments pick `libdav1d`;
- **the pictures:** every decoded frame equals the one `libaom`, an independent decoder in
  the same build, gives, on each of many runs with VSift's two threads;
- **the commands:** VSift's probe, frame and candidate arguments succeed on it;
- **damage:** what each of several damaged copies does. That is compared with an earlier
  build when there is one, and only reported: a changed answer is for a person to read.
  A crash or a hang is a failure.

It does not cover real recordings, or macOS, whose build has no software AV1 decoder (L-216).
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
import re
import subprocess

from p06_caption_decoder_check import (
    READ_HEAD,
    _codecs,
    _last_line,
    _run,
    allowed_decoders,
    before_each_input,
    candidate_arguments,
    forced_input,
    frame_arguments,
    probe_arguments,
    restricted,
)


FRAMES = 60
#: Damaged copies: 48 bytes are inverted at each of these twentieths of the file.
DAMAGED_AT = range(3, 19, 2)
DAMAGED_BYTES = 48


@dataclass(frozen=True)
class Clip:
    """Two seconds of moving pictures: how it is made, and the demuxer VSift forces for it."""

    name: str
    encoder: str
    options: tuple[str, ...]
    demuxer: str
    #: Runs of one decode: a scheduling fault shows on some of them only.
    repeats: int


CLIPS = (
    # Four tiles, so more than one thread has work.
    Clip("av1-aom.mkv", "libaom-av1",
         ("-cpu-used", "8", "-tiles", "2x2", "-b:v", "600k", "-pix_fmt", "yuv420p", "-f", "matroska"),
         "matroska", 20),
    # Another encoder: a clip made and checked by libaom alone says little about other files.
    Clip("av1-svt.mp4", "libsvtav1",
         ("-preset", "10", "-crf", "35", "-pix_fmt", "yuv420p10le", "-f", "mp4"), "mov", 5),
)


def making_arguments(clip: Clip, path: Path) -> list[str]:
    return ["-hide_banner", "-nostdin", "-v", "error", "-f", "lavfi", "-i",
            f"testsrc2=size=640x360:rate=30:duration={FRAMES // 30}",
            "-c:v", clip.encoder, "-g", "30", *clip.options, str(path)]


def for_demuxer(arguments: list[str], demuxer: str) -> list[str]:
    """VSift's arguments, which the caption check builds for Matroska, for another demuxer."""
    if demuxer == "matroska":
        return arguments
    at = next(index for index in range(len(arguments) - 2)
              if arguments[index:index + 3:2] == ["-f", "-i"])
    # The decoder list is there already; what is left is what the demuxer adds.
    added = restricted(None, demuxer)
    return [*arguments[:at], *added, "-f", demuxer, *arguments[at + 2:]]


def decoding_arguments(path: Path, demuxer: str) -> list[str]:
    """Every frame's checksum, under the options VSift opens a source with."""
    return for_demuxer([*READ_HEAD, *forced_input(path, allowed_decoders()), "-map", "0:0",
                        "-f", "framemd5", "pipe:1"], demuxer)


def chosen_decoder(log: str) -> str | None:
    """The decoder FFmpeg's stream mapping names for an AV1 stream."""
    found = re.search(r"Stream #0:0 -> #0:0 \(av1 \(([A-Za-z0-9_.-]{1,64})\) -> ", log)
    return found.group(1) if found else None


def frame_lines(output: bytes) -> list[bytes]:
    return [line for line in output.splitlines() if line and not line.startswith(b"#")]


def crashed(exit_code: int) -> bool:
    """A signal on Linux, or a Windows exception's status, which is 0xC0000000 or more."""
    return exit_code < 0 or 0xC0000000 <= exit_code <= 0xCFFFFFFF


def damaged(content: bytes, twentieth: int) -> bytes:
    start = len(content) * twentieth // 20
    return content[:start] + bytes(byte ^ 0xFF for byte in content[start:start + DAMAGED_BYTES]) \
        + content[start + DAMAGED_BYTES:]


def _damage(ffmpeg: Path, clip: Clip, source: Path, work: Path) -> dict[int, tuple[int, int, str]]:
    """Exit code, frames and last words for each damaged copy."""
    seen = {}
    for twentieth in DAMAGED_AT:
        copy = work / f"damaged-{twentieth}-{clip.name}"
        copy.write_bytes(damaged(source.read_bytes(), twentieth))
        exit_code, output, log = _run(ffmpeg, decoding_arguments(copy, clip.demuxer), work)
        seen[twentieth] = exit_code, len(frame_lines(output)), _last_line(log)
    return seen


def _pictures(ffmpeg: Path, clip: Clip, source: Path, work: Path) -> list[str]:
    found = []
    arguments = decoding_arguments(source, clip.demuxer)
    exit_code, reference, log = _run(ffmpeg, before_each_input(arguments, ["-c:v", "libaom-av1"]), work)
    expected = frame_lines(reference)
    if exit_code != 0 or chosen_decoder(log) != "libaom-av1" or len(expected) != FRAMES:
        return [f"{clip.name}: libaom gave no reference: exit {exit_code}, "
                f"{len(expected)} frames, {_last_line(log)}"]
    different = 0
    for _ in range(clip.repeats):
        exit_code, output, log = _run(ffmpeg, arguments, work)
        if chosen_decoder(log) != "libdav1d":
            found.append(f"{clip.name}: VSift's arguments pick {chosen_decoder(log)}, not libdav1d")
            break
        different += exit_code != 0 or frame_lines(output) != expected
    print(f"{clip.name}: {FRAMES} frames, {clip.repeats} runs of libdav1d with two threads, "
          f"{different} unlike libaom's")
    if different:
        found.append(f"{clip.name}: {different} of {clip.repeats} libdav1d runs differ from libaom")
    return found


def _commands(tools: dict[str, Path], clip: Clip, source: Path, work: Path) -> list[str]:
    found, allowed = [], allowed_decoders()
    for name, tool, arguments in (
            ("probe", "ffprobe", probe_arguments(source, allowed, clip.demuxer)),
            ("frame", "ffmpeg", for_demuxer(frame_arguments(source, allowed), clip.demuxer)),
            ("candidates", "ffmpeg", for_demuxer(candidate_arguments(source, allowed), clip.demuxer))):
        exit_code, output, log = _run(tools[tool], arguments, work)
        print(f"{clip.name}, VSift's {name}: exit {exit_code}, {len(output)} bytes, "
              f"{log.count('Parsed_showinfo')} showinfo lines")
        if exit_code != 0 or not output:
            found.append(f"{clip.name}: VSift's {name} fails: {_last_line(log)}")
        elif name == "probe" and "av1" not in _codecs(output):
            found.append(f"{clip.name}: the probe does not name av1")
    return found


def _report_damage(clip: Clip, now: dict, before: dict) -> list[str]:
    found = []
    for twentieth, answer in now.items():
        print(f"{clip.name} damaged at {twentieth}/20: exit {answer[0]}, {answer[1]} frames, {answer[2]}")
        if before:
            old = before[twentieth]
            print(f"  the earlier build: exit {old[0]}, {old[1]} frames, {old[2]}"
                  f"{'' if old[:2] == answer[:2] else '  <- CHANGED'}")
        if crashed(answer[0]):
            found.append(f"{clip.name}: the copy damaged at {twentieth}/20 crashes the decoder")
    return found


def _check_clip(tools: dict[str, Path], clip: Clip, work: Path, earlier: Path | None) -> list[str]:
    ffmpeg, source = tools["ffmpeg"], work / clip.name
    exit_code, _, log = _run(ffmpeg, making_arguments(clip, source), work)
    if exit_code != 0:
        return [f"{clip.name} could not be made: {_last_line(log)}"]
    found = [*_pictures(ffmpeg, clip, source, work), *_commands(tools, clip, source, work)]
    now = _damage(ffmpeg, clip, source, work)
    return [*found, *_report_damage(clip, now, _damage(earlier, clip, source, work) if earlier else {})]


def check_av1(ffmpeg: Path, ffprobe: Path, work: Path, earlier: Path | None = None) -> list[str]:
    """Runs the whole check on one build and returns the problems found.

    `earlier` is the `ffmpeg` of an earlier build to compare the damaged copies with.
    """
    encoders = _run(ffmpeg, ["-hide_banner", "-encoders"], work)[1].decode("utf-8", "replace").split()
    found = []
    for clip in CLIPS:
        if clip.encoder not in encoders:
            print(f"{clip.name}: LEFT OUT, this build has no {clip.encoder}")
            continue
        try:
            found.extend(_check_clip({"ffmpeg": ffmpeg, "ffprobe": ffprobe}, clip, work, earlier))
        except subprocess.TimeoutExpired:
            found.append(f"{clip.name}: a run did not end in time")
    if CLIPS[0].encoder not in encoders:
        found.append(f"this build has no {CLIPS[0].encoder}, so nothing was compared")
    for problem in found:
        print(f"FAILED: {problem}")
    return found

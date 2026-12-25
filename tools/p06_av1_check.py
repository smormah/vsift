"""AV1 through a real FFmpeg build, as VSift reads it (the rehearsal of L-321's re-pin).

FFmpeg decodes AV1 with dav1d, which the build after `n9.1-7` moves from 1.5.5 to
1.6.0: a rewritten, mostly lock-free task scheduler, and errors reported that 1.5.5
dropped. VSift reads frames from AV1 and stops on a decoder's error (`-xerror`), and no
fixture of the corpus is AV1. So this makes a small clip with the build's own encoder and shows:

- **the choice:** VSift's arguments pick `libdav1d`;
- **the pictures:** every decoded frame equals the one `libaom`, an independent decoder in
  the same build, gives, on each of many runs with VSift's two threads;
- **the commands:** VSift's probe, frame and candidate arguments succeed on it;
- **damage:** what each of several damaged copies does. That is compared with an earlier
  build when there is one, and only reported: a changed answer is for a person to read.
  A crash or a hang is a failure.
"""

from __future__ import annotations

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
)


FRAMES = 60
#: Runs of one decode: a scheduling fault shows on some of them only.
REPEATS = 20
#: Damaged copies: 48 bytes are inverted at each of these twentieths of the file.
DAMAGED_AT = range(3, 19, 2)
DAMAGED_BYTES = 48


def making_arguments(clip: Path) -> list[str]:
    """Two seconds of moving pictures in four tiles, so more than one thread has work."""
    return ["-hide_banner", "-nostdin", "-v", "error", "-f", "lavfi", "-i",
            f"testsrc2=size=640x360:rate=30:duration={FRAMES // 30}", "-c:v", "libaom-av1", "-cpu-used", "8",
            "-tiles", "2x2", "-g", "30", "-b:v", "600k", "-pix_fmt", "yuv420p", "-f", "matroska", str(clip)]


def decoding_arguments(clip: Path) -> list[str]:
    """Every frame's checksum, under the options VSift opens a source with."""
    return [*READ_HEAD, *forced_input(clip, allowed_decoders()), "-map", "0:0", "-f", "framemd5", "pipe:1"]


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


def _damage(ffmpeg: Path, clip: Path, work: Path) -> dict[int, tuple[int, int, str]]:
    """Exit code, frames and last words for each damaged copy."""
    seen = {}
    for twentieth in DAMAGED_AT:
        copy = work / f"av1-damaged-{twentieth}.mkv"
        copy.write_bytes(damaged(clip.read_bytes(), twentieth))
        exit_code, output, log = _run(ffmpeg, decoding_arguments(copy), work)
        seen[twentieth] = exit_code, len(frame_lines(output)), _last_line(log)
    return seen


def _pictures(ffmpeg: Path, clip: Path, work: Path) -> list[str]:
    found = []
    arguments = decoding_arguments(clip)
    exit_code, reference, log = _run(ffmpeg, before_each_input(arguments, ["-c:v", "libaom-av1"]), work)
    expected = frame_lines(reference)
    if exit_code != 0 or chosen_decoder(log) != "libaom-av1" or len(expected) != FRAMES:
        return [f"libaom gave no reference: exit {exit_code}, {len(expected)} frames, {_last_line(log)}"]
    different = 0
    for _ in range(REPEATS):
        exit_code, output, log = _run(ffmpeg, arguments, work)
        if chosen_decoder(log) != "libdav1d":
            found.append(f"VSift's arguments pick {chosen_decoder(log)} for AV1, not libdav1d")
            break
        different += exit_code != 0 or frame_lines(output) != expected
    print(f"AV1: {FRAMES} frames, {REPEATS} runs of libdav1d with two threads, {different} unlike libaom's")
    if different:
        found.append(f"{different} of {REPEATS} libdav1d runs differ from libaom")
    return found


def _commands(tools: dict[str, Path], clip: Path, work: Path) -> list[str]:
    found, allowed = [], allowed_decoders()
    for name, tool, arguments in (("probe", "ffprobe", probe_arguments(clip, allowed)),
                                  ("frame", "ffmpeg", frame_arguments(clip, allowed)),
                                  ("candidates", "ffmpeg", candidate_arguments(clip, allowed))):
        exit_code, output, log = _run(tools[tool], arguments, work)
        print(f"AV1, VSift's {name}: exit {exit_code}, {len(output)} bytes, "
              f"{log.count('Parsed_showinfo') if tool == 'ffmpeg' else 0} showinfo lines")
        if exit_code != 0 or not output:
            found.append(f"VSift's {name} fails on AV1: {_last_line(log)}")
        elif name == "probe" and "av1" not in _codecs(output):
            found.append("the probe does not name av1")
    return found


def check_av1(ffmpeg: Path, ffprobe: Path, work: Path, earlier: Path | None = None) -> list[str]:
    """Runs the whole check on one build and returns the problems found.

    `earlier` is the `ffmpeg` of an earlier build to compare the damaged copies with.
    """
    clip = work / "av1.mkv"
    try:
        exit_code, _, log = _run(ffmpeg, making_arguments(clip), work)
        if exit_code != 0:
            return [f"the AV1 clip could not be made: {_last_line(log)}"]
        found = [*_pictures(ffmpeg, clip, work), *_commands({"ffmpeg": ffmpeg, "ffprobe": ffprobe}, clip, work)]
        now = _damage(ffmpeg, clip, work)
        before = _damage(earlier, clip, work) if earlier else {}
    except subprocess.TimeoutExpired:
        return ["an AV1 run did not end in time"]
    for twentieth, answer in now.items():
        print(f"AV1 damaged at {twentieth}/20: exit {answer[0]}, {answer[1]} frames, {answer[2]}")
        if before:
            old = before[twentieth]
            print(f"  the earlier build: exit {old[0]}, {old[1]} frames, {old[2]}"
                  f"{'' if old[:2] == answer[:2] else '  <- CHANGED'}")
        if crashed(answer[0]):
            found.append(f"the AV1 copy damaged at {twentieth}/20 crashes the decoder")
    for problem in found:
        print(f"FAILED: {problem}")
    return found

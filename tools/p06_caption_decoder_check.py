"""Which decoder the pinned FFmpeg builds pick for an ARIB caption stream (L-227).

The Linux and Windows builds link two decoders for that codec: `libaribcaption`,
and `libaribb24`, the library two records without a fix name. FFmpeg opens a
decoder for every subtitle stream while it reads an input's stream information,
in `ffprobe` and in `ffmpeg` alike, so a Matroska file that declares an
`S_ARIBSUB` track makes it choose one of the two.

How the choice is seen without running either library: with `-codec_whitelist`,
FFmpeg refuses a decoder outside the list before that decoder's own code runs,
and its message names the decoder it had picked. Each argument set VSift starts
FFmpeg or FFprobe with is run with a list that holds neither ARIB decoder, and
the name is read from the message. Two controls name `libaribb24` themselves;
unless the message then changes to that name, the check proves nothing.

Both P06 candidate smokes call `check_caption_decoder` on their pinned build.
The file is made here, by code, and is harmless: grey frames, silence and
captions of zero bytes. The argument sets repeat what the Rust adapter builds;
`test_p06_caption_decoder_check.py` reads that code and fails when they part.
"""

from __future__ import annotations

import json
from pathlib import Path
import re
import struct
import subprocess


AFFECTED = "libaribb24"
CAPTION_CODEC = "arib_caption"
#: What the synthetic file's own video and audio need, and neither ARIB decoder.
ALLOWED = "rawvideo,pcm_s16le"
TIMEOUT_SECONDS = 30
MAX_LOG_BYTES = 1_000_000

WIDTH, HEIGHT, FRAMES, FRAME_MILLIS, SAMPLE_RATE = 64, 48, 10, 100, 16_000


class Computed(str):
    """An argument VSift works out at run time, so its Rust code holds no literal of it."""


# --- The argument sets, as crates/vsift-infrastructure/src builds them ---

PROBE_ENTRIES = (
    "format=duration,start_time:format_tags=creation_time,com.apple.quicktime.creationdate:"
    "stream=index,codec_type,codec_name,time_base,start_pts,width,height:"
    "stream_tags=language,rotate:stream_side_data=rotation"
)
#: The start of every `ffmpeg` read, up to its seek.
READ_HEAD = ["-hide_banner", "-nostdin", "-loglevel", "info", "-nostats", "-xerror",
             "-max_alloc", "67108864", "-threads", "2"]
IMAGE_TAIL = ["-f", "image2pipe", "-vcodec", "png", "pipe:1"]
VIDEO_ONLY = ["-an", "-sn", "-dn", "-vf"]


def forced_input(source: Path) -> list[str]:
    return ["-protocol_whitelist", "file", "-f", Computed("matroska"), "-i", Computed(source)]


def probe_arguments(source: Path) -> list[str]:
    return ["-v", "error", "-hide_banner", "-max_alloc", "67108864",
            "-protocol_whitelist", "file", "-probesize", "5000000",
            "-analyzeduration", "5000000", "-f", Computed("matroska"),
            "-show_entries", PROBE_ENTRIES, "-of", "json", "-i", Computed(source)]


def frame_arguments(source: Path) -> list[str]:
    return [*READ_HEAD, "-copyts", "-ss", Computed("0.000000"), *forced_input(source),
            "-map", Computed("0:0"), *VIDEO_ONLY,
            Computed("select='gte(pts\\,0)*isnan(prev_selected_t)',showinfo"),
            "-frames:v", "1", "-fps_mode", "passthrough", *IMAGE_TAIL]


def candidate_arguments(source: Path) -> list[str]:
    return [*READ_HEAD, "-copyts", "-ss", Computed("0.000000"), "-t", Computed("1.000000"),
            *forced_input(source), "-map", Computed("0:0"), *VIDEO_ONLY,
            Computed("select='gte(t\\,0)*lt(t\\,1)',scale=64:36:flags=area,format=gray,showinfo"),
            "-fps_mode", "passthrough", "-frames:v", Computed("10"),
            "-f", "rawvideo", "-pix_fmt", "gray", "pipe:1"]


def evidence_head(source: Path) -> list[str]:
    return [*READ_HEAD, "-copyts", "-ss", Computed("0.000000"), "-t", Computed("2.000000"),
            *forced_input(source), "-map", Computed("0:0")]


def listing_tail() -> list[str]:
    return [*VIDEO_ONLY, Computed("select='gte(pts\\,0)*lt(pts\\,1000)',showinfo=checksum=0"),
            "-fps_mode", "passthrough", "-frames:v", Computed("10"), "-f", "null", "-"]


def image_tail() -> list[str]:
    return [*VIDEO_ONLY, Computed("select='eq(pts\\,0)',format=rgb24,showinfo=checksum=0"),
            "-fps_mode", "passthrough", "-frames:v", Computed("1"), *IMAGE_TAIL]


def audio_arguments(source: Path) -> list[str]:
    return [*READ_HEAD, *forced_input(source), "-map", Computed("0:1"),
            "-vn", "-sn", "-dn", "-t", Computed("1.000000"), "-af",
            Computed("aresample=16000,atrim=start=0:duration=1,ashowinfo"),
            "-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1"]


JOIN_HEAD = ["-nostdin", "-hide_banner", "-loglevel", "error"]
JOIN_TAIL = ["-map", "0:v:0", "-map", "1:a:0", "-c", "copy", "-map_metadata", "-1", "-f"]


def join_arguments(source: Path, output: Path) -> list[str]:
    return [*JOIN_HEAD, *forced_input(source), *forced_input(source), *JOIN_TAIL,
            Computed("matroska"), Computed(output)]


def argument_sets(source: Path, output: Path) -> dict[str, tuple[str, list[str]]]:
    """Every way VSift starts a media tool on a source: a name, the tool, its arguments."""
    return {
        "probe": ("ffprobe", probe_arguments(source)),
        "frame": ("ffmpeg", frame_arguments(source)),
        "candidates": ("ffmpeg", candidate_arguments(source)),
        "frame listing": ("ffmpeg", [*evidence_head(source), *listing_tail()]),
        "evidence images": ("ffmpeg", [*evidence_head(source), *image_tail()]),
        "audio": ("ffmpeg", audio_arguments(source)),
        "page join": ("ffmpeg", join_arguments(source, output)),
    }


def before_each_input(arguments: list[str], extra: list[str]) -> list[str]:
    """`arguments` with `extra` as options of every input (an option applies to the next `-i`)."""
    changed: list[str] = []
    for argument in arguments:
        if argument == "-i":
            changed.extend(extra)
        changed.append(argument)
    return changed


# --- The synthetic file ---

def _size(value: int) -> bytes:
    """An EBML size in eight bytes, which is always allowed."""
    return (value | 1 << 56).to_bytes(8, "big")


def _element(identifier: str, *parts: bytes) -> bytes:
    payload = b"".join(parts)
    return bytes.fromhex(identifier) + _size(len(payload)) + payload


def _number(value: int) -> bytes:
    return value.to_bytes(max(1, (value.bit_length() + 7) // 8), "big")


def _track(number: int, kind: int, codec: str, *parts: bytes) -> bytes:
    return _element("ae", _element("d7", _number(number)), _element("73c5", _number(number)),
                    _element("83", _number(kind)), _element("9c", _number(0)),
                    _element("86", codec.encode("ascii")), *parts)


def _block(track: int, millis: int, payload: bytes) -> bytes:
    return _element("a3", bytes([0x80 | track]), struct.pack(">hB", millis, 0x80), payload)


def caption_matroska() -> bytes:
    """One second of grey raw video, silence and an ARIB caption track, as Matroska.

    The caption track's three private bytes (component tag 0x30, data component
    0x0008) say "profile A", without which neither ARIB decoder would open.
    """
    header = _element("1a45dfa3", _element("4286", _number(1)), _element("42f7", _number(1)),
                      _element("42f2", _number(4)), _element("42f3", _number(8)),
                      _element("4282", b"matroska"), _element("4287", _number(4)),
                      _element("4285", _number(2)))
    info = _element("1549a966", _element("2ad7b1", _number(1_000_000)),
                    _element("4d80", b"vsift-test"), _element("5741", b"vsift-test"),
                    _element("4489", struct.pack(">d", FRAMES * FRAME_MILLIS)))
    tracks = _element(
        "1654ae6b",
        _track(1, 1, "V_UNCOMPRESSED",
               _element("e0", _element("b0", _number(WIDTH)), _element("ba", _number(HEIGHT)),
                        _element("2eb524", b"I420"))),
        _track(2, 2, "A_PCM/INT/LIT",
               _element("e1", _element("b5", struct.pack(">d", SAMPLE_RATE)),
                        _element("9f", _number(1)), _element("6264", _number(16)))),
        _track(3, 17, "S_ARIBSUB", _element("63a2", bytes([0x30, 0x00, 0x08]))),
    )
    picture = bytes([128]) * (WIDTH * HEIGHT * 3 // 2)
    silence = bytes(2 * SAMPLE_RATE * FRAME_MILLIS // 1000)
    blocks = []
    for index in range(FRAMES):
        at = index * FRAME_MILLIS
        blocks += [_block(1, at, picture), _block(2, at, silence), _block(3, at, bytes(16))]
    cluster = _element("1f43b675", _element("e7", _number(0)), *blocks)
    return header + _element("18538067", info, tracks, cluster)


# --- Running and judging ---

def refused_decoders(log: str) -> list[str]:
    """The decoders FFmpeg picked and then refused, by name."""
    return sorted(set(re.findall(r"Codec \(([A-Za-z0-9_.-]{1,64})\) not on whitelist", log)))


def problems(picked: dict[str, list[str]], controls: dict[str, list[str]]) -> list[str]:
    """What is wrong with the names seen; empty when no argument set picks the affected library."""
    found = []
    for name, decoders in picked.items():
        if AFFECTED in decoders:
            found.append(f"VSift's {name} arguments pick {AFFECTED}")
        elif not decoders:
            found.append(f"no decoder was named for VSift's {name} arguments")
    for name, decoders in controls.items():
        if decoders != [AFFECTED]:
            found.append(f"the {name} control names {AFFECTED} and the message names "
                         f"{', '.join(decoders) or 'nothing'}")
    return found


def _run(tool: Path, arguments: list[str], work: Path) -> tuple[int, str, str]:
    """One bounded run without a shell: its exit code, and the start of its output and its log."""
    output, log = work / "caption-output.bin", work / "caption-log.txt"
    with output.open("wb") as out, log.open("wb") as err:
        done = subprocess.run([str(tool), *map(str, arguments)], cwd=work, stdin=subprocess.DEVNULL,
                              stdout=out, stderr=err, timeout=TIMEOUT_SECONDS, shell=False, check=False)
    texts = []
    for path in (output, log):
        with path.open("rb") as stream:
            texts.append(stream.read(MAX_LOG_BYTES).decode("utf-8", errors="replace"))
    return done.returncode, texts[0], texts[1]


def check_caption_decoder(ffmpeg: Path, ffprobe: Path, work: Path) -> list[str]:
    """Runs the check on one build, prints what each run named, and returns the problems found."""
    source, joined = work / "arib-caption.mkv", work / "arib-joined.mkv"
    source.write_bytes(caption_matroska())
    tools = {"ffmpeg": ffmpeg, "ffprobe": ffprobe}
    restriction = ["-codec_whitelist", ALLOWED]
    picked: dict[str, list[str]] = {}
    controls: dict[str, list[str]] = {}
    found: list[str] = []
    try:
        for name, (tool, arguments) in argument_sets(source, joined).items():
            # As VSift runs it, for whether a file with such a track is read at all.
            joined.unlink(missing_ok=True)
            plain, output, _ = _run(tools[tool], arguments, work)
            if name == "probe":
                codecs = [stream.get("codec_name") for stream in json.loads(output or "{}").get("streams", [])]
                if CAPTION_CODEC not in codecs:
                    found.append("the synthetic file's caption stream was not read as ARIB captions")
            joined.unlink(missing_ok=True)
            exit_code, _, log = _run(tools[tool], before_each_input(arguments, restriction), work)
            picked[name] = refused_decoders(log)
            print(f"arib caption decoder, {name} ({tool}): picks {', '.join(picked[name]) or 'none named'}; "
                  f"exit {plain} as VSift runs it, {exit_code} with both ARIB decoders refused")
        for tool, arguments in (("ffprobe", probe_arguments(source)), ("ffmpeg", frame_arguments(source))):
            named = before_each_input(arguments, ["-c:s", AFFECTED, *restriction])
            controls[tool] = refused_decoders(_run(tools[tool], named, work)[2])
            print(f"arib caption decoder, control naming {AFFECTED} ({tool}): "
                  f"picks {', '.join(controls[tool]) or 'none named'}")
    except subprocess.TimeoutExpired:
        return [*found, f"a caption decoder run did not end within {TIMEOUT_SECONDS} s"]
    except ValueError:
        return [*found, "the probe's answer about the synthetic file was not JSON"]
    return [*found, *problems(picked, controls)]

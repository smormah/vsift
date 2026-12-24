"""VSift's decoder list against a real FFmpeg build, and the library it blocks (L-227).

The Linux and Windows builds link two decoders for ARIB captions: `libaribcaption`,
and `libaribb24`, the library two records without a fix name. FFmpeg opens a
decoder for every subtitle stream while it reads an input's stream information,
in `ffprobe` and in `ffmpeg` alike, so a Matroska file that declares an
`S_ARIBSUB` track makes it choose one of the two. VSift therefore gives every
input `-codec_whitelist` with every known decoder but `libaribb24`
(`ffmpeg_media/decoder_list.rs`, which this check reads).

What it shows on one build:

- **nothing is missing:** every decoder the build has is in the list, except the
  blocked one;
- **the block holds:** each argument set VSift uses, with `libaribb24` named on
  the command line for a caption track, is refused with that name; the probe
  without VSift's list, their control, opens it;
- **the build's own choice:** with neither ARIB decoder allowed, the refusal
  names the one FFmpeg had picked, for a caption track and for one that declares
  another track type;
- **nothing else changes:** VSift's argument sets give the same exit code and the
  same output with and without the list, and so does the probe of ordinary files
  with other kinds of streams.

FFprobe itself cannot open the file whose caption codec sits on a metadata track
(seen on both builds on 2026-12-24, with and without the list). FFmpeg leaves the
type and the ARIB profile of such a track unknown, so it does open the caption
decoder it prefers, whose own code then stops for want of a profile. So there both
runs have to fail for that reason and alike, and that file is no proof of the block.

`-codec_whitelist` refuses a decoder before that decoder's own code runs, so only
the control opens `libaribb24`: once, on the harmless file below. One is enough,
because each refusal names the library its command had reached, and FFprobe, unlike
`ffmpeg`, fails when a decoder does not open.

Both P06 candidate smokes call `check_caption_decoder` on their pinned build, and
`p13_macos_decoder_check.py` runs the parts that apply to the macOS one, which
links neither library. The caption file is made here, by code, and is harmless:
grey frames, silence and captions of zero bytes. The argument sets repeat what
the Rust adapter builds; `test_p06_caption_decoder_check.py` reads that code and
fails when they part.
"""

from __future__ import annotations

import json
from pathlib import Path
import re
import struct
import subprocess


AFFECTED = "libaribb24"
OTHER = "libaribcaption"
CAPTION_CODEC = "arib_caption"
# How the preferred caption decoder stops on a track that does not declare subtitles.
NO_PROFILE = "Unknown or unsupported profile set"
DECODER_LIST = (Path(__file__).resolve().parents[1]
                / "crates/vsift-infrastructure/src/ffmpeg_media/decoder_list.rs")
TIMEOUT_SECONDS = 30
MAX_LOG_BYTES = 1_000_000

WIDTH, HEIGHT, FRAMES, FRAME_MILLIS, SAMPLE_RATE = 64, 48, 10, 100, 16_000


class Computed(str):
    """An argument VSift works out at run time, so its Rust code holds no literal of it."""


def allowed_decoders() -> str:
    """The value of `-codec_whitelist` in VSift's own code, its only home."""
    code = DECODER_LIST.read_text(encoding="utf-8")
    start = code.index("pub(crate) const ALLOWED_DECODERS: &str = concat!(")
    lines = code[start:code.index("\n);", start)].splitlines()[1:]
    return "".join(line.strip().removesuffix(",").strip('"') for line in lines
                   if not line.strip().startswith("//"))


def without(decoders: str, *names: str) -> str:
    return ",".join(name for name in decoders.split(",") if name not in names)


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


def restricted(decoders: str | None, demuxer: str) -> list[str]:
    """What `restrict_input` adds; no decoder list when `decoders` is `None`, for comparison."""
    options = [] if decoders is None else ["-codec_whitelist", decoders]
    if demuxer == "mov":
        options += ["-enable_drefs", "0", "-use_absolute_path", "0"]
    return [Computed(option) for option in options]


def forced_input(source: Path, decoders: str | None) -> list[str]:
    return ["-protocol_whitelist", "file", *restricted(decoders, "matroska"),
            "-f", Computed("matroska"), "-i", Computed(source)]


def probe_arguments(source: Path, decoders: str | None, demuxer: str = "matroska") -> list[str]:
    return ["-v", "error", "-hide_banner", "-max_alloc", "67108864",
            "-protocol_whitelist", "file", "-probesize", "5000000",
            "-analyzeduration", "5000000", *restricted(decoders, demuxer), "-f", Computed(demuxer),
            "-show_entries", PROBE_ENTRIES, "-of", "json", "-i", Computed(source)]


def frame_arguments(source: Path, decoders: str | None) -> list[str]:
    return [*READ_HEAD, "-copyts", "-ss", Computed("0.000000"), *forced_input(source, decoders),
            "-map", Computed("0:0"), *VIDEO_ONLY,
            Computed("select='gte(pts\\,0)*isnan(prev_selected_t)',showinfo"),
            "-frames:v", "1", "-fps_mode", "passthrough", *IMAGE_TAIL]


def candidate_arguments(source: Path, decoders: str | None) -> list[str]:
    return [*READ_HEAD, "-copyts", "-ss", Computed("0.000000"), "-t", Computed("1.000000"),
            *forced_input(source, decoders), "-map", Computed("0:0"), *VIDEO_ONLY,
            Computed("select='gte(t\\,0)*lt(t\\,1)',scale=64:36:flags=area,format=gray,showinfo"),
            "-fps_mode", "passthrough", "-frames:v", Computed("10"),
            "-f", "rawvideo", "-pix_fmt", "gray", "pipe:1"]


def evidence_head(source: Path, decoders: str | None) -> list[str]:
    return [*READ_HEAD, "-copyts", "-ss", Computed("0.000000"), "-t", Computed("2.000000"),
            *forced_input(source, decoders), "-map", Computed("0:0")]


def listing_tail() -> list[str]:
    return [*VIDEO_ONLY, Computed("select='gte(pts\\,0)*lt(pts\\,1000)',showinfo=checksum=0"),
            "-fps_mode", "passthrough", "-frames:v", Computed("10"), "-f", "null", "-"]


def image_tail() -> list[str]:
    return [*VIDEO_ONLY, Computed("select='eq(pts\\,0)',format=rgb24,showinfo=checksum=0"),
            "-fps_mode", "passthrough", "-frames:v", Computed("1"), *IMAGE_TAIL]


def audio_arguments(source: Path, decoders: str | None) -> list[str]:
    return [*READ_HEAD, *forced_input(source, decoders), "-map", Computed("0:1"),
            "-vn", "-sn", "-dn", "-t", Computed("1.000000"), "-af",
            Computed("aresample=16000,atrim=start=0:duration=1,ashowinfo"),
            "-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1"]


JOIN_HEAD = ["-nostdin", "-hide_banner", "-loglevel", "error"]
JOIN_TAIL = ["-map", "0:v:0", "-map", "1:a:0", "-c", "copy", "-map_metadata", "-1", "-f"]


def join_arguments(source: Path, output: Path, decoders: str | None) -> list[str]:
    return [*JOIN_HEAD, *forced_input(source, decoders), *forced_input(source, decoders), *JOIN_TAIL,
            Computed("matroska"), Computed(output)]


def argument_sets(source: Path, output: Path, decoders: str | None) -> dict[str, tuple[str, list[str]]]:
    """Every way VSift starts a media tool on a source: a name, the tool, its arguments."""
    return {
        "probe": ("ffprobe", probe_arguments(source, decoders)),
        "frame": ("ffmpeg", frame_arguments(source, decoders)),
        "candidates": ("ffmpeg", candidate_arguments(source, decoders)),
        "frame listing": ("ffmpeg", [*evidence_head(source, decoders), *listing_tail()]),
        "evidence images": ("ffmpeg", [*evidence_head(source, decoders), *image_tail()]),
        "audio": ("ffmpeg", audio_arguments(source, decoders)),
        "page join": ("ffmpeg", join_arguments(source, output, decoders)),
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


SUBTITLE_TRACK, METADATA_TRACK = 0x11, 0x21


def caption_matroska(caption_track_type: int = SUBTITLE_TRACK) -> bytes:
    """One second of grey raw video, silence and an ARIB caption track, as Matroska.

    A track that declares another type than its codec's keeps that codec, and a
    decoder option for subtitles only (`-codec_whitelist:s`) would not cover it.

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
        _track(3, caption_track_type, "S_ARIBSUB", _element("63a2", bytes([0x30, 0x00, 0x08]))),
    )
    picture = bytes([128]) * (WIDTH * HEIGHT * 3 // 2)
    silence = bytes(2 * SAMPLE_RATE * FRAME_MILLIS // 1000)
    blocks = []
    for index in range(FRAMES):
        at = index * FRAME_MILLIS
        blocks += [_block(1, at, picture), _block(2, at, silence), _block(3, at, bytes(16))]
    cluster = _element("1f43b675", _element("e7", _number(0)), *blocks)
    return header + _element("18538067", info, tracks, cluster)


# --- Ordinary files, which the list must not change ---

CAPTION_TEXT = "1\n00:00:00,000 --> 00:00:00,900\nA line\n"


def ordinary_files(work: Path) -> dict[str, tuple[str, list[str], set[str]]]:
    """Small files with other kinds of streams, as one build makes them itself.

    A name: the demuxer VSift forces for it, the arguments that make it, and the
    codecs its probe must name.
    """
    picture = ["-f", "lavfi", "-i", "testsrc=size=64x48:rate=10:duration=1"]
    tone = ["-f", "lavfi", "-i", "sine=duration=1"]
    captions = ["-i", str(work / "ordinary.srt")]
    cover = ["-f", "lavfi", "-i", "color=c=gray:size=32x32:rate=1:duration=1"]
    first_three = ["-map", "0:v", "-map", "1:a", "-map", "2:s"]
    return {
        "ordinary.mov": ("mov", [*picture, *tone, *captions, *first_three, "-c:v", "prores_ks",
                                 "-c:a", "ac3", "-c:s", "mov_text"], {"prores", "ac3", "mov_text"}),
        "ordinary.mkv": ("matroska", [*picture, *tone, *captions, *first_three, "-c:v", "mpeg4",
                                      "-c:a", "ac3", "-c:s", "subrip"], {"mpeg4", "ac3", "subrip"}),
        "cover.mp4": ("mov", [*picture, *tone, *cover, "-map", "0:v", "-map", "1:a", "-map", "2:v",
                              "-c:v:0", "mpeg4", "-c:a", "aac", "-c:v:1", "mjpeg", "-pix_fmt:v:1", "yuvj420p",
                              "-frames:v:1", "1", "-disposition:v:1", "attached_pic"], {"mpeg4", "aac", "mjpeg"}),
    }


# --- Running and judging ---

def refused_decoders(log: str) -> list[str]:
    """The decoders FFmpeg picked and then refused, by name."""
    return sorted(set(re.findall(r"Codec \(([A-Za-z0-9_.-]{1,64})\) not on whitelist", log)))


def listed_decoders(output: str) -> list[str]:
    """The names in what `-decoders` prints: the second column under its rule."""
    _, _, table = output.partition(" ------")
    return [line.split()[1] for line in table.splitlines() if len(line.split()) > 1]


def missing_decoders(built: list[str], allowed: str) -> list[str]:
    """What a build can decode and the list leaves out, beside the blocked library."""
    return sorted(set(built) - set(allowed.split(",")) - {AFFECTED})


def choice_problems(picked: dict[str, list[str]]) -> list[str]:
    """What is wrong with the names a build chose with neither ARIB decoder allowed."""
    found = []
    for name, decoders in picked.items():
        if AFFECTED in decoders:
            found.append(f"VSift's {name} arguments would pick {AFFECTED} without the block")
        elif not decoders:
            found.append(f"no decoder was named for VSift's {name} arguments")
    return found


def block_problems(name: str, tool: str, exit_code: int, refused: list[str]) -> list[str]:
    """What is wrong with one command that names the affected library under VSift's own list."""
    found = []
    if refused != [AFFECTED]:
        found.append(f"{name} names {AFFECTED} under VSift's list and the refusal names "
                     f"{', '.join(refused) or 'nothing'}")
    if tool == "ffprobe" and exit_code == 0:
        found.append(f"{name} names {AFFECTED} under VSift's list and the probe succeeded")
    return found


def control_problems(exit_code: int, refused: list[str]) -> list[str]:
    """What is wrong with the probe that names the affected library without VSift's list."""
    if (exit_code, refused) == (0, []):
        return []
    return [f"the control, a probe without VSift's list, did not open {AFFECTED}"]


def stopped_without_a_profile(log: str) -> bool:
    """Whether the preferred decoder says so itself; the address in its brackets changes on every run."""
    return re.search(rf"\[{re.escape(OTHER)} @ [^\]]*\] {re.escape(NO_PROFILE)}", log) is not None


def metadata_track_problems(name: str, label: str, runs: list[tuple[int, str]]) -> list[str]:
    """What is wrong with one command's two runs, by exit code and log, on the metadata track.

    FFprobe has to fail there, and a run that fails has to do so in the preferred
    decoder for want of a profile: two that fail alike for another reason show nothing.
    """
    found = []
    if name == "probe" and any(exit_code == 0 for exit_code, _ in runs):
        found.append(f"the probe opens the {label}, which it was seen to refuse")
    for exit_code, log in runs:
        if exit_code != 0 and not stopped_without_a_profile(log):
            found.append(f"{name} fails on the {label} for another reason: {_last_line(log)}")
    return found


def _last_line(log: str) -> str:
    """What a failed run said last, short enough for a report."""
    lines = [line.strip() for line in log.splitlines() if line.strip()]
    return lines[-1][:200] if lines else "nothing"


def _run(tool: Path, arguments: list[str], work: Path) -> tuple[int, bytes, str]:
    """One bounded run without a shell: its exit code, and the start of its output and its log."""
    output, log = work / "caption-output.bin", work / "caption-log.txt"
    with output.open("wb") as out, log.open("wb") as err:
        done = subprocess.run([str(tool), *map(str, arguments)], cwd=work, stdin=subprocess.DEVNULL,
                              stdout=out, stderr=err, timeout=TIMEOUT_SECONDS, shell=False, check=False)
    kept = []
    for path in (output, log):
        with path.open("rb") as stream:
            kept.append(stream.read(MAX_LOG_BYTES))
    return done.returncode, kept[0], kept[1].decode("utf-8", errors="replace")


def _codecs(probe: bytes) -> set[str]:
    """The codecs a probe names; none when its answer is not JSON, as a failed FFprobe's is not."""
    try:
        streams = json.loads(probe or b"{}").get("streams", [])
    except ValueError:
        return set()
    return {stream.get("codec_name") for stream in streams}


def check_names(tools: dict[str, Path], work: Path) -> list[str]:
    """Every decoder of both programs is in VSift's list, except the blocked one."""
    allowed, found = allowed_decoders(), []
    for tool, path in tools.items():
        built = listed_decoders(_run(path, ["-hide_banner", "-decoders"], work)[1].decode("utf-8", "replace"))
        missing = missing_decoders(built, allowed)
        print(f"decoder list, {tool}: the build has {len(built)} decoders, {AFFECTED} "
              f"{'among them' if AFFECTED in built else 'not among them'}; "
              f"missing from VSift's {len(allowed.split(','))}: {', '.join(missing) or 'none'}")
        if not built:
            found.append(f"{tool} listed no decoders")
        if missing:
            found.append(f"VSift's list leaves out {', '.join(missing)}, which {tool} has")
    return found


def check_ordinary_files(tools: dict[str, Path], work: Path) -> list[str]:
    """The probe of files with other kinds of streams is the same with and without the list."""
    allowed, found = allowed_decoders(), []
    (work / "ordinary.srt").write_text(CAPTION_TEXT, encoding="utf-8")
    for name, (demuxer, making, codecs) in ordinary_files(work).items():
        source = work / name
        made, _, log = _run(tools["ffmpeg"], ["-hide_banner", "-nostdin", "-v", "error", *making, str(source)], work)
        if made != 0:
            found.append(f"{name} could not be made: {log[:300]!r}")
            continue
        plain, expected, _ = _run(tools["ffprobe"], probe_arguments(source, None, demuxer), work)
        listed, output, log = _run(tools["ffprobe"], probe_arguments(source, allowed, demuxer), work)
        same = (plain, expected) == (0, output) and listed == 0
        print(f"decoder list, {name} ({', '.join(sorted(codecs))}): exit {plain} without the list and "
              f"{listed} with it; the probe's answer is {'the same' if same else 'NOT the same'}")
        if not same or refused_decoders(log):
            found.append(f"the probe of {name} changes with VSift's list")
        elif not codecs <= _codecs(output):
            found.append(f"the probe of {name} does not name {', '.join(sorted(codecs - _codecs(output)))}")
    return found


def _check_argument_sets(tools: dict[str, Path], work: Path, label: str, track_type: int) -> list[str]:
    """Each argument set on one synthetic caption file: the same with the list, and what it picks.

    A file that declares a caption track must also open and be read as one; on
    the metadata track a run may only fail in the preferred decoder, for want of a profile.
    """
    allowed, found = allowed_decoders(), []
    neither = without(allowed, OTHER)
    source, joined = work / f"arib-{track_type}.mkv", work / "arib-joined.mkv"
    source.write_bytes(caption_matroska(track_type))
    picked: dict[str, list[str]] = {}

    def run(name: str, decoders: str | None) -> tuple[int, bytes, str]:
        tool, arguments = argument_sets(source, joined, decoders)[name]
        joined.unlink(missing_ok=True)
        exit_code, output, log = _run(tools[tool], arguments, work)
        if name == "page join" and exit_code == 0:
            # The file it writes holds random track numbers, so its probe is compared.
            output = _run(tools["ffprobe"], probe_arguments(joined, None), work)[1]
        return exit_code, output, log

    for name in argument_sets(source, joined, None):
        plain, expected, plain_log = run(name, None)
        listed, output, log = run(name, allowed)
        picked[name] = refused_decoders(run(name, neither)[2])
        same = (plain, expected) == (listed, output)
        print(f"{label}, {name}: exit {plain} without the list and {listed} as VSift runs it, "
              f"{'the same' if same else 'NOT the same'} output; with neither ARIB decoder allowed "
              f"the refusal names {', '.join(picked[name]) or 'none'}")
        if plain != 0:
            print(f"{label}, {name}: without the list it ends with: {_last_line(plain_log)}")
        if not same or refused_decoders(log):
            found.append(f"VSift's list changes {name} on the {label}")
        if track_type != SUBTITLE_TRACK:
            found.extend(metadata_track_problems(name, label, [(plain, plain_log), (listed, log)]))
            continue
        if listed != 0:
            found.append(f"{name} does not open the {label}")
        if name == "probe" and CAPTION_CODEC not in _codecs(output):
            found.append(f"the caption stream of the {label} was not read as ARIB captions")
    if track_type != SUBTITLE_TRACK and any(picked.values()):
        # Which commands reach a decoder there is FFmpeg's affair; one that does must not pick it.
        picked = {name: decoders for name, decoders in picked.items() if decoders}
    return [*found, *choice_problems(picked)]


def _check_the_block(tools: dict[str, Path], work: Path) -> list[str]:
    """Each argument set, as VSift runs it, with the affected library named for the captions."""
    source, joined = work / f"arib-{SUBTITLE_TRACK}.mkv", work / "arib-blocked.mkv"
    found = []

    def naming_it(tool: str, arguments: list[str]) -> tuple[int, list[str]]:
        joined.unlink(missing_ok=True)
        exit_code, _, log = _run(tools[tool], before_each_input(arguments, ["-c:s", AFFECTED]), work)
        return exit_code, refused_decoders(log)

    for name, (tool, arguments) in argument_sets(source, joined, allowed_decoders()).items():
        exit_code, refused = naming_it(tool, arguments)
        print(f"naming {AFFECTED}, {name}, as VSift runs it: exit {exit_code}, "
              f"refused {', '.join(refused) or 'nothing'}")
        found.extend(block_problems(name, tool, exit_code, refused))
    exit_code, refused = naming_it("ffprobe", probe_arguments(source, None))
    print(f"naming {AFFECTED}, the control (a probe without VSift's list): exit {exit_code}, "
          f"refused {', '.join(refused) or 'nothing'}")
    return [*found, *control_problems(exit_code, refused)]


def check_caption_decoder(ffmpeg: Path, ffprobe: Path, work: Path) -> list[str]:
    """Runs the whole check on one build that links both libraries, and returns the problems found.

    Its callers reject the build when there is any, so a failed part always fails the run.
    """
    tools = {"ffmpeg": ffmpeg, "ffprobe": ffprobe}
    parts = [
        ("decoder names", lambda: check_names(tools, work)),
        ("ordinary files", lambda: check_ordinary_files(tools, work)),
        ("caption track", lambda: _check_argument_sets(tools, work, "caption track", SUBTITLE_TRACK)),
        ("metadata track", lambda: _check_argument_sets(
            tools, work, "caption codec on a metadata track", METADATA_TRACK)),
        ("the block", lambda: _check_the_block(tools, work)),
    ]
    found = []
    for part, run_part in parts:
        try:
            found.extend(run_part())
        except subprocess.TimeoutExpired:
            # The parts after it still run, so one report shows them all.
            found.append(f"{part}: a decoder run did not end within {TIMEOUT_SECONDS} s")
    for problem in found:
        print(f"FAILED: {problem}")
    return found

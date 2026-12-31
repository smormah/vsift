"""THROWAWAY BRANCH ONLY (Q20, never merged): engine F of the domain-terms experiment.

Engine F is faster-whisper 1.2.1 at the settings the planner's private note records
(Q20 step 1): the `small` model on the CPU in int8, the whole file decoded to 16 kHz mono
16-bit PCM by FFmpeg, Silero VAD on, the previous text carried as the prompt into every
window, one language detected for the file. It runs on a disposable hosted runner only,
from the job of `.github/workflows/p14-real-media.yml` (mode q20-engine-f), never on a
person's machine, and nothing of it is shipped.

``fetch-model``  Download the pinned model files over HTTPS by repository revision
                 (User-Agent vsift-maintenance-check, no token), bounded by their pinned
                 sizes, and verify each against its pin: SHA-256 where the metadata gives
                 one, otherwise the Git blob SHA-1, only when that is accepted explicitly.
``run``          Transcribe every item of the plan `q20_write_plan` wrote, under each
                 variant: F0 the recorded call; F1 F0 with the item's true terms as the
                 initial prompt; F2 VAD off; F3 previous text not carried; F4 float32
                 instead of int8. Each answer is written under the output folder, which
                 stays on the runner; the log gets counts and times only, never text.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import urllib.request
import wave

USER_AGENT = "vsift-maintenance-check"
CHUNK = 1024 * 1024
VARIANTS = ("F0", "F1", "F2", "F3", "F4")


class EngineFError(Exception):
    """A pin, a download or a run did not hold."""


def git_blob_sha1(path: Path) -> str:
    digest = hashlib.sha1(f"blob {path.stat().st_size}\0".encode("ascii"))  # noqa: S324 - Git's object id
    with path.open("rb") as handle:
        while block := handle.read(CHUNK):
            digest.update(block)
    return digest.hexdigest()


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        while block := handle.read(CHUNK):
            digest.update(block)
    return digest.hexdigest()


def download(url: str, target: Path, size: int) -> None:
    """Fetch `url` over HTTPS into `target`, refusing more than `size` bytes."""
    if not url.startswith("https://"):
        raise EngineFError(f"refusing a download that is not HTTPS: {url}")
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    received = 0
    with urllib.request.urlopen(request, timeout=120) as response, target.open("xb") as sink:  # noqa: S310
        if not response.geturl().startswith("https://"):
            raise EngineFError("a redirect left HTTPS")
        while block := response.read(CHUNK):
            received += len(block)
            if received > size:
                raise EngineFError(f"{target.name} is larger than its pinned {size} bytes")
            sink.write(block)
    if received != size:
        raise EngineFError(f"{target.name} has {received} bytes, not its pinned {size}")


def fetch_model(pins_path: Path, destination: Path, accept_blob_sha1: bool) -> None:
    pins = json.loads(pins_path.read_text(encoding="utf-8"))
    unpinned = [entry["path"] for entry in pins["files"] if not entry["sha256"]]
    if unpinned and not accept_blob_sha1:
        raise EngineFError(
            "no SHA-256 in the metadata for " + ", ".join(unpinned)
            + "; they can be verified only by size and Git blob SHA-1, which this dispatch did not accept")
    destination.mkdir(parents=True, exist_ok=False)
    for entry in pins["files"]:
        name = entry["path"]
        if "/" in name or name.startswith("."):
            raise EngineFError(f"unexpected model file name {name!r}")
        url = f"https://huggingface.co/{pins['repository']}/resolve/{pins['revision']}/{name}"
        target = destination / name
        download(url, target, entry["bytes"])
        actual = sha256(target)
        if entry["sha256"]:
            if actual != entry["sha256"]:
                raise EngineFError(f"{name} has SHA-256 {actual}, not its pinned {entry['sha256']}")
            how = "SHA-256 pin"
        else:
            blob = git_blob_sha1(target)
            if blob != entry["git_blob_sha1"]:
                raise EngineFError(f"{name} has Git blob SHA-1 {blob}, not its pinned {entry['git_blob_sha1']}")
            how = "size and Git blob SHA-1 pin"
        print(f"Q20 engine F model {name}: {entry['bytes']} bytes, verified by {how}; SHA-256 {actual}")


def decode(ffmpeg: str, media: Path, wav_path: Path) -> float:
    """The whole file as 16 kHz mono 16-bit PCM, as the recorded settings decode it."""
    subprocess.run(
        [ffmpeg, "-y", "-hide_banner", "-loglevel", "error", "-nostdin", "-i", str(media), "-vn",
         "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le", str(wav_path)],
        check=True, stdin=subprocess.DEVNULL, timeout=1800)
    with wave.open(str(wav_path), "rb") as handle:
        return handle.getnframes() / handle.getframerate()


def options(variant: str, item: dict) -> dict | None:
    """The transcribe() arguments of `variant` for `item`, or None when it does not apply."""
    if variant == "F1":
        if not item["true_terms"]:
            return None
        return {"vad_filter": True, "initial_prompt": ", ".join(item["true_terms"])}
    if variant == "F2":
        return {"vad_filter": False}
    if variant == "F3":
        return {"vad_filter": True, "condition_on_previous_text": False}
    return {"vad_filter": True}


def run(plan_path: Path, model_dir: Path, ffmpeg: str, output: Path, variants: list[str]) -> None:
    os.environ.setdefault("HF_HUB_OFFLINE", "1")
    os.environ.setdefault("HF_HUB_DISABLE_TELEMETRY", "1")
    from faster_whisper import WhisperModel  # Imported late: the environment above comes first.

    unknown = [variant for variant in variants if variant not in VARIANTS]
    if unknown:
        raise EngineFError(f"unknown variants {unknown}")
    items = json.loads(plan_path.read_text(encoding="utf-8"))["items"]
    models = {}
    for compute in sorted({"float32" if variant == "F4" else "int8" for variant in variants}):
        models[compute] = WhisperModel(str(model_dir), device="cpu", compute_type=compute,
                                       local_files_only=True)
    with tempfile.TemporaryDirectory(prefix="vsift-q20-engine-f-") as temporary:
        for item in items:
            wav_path = Path(temporary) / "item.wav"
            duration = decode(ffmpeg, Path(item["path"]), wav_path)
            for variant in variants:
                arguments = options(variant, item)
                if arguments is None:
                    continue
                model = models["float32" if variant == "F4" else "int8"]
                started = time.monotonic()
                segments, info = model.transcribe(str(wav_path), **arguments)
                kept = [{"start": segment.start, "end": segment.end, "text": segment.text.strip()}
                        for segment in segments if segment.text.strip()]
                seconds = time.monotonic() - started
                target = output / variant / f"{item['key']}.json"
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(json.dumps({"segments": kept, "seconds": seconds, "duration_s": duration,
                                              "language": info.language}), encoding="utf-8")
                print(f"Q20 engine F {variant} {item['key']}: segments {len(kept)}, "
                      f"{seconds:.1f} s for {duration:.1f} s of media", flush=True)
            wav_path.unlink()


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    fetch_command = commands.add_parser("fetch-model", help="download and verify the pinned model")
    fetch_command.add_argument("--pins", required=True, type=Path)
    fetch_command.add_argument("--dest", required=True, type=Path, help="a folder that does not exist yet")
    fetch_command.add_argument("--accept-blob-sha1", action="store_true",
                               help="verify files without a SHA-256 pin by size and Git blob SHA-1")
    run_command = commands.add_parser("run", help="transcribe the plan's items under each variant")
    run_command.add_argument("--plan", required=True, type=Path)
    run_command.add_argument("--model-dir", required=True, type=Path)
    run_command.add_argument("--ffmpeg", required=True, help="explicit trusted FFmpeg executable path")
    run_command.add_argument("--out", required=True, type=Path)
    run_command.add_argument("--variants", default=" ".join(VARIANTS))
    args = parser.parse_args(argv)
    try:
        if args.command == "fetch-model":
            fetch_model(args.pins, args.dest, args.accept_blob_sha1)
        else:
            run(args.plan, args.model_dir.resolve(strict=True), str(Path(args.ffmpeg).resolve(strict=True)),
                args.out, args.variants.split())
    except EngineFError as error:
        sys.exit(f"engine F: {error}")


if __name__ == "__main__":
    main()

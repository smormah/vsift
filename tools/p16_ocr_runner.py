"""The OCR runner's hosted checks for 0.3.0 (ADR 0030): a hosted runner only.

Only a disposable GitHub Actions runner may run this (`P16 OCR runner`). It
stages VSift's own OCR runner with the pinned ONNX Runtime and models, and
measures it on frames VSift itself extracts:

- `stage`: the runner folder (`vsift-ocr-runner`, `onnxruntime/`, `models/`,
  `LICENSES/`) from the built runner, Microsoft's ONNX Runtime NuGet package
  and the two PP-OCRv5 models, each download held to its pinned size and
  SHA-256 before anything is kept; writes the folder's inventory (every file's
  size and SHA-256), the data a managed catalogue entry needs.
- `provenance`: fetches the ONNX Runtime package, prints its size and digests,
  holds them to the pins and to the SHA-512 nuget.org publishes for it, and
  keeps the file for `dotnet nuget verify` (the workflow runs that).
- `describe`: runs the runner's `describe` and holds it to the pins.
- `recognise`: runs the runner over the frames of `p16_ocr_evaluation.py
  extract`, in the evaluation's reading format (`ocr-vsift-ocr-runner.jsonl`).
- `parity`: compares those readings with RapidOCR's (the evaluated reference
  pipeline, `ocr-ppocr-v5-mobile-latin.jsonl`) line by line, and scores the
  runner against the synthetic truth as the evaluation scored the engines.
- `end-to-end`: `vsift ocr` over a whole video until its coverage is complete,
  then `vsift ocr search` for what the screen showed: the synthetic numbers (with
  their truth times) or a real recording's interface labels.
- `compare`: the runner's readings on another platform against Linux's.

As in the evaluation, the real recordings' frames and recognised text stay on
the runner: the report keeps numbers and which interface labels were found.
"""

from __future__ import annotations

import argparse
import base64
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import stat
import time
import urllib.parse
import urllib.request
import zipfile
from dataclasses import dataclass
from typing import Callable, Sequence

import p16_ocr_evaluation as evaluation
from p16_ocr_evaluation import Line, Recognition

SECOND = 1_000_000
RUNNER_NAME = "vsift-ocr-runner"
ENGINE_NAME = "vsift-ocr-runner"
REFERENCE_ENGINE = "ppocr-v5-mobile-latin"
RUNTIME_VERSION = "1.31.0"
MAX_RUNTIME_ARCHIVE_BYTES = 128 * 1024 * 1024
MAX_MODEL_BYTES = 64 * 1024 * 1024
MAX_MEMBER_BYTES = 256 * 1024 * 1024
MAX_METADATA_BYTES = 1024 * 1024
IMAGES_PER_RUN = 8
RUN_TIMEOUT_S = 600

# Microsoft's ONNX Runtime 1.31.0 as nuget.org serves it (`Microsoft.ML.OnnxRuntime`, MIT,
# built from release commit 402979ac1bef89dcd55add41eaa7277c407599eb). The release
# archives this tool first pinned, at github.com/microsoft/onnxruntime, answered 404
# from 2026-11-18 with no redirect and no new home (docs/planning/known-limits.md, L-254).
# One package carries every platform's library. `sha512` is the value nuget.org publishes
# for it (its catalogue entry's `packageHash`); `sha256` is the one this tool computes.
# `max_bytes` is this one package's own allowance: any source without one keeps
# MAX_RUNTIME_ARCHIVE_BYTES, so a larger archive is refused unless it is pinned like this.
NUGET_HOST = "nuget.org"
RUNTIME_PACKAGE = {
    "asset": f"microsoft.ml.onnxruntime.{RUNTIME_VERSION}.nupkg",
    "url": f"https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/{RUNTIME_VERSION}/"
           f"microsoft.ml.onnxruntime.{RUNTIME_VERSION}.nupkg",
    "registration": f"https://api.nuget.org/v3/registration5-gz-semver2/microsoft.ml.onnxruntime/{RUNTIME_VERSION}.json",
    "bytes": 159_626_085,
    "max_bytes": 159_626_085,
    "sha256": "7e35fdb4f5adb62f01e60798e2e5ed05108f5fbbe1cca03fbcc37903cf7c5e3b",
    "sha512": "27b6ab4e7fbb9eb59d67e3c5d9297d68d5b5fc16b90c2b75cb0677af99772caab38f7c3ca02ec297fb9a806dd7a758afb98258400312b9ec3479fffbe1fed70b",
}
# `member` is the library's path in the package and `library` the name it is staged under,
# the one the runner loads (`crates/vsift-ocr-runner/src/cli.rs`, RUNTIME_LIBRARY).
RUNTIMES = {
    "linux-x64": {"member": "runtimes/linux-x64/native/libonnxruntime.so", "bytes": 29_345_384,
                  "sha256": "469849977cb60744ea160927e1a3a0643fd4c55c0aff743251c6d293402e334e",
                  "library": f"libonnxruntime.so.{RUNTIME_VERSION}"},
    "osx-arm64": {"member": "runtimes/osx-arm64/native/libonnxruntime.dylib", "bytes": 44_830_288,
                  "sha256": "83973572676032b4ba9418afed0b51f45599d35bb4e4628ca8ae1954c8362e31",
                  "library": f"libonnxruntime.{RUNTIME_VERSION}.dylib"},
    "win-x64": {"member": "runtimes/win-x64/native/onnxruntime.dll", "bytes": 17_253_176,
                "sha256": "0c42dc4e278f0968fdf9ebf1b1e54a74c657a9942e70803e453c91993451cf4c",
                "library": "onnxruntime.dll"},
}
# The licence files at the package's top, pinned as the libraries are.
RUNTIME_LICENCES = {
    "LICENSE": (1_094, "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674"),
    "ThirdPartyNotices.txt": (344_457, "c53a76501ef60db6f865f20599f220761201ac4057683acefdab37d861b86622"),
}

# RapidOCR's ModelScope list at v3.10.0, the files the evaluation measured
# (docs/planning/ocr-runner-build-and-catalogue.md, section 4).
MODEL_BASE = "https://www.modelscope.cn/models/RapidAI/RapidOCR/resolve/v3.10.0/onnx/PP-OCRv5"
MODELS = {
    "ch_PP-OCRv5_det_mobile.onnx": (f"{MODEL_BASE}/det/ch_PP-OCRv5_det_mobile.onnx", 4_819_576,
                                    "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae"),
    "latin_PP-OCRv5_rec_mobile.onnx": (f"{MODEL_BASE}/rec/latin_PP-OCRv5_rec_mobile.onnx", 7_904_513,
                                       "b20bd37c168a570f583afbc8cd7925603890efbcdc000a59e22c269d160b5f5a"),
}
DETECTOR = "ch_PP-OCRv5_det_mobile.onnx"
RECOGNIZER = "latin_PP-OCRv5_rec_mobile.onnx"
MODELS_NOTICE = (
    "The two models in models/ are PaddleOCR's PP-OCRv5 mobile text detector and Latin text\n"
    "recognizer (Apache-2.0, https://github.com/PaddlePaddle/PaddleOCR), as converted to ONNX\n"
    "by RapidOCR and published in its ModelScope list at v3.10.0, unchanged:\n"
    + "".join(f"  {name}: {size} bytes, SHA-256 {digest}\n" for name, (_url, size, digest) in MODELS.items())
)

# What `parity` requires of the runner on the synthetic screens, where the
# reference is the evaluated pipeline on the same frames. The two box shapes
# differ (RapidOCR unclips a rotated rectangle, the runner an upright one), so
# lines are paired by overlap, and the text is what must agree.
PAIRING_IOU = 0.5
MIN_SYNTHETIC_TEXT_AGREEMENT = 0.97
MIN_PLATFORM_TEXT_AGREEMENT = 0.99


class RunnerCheckError(Exception):
    """A hosted check failed; the message is fixed prose plus counts, never recognised text."""


def sha256_bytes(content: bytes) -> str:
    return hashlib.sha256(content).hexdigest()


def sha512_bytes(content: bytes) -> str:
    return hashlib.sha512(content).hexdigest()


def checked_download(url: str, size: int, digest: str, limit: int,
                     get: Callable[[str, int], bytes], sha512: str | None = None) -> bytes:
    """The body of `url`, refused unless it is exactly `size` bytes with SHA-256 `digest` (and SHA-512 `sha512`)."""
    content = get(url, limit)
    if len(content) != size or sha256_bytes(content) != digest or (sha512 is not None and sha512_bytes(content) != sha512):
        raise RunnerCheckError(f"{url.rsplit('/', 1)[-1]} differs from its pin")
    return content


def archive_limit(source: dict) -> int:
    """The most bytes a runtime source may be: the general cap, or the source's own pinned allowance.

    An allowance applies only when it is exactly the pinned size, so it can never
    be wider than the one file it was granted for.
    """
    if source["bytes"] <= MAX_RUNTIME_ARCHIVE_BYTES:
        return MAX_RUNTIME_ARCHIVE_BYTES
    if source.get("max_bytes") != source["bytes"]:
        raise RunnerCheckError(f"{source['asset']} is over the {MAX_RUNTIME_ARCHIVE_BYTES}-byte cap without its own pinned allowance")
    return source["max_bytes"]


def is_nuget_host(host: str | None) -> bool:
    return host == NUGET_HOST or (host or "").endswith("." + NUGET_HOST)


def nuget_get(url: str, limit: int) -> bytes:
    """The body of an HTTPS GET from nuget.org, refused past `limit` bytes; a redirect must stay on nuget.org's hosts."""
    from p06_windows_candidate_smoke import HttpsRedirectsOnly  # noqa: PLC0415 - only the hosted runs fetch

    class NugetRedirectsOnly(HttpsRedirectsOnly):
        def redirect_request(self, request, fp, code, msg, headers, newurl):  # type: ignore[no-untyped-def]
            if not is_nuget_host(urllib.parse.urlparse(newurl).hostname):
                raise RunnerCheckError("a download redirected outside nuget.org")
            return super().redirect_request(request, fp, code, msg, headers, newurl)

    if not url.startswith("https://") or not is_nuget_host(urllib.parse.urlparse(url).hostname):
        raise RunnerCheckError("only nuget.org HTTPS addresses are fetched here")
    opener = urllib.request.build_opener(NugetRedirectsOnly())
    request = urllib.request.Request(url, headers={"User-Agent": "vsift-p16-ocr-runner/1"})
    with opener.open(request, timeout=300) as response:
        final = urllib.parse.urlparse(response.geturl())
        if final.scheme != "https" or not is_nuget_host(final.hostname):
            raise RunnerCheckError("the download ended outside nuget.org")
        body = response.read(limit + 1)
    if len(body) > limit:
        raise RunnerCheckError("the download exceeds its bound")
    return body


def fetch_runtime_package(get: Callable[[str, int], bytes]) -> bytes:
    """The pinned ONNX Runtime package: its pinned size, SHA-256 and SHA-512, within its own allowance."""
    pin = RUNTIME_PACKAGE
    return checked_download(pin["url"], pin["bytes"], pin["sha256"], archive_limit(pin), get, sha512=pin["sha512"])


def is_zip_link(info: zipfile.ZipInfo) -> bool:
    """Whether the entry's Unix mode (when it carries one) says symbolic link."""
    return stat.S_ISLNK(info.external_attr >> 16)


def package_listing(content: bytes, platform: str) -> list[tuple[str, int, str]]:
    """Every entry of the package under `runtimes/<platform>/native/`: name, size and its kind."""
    prefix = f"runtimes/{platform}/native/"
    listing = []
    with zipfile.ZipFile(io.BytesIO(content)) as archive:
        for info in archive.infolist():
            if info.filename.startswith(prefix):
                kind = "dir" if info.is_dir() else "link" if is_zip_link(info) else "file"
                listing.append((info.filename, info.file_size, kind))
    return sorted(listing)


def archive_member(content: bytes, name: str, limit: int = MAX_MEMBER_BYTES) -> bytes:
    """One regular file of the zip package, by its exact name; a link, a folder, a duplicate or a missing name is refused.

    Nothing is extracted to disk by the archive library: the member's bytes are
    read and written by the caller, so no archive path decides where a file goes.
    """
    with zipfile.ZipFile(io.BytesIO(content)) as archive:
        if archive.namelist().count(name) > 1:
            raise RunnerCheckError(f"the package names {name} more than once")
        try:
            info = archive.getinfo(name)
        except KeyError as error:
            raise RunnerCheckError(f"the package has no {name}") from error
        if info.is_dir() or is_zip_link(info) or info.file_size > limit:
            raise RunnerCheckError(f"the package's {name} is not a bounded regular file")
        with archive.open(info) as handle:
            data = handle.read(limit + 1)
    if len(data) > limit or len(data) != info.file_size:
        raise RunnerCheckError(f"the package's {name} is not its declared size or exceeds its bound")
    return data


def checked_member(content: bytes, name: str, size: int, digest: str) -> bytes:
    """A member of the package, refused unless it is exactly `size` bytes with SHA-256 `digest`."""
    data = archive_member(content, name, limit=size)
    if len(data) != size or sha256_bytes(data) != digest:
        raise RunnerCheckError(f"{name} differs from its pin")
    return data


def write_new(path: Path, content: bytes, executable: bool = False) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as handle:
        handle.write(content)
    if executable:
        path.chmod(0o755)


def stage(out: Path, runner: Path, platform: str, get: Callable[[str, int], bytes],
          model_get: Callable[[str, int], bytes] | None = None) -> dict:
    """The runner folder in `out`, and its inventory: every file's path, size and SHA-256.

    `get` fetches the runtime package (nuget.org only), `model_get` the models
    (any HTTPS host); a test passes one fake for both.
    """
    if platform not in RUNTIMES:
        raise RunnerCheckError(f"unknown platform {platform}")
    pin = RUNTIMES[platform]
    out.mkdir(parents=True, exist_ok=False)
    executable = RUNNER_NAME + (".exe" if platform.startswith("win") else "")
    write_new(out / executable, runner.read_bytes(), executable=True)
    package = fetch_runtime_package(get)
    listing = package_listing(package, platform)
    try:
        library = checked_member(package, pin["member"], pin["bytes"], pin["sha256"])
    except RunnerCheckError as error:
        shown = ", ".join(f"{name} ({kind}, {size} bytes)" for name, size, kind in listing)
        raise RunnerCheckError(f"{error}; its native folder holds: {shown}") from error
    write_new(out / "onnxruntime" / pin["library"], library)
    for licence, (size, digest) in RUNTIME_LICENCES.items():
        write_new(out / "LICENSES" / f"onnxruntime-{licence}", checked_member(package, licence, size, digest))
    for name, (url, size, digest) in MODELS.items():
        write_new(out / "models" / name, checked_download(url, size, digest, MAX_MODEL_BYTES, model_get or get))
    write_new(out / "LICENSES" / "models-NOTICE.txt", MODELS_NOTICE.encode("utf-8"))
    files = []
    for path in sorted(item for item in out.rglob("*") if item.is_file()):
        files.append({"path": path.relative_to(out).as_posix(), "bytes": path.stat().st_size,
                      "sha256": evaluation.sha256_of(path)})
    return {"platform": platform, "runtime_asset": RUNTIME_PACKAGE["asset"], "runtime_member": pin["member"],
            "runtime_native_listing": listing, "files": files}


def published_sha512(get: Callable[[str, int], bytes]) -> str:
    """The SHA-512 (hex) nuget.org publishes for the package: its registration leaf's catalogue entry."""
    def document(url: str) -> dict:
        body = get(url, MAX_METADATA_BYTES)
        if body[:2] == b"\x1f\x8b":
            body = gzip.decompress(body)
        return json.loads(body)

    entry = document(RUNTIME_PACKAGE["registration"]).get("catalogEntry")
    catalogue = document(entry) if isinstance(entry, str) else entry
    if not isinstance(catalogue, dict) or catalogue.get("packageHashAlgorithm") != "SHA512" or not catalogue.get("packageHash"):
        raise RunnerCheckError("nuget.org's catalogue entry publishes no SHA-512 for the package")
    return base64.b64decode(catalogue["packageHash"]).hex()


def provenance(out: Path, get: Callable[[str, int], bytes]) -> dict:
    """What the package is, against its pins and against nuget.org's published SHA-512.

    Everything is measured and kept before any mismatch is raised, so a failing
    run still shows the values; the package file is written for `dotnet nuget verify`.
    """
    pin = RUNTIME_PACKAGE
    content = get(pin["url"], archive_limit(pin))
    out.mkdir(parents=True, exist_ok=True)
    (out / pin["asset"]).write_bytes(content)
    published = published_sha512(get)
    report: dict = {"asset": pin["asset"], "url": pin["url"], "bytes": len(content), "sha256": sha256_bytes(content),
                    "sha512": sha512_bytes(content), "published_sha512": published, "members": []}
    with zipfile.ZipFile(io.BytesIO(content)) as archive:
        for info in archive.infolist():
            top_level = "/" not in info.filename
            native = info.filename.startswith("runtimes/") and "/native/" in info.filename
            if info.is_dir() or not (top_level or native):
                continue
            data = archive.read(info) if info.file_size <= MAX_MEMBER_BYTES else b""
            report["members"].append({"name": info.filename, "bytes": info.file_size,
                                      "link": is_zip_link(info), "sha256": sha256_bytes(data)})
    checks = (("size", report["bytes"] == pin["bytes"]), ("sha256", report["sha256"] == pin["sha256"]),
              ("sha512 against the pin", report["sha512"] == pin["sha512"]),
              ("sha512 against nuget.org's", report["sha512"] == published))
    report["differs"] = [name for name, ok in checks if not ok]
    return report


def run_runner(executable: Path, arguments: list[str], timeout: int = RUN_TIMEOUT_S) -> tuple[int, str, float]:
    """The runner with an explicit argument list, an empty environment, and no shell.

    Its standard error (fixed diagnostics, never recognised text) goes to the log.
    """
    started = time.monotonic()
    environment = {"SystemRoot": os.environ["SystemRoot"]} if "SystemRoot" in os.environ else {}
    completed = subprocess.run([str(executable), *arguments], capture_output=True, text=True, timeout=timeout,
                               check=False, env=environment, encoding="utf-8")
    if completed.stderr.strip():
        print(completed.stderr.strip()[-2000:], file=sys.stderr)
    return completed.returncode, completed.stdout, time.monotonic() - started


# The protocol the runner built from this checkout speaks: 2 from runner 0.2.0
# (ADR 0030, note of 2026-12-18), which adds each line image's digest and where
# a reused reading came from.
PROTOCOL = 2


def check_description(status: int, stdout: str) -> dict:
    """`describe`'s one record, held to the pinned runtime and models."""
    if status != 0:
        raise RunnerCheckError(f"describe exited {status}: {stdout.strip()[:200]}")
    records = [json.loads(line) for line in stdout.splitlines() if line.strip()]
    if len(records) != 1:
        raise RunnerCheckError(f"describe wrote {len(records)} records")
    record = records[0]
    expected = {"record": "describe", "protocol": PROTOCOL, "runtime_version": RUNTIME_VERSION,
                "profile": "ppocrv5-latin-v1", "detector_sha256": MODELS[DETECTOR][2],
                "recognizer_sha256": MODELS[RECOGNIZER][2]}
    wrong = sorted(key for key, value in expected.items() if record.get(key) != value)
    if not is_sha256(record.get("runtime_sha256")):
        wrong.append("runtime_sha256")
    if wrong:
        raise RunnerCheckError(f"describe differs from the pins in {', '.join(wrong)}")
    return record


def is_sha256(value: object) -> bool:
    return isinstance(value, str) and len(value) == 64 and all(c in "0123456789abcdef" for c in value)


def check_greeting(record: dict) -> None:
    """`read`'s first record names the build it hashed before loading (RV-2 finding 3): the pins."""
    expected = {"record": "runner", "protocol": PROTOCOL, "runtime_version": RUNTIME_VERSION,
                "detector_sha256": MODELS[DETECTOR][2], "recognizer_sha256": MODELS[RECOGNIZER][2]}
    wrong = sorted(key for key, value in expected.items() if record.get(key) != value)
    if not is_sha256(record.get("runtime_sha256")):
        wrong.append("runtime_sha256")
    if wrong:
        raise RunnerCheckError(f"read's greeting differs from the pins in {', '.join(wrong)}")


def parse_read(stdout: str, count: int) -> list[list[Line] | None]:
    """Per image of a `read`, its lines, or `None` for an `error` record; the protocol is checked."""
    records = [json.loads(line) for line in stdout.splitlines() if line.strip()]
    if not records or records[0].get("record") != "runner" or records[0].get("protocol") != PROTOCOL:
        raise RunnerCheckError(f"read did not start with protocol {PROTOCOL}'s runner record")
    check_greeting(records[0])
    readings: list[list[Line] | None] = []
    current: list[Line] = []
    for record in records[1:]:
        kind = record.get("record")
        if kind == "line" and record.get("image") == len(readings):
            current.append(Line(str(record["text"]), (int(record["x"]), int(record["y"]), int(record["width"]),
                                                      int(record["height"])), float(record["confidence"])))
        elif (kind == "image" and record.get("image") == len(readings) and record.get("lines") == len(current)
              and record.get("lines_similar") == 0):  # every read here asks for identical reuse alone
            readings.append(current)
            current = []
        elif kind == "error" and record.get("image") == len(readings) and not current:
            readings.append(None)
        else:
            raise RunnerCheckError(f"read wrote an unexpected {kind} record")
    if len(readings) != count or current:
        raise RunnerCheckError(f"read answered {len(readings)} of {count} images")
    return readings


def recognise(executable: Path, frames_dir: Path, threads: int) -> list[Recognition]:
    """The runner over every frame of `frames_dir`, eight a run, in the evaluation's format."""
    record = json.loads((frames_dir / "frames.json").read_text(encoding="utf-8"))
    files = [frame["file"] for frame in record["frames"]]
    readings: list[Recognition] = []
    out = frames_dir / f"ocr-{ENGINE_NAME}.jsonl"
    with out.open("w", encoding="utf-8") as handle:
        for start in range(0, len(files), IMAGES_PER_RUN):
            batch = files[start:start + IMAGES_PER_RUN]
            status, stdout, seconds = run_runner(executable, ["read", "--threads", str(threads), "--max-lines", "256",
                                                              *[str(frames_dir / name) for name in batch]])
            if status != 0:
                raise RunnerCheckError(f"read exited {status} on {frames_dir.name}")
            for name, lines in zip(batch, parse_read(stdout, len(batch))):
                if lines is None:
                    raise RunnerCheckError(f"the runner refused a frame of {frames_dir.name}")
                reading = Recognition(name, lines, seconds / len(batch))
                readings.append(reading)
                handle.write(json.dumps({"file": name, "seconds": round(reading.seconds, 4), "cpu_seconds": None,
                                         "lines": [{"text": line.text, "box": list(line.box),
                                                    "confidence": line.confidence} for line in lines]},
                                        ensure_ascii=False) + "\n")
    return readings


def iou(left: tuple[int, int, int, int], right: tuple[int, int, int, int]) -> float:
    """Intersection over union of two (x, y, width, height) boxes."""
    lx, ly, lw, lh = left
    rx, ry, rw, rh = right
    width = max(0, min(lx + lw, rx + rw) - max(lx, rx))
    height = max(0, min(ly + lh, ry + rh) - max(ly, ry))
    inter = width * height
    union = lw * lh + rw * rh - inter
    return inter / union if union > 0 else 0.0


def parity_of_frame(reference: list[Line], runner: list[Line]) -> dict:
    """Pairs each reference line with the runner's line it overlaps most (at least PAIRING_IOU)."""
    used: set[int] = set()
    paired = text_equal = 0
    offsets = []
    for line in reference:
        best, best_iou = None, PAIRING_IOU
        for index, candidate in enumerate(runner):
            if index in used:
                continue
            overlap = iou(line.box, candidate.box)
            if overlap >= best_iou:
                best, best_iou = index, overlap
        if best is None:
            continue
        used.add(best)
        paired += 1
        if evaluation.normalise(line.text) == evaluation.normalise(runner[best].text):
            text_equal += 1
        offsets.append(max(abs(a - b) for a, b in zip(line.box, runner[best].box)))
    return {"reference_lines": len(reference), "runner_lines": len(runner), "paired": paired,
            "text_equal": text_equal, "unpaired_runner_lines": len(runner) - len(used), "box_offsets": offsets}


def parity(reference: list[Recognition], runner: list[Recognition]) -> dict:
    """Line-by-line agreement of the runner with the reference over the same frames."""
    by_file = {reading.file: reading for reading in runner}
    totals = {"frames": 0, "reference_lines": 0, "runner_lines": 0, "paired": 0, "text_equal": 0,
              "unpaired_runner_lines": 0}
    offsets: list[int] = []
    for reading in reference:
        own = by_file.get(reading.file)
        if own is None:
            raise RunnerCheckError("the runner has no reading of a reference frame")
        frame = parity_of_frame(reading.lines, own.lines)
        totals["frames"] += 1
        for key in ("reference_lines", "runner_lines", "paired", "text_equal", "unpaired_runner_lines"):
            totals[key] += frame[key]
        offsets.extend(frame["box_offsets"])
    lines = totals["reference_lines"]
    return {**totals,
            "paired_share": round(totals["paired"] / lines, 4) if lines else None,
            "text_agreement": round(totals["text_equal"] / lines, 4) if lines else None,
            "median_box_offset_px": statistics.median(offsets) if offsets else None,
            "max_box_offset_px": max(offsets) if offsets else None}


# --- where the runner and the reference differ (counts only) -----------------------------------

def text_difference(reference: str, runner: str) -> str:
    """The kind of difference between two readings of one line, never the text itself.

    `case_or_space`: equal once case and whitespace are folded; `shorter` and
    `longer`: the runner's text is a strict part of the reference's, or holds it
    (characters lost or gained at a box edge); `near`: within two edits;
    `far`: anything else.
    """
    left = evaluation.normalise(reference)
    right = evaluation.normalise(runner)
    if left == right:
        return "equal"
    if "".join(left.casefold().split()) == "".join(right.casefold().split()):
        return "case_or_space"
    if right and right in left:
        return "shorter"
    if left and left in right:
        return "longer"
    if evaluation.edit_distance(left, right) <= 2:
        return "near"
    return "far"


def ratio_bucket(value: float) -> str:
    """A box size ratio, runner over reference, in a few coarse buckets."""
    if value < 0.8:
        return "<0.8"
    if value < 0.95:
        return "0.8-0.95"
    if value <= 1.05:
        return "0.95-1.05"
    if value <= 1.25:
        return "1.05-1.25"
    return ">1.25"


def diagnose_frame(reference: list[Line], runner: list[Line], tally: dict) -> None:
    """Adds one frame's pairing to `tally`: what became of each reference line, and why it may differ."""
    used: set[int] = set()
    for line in reference:
        best, best_iou = None, 0.0
        for index, candidate in enumerate(runner):
            if index in used:
                continue
            overlap = iou(line.box, candidate.box)
            if overlap > best_iou:
                best, best_iou = index, overlap
        confidence = "low" if (line.confidence or 0.0) < 0.8 else "high"
        if best is None or best_iou < PAIRING_IOU:
            kind = "unpaired_overlapping" if best is not None else "unpaired_missed"
            tally["outcomes"][kind] = tally["outcomes"].get(kind, 0) + 1
            tally["reference_confidence"][f"{kind}/{confidence}"] = (
                tally["reference_confidence"].get(f"{kind}/{confidence}", 0) + 1)
            continue
        used.add(best)
        own = runner[best]
        kind = text_difference(line.text, own.text)
        tally["outcomes"][kind] = tally["outcomes"].get(kind, 0) + 1
        tally["reference_confidence"][f"{kind}/{confidence}"] = (
            tally["reference_confidence"].get(f"{kind}/{confidence}", 0) + 1)
        group = "equal" if kind == "equal" else "differing"
        width = own.box[2] / line.box[2] if line.box[2] else 0.0
        height = own.box[3] / line.box[3] if line.box[3] else 0.0
        tally["width_ratio"][group][ratio_bucket(width)] = tally["width_ratio"][group].get(ratio_bucket(width), 0) + 1
        tally["height_ratio"][group][ratio_bucket(height)] = (
            tally["height_ratio"][group].get(ratio_bucket(height), 0) + 1)
        tall = "tall" if line.box[3] > 1.5 * max(1, line.box[2]) else "wide"
        tally["shape"][f"{group}/{tall}"] = tally["shape"].get(f"{group}/{tall}", 0) + 1
        size = "small" if line.box[3] < 16 else "medium" if line.box[3] < 28 else "large"
        tally["line_height"][f"{group}/{size}"] = tally["line_height"].get(f"{group}/{size}", 0) + 1
    tally["outcomes"]["runner_only"] = tally["outcomes"].get("runner_only", 0) + len(runner) - len(used)


def diagnose(reference: list[Recognition], runner: list[Recognition]) -> dict:
    """Counts of how the runner's lines relate to the reference's, over the same frames."""
    by_file = {reading.file: reading for reading in runner}
    tally: dict = {"frames": 0, "reference_lines": 0, "outcomes": {}, "reference_confidence": {},
                   "width_ratio": {"equal": {}, "differing": {}}, "height_ratio": {"equal": {}, "differing": {}},
                   "shape": {}, "line_height": {}}
    for reading in reference:
        own = by_file.get(reading.file)
        if own is None:
            raise RunnerCheckError("the runner has no reading of a reference frame")
        tally["frames"] += 1
        tally["reference_lines"] += len(reading.lines)
        diagnose_frame(reading.lines, own.lines, tally)
    return tally


def agreement(linux: list[Recognition], other: list[Recognition]) -> dict:
    """Whether another platform's runner read the same lines as Linux's, frame by frame."""
    by_file = {reading.file: reading for reading in other}
    lines = equal = 0
    for reading in linux:
        theirs = by_file.get(reading.file)
        if theirs is None:
            raise RunnerCheckError("the other platform has no reading of a frame")
        ours = [evaluation.normalise(line.text) for line in reading.lines]
        their_text = [evaluation.normalise(line.text) for line in theirs.lines]
        lines += max(len(ours), len(their_text))
        equal += sum(1 for left, right in zip(ours, their_text) if left == right)
    return {"lines": lines, "equal": equal, "agreement": round(equal / lines, 4) if lines else None}


# --- end to end: vsift ocr and ocr search ------------------------------------------------------------

@dataclass
class OcrRun:
    """`vsift ocr` called until its coverage is complete, or `max_calls` times."""

    session: str
    calls: list[dict]
    complete: bool
    coverage: dict


def ocr_until_complete(vsift: evaluation.Vsift, session: str, runner: Path, max_calls: int,
                       period_us: int | None = None) -> OcrRun:
    calls = []
    coverage: dict = {}
    for number in range(max_calls):
        arguments = ["ocr", session, "--runner", str(runner), "--max-frames", "200"]
        if period_us is not None:
            arguments += ["--period-us", str(period_us)]
        started = time.monotonic()
        answer = vsift(f"ocr call {number + 1}", arguments)
        data = answer["data"]
        coverage = data["coverage"]
        calls.append({"status": answer["status"], "read_now": data["read_now"], "stopped": data["stopped"],
                      "seconds": round(time.monotonic() - started, 2), "coverage": coverage})
        if answer["status"] == "complete":
            return OcrRun(session, calls, True, coverage)
        if data["read_now"] == 0 and coverage["pending"] == 0:
            break
    return OcrRun(session, calls, False, coverage)


def screen_text_hits(vsift: evaluation.Vsift, session: str, query: str) -> list[dict]:
    """Every on-screen hit of `ocr search`, page after page (no transcript needed)."""
    hits: list[dict] = []
    cursor = None
    while True:
        # `--query=` keeps a query that starts with a hyphen a value, not an option.
        arguments = ["ocr", "search", session, f"--query={query}", "--limit", "100"]
        if cursor:
            arguments += ["--cursor", cursor]
        data = vsift(f"ocr search {len(query)} chars", arguments)["data"]
        hits.extend(data["hits"])
        cursor = data.get("next_cursor")
        if not cursor:
            return hits


def synthetic_found(truth: dict, hits_by_number: dict[str, list[dict]]) -> dict:
    """For each synthetic number, whether a hit lies within a screen that showed it."""
    hold = truth["hold_us"]
    numbers = found = 0
    for screen_index, screen in enumerate(truth["screens"]):
        for line in screen["lines"]:
            for token in evaluation.tokens(line["text"]):
                if not evaluation.is_number(token):
                    continue
                numbers += 1
                start, end = screen_index * hold, (screen_index + 1) * hold
                if any(start <= hit["frame"]["time_us"] < end for hit in hits_by_number.get(token, [])):
                    found += 1
    return {"numbers": numbers, "found": found, "found_share": round(found / numbers, 4) if numbers else None}


def ingest(vsift: evaluation.Vsift, video: Path) -> str:
    """A session without any transcript: `ocr search` needs none."""
    return vsift("ingest", ["ingest", str(video)])["data"]["session_id"]


def summarise_run(run: OcrRun) -> dict:
    return {"calls": len(run.calls), "complete": run.complete, "coverage": run.coverage,
            "seconds": round(sum(call["seconds"] for call in run.calls), 1),
            "frames_read": sum(call["read_now"] for call in run.calls)}


def end_to_end_synthetic(vsift: evaluation.Vsift, video: Path, truth: dict, runner: Path, max_calls: int) -> dict:
    session = ingest(vsift, video)
    run = ocr_until_complete(vsift, session, runner, max_calls)
    numbers = sorted({token for screen in truth["screens"] for line in screen["lines"]
                      for token in evaluation.tokens(line["text"]) if evaluation.is_number(token)})
    hits = {number: screen_text_hits(vsift, session, number) for number in numbers}
    vsift("session close", ["session", "close", session])
    return {"video": video.name, **summarise_run(run), "search": synthetic_found(truth, hits)}


def end_to_end_real(vsift: evaluation.Vsift, item: str, video: Path, runner: Path, max_calls: int) -> dict:
    session = ingest(vsift, video)
    run = ocr_until_complete(vsift, session, runner, max_calls)
    labels = []
    for spellings in evaluation.LEXICON.get(item, []):
        hits = screen_text_hits(vsift, session, spellings[0])
        labels.append({"label": spellings[0], "found": bool(hits)})
    vsift("session close", ["session", "close", session])
    found = sum(label["found"] for label in labels)
    return {"item": item, **summarise_run(run), "labels": len(labels), "labels_found": found, "per_label": labels}


# --- the command line ---------------------------------------------------------------------------

def command_stage(arguments: argparse.Namespace) -> int:
    inventory = stage(Path(arguments.out), Path(arguments.runner), arguments.platform, nuget_get,
                      model_get=evaluation.bounded_https_get)
    Path(arguments.inventory).write_text(json.dumps(inventory, indent=1) + "\n", encoding="utf-8")
    for entry in inventory["files"]:
        print(f"{entry['path']}: {entry['bytes']} bytes, sha256 {entry['sha256']}")
    return 0


def command_provenance(arguments: argparse.Namespace) -> int:
    report = provenance(Path(arguments.out), nuget_get)
    Path(arguments.report).write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=1))
    if report["differs"]:
        print(f"the package differs from its pins in: {', '.join(report['differs'])}", file=sys.stderr)
        return 1
    return 0


def command_describe(arguments: argparse.Namespace) -> int:
    status, stdout, _seconds = run_runner(Path(arguments.runner), ["describe"])
    record = check_description(status, stdout)
    print(json.dumps(record))
    return 0


def command_recognise(arguments: argparse.Namespace) -> int:
    for folder in arguments.frames:
        readings = recognise(Path(arguments.runner), Path(folder), int(arguments.threads))
        print(f"{ENGINE_NAME} on {Path(folder).name}: {len(readings)} frames, {evaluation.timing(readings)}")
    return 0


def command_parity(arguments: argparse.Namespace) -> int:
    work = Path(arguments.work)
    truth = json.loads((Path(arguments.synthetic) / "truth.json").read_text(encoding="utf-8"))
    report: dict = {"thresholds": {"pairing_iou": PAIRING_IOU,
                                   "min_synthetic_text_agreement": MIN_SYNTHETIC_TEXT_AGREEMENT},
                    "videos": {}}
    failures = []
    for folder in arguments.frames:
        frames_dir = work / folder
        reference = evaluation.read_recognitions(frames_dir / f"ocr-{REFERENCE_ENGINE}.jsonl")
        own = evaluation.read_recognitions(frames_dir / f"ocr-{ENGINE_NAME}.jsonl")
        entry = {"parity": parity(reference, own), "seconds_per_frame": evaluation.timing(own)}
        if folder.startswith("synthetic-"):
            frames = json.loads((frames_dir / "frames.json").read_text(encoding="utf-8"))
            entry["truth"] = {ENGINE_NAME: evaluation.score_synthetic(truth, frames, own)["overall"],
                              REFERENCE_ENGINE: evaluation.score_synthetic(truth, frames, reference)["overall"]}
            agreement_share = entry["parity"]["text_agreement"]
            if agreement_share is None or agreement_share < MIN_SYNTHETIC_TEXT_AGREEMENT:
                failures.append(f"{folder}: text agreement {agreement_share}")
        else:
            real = evaluation.score_real(folder, {ENGINE_NAME: own, REFERENCE_ENGINE: reference},
                                         {ENGINE_NAME: "runner", REFERENCE_ENGINE: "ppocr"})
            entry["labels"] = {engine: values["labels_found"] for engine, values in real["engines"].items()}
            entry["labels_total"] = real["labels"]
        report["videos"][folder] = entry
    Path(arguments.report).write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=1))
    if failures:
        print("parity below its threshold: " + "; ".join(failures), file=sys.stderr)
        return 1
    return 0


def vsift_for(work: Path, executable: Path, ffmpeg: str, ffprobe: str) -> evaluation.Vsift:
    vsift = evaluation.Vsift(executable, work / "root", work / "user")
    vsift.user.mkdir(parents=True, exist_ok=True)
    vsift("setup configure ffmpeg", ["setup", "configure", "ffmpeg", "--executable", ffmpeg])
    vsift("setup configure ffprobe", ["setup", "configure", "ffprobe", "--executable", ffprobe])
    return vsift


def command_end_to_end(arguments: argparse.Namespace) -> int:
    vsift = vsift_for(Path(arguments.work), Path(arguments.vsift), arguments.ffmpeg, arguments.ffprobe)
    runner = Path(arguments.runner)
    truth = json.loads((Path(arguments.synthetic) / "truth.json").read_text(encoding="utf-8"))
    report: dict = {"synthetic": [], "real": [], "steps": vsift.steps}
    for video in arguments.synthetic_video:
        report["synthetic"].append(end_to_end_synthetic(vsift, Path(video), truth, runner, int(arguments.max_calls)))
    for pair in arguments.real:
        item, _, video = pair.partition("=")
        report["real"].append(end_to_end_real(vsift, item, Path(video), runner, int(arguments.max_calls)))
    Path(arguments.report).write_text(json.dumps(report, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps({key: value for key, value in report.items() if key != "steps"}, indent=1,
                     ensure_ascii=False))
    incomplete = [entry.get("video") or entry.get("item") for entry in report["synthetic"] + report["real"]
                  if not entry["complete"]]
    if incomplete:
        print(f"ocr did not complete on {', '.join(incomplete)}", file=sys.stderr)
        return 1
    return 0


def command_diagnose(arguments: argparse.Namespace) -> int:
    work = Path(arguments.work)
    report = {}
    for folder in arguments.frames:
        frames_dir = work / folder
        report[folder] = diagnose(evaluation.read_recognitions(frames_dir / f"ocr-{REFERENCE_ENGINE}.jsonl"),
                                  evaluation.read_recognitions(frames_dir / f"ocr-{ENGINE_NAME}.jsonl"))
    Path(arguments.report).write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=1))
    return 0


def crosscheck_frames(frames_dir: Path, recognise_crop: Callable[[object], str], read_image: Callable[[Path], object],
                      crop: Callable[[object, tuple[int, int, int, int]], object]) -> dict:
    """The reference's recogniser on the runner's own boxes, against the runner's text and the reference's.

    Counts only. `same_as_runner` near 1 means that, given the same box, the two
    recognisers agree, so the differences come from the boxes and crops; low
    means they come from recognition (its input or its decoding).
    """
    reference = {reading.file: reading for reading in
                 evaluation.read_recognitions(frames_dir / f"ocr-{REFERENCE_ENGINE}.jsonl")}
    own = evaluation.read_recognitions(frames_dir / f"ocr-{ENGINE_NAME}.jsonl")
    counts = {"lines": 0, "same_as_runner": 0, "same_as_reference_pipeline": 0,
              "reference_pipeline_lines_paired": 0, "kinds_against_runner": {}}
    for reading in own:
        image = read_image(frames_dir / reading.file)
        theirs = reference.get(reading.file)
        for line in reading.lines:
            text = recognise_crop(crop(image, line.box))
            counts["lines"] += 1
            kind = text_difference(line.text, text)
            counts["kinds_against_runner"][kind] = counts["kinds_against_runner"].get(kind, 0) + 1
            if kind == "equal":
                counts["same_as_runner"] += 1
            if theirs is not None:
                best = max(theirs.lines, key=lambda other: iou(other.box, line.box), default=None)
                if best is not None and iou(best.box, line.box) >= PAIRING_IOU:
                    counts["reference_pipeline_lines_paired"] += 1
                    if evaluation.normalise(best.text) == evaluation.normalise(text):
                        counts["same_as_reference_pipeline"] += 1
    # The same recogniser on the reference's own boxes, cut upright: if it gives
    # back the reference's text, an upright crop of the same box is not the cause.
    counts["reference_boxes"] = 0
    counts["reference_boxes_same_text"] = 0
    for reading in reference.values():
        image = read_image(frames_dir / reading.file)
        for line in reading.lines:
            counts["reference_boxes"] += 1
            if evaluation.normalise(recognise_crop(crop(image, line.box))) == evaluation.normalise(line.text):
                counts["reference_boxes_same_text"] += 1
    return counts


def command_crosscheck(arguments: argparse.Namespace) -> int:
    """Runs in the reference's virtual environment (RapidOCR, OpenCV): hosted only."""
    import cv2  # noqa: PLC0415 - the reference's environment only
    from rapidocr import LangDet, LangRec, ModelType, OCRVersion, RapidOCR  # noqa: PLC0415
    import rapidocr  # noqa: PLC0415

    config = Path(rapidocr.__file__).parent / "config.yaml"
    if config.is_file():
        print("RapidOCR's own settings (its packaged config.yaml, Det and Rec sections):")
        section = ""
        for row in config.read_text(encoding="utf-8").splitlines():
            if row and not row.startswith(" "):
                section = row.rstrip(":")
            if section in {"Det", "Rec", "Global"}:
                print("  " + row)
    # A line crop is wider than eight times its height, so the whole-image
    # preprocessing (vertical padding, side limits) must stay off here: on a
    # frame it changes nothing, on a crop it would change what is recognised.
    engine = RapidOCR(params={
        "Global.use_cls": False, "Global.log_level": "warning",
        "Global.use_preprocess_img": False, "Global.use_vertical_padding": False,
        "Det.ocr_version": OCRVersion("PP-OCRv5"), "Det.model_type": ModelType("mobile"),
        "Det.lang_type": LangDet("multi"),
        "Rec.ocr_version": OCRVersion("PP-OCRv5"), "Rec.model_type": ModelType("mobile"),
        "Rec.lang_type": LangRec("latin"),
    })

    def recognise_crop(image: object) -> str:
        result = engine(image, use_det=False, use_cls=False, use_rec=True)
        texts = getattr(result, "txts", None) or ()
        return str(texts[0]).strip() if texts else ""

    def read_image(path: Path) -> object:
        return cv2.imread(str(path), cv2.IMREAD_COLOR)

    def crop(image: object, box: tuple[int, int, int, int]) -> object:
        x, y, width, height = box
        return image[y:y + height, x:x + width]  # type: ignore[index]

    report = {folder: crosscheck_frames(Path(arguments.work) / folder, recognise_crop, read_image, crop)
              for folder in arguments.frames}
    Path(arguments.report).write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=1))
    return 0


def command_compare(arguments: argparse.Namespace) -> int:
    linux = evaluation.read_recognitions(Path(arguments.linux))
    other = evaluation.read_recognitions(Path(arguments.other))
    result = agreement(linux, other)
    print(json.dumps(result))
    if result["agreement"] is None or result["agreement"] < MIN_PLATFORM_TEXT_AGREEMENT:
        print("the platforms read differently", file=sys.stderr)
        return 1
    return 0


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    staging = commands.add_parser("stage")
    for option in ("--out", "--runner", "--inventory"):
        staging.add_argument(option, required=True)
    staging.add_argument("--platform", required=True, choices=sorted(RUNTIMES))
    staging.set_defaults(handler=command_stage)
    proving = commands.add_parser("provenance")
    for option in ("--out", "--report"):
        proving.add_argument(option, required=True)
    proving.set_defaults(handler=command_provenance)
    describing = commands.add_parser("describe")
    describing.add_argument("--runner", required=True)
    describing.set_defaults(handler=command_describe)
    recognising = commands.add_parser("recognise")
    recognising.add_argument("--runner", required=True)
    recognising.add_argument("--frames", action="append", required=True)
    recognising.add_argument("--threads", default="4")
    recognising.set_defaults(handler=command_recognise)
    comparing = commands.add_parser("parity")
    for option in ("--work", "--synthetic", "--report"):
        comparing.add_argument(option, required=True)
    comparing.add_argument("--frames", action="append", required=True)
    comparing.set_defaults(handler=command_parity)
    whole = commands.add_parser("end-to-end")
    for option in ("--vsift", "--ffmpeg", "--ffprobe", "--work", "--runner", "--synthetic", "--report"):
        whole.add_argument(option, required=True)
    whole.add_argument("--synthetic-video", action="append", default=[])
    whole.add_argument("--real", action="append", default=[])
    whole.add_argument("--max-calls", default="20")
    whole.set_defaults(handler=command_end_to_end)
    diagnosing = commands.add_parser("diagnose")
    for option in ("--work", "--report"):
        diagnosing.add_argument(option, required=True)
    diagnosing.add_argument("--frames", action="append", required=True)
    diagnosing.set_defaults(handler=command_diagnose)
    crossing = commands.add_parser("crosscheck")
    for option in ("--work", "--report"):
        crossing.add_argument(option, required=True)
    crossing.add_argument("--frames", action="append", required=True)
    crossing.set_defaults(handler=command_crosscheck)
    platform = commands.add_parser("compare")
    platform.add_argument("--linux", required=True)
    platform.add_argument("--other", required=True)
    platform.set_defaults(handler=command_compare)
    arguments = parser.parse_args(argv)
    try:
        return arguments.handler(arguments)
    except (RunnerCheckError, evaluation.EvaluationError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

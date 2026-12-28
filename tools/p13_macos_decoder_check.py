"""VSift's decoder list against the pinned macOS FFmpeg build (L-227).

The macOS build links neither ARIB caption library, so only two parts of
`p06_caption_decoder_check.py` apply: every decoder the build has is in VSift's
list, and ordinary files with other kinds of streams are probed the same with
and without it. The archive's address, size and digest are read from the managed
catalogue, their only home, so a re-pin is followed here without an edit.

It runs only on a macOS arm64 Actions runner, in the P13 managed smoke.
"""

from __future__ import annotations

import os
from pathlib import Path
import platform
import re
import shutil
import sys
import tarfile
import tempfile

import p06_caption_decoder_check as check
from p06_windows_candidate_smoke import CandidateRejected, verified_download


CATALOGUE = (Path(__file__).resolve().parents[1]
             / "crates/vsift-infrastructure/src/managed_catalogue.rs")
PROGRAMS = ("ffmpeg", "ffprobe")
MAX_PROGRAM_BYTES = 200_000_000


def pinned_engine(catalogue: str) -> tuple[str, int, str]:
    """The macOS FFmpeg archive the catalogue pins: its address, its size and its SHA-256."""
    address = re.search(r'const MACOS_FFMPEG_URL: &str = "(https://[^"]+)";', catalogue)
    entry = re.search(r"const MACOS_FFMPEG: EngineRelease = EngineRelease \{(.*?)files:", catalogue, re.S)
    size = re.search(r"archive_bytes: ([0-9_]+),", entry[1]) if entry else None
    digest = re.search(r'archive_sha256: "([0-9a-f]{64})"', entry[1]) if entry else None
    if not (address and size and digest):
        raise CandidateRejected("the catalogue's macOS FFmpeg pin could not be read")
    return address[1], int(size[1].replace("_", "")), digest[1]


def extract_programs(archive: Path, folder: Path) -> dict[str, Path]:
    """The two programs of the verified archive, each a regular `bin/<name>` found once."""
    programs = {}
    with tarfile.open(archive, "r:gz") as opened:
        for member in opened:
            path = Path(member.name)
            if path.parent.name != "bin" or path.name not in PROGRAMS:
                continue
            content = opened.extractfile(member) if member.isreg() else None
            if content is None or path.name in programs or member.size > MAX_PROGRAM_BYTES:
                raise CandidateRejected("the archive's programs are not as reviewed")
            programs[path.name] = folder / path.name
            with content, programs[path.name].open("xb") as output:
                shutil.copyfileobj(content, output)
            programs[path.name].chmod(0o700)
    if set(programs) != set(PROGRAMS):
        raise CandidateRejected("the archive does not hold both programs")
    return programs


def main() -> None:
    if sys.platform != "darwin" or platform.machine() != "arm64" or not os.environ.get("GITHUB_ACTIONS"):
        raise CandidateRejected("the pinned build may run only on a macOS arm64 Actions runner")
    address, size, digest = pinned_engine(CATALOGUE.read_text(encoding="utf-8"))
    with tempfile.TemporaryDirectory(prefix="vsift-p13-decoders-") as temporary:
        work = Path(temporary)
        archive = work / "engine.tar.gz"
        verified_download(address, archive, size, digest)
        tools = extract_programs(archive, work)
        problems = [*check.check_names(tools, work), *check.check_ordinary_files(tools, work)]
    if problems:
        raise CandidateRejected("; ".join(problems))
    print("the pinned macOS build: VSift's decoder list leaves out nothing it has")


if __name__ == "__main__":
    try:
        main()
    except (CandidateRejected, OSError, ValueError, tarfile.TarError) as error:
        print(f"P13 macOS decoder check failed: {error}", file=sys.stderr)
        sys.exit(1)

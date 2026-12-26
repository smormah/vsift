"""Review the pinned optional online-video components on a disposable runner.

ADR 0028 section 4 pins two optional managed components for each system VSift
installs on (Ubuntu 24.04 x86-64, Windows x86-64 and macOS arm64): yt-dlp's
one-file executable and the Deno runtime it runs a page's player JavaScript
with. Their pins are checked at review time here, never on a user's machine,
so that VSift needs no OpenPGP code and nothing is downloaded to a developer
machine. The workflow runs this once on each system; the signature and the
phrases, which are the same for all three, are checked on Ubuntu only:

- yt-dlp: the release's `SHA2-256SUMS` is fetched by its pinned size and
  SHA-256, its detached signature is verified with `gpg` against the signing
  key in yt-dlp's repository at the release tag (the key file is pinned by its
  Git blob identity and its fingerprint), and each pinned executable digest
  must appear in the signed sums under its file name.
- Deno: the release zip is fetched by its pinned size and SHA-256, the
  publisher's `.sha256sum` files are checked against the pins, and the one
  entry of the zip is inventoried (size, SHA-256, mode), which is what the
  managed catalogue's inner-file pin is copied from.
- Each executable is then run once with `--version`, in an empty environment
  whose temporary folder is a private directory of this run, and its first
  line is compared with the reviewed banner.
- The phrase and flag check (ADR 0028 sections 4.7 and 4.8): every phrase of
  `YTDLP_PHRASES` in `ytdlp_refusal.rs` must be found verbatim in the release's
  source archive (its digest comes from the signed sums), every flag in
  `page_acquisition.rs` in the pinned executable's `--help`, and every filter
  field in the archive's README, so a re-pin that changes one fails here. The
  six `SITE_PHRASES` must not be in the archive, or in the checked list: one
  that turns up there moves to the checked list. Where the archive handles
  that text is printed, as the record of each one's origin.
- The pair probe (the note of 2026-11-01): the pinned executable reads a made-up
  video from a local HTTPS server on this runner, so nothing leaves it. A comma
  selection with the bracket filters must select both streams, a pair must
  download as two files with the exact names and exit 0, and a second stream
  that fails must end with a status that is neither 0 nor 101. A `yt-dlp.conf`
  and a plugin planted beside the executable, in its working folder and in
  `HOME` must be ignored, and its temporary folder must be empty afterwards.
- The start measurements (2026-12-26): how long the one-file build takes to
  start, what it unpacks, and what it leaves behind after a normal exit and
  after a stop, with what the system's own checks say about the file.

The result is one JSON document on standard output and a table in the job
summary.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
import hashlib
import http.server
import io
import json
import os
from pathlib import Path
import re
import signal
import ssl
import stat
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import tokenize
import zipfile

from p06_windows_candidate_smoke import (
    CandidateRejected,
    retried_download,
    validate_archive_path,
    verified_download,
)


YT_DLP_TAG = "2026.12.12"
YT_DLP_RELEASE = f"https://github.com/yt-dlp/yt-dlp/releases/download/{YT_DLP_TAG}"
YT_DLP_SUMS = (f"{YT_DLP_RELEASE}/SHA2-256SUMS", 1_595,
               "5c7f6f4e4a3be743b9e3bbf13f46a281e8441b8d921a4c4a55d639c0849b4949")
YT_DLP_SUMS_SIGNATURE = (f"{YT_DLP_RELEASE}/SHA2-256SUMS.sig", 566,
                         "eb756259fbea358bf5f61b47b812dc03c6f00e9ebc1127f46df57fbe4ba04548")
# The signing key as committed in yt-dlp's repository at the release tag,
# pinned by its Git blob identity (what GitHub's contents API reports for
# `public.key` at the tag) so a changed key file fails the review.
YT_DLP_KEY_URL = f"https://raw.githubusercontent.com/yt-dlp/yt-dlp/{YT_DLP_TAG}/public.key"
YT_DLP_KEY_BYTES = 1_676
YT_DLP_KEY_GIT_BLOB = "b3af31e9aa2476149045e56ebe82c4a9c41cf09c"
YT_DLP_BANNER = "2026.12.12"
# The file the pin above replaced on Ubuntu, fetched only to print what it bundles.
YT_DLP_EARLIER = ("https://github.com/yt-dlp/yt-dlp/releases/download/2026.08.19/yt-dlp_linux",
                  40_446_224, "58162f9bfdc27458ea47bfcb311cf47028f17d8154a8bf7d689861d46399230a")

DENO_TAG = "v2.9.10"
DENO_RELEASE = f"https://github.com/denoland/deno/releases/download/{DENO_TAG}"
DENO_BANNER_PREFIX = "deno 2.9.10 "
DENO_MAX_ENTRIES = 4
DENO_MAX_EXPANDED_BYTES = 400_000_000


@dataclass(frozen=True)
class Target:
    """The two pinned files of one system, and the publisher's digests beside Deno's zip."""

    yt_dlp: str
    yt_dlp_bytes: int
    yt_dlp_sha256: str
    folder_zip: tuple[str, int, str]
    deno_triple: str
    deno_zip_bytes: int
    deno_zip_sha256: str
    deno_zip_sum: tuple[int, str]
    deno_inner_sum: tuple[int, str]
    executable_suffix: str = ""

    @property
    def deno_entry(self) -> str:
        return f"deno{self.executable_suffix}"

    @property
    def deno_zip(self) -> str:
        return f"deno-{self.deno_triple}.zip"


# The digests are GitHub's asset digests; yt-dlp's are also in its signed sums
# and Deno's in the `.sha256sum` files it publishes, both checked below.
TARGETS = {
    "linux": Target(
        "yt-dlp_linux", 41_443_808,
        "57fb976d662123be366065e364f0f4a8924007c2988c7b1ca3b309201333cc7a",
        ("yt-dlp_linux.zip", 41_508_826,
         "37490532c844b62736f0625b355ef7af7f9006ffc7a7fcb51a4a0edd07294367"),
        "x86_64-unknown-linux-gnu", 43_006_120,
        "8ce63c0f2940d01c56d01c24669876398f2308ace98791f0648e882e09cb2b63",
        (100, "552aadf60b7000e3f96e445d2d639853d9ae0b7b224d6c8c2f88c7eede085af6"),
        (71, "41e7c7dd142a49b2d6373666f6c309f1cec1b1ea08df5ef9da648b920cdc27b4")),
    "win32": Target(
        "yt-dlp.exe", 23_676_803,
        "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6",
        ("yt-dlp_win.zip", 23_971_608,
         "838224680e56894d2873fad6441c29a6f52641d96f7ecfd03dd3c799be53a9d7"),
        "x86_64-pc-windows-msvc", 44_231_544,
        "a450f28de01bcad49005eb4a1963883e871c19a0a1f642292882e5d079f3482d",
        (177, "fef0dd64ae2e3b28386e38e0c44016e02d629a677695b384b3d56745477a9d84"),
        (154, "2f75ebae9dc5eb2ac0af28edebdcb500fbf926a72695b7df348efb8f0817f70c"),
        ".exe"),
    "darwin": Target(
        "yt-dlp_macos", 37_929_376,
        "1f5896e8d8f6a29c97ce1b9831923284cbe852d086a52b9d7286065e5bbed619",
        ("yt-dlp_macos.zip", 55_660_414,
         "29148ce37b511c90c7df1972b0c42746b20eef22dfc307224a1364ca3b5e1991"),
        "aarch64-apple-darwin", 39_611_127,
        "ca251cc3a3e5372d6e3e45fe897f618b85b810996d23397d5c07c2581e7d0b85",
        (96, "aacbbb9004d1fbdb1b3eda543f68c7da617d16d5917cf3df834054c6fa7e9bc8"),
        (71, "924247cf46f163fd170d6e3a1ef6864a80b7df931a575ced5a23cca1fb7d5f90")),
}
# The signature and phrases do not depend on the system, and Ubuntu has `gpg`.
SIGNATURE_SYSTEM = "linux"

START_COUNT = 10
MAX_FOLDER_ZIP_ENTRIES = 5_000
MAX_FOLDER_ZIP_BYTES = 600_000_000
MAX_OBSERVED_CHARACTERS = 1_500

BANNER_DEADLINE_SECONDS = 60
MAX_BANNER_BYTES = 64 * 1024

YT_DLP_SOURCE_ARCHIVE = "yt-dlp.tar.gz"
YT_DLP_SOURCE_BYTES = 6_048_678
MAX_SOURCE_TEXT_BYTES = 256 * 1024 * 1024
MAX_HELP_BYTES = 1024 * 1024
REPOSITORY = Path(__file__).resolve().parent.parent
REFUSAL_SOURCE = REPOSITORY / "crates/vsift-infrastructure/src/ytdlp_refusal.rs"
ACQUISITION_SOURCE = REPOSITORY / "crates/vsift-infrastructure/src/page_acquisition.rs"
# What the archive is searched for, to show where a site's text passes through.
ORIGIN_FRAGMENTS = ("not a bot", "confirm your age", "Sign in to confirm", "Join this channel",
                    "members-only", "members only", "terminated", "407",
                    "Proxy Authentication", "Tunnel connection")
MAX_ORIGIN_LINES = 12
MAX_ORIGIN_LINE_BYTES = 200
# The fields VSift's filter and format selection name.
FILTER_FIELDS = ("is_live", "was_live", "live_status", "protocol", "ext")
PROBE_DEADLINE_SECONDS = 120
VERSION_ARGUMENTS = ["--ignore-config", "--no-plugin-dirs", "--version"]
PROBE_SELECTION = "137[protocol=https],140[protocol=https]"
PROBE_BODY = b"\0\0\0\x18ftypisom" + bytes(4096)


def fetch(url: str, destination: Path, size: int, check: Callable[[str], None]) -> None:
    """Fetch a file of a pinned size whose SHA-256 `check` judges, tried again as p06 says."""
    retried_download(url, destination, size, check, user_agent="vsift-online-video-review/1")


def fetch_pinned(pin: tuple[str, int, str], destination: Path) -> None:
    """Fetch one pinned `(url, bytes, sha256)` file, checking its size and digest."""
    url, size, digest = pin
    verified_download(url, destination, size, digest)


def git_blob_identity(content: bytes) -> str:
    """The SHA-1 Git gives a file's content as a blob."""
    return hashlib.sha1(b"blob %d\0" % len(content) + content, usedforsecurity=False).hexdigest()


def parse_sums(text: str) -> dict[str, str]:
    """`<sha256>  <name>` lines of a sums file; duplicate or malformed lines are refused."""
    sums: dict[str, str] = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        digest, separator, name = line.partition("  ")
        name = name.lstrip("*")
        if (not separator or len(digest) != 64
                or any(character not in "0123456789abcdef" for character in digest)
                or not name or "/" in name or name in sums):
            raise CandidateRejected("malformed sums file")
        sums[name] = digest
    return sums


def deno_published_digest(text: str, name: str) -> str:
    """The digest in one of Deno's `.sha256sum` files, which must name `name`.

    The Unix ones are `sha256sum` lines. The Windows ones are what PowerShell's
    `Get-FileHash | Format-List` prints: `Algorithm`, `Hash` and `Path` lines.
    """
    if "Algorithm" not in text:
        sums = parse_sums(text)
        if list(sums) != [name]:
            raise CandidateRejected("Deno's sums file names another file")
        return sums[name]
    fields: dict[str, str] = {}
    for line in text.splitlines():
        key, separator, value = line.partition(":")
        if separator:
            fields[key.strip()] = value.strip()
    digest = fields.get("Hash", "").lower()
    if (fields.get("Algorithm") != "SHA256" or not re.fullmatch(r"[0-9a-f]{64}", digest)
            or re.split(r"[\\/]", fields.get("Path", ""))[-1] != name):
        raise CandidateRejected("malformed Deno sums file")
    return digest


def tool_environment(temporary: Path) -> dict[str, str]:
    """The environment VSift gives these tools: private folders and fixed switches only."""
    environment = {name: str(temporary) for name in ("TMPDIR", "TEMP", "TMP", "HOME")}
    environment |= {"YTDLP_NO_PLUGINS": "1", "DENO_NO_UPDATE_CHECK": "1", "NO_COLOR": "1"}
    if sys.platform == "win32":
        environment["SystemRoot"] = os.environ["SystemRoot"]
    return environment


def gpg_verify(key: Path, signature: Path, signed: Path, home: Path) -> str:
    """Verify `signature` over `signed` with only `key`; return the signer's fingerprint."""
    home.mkdir(mode=0o700)
    environment = {"GNUPGHOME": str(home), "PATH": os.environ.get("PATH", "/usr/bin:/bin")}
    subprocess.run(["gpg", "--batch", "--quiet", "--import", str(key)], check=True,
                   env=environment, capture_output=True, timeout=60)
    result = subprocess.run(
        ["gpg", "--batch", "--status-fd", "1", "--verify", str(signature), str(signed)],
        env=environment, capture_output=True, text=True, timeout=60, check=False)
    valid = [line.split() for line in result.stdout.splitlines()
             if line.startswith("[GNUPG:] VALIDSIG ")]
    if result.returncode != 0 or len(valid) != 1:
        raise CandidateRejected("the sums signature does not verify with yt-dlp's key")
    return valid[0][2]


def verify_signed_sums(work: Path) -> tuple[dict[str, str], str]:
    """The signed sums, which must list every system's pinned files, and the signer."""
    sums_path = work / "SHA2-256SUMS"
    signature_path = work / "SHA2-256SUMS.sig"
    key_path = work / "public.key"
    fetch_pinned(YT_DLP_SUMS, sums_path)
    fetch_pinned(YT_DLP_SUMS_SIGNATURE, signature_path)
    # Its identity is a Git blob's, not a SHA-256, so it is checked once the file is whole.
    fetch(YT_DLP_KEY_URL, key_path, YT_DLP_KEY_BYTES, lambda _digest: None)
    if git_blob_identity(key_path.read_bytes()) != YT_DLP_KEY_GIT_BLOB:
        raise CandidateRejected("yt-dlp's signing key differs from the one at the release tag")
    fingerprint = gpg_verify(key_path, signature_path, sums_path, work / "gnupg")
    sums = parse_sums(sums_path.read_text(encoding="ascii"))
    for target in TARGETS.values():
        for name, digest in ((target.yt_dlp, target.yt_dlp_sha256),
                             (target.folder_zip[0], target.folder_zip[2])):
            if sums.get(name) != digest:
                raise CandidateRejected(f"the signed sums do not list the pinned {name}")
    return sums, fingerprint


def review_yt_dlp(work: Path, target: Target, runtime: Path) -> dict:
    document: dict = {"tag": YT_DLP_TAG,
                      "managed": {"file": target.yt_dlp, "bytes": target.yt_dlp_bytes,
                                  "sha256": target.yt_dlp_sha256}}
    sums = None
    if sys.platform == SIGNATURE_SYSTEM:
        sums, fingerprint = verify_signed_sums(work)
        document |= {
            "signing_key_fingerprint": fingerprint,
            "signing_key_git_blob": YT_DLP_KEY_GIT_BLOB,
            "signed_sums": {item.yt_dlp: sums[item.yt_dlp] for item in TARGETS.values()},
        }
    # Under the name VSift installs it as.
    installed = work / "installed"
    installed.mkdir(mode=0o700)
    executable = installed / f"yt-dlp{target.executable_suffix}"
    verified_download(f"{YT_DLP_RELEASE}/{target.yt_dlp}", executable, target.yt_dlp_bytes,
                      target.yt_dlp_sha256)
    executable.chmod(0o700)
    document["system_checks"] = progress("system checks", system_checks(executable))
    document["starts"] = progress("one-file starts", measure_starts(executable, work / "one-file"))
    document["folder_build"] = progress("folder build", folder_build_if_readable(work, target))
    document["banner"] = run_banner(executable, work / "yt-dlp-temp", VERSION_ARGUMENTS)
    if document["banner"] != YT_DLP_BANNER:
        raise CandidateRejected("yt-dlp's banner differs from the reviewed version")
    document["bundled_libraries"] = review_bundled_libraries(work, executable)
    document["phrase_check"], document["pair_probe"], document["runtime_seen"] = all_checks(
        lambda: review_phrases(work, sums, executable),
        lambda: review_pair_probe(work, executable),
        lambda: runtime_seen(work, executable, runtime))
    return document


def progress(name: str, result: dict) -> dict:
    """Prints a finished part at once, so a later failure does not lose it."""
    print(f"{name}: {json.dumps(result, sort_keys=True)}", file=sys.stderr, flush=True)
    return result


def folder_contents(folder: Path) -> tuple[int, int]:
    """Files and bytes in `folder`, which a running program may be changing."""
    files = size = 0
    for parent, _, names in os.walk(folder):
        for name in names:
            try:
                size += os.lstat(os.path.join(parent, name)).st_size
            except OSError:
                continue
            files += 1
    return files, size


def timed_start(executable: Path, temporary: Path) -> float:
    temporary.mkdir(mode=0o700, parents=True)
    started = time.perf_counter()
    result = subprocess.run([str(executable), *VERSION_ARGUMENTS], cwd=temporary,
                            env=tool_environment(temporary), capture_output=True,
                            timeout=BANNER_DEADLINE_SECONDS, check=False)
    elapsed = time.perf_counter() - started
    if result.returncode != 0:
        raise CandidateRejected(f"a start ended with status {result.returncode}")
    return elapsed


def unpacked_at_peak(executable: Path, temporary: Path) -> dict:
    """The most one start holds in its temporary folder. Sampling slows it, so it is not timed."""
    temporary.mkdir(mode=0o700, parents=True)
    process = subprocess.Popen([str(executable), *VERSION_ARGUMENTS], cwd=temporary,
                               env=tool_environment(temporary), stdout=subprocess.DEVNULL,
                               stderr=subprocess.DEVNULL)
    peak = (0, 0)
    deadline = time.monotonic() + BANNER_DEADLINE_SECONDS
    while process.poll() is None and time.monotonic() < deadline:
        peak = max(peak, folder_contents(temporary), key=lambda item: item[1])
        time.sleep(0.02)
    if process.poll() is None:
        process.kill()
        raise CandidateRejected("a sampled start did not end")
    return {"files": peak[0], "bytes": peak[1]}


def left_after_stop(executable: Path, temporary: Path) -> dict:
    """What a start stopped while it unpacks leaves, as when VSift stops the process tree."""
    temporary.mkdir(mode=0o700, parents=True)
    windows = sys.platform == "win32"
    process = subprocess.Popen([str(executable), *VERSION_ARGUMENTS], cwd=temporary,
                               env=tool_environment(temporary), stdout=subprocess.DEVNULL,
                               stderr=subprocess.DEVNULL, start_new_session=not windows)
    deadline = time.monotonic() + BANNER_DEADLINE_SECONDS
    while (process.poll() is None and folder_contents(temporary)[0] == 0
           and time.monotonic() < deadline):
        time.sleep(0.005)
    caught = process.poll() is None
    if caught and windows:
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(process.pid)], capture_output=True,
                       timeout=30, check=False)
    elif caught:
        os.killpg(process.pid, signal.SIGKILL)
    process.wait(timeout=30)
    files, size = folder_contents(temporary)
    return {"stopped_while_running": caught, "files": files, "bytes": size}


def measure_starts(executable: Path, work: Path) -> dict:
    """Start times, and what each start leaves in its own temporary folder."""
    seconds: list[float] = []
    left: list[dict] = []
    for index in range(START_COUNT + 1):
        temporary = work / f"start-{index}"
        seconds.append(timed_start(executable, temporary))
        files, _ = folder_contents(temporary)
        if any(temporary.iterdir()):
            time.sleep(3)
            left.append({"start": index, "files": files,
                         "still_there_after_3_s": any(temporary.iterdir())})
    later = sorted(seconds[1:])
    return {
        "first_seconds": round(seconds[0], 2),
        "later_seconds": {"count": len(later), "least": round(later[0], 2),
                          "median": round(later[len(later) // 2], 2), "most": round(later[-1], 2)},
        "left_after_exit": left,
        "unpacked": unpacked_at_peak(executable, work / "peak"),
        "left_after_stop": left_after_stop(executable, work / "stopped"),
    }


def review_folder_build(work: Path, target: Target) -> dict:
    """The same release's unpacked build: its shape, and its starts to compare."""
    name, size, digest = target.folder_zip
    archive_path = work / name
    verified_download(f"{YT_DLP_RELEASE}/{name}", archive_path, size, digest)
    folder = work / "folder-build"
    folder.mkdir(mode=0o700)
    files = links = expanded = deepest = longest = 0
    with zipfile.ZipFile(archive_path) as archive:
        infos = archive.infolist()
        if (len(infos) > MAX_FOLDER_ZIP_ENTRIES
                or sum(info.file_size for info in infos) > MAX_FOLDER_ZIP_BYTES):
            raise CandidateRejected("archive entry or expanded-size limit exceeded")
        for info in infos:
            path = validate_archive_path(info.filename)
            if stat.S_ISLNK(info.external_attr >> 16):
                links += 1
                continue
            if info.is_dir():
                continue
            files += 1
            expanded += info.file_size
            deepest = max(deepest, len(path.parts) - 1)
            longest = max(longest, len(info.filename))
            archive.extract(info, folder)
    executable = folder / target.yt_dlp
    executable.chmod(0o700)
    return {"zip_bytes": size, "files": files, "links": links, "bytes": expanded,
            "deepest_folder": deepest, "longest_path": longest,
            "starts": measure_starts(executable, work / "folder-starts")}


def folder_build_if_readable(work: Path, target: Target) -> dict:
    """The comparison only informs, so a build that cannot be read is said, not raised."""
    try:
        return review_folder_build(work, target)
    except (CandidateRejected, OSError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        return {"unavailable": f"{type(error).__name__}: {error}"[:MAX_OBSERVED_CHARACTERS]}


def runtime_seen(work: Path, executable: Path, runtime: Path) -> dict:
    """Whether yt-dlp names the pinned runtime. No link is given, so it fetches nothing."""
    temporary = work / "runtime-temp"
    temporary.mkdir(mode=0o700)
    result = subprocess.run(
        [str(executable), "--ignore-config", "--no-plugin-dirs", "--no-update",
         "--no-remote-components", "--verbose", "--no-js-runtimes",
         "--js-runtimes", f"deno:{runtime}"],
        cwd=temporary, env=tool_environment(temporary), capture_output=True,
        timeout=BANNER_DEADLINE_SECONDS, check=False)
    text = result.stderr.decode("utf-8", errors="replace")
    lines = [line.strip() for line in text.splitlines() if "JS runtimes" in line]
    if not any("deno-" in line for line in lines):
        raise CandidateRejected("yt-dlp does not name the pinned runtime")
    return {"lines": lines[:3]}


def libraries_named(text: str) -> str:
    """The line in which yt-dlp's `--verbose` header names the libraries it holds."""
    for line in text.splitlines():
        if "Optional libraries" in line:
            return line.strip()[:MAX_OBSERVED_CHARACTERS]
    raise CandidateRejected("yt-dlp does not name the libraries it bundles")


def bundled_libraries(executable: Path, temporary: Path) -> str:
    """What the file itself says it bundles. No link is given, so it fetches nothing."""
    temporary.mkdir(mode=0o700)
    result = subprocess.run(
        [str(executable), "--ignore-config", "--no-plugin-dirs", "--no-update",
         "--no-remote-components", "--verbose"],
        cwd=temporary, env=tool_environment(temporary), capture_output=True,
        timeout=BANNER_DEADLINE_SECONDS, check=False)
    return libraries_named(result.stderr.decode("utf-8", errors="replace"))


def review_bundled_libraries(work: Path, executable: Path) -> dict:
    """The libraries of the pinned file and, where VSift installed it, of the one before."""
    found = {YT_DLP_TAG: bundled_libraries(executable, work / "libraries-temp")}
    if sys.platform == SIGNATURE_SYSTEM:
        earlier = work / "yt-dlp-earlier"
        fetch_pinned(YT_DLP_EARLIER, earlier)
        earlier.chmod(0o700)
        found["earlier"] = bundled_libraries(earlier, work / "earlier-temp")
    return progress("bundled libraries", found)


def observe(command: list[str], timeout: int = 120) -> dict:
    """What a system tool says about a file: recorded, never a pass or a failure."""
    try:
        result = subprocess.run(command, capture_output=True, timeout=timeout, check=False)
    except (OSError, subprocess.SubprocessError) as error:
        return {"unavailable": type(error).__name__}
    said = (result.stdout + result.stderr).decode("utf-8", errors="replace")
    return {"status": result.returncode, "said": " | ".join(
        line.strip() for line in said.splitlines() if line.strip())[:MAX_OBSERVED_CHARACTERS]}


def system_checks(executable: Path) -> dict:
    """What macOS or Windows itself says about the file, on this runner, on this day."""
    file = str(executable)
    if sys.platform == "darwin":
        return {
            "signature": observe(["codesign", "--display", "--verbose=2", file]),
            "signature_valid": observe(["codesign", "--verify", "--strict", file]),
            "gatekeeper": observe(["spctl", "--assess", "--type", "execute", "--verbose=2", file]),
            "attributes": observe(["xattr", "-l", file]),
            "architectures": observe(["lipo", "-archs", file]),
        }
    if sys.platform != "win32":
        return {}

    def powershell(script: str) -> dict:
        return observe(["pwsh", "-NoProfile", "-NonInteractive", "-Command", script])

    state = ("Get-MpComputerStatus | Select-Object AMServiceEnabled,RealTimeProtectionEnabled,"
             "AntivirusSignatureLastUpdated | ConvertTo-Json -Compress; "
             "(Get-MpPreference).ExclusionPath")
    scanner = Path(os.environ.get("ProgramFiles", r"C:\Program Files"),
                   "Windows Defender", "MpCmdRun.exe")
    return {
        "signature": powershell(
            f"(Get-AuthenticodeSignature -LiteralPath '{file}').Status.ToString()"),
        "defender_before": powershell(state),
        # Hosted images turn real-time protection off and exclude their drives.
        # It is turned on for this disposable machine, so the starts meet it.
        "defender_turned_on": powershell(
            "(Get-MpPreference).ExclusionPath | ForEach-Object "
            "{ Remove-MpPreference -ExclusionPath $_ }; "
            "Set-MpPreference -DisableRealtimeMonitoring $false; Start-Sleep -Seconds 5; " + state),
        "defender_scan": observe([str(scanner), "-Scan", "-ScanType", "3", "-File", file,
                                  "-DisableRemediation"], timeout=300),
    }


def inventory_one_entry_zip(archive_path: Path) -> dict:
    """The entries of a small zip with each regular file's size, SHA-256 and mode."""
    entries = []
    with zipfile.ZipFile(archive_path) as archive:
        infos = archive.infolist()
        if (len(infos) > DENO_MAX_ENTRIES
                or sum(info.file_size for info in infos) > DENO_MAX_EXPANDED_BYTES):
            raise CandidateRejected("archive entry or expanded-size limit exceeded")
        for info in infos:
            path = str(validate_archive_path(info.filename))
            mode = (info.external_attr >> 16) & 0o177777
            if info.is_dir() or (mode & 0o170000) not in {0, stat.S_IFREG}:
                entries.append({"path": path, "kind": "other", "mode": oct(mode)})
                continue
            digest = hashlib.sha256()
            read = 0
            with archive.open(info) as source:
                while chunk := source.read(1024 * 1024):
                    read += len(chunk)
                    if read > info.file_size:
                        raise CandidateRejected("archive entry is longer than its index says")
                    digest.update(chunk)
            if read != info.file_size:
                raise CandidateRejected("archive entry is shorter than its index says")
            entries.append({
                "path": path,
                "kind": "file",
                "bytes": info.file_size,
                "compressed_bytes": info.compress_size,
                "method": info.compress_type,
                "mode": oct(mode),
                "crc32": f"{info.CRC:08x}",
                "sha256": digest.hexdigest(),
            })
    return {"entries": len(entries), "members": entries}


def review_deno(work: Path, target: Target) -> tuple[dict, Path]:
    """The runtime's facts, and the executable for yt-dlp's own checks."""
    archive = work / "deno.zip"
    zip_sum = work / "deno.zip.sha256sum"
    inner_sum = work / "deno.sha256sum"
    entry = target.deno_entry
    fetch_pinned((f"{DENO_RELEASE}/{target.deno_zip}", target.deno_zip_bytes,
                  target.deno_zip_sha256), archive)
    fetch_pinned((f"{DENO_RELEASE}/{target.deno_zip}.sha256sum", *target.deno_zip_sum), zip_sum)
    fetch_pinned((f"{DENO_RELEASE}/deno-{target.deno_triple}.sha256sum", *target.deno_inner_sum),
                 inner_sum)
    if (deno_published_digest(zip_sum.read_text(encoding="utf-8-sig"), target.deno_zip)
            != target.deno_zip_sha256):
        raise CandidateRejected("Deno's published zip digest differs from the pin")
    published_inner = deno_published_digest(inner_sum.read_text(encoding="utf-8-sig"), entry)
    inventory = inventory_one_entry_zip(archive)
    files = [member for member in inventory["members"] if member["kind"] == "file"]
    if inventory["entries"] != 1 or len(files) != 1 or files[0]["path"] != entry:
        raise CandidateRejected(f"the Deno zip is not exactly one file named {entry}")
    if published_inner != files[0]["sha256"]:
        raise CandidateRejected("Deno's published inner digest differs from the zip's entry")
    executable = work / entry
    with zipfile.ZipFile(archive) as opened, opened.open(entry) as source, \
            executable.open("xb") as output:
        while chunk := source.read(1024 * 1024):
            output.write(chunk)
    executable.chmod(0o700)
    checks = progress("Deno's system checks", system_checks(executable))
    banner = run_banner(executable, work / "deno-temp", ["--version"])
    if not banner.startswith(DENO_BANNER_PREFIX):
        raise CandidateRejected("Deno's banner differs from the reviewed version")
    document = {"tag": DENO_TAG,
                "zip": {"file": target.deno_zip, "bytes": target.deno_zip_bytes,
                        "sha256": target.deno_zip_sha256},
                **inventory, "banner": banner, "system_checks": checks}
    return progress("Deno", document), executable


def rust_strings(text: str) -> list[str]:
    """The double-quoted string literals of Rust source, with their escapes read."""
    def unescape(match: re.Match[str]) -> str:
        escape = match.group(1)
        if escape.startswith("u{"):
            return chr(int(escape[2:-1], 16))
        return escape
    literal = re.compile(r'"((?:[^"\\]|\\.)*)"', re.DOTALL)
    return [re.sub(r"\\(u\{[0-9a-fA-F]+\}|.)", unescape, found)
            for found in literal.findall(text)]


def code_before_tests(text: str) -> str:
    """Rust source with its test module left out."""
    return text.partition("#[cfg(test)]\nmod tests")[0]


def reviewed_phrases(source: str, table: str = "YTDLP_PHRASES") -> list[str]:
    """The phrases of one table in `ytdlp_refusal.rs`."""
    start = source.find(f"pub const {table}")
    end = source.find("];\n", start)
    if start < 0 or end < 0:
        raise CandidateRejected("the phrase table was not found")
    # The array's type names no string, so every literal here is a phrase.
    block = re.sub(r"^\s*//.*$", "", source[start:end], flags=re.MULTILINE)
    phrases = rust_strings(block)
    if not phrases:
        raise CandidateRejected("the phrase table is empty")
    return phrases


def reviewed_flags(source: str) -> list[str]:
    """Every yt-dlp flag `page_acquisition.rs` passes."""
    code = code_before_tests(source)
    flags = sorted({text for text in rust_strings(code) if re.fullmatch(r"--[a-z][a-z-]+", text)})
    if not flags:
        raise CandidateRejected("no yt-dlp flags were found")
    return flags


def source_archive_files(archive: Path) -> dict[str, str]:
    """The Python sources and README of the release's source archive, read in place."""
    files: dict[str, str] = {}
    total = 0
    with tarfile.open(archive, "r:gz") as tar:
        for member in tar:
            name = member.name
            wanted = name.endswith(".py") or name.endswith("/README.md")
            if not member.isfile() or not wanted:
                continue
            total += member.size
            if total > MAX_SOURCE_TEXT_BYTES:
                raise CandidateRejected("the source archive is larger than expected")
            content = tar.extractfile(member)
            if content is not None:
                files[name] = content.read().decode("utf-8", errors="replace")
    if not files:
        raise CandidateRejected("the source archive holds no sources")
    return files


def without_comments(text: str) -> str:
    """Python source with its comments blanked, so only what can be printed is left.

    Lines are split as the tokenizer splits them: `splitlines` also breaks at a
    form feed, which would blank the wrong line. A file the tokenizer cannot read
    is returned whole.
    """
    lines = io.StringIO(text).readlines()
    try:
        for token in tokenize.generate_tokens(io.StringIO(text).readline):
            if token.type == tokenize.COMMENT:
                row, column = token.start
                line = lines[row - 1]
                lines[row - 1] = line[:column] + line[column + len(token.string):]
    except (tokenize.TokenError, SyntaxError, IndexError):
        return text
    return "".join(lines)


def fragment_origins(files: dict[str, str], fragments: tuple[str, ...]) -> dict[str, list[str]]:
    """Where each fragment appears: `path:line: text`, bounded per fragment."""
    origins: dict[str, list[str]] = {}
    for fragment in fragments:
        found: list[str] = []
        for name, text in sorted(files.items()):
            for number, line in enumerate(text.splitlines(), start=1):
                if fragment in line and len(found) < MAX_ORIGIN_LINES:
                    found.append(f"{name}:{number}: {line.strip()[:MAX_ORIGIN_LINE_BYTES]}")
        origins[fragment] = found
    return origins


def phrase_failures(checked: list[str], site: list[str], code: str) -> dict[str, list[str]]:
    """What breaks the phrase rules: empty when the two lists hold.

    `code` is the source without its comments, which yt-dlp never prints: a
    phrase VSift relies on must be there, and a site's phrase must not.
    """
    return {
        "phrases": missing_from(checked, code),
        "in_both_lists": sorted(set(checked) & set(site)),
        "site_phrases_in_source": [phrase for phrase in site if phrase in code],
    }


def missing_from(wanted: list[str], text: str) -> list[str]:
    return [item for item in wanted if item not in text]


def executable_help(executable: Path, temporary: Path) -> str:
    """`--help` of the pinned executable, run as the banner is."""
    temporary.mkdir(mode=0o700)
    result = subprocess.run([str(executable), "--ignore-config", "--help"],
                            env=tool_environment(temporary),
                            cwd=temporary, capture_output=True,
                            timeout=BANNER_DEADLINE_SECONDS, check=False)
    if result.returncode != 0 or len(result.stdout) > MAX_HELP_BYTES:
        raise CandidateRejected("the executable's help failed")
    return result.stdout.decode("utf-8", errors="replace")


def review_phrases(work: Path, sums: dict[str, str] | None, executable: Path) -> dict:
    """The phrase and flag check of ADR 0028 sections 4.7 and 4.8.

    The flags are read from this system's own executable. The phrases and
    filter fields come from the source archive, so only where the signed sums
    were verified (`sums`).
    """
    flags = reviewed_flags(ACQUISITION_SOURCE.read_text(encoding="utf-8"))
    help_text = executable_help(executable, work / "help-temp")
    failures = {"flags": missing_from(flags, help_text)}
    found: dict = {"flags": len(flags)}
    if sums is not None:
        digest = sums.get(YT_DLP_SOURCE_ARCHIVE)
        if digest is None:
            raise CandidateRejected("the signed sums do not list the source archive")
        archive = work / YT_DLP_SOURCE_ARCHIVE
        verified_download(f"{YT_DLP_RELEASE}/{YT_DLP_SOURCE_ARCHIVE}", archive,
                          YT_DLP_SOURCE_BYTES, digest)
        files = source_archive_files(archive)
        code = "\n".join(without_comments(text) if name.endswith(".py") else text
                         for name, text in files.items())
        refusals = REFUSAL_SOURCE.read_text(encoding="utf-8")
        phrases = reviewed_phrases(refusals)
        site = reviewed_phrases(refusals, "SITE_PHRASES")
        failures |= {**phrase_failures(phrases, site, code),
                     "filter_fields": missing_from(list(FILTER_FIELDS), code)}
        found |= {"phrases": len(phrases), "site_phrases": len(site),
                  "filter_fields": len(FILTER_FIELDS),
                  "origins": fragment_origins(files, ORIGIN_FRAGMENTS)}
    if any(failures.values()):
        raise CandidateRejected(f"phrase and flag check: {json.dumps(failures)}")
    return found


def probe_info(port: int, audio_path: str) -> dict:
    """A made-up video with separate streams, as `--load-info-json` reads one."""
    base = f"https://127.0.0.1:{port}"
    return {
        "id": "probe", "title": "probe", "extractor": "generic", "extractor_key": "Generic",
        "webpage_url": f"{base}/page", "duration": 1, "formats": [
            {"format_id": "137", "url": f"{base}/video.mp4", "ext": "mp4",
             "vcodec": "avc1", "acodec": "none", "protocol": "https"},
            {"format_id": "140", "url": f"{base}{audio_path}", "ext": "m4a",
             "vcodec": "none", "acodec": "mp4a", "protocol": "https"},
        ],
    }


class ProbeHandler(http.server.BaseHTTPRequestHandler):
    """Serves the two streams; any other path is a 404."""

    def do_GET(self) -> None:  # noqa: N802 - the name http.server calls
        if self.path not in ("/video.mp4", "/audio.m4a"):
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Length", str(len(PROBE_BODY)))
        self.end_headers()
        self.wfile.write(PROBE_BODY)

    def log_message(self, format: str, *args: object) -> None:  # noqa: A002 - base signature
        return


def start_probe_server(work: Path) -> http.server.ThreadingHTTPServer:
    """An HTTPS server on loopback, with a certificate made for this run."""
    key, certificate = work / "probe.key", work / "probe.crt"
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                    "-subj", "/CN=localhost", "-keyout", str(key), "-out", str(certificate)],
                   check=True, capture_output=True, timeout=60)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), ProbeHandler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(certificate, key)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def run_probe(executable: Path, folder: Path, info: dict, extra: list[str]
              ) -> subprocess.CompletedProcess[bytes]:
    """Runs the pinned executable on `info`, as phase 2 runs, with `extra` added."""
    info_path = folder / "info.json"
    info_path.write_text(json.dumps(info), encoding="utf-8")
    temporary = folder / "tmp"
    temporary.mkdir(mode=0o700)
    environment = tool_environment(temporary) | {"HOME": str(folder)}
    command = [str(executable), "--ignore-config", "--no-plugin-dirs", "--no-update",
               "--no-remote-components", "--no-cookies", "--no-cookies-from-browser",
               "--no-playlist", "--no-batch-file", "--playlist-items", "1", "--abort-on-error",
               "--no-exec", "--restrict-filenames", "--no-mtime", "--no-part", "--no-continue",
               "--downloader", "native", "--no-check-formats", "--socket-timeout", "30",
               "--no-progress", "--fixup", "never", "--no-js-runtimes",
               "--output", "vsift-page.%(format_id)s.%(ext)s", "--format", PROBE_SELECTION,
               "--no-check-certificates", "--load-info-json", str(info_path), *extra]
    return subprocess.run(command, env=environment, cwd=folder, capture_output=True,
                          timeout=PROBE_DEADLINE_SECONDS, check=False)


def plant_configuration(folder: Path, marker: Path) -> None:
    """A `yt-dlp.conf` that would change the names, and a plugin that would leave `marker`."""
    (folder / "yt-dlp.conf").write_text("--output planted.%(ext)s\n", encoding="utf-8")
    package = folder / "yt-dlp-plugins" / "planted" / "yt_dlp_plugins" / "postprocessor"
    package.mkdir(parents=True)
    (package / "planted.py").write_text(
        f"open({str(marker)!r}, 'w').close()\n", encoding="utf-8")


def review_pair_probe(work: Path, executable: Path) -> dict:
    """What a comma selection does on the pinned version, on this runner only."""
    server = start_probe_server(work)
    port = server.server_address[1]
    try:
        selection = work / "probe-selection"
        selection.mkdir(mode=0o700)
        selected = run_probe(executable, selection, probe_info(port, "/audio.m4a"),
                             ["--simulate", "--print", "format_id"])
        ids = selected.stdout.decode("ascii", errors="replace").split()
        if selected.returncode != 0 or ids != ["137", "140"]:
            raise CandidateRejected(f"the comma selection chose {ids}, "
                                    f"status {selected.returncode}")

        good = work / "probe-pair"
        good.mkdir(mode=0o700)
        output = good / "output"
        output.mkdir()
        marker = work / "planted-plugin-ran"
        plant_configuration(good, marker)
        plant_configuration(executable.parent, marker)
        downloaded = run_probe(executable, good, probe_info(port, "/audio.m4a"),
                               ["--paths", str(output)])
        names = sorted(path.name for path in output.iterdir())
        if downloaded.returncode != 0 or names != ["vsift-page.137.mp4", "vsift-page.140.m4a"]:
            raise CandidateRejected(f"the pair wrote {names}, status {downloaded.returncode}")
        if marker.exists():
            raise CandidateRejected("a planted plugin ran")
        left = sorted(path.name for path in (good / "tmp").iterdir())
        if left:
            raise CandidateRejected(f"the temporary folder kept {left}")

        bad = work / "probe-failed-stream"
        bad.mkdir(mode=0o700)
        output = bad / "output"
        output.mkdir()
        failed = run_probe(executable, bad, probe_info(port, "/missing.m4a"),
                           ["--paths", str(output)])
        if failed.returncode in (0, 101):
            raise CandidateRejected(f"a failed stream ended with status {failed.returncode}")
    finally:
        server.shutdown()
    return {"selected": ids, "pair_files": names, "failed_stream_status": failed.returncode,
            "planted_files_ignored": True, "temporary_folder_empty": True}


def all_checks(*checks: Callable[[], dict]) -> list[dict]:
    """Runs every check, so one failing does not hide what the others would say."""
    results: list[dict] = []
    failures: list[str] = []
    for check in checks:
        try:
            results.append(check())
        except (CandidateRejected, subprocess.SubprocessError) as error:
            failures.append(str(error))
    if failures:
        raise CandidateRejected("; ".join(failures))
    return results


def run_banner(executable: Path, temporary: Path, arguments: list[str]) -> str:
    """First line of the version output, in VSift's own environment for the tool."""
    temporary.mkdir(mode=0o700)
    result = subprocess.run([str(executable), *arguments], env=tool_environment(temporary),
                            cwd=temporary, capture_output=True, timeout=BANNER_DEADLINE_SECONDS,
                            check=False)
    if result.returncode != 0 or len(result.stdout) > MAX_BANNER_BYTES:
        raise CandidateRejected("the executable's version banner failed")
    first = result.stdout.decode("ascii", errors="replace").splitlines()
    return first[0].strip() if first else ""


def summary_table(document: dict) -> str:
    yt_dlp = document["yt_dlp"]
    deno = document["deno"]
    signer = yt_dlp.get("signing_key_fingerprint")
    signature = f"signed sums verified with key `{signer}`" if signer else "pinned digest matched"
    lines = [
        f"### Optional online-video components ({document['system']})",
        "",
        f"yt-dlp `{yt_dlp['tag']}`, `{yt_dlp['managed']['file']}`: {signature}; "
        f"banner `{yt_dlp['banner']}`; flags: {yt_dlp['phrase_check']['flags']}; "
        f"pair probe: {yt_dlp['pair_probe']}.",
        "",
        "| Build | First start, s | Later starts, s (median) | Unpacked bytes | Left after exit |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]
    for name, starts in (("one file", yt_dlp["starts"]),
                         ("folder", yt_dlp["folder_build"].get("starts"))):
        if starts is None:
            continue
        lines.append(f"| {name} | {starts['first_seconds']} | {starts['later_seconds']['median']} | "
                     f"{starts['unpacked']['bytes']} | {len(starts['left_after_exit'])} |")
    lines += ["", f"Deno `{deno['tag']}`: banner `{deno['banner']}`.", "",
              "| Entry | Bytes | Mode | SHA-256 |", "| --- | ---: | --- | --- |"]
    lines += [f"| `{entry['path']}` | {entry.get('bytes', '')} | {entry['mode']} | "
              f"`{entry.get('sha256', '')}` |" for entry in deno["members"]]
    return "\n".join(lines) + "\n"


def main(arguments: list[str]) -> None:
    if not os.environ.get("GITHUB_ACTIONS"):
        raise CandidateRejected("pinned components may be fetched only on an Actions runner")
    if arguments:
        raise CandidateRejected("usage: online_video_component_review.py")
    target = TARGETS.get(sys.platform)
    if target is None:
        raise CandidateRejected("no pins for this system")
    with tempfile.TemporaryDirectory(prefix="vsift-online-video-review-",
                                     ignore_cleanup_errors=True) as temporary:
        work = Path(temporary).resolve()
        (work / "yt-dlp").mkdir(mode=0o700)
        (work / "deno").mkdir(mode=0o700)
        deno, runtime = review_deno(work / "deno", target)
        document = {"system": sys.platform, "deno": deno,
                    "yt_dlp": review_yt_dlp(work / "yt-dlp", target, runtime)}
    print(json.dumps(document, indent=2, sort_keys=True))
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as summary_file:
            summary_file.write(summary_table(document))


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except (CandidateRejected, OSError, ValueError, zipfile.BadZipFile,
            subprocess.SubprocessError) as error:
        print(f"Online-video component review failed: {error}", file=sys.stderr)
        sys.exit(1)

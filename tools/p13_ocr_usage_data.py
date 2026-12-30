"""Check that VSift's managed OCR runner sends no usage data (L-325).

The runner ships with Microsoft's ONNX Runtime, whose official builds for Linux and
macOS send usage data by default. VSift switches that off with an environment
variable at every start. When it is on, the library makes a folder in the user's home
during a reading (``read``), not when the runner only describes itself, so both commands
look after a reading:

- ``absent`` fails if the folder exists. The workflow runs it before the managed
  install, to show that the machine starts clean, and after VSift installed the runner
  and read a recording's frames with it.
- ``control`` shows that ``absent`` can see the fault. It starts the installed runner
  as VSift does (an empty environment, one real reading) twice: with VSift's variable
  the folder must not appear, and without it the folder must. Both runs have no
  network, which is proven first, so the control sends nothing; what it queued is
  deleted with the folder.

It runs on a disposable GitHub Actions runner only (it refuses anywhere else, because
it deletes the folder, which on a person's machine belongs to other programs too). It
makes no request. It prints file names and sizes and whether the runner's path is in the
files, never the contents.
"""

from __future__ import annotations

import os
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

RUNNER_NAME = "vsift-ocr-runner"
BASE_PATTERN = "vsift-p13-real-ocr-*"
SWITCH = "ORT_DISABLE_TELEMETRY=1"
ENDPOINT = b"events.data.microsoft.com"
RUN_SECONDS = 120
CONNECT = (
    "import socket,sys\n"
    "try:\n"
    "    socket.create_connection(('127.0.0.1', int(sys.argv[1])), 5).close()\n"
    "except OSError:\n"
    "    sys.exit(7)\n"
)
NO_CONNECTION = 7


class CheckError(Exception):
    """The check failed, or could not show what it is for."""


def usage_data_folder(platform: str, home: Path) -> Path:
    """Where ONNX Runtime 1.31.0 keeps its device id and unsent events."""
    if platform == "darwin":
        base = home / "Library" / "Application Support"
    elif platform == "linux":
        base = home / ".cache"
    else:
        raise CheckError(f"no such folder is known on {platform}")
    return base / "Microsoft" / "DeveloperTools" / ".onnxruntime"


def account_home() -> Path:
    """The account's home, which the library uses when HOME is not set."""
    import pwd

    return Path(pwd.getpwuid(os.getuid()).pw_dir)


def contents(folder: Path) -> list[str]:
    """The names and sizes in `folder`, never what the files hold."""
    return sorted(
        f"{path.relative_to(folder)} ({path.stat().st_size} bytes)"
        for path in folder.rglob("*")
        if path.is_file()
    )


def names_the_runner(folder: Path, runner: Path) -> bool:
    """Whether a file in `folder` holds the runner's full path, as given or resolved."""
    paths = {os.fsencode(runner), os.fsencode(runner.resolve())}
    files = [path.read_bytes() for path in folder.rglob("*") if path.is_file()]
    return any(path in data for path in paths for data in files)


def require_absent(folder: Path, when: str) -> None:
    if folder.exists():
        raise CheckError(f"{when}: ONNX Runtime's usage-data folder exists: {contents(folder)}")
    print(f"{when}: no usage-data folder")


def without_network(platform: str) -> list[str]:
    """What to put before a command so that it has no network, not even loopback."""
    if platform == "darwin":
        return ["sandbox-exec", "-p", "(version 1)(allow default)(deny network*)"]
    if platform == "linux":
        user, group = str(os.getuid()), str(os.getgid())
        return [
            "sudo", "unshare", "--net", "--",
            "setpriv", f"--reuid={user}", f"--regid={group}", "--clear-groups", "--",
        ]  # fmt: skip
    raise CheckError(f"no way to cut the network is known on {platform}")


def require_no_network(prefix: list[str]) -> None:
    """Shows with a local listener that `prefix` cuts the network and nothing else does."""
    with socket.create_server(("127.0.0.1", 0)) as listener:
        connect = [sys.executable, "-I", "-c", CONNECT, str(listener.getsockname()[1])]
        plain = subprocess.run(connect, timeout=60, check=False).returncode
        cut = subprocess.run([*prefix, *connect], timeout=60, check=False).returncode
    if plain != 0:
        raise CheckError("the local listener cannot be reached, so nothing is shown")
    if cut != NO_CONNECTION:
        raise CheckError(f"the network is not cut off (status {cut}); the control is not run")
    print("the network is cut off for the control runs")


def blank_png(width: int, height: int) -> bytes:
    """A white 8-bit RGB PNG with a dark bar, enough for a real reading."""

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    light, dark = b"\0" + b"\xff" * (3 * width), b"\0" + b"\x20" * (3 * width)
    rows = b"".join(dark if height // 3 < row < height // 2 else light for row in range(height))
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(rows))
        + chunk(b"IEND", b"")
    )


def installed_runner(parent: Path) -> Path:
    """The one runner the kept managed install under `parent` holds."""
    found = [
        path
        for path in parent.glob(f"{BASE_PATTERN}/**/{RUNNER_NAME}")
        if path.is_file() and not path.is_symlink()
    ]
    if len(found) != 1:
        raise CheckError(f"expected one installed {RUNNER_NAME}, found {len(found)}")
    return found[0]


def report_library(runner: Path) -> None:
    """Whether the installed library's bytes name the address usage data goes to."""
    for library in sorted(runner.parent.rglob("libonnxruntime*")):
        if library.is_file():
            named = "names" if ENDPOINT in library.read_bytes() else "does not name"
            print(f"{library.name} {named} {ENDPOINT.decode()}")


def read_once(prefix: list[str], runner: Path, image: Path, environment: list[str]) -> None:
    command = [
        *prefix, "env", "-i", *environment,
        str(runner), "read", "--threads", "1", "--max-lines", "16", str(image),
    ]  # fmt: skip
    result = subprocess.run(
        command, cwd=runner.parent, capture_output=True, timeout=RUN_SECONDS, check=False
    )
    if result.returncode != 0:
        raise CheckError(f"the runner ended with status {result.returncode}")


def control(platform: str, folder: Path, runner: Path) -> None:
    require_absent(folder, "before the control")
    report_library(runner)
    prefix = without_network(platform)
    require_no_network(prefix)
    with tempfile.TemporaryDirectory() as work:
        image = Path(work) / "frame.png"
        image.write_bytes(blank_png(320, 96))
        read_once(prefix, runner, image, [SWITCH])
        require_absent(folder, "a reading with VSift's variable")
        try:
            read_once(prefix, runner, image, [])
            if not folder.exists():
                raise CheckError(
                    "a reading without the variable made no folder either, so this check "
                    "cannot see the fault it is for"
                )
            print(f"a reading without VSift's variable: the folder appeared: {contents(folder)}")
            holds = "holds" if names_the_runner(folder, runner) else "does not hold"
            print(f"what waits there {holds} the runner's full path")
        finally:
            shutil.rmtree(folder, ignore_errors=True)
    require_absent(folder, "after the control")


def main(arguments: list[str]) -> int:
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        print("refused: this check runs on a disposable GitHub-hosted runner only", file=sys.stderr)
        return 2
    try:
        folder = usage_data_folder(sys.platform, account_home())
        if arguments == ["absent"]:
            require_absent(folder, "now")
        elif arguments == ["control"]:
            control(sys.platform, folder, installed_runner(Path(tempfile.gettempdir())))
        else:
            print("usage: p13_ocr_usage_data.py absent|control", file=sys.stderr)
            return 2
    except (CheckError, OSError, subprocess.SubprocessError) as error:
        print(f"failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

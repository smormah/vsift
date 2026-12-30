"""THROWAWAY BRANCH ONLY (Q20, never merged): the S4 caption reference of the experiment.

Fetches, on a disposable hosted runner, each pinned Commons caption revision that
tools/q20-experiment/items.json names for an S4 item's scored stretch (RM01 0-120 s and
RM07 120-240 s, as Q2 scored them), and writes it to `<dest>/<item>.srt` only after it
holds its pin: the revision id, the size in bytes and the SHA-1 Commons records for the
revision's text. Commons gives no SHA-256 for a revision; a revision id never changes its
text, so the SHA-1 detects a wrong or damaged answer.

HTTPS only, User-Agent `vsift-maintenance-check`, no token, the answer bounded in size.
Nothing of the text is printed: the log gets each item's verdict and sizes only. The
experiment test reads the files and reports counts only.

A refusal (for example HTTP 429) or a pin that does not hold leaves that item's file
unwritten; the experiment then reports the item's stretch as unavailable and scores the
whole file against the control only. The exit code is 1 when any item was left out, so
the workflow step shows it.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys
import urllib.parse
import urllib.request

USER_AGENT = "vsift-maintenance-check"
API = "https://commons.wikimedia.org/w/api.php"
# The answer is the revision's text wrapped in JSON; the larger pin is 16,002 bytes.
MOST_BYTES = 1024 * 1024


class CaptionError(Exception):
    """A fetch or a pin did not hold."""


def fetch_revision(revid: int) -> dict:
    query = urllib.parse.urlencode({
        "action": "query",
        "format": "json",
        "formatversion": "2",
        "prop": "revisions",
        "revids": str(revid),
        "rvprop": "ids|sha1|size|content",
        "rvslots": "main",
    })
    request = urllib.request.Request(f"{API}?{query}", headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=60) as response:  # noqa: S310 - fixed HTTPS URL
        if not response.geturl().startswith("https://"):
            raise CaptionError("a redirect left HTTPS")
        body = response.read(MOST_BYTES + 1)
    if len(body) > MOST_BYTES:
        raise CaptionError(f"the answer for revision {revid} is larger than {MOST_BYTES} bytes")
    answer = json.loads(body.decode("utf-8"))
    pages = answer.get("query", {}).get("pages", [])
    revisions = [revision for page in pages for revision in page.get("revisions", [])]
    if len(revisions) != 1:
        raise CaptionError(f"revision {revid}: expected one revision, got {len(revisions)}")
    return revisions[0]


def verified_text(revision: dict, pin: dict) -> bytes:
    if revision.get("revid") != pin["revid"]:
        raise CaptionError(f"asked for revision {pin['revid']}, got {revision.get('revid')}")
    content = revision.get("slots", {}).get("main", {}).get("content")
    if not isinstance(content, str):
        raise CaptionError(f"revision {pin['revid']} has no text")
    data = content.encode("utf-8")
    if len(data) != pin["bytes"]:
        raise CaptionError(f"revision {pin['revid']} has {len(data)} bytes, not its pinned {pin['bytes']}")
    digest = hashlib.sha1(data).hexdigest()  # noqa: S324 - the digest Commons records
    if digest != pin["sha1"]:
        raise CaptionError(f"revision {pin['revid']} has SHA-1 {digest}, not its pinned {pin['sha1']}")
    return data


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--items", required=True, type=Path, help="tools/q20-experiment/items.json")
    parser.add_argument("--dest", required=True, type=Path, help="a folder that does not exist yet")
    args = parser.parse_args(argv)
    manifest = json.loads(args.items.read_text(encoding="utf-8"))
    args.dest.mkdir(parents=True, exist_ok=False)
    missing = 0
    for entry in manifest["sets"]["S4"]["items"]:
        stretch = entry.get("stretch")
        if not stretch:
            continue
        item = entry["item"]
        if not (len(item) == 4 and item.startswith("RM") and item[2:].isdigit()):
            raise SystemExit(f"unexpected item id {item!r}")
        pin = stretch["captions"]
        try:
            data = verified_text(fetch_revision(pin["revid"]), pin)
        except (CaptionError, OSError, ValueError) as error:
            missing += 1
            print(f"Q20 CAPTIONS {item}: unavailable ({error}); its stretch is not scored", flush=True)
            continue
        (args.dest / f"{item}.srt").write_bytes(data)
        print(f"Q20 CAPTIONS {item}: revision {pin['revid']}, {len(data)} bytes, size and SHA-1 pin held",
              flush=True)
    if missing:
        sys.exit(1)


if __name__ == "__main__":
    main()

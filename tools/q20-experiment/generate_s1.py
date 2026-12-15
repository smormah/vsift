"""THROWAWAY BRANCH ONLY (Q20, never merged): generate set S1 of the domain-terms experiment.

S1 is spoken from its committed script, `tools/q20-experiment/s1-manifest.json`, with the
reviewed recipe of the noisy-speech set (`tools/generate_p07_noisy_speech.py`), unchanged:
the pinned Kokoro revision and voice, the sentence-by-sentence synthesis, the 2 s lead-in,
`office-v1` noise at the manifest's levels and a noise-only clip per noisy level. Only the
set's identity, its record's name and the clips' encoding (16-bit PCM in Matroska, not AAC
in .m4a; see below) differ, so S1 never mixes with the committed
noisy-speech set. Kokoro and PyTorch run only on the disposable runner of
`.github/workflows/p07-speech-fixtures.yml` (`fixture_set: q20-s1`); nothing generated here
is committed.

``check``       Read the script with the recipe's own rules (no model): every passage fits
                the set's shape.
``synthesize``  Speak every passage once and write the utterances and the record.
``assemble``    Place, mix and encode every clip of every level.
``review``      Print durations, clipping and the phonemes Kokoro used: a reviewer reads
                how each made-up name was pronounced before the clips are measured.
"""

from __future__ import annotations

import argparse
from pathlib import Path
import sys
from typing import Sequence

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import generate_p07_noisy_speech as noisy  # noqa: E402 - the reviewed recipe, imported from tools/

S1_MANIFEST = Path(__file__).resolve().with_name("s1-manifest.json")

# The recipe reads these at call time; S1 gets its own identity and record name.
noisy.SET_ID = "vsift-q20-s1-terms"
noisy.GENERATOR_ID = "tools/q20-experiment/generate_s1.py (throwaway, Q20)"
noisy.PROVENANCE_NAME = "q20-s1-provenance.json"


# S1 is written as 16-bit PCM in Matroska, not as the recipe's AAC in an .m4a file. On
# 15 Dec 2026 (P07 run 49637908137) the recipe's first .m4a encode did not finish within
# its 120 s with the FFmpeg 9.1 pin, while the corpus recipe's AAC-in-MP4 encodes in the
# same job took seconds; S1 does not need a lossy track, so it avoids that encode.
def s1_clip_name(subject: str, level_id: str) -> str:
    return f"{subject}-{level_id}.mkv"


def s1_encode_argv(ffmpeg: str, track: str, output: str) -> list[str]:
    return [ffmpeg, "-hide_banner", "-loglevel", "error", "-nostdin", "-n", "-i", track,
            "-map", "0:a:0", "-c:a", "pcm_s16le", "-ar", str(noisy.recipe.OUTPUT_AUDIO_RATE), "-ac", "1",
            "-fflags", "+bitexact", "-f", "matroska", output]


noisy.clip_name = s1_clip_name
noisy.encode_argv = s1_encode_argv


def main(argv: Sequence[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check", help="read the script with the recipe's rules")
    synthesize_command = commands.add_parser("synthesize", help="speak the S1 passages with Kokoro")
    synthesize_command.add_argument("--assets", required=True, type=Path)
    synthesize_command.add_argument("--output-dir", required=True, type=Path)
    synthesize_command.add_argument("--pip-report", action="append", default=[], type=Path)
    assemble_command = commands.add_parser("assemble", help="place, mix and encode every clip")
    assemble_command.add_argument("--output-dir", required=True, type=Path)
    assemble_command.add_argument("--ffmpeg", required=True, help="explicit trusted FFmpeg executable path")
    review_command = commands.add_parser("review", help="print the reviewer's summary")
    review_command.add_argument("--output-dir", required=True, type=Path)
    args = parser.parse_args(argv)
    if args.command == "check":
        plan = noisy.set_plan(noisy.load_manifest(S1_MANIFEST))
        print(f"S1: {len(plan.passages)} passages at {len(plan.levels)} levels, "
              f"{len(plan.noisy_levels)} noise-only clips")
    elif args.command == "synthesize":
        assets = args.assets.resolve(strict=True)
        facts = noisy.synthesis_facts(assets, args.pip_report)  # Checks the pinned environment first.
        record = noisy.synthesize(args.output_dir.resolve(), noisy.recipe.KokoroSynthesizer(assets), facts,
                                  manifest_path=S1_MANIFEST)
        print(f"Synthesized {len(record['synthesis']['utterances'])} passages")
    elif args.command == "assemble":
        ffmpeg = str(Path(args.ffmpeg).resolve(strict=True))
        record = noisy.assemble(args.output_dir.resolve(strict=True), ffmpeg, manifest_path=S1_MANIFEST)
        print(f"Assembled {len(record['assembly']['clips'])} clips")
    else:
        sys.stdout.write(noisy.review(args.output_dir.resolve(strict=True)).replace(
            "# Noisy-speech set review", "# Q20 S1 review (throwaway)", 1))


if __name__ == "__main__":
    main()

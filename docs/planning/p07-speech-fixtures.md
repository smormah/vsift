# P07 speech test fixtures

Status: tooling ready; the speech fixtures themselves are committed only after the
maintainer runs the generation workflow and reviews its artifact. Date: 2026-09-24.
Packet: P07 (local ASR needs real speech; the P04 corpus has tone sentinels only).

The maintainer approved generating P07 speech fixtures with the Kokoro text-to-speech
model **for testing only**. Kokoro, PyTorch and their Python dependencies are never a
VSift runtime dependency. They are never shipped or vendored, never named in a Cargo
manifest, and never installed on a maintainer or user machine. They run only on a
disposable GitHub Actions runner that has read-only repository access.

## Licence review

### Conclusion

The generated speech audio (utterance WAVs and the `*-speech` video variants) may be
committed under the repository's `MIT OR Apache-2.0` licence, like the rest of the
corpus. Nothing reviewed restricts the output, and every copyleft component is used only
as a generation tool on the runner. None is distributed.

1. **Model and voices: Apache-2.0.** The `hexgrad/Kokoro-82M` repository declares
   `license: apache-2.0` in its model card metadata. The card says "With Apache-licensed
   weights, Kokoro can be deployed anywhere from production environments to personal
   projects." The voice files are part of that same repository, and the card gives them
   no separate licence. Apache-2.0 places no condition on what the software produces.
   Its notice and attribution conditions apply only when the Work or a Derivative Work
   is redistributed. We distribute neither the weights nor the voice files. A synthetic
   reading of our own sentence does not reproduce the model's expression.
2. **Input text is project-owned.** Each script is the frozen `audio.script` in
   `fixtures/corpus/manifest.json`, which is already licensed `MIT OR Apache-2.0`.
3. **GPL tools create no obligation on the output.** Kokoro's grapheme-to-phoneme
   library, `misaki`, uses eSpeak NG (GPL-3.0-or-later) through `phonemizer-fork`
   (GPL-3.0-or-later). The eSpeak NG library comes bundled in the `espeakng-loader` wheel
   (the loader itself is MIT). Spanish uses eSpeak NG for all phonemization; English
   uses it only for words outside misaki's lexicon. Numbers are expanded by `num2words`
   (LGPL). The GNU GPL FAQ says a program's output is covered by the GPL only when the
   program copies part of itself into that output. Here the output is an IPA
   transcription of our own text, which Kokoro then turns into audio. No part of eSpeak
   NG's code or data is copied into the audio. These tools run on the disposable
   runner and are not redistributed, so their licences create no obligation for
   the repository. The provenance file records the IPA strings for our own sentences
   so they can be reviewed. That record is a mechanical transcription, not eSpeak NG
   material.
4. **Training data (residual, low).** The model card says Kokoro was trained on
   "permissive/non-copyrighted audio data". That includes public-domain audio,
   Apache/MIT-licensed audio, and synthetic audio from closed TTS providers. The card
   also says no synthetic audio came from open TTS models or "custom voice clones". It
   says a small amount of CC BY data was used: under 1 hour of Koniwa (Japanese) and
   under 11 hours of SIWIS (French). These claims come from the model's author and
   cannot be checked independently. Any claim about the training data would concern the
   weights, not a ten-second synthetic reading of our own text. The two voices used
   here are not the Japanese or French voices. Mitigation: the fixtures are test data
   only. They are regenerable, replaceable, and never part of a VSift release artifact.
5. **Likeness.** `af_heart` and `ef_dora` are synthetic voice embeddings. They are not
   presented as, and not claimed to imitate, any real person.

No component was unclear or restrictive enough to stop the work. Attribution is not
required. We still name Kokoro and the voices in `fixtures/corpus/README.md` and in the
provenance, because that is good practice.

### Components

| Component | Pinned version | Licence | Role | Distributed by VSift |
| --- | --- | --- | --- | --- |
| Kokoro-82M weights `kokoro-v1_0.pth` | HF revision `f3ff3571791e39611d31c381e3a41a3af07b4987`; 327,212,226 B; SHA-256 `496dba11…ad1e4` | Apache-2.0 | TTS model | No |
| Kokoro-82M `config.json` | same revision; 2,351 B; git blob SHA-1 `14a726ed…5b16a` | Apache-2.0 | Model configuration | No |
| Voice `af_heart` (American English, female, grade A) | same revision; 523,425 B; SHA-256 `0ab5709b…cb4ff` | Apache-2.0 | English voice | No |
| Voice `ef_dora` (Spanish, female) | same revision; 523,420 B; SHA-256 `d9d69b0f…35530` | Apache-2.0 | Spanish voice (F08 second sentence) | No |
| `kokoro` | 0.9.4 | Apache-2.0 | Inference pipeline | No |
| `misaki[en]` | 0.9.4 | Apache-2.0 | Grapheme-to-phoneme | No |
| `phonemizer-fork` | 3.3.2 | GPL-3.0-or-later | eSpeak NG binding | No |
| `espeakng-loader` (bundles eSpeak NG) | 0.2.4 | MIT loader; eSpeak NG GPL-3.0-or-later | Phonemizer backend | No |
| `num2words` | 0.5.14 | LGPL | Number expansion | No |
| `spacy` / `en_core_web_sm` | 3.8.7 / 3.8.0 | MIT / MIT | English tokenization | No |
| `torch` (CPU wheel) | 2.14.0+cpu | BSD-3-Clause | Tensor runtime | No |
| `transformers` / `huggingface-hub` / `tokenizers` | 5.25.0 / 2.4.0 / 0.23.3 (the committed clips: 5.17.0 / 1.33.0 / 0.23.2) | Apache-2.0 | Model classes / hub client / tokenizer | No |
| `kernels`, `tomlkit`, `httpx2`, `httpcore2`, `truststore` (transitive since 2026-12-22) | resolved by pip, not pinned | Apache-2.0; MIT; BSD-3-Clause; BSD-3-Clause; MIT | Required by `transformers` 5.25.0 (`kernels`, which needs `tomlkit`) and `huggingface-hub` 2.x (its HTTP client) | No |
| `numpy` | 2.2.6 | BSD-3-Clause | Arrays | No |
| FFmpeg (the Ubuntu LGPL build pinned for P06; `n9.1-7-gb19b76de55` on 2026-12-22, `n9.1-70-g8012bd6348` since 2027-01-01) | archive SHA-256 pinned in `tools/p06_ubuntu_candidate_smoke.py` | LGPL-2.1-or-later | Mux and AAC/PCM encode | No |
| FFmpeg `n9.0.1-11-ge47273f4d9` (LGPL; the build that made the committed clips) | archive SHA-256 pinned in `tools/generate_p07_noisy_speech.py` | LGPL-2.1-or-later | AAC encode of the noisy-speech set only (2026-12-22 note on #727) | No |
| Generated utterances and speech variants | recorded in `speech-provenance.json` | MIT OR Apache-2.0 | Test fixtures | In the repository |

The full set of resolved distributions, including transitive dependencies, is
recorded in `speech-provenance.json` (`synthesis.resolved_distributions`). Each entry
comes from `pip install --report` and carries its download URL and SHA-256. That file
describes the committed clips, so it keeps the versions that made them.

### Sources (read 2026-09-24)

- Kokoro model card and metadata at the pinned revision:
  <https://huggingface.co/hexgrad/Kokoro-82M/blob/f3ff3571791e39611d31c381e3a41a3af07b4987/README.md>
- Voice list with digests: <https://huggingface.co/hexgrad/Kokoro-82M/blob/f3ff3571791e39611d31c381e3a41a3af07b4987/VOICES.md>
- File sizes and LFS digests: <https://huggingface.co/api/models/hexgrad/Kokoro-82M/tree/f3ff3571791e39611d31c381e3a41a3af07b4987>
  and `/voices` under the same path
- `kokoro` package: <https://pypi.org/project/kokoro/0.9.4/>; source: <https://github.com/hexgrad/kokoro>
- `misaki` package: <https://pypi.org/project/misaki/0.9.4/>; source: <https://github.com/hexgrad/misaki>
- `phonemizer-fork`: <https://pypi.org/project/phonemizer-fork/3.3.2/>
- `espeakng-loader`: <https://github.com/thewh1teagle/espeakng-loader>
- eSpeak NG licence: <https://github.com/espeak-ng/espeak-ng> (README "License" section and `COPYING`)
- GNU GPL FAQ, output of GPL programs: <https://www.gnu.org/licenses/gpl-faq.html#WhatCaseIsOutputGPL>
- `num2words`: <https://pypi.org/project/num2words/0.5.14/>
- spaCy and `en_core_web_sm`: <https://pypi.org/project/spacy/3.8.7/>,
  <https://github.com/explosion/spacy-models/releases/tag/en_core_web_sm-3.8.0>
- `transformers`: <https://pypi.org/project/transformers/5.25.0/>; `huggingface-hub`:
  <https://pypi.org/project/huggingface-hub/2.4.0/>; `tokenizers`:
  <https://pypi.org/project/tokenizers/0.23.3/> (all three read 2026-12-22); `numpy`: <https://pypi.org/project/numpy/2.2.6/>
- New transitive packages (licences read 2026-12-22): <https://pypi.org/project/kernels/>,
  <https://pypi.org/project/tomlkit/>, <https://pypi.org/project/httpx2/>,
  <https://pypi.org/project/httpcore2/>, <https://pypi.org/project/truststore/>
- Apache License 2.0: <https://www.apache.org/licenses/LICENSE-2.0>

## Recipe

`tools/generate_p07_speech.py` has three stages. Only `synthesize` needs PyTorch.

1. **`fetch`** (standard library only) downloads the pinned model, config and voice
   files and the spaCy English pipeline wheel. It uses HTTPS only and refuses
   credential-bearing or non-HTTPS redirects. Each download is bounded to its reviewed
   size. Model and voice files are checked by the published SHA-256; `config.json` is
   checked by its published git blob SHA-1. GitHub publishes no digest for the spaCy
   wheel, so that wheel is pinned by URL and exact size, and the stage records the
   SHA-256 it observed.
2. **`synthesize`** first refuses to run unless every pinned distribution is installed
   at its exact version. It then loads the model and voices from local files only (the
   workflow sets `HF_HUB_OFFLINE=1`). Each speech-bearing fixture's frozen script is
   spoken with speed 1.0, one CPU thread, deterministic algorithms, and
   `torch.manual_seed(731)` reset before every segment. The model runs in `eval()`
   mode, so dropout is off. Each fixture gets one clean utterance,
   `speech/<id>-utterance.wav` (mono, 16-bit, 24 kHz, Kokoro's native rate). Samples
   are quantized as `round(x * 32767)` and any clipping is counted. The stage records
   the phonemes and Kokoro's word timings. If an utterance would not fit its window, it
   fails before writing anything.
3. **`assemble`** (standard library plus an explicit FFmpeg) re-reads the committed
   utterances and places each one on its fixture's stream-local audio timeline. It adds
   noise where the mode requires it. It then muxes a new `<id>-speech` variant: the P04
   video stream is copied packet for packet, and the placed track is encoded exactly as
   P04 did its tone (MP4: AAC 64 kbit/s; F09 Matroska: PCM s16le), mono at 16 kHz.
   FFmpeg runs with explicit arguments, `-n` (never overwrite) and `+bitexact`. Each P04
   source is checked against `generated/provenance.json` before it is read and is never
   written.

### What is spoken, and where

| Manifest audio mode | Fixtures | Speech variant |
| --- | --- | --- |
| `clean-synthetic` | F01-F07, F12 | Utterance over digital silence |
| `noisy-synthetic` | F08 | Utterance over deterministic office noise |
| `offset-synthetic` | F09 | Utterance on the 750 ms delayed audio stream of the Matroska VFR clip |
| `none` | F10, F11 | None (no audio by truth) |

The generator maps modes exhaustively, so a new mode fails generation until it is
reviewed. Scripts are split into sentences only at whitespace after `.`, `!` or `?`,
which keeps decimals such as `2.5` and `125.00` intact. The split must be lossless.
Sentences are spoken in American English (`af_heart`). The one exception is a
reviewed per-sentence language list: F08 is `en-US` then `es` (`ef_dora`). The
generator checks that list against the manifest's sentence count. Language segments
are joined by a fixed 400 ms pause.

Placement:

- **With a manifest speech event** (F08-E01 1.0-17.0 s; F09-E02 4.0-6.0 s): the
  utterance starts exactly at the event start and must end inside the event.
- **Without one** (the clean fixtures): the utterance starts at a fixed 500 ms lead-in
  and must end at least 250 ms before the clip ends. This is a generation policy, not
  truth. Where speech falls relative to the visual events of clean fixtures is not
  asserted anywhere.
- **Offsets:** F09's audio stream begins at `offset_us` (750 ms) after the container
  origin, as in P04. The utterance therefore starts 3.25 s into the stream and 4.0 s
  on the normalized timeline. The 2 s container origin is taken from the reviewed
  P04 command record, and the verifier checks it against the P04 file.
- All placement times must fall exactly on the 24 kHz sample grid.

### Noise recipe `office-v1` (F08)

Pink noise is Paul Kellet's economy filter applied to uniform white noise. Sparse
keyboard-like clicks are added: 10 ms bursts decaying by 0.99 per sample, spaced
150-600 ms apart. Everything comes from `random.Random(408).random()`, a sequence Python
guarantees to be stable across versions. The noise covers the whole audio track. It is
scaled so that the RMS of the clean utterance over the RMS of the noise equals a power
ratio of 10 (10 dB SNR). If the mix would exceed full scale, a single gain is applied.
Only `+`, `*`, `/` and `sqrt` are used. These are correctly rounded IEEE operations, so
the placed track is bit-identical on every platform. A unit test pins a golden digest
of the noise.

## Determinism

- The fetch, assembly and verification stages are deterministic for a given FFmpeg
  build. The placed track's SHA-256 is recorded, and a second assembly produced
  identical bytes in the local test suite.
- Kokoro's decoder draws random noise and phase at inference. The recipe fixes the
  seed, the thread count and deterministic algorithms. The workflow synthesizes a
  second time on the same runner and requires byte-identical output. Bit-identical
  output across different CPUs or PyTorch builds is **not** guaranteed: runs 36049056343
  and 36051020432 on two hosted runners gave equal lengths but samples differing by a
  mean of 5-9 of 32,767 levels. The provenance records the runner's `cpu`. The committed
  bytes and their recorded digests are authoritative. The verifier checks committed
  files against the record; it never compares them with a fresh regeneration.

## Keeping truth independent

- `manifest.json` stays the only truth source. The generator reads scripts, modes,
  offsets and speech windows from it and never writes to it.
- `speech_start_us` and `speech_end_us` are exact by construction: they are the
  samples where the generator placed the utterance. They are never measured from the
  output.
- `tts_word_timings` come from Kokoro's own duration predictor (12.5 ms steps; English
  segments only, because Kokoro reports no timings for eSpeak-phonemized Spanish). They
  are generation facts, labelled as engine-reported, not independent truth. ASR tests
  must allow tolerance around them. No expected timestamp is ever produced by running
  an ASR on the output.
- `tools/verify_p07_speech.py` shares no code with the generator. It derives the
  speech-bearing fixtures, offsets and speech windows from the manifest itself. It
  checks every hash, byte count and WAV header. It checks that the spoken segment text
  joins back into the frozen script, that each variant has exactly one video and one
  audio stream, and that the video packets hash identically to the P04 source. It also
  checks the codec, rate, channel count, container origin, audio offset and duration.
  Finally it decodes the audio. In clean tracks, every speech-active 20 ms window must
  lie inside the recorded span (with 100 ms tolerance for AAC framing), and that span
  must lie inside the manifest window. In F08, noise must cover the track, and the
  speech span must stand at least 4 dB above the noise-only region.

## Regenerating

1. Dispatch **P07 speech fixtures** (`.github/workflows/p07-speech-fixtures.yml`) on
   `main`. It runs the model-free tests. It downloads the P06-pinned FFmpeg and reruns
   the tests with FFmpeg against it. It fetches and pins the model, installs the pinned
   environment (PyTorch from the CPU index), then synthesizes, assembles and verifies.
   It uploads two artifacts: `p07-speech-fixtures` and `p07-speech-environment` (pip
   reports, `pip freeze`, fetch record). As a last step it regenerates and requires
   identical bytes. The log also compares each new utterance's SHA-256, the CPU and the
   resolved distributions with the committed record (`compare`); a difference is
   reported, not a failure.
2. Use the artifact only if the whole job is green, including the repeatability step.
3. Copy the contents of `p07-speech-fixtures` into `fixtures/corpus/generated/`:
   `speech/*.wav`, `*-speech.mp4`, `F09-speech.mkv`, `speech-provenance.json` and
   `speech-verification.json`.
4. Review before committing:
   - listen to each clip;
   - read the `phonemes` in `speech-provenance.json` for identifiers such as
     `AB-731`, `E-409`, `p95`, `10:32` and `SAFE-12`;
   - confirm `clipped_samples` is zero or explained.

   A mispronunciation is fixed by a reviewed recipe change, never by editing the
   manifest.
5. Locally, run `python tools/verify_p07_speech.py --ffmpeg <ffmpeg> --ffprobe <ffprobe>`.
   This needs no PyTorch. It rewrites `speech-verification.json` with this machine's
   independent result.
6. Commit the files with the workflow run URL in the pull request. After review, pin
   the spaCy wheel's SHA-256 recorded under `synthesis.environment.spacy_model_wheel`
   in `SPACY_MODEL_WHEEL`, so later runs check a digest rather than a size.

If an utterance does not fit its window, generation stops. F09's is the tightest: 2 s
for "Marker beta is visible now." Changing the speed or placement for one fixture is a
reviewed recipe change recorded here.

## Known limits

- Direct dependencies are pinned by exact version. The transitive set is resolved by
  pip and recorded with digests; it is not installed from a hash-locked file.
- The spaCy wheel is pinned by size until its first recorded digest is reviewed and
  pinned (step 6 above).
- Clean fixtures' speech is not aligned with their visual events. Cross-modal timing
  truth for those fixtures does not exist in the manifest and is not implied.
- The Spanish segment has no word timings.

## 2026-09-24 note: patched transformers

GitHub dependency review flagged `transformers` 4.51.3 (high-severity code-execution and
path-traversal advisories, plus ReDoS). All are fixed only from 5.10.0, so the generator now
pins `transformers` 5.17.0 with `huggingface-hub` 1.33.0 and `tokenizers` 0.23.2 (required by
transformers 5.x). Kokoro 0.9.4 declares `transformers` without a version bound; its
compatibility with 5.x, and with `torch` 2.14.0 (moved from 2.7.1 for the same reason:
memory-corruption and resource-release advisories fixed by 2.13.0), is proven only by the first
workflow run, which must pass the
repeatability step before any clip is committed.

## 2026-12-22 note: transformers 5.25.0

GitHub raised GHSA-p9cj-vqc4-6qf6 (high) against `transformers` below 5.25.0:
`transformers serve` can be made to load any model. Nothing here is exposed to it. The
package is only in the generation environment, on a disposable runner with read-only
access; no step runs `transformers serve`, the model files are pinned, and synthesis runs
offline. The generator moves to the fixed version anyway:

- **`transformers` 5.17.0 to 5.25.0**, the first fixed version.
- **`huggingface-hub` 1.33.0 to 2.4.0**, the oldest version that `transformers` 5.25.0
  accepts.
- **`tokenizers` 0.23.2 to 0.23.3.** 0.23.2 requires `huggingface-hub` below 2.0, so it
  cannot be installed with the two above; 0.23.3 allows 2.x and is in the range that
  `transformers` accepts.

`transformers` now requires `kernels` (Apache-2.0), which requires `tomlkit` (MIT).
`huggingface-hub` 2.x replaces `httpx` with `httpx2` and `httpcore2` (both BSD-3-Clause),
which require `truststore` (MIT). All are permissive, test tooling only, and never
distributed by VSift.

**The committed clips and their provenance do not change.** They record the versions that
made them.

**Why the pins could drift apart, and what stops it.** The versions are written in the
requirements file and in `PINNED_DISTRIBUTIONS`, and the test that compares them ran only
in the manual workflow, so a pull request that changed one of them was green. The
workflow now also runs both recipe test files, without the model, on every pull request
that changes the recipe, its pins or the corpus.

**The `corpus` run below skipped the FFmpeg-backed noisy-speech tests, because of #727**
(the next note). This change's first `corpus` run
(https://github.com/smormah/vsift/actions/runs/51024544717) had stopped on them before
anything was installed. The skip is gone since the change of the next note.

**Hosted runs.** Three workflows install this environment. Two passed with the new
versions, below; P16 speakers eval, the third, installs the same requirements file and has
not been run on them.

- **P07 speech fixtures, `corpus`**
  (https://github.com/smormah/vsift/actions/runs/51028733150): **0 of the 10 utterances
  differ from the committed set**, by SHA-256. The committed set was made on an AMD EPYC
  9V45 and this run was on an AMD EPYC 9V74. The second generation in the same run was
  byte-identical to the first, utterances and speech variants. The comparison with the
  committed set covers the utterances, not the encoded variants. **Neither 0 of 10 nor 10 of
  10 is a verdict on the recipe:** a later `corpus` run the same day
  (https://github.com/smormah/vsift/actions/runs/51053647608) had 10 of 10 differ, on an
  Intel Xeon 6973P-C, and its second generation matched its first too. The likely reason is
  the processor, since identical output across different CPUs is not guaranteed (above);
  that was not tested separately.
- **P16 speakers end to end** (https://github.com/smormah/vsift/actions/runs/51024544740):
  the environment installs there too, and its voices serve that test. The five
  conversations it made all have other digests than those of a run ten days earlier on the
  old pins (https://github.com/smormah/vsift/actions/runs/48994476184). The cause is
  unknown: neither log names the CPU, and a few unpinned packages had moved as well.
  Against that earlier run, the only new packages are the five named above.

## 2026-12-22 note: the FFmpeg build that encodes the noisy-speech set (#727)

**What was wrong.** Under the FFmpeg 9.1 pin, encoding the tests' stand-in for speech to AAC
can get stuck: short pure tones after 2 s of digital silence. Every run that started the
noisy-speech tests under 9.1 stopped there. The timing run
https://github.com/smormah/vsift/actions/runs/51038433893 measured it on one runner:

| Input | 9.0.1 | 9.0.2 | 9.1 |
| --- | --- | --- | --- |
| The tests' tones for EN01 (11.7 s) | 0.06 s | 0.06 s | not finished after 900 s |
| 4 corpus utterances | finish | finish | finish, 0.06 s at most |
| 48 of the 51 committed noisy-speech clips | finish | finish | finish, 0.1 s at most |
| Of those 48, identical to the committed bytes | 48 | 0 | 0 |

The three noise-only clips were not in that run. VSift itself never encodes AAC, so nothing
a user runs is affected.

**The encoder's method is not the cause.** 9.1 has a new default method, `nmr`. Naming the
earlier one, `-aac_coder twoloop`, let EN01's tones finish, but EN03's tones then got stuck
in all three runs that tried it (the first is
https://github.com/smormah/vsift/actions/runs/51047847340). No option is known to be safe
for every input under 9.1, so the recipes name none.

**The likely cause, read in FFmpeg's source and not traced in a stuck process.** The encoder
encodes a frame again, more coarsely, until it fits the decoder's buffer, and in 9.1 that
retry has no limit. FFmpeg commit `72844226eb8c7fc76bc71ce81f8343d09332f1a1` (2026-11-10)
adds one, on the main branch only: the 9.1 branch did not have it on 2026-12-17. 9.0.1 has
the same unlimited retry and finishes on this set; why the two differ is not known.

**What changed.** FFmpeg 9.0.1, which made the committed clips, now encodes the whole
noisy-speech set: its tests, `assemble` and `rebuild`. Everything that decodes or verifies
the clips uses the shared 9.1 pin. This also mends a second fault that the first one hid:
`noisy-speech-check` requires the committed bytes, and since the shared pin left 9.0.1
(2026-11-04) no pinned build gave them. On 2026-10-20, with this 9.0.1 archive as the only
FFmpeg, run https://github.com/smormah/vsift/actions/runs/39464704551 passed the same tests,
with all 12 passages' tones at every level, and rebuilt 51 of 51 clips with the committed
bytes.

**The limits of using an old build.** 9.0.1 has known vulnerabilities, so nothing else may
use it. Its pin is in `tools/generate_p07_noisy_speech.py`, apart from the shared pins, and
it reads only the WAV files the recipe writes. The rebuild says whether its FFmpeg is the
committed one. If that release disappears, the fallback is written beside the pin: compare
the uncompressed tracks with their recorded `track_sha256`. Once the shared pin is an FFmpeg
with the commit above, the tests and any new clips can use it; the committed bytes will
still need 9.0.1.

**The corpus recipe still encodes with 9.1.** Its tests and its set passed with it on
2026-12-22 (https://github.com/smormah/vsift/actions/runs/51028733150). If one of its
encodes ever got stuck, the recipe's 120-second limit would stop it with an error.

## 2026-09-24 note: F09 speaking rate

The first workflow run (https://github.com/smormah/vsift/actions/runs/36047602726) proved
Kokoro works with the patched `transformers`/`torch` pins, then stopped as designed: F09's
"Marker beta is visible now." measured 2.425 s at speed 1.0 against the 2.0 s manifest event
window F09-E02 (4.0-6.0 s). Truth is not moved to fit the voice; instead the recipe gains a
reviewed per-fixture speaking rate, `FIXTURE_SPEED = {"F09": 1.3}` (about 1.87 s), recorded per
utterance and as `speed_overrides` in the provenance. The generator now also reports every
fixture that does not fit in one error, before writing anything.

## 2026-09-24 note: F08 pronunciation hint

Run https://github.com/smormah/vsift/actions/runs/36049056343 succeeded, including the
repeatability check. A listening and whisper.cpp v1.9.2 review of every clip found one defect:
F08's English sentence spoke the "AB" of "AB-731" as the word "ob" (recorded phonemes `ˈɑb`)
instead of the letters A B; the Spanish sentence already spelt it (`ˌaβˈe`). The recipe gains
reviewed pronunciation hints, `SPOKEN_FORMS`, applied only to the text handed to Kokoro in
misaki's explicit-pronunciation syntax `[word](/phonemes/)`. The frozen script is unchanged:
it is still recorded as each segment's `text` and still what the verifier joins back to the
manifest. The engine text is recorded as `engine_text`, and the hints as
`pronunciation_hints` in the provenance.

The first hint, `[AB](/ˌAbˈi/)-731`, spelt the letters but run
https://github.com/smormah/vsift/actions/runs/36051020432 dropped "731" (phonemes
`ˌAbˈi fˈAlz`): misaki applies an explicit pronunciation to the whole space-delimited word.
A hint therefore names exactly one whole word of its script and gives phonemes for all of
it; F08 en-US sends `[AB-731](/ˌAbˈi sˈɛvən θˈɜɹTi wˈʌn/)`, the number's phonemes being
misaki's own from the first run. A hint that is not exactly one word of its script stops
generation. Listening or ASR review of every clip, not the verifier, catches this kind of
defect, so it is repeated after every recipe change.

## 2026-09-24 note: committed clips

The committed speech clips, `speech-provenance.json` and `speech-verification.json` come
from https://github.com/smormah/vsift/actions/runs/36052657304 (green, repeatability
included; `cpu` AMD EPYC 9V45). Review before committing:

- `clipped_samples` is zero for every utterance.
- The recorded phonemes spell every identifier: F08 `ˌAbˈi sˈɛvən θˈɜɹTi wˈʌn` in English
  and `ˌaβˈe` in Spanish, `E-409` as "E four oh nine", `p95` as "P ninety-five", `10:32`
  as "ten thirty-two", `4407` as "forty-four oh seven".
- whisper.cpp v1.9.2 (official build, `ggml-base.bin`, language auto-detected) on 16 kHz
  mono extracts of each variant reproduces every script. Its only differences are
  ones the local-ASR tests must tolerate from a base model: number formatting
  (`twelve` as "12", `125.00` as "125"), "queued" heard as "Q", `4407` as "407", and
  F08's `E-409` under office noise as "E4A9". F05 speaks the same phonemes without
  noise and is heard as "e409".
- `python tools/verify_p07_speech.py` on Windows 11 with FFmpeg 9.0 reproduced the
  workflow's `speech-verification.json` byte for byte.

The spaCy model wheel's SHA-256 (`1932429d…0fb85`), identical in all three runs, is now
pinned in `SPACY_MODEL_WHEEL`; later runs check the digest, not just the size.

## 2026-10-20 note: the noisy-speech set (#150)

Issue #150 asks for noisy speech with enough words for a word error rate per noise level
before any noise gate is set (F08 has 13 words, so one word moves its rate by 7.7
points). The set reuses this recipe's reviewed pieces unchanged: the pinned Kokoro
revision, the voices `af_heart` (English) and `ef_dora` (Spanish), the pinned
environment, the quantizer and the `office-v1` noise. Nothing new is fetched, and the
licence review above covers the output in the same way.

- **Truth of its own.** The scripts and expected terms are frozen in
  `fixtures/corpus/noisy-speech/manifest.json`, under the corpus's "truth never moves"
  rule: twelve passages written for the set (six English, six Spanish; neutral support
  narration with identifiers and numbers, no real people, companies or personal data),
  469 words per level (231 English, 238 Spanish), so one word moves a level's pooled
  rate by about 0.2 points and a language's by about 0.4. The levels are `clean`,
  `snr20`, `snr10` and `snr05`, and one 28 s noise-only clip per noisy level. The corpus
  `manifest.json` and `generated/speech-provenance.json`, which the agent trials freeze
  as `truth`, do not change; a test checks that neither names the set.
- **Generator** `tools/generate_p07_noisy_speech.py`: each passage is spoken once,
  sentence by sentence with the seed reset before each (so no request reaches Kokoro's
  510-phoneme limit, past which its non-English pipeline truncates; a longer phoneme
  string stops generation), sentences joined by 300 ms. The utterance is placed after a
  2 s noise-only lead-in with a 1 s tail, and every clip must be shorter than 29 s, so it
  is one 30 s R0 recognition window and no chunk seam enters the rate. Each passage keeps
  one noise sequence (seed 150,000 plus its position) at every level, so only the gain
  changes from level to level. SNR is defined as for F08 (RMS of the whole utterance over
  RMS of the noise, which covers the clip); the power ratios are 100, 10 and `sqrt(10)`,
  so only correctly rounded operations are used and a mix is bit-identical everywhere.
  A noise-only clip carries the noise at the level it has under speech of the set's
  pooled RMS (seed 150,999). Each track is encoded as audio-only AAC (64 kbit/s, mono,
  16 kHz, `+bitexact`) in MP4, as the corpus's AAC tracks are.
- **Verifier** `tools/verify_p07_noisy_speech.py` shares no code with either generator. It
  checks every digest, size and WAV header, that each utterance's sentences join back
  into the frozen script, that each clip is one mono 16 kHz AAC stream shorter than one
  window, and, from the decoded audio: a clean clip is silent outside its speech span; a
  noisy clip has noise over its whole length and an SNR estimated from its lead-in and
  tail within 3 dB of its level, falling level by level for each passage; a noise-only
  clip's noise power is within 3 dB of what its level implies.
- **Workflow:** dispatch **P07 speech fixtures** with `fixture_set: noisy-speech`. It runs
  both recipes' model-free and FFmpeg-backed tests, synthesizes, assembles, verifies,
  prints the reviewer's summary (durations, clipping, phonemes, sizes) to the log and
  the job summary, uploads `p07-noisy-speech-fixtures`, then regenerates and requires
  identical bytes. The default `fixture_set: corpus` runs exactly the earlier steps.
- **Files:** `fixtures/corpus/noisy-speech/generated/` holds `<passage>-<level>.m4a`,
  `noise-only-<level>.m4a`, `noisy-speech-provenance.json` and
  `noisy-speech-verification.json`. The utterances, `speech/<passage>-utterance.wav`, are
  not committed (below; `.gitignore` keeps them out).

**Committed clips (2026-10-20).** The committed set comes from
https://github.com/smormah/vsift/actions/runs/39449813661 (green on its first dispatch,
repeatability included; `cpu` AMD EPYC 9V45; the pinned BtbN FFmpeg `n9.0.1-11-ge47273f4d9`).
The artifact `p07-noisy-speech-fixtures` (14,407,823 bytes, SHA-256 `b184f5ca…16946`, as
GitHub records it) holds 12 utterances and 51 clips, 17,264,210 bytes in all: utterances
9,264,528 bytes (193.0 s of speech, 14.1 to 18.5 s each), clips 7,829,408 bytes (114 to
227 KB each). Review before committing:

- `clipped_samples` is zero for every utterance, and no mix needed peak limiting (every
  `mix_gain` is 1).
- The recorded phonemes say every identifier and number: `10:32` "ten thirty-two",
  `2.5` "two point five", `E-409` "E four oh nine" and "e cuatrocientos nueve", `1017`
  "ten seventeen", `p95` "P ninety-five", `K-204` "K two oh four" and "ka doscientos
  cuatro", `316` "three hundred sixteen" and "trescientos dieciséis", `731` "setecientos
  treinta y uno", `512` "quinientos doce", `2048` "twenty forty-eight". `127.50` is read
  "one hundred twenty-seven point five" (the trailing zero is not spoken; the scorer
  compares decimals by value), `megabytes` in Spanish as "megabites".
- The verifier's estimates from the decoded audio: 20.15 to 20.72 dB at `snr20`, 10.12 to
  10.74 at `snr10`, 5.09 to 5.82 at `snr05`; the noise-only clips 0.33 to 0.35 dB under
  their expected power.
- `python tools/verify_p07_noisy_speech.py` on Windows 11 with the gyan.dev FFmpeg 9.0
  build reproduced the workflow's `noisy-speech-verification.json` byte for byte.

No one has listened to the clips: the phonemes, the verifier and the recogniser's
transcripts in [`p07-asr-qualification.md`](p07-asr-qualification.md) (section of
2026-10-20) are the review.

**Where the utterances live (maintainer decision, 2026-10-20).** The clips (7.8 MB) are
committed; the twelve utterance WAVs (9,264,528 bytes) are not. They are assets of the
test-media release `test-media-2026-10-19`, named `noisy-speech-<passage>-utterance.wav`;
`noisy-speech-provenance.json` keeps each one's bytes and SHA-256
(`synthesis.utterances`) and its asset (`utterance_release`, written by the generator's
`release-assets` stage, which also copies the files under their asset names for a person to
upload; no tool uploads). The measurement reads only the clips. The rebuild and the
verifier's text and level checks need the utterances:

- `python tools/fetch_p07_noisy_utterances.py --dest <empty folder>` fetches them over
  HTTPS from this repository's release URL, only through GitHub's release-asset hosts,
  bounded to the recorded size, and keeps each one only if its SHA-256 matches;
- `python tools/verify_p07_noisy_speech.py ... --utterances-dir <that folder>` verifies the
  committed clips with them;
- `python tools/generate_p07_noisy_speech.py rebuild --utterances-dir <that folder>
  --output-dir <new folder> --ffmpeg <ffmpeg>` rebuilds every clip and requires the committed
  bytes, which only the FFmpeg build that made them gives (`fetch-ffmpeg --dest <new folder>`
  downloads it, for x64 Linux; 2026-12-22 note on #727);
- dispatch **P07 speech fixtures** with `fixture_set: noisy-speech-check` to do all three
  on a runner. It fetches no model.

A new generation of the set is committed the same way: run `release-assets` on its output,
have the new WAVs uploaded under new names, and commit only the clips and the two records.
The verifier rewrote `noisy-speech-verification.json` after `utterance_release` was added
(only `provenance_sha256` changed). The coordinator uploaded the twelve WAVs to the release
on 2026-10-20 after checking each SHA-256, and `noisy-speech-check` run
https://github.com/smormah/vsift/actions/runs/39464704551 fetched all twelve by digest,
verified the 51 committed clips with them (the verification file byte for byte) and rebuilt
all 51 clips identical to the committed ones.

# P07 local-ASR qualification record (T-04, decision D6)

Status: measured 2026-09-25 on one Windows machine (P07 increment 3c, branch
`p07/asr-setup-profiles`). **Decided (maintainer, 2026-09-25): `base` is the measured
default and passes the gates below.** Noisy speech is gated on critical terms only;
F08's word error rate is a reported known limitation. **The noisy-speech set of
[issue #150](https://github.com/smormah/vsift/issues/150) exists and is measured
(2026-10-20, [section below](#noisy-speech-set-measured-2026-10-20-150)), and **the
maintainer decided its noise gate on 2026-10-20: for `base`, at most 10% word error rate at
20 and 10 dB and 15% at 5 dB, enforced by the test.** The
`base_q5_1` pin at Hugging Face revision `5359861` was accepted the same day.

## What was measured, and how

The opt-in test `crates/vsift-infrastructure/tests/p07_asr_qualification.rs`
(`local_asr_accuracy_timing_and_memory`, release build) runs each reviewed model
profile through VSift's real chain: the session's staged copy, FFprobe, 30 s chunks
decoded by FFmpeg, whisper.cpp v1.9.2 with decoding profile `r0-v1`, output
validation and the seam merge, exactly as `transcript retranscribe` does. Every
measurement uses **4 recognizer threads** (the D6 measurement point; the command
itself uses the machine's parallelism, at most 8).

- **Accuracy:** each committed speech clip (`fixtures/corpus/generated/*-speech.*`,
  F01-F09 and F12) is transcribed whole and scored by the test-only
  `asr_scoring` module against its frozen script in `fixtures/corpus/manifest.json`.
  Reference and hypothesis are normalised alike: lowercase; punctuation removed; a
  thousands comma removed; a hyphen between letters or digits joins an identifier
  (`E-409` is `e409`); a colon between digits separates two spoken numbers (`10:32`
  is `10 32`); decimals compare by value (`125.00` is `125`); number words are their
  value (`twelve` is `12`). WER is word edits over reference words. **Critical
  terms** are the manifest's `expected_terms` that are actually spoken in the script
  (F03's on-screen `G18` is excluded); a term is found when its words, joined
  without spaces, equal consecutive hypothesis words joined without spaces (`safe 12`
  finds `SAFE-12`; `407` never finds `4407`). Nothing is derived from a recognizer
  run. The reviewed known base-model misses (F04 "queued", F05 "4407", F08 "E-409")
  are reported but do not fail the gate. Critical terms are gated in every clip,
  the noisy F08 included.
- **Clean pool:** every clip without added noise (the `clean-synthetic` clips and
  F09, whose only difference is its offset audio stream), pooled: 123 reference
  words. **F08** (office noise at 10 dB SNR, one English and one Spanish sentence,
  13 reference words) is reported alone; its word error rate is not gated.
- **Model load time:** whisper.cpp's own `load time` for the F01 utterance, run
  directly, median of three.
- **Real-time factor:** a 188.7 s clip concatenated at test time from the committed
  utterances (F01..F09, F12 cycled, 0.3 s gaps, over a black video; not committed),
  transcribed three times; the median elapsed time over the clip duration. It
  includes FFmpeg decoding of every chunk and the model identity check before and
  after the run.
- **Peak memory:** the largest `PeakWorkingSet64` of any `whisper-cli` process during
  those three runs, sampled every 100 ms by PowerShell `Get-Process` (on Linux the
  test reads `VmHWM` from `/proc/<pid>/status` instead).

Host: Windows 11 Pro 10.0.26200, Intel Xeon E5-2698 v4 @ 2.20 GHz (20 cores, 40
logical processors), 64 GiB RAM, NTFS; whisper.cpp v1.9.2 reviewed Windows build
(SHA-256 `95e3c0b0…2631d`); FFmpeg 9.0 (gyan.dev full build) on `PATH`.

## Gates (decided 2026-09-25)

| Gate for `base`, 4 threads | Enforced? |
| --- | --- |
| Pooled WER of clips without added noise <= 10% | Yes: the test fails |
| Every spoken critical term found in every clip, noisy included, except the reviewed known misses | Yes: the test fails |
| F08 (noisy) WER | No: reported as a known limitation, `"gated": false` with the reason in the report |
| Noisy-speech set (#150), pooled WER per level: 20 dB <= 10%, 10 dB <= 10%, 5 dB <= 15% | Yes since 2026-10-20 (maintainer decision): the test fails |
| Real-time factor <= 0.5 | No: reported, it measures the host |
| Peak `whisper-cli` memory <= 400 MiB | No: reported, it measures the host |

`base_q5_1` is measured and reported only.

## Results

Two full runs on the same host and day. Accuracy was identical in both. Run A had
the machine to itself. Run B is the run of record for the decided gates, and the
machine was busier during it, so its timings are slower.

| Measure | Gate (base) | `base`, run A | `base`, run B | `base_q5_1`, run A | `base_q5_1`, run B |
| --- | --- | ---: | ---: | ---: | ---: |
| Model file | | 147,951,465 B | | 59,707,625 B | |
| Model load time (median of 3) | reported | 316 ms | 413 ms | 177 ms | 184 ms |
| Real-time factor, 188.7 s clip (median of 3) | <= 0.5, reported | 0.388 (73.2, 73.4, 74.6 s) | 0.489 (92.4, 89.6, 97.1 s) | 0.409 | 0.432 (81.6, 71.9, 130.1 s) |
| Peak `whisper-cli` memory | <= 400 MiB, reported | 338 MiB | 337 MiB | 250 MiB | 251 MiB |
| Pooled WER, clips without noise (123 words) | **<= 10%, enforced** | **3.25%** (4 errors) | **3.25%** | 4.06% (5 errors) | 4.06% |
| Critical terms missed outside the known list | **none, enforced** | **none** | **none** | none | none |
| F08 WER (13 words) | reported (#150) | 61.53% (8 errors) | 61.53% | 46.15% (6 errors) | 46.15% |

**Outcome: `base` meets every enforced gate and both reported resource gates.** In
run B the test passed (`test result: ok`, 809 s) and its report says, for F08,
`"gated": false` with the reason.

Per clip (WER, critical terms missed; the same in both runs):

| Clip | Words | `base` | `base_q5_1` |
| --- | ---: | --- | --- |
| F01 | 10 | 0% | 0% |
| F02 | 15 | 0% | 0% |
| F03 | 11 | 0% | 0% |
| F04 | 16 | 0% ("queued" heard) | 0% |
| F05 | 19 | 10.5%; "invoice 4407" (known: heard "Invoice407") | 15.8%; "invoice 4407" (heard "in Voice 40407") |
| F06 | 9 | 0% | 0% |
| F07 | 18 | 0% | 0% |
| F08 | 13 | 61.5%; "E-409" (known: heard "E4 and I") | 46.2%; "E-409" (heard "E4i9") |
| F09 | 5 | 0% | 0% |
| F12 | 20 | 10.0% ("SAFE-12" found as "safe 12", scored as two edits) | 10.0% |

F08's eight base errors: "AB-731" heard as "AB 731" (two edits; the term itself is
found), "E-409" as "E4 and I" (three), and the Spanish "AB-731" as "a vez 731"
(three). Its critical terms "AB-731", "2.5 seconds" and "identificador" were heard;
"E-409" is a reviewed known miss. F04's "queued", also on the known-miss list, was
heard correctly in these runs; the list keeps it because the utterance alone is
heard as "Q". An earlier run the same day gave the same accuracy and real-time
factors of 0.389 and 0.414; its memory sampler did not run (a multi-line PowerShell
script over standard input), which the recorded runs fix.

## Hosted runners (added 2026-09-26)

The opt-in `P07 local ASR` workflow stages the pinned toolchain on disposable GitHub
runners (4 vCPUs, 4 recognizer threads, release build). Accuracy was identical to the
reference machine on every runner.

| Run | Runner | `base` RTF | `base` peak | `base_q5_1` RTF | `base_q5_1` peak |
| --- | --- | ---: | ---: | ---: | ---: |
| [36175016465](https://github.com/smormah/vsift/actions/runs/36175016465) | windows-2025, AMD | 0.284 | 335 MiB | 0.338 | 249 MiB |
| [36175016465](https://github.com/smormah/vsift/actions/runs/36175016465) | ubuntu-24.04, generic CPU backend only | 3.245 | 322 MiB | 2.919 | 235 MiB |
| [36199691655](https://github.com/smormah/vsift/actions/runs/36199691655) | ubuntu-24.04, optimised backends (#153) | 0.244 | 319 MiB | 0.298 | 232 MiB |
| [36199691655](https://github.com/smormah/vsift/actions/runs/36199691655) | windows-2025, AMD | 0.264 | 336 MiB | 0.342 | 249 MiB |
| [39082010927](https://github.com/smormah/vsift/actions/runs/39082010927) | ubuntu-24.04, v1.9.2 (`v0.2.2-rc.1`) | 0.254 | 321 MiB | 0.305 | 232 MiB |
| [39082010927](https://github.com/smormah/vsift/actions/runs/39082010927) | windows-2025, Intel (Family 6 Model 207), v1.9.2 | 0.361 | 336 MiB | 0.305 | 250 MiB |
| [39163129897](https://github.com/smormah/vsift/actions/runs/39163129897) | ubuntu-24.04, **v1.9.5** (the re-pin's branch) | 0.248 | 319 MiB | 0.294 | 234 MiB |
| [39163129897](https://github.com/smormah/vsift/actions/runs/39163129897) | windows-2025, Intel (Family 6 Model 207), **v1.9.5** | 0.355 | 336 MiB | 0.290 | 250 MiB |

The first Ubuntu figures are from before #153, when the reviewed Ubuntu file set
held only ggml's generic `libggml-cpu-x64.so`. With the optimised backends pinned,
`base` meets the 0.5 real-time-factor limit on both hosted platforms. Output differs
slightly between CPU backends. An Intel AVX-512 Windows runner (run
[36198903762](https://github.com/smormah/vsift/actions/runs/36198903762)) heard F05's
"invoice" as "in voice" with `base`, a reviewed known miss, so journey tests check only
words every reviewed host hears (ADR 0017).

**The re-pin to whisper.cpp v1.9.5 (2026-10-18, #322, #399):** the last four rows compare v1.9.2 and v1.9.5 on the same runner images and CPU models. Accuracy is identical on each: `base` clean WER 3.25% on Ubuntu and 4.06% on the Intel Windows runner (F05's "invoice" heard as "in voice", as on the AVX-512 runner above), `base_q5_1` 4.06%, F08 61.53% and 46.15%, the same known misses and no unexpected one; timing and memory are within a few percent. The review of the new build is in [`p06-ubuntu-artifact-candidate.md`](p06-ubuntu-artifact-candidate.md#2026-10-18-re-pin-whispercpp-v195-build-b5454).

## Noisy-speech set measured (2026-10-20, #150)

**What:** the noisy-speech set of [issue #150](https://github.com/smormah/vsift/issues/150)
([`fixtures/corpus/noisy-speech/`](../../fixtures/corpus/noisy-speech/manifest.json), recipe
in [`p07-speech-fixtures.md`](p07-speech-fixtures.md), note of 2026-10-20): twelve passages,
six English and six Spanish, 469 reference words per level (231 English, 238 Spanish), each
spoken once by Kokoro and placed at four levels, `clean` and `office-v1` noise at 20, 10
and 5 dB, the same noise sequence for one passage at every level; each clip is one 30 s
window, so no chunk seam enters the rate. One word moves a level's pooled rate by 0.21
points. Three 28 s noise-only clips, one per noisy level, hold no speech.

**How:** the same test and chain as above (`local_asr_accuracy_timing_and_memory`, 4
recognizer threads, decoding profile `r0-v1`, whisper.cpp v1.9.5), now also running every
clip of the set for each profile and reporting it under `noisy_speech_set` (per level,
pooled and per language; critical terms per level; the words written over noise alone).
Scoring is the `asr_scoring` module's, unchanged: the expectations come from the set's own
manifest only, and every expected term must be spoken there. The run below was made with
no level gated; **since the maintainer's decision of 2026-10-20 (below) each noisy level is
gated for `base`** (`NOISY_SET_WER_LIMITS_BP`; `the_decided_noisy_limits_are_enforced_on_each_levels_pooled_rate`
pins the limits and their boundaries), and its report says `"gated": true` with `"met"`.

**Run:** [39451089926](https://github.com/smormah/vsift/actions/runs/39451089926) (`P07 local
ASR` on the branch of this change; both jobs green, the existing gates met as before):
ubuntu-24.04 on an AMD EPYC 9V74, windows-2025 on an AMD EPYC 7763, both 4 vCPUs.

Word error rate per level, pooled over 469 words (errors in brackets), and by language:

| Profile, host | `clean` | `snr20` | `snr10` | `snr05` |
| --- | ---: | ---: | ---: | ---: |
| `base`, Ubuntu | 5.11% (24) | 5.33% (25) | 5.11% (24) | 7.24% (34) |
| `base`, Windows | 4.90% (23) | 5.33% (25) | 4.47% (21) | 7.24% (34) |
| `base_q5_1`, Ubuntu | 5.54% (26) | 4.90% (23) | 5.11% (24) | 7.67% (36) |
| `base_q5_1`, Windows | 5.33% (25) | 4.90% (23) | 4.05% (19) | 7.46% (35) |
| `base`, English (231 words), both hosts | 1.73% | 2.16% | 1.73% | 4.76% |
| `base`, Spanish (238 words), Ubuntu / Windows | 8.40% / 7.98% | 8.40% / 8.40% | 8.40% / 7.14% | 9.66% / 9.66% |

Critical terms found, of 49, per level (`clean`, `snr20`, `snr10`, `snr05`): `base` 42, 41,
41, 40 on Ubuntu and 42, 41, 42, 40 on Windows; `base_q5_1` 42, 42, 42, 38 and 42, 42, 43,
39. Six terms are missed at the clean level already, by both profiles on both hosts, so
they are not the noise's: English `E-409` (heard "E4-9", "E49") and Spanish `E-409` ("de
400 nueve"), `compilación 512` ("500 doce"), `512 megabytes` ("500 12 megavites"),
`límite de reintentos` ("rententos") and `pendiente` ("pasa dependiente"); `base` also
misses "queued" ("Q", the reviewed known miss of F04) and `base_q5_1` the Spanish `K-204`
("C204"). What noise adds is one to four misses a level, at
most: `K-204` ("K2 or 4" at 5 dB), Spanish `fallido` ("apayido"), `median` ("medium",
`base_q5_1` at 5 dB).

Words written over noise alone (28 s each; `snr20`, `snr10`, `snr05`):

| Profile | Ubuntu | Windows |
| --- | --- | --- |
| `base` | "ndoom.com.com." (3 words), "nd" (1), "nd" (1) | the same |
| `base_q5_1` | "I'm going to go to the next one." (9), the same (9), "Halt!" (1) | "Thank you." (2), "Halt!" (1), "1.1kg 2.1kg 2.1kg 2.1kg 2.1kg" (5, a repetition loop) |

**What it says:**

1. **`office-v1` noise down to 5 dB costs `base` about two points.** At 20 and 10 dB the
   pooled rate is within half a point (two errors) of the clean level on both hosts; at
   5 dB it rises by 2.1 to 2.3 points (10 or 11 more errors), mostly in English (4 errors at
   clean, 11 at 5 dB). `base_q5_1` behaves the same. For `base` the two hosts differ by at
   most 3 errors a level (`base_q5_1` by 5, at 10 dB), and at 5 dB both gave 34.
2. **F08's 61.5% is not a noise rate.** The set's 10 dB level, the same noise at the same
   ratio, is within half a point of its clean level. F08's errors are its identifiers'
   formatting and its second, Spanish sentence inside one 13-word clip (L-020's per-word
   arithmetic: one word is 7.7 points there).
3. **Most errors are the voice and the language, not the noise.** The clean level is 5%,
   against 3.25% for the corpus's clean pool: Spanish is about 8% at every level (numbers
   read as words and digits mixed, "500 doce" for 512; misheard words "comproevo",
   "rententos"; joined words "pasa dependiente"), English under 2%. They are Kokoro's
   synthetic voices, so how much of the Spanish rate a real speaker would share is not
   known (L-022, L-198).
4. **Over noise alone the recogniser writes words that were never said** (L-199): `base`
   one to three ("ndoom.com.com.", the "ndoom." that RM09's real noisy lead also produced,
   #150's comment of 2026-10-19), `base_q5_1` up to a nine-word sentence and, on Windows at
   5 dB, a repetition loop of the kind RM09 showed ("1908年, 1906年, …"). It is little here,
   because 28 s of synthetic office noise are one window; RM09's five minutes of real noise
   produced many such stretches. A word error rate per level does not measure it; the
   noise-only figure does.
5. **The figures say little about real noise.** `office-v1` is stationary pink noise with
   keyboard clicks; babble, music, reverberation and a real microphone are not in it, and the
   speech is one synthetic voice per language.

The existing gates were unchanged: `base` corpus clean pool 3.25%, no unexpected critical
miss, F08 61.53% on both hosts; `base_q5_1` F08 38.46% on the Ubuntu EPYC 9V74 (46.15% on
Windows and in the earlier rows above: a CPU-backend difference, L-023, not this change).
Real-time factor (`base`) 0.243 and 0.264, peak memory 316 and 336 MiB.

### Gate proposal (the maintainer chose A on 2026-10-20)

| Option | What is gated for `base` | Measured | Margin |
| --- | --- | --- | --- |
| **A (recommended): a word-error limit per level on this set** | `snr20` <= 10%, `snr10` <= 10%, `snr05` <= 15% (pooled, 469 words) | 5.33%, 5.11% (4.47%), 7.24% | 22, 23 and 36 words: about twice the measured errors, like the clean gate's 10% over 3.25% |
| B: critical terms only, as now | F08's critical terms (the reviewed known misses excepted); the set's rates and terms reported | as above | unchanged |

- **Why A:** the set is large enough for a rate (one word is 0.21 points; for `base` the hosts
  differed by at most 0.64 points), and a limit at about twice the measured errors would catch a
  change (a re-pin, a decoding profile, a different chunking) that doubles recognition errors
  in noise, which today nothing would stop. 10% at 20 and 10 dB is the clean gate's bound,
  because noise made no measurable difference there; 5 dB gets 15%. A limit is a regression
  guard for this synthetic noise, not a claim about real noisy recordings, and the public
  text would say so.
- **Why B:** `office-v1` is mild for this recogniser, so a limit set on it can give false
  comfort about real noise, where the failure that matters (words over non-speech, L-199)
  is not what a per-level rate measures.
- **Not proposed as gates:** the set's critical terms (seven of the misses are already at
  the clean level, from the synthetic voice and Spanish number formatting; a gate would
  need a known-miss list of its own), `base_q5_1` (reported only, as before), and the
  noise-only words (reported; a bound would rest on three 28 s clips).
- **A is set:** `NOISY_SET_WER_LIMITS_BP` in
  `crates/vsift-infrastructure/tests/p07_asr_qualification.rs` is
  `[("snr20", Some(1_000)), ("snr10", Some(1_000)), ("snr05", Some(1_500))]`; the test
  fails when `base` exceeds a limit, and its report says `"gated": true` with `"met"`.

### The gate's first run (2026-10-20)

[Run 39468148258](https://github.com/smormah/vsift/actions/runs/39468148258) (`P07 local ASR` on
the branch rebased onto `main` at `b417d8d4`, head `acf35944`; both jobs green; windows-2025
on an AMD Family 25 Model 17) gated every noisy level for `base` and met each limit:

| `base` | `clean` (not gated) | `snr20` (<= 10%) | `snr10` (<= 10%) | `snr05` (<= 15%) |
| --- | ---: | ---: | ---: | ---: |
| Ubuntu | 4.90% | 5.33% met | 4.47% met | 7.24% met |
| Windows | 4.90% | 5.33% met | 5.11% met | 7.24% met |

`base_q5_1` (reported only) gave 4.90 to 5.33% at 20 and 10 dB and 7.24 to 7.67% at 5 dB.
The rates moved by at most two errors a level from the first run, on other CPUs (L-023).
Over noise alone, `base_q5_1` on Windows wrote a **140-word repetition loop** at 10 dB ("I'm
going to be a little bit more patient." over and over, in one 28 s window), and `base`
wrote only exclamation marks at 5 dB, which the word count records as 0 words (L-199).

### Decision (maintainer, 2026-10-20, recorded on #150)

1. **Gate A.** For `base`, the noisy-speech set's pooled word error rate is gated per
   level: at most 10% at 20 dB, 10% at 10 dB and 15% at 5 dB. It is a regression guard for
   synthetic `office-v1` noise, not a claim about real noisy recordings. The clean level,
   the set's critical terms, the noise-only words and `base_q5_1` stay reported only;
   F08 stays gated on critical terms only, as decided on 2026-09-25.
2. **The utterance WAVs (9.3 MB) are not in the repository.** They are assets of the
   test-media release `test-media-2026-10-19`; `noisy-speech-provenance.json` keeps their
   sizes and SHA-256 and names their assets. The rebuild and the verifier fetch them by
   digest (`tools/fetch_p07_noisy_utterances.py`, the workflow's `noisy-speech-check`); the
   measurement reads the committed clips only.
3. **Words written over noise alone ([L-199](known-limits.md#l-199))** are decided in
   cycle 3, after the real-media set has measured them.

## Decoding profile `r0-v2` (2026-12-06, #678, Q7)

Run 47588541198 on `e3d132fa` (#681), `base` and `base_q5_1` on ubuntu-24.04 and windows-2025. `r0-v2` decodes every
chunk with `r0-v1`'s arguments and decodes a chunk the loop rule flags once more (ADR 0017's note of 2026-12-05 on
`0.4.1`); the report lists each second decoding (`second_decodings`). Every gate is met.

- **Ubuntu** ran on an Intel Xeon 6975P-C, the CPU of both `r0-v1` runs it is compared with (47177092040 and
  46352899871). No chunk was decoded twice, and for both models every field of the report but its timings and
  download size is identical to 47177092040's (46352899871 predates the critical-term recall field): `base` clean pooled
  4.06% (5 of 123), critical-term recall 33 of 35, F08 61.53%, and the noisy-speech set 4.90%, 5.33%, 4.47% and 7.24%
  with the same terms. A chunk the rule does not flag decodes exactly as before.
- **Windows** ran on an AMD EPYC 9V45, not the 7763 of the `r0-v1` runs. One chunk was decoded twice: `base_q5_1`'s
  noise-only clip at 10 dB (`noise-only-snr10.m4a`, no speech), whose kept answer is the one word every other run wrote there. No speech clip was
  decoded twice. Clean pooled 4.06% and the 10 dB level's 41 of 49 terms (EN04 "K-204" missed) differ from the `r0-v1`
  runs (3.25%, 42 of 49) and equal the `-mc 0` run 47573206684 on an AMD EPYC 9V74: the CPU, not the profile.

**At the amended rule (2026-12-06):** run 47610818986 on `9c963c88` (the code of `ae5af933`), both systems on an AMD EPYC
7763. Every gate is met. Run 47588541198 above measured the first form of the keep rule, whose dropped branch kept the
Windows 10 dB clip's second answer.

- **Windows** ran on the CPU of the `r0-v1` run 47177092040, and every field of the report but its timings, memory and
  download size is identical to it except one: `base_q5_1`'s noise-only clip at 5 dB (`noise-only-snr05.m4a`), the one
  chunk decoded twice. Under `r0-v1` it looped (five words, one token repeated). Its second answer was kept, and under
  the amended rule a second answer is kept only with no words over the loop, so the loop's stretch became a gap and the
  clip writes one word beside it. The 10 dB clip decoded twice on the AMD EPYC 9V45 was not flagged on this CPU and
  wrote the one word it writes under `r0-v1`.
- **Ubuntu** decoded no chunk twice. `base`: clean pooled 3.25% (4 of 123), critical-term recall 33 of 35, F08 61.53%,
  and the noisy-speech set 4.90%, 5.33%, 4.47% and 7.24%, the same as Windows on this CPU (the `r0-v1` Ubuntu runs, on an
  Intel Xeon 6975P-C, read 4.06%: the CPU).

## Seam finding and fix

Running the local-ASR checkpoint with `base_q5_1` lost F07's whole sentence from the
two-chunk seam clip, with no warning. Chunk 1 heard the sentence from its first
sample (25.0-34.0 s); chunk 0's previous sentence ended at 25.24 s, just inside it.
The seam merge (rule 2, increment 3a) treated any overlapping segment across the
edge as a copy, so it dropped chunk 1's sentence as "covered", while chunk 0's cut
copy was dropped because chunk 1 owned its midpoint. whisper-cli itself output the
sentence in both chunks. The fix, found here and merged with increment 3b (PR #149,
`57a72d4`; ADR 0017 section 3), makes a neighbour segment a copy only when it spans
the cut segment's midpoint, with the regression test
`a_sentence_starting_at_a_window_is_not_covered_by_the_previous_sentence`. With the
fix the `base_q5_1` seam stage passes and the `base` checkpoint and adapter test still
pass. The accuracy figures above come from single-chunk clips and the timing from a
multi-chunk clip, so neither depends on the fix.

A second seam finding came from real speech (#359, 2026-10-11; [ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md), note of 2026-10-11):
a neighbour segment that spans a cut segment's midpoint can still end before the cut one does, and the words after its end were then in
neither chunk. The synthetic corpus of short sentences does not show it. The merge now restores dropped segments until no stretch longer than half a
second of what the chunks wrote is in no kept segment (it judges by time, so it can repeat words; ADR 0017 says what is and is not proven); the checkpoint's seam stage also holds
the 9.25 s F07 sentence, which starts at the second chunk's window, to that rule within one second (not run when the change was made or revised).

The checkpoint's whole-file stage still fails with `base_q5_1`, because it hears F05's
"invoice" as "in voice" (a genuine recognition difference, visible in the table). The
checkpoint's word checks are written for the default profile, so the workflow runs it
with `base` only and measures `base_q5_1` here.

## Gaps

All three are tracked in [issue #150](https://github.com/smormah/vsift/issues/150):

- **Noisy speech:** F08 is the corpus's only noisy clip and has 13 words, so its rate
  moves 7.7 points per word. The noisy-speech set (2026-10-20, above) measures 469 words
  per level at 20, 10 and 5 dB of synthetic `office-v1` noise, gated for `base` since the
  maintainer's decision of 2026-10-20. Real noise (babble, music, rooms) is not in it.
- **Accent and crosstalk are not in the corpus** ([L-198](known-limits.md#l-198)). Every
  clip is one synthetic (Kokoro) voice per sentence; there is no human recording, regional
  accent or overlapping speech. T-04 stays open for those until human or otherwise
  licensed recordings exist.
- Measured on one Windows machine. The opt-in `P07 local ASR` workflow
  (`.github/workflows/p07-local-asr.yml`) repeats this on hosted Ubuntu 24.04 and
  Windows Server 2025 runners with the reviewed Ubuntu and Windows builds; its reports
  are the Linux evidence once it has run.
- Long recordings: the timing clip is 3 minutes; the per-chunk source rehash (#148)
  makes cost grow with source size and is not measured here. (2026-09-26: #148 is
  fixed in P08; a run now hashes the source twice in total, see ADR 0012's note.)

## Decision (maintainer, 2026-09-25)

1. **`base` stays the default.** It meets the clean-speech and critical-term gates
   with margin, and the resource gates.
2. **Noisy speech is gated on critical terms only**, except the reviewed known
   misses. F08's word error rate is reported as a known limitation and not gated; an
   agent must confirm critical identifiers heard in noise against the source (VSift
   keeps confidence `provider_uncalibrated` and cites times). Issue #150 builds a
   noisy-speech fixture set, with accent and crosstalk, before any noise gate is set.
3. **The `base_q5_1` pin at revision `5359861` is accepted.** It stays an optional
   reviewed alternative for machines where 338 MiB of peak memory is too much. It is
   smaller and loads faster, but was not faster end to end here and is slightly
   less accurate on clean speech.

After 3c merges, the `P07 local ASR` workflow runs on `main` as qualification
evidence for Ubuntu 24.04 and Windows Server 2025.

## Reproduce

```console
VSIFT_TEST_WHISPER_CLI=<absolute whisper-cli path>
VSIFT_TEST_WHISPER_MODEL=<absolute ggml-base.bin path>
VSIFT_TEST_WHISPER_MODEL_Q5_1=<absolute ggml-base-q5_1.bin path>
cargo test --release -p vsift-infrastructure --locked --test p07_asr_qualification -- --ignored --nocapture
```

The report is written to `.vsift/e2e-runs/p07-asr-qualification-<run>/report.json`.
The test fails only when an enforced base gate (clean WER, critical terms) is not
met. F08's word error rate and the resource gates are reported, not enforced.

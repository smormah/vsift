# ADR 0017: Local speech recognition through whisper.cpp

- Status: Accepted (maintainer, 2026-09-25); decision 4 (Ctrl-C) superseded by [ADR 0020](0020-recoverable-jobs-and-durable-publication.md) in P10 PR 3 (2026-09-27); two `small` profiles and the `speech_small` group added (note of 2026-12-03)
- Date: 2026-09-25
- Tracking: [P07 / issue #10](https://github.com/smormah/vsift/issues/10), increment 3b
- Refines: [ADR 0005](0005-r0-scope-and-qualification-profiles.md) (the CPU speech
  baseline), [ADR 0014](0014-progressive-dependency-setup.md) and
  [ADR 0015](0015-r0-delivery-replan.md) (verification before use), and
  [ADR 0016](0016-embeddable-engine-and-evidence-contract.md) (the evidence contract)
- Implements maintainer decisions D1, D2, D3, D5, D7 and D8 of 2026-09-25. D4 (`setup
  check` reports local ASR) and D6 (a quantized profile and the measured default) are
  increment 3c (delivered; see the dated note at the end).

## Context

R0 must reach grounded evidence from a video with no transcript (journey A-08). P07
increment 3a built the core: chunking, a whisper.cpp adapter, provider-output
validation, silence and a seam merge, all internal. This increment makes it a public
capability, which fixes how it is requested, how its results relate to earlier
transcripts, what the public records say, and how it fails.

## Decision

### 1. Engine and request (D1)

- The provider is the whisper.cpp CLI (`whisper-cli`), with the builds reviewed in
  P06 recognised by executable SHA-256, and the pinned multilingual `base` model
  (ADR 0005). A faster-whisper adapter is backlog issue #147; whisper.cpp stays the
  default.
- Local ASR is requested only by `transcript retranscribe <session> [--from <us> --to
  <us>]`: both range flags or neither, neither meaning the whole source. `ingest`
  (with or without `--transcript`) and `transcript get` never resolve whisper.cpp or
  a model and never run ASR. `transcript get` on a session without a transcript keeps
  `INVALID_ARGUMENT` and now carries fixed remediation naming both routes.
- Tools resolve like `setup check`: a `setup configure` selection first, then the
  filtered `PATH` (`ffmpeg`, `ffprobe`, `whisper-cli`); the model is the one
  registered with `setup configure-model`. Nothing is resolved, hashed or run before
  the range is validated.
- The engine library (`Engine::retranscribe`) is the one implementation.
  `EnginePorts::with_speech_recognizer` lets a host supply its own recognizer and
  verifier, and `with_local_asr_verifier` replaces the reviewed fixture check; passes
  from either are recorded under a separate authority.

### 2. Invocation and output

- One supervised `whisper-cli` process per chunk, with a closed argument list checked
  against v1.9.2 `--help`: `-ojf -np -l auto -t <threads> -p 1 -bs 5 -bo 5 -sns -ng`
  (decoding profile `r0-v1`: beam 5, best-of 5, language detection, no translation,
  CPU only). Threads are the machine's parallelism, at most 8, and are recorded.
- Chunk audio is written as 16 kHz mono WAV in a **private work directory inside the
  session** (`sessions/<id>/work/asr-<16 hex>`), removed when the run ends; a
  directory left by a killed run is removed by the session's next run or by `session
  clean`. The run holds the session's shared lifetime lock, so `session close` and
  `session clean` return `BUSY` while it works, and one of the session root's
  admission slots for its whole recognition (each chunk's decoding takes another), so
  concurrent runs cannot oversubscribe the machine.
- Only the `-ojf` JSON file is read: size-checked, no-follow, strict, bounded (4 MiB,
  256 segments, 512 tokens each). stdout and stderr are bounded and discarded; paths,
  the model path and system information are never parsed into a value or shown.
- Validation is the domain's (3a): segments reversed, outside their chunk's decoded
  audio or the source are rejected and counted; an end up to one second past the audio
  is trimmed with the raw end kept; more than a quarter rejected, out-of-order
  segments or probabilities outside [0, 1] fail the chunk. Confidence is the mean
  text-token probability, `provider_uncalibrated`.
- Audio: the first audio stream whose codec the media adapter decodes. A source
  without one fails with `INVALID_ARGUMENT` before recognition.

### 3. Chunks and seams

R0 chunks are 30 s windows overlapping by 5 s. Every time is the chunk's observed first
decoded sample plus the provider's offset, never the requested window start; silent
chunks (every 20 ms frame below -50 dBFS) are recorded and not transcribed; the seam
merge keeps a sentence across a seam once, removes duplicates and keeps genuine
repeats (3a). The opt-in checkpoint builds a 44.6 s clip from six speech utterances
with one crossing the 25–30 s overlap and requires every checked word exactly once
(it recorded one `seam_duplicates_removed`). A segment cut at a chunk edge is replaced
by a neighbouring chunk's segment only when that segment spans the cut segment's
midpoint; merely overlapping it does not count. Measurement for increment 3c found the
looser 3a rule could drop a sentence that starts at a chunk's first sample from both
chunks without a warning; a regression test covers it.

### 4. Model profiles by identity (D5)

A model is identified by size and SHA-256 against the reviewed pins. Only a pinned
profile runs; any other file is refused before any work with `MISSING_CAPABILITY`
and remediation naming the reviewed model. The identity is read before the first
chunk and after the last; a change fails the run (`model_changed`) rather than mixing
outputs. The provider build and model digests, profile, decoding profile, chunk plan,
threads and audio stream are recorded in every run's provenance.

### 5. Revisions, splicing and citations (D3)

- Every run commits a new, immutable, **complete** revision, numbered after the
  session's newest. Without an earlier revision a bounded run covers only its range.
- With an earlier revision, a bounded range is first widened to whole segments of the
  newest revision: every segment it intersects, and every segment overlapping those,
  is replaced whole (`replaced_range`); a range in a gap is unchanged. Segments of the
  newest revision outside the replaced range are **carried** with their original
  text, timing, speaker, confidence and origin, and the run's segments fill the range.
  A whole-source run replaces everything (`replaced_range` is the source). One
  exception, added for #353 (see the 2026-10-10 note): text of the newest revision
  that reaches into a part of the range that the run could not read, and that none
  of the run's own text overlaps, is carried too.
- Carried segments get new identities in the new revision, so records already indexed
  under an older revision are never overwritten, and name their origin in
  `carried_from` (revision and segment identity). They always name the revision that
  first produced the text, never an intermediate copy. The revision stores
  `inherited`, the provenance of every revision it carries from, so every carried
  segment is still re-checked against the rule that produced it (an import's offset
  and cue timing, or a run's chunk audio and provider times), and must lie wholly
  outside the replaced range, or be kept by the rule of the 2026-10-10 note
  (reaching into a part of it that the revision's own run could not read, and not
  overlapped by the run's own text).
- The revision identity is derived from the session, revision number, `local_asr`,
  the run fingerprint (provider, model, profiles, plan, threads, stream), the covered
  range and the superseded revision; segment identities from the revision and ordinal.
- The newest revision is the default for `transcript get`, even over an import. Every
  revision stays readable with the additive `transcript get --revision <trv_id>`, so
  an older citation always resolves. Cursors were already bound to the revision.
- Stored as `transcript_record` version 2. A revision that carries nothing is written
  exactly as 3a wrote it; imports still write version 1 byte for byte.

### 6. Evidence stream (D7, D8)

- No tombstone events. A superseded revision is not deleted evidence: its records stay
  valid, immutable and resolvable, and consumers filter on `revision_id` against the
  revision they want (the newest is in every `transcript get` result).
- No progress events in this increment; readers already skip unknown event kinds.
- `transcript retranscribe --events jsonl` writes one terminal event, like every
  command but `transcript get`: a whole-video revision can hold far more records than
  one bounded stream carries. Its records are read page by page with `transcript get
  --revision <revision_id> --events jsonl`.

### 7. A run that hears no speech

It commits a revision with no new segment in its range and the typed warning
`no_speech_recognised`, keeping every chunk's outcome. Outside a bounded range the
earlier revision's segments are carried as usual. Discarding the attempt would hide
that the audio was examined; an empty revision records it. The domain now allows a
local-ASR revision without segments; an import still needs at least one cue.

### 8. Failure mapping

Existing failure codes only (`FailureCode::ALL` unchanged). A failed run is `AsrFailure
{ stage, reason }`, presented as fixed prose naming both identifiers and never a path:

| Cause | Code |
| --- | --- |
| whisper.cpp, FFmpeg or FFprobe missing; model not registered or unreadable; unpinned model; recognizer failed, unparseable or malformed output, invalid timestamps or scores; model changed mid-run; a recognizer process that cannot start | `MISSING_CAPABILITY` |
| No decodable audio stream; empty, reversed or out-of-source range; unknown `--revision` | `INVALID_ARGUMENT` |
| Audio stream present but undecodable | `INVALID_SOURCE` |
| Output bound, too many chunks (over 1,024) or segments, record over 24 MiB, abnormal recognizer termination (a signal or an NTSTATUS crash, usually memory) | `RESOURCE_LIMIT` |
| Deadline (120 s per chunk) | `DEADLINE_EXCEEDED` |
| Cancelled | `CANCELLED` |
| Work directory, or the session's source copy or decoded audio unreadable | `STORAGE_IO` |
| A renewal or another revision committed during the run (generation race); session held by cleanup; every processing slot of the session root in use (a run holds one for its whole recognition) | `BUSY` |
| Assembly invariant violated | `INTERNAL` |

### 9. Functional verification before use

Before the first media stage, after the media-tool preflight, the engine proves the
selected recognizer works: `FixtureAsrVerifier` embeds `F01-speech.mp4` (72,990 bytes,
SHA-256 `f8222a92…e881`), stages it in a private workspace, decodes its speech with
`speech_pcm`, runs the recognizer with the same profile and applies the same parsing,
validation and merge. It passes only if the normalised transcript contains `service
status`, `healthy` and `2048`, every segment starts within 0.5 s of the recorded speech
span (0.5–4.675 s) and ends no later than one second after it. The end bound is the
domain's provider end tolerance rather than the 0.5 s first proposed, because the
reviewed build ends F01's segment at 5.26 s, 0.585 s after the speech.

A pass is recorded in the per-user verification record (digests and times only), in
its own fingerprint domain binding the media-tool pair's fingerprint, the whisper
executable's canonical path and on-disk identity, the model's canonical path and
on-disk identity, the recognizer identity (executable and model SHA-256, profiles,
threads), the R0 chunk plan, the fixture digest, host isolation, the verifier's
authority, a verification profile version and the VSift version. Passes age out after
seven days like media-tool passes. A failure writes nothing and is typed
(`fixture_integrity`, `workspace`, `fixture_media`, `transcription` with its stage and
reason, `unexpected_transcript`).
`setup check` reports it (D4; see the increment 3c note below).

## Decisions recorded for maintainer confirmation

The maintainer confirmed all six on 2026-09-25.

These were not settled by D1–D8; each follows the existing contracts most closely.

1. A run that hears no speech commits an empty revision with `no_speech_recognised`
   (section 7) rather than failing.
2. The first decodable audio stream is transcribed; a source without one is
   `INVALID_ARGUMENT`, an undecodable one `INVALID_SOURCE`.
3. `retranscribe --events jsonl` emits only the terminal event (section 6).
4. The CLI does not trap Ctrl-C: the default handler ends the process, the supervisor
   kills whisper.cpp with it, nothing is committed, and the work directory is swept
   later (superseded by P10 PR 3; see the second 2026-09-27 note). The engine's `Cancellation` is honoured between stages for library hosts.
   Trapping signals needs Tokio's `signal` feature, a dependency change left for a
   separate review.
5. The verification's segment-end bound is one second (section 9).
6. A range reaching past the end of the source is `INVALID_ARGUMENT`, never clamped.

## Consequences

- A-08 is reachable: a plain ingest followed by `transcript retranscribe` yields
  citable, self-describing evidence with full provenance, and a bounded rerun never
  invalidates an earlier citation.
- The v1 transcript schemas are widened in place (D2); imports and their frozen
  examples are unchanged. Version-2 records are part of the published bundle schema.
- The first retranscription with a new tool, model or VSift version costs one
  fixture transcription (about 6 s on the reference machine) plus the media-tool check.
- whisper.cpp output is deterministic on one host but not across CPU backends: ggml
  picks an optimised backend for the CPU at load time (for example AVX2 or AVX-512),
  and their floating-point results differ slightly. On 2026-09-26 an Intel AVX-512
  hosted runner heard F05's "invoice" as "in voice" with `base`, where an AMD runner
  and the reference machine heard "invoice". Content-derived revision ids therefore
  differ between such hosts, as their transcripts do; the journey tests check only
  words every reviewed host hears, and T-04 accuracy is measured separately.
- Known limits, measured on Windows 11 with the reviewed build: a short clip takes
  about 7.5 s end to end with verification cached (release build); the model is hashed
  three times per run (about 0.3 s each in release, so no identity cache was added).
  The base model starts a segment that follows leading silence at the start of its
  audio (F09's segment starts at 0.75 s, not 4.0 s); accuracy and timing are measured
  in 3c (T-04). Every chunk rehashes the session's source copy before FFmpeg reads it
  (the P04 check-before-use rule), which is linear in source size per chunk; long
  sources need a cheaper binding before the P14 load gates. (Resolved on 2026-09-26,
  issue #148: a run now hashes the source copy twice in total; see the note at the
  end.)

## 2026-09-25 note: increment 3c delivered D4 and D6

- **D4.** `setup check` has an additive `local_asr` object: the registered model's
  identity (`not_selected`, `unreadable`, `unrecognised`, `known_pinned` with its
  profile) and the local-ASR verification of section 9 (`verified` from a `recorded`
  pass or `ran_now`, `failed` with a typed `check` and `reason`, or `not_run` with
  the first missing piece in resolution order). With no recorded pass it runs the
  media-tool and local-ASR preflights with the tools selected for the check, under
  its own 60 s budget (`DEFAULT_LOCAL_ASR_CHECK_BUDGET`, separate from
  `--timeout-seconds`); a run past it is cancelled and reported as `budget` /
  `budget_exceeded`. It writes only the verification record, only for a pass. The
  legacy `verification_scope` and `local_asr_model` constants and the exit status
  are unchanged. With a host-supplied recognizer the model is the one it reports.
- **D6.** A second reviewed profile, `base_q5_1` (`ggml-base-q5_1.bin`, 59,707,625
  bytes, SHA-256 `422f1ae4…a8898`). Hugging Face revision `80da2d8` (the base pin)
  has no quantized files, so this pins revision `5359861` of the same repository,
  where `ggml-base.bin` is byte-identical to the base pin; the q5_1 LFS SHA-256 was
  verified against a download from that revision. The maintainer accepted this pin
  revision on 2026-09-25. Section 4 applies to both profiles: the profile is decided
  by file identity, recorded in `model_profile` and bound into the verification
  fingerprint, so a pass for one profile never stands in for the other. Only `base`
  is in the managed plan.
- **T-04 and the default (decided 2026-09-25).** `base` stays the default. The
  opt-in `p07_asr_qualification` test ([record](../planning/p07-asr-qualification.md))
  enforces, for `base`, at most 10% pooled word error rate on clips without added
  noise and every spoken critical term (noisy F08 included) except the reviewed
  known misses. F08's word error rate is reported as a known limitation and not
  gated until a noisy-speech fixture set exists (issue #150); real-time factor and
  peak memory are reported. `base` passes these gates
  ([ADR 0005 note](0005-r0-scope-and-qualification-profiles.md)). The measurement
  also found the seam-merge case now described in section 3.

## 2026-09-26 note: the per-chunk source rehash is gone (issue #148)

A run no longer rehashes the session's source copy before every chunk. It binds the
copy for the whole run ([ADR 0012 note of 2026-09-26](0012-p04-source-media-profile.md)):
one full SHA-256 verification when the committed copy is opened, an on-disk identity
comparison (size, modification time, file identity and platform change fields)
before the probe and before each chunk's decode, and a second full verification
after recognition and before the revision is committed. The source is therefore
hashed exactly twice per run, whatever its length; on an 869 MB, 24-chunk source the
decoding stages took 25.5 s instead of 173.4 s. The local-ASR fixture check binds its
staged fixture the same way. Failure mapping (section 8) is unchanged: a copy that
changed is `STORAGE_IO` at a chunk's decode, as before, and `INTEGRITY_FAILURE` at the
new closing verification; nothing is committed. The source-integrity residual of ADR
0012 is unchanged.

## 2026-09-27 note: recoverable retranscription (P10) and decision 4

Since P10 PR 2 ([ADR 0020](0020-recoverable-jobs-and-durable-publication.md), accepted
2026-09-27) a retranscription is a recoverable job. Each chunk's raw recognizer output
is kept as a private checkpoint in the session, so running the same request again after
an interruption (a crash, a failure, a cancellation) continues from the finished chunks
and commits the revision an uninterrupted run would; resume information is never
written into the revision. The result's data names the job (`job`), and the envelope
the operation id it is recorded under.

Decision 4 still describes the command-line host in PR 2: Ctrl-C is not trapped, the
default handler ends the process and nothing is committed; the run's finished chunks
now survive it, and the next run of the same command resumes from them. P10 PR 3
supersedes decision 4: the CLI traps Ctrl-C and SIGTERM through Tokio's `signal`
feature and turns them into cancellation serialized with the commit (ADR 0020
section 5).

## 2026-09-27 note: decision 4 superseded (P10 PR 3)

Decision 4 is superseded by ADR 0020's PR 3 notes. The CLI now traps the first
`SIGINT`/`SIGTERM` (Unix) or console Ctrl-C/Ctrl-Break (Windows) during a long command
and cancels it: a retranscription stops at its next boundary (the supervisor stops
whisper.cpp gracefully, then kills it), commits nothing, keeps its job `interrupted`
with its finished chunks, and answers `CANCELLED` (exit 6) naming the session and job
and suggesting `vsift job resume <job>`. A second interruption kills providers without
the graceful wait; the process still exits only after they are reaped. The dependency
review of Tokio's `signal` feature is recorded in ADR 0020. The rest of this ADR is
unchanged.

## 2026-09-28 note: section 6 "no progress events" superseded (P11 PR 1)

The bullet of section 6 (D7) that deferred progress events is superseded by
[ADR 0021](0021-worker-and-batch-host.md) section 7. `transcript retranscribe
--events jsonl` (and `job resume`) now writes `progress` events before its one
terminal event: stage `recognising_speech` in `chunks`, 0 of the planned chunks once
the plan is made, then every chunk (reused ones included), at most one per second and
4,096 per run, advisory and dropped rather than blocking a slow reader. The terminal
event follows at the count of events before it; its result is unchanged. The records
of a revision are still read with `transcript get --revision <revision_id> --events
jsonl`. The rest of this record is unchanged.

## 2026-10-04 note: the one-second end tolerance superseded (P14 PR 7, #274)

The bullet of section 2 that trims "an end up to one second past the audio" and rejects a longer one is
**superseded**, and so is the sentence of the verification paragraph that took the provider end tolerance from the
same figure for chunks. The P14 load campaign found that a range cut mid-speech (`transcript retranscribe --from 0
--to 5000000` on three of the ten synthetic speech clips) failed as `MISSING_CAPABILITY`, `malformed_output`, with a
remediation to reinstall whisper.cpp. Reproduced here with the reviewed whisper.cpp v1.9.2 and the `base_q5_1`
model: the recogniser ended the last segment of a 5.001 s chunk at 7.000 s, 6.100 s and 6.000 s on three clips. A
recogniser's end timestamps are predicted tokens, quantised coarsely on a small model, and are not bounded by the
audio's length (a segment may end anywhere in the padded 30 s window); a second was a guess from one clip (F01's
reviewed-build end was 0.585 s past the speech). A long run hid it, because one rejected segment among many is under
the quarter threshold and is only counted; a short range has one segment, so one rejection is all of them and the
chunk failed.

**The rule now:** a segment that **starts inside** the chunk's decoded audio and ends past it is cut to the audio end,
as far as the padded 30 s window the recogniser works in, and counted under the existing `provider_end_trimmed` warning
with the raw end kept beside it (`end_trimmed`, `provider_end_us`). The window is the sanity bound (a recogniser's ends
may fall anywhere in it and nowhere beyond it): an end beyond 30 s from the chunk's start is not a time of this audio and
rejects the segment. The bound is never below one second past the audio, the figure 0.1.0 applied to every chunk, so a revision that
0.1.0 stored (a full window with an end a few hundred milliseconds past it) still rebuilds. A cut end is the audio's end, not evidence that speech continued there. A segment
that starts at or after the audio's end, runs backwards or is empty is still rejected and counted, and the quarter
rule is unchanged for those. Seam stitching is unchanged: a cut final segment of a middle chunk is a cut segment like
any other (the neighbour that heard the sentence whole supplies it; a multi-chunk test pins no repeat, no gap and no
step backwards). Field names and shapes of v1 do not change (the schema's description text does); the
fixture-verification tolerance of section 3 (`setup check`: a segment ends no later than one second after the
recorded speech) is a different check and is unchanged. The failure code of a chunk whose segments mostly do not fit
their audio stays `MISSING_CAPABILITY` (changing a published answer is not additive within v1), and it remains the only
signal of a recogniser answering with garbage for a whole run; its remediation now names the ways a segment is rejected,
says a range that ends mid-speech can cause it, and tells to retry with a larger range or the whole video, with the
reinstall step only if the whole video fails the same way. The `setup check` verification of the built-in clip, which has
no range to widen, keeps the reinstall remediation.

**Rolling back is not safe for a session that holds such a revision.** A trimmed end more than one second past its audio is
valid only from this version on: 0.1.0's `TranscriptRevision::new` refuses it as `AlignmentMismatch`, a load reports that as
`INTEGRITY_FAILURE`, and every command that reads the revision fails. The record is not damaged and nothing is migrated; use
the newer version, or discard the session (sessions are disposable unless persisted). The behaviour is recorded as
[L-130](../planning/known-limits.md#l-130).

## 2026-10-08 note: a floor of 100 ms before the recogniser and before the decode (P14, #322, #332)

Section 3 says a chunk is recorded and not transcribed when it is silent, and section 2 says a chunk with no audio is a
gap. Neither set a least amount of audio, and nothing upstream does: a requested range has no minimum, the last chunk of a
plan is what is left of its range, and the decode returns only what the audio track holds in a window. Two defects followed.

- **The recogniser was handed any length** (#322). The by-hand scan reading of 2026-10-07 found that the reviewed whisper.cpp
  v1.9.2 reads up to 200 samples past its buffer when it is given fewer than 201 (fixed upstream in v1.9.3) and, by a reading
  of its source, that its command line fails for 40 or fewer ([L-137](../planning/known-limits.md#l-137)). That a short
  audible range reached the recogniser is now shown, not only read: with the rules below taken out, an application test and an
  engine test over a real decode both show the recogniser called for it.
- **The decoder was handed any length** (#332, found while testing the first). FFmpeg cuts its output by a count of samples
  and takes a length that rounds to none for no limit at all (`libavfilter/trim.c`:
  `duration_tb = av_rescale_q(duration, AV_TIME_BASE_Q, tb)` rounds to the nearest, and 0 means no duration was given). What
  came back then was one whole filter frame instead of the range: with the decode's `asetnsamples=n=65536`, up to 65,536
  samples of the source, less when less audio is left (seen with FFmpeg 9.0 on a 6 s, 16 kHz clip: 65,536 samples from its
  start and from 1 s, and from 2 s the 64,000 that are left; about a second and a half of a 44.1 kHz track). So a
  `transcript retranscribe` range of a few microseconds was recognised like a long one, its segments lying after `--to`,
  and an `audio` clip of such a range held that frame.

**The rules now.**

1. **A planned chunk whose window is shorter than 100 ms is a gap and is not decoded** (`MIN_RECOGNITION_MICROS`,
   `PlannedChunk::is_below_recognition_floor`). It is recorded as `no_audio`: nothing was decoded, so there is no decoded
   range to record. With the R0 plan only a requested range under 100 ms gives such a chunk (a property test: the last window
   of a longer range is longer than the 5 s overlap).
2. **Decoded chunk audio of fewer than 1,600 samples (100 ms at 16 kHz), whatever its level, is a gap and is not given to
   the recogniser** (`MIN_RECOGNITION_SAMPLES`, `is_below_recognition_floor`). It is recorded as `silent`, with its decoded
   range. This is the case of a window of 100 ms or more of which the audio track covers a sliver.
3. **No audio decode is asked for a length that rounds to no sample** (`rounds_to_no_pcm_sample`: under half a sample at
   16 kHz, so 31 microseconds or less). The media adapter refuses it before FFmpeg runs, for a speech chunk and for an
   evidence clip alike, so a decode of zero length cannot be asked for. Rule 1 keeps a speech chunk from ever meeting that
   refusal; the `audio` command answers it as `INVALID_ARGUMENT` with its own remediation. The rule follows FFmpeg's
   rounding on purpose: FFmpeg cuts by the count of output samples rounded to the nearest, so a range of 32 to 62
   microseconds rounds to one sample, was answered with one, and stays answered. Refusing every range under one whole
   sample (63 microseconds) would not depend on where the tool rounds, and was not taken (the maintainer's decision of
   2026-10-08: refuse only what was wrong), because it would refuse requests that were answered correctly.

All three rules are the domain's, applied in the use cases and, for the third, again at the decode boundary. 100 ms is the
figure under which whisper.cpp itself decodes nothing (ten frames of spectrogram, "input is too short"), so no chunk that
could have produced a word is skipped; and the rules stand in front of every recogniser, so they also cover a recogniser a
user installed, which no review covers. A range that is all gaps is a run that heard nothing (section 7): it commits a
revision with no new segment and `no_speech_recognised`, and exits 0, where such a range could fail as `MISSING_CAPABILITY`
or be recognised as another range before.

**No new identifier.** The short chunks are stored under the two existing outcomes and counted under `silent_chunks_skipped`.
A separate outcome or warning would be more exact and was not taken: both are stored in the revision record, where every
earlier release decodes an unknown value as damage (`INTEGRITY_FAILURE`), so a session holding one short chunk could no
longer be read after a roll back (the cost L-130 already carries for one case); and nothing a caller does differs between a
quiet tenth of a second and a short one. The cost is that `silent` and `no_audio` each name two conditions, and the fixed
sentence of the warning ("no audible signal") is loose for a short loud chunk; the contract and the schemas' descriptions
say so. Field names and shapes of v1 do not change (three descriptions do).

**Not changed:** the chunk plan, the range flags of `transcript retranscribe` (no minimum is added: a short range is
answered, not refused), the silence rule, the decode's arguments, the pinned whisper.cpp (its re-pin stays with the FFmpeg
refresh, L-132) and the recognition key of a job.

**Checkpoints.** A resumed job judges the floor before anything it stored. For a window under 100 ms the only checkpoint
that is reused is the gap rule 1 gives; one that an earlier version stored with recognised output, or as silent with a
decoded range, is discarded and counted as such, and the chunk becomes the gap. Otherwise a job resumed across the upgrade
with a recogniser the user installed (whose output is not re-verified) would have brought back the answer the rule removes.

**What `audio` changes.** A range of 31 microseconds or less was answered with a clip that held a filter frame of
seconds and reported as a success; it is now refused. That is the one request whose answer was wrong. Where such a range
decoded to nothing (at the end of a clip, or on the audio-only fixture) its answer was `INVALID_SOURCE` and is
`INVALID_ARGUMENT` now: one published code replaced by another, for this request only. A range of 32 to 62 microseconds
keeps its answer, a clip of one sample. The cost of following the tool is that rule 3 is right only while FFmpeg rounds a
length to the nearest sample at the 16 kHz output. That was measured with FFmpeg 9.0 on Windows (the corpus clips and WAV
sources of 8 to 96 kHz: 31 microseconds is no limit, 32 is one sample, whatever the source's rate) and with the reviewed
managed build (FFmpeg `n9.0.1-11-ge47273f4d9-20260831`, hosted run 37719064583 of 2026-10-08: the three opt-in tests passed). The opt-in tests that run a real
FFmpeg pin 31, 32 and 62 microseconds; they are the only check of it and the one to run when FFmpeg is refreshed (L-132). A bound
after the decode (no more samples than the range and one) would make the rule independent of the tool; it is a follow-up,
not part of the third candidate (L-141).

## 2026-10-10 note: a chunk whose answer cannot be used is a recorded gap, not a failed run (#353)

**Proposed for the maintainer to confirm by merging this change.** It supersedes the part of section 2 that failed a chunk when more than a quarter
of its segments were rejected and the part of section 8 that made any such chunk fail the run, and it amends the 2026-10-04 note's last
sentence (the failure of "a chunk whose segments mostly do not fit their audio ... remains the only signal of a recogniser answering with
garbage for a whole run").

### What happened

(Issue [#353](https://github.com/smormah/vsift/issues/353); known limit L-145, deleted from the register when `0.2.1` was published.) The first real recording tried with the stable `0.2.0` (a 34:36 English screencast of slides and live coding, one speaker, long pauses while
the speaker types) failed as `MISSING_CAPABILITY`, step `output_validation`, reason `malformed_output`, after 65 of 83 chunks were saved.
Nothing was committed. The cause was one 30-second chunk, 27:05 to 27:35, which held a few segments of which one was rejected. Three
defects stacked:

1. **One unusable chunk failed the whole run.** The 82 usable chunks were thrown away, and because the chunk fails the same way every time, a resume
   could never get past it.
2. **The quarter rule weighed nothing in a sparse chunk.** With three or fewer text segments, one rejected segment is already more than a quarter,
   so a chunk was failed for having a single rejection beside any number of kept segments. The note of 2026-10-04 says a long run hides a
   rejection "because one rejected segment among many is under the quarter threshold"; that holds for dense speech and not for a recording with pauses,
   where whether a rejection is a warning or the loss of the transcript depended only on where the chunk boundaries fell.
3. **The failure did not say what failed.** The code is `MISSING_CAPABILITY` and the capability was present; the remediation was the #274 text (retry with a
   larger range, then reinstall whisper.cpp), which cannot help; the failure named no job, chunk or time; and the job stayed `resumable: true`.

The same audio transcribed when the chunk was cut five seconds earlier or later, and the rest of the recording, about 150 other chunk windows, transcribed.

### The decisions

**1. A chunk whose answer cannot be used is a recorded gap, with an outcome of its own.** `AsrChunkOutcome::Unusable`, stored and presented as `unusable`.
A chunk becomes one when the output rules refuse its answer as a whole: every text segment rejected, two or more rejected of fewer than four, more than a quarter
of at least four rejected (decision 3), or a structural fault (out-of-order segments, a score outside 0 to 1, oversized output). It is a decoded chunk, so it records its decoded range like a
silent one. It is never recorded as `silent` or `no_audio`: those say nothing was there to recognise, which would be false of speech the
recogniser could not place, and a search would report the window as "no speech" instead of untranscribed. The merge treats it as a chunk that heard nothing, so
speech that a neighbour heard in the overlap is kept. The run counts such chunks under a new warning, `provider_chunks_rejected` (count of chunks, first chunk
ordinal).

**2. A run fails only when most of the chunks the recogniser answered are unusable.** `unusable_chunks_end_the_run`: more than half
(`UNUSABLE_CHUNK_SHARE_DENOMINATOR = 2`). It was chosen like this.

- *More than half,* because what the rule is for (a recogniser that answers with garbage, such as one run on audio it cannot read) fails most chunks, and a real
  recording with pauses fails few: 1 of 83 here. A broken recogniser is also caught by the check VSift runs on a reviewed clip before it touches the user's video.
- *Chunks that were never given to the recogniser do not count.* Silent chunks, chunks under 100 ms and chunks with no audio say nothing about it. A recording that is
  mostly quiet is judged by the few chunks that had speech.
- *A strict majority.* One bad chunk of two is a partial run: the other chunk was answered by the same recogniser, build and model on audio of the same recording, which
  shows it works, and the one unproven chunk is reported as a gap. Every answered chunk unusable always fails, so a lone chunk that cannot be placed (a short range)
  still fails as it always did, and the failure says why.
- *The verdict is known as soon as it cannot change,* so a recogniser that answers with garbage is not run to the end of a long recording: the run stops when the
  unusable chunks are more than half of the chunks answered plus all that remain. The result is the verdict the full run would give, reached sooner.
- *Consecutive failures were considered and not taken as a second rule.* A stretch of typing or music can have several unusable chunks in a row, and chunks overlap by
  five seconds, so adjacent chunks are not independent samples; only the share of answered chunks separates a broken recogniser from such a stretch.

**3. The quarter rule judges a share only where a share means something, and the cut-over is monotonic.** `MIN_SEGMENTS_FOR_REJECTION_RATIO = 4`. With four or more text
segments the rule is exactly what it was (more than a quarter rejected makes the chunk unusable), so a chunk of dense speech is judged as before and every chunk that
passed before passes the same way. With one to three text segments **at most one rejected segment is tolerated**: it is dropped and counted under
`provider_segments_rejected`, and the others are kept; two or more rejected, or every text segment rejected whatever the count, make the chunk unusable. The allowance of one
is what keeps the rule monotonic across the minimum. Tolerating any number of rejections below four (failing only a chunk of which all were rejected) would keep two rejected
segments among three and fail the same chunk when a valid fourth segment was added (two of four is over a quarter): more evidence would make the chunk worse. "At most one,
then a quarter" has no such inversion: for every segment count from one to sixteen, a usable chunk stays usable when a valid segment is added, and an unusable one stays
unusable when another segment is rejected or a rejected one is added. A property test checks every pair of counts up to sixteen against the rule in closed form. *Why four:*
below it a share means nothing (one rejection beside two kept segments is a third), and four is the smallest count from which the quarter rule alone agrees with the
allowance for every count above it (one rejection of four is exactly a quarter and is tolerated; a search over the counts in a test finds that four, and no smaller number, is
that point). A segment with only whitespace or a marker such as `[BLANK_AUDIO]` is removed
and counted as a marker, not a rejection, and is not a text segment. The reasons a segment is rejected (empty or reversed range, start at or after the audio's end, an end
beyond the padded window, outside the source) are unchanged.

**4. A run with gaps is `partial`.** The revision is committed. `transcript retranscribe` and `job resume` answer `status: partial` (exit 0, as for a search with gaps),
the envelope's `coverage` lists the gaps as `<from_us>-<to_us>` with the reason `untranscribed_range`, and the data gain `untranscribed_ranges` and
`revision.local_asr.unusable_chunks`. A gap is the part of an unusable chunk's window that no neighbour's window transcribed or found silent. The result lists the whole gap,
because it states what **this run** did not transcribe. A later `search` of the revision lists less where text was kept in a gap (decision 7): the coverage rule is shared with
the search and never counts an earlier revision's windows inside a window this run examined, so a replaced part is never reported as covered, but it does count text the revision
kept as transcribed. The result's list and the search's list therefore differ exactly where kept text lies, and the warning says so. A run with no gap is presented exactly as
before: status `complete`, `coverage` null, none of the new members.

*Why the reason is the published `untranscribed_range` and not a new value.* It is honest (the range has no transcript), it is the reason a search gives for the same
range, and the agent skill copies reasons from results into its handoff from a closed list, so a new reason would break an agent that follows the skill as released. What is
specific to this cause is in the data, the chunk outcome and the warning.

**5. The failure says what is true, and a job that cannot succeed is not resumable.** When a run fails because most answers were unusable, the code stays
`MISSING_CAPABILITY` (a published code does not change within v1; the remediation carries the fix). The remediation keeps the first sentence ("failed at the
`output_validation` step (`malformed_output`)"), then names the reason (`too_many_rejected_segments` or the structural one), how many chunks of how many had been answered
when the run stopped, and the first by position, by `H:MM:SS` and in microseconds, the unit of `--from` and `--to`; the envelope's `affected_ids` names the job.
For rejected segments it says the tool works (VSift's own check passed before the run) and then says only what the numbers establish. With **more than three** chunks
answered (`FEW_ANSWERED_CHUNKS = 3`; most of many answers unusable is a statement about most of the speech the run covered, not about one stretch; the run's range, not the recording, is what it can speak of) it says that most of the speech the run covered could not be
transcribed reliably and tells to use a transcript the user has with `ingest --transcript`. With **three or fewer** answered (the run cannot tell a bad stretch from a bad
recording, and a different range cuts the audio at other points, which changes what a chunk contains) it says that this stretch of the recording could not be transcribed
and tells to try a slightly different range with `--from` and `--to`, or the same transcript. Neither text says that another range will not help (no run has established
that) and the second says only that it may. For a structural fault the recogniser itself is the suspect and the reinstall step
stays. The job ends as `failed` at once, so `job status` says `resumable: false` (`resumable_reason: failed`) and `job resume` refuses; the same command run again starts
the job anew. Before, it stayed resumable until the poison rule's third identical failure, which a resume could only repeat. The setup check's verification of the built-in
clip has its own text for every reason, which names no chunk, range or `--from`/`--to` (the clip is whole and reviewed; the tool is the suspect) and ends with the reinstall step.
The model identity is checked before the verdict on the answers, so a recogniser swapped during the run is reported as `model_changed` (which a retry can fix) and not as
unusable answers (the answers of two models are not the evidence of either).

**6. Checkpoints keep a verdict, not the refused answer.** A job's checkpoint for an unusable chunk is a new kind, `unusable` (decoded range and reason), so a resume neither
asks the recogniser about the chunk again nor brings a refused answer back. A `recognised` checkpoint is unchanged: stored output that the rules now reject is still damaged
or forged and is discarded and recognised again (S-08). A checkpoint of the new kind that a release before this one finds is an unusable checkpoint to it, which it discards
and redoes, so it is safe to roll back.

**7. An unreadable part keeps the text the session already had there (refined after a second review).** (A decision for the maintainer to confirm.) A range retranscription replaces whole segments of the
newest revision with what the run transcribes. When the run could not read part of its range, replacing the old segments there would delete text the session had, and the
user who asked for a better transcript would end up with none for that stretch: a bounded retranscription of 10 to 65 s over an imported transcript with cues at 5, 12, 40
and 60 s, whose first chunk (10 to 40 s) is unusable and whose second (35 to 65 s) is read, would lose the cue at 12 s. **The rule, in one sentence** (`EarlierTextRule`): a segment of the
superseded revision that lies in the replaced range is **kept**, whole and with its original provenance and `carried_from`, when it reaches into a part of the range the run could not read (a gap, decision 4)
and none of the text the run itself wrote overlaps it; every other segment in the range is replaced, and a segment outside the range is carried as always. So the cue at 12 s is kept, the cues at 40 and
60 s (inside the part the second chunk read) are replaced by what it heard, and the cue at 5 s was never in the range.

*What this decides, and why.* The first version of the rule kept only a segment wholly inside a gap, and a review found that a cue that crossed the gap's edge by a single microsecond was deleted, nearly fifteen
seconds of it in audio nobody read again. The edge of a gap is the edge of a neighbouring chunk's window, so a sentence there is read only in part, and a run replaces what it read in full and no more. Three cases follow.
(i) The run's own text overlaps the segment: the run has heard the same words, and its text replaces the segment, as it replaces any other (the overlap is strict: text that only touches the segment does not replace it).
(ii) The run read the audio past the edge and found it quiet or empty, and wrote nothing over the segment: the segment is **kept whole**. The alternatives were to drop it, which deletes text on the strength of the edge of a
window beside an unread one (the chunk overlap exists so that a neighbour answers for a sentence at an edge, and here the neighbour is the unread one), or to keep it by a fraction or a tolerance, which is a number with no derivation and a
cliff at it. Keeping errs towards the text the session had; the cost is that earlier text may remain over audio a run read as empty, which only a run that reads the whole of it can settle. (iii) The segment lies wholly where the run
read: it is replaced, by text or by silence, as before. The rule has one known cost: where the run's own text overlaps a segment that is mostly in the gap (a fragment of its tail heard by the neighbour), the
head of the sentence is lost with it; the alternative, keeping both, repeats the words.

The rule is the domain's, applied by the use case that builds the revision, by the revision's validation (so a stored record cannot place a carried segment where the rule would not, and cannot drop one where it would
keep it), and by the coverage; and it applies to a whole-source retranscription over an earlier revision as to a bounded one. What is said about it: the result lists the **whole** gap as not
transcribed by this run (`untranscribed_ranges`, the envelope's `coverage`), the warning says what the rule is (earlier text that reaches into the gap is kept whole, unless this run's own text overlaps it; any other
words said there cannot be found), and a `search` of the revision counts the kept text as transcribed (so for the example above it lists 10 to 12 s and 14 to 35 s, not 10 to 35 s). A run that could not read a chunk also no
longer claims `no_speech_recognised`: that statement is about the whole range, and the run has not heard that there was none.

**8. A part some run could not read stays untranscribed through every later run, and the revision records it where that matters.** (A decision for the maintainer to confirm; it adds an optional member to the stored record, so it is
stated here as a change to the record and not only to a search.) A revision keeps the provenance only of the runs whose text it carries (`inherited`). A second review showed what follows: after a run leaves 10 to 35 s unread, a
later run over 0 to 8 s carries the earlier text from the whole-source run (or from the imported file), whose windows, or the file's whole source, were then counted over the part the intermediate run had left, so a search
said the whole source was transcribed. The run that left the part is not in the later revision (it may have no text to carry), so nothing in the record said so. **The rule** (the module documentation of the coverage): a revision
covers an instant only where it holds a segment or a run it still records read the audio, and an earlier run's window is never counted inside a range a later run replaced, nor inside a part the superseded revision did
not itself cover. To make the second half computable, **a spliced revision records the parts its superseded revision did not cover, outside the range it replaced, that a window or file it carries would otherwise be counted over**
(`TranscriptRevision::carried_untranscribed`, the optional record member `carried_untranscribed`, at most 1,024 ranges; where there would be more, the nearest on each side of the replaced range are joined, never across it, which marks
more untranscribed and never less).

*Only what is needed is recorded* (a third review found that the first version recorded all that the superseded revision left untranscribed, including parts no run ever examined, and so wrote the member for chains that never had an unusable
chunk, such as one range retranscription after another with a gap between them; the previous release reads such a record as damaged, which the rollback statement below denied). The member is a mask over what the carried windows and files claim, so
a part that nothing carried claims needs none: a window claims only what a run examined, and a part some run examined and the revision does not cover was left by a run that could not read it (an unusable chunk), or is masked by a record
that exists for such a part. A chain that began with a range, or whose runs are apart, or in which every chunk was read, records nothing and is written as it always was. A test checks both halves over every chain of up to three retranscriptions from a grid of
ranges and chunk answers from five starting points (two that began with a range, one whole-source run with an unusable chunk, one without, one imported file): a chain with no unusable chunk never has the member, and a search says the same as it would
with everything recorded.

It is validated when a record is read (in order, merged, inside the source, outside the replaced range). Records written before this change have none, and are read as they were, with the coverage they had: the derivation never trusts an absent
list to mean "covered". The coverage can still understate (a run none of whose text a revision carries is not counted), never overstate; a test over those chains checks by an independent count that no second is claimed that no recorded run read.
**Rolling back:** a record with the member is read as damaged by `0.2.0` and earlier, and only a session whose chain holds an `unusable` chunk has one. *(Amended 2026-10-11, #359: also a session whose chain holds a stretch of words that no segment holds, because the member is written for such a stretch under a window or file a later revision carries; see the note of that date.)*


**A swapped recogniser and a resumed job.** The recogniser's identity is read before the first chunk and after the last (and, now, before a failure on the answers is reported), not before each chunk, so a swap during a run is
detected when the run ends. Checkpoints written after the swap are stored under the recognition key of the model the run started with, so if the original model is put back and the job resumed, they are reused: a
`recognised` output of the swapped model would be committed under the original model's provenance (a limit of the checkpoints from before this change), and an `unusable` verdict of it makes the resumed run fail as
unusable answers, ending the job as failed, after which the same command starts it afresh and works. Not changed here: a per-chunk identity check hashes the model for every chunk, and ending the job on `model_changed` changes
a published behaviour; it is listed for the register. *(Superseded 2026-10-17, #361: the identity is now read after every answer; see the note of that date.)*

### What does not change

The chunk plan, the 100 ms floor, the silence rule, the other warnings, the field names and shapes of v1 (this adds optional members), the failure codes, and the
verification of the built-in clip.

**What a worker supervisor sees (`job run`, `job batch`).** A `retranscribe` step reports the revision it committed and the job behind it, and nothing about that revision's
gaps: its status is `complete` and its `coverage` is null even when some chunks of its run were unusable, and so is the request's. This is deliberate for 0.2.1, to keep the
worker schema unchanged, and it means a supervisor that reads only `job run` is **not told** that part of a recording was not transcribed. It can tell by reading the
revision the step names: `transcript get --revision <revision_id>` shows the warning `provider_chunks_rejected` and the count of chunks with an unusable answer
(`revision.local_asr.unusable_chunks`), and a `search` of the session lists the ranges. `transcript retranscribe`, `job resume` and the other direct commands do answer
`partial`. A test pins the step's shape (`worker_contract`), and the destructuring in it stops compiling if a member for the gaps is added, so the change is made on purpose,
with the schema and these words, in a later release. *(Amended 2026-10-17, #362, for `0.2.2`: the step now uses the members it already had: it is `partial`, and its
`coverage` is the envelope `coverage` `transcript retranscribe` gives for the same revision; the test above was replaced. ADR 0021, note of that date, has the
detail and the rolling-back statement.)*

### Rolling back

A revision that holds an unusable chunk stores the outcome `unusable` and the warning `provider_chunks_rejected`, which every release before this one decodes as damage
(`INTEGRITY_FAILURE`), as L-130 records for a trimmed end, and a revision spliced from one that left a part some run could not read, under a window or file it carries, stores the member
`carried_untranscribed`, which those releases read as damage too. **Only a session whose chain holds an `unusable` chunk has such a revision** *(amended 2026-10-11, #359: or a stretch of words that no segment holds, which a revision also records as `unplaced_ranges`; see the note of that date, whose rollback statement is the one to read)*: the member is written only for a part such a chunk left (decision 8), and a chain that
never had one, such as one range retranscription after another, is written byte for byte as before and is read by the release before. Every other revision is written as before. A run that had such a chunk would have
failed on the release before. Use the newer version, or discard the session.

### Evidence, and what is not proven

Tests at the lowest layer that shows each rule: the domain (segment-count boundaries and the monotonic rule for every count up to sixteen, empty text as a marker, the
strict-majority threshold and its edges, a run's gaps, `EarlierTextRule` over a table of earlier segments (wholly in the gap, a microsecond past its edge, across it over no
text, overlapped by the run's text by a microsecond, touching it, wholly in what was read, outside the range, across the range's edge), coverage of an unusable window and of a
replaced one, text kept across a gap's edge and covered, an earlier window not counted over what the superseded revision left untranscribed and the record's validation, the
span arithmetic), the application (one chunk of ten, exactly half and more than half, early stop, silent chunks not counted, one of two, the job failing at once and not resumable,
a resume that does not ask again, the review scenario of text kept in an unreadable part, no `no_speech_recognised` beside an unusable chunk, a model swapped during the run, and
chains of runs: the review's whole-source chain and the same chain over an imported file, three runs with different unread parts, a later run that reads the unread part, a chain
with no unread part, the microsecond straddler, the run's own text over a straddler, and every chain of up to three retranscriptions from a grid of ranges and chunk answers from
three starting points against an independent count of what was read), the checkpoint and revision records (round trips, damaged records, a record of kept text and the same record
with the chunk changed, a record of a chain with its list of untranscribed parts and the forged forms of it), the contract (the partial result, the kept text listed as not
transcribed by the run, the unchanged complete result, the failure's prose on both sides of the three-answer boundary and for the setup check, a worker step pinned as
`complete`, every schema; the failure and partial examples are produced by the application's own run over a stand-in recording, not written by hand), and the human output with
snapshots.

**Not proven:** no real recording was used (the recording is commercial and cannot be shared); the tests build the shape from recorded-style provider output. Which kind of
segment whisper.cpp returned for 27:05 to 27:35 (empty, reversed, or at or after the audio's end) is unknown, and the fix does not depend on it: with a single rejected
segment beside kept ones it is kept out, and with only rejected segments the chunk is a gap. The three constants (`MIN_SEGMENTS_FOR_REJECTION_RATIO`,
`UNUSABLE_CHUNK_SHARE_DENOMINATOR`, `FEW_ANSWERED_CHUNKS`) are proposals, chosen as above, not measured on a corpus of real recordings (the follow-up issue on real media in
the test set stands). The kept-text rule has no test over a real decode: the engine's opt-in tests that decode real speech do not exercise it. The chain test's count of what was read is the author's
reading of what a run read, independent of the code it checks but not of the rules; and no session written by `0.2.0` with several revisions was read by this code, only the rule that a record with no
`carried_untranscribed` is read as before. The rule's choice for text over audio the run read as empty (kept) is a judgement, not a measurement.

## 2026-10-11 note: merging chunks can no longer drop speech at a seam, and words that no segment holds are reported (#359)

**Proposed for the maintainer to confirm by merging this change.** It supersedes the claim, in the 2026-09-25 note and in the merge's own comment, that a segment cut by a chunk edge may be
replaced by a neighbour's segment that spans its midpoint "so speech is never lost" (a segment that spans the midpoint can end before the cut one does), and it adds to section 3 (the seam
merge). It is meant for the second candidate of `0.2.1`; `0.2.0` and `0.2.1-rc.1` are affected. *Revised in the same change after two independent reviews: the guard is on the union of the
segments and not on each, the claims about "nothing lost merging as before" are replaced by what is true, an empty range no longer marks a stretch, and the stretches are bounded fast and printed bounded;
each is said where it comes. A second round added: a stretch is cut to its chunk's window by the one definition that a stored revision also applies (a run whose audio began a frame before its window no longer fails at the end), the repeat rule can drop a copy that the guard exposed to it, the exact rollback reading, and the disclosure that the simulation's figures are not reproducible from the repository.*

### What happened

(Issue #359.) On two real recordings, which stay on the maintainer's machine (a 17:34 spoken walkthrough, 42 chunks, 171 segments, and the 34:36 lecture of #353),
a sentence broke off at the end of one chunk's last kept segment and resumed seconds later in mid-phrase, with no warning, while `search` reported the whole video transcribed. In the first row of the
report: the earlier chunk (window 0 to 30 s) ends with a segment 22.32 to 29.50 s, which ends exactly 0.5 s before its window does, so the edge margin (`SEAM_EDGE_MICROS`, 0.5 s) does not call it cut; the later
chunk (window 25 to 55 s) starts with 25.00 to 32.44 s, which starts at its window's edge and so is cut. Rule 2 asks whether the earlier chunk has an uncut segment that spans the cut one's midpoint
(28.72 s); it has, so the later segment was dropped whole and the earlier one kept, and the 2.94 s from 29.50 to 32.44 s, past the end of the earlier segment and in audio the earlier chunk never heard
beyond 30 s, were in neither chunk's output. The mirror at a right edge is the same with the roles swapped. Rule 1 could do the same (a copy is dropped when its owner has *any* segment that overlaps it, however little).
**The cause is inferred** from the timings in the report and from the code: the raw output of the chunks concerned is not available. It is reproduced, though: the issue's own timings, run through the merge as it was, give
exactly the loss the report names (the new test fails on the old rules), so the mechanism is established even if the recogniser behaviour that produced those timings is not.

A second thing in the same report: rejected segments (`provider_segments_rejected`: 3 of 264 and 8 of about 179 recognised segments on the two recordings) are dropped with a count and no time, so each leaves a
possible hole that no result reports.

### The decisions

**1. A guard on rules 1 and 2: dropped segments are restored until the union of all the validated segments has no hole beyond the tolerance.** The maintainer's notes recommended, for a patch release, Option A (a neighbour segment replaces
a cut one only when it also reaches the cut segment's far end within a small tolerance, with rule 3 trimming the repeated leading words) over Option B (decide ownership by time and keep only the later
segment's words after the earlier one's end). **Option B was not taken because the data it needs are not kept**: a `ProviderToken` holds a token's kind and probability and no time, so the words after a
given instant cannot be told apart in a segment (whisper.cpp's own output has an offset for each token, which the adapter does not read and the checkpoint does not store; reading and storing them is a larger change to an
adapter and a stored checkpoint, and trusting per-token times a larger risk, for a patch release). **Option A is realised in its global form.** Its local form (look at the one neighbour segment that was chosen) would still have to be
backed by a check of everything kept, since that neighbour may not be all that covers the cut segment, and rule 1 drops by a different test altogether.

*The guarantee is on the union, and not on each dropped segment* (the first version of this change judged each dropped segment, and a review showed that the tolerance then stacks). Two dropped copies that each leave the
tolerance uncovered, at ends that face each other, leave twice of it: chunk 0's 20 to 27 s kept and 27.5 to 29 s dropped, chunk 1's 25 to 27.5 s dropped and 28 to 33 s kept, leave 27 to 28 s uncovered, a hole of 1 s in speech that
both chunks wrote words for, and every segment passes a per-segment test. A guarantee on the union cannot stack, and it implies the per-segment one (a segment lies inside the union). So: the stretches of the union that no kept
segment covers (the holes) are taken left to right; for a hole longer than the tolerance the dropped segments that overlap it are taken the most overlapping first (then by start, end, chunk and position), each restored if it
overlaps a remaining piece of the hole that is still longer than the tolerance, until none is left (`restore_lost_speech`). The dropped segments over a hole cover it entirely, so the loop always ends within the tolerance, and
it restores whole segments and as few as that order needs (two copies of the same speech are not both restored). Its properties, each held by a test:

- **No stretch of the union longer than the tolerance is covered by no kept segment**, and so none of any one segment. Over generated layouts (up to five chunks of the R0 plan, segments hugging the window edges, rejected segments of
  every kind among them) it holds, the merge invents nothing and keeps start order (`no_layout_of_chunks_loses_speech_at_a_seam`; run 40 times with fresh seeds in this review round, 40 of 40 passed). A fixed sweep over the same
  layouts (`the_generated_layouts_reach_the_guard`) shows that the guard acts in a real share of them and leaves a real share alone. The stacking layout above is a test of its own
  (`the_tolerance_does_not_stack_into_a_longer_hole`), and four mutations of the guard (a restoration not counted as covering, the order reversed, the list not sorted, the clip to the source of a stretch removed) each fail a test.
- **Against a frozen copy of the merge as it was** (`asr/previous_merge.rs`, rules 1 to 3 as at `52bc325`), the property is: where that merge left no hole beyond the tolerance, this one gives the same segments and warnings; where
  it did, and the repeat rule (rule 3) does not act, this one keeps every segment that one kept, in the same order, and only adds. **Where rule 3 acts that is not so** (the guard can expose a segment to it that the old merge kept: the point on rule 3 below). The generator of that property gives every segment words of its own, so rule 3 never acts in it; a second property, with a vocabulary of two words so that it does, checks the true and weaker statement: before rule 3 no stretch of the union longer than the tolerance is in no kept segment, rule 3 drops only a segment whose words a kept segment repeats, and so every stretch longer than the tolerance that is left in no kept segment after it is time covered by segments that it dropped as repeats (`with_repeated_words_every_hole_is_time_whose_words_a_kept_segment_repeats`; `the_repeated_vocabulary_layouts_reach_the_repeat_rule` shows that its layouts reach rule 3). (The first version of this change claimed "a run that lost nothing merges exactly as before" and tested it against itself, which proved nothing.)
- **It judges by time and not by words, and that costs repeats.** A copy whose words the kept neighbour also wrote can be restored because its time is not covered, and then the same words stand twice where nothing was lost
  (`a_copy_that_the_kept_neighbour_also_wrote_can_stand_twice`: the two chunks disagree by a second on where "the file and save" ends). A reviewer's word-level simulation of synthetic speech (1,500 runs of its mild setting, exact words with pauses in 12 per cent of the speech, run again on
  this code; **the simulation is not in the repository and not reproducible from it, so these figures are the reviewer's and not a measurement of real speech**) gives lost words 5,931 before and 97 now, and duplicated words 516 before and 1,923 now; in the 451 runs where the earlier merge lost no word the output still differed in 74 (16 per cent), and in its noisy setting (5 per cent of the words misrecognised,
  timing jitter; lost words 6,351 and 118, duplicated words 2,275 and 7,066) in 158 of 409 such runs (39 per cent); the per-segment version of the guard gave 2,261 duplicated words in the mild case. **The trade is made on purpose: a repeat is visible, a hole is not.**
- **Rule 3 limits what it can undo.** Rule 3 compares only the last kept segment of the earlier chunk with the first kept segment of the later one, so a restored segment outside that pair is never trimmed, a repeat that differs by
  a word is never found (the issue's point 3, not done), and its containment test can drop a restored copy that carries new time (`the_repeat_rule_can_still_drop_a_restored_copy_that_carries_new_time`: "well yes yes okay" from 22.32 to
  29.5 s beside "yes yes" from 25.0 to 32.44 s loses 29.5 to 32.44 s; the merge before lost it too). **The guard can also expose a segment to rule 3 that the old merge kept** (`the_guard_can_expose_a_segment_to_the_repeat_rule_that_the_old_merge_kept`): chunk 0 (window 0 to 30 s) has 20.0 to 26.9 s "one two three" and 27.0 to 29.5 s "alpha beta gamma", chunk 1 (25 to 55 s) has 28.0 to 33.0 s "beta gamma"; the old merge keeps 20.0 to 26.9 s and 28.0 to 33.0 s and leaves 27 to 28 s in no segment; the guard restores "alpha beta gamma", and rule 3 then drops "beta gamma" because its words are inside it, so the hole becomes 29.5 to 33.0 s (3.5 s) although no word is lost. The time hole can therefore grow where no word is lost, and "only adds" is a statement about where rule 3 does not act. Extending rule 3 to every overlapping pair that involves a restored segment is **not done here**; it is registered, and decided after
  the real-recording check.

**The tolerance, `SEAM_COVERAGE_TOLERANCE_MICROS`, is 0.5 s, the edge margin.** (The constant's rustdoc has the derivation, which is an upper bound for one configuration and not a proof that the value is right for real speech.) The earlier chunk's
segment that stands for a cut one is not itself cut, so it ends at least one margin before its window's end `W`; whatever the dropped segment carries beyond it is left for at most the tolerance, so it ends no later than
`W - margin + tolerance`. That is at or before `W`, the audio the earlier chunk heard too, exactly when the tolerance is at most the margin; one microsecond more would let a segment that runs past `W`, into audio only the later chunk
heard, lose the part beyond it. So for this configuration the margin is the largest safe tolerance. A smaller value would be as safe at the window's edge and would restore more copies that differ by timestamp noise; **whether half a second
is the right amount of that noise for real speech has not been measured.** A test finds the largest tolerance for which two chunk layouts lose nothing beyond a window's edge by binary search over the R0 plan, at both edges
(`the_tolerance_is_the_largest_that_never_loses_speech_beyond_a_window_edge`); it checks that the code's arithmetic agrees with the derivation, and a change to the margin moves it, but it does not check the choice. A second test
holds the boundary (exactly the tolerance is left, a microsecond more is restored). The overlap (5 s) does not enter the bound. **What it costs:** up to half a second at the end or start of a dropped copy can be words the kept segment's
recogniser did not write down (one word at a normal speaking rate), with no sign; the old rules lost that and everything after the neighbour's end with it. The 0.58 s hole of recording A (one missing word, which the screen showed) is of
that size, which is why the tolerance is stated as the size of what is knowingly left and not as zero: zero would restore nearly every copy, because two recognisers' ends for one sentence are rarely equal, and the repeats would swamp the reader.

**2. Words that no segment holds are reported with their time, without calling the run partial.** The options weighed (the contract is additive only and the frozen skill copies gap reasons from a closed list, so
the published `untranscribed_range` is reused and no new reason word exists):

- **(a) Every uncovered rejected stretch is a coverage gap and the run is `partial`.** One channel, the same as #353, and the skill already handles it. But rejected segments with words are routine on real
  speech (both recordings had some), so `partial` would be the usual answer to a transcription and a status that is nearly always set says little; and a stretch is an upper bound (below), so the alarm is out of proportion. A re-run gives the same.
- **(b) The run stays `complete`; the stretches are listed with their times in a new optional member, and a search never counts them as transcribed.** The user of `retranscribe` is told where, once; the
  place where an agent reads "no hit" as "not said" (`search`) is where the stretch is untranscribed and the result `partial`. **This is what is implemented.**
- **(c) A duration threshold.** Used inside (b): a stretch no longer than the tolerance is not recorded. The figure is the one the merge already leaves uncovered at the end of a kept copy (it would be inconsistent to report half a second
  of rejected words while leaving that much of a kept segment silently), so no second constant has to be defended; it is a convention for consistency with the guard and **not a measurement of how long junk is**. It removes the stretches of
  a few hundred milliseconds that make up most of what "junk" would be, and not longer ones; a lost word of that length is not reported.

*What a stretch is.* A rejected segment names a time its audio cannot hold, so it cannot say how long its words took. The recogniser wrote its segments in order, so words that start at the segment's start end before the next segment it
wrote begins: the stretch runs from the segment's own start (never before it, whatever its end says) to the next segment's start in provider order, a marker or another rejected segment included. It is an upper bound, not a measurement. It is
listed only when the segment has a letter or digit in its text (punctuation is not a word), has a range that is not empty, starts inside its chunk's audio and is followed there by another segment. **An empty range (start equal to end)
is count-only** (the first version marked a stretch for it, and a review showed what that does: recognisers are known to write text for silence, and a stretch for such text at the start of a chunk that speaks only from 20 s would list 20 s as
untranscribed and turn the search `partial`; **whether whisper.cpp writes it with an empty range has not been checked on real output**, so this is a decision made to avoid that alarm, and its cost (words in such a segment are dropped with no sign beyond the count) stays registered, L-158; an empty range says nothing about where its words lie). **A reversed range (end before start) keeps its stretch, from its start**: a segment that gave a start and a faulty end is placed by the start it
gave, never earlier (the first version took the earlier of the two times, and a rejected segment starting at 12.5 s with an end of 0.0 s then marked 0 to 5 s and 7 to 20 s, the first before its own start). Other rejected kinds with
a positive range (an end beyond the padded window, a range outside the source) keep the stretch, clipped to the source and to the chunk's window. The kinds that stay counted only (no word, an empty range, a start at or after the audio's end because the
recogniser works in a window padded to 30 s and a time after the audio's end is a time in the padding, nothing after it inside the audio) are **a limit and not a claim that nothing was lost**. Two limits follow from "up to the next thing
the recogniser wrote": a chunk's last segment has nothing to bound it, and a stretch to the audio's end would list a silent tail as untranscribed, so it is count-only, though what lies at a chunk's end is also in the next chunk's first seconds
**only when there is a next chunk and it was not silent or unusable** (not for the last chunk of a run); and the bound has a cliff (a next segment 0.1 s before the audio's end gives a stretch of almost all that is left of the chunk, one at or
after its end gives none). Each kind, and the cliff, is a test (`each_kind_of_rejected_segment_leaves_the_stretch_it_can_or_none`, `what_follows_a_rejected_segment_bounds_its_words`, `a_rejected_segment_near_the_audios_end_is_bounded_only_by_what_starts_inside_it`, `a_stretch_never_leaves_the_source`).

*What is recorded and where.* `merge_chunks` returns the stretches, less what any kept segment of any chunk covers, where what is left is longer than the tolerance (`MergedTranscript::unplaced`, at most 1,024; where there would be more
the nearest are joined, which marks more and never less, with a join that sorts the gaps and does not search the whole list for each join, because the first version's took minutes at tens of thousands of stretches: 5,000 took 1 s, 20,000 took 17 s and 65,000 took
185 s in a test build; it is tested against the search it replaced and by a time-bounded test over 200,000 spans and a merge over about 1,900 raw stretches). They are stored on the revision (`TranscriptRevision::unplaced`, the record
member `unplaced_ranges`), validated on reading (in order, merged, inside the source and inside the range the run covered; an import has none; **producer and check share one definition of where a stretch may lie**, `unplaced_limits`: inside the chunk's window and the source when a chunk makes it, inside the range the run covered and the source when a stored revision is checked, so what a run makes a stored revision accepts by construction. The first version clipped to the source only: the decoder's first sample may be at an earlier frame boundary than the window asked for, a kept segment from such audio is not checked against the window, and a run over 10 to 40 s whose audio began 20 ms early listed 9.98 to 12.98 s, which the check refused, so a run in which every chunk had been transcribed failed at the end; found by a reviewer, and held by a domain test, an application test (`a_run_whose_audio_began_before_its_window_still_builds_its_revision`) and a property that a stored revision accepts the stretches of every generated layout, with audio up to 40 ms early and runs that start away from 0), presented in the revision summary (`local_asr.unplaced_ranges`, every stretch, at most 1,024) and in the
human text (the first 100 and how many more, as a search prints at most 100 of each kind of range; each called an upper bound), and **counted by coverage**: a stretch is not covered by the window the run read, only by a segment of the revision
(its own words, or earlier text it kept) or by a window the run found silent (words written over audio with no signal are the recogniser's, not a loss). The rule of #353 that keeps a part untranscribed through later runs
(`carried_untranscribed`) needs nothing new: a later revision records, as before, every part that its superseded revision lists as untranscribed and that a window or file it carries would be counted over, and that now includes these stretches. A test
(`no_chain_of_runs_makes_search_claim_what_no_run_read`, now with a chunk that writes such words) checks it for every chain of up to three retranscriptions against an independent count.

*What to do about a stretch.* The published search warning ("Run transcript retranscribe to transcribe them") is unchanged and **does not fit this cause**: transcribing just the stretch again cuts the audio at other points and may cover it, but it
may give the same stretch, because the recogniser may write the same words with the same fault. **Supplying a transcript** the user has (`ingest --transcript`) is the sure remedy. The guide, the contract and the register say so.

*The recommendation* is (b) with (c), as implemented. (a) is a small change if the maintainer prefers a single channel at the cost of an almost always `partial` answer: `finish_retranscription` would add the stretches to the gaps.
**The weakest points of (b):** a `search` over a whole recording lists every such stretch as untranscribed; how many real recordings have how many stretches is **not known** (no recording was used), so the alarm in `search` may be larger than
hoped; and with the empty and last-segment kinds left out it may report little.

**3. Compatibility and the rollback, stated exactly.** A revision whose run left no stretch is stored and presented as before, though one in which only the merge's guard acted may hold more segments (the property above, against a frozen copy, is the
statement of when the merge is unchanged). The new record member `unplaced_ranges` is optional, written only when non-empty and validated on read; the presentation's `local_asr.unplaced_ranges` is written only when non-empty; the
`provider_segments_rejected` warning has longer fixed prose in the envelope only for a revision that lists a stretch. `ChunkSegments`, `MergedTranscript`, `ValidatedChunk`, `AsrTranscription`, `TranscriptRevisionParts` and
`TranscriptRevision` each gained a member (types of the internal crates, which the `vsift` engine does not re-export; the published JSON contract is additive). **Rolling back.** `0.2.0` and earlier, **and `0.2.1-rc.1`** (all read a stored record
strictly), read a record that has `unplaced_ranges` as damaged (`INTEGRITY_FAILURE`); `0.2.0` and earlier read `carried_untranscribed` so too, which `0.2.1-rc.1` knows, so a later revision that holds only that member is read by `0.2.1-rc.1` and the earlier one it carries from is not. Such a release reads newest first and stops at the first revision it needs, so **if the newest revision holds `unplaced_ranges` nothing of the session can be read, and if only an older revision holds it the newest reads normally and the older ones are refused**, when asked for by id, by `handoff check --session` and by `bundle validate`. The record decoder of this version is more lenient than the schema, on purpose: it reads an empty `unplaced_ranges` list as no stretch (the schema asks for at least one), as it does for `carried_untranscribed`, because a reader should not refuse a record whose only fault is a list that says nothing; what a list may hold is checked by the revision's own validation. Unlike the `unusable` chunk of #353, which failed the run on the release before, **a rejected segment with words and a bounded stretch
succeeded on `0.2.0`**: so a session written by this version may hold the member without anything having gone wrong. Nothing already written is rewritten. Use the newer version, or discard the session. This is the one stored-format
addition of the change; a design with none (the stretches derived when read) was looked for and does not exist, because the times of a rejected segment are in no stored record. The statements of the 2026-10-10 note that only an `unusable` chunk
causes `carried_untranscribed` are amended in place.

### What does not change

The chunk plan, the output rules and which segments are rejected (a rejected segment is still counted exactly as before), the quarter rule, the unusable-chunk channel, the failure codes, the published gap reason
(`untranscribed_range`) and the published search warning, the agent skill (frozen), every warning kind, code and count, the checkpoint format, and the status of a run (`complete` unless a chunk was unusable). Rules 1 to 3 are unchanged; the guard is a step
between 2 and 3.

### Evidence, and what is not proven

Tests at the lowest layer that shows each rule: the domain (the report's first row with its own timings, its mirror at a right edge, a chain of three chunks, a segment longer than the overlap that starts at a window edge and one 0.4 s and 0.6 s after it,
the edge margin at 0.4 s and 0.6 s, the tolerance by search and at its boundary, the guard's order and its stop, the stacking layout, the property over generated layouts against a frozen copy of the old merge and its sweep, the cost of the guard
the limit of rule 3 and the guard's exposure of a segment to it stated as tests, the guard's skip of a segment inside one it has restored and its order against plain start order (each caught by a mutation), the repeated-vocabulary property, the early-audio cases of the stretch, the span set and the join against the searches they replace, every kind of rejected segment and the cases that mark nothing, the clip to the source, the merge's reporting and its bound over about 1,900
stretches, the revision's validation and its coverage), the application (chains of runs), the record (round trip, schema, forged forms, the fuzz seed), the contract (the new example, produced by the application's own run over a stand-in recording; a `search` that is
`partial` over a stretch; the unchanged frozen examples) and the human text with snapshots, one of them for more than 100 stretches. The opt-in real-tool stage `p07_local_asr_multi_chunk_seam` holds the 9.25 s sentence that starts at the second chunk's
window to the rule, for a binary from the second candidate on (an older published binary is not held to it).

**Not proven:** no real recording was used, and **the opt-in real-tool stage was not run in the session that wrote this** (it needs ffmpeg, whisper.cpp and a model). The cause is a reading of the timings, reproduced in the merge; that it is what happened on the
two recordings is not shown, and a listener's check of the holes on them (the issue's last item) has not been done and stays with the maintainer. The tolerance is derived for one configuration and not measured; how many repeats real recordings gain from the guard
is known only from a synthetic simulation by a reviewer that is not in the repository (the several-fold above); the share of real recordings that have unplaced stretches, and their sizes, are unknown, and taking "to the next segment" as the stretch is a reading of what the data can say, not
an observation of what the recogniser does. The guard's cost was not measured on large input beyond a test that merges 128 chunks of dense speech (about 32,000 segments, about 0.7 s in an unoptimised build); the work is meant to be linear in the segments with a logarithmic factor (the covered stretches are kept in a tree), and nothing was measured on real output.

## 2026-10-17 note: a speech chunk is decoded from a second before it (#334)

The decode of a chunk (and of an `audio` clip; it is one function) no longer hands FFmpeg the chunk's start as an input seek and its
length as `-t`. In a source without a video stream the seek landed on the audio stream and the decoder dropped the first frame after
it, so a chunk's audio began up to one codec frame late (64 ms for AAC at 16 kHz; even a chunk at 0 lost its first 64 ms), and a very
short `audio` range decoded to nothing. The decode now seeks one second earlier (not at all within the first second), resamples to
16 kHz and cuts the chunk out with `atrim`, which keeps #332's rounding at the 16 kHz output. The bound after the decode that the
2026-10-08 note proposes is not made: `atrim` cuts by timestamps, and a source whose audio timestamps overlap (a clip looped with
`-stream_loop` and copied) decodes 30.032 s for a 30 s chunk, as it always did. What a recogniser hears: on a 16 kHz source with video, the same bytes as before; on other rates, the same samples except the
resampler's first few milliseconds, which now fall before the chunk; on an audio-only source, the chunk from its true start. The 100 ms
floor, the chunk plan and every recorded field are unchanged. Register: L-141.

## 2026-10-17 note: the identity is read after every answer, so a checkpoint names the model that answered (#361)

Supersedes the paragraph "A swapped recogniser and a resumed job" of the 2026-10-10 note. A run reads the recogniser's identity before its first chunk and
**after every chunk the recogniser answered, before the answer is kept or stored**; it must equal the identity the run's recognition key was built from. A
swap therefore ends the run at the first answer given after it, as `model_changed` (still retryable; the job stays resumable), and that answer is not
checkpointed, so a resume with the original model put back reuses only answers the original model gave. The checks before the verdict on the answers and
after the last chunk are removed as redundant (every answer was followed by one), so a swap that makes the recogniser answer with garbage is still
reported as `model_changed` first. The cost is one hash of the model per recognised chunk (about 0.3 s in a release build against seconds of recognition
per 30 s chunk), the per-chunk read this ADR's earlier notes left out for its cost. Ending the job on `model_changed` was the other option and was not
taken: it changes a published, retryable failure. Left: a swap undone between the two reads around one chunk, and checkpoints written by earlier releases
(register L-146).

## 2026-10-18 note: the reviewed whisper.cpp is v1.9.5 (#322, #399)

Changes no decision of this ADR. The reviewed build moves from v1.9.2 to **v1.9.5** (upstream's binaries of build release `b5454`,
commit `d1be6fde11ac`; the review is in [`p06-ubuntu-artifact-candidate.md`](../planning/p06-ubuntu-artifact-candidate.md#2026-10-18-re-pin-whispercpp-v195-build-b5454)),
which holds the memory-safety fixes the note of 2026-10-08 lists and the fix of CVE-2026-110810 ([L-137](../planning/known-limits.md#l-137)).
The adapter is unchanged: v1.9.5's command-line source was compared with v1.9.2's, and no flag of decoding profile `r0-v1`, no default and no
line of the `-ojf` writer changed, so the parser and the v1.9.2 fixtures stand. v1.9.5 exits 3 for a missing model and 11 when an input or
output file failed, both read as a failed provider like any non-zero exit. The 100 ms floor of 2026-10-08 stays: it guards any whisper.cpp a
user registers. Hosted accuracy (T-04) is identical to v1.9.2's on the same runner CPUs. The build is part of the recogniser's identity, so a
transcript made with v1.9.2 keeps that provenance, and recognition with v1.9.5 is recognition by another build (a resume across the change
is the `model_changed` case of the 2026-10-17 note). `setup check` names the new bytes `whisper.cpp v1.9.5 (reviewed build)` and still names
v1.9.2's `whisper.cpp v1.9.2 (reviewed build)`, which a managed install made by `0.2.2` or earlier keeps until `setup install` runs again.

## 2026-10-19 note: every rejected segment with a word is placed, and a search says what a stretch is (#383, #384)

Amends the note of 2026-10-11 (#359), section 2, "which kinds of rejected segment have a stretch", and its paragraph *What to do about a
stretch*; nothing else of it changes.

**What was seen.** Two real recordings (0.2.1, #383) each had one stretch in mid-sentence, 5.12 s and 6.16 s, at the end of a chunk,
with the next chunk's first segment at its window start, a count of rejected segments, no `unplaced_ranges`, and coverage that called
the stretch transcribed; on one of them an earlier release had kept the end of the sentence there. That matches the kind "nothing after it
inside its audio", which was only counted. The raw recogniser output was not captured, so the match is the strongest evidence there is, not
proof.

**The decision: every rejected segment with a letter or digit is placed** (`unplaced_stretch` in `crates/vsift-domain/src/asr.rs`). Its
words lie after the start of what the recogniser wrote before them and before the start of what it wrote after them, so the stretch runs
from the segment's own start (never before it, whatever its end says; an empty range included) or, for a start at or after the audio's end
(a time in the padding of the 30 s window), from the start of the latest segment before it that starts inside the audio (or the audio's
start); and **until** the next segment's start, or the audio's end when no segment after it starts inside the audio. The merge still takes
out what any kept segment of any chunk covers (a chunk's tail is heard by the next chunk's first seconds) and drops what is left at half a
second or less. Only text with no letter or digit has no stretch. The cliff of the earlier rule (a next segment 0.1 s before the audio's
end gave almost the whole rest of the chunk, one at its end gave none) is gone. **The cost, accepted for the rule that coverage is stated
truthfully:** a pause or silent tail over which the recogniser wrote words that cannot be placed is now listed as untranscribed, so more
searches are `partial` and each stretch can be longer than what was lost ([L-159](../planning/known-limits.md#l-159)). How much more, on
real speech, is what the hosted campaign measures: on RM06, RM09 and RM10 it added no stretch (`P14 real media` runs 39217761933 and
39220841090).

**A search's warning fits the cause (#384).** When a gap of a `search` overlaps a stretch the revision lists, the warning is
`UNPLACED_WORDS_SEARCH_WARNING` (`vsift-contract`): it says the stretch is an upper bound, that transcribing the range again may fill it but
may give it back, and that a transcript file is the sure way. Every other partial search keeps the published text word for word. The
skill's own rule already says to retranscribe once and then offer a transcript file, so it does not change. **Decided by the maintainer on
2026-10-19:** no bounded list for now; the revision block keeps every stretch, at most 1,024 (L-159). L-158 lowered to low, also the
maintainer's decision of 2026-10-19.

**Compatibility.** No stored member, field, code or reason is new: more revisions hold `unplaced_ranges` than before, which `0.2.0` and
earlier and `0.2.1-rc.1` read as damage ([L-160](../planning/known-limits.md#l-160)). A checkpoint holds the recogniser's raw answer, so a
job started by an earlier version and resumed by this one places its rejected segments by this rule. **Tests:** `each_kind_of_rejected_segment_leaves_the_stretch_it_can_or_none`,
`what_follows_a_rejected_segment_bounds_its_words` and `a_rejected_segment_near_the_audios_end_is_bounded_by_the_audios_end` (the 2026-10-11 note's `..._is_bounded_only_by_what_starts_inside_it`, renamed; each failed
on the earlier rule), the contract test `words_that_no_segment_holds_are_listed_and_the_run_stays_complete` and
`a_search_over_words_that_no_segment_holds_is_partial_and_names_the_stretch`.
## 2026-10-19 note: the repeat rule compares every overlapping pair and keeps a copy that carries time (#380, #382)

Amends rule 3 of `merge_chunks` as the note of 2026-10-11 (#359) left it; the guard, rules 1 and 2, the tolerance and the chunk plan
are unchanged.

**What was wrong.** Rule 3 compared one pair per seam (the last kept segment of the earlier chunk and the first of the later one),
wanted every compared word equal, and dropped a later copy whose words all occur in the earlier one whatever its time. So a copy the guard
restored anywhere else stood twice (#380: on two real recordings of `0.2.1`, 13 and 8 strict repeat pairs, restored copies that differ
from the other chunk's text by a word, and two segments wholly inside the one before them), and a contained copy that carried new time was
dropped, leaving a stretch with no segment that a search called transcribed, a stretch the guard had sometimes just covered (#382, L-157).

**The decisions.**

1. **Every pair** of kept segments of consecutive chunks whose times overlap is compared, in start order, the earlier chunk's first. A
   repeat inside one chunk, or between chunks that are not consecutive, is not looked for: two chunks that are not neighbours share no audio.
2. **One inner word may differ among four or more** compared words (`MIN_FUZZY_SEAM_WORDS`); the first and the last must match, and runs
   of two or three must match exactly, as before. Why four: one different word in a shorter run leaves one or two in common, which the
   rule already refuses to call a repeat (`MIN_SEAM_DUPLICATE_WORDS`). Why not the first or the last: that is where a copy meets the words
   around it, so a difference there is more likely another word than the same word heard differently. The cost: a trim can take a word
   only one chunk wrote, keeping the earlier chunk's version of the same audio.
3. **A contained copy is dropped only when what else is kept covers its time to within the tolerance**; otherwise it is kept whole.
   This is the guard's trade applied to rule 3 (a repeat is visible, a hole is not), and the alternative that the issue named. Two other
   designs were considered: listing the time a dropped copy leaves as `unplaced_ranges` (no repeat, but a `partial` search wherever two
   chunks' ends for one sentence differ by more than half a second, and a member whose meaning is "words no segment holds" stretched to
   words a segment holds at another time), and running the guard again after rule 3 (the same result as this, by a second pass). So
   **the guard's guarantee now holds after the whole merge**: no stretch of the union of the chunks' segments longer than the tolerance
   is covered by no kept segment. A trim never changes a segment's time.

**What it costs and what it changes.** Two chunks that end the same sentence more than half a second apart, where rule 1 kept both,
now keep both copies (until now the later one was dropped). How often that happens on real speech, against the repeats the wider rule
removes, is what the hosted campaign measures: repeated word triples at seams went from 13 to 6 on RM06, 79 to 80 on RM09 and 7 to 7 on
RM10 (`P14 real media` runs 39217761933 and 39224192022, which recognised the same words).
`seam_duplicates_removed` counts each trim or drop, so it can be larger than one per seam. No field, code, warning text or stored member
changes. The frozen copy of the earlier merge (`asr/previous_merge.rs`) is unchanged: where it lost nothing, with unique words, the
merge still gives its result, because rule 3 does not act on unique words. **Tests** (each failed on the rule before):
`a_copy_the_guard_restored_is_removed_when_what_is_kept_covers_its_time`, `a_repeat_beyond_the_first_pair_of_a_seam_is_trimmed`,
`a_repeat_that_differs_by_one_inner_word_is_trimmed`, `a_contained_copy_that_carries_time_beyond_the_tolerance_is_kept`,
`the_repeat_rule_keeps_a_restored_copy_that_carries_new_time`, `the_repeat_rule_no_longer_undoes_what_the_guard_restored`, the property
`with_repeated_words_no_hole_is_left_and_only_repeats_are_dropped` and its sweep `the_repeated_vocabulary_layouts_reach_the_repeat_rule`.
The 2026-10-11 note's `a_copy_that_the_kept_neighbour_also_wrote_can_stand_twice`,
`the_repeat_rule_can_still_drop_a_restored_copy_that_carries_new_time` and `the_guard_can_expose_a_segment_to_the_repeat_rule_that_the_old_merge_kept`
are the earlier forms of the first and the last two of these, renamed. L-157 is deleted; L-155 says what repeats are left. **The
maintainer decided on 2026-10-19:** keep a copy that carries time as a visible repeat, the one-word allowance at four words, and L-157
deleted.
## 2026-10-19 note: the seam tolerance, measured on real speech, stays half a second (#381)

Changes no decision. The note of 2026-10-11 derived `SEAM_COVERAGE_TOLERANCE_MICROS` (half a second, the edge margin) as an upper
bound and said it was not measured. The real-media campaign now measures what it leaves (`seam_joins`): the gaps where one chunk's
kept segment meets the next chunk's at a seam, against the gaps between one chunk's own segments, which whisper.cpp writes touching.
On RM06, RM09 and RM10 (hosted run 39224705780, both chunk plans; [`real-media-set.md`](../planning/real-media-set.md) section 14.2),
15 of 187 seam joins had a gap of up to half a second (4 up to 0.1 s, 9 up to 0.25 s), against 2 of 558 joins inside a chunk; two plans'
copies of the same text differ by a median of 40 ms. **The value stays:** a smaller one would restore a copy for 6 (at 0.25 s) or 11
(at 0.1 s) of the 15 stretches, each kept even where its words repeat (the note on #382), and with nothing known about what the stretches
hold no smaller value can be shown to lose less than it repeats. **The maintainer decided on 2026-10-19 that it stays.** The campaign lists
where each stretch starts, for a listener; if they hold words, 0.1 s is the figure to try. L-156 has the figures.

## 2026-10-20 note: a segment that repeats the one before it in its chunk claims no time (#485)

Amends rules 1 and 2 of `merge_chunks`; the guard, rule 3 and the tolerance are unchanged. On RM09 (hosted runs 39466921335 and
39486605862, `real-media-set.md` section 14.5) chunk 36 wrote one sentence twice, and rule 1 dropped chunk 37's segment over
925.00 to 927.96 s because the repeated copy owned that time; the guard saw no hole because the copy covered it, so the words were in
no segment and coverage called the stretch transcribed (L-201). **The decision (the maintainer's, 2026-10-20, the narrowest of three
options):** a segment whose normalised words repeat those of the segment just before it in the same chunk (at least two words,
compared as rule 3 compares them, so one inner word may differ among four or more) claims no time: it does not make its chunk count
as having a segment at that time in rule 1, and it does not stand in for a neighbour's cut segment in rule 2. It is kept by its own
chunk as any segment is, so the rule only lets another chunk's words be kept as well and removes nothing; a sentence a speaker says
twice keeps both segments. The broader options, restoring any dropped segment whose words no kept segment holds, or treating the
repetition in recognition (with #474), were not taken. After the fix RM09's chunk 37 segment is kept, and the seam's missing words
went from 16 to 9 (the rest are the language limit, L-188). Tests: `a_repeated_copy_in_one_chunk_no_longer_hides_the_next_chunks_words`
(it failed before), `a_sentence_said_twice_is_kept_twice`, `only_a_segment_with_the_same_words_as_the_one_before_is_a_repeat`;
the properties against the frozen earlier merge, which use unique words, are unchanged.

## Note, 2026-10-21 (0.3.0, ADR 0033): a revision is published as its run goes

This record says a run commits its revision once, when it ends, and that a failed or cancelled run
commits nothing. Since 0.3.0 that holds only for a run that publishes at its seal (a worker's step).
`transcript retranscribe` and `job resume` publish the settled part of their merge while they run, as
parts of an open revision with its final identity; the merge rules of this record are unchanged, and
the sealed revision is the one a run that published nothing seals. A run that is cancelled, or fails in
a way it cannot resume from, after it published part of its revision seals it as stopped, keeping every
published segment ([ADR 0033](0033-progress-during-long-transcriptions.md), D1). The text above is
kept as written.

## 2026-10-28 note: a segment that loops on its own words claims no time (#539)

Amends rules 1 and 2 of `merge_chunks` again, beside the 2026-10-20 note; the guard, rule 3 and the tolerance are unchanged. On RM03
(hosted runs 40654763827 and 40595722898, `real-media-set.md` section 14.6) chunk 3 heard English as Turkish and wrote one segment over
its whole window, 75 to 105 s, one word repeated fifty times. The loop owned the time of chunk 2's last words in the overlap, so rule 1
dropped them, and the guard saw no hole because the loop covered it: 15 words at the seam at 75 to 80 s were in no segment and coverage
called the stretch transcribed (L-201; the loop itself is L-188's limit). The #485 rule did not see it, because the loop is inside one
segment. **The decision (the maintainer's, 2026-10-28, the narrow merge rule; the language design of #474 stays in `1.0.0`):** a
segment in which a unit of one to four normalised words is said at least eight times in a row, the repeats making up at least half of
its words, also claims no time in rules 1 and 2. As with #485 it is still kept by its own chunk, so the rule removes nothing; where it
errs on speech that really is repetitive, the cost is a neighbour's copy kept as well, a visible repeat. The thresholds keep a word said
a few times for emphasis, and a loop that is a small part of a longer segment, out of the rule. `MERGE_RULES_VERSION` goes to 2
(ADR 0033); no release carried version 1, so no stored open revision is affected. Tests:
`a_segment_that_loops_on_its_own_words_no_longer_hides_the_chunk_before` (it failed before),
`only_a_segment_mostly_made_of_one_repeated_unit_loops`, the merge-rules digest sweep and ADR 0033's prefix property, both now with
looping segments; the properties against the frozen earlier merge, which use unique words, are unchanged. The hosted run on the fix is
in `real-media-set.md` section 14.7.

## 2026-12-03 note: an unreviewed model is refused at registration too (0.4.0, Q1)

Section 4 is unchanged: a run identifies the model before its first chunk and after the last, and refuses any file
that is not a reviewed pinned profile with `MISSING_CAPABILITY`. From `0.4.0` the same identification also runs
when the model is registered: `setup configure-model` refuses such a file with `INVALID_ARGUMENT`, and the earlier
registration stays (ADR 0014 note of the same date). The check at use stays. It is what catches a file replaced
after it was registered, and a record an older release wrote for an unreviewed file. The reviewed list is the
managed catalogue's `reviewed_whisper_models()`, so a profile added there (the `small` profiles of story Q2) is
accepted at registration with no other change. The two remediations name every file on that list; a test fails
if one is left out.


## 2026-12-03 note: two reviewed `small` profiles, and a larger model that setup installs on request (Q2)

### Why

In the maintainer's trial of 3 December 2026 VSift transcribed a 116-second narrated screen recording with `base` and heard
the domain term "POP Reader" as "POP" alone, where a tool that defaults to whisper.cpp's `small` model caught it. Registering
`small` by hand was refused, as section 4 requires of an unreviewed file. Accuracy on names and technical terms is the main gap
the parity release (`0.4.0`) closes; size counts as well, because the install is already larger than the maintainer likes.

### The decisions

1. **Two more reviewed profiles, `small` and `small_q5_1`,** pinned like `base_q5_1` (2026-09-25 note, D6): in the same Hugging Face
   repository, `ggerganov/whisper.cpp`, at the same revision `5359861c739e955e79d9a303bcbc70fb988958b1`, which on 2026-12-03 was still
   the repository's newest. The sizes and SHA-256 digests are the Hub's own Git LFS records of the files at that revision, read from its
   file metadata with a client that sends no identifying header; no model was downloaded to a development machine, and the hosted
   staging tool checks both against the bytes it fetches. The repository's model card labels MIT.

   | Profile | File | Bytes | SHA-256 |
   | --- | --- | --- | --- |
   | `small_q5_1` | `ggml-small-q5_1.bin` | 190,085,487 | `ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb` |
   | `small` | `ggml-small.bin` | 487,601,967 | `1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b` |

   Section 4 is unchanged and applies to all four: a file is its profile only by exact size and digest, `model_profile` records it in
   every revision, and the verification fingerprint of section 9 binds the profile and the model's digest, so a pass recorded for one
   profile never stands in for another (`a_quantized_profile_run_round_trips_as_base_q5_1` now covers both `small` profiles). The
   decoding profile (`r0-v1`), the chunk plan and the merge rules are the same for every profile.
2. **Setup installs a larger model only when asked,** as an optional group of ADR 0032 section C, the smallest change the contract
   already allows (ADR 0032 decision G, D3): the group `speech_small` (`setup plan --include speech_small`; `--include larger-speech-model`
   at the setup door, whose part is `larger_speech_model`) installs one managed component, `whisper_model_small`, a raw model file of the
   reviewed profile the catalogue names. It is offered on all three catalogues (Ubuntu `…-2026-12-03-r10`, Windows `…-r8`, macOS
   `…-r5`); the core and every other group are unchanged. It installs after the core like every group, and its smoke runs the
   selected whisper.cpp with it on the reviewed tone.
3. **Which model a transcription uses.** A model the user registered with `setup configure-model` comes first, as before. In the
   managed tier the group's model comes before the core `base` model when it is installed and verifies; a version that does not verify
   is passed over like any managed version, and the core model is used. Removing the component (`setup remove whisper_model_small`)
   returns to `base`. `setup check` reports the model that would be used (`local_asr.model.profile`), so after the group it says
   `small`, and its first transcription runs the section 9 verification for that profile. The preference is visible
   (the planner's condition, 2026-12-03): installing the group is the person's choice, `setup check` names the profile that
   would run, every revision's `model_profile` names the one that ran, and the verification fingerprint keeps binding the
   profile, so nothing verified under `base` is reused for it. Registering a `small` file by hand works too: both are on
   `reviewed_whisper_models()`, so `setup configure-model` accepts them (Q1's note above), and the two remediations name them
   with their sizes (`every_reviewed_model_is_named_in_the_remediations`).
4. **The default stays `base`** until the maintainer decides otherwise on the measurement below. If they choose a `small` profile as
   the default, the core `whisper_model` component is re-pinned to it (a new catalogue revision, with `base` listed as replaced) and
   the group is withdrawn; `base` and `base_q5_1` stay reviewed for a model registered by hand.
5. **`large-v3-turbo` (1,624,555,275 bytes at the same revision) is not reviewed.** What would justify it later: a measured accuracy
   gap on real speech that `small` does not close (names, accents, noisy rooms), with a real-time factor on a four-core CPU that a
   person would accept for a recording of an hour, or an accelerated backend that makes it so; and a maintainer's decision that a
   1.6 GB download (574 MB quantized) is acceptable as an optional group.

### The measurement (hosted runners, 2026-12-03, head `02a55124`)

The T-04 qualification (`P07 local ASR` run 47177092040 with `larger_profiles`; Ubuntu 24.04 on an Intel Xeon 6975P-C and Windows
2025 on an AMD EPYC 7763, 4 logical CPUs each) ran every profile on the committed synthetic corpus (123 clean words, 35 spoken
critical terms, a 188.7-second timing clip) and the noisy-speech set of issue #150 (469 words, English and Spanish, four levels).
Where the two hosts differ, Ubuntu is given first.

| Profile | Download | Clean WER | Critical terms | Noisy set WER, clean / 20 / 10 / 5 dB | Real-time factor | Peak memory |
| --- | --- | --- | --- | --- | --- | --- |
| `base` (default) | 147,951,465 B | 4.06% / 3.25% | 33 of 35 | 4.90 / 5.33 / 4.47 / 7.24% | 0.154 / 0.268 | 312 / 334 MiB |
| `base_q5_1` | 59,707,625 B | 4.06% | 34 / 33 of 35 | 5.54 / 4.90 / 5.11 / 7.67% (Ubuntu) | 0.225 / 0.345 | 230 / 250 MiB |
| `small_q5_1` | 190,085,487 B | 0.81% | 34 of 35 | 2.77 / 2.13 / 2.34 / 2.13% (Ubuntu) | 0.749 / 1.078 | 498 / 515 MiB |
| `small` | 487,601,967 B | 0.00% | 35 of 35 | 2.34 / 2.98 / 2.34 / 1.91% | 0.450 / 0.835 | 776 / 802 MiB |

The real-media campaign (`P14 real media` run 47177100484, Ubuntu 24.04 on an AMD EPYC 7763, 4 logical CPUs, one campaign per
profile) transcribed RM01, RM07 and RM10. Every item passed under every profile. The real-time factors were 0.26 / 0.27 / 0.24
with `base`, 1.06 / 1.03 / 0.95 with `small_q5_1` and 0.86 / 0.83 / 0.75 with `small`. The word error rate below is scored from
the campaign's kept segments against the Wikimedia Commons human captions of two stretches (RM01 0–120 s, 314 words,
`TimedText:Editing_basics_-_watchlists.webm.en.srt` oldid 86586167; RM07 120–240 s, 367 words,
`TimedText:Introduction_to_Wikidata_Lexeme_Forms_-_Lucas_Werkmeister_-_Lexicodays_2024.webm.en.srt` oldid 889277753). One
normalisation was used for every model (lowercase, NFKC, hyphens and slashes split words, other punctuation dropped), and the
alignment leaves hypothesis words before and after the stretch free. Captions are not always word-for-word, and the kept segments
still carry the text repeated at chunk seams, so these figures compare the models; they are not absolute accuracy. The domain terms
are counted in the exact spelling of the captions, so "watch list" for "watchlist" is a miss.

| Profile | RM01 WER | RM07 WER | RM01 terms (watchlist, Wikipedia, preferences) | RM07 terms (Lexeme Forms, lexemes, Wikidata) |
| --- | --- | --- | --- | --- |
| `base` | 13.69% | 14.99% | 7 of 18 | 1 of 5 |
| `small_q5_1` | 17.20% | 9.54% | 6 of 18 | 3 of 5 |
| `small` | 11.15% | 10.63% | 16 of 18 | 3 of 5 |

What it shows. Both `small` profiles hear more than `base`: no clean-corpus error with `small`, every critical term, and about
half `base`'s word error rate on the noisy set at every level. On these x86 runners the quantized `small_q5_1` is **slower** than
`small`, not faster (real-time factor 0.75 against 0.45 on Ubuntu, and above 1 on Windows and on real media), and it is less steady
on real speech (RM01). It is the smaller download and uses about two thirds of the memory. `small` takes about three times as long
as `base` on real media, so a recording of an hour takes about 50 minutes on a four-core CPU instead of about 16. macOS was not
measured.

**The maintainer's decision (2026-12-03), on these numbers:** the `speech_small` group installs the full `small`
(`ggml-small.bin`, 487,601,967 bytes, version key `whisper-small-multilingual-5359861`), the more accurate of the two and, on the
measured x86 hosts, the faster; its cost is a 488 MB download and about 800 MiB of memory while it transcribes. **The default
stays `base`** (decision 4): `small` would make every transcription about three times as long and the core download 340 MB
larger. `small_q5_1` stays a reviewed profile a person may register with `setup configure-model`.

### The planner's review of 2026-12-03: limits that follow the model, macOS, and mixed revisions

- **Time limits follow the model that runs.** Every limit set for `base`'s speed scales by the model's pace
  (`ReviewedAsrModel::pace`, the slowest host of the measurement above: `base` 268, `base_q5_1` 345, `small` 835,
  `small_q5_1` 1,078 ms a media second): the chunk deadline (120 s with `base`, 374 s with `small`, 483 s with `small_q5_1`), the `setup check`
  speech test's budget, the install smoke's speech deadline and `job start`'s choice between quick and watched (ADR 0033's
  note of 2026-12-03). `base`'s own limits are unchanged. A limit is chosen by the file's size before a run (every reviewed
  pin has its own size); the run's identification by size and SHA-256 still decides whether it runs.
- **macOS was not measured.** Hosted macOS runs whisper.cpp about eleven times slower than Ubuntu (L-230). The managed smoke
  of the final head runs the `speech_small` group on macOS; if it cannot meet the scaled limits there, the group is not
  offered on macOS in `0.4.0` and the register says why (L-273).
- **One revision, one model, or a visible mix.** A revision's own run uses one model. A range retranscription, or the
  transcript after a `--first` window, carries the superseded revision's segments outside what it heard, and those may have
  been heard by another model. Each carried segment keeps its originating revision's provenance (`segment_provenance`), so the
  full JSON names its model in `alignment.local_asr.model_profile` and marks it `carried_from`; the brief view, `search` and
  the readable text show only `carried_from` ([L-274](../planning/known-limits.md#l-274)). The engine is not changed to keep
  a revision's model: transcribing the whole recording again gives one model throughout.
- **Downloads.** Each file's transfer may take as long as it needs at 2 Mbit/s, and never less than the 600 s every file
  had; a transfer that receives nothing for 30 s still stops (`publisher_artifact_transfer.rs`).

## 2026-12-05 note: a read flags recogniser loops; nothing is removed (0.4.0, Q6, #678)

The merge rules of the 2026-10-20 and 2026-10-28 notes only stop a looping segment claiming time; a
reader was never told. On noisy real recordings that is common: on RM05, a rally recorded through a field
microphone, about 70 of 160 segments are copies of five sentences written once a second (19 copies of one
of them at 302 to 321 s), and RM03's 75 to 105 s is one word said about seventy times. Every copy cited
like evidence in a transcript answered `complete` (A1's finding of 2026-12-05, #678). **The decision
(the maintainer's "Yes, add it" of 2026-12-05; the rule and its shape the planner's ruling of the same
day):** a **reading rule**, beside the coverage rule (`SearchCoverage::of`, `search/repetition.rs` in the
domain), flags a locally recognised segment that is one of three or more consecutive segments of the
revision with the same normalised words (the merge's comparison: from four words one inner word may
differ, here compared with the run's first segment so near-copies cannot drift), or that loops on its own
words by the 2026-10-28 rule (now one function, `words_loop`, shared by the merge and the read). A cue of a
supplied transcript is never flagged and ends a run.

- **Flag, never change.** No segment is removed, shortened or altered, the merge and the recogniser are
  unchanged, and the flagged time stays transcribed: it is not a gap. `transcript get` and `search` are
  `partial` with the envelope reason `repetition_suspected`, list `repetition_suspected_ranges`, mark each
  flagged segment `repetition_suspected: true` and carry one fixed warning that says to listen before
  quoting (`cli-v1.md`, "A stretch of suspected repetition"). `vsift <video>` marks the line in its `.txt`.
- **Read, not stored.** The rule runs on every read over the whole revision (one pass, linear in its
  words: low milliseconds for a two-hour recording), so revisions written before `0.4.0` are read with it
  and nothing migrates. `MERGE_RULES_VERSION` does not change.
- **Why three.** Two is a sentence said twice, which the merge keeps on purpose (#485). The loops measured
  are 11 to 19 copies; three leaves a wide margin. A real chant is flagged too: the flag means "listen",
  not "false".
- **What it does not do** ([L-276](../planning/known-limits.md#l-276)): it detects, it does not prevent; a
  speech/no-speech gate before recognition is the `0.4.1` part of #678. Loops of other shapes (a repeat two
  segments back, near-copies beyond the tolerance) are not flagged; bundle search, `handoff` citations and
  job step statuses do not carry the flag. Tests: the domain's `search::tests::repetition` (an RM05-shaped
  run, a sentence said twice, copies with another sentence between, an RM03-shaped loop, the clipping and a
  run seen whole, supplied cues), `repetition_contract`, and `watch_output`'s marked line.

## 2026-12-05 note: decoding profile `r0-v2`, a flagged chunk decoded once more (0.4.1, Q7, #678)

Amends section 2. The 2026-12-05 note on `0.4.0` flags recogniser loops when a transcript is read; this note has a
flagged chunk decoded once more, and a loop whose second answer drops it is stored as a stated gap. A loop never becomes
text a reader is not warned about (amended 2026-12-06, below).
**The decision (the planner's rulings of 2026-12-05 on Q7's design note, on its first measurement and on the
measurement of four second settings):** a chunk whose first answer the reading rule flags is decoded once more with a
second setting, and the run keeps an answer by a fixed rule. The decoding profile becomes `r0-v2`. Every other chunk decodes with `r0-v1`'s arguments, unchanged, and
everything else in section 2 is unchanged.

**What `r0-v2` is.**
- The first decoding of every chunk uses `r0-v1`'s closed argument list (`WhisperCli::argv` with
  `WhisperDecoding::First`).
- When the reading rule of the `0.4.0` note (`ChunkLoops`, the same code as `SearchCoverage`'s flag) flags any segment of
  that answer, the chunk is decoded once more with `SECOND_DECODING_ARGUMENTS` added (`-et 2.80 -bs 1`;
  `WhisperDecoding::AfterALoop`).
- **Which answer is kept** (`ChunkLoops::judge`), per flagged chunk:
  - The second answer has **no** flagged word **and no** segment with words over the stretch the first answer
    flagged: the second answer is kept, and that stretch, and only it, is recorded as a gap
    (`ValidatedChunk::with_dropped_loop`) in the revision's existing record of stretches where the recogniser wrote
    words that no segment holds (`local_asr.unplaced_ranges`, the 2026-10-26 note on #359). A read of it is `partial`
    and lists it as untranscribed. The rest of the chunk keeps the second answer's segments.
  - Otherwise the first answer stands, and a read still flags it.

  A loop becomes a gap or stays flagged. It is never replaced by nothing that reads as complete: the noise under it may
  hold speech, and the gap says the run has no words for it. **A gap may hold real crowd speech** that neither decoding
  gave; L-276 says so, and the maintainer listens to RM05's gaps from clips A1 prepared.
- **Amended 2026-12-06 (the planner's ruling on rule 1):** the first form of this rule had a third branch, before the
  two above: a second answer with fewer flagged words that put unflagged words over the loop was kept. It is dropped
  before release (`r0-v2` was never published, so the identifier stands). On RM03, hosted run 47605767769 (AMD EPYC
  7763) kept such an answer for chunk 3 (75 to 105 s): 14 segments of mixed-language nonsense where English was spoken,
  unflagged, so the read was complete there; the seams-shifted run heard the same stretch as English. VSift may give
  wrong text, but it must not take away a warning the reader would otherwise have had. A condition on the answer's
  language is left for after the launch (drafted as an issue).
- **The identifier** (the planner's ruling: an existing one where it honestly fits). `unusable` is an outcome of a whole
  chunk and stores no range, so it cannot name a stretch inside one. An unplaced stretch is words the recogniser wrote
  that no segment holds, which the dropped loop is; the merge takes out what another chunk's kept segments cover and
  drops a stretch no longer than half a second, as for every unplaced stretch. The record schema is unchanged.
- A second decoding that fails (a deadline, a provider failure, an answer the rules refuse) leaves the first answer
  standing: it can only improve the chunk, so it does not fail the run. A cancellation still ends the run.
- The kept answer is what the chunk's checkpoint stores, with any gap of rule 2 (`dropped_loop`, inside the checkpoint's
  digested payload, written only when there is one), so a resume reuses both and never decodes the chunk again. A
  release before `0.4.1` reads a checkpoint with a gap as damaged and recognises the chunk again; it would anyway, since
  the profile is part of the recognition key.
- A recogniser a library host supplies has no second setting unless it implements `recognize_again`; its chunks are
  decoded once, as before.

**Why the loops arose, and why this setting (checked in whisper.cpp v1.9.5's and v1.9.2's `src/whisper.cpp` and
`examples/cli/cli.cpp` on 2026-12-05).**
- Each chunk is its own `whisper-cli` run, so no chunk is ever prompted with another's text. Inside a chunk, whisper.cpp
  decodes in passes, and prompts a pass with up to 224 tokens of the text decoded so far.
- The first measurement turned that prompt off (`-mc 0`, the first form of `r0-v2`, at `289fc57f`). RM05 still had 75
  flagged segments in the same places (P14 run 47573242803; 65 in the `0.4.0` control run 47543800868), and P07 lost one
  critical term on Windows at 10 dB (run 47573206684). The loops are therefore not the prompt's: they are a sentence
  written again and again inside one pass. `-mc 0` was dropped.
- whisper.cpp's own guard fails a pass longer than 32 tokens whose last 32 tokens have an entropy under `-et` (2.40), and
  decodes it again at the next temperature (0.2, 0.4 and so on to 1.0, sampling the best of five). Each copy of a looped
  sentence carries its own timestamp tokens, which differ, and they can hold the entropy just above 2.40. `-et 2.80` is
  meant to catch such a pass, while 32 tokens of ordinary speech, mostly distinct, stay above it. `-bs 1` replaces the
  beam of five with greedy decoding at temperature 0 (the command line reads its arguments in order, so the later
  `-bs` is the one used, and a beam of one or less selects greedy decoding): beam search keeps the likeliest sequence,
  and on crowd noise that is often the loop. Both are passed only on a chunk already flagged, so no other chunk decodes
  differently.
- **The measurement that chose the setting** (P14 run 47582206280 at the throwaway commit `ee8ee572`, counts only, RM05
  and RM03, each candidate run twice; RM05's flagged segments under the first keep rule, without rule 2):

  | Second setting | RM05 flagged (baseline 68) | RM05 chunks whose second answer had no loop | Time of the second decodings | Slowest chunk |
  |---|---|---|---|---|
  | C1 `-et 2.80` | 42 | 4 of 5 | 30.1 s | 8.0 s |
  | C2 `-tp 0.2` (decoding starts at temperature 0.2) | 39 | 3 of 5 | 20.1 s | 7.0 s |
  | C3 `-bs 1` | 39 | 4 of 5 | 14.4 s | 4.5 s |
  | C4 `-et 2.80 -bs 1` | 39 | 5 of 5 | 15.2 s | 4.4 s |

  C3 and C4 also left RM03's whole-window loop with no flagged segment and 31 unflagged words over it. Under rule 2, C4
  records RM05's three remaining chunk-level loops as gaps (chunks 0, 2 and 12), and C3 two of them (its chunk 0 loops
  again). Estimated from the per-chunk counts at about nine words a flagged segment (the two kept chunks removed 29
  segments for 262 flagged words): about 4 flagged segments with C4, about 13 with C3. Chunk overlap and the merge's
  repeat rule can move a segment between chunks, so these are estimates; the campaign on the final code is the
  measurement. C4 was chosen (the planner's ruling). These counts are of the first form, whose dropped branch kept RM05's
  two chunks with text over the loop and RM03's 31 words; under the amended rule those chunks stay flagged, unless their
  second answer drops the loop entirely.
- **Determinism:** whisper.cpp seeds each decoder's random generator with its index on every call, and each chunk is its
  own process, so the same chunk with the same build, model and threads gives the same answer. In the run above every
  candidate gave the same answer twice on every chunk.
- **Cost:** at most one more decoding per flagged chunk: about 15 s for RM05's five flagged chunks with C4 on a hosted
  runner, the slowest 4.4 s.

**What it does not change.** RM03's loop is one pass over a whole window, in a language the recording does not speak
([L-188](../planning/known-limits.md#l-188)). A second decoding that writes words there keeps the wrong language, so the
loop stays flagged, or becomes a gap if the second answer has no words over it. Where a second answer is no better, the
chunk stays as it was, flagged.

**Not taken for `0.4.1`:**
- **Voice activity detection** (whisper.cpp's `--vad` with a Silero model). It is a new pinned download on three systems,
  and there is no labelled set yet to prove that it never hides speech as silence. whisper.cpp also rejoins and re-times
  the audio it keeps, which meets the provider-time rules of the 2026-10-08 note in new ways. It is recorded for `1.0`
  beside L-188 (L-276's dated note).
- **A lower no-speech threshold.** It drops a whole pass, and nothing records the dropped pass as text or as a gap.
- **A higher entropy threshold for every chunk.** It would change chunks that hold no loop; on a flagged chunk alone it
  is the second setting.
- **`-mc 0`.** Measured above: no gain, and one critical term lost.

**Where the profile is written** (a profile names how its text was decoded: the arguments, and the rule that chose
between decodings):
- **A new run's revision** (`local_asr`) and **its segments' `alignment`:** `r0-v2`. They come from `WhisperCli::recognizer_identity`, which states `AsrDecodingProfile::CURRENT` for the decodings `WhisperCli::argv` builds. A segment of an unflagged chunk was decoded exactly as under `r0-v1`, but the profile is the run's: the run applied `r0-v2`'s rule to every chunk. A host-supplied recogniser states its own profile.
- **`inherited[].provenance.local_asr`** and **a carried segment's `alignment`:** the profile of the run that decoded the text, so `r0-v1` for text an earlier release recognised. Nothing is rewritten: the carried text was decoded under `r0-v1`.
- **The stored record:** each run stores its own (`transcript_record`, `r0-v1` or `r0-v2`).
- **A supplied transcript** has no decoding profile. Alignment of supplied cues runs no recogniser.

**What the change means for earlier revisions and for `transcript retranscribe`:**
- The decoding profile is part of the recognition key and the seed key (`vsift.recognition.v1`, `vsift.recognition-seed.v1`), of the revision identity, and of the local-ASR verification fingerprint. An `r0-v2` run never reuses an `r0-v1` chunk answer, as a seed or on resume, and a setup check passed under `0.4.0` is run again (the fingerprint also binds the VSift version).
- A bounded retranscription over an `r0-v1` revision fills its range with `r0-v2` segments and carries the rest under section 5's rules. One revision can then hold both profiles, each segment naming its own. Every revision stays readable.
- A release before `0.4.1` reads a session holding an `r0-v2` revision as damaged (`INTEGRITY_FAILURE`; L-044's dated note).
- **A job interrupted before the upgrade is not continued** (the planner's ruling of 2026-12-05). `job resume` re-runs the job's recorded request; under `r0-v2` that request names another job. Until `0.4.1` the resume then started that fresh job beside the one asked for, or, when the job had published part of its revision, answered `BUSY` as if it were running. Since `0.4.1`, `job resume` checks the job its request names before anything is recognised. When that is another job, it refuses with `INVALID_ARGUMENT` (`JobRecordedWithAnotherRecognizer`), the code it gives every job it cannot continue, and suggests `job cancel`. That seals what the job published as stopped, and the original command then starts afresh. The same holds for any recogniser change (a build, a model, the threads). `transcript retranscribe` in the same case still answers `BUSY`, with a remediation sentence that says how to tell; that is L-277. Tests: `a_job_of_another_recogniser_is_refused_and_cancelling_it_lets_the_command_run` (`engine_jobs`; it failed with the check removed) and `a_resume_of_a_job_of_another_recogniser_says_to_cancel_and_start_again` (the CLI's answer: code, exit 2, message, `affected_ids`, remediation and command).

**Tests:**
- `whisper_arguments_are_the_reviewed_closed_list` (both decodings' lists: the first is `r0-v1`'s, the second adds
  `SECOND_DECODING_ARGUMENTS` only);
- `loop_retry` in `vsift-domain` (which chunks are decoded again, and each rule: the loop only dropped, or words only
  beside it, is kept with the loop's stretch as a gap, cut to the chunk's window, and the gap survives the merge; new
  unflagged text over the loop, another loop over it, as many flagged words, or a smaller loop elsewhere with nothing
  over the first is not kept);
- `the_stretch_of_a_dropped_loop_is_read_as_a_gap` (`search`: the read is `partial`, the stretch is untranscribed and
  nothing there is flagged; without the gap the same answer reads as complete);
- `loop_retry_tests` in `vsift-application` (an unflagged chunk is decoded once; a second answer with new text over
  the loop leaves the first; one that only drops the loop is kept with the gap; a worse, refused or failed one leaves
  the first; a cancellation ends the run; the checkpoint stores the kept answer and its gap, and a resume decodes
  nothing and keeps the gap);
- `a_dropped_loop_round_trips_under_the_payload_digest` (the checkpoint's `dropped_loop`, under the payload digest, not
  written when empty);
- `each_decoding_profile_round_trips_and_an_unknown_one_is_damage` (`local_asr_store`);
- `both_decoding_profiles_are_published_and_no_other` (`local_asr_contract`, every schema member, `r0-v3` refused);
- the fingerprint test of `local_asr_verification`, now with both profiles.

The examples a new run produces say `r0-v2`. The F01 examples of `0.1.0` keep `r0-v1`, because their read is pinned to the published bytes. The measurement on the real-media campaign and P07 is in `real-media-set.md` and the P07 record.

## 2026-12-15 note: setup says when the larger model is not the one in use (0.4.1, Q17)

The order of 2026-12-03 stands: a model registered with `setup configure-model` comes first, then the `speech_small` group's model, then the core `base` model. The maintainer's re-run on `0.4.0` found its cost: after `vsift setup --include larger-speech-model`, the first transcription used a `base` model an earlier release had registered, and nothing said so. The silence was the fault, not the order.

- **One rule, in the application crate** (`SpeechModelInUse::resolve`): the tier the model comes from (`registered`, `managed_small`, `managed_base`), and whether a registration hides the installed larger model. A registration of the `small` profile itself is the larger model in use; any other registration, `small_q5_1` included, hides it. The engine feeds the rule from the same lookups a transcription uses (`ManagedLookup::model_tier`, or beside a registration only whether the larger model verifies; the registration as `read_model` gives it), so what `setup` says cannot drift from what runs.
- **`setup check`** names the model in use on a `Speech model:` line and in `local_asr.model.source`; **`setup install`** and the setup door's unattended result say so when the larger model they installed or found current is hidden. Both name the registered file by its name only, never its folder, rendered by the contract as untrusted text (control characters as U+FFFD, hidden characters as `<U+XXXX>`, then at most 255 characters, so JSON and text show the same value), and give one step that an existing command supports: register a small model file in its place with `setup configure-model --file`. No command removes a registration (L-263); adding one is a decision for the maintainer, not taken here.
- **Not changed:** the order of the tiers, an existing registration (never removed or replaced without being asked), and the `Setup complete` verdict, which is about whether speech recognition works, not which model it uses.

## 2026-12-15 note: a segment cut at the video's end is kept, and every rejection records why (story Q19, E1 and S6)

Amends the rule that rejects a segment "outside the source" (section 3, and the note of 2026-10-04's list of
rejections) for a segment that starts inside the video; the bound of the 2026-10-04 note, the merge, the chunk plan and
the decoding profile do not change. It is the first change of story Q19; a longer allowance for a closed tail (E2a), the
coverage rule for a wordless tail and any re-hearing are later changes, each with its own note; until then a tail
rejected by the bound or for an empty range is lost, and listed ([L-300](../planning/known-limits.md#l-300)).

**What was seen.** On the maintainer's re-run of `0.4.0` with `small` (15 Dec), the last 2.4 s of a recording's speech
were missing; VSift listed the stretch in `unplaced_ranges`, so the recogniser wrote words there and VSift rejected the
segment that held them. The step-1 diagnosis (planner's handoff, 15 Dec) found from the code that three checks can
reject such a tail and that VSift could not tell which: the count `provider_segments_rejected` carried no kind. One of
the three is a fault of VSift, not of the recogniser's answer: **a segment whose end, cut at the audio's end, lay past
the video's end by even a microsecond was rejected.** The decoded audio of a recording's last chunk can run past the
video: the sample count is rounded to whole 62.5 µs samples, a container's timescale (600 or 90,000 per second) lies off
that grid, and audio whose timestamps overlap decoded 32 ms more than its window (L-141). Which of the three caused the
maintainer's loss is not known; the probe below and the record S6 adds will say.

**The decisions** (the planner's rulings of 2026-12-15, Q19 items 3 and 8):

1. **E1, option (a): the source goes to the one placement rule.** `place_asr_segment` (`crates/vsift-domain/src/asr.rs`)
   places a segment from its audio, **the source segment's range** and its provider times. A segment that starts inside
   the video and whose end (as reported, or cut at the audio's end) lies past the video's end is kept with its end at the
   video's end. A segment that starts before the video's start or at or after its end is rejected, as before. The stored
   revision's check (`validate_segment_origin`, `crates/vsift-domain/src/transcript.rs`) calls the same rule with the
   revision's source segment, so a segment a run kept is one its stored revision accepts, and a stored end anywhere else
   is `AlignmentMismatch`. The trim flag is not widened: `ProviderEndTrim` (and `end_trimmed`) still says only whether
   the end was cut at the audio's end, and the cut at the video's end is recognisable by its end. Option (b), a third
   trim value, would change the stored and the public value lists for something the end already says; option (c),
   clamping a chunk's decoded audio to the video, would redefine `audio` from what was decoded. The cut end is the
   video's end, not evidence of where speech stopped, as for the audio's end (L-130).
2. **S6: every rejected segment is recorded with its kind and its chunk.** `TranscriptWarnings` keeps, beside the
   count, a breakdown by chunk ordinal and `SegmentRejectionKind` (`empty_range`, `starts_after_audio`, `end_past_bound`,
   `outside_source`, the first that applies in that order), as counts per chunk and kind: bounded by the run's chunks and
   the four kinds whatever a recogniser answers, and still saying the kind and chunk of every rejection.
   `record_rejection` adds to both, so they agree by construction; a stored breakdown must be in order, add up to the
   count, and name only transcribed chunks of the revision's own run. It is presented as `local_asr.rejected_segments` and
   stored as the record member `rejected_segments`, each written only when there is any. An unusable chunk is not broken
   down: its rejections are not counted as segments either (`provider_chunks_rejected` counts the chunk).
3. **`MERGE_RULES_VERSION` goes to 3.** Its rule is that any change to what the merge or a chunk's validation makes of
   the same chunks bumps it. Only a run's last chunk can hold a segment cut at the video's end, so the merge digest of
   the test sweep does not move; an open revision written under version 2 and resumed under 3 is sealed as stopped, the
   safe answer.

**What does not change.** The audio-end cut and its bound, every other rejection, the unplaced stretch of a rejected
segment, the merge rules, the decoding profile (`r0-v2`), the warning codes and their counts, and every revision that
holds neither a cut at the video's end nor a breakdown, which is stored and presented byte for byte as before. A
checkpoint holds the recogniser's raw answer, so a job resumed by this version places its segments by this rule.

**Rolling back.** A release before this one recomputes a segment cut at the video's end as ending at the audio's end
and reads its revision as damaged (`INTEGRITY_FAILURE`), and it reads the record member `rejected_segments` as damage;
such a release reads newest first, so a session whose newest revision holds either cannot be read there
([L-044](../planning/known-limits.md#l-044)). Since every rejected segment is now recorded, most real runs write the
member. Start a new session in the older release.

**Evidence, and what is not proven.**
- Domain tests (`asr::tests::source_end`) reproduce each path with synthetic segment times: E-c at 9 µs and 32 ms over
  the video's end (kept, cut at its end, accepted by the stored check, and nothing else accepted); E-d(i) a closed tail
  2.2 s past a full chunk and a 29.6 s final chunk, E-d(ii) a pass with no timestamp, E-e an empty range and E-f a start
  in the padding (each still rejected, recorded with its kind and chunk, and its stretch listed); a start before the
  video; the order of the kinds; the breakdown's totals and order; and the revision check of the breakdown.
- The contract test `the_last_words_of_a_recording_are_kept_cut_at_its_end` runs the application over a 55 s stand-in
  whose last chunk decodes one sample past the end: the last segment is kept, presented with `end_us` the video's end,
  and the read of the end is complete. `every_rejection_kind_is_published_in_each_schema_that_lists_them` and the store
  tests `a_records_breakdown_of_rejections_is_checked_on_reading` and
  `a_segment_cut_at_the_source_end_round_trips_and_nothing_else_does` hold the record.
- **Measured by the synthetic tail probe** (P1, the `P07 local ASR` input `tail_probe`, run 49646066922 on 15 Dec, times
  only): 72 cases, under `base` and `small`, over two containers (MP4/AAC at 16 kHz on a millisecond timescale, and at
  44.1 kHz on a 90,000 timescale), final chunks of 6, 12, 20, 27.5, 29.6 and 30 s, and speech cut off, speech controls and
  silent-tail controls. **The decoded audio never ran past the video's end**, so E1's case did not occur there: E1 rests on
  the domain and contract tests above and on L-141's 32 ms over-run, and how often real containers over-run is not
  measured. Cut-off speech was kept in every cut case. The only rejections were four closed tails (E-d(i),
  `end_past_bound`) under both models, which ended 1.26 to 1.36 s past a 29.6 s final chunk; no pass without a timestamp,
  empty range or start in the padding occurred, and no segment started over a silent tail. Every other whisper.cpp
  behaviour in the diagnosis is read from the v1.9.5 source, not observed.

## 2026-12-15 note: a closed tail may run on two seconds past the audio (story Q19, E2a)

Amends the bound of the 2026-10-04 note: for audio that fills the window, the allowance past the audio is **two
seconds**, not one. The bound is now the padded window (30 s from the chunk's start) or two seconds past the decoded
audio, whichever is later; the constant is `PROVIDER_RUN_ON_ALLOWANCE_MICROS` (`crates/vsift-domain/src/asr.rs`), and
`PROVIDER_END_TOLERANCE_MICROS` keeps its one second for the `setup check` verification alone. It is the second change of
story Q19, after E1 and S6 above; the coverage rule for a wordless tail is a later change.

**What was seen.** The synthetic tail probe (P1, `P07 local ASR` run 49646066922, times only) found one rejection path on
whisper.cpp v1.9.5: where speech stopped just before a 29.6 s final chunk's end, `base` and `small`, over both containers,
closed the last words in a segment that started 0.14 to 0.30 s before the speech stopped and ended 1.26 to 1.36 s past
the audio. One second rejected it (`end_past_bound`) and listed 0.64 to 0.80 s at the end as words nobody placed. L-130
records run-ons of 1 to 2 s on `base_q5_1`, and story Q21 may bring a quantised `small`.

**The decision** (the planner's ruling of 2026-12-15): two seconds. It keeps every closed tail P1 and L-130 saw, with room
over the 1.36 s measured; 1.5 s would sit too close to it. A kept segment is still cut at the audio's end, so the longer
allowance never claims time past the audio, and the cut end is the audio's end, not evidence of where speech stopped
(L-130). **A pass with no timestamp stays rejected:** whisper.cpp ends it 30 s after its own start (`seek` + 30 s), far
beyond two seconds past the audio unless the pass starts within a chunk's first two seconds, where it covers nearly the
whole chunk like any first pass. Keeping such a pass at a tail could turn a listed gap into unlisted invented text (E2b,
not taken). `MERGE_RULES_VERSION` goes from 3 to 4, since the same chunks can now make a different transcript.

**What does not change.** The 30 s window bound for shorter audio, every other rejection, the unplaced stretch of a
rejected segment, the merge rules, the decoding profile, the contract's shapes and value lists. Every revision an
earlier release stored still reads: the bound only widens.

**Rolling back.** A release before this one reads a revision with a cut end more than one and at most two seconds past
audio that fills the window as damaged (`AlignmentMismatch`, reported as `INTEGRITY_FAILURE`), as L-130 records for the
2026-10-04 note. Start a new session in the older release.

**Evidence.** The domain test `a_closed_tail_that_runs_on_up_to_two_seconds_is_kept`: at a seam (a full 30 s chunk) and at
the end (a 29.6 s final chunk), run-ons of 1.36 s and exactly 2 s are kept with nothing rejected or listed, and 2 s plus
1 µs, and a pass with no timestamp, are rejected (`end_past_bound`) and listed. `a_chunk_filling_the_window_keeps_two_seconds_of_run_on`
and `a_stored_segment_ending_past_its_audio_is_valid_only_when_marked_cut` hold the bound for a run and a stored revision.

## 2026-12-16 note: a chunk's wordless tail is never counted as transcribed (story Q19, the coverage rule)

Amends what a transcribed chunk covers. It is the third change of story Q19, after E1, S6 and E2a above.

**What was seen.** whisper.cpp can stop writing words partway through a chunk and not say so: a pass with a single
timestamp ending, its no-speech gate on a later pass, or a tail pass that opens a segment and never closes it. Nothing is
rejected then, so nothing is unplaced, and the chunk's window counted the rest as transcribed: a word said there could not
be found, and a search over it was `complete`. In the M1 runs (`P14 real media`, 49654261259 and 49654340293, `small`) the
seams-shifted RM11 run's last chunk wrote nothing over its final 8 s of speech, 1108.14 to 1116.13 s.

**The decision** (the planner's rulings of 2026-12-15, option A):

- A chunk's **wordless tail** runs from its last written words (its last kept segment, or its last unplaced stretch,
  whichever ends later; its audio's start when it wrote neither) to the end of the part of the recording only it hears: the
  next planned chunk's window start, or the end of its audio for the run's last chunk. It is reported when longer than
  `WORDLESS_TAIL_MIN_MICROS` (one second, `crates/vsift-domain/src/asr/wordless_tail.rs`) and its audio there is above
  the -50 dBFS silence floor (`is_silent_pcm`).
- The merge reports each tail less what kept segments and unplaced stretches cover. A revision records them as
  `local_asr.wordless_ranges` (the stored record's optional `wordless_ranges`), and a search or read lists them as
  `transcript_coverage.wordless_ranges`: never transcribed, and not a gap. `transcribed_ranges`, `untranscribed_ranges` and
  `wordless_ranges` split the searched range exactly; `no_speech_ranges` lies inside `transcribed_ranges`.
- It may be a pause (the silence test passes room noise and breathing, so in practice the length is the trigger), so a
  wordless stretch alone does not make an answer `partial`, and the envelope `coverage` of a complete result stays `null`.
  Unplaced words still make it `partial`.
- **The judgement is made in two steps,** because one stored chunk answer serves several runs (ADR 0033, D5) and the same
  window can be one run's middle chunk and another's last. When a chunk is recognised, its audio after its last words is
  judged once, split where a next window would start (`audible_tail`), and stored with its checkpoint (`audible_tail` in
  the payload, under its digest; a checkpoint without it was written before the rule and is recognised again). Each run then
  takes the part only that chunk hears in it (`ValidatedChunk::with_wordless_tail`).
- A splice counts a superseded revision's wordless stretches outside its replaced range as untranscribed: over-reported,
  never a false transcript.
- `MERGE_RULES_VERSION` is 5: an open revision published under version 4 counted those stretches as transcribed, so a
  resume seals it as stopped rather than extend it under a different coverage.

**The threshold is one second** (the planner's ruling of 2026-12-16), from the four campaign reports (`P14 real media`
runs 47543800868, 47588576906, 47601389454 and 47610791238; 9.4 run-hours, `base` and `small`; a tail is counted a loss
where the run with seams moved has words over at least half of it). No threshold separates loss from pause: the pause time
listed is about 94 s an hour from half a second to six, because long pauses (8 to 23 s) dominate it. One second catches 45
losses and misses 8 (0.4 s an hour); two seconds catches 37 and misses 16 (1.3 s an hour). It lists 12.5 ranges an hour,
against 11.0 at two seconds. Below it, the merge's half-second tolerance takes over. [L-301](../planning/known-limits.md#l-301)
records what it over-reports and still misses.

**Rollback.** A release before this one reads a revision with `wordless_ranges`, and a checkpoint with `audible_tail`, as
damaged. Transcribe again in the older release, or keep this one.

**Evidence.** The domain tests in `crates/vsift-domain/src/asr/tests/wordless_tail.rs` (an audible tail is found, a silent
one is not, the threshold edge, the last chunk's tail to its audio's end, a tail after unplaced words, the merge's
subtraction, a stored tail cut to the chunk, and one judged answer giving each run its own tail); the application tests
`a_range_run_keeps_the_earlier_text_of_a_chunk_it_could_not_read` and
`a_chain_without_an_unread_part_records_nothing_and_covers_the_source`; and the contract tests
`the_coverage_lists_split_the_searched_range_exactly` and `a_search_whose_only_uncovered_part_is_wordless_is_complete`.

## 2026-12-16 note: the identity read after an answer runs beside the next chunk (story Q21; #361's rule still holds)

Changes no decision of the 2026-10-17 note; it changes when its read runs. The read after an answer hashes the executable and the model. For `small` that is 488 MB, measured at 1.3 to 1.4 s a read on a six-core test machine, where the note of 2026-10-17 measured about 0.3 s for `base`. A transcription of `small` spent it after every chunk, on top of recognition. Since the release after `0.4.1` the read starts once a chunk is answered and runs on the run's task **while the next chunk is decoded and recognised**. The answer still waits for it: it is kept in the run's seed, stored as a checkpoint and told to the run's observer (ADR 0033) only after the read finds the identity its key names. So "no answer is kept before an identity read that finished after the recognizer gave it" still holds. Only the last chunk's read has nothing beside it.

- **A read that refuses the model** ends the run as `model_changed`, as before. The next chunk is then dropped unfinished, and the recognizer's process handling ends it (a dropped run's whisper-cli is killed through its kill-on-drop job). A recognizer whose read answers at once is asked about no further chunk, because the read is polled first.
- **A next chunk that fails or is cancelled first** waits for the read. The answer before it is still kept and checkpointed, so a resume does not recognise it again, and then the failure is returned.
- **What a run reports does not move:** a chunk is kept when its read finishes, about the moment the sequential read finished, and the next chunk's progress and publication follow its own read.
- **Not taken:** reading only the model file's size and modification time between full reads (the planner's ruling of 2026-12-16). It would leave a swap that keeps both unseen.
- **Left:** L-146 is unchanged in kind. A swap undone between the two reads around one chunk is still not seen. Its window now runs from the read before the chunk's recognition to the end of the read beside the next one.

Tests: `the_next_chunk_is_recognised_while_the_last_answer_waits_for_its_identity_read`, `a_swap_found_beside_the_next_chunk_keeps_no_answer` and `an_answer_is_kept_before_the_failure_of_the_chunk_beside_its_read` (`crates/vsift-application/src/asr/identity_read_tests.rs`). The tests of 2026-10-17 pass unchanged.

## 2026-12-22 note: the time of words lost beside a dropped loop is listed; two guards against loops over noise tried and not taken (0.4.1, story Q25)

Amends the 2026-12-05 note on `r0-v2`. The decoding does not change: the arguments and the choice between the two answers are the
same, and so is every word, with one exception. Where part of the gap cannot be recorded, the first answer now stays, flagged, and
`0.4.1-rc.1` kept the second. That takes a flagged stretch that lies wholly outside the chunk's window. VSift's own decoder cuts the
start of the audio to the sample, so before the window it is not expected; after the window's end it is not ruled out when a
recording's audio starts late, because the length is counted from the first sample decoded (from reading the code; never seen).

**The fault.** When a chunk's second answer replaced a looping first one, only the loop's stretch was listed. Words the first
answer had written beside the loop, which the second did not have, were gone, and their time counted as transcribed. The candidate
`0.4.1-rc.1` has the fault; `0.4.0` decodes nothing twice. Under rc.1's rule (hosted `P14 real media` run 51036551043,
ubuntu-24.04, a build of `main`):

| Model and recordings | Chunks that kept a second answer | Lost beside the loop | Listed |
|---|---|---|---|
| `base`, RM03, RM05, RM09 and RM11, about 81 minutes | 4 | 14.50 s, 60 words | none |
| `small`, RM05 and RM09 | 3, all on RM05 | 46.04 s, 64 words | 3.00 s |

Whether those words were spoken is not known. **The change lists their time; it does not bring the words back.**

**The decision (the planner's rulings of 2026-12-22 on story Q25).** The gap holds the loop's stretch and every stretch where the first
answer had unflagged words and the kept answer has none (`ChunkLoops::stretches_lost_to`). It is judged by time: a second answer
that writes the same words with an earlier end lists the difference, unless it is half a second or less. If any stretch of the gap
cannot be recorded, none is: the chunk keeps its whole first answer, loop flagged (`ValidatedChunk::with_dropped_loop` returns
nothing); a stored chunk in that state is recognised again.

Stretches beside the loop are cut to the chunk's window, because a chunk's rules accept audio that reaches a little outside it, and the
chunk's coverage claims only the window. A sliver before it lies in the window of the chunk before, and one after it in the next
chunk's; neighbours overlap by five seconds and answer for it. A whole recording has no sliver at its two ends, because a segment is
kept only inside the recording. At the ends of a part (`--from`, `--to`) the sliver is outside the requested range, and the run claims
nothing there.

**Which stored identifier changes.** `MERGE_RULES_VERSION` goes from 5 to 6, and the decoding profile stays `r0-v2`.
- The profile names how the text was decoded, and no word differs. The rules version names what a run makes of its chunks'
  answers. Version 5 (story Q19) was the same kind of change: time counted as transcribed that later rules list.
- `0.4.1` carries this change without story Q19's, from `0.4.1-rc.2` on (#750), and calls its rules 3 where `0.4.1-rc.1` and every
  version since `0.3.0` have 2. The number is compared for equality only, and `main`'s own 3 to 5 are in no published version.
- An open revision published under another version is sealed as stopped with what it published, never extended under other rules.
- A job interrupted under an earlier VSift version is refused by `job resume`, because that version is part of its recognition key;
  that does not depend on this change.
- A finished revision does not record the rules version, so one made by `0.4.1-rc.1` cannot be told from a later one
  ([L-310](../planning/known-limits.md#l-310)).
- Builds of `main` between #731 and #741 have the same version string and different gaps; none was released.

**Tried and not taken: whisper.cpp's no-speech guard.** `-nth 0 -lpt -1.0` makes whisper.cpp write nothing for a pass it is very
unsure of. Over stretches with sound and no speech it writes words nobody said, most of them loops (L-199).
- **On every chunk** (run 50956577166, `base`): the words went from 2,860 to 2,804 on RM03, 1,340 to 1,190 on RM05, 3,918 to 3,788 on
  RM09 and 1,111 to 1,101 on RM11. It lost real speech: on RM11, the only recording with a reference, chunk 23 went from
  18 words to none, and the reference has a speaker there.
- **As a third decoding, only for a loop the second leaves standing** (run 51036551043): the loop was dropped when the third
  answer had no words over it, and no text of that answer was kept. With `base` it ran on seven chunks of the four recordings and
  dropped one loop (RM05, 0 to 28 s, 112 flagged words); RM03 from 80 to 100 s kept its 30 words. With `small` it ran on one chunk each
  of RM05 and RM09 and dropped nothing; over the five noise-only clips it dropped both loops (149 words became 3). It repairs clips of
  pure noise and too little of real recordings, for one more decoding of each such chunk.
- **The cause** (read in whisper.cpp v1.9.5's source; its effect on the clips is inferred, not traced): a pass under `-lpt` is retried
  only while its no-speech probability is under `-nth`, so `-nth 0` ends the retry and the pass is dropped. That probability is read
  from a row of the logits that only the first pass writes, so after a retry it is left over and close to zero, which is why the
  default guard does not hold either. Nothing whisper.cpp reports tells speech from invention: in run 50956577166 three words over music
  had a confidence of 100% and confirmed speech 97%.
- **Left for later:** a corrected no-speech probability in VSift's own whisper.cpp builds, which would let every chunk have the guard and
  the retry together. What remains until then is [L-305](../planning/known-limits.md#l-305).

**Tests:** the domain's `asr/tests/loop_retry.rs` (`a_kept_second_answer_reports_every_stretch_only_the_first_had_words_for`,
`a_sliver_before_the_window_is_not_a_lost_stretch`, `an_answer_whose_gap_cannot_be_recorded_is_not_kept`); the application's
`asr/loop_retry_tests.rs` (`words_a_kept_second_answer_lost_beside_the_loop_are_a_gap_too`, `a_resume_keeps_the_gap_of_a_dropped_loop`) and
`job/tests.rs` (`a_resume_over_parts_published_under_other_merge_rules_fails_loudly`); `the_merge_rules_version_names_what_the_merge_makes`.

## 2026-12-22 note: one language per run, and a flag where a stretch's language is in doubt (decoding profile `r0-v3`, after 0.4.1, story Q23; #539 and #474 stay open)

Amends decision 2's language detection and the 2026-12-05 note on `r0-v2`. whisper.cpp names the language of each 30-second chunk by
itself. On RM03, a talk in Turkish-accented English, it named Turkish for one chunk and wrote Turkish over English speech, and nothing
told a reader ([L-188](../planning/known-limits.md#l-188)).

**The decision (the planner's rulings of 2026-12-17 to 2026-12-22 on story Q23).** Hear first, then ask for one language.

1. **Every chunk is decoded as before:** language detection on, `r0-v2`'s arguments and its second decoding.
2. **The run's language** is the one a person gave with `--language`, or else the one most chunks were heard as. A chunk counts when its
   first answer has ten words or more and holds no recogniser loop. A language needs at least three such chunks and more than half of
   them. With none, no chunk is decoded again. With nothing said, a run keeps a language a person gave for an earlier run only when that
   run covered the whole range now transcribed, so one given for a part never becomes the whole recording's.
3. **A chunk heard as another language, with ten words or more, is decoded again** with `-l <the run's language>` and the same
   arguments: always when a person gave the language, and otherwise only when whisper.cpp put its own guess below 0.70. The new answer
   replaces the first unless it still loops or is unusable. Time that only the first answer had words for is listed in
   `unplaced_ranges`, as beside a dropped loop. If that time cannot be recorded, the first answer stays, flagged.
4. **The verdict on a chunk is made once and stored** in the run's record: the language its text is written in, the language it was heard
   as, the probability when it mattered, and whether a reader is told to listen (`language_suspected`). A read looks it up.

**When a chunk is flagged.** (a) It was heard as another language than the run's, whether it was decoded again or kept. With no language
for the run, any counted chunk in another language is enough, because nothing says which is right. (b) Its words do not read as the
language it is written in: more than half of its letters are in another script, or, for English, ten words or more of which fewer than
15% are common English words or at least 10% hold a letter outside a to z. A chunk decoded again is always flagged, under a given language too: speech
really in another language is often heard unsurely (below), and its new text can then be a translation. Each flagged segment names the
language first heard (`language_heard`). A flag makes the read `partial`,
as suspected repetition does.

**Text published while a run goes on is never rewritten** (ADR 0033). Chunk *k* is judged once chunks 1 to max(*k*, 4) are heard, from
those chunks alone, so a resumed run, which reads the stored first answers, decides the same. The first four wait for each other. One
that cannot change (too few words, or whisper.cpp was sure) is published at once and can then gain a flag, never lose one
([L-316](../planning/known-limits.md#l-316)). With `--language` nothing waits.

**Reading the probability.** whisper.cpp prints it only on stderr and only without `-np`, beside the model's and the audio's paths. So it
is asked in a process of its own (`-dl`, which stops after detection and writes no transcript), only for a chunk where it decides, or, under
a given language, for one that is decoded again, so that the record can say how sure the first guess was. That
stderr is held in memory, bounded, and searched for one exact line whose language must be the one the chunk was heard as. Nothing else
of it is kept, logged or put in an error. Anything unexpected reads as "not known". The first answer then stays, unless a person gave the language, and the chunk is flagged either way.

**Measured** on hosted runners (branch `q23/language-run`, run 51069287748, ubuntu-24.04, whisper.cpp 1.9.5; counts, times and
probabilities only):

| | `base` | `small` |
|---|---|---|
| Five noise-only clips: words today / by the majority / with `--language en` | 3 / 3 / 3 | 149 / 7 / 7 |
| RM03's misheard chunk | 75 to 105 s, `tr` at 0.538: 42 words, 37 of them a loop, become 69 English words with no loop | 50 to 80 s, `tr` at 0.586: 47 words, no loop, become 63 English words |
| RM09's chunks heard as Russian | five, at 0.666 to 0.885; 850 to 880 s (0.695) and 1,425 to 1,455 s (0.666) are decoded again in English, with 15.96 s listed; 900 to 930 s stays Russian | five, at 0.507 to 0.932; 925 to 955 s (0.507) is decoded again in English, with 0.96 s listed; 1,425 to 1,455 s (0.591) has nine words and stays; 900 to 930 s stays Russian |
| RM05 and RM11: chunks decoded again | none | none |

- **Ten words, for `--language` too.** With a minimum of one word, `base` wrote 6 words over the noise clips with `--language en`, where
  it writes 3 today.
- **Three letters for a word** in Han, kana, Thai, Lao, Khmer and Burmese, which are written without spaces, for these language rules
  only. Counted by white space, a Chinese recording's chunks would have no say and three misheard ones would make it English. Three is a
  cautious choice, not a measurement ([L-314](../planning/known-limits.md#l-314)).
- **No probability separates a wrong guess from real foreign speech.** RM03's misheard chunks are at 0.538 and 0.586; RM09's chunks heard
  as Russian go down to 0.507. 0.70 was set before this run and was not moved after it. So below 0.70 real Russian can become English
  text, always flagged, and above it a wrong guess stays, flagged ([L-314](../planning/known-limits.md#l-314)). How much of each of those
  chunks is Russian speech has not been listened to.
- **Three votes** fix RM03 with both models, and no recording's run took a language other than English. Two votes gave the same, so the
  stricter number stays.
- **The word rule** (2026-12-18, `small`, RM01, RM03, RM06 and RM11): none of 146 English chunks met either half; the lowest share of
  common words was 22%, and no word held a letter outside a to z. RM03's Turkish had 7 to 8% and 31 to 36%. The list is in
  `crates/vsift-domain/src/asr/language.rs`, compiled for VSift.

**Not taken.**
- **Asking for the language on every chunk** (`-l en` throughout) saves 22 to 24% of the time, but over noise `base` then wrote 15 words
  where it writes 5 with detection (run 50200486507, loops dropped): under a fixed language whisper.cpp's no-speech guard does not work.
- **The majority taken after the last chunk** would rewrite published text.
- **The newest of several earlier runs that cover the range.** A revision keeps the runs its text comes from without their order. When
  they were given different languages, or one of them none, nothing is inherited.
  The rule sees only runs whose text is still in the revision, so an older run can be the only one left to go by.
- **A flag for a fluent translation.** Speech in another language that whisper.cpp heard as the run's own, and wrote in it, has no sign to
  go by ([L-312](../planning/known-limits.md#l-312)).

**Which stored identifiers change.** The decoding profile goes from `r0-v2` to `r0-v3`, so no checkpoint, seed or job of an earlier release
is reused, and `job resume` refuses a job one left (`JobRecordedWithAnotherRecognizer`). A given language is one more line of the
recognition and seed keys, the request digest and the revision's identity, and only when it is given. The merge rules version does not
change, because the same stored answers merge as before. A revision may hold segments of `r0-v1`, `r0-v2` and `r0-v3`, each naming its own.

**Rollback.** A release before this one reads a revision or a checkpoint of `r0-v3` as damaged. Transcribe again there, or keep this one.

**Tests:** the domain's `asr/tests/language.rs` and `search/tests/language.rs`; the application's `asr/language_tests.rs` (a lost stretch is
listed, a published run equals one that was not, a mark is gained and never lost, a resume decides the same); the opt-in
`engine_jobs.rs` (`a_jobs_language_reaches_its_first_window_and_its_whole_run`, run by the `P07 local ASR` workflow); `whisper_output.rs`
(`a_named_language_changes_one_argument_and_the_probe_is_a_closed_list`, `the_probability_is_read_from_exactly_one_pinned_line`);
`local_asr_store.rs`; and the contract's `language_contract.rs`.

## 2026-12-28 note: the speed table measured again (`0.5.0-rc.1` and `main`)

The measurement of 2026-12-03 was repeated for the README's speed table, because the decoding profile has since gone from
`r0-v1` to `r0-v3`. **These are measurements, not release evidence.** All figures are read from the job logs. The two runs
measured different commits; the commits between them change setup, web page videos and texts, and no transcription code.

**Accuracy and a timing clip:** `P07 local ASR` run 52371206989 with `larger_profiles`, on `v0.5.0-rc.1` (`bbc046a6`), the same
synthetic corpus, noisy set and four recogniser threads as on 2026-12-03. Ubuntu 24.04 and Windows 2025, 4 logical CPUs each.
Where the two differ, Ubuntu is given first.

| Profile | Clean WER | Critical terms | Noisy set WER, clean / 20 / 10 / 5 dB: Ubuntu | The same: Windows | Real-time factor | Peak memory |
| --- | --- | --- | --- | --- | --- | --- |
| `base` (default) | 3.25% / 4.06% | 33 of 35 | 5.11 / 5.33 / 5.11 / 7.24% | 4.90 / 5.33 / 5.11 / 7.24% | 0.274 / 0.261 | 315 / 334 MiB |
| `base_q5_1` | 4.06% | 34 / 33 of 35 | 5.54 / 4.90 / 5.11 / 7.67% | 5.33 / 4.90 / 4.05 / 7.24% | 0.281 / 0.251 | 230 / 249 MiB |
| `small_q5_1` | 0.81% | 34 of 35 | 2.77 / 2.13 / 2.34 / 2.13% | 2.98 / 2.34 / 1.91 / 1.49% | 0.890 / 0.786 | 498 / 515 MiB |
| `small` | 0.00% | 35 of 35 | 2.34 / 2.98 / 2.55 / 1.91% | 2.34 / 2.98 / 2.34 / 1.91% | 0.924 / 0.858 | 783 / 802 MiB |

**Time on real recordings:** `P14 real media` run 52371206785, on `main` at `d5750e61`, Ubuntu 24.04, 4 CPUs. Every item passed with
both models, and no chunk was decoded twice. Seconds, with the real-time factor. "Transcription" is the campaign's
`transcript retranscribe` over the whole recording; "whole command" is the bare `vsift <video>`, a separate run that also finds the screen
changes and writes the files and frames.

| Recording | Length | `base`: transcription | `base`: whole command | `small`: transcription | `small`: whole command |
| --- | --- | --- | --- | --- | --- |
| RM01 | 135.958 s | 34.1 (0.251) | 47.1 (0.346) | 112.8 (0.830) | 138.7 (1.020) |
| RM07 | 579.163 s | 151.1 (0.261) | 180.3 (0.311) | 468.2 (0.808) | 516.6 (0.892) |
| RM10 | 201.201 s | 47.7 (0.237) | 69.2 (0.344) | 146.7 (0.729) | 173.6 (0.863) |

**The README's minutes** are these factors times 60, as the range over every measurement of the two runs. Transcription, over the three
recordings and the 188.7-second synthetic clip on both systems: 14 to 16 minutes for an hour with `base` and 44 to 55 with `small`. The
whole command, over the three recordings on Ubuntu: 19 to 21 and 52 to 61. No hour-long recording was timed. Reading on-screen text and
labelling speakers are not in these times.

- **The processors.** Windows logs "AMD64 Family 25 Model 17 Stepping 1" with 4 logical CPUs. The Ubuntu names are not in the log.
- **The timing clip on Ubuntu took longer than on 2026-12-03:** `base` 0.274 against 0.154, `small` 0.924 against 0.450. That day's
  machine was an Intel Xeon 6975P-C. The real recordings came out slightly quicker than in the first campaign (overall `base` 0.254 against
  0.261, `small` 0.794 against 0.820), and hosted machines differ from run to run: the tag's own P07 run earlier the same day,
  52314712687, gave `base` 0.241. So a different processor is a likely cause, and it is not shown.
- **`small_q5_1` was a little faster than `small` on both machines here,** where it was slower in the first measurement. So
  "slower on these x86 runners" above holds for the runners of that day only; why it differs is not shown. The
  choice of `small` also rests on its accuracy and is not reopened here.
- **Not repeated:** the word error rate against the human captions of RM01 and RM07 (the logs hold no words), and macOS.
- **Not shown:** the gain on a computer with more than four threads. These machines have four.

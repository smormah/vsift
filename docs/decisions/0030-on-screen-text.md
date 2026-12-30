# ADR 0030: On-screen text (OCR)

- Status: Accepted (the maintainer, 2026-10-21). Decisions 1 to 6 are the maintainer's, after the
  engine evaluation of [`ocr-engine-evaluation.md`](../planning/ocr-engine-evaluation.md);
  decisions 7 to 12 were proposed by the OCR work and accepted by the maintainer the same day as
  recommended, the default period of 10 s included; decision 13 (`ocr search`) is the maintainer's
  choice of the same day, after the first hosted run showed that text read off a recording without a
  transcript could not be searched.
- Date: 2026-10-21
- Release: 0.3.0
- Refines: [ADR 0003](0003-external-runtime-adapters.md) (an engine is an external
  adapter), [ADR 0007](0007-managed-runtime-provisioning.md) (managed components),
  [ADR 0018](0018-visual-candidate-index-and-transcript-search.md) (search and the visual
  candidates) and [ADR 0019](0019-evidence-navigation.md) (exact frames)
- Register: L-202 to L-204 in [`known-limits.md`](../planning/known-limits.md)

## Context

A screen recording often says more on the screen than in speech: an invoice number, an error
dialog, a status line, a value that changes. Until 0.3.0 VSift could find only what was said;
an agent had to look at frames one by one to find what was shown. On-screen text must become
searchable evidence without breaking what makes VSift's evidence trustworthy: every claim cites
the exact frame and place it came from, coverage says what was not read, nothing runs without
the user asking, and an engine is an adapter, never a dependency of the domain.

The engine evaluation (step 1, hosted workflow only) compared Tesseract 5.5.3, PP-OCR (PaddleOCR's
models on ONNX Runtime) and ocrs on synthetic screens with exact truth and on real recordings
(RM01, RM04, RM10), all read from frames VSift itself extracted. PP-OCRv5 mobile with the Latin
recognizer read 99% of the synthetic lines exactly, against 74% for Tesseract and 92% for
Tesseract on frames enlarged twice, at about half a second a frame on four threads.

## Decisions

### 1. Engine: PP-OCRv5 mobile, Latin, on ONNX Runtime, through VSift's own runner (maintainer)

The engine is PP-OCRv5 mobile detection with the Latin-script recognizer, run on Microsoft's ONNX
Runtime by `vsift-ocr-runner`, a small Rust program in this workspace
(`crates/vsift-ocr-runner`). The supervisor runs it as an external tool; it is never linked into
the engine crates. `unsafe` stays forbidden in it. It reaches ONNX Runtime through the `ort`
wrapper crate only if that crate passes the dependency review of `AGENTS.md`; otherwise another
way is proposed. The runner takes image paths and writes bounded JSON Lines: per line a box,
text and confidence.

The runner's pipeline (detection resize, normalisation, the DB post-process, reading order, line
crops, recognition one line at a time and CTC decoding) is pure Rust over an `Inference` port, so all of it
is tested without the runtime; only the two model calls go through ONNX Runtime.

### 2. Publishing (maintainer)

VSift-built engine binaries are published on this repository's GitHub releases under their own
tags (for example `ocr-runner-v0.1.0`), built and attested by a protected workflow like
`release.yml`, and never marked latest. The engine release workflow and the cross-platform
managed-install system are owned by the infrastructure work; the OCR work supplies the runner
crate, its build recipe and the catalogue entries' data (runner, ONNX Runtime and the two models
as components).

### 3. Platforms (maintainer)

Managed installs on Windows, macOS and Linux. Until they exist, a user registers a runner with
`setup configure ocr-runner --executable <path>`, gives one with `ocr --runner`, or puts
`vsift-ocr-runner` on `PATH`.

### 4. Frames: the candidates plus one frame every N seconds (maintainer; N = 10 s, accepted with decision 8)

The plan of a range is the representative frame of every visual candidate in it and one frame
every `--period-us`. **The default period is 10 s** (1 s to 10 min): the same grid the visual
index guarantees a candidate on, so on a static screen it adds little, while a value that changes
inside a screen that looks the same to the candidate rule (a counter, a clock, a progress figure)
is still read at least every 10 s. The period is settable per call. Coverage counts every planned
read as read, failed, unresolved or pending.

### 5. Opt-in, explicit, bounded and resumable; Latin first (maintainer)

`ocr <session>` is a command of its own. Nothing runs it implicitly, and nothing else needs the
runner. A call reads at most `--max-frames` frames (1 to 200, default 40) within 300 s, commits
one index revision and stops; calling it again for the same range continues with what is
pending. Only Latin script is read; other scripts are later work (L-202).

### 6. Search covers on-screen text, additively (maintainer)

`search` finds on-screen text with its frame, time and region. The v1 contract changes only
additively: a new command, new schemas and an optional member of the search results.

### 7. The screen-text index (maintainer, as proposed)

Each `ocr` call that attempts a frame commits one immutable `screen_text_index_record` artifact:
a revision holding every frame of the one before it. A frame is identified exactly (stream, time
base, timestamp, time, displayed size), lists the planned reads that resolved to it, and has an
outcome: `read` with its lines (identity, upright region inside the frame, text, the engine's
uncalibrated score in basis points, and whether the runner cut anything), `image_rejected` or
`engine_failed`. Reads that resolve to no frame are kept as `unresolved`. Every identity is
derived from the session, source, stream, profile, engine build and frame, so a record is checked
again when it is read and in `bundle validate`. The record holds no pixels. Bounds: 4,096 frames,
256 lines a frame, 200,000 lines, 512 characters a line, 48 MiB a record, 64 records a session.

**One engine build per index.** The engine build is the runner's SHA-256 and version, the runtime
version and the two model digests. A call by another build starts a new index; text read by two
builds is never mixed, and only the newest index is searched. A frame a build failed on is not
read again by that build.

*Since the [note of 2026-12-22](#note-of-2026-12-22-the-quick-reading-ocr---reading-quick-story-q22-pr-2) on the quick reading:* a
complete reading replaces a quick one, and a frame that took a line from it can go back to pending, so a revision need not
hold every frame of the one before it. Only the newest is still read.

### 8. How a call reads (maintainer, as proposed)

The order is part of the contract: validate; resolve the runner (no runner is
`MISSING_CAPABILITY` before any work); list the range's candidates through `candidates`, which
analyses missing windows as it does for itself; plan; prepare the media tools and the session's
copy as the evidence commands do; resolve each pending read to the first displayed frame at or
after its time (a candidate's exactly to its own frame); extract the frames as PNG into the
session's private work folder; run the runner in batches of at most 8 images; compare the copy's
identity a last time; commit, merging onto a concurrent call's revision at most three times. A
call that stopped after reading something keeps it and is `partial`; one that read nothing and
stopped fails and commits nothing.

The runner is run with a closed argument list, an empty environment, its own folder as its
directory (the frames are handed over by absolute path in the session's private work folder), the
threads it was given (taken from the session root's admission capacity) and the supervisor's
deadline and kill. Its output is at most 4 MiB, checked strictly: protocol 1 or 2 (see the note of
2026-12-18), one `image` record per image given, lines inside their image. Anything else is the
runner's failure, never data.

### 9. The `ocr` result (maintainer, as proposed)

`screen-text-data.schema.json`: the range read, the newest index (identity, revision, engine,
counts), the frames this call attempted, why it stopped, and the range's coverage (scope
`screen_text`: planned, read, failed, unresolved, pending, the period and whether the candidates
are all known), with the visual index's gaps. The envelope `coverage` is `truncated` and the
status `partial` with a fixed warning exactly while a read is pending or failed or the candidates
are not all known; its reasons are `frames_pending`, `frames_failed` and the candidate gap reasons.

### 10. Search results (maintainer, as proposed)

A search first page carries `screen_text`: the query's occurrences in the newest index within the
searched range, matched by the transcript's normalisation and rule, at most the page's limit, with
the total. A line read on consecutive read frames with the same words in the same place (at least
half of the smaller region overlapping) is one occurrence, cited by its first frame and region,
with the time of the last such frame and the number of frames. `state` is `not_run`, `partial` or
`complete`, with the same coverage block.

The member is on the first page only and never changes the search's status or envelope coverage.
Two reasons: the transcript's cursor, status and coverage are published and pinned since 0.1.0,
and an interleaved ranking of spoken and shown text would need a cursor over two indexes that can
change independently. The page limit bounds the hits, and `total_hits` says when there are more;
`--from` and `--to` narrow them.

### 11. Skill and help (maintainer, as proposed)

The skill's command reference names `ocr` in the `explicit` class: an agent runs it when the user
asks for text on the screen, not on its own. This is the one skill change, so the 0.3.0 cut needs a
new trial freeze.

### 12. Older releases (maintainer, as proposed)

A release before 0.3.0 does not know the new artifact kind and refuses a session or bundle that
holds one (`UNSUPPORTED_SCHEMA` or `INTEGRITY_FAILURE` from its strict reader); a session without
on-screen text is unchanged. This is recorded as L-203 rather than avoided, because silently
skipping an unknown artifact would break the strict-bundle rule.

### 13. `ocr search`: on-screen text is searched with or without a transcript (maintainer)

`search` refuses a session without a transcript (since P08), and its `screen_text` member rides on
its first page, so text `ocr` read off a silent recording could not be found at all. Making search's
transcript members optional would not be additive. So `vsift ocr search <session> --query <text>
[--from --to] [--limit] [--cursor]` (`ocr-search-data.schema.json`) pages every on-screen
occurrence of one session, with or without a transcript, by the same matching and grouping as
decision 10, with `total_hits`, the `state` and coverage block, and a cursor of its own bound to the
session, the index revision (a new `ocr` revision ends it), the range, the normalised query and the
session's expiry. Its envelope is `partial` with a fixed warning while the state is not `complete`
(reasons `not_run`, or `frames_pending`, `frames_failed`, `candidates_incomplete`). `search` and its
first-page member stay as they are. The use case (`page_screen_text` in `vsift-application`) reads one
session's index and nothing else, so the search across kept sessions planned for 0.3.0's second wave
calls it once per session.

**Note of 2026-10-30 (ADR 0035).** The search across kept sessions does not call `page_screen_text`
once per session, as this decision expected: that use case pages with a cursor of its own for one
session, while a search across bundles ranks every hit together under one cursor. It calls the domain
function beneath it, `screen_text_occurrences`, so matching and grouping stay in one place.

## Note of 2026-10-21: a call bounded to analysed windows (for ADR 0033)

ADR 0033's background `prepare` job runs OCR as one of its streams after its visual stream has
analysed the windows, and must never start visual analysis from OCR. The engine's `ocr` operation
takes `ScreenTextWindows`: `AnalyseMissing` (what `vsift ocr` does, the default) or `AnalysedOnly`,
which plans only the candidates and periodic reads inside windows the visual index has recorded
(`plan_analysed_windows` in `vsift-application`, per session) and fails with `WindowsNotAnalysed`
(`INVALID_ARGUMENT`) while no window is. The periodic reads of the other windows are counted apart
in the coverage block's `awaiting_analysis`, which keeps coverage incomplete (envelope reason
`frames_awaiting_analysis`); they join the plan once their windows are analysed. Calls stay bounded
(40 frames by default) and resumable.

## Note of 2026-10-21: one line at a time, and the parity measured (decision 1)

The reference pipeline reads lines in batches of six, each padded to the widest; the hosted
characterisation (L-204) showed that this padding, like cutting a slightly rotated rectangle instead
of an upright one, changes 5 to 7% of real-recording lines in the reference itself. The runner now
reads each line alone, so a line's text never depends on its neighbours; on identical crops it writes
the reference recogniser's text for 98% of real-recording lines, it is about twice as fast, and its
synthetic accuracy is unchanged.

## Note of 2026-10-21: the `ort` dependency review (decision 1)

The coordinator gave the download go for `ort` and `ort-sys` 2.0.0-rc.13 and `libloading` 0.9.0 on
2026-10-21 (rc.15 was refused: under two weeks old). The review under `AGENTS.md`:

- **Need:** the runner must call ONNX Runtime's C API; writing that binding ourselves would need
  `unsafe`, which this crate forbids. `ort` holds the raw calls; the runner uses only its safe API
  (`init_from`, the session builder, `run`, `try_extract_tensor`, the model metadata). The runner
  keeps `#![forbid(unsafe_code)]`, and the governance check holds it.
- **Features:** `default-features = false, features = ["load-dynamic"]`: no `download-binaries`
  (the build never downloads ONNX Runtime), no TLS, no `ndarray`, no `tracing`; the library is
  loaded at run time from the runner's own `onnxruntime` folder by absolute path. Compiled graph:
  `ort`, `ort-sys` (no build-time dependency enabled), `libloading` 0.9.0 and the already-locked
  `smallvec`, `cfg-if` and `windows-link`. Only `vsift-ocr-runner` depends on them; no engine crate.
- **Licences:** `ort` and `ort-sys` MIT OR Apache-2.0; `libloading` ISC. `cargo deny check`
  (advisories from the local database of 2026-10-20, bans, licences, sources) passes.
- **Lock-only entries:** `ort`'s `std` feature names `ndarray?/std`, so Cargo records `ndarray`
  0.17.2, `matrixmultiply` 0.3.11, `rawpointer` 0.2.1, `portable-atomic` 1.15.0 and
  `portable-atomic-util` 0.2.8 in `Cargo.lock` although nothing enables them (`cargo tree` shows
  none compiled). All are MIT OR Apache-2.0 and pass `cargo deny`.
- **Maintenance:** `ort` (pykeio) released rc.13 on 2026-07-28, rc.14 and rc.15 since; about 9
  million downloads in the last 90 days. `libloading` (nagisa) 0.9.0 of 2025-11-05, a foundation
  crate of the ecosystem. rc.13 needs ONNX Runtime 1.17 or newer and accepts 1.31.0.
- **What `ort` can still do that we guard:** it panics if its API is used before a library is
  loaded, so the runner loads the library first and turns every refusal into a typed failure; a
  panic that remains ends the runner's process, which VSift reports as the runner's failure.

## Note of 2026-10-22: the review's fixes (RV-2), before the first merge

A focused review of the draft found one high and four medium defects; each is fixed with a test
that fails without it. Protocol 1 has not shipped, so it is changed in place, not versioned.

- **Decision 1, a bounded detection map.** A frame of an extreme aspect ratio (128 × 125,000
  passes the 16-megapixel bound) was enlarged to a map of about 500 million pixels. The
  enlargement is now capped so the map stays within `max_side`² (4 M pixels) before its sides are
  rounded, and a map over 8 Mi pixels is refused as `image_invalid` before anything is reserved.
  The cap was preferred over refusing such frames or capping the longer side, because it leaves
  the measured pipeline's map unchanged for every aspect ratio up to about 7.4 to 1.
- **Decision 7, one build per index proven at every read.** `describe` and every `read` hash the
  runtime library and both models before loading them; `describe` names the library's digest, and
  `read`'s greeting names the runner version, the runtime version and the three digests. Before
  each batch VSift hashes the executable again; a batch whose executable or greeting is not the
  build `describe` reported is refused as `build_changed` (`INTEGRITY_FAILURE` when nothing was
  read) and nothing of it is kept; batches before it, each proven by its own greeting, are kept.
- **Decision 5, the 300 s bound holds.** Every media and runner process of a call gets the lesser
  of its own deadline and the time the call has left, and none starts once nothing is left; the
  call then stops as `deadline_exceeded`. Only the final commit follows the bound.
- **Decision 7, a full index costs nothing.** Before anything is read, the frame budget is clipped
  to the room the index has left: its 4,096 frames, and its 200,000 lines counted as if each new
  frame held its 256. With no room the call stops as `index_full` (additive in the result) without
  reading a frame, and a session that already holds 64 revisions fails with `RESOURCE_LIMIT`
  before the runner is started. The plan-size ceiling this leaves is recorded in L-202.
- **Decision 10, search never fails because of on-screen text.** The first page reads the
  screen-text index first, and the visual index only when there is a screen-text index. An index
  that cannot be read is named in the member (`unavailable`: which index, and `integrity_failure`,
  `unsupported_version` or `unreadable`), with the new state `unavailable` when it is the
  screen-text index; the search's status, coverage and transcript hits are unchanged.
- **Decision 8, the wording.** The runner's directory is its own folder, as the code always did;
  the decision now says so.
- **The managed store's flat folder (the planner's decision of 2026-10-22).** The runner finds the
  runtime and the models in `onnxruntime/` and `models/`, or flat beside its executable, as the
  managed store keeps a component's files; every basename is unique. The digests are of the files
  the run loads, in either layout.

## Note of 2026-11-18: the runtime comes from Microsoft's NuGet package (decision 1; L-254)

Microsoft's GitHub release archives of ONNX Runtime 1.31.0, which the runner's stage tool pinned,
began to answer 404 on 2026-11-18, the repository with them, and no official address serves them.
The planner ruled for Microsoft's own package of the same release commit: `Microsoft.ML.OnnxRuntime`
1.31.0 at nuget.org (MIT). `tools/p16_ocr_runner.py` pins the package by size and SHA-256, holds it to
the SHA-512 nuget.org publishes, and pins each library and licence member it takes; a hosted job
runs `dotnet nuget verify --all` on it (Microsoft's author signature, NuGet.org's repository
signature). The decision is otherwise unchanged: the same version, the same runner, the same
models. Its Linux and Windows libraries are byte for byte the archives'; its macOS library is a
different file of the same release, whose digest `KNOWN_RUNTIMES` names as 1.31.0 beside the
archive's. The parity and labels were measured again on all three systems (hosted `P16 OCR runner`, run
44370591117) and equal the recorded figures exactly: 99.3 to 99.7% text agreement on the synthetic
lines, 93.1, 88.6 and 90.4% on RM01, RM04 and RM10, the labels 30/34, 18/20 and 25/29, and Windows
and macOS identical to Linux ([L-254](../planning/known-limits.md#l-254)).

## Note of 2026-11-20: the managed install (decision 2; ADR 0032, W5b; L-225)

The runner is published (`ocr-runner-v0.1.0-r1`, one archive per system, with ONNX Runtime and the two models inside)
and the managed catalogues of Ubuntu 24.04 x86-64, Windows x86-64 and macOS arm64 install it as the optional group
`ocr` (`vsift setup plan --include ocr`, or the door's `--include on-screen-text`): one component, `ocr_runner`,
installed flat (the layout of the note of 2026-10-22). `vsift ocr` resolves the runner as `--runner`, then the one
registered with `setup configure ocr-runner`, then the managed one, then `PATH`; the runner's per-read proof of its own
build (RV-2 finding 3) is unchanged and is what the install's hosted check reads back, in the index's `engine` digests.
Decision 2's "until the managed install exists a user registers a runner" is therefore no longer the only way; it
remains one ([ADR 0032](0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md), its note of the
same date).

## Note of 2026-12-04: where a reading's time goes, measured (0.4.0, story Q4; L-271)

Why: in the maintainer's work-machine trial of 3 Dec 2026, `vsift ocr` read about one frame in 5 s on an ordinary
Windows laptop (40 frames in 199 s). Before changing anything, story Q4 measured where one reading's time goes.

**How.** `P16 OCR runner` gained dispatch-only timing jobs (`-f checks=timing`, `tools/p16_ocr_timing.py`): dense
synthetic screens of known text (a 20 px caption, then columns of interface-like lines at 11 to 20 px: 94 lines at
1920x1080, 169 at 2560x1440, one dark screen in four), on hosted Ubuntu, Windows and macOS. The runner is timed from
outside as VSift runs it, each step of a reading is timed inside one process by the runner crate's `ocr_timing`
example (which runs the runner's own steps), and `vsift ocr` is timed end to end on Linux and Windows. Runs
47216675113 and 47221649528.

**Where the time goes** (Windows, 1920x1080, two threads, the default; run 47216675113; per frame):

| Step | Time |
| --- | --- |
| Reading the lines (94 recogniser runs, one line each) | 0.79 s |
| Finding the lines (the detector on a 1920x1088 copy) | 0.22 s |
| PNG decode, the detector's input and its boxes | 0.05 s |
| Starting the runner, hashing the build and loading the models | 0.025 s (about 0.2 s a run of 8 frames) |
| VSift's own listing, extraction, PNG write and commit | about 0.15 s |
| `vsift ocr`, end to end | 1.24 s |

So **a frame's time is mostly its lines, and grows with the text on screen**: 2560x1440 with 169 lines took 1.9 s on
the same runner. Starting the runner and loading the models is not the cost, so keeping one runner process for a
whole call would save about 0.02 s a frame. The trial's 5 s a frame fits a slower laptop reading a screen with more
text; it is not a defect of the call's shape.

**What did not help, measured:**

- **More threads.** On the 4-vCPU Linux and Windows runners (two physical cores) four threads read no faster than
  two; macOS (three cores) gains about 20% from two to three. The default stays two, which leaves admission room for
  a frame extraction.
- **Recognising lines of the same width together.** No faster: the recogniser's work grows with the width it reads.
- **Several one-thread recognisers reading different lines at once.** Readings identical, but within run 47221649528,
  at two threads, the runner alone was only 9% faster on Windows and 7% on Linux, and 29% on macOS: short of the 25%
  the planner set for a runner release in `0.4.0`. The hosted Linux and Windows runners have two physical cores, the
  wrong machine to judge parallelism, so it is kept on branch `q4/parallel-recognisers` for `0.4.1`, to be measured
  on a machine with at least four physical cores first.

**Not taken in `0.4.0`: a smaller detection input.** Capping the detector's longer side at 1280 saves about 0.11 s at
1080p and found every synthetic line (376 of 376, against 375 of 376 today), but it changes what is read on 3 of 4
1080p frames, and the real recordings of the test set are 720p, so nothing real shows its effect. It needs a real
1080p check first (an issue for after `0.4.0`).

**What is read is unchanged.** Across 1, 2 and 4 threads every line, confidence and box was identical on all three
systems, and a frame read alone and in a run of eight gave the same lines.

**Hosted runners vary.** The same configuration (the runner alone, Windows, 1080p, two threads) measured 1.08 s a
frame in run 47216675113 and 2.12 s in run 47221649528, so a comparison holds only within one run; the numbers above
are each from one run.

## Note of 2026-12-05: the default threads stay two and fit the root (0.4.0, story Q8; L-271)

Story Q8 was planned for `0.4.1`; the planner brought it into `0.4.0` on 2026-12-06, at the cut of `0.4.0-rc.1`.

Why: a reading's time is the cost a user notices first ([L-271](../planning/known-limits.md#l-271)), and story Q8
aimed at 30% faster with the same output. On a six-core machine (LOKI, 5 Dec 2026, one session, three rounds a build),
`vsift ocr` read 21 to 24% faster at four threads than at two (2.69 to 2.12 s a frame at 1920x1080, 4.00 to 3.06 s at
2560x1440). So Q8 first made the default follow the machine: four threads on a machine of four or more, less a unit
left free on the root, which is three on a desktop root.

**The gate refused it.** `P16 OCR runner`, `checks=timing`, run 47576446389 at `846a7458`: `vsift ocr` end to end, one
call of 12 frames at each setting on hosted runners of four hardware threads, seconds a frame:

| System | Size | 2 threads | 3 threads | 4 threads | 3 against 2 |
| --- | --- | --- | --- | --- | --- |
| Linux x64 | 1920x1080 | 1.939 | 2.301 | 2.042 | 19% slower |
| Linux x64 | 2560x1440 | 3.116 | 3.669 | 3.515 | 18% slower |
| Windows x64 | 1920x1080 | 1.935 | 2.163 | 2.022 | 12% slower |
| Windows x64 | 2560x1440 | 3.134 | 3.467 | 3.203 | 11% slower |

The runner timed on its own in the same run (medians of several runs) agrees, and on macOS (three cores) three
threads was slower than two as well. Such a runner is probably two physical cores with two hardware threads each; the
gain on LOKI came from six physical cores.

**The decision (the planner, 5 Dec 2026).** When a call names no `--threads`, `ocr` and `clocks` read with two
threads, or the root's whole capacity when that is smaller (`vsift_domain::screen_text_threads`).

- **Why not a rule on the machine:** the standard library counts hardware threads, not physical cores. A rule on
  hardware threads would slow the many machines of two cores and four threads, and a rule at eight or more would miss
  six-core machines like LOKI and still catch four-core, eight-thread ones. Counting physical cores needs platform code
  or a new dependency, so it is the open lever for thread count (L-271), not part of Q8.
- **A later rule should leave a unit free on a desktop root:** admission is taken a batch of eight frames at a time. A
  reading that held every unit would answer `BUSY` to a `frame get`, crop or clip for a whole batch, 15 to 25 s, longer
  than the CLI's two automatic retries. An assistant often runs those beside `ocr`.
- **What is read is unchanged.** The thread count is not part of the engine build (the runner's and models' digests).
  Readings were byte-identical at one to four threads on the hosted systems and on LOKI.
- **A later batch the root cannot admit** (other calls took the room between two batches) ends the call as any engine
  stop does: what was read is committed and the batch's frames stay pending (`partial`, `stopped` `engine_failed`).
  This was the answer before, at any thread count, and a test now pins it (L-278). Only a first batch not admitted
  fails with `BUSY`.
- **Before 0.4.0** a root of one unit refused an `ocr` call that named no threads (`RESOURCE_LIMIT`), because the fixed
  default of two exceeded it. The default now fits the root.

**Not taken: reading each identical line once.** A line image byte-identical to one already read in the same runner
run (eight frames) would reuse that reading, unchanged by construction, but only in a new runner release. Before
building it, story Q8 counted how often that happens on real recordings. `P16 OCR runner` gained a dispatch-only
`repeats` job beside the timing jobs (`-f checks=repeats`, `tools/p16_ocr_repeats.py`, the runner crate's
`ocr_repeats` example). It rebuilds the frames a default `vsift ocr` reads (every candidate and one frame every
10 s), runs the runner's own detection and line crops on them eight at a time, and reports counts only. Run
47573842272:

| Recording | Planned reads | Lines | Lines repeated within a batch | Recogniser width repeated | Frames repeated |
| --- | --- | --- | --- | --- | --- |
| RM01 | 40 | 2,280 | 13.0% | 11.5% | 2.9% |
| RM04 | 169 | 4,439 | 4.3% | 3.3% | 0.6% |
| RM10 | 128 | 8,970 | 34.9% | 33.1% | 0% |
| RM03 | 706 | 16,810 | 5.4% | 4.6% | 0.15% |

- The bar was at least 30% on RM03 and on one screen recording, and only RM10 cleared it. RM03's 706 planned reads
  equal the frames A1's comparison read, so the plan is VSift's.
- The runner stays `0.1.0`.
- Reusing a whole frame's reading when the frame is byte-identical to one already read needs no release, but decoded
  video almost never repeats a frame byte for byte, so that falls away too.
- A later design starts from [L-271](../planning/known-limits.md#l-271)'s note.

## Note of 2026-12-18: runner protocol 2 reads each line image once (story Q22 PR 1a; L-271)

Why: a reading's time is still the cost a user notices first ([L-271](../planning/known-limits.md#l-271)). Story Q22
measured on hosted runners (`P16 OCR runner` runs 50198201994 and 50206239746, frames rebuilt as a default `vsift ocr`
plans them) that reusing the reading of a line image byte-identical to one already read takes 92.7% of the reading
time over RM01, RM04, RM10 and RM03 (69.6 to 97.7% a recording), and loses no word. Q8's count above looked only within
a batch of eight; carrying lines from one batch to the next is what finds the repeats. Options that skip frames or
reuse a line that merely looks unchanged were faster but lost words, so they are not part of this note (the next note
adds the second on request).

**What runner 0.2.0 does.** One recognition takes one line (`BATCH_SIZE` is 1, checked when compiled), so a line's
reading depends only on the line image's size and pixels. The runner keys each line image by SHA-256 over its width
and height (as 64-bit little-endian) and its pixels; no weaker hash is used. A line image already read in the same run,
or handed over from the run before, takes that reading instead of being recognised again. The reading is the one a
fresh recognition gives, by construction and by a property test (`a_reused_reading_equals_a_fresh_one`). An image whose
pixels equal the image before it in the same run takes that image's whole reading, detection included.

**Protocol 2.**

- `read --threads <n> --max-lines <n> [--reuse identical|similar] [--carry <file>] <png>...`, still at most eight
  images a run. `--reuse` takes a closed set of modes; `identical` is the default, and `similar` is the next note's.
- Each `line` record adds `crop_sha256`, the line image's key, and `reused_from`: `null`, `{"image": <i>}` for an
  earlier image of the run, or `{"carry": <k>}` for the k-th line of the carry file.
- Each `image` record adds `reused_from`: `null` or the earlier image whose whole reading it took, and `lines_similar`
  (the next note's; added on 2026-12-22, before `0.2.0` was released).
- The carry file is JSON lines of `crop_sha256`, `text`, `text_cut` and `confidence`, exactly as a run wrote them; at
  most 256 lines and 1 MiB. Any departure (an unknown field, a digest that is not 64 lowercase hex digits, a blank or
  over-long text, a confidence outside 0.5 to 1) is a usage error and the run reads nothing.

**What VSift does with it.** The adapter reads protocol 1 or 2. A protocol 2 run's last read image's lines are kept by
the call's reader and handed to the next batch's run in `ocr-carry.jsonl` in the session's private work folder, written
and removed with the frames; a reuse that names no earlier image or carried line, or protocol 2's fields under
protocol 1, is the runner's failure. Carrying never changes what is read, so which lines are carried is free. Memory
crosses runs only through those lines: runs stay at eight images, because admission is taken a batch at a time (L-278).

**The index is unchanged.** Nothing new is stored: `reused_from` and `crop_sha256` stay inside the adapter in this
release. An index read by runner 0.1.0 reads as before; a runner of 0.2.0 is a new engine build, so under
one-build-per-index (decision 7) its readings go to a new index and the frames are read again, never mixed.

**Release.** The runner is released as `0.2.0` (recipe `0.2.0-r1`, tag `ocr-runner-v0.2.0-r1`, ADR 0032), and VSift
pins it on every system in a later change (Q22 PR 1b). That change also reports reuse in the `ocr` result and records
the timing. Until then the managed runner is `0.1.0` and nothing a user runs changes. (Pinned on 2026-12-24: see the
[note of 2026-12-24](#note-of-2026-12-24-vsift-installs-the-ocr-runner-020-story-q22).)

## Note of 2026-12-18: the runner can also reuse a line that looks unchanged, on request (story Q22 PR 1a-2)

Why: the maintainer chose an honest quick reading (18 Dec 2026, answer "Honest one (Q2)"): every planned frame is read,
and a line that looks unchanged takes the reading it had a frame earlier. Measured in `P16 OCR runner` run 50206239746,
that takes 60, 78 and 45% of today's reading time on RM01, RM04 and RM10 and loses 0.6, 0.5 and 1.4% of their distinct
words; on RM03, a talk filmed with a moving camera, 74% and 9.4%. VSift asks for it only in the opt-in quick reading
(Q22 PR 2); the runner gains it now so that `0.2.0` is its one release.

**The rule (`--reuse similar`; the runner's `similarity` module).** A line image that is not identical to one already
read may take the reading of a line of the image read last in the same run. That line must have a box of the same size
at most 4 pixels away along either axis, the nearest such line, and the crop its reading was recognised on must look
unchanged from the new crop: no 16-pixel tile with 4 or more pixels whose colour channels differ by 32 levels or more.
That is the no-change test of ADR 0034's comparison (`RegionsV1`), applied to the two crops. The runner depends on no
VSift crate, so it holds its own copy of the test with the same bounds. A test feeds the copy and
`vsift_domain::compare_frames` the same crops at every bound (3 and 4 pixels a tile, 31 and 32 levels, a split across
tiles, a clipped edge tile) and requires the same answer, so the two cannot drift; `vsift-domain` is the runner's
development dependency only, and the built runner still links no VSift crate.

- **It can be wrong, so it is kept apart from identical reuse.** A similar reading is never stored under the new line
  image's key, so `identical` stays exact whether or not `similar` was asked for. A held line keeps the crop its reading
  was recognised on, so small changes cannot add up from frame to frame.
- **Within a run only.** The carry file holds readings, not pixels, so `similar` starts again at each run of eight
  images; across runs only identical readings are carried. Step 1 measured that restart: it gives up 3 to 6 points of
  the saving and loses fewer words (RM03 7.2% rather than 9.4%). Carrying crops would make the carry file several
  megabytes a batch.
- **Every reuse says what it is.** Each `line` record adds `reuse`: `null`, `identical` or `similar`, set exactly when
  `reused_from` is, and `reused_from` always names an earlier image of the run or a carried line. Property tests check
  that identical reuse is unchanged in either mode, that similar reuse never applies under `identical`, and that every
  source is earlier.
- **Every similar line is counted, also one that is not written (added on 2026-12-22).** A held line keeps its reading
  even when that reading is then dropped, for low confidence or for having no text, or because it is past
  `--max-lines`. A later line that looks unchanged takes it and is dropped too, so no `line` record would tell that the
  frame was not wholly read. Each `image` record therefore adds `lines_similar`: how many of its lines took a reading by
  `similar`, written or not. An image that takes an earlier image's whole reading takes its count too. Which lines are
  reused did not change, so the measured times and losses still hold.
- **VSift does not ask for it yet.** Until the quick reading, the adapter refuses a run that answers with a `similar`
  line or a `lines_similar` above 0, as it refuses a reuse with no source. It also refuses a protocol 2 `image` record
  without the count and a protocol 1 one with it.

## Note of 2026-12-22: every line says on which frame its text was recognised (story Q22 PR 1b)

**VSift still installs runner `0.1.0`, which reuses nothing: until a later change pins `0.2.0`, every line is recognised on
its own frame and no reading is faster.** This change makes the index and the output ready for it. (Pinned on 2026-12-24: see the
[note of 2026-12-24](#note-of-2026-12-24-vsift-installs-the-ocr-runner-020-story-q22).)

Why: with runner `0.2.0` a line can show text that was recognised on another frame. The reading is the one the engine
would give again, but a hit is evidence, so it must say where its text comes from.

- **The index keeps the origin.** Each line is either recognised on its own frame or identical to a line of another
  frame, which it names by `pts`. That other frame is the one whose pixels were really recognised, also when the reading
  passed through several batches. The index refuses an origin that is the line's own frame, a frame it does not hold, or
  a frame that gave no text. An origin may be later in the video, because one call reads in up to eight rounds.
- **Every on-screen hit carries `read_on`** (`ocr search`, `search` and `bundle search`): `frame` is where the line is,
  `read_on` is where its text was recognised. The `ocr` result adds `frames_reused`, `lines_recognised` and
  `lines_reused`, which count this call and the lines the index keeps.
- **A frame whose origin gave no text is left out, not failed.** The origin's reading can fail VSift's own checks after a
  later frame reused one of its lines, or another call can commit it as failed first. The dependent frames, and those
  that depend on them, are then not committed: they stay pending, are in no count, and the next call recognises them
  afresh. Recording them as failed would keep them from ever being read. `stopped` gains no value for this: it can be
  null while reads are pending, and the result says to run `ocr` again, as always with pending reads.
- **Record version 2.** A revision with a reused line is written as version 2, with `read_on_pts` on that line; any
  other is still version 1, and the version must match the lines. A release before this one reads version 1 only and
  refuses version 2 as written by a newer release ([L-309](../planning/known-limits.md#l-309)); left at version 1 it
  would have called the record damaged.
- **`clocks` does not change:** an identical line image gives the same text.
- **The time to expect once `0.2.0` is pinned** is what the note on PR 1a measured: 92.7% of the reading time with no word lost (hosted runs 50198201994
  and 50206239746). That is the reader's own time, not the whole command's.

## Note of 2026-12-22: the quick reading, `ocr --reading quick` (story Q22 PR 2)

**Decision (the maintainer, 2026-12-18, option Q2): a person can ask for a quicker reading that says it is one.**
`--reading complete` stays the default and does not change. `--reading quick` asks runner `0.2.0` for `--reuse similar`. It
reads every planned frame, and lets a line that looks unchanged keep its earlier text.

Why not faster by skipping frames: reading only settled screens missed 16 to 29% of the distinct words on three of four
recordings. Measured per run of eight images (hosted run 51024698917), the chosen rule gave:

| Recording | Distinct words lost | Recognition time, of the complete reading's |
| --- | --- | --- |
| RM01 | 2 of 685 (0.3%) | 71.9% |
| RM10 | 3 of 346 (0.9%) | 73.5% |
| RM04 | 4 of 731 (0.5%) | 84.2% |
| RM03, a talk filmed with a moving camera | 90 of 1,252 (7.2%) | 80.5% |

Two limits of these figures: a word is lost only when it is found nowhere in the recording, so a line that shows
out-of-date text for a moment is not counted; and the time is the runner's alone, not the whole command's.

- **A similar reading never passes for an exact one.** It is stored with its rule (`reuse`: `similar` beside `read_on_pts`),
  shown on every hit (`reuse`), and **never put in the carry file**: the runner answers a carried line as `identical`, so
  one carried similar reading would become exact in the next batch. A line that was similar is therefore recognised again
  at the next run of eight images. The adapter still refuses a `similar` line in a run that did not ask for one.
- **The frame carries the mark, not only its lines.** The runner drops a line with no text or a low score, also when that
  reading was a similar one, though the line's text may be new. So every `image` record counts the lines read so
  (`lines_similar`), and a frame with a count above 0 is stored with `reading` `quick`. A similar line on a frame without
  the mark is refused, by the adapter and by the record's decoder. A record is version 2 when it has a reused line or such
  a frame.
- **Coverage says which frames.** `read_quickly` counts the planned reads of such frames. The quick call is
  complete with them, and warns; a complete `ocr` counts them as pending, and reads only those again. The on-screen part
  of a search is `partial` over them, because an absent hit may be a missed change: `ocr search` with the reason
  `frames_read_quickly`, `search` and `bundle search` in `screen_text.state` alone, because on-screen text never changes
  their status ([ADR 0035](0035-search-across-kept-sessions.md)).
- **A hit speaks for its first frame, and counts the others.** `reuse` is that of the hit's first frame, and
  `frames_similar` counts those of its `frames` on which the line only looked the same.
- **A complete reading replaces the quick one, never the other way round.** This is the one case where a later revision does
  not hold a frame as the one before did. If the runner fails on that frame, the failure is recorded too, and a frame that
  took a line from it is dropped to pending, as with any origin without text. A deadline, a cancellation or a runner that
  stops is no such failure, and leaves the quick readings in place.
- **Its lines have identities of their own** (the reading is part of the derivation), so a line id cited from a quick
  reading never comes to name another text.
- **`clocks` stays on the complete reading.** A clock's digit can change without its line looking changed, so it passes over
  similar lines and counts the frames read quickly as not yet read.
- **Runner `0.1.0` is not asked.** It does not know `--reuse`, so a quick call with it reads every line. That is more than was
  asked for; the frames count as read completely, and a fixed warning says that the call was no faster.
- **Record version 2 gains the member,** because no release has written version 2 yet. A quick reading in a release after
  version 2 has shipped would have needed version 3.
- **No new `stopped` value and no MCP argument.** The MCP tool `ocr` reads completely until its tool list can change.
  (Added 2026-12-22: the list changed before the same release. `ocr` takes `reading`, `complete` by default.)

## Note of 2026-12-24: VSift installs the OCR runner `0.2.0` (story Q22)

The managed catalogues of all three systems pin `ocr-runner-v0.2.0-r1` (publish run 51518608455, built from `26877440`;
[ADR 0032](0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md)'s note of the same day). With it the
notes of 2026-12-18 and 2026-12-22 take effect: each identical line image is read once, and `--reading quick` can save time.
The times and losses are the ones those notes give, measured on the runner alone; the whole command was not timed again.

- **An earlier managed install keeps `0.1.0`** until its owner accepts a new plan, as for every pin. `vsift ocr` goes on
  reading with it, protocol 1, and reuses nothing. `setup check` names it as superseded, for `maintenance`.
- **After the update a session's index starts again.** Runner `0.2.0` is another engine build, so under one build per index
  (decision 7) the next `ocr` call on an open session begins a new index and reads its frames again.

## Note of 2026-12-29: ONNX Runtime's usage data is switched off (L-325)

**The fault.** Microsoft's official builds of ONNX Runtime 1.31.0 have telemetry on by default. By their source, the
builds for Linux and macOS send it to `mobile.events.data.microsoft.com`. Both OCR runners, `0.1.0` and `0.2.0`, ship that
library, so every version from `0.3.0` to `0.5.0-rc.1` is affected where on-screen text is installed. This was missed when the
library was chosen and at each pin.

**Shown on Linux on 2026-12-29.** Runner `0.2.0` ran in an Ubuntu 24.04 container with no network and, as VSift starts it, an
empty environment. After `describe` there was no folder and no file. After one `read` the library's folder was there, with a
device id and a database in which one event waited to be sent. **The event holds the runner's full path**, and a managed runner
sits in the user's own folder, so the path normally holds their account name. With `ORT_DISABLE_TELEMETRY=1` neither run made a
folder or a file, and the text read was the same. **Not shown:** a request leaving the machine.
[L-325](../planning/known-limits.md#l-325) says what the event held.

**The decision (planner).** VSift sets `ORT_DISABLE_TELEMETRY=1` in every program it starts that holds ONNX Runtime:

- **Where:** the OCR runner's two runs (`describe` and `read`), the speaker tool's run, and the install test of every optional
  component. One function adds the variable (`onnx_runtime_environment.rs` in `vsift-infrastructure`). The speaker tool's
  ONNX Runtime 1.28.2 has no uploader; it gets the variable so that a later pin cannot bring one in unseen.
- **Why VSift must do it:** VSift starts its tools with an empty environment, so a variable the user sets never reaches the
  library. The runner's environment (decision 8) is now empty but for this one entry.
- **Why it is enough:** by the source, the library reads the variable first and then makes no uploader, no device id and no
  folder; the test above shows the last two on Linux. It works with the runners already installed: the VSift that starts them
  sets it.
- **What it does not cover:** on Windows the library has no uploader. It writes to Windows' own event tracing, on the
  machine, and does not read this variable.

**What keeps it.** The stand-ins of the runner and of the speaker tool refuse to run without the variable, so the tests of each
start fail without it. A second test lists every place in the shipped crates where a program is started, and fails on a new one
until someone says whether it holds ONNX Runtime. On Ubuntu and macOS, `P13 managed smoke` checks after a real install and
reading that the library's folder was never made, and that it does appear without the variable, with the network cut off
(`tools/p13_ocr_usage_data.py`). It first ran on 2026-12-30 (run 52660443445) and passed on both: no folder after VSift's own reading,
none in the control with the variable, and the folder without it. On Ubuntu its files held the runner's full path. On macOS that
path was not found in them; by the uploader's source, it takes only the program's file name there. No run has watched a request
leave a machine.

**Not done here:** switching telemetry off inside the runner, which would cover Windows' event tracing too, or a library built
without it. Either needs a new runner release.

## Consequences

- An agent can find what was shown as it finds what was said, and cite the exact frame, time and
  region; it can see from coverage what has not been read.
- VSift ships and maintains a small native runner and depends on ONNX Runtime's C library at run
  time, outside the engine. The runner's pre- and post-processing must match the reference
  pipeline's; that parity is measured in the hosted workflow before the runner is published.
- Text that appears and goes between two planned frames is not read, and only Latin script is read
  (L-202); a shorter period reads more at a higher cost.
- Until the runner passes its hosted parity run it is not published, and until the managed install
  exists a user registers a runner they built (L-204).

## Alternatives considered

- **Tesseract** as an external tool: simpler to ship, but it read small interface text clearly
  worse in the evaluation, even on enlarged frames.
- **ocrs**: pure Rust, but it gives no confidence, reads Latin letters without diacritics and its
  models are CC BY-SA 4.0 from mutable URLs.
- **Linking ONNX Runtime into `vsift`**: rejected by decision 1; a native library crash would end
  the supervisor, and the engine stays provider-neutral.
- **Reading every frame or a fixed fine grid**: unbounded cost on long recordings for little gain
  over candidates plus a period.
- **Interleaving on-screen hits with transcript hits in one ranked page**: see decision 10.

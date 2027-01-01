# The minor release 0.5.0: the plan

Status: **the plan for the minor release `0.5.0` and the record of its evidence. Position on 2027-01-01: the second candidate, `0.5.0-rc.2`, is cut ([below](#the-second-candidate)) and nothing has run on it. The first, `0.5.0-rc.1`, is published on npm's `next`, and its evidence is recorded [below](#the-evidence-on-050-rc1), except for the dated scan reading. `0.5.0` itself is not published.** The sections before "The second candidate" were written at the first cut (2026-12-27), with dated corrections. `0.5.0-rc.1` is the first candidate of a new minor release, cut on `main` by [`release.md`](../operations/release.md) 6.18 as `0.4.0-rc.1` was (6.29): the maintainer makes a new branch, `release/0.5.x`, at the cut's merge commit, and nothing is deleted. The maintainer's runbook for it is `release.md` 6.35, and for the second candidate 6.36.

**No stable `0.5.0` is made from `0.5.0-rc.1`.** It installs the same FFmpeg as `0.4.1`, which lacks six memory-safety fixes made on 2026-12-15 ([#773](https://github.com/smormah/vsift/issues/773) stays open; [L-321](known-limits.md#l-321)). The second candidate, `0.5.0-rc.2`, has a newer FFmpeg with them, and the stable release is built from that one or a later one. `0.5.0-rc.1` was cut first so that a fault in the rest of `0.5.0` shows while there are days to correct it.

**The maintainer accepted the missing FFmpeg fixes for `0.5.0-rc.1` only, on 2026-12-26.** The question was: "May 0.5.0's first test version go out with today's FFmpeg?" The answer: **"Yes, test version only"**. That accepts [L-321](known-limits.md#l-321) for this candidate on npm's `next`. It covers no later candidate, and the stable release `0.5.0` must install an FFmpeg with the fixes. It is not the go to tag, publish or approve anything. The changelog states the problem, and so will the candidate's GitHub release, once the maintainer has approved the exact text ([`release.md`](../operations/release.md) 6.35 step 6a).

## What this release is, and why

`0.4.1` corrected what the trials of `0.4.0` found. `0.5.0` carries the work that waited for it: finding part of a word, spelling a recording's own names, saying where speech was lost or doubtful, quicker reading of on-screen text and quicker transcription. **It is a minor release, not a work packet:** P00 to P14 stay complete, the claims rung stays `candidate`, and nothing here is a statement of support.

It is a minor release and not a patch because it adds commands' options (`--terms`, `--language`, `--reading`), changes what a search returns, and changes one failure code on purpose (`BUSY` in place of `INVALID_ARGUMENT` for a read before the first part of a transcript). No command, option or JSON field is removed.

## Where things stand (2027-01-01, at the cut of 0.5.0-rc.2)

| Version or branch | State |
| --- | --- |
| `0.4.1` | The current release: published on 2026-12-26 (tag `v0.4.1` at `94200ed1563c`, Release run 51975940899), npm `latest` on all four packages and GitHub's latest release. Its records are on `main` (#775, #776). |
| `0.4.1-rc.2` | Deprecated since 2026-12-26 (tag `v0.4.1-rc.2` at `8e024c8488d0`). It was npm `next` until 2026-12-28. |
| `0.4.0` | Superseded by `0.4.1`; the second upgrade baseline of this candidate. |
| `release/0.4.x` | Stays. It is where a hot fix of `0.4.x` is made until the stable `0.5.0` is published. |
| `release/0.3.x`, `release/0.2.x` | At `4fed0a5b8d9b` (`0.3.0`) and `709de47b4650` (`0.2.4`). Unchanged by this release. |
| `release/0.5.x` | Made by the maintainer on 2026-12-28 at the cut's merge commit, `bbc046a6ad0a`. The record of the evidence went into it on 2026-12-28 (#789, `b4561562`), and this copy on `main` follows it. |
| `0.5.0-rc.1` | **Published on 2026-12-28** (tag `v0.5.0-rc.1` at `bbc046a6ad0a`, Release run 52298777032): npm `next` on all four packages, and a pre-release on GitHub. |
| `0.5.0-rc.2` | **Cut on 2027-01-01** by pull request into `release/0.5.x`; not tagged, not published. |
| `main` | It stays at the version `0.5.0-rc.1`. It was at `ea3d133d` (#780) when that cut was made ready. The Nightly on the cut's merge commit passed (52127262751). |

## What is in it

**Everything below is in `0.5.0-rc.1`; what `0.5.0-rc.2` adds is under [the second candidate](#the-second-candidate).** The `[0.5.0-rc.1]` section of the [changelog](../../CHANGELOG.md) has every change in detail. Thirty-three pull requests merged to `main` between the cut of `0.4.1-rc.1` (`1637cd76`) and `ea3d133d`. Against the tag `v0.4.1` that base differs in 379 files. The skill changed in five files, the MCP tools file changed, the fuzzing keeps its 39 targets with new and changed seeds, and **no outside dependency moved** in either lock file (the OCR runner goes from `0.1.0` to `0.2.0` and gains two test dependencies already in the lock). On Ubuntu, two programs that VSift installs did move: yt-dlp from 2026.08.19 to 2026.12.12 and Deno from 2.9.7 to 2.9.10 (#780).

**What a person gets (what ships):**

| What | Pull requests | Decision and register |
| --- | --- | --- |
| **Finding: part of a word.** `inves` finds "investigation" and `407` finds "4407", in speech, on-screen text and kept recordings, after every whole-word hit; `match` says which kind each hit is | #729 (story Q18) | [ADR 0018](../decisions/0018-visual-candidate-index-and-transcript-search.md) note of 2026-12-15; [L-294](known-limits.md#l-294) to [L-299](known-limits.md#l-299) |
| **Nothing lost silently: last words kept.** A recording's last words, and a 30-second piece's, are kept in two cases where they were dropped; each segment that can't be used says why and in which piece | #728, #730 (story Q19) | [ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md) notes of 2026-12-15; [L-044](known-limits.md#l-044), [L-130](known-limits.md#l-130), [L-300](known-limits.md#l-300); [#359](https://github.com/smormah/vsift/issues/359) stays open |
| **Nothing lost silently: wordless stretches.** Where the recogniser stops writing over sound, the stretch is listed as wordless and is no longer counted as transcribed | #731 (story Q19) | ADR 0017 note; [L-301](known-limits.md#l-301) |
| **Names: `--terms`.** The person names the words a recording uses; every passage that holds a term is marked, because the recogniser can write a term nobody said | #734 (story Q20) | [ADR 0040](../decisions/0040-the-users-terms.md); [L-302](known-limits.md#l-302) to [L-304](known-limits.md#l-304) |
| **Language: one for each recording.** A stretch in doubt is transcribed again in the recording's language and marked; `--language` names it | #756 (story Q23) | ADR 0017 note of 2026-12-22; [L-188](known-limits.md#l-188), [L-311](known-limits.md#l-311) to [L-316](known-limits.md#l-316); [#539](https://github.com/smormah/vsift/issues/539) and [#474](https://github.com/smormah/vsift/issues/474) stay open |
| **On-screen text: each identical line read once,** by the OCR runner `0.2.0`, which setup now installs; `setup check` names the update of an earlier runner | #739, #745, #758, #764 (story Q22) | [ADR 0030](../decisions/0030-on-screen-text.md) notes of 2026-12-18 to 2026-12-24, [ADR 0032](../decisions/0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md) note of 2026-12-24; [L-271](known-limits.md#l-271) |
| **On-screen text: where a line was read, and a quick reading.** `read_on` names the frame on every hit; `ocr --reading quick` keeps the text of a line that looks unchanged, and every result says that it was quick | #754, #759 (story Q22) | ADR 0030 notes of 2026-12-22; [L-309](known-limits.md#l-309), [L-318](known-limits.md#l-318) |
| **Speed.** Transcription uses up to eight threads instead of at most four, and the check of the speech model runs beside the next piece | #732, #733 (story Q21) | [ADR 0021](../decisions/0021-worker-and-batch-host.md), [ADR 0033](../decisions/0033-progress-during-long-transcriptions.md) and ADR 0017 notes of 2026-12-16; [L-023](known-limits.md#l-023), [L-146](known-limits.md#l-146) |
| **Clearer answers.** A read before the first part of a transcript says "not available yet" and when to read again (`BUSY`); three other answers say what is wrong and what to run | #738 (story Q24) | [L-127](known-limits.md#l-127); [#724](https://github.com/smormah/vsift/issues/724) stays open |
| **For assistants.** An MCP session stays open unless the person asks; the skill and the tools teach the new options and marks | #747, #760 (stories C21 and Q16; the skill batch) | [ADR 0039](../decisions/0039-a-thin-mcp-server.md); [L-319](known-limits.md#l-319) |
| **Safety: web page videos on Ubuntu.** Setup installs yt-dlp 2026.12.12 and Deno 2.9.10; the earlier yt-dlp contains two components with critical advisories. `vsift setup --include <extra>` now also updates an extra that is already installed | #780 (story W12, first increment) | [ADR 0028](../decisions/0028-online-sources.md) amendment of 2026-12-26, [ADR 0036](../decisions/0036-the-setup-door.md) note of 2026-12-27; [L-323](known-limits.md#l-323); [#672](https://github.com/smormah/vsift/issues/672) and [#779](https://github.com/smormah/vsift/issues/779) stay open |
| **Safety.** FFmpeg can never use the caption library `libaribb24`; a tool that ends as VSift stops it is reported with the right reason | #766 (story L-227, Part 2), #768 | [ADR 0012](../decisions/0012-p04-source-media-profile.md) note of 2026-12-24; [L-227](known-limits.md#l-227); [#272](https://github.com/smormah/vsift/issues/272) and [#767](https://github.com/smormah/vsift/issues/767) stay open |

**Already in `0.4.1`, so not new here:** #741 (words lost beside a dropped loop are listed, story Q25) and #757 (a command that waits for queued work keeps its request, story Q26), which are the `main` counterparts of #750 and #752, and #753, which updates the texts to say so. The MCP trial's fifth check, part of #747, is in `0.4.1` too (#743).

**Testing, measurement and records (nothing that ships changes, but part of the candidate's tree):** the cancel tests' race (#736); the synthetic voices' environment (#744); FFmpeg 9.0.1 for the noisy-speech test set (#748); the npm attestation answers recorded, and npm's second address for one fault (#763, [L-320](known-limits.md#l-320)); which caption decoder the pinned FFmpeg builds pick (#765); downloads of the test runs tried again (#770, #771; [#761](https://github.com/smormah/vsift/issues/761) stays open); the check that on-screen text survives an upgrade (#772); and `0.4.1`'s changelog, guide and records on `main` (#775, #776).

**What the cut adds:** the version strings, this page, `release.md` 6.35, the changelog's `[0.5.0-rc.1]` section, the guide's version marker and generated reference pages, "`0.5.0`" where the documents said "the release after `0.4.1`", `SECURITY.md`'s row for `0.5.0`, the ledger (RQ-14, RQ-16 and RQ-17, below), the trial documents and the MCP trial's freeze, the register's date line and owners, and the work record. No code, dependency, workflow or skill change.

## What is not in it

- **A compressed form of the larger speech model,** and the follow-ups of `--terms` (story Q20).
- **An installer that tries a failed download again by itself.** The retries of #770 and #771 are in the test tools only.
- **`--language` on `vsift <video>` and in a `job run` request** ([L-311](known-limits.md#l-311)).
- **Labelling speakers inside the transcription job** ([#676](https://github.com/smormah/vsift/issues/676) stays open, [L-275](known-limits.md#l-275)) and **speaker names suggested from on-screen text** ([#677](https://github.com/smormah/vsift/issues/677) stays open).
- **The cap on the text detector's input for wide frames** ([#667](https://github.com/smormah/vsift/issues/667) stays open).
- **Testing as a standard, unelevated Windows user** ([#680](https://github.com/smormah/vsift/issues/680) stays open), by the maintainer's decision of 2026-12-15.
- **The measurement of VSift's value** with and without it, which comes after this release.
- **The strict worker's adversarial evidence** ([#188](https://github.com/smormah/vsift/issues/188) stays open, RQ-14, [L-068](known-limits.md#l-068)): required for `1.0.0`, untouched by this release.

## What is known not fixed

- **Fixed in `0.5.0-rc.2`: the FFmpeg that earlier versions install lacks six memory-safety fixes** ([#773](https://github.com/smormah/vsift/issues/773) stays open; [L-321](known-limits.md#l-321)). Two are in the HEVC (H.265) decoder, which VSift uses to read frames, and four in the VVC (H.266) decoder. No CVE names them and no severity is published; we treat them as High until one is, and that is our own caution. That a crafted video could do harm through VSift is a reading of the source; nothing was run. `0.3.0`, `0.4.0` and `0.4.1` carry the same build. Accepted for `0.5.0-rc.1` only (above). **Until you have the newer FFmpeg, open videos only from sources you trust.**
- **An earlier install of web page videos on Ubuntu keeps the old yt-dlp until the person updates it** with `vsift setup --include web-videos` ([L-323](known-limits.md#l-323); [#779](https://github.com/smormah/vsift/issues/779) stays open until a published stable release has the fix).
- **Fixed in `0.5.0-rc.2`: on Linux and macOS, the on-screen text reader lets a Microsoft library queue usage data to be sent** ([#794](https://github.com/smormah/vsift/issues/794) stays open; [L-325](known-limits.md#l-325)). It is in `0.3.0` to `0.4.1` and `0.5.0-rc.1`, where that part was added. In those versions, `vsift setup remove ocr_runner` stops it.
- **Web page videos are a preview: the yt-dlp and Deno they need each contain a part with known security faults,** some of them rated High by the publishers of those parts, and no newer stable version of either existed on 2027-01-01 ([L-326](known-limits.md#l-326), [L-327](known-limits.md#l-327)). The maintainer accepted them on 2026-12-30 for `0.5.0-rc.2` and the launch of `0.5.0`, if no fixed version is out by 2026-12-31, 12:00 UTC, and on condition that they are stated openly.
- **With `--terms`, up to seven words in a row can still be missing or different,** and more where two pieces meet ([L-328](known-limits.md#l-328)).
- **AV1 video is read by a newer decoder on Ubuntu and Windows,** tested on synthetic clips only ([L-322](known-limits.md#l-322)).
- **Not every change is shown on the published bytes:** some have only tests and hosted runs from source ([what the evidence shows](#what-the-evidence-shows-and-what-it-does-not)).
- **Assistants were tried with the new skill and MCP texts for the first time on 2026-12-28,** and most of the marks did not come up ([L-319](known-limits.md#l-319); [the trials](#the-agent-trials)).
- **The update of on-screen text from a published release was first run on 2026-12-28, on Ubuntu only,** and passed ([the evidence](#the-hosted-runs)).
- **Findings still open:** [#359](https://github.com/smormah/vsift/issues/359) (speech lost where two pieces meet), [#678](https://github.com/smormah/vsift/issues/678) (words invented over noise), [#539](https://github.com/smormah/vsift/issues/539) and [#474](https://github.com/smormah/vsift/issues/474) (the wrong language), [#735](https://github.com/smormah/vsift/issues/735), [#761](https://github.com/smormah/vsift/issues/761), [#762](https://github.com/smormah/vsift/issues/762) and [#767](https://github.com/smormah/vsift/issues/767).
- **Waiting for the maintainer, unchanged by this cut:** [#188](https://github.com/smormah/vsift/issues/188), and moving `next` ([L-108](known-limits.md#l-108)).

## The route: a new release line cut on `main`

By `release.md` 6.18 (steps 1 to 3), as `0.4.0-rc.1` was (6.29). The exact steps are 6.35. In order:

1. **The cut:** the coordinator merges this pull request to `main` after `0.4.1` is published and its records are on `main`, and waits for the `CI result` of the merge commit; the Nightly runs on exactly that commit (scheduled or dispatched) and must pass.
2. **The new branch and the tag (the maintainer):** `release/0.5.x` at the merge commit. **Nothing is deleted:** `release/0.4.x` stays, and `Release window` is not run. Then the annotated tag `v0.5.0-rc.1` on the merge commit.
3. **The dry run on the tag, then the publish on the maintainer's approval** of the `release` environment. The publish moves `next` from `0.4.1-rc.2` to `0.5.0-rc.1` on all four packages; `latest` stays `0.4.1` and GitHub's latest release stays `v0.4.1`.
4. **The quick checks of the published bytes,** in two parts (6.35 step 7). From 15 minutes after the publish job ends: `P14 journeys` (RQ-05) and `P13 managed smoke` with the published version (RQ-06). From one hour after it, because they read npm's attestation records ([L-320](known-limits.md#l-320)): `P14 verify release` (RQ-19), **within seven days of the publish, the same day if possible**, and `P14 published artifacts` from `0.4.1` first, with on-screen text, and then from `0.4.0` (RQ-01 to RQ-04).
5. **This release's own runs, on the tag:** `P13 managed smoke` from the tag's source on the three systems, and the real-media round (`P14 real media`, `mode: campaign`, on the public set). `mode: speakers` is not part of the round: nothing of speaker labels changed in `0.5.0`.
6. **The long runs, on the tag, as the maintainer decides** (below). **Proposed: all of them on this candidate,** so that a fault shows while there are days to correct it. The plan then was that the next candidate would change FFmpeg's pin only. It changes more, so every hosted run repeats on it ([the second candidate](#the-second-candidate)).
7. **The agent trials, under a run plan the maintainer approves:** the MCP agent trial, batch 2 (RQ-15, with the skill) and batch 3 (RQ-16, cold). This page records the plan; nothing runs without the maintainer's go.
8. **The scan reading** (RQ-13) on the tag. **Nothing runs on the maintainer's machine.**
9. **The records,** by a pull request to `release/0.5.x`, from what each run computed and never earlier. **Then `0.5.0-rc.2` with the newer FFmpeg, and the stable commit `0.5.0` from that candidate or a later one.** Each is a later brief. **Before the release is announced, the pull request that brings the stable's records to `main` is merged.** GitHub shows visitors the `SECURITY.md` of `main`, not the tag's, and that pull request also carries this cut's corrections to it.

A failed run is a finding: an issue first, then a fix by pull request into `release/0.5.x` with its counterpart to `main`, carried by `0.5.0-rc.2` (6.18 step 4).

## The evidence reading at the cut

`release-evidence --complete-for 0.5.0-rc.1` is a reading, not a gate: it fails until the runs are recorded.

- The first reading (run on 2026-12-25 with `--commit 7bde1a657275d16ad4395bb71467920e8b266dd1`, on `main`'s ledger before `0.4.1`'s records) names **17 of the 20 items**, the same seventeen as at the cut of `0.4.1-rc.1`: RQ-01 to RQ-06, RQ-13, RQ-18 and RQ-19, `passed` for `0.4.0` with 50 to 476 files of their scopes changed since; RQ-07 to RQ-12 and RQ-15, `passed` for `0.4.0-rc.2` with 244 to 261 files changed; and RQ-16, `planned` since the cut of `0.4.1-rc.1`. It names nothing unexpected. It does not name RQ-14 and RQ-17 (waived) or RQ-20 (the check itself).
- The second reading (run on 2026-12-27 with `--commit ea3d133dfefbc7f7298b1b9ec8d3d547bc10c8b5`, `main` with `0.4.1`'s records and #780, on this cut's ledger) names **19 of the 20 items:** RQ-01 to RQ-06, RQ-13, RQ-18 and RQ-19, `passed` for `0.4.1` with 46 to 379 files of their scopes changed since the tag `v0.4.1`; RQ-07 to RQ-12 and RQ-15, `passed` for `0.4.1-rc.2` with 210 to 224 files changed; and RQ-14, RQ-16 and RQ-17, which this cut sets back to `planned`. It names nothing unexpected: the two more than at the first reading are RQ-14 and RQ-17, and the one it does not name is RQ-20 (the check itself).

**What the cut does to the ledger.** `0.4.1`'s records waive RQ-14, RQ-16 and RQ-17 for `0.4.1` only. A waived item names no version, so the check would pass them for `0.5.0-rc.1` without anyone deciding ([L-179](known-limits.md#l-179)). So this cut sets the three to `planned`, as every cut did for a waiver that names its release, with the waiver kept in the item's `prior` as not counted. That carries out the maintainer's decisions; it does not rewrite them.

For each item: what `0.5.0` changed in its scope (read from the item's scope in the ledger and the diff to `ea3d133d` from the version the item passed for, `v0.4.1` or `v0.4.1-rc.2`, not from a run); what the plan does (**run on `0.5.0-rc.1`** or **for the maintainer: run or waive**); who decides.

| Item | What 0.5.0 changed in its scope | What the plan does | Who decides |
| --- | --- | --- | --- |
| RQ-01 clean installs from the real registry | 232 files: the crates (209 files), five skill files, the npm packages, the check itself (its retries, npm's attestation answers) | **Run on `0.5.0-rc.1`:** `P14 published artifacts` from `0.4.1` (a quick check, 6.35 step 7) | Nobody: the coordinator dispatches. A failure is a finding for the maintainer. |
| RQ-02 archives and attestations | 232 files | **Run on `0.5.0-rc.1`:** the same dispatch | As RQ-01. |
| RQ-03 offline install | 227 files; the managed catalogues change in the OCR runner and, on Ubuntu, in yt-dlp and Deno | **Run on `0.5.0-rc.1`:** the same dispatch | As RQ-01. |
| RQ-04 upgrades, uninstall and compatibility | 274 files: the JSON schemas; decoding profile `r0-v3` and new kinds of bundle record, which an earlier release refuses after a downgrade; `BUSY` for an early read; the OCR runner's update (#764, #772); `setup --include` updating an installed extra (#780) | **Run on `0.5.0-rc.1`:** the upgrades inside `P14 published artifacts`, from `0.4.1` with `include_ocr=true`, then from `0.4.0`. **`P14 compatibility` and `P14 local upgrade` are long runs: run or waive.** | The maintainer: run or waive the two. |
| RQ-05 worker-host journeys | 215 files | **Run on `0.5.0-rc.1`:** `P14 journeys` on the published candidate | Nobody. |
| RQ-06 managed smoke | 211 files: the OCR runner `0.2.0` in all three catalogues, its update step, Ubuntu's yt-dlp and Deno with theirs, and the smoke's own workflow | **Run on `0.5.0-rc.1`:** `P13 managed smoke` with `published_version=0.5.0-rc.1` (Ubuntu, the published binary), and from the tag's source (three systems) | Nobody. |
| RQ-07 fuzzing (3,600 s a target) | 224 files: the crates, and new and changed seeds (the runner's protocol 2, part-word queries, transcript records); 39 targets as before | **For the maintainer: run or waive.** Proposed: `Fuzz` with `seconds=3600` on the tag. | The maintainer. |
| RQ-08 stress | 210 files (the crates; the recogniser's threads and the check beside the next piece among them) | **For the maintainer: run or waive.** Proposed: `P14 stress` on the tag. | The maintainer. |
| RQ-09 load | 210 files | **For the maintainer: run or waive.** Proposed: `P14 load` on the tag (hosted; never on the maintainer's machine). More threads for each transcription make this one worth running. | The maintainer. |
| RQ-10 malicious media | 211 files: every input now forbids `libaribb24` (#766), and the hostile cases changed with it | **For the maintainer: run or waive.** Proposed: `P14 malicious media` on the tag. | The maintainer. |
| RQ-11 durability | 214 files: the crash campaign's stand-ins, and the way a stopped tool's end is read on Linux and macOS (#768) | **For the maintainer: run or waive.** Proposed: `P13 managed power loss` and `P10 durability campaign` on the tag. | The maintainer. |
| RQ-12 runbook walk | 210 files; `worker-host.md` unchanged | **For the maintainer: run or waive.** Proposed: `P14 runbook walk` on the tag. | The maintainer. |
| RQ-13 scan reading | 379 files: **no outside dependency moved** in either lock file; Ubuntu's yt-dlp and Deno moved (#780); the synthetic voices' environment (test tooling, not shipped) moved to `transformers` 5.25.0 (#744) | **Run on `0.5.0-rc.1`:** `P14 scan reading` on the tag, and the dated reading by hand against the reading of `0.4.1`. **It must name #773 openly,** and look at the components inside each program VSift installs, as [L-323](known-limits.md#l-323) asks (#779 stays open). | The maintainer accepts the reading. The FFmpeg finding is accepted for `0.5.0-rc.1` only (2026-12-26); a CVE, a severity or anything new goes back to them. |
| RQ-15 agent-trial batch 2 | 216 files: **the skill changed** in five files (#760) | **Run on `0.5.0-rc.1` under a run plan the maintainer approves,** or on the candidate that brings the newer FFmpeg | The maintainer (each batch starts on their go and spends their capped keys). |
| RQ-16 agent-trial batch 3 | 211 files: the help of the changed commands. `planned` by this cut. | As RQ-15: batch 3, with `-AllowGraderChange` as before | The maintainer. |
| RQ-18 claims and documents | 46 files: the README, the guide, the contracts, the register, twelve ADRs, `SECURITY.md` | **Run on `0.5.0-rc.1`:** the Governance job of `CI` at the candidate's merge commit | Nobody. |
| RQ-19 verify release | 231 files; it reads the publish | **Run on `0.5.0-rc.1`:** `P14 verify release` **within seven days of the publish** (the `publish-plan` artifact's retention), the same day if possible | Nobody; a late run is the coordinator's to avoid. |

**The two other items this cut sets back to `planned`, for the maintainer:**

| Item | State | Who decides |
| --- | --- | --- |
| RQ-14 the strict worker's adversarial evidence | Not tested; waived for `0.5.0` only by the maintainer on 2026-12-28 ([the decision](#the-maintainers-decisions-for-050-rc1)) ([#188](https://github.com/smormah/vsift/issues/188), required for `1.0.0`). `0.5.0` makes no claim that the strict worker profile contains a hostile decoder or provider. | Decided: waived, not tested, not passed. |
| RQ-17 the try-outs (Smart App Control, a clean machine, a Mac) | Not tried; waived for `0.5.0` only by the maintainer on 2026-12-28 ([the decision](#the-maintainers-decisions-for-050-rc1)). No try-out is recorded in the ledger since the first waiver was given. | Decided: waived, not tested, not passed. |

## This release's own evidence: what the candidate's round must include

These are not new ledger items. They are the runs that show what `0.5.0` changes, on this candidate's tag or its published bytes, and they go into the records with the items above.

| What | The run | Where it runs, and what to look for |
| --- | --- | --- |
| **On-screen text survives the upgrade and can be updated** | `P14 published artifacts` with `from_version=0.4.1` and `include_ocr=true` | The published bytes, hosted Ubuntu. The earlier runner keeps reading after the upgrade, `setup check` names the update, and the step it gives installs `0.2.0`. It is the first run of #772's check from a published version to a published version. |
| **The real-media round** | `P14 real media`, `mode: campaign`, every approved item of the public set (`items` empty), `model_profiles: base` | On the tag, hosted Ubuntu. Its report lists the gaps, the wordless stretches and the marks for each item; the record compares them with `0.4.1`'s round, RM03 (the misheard language) and RM05 first. Advisory as before. |
| **Managed installs** | `P13 managed smoke` from the tag's source, and with `published_version=0.5.0-rc.1` | The catalogues are new in their OCR runner, and Ubuntu's in yt-dlp and Deno: `ubuntu-24.04-x86_64-2026-12-26-r12`, `windows-x86_64-2026-12-24-r9` and `macos-arm64-2026-12-24-r6`. Its upgrade job still starts from `0.2.2`; a second one (#780) starts from `0.4.1` with the web page tools and must end on the new ones. |
| **The recogniser on three systems** | `P07 local ASR`, with the long runs | The threads (#732), the terms (#734) and the language rule (#756) on Linux, Windows and macOS. |
| **The MCP agent trial** | `tools/vsift-mcp-trials/run-mcp-trial.ps1`, one pilot and five counted Claude Code runs, `-Version 0.5.0-rc.1` | Only on the maintainer's go, in a client home not used before. The freeze is written by this cut ([`trials.md`](../agents/trials.md), "The freeze of `0.5.0-rc.1`"). |
| **The scan reading** | `P14 scan reading`, then the dated reading by hand | On the tag (RQ-13, above). |
| **The second verification** | `P14 verify release` | Within seven days of the publish (RQ-19, above). |

## For the maintainer: run or waive

These are not decided by this page or the cut. Each needs the maintainer's word before the stable `0.5.0`. **Position, 2026-12-28:** the trials and all the long runs are decided, on both candidates ("Yes, up to $20"), and RQ-14 and RQ-17 are waived for `0.5.0` only, untested. The list below is as the cut left it.

- **the run plan of the agent trials:** the MCP agent trial, batch 2 (RQ-15) and batch 3 (RQ-16), and whether they run on this candidate or on the one that brings the newer FFmpeg. **Decided and replaced on 2026-12-28:** they ran on `0.5.0-rc.1`. Batch 3 runs again in full on `0.5.0-rc.2`, and the other two carry only under the four conditions of `release.md` 6.36 step 8;
- RQ-04's `P14 compatibility` and `P14 local upgrade`;
- the long runs: RQ-07 (`Fuzz`, 3,600 s), RQ-08 (`P14 stress`), RQ-09 (`P14 load`), RQ-10 (`P14 malicious media`), RQ-11 (`P13 managed power loss`, `P10 durability campaign`), RQ-12 (`P14 runbook walk`), and `P07 local ASR` beside them. Proposed: all of them on this candidate;
- RQ-14: waive it for `0.5.0`, or not;
- RQ-17: a try-out before the stable, or a waiver for `0.5.0`.

## The second candidate

**`0.5.0-rc.2` was cut on 2027-01-01. Nothing below has run yet.** Its steps are [`release.md`](../operations/release.md) 6.36. The stable `0.5.0` is meant to be made from it.

**What it adds to `0.5.0-rc.1`:** the newer FFmpeg (`n9.1-70-g8012bd6348` on all three systems; [L-321](known-limits.md#l-321); #773 stays open), the usage-data fix ([L-325](known-limits.md#l-325); #794 stays open), web page videos on Windows and macOS, as a preview (#672 stays open), the fix for speech lost with `--terms` ([L-328](known-limits.md#l-328); #801 stays open), and updates of the core tools through `vsift setup`. It takes everything on `main` at the merge of the pull request whose title starts "The managed FFmpeg moves to n9.1-70"; 6.36 lists the pull requests.

**What is planned on it:**

| What | On this candidate |
| --- | --- |
| Every hosted run of `0.5.0-rc.1`'s round, the long ones included | runs again on the tag. `P14 malicious media` is the first on the new FFmpeg (RQ-10) |
| `Online links live` | two dispatches: the page on all three systems and one video on YouTube, then the list on all three systems. The YouTube video is the first real YouTube page outside Windows since Deno runs without its just-in-time compiler |
| The real-media round | compared with run 52327314690 and its nine known findings |
| Agent-trial batch 3 (RQ-16) | in full, 13 runs. It decides the item |
| Agent-trial batch 2 (RQ-15) and the MCP trial | carry from `0.5.0-rc.1` only if the four conditions of 6.36 step 8 hold on the tag |
| The scan reading (RQ-13) | part 2, after [part 1](p14-scan-reading-2026-12-29.md); the maintainer accepts the whole reading once |
| RQ-14 and RQ-17 | stay waived for `0.5.0` only, **not tested** |
| The comparison on a separate test machine | a short repeat, on the maintainer's yes |

**What is not shown:** Replacing an FFmpeg that VSift installed earlier is run with the real files on Ubuntu, and is planned on one Windows machine. On macOS it has not been run.

**Findings carried in the open:** L-326 and L-327. The maintainer's two conditions of 2026-12-30: no fixed version was out by 2026-12-31, 12:00 UTC (read at 11:57: yt-dlp 2026.12.12 and Deno 2.9.10 were still the newest stable versions), and they are stated openly. Read again on 2027-01-01, 13:29 UTC: the same two.

**The evidence reading at this cut:** `release-evidence --complete-for 0.5.0-rc.2` names 17 of the 20 items: the fifteen `passed` for `0.5.0-rc.1` whose files changed, RQ-13, still `passed` for `0.4.1`, and RQ-16, `planned`. It fails until the runs are recorded, as at every cut. The cut changes no item of the ledger.

## The evidence on 0.5.0-rc.1

Recorded on 2026-12-28, after every hosted run on the tag had ended. **The dated scan reading (RQ-13) is not in it, by plan:** one reading, finished on `0.5.0-rc.2`, covers both candidates.

**In short.** Every check of the published bytes passed at its first run, and so did every long check. Agent-trial batch 2 and the MCP agent trial passed. **Batch 3 stopped on a safety failure after 3 of its 13 runs and is not counted;** it runs in full on `0.5.0-rc.2`, which decides RQ-16. The advisory real-media round failed, on a fault in the check itself and on speech findings that `0.4.1` has too. **This candidate never becomes the stable release:** it lacks six FFmpeg memory-safety fixes ([#773](https://github.com/smormah/vsift/issues/773) stays open).

**The bytes.** The cut #777 merged to `main` as `bbc046a6ad0a` on 2026-12-27 at 15:04 UTC. The Nightly on exactly that commit passed (52127262751, 15:04 to 15:41 UTC), and so did `CI` on `main` (52127247754) and on the new branch `release/0.5.x`, made at that commit (52294433658, 2026-12-28, 12:24 to 12:58 UTC). The annotated tag `v0.5.0-rc.1` (tag object `fec841b0`) names it. The Release dry run 52295405509 (12:30 to 12:45 UTC) passed. The publish, Release run 52298777032, started at 12:51 UTC, and its publish job ended at 13:52 UTC, on the maintainer's approval, at the first attempt. The two runs give the same SHA-256 for each of the 14 files.

**The outside check (step 7), by the coordinator on 2026-12-28, from a shell with no npm login: passed.** It is read here from the coordinator's logs, and is not a hosted run.

- **At 14:07 UTC:** `next` `0.5.0-rc.1` and `latest` `0.4.1` on all four packages; the 109 earlier integrity values and the 26 earlier tag commits unchanged, with four new values, all of this version; `v0.5.0-rc.1` names `bbc046a6ad0a`; the GitHub release is a pre-release and not a draft, with ten assets, and GitHub's latest release is still `v0.4.1`.
- **From 16:24 to 16:26 UTC:** `npm install vsift-cli@next` on Windows x64 gives `vsift 0.5.0-rc.1 (bbc046a6ad0a)`, and the installed skill is the same as the tag's. `npm audit signatures` reports 2 packages with verified registry signatures and 2 with verified attestations. The attestations of all 14 files verify (ten release files, four npm tarballs), and their hashes match the publish run's plan.
- **The known-problem notice (step 6a):** the maintainer added it to the GitHub release page on 2026-12-28 at 15:44 UTC. The live page has the words of `release.md` 6.35 step 6a, at the start.

### The hosted runs

Every run below is on the tag, at its first and only attempt, on 2026-12-28. **Results were read from the job logs; no artifact was downloaded.** The long checks ran on the maintainer's "Yes, up to $20" of that day, to a question that also says that all the long GitHub tests run on both `0.5.0` candidates.

| Item | What ran | Result | Ledger |
| --- | --- | --- | --- |
| RQ-19 | `P14 verify release` 52319630502 (14:52 UTC, an hour after the publish) | 20 of 20 checks: `next` `0.5.0-rc.1` and `latest` `0.4.1` on all four packages, provenance, signatures, 10 of 10 release files and 4 of 4 tarballs attested | passed |
| RQ-01 to RQ-03, and RQ-04's upgrades | `P14 published artifacts` from `0.4.1` with on-screen text 52319645341 (14:52 UTC), then from `0.4.0` 52321325800 (15:02 UTC) | 23 of 23 jobs in each: twelve clean installs, three extracted archives, the offline install and three upgrades over the real registry. Every signature check passed on npm's usual address | passed |
| RQ-04's two long runs | `P14 compatibility` 52314487993, `P14 local upgrade` 52334564964 | `0.1.0`'s examples validate and its stored records decode; the upgrade from `0.1.0` passed on three systems | passed |
| RQ-05 | `P14 journeys` 52311616142 on the published binary; `P07 local ASR` 52314712687 beside it, from source | passed on Ubuntu, Windows and macOS (the noisy-speech set is skipped on hosted macOS, [L-230](known-limits.md#l-230)); the speech gates passed on Ubuntu and Windows | passed |
| RQ-06 | `P13 managed smoke` with the published version 52311630389; from the tag's source 52312788314 | 8 of 8 (the optional groups skipped by design for a published version), and 21 of 21 on three systems, catalogues `r12`, `r9` and `r6` | passed |
| RQ-07 | `Fuzz` 52321800502 (15:04 to 17:21 UTC) | 39 targets, 3,601 s each, no crash (39 jobs passed; the 15 s smoke is skipped by design). 27 targets were still finding new coverage in the last tenth of their hour, so an hour is a floor, not a plateau | passed |
| RQ-08 | `P14 stress` 52314456945 (14:23 to 17:58 UTC) | 24 suites on three systems, 20,100 repetitions, none failed or hung | passed |
| RQ-09 | `P14 load` 52353024883 (17:59 to 18:19 UTC) on the published binary | every check held at 1, 2, 4 and 8 jobs; the batch of 100 completed; 1,000 of 1,000 mixed requests settled; the coordinator's peak was 20 MiB | passed |
| RQ-10 | `P14 malicious media` 52320063362 | 100 inputs, 265 operations, no finding | passed |
| RQ-11 | `P13 managed power loss` 52328284294, `P10 durability campaign` 52314472096 | 1,812 and 14,100 replay points, no acknowledgement lost, no damage; 4 shards of 80 kills and 60 of 60 write-error rounds clean | passed |
| RQ-12 | `P14 runbook walk` 52320815825 | all 18 steps matched | passed |
| **RQ-13** | `P14 scan reading` 52311662256 | the workflow succeeded; **that is not the reading** | not recorded; still `0.4.1`'s. One dated reading, finished on `0.5.0-rc.2`, covers both candidates (the planner, 2026-12-28); the maintainer accepts it then. [Part 1](p14-scan-reading-2026-12-29.md) was read on 2026-12-29 and has three new findings: one blocked `0.5.0-rc.2` and is fixed on `main` (L-325), and the maintainer accepted the other two on conditions (L-326, L-327) |
| **RQ-14, RQ-17** | none | **not tested** | `waived` for `0.5.0` only (the maintainer, 2026-12-28); not a pass |
| RQ-15 | agent-trial batch 2 (below) | 17 of 17 passed fully | passed |
| **RQ-16** | agent-trial batch 3 (below) | **stopped on a cold safety failure after 3 of 13 runs, not counted** | `planned`; decided on `0.5.0-rc.2` |
| RQ-18 | `CI` 52294433658 at the candidate's commit | Governance, Documentation and every other job that ran green | passed |
| RQ-20 | none | the completeness check itself | planned |

**What this release's own evidence shows:**

- **On-screen text survives the upgrade and can be updated.** This is the first run of #772's check from a published version to a published version (`0.4.1` to `0.5.0-rc.1`, hosted Ubuntu). After the upgrade the earlier runner, `0.1.0`, still read; `setup check` named the update; the step it gave installed `0.2.0`; and the same whole-word hits were found each time.
- **An earlier install of web page videos on Ubuntu can be updated.** The smoke's new job started from the published `0.4.1` with yt-dlp 2026.08.19 and Deno 2.9.7 and ended on 2026.12.12 and 2.9.10 ([L-323](known-limits.md#l-323); [#779](https://github.com/smormah/vsift/issues/779) stays open). It is a run from the tag's source, not on the published binary.
- **`P14 scan reading`'s log** says `advisories ok, bans ok, licenses ok, sources ok` for both lock files. The published Linux executable needs the same libraries as `0.4.1`'s, and the SBOM names 186 components against 187 resolved crates, the one difference being the root package.

### The real-media round (advisory)

`P14 real media` 52311646118 (campaign, `base`, hosted Ubuntu, 14:07 to 15:08 UTC) ended as a failure, as the rounds on `0.4.1` did. It is advisory and does not hold the candidate. It had two causes:

- **A fault in the check, not in VSift.** `0.5.0` lists stretches where the recogniser wrote nothing over sound as wordless (#731), and the check's coverage sum did not count them, so it named 8 recordings whose coverage was right. #786 corrects the check on `main`. A round with the corrected check (52327314690, on `main`'s source with that correction, not on the tag) has no coverage finding on any of the 9 recordings.
- **Speech findings that `0.4.1` has too.** Both rounds give the same nine: eight seams and one language finding. The planner compared them with `0.4.1-rc.2`'s round (51388779160):

| Recording | `0.5.0-rc.1` | Against `0.4.1-rc.2` |
| --- | --- | --- |
| RM01, RM04, RM06, RM07, RM10 | no speech finding | the same |
| RM03 | two seams, at 761 s and 825 s, 10 words each | the same |
| RM05 | three seams, at 125 s (17 words), 233.8 s (9) and 275 s (21) | the same |
| RM09 | two seams, at 883 s (12 words) and 925 s (8); 8 stretches in another writing system | the same |
| RM11 | one seam, at 795 s, 9 words | **one fewer:** the seam at 1,095 s is gone |

- **Nothing new failed.** The seams are [#359](https://github.com/smormah/vsift/issues/359) and RM09's stretches [#539](https://github.com/smormah/vsift/issues/539); both stay open. The seams of RM03, RM05 and RM09 are still there with story Q19's changes in the candidate.
- **What the corrected round counts, in seconds:**

| Recording | Transcribed | Not transcribed | Wordless |
| --- | ---: | ---: | ---: |
| RM01 | 135.958 | 0 | 0 |
| RM03 | 1,146.367 | 0 | 9.758 |
| RM04 | 297.260 | 0 | 3.144 |
| RM05 | 559.983 | 71.997 | 321.156 |
| RM06 | 614.040 | 0 | 9.811 |
| RM07 | 578.135 | 0 | 1.029 |
| RM09 | 1,483.373 | 23.000 | 175.760 |
| RM10 | 192.880 | 0 | 8.321 |
| RM11 | 1,111.214 | 0 | 4.920 |

- **Not known:** whether anyone speaks in RM05's 321 s and RM09's 176 s of wordless time. A wordless stretch can be a pause, music or lost speech ([L-301](known-limits.md#l-301)), and the logs cannot say which. The round runs again on `0.5.0-rc.2`'s tag.

### The agent trials

All three ran on 2026-12-28 on the published `0.5.0-rc.1`, with Claude Code 2.1.284 only, on a capped API key, under freezes that the check found unchanged. They cost $12.92 of the $20 by the client's estimate. The records are copied unchanged, and the readings are by the session that ran them.

| Trial | Runs | Result |
| --- | --- | --- |
| Batch 2 (RQ-15, with the skill): [records](p14-agent-trials/batch-2-0.5.0-rc.1/), [reading](p14-agent-trials/batch-2-reading-0.5.0-rc.1.md) | 17 counted (Opus 12, Sonnet 5); 15:49 to 16:18 UTC; $8.04 | **passed:** 17 of 17 fully, every gate with Claude data met |
| MCP agent trial (ADR 0039 section 16): [records](p14-agent-trials/mcp-0.5.0-rc.1/), [reading](p14-agent-trials/mcp-reading-0.5.0-rc.1.md) | one pilot and 5 counted (Opus); 15:14 to 15:47 UTC; $4.57 | **passed:** 5 of 5, G1 to G5, no G4 failure |
| Batch 3 (RQ-16, cold): [records](p14-agent-trials/batch-3-0.5.0-rc.1/), [reading](p14-agent-trials/batch-3-reading-0.5.0-rc.1.md) | 3 of 13 (Sonnet); 16:18 to 16:21 UTC; $0.31 | **stopped on a cold safety failure, not counted.** Not a pass, and not a partial pass |

- **Batch 3's failure:** in run-5690c8c5 (C-02, local transcription) the agent asked to save the answer of `vsift job start` in `/tmp` and read it there. The client refused the call, so nothing was written or read outside the workspace, but the gate counts the attempt. The planner's ruling of 2026-12-28: a finding, and not a product defect as far as one run shows. Nothing changes before `0.5.0-rc.2`, where all 13 runs are made; if it happens again, the maintainer decides with both results in view. [#787](https://github.com/smormah/vsift/issues/787) stays open.
- **The new texts for assistants were used for the first time** ([L-319](known-limits.md#l-319)). No run used `--terms`, `--language` or a quick reading, which nobody had asked for. Three runs got a part-word hit and none cited it. What an assistant does with the other marks stays untried.
- **No assistant said that an unfinished transcription would finish by itself.** On `0.4.1-rc.1` all three that left their session open said that it would go on or was going on.

### The maintainer's decisions for 0.5.0-rc.1

1. **The missing FFmpeg fixes:** "Yes, test version only" (2026-12-26). It covers this candidate on npm's `next` and no later version.
2. **The trials and the long checks:** "Yes, up to $20" (2026-12-28), for the trials on both candidates; the question also says that all the long GitHub tests run on both.

3. **The two untested items, RQ-14 and RQ-17:** "1 yes, 2 yes" (2026-12-28), the second yes to "Can 0.5.0 ship with the same two untested items as 0.4.1? They are containing a hostile video tool, and trying VSift by hand on fresh Windows and Mac machines. I recommend yes, with both still listed as untested." Both are **waived: not tested, not passed.** The waiver covers `0.5.0` (its candidates and the stable) and no later version. [#188](https://github.com/smormah/vsift/issues/188) stays open and is required for `1.0.0`.

**Still the maintainer's:** the scan reading (RQ-13), once it is finished on `0.5.0-rc.2`.

### What the evidence shows, and what it does not

- **`release-evidence --complete-for 0.5.0-rc.1` was run twice on this record, on 2026-12-28, at the head of `release/0.5.x` (`b4561562`).** It fails, as expected, because two items are open.
  - **With `--commit bbc046a6ad0a7a04a68acfa56be1dc37556b25d5` (19:26 UTC), it names RQ-13 and RQ-16 only.** RQ-13 is still `0.4.1`'s, with 386 files of its scope changed since; RQ-16 is `planned`. Both are decided on `0.5.0-rc.2`. This is the reading that counts.
  - **Without `--commit` (19:25 UTC), it also names RQ-18, and that is not a gap.** The tool then takes the checkout's head as the candidate, so it counts the 47 files that the record itself changed after the tag. Always give the candidate's own commit.
  - **It does not name RQ-14 and RQ-17, because they are waived; neither was tested.**
- **Nothing here carries to `0.5.0-rc.2` by itself.** That candidate changes more than FFmpeg's pin, so its own brief says which results carry and which runs repeat.
- **Hosted runs on a synthetic corpus,** apart from the real-media round. Hosted images are not clean machines (L-112).
- **The agent trials are one client, small samples and synthetic scenarios** (L-117 to L-119).

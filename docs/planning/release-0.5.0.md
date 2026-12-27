# The minor release 0.5.0: the plan

Status: **the plan for the minor release `0.5.0` and the record of its evidence. Position on 2026-12-27: the first candidate, `0.5.0-rc.1`, is being cut by the pull request "The release candidate 0.5.0-rc.1" into `main`. It is not branched, tagged or published, and no evidence is recorded for it yet.** It is the first candidate of a new minor release, cut on `main` by [`release.md`](../operations/release.md) 6.18 as `0.4.0-rc.1` was (6.29): the maintainer makes a new branch, `release/0.5.x`, at the cut's merge commit, and nothing is deleted. The maintainer's runbook for it is `release.md` 6.35.

**No stable `0.5.0` is made from this candidate.** `0.5.0-rc.1` installs the same FFmpeg as `0.4.1`, which lacks six memory-safety fixes made on 2026-12-15 ([#773](https://github.com/smormah/vsift/issues/773) stays open; [L-321](known-limits.md#l-321)). The next candidate, `0.5.0-rc.2`, brings a newer FFmpeg, and the stable release is built from that one or a later one. This candidate is cut first so that a fault in the rest of `0.5.0` shows while there are days to correct it.

**The maintainer accepted the missing FFmpeg fixes for `0.5.0-rc.1` only, on 2026-12-26.** The question was: "May 0.5.0's first test version go out with today's FFmpeg?" The answer: **"Yes, test version only"**. That accepts [L-321](known-limits.md#l-321) for this candidate on npm's `next`. It covers no later candidate, and the stable release `0.5.0` must install an FFmpeg with the fixes. It is not the go to tag, publish or approve anything. The changelog states the problem, and so will the candidate's GitHub release, once the maintainer has approved the exact text ([`release.md`](../operations/release.md) 6.35 step 6a).

## What this release is, and why

`0.4.1` corrected what the trials of `0.4.0` found. `0.5.0` carries the work that waited for it: finding part of a word, spelling a recording's own names, saying where speech was lost or doubtful, quicker reading of on-screen text and quicker transcription. **It is a minor release, not a work packet:** P00 to P14 stay complete, the claims rung stays `candidate`, and nothing here is a statement of support.

It is a minor release and not a patch because it adds commands' options (`--terms`, `--language`, `--reading`), changes what a search returns, and changes one failure code on purpose (`BUSY` in place of `INVALID_ARGUMENT` for a read before the first part of a transcript). No command, option or JSON field is removed.

## Where things stand (2026-12-27, before the cut)

| Version or branch | State |
| --- | --- |
| `0.4.1` | The current release: published on 2026-12-26 (tag `v0.4.1` at `94200ed1563c`, Release run 51975940899), npm `latest` on all four packages and GitHub's latest release. Its records are on `main` (#775, #776). |
| `0.4.1-rc.2` | npm `next` on all four packages (tag `v0.4.1-rc.2` at `8e024c8488d0`), deprecated since 2026-12-26. Read on 2026-12-27. |
| `0.4.0` | Superseded by `0.4.1`; the second upgrade baseline of this candidate. |
| `release/0.4.x` | Stays. It is where a hot fix of `0.4.x` is made until the stable `0.5.0` is published. |
| `release/0.3.x`, `release/0.2.x` | At `4fed0a5b8d9b` (`0.3.0`) and `709de47b4650` (`0.2.4`). Unchanged by this release. |
| `release/0.5.x` | **Does not exist. The maintainer makes it** at the cut's merge commit (6.35 step 3). The branch and tag rulesets and the `release` environment cover `release/*` and `v*` (read on 2026-12-25). |
| `0.5.0-rc.1` | **Being cut.** On npm it answers 404; there is no `v0.5*` tag. |
| `main` | At `ea3d133d` (#780) when this cut was made ready. The last Nightly passed at `2efe8b97` (#775; run 52045915943, scheduled, 2026-12-27). The cut's merge commit needs its own (6.35 step 1). |

## What is in it

**Everything below is on `main` at the cut and in `0.5.0-rc.1`, and in no published version.** The `[0.5.0-rc.1]` section of the [changelog](../../CHANGELOG.md) has every change in detail. Thirty-three pull requests merged to `main` between the cut of `0.4.1-rc.1` (`1637cd76`) and `ea3d133d`. Against the tag `v0.4.1` that base differs in 379 files. The skill changed in five files, the MCP tools file changed, the fuzzing keeps its 39 targets with new and changed seeds, and **no outside dependency moved** in either lock file (the OCR runner goes from `0.1.0` to `0.2.0` and gains two test dependencies already in the lock). On Ubuntu, two programs that VSift installs did move: yt-dlp from 2026.08.19 to 2026.12.12 and Deno from 2.9.7 to 2.9.10 (#780).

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

- **The newer FFmpeg** ([#773](https://github.com/smormah/vsift/issues/773) stays open; [L-321](known-limits.md#l-321)). It comes with `0.5.0-rc.2`.
- **Web page videos through a yt-dlp that VSift installs on Windows and macOS** ([#672](https://github.com/smormah/vsift/issues/672) stays open).
- **A compressed form of the larger speech model,** and the follow-ups of `--terms` (story Q20).
- **An installer that tries a failed download again by itself.** The retries of #770 and #771 are in the test tools only.
- **`--language` on `vsift <video>` and in a `job run` request** ([L-311](known-limits.md#l-311)).
- **Labelling speakers inside the transcription job** ([#676](https://github.com/smormah/vsift/issues/676) stays open, [L-275](known-limits.md#l-275)) and **speaker names suggested from on-screen text** ([#677](https://github.com/smormah/vsift/issues/677) stays open).
- **The cap on the text detector's input for wide frames** ([#667](https://github.com/smormah/vsift/issues/667) stays open).
- **Testing as a standard, unelevated Windows user** ([#680](https://github.com/smormah/vsift/issues/680) stays open), by the maintainer's decision of 2026-12-15.
- **The measurement of VSift's value** with and without it, which comes after this release.
- **The strict worker's adversarial evidence** ([#188](https://github.com/smormah/vsift/issues/188) stays open, RQ-14, [L-068](known-limits.md#l-068)): required for `1.0.0`, untouched by this release.

## What is known not fixed

- **Fixed in the next candidate: the FFmpeg that VSift installs lacks six memory-safety fixes** ([#773](https://github.com/smormah/vsift/issues/773) stays open; [L-321](known-limits.md#l-321)). Two are in the HEVC (H.265) decoder, which VSift uses to read frames, and four in the VVC (H.266) decoder. No CVE names them and no severity is published; we treat them as High until one is, and that is our own caution. That a crafted video could do harm through VSift is a reading of the source; nothing was run. `0.3.0`, `0.4.0` and `0.4.1` carry the same build. Accepted for `0.5.0-rc.1` only (above). **Until a version has the fixes, open videos only from sources you trust.**
- **An earlier install of web page videos on Ubuntu keeps the old yt-dlp until the person updates it** with `vsift setup --include web-videos` ([L-323](known-limits.md#l-323); [#779](https://github.com/smormah/vsift/issues/779) stays open until a published stable release has the fix).
- **The candidate's changes are shown by tests and hosted runs on `main`, not on the published bytes.**
- **No assistant has been tried with the new skill or MCP texts** ([L-319](known-limits.md#l-319)). The trials below are the check.
- **The update of on-screen text from a published release has not been run.** #772 is the check for it, and it can only run against a published version that installs the runner `0.2.0`, which this candidate is the first to be.
- **Findings still open:** [#359](https://github.com/smormah/vsift/issues/359) (speech lost where two pieces meet), [#678](https://github.com/smormah/vsift/issues/678) (words invented over noise), [#539](https://github.com/smormah/vsift/issues/539) and [#474](https://github.com/smormah/vsift/issues/474) (the wrong language), [#735](https://github.com/smormah/vsift/issues/735), [#761](https://github.com/smormah/vsift/issues/761), [#762](https://github.com/smormah/vsift/issues/762) and [#767](https://github.com/smormah/vsift/issues/767).
- **Waiting for the maintainer, unchanged by this cut:** [#188](https://github.com/smormah/vsift/issues/188), and moving `next` ([L-108](known-limits.md#l-108)).

## The route: a new release line cut on `main`

By `release.md` 6.18 (steps 1 to 3), as `0.4.0-rc.1` was (6.29). The exact steps are 6.35. In order:

1. **The cut:** the coordinator merges this pull request to `main` after `0.4.1` is published and its records are on `main`, and waits for the `CI result` of the merge commit; the Nightly runs on exactly that commit (scheduled or dispatched) and must pass.
2. **The new branch and the tag (the maintainer):** `release/0.5.x` at the merge commit. **Nothing is deleted:** `release/0.4.x` stays, and `Release window` is not run. Then the annotated tag `v0.5.0-rc.1` on the merge commit.
3. **The dry run on the tag, then the publish on the maintainer's approval** of the `release` environment. The publish moves `next` from `0.4.1-rc.2` to `0.5.0-rc.1` on all four packages; `latest` stays `0.4.1` and GitHub's latest release stays `v0.4.1`.
4. **The quick checks of the published bytes,** in two parts (6.35 step 7). From 15 minutes after the publish job ends: `P14 journeys` (RQ-05) and `P13 managed smoke` with the published version (RQ-06). From one hour after it, because they read npm's attestation records ([L-320](known-limits.md#l-320)): `P14 verify release` (RQ-19), **within seven days of the publish, the same day if possible**, and `P14 published artifacts` from `0.4.1` first, with on-screen text, and then from `0.4.0` (RQ-01 to RQ-04).
5. **This release's own runs, on the tag:** `P13 managed smoke` from the tag's source on the three systems, and the real-media round (`P14 real media`, `mode: campaign`, on the public set). `mode: speakers` is not part of the round: nothing of speaker labels changed in `0.5.0`.
6. **The long runs, on the tag, as the maintainer decides** (below). **Proposed: all of them on this candidate,** so that a fault shows while there are days to correct it. The next candidate changes FFmpeg's pin only, and its own brief says which runs repeat.
7. **The agent trials, under a run plan the maintainer approves:** the MCP agent trial, batch 2 (RQ-15, with the skill) and batch 3 (RQ-16, cold). This page records the plan; nothing runs without the maintainer's go.
8. **The scan reading** (RQ-13) on the tag. **Nothing runs on the maintainer's machine.**
9. **The records,** by a pull request to `release/0.5.x`, from what each run computed and never earlier. **Then `0.5.0-rc.2` with the newer FFmpeg, and the stable commit `0.5.0` from that candidate or a later one.** Each is a later brief.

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
| RQ-14 the strict worker's adversarial evidence | Waived for `0.4.1` only; `planned` for `0.5.0` ([#188](https://github.com/smormah/vsift/issues/188), required for `1.0.0`). `0.5.0` makes no claim that the strict worker profile contains a hostile decoder or provider. | The maintainer: waive for `0.5.0` or not. |
| RQ-17 the try-outs (Smart App Control, a clean machine, a Mac) | Waived for `0.4.1` only; `planned` for `0.5.0`; no try-out is recorded in the ledger since it was first given. | The maintainer: a try-out before the stable, or a waiver for `0.5.0`. |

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

These are not decided by this page or the cut. Each needs the maintainer's word before the stable `0.5.0`:

- **the run plan of the agent trials:** the MCP agent trial, batch 2 (RQ-15) and batch 3 (RQ-16), and whether they run on this candidate or on the one that brings the newer FFmpeg. **The planner's proposal:** they run on this candidate, and their results carry to `0.5.0-rc.2` if FFmpeg's pin is the only thing that changes there. The maintainer decides;
- RQ-04's `P14 compatibility` and `P14 local upgrade`;
- the long runs: RQ-07 (`Fuzz`, 3,600 s), RQ-08 (`P14 stress`), RQ-09 (`P14 load`), RQ-10 (`P14 malicious media`), RQ-11 (`P13 managed power loss`, `P10 durability campaign`), RQ-12 (`P14 runbook walk`), and `P07 local ASR` beside them. Proposed: all of them on this candidate;
- RQ-14: waive it for `0.5.0`, or not;
- RQ-17: a try-out before the stable, or a waiver for `0.5.0`.

## The evidence on 0.5.0-rc.1

Not yet recorded. The records pull request into `release/0.5.x` adds this section after the runs of the route, from what each run computed and never earlier (6.35 step 9).

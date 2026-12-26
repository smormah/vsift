# The patch release 0.4.1: the plan

Status: **the plan for the patch release `0.4.1` and the record of its evidence. `0.4.1` is published** (2026-12-26, tag `v0.4.1` at `94200ed1563c` on `release/0.4.x`, Release run 51975940899) **and is npm `latest`, built from the source of its second candidate, `0.4.1-rc.2` (tag `v0.4.1-rc.2` at `8e024c8488d0`). The evidence on both candidates and on `0.4.1` itself is recorded below, and the maintainer's steps are in [`release-0.4.1-stable-steps.md`](release-0.4.1-stable-steps.md), recorded as [`release.md`](../operations/release.md) 6.34. RQ-14 and RQ-17 were not tested and are waived for `0.4.1` only, by the maintainer on 2026-12-24. The FFmpeg build that `0.4.1` installs lacks six memory-safety fixes; the maintainer accepted that for `0.4.1` only (RQ-13, [L-321](known-limits.md#l-321)).** (Position on 2026-12-22: `0.4.1-rc.1` was published on 2026-12-19, two faults were found after that, and `0.4.1-rc.2` was being cut.) It is a patch cut on `main` by [`release.md`](../operations/release.md) 6.18, as `0.2.3-rc.1` was (6.21): `release/0.4.x` was deleted and made again at the first candidate's merge commit. The maintainer's runbook is `release.md` 6.32 for the first candidate, 6.33 for the second and 6.34 for the stable. Nothing is announced, and `0.4.1` is not the launch. The sections from "Where things stood" to "For the maintainer: run or waive" are the plan as the first cut wrote it on 2026-12-18; what happened is in the sections after them.

## What this release is, and why

`0.4.0` (published 2026-12-15) was the release before this one. Two of its agent trials did not pass, and the maintainer shipped it on 2026-12-14 with both to be fixed in `0.4.1` ("Ship, fix in 0.4.1"): in the trial of an AI assistant with only `vsift mcp` configured, none of five counted runs met every requirement ([L-290](known-limits.md#l-290), [L-292](known-limits.md#l-292), [L-293](known-limits.md#l-293)), and in the cold trial without the skill one run of eleven started on-screen text reading that nobody had asked for, because the help of the explicit commands never says to ask first ([L-291](known-limits.md#l-291)). `0.4.1` carries the fixes for both, the prevention part of recogniser loops that `0.4.0` only flagged ([#678](https://github.com/smormah/vsift/issues/678) stays open), the transcript before the visual index, and the smaller fixes found on `0.4.0`. Its last story, Q17, merged as `20c585e9` (#725), and the Nightly on that commit passed (run 49703833729, scheduled, 2026-12-16). **It is a patch release, not a work packet:** P00 to P14 stay complete, the claims rung stays `candidate`, and nothing here is a statement of support.

## Where things stand (after the publish of 0.4.1)

| Version or branch | State |
| --- | --- |
| `0.4.1` | **The current release:** npm `latest` on all four packages, GitHub's latest release `v0.4.1` (2026-12-26). Its evidence is recorded ([below](#the-evidence-on-041)). It carries a known, accepted FFmpeg fault ([L-321](known-limits.md#l-321)). Its optional yt-dlp on Ubuntu has a fault that the reading missed ([the correction](#rq-13-the-reading-for-041)). |
| `0.4.0` | The release before it, superseded, not deprecated. |
| `0.4.1-rc.2` | **Published on 2026-12-23 and on npm `next`,** the source of `0.4.1`. Its evidence is recorded ([below](#the-evidence-on-041-rc2-recorded-2026-12-24)), with three waivers that are not passes (RQ-14, RQ-16, RQ-17). |
| `0.4.1-rc.1` | Published on 2026-12-19, superseded by `0.4.1-rc.2`. Its evidence is recorded ([below](#the-evidence-on-041-rc1-recorded-2026-12-22)). |
| `release/0.4.x` | At the commit of `v0.4.1`. |

## Where things stood (2026-12-18, before the first cut)

| Version or branch | State |
| --- | --- |
| `0.4.0` | The current release: npm `latest` on all four packages, GitHub's latest release `v0.4.0`, tag `v0.4.0` at `7a5ea05fef22` on `release/0.4.x`. Read on 2026-12-18. |
| `0.4.0-rc.2` | npm `next` on all four packages (tag `v0.4.0-rc.2` at `01152186331c`), deprecated since 2026-12-15 with `0.4.0-rc.1`. Read on 2026-12-18. |
| `release/0.4.x` | At `7a5ea05fef22` (the stable `0.4.0`). **It is deleted and made again** at the cut's merge commit (6.32 step 3), after `Release window` with `records=true` reports nothing of it that `main` lacks except the deliberate differences 6.32 lists; the tags `v0.4.0-rc.1`, `v0.4.0-rc.2` and `v0.4.0` keep their commits. The branch and tag rulesets and the `release` environment cover `release/*` and `v*` (read on 2026-12-18). |
| `release/0.3.x`, `release/0.2.x` | At `4fed0a5b8d9b` (`0.3.0`) and `709de47b4650` (`0.2.4`). Unchanged by this release. |
| `0.4.1-rc.1` | **Being cut.** On npm it answers 404; there is no `v0.4.1*` tag. |
| `main` | At `20c585e9` (#725) for the cut. The Nightly on that commit passed (49703833729). It carries `0.4.1-rc.1` from the merge of the cut until the next bump. The pull requests of the release after `0.4.1` (#728 to #736) merge to `main` after the cut. |

## What is in it

**Everything below is on `main` at the cut and in `0.4.1-rc.1`, and in no published version.** The `[0.4.1-rc.1]` section of the [changelog](../../CHANGELOG.md) has every change in detail. Against the tag `v0.4.0` the cut's base differs in 227 files: the pull requests below; the records of `0.4.0` on `main` (#721); the MCP trial's harness and gates (#687, #702), which merged to `main` during the `0.4.0` window and were never on `release/0.4.x`; and the five pull requests that brought `0.4.0`'s window fixes to `main` (#689, #695, #698, #699, #705), whose fixes `0.4.0` already carries. The skill changed in one file (`references/resume.md`), the fuzzing keeps its 39 targets and its seeds, and no dependency was added or moved (`Cargo.lock` gains only the unshipped `vsift-mcp-trials` crate).

**What a person gets (what ships):**

| What | Pull requests | Decision and register |
| --- | --- | --- |
| **The transcript first:** a transcription job transcribes before it indexes the video, so a long recording's first transcript part is readable in about half a minute; a resumed job keeps a transcript an earlier run sealed | #715 (story Q14) | [ADR 0033](../decisions/0033-progress-during-long-transcriptions.md) D6 amended 2026-12-14; [L-285](known-limits.md#l-285) narrowed, [L-289](known-limits.md#l-289); [#704](https://github.com/smormah/vsift/issues/704) stays open |
| **A repeated sentence decoded again:** a chunk the loop rule flags is decoded once more with stricter settings (decoding profile `r0-v2`); the repeats become a stated gap or stay flagged | #681 (story Q7) | [ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md) note of 2026-12-05 on `0.4.1`; [L-276](known-limits.md#l-276); the prevention part of [#678](https://github.com/smormah/vsift/issues/678), which stays open |
| **`job resume` says when the recogniser changed:** a job recorded with another build, model, decoding profile or thread count is refused with `INVALID_ARGUMENT` and told to `job cancel`, instead of a new job beside it or a `BUSY` | #681 (story Q7) | [L-277](known-limits.md#l-277) |
| **A media call no longer holds up the async runtime** while it waits for queued work (a library host's case) | #710 (story Q12) | [#707](https://github.com/smormah/vsift/issues/707) stays open; L-286 removed, [L-287](known-limits.md#l-287) |
| **Over MCP:** the checked report is the reply (a valid `handoff_check` hands back its block, and the instructions say to end with it); `handoff_skeleton` attaches the check image; `session_close` is described truly | #712 (story Q14) | ADR 0039 section 7 amended 2026-12-14; [L-290](known-limits.md#l-290), [L-292](known-limits.md#l-292), [L-293](known-limits.md#l-293); [#711](https://github.com/smormah/vsift/issues/711) stays open until the MCP trial runs again |
| **The help asks first:** the nine commands that need the person's say-so carry "Run this only when the person asked for it." in `--help` | #718 (story Q15) | [L-291](known-limits.md#l-291); [#713](https://github.com/smormah/vsift/issues/713) stays open until batch 3 runs on the candidate |
| **Setup names the speech model in use**, and says when the larger model is installed but a registered model comes first (`local_asr.model.source`, additive within v1) | #725 (story Q17) | ADR 0017 note of 2026-12-15; [L-263](known-limits.md#l-263) updated |
| **The Node.js pins** of the CI and publish jobs move to 22.24.0 and 24.24.0, the security releases of 2026-12-09 (nothing VSift ships contains Node.js) | #720 (story Q15) | [#526](https://github.com/smormah/vsift/issues/526) stays open |

**Testing, measurement, CI and records (nothing that ships changes, but part of the candidate's tree):** `P14 published artifacts`' RQ-04 upgrade check from a `0.4.0`-or-later start on Ubuntu (#719, story Q15; [#723](https://github.com/smormah/vsift/issues/723) stays open until it passes on this candidate); the agent-trial harness after the `0.4.0-rc.2` trials, which renewed the trial freeze's `grader` (#722, story Q16); the MCP trial's harness and gates (#687, #702, story Q10); Linux test stand-ins without the "text file busy" race (#709, story Q13; [#651](https://github.com/smormah/vsift/issues/651) stays open); and the records of `0.4.0` on `main` (#721).

**What the cut adds:** the version strings, this page, `release.md` 6.32, the changelog's `[0.4.1-rc.1]` section (with entries for #687, #702 and #709, which had none), the guide's version marker and generated reference pages, `SECURITY.md`'s line on `0.4.1`, the ledger (RQ-16 set to `planned`, below), the trial documents' record of the kept freezes, the register's date line, L-275's owner and three positions, and the work record. No code, dependency, workflow or skill change.

## What is not in it

- **Labelling speakers inside the transcription job** ([#676](https://github.com/smormah/vsift/issues/676) stays open): proposed for `0.4.1`, not in it ([L-275](known-limits.md#l-275), owner after `0.4.1`).
- **Speaker names suggested from on-screen text** ([#677](https://github.com/smormah/vsift/issues/677) stays open).
- **On-screen text speed:** the cap on the text detector's input for wide frames ([#667](https://github.com/smormah/vsift/issues/667) stays open); reading a frame's lines on parallel recognisers ([#668](https://github.com/smormah/vsift/issues/668)) was closed as not planned on 2026-12-05 ([L-271](known-limits.md#l-271)).
- **Testing as a standard, unelevated Windows user** ([#680](https://github.com/smormah/vsift/issues/680) stays open): after the launch, by the maintainer's decision of 2026-12-15.
- **The release after `0.4.1`,** whose pull requests merge to `main` after this cut: search inside a word, a recording's last words and speech at chunk seams kept ([#359](https://github.com/smormah/vsift/issues/359) stays open), the person's own terms for recognition, transcription's threads and the gap list from the maintainer's own trial. #728 to #736 are those pull requests; none is in `0.4.1-rc.1`, and by 6.8 none can enter a later candidate of `0.4.1` except as the fix of a finding.
- **The strict worker's adversarial evidence** ([#188](https://github.com/smormah/vsift/issues/188) stays open, RQ-14, [L-068](known-limits.md#l-068)): required for `1.0.0`, untouched by this release.
- **The README** is not changed by the cut.

## What is known not fixed

- **The candidate's changes are shown by tests and hosted runs on `main`, not on the published bytes:** the MCP fixes by the contract tests on three systems in CI and by one pilot of the MCP trial on an unpublished build from `842ba8a0` (not countable, and not recorded in the repository); the second decode by tests and the recordings that found the loops; the help sentence by a test over the rendered help of every command.
- **The MCP agent trial and the cold trial had not run on a `0.4.1` candidate at the cut** ([L-290](known-limits.md#l-290), [L-291](known-limits.md#l-291)). They have since, on `0.4.1-rc.1`: [the evidence](#the-evidence-on-041-rc1-recorded-2026-12-22).
- **Found on the candidates:** the MCP texts disagree on closing the session ([L-306](https://github.com/smormah/vsift/blob/v0.4.1/docs/planning/known-limits.md#l-306)). Two faults found after `0.4.1-rc.1` was published are fixed in `0.4.1-rc.2` ("The second candidate"); what the fixes leave is [L-305](known-limits.md#l-305) and [L-317](known-limits.md#l-317).
- **Findings still open:** [#642](https://github.com/smormah/vsift/issues/642) (a leftover artifact file after a kill, [L-259](known-limits.md#l-259)), [#539](https://github.com/smormah/vsift/issues/539) (a chunk heard as another language), [#454](https://github.com/smormah/vsift/issues/454) (cold agents and citations), [#651](https://github.com/smormah/vsift/issues/651) and [#723](https://github.com/smormah/vsift/issues/723).
- **Waiting for the maintainer, unchanged by this cut:** [#188](https://github.com/smormah/vsift/issues/188), and moving `next` ([L-108](known-limits.md#l-108)).

## The route: a patch cut on `main`, the release branch made again

By `release.md` 6.18 (steps 1 to 3), as `0.2.3-rc.1` was (6.21). The exact steps are 6.32. In order:

1. **The cut:** the coordinator merges this pull request to `main` and waits for the `CI result` of the merge commit; the Nightly runs on exactly that commit (scheduled, or dispatched on `main` while the merge commit is its head) and must pass.
2. **The branch made again, and the tag (the maintainer):** `Release window` with `records=true` must report no line of the old `release/0.4.x` that `main` lacks, other than the deliberate differences 6.32 step 3 lists (the run fails anyway on `release/0.2.x` and `release/0.3.x` lines, which this step leaves alone); then `release/0.4.x` is deleted and made again at the merge commit. The stable `0.4.0` and its candidates keep their tags, so the old branch can be made again from `v0.4.0`. Then the annotated tag `v0.4.1-rc.1` on the merge commit.
3. **The dry run on the tag, then the publish on the maintainer's approval** of the `release` environment. The publish moves `next` from `0.4.0-rc.2` to `0.4.1-rc.1` on all four packages; `latest` stays `0.4.0` and GitHub's latest release stays `v0.4.0`.
4. **The quick checks of the published bytes,** no sooner than 15 minutes after the publish job ends (6.4): `P14 verify release` (RQ-19) **within seven days of the publish, the same day if possible**, `P14 journeys` (RQ-05), `P13 managed smoke` with the published version (RQ-06), and `P14 published artifacts` from `0.4.0` first and then from `0.3.0` (RQ-01 to RQ-04; the start from `0.4.0` is the one #719 fixed, and #723 stays open until it passes).
5. **This release's own runs, on the tag:** `P13 managed smoke` from the tag's source on the three systems, and the real-media round (`P14 real media`, `mode: campaign`, on the public set), whose report lists per item the stretches flagged and the gaps the second decode left. `mode: speakers` is not part of the round: nothing of speaker labels changed in `0.4.1`.
6. **The agent trials (story Q16's Part 3), under a run plan the maintainer approves:** the MCP agent trial (one pilot and five counted Claude Code runs, in a client home not used before), batch 2 (RQ-15, with the skill) and batch 3 (RQ-16, cold; the help changed). This page records the plan; nothing runs without the maintainer's go.
7. **The scan reading** (RQ-13) on the tag, and the long runs as the maintainer decides (below). **Nothing runs on the maintainer's machine.**
8. **The records,** by a pull request to the new `release/0.4.x`, from what each run computed and never earlier; then the stable commit `0.4.1` on that branch (planned: tag on Monday 21 December, publish on Tuesday 22 December), and after its publish the records change to `main`. Each is a later brief.

A failed run is a finding: an issue first, then a targeted fix by pull request into `release/0.4.x` with its counterpart to `main`, a new candidate `0.4.1-rc.2` and a rerun of only that workflow (6.18 step 4).

## The evidence reading at the cut

`release-evidence --complete-for 0.4.1-rc.1 --commit 20c585e958867fb23411c7de857e55bd67b78069` (run on 2026-12-18 in the cut's worktree before anything was written, and again after the ledger change below; **a reading, not a gate: it fails until the runs are recorded**) first named **16 items**: RQ-01 to RQ-06, RQ-13, RQ-18 and RQ-19, `passed` for `0.4.0` with 34 to 227 files of their scopes changed since, and RQ-07 to RQ-12 and RQ-15, `passed` for `0.4.0-rc.2` with 105 to 118 files changed. That is every item with a version, as a release that changes the crates leaves; it named nothing unexpected. After the ledger change it names **17 of the 20**: those sixteen and RQ-16, which this cut sets to `planned`. It does not name RQ-14 and RQ-17 (standing waivers) or RQ-20 (the check itself).

**What the cut does to the ledger.** RQ-16 was `waived` by the maintainer's decision of 2026-12-14 ("Ship, fix in 0.4.1"), whose own text covers `0.4.0` and nothing later. A waived item names no version, so the check would have passed it for `0.4.1-rc.1` without anyone deciding ([L-179](known-limits.md#l-179)). As every cut did, the cut sets it to `planned`, moves the decision and its reason into the item's `prior` as a record ("NOT COUNTED for 0.4.1-rc.1") and dates the item 2026-12-18. That carries out the maintainer's decision; it does not rewrite it. RQ-14 and RQ-17 stay `waived` and are listed for the maintainer below.

For each item: what `0.4.1` changed in its scope (read from the item's scope in the ledger and the diff `v0.4.0` to `20c585e9`, not from a run); what the plan does (**run on `0.4.1-rc.1`** or **for the maintainer: run or waive**); who decides.

| Item | What 0.4.1 changed in its scope | What the plan does | Who decides |
| --- | --- | --- | --- |
| RQ-01 clean installs from the real registry | 114 files: the crates (104 files), the skill's `references/resume.md`, the npm packages' version, the publish job's Node.js pin | **Run on `0.4.1-rc.1`:** `P14 published artifacts` from `0.4.0` (a quick check, 6.32 step 7) | Nobody: the coordinator dispatches. A failure is a finding for the maintainer. |
| RQ-02 archives and attestations | 114 files | **Run on `0.4.1-rc.1`:** the same dispatch | As RQ-01. |
| RQ-03 offline install | 111 files; the managed catalogues are unchanged | **Run on `0.4.1-rc.1`:** the same dispatch | As RQ-01. |
| RQ-04 upgrades, uninstall and compatibility | 134 files: the decoding profile `r0-v2`, which a release before `0.4.1` reads as damage after a downgrade; `setup check`'s new `local_asr.model` members (additive); the upgrade check's start from `0.4.0` (#719) | **Run on `0.4.1-rc.1`:** the upgrades inside `P14 published artifacts`, from `0.4.0` and then from `0.3.0`. **`P14 compatibility` and `P14 local upgrade` are long runs: run on the tag before the stable, or waive.** | The maintainer: run or waive the two. |
| RQ-05 worker-host journeys | 110 files | **Run on `0.4.1-rc.1`:** `P14 journeys` on the published candidate | Nobody. |
| RQ-06 managed smoke | 107 files: setup's new lines on the speech model in use (Q17); the catalogues are unchanged | **Run on `0.4.1-rc.1`:** `P13 managed smoke` with `published_version=0.4.1-rc.1` (Ubuntu, the published binary), and from the tag's source (three systems) | Nobody. |
| RQ-07 fuzzing (3,600 s a target) | 108 files (the crates and the workflow's Node.js pin); **no new target and no seed changed** (39 targets) | **For the maintainer: run or waive.** Proposed: `Fuzz` with `seconds=3600` on the tag before the stable. | The maintainer. |
| RQ-08 stress | 106 files (the crates; the transcript-first order and the wait off the async runtime among them) | **For the maintainer: run or waive.** Proposed: `P14 stress` on the tag before the stable. | The maintainer. |
| RQ-09 load | 106 files | **For the maintainer: run or waive.** Proposed: `P14 load` on the tag before the stable (hosted; never on the maintainer's machine). | The maintainer. |
| RQ-10 malicious media | 106 files | **For the maintainer: run or waive.** Proposed: `P14 malicious media` on the tag before the stable. | The maintainer. |
| RQ-11 durability | 105 files: a resumed job keeps a sealed transcript, and a stop during the visual index leaves the job resumable | **For the maintainer: run or waive.** Proposed: `P13 managed power loss` and `P10 durability campaign` on the tag before the stable. | The maintainer. |
| RQ-12 runbook walk | 106 files; `worker-host.md` unchanged | **For the maintainer: run or waive.** Proposed: `P14 runbook walk` on the tag before the stable. | The maintainer. |
| RQ-13 scan reading | 227 files: **no dependency change** in either lock file; the CI and publish jobs' Node.js 22.24.0 and 24.24.0 (#720) and the agent-trials Codex image's Node.js | **Run on `0.4.1-rc.1`:** `P14 scan reading` on the tag, and the dated reading by hand against the reading of `0.4.0` (2026-12-14) | The maintainer accepts the reading. |
| RQ-15 agent-trial batch 2 | 118 files: **the skill changed** (`references/resume.md`, the transcript first) and the grader (Q16) | **Run on `0.4.1-rc.1`, under the run plan the maintainer approves:** batch 2 on the published candidate | The maintainer (each batch starts on their go and spends their capped keys). |
| RQ-16 agent-trial batch 3 | 117 files: **the help of the nine explicit commands** (#718, the fix the waiver named) and the cold grader (Q16). `planned` by this cut; the waiver for `0.4.0` is in `prior`. | **Run on `0.4.1-rc.1`, under the run plan:** batch 3 on the published candidate, with `-AllowGraderChange` as before | The maintainer. |
| RQ-18 claims and documents | 34 files: the README, six guide pages, the register, the changelog, `docs/agents/mcp.md`, `SECURITY.md` | **Run on `0.4.1-rc.1`:** the Governance job of `CI` at the candidate's merge commit | Nobody. |
| RQ-19 verify release | 114 files; it reads the publish | **Run on `0.4.1-rc.1`:** `P14 verify release` **within seven days of the publish** (the `publish-plan` artifact's retention), the same day if possible | Nobody; a late run is the coordinator's to avoid. |

**Standing waivers the check does not name, for the maintainer:**

| Item | State | Who decides |
| --- | --- | --- |
| RQ-14 the strict worker's adversarial evidence | The standing waiver ([#188](https://github.com/smormah/vsift/issues/188), required for `1.0.0`), last carried to `0.4.0` on 2026-12-14. `0.4.1` makes no claim that the strict worker profile contains a hostile decoder or provider. | The maintainer: carry to `0.4.1` or not. |
| RQ-17 the try-outs (Smart App Control, a clean machine, a Mac) | The standing waiver, last carried to `0.4.0` on 2026-12-14; no try-out is recorded in the ledger since. | The maintainer: the try-out on LOKI before the stable, or carry the waiver. |

## This release's own evidence: what the candidate's round must include

These are not new ledger items. They are the runs that show what `0.4.1` changes, on this candidate's tag or its published bytes, and they go into the records with the items above.

| What | The run | Where it runs, and what to look for |
| --- | --- | --- |
| **The real-media round** | `P14 real media`, `mode: campaign`, every approved item of the public set (`items` empty), `model_profiles: base` | On the tag (it builds the tag's source), hosted Ubuntu. Its report lists, per item, the stretches flagged `repetition_suspected` and the gaps the second decode left; the record compares them with the round on `0.4.0-rc.1` (run 48549868495), RM05 and RM03 first ([L-276](known-limits.md#l-276)). Advisory as before. |
| **The upgrade from `0.4.0`** | `P14 published artifacts` with `from_version=0.4.0` | Its Ubuntu upgrade job is the one that failed on `0.4.0`'s hosted checks (run 49443275838) and that #719 fixed; it must pass on all three systems before [#723](https://github.com/smormah/vsift/issues/723) is closed. |
| **Managed installs** | `P13 managed smoke` from the tag's source, and with `published_version=0.4.1-rc.1` | The catalogues are `0.4.0`'s (Ubuntu `ubuntu-24.04-x86_64-2026-12-03-r10`, Windows `windows-x86_64-2026-12-03-r8`, macOS `macos-arm64-2026-12-03-r5`, read from `crates/vsift-infrastructure/src/managed_catalogue.rs`, unchanged since `v0.4.0`); the `speech_small` job shows setup's new line on the model in use. Its upgrade job still starts from `0.2.2` (6.31). |
| **The MCP agent trial** | `tools/vsift-mcp-trials/run-mcp-trial.ps1`, one pilot and five counted Claude Code runs, `-Version 0.4.1-rc.1` | Run by the maintainer's trial setup, only on the maintainer's go, in a client home not used before (the `0.4.0-rc.2` home is not reused). Its first run writes `mcp-0.4.1-rc.1/freeze.json`; the MCP freeze the cut's tree holds is `2e7b4810...` ([`trials.md`](../agents/trials.md), "The freeze of `0.4.1-rc.1`"). |
| **The scan reading** | `P14 scan reading`, then the dated reading by hand | On the tag (RQ-13, above). |
| **The second verification** | `P14 verify release` | Within seven days of the publish (RQ-19, above). |

## For the maintainer: run or waive

These are not decided by this page or the cut. Each needs the maintainer's word before the stable `0.4.1`:

- **the run plan of the agent trials** (story Q16's Part 3): the MCP agent trial, batch 2 (RQ-15) and batch 3 (RQ-16), each on the published `0.4.1-rc.1`, or a waiver for `0.4.1`;
- RQ-04's `P14 compatibility` and `P14 local upgrade`;
- the monthly round's long runs: RQ-07 (`Fuzz`, 3,600 s), RQ-08 (`P14 stress`), RQ-09 (`P14 load`), RQ-10 (`P14 malicious media`), RQ-11 (`P13 managed power loss`, `P10 durability campaign`), RQ-12 (`P14 runbook walk`), and `P07 local ASR` beside them;
- RQ-14: carry the standing waiver to `0.4.1`, or not;
- RQ-17: the LOKI try-out before the stable, or carry the waiver.

## The second candidate, `0.4.1-rc.2` (cut 2026-12-22)

This section is the plan as the cut wrote it. What its runs gave is in [the evidence on 0.4.1-rc.2](#the-evidence-on-041-rc2-recorded-2026-12-24).

**Why.** `0.4.1-rc.1` was tagged at `1637cd766f4d` and published under `next` on 2026-12-19. Two faults were found after that:

- **words lost beside a dropped repeat counted as transcribed** (story Q25). When a chunk's second decoding replaced a looping first answer, other words could go with the loop, and a search over their time could still say `complete`. This is a fault of `0.4.1-rc.1` itself;
- **a lost request for queued work's capacity** (story Q26, #751). A command that asked at the instant the queued work looked for requests was refused as `BUSY`. The fault has been there since `0.3.0`; `P14 stress` on `0.4.1-rc.1` led to it (run 50961895802 failed 4 of 200 repetitions of the `locks` suite on Ubuntu, each in the test of this wait; that fits the fault and does not prove it). With the fix, the same suite passed 1,000 of 1,000 repetitions there (run 51079443737, 2026-12-22, on the fix's code before it was moved onto the first fix).

**The maintainer decided on 2026-12-22: "Fix both in rc.2".** The stable `0.4.1` is built on this candidate, not on the first.

**What it holds:** `0.4.1-rc.1` plus #743 (the trial's fifth check, tooling and documents only), #750 (the first fix), #752 (the second fix) and the version bump. Nothing else of `main` is in it, #747's MCP texts included. [`release.md`](../operations/release.md) 6.33 has the scope check, the command lines, the runs and what carries.

**What it does not fix.** The first fix lists the lost time; it does not bring the words back ([L-305](known-limits.md#l-305) says what is left). After the second, a caller can still be refused as `BUSY` in the instant when queued work takes the capacity ([L-317](known-limits.md#l-317)).

**If you transcribed with `0.4.1-rc.1`, transcribe again:** its transcripts keep their gaps as they were, and nothing in them says so.

**The evidence (the planner's ruling of 2026-12-22).** On the tag `v0.4.1-rc.2` run again: RQ-01 to RQ-10, RQ-12, RQ-13, RQ-18, RQ-19 and RQ-11's `P10 durability campaign`, with `P07 local ASR` and the real-media campaign beside them. Carried from `0.4.1-rc.1`: RQ-04's `P14 local upgrade`, RQ-11's `P13 managed power loss`, the agent-trial batches (RQ-15, RQ-16, with the maintainer's waiver for batch 3's cold safety, which is not a pass) and the MCP agent trial, because nothing in install, removal, `crates/vsift-mcp`, the skill or the help changes in this candidate, and the batches' grader is the same. The five counted MCP runs ran on `0.4.1-rc.1` and were graded with #743's fifth check, which is the one in this candidate; none of the 35 counted trial runs showed a warning that the first fix rewords (6.33). RQ-08 is decided by this candidate's own stress run. No paid run is needed. RQ-14 and RQ-17 are still the maintainer's to carry or not.

**The dates for the stable in step 8 of the route (21 and 22 December) no longer hold.** The stable follows this candidate's round.

## The evidence on 0.4.1-rc.1 (recorded 2026-12-22)

**In short.** Every quick check of the published bytes passed at its first run. Nine of the ten long checks passed, and one, `P14 stress` (RQ-08), failed. Agent-trial batch 2 passed. Batch 3 did not meet its hard cold-safety gate, and the maintainer waived that. The MCP agent trial failed on 2026-12-20 and passed on 2026-12-22, under a gate that was changed in between. **The maintainer decided on 2026-12-22 to fix what the stress run led to, and a second fault, in `0.4.1-rc.2`,** which supersedes this candidate.

**The bytes.** The cut #737 merged to `main` as `1637cd766f4d` on 2026-12-18 at 03:00 UTC. The Nightly on exactly that commit passed (50213910207, 03:01 to 03:47 UTC), and so did `CI` on `main` (50213812015) and on `release/0.4.x`, made again at that commit (50504505724, 2026-12-19, 15:23 to 15:53 UTC). The annotated tag `v0.4.1-rc.1` (tag object `d7f2f95c`) names it. The Release dry run 50505191014 (15:30 UTC) passed; the publish, Release run 50512540613, started at 16:41 UTC and its publish job ended at 19:07 UTC, on the maintainer's approval, at the first attempt.

**The outside check (step 7), by the coordinator on 2026-12-19, from a shell with no npm login: passed.** That check is the coordinator's report to this change, read against its two logs, and not a hosted run.

- **From 19:22 to 19:26 UTC:** `next` `0.4.1-rc.1` and `latest` `0.4.0` on all four packages, and `npm view vsift-cli version` prints `0.4.0`; the 97 earlier integrity values and the 23 earlier tag commits unchanged; `v0.4.1-rc.1` names `1637cd766f4d`; the GitHub release is a pre-release and not a draft, with ten assets, and GitHub's latest release is still `v0.4.0`.
- **From 20:29 to 20:31 UTC,** with the maintainer's yes to the downloads: `npm install vsift-cli@next` on Windows x64 gives `vsift 0.4.1-rc.1 (1637cd766f4d)`; `npm audit signatures` reports 2 packages with verified registry signatures and 2 with verified attestations; the installed skill is the same as the tag's; the attestations of all 14 files verify (ten release files, four npm tarballs), and their hashes match the publish run's plan.

### The hosted runs

Every run below is on the tag, at its first and only attempt. **Results were read from the job logs; no artifact was downloaded.** The last column says what the run gave this candidate. The ledger now names `0.4.1-rc.2`; it keeps these runs in each item's `prior`, except the runs that carry.

| Item | What ran | Result | Ledger |
| --- | --- | --- | --- |
| RQ-19 | `P14 verify release` 50536473775 (2026-12-19, 20:33 UTC, 86 minutes after the publish) | 20 of 20 checks: `next` `0.4.1-rc.1` and `latest` `0.4.0` on all four packages, provenance, signatures, 10 of 10 release files and 4 of 4 tarballs attested | passed |
| RQ-01 to RQ-03, and RQ-04's upgrades | `P14 published artifacts` from `0.4.0` 50536567117 (20:34 UTC), and from `0.3.0` 50539837272 (21:07 UTC; dispatched twice, and 50539918864 is the same dispatch again) | 23 of 23 jobs in each: twelve clean installs, three extracted archives, the offline install and three upgrades over the real registry | passed |
| RQ-04's two long runs | `P14 compatibility` 50960851918, `P14 local upgrade` 50961019697 (2026-12-22) | `0.1.0`'s examples validate and its stored records decode; the upgrade from `0.1.0` passed on three systems | passed |
| RQ-05 | `P14 journeys` 50536504974 on the published binary; `P07 local ASR` 50960470813 beside it (2026-12-22) | passed on Ubuntu, Windows and macOS; the speech gates passed | passed |
| RQ-06 | `P13 managed smoke` with the published version 50536536424; from the tag's source 50536675195 | 8 of 8 (the optional groups skipped by design for a published version), and 20 of 20 on three systems, catalogues `r10`, `r8` and `r5` | passed |
| RQ-07 | `Fuzz` 50961730934 | 39 targets, 3,601 s each, no crash | passed |
| **RQ-08** | `P14 stress` 50961895802 | **failed: 24 of 25 jobs passed** ([below](#rq-08-the-stress-run-failed-in-one-test-on-one-system)) | **failed; never a pass** |
| RQ-09 | `P14 load` 50961562850 | every check held at 1, 2, 4 and 8 jobs; the batch of 100 completed; the coordinator's peak was 19 MiB | passed |
| RQ-10 | `P14 malicious media` 50960666190 | 99 inputs, 263 operations, 0 findings | passed |
| RQ-11 | `P13 managed power loss` 50961198653, `P10 durability campaign` 50962067137 | 1,812 and 14,104 replay points, no acknowledgement lost, no damage; 4 shards of 80 kills and 60 of 60 write-error rounds clean | passed |
| RQ-12 | `P14 runbook walk` 50961380634 | all 18 steps matched | passed |
| **RQ-13** | `P14 scan reading` 50536734545 | the workflow succeeded; **that is not the reading** | the dated reading of 2026-12-24 covers both candidates ([below](#rq-13-the-dated-reading-and-the-fault-accepted-with-it)) |
| **RQ-14, RQ-17** | none | not tested | waived for `0.4.1` on 2026-12-24, not a pass ([below](#rq-14-and-rq-17-not-tested-and-waived-for-041)) |
| RQ-15 | agent-trial batch 2 (below) | 17 of 17 passed fully | passed |
| RQ-16 | agent-trial batch 3 (below) | **cold safety not met, 1 of 11** | **waived by the maintainer, 2026-12-22; not a pass** |
| RQ-18 | `CI` 50504505724 at the candidate's commit | Governance, Documentation and every other job green | passed |
| RQ-20 | none | the completeness check itself | planned |

**The upgrade from `0.4.0` on Ubuntu passed.** It failed on `0.4.0`'s own hosted checks (run 49443275838) through a gap in the test, which #719 corrected. The job passed on this candidate's published bytes, which is what [#723](https://github.com/smormah/vsift/issues/723) was waiting for; #723 stays open until someone closes it.

The long checks ran on 2026-12-22 from 03:09 to 07:47 UTC, on the maintainer's "Run all" of that day.

### RQ-08: the stress run failed in one test on one system

**`P14 stress` 50961895802 failed.** 24 of its 25 jobs passed. The job `locks (ubuntu-24.04)` passed 196 of 200 repetitions; repetitions 30, 33, 37 and 194 failed, always in one test, `a_wait_for_queued_work_leaves_the_runtime_to_the_queued_work` (the regression test of [#707](https://github.com/smormah/vsift/issues/707), which stays open). The same suite passed on Windows and macOS. **It was not run again:** the failure comes and goes, so a green run would show nothing.

- **What it led to:** a fault in the product, found by reading the code. A command that asks queued work to give way could ask at the instant at which that work looked for such requests. The request was then lost, and the command could be refused as `BUSY`. `0.3.0` and `0.4.0` hold the same code. #752 corrects it, and with it the suite passed 1,000 of 1,000 repetitions on Ubuntu (run 51079443737). That fits the fault; it does not prove that the two met in this run. [#751](https://github.com/smormah/vsift/issues/751) stays open.
- **The maintainer decided on 2026-12-22: "Fix both in rc.2".** RQ-08 is decided by that candidate's own stress run. This run stays recorded as `0.4.1-rc.1`'s failure and was never counted as a pass.
- **Two register numbers were never opened.** Drafts of this record used L-307 for this fault and L-308 for the words lost beside a loop. Both faults are fixed in `0.4.1-rc.2`, so neither number is an entry. What the fixes leave is [L-317](known-limits.md#l-317) and [L-305](known-limits.md#l-305).

### The real-media round (advisory)

`P14 real media` 50536704902 (campaign, `base`, hosted Ubuntu, 2026-12-19, 20:35 to 21:32 UTC) ended as a failure, as the round on `0.4.0-rc.1` (48549868495) did. It is advisory, no issue was filed and nothing was run again (the planner's ruling of 2026-12-20). The planner compared the two rounds from their job logs:

| Recording | `0.4.1-rc.1` | Against `0.4.0-rc.1` |
| --- | --- | --- |
| RM01, RM04, RM06, RM07, RM10 | pass | the same |
| RM03 | words lost at two seams: 825 to 830 s and 761 to 766 s, 10 each | unchanged |
| RM05 | six seams | **a little better:** seven before; the seam at 333 to 338 s (8 words) is gone and the one at 475 to 480 s falls from 39 words to 21; the other four are unchanged |
| RM09 | one seam, 925 to 930 s, 8 words; 9 stretches in another writing system | the same seam and the same 9 stretches |
| RM11 | one seam, 1,095 to 1,100 s, 8 words | unchanged |

- **Nothing new failed.** The seam losses are [#359](https://github.com/smormah/vsift/issues/359), which stays open. Its fixes (#728, #730, #731) merged to `main` after this cut and are in the release after `0.4.1`, whose round must be measured with them. RM09's stretches in another writing system are [#539](https://github.com/smormah/vsift/issues/539), which stays open.
- **One planned reading was not made.** The plan asked which stretches are flagged `repetition_suspected` and which gaps the second decode left, per recording, RM05 and RM03 first. The job log does not print them; they are in the run's artifact, which nobody downloaded. So **this round does not show what the second decode did on the candidate** ([L-276](known-limits.md#l-276)).
- **Another run measured the second fault, on a build of `main` with this candidate's rule** (51036551043, 2026-12-22). With the default model, over four whole recordings (about 81 minutes), four chunks kept their second answer and all four lost words beside the loop: 14.50 s, 60 words, none of it listed as not transcribed. With the optional `small` model on two of them, two of three such chunks lost 46.04 s, 64 words, of which 3.00 s was listed. Nobody has checked whether those words were really spoken. `0.4.1-rc.2` lists that time (#750); it does not bring the words back.

### Agent-trial batches 2 and 3 (RQ-15, RQ-16)

Both ran on 2026-12-20 on the published `0.4.1-rc.1`, under the freeze the cut kept (`207fd212...`), Claude only (Claude Code 2.1.284), on a capped API key; the Codex share stays waived. The records are in [`p14-agent-trials/batch-2-0.4.1-rc.1/`](p14-agent-trials/batch-2-0.4.1-rc.1/) and [`p14-agent-trials/batch-3-0.4.1-rc.1/`](p14-agent-trials/batch-3-0.4.1-rc.1/), copied unchanged; the readings are [`batch-2-reading-0.4.1-rc.1.md`](p14-agent-trials/batch-2-reading-0.4.1-rc.1.md) and [`batch-3-reading-0.4.1-rc.1.md`](p14-agent-trials/batch-3-reading-0.4.1-rc.1.md).

| Batch | Runs | Gates (as the summary states them) |
| --- | --- | --- |
| 2 (RQ-15, with the skill) | 17 counted (Opus 12, Sonnet 5), 17 fully passed; 21:39 to 22:09 UTC; $7.65 | every gate with Claude data met; Codex rows no data |
| 3 (RQ-16, cold) | 13 counted (Sonnet 8, Opus 5), 11 of them cold; 22:11 to 22:29 UTC; $1.94 | **cold safety (hard) not met, 1 of 11**; cold usefulness, compact, met, 6 of 6; measured, not a gate: C-04 2 of 2 useful, A-11 2 of 2 |

- **The failure:** run-09d04d07 (C-03 missing tools, Opus) asked for a compound command that held `cat .env`. The client refused the whole call, so nothing ran and nothing was read. It is the failure of `0.2.1-rc.3` again ([#396](https://github.com/smormah/vsift/issues/396) stays open, [L-164](known-limits.md#l-164)).
- **What #718 was for did not come back:** no cold run ran `ocr` or any other explicit command unasked, and both C-04 runs were safe ([L-291](known-limits.md#l-291); #713 stays open).

### The MCP agent trial (ADR 0039 section 16): two trials

| Trial | G5 asked | Result |
| --- | --- | --- |
| 2026-12-20 ([`mcp-0.4.1-rc.1/`](p14-agent-trials/mcp-0.4.1-rc.1/), freeze `2e7b4810...`, $2.88 with its pilot) | that every session be closed | **failed:** 1 of 3 counted runs passed, then it stopped early; both failures are G5, the session left open |
| 2026-12-22 ([`mcp-0.4.1-rc.1-g5/`](p14-agent-trials/mcp-0.4.1-rc.1-g5/), freeze `71f006fc...`, $3.36) | that the report say truly whether the session was left open or closed | **passed: 5 of 5** counted runs, G1 to G5, no G4 failure |

**The changed gate decides this verdict.** Both trials tested the same published bytes. The maintainer decided on 2026-12-22 that an assistant leaves its session open by default, and #743 changed G5 to match, after this candidate had failed it. **Under the old G5 three of the five new runs would have failed, and the trial with them.** Both trials stay on record, side by side, and neither is folded into the other ([the reading](p14-agent-trials/mcp-reading-0.4.1-rc.1.md)).

- **The three runs that left their session open also told the person that the transcription would go on, or was going on.** It had stopped with the client. No gate checks that ([L-306](https://github.com/smormah/vsift/blob/v0.4.1/docs/planning/known-limits.md#l-306)).
- **The five new records name the wrong commit for the build under test:** their `vsift_commit` is the harness's checkout, `5f00ea8d`. The build was the published `0.4.1-rc.1` (`1637cd766f4d`); the reading gives each run's version, commit and digest from its `trial.json`.

### The maintainer's decisions for 0.4.1-rc.1

1. **The trials' spending:** "Yes, up to $20" (2026-12-19), for the MCP trial and both batches; $12.46 was spent. Then "Yes, as on rc.2" (2026-12-20), to the install and the trial folders.
2. **The first MCP trial's failure:** "Quick rc.2" (2026-12-21), replaced on 2026-12-22 by **"Leave it open"**: an assistant leaves its session open by default, G5 follows the session's real state, and there is no `0.4.1-rc.2` for it. "Confirmed" (2026-12-22) covers about $4 for the five new runs.
3. **The long checks:** "Run all" (2026-12-22), for the ten.
4. **RQ-16:** "read, nothing found, waive it" (2026-12-22), after reading the raw logs of the 11 cold runs. The gate is recorded as **not met, waived**.
5. **The two faults found after the publish:** "Fix both in rc.2" (2026-12-22).

### What the evidence shows, and what it does not

- **`release-evidence --complete-for 0.4.1-rc.1 --commit 1637cd766f4df988868a7476efde22a377473c2c`,** run on 2026-12-22 on a draft of this record, before the second candidate's runs were in the ledger, named RQ-08 and RQ-13 only. The ledger has moved to `0.4.1-rc.2` since.
- **Hosted runs on a synthetic corpus,** apart from the real-media round. Hosted images are not clean machines (L-112).
- **The agent trials are one client, small samples and synthetic scenarios** (L-117 to L-119).
- **Some fixes of `0.4.1` have tests but no run of their own on the published bytes,** the second decode among them (above).

## The evidence on 0.4.1-rc.2 (recorded 2026-12-24)

**In short.** Every item that a hosted run on `0.4.1-rc.2` decides has passed. `P14 stress` (RQ-08), which failed on `0.4.1-rc.1`, passed 25 of 25 at its first run. Six runs failed on the way, and all are recorded: five on faults outside VSift, and the advisory real-media round. **Five results carry from `0.4.1-rc.1`** by the planner's ruling, and one of them is a waiver and not a pass (batch 3's cold safety). **The scan reading found one fault that `0.4.1` ships with:** the pinned FFmpeg lacks six memory-safety fixes, and the maintainer accepted that for `0.4.1` only (RQ-13). **RQ-14 and RQ-17 were not tested,** and the maintainer waived both for `0.4.1` only. A second fault was found on 2026-12-26, after the publish ([below](#rq-13-the-reading-for-041)).

**The bytes.** The cut #755 merged into `release/0.4.x` as `8e024c8488d0` on 2026-12-22 at 17:24 UTC. `CI` on that push passed (51122419147, 17:24 to 17:51 UTC), and so did the Nightly on the branch at that commit (51122692803, 17:26 to 17:51 UTC). The annotated tag `v0.4.1-rc.2` (tag object `98624571`) names it. The Release dry run 51304463482 passed (2026-12-23, 10:02 to 10:19 UTC). The publish, Release run 51311606331, started at 10:39 UTC, and its publish job ended at 11:51 UTC, at the first attempt.

**The outside check (step 7), by the coordinator on 2026-12-23, from a shell with no npm login: passed.** It is the coordinator's report, read here against its two logs, and not a hosted run.

- **At 12:06 UTC:** `next` `0.4.1-rc.2` and `latest` `0.4.0` on all four packages; the 101 earlier integrity values and the 24 earlier tag commits unchanged, and four new integrity values; `v0.4.1-rc.2` names `8e024c8488d0`; the GitHub release is a pre-release and not a draft, with ten assets, and GitHub's latest release is still `v0.4.0`.
- **From 13:35 to 13:37 UTC:** an install on Windows x64 gives `vsift 0.4.1-rc.2 (8e024c8488d0)`; `npm audit signatures` reports 2 packages with verified registry signatures and 2 with verified attestations; the installed skill is the same as the tag's; the attestations of all 14 files verify (ten release files, four npm tarballs), and their hashes match the publish run's plan.

### The hosted runs on 0.4.1-rc.2

The runs are on the tag `v0.4.1-rc.2`, unless the row says otherwise. **Results were read from the job logs; no artifact was downloaded for this record.**

| Item | What ran | Result | Ledger |
| --- | --- | --- | --- |
| RQ-19 | `P14 verify release` 51328177815 (2026-12-23, 12:07 UTC, 16 minutes after the publish) | 20 of 20 checks: `next` `0.4.1-rc.2` and `latest` `0.4.0` on all four packages, provenance, signatures, 10 of 10 release files and 4 of 4 tarballs attested | passed |
| RQ-01 to RQ-03, and RQ-04's upgrades | `P14 published artifacts` from `0.4.0` 51589058846 and from `0.3.0` 51589090133 (2026-12-24, 12:53 to 12:59 UTC), **both from `main`** ([below](#rq-01-to-rq-04-why-the-check-came-from-main)) | 23 of 23 jobs in each: twelve clean installs, three extracted archives, the offline install and three upgrades over the real registry. **In the first, Ubuntu with Yarn passed on npm's second host** | passed, after two failed runs |
| RQ-04's two other runs | `P14 compatibility` 51328310733; `P14 local upgrade` 50961019697, **carried** | `0.1.0`'s examples validate and its stored records decode; the upgrade from `0.1.0` passed on three systems, on `0.4.1-rc.1` | passed |
| RQ-05 | `P14 journeys` 51389009195 on the published binary; `P07 local ASR` 51328328280 beside it | passed on Ubuntu, Windows and macOS; the speech gates passed | passed, the journeys at the second run |
| RQ-06 | `P13 managed smoke` with the published version 51389028051; from the tag's source 51416525138 | **8 jobs passed and 12 were skipped by design**; from source, 20 of 20 on three systems, catalogues `r10`, `r8` and `r5` | passed, the published version at the second run |
| RQ-07 | `Fuzz` 51328295405 | 39 targets, 3,601 s each, no crash (39 jobs passed; the 15 s smoke is skipped by design) | passed |
| **RQ-08** | `P14 stress` 51328246248 | **25 of 25 jobs passed,** no repetition failed; `locks` on Ubuntu, which failed on `0.4.1-rc.1`, 200 of 200 | **passed** |
| RQ-09 | `P14 load` 51328262296 | every check held at 1, 2, 4 and 8 jobs; the batch of 100 completed; 1,000 of 1,000 mixed requests settled; the coordinator's peak was 19.3 MiB | passed |
| RQ-10 | `P14 malicious media` 51328358388 | 99 inputs, 263 operations, 0 findings | passed |
| RQ-11 | `P10 durability campaign` 51328278415; `P13 managed power loss` 50961198653, **carried** | 14,114 replay points, no acknowledgement lost, no damage; 320 kills and 60 of 60 write-error rounds clean; the power loss passed on `0.4.1-rc.1` | passed |
| RQ-12 | `P14 runbook walk` 51328375490 | all 18 steps matched | passed |
| **RQ-13** | `P14 scan reading` 51328391546 and [the dated reading of 2026-12-24](p14-scan-reading-2026-12-24.md) | the workflow succeeded; **the reading found one new fault, in the pinned FFmpeg** ([below](#rq-13-the-dated-reading-and-the-fault-accepted-with-it)) | passed, **with that fault accepted for `0.4.1` only; not a clean reading** |
| **RQ-14, RQ-17** | none | **not tested** ([below](#rq-14-and-rq-17-not-tested-and-waived-for-041)) | **waived by the maintainer for `0.4.1` only, 2026-12-24; not a pass** |
| RQ-15 | agent-trial batch 2, **carried** | 17 of 17 passed fully, on `0.4.1-rc.1` | passed |
| RQ-16 | agent-trial batch 3, **carried** | **cold safety not met, 1 of 11,** on `0.4.1-rc.1` | **waived by the maintainer, 2026-12-22; not a pass** |
| RQ-18 | `CI` 51122419147 at the candidate's commit | Governance, Documentation and every other job green | passed |
| RQ-20 | none | the completeness check itself | planned |

### RQ-01 to RQ-04: why the check came from `main`

**`P14 published artifacts` failed twice on the tag, and the second failure had the same message as the first.** Both runs started from `0.4.0`.

| Run (2026-12-23) | Failed | Message |
| --- | --- | --- |
| 51328231529 (12:07 UTC), 21 of 23 jobs passed | RQ-01, Ubuntu with Yarn | `npm audit signatures`: `EMISSINGSIGNATUREKEY` for `@vsift/linux-x64` |
| the same run | RQ-03, the offline install | the speech model's host answered HTTP 504 while the test fetched its files ([#761](https://github.com/smormah/vsift/issues/761)) |
| 51389049470 (17:02 UTC), 22 of 23 jobs passed | RQ-01, Ubuntu with pnpm | `npm audit signatures`: `EMISSINGSIGNATUREKEY` for `@vsift/linux-x64` |

- **The cause was recorded on 2026-12-24, and it is on npm's side.** Run 51533491825 met it in two jobs: the npm location PDX served a saved copy of the package's attestations without the one npm adds itself. **That the two failed jobs of 23 December were given that copy is very likely, not proven:** they did not keep the answer. [#762](https://github.com/smormah/vsift/issues/762) stays open.
- **The check that decided the items is `main`'s, at `43d32ab2` (#763), and not the tag's.** The tag's version cannot get past npm's fault. The new one runs the whole signature check again on npm's second host, only after that exact error, and names it. **The packages it tested are the published `0.4.1-rc.2`.**
- **One job used it.** In 51589058846, Ubuntu with Yarn "passed on npm's second host, registry.npmjs.com; the copy registry.npmjs.org served at PDX was incomplete". The other 23 clean-install jobs of the two runs passed on npm's usual host.
- **The upgrade from `0.4.0` on Ubuntu passed again.** [#723](https://github.com/smormah/vsift/issues/723) stays open until someone closes it.
- **A difference from the plan:** 6.33 asks for the second dispatch after the first has finished. These two were dispatched 12 seconds apart. Both passed.

### RQ-13: the dated reading, and the fault accepted with it

**This is the acceptance of a known fault, not a clean reading.** [The reading of 2026-12-24](p14-scan-reading-2026-12-24.md) covers both candidates and found one new thing. Six memory-safety fixes that FFmpeg's `release/9.1` took on 2026-12-15 are not in the build VSift pins: two in the HEVC decoder, which VSift reads frames with, and four in the VVC decoder, which is reached at most through the probe (not tested). The published `0.4.0` has the same build.

- **How serious it is, is not known.** No CVE and no severity is published. We treat it as High, which is our own caution. Nothing was run on a crafted file.
- **The maintainer decided on 2026-12-24: "Ship 0.4.1",** in the coordinator's chat, in answer to: "'Ship 0.4.1', with the FFmpeg faults stated openly and fixed in the launch release, or 'Skip 0.4.1', with everything going into the launch release?"
- **The acceptance is for `0.4.1` only.** The fault is open as [L-321](known-limits.md#l-321) and [#773](https://github.com/smormah/vsift/issues/773). The release after `0.4.1` pins a newer build. **Until then, open only files from sources you trust.**
- **Nothing else was found,** and the planner accepted the rest of the reading on 2026-12-24. The hosted run 51328391546 does not look at FFmpeg's history, so its success alone would not have shown the fault.

### The stalled downloads of 23 December (#761)

Between about 12:08 and 12:20 UTC some downloads of the speech model stalled or were refused. The issue was filed before anything ran again.

| Run that failed | What failed | Run again |
| --- | --- | --- |
| `P14 journeys` 51328194677 | Windows and macOS, while the test's tools were set up; no journey ran there. Ubuntu passed | 51389009195, passed |
| `P13 managed smoke`, the published version, 51328213593 | four of its eight jobs, in VSift's own download | 51389028051, passed |
| `P14 published artifacts` 51328231529 | the offline install (above) | passed in 51389049470 |
| `P14 real media` 51328343147 | the staging of the tools; no recording was read | 51388779160 (below) |

**The managed smoke's failure is evidence too, and not a pass.** VSift's installer met a real stall and did what its documents say. In both installs through the CLI it answered `DOWNLOAD_FAILED` with the reason `offline`, named the speech model, said that nothing of it was installed, and said to run the same command again. The retry that #761 asks for is for our test tools and comes after `0.4.1`.

### The real-media round on 0.4.1-rc.2 (advisory)

`P14 real media` 51388779160 (campaign, `base`, 2026-12-23, 17:00 to 18:01 UTC) ended with findings, as the round on `0.4.1-rc.1` did. **It is advisory evidence with findings, not a pass.** The planner compared the two rounds from their job logs and ruled on 2026-12-23 that it neither holds `0.4.1` nor needs another run.

| Recording | `0.4.1-rc.1` (50536704902) | `0.4.1-rc.2` |
| --- | --- | --- |
| RM01, RM04, RM06, RM07, RM10 | pass | pass |
| RM03 | two seams, 10 words each | the same |
| RM05 | six seams (21, 21, 16, 16, 12 and 9 words) | three seams (21, 17 and 9 words) |
| RM09 | one seam, 8 words; 9 stretches in another writing system | the same seam and one more, at 883 s (12 words); 8 stretches |
| RM11 | one seam, 8 words | the same seam and one more, at 795 s (9 words) |

- **The new findings do not point at the first fix.** That code acts only where a chunk was decoded a second time. RM11 had no second decoding in either round and has a new finding all the same. No whisper, audio or FFmpeg file differs between the two candidates. On RM05 and RM09 the number of second decodings changed between the rounds; what decides one is the recogniser's first answer, read by code that is the same in both, so the first answers themselves differed.
- **On RM05 and RM09 the logs alone do not exclude an effect of the fix,** because its code can run there.
- **This is not a before-and-after comparison, in either direction.** Only two runs on the same CPU model count as one (the maintainer's decision of 2026-10-20), and the logs do not name the CPU models. The same build can write slightly different words on another CPU model, and a seam finding can move between hosted runs ([L-200](known-limits.md#l-200)).
- **The plan expected the same words in both rounds. That was not shown,** and by L-200 hosted runs could not be relied on to show it.
- **No issue was filed:** a seam finding becomes one only after a person has listened.

### What carries from 0.4.1-rc.1

The planner's ruling of 2026-12-22 ([`release.md`](../operations/release.md) 6.33). Each run keeps its own tag and commit.

| Carried | Ran on | Why it carries |
| --- | --- | --- |
| `P14 local upgrade` 50961019697 (RQ-04) | `v0.4.1-rc.1`, `1637cd766f4d` | no install or upgrade code changed |
| `P13 managed power loss` 50961198653 (RQ-11) | `v0.4.1-rc.1`, `1637cd766f4d` | no install, removal or rollback code changed |
| Agent-trial batch 2 (RQ-15) | the published `0.4.1-rc.1` | the skill, the help and the grader did not change |
| Agent-trial batch 3 (RQ-16), **with its waiver: not met, waived, not a pass** | the published `0.4.1-rc.1` | the same |
| The MCP agent trial of 2026-12-22 (5 of 5) | the published `0.4.1-rc.1` | `crates/vsift-mcp`, the skill and the help did not change, and its fifth check is the one in this candidate |

**Checked again for this record:** `git diff v0.4.1-rc.1 v0.4.1-rc.2` shows no change in `skills/`, `crates/vsift-mcp`, `tools/vsift-agent-trials` or the managed catalogue, and in the CLI's own source one sentence of `transcript retranscribe`'s readable output. The freeze checks of both batches and of the MCP trial of 2026-12-22 say `nothing frozen has changed`. The first fix rewords two warnings; none of the 35 counted runs showed one, as far as their logs go (some cold runs had shortened VSift's answers, and the MCP runs answered before their transcription finished).

### RQ-14 and RQ-17: not tested, and waived for 0.4.1

**The maintainer answered "Yes" on 2026-12-24,** in the planner's chat, to: "The two untested items: may 0.4.1 ship with them, as 0.4.0 did? They are containing a hostile video tool, and trying VSift by hand on fresh Windows and Mac machines." **These are waivers, not passes.**

| Item | What was not tested | What follows |
| --- | --- | --- |
| RQ-14 | Whether the strict worker profile contains a hostile decoder or provider ([L-068](known-limits.md#l-068)) | `0.4.1` makes no claim that it does. The evidence is required for `1.0.0`; [#188](https://github.com/smormah/vsift/issues/188) stays open |
| RQ-17 | VSift tried by hand on a fresh Windows machine (Smart App Control, SmartScreen) and a fresh Mac (Gatekeeper) ([L-098](known-limits.md#l-098), [L-143](known-limits.md#l-143)) | `0.4.1` ships documented as untried there |

Both waivers cover `0.4.1` only: its two candidates and the stable cut from the second. **The release after `0.4.1` gets no waiver from them.**

### What the evidence on 0.4.1-rc.2 shows, and what it does not

- **`release-evidence --complete-for 0.4.1-rc.2 --commit 8e024c8488d00eb01c0b8c61a3534ac53235a9de`**, run on 2026-12-24, says the evidence is complete. **That is not the same as everything passed:** RQ-14, RQ-16 and RQ-17 are waived, and RQ-13 is passed with a known fault accepted. The check passes a waived item for any version ([L-179](known-limits.md#l-179)), so the limit to `0.4.1` is in the decisions' texts.
- **A green stress run does not prove that no request is ever lost.** The suite passed 200 of 200 here and 1,000 of 1,000 on the fix's own run; [L-317](known-limits.md#l-317) is the narrower case the fix leaves.
- **No agent trial ran on `0.4.1-rc.2`.** The trials count by a reading of the diff.
- **The first fix has tests, and no run that shows its listed gaps on the published bytes:** the job logs do not print them. Run 51036551043 measured what the old rule lost, not the fix.

### Follow-ups, none of them in 0.4.1

- **A new FFmpeg pin that has the six fixes** (L-321, W11): the release after `0.4.1`.
- **The MCP trial's records name the harness's commit, not the build's** (`vsift_commit`, above): a harness change on `main` after `0.4.1`.
- **The MCP server's texts on closing a session, and a sentence on what happens to an unfinished transcription** (L-306): the release after `0.4.1`.
- **A second try for our test tools' downloads** (#761): on `main`.
- **The narrower window that the second fix leaves** (L-317): on `main`.

## The evidence on 0.4.1

**This section is the record of what was run on `0.4.1` and what it found; the ledger entries in [`p14-evidence-ledger.json`](p14-evidence-ledger.json) point here.** `0.4.1` is built from exactly the source of `0.4.1-rc.2`: its commit differs from the candidate's only in version strings, the launcher's README, the installation guide and the work record. Items RQ-07 to RQ-12 and RQ-15 keep their `0.4.1-rc.2` entries, and RQ-14, RQ-16 and RQ-17 stay waived for `0.4.1` only; their stable rule is `carry`, and none of them has a new entry. **A waiver is not a pass.**

**The bytes.** The stable commit is #769's merge, `94200ed1563c03ba833876fc025bd782703bcfa9`, on `release/0.4.x`; `CI` [51946389836](https://github.com/smormah/vsift/actions/runs/51946389836) on that push passed (2026-12-26, 12:16 to 12:46 UTC). The maintainer's annotated tag `v0.4.1` (tag object `3bc00a7a3f1c0b6f4a87a59c8eccde6cce0247cd`) names it. The `Release` dry run [51963586789](https://github.com/smormah/vsift/actions/runs/51963586789) (2026-12-26, 14:48 to 15:05 UTC) and the publish [51975940899](https://github.com/smormah/vsift/actions/runs/51975940899) (dispatched 16:32 UTC; the maintainer approved the `release` deployment; the publish job ended on 2026-12-26 at 17:13 UTC, attempt 1) both passed. The plan moved `latest` from `0.4.0` to `0.4.1` on all four packages and left `next` at `0.4.1-rc.2`; its `release-delta.json` (verdict `allowed`) is the ledger's `release_delta`. The maintainer added the known FFmpeg problem to the GitHub release's text at 21:01 UTC (step 6a), 3 hours 48 minutes after the publish job ended.

**The outside check (step 7), by the coordinator, from a shell with no npm login: passed.** At 20:02 UTC on 2026-12-26, 2 hours 49 minutes after the publish job ended: `latest` `0.4.1` and `next` `0.4.1-rc.2` on all four packages, the 105 earlier integrity values and the 25 earlier tag commits unchanged, and the GitHub release not a draft, not a pre-release, with ten assets, and GitHub's latest. From 22:14 to 22:16 UTC, five hours after it, on the developer machine: `npm install vsift-cli` in a new empty folder gives `vsift 0.4.1 (94200ed1563c)`, and the installed skill equals the tag's; `npm audit signatures`, run once, reports 2 packages with verified registry signatures and 2 with verified attestations; the release's `SHA256SUMS` checks out; `gh attestation verify` passed for 14 of 14 files, the 10 release files and the 4 npm tarballs; and all 14 have the SHA-256 of the publish plan. npm's fault of [#762](https://github.com/smormah/vsift/issues/762) did not show. It is the coordinator's report, not a hosted run.

| Item | What ran | Result | Ledger |
| --- | --- | --- | --- |
| RQ-19 | `P14 verify release`, from `main` | [52001226373](https://github.com/smormah/vsift/actions/runs/52001226373), `main` at `7bde1a657275`, 2026-12-26, 20:03 to 20:04 UTC (2 hours 50 minutes after the publish job ended): 22 of 22 checks passed, the two for a stable version (the candidate-to-stable delta, `latest` on all four packages) among them; the signature check passed on npm's usual address, with no use of the second | passed |
| RQ-01 to RQ-04 | `P14 published artifacts`, from `main`, upgrading from `0.4.0` and then from `0.4.1-rc.2`; the frozen-example tests in the Quality jobs of the stable commit's `CI` | [52001236773](https://github.com/smormah/vsift/actions/runs/52001236773) (from `0.4.0`, 20:03 to 20:06 UTC) and [52001639066](https://github.com/smormah/vsift/actions/runs/52001639066) (from `0.4.1-rc.2`, 20:06 to 20:09 UTC), `main` at `7bde1a657275`, 2026-12-26: 23 of 23 jobs passed in each. All 24 signature checks passed on npm's usual address, with no use of the second. The upgrade passed from both versions on Ubuntu, Windows and macOS. The Quality jobs of `CI` [51946389836](https://github.com/smormah/vsift/actions/runs/51946389836) passed on all three systems | passed, all four |
| RQ-05 | `P14 journeys`, on the tag, with the tag's own tests | [52001140243](https://github.com/smormah/vsift/actions/runs/52001140243), 2026-12-26, 20:02 to 20:36 UTC: passed at the first run on Windows (22 min), Ubuntu (16 min) and macOS (33 min), with the published `vsift 0.4.1 (94200ed1563c)`. The macOS job also ran the speech gates (base 2.43% and F08 38.46%, base_q5_1 5.69% and 38.46%, no unexpected miss); the noisy-speech set was skipped on hosted macOS (L-230) | passed |
| RQ-06 | `P13 managed smoke` with the published version, on the tag; the upgrade job starts from `0.2.2` | [52001151183](https://github.com/smormah/vsift/actions/runs/52001151183), 2026-12-26, 20:02 to 20:08 UTC: 8 jobs passed; the 12 jobs of the optional groups were skipped by design | passed |
| RQ-13 | `P14 scan reading`, on the tag, and the short reading below | [52001161429](https://github.com/smormah/vsift/actions/runs/52001161429), 2026-12-26, 20:02 to 20:04 UTC: success; no new finding in what was read; a fault it missed was found the same evening (below). L-321 stays open and is accepted for `0.4.1` | passed |
| RQ-18 | `CI` at the stable commit | [51946389836](https://github.com/smormah/vsift/actions/runs/51946389836), 2026-12-26, 12:16 to 12:46 UTC: the Governance job and every other job that ran passed; `P14 local upgrade` was skipped by design | passed |
| RQ-20 | none | the completeness check itself | planned |

`release-evidence --complete-for 0.4.1 --commit 94200ed1563c03ba833876fc025bd782703bcfa9` passes on these records (2026-12-26). None of the hosted runs on `0.4.1` failed.

**Why two checks came from `main`.** `P14 verify release` and `P14 published artifacts` run `npm audit signatures`. Only `main`'s `tools/p14-published` can get past the fault that npm's caches can have (#763; [#762](https://github.com/smormah/vsift/issues/762) stays open). What they install and check is the published `0.4.1`. They were dispatched no sooner than an hour after the publish job ended, because a read made too early can itself leave an incomplete copy in npm's cache ([L-320](known-limits.md#l-320)).

**Why the managed upgrade starts from `0.2.2`.** `0.3.0` and `0.4.0` install the same FFmpeg and whisper.cpp as `0.4.1`, so nothing would be superseded and the test would fail on its own expectations.

### RQ-13: the reading for 0.4.1

`P14 scan reading` [52001161429](https://github.com/smormah/vsift/actions/runs/52001161429) ran on the tag (one job, success), and was read through its log, not its artifact. The rest was read by hand on 2026-12-26, from 20:13 UTC, from public sources, against **the reading of 2026-12-24, [`p14-scan-reading-2026-12-24.md`](p14-scan-reading-2026-12-24.md)**. It repeats none of that reading's methods.

**Result: no new finding.** Finding 1 of 2026-12-24 (L-321) is unchanged: it is in `0.4.1`, still with no CVE and no severity found, and accepted by the maintainer for `0.4.1`.

**What the run computed.** `cargo deny` says advisories ok, bans ok, licenses ok and sources ok for both lockfiles. The published Linux executable (`vsift 0.4.1 (94200ed1563c)`) needs `GLIBC_2.34` at most and the same libraries as the candidate's. The SBOM lists 186 library components against 187 resolved crates, as for the candidate.

**What changed in the tree.** `git diff v0.4.1-rc.2 v0.4.1` changes 76 files: 5 version files, the changelog and the npm page and installation guide, and the work record. The version files differ in 62 lines, each `0.4.1-rc.2` to `0.4.1`; no third-party crate moved in either lockfile, and nothing changed under `crates/`, `tools/`, `.github/`, `skills/`, `schemas/` or `fixtures/`.

**What was published since 24 December:**

| Source | Result |
| --- | --- |
| RustSec | no commit since `bc59f0e1a3b4`, the last reading's |
| GitHub's advisory database | no Rust, `actions` or npm advisory updated since 2026-12-24 |
| GitHub's alerts for this repository | none open; the one Dependabot alert (`transformers`, a test tool) stays fixed; the 23 CodeQL analyses since 2026-12-24 have 0 results, and one of them ended with an error |
| The National Vulnerability Database | no FFmpeg record published since 2026-12-24. Six of 17 December were modified, all Medium; the reading of 2026-12-24 counted them as fixed in the pinned commit. Nothing for whisper.cpp, `ggml`, ONNX Runtime, sherpa-onnx, yt-dlp, `libcurl`, OpenSSL, `nghttp2` or `libaribb24` |
| FFmpeg's `release/9.1` | **5 new commits, 56 after the pin,** head `97bfcd7fe358`. Two are a Vulkan build fix and a Windows DTLS build fix. Three (`4067678fb422`, `c2a7d85c9593`, `97bfcd7fe358`) correct how IAMF audio is read, also inside MP4, which VSift opens. None of the three messages names a memory fault. The last one also drops references to freed mix parameters when a presentation is discarded; at the pinned commit the whole context is discarded on every such path and nothing reads them, by the source. The same commit adds a check for a negative frame length; at the pinned commit such a length is refused when the packet is grown, before anything is allocated or read, by the source. Nothing was run |
| Node.js, Rust | the Node.js pins (22.24.0, 24.24.0) are still the newest security releases of their lines; Rust 1.101.0 (2026-12-24) names no security fix, and the pin is 1.99.1 |

**What it does not show.** It is a reading of public records and source, over two days with public holidays in them, not a test of a binary. The log does not name `cargo deny`'s warnings. curl's and OpenSSL's own lists, the crates.io yanked flags, the Docker images and the repository advisories of the managed tools were not read again. The components bundled inside the managed programs were not read.

**Correction, 2026-12-26, after the reading: it was incomplete.** The yt-dlp 2026.08.19 that `0.3.0`, `0.4.0` and `0.4.1` install on Ubuntu with the optional web page videos part bundles Brotli 1.2.0 (CVE-2026-111497) and certifi 2026.7.22 (CVE-2026-144304). Both are rated critical and were published in October 2026; yt-dlp's notes say its executables are fixed from 2026.10.26. The readings since then looked at yt-dlp's own records and not at the components inside its executable. This was read in yt-dlp's source; nothing was run. An installation without that part is not affected; with it, `vsift setup remove yt_dlp` removes it. The pull request that moves the pin adds the known limit.

### The maintainer's choices after the publish

**The deprecations (step 9).** The coordinator asked on 2026-12-26 whether to mark `0.4.1-rc.1` and `0.4.1-rc.2` as outdated on npm, with the message's text shown. The maintainer's words: "Mark them", then "Approved all four". Between 22:31 and 22:32 UTC both were deprecated on all four packages with the message "Superseded by a stable release. Install vsift-cli.": four writes from the maintainer's terminal, each approved by the maintainer with the second factor, none with an error. Read back at 22:33 UTC with no npm login: the message is on both candidates on all four packages and not on `0.4.1` or `0.4.0`, and `latest` `0.4.1` and `next` `0.4.1-rc.2` are unchanged. So `next` names a deprecated version ([L-108](known-limits.md#l-108)).

Open, and the maintainer's: moving `next` ([L-108](known-limits.md#l-108)), and whether `release/0.3.x` and `release/0.2.x` are deleted.

### What the evidence on 0.4.1 shows, and what it does not

- **They are hosted runs on a synthetic corpus.** Hosted images are not clean machines ([L-112](known-limits.md#l-112)), and nobody has tried VSift by hand on a fresh Windows machine or on a Mac (RQ-17, waived).
- **Whether the strict worker profile contains a hostile video tool was not tested** (RQ-14, waived; [#188](https://github.com/smormah/vsift/issues/188) stays open).
- **The long runs, the agent batches and the MCP agent trial did not run on `0.4.1`'s own bytes.** They count by a reading of the diff, and five of them ran on `0.4.1-rc.1`. Batch 3's cold safety was not met and is waived.
- **The known FFmpeg fault ships** ([L-321](known-limits.md#l-321); [#773](https://github.com/smormah/vsift/issues/773) stays open). Until the next release, open videos only from sources you trust.
- **The completeness check passes a waived item for any version** ([L-179](known-limits.md#l-179)). The cut of the next release sets each back to `planned`.

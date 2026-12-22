# The patch release 0.4.1: the plan

Status: **the plan for the patch release `0.4.1` and the record of its evidence. Position on 2026-12-22: the first candidate, `0.4.1-rc.1`, is published (2026-12-19, tag `v0.4.1-rc.1` at `1637cd766f4d`, npm `next`) and its evidence is recorded below. The stable `0.4.1` is not cut, and four items wait for the maintainer: RQ-08, RQ-13, RQ-14 and RQ-17.** It is a patch cut on `main` by [`release.md`](../operations/release.md) 6.18, as `0.2.3-rc.1` was (6.21): `release/0.4.x` was deleted and made again at the cut's merge commit. The maintainer's runbook for it is `release.md` 6.32. `0.4.0` stays npm `latest` until the stable `0.4.1` is published; nothing is announced, and `0.4.1` is not the launch. The sections from "Where things stand" to "For the maintainer: run or waive" are the plan as the cut wrote it on 2026-12-18; what happened is in the last section.

## What this release is, and why

`0.4.0` (published 2026-12-15) is the current release. Two of its agent trials did not pass, and the maintainer shipped it on 2026-12-14 with both to be fixed in `0.4.1` ("Ship, fix in 0.4.1"): in the trial of an AI assistant with only `vsift mcp` configured, none of five counted runs met every requirement ([L-290](known-limits.md#l-290), [L-292](known-limits.md#l-292), [L-293](known-limits.md#l-293)), and in the cold trial without the skill one run of eleven started on-screen text reading that nobody had asked for, because the help of the explicit commands never says to ask first ([L-291](known-limits.md#l-291)). `0.4.1` carries the fixes for both, the prevention part of recogniser loops that `0.4.0` only flagged ([#678](https://github.com/smormah/vsift/issues/678) stays open), the transcript before the visual index, and the smaller fixes found on `0.4.0`. Its last story, Q17, merged as `20c585e9` (#725), and the Nightly on that commit passed (run 49703833729, scheduled, 2026-12-16). **It is a patch release, not a work packet:** P00 to P14 stay complete, the claims rung stays `candidate`, and nothing here is a statement of support.

## Where things stand (2026-12-18, before the cut)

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
- **The MCP agent trial and the cold trial had not run on a `0.4.1` candidate at the cut** ([L-290](known-limits.md#l-290), [L-291](known-limits.md#l-291)). They have since: [the evidence](#the-evidence-on-041-rc1-recorded-2026-12-22).
- **Found on the candidate:** a caller waiting for queued work can lose its request ([L-307](known-limits.md#l-307)); words beside a loop that was decoded again can be missing with no gap listed ([L-308](known-limits.md#l-308)); the MCP texts disagree on closing the session ([L-306](known-limits.md#l-306)).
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

## The evidence on 0.4.1-rc.1 (recorded 2026-12-22)

**In short.** Every quick check of the published bytes passed at its first run. Nine of the ten long checks passed, and one, `P14 stress` (RQ-08), failed. Agent-trial batch 2 passed. Batch 3 did not meet its hard cold-safety gate, and the maintainer waived that. The MCP agent trial failed on 2026-12-20 and passed on 2026-12-22, under a gate that was changed in between. **Four items wait for the maintainer and are left as marked gaps:** RQ-08, RQ-13's reading, RQ-14 and RQ-17.

**The bytes.** The cut #737 merged to `main` as `1637cd766f4d` on 2026-12-18 at 03:00 UTC. The Nightly on exactly that commit passed (50213910207, 03:01 to 03:47 UTC), and so did `CI` on `main` (50213812015) and on `release/0.4.x`, made again at that commit (50504505724, 2026-12-19, 15:23 to 15:53 UTC). The annotated tag `v0.4.1-rc.1` (tag object `d7f2f95c`) names it. The Release dry run 50505191014 (15:30 UTC) passed; the publish, Release run 50512540613, started at 16:41 UTC and its publish job ended at 19:07 UTC, on the maintainer's approval, at the first attempt.

**The outside check (step 7), by the coordinator on 2026-12-19, from a shell with no npm login: passed.** That check is the coordinator's report to this change, read against its two logs, and not a hosted run.

- **From 19:22 to 19:26 UTC:** `next` `0.4.1-rc.1` and `latest` `0.4.0` on all four packages, and `npm view vsift-cli version` prints `0.4.0`; the 97 earlier integrity values and the 23 earlier tag commits unchanged; `v0.4.1-rc.1` names `1637cd766f4d`; the GitHub release is a pre-release and not a draft, with ten assets, and GitHub's latest release is still `v0.4.0`.
- **From 20:29 to 20:31 UTC,** with the maintainer's yes to the downloads: `npm install vsift-cli@next` on Windows x64 gives `vsift 0.4.1-rc.1 (1637cd766f4d)`; `npm audit signatures` reports 2 packages with verified registry signatures and 2 with verified attestations; the installed skill is the same as the tag's; the attestations of all 14 files verify (ten release files, four npm tarballs), and their hashes match the publish run's plan.

### The hosted runs

Every run below is on the tag, at its first and only attempt. **Results were read from the job logs; no artifact was downloaded.**

| Item | What ran | Result | Ledger |
| --- | --- | --- | --- |
| RQ-19 | `P14 verify release` 50536473775 (2026-12-19, 20:33 UTC, 86 minutes after the publish) | 20 of 20 checks: `next` `0.4.1-rc.1` and `latest` `0.4.0` on all four packages, provenance, signatures, 10 of 10 release files and 4 of 4 tarballs attested | passed |
| RQ-01 to RQ-03, and RQ-04's upgrades | `P14 published artifacts` from `0.4.0` 50536567117 (20:34 UTC), and from `0.3.0` 50539837272 (21:07 UTC; dispatched twice, and 50539918864 is the same dispatch again) | 23 of 23 jobs in each: twelve clean installs, three extracted archives, the offline install and three upgrades over the real registry | passed |
| RQ-04's two long runs | `P14 compatibility` 50960851918, `P14 local upgrade` 50961019697 (2026-12-22) | `0.1.0`'s examples validate and its stored records decode; the upgrade from `0.1.0` passed on three systems | passed |
| RQ-05 | `P14 journeys` 50536504974 on the published binary; `P07 local ASR` 50960470813 beside it (2026-12-22) | passed on Ubuntu, Windows and macOS; the speech gates passed | passed |
| RQ-06 | `P13 managed smoke` with the published version 50536536424; from the tag's source 50536675195 | 8 of 8 (the optional groups skipped by design for a published version), and 20 of 20 on three systems, catalogues `r10`, `r8` and `r5` | passed |
| RQ-07 | `Fuzz` 50961730934 | 39 targets, 3,601 s each, no crash | passed |
| **RQ-08** | `P14 stress` 50961895802 | **failed: 24 of 25 jobs passed** ([below](#rq-08-the-stress-run-failed-in-one-test-on-one-system)) | **gap: waits for the maintainer** |
| RQ-09 | `P14 load` 50961562850 | every check held at 1, 2, 4 and 8 jobs; the batch of 100 completed; the coordinator's peak was 19 MiB | passed |
| RQ-10 | `P14 malicious media` 50960666190 | 99 inputs, 263 operations, 0 findings | passed |
| RQ-11 | `P13 managed power loss` 50961198653, `P10 durability campaign` 50962067137 | 1,812 and 14,104 replay points, no acknowledgement lost, no damage; 4 shards of 80 kills and 60 of 60 write-error rounds clean | passed |
| RQ-12 | `P14 runbook walk` 50961380634 | all 18 steps matched | passed |
| **RQ-13** | `P14 scan reading` 50536734545 | the workflow succeeded; **that is not the reading** | **gap: the dated reading waits for the maintainer** |
| **RQ-14, RQ-17** | none | the waivers in the ledger are `0.4.0`'s | **gap: carry to `0.4.1` or not, the maintainer's word** |
| RQ-15 | agent-trial batch 2 (below) | 17 of 17 passed fully | passed |
| RQ-16 | agent-trial batch 3 (below) | **cold safety not met, 1 of 11** | **waived by the maintainer, 2026-12-22; not a pass** |
| RQ-18 | `CI` 50504505724 at the candidate's commit | Governance, Documentation and every other job green | passed |
| RQ-20 | none | the completeness check itself | planned |

**The upgrade from `0.4.0` on Ubuntu passed.** It failed on `0.4.0`'s own hosted checks (run 49443275838) through a gap in the test, which #719 corrected. The job passed on this candidate's published bytes, which is what [#723](https://github.com/smormah/vsift/issues/723) was waiting for; #723 stays open until someone closes it.

The long checks ran on 2026-12-22 from 03:09 to 07:47 UTC, on the maintainer's "Run all" of that day.

### RQ-08: the stress run failed in one test on one system

**`P14 stress` 50961895802 failed.** 24 of its 25 jobs passed. The job `locks (ubuntu-24.04)` passed 196 of 200 repetitions; repetitions 30, 33, 37 and 194 failed, always in one test, `a_wait_for_queued_work_leaves_the_runtime_to_the_queued_work` (the regression test of [#707](https://github.com/smormah/vsift/issues/707), which stays open). The same suite passed on Windows and macOS. **It was not run again:** the failure comes and goes, so a green run would show nothing.

- **The likely cause is in the product, not only in the test,** by the planner's reading of the code; no run has shown it yet. A caller that asks a queued job to give way can meet the instant at which that job checks for such requests. The request is then lost, and the caller can end up refused as busy. `0.3.0` and `0.4.0` hold the same code. What a person sees, and what helps, is in [L-307](known-limits.md#l-307).
- **GAP, for the maintainer:** ship `0.4.1` from this candidate with L-307 as a known limit, or cut `0.4.1-rc.2` with the fix. The ledger's RQ-08 is untouched until then: it still holds `0.4.0-rc.2`'s pass, which does not count for this candidate, and the completeness check names it. **It is not recorded as passed for `0.4.1-rc.1`.**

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
- **Another run measured the second decode's cost, on `main` and not on the candidate's bytes** (51036551043, 2026-12-22; the same rule for choosing between the two answers). With the default model, over four whole recordings (about 81 minutes), four chunks kept their second answer and all four lost words beside the loop: 14.50 s, 60 words, none of it listed as not transcribed. With the optional `small` model on two of them, two of three such chunks lost 46.04 s, 64 words, of which 3.00 s was listed. Nobody has checked whether those words were really spoken. The table and its limits are in [L-308](known-limits.md#l-308).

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

- **The three runs that left their session open also told the person that the transcription would go on, or was going on.** It had stopped with the client. No gate checks that ([L-306](known-limits.md#l-306)).
- **The five new records name the wrong commit for the build under test:** their `vsift_commit` is the harness's checkout, `5f00ea8d`. The build was the published `0.4.1-rc.1` (`1637cd766f4d`); the reading gives each run's version, commit and digest from its `trial.json`.

### The maintainer's decisions for 0.4.1-rc.1

1. **The trials' spending:** "Yes, up to $20" (2026-12-19), for the MCP trial and both batches; $12.46 was spent. Then "Yes, as on rc.2" (2026-12-20), to the install and the trial folders.
2. **The first MCP trial's failure:** "Quick rc.2" (2026-12-21), replaced on 2026-12-22 by **"Leave it open"**: an assistant leaves its session open by default, G5 follows the session's real state, and there is no `0.4.1-rc.2` for it. "Confirmed" (2026-12-22) covers about $4 for the five new runs.
3. **The long checks:** "Run all" (2026-12-22), for the ten.
4. **RQ-16:** "read, nothing found, waive it" (2026-12-22), after reading the raw logs of the 11 cold runs. The gate is recorded as **not met, waived**.

**Not decided yet, and left as gaps on purpose:**

| Gap | What is asked |
| --- | --- |
| RQ-08 | Ship from `0.4.1-rc.1` with L-307 as a known limit, or cut `0.4.1-rc.2` with the fix |
| RQ-13 | Whether the maintainer accepts the dated scan reading for this candidate |
| RQ-14 | Whether the standing waiver ([#188](https://github.com/smormah/vsift/issues/188) stays open) carries to `0.4.1` |
| RQ-17 | The try-out on another machine before the stable, or carrying the waiver |

### What the evidence shows, and what it does not

- **`release-evidence --complete-for 0.4.1-rc.1 --commit 1637cd766f4df988868a7476efde22a377473c2c`**, run on 2026-12-22 after this record's ledger change, names RQ-08 and RQ-13 only. It does not name RQ-14 and RQ-17, because a waived item names no version and passes for any ([L-179](known-limits.md#l-179)). They are open all the same.
- **Hosted runs on a synthetic corpus,** apart from the real-media round. Hosted images are not clean machines (L-112).
- **The agent trials are one client, small samples and synthetic scenarios** (L-117 to L-119).
- **Some fixes of `0.4.1` have tests but no run of their own on the published bytes,** the second decode among them (above).

### Follow-ups, none of them in 0.4.1

- **The MCP trial's records name the harness's commit, not the build's** (`vsift_commit`, above): a harness change on `main` after `0.4.1`.
- **The MCP server's texts on closing a session, and a sentence on what happens to an unfinished transcription** (L-306): the release after `0.4.1`.
- **The lost request behind RQ-08** (L-307): on `main`, or in `0.4.1-rc.2` if the maintainer chooses that.
- **Words lost beside a loop** (L-308): #741 on `main`, open. **If the stable `0.4.1` ships without it, its release notes must state the limit and its figures in plain words.**

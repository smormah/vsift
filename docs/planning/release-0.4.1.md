# The patch release 0.4.1: the plan

Status: **the plan for the patch release `0.4.1` and the record of its evidence. Position on 2026-12-22: the first candidate, `0.4.1-rc.1`, was published on 2026-12-19 (tag `v0.4.1-rc.1` at `1637cd766f4d`, npm `next`). Two faults were found after that, so the second candidate, `0.4.1-rc.2`, is being cut by the pull request "The release candidate 0.4.1-rc.2" into `release/0.4.x` ("The second candidate", near the end; `release.md` 6.33). It is not tagged or published, and no evidence is recorded for either candidate yet.** (Position on 2026-12-18: the first candidate was being cut by the pull request "The release candidate 0.4.1-rc.1" into `main`.) It is a patch cut on `main` by [`release.md`](../operations/release.md) 6.18, as `0.2.3-rc.1` was (6.21): `release/0.4.x` is deleted and made again at the cut's merge commit. The maintainer's runbook for it is `release.md` 6.32. `0.4.0` stays npm `latest` until the stable `0.4.1` is published; nothing is announced, and `0.4.1` is not the launch.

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
- **The MCP agent trial and the cold trial have not run on a `0.4.1` candidate** ([L-290](known-limits.md#l-290), [L-291](known-limits.md#l-291)).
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

**Why.** `0.4.1-rc.1` was tagged at `1637cd766f4d` and published under `next` on 2026-12-19. Two faults were found after that:

- **words lost beside a dropped repeat counted as transcribed** (story Q25). When a chunk's second decoding replaced a looping first answer, other words could go with the loop, and a search over their time could still say `complete`. This is a fault of `0.4.1-rc.1` itself;
- **a lost request for queued work's capacity** (story Q26, #751). A command that asked at the instant the queued work looked for requests was refused as `BUSY`. The fault has been there since `0.3.0`; `P14 stress` on `0.4.1-rc.1` led to it (run 50961895802 failed 4 of 200 repetitions of the `locks` suite on Ubuntu, each in the test of this wait; that fits the fault and does not prove it). With the fix, the same suite passed 1,000 of 1,000 repetitions there (run 51079443737, 2026-12-22, on the fix's code before it was moved onto the first fix).

**The maintainer decided on 2026-12-22: "Fix both in rc.2".** The stable `0.4.1` is built on this candidate, not on the first.

**What it holds:** `0.4.1-rc.1` plus #743 (the trial's fifth check, tooling and documents only), #750 (the first fix), #752 (the second fix) and the version bump. Nothing else of `main` is in it, #747's MCP texts included. [`release.md`](../operations/release.md) 6.33 has the scope check, the command lines, the runs and what carries.

**What it does not fix.** The first fix lists the lost time; it does not bring the words back ([L-305](known-limits.md#l-305) says what is left). After the second, a caller can still be refused as `BUSY` in the instant when queued work takes the capacity ([L-317](known-limits.md#l-317)).

**If you transcribed with `0.4.1-rc.1`, transcribe again:** its transcripts keep their gaps as they were, and nothing in them says so.

**The evidence (the planner's ruling of 2026-12-22).** On the tag `v0.4.1-rc.2` run again: RQ-01 to RQ-10, RQ-12, RQ-13, RQ-18, RQ-19 and RQ-11's `P10 durability campaign`, with `P07 local ASR` and the real-media campaign beside them. Carried from `0.4.1-rc.1`: RQ-04's `P14 local upgrade`, RQ-11's `P13 managed power loss`, the agent-trial batches (RQ-15, RQ-16, with the maintainer's waiver for batch 3's cold safety, which is not a pass) and the MCP agent trial, because nothing in install, removal, `crates/vsift-mcp`, the skill or the help changes in this candidate, and the batches' grader is the same. The five counted MCP runs ran on `0.4.1-rc.1` and were graded with #743's fifth check, which is the one in this candidate; none of the 35 counted trial runs showed a warning that the first fix rewords (6.33). RQ-08 is decided by this candidate's own stress run. No paid run is needed. RQ-14 and RQ-17 are still the maintainer's to carry or not.

**The dates for the stable in step 8 of the route (21 and 22 December) no longer hold.** The stable follows this candidate's round.

## The evidence on 0.4.1-rc.1

Not yet recorded. The records pull request into `release/0.4.x` adds this section after the runs of the route, from what each run computed and never earlier (6.32 step 9).

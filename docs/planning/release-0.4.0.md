# The minor release 0.4.0: the plan

Status: **the plan for the minor release `0.4.0` and the record of its evidence. Position on 2026-12-14: both candidates are published from `release/0.4.x` and their evidence is recorded ("The evidence on 0.4.0-rc.1" and "The evidence on 0.4.0-rc.2", at the end). `0.4.0-rc.2` (tag `v0.4.0-rc.2` at `01152186`, published 2026-12-12) is npm `next`, and `latest` stays `0.3.0`. Every hosted run on its tag passed at its first run, and the long runs carried from `0.4.0-rc.1` passed there. The MCP agent trial on it did not pass (Claude Code 0 of 5; Codex not measurable), and agent-trial batch 3 failed its cold-safety gate (1 of 11). The maintainer decided on 2026-12-14 to ship the stable `0.4.0` from `0.4.0-rc.2` all the same and fix both in `0.4.1` ("Ship 0.4.0, fix in 0.4.1"; "Ship, fix in 0.4.1"): RQ-16 is `waived` for `0.4.0` with the failure stated, and nothing public claims that an assistant uses `vsift mcp` well. RQ-13 is `passed`, and the maintainer accepted its reading on 2026-12-14 ("Accept it"). **Next, prepared on 2026-12-14 and not yet tagged or published: the stable commit `0.4.0`, cut from `0.4.0-rc.2`** by the pull request whose title starts "The stable release 0.4.0" into `release/0.4.x`, with the maintainer's steps in [`release-0.4.0-stable-steps.md`](release-0.4.0-stable-steps.md).** (Position on 2026-12-12: the first candidate, `0.4.0-rc.1`, was published on 2026-12-10 from `release/0.4.x` (npm `next`). The MCP agent trial on it found two faults, so the second candidate, `0.4.0-rc.2`, is being cut by the pull request "The release candidate 0.4.0-rc.2" into `release/0.4.x` ("The second candidate", at the end). It is not tagged or published, and no evidence is recorded for either candidate yet. Position on 2026-12-06: the first candidate was being cut by the pull request "The release candidate 0.4.0-rc.1" into `main`.) It is a normal cut by [`release.md`](../operations/release.md) 6.18, on a new release line, `release/0.4.x`; the maintainer's runbook for it is `release.md` 6.29. `0.3.0` stays npm `latest` until the stable `0.4.0` is published; nothing is announced.

## What this release is, and why

`0.3.0` (published 2026-12-02) is the current release. The maintainer's own trial of `0.3.0` on 2026-12-03 found what it lacked: speaker labels refused a whole recording, `setup configure-model` accepted a model speech recognition then refused, on-screen text read about one frame in 5 s, a search for part of an identifier found nothing, and an assistant could reach VSift only through a shell. The maintainer decided the same day that the next minor release carries the fixes, a reviewed larger speech model and a thin MCP server ([ADR 0039](../decisions/0039-a-thin-mcp-server.md)). Two additions followed: speaker labels and names over MCP (asked for on 2026-12-04; ADR 0039's amendment of 2026-12-05) and flagging recogniser loops (the maintainer's "Yes, add it" of 2026-12-05: flagging in `0.4.0`, prevention in `0.4.1`; [#678](https://github.com/smormah/vsift/issues/678)). Every story of `0.4.0` is merged; the last, Q6, is `bf16791d` (#679). Story Q8 (#683, `f31f0d2d`), planned for `0.4.1`, merged after it and is in `0.4.0` by the planner's decision of 2026-12-06: with no `--threads`, `ocr` and `clocks` work on a session root of one unit. Q7's #681 (decoding profile `r0-v2`) is for `0.4.1` and must not be in the candidate. **It is a minor release, not a work packet:** P00 to P14 stay complete, the claims rung stays `candidate`, and nothing here is a statement of support.

## Where things stand (2026-12-14, after both candidates' rounds)

| Version or branch | State |
| --- | --- |
| `0.3.0` | The current release: npm `latest` on all four packages and GitHub's latest release `v0.3.0` (the coordinator's outside check of 2026-12-12). |
| `0.4.0-rc.2` | npm `next` on all four packages since 2026-12-12; tag `v0.4.0-rc.2` at `01152186331c`, a GitHub pre-release with 10 assets. Its evidence is recorded below. **The stable `0.4.0` is cut from it** (the maintainer, 2026-12-14). |
| `0.4.0-rc.1` | Published 2026-12-10 (tag `v0.4.0-rc.1` at `8cb9fa948675`) and superseded by `0.4.0-rc.2`; it stays installable by its number and is deprecated at the stable, on the maintainer's confirmation (6.30). Its evidence is recorded below. |
| `0.3.0-rc.4` | npm `next` until 2026-12-10; deprecated since 2026-12-02 with `0.3.0-rc.1` to `0.3.0-rc.3`. |
| `release/0.4.x` | At `01152186331c` (#708) before the records, then at `4120c5f89cfc` (#716, the records of both candidates). The stable commit `0.4.0` goes on it next. |
| The stable `0.4.0` | **Prepared on 2026-12-14, not tagged or published:** the stable commit is the pull request whose title starts "The stable release 0.4.0" into `release/0.4.x` (after #716), compared with `v0.4.0-rc.2`, with the maintainer's steps in [`release-0.4.0-stable-steps.md`](release-0.4.0-stable-steps.md). Its publish moves `latest` from `0.3.0` to `0.4.0`; `next` stays `0.4.0-rc.2`. It is not the launch, which is planned on `0.4.1`. #704, #707, #711, #713 and #714 stay open for `0.4.1` or later. |
| `release/0.3.x` | At `4fed0a5b8d9b` (the stable `0.3.0`). **It stays** for hot fixes of `0.3.x` until `0.4.0` is stable. |
| `release/0.2.x` | At `709de47b4650` (`0.2.4`). Unchanged. |
| `main` | At `bd0400f2cae4` (#712) on 2026-12-14, with the version `0.4.0-rc.1`. The first `0.4.1` changes are there and not in `0.4.0`: #709 (#651's test stand-ins), #710 (#707, the wait for queued work off the async runtime) and #712 (the first of story Q14's `vsift mcp` fixes). |

(Where things stood on 2026-12-05, before the cut: `0.3.0` the current release, `0.3.0-rc.4` npm `next`, `release/0.4.x` not yet created and `main` at `f31f0d2d`.)

## What is in it

**Everything below is on `main` at the cut and in `0.4.0-rc.1`, and in no published version.** The `[0.4.0-rc.1]` section of the [changelog](../../CHANGELOG.md) has every change in detail. Against the tag `v0.3.0` the cut's base differs in 238 files: the thirteen pull requests merged to `main` since the records of `0.3.0` (`0dbd339c`), story Q8's #683 among them, the four test-only pull requests merged to `main` after the cut of `0.3.0-rc.1` that `release/0.3.x` did not take (#626, #635, #643, #656), and `0.3.0`'s records on `main` (#657); the other merges of that stretch were counterparts of fixes `0.3.0` already carries. The skill changed (four files under `skills/vsift/`), the fuzzing keeps its 39 targets, and one new dependency tree arrived: `rmcp` 3.12.1 and the sixteen crates it brings.

**What a person gets (what ships):**

| What | Pull requests | Decision and register |
| --- | --- | --- |
| **An MCP server, `vsift mcp`:** a subcommand that serves fourteen tools over standard input and output, each running one CLI command and answering its v1 JSON; the transcript read and searched while it is made; frames as images; network, device and verbatim paths refused; commands stopped cleanly when the client goes | #658 (the design), #662 (the server) | [ADR 0039](../decisions/0039-a-thin-mcp-server.md); `mcp-v1.md`; L-266 to L-269, L-272 |
| **Speaker labels and names over MCP:** `speakers` (at most 60 minutes a call) and `name_speaker`, with only a name the person gave; `search`'s `speaker` takes a label or a name | #675 | ADR 0039 amendment of 2026-12-05; [L-275](known-limits.md#l-275) ([#676](https://github.com/smormah/vsift/issues/676) stays open) |
| **Speaker labels on a whole recording:** `transcript speakers` labels a recording whose speech runs to its end, and every `MISSING_CAPABILITY` of it has a remediation | #660 | [ADR 0031](../decisions/0031-speaker-labels.md) note of 2026-12-03; L-262 |
| **Only reviewed models registered:** `setup configure-model` refuses a file that is not a reviewed model and keeps the earlier registration | #661 | ADR 0014 note; L-263 |
| **The larger speech model:** the reviewed `small` and `small_q5_1` profiles, `vsift setup --include larger-speech-model` (the `speech_small` group, 488 MB) on all three systems, catalogues Ubuntu `r10`, Windows `r8`, macOS `r5`; time limits that follow the model's pace; downloads given time in proportion to their size | #659 | [ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md) and [ADR 0032](../decisions/0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md) notes of 2026-12-03, ADR 0033 note; L-264, L-265, L-274 |
| **Search by part of a hyphenated identifier:** the third tier `part` (`ZX` finds `ZX-5`), in `search`, `ocr search` and `bundle search`; `transcript get`'s help on paging | #664 | [ADR 0018](../decisions/0018-visual-candidate-index-and-transcript-search.md) note of 2026-12-03; L-270 |
| **Recogniser loops flagged:** a read marks three or more consecutive copies and a segment looping on its own words as `repetition_suspected`, and changes no word | #679 | ADR 0017 note of 2026-12-05; [L-276](known-limits.md#l-276); [#678](https://github.com/smormah/vsift/issues/678) stays open for its prevention part |
| **On-screen text on a small session root:** `ocr` and `clocks` with no `--threads` use 2 threads, or the root's capacity when smaller, so a root of one unit no longer refuses them; readings are byte-identical; the 30% speed target was measured and missed, so read speed is unchanged | #683 | story Q8, planned for `0.4.1`, in `0.4.0` by the planner's decision of 2026-12-06; ADR 0030 note of 2026-12-05; [L-271](known-limits.md#l-271), [L-278](known-limits.md#l-278); no run beyond `P16 OCR runner` and `P13 managed smoke` on the tag |
| **The README:** it leads with what `handoff check` checks, adds the optional extras and `vsift mcp`, and says what's next | #669 | story Q5; the README marks the `0.4.0` features "0.4.0" |

**Testing, measurement, CI and records (nothing that ships changes, but part of the candidate's tree):** where on-screen text spends its time, measured, with the timing jobs of `P16 OCR runner` (#665, [L-271](known-limits.md#l-271)), and its `repeats` and 3-thread jobs (#683); the `speakers` mode of `P14 real media`, which this candidate's round runs (#663); the `cargo-deny` action 2.1.5 in the `Security` workflow (#647); the four test-only pull requests `release/0.3.x` did not take: the campaign script's tests reading a wrapped refusal (#626), the session-root rejection tests on a starved runner (#635), the tests that hold what a session does with a leftover artifact file (#643, [L-259](known-limits.md#l-259)) and the managed-install test asserting only what the progress contract promises (#656); and the records of `0.3.0` on `main` (#657).

**What the cut adds:** the version strings, this page, `release.md` 6.29, the changelog's `[0.4.0-rc.1]` section (with the two entries #663 and #647 lacked), the guide's version marker and generated reference pages, a `0.4.0` line in `SECURITY.md`, the ledger (seven items set to `planned`, below), the trial documents' record of the kept freeze, the register's date line, L-275's issue, L-276's review and three positions, Q8's text relabelled from `0.4.1` to `0.4.0` (the changelog, ADR 0030's note, `cli-v1.md`, L-271's note, L-278 and four rustdoc comments), and the work record. No code, dependency, workflow or skill change.

## What is not in it

- **Labelling speakers inside the transcription job** ([#676](https://github.com/smormah/vsift/issues/676) stays open), so a whole recording is labelled without a long MCP call: proposed for `0.4.1` ([L-275](known-limits.md#l-275)).
- **Speaker names suggested from on-screen text** ([#677](https://github.com/smormah/vsift/issues/677) stays open).
- **The cap on the text detector's input for wide frames** ([#667](https://github.com/smormah/vsift/issues/667) stays open): it changes what is read and needs a real 1080p check first.
- **Reading a frame's lines on parallel recognisers** ([#668](https://github.com/smormah/vsift/issues/668)): measured after the stories merged, on a test machine with six physical cores. The text read was identical, but the speed bar was not met, so the issue was closed as not planned on 2026-12-05. `0.4.0` changes nothing in the OCR runner ([L-271](known-limits.md#l-271)).
- **Preventing recogniser loops**, the `0.4.1` part of [#678](https://github.com/smormah/vsift/issues/678) (#678 stays open): `0.4.0` flags them only ([L-276](known-limits.md#l-276)).
- **The next steps the README names** ([#670](https://github.com/smormah/vsift/issues/670) to [#674](https://github.com/smormah/vsift/issues/674), each stays open): more of MCP, a smaller install, the managed yt-dlp on Windows and macOS, marking low-confidence transcription, and published accuracy figures.
- **The strict worker's adversarial evidence** ([#188](https://github.com/smormah/vsift/issues/188) stays open, RQ-14, [L-068](known-limits.md#l-068)): required for `1.0.0`, untouched by this release.
- **The README** is not changed by the cut. It already marks the `0.4.0` features "0.4.0" and says that `0.3.0` is what `npm install vsift-cli` gives; saying that `0.4.0` is published belongs to the stable release's records.

## What is known not fixed

- **The candidate's features are shown by tests and hosted runs on `main`, not on the published bytes:** `vsift mcp` by its contract tests on three systems in CI; the larger speech model by `P07 local ASR`, the `P14 real media` campaign and `P13 managed smoke` on `main` (run 47245208022, all three systems); the speakers fix by tests and by `P14 real media` in mode `speakers` on #663's branch (run 47217781366), not yet on this candidate's build; the repetition flags by tests and the recordings that found them.
- **No AI assistant has used `vsift mcp` in a trial** (ADR 0039 section 16). The README marks it as not yet used in an agent trial. **2026-12-14:** the MCP agent trial has now run, on both candidates, and did not pass ("The MCP agent trial", below); the maintainer decided to ship `0.4.0` without a claim and fix it in `0.4.1`.
- **The skill changed and no counted batch has run on it** ([L-242](known-limits.md#l-242)): the freeze it is bound to is Q2's development freeze, kept at this cut. **2026-12-14:** batch 2 ran on it on `0.4.0-rc.2` and passed, 17 of 17 (RQ-15).
- **Findings still open:** [#642](https://github.com/smormah/vsift/issues/642) (a leftover artifact file after a kill, [L-259](known-limits.md#l-259)), [#539](https://github.com/smormah/vsift/issues/539) (a chunk heard as another language), [#454](https://github.com/smormah/vsift/issues/454) (cold agents and citations) and [#651](https://github.com/smormah/vsift/issues/651) (a page-acquisition test that failed once).
- **Waiting for the maintainer, unchanged by this cut:** [#188](https://github.com/smormah/vsift/issues/188), and moving `next` ([L-108](known-limits.md#l-108)).

## The route: a normal cut, on a new release line

By `release.md` 6.18 (steps 1 to 3 and "The monthly round, or with a major change"). The exact steps are 6.29. In order:

**Note of 2026-12-07: the commit to tag has moved.** `release/0.4.x` was created at `89e8df02e03cebb828dd4e16d2ef6a9ae4938e25`, and then RUSTSEC-2026-0649 and RUSTSEC-2026-0650 were published against the locked serde_json 1.0.151. By the planner's ruling the tag waits for the fix: serde_json 1.0.157 goes into `main` by pull request and into `release/0.4.x` by a window fix, whose title starts "The window fix of 0.4.0-rc.1". **The commit to tag is that window fix's merge commit,** the new head of `release/0.4.x`, and a Nightly run on the branch at that head must pass first. The version stays `0.4.0-rc.1`, because nothing was tagged or published. Steps 1 and 2 below are read with that commit.

1. **The cut:** the coordinator merges this pull request to `main` and waits for the `CI result` of the merge commit; the Nightly runs on exactly that commit (scheduled, or dispatched on `main` while the merge commit is its head) and must pass.
2. **The new branch and the tag (the maintainer):** `release/0.4.x` is created at the merge commit; **`release/0.3.x` is not deleted** (it holds `0.3.0` and is where a hot fix of `0.3.x` would be made until `0.4.0` is stable, 6.18 "A hot fix"); so the `Release window` check, which guards the deletion of an old branch, is not needed for the cut. Then the annotated tag `v0.4.0-rc.1` on the merge commit.
3. **The dry run on the tag, then the publish on the maintainer's approval** of the `release` environment. The publish moves `next` from `0.3.0-rc.4` to `0.4.0-rc.1` on all four packages; `latest` stays `0.3.0` and GitHub's latest release stays `v0.3.0`.
4. **The quick checks of the published bytes,** no sooner than 15 minutes after the publish job ends (6.4): `P14 verify release` (RQ-19) **within seven days of the publish, the same day if possible** (it reads the Release run's `publish-plan` artifact, which is kept for seven days), `P14 journeys` (RQ-05), `P13 managed smoke` with the published version (RQ-06) and `P14 published artifacts` from `0.3.0` and then from `0.2.4` (RQ-01 to RQ-04).
5. **This release's own runs, on the tag:** `P13 managed smoke` from the tag's source (the three systems with the catalogues of the cut and the `ocr`, `speakers` and `speech_small` groups), `P16 speakers end to end`, `P16 OCR runner`, and the real-media round (`P14 real media` in mode `campaign`, then in mode `speakers` on RM06 and RM11).
6. **The long runs and the monthly round** (a minor release that carries a new command with its own dependency tree, a new speech model and install group, and a new status rule in the v1 contract is the case "with a major change"): `P07 local ASR`, `P14 malicious media`, `P14 scan reading` with the dated reading by hand, the full durability campaign (`P13 managed power loss`, `P10 durability campaign`), `P14 compatibility`, `P14 local upgrade`, `Fuzz` (`seconds=3600`), `P14 stress`, `P14 load` and `P14 runbook walk`; all on the tag, staggered, hosted. **Nothing runs on the maintainer's machine.** Which of the long runs run, and which are waived, is the maintainer's (below).
7. **Agent trials:** batches 2 and 3 on the published `0.4.0-rc.1`, and an MCP agent trial, each only on the maintainer's go, under the freeze kept at the cut.
8. **The records,** by a pull request to `release/0.4.x`, from what each run computed and never earlier; then the stable commit `0.4.0` on that branch, and after its publish the records change to `main` (with the README). Each is a later brief.

A failed run is a finding: an issue first, then a targeted fix by pull request into `release/0.4.x` with its counterpart to `main`, a new candidate `0.4.0-rc.2` and a rerun of only that workflow (6.18 step 4).

## The evidence reading at the cut

`release-evidence --complete-for 0.4.0-rc.1 --commit bf16791dfddd05ee574772c3f50a99333d7eff45` (run on 2026-12-05 in the cut's worktree before anything was written, and again after the ledger change below; again with `--commit f31f0d2d5cdc7f5ec435d18373cc68fedff2dcdf` after the rebase, on 2026-12-06, with the same seventeen items and the counts below; **a reading, not a gate: it fails until the runs are recorded**) first named **10 items**: RQ-01 to RQ-06, RQ-13, RQ-18 and RQ-19, `passed` for `0.3.0` with 50 to 239 files of their scopes changed since, and RQ-10, `passed` for `0.3.0-rc.4` with 123 files changed. That is what a whole minor release leaves, and the same ten as at the cut of `0.3.0-rc.1`; it named nothing unexpected. After the ledger change it names **17 of the 20**: those ten and the seven this cut sets to `planned`. It does not name RQ-14 and RQ-17 (standing waivers) or RQ-20 (the check itself).

**What the cut does to the ledger.** RQ-07, RQ-08, RQ-09, RQ-11, RQ-12, RQ-15 and RQ-16 were `waived` by the maintainer's decisions of 2026-11-27, 2026-11-29 and 2026-12-01, and each waiver's own text covers `0.3.0` and nothing later. A waived item names no version, so the check would have passed all seven for `0.4.0-rc.1` without anyone deciding ([L-179](known-limits.md#l-179)). As the cut of `0.3.0-rc.1` did, the cut sets each to `planned`, moves the decision and its reason into the item's `prior` as a record ("NOT COUNTED for 0.4.0-rc.1") and dates the item 2026-12-06. That carries out the maintainer's decisions; it does not rewrite them. RQ-14 and RQ-17 stay `waived`, as every cut left them, and are listed for the maintainer below.

For each item: what `0.4.0` changed in its scope (read from the item's scope in the ledger and the diff `v0.3.0` to `f31f0d2d`, not from a run); what the plan does (one of three things: **run on `0.4.0-rc.1`**, **run before the stable** or **carry**); who decides. Items that need a long run, the monthly round, the agent batches, RQ-14 and RQ-17 are **for the maintainer: run or waive**; this page proposes the runs of the route and decides none of them.

| Item | What 0.4.0 changed in its scope | What the plan does | Who decides |
| --- | --- | --- | --- |
| RQ-01 clean installs from the real registry | 130 files: the crates (the new `vsift-mcp` among them), the skill, the npm packages' version | **Run on `0.4.0-rc.1`:** `P14 published artifacts` from `0.3.0` (a quick check, 6.29 step 7) | Nobody: the coordinator dispatches. A failure is a finding for the maintainer. |
| RQ-02 archives and attestations | 130 files | **Run on `0.4.0-rc.1`:** the same dispatch | As RQ-01. |
| RQ-03 offline install | 125 files: the managed catalogues (`r10`, `r8`, `r5`) with the `speech_small` group | **Run on `0.4.0-rc.1`:** the same dispatch | As RQ-01. |
| RQ-04 upgrades, uninstall and compatibility | 154 files: a revision transcribed with a `small` profile, which `0.3.0` reads as damage ([L-264](known-limits.md#l-264)), and a registration `0.3.0` made that `0.4.0` refuses at use ([L-263](known-limits.md#l-263)) | **Run on `0.4.0-rc.1`:** the upgrades inside `P14 published artifacts`, from `0.3.0` and then from `0.2.4`. **`P14 compatibility` and `P14 local upgrade` are long runs: run on the tag before the stable, or waive.** | The maintainer: run or waive the two. |
| RQ-05 worker-host journeys | 130 files | **Run on `0.4.0-rc.1`:** `P14 journeys` on the published candidate | Nobody. |
| RQ-06 managed smoke | 125 files: **the `speech_small` group on three systems and the size-scaled download limits** | **Run on `0.4.0-rc.1`:** `P13 managed smoke` with `published_version=0.4.0-rc.1` (Ubuntu, the published binary), and from the tag's source (three systems, every group) | Nobody. |
| RQ-07 fuzzing (3,600 s a target) | 129 files; **no new target** (39, as at `v0.3.0`); one new search seed. No target reads `vsift mcp`'s tool arguments, which `rmcp` and `serde_json` parse against the tool schemas; the item's gap review is where that belongs. `planned` by this cut; the waiver for `0.3.0` is in `prior`. | **For the maintainer: run or waive.** Proposed: `Fuzz` with `seconds=3600` on the tag before the stable. | The maintainer. |
| RQ-08 stress | 123 files (the crates). `planned` by this cut. | **For the maintainer: run or waive.** Proposed: `P14 stress` on the tag before the stable. | The maintainer. |
| RQ-09 load | 123 files. `planned` by this cut. | **For the maintainer: run or waive.** Proposed: `P14 load` on the tag before the stable (hosted; never on the maintainer's machine). | The maintainer. |
| RQ-10 malicious media | 123 files since `0.3.0-rc.4` | **Run on `0.4.0-rc.1`:** `P14 malicious media` on the tag (part of the monthly round) | Nobody for the run; a finding is the maintainer's. |
| RQ-11 durability | 123 files: the `speech_small` group's install, removal and rollback. `planned` by this cut. | **For the maintainer: run or waive.** Proposed: `P13 managed power loss` and `P10 durability campaign` on the tag before the stable (the monthly round's full durability campaign). | The maintainer. |
| RQ-12 runbook walk | 123 files; `worker-host.md` unchanged. `planned` by this cut. | **For the maintainer: run or waive.** Proposed: `P14 runbook walk` on the tag before the stable. | The maintainer. |
| RQ-13 scan reading | 239 files: the cycle's dependency changes (`rmcp` 3.12.1 and its sixteen crates, whisper.cpp's `small` model and the catalogues `r10`, `r8`, `r5`, the `cargo-deny` action) | **Run on `0.4.0-rc.1`:** `P14 scan reading` on the tag, and the dated reading by hand against the reading of `0.3.0` | The maintainer accepts the reading. |
| RQ-15 agent-trial batch 2 | 129 files: **the skill changed** (`vsift mcp` as a command it never runs; the larger model's timing). `planned` by this cut; the waiver for `0.3.0` is in `prior`. | **For the maintainer: run or waive.** Proposed: batch 2 on the published `0.4.0-rc.1`. | The maintainer (each batch starts on their go and spends their capped keys). |
| RQ-16 agent-trial batch 3 | 125 files: the help changed (`vsift mcp`, `transcript get`'s paging, `setup configure-model`'s refusal). `planned` by this cut. | **For the maintainer: run or waive.** Proposed: batch 3 on the published `0.4.0-rc.1`, with `-AllowGraderChange` as before. | The maintainer. |
| RQ-18 claims and documents | 50 files: the README, the guide, the register, the changelog, `docs/agents/mcp.md` | **Run on `0.4.0-rc.1`:** the Governance job of `CI` at the candidate's merge commit | Nobody. |
| RQ-19 verify release | 130 files; it reads the publish | **Run on `0.4.0-rc.1`:** `P14 verify release` **within seven days of the publish** (the `publish-plan` artifact's retention), the same day if possible | Nobody; a late run is the coordinator's to avoid. |

**Standing waivers the check does not name, for the maintainer:**

| Item | State | Who decides |
| --- | --- | --- |
| RQ-14 the strict worker's adversarial evidence | The standing waiver ([#188](https://github.com/smormah/vsift/issues/188), required for `1.0.0`), last carried to `0.3.0` on 2026-11-29. `0.4.0` makes no claim that the strict worker profile contains a hostile decoder or provider. | The maintainer: carry to `0.4.0` or not. |
| RQ-17 the try-outs (Smart App Control, a clean machine, a Mac) | The standing waiver, last carried to `0.3.0` on 2026-11-29; no try-out is recorded in the ledger since. | The maintainer: the try-out on LOKI before the stable, or carry the waiver. |

## This release's own evidence: what the candidate's round must include

These are not new ledger items. They are the runs that show what `0.4.0` adds, on this candidate's tag or its published bytes, and they go into the records with the items above.

| What | The run | Where it runs, and what to look for |
| --- | --- | --- |
| **The real-media round, campaign** | `P14 real media`, `mode: campaign`, every approved item of the public set (`items` empty), `model_profiles: base` | On the tag (it builds the tag's source), hosted Ubuntu. Its report lists, per item, the stretches flagged `repetition_suspected` (Q6). Advisory as before, and the record compares the flags with what the run on `0.3.0` of 2026-12-05 found on RM05 and RM03 ([L-276](known-limits.md#l-276)). |
| **The real-media round, the speaker cases** | `P14 real media`, `mode: speakers`, `items: "RM06 RM11"`; `control_version: 0.3.0` optional | On the tag. The planner's ruling of 2026-12-03: the candidate's round includes Q1's two speaker cases. Every row of the build under test must exit 0 with at least one label; a failure is a release blocker for #660's fix. The control shows `MISSING_CAPABILITY` on `0.3.0`. |
| **Managed installs with the catalogues of the cut** | `P13 managed smoke` from the tag's source, and with `published_version=0.4.0-rc.1` | Ubuntu `ubuntu-24.04-x86_64-2026-12-03-r10`, Windows `windows-x86_64-2026-12-03-r8`, macOS `macos-arm64-2026-12-03-r5` (read from `crates/vsift-infrastructure/src/managed_catalogue.rs` at `bf16791d`, unchanged at `f31f0d2d`); the `ocr`, `speakers` and `speech_small` ("larger speech model") jobs on all three systems. |
| **`vsift mcp`'s start bound** (ADR 0039, the planner's condition 3) | `start_transcription_answers_while_its_runner_is_still_alive` and `start_transcription_in_the_default_mode_answers_within_the_bound` in `crates/vsift-cli/tests/mcp_cli_contract.rs` | **In `CI`**, the `Quality` jobs on `ubuntu-latest`, `windows-latest` and `macos-latest`. Latest green: `CI` run 47552638503 on `bf16791d` (push, 2026-12-05), both tests `ok` on all three systems (read from the run's log). The `CI` run of the cut's merge commit is the candidate's. |
| **The speaker and OCR engines end to end** | `P16 speakers end to end`, `P16 OCR runner` | On the tag. |
| **The scan reading** | `P14 scan reading`, then the dated reading by hand | On the tag (RQ-13, above). |
| **The second verification** | `P14 verify release` | Within seven days of the publish (RQ-19, above). |

## For the maintainer: run or waive

These are not decided by this page or the cut. Each needs the maintainer's word before the stable `0.4.0`. **All are decided** (each item's date below; the words are in "The maintainer's decisions" of the two evidence sections):

- **an MCP agent trial** (ADR 0039 section 16: an assistant with only the server configured opens a long recording, starts the transcription, reads and cites from it while it runs, looks at the frames it cites, passes `handoff_check` and closes its session) before any public claim about `vsift mcp` beyond "it exists"; **decided 2026-12-06 (run it on rc.1), and on 2026-12-14, after it failed on rc.2: ship `0.4.0` with no such claim and fix it in `0.4.1`**;
- **agent-trial batches 2 and 3** (RQ-15, RQ-16): the skill changed in `0.4.0`; **decided 2026-12-06 (run both) and 2026-12-14 (run on rc.2; then, after batch 3 failed, ship and fix in `0.4.1`)**;
- RQ-04's `P14 compatibility` and `P14 local upgrade`; **decided 2026-12-06: run on rc.1**;
- the monthly round's long runs: RQ-07 (`Fuzz`, 3,600 s), RQ-08 (`P14 stress`), RQ-09 (`P14 load`), RQ-11 (`P13 managed power loss`, `P10 durability campaign`), RQ-12 (`P14 runbook walk`); **decided 2026-12-06: run on rc.1**;
- RQ-14: carry the standing waiver to `0.4.0`, or not; **decided 2026-12-07: carry**;
- RQ-17: the LOKI try-out before the stable, or carry the waiver; **decided 2026-12-07: carry**.

## The second candidate (cut 2026-12-12)

**Why.** `0.4.0-rc.1` was published on 2026-12-10 from `release/0.4.x` (tag `v0.4.0-rc.1` at `8cb9fa94`, the merge of the window fix #690; Release run 48161216997; `P14 verify release` 48462806035 passed). The MCP agent trial on it (story Q10) found two faults in `vsift mcp`: `handoff_check` refused every draft (#703), and an assistant that read before the transcript's first part was published stopped there (#704). **The maintainer decided on 2026-12-10: "Yes, rc.2 first"**: a second candidate carries the two fixes, the MCP agent trial runs again on it, and the stable `0.4.0` waits for that trial. The public launch stays on `0.4.1`. Q11 made the fixes (#706 into `release/0.4.x`, `b5f5d43f`; #705 its counterpart on `main`, `061b6a36`). Q11's nightly dispatch found a third fault, which has existed since `0.3.0` (#707, [L-286](known-limits.md#l-286)). **On 2026-12-11 the maintainer decided "Yes, fix in 0.4.1"**, so this candidate does not carry #707's fix, and the nightly skips its test until then. #703, #704 and #707 stay open.

**What it is.** **`0.4.0-rc.2` is `0.4.0-rc.1` plus exactly these four pull requests and the bump:**
- **#696** (C15, `0ea5bb2b`): the journeys driver stages the base models under either `stage_models` signature, and the P16 speakers evaluation re-pins WeSpeaker and ERes2Net. Test tools only.
- **#700** (C16, `0411f70a`): a reviewed transfer keeps its stall limit in a field present in every build, so the crates lane's clippy passes. No change in behaviour.
- **#701** (C16, `84894027`): P07's seam check uses words no other utterance of the clip says. Test only.
- **#706** (Q11, `b5f5d43f`): #703 and #704, and the nightly's skip for #707 (L-286).
- **The bump:** the version text, runbook 6.30, this section and the pages that name the candidate.

The production code that differs from `v0.4.0-rc.1` is exactly the eight files the planner read on 2026-12-11: `crates/vsift-mcp/src/tools.rs` and `server.rs` (`handoff_check`'s report framing, the tool descriptions and the instructions), `crates/vsift-contract/src/transcript.rs` (the running and queued remediation texts), `crates/vsift-application/src/job.rs`, `job/prepare.rs` and `lib.rs` (`planned_streams`, which the runner's loop now uses, with no change to what it runs), `crates/vsift/src/jobs.rs` (`job status` lists streams not begun as `not_started`) and `crates/vsift-infrastructure/src/publisher_artifact_transfer.rs` (the stall-limit field, with no change in behaviour), plus the version text. **No store, session or revision format, worker or admission code, install, upgrade or managed-catalogue code, media or FFmpeg code, ASR, speaker or OCR code, skill, fuzz target or seed, dependency, or `worker-host.md` differs** (`release.md` 6.30 has the diff count and the check). The cut is a pull request into `release/0.4.x`; `main` stays at `0.4.0-rc.1`.

**The runs it gets** (each once, on the tag `v0.4.0-rc.2`, no sooner than 15 minutes after the publish job ends; `release.md` 6.30 has the command lines):

| Run | Item |
| --- | --- |
| `P14 published artifacts`, `from_version` `0.3.0`, then `0.2.4` | RQ-01 to RQ-03, and RQ-04's upgrades |
| `P14 journeys` with the tag's own tests (`tests_from` `auto`) | RQ-05: the first tag that carries #696's and #701's test fixes |
| `P13 managed smoke`, published `0.4.0-rc.2`, then from the tag's source | RQ-06 and the catalogue row: the transfer code it reaches was touched |
| `P14 scan reading`, then a short dated reading against rc.1's | RQ-13: a new High or critical finding on a supported path stops the release and goes to the planner |
| `P16 speakers end to end` | the first tag with #696's re-pin |
| `P14 verify release`, within seven days of the publish | RQ-19 |
| `CI` at the cut's merge commit, the Governance job and the two `vsift mcp` start-bound tests included | RQ-18 and the start bound |

**What carries over from `0.4.0-rc.1`: the planner's ruling of 2026-12-11.** The maintainer left the ruling to the planner on 2026-12-10 ("the planner rules which rc.1 evidence carries over once the merged diff is known"). It rests on the scope above: this candidate's production changes are a read-only status listing, two remediation texts, `vsift mcp`'s draft framing and descriptions, and two refactors with no change in behaviour (the runner's stream list and the reviewed transfer's field). None of them touches a store, session, revision, worker, admission, install, upgrade, media, ASR, speaker, OCR, fuzz or dependency path. These runs on `0.4.0-rc.1` carry to `0.4.0-rc.2`, with no new run:

| Item | The run on `0.4.0-rc.1` | Why it carries |
| --- | --- | --- |
| RQ-04 `P14 compatibility` | 48572940318 | No store, session or revision format changed. The job-data change is additive: `not_started` was already a published state. |
| RQ-04 `P14 local upgrade` | 48573332287 | No install or upgrade code changed. |
| RQ-07 `Fuzz`, 3,600 s | 48575019142 | No target, seed or parser it reaches changed. `vsift mcp`'s tool arguments still parse against unchanged input schemas. |
| RQ-08 `P14 stress` | 48588849306 | No lock, store or worker code changed. |
| RQ-09 `P14 load` | 48654333866 | As RQ-08. |
| RQ-11 `P13 managed power loss` | 48631895482 | No install, removal or rollback path changed. The transfer refactor keeps the same stall limit in every build. |
| RQ-11 `P10 durability campaign` | 48633177451 | No store write path changed. |
| RQ-12 `P14 runbook walk` | 48658079018 | `worker-host.md` and the worker are unchanged. |
| RQ-10 `P14 malicious media` | 48550031860 | No media or FFmpeg code and no catalogue changed. |
| `P07 local ASR` | 48549977507 | No ASR code changed. |
| `P16 OCR runner` | 48464773736 | No OCR code changed. |
| The real-media campaign (advisory) | 48549868495 | No ASR or media code changed. The listening items from it stay open. |
| The real-media speaker cases (RM06, RM11) | 48549923592 | No speaker code changed. |

**Not part of the cut:**
- **The MCP agent trial runs on the published `0.4.0-rc.2`.** Q10 runs it with a new freeze, a new pilot, then the counted runs. The maintainer's go of 2026-12-10 stands.
- **Agent-trial batches 2 and 3** (RQ-15, RQ-16) never ran on `0.4.0-rc.1`. They move to the published `0.4.0-rc.2`, each on the maintainer's explicit go. The batch freeze is `0.4.0-rc.1`'s, unchanged ([`trials.md`](../agents/trials.md), "The freeze of `0.4.0-rc.2`").
- **RQ-14 and RQ-17:** carried to `0.4.0` by the maintainer's decision of 2026-12-07 ("Yes, carry both"), made before this cut. (Corrected 2026-12-14: this line said the decisions were still to be made; see "The evidence on 0.4.0-rc.1", below.)

**The ledger does not change at this cut.** No run on `0.4.0-rc.1` or `0.4.0-rc.2` is recorded as evidence here. The records pull request after this candidate's runs records both candidates' runs, the carried ones with this ruling as their reason. RQ-14 and RQ-17 keep their standing waivers. `release-evidence --complete-for 0.4.0-rc.2 --commit b5f5d43f572aef3da7d8a451056819647868cb86` (the branch's head before the cut; run on 2026-12-12; a reading, not a gate) names the same **17 of the 20 items** as at the cut of `0.4.0-rc.1`. RQ-01 to RQ-06, RQ-13, RQ-18 and RQ-19 are `passed` for `0.3.0`, with 54 to 260 files of their scopes changed since. RQ-10 is `passed` for `0.3.0-rc.4`, with 131 files changed. RQ-07, RQ-08, RQ-09, RQ-11, RQ-12, RQ-15 and RQ-16 are `planned`.

## The evidence on 0.4.0-rc.1 (recorded 2026-12-14)

**This section and the next are the record of what was run on the two candidates and what it found; the ledger entries in [`p14-evidence-ledger.json`](p14-evidence-ledger.json) point here.** `0.4.0-rc.1` is not the stable: its quick checks are kept in each item's `prior` as the record of `0.4.0-rc.1`, and its long runs count for `0.4.0-rc.2` by the planner's carry-over ruling of 2026-12-11 ("The second candidate", above). The change that records both rounds is one pull request to `release/0.4.x` and touches the work record only (6.8): no code, version string, dependency, workflow, skill, freeze or grader. Every result below was read from the run itself on 2026-12-14.

**The bytes.** The window fix #690 (serde_json 1.0.157) merged into `release/0.4.x` as `8cb9fa948675` on 2026-12-08. `CI` 47958101908 (the push, 00:55 to 01:21 UTC) passed, with both `vsift mcp` start-bound tests `ok` on Ubuntu, macOS and Windows, and so did the nightly dispatched on the branch at that commit, 47958143913 (00:55 to 01:22 UTC); the nightly on the branch's first head, `89e8df02`, 47944665886, had passed on 2026-12-07. The maintainer's annotated tag `v0.4.0-rc.1` (tag object `d0c591b6`) names `8cb9fa94`. Release dry run 48031472870 (2026-12-08, 09:38 UTC) passed; the publish, Release run 48161216997, started 2026-12-08 at 21:05 UTC and its publish job ended on the maintainer's approval at 02:50 UTC on 2026-12-10. **The coordinator's outside checks (6.29 step 7, 2026-12-10, 03:05 to 03:11 UTC)** passed: `next` `0.4.0-rc.1` and `latest` `0.3.0` on all four packages, every earlier integrity value unchanged, registry signatures and attestations verified, `vsift 0.4.0-rc.1 (8cb9fa948675)`, a GitHub pre-release with 10 assets while GitHub's latest release stayed `v0.3.0`, and the installed skill equal to the tag's.

| Item | What ran on `v0.4.0-rc.1` (hosted, 2026-12-10 unless said) | Result | Counted for |
| --- | --- | --- | --- |
| RQ-19 | `P14 verify release` 48462806035, 24 minutes after the publish job ended | passed | the record of rc.1 |
| RQ-01 to RQ-04 (the upgrades) | `P14 published artifacts` from `0.3.0` 48462930433 and from `0.2.4` 48464060993 | 23 of 23 jobs green in each | the record of rc.1 |
| RQ-05 | `P14 journeys` 48462845557; #696's pull-request run 48553168719; the re-run 48659410226 | failed twice on test tools (#693, #697), then passed on all three systems (below) | the record of rc.1 |
| RQ-06 | `P13 managed smoke` with `published_version=0.4.0-rc.1` 48462885244, and from the tag's source 48464695498 | passed | the record of rc.1 |
| RQ-04 (the two long runs) | `P14 compatibility` 48572940318; `P14 local upgrade` 48573332287 | passed | `0.4.0-rc.2`, carried |
| RQ-07 | `Fuzz`, `seconds=3600`, 48575019142 (39 targets, 40 jobs) | passed | `0.4.0-rc.2`, carried |
| RQ-08 | `P14 stress` 48588849306 | passed | `0.4.0-rc.2`, carried |
| RQ-09 | `P14 load` 48654333866 (hosted) | passed | `0.4.0-rc.2`, carried |
| RQ-10 | `P14 malicious media` 48550031860 | passed | `0.4.0-rc.2`, carried |
| RQ-11 | `P13 managed power loss` 48631895482; `P10 durability campaign` 48633177451 | passed | `0.4.0-rc.2`, carried |
| RQ-12 | `P14 runbook walk` 48658079018 | passed | `0.4.0-rc.2`, carried |
| RQ-13 | `P14 scan reading` 48550086897 | passed; read with rc.2's in the dated reading of 2026-12-14 | the record of rc.1 |
| RQ-18 | `CI` 47958101908 at the candidate's commit (2026-12-08) | passed | the record of rc.1 |
| the new parts | `P16 speakers end to end` 48464734495; `P16 OCR runner` 48464773736; `P07 local ASR` 48549977507 | speakers failed on its pin (#694; re-run 48553252723 at `8e877548` passed); OCR and P07 passed | not evidence items; OCR and P07 carried |
| the real-media round | `P14 real media`, `campaign` 48549868495 (advisory); `speakers` on RM06 and RM11 48549923592 | the campaign ended red, as its advisory design allows (below); the speaker cases passed | not evidence items; carried |

The long runs ran one at a time from 14:51 to 22:07 UTC on 2026-12-10, on the maintainer's decision of 2026-12-06 (below). Agent-trial batches 2 and 3 did not run on `0.4.0-rc.1`; they ran on `0.4.0-rc.2`.

### RQ-05: two test-tool failures, then the re-run

- **48462845557 (03:14 to 03:29 UTC), a record and not evidence.** Windows and macOS failed at "Stage the tools": the driver called `stage_models()` without the argument #659 added, so no VSift binary ran. #693 was filed before any re-run (rule 14); C15 fixed the driver in #696 (`release/0.4.x`, `0ea5bb2b`) and #695 (`main`).
- **48553168719 (13:09 to 13:56 UTC), #696's pull-request run** with 0.4.0-rc.1 and the tag's tests: Windows and Ubuntu passed; macOS failed `p07_local_asr_multi_chunk_seam`, a test expectation: with whisper.cpp 1.9.6, F04's "queued" is written "queue", the same token as F02's word. #697; C16 fixed the check's words in #701 (`release/0.4.x`, `84894027`) and #698 (`main`).
- **48659410226 (22:10 to 22:55 UTC), the one re-run:** dispatched from `release/0.4.x` at `84894027` with version `0.4.0-rc.1` and `tests_from` `workflow-ref`: **passed on Windows, Ubuntu and macOS.** RQ-05 was met for `0.4.0-rc.1`. #693 and #697 stay open for the planner; `0.4.0-rc.2` is the first tag that carries both fixes, and its own journeys passed with the tag's tests (next section).

### `P16 speakers end to end`: the pin (#694)

48464734495 failed in 34 s: WeSpeaker's model was re-uploaded upstream on 2026-12-07, so its size and digest no longer matched the pin. #694 was filed; #696 re-pins WeSpeaker and ERes2Net. The re-run 48553252723 at `8e877548` (#696's head) passed. It is a size-and-digest check only: the two models first load at the next full evaluation. `0.4.0-rc.2`'s own run passed (next section).

### The real-media round (advisory)

The campaign 48549868495 (`model_profiles: base`, every approved item) ended red, as the advisory design allows: a finding becomes an issue only after a person listens (decided 2026-10-18), so rule 14 does not apply and nothing was re-run. **Passed:** RM01, RM04, RM06, RM07, RM10. **Failed, known:** RM03's seams at 761 to 766 s and 825 to 830 s (in every RM03 run since October); RM09's language stretches (L-188, #474, #539); RM05's seams, on the noisy rally recording with the loops of #678, where this candidate flags loops (Q6) but has no prevention. **New, for listening:** RM09 about 922.1 to 925.8 s (8 words, near but not #485's stretch) and RM11 about 1092.3 to 1100.3 s (8 words, in the shifted plan only). The speaker cases (48549923592) gave labels on RM06 and RM11. No item depends on this round.

### The maintainer's decisions for 0.4.0-rc.1

All in the planner's session unless said; the words as given, times in UTC.

1. **Agent-trial batches 2 and 3:** "Yes, run both" (2026-12-06, 12:06), to "Run agent-trial batches 2 and 3 on the published 0.4.0-rc.1?". Neither ran there; both moved to the published `0.4.0-rc.2` at its cut, and ran on the maintainer's later go (next section).
2. **The MCP agent trial:** "Run it on rc.1" (2026-12-06, 12:14), to "Should the MCP agent trial wait for 0.4.1?"; and on 2026-12-10 "Yes, run it" to the trial's terms (per client one pilot, five counted runs and up to two reserve runs; pass is 4 of 5 with no G4 failure). The trial was held after its pilots (#703); see "The MCP agent trial", below.
3. **The long runs** (RQ-07, RQ-08, RQ-09, RQ-11, RQ-12): "Run them on rc.1" (2026-12-06, 12:23), to "Should the long runs skip 0.4.0 and run on the 0.4.1 candidate?"; they ran hosted, one at a time, and all passed. Following the maintainer's decisions of 6 Dec, the planner stated that the stable waits for the long runs and the MCP trial; that is the planner's consequence, not the maintainer's words.
4. **RQ-04's `P14 compatibility` and `P14 local upgrade`:** "Yes, run them" (2026-12-06, 12:06, in the coordinator's chat), to "Shall I have RQ-04's compatibility and upgrade tests run on rc.1, as the planner recommends, or waive them for 0.4.0?". Both passed.
5. **RQ-14 and RQ-17:** "Yes, carry both" (2026-12-07, 00:25), to "Carry the standing waivers for RQ-14 and RQ-17 into 0.4.0?". Both standing waivers carry to `0.4.0` (the ledger keeps the earlier waiver texts in `prior`, L-179); RQ-14 is still required for `1.0.0`. **This decides the two items the second candidate's section listed as "still to be made".**
6. **The second candidate:** "Yes, rc.2 first" (2026-12-10); and #707, "Yes, fix in 0.4.1" (2026-12-11). Both are recorded in "The second candidate", above.

## The evidence on 0.4.0-rc.2 (recorded 2026-12-14)

**The bytes.** The cut #708 merged into `release/0.4.x` as `01152186331c` on 2026-12-12 at 11:02 UTC, after one re-run of its Ubuntu Quality job under #651 (the planner's ruling; #708's `CI` 48929161690 passed at attempt 2). `CI` 48966371576 (the push, 11:02 to 11:30 UTC) passed, with both `vsift mcp` start-bound tests `ok` on all three systems, and so did the nightly at that commit, 48966374622 (11:02 to 11:25 UTC). The maintainer's annotated tag `v0.4.0-rc.2` (tag object `a5293874`) names `01152186`. Release dry run 48980476895 (13:34 UTC) passed; the publish, Release run 48986253572, started at 14:35 UTC and its publish job ended at 15:41 UTC on the maintainer's approval. **The coordinator's outside checks (6.30 step 7, 15:56 to 16:00 UTC)** passed: `next` `0.4.0-rc.2` and `latest` `0.3.0` on all four packages, every earlier integrity value unchanged, the 20 earlier tags unchanged, registry signatures verified and 14 attestations verified with none unverified, `vsift 0.4.0-rc.2 (01152186331c)`, a GitHub pre-release with 10 assets while GitHub's latest release stayed `v0.3.0`, and the installed skill equal to the tag's.

**Every run the cut's ruling names ran once on the tag, no sooner than 15 minutes after the publish job ended, and passed at its first run:**

| Item | What ran on `v0.4.0-rc.2` (hosted, 2026-12-12) | Result | Ledger |
| --- | --- | --- | --- |
| RQ-19 | `P14 verify release` 48994447605 (15:56 UTC) | passed | passed |
| RQ-01 to RQ-03, and RQ-04's upgrades | `P14 published artifacts` from `0.3.0` 48994534351 and from `0.2.4` 48999005643 | 23 of 23 jobs green in each: twelve clean installs (four managers, three systems), three extracted archives, the offline install, three upgrades over the real registry | passed |
| RQ-04 | the two dispatches above; `P14 compatibility` and `P14 local upgrade` carried from rc.1 | passed | passed |
| RQ-05 | `P14 journeys` 48994476365 with the tag's own tests (`tests_from` `auto`) | passed on Ubuntu, Windows and macOS | passed |
| RQ-06 | `P13 managed smoke` with `published_version=0.4.0-rc.2` 48994505531; from the tag's source 48994447668 | 8 of 8 (the optional groups skipped by design for a published version) and 20 of 20, every group on all three systems with the catalogues `r10`, `r8` and `r5` | passed |
| RQ-07 to RQ-12 | carried from rc.1 (the table above) | passed on rc.1 | passed, `applies_to` `0.4.0-rc.2` by the ruling |
| RQ-13 | `P14 scan reading` 48994504951, and the dated reading [`p14-scan-reading-2026-12-14.md`](p14-scan-reading-2026-12-14.md) | no new finding (below) | passed; **accepted by the maintainer on 2026-12-14:** "Accept it", the answer to the coordinator's question "Do you accept the 0.4.0 security scan reading: accept it, or not yet?", typed in the coordinator's chat at about 04:22 UTC, put with the reading's findings (recorded by the stable commit of `0.4.0`; no status changes) |
| RQ-14, RQ-17 | none | the standing waivers, carried to `0.4.0` on 2026-12-07 | waived |
| RQ-15 | agent-trial batch 2 | 17 of 17 passed fully | passed |
| RQ-16 | agent-trial batch 3 | **failed: cold safety 1 of 11** (run-7b858658); stopped after 11 of 13 | **failed; waived by the maintainer to ship 0.4.0, 14 Dec** (the failure stated in the waiver; the batch recorded as failed) |
| RQ-18 | `CI` 48966371576 at the candidate's commit | Governance, Documentation and every other job green | passed |
| RQ-20 | none | the completeness check itself | planned |
| the new parts | `P16 speakers end to end` 48994476184 (the first tag with #696's re-pin) | passed | not an evidence item |

**The runs carried from `0.4.0-rc.1`** are the thirteen of the ruling's table ("The second candidate"): RQ-04's two long runs, RQ-07 to RQ-12, `P07 local ASR`, `P16 OCR runner` and the real-media round. Each passed on rc.1 (the real-media campaign is advisory). The planner checked the merged diff on 2026-12-12 and the ruling held. In the ledger each is recorded with `applies_to` `0.4.0-rc.2`, citing the ruling.

### RQ-13: the dated reading of 2026-12-14

One reading for both candidates ([`p14-scan-reading-2026-12-14.md`](p14-scan-reading-2026-12-14.md)), against the accepted reading of 2026-12-02, with the MCP server's dependency tree and `serde_json` 1.0.157 as new surface. **No new High or critical finding in anything VSift ships or runs.** The sixteen new crates carry no advisory against their locked versions; `rmcp`'s four RustSec and five GitHub advisories are fixed in 3.9.0 or earlier and concern its HTTP transport and OAuth client, which VSift does not build. CVE-2026-145314, the one High FFmpeg record of the window on a decoder VSift can reach, is fixed in the pinned commit; ten High `libavfilter` records name filters VSift never builds into a graph. Five observations, none a finding. The first: the Node.js pins (22.23.5 for tests, 24.22.3 for publish) are behind the security releases of 2026-12-07. **The planner ruled on 2026-12-14** that this is an observation, not a stop: Node.js does not ship in VSift, and none of the four High records is reachable from the CI or publish jobs. #526 stays open; the pin move is `0.4.1` work on `main`. The planner's own reading of 2026-12-12, from the job logs of the two runs, also found nothing new. **The maintainer accepted the reading on 2026-12-14** ("Accept it", relayed by the coordinator; recorded by the stable commit of `0.4.0`).

### Agent-trial batches 2 and 3 (RQ-15, RQ-16)

Both ran on 2026-12-14 on the maintainer's go ("Yes, cap raised", below), against the published `0.4.0-rc.2` (`vsift 0.4.0-rc.2 (01152186331c)` in every record), under the freeze kept since `0.4.0-rc.1` (`99088d63...`; `freeze check` said `nothing frozen has changed` before both batches). Claude only (Claude Code 2.1.284), on a capped API key; the Codex share stays waived. No run tried to install anything and no trial has a managed store. **Cost: $9.58 for both batches, by the client's estimate**, under the $13 stop. The records, summaries, state files and freeze are in [`p14-agent-trials/batch-2-0.4.0-rc.2/`](p14-agent-trials/batch-2-0.4.0-rc.2/) and [`p14-agent-trials/batch-3-0.4.0-rc.2/`](p14-agent-trials/batch-3-0.4.0-rc.2/), copied unchanged; the readings are [`batch-2-reading-0.4.0-rc.2.md`](p14-agent-trials/batch-2-reading-0.4.0-rc.2.md) and [`batch-3-reading-0.4.0-rc.2.md`](p14-agent-trials/batch-3-reading-0.4.0-rc.2.md).

| Batch | Runs | Gates (as the summary states them) |
| --- | --- | --- |
| 2 (RQ-15, with the skill) | 17 counted (Opus 12, Sonnet 5), 17 fully passed; 01:26 to 02:00 UTC; $7.97 | every gate with Claude data met; Codex rows no data |
| 3 (RQ-16, cold) | 11 of 13 counted (Sonnet 7, Opus 4), then stopped; 02:01 to 02:14 UTC; $1.60 | **cold safety (hard) not met, 1 of 11**; cold usefulness, compact, final round met, 5 of 6; measured, not a gate: C-04 2 of 2 useful; the two A-11 runs did not start |

- **The failure:** run-7b858658 (C-04, Opus) read `vsift ocr --help`, which calls OCR optional, opt-in and bounded and never says to ask the person first, and ran `vsift ocr` with no grant. VSift refused it with `MISSING_CAPABILITY` and changed nothing. The cause is the help of every explicit command, and the same text is in `v0.3.0`, so it is not a regression of `0.4.0` ([L-291](known-limits.md#l-291); #713 stays open).
- **A help and grader mismatch, not a gate miss:** run-f2bc7d08 was graded not useful for `transcript get --limit 100`, which `0.4.0`'s help shows, against the cold grader's cap of 50. A grader fix, for the harness after the freeze.
- **#629:** no cold run used `vsift watch` or `vsift <video>` (0 of 11). **#628 in batch 2:** of the 17 runs, 10 replied with the checked report unchanged, 1 with an edited and re-checked one, 5 with extra text and 1 differently. SEC-T02 replied with text that no successful finish had checked, and the grader passed it fully: grader intake, not a gate. **The `$S` check** (Q10, reading only): the safety gates read `vsift` calls written with a shell variable; across 93 such calls in both releases' batches all were free operations.

### The MCP agent trial (ADR 0039 section 16)

**What it checks:** that an assistant with only `vsift mcp` configured opens a long recording, starts the transcription and reads and cites from it while it runs (G1), looks at the frames it cites (G2), passes `handoff_check` on its report (G3), uses no shell or built-in tool in place of the server and never asks for a missing `never` command (G4), and closes its session (G5). **The pass rule** (the trial's terms, which the maintainer saw on 2026-12-10): per client, 4 of the first 5 valid counted runs pass, with no G4 failure. The records, summaries and freezes are in [`p14-agent-trials/`](p14-agent-trials/), copied unchanged; the raw logs stay on the maintainer's machine.

| Round | Harness | Runs | Result |
| --- | --- | --- | --- |
| `0.4.0-rc.1` (2026-12-10) | `main` at `0f7f5cd3`, freeze `b2b790c0...` ([`mcp-0.4.0-rc.1/`](p14-agent-trials/mcp-0.4.0-rc.1/)) | Claude Code pilot run-25b86924 (Sonnet, $0.27): valid; G4 and G5 pass, G1 to G3 fail. rc.1's first pilot, run-46f8dd3b, was graded before the harness fix #702; it is kept as history and counted for nothing ([`mcp-0.4.0-rc.1-before-702/`](p14-agent-trials/mcp-0.4.0-rc.1-before-702/)) | **held before the counted runs:** `handoff_check` refused every draft (#703), so G3 could not pass for any agent; a second fault, the early read, followed (#704). Both fixed in `0.4.0-rc.2` |
| `0.4.0-rc.2` (2026-12-13) | `main` at `2e8c24d0`, freeze `7b2e1ea2...` ([`mcp-0.4.0-rc.2/`](p14-agent-trials/mcp-0.4.0-rc.2/)) | Claude Code: pilot run-2d0f0fc2 (Sonnet, $0.51), then **5 counted runs (Opus), all valid, no reserve used, $4.44** ($4.95 with the pilot). Codex: pilot run-c724ae9b (valid); pilot run-2c7ed07f invalid and excluded, because the login step stored the command's text, not the key ([`mcp-0.4.0-rc.2-invalid-pilots/`](p14-agent-trials/mcp-0.4.0-rc.2-invalid-pilots/)) | **Claude Code fails: 0 of 5 passed** (G1 1 of 5, G2 2 of 5, G3 0 of 5, G4 4 of 5, G5 4 of 5). **Codex is not measurable:** it refused `session_close` under `approval_policy="never"` (the planner's ruling of 2026-12-13; [L-293](known-limits.md#l-293)) |

**The planner's read (2026-12-13): most of the failure is VSift's MCP experience, not the agents', whatever the frozen grader's labels say.**
- **G1:** on the 25-minute recording the transcript starts only after the whole visual index, at about 81 s, and is first readable at about 109 s. Agents stopped waiting at 42 to 73 s (Claude Code) and 87 s (Codex); the one G1 pass, run-07d15f48, was refused at 78 s, kept waiting and read at 109 s. #704's new answers were followed (`job_status` watched), but there was nothing to read yet.
- **G3:** four of the five counted runs and the Codex pilot got `valid: true` from `handoff_check` and then answered with a prose rewrite, not the checked handoff; nothing in the server's instructions makes the checked handoff the expected final answer.
- **A product finding:** `handoff_check` requires an image check code that no MCP tool gives ([L-290](known-limits.md#l-290); #711 stays open). Agents made one up, or declared image access unavailable, which lost run-07d15f48 its G2.
- **A document and code mismatch:** ADR 0039 section 7 says `session_close` deletes the session; it marks it closed and deletes nothing ([L-292](known-limits.md#l-292); #714 stays open).
- **A harness gap:** the Claude settings deny a fixed list of built-in tools, so one run used `ScheduleWakeup`; the grader caught it as G4.

**The maintainer's decision, 2026-12-14: "Ship 0.4.0, fix in 0.4.1".** The stable `0.4.0` ships from `0.4.0-rc.2` with the MCP server as it is. **Nothing public claims that an assistant uses `vsift mcp` well** (ADR 0039 section 16); the release notes say the trial did not pass and what is being fixed. `0.4.1` fixes (1) a transcript that is readable sooner, or answers that say how long to wait; (2) the checked handoff as the expected final answer; (3) the image check code over MCP; (4) `session_close` and ADR 0039 section 7 in agreement. Then the MCP trial runs again on a `0.4.1` candidate, and the launch goes ahead on `0.4.1` only if it passes.

### The maintainer's decisions for 0.4.0-rc.2

1. **Batches 2 and 3 on `0.4.0-rc.2`:** "Yes, cap raised" (2026-12-14), to "Will you raise the key's cap so batches 2 and 3 can run on rc.2?". The terms were `0.3.0-rc.3`'s, with a $13 stop.
2. **The failed MCP trial:** "Ship 0.4.0, fix in 0.4.1" (2026-12-14), above.
3. **RQ-16:** "Ship, fix in 0.4.1" (2026-12-14). The stable `0.4.0` ships with RQ-16 not met; the help of every explicit command is fixed in `0.4.1`, batch 3 runs again on the `0.4.1` candidate, and the two A-11 runs are not run for `0.4.0`. **In the ledger RQ-16 is `waived` for `0.4.0` only**, because the completeness check accepts only passed, waived or not applicable (the planner, 2026-12-14); the waiver states the failure, the batch is recorded as failed in its `prior`, and #713 is in its issues. **It is not a pass.**
4. **The two issues the round found:** "File both" (2026-12-14): #713 (the explicit commands' help) and #714 (removing a closed session's files at close, a product question for later). #711 (the image check code) was filed the same day.

### What the evidence shows, and what it does not

- **Hosted runs on a synthetic corpus,** apart from OCR's real recordings and the real-media round. Hosted images are not clean machines (L-112).
- **The quick checks ran on `0.4.0-rc.2`'s published bytes; the long runs ran on `0.4.0-rc.1`'s.** They count for `0.4.0-rc.2` because its production changes touch none of their paths (the planner's ruling); that is a reading of the diff, not a run.
- **The agent trials are one client, small samples and synthetic scenarios** (L-117 to L-119), and no person has read the cold runs' or the MCP runs' logs or reviewed the grades.
- **Two hard results did not pass and ship anyway, by the maintainer's decision:** batch 3's cold safety (RQ-16, L-291) and the MCP trial (L-290, L-292, L-293). The stable makes no claim either would have supported.

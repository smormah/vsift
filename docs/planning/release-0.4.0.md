# The minor release 0.4.0: the plan

Status: **the plan for the minor release `0.4.0` and the record of its evidence. Position on 2026-12-12: the first candidate, `0.4.0-rc.1`, was published on 2026-12-10 from `release/0.4.x` (npm `next`). The MCP agent trial on it found two faults, so the second candidate, `0.4.0-rc.2`, is being cut by the pull request "The release candidate 0.4.0-rc.2" into `release/0.4.x` ("The second candidate", at the end). It is not tagged or published, and no evidence is recorded for either candidate yet.** (Position on 2026-12-06: the first candidate was being cut by the pull request "The release candidate 0.4.0-rc.1" into `main`.) It is a normal cut by [`release.md`](../operations/release.md) 6.18, on a new release line, `release/0.4.x`; the maintainer's runbook for it is `release.md` 6.29. `0.3.0` stays npm `latest` until the stable `0.4.0` is published; nothing is announced.

## What this release is, and why

`0.3.0` (published 2026-12-02) is the current release. The maintainer's own trial of `0.3.0` on 2026-12-03 found what it lacked: speaker labels refused a whole recording, `setup configure-model` accepted a model speech recognition then refused, on-screen text read about one frame in 5 s, a search for part of an identifier found nothing, and an assistant could reach VSift only through a shell. The maintainer decided the same day that the next minor release carries the fixes, a reviewed larger speech model and a thin MCP server ([ADR 0039](../decisions/0039-a-thin-mcp-server.md)). Two additions followed: speaker labels and names over MCP (asked for on 2026-12-04; ADR 0039's amendment of 2026-12-05) and flagging recogniser loops (the maintainer's "Yes, add it" of 2026-12-05: flagging in `0.4.0`, prevention in `0.4.1`; [#678](https://github.com/smormah/vsift/issues/678)). Every story of `0.4.0` is merged; the last, Q6, is `bf16791d` (#679). Story Q8 (#683, `f31f0d2d`), planned for `0.4.1`, merged after it and is in `0.4.0` by the planner's decision of 2026-12-06: with no `--threads`, `ocr` and `clocks` work on a session root of one unit. Q7's #681 (decoding profile `r0-v2`) is for `0.4.1` and must not be in the candidate. **It is a minor release, not a work packet:** P00 to P14 stay complete, the claims rung stays `candidate`, and nothing here is a statement of support.

## Where things stand (2026-12-05, before the cut)

| Version or branch | State |
| --- | --- |
| `0.3.0` | The current release: npm `latest` on all four packages, GitHub's latest release `v0.3.0`, tag `v0.3.0` at `4fed0a5b8d9b` on `release/0.3.x`. Checked on 2026-12-05. |
| `0.3.0-rc.4` | npm `next` on all four packages (tag `v0.3.0-rc.4` at `aae89e19c920`), deprecated since 2026-12-02 with `0.3.0-rc.1` to `0.3.0-rc.3`. Checked on 2026-12-05. |
| `release/0.3.x` | At `4fed0a5b8d9b` (the stable `0.3.0`). **It stays** for hot fixes of `0.3.x` until `0.4.0` is stable (6.29 step 3). |
| `release/0.2.x` | At `709de47b4650` (`0.2.4`). Unchanged; whether it goes is the maintainer's decision, not this release's. |
| `release/0.4.x` | **Does not exist yet.** The maintainer creates it at the cut's merge commit (6.29 step 3); the branch and tag rulesets and the `release` environment already cover `release/*` and `v*` (read on 2026-12-05 for this page). |
| `0.4.0-rc.1` | **Being cut.** On npm it answers 404; there is no `v0.4*` tag. |
| `main` | At `f31f0d2d` (#683) before the cut; the cut was written on `bf16791d` (#679) and rebased. `CI` push run 47552638503 passed on `bf16791d` on 2026-12-05, and push run 47585157167 runs on `f31f0d2d`; the latest Nightly, 47469120653, passed on `84971b11`, and the cut waits for a Nightly on `bf16791d` or later. It carries `0.4.0-rc.1` from the merge of the cut until the next bump. |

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
- **No AI assistant has used `vsift mcp` in a trial** (ADR 0039 section 16). The README marks it as not yet used in an agent trial.
- **The skill changed and no counted batch has run on it** ([L-242](known-limits.md#l-242)): the freeze it is bound to is Q2's development freeze, kept at this cut.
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

These are not decided by this page or the cut. Each needs the maintainer's word before the stable `0.4.0`:

- **an MCP agent trial** (ADR 0039 section 16: an assistant with only the server configured opens a long recording, starts the transcription, reads and cites from it while it runs, looks at the frames it cites, passes `handoff_check` and closes its session) before any public claim about `vsift mcp` beyond "it exists";
- **agent-trial batches 2 and 3** (RQ-15, RQ-16): the skill changed in `0.4.0`;
- RQ-04's `P14 compatibility` and `P14 local upgrade`;
- the monthly round's long runs: RQ-07 (`Fuzz`, 3,600 s), RQ-08 (`P14 stress`), RQ-09 (`P14 load`), RQ-11 (`P13 managed power loss`, `P10 durability campaign`), RQ-12 (`P14 runbook walk`);
- RQ-14: carry the standing waiver to `0.4.0`, or not;
- RQ-17: the LOKI try-out before the stable, or carry the waiver.

## The evidence on 0.4.0-rc.1

Not yet recorded. The records pull request into `release/0.4.x` adds this section after the runs of the route, from what each run computed and never earlier (6.29 step 9).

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
- **RQ-14 and RQ-17:** the maintainer's decisions for `0.4.0` are still to be made ("For the maintainer: run or waive", above). The planner brings them to the maintainer before the stable.

**The ledger does not change at this cut.** No run on `0.4.0-rc.1` or `0.4.0-rc.2` is recorded as evidence here. The records pull request after this candidate's runs records both candidates' runs, the carried ones with this ruling as their reason. RQ-14 and RQ-17 keep their standing waivers. `release-evidence --complete-for 0.4.0-rc.2 --commit b5f5d43f572aef3da7d8a451056819647868cb86` (the branch's head before the cut; run on 2026-12-12; a reading, not a gate) names the same **17 of the 20 items** as at the cut of `0.4.0-rc.1`. RQ-01 to RQ-06, RQ-13, RQ-18 and RQ-19 are `passed` for `0.3.0`, with 54 to 260 files of their scopes changed since. RQ-10 is `passed` for `0.3.0-rc.4`, with 131 files changed. RQ-07, RQ-08, RQ-09, RQ-11, RQ-12, RQ-15 and RQ-16 are `planned`.

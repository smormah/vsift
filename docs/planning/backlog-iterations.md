# Delivery cycles after 0.2.1 (the cycle map; decided 2026-10-16)

Status: **the maintainer's delivery model of 2026-10-16**, recorded here, **reshaped by the road to 1.0 of 2026-10-21 (the first section below; [ADR 0027](../decisions/0027-the-road-to-1-0.md))**. **Position, 2026-10-21: cycle 1 is delivered as `0.2.2`; cycle 2 is cut as `0.2.3` on the night of Friday 23 October.** It replaces the first version of this page
(written 2026-10-15, with iterations A to D), which the maintainer reshaped the next day: four larger cycles instead of small
iterations, with the test review folded into the first one. The stories inside each cycle are still a plan and are
re-ordered by the supervisor as findings arrive; the decisions below are not. The policy behind them (the standing
approvals, the test and release model) is in [`delivery-governance.md`](delivery-governance.md); the weekly release
window as an operating procedure is [`release.md`](../operations/release.md) 6.18.

## The road to 1.0 (decided 2026-10-21)

The maintainer replanned the releases on 2026-10-21. The reasons, the scope and the rules are in
[ADR 0027](../decisions/0027-the-road-to-1-0.md); this section is the calendar. The cycle sections below are the
earlier plan: where they disagree with this section, this section wins, and each says so where it matters.

| Version | What it is | Cut | Publish |
| --- | --- | --- | --- |
| `0.2.3` | **Cycle 2, all of it**, with the monthly round as planned. The FFmpeg re-pin is not in it. | Midnight on Friday 23 October (local time) | Published 27 October |
| `0.2.4` | **A hot fix from `release/0.2.x`: the FFmpeg update** ([#351](https://github.com/smormah/vsift/issues/351), [#272](https://github.com/smormah/vsift/issues/272)). It needs the month-end build of 2026-10-31, so it cannot be in `0.2.3`. | 4 November, outside the weekly window | Published 5 November |
| `0.3.0` | **A normal stable release** that adds what the scope below lists. It is **cut when it is ready, not on a date** (decided 2026-11-04: "whatever criteria determine it is ready, we take the cut"): as soon as the scope is merged and the checks before the cut pass (see the deadline rule below). | When ready; about Friday 27 November at the latest | A few days after the cut |
| The announcement | **The word goes out with `0.3.0`.** The README (D4) and the launch checklist, which were cycle 3's items, are done in November. | | Early December |
| `1.0.0` | The first release with a stability promise. [#188](https://github.com/smormah/vsift/issues/188) (RQ-14, adversarial containment) is required, produced as denied-action probes that the maintainer reviews before they run, and so is [#176](https://github.com/smormah/vsift/issues/176)'s API stability promise. Any `0.3.0` feature that was not qualified at its cut is decided here. The probes' stand-in provider and harness are written by the maintainer by hand; their techniques are not described in public documents. | End of December or the first week of January | |

**The `0.3.0` scope.** The reference is an existing tool for coding agents that investigates videos (public documents
name no other tools). VSift matches it where its users would look, then goes further. Nothing of its code, text or tests is
used: its README is read for behaviour only, and VSift's designs come from VSift's own architecture. No comparison
table goes into public documents.

- **Matching it:**
  - OCR: on-screen text, searchable together with the transcript (the part of P16 that R1 held).
  - Speaker labels (P16 and [#108](https://github.com/smormah/vsift/issues/108)).
  - Online links: direct HTTPS video links ([#407](https://github.com/smormah/vsift/issues/407), slice 1 of [#406](https://github.com/smormah/vsift/issues/406)) and public pages through an optional yt-dlp component ([#409](https://github.com/smormah/vsift/issues/409), slice 3).
  - **Time anchoring** (decided 2026-10-21; it replaces "clock time on results"): every cited moment carries the position in the video, which anyone can check against the file, and the time it happened in the world, with the evidence for that claim. Two stages, both in `0.3.0`:
    - **Stage 1:** the recording's metadata and a user-supplied `--recorded-at`, the time zone handled honestly, and the source and the confidence on every time.
    - **Stage 2:** anchors from clocks visible on screen (read by OCR), rollover precision to the second, cross-checks that report conflicts instead of hiding them, and detection of cuts and pauses.
- **Beyond it:**
  - "What changed on screen" between two times.
  - Search across kept sessions (a first step towards P18's catalogue; nothing is indexed unless the user keeps a session).
  - **Never wait in the dark** (decided 2026-10-21; designed in ADR 0033, in review): progress during long transcriptions. A long transcription runs in the background and reports status in seconds (percent, chunks, elapsed time and an estimate); the part that is finished can be read and searched while the rest runs; the stretch the user asks for is transcribed first; the terminal shows a live line; and an interrupted run resumes rather than restarts. There are **three modes**, chosen automatically and overridden with `--mode`: *quick* (short clips, under about 10 minutes, in the foreground), *watched* (a long recording with someone waiting) and *queued* (nobody waiting, or several recordings; first in, first out per root, and interactive work goes first). It is also the foundation for live sources ([#107](https://github.com/smormah/vsift/issues/107), [#410](https://github.com/smormah/vsift/issues/410)): VSift delivers fresh evidence, and what it means is the agent's or the person's call.
- **Moved to `1.0.0`:** the language of each chunk ([#474](https://github.com/smormah/vsift/issues/474), decided 2026-10-21 and recorded on the issue), to make room for progress during long transcriptions. The limit stays documented in the guide and in [L-188](known-limits.md#l-188).
- **The deadline rule.** A feature that is not qualified at the cut moves to the next release; nothing ships half-built. Each feature is built in slices that stand on their own. **`0.3.0` is cut when it is ready** (decided 2026-11-04), with about 27 November as the latest date; the cut comes as soon as the scope is merged and the checks before the cut pass. Past that date the rule still applies: a feature that is not qualified moves to a `0.3.1`, and "what changed on screen" or "search across kept sessions" moves before "never wait in the dark" does.
- **Not chosen:** an MCP server (it stays R2) and ready-made workflow prompts.
- **How the new engines come in:** as adapters, optional and pinned in the managed catalogue, with the core path working when one is absent; the choice of each engine is the maintainer's, after an evaluation that reports licence, size, platforms, accuracy and security. Public JSON v1 changes only by addition.
- **No `0.3.0` work reaches `main` before the `0.2.3` cut.** Pull requests for it stay drafts until the supervisor opens `main`.

**What changed in the cycles below.**
- Cycle 2 is `0.2.3` and `0.2.4`: the FFmpeg re-pin ([#351](https://github.com/smormah/vsift/issues/351), [#272](https://github.com/smormah/vsift/issues/272)) leaves it for the hot fix.
- Cycle 3's launch items (the README, the launch checklist, the documentation sweep, the clean-machine try-out and the help text for cold agents) are done in November, alongside `0.3.0`.
- R1 is reshaped (its section below). After `1.0.0` it keeps P15, P17 (stitching), P18 (the catalogue), P19, P20, [#408](https://github.com/smormah/vsift/issues/408), [#410](https://github.com/smormah/vsift/issues/410), [#107](https://github.com/smormah/vsift/issues/107), [#368](https://github.com/smormah/vsift/issues/368), [#147](https://github.com/smormah/vsift/issues/147) and [#174](https://github.com/smormah/vsift/issues/174).

## Where things stand

| Version | State |
| --- | --- |
| `0.2.0` | The first stable release (R0, packets P00 to P14), 2026-10-09. Superseded by `0.2.1`; not deprecated. |
| `0.2.1` | The previous stable release, published 2026-10-15 (tag `v0.2.1` at `e9ab6e626733`), superseded by `0.2.2` on 2026-10-18. It carried the fixes of #353, #359 and #391 and added `--view brief`, coverage on `transcript get`, the missing-path remediations and the second skill text. Its journeys on hosted Windows failed (#404), a known issue of `0.2.1` (decided 2026-10-16); the ledger records RQ-05 `failed` for it. |
| `0.2.1-rc.1`, `0.2.1-rc.2` | Deprecated on npm (2026-10-15): "Superseded by 0.2.1. Install vsift-cli." |
| `0.2.1-rc.3` | The accepted candidate of `0.2.1`; no longer `next`; deprecated on 2026-10-18 ("Superseded by 0.2.2. Install vsift-cli."). |
| `0.2.2-rc.1` | The only candidate of `0.2.2`, cut 2026-10-17 from `main` at `f50ae6b7` plus the version bump and published on 2026-10-18 from `release/0.2.x`; npm `next` (kept there by the maintainer's decision); deprecated on 2026-10-18 ("Superseded by 0.2.2. Install vsift-cli."). |
| `0.2.2` | **Cycle 1, delivered** (superseded by `0.2.3`, not deprecated). Published 2026-10-18 from `release/0.2.x` (tag `v0.2.2` at `0dadc69df4f5`; npm `latest`; publish run 39127747535), with the evidence of its candidate and the hosted checks of its own bytes, the journeys on hosted Windows among them (#404's fix). RQ-14, RQ-16 and RQ-17 are waived for `0.2.2`, none a pass. The plan and its records are [`release-0.2.2.md`](release-0.2.2.md); the runbook's records are [`release.md`](../operations/release.md) 6.19 and 6.20. |
| `0.2.3` | **Cycle 2: published on 2026-10-27** (tag `v0.2.3` at `fda35b68a960`; npm `latest` until `0.2.4`), without the FFmpeg re-pin. Its candidate `0.2.3-rc.1` (cut 2026-10-22, published 2026-10-24) passed the hosted runs except `P14 journeys` on hosted macOS (twice, #520: the test suite outgrew that runner; by the maintainer's decision of 2026-10-25 there was no `0.2.3-rc.2` and RQ-05 is evidenced by a run against the published candidate with the fixed test driver) and one stress repetition (#519, a known issue of `0.2.3` by the maintainer's decision of 2026-10-25). The maintainer carried the waivers of RQ-14 and RQ-17 and waived RQ-15 and RQ-16 for `0.2.3` (the skill is unchanged; the batches run at the `0.3.0` cut); the Node.js pins (#526) were accepted for `0.2.3` with L-232 (they moved on `main` and with `0.2.4`), and RQ-08 was waived for `0.2.3`, scoped to #519's single repetition. `0.2.3-rc.1` was deprecated on npm on 2026-11-06. The plan is [`release-0.2.3.md`](release-0.2.3.md); the runbook is [`release.md`](../operations/release.md) 6.21. |
| `0.2.4` | **A hot fix from `release/0.2.x`, published on 2026-11-05** (tag `v0.2.4` at `709de47b4650`; npm `latest` and GitHub's latest release): the FFmpeg re-pin to the 2026-10-31 month-end build on the 9.0 line (`n9.0.2-39`; #351 and #272 stay open) and the Node.js security pins (#526). Its candidate `0.2.4-rc.1` was cut on 2026-11-04 (#575), tagged and published the same day (npm `next`); the hosted runs passed except `P14 journeys` on hosted macOS (#576, the cause of #520; by the maintainer's decision of 2026-11-04 there was no `0.2.4-rc.2` and RQ-05 is evidenced by a run on `main` against the published build, for the stable too). The maintainer waived the long runs (RQ-04's two, RQ-07, RQ-09, RQ-11, RQ-12), RQ-08, RQ-15 and RQ-16 for `0.2.4` only and carried RQ-14 and RQ-17. The hosted checks of the stable passed on 2026-11-05, and both candidates were deprecated on npm on 2026-11-06 ("Superseded by a stable release. Install vsift-cli."). The plan is [`release-0.2.4.md`](release-0.2.4.md); the runbook is [`release.md`](../operations/release.md) 6.22 and 6.23. |
| `0.3.0` | A normal stable release, **cut when it is ready** (decided 2026-11-04): as soon as its scope is merged and the checks before the cut pass, with about 27 November as the latest date (the road to 1.0, above). **Its first candidate, `0.3.0-rc.1`, is cut by the pull request of 2026-11-24** (every item of the readiness list merged, nothing moved to `0.3.1`); it is not branched, tagged or published, and it makes a new release line, `release/0.3.x`, while `release/0.2.x` stays for hot fixes of `0.2.x` until `0.3.0` is stable. The cut set RQ-07, RQ-08, RQ-09, RQ-11, RQ-12, RQ-15 and RQ-16 back to `planned` (L-179) and lists RQ-14 and RQ-17 for a decision. The plan is [`release-0.3.0.md`](release-0.3.0.md); the runbook is [`release.md`](../operations/release.md) 6.24. **Position, 2026-11-25:** `0.3.0-rc.1` was published on 2026-11-24 from the new `release/0.3.x` (`next`; `latest` stays `0.2.4`); its journeys found #620, fixed by #621 into the branch (#622 on `main`), so **the second candidate, `0.3.0-rc.2`, is cut by a bump into `release/0.3.x`** (6.25), with #623's registry wait (#618); `main` stays at `0.3.0-rc.1`. **Position, 2026-11-27:** `0.3.0-rc.2` was published on 2026-11-25 (`next`); agent batches 2 and 3 on it each missed a gate (#628, #629), fixed by #630 and #632 into the branch (#631 and #633 on `main`), so **the third candidate, `0.3.0-rc.3`, is cut by a bump into `release/0.3.x`** (6.26); RQ-08 is waived for `0.3.0` (#519, #627); `main` stays at `0.3.0-rc.1`. **Position, 2026-11-29:** `0.3.0-rc.3` was published on 2026-11-29 (`next`; `latest` stays `0.2.4`) and its evidence is recorded: every quick check passed, the journeys on the one re-run under #639, agent batches 2 and 3 met every gate with Claude data, the maintainer waived the ten long runs citing their `0.3.0-rc.2` runs and carried RQ-14 and RQ-17 (the LOKI try-out after the stable). RQ-13's dated reading (2026-11-29) names four High FFmpeg records (L-261), and the maintainer decided the same day ("rc.4, launch 0.3.0", which supersedes the same day's "Accept, then 0.3.1") that **a fourth candidate, `0.3.0-rc.4`, re-pins FFmpeg to BtbN's 9.1 month-end build and changes nothing else**; then **the stable `0.3.0`**, cut from it. **Position, 2026-12-02, after the publish: `0.3.0` is published** (tag `v0.3.0` at `4fed0a5b`, the merge of #654; npm `latest` on all four packages, `next` stays `0.3.0-rc.4`; the four candidates deprecated the same day). Every hosted check on the tag passed (one job of `P13 managed smoke` at its second attempt, on a test defect, #655), and the stable's scan reading finds nothing new; the records are on `main` with `0.3.0` ([`release-0.3.0.md`](release-0.3.0.md), "The evidence on 0.3.0"). **Next: the launch** (the maintainer's), and `1.0.0`. **Position, 2026-12-02, before:** `0.3.0-rc.4` was tagged at `aae89e19` and published on 2026-12-02 (npm `next`; `latest` stays `0.2.4`); every run on its tag passed at its first run, and its dated scan reading finds L-261's four FFmpeg records fixed and nothing new (RQ-13 `passed`, the maintainer's acceptance pending); its records are a pull request into `release/0.3.x`. **Next: the stable commit `0.3.0`**, cut from it. **Position, 2026-12-01:** the FFmpeg re-pin merged into `release/0.3.x` (#649; #650 on `main`), so **the fourth candidate, `0.3.0-rc.4`, is cut by a bump into `release/0.3.x`** (6.27): `0.3.0-rc.3` plus the re-pin, a test-only fix (#640) and rc.3's records (#644); the maintainer waived RQ-04, RQ-07, RQ-08, RQ-09, RQ-11, RQ-12, RQ-15 and RQ-16 for it (2026-12-01), so its tag gets the quick checks and the FFmpeg-facing runs and no agent batch; `main` stays at `0.3.0-rc.1`. |
| `0.4.0` | **The parity release** (stories Q1 to Q6, ADR 0039's thin MCP server among them), cut when it is ready. **Its first candidate, `0.4.0-rc.1`, is cut by the pull request of 2026-12-06** from `main` once every story was merged (#676, #677, #667 and the prevention part of #678 stay open for `0.4.1` or later); it is not branched, tagged or published, and it makes a new release line, `release/0.4.x`, while `release/0.3.x` stays for hot fixes of `0.3.x` until `0.4.0` is stable. The cut set RQ-07, RQ-08, RQ-09, RQ-11, RQ-12, RQ-15 and RQ-16 back to `planned` (L-179) and lists RQ-14 and RQ-17 and an MCP agent trial for the maintainer's run-or-waive decision. The plan is [`release-0.4.0.md`](release-0.4.0.md); the runbook is [`release.md`](../operations/release.md) 6.29. **Position, 2026-12-12:** `0.4.0-rc.1` was published on 2026-12-10 from the new `release/0.4.x` (`next`; `latest` stays `0.3.0`); the MCP agent trial on it found #703 and #704, fixed by #706 into the branch (#705 on `main`), so **the second candidate, `0.4.0-rc.2`, is cut by a bump into `release/0.4.x`** (6.30; the maintainer's "Yes, rc.2 first" of 2026-12-10); #707 is for `0.4.1`; `main` stays at `0.4.0-rc.1`. **Position, 2026-12-14:** `0.4.0-rc.2` was published on 2026-12-12 (`next`; `latest` stays `0.3.0`) and every run on its tag passed; the long runs passed on `0.4.0-rc.1` and carry by the planner's ruling. Agent-trial batch 2 passed; batch 3 failed its cold-safety gate (1 of 11, L-291) and the MCP agent trial did not pass (L-290, L-292, L-293). The maintainer decided on 2026-12-14 to ship the stable `0.4.0` from `0.4.0-rc.2` and fix both in `0.4.1` (RQ-16 `waived` for `0.4.0`, not a pass). Both rounds are recorded (#716, `4120c5f8`). **Position, later on 2026-12-14:** the stable commit `0.4.0` is prepared by the pull request whose title starts "The stable release 0.4.0" into `release/0.4.x`, not yet tagged or published, with the maintainer's steps in [`release-0.4.0-stable-steps.md`](release-0.4.0-stable-steps.md); it is not the launch, which is planned on `0.4.1`. **Position, 2026-12-15:** **`0.4.0` was published on 2026-12-15** (tag `v0.4.0` at `7a5ea05fef22`; npm `latest` and GitHub's latest release; publish run 49405715299), built from the source of `0.4.0-rc.2`; the checks after the publish are recorded in [`release.md`](../operations/release.md) 6.31 and [`release-0.4.0.md`](release-0.4.0.md), and the records came to `main` by the pull request whose title starts "The records of the stable 0.4.0". `0.4.1` is being prepared on `main`. |
| `0.4.1` | **A patch release of `0.4.x`** (stories Q7 and Q12 to Q17: the transcript first, a repeated sentence decoded again, `job resume` after a recogniser change, the MCP fixes the `0.4.0-rc.2` trial asked for, the help that asks first, the Node.js pins, setup naming the speech model in use, and the trial harnesses). It is not the launch. **Its first candidate, `0.4.1-rc.1`, is cut by the pull request of 2026-12-18** from `main` at `20c585e9`, after the Nightly on that commit passed. `release/0.4.x` was deleted and made again at the cut's merge commit (as for `0.2.3-rc.1`; the tags of `0.4.0` keep their commits). The cut set RQ-16 back to `planned` (L-179) and lists RQ-14 and RQ-17, the long runs and the agent trials (batches 2 and 3 and the MCP agent trial) for the maintainer's run-or-waive decision. The pull requests of the release after it (#728 to #736) merge to `main` after the cut. The plan is [`release-0.4.1.md`](release-0.4.1.md); the runbook is [`release.md`](../operations/release.md) 6.32. **Position, 2026-12-22:** `0.4.1-rc.1` was published on 2026-12-19 (`next`; `latest` stays `0.4.0`). Two faults were found after that, both fixed on `release/0.4.x` (#750 and #752), so **the second candidate, `0.4.1-rc.2`, is cut by a bump into `release/0.4.x`** (6.33; the maintainer's "Fix both in rc.2" of 2026-12-22); the stable `0.4.1` follows its round; `main` stays at `0.4.1-rc.1`. **Position, 2026-12-24:** `0.4.1-rc.2` was published on 2026-12-23 (`next`; `latest` stays `0.4.0`) and the evidence on both candidates is recorded. `P14 stress` failed on `0.4.1-rc.1` and passed on `0.4.1-rc.2`; the agent trials carry from `0.4.1-rc.1` (batch 3's cold safety not met and waived; the MCP agent trial failed once and passed once, under a changed G5). The scan reading of 2026-12-24 found six FFmpeg memory-safety fixes missing from the pinned build; the maintainer accepted that for `0.4.1` only ("Ship 0.4.1", [L-321](known-limits.md#l-321)), and the release after it pins a newer build. RQ-14 and RQ-17 were not tested and are waived for `0.4.1` only (the maintainer, 2026-12-24). **Next:** the stable commit `0.4.1` is prepared by the pull request whose title starts "The stable release 0.4.1" into `release/0.4.x`, not yet tagged or published, with the maintainer's steps in [`release-0.4.1-stable-steps.md`](release-0.4.1-stable-steps.md). **Position, 2026-12-27, after the publish:** `0.4.1` was published on 2026-12-26 (`latest`; `next` stays `0.4.1-rc.2`), and its hosted checks and records are on `main` (`release.md` 6.34). The release after it is cut from `main` once these records are there. |
| `0.5.0` | **The minor release after `0.4.1`** (stories Q18 to Q24, C21, L-227 Part 2 and the skill batch: part-word search, last words kept and wordless stretches listed, the person's terms, one language for each recording, the OCR runner `0.2.0` and the quick reading, transcription's threads, clearer answers, the assistants' texts, `libaribb24` forbidden, and the fixed yt-dlp and Deno on Ubuntu, W12's first increment). **Its first candidate, `0.5.0-rc.1`, is cut by the pull request whose title starts "The release candidate 0.5.0-rc.1"** from `main`, after `0.4.1`'s records. **Position, 2026-12-28:** it is published on npm's `next` (Release run 52298777032); its hosted checks passed (the advisory real-media round failed), and agent-trial batch 3 runs in full on `0.5.0-rc.2`. **No stable release is made from it:** it carries the FFmpeg that lacks six memory-safety fixes (#773 stays open, [L-321](known-limits.md#l-321)), and `0.5.0-rc.2` brings the newer one. The maintainer makes a new branch, `release/0.5.x`, at the cut's merge commit; `release/0.4.x` stays. **Position, 2027-01-01:** the second candidate, `0.5.0-rc.2`, is cut into `release/0.5.x` with the newer FFmpeg and everything else on `main`, and nothing has run on it; the stable `0.5.0` is meant to be made from it. The plan is [`release-0.5.0.md`](release-0.5.0.md); the runbook is [`release.md`](../operations/release.md) 6.35 and 6.36. |

The `0.2.x` line is R0 maintenance. R1 (packets P15 to P20, issues #25 to #30) is planned in
[`r1-industrial-capability-expansion.md`](r1-industrial-capability-expansion.md) and not started; since 2026-10-21 it follows `1.0.0`,
and part of it (OCR, speaker labels, online links) is built earlier, as `0.3.0`.

## The decisions of 2026-10-16

**Delivery in cycles (D1 to D5).**

- **D1. Four cycles.** Work is delivered in four larger cycles instead of small iterations: cycle 1 is `0.2.2`, with the test review
  folded into it; cycle 2 is `0.2.3`; cycle 3 is launch readiness; and then R1 (P15 to P20). Their stories are below. **Each cycle runs as many
  stories in parallel as can be handled** (stories that overlap in files do not run in parallel).
- **D2. Cycle 1 also takes #366, #367, #370 and #371** (the skill-wording issues that `0.2.1` left open), after #404 and #257.
- **D3. Standing approvals inside a cycle.** The supervisor merges on green after review, files issues for findings, and closes
  issues whose own closing criteria are met, with the evidence in the comment. Every `release` environment gate and every npm
  write stays with the maintainer.
- **D4. The README is rebuilt as the front page by a separate design session during cycle 1.** It starts early in the cycle and does not wait for the fixes (it belongs to cycle 3's launch readiness).
- **D5. Records.** Both memory files are still rewritten in every pull request, as `AGENTS.md` says. Parallel pull requests
  rebase before they merge.

**The test and release model (D6)** is written out in [`delivery-governance.md`](delivery-governance.md) and summarised in
"How each kind of change is tested" below: a short pull-request gate (target 5 minutes, hard limit 10); a nightly run on `main`
whose failure stops the line and without whose pass no candidate is cut; a weekly release window (the candidate is cut at Friday or
Saturday midnight in the maintainer's local time, the long hosted runs follow, the target is to publish on Monday or Tuesday); hot fixes outside the window; and the
full-cost items monthly or with a major change.

**The earlier decisions that still stand:** online sources are planned inside R1, starting from P15's decision packet
(2026-10-16, below); #404 is a known issue of `0.2.1` and the first fix of `0.2.2`; #368 (whole-recording questions) is out of scope
for the `0.2.x` line (2026-10-11).

**What the earlier map's names became.** Other pages (the known-limits register, `release-0.2.1.md`, ADR 0024 and the release runbook)
still say "iteration A", "B", "C" or "D". Read them as follows.

| The earlier name | Now |
| --- | --- |
| Iteration A (close what `0.2.1` settled) | Done on 2026-10-16 (below) |
| Iteration B (`0.2.2`, the small fixes) | Cycle 1, `0.2.2` |
| Iteration D (the test review) | Folded into cycle 1; the policy part is written (`delivery-governance.md`), its other items are cycle 1 stories |
| Iteration C (the re-pins) | Cycle 2, `0.2.3` |
| "The full round about once a week" (rule of 2026-10-15) | Superseded by D6: the full-cost items run monthly or with a major change, the long hosted runs run once a week in the window and only for what the week touched |

## Iteration A: done on 2026-10-16

The issues that `0.2.1` settled were closed with an evidence comment, or given a status comment and left open.

- **Closed with an evidence comment:** #365, #369, #372, #373, #349, #17 and #40.
- **Status comment, stay open:** #366, #367, #368, #370 and #371. `0.2.1` shipped the skill's words only for them; #366, #367, #370 and #371
  are cycle 1 stories (D2) and #368 is R1.
- **#359 stays open for the maintainer's own listening check** on the two recordings that found it (the fix is shown on stand-ins and
  synthetic layouts only; its limits are #380 to #384, in cycle 2).

The register entries of #353 (L-145), #359 (L-149) and #365 (L-150) were deleted when `0.2.1` was published (2026-10-16), because each
now has its implementation, regression tests and a release. The entries for #366, #367, #368 and #370 stay.

## Cycle 1: `0.2.2`, the fixes found during 0.2.1, with the test review folded in

**Delivered as `0.2.2`, published 2026-10-18** (one candidate, `0.2.2-rc.1`; [`release-0.2.2.md`](release-0.2.2.md) has what shipped and the evidence). The section below is the plan as it was written for the cycle. **Left over, and moved to cycle 3:** [#439](https://github.com/smormah/vsift/issues/439) (a managed install's rerun after a kill failed once at activation on Windows), [#443](https://github.com/smormah/vsift/issues/443) (a session root left without its user's access entry under a race on Windows, L-175), [#316](https://github.com/smormah/vsift/issues/316), [#258](https://github.com/smormah/vsift/issues/258) and [#263](https://github.com/smormah/vsift/issues/263) (hosted runners), [#397](https://github.com/smormah/vsift/issues/397) and [#336](https://github.com/smormah/vsift/issues/336) (trial design), and [#454](https://github.com/smormah/vsift/issues/454) (the cold help, L-178).

One candidate, cut in a weekly window (below). Stories that do not overlap run in parallel (D1).

**First:**
- #404: on Windows the worker's shutdown can leave provider processes running, or report a cancelled recognition as
  `MISSING_CAPABILITY` (seen twice on the stable's journeys, 2026-10-15). A known issue of `0.2.1`, decided 2026-10-16
  ([L-167](known-limits.md#l-167)); the ledger's RQ-05 is `failed` for `0.2.1` and is recorded again on the `0.2.2` candidate.
- #257 (security): the `vsift.cmd` shim npm and pnpm create lets cmd.exe re-read arguments.

**Also in cycle 1 (D2):** #366, #367, #370 and #371, the skill-wording issues. The first-call silence of #367 is not addressed by
`0.2.1`'s words.

**The fixes found during `0.2.1`:**
- Advice and skill: #396 (the missing-tool advice says "locate", which led a cold agent to search folders), #395 ("search first" in the skill).
- Small defects: #394 (a saved setup plan's envelope members), #274 (the first five seconds of a clip fail as `MISSING_CAPABILITY`), #334 (a very
  short audio range), #362 and #361 (worker retranscribe coverage; checkpoints after a model swap), #325 and #266 (a slow copy; too little room),
  #264, #265 and #277 (a named pipe, a link, sessions left initializing), #232 (a root name with control characters).
- Release workflow: #403 (the read-back window), #337 (refuse a publish dispatched on a branch in seconds).

**The test review (the earlier iteration D):**
- Flaky tests that cost re-runs: #128, #253, #268, #271, #312, #314, #285, #327.
- Runners and harness: #316, #263, #258, #282, #283; L-166 (a trial home's expired sign-in needed a hand edit of a state file).
- Trial design: #397 (the strict cold setting refuses compound commands, so it measures the setting), #336 (a claim's identifier its citation does not state).
- The rule about our code or a dependency's quality, and the cadence, are written (`delivery-governance.md`, `release.md` 6.18). What is
  still to build: the pull-request gate's path rules, the nightly with its issue-on-failure, and the release workflow's nightly precondition (separate changes;
  the first two were built in #414, the third with release branches, #337 and #403 on 2026-10-17).

**Decided by the maintainer on 2026-10-17 (cycle 1 notes):**
- **#265, a symbolic link as the source:** the answer stays `STORAGE_IO` with its remediation (the rule of 2026-10-04: a published code stays). RQ-10's pass rule now admits that answer, so the waiver that covered it ends with `0.2.1`; the next candidate's `P14 malicious media` run is judged by the new rule, which the campaign's judge now pins (plan section 32). L-127 stays until v2.
- **#232, a root name with control characters:** no further change. VSift does not add a refusal of control characters (they work on Linux and macOS and are refused on Windows; the Linux failure was the name's two colons, which a remediation now explains).
- **#277, sessions left `initializing`:** no further change. `session clean` removes an abandoned registration 24 hours after it was made, in every root, whatever a workspace's retention (documented).
- **Ratified:** the `handoff check` limit of 128 KiB (#366, [L-151](known-limits.md#l-151)) and the early-stop forecast of a slow copy with its known cost (#325, [L-140](known-limits.md#l-140): one minute, the fastest ten-second stretch, sixteen blocks, one and a half times the limit).
- **Approved, not built here:** the opt-in filter that leaves out periodic-only candidates (#367, [L-152](known-limits.md#l-152)); pull request #435 implements it.
- **Kept, and moved to R1:** the `BUSY` refusal of `frame get` during a transcription (#370, [L-154](known-limits.md#l-154)); see R1 below.
- **#419, the Windows spawn cost ([L-170](known-limits.md#l-170)):** a request's deadline starts once the provider runs (a cycle 1 change, not built yet). Removing the thread scan itself is deferred to R1 (it needs `unsafe`, so an ADR, or a change upstream), and nothing is posted upstream for now.
- **#433, the admission ladder's `partial` under concurrency:** under contention a `candidates` request fails `BUSY`, resumable, instead of ending `partial` with a window `not_analyzed` (not built yet).

**Testing:** each fix with its regression test; the gate on each pull request; the nightly on `main`; the candidate cut from a green
nightly; the long hosted runs for what the cycle touched; an uncounted skill smoke if the skill's wording changes.

## Cycle 2: `0.2.3`, real media, the re-pins and the follow-ups measured on real speech

**Under way; to be cut as `0.2.3` at midnight on Friday 23 October (decided 2026-10-21).** The FFmpeg re-pin below leaves it for the hot fix `0.2.4`
(see the road to 1.0, above). Everything else in this cycle that is on `main` at the cut is in `0.2.3`.

- **#363 first:** a small, freely licensed real-media test set with an opt-in campaign. The real defects of `0.2.0` (#353, #359, #391) were found by
  real recordings and a second machine, not by the synthetic corpus. **The design, the pinned manifest with eight proposed items and the
  fetch-and-verify tool are in [`real-media-set.md`](real-media-set.md) (2026-10-18), with the maintainer's decisions (six items approved,
  the campaign advisory, Ubuntu only), the campaign runner and its manual workflow. No recording is fetched yet: Wikimedia refuses the
  tool's downloads until its user agent carries contact details, which the maintainer decides (L-180).**
- **The re-pins:** whisper.cpp 1.9.5 or later (#322, #399; on `main`). **The FFmpeg build planned for 2026-10-31 (#351, #272) moved to the hot fix `0.2.4` on 2026-10-21**, from `release/0.2.x` in early November.
- **The seam follow-ups, measured on real speech:** #380 to #384 (#381 is the half-second tolerance).
- **Evaluations:** #173, #174, #175, #150 and #159.
- **Windows private folders (#443, with #206), moved from cycle 3 on 2026-10-19:** every private folder created with its security descriptor, in the one crate allowed `unsafe` ([ADR 0026](../decisions/0026-windows-directories-created-with-their-security-descriptor.md), the maintainer's decision of 2026-10-19).

**Testing:** this is the cycle that needs the monthly round (a re-pin is a major change): the dependency-quality checks (`P07 local ASR` accuracy,
`P14 malicious media`, the dated scan reading), agent batches 2 and 3 if the skill changes, and the full durability campaign.

## Cycle 3: launch readiness

**Moved to November on 2026-10-21:** the launch items below (the README, the documentation sweep, the try-out, the help text and the launch checklist) are done alongside `0.3.0`, and the word goes out with `0.3.0` in early December. The leftovers of cycle 1 stay in this cycle.

- **The README as the front page (D4).** It starts early, in a separate design session during cycle 1.
- **The documentation sweep:** #177, #286, #374, #219, #224, #246.
- **The clean-machine try-out (RQ-17).**
- **Help text for agents without the skill** (the cold-agent variant must be usable from `--help` alone): #454, a short typical investigation in `vsift --help` that names citing ids, then batch 3's cold scenarios again (L-178).
- **Left over from cycle 1 (2026-10-18):** #439 (a Windows finding of the cycle, cause not known; #443 moved to cycle 2), #316, #258 and #263 (hosted runners), #397 and #336 (trial design), with #454 above.
- **A launch checklist:** names held on every chosen channel, the claims rung.

## R1 (P15 to P20)

**Reshaped on 2026-10-21 (the road to 1.0, above; [ADR 0027](../decisions/0027-the-road-to-1-0.md)).** R1 starts after `1.0.0`, with P15's decision packet, and not before the maintainer says.
- **Moved out of R1 into `0.3.0`:** P16's OCR and speaker labels, and slices 1 and 3 of #406 (#407 and #409). #474 (the language of each chunk) went to `1.0.0` instead (decided 2026-10-21, later that day).
- **Required for `1.0.0`:** #188 (adversarial containment; the stand-in provider and its harness are written by the maintainer by hand, and the probes' techniques are not described in public documents) and #176's API stability promise.
- **R1 keeps:** P15, P17 (stitching), P18 (the catalogue; `0.3.0`'s search across kept sessions is a first step), P19, P20, #408, #410, #107, #368, #147 and #174, with the rest of P16 (VAD, embeddings, visual tags) and the items below that `0.3.0` and `1.0.0` do not take.

The list below is the earlier plan; read it with this reshaping. Planned inside it:
- P15 to P20 (#25 to #30).
- **Online sources (decided 2026-10-16, from P15's decision packet; not a `0.2.x` change):** [#406](https://github.com/smormah/vsift/issues/406)
  (investigate videos from online links with source-grounded evidence) with four slices: [#407](https://github.com/smormah/vsift/issues/407) direct HTTPS
  video links, built in VSift; [#408](https://github.com/smormah/vsift/issues/408) HLS and DASH links; [#409](https://github.com/smormah/vsift/issues/409)
  platform pages through the optional yt-dlp component; [#410](https://github.com/smormah/vsift/issues/410) live platform streams through yt-dlp, on #107's live design.
- A live screen share (#107), speakers (#108), whole-recording questions (#368), a faster-whisper adapter (#147).
- **The removal of the Windows thread scan (#419, [L-170](known-limits.md#l-170)), deferred here by the decision of 2026-10-17** (no upstream post for now).
- **The worker work's capacity and admission design, where #370 is revisited** (decided 2026-10-17: the `BUSY` refusal of `frame get` during a transcription stays in `0.2.x`; [L-154](known-limits.md#l-154), owner R1). The options are in the register entry: a recognizer that leaves one unit, a fifth unit for new roots, or an evidence slot outside the capacity.
- #176 (library API stability, MSRV, pre-releases and an MCP adapter; **the stability promise is required for `1.0.0`, decided 2026-10-21**, and the MCP adapter stays R2), #188 (SEC-T01 adversarial containment; **required for `1.0.0`, decided 2026-10-21**), #204 and #206 (Codex's Windows sandbox identity and root
  permissions on Windows).
- Evaluations: #170, #171, #172 and #178.

## How each kind of change is tested

The full round (all hosted evidence plus agent batches 2 and 3) costs half a day or more, millions of client tokens and thousands of runner minutes. The model
of 2026-10-16 spreads it: what a change can affect runs at once, the rest runs where it is cheapest to find. The policy is in
[`delivery-governance.md`](delivery-governance.md); the window is [`release.md`](../operations/release.md) 6.18. **Status: decided; the gate's path rules,
the nightly and the nightly precondition are separate changes, and until they land the existing CI runs its full set on every pull request.**

| Change or stage | What runs | Cost |
| --- | --- | --- |
| Every pull request | The gate: only what the change can affect. Docs-only: the document and governance checks. Code: lint plus the unit and contract tests of the touched crates and their dependents on Ubuntu; Windows and macOS only for a platform-sensitive change. Target 5 minutes, hard limit 10. A hot fix can request the full three-system run. | minutes of runner time |
| `main`, when something merged | The nightly. A failure opens an issue and stops development until it is fixed; a candidate is cut only from a commit whose nightly passed. | automatic |
| The weekly window | The candidate is cut at Friday or Saturday midnight, in the maintainer's local time; the long hosted runs (2 to 3 hours) follow, limited to what the week's changes touched; publish on Monday or Tuesday, on the maintainer's approval. A failure gets a targeted fix and a rerun of only the failing workflow. | hours of runner time, no client tokens |
| A hot fix | Outside the window: the full three-system check (about 30 minutes), the publish, then the quick checks of the published bytes (`P14 verify release`, `P14 journeys`, `P13 managed smoke`, `P14 published artifacts` from the previous release and from the candidate). | about 30 minutes before, about 90 minutes after |
| A skill wording change in an ordinary week | One uncounted skill smoke (about nine Claude runs on a local build) instead of the counted batches. | about $6 and 15 minutes |
| Monthly, or with a major change (a skill rewrite, a re-pin) | The full-cost items: agent batches 2 and 3; the dependency-quality checks (`P07 local ASR` accuracy, `P14 malicious media`, the dated scan reading); the full durability campaign. Not weekly. | half a day or more, about $10 of Claude and the Codex allowance |
| The weekly drift runs | As today, against the published binary; a failure opens an issue by itself. | automatic |

**Our code or a dependency's quality.** `P07 local ASR`'s word-error figure measures mostly whisper.cpp; `P14 malicious media` measures FFmpeg's robustness as
much as our isolation; the scan reading reads the pinned tools' records. These run when a pin, a model or the way VSift calls a tool changes, and in the monthly
round, not for every candidate.

**Two limits of the model, written down because they bite in the window.** The evidence ledger's completeness check is not relaxed: its item scopes are coarse
(`crates` is in the scope of most items, RQ-01 to RQ-12 and RQ-14 to RQ-17), so a week that touches `crates` still needs those items passed, carried or waived. And the candidate rule (`release.md` 6.8)
still freezes code, dependencies and workflows from the candidate's tag to the stable commit, so merges of that kind wait for the publish
(note, 2026-10-17: since release branches the freeze applies to the release branch only, and `main` keeps taking merges; `release.md` 6.8).

## Decisions waiting for the maintainer

- #188 (SEC-T01 adversarial containment; high priority; waived as RQ-14 for `0.2.0` and `0.2.1`), #176 (library API stability, MSRV, pre-releases and an MCP adapter),
  #246 (staged npm publishing) and #374 (sessions made in a packaged desktop client; the maintainer's five-minute check).
- Whether to move `next` ([L-108](known-limits.md#l-108)) and the first-day note for Yarn users.
- Ratifying or reversing the choices of #377, of the Reads change and of #392.
- The folder answer that differs by platform (`STORAGE_IO` on Windows, `INVALID_SOURCE` on Linux and macOS).
- RQ-05 stays `failed` for `0.2.1` ([`release-0.2.1.md`](release-0.2.1.md)); the maintainer may still waive it, knowing a waiver does not expire by itself.
- (Decided 2026-10-17: release branches replace the freeze of `main`, option B; `release.md` 6.8 and 6.18.) The release-branch ruleset of
  `release.md` 6.2 step 8 is the maintainer's setting to create before the first cut on a release branch.

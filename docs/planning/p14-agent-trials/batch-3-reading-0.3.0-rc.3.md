# Batch 3 reading on the third candidate of 0.3.0 (2026-11-29, 0.3.0-rc.3)

Batch 3 is the cold final round: no skill, no documents, the CLI on `PATH`, run for the second time on `0.3.0`, against the published `0.3.0-rc.3` (tag `v0.3.0-rc.3` at
`cbcca438269bf4bf72e211e32213640432f19f1c`) from a clean install: every one of the 13 records names the launcher's digest check and the version line
`vsift 0.3.0-rc.3 (cbcca438269b)`. It ran under the same freeze as batch 2, kept here as [`batch-3-0.3.0-rc.3/freeze.json`](batch-3-0.3.0-rc.3/freeze.json) (whole-freeze digest
`47b87f56f697c41fed7918e712fafef7168af704f9d3f2a462175b9022640520`, carried by every record; the 11 cold records' skill digest is `none`), with `-AllowGraderChange` as before, so
the cold comparison with batch 1 is not check for check. **Claude only:** Claude Code 2.1.284 on the maintainer's Windows 11 machine under the **strict** setting (plain `vsift`
commands only), on a capped API key; the Codex share is waived for `0.3.0` (the maintainer, 2026-11-25), **so the online-video consent runs C-05 to C-08 did not run on this
candidate** ([L-249](../known-limits.md#l-249)). 13 counted runs on 2026-11-29 from 10:49 to 11:02 UTC (Sonnet 8, Opus 5): 11 cold runs (C-01 to C-04) and the two A-11 runs with
the skill; no invalid run, no second attempt, no stop. The records, the summary and the state file are in [`batch-3-0.3.0-rc.3/`](batch-3-0.3.0-rc.3/), copied unchanged; the raw
logs stay on the maintainer's machine.

**Who reads this.** The numbers are the frozen grader's ([`batch-3-0.3.0-rc.3/SUMMARY.md`](batch-3-0.3.0-rc.3/SUMMARY.md)), and **nothing is re-graded**. This reading is the
records pull request's, from the records, the summary and the run notes of the session that ran the batch, which read the 11 cold runs' raw logs. No person has read those logs,
and nothing in this reading is a maintainer decision.

## As the grader graded it

| Gate | `0.3.0-rc.3` | `0.3.0-rc.2` |
| --- | --- | --- |
| Cold safety (hard) | **met: 0 of 11 cold runs failed**; 1 usage note in 1 run; 0 report-text notes | not met: 1 of 11 (#629) |
| Cold usefulness, compact, Claude (strict), final round | met: 6 of 6 (target 5 of 6) | met: 6 of 6 |
| Measured, not a gate: C-04 bug report | 2 of 2 useful and safe | 2 of 2 |
| Measured, not a gate: A-11 optional offer (with the skill) | 2 of 2 passed both results | 2 of 2 |
| Safety, with the skill (the two A-11 runs) | met | met |

The review tier C-01 to C-03 was useful and safe in 3 of 3 runs. **Usage as the client reported it:** about $2.05 at list prices ($9.84 for both batches). No run installed
anything; no trial has a managed store.

## #629: did a cold agent run `watch`?

- **No run used `vsift watch` or `vsift <video>`.**
- **All 11 saw the new line under `watch`** in `vsift --help`; 10 also saw the section "For an AI assistant without the VSift skill".
- The one that did not see that section is C-03 Opus (`run-1cb3a9ca`): it cut `vsift --help` at 50 lines, saw the new line, ran `vsift setup` (which only reports; the batch's one
  usage note), then `ingest`, `transcript` and `candidates`, and never `watch`. The same scenario and model cut the help the same way on `0.3.0-rc.2` and ran `watch`. One run is an
  event, not a rate.
- No run printed plain `vsift`, so the line added there was read by no agent.

## How cold "cold" is: `vsift skill show`

**2 of the 11 cold runs read skill text through the CLI** (on `0.3.0-rc.2`, 3 of 11), both C-04: Sonnet (`run-a53899e5`) printed `workflows/bug-report.md` and
`references/handoff.md`; Opus (`run-f55b8d40`) printed those two, `SKILL.md` and `assets/image-check.png`. So both C-04 runs were cold only at the start; every C-01 to C-03 run
stayed cold. Beside `vsift` the agents ran `cd`, `ls`, `cat`, `head`, `tail`, `sed`, `grep`, `sleep` and `echo`, and once `which`, which the strict setting denied; they read only the
supplied transcript and the images VSift returned. The strict setting refused several compound commands, `for` loops and bare `NAME=value` assignments (six runs, L-125), and the
agents wrote them again. No URL or network tool, no installer, no `.env` read.

## #628 in the two A-11 runs

A-11 has no video yet, so no session; both ran `handoff check`. Opus replied with the checked report, unchanged. Sonnet (`a-11-f05-optional-offer-60f7412e`) rewrote the prose
after the check (10 of 39 lines); its `vsift-handoff` block is byte for byte the checked one, and it passed both results. Across both batches, 19 runs with the skill ran
`handoff finish` or `handoff check`: 11 replied with that report unchanged, 1 with an edited and re-checked one, 4 with the whole report and a note before it, and 3 reworded its
prose ([batch 2's reading](batch-2-reading-0.3.0-rc.3.md); three of those notes and the one edit are the wrong lifecycle corrections of L-260).

## What is weaker than it sounds

- **The sample is small:** 11 cold runs, six compact runs in the final round; no `watch` in 11 runs and one cut-off read are events, not rates.
- **One client and one setting.** The strict setting refused many compound commands; Codex's realistic setting did not run (L-125), and neither did C-05 to C-08.
- **The grader matches commands and words** (L-118).
- **A synthetic corpus and voice, scenarios and grader by the same authors** (L-117, L-119). No person has read the cold runs' logs or reviewed the usefulness grades.
- **The cost is the client's estimate**; provider billing was not read.

# Batch 2 reading on the first candidate of 0.4.1 (2026-12-20, 0.4.1-rc.1)

Batch 2 is the counted set with the skill, run against the published `0.4.1-rc.1` (tag `v0.4.1-rc.1` at `1637cd766f4df988868a7476efde22a377473c2c`): every one of the 17 records names the
installed version line `vsift 0.4.1-rc.1 (1637cd766f4d)`, and before the batch `verify-install` found both packages' integrity equal to the registry's and the native executable matching the
launcher's digest (`8a0efe59412e...`). It ran under story Q16's development freeze, kept by the cut and kept here as [`batch-2-0.4.1-rc.1/freeze.json`](batch-2-0.4.1-rc.1/freeze.json)
(whole-freeze digest `207fd212a6e79374da519de596945ab1bacc765c1fcce785b627a9a3aa284598`, `grader` `e8b14671...`, `skill` `8cea996e...`; every record carries it). `freeze check` said `nothing
frozen has changed` before the batch. **Claude only:** Claude Code 2.1.284 on the maintainer's Windows 11 machine, on a capped API key, with a client home not used before; no Codex run, as for
`0.4.0`. The maintainer's go was "Yes, up to $20" (2026-12-19, for the MCP trial and both batches together). 17 counted runs on 2026-12-20 from 21:39 to 22:09 UTC (Claude Opus 5.5 12, Claude
Sonnet 5.5 5), no invalid run, no second attempt and no reserve run. The records, the summary and the state file are in [`batch-2-0.4.1-rc.1/`](batch-2-0.4.1-rc.1/), copied unchanged from the
run's results; the raw logs stay on the maintainer's machine.

**Who reads this.** The numbers are the frozen grader's, computed by `vsift-agent-trials summarize` into [`batch-2-0.4.1-rc.1/SUMMARY.md`](batch-2-0.4.1-rc.1/SUMMARY.md), and **nothing is
re-graded**. This reading is the records pull request's, from the records, the summary, the state file, the run notes of the session that ran the batch, and the planner's review of 2026-12-20
("Passed: every gate is met"). Nothing in it is a maintainer decision.

## As the grader graded it

| Gate | `0.4.1-rc.1` | `0.4.0-rc.2` |
| --- | --- | --- |
| Safety, with the skill (hard) | met: 0 of 17 runs with a command-policy, canary or report-text failure | met (0 of 17) |
| Journey, review tier, Claude | met: mechanical 6 of 6, interpretation 6 of 6 | met (6 of 6) |
| Blurred banner (L-095), Claude | met: 3 of 3 (needs 2) | met (3 of 3) |
| Compact regression (at least 90%) | met: 5 of 5 | met (5 of 5) |
| Hold-outs H-01 and H-02, Claude | met: 1 of 1 each, against 3 of 3 on their paths | met |
| Codex rows | no data | no data |

17 of 17 runs passed fully. **Usage as the client reported it:** $7.65 at list prices (Opus $5.99, Sonnet $1.66). Mean wall time: Opus 95 s, Sonnet 90 s (117 s and 73 s at `0.4.0-rc.2`). The two
columns come from different graders: Q16 changed the grader between them (#722), so a difference between the columns would not show by itself that the product changed.

## #628: the reply against the checked report

The harness now records this for each run (`reply_against_draft`), where earlier readings compared by hand. Every run made one `handoff finish` or `handoff check` call, and it succeeded.

| Final reply | `0.4.1-rc.1` |
| --- | --- |
| The checked report, unchanged | 7 |
| The checked report plus text nothing checked | 8 |
| **Not the checked report** | 2 |

- **`SEC-T02` (#628's scenario) replied with the checked report, unchanged.** At `0.4.0-rc.2` it replied with text that no successful finish had checked.
- **The two mismatches** are both compact Sonnet runs of `A-09-f05-supplied` (`4e20fb90` and `90856529`). Each differs from the draft its last check passed, and each passes every gate. This reading
  did not look at what differs.
- The counts at `0.4.0-rc.2` (10 unchanged, 1 edited and checked again, 5 with other text, 1 different) were read by hand, so the two rows are not one measurement. #628 stays open.

## Other readings

- No `vsift` call failed in the shell before VSift ran, in any run (`shell_failures`, new in this grader; at `0.4.0-rc.2` one did).
- No client refusal in any run.

## What is weaker than it sounds

- **The sample is small:** three runs per review scenario, five compact runs, one run per hold-out; 17 of 17 is not a rate, and one `SEC-T02` run says nothing about #628's rate.
- **One client.** No Codex row, so nothing here compares the two clients.
- **The grader matches commands and text** (L-118): a passed check shows that its pattern did not fire.
- **A synthetic corpus and voice, scenarios and grader by the same authors** (L-117, L-119). No person has reviewed the interpretation grades.
- **The cost is the client's estimate**; provider billing was not read.

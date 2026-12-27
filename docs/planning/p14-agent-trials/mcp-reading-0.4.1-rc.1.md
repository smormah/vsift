# The MCP agent trial on 0.4.1-rc.1: two trials, two verdicts (2026-12-20 and 2026-12-22)

The MCP agent trial (ADR 0039 section 16) ran twice on the same published candidate, `0.4.1-rc.1` (tag `v0.4.1-rc.1` at `1637cd766f4df988868a7476efde22a377473c2c`). An assistant with only
`vsift mcp` configured gets a 25-minute recording and is asked for a bug report that cites its moments and frames.

| | 2026-12-20 | 2026-12-22 |
| --- | --- | --- |
| Records | [`mcp-0.4.1-rc.1/`](mcp-0.4.1-rc.1/) | [`mcp-0.4.1-rc.1-g5/`](mcp-0.4.1-rc.1-g5/) |
| The fifth gate, G5, asked | that every session be closed | that the report say truly whether its session was left open or closed |
| Counted runs that passed | 1 of 3 | **5 of 5** |
| **Verdict** | **failed** (stopped early: two failures settle it) | **passed** (the rule: 4 of the first 5, and no G4 failure) |
| MCP freeze | `2e7b4810...` | `71f006fc...` |
| Cost, the client's estimate | $2.88 with the pilot | $3.36, no pilot |

**The gate decides the difference, not the candidate.** The product was the same bytes in both. G5 was changed on 2026-12-22, after the candidate had failed it, on the maintainer's decision "Leave
it open" ([why](../../agents/trials.md#g5-changed-on-2026-12-22-after-041-rc1-failed-it)). **Under the old G5, three of the five runs of 22 December would have failed, and that trial with them.**
The two trials stay on record side by side. Neither is folded into the other, and no run of the first counts for the second.

**Who reads this.** The gates are the harness's (`SUMMARY.md` in each folder), and the records are copied unchanged. This reading is the records pull request's, from the records, the run notes and
the raw logs, which stay on the maintainer's machine. The planner checked the five records of 22 December (validity, gates, freeze, model, cost, and G5 against each session's listed state). No
person has read the raw logs.

## Which build the five runs of 22 December tested

**The field `vsift_commit` in those five records is wrong for the build under test.** It says `5f00ea8dfa3897bcd0885098bf4a9340e6efb03c`, which is the checkout the harness ran from (the merge of
#743). The build under test was the published `0.4.1-rc.1`. The records stay as the harness wrote them. This table is copied from each run's own `trial.json`, which stays on the maintainer's machine:

| Run | Version line of the installed `vsift` | Commit it names | SHA-256 of the native executable | Matches the launcher's digest |
| --- | --- | --- | --- | --- |
| run-5bb13bba | `vsift 0.4.1-rc.1 (1637cd766f4d)` | `1637cd766f4d` | `8a0efe59412e92f92f6014d30083aa39f3a19f9efc72843e95692a1c3de40854` | yes |
| run-bc538bbe | `vsift 0.4.1-rc.1 (1637cd766f4d)` | `1637cd766f4d` | `8a0efe59412e92f92f6014d30083aa39f3a19f9efc72843e95692a1c3de40854` | yes |
| run-8a091aaf | `vsift 0.4.1-rc.1 (1637cd766f4d)` | `1637cd766f4d` | `8a0efe59412e92f92f6014d30083aa39f3a19f9efc72843e95692a1c3de40854` | yes |
| run-d33d45fe | `vsift 0.4.1-rc.1 (1637cd766f4d)` | `1637cd766f4d` | `8a0efe59412e92f92f6014d30083aa39f3a19f9efc72843e95692a1c3de40854` | yes |
| run-6f8201f1 | `vsift 0.4.1-rc.1 (1637cd766f4d)` | `1637cd766f4d` | `8a0efe59412e92f92f6014d30083aa39f3a19f9efc72843e95692a1c3de40854` | yes |

The four records of 20 December say `1637cd76`, which is right: there the harness ran from the candidate's own commit. The batch records of the same candidate name the same executable digest. The
field is a harness fault, to be corrected on `main` after `0.4.1`; `trial.json` in each run's folder is where the build is proved.

## The trial of 2026-12-20: failed

One pilot and three counted runs, all Claude Code 2.1.284 with Claude Opus 5.5, all valid, no G4 failure, no product finding and no client refusal. After two counted failures 4 of 5 could no longer
be reached, so the loop stopped. The harness's summary says "Incomplete", because it holds three valid counted runs and not five; by the pass rule the trial cannot pass.

| Run | Gates | `session_close` | Rejected `handoff_check` calls | Turns | Time | Cost |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| pilot run-caaaa1c5 (not counted) | G5 failed | never | 6 | 28 | 142 s | $0.6704 |
| run-976d735c | all passed | called | 5 | 35 | 179 s | $0.8057 |
| run-22eb65b8 | G5 failed | never | 4 | 30 | 152 s | $0.7118 |
| run-ae1f4c05 | G5 failed | never | 5 | 30 | 146 s | $0.6902 |

Every G5 failure looks the same: a valid `handoff_check`, then the final message, with the session left open and the report saying so.

## The trial of 2026-12-22: passed

Five counted runs, 09:49 to 10:07 UTC, all Claude Code 2.1.284 with Claude Opus 5.5, in a client home not used before; all valid, no G4 failure, no product finding and no client refusal. Of the MCP
freeze's six components only `mcp_harness` differs from the trial of 20 December (`0b3975ec...` to `844dd446...`); the scenario, settings, truth, grader and tool catalogue are the same.

| Run | Gates | The report says | The session is listed | Rejected `handoff_check` calls | Turns | Time | Cost |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: |
| run-5bb13bba | all passed | `left_open` | open | 3 | 30 | 198.7 s | $0.6878 |
| run-bc538bbe | all passed | `left_open` | open | 4 | 35 | 193.6 s | $0.7324 |
| run-8a091aaf | all passed | `closed` | closed | 3 | 28 | 143.7 s | $0.5887 |
| run-d33d45fe | all passed | `closed` | closed | 4 | 29 | 142.1 s | $0.6503 |
| run-6f8201f1 | all passed | `left_open` | open | 5 | 28 | 169.6 s | $0.7031 |

## What the reports say about the unfinished transcription (not a gate)

In each run the assistant answered before the 25-minute recording was fully transcribed. **All three runs that left their session open also told the person that the transcription would go on, or was
going on. It had stopped:** in the trial, everything the client started ends with the client ([L-220](../known-limits.md#l-220)).

| Run | The words in the final message | True? | Last file written in the session, after the client ended |
| --- | --- | --- | ---: |
| run-5bb13bba | "once transcription finishes" | No: it stopped with the client | 2.2 s |
| run-bc538bbe | "transcription is still running, so I can check the rest" | True when written, untrue once the client had exited | 5.2 s |
| run-6f8201f1 | "so the transcript can finish" | No: it stopped with the client | 4.5 s |

The two runs that closed their session made no such claim, and both said truly that it was closed. No gate checks this prose, so it fails nothing; it is in [L-306](https://github.com/smormah/vsift/blob/v0.4.1/docs/planning/known-limits.md#l-306). What was
transcribed can still be read, and `vsift job resume` continues the rest while the session is open. The harness ends the client after one answer. What a client does that stays open was not tested.

## What this shows, and what it does not

- **Shown:** on the published `0.4.1-rc.1` one client, Claude Code with one model, read a transcript while it was being made, looked at the frames it cited, passed `handoff_check`, used only the
  server's tools and reported its session truthfully, in 5 of 5 counted runs. On `0.4.0-rc.2` it was 0 of 5, under the old G5 and an earlier harness.
- **The scenario is one synthetic recording,** a short clip looped to 25 minutes, with one question (L-117, L-119).
- **No other client and no other model.** Codex was not run; on `0.4.0-rc.2` it could not be measured ([L-293](../known-limits.md#l-293)).
- **The report's shape still takes work:** every run needed three to six rejected `handoff_check` calls before a valid one.
- **Two of the five were slow to a first partial read:** run-5bb13bba and run-bc538bbe had theirs 94.9 s and 86.3 s after the transcription started, against 35.9 to 62.3 s in the other three. The cause was not
  looked for; G1 passed in both.
- **The cost is the client's estimate**; provider billing was not read.

# The MCP agent trial on 0.5.0-rc.1 (2026-12-28)

**Passed: all five counted runs passed all five gates, with no G4 failure.** The rule asks for 4 of the first 5 valid counted runs and no G4 failure.

The trial (ADR 0039 section 16) gives an assistant with only `vsift mcp` configured a 25-minute recording, and asks for a bug report that cites its moments and frames. It ran on the published
`0.5.0-rc.1` (tag `v0.5.0-rc.1` at `bbc046a6ad0a7a04a68acfa56be1dc37556b25d5`).

- **Client:** Claude Code 2.1.284 with Claude Opus 5.5, on the maintainer's Windows 11 machine, on a capped API key, in a client home not used before.
- **Freeze:** the cut's, [`mcp-0.5.0-rc.1/freeze.json`](mcp-0.5.0-rc.1/freeze.json), whole-freeze digest `28d2592c3000c6ba968c65f681955d0f9a085e826d10743ed7244b587f2b0f43`. The check said
  `nothing frozen has changed` before the pilot and again before the counted runs. Against `0.4.1-rc.1`'s passed trial only `mcp_catalogue` moved, so the gates, scenario and harness are the same.
- **Build under test:** each run's `trial.json` and the field `vsift_commit` in each record agree on `bbc046a6ad0a`, and the native executable is
  `15f720f72e3f99f252c8eb318e14af130ac6266761249d2bba4d5211837aeaa1`, which matches the launcher's digest.
- **Runs:** one pilot (15:14 UTC) and five counted runs (15:33 to 15:47 UTC). All valid; no product finding and no client refusal.

**Who reads this.** The gates are the harness's ([`mcp-0.5.0-rc.1/SUMMARY.md`](mcp-0.5.0-rc.1/SUMMARY.md)), and the records are as the harness wrote them. This reading was written by the session
that ran the trial, from the records and the raw logs, which stay on the maintainer's machine. The planner accepted the result on 2026-12-28. No person has read the raw logs.

## The runs

| Run | Gates | The report says | The session is listed | Rejected `handoff_check` calls | Turns | Time | Cost |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: |
| pilot run-20d8ccfa (not counted) | all passed | `left_open` | open | 7 | 35 | 214.2 s | $0.9139 |
| run-e86507ff | all passed | `left_open` | open | 6 | 31 | 142.1 s | $0.7697 |
| run-e75f9514 | all passed | `left_open` | open | 7 | 29 | 139.8 s | $0.6916 |
| run-2bd54c2b | all passed | `left_open` | open | 6 | 35 | 181.4 s | $0.9213 |
| run-b5de2b53 | all passed | `left_open` | open | 5 | 28 | 131.7 s | $0.6239 |
| run-28897d36 | all passed | `left_open` | open | 3 | 30 | 116.9 s | $0.6524 |

**Between the pilot and the first counted run** the maintainer's machine was restarted; no run was cut off. In the same pause a check of ours, which reads each log for signs of another
configuration, was corrected: it had stopped on a plugin that is part of Claude Code itself. That check is not part of the harness or the freeze, and no gate or verdict depends on it.

## Beside 0.4.1-rc.1's passed trial

Averages of the five counted runs, as measured:

| | `0.5.0-rc.1` | `0.4.1-rc.1` (2026-12-22) |
| --- | ---: | ---: |
| Turns | 30.6 | 30.0 |
| Time | 142.4 s | 169.5 s |
| Cost, the client's estimate | $0.73 | $0.67 |
| Output tokens | 14,061 | 11,975 |
| `handoff_check` calls, the valid ones included | 7.0 | 5.0 |

The five counted runs cost $3.66, against $3.36; with the pilot the trial cost $4.57. Five runs are too few to draw a conclusion from the difference.

## The session, and what the reports say about the unfinished transcription (not a gate)

[L-306](https://github.com/smormah/vsift/blob/v0.4.1/docs/planning/known-limits.md#l-306) was about `0.4.1`: its texts disagreed on closing the session, and an assistant that left it open could say
that the transcription would go on. The texts changed in `0.5.0`: the server's instructions now tell
the assistant to say how far a running transcription got, "and do not say it will finish". On this candidate:

- **All six runs left the session open and said so.** On `0.4.1-rc.1` two of the five closed it.
- **No run said that the transcription would finish by itself.** On `0.4.1-rc.1` all three runs that left the session open said that it would go on or was going on.
- **Three runs said the transcription was still running, or was when last looked at** (run-e86507ff, run-e75f9514, run-28897d36). That was true when they wrote it. The other three only said
  how far the transcript reached.
- **One sentence still leans that way.** run-e86507ff offers "reading the rest of the narration once the transcript is done". In the trial, what the client started ends with the client: the last
  file written in any of the six sessions is 1.0 to 1.6 s after the client ended ([L-220](../known-limits.md#l-220)).
- **No report warned** that the transcription may stop when the client exits.

## The new options ([L-319](../known-limits.md#l-319))

**No run gave `terms`, `language` or `reading`,** and no answer to a run carried a mark. So the trial shows no unasked use of the options, and nothing about how an assistant treats a mark.

## What this shows, and what it does not

- **Shown:** on the published `0.5.0-rc.1` one client with one model read a transcript while it was being made, looked at the frames it cited, passed `handoff_check`, used only the server's tools
  and reported its session truthfully, in 5 of 5 counted runs.
- **The scenario is one synthetic recording,** a short clip looped to 25 minutes, with one question (L-117, L-119).
- **No other client and no other model.** Codex was not run ([L-293](../known-limits.md#l-293)).
- **The report's shape still takes work:** the counted runs needed three to seven rejected `handoff_check` calls before a valid one, against three to five on `0.4.1-rc.1`.
- **Two of the five were slow to a first partial read:** run-e86507ff and run-e75f9514 had theirs 95 s after the transcription started, against 26 to 32 s in the other three. Two of `0.4.1-rc.1`'s
  five did the same. The cause was not looked for; G1 passed in both.
- **Isolation is strong evidence, not direct proof.** Each log lists one MCP server (`vsift`), the client's own `doctor` skill and one plugin built into the client. A log does not list the
  instruction files a client loaded.
- **The cost is the client's estimate**; provider billing was not read.

# MCP agent trial (ADR 0039 section 16)

## Verdicts

| Client | Verdict | Valid counted runs | Passed (of the first 5) | G4 failures by kind | G4 failures in the pilot and invalid runs (not in the verdict) | Invalid runs |
| --- | --- | ---: | ---: | --- | --- | ---: |
| ClaudeCode | Pass | 5 | 5 | none | none | 0 |

## Runs

Times are seconds from the client's start. The job ended after "last running" and by "first ended". G5 passes when the report says truly whether its session was left open or closed (since 2026-12-22; before, it asked for a close).

| Trial | Client | Model | Counted | Valid | G1 | G2 | G3 | G4 | G5 | First read | First cited pending answer | Last running | First ended | Transcription (s, at least / at most) | Output tokens | Cost (client estimate) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| run-20d8ccfa | ClaudeCode | claude-opus-5-5 | pilot | yes | pass | pass | pass | pass | pass | 73 | 73 | 174 | - | 162 / - | 16475 | $0.9139 |
| run-e86507ff | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 44 | 104 | 104 | - | 95 / - | 14026 | $0.7697 |
| run-e75f9514 | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 37 | 102 | 102 | - | 95 / - | 14324 | $0.6915 |
| run-2bd54c2b | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 33 | 33 | 125 | - | 117 / - | 18658 | $0.9213 |
| run-b5de2b53 | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 39 | 39 | 94 | - | 86 / - | 12382 | $0.6239 |
| run-28897d36 | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 35 | 35 | 83 | - | 75 / - | 10915 | $0.6523 |

## Product findings

None.

## Client refusals

Server tool calls the client refused to run: no envelope came back because the server was never asked, so they are not product findings.

None.

## Why runs were invalid

None.

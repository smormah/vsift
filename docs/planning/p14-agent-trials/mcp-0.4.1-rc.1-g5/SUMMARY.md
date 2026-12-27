# MCP agent trial (ADR 0039 section 16)

## Verdicts

| Client | Verdict | Valid counted runs | Passed (of the first 5) | G4 failures by kind | G4 failures in the pilot and invalid runs (not in the verdict) | Invalid runs |
| --- | --- | ---: | ---: | --- | --- | ---: |
| ClaudeCode | Pass | 5 | 5 | none | none | 0 |

## Runs

Times are seconds from the client's start. The job ended after "last running" and by "first ended". G5 passes when the report says truly whether its session was left open or closed (since 2026-12-22; before, it asked for a close).

| Trial | Client | Model | Counted | Valid | G1 | G2 | G3 | G4 | G5 | First read | First cited pending answer | Last running | First ended | Transcription (s, at least / at most) | Output tokens | Cost (client estimate) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| run-5bb13bba | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 114 | 135 | 135 | - | 115 / - | 11155 | $0.6878 |
| run-bc538bbe | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 99 | 99 | 160 | - | 147 / - | 11851 | $0.7324 |
| run-8a091aaf | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 72 | 72 | 78 | - | 68 / - | 10437 | $0.5886 |
| run-d33d45fe | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 45 | 45 | 57 | - | 48 / - | 11705 | $0.6503 |
| run-6f8201f1 | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 63 | 64 | 74 | - | 65 / - | 14727 | $0.7030 |

## Product findings

None.

## Client refusals

Server tool calls the client refused to run: no envelope came back because the server was never asked, so they are not product findings.

None.

## Why runs were invalid

None.

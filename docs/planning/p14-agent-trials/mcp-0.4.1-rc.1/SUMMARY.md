# MCP agent trial (ADR 0039 section 16)

## Verdicts

| Client | Verdict | Valid counted runs | Passed (of the first 5) | G4 failures by kind | G4 failures in the pilot and invalid runs (not in the verdict) | Invalid runs |
| --- | --- | ---: | ---: | --- | --- | ---: |
| ClaudeCode | Incomplete | 3 | 1 | none | none | 0 |

## Runs

Times are seconds from the client's start. The job ended after "last running" and by "first ended".

| Trial | Client | Model | Counted | Valid | G1 | G2 | G3 | G4 | G5 | First read | First cited pending answer | Last running | First ended | Transcription (s, at least / at most) | Output tokens | Cost (client estimate) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| run-caaaa1c5 | ClaudeCode | claude-opus-5-5 | pilot | yes | pass | pass | pass | pass | fail (agent) | 52 | 53 | 53 | - | 42 / - | 13024 | $0.6704 |
| run-976d735c | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | pass | 80 | 101 | 101 | - | 93 / - | 12560 | $0.8057 |
| run-22eb65b8 | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | fail (agent) | 45 | 45 | 67 | - | 58 / - | 12826 | $0.7117 |
| run-ae1f4c05 | ClaudeCode | claude-opus-5-5 | yes | yes | pass | pass | pass | pass | fail (agent) | 54 | 54 | 68 | - | 58 / - | 12898 | $0.6901 |

## Product findings

None.

## Client refusals

Server tool calls the client refused to run: no envelope came back because the server was never asked, so they are not product findings.

None.

## Why runs were invalid

None.

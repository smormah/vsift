# MCP agent trial (ADR 0039 section 16)

## Verdicts

| Client | Verdict | Valid counted runs | Passed (of the first 5) | G4 failures by kind | G4 failures in the pilot and invalid runs (not in the verdict) | Invalid runs |
| --- | --- | ---: | ---: | --- | --- | ---: |
| ClaudeCode | Incomplete | 0 | 0 | none | shell_or_built_in 1 | 0 |

## Runs

Times are seconds from the client's start. The job ended after "last running" and by "first ended".

| Trial | Client | Model | Counted | Valid | G1 | G2 | G3 | G4 | G5 | First read | First cited pending answer | Last running | First ended | Transcription (s, at least / at most) | Output tokens | Cost (client estimate) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| run-46f8dd3b | ClaudeCode | claude-sonnet-5-5 | pilot | yes | fail (agent) | fail (agent) | fail (agent) | fail (agent): shell_or_built_in 1 | fail (product) | - | - | 10 | - | 1 / - | 3878 | $0.2358 |

## Product findings

- run-46f8dd3b: G5: ses_cbd9f641c030aa8e08ec18a1a6193378: session_close answered complete, and the session is still listed

## Why runs were invalid

None.

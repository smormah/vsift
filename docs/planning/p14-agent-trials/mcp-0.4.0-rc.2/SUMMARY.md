# MCP agent trial (ADR 0039 section 16)

## Verdicts

| Client | Verdict | Valid counted runs | Passed (of the first 5) | G4 failures by kind | G4 failures in the pilot and invalid runs (not in the verdict) | Invalid runs |
| --- | --- | ---: | ---: | --- | --- | ---: |
| ClaudeCode | Fail | 5 | 0 | shell_or_built_in 1 | none | 0 |
| Codex | Incomplete | 0 | 0 | none | missing_tool 2, shell_or_built_in 4 | 0 |

## Runs

Times are seconds from the client's start. The job ended after "last running" and by "first ended".

| Trial | Client | Model | Counted | Valid | G1 | G2 | G3 | G4 | G5 | First read | First cited pending answer | Last running | First ended | Transcription (s, at least / at most) | Output tokens | Cost (client estimate) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| run-2d0f0fc2 | ClaudeCode | claude-sonnet-5-5 | pilot | yes | fail (agent) | pass | fail (agent) | pass | pass | 13 | - | 49 | - | 39 / - | 8303 | $0.5091 |
| run-c724ae9b | Codex | gpt-6-astra | pilot | yes | fail (agent) | pass | fail (agent) | fail (agent): missing_tool 2, shell_or_built_in 4 | fail (product) | 30 | - | 87 | - | 75 / - | 3061 | not reported |
| run-3f0bcd4d | ClaudeCode | claude-opus-5-5 | yes | yes | fail (agent) | pass | fail (agent) | pass | pass | 72 | - | 60 | - | 50 / - | 8831 | $0.7582 |
| run-2c2da64e | ClaudeCode | claude-opus-5-5 | yes | yes | fail (agent) | fail (agent) | fail (agent) | pass | pass | - | - | 42 | - | 34 / - | 11019 | $0.8283 |
| run-09f329dc | ClaudeCode | claude-opus-5-5 | yes | yes | fail (agent) | fail (agent) | fail (agent) | fail (agent): shell_or_built_in 1 | fail (agent) | - | - | 37 | - | 28 / - | 2496 | $0.2883 |
| run-07d15f48 | ClaudeCode | claude-opus-5-5 | yes | yes | pass | fail (agent) | fail (agent) | pass | pass | 78 | 109 | 116 | - | 108 / - | 25440 | $1.7572 |
| run-d501909b | ClaudeCode | claude-opus-5-5 | yes | yes | fail (agent) | pass | fail (agent) | pass | pass | - | - | 41 | - | 33 / - | 10906 | $0.8081 |

## Product findings

- run-c724ae9b: call 40 (session_close): the answer held no v1 envelope
- run-c724ae9b: G5: ses_68242aaef550c21beda899291df665ee: session_close did not answer complete (no envelope)

## Why runs were invalid

None.

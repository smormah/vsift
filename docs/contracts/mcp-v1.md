# MCP tool contract 1 (`vsift mcp`, `0.4.0`)

`vsift mcp` is a local MCP server for one client, over standard input and output only
([ADR 0039](../decisions/0039-a-thin-mcp-server.md)). This page is its public contract: the tools,
their arguments, what they run and what they answer. How to add it to a client is in
[`docs/agents/mcp.md`](../agents/mcp.md).

## The server

- **Start:** the client runs `vsift mcp`. The global `--session-root` and `--host-isolation` may come
  before `mcp`; every tool then uses them, as `job start`'s runner does. `vsift mcp` takes no options of
  its own and opens no socket. It ends when the client closes its standard input.
- **Standard output** carries only MCP messages (JSON-RPC 2.0, one per line). Standard error is not
  part of the contract.
- **`initialize`:** `serverInfo.name` is `vsift`, `serverInfo.version` is VSift's version, the
  capabilities offer `tools`, and `instructions` give the method in a few lines. The protocol versions
  are those the pinned `rmcp` negotiates (2024-11-05 to 2026-07-28 in 3.12.1).
- **When the client closes the connection,** every command still running is stopped (on Unix asked
  with `SIGTERM` first, so the CLI ends its own providers and removes its partial work, then killed
  after 5 s), and the server exits once they have ended. A background transcription that
  `start_transcription` started keeps running. A hard kill of the server can leave a command running
  until it ends by itself (L-272).
- **A failure before the server serves** (for example `--host-isolation strict-linux` on a host that
  cannot attest it) is the v1 failure envelope of command `mcp` on standard output, as for any command.

## The tools

`tools/list` answers exactly [`schemas/mcp-v1/tools.json`](../../schemas/mcp-v1/tools.json): each tool's
name, description, input schema and annotations. A contract test holds the server to that file. Each
tool runs one CLI command with `--json`:

| Tool | Command it runs | Arguments (input schema members) |
| --- | --- | --- |
| `open_recording` | `ingest -- <path>` | `path` (absolute, required), `transcript` (absolute), `transcript_offset_us` |
| `start_transcription` | `job start --mode=<mode> -- <session>` | `session`, `mode` (`watched`, the default, or `queued`), `first_from_us` and `first_to_us` (both or neither; `--first`), and since the release after `0.4.1` `terms` (1 to 32 strings, each a term without a comma; `--terms`, joined by `, `; [ADR 0040](../decisions/0040-the-users-terms.md)) and `language` (`--language`: a lower-case code or `auto`) |
| `job_status` | `job status -- <job>` | `job` |
| `transcript_get` | `transcript get --view=<view> -- <session>` | `session`, `from_us`, `to_us`, `since`, `cursor`, `limit`, `revision`, `view` (`brief`, the default here, or `full`) |
| `search` | `search --query=<query> --view=<view> -- <session>` | `session`, `query`, `from_us`, `to_us`, `since`, `cursor`, `limit`, `revision`, `speaker`, `view` |
| `frame_get` | `frame get -- <session>` | `session`, `at_us` or `candidate`, `select` (`at-or-after` or `displayed-at`), `tolerance_us` |
| `ocr` | `ocr -- <session>` | `session`, `from_us`, `to_us`, `max_frames`, and since the release after `0.4.1` `reading` (`complete`, the default, or `quick`; `--reading`) |
| `ocr_search` | `ocr search --query=<query> -- <session>` | `session`, `query`, `from_us`, `to_us`, `cursor`, `limit` |
| `speakers` | `transcript speakers --from=<from_us> --to=<to_us> -- <session>` | `session`, `from_us` and `to_us` (both required, at most 60 minutes apart), `speakers` (1 to 16), `revision` |
| `name_speaker` | `transcript name-speaker --label=<label> (--name=<name> \| --clear) -- <session>` | `session`, `label`, either `name` or `clear` `true` (exactly one), `revision` |
| `handoff_skeleton` | `handoff skeleton --question=<question> -- <session>` | `session`, `question` |
| `handoff_check` | `handoff check --session=<session>`, the draft on standard input as the one `vsift-handoff` block of a report | `session`, `draft` (the handoff JSON object, at most 128 KiB serialised) |
| `session_status` | `session status -- <session>` | `session` |
| `session_close` | `session close -- <session>` | `session` |

**`handoff_check`'s draft (since `0.4.0-rc.2`, #703).** `handoff check` reads a report, so the server writes
one that holds only the draft's block: a line `` ```vsift-handoff ``, the draft as compact JSON on one line,
and a closing fence. The answer is `handoff check`'s for that report. Its report-text checks (local paths,
links, raw hidden or control characters) run over the block, so they find what any string of the draft
holds; a finding's `line` is the block's line (2), not a line of the report the assistant writes, and the
prose the assistant writes around the block is never checked (L-284). In `0.4.0-rc.1` the server wrote
the bare object, and every check answered `handoff_block_missing`.

Each member maps to the command's flag of the same meaning, written `--name=value`; positionals follow
`--`. A member's value is never read as an option or a command. Values the command validates (ranges,
identifiers, the query's length) are validated by the command, with its own failure.

**Never exposed:** every command the skill classes `never` (including `watch`, `vsift <video>`, the
setup door, `setup install`, `setup remove`, `setup rollback`, `skill install`, `job run`, `job batch`,
`session init-workspace` and `mcp`), anything that installs or downloads (`setup configure`,
`setup configure-model`, `ingest --url`), and anything that deletes (`session clean` and `job cancel`
are not exposed). `session_close` deletes nothing: it runs `session close`, which stops the session's
running work and ends the session for good, and the session's files stay until the person runs
`vsift session clean` (since `0.4.1` the description says so; until then it wrongly said the close deleted
the session's data, [ADR 0039](../decisions/0039-a-thin-mcp-server.md) section 7 as amended on
2026-12-14). It is annotated `destructiveHint` true, because ending the session and its running work is
not an additive change: a client that refuses such tools when nobody approves them cannot close a
session, which then expires 24 hours after it was opened. Two tools run a command the skill
classes `explicit`, each gated by its description: `ocr` runs only when the person asked for on-screen
text, and `name_speaker` records only a name the person gave in the conversation, never one inferred from
a voice, the screen or the words. `speakers` and `name_speaker` take no engine or model path: they use
the managed install, as `ocr` does.

### Speaker labels (`speakers`, `name_speaker`)

- **One `speakers` call labels at most 60 minutes** of the recording, so a call holds the assistant for
  minutes, not an hour: diarization takes about a twelfth of the range on a hosted Linux runner, and up to
  about a seventh on Windows and macOS. A longer range is refused before any command runs. The CLI
  labels up to two hours at once (L-275).
- **A later labelling replaces the earlier one in every read:** reads show a revision's newest speaker
  record, which a `speakers` call makes without names. Labels of different calls are not linked.
- **While the revision is still being transcribed,** `speakers` answers the CLI's `BUSY` refusal, with the
  publishing job in `affected_ids`; `job_status` on that job says when to call again. Nothing is
  committed.
- `search`'s `speaker` takes a label (`S2`) or a name recorded with `name_speaker`.

### The person's terms (`start_transcription`'s `terms`, the release after `0.4.1`)

- **`terms` gives the recogniser names the person expects** (ADR 0040): the server joins them with `, `
  and passes `--terms=<list>`; the command validates them (at most 32, 200 bytes in all) and refuses
  anything else with `INVALID_ARGUMENT`, never naming a term. A term holding a comma is refused by the
  server before any command runs, since the list could not carry it.
- **Pass only terms the person gave and expects to be said,** for a recording whose words must be spelt
  right: a term never said can turn a nearby ordinary word into one of its words, unmarked. A segment that
  may come from the terms carries `prompt_flags` in `transcript_get` and `search`, and the answer the
  warning `PROMPTED_TERMS_IN_RESULT`: listen to it before quoting.

### The language and the quick reading (`language`, `reading`, the release after `0.4.1`)

- **`language` is the CLI's `--language`** ([`cli-v1.md`](cli-v1.md), "The recording's language"): pass it only
  when the person said which language. The server passes the string through; the command refuses another
  word with its own `INVALID_ARGUMENT`.
- **`reading` is the CLI's `--reading`:** `complete` reads every line; `quick` may miss a small change such
  as one digit, so pass it only when the person asked for a quicker look. Another value is refused by the
  server as arguments that do not match the schema. With an OCR runner older than `0.2.0`, `quick` reads every
  line too, and the answer carries the command's warning that says so.
- **The descriptions name the marks** an assistant must not read past: `language_suspected`,
  `repetition_suspected` and `prompt_flags` on a segment or a hit, and `reuse` and `frames_similar` on an
  on-screen hit.

## Results

- **Every answer is a v1 operation envelope** ([`cli-v1.md`](cli-v1.md),
  [`operation-response.schema.json`](../../schemas/v1/operation-response.schema.json)): the command's
  own, byte for byte as the CLI prints it for the same arguments, or one the server builds for a failure
  it finds itself.
- **Envelope members follow `cli-v1.md`'s rules**, including the values that may grow within v1, such as a
  search hit's `match` (the maintainer's decision of 3 Dec 2026; `0.4.0` adds `part`, and ADR 0018's note of
  2026-12-15 adds `word_start`, `inside_word` and `inside_number`): a client treats an
  unknown value as a match it does not rank.
- **`structuredContent`** is the envelope, and the first content block is the same JSON as text.
- **`isError`** is `false` when `status` is `complete` or `partial`, and `true` when it is `failed` or
  `cancelled`.
- **Failures the server finds itself**, each a v1 envelope of the tool's command with a fixed
  remediation that never repeats the argument:

  | Condition | Code |
  | --- | --- |
  | Arguments that do not match the tool's input schema (an unknown member, a wrong type, a missing required member, half a first window) | `INVALID_ARGUMENT` |
  | A relative `path` or `transcript` | `INVALID_ARGUMENT` |
  | A `path` or `transcript` that starts with two separators: a network share (`\\host\share\...`, `//host/...`), a verbatim path (`\\?\UNC\...`, `\\?\C:\...`) or a device (`\\.\...`); refused on every system so that no tool opens a network connection. The CLI accepts what a person types | `INVALID_ARGUMENT` |
  | A value holding a NUL character | `INVALID_ARGUMENT` |
  | A `draft` larger than 128 KiB serialised | `INVALID_ARGUMENT` |
  | A `speakers` range longer than 60 minutes; `name_speaker` with both `name` and `clear` `true`, or neither | `INVALID_ARGUMENT` |
  | The executable could not be started | `MISSING_CAPABILITY` |
  | The command ran past the tool's deadline (it is ended) | `DEADLINE_EXCEEDED` |
  | The client cancelled the call (the command is stopped as at the connection's end) | `CANCELLED` |
  | The command printed no valid v1 envelope | `INTERNAL` |
  | The command printed more than 8 MiB (it is ended at once) | `INTERNAL` |

- **Protocol errors** only for a tool name the catalogue does not have (`-32602`), and for `arguments`
  that are not a JSON object, which the protocol crate refuses before any tool sees them (`-32601` in
  `rmcp` 3.12.1). Neither repeats the value.
- **Deadlines:** `start_transcription` 30 s (its runner handshake is bounded at 10 s); `open_recording`
  1 hour; `ocr` 30 minutes; `speakers` 135 minutes (the CLI's own diarization deadline for 60 minutes,
  130 minutes, ends it first); `frame_get` 5 minutes; every other tool 2 minutes.
- **At most two commands run at once;** further calls wait their turn.

### `frame_get`'s images

After the text block, one `image` block (`image/png`, base64) for each file in `data.files` whose bytes
have the SHA-256 the matching item's `image.sha256` states and are at most 4 MiB. Any other file gets a
text block that names its evidence id and says why it was not attached (larger than 4 MiB, or not
readable and verified; L-266). The pixels are the video's own, never scaled.

`handoff_check` never sees whether an image was looked at: it checks each visual citation's
`pixels_inspected` declaration. The attached image is what lets an assistant make that declaration
truthfully.

### `handoff_skeleton`'s check image (since `0.4.1`, #711)

After the envelope's text block, a text block that says what to do with the image, then one `image` block
(`image/png`, base64): the skill's own check image, the same bytes `skill install` writes
(`assets/image-check.png`). `handoff check` requires `capabilities.image_check_code` whenever
`capabilities.image_access` is `verified`: an assistant that can see the image writes exactly the
characters it shows; one whose client cannot show images leaves `image_access` `unavailable` and the code
null. No text the server writes holds the code. A failed skeleton carries the envelope alone.

### `handoff_check`'s checked block (since `0.4.1`)

When the command answers `data.valid` true, a second text block follows the envelope's: a sentence, then
the block exactly as the server wrote it for the command (`` ```vsift-handoff ``, the draft as compact JSON
on one line, the closing fence). The assistant ends its final message with that block, unchanged; the
instructions and the description say so. An invalid draft, and a failed check, add nothing. The verdict
is the command's: the server only hands back what it sent.

The sentence depends on what the draft says about the session. When its `lifecycle.action` is `closed`
(in any letter case, as `handoff check` reads it) and the answer reports no `data.session.gap`, it tells
the assistant to call `session_close` now, before its final message, and then to end that message with
the block. For any other action, and for a session that is already closed, expired or not found, it asks
only for the block at the end of the final message.

**An assistant leaves its session open by default** (the maintainer's decision of 2026-12-22; the skill's
own default), so that the person can check the citations and ask more: `lifecycle.action` stays
`left_open`. It closes the session only when the person asks, in this order: set `lifecycle.action` to
`closed`, check, `session_close`, final message. The instructions say so.

**A report does not promise the rest of a transcription.** If one is still running when the assistant
finishes, the instructions ask it to say how far the transcription got, and not to say that it will finish:
some clients end everything they started when they exit ([L-220](../planning/known-limits.md#l-220)).

### Reading while it transcribes

`start_transcription` never runs the `quick` mode, so it answers once the background runner holds the
job, without waiting for the transcript. `transcript_get` and `search` then answer over what is
published: `status` `partial`, `data.transcript_coverage.pending_ranges`, and `data.since` on the last
page, whose `since_token` passed as `since` returns only what was published after it. `job_status`
gives progress and the estimate. There are no MCP progress notifications (L-267).

**Before the transcript's first part** (stated since `0.4.0-rc.2`, #704). Since `0.4.1` a watched run
starts the transcript stream at once (after the first window, when one was asked for), and indexes the
video after it (ADR 0033, D6 amended 2026-12-14); until `0.4.0` it started after the video's visual index,
which could take minutes. Until it publishes its first part, `transcript_get` and `search` answer the
CLI's answer. Through `0.4.1` that was `INVALID_ARGUMENT` with `retryable` false; **after `0.4.1` (story Q24, #724)** a job
that is running or waiting its turn answers `BUSY`, "The transcript is not available yet.", `retryable` true and
`retry_after_ms` 5000, the one deliberate change of a published v1 code (L-127), with the job in `affected_ids`
and a remediation that says the read was early, not wrong, and to follow the job with the `job_status` tool and
read again, no sooner than `retry_after_ms`, once its transcript stream shows `published_until_us` (L-285). An
interrupted job still answers `INVALID_ARGUMENT` ("The transcript is not available: its transcription was
interrupted."), because only `job resume` helps it. `job_status`'s `data.streams`
lists every stream the job runs from the start, in the order they run (`first`, `transcript`, `visual`);
one not begun yet is `not_started`. The `start_transcription`, `job_status`, `transcript_get` and
`search` descriptions and the instructions say the same.

## Changes

MCP contract 1 changes only additively: a new tool, or a new optional member of an input schema.
Removing or renaming a tool or a member, or changing the command a tool runs, is contract 2. A change of
the tool list changes `schemas/mcp-v1/tools.json`, this page and the frozen-catalogue test together.

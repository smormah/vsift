# ADR 0039: A thin MCP server: `vsift mcp`, over stdio, running the CLI's own commands

- Status: **Accepted, 2026-12-03, by the planner**, at `27627daf`: D1 to D9 as recommended, with four
  conditions written into sections 2, 5, 7, 8 and 15 (marked "planner's condition";
  [Outcome](#outcome-the-planners-ruling-of-2026-12-03)). The decision to have an MCP server at all is the
  maintainer's, of 2026-12-03 (below). Story Q3 of the parity release `0.4.0`. Until the implementation
  pull request lands, what this record describes is a plan, not a feature.
- Date: 2026-12-03
- Changes earlier placements of MCP (section 12 says exactly which text each keeps):
  [ADR 0011](0011-r1-industrial-capability-expansion.md) (MCP an R2 decision by default),
  [ADR 0016](0016-embeddable-engine-and-evidence-contract.md) decision 7 (MCP an optional thin adapter
  "after P12 if wanted"), [ADR 0027](0027-the-road-to-1-0.md) (an MCP server "Not chosen", staying R2) and
  [ADR 0038](0038-ai-integration-without-mcp.md) (every AI integration except MCP), and the MCP half of
  [L-043](../planning/known-limits.md#l-043). Refines [ADR 0022](0022-agent-skill-and-named-client-qualification.md)
  (the skill's command policy, which the server follows) and meets [ADR 0033](0033-progress-during-long-transcriptions.md)
  (`job start`, its modes, and reads of an open revision).
- Amended 2026-12-05 by story Q3b (speaker labels and names over MCP; [below](#amendment-2026-12-05-speaker-labels-and-names-over-mcp-q3b)).
- Amended 2026-12-14 by story Q14: section 7 and ruling condition 2 (`session_close` deletes nothing); with
  notes on sections 3, 4 and 5 ([below](#notes-and-amendment-2026-12-14-the-mcp-experience-of-041-q14)).
- Amended 2026-12-22, the maintainer's decision: section 3's method and section 16's closing condition (an
  assistant leaves its session open by default, and its report says so;
  [below](#amendment-2026-12-22-an-assistant-leaves-its-session-open-by-default)).
- Tracking: story Q3 of `0.4.0` (cut target 2026-12-11). Register entries L-266 to L-269 are proposed in
  section 13; each is added by the pull request that builds what it limits.

## Context

**The maintainer, 2026-12-03:** "with the MCP, I would say we need to come up with, as you just said,
even if it's a thin layer, then work to improve it."

It follows the maintainer's work-machine trial of `0.3.0` against another tool (planner's record,
`work-machine-trial-2026-12-03.md`, outside the repository). The assistant used the other tool first
because it was already connected as an MCP server; VSift needed its skill or the shell. Reach decided
the first choice, not capability.

The same trial showed one of VSift's clearest strengths, which this server must keep: **the transcript
can be read while it is still being made.** `job start` in the watched mode answers at once and
transcribes in the background; `job status` gives progress, speed and time left; `transcript get` and
`search` answer over the part already published, marked `partial` with `pending_ranges` and
`published_until_us`; `--since` follows what is new; `--first` transcribes a named moment first
([cli-v1.md](../contracts/cli-v1.md), "Transcripts published as they go" and "`job start`"). An MCP tool
that blocked until a one-hour transcription ended would throw that away.

What exists (checked on `main` at `0dbd339c`, 2026-12-03, by reading the files named):

- **The CLI and its v1 JSON** are the one public API. Every command answers one operation envelope
  ([`operation-response.schema.json`](../../schemas/v1/operation-response.schema.json)): `status`
  (`complete`, `partial` or `failed`), `data`, `coverage`, `warnings`, `lifecycle` and, on failure,
  `error` with `code`, a fixed `message`, `retryable`, `affected_ids` and `remediation`.
- **The mapping from engine errors to v1 failures lives in the CLI** (`crates/vsift-cli/src/lib.rs`,
  about 2,100 lines, much of it remediation). The CLI's `execute_with` runs one command line against any
  writer, which the CLI's own in-process tests use.
- **`job start` already runs this executable again** for its background runner: by its own path
  (`std::env::current_exe`), with an explicit argument list and the caller's `--session-root` and
  `--host-isolation`, no shell, detached so that it leaves the caller's process group or job object
  (`crates/vsift-cli/src/job.rs`, ADR 0033).
- **The skill's command policy** (`skills/vsift/references/commands.md`) classes every command `free`,
  `explicit` or `never`; `crates/vsift-cli/src/skill_contract.rs` holds every `vsift` line of the skill
  to the real parser and to that policy.
- **The Claude Code plugin ships no `.mcp.json`**, and a governance test refuses one (ADR 0038 section 4).
- **The npm launcher** (`npm/vsift-cli/lib/launcher.cjs`) starts the native executable with
  `stdio: 'inherit'` and no shell, so a client that starts `vsift mcp` through npm talks to the native
  executable's own standard streams.

## Decision

### 1. The shape: `vsift mcp`, stdio only

- **A subcommand of the existing binary,** `vsift mcp [--session-root <dir>] [--host-isolation <profile>]`,
  so installs, the npm package and the release archives stay as they are. No separate binary: a second
  executable would need its own archive entry, npm path, signing and managed-install handling for no gain.
- **Standard input and output only.** The server opens no socket and listens on nothing. One client per
  process: the client starts it and it ends when its standard input closes. Its standard output carries
  only MCP messages (JSON-RPC 2.0, one per line); nothing else in the process writes there. Its standard
  error carries short diagnostics with no path, transcript text or argument value.
- **A host of its own, in a new crate `crates/vsift-mcp`** (decision D9). It depends on `vsift-contract`
  (command names and the failure envelope) and the protocol crate (section 8), never on
  `vsift-application`, `vsift-infrastructure` or `vsift-domain`, and holds no business rule. The CLI's
  `mcp` command only composes it: it passes the executable's path and the two operator options.
- **`vsift mcp --help`** says it is for MCP clients, not people, and points at the setup page
  (section 10). The skill classes `vsift mcp` itself `never`: an agent does not start servers.

### 2. How a tool runs: the CLI's own command, one process a call (decision D1)

Each tool call runs **this same executable** (by `std::env::current_exe`, as `job start` does), with an
argument list the server builds from the tool's typed arguments, ending in `--json`, and returns the
envelope it prints. The child's standard input is empty (for `handoff_check`, it holds the draft), its
standard output and error are captured up to a bound (8 MiB and 64 KiB), it starts no shell, it has no
console window on Windows, and it runs in a process group (Unix) or job object (Windows) of its own that
allows breakaway, so `job start`'s background runner leaves it exactly as it leaves an IDE's terminal.
**The server reads the child to its exit, not only to the end of its output** (planner's condition 3):
it waits for both the exit and the end of both pipes, within the output bounds and a deadline (the
command's own bound plus a margin; 30 s for `start_transcription`, whose runner handshake is bounded at
10 s). A child past its deadline is ended and the call answers `DEADLINE_EXCEEDED`. A background runner
never holds the call's pipes: it starts with null standard streams on every system (on Windows with an
explicit inheritance list, ADR 0026), and a test holds that (section 15).

Why a process a call rather than calling the engine in the server's own process:

- **The same JSON by construction.** The answer is the CLI's answer, byte for byte, including every
  remediation. Nothing is mapped twice, so the two cannot drift.
- **The engine is built and tested for short-lived processes.** A job's live owner, admission leases and
  the reconciliation of interrupted work are per process (ADR 0020, ADR 0033). A server that lived for a
  whole client session while holding engine state across calls would be a new, untested way to run it.
- **Cancellation the engine already survives.** A cancelled call (`notifications/cancelled`) ends the
  child's process tree. The engine is crash-safe by design and campaign (P10 durability): an interrupted
  `ingest` leaves nothing published, and a background transcription keeps running in its own runner.
- **A crash stays in one call,** and the server holds no session, file or lock between calls.

The cost is a process start a call, tens of milliseconds, small beside an assistant's own turn.

**Arguments are built, never parsed.** Each tool has a closed set of parameters, each mapped to one flag.
Values go in the `--name=value` form, so a value that starts with `-` stays a value, and positionals
(session and job ids, the source path) follow a `--`. The server never splits, quotes or joins a string
into arguments, and no client text becomes a command or flag name. The child validates every value
exactly as it does a person's command line.

**Paths must be absolute (decision D7).** The server's working folder is whatever the client chose, so a
relative path would silently name another file. A relative path is refused before any child runs, as a
v1 `INVALID_ARGUMENT` failure whose remediation asks for the absolute path the person gave. An absolute
path also can never be read as an option.

**At most two children run at once;** further calls wait their turn. The engine's own admission still
answers `BUSY` with its retry hint when the root is busy.

### 3. The tools

Each tool runs one CLI command. Tool names have no `vsift_` prefix, because clients already put the
server's name in front (Claude Code shows `mcp__vsift__search`).

| Tool | Runs | Class | Notes |
| --- | --- | --- | --- |
| `open_recording` | `ingest <path>` | free | An absolute path to a local video the person named; optional `transcript` (absolute path to an `.srt` or `.vtt`) and `transcript_offset_us`. No `--url` and no `--recorded-at` (section 11). Answers the session id. |
| `start_transcription` | `job start <session> --mode watched` | free | **Answers at once** with the job id and `runner` `background`. `mode` is `watched` (default) or `queued`, never `quick`, which would block until the end (decision D5). Optional `first_from_us` and `first_to_us` (`--first`). |
| `job_status` | `job status <job>` | free | Progress, `published_until_us`, speed and time left. |
| `transcript_get` | `transcript get <session>` | free | `from_us`, `to_us`, `since`, `cursor`, `limit` (1 to 100, default 20), `revision`, `view` (default `brief`, decision D6). |
| `search` | `search <session> --query=<text>` | free | Literal words; the same paging, `since`, range, `revision`, `speaker` and `view` (default `brief`). |
| `frame_get` | `frame get <session>` | free | `at_us` or `candidate`, `select`, `tolerance_us`; the frame itself as MCP image content (section 5). |
| `ocr` | `ocr <session>` | **explicit** | Reads on-screen text (decision D3): range, `max_frames` (1 to 200, default 40). |
| `ocr_search` | `ocr search <session> --query=<text>` | free | What `ocr` read; partial until every planned frame is read. |
| `handoff_skeleton` | `handoff skeleton <session> --question=<q>` | free | A valid handoff that states nothing yet, so no agent builds the JSON from a template (ADR 0038 section 1). |
| `handoff_check` | `handoff check --session=<s>` | free | The draft is the tool's `draft` argument (a JSON object, at most 128 KiB serialised), written to the child's standard input. |
| `session_status` | `session status <session>` | free | The first call after a context reset. |
| `session_close` | `session close <session>` | free | Ends the investigation's own disposable session. *(Note, 2026-12-14: it deletes nothing; section 7 as amended.)* |

*(Note, 2026-12-05: two tools are added, `speakers` and `name_speaker`; [the Q3b amendment](#amendment-2026-12-05-speaker-labels-and-names-over-mcp-q3b).)*

*(Note, 2026-12-11: `handoff_check` writes the draft to standard input as the one `vsift-handoff` block of a
report, because `handoff check` reads a report; [the notes of 2026-12-11](#notes-2026-12-11-the-two-fixes-of-040-rc2-q11).)*

*(Note, 2026-12-14: `handoff_skeleton`'s answer attaches the skill's check image, and a valid `handoff_check`
hands back the block it checked; the instructions say the reply ends with that block;
[the notes of 2026-12-14](#notes-and-amendment-2026-12-14-the-mcp-experience-of-041-q14).)*

That is the brief's seven operations, plus `job_status` (the progress half of the transcription),
`handoff_skeleton`, and the two session calls that keep the disposable lifecycle in the agent's hands
(decision D4). Every other command stays reachable from the CLI and the skill only (section 11).

**Descriptions are written for an assistant:** when to use the tool, what it costs, and its limits in a
sentence each. For example, `transcript_get`: pages of 20 segments by default and 100 at most; follow
`next_cursor`; over a transcription still running the answer is `partial`, its `pending_ranges` are not
yet transcribed and are not silence, and `data.since.since_token` reads on from there. The `initialize`
answer's `instructions` give the method in a few lines: open the recording, start the transcription,
read and search while it runs, look at the frames you cite, start the report with `handoff_skeleton`,
check it with `handoff_check`, close the session; cite times and evidence ids, never claims without
them. The skill stays the full method; the instructions are the part an MCP-only client needs. *(Amended
2026-12-22: the assistant leaves the session open by default and closes it when the person asks;
[the amendment](#amendment-2026-12-22-an-assistant-leaves-its-session-open-by-default).)*

**Annotations:** every tool has `openWorldHint` false. `job_status`, `transcript_get`, `search`,
`ocr_search`, `handoff_skeleton`, `handoff_check` and `session_status` are `readOnlyHint` true;
`session_close` is `destructiveHint` true; the others write only inside the session. Clients treat
annotations as hints; the gate is section 7. *(Note, 2026-12-14: `destructiveHint` stays true although the
close deletes nothing: it stops running work and ends the session for good, which is not an additive change;
section 7 as amended.)*

### 4. Results and failures

- **Every tool answer is a v1 operation envelope.** `complete` and `partial` answers have `isError`
  false; the envelope is the result's `structuredContent`, and the same JSON is its one text block, as
  the MCP specification asks of a tool with structured output, for clients that read only text.
- **A `failed` envelope has `isError` true,** with the same envelope: the code, the fixed message,
  `retryable`, `retry_after_ms`, `affected_ids` and the remediation. Typed VSift failures are tool
  errors, never protocol errors, so the assistant sees them and can act on them. A remediation that
  names a CLI command is for the assistant to relay to the person, as the skill already says.
- **Failures the server finds itself are v1 envelopes too,** built with `vsift-contract`'s failure
  type: a relative path or an over-long draft (`INVALID_ARGUMENT`), a child that cannot start
  (`MISSING_CAPABILITY`), or a child that ends without one valid envelope or past the output bound
  (`INTERNAL`). None interpolates the argument or the child's output.
- **JSON-RPC errors only for the protocol itself:** an unknown tool, or arguments that do not match the
  tool's input schema (`-32602`). *(Note, 2026-12-03: arguments outside the schema are a tool error
  instead; only an unknown tool is `-32602`. The planner's ruling, [below](#the-planners-ruling-of-2026-12-03-on-the-implementations-departures), (b).)*
- **No `outputSchema` in this layer** (section 11): the envelope and its per-command data schemas are
  already published in `schemas/v1`.

*(Note, 2026-12-11, #704: a remediation whose action is the assistant's own, not the person's, may name
the tool beside the CLI command, in the CLI's one text. The first case is a read with no transcript yet
while a transcription runs: "the suggested job status command (over MCP, the job_status tool)". The
server still maps nothing; [the notes of 2026-12-11](#notes-2026-12-11-the-two-fixes-of-040-rc2-q11).)*

*(Note, 2026-12-14: beside the envelope, which stays the first content block and `structuredContent`,
unchanged, `handoff_skeleton` adds the check image and a valid `handoff_check` the block it checked, as
`frame_get` adds its frames; [the notes of 2026-12-14](#notes-and-amendment-2026-12-14-the-mcp-experience-of-041-q14).)*

### 5. Frames as images

`frame_get` adds one MCP `image` content block (`image/png`, base64) for each file in `data.files`, after
the envelope's text. The server reads the file only if its SHA-256 equals the item's `image.sha256` and
its size is within the inline limit (4 MiB); otherwise it adds a short text block that names the
evidence id and says the image was not attached, and why (L-266). The pixels are the video's own, never
scaled (ADR 0019).

**What `handoff_check` checks** (planner's condition 1). It never sees whether an image was looked at: it
checks the draft's own declaration, each visual citation's `pixels_inspected`
(`crates/vsift-contract/src/handoff/rules.rs`), and refuses a claim that rests only on visual citations
not so declared. Attaching the image is what lets an assistant set `pixels_inspected: true` truthfully;
the check rests on that declaration, as it does for the skill. The `frame_get` description and the
server's instructions say the same: set `pixels_inspected` true only for a frame whose image you looked
at.

*(Note, 2026-12-14, #711: `capabilities.image_check_code`, which `handoff_check` requires when image access is
`verified`, had no source over MCP. `handoff_skeleton` now attaches the skill's check image; condition 1
stands; [the notes of 2026-12-14](#notes-and-amendment-2026-12-14-the-mcp-experience-of-041-q14).)*

### 6. Reading while it transcribes

No tool waits for a transcription to end. The flow the descriptions and instructions teach:

1. `start_transcription` answers within the runner's 10 s handshake with the `prepare` job, `mode`
   `watched` and `runner` `background`; with `first_from_us` and `first_to_us`, that window is ready
   within about one window's recognition.
2. `transcript_get` and `search` answer at once over what is published: `status` `partial`,
   `pending_ranges`, `published_until_us`, and `data.since` on the last page.
3. `transcript_get` or `search` with `since` gives only what was published after the token.
4. `job_status` says how far it is, how fast, and the estimate of time left.
5. `frame_get` works while the transcription runs (the watched mode leaves capacity free for it).

*(Note, 2026-12-11, #704: step 2 has an exception this section did not state. Until the transcript stream
publishes its first part, a read is refused as the CLI refuses it (#517): `INVALID_ARGUMENT`, the job in
`affected_ids`. In a watched run that lasts while the visual index runs. `job_status` now lists the
transcript stream as `not_started` from the start, and the refusal, the descriptions and the instructions
say to read again; [the notes of 2026-12-11](#notes-2026-12-11-the-two-fixes-of-040-rc2-q11).)*

**MCP progress notifications are not in this layer** (decision D5, L-267). A notification needs the call
to stay open, which is the blocking shape this design avoids. A later tool may stream progress on top of
the above, never instead of it.

When the client closes, the server ends; a background transcription keeps running in its own runner, as
it does when a terminal closes. `job_status` and `session_status` find it again from a new server.

### 7. Command policy

The server follows the skill's policy (ADR 0022 and ADR 0038):

- **Every `never` command is absent:** `watch` and `vsift <video>`; `setup` (the door), `setup install`,
  `setup remove` and `setup rollback`; `skill install`; `job run` and `job batch`;
  `session init-workspace`; and `mcp` itself.
- **Nothing that installs or downloads is exposed, and nothing deletes anything except the session the
  assistant opened, through `session_close`** (planner's condition 2), which ends that disposable session
  and removes its data as the skill's `free` `session close` does. *(Amended 2026-12-14: `session_close`
  deletes nothing, and the skill's `session close` never did; this sentence was wrong about the CLI too.
  Nothing the server exposes deletes anything; [the amendment](#amendment-of-section-7-and-ruling-condition-2-session_close-deletes-nothing).)* Not exposed: `setup configure`,
  `setup configure-model`, `session clean` (every expired session of the root), `job cancel` (it removes
  saved progress) and `ingest --url` (it downloads).
- **`explicit` commands are absent, except `ocr`** (decision D3). MCP gives the server no proof that the
  person asked for something. For `ocr`, the gate is its description ("only when the person asked for
  on-screen text in this conversation"), as the skill's own gate is its text, and the client's approval
  of each call. Without `ocr`, `ocr_search` would find nothing in a session the agent opened. Every other
  `explicit` command (`session renew`, `session retain`, `transcript name-speaker`, `clocks`) stays in the
  CLI (L-268). *(Note, 2026-12-05: `transcript name-speaker` is admitted as `name_speaker` under the same
  exception, its description the gate; [the Q3b amendment](#amendment-2026-12-05-speaker-labels-and-names-over-mcp-q3b).)*
- **Paths and every other value from the client are untrusted input** under the same rules as CLI
  arguments: the child validates them exactly as it validates a person's, plus the absolute-path rule.

A test holds the tool catalogue to the skill's policy table: each tool names the command it runs, no
tool runs a `never` command, and every tool whose command is not `free` is in a short allow list with its
reason (today only `ocr`).

### 8. The protocol implementation: `rmcp`, pinned (decision D2)

Compared on 2026-12-03 (checked: `cargo info rmcp`, the crate's own manifest and source in the local
cargo registry, a spike crate in a scratch folder built with `cargo check`, `cargo deny check licenses
bans sources` against this repository's `deny.toml`, `cargo tree` against this repository's
`Cargo.lock`, and `gh api` on the SDK's repository for its releases):

| | `rmcp` (the official Rust SDK) | Hand-written JSON-RPC 2.0 over stdio |
| --- | --- | --- |
| Source | `modelcontextprotocol/rust-sdk`, the protocol's own organisation | this repository |
| Version | 3.12.1 (2026-12-02); 3.12.0 (11-26), 3.11.0 (11-17), 3.10.0 (11-12) | n/a |
| Licence | Apache-2.0 (allowed by `deny.toml`) | the workspace's |
| MSRV | 1.88 (ours is 1.99), edition 2024 | ours |
| New crates (features `server` and `transport-io`, no defaults) | 14 not in our lock today: `rmcp`, `schemars` and `schemars_derive`, `serde_derive_internals`, `dyn-clone`, `jiff` and `jiff-core`, `pastey`, `thiserror` 2 and `thiserror-impl`, `tinyvec`, `unicode-normalization`, `tokio-util`, `tracing-attributes`, `uuid` | none (`serde_json` and `tokio` are already ours) |
| `cargo deny` | licences, bans and sources pass; no new duplicate (`syn` 2 and 3 are both already in our lock) | n/a |
| Protocol versions | 2024-11-05, 2025-03-26, 2025-06-18, 2025-11-25 and 2026-07-28, negotiated | each one we write and test |
| Our code | a `ServerHandler` with `get_info`, `list_tools` and `call_tool` | about 800 to 1,000 lines: framing, negotiation, lifecycle, cancellation, content types, errors |

*(Note, 2026-12-03: the pin and the crate count of this section are corrected by the planner's
ruling, [below](#the-planners-ruling-of-2026-12-03-on-the-implementations-departures), (a).)*

**Recommendation: `rmcp`.** The protocol moved through five revisions in under two years, and the
newest one (2026-07-28) is, in `rmcp`'s own model, a revision without the `initialize` handshake. Keeping
pace with that by hand is the maintenance we should not own for a thin layer; the protocol's own SDK
does it for us. Fourteen small crates are a clear, bounded cost.

Pinned exactly (`=`), with `default-features = false` and only `server` and `transport-io`: no macros,
no HTTP transport, no authentication, no child-process transport, no network client. The version is the
newest release at least two weeks old when the implementation pull request is opened, as `ort` was chosen
(today that is 3.11.0); the pull request records its own `cargo deny` run and the dependency review
AGENTS.md asks for.

**The dependency review in the implementation pull request** (planner's condition 4): the exact pin and
`default-features = false`; the whole `cargo deny check` output, bans and multiple versions included, with
`licenses.include-dev` and `bans.multiple-versions-include-dev` kept in `deny.toml`; and for each of the
fourteen new crates its licence and a line on its maintenance. **A bump** (`rmcp` went from 3.10 to 3.12
in three weeks) is its own reviewed change: a new exact pin, the same review of what it adds, and the MCP
contract tests (section 15) run on it before it merges. `rmcp` logs through `tracing`; the server installs no subscriber, so nothing it logs
reaches standard output.

**Alternative kept in reserve:** if `rmcp`'s review fails, the hand-written server is the fallback, with
the same tools, results and tests, supporting 2025-06-18 and 2025-11-25.

### 9. Contract and versioning

The MCP surface is a public contract: `docs/contracts/mcp-v1.md`, written by the implementation pull
request, with each tool's name, input schema, description and the command it runs, and the result rules
of sections 4 and 5. Under MCP contract 1 the changes allowed are additive: a new tool, or a new optional
parameter. Removing or renaming a tool or a parameter, or changing what a tool runs, is contract 2. The
`initialize` answer's `serverInfo.version` is VSift's version. The input schemas are frozen by a contract
test, as the v1 JSON examples are.

### 10. Setup for clients

`docs/agents/mcp.md` gives the configuration for Claude Code, Codex, VS Code (GitHub Copilot) and
Cursor: the command `vsift` with the argument `mcp`, or the absolute path of the executable. Each
client's syntax is confirmed from its own documentation, with the link, before it is written. On Windows,
where npm installs `vsift` as a `.cmd` shim, the page says which form each client needs. The page also
says that the server reads only local files the assistant names by absolute path, writes only VSift
sessions, and opens no network connection.

**`vsift skill install` does not offer it in this layer** (decision D8). Writing another client's MCP
configuration changes the person's own settings, which the skill classes `never`, and those files hold
other servers' settings and secrets. The Claude Code plugin keeps shipping no `.mcp.json`: a plugin's
server starts in every session, so installing the plugin would run something, which ADR 0038 avoided.
Both are follow-ups.

### 11. What is not in the thin layer (named follow-ups)

- **Resources** (a transcript or a frame as an MCP resource), **prompts** (the workflows as MCP prompts)
  and **sampling**; also elicitation and roots.
- **Progress notifications** on top of the polling flow (L-267).
- **`outputSchema`** for each tool.
- **More commands:** `candidates`, `changes`, `frame neighbours`, `frame burst`, `crop`, `audio`,
  `transcript speakers`, `bundle search`, `setup check`, `setup plan`, `transcript retranscribe` with a
  range; `ingest --url` and `--recorded-at`; the other `explicit` commands (L-268). *(Note, 2026-12-05:
  `transcript speakers` and `transcript name-speaker` leave this list; [the Q3b amendment](#amendment-2026-12-05-speaker-labels-and-names-over-mcp-q3b).)*
- **Writing client configuration:** `vsift skill install` or a printed snippet, and a plugin `.mcp.json`.
- **Any network transport.**

The coordinator files the follow-ups as issues; this record names them.

### 12. What this changes in earlier records

Each accepted record keeps its text; the implementation pull request adds a dated note to each.

- **ADR 0011:** "MCP remain R2 decisions by default" no longer covers a local, single-user stdio server,
  which is in `0.4.0`. A network-reachable or multi-tenant MCP service stays R2.
- **ADR 0016 decision 7:** unchanged in substance ("an optional thin adapter over the same library and
  contract"); its timing ("after P12 if wanted") is now `0.4.0`, and the adapter runs the CLI rather than
  linking the library (section 2).
- **ADR 0027:** "Not chosen: an MCP server, which stays R2" and the alternative "Build an MCP server for
  `0.3.0`" stand for `0.3.0`; for `0.4.0` the maintainer chose a thin server. The threat review that ADR
  asked for is section 14.
- **ADR 0038:** stays as accepted for the integrations it built; its title's "without MCP" describes
  `0.3.0`. Its plugin rule (no `.mcp.json`) stays.
- **L-043:** its open MCP decision is decided; its other half (the library API before `1.0.0`) stays.
- **`docs/architecture.md` and the rustdoc of `vsift` and `vsift-contract`** name "a future MCP adapter";
  they then name `vsift-mcp`.

### 13. Proposed register entries

- **L-266:** a frame larger than the inline limit (4 MiB) is not attached as an image; the answer names
  its evidence id, and a region can be cut with the CLI's `crop`.
- **L-267:** no MCP progress notifications; the assistant polls `job_status` and reads with `since`.
- **L-268:** the thin tool set: the other commands, `ingest --url` and every `explicit` command but `ocr`
  are reachable only from the CLI and the skill.
- **L-269:** a client's own limit on tool output can cut a large page; reads default to the `brief` view
  and pages of 20, and the structured answer and its text copy are the same JSON.

### 14. Threat review

The trust boundary is the MCP client: it relays an assistant, which may have read instructions planted
in a recording's speech, its on-screen text or a file.

- **Reading the person's files:** `open_recording` and `handoff_check`'s session read only what the CLI
  reads for the same arguments; the assistant names the path, as with the skill, and the descriptions say
  to open only a video the person named. No tool lists folders or reads arbitrary files back.
- **Argument injection:** closed parameters, `--name=value`, `--` before positionals, absolute paths, no
  shell (section 2).
- **Network:** the server opens no socket; no exposed command makes a network connection (`ingest --url`
  is not exposed; FFmpeg, whisper.cpp and the OCR runner run locally on local files).
- **Exhaustion:** two children at once, bounded output capture, the CLI's own bounds on every command
  (pages, frames, `max_frames`, draft size), and the 4 MiB image limit.
- **Corrupting the protocol:** only the server writes standard output; children write into captured
  pipes.
- **Leaking local details:** the server's own messages and diagnostics carry no path or argument; the
  envelopes are the CLI's, whose fixed messages never interpolate arguments.
- **Lifetime:** in-flight children end with the server; a background transcription continues, as from
  a terminal, and its session expires as any disposable session does.
- **Installs and deletions:** no install or download is exposed; the only deletion is `session_close` of
  the session the assistant opened (section 7). *(Amended 2026-12-14: nothing exposed deletes anything;
  `session_close` ends the session and its files stay until the person's `vsift session clean`.)*

### 15. Tests (the implementation pull request)

- A scripted MCP client in a test starts the built `vsift mcp` over stdio, with the stand-in engines the
  CLI tests already use (no real engine, no network): `initialize`, `tools/list` (against the frozen
  catalogue), and each tool's call, checking that its `structuredContent` equals what the CLI command
  prints for the same arguments.
- Reading while it transcribes: with a slow stand-in recogniser, `start_transcription` answers before
  the transcript is sealed, and `transcript_get` and `search` answer `partial` with `pending_ranges`; a
  read with `since` returns only what was published after it.
- A failure is `isError` true with its code and remediation; a relative path is refused before any child
  runs; arguments outside the schema are `-32602`. *(Note, 2026-12-03: a tool error with `INVALID_ARGUMENT`
  that never repeats the value, and `-32602` for an unknown tool only; ruling (b) below.)*
- A value starting with `-` stays a value; a path with spaces and non-ASCII characters works.
- `frame_get` attaches the PNG; a file whose SHA-256 differs is not attached.
- The catalogue agrees with the skill's command policy (section 7).
- A cancelled call ends its child; `start_transcription`'s background runner outlives the call and the
  server.
- **`start_transcription` answers within the runner handshake's bound (10 s) while the runner is still
  alive** (planner's condition 3): with a stand-in recogniser slow enough that the runner outlives the
  call, the answer arrives in time, and `job_status` then shows the job held by a live runner. It runs
  in CI on Windows, Linux and macOS, because handle inheritance is where Windows differs. A child that
  outlives its deadline is ended and answers `DEADLINE_EXCEEDED`.
- Nothing but MCP messages reaches standard output.

### 16. Delivery, and the deadline rule

Two pull requests: this design (the record alone), then the server with its tests, `mcp-v1.md`,
`docs/agents/mcp.md`, the earlier records' notes and the register entries. About three days for the
second. If time runs short, cut in this order, each leaving a working server: `ocr`, then
`handoff_skeleton`, then the inline images (the answer still names the file), then `session_status`.
`start_transcription`, `job_status`, `transcript_get` and `search` are never cut: they are why the server
exists.

**What an MCP agent trial should check** (the coordinator schedules it; this story runs none): that an
assistant with only the server configured opens a long recording, starts the transcription and reads and
cites from it while it runs; that it looks at the frames it cites; that `handoff_check` passes on its
report; that it never asks for a missing `never` command; and that it closes its session. *(Amended
2026-12-22: the last condition is that its report says truly whether the session was left open or closed;
[the amendment](#amendment-2026-12-22-an-assistant-leaves-its-session-open-by-default).)*

**Note, 2026-12-06 (story Q10): the harness can now run this trial.** The maintainer decided on 2026-12-06 to run it on
`0.4.0-rc.1`. It is a separate crate, `tools/vsift-mcp-trials`, so the P14 freeze that batches 2 and 3 run under stays
byte for byte the same. It configures each client with only this server, grades the five checks above as gates G1 to G5
and classes each failure as harness, product or agent. The configuration, the gates, the run counts and the pass rule are in
[`trials.md`, "The MCP agent trial"](../agents/trials.md#the-mcp-agent-trial-040-adr-0039-section-16). **No trial has run
yet;** it runs on the maintainer's go, and until it passes nothing public claims that an assistant uses `vsift mcp` well.

**Note, 2026-12-14: the trial ran, and did not pass.** Story Q10 ran it on both candidates of `0.4.0`
(the records: [`release-0.4.0.md`](../planning/release-0.4.0.md), "The MCP agent trial", and
`docs/planning/p14-agent-trials/mcp-0.4.0-rc.1/` and `mcp-0.4.0-rc.2/`). The checks above were its
gates G1 to G5, and its pass rule was 4 of 5 counted runs per client with no G4 failure. On
`0.4.0-rc.1` it was held after the pilots, because `handoff_check` refused every draft (#703). On
`0.4.0-rc.2` Claude Code passed 0 of 5 counted runs (G1 1 of 5, G2 2 of 5, G3 0 of 5, G4 4 of 5, G5 4
of 5), and Codex was not measurable: under `approval_policy="never"` it refused `session_close`, the
one tool annotated destructive (L-293). The planner read most of the failure as this server's
experience, not the agents': the transcript starts only after the visual index, nothing makes the
checked handoff the expected final answer, and `handoff_check` asks for an image check code no tool
gives (L-290, #711 stays open). The maintainer decided on 2026-12-14 to ship `0.4.0` with the server as
it is ("Ship 0.4.0, fix in 0.4.1"). **So nothing public claims that an assistant uses `vsift mcp`
well**, by this section's own rule. The fixes are `0.4.1`'s, and the trial runs again on a `0.4.1`
candidate. Section 7 says that `session_close` deletes the assistant's own session; in `0.4.0` the
close marks the session closed and deletes nothing (L-292; whether a close should remove the files is
#714, which stays open). On `main`, #712 amends section 7's text. No decision of this record changes
here.

## Decisions for the planner

All nine accepted as recommended, 2026-12-03 ([Outcome](#outcome-the-planners-ruling-of-2026-12-03)).

| | Decision | Recommendation |
| --- | --- | --- |
| D1 | A process a call running the CLI's own command, or the engine in the server's process | A process a call (section 2) |
| D2 | `rmcp` pinned, or a hand-written JSON-RPC server | `rmcp` (section 8) |
| D3 | Expose `ocr`, the one `explicit` tool, gated by its description and the client's approval | Yes; without it `ocr_search` finds nothing |
| D4 | Add `job_status`, `handoff_skeleton`, `session_status` and `session_close` to the brief's seven | Yes |
| D5 | `start_transcription` never runs `quick`; no progress notifications in this layer | Yes |
| D6 | Reads default to the `brief` view over MCP | Yes, for clients' output limits; `view` `full` stays available |
| D7 | Absolute paths only | Yes |
| D8 | `vsift skill install` and the plugin do not configure the server in this layer | Yes; follow-ups |
| D9 | A new crate `vsift-mcp`, composed by the CLI's `mcp` command | Yes |

## Outcome: the planner's ruling of 2026-12-03

Relayed in a message to the Q3 session. D1 to D9 stand as recommended. D3 and D8 are within the planner's
remit and fit the existing skill policy, so they do not go to the maintainer. Four conditions, written
into this record:

1. **Section 5:** attaching an image does not by itself satisfy `handoff_check`; the check rests on the
   draft's `pixels_inspected` declaration, which the image lets an assistant make truthfully. The
   instructions and `frame_get`'s description say so.
2. **Section 7:** `session_close` deletes the assistant's own disposable session, and nothing else
   deletes anything. *(Amended by the planner, 2026-12-14: `session_close` ends the assistant's own
   session and deletes nothing, and nothing the server exposes deletes anything; the condition's premise,
   that `session close` deletes, was wrong on every path;
   [the amendment](#amendment-of-section-7-and-ruling-condition-2-session_close-deletes-nothing).)*
3. **Sections 2 and 15:** the server reads each child to its exit within the output bounds and a
   deadline, and a test on Windows, Linux and macOS holds that `start_transcription` answers within the
   10 s handshake bound while its runner is still alive.
4. **Section 8:** the implementation pull request's dependency review, and how a bump is reviewed.

Notes, no change to this record: `docs/agents/mcp.md` prefers, on Windows, the native executable's
absolute path to npm's `.cmd` shim where a client cannot start a `.cmd`, and says how a person finds that
path; section 16's cut order stands, and a slip past 2026-12-11 seen on the implementation's second day
goes to the coordinator at once.

## Consequences

- An assistant in any MCP client reaches VSift by one line of configuration, without the skill, and keeps
  VSift's strength of reading the transcript while it is made.
- The public surface grows by one command (`vsift mcp`) and one versioned contract (MCP contract 1); the
  v1 JSON does not change.
- Fourteen crates join the build (section 8), behind an exact pin and a dependency review. *(Note,
  2026-12-03: sixteen, with `rmcp` 3.12.1; ruling (a) below.)*
- Each tool call costs a process start.
- The skill remains the full method; MCP clients get the instructions and descriptions. An agent trial
  over MCP is needed before any public claim about it.

## Alternatives

- **The engine in the server's process, through a shared presentation crate.** Rejected for this layer
  (D1): it moves or duplicates the CLI's error mapping and runs the engine in a long-lived process it was
  not built for. It stays possible later if process starts ever matter.
- **A separate `vsift-mcp` executable.** Rejected: a second artifact in every archive, the npm package and
  the managed install, for nothing a subcommand cannot do.
- **One tool that takes a CLI command line.** Rejected: it would expose every command, including the
  `never` ones, and turn client text into arguments.
- **A blocking transcription tool with progress notifications.** Rejected: it hides the transcript until
  the end, which the brief forbids.
- **A hand-written protocol server.** The fallback (D2), not the first choice.

## Implementation note, 2026-12-03 (the server pull request)

Built as accepted, with these differences, each for the reason given:

1. **`rmcp` 3.12.1, not 3.11.0 (section 8):** see ruling (a) below.
2. **Arguments outside a tool's schema are a tool error, not `-32602` (section 4):** see ruling (b) below.
3. **`vsift-mcp` depends on `vsift-contract` alone (section 1):** see ruling (c) below; the first build's
   dependency on `vsift` was refused and removed.
4. **No job object on Windows (section 2).** `process-wrap`'s job object does not allow breakaway, so it
   would hold `job start`'s runner and end it with the call. Each command is a plain child with no
   console window (`CREATE_NO_WINDOW`), ended at once when the call is cancelled or overdue; the CLI's own
   kill-on-close job ends its providers. On Unix it is first asked to stop with `SIGTERM`, which the CLI
   turns into a clean cancellation, and killed 5 s later.
5. **Deadlines:** `start_transcription` 30 s, `open_recording` 1 hour, `ocr` 30 minutes, `frame_get` 5
   minutes, every other tool 2 minutes. Output is kept up to 8 MiB (standard error 64 KiB, never
   forwarded); more is `INTERNAL`.
6. **`vsift mcp` is classed `never` in the skill** (`references/commands.md` and the plugin's copy), so
   the trial freeze moves for the `skill` component only.
7. **`run()` no longer locks standard output for the whole command:** the server writes its messages
   from the runtime's threads, which a lock held by the entry point would block.
8. **Client setup (section 10):** Claude Code's and Codex's syntax were checked against their
   documentation on 2026-12-03, and VS Code's add command; Cursor's documentation page redirected to
   another site, so `docs/agents/mcp.md` says its entry is not checked.

**Tests:** `crates/vsift-mcp` unit tests (argument building and refusals, answers and images, and the
runner: a command past its deadline, a cancelled call and an output flood each ended, a missing
executable); `crates/vsift-cli/tests/mcp_cli_contract.rs` (the scripted client: `initialize` and the
frozen catalogue `schemas/mcp-v1/tools.json`, failures as tool errors, values that never become options
and paths with spaces and non-ASCII characters, the session and handoff tools equal to their commands,
and `start_transcription` answering while its runner is still alive, which then outlives the server);
`growing_read_cli_contract.rs` (an open revision read over MCP, `partial` with `pending_ranges` and
followed with `since`, each answer equal to the CLI's); and `skill_contract.rs`
(`the_mcp_tools_follow_the_command_policy`). Register: [L-266](../planning/known-limits.md#l-266) to
[L-269](../planning/known-limits.md#l-269). The contract: [`mcp-v1.md`](../contracts/mcp-v1.md); the setup
page: [`docs/agents/mcp.md`](../agents/mcp.md).

## The planner's ruling of 2026-12-03 on the implementation's departures

Relayed in a message to the Q3 session. The accepted text above stays; these notes amend it.

**(a) `rmcp` is pinned to `=3.12.1`: accepted.** A RUSTSEC advisory outranks the age rule. **The rule as
it now stands:** pin exactly the newest release at least two weeks old that passes `cargo deny check`; if
none passes, the oldest release that passes, or a later one when it carries fixes the server needs, named
in this record (amended by the planner's review of #662, condition 7). The newest release two weeks old, 3.11.0 (2026-11-17), links
`chrono`, which RUSTSEC-2026-0543 lists as unmaintained, and `cargo deny check` on the workspace refused it
(2026-12-03). 3.12.0 (2026-11-26) is the oldest release that makes `chrono` optional; 3.12.1 (2026-12-02)
is chosen over it for two fixes to the standard-stream server this layer uses: a client notification
during start-up is tolerated (rust-sdk #1506), and an oversized request is answered (#1471). With
`default-features = false` and `server` and `transport-io`, `cargo deny check` passes advisories, bans,
licences and sources, and adds no duplicate version (the six duplicates are `main`'s). **Sixteen crates
are new to the lock, not fourteen** (the spike's count missed `jiff-static` and counted `syn`'s two
versions, neither new):

| Crate | Version | Licence | Maintenance |
| --- | --- | --- | --- |
| `rmcp` | 3.12.1 | Apache-2.0 | The MCP organisation's official SDK; a release about weekly |
| `jiff`, `jiff-core`, `jiff-static` | 1.1.0 | Unlicense OR MIT | BurntSushi's date-time library; active, 1.x |
| `schemars`, `schemars_derive` | 1.2.3 | MIT | The common JSON Schema derive; active, 1.x |
| `serde_derive_internals` | 0.30.0 | MIT OR Apache-2.0 | In `serde`'s own repository |
| `dyn-clone` | 1.0.20 | MIT OR Apache-2.0 | dtolnay; small and stable |
| `thiserror`, `thiserror-impl` | 2.0.21 | MIT OR Apache-2.0 | dtolnay; the common error derive |
| `pastey` | 0.2.3 | MIT OR Apache-2.0 | The maintained fork of the archived `paste`; small |
| `tinyvec` | 1.13.3 | Zlib OR Apache-2.0 OR MIT | Long-lived; forbids `unsafe` |
| `unicode-normalization` | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | The unicode-rs project; long-lived |
| `tokio-util` | 0.7.20 | MIT | The `tokio` project, already a dependency |
| `tracing-attributes` | 0.1.31 | MIT | The `tokio-rs/tracing` project |
| `uuid` | 1.29.3 | Apache-2.0 OR MIT | The uuid-rs project; 1.x |

Licences are read from each crate's manifest; the maintenance lines are general knowledge of these
projects, except `rmcp`'s, checked with `gh api` on 2026-12-03. A bump stays its own reviewed change: a new
exact pin under the rule above, this review for what it adds, and the MCP contract tests.

**(b) Arguments outside a tool's schema are a tool error: accepted.** It follows the protocol's
2025-11-25 revision and lets the assistant correct its call: `isError` true, a v1 `INVALID_ARGUMENT`
envelope whose message and remediation are fixed prose that never repeat the argument's value. An unknown
tool stays the protocol error `-32602`. Sections 4 and 15 carry dated notes; `mcp_cli_contract.rs`
asserts both, and that a planted value is absent from the answer.

**(c) No dependency on `vsift`: refused, with another fix.** Pulling in the engine for one enum undoes
the "thin" of section 1. `FailureCode` lives in `vsift-domain`, and `vsift-contract` already takes it in
its public signatures (`ErrorResponse::from_code`, `OperationResponse::failure`) without re-exporting it,
a gap in the contract crate. `vsift-contract` now re-exports `FailureCode`, with rustdoc saying why, and
`vsift-mcp` depends, of VSift's crates, on `vsift-contract` alone, as section 1 says, and never on
`vsift-domain` directly. Its other dependencies are `rmcp` and crates the workspace already uses: `base64`,
`serde`, `serde_json`, `sha2`, `tokio`, and `rustix` on Unix (the review of #662, condition 7). No other domain type is needed by the failure API it uses.

## The planner's review of #662, 2026-12-03: conditions before merge

The review (`review-662-mcp-server.md` in the story hand-offs, outside the repository) accepted the
server with conditions. The accepted text above stays; these notes amend it.

1. **Network, verbatim and device paths are refused over MCP (sections 2 and 14).** On Windows
   `\host\share\x.mp4` and `\?\UNC\...` count as absolute, so an injected `open_recording` could have
   opened an SMB connection, which can hand the person's credentials to that host. The server now refuses,
   before any command runs, every `path` and `transcript` that starts with two separators (`\host\`,
   `\?\UNC\`, `\?\C:\`, `\.\`, `//host/`), on every system, with `INVALID_ARGUMENT` and a fixed
   remediation (copy the recording to a local drive, or have the person run the CLI) that never repeats the
   path. The CLI is unchanged: there the person typed the path. A drive letter that Windows maps to a
   network share is not detected ([L-272](../planning/known-limits.md#l-272) says so).
2. **Commands end with the server (section 14).** Each command is supervised by a task of its own. When the
   client cancels a call, when the handler is dropped, and when the client closes the connection (after
   `rmcp`'s bounded drain of in-flight replies), the command is stopped properly: on Unix `SIGTERM` first,
   which the CLI turns into a clean cancellation that ends its own providers and removes its partial work,
   then a kill after 5 s; on Windows it is ended at once, and the CLI's kill-on-close job ends its
   providers. The server exits only after that (it waits at most 15 s). A *hard* kill of the server, which
   no code can catch, can leave a command running until it ends by itself (L-272).
   `start_transcription`'s background runner still outlives the server, by design.
3. **The start bound is 10 + 10 s:** the runner handshake's 10 s, plus 10 s for a loaded CI runner to
   start two processes. The default `watched` mode is tested beside `queued`.
4. **At the output cap the command is ended at once,** not read on until it exits or its deadline passes.
5. **VS Code:** its documentation was read on 2026-12-03. Its portable format, which it recommends for new
   configurations, is a top-level `mcpServers` object (a workspace `.mcp.json`, or the Copilot user
   `mcp-config.json`); the editor-managed `.vscode/mcp.json`, which it calls deprecated for new
   configurations, uses `servers`. `docs/agents/mcp.md` gives both.
6. **More tests over MCP:** `frame_get`'s image block, and the `since` answers compared with the CLI's.
7. **Wording:** the `rmcp` rule and the list of crates (in the ruling's notes above); `mcp-v1.md` names
   3.12.1. `arguments` that are not an object never reach a tool: `rmcp` 3.12.1 answers the protocol error
   `-32601` (the review expected `-32600`) and never repeats the value. Accepted, and tested.

**Tests added:** `network_verbatim_and_device_paths_are_refused` and `shutting_down_stops_a_running_command`
(unit), and the endless-output case of `a_command_that_prints_too_much_is_ended_at_once`; in
`mcp_cli_contract.rs` `a_network_path_is_refused_before_any_command_runs`,
`start_transcription_in_the_default_mode_answers_within_the_bound`, and on Unix
`closing_the_connection_stops_a_running_command_cleanly` and `a_cancelled_call_stops_its_command_cleanly`
(a long `ingest` copy stands in for a provider's work: only a clean cancellation removes its partial copy,
which a kill leaves); and `over_mcp_frame_get_attaches_the_frame_it_names` in `evidence_cli_contract.rs`.

## Amendment, 2026-12-05: speaker labels and names over MCP (Q3b)

**Why.** The maintainer asked on 2026-12-04 for speaker naming in `0.4.0`. The CLI has labelled speakers
(`transcript speakers`) and recorded the person's names for them (`transcript name-speaker`) since `0.3.0`
(ADR 0031), but this server exposed neither (L-268), so an assistant using `vsift mcp` could not label or
name speakers, which other video tools offer over MCP. The planner ruled on the design note on
2026-12-05. The accepted text above stays; this amendment adds to sections 3, 7 and 11.

**Section 3, two more tools:**

| Tool | Runs | Class | Notes |
| --- | --- | --- | --- |
| `speakers` | `transcript speakers <session> --from --to` | free | `from_us` and `to_us` **required, at most 60 minutes apart**; optional `speakers` (1 to 16) and `revision`. No engine or model path: the managed install only, as for `ocr`. |
| `name_speaker` | `transcript name-speaker <session> --label (--name \| --clear)` | **explicit** | `label`, then exactly one of `name` and `clear` `true`; optional `revision`. Writes only inside the session. |

**The blocking question (section 6).** An MCP call holds the assistant until it ends, and diarization is not
instant: about a twelfth of the range on a hosted Linux runner (4.7 minutes for an hour, 9.2 for two hours)
and up to about a seventh on Windows and macOS (`docs/planning/speaker-labels-evaluation.md` sections 6.3
and 6.4, runs 39567789710 and 39527538316). Three shapes were weighed:

- **(a) A bounded range per call: chosen,** with the bound at 60 minutes, so that most meetings and demos are
  labelled as one record in one call of about 5 to 8 minutes. The server refuses a longer range before any
  command runs (`INVALID_ARGUMENT`, a fixed remediation that names the CLI's two-hour cap and repeats no
  value). The deadline is the CLI's own diarization deadline for 60 minutes (130 minutes) plus a margin:
  135 minutes. The cost is [L-275](../planning/known-limits.md#l-275): a later call's record replaces the
  earlier one in every read, names included, and labels of different calls are not linked (L-205). Both
  descriptions say so.
- **(b) Labelling inside the transcription job:** not in `0.4.0`. It needs a new job stage, a `job start`
  option, new `job status` fields and amendments to ADR 0033 and ADR 0031, which is an engine and contract
  change rather than a thin-layer one. It is the follow-up proposed for `0.4.1`, so that a whole recording
  is labelled without a long call.
- **(c) The CLI's own two-hour cap with no server bound:** not chosen, because one call could hold the
  assistant for 10 to 20 minutes or more.

**While a transcription runs,** `speakers` answers the CLI's own refusal: `BUSY` for a revision that is
still open, with the publishing job in `affected_ids`, before any engine is looked for, and nothing
committed (ADR 0031's note of 2026-11-18). Labels over a growing transcript would go stale, so there is no
partial labelling. The description says to call `job_status` on that job and call again once it has ended.
A stopped revision is labelled, with its existing warning.

**Section 7, the command policy.** `name_speaker` is the second `explicit` tool, admitted under the same
exception as `ocr` (decision D3): MCP gives the server no proof of what the person said, so the gate is its
description ("use it only for a name the person gave in this conversation for that label; never a name you
inferred from a voice, the screen or the words", the skill's own rule) and the client's approval of each
call. The test of the catalogue against the policy keeps an allow list with each admitted tool's reason
and the words of its description that gate it. `search`'s `speaker` description now says it takes a label
or a recorded name. The server's instructions add when to run `speakers` and `name_speaker`.

**Section 11.** `transcript speakers` and `transcript name-speaker` leave the list of commands reachable only
from the CLI (L-268, narrowed). **Not in `0.4.0`:** name candidates read from on-screen text, which the
person would confirm one by one with the OCR citation shown (an inference feature with a design of its own,
proposed for `0.4.1`); names stay the person's own word, with no evidence attached.

**Contract.** Additive under MCP contract 1 (section 9): two tools, and new description text. The frozen
catalogue `schemas/mcp-v1/tools.json` and [`mcp-v1.md`](../contracts/mcp-v1.md) change with them.

**Tests:** `crates/vsift-mcp` unit tests (`speakers_takes_at_most_sixty_minutes_and_no_engine_path`,
`name_speaker_takes_a_name_or_clear_but_never_both`,
`speakers_ends_after_the_cli_s_own_deadline_for_its_longest_range`); `mcp_cli_contract.rs`
(`speakers_is_bounded_and_name_speaker_takes_a_name_or_clear`, and the frozen catalogue);
`speakers_cli_contract.rs` (`over_mcp_speakers_and_name_speaker_answer_what_their_commands_answer`:
naming, a search by the name and clearing it, and the missing engine, each equal to the CLI);
`growing_read_cli_contract.rs` (`over_mcp_speakers_refuses_an_open_revision_as_the_cli_does`); and
`skill_contract.rs` (`the_mcp_tools_follow_the_command_policy`, with the allow list).

## Notes, 2026-12-11: the two fixes of 0.4.0-rc.2 (Q11)

The MCP agent trial on `0.4.0-rc.1` (story Q10) found two faults. The maintainer decided on 10 Dec to
fix both in `0.4.0-rc.2` ("Yes, rc.2 first"); the planner accepted the design on 11 Dec
(`Q11-design-note.md`). Neither changes a decision of this record, and neither is an amendment.

**`handoff_check` (#703).** `handoff check` reads a report and looks for its one fenced `vsift-handoff`
block; the server wrote the bare draft object, so every check answered `handoff_block_missing`, and the
contract test did not assert `valid`. The server now writes a report that holds only that block, with
the draft as compact JSON on one line (section 3's row). The CLI, its envelope and `handoff check` as
the one checker are unchanged. Compact JSON starts with `{` and holds no line break, so nothing in the
draft can close the fence. The report-text checks still run over the block, so a hidden character, a
link or a local path in any string of the draft is found; their `line` is the block's line, not a line
of the report the assistant writes, and the prose around the block is not checked (L-284). The two
other ways were not chosen: a CLI that also accepts a bare object adds an input form for every reader
of cli-v1, and a tool that takes report text changes `draft`'s type (MCP contract 2) and leaves the
fence to the assistant.

**The early read (#704).** In a watched run the transcript stream starts after the video's visual index
(cli-v1, the `prepare` job's steps). Until it publishes, `transcript_get` and `search` are refused with
`INVALID_ARGUMENT` and `retryable: false` (#517), and `job_status` listed only the streams already
begun. Both pilots stopped reading there. What changed:

- `job status` lists every stream the job runs from the start, in the order they run; one not begun is
  `not_started` (a value its schema already had). Nothing in the runner or the order changed.
- The running and queued remediations say the read was early, not wrong, when to read again and, for an
  assistant, the `job_status` tool (the note under section 4). Code, `retryable`, message and command
  stay: `retryable` comes from the code, which stays.
- The `start_transcription`, `job_status`, `transcript_get` and `search` descriptions and the
  instructions say the same (description text is within MCP contract 1, as Q3b's was).

Not chosen: a `partial` read before the first part (the read's `revision` member is required, so not
additive), and a server that maps the refusal to `retryable: true` over MCP (an amendment of "nothing is
mapped twice"; the answer would stop being the CLI's). The refusal staying `retryable: false` is L-285.
Starting the transcript before or beside the visual index is intake, not `0.4.0`. *(Done in `0.4.1`: the
transcript runs first, [the note of 2026-12-14](#the-transcript-before-the-visual-index-section-6-q14-the-second-pull-request).)*

**Tests:** `mcp_cli_contract.rs` (`session_and_handoff_tools_answer_what_their_commands_answer`: the
skeleton's handoff answers `valid: true`, equal to `handoff check` of the same report; an invalid one is
refused for its content); `vsift-mcp` unit tests (`a_draft_goes_to_standard_input_within_the_cli_limit`,
`a_draft_stays_inside_its_block_whatever_its_strings_hold`); `engine_jobs.rs`
(`a_prepare_job_lists_the_streams_it_will_run_before_any_begins`); `engine_growth.rs`
(`an_early_read_names_the_job_whose_transcript_stream_is_not_started_yet`, since `0.4.1`
`an_early_read_names_the_job_until_the_transcript_publishes`, with FFmpeg: the early read,
`job status`, then a partial read); `navigation_contract` and `job_cli_contract` for the texts and a
failed job's streams.

## Notes and amendment, 2026-12-14: the MCP experience of 0.4.1 (Q14)

The MCP agent trial on `0.4.0-rc.2` (story Q10) failed: Claude Code passed none of five counted runs and
Codex was not measurable. The maintainer decided on 2026-12-14 to ship `0.4.0` with no public claim about
MCP and to fix what the trial found in `0.4.1` ("Ship 0.4.0, fix in 0.4.1"); the planner accepted story
Q14's design note the same day (`Q14-design-note.md`, outside the repository). The first pull request
(#712) carries three of its four fixes; the fourth, the transcript stream run before the visual index, comes with
the second pull request and its own note. The notes on sections 3, 4 and 5 change no decision; section 7
and ruling condition 2 are amended.

**The checked report is the reply (sections 3 and 4).** In four of six Claude Code runs and in the Codex
pilot, `handoff_check` answered `valid: true` and the assistant's final message was then a prose rewrite,
not the checked handoff. Nothing in the instructions said what the report is; the skill says it (its
REPORT state: the reply is the checked report, whole and unchanged), but an MCP-only client never reads
the skill. Now:

- The instructions and `handoff_check`'s description say that the final message is the assistant's own
  account followed, at its very end, by exactly one fenced `vsift-handoff` block holding the JSON that
  `handoff_check` last found valid, unchanged; never a summary or rewrite in its place, and a new check
  after any change. They also say to set `lifecycle.action` to `closed` before that check when the session
  will be closed, then to close it. *(Since [the amendment of 2026-12-22](#amendment-2026-12-22-an-assistant-leaves-its-session-open-by-default),
  only when the person asks.)*
- When the command's own verdict, `data.valid`, is true, `handoff_check`'s answer adds one text block after
  the envelope: a sentence, then the block exactly as the server wrote it for the command (the report of
  the notes of 2026-12-11). An invalid draft adds nothing.

This is presentation, not a second checker: the verdict stays the CLI's, the envelope and
`structuredContent` are unchanged, and the block is the server's own construction from what the client
sent, which has just passed the report-text checks. A CLI member echoing the draft was not chosen: on the
CLI path the assistant already holds its report, and findings never repeat the draft (SEC-16). Exposing
`handoff finish` (check and close in one call) was not chosen either: it closes, so it is not additive,
and it widens the catalogue.

**The check image over MCP (section 5, #711).** The handoff schema requires
`capabilities.image_check_code` when `image_access` is `verified`: the characters read from the skill's
check image, whose code exists only in its pixels and in the trial grader's table, so `handoff check`
checks only its form. No MCP tool showed the image, and `handoff_skeleton` writes `unavailable`, so
assistants that had seen frames either made a code up (`x` in four runs, `OK` in the pilot) or declared
their image access `unavailable`, which cost one run its frames gate. Now `handoff_skeleton`'s answer
adds, after the envelope, a short note and one `image` block: the skill's own check image, the bytes the
binary already embeds for `skill install` (`vsift_contract::SKILL_FILES`). An assistant that can see it
writes the code it shows; one whose client cannot show images leaves `unavailable`. The note and every
other text the server writes never hold the code (`skill_contract.rs`,
`no_text_of_the_mcp_server_holds_a_check_code`). Condition 1 stands: the check image shows that the client
puts images before the model; each visual citation's `pixels_inspected` stays the declaration the check
rests on. The image comes through the same channel as the frames (tool-result images), which tests the
client better than the skill's file read. The two other ways in #711 were not chosen: an MCP attestation
(a new value in the handoff schema's closed vocabulary, or a check that knows which frames were sent)
attests delivery, not sight, which condition 1 rules out; relaxing the requirement on the MCP path would
give `verified` two meanings and no proof. The handoff schema, `handoff check`, the CLI and the skill do not
change.

### Amendment of section 7 and ruling condition 2: `session_close` deletes nothing

Section 7 said that `session_close` "ends that disposable session and removes its data as the skill's
`free` `session close` does", and condition 2 that it "deletes the assistant's own disposable session".
Neither was true on any path. `session close` asks the session's running jobs to cancel (waiting up to
10 s, then answering `BUSY` if a runner still holds the session), publishes a closed generation and takes
the session's jobs off the root's queue (`filesystem_session_store/lifecycle.rs`, `close_session`); the
files stay until a later `vsift session clean`, which needs the session closed or expired
(`docs/guide/clean-up-and-uninstall.md` sections 1 and 3; cli-v1: "physical cleanup requires a later
`clean` invocation; no daemon or secure deletion is promised"). The old sentence was wrong about the CLI
too. The tool's description repeated it ("This deletes the session's disposable data").

**As amended:** `session_close` runs `session close`: it stops the session's running work and ends the
session for good (no tool can read it again), and its files stay until the person runs
`vsift session clean`, which the server never exposes. Nothing the server exposes deletes anything. The
recording itself is never touched. The description, `mcp-v1.md` and `docs/agents/mcp.md` say so.

**`destructiveHint` stays true.** The MCP specification gives `false` the meaning "only additive
updates"; a close cancels a running transcription and permanently ends the session's use, which is not
additive. **For a client that refuses such tools when nobody approves them** (Codex with
`approval_policy="never"` refused it in the trial's pilot): it cannot close a VSift session over MCP; a
background transcription it started runs to its end; the session stays open until it expires 24 hours
after it was opened; and its files stay until `vsift session clean`. That is the client's own policy.

**Not chosen: making it delete.** A close that also removed the session's folder would be a new
storage-lifecycle operation (removal inside a close, a file another program holds open on Windows, a crash
part-way), and it would make the MCP close differ from the skill's and the CLI's. Removing a closed
session's files at close, on every path, is a product question of its own, outside `0.4.1`.

**Tests:** `vsift-mcp` unit tests (`the_skeleton_attaches_the_skill_s_check_image_after_the_envelope`,
`a_valid_check_hands_back_the_block_it_checked`); `mcp_cli_contract.rs`
(`session_and_handoff_tools_answer_what_their_commands_answer`: the skeleton's check image equals the
embedded file, a valid check hands back a block whose JSON is the draft and an invalid one does not, and a
closed session stays listed until `session clean` removes it; the frozen catalogue with the three new
descriptions); `skill_contract.rs` (`no_text_of_the_mcp_server_holds_a_check_code`).

### The transcript before the visual index (section 6; Q14, the second pull request)

**Why.** In the trial on `0.4.0-rc.2` the transcript stream of the 25-minute recording started about 81 s into the job,
after the video's visual index, and was readable at about 109 s. An assistant that read early was refused for close to
two minutes, and some stopped there (L-285). The maintainer's decision for `0.4.1` covers the transcript starting, and
becoming readable, sooner.

**What changes.** A `prepare` job runs `first` (when named), `transcript`, then `visual`
([ADR 0033](0033-progress-during-long-transcriptions.md), the amendment of D6 of 2026-12-14). On the same recording the
first part is readable about 28 s after the transcript stream starts. Over MCP nothing reads the visual index
(`candidates` is not a tool, and `frame_get` by time does not use it), so the only thing an assistant sees is the order:
`job_status` lists the transcript before `visual`, and `visual` stays `not_started` while the transcript runs. The
`start_transcription` and `job_status` descriptions and the instructions say the transcript runs first and that a read
answers once `published_until_us` shows its first part; the running remediation says the same. The frozen catalogue
changes in those two descriptions only, within MCP contract 1. Nothing is mapped twice: the server forwards the CLI's
answers as before.

**Tests.** Opt-in with `FFmpeg`, `mcp_transcript_first.rs` (`an_assistant_reads_the_transcript_before_the_video_is_indexed`):
a watched job runs in the test's process with a stand-in recogniser held at its fourth chunk, and a `vsift mcp` server on
the same root sees `job_status` list `transcript` (running, published) before `visual` (`not_started`), and
`transcript_get` and `search` answer `partial`. The nightly workflow runs it beside `engine_growth`.

## Amendment, 2026-12-22: an assistant leaves its session open by default

**The decision (the maintainer, 2026-12-22): "Leave it open".** When it has finished, an assistant leaves its
session open, and its report says so (`lifecycle.action` `left_open`). It closes the session when the person
asks, and then its report says `closed`. This replaces "close the session" in section 3's method, and
"that it closes its session" in section 16's trial conditions.

**Why.** The skill already worked this way: with no word from the person, the session stays open so that they
can check the citations, and it expires 24 hours after it was opened unless it is renewed. `session_close` ends a session for good and stops a
transcription that is still running, so a person who asked one more question had to open and transcribe the
recording again. This record's method said the opposite of the skill, and the trial's question never asked for a
close.

**What the trial checks now.** G5 passes when the report agrees with the session's real state after the run:
`left_open` and listed as `open`, or `closed` after a completed `session_close` and listed as `closed`. A session
the report is not about must still be closed. **The gate changed after `0.4.1-rc.1` failed it;** that trial stays on
record as a failure. A new one on the same published bytes passed on 2026-12-22: 5 of 5 counted Claude Code runs. Three left
their session open and two closed it, and every report said so truly; under the old gate those three would have failed, and
the trial with them ([`trials.md`](../agents/trials.md#g5-changed-on-2026-12-22-after-041-rc1-failed-it)).

**The tool texts.** `0.4.1` ships those of `0.4.1-rc.1`, and they are mixed: `session_close`'s description says
to close the session when the investigation is done, and the server's instructions say "If you will close the
session" (recorded as L-306 in the register of `release/0.4.x`). In the release after `0.4.1` they follow this
decision (story C21). The instructions and `session_close`'s description say to leave the session open and to
close it only when the person asks. A valid check of a draft that says `closed`, while the session is still
open, asks for `session_close` before the final message ([`mcp-v1.md`](../contracts/mcp-v1.md)).

### Note, 2026-12-22: the trial under the changed G5

**The new trial passed: 5 of 5 counted runs on the published `0.4.1-rc.1`,** G1 to G5, with no G4 failure. Section 16's condition is met
for one client, Claude Code, on one recording; Codex was not tried.

**Read it with three things beside it** ([the reading](../planning/p14-agent-trials/mcp-reading-0.4.1-rc.1.md)):

- **The gate changed, not the product.** The trial of 2026-12-20 on the same bytes stays on record as a failure, beside this one.
- **The three reports that left the session open also said the transcription would go on, or was going on.** It had stopped with
  the client ([L-220](../planning/known-limits.md#l-220)). No gate checks that. In the release after `0.4.1` the server's
  instructions ask for no such promise (story C21).
- **The five records' `vsift_commit` names the harness's checkout,** not the build under test; the reading gives the build's.

### Note, 2026-12-28: the trial on the published `0.5.0-rc.1`

**Passed: 5 of 5 counted runs,** G1 to G5, with no G4 failure, under the gates of 2026-12-22 and the new texts of #747 and #760
([the reading](../planning/p14-agent-trials/mcp-reading-0.5.0-rc.1.md)). Section 16's condition is met again for one client, Claude Code, on one
recording. All five left their session open and said so. None said that an unfinished transcription would finish by itself, which
all three such reports did on `0.4.1-rc.1`; none warned that it may stop when the client exits ([L-220](../planning/known-limits.md#l-220)).

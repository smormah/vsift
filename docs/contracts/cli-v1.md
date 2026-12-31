# CLI and JSON contract v1

Status: published v1 boundary. Every command of the namespace table below is operational:
`setup check/plan/install/list/repair/rollback/remove/configure/configure-model` (`setup
install` since P13 PR 4, the managed lifecycle commands since PR 6), foreground `ingest`
(including supplied-transcript import), the P05 `session` lifecycle, `transcript get`,
`transcript retranscribe` (local speech recognition), `search` (P08 transcript search),
`candidates` (P08 visual candidates), `changes` (0.3.0, what changed on screen), `frame get`,
`frame neighbours`, `frame burst`, `crop` and `audio` (P09 evidence navigation), `job status`, `job resume` and `job cancel` (P10
recoverable jobs), `job run`, `job batch` and `session init-workspace` (P11 worker host),
`bundle validate` and `handoff check` (P13 PR 5). Since P13 PR 6 no command answers
`COMMAND_NOT_IMPLEMENTED`: the code stays in the v1 failure taxonomy (a command reserved
in a later version would answer it with exit 2) and its frozen examples stay as envelopes.
Reserving a command does not claim its media, provisioning, or worker behavior is
implemented. The P11 worker contracts (the batch summary and its events) are in "P11
worker contracts and events". The readable text printed without `--json` is not part of
the contract (see "Human-readable text").

## Command namespace

Help comes in three lengths, a person's first. Plain `vsift` prints a few lines on where to start
and runs no check. `-h` gives the commands in groups, or a command's usage, key options, examples
and guide page. `--help` gives every option, and `vsift help [<command>...]` is the same. Top-level
`vsift --help` then ends with what an assistant without the skill reads, the worked example "A typical
investigation": the commands a first investigation runs in order (setup check, ingest with or
without a supplied transcript, search and transcript reads, candidates, frames, handoff check,
close), citing the id behind every fact, reading small numbers, the ready-made workflows, the
`--limit` and `--max-frames` ranges, a note that `--session-root` and `--host-isolation` are
operator options an agent leaves out, and how to read a failure. All of it is help text, not a JSON
contract (P14 PR 7, #454); tests parse every command it names and hold each command to its examples
and guide page.

Since `0.4.1` (#713) the `--help` of each of the nine commands the skill reserves for the person's
say-so (`setup configure`, `setup configure-model`, `session renew`, `session retain`,
`session clean`, `job cancel`, `ocr`, `clocks` and `transcript name-speaker`) carries one sentence
right after its summary line: "Run this only when the person asked for it." No other command carries
it, and the assistant's part of `vsift --help` names the nine once, beside its rule for `watch`. A
test in the skill contract guard holds the rendered help of every command to this. It is help text,
not a JSON contract.

Global output options are `--json` for one terminal JSON document and
`--events jsonl` for a JSON Lines stream. They are mutually exclusive.
`--session-root <absolute-dir>` explicitly selects a private disposable
workspace; otherwise P05 uses the per-user application cache. The first command
that needs the root creates it. Commands that race to create it converge on one
root: the others wait at most five seconds for the creator and use the root only
after the full ownership and privacy checks, failing with `BUSY` if it is still
being created. An existing directory that VSift did not create is never adopted: the command
fails with `INTEGRITY_FAILURE` and a remediation that says so and names the fix (see "Private
per-user folders").
`--host-isolation process-only|strict-linux` (P11 PR 2; default `process-only`)
selects the isolation a command runs under: `strict-linux` is accepted only when the
kernel attests the strict worker controls, and otherwise the command answers
`ISOLATION_UNAVAILABLE` (exit 2) before any work (see "P11 worker workspaces, admission
and isolation").

**Interruption (P10 PR 3).** While a long command runs (`ingest`, `transcript
retranscribe`, `candidates`, `changes`, `ocr`, `frame get/neighbours/burst`, `crop`, `audio`,
`job resume`, `watch`), the first `SIGINT` or `SIGTERM` (Unix) or console Ctrl-C or Ctrl-Break
(Windows) cancels it: it stops at its next boundary (a provider process is stopped, on
Unix with `SIGTERM` to its process group and a kill after 5 s, on Windows at once) and
writes its one documented terminal result: `CANCELLED` (exit 6), or the `partial`
result of `candidates`, `changes`, `ocr` and the evidence commands, which commit what they
finished. A
second interruption kills running providers without the graceful wait; either way the
process exits only after every provider it started has been reaped, within the
supervisor's 5 s + 5 s budget. An `ingest` copy is checked every 64 KiB; a
retranscription stops before its commit, and one already committing completes. Every
other command is short and keeps the operating system's default (an interruption ends
it; a commit is never half-visible). On Windows a console event reaches every process
on the console, so `vsift` starts each provider in a console of its own, without a
window: the event reaches `vsift` alone, which stops its providers itself, and
`vsift`'s own console interrupt is no longer reported as a provider's own failure
(#404). A process that inherited the "ignore
Ctrl-C" attribute is never told about a Ctrl-C (only Ctrl-Break); see L-053. A command
stopped between two provider calls answers `CANCELLED`, never that a tool could not run
(#404).

| Command | Contract purpose | Implementation packet |
| --- | --- | --- |
| `setup` (plain) | The setup door for a person at a terminal: the check, one offer and one question, and an install only on a typed yes (ADR 0036). With `--unattended --install <parts>` it installs the named parts without asking and reports pass, fail or error; `--json` gives the `setup` result ([`setup.schema.json`](../../schemas/v1/setup.schema.json)). Attended, `--json` and `--events` answer `INVALID_ARGUMENT`; unattended, `--events` does | Since 0.3.0 (ADR 0036; the unattended form with the second pull request) |
| `setup check` | Read-only dependency diagnosis | Implemented |
| `setup configure` | Persist an explicit user-managed executable path without running it (`ffmpeg`, `ffprobe`, `whisper`; `ocr-runner`, `yt-dlp` and `js-runtime` since 0.3.0) | Implemented in P06 (scope narrowed by ADR 0015) |
| `setup configure-model` | Persist an explicit user-managed model file path; since `0.4.0` only a reviewed pinned model, identified by size and SHA-256 | Implemented in P06 (scope narrowed by ADR 0015); refusal `0.4.0` |
| `setup plan` | Read-only diagnosis plus exact reviewed catalogue actions and digest (Ubuntu 24.04 x86-64, Windows x86-64 and macOS arm64, see "Catalogues per target"); manual guidance on unaccepted targets | Implemented in P06 (read-only plans); Windows and macOS catalogues since 0.3.0 (ADR 0032) |
| `setup install` | Apply an accepted plan (Ubuntu 24.04 x86-64 or Windows x86-64): download (or import from `--artifact-dir`), verify, stage, smoke and activate each managed component | Implemented in P13 PR 4 |
| `setup list`, `setup repair` | Read-only: the managed versions of each component and whether each verifies; a diagnosis and the plan of existing commands that fixes it | Implemented in P13 PR 6 |
| `setup rollback`, `setup remove` | Select the previous or a named verified managed version; remove a version, a component or abandoned stages | Implemented in P13 PR 6 |
| `ingest` | Open a disposable source-bound session; optionally import a supplied SRT/WebVTT transcript | Implemented in P05; transcript import in P07 increment 2 |
| `session list/status/close/renew/retain/clean` | Session and retention lifecycle | Implemented in P05 |
| `session init-workspace` | Create a worker workspace: an explicit root with an immutable operator policy (durability, admission capacity, session retention) | Implemented in P11 PR 2 |
| `transcript get` | Bounded, pageable timestamped transcript segments | Implemented in P07 increment 2 |
| `transcript retranscribe` | New local-ASR transcript revision, whole source or one range; a recoverable job since P10 PR 2 | Implemented in P07 increment 3b |
| `search` | Bounded, ranked literal transcript search with honest coverage | Implemented in P08 PR 1 |
| `transcript speakers` | Speaker labels by voice (S1, S2, ...) for a transcript revision, from an external diarization engine, with honest coverage; provisional labels, segment precision | `0.3.0` (ADR 0031) |
| `transcript name-speaker` | Record or clear the user's verified name for a speaker label, as the next speaker record | `0.3.0` (ADR 0031) |
| `candidates` | Bounded visual-candidate retrieval with honest coverage; analyses missing windows first | Implemented in P08 PR 4 |
| `changes` | Bounded pages of what changed on screen in a range: each change's exact before and after frames as frame evidence, and the rectangles where they differ; analyses missing windows first, as `candidates` does | 0.3.0 (ADR 0034); `--crops` cuts each change's two largest regions out of both frames |
| `clocks` | Opt-in, bounded, resumable: finds the clocks in what `ocr` read and how each moves against the video; only `--screen-zone` and `--accept-gap`, on the user's word, change a clock time | 0.3.0 (ADR 0029, stage 2) |
| `ocr`, `ocr search` | Opt-in, bounded, resumable reading of on-screen text off the candidates' frames and one frame a period, with the optional OCR runner; `ocr search` pages it with frame, time and region, with or without a transcript, and `search`'s first page shows it beside the transcript | 0.3.0 (ADR 0030); the runner's hosted parity run and its managed install are in progress |
| `frame get/neighbours/burst` | Exact source frames, their neighbours and bursts, with requested and actual time, lineage and reuse | Implemented in P09 PR 3 |
| `crop`, `audio` | Native crops of frames and crops; bounded WAV clips of the source audio | Implemented in P09 PR 4 |
| `bundle validate` | Bounded data-only bundle validation | Implemented in P05 |
| `bundle search` | One literal search over the transcript and on-screen text of retained bundles the caller names, with coverage for each recording | Implemented in 0.3.0 (ADR 0035) |
| `job status/resume/cancel` | Report, continue or cancel one recoverable job by its id | Implemented in P10 PR 3 |
| `job run` | One versioned worker request in a worker workspace, recorded under its operation id: replay, conflict, busy and continuation; two-stage shutdown | Implemented in P11 PR 3 |
| `job batch` | A finite JSON Lines file of worker requests, at most `--concurrency` at once, each line independent; one summary and the D5 exit | Implemented in P11 PR 4 |
| `handoff check` | Check an agent's draft report against the skill's handoff schema and rules, answering `data.valid` with typed findings that never repeat the draft | Implemented in P13 PR 5 |
| `handoff skeleton` | Print a valid handoff that states nothing yet, with one open session's ids filled in, for an agent to fill in instead of building the JSON from a template | Implemented in 0.3.0 (ADR 0038) |
| `handoff finish` | Check a draft with the session's records and, only when it passes and states the write, retain the session to the new directory `--retain` names or close it (`--close`): the closing steps in one call | Implemented in 0.3.0 (M5b; ADR 0023 note of 2026-11-09) |
| `skill install` | Copy the skill this binary was built with into the folders the named AI coding clients read, never replacing anything without `--replace` | Implemented in 0.3.0 (ADR 0038) |
| `skill status` | Report what is at each skill folder, read without following a link, and the skill's files | Implemented in 0.3.0 (ADR 0038) |
| `skill show` | Print one text file of the embedded skill, by its manifest name | Implemented in 0.3.0 (ADR 0038) |
| `mcp` | A local MCP server for one client over standard input and output: twelve tools, each running one command of this table with `--json` and returning its envelope; its own contract is [`mcp-v1.md`](mcp-v1.md). Its answers are MCP messages; the envelope of command `mcp` names only a failure before it serves | `0.4.0` (ADR 0039) |
| `watch` (also `vsift <video>`) | A person's action: a readable transcript, subtitles and the screen changes with their frames, written beside the video or into `--output`, never replacing a file; every output names the video's SHA-256, and the frame list every frame's | 0.3.0 (ADR 0037); first pull request: files written once at the end, ADR 0033's live line as progress |

### P05 disposable sessions and bundles

```console
vsift ingest ./recording.mp4 --json
vsift session list --json
vsift session status ses_0123456789abcdef --json
vsift session renew ses_0123456789abcdef --json
vsift session retain ses_0123456789abcdef --output ./evidence --json
vsift session retain ses_0123456789abcdef --output ./portable --include-source --json
vsift bundle validate ./portable --json
vsift session close ses_0123456789abcdef --json
vsift session clean --expired --dry-run --json
vsift session clean --expired --json
```

`ingest` stages and hashes one local source, returning its session/source IDs,
source bytes, committed generation, `process_crash_consistent` publication (or
`os_crash_durable` in a durable worker workspace, P11) and an RFC 3339 expiry.
Without `--transcript` it does not start setup, transcription or indexing, and it starts
FFprobe only once, to read the source's two recording-time tags (time anchoring, below),
and only when the media tools are set up and a recorded verification pass already covers
them (`setup check` and every media command record one); it never starts a verification
and never fails because of the tags (until `0.3.0` a plain ingest started no FFmpeg at
all). Supplied-transcript import is described in the next section.

**Time anchoring (`0.3.0`, [ADR 0029](../decisions/0029-time-anchoring.md)).** Every
timestamped result can say when, by the real-world clock, its moment happened, so a
remark can be matched with server logs. `ingest --recorded-at <TIME>` states the
recording's start in RFC 3339: with an offset (`2026-10-21T14:03:12+01:00`, an exact
instant and the local time), with `Z` (an instant whose local zone is not stated), or with
no zone (`2026-10-21T14:03:12`, a local time whose zone is unknown, which names no
instant); fractions past six digits are dropped, `-00:00` means UTC with the local offset
unknown, and anything else is `INVALID_ARGUMENT` before anything is read. The session's
clock times come from the first of its anchors, in this order: the operator's statement
(`operator`, confidence `exact`), the recording app's own local-time tag
`com.apple.quicktime.creationdate` (`quicktime_creationdate`, `high`), and the container's
UTC `creation_time` (an MP4 movie header or Matroska's `DateUTC`;
`container_creation_time`, `medium`: many tools write the time they encoded or remuxed
the file, and some devices the end of the recording). A tag earlier than 1995 or more
than a day after the ingesting host's clock is no recording's time and is dropped; a tag
that does not parse is left out. **A file's modification time is never used**: for most
files a person is sent it is the time of a copy, a download or an unpacking, and nothing
in the file says which. The anchors are stored with the session when it opens (an older
release reads such a session as damaged, as for every additive lifecycle member, known
limit L-044) and are reported, only when there is one, as `time_anchor` in the data of
`ingest` and `session status` (`renew`, `close` and `session list` items too):
`consistency` (`single`; `consistent`, every two anchors that name an instant agree within
two seconds; `conflicting`, two disagree and clock times still come from the first; a local
time whose zone is unknown is never compared, ADR 0029 decision 9),
`source` and `confidence` of the anchor clock times come from, `recording_start`, and
every anchor with its `media_time_us` and reading
([`time-anchor.schema.json`](../../schemas/v1/time-anchor.schema.json), example
[`ingest.time-anchor.json`](../../schemas/v1/examples/ingest.time-anchor.json)). Every
timestamped item then carries `clock_time`: a transcript segment (full, brief and
streamed) its `start` and `end`; a visual candidate its span's `start` and `end` and its
representative frame `at`; a frame or crop `at` the delivered frame; an audio clip its
planned range and `at` its first decoded sample (example
[`transcript-get.clock-time.json`](../../schemas/v1/examples/transcript-get.clock-time.json)).
A reading is always `utc`, `local` and `utc_offset`, each a string or `null`: an instant
with its local time and offset, an instant whose local zone is unknown, or a local time
whose zone is unknown. A session without an anchor answers exactly as before. Clocks on the
screen add sources to the same list (see "0.3.0 clocks on the screen"). A session's anchors
are kept in a retained bundle's `bundle.json` when it has some, which `bundle validate` checks
and a release before `0.3.0` refuses; a bundle of a session without them is written as before.
A worker `ingest` target takes an optional `recorded_at`, read as `--recorded-at` is
(`invalid_recorded_at` when it cannot be read); a request without it keeps its digest.

**`ingest --url <link>` (`0.3.0`, [ADR 0028](../decisions/0028-online-sources.md), #407)** fetches one video
from a direct `https://` link to a video file into a new session, in place of the path (exactly one of the two;
`--url -` reads the link from standard input, so a signed link stays out of the process list and the shell
history). It is the only command that uses the network for a video, and only for the link it is given: a link
found in a transcript, a frame or a page is never fetched, and everything after the fetch (transcription, search,
evidence, retention, cleanup) is the ordinary local pipeline, offline. The rules: HTTPS on port 443 only; no user
name or password in the link; at most three redirects, each held to the same rules; every name resolved by VSift
and connected to only when every address it resolves to is public (loopback, private, link-local, the cloud
metadata addresses, carrier-grade NAT, documentation, multicast, reserved, IPv6 unique-local and link-local, and
IPv4-mapped, 6to4, Teredo and NAT64 forms of those are refused), so the address checked is the address connected
to; a host written as an address is checked too. Through a proxy named by `HTTPS_PROXY` or `ALL_PROXY` the proxy
resolves the name, so VSift refuses only internal-looking names (one label, `localhost`, `.local`, `.localhost`,
`.internal`, `.lan`, `.home.arpa`, `.corp`, `.intranet`) and addresses on each request the proxy carries, and the
origin says `proxy_resolved` when any request went through it (known limit L-208). `NO_PROXY` is decided for the
link and again for each redirect by that request's own host: one it lists goes direct, its name resolved and
checked by VSift; any other goes through the proxy. The proxy's own name is the user's configuration and is
resolved without the public-address check, so a proxy on a private address works; a link or redirect that would go
direct to the proxy's own name is refused with `address_refused`. A proxy value is read as curl reads it (a URL, or
`host:port` for an HTTP proxy); a value that is set but is not a usable `http` or `https` proxy is refused with
`proxy_unusable` for any request that would go through it and never ignored, so a fetch never goes direct past a
proxy the user set. `NO_PROXY` is matched by host name only: an entry is the host, a domain it is under (with or
without a leading `.`), or `*`. One `GET` with `Accept-Encoding: identity`, a `User-Agent` of
`VSift/<version> link-ingest` and nothing personal: no cookie, no `Authorization`, no `Referer`. Only a complete
`200 OK` identity body is accepted; a text content type stops at once as a web page, and the first 12 bytes must be
an MP4/MOV (`ftyp`) or Matroska/WebM file. `--max-download-bytes` (default 4 GiB, at most 20 GiB) and
`--max-download-seconds` (default 1800, at most 14400) bound it; bytes are counted as they arrive, a declared length
over the limit is refused before the body, and a transfer with no byte for 30 seconds stops. Free space is checked
for a declared length before the body, and for a body without one 64 MiB at a time as it arrives, so a small video
sent without a length needs room for itself, not for the download limit; a shortage is `STORAGE_IO` (exit 7), as for
a copy. The body is written
straight into the session's own private source slot, so a fetched video is a session artifact like a copied one
(closed, expired and cleaned with the session; retained only with `session retain --include-source`); a fetch that
fails leaves no file and no session. **The link is never stored, printed or logged**: `ingest` and `session status`
data (and `renew`, `close` and list items) carry an `origin` (`kind` `direct_https`, `link_sha256` of the link as
parsed, `requested_host`, `final_host`, `redirects`, `address_check` `direct` or `proxy_resolved`, `retrieved_at`
and `bytes`; example [`ingest.url.json`](../../schemas/v1/examples/ingest.url.json)), absent for a local file. A
link that cannot be fetched answers the new code `SOURCE_FETCH_FAILED` (exit 3) with `error.reason` (`not_https`,
`credentials_in_link`, `port_not_allowed`, `address_refused`, `tls`, `redirect_policy`, `http_status`,
`proxy_auth`, `proxy_unusable`, `offline`, `stalled`, `deadline`, `size`, `partial`, `compressed`, `web_page`,
`not_a_video`, `truncated`, `strict_isolation`) and a fixed remediation that names the online step and says local
files are not affected; it never echoes the link, the server's text or proxy credentials (example
[`ingest-url-address-refused.json`](../../schemas/v1/examples/ingest-url-address-refused.json)).
**A public video page (`0.3.0`, ADR 0028 sections 4.6 to 4.8, #409).** A link that answers with a web page goes
to yt-dlp when one is set up; with none, the refusal stays `web_page`, whose remediation has `required_authority:
"user_confirmation"` and names the optional `online_links` group (with `vsift setup plan --profile desktop
--include online_links` as its command on Linux x86-64, Windows x86-64 and macOS arm64; before `0.5.0` on Linux only) or, elsewhere, `vsift setup configure yt-dlp
--executable <absolute-path>`, with no command because only the user knows the path. VSift keeps no list of sites.
Resolution is by pair: a registered yt-dlp comes first and runs with the registered runtime or with none, never the
managed Deno; a managed yt-dlp runs with the managed Deno only. A host written as an address, or an internal
name, never reaches yt-dlp (`address_refused`), because yt-dlp connects with no address policy (known limit L-209).
yt-dlp runs with an explicit argument array and an environment that holds only its private temporary folder, `HOME`
set to the same folder, the proxy variables VSift honours, and what stops plugins and update checks. The video must
be one finished video of at most 4 hours, offered over HTTPS as MP4 or WebM. A page that states no length is fetched
(since `0.5.0`), and if its file is over 4 hours, the first command that reads the media refuses it with `INVALID_SOURCE`,
as for a local file. The download limits above hold, counted
on disk, and no growth for 30 seconds after the first byte stops it. Separate audio and video are joined by the
verified FFmpeg as a stream copy. The `origin` has `kind` `platform_page`, `provider`, `video_id` only when the site
reports the video public and `video_id_sha256` otherwise, `link_sha256`, `yt_dlp` and `js_runtime` (`source`
`managed` with `catalogue_version`, or `user_managed` with `version` and `sha256`; `js_runtime` absent when none
ran), `address_check` only as `proxy_resolved` (a proxy variable was handed to yt-dlp; its absence does not mean the
connection was direct, because a user's yt-dlp on Windows or macOS can use a system proxy, L-209), `retrieved_at`,
`bytes` and `joined` (`single_file` or
`audio_video`); example [`ingest.page.json`](../../schemas/v1/examples/ingest.page.json). It never holds a title, an
uploader, a description, an upload date, a format's URL or a header. Further `error.reason` values for a page:
`login_required`, `age_restricted`, `bot_check`, `drm`, `region_blocked`, `private`, `removed`, `unsupported_site`,
`extractor_broken`, `js_runtime_missing`, `network`, `playlist`, `live`, `too_long`, `not_https_format`,
`unexpected_output`, `media_tools_missing` (separate streams and no verified FFmpeg) and `online_step_failed`.
yt-dlp's text chooses a reason and is never echoed, stored or logged.
**`SOURCE_FETCH_FAILED` is `retryable: false` as a code, whatever its reason:** nothing retries it automatically.
The reasons `offline`, `stalled`, `truncated` and `deadline` describe a transfer that may succeed if the caller
runs the command again (with a longer `--max-download-seconds` for `deadline`), as their remediations say; that
retry is the caller's decision, not the envelope's. With
`--host-isolation strict-linux`, which allows no network, it answers `strict_isolation` before anything is fetched,
and a worker job request takes no link. A development build resolves no name (the P13 network guard), so it
answers `offline` for any public name unless `VSIFT_DEV_PUBLISHER_NETWORK=allow`. `DOWNLOAD_FAILED` stays the code
of `setup install`'s publisher downloads. The source must be an
absolute local path to a regular file (a relative path is read from the folder the command
was run in). **A named pipe (FIFO), a device file or a UNIX socket is refused without being opened**
(since `0.2.2`, #264): its directory entry says what it is, and nothing opens it, because opening a pipe
waits for a writer that may never come (`0.1.0` hung there until it was killed) and opening a device can act
on it. A named pipe and a device answer `INVALID_SOURCE` (exit 3) and a socket `STORAGE_IO` (exit 7), the
codes each had before (from `0.2.0` a pipe was opened without waiting and found to be no regular file; a
socket's open always failed), because changing a published failure code is not additive within v1 (known
limit L-127). All three now carry one remediation where they had none: the path is not a regular file but a
named pipe, a device or a socket, VSift does not open those, nothing was read, and to name the video file
itself (examples [`ingest-source-special-file.json`](../../schemas/v1/examples/ingest-source-special-file.json)
and [`ingest-source-socket.json`](../../schemas/v1/examples/ingest-source-socket.json)). A supplied transcript's
path is answered alike. The handle's own type is still checked after the open, which does not wait either, so
an entry swapped for one of these between the look and the open is refused as `INVALID_SOURCE`, as before.
A pipe or a device that the account may not read keeps the answer its refused open gave, `STORAGE_IO` with the
access-denied remediation (below): VSift asks whether it may read the entry, which opens nothing. A folder on Linux and macOS is opened and found to be no regular file, `INVALID_SOURCE`
with no remediation, as before; **on Windows, which refuses to open a folder
as a file, a folder is `STORAGE_IO`, as in `0.2.0`, and since `0.2.1` carries a remediation that says it
is a folder** (see the next paragraph). Tests pin the pipe, the device and the socket on Linux and macOS.
**A path that names no file, names a folder (Windows), or may not be read keeps `STORAGE_IO` (exit 7) and, since
`0.2.1` (#369), says which.** A name that is not a file, or a folder on the way to it that does not exist (the
commonest first mistake: a mistyped name, or a command run from another folder, since a relative path is read from the
folder the command was run in), answered `STORAGE_IO` with an empty `remediation` in `0.2.0`. The code, the fixed
message, `retryable` and the exit status are unchanged, because changing a published failure code is not additive within v1
(known limit L-127); the `remediation` carries one fixed-prose entry that says what happened. For a path that names no file
it says that no file is at the path, that nothing was read or copied and no storage failed (the code is the closest published
one), that a relative path is read from the folder the command was run in, to check the spelling and the folders or give the
full path, and, for an agent, to ask the user for the path instead of guessing (example
[`ingest-source-not-found.json`](../../schemas/v1/examples/ingest-source-not-found.json)). For a folder it says it is a
folder and to name the file itself (example
[`ingest-source-is-folder.json`](../../schemas/v1/examples/ingest-source-is-folder.json)). For a file the operating system
refused to open it says the account VSift runs as may not read it, to report that to the user and not to change permissions
(example [`ingest-source-access-denied.json`](../../schemas/v1/examples/ingest-source-access-denied.json)). The three texts
name no path. Only what the operating system names plainly is told apart: any other failure to open a path stays
`STORAGE_IO` with no remediation. A supplied transcript's path (`--transcript`) is answered alike. A link as the file itself
is the case below, unchanged.
**A source over the 20 GiB limit is refused as `INVALID_SOURCE` (exit 3), whatever the free space,** and nothing is
copied: the size limit is the first refusal, and the room check below does not look at a source the limit refuses. This is
the answer 0.1.0 gave. The first release candidate (`0.2.0-rc.1`) gave `STORAGE_IO` to a source that was both over the
limit and larger than the free space, because the room check added for #266 ran first; that changed a published failure
code, which is not additive within v1, and was fixed for the second candidate (#310).
**A link as the file itself is refused.** A source (or a supplied transcript) whose own final path
component is a symbolic link is refused and nothing is read or copied: the answer is `STORAGE_IO` (exit 7), the
code 0.1.0 already gave, with a remediation that says links are not followed and to name the file the link
points to. The code stays because changing a published failure code is not additive within v1; it says
a disk failed, which is not what happened (known limit L-127). The folders on the way to the file are
resolved as the operating system resolves them, so a link in a parent folder is followed; only the file
itself must not be a link. A worker request answers a link differently, and unchanged since 0.1.0: it names a
path inside an operator's `--input-root`, so a link anywhere on that path is `path_outside_input_root`
(`INVALID_ARGUMENT`).
**A source within the size limit that does not fit the session root's filesystem** is refused with `STORAGE_IO`
(exit 7), the code the CLI path gave, and a remediation that says nothing is damaged, tells the user to free space (or
an operator to name a folder on a drive with more room with `--session-root`) and to retry (since P14 PR 7,
#266). `ingest` checks the source's size (plus a 16 MiB margin for the session's records) against the
free space before it copies anything, after the size limit above (a source over the limit is not asked for room), on Unix
and, since the change that brought the check to Windows (#266, cycle 1 of 0.2.2, not released), on Windows too, where the
space free to the user on the session root's volume is read; a write that runs out of room during the copy gives the same
answer. The desktop check is best effort: a filesystem whose space cannot be read, or that reports none available, is not
checked (known limit L-061).
The code stays because changing a published failure code is not additive within v1 (known limit L-127). A
worker workspace keeps its 1 GiB reserve and its `RESOURCE_LIMIT` answer, unchanged, and its order too: the reserve is
checked first, as in 0.1.0, so a source over the limit that is also larger than the workspace's free space less the
reserve is `RESOURCE_LIMIT` there.
**A source whose copy into the session takes longer than ten minutes** is stopped and refused with `INVALID_SOURCE`
(exit 3), the code this case has had since 0.1.0, and, since the third release candidate (#325), a remediation that
says what happened: the copy took longer than the ten-minute limit, the video itself was not judged and may be fine,
nothing was committed, report it to the user, and copying the video to a local disk and running the same command on
that copy usually fixes it; the text adds that the folder that holds VSift's sessions can be the slow side instead (example [`ingest-copy-too-slow.json`](../../schemas/v1/examples/ingest-copy-too-slow.json)). Before,
the same answer came with no remediation and so said only that the video was invalid. The limit is on the whole copy
and it is fixed: no option raises it, the partial copy is removed, and running the command again starts from the
beginning. **Since `0.2.2` (#325) a copy that clearly cannot fit the limit is stopped early**, at the earliest after its
first minute: when, at the fastest speed measured over any ten-second span of its copy (a span of at least sixteen
64 KiB blocks), it would end after fifteen minutes or more. The answer is the same `INVALID_SOURCE` (exit 3), with a
remediation whose first sentence says the copy would take longer than the ten-minute limit and was stopped early, and
the same advice (example [`ingest-copy-stopped-early.json`](../../schemas/v1/examples/ingest-copy-stopped-early.json)).
A copy whose forecast is closer than that runs until the limit, as before (known limit L-140). A 20 GiB source needs about 34 MiB/s sustained to be copied inside it, which a slow disk,
a network drive, a removable drive or a cloud-synced folder that downloads on first read may not give (known limit
L-140). The code stays because changing a published failure code is not additive within v1 (known limit L-127). A
worker request (`job run`) copies its source with the same limit and reaches the same cause: its result's failure
code is `INVALID_SOURCE`, unchanged, and the command's error carries the same remediation. A supplied transcript has
no time limit of this kind (it is at most 8 MiB).
A session id that names no published session (never opened, still being opened by another
command, interrupted while it opened, closed and cleaned, or whose folder is gone) **keeps the code the
lookup always gave**: `STORAGE_IO` for an id with no session folder and no lock files,
`INVALID_ARGUMENT` for a folder that has no first generation yet, and `INTEGRITY_FAILURE` for a session
that was closed and cleaned (its lock files remain, so its missing folder reads as damage). The codes
are unchanged because changing a published failure code is not additive within v1 (known limit L-127).
Since P14 PR 7 (#277), `session status`, `session renew` and `session close` add a remediation that says
it is a missing session and not a diagnosis of the storage, and when it would be damage (a published
session whose folder was lost to real damage looks the same). **No other command is promised to carry
it:** `transcript get`, `search`, `session retain`, `candidates`, `frame`, `crop`, `audio` and `transcript
retranscribe` answer the same codes as before, and some of them reach the same lookup late and may
carry the remediation, which is not a contract.
Default sessions expire after 24 idle hours; renewals cannot extend beyond seven
days from open. A worker workspace sets its own retention (P11, below). Close and
cleanup return busy while active work holds the session. Expiry becomes visible at
the wall-clock boundary, but physical cleanup requires a later `clean` invocation;
no daemon or secure deletion is promised.

`session list [--cursor 0..255]` and `session clean --expired
[--cursor 0..255] [--dry-run]` return one bounded page of the hash-bucket index at a time.
`next_cursor` continues the scan; repeat until it is null. A page has at most
256 registrations. **Since `0.2.2` (#371) a page holds as many whole buckets, in
bucket order, as fit within those 256**, so a root of up to 256 sessions lists in
one call; it stops at the end of the index or before the first bucket that would
not fit, and `next_cursor` is that bucket's number. Until `0.2.2` a page was the
first bucket that held a session, so sessions spread over the buckets came back one
a page (three sessions took four calls). Nothing else changed: the members, the
cursor's range and meaning (a bucket number; a cursor from an older release
continues where it did), the empty final page and the per-item errors are as
before; a client that repeats until `next_cursor` is null reads the same sessions
in fewer calls, and a page of `session clean` without `--dry-run` may now remove
up to 256 sessions in one call, as one full bucket always could. An initializing registration is visible as such. A corrupt
or busy item is reported with an item error and a partial page rather than
silently omitted or used as deletion authority. **One exception: a registration
that is being removed at that moment** (by `session clean`, or by a failed open
removing its own, #277) **is not an error.** A listing does not show it this time
if its marker is gone or, on Windows, locked or being deleted; a listing may show
it as unavailable because it is busy; a clean does not report it at all once it
is gone and skips it as busy while another remover holds it. On Windows a clean
also skips as busy a session one of whose files another program (a scanner, an
indexer) holds open without sharing deletion, and a later clean removes it; that
item error was `STORAGE_IO` before 0.3.0 (#604).

`retain` requires a new absolute output directory and never overwrites one.
The output is owner-private and stays outside automatic cleanup. Both bundle
forms contain committed artifact bytes and a bounded v1 `bundle.json` written
last. Evidence-only exports omit the source and state that matching original
bytes are required for later re-extraction. `--include-source` copies and
verifies the private snapshot; it never moves or deletes the original. An
interrupted export can leave an incomplete private selected directory, which
`bundle validate` rejects. The retained lifecycle does not upgrade the
qualified publication guarantee; see [ADR 0013](../decisions/0013-retained-bundle-publication.md).
Since P09 PR 2 a bundle may also carry `evidence_record` artifacts
([`bundle-evidence-record.schema.json`](../../schemas/v1/bundle-evidence-record.schema.json))
with their `frame_png` and `audio_wav` files; `bundle validate` decodes each record
strictly and checks every item against its file (ADR 0013 note of 2026-09-26). The
frame commands write them since P09 PR 3 and `crop` and `audio` since PR 4 (see "P09
frames" and "P09 crops and audio clips" below).

### P07 supplied transcripts

```console
vsift ingest ./recording.mp4 --transcript ./recording.srt --transcript-offset 500000 --json
vsift ingest ./recording.mp4 --transcript ./recording.vtt --transcript-offset=-250000 --json
vsift transcript get ses_0123456789abcdef --from 5000000 --to 9000000 --json
vsift transcript get ses_0123456789abcdef --from 0 --to 12000000 --limit 50 --cursor "<next_cursor>" --json
```

`ingest --transcript <file>` imports one `SubRip` (`.srt`) or `WebVTT` (`.vtt`)
sidecar with the new session. `--transcript-offset <signed microseconds>` (default
0, at most 24 hours either way, only with `--transcript`) is added to every sidecar
timestamp to reach source time; it is recorded with the revision and with every
segment. Use `--transcript-offset=-N` or `--transcript-offset -N` for a negative
offset. The format is detected from content: a `WEBVTT` signature selects WebVTT,
anything else must be valid SubRip.

Import never needs whisper.cpp or model weights (ADR 0014). It does need FFmpeg and
FFprobe, resolved like `setup check` (a `setup configure` selection first, then the
filtered `PATH`), because the staged video is probed with the P04 adapter to learn its
duration. Everything that can fail without touching the session root runs first:
offset bounds, reading and parsing the sidecar, locating the tools and the automatic
media-tool preflight described below. Then the
source is staged and probed, the cues are aligned, and the source binding and the
transcript revision are committed in **one** generation. A rejected import therefore
never leaves an open session. When the rejection comes after staging (the probe or
the alignment failed), the engine removes the unactivated registration and its private
source copy at once, so nothing is listed and nothing is left to clean. Any other failure
of an `ingest` that was refused after its session was registered (a source that is not
media, a copy that does not fit, a cancellation) is treated the same way. Only the one
open that made a registration removes it, and only while its session was never published;
if the removal itself fails (a busy root), the registration stays listed as `initializing`
and `session clean` removes it as abandoned after the idle interval, as it also removes the
registration of a process that was killed while it opened a session. That interval is 24 hours
from the registration (`SessionLifetime::IDLE_SECONDS`) in every root, a worker workspace with a
shorter retention included (#277). On success `data.transcript` (schema
[`transcript-revision.schema.json`](../../schemas/v1/transcript-revision.schema.json))
describes the revision; a plain ingest omits the member, so its output is unchanged.
The revision is stored as a `transcript_record` session artifact, counted by
`session status` and copied into retained bundles. Its content is published as
[`bundle-transcript-record.schema.json`](../../schemas/v1/bundle-transcript-record.schema.json)
(frozen example [`bundle-transcript-record.json`](../../schemas/v1/examples/bundle-transcript-record.json)).
`bundle validate` checks every transcript record's size and digest and then decodes
it strictly with the same rules as a session read (unknown fields or values, broken
import invariants such as a segment not at its cue timing plus the offset, or a
record naming another source): a non-conforming record fails the bundle with
`INTEGRITY_FAILURE`, and a newer record version with `UNSUPPORTED_SCHEMA`. Imports
write record version 1, the version the published schema describes. Version 2 is
reserved for revisions produced by local speech recognition; the reader already
decodes it with the same strictness (its run provenance and every segment's
provider times must reproduce the stored ranges, and every carried segment must match
its inherited provenance). `transcript retranscribe` writes it, and the bundle schema
describes both versions. Versions above 2 are `UNSUPPORTED_SCHEMA`.

**Malformed-data policy.** A rejection is a typed failure; nothing is imported.

| Input | Policy | Code |
| --- | --- | --- |
| File over 8 MiB, line over 4,096 bytes, cue text over 4,096 bytes, more than 20,000 timed cues, or a stored revision record over 24 MiB | Rejected | `RESOURCE_LIMIT` |
| UTF-8 byte-order mark | Removed, then parsed | none |
| UTF-16/UTF-32 byte-order mark, invalid UTF-8 | Rejected; text is never lossily repaired | `INVALID_SOURCE` |
| LF, CRLF or CR line endings | Accepted and equivalent | none |
| Control characters other than tab (including C1 and U+2028/U+2029) | Rejected at their line | `INVALID_SOURCE` |
| Malformed timestamp (SubRip `H:MM:SS,mmm`, WebVTT `[HH:]MM:SS.mmm`), minutes or seconds over 59, missing `-->`, text after a SubRip end time, missing SubRip cue number, bad `WEBVTT` signature | Rejected at their line | `INVALID_SOURCE` |
| Cue ending at or before its start | Rejected | `INVALID_SOURCE` |
| Cue starting before the previous cue | Rejected (`out_of_order`); cues are never re-sorted | `INVALID_SOURCE` |
| Overlapping cues | Kept, each with its own timing; warning `overlapping_cues` | none |
| Text without cue timing, or a SubRip cue continued after a blank line | Rejected (`untimed_text`): untimed text cannot support a timestamp citation | `INVALID_SOURCE` |
| Timed cue with no text | Skipped; warning `empty_cues_skipped` | none |
| Recognised markup (WebVTT spans, timestamps and character references; SubRip `<i>`/`<b>`/`<u>`/`<font>` and `{\...}` blocks) | Removed from `text`; the payload as written is kept in `original_text`; warning `markup_removed` | none |
| Hidden characters (bidirectional controls, zero-width and other format or default-ignorable characters), written raw or, in WebVTT, as character references | Kept raw in `text` (references decoded) and as written in `original_text`; shown as `<U+XXXX>` in `display_text` (below) | none |
| WebVTT `<v Name>` naming exactly one voice | Provider speaker label (`imported_webvtt_voice`); an invalid or ambiguous voice is dropped with warning `speaker_label_discarded`. SubRip `Name:` prefixes stay text. | none |
| WebVTT `NOTE`, `STYLE`, `REGION` blocks and cue settings | Ignored (no cue text) | none |
| WebVTT `Language:` header with a well-formed tag | Revision language | none |
| No timed cue with text | Rejected (`no_cues`) | `INVALID_SOURCE` |

**Offset and alignment policy (T-02).** Only cues that lie wholly inside the probed
source timeline `[0, duration]` after the offset are imported. A cue entirely before
zero or after the end is left out with warning `cues_outside_source`; a cue crossing
either boundary is left out with warning `cues_crossing_source_boundary`. No cue is
ever clamped, trimmed or shifted, because that would cite text at a time it was not
written for. If nothing remains, the import is rejected with `no_cues_within_source`
(`INVALID_ARGUMENT`: check the offset and that the transcript belongs to the video).
An offset beyond 24 hours is `offset_out_of_range` (`INVALID_ARGUMENT`). Each warning
reports its count and first cue ordinal, and says whether it excluded cues; the
envelope `warnings` carry fixed prose for each kind. A result with warnings is still
`complete` (exit 0).

Rejections carry one `remediation` item with a fixed-prose summary naming the typed
reason and, where known, the line, for example `The supplied transcript was rejected
(invalid_timestamp) at line 6. ...`. It never contains transcript text, suggests no
command and requires no authority. See
[`transcript-rejected.json`](../../schemas/v1/examples/transcript-rejected.json). A
missing FFmpeg/FFprobe is `MISSING_CAPABILITY` with a remediation explaining that
import needs them but not Whisper; an unreadable sidecar is `STORAGE_IO` (since `0.2.1` a sidecar path that names no file,
names a folder or may not be read carries the remediation of its cause, as the source's path does, #369), and a
non-regular or unsafe sidecar path is `INVALID_SOURCE`, as for source media.

**Automatic media-tool preflight.** Before the first media stage of an operation that
runs FFmpeg/FFprobe on user media (today `ingest --transcript` and `transcript
retranscribe`; later frames and audio use the same hook), VSift proves the resolved pair works by running a
small reviewed test video built into VSift (F01) through the same probe, frame,
audio and visual-sampling steps an investigation uses and comparing each result with its known answers
(ADR 0015). It runs after the sidecar is parsed and the tools are located, and before
the session root is created or touched, so a failure writes nothing. There is no
separate command. Plain `ingest`, `setup` commands and `transcript get` never run it,
and it never needs Whisper or a model.

The first media operation with a given pair takes about 1–2 seconds longer (measured
on Windows 11 with FFmpeg 9.0: 2.5 s for the first F10 import, 0.7 s for the next).
A pass is recorded and reused while all of these stay the same: the canonical paths
of both executables and their size and modification time (plus device, inode, mode,
owner and change time on Unix, creation time and attributes on Windows), the
reviewed compatibility policy and test-video digest, the adapter profile, the
verification profile and the VSift version. Reinstalling, upgrading or reselecting
either tool therefore triggers one new check, and every pass ages out after seven
days. Executable contents are not hashed: hashing two ~100 MiB static builds would
cost every operation what the record saves, and would still miss shared libraries.

The record is `media-tool-verification/verified-v1.json` inside the private per-user
VSift directory that also holds `setup configure` selections (`%LOCALAPPDATA%\vsift`
on Windows, `~/Library/Application Support/vsift` on macOS,
`${XDG_CONFIG_HOME:-~/.config}/vsift` elsewhere). It holds at most eight
`{fingerprint, verified_at_unix_seconds}` entries of SHA-256 digests and times, never
paths, tool output or media, and is at most 4 KiB. The same directory is the parent of
the short-lived private workspace each check creates and removes. A check that is
killed cannot remove its workspace, so every preflight removes leftovers: only
directories named exactly `vsift-tool-verification-<16 hex>`, unchanged for at least
an hour and not locked by a running check, at most eight at a time, never following
links and never touching anything else. The record is an
optimisation, never an authority: a missing, corrupt, oversized, linked or
foreign-version record reads as "not verified", the check runs, and the record is
replaced. Writers use a non-blocking lock; a process that finds it held verifies
without recording rather than waiting. Failures are never recorded, and no record
problem can fail an operation. Deleting the directory is always safe.

A failed check is a failed operation (`status: "failed"`, `data: null`) with one
`remediation` item (`required_authority: "none"`, `command: null`) whose summary
begins with the fixed sentence `The selected FFmpeg and FFprobe failed VSift's
media-tool check at the <check> step (<reason>).`, where `<check>` is `preparation`,
`probe`, `frame`, `audio` or `visual_sampling` (verification profile 2, P08; profile 3, P09, adds frame listing, exact-timestamp extraction and a crop to the `frame` check) and `<reason>` is `process_failure`, `provider_rejected`,
`output_limit`, `unexpected_result`, `deadline`, `workspace`, `cancelled` or
`fixture_integrity`. Fixed prose for the reason and the next step follows; no path or
tool output is ever included. See
[`media-tool-verification-failed.json`](../../schemas/v1/examples/media-tool-verification-failed.json).

| Reason | Code | Next step in the remediation |
| --- | --- | --- |
| `process_failure`, `provider_rejected`, `output_limit`, `unexpected_result` | `MISSING_CAPABILITY` | Reinstall FFmpeg/FFprobe from a trusted build or register a working pair with `setup configure ffmpeg\|ffprobe --executable <path>`, then retry |
| `deadline` | `DEADLINE_EXCEEDED` | Retry when the machine is less busy; otherwise register a different pair |
| `workspace` (no private place to run the check) | `STORAGE_IO` | Make the per-user VSift directory private, writable and not full, then retry |
| `cancelled` | `CANCELLED` | Retry |
| `fixture_integrity` (the built-in test video is corrupt) | `INTERNAL` | Reinstall VSift |

The executable probes of `setup check` stay fast (`verification_scope:
executable_probe_only`), so FFmpeg selected as FFprobe passes those probes. `setup
check` runs this preflight only as part of its local-ASR verification (below), when
whisper.cpp and a reviewed model are also registered; otherwise the first media
command reports the failure at the `probe` step.

**Retrieval.** `transcript get <session> --from <us> --to <us> [--limit 1..100]
[--cursor <token>] [--revision <trv_id>]` returns the segments of the session's newest
revision (or, with `--revision`, of that revision) that
intersect the half-open range (a segment that started earlier but is still running
is included), in start order, 20 per page by default. `data`
([`transcript-get-data.schema.json`](../../schemas/v1/transcript-get-data.schema.json))
holds the revision summary, the range, the `items` and `next_cursor`. Each item is a
self-contained transcript evidence record
([`transcript-segment.schema.json`](../../schemas/v1/transcript-segment.schema.json)):
segment, revision, source and source-segment identities, `start_us`/`end_us`,
sanitized `text` (lines joined with `\n`), `display_text` (below), `original_text`
when markup was removed, `markup`, `speaker` (`label`, `display_label` and `origin`),
`confidence` (always `null` with origin `unavailable` for
imported text), `language`, `alignment` (origin, offset and the cue timing as
written) and `cue` (its ordinal and line in the file). `--limit` and `--cursor` are
additions to the reserved grammar, needed because overlapping cues make time-based
continuation lose or repeat segments. Pass `next_cursor` back with the same session
and range; it is bound to the revision (not the storage generation, so a renewal
keeps it valid), the range and the session expiry, and any other use is
`INVALID_ARGUMENT`. A session without a transcript, a closed or expired session, an
empty range, or a `--revision` the session does not hold is `INVALID_ARGUMENT`; the
first carries a fixed remediation naming `ingest --transcript` and `transcript
retranscribe`, the last one naming where revision identities come from. **Since `0.3.0`
(#517):** when a session has no transcript to read yet but a transcription job of it is
running, waiting to start or interrupted and resumable (`job resume` continues it), the
same read (`transcript get` and `search`) keeps the code, `retryable` and message, and
changes the remediation: it names the job in `error.affected_ids` (the session first, then
the job), says not to start another transcription (which would be refused as `BUSY`), and
suggests `vsift job status <job>` (`vsift job resume <job>` for an interrupted job) as its
command. A running or queued job is looked up first among the session's `prepare` jobs
(the one `job start` returned), else the newest; a job that failed, was cancelled or
succeeded does not count, and with none the fixed remediation above is unchanged (the
library reports the former as `EngineError::TranscriptPending`). No field is added; the
example is [`transcript-get.pending-transcription.json`](../../schemas/v1/examples/transcript-get.pending-transcription.json).
A job waiting in the root's queue is reported as waiting; its place in the queue is not in the fixed text: the suggested `job status` shows it as `queue_position`. **Since `0.4.0-rc.2` (#704)** the running and queued
remediations also say that the read was early, not wrong (the code's `retryable` is false and cannot say
so), that a watched run starts the transcript after the visual index (and any first window), and, for an
assistant over MCP, that the `job_status` tool runs the suggested command; read again once the job's
`transcript` stream runs or the job ends. **Since `0.4.1`** the running remediation says instead that a
watched run starts the transcript at once (after any first window) and publishes it in parts, and to read
again once the `transcript` stream shows `published_until_us` or the job ends. Code, `retryable`, message and command are unchanged **through `0.4.1`; from `0.5.0` (story Q24, #724) a running or queued job answers `BUSY`** (exit 4, `retryable` true, `retry_after_ms` 5000, the message "The transcript is not available yet."), with the same `affected_ids`, remediation and suggested `job status` command; an interrupted job keeps `INVALID_ARGUMENT` (exit 2) with the message "The transcript is not available: its transcription was interrupted." and `job resume` as its command, because waiting does not help it. This is the one named exception to "changing a published failure code is not additive within v1" (known limit [L-127](../planning/known-limits.md#l-127)), which the maintainer allowed on 2026-12-18: `0.4.0` documented the old code as a stopgap (#517), and it read as a run of failures where waiting is the right behaviour. The examples are [`transcript-get.pending-transcription.json`](../../schemas/v1/examples/transcript-get.pending-transcription.json) (`BUSY`) and [`transcript-get.pending-transcription-interrupted.json`](../../schemas/v1/examples/transcript-get.pending-transcription-interrupted.json). A malformed
`--revision` is a parse error. `transcript get` never runs a provider. With `--events
jsonl` the page is streamed as one evidence event per segment followed by one
terminal event (below). Since `0.2.1` the page also takes `--view brief` ("Views of a
read", below) and always states its coverage (next paragraph).

**Coverage (`transcript_coverage`, added in `0.2.1`, #373).** A read of a range shows
the words a transcript holds there, so an empty page can mean silence or a part nobody
transcribed, and a reader that cannot tell them apart takes a gap for absence. Every
`transcript get` therefore states what a transcript covers of the range it was asked
for, by the rule `search` uses (`vsift_domain::SearchCoverage::of`, one function for both
commands, so no range is covered for one and not for the other, and run by the
application's transcript read, so a library host that calls `Engine::transcript` gets it
from the excerpt (`coverage()`) and the contract only presents it): `data.transcript_coverage`
has the shape of the `transcript_coverage` of a `search` over the same revision and range
(see "P08 transcript search") with a read's meaning: `basis` says where the words came
from, `scope` is `transcript_text` (on-screen text is not read), `searched_range` is the
requested range clipped to the video (`null` when it lies wholly outside it),
`transcribed_ranges`, `untranscribed_ranges` and, since `0.5.0`,
`wordless_ranges` split that range (`no_speech_ranges` lies inside `transcribed_ranges`;
"A wordless stretch", below), and `ranges_truncated` says a list was cut at 100. It describes the whole requested
range, not the page: every page of one request states the same coverage, and an empty
page over `untranscribed_ranges` is a gap, never evidence of silence. The member is
**always present** on `transcript get` from `0.2.1` and in the terminal data of its
`--events jsonl` stream, in both views.

**Size.** On the committed examples the member is 232 to 259 characters (an imported
transcript, a local transcription, a read over one gap) and the envelope `coverage` is
`null` or about 80. It grows with the number of ranges, each list cut at 100
(`ranges_truncated`): measured on a stand-in recording of 1,020 chunks with 255 gaps, the
member is 12,719 characters, the envelope `coverage` 2,460 and the warning 453, and a page
with no segment 16,946 in all (the contract test `every_gap_is_listed_and_a_long_list_says_it_was_cut`).
That is about 17 KB a page, repeated on every page of the request, **for the member, the
envelope and the warning alone. It is not the whole worst case:** the revision block is
another part of the page, and a revision that lists the most stretches of words that no
segment holds (1,024 `local_asr.unplaced_ranges`, #359) has a block of about 45 KB. On
the contract test's layout an **empty** page over such a revision is 56,810 characters in
the full view and 56,825 in the brief view: revision block 45,190, `transcript_coverage`
8,407, envelope `coverage` 2,394, the rest the warning and the envelope (a reviewer's
layout measured 54,833; the test `the_worst_case_page_is_the_revision_block_plus_the_coverage_in_either_view`
holds it between 50,000 and 65,000). The brief view saves nothing on such a page, since it
keeps the revision block whole; a page with segments adds to it. All of it is far under the
one mebibyte result budget, but a client that reads only the start of a page should know
the order the CLI writes: the envelope is `schema_version`, `command`, `operation_id`,
`status`, `data`, `warnings`, `error`, `coverage`, `lifecycle`, and the members of `data` in
alphabetical order (`items`, then `revision`, then `transcript_coverage` last), so a client
cut early still sees `status: partial` before `data`, and sees the gaps (the envelope
`coverage`, and `data.transcript_coverage`) only after it; member order is not part of the
contract, and the example files sort every member alphabetically. A client that limits what
it reads should ask for a smaller page (`--limit`).

- **The status says it too.** The result is `partial`, and still exits 0, exactly when
  `untranscribed_ranges` is not empty or, since `0.4.0` (amended 2026-12-05, #678),
  `repetition_suspected_ranges` is present ("A stretch of suspected repetition", below), or,
  since `0.5.0`, `language_suspected_ranges` is ("A stretch whose language is
  in doubt", below; a client reads the envelope's `reasons`, not its `gaps`, to know which). A wordless
  stretch alone does not make it `partial` ("A wordless stretch", below). For a gap the
  envelope `coverage` holds
  `truncated: true`, the gaps as `"<from_us>-<to_us>"` (merged, clipped to the request
  and to the video, at most 100) and the reason `untranscribed_range` (plus
  `gap_list_truncated` beyond 100), and one fixed warning says what a gap is not and what can fill it: `Part
  of the requested range has no transcript here, so reading it shows no words there; that
  does not mean none were said. ...` It is true for every cause of a gap (below), so it
  does not tell a reader to start a job: transcribing just the range may fill it, and if it
  gives the same stretch a transcript file supplied with `ingest --transcript` is the sure way.
  The stream's terminal event is `partial` in the same way. **A complete read is unchanged:** its status is `complete` and its envelope
  `coverage` is `null`, as it always was (`search`, which always states its envelope
  coverage, shows `truncated: false` instead); only the new member is added to `data`,
  and the same member without it is byte for byte what the published `0.1.0` wrote
  (the frozen examples are held to this).
- **What counts as covered** is `search`'s rule, so it holds the same limits. An imported
  transcript covers the whole video (`basis: supplied_transcript`, completeness not
  verified): a read of a range with no cue is complete. For local recognition a part is
  covered where a run it still records transcribed it or found it quiet (a quiet part is
  `no_speech_ranges`, not a gap), or where the revision holds a segment, including text
  an earlier revision had inside a stretch a later run could not read (kept whole, #353,
  so a read of the kept words is complete and a read of the unreadable stretch around
  them lists only what they leave open); a part a run could not read stays untranscribed
  through every later retranscription until a run reads it (`carried_untranscribed`).
  A range that starts or ends inside a gap lists only its own part of it; a range past
  the end of the video is clipped to it; one wholly outside it has `searched_range:
  null`, nothing to cover and is complete. **A read can be `partial` for a third reason
  besides a range-only transcription and an unusable stretch (and a fourth, below):** a range retranscription
  after a first run with few or no segments (it replaces every segment the first run has,
  or the first run has none) carries nothing from it, the revision no
  longer records that run's windows, and what only that run read is counted as not
  transcribed (a 12 s run with one segment at 1-4 s is complete over 0-12 s; after
  retranscribing 2-3 s, which snaps to 1-4 s, it reads `partial` with the gaps 0-1 s and
  4-12 s, as `search` reports them; a 55 s run that found only silence is silent over
  0-55 s, and after retranscribing 5-10 s it reads `partial` with the gaps 0-5 s and
  10-55 s and no `no_speech_ranges` at all, because the silence the first run found is
  no longer recorded). Such a gap is false (the first run did read it) and
  is never a false silence: the rule errs toward a gap
  ([L-033](../planning/known-limits.md#l-033)). **A fourth reason is words that no
  segment holds (#359):** where the recogniser wrote words that were rejected and are
  in no segment, the revision lists the stretch in `local_asr.unplaced_ranges` (above),
  and the window the run transcribed does not cover it, so it is in
  `untranscribed_ranges` unless a segment of the revision, or a window the run found
  silent, covers it. A read over it is `partial` although the run that wrote the
  revision was `complete`, and shows no words there; it is a gap, not a silence. The
  stretch is an upper bound (the words took part of it), so a read can list more time
  than was lost, and transcribing just the stretch again may give the same stretch; a
  transcript file (`ingest --transcript`) is the sure remedy
  ([L-159](../planning/known-limits.md#l-159)).
- **A gap is not a failure.** The read still returns every segment the revision holds in
  the range, and a `partial` read is usable: its gaps are gaps, never evidence of
  silence. Silence the recogniser found is `no_speech_ranges`. A gap is a part nobody
  transcribed, whose answer from the recogniser could not be used (#353), or where the
  recogniser wrote words that no segment holds (#359); the
  `untranscribed_ranges` of the `transcript retranscribe` that left it name the part the
  run did not transcribe, which can be more than a later read lists where earlier text
  was kept.
- **A wordless stretch (since `0.5.0`, story Q19).** A recogniser can stop
  writing words partway through a chunk and not say so: nothing is rejected, so nothing is
  unplaced, and before this release the chunk's window counted the rest as transcribed, so a
  word said there could not be found and a search over it was `complete`. Now, where a chunk
  stops writing more than one second before the end of the part of the recording only it
  hears (the next chunk's window start, or the end of its audio for the run's last chunk),
  and its audio there is above the -50 dBFS silence floor, that stretch, less what any kept
  segment or unplaced stretch covers, is listed in the revision's `local_asr.wordless_ranges`
  and in `transcript_coverage.wordless_ranges` (merged, clipped to the range, cut at 100 and
  counted by `ranges_truncated`; absent when there is none), and **never in
  `transcribed_ranges`**. It is not a gap either: the silence test passes room noise and
  breathing, so it may be a pause, and no words are known lost. The status stays `complete`
  when it is the only uncovered kind, and **the envelope `coverage` stays `null` on such a
  complete result** (`search` shows `truncated: false` as always): the envelope's gaps mean "no
  transcript here", and a wordless stretch has a transcript that wrote nothing. The human
  output of `search` and `transcript get` names it on one line, `No words over sound that may
  be speech (it may be a pause; listen to be sure):` with the ranges. **A client that judges
  what was not transcribed from `untranscribed_ranges` alone also needs `wordless_ranges`:**
  before this release those stretches were in `transcribed_ranges`; a client that reads the
  status or the envelope alone sees no change. The length threshold and what it over-reports
  are in [L-301](../planning/known-limits.md#l-301). A revision written by an earlier release
  has no such list and is read as before; one written by this release has the optional
  record member `wordless_ranges`, which a release before it reads as damage.
- **A stretch of suspected repetition (`0.4.0`, #678; added to v1 on 2026-12-05).** On noisy
  audio a recogniser can loop: it writes one sentence again and again, a second apart, or one
  word dozens of times inside one segment, and each copy reads like speech. When a transcript
  is read, by the function that gives its coverage (so `transcript get`, `search` and the
  library's transcript read say the same), a **locally recognised** segment is flagged when it
  is one of three or more consecutive segments with the same words (case and punctuation
  ignored; from four words one inner word may differ, compared with the first of the run), or
  when it loops on its own words (a unit of one to four words said at least eight times in a
  row, making up at least half of the segment). A sentence said twice is not flagged. A cue of
  a supplied transcript is never flagged, and it ends a run. **Nothing is removed or changed,
  and it is not a gap:** the read returns every segment, a search still finds the words, and
  the time stays in `transcribed_ranges`. What a reader is given:
  `transcript_coverage.repetition_suspected_ranges` (merged, clipped to the range, cut at 100
  like the other lists and counted by `ranges_truncated`; absent when there is none);
  `repetition_suspected: true` on each flagged segment record, in both views, as `--json`
  items and as `--events jsonl` evidence records (absent on every other segment); and the
  status `partial`. The envelope `coverage` gains the reason `repetition_suspected`: with no
  gap it is `{"truncated": false, "gaps": [], "reasons": ["repetition_suspected"]}`, and with a
  gap the reason follows the gap's reasons. `truncated` and `gaps` do not change for it,
  because they mean "no transcript here". One fixed warning follows any gap warning: `The
  recogniser wrote the same words again and again in part of this range
  (transcript_coverage.repetition_suspected_ranges; each such segment has
  repetition_suspected: true). On noisy audio that often means the words were invented, not
  said. They are shown and can be found as usual; listen to that stretch (vsift audio with
  --from and --to) before quoting them.` The flag means "listen before quoting", not "this
  is false": a real chant said three times in a row is flagged too, and loops of other shapes
  are not ([L-276](../planning/known-limits.md#l-276)). It is decided on every read and never
  stored, so a revision an earlier release wrote is read with it, and the rule looks at the
  whole revision, so a read that holds one copy of a run is told. A read with no such stretch
  is byte for byte what it was. Examples:
  [`transcript-get.repetition.json`](../../schemas/v1/examples/transcript-get.repetition.json)
  and [`search.repetition.json`](../../schemas/v1/examples/search.repetition.json). **Size:**
  at its bound of 100 ranges the member is about 4,000 characters (3,940 on the contract
  test's layout, `the_list_of_loops_is_cut_at_one_hundred`), and the warning 362; a flagged
  segment adds 28. They add to the worst case above, which is still far under the result
  budget.

- **A stretch whose language is in doubt (since `0.5.0`, story Q23,
  [ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md), note of 2026-12-22).** The
  recogniser names a language for each 30-second chunk, and a wrong guess makes it write speech
  as another language's words. A **locally recognised** segment is flagged when its chunk was
  heard as another language than the run's (kept as it was, or recognised again), or when its
  chunk's words do not read as the language they are written in. The run decides this once per
  chunk and stores it, so every read says the same. **No flag means "checked" only for text
  recognised with decoding profile `r0-v3` or later** (`alignment.decoding_profile` on each
  segment, `local_asr.decoding_profile` on the revision). Text of an earlier profile, and a
  supplied transcript (`alignment.origin` `imported`), was never checked and is never flagged. As for suspected
  repetition nothing is removed or changed and it is not a gap. What a reader is given:
  `transcript_coverage.language_suspected_ranges` (one range for each unbroken run of flagged
  segments, clipped to the range and cut at 100; absent when there is none);
  `language_suspected: true`, and `language_heard` (the code of the language its chunk was first
  heard as; the text may be in another), on each flagged segment record, in both views, as `--json` items,
  as `--events jsonl` evidence records and in a `bundle search` hit (both absent on every other
  segment); the status `partial` with the envelope reason `language_suspected`, after any other;
  and one fixed warning, which names no language: `Part of this range may not be in the language that was spoken
  (transcript_coverage.language_suspected_ranges; each such segment has language_suspected:
  true, and language_heard names the language it was first heard as): the recogniser heard it
  as another language than the rest of the recording, or its words do not read as the language
  it was written in. They may be a translation of what was said, or invented. They are
  shown and can be found as usual; listen to that stretch (vsift audio with --from and --to)
  before quoting them. If the whole recording is in one language, vsift transcript
  retranscribe with --language and its code tells the recogniser so.`
  The flag means "listen before quoting", not "this is false": a recording that really changes
  language is flagged where it does. **While a transcript is still being made** (`pending_ranges`),
  text of the first four chunks can be shown before its language is judged, so a segment read
  early can gain the flag later; it never loses one, and `--since` does not repeat a segment for
  it ([L-316](../planning/known-limits.md#l-316)). What the flag cannot see is
  [L-312](../planning/known-limits.md#l-312). Examples:
  [`transcript-get.language.json`](../../schemas/v1/examples/transcript-get.language.json) and
  [`search.language.json`](../../schemas/v1/examples/search.language.json).

**Display text (`display_text`, added to v1 on 2026-09-29).** `text` and
`original_text` are the payload: they keep every character as written, including
characters a reader cannot see. Every transcript segment record, wherever it is
returned (`transcript get` and `search`, as `--json` items and as `--events jsonl`
evidence records), therefore also carries `display_text`: `text` with each hidden
character written as visible notation `<U+XXXX>` (`U+`, the code point in uppercase
hexadecimal with at least four digits, between angle brackets), and a speaker object
carries `display_label`, its `label` rendered the same way. A report or any other
display quotes `display_text`, never `text` or `original_text`
([ADR 0008, note of 2026-09-29](../decisions/0008-cli-and-json-contract.md#2026-09-29-note-display_text-for-hidden-characters)).

- **Hidden characters** are, from Unicode 16.0.0: general category `Cf` (format:
  bidirectional controls U+061C, U+200E, U+200F, U+202A to U+202E and U+2066 to
  U+2069; zero-width characters and joiners U+200B to U+200D; the word joiner and
  invisible operators U+2060 to U+2064; the byte-order mark U+FEFF; the soft hyphen
  U+00AD; tag characters U+E0001 and U+E0020 to U+E007F; and every other `Cf`
  character), every `Default_Ignorable_Code_Point` (such as U+034F, the Hangul
  fillers, the variation selectors U+FE00 to U+FE0F and U+E0100 to U+E01EF, and the
  ranges Unicode reserves for them), and U+2028 and U+2029. Spaces of any width,
  private-use characters, noncharacters and other unassigned code points are shown as
  written. The rule is `vsift_contract::is_hidden_character`.
- **Everything else is unchanged.** Lines stay joined with `\n`; when `text` holds no
  hidden character, `display_text` equals it. An emoji sequence shows its joiners and
  variation selectors (`<U+200D>`, `<U+FE0F>`), because the same characters can carry
  data invisibly.
- **Literal notation is not escaped.** Text that already reads `<U+202E>` in the
  source is shown exactly so; rendering is applied once and applying it again changes
  nothing. `<U+202E>` in `display_text` is therefore either a hidden character or
  those eight characters as written; `text` says which. Both are visible.
- **Output only.** `display_text` and `display_label` are rendered when a record is
  presented. Stored revisions, retained bundles, segment and revision identities and
  every digest are unchanged, and `bundle-transcript-record.schema.json` does not
  gain the members.
- **Size.** A hidden character of two bytes becomes eight, so `display_text` is at
  most four times the bytes of `text` (at most 16,384 characters). A page whose
  result exceeds the 1 MiB result budget fails with exit 7 like any oversized result;
  ask for fewer segments with `--limit`.

**Evidence stream (`--events jsonl`).** ADR 0016 decision 5 makes evidence records
available as JSON Lines, so a pipeline or indexer can consume them without reading a
page or a bundle. `vsift transcript get <session> --from <us> --to <us> [--limit]
[--cursor] --events jsonl` writes, in order:

1. one **evidence event** per segment of the page, in start order
   ([`evidence-event.schema.json`](../../schemas/v1/evidence-event.schema.json));
2. exactly one **terminal event**
   ([`terminal-event.schema.json`](../../schemas/v1/terminal-event.schema.json)) whose
   complete `result.data` is the page without its items
   ([`transcript-get-stream-data.schema.json`](../../schemas/v1/transcript-get-stream-data.schema.json)):
   `session_id`, `revision`, `range`, `record_count`, `next_cursor` and, since `0.2.1`,
   `transcript_coverage`, with the status and envelope `coverage` of `--json` (a read over
   a gap ends `partial` and exits 0, above).

Every line is one complete JSON object and a newline, with `schema_version: "1"`, its
`event` kind, `sequence` (0, 1, 2, ... across the whole stream; the terminal event's
`sequence` equals `record_count`), `command` and `operation_id`. An evidence event adds
`record_type` (`transcript_segment`), `key` (the upsert key; for a transcript segment,
its `segment_id`) and `record`, which is exactly the transcript segment of
[`transcript-segment.schema.json`](../../schemas/v1/transcript-segment.schema.json) that
`--json` returns in `items`. The first page of F10 with `--limit 2`, from the frozen
example [`transcript-get.events.jsonl`](../../schemas/v1/examples/transcript-get.events.jsonl)
(records shortened here with `...`):

```json
{"schema_version":"1","event":"evidence","sequence":0,"command":"transcript.get","operation_id":null,"record_type":"transcript_segment","key":"tsg_e88330d57e140d6e7e2ed4447950c5b8","record":{"segment_id":"tsg_e88330d57e140d6e7e2ed4447950c5b8","revision_id":"trv_663ae41bbedc740b651fe61999d395b0","start_us":1000000,"end_us":4000000,"text":"This synthetic sidecar is aligned with\nan explicit 500 millisecond offset.",...}}
{"schema_version":"1","event":"evidence","sequence":1,"command":"transcript.get","operation_id":null,"record_type":"transcript_segment","key":"tsg_f9644c630cd9023d38e2eb89741c9b7e","record":{"segment_id":"tsg_f9644c630cd9023d38e2eb89741c9b7e","revision_id":"trv_663ae41bbedc740b651fe61999d395b0","start_us":5000000,"end_us":9000000,"text":"Dialog R-17 is displayed now.",...}}
{"schema_version":"1","event":"terminal","sequence":2,"command":"transcript.get","operation_id":null,"result":{"schema_version":"1","command":"transcript.get","operation_id":null,"status":"complete","data":{"next_cursor":"v1|ses_0123456789abcdef0123456789abcdef|1|06ff...9b04|2|1790294400000000","range":{"from_us":0,"to_us":12000000},"record_count":2,"revision":{...},"session_id":"ses_0123456789abcdef0123456789abcdef","transcript_coverage":{"basis":"supplied_transcript","scope":"transcript_text",...}},"warnings":[],"error":null,"coverage":null,"lifecycle":{"mode":"ephemeral","expires_at":"2026-09-25T00:00:00Z"}}}
```

How a consumer reads it:

- **Upsert by key.** Evidence records are immutable and their identities are derived
  from content (the session, the revision and the segment ordinal), so the same
  (`record_type`, `key`) always carries the same record. Upserting by it is idempotent:
  re-reading a page, overlapping pages or a retry never duplicate evidence. A new
  revision of the same transcript has new keys, including the segments it carries
  unchanged from an older revision (they name their origin in `carried_from`).
  VSift emits no delete or tombstone events (ADR 0017): a superseded revision is not
  deleted evidence, its records stay valid, immutable and readable with
  `--revision`, and a consumer that wants only one revision filters on
  `record.revision_id` against the terminal event's `revision.revision_id`.
- **End of stream.** The stream is complete only when its terminal event has been
  read. Its `result.status` says whether the operation succeeded (`complete`, or
  `partial` for a read over a part of the range that was not transcribed, which is a
  success too, and exits 0), and on success
  `record_count` must equal the number of evidence events received and the terminal
  `sequence`; a gap in `sequence` or a missing terminal event (for example a closed
  pipe) means the stream is incomplete. Records already upserted remain valid because
  they are immutable.
- **Paging.** `next_cursor` in the terminal data continues the stream: pass it back
  with `--cursor` and the same session and range; `null` means the range is exhausted.
  Cursor rules are those of `--json`.
- **Failures and empty pages.** A request that fails (bad range, cursor or session,
  no transcript) writes only one terminal failure event with `sequence: 0`, exactly as
  before. A valid range that no segment intersects writes one terminal event with
  `record_count: 0`: `complete` where the transcript covers the range, and `partial`,
  with the gaps in `transcript_coverage` and the envelope `coverage`, over a part that was
  not transcribed (an empty stream there is a gap, not a silence).
- **Unknown events.** Within v1 new event kinds may appear before the terminal event
  (P11 added `progress`, `lifecycle` and `result`; see "P11 worker contracts and
  events" below). Dispatch on `event`, skip a kind you do not know and still count
  its `sequence`. `transcript get` emits no progress events: the read is bounded and
  local.

The stream is bounded by the page limit: at most `--limit` evidence events (1 to 100,
default 20) and one terminal event, each line within the 1 MiB result budget. The
whole stream is assembled before its first byte is written, so a line over budget
fails the command like an oversized `--json` result: exit 7 and a diagnostic on
stderr, with nothing on stdout. `--json` and human output are unchanged: one result with the page's `items`.

### P07 local speech recognition

```console
vsift ingest ./recording.mp4 --json
vsift transcript retranscribe ses_0123456789abcdef --json
vsift transcript retranscribe ses_0123456789abcdef --from 12000000 --to 18000000 --json
vsift transcript get ses_0123456789abcdef --from 0 --to 30000000 --json
vsift transcript get ses_0123456789abcdef --from 0 --to 30000000 --revision trv_0123456789abcdef --json
```

`transcript retranscribe <session> [--from <us> --to <us>] [--operation-id op_...]` transcribes the session's
speech locally with whisper.cpp and commits a new transcript revision
([ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md)). Give both range
flags or neither; neither transcribes the whole video. It is the only command that
runs speech recognition: `ingest`, with or without `--transcript`, and `transcript
get` never look for whisper.cpp or a model.

It needs FFmpeg, FFprobe and `whisper-cli`, resolved like `setup check` (a `setup
configure` selection first, then the filtered `PATH`), and a model registered with
`setup configure-model`. Only a model identified by size and SHA-256 as a reviewed
pinned profile runs, and its identity decides the profile (no configuration field
does): `base`, the multilingual whisper.cpp base model (`ggml-base.bin`, 147,951,465
bytes, the default), or `base_q5_1`, its 5-bit quantization (`ggml-base-q5_1.bin`,
59,707,625 bytes, SHA-256 `422f1ae4…a8898`, from the same Hugging Face repository at
revision `5359861`, a pin the maintainer accepted on 2026-09-25), and, **since `0.4.0`**, `small`
(`ggml-small.bin`, 487,601,967 bytes, SHA-256 `1be3a9b2…fea987b`) and `small_q5_1` (`ggml-small-q5_1.bin`,
190,085,487 bytes, SHA-256 `ae85e4a9…20411bb`), whisper.cpp's larger multilingual model and its 5-bit quantization,
pinned at the same revision ([ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md), note of 2026-12-03). Any other file is refused before any work with
`MISSING_CAPABILITY`. The profile is recorded in every revision's `local_asr`
provenance (`model_profile`). The order is part of the contract: the range is checked, the
tools and model are resolved and identified, the session is checked (it must be open
and unexpired), the media-tool preflight runs, then the **local-ASR preflight**, and
only then is the session's committed copy of the video decoded. The local-ASR
preflight transcribes a short reviewed speech clip built into VSift (F01, "The
service status is healthy and the build is 2048.") with the selected recognizer and
model and requires those words inside the clip's speech window; a pass is recorded
like the media-tool pass (same private record, its own fingerprint over the tools,
recognizer and model identities, profile and VSift version) and reused for seven
days. The first run with a new setup therefore takes several seconds longer.

Chunk audio is written only to a private work directory inside the session, removed
when the run ends; while the run works, `session close` and `session clean` return
`BUSY`. The video is decoded in 30-second chunks overlapping by 5 seconds; silent
chunks are recorded and skipped; times are anchored at each chunk's first decoded
sample; text heard twice where chunks overlap is kept once. Each chunk may take at
most 120 seconds, and a run at most 1,024 chunks.

**A chunk with nothing to recognise is a recorded gap, never a failure, and is not
given to the recogniser.** Since `0.2.0-rc.3` the recogniser is given nothing shorter than
100 ms (1,600 samples at 16 kHz). There are four cases, under the two published names:

- **`no_audio`:** no audio was decoded in the chunk's window, because the audio track
  holds none there, or, **since `0.2.0-rc.3`, because the window itself is shorter than 100 ms
  and is not decoded at all.** That is what a `--from`/`--to` range under a tenth of a
  second comes to (the range flags have no minimum of their own, and such a range is
  answered, not refused). No decoded range is recorded, because nothing was observed.
- **`silent`:** audio was decoded and was not given to the recogniser: every 20 ms
  frame of it is below -50 dBFS, or, **since `0.2.0-rc.3`, there is less than 100 ms of it**,
  whatever its level (a window of 100 ms or more of which the audio track covers only a
  sliver). Its decoded range is recorded, and a range under 100,000 microseconds tells
  the short case from the quiet one.

All of them count under the warning `silent_chunks_skipped`, appear in
`transcript_coverage.no_speech_ranges` of a search, and leave the run a success: a run in
which every chunk is a gap commits a revision with no new segment and the warning
`no_speech_recognised`, as any run that hears nothing does. So a range under 100 ms now
answers with exit 0, `no_audio_chunks: 1` and `transcribed_chunks: 0`.

Two defects end with this rule. 0.1.0 and the candidates before `0.2.0-rc.3` handed any
length to the recogniser: whisper.cpp v1.9.2 reads past its buffer for fewer than 201
samples (12.5 ms), and by a reading of its source its command line fails for 40 or fewer
(2.5 ms), which failed the run as `MISSING_CAPABILITY`
([L-137](../planning/known-limits.md#l-137)). And they handed any length to FFmpeg, which
takes one that rounds to no sample for no limit at all: **a range of 31 microseconds or
less was answered with one whole filter frame of audio instead of its range (up to 65,536
samples of the source, about four seconds of a 16 kHz track) and recognised like a long
range**, its segments lying after `--to` (#332). A window under 100 ms is no longer decoded, and no decode of
any command is asked for a length that rounds to no sample (31 microseconds or less;
below, under `audio`).

The identifiers are the published ones: a new outcome or warning for the short cases
would be stored in the revision, where earlier releases read an unknown value as damage
(`INTEGRITY_FAILURE`), and nothing a caller does differs between a quiet tenth of a second
and a short one. The cost is that `silent` and `no_audio` each name two conditions.

**A chunk whose answer the recogniser gave and VSift cannot use is a recorded gap too, with an
outcome of its own, `unusable` (since `0.2.1`, #353,
[ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md), note of 2026-10-10).** The chunk was
given to the recogniser, so it is neither `silent` nor `no_audio`, and recording it as one of them would
say that nothing was said where speech may have been. It is the chunk whose answer the output rules
refuse as a whole: every text segment of it has a range that cannot be placed in its audio (empty,
backwards, at or after the audio's end, beyond the padded window or starting outside the video), or, **from four
text segments on**, more than a quarter does, or **with one to three text segments** two or more do, or its
output broke a structural rule (segments out of order, a score outside 0 to 1, more than 256 segments or 512
tokens). With one to three text segments at most one rejected segment is tolerated: it is dropped and counted
under `provider_segments_rejected` and the rest are kept, so one rejected segment beside kept ones no longer
costs the chunk (before `0.2.1` it failed the whole run). The rule is monotonic: another valid segment never turns
a usable chunk unusable, and another rejection never turns an unusable one usable.
Whitespace and markers such as `[BLANK_AUDIO]` are not text segments. An `unusable` chunk records its
decoded range like a `silent` one, counts under the warning **`provider_chunks_rejected`** (count of
chunks, `first_cue` the first chunk's 1-based ordinal), appears in `local_asr.unusable_chunks` (present only
when not zero), and is reported as **untranscribed, never as no speech**: the part of its window that no
neighbouring window (they overlap by five seconds) transcribed or found silent is in a search's
`transcript_coverage.untranscribed_ranges`, and a word said there cannot be found. A segment a neighbour
heard in the overlap is kept.

**A run with such a gap is `partial`**, a success that exits 0: the revision is committed, `status` is `partial`,
the envelope's `coverage` is `{"truncated": true, "gaps": ["<from_us>-<to_us>", ...], "reasons":
["untranscribed_range"]}` (at most 100 gaps; `gap_list_truncated` is added past that, as for a search), and
`data.untranscribed_ranges` lists the same ranges as `{from_us, to_us}` (present only when there is a gap). They are the
parts of the run's range that **this run** did not transcribe: the window of each unusable chunk less what a neighbour
transcribed or found silent. The reason is the published `untranscribed_range` of a search, not a new one: the run left the
range untranscribed, and what is specific to this cause is the outcome, the count and the warning. The warning's fixed prose
says that earlier text that reaches into those ranges is kept whole as it was, unless the run's own text overlaps it (below), and any other words said there cannot be found,
that transcribing just the gap again (`--from` and `--to` of the gap) cuts the audio at other points
and may cover it, and that a transcript file the user already has can supply it with `ingest --transcript`; the first rests on one real
recording, where a chunk cut a few seconds earlier or later transcribed. A run with no such chunk is `complete`,
with `coverage` `null` and none of these members, exactly as before; example
[`transcript-retranscribe.partial.json`](../../schemas/v1/examples/transcript-retranscribe.partial.json).

**An unreadable part keeps the text the session already had there** (since `0.2.1`). A range retranscription replaces the
segments of the newest revision inside its range with what it transcribes. **The rule, in one sentence:** a segment of the
newest revision that lies in the replaced range is kept, whole and with its original provenance and `carried_from`, when it
reaches into a part of the range the run could not read and none of the text the run itself wrote overlaps it; every other
segment in the range is replaced. A segment that lies wholly in the part the run could not read is kept. A segment that crosses
the part's edge, which is the edge of a neighbouring chunk's window, was read only in part, and is kept by however little it
reaches into the part (a microsecond is enough) unless the run's own text overlaps it, in which case the run has heard the same
words and its text replaces the segment; text the run's text only touches is kept, and so is text over audio the run read and
found quiet or empty, because the read part of a window beside an unread one is its edge and no evidence against the whole
segment. A run replaces what it read in full, and no more. So after `transcript retranscribe --from 10s --to 65s` over an
imported transcript with cues at 5, 12, 40 and 60 s whose first chunk (10 to 40 s) is unusable and whose second (35 to 65 s) is
read, the new revision holds the cues at 5 and 12 s as imported, the words the second chunk heard, and not the cues at 40 and
60 s. `data.untranscribed_ranges` and `coverage` list 10 to 35 s, which is what the run did not transcribe, and a later
`search` lists only 10 to 12 s and 14 to 35 s as untranscribed, with the transcribed ranges 0 to 10 s, 12 to 14 s and 35 to 70 s,
because the kept cue is text it can find. The two lists differ exactly where kept text lies. `transcript get` shows the kept
cue as an ordinary segment with its original alignment and `carried_from`; it does not list ranges.

**A part left unread stays untranscribed through later runs** (since `0.2.1`). A revision keeps the provenance only of the
runs whose text it carries, so the run of a revision that left a part unread may not be in a later revision at all, and an
earlier run's windows (or an imported file, which covers the whole source) would be counted over the part. So a spliced
revision records, in its stored record (`carried_untranscribed`, [`bundle-transcript-record.schema.json`](../../schemas/v1/bundle-transcript-record.schema.json)),
the parts its superseded revision did not cover, outside the range it replaced, that a window or file it carries would otherwise
be counted over, and a search never counts an earlier run's window over them. Nothing else is recorded: a chain in which no run
left a part unread (a retranscription after another, with a gap between them, included) writes no member and every record is
written as before; **only a session whose chain holds an `unusable` chunk, or a stretch of words that no segment holds
(`unplaced_ranges`, below, since the second candidate of `0.2.1`, #359), has one, and a release before `0.2.1` reads such a
record as damaged** (`INTEGRITY_FAILURE`). After the run above, a `retranscribe --from 0
--to 8s` leaves 10 to 12 s and 14 to 35 s untranscribed, as before it, and so does every later run far from them, until a run reads
them. The search can still say less than the runs read (a run none of whose text a revision carries is not counted), never
more. The decisions are recorded in [ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md), note of 2026-10-10.

**Where two chunks meet, a chunk's speech is not lost beyond a tolerance (since the second candidate of `0.2.1`, #359,
[ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md), note of 2026-10-11).** Chunks are 30-second windows that
overlap by five seconds, and the run merges what each recognised into one transcript. Up to `0.2.0` and `0.2.1-rc.1` the merge
could drop a segment whole because the neighbouring chunk had a segment that spanned its midpoint, although the dropped
one ran past the neighbour's end (into audio only its own chunk heard) or began before it; the words in the part the kept
segment did not have were then in no segment, and `search` still listed the stretch as transcribed. **The rule now**, in one
sentence: no stretch longer than half a second of **the union of every segment that any chunk's validated output holds** is
covered by no kept segment; since `0.2.3` (#382) that holds after the repeat rule (the rule that removes a seam duplicate by its
words) too. Half a second is the tolerance, `SEAM_COVERAGE_TOLERANCE_MICROS`, the edge margin: the largest value for which a segment that
runs past a neighbour window's edge is never lost beyond it, in one configuration worked out in the constant's rustdoc, which is an
upper bound and not a measurement of real speech; on three real recordings (#381, `real-media-set.md` section 14.2) it left a
stretch of up to half a second at 15 of 187 seam joins, and the value stays. The rule is on the union and not on each segment because a bound per segment
stacks (two dropped copies, each leaving the tolerance at ends that face each other, leave twice of it). A segment that the earlier
rules dropped is **restored**, whole, with its own range and alignment, as many as it takes to close each hole in the order the
rustdoc gives. **It judges time and not words**, so it can restore a copy whose words the kept neighbour also wrote, and then the
same words stand twice where nothing was lost: **a repeat is visible, a hole is not**, and the fix errs towards repeats. **The
repeat rule since `0.2.3` (#380, #382)** compares **every pair** of kept segments of consecutive chunks whose times overlap (up to
`0.2.2` only the last kept segment of the earlier chunk and the first of the later one, so a restored segment elsewhere was never
trimmed). It trims the later copy's leading words that the earlier one ends with (two or more; among four or more, one word that is
neither the first nor the last compared may differ, because two chunks often write the same word differently) and counts
`seam_duplicates_removed` once per trim or drop. A later copy whose words all occur in the earlier one is dropped **only when what
else is kept covers its time to within the tolerance**; otherwise it is kept whole and its words stand twice. Up to `0.2.2` such a
copy was dropped whatever its time, so a restored copy that carried new time, or one the guard had exposed to the rule, could leave
a stretch with no segment that `search` called transcribed. A repeat inside one chunk, or between chunks that are not consecutive,
is not looked for. **Since `0.2.3` (#485, the maintainer's decision of 2026-10-20) a segment that repeats the one before it in
its own chunk** (the same words, two or more, compared as the repeat rule compares them) **claims no time**: a recogniser that
loops over the time of the next words no longer makes the merge drop what the neighbour chunk heard there. The repeated copy
stays, a visible repeat; a speaker who says the same thing twice keeps both segments. In a synthetic simulation by a reviewer (not in the repository, and not measured on real recordings) lost words fell
by about 98 per cent while repeated words rose several-fold, and the output often differed from the earlier merge's where that
had lost no word. Where rules 1 to 3 alone leave no hole beyond the tolerance in the union, the result is theirs (a test holds
that against a frozen copy of them); where they leave one, the guard adds segments to what rules 1 and 2 keep, and the repeat rule,
which runs after it, can then trim or drop a segment that the earlier merge kept (never leaving a hole beyond the tolerance), so
"only adds" holds where that rule does not act. A
run in which no *words* were lost may still change, because time and words are not the same. Up to the
tolerance can still be missing at the end of a dropped copy (about one word), with no sign. Nothing new is reported for what the
merge restores: there is no new warning, outcome or reason for it.

**Words the recogniser wrote that no segment holds (since the second candidate of `0.2.1`, #359).** A segment whose times cannot
be placed in its audio is rejected (`provider_segments_rejected`), as before; the count carries no time, so a reader could not
tell where words may be missing. When a rejected segment has a letter or digit in its text, **the stretch from the rejected
segment's own start, never before it, to the start of the next segment of the chunk (a marker or another rejected segment
included), or to the end of the chunk's audio when no segment after it starts inside the audio, is where its words may lie**
(an empty or reversed range is a fault of a segment that did give a start, and is taken from that start; a segment that starts at
or after its audio's end, in the padding of the 30 s window the recogniser works in, is placed after the start of the latest
segment before it that starts inside the audio, or from the audio's start when none does): an upper bound, because the
words took part of it, cut to the chunk's window and the source (the audio of a chunk may begin a frame before its window, and a
stored revision refuses a stretch outside what its run covered). The run lists such a stretch, less everything any kept segment of any chunk covers, **if what is left is
longer than the tolerance**, as the revision's `local_asr.unplaced_ranges` (`{from_us, to_us}`, in start order, merged, at most
1,024, where there would be more the nearest are joined; present only when there is any, in the revision summary of every command
that presents one, so `transcript retranscribe`, `job resume`, `transcript get` and `search`; the readable text prints the first 100
and says how many more, **but the JSON carries the whole list in the revision block of every such result, up to 1,024 stretches,
about 45 KB at the bound**; a client that limits what it reads should expect that, and the brief view of `transcript get`
and `search` (`--view brief`, #365) keeps the revision block, so it does not shrink it). **Since `0.2.3` (#383) every rejected
segment with a letter or digit is placed so**: until then a segment with an empty range, one that starts at or after its audio's
end, and one that nothing follows inside the audio (the last of a chunk) were only counted, and gaps on two real recordings
matched those kinds (words missing at a seam, coverage complete, no stretch listed). Placing them can list a pause or a silent tail
where the recogniser wrote words as untranscribed, which is the price of never calling a stretch whose words may be missing
transcribed; what a kept segment of any chunk covers (the next chunk's first seconds hear a chunk's tail) is still taken out. Only a
segment with no letter or digit is counted with no stretch: punctuation is not a word. **The run's status is not changed:** it is `complete`, `coverage` is `null`, and
`data.untranscribed_ranges` is absent, because the run read everything; the changed warning prose says what the list means. A later
`search` of the revision **does not count such a stretch as transcribed**: it lists it in `transcript_coverage.untranscribed_ranges`
and in the envelope's `coverage` with the published reason `untranscribed_range` (status `partial` for a search whose range
includes it, and for a `transcript get` of such a range since the reads change, which uses the same rule), unless a segment of the revision covers it (its own words, or earlier text it kept) or a window the run found silent
does; a search of a range that does not include it is as complete as before. Up to `0.2.2` that search's fixed warning was the
plain one ("Run transcript retranscribe to transcribe them"), which **does not fit this cause**: transcribing just the stretch
again cuts the audio at other points and may cover it, and may give the same stretch; **supplying a transcript** the user has
(`ingest --transcript`) is the sure remedy. Since `0.2.3` (#384) a search whose gaps overlap such a stretch has a warning that
says so (its text is under `search`, below); every other partial search keeps the plain one. A later retranscription far from the stretch keeps it untranscribed by the same record
as a part some run could not read (`carried_untranscribed`, above); one over the stretch replaces it with what it reads. When the
revision has such a stretch, the warning `provider_segments_rejected` has this fixed prose in the envelope's `warnings` (in place of
the plain one): "Some recognised segments had times outside their audio and were not used, and for some of them the recogniser
wrote words that no kept segment holds. The revision lists the stretches where those words may lie (local_asr.unplaced_ranges, an
upper bound: the words took part of each), and a search counts them as untranscribed, so a word said there cannot be found.
Transcribing just that range again (transcript retranscribe with --from and --to) cuts the audio at other points and may cover it,
and a transcript file you already have can supply it: open the video with ingest --transcript."; example
[`transcript-retranscribe.unplaced.json`](../../schemas/v1/examples/transcript-retranscribe.unplaced.json). **What is stored, and
rolling back.** A revision with no such stretch is stored and presented exactly as before, though one in which only the merge's
guard acted may hold more segments. A revision with one has the optional record member `unplaced_ranges`
([`bundle-transcript-record.schema.json`](../../schemas/v1/bundle-transcript-record.schema.json)), written only then, and a chain
whose earlier revision had one may also record `carried_untranscribed`. `0.2.0` and earlier read a record that has either as
damaged, and **`0.2.1-rc.1`, which knows `carried_untranscribed` but not `unplaced_ranges`, reads one that has `unplaced_ranges` as
damaged** (`INTEGRITY_FAILURE`); such a release reads newest first and stops at the first revision it needs, so **if the
newest revision holds `unplaced_ranges` nothing of the session can be read, and if only an older revision holds it the newest
reads normally and the older ones are refused** when asked for by id, by `handoff check --session` and by `bundle validate`
(a later revision that holds only `carried_untranscribed` is read by `0.2.1-rc.1`, but the one it carries from is not). The
record decoder of this version is more lenient than the schema, on purpose: it reads an empty `unplaced_ranges` list as no
stretch, as it does for `carried_untranscribed`. Unlike an `unusable`
chunk (which failed the run before), a rejected segment with words and a bounded stretch is routine on real speech, so a session
written by this version may hold the member without anything having gone wrong. Use the newer version, or discard the session;
nothing written by an earlier release is changed.

**The run fails only when most of the chunks the recogniser answered are unusable** (more than half; chunks that were
never given to it, silent or without audio, are not counted; a lone answered chunk that is unusable fails, one of two
does not). The failure is below. The run stops as soon as the verdict cannot change, so a recogniser that answers with
garbage is not run to the end of a long recording.

**Rolling back.** A revision that holds an `unusable` chunk or the warning `provider_chunks_rejected` is read as damaged
by a release before `0.2.1` (`INTEGRITY_FAILURE`), as for a trimmed end (below); only a session that holds such a
revision is affected, and every other revision is written exactly as before, but for a revision that holds the optional member
`unplaced_ranges` (above), which `0.2.0` and earlier and `0.2.1-rc.1` also read as damaged. Use the newer version, or discard the
session.

**Revisions.** Every run commits one new, immutable, complete revision, numbered after
the newest, which becomes the default for `transcript get`. With a range, and an
earlier revision, the range is first widened to whole segments of the newest revision
(every segment it cuts, and every segment overlapping those), recorded as
`replaced_range`. Segments outside it are carried with their original text, timing,
confidence and provenance, under new `segment_id`s and with `carried_from` naming the
revision and segment that first produced them; the recognised segments fill the range
(except for text kept inside a part the run could not read, above).
Every earlier revision stays readable with `transcript get --revision`, so an older
citation always resolves: `handoff check --session` accepts a `segment_id` of any committed revision, the superseded
ones included, and a retained bundle holds the record of every revision (`superseded_ids_cli_contract`, #372). The
risk of an older id is meaning, not acceptance: an id of a segment the run replaced still resolves, and names the
text the run replaced, so after a range retranscription read the range again and cite the newest revision's ids.
A run that recognises no speech still commits a revision
(no new segment, warning `no_speech_recognised`) so the attempt is on record.

`data`
([`transcript-retranscribe-data.schema.json`](../../schemas/v1/transcript-retranscribe-data.schema.json),
example [`transcript-retranscribe.json`](../../schemas/v1/examples/transcript-retranscribe.json))
holds `session_id`, `requested_range` (null for the whole video), the new `revision`,
`recognised_segment_count`, `untranscribed_ranges` (since `0.2.1`, only when part of the range has no
transcript: see the unusable chunk above) and, since P10 PR 2, `job` (below). A local-ASR revision summary has `alignment.origin`
`local_asr`, `sidecar: null`, `local_asr` (provider and model by SHA-256, the pinned
profile, decoding profile (`r0-v3` for every run since `0.5.0`; `r0-v1` or `r0-v2` for a revision an earlier release recorded, which keeps it when read or carried; see below), chunk plan, threads, audio stream, covered range and
chunk counts: `transcribed_chunks`, `silent_chunks`, `no_audio_chunks` and, only when not zero,
`unusable_chunks`, and, only when there is any, `unplaced_ranges`), `supersedes`, `replaced_range` and `carried_segment_count`. A local-ASR
segment has `alignment` with its chunk, the chunk's decoded audio range, the provider's
chunk-relative times, whether the end was trimmed, and the recognizer; `cue` is `null`
and confidence is the mean token probability, `provider_uncalibrated` (example
[`transcript-get.asr.json`](../../schemas/v1/examples/transcript-get.asr.json)).
**Decoding profiles (`0.4.1`, #678).** `decoding_profile` names how a run's text was decoded, wherever it appears
(`local_asr`, a segment's `alignment`, `inherited[].provenance.local_asr`, the stored record). `r0-v1` is beam search 5,
best-of 5, language detection, non-speech tokens suppressed, on the CPU, one decoding of each chunk. `r0-v2` decodes every
chunk with the same arguments, and decodes a chunk whose answer the reading rule flags as a loop once more with
whisper.cpp's repetition guard set stricter and greedy decoding (`-et 2.80 -bs 1`). The second answer is kept only when
it has no flagged word and no words over the loop, and the loop's stretch is then listed in `local_asr.unplaced_ranges`
(above: a search counts it as untranscribed, and only its time is recorded, never the loop's words); otherwise the first
answer stands, flagged. A loop becomes a gap or stays flagged, never unflagged text (ADR 0017, note of 2026-12-05 on
`0.4.1`, amended 2026-12-06). The fixed texts over unplaced stretches (the search warning, the
`provider_segments_rejected` warning and the readable line) name both causes since `0.4.1`. The
list also holds the time of other words the first answer had where a kept second answer has none (ADR 0017, note of
2026-12-22). The candidate `0.4.1-rc.1` counted that time as transcribed, under the same profile
([L-310](../planning/known-limits.md#l-310)). **`r0-v3` (since `0.5.0`, story Q23)** decodes every chunk as
`r0-v2` does, and decodes a chunk that was heard as another language than the run's once more in the run's ("The recording's
language", below). `0.4.1` records `r0-v2` and every later run `r0-v3`; a revision an earlier release recorded keeps its
own, read or carried, so one revision may hold segments of several, each naming its own. The value
list grew within v1 (as the chunk outcome `unusable` did in `0.2.1`): a consumer that refuses unknown values must accept
`r0-v2` and `r0-v3`. A release before `0.4.1` reads a session holding an `r0-v2` revision as damaged, and `0.4.1` one holding an `r0-v3` revision (`INTEGRITY_FAILURE`;
[L-044](../planning/known-limits.md#l-044)).

**A trimmed end** (`end_trimmed` true, counted as the warning `provider_end_trimmed`) means
the recogniser ended a segment that starts inside the chunk's audio **past that audio, as far
as the padded 30 s window it works in**, and the segment's `end_us` is the audio's end;
`provider_end_us` keeps the raw end. The cut end is the audio's end, not evidence that speech
continued there: a recogniser's end timestamps are predicted, not measured, and a range cut
mid-speech makes it run on (whisper.cpp ended a 5 s cut's last segment at 7 s, #274). Before
P14 PR 7 only an end up to one second past was trimmed and a longer one rejected the segment,
which failed a short range as `MISSING_CAPABILITY`. The sanity bound is the window (30 s from
the chunk's start), or two seconds past audio that fills it, whichever is later: an end beyond
it is not a time of this audio and rejects the segment, as does a segment that starts at or after the
audio's end, is empty, or runs backwards (`provider_segments_rejected`). **The two seconds
are since `0.5.0`** (story Q19's second change,
[ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md), note of 2026-12-15): when a
chunk's audio is cut while speech goes on, at a seam or at the end of a recording, the
recogniser closes the last words with an end that runs on past the audio, measured at 1.26 to
1.36 s past a 29.6 s final chunk, and the one second allowed until then (the figure 0.1.0
allowed every chunk) rejected those words. The bound only widens, so every revision an
earlier release stored still reads. A pass that writes no timestamp at all ends 30 s after its
own start, far beyond the bound, and stays rejected; a kept segment is still cut at the
audio's end.
**The end of the video (since `0.5.0`, story Q19,
[ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md), note of 2026-12-15).** A segment that starts inside
the video and whose end, as reported or cut at the audio's end, lies past the video's end is **kept, and its `end_us` is the
video's end**; until then it was rejected. The decoded audio of a recording's last chunk can run a little past the video:
its sample count is rounded to whole 62.5 µs samples, a container's timescale can lie off that grid, and audio whose
timestamps overlap decoded 32 ms more than its window ([L-141](../planning/known-limits.md#l-141)). Such a segment holds
the recording's last words, and rejecting it over microseconds listed them as words nobody placed. `end_trimmed` still says
only whether the end was cut at the audio's end, so the segment has `end_trimmed` true or false, and `provider_end_us` keeps
the raw end either way; a reader recognises the cut by `end_us` equal to the end of the video
(`source_segments[0].end_us`), which is less than `chunk_audio_start_us + provider_end_us` (or `chunk_audio_end_us`). As
for the audio's end, the cut end is not evidence of where speech stopped. Nothing new is counted for it: the warning
`provider_end_trimmed` counts what was cut at the audio's end, as before. A segment that starts at or after the video's
end is still rejected (`outside_source`, below). **Rolling back:** a release before this one recomputes such a segment's
end as the audio's and reads the revision as damaged (`INTEGRITY_FAILURE`), as for the other changes below: start a new
session there ([L-044](../planning/known-limits.md#l-044)). A tail that runs on past the sanity bound, or has an empty
range, is still rejected and listed ([L-300](../planning/known-limits.md#l-300)).
**Why each segment was rejected (since `0.5.0`, story Q19).** The warning `provider_segments_rejected`
counts rejected segments and names the first chunk; it cannot say why, and the causes call for different remedies. So a
local-ASR revision summary has `local_asr.rejected_segments`, present only when the run rejected a segment: one entry per
chunk and kind, `{chunk_ordinal, kind, count}`, in chunk order and then in the order of the kinds below, whose counts add
up to the warning's count. `chunk_ordinal` is the chunk's 1-based position in the run (a segment's `alignment.chunk_index`
plus one, and the unit of the warning's `first_cue`). `kind` is the first that applies, in this order: **`empty_range`**
(the end is at or before the start), **`starts_after_audio`** (the segment starts at or after the end of the chunk's decoded
audio, in the padding of the 30 s window), **`end_past_bound`** (it starts inside the audio and ends past the sanity bound
above), **`outside_source`** (it starts before the video's start or at or after its end). The value list is closed within
v1 only as the other value lists are: a consumer that refuses unknown values must accept these four, and a later release
may add one. Only chunks whose answer was used are listed: an `unusable` chunk is counted by `provider_chunks_rejected`,
not broken down. A revision an earlier release recorded has the count alone. The list is bounded by the run's chunks and the
four kinds (at most 4,096 entries, about 250 KB; a real run lists a handful). Like the rest of the revision block it is
repeated on every page of `transcript get` and `search`, in every stream record and in `session show`, and the `brief` view
does not shrink it. It is stored as the record member `rejected_segments`
([`bundle-transcript-record.schema.json`](../../schemas/v1/bundle-transcript-record.schema.json)), written only when there is
any, so every other record is written exactly as before, and a release before this one reads a record that has it as
damaged (`INTEGRITY_FAILURE`; L-044); a record whose breakdown does not add up to its count is damaged too. The readable
text does not show it. Example: [`transcript-retranscribe.unplaced.json`](../../schemas/v1/examples/transcript-retranscribe.unplaced.json).
A run in which
most of the chunks the recogniser answered are unusable (above) still fails as `MISSING_CAPABILITY` (stage
`output_validation`, reason `malformed_output`; the published code does not change within v1)
and it is the signal of a recogniser answering with garbage for a whole run. **Since `0.2.1`** its
remediation says what is true: after the fixed first sentence it names the reason (`too_many_rejected_segments`, or the
structural one), how many chunks of how many had been answered when the run stopped, and the first unusable chunk by
position (`chunk 66 of 83`), by `H:MM:SS` and in microseconds, the unit of `--from` and `--to`; `error.affected_ids` names the
job. For `too_many_rejected_segments` it says the tool works (VSift's own check of it passed before the run) and then
only what the numbers establish. **With more than three chunks answered** it says that most of the speech the run covered could not be
transcribed reliably and to use a transcript the user has: `ingest --transcript <file>` (example
[`retranscribe-unusable-output.json`](../../schemas/v1/examples/retranscribe-unusable-output.json), the run of an 83-chunk
recording whose first three chunks are silent, stopped at the 41st answer). **With three or fewer** it says that this stretch of
the recording could not be transcribed and to try a slightly different range with `--from` and `--to`, which cuts the audio at
other points and may work, or the same transcript (example
[`retranscribe-unusable-output.short-range.json`](../../schemas/v1/examples/retranscribe-unusable-output.short-range.json)).
Neither says that a larger or different range will not help: no run has established that. (Before `0.2.1` it told to retry
with a larger range or the whole video, and to reinstall whisper.cpp only if the whole video failed too. That is the advice written for a short range cut in mid-speech (#274), where a larger range does help; it does not describe this failure.) For a structural fault
the recogniser is the suspect and the reinstall step stays. The model's identity is checked before the answers are judged, so a
recogniser swapped during the run is `model_changed`, not this failure. **Since #361 (on `main` after `0.2.1`)** it is checked after
every chunk the recogniser answered, before the answer is checkpointed: a swap ends the run at the first answer after it, as
`model_changed` (the job stays resumable), and no answer of the swapped model is stored for a resume to reuse. **The job ends `failed` at once** (`job status`:
`resumable: false`, `resumable_reason: failed`; `job resume` refuses), because a resume would read the same verdicts from its
checkpoints; the same `transcript retranscribe` command starts it anew.
**Rolling back.** A revision written with a trimmed end more than one second past its audio
(possible only from this version on) is read as damaged by 0.1.0: its stored record fails
`TranscriptRevision::new` with `AlignmentMismatch`, which a load reports as
`INTEGRITY_FAILURE`, and so does any command that reads that revision. The record is valid
for this version and nothing is lost; a session that holds one needs this version, or to be
discarded (sessions are disposable unless the user persisted them). In the same way, since
story Q19's second change, a revision with a trimmed end more than one second and at most two
seconds past audio that fills the window is read as damaged by every release before it.
Warnings use the envelope's fixed prose and the revision's typed codes; for local-ASR
codes `first_cue` is the first affected chunk. Segments are read with `transcript get`
(the new revision is the default). With `--events jsonl`, `transcript retranscribe`
writes its chunk progress (since P11 PR 1: `progress` events, stage
`recognising_speech` in `chunks`, 0 of the planned chunks once the plan is made, then
every chunk, reused ones included; at most one per second; example
[`transcript-retranscribe.events.jsonl`](../../schemas/v1/examples/transcript-retranscribe.events.jsonl))
and then its one terminal event, whose result is the `--json` result; stream the
records with `transcript get --revision <revision_id> --events jsonl`, page by page. A first Ctrl-C or `SIGTERM` (see
Interruption above) stops the run before its commit: nothing is sealed (since 0.3.0 the
parts it published stay, its revision open; see "Transcripts published as they go"
below), whisper.cpp is stopped and reaped, the chunks it finished are kept for a resume (below), and the
failure is `CANCELLED` (exit 6) with the session and job in `error.affected_ids` and a
remediation whose `command` is `vsift job resume <job>`
([example](../../schemas/v1/examples/retranscribe-cancelled.json)). A run killed
outright (for example `SIGKILL`) leaves the same interrupted job; its work directory is
removed by the session's next run or cleanup.

**Recoverable runs (P10 PR 2, [ADR 0020](../decisions/0020-recoverable-jobs-and-durable-publication.md)).**
Every run is a *job* whose identity (`job_...`) derives from the session and the
request's operation key: the source, audio stream, replaced range, chunk plan,
recognizer and model identity, local-ASR verification and the revision it supersedes.
Each chunk's raw recognizer output is kept as a private checkpoint inside the session
(never evidence, never in a bundle). Running the same command again after an
interruption (a crash, a failure, Ctrl-C) finds the same job and continues from its
finished chunks; a checkpoint that cannot be used (damaged, or not this run's) is
removed and its chunk recognised again. The committed revision is exactly the one an
uninterrupted run gives; nothing about the resume is written into it. `data.job`
reports `job_id`, `resumed`, `chunks_reused` and `replayed`, the envelope's
`operation_id` names the operation the result is recorded under, and the warnings
`resumed_from_checkpoint` and `checkpoint_discarded` (fixed prose, starting with the
identifier) say when checkpoints were used or discarded. A session that moved during
the run (a renewal, another revision) is followed instead of failing after all the
work: the commit is retried against the new head, or, if another revision replaced the
base, the range is widened over it again and the result spliced onto it when the range
is unchanged. A run that another process is running is `BUSY` with its job in
`error.affected_ids` and `error.retry_after_ms` 2000; a retry continues the job or
returns its result. Contention (a busy processing slot or writer, a moved generation)
is retried automatically at most twice with jittered backoff.

An operation id makes a retry safe (maintainer decision D-1): `--operation-id op_...`
(`op_` and 16 to 64 lowercase letters or digits, checked by the grammar before
anything is read; a malformed one is a `parse` failure) names the request. Repeating
the request with the id its first attempt used returns the committed revision again
(`replayed: true`, no new generation), even where the tools have since gone, because
a request with an id is answered from its record before any tool is resolved; the
same id with a different request (another range) fails `IDEMPOTENCY_CONFLICT` (exit
2, not retryable, the job in `affected_ids`) without changing anything; the same id
while its job runs elsewhere is `BUSY`. Operation ids are session-scoped and expire
with the session. Without one, every successful run is new work: after a success the
newest revision is the new base, so the same command commits another revision.

**Failures** use the existing codes, and `IDEMPOTENCY_CONFLICT` (new in P10 PR 2) for a
reused operation id. A failed run carries one fixed-prose remediation
starting `Local speech recognition failed at the <stage> step (<reason>).`, a failed
preflight one starting `VSift's local speech-recognition check ... failed (<kind>)`;
neither contains a path, provider output or transcript text.

| Condition | Code |
| --- | --- |
| FFmpeg, FFprobe or whisper-cli not found; no model registered; model unreadable; model not a reviewed pinned profile; whisper-cli failed, produced unparseable output or could not start; its output was unusable for most of the chunks it answered (times outside their audio, invalid scores; `0.2.1`: the remediation says which, how many and where, and the job is failed, not resumable); the model or executable changed during the run; the preflight transcript missed its words | `MISSING_CAPABILITY` |
| Empty or reversed range; range past the end of the video; video with no decodable audio stream; closed or expired session | `INVALID_ARGUMENT` |
| Audio stream present but undecodable | `INVALID_SOURCE` |
| Output over its bounds, more than 1,024 chunks, a record over 24 MiB, or whisper-cli ended abnormally (usually out of memory) | `RESOURCE_LIMIT` |
| A chunk exceeded its 120 s deadline | `DEADLINE_EXCEEDED` |
| Interrupted by Ctrl-C/`SIGTERM` or a library cancellation before the commit (the session and job in `affected_ids`, `job resume <job>` suggested; the job stays resumable); or cancelled with `job cancel` while it ran (the job is cancelled) | `CANCELLED` |
| Work directory or the session's copy of the video unusable | `STORAGE_IO` |
| The same job is running in another process (`affected_ids` names it, `retry_after_ms` 2000); the session is held by cleanup; every processing slot or the writer stayed busy after two automatic retries; another revision changed the transcript around the range during the run so the recognised range no longer matches (rerun: it is widened again) | `BUSY` |
| The `--operation-id` was used earlier in the session for a different request (the job in `affected_ids`) | `IDEMPOTENCY_CONFLICT` |

A failed attempt leaves the job resumable: the next run of the same command continues
it. It fails for good only when one chunk failed three times with the same code, after
16 attempts, when its range was superseded, or (since `0.2.1`) at once when the
recogniser's answers were unusable for most chunks, which a resume could only repeat; the same
command then starts it again from nothing.

### The recording's language (`--language`, since 0.5.0, story Q23)

```console
vsift transcript retranscribe ses_0123456789abcdef --language en --json
vsift transcript retranscribe ses_0123456789abcdef --from 900000000 --to 930000000 --language ru --json
vsift job start ses_0123456789abcdef --language en --json
```

**One language per run ([ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md), note of
2026-12-22).** The recogniser names a language for each 30-second chunk by itself. A run then takes one
language for the whole: the one a person gave, or else the one most of its chunks were heard as (at least
three chunks of ten words or more, and more than half of those). A chunk of ten words or more that was
heard as another language is recognised once more in the run's: always when a person gave the language,
and otherwise only when the recogniser was unsure of its own guess (a probability below 0.70), so that a stretch really spoken in another language mostly stays in it. Such speech
can be heard unsurely too, and is then written in the run's language ([L-314](../planning/known-limits.md#l-314)): the flag
and `language_heard` say where. The new answer is kept unless it loops or is
unusable; time that only the first answer had words for is listed in `local_asr.unplaced_ranges`. Where a
chunk's language stays in doubt, its segments are flagged ("A stretch whose language is in doubt",
above). Without `--language`, nothing is recognised again in a run of three chunks or fewer (up to 80 s), or
while no language has a majority.

In these rules Chinese, Japanese, Thai, Lao, Khmer and Burmese, written without spaces, count as one word for
every three letters.

**`--language <CODE>`** is an option of `job start` and `transcript retranscribe`: one of whisper.cpp's
language codes in lower case (mostly the two letters of ISO 639-1), or `auto`. Give it when the recording,
or the part, is in one language. Any other value is `INVALID_ARGUMENT` (exit 2) before any work, and the
refusal does not repeat it. With a host's own recogniser (the embeddable engine) the option is refused the
same way. Without the option, `transcript retranscribe` keeps a language a person **gave** for an earlier run,
never one that was only heard, and only when that run covered the whole range now transcribed: a language
given for a part holds inside the part and never becomes the whole recording's. The revision's own run
decides when it covers the range, otherwise the runs its kept text comes from; where those were given
different languages, or one of them none, nothing is kept. `auto` drops it. `vsift <video>`, a `job run`
request and the MCP tools have no such option ([L-311](../planning/known-limits.md#l-311)). (Added 2026-12-22: before `--language`
was first released, MCP's `start_transcription` gained it, as `language`.) A given language is part of
the recognition, seed and operation keys, the request digests and the revision id, and is stored with the
job, so a resume uses it and the same `--operation-id` with another language is `IDEMPOTENCY_CONFLICT`;
without one every key and id is computed as if the option did not exist.

**What the result says.** `local_asr.given_language` and `local_asr.language_source`, both only when a person
gave the language: `given` for this run, or `inherited` from an earlier run (the terms of
`--terms` are never inherited, so the result says so), and
`local_asr.language_decoded_again_chunks`, the number of chunks whose text is from the second
recognition, only when it is not zero. The revision's `language` is the one every
chunk's text is in, or `null` when they differ. Since `0.5.0` a chunk the recogniser wrote no
words for has no say in it, in any run: the language it names over silence or music is a guess about nothing.

### The person's terms (`--terms`, since 0.5.0, ADR 0040)

```console
vsift ./demo.mp4 --terms "Lexeme Forms, Wikidata, SQL"
vsift transcript retranscribe ses_0123456789abcdef --terms "Lexeme Forms, SQL" --json
vsift job start ses_0123456789abcdef --terms "Lexeme Forms, SQL" --json
```

**A hint for names the recogniser does not know
([ADR 0040](../decisions/0040-the-users-terms.md)).** `--terms <LIST>` on `vsift <video>` (and
`vsift watch`), `job start` and `transcript retranscribe`, a `terms` array on a `job run`/`job batch`
`retranscribe` step, and a `terms` argument of the MCP tool `start_transcription` give whisper.cpp
the person's terms (product names, technical words) as its initial prompt. `LIST` is the terms
separated by commas. Each is trimmed and empty pieces are dropped; a term is 1 to 64 bytes, holds a
letter or digit and no control character or comma; terms that are the same words with other case or
spacing are kept once, the first as given; at most 32 terms, and the prompt (the terms joined by `, `)
at most 200 bytes, which always fits whisper.cpp's 223-token prompt window whole. Anything else is
refused before any work: `INVALID_ARGUMENT` (exit 2), with a fixed summary and a remediation that
names the rule broken and never a term. With a host's own recogniser (the embeddable engine) the
option is refused the same way: only whisper.cpp takes a prompt.

**Opt-in, and its own work.** Without the option nothing changes: the argument list, every key, job
id, revision id and record are byte for byte what they were. With it, the recogniser is given
`--prompt <terms>` as one argument, on one more decoding of each chunk in which at least 3 words were heard. The terms are part of the recognition, seed and operation keys, the
request digests and the revision id, and are stored with the job, so a prompted run never reuses an
unprompted one, a resume prompts the same way, and the same `--operation-id` with other terms is
`IDEMPOTENCY_CONFLICT`. The local-ASR preflight runs unprompted and its pass is shared.

**The answer without the terms comes first.** Every chunk is recognised without the terms first, exactly as in a run
without the option, and then once more with them. The second answer replaces the first, whole, only when it is in the
same language, holds no suspected loop and keeps the first one's words: at most 7 words in a row may be missing or
different between runs of 3 or more words that both have, and there must be at least one such run. Nor may it claim more than 0.5 s of
new time where the chunk overlaps another, because the merge goes by time there. Otherwise, or when the second decoding fails, the first
answer stands. Where two chunks meet, the other chunk's wording can still be kept, so more than 7 words can differ there. **A run with terms therefore takes about twice as long to recognise.** The result does not say
which chunks kept the answer without the terms. In `0.5.0-rc.1` the terms could make whole sentences go missing
without a word about it ([L-328](../planning/known-limits.md#l-328)).

**What the result says.** The revision's `local_asr.prompt_terms` lists the terms as kept (absent for
an unprompted run). Every read decides two flags for a locally recognised segment of a prompted run,
by the run's own terms (a carried segment by its own run's), and never stores them:
`holds_prompted_term` when its words hold a term (compared as search compares words; a term matches
consecutive words joined without spaces, so `watch list` holds `watchlist`), and `prompt_echo` when it
has at least 2 words and at least 80 % of them are words of the terms. A segment carries those that
apply as `prompt_flags`, in that order, in both views, in a search hit, in `--events jsonl` records and
in a `bundle search` hit; it is absent otherwise. An answer that holds a flagged segment carries one
fixed warning (`PROMPTED_TERMS_IN_RESULT`), which never names a term: `Part of this result was
transcribed with your terms as a prompt, and some segments hold one of the terms or read like the list
itself (prompt_flags on each such segment). The prompt helps spell the terms, but it can also make the
recogniser write a term nobody said, most of all over noise or silence. Listen to a marked segment
(vsift audio with --from and --to) before quoting it.` The status stays `complete`: the transcript is
whole, and the flag tells the reader how to weigh a segment
([L-302](../planning/known-limits.md#l-302)). A term that is never spoken can also turn a nearby ordinary word into one
of its words; that word is neither a term nor the list, so no flag marks it (measured, ADR 0040 section 12's note). The
option's help therefore says to give only terms expected to be spoken. The text views print the number of terms (they are the
person's own text, as a query is) and mark a flagged segment; `vsift <video>`'s transcript file names
the number in its header and marks each flagged line. Examples:
[`transcript-get.prompted.json`](../../schemas/v1/examples/transcript-get.prompted.json) and
[`search.prompted.json`](../../schemas/v1/examples/search.prompted.json).

**Where the terms never appear:** job status, progress and stream events, errors, warnings and logs.
They are visible to other processes of the same machine while `whisper-cli` runs, because whisper.cpp
takes the prompt only as an argument ([L-304](../planning/known-limits.md#l-304)): do not put a secret
in them. The prompt is a hint, not a rule: whisper.cpp drops it in a fallback pass and a later pass
inside a chunk can push it out ([L-303](../planning/known-limits.md#l-303)).

### P10 recoverable jobs

```console
vsift job status job_0123456789abcdef0123456789abcdef --json
vsift job resume job_0123456789abcdef0123456789abcdef --json
vsift job cancel job_0123456789abcdef0123456789abcdef --json
vsift session status ses_0123456789abcdef --json
```

Every `transcript retranscribe` runs as a recoverable job
([ADR 0020](../decisions/0020-recoverable-jobs-and-durable-publication.md)); its id is
in the result's `data.job.job_id`, in `error.affected_ids` of an interrupted or busy
run, and in `session status`. The job commands take the job id only: the job's session
is found through the session root's job index. They are grammar-checked first (one
`job_...` identity; a malformed one is a `parse` failure). `--events jsonl` writes the
one terminal event, like every command without evidence records; `job resume` first
writes the resumed run's chunk progress, as `transcript retranscribe` does (P11 PR 1), and
both write a `lifecycle` `admission_waiting` event (`reason` `queued_work`) when the run waits
for queued work to give back the capacity (0.3.0, ADR 0033 section 6).

- `job status <job>` reports one job
  ([`job-data.schema.json`](../../schemas/v1/job-data.schema.json), example
  [`job-status.json`](../../schemas/v1/examples/job-status.json)): `job_id`,
  `session_id`, `kind` (`retranscribe`, or since 0.3.0 `prepare`), `state` (`queued`, `running`, `cancelling`,
  `committing`, `interrupted`, `succeeded`, `failed`, `cancelled`), `live_owner`
  (a process holds the job now), `resumable` and `resumable_reason` (`interrupted`,
  `not_started`, or why not: `live_owner`, `succeeded`, `failed`, `cancelled`,
  `session_not_open`), `operation_id` (the caller's first id, or a succeeded job's own
  commit id, which replays it), `request.range`, `progress` (`chunks_total`, `null` for a
  job created before P10 PR 3, and `chunks_checkpointed`, the checkpoints it keeps now),
  `attempts` in its current epoch, `result` (`revision_id` and `generation` of a
  succeeded job) and `failure` (`code` and `retryable` of the failure that ended the
  last attempt of an interrupted or failed job). A job whose process ended without
  recording it is reconciled first: `succeeded` when its commit is in the session's
  manifest chain, else `interrupted`; a live job is never taken over. No member names a
  path, transcript text or provider output.
- `job resume <job>` continues an interrupted (or never started) job from its
  checkpoints, under the operation id the caller first bound to it, and answers
  ([`job-resume-data.schema.json`](../../schemas/v1/job-resume-data.schema.json), example
  [`job-resume.json`](../../schemas/v1/examples/job-resume.json)) with `job` (the job
  afterwards) and `outcome` (exactly `transcript retranscribe`'s data), the envelope's
  `operation_id`, the session's lifecycle and the same warnings, including
  `resumed_from_checkpoint` and `checkpoint_discarded`. It is a long command:
  interruptible as above. Jobs never renew their session.
- `job cancel <job>` cancels a job and reports it afterwards (`job-data`, example
  [`job-cancel.json`](../../schemas/v1/examples/job-cancel.json)). Cancellation is
  serialized with the commit under the job's state lock: an interrupted or queued job
  no process owns is `cancelled` at once and its checkpoints are removed; a live job is
  marked `cancelling` and its owner notices within 250 ms, stops its provider and
  cancels the job before any commit (the owner's own command then fails `CANCELLED`); a
  job that is `committing` or `succeeded` keeps its result and the answer carries the
  warning `cancellation_too_late`; a failed or cancelled job is reported as it is. Since
  0.3.0 a cancelled job that had published part of its revision seals it as stopped,
  keeping every published segment (see "Transcripts published as they go"). When that
  seal cannot land now (the session is busy), the job is still cancelled and the answer
  carries the warning `revision_left_open`: the revision stays open, and every other
  transcription or retention of the session answers `BUSY` with the remediation
  `job cancel <job>` until a repeated cancel seals it. Otherwise repeating a cancel
  changes nothing. A cancelled or failed job is started afresh (a
  new epoch) by running the original command again.

`session status <session>` additionally lists the session's newest jobs, most recently
changed first: `jobs` (at most 16 items of `job_id`, `kind`, `state`, `live_owner`,
`resumable`, `resumable_reason`) and `jobs_truncated` (whether it holds more). The list
is read-only: a crashed job is shown as reconciliation would record it. Every other
member of the status is unchanged; `session list`, `renew` and `close` do not list jobs.

| Condition | Code |
| --- | --- |
| No session of the root holds the job (also a missing root) | `INVALID_ARGUMENT` (fixed remediation) |
| `job resume` of a succeeded, failed or cancelled job | `INVALID_ARGUMENT` (the job in `affected_ids`) |
| `job resume` of a job whose session is closed or expired | `INVALID_ARGUMENT` (the session and job in `affected_ids`; a closed or expired session cannot be renewed, so open a new session with `ingest` and run the request there) |
| `job resume` of a job recorded with another recogniser: the whisper.cpp build, the model, the decoding profile or the threads changed since it was recorded, as after the upgrade to `0.4.1` (`r0-v2`) (`0.4.1`) | `INVALID_ARGUMENT` (exit 2; the session and job in `affected_ids`; nothing is recognised or changed; the suggested command is the job's `job cancel`, which seals what it published as stopped, then the original command starts afresh). Before `0.4.1` such a resume started a fresh job beside it, or answered `BUSY` as if the job were running |
| `job resume` of a job a process owns now | `BUSY` (the job in `affected_ids`, `retry_after_ms` 2000) |
| `job resume` interrupted by Ctrl-C/`SIGTERM` | `CANCELLED` (exit 6; the session and job named, `job resume` suggested again) |
| `job cancel` while an owner appeared meanwhile, or the state lock stayed busy | `BUSY` |
| Every failure of `transcript retranscribe` (the resumed run) | as listed above |

### Transcripts published as they go (0.3.0, ADR 0033)

```console
vsift transcript retranscribe ses_0123456789abcdef --json
vsift transcript get ses_0123456789abcdef --from 0 --to 600000000 --json
vsift transcript get ses_0123456789abcdef --since <since_token> --json
vsift search ses_0123456789abcdef --query "error 42" --since <since_token> --json
```

**A revision grows as its run goes ([ADR 0033](../decisions/0033-progress-during-long-transcriptions.md)).**
Since 0.3.0 `transcript retranscribe` and `job resume` publish their revision while they
run: the revision is **open** from its first part, and after a chunk, at most every 10 s
and in at most 64 parts, the run commits what no chunk still to come can change (every
stretch of speech that ends before the next chunk's earliest possible audio; the merge
rules themselves are unchanged). A published segment is final: it is cited at once and
has the same identity, time and text in the revision the run **seals** when it ends,
which is the revision a run that published nothing would seal, byte for byte. A worker's
`retranscribe` step publishes only at its seal, as before. While a revision is open,
`transcript get` and `search` read it by default (the newest revision); the revision it
supersedes stays readable with `--revision`. A session holds at most one open revision:
another `transcript retranscribe` of it answers `BUSY` naming the job, as a frame does
while a transcription runs, and `session retain` answers the same until the revision is
sealed.

**Reading an open revision.** The answer is `partial`: what the run has not published yet
is listed in `transcript_coverage.untranscribed_ranges` and also in `pending_ranges`
(new, present only then); the envelope coverage gives the reason `untranscribed_range`
followed by `transcription_pending`; and the fixed warning says what is pending, that it
is not silence, and how to read on. Where the revision it supersedes still holds text
over the pending part, `transcript_coverage.pending_covered_by` names that revision and
those ranges, for `--revision`. The revision block carries `state` (`open`) and
`published_until_us` (the time before which it is final), and `local_asr.pending_chunks`.
A sealed revision read without `--since` carries none of these members, so every such
answer is the one 0.2.x gave. Examples:
[`transcript-get.open.json`](../../schemas/v1/examples/transcript-get.open.json) and
[`search.open.json`](../../schemas/v1/examples/search.open.json). Over an open revision
the coverage is as of the page that was read; a search's later pages may miss a hit
published after its first page, which `--since` finds (known limit L-219).

**Following it: `--since`.** Every answer to `--since`, and every answer over an open
revision that ends its read (it has no `next_cursor`), has `data.since`: `since_token`,
`revision_state` (`open`, `sealed` or `stopped`) and `more` (the answer stopped at its
limit with more already published). A paged read gives it on its last page only: a token
follows on from everything its answer's revision held, so one given on an earlier page
would skip the pages between. Follow `next_cursor` to the last page (the cursor reads
the same revision while it grows), then follow the token.
`transcript get --since <token>` answers the segments the token's revision published
after it, in start order (`--from` and `--to` may then be left out; the range is clipped
to the source), and `search --since <token>` the hits among them. A token follows the
one revision its answer read, into its sealed or stopped form, and never another; it is
bound to the session and expires with it, like a cursor, and is refused (the cursor's
`INVALID_ARGUMENT`) for another session, another `--revision` or after the session
expires. `--since` cannot be combined with `--cursor`.

**Ending early: stopped revisions (changed behaviour, D1).** Nothing published is taken
back. A job that is cancelled (`job cancel`), or fails in a way it cannot resume from
(most of its chunks unusable, its attempts used up), after it had published part of its
revision seals it as **stopped**: every published segment stays, followed by the text of
the revision it supersedes that starts at or after the time it stopped at, inside the
replaced range where the run wrote nothing (and everything after the range); the chunks
it never reached are `not_reached` (`local_asr.not_reached_chunks`); `state` is `stopped`
and `published_until_us` the time it stopped at; and a read of it is `partial` with the
part it did not reach untranscribed, unless earlier text covers it. Until 0.2.x such a
run committed nothing. A run that published nothing (a run stopped before its first
part, a worker's step) still commits nothing. A first Ctrl-C or `SIGTERM` leaves the
job interrupted as before, with its revision open: `job resume` continues the same
revision from its next part, and `job cancel` seals it as stopped. A resume by a VSift
whose merge rules differ from the ones that published the revision seals it as stopped
and fails `INTEGRITY_FAILURE`; retranscribe the rest with `--from` and `--to`.

| Condition | Code |
| --- | --- |
| `transcript retranscribe` of a session whose open revision another job publishes | `BUSY` (the session and the job in `affected_ids`) |
| `session retain` while a revision is open | `BUSY` (the session and the job in `affected_ids`) |
| Either of the two above when the open revision's job has ended (its `job cancel` could not seal it) | `BUSY` (the session and the job in `affected_ids`; the remediation's command is `job cancel <job>`, which seals the revision as stopped) |
| `--since` with a malformed, foreign or expired token, or with another `--revision` | `INVALID_ARGUMENT` (the cursor's remediation) |
| A resume under other merge rules than the open revision's | `INTEGRITY_FAILURE` (the stopped revision is committed) |

### `job start`: preparing a session in the foreground or the background (0.3.0, ADR 0033)

```console
vsift job start ses_0123456789abcdef --json
vsift job start ses_0123456789abcdef --mode watched --json
vsift job start ses_0123456789abcdef --first 600000000:660000000 --json
vsift job status job_0123456789abcdef0123456789abcdef --json
```

**One command for the transcription, chosen by who is waiting
([ADR 0033](../decisions/0033-progress-during-long-transcriptions.md) sections 5 and 6).**
`job start <session>` records the session's `prepare` job and runs it in one of two modes:

- **quick** (the default for a recording expected to be recognised within about 161 s: under
  10 minutes with the default `base` model, under about 3 minutes 13 s with `small` and about
  2 minutes 29 s with `small_q5_1`): in the foreground, as `transcript retranscribe` does; the
  call answers when the job is done and the revision is sealed in one generation;
- **watched** (the default for a longer one, and when the session holds no transcript
  yet, so its length is not known): a runner in the background, which publishes the
  revision as it goes ("Transcripts published as they go") and leaves one unit of the
  root's admission capacity free, so `frame get`, crops and audio clips are admitted while
  it runs. The call answers once the runner holds the job, or has ended it already, within
  10 s; a job that was interrupted before is not taken until a runner holds it.
- **queued** (only with `--mode queued`: several recordings, or no rush): a runner in the
  background that waits its turn in the root's queue (first in, first out, one queued job a
  root at a time, across sessions), then runs at the root's whole capacity and publishes at
  its seal. While it waits, `job status` shows it `queued`, held by a live runner, with
  `queue_position` (0 for the next to run), counting the jobs ahead of it that a runner
  waits for: a queued job nobody runs (its runner was killed, or the machine restarted)
  keeps its place but does not hold up the jobs behind it, and runs in its place again
  once `job start` or `job resume` gives it a runner. Jobs entered in the same second keep
  the order they arrived in. **It never blocks someone waiting:** an
  interactive command or a watched job that finds the capacity taken by queued work is not
  refused, but waits (up to 120 s) while the queued run gives the capacity back at its next
  chunk boundary, and takes it back once nobody waits. A transcription that waits so says so at once: with `--events jsonl`, a `lifecycle`
  `admission_waiting` event with `reason` `queued_work` (`line` and `request_operation_id`
  `null`; a worker request's carries its own), and in readable text on a terminal the live
  line `Waiting for queued work to make room (at most 2 min)` until the recognition
  reports. The 120 s are counted over the whole run, its retries included. A session
  write, an evidence capture, a visual window or a watched job's background runner waits
  the same way without saying so (L-223). The queue is kept on disk
  (`job-queue/` of the root) and survives a restart: its jobs keep their order, and `job start`
  (or `job resume`) of a waiting one starts a runner that takes its turn again; nothing runs the
  queue on its own (L-222). A queued job that was interrupted and is resumed waits its turn
  again as `queued`, keeping its checkpoints (`resumable_reason` `interrupted` when no runner
  holds it), so `job cancel` and `session close` stop it while it waits, as any queued job
  (0.3.0, Fable review C-4). An entry whose job cannot be read for a moment keeps its place.

`--mode quick|watched` overrides the choice.

**Its steps, in order (the `streams` of `job status`).** **Changed in `0.4.1` (ADR 0033, D6 amended
2026-12-14):** the transcript runs before the visual index, so a watched run's transcript is readable
within about half a minute; until `0.4.0` the order was `first`, `visual`, `transcript`.

1. **`first`**, with `--first <from_us>:<to_us>` (at most 30 minutes; an empty, reversed or
   longer window is a `parse` failure): the range the caller named, widened to whole chunks of
   the whole run's chunk plan (from the start of the chunk at or before it to the end of the chunk
   that reaches its end) and retranscribed as a range, sealed at once as a revision of its own,
   whose id is in that stream's job's result. Its chunks' answers are kept in the runner's memory
   for the whole transcript (D5).
2. **`transcript`**: the whole-source retranscription. It takes the first window's answers for
   the chunks with the same window instead of recognising them again (`outcome.job.chunks_reused`
   counts them), so its revision is the one a run without `--first` makes. While it runs, a read of
   the window names the first window's revision in `pending_covered_by` for what it has not
   published yet.
3. **`visual`**: the source's visual-candidate index, analysed in batches of 10 windows (10
   minutes of video), each committed as an index revision, until every window is indexed;
   `candidates` is then a warm read (before that, `candidates` analyses the windows it needs
   itself). A source without video skips it (`state` `skipped`). It has
   no job of its own: its `state` is `running` while the runner works on it, `succeeded` once every
   window is indexed, and the `prepare` job's otherwise; a resume analyses only the windows still
   missing. Its `media` counts windows of video (`published_until_us` is how far it is indexed).

**A resume does not transcribe again** (since `0.4.1`). A `first` or `transcript` stream that an
earlier run of the same job sealed is taken as it is: the job's progress record names the stream's
job, and the job store and the manifest chain confirm that it succeeded and its commit landed.
Without that proof the stream runs again. A visual stream that fails for a reason a retry cannot
get past fails the job with the transcript sealed and readable
([L-289](../planning/known-limits.md#l-289)).

The job derives from the session, the mode, the first window and the sealed revision it starts
from: asked again while it runs, `job start` finds it
(`start.state` `running`); once it succeeded, the session is prepared and `job start`
answers `done` with the same job; a failed or cancelled one starts again (`restarted`), as
does one left `cancelling` by a runner that died before it finished cancelling; an
interrupted one is taken up again (`waiting`). The transcript runs as a whole-source
retranscription job of its own, so its checkpoints, resume and commit are those of
"P10 recoverable jobs". A watched recognition takes the root's capacity less one and
runs one thread fewer than a foreground run on a machine of 4 or more threads (since
`0.5.0`; before, its threads were the root's capacity less one, which a
smaller machine keeps), which its provenance records, so its
revision is not the same revision as a foreground run's (L-154). The transcript's job records that share, so
`job resume` of it, from `job status` streams or `session status`, recognises with the
same share and continues the same job.

**The answer** ([`job-start-data.schema.json`](../../schemas/v1/job-start-data.schema.json),
example [`job-start.watched.json`](../../schemas/v1/examples/job-start.watched.json)):
`job` (the `prepare` job, `job-data`, with `request.first` when one was named), `start` (`state`, `mode`, `mode_basis`: `requested`,
`short_recording`, `long_recording` or `length_unknown`, where since `0.4.0` short and long mean expected to be recognised
within about 161 s or not, with the model that will run (ADR 0033's note of 2026-12-03); `runner`: `foreground`,
`background` or `none`; and for a background runner its `detachment`) and `outcome`, for a
quick job the retranscription it committed, exactly as `transcript retranscribe` reports
it (with its operation id, lifecycle and warnings in the envelope), and `null` otherwise.

**The runner.** The same executable, by its own path, as `job resume <job> --json` with the
caller's `--session-root` and `--host-isolation`, its standard streams connected to
nothing and its working folder the executable's own; no shell. On Unix it leads a process
group of its own (`detachment` `process_group`), so a terminal's Ctrl-C and a kill of the
caller's group do not reach it. On Windows it starts in a hidden console and a process
group of its own and leaves the caller's job object (`left_callers_job`), unless that job
forbids it (`in_callers_job`: whatever ends the caller's job, such as an IDE's terminal,
ends the runner too). A runner that does not hold the job within 10 s is ended and the
call fails (below); the job waits for `job resume`, which runs it in the foreground.

**Following it.** `job status` of a `prepare` job adds `request.mode` and `streams`, one
entry for each stream the job runs, in the order it runs them (`first` only when one was asked for,
then `transcript`, then `visual`; until `0.4.0`, `visual` before `transcript`). **Changed in `0.4.0-rc.2` (#704):** every one is listed from the
start; a stream not begun yet is `not_started`, with `job_id`, `stage`, the chunk counts,
`published_until_us` and `media` all `null`, so a reader sees what runs before the transcript. A job that
failed or was cancelled before a stream began lists that stream as `not_started` too. Until `0.4.0-rc.1`
only the streams already begun were listed, so a watched job showed no `transcript` entry until its visual
index ended. Each entry has the stream's own `job_id` once it has one, its
`state` (that job's, or `not_started`), `stage`, `chunks_done` and `chunks_total`,
`published_until_us` (how far its revision is published) and `media`: `done_us` of
`total_us` microseconds of the recording, `elapsed_ms`, `speed` (media seconds a wall
second over the chunks recognised in this attempt; chunks reused from checkpoints do not
count, nor does an admission wait), `percent`, and `estimate` (`remaining_ms`, `basis`
`cumulative_measured_speed`, `fresh_chunks`): the media still to do over that speed,
`null` until two fresh chunks and 20 s of work, and only while a process runs the stream.
It is optimistic over silence, and labelled an estimate. The runner records these figures
at most once a second; they are advisory. Example:
[`job-status.prepare.json`](../../schemas/v1/examples/job-status.prepare.json). A
`recognising_speech` progress event of `--events jsonl` (`transcript retranscribe`,
`job resume`, `job start`) carries the same `media` member.

**Stopping it.** `job cancel` of the `prepare` job cancels its stream's job too: the
runner stops its provider within about a second and seals what it published as stopped.
**`session close` now stops the session's running jobs (changed behaviour):** it asks
every job a process runs to cancel, waits up to 10 s for them to stop, then closes. A
runner that has not stopped by then still holds the session (it holds it for as long as
it lives), so the close answers `BUSY`, retryable, and closes nothing; the same command
closes the session once the runner has ended (corrected 2026-11-11, Fable review C-6:
this paragraph said the close went ahead and the runner failed its next publication,
which the store does not allow). Until 0.2.x a close while a transcription ran answered
`BUSY` at once. A close removes the session's jobs from the root's queue. A runner killed
outright leaves the job interrupted and resumable; on Windows its providers end with it,
on Unix a provider can outlive it until its chunk ends (L-220).

**The live line.** When the output is readable text (no `--json` or `--events`) and
standard error is a terminal, `transcript retranscribe`, `job resume` and a quick
`job start` show one line on standard error, updated at most once a second and cleared
before the result: `Transcribing 34:10 of 1:30:00 (37%), 2.1x real time, about 27 min left
(estimate)`. It never appears in JSON or JSON Lines output, nor when standard error is a
file or a pipe. Under the same conditions `ingest --url` writes one line, which stays, before
it fetches a link it accepted: `Fetching the video. A long one can take several minutes; VSift
stops the download after 30 minutes.` It names the `--max-download-seconds` in force and nothing
of the link.

| Condition | Code |
| --- | --- |
| `job start` of a session that is closed or expired | `INVALID_ARGUMENT` (the session and job in `affected_ids`, as for `job resume`) |
| `job start` of a session the root does not hold | as `session status` |
| The background runner could not be started, or ended before it held the job | `MISSING_CAPABILITY` (the job in `affected_ids`, `job resume <job>` suggested) |
| The background runner did not hold the job within 10 s | `DEADLINE_EXCEEDED` (the same) |
| A quick job's transcription fails | as `transcript retranscribe` |

### P11 `job run`

```console
vsift --session-root /srv/vsift/workspace job run --request request.json \
  --input-root /srv/vsift/inputs --bundle-root /srv/vsift/bundles --json
vsift --session-root /srv/vsift/workspace job run --request request.json \
  --input-root /srv/vsift/inputs --drain-timeout-ms 30000 --events jsonl
```

`job run` (P11 PR 3, [ADR 0021](../decisions/0021-worker-and-batch-host.md) sections 2,
4 and 6) runs one job request (below) in the worker workspace `--session-root` names.
Flags:

- `--request <file>` (required): one job-request v1 document of at most 64 KiB. It is
  read bounded and decoded strictly before anything else; a refused request is
  `INVALID_ARGUMENT` (or `UNSUPPORTED_SCHEMA`) with its fixed rejection's remediation,
  and a file that cannot be read `INVALID_ARGUMENT` with fixed remediation. Nothing of
  the input is echoed.
- `--input-root <dir>` (required): the absolute, existing, local directory every path of
  the request is relative to (contained inputs, below).
- `--bundle-root <dir>`: the absolute, existing directory a `retain` step writes
  `<bundle_name>` into; a request with a `retain` step and no usable bundle root is
  `INVALID_ARGUMENT` before anything runs.
- `--drain-timeout-ms 0..300000` (default 0): after a shutdown signal, how long the
  running step may finish before it is cancelled (D4).
- `--admission-wait-ms 0..60000` (default 60000): how long a step waits for admission
  capacity, retrying with full jitter, before it answers `BUSY` (`0`: at once).

Requests run only in a workspace created by `session init-workspace` (D1); a desktop
root is `INVALID_ARGUMENT` with fixed remediation. A durable request in an ephemeral
workspace is refused (`workspace_not_durable`); an ephemeral request in a durable
workspace opens a durable session (the workspace decides, ADR 0020 D-3).

**Steps.** The request's target, then each step, in order; each is one operation, run
at most once per operation id:

- *ingest* (an `ingest` target) copies the source (and imports a supplied transcript,
  as `ingest --transcript --transcript-offset` does) into a new session whose id is
  recorded before the copy starts. The files are opened inside `--input-root` one name
  at a time following no link: a link anywhere on the path is `path_outside_input_root`
  (L-062), a missing file `INVALID_ARGUMENT`, a directory, special file or file with
  several hard links `INVALID_SOURCE`.
- *retranscribe* runs `transcript retranscribe` of the range as a recoverable job under
  the operation id `op_` + 32 hex digits of SHA-256(`vsift.job-step.v1`, the request's
  operation id, the step's index): `job status <job>` reports it, and a redelivered
  request continues or replays it.
- *candidates* runs `candidates` over the range (the whole video without one) until no
  window is left unanalysed, at most 16 calls per try of the step; what stays uncovered
  (`undecodable`, `no_decoded_frame`, a candidate budget) is its `coverage` and makes it
  `partial`. A call that analysed nothing because other requests held the workspace's
  capacity is `BUSY`, and the step is tried again (with 16 calls again) after a backoff
  within the host's admission wait, as any `BUSY` step is; the windows already analysed
  are kept. When the wait runs out the request fails `BUSY`, and when the next try would
  leave less than one second of the request's deadline it fails `DEADLINE_EXCEEDED`;
  either way it stays resumable.
  Since `0.2.2` ([#433](https://github.com/smormah/vsift/issues/433)): before, such a call
  ended the step, and a window was left `not_analyzed` in a `partial` result although the
  video was fine.
- *retain* writes the bundle under a hidden staging name beside
  `<bundle-root>/<bundle_name>` and renames it once it validates; its outputs name the
  bundle and the SHA-256 of its manifest. A directory already under the name is
  accepted only when it validates as this session's bundle, else `INVALID_ARGUMENT`
  (L-064).
- *close* closes the session; a closed session is success.

**Result.** The `job-result` (below) is the `data` of every outcome, and the envelope's
`operation_id` is the request's. `complete` and `partial` (with the partial warning)
exit 0. A `failed` or `cancelled` request carries the error of the failure that ended it
(the failing step's, or the refusal's): its code, fixed remediation, `retry_after_ms`
(every `BUSY` has 2000) and the session in `affected_ids`; the exit status is its class
(D5: the failing step's; a shutdown is 6). The result names no path and carries no
evidence text; the session is named once it exists.

**Replay, conflict, busy, continue (ADR 0021 section 4).** Each request is recorded in
the workspace under its operation id:

| The workspace holds | Same request digest | Another digest |
| --- | --- | --- |
| nothing (never recorded, or recorded and then pruned: see below) | run it (attempt 1) | run it |
| an ended request (complete, partial, or failed for good), while its record is held | the recorded result again, `replayed: true`, exit as recorded, nothing run, even if the inputs are gone | `IDEMPOTENCY_CONFLICT`, exit 2, nothing changed |
| a request another process runs now | `BUSY`, exit 4, `retry_after_ms` 2000 | `IDEMPOTENCY_CONFLICT` |
| an unfinished request (interrupted, cancelled, or failed with `BUSY`, `DEADLINE_EXCEEDED`, `STORAGE_IO` or `CANCELLED`) | continue from the first unfinished step (`attempt` + 1) | `IDEMPOTENCY_CONFLICT` |

A redelivered request therefore commits once while its record is held: one session per
operation id, and every delivery after the first recorded result returns exactly that
result. **The record is held while its session exists, or while the workspace holds fewer
than 4,096 records; it is not held for the session's retention** (see the 4,096 limit
below and the runbook's "Duplicates and operation ids"). Spacing, member
order and an omitted or `null` deadline do not change the digest. When an ended
request's result cannot be recorded, its work is committed but the result is not
acknowledged: `STORAGE_IO` (exit 7) with the result as `data`; delivering the request
again records and returns it. A workspace keeps at most 4,096 records. Only when it holds
that many and a request with a new operation id arrives, the records whose session no
longer exists (and that no process holds) are all pruned, and with none to prune the new
request is `RESOURCE_LIMIT` (L-063). Once a record is pruned, the same id and request runs
again (a new session, `replayed: false`) and the same id with another request is accepted,
not `IDEMPOTENCY_CONFLICT`: a supervisor that redelivers after the session was cleaned must
not rely on a replay or a conflict (#286).

**Retries and deadline (X-09).** A step that meets contention (`BUSY`: an admission
unit, a busy session or writer, the same job elsewhere, the root's lock while another
request opens a session) is tried again after a
full-jitter backoff within `--admission-wait-ms` and the deadline; nothing else is
retried. In the measurements made (Windows 11, a debug build, in process: 21 and 28 percent)
between one request in five and one in four of a batch of 20 at concurrency 4 met the last
(L-131); a try that failed after it registered a session removes that registration, waiting up
to five seconds for a busy root to let it. The deadline is the request's `deadline_ms`, or one day; a step never starts,
and a retry never waits, with less than one second of it left, and a step still
running at the deadline is cancelled at its next boundary: `DEADLINE_EXCEEDED` (exit
5), resumable. Deadlines and waits count per delivery (L-065).

**Shutdown (O-04, D4).** `job run` traps `SIGINT`/`SIGTERM` (console Ctrl-C/Ctrl-Break
on Windows) before it starts. The first signal stops the request before its next step
and, after `--drain-timeout-ms` (at once by default), cancels the running step at its
next boundary: a recognition is left interrupted with its checkpoints, candidates
keep the windows they committed, a commit in progress completes. The request ends
`cancelled` (exit 6), resumable: the same request continues it. A step that fails once
the running step has been cancelled (when the drain time is over, at once without one)
is recorded `cancelled` too, whatever its own failure was: the stop can reach a step's
work as a failure of that work, and recording it would end the request for good; a
failure that was real is answered by the next delivery (#404). A step that fails during
the drain time is recorded with its own failure: nothing `vsift` does in the drain stops
a provider. A second signal escalates (providers are killed without the graceful wait); providers are
always reaped before the process ends.

**Events.** With `--events jsonl`: `lifecycle` `started` (readiness: the workspace's
publication, the isolation, the admission capacity, concurrency 1), `request_admitted`,
`progress` (`running_request` in `steps`; a recognition's `recognising_speech` in
`chunks` with its `job_id`; each with `request_operation_id`), `admission_waiting` when a
step waits, `draining` (`reason` `shutdown`) when a shutdown begins, the `result` event
(`line` `null`), `request_finished` (status, code, rejection, dropped progress),
`stopped` (`reason` `end_of_input`, or `shutdown`) and the terminal event, whose result
is the `--json` response. A failure before the request is read or the workspace is
opened is the one terminal event. Without `--json` or `--events`, only the final job
result is written, as readable text, with a failure's error on stderr; the events
stay JSON Lines only (P13 PR 2b, "Human-readable text" under "Output protocol").

### P11 `job batch`

```console
vsift --session-root /srv/vsift/workspace job batch --requests requests.jsonl   --input-root /srv/vsift/inputs --bundle-root /srv/vsift/bundles   --concurrency 4 --drain-timeout-ms 30000 --events jsonl
```

`job batch` (P11 PR 4, [ADR 0021](../decisions/0021-worker-and-batch-host.md) section 5)
runs the job requests of one file in the worker workspace `--session-root` names, each
exactly as `job run` runs one (steps, records, replay, conflict, busy, continuation,
retries and deadline). Flags:

- `--requests <file>` (required): a regular file of at most 1,000 lines, each one
  job-request v1 object of at most 64 KiB, or blank.
- `--input-root`, `--bundle-root`, `--admission-wait-ms 0..60000` (default 60000) and
  `--drain-timeout-ms 0..300000` (default 0): as for `job run`, for every request.
- `--concurrency 1..16` (default 1): requests run at once; above the workspace's
  admission capacity it is `INVALID_ARGUMENT` before any work.

**Reading.** The file is opened once and its lines counted through the same handle
before anything starts: more than 1,000 lines refuse the whole batch (`RESOURCE_LIMIT`,
exit 5, `termination_reason` `line_limit`, `not_started_from_line` 1, nothing run;
L-066), and a file that cannot be opened or read to its end, or is not a regular file,
is `STORAGE_IO` (exit 7, `input_error`). Then one line is read at a time, and the next
only when fewer than `--concurrency` requests run: the queue is never held in memory. A
reader that stops reading the stream holds the batch back.

**Isolation.** Each line is its own request with its own cancellation, deadline, record
and result. A blank line is skipped but counted. A line that is not a valid request, is
longer than 64 KiB (`request_too_large`) or reuses the operation id of an earlier line
of the same batch (`duplicate_operation_id`) is refused alone: it has a
`request_finished` (`rejected`, its code and rejection) and a summary item, but no
`result` event. A request the engine refuses against the workspace
(`workspace_not_durable`, `path_outside_input_root`) has its result, with the
rejection. With `--admission-wait-ms 0` a request may answer `BUSY` because another
request of the same batch holds an admission unit for a moment (L-067).

**Events.** With `--events jsonl`: `lifecycle` `started` (readiness, with the batch's
concurrency); for each line `request_admitted`, its `progress` and `admission_waiting`
events, its `result` event (with `line`) and `request_finished`, in the order lines
end; `draining` (`shutdown`) when a shutdown begins and `draining` (`drain_timeout`)
if requests still run when the drain time ends; `stopped` with the termination reason;
then the terminal event, whose result is the `--json` response. Progress of a request
always precedes its result. A failure before the workspace is opened, or a concurrency
above the capacity, is the one terminal event. `--json` prints the summary alone, and
human mode prints it as readable text (P13 PR 2b).

**Result and exit (D5).** The `data` of every outcome is the batch summary (below).
Every request complete: `complete`, exit 0; some partial: `partial` with the warning
"At least one request completed with a stated gap; see the coverage of its partial
steps.", exit 0. A shutdown that stopped the reading or a running request: `CANCELLED`,
exit 6, with `termination_reason` `shutdown` and the first line not started. Otherwise
the most severe failure among the lines and the file, in the order 7 > 1 > 5 > 3 > 2 >
(a request cancelled by `job cancel`, exit 6) > 4, with fixed remediation. A supervisor
tells a shutdown from a cancelled line by `termination_reason` (L-067).

**Shutdown (O-04, D4).** The first `SIGINT`/`SIGTERM` (console Ctrl-C/Ctrl-Break on
Windows) stops the reading and every running request before its next step; after
`--drain-timeout-ms` their running steps are cancelled at the next boundary, and a step
that fails once it has been cancelled is recorded `cancelled` (as for `job run`, #404; a
step that fails during the drain time keeps its own failure). Every started request stays resumable: delivering the file again continues the
stopped requests and replays the finished ones. A second signal escalates.

### P11 worker contracts and events

```console
vsift job run --request request.json --input-root /srv/vsift/inputs --json   # P11 PR 3
vsift job batch --requests requests.jsonl --events jsonl                    # P11 PR 4
```

P11 PR 1 publishes the worker contracts
([ADR 0021](../decisions/0021-worker-and-batch-host.md), maintainer decisions D1-D5
accepted 2026-09-28) before the commands that use them: `job run` implements them
since PR 3 and `job batch` since PR 4 (above). The
schemas and frozen examples are authoritative.

**Job request** ([`job-request.schema.json`](../../schemas/v1/job-request.schema.json),
example [`job-request.json`](../../schemas/v1/examples/job-request.json)). One JSON
object, at most 64 KiB and 16 levels deep; every member is required except
`deadline_ms`; unknown members are refused.

- `schema_version` `"1"` (a newer one is `UNSUPPORTED_SCHEMA`, whatever else it holds);
- `operation_id` (`op_` and 16-64 lowercase letters or digits): the idempotency key;
- `durability`: `durable` (only in a workspace initialised as durable) or `ephemeral`;
- `deadline_ms`: 1 to 86,400,000, or omitted or `null` for the host's limit;
- `target`: `{"ingest": {"source": <path>, "transcript": {"path": <path>, "offset_us":
  <signed us>} | null}}` or `{"session_id": "ses_..."}`;
- `steps` (at most 8, run in order after the target): `{"retranscribe": {"range":
  {"from_us", "to_us"} | null}}` (since 0.5.0 with an optional `"terms": [<term>, ...]`, the
  person's terms of ADR 0040, 1 to 32 strings, each a term as `--terms` takes it), `{"candidates": {"range": ... | null}}`,
  `{"retain": {"bundle_name": "[a-z0-9][a-z0-9_-]{0,63}", "include_source": bool}}`
  and `{"close": {}}`. `retain` at most once and followed only by `close`; `close` at
  most once and last; a session target needs a step.

A path is relative to the operator's `--input-root`, with `/` between names: at most
1,024 bytes and 32 names, and no empty, `.` or `..` name, `\`, `:`, control
character, `<>"|?*`, name ending in a dot or a space, or Windows device name (`CON`,
`NUL`, `COM1`, ...). The request digest is SHA-256 over `vsift.job-request.v1`, a line
feed and the canonical form of the decoded request without its operation id: spacing,
member order and an omitted or `null` deadline do not change it. The same operation id
with another digest is `IDEMPOTENCY_CONFLICT` (exit 2).

A refused request is `INVALID_ARGUMENT` (or `UNSUPPORTED_SCHEMA`) with a fixed
rejection and fixed remediation, never an echo of the input: `request_too_large`,
`request_too_deep`, `malformed_request`, `unsupported_schema_version`,
`invalid_operation_id`, `invalid_session_id`, `invalid_path`,
`invalid_transcript_offset`, `invalid_deadline`, `invalid_range`, `invalid_bundle_name`,
`too_many_steps`, `step_order`, `no_work`, `invalid_recorded_at` (0.3.0), `invalid_terms`
(since 0.5.0, ADR 0040: a `terms` list `--terms` would refuse), and, decided by
the host, `path_outside_input_root`, `duplicate_operation_id` (another line of the same
batch) and `workspace_not_durable`.

**Job result** ([`job-result.schema.json`](../../schemas/v1/job-result.schema.json);
examples [`job-run.json`](../../schemas/v1/examples/job-run.json),
[`job-run.replayed.json`](../../schemas/v1/examples/job-run.replayed.json),
[`job-run.partial.json`](../../schemas/v1/examples/job-run.partial.json),
[`job-run.retranscribe-partial.json`](../../schemas/v1/examples/job-run.retranscribe-partial.json),
each the `data` of a `job.run` result). At most 64 KiB; no path and no evidence text.
`operation_id`, `request_digest`, `status` (derived: `cancelled`, then `failed`, then
`partial` when a step left a stated gap, else `complete`), `replayed` (the recorded
result of an earlier call, without new work), `attempt`, `session_id`, `source_id`,
`publication`, `lifecycle`, `steps` (the ingest of an ingest target, then each
requested step: `kind`, `status` (`complete`, `partial`, `failed`, `cancelled`,
`not_started`), `elapsed_ms`, `admission_wait_ms`, `job_id`, typed `outputs`,
`coverage` and `failure`), `failure` (`code`, `retryable`, `retry_after_ms`, the
`step` that ended the request or the `rejection` that refused it) and `controls`
(`isolation` `process_only` or `strict_linux`, `admission_capacity`, `concurrency`,
`resource_limits` `host_cgroup` or `not_enforced`: the attested host cgroup's limits,
never VSift's own, and `free_space_reserve` `enforced` or `not_enforced`: whether the
workspace's free-space reserve was checked before the copy; `enforced` for an ingest
target on every platform since #266, where a Windows host of 0.2.1 or earlier said
`not_enforced`, and a request recorded then replays that answer).
The outputs are: ingest `generation`, `revision_id` (an imported transcript or
`null`); retranscribe `revision_id`, `generation`, `chunks_reused` (the parts its run
did not transcribe are its `coverage`, below); candidates
`visual_index_id`, `generation`, `candidate_count` (the step analyses until no window
of its range is left unanalysed; what stays uncovered is its `coverage` and makes it
`partial`); retain `bundle_name`, `bundle_sha256`, `artifact_count`; close
`generation`. A `partial` `job.run` result carries the warning "The request completed
with a stated gap; see the coverage of each partial step."

**A `retranscribe` step states the parts its run did not transcribe (0.2.2, #362).** If the
recogniser's answers for some chunks of the step's run could not be used (an `unusable` chunk,
above), the step is `partial`, and so is the request, with the worker's warning; the step's
`coverage` is exactly the envelope `coverage` that `transcript retranscribe` gives for the same
revision: `truncated` true, the parts as `<from_us>-<to_us>` in start order (the first 100, then
the reason `gap_list_truncated`) and the reason `untranscribed_range`. A step whose run
transcribed all of its range is `complete` with `coverage` null, as before; only a `candidates`
step always states its coverage. The outputs are unchanged. The revision the step names carries
the rest, as for the direct command: `transcript get --revision <revision_id>` shows the warning
`provider_chunks_rejected` and `revision.local_asr.unusable_chunks`. In `0.2.1` such a step was
`complete` with `coverage` null. **Rolling back:** the reader of `0.2.1` and earlier refuses a
recorded `retranscribe` step that has a `coverage`, so a request record that holds such a
`partial` step is damaged to it and a redelivery of that request to the older release answers
`INTEGRITY_FAILURE` (read from that release's reader, not run against it); every other record is
written byte for byte as before.

**Batch summary** ([`job-batch-data.schema.json`](../../schemas/v1/job-batch-data.schema.json),
example [`job-batch.json`](../../schemas/v1/examples/job-batch.json) for the requests
of [`job-batch.requests.jsonl`](../../schemas/v1/examples/job-batch.requests.jsonl)).
The batch reads at most 1,000 lines of at most 64 KiB, one at a time, and isolates
every line. Its `data`: `counts` (`complete`, `partial`, `failed`, `cancelled`,
`rejected`), `items` (per processed line, in the order they finished: `line`,
`operation_id`, `status`, `code`, `rejection`), `not_started_from_line` and
`termination_reason` (`end_of_input`, `shutdown`, `line_limit`, `input_error`). Exit
status (D5): 0 when every request is complete or partial; 6 when a shutdown stopped
the batch; otherwise the most severe failure class in the order 7 > 1 > 5 > 3 > 2 >
4 (a request cancelled without a shutdown ranks between 2 and 4; an input error is 7,
a line limit 5). `--json` returns the summary only; the full per-request results are
the `result` events of `--events jsonl`.

**Workspace** ([`workspace-data.schema.json`](../../schemas/v1/workspace-data.schema.json),
example [`workspace-init.json`](../../schemas/v1/examples/workspace-init.json)): the
data of `session init-workspace` (P11 PR 2): `profile` `durable_workspace`,
`durability`, `publication` (`os_crash_durable` exactly when durable),
`admission_capacity` (1-64), `session_retention_seconds` (default 604,800, one hour to
2,592,000) and `outcome` (`created` or `already_initialized`). It never names the path.

**Events.** Three event kinds join `evidence` and `terminal`, with the same identity
members (`schema_version`, `event`, `sequence`, `command`, `operation_id`, which is
`null` for these kinds). Every string member is an enum or a bounded identifier; no
event names a path or carries text. Each line is at most 64 KiB.

- `progress` ([`progress-event.schema.json`](../../schemas/v1/progress-event.schema.json)):
  `request_operation_id` (the worker request, else `null`), `job_id`, `stage`
  (`copying_source` in `bytes`, `recognising_speech` in `chunks`, `analysing_video` in
  `windows`, `running_request` in `steps`; since P13 PR 4 `setup install`'s
  `fetching_artifact` in `bytes` and `installing_components` in `components`), `completed`, `total` and
  `progress_dropped` (updates of this request dropped before this event). Advisory: at
  most one per second and 4,096 per request; an update inside the second replaces the
  held one, which is written with the next update or just before the terminal event;
  when stdout is slow, progress is dropped and counted rather than slowing the work.
- `lifecycle` ([`lifecycle-event.schema.json`](../../schemas/v1/lifecycle-event.schema.json)):
  `kind` `started` (with `readiness`: `publication`, `isolation`,
  `admission_capacity`, `concurrency`), `request_admitted`, `admission_waiting`
  (`reason` `admission_capacity`, or since 0.3.0 `queued_work`: queued work holds the
  capacity and gives it back at its next chunk boundary, waited for up to 120 s; that one is
  written by `transcript retranscribe`, `job resume` and `job start` too, with `line` and
  `request_operation_id` `null`), `request_finished` (`status`, `code`, `rejection`,
  `progress_dropped`), `draining` (`reason` `shutdown` or `drain_timeout`) and
  `stopped` (`reason` `end_of_input`, `shutdown`, `line_limit` or `input_error`), with
  the request's `line` and `request_operation_id` where it concerns one.
- `result` ([`result-event.schema.json`](../../schemas/v1/result-event.schema.json)):
  one request's `job-result` and its `line`, written as soon as it ends.

Lifecycle, result and terminal events are never dropped. Example:
[`job-batch.events.jsonl`](../../schemas/v1/examples/job-batch.events.jsonl) (two
requests, one with chunk progress; its terminal result is `job-batch.json`).

### P11 worker workspaces, admission and isolation

```console
vsift --session-root /srv/vsift/workspace session init-workspace \
  --durability durable --admission-slots 8 --retention-hours 168 --json
vsift --session-root /srv/vsift/workspace ingest ./recording.mp4 --json
vsift --host-isolation strict-linux --session-root /srv/vsift/workspace session list --json
```

**Worker workspace (P11 PR 2, [ADR 0021](../decisions/0021-worker-and-batch-host.md)
section 3, D1, D2).** `session init-workspace` creates a worker workspace at
`--session-root`, which must be given explicitly, be absolute, not be the per-user
session cache, and have an existing parent (else `INVALID_ARGUMENT`). Its policy is
fixed when it is created and recorded in the root's ownership marker:

- `--durability durable|ephemeral`: `durable` is accepted only where OS-crash
  durability is qualified (Ubuntu 24.04 with the root on local ext4 keeping write
  barriers); anywhere else the command fails with `MISSING_CAPABILITY` and creates
  nothing. `ephemeral` works everywhere (development and CI).
- `--admission-slots 1..64`: the workspace's admission capacity, in weight units.
- `--retention-hours 1..720` (default 168): how long a session lives after it opens
  or is renewed; renewals never extend a session beyond 720 hours from its opening.

The data is `workspace-data` (above), with `outcome` `created`, or
`already_initialized` when the root already holds exactly this policy. Any other
policy, raised or lowered, and an existing desktop root are refused with
`INVALID_ARGUMENT` and fixed remediation; nothing is changed. Values out of range are
`INVALID_ARGUMENT` (`parse`).

A workspace is used with the ordinary commands through `--session-root`. `ingest
--session-root <workspace>` opens a session with the workspace's durability: in a
durable workspace every session reports `publication` `os_crash_durable` (the command
line's durable mode, ADR 0020 D-3); in an ephemeral one `process_crash_consistent`.
Every session of a workspace reports `lifecycle.mode` `durable_worker` with its
expiry, since the mode names whose rules bound its life; `session renew` extends it
by the retention, and `session clean --expired` removes it once expired, as for any
session. Before a source is copied into a workspace, the filesystem must have
the source's size and a 1 GiB reserve free, else `RESOURCE_LIMIT`, and space that cannot
be read refuses the copy (`STORAGE_IO`); on Windows too since #266 (cycle 1 of 0.2.2, not
released), where 0.2.1 did not check (L-061). A desktop root (the CLI's default) keeps a 16 MiB margin instead of the
reserve and answers `STORAGE_IO` with its own remediation (see "A source within the size limit
that does not fit the session root's filesystem" under `ingest`).

**Weighted admission (X-07, ADR 0021 section 5a).** Every root (4 units for a desktop
root) limits the work it runs at once by weight: a visual-candidate window's `FFmpeg`
pass takes 2 units, a source copy, probe or evidence extraction 1, and a local
speech-recognition attempt its recognizer threads, capped at its share of the root.
Since `0.5.0` the threads follow the machine: its logical processors,
at most 8, one fewer for a watched (background) run on a machine of 4 or more (a smaller
machine keeps its count of `0.4.x`); only a workspace's
`--admission-slots` also caps them. Before, they were capped at the root's capacity, so a desktop root of 4 units ran at
most 4 threads on any machine. The count is in the revision's provenance, so another
count gives a different revision id with the same words (L-023). Work that needs
more than the root's whole capacity fails with `RESOURCE_LIMIT` (exit 5) and fixed
remediation before any tool runs (for example `candidates` on a one-unit workspace).
Contention is `BUSY` (exit 4) with `retry_after_ms`; interactive commands keep their
two bounded retries, and `job run` (P11 PR 3) waits a bounded, jittered time
(`--admission-wait-ms`, at most 60 s) before answering `BUSY`, reporting the wait as
`admission_wait_ms`. No
order is kept between processes sharing a root (L-060).

**Strict Linux isolation (ADR 0021 section 8).** `--host-isolation strict-linux` is
accepted only when the kernel attests that the process runs in a cgroup v2 with finite
`cpu.max`, `memory.max` and `pids.max` (on its cgroup or an ancestor), on a read-only
root filesystem, with no network interface but loopback. Otherwise every command
answers `ISOLATION_UNAVAILABLE` (exit 2) with fixed remediation before any work; the
missing controls are not named in the result. The limits are the host's; VSift
reports them (`controls.resource_limits` `host_cgroup`) and never claims to enforce
them.

**Contained inputs (ADR 0021 section 9; S-01, S-02).** A worker request's source and
transcript paths are opened inside the operator's `--input-root` (`job run`, P11 PR 3): the
root is canonicalised once and held; a path must pass the request path grammar and is
opened one name at a time following no link, so a link anywhere on the path (even one
inside the root) and a file with several hard links are refused
(`path_outside_input_root`, L-062).

### P08 transcript search

```console
vsift search ses_0123456789abcdef --query "R-17" --json
vsift search ses_0123456789abcdef --query "dialog r 17" --from 0 --to 30000000 --limit 50 --json
vsift search ses_0123456789abcdef --query "invoice 4407" --revision trv_0123456789abcdef --events jsonl
```

`search <session> --query <text> [--from <us> --to <us>] [--limit 1..100] [--cursor
<token>] [--revision <trv_id>]` finds a literal query in the segments of the session's
newest transcript revision, or of the revision `--revision` names
([ADR 0018](../decisions/0018-visual-candidate-index-and-transcript-search.md)). The
query is data only, never a pattern or regular expression; a query that starts with a
hyphen is written `--query=-17`. `--from` and `--to` go together and restrict the search
to segments intersecting the half-open range; without them the whole revision is
searched. It is computed from the immutable revision on each call, never runs a
provider and writes nothing. Its items, hits, cursor and coverage are transcript text only; since `0.3.0` a first page also carries `screen_text`, the query's occurrences in on-screen text that `ocr` has read (see "0.3.0 on-screen text").

**Matching.** Query and segment text are normalised the same way: lowercase; a comma
thousands separator is removed (`2,048` is `2048`); a hyphen between letters or digits
joins them (`E-409` is `e409`); a colon between digits separates numbers (`10:32` is
`10 32`); a decimal compares by value (`125.00` is `125`); `zero` to `twenty` and the
tens are digits; any other punctuation separates words. There is no Unicode
normalisation or accent folding. Search reads `text`, never `display_text`: a hidden
character (see "Display text" above) is not a letter or digit, so it separates words
like punctuation (a U+202E written before `DELIAF` does not stop `DELIAF` from being
found). A query stays literal: one
written in notation, such as `<U+202E>`, is the words `u` and `202e` and never
matches a hidden character. A segment matches as a `phrase` when the query words
joined without spaces equal consecutive segment words joined without spaces (`AB 731`
finds `AB-731`, `dialog r 17` finds `Dialog R-17`; as a phrase `407` never finds `4407`), or by
`all_terms` when every query word is one of its words. **Since `0.4.0`** a segment that matches
neither matches as `part` when one of them would hold once every hyphen-joined word is also read as
its parts, the words on either side of each joining hyphen: `zx` and `5` find `ZX-5`, `409` finds
`E-409`, `deploy eu` finds `deploy-eu-west`. A part is a whole hyphen-delimited piece, so `407` still
never finds `4407` as a part, and a run written without a hyphen (`ZX5`) has no parts (ADR 0018's
note of 2026-12-03). A phrase that continues into the next segment is not found.

**Part of a word (changed behaviour; ADR 0018's note of 2026-12-15).** A segment that matches in
none of those tiers is then searched for part of a word, in three more tiers. They compare the words
**as written**: lowercased, with joining hyphens and thousands commas removed, but before a number word
becomes its digits or a decimal is trimmed, so `ten` finds `tenant` and `twel` finds `twelve`. Every
query word must be found in the segment, in any order, and the hit takes the tier of the query word
found worst: `word_start` when each is a whole word or part, or begins a word or a hyphen part
(`inves` finds `investigation`, `gate` finds `API-Gateway`, `zx` finds `ZX5`); `inside_word` when each
lies at least inside a word (`gation` finds `investigation`, `409` finds `E409`, `ai` finds `email`);
`inside_number` when one only begins or ends strictly inside a run of digits (`407` finds `4407`,
`127` finds `127.50`, `e40` finds `E409`), where a run of digits holds the decimal point between two
digits and ends at a joining hyphen. A query word of one character is matched only as a whole word
or part, never inside a word. Two query words may lie in one text word (`inves tig` finds
`investigation`), as `all_terms` already allows. Within a tier there is no scoring. **A query that found
nothing before may now return hits, and a query that found hits may return more, after them.** A
`word_start`, `inside_word` or `inside_number` hit is not the word typed: read `match`, and quote the
segment's own word.

Hits are ranked `phrase`, then `all_terms`, then `part`, then `word_start`, `inside_word` and
`inside_number`, then by segment start, so in a ranked answer every whole-word hit comes before any
part-word hit and **an exact-only reader stops at the first hit whose `match` is a part-word tier**.
There is no flag for whole words only. `search --since` returns hits in start order, not rank
order (ADR 0033), so a part-word hit can come before a whole-word one there, and a page can hold
part-word hits only: a reader that wants whole words keeps the hits whose `match` is `phrase`,
`all_terms` or `part`. A query
is at most 256 bytes and 1 to 16 words; an empty query, a longer one, more words or a
control character (tab and newline included) is `INVALID_ARGUMENT` with one fixed
remediation `The search query was rejected (<reason>). ...`, where `<reason>` is `empty`,
`too_long`, `too_many_terms` or `control_character`; the query is never repeated.

**Result.** `data` ([`search-data.schema.json`](../../schemas/v1/search-data.schema.json),
example [`search.json`](../../schemas/v1/examples/search.json)) holds `session_id`, the
searched `revision` summary, `query.terms` (the normalised words), `range` (null for
the whole revision), `items`, `hits`, `next_cursor` and `transcript_coverage`. `items`
are the matching segments as published transcript evidence records, exactly as
`transcript get` returns them, in rank order; `hits` lists each item's `segment_id`
and `match` (`phrase`, `all_terms`, since `0.4.0` `part`, and since ADR 0018's note of
2026-12-15 `word_start`, `inside_word` or `inside_number`) in the same order. 20 hits per
page by default, 1 to 100 with `--limit`. **`match` may gain values within v1** (the maintainer's
decision of 3 Dec 2026, beside D3 below; `part` is the first, in `0.4.0`, here and in `ocr search`,
`search`'s `screen_text` member and `bundle search`): a reader must not treat it as a closed list, and
treats an unknown value as a match it does not rank.

**Coverage.** A search can only find words a transcript holds, so every result says
what it could not see. `transcript_coverage` holds the `basis` (`supplied_transcript`:
a supplied file, taken to cover the whole video but not verified complete; `local_asr`:
what local recognition examined; `mixed`: local recognition spliced into supplied
text), `scope: "transcript_text"`, the `searched_range` (the request clipped to the
video, null when wholly outside it), and `transcribed_ranges`, `untranscribed_ranges`
and `no_speech_ranges` (transcribed parts where recognition found no audible signal, no
audio or, since `0.2.0-rc.3`, less than 100 ms of audio), each merged, in start order and at most 100 long (`ranges_truncated` says
when one was cut). The envelope `coverage` member, frozen since v1 was published, is
filled by `search`: `truncated` is true exactly when part of the searched range has no
transcript, `gaps` lists those parts as `"<from_us>-<to_us>"` (merged, at most 100)
and `reasons` holds distinct identifiers (`untranscribed_range`, plus
`gap_list_truncated` beyond 100 gaps). Such a result has status `partial`, the fixed
warning `Part of the searched range has no transcript, so words said there cannot be
found; ...`, and exits 0 like any supported partial result. Since `0.2.3` (#384), when a gap overlaps a stretch the revision
lists in `local_asr.unplaced_ranges` the warning is instead the fixed prose "Part of the searched range has no transcript, so
words said there cannot be found; coverage lists the gaps. Some of them are stretches where the recogniser wrote words VSift
could not place in time, or words dropped with a suspected loop when the audio was decoded again (the revision's
local_asr.unplaced_ranges); each is an upper bound, because the words took only part of
it. Transcribing just that range again (transcript retranscribe with --from and --to) cuts the audio at other points and may
fill it, but it may give the same stretch back; a transcript file you already have is the sure way: open the video with ingest
--transcript."; a search whose gaps are all of other causes keeps the earlier text word for word. A complete search has
`coverage: {"truncated": false, "gaps": [], "reasons": []}`. Since `0.2.1` (#359) a stretch
that the revision lists in `local_asr.unplaced_ranges` (words the recogniser wrote that no
segment holds, above) is in `untranscribed_ranges` and not in `transcribed_ranges`, unless a
segment of the revision, or a window the run found silent, covers it: the window the run
transcribed does not. Since `0.2.1` `transcript get` states the same `transcript_coverage`
for its range, by the same function, and is `partial` over the same gaps (above, "Coverage
(`transcript_coverage`...)"); it keeps `coverage: null` when the range is complete. **Since
`0.4.0` (#678, amended 2026-12-05) a search is also `partial` over a stretch of suspected
repetition** (above, "A stretch of suspected repetition"): its coverage then lists
`repetition_suspected_ranges`, its envelope `coverage` has the reason `repetition_suspected`
(after any gap's reasons; `truncated` and `gaps` are unchanged), its warnings end with the
same fixed warning as a read's, and each hit inside it carries `repetition_suspected: true`.
**A search follows its coverage, not its hits:** a search whose range holds such a stretch is
`partial` even when no hit lies in it, exactly as for a gap. That is the rule, not a fault.

**Paging.** Pass `next_cursor` back with the same session, query (any spelling that
normalises to the same words), range and revision. It is bound to the revision, the
normalised query and range, the rank position of the page's last hit (`<tier>-<ordinal>`, tier `1` to
`6`) and the session expiry when it was issued; any other use is `INVALID_ARGUMENT`. Pages never
repeat or skip a hit. **Since ADR 0018's note of 2026-12-15** a query whose written words differ from
its normalised ones (it holds a number word, such as `ten`, or a decimal with trailing zeros, such as
`125.00`) is bound to its written words too, because `ten` finds `tenant` and `10` does not: such a
query no longer shares cursors with its digits, and a cursor issued for it by an earlier release is
refused with the cursor's `INVALID_ARGUMENT`. Run the search again without `--cursor`. Every other
query keeps its cursors across the upgrade.

**Evidence stream.** `search --events jsonl` writes one evidence event per hit, in rank
order, whose `record_type` is `transcript_segment` and whose record and key are exactly
those `transcript get` streams, so an indexer upserts records it may already hold, then
one terminal event whose data
([`search-stream-data.schema.json`](../../schemas/v1/search-stream-data.schema.json),
example [`search.events.jsonl`](../../schemas/v1/examples/search.events.jsonl)) is the
page without its items: `hits`, `record_count`, `transcript_coverage`, the cursor and
the rest, with the same `status` and envelope `coverage` as `--json`. Stream rules are
those of `transcript get` (above). The F10 example (records shortened with `...`):

```json
{"schema_version":"1","event":"evidence","sequence":0,"command":"search","operation_id":null,"record_type":"transcript_segment","key":"tsg_f9644c630cd9023d38e2eb89741c9b7e","record":{"segment_id":"tsg_f9644c630cd9023d38e2eb89741c9b7e","start_us":5000000,"end_us":9000000,"text":"Dialog R-17 is displayed now.",...}}
{"schema_version":"1","event":"terminal","sequence":1,"command":"search","operation_id":null,"result":{"schema_version":"1","command":"search","operation_id":null,"status":"complete","data":{"hits":[{"match":"phrase","segment_id":"tsg_f9644c630cd9023d38e2eb89741c9b7e"}],"next_cursor":null,"query":{"terms":["r17"]},"range":null,"record_count":1,"revision":{...},"session_id":"ses_0123456789abcdef0123456789abcdef","transcript_coverage":{"basis":"supplied_transcript","scope":"transcript_text",...}},"warnings":[],"error":null,"coverage":{"truncated":false,"gaps":[],"reasons":[]},"lifecycle":{"mode":"ephemeral","expires_at":"2026-09-25T00:00:00Z"}}}
```

**Failures** use existing codes: `INVALID_ARGUMENT` for a rejected query, an empty
range, a rejected cursor, a `--revision` the session does not hold (the remediation
naming where revision identities come from), a session without a transcript (the
remediation naming `ingest --transcript` and `transcript retranscribe`) and a closed or
expired session; `--limit 0`, `--limit 101`, a lone `--from` or `--to` and a malformed
`--revision` are parse errors. A stored record that fails verification is
`INTEGRITY_FAILURE` or `UNSUPPORTED_SCHEMA`, as for every read.

### 0.3.0 `bundle search`: one question over kept recordings

```console
vsift bundle search ./kept-calls --query "refund limit" --json
vsift bundle search ./kept/call-1 ./kept/call-2 --query "E-409" --limit 50 --json
```

`bundle search <path>... --query <text> [--limit 1..100] [--cursor <token>] [--view
full|brief]` ([ADR 0035](../decisions/0035-search-across-kept-sessions.md)) searches the newest
transcript and on-screen text of retained bundles. A kept recording exists only as a bundle
(`session retain`): a session in the root always expires, and nothing records where a bundle
went. So the command reads the bundles named on its command line and **never opens the session
root**, which means a disposable session cannot be reached. It writes nothing, runs no tool and
keeps no index: each call reads what it needs and deleting a bundle removes it from search.
`--events jsonl` carries only the terminal event, as for `ocr search`.

**Paths.** Each `<path>` (at most 64) is a bundle, a folder holding a `bundle.json`, or a folder of
bundles, read one level down. A link is never followed. Finding the bundles reads no manifest: at
most 4,096 entries are looked at across the call, and more is refused, because which entries a
listing gives first is the filesystem's choice. The bundles are ordered by folder name and, for
two folders of one name, by their whole path, so the order of the paths changes nothing and the
same folder named twice counts once. A path with no bundle fails the call with
`INVALID_ARGUMENT`: a wrong folder must never read as "nobody said it". Subfolders with no
`bundle.json`, as an interrupted `retain` leaves, and entries that could not be read, which may be
bundles, are counted in `bundles.skipped_entries`.

**What is read.** Each bundle passes `bundle validate`'s folder and manifest checks, including
being private to the current user, then only its newest transcript, screen-text and visual
records are read, each checked by size and SHA-256 against the manifest and decoded strictly. The
source, frames, audio and evidence records are neither read nor hashed, so a damaged frame is
`bundle validate`'s to find. A bundle that cannot be read does not fail the search: it is listed
`unavailable` with `not_private`, `integrity_failure`, `unsupported_version` or `unreadable`. A
bundle whose transcript or index alone cannot be read still gives what it can.

**Bounds.** At most 64 bundles are opened and at most 1 GiB of manifests and records is read in a
call. Bundles past the 64th are never opened. Each manifest is charged 128 KiB, and a bundle's
records are charged what its manifest declares before any is read, so which bundles fit does not
depend on how busy the machine is. A bundle left out is in `not_searched` (at most 64 named, all
counted) with `bundle_limit` or `read_budget`. To search those, name them in another call. A
Ctrl-C or `SIGTERM` is honoured between bundles and between records and ends `CANCELLED` (exit 6).

**Ranking.** Literal and deterministic, with no scoring: `phrase`, then `all_terms`, then `part`
(`0.4.0`), then `word_start`, `inside_word` and `inside_number` (ADR 0018's note of 2026-12-15), then by
bundle, then by time within the bundle, a transcript segment before on-screen text at the same
time. Matching and on-screen grouping are `search`'s and `ocr search`'s. The same bundle found
twice (the same manifest) is searched once and counted in `duplicates`; two different bundles of
one session or source are both searched, because they can hold different revisions.

**Result.** `data` ([`bundle-search-data.schema.json`](../../schemas/v1/bundle-search-data.schema.json),
example [`bundle-search.json`](../../schemas/v1/examples/bundle-search.json)) holds `query`, `hits`,
`total_hits`, `total_hits_by_match` (see below), `next_cursor`, `bundles` (the counts), `sessions` (one entry per bundle opened, never
cut) and `not_searched`. A hit names its `kind`, `match`, `bundle`, `manifest_sha256`, `session_id`,
`source_id`, `evidence_id` and `time_us`, and carries `segment` (as `transcript get` returns it, or
its brief form with `--view brief`) or `line` (as `ocr search` returns it). `bundle` is the folder's
own name, sanitised and cut to 128 bytes; no absolute path is ever returned. A `sessions` entry gives
the recording's `hits`, its `transcript` (`complete`, `partial`, `none` or `unavailable`, with the
revision, basis, and how many ranges and how many microseconds have no transcript: a summary,
because 64 sets of range lists would not fit a result) and its `screen_text` (as `search`'s member:
`not_run`, `partial`, `complete` or `unavailable`, with the index and the coverage block). No hit
carries `clock_time`: bundles hold no time anchors yet (known limit L-210).

**A hit is a lead, not a citation.** The session that made its ids is gone, so `handoff check
--session` cannot resolve them, even in a new session of the same video and transcript, because a
revision's identity is derived from its session; and no frame is at hand. To look at a moment or cite it, open the
source with `ingest` (the bundle's `source.media`, or the original, whose SHA-256 the `source_id`
names) and cite from that new session. `vsift <video>` closes its session when it ends and leaves no
bundle, so a recording processed that way is not found here unless it was retained separately.

**Status.** As for `search`, on-screen text never changes the status or the envelope coverage,
because a bundle cannot run `ocr` and a bundle retained without it would stay `partial` for ever. The
status is `partial`, with a fixed warning, only for a transcript gap or a bundle not searched.
`coverage.gaps` is empty and `coverage.reasons` holds `no_transcript`, `untranscribed_range`,
`bundle_unavailable`, `bundle_limit` and `read_budget`. On-screen gaps are in each `sessions` entry,
counted in `bundles.screen_text_incomplete` and stated by the human view on every result that has
any: on-screen text was not read in full for 2 of 3 recordings, so a missing hit there means nothing. A
`not_private` bundle adds a second fixed warning saying what to do, and a bundle with frames read quickly (`ocr --reading quick`) one that says a small change on screen may not be found. `lifecycle` is `retained`.

**Paging.** 20 hits by default, 1 to 100 with `--limit`. `total_hits` is exact on every page, because
every page reads every bundle, and so is `total_hits_by_match`. A page ends early when its hits pass 768 KiB, so a page of very long
text fits a host's 1 MiB result; what gives way is the size of the page, never a hit, and
`next_cursor` goes on from the last hit shown. **So a page can hold fewer hits than `--limit` with more
to come: follow `next_cursor`, and never count hits.** A cursor is bound to the manifests of the bundles
searched, in order, and the normalised query (with its written words when they differ, as for
`search`), and lasts 24 hours. A bundle added, removed, renamed
or retained again rejects it with `INVALID_ARGUMENT`. Pages never repeat or skip a hit.

**Failures** use existing codes: `INVALID_ARGUMENT` for a rejected query, a path with no bundle, more
than 64 paths, more than 4,096 entries or a rejected cursor, each with a fixed remediation; `--limit 0`,
`--limit 101` and no path are parse errors.

### Speaker labels (`0.3.0`, ADR 0031)

```console
vsift transcript speakers ses_0123456789abcdef --json
vsift transcript speakers ses_0123456789abcdef --speakers 2 --json
vsift transcript speakers ses_0123456789abcdef --from 0 --to 3600000000 --json
vsift transcript name-speaker ses_0123456789abcdef --label S2 --name "Alice Example" --json
vsift transcript name-speaker ses_0123456789abcdef --label S2 --clear --json
vsift search ses_0123456789abcdef --query "export" --speaker S2 --json
```

`transcript speakers <session> [--revision trv_...] [--from <us> --to <us>] [--speakers <1..16>]
[--diarizer <path>] [--segmentation-model <path>] [--embedding-model <path>]` labels the segments of a
transcript revision (the newest by default) by voice. The external engine (sherpa-onnx's
`sherpa-onnx-offline-speaker-diarization` with the pyannote segmentation 3.0 and NeMo TitaNet small
models) hears the session's committed audio, which VSift decodes into a 16 kHz mono WAV in the
operation's private work folder; the engine never sees the source file, and the WAV is removed when
the run ends. A given `--speakers` count is passed to the engine as given; without it the engine counts
with its reviewed distance threshold (0.9). A given count is not a guarantee: the engine can still keep fewer
voices apart (on RM11, told three, it kept two). Then the `speakers` block carries `count_shortfall`
(`requested_speaker_count`, `found_speaker_count`, a `warning` that voices may be merged, and a `remediation`
pointing at the automatic count); the member is absent otherwise, so an answer without a shortfall is unchanged
([L-207](../planning/known-limits.md#l-207)). One diarization hears at most two hours (the duration cap;
a longer source is labelled a part at a time with `--from` and `--to`, and labels of different parts are
not linked). The engine's turns become a new immutable **speaker record** (`spk_...`) of the session;
its labels are derived from the turns and the revision whenever it is read.

**What a label is.** `S1`, `S2` and so on group segments the engine heard in one voice, numbered by when
each voice is first heard. A label is provisional ("S2, by voice"): it is not who the person is, two
similar voices can share one label (L-207), and a segment in which two people speak is not split. The
precision is the segment: a segment gets the label that holds at least 70% of the speech the engine
heard inside it, when that speech covers at least half of the segment (`speaker-labels-v1`); otherwise it
has **no confident speaker** (`little_speech` or `mixed`). Every answer that shows labels carries this in
`speakers.statement`.

**Names.** `transcript name-speaker` records the user's verified name for a label of the revision's
newest speaker record, or clears it with `--clear`, as the next speaker record of the same turns, so an
earlier answer stays as it was. A name is the user's statement, kept as given (1 to 128 bytes, no control
character) and shown as `Alice Example (S2, named by the user)`; VSift never infers a name from a voice
or from text on the screen. The skill runs it only on the user's explicit instruction.

**Where labels appear.** `transcript get` and `search` (full and brief views) carry, when the revision
has a speaker record, a `speakers` block (record, labels with their verified names, engine and model
digests, the count asked for, the diarized range and the coverage) and a `speaker_label` on each item
(the label or `null`, how it reads, the verified name and the shares). Both are absent when the revision
has none, so an answer without speaker labels is exactly what it was. They are distinct from a segment's
`speaker`, which is a voice tag of a supplied WebVTT file. `search --speaker <label or verified name>`
searches only the segments with that label; its cursor names the record and the label, and a segment
with no confident speaker is never found by it (`query.speaker` echoes the filter). With `--events jsonl`
each evidence record carries its `speaker_label` and the terminal data the `speakers` block.

**Coverage.** The block's `coverage` counts and lists the segments with a label, with no confident
speaker, and outside the diarized range. When any segment has no label, `transcript speakers` and
`transcript name-speaker` answer `partial` with a fixed warning, and `transcript get` and `search` add
the same warning to their own status.

**Transcripts that are not sealed** (ADR 0033; [ADR 0031](../decisions/0031-speaker-labels.md) note of
2026-11-18). Labels belong to the revision they were made on. `transcript speakers` refuses a revision that
is still **open** (its transcription is publishing it): labels made over a growing transcript would be stale
as it grows. The refusal comes before any tool is looked for, is `BUSY` with the session and the publishing
job in `affected_ids`, and its remediation's command is that job's `job status`; nothing is committed. A job
that ended without sealing its revision answers `BUSY` with `job cancel` instead, as every write does
([`transcript-speakers.revision-open.json`](../../schemas/v1/examples/transcript-speakers.revision-open.json)):

```json
{
  "command": "transcript.speakers",
  "status": "failed",
  "error": {
    "code": "BUSY",
    "retryable": true,
    "retry_after_ms": null,
    "affected_ids": ["ses_0123456789abcdef0123456789abcdef", "job_0123456789abcdef0123456789abcdef"],
    "remediation": [
      {
        "summary": "This session's transcript is still growing: a transcription of it (the job in affected_ids) is publishing it, and labels made now would not cover what it has yet to publish. Nothing was committed. Run the suggested job status command, and when it reports the job ended and the transcript sealed, run the same command again.",
        "required_authority": "none",
        "command": { "executable": "vsift", "arguments": ["job", "status", "job_0123456789abcdef0123456789abcdef"] }
      }
    ]
  }
}
```

A **stopped** revision (its transcription was cancelled or could not finish) is labelled: the record covers
the segments the revision holds and no other time, `speakers.revision_state` is `stopped`, and every answer
that shows those labels carries the fixed warning that they cover only the segments it holds (the terminal
output says the same). A **sealed** revision is labelled as before (`revision_state` `sealed`). `transcript
get` and `search` show a speaker record only on the revision it labels: a newer revision of the session,
open or sealed, starts without labels. `vsift <video>` (`watch`) never runs `transcript speakers`; labels
stay opt-in.

**Privacy.** The engine computes its voice embeddings in its own process memory and returns times and
cluster numbers only. A speaker record holds turns, labels and the user's names, never audio or any
voice-derived vector, under the session's lifetime and retention: disposable by default, kept only in a
bundle the user makes. There is no cross-session voice database.

Schemas: `speakers.schema.json` (the block, the per-segment label, the result data) and
`transcript-speakers-data.schema.json`; the bundle's `speaker_record` artifacts are decoded strictly by
`bundle validate` (identity, bounds, values). Examples: `transcript-speakers.json`,
`transcript-get.speakers.json`, `search.speakers.json`, `transcript-speakers.revision-open.json`.

**Rolling back.** A release before `0.3.0` does not know the `speaker_record` kind and reads a session that holds one
as damaged (`INTEGRITY_FAILURE`): every command on that session fails, and `bundle validate` refuses a bundle made
from it. A session that never ran `transcript speakers` is unchanged. Use the newer version, or discard the session
([L-218](../planning/known-limits.md#l-218), an accepted residual).

**Failures.** `MISSING_CAPABILITY` when the engine or a model is neither given nor installed (the
remediation names `setup install` and the three options; transcripts and search work without them) or
the engine fails, answers in another format, places a turn outside the audio it heard further than the reviewed
build can, or changes during the run. From `0.4.0` each of these carries a fixed remediation: the install
advice when the engine or a model is missing or cannot be identified; when it ran but broke its own output rules (it
failed, answered in another format, or placed a turn too far outside), advice that begins "Nothing is missing", then
says to run `setup check`, install the reviewed engine and models if the check names them, and otherwise label a
shorter part to find where it fails; and,
when the engine or a model changed during the run, advice to run the command again after the update. The code
stays `MISSING_CAPABILITY`, as a published code does (Q1 of 2026-12-03). A turn whose edge lies outside the range by at most 33 ms is
not a failure: the reviewed sherpa-onnx v1.13.8 times a voice still speaking at the end of the audio up to half its
segmentation model's 991-sample receptive field (31 ms) past it, so such a turn is trimmed to the range. `0.3.0`
forgave only 10 ms and refused every range whose speech ran to its end. A 30 s window of the range in which the stream
decodes no audio is heard as silence and the run goes on (its segments are counted under `no_confident_speaker`);
any other decode failure fails the run. Transcription follows the same rule: such a window is a gap, and any other
decode failure fails the run. `RESOURCE_LIMIT` for a range longer than the cap (the
remediation names `--from` and `--to`), more turns or speakers than reviewed, or an engine that ended
abnormally; `INVALID_ARGUMENT` for a bad range, count, label or name, a revision without a transcript or
the requested revision, a label the record does not have, and `name-speaker` or `search --speaker` on a
revision without speaker labels (the remediation names `transcript speakers`); `INVALID_SOURCE` for a
source with no decodable audio; `BUSY` for an open revision (above); `DEADLINE_EXCEEDED`, `CANCELLED` and `BUSY` as for a transcription;
`INTEGRITY_FAILURE` when the source copy changed during the run. Nothing is committed on a failure.

### P08 visual candidates

```console
vsift candidates ses_0123456789abcdef --from 0 --to 12000000 --json
vsift candidates ses_0123456789abcdef --from 0 --to 1800000000 --limit 100 --json
vsift candidates ses_0123456789abcdef --from 60000000 --to 120000000 --events jsonl
```

`candidates <session> --from <us> --to <us> [--limit 1..100] [--cursor <token>]` pages
the visual candidates of the session's video whose representative time lies in the
half-open range, 20 per page by default
([ADR 0018](../decisions/0018-visual-candidate-index-and-transcript-search.md),
decisions 9-14). A candidate is a moment at which the screen changed, or a periodic
sample of a screen that did not, proposed so an agent need not look at every frame; it
is a shortlist, not evidence, and never an image (P09 `frame get` extracts the frame).
A range that runs past the end of the video is clipped to it; one that starts at or
after the end is `INVALID_ARGUMENT`.

**Analysis inside the call.** The video is cut into fixed 60 s windows. A call first
analyses the missing windows of its range in ascending order, at most 30 (30 minutes of
video) per call, then commits them as a new revision of the session's visual index;
the remaining windows are reported as `not_analyzed` and the next call for the range
continues them. Analysis decodes actual frames at most twice a second as 128x72 grey
samples that are never kept, runs the automatic FFmpeg/FFprobe preflight first (now
including a `visual_sampling` check), and verifies the session's source copy before
committing. A range whose windows are all analysed, and every call with `--cursor`, is a
warm read: no tool is needed or run and nothing is written. On Windows 11 with FFmpeg
9.0, analysis ran at 29 media seconds per second on 1440x900 20 fps video and 67 on
640x360 10 fps video; a warm page took about 150 ms through the binary on a 30-minute
session, and about 100 ms in the engine on the largest index a session can hold
([recall record](../planning/p08-candidate-recall.md)).

**Result.** `data` ([`candidates-data.schema.json`](../../schemas/v1/candidates-data.schema.json),
example [`candidates.json`](../../schemas/v1/examples/candidates.json)) holds
`session_id`, the requested `range`, `index` (the revision `index_id`, its `number`,
`profile` `r0-visual-v1`, the video's `duration_us` and the fixed `window_us`,
`sample_interval_us` and `coverage_interval_us`), `coverage`, `items` and
`next_cursor`. Each item is a published `visual_candidate` evidence record
([`visual-candidate.schema.json`](../../schemas/v1/visual-candidate.schema.json)):
`candidate_id`, `source_id`, `source_segment_id`, `stream_index`, its 60 s `window`,
`representative_us` (the actual decoded frame's time), the `span` of time it stands
for, `change_window` (the change happened after `from_us` and at or before `to_us`; null
for a first frame or periodic coverage), `reasons` (`first_frame`, `visual_change`,
`motion_start`, `settled_after_motion`, `periodic_coverage`), `stability` (`settled`,
`transient`, `in_motion`, `open_at_window_end`), `change` (`changed_blocks`,
`max_block_delta`: uncalibrated integers for ordering only, never a confidence),
`visual_hash` (a screen that reappears later is a separate candidate with the same
hash), `sample_count`, `displayed_dimensions` and `analysis`. Every 10 s of analysed
video with a decoded frame has a candidate.

**Leaving out periodic candidates (`--omit`, since `0.2.2`, #367).** `candidates ... --omit
periodic` leaves out of the pages the candidates whose only reason is `periodic_coverage` (the
screen did not change in their 10 s cell, so each repeats a screen listed before it); `--omit none`
is the default and every release's answer, byte for byte. On a generated 21-minute walkthrough
92 of 140 candidates were periodic, and the option took the characters of the skill's
shortlist from 38,349 to 18,324 with every distinct screen still listed
([measurement](../planning/candidates-long-recording-0.2.2.md)). **Never silent:** an answer
asked to leave something out has `data.omitted`, `{"reason": "periodic_coverage", "count": <n>}`,
where `count` is how many analysed candidates of the whole requested range were left out, the
same on every page of the range, and present with `0` too; without the option the member is
absent. The left-out candidates were analysed and stay in the index: they are not a gap, and the
coverage, status, warning and envelope are the answer without the option's. **The cursor is bound
to the choice:** a page's `next_cursor` continues only pages with the same `--omit`; given with the
other choice it is `INVALID_ARGUMENT`, like a cursor of another range, because the two sequences
differ (a cursor of an answer without the option, from any release, still continues answers without
it). The option changes nothing that is analysed or stored; it works with `--view brief` and with
`--events jsonl` (the stream leaves the same records out, and its terminal data carries `omitted`).
An older binary refuses `--omit` as an unknown option. Example
[`candidates.omit-periodic.json`](../../schemas/v1/examples/candidates.omit-periodic.json) and its
brief view [`candidates.omit-periodic.brief.json`](../../schemas/v1/examples/candidates.omit-periodic.brief.json).

**Coverage.** `coverage.searched_range` is the range clipped to the video;
`coverage.analyzed` lists the analysed parts (merged); `coverage.gaps` lists every gap
with its `reason` and `dropped_candidates`: `not_analyzed` (call again),
`deadline_exceeded` (the window this call timed out on; call again), `undecodable` (the
media tools could not decode it; not retried), `no_decoded_frame` (a 10 s cell with no
frame) and `candidate_budget_exhausted` (a window that changed more often than its 32
candidates, with the number dropped); `ranges_truncated` says a list was cut at 100.
The envelope `coverage` is `truncated` exactly when there is a gap, `gaps` lists them
merged as `"<from_us>-<to_us>"` (at most 100) and `reasons` the distinct gap reasons (and
`gap_list_truncated`). Such a result has status `partial`, the fixed warning `Part of
the requested range has no visual candidates because it is not analysed yet or could
not be analysed; ...`, and exits 0
([`candidates.partial.json`](../../schemas/v1/examples/candidates.partial.json)).

**Paging.** Pass `next_cursor` back with the same session and range. It is bound to the
source, stream, profile and range, the state of every window the range touches, the
page's last candidate and the session expiry when it was issued. Analysing windows
outside the range leaves it valid; once a later call analyses a window inside the
range, or for any other session or range, after expiry or when forged, it is
`INVALID_ARGUMENT` rather than a silent restart. Pages never repeat or skip a
candidate; the page size may change between pages.

**Evidence stream.** `candidates --events jsonl` writes one evidence event per candidate,
in time order, with `record_type` `visual_candidate` and key `candidate_id`, then one
terminal event whose data
([`candidates-stream-data.schema.json`](../../schemas/v1/candidates-stream-data.schema.json),
example [`candidates.events.jsonl`](../../schemas/v1/examples/candidates.events.jsonl))
is the page without its items plus `record_count`, with the same `status` and envelope
`coverage` as `--json`. Stream rules are those of `transcript get` (above).

**Storage.** Each call that analyses anything commits one `visual_index_record`
artifact (strict versioned JSON, at most 8 MiB, at most 64 per session; the shape is
[`bundle-visual-index-record.schema.json`](../../schemas/v1/bundle-visual-index-record.schema.json)).
It is removed with the session and carried by `session retain`; `bundle validate`
re-checks every record's windows, spans, change rule, coverage and identities.

**Failures** use existing codes: `INVALID_ARGUMENT` for an empty or reversed range, a
range starting at or after the video's end, a rejected cursor, a cursor for a session
with no visual candidates yet (remediation: run without `--cursor` first), a video with
no video stream (remediation naming `transcript get` and `search`) and a closed or
expired session; `--limit 0`, `--limit 101` and a missing `--from` or `--to` are parse
errors. `INVALID_SOURCE` when no video stream can be decoded or the probe rejects the
copy. `MISSING_CAPABILITY` when FFmpeg or FFprobe is missing (only when windows must be
analysed; the remediation says Whisper is not needed), the preflight fails or FFmpeg
cannot run on a window. `DEADLINE_EXCEEDED`, `BUSY` or `CANCELLED` only when the call
analysed nothing and nothing of the range was analysed before; otherwise the result is
`partial`. **Since `0.2.1` that `BUSY` carries a remediation and `retry_after_ms` 2000**,
the same answer as the evidence commands' (see "P09 frames", below). `RESOURCE_LIMIT`
for a record over 8 MiB or a 65th index record. `INTEGRITY_FAILURE` or
`UNSUPPORTED_SCHEMA` for a stored record that fails verification or a source copy that
changed during the call.

### 0.3.0 on-screen text (`ocr`)

```console
vsift setup configure ocr-runner --executable /opt/vsift-ocr/vsift-ocr-runner
vsift ocr ses_0123456789abcdef --json
vsift ocr ses_0123456789abcdef --from 0 --to 600000000 --period-us 5000000 --max-frames 100 --json
vsift search ses_0123456789abcdef --query "invoice 4407" --json
```

`ocr <session> [--from <us> --to <us>] [--reading complete|quick] [--period-us 1000000..600000000] [--max-frames 1..200]
[--runner <path>] [--threads 1..8]` reads the text shown on the session's video with the
optional OCR runner and commits what it read to the session's screen-text index
([ADR 0030](../decisions/0030-on-screen-text.md)). It is opt-in: nothing else runs it, and
nothing else needs the runner. `ocr search` then pages the text, with or without a transcript, and
`search`'s first page shows it beside the transcript (below).

**What is read.** The plan of a range is the representative frame of every visual candidate in
it (as `candidates` lists them; the call analyses missing windows first, exactly as
`candidates` does, at most 30 minutes of video) and one frame every `--period-us` from the
period's first multiple at or after the range's start: 10 s by default, 1 s to 10 min. The
candidates catch the moments the screen changed; the period catches text that changes inside a
screen that looks the same to the candidate rule, such as a counter or a clock. Text that appears
and goes between two planned frames is not read. Without `--from` and `--to` the whole video is
the range. Each planned read is resolved to the first displayed frame at or after its time, within
the evidence commands' tolerance (a candidate's read exactly to its representative frame); reads
that resolve to the same frame share one reading, and a read that resolves to no decodable
frame is `unresolved`. The frame is extracted to the session's private work folder as PNG and
handed to the runner; no pixels are kept.

**Bounded and resumable.** A call reads at most `--max-frames` frames (default 40) of the plan's
pending reads, in time order, within 300 s, then commits them as one new revision of the index and
stops: every media and runner process of the call is given at most the time the call has left, so
the bound holds however late a batch starts. Running `ocr` again for the same range continues:
reads the index has attempted are never read again by the same engine build, except that a complete call reads again the
frames that were read quickly (see "The quick reading" below). The budget is first
clipped to the room the session's index has left (4,096 frames; 200,000 lines, counted as 256 a
frame): a call that fills it stops as `index_full`, and a call with no room, or on a session that
already holds 64 index revisions, reads nothing and fails with `RESOURCE_LIMIT` before the runner
reads a frame. A session's index so holds at most 64 calls' frames (L-202). `--threads` is the runner's inference threads,
taken from the session root's admission capacity like a transcription's, a batch of frames at a time.
**The default** is 2, or the root's whole capacity when that is smaller (since `0.4.0`; before, a root of 1 unit
refused every call that named no threads with `RESOURCE_LIMIT`). On a desktop root of 4 units a `frame get`, crop or
clip runs beside a default reading. **More threads are not always faster:** `--threads 4` read 21 to 24% faster on
a six-core machine, but 3 and 4 threads were up to 19% slower than 2 on machines with 2 physical cores and 4 hardware
threads, a shape many laptops have. Try it on the machine at hand. The count is not part of the engine build and does
not change what is read: readings were byte-identical at 1 to 4 threads (ADR 0030, the note of 2026-12-05). `clocks` uses
the same default. **A later batch the root cannot admit** (other
calls took the room between two batches) ends the call as an engine stop: what was read is committed, the batch's
frames stay pending, and the result is `partial` with `stopped` `engine_failed`, though the runner did not fail
([L-278](../planning/known-limits.md#l-278)); running `ocr` again continues from the pending frames. Only
a first batch that is not admitted fails the call with `BUSY`.

**The runner.** `vsift-ocr-runner` is VSift's own small program, built from this repository
(`crates/vsift-ocr-runner`), that runs PP-OCRv5 mobile detection and the Latin-script recognizer
on Microsoft's ONNX Runtime; it is never linked into `vsift`. The call uses `--runner` if given,
else the runner `setup configure ocr-runner --executable <path>` recorded (in a file of its own,
so older releases' configuration is untouched), else `vsift-ocr-runner` on the filtered `PATH`.
It is run as an external tool with a closed argument list, an empty environment, its own folder as
its directory (the frames are handed over by absolute path in the session's private work folder)
and no shell, first as `describe` (its version, the ONNX Runtime version and that library's
SHA-256, and its two models' SHA-256) and then as `read` on at most eight images at a time; its
answer is bounded JSON Lines (at most 4 MiB) that VSift checks strictly. The engine build is the
runner's digest and version, the runtime's version and the two model digests. **Every `read`
proves its build:** VSift hashes the executable again first, and the runner's first record names
the runtime and models it hashed itself before loading them; a batch by any other build (a runner
folder updated during the call) is refused, its frames stay pending, and when nothing was read the
call fails with `INTEGRITY_FAILURE`. **A different build starts a new index**: text read by two
builds is never mixed, and `search` reads the newest index only.
Only Latin script is read (`ppocrv5-latin-v1`); other scripts are later work.

**Result.** `data` ([`screen-text-data.schema.json`](../../schemas/v1/screen-text-data.schema.json),
examples [`ocr.json`](../../schemas/v1/examples/ocr.json) and
[`ocr.partial.json`](../../schemas/v1/examples/ocr.partial.json)) holds `session_id`, the `range`
read (clipped to the video), `index` (the newest revision's `index_id`, `revision`, `engine` and
its `frames` and `lines` counts; null while nothing has been attempted), `reading` (`complete` or `quick`), `read_now` (the frames this
call attempted), `frames_reused`, `lines_recognised`, `lines_reused` and `lines_reused_similar` (see "Reused readings" and "The quick reading" below),
`stopped` (why it ended with reads pending: `frame_limit`, `deadline_exceeded`,
`cancelled`, `engine_failed`, `media_failed`, or `index_full` when the index had room for no more;
null otherwise, and also null when the only reads left pending are frames whose reused reading lost its
origin, described there), `coverage` and `candidate_gaps`.
`coverage` (scope `screen_text`) counts the range's planned reads once each (`read_quickly` is a part of `read`): `planned` = `read` +
`failed` (the runner rejected the image or failed on it; not retried by the same build) +
`unresolved` + `pending`, with `awaiting_analysis` (reads not planned yet because their visual window is not analysed: always 0 for `vsift ocr`, which analyses missing windows itself; counted by the engine's analysed-windows-only calls for ADR 0033's background `prepare` job), `period_us` and `candidates_complete` (false while a visual window
of the range can still be analysed, `not_analyzed` or `deadline_exceeded`, so its candidates are not
yet in the plan; `candidate_gaps` lists every visual gap as `candidates` reports them, the final ones,
`undecodable`, `no_decoded_frame` and `candidate_budget_exhausted`, included). **Coverage is never hidden:** the envelope `coverage` is
`truncated`, and the status `partial` with the fixed warning `Not every planned frame of the range
has been read: ...`, exactly while a read is pending or failed or the candidates are not all known;
its `gaps` are the candidate gaps that can still be filled, as `"<from_us>-<to_us>"`, and its
`reasons` name `frames_pending`, `frames_failed`, `frames_awaiting_analysis` and each of those gaps' reasons. A partial result exits 0.

**Reused readings (since `0.5.0`, story Q22).** With the OCR runner `0.2.0`, which that release installs, a line image
of the same size and bytes as one already recognised in the call keeps that reading instead of being
recognised again; the reading is the one the engine would give again. Nothing is reused from an earlier call. **Runner `0.1.0` reuses nothing:**
a managed install made by an earlier release keeps it until the plan of `setup plan --include ocr` is installed (`setup check` says so in
`managed_updates`), and with it `read_on` equals `frame` on every hit and `frames_reused` and `lines_reused` are 0. Every hit
says so: `frame` is where the line is, and `read_on`, in the same terms, is the frame its text was recognised on. The two
are equal unless the reading was reused; then `read_on` may be earlier or later in the video, because one call can read
in several rounds. `frames_reused` counts the frames read whose pixels equal the frame read just before, `lines_recognised`
the lines recognised on their own frame, and `lines_reused` those that took another frame's reading. The counts cover
this call and the lines the index keeps: a line the runner drops for its low confidence is in neither.
**A frame can be left out:** when the
frame a reused line was recognised on turns out to have given no text (its reading failed VSift's checks, or
another call recorded it as failed first), the frame that reused the line is not committed. It stays pending, is in none of
these counts nor in `read_now`, and the next `ocr` call for the range recognises it afresh. `stopped` can then be null
while `coverage.pending` is not 0; as always with pending reads, the result is `partial` and says to run `ocr` again.

**The quick reading (`--reading quick`, since `0.5.0`, story Q22).** It is asked for by name; `complete`
is the default and is unchanged. A quick call reads the same planned frames, but a line that looks unchanged since the
frame read just before keeps that line's text instead of being recognised again, within one run of at most eight images.
**Its text can be wrong:** a small change, such as one digit, can be missed. It needs OCR runner `0.2.0`. **With runner `0.1.0`, which an
earlier managed install keeps until it is updated, a quick call reads every line and saves no time:** `reading` is `quick`, `lines_reused_similar` and `read_quickly` are 0, what
it read counts as completely read, and a call that read a frame says so with the fixed warning
`This OCR runner cannot read quickly, ...`. The rest applies to runner `0.2.0`. Only a call that asks for it reads quickly:
the engine's calls for ADR 0033's background `prepare` job and `clocks` read completely.
- **It says what it did.** `reading` names the reading asked for, `lines_reused_similar` counts the lines that kept an earlier
  text, and `coverage.read_quickly` counts the planned reads, within `read`, on whose frame a line did. It also counts a frame
  whose such line was left out of the index (it had no text or a low score), because its text may be new. Every on-screen
  hit has `reuse`: null when its text was recognised on its own `frame`, `identical` when it took the exact reading of the
  line image on `read_on`, and `similar` when it only looked the same there. That is the hit's first frame alone;
  `frames_similar` says on how many of its `frames` the line only looked the same.
- **Where such a frame is counted.** In the result of a quick `ocr` and in every search it is in `read`, and in
  `read_quickly`. In the result of a complete `ocr` it is in `pending` instead, and `read_quickly` is 0.
- **A quick call that read its whole range is `complete`,** with the fixed warning `Some frames of the range were read
  quickly: ...` when there are such frames. `ocr` with `--reading complete` reads only them again and replaces what they hold;
  one that stops early leaves the rest as they were, for the next. A quick call never replaces a complete reading. If the
  runner fails on a frame that is read again, that failure is recorded, and frames that took a line from it go back to
  `pending`; a deadline, a cancellation or a runner that stops leaves the quick readings in place. The lines of a frame
  read quickly have line ids of their own, so one id never names two texts.
- **A search's on-screen state is `partial` over them.** `ocr search` is then `partial` as a whole, with the reason
  `frames_read_quickly`, and when nothing else is missing its warning is `Some frames of the searched range were read quickly: ...`.
  In `search` and `bundle search` only the state of the on-screen part (`screen_text.state`) is `partial`: their status and
  envelope coverage stay the transcript's, as for every gap in on-screen text. `bundle search` adds the fixed warning
  `Some frames of a searched bundle were read quickly: ...`, because a bundle's frames cannot be read again
  (examples [`ocr.quick.json`](../../schemas/v1/examples/ocr.quick.json) and
  [`ocr-search.quick.json`](../../schemas/v1/examples/ocr-search.quick.json)).
- **`clocks` stays complete.** It reads completely, passes over a line that kept an earlier text, and counts the frames
  read quickly as still to be read by `ocr`.
- **What it saves and loses:** 16 to 28% less recognition time on four real recordings, with under 1% of the distinct words
  lost on three of them and about 7% on a talk filmed with a moving camera ([L-318](../planning/known-limits.md#l-318)).
  The time is the runner's alone, and a line that shows out-of-date text for a moment is not counted as a lost word.

**Search.** Since `0.3.0` a `search` first page has a `screen_text` member
([`search.screen-text.json`](../../schemas/v1/examples/search.screen-text.json); the definition is
`screen-text-data.schema.json#/$defs/search_part`) in the full, brief and stream views alike. It
lists the query's occurrences in the newest screen-text index within the searched range, matched by
the transcript's rule (`phrase`, then `all_terms`, then `part`, then the part-word tiers
`word_start`, `inside_word` and `inside_number`, each by time), at most `--limit`, with `total_hits`
counting them all and `total_hits_by_match` counting them by tier. A line read on consecutive read frames with the same words in the
same place (at least half of the smaller region overlapping) is one hit: its first `frame` (stream,
time base, `pts`, `time_us`, size), `read_on` (the frame its text was recognised on, in the same terms), `reuse` (how it took that frame's reading, or null), its `region` in that frame's displayed pixels, its `text` and
`display_text`, the runner's uncalibrated `confidence`, `last_time_us` and `frames` (how long it
stayed), `frames_similar` (on how many of those it only looked the same to a quick reading), and the `candidate_ids` whose representative frame the first frame is. `state` is
`not_run` before `ocr` has read the session, `partial` while its coverage of the searched range is
not complete or part of it was read quickly, and `complete` otherwise; `coverage` is the same block as `ocr`'s. The member never
changes the search's status or envelope coverage, which stay the transcript's, and it is absent on
a page a `--cursor` continues: on-screen hits are not paged. **On-screen text never fails a
search:** an index the member cannot read is named in an `unavailable` member (`index`
`screen_text` or `visual`; `reason` `integrity_failure`, `unsupported_version` or `unreadable`,
example [`search.screen-text-unavailable.json`](../../schemas/v1/examples/search.screen-text-unavailable.json)).
An unreadable screen-text index makes the state `unavailable`, with nothing known (as for
`not_run`); an unreadable visual index leaves the hits listed but nothing planned (`partial`). An absent hit is not evidence that the
text was not on screen: only planned frames are read. On-screen text is untrusted evidence, like a
transcript: quote `display_text`, and check the frame (`frame get --at <time_us>`) before relying on
a value.

**`ocr search` (0.3.0, ADR 0030 decision 13).** `ocr search <session> --query <text> [--from <us>
--to <us>] [--limit 1..100] [--cursor <token>]` pages every occurrence of the query in the session's
screen-text index, **with or without a transcript**: a silent recording is searched like any other.
Matching, grouping and ranking are those of `search`'s `screen_text` member (phrase, then
`all_terms`, then `part`, then `word_start`, `inside_word` and `inside_number`, each by first appearance; a line held in one place over consecutive read frames is one
hit). `data` ([`ocr-search-data.schema.json`](../../schemas/v1/ocr-search-data.schema.json), examples
[`ocr-search.json`](../../schemas/v1/examples/ocr-search.json) and
[`ocr-search.not-run.json`](../../schemas/v1/examples/ocr-search.not-run.json)) holds `session_id`,
`query.terms`, `range`, `state` (`not_run`, `partial`, `complete`), `index`, `hits` (20 by default),
`total_hits` (the whole search, on every page), `total_hits_by_match`, `next_cursor` and the
screen-text `coverage` of the searched range. While the state is not `complete` the envelope `coverage` is `truncated` with reasons
`not_run`, or `frames_pending`, `frames_failed`, `frames_read_quickly`, `frames_awaiting_analysis` and `candidates_incomplete`, and the status `partial`
with the fixed warning `Not every planned frame of the searched range has been read, ...`; it exits 0.
The cursor is bound to the session, the index revision, the range and the normalised query (with its
written words when they differ, as for `search`), and the session's expiry; once `ocr` commits a new revision, or for any other search, it is `INVALID_ARGUMENT`
with the remediation `The cursor cannot continue this on-screen search: ...`. It runs no tool and
writes nothing. A rejected query, an empty range and a closed or expired session fail as for `search`.

**Storage.** Each call that attempts a frame commits one `screen_text_index_record` artifact
(strict versioned JSON, at most 48 MiB, at most 64 per session; the shape is
[`bundle-screen-text-index-record.schema.json`](../../schemas/v1/bundle-screen-text-index-record.schema.json),
examples [`bundle-screen-text-index-record.json`](../../schemas/v1/examples/bundle-screen-text-index-record.json)
and [`bundle-screen-text-index-record.reused.json`](../../schemas/v1/examples/bundle-screen-text-index-record.reused.json)).
Its record version is 2 when a line's reading was reused, which adds the line's `read_on_pts` (and `reuse`: `similar` when
the line only looked the same), and 1 otherwise; 0.4.1 and earlier read version 1 only (L-309).
It holds what was read and where, never pixels. It is removed with the session and carried by
`session retain`; `bundle validate` re-checks every record's frames, regions, bounds, identities and the frames its
reused lines name.
A release before `0.3.0` does not know the artifact kind and refuses a session or bundle that holds
one (L-203).

**Failures** commit nothing: `MISSING_CAPABILITY` when no runner is given, configured or found
(remediation `On-screen text is read by the OCR runner, vsift-ocr-runner, ...`, which says to ask
the user rather than search folders), when the runner cannot describe itself, load its runtime or
models, or answer in its protocol (remediation `The OCR runner could not read the frames: ...`), and
when FFmpeg or FFprobe is missing, as for `candidates`; `INVALID_ARGUMENT` for an empty or reversed
range, a video without a video stream and a closed or expired session, and, as parse errors, a
value of `--reading`, `--period-us`, `--max-frames` or `--threads` outside its bounds or a lone `--from` or
`--to`; `BUSY` when the admission capacity is in use; `DEADLINE_EXCEEDED` or `CANCELLED` only when
the call read nothing (otherwise the result is `partial`); `RESOURCE_LIMIT` for a 65th record, a
record over 48 MiB, an index over its bounds (4,096 frames, 256 lines a frame, 200,000 lines) or a
runner that answered beyond its bounds or ended abnormally; `INTEGRITY_FAILURE` or
`UNSUPPORTED_SCHEMA` for a stored record that fails verification or a source copy that changed
during the call.

### 0.3.0 clocks on the screen (`clocks`)

```console
vsift ocr ses_0123456789abcdef --json
vsift clocks ses_0123456789abcdef --json
vsift clocks ses_0123456789abcdef --max-frames 0 --screen-zone c1=-05:00 --json
vsift clocks ses_0123456789abcdef --max-frames 0 --accept-gap g1 --json
```

`clocks <session> [--max-frames 0..200] [--runner <path>] [--threads 1..8]
[--screen-zone <clock>=<±HH:MM>]... [--accept-gap <gap>]...` finds the clocks in the text `ocr` read
([ADR 0029](../decisions/0029-time-anchoring.md), stage 2) and says how each moves against the
video. It is opt-in and never runs `ocr`'s plan: before `ocr` has read the session it answers
`partial`, state `not_run`. **Absence is never a claim:** no clock listed speaks only for the frames
read.

**What counts as a clock.** A time on a screen is usually not the present, so text alone never makes
a clock. A line of at most 64 bytes is read by a closed grammar, with nothing repaired, and with a
score of at least 0.80, which only trims junk: the score is uncalibrated, and wrong readings have
scored as high as right ones. Accepted are `14:03`, `14:03:12`, `2:03 PM`, `2:03:12 pm`, an ISO date
and time, and a date with a month name; a dated face may state its zone with `Z`, `UTC`, `GMT` or an
offset. Refused are a line with two times, a time touching other text (`16:9`), a one-digit hour
without AM or PM, a numeric date with slashes, which is two different days, and a zone abbreviation,
which counts as no zone. Faces of one class in one place become a clock only with at least three
reads and one advance, at the video's rate. A time that never moves, a countdown and a scrolling log
are not clocks, and `refused` counts them. A seconds face with no date and no AM or PM that shows hour
`00`, or read zero during the recording, is a `counter`: it gives no anchor, no observation and no gap.

**The model.** A clock's `offset` is its reading minus the video's own time, an interval, because a
minute face holds for 60 s. Its width is `precision_us`. A call reads the frames around a clock's first
and last rollover, at most `--max-frames` (default 40) within 300 s, and commits them as one revision
of the screen-text index, so it is bounded and resumable as `ocr` is: run it again to continue.
`--max-frames 0` reads nothing and needs no runner. With reads to make and no runner the call fails
with `MISSING_CAPABILITY`, as `ocr` does.

**What it reports.** `data` ([`clocks-data.schema.json`](../../schemas/v1/clocks-data.schema.json),
examples [`clocks.json`](../../schemas/v1/examples/clocks.json) and
[`clocks.not-run.json`](../../schemas/v1/examples/clocks.not-run.json)) holds `state` (`not_run`,
`partial`, `complete`), `rules_version`, the screen-text `index`, `read_now`, `stopped`,
`reads_pending`, and:

- `clocks`: each with `clock_id` (`c1` to `c8`, stable across calls; null past eight), `kind`, `format`,
  `unit`, `reads`, `offset`, `confirmed_utc_offset`, `rate`, and the exact frames that prove each claim;
- `excursions`: reads whose offset left a clock and returned to the same interval. The cause is not
  known, so both `explanations` are offered, `misread` and `another_clock`. The reads leave the track,
  and nothing about them is a gap;
- `stopped_brackets`: rollovers whose search an excursion or a freeze ended, with `width_us`. The search
  moves to the next rollover, so one misread costs one bracket;
- `freezes`: a value held past its unit, so the screen stopped while the video ran. The video's time is
  still right;
- `jumps`: `gap` (the offset rose: time may be missing from the video, or the machine changed) and
  `backward`. A jump within its width of a whole number of quarter hours, of at least 30 minutes, is
  **another clock**, never a cut, because two presenters' taskbars differ so;
- `observations`: how a clock of unknown zone compares with an anchor that names an instant, and the UTC
  offsets it `fits`. Always `inference: true`, and **never applied**;
- `conflicts`: `instants_disagree`, `rates_differ`, `jump_not_shared` and `backward`, reported and never
  resolved. A difference in two clocks' offsets is not a conflict: clocks in different zones are simply
  two clocks;
- `time_anchor`: the session's anchors after the call.

**Only a person changes a clock time.** A detected gap changes no value, because VSift cannot tell a
cut from a change of machine: each item after it carries `clock_time.segment`, and
`time_anchor.segments` names the jump, its uncertainty and the clock that showed it.
`--accept-gap <gap>` applies it. `--screen-zone <clock>=<±HH:MM>` confirms a zone, as an offset and not
an IANA name, and the clock becomes a `screen_clock_confirmed` anchor; one of no date takes the date on
which its reading lies nearest the session's absolute anchor, so with none it is refused. Both options
take only what the user stated, never an observation or a detected gap. A statement that cannot apply
is `INVALID_ARGUMENT`, and nothing changes.

**Anchors.** A dated clock that states its zone gives `screen_timestamp` and a dated clock with no zone
`screen_clock`, whose clock times are local with `utc` null. Both, like `screen_clock_confirmed`, are
`medium`, and their `media_time_us` is where the clock was best read, with `clock_id` and `precision_us`.
The order is `operator`, `quicktime_creationdate`, `screen_clock_confirmed`, `container_creation_time`,
`screen_timestamp`, `screen_clock`, so running `clocks` changes which anchor a session's clock times
come from only when it had none. **A clock with no date gives no anchor** until it is confirmed: a
time of day cannot be written as a date and time, and a date is never borrowed silently. `consistency`
compares anchors at their own positions, through accepted gaps only, with each anchor's precision
added to the two seconds. A local time is still never compared.

**Storage.** The clocks are derived again each call from the newest index. The lifecycle record keeps
the screen's anchors, the register of clocks (`screen_clocks`, at most 8) and the gaps
(`clock_segments`, at most 32), each written only when present, so a session that never runs `clocks`
is recorded as before. A release before `0.3.0` reads a session that has them as damaged (L-044).

### Views of a read (`--view`, 0.2.1)

```console
vsift transcript get ses_0123456789abcdef --from 0 --to 120000000 --limit 50 --view brief --json
vsift search ses_0123456789abcdef --query "invoice 4407" --view brief --json
vsift candidates ses_0123456789abcdef --from 0 --to 300000000 --limit 50 --view brief --json
```

**Why.** About half of every transcript segment (and of every visual candidate) is what
every item of its revision (or index) repeats: the two SHA-256 digests, the source and
source-segment identities, the model and decoding profiles, the provider, the displayed
size. The answer already says them once, in its revision (or index) block, **except for a
segment carried into a spliced revision, which keeps the recognizer, alignment and language
of the revision that first produced it and so names that revision (`carried_from`)**. On
the committed examples a page of 50 transcript segments is about 35,500 to 57,300
characters on one line (the table below; #365: a client saved such a page, read only its first 43,000
characters and lost nine items and the page's `next_cursor`, with no error from VSift). The
brief view is the same page without the repeats.

`transcript get`, `search` and `candidates` take `--view full|brief`. **`full` is the
default and is the answer every release gave** (for `transcript get` plus its new
`transcript_coverage`, above): a request that does not name a view, or names `full`, has
the same bytes; it has no `view` member. `brief` adds `data.view: "brief"` (the only
view that names itself) and reduces each item:

| Command | A brief item holds | It leaves out | Where the left-out values are |
| --- | --- | --- | --- |
| `transcript get`, `search` | `segment_id`, `start_us`, `end_us`, `display_text` and, when the segment has one, `speaker` as `display_label` and `origin`; **on a carried segment, `carried_from`** (the revision and segment its text was first produced in) | `revision_id`, `source_id`, `source_segment_id` | the answer's `revision` block: `revision_id`, `source_id`, `source_segments[0].source_segment_id` |
| | | the recognizer's digests, model and decoding profiles and provider (`alignment`) | `revision.local_asr` for the revision's own run: it holds the run's provider, digests, profiles, plan and chunk counts, and nothing of where one segment lay. **A carried segment's `alignment` and `language` are those of the revision that produced it, not of the revision block's run, so for such a segment `carried_from` says where to read them (`transcript get --revision`), and the full view gives them** |
| | | the segment's own place in its run: `chunk_index`, `chunk_audio_start_us`, `chunk_audio_end_us`, the provider's times (`provider_start_us`, `provider_end_us`) and `end_trimmed` (`alignment`), and `confidence` | the full view only: `revision.local_asr` does not hold them (it counts the chunks and their outcomes, not where each segment lay in one) |
| | | `text`, `original_text` and the raw speaker `label` (hidden characters kept raw), `markup`, `language`, `cue` | the full view only |
| `candidates` | `candidate_id`, `representative_us`, `span`, `reasons`, `stability`, `visual_hash` and, when a change opened it, `change` | `source_id`, `source_segment_id`, `stream_index`, `displayed_dimensions`, `analysis` | the answer's `item_constants`, once (a member the brief answer adds, with the same values the full view repeats on every item) |
| | | `window` | derived: `ordinal` is `representative_us` divided by `index.window_us`, rounded down; `from_us` is `ordinal * window_us` and `to_us` the smaller of the next window's start and `index.duration_us` |
| | | `change_window` and `sample_count` | the full view only |

An item with nothing to say names none: `speaker` and `change` are absent from a brief
item that has none, where the full item has `null`, and `carried_from` is absent from a
segment that is not carried, as it is in the full view.

**The views cannot drift.** A brief answer is made from the full one: each brief item
is projected from the full item (and `item_constants` from the same code that builds the
full item's fields), and every other member of `data` (the revision or index block, the
range, `query` and `hits`, the cursor, the coverage with every typed gap) and of the
envelope (`status`, `warnings`, `coverage`, `lifecycle`) is the full answer's, value for
value. Contract tests hold every example to it: every member of a brief item is a member
of the full item with an equal value, and the brief view never leaves out a gap (a
`partial` search, read or candidates page is `partial` with the same coverage in both).
A brief item quotes `display_text` and `display_label` only: the form a report quotes,
with every hidden character written as `<U+XXXX>`; the raw `text` is not in the brief
answer at all.

**Never a stream, never a record.** The records of `--events jsonl` are published
evidence that an indexer upserts by `key`, and a reduced record under the same key would
replace a complete one. So **`--view brief` with `--events jsonl` is refused** before
anything is read or analysed (for `candidates`, before any window is decoded): one
terminal failure event with `INVALID_ARGUMENT` and the remediation `The brief view leaves
fields out of each item, and the records of an --events jsonl stream are published
evidence that an index stores by key, so a reduced record would replace a complete one.
Nothing was read. Ask for the stream without --view, or ask for the brief view with
--json.` `--view full` streams as it always has. A stored record, a retained bundle and
a stream are never brief: the view is a presentation of a result, nothing more.

- **Cursors** are not bound to the view: a `next_cursor` of one view continues in the
  other (the query, session, revision, range and expiry bind it, as before).
- **Readable text** (no `--json`) is the same for both views: it is written from the
  full answer, and it never repeated the digests, identities and profiles per item (the
  revision block states them once), so `--view brief` is accepted and changes nothing
  there. The view shapes the JSON.
- **Size.** Measured on the committed examples as compact JSON on one line, **taking
  each example's full answer and the same answer in the brief view, repeating the
  `items` of each in order until there are 50 and, for `search`, its `hits` to 50 too
  (a hit is 70 characters), and counting the characters.** The helper that does exactly
  that is `page_of_fifty` in `crates/vsift-contract/tests/common/mod.rs`, and four
  contract tests hold the shares under the ceilings below (a quarter, three tenths, a
  third, 45 per cent), so anyone can reproduce every figure and a field added back to a
  brief item fails them. The examples' segments are short, and the brief page grows
  with the text it quotes; they list no unplaced stretches (below). The rows are
  `transcript-get.partial.json` (a local transcription, no carried segment),
  `transcript-get.asr.json` (a spliced revision, whose one segment is carried),
  `transcript-get.json` (imported cues), `search.json` and `candidates.json`.
  Characters, full page to brief page (the share the brief page is of the full page),
  and one item:

  | Answer | Full | Brief | One item |
  | --- | --- | --- | --- |
  | `transcript get`, local transcription, a segment that is not carried (`transcript-get.partial.json`) | 51,618 | 9,883 (19.1%) | 988 to 153 |
  | `transcript get`, local transcription, a carried segment (`carried_from` kept) | 57,256 | 15,571 (27.2%) | 1,109 to 275 |
  | `transcript get`, imported cues | 35,511 | 9,251 (26.1%) | 684 to 159 |
  | `search` (50 items and 50 hits) | 36,702 | 11,567 (31.5%) | 639 to 136 |
  | `candidates` | 31,980 | 12,718 (39.8%) | 625 to 233 |

  The design's bar of "under a quarter" is met for `transcript get` on local
  transcription only where a segment is not carried (and its item, 15.5%); the other
  answers are a quarter to two fifths of the full page.

  **The brief view does not shrink the revision block**, which it keeps whole: the block
  is outside the items. It is a few hundred characters for most revisions, but a revision
  whose run wrote words that no segment holds lists where they may lie in
  `revision.local_asr.unplaced_ranges` (#359): each stretch is about 40 characters
  (`{"from_us":…,"to_us":…}`, 36 to 44 by the size of the times) and a revision records
  at most 1,024, so that member alone can add about 45 KB to a page in either view
  ([L-159](../planning/known-limits.md#l-159)). The figures above are for revisions with
  no such member. A client that limits what it reads should expect the block in the
  brief view too; it is stated once per page, not once per item, and the readable text
  prints at most 100 of the stretches.
- **Schemas.** [`transcript-get-brief-data.schema.json`](../../schemas/v1/transcript-get-brief-data.schema.json)
  (example [`transcript-get.brief.json`](../../schemas/v1/examples/transcript-get.brief.json)),
  [`search-brief-data.schema.json`](../../schemas/v1/search-brief-data.schema.json)
  ([`search.brief.json`](../../schemas/v1/examples/search.brief.json)),
  [`candidates-brief-data.schema.json`](../../schemas/v1/candidates-brief-data.schema.json)
  ([`candidates.brief.json`](../../schemas/v1/examples/candidates.brief.json) and
  [`candidates.partial.brief.json`](../../schemas/v1/examples/candidates.partial.brief.json)),
  with the item schemas
  [`transcript-segment-brief.schema.json`](../../schemas/v1/transcript-segment-brief.schema.json)
  and [`visual-candidate-brief.schema.json`](../../schemas/v1/visual-candidate-brief.schema.json).
  A brief item is **not** an evidence record: `transcript-segment.schema.json` and
  `visual-candidate.schema.json` stay the schemas of every record.
- **Compatibility.** `--view` is a new option; the default answer of every command is
  unchanged. A release before `0.2.1` given `--view` answers it as an unknown argument
  (`INVALID_ARGUMENT`, command `parse`: the option is new), and nothing it stores
  differs. The agent skill of `0.2.0` and the one frozen for the `0.2.1` candidate do not
  use the option and work as they did; a skill can use `--view brief` only after a skill
  change (its guard fails any command the parser does not accept).

### P09 frames

```console
vsift frame get ses_0123456789abcdef --at 1025000 --json
vsift frame get ses_0123456789abcdef --at 5970000 --select displayed-at --json
vsift frame get ses_0123456789abcdef --candidate vcd_0123456789abcdef --json
vsift frame neighbours ses_0123456789abcdef evd_0123456789abcdef --count 2 --json
vsift frame burst ses_0123456789abcdef --from 4000000 --to 8000000 --max-frames 12 --events jsonl
```

The frame commands hand an agent the evidence itself: the exact displayed frame at a
time, the frames around one, and the distinct frames over a stretch of time
([ADR 0019](../decisions/0019-evidence-navigation.md), decisions D1-D7). Every frame is
the video's own decoded pixels at native resolution (8-bit RGB PNG; nothing is scaled),
in its displayed orientation, and every result says which frame each requested time
resolved to, with the requested and actual time and their signed difference.

**Grammar (D6).**

- `frame get <session> (--at <us> | --candidate <vcd>) [--select at-or-after|displayed-at]
  [--tolerance-us <0..=10000000>]`. Exactly one of `--at` and `--candidate`. With
  `--at`, `at-or-after` (the default) takes the first frame whose time is at or after
  the request, so the pixels were never on screen before the moment named, and
  `displayed-at` the frame on screen at it (the last frame at or before it). The frame
  may lie at most the tolerance from the request, in the policy's direction: 1,000,000
  us (one second) unless `--tolerance-us` says otherwise. With `--candidate` (a
  `candidate_id` that `candidates` returned for the session) the frame is the
  candidate's `representative_us`, at-or-after with tolerance 0; `--select` and
  `--tolerance-us` are then parse errors. F01 (20 fps): 1,025,000 gives 1,050,000
  (delta 25,000); 5,970,000 is refused at-or-after (`after_final_frame`) and gives
  5,950,000 displayed-at (delta -20,000); 6,000,000, the end, is refused for both.
- `frame neighbours <session> <evidence> [--count 1..20]` (default 1) returns up to
  `count` consecutive displayed frames on each side of a whole frame that `frame get`,
  `frame neighbours` or `frame burst` returned in the session: consecutive frames,
  never time-spaced samples. `neighbours.before_stop` and `after_stop` say why a side
  holds fewer: `start_of_stream`, `end_of_stream` or `search_window` (the frames
  searched, up to 29 s either side, ended; more may exist).
- `frame burst <session> --from <us> --to <us> [--max-frames 1..100]` (default 12)
  spreads `max-frames` even target times over the half-open range (`from + k *
  duration / max-frames`), takes the first frame at or after each target and before the
  range's end, and returns each distinct frame once. The range is at most 60 s; one
  past the end of the video is clipped to it (`burst.extent`
  `clipped_at_end_of_stream`). `burst.targets` and `burst.distinct` say how many targets
  there were and how many distinct frames they named: a static screen returns one frame
  once, not many times. A range denser than one 1,200-frame listing (more than 20 s of
  60 fps video) is refused for now (`outside_listing`).

**Result.** `data` ([`frame-data.schema.json`](../../schemas/v1/frame-data.schema.json),
examples [`frame-get.json`](../../schemas/v1/examples/frame-get.json),
[`frame-neighbours.json`](../../schemas/v1/examples/frame-neighbours.json) and
[`frame-burst.partial.json`](../../schemas/v1/examples/frame-burst.partial.json)) holds
`session_id`, `source_id`, `operation` (`frame_get`, `frame_neighbours`,
`frame_burst`), the canonical `request` (with the defaults filled in), `request_key`,
`reused`, `profile` (`p09-r0-v1`), `tool_fingerprint`, `source_check`, `selections`,
`neighbours` and `burst` (the operation's detail, otherwise `null`), `items`, `files`
and `partial_reason`. Each selection has a `role` (`requested`; `before` and `after`
around an anchor; `target` in a burst), the `evidence_id` it resolved to,
`requested_us` (the requested time, the anchor's time or the target's time),
`actual_us` and `delta_us` (`actual_us - requested_us`). Each item is a published
`frame_evidence` record ([`frame-evidence.schema.json`](../../schemas/v1/frame-evidence.schema.json)):
`evidence_id`, `source_id`, `stream_index`, `kind` (`frame` or `crop`), `frame` (the
stream timestamp `pts` in the stream's time base, the normalized `time_us` and the
displayed frame's `width` and `height`), `crop` (`null` for a whole frame), `image`
(`image/png`, its size, SHA-256 and bytes), `profile` and `tool_fingerprint`.

**Identities and reuse (V-08).** An item's `evidence_id` digests only what fixes its
pixels: the session, source, stream, profile, provider fingerprint and the frame's exact
timestamp and time base. Two requests that resolve to one frame (1,025,000 and
1,040,000 on F01) therefore name one item and one file. `request_key` digests the whole
request with the profile and the media provider's fingerprint. Repeating a request with
the same key returns the committed result with `reused: true` after verifying every
file again: no FFmpeg runs and nothing is written (about 150 ms through the binary).
Replacing FFmpeg or FFprobe is another provider and so another key; a session copy
whose bytes changed is `INTEGRITY_FAILURE`. `source_check` says how the call that
committed the record checked the session's copy: `full_hash` the first time, then
`identity` (its on-disk identity was unchanged since that hash; decision D1, residual
in ADR 0012).

**Files (D2).** `files` delivers each item's image as `{evidence_id, media_type, path}`,
in item order. `path` is the absolute path of the committed artifact inside the
session (`<session root>/sessions/<session>/artifacts/artifact-<sha256>.png`). On
Windows the path is the plain absolute form `C:\...` whenever that form names the
same file the engine verified: it is shorter than `MAX_PATH` (260 UTF-16 code units
with the terminating NUL) and no component is one that Win32 path normalisation
changes or reinterprets (a trailing dot or space, `.` or `..`, an empty component, a
reserved device name such as `CON`, `NUL`, `COM1` or `LPT1` with or without an
extension, or a character not valid in a file name). Otherwise, for example under a
very long session root, it is the extended-length form `\\?\C:\...`, which is exact
at any length and which the Windows file APIs accept. Both forms name the verified
artifact; consumers must accept either (ADR 0019 note of 2026-09-29, #210). Unix and
macOS paths are written as the engine verified them. It is valid while the session
exists: until
`session close`, expiry and cleanup remove it. Read it; never write to it. To keep
evidence, `session retain` the session; retained bundles and evidence records never
contain a path. This is the only place public output names a local path. The frozen
examples write paths under the placeholder root `/vsift-session-root`.

**Partial results.** A call is bounded to 100 frames, 200 megapixels decoded, 256 MiB
of images (or the session's remaining space), the session's evidence slots and 120 s.
When a bound, the deadline or a cancellation stops a call after it extracted
something, what it extracted is committed and returned with status `partial` (exit 0),
a fixed warning chosen by `partial_reason` (`frame_budget`, `pixel_budget`,
`byte_budget`, `session_evidence_budget`, `deadline_exceeded`, `cancelled`). A partial
record is never reused: repeating the request runs again.

**Evidence stream.** `--events jsonl` writes one evidence event per item, in item
order, with `record_type` `frame_evidence` and key `evidence_id`, then one terminal
event whose data
([`frame-stream-data.schema.json`](../../schemas/v1/frame-stream-data.schema.json),
example [`frame-get.events.jsonl`](../../schemas/v1/examples/frame-get.events.jsonl))
is the result without its items plus `record_count`, with the same `status`. Stream
rules are those of `transcript get` (above); a burst streams at most 100 items. Because
an item's identity is fixed by its pixels, the same key always carries the same record,
whichever request named it.

**Storage.** Each extracting call commits its new images and one `evidence_record`
([`bundle-evidence-record.schema.json`](../../schemas/v1/bundle-evidence-record.schema.json))
in one generation. A session holds at most 384 evidence artifacts (images, clips and
records) within its 512 artifacts and 10 GiB (D4, raised by ADR 0020 D-2); a call that would not fit a record
and one image fails before any process.

**Failures** use existing codes, each with a fixed remediation:
`INVALID_ARGUMENT` when no frame satisfies the request (`at_or_after_end`,
`after_final_frame`, `before_first_frame`, `no_frame_within_tolerance`,
`outside_listing`; the remediation names the policy, tolerance or range to change), for
an unknown candidate or evidence identity, a parent that is not a whole frame
(neighbours of an audio clip or a crop), an empty or reversed range, a burst over 60 s
(remediation: find the moments with `candidates`, then burst around them), a video
with no video stream and a closed or expired session. `--count 0` or `21`,
`--max-frames 0` or `101`, `--tolerance-us` over 10,000,000, both or neither of `--at`
and `--candidate`, and `--select` or `--tolerance-us` with `--candidate` are parse
errors (command `parse`). `RESOURCE_LIMIT` when the session has no room for more
evidence (remediation: `session retain` it, then open a new session with `ingest`).
`MISSING_CAPABILITY` when FFmpeg or FFprobe is missing (Whisper is not needed), the
preflight fails, or FFmpeg cannot run or extract a frame it listed. `INVALID_SOURCE`
when the video cannot be decoded. `INTEGRITY_FAILURE` when the session's copy changed,
a candidate's frame is not at its time, or an earlier item no longer describes the
video. `STORAGE_IO` when a delivered path is not valid UTF-8 (remediation: use a
`--session-root` whose path is). `DEADLINE_EXCEEDED`, `BUSY` or `CANCELLED` only when
nothing was extracted.

**`BUSY` for these commands** (`frame get`, `frame neighbours`, `frame burst`, `crop`,
`audio`) means another request holds what the command needs, and nothing was committed:
the root's share of the machine's capacity (the media probe and the extraction each
reserve one unit and never wait; see "Weighted admission" under
[P11 worker workspaces, admission and isolation](#p11-worker-workspaces-admission-and-isolation)),
or the session store (the session itself, or its writer lock and capacity at the commit). **Since
`0.2.1`** it carries the same two additions every other admission `BUSY` has: one
`remediation` entry (fixed prose: another VSift request is using this session or its
root's share of the capacity; wait for `retry_after_ms`, then run the same command
again; a transcription or a visual analysis can hold the capacity for minutes, so if it
stays busy wait for that work to end; running the commands for one session one at a
time avoids it) and `retry_after_ms` 2000, the admission retry hint
(`ADMISSION_RETRY_AFTER`). Before `0.2.1` the same answer had an empty `remediation`
and a null `retry_after_ms`. The code, `retryable: true`, the message and exit status
4 are unchanged, and no field is added: the published failure shape already has both
(example [`frame-get.busy.json`](../../schemas/v1/examples/frame-get.busy.json)). The
hint is a first retry, not a prediction of how long other work runs, which the engine
does not know.

**`BUSY` while a transcription of the same session runs (since `0.2.2`, #370).** A
recognition reserves its recognizer threads of the root's capacity for its whole run,
capped at its share ("Weighted admission"), which on a desktop root of four units and a
machine with four threads or more is all of it for a foreground run, so no frame, crop, clip
or window of `candidates` analysis of that root is admitted until it ends. Reading a frame
then would be safe for the data (both hold the session shared, and an evidence commit
merges onto whatever generation the transcription writes); it is refused because the
capacity is spent, and letting it through needs a capacity design (a unit the recognizer
leaves free, or one reserved for evidence; known limit L-154), which `0.2.2` does not
make. What changed is the answer: when such a command meets contention and a job of the
**same session** is live, the `BUSY` (the same code, `retryable` true, message, exit
status 4 and `retry_after_ms` 2000) names the session and the job in `error.affected_ids`
(session first) and carries the remediation `A transcription of this session is running
(the job in affected_ids) and holds this session root's share of the machine's capacity
until it ends, so this command could not run. Nothing was committed. Retrying at once will
not help: run the suggested job status command, and when it no longer reports the job
running, run the same command again. A transcription of a long recording can take many
minutes.`, whose `command` is `vsift job status <job>` (example
[`frame-get.busy-transcription.json`](../../schemas/v1/examples/frame-get.busy-transcription.json)).
A transcription of **another** session of the root is not named (the session asked about
owns no live job), and that answer stays the one above. The library reports it as
`EngineError::TranscriptionRunning`. The other `BUSY` answers keep their own text and hint
(a job running elsewhere, a managed installation, an admission wait that ended); a
transcription that finds the capacity in use keeps its own remediation and has no
`retry_after_ms`.

Without `--json` these commands print readable text since P13 PR 2b, each delivered
path whole on its own line ("Human-readable text" under "Output protocol").

### P09 crops and audio clips

```console
vsift crop ses_0123456789abcdef evd_0123456789abcdef --rect 850,420,280,70 --json
vsift audio ses_0123456789abcdef --from 0 --to 1000000 --json
vsift audio ses_0123456789abcdef --from 5000000 --to 8000000 --events jsonl
```

**`crop <session> <evidence> --rect x,y,w,h`** cuts a rectangle out of a frame or an
earlier crop that the session holds (D6, D7). The rectangle is in the parent image's
own displayed pixels (orientation applied): exactly four canonical unsigned decimals
(no sign, space or leading zero), with a positive width and height; `x + width` may
equal the parent's width, one pixel more is refused. Syntax is a parse error;
containment is checked against the parent before any tool runs (`INVALID_ARGUMENT`
with the rectangle rule as remediation). FFmpeg decodes the parent's exact frame again
and crops it, so the image is the source's pixels at native size; nothing is scaled,
sharpened or invented (on the rotated F01 variant every tested crop equals FFmpeg's own
decode of that region pixel for pixel). The result is `frame-data.schema.json` with
`operation` `crop` (example [`crop.json`](../../schemas/v1/examples/crop.json)): the
`request` names `parent_evidence_id` and `rect`, the item has `kind` `crop` and `crop`
with `x`, `y`, `width`, `height` in the parent's pixels and `frame_x`, `frame_y` in the
whole displayed frame's, so a crop of a crop still names source pixels. Its selection
has role `requested`, `requested_us` the parent frame's time and delta 0. A crop's
identity digests its frame, its parent and both rectangles, so repeating it is
`reused`; a crop of an audio clip is `INVALID_ARGUMENT` (kind remediation). The stream
writes the crop as one `frame_evidence` event.

**`audio <session> --from <us> --to <us>`** extracts a WAV clip (16 kHz mono signed
16-bit little-endian, D5) of the half-open range, at most 30 s. A range that runs past
the end of the source is clipped to it and says so (`range_clipped: true`); one that
starts at or after the end, an empty or reversed range and one over 30 s are
`INVALID_ARGUMENT` with a remediation, as is a source without an audio stream.
**Since `0.2.0-rc.3` a range of 31 microseconds or less is `INVALID_ARGUMENT` too**
(#332), as asked or once it is clipped to the end of the source: its length rounds to no
sample of the clip (one sample at 16 kHz is 62.5 microseconds, half of one 31.25). Its
remediation says so, and nothing is decoded or stored. Before, FFmpeg took a length of no
sample for no limit, and the command reported success with a clip that held one whole
filter frame of audio instead of the range: up to 65,536 samples of the source, about
four seconds of a 16 kHz track, less at a higher rate or when less audio is left (seen at
the decode, on a 6 s clip: 65,536 samples from its start, the four seconds that are left
from 2 s). Where such a range decoded to nothing (one that ends at the end of the source,
and any on some audio-only sources) the answer was `INVALID_SOURCE`; for this request,
and only for it, that published code is replaced by `INVALID_ARGUMENT` too.
**Nothing else changes.** A range of 32 to 62 microseconds is shorter than
a sample too, but its length rounds to one: it is handed to the decode and answered
exactly as before, with a clip of one sample where the file decodes one, and every range
from 63 microseconds on is as it was. **Since #334 (on `main` after `0.2.1`), the clip is
the range on a source without a video stream too.** Until then an input seek into such a
source (an `.m4a`, for one) dropped the codec's first frame after the seek, so a range of up
to a few tens of milliseconds decoded to nothing and was answered as audio that could not be
decoded (`INVALID_SOURCE`), and a longer one began up to a frame late (`actual_us` said so) and
ran on past `to_us`. Every decode now starts a second before the range and cuts the range
out sample-exactly, so `actual_us` is the requested start (to within one 16 kHz sample when
the range starts in the first second) and the clip holds the samples of the range
([L-141](../planning/known-limits.md#l-141)). The refusal at
31 microseconds follows FFmpeg's rounding as it was measured with FFmpeg 9.0; the same
entry says what that rests on. `data`
([`audio-data.schema.json`](../../schemas/v1/audio-data.schema.json), example
[`audio.json`](../../schemas/v1/examples/audio.json)) has `operation` `audio`, the
`request` (`from_us`, `to_us`), `request_key`, `reused`, `profile`, `tool_fingerprint`,
`source_check`, one `requested` selection (`requested_us` the requested start,
`actual_us` the first decoded sample's time), `range_clipped`, one `audio_evidence`
item ([`audio-evidence.schema.json`](../../schemas/v1/audio-evidence.schema.json):
`evidence_id`, `source_id`, `stream_index`, the clipped `range`, `actual_start_us` and
`audio` with `audio/wav`, 16000, 1, `s16le`, SHA-256 and bytes), `files` (the clip's
absolute path, `audio/wav`, D2) and `partial_reason`. `actual_start_us` is when the
first sample really is: 64 ms into F01's audio-only variant (AAC priming), 750 ms into
F09 (its audio starts late). The clip's identity digests the stream and the clipped
range, so two requests clipped to the same range share one clip. `--events jsonl`
writes one `audio_evidence` event, then the terminal event
([`audio-stream-data.schema.json`](../../schemas/v1/audio-stream-data.schema.json)).
Whisper is not needed; clips are decoded by FFmpeg.

**Who a clip is for (#340, since `0.2.1`).** A clip is for a person to play, or for a
speech tool of their own; a coding agent cannot listen to it, and reading its bytes
(`base64`, for example) gives the agent nothing. It reads speech through the transcript
(`transcript get`, `search`). Two pieces of text say so, and neither is a JSON field:
`audio --help` (and the assistant's part of the root `--help`), and one sentence of the readable result, on the line under the clip's path:
"This clip is for a person or a speech tool to play; a coding agent cannot listen to it,
so an agent reads what was said with vsift transcript get." A frame and a crop, which
are images an agent opens, carry no such sentence. The `--json` result and the
`--events jsonl` stream are unchanged: an agent that runs `audio --json` without reading
the help is told nothing by them; a hint in the result itself would be an additive optional
field with its schema, and none is added.

A damaged or cut-short part of a source is `INVALID_SOURCE` with nothing committed and
a remediation that names `candidates` for finding undecodable parts; the decodable
parts stay usable.

Running `vsift` without a command prints help and performs no dependency probe or
mutation; so does `vsift setup --help`. Plain `vsift setup` is the setup door (since
`0.3.0`, ADR 0036; see "The setup door" under "Human-readable text"): it probes like
`setup check`, and installs nothing unless a person at a terminal types yes. `setup check` defaults to the `desktop` profile and a
thirty-second total operation deadline (five seconds before `0.2.1`); `--profile worker` and
`--timeout-seconds 1..60` are explicit overrides. `--ffmpeg`, `--ffprobe` and
`--whisper` select existing absolute executables for this check only. An invalid
explicit selection does not fall back to `PATH` or persist configuration.

**The probe deadline, and a probe that timed out** (issue
[#391](https://github.com/smormah/vsift/issues/391), `0.2.1`). The three executable probes
run one after another, FFmpeg, FFprobe, then whisper.cpp, and **share one deadline**: the
figure is the time for all of them together, not for each, and there is no retry. Each tool
is given what is left of the figure when its turn comes. Since `0.2.2`
([#419](https://github.com/smormah/vsift/issues/419)) the time the system takes to start a
tool is not taken from that tool's own time, so a tool that would answer at once is never
`timed_out` because its own start was slow; the start is still spent from the share of the
tools after it, and the whole check can take longer than the figure by at most the start of
the last tool it starts (on a busy Windows desktop a start takes 0.35 s or more,
[L-170](../planning/known-limits.md#l-170)). A tool that is slow to start or to answer leaves
less for the ones after it, and a probe whose turn comes after the deadline is **not started**. Both are reported with the one published value `timed_out`
(`status`, and `remediation.reason`; the readable status is `no answer`, since `0.3.0`; before it the marker was `[timeout]`), the aggregate
`status` is `blocked` when it is FFmpeg or FFprobe, and the exit status is unchanged. A tool is
looked for before the deadline is looked at, so a tool that is not installed is `missing` even
then, and `timed_out` always means the executable was found.

What changed in `0.2.1` is what the answer says to do. Before, a timed-out tool got the advice
of a missing one ("Install or locate a trusted FFmpeg executable, then rerun setup check."),
which is false of a tool that was found: the first check after a restart reported an installed,
healthy FFmpeg and FFprobe that way on one Windows 11 machine. Now `remediation.next_step`
depends on the reason:

| `reason` | `next_step` |
| --- | --- |
| `missing`, `unhealthy` | the advice of a missing tool: `Install or locate a trusted FFmpeg executable, then rerun setup check.` in `0.2.1` (and the FFprobe and whisper.cpp forms); rewritten since, see "The advice for a missing tool" below |
| `timed_out`, the tool was started | `FFmpeg was found and started but did not answer before the deadline all tool checks share (30 seconds). A first run after an install or restart can be slow. Run setup check again, or allow more time with --timeout-seconds (up to 60).` |
| `timed_out`, the tool was not started | `FFprobe was found but not started: the deadline all tool checks share (30 seconds) had already passed. A first run after an install or restart can be slow. Run setup check again, or allow more time with --timeout-seconds (up to 60).` |
| `timed_out`, started, and the deadline was already the longest (`--timeout-seconds 60`) | `FFmpeg was found and started but did not answer before the deadline all tool checks share (60 seconds); --timeout-seconds cannot allow more. Run setup check again. If it never answers, the tool itself hangs: run it yourself to see.` |
| `timed_out`, not started, and the deadline was already the longest | `FFprobe was found but not started: the deadline all tool checks share (60 seconds) had already passed; --timeout-seconds cannot allow more. Run setup check again. If a tool never answers, that tool hangs: run it yourself to see.` |

More time is offered only while the option has more to give: after `--timeout-seconds 60`
(and for a library host that passed that much or more) the step does not say "allow more
time", and says instead what a tool that never answers means. That is all the output says
about a tool that never answers; the guide's troubleshooting page has the next step.
The figure in brackets is the deadline that was applied (`1 second`, `30 seconds`; a library
host that passes a deadline which is not a whole number of seconds gets milliseconds, and one
over an hour gets `over an hour`). The two timed-out texts differ because they are different
facts; a reader that needs to tell them apart in a program reads the words `but not started`,
since v1 has no member for it. The text fits the schema's 240 characters, which is why it is
shorter than the readable form: the readable output says the same in sentences under its table,
with the example of a virus scanner reading a large program for the first time. Neither form
says to install or locate the tool, and the readable output offers no managed installation for
it. `remediation.managed_install` and `remediation.explicit_path_option` are still present for
`timed_out`, because the schema requires them: they are facts about the host and the command,
not advice. An `unhealthy` tool (found, ran, failed its probe, or an invalid explicit path)
keeps the advice of a missing one, which is true of it.

**Compatibility.** The default deadline changed from 5 to 30 seconds in `0.2.1`. The option,
its range (`1..60`), the `status` and `reason` values, the schema and the exit statuses are
unchanged; only the default, the `next_step` text of a `timed_out` dependency, the option's
help text and what `setup plan` does with such a tool (below) are new. What
it costs: a tool that truly hangs now holds `setup check` for up to 30 seconds instead of 5
before the answer comes, and `setup install` likewise; `setup plan` can wait twice that when
a managed tool is installed (below). Neither of those two has an option for it.
Thirty seconds is a choice, not a measurement of slow
machines; `--timeout-seconds 60` is the most a caller can ask for. The local-ASR part below does
not use the probes' results: it finds the tools again and runs under its own budget, so one
answer can say `timed_out` for a tool and `verified` for local ASR, and both are true.
Example: [`setup-check.timed-out.json`](../../schemas/v1/examples/setup-check.timed-out.json).

**The advice for a missing tool (issue #396, after `0.2.1`).** Under a tool that is `missing` or
`unhealthy`, every release up to `0.2.1` said "Install or locate this trusted tool" (readable) or
"Install or locate a trusted FFmpeg executable" (`next_step`), and the media-tool errors said
"Install or locate trusted builds". In agent-trial batch 3 a cold agent read "locate" as leave to
search the machine: it tried to list folders and read a configuration file. VSift needs only the
path of a tool the user has, and cannot know where a person or an agent may look, so the advice now
names the commands that make a tool known to VSift and says that no folder search is needed:

| Where | Text |
| --- | --- |
| `setup check` `remediation.next_step` and `setup plan` `next_step` (`manual_selection_required`), FFmpeg | `Install a trusted FFmpeg or register a working one with setup configure ffmpeg --executable <absolute-path>, then run setup check. No need to search folders: ask the user where it is.` |
| the same, FFprobe | the same with `FFprobe` and `ffprobe` |
| the same, whisper.cpp | `Install a trusted whisper.cpp CLI or register a working one with setup configure whisper --executable <absolute-path>, then run setup check. No need to search folders: ask the user where it is. A supplied transcript can skip local ASR.` |
| readable `setup check`, under the tool (until `0.2.3`) | `Install a trusted build or register a working one with setup configure ffmpeg --executable <absolute-path>, then rerun setup check (or try a path once with setup check --ffmpeg <absolute-path>).`, then the managed sentence as before (`Or let VSift install the reviewed build: review setup plan, then accept it with setup install.` where this target has it, `Managed installation is not available for this target.` where not), and on a line of its own `No need to search folders: ask the user where it is.` Since `0.3.0` the readable view does not print this advice: it is for an assistant, so it stays in the JSON; see "The readable `setup check`" under "Human-readable text". |
| `MISSING_CAPABILITY` remediations of `candidates`, the evidence commands, `ingest --transcript` and local ASR | their first sentences as before, then `Install trusted builds or register working ones with setup configure ffmpeg\|ffprobe --executable <path>, then run setup check. No need to search folders: ask the user where each one is.` (`ffmpeg\|ffprobe\|whisper` for local ASR) |

The `setup check` and `setup plan` steps are one text since this change (the plan's said "Install or
locate trusted FFmpeg, then run setup configure ..."). It does not name the managed installation:
`setup check` reports it in `remediation.managed_install`, and a plan that can install a tool offers
it as an action with a step of its own, never with this one (a plan carries this step only where no
reviewed build is offered). **Compatibility:** the failure codes, `reason`, `required_authority`,
`managed_install`, `explicit_path_option`, the schemas and the exit statuses are unchanged; only the
text is new, under the rule of 2026-10-04 that a published code stays and the remediation carries the
fix. Each `next_step` fits the 240 characters of the `setup check` schema. A plan's steps are part of
the intent its digest binds, but this step is never in a plan that has an action, so no saved plan
that `setup install` can accept changes. The advice for a `timed_out` tool (#391) is unchanged.

P06 will distinguish an already suitable provider, an installable missing provider,
and one requiring user-managed installation or explicit configuration. `setup plan`
is read-only; `setup install` requires acceptance of its unchanged plan. On missing
rights, offline/unqualified target or failed installation, headless calls return
typed bounded manual remediation and never prompt, elevate or silently retry with
broader authority. An agent's request to inspect a video does not authorize setup.
The first P06 increment checks explicit paths or filtered `PATH` and provides
typed manual/BYO remediation for missing and unhealthy tools; a timed-out tool has had
advice of its own since `0.2.1` (above). The legacy aggregate
`status` reflects only executable probe results. `verification_scope` is
`executable_probe_only`, and `local_asr_model` is `not_checked`: a successful
`--version`/`--help` response does **not** prove provider compatibility or a
working transcription model. Both fields keep these constant values for v1
compatibility; the additive `local_asr` object below reports the model and a real
transcription check. Since P13 PR 4, `setup install` provides verified managed
installation on Ubuntu 24.04 x86-64 (below), and every tool lookup consults the
managed version between the configured path and `PATH`.

**Local ASR in `setup check`** (P07 increment 3c, maintainer decision D4). The
response carries a `local_asr` object:

```json
"local_asr": {
  "model": {"status": "known_pinned", "profile": "base"},
  "verification": {"status": "verified", "source": "ran_now", "not_run_reason": null, "check": null, "reason": null}
}
```

- `model.status` is `not_selected` (nothing registered with `setup configure-model`),
  `unreadable`, `unrecognised` (readable but not a reviewed pin) or `known_pinned`,
  with `profile` `base` or `base_q5_1` (null otherwise), and since `0.4.0` also `small`
  or `small_q5_1`. The file is identified by size and SHA-256 on every check; its path
  is never shown. With no registered model it is the managed model a transcription
  would use: the `speech_small` group's when that is installed, else the core one.
- `model.source` (since `0.4.1`, story Q17; additive, absent from earlier releases'
  answers) says where that model comes from, in the order a transcription looks:
  `registered` (a model registered with `setup configure-model`, which always comes
  first), `managed_small` (the `speech_small` group's model), `managed_base` (the core
  model), `none` (no model found), or `host` (a program that embeds the engine supplies
  its own recogniser; the command line never answers it).
- `larger_model_not_in_use` (since `0.4.1`, story Q17; additive, present only then) is
  there when the `speech_small` group's model is installed but a registered model comes
  first and is not the `small` profile itself (a registered `small_q5_1`, its 5-bit
  quantization, is reported), so transcriptions do not use the larger model. It names the registered model by its file name only (`registered_file_name`,
  never its folder). The name is untrusted text, so it is rendered before it is
  reported: every control character (an escape, a bell, a line break) becomes U+FFFD
  and every hidden character, such as a bidirectional override, becomes `<U+XXXX>`
  notation; the rendered text is then cut, in whole characters and whole notations, to
  255 characters. The readable output shows the same rendered name. It comes with `registered_status` and
  `registered_profile` as `model.status` and `model.profile` give them, the fixed
  `reason` `registered_model_first`, and a fixed `next_step`. No command removes a
  registration ([L-263](../planning/known-limits.md#l-263)), so the step is to register
  a small model file in its place with `setup configure-model --file`. The readable
  output names the model in use on a `Speech model:` line and says the same in two lines.

  ```json
  "local_asr": {
    "model": {"status": "known_pinned", "profile": "base", "source": "registered"},
    "verification": {"status": "verified", "source": "recorded", "not_run_reason": null, "check": null, "reason": null},
    "larger_model_not_in_use": {
      "registered_file_name": "ggml-base.bin",
      "registered_status": "known_pinned",
      "registered_profile": "base",
      "reason": "registered_model_first",
      "next_step": "A model registered with setup configure-model comes before the larger speech model. To use the larger model, register a small model file in its place: setup configure-model --file <full-path-to-ggml-small.bin>."
    }
  }
  ```
- `verification.status` is `verified`, `failed` or `not_run`. Every detail field is
  present and null unless it applies. `verified` has `source` `recorded` (a
  still-valid pass for exactly this setup is on record; nothing ran) or `ran_now`.
  `failed` has `check` (`preparation`, `fixture_probe`, a transcription stage —
  `planning`, `recognizer_identity`, `audio_extraction`, `recognition`,
  `output_validation`, `assembly` — `transcript` or `budget`) and `reason` (the
  local-ASR verification's typed reason, such as `fixture_media`,
  `unexpected_transcript`, `deadline` or `abnormal_termination`, or
  `budget_exceeded`). `not_run` has `not_run_reason`, the first that applies in the
  order a retranscription resolves its dependencies: `media_tools_unavailable`
  (FFmpeg or FFprobe missing, rejected or failing its own check),
  `whisper_unavailable`, `model_not_selected`, `model_not_pinned`.
- When no pass is recorded and everything is present, `setup check` runs the same
  media-tool and local-ASR preflights as `transcript retranscribe` (the built-in F01
  speech clip, with the tools selected for this check: per call, configured, managed,
  then `PATH`; the model configured, then managed) within its own **60-second
  budget**, separate from `--timeout-seconds`. A
  run past the budget is stopped and reported as `failed` / `budget` /
  `budget_exceeded`. It writes only the per-user verification record, and only for a
  pass, so the next check or retranscription with the same setup reuses it for up to
  seven days. It never creates a session.
- The exit status still reflects only the executable probes: a local-ASR check that
  did not pass is reported, not a failed `setup check`, because media inspection and
  supplied transcripts need no speech recognition.
- **It does not use the executable probes' results either.** It finds FFmpeg, FFprobe and
  whisper.cpp again and, when it runs, checks them on the built-in clip under its own
  budget. So `media_tools_unavailable` means that a media tool was not found, was rejected,
  or failed that check on the clip ("its own check"), never merely that its executable probe
  timed out; and after a probe that timed out the same answer can report local ASR as
  `verified`, from a recorded pass or from a run made a moment later (seen with
  `--timeout-seconds 1`, issue [#391](https://github.com/smormah/vsift/issues/391)). Both
  statements are then true: the probe had no answer within its deadline, and the tools work.

**A superseded managed version in `setup check`** (since `0.2.3`). A managed install keeps the
versions it installed when VSift is upgraded: a new pin moves no install until `setup plan` and
`setup install` run again. So the response carries a `managed_updates` array, always present and
empty when there is nothing to say:

```json
"managed_updates": [
  {"component": "whisper_cli", "selected_version": "whisper.cpp-v1.9.2-ubuntu-x64",
   "reviewed_version": "whisper.cpp-v1.9.5-ubuntu-x64", "reason": "security_fixes",
   "next_step": "The reviewed build is now whisper.cpp-v1.9.5-ubuntu-x64, which carries security fixes the selected one lacks: review setup plan, then accept it with setup install, which installs and selects it."}
]
```

- An entry is a managed version **this check opened** (the managed tier of a tool that no per-call
  or configured path selects, or the managed model when none is configured) that the release's
  catalogue **lists as superseded**. `component` is a managed component's name, such as `ffmpeg_ffprobe`,
  `whisper_cli` or, since `0.5.0`, `ocr_runner`, `yt_dlp` and `js_runtime_deno`; `selected_version` is the managed-version key the store selects now and
  `reviewed_version` the one this release pins (the keys `setup list` shows).
- `reason` is `security_fixes` when the catalogue records that the pin carries fixes for security
  defects of the selected version (whisper.cpp v1.9.2, which lacks the fixes of v1.9.3 to v1.9.5
  and of CVE-2026-110810, L-137), and `maintenance` otherwise. It is the reviewers' statement in
  the catalogue, not a scan of the machine.
- `next_step` is the step in words, at most 240 bytes: review `setup plan`, then accept it with
  `setup install`. The plan proposes the pin because the selected version is not the catalogue's;
  installing it selects it, and the earlier version stays installed (`setup rollback` selects it
  again, `setup remove --version` deletes it). A plan holds an optional component only when it is included, so for
  one of those the step names the option (since `0.5.0`): `review setup plan --include ocr, then ...`.
- A version the catalogue does not list is never reported, even when it differs from the pin (one a
  later release installed before VSift itself was downgraded, say): nothing in this release says it
  is older. Human text prints `[update, security] <component>: the selected managed version is
  <key>` (or `[update]`) with the step under it. The exit status is unchanged.
- **What it does not cover:** a version the check did not open (a tool the user configured instead
  is not looked at), `setup plan` and `setup list` (they show the selected versions and the plan's
  states, not the reason), and the earlier releases themselves, which have no such field. The
  catalogue lists whisper.cpp v1.9.2, the earlier FFmpeg builds, on Ubuntu yt-dlp 2026.08.19 and Deno 2.9.7 (L-323) and, for `maintenance`, the OCR runner `0.1.0`.

Schema [`setup-check-response.schema.json`](../../schemas/v1/setup-check-response.schema.json)
(the object is optional for responses from earlier builds); examples
[`setup-check.local-asr.json`](../../schemas/v1/examples/setup-check.local-asr.json),
[`setup-check.blocked.json`](../../schemas/v1/examples/setup-check.blocked.json) and
[`setup-check.timed-out.json`](../../schemas/v1/examples/setup-check.timed-out.json) (three tools that were found and whose probes
timed out, the first started and the two after it not). Provider `detail` is not an instruction
channel. Paths are not echoed in the response. `detail` for FFmpeg and FFprobe is
only their `ffmpeg version ...` / `ffprobe version ...` banner line, or `detected`
when none is safe to show; whisper output is never echoed, and its `detail` is
`whisper.cpp v1.9.5 (reviewed build)` when the executable is byte-identical to a
build of the current pin (since `0.2.3`; Ubuntu's managed `whisper-cli` and the official
Windows x64 CPU build), `whisper.cpp v1.9.2 (reviewed build)` when it is byte-identical
to a build of the earlier pin (`0.2.2` and earlier; still what a managed install made by
those releases runs until `setup install` runs again), otherwise
`whisper-cli (build not recognised)`. No line that looks like a path or a ggml loader
log is ever shown.

`setup plan --profile <desktop|worker>` probes configured executables or filtered
`PATH` like `setup check`, without per-call path options and under the same default
deadline (thirty seconds since `0.2.1`; it has no `--timeout-seconds`, and neither has
`setup install`, which probes again to compare the plan). **`setup plan` can probe twice, and
each time under a deadline of its own:** once for the plan's intent, over the tools outside
VSift's managed store, and, when a managed executable is installed, once more for the observed
state, with the managed versions. So on a machine that has a managed tool, a tool that never
answers holds `setup plan` for up to twice the deadline, about 60 seconds (10 before `0.2.1`),
where `setup check` and `setup install` probe once. And the two observations can disagree: a
tool that did not answer the first time and did the second is shown with `status: "available"`
beside a `next_step` that says its check did not finish, and the reverse (answered first, not
second) with `status: "timed_out"` beside `existing_executable_probe_only`. Both members are
then true of the moment each was observed; the step always follows the first, because it is
part of what acceptance compares. Sharing one deadline between the two is not done. On **Ubuntu 24.04
x86-64** it consults the reviewed, pinned catalogue for the paired FFmpeg and
FFprobe build, whisper.cpp CLI and multilingual `base` model (**Windows x86-64** and **macOS arm64** have their own catalogues of the same three components: see "Catalogues per target" below). It returns only
actions needed by the current probe, the managed tools in use and configured-model presence, with exact
publisher URL, sizes, SHA-256, archive inventory, installed files, licence and
notice/source links, known trust limits, private destination and permissions.
Its lowercase SHA-256 `plan_digest` binds profile, exact target, catalogue
revision, current probe results, configured selections, all planned actions and
the revision's reviewed compatibility policy. For the current Ubuntu revision,
that policy fixes the exact F01 fixture identity, expected FFmpeg/FFprobe build
identities, per-stream and generated-file limits, media and inference deadlines,
and 16-kHz mono audio contract. The Windows revision has the same policy; the macOS revision differs only in
the expected FFmpeg/FFprobe banners, those of VSift's own build. The policy remains an installer safety
constraint rather than a claim that compatibility execution has passed.
The same unchanged observations produce the same digest. Any changed catalogue
or observed selection requires a fresh plan and acceptance. No configured paths
are echoed in the response. The plan is **read-only**; `setup install` applies it
(below), and the availability value `catalogue_accepted` (renamed in place from
`catalogue_accepted_install_pending` by P13 PR 4, before any publication) says the
target has an accepted catalogue whose actions it applies.

A plan has two kinds of member (P13 PR 4). Its **intent** is what the digest binds
and what `setup install` compares with the saved plan: everything above, including
the observations of the tools **outside VSift's managed store** (configured paths,
then `PATH`) that decide which components are needed. **Since `0.5.0`, a core tool is
also needed when VSift's managed store selects any version of it, although one that works is
on `PATH`,** because commands use the managed version first; a newer reviewed version is then
planned as `pending`. A tool whose path is registered (for FFmpeg and FFprobe, both paths) is
used ahead of the managed version and is not planned for this. The dependency's `disposition`
still describes the tool outside the store, so it can be `existing_executable_probe_only`
beside a planned action. **On a machine that has both, the digest therefore differs from the
one an earlier VSift gave:** a plan saved before is refused as stale, and a new `setup plan`
is needed once. Reading the selection opens no version and creates nothing. Installing a managed
component changes none of the intent, so the plan accepted before an install stays
accepted: a rerun of the same `setup install` continues after a failure, and a
component already installed at the plan's version is reported `already_current`.
Its **observed state** is what commands would use now, managed versions included,
and acceptance ignores it: `readiness` and each dependency's `status` as commands
resolve the tools now; the model's `status`, `managed_current` once the managed
model is selected; each action's `state`, `pending` or `current` (its reviewed
version is selected); and `install_needed`, false when every action is current (or
there are none), so a plan whose managed components are all installed needs no
install. After a complete install `setup plan` shows every action `current`,
`install_needed: false` and readiness no longer blocked on the managed tools, under
the same digest.

Other hosts (macOS on Intel, Linux other than Ubuntu 24.04 x86-64, Windows on Arm) and expired or invalid
catalogue entries return typed `unavailable_*` status, no actions or digest, and manual
BYO guidance. Missing and unhealthy tools receive
`manual_selection_required` unless a reviewed managed action applies.

**A probe that timed out never causes a managed action** (issue
[#391](https://github.com/smormah/vsift/issues/391), `0.2.1`). The tool was found, and the plan
learned nothing about whether it works, so on every target it receives
`manual_selection_required` and **never causes a managed action**: before `0.2.1`, on Ubuntu
24.04, a healthy FFmpeg whose probe timed out was planned for a download exactly like a
missing one (read from the code; it was not seen). Its `next_step` says so, with one text for
both kinds of timeout and no deadline in it: `FFmpeg was found, but its check did not finish
before the deadline the tool checks share: it did not answer in time, or it was not started
because the time had run out. This plan cannot tell whether it works, so it decides nothing for
it and proposes no install because of it. A first run after an install or restart can be slow.
Run setup check until it answers (it can be given more time with --timeout-seconds, up to 60),
then run setup plan again.` The disposition's name is the published one for a timed-out tool
and reads oddly for it (nothing has to be selected); the step carries the meaning. What a
timeout does not change: a tool that is really missing or failing is planned as before, with the
tool it is paired with. **FFmpeg and FFprobe come in one managed build**, so a missing FFmpeg
beside a timed-out FFprobe still plans that build, and a managed version is used ahead of a tool
found on `PATH`: accepting such a plan replaces the FFprobe whose probe only timed out. Its
step therefore does not say that the plan proposes nothing; it keeps
`manual_selection_required` and says what the plan does to it: `FFprobe was found, but its
check did not finish before the deadline the tool checks share: it did not answer in time, or it
was not started because the time had run out. This plan cannot tell whether it works. It
proposes installing the paired FFmpeg and FFprobe build because FFmpeg is missing or failed its
check, not because of this timeout; that build includes FFprobe, and VSift then uses it instead
of this one unless you registered this one with setup configure. Review that action before you
accept.` (and the same for a timed-out FFmpeg beside a missing or failing FFprobe; whisper.cpp
has no pair). The model is planned whatever the tools do, so a plan
made while every probe timed out can hold the model's action alone, or none
(`managed_install: not_required`, which then means only that no observation asked for an
install). The digest binds that a probe timed out, not which kind or under which deadline, so a
plan saved while a tool did not answer is refused as stale by `setup install` once the tool
answers; and a plan saved while the tools answered is refused the same way if one of them
times out when `setup install` probes again (run `setup plan --json` again, as the refusal
says). Example:
[`setup-plan.timed-out.json`](../../schemas/v1/examples/setup-plan.timed-out.json).

A responding executable remains `existing_executable_probe_only`; a configured
model file remains `configured_model_probe_only`. Neither response proves
provider or model compatibility. `readiness` remains the executable-probe
aggregate. The model status in a plan is presence-only and is separate from
the still-unverified `setup check` model status. The new strict response schema
is [`setup-plan.schema.json`](../../schemas/v1/setup-plan.schema.json); the
older [`unqualified` example](../../schemas/v1/examples/setup-plan.unqualified.json)
is retained as historical v1 evidence. An abbreviated current response follows.

```json
{
  "schema_version": "1",
  "command": "setup.plan",
  "status": "complete",
  "data": {
    "profile": "desktop",
    "readiness": "blocked",
    "verification_scope": "executable_probe_and_reviewed_catalogue",
    "target": "ubuntu_24_04_x86_64",
    "local_asr_model": {"status": "missing", "disposition": "managed_install", "required_authority": "user", "next_step": "Review the exact managed model action, then run setup install with this saved plan and its digest; a model already installed at this version is reported already_current."},
    "managed_install": "catalogue_accepted",
    "catalogue_revision": "ubuntu-24.04-x86_64-2026-09-22-r2",
    "stop_new_plans_at": "2028-08-01T00:00:00Z",
    "plan_digest": "<64 lowercase hex characters>",
    "install_needed": true,
    "actions": ["<exact reviewed artifact actions, each with its state: pending>"],
    "dependencies": [
      {"dependency": "ffmpeg", "status": "missing", "disposition": "managed_install", "required_authority": "user", "next_step": "Review the exact managed action, then run setup install with this saved plan and its digest; a component already installed at this version is reported already_current."}
    ]
  }
}
```

### 0.3.0 `changes`: what changed on screen

```console
vsift changes ses_0123456789abcdef --from 0 --to 14000000 --json
vsift changes ses_0123456789abcdef --from 750000000 --to 850000000 --limit 20 --json
vsift changes ses_0123456789abcdef --from 0 --to 14000000 --events jsonl
vsift changes ses_0123456789abcdef --from 0 --to 14000000 --crops --json
```

`changes <session> --from <us> --to <us> [--limit 1..20] [--cursor <token>] [--crops]` pages the screen
changes of the session's video whose after frame lies in the half-open range, 10 per page by
default ([ADR 0034](../decisions/0034-what-changed-on-screen.md)). It answers "what changed on
the screen between these two times" in one call: each change is a moment the visual index saw
the screen change, with the exact frame before and after it and the rectangles where those two
frames differ. It is evidence, not interpretation. Times are position times in microseconds,
as every other command takes them; a range that runs past the end of the video is clipped to
it, and one that starts at or after the end is `INVALID_ARGUMENT`. `--crops` (ADR 0034 section
4) also cuts each change's largest regions out of both frames (below).

**What a change is.** The changes are read from the visual index of `candidates` (above), which
a call without `--cursor` first extends exactly as `candidates` does (missing windows in
ascending order, at most 30 per call, the rest `not_analyzed`); no second analysis of the video
is made. A `visual_change` candidate is one change (`kind` `change`): before is the frame at its
`change_window.from_us`, after is the candidate's own frame. A `motion_start` and the
`settled_after_motion` that ends its run are one change (`kind` `motion`, `motion` `run`,
`settled` true); a run still moving at its window's end, or whose end the window's 32-candidate
budget dropped, is `motion` `start` with `settled` false; a `settled_after_motion` whose start
was dropped is `motion` `end`, before being the last moving sample. `first_frame` and
`periodic_coverage` candidates are not changes. A page never splits a pair. Both frames are
actual decoded frames the index sampled, taken by `frame get` (the same extraction, profile
`p09-r0-v1`, identities and reuse), so each is an ordinary `frame_evidence` record; consecutive
changes often share a frame, which is taken and listed once.

**Result.** `data` ([`changes-data.schema.json`](../../schemas/v1/changes-data.schema.json),
examples [`changes.json`](../../schemas/v1/examples/changes.json) and
[`changes.partial.json`](../../schemas/v1/examples/changes.partial.json)) holds `session_id`,
the requested `range`, `index` (as `candidates` reports it), `profile`, `coverage`, `changes`,
`frames` (each distinct `frame_evidence` record the changes cite, once, in order of first use,
exactly as the frame commands publish it, `clock_time` included when the session has a time
anchor), `files` (one `{evidence_id, media_type, path}` per frame, in frame order, as the frame
commands deliver them: the absolute path of the committed session artifact, valid while the
session exists), `partial_reason`, `next_cursor` and `resume`. Each change is a published
`screen_change` record ([`screen-change.schema.json`](../../schemas/v1/screen-change.schema.json)):
`change_id` (`chg_`, a digest of the session, source, stream, index profile, region profile and
its candidates, the same on every call), `kind`, `motion` and `settled` (null for `change`),
`candidate_ids`, `change_window` (the index's bracket: the screen changed after `from_us` and at
or before `to_us`), `before` and `after` (`evidence_id`, the frame's actual `time_us` and, with
an anchor, the frame record's own `clock_time`), `comparison`, `regions`, `regions_left_out`,
`changed_area` and `no_region_at_threshold`.

**Regions (profile `screen-change-regions-v1`).** The two stored PNG frames are compared pixel
by pixel, one pair at a time, after each is checked against its SHA-256. A pixel changed when
any of its R, G and B differs by at least 32 levels (`profile.pixel_level`); a 16x16 tile of
displayed pixels (`profile.tile`, smaller at the right and bottom edges) changed when it holds at
least 4 changed pixels (`profile.tile_pixels`); changed tiles at most 2 tiles apart, diagonally
too, join one region (`profile.join_distance`). Each region is the bounding rectangle of its
tiles, clipped to the frame, in displayed pixels: the space `crop --rect` takes. A change lists at
most 8 regions (`profile.max_regions`), the largest by `changed_pixels` first; `regions_left_out`
counts the rest and `changed_area` is the rectangle around every changed tile with all their
changed pixels, so nothing is lost silently. When the index saw a change but the two frames differ
nowhere at the threshold (a change below it, or slow drift), `regions` is empty, `changed_area`
null and `no_region_at_threshold` true; the change is still listed. Frames of different
displayed sizes are not compared: `comparison` is `dimensions_differ` and `regions` empty. The
thresholds are part of the profile: changing one is a new profile, never a silent change. Codec
noise around text can add small regions of a few pixels; they come after the real one, which is
the largest (ADR 0034's note of 2026-11-03).

**Bounds.** A page holds 1 to 20 changes, so at most 40 frames, within `frame get`'s bounds and
its 120 s deadline for the frames of the call. Every frame is taken by one `frame get`: a
request repeated exactly is reused and takes no evidence slot; any other takes one slot for its
record and one for its image unless the session already holds that image. A change therefore
takes 2 to 4 of a session's 384 evidence slots (2 when its before frame is the previous change's
after frame), and a session holds about 95 to 190 changes with their frames. Past the indexed
four hours there are no changes, as there are no candidates, and coverage says so. Regions are
recomputed from the stored frames on every call and are not stored.

**Continuation and resume.** Pass `next_cursor` back with the same session, range and `--limit`.
A call with a cursor never analyses anything. The cursor is bound to the session and its expiry
at issue, the source, stream, index profile, region profile, range, `--limit`, `--crops`, the state of every
window the range touches and the page's last change; any other value, a forged cursor, or a
window in the range analysed since it was issued is `INVALID_ARGUMENT`, never a silent restart.
`resume` says where a fresh call (a new `--from`, no cursor) continues when this one cannot:
`{"from_us", "reason"}`, with `from_us` the after time of the first change not listed, or the
start of the first window still to analyse. `reason` is `not_analyzed` (the pages reached the
end of the analysed part; a fresh call analyses from there), `session_evidence_budget` (the
session has no room for the next change's frames: keep it with `session retain`, then open a
new session with `ingest` and continue there), `deadline_exceeded` or `cancelled`. It is null
when the range is answered to its end or when `next_cursor` continues it. A page that stopped
on the session's room, the deadline or a cancellation lists the changes before the stop with
their committed frames, names the stop in `partial_reason`, has no `next_cursor` and gives
`resume`. If not even the first change's frames fit, the call is `RESOURCE_LIMIT` with
`frame get`'s remediation; a deadline or cancellation before the first change, with nothing
analysed, is `DEADLINE_EXCEEDED` or `CANCELLED`.

**Crops (`--crops`).** Only once every listed change has its frames and regions, each listed
change's first two regions (the largest) are cut out of its before frame and its after frame by
`crop` itself: the same rectangle, the source's own pixels at native size, so each crop is an
ordinary `frame_evidence` record of kind `crop` whose parent is that frame, reused on an exact
repeat. The changes are taken in page order, and for each region the before crop, then the after
crop. A call makes at most 16 crops; regions past that keep their rectangle and no crop. With
`--crops`:

- a listed region carries `before_crop` and `after_crop` (evidence ids), each present only when
  that crop was made (a stop can leave a region with its before crop alone);
- `frames` lists the crops after the page's whole frames, each distinct crop record once, in the
  order they were first named, and `files` delivers one file per crop in the same order, so `frames` and `files` hold at most 56
  items with `--crops` (40 without); the stream writes them as `frame_evidence` events before the
  `screen_change` events, and `record_count` is at most 76;
- `data.crops` is `{"limit": 16, "made", "regions_without_crop", "stop"}`: `made` counts the
  crop ids the regions name, a crop named twice counting twice (one change's after frame is often
  the next change's before frame, so a region's after crop can be the same record as the next
  change's before crop), so `frames` can hold fewer crops than `made`, and the limit of 16 counts
  those names; `regions_without_crop` counts the first-two regions without their before or after
  crop, and `stop` is `null`, `crop_limit` (the regions had named 16 and more remained: a published
  bound, no warning), or `session_evidence_budget`, `deadline_exceeded` or `cancelled` (cropping
  stopped early, with the fixed warning `Cropping stopped before every listed change's largest
  regions were cropped ...`: run the same call again, which reuses the frames and crops already
  made, or after `session_evidence_budget` crop in a new session).

A crop stop never makes the result `partial`: the status, the envelope `coverage`,
`partial_reason`, `resume` and `next_cursor` stay about the listing, which is whole. Cropping
never changes which changes a page lists. A crop takes one evidence slot for its record and one
for its image unless it repeats an earlier one, so `--crops` adds up to 32 slots a call; with
crops on every page a session holds about 50 to 110 changes. The second region is often a few
pixels of codec noise, and its crop then shows almost nothing. Without `--crops` no crop is
made and neither `crops` nor any crop member is present: the answer is byte for byte the one
without the option. The cursor is bound to `--crops`, so pass it again with `--cursor`.
Example [`changes.crops.json`](../../schemas/v1/examples/changes.crops.json).

**Coverage.** `coverage` is the index's for the range, the same shape and rules as `candidates`
(`searched_range`, `analyzed`, `gaps` with `reason` and `dropped_candidates`, and
`ranges_truncated`); the changes a window's budget dropped are never listed, and its
`candidate_budget_exhausted` gap counts them. The envelope `coverage` is filled as for
`candidates`, with the part of the range a stopped page left unlisted (from `resume.from_us` to
the end of the searched range) added to its `gaps` and the stop's identifier after the gap
reasons. A result with any gap or a stop has status `partial` and exits 0, with the fixed
warning `Part of the requested range has no screen changes listed because ...` for gaps and
`The page stopped before its last change ...` for a stop.

**What it never claims.** What a change means: no "dialog", "typed" or "scrolled"; regions are
rectangles of pixels that differ, never interface elements, windows or text. That nothing else
changed: differences under the thresholds are not reported, and a cursor or one character is
often below the index's own 128x72 grid and never becomes a change. That nothing changed
between samples: the index samples at 2 Hz, so something that came and went within half a
second may be missing. When exactly it changed: only after `change_window.from_us` and at or
before `change_window.to_us`.

**Citing.** Cite a change by its before and after `evidence_id`s, which `handoff check` knows,
never by its `change_id`, which it does not (ADR 0034 section 10). The help, the guide and the
readable view say so.

**Evidence stream.** `changes --events jsonl` writes the page's frames as `frame_evidence`
evidence events (key `evidence_id`, in order of first use), then one `screen_change` evidence
event per change (key `change_id`, in time order), then one terminal event whose data
([`changes-stream-data.schema.json`](../../schemas/v1/changes-stream-data.schema.json), example
[`changes.events.jsonl`](../../schemas/v1/examples/changes.events.jsonl)) is the page without its
`changes` and `frames`, plus `record_count` (the number of evidence events), with the same
`status`, warnings and envelope `coverage` as `--json`. `screen_change` is a new value of an
evidence event's `record_type` (additive). Stream rules are those of `transcript get` (above).

**Failures** use existing codes only. `INVALID_ARGUMENT` for an empty or reversed range, a range
starting at or after the video's end, a rejected cursor (remediation: pass back only the
`next_cursor` of the previous page with the same session, `--from`, `--to` and `--limit`, or run
`changes` without `--cursor`), a cursor for a session with no visual index yet (remediation: run
`changes` without `--cursor` first), a video with no video stream and a closed or expired
session; `--limit 0`, `--limit 21` and a missing `--from` or `--to` are parse errors.
`MISSING_CAPABILITY` when FFmpeg or FFprobe is missing to analyse a window (the `candidates`
remediation) or to take a frame (the `frame get` remediation). `RESOURCE_LIMIT` when not even the
first change's frames fit the session (`frame get`'s remediation: retain the session, open a new
one with `ingest`) or a stored frame is over the decoder's 16,000,000 pixels or 64 MiB.
`INTEGRITY_FAILURE` when a stored frame no longer matches its digest or does not decode. `BUSY`
(with the remediation and `retry_after_ms` 2000 of the evidence commands), `DEADLINE_EXCEEDED`
and `CANCELLED` as for `candidates` and `frame get`, and `INVALID_SOURCE` or `UNSUPPORTED_SCHEMA`
as they do.

### P13 `handoff check`

`vsift handoff check [--file <absolute-path>] [--session <session>]` checks an agent's
draft report before it is sent (issue #213, [ADR
0023](../decisions/0023-r0-distribution-managed-installation-and-handoff-check.md)
decisions G and H). The `handoff` namespace and the command are new in v1 before the
first publication (decision H4; ADR 0008 note of 2026-09-30).

- **Input.** The whole draft report, from standard input or from the file `--file`
  names (an absolute path). At most 131,072 bytes (128 KiB) of strict UTF-8 are read
  (65,536 until `0.2.2`; #366 raised it so that a report of 70,000 characters or more,
  which reaches VSift whole through the PowerShell form, can be checked); a larger
  draft, bytes that are not UTF-8, or a relative, missing or unreadable file is
  `INVALID_ARGUMENT` (exit 2) with fixed-prose remediation, and nothing is checked.
  The agent skill passes the draft in exactly two literal forms, its one pipe or
  redirection exception: a quoted heredoc (`vsift handoff check --json
  <<'VSIFT_HANDOFF'` ... `VSIFT_HANDOFF`) or a single-quoted here-string piped in
  (`@'` ... `'@ | vsift handoff check --json`).
- **What is checked**, in order: the report has exactly one closed fenced
  `vsift-handoff` block of JSON (nesting at most 32 levels); a closed value written in
  another letter case is read as the schema's spelling and noted (`case_notes`), any
  other word is refused; the JSON follows `skills/vsift/handoff.schema.json`, the
  skill-owned schema the binary embeds unchanged; the rules of
  `skills/vsift/references/handoff.md` a schema cannot express hold (every cited `e`
  id exists and is unique, pixels are not claimed without image access, a claim that
  rests on evidence cites more than uninspected images, a resume card exists when the
  work was cut short and can continue and is at most 2 KiB, a finding's window does
  not end before it starts, given budget limits are the profile's unless
  `budget.overrides`); and the whole report's text holds no local path, drive letter
  or home folder, no live link and no raw hidden or control character. A citation no
  claim or instruction uses is a warning. The schema's patterns are ECMA-262 regular
  expressions, and `\s` in them is every ECMA-262 space: TAB to CR, every Unicode space
  separator, U+2028, U+2029 and the BOM. Up to `0.2.2` the check knew only ten of
  them, so a path written after, for example, a THIN SPACE (U+2009) passed (#387); the
  stricter check is a correction (the maintainer's decision of 2026-10-19).
- **`--session <session>`** also resolves every cited identity in that session's
  committed records: each citation's `segment_id` (any revision), `evidence_id` (with
  its citation type), a crop's `parent_evidence_id`, and the resume card's evidence
  and findings to verify; a `session.session_id` or `resume.session_id` the handoff
  names must be this session. The session is read only: it is not renewed and nothing
  is written. A session that is closed, expired or not found is a gap in
  `data.session.gap` (`session_closed`, `session_expired`, `session_not_found`), not a
  failure; the draft is still checked. A committed record that fails its integrity
  check is `INTEGRITY_FAILURE`. `data.session.resolved` says that the session was read,
  whatever the findings; the findings carry the verdict.
- **A citation's `clock_time` (0.3.0, [ADR 0029](../decisions/0029-time-anchoring.md),
  decisions 23 to 27).** Any citation may state the `clock_time` VSift returned for the
  item: `source` and `confidence`, any `clock_id` and `segment`, and its readings (`start`
  and `end` for a transcript segment, `at` for a frame or crop, either or both for audio).
  A reading holds `utc`, `local` or both, in VSift's exact form (the schema pins six
  fraction digits, `Z` on `utc` and none on `local`), and `utc_offset` only beside both.
  Without `--session` only the schema applies. With it, and an identity that resolved,
  the stated value is compared as exact text with what VSift returns for that item now,
  from the session's anchors now; `identities_checked` does not count it.
  - `source`, `confidence`, `clock_id` and `segment` are compared whole, null being the
    same as absent, so leaving out a `segment` VSift gives is refused. Each `utc`, `local`
    and `utc_offset` is compared only where it is stated.
  - **`clock_time_differs`:** a stated value is not VSift's, or the session has no anchor.
  - **`clock_time_not_an_instant`:** VSift's reading has `utc` null, and the draft states
    `utc` or `utc_offset`.
  - **`clock_time_may_be_stale`:** a stated value differs and the session's clock record
    has changed around the item: the selected anchor is `screen_clock_confirmed`, an
    accepted gap lies between the anchor and the item, or, for `segment`, the session has
    any gap. The check cannot tell a report that went stale from one that was wrong, and
    says neither. It is an error like the others: read the item again and cite what VSift
    returns now.

  A time in a claim's `statement` or the Markdown is not read
  ([L-245](../planning/known-limits.md#l-245)). A `handoff check` before `0.3.0` refuses a
  citation that has the member, as it does `category`.
- **Result.** Whenever the draft was read, the result is `complete` and the process
  exits 0 (decision H1), with `data` per `schemas/v1/handoff-check-data.schema.json`:
  `valid` (true exactly when `errors` is empty), `handoff_version` (`"1"`), `errors`,
  `warnings` and `case_notes` (at most 100 each; `truncated` says more were found),
  and `session` (null without `--session`; otherwise `session_id`, `resolved`, `gap`
  and `identities_checked`). The frozen example is
  `schemas/v1/examples/handoff-check.json`.
- **Findings never repeat the draft** (SEC-16): each is `pointer` (an RFC 6901
  pointer into the handoff built from the schema's own member names and array
  indices; an object's unknown member is reported at the object, with the allowed
  members), `line` (a 1-based line of the report, for block and report-text
  findings), `rule` (a closed identifier, listed in the schema), `allowed` (the
  schema's own values where the rule has them, such as a closed vocabulary, the
  defined members or a profile's limit) and `message` (fixed prose). A value that
  matches none of several shapes reports the shape its discriminator (a citation's
  `type`) names, or one error listing every allowed value.
- **The check is shared** with the trial grader (`vsift_contract::HandoffChecker`),
  so the command and the grader cannot disagree. Its schema validator implements
  exactly the JSON Schema features the handoff schema uses and refuses any other at
  compile time; a differential test holds it to a general validator.

### 0.3.0 `handoff finish`

`vsift handoff finish <session> [--retain <new-directory> [--include-source] | --close] [--file
<absolute-path>]` folds the skill's closing steps into one call (M5b, [ADR
0023](../decisions/0023-r0-distribution-managed-installation-and-handoff-check.md) note of 2026-11-09,
[ADR 0013](../decisions/0013-retained-bundle-publication.md) note of 2026-11-09). In the recorded
agent trials, `handoff check`, `session retain` and `bundle validate` (or `session close`) took three
to four round trips with no decision between them. Additive: a new command identifier,
`handoff.finish`, and a new data schema; `handoff check` is unchanged and stays read only.

- **Input.** The draft exactly as for `handoff check`: standard input (the skill's quoted heredoc or
  single-quoted here-string, now naming `handoff finish <session>`) or `--file`, at most 128 KiB of
  strict UTF-8; a larger draft, bytes that are not UTF-8 or an unusable `--file` are
  `INVALID_ARGUMENT` (exit 2) and nothing is checked or written. `--retain` with `--close`, or
  `--include-source` without `--retain`, is refused by the parser (`INVALID_ARGUMENT`, exit 2).
- **In order.** (1) The `handoff check` of the draft, with the session's committed records always
  resolved (as `--session` does; read only, never renewed). (2) With a write requested, the draft's
  `lifecycle.action` must state it: `retained` for `--retain`, `closed` for `--close`. Without a write
  nothing is compared. (3) Only when the draft has no error and (2) holds, at most one write, through
  the same engine call as the standalone command: `--retain` exactly as `session retain --output`
  (a new owner-private directory, manifest last, revalidated before success: that revalidation is
  `bundle validate`'s check), `--close` exactly as `session close`.
- **Result.** `complete` (exit 0) with `data` per `schemas/v1/handoff-finish-data.schema.json`:
  `finished`, `stopped_at`, `requested` (`check`, `retain`, `close`), `check` (the `handoff.check`
  data, `session` never null), `lifecycle` (`stated` and `requested`, closed words only, and
  `agrees`), `retain` (`session retain`'s data, or null), `bundle_validated` (true exactly when it
  retained) and `close` (`session close`'s data, or null). The envelope's `lifecycle` is `retained`
  after a retention and the session's after a close. The frozen example is
  `schemas/v1/examples/handoff-finish.json`.
- **A stop before any write is an answer, not a failure** (decision H1): `stopped_at` `draft` (the
  check found errors) or `lifecycle` (the action disagrees) is `complete`, exit 0, `finished` false,
  and nothing is written: no bundle directory exists afterwards and the session is not closed.
  **Scripts test `data.finished`, not the exit status, before relying on a write.** The human output's
  first line says so plainly ("Not retained: the draft did not pass (3 problem(s)) ...").
- **A write that fails is the standalone write's failure.** After a passing draft, `--retain` to a
  folder that exists answers `INVALID_ARGUMENT` (exit 2) as `session retain` does, an open revision
  `BUSY`, a disk `STORAGE_IO` (exit 7); with a write requested, a session that is not found, closed
  or expired answers exactly as `session retain` or `session close` would on it. No new failure code.
  An interrupted retention leaves what `session retain` leaves (ADR 0013).
- **Without a write** the command is `handoff check --session`: a session that is not found, closed
  or expired is `check.session.gap`, not a failure, and `finished` is the draft's verdict.
- **One write per call** ([L-253](../planning/known-limits.md#l-253)): retaining and then closing
  takes `handoff finish --retain`, then `session close`.
- **The skill** classes it `free`; `--retain` is `explicit` exactly as `session retain` is, and only
  to the new directory the user named. Its REPORT state shows the POSIX form; `commands.md` shows both
  forms. A run that opened no session keeps `handoff check`.
- **Tests.** `handoff_finish_contract` (the frozen example; every published shape validates; forged
  shapes are refused), the `finish` unit tests of `vsift-contract` (the lifecycle rule; a draft with
  errors stops first; only closed words are published), the human renderer's tests (the first line of
  each stop) and `handoff_finish_cli_contract` through the binary (without a write it answers as
  `handoff check --session` for an open, missing, closed and expired session; a retention in one call
  that `bundle validate` agrees with; a `draft` or `lifecycle` stop writes nothing; a failed retention
  and a write on an unavailable session answer as the standalone write; a close; conflicting flags).

### 0.3.0 `handoff skeleton`

`vsift handoff skeleton <session> --question <text>` prints a handoff that is valid but states
nothing yet, written by VSift from the session's records ([ADR
0038](../decisions/0038-ai-integration-without-mcp.md) section 1). It exists because an agent that
built the handoff JSON from a text template, and filled the template in with a case-insensitive
search and replace, corrupted the JSON without any error: the replace also rewrote member names
that spelled the placeholder. The skeleton removes the template. Additive: a new command identifier,
`handoff.skeleton`, that the schemas' pattern already admits.

- **Input.** An open session and the user's question in the agent's own words. The question must
  pass the handoff schema's rule for `question` (1 to 500 characters of plain text on one line, no
  link, local path or hidden character); otherwise the result is `INVALID_ARGUMENT` (exit 2) with
  fixed-prose remediation. A session that is closed, expired or unknown fails as a transcript read
  of it does; nothing is written.
- **Result.** `complete`, with `data` per `schemas/v1/handoff-skeleton-data.schema.json`:
  `handoff_version` (`"1"`), `handoff` and `fill`. `handoff` is a complete handoff v1 that validates
  against `skills/vsift/handoff.schema.json` and passes `handoff check`, also with `--session`
  naming the same session: `status` `insufficient_evidence`, the `question` as given,
  `capabilities.image_access` `unavailable` (the agent changes it only after its own image check)
  and `capabilities.transcript_basis` from the session's newest transcript revision
  (`supplied_transcript`, `local_asr`, `mixed`, or `none` without one), `session` with `session_id`,
  `source_id` and, when there is a transcript, `revision_id`, empty `claims`, `citations`, `gaps`
  and `untrusted_instructions`, and `lifecycle.action` `left_open`. The revision is the one a plain
  `transcript get` reads: while a background transcription runs, its open revision (ADR 0033), so
  the skeleton names the revision the agent's reads cite. `fill` lists, as RFC 6901
  pointers into `handoff`, the members only the agent can supply. The frozen example is
  `schemas/v1/examples/handoff-skeleton.json`.
- **Read only.** The session is not renewed and nothing is written. Without `--json` the command
  prints the ready fenced `vsift-handoff` block and the members left to fill in.
- **The skill** classes it `free` (`skills/vsift/references/commands.md`) and its handoff page says
  to write the JSON whole or start from the skeleton, never by search-and-replace on a template.
  `vsift --help` names it in the typical investigation's step 6, for an agent with no skill.
- **Tests.** `handoff_contract` (the frozen example; the skeleton validates against the skill's
  handoff schema and passes the check), the `skeleton` unit tests of `vsift-contract` (every
  transcript basis; a refused question is the caller's error) and `handoff_cli_contract` through the
  binary (a seeded session's skeleton passes `handoff check --session` unfilled and leaves the
  session's status unchanged; a refused question; a closed or unknown session; the human block) and
  `growing_read_cli_contract` (while a job publishes an open revision, the skeleton names the revision
  `transcript get` cites, and a handoff citing that read passes `handoff check --session`, also after
  the next part).

### 0.3.0 `skill install`, `skill status` and `skill show`

The `skill` namespace ([ADR 0038](../decisions/0038-ai-integration-without-mcp.md) section 3) puts the
agent skill where AI coding clients look for it, in one command. Additive: three command identifiers
(`skill.install`, `skill.status`, `skill.show`) the schemas' pattern already admits; no new failure code.
The skill is embedded in the binary at build time (`vsift_contract::SKILL_FILES`, held equal to
`skills/vsift/` by a test), so what is installed is what this release was built and tested with.

- **`vsift skill install --client <client> [--client ...] [--project <folder>] [--replace]`.** `<client>`
  is `claude-code` (`.claude/skills/vsift/`) or `codex`, `copilot`, `cursor`, `gemini-cli`, `opencode`,
  `goose` or `amp` (`.agents/skills/vsift/`), below the home folder (`USERPROFILE` on Windows, `HOME`
  elsewhere) or below `--project`, which is canonicalised and must already be a folder (otherwise
  `INVALID_ARGUMENT`). Each folder is written once, in the order `.claude`, `.agents`. Per folder:
  nothing there is `installed` (staged in a fresh `.vsift-skill-stage-*` folder beside it, every file
  read back and compared, then renamed into place); this release's skill byte for byte is `unchanged`;
  a different `vsift` skill (its `SKILL.md` front matter names `vsift`) or a link is `refused` without
  `--replace` and `replaced` with it, as a swap: the old folder or link is renamed aside under a
  `.vsift-skill-old-*` name, the staged folder renamed into place, and only then the old one removed (a
  link only as a link); if the second rename fails the old one is renamed back. A file or a folder that is
  not a `vsift` skill is always `refused` (`not_vsift`), as is a place whose `.claude`, `.agents` or
  `skills` folder is a link or not a folder (`parent_not_folder`). No step follows a symbolic link or a
  junction. `data` per `schemas/v1/skill-install-data.schema.json`: `scope` (`user` or `project`),
  `skill_digest` (SHA-256 over the skill's files) and one entry per folder with its `layout`, its `path`
  relative to the base, the `clients` that read it, `outcome`, `replaced` and `refusal`. **Any refusal
  makes the result `failed` with `INVALID_ARGUMENT`** (exit 2; the planner's D3, as ADR 0037 refuses an
  existing output), the data kept as the failure's data and a remediation naming `--replace`; other
  folders of the same call keep their outcome. A disk failure is `STORAGE_IO`, a written file that does
  not read back `INTEGRITY_FAILURE`; the failed folder holds what it held. No result names an absolute
  path. The frozen example is `schemas/v1/examples/skill-install.json`.
- **`vsift skill status [--project <folder>]`**, read only: per folder its `state` (`absent`, `current`,
  `different`, `link`, `not_vsift`, `parent_not_folder`), and `files`, the skill's file names. Schema
  `skill-status-data.schema.json`, example `skill-status.json`.
- **`vsift skill show <entry>`** prints one text file of the embedded skill (`entry` and `text`; schema
  `skill-show-data.schema.json`, example `skill-show.json`). `<entry>` is a manifest name as `skill status`
  lists it; a path, a folder, a name with `..` or the PNG is `INVALID_ARGUMENT`, and nothing on the disk is
  read. Without `--json` it prints the text.
- **The skill** classes `skill install` `never` and `skill status` and `skill show` `free`.
- **Tests.** The domain catalogue and install decision (`agent_skill` tests), the use case over a fake
  (`vsift-application`), the filesystem folders (`skill_folders` tests: create, different, foreign,
  swap, a folder that appeared, a link and a linked parent on Unix, a parent that is a file, the project
  folder), the embedded skill equal to the folder and `show` refusing paths (`vsift-contract` unit
  tests), the frozen examples (`skill_contract`), and through the binary with a temporary home
  (`skill_cli_contract`: two clients sharing a folder, unchanged, refused and replaced, a foreign folder,
  `--project`, `show` refusing `../`, an absolute path and the image, the human text).

### P13 `setup install`

`setup install --plan <saved setup plan --json result> --accept-plan <its plan_digest>
[--artifact-dir <absolute folder>]` applies an accepted plan on Ubuntu 24.04 x86-64
([ADR 0023](../decisions/0023-r0-distribution-managed-installation-and-handoff-check.md)
§3; implemented in P13 PR 4). It never prompts, elevates or waits, and it downloads
only the reviewed publisher artifacts of the compiled catalogue.

**Before anything changes**, in this order: the saved plan must be a strict,
unmodified `setup.plan` result (`INVALID_ARGUMENT` otherwise; since #394 an `error`,
`coverage` or `lifecycle` member that is not `null` is refused while the file is decoded,
with the same code and remediation; an unreadable file is `STORAGE_IO`); `--artifact-dir` must be absolute (`INVALID_ARGUMENT`); a host whose
target has no qualified catalogue has nothing to accept (`INVALID_ARGUMENT` with the
manual `setup configure` path, and nothing is created); the plan is rebuilt from the
machine as it is now, must equal the saved plan, and the digest must accept it
(`INVALID_ARGUMENT` naming `setup plan --json` to run again, and nothing is created);
the managed root's install guard is taken and **never waited for**: a guard another
installation holds is `BUSY` (exit 4, `retry_after_ms` 30000), and a root that cannot
be created or proved private is `STORAGE_IO` with the manual path; under the guard the
plan is rebuilt and accepted once more, with the same answer if the machine changed in
between. Until `0.3.0-rc.2` the guard came before the first check, so a refused plan
left the empty managed root (its marker and lock file) behind, and a stale plan met
while another installation ran was `BUSY`. The plan is rebuilt twice, so tools that
never answer can hold the install up to twice the tool checks' shared deadline (30
seconds each time).

**The transaction** installs the plan's components in its order: `ffmpeg_ffprobe`,
then `whisper_cli`, then `whisper_model`. A component whose reviewed version is
already selected is `already_current` and is not fetched. Every other one is:

1. downloaded from its reviewed publisher over HTTPS (or, with `--artifact-dir`,
   imported from the folder's regular file named as its reviewed URL ends), with the
   exact reviewed size and SHA-256 checked as the bytes arrive, into a private stage;
   there is no resume: an interrupted download is discarded and a rerun restarts it at
   byte zero, no `Range` header is ever sent and a partial `206` is refused;
2. extracted (only the reviewed selection) and its runtime prepared;
3. smoked (the reviewed banners, the F01 media fixture and the speech fixture; the
   whisper.cpp CLI and the model are smoked together when both are installed);
4. published as an immutable version and selected atomically.

Each component activates on its own. The first failure stops the transaction; the
components after it are reported `failed` with reason `blocked` and are not fetched.
Components activated before the failure stay active, and **running the same command
again continues from the first component not yet current**. Ctrl-C (the command is
long-running) cancels it, discards the stage in progress and keeps what is active. A
version in use by a running job is never removed or replaced in place.

**Result.** `data` ([`setup-install.schema.json`](../../schemas/v1/setup-install.schema.json),
examples [`setup-install.json`](../../schemas/v1/examples/setup-install.json) and
[`setup-install.failed.json`](../../schemas/v1/examples/setup-install.failed.json)) has
`catalogue_revision`, `source` (`publisher` or `artifact_directory`), `next_step`
(fixed prose) and one entry per plan component with `component`, `version`, `status`
(`activated`, `already_current`, `failed`) and, for a failure, `step` (`download`,
`import`, `stage`, `smoke`, `activate`, or null for `blocked` and a cancellation
between components), `reason`, `failure_code` and, for a smoke, `smoke_check`
(`layout`, `banner`, `media_fixture`, `speech_fixture`, `recheck`); `stage` says what
cleanup did with its private stage (`discarded`, or `retained` with
`retention_reason` `ownership_unproved`, `unexpected_content` or `storage_failure`).
A component whose download finished before a cancellation reached the installation is
`failed` with reason `cancelled` (step null, its stage `discarded`), never `blocked`;
`blocked` follows only a failure that is not a cancellation.
A failed transaction is a failure result whose `error` carries the first failure's
code and a fixed-prose remediation, with the same `data` beside it, so a caller always
sees what is installed. Human mode lists the components on stdout and the error on
stderr.

**A tool the loader could not start** (since P14 PR 7, issue #256; example
[`setup-install.missing-library.json`](../../schemas/v1/examples/setup-install.missing-library.json)).
When a reviewed program fails its `banner` check and its own error output says, in the GNU loader's
fixed words, that a shared library is missing (as the reviewed whisper.cpp build does on a minimal
Ubuntu 24.04 image without `libgomp1`), the component also has `missing_shared_library`: the
library's plain file name (for example `libgomp.so.1`; at most 64 bytes, `lib`, a stem, `.so` and up
to three numeric version parts, with no path, space or punctuation). The program's output is
untrusted, so only a name that passes that check is taken, and nothing else of it is kept; any other
output leaves the field out. The `reason` stays `provider_failed` and the code `MISSING_CAPABILITY`
(2), so a reader of the earlier shape sees the same failure, and the field is absent otherwise,
including in every earlier release. The remediation names the library and what to do: for
`libgomp.so.1` the Ubuntu and Debian package `libgomp1` (`sudo apt-get install libgomp1`), then the
same `setup install` again; for any other library it says to install the package that provides it
and names no package, because none is known. Human mode adds `(missing shared library <name>)` to the
component's line.

Since P13 PR 6 the data also has `cleanup`: once the plan is accepted, under the install
guard and before anything is staged, the stages earlier runs abandoned are swept
(`stale_stages_removed`, `stale_stages_retained`: kept when nothing proves them VSift's
own); after the transaction, bounded cleanup keeps each component's selected version and
the one selected before it, and every version a running job holds, and lists each
version it handled in `versions` (`removed`, `in_use`, ...; see `setup remove`).

| First failure | `reason` | Code (exit) |
| --- | --- | --- |
| Download did not complete | `tls`, `redirect_policy` (outside the reviewed route, another host, credentials in the location, more than three), `http_status` (any status but one complete `200`, `206` included), `proxy_auth` (`407`), `offline` (no connection, a dropped or stalled body), `size` (a declared or received size that differs from the review) | `DOWNLOAD_FAILED` (7) |
| Bytes differ from the reviewed SHA-256, an imported file's size differs, or the verified contents or layout differ from the review | `digest_mismatch`, `size_mismatch`, `review_mismatch` | `INTEGRITY_FAILURE` (7) |
| The artifact folder lacks the file, or it is a link or not a regular file | `artifact_missing`, `artifact_not_regular_file` | `INVALID_ARGUMENT` (2) |
| Private managed storage failed (a full disk included); the previously selected version stays selected and usable | `storage` | `STORAGE_IO` (7) |
| The reviewed tools failed their compatibility smoke on this machine | the smoke's reason | `MISSING_CAPABILITY` (2); `CANCELLED` (6) for `cancelled`, `STORAGE_IO` (7) for `preparation` |
| Cancelled | `cancelled` | `CANCELLED` (6) |

No error carries a URL, header, server text, path or credential; the downloads use
the system proxy settings and send only the neutral user agent `VSift/0.1 managed
setup`. With `--events jsonl`, `progress` events come before the terminal event:
`fetching_artifact` (bytes of the artifact being downloaded or imported, with its
reviewed total) and `installing_components` (components of the plan finished).
Since `0.3.0` video and speech download side by side (ADR 0036 section 4), so the
`fetching_artifact` events of two artifacts can alternate; each event's `total` is
the reviewed size of the artifact it counts.

**Video and speech are independent parts** (since `0.3.0`, ADR 0036 section 4). The
media tools are one part; the whisper.cpp program and its model the other. Their
downloads and verifications run at the same time, one download per part at a time,
under the one install guard; activation stays one atomic step per component, video
first. A failure stops only its own part: a speech failure leaves video activated, and
a video failure no longer stops speech's download. When no working video tools are
selected once speech is downloaded, speech cannot be tested (its smoke decodes with
video tools): its components are reported `blocked` (unchanged meaning: not activated
because another component did not install), and its verified download is kept in the
managed root. The next install verifies the kept file again by its reviewed size and
SHA-256 before using it, discards it only if it no longer matches, and then tests and
activates speech without downloading it again; a kept download whose bytes the plan no
longer installs is removed by that install. The command's failure code stays that of
the first failed core component in plan order.

**Lookup** of every tool since P13 PR 4: a per-call path (`setup check --ffmpeg`
etc.), then the configured path, then the managed version `setup install` selected,
then the filtered `PATH`; the model: configured, then managed. A managed version is
used only when every file matches its manifest's size and SHA-256 and the selection
names the manifest's SHA-256; a version that does not is never run, and lookup falls
through to `PATH`. A job keeps the version it resolved in use for its whole life.

### P13 managed lifecycle (`setup list`, `rollback`, `remove`, `repair`)

Implemented in P13 PR 6 ([ADR 0023](../decisions/0023-r0-distribution-managed-installation-and-handoff-check.md)
§3 steps 5 and 6, and its PR 6 note). They work on every platform; where managed
installation is unavailable the managed folder is normally absent and they say so. None
of them creates the managed folder, prompts, waits or downloads. `<component>` is
`ffmpeg_ffprobe`, `whisper_cli` or `whisper_model`; `--version` takes a managed version
key (1 to 64 lowercase ASCII letters, digits, `.`, `_`, `-`, beginning and ending with a
letter or digit), and anything else is a rejected command line that is never echoed.

- **`setup list`** reads only (no lock beyond each version's shared use lock while its
  files are hashed): for each component, always in that order, its `selection`
  (`verified`: commands use it; `unverified`: the version is missing, does not verify or
  is being removed; `unreadable`; `none`), `selected_version`, `previous_version` and every
  published version with `state` (`verified`, `removal_interrupted`, `unverified` with a
  `fault`: `missing_manifest`, `invalid_manifest`, `changed_content`, `unexpected_entry`,
  `unreadable`), plus `managed_install`, `managed_folder` (`present`, `absent`) and the
  counts of abandoned stages a sweep would remove or keep
  ([`setup-list.schema.json`](../../schemas/v1/setup-list.schema.json), example
  [`setup-list.json`](../../schemas/v1/examples/setup-list.json)).
- **`setup rollback <component> [--version <version>]`** takes the install guard without
  waiting (`BUSY`, exit 4, `retry_after_ms` 30000) and selects, in one atomic rename, the
  version the selection records as selected before (or the named installed version),
  only after it verifies against its manifest (and, for the recorded one, the manifest
  recorded); the replaced version becomes the new previous one, so a second rollback
  returns. `status` is `rolled_back` or `already_selected`
  ([`setup-rollback.schema.json`](../../schemas/v1/setup-rollback.schema.json), example
  [`setup-rollback.json`](../../schemas/v1/examples/setup-rollback.json)). Refusals
  change nothing: nothing installed, an unknown version or no earlier one
  (`INVALID_ARGUMENT`, suggesting `setup list`); a version that does not verify or has no
  manifest (`INTEGRITY_FAILURE`, suggesting `setup repair`). A job already running keeps
  the version it started with.
- **`setup remove <component> [--version <version>]`, `setup remove --stale-stages`**
  takes the guard the same way. With `--version` it removes one unselected version (the
  selected one is refused, `INVALID_ARGUMENT`); with a component alone it removes the
  selection first, then every version; `--stale-stages` removes the stages interrupted or
  failed installations abandoned and half-written selection pointers. Each version is
  reported `removed`, `already_absent`, `in_use` (a running job holds it: kept),
  `selected`, `unexpected_content` (an invalid manifest, a link, a folder or an unknown
  name: kept for the user) or `storage_failure`. When something asked for remains, the
  result is a failure with the same `data` beside the error: `BUSY` (retry 30000 ms) for a
  version in use, `STORAGE_IO` for kept content
  ([`setup-remove.schema.json`](../../schemas/v1/setup-remove.schema.json), examples
  [`setup-remove.json`](../../schemas/v1/examples/setup-remove.json) and
  [`setup-remove.failed.json`](../../schemas/v1/examples/setup-remove.failed.json)). Only
  positively identified content inside the managed folder is removed; a link is never
  followed; a version whose bytes changed is still removable. Source media and
  user-configured tools are never addressable.
- **`setup repair`** changes nothing and is always a complete result (exit 0): `status`
  (`nothing_installed`, `healthy`, `needs_repair`) and, in the order to apply them, each
  finding's `kind`, the component, version, count or fault concerned, a `fix` and
  `command`, the existing `vsift` command that applies it as an executable and argument
  array (`setup rollback ...`, `setup remove ...`), or `null` with fix `manual` for
  content VSift cannot prove its own, which the user deletes. A reinstall is always a new
  `setup plan` accepted with `setup install`
  ([`setup-repair.schema.json`](../../schemas/v1/setup-repair.schema.json), example
  [`setup-repair.json`](../../schemas/v1/examples/setup-repair.json)).

A managed store that cannot be proved VSift's own and private is `STORAGE_IO` for all
four. The commands are short: `--events jsonl` writes the terminal event alone, and an
interruption ends them with the operating system's default; every step is
crash-consistent (one rename per selection, removals and sweeps a rerun finishes).

### Optional components and archive formats (0.3.0, ADR 0032)

[ADR 0032](../decisions/0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md) adds **optional
components**: named groups of managed components that a plan installs only when asked. This release has three:
`online_links` (yt-dlp and the Deno runtime it needs, offered on Ubuntu 24.04 x86-64 and, since `0.5.0`, on Windows
x86-64 and macOS arm64), `ocr` (VSift's OCR
runner with its ONNX Runtime library, the two text models and their licence files, one component, `ocr_runner`,
offered on Ubuntu 24.04 x86-64, Windows x86-64 and macOS arm64) and `speakers` (sherpa-onnx's speaker-diarization
tool with its ONNX Runtime library, the pyannote segmentation 3.0 model and the `NeMo` `TitaNet` small model, three
components, offered on the same three systems). `0.4.0` adds a fourth, `speech_small` (a larger reviewed whisper.cpp
model, one component, `whisper_model_small`, offered on the same three systems; below).

**Each extra, its names (the planner's ruling on the Fable 0.3.0 review, P-3).** An extra has a person-facing
name on the setup door ([ADR 0036](../decisions/0036-the-setup-door.md)) and the catalogue's name everywhere else,
and its main managed component has a name of its own. The names are deliberate and stay as they are; this table is
the one place that relates them, and the 1.0 freeze statement points here. Public video pages are the first extra;
on-screen text (`ocr`) is the second and speaker labels (`speakers`) the third, and a story's group adds its rows.

| Where | JSON identifier | On the command line |
| --- | --- | --- |
| The setup door: plain `vsift setup` and `vsift setup --unattended`, and the `setup` result's `parts[].part` | `web_videos` | `--include web-videos` |
| The catalogue's group: `setup plan`, `setup install`, `setup check` (`optional_components[].name`), `setup list`, `setup remove`, `setup rollback`, and the `web_page` remediation of `ingest --url` | `online_links` | `--include online_links` |
| The managed yt-dlp inside that group (plan actions, the group's `installs`, `components[].component`), and a yt-dlp the user registered | `yt_dlp` (beside `js_runtime_deno`, or the registered `js_runtime`) | `setup configure yt-dlp` (`yt_dlp` is a hidden spelling) |
| The setup door for on-screen text: plain `vsift setup` and `vsift setup --unattended`, and the `setup` result's `parts[].part` | `on_screen_text` | `--include on-screen-text` |
| The catalogue's group for on-screen text: `setup plan`, `setup install`, `setup check` (`optional_components[].name`) | `ocr` | `--include ocr` |
| The managed OCR runner inside that group (plan actions `install-ocr_runner`, the group's `installs`, `components[].component`, `setup list`, `setup remove`, `setup rollback`), and the runner the user registered | `ocr_runner` | `setup configure ocr-runner` |
| The setup door for speaker labels: plain `vsift setup` and `vsift setup --unattended`, and the `setup` result's `parts[].part` | `speaker_labels` | `--include speaker-labels` |
| The catalogue's group for speaker labels: `setup plan`, `setup install`, `setup check` (`optional_components[].name`) | `speakers` | `--include speakers` |
| The three managed components inside that group (plan actions `install-speaker_diarizer` and so on, the group's `installs`, `components[].component`, `setup list`, `setup remove`, `setup rollback`) | `speaker_diarizer`, `speaker_segmentation_model`, `speaker_embedding_model` | `transcript speakers --diarizer`, `--segmentation-model`, `--embedding-model` for a tool or model of the user's own |
| The setup door for the larger speech model (since `0.4.0`): plain `vsift setup` and `vsift setup --unattended`, and the `setup` result's `parts[].part` | `larger_speech_model` | `--include larger-speech-model` |
| The catalogue's group for the larger speech model: `setup plan`, `setup install`, `setup check` (`optional_components[].name`) | `speech_small` | `--include speech_small` |
| The managed model inside that group (plan action `install-whisper_model_small`, the group's `installs`, `components[].component`, `setup list`, `setup remove`, `setup rollback`) | `whisper_model_small` | `setup configure-model --file` for a reviewed model file of the user's own |

A reader that maps the `setup` result's `web_videos` to `setup check`'s `optional_components` takes the rows above:
`web_videos` is the group `online_links`, which installs `yt_dlp` and `js_runtime_deno`, and `on_screen_text` is the
group `ocr`, which installs `ocr_runner`. The `ocr` group's one component is a whole archive of VSift's engine
release: the runner (the only executable), the ONNX Runtime library, the two models and the licence files, installed
flat beside the runner, which finds them there. `vsift ocr` uses the runner given with `--runner`, then the one
registered with `setup configure ocr-runner`, then the managed one, then one on `PATH`; `setup check`'s `ocr` row
reads the managed group only. `ocr_runner` and the `ocr` and `on_screen_text` names are additive (ADR 0032
decision G); a reader skips a value it does not know.

The `speakers` group is three components, because three publishers supply it: `speaker_diarizer` (the tool and the
ONNX Runtime library beside it, two files of sherpa-onnx's own release archive; the tool is the only executable),
`speaker_segmentation_model` and `speaker_embedding_model` (one raw model file each). They install as one part: a
failure of any leaves none of them active and the core and the other groups untouched. The plan's `speakers` entry
carries `terms_notice`, the attribution notice `TitaNet`'s licences require ([ADR 0031](../decisions/0031-speaker-labels.md)
decision 2); no licence file is installed beside the pieces ([L-226](../planning/known-limits.md#l-226)).
`vsift transcript speakers` takes each piece from its flag when given, otherwise from the managed install, and the
tool, last, from the filtered `PATH`; the models are never looked up there. `speaker_labels`, `speakers` and the
three component names are additive (ADR 0032 decision G).

**The larger speech model, `speech_small` (since `0.4.0`, [ADR 0017](../decisions/0017-local-asr-through-whisper-cpp.md) and
[ADR 0032](../decisions/0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md), notes of 2026-12-03).** The
fourth group is one component, `whisper_model_small`: the reviewed whisper.cpp `small` profile (`small`, `ggml-small.bin`,
487,601,967 bytes, about 800 MiB of memory while it transcribes; the maintainer's choice of 2026-12-03 over `small_q5_1`), one raw file from the same Hugging Face repository and revision as the `base_q5_1` pin, offered on all three
systems. It installs after the core, and its smoke runs the selected whisper.cpp with it on the reviewed tone. **When it is
installed, a transcription with no model of the user's own uses it in place of the core `base` model;** a model registered with
`setup configure-model` still comes first, a managed version that does not verify is passed over for the core model, and
`setup remove whisper_model_small` returns to `base`. `setup check`'s `local_asr.model.profile` names the model that would be
used, `local_asr.model.source` (since `0.4.1`) the tier it comes from, and the first transcription with it runs the local-ASR preflight for that profile (a pass recorded for `base` never stands
in for it). `speech_small`, `larger_speech_model` and `whisper_model_small` are additive (decision G); a revision transcribed with a
`small` profile records it in `model_profile`, which an earlier release reads as damage
([L-264](../planning/known-limits.md#l-264)).

**These values may grow, like decision G's names.** The model profile (`model_profile` in a revision's `local_asr` block and in
each local-ASR segment's `alignment.local_asr`, and `local_asr.model.profile` in `setup check`) and the `setup` result's
`parts[].part` are open sets: a reader skips or shows a value it does not know and never treats it as an error. `0.4.0` adds
`small`, `small_q5_1` and `larger_speech_model`, as `base_q5_1` was added to the profiles (ADR 0017, D6) and `web_videos`,
`on_screen_text` and `speaker_labels` to the parts in `0.3.0`. Only VSift's own stored records are strict: an earlier release
that reads a revision with a newer profile reports damage (L-264).

**Which model a revision used, segment by segment.** A revision's own run used one model, named in its `local_asr` block. A
spliced revision (a range retranscription, or the transcript after a `--first` window) also carries segments from the revision
it supersedes, and those may have been heard by another model, for example `base` before the larger model was installed: the
full view names each segment's model in `alignment.local_asr.model_profile`, from the revision that produced it, and marks it
`carried_from`. The brief view, `search` and the readable text show `carried_from` but not the model
([L-274](../planning/known-limits.md#l-274)). To have the whole transcript from the larger model, transcribe it again
(`transcript retranscribe` without a range, or `job start` on a new session).

- **`setup plan --include <name>`** (repeatable; an older release answers it as an unknown argument) adds the
  group's actions to the plan. The plan's additive `optional_components` array lists every optional component of
  the release on the desktop profile (only what is included on the worker profile), each with `name`, `status`
  (`included`, `not_included` or `unavailable` on this host), `installs` (its managed components in install order),
  a one-sentence `summary` to relay to the operator, `purpose`, `download_bytes` (`null` when unavailable),
  `licences`, `terms_notice` (`null` when none applies), `add_command` (the `vsift` command, as an executable and an
  argument array, that makes the plan with it; `null` unless not included), its own `actions` (only when included)
  and `next_step`. `operator_decision_required` is the instruction to whoever runs setup to tell the operator about
  each optional component and ask before accepting, or `null` when the plan neither offers nor includes one. The
  top-level `actions` stay the core's. An included group is part of the plan's intent and digest; a plan that
  includes nothing is digested exactly as before.
- **`setup install`** reads the included groups from the saved plan. The core installs first, as before: its first
  failure stops the installation, which fails with that failure's code, and every optional action is `blocked`.
  Then each included group installs as a part of its own (its pending components staged and smoked together); a
  group's failure stops only that group. **When every core component is installed and an optional component is
  not, the result is `partial` and exits 0**, with the warning `optional_component_not_installed: ...`. Only when
  the plan includes an optional component does `data` carry `core` (`ready` or `failed`), `optional_components`
  (each managed component of the included groups, in the shape of `components`) and `optional_groups` (per group:
  `name`, `status` `installed` or `not_installed`, the managed `component` that failed, its `reason` and
  `failure_code`, both `null` when it is installed, and fixed-prose `next_step` advice that says local
  investigation is not affected).
- **When the larger model is installed but a registered model comes first** (since `0.4.1`, story Q17): when
  `whisper_model_small` is `activated` or `already_current` and a model registered with `setup configure-model` that
  is not the `small` profile itself would be used instead, `setup install` adds the fixed-prose warning
  `larger_model_not_in_use: the larger speech model is installed, but transcriptions use the model registered with
  setup configure-model, which comes first; data.larger_model_not_in_use names that model and the step that
  switches.`, and `data` carries the additive `larger_model_not_in_use` object of `setup check`'s `local_asr` (the
  registered file's name only, its status and profile, `reason` `registered_model_first` and `next_step`). The
  warning never changes `status` or the exit code: the installation succeeded. When the optional-component warning
  is present as well, it comes first and this one after it. A failed result (a core component did not install)
  can still carry the object in its `data` when the larger model was installed, but has no warning: its error
  comes first. The readable output says the same in
  two lines after the model line, and `vsift setup --include larger-speech-model --unattended --json` gives the
  same `next_step` on its `larger_speech_model` part. The frozen example is
  `schemas/v1/examples/setup-install.larger-model-not-in-use.json`.
- **`setup check`** carries the additive `optional_components` array: every optional component of the release
  with `name`, `status` (`installed` with `components` and their versions, `not_installed` when it is offered here
  and not every part is installed, `unavailable`), `next_step` and `add_command` (on the desktop profile, when not
  installed). It never changes `status`, the local-video readiness. Each entry of `components` has `component`,
  `version` and, since 0.3.0 (ADR 0028 section 4.6), `source`: `managed` (installed from the reviewed catalogue;
  `version` is its catalogue version key) or `user_managed` (a yt-dlp or JavaScript runtime the user registered with
  `setup configure yt-dlp` or `js-runtime`; `component` is then `yt_dlp` or `js_runtime`, `version` is the first line
  of the file's own version output and `sha256` is the file's digest). A registered yt-dlp is used instead of a
  managed one and is what the check reports; a file that cannot be identified (it does not start, fails, times out
  or prints no version line) makes the group `not_installed` with a `next_step` that gives the reason in words and
  no `add_command`. A user-managed tool is not pinned or reviewed, and the check never echoes anything it printed
  but the version line. The registered files are identified within what is left of the deadline all tool checks
  share (30 seconds, up to 60 with `--timeout-seconds`), after the other tools; with nothing left a file is not
  started and the reason is `deadline`. A registered JavaScript runtime with no registered yt-dlp is listed apart, in
  `unused_components`, with a sentence in `next_step`: it runs only with a yt-dlp the user registered.
- **`setup configure yt-dlp|js-runtime --executable <path>`** (since 0.3.0) records the user's yt-dlp and the
  JavaScript runtime it runs (Deno only in 0.3.0) in a file of their own each, apart from the other selections, so
  an earlier release's configuration is untouched. `yt_dlp` is accepted as a hidden spelling, because `--include online_links` and the JSON results use the underscore; `js_runtime` is not accepted. Like every
  `setup configure`, it validates only that the path is an absolute regular file and runs nothing; the response
  names the dependency (`yt_dlp` or `js_runtime`) and what to do next. On Windows and macOS, where no managed yt-dlp
  is offered, this is the way to use public video pages. `ingest --url` of a page uses it (a later pull request).
- **Catalogues per target (ADR 0032):** Windows x86-64 (revision `windows-x86_64-2026-11-20-r4`) and macOS arm64
  (`macos-arm64-2026-11-20-r1`) each have a catalogue of FFmpeg and FFprobe, whisper.cpp and the model beside
  Ubuntu 24.04 x86-64's, so on all three every core dependency's `managed_install` is `catalogue_accepted`. The
  `target` is `windows_x86_64` or `macos_arm64`. On Windows and macOS, whisper.cpp, and on macOS FFmpeg, come from
  VSift's own engine releases: their actions' `publisher` is `VSift engine release`, `source_url` is a
  `github.com/smormah/vsift/releases/download/...` address and `source_code_url` the release page. Neither
  catalogue offers an optional component yet. A target's catalogue may still offer only some core components: a
  dependency whose component it does not offer is `manual_selection_required` in the plan, and its `setup check`
  remediation's `managed_install` is `unavailable_target` while the other dependencies' say `catalogue_accepted`;
  the model is planned only where a whisper.cpp can smoke it.
- **Archive formats:** a plan action's `format` gains `zip` (read by the bounded zip reader: stored or deflated
  entries, no Zip64, no links, no comments) and `tar_bz2` (one bzip2 stream).
- **Values that may grow (D3, the maintainer's decision of 2026-10-21).** The catalogue-content fields may gain
  values within v1: a plan action's `format`, `component` and `id`; an optional component's `name` and the
  managed components it `installs`; the `component` values of the managed lifecycle commands and of
  `managed_updates`; and the maximum number of actions an optional component carries. **Readers must not treat
  these as closed lists:** a value a reader does not know is a component or format it does not handle, and is
  skipped, not an error. New components appear only behind `--include`: a plan, install or check that includes no
  optional component names none of them. Every other v1 rule is unchanged (no member is removed or reinterpreted,
  and a published failure code stays).
- **A search hit's `match` may grow too (the maintainer's decision of 3 Dec 2026, beside D3).** `search`, `ocr
  search`, `search`'s `screen_text` member and `bundle search` may gain tiers within v1; `0.4.0` adds `part` (ADR
  0018's note of 2026-12-03), and the note of 2026-12-15 adds `word_start`, `inside_word` and `inside_number`. A
  reader treats an unknown value as a match it does not rank. Hits stay in rank order, so the page order itself
  is never in doubt. `total_hits_by_match` gains a member for each new value, so a reader must not treat its
  members as a closed list either.

### `watch`: `vsift <video>` (0.3.0, ADR 0037, first pull request)

```console
vsift ./meeting.mp4
vsift watch ./meeting.mp4 --output ./notes
vsift ./meeting.mp4 --json
vsift ./meeting.mp4 --keep ./kept-calls
```

**One action for a person with a recording
([ADR 0037](../decisions/0037-vsift-video-the-action.md)).** `vsift watch <video> [--output
<folder>]` writes a readable transcript, subtitles and the screen changes of a local video, beside it
or into `--output`. `vsift <video>` is the same command and the form people are shown. It is a front
over the engine's own operations (`ingest`, the `prepare` job of ADR 0033 in the watched mode, run in
this process, the transcript read, `candidates` and `frame get`), with no pipeline of its own. It is
for a person or a script; the skill classes it **never**, because it writes into the person's own
folder, and an assistant uses the session commands.

**The bare-argument rule (ADR 0037 section 2).** Before the parser runs, VSift looks at the first
argument that is not a global option (`--json`, `--events <format>`, `--session-root <path>`,
`--host-isolation <value>`, as `--name value` or `--name=value`; the value-taking set is read from the
parser's own definition):

1. a command name (any top-level command, `watch` and `setup` included) is parsed as before: a command
   name always wins, so a file named `setup` is watched with `vsift watch setup` or `vsift ./setup`;
2. an argument that starts with `-` is parsed as before;
3. an argument that names something that exists (by `symlink_metadata`, so a link is not followed
   here: a file, a folder or a link) is parsed as if `watch` stood before it, so `ingest`'s own
   refusals answer a folder (`SOURCE_IS_FOLDER`) or a link (`SOURCE_IS_LINK`), never "unknown
   command";
4. an argument that does not exist but looks like a path, with a separator (`/`, and `\` on Windows) or
   a last dot and one to five ASCII letters or digits (`meetng.mp4`), is parsed as `watch` too, so the
   answer is `ingest`'s "not found" (`STORAGE_IO`). **Text that holds a control or hidden character
   never looks like a path** and stays the parser's to reject, inert (SEC-T02);
5. anything else is parsed as before: `vsift serach` stays an unknown command (`INVALID_ARGUMENT`,
   command `parse`).

The rule only inserts the word: it never reorders, rewrites or echoes an argument, and a rejected line
is still reported as command `parse`.

**What it does, in order.** It refuses a source that is not a regular file with `ingest`'s own answer
before anything else. It then checks, without running any tool, that video tools and speech
recognition are configured (`MISSING_CAPABILITY` and the existing remediation otherwise); derives the
output names; claims every one of them by exclusive creation; ingests the video into a new session;
records the session's `prepare` job in the watched mode and runs it in this process, with ADR 0033's
live line on a terminal; reads the sealed transcript and the screen changes; writes the files and the
frames; and closes the session. A refusal before the job leaves nothing beside the video, and a failure
after it releases every name it claimed, never a file it did not create.

**The outputs.** For `meeting.mp4`, the stem is `meeting` (the name without its last extension):

| Output | What it holds |
| --- | --- |
| `meeting.txt` | A header (the video's name, VSift's version, the UTC time to the minute, "local speech recognition", a line saying it is a machine transcription to check against the recording, the video's full SHA-256, and the transcript revision and session ids with a note that the run closed the session), then one line per segment, `[HH:MM:SS] text`. A part that was not transcribed appears in time order as `[HH:MM:SS-HH:MM:SS] (not transcribed: <reason>)`; a video with no sound track says so in place of the lines. Since `0.4.0` (#678) a line that a read flags as suspected repetition ("A stretch of suspected repetition", under P07) ends with `   (repeated again and again: the speech tool may have invented this; listen before quoting it)`; the subtitles carry no mark, and the result's status and outcome do not change for it. |
| `meeting.srt` | SubRip subtitles, one cue per segment, no header and no ids. A cue's text is one line, never holding a blank line or the `-->` arrow. Not written for a video with no sound track. |
| `meeting-vsift/` | One PNG per written frame, named by its time (`00-01-12.480.png`), and `screen-changes.txt`: a header (the video's SHA-256, the visual index revision and session ids), then every screen change with its time, frame file (or `no frame (evidence room)` when the frame bound or the session's evidence room left it without one), candidate id, frame evidence id and the frame's SHA-256. |

- **Text is written in display form**, hidden and control characters made visible, as the readable
  views show it: transcript text and the video's name are untrusted.
- **Frames:** at most 180 (L-234), and never more than the session has room for: each frame is a `frame
  get`, which takes two of the session's 384 evidence slots, and the room is measured before the first
  frame. Above that, the frames written are spread evenly over the video and the list marks the rest.
  Should the session still refuse a frame for room, the frames stop there, every change stays listed, and the
  run ends `partial` with `frames_stopped_for_room` (it never fails for lack of room). **A frame refused
  because other work held the machine's capacity** (another VSift command on the same root, or the session for
  longer than a commit waits) **is skipped** and the next one taken: the run ends `partial`, with
  `frames_skipped_for_capacity` counting the changes left without a frame; any other frame failure still fails the
  run (0.3.0, Fable review C-2; ADR 0037, note of 2026-11-11). Each frame is copied from the session's content-addressed artifact and checked
  against its SHA-256 (`INTEGRITY_FAILURE` if it differs; nothing is kept). The list holds the changes
  `candidates` returns, so a change its per-window budget left out is not listed.
- **Four hours:** screen changes are found in the first four hours only (L-235); the list and the
  result say so.
- **Ids and hashes.** The hashes outlive the session: anyone can check the video's SHA-256 and each
  frame's with any hashing tool. The `trv_`, `vix_`, `vcd_` and `evd_` ids name items of the session the
  run closes: they say which run made the files, and cannot be looked up afterwards (L-236).
- **Names.** A name that would exceed the system's component length is shortened at a character
  boundary (then a player no longer pairs the subtitles with the video, and the finish screen says so);
  on Windows trailing dots and spaces are trimmed. A video name that is not Unicode text, or that has
  nothing before its extension, is refused before any work.
- **Permissions.** The outputs take the folder's ordinary permissions, unlike a retained bundle (ADR
  0013): a person writes them to share. Beside the video they are as exposed as the video itself.

**Never overwriting.** Each output is claimed by exclusive creation before any work; if a name is taken
nothing is written or copied. **`--output <folder>`** is an existing folder or a new one whose parent
exists (created, never with its parents), refused when it lies inside the session root or the managed
root, which VSift cleans automatically. A new folder is judged before it is created, and a root that does not exist
yet is judged by its configured path, so a refusal leaves no folder behind (since 0.3.0, H3). Refusals reuse existing failure codes; each carries one fixed
remediation that names the kind of output, never a file name (L-071):

| Refusal | Code | Remediation (summary) |
| --- | --- | --- |
| The transcript, subtitles or screen-change folder name is taken | `INVALID_ARGUMENT` | `The transcript file (.txt)` (or `subtitles file (.srt)`, `screen-change folder (-vsift)`) `VSift would write beside the video already exists, and VSift never replaces` it. `Move it away, or write elsewhere with --output <folder>.` |
| Another VSift run of the same video is writing these files right now (its job is owned by a live process; since 0.3.0, H3) | `INVALID_ARGUMENT` | `Another VSift run is writing these files right now, and VSift never takes over a run that is still working; nothing was changed. Wait for it to finish, or stop it and run the same command again to continue it, or write elsewhere with --output <folder>.` |
| The folder refuses a write | `STORAGE_IO` | `VSift could not write its files into the folder (...). Choose a folder you can write to with --output <folder>.` |
| `--output` inside VSift's own folders | `INVALID_ARGUMENT` | `--output names a folder inside VSift's own folders, which VSift cleans automatically. Choose another folder.` |
| `--output` not usable as a folder | `INVALID_ARGUMENT` | `--output takes a folder: an existing one, or a new one whose parent folder exists.` |
| The video's name is not Unicode, or has nothing before its extension | `INVALID_ARGUMENT` | `... so VSift cannot name its files after it. Rename the video, then run it again.` |
| `--keep`: the name is taken in that folder | `INVALID_ARGUMENT` | `A recording of this name is already kept in that folder, and VSift never replaces it. Keep this one in another folder with --keep <folder>, or rename the video.` |
| `--keep` not usable as a folder, or not on a local drive | `INVALID_ARGUMENT` | `--keep takes a folder on a local drive: an existing one, or a new one whose parent folder exists.` |
| `--keep` inside VSift's own folders | `INVALID_ARGUMENT` | `--keep names a folder inside VSift's own folders, which VSift cleans automatically. Choose another folder.` |
| `--keep`: the video's name cannot name a kept recording's folder | `INVALID_ARGUMENT` | `... (a Windows device name). Rename the video, then run it again.` |
| `--keep`: the folder refuses a private folder | `STORAGE_IO` | `VSift could not write a private folder into that folder (...). Choose a folder you can write to with --keep <folder>.` |
| A copied frame differs from its SHA-256 | `INTEGRITY_FAILURE` | `... so the run kept nothing. Run it again; if it happens again, report it.` |

Every other failure is the underlying command's, with its code and remediation (`ingest`'s source
refusals, `MISSING_CAPABILITY`, the `prepare` job's, `frame get`'s). No new failure code is introduced.

**Interruption, and run again (ADR 0037 sections 7 and 8, notes of 2026-10-29 and 2026-11-10).** Ctrl-C
leaves the job interrupted (`CANCELLED`, exit 6): the files keep their last update, marked `STOPPED`, and
the session is kept. The same command, while the session is kept, finds that job by the names its own
record claimed, takes the files over and continues it; an output of that run that has since been deleted
is claimed again and written whole. **Only a job no process owns is continued.** While another VSift
process runs the job (a second terminal, or an assistant's call repeated after a timeout), the same
command is refused with the `INVALID_ARGUMENT` row above and touches nothing: not that run's files, its
session or its job. The job store's ownership decides, also when the job is owned again between the
look and the resume.

**`--keep <folder>`: keep the recording for later search (ADR 0037, amendment of 2026-10-30).** A run whose job seals
writes one retained bundle (ADR 0013) to `<folder>/<name>`, after the outputs and before its session closes, so `vsift
bundle search <folder>` finds it. `<name>` is the stem, each `:` made `-`. The folder is an existing one or a new one whose
parent exists, and the same folder takes every recording; the bundle is owner-private, and the video is not copied in. On-screen
text is not read, because the action does not run `ocr`: `bundle search` says so per recording. The name is checked before any
work and not held during the run; nothing is ever replaced (L-244).

- **A bundle that cannot be written.** The outputs stand and the session is left open: `kept.state` is `not_kept` with
  `kept.failure_code`, `session_closed` is false, `outcome` is `partial`, and a fixed warning gives the `session retain`
  command. The envelope's status is `partial` (exit 0), with the coverage reason `not_kept`, as for every partial of
  `watch` (below).
- **A job that did not seal keeps nothing.** A run stopped by Ctrl-C, or failed before the seal, writes no bundle.
- **A failure after the seal** (a final write refused, a frame that failed) still writes the bundle, because it does not
  need the outputs, and the session closes only once the bundle is committed. The failure keeps its own code and
  remediation, the remediation's last words say what became of the bundle, and `data` holds `session_id`,
  `session_closed` and `kept` ([`watch-failure-data.schema.json`](../../schemas/v1/watch-failure-data.schema.json)).
  This is the only failure of `watch` that carries `data`; every other failed `watch` has `data` null.
- **Run again.** The option is not recorded in the job: the run that finishes does what its own command line says, so
  adding, dropping or changing `--keep` on a rerun continues the job and keeps as that line says.

**The answer** ([`watch-data.schema.json`](../../schemas/v1/watch-data.schema.json), example
[`watch.json`](../../schemas/v1/examples/watch.json)): command `watch` (also for `vsift <video>`),
status `complete`, or `partial` when the run left a gap (exit 0 either way), and `data` with `source_id`, `session_id`, `session_closed`, `job_id`,
`duration_us`, `transcript_revision_id` (`null` with no sound track), `visual_index_revision_id`
(`null` with no picture), `outcome` (`complete`, or `partial` when `not_transcribed` holds a range,
`screen_changes_beyond_bound` or `frames_stopped_for_room` is true, `frames_skipped_for_capacity` is above 0, or `kept.state` is `not_kept`), `not_transcribed` (half-open
ranges in time order), `screen_changes_beyond_bound`, `frames_stopped_for_room`, `frames_skipped_for_capacity` (an integer), `names_shortened`, `outputs` (`transcript`, `subtitles`, `folder` and
`screen_changes`, each with its absolute `path`, its `name` in display form and its `sha256`, `null`
only for the folder), `changes_found` (every screen change the visual stream found), `changes_listed`
(the settled screens `screen-changes.txt` lists, each with its reason: the first frame, each screen once
motion settles, and a change at least 5 s after the one listed before it), and `frames` (each with
`time_us`, `candidate_id`, `evidence_id`, `path` and `sha256`, at most 180, for listed changes only), and `kept` (`null`
without `--keep`; otherwise `state`, `path`, `name` and `failure_code`). With `--events jsonl` the stream carries the
`prepare` job's progress events, then the terminal event with the same data.

**A partial run answers `status: partial` (the planner's ruling on the Fable 0.3.0 review, P-2; amending ADR 0037's
implementation note of 2026-10-28 before `watch` first shipped).** As for every other reader of the contract, the
envelope's `coverage` is `truncated` whenever `data.outcome` is `partial`, so a reader that follows the exit rule
alone never takes a gap for a whole result: `gaps` lists the ranges not transcribed as `<from_us>-<to_us>` (the first
100; `data.not_transcribed` holds them all) and `reasons` names each kind of gap, in this order: `untranscribed_range`
(and `gap_list_truncated` past 100 ranges), `screen_changes_beyond_bound`, `frames_stopped_for_room`,
`frames_skipped_for_capacity` and `not_kept`. A
complete run has `coverage` `{"truncated": false, "gaps": [], "reasons": []}`. The exit status is 0 either way
("complete or supported partial"), and the readable view is unchanged.

**The readable view** writes ADR 0033's live line on standard error while it works (terminal only),
then on standard output the finish screen: `Done: HH:MM:SS of video`, one line per output, a line per
range not transcribed, a line when screen changes stop at four hours or the names were shortened, with
`--keep` a line for the kept recording or the words of a failed one with the `session retain` command, that
each file names the video's SHA-256, and last `More: vsift watch --help`. Like all readable text it is
unstable and not for parsing.

## Output protocol

Human output (without `--json` or `--events`) is readable terminal text on stdout.
**Human text is unstable and not for parsing:** its wording and layout may change in
any release, and it is not part of v1. Agents and scripts use `--json` (the agent
skill requires it) or `--events jsonl`. In `--json` mode stdout contains
exactly one complete v1 result plus a newline. In `--events jsonl` mode each stdout
line is one bounded v1 event and exactly one terminal event ends the stream; for
`transcript get`, `search`, `candidates`, `changes`, the frame commands, `crop` and `audio`
evidence events precede it (see "Evidence stream", "P08 transcript search", "P08 visual
candidates", "P09 frames", "P09 crops and audio clips" and "0.3.0 `changes`" above);
`transcript retranscribe` and `job resume` write `progress` events before it, each as
it happens (P11 PR 1); every other command writes the terminal event alone. The
terminal event's `sequence` is always the number of events before it. stderr is
reserved for bounded, sanitized diagnostics and is never required to parse a result.

Output limits apply before writing:

- result: 1,048,576 bytes including the trailing newline;
- a `progress`, `lifecycle` or `result` event line: 65,536 bytes including the
  trailing newline (P11);
- diagnostic: 4,096 bytes including the trailing newline, per line; a human failure
  on stderr is at most 65,536 bytes (P13 PR 2a);
- provider detail shown by `setup check`: 240 bytes.

ANSI, OSC, newlines, and other control characters from untrusted providers are
replaced in human diagnostics, and since P13 PR 1 hidden characters (the set of
`display_text`, such as bidirectional controls and zero-width characters) are shown as
`<U+XXXX>` notation there. A closed stdout is an I/O failure with exit 7; a
closed stderr cannot make an otherwise complete result fail.

### Human-readable text (P13 PRs 2a and 2b)

Without `--json` or `--events`, every command prints readable text (unstable and not
for parsing, above). Every human result and failure is written through one builder
(`crates/vsift-cli/src/human/`, `TerminalText`), whose rules hold for every command:

- **No control character** but the line breaks it writes itself: any other (C0, `ESC`,
  `DEL`, C1, and a line break inside a value) becomes U+FFFD, so no ANSI or OSC
  sequence and no forged line can reach the terminal. There is no colour and no OSC-8
  link, and no TTY detection: the text is the same when piped.
- **No hidden character:** each is written as `<U+XXXX>`, the rule of `display_text`.
- **Identifiers are never cut.** A long line of untrusted text continues on the next
  quoted line; no line exceeds the diagnostic budget, and a result stays within the
  result budget (or fails like an oversized `--json` result, exit 7).
- **Evidence is labelled untrusted** and quoted only from `display_text` and
  `display_label`, each line after the prefix `  | `, which no other line has. Raw
  `text`, `original_text`, a speaker's `label` and the query's terms are never printed
  (the query's terms are counted).
- **A delivered path stands alone.** Each `files[].path` of `frame get`, `frame
  neighbours`, `frame burst`, `crop` and `audio` is written whole, never cut, on a line
  of its own (after four spaces) under its item and its `File (<media type>):` label,
  so it can be copied. A path in Windows' extended-length form (`\\?\C:\...`, L-016) is
  followed once by a note: some programs refuse the form, PowerShell's `Copy-Item
  -LiteralPath '<path>' <destination>` copies the file out, and a `--session-root` of
  at most 125 characters gives plain paths. A path holding a control or hidden
  character (the session root is the user's choice) is shown with the same
  replacements as any value and flagged, and one longer than 4,000 bytes is replaced
  by a statement; both notes name `--json` for the exact text. The JSON form of every
  path is unchanged.
- **A failure** goes to stderr, stdout staying empty: `Error: <message> (<CODE>)`,
  then for each remediation `Fix: <summary>` and, when it suggests one, `Run: vsift
  <arguments>` (fixed words and validated identifiers), then `Affected: <ids>` and
  `Retry after: <ms> ms` when present. The same facts as the `--json` error, in the
  same order.

PR 2a rendered `setup check`, `setup plan`, `setup configure`, `setup configure-model`,
`ingest`, `session list/status/renew/close/retain/clean/init-workspace`, `transcript
get`, `transcript retranscribe`, `search`, `bundle validate`, every failure and
rejected command lines; `bundle search` (0.3.0) renders its hits, then every recording's coverage. PR 2b renders `candidates` (the index, the analysed ranges and
typed gaps, then each candidate's time, span, reasons and change), `changes` (0.3.0: the
same index and coverage, then one line per change with its time, kind and regions as `x,y
wxh`, its before and after frames with their files, and how to cite it), `frame
get/neighbours/burst` and `crop` (the request, the burst plan or the neighbours' stops,
each selection's requested and actual time, then each item with its image facts and
file), `audio` (the same for the clip), `job status` and `job cancel` (the job's state,
range, checkpoints, result or last failure, and `job resume <job>` when it can be
resumed) and `job resume` (the job, then its retranscription as `transcript
retranscribe` shows it). PR 5 renders `handoff check` (the verdict, the session
check, then each finding's pointer or line, rule, fixed prose and allowed values; a
finding holds no draft text). PR 6 renders `setup list` (each component's selection and versions), `setup rollback`, `setup remove` (each version handled, the sweep) and `setup repair` (each finding's fixed prose and a `Run:` line with its command), and `setup install` also shows its cleanup. A command that completes without a renderer is a defect
and fails `INTERNAL`; human mode never prints the JSON document.

**The readable `setup check` (since `0.3.0`).** The readable answer is written for a person opening VSift for
the first time; the JSON is unchanged, and so are the exit statuses. It has a header, then a table with one row
for video (FFmpeg and FFprobe, named together), one for speech (whisper.cpp with its model) and one for each
optional component, always shown, with the columns *Part*, *Status*, *Uses* and *What it's for*. Under it come
the updates the catalogue offers (`Update available: <component> is on <version>`, then the same step as the
JSON's `managed_updates[].next_step`), one sentence on where the person stands, the sentences that explain a
tool that is not simply missing, and last the line `Next: ...` with the one step.

- **Ready means the work can be done.** Video is `ready` when FFmpeg and FFprobe answer. Speech is `ready` only
  when whisper.cpp answers, the registered model is a reviewed one and the local-ASR check passed. The answer
  says `Setup complete: video and speech both work.` only then; otherwise it says `Your setup isn't complete:`
  and names what is missing. Tools that answer with no model registered are `model missing`.
- **Statuses:** `ready`, `not set up` (not found), `not working` (found, failed its probe), `no answer` (found,
  and no answer in time or not tried before the deadline), `model missing`, `model unreadable`, `unknown model`,
  `test failed`, `waiting for video`; an optional component is `added`, `none added` or `not available`.
- **The step** is `vsift setup`, the setup door, whenever the setup is not complete, with a link to the
  installation guide on the line above where VSift cannot install the missing part here; after a timeout,
  `vsift setup check`; when everything works, `vsift ingest ./your-video.mp4`. With `--profile worker` the step is
  the concrete one: `vsift setup plan` where managed installation offers the missing part, otherwise the one
  `setup configure` or `setup configure-model` command. On a complete setup an extra that can be added here is
  named: `Optional extras: web videos. Add one with: vsift setup --include web-videos`; with more than one it
  lists them all (`web videos, on-screen text, speaker labels`) and gives each one's flag (`Add one with: vsift setup
  --include web-videos, --include on-screen-text, or --include speaker-labels`).
- **Left out of the readable view, and kept in the JSON:** advice written for an assistant (who knows the path,
  the per-call options, folder-search advice), where each tool was found (`lookup`), the profile, the version
  line of each tool and the local-ASR lines. The only provenance the view mentions is a path the person gave
  that was not found.
- It is ASCII only. The ticks and colour of the first-run design are the setup door's, which knows whether a
  terminal is there. Like all readable text it is unstable and not for parsing.

**The setup door, plain `vsift setup` (since `0.3.0`, ADR 0036).** A conversation with a person, not a result:
it has no JSON form, and with `--json` or `--events` it answers `INVALID_ARGUMENT` under the operation identifier
`setup`, before it probes anything, with a remediation that names `setup check --json` and the plan route. A
person is there when standard input and standard output are both terminals. Then it shows the heading `VSift
<version> setup` and `setup check`'s table, verdict and details (one renderer), and:

- when the setup is complete: the verdict `Setup complete: video and speech both work.`, the extras line and `Try it: vsift ./your-video.mp4`;
- after a timeout: `Next: vsift setup check`, where `--timeout-seconds` allows more time;
- where something core is missing, an included extra is not added, or (since `0.5.0`) a core tool
  VSift installed or an included extra has a newer reviewed version, and the reviewed catalogue has it: the plan `setup plan --profile desktop`
  builds (with any `--include web-videos`), shown as one offer (each piece with its publisher, size and licence,
  the total, that each download is checked against a fixed fingerprint and installed for the user only, and that
  `vsift setup plan` shows the exact addresses; for an extra also the plan's `summary` of it, which for web videos, a
  preview, ends with a security note), then one question, `Install <parts> now? [y/N]` (`Add` for extras alone, `Update` for parts that only get newer
  versions). Only `y` or
  `yes`, in any case, is yes; Enter, any other answer, a closed input, Ctrl-C or ten minutes without an answer is
  no, and nothing is installed. On yes it installs through `setup install`'s transaction, accepting the plan it
  showed by that plan's own digest, then prints one line per piece and the table again, ending with the one step;
- where VSift cannot install a missing part here: `VSift can't install <part> on this computer yet.`, the
  installation guide, and the one `setup configure` or `setup configure-model` command.

Without a terminal it never asks or waits: it writes the table and verdict, says nobody is here to answer, names
`vsift setup --unattended --install <the missing parts>`, and exits with `setup check`'s status. While it installs,
a terminal that takes symbols and colour shows one line per piece (FFmpeg, whisper.cpp, speech model, and any
extra), each with a bar, the megabytes so far of its reviewed size and a stage word (waiting, downloading,
checking, testing, ready, already there, waiting for video, or the failure in plain words), redrawn on standard
output at most four times a second and cleared before the results; otherwise the count of pieces done is a live
line on standard error. Symbols (`✓`, `✗`, `–`) and colour appear only when standard output is a
terminal, `NO_COLOR` is not set, `TERM` is not `dumb` and, on Windows, the console accepts virtual terminal
sequences; the words are the same either way. Its exit status is `setup check`'s for where the setup ends, or that
of the install's failure code when a piece failed. The skill classes it as never: an assistant uses `setup check`,
`setup plan` and the user's own `setup install`.

**The unattended setup door (since `0.3.0`, ADR 0036 section 6).** `vsift setup --unattended --install
video,speech [--include web-videos|on-screen-text|speaker-labels] [--accept-plan <digest>] [--json]` runs once and asks nothing. Naming the
parts is the acceptance (the maintainer's decision of 2026-10-27, superseding that part of ADR 0023 for this form
only): it installs the plan it builds for the named parts (`setup plan`'s plan limited to them; a plan of both
parts is exactly `setup plan`'s, digest included), and every artifact stays pinned by URL, size and SHA-256 in the
reviewed catalogue and verified before use. `--accept-plan` is the stricter form: the plan must have exactly that
digest, or nothing is installed. `--unattended` needs `--install`, and `--install` and `--accept-plan` need
`--unattended` (a parse failure otherwise). When it is about to download the web videos extra, the readable output
gives that extra's security note first. With `--json` there is no such field: a program reads the note in
`optional_components[].summary` of `setup plan`. It reports one of three outcomes:

- **pass** (exit 0): every named part works after the run and no update of a named part or included extra failed, also
  when nothing needed installing;
- **fail** (a `failed` envelope, exiting with its code's class): the install ran and a named part does not work, or
  (since `0.5.0`) a named part or an included extra that was already installed did not get its newer
  reviewed version; each part's entry says what to do next. A part that was not updated is still `ready`, and an extra
  `added`: the earlier version works;
- **error** (the failure code's exit status, the ordinary failure envelope under `setup`): it could not start: a
  named part VSift cannot install on this computer (`MISSING_CAPABILITY`, with the do-it-yourself step), an
  included extra it cannot add here (`MISSING_CAPABILITY`, naming the extra it refuses), checks that ran out of time (`DEADLINE_EXCEEDED`), a
  busy install (`BUSY`), or an `--accept-plan` digest that is not the plan's (`INVALID_ARGUMENT`, the stale-plan
  remediation). Each is refused before anything is installed.

With `--json` the result is the `setup` command's
([`setup.schema.json`](../../schemas/v1/setup.schema.json), examples
[`setup.pass.json`](../../schemas/v1/examples/setup.pass.json) and
[`setup.fail.json`](../../schemas/v1/examples/setup.fail.json)): `outcome` (`pass`, `fail`), `parts` (video,
speech, then each included extra: `part`, `requested`, `status` one of `ready`, `not_set_up`, `added`,
`not_added`, `not_available_here`, and a fixed-prose `next_step` or `null`), and `install`, the `setup.install`
data of the install it ran, or `null` when nothing needed installing. A pass is a `complete` envelope (exit 0). A fail is a `failed`
envelope whose `error.code` is the install's own failure code (for example `DOWNLOAD_FAILED`, exit 7), or
`MISSING_CAPABILITY` (exit 2) when the install gave none, with one fixed remediation (`The install ran, but a part you
named does not work yet or was not updated. ...`); its `data` is still this result, beside the error, so `outcome`, `parts` and `install`
read as before (the planner's ruling on the Fable 0.3.0 review, P-2, amending ADR 0036 before the command first
shipped: every non-zero exit carries an error of its class). An error, which could not start, has `data` null. `--events` is refused (`INVALID_ARGUMENT`); a script that
wants progress events uses `setup install --events jsonl`. Without `--json` it writes the heading, one plain line
per piece as it finishes, the table and verdict, `Result: pass` or `Result: fail`, and each part's next step.


**Worker hosts.** In human mode `job run` prints its job result (status, attempt,
digest, session, controls, then each step's status, times, typed outputs, uncovered
ranges and failure) and `job batch` its summary (the termination reason, the counts
and each processed line's operation, status, code and rejection). A `failed` or
`cancelled` request or batch writes that text to stdout and its error to stderr, in the
failure form above; the exit status is unchanged. Their `progress`, `lifecycle` and
`result` events are **not** rendered: the event stream is a supervisor's interface
(ADR 0021: sequence numbers, never-dropped lifecycle and result events, 64 KiB lines),
so it stays JSON Lines under `--events jsonl`, and human mode writes the final result
only, as it did before P13 (L-017). Neither form names a path or carries evidence text.

The setup-check response preserves its existing v1 fields and adds lookup,
verification and typed remediation metadata. The complete frozen example is
[`setup-check.blocked.json`](../../schemas/v1/examples/setup-check.blocked.json);
an abbreviated response is:

`lookup` is `explicit_path` for a path passed to this check,
`configured_user_path` for an explicit per-user registration, `managed_version`
for the version `setup install` selected (P13 PR 4), or `filtered_path` for safe
ambient discovery. A missing tool's `remediation.managed_install` says whether managed
installation can supply it on this host: `catalogue_accepted` (run `setup plan`, then
`setup install`), `unavailable_target`, `unavailable_catalogue_expired` or
`unavailable_catalogue_invalid` (renamed in place from the constant
`unavailable_unqualified` by P13 PR 4). The member has the same value for an `unhealthy`
and a `timed_out` tool; for a `timed_out` one it is a fact about the host and not advice,
because `setup plan` proposes no install for a tool whose probe timed out
([#391](https://github.com/smormah/vsift/issues/391)). `setup configure <ffmpeg|ffprobe|whisper>
--executable <absolute-path>` persistently registers a canonical user-managed
file without executing it. It creates private per-user configuration under
`LOCALAPPDATA/vsift` on Windows, `~/Library/Application Support/vsift` on macOS,
or `${XDG_CONFIG_HOME:-~/.config}/vsift` on Linux. It rejects unknown record
keys/versions and unsafe storage; `setup check` revalidates and probes the
selection on each call. A per-call path takes precedence.
`setup configure-model --file <absolute-path>` stores a canonical nonempty
user-managed model path in
the same private record. **Since `0.4.0` it registers only a reviewed pinned model**
(Q1, 2026-12-03; ADR 0014 and ADR 0017 notes of that date). The file is identified as
local speech recognition identifies it before every run: a size that matches no reviewed
profile is refused without reading the file, and a matching size is hashed in bounded
chunks and refused if it changes size while it is read. Nothing is run. A file that is not
a reviewed profile is refused with `INVALID_ARGUMENT` (exit 2) and a fixed remediation
that names the reviewed files with their sizes and `setup plan`, never the path given.
Nothing is written, so the registration before it stays exactly as it was. An absent,
empty or relative path is refused as before. The success result keeps `source` and
`validation` (`canonical_nonempty_file_only`, unchanged) and gains `model_profile`
(additive), the reviewed profile identified (`base`, `base_q5_1`). Until `0.3.0` any
nonempty file was registered and only refused at use. A record an older release wrote
for an unreviewed file is still read: `setup check` reports it in its `local_asr`
object as `unrecognised` (the legacy `local_asr_model` field stays `not_checked`), and
a run refuses it with `MISSING_CAPABILITY` as before. A file replaced after it was
registered is refused at use the same way. Configuration does not authorize downloads.

Configuration writes use one private lock file. A held lock returns retryable
`BUSY` without changing the record; an OS lock failure returns `STORAGE_IO`
rather than claiming contention. Every VSift lock is released with an explicit
unlock rather than by closing its file, so a lock never stays held after its
owner lets go ([issue #66](https://github.com/smormah/vsift/issues/66)).

### Private per-user folders

Every folder VSift creates for itself is private to the current user whatever its
parent grants: the per-user configuration folder and any missing parent of it, the
session root and its created parent, each retained bundle, and the managed-data
folder. On Windows each is created with its own protected DACL (no inheritance from the
parent) granting only the current user, SYSTEM and Administrators, set by Windows as the
folder comes into being (since `0.2.3`, ADR 0026; earlier versions replaced the DACL just
after creation); on Unix it is created owner-only (0o700). The result is still validated.

An existing folder is never changed. When the per-user configuration folder or the
session root exists but another account can access it (on Unix: group or other mode
bits, or another owner), the command fails before using it with `STORAGE_IO`
(exit 7, not retryable) and one `remediation` item (`required_authority: "none"`,
`command: null`). Its summary begins with the fixed sentence `The VSift <kind> folder
is accessible to other accounts, so VSift did not use it and changed nothing.`, where
`<kind>` is `user_configuration` or `session_root`, followed by fixed prose saying
where that folder is by default and to delete it and retry (or remove the other
accounts' access). The folder's path is never included. Every command that reads the
configuration (`setup check`, `setup plan`, `setup configure`, `setup
configure-model`) or opens the session root (`ingest`, `session ...`,
`transcript get`) reports it this way. Before 2026-09-24 the configuration case was
`STORAGE_IO` without remediation and the session-root case was `INVALID_ARGUMENT`.
See [`storage-not-private.json`](../../schemas/v1/examples/storage-not-private.json).
Storage that is a link, unreadable or not writable remains `STORAGE_IO` without this
remediation.

**A session root VSift did not create** (`--session-root` naming an existing folder, or
the per-user default, that holds no VSift ownership marker, for example an empty folder
made with `mkdir`) is never adopted and is left exactly as it was. The command fails with
`INTEGRITY_FAILURE` (exit 7, not retryable), the code 0.1.0 already answered, and since
P14 PR 7 (issue #261) one `remediation` item (`required_authority: "none"`, `command:
null`) whose summary begins with the fixed sentence `The VSift session_root folder holds
no VSift ownership marker, so VSift did not create it and did not use it.` It says that
nothing was changed, where the session root is by default, and the fix: name a
`--session-root` path that does not exist yet (VSift creates it, private to you), or
delete that folder yourself if it holds nothing you need. The path is never included.
Every command that opens the session root reports it this way (`ingest`, `session ...`,
`transcript get`, `session init-workspace`, ...). Only a folder with **no** marker is
described so: a marker that is present but wrong (malformed, a foreign application, an
unsupported version, a link) is damage and remains a bare `INTEGRITY_FAILURE`, and so does
a marker that vanishes while a command is using the root; a later command that finds a VSift
root whose marker was deleted cannot tell it from a folder VSift never made and describes it
so. `INVALID_ARGUMENT` would describe
the case better, but changing a published failure code is not additive within v1, so the
code stays and the remediation carries the explanation (known limit L-126). A just-made
empty folder could be a concurrent creator's first step, so its refusal waits out the
5 seconds above first. See
[`session-root-unowned.json`](../../schemas/v1/examples/session-root-unowned.json).

**A session root whose own folder name VSift does not use** is refused before anything is created (#232). The rule,
on every platform, is for the root's final folder name: not empty, no `:` (an alternate data stream on Windows), no
trailing space or dot (which Windows drops), and not a device name Windows reserves (`CON`, `PRN`, `AUX`, `NUL`,
`COM1` to `COM9`, `LPT1` to `LPT9`, with or without an extension), so the name means the same folder wherever it is
used; a name that is not valid UTF-8 is refused too. On Windows the name may also hold no control character and none of
`< > " | ? *`, which Windows refuses in any name; there these used to fail later, when the folder was created. **Linux
and macOS allow control characters in a name, and so does VSift there:** a root whose own name holds an escape
sequence, a bell, a line break or a C1 control is created and used like any other, and every human output shows its
path inert (SEC-T02). The answer is `STORAGE_IO` (exit 7), the code the case gave before it had a cause of its own
(changing a published failure code is not additive within v1, known limit L-127), and since `0.2.2` one remediation
that states the rule where `remediation` was empty (example
[`session-root-name-not-allowed.json`](../../schemas/v1/examples/session-root-name-not-allowed.json)). The folders
above the root are not checked by this rule; they are resolved as the operating system resolves them. Before this was
written down, a root named with SEC-T02's hostile text was refused on Linux and the control characters were
suspected; the cause was the two colons the text held (#232).

**A session root whose permissions no longer include the current user** (Windows) is refused
without being changed. Before `0.2.3` several commands that used a new session root at the same
moment could leave it with only SYSTEM and Administrators in its DACL (#443); every later command
was refused with a bare `STORAGE_IO`. Since `0.2.3` the answer is still `STORAGE_IO` (exit 7), the
code the case had, with one remediation, where `remediation` was empty, that says how to recover
the folder: give the account its entry back with `icacls "<folder>" /grant
"%USERDOMAIN%\%USERNAME%:(OI)(CI)F"`, or delete it (example
[`session-root-own-access-missing.json`](../../schemas/v1/examples/session-root-own-access-missing.json)).
VSift does not give the entry back itself: it cannot tell who removed it.

A folder another VSift process created a moment ago can briefly look
non-private while that process restricts it, so a folder that is still empty and was
created within the last 10 seconds is checked again for up to 2 seconds (the session
root keeps its existing 5-second wait for a creator) before it is refused.

```json
{
  "schema_version": "1",
  "command": "setup.check",
  "profile": "desktop",
  "status": "blocked",
  "verification_scope": "executable_probe_only",
  "local_asr_model": "not_checked",
  "dependencies": [
    {"dependency": "ffmpeg", "capability": "media_processing", "status": "missing", "detail": null, "lookup": "filtered_path", "validation": "not_validated", "remediation": {"reason": "missing", "managed_install": "catalogue_accepted", "required_authority": "user", "next_step": "Install a trusted FFmpeg or register a working one with setup configure ffmpeg --executable <absolute-path>, then run setup check. No need to search folders: ask the user where it is.", "explicit_path_option": "--ffmpeg"}}
  ],
  "local_asr": {
    "model": {"status": "not_selected", "profile": null},
    "verification": {"status": "not_run", "source": null, "not_run_reason": "media_tools_unavailable", "check": null, "reason": null}
  }
}
```

New operations use these required terminal fields:

```json
{
  "schema_version": "1",
  "command": "session.list",
  "operation_id": null,
  "status": "failed",
  "data": null,
  "warnings": [],
  "error": {
    "code": "COMMAND_NOT_IMPLEMENTED",
    "message": "This reserved R0 command is not implemented in the current build.",
    "retryable": false,
    "retry_after_ms": null,
    "affected_ids": [],
    "remediation": []
  },
  "coverage": null,
  "lifecycle": null
}
```

The authoritative field definitions and complete examples are in
[`schemas/v1`](../../schemas/v1/README.md). Consumers of a terminal event validate
the event wrapper against `terminal-event.schema.json` and its `result` member
against `operation-response.schema.json`; evidence events validate against
`evidence-event.schema.json`, and the P11 kinds against `progress-event.schema.json`,
`lifecycle-event.schema.json` and `result-event.schema.json` (whose `result` is
`job-result.schema.json`).

## Exit and error taxonomy

| Exit | Category | Representative codes |
| ---: | --- | --- |
| 0 | complete or supported partial/degraded result | none |
| 1 | unexpected internal failure | `INTERNAL` |
| 2 | usage, unsupported schema, missing capability, unavailable isolation, or an operation id reused for another request | `INVALID_ARGUMENT`, `UNSUPPORTED_SCHEMA`, `MISSING_CAPABILITY`, `ISOLATION_UNAVAILABLE`, `COMMAND_NOT_IMPLEMENTED`, `IDEMPOTENCY_CONFLICT` |
| 3 | invalid or unsupported source, or a video link that could not be fetched (`0.3.0`) | `INVALID_SOURCE`, `SOURCE_FETCH_FAILED` |
| 4 | retryable condition | `BUSY` |
| 5 | deadline or resource limit | `DEADLINE_EXCEEDED`, `RESOURCE_LIMIT` |
| 6 | cancellation | `CANCELLED` |
| 7 | storage, output I/O or integrity failure, or a managed download that did not complete | `STORAGE_IO`, `INTEGRITY_FAILURE`, `DOWNLOAD_FAILED` |

**Every envelope keeps this rule:** exit 0 answers `complete` or `partial`, and every other exit answers `failed`
or `cancelled` with an `error.code` of that exit's class. `watch` and the unattended `setup` were aligned with it in
0.3.0, before either first shipped (the planner's ruling on the Fable 0.3.0 review, P-2): a partial `watch` is
`partial`, and a fail of `setup --unattended` is `failed` with its code. A contract test lists every published example
envelope, current and frozen, with its exit status and holds each to the rule, so a later command cannot add an
answer that breaks it unnoticed. `setup check` answers with its own result, not an envelope, and exits 2 when
`blocked`.

`vsift` itself never exits with 126 or 127. When it is installed through npm (P13 PR 9,
[`install.md`](../operations/install.md)), the launcher that starts it exits with 127
when no platform package for the machine is installed and with 126 when the platform
package is refused (another version, an executable that does not match its recorded
digest) or cannot start, having written a readable message on stderr (starting
`vsift (npm launcher):`) and nothing on stdout, in every output mode; vsift did not run. Every other status comes from vsift.

**The one exception to "a published failure code does not change within v1" (2026-12-18, story Q24, #724).** A `transcript get` or `search` asked before a transcription's first part is published, while its job runs or waits, answers `BUSY` (exit 4) from `0.5.0`; `0.4.0` and `0.4.1` answered `INVALID_ARGUMENT` (exit 2). It was allowed once, for that answer, because the old code was a documented stopgap (#517) that made waiting look like a failure. Any other change of a published code needs its own decision, and [L-127](../planning/known-limits.md#l-127) still holds for every other answer.

**The message** is fixed prose chosen by the code, and for four answers by a closed list of case sentences (from `0.5.0`): the pending transcript above (two sentences), plain `setup` asked for JSON or events ("This command needs a person at a terminal.") and `session clean` without `--expired` ("The --expired option is required."). From `0.5.0` the sentence of `INVALID_ARGUMENT` is "The arguments of this request are invalid." (it said "The command line arguments are invalid.", which was wrong over MCP, where there is no command line). The message is prose for a reader and is not part of the code contract; reading `error.code` is.

**Remediations that were empty (from `0.5.0`).** `session clean` without `--expired` names the option and suggests `session clean --expired --dry-run`; plain `setup` with `--json` or `--events` says it needs a terminal, names the unattended install command with the caller's own `--include` values and suggests `setup check --json`; and a file that cannot be opened as a video (`watch`, `ingest`, `vsift <file>`, and a later read that probes the source) keeps `INVALID_SOURCE` (exit 3) and gains a remediation that lists the formats VSift opens and what else is refused the same way.

Every machine error includes a stable code, safe message, retryability, optional retry
delay, affected identifiers, and structured remediation. Evidence or provider text is
not interpolated into the public message. A remediation command (since P10 PR 3:
`vsift job resume <job>` after an interruption; since P13 PR 1: a command's help after
a rejected command line) is an executable plus argument array of fixed words and
validated identifiers, never shell text, and needs no authority.

### Rejected command lines (P13 PR 1)

A command line the parser rejects is `INVALID_ARGUMENT` (exit 2) with `command`
`parse`, before anything is read or run. In `--json` mode (and in `--events jsonl`
mode, as its one terminal event) the error carries exactly one remediation
(`required_authority: "none"`, closing L-071):

- **`summary`**: `The command line was rejected (<reason>). <what is wrong>; read its
  help.` `<reason>` is one of the identifiers below. `<what is wrong>` is fixed prose
  that names the deepest command the line reached (`crop`, `transcript get`, or
  `vsift` for the root) and, when the parser blames a defined argument, that argument
  as the grammar spells it (`--rect`, `<SESSION>`). When the command takes an option
  whose value is a comma-separated list (today only `crop --rect`), the summary ends
  with a note to quote that value on PowerShell, which otherwise splits it at the
  commas into several arguments.
- **`command`**: `vsift`, the deepest command's words, then `--help` (for example
  `["crop", "--help"]`, or `["--help"]` at the root): the help that shows its flags.

| Reason | What happened | Argument named |
| --- | --- | --- |
| `unknown_argument` | an argument the command does not define, or one too many (on PowerShell an unquoted `--rect 10,20,300,80` fails this way) | never |
| `missing_required` | a required argument is missing | the argument, unless it is one of a group (`frame get` needs `--at` or `--candidate`) |
| `invalid_value` | a value is missing or not in the form its argument takes (a malformed identity, a number out of range, `--rect 10`) | the argument |
| `unexpected_value` | a value given to a flag that takes none (`--dry-run=yes`) | the flag |
| `argument_conflict` | two arguments that exclude each other (`--at` and `--candidate`, `--json` and `--events`), or one argument given twice | both, or the repeated one |
| `missing_subcommand` | a namespace without its operation (`vsift session`) | never |
| `unknown_subcommand` | a word where a command or operation was expected | never |
| `invalid_utf8` | an argument that is not valid Unicode where the command takes text | never |
| `unclassified` | a rejection the parser reports in a way VSift does not classify (kept so the set stays closed) | never |

**Nothing the user typed is repeated.** Argument text can come from evidence, so the
remediation names only the grammar's own subcommands and arguments, found by exact
comparison with the parser's definitions; an unknown flag, an invalid value or an
unknown command word is never echoed. The reason is carried inside `summary`, in the
form the search query's rejection already uses, so the envelope and the schemas are
unchanged. The frozen example is
[`parse-failure.json`](../../schemas/v1/examples/parse-failure.json) (`vsift crop
<session> <evidence> --rect 10 --json`).

In human mode (no `--json` or `--events`), stdout stays empty and stderr carries the
failure as every human failure is written ("Human-readable text" above): the fixed
message, then, since P13 PR 2a, the parser's own explanation (its first paragraph)
under a label saying it quotes the untrusted command line, each of its lines quoted
after `  | ` with control characters replaced and hidden characters shown as
`<U+XXXX>`, so a line break inside an argument only starts another quoted line; then
the same remediation as the JSON modes, as `Fix: <summary>` and `Run: vsift <command>
--help`.

## Identifiers, time, geometry, and confidence

Opaque IDs use a type prefix followed by 16 to 64 lowercase ASCII letters or digits:
`ses_`, `job_`, `op_`, `art_`, `evd_`, and, since P07, `trv_` (transcript revision),
`tsg_` (transcript segment) and `sgm_` (source segment), and since P08 `vix_` (visual
index revision) and `vcd_` (visual candidate); since P09 `evd_` names an evidence item
(a frame, crop or audio clip). Transcript and source-segment
identities are derived from content (session, sidecar digest, format, offset and
ordinal; source identity and segment index), so re-importing the same sidecar with the
same offset into the same session names them identically; visual identities derive from
the session, source, stream, analysis profile, window and representative time (and the
revision number for `vix_`), so a candidate keeps its identity in every later revision;
an `evd_` identity derives from the session, source, stream, adapter profile, provider
fingerprint and the exact frame timestamp (with a crop's region or a clip's range), so
every request that resolves to one frame names one item. Source and operation identities are
`src_sha256_` or `opk_sha256_` followed by exactly 64 lowercase hexadecimal digits.
They cannot contain paths, options, whitespace, or control characters.

All public media positions are non-negative source-timeline microseconds. Ranges are
half-open `[from, to)` and require `from < to`. A real-world clock time (`clock_time`,
`time_anchor`, since `0.3.0`) is never a media position: it is derived from the session's
time anchor and stated with its source and confidence (see `ingest` above). Provider stream time bases are
normalized with checked rational arithmetic. Frame results keep requested and actual
times separate and expose their signed delta.

A crop is positive `x,y,width,height`, uses orientation-correct displayed pixels, and
must be wholly contained by positive frame dimensions. Checked arithmetic rejects
zero, overflow, and out-of-bounds rectangles before I/O.

Confidence is optional. Unknown confidence stays `null` with origin `unavailable`;
provider values state whether they are calibrated. A speaker label is bounded provider
metadata, not verified human identity.

## Pagination

Candidate, transcript and search pages default to 20 items and accept 1 through 100.
The maximum is a bound, not a recommendation: a page of 100 full transcript segments is
about 100,000 characters on one line, more than some clients read in one call (#365), so
an agent budget asks for a small page, as the typical-investigation help says ("Ask for
small pages"); the `--limit` help of the three commands now says the maximum stays 100 and
that `--view brief` makes a long page smaller. **The frozen agent skill is out of step until
its change:** its `standard` budget asks for 50 per page in the full view, which is the page
size the issue found too large, and it does not know `--view brief`. Lowering the maximum
would refuse requests that are valid today, so it stays 100.
A candidate cursor's generation is the state of the windows its own range touches, not
the index revision, so analysing other windows does not invalidate it.
Continuation cursors are opaque, local tokens of at most 512 bytes. They contain no filesystem paths or
credentials and are bound to session, canonical-query digest, immutable generation,
last item, and expiry. A cursor from another query/session/generation or an expired
cursor is rejected rather than silently restarted. A cursor is not bound to the `--view`
of the call that issued it (`0.2.1`, "Views of a read"): it continues in either view.

## Configuration and compatibility

Effective configuration is immutable for one operation. Precedence is:

1. validated explicit flags;
2. an explicitly selected configuration;
3. per-user configuration;
4. built-in defaults;
5. host policy, which constrains every preceding layer.

P01 implements this resolver but does not load configuration files; `setup check`
currently supplies only explicit flags and defaults. Project-local configuration is
never discovered from the current directory. P06 will add explicit selected/user
configuration loading under this frozen precedence and strict
[`config.schema.json`](../../schemas/v1/config.schema.json).

Unknown schema majors are rejected. Request/config documents are strict and reject
unknown or missing fields, invalid enums, more than 1,048,576 input bytes, and nesting
deeper than 64 containers (a P11 job request or batch line: 65,536 bytes and 16 levels).
Within major v1, readers must ignore additive response
fields; producers must not reinterpret or remove existing fields without a new major. Since `0.3.0` the
catalogue-content fields of the setup commands may also gain values, and readers must not treat them as closed
lists ("Optional components and archive formats" above, ADR 0032); since `0.4.0` so may a search hit's `match`
(the maintainer's decision of 3 Dec 2026).
Additive response fields so far: the `setup check` `local_asr` object (P07) and, in `0.2.3`, its `managed_updates` array, a
transcript segment's `display_text` and its speaker's `display_label` (2026-09-29), and,
in `0.2.1`, `transcript get`'s `transcript_coverage` (also in its stream's terminal
data), the `view` and `item_constants` members of the brief answers (the option `--view`
is itself an addition: an older release answers it as an unknown argument) and the
optional members below. An added member is always present from the version that adds it
and is listed as `required` in the v1 schema when every answer the project has published
still validates with it required, so a current reader can rely on it, **unless this
contract says it is written only when it has something to say** (it is then optional in
the schema, and absent otherwise, so a response with nothing to say is exactly what it was
before); a reader written against an older copy of the schema ignores it. The optional
members so far are `local_asr.unusable_chunks` and the `untranscribed_ranges` of a
retranscription (0.2.1, #353), `local_asr.unplaced_ranges` (the second candidate of
0.2.1, #359), `local_asr.rejected_segments` (since `0.5.0`, story Q19, with the record member
`rejected_segments`, which an older release reads as damage), and, in `0.3.0`, `time_anchor` (ingest and session data) and `clock_time`
(every timestamped item), present only when the session has a time anchor (ADR 0029); the `origin` of ingest and session data and `error.reason`
(present for `SOURCE_FETCH_FAILED`, ADR 0028; the code `SOURCE_FETCH_FAILED` itself is
added to the v1 code list, which a reader that predates it treats as an unknown failure); in the stored record, `carried_untranscribed` (#353) and `unplaced_ranges`
(#359), which an older release reads as damage; and, in `0.4.0` (#678, 2026-12-05),
`transcript_coverage.repetition_suspected_ranges` and a transcript segment's
`repetition_suspected`, with the envelope reason `repetition_suspected`. That last addition
also widens when `transcript get` and `search` are `partial` ("A stretch of suspected
repetition"): a client that read `partial` as "has a gap" must read the reasons. A member added after the published
`0.1.0` to an answer that release already wrote (`transcript_coverage` of `transcript
get`) is a declared property but not `required`: `published_compatibility` holds the
current schemas to `0.1.0`'s own examples, and a required member would fail them. The
producer emits it every time, and a test pins that.

## Contract-test traceability

| Test ID | Executable evidence |
| --- | --- |
| C-01 | CLI hierarchy, help/version, parse errors and their typed remediation, with hostile argument text never echoed (`parse_cli_contract`), reserved-command failure; `session init-workspace` creation, idempotence, policy refusal, durable fail-closed and strict-isolation refusal before work (`workspace_cli_contract`) |
| C-02 | deterministic ready/degraded/blocked setup and terminal response states; a dependency probe that timed out, started or not, is `timed_out`, is never advised to be installed or located and is never planned for a managed install (#391: `dependency_probe_deadline` in the infrastructure, the application's `provisioning` tests, `setup_timeout_contract`, the engine's `tools_whose_probes_timed_out_are_not_planned_for_managed_installation`, and `setup_check_deadline_cli` through the binary with stand-in tools that never answer) |
| C-03 | page bounds and cursor scope/expiry/round trips, including transcript pages, search pages (`search_cli_contract`, `engine_search`, the application's `search` tests with a no-gap/no-duplicate property) and candidate pages (`candidates_cli_contract`, `engine_candidates`, the application's `visual` tests with the property `any_range_and_limit_page_without_gaps_or_duplicates`) |
| C-04 | opaque identifier rejection of path, option, Unicode/control payloads |
| C-05 | bounded/sanitized output and broken stdout/stderr behavior |
| C-06 | strict bounded JSON decoding and schema/identifier rejection, including the P11 job request (`vsift-contract` `request` tests, `worker_contract`, fuzz targets `job_request` and `job_batch_line`), the recorded steps and results of a request record (`recorded_steps_and_results_read_back_exactly`, fuzz target `request_record`) and `handoff check` (P13 PR 5: the `handoff` unit tests, `handoff_contract`, `handoff_differential` against `jsonschema`, `handoff_cli_contract` through the binary, fuzz target `handoff_check`) |
| C-07 | checked time/range/crop invariants and property tests |
| C-08 | schema examples and old-reader/additive-v1 compatibility, including the `setup check` `local_asr` object (`setup_local_asr_contract`, `engine_setup_local_asr`), a segment's `display_text` and `display_label` (`vsift-contract` `text` tests, `display_text_makes_hidden_characters_visible_and_keeps_text_raw`, and SEC-T02's `sec_t02_adversarial_evidence` through the binary), the failure remediation of an `ingest` path that names no file, a folder or a file that may not be read (`storage_contract`, `source_path_cli_contract`, #369) and the P11 event kinds (`worker_events_contract`: a reader that knows only `evidence` and `terminal` skips `progress`, `lifecycle` and `result` and still sees a contiguous sequence), the `0.2.1` views and coverage of a read (the brief answers are a projection of the full ones and match their frozen examples: `transcript_contract`, `local_asr_contract`, `search_contract`, `candidates_contract`; a complete read and a stream are what `0.1.0` published but for `transcript_coverage`: `a_complete_read_is_what_was_published_but_for_the_new_member`, `a_stream_is_what_was_published_but_for_the_new_terminal_member`; the brief view is refused for a stream before anything is read or analysed, through the binary: `transcript_cli_contract`, `search_cli_contract`, `candidates_cli_contract`; a read over a gap is `partial` as a search is: `a_read_over_a_gap_is_partial_and_names_the_gap`, `a_read_and_a_search_agree_on_every_range`, `a_read_over_a_gap_is_partial_as_a_search_over_it_is`); the `0.3.0` on-screen text (`screen_text_contract`: the `ocr` results and a search's `screen_text` member against their schemas and frozen examples, older pages without the member still valid; `ocr_cli_contract` through the binary; `screen_text_index_store` for the stored record and retained bundles); and `setup check`'s `managed_updates` (`0.2.3`: always present, empty when nothing is superseded, valid without it: `setup_managed_update_contract`; through the binary on every platform: `setup_check_names_a_superseded_managed_whisper_and_the_step`; on real bytes: `p13_managed_upgrade_real`); and time anchoring (`0.3.0`, ADR 0029: the domain's `time_anchor` tests, the stored form `filesystem_session_store::time_anchors` and `time_anchor_store`, the contract's `clock` tests, `anchored_results_match_their_examples`, `candidates_carry_the_clock_times_of_their_span_and_frame`, `a_frame_carries_the_clock_time_of_the_delivered_frame`, through the binary `time_anchor_cli_contract`, and on real tags written by the pinned FFmpeg the opt-in `time_anchor_real_tags` in `P07 local ASR`); and `ingest --url` (`0.3.0`, ADR 0028: the examples and every reason, `link_contract`; through the binary with no network, `link_ingest_cli_contract`; the fetch against a local HTTPS server, `link_transfer`; the address policy, `link_acquisition` unit tests); a stretch of suspected repetition (`0.4.0`, #678: `repetition_contract` for the answers, both views, the stream, the cut and the examples; the domain's `search::tests::repetition` for the rule; `watch_output` for the marked `.txt` line); and which model transcriptions use (`0.4.1`, story Q17: `setup check`'s `local_asr.model.source` and `larger_model_not_in_use` and `setup install`'s warning, against the frozen examples with an earlier answer still valid, `setup_speech_model_contract`; the tiers, `vsift-application` `speech_model` tests and `setup_check_names_the_model_tier_and_a_registration_that_hides_the_larger_model`; through the binary, `setup_check_says_when_a_registration_hides_the_larger_model`); the end of a recording and why each segment was rejected (story Q19: `the_last_words_of_a_recording_are_kept_cut_at_its_end` and `every_rejection_kind_is_published_in_each_schema_that_lists_them` in `local_asr_contract`; `a_segment_cut_at_the_source_end_round_trips_and_nothing_else_does` and `a_records_breakdown_of_rejections_is_checked_on_reading` in `local_asr_store`; the domain's `asr::tests::source_end` for the rules) |
| C-09 | legal job and cancellation terminal transitions (`vsift-domain` `job` tests over the whole state graph; `job` use-case tests of cancellation serialized with the commit); the public job commands, `--operation-id` and interruptions through the binary (`job_cli_contract`, `interrupt_cli_contract`, the job examples in `local_asr_contract`); `job run` through the binary: results and events against their schemas, replay, conflict, busy, refusals, sentinels and shutdown (`job_run_cli_contract`), and the request path through the engine (`engine_worker`); `job batch` through the binary: events, summary, limits, O-02, O-03, X-08 and O-04 (`job_batch_cli_contract`), and the batch through the engine (`engine_batch`, opt-in `engine_batch_tools`) |
| C-10 | speaker labels (`0.3.0`: `speakers_contract` for the results, blocks, labels, filter and examples; the domain's and application's `speakers` tests for the labelling rule, names, coverage and the cap; `speaker_record` for the strict record; `sherpa_diarizer` for the engine's output and the WAV), unknown confidence, speaker metadata, time normalization, requested/actual timing, imported-transcript offset conversion, local-ASR provenance and carried segments (`local_asr_contract`, `local_asr_store`), and that an id of a superseded revision still resolves in a read, a handoff check and a retained bundle (`superseded_ids_cli_contract`) |

These tests establish the public boundary only. Provider execution, filesystem
durability, media correctness, concurrency, and load guarantees belong to later
packets and require their own evidence.

## P01 threat review

| Threat | P01 control | Residual owning packet |
| --- | --- | --- |
| SEC-01 | typed allowlisted CLI grammar, opaque identifiers, literal queries, separate path values, and no new process execution | P02 proves exact provider argument/process policy |
| SEC-03 | bounded complete output, safe diagnostics, terminal-control replacement, and broken-pipe outcomes | P02 adds concurrent capped provider-pipe draining and termination |
| SEC-16 | evidence cannot select configuration or install authority; remediation is typed data rather than shell text | P12 qualifies the agent procedure against hostile evidence |
| SEC-21 | strict bounded/depth-limited data decoding, closed schemas, no reference retrieval, and no executing deserializer | P05 validates bundle containment, counts, sizes, paths, and hashes |

These are deliberately partial controls where the threatened provider, bundle, or
agent feature does not exist yet. P01 does not close a later packet's security gate.

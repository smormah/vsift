# VSift for MCP clients (`vsift mcp`, `0.4.0`)

`vsift mcp` lets an AI assistant use VSift through MCP, the protocol most assistants use for tools,
without the skill or a shell. It is a thin layer: each tool runs one VSift command and returns that
command's JSON answer ([ADR 0039](../decisions/0039-a-thin-mcp-server.md), contract
[`mcp-v1.md`](../contracts/mcp-v1.md)). The skill ([`skill.md`](skill.md)) remains the fuller method and
works alongside it.

**Where it stands.** `vsift mcp` is published since `0.4.0` (2026-12-15), as a first layer. Its first agent trial,
on the candidate of `0.4.0`, did not pass: assistants stopped reading before the transcript was ready, answered
with a rewrite of the report they had checked, and had no way to give the check image's code
([`release-0.4.0.md`](../planning/release-0.4.0.md), "The MCP agent trial"). `0.4.1` {{RECORDS-DAY 39: "(DATE)"}} has the fixes.
On its candidate `0.4.1-rc.1` the trial failed on 2026-12-20 and passed on 2026-12-22, 5 of 5 counted runs. The check
on closing a session was changed in between; under the old one, three of the five would have failed. It was one
client, Claude Code, on one synthetic recording, and no other client was tried
([the reading](../planning/p14-agent-trials/mcp-reading-0.4.1-rc.1.md)). What this page marks as the release after
`0.4.1` is on the `main` branch and not in a published release yet.

## What it does and does not do

- It runs on your machine, started by your assistant's client. It talks to that client over standard
  input and output, and opens no network connection of its own.
- It reads only the local files the assistant names by absolute path (the recording and, optionally, a
  subtitle file you supplied), and writes only VSift's own disposable sessions. It refuses a network
  share or device path (one that starts with two slashes or backslashes): copy such a recording to a
  local drive first, or run the VSift CLI on it yourself. It never deletes
  anything, and never touches your recording. When the assistant closes its session (`session_close`),
  the session ends and its files stay until you run `vsift session clean`
  ([clean up](../guide/clean-up-and-uninstall.md)).
- It cannot install or download anything, change your setup, or write files beside your video
  (`vsift <video>` is for you to run).
- **The transcript can be read while it is being made.** `start_transcription` answers at once; the
  assistant then searches and reads what is already transcribed, and follows the rest as it arrives.

The tools: `open_recording`, `start_transcription`, `job_status`, `transcript_get`, `search`, `frame_get`
(the frame comes back as an image), `ocr` (on-screen text, only when you ask for it), `ocr_search`,
`speakers` (labels who speaks when, by voice: S1, S2), `name_speaker` (records a name you give for a
label), `handoff_skeleton`, `handoff_check`, `session_status` and `session_close`.

Speaker labels need the optional speaker engine (`vsift setup --include speaker-labels`). One `speakers` call
labels at most an hour of the recording and takes several minutes for an hour; labelling again replaces
the earlier labels and names. The assistant names a speaker only with a name you gave it, never one it
guessed.

## Adding it to a client

Install VSift first ([`install.md`](../operations/install.md)), then check that `vsift --version` runs
in a terminal. Every client below starts the same thing: the command `vsift` with the one argument
`mcp`.

### Claude Code

Checked on 2026-12-03 against <https://code.claude.com/docs/en/mcp>:

```console
claude mcp add --transport stdio vsift -- vsift mcp
```

Add `--scope project` to share it with a project through its `.mcp.json`, or `--scope user` for every
project. The same entry written by hand, in `.mcp.json` at a project's root:

```json
{
  "mcpServers": {
    "vsift": { "command": "vsift", "args": ["mcp"] }
  }
}
```

### OpenAI Codex

Checked on 2026-12-03 against the Codex MCP page (<https://developers.openai.com/codex/mcp>, which now
redirects to OpenAI's documentation site):

```console
codex mcp add vsift -- vsift mcp
```

Or by hand, in `~/.codex/config.toml` (or a trusted project's `.codex/config.toml`):

```toml
[mcp_servers.vsift]
command = "vsift"
args = ["mcp"]
```

### VS Code (GitHub Copilot)

Checked on 2026-12-03 against <https://code.visualstudio.com/docs/copilot/customization/mcp-servers> and
its configuration reference, <https://code.visualstudio.com/docs/agents/reference/mcp-configuration>.
The simplest way is **MCP: Add Server** from the Command Palette: choose a command (stdio) server and give
the command `vsift mcp`.

By hand, VS Code's recommended ("portable") format is a top-level `mcpServers` object, in `.mcp.json` at
a workspace's root (to share it with the project) or in your Copilot `mcp-config.json` (for every
workspace; VS Code's reference names its folder):

```json
{
  "mcpServers": {
    "vsift": { "type": "stdio", "command": "vsift", "args": ["mcp"] }
  }
}
```

The older editor-managed file, `.vscode/mcp.json`, uses `servers` instead of `mcpServers`; VS Code's
reference calls that format deprecated for new configurations.

### Cursor

Not checked: on 2026-12-03 Cursor's MCP documentation page redirected to another site. Cursor has read
the common `mcpServers` shape (as for Claude Code above) from `~/.cursor/mcp.json` or a project's
`.cursor/mcp.json`; check its current documentation before relying on that.

## On Windows

If you installed VSift with npm, `vsift` on Windows is a small `.cmd` file that starts the real
`vsift.exe`. Some clients start a server's command directly, without a shell, and cannot start a
`.cmd`. For those, give the absolute path of `vsift.exe` itself as the command (and `mcp` as its
argument). To find it, run this in PowerShell:

```powershell
Get-ChildItem (npm root -g) -Recurse -Filter vsift.exe | Select-Object -First 1 -ExpandProperty FullName
```

If you unpacked a release archive instead, `vsift.exe` is in the folder you unpacked it to. In JSON,
write each backslash twice (`"C:\\Tools\\vsift\\vsift.exe"`).

## What the assistant sees

Every tool answers VSift's v1 JSON envelope, the same one `vsift <command> --json` prints: `status`
(`complete`, `partial` while a transcription is still running, or `failed`), `data`, and on failure an
`error` with a code and a remediation. A failure is shown to the assistant as a tool error, so it can
follow or relay the remediation. A remediation may name a CLI command: that is for the assistant to tell
you about, not to run.

The server also gives the assistant a short method when it connects: open the recording, start the
transcription, read and search while it runs, look at the frames it cites, start the report from
`handoff_skeleton`, check it with `handoff_check`, and answer you with the checked
report: its own account, ending with the `vsift-handoff` block that passed the check, unchanged. Since
`0.4.1` a valid `handoff_check` hands that block back to the assistant for this.

**The check image.** `handoff_skeleton`'s answer also shows VSift's check image, a short code drawn as a
picture. An assistant that can see it writes that code in its report, which says the frames it cites
really reached it as images. If your client does not show images to the assistant, the assistant cannot
read the code and leaves its image access `unavailable`; its report then cannot claim it inspected any
frame. That is the honest answer, not a fault.

**The session stays open unless you ask for a close.** Since the release after `0.4.1`, the server tells the
assistant to leave its session open when it finishes, so you can check the citations or ask more, and its
report says so (`lifecycle.action` `left_open`). The session expires 24 hours after it was opened. Leaving it
open does not promise that a transcription still running will finish: some clients end everything they started
when they exit ([L-220](../planning/known-limits.md#l-220)). So the server also tells the assistant to say how
far the transcription got, and not that it will finish. What was already transcribed can still be read, and
`vsift job resume <job>` continues the rest while the session is open.

**Ask the assistant to close the session when nobody needs it any more.** Its report then says `closed`, and a
valid `handoff_check` of such a report tells the assistant to call `session_close` before its final message, so
the report does not say "closed" of a session that is still open. A closed session cannot be read again, so a
further question means opening the recording again, and closing stops a transcription that is still running.

`session_close` is marked as a change that is not merely additive (it stops any transcription
still running and ends the session for good), so your client may ask you to approve it. A client set to
refuse such tools when nobody is there to approve them cannot close the session: it then expires 24 hours
after it was opened, and its files stay until `vsift session clean`.

## Limits

- No progress notifications: the assistant asks `job_status` (L-267).
- If the server is killed outright (rather than closed by its client), a command it was running can
  finish on its own before it stops (L-272).
- A frame larger than 4 MiB is not attached as an image; the answer names it (L-266).
- Only these fourteen tools; everything else stays in the CLI and the skill (L-268).
- One `speakers` call labels at most 60 minutes; the CLI labels up to two hours at once (L-275).
- A client may cut a very large answer; reads use the brief view and pages of 20 by default (L-269).
- Not yet in this layer: MCP resources, prompts and sampling, and writing a client's configuration for
  you (`vsift skill install` does not do it).

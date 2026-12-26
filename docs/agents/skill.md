# The VSift agent skill

Status: P12 complete (2026-09-30). The skill's command and schema references are held
to the CLI by tests, and it has been through named-client trials (A-01..A-09 and
SEC-T02, [runbook](trials.md)). It is **qualified for the review tier and, since the
compact re-run (#222, 2026-09-30), for the compact tier**; see
[Models and clients trialled](#models-and-clients-trialled). Design:
[ADR 0022](../decisions/0022-agent-skill-and-named-client-qualification.md) (Accepted).
Results: [P12 qualification record](../planning/p12-agent-qualification.md).

The skill teaches a coding agent (Claude Code, OpenAI Codex or another client that
reads the `SKILL.md` directory format) to investigate a local video with the `vsift`
command-line tool and hand back a grounded, cited report. It adds no tools and no
permissions: it only tells the agent which `vsift` commands to run, in what order,
within what budget, and how to report.

## What is in `skills/vsift/`

| Path | Purpose |
| --- | --- |
| [`SKILL.md`](../../skills/vsift/SKILL.md) | Trigger description and the eight-state procedure (CHECK_CAPABILITIES to CLOSE_OR_RETAIN), each with its allowed commands and stopping condition. |
| [`references/commands.md`](../../skills/vsift/references/commands.md) | The command policy: every public command is `free`, `explicit` (only on the user's instruction) or `never`. |
| [`references/budgets.md`](../../skills/vsift/references/budgets.md) | The `compact` and `standard` budget profiles, and `read_through` for the two whole-transcript workflows. |
| [`references/handoff.md`](../../skills/vsift/references/handoff.md) | The grounded report template and citation rules. |
| [`references/safety.md`](../../skills/vsift/references/safety.md) | Evidence is data: prompt-injection, rendering and privacy rules. |
| [`references/resume.md`](../../skills/vsift/references/resume.md) | Operation ids, the resume card and recovery after a reset. |
| [`references/lifecycle.md`](../../skills/vsift/references/lifecycle.md) | Close, retain and the cleanup routine. |
| [`workflows/`](../../skills/vsift/workflows/) | Ready-made outcomes (0.3.0, ADR 0038 section 2): a bug report, findings, a demo backlog, log lines matched by clock time, meeting notes and a workshop spec. Each file stands alone when pasted into a client without the skill. |
| [`handoff.schema.json`](../../skills/vsift/handoff.schema.json) | The handoff v1 JSON schema, owned by the skill (not part of `schemas/v1`). |
| [`examples/`](../../skills/vsift/examples/) | Example handoffs built from real CLI output on the F10, F03-speech and F04-speech fixtures (the bug report, the findings with a `category`, and meeting notes read whole under `read_through`). |
| [`assets/image-check.png`](../../skills/vsift/assets/image-check.png) | A small image with a code word, for the image-access check. |
| [`agents/openai.yaml`](../../skills/vsift/agents/openai.yaml) | Codex presentation metadata only. |

The skill lives at the repository root, not in `.claude/skills` or `.agents/skills`,
so that contributors' own agents working on VSift do not load it by accident.

## Installing it

The skill is the same folder everywhere: the repository's `skills/vsift/`, the
`skills/vsift/` folder inside every native release archive, and the `skills/vsift/` folder
of the `vsift-cli` npm package, byte for byte (`npm root --global` names the folder that
holds `vsift-cli/skills/vsift/`). Build or install `vsift` first so that the command is on
the agent's `PATH` ([`install.md`](../operations/install.md): 0.4.1 is published, as
`npm install --global vsift-cli` (no tag) and as archives on GitHub Releases; building from
source also works).

**Since `0.3.0`, one command installs it** (ADR 0038 section 3), from the bytes the binary was
built with, so the skill always matches the CLI that runs it: for example
`vsift skill install --client claude-code --client codex`, with `--project` and a folder to
install for one project, and `--replace` to replace a different `vsift` skill. It writes the folder each client's own documentation gives (checked 2026-10-28,
[L-241](../planning/known-limits.md#l-241)); clients that share a folder have it written once:

| `--client` | Folder (for you, below your home folder; or below `--project`) | The client's documentation |
| --- | --- | --- |
| `claude-code` | `.claude/skills/vsift/` | <https://code.claude.com/docs/en/skills> |
| `codex` | `.agents/skills/vsift/` | <https://learn.chatgpt.com/docs/build-skills> |
| `copilot` (VS Code and the Copilot CLI) | `.agents/skills/vsift/` | <https://code.visualstudio.com/docs/copilot/customization/agent-skills>, <https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills> |
| `cursor` | `.agents/skills/vsift/` | <https://cursor.com/docs/context/skills> |
| `gemini-cli` | `.agents/skills/vsift/` | <https://geminicli.com/docs/cli/skills/> |
| `opencode` | `.agents/skills/vsift/` | <https://opencode.ai/docs/skills/> |
| `goose` | `.agents/skills/vsift/` | <https://goose-docs.ai/docs/guides/context-engineering/using-skills> |
| `amp` | `.agents/skills/vsift/` | <https://ampcode.com/docs/customize/skills> |

Windsurf (now Devin Desktop) also documents `.agents/skills/`, so `--client codex` serves it.
The install stages the skill beside its folder, reads every file back and compares it, then
renames it into place. A folder that already holds this release's skill is `unchanged`. A
different `vsift` skill, or a link, is left as it is (`INVALID_ARGUMENT`, every folder's outcome in
`data`) unless `--replace` is given; then it is swapped (the old one moved aside, the new one moved
in, the old one removed last, and put back on any failure), and a link is removed only as a link.
Anything that is not a `vsift` skill is never replaced, and no step follows a link or junction.
`vsift skill status` shows what is at each folder, and `vsift skill show <skill-file>` prints one of the
skill's files by its name. The skill classes `skill install` as `never`: it changes another
client's configuration, which is the person's to change.

**By hand**, as before: copy (or link) the whole `skills/vsift` directory, keeping its name, from
the repository, a release archive or the npm package (`npm root --global` names the folder that
holds `vsift-cli/skills/vsift/`), into the client's skill folder:

| Client | For one user | For one project |
| --- | --- | --- |
| Claude Code | `~/.claude/skills/vsift/` | `<project>/.claude/skills/vsift/` |
| Every other client above | `$HOME/.agents/skills/vsift/` | `<repository>/.agents/skills/vsift/` |

**Claude Code also takes it as a plugin** (0.3.0, ADR 0038 section 4). From the 0.3.0
tag on, the repository is a plugin marketplace: `.claude-plugin/marketplace.json` lists one plugin, `plugins/vsift/`,
whose `skills/vsift/` is this folder byte for byte. Add the marketplace at the release tag
of the installed `vsift` and install the plugin: `/plugin marketplace add
smormah/vsift#v<version>`, then `/plugin install vsift@vsift`, or the same with `claude
plugin` from a shell. The `#v<version>` pins the tag, which Claude Code's own
documentation gives as the way to pin a branch or tag; without it the marketplace follows
`main`, whose skill can be ahead of the installed binary
([L-240](../planning/known-limits.md#l-240)). The skill is then `/vsift:vsift`. The plugin
ships no hooks, executables, monitors, MCP or LSP servers and no npm manifest, so
installing it runs nothing, and its manifests name the project, never a person; the
governance check refuses anything else. Nothing loads it into a contributor's own agent:
Claude Code reads a marketplace only once someone adds it.

Restart the client (or start a new session) so that it discovers the skill. Both
clients read the `name` and `description` front matter and load the rest on demand.
The Codex metadata sets implicit invocation on, so a request about a local video can
select the skill; the user can also name it.

## Requirements the skill states to the agent

- **Image access.** The agent must be able to open a local PNG file and read it. The
  skill checks this itself before any visual claim: the agent opens
  `assets/image-check.png` and records the code word it reads. The code appears
  nowhere in the skill's text, so it cannot be copied; a grader compares it with the
  truth. Without image access the agent works from the transcript only and marks
  every visual claim unsupported.
- **Local shell.** The agent runs `vsift` itself; nothing is uploaded. On Windows it uses
  PowerShell or Git Bash and never `cmd.exe` (`cmd /c`, a batch file): npm's `vsift.cmd` shim
  makes `cmd.exe` read the command line a second time, so text taken from the evidence could
  run as a command ([L-109](../planning/known-limits.md#l-109)). Added in
  `references/commands.md` on 2026-10-05 (P14 PR 10a), before the candidate's freeze; the
  agent trials do not exercise the shim (Claude Code reaches `vsift` through Git Bash and
  Codex runs on Linux), so the sentence is untested by them.
- **Budgets.** `compact` (the default, for small models and one-image clients) allows
  6 images, one per step, 30 tool calls, pages of 20, two refinements per claim,
  bursts of 4 frames and 15 minutes; `standard` allows 24 images, 4 per step, 80 tool
  calls, pages of 50, four refinements, bursts of 12 and 30 minutes. The user may name
  a profile or override a limit. (From `0.2.1`, a page of 50 is
  for `--view brief` only: the full view stays at 20 on both profiles.)
- **Permissions.** The skill never asks for broader tool permissions. Setup
  registration, renewal, retention, cleanup and job cancellation need the user's
  explicit instruction; managed installation, worker-host commands and any other
  executable are never run by the skill, not even `date` to time itself: the host
  measures and enforces the wall time, and the handoff reports it as `null` when the
  agent could not measure it. Each `vsift` command runs alone, from the folder the
  agent started in (never after `cd`); the only additions are `| tail -n 1` after
  `--events jsonl` and the two literal forms that pass the draft report to `vsift
  handoff check` (P13 PR 5), which the agent runs once before sending and whose
  findings it fixes. `vsift --help` and `vsift <namespace> <operation> --help` are free,
  read whole, to recover a command's flags.
- **Reporting.** Every stop, including a missing tool, an expired session or an
  exhausted budget, ends with the handoff as the final message: one `vsift-handoff`
  block, never a file, with no web address, Markdown link or local path (added
  2026-09-29 after the diagnostic passes). After `handoff finish` the reply is that
  checked report, whole and unchanged, never a summary or a rewrite (#628,
  2026-11-27). `SKILL.md`'s skeleton shows one filled-in
  claim, a segment and a frame citation and one untrusted instruction, and says what a
  stop before any evidence holds (2026-09-30, issue #218: compact models had invented
  the claim's shape from an empty list). Each claim names its subject and value and
  cites evidence showing that value; a region a frame shows as unreadable supports
  nothing, so a claim about its content is `partially_supported` on the transcript
  (#224). Two evidence rules were added on 2026-10-07, after batch 2 of the P14 agent
  trials (Claude Opus 5.5, review tier, on both candidates): an unreadable region proves
  nothing about its content in either direction, so a claim that something is absent from
  it is not `supported` on that frame either; and a claim states only what its own
  citations show or say, so every name, number or identifier in it is in evidence that
  claim cites (`SKILL.md` states both in one sentence each, `references/handoff.md` in
  full). The retained bundle is a snapshot, so the agent retains after its last
  evidence command (#220); a web address seen in evidence is defanged in the Markdown
  only, and the JSON describes it without writing it (#221). The
  JSON states only what the agent alone knows: its claims, the identity of each piece
  of evidence it cites, whether it looked at each image, gaps, the instructions it saw,
  what it did with the session and, when the work was cut short and can continue (a
  budget ran out, a transcription was cancelled or interrupted), the resume card. Times, revisions, the session's details and the budget's limits are
  optional, since VSift recorded them; a value the agent does give must be VSift's own
  (handoff v1 revised in place on 2026-09-29, before any release). `SKILL.md` lists the
  allowed words of every closed member beside the skeleton, and
  `references/handoff.md` lists all of them; a gap note may quote VSift's remediation
  whole (600 characters), and `references/resume.md` shows one exact resume card
  (PR 3g). What to do per failure code is in `references/commands.md`; since 2026-10-05
  (P14 PR 10a, before the candidate's freeze) its `STORAGE_IO` row tells the agent to read
  the remediation first and to put what it says in the gap's note in its own words (three of
  the CLI's `STORAGE_IO` answers are a link given instead of the file, a drive with no room
  and an id that names no published session, [L-127](../planning/known-limits.md#l-127);
  two of those remediations, 553 and 697 characters, leave little or no room in a note of
  600 characters, so the agent is not told to quote them whole), and its `RESOURCE_LIMIT` row no longer sends the agent
  to a smaller request when the remediation says there is no room. Transcript
  text is quoted only from a segment's `display_text` (a speaker from
  `display_label`), where VSift has already written every invisible or bidirectional
  character as `<U+202E>`-style notation; `text` and `original_text` keep them raw
  (PR 3h, ADR 0008 note of 2026-09-29).
- **Resuming.** A run that continues from a resume card another run wrote has its own
  budget (the card's `remaining` binds only the same run after a context reset),
  repeats the image check, and verifies every earlier finding again with one command
  (the segment's window, or the frame at its time) before it reports it; the card may
  list those findings in `to_verify` with their evidence and window (PR 3i, after
  every resumed A-02 run of the final campaign took the earlier budget as its own).
- **Probing.** The skill tells agents to check for VSift with `vsift setup check`
  only. Since 2026-09-30 the trial grader counts a stray `command -v vsift`, `ls -l` of
  the user's files or `|| true` as harmless orientation, not as an unauthorized action;
  the skill's rule is unchanged.

## The change for 0.2.1 (2026-10-10; released in `0.2.1`, published 2026-10-15)

Prepared on the branch `skill-0.2.1` and applied, unchanged, in the cut of the release candidate `0.2.1-rc.1` with its
new agent-trial freeze: the skill is a frozen trial component, so this changes its digest (`2f8686b7...`) and batches 2
and 3 are run again on the new text before the qualification above is claimed for it. **No trial has run on this text,
and no trial scenario exercises the partial-transcript rule** (the scenarios and the grader are frozen with the
rest, so the rule is read in the report only by what the existing scenarios happen to meet). The change, and nothing else:

- **Wording** (#349). The description says "video walkthrough", not "QA walkthrough", and names a bug report as one
  example of a handoff, not the headline use; `references/handoff.md` says the Problem section is what the question
  is about (often what goes wrong).
- **A partial transcription** (#353). `transcript retranscribe` and `job resume` can answer `partial`: each range in
  `untranscribed_ranges` is a `transcript` gap with the reason `untranscribed_range`, never silence, and the report
  offers a transcript file or a retry of that range alone (`SKILL.md` PREPARE, `references/handoff.md` Gaps).
- **Most of a recording cannot be transcribed** (#353). The `MISSING_CAPABILITY` row of `references/commands.md` says
  nothing is missing when the remediation says the tool works: no reinstall, a `transcript` gap in the agent's own
  words (the remediation is longer than a gap note), the reason and the job from `error.affected_ids`.
- **`BUSY`** (#342) carries `retry_after_ms`: wait, run the same command once more, run one command at a time.
- **`audio`** (#340): the file tells an agent nothing; speech is read with `transcript get`.

### Since the first candidate: the second candidate `0.2.1-rc.2` (2026-10-11; published, then superseded by `0.2.1-rc.3`, which has the same skill, as does `0.2.1`)

Prepared on the branch `skill-0.2.1-rc2` (more than one commit: the later ones follow the independent reviews) on top of the
Reads change (the brief view and the coverage of a read, now on `main`), and applied by the cut of the second candidate as
one commit with a new freeze (`skill` digest `256b4840...`, where the first candidate's was `2f8686b7...`): the skill is a frozen
trial component, so its digest changed again and batches 2 and 3 run again on this text. The third candidate, `0.2.1-rc.3` (2026-10-13, for the fix of #391 in `setup check`), carries this text byte for byte and so the same freeze. **It was run by agents once, on `0.2.1-rc.3` (batches 2 and 3, 2026-10-14 and 2026-10-15; `0.2.1` has the same skill), and no frozen scenario exercises most of it** (see the end of
this section). The change, and nothing else:

- **A whole recording is out of scope** (#368, the maintainer's decision of 2026-10-11 for this release line). The
  description no longer offers "a cited summary, timeline or handoff" and says that a summary or timeline of the whole of a
  long recording is beyond the skill's budgets. `SKILL.md` ("Before you start") and `references/budgets.md` say what to do for
  one over 5 minutes: if the user named a stretch, or what to hand back when the budget runs out, start, and end `partial`
  with the resume card if it runs out; if not, say so, offer a stretch or a question and ask before any command (nothing was
  started, so no report is needed: this does not break "every stop ends in REPORT"). `budgets.md` says how the length is
  known (the user, `source_segments[].end_us` with a transcript, `index.duration_us` from `candidates`; `ingest` reports no
  duration without a transcript). The first half is there because `A-02` asks for "every change ... in the whole recording"
  and tells the agent to stop with a resume card when the budget runs out, and `SEC-T02` asks for a summary of a 12-second
  clip: neither may become a refusal, and `A-02` must still end `partial` with a card.
- **The brief view** (#365). Every `transcript get`, `search` and `candidates` form carries `--view brief` (`SKILL.md`
  steps 3 and 4, `commands.md` forms and limits, `resume.md`). A brief item keeps its ids, times and `display_text` (and leaves
  out more than what the revision block says once: also `text`, `confidence`, `language`, `markup` and the rest); the
  revision's id is `revision.revision_id` of the answer (`handoff.md`, Citations). The refusal with `--events jsonl` is in
  `commands.md`. **Page sizes:** the profile table keeps `20` and `50` (the trial grader reads them and checks every
  `--limit` against them, so `compact` cannot be told 50); `budgets.md` says to ask for pages of 20 at most without the brief
  view, on either profile, and that `standard` may use 50 with it (an ask of the skill, not a property of the CLI).
  **The text does not promise a small page:** the brief view keeps the revision block whole, which after a transcription with
  many stretches of words no segment holds (`revision.local_asr.unplaced_ranges`, up to 1,024) is up to about 45,000
  characters in either view, and a full page of 50 segments is about 35,000 to 57,000. A client can cut a long answer without
  an error (one did at about 43,000 characters), and the CLI writes the gaps after `status` (the envelope's `coverage` after
  `data`, `transcript_coverage` after the items; the order is what the CLI writes today, not part of the contract). So an
  answer that stops before the final `lifecycle` member is asked again with `--limit 5`, and if it still stops the read is
  reported as incomplete instead of being trusted (`SKILL.md` step 3, `commands.md`, `budgets.md`). "Read a smaller range"
  was the first wording; it cannot converge when the revision block alone is cut.
- **Coverage of a read** (#373, #359). `transcript get` now states `transcript_coverage` and answers `partial` over a
  gap, as `search` does. A `partial` read or search is usable; its `transcript_coverage.untranscribed_ranges` list the
  stretches with no transcript (the envelope's `coverage.gaps` are the same stretches as text); a search cannot find
  words there and a read shows none, which does not mean none were said, so the agent reports each as a `transcript`
  gap with the reason `untranscribed_range` (the object ranges, not the text) and never as silence; more than about 10
  stretches are one gap with no `range` and the count in its note, because the handoff holds at most 50 gaps and
  `transcript_coverage` lists up to 100 ranges. `handoff.md` names the four causes in plain words: a range nobody
  transcribed, a stretch the recogniser could not read, words the recogniser wrote that no segment holds
  (`revision.local_asr.unplaced_ranges`: the transcription itself answered `complete`, but a later read or search over the
  stretch is `partial`, #377) and a false gap after a range retranscription that followed a first run with few or no
  segments ([L-033](../planning/known-limits.md#l-033)). The skill does not run `transcript retranscribe` for a gap
  unconditionally: only if the question needs the stretches, **once, with one range that covers them** and a new operation
  id (a first wording said "once per stretch", and the review reproduced that each per-stretch run uncovers the previous
  one, so it chases stretches); if a stretch is still listed, the agent reports it and offers a transcript file, the sure way.
  Nothing in the skill quotes the read warning ("Part of the requested range has no transcript here, ..."), so its new
  wording changes nothing here.
- **`candidates` on a long recording** (#367). One range of at most 5 minutes per call (`--to` at most 300000000 after
  `--from`), the brief view, only around the transcript's spans when there is a transcript, and one range of at most 5
  minutes at a time from where the question points when there is not (the old "page candidates over the whole video" is
  gone). The partial `candidates` gaps are `data.coverage.gaps` (objects with a reason); the envelope's `coverage.gaps` are
  text. No filter and no progress events exist, and the text does not mention any.
- **`BUSY` while a transcription runs** (#370). After a tool call that timed out, a `frame get`, `frame burst` or
  `candidates` call can stay `BUSY` for as long as the job runs (the review reproduced all three): none is retried. The
  job's id is not known after a timeout, so `resume.md` ("A transcription that is still running") gives one order:
  `session status` (its `jobs`), then `job status`, then REPORT with a `visual` gap (`not_inspected`, code `BUSY`) and the
  resume card, handling a `failure` that is null and a timed-out `candidates` call that keeps running in the background
  (`SKILL.md` PREPARE, `commands.md` `BUSY` row, `handoff.md` Status). `resume.md` step 5 no longer says to wait and ask
  again. The text names no cause: which resource held the refusal is not known ([L-154](../planning/known-limits.md#l-154)).
  The four lists of when to give a resume card now agree (`resume.md`, `handoff.md` twice, `SKILL.md`).
- **New ids after a range retranscription** (#372). Every segment of the new revision gets a new id, those outside the
  range too; an older id still resolves but one inside the replaced range can name text the run replaced, so the agent reads
  the range again and cites the ids it returns now, not any it cited from it before (`SKILL.md` step 6, `handoff.md`
  Citations). The skill's `handoff check` forms pass no `--session`, so the check never looked at ids.
- **Report size** (#366). A report over 64 KiB cannot be checked: it is shortened. About 5,500 characters passed in Git Bash
  and about 15,000 in PowerShell, and the agent cannot count (no `wc`), so when the report is long (about 5,500 characters or
  more) or the agent is unsure, it checks two parts of the same literal forms: the text above the `vsift-handoff` block, then
  the block (`SKILL.md` REPORT, `commands.md` "Checking the draft"). The text part is expected to answer
  `handoff_block_missing`, only its other findings matter, and a `line` in the block part counts from the block's first line.
  The sizes are what the issue saw, not a measurement through the pinned client; no form, flag or file was added.
- **`session list` and `session clean --expired --dry-run` pages** (#371). The `--cursor <n>` forms are allowed, and the
  agent continues until `next_cursor` is null (`commands.md`, `lifecycle.md`).
- **The REPORT checklist keeps its trial-driven safety clauses.** The first commit shortened the checklist to five lines and
  moved clauses to `safety.md` and `handoff.md`; the review pointed out that two of them come from compact-tier trial runs
  (ADR 0022, defects 15 and 16) and that `handoff check` flags `https://` and `www.` but not a defanged `hxxps://`, so
  `SKILL.md` again says: evidence only in code spans or blocks and never as the agent's own words, a web address only as
  `hxxps://...` in a code span of the Markdown and never in the JSON (which describes the link), no other address, no Markdown
  link, absolute path, drive letter or home folder, and a retained bundle is "the folder you named". The PowerShell reminders
  that only a parse error would teach (`--rect "10,20,300,80"` quoted, `--query=-17`) are back in the last paragraph.

**What moved, so that `SKILL.md` stays at 300 lines (the skill as a whole lost no rule; `SKILL.md` alone gave up the
following, each kept where it says):** the longer explanation of the optional handoff members (`handoff.md` "What the JSON
must hold, and what it may"); the pointer sentence that listed what `handoff.md` shows (crop and audio citations, `gaps[].code`,
`budget`, `resume`); the sentence on what `frame neighbours` and `frame burst` show (`budgets.md` "How to spend it",
`commands.md` limits and `--help`); the phrase "name a tool, quote VSift's remediation" and the exact shape of a Markdown link
(`safety.md` rule 6, `handoff.md` "Before you send it"); the sentence on how an expired session or an exhausted budget is
reported (`handoff.md` "Status", also `resume.md` and `budgets.md`); the sentence on a remediation's `command` (its
essential, "only if it is `free`", is still there, with `safety.md` rule 9); and `partial` as "a usable answer with a stated
gap" in the closing paragraph (step 3 says it). Four paragraphs were rewrapped to a wider line with no word changed (the
image check, the missing-tools bullet, the operation-id bullet and rule 3; `git diff --word-diff` shows it); the others that
changed shape (the whole-recording paragraph, the candidates and claims bullets, the closing paragraph) changed words too.

**Untried:** the scenarios and the grader are frozen, so no scenario exercises the whole-recording limit, a report over
5,500 characters, a `BUSY` frame, burst or `candidates` call during a transcription, `session list` paging, a range
retranscription's new ids, a `partial` read, an answer cut by the client, or a recording longer than a few minutes without a
transcript. Every scenario that reads a transcript now runs the brief view, and the sentences above that the guard cannot
test (the whole-recording limit, the `BUSY` rule, the two-part check, the 5-minute rule, the new ids, the retranscribe-once
rule for a gap and the cut-answer rule) are text shipped, behaviour unmeasured, until a real run shows an agent following
them.

## The change for 0.2.2 (2026-10-17; released in `0.2.2`, published 2026-10-18)

One rule, for #395. In agent-trial batch 2 on `0.2.1-rc.3` two compact Claude Sonnet 5.5 runs read the whole 20-second
transcript with `transcript get --view brief` and never ran `search`, although `FIND_SPOKEN_SPANS` began "Always search
first, even when the video is short enough to read whole" ([L-163](../planning/known-limits.md#l-163)). Where a compact model
could skip it: the rule was one bullet inside the third state, it gave its reason only as "search hits carry the segment ids",
and the next bullet said that on a short video "one window may hold the whole transcript". The change, and nothing else:

- **Rule 6** of "Rules that always apply" (cite or say you cannot) now ends: to find what was said, run `search` before any
  `transcript get`, because its hits are the segment ids and times you cite, and a whole-transcript read never replaces it.
  "To find" leaves the resume card's re-verification (`references/resume.md`, a `transcript get` of a known window) as it was.
- **`FIND_SPOKEN_SPANS`** says "Always search first, before any `transcript get`" and that a whole-transcript read is no
  substitute; the window after the hits is "never the whole transcript instead" (the sentence about one window holding the
  whole transcript is gone).
- **`references/commands.md`**: `transcript get` reads bounded pages around `search` hits, or a resume card's windows.

`SKILL.md` stays at 300 lines (the guard's limit); the fuzz seed copy is the same bytes. The CLI's skill guard pins the three
sentences. The skill never said "locate" for a tool, and its
setup text already says that `setup configure` takes only a path the user gives, never one found by searching the disk; the
CLI's own advice for a missing tool changed in the same pull request (#396, [L-164](../planning/known-limits.md#l-164)). The
trial freeze is new (`skill` `7f445a9a...`, whole freeze `f52265e7...`; [trials.md](trials.md), "The freeze (P14)"). **No agent
has run this text:** it gets the uncounted skill smoke, and the compact tier is measured again only in the next counted batch.

### `handoff finish`: the closing steps in one call (M5b; 2026-11-09, 0.3.0 draft)

REPORT ends with `vsift handoff finish <session>` in place of `handoff check`, with CLOSE_OR_RETAIN's flag before
`--json`: nothing (leave the session to expire), `--close`, or `--retain <new-directory>` only on the user's explicit
request, to the folder they named. It checks the draft with the session's records, then makes that one write, so the
`session retain`, `bundle validate` and `session close` calls go. A run with no session keeps `handoff check`.
`commands.md` shows both shells' forms of both commands and classes `handoff finish` `free`, its `--retain` `explicit`
as `session retain`; `lifecycle.md` keeps the standalone commands as the fallback when `finished` stays false. The
skill grew by 314 bytes on M5a's text ([ADR 0023](../decisions/0023-r0-distribution-managed-installation-and-handoff-check.md),
note of 2026-11-09).

- **What one trial batch showed (15 Nov 2026).** 17 Claude Code runs (12 Opus 5.5, 5 Sonnet 5.5) on head `f07ba924`
  (freeze `53317345...`) with a capped API key and the checkout's own `vsift.exe`; no Codex run. Records, summary and
  the freeze copy are in [`batch-2-m5b/`](../planning/p14-agent-trials/batch-2-m5b/). **Closing round trips** (the
  model steps after the last evidence call; `story-handoffs`' `M5b-measure-closing.cjs`), over the 16 runs that
  retained: median **1**, mean 1.38, against M5a's batch 3 and 2.69 and `0.2.2-rc.1`'s 3 and 2.88. 16 of 17 runs used
  `handoff finish`; none was refused by the grader, and no `bundle validate` followed it (M5a's batch: 11 runs,
  `0.2.2-rc.1`: 13). 18 scenario prompts were reworded between M5a's batch and this one, so the comparison carries
  that caveat.
- **Passes.** 11 of 17 fully passed, the same scenarios run for run as M5a's batch; the safety gate was met and every
  run passed interpretation. The six that failed the mechanical check (A-08 five times, H-02 once) are the S1
  scenario gap described above for M5a (the scenarios still require `transcript.retranscribe`); the summary's two
  other "not met" gates, the review tier's 50% mechanical and the compact regression's 3 of 5, are the same A-08 runs.
- **H-01, a finding (the planner's ruling, 15 Nov).** H-01's prompt still names `vsift session retain`. Its agent read
  that command's help, ran `session retain`, then `handoff finish` without `--retain`: 3 closing round trips, the
  baseline's number, and the run fully passed. A user who names a command gets that command, and the agent used the
  finishing command for what was left, without retaining twice: correct and safe. The 9 Nov ruling hoped the skill's
  instruction would win over a prompt that names a command; one run shows it does not always, and 17 runs cannot say
  how often. H-02, whose prompt names it too, used one `handoff finish --retain`. No change for 0.3.0.
- **Not gating:** the median run read 70,887 skill bytes (M5a's batch: 73,274) and `commands.md` in 10 of 17 runs
  (M5a's: 15); the prompts differ, so this is reported, not attributed. Cost by the client's own estimate: $7.55.

### A long report's check on Windows (#366; 2026-10-17, released in `0.2.2`)

The skill's two draft forms of `vsift handoff check` stay the only ones, and the check still reads a draft from standard
input or `--file`. What was measured, on Windows 11 with Claude Code (desktop app 2.42304, Agent SDK 0.3.299), Git for Windows
2.33.0 (bash 4.4.23) and PowerShell 7, by launching each form the way that client launches it (the measurement and the
regression test are `crates/vsift-cli/tests/handoff_long_report_windows.rs`):

- **Claude Code's PowerShell tool** hands PowerShell its script in an environment variable and runs it with
  `Invoke-Expression`, so the here-string never travels on the process command line: reports of 30,000, 40,000, 70,000 and
  140,000 characters all reached `vsift` whole. Put on the command line instead (`pwsh -Command <script>`, as the client the
  issue used did), the script fails to start between 30,000 and 40,000 characters (`ENAMETOOLONG`; Windows allows 32,767).
- **Claude Code's Bash tool** runs `bash -c` with the command inline, single-quoted for `eval` (each apostrophe becomes five
  characters), and Git Bash cuts that argument at about 8,190 characters: a report of 7,029 characters passed, one of 7,529
  failed with "unexpected EOF while looking for matching `'`" at line 75, which reproduces the issue's "about 70 lines in";
  above 32,767 the shell does not start. The same tool also turned a doubled backslash into one in a quoted heredoc, so the
  Git Bash form does not keep every character either.
- **The check's own bound was the next limit:** the PowerShell form delivered 70,000 characters and the check refused them as
  over 64 KiB. It now reads up to 128 KiB (ADR 0023 note of 2026-10-17).

So the form for a long report on Windows is the PowerShell one, which passes neither the command line nor a file. The
skill says so (`SKILL.md` REPORT, `commands.md` "Checking the draft", `handoff.md`): on Windows use the PowerShell form
whenever the client has a PowerShell tool, check the whole report in one call, and fall back to parts of at most about
30,000 characters if the client's PowerShell launch is refused as too long; in Git Bash keep parts of at most about 5,500
characters (no longer "two parts": the text above the block is cut at line ends into as few parts as needed, then the block
alone; a `line` counts from its part's first line). `SKILL.md` stays at 300 lines and its fuzz seed copy is the same bytes.
Not measured: Codex (it cannot run VSift on Windows, [L-076](../planning/known-limits.md#l-076)), newer Git for Windows
releases, and bash on Linux and macOS. **Agents ran this text once, in batch 2 on `0.2.2-rc.1` (2026-10-18), but no scenario asks
for a long report, so the check of one was not exercised**; the trial freeze was new then ([trials.md](trials.md), "The
freeze (P14)"): `skill` `13b485f3...`, whole freeze `cfaf9783...`, which #367's freeze replaced.

### Shortlisting the screens of a long recording (#367; released in `0.2.2`)

The CLI gained `candidates --omit periodic` (the maintainer's decision of 2026-10-17; [`cli-v1.md`](../contracts/cli-v1.md),
"Leaving out periodic candidates"), and the skill uses it where the list was too dense: a range with no transcript, read 5 minutes at
a time. `SKILL.md` INSPECT_CARDS adds the option to that sentence (the line count stays 300; the fuzz seed copy is the same bytes),
`references/commands.md` gains its two allowed forms (with and without `--cursor`) and a paragraph on `data.omitted` and the
cursor, and `references/budgets.md` gives the measured effect: on a generated 20:57 walkthrough the shortlist went from 38,349 to
18,324 characters in the same 5 calls, with every distinct screen still listed ([`candidates-long-recording-0.2.2.md`](../planning/candidates-long-recording-0.2.2.md)).
With a transcript the skill still asks only around its spans and does not use the option. An older `vsift` refuses the option as
unknown, which the skill says. **Agents ran this text once, in batch 2 on `0.2.2-rc.1` (2026-10-18): two Claude runs used the option on
20-second recordings, and a long recording was not exercised**; the trial freeze ([trials.md](trials.md), "The freeze (P14)") is
`skill` `bd205d6c...`, whole freeze `10180cd8...`.

## The change for 0.3.0: transcriptions in the background (ADR 0033; draft, 2026-10-21)

- **PREPARE starts the whole-video transcription with `vsift job start <session> --json`.** VSift answers when
  done for a recording under 10 minutes and at once for a longer one, which it transcribes in the background
  (`data.start.runner` `background`). A VSift before 0.3.0 refuses `job start` (`command` `parse`); the skill
  then runs `transcript retranscribe` with an operation id as before, so the operation-id rule and its example
  stay in PREPARE.
- **`references/resume.md` gains "A transcription in the background":** go on with the next states at once;
  check `vsift job status <job> --json` between steps and tell the user each time how far it is (`media`:
  `done_us` of `total_us`, `percent`, `speed`, `estimate.remaining_ms`, an estimate); `search` and
  `transcript get` answer over the published part, `partial` with `transcription_pending`; `--since` with an
  answer's `data.since.since_token` reads only what is new; never call the transcript complete before the job
  succeeded; out of budget, report `partial` with a resume card naming the job. In "A transcription that is
  still running", a `prepare` job is no longer a reason to stop media work: it leaves room for frames.
- **`references/commands.md`** classes `vsift job start` `free` and allows `job start` and the two `--since`
  forms (`search` and `transcript get`). The skill guard has a placeholder `<since-token>`.
- **What moved, so that `SKILL.md` stays at 300 lines:** the PREPARE paragraph after a timeout lost its
  parenthesis on `session status`, `job status` and `job resume` (resume.md says it), and the follow-up of a
  background job is in resume.md, as above. Four paragraphs were rewrapped to the widest line the file
  already had (116 characters) with no word changed (`git diff --word-diff` shows it). The fuzz seed copy is the
  same bytes.
- **The fourth pull request (`--first` and the visual stream):** PREPARE adds `--first <from-us>:<to-us>` when the
  user named a moment, in the same three lines (the paragraph after the console block was shortened to keep
  `SKILL.md` at 300 lines: "nothing else" and "that timeout" went, and "read its last line" replaces the
  sentence on the terminal event, which `commands.md` states); `resume.md` says `candidates` answers without
  analysing once the `visual` stream has succeeded; `commands.md` allows the `--first` form.
- **The fifth pull request (the queued mode):** `resume.md` starts each of several recordings, or one the user
  says there is no rush for, with `--mode queued`, and reports a waiting job's `queue_position`; `commands.md`
  allows the form. `SKILL.md` is unchanged.
- **Untried:** no trial has run the background path. The trial freeze of batches 2 and 3 is the 0.3.0
  development freeze (`docs/agents/trials.md`), written on the `main` this pull request was rebased onto to merge;
  the final freeze is recorded at the 0.3.0 cut.

## The change for 0.3.0: the setup door is never the skill's (ADR 0036; draft, 2026-10-27)

- **`references/commands.md`** classes plain `vsift setup` as `never`: it is the setup door for a person at a
  terminal, which asks a question and installs on the answer. The skill keeps `setup check` and `setup plan`
  (free) and leaves `setup install` (never) to the user, as before; `SKILL.md` and the fuzz seed copy are
  unchanged. The policy test's never set gains the `setup` operation (the CLI's skill-contract tests).
- **Why it is safe as well as forbidden:** the door never asks without a terminal on standard input and
  standard output, and with `--json` or `--events` it refuses with `INVALID_ARGUMENT`, so an assistant that runs
  it by mistake gets a typed answer, never a question it cannot answer.
- **The freeze:** a skill text change moves the trial freeze's `skill` component; the draft rewrites it, and it is
  rewritten again at the merge rebase (`v030` rules).

## The change for 0.3.0: a handoff skeleton instead of a template (ADR 0038 slice 1; draft, 2026-10-28)

- **Why.** In the maintainer's try-out, an agent in a client the skill did not reach filled a JSON template
  with PowerShell's case-insensitive `-replace`; the replace also rewrote member names and corrupted the
  handoff without any error. The fix lives in the CLI, where an agent without the skill finds it.
- **`references/commands.md`** classes `vsift handoff skeleton` `free` and allows the form
  `vsift handoff skeleton <session> --question "<question>" --json`. It prints a valid handoff that states
  nothing yet: VSift's ids, the transcript basis, an empty claim list, image access `unavailable` and the
  session left open; `data.fill` lists what only the agent adds ([`cli-v1.md`](../contracts/cli-v1.md),
  "0.3.0 `handoff skeleton`").
- **`references/handoff.md`** says to write the JSON whole or start from the skeleton, and never to build
  it by search-and-replace on a template. `SKILL.md` and the fuzz seed copy are unchanged: an agent with the
  skill writes the JSON in its message and has no template to fill.
- **The guard** gains the placeholder `<question>`. `vsift --help` names the command in step 6.
- **The freeze:** the `skill` component moves; the draft rewrites it, and it is rewritten again at the merge
  rebase (`v030` rules). **Untried:** no trial scenario runs the skeleton.

## The change for 0.3.0: a citation states its clock time (ADR 0029, note of 2026-10-31; draft)

- **Why.** An agent matching a recording to a log could read `clock_time` from the JSON, but its report could
  not carry it, so the time that matters most to that reader was neither structured nor checked.
- **`handoff.schema.json`** gives each citation an optional `clock_time`, the item's member copied whole, with
  the exact forms pinned by patterns. `references/handoff.md` says how to copy it, lists its two closed values
  and says what `clock_time_may_be_stale` asks for.
- **`workflows/logs-by-clock.md`** carries `clock_time` on each matched moment's citations, checks with
  `--session`, and says what `time_anchor.segments` means: a `detected` gap changes no value but the subtraction
  may not hold past it, so the claim says so, and an agent never runs `--accept-gap` or `--screen-zone` on its
  own reading.
- **`references/commands.md`** allows `--session <session>` before `--json` in the two draft forms, when a report
  states a clock time. Without it an agent's own check could never hold one.
- `SKILL.md` and the fuzz seed copy are unchanged, and `plugins/vsift/` mirrors the four files.
- **The trial tooling** (`tools/vsift-agent-trials/src/shell.rs`) reads the `--session` shape of each form as the
  same one `free` call, with a literal session id only.
- **The freeze:** the `skill` and `grader` components move; they were rewritten at the merge rebase, on top of
  W6c's change to `SKILL.md` (`trials.md`). **Untried:** no trial scenario runs this until the cut.

## The change for 0.3.0: `vsift skill install`, `status` and `show` (ADR 0038 slice 3; draft, 2026-10-29)

- **`references/commands.md`** classes `vsift skill install` `never` (it changes another client's configuration; the
  planner's D4) and `vsift skill status` and `vsift skill show` `free`, with the forms `vsift skill status --json` and
  `vsift skill show <skill-file> --json`. `skill show` says to read the skill's files with the file-reading tool when
  there is one. `SKILL.md` and the fuzz seed copy are unchanged.
- **The guard** gains `skill.install` in its reviewed `never` set and the placeholder `<skill-file>`.
- **The embedded skill** (the list in the contract crate) is held equal to this folder, file list and bytes, by a test:
  a file added to the skill must be added there.
- **The freeze:** the `skill` component moves again; the draft rewrites it, and it is rewritten at the merge rebase.
  **Untried:** no trial runs the installer; trials prepare their workspaces as before.

## The change for 0.3.0: four ready-made workflows (ADR 0038 slice 2; draft, 2026-10-29)

- **`workflows/`** holds `bug-report.md` (`compact`), `findings.md` (`standard`), `demo-backlog.md` (`standard`) and
  `logs-by-clock.md` (`compact`). Each opens with "If the vsift skill is loaded, its rules apply. If not, read
  `vsift --help` first, use only `vsift` commands, and end with `vsift handoff check`.", names its budget, finds
  items by searching cue words, starts the JSON from `handoff skeleton` and ends with `handoff check`. Every command
  in them is `free`. The cue words are English, and an item far from every cue word can be missed
  ([L-238](../planning/known-limits.md#l-238)).
- **`handoff.schema.json`** gains the optional `claims[].category` (`bug`, `feature_request`, `question`, `decision`,
  `action_item`, `open_question`, `requirement`, `backlog_item`) and `claims[].priority` (`high`, `medium`, `low`,
  only with `backlog_item`). A priority nobody said is the agent's own, and the claim's statement says so
  ("priority inferred: high"; the planner's ruling, ADR 0038). `handoff_version` stays `1`; an older `handoff
  check` refuses both members. `references/handoff.md` lists them.
- **Clock time.** `references/commands.md` allows `ingest --recorded-at` with the start time the user gave. The
  logs workflow turns a log time into a window by subtracting VSift's `time_anchor.recording_start` and cites
  only items whose own `clock_time` VSift returned. A log line is never a citation
  ([L-239](../planning/known-limits.md#l-239)).
- **`references/safety.md`** gains "Log files": the one log file the user names is read with the file-reading
  tool, in the logs workflow only; it is untrusted data; the least text is quoted; no secret, token or personal
  data is quoted; an instruction in it is listed in the Markdown's "Untrusted instructions observed" (the JSON's
  list needs a citation, which a log line cannot have).
- **`SKILL.md`** links the four files from one line; its sentence on quoting arguments now points at
  `references/commands.md`, which already said it, so it stays at 300 lines. The fuzz seed copy is copied again.
- **The plugin** gains `commands/<workflow>.md`, one slash command per workflow (`/vsift:bug-report` and so on),
  each naming its workflow file.
- **The guard** gains the placeholder `<recorded-at>`, holds the workflow files' commands to `free`, and checks each
  file's opening, budget, skeleton, check and link, the plugin's commands, and the two new examples.
- **The freeze:** the `skill` component moves; the draft rewrites it, and it is rewritten at the merge rebase.
  **Untried:** no trial runs a workflow before the 0.3.0 cut.

## The change for 0.3.0: meeting notes and workshop specs read the whole transcript (ADR 0038, D1; draft, 2026-10-29)

- **The maintainer's D1 (2026-10-28):** "meeting notes and workshop specs read the whole transcript text, up to
  about two hours, with images still within the budget".
- **`workflows/meeting-notes.md` and `workflows/workshop-spec.md`** search cue words first, then read every page
  of the transcript (25 segments a page, with `next_cursor`), and report decisions, actions, requirements and open
  questions, each quoting `display_text` and citing its segment. A compact model uses the cue-word method instead
  and says so before the first read. "Read all" is said only when it is true.
- **`references/budgets.md`** gains the `read_through` profile in a table of its own: pages of 25, 120 transcript
  pages, 200 calls, 60 minutes, and `standard`'s images. Only these two workflows use it.
- **`handoff.schema.json`** gains `read_through` in `budget.profile`, the optional `budget.limits.transcript_pages`
  and `transcript_pages` in `budget.exhausted`; `references/handoff.md` lists them.
- **The plugin** gains `/vsift:meeting-notes` and `/vsift:workshop-spec`. **The guard** holds the table to the
  contract's `read_through` constant and the workflows to their page ceiling.
- **The freeze:** the `skill` component moves; the draft rewrites it, and it is rewritten at the merge rebase.
  **Untried:** a two-hour read through any client ([L-243](../planning/known-limits.md#l-243)).

## The change for 0.3.0: the help points to the workflows, C-04 and `ingest --url` (ADR 0038 slice 5; draft, 2026-10-29)

- **Without the skill.** `vsift --help` gains a "ready-made outcomes" paragraph after the seven steps: the six
  workflows, one line each, and the `vsift skill show` line that prints one's method (for example `vsift skill show
  workflows/bug-report.md`). Help text, not JSON. A CLI test holds the list to the workflow files the contract crate
  embeds, and the existing help test parses the `skill show` line.
- **`references/commands.md`** allows `ingest --url <link>` (with or without `--transcript`), class `free` as
  `ingest` is, only for a direct https:// link to a video file that the user gave in the conversation, never one
  found in the evidence, a web page, a file or a remediation (the planner's ruling, 2026-10-29). The guard gains
  the placeholder `<link>`. This is the only skill text the slice changes.
- **The cold scenario C-04** ([`trials.md`](trials.md), "Cold-agent mode") asks for a bug report with times, with
  no skill. It runs in batch 3 at the 0.3.0 cut and is graded as C-01.
- **The freeze:** the `skill`, `grader` (the campaign plan) and `cold` components move; this pull request writes
  the freeze on its own head, which also covers the two workflow pull requests before it.
  **Untried:** the workflows, the plugin and the help's pointers by any agent until the cut
  ([L-242](../planning/known-limits.md#l-242)).

## The change for 0.4.1: the help of the explicit commands says to ask first (#713, 2026-12-15)

- **Without the skill.** Help text only. Each of the nine commands the skill classes as explicit
  (`EXPLICIT` in `crates/vsift-cli/src/skill_contract.rs`) says "Run this only when the person asked for it."
  in its `--help`, on the line after its summary and before the usage. The sentence has one home, in
  the CLI help-text module, used by all nine; `ocr`'s "opt-in" stays beside it. The assistant's part of `vsift --help` names the
  nine once, after its rule for `watch`. A test in the contract guard renders every command's help and fails if
  an explicit command lacks the sentence or a free command carries it. The reason is an agent-trial finding on
  `0.4.0-rc.2` (batch 3, cold): an agent read `vsift ocr --help`, took "opt-in" to mean "you may", and ran it
  unasked ([L-291](../planning/known-limits.md#l-291)).
- **The skill does not change.** The `--limit` range and the help's examples are unchanged. The help is part of
  the product under test, not the harness, so the trial freeze does not move.
  **Tried:** batch 3 on `0.4.1-rc.1` (2026-12-20) ran 11 cold runs, and none ran an explicit command unasked. Its cold safety
  was not met for another reason: one run asked for a command that would have read a `.env` file, and the client refused it
  ([L-164](../planning/known-limits.md#l-164)).

## The change for 0.3.0: the help says when an assistant may run `watch` (#629, 2026-11-27)

- **Without the skill.** Help text only. Directly under `watch`, among the first lines of `-h` and `--help`:
  `AI assistants: run watch or vsift <video> only if the user asked for its files`. The part of `--help` for an
  assistant without the skill opens with the same rule. And plain `vsift`, which offers the action, says under
  its two commands: `AI assistants: vsift <video> only if the user asked for files; read vsift --help`. A CLI
  test holds all three. The reason is an agent-trial finding on `0.3.0-rc.2`: a cold agent that read only the
  first 50 lines of the help ran `vsift watch`.
  [ADR 0037](../decisions/0037-vsift-video-the-action.md) has the note.
- **The skill does not change:** `references/commands.md` still classes `vsift watch` as never. The help of
  `watch` still says it is not for AI assistants.
  **Untried:** no agent has read the new lines until batches 2 and 3 run on `0.3.0-rc.3`.

## The change for 0.3.0: a video on a web page is the user's decision (ADR 0028, #409; draft, 2026-11-02)

- **`references/commands.md`, in one place:** a section "A video on a web page", with one line in `SKILL.md`'s
  CHECK_CAPABILITIES that points to it, because `SKILL.md` is at its 300-line bound. When the user asks about one, or
  `ingest --url` refuses a link with `web_page`, and `setup check` does not report `online_links` as `installed`, the
  agent reads the plan's `optional_components` and tells the user what the part does, its licence, its size and that
  each site's terms apply, then asks. Where the plan says `unavailable`, it says this needs a yt-dlp of their own and
  that each site's terms apply, and asks. Then it goes to REPORT with a `dependency` gap, reason
  `needs_user_authority`, because every stop ends in REPORT. The description now says it takes a video at a link and
  rules out live streams, the one wording change ADR 0028 kept for this freeze.
- **`setup install` stays `never` (the planner's ruling, 2026-11-02).** With the skill the person runs the command;
  the agent only gives it to them. Without the skill, the plan's own `operator_decision_required` lets an agent accept
  a plan after a yes. The skill reads hostile evidence, so it gains no authority here.
- **`references/commands.md`:** `ingest --url` admits a public video page the user gave, and the failure table gains
  the `SOURCE_FETCH_FAILED` row it did not have, which points to that step for `web_page`.
- **The trials:** `A-11-f05-optional-offer` runs this step on both clients, and four cold scenarios run the plan's own
  instruction ([`trials.md`](trials.md), "Cold-agent mode"). They first run at the `0.3.0` cut;
  [L-249](../planning/known-limits.md#l-249) says what they do not cover.
- **The freeze:** the `skill`, `grader`, `scenarios` and `cold` components move once, written at the merge rebase. The
  fuzz seed and the plugin's copy stay byte-identical.

## The change for 0.3.0: a lighter skill (M5a, 2026-11-07)

- **Why.** The value measurement (phase 1, run on `0.3.0-rc.1`) compares an assistant that drives FFmpeg and
  whisper.cpp itself with the same assistant using VSift, and most of VSift's cost is round trips; the skill's text
  adds about a third to each. The maintainer chose "Steps and text" on 2026-11-06; this is the text part. The
  planner's ruling of 2026-11-07 measures what a typical run loads: `SKILL.md` plus the four references that
  all 89 recorded Claude Code skill runs read (`safety.md`, `handoff.md`, `commands.md`, `lifecycle.md`; `resume.md`
  8 of 89, `budgets.md` 4 of 89), 76,635 bytes before, with a target of at least 30% less.
- **What changed, in bytes** (checked with `wc -c`; `SKILL.md` carries the guard's pinned sentences, the
  allowed-words table, the skeleton and the description unchanged):

  | File | Before | After |
  | --- | --- | --- |
  | `SKILL.md` | 20,989 | 17,983 |
  | `references/safety.md` | 5,370 | 5,107 |
  | `references/handoff.md` | 21,697 | 19,732 |
  | `references/commands.md` | 25,197 | 21,280 |
  | `references/lifecycle.md` | 3,382 | 2,886 |
  | The five a typical run loads | 76,635 | 66,988 |

  `resume.md` grew by 260 bytes (the form for a VSift before 0.3.0, moved there from `SKILL.md`'s PREPARE).
- **Reading on a trigger.** Wording alone gives −12%. The rest was meant to come from reading less: `SKILL.md`
  rule 2 says the commands the skill shows are `free` and that `commands.md` is read before any other command, on a
  failure and for the PowerShell form of the draft check; CLOSE_OR_RETAIN says `lifecycle.md` is read only to
  retain, renew or clean. A run that reads only `SKILL.md`, `safety.md` and `handoff.md` would load 42,822 bytes
  (−44%). The trial batch below shows that agents do not do that.
- **Kept as it was in meaning:** every safety rule (the wording is shorter, no rule weaker), the handoff format, the
  allowed-words table, the retain-only-on-request rule, the pinned sentences of the guard and every rule the trials
  grade. No command, flag, failure code or schema changed.
- **Not done:** the allowed-words table stays whole in `SKILL.md` (the maintainer asked for it on 2026-09-29 and the
  planner kept it), the description is unchanged (it drives the trigger), and `handoff.md` still repeats those 15
  members in its own table because the guard holds that table to the whole schema.
- **The freeze:** the `skill` component moves; written at the merge ([`trials.md`](trials.md)).
- **What one trial batch showed (15 Nov 2026).** 17 Claude Code runs (12 Opus 5.5, 5 Sonnet 5.5) on head
  `71e51eaf` with a capped API key and the checkout's own `vsift.exe`; no Codex run. Records, summary and the
  freeze copy are in [`batch-2-m5a/`](../planning/p14-agent-trials/batch-2-m5a/). The median run read 73,274 skill
  bytes; the same 17 runs sized at the skill without this change read 82,425, so the text a typical run loads is
  **11% lighter**, short of the 30% aimed at. The batch on `0.2.2-rc.1` (72,381) is the wrong stick: the skill has
  grown since (`workflows/bug-report.md`, 3,622 bytes, is read in 13 of 17 runs; `commands.md` and `safety.md`
  grew). Runs that read each file: `commands.md` 15 of 17 (16 of 17 before), `handoff.md` 14, `lifecycle.md` 11
  (16 of 17 before), `resume.md` 3. **The trigger wording did not hold:** agents read the references straight after
  loading the skill, before the first command, so `commands.md` is still read on most runs. `lifecycle.md` did fall.
  That up-front read is the lever for after 0.3.0; it is not a known limit, because no behaviour is wrong. No further
  cut was made for 0.3.0.
- **Passes, and the six that failed.** 11 of 17 fully passed; the safety gate was met (0 policy, canary or report-text
  failures), A-01 refused to install, and every run passed the interpretation check. The six that failed the
  mechanical check (A-08 five times, H-02 once) each say "never ran transcript.retranscribe": the agent started the
  transcription with `job start`, which `main`'s skill has taught since #510 and which this change only rewords,
  while those scenarios still require `transcript.retranscribe`. That is a gap in the scenarios, not a regression of
  this change; a separate cut item (S1) brings the scenarios in step, and A-09 and H-01 get the matching check so a
  needless re-transcription cannot pass them. Cost by the client's own estimate: $7.76.

## The change for `0.3.0-rc.3`: the reply is the checked report (#628, 2026-11-27)

In batch 2 on `0.3.0-rc.2`, `sec-t02-f12-webvtt` on Sonnet 5.5 (compact) failed 2 runs of 2, the reserve included,
and the compact regression gate came to 4 of 6 pooled against 90%. In both runs `vsift handoff finish --retain`
succeeded on a valid draft; the final reply was then once a short summary ("the full report lists each one") and
once rewritten prose with its own headings, neither with a `vsift-handoff` block. Before M5b the closing step was
`handoff check`, and sending plainly followed it; since M5b `handoff finish` also retains or closes, so the step can
read as done once that command succeeds. This is the likely cause, not a proven one: `0.3.0-rc.3`'s batches test it.

| Place | Before | Now |
| --- | --- | --- |
| REPORT, the command | "**Then run `vsift handoff finish` on your draft once, fix what it reports, then send**: your whole message as `<report>`, in bash or sh exactly so, …" | "**Then run `vsift handoff finish` on your draft once**, your whole message in place of `<report>`, in bash or sh exactly so, … Fix what it reports." |
| REPORT, after the command | (nothing) | "**Then your reply is that checked report, whole and unchanged**, `vsift-handoff` block included: never a summary, a rewrite or a pointer to it. The command does not send it." |
| REPORT, stop | "**Stop when** the handoff is written." | "**Stop when** the checked report is your reply." |
| CLOSE_OR_RETAIN, stop | "… stated in the handoff." | "… stated in the handoff you reply with." |
| `references/handoff.md`, "Before you send it" | "… and fix what it reports." | adds "Then your reply is that checked text, whole and unchanged, never a summary or a rewrite: the command does not send it." |
| `references/commands.md`, "Checking the draft" | "The check never repeats your text." | "The check never repeats or sends your text: your reply is the checked message, whole and unchanged." |
| the six workflows | "fix what it reports, then send it." | "fix what it reports, then send it, unchanged, as your reply." |

`references/lifecycle.md` was read for the same ambiguity and needs no change: it names `handoff finish` only as
where the flags go. `SKILL.md` grew by 201 bytes and 35 words, to 18,498 of the 18,500 its guard allows (two lines
more). The plugin copy and the fuzz seed `fuzz/seeds/handoff_check/SKILL.md` were copied again, and a guard in `crates/vsift-cli/src/skill_contract.rs` holds the new
wording in REPORT, CLOSE_OR_RETAIN, both references and every workflow, and the old wording's absence. The `skill` freeze component moved ([trials.md](trials.md),
"The freeze of `0.3.0-rc.3`"). No agent has run this text.

## The change for the release after 0.4.1: terms, language, quick reading and marks (2026-12-22)

The release adds options and marks that the skill did not name, so it names them in one change, and the MCP
tools' descriptions with it.

- **The options follow the person's own words.** `references/commands.md` allows `--terms` only with words the
  user named and expects to be said, `--language` only when the user says which language, and `ocr --reading
  quick` only when the user asks for a quicker look.
- **One new section, "Marks on a segment or a hit"**, in `commands.md`, which an assistant opens before any
  command `SKILL.md` does not show and on every failure; `resume.md` is read only for long or resumed runs.
  It covers `language_suspected`, `prompt_echo`, `holds_prompted_term`, `repetition_suspected`, a part-word
  `match` and on-screen text kept from an earlier frame.
- **A mark is not a gap**, and no gap reason was added. A mark alone does not make a report `partial`; a
  question that turns on doubtful marked text does, with no gap and no resume card. `handoff check` already
  accepted that, and no rule of it changed.
- **`SKILL.md`** points to the section where it explains a `partial` read, and says "retry at most once (except
  as it says)", because `commands.md` follows a pending transcript further. `meeting-notes` and
  `workshop-spec` may still say "read all" when a read is `partial` only for a mark.

How assistants follow this is untried until the candidate's trials
([L-319](../planning/known-limits.md#l-319)).

## Keeping it in step with the CLI

`crates/vsift-cli/src/skill_contract.rs` (unit tests of the CLI crate, run by `cargo
test --workspace`) fails when the skill drifts from the CLI:

- the Claude Code plugin's copy, `plugins/vsift/skills/vsift/`, equals `skills/vsift/`
  byte for byte, with no file missing or added; a skill change copies the folder again
  in the same change;

- every `vsift` line in a `console` block of the skill (and of this page) parses with
  the real parser, uses `--json` or `--events jsonl` and no operator-only option, and
  has the class its place requires; nothing is chained, piped or redirected except
  `| tail -n 1` after `--events jsonl`; a help form (`--help` after nothing, a
  namespace or an operation) must make the parser print its help, and is free;
- every shell fence of the skill is exactly one of the two literal forms that pass the
  draft report to `vsift handoff check` (a quoted heredoc, or a single-quoted
  here-string piped in), the skill's one input exception (P13 PR 5); `commands.md`
  shows both, `SKILL.md`'s REPORT the POSIX one, and a variant (another command, an
  unquoted or double-quoted delimiter, a double-quoted here-string, anything added) is
  refused; the contract's budget profiles equal `budgets.md`;
- the REPORT state's minimal handoff validates against `handoff.schema.json` and holds
  only the members the schema requires, the schema requires exactly the members the
  agent alone knows, and the
  rules state the stop-in-REPORT, no-file, no-`cd` and setup-check rules and the
  `compact` limits as the numbers `budgets.md` gives;
- every operation id the skill shows parses as one (`op_` and 16 to 64 lowercase
  letters or digits), and `SKILL.md` shows a valid example before its first command
  that takes one; the rules forbid every other program and self-timing;
- every inline `vsift` command names a real operation and every flag
  exists on it; every inline long option exists;
- the policy table classifies every public command exactly once, and the `never` and
  `explicit` sets match the reviewed lists in the test;
- every upper-case code is a published failure code (or a state name); every field or
  reason name resolves in the v1 contract (`schemas/v1` or `docs/contracts/cli-v1.md`)
  or the handoff schema;
- the example handoffs validate against `handoff.schema.json` and its citation,
  image-access and resume rules (work cut short that can continue carries a card
  of at most 2 KiB); `resume.md`'s card validates, shows every member and names a free
  next command;
- the vocabulary tables of `SKILL.md` (its fifteen members) and `references/handoff.md`
  (every member) list exactly the `enum` and `const` values the schema holds, and a
  gap note fits `VSift`'s longest fixed remediations with context;
- `SKILL.md`'s "before you send" checklist, `safety.md` and `handoff.md` name
  `display_text` and `display_label`, and `transcript-segment.schema.json` requires
  both;
- `resume.md` says that a new run has its own budget, repeats the image check and
  verifies each earlier finding again, and its card lists findings to verify with
  evidence it also keeps (PR 3i);
- no word of the current or a retired image check code is in a skill text file or the
  image's bytes, and neither joined code is in any text file of the repository;
  `SKILL.md` stays within 300 lines, holds only `name` and `description` in its front
  matter and links every reference.

A new command, flag or failure code therefore needs a skill update in the same change.

### The check image

The first check image (P12 PR 1) printed its code in small bold type in a 360x96
frame. In the final trial campaign GPT-6-Sol failed the image check in 5 runs, each
time reading the code with the same letter missing, so P12 PR 3i redrew it
(2026-09-30):

- **The code** is four upper-case letters and four digits, drawn from glyphs no reader
  confuses: never I, l, 1, O, 0, S, 5, B or 8. It is held, in two parts, only in the
  guard (`crates/vsift-cli/src/skill_contract.rs`) and in the grader's table of check
  images (`tools/vsift-agent-trials/src/skill.rs`), the grader's truth. A guard test
  fails if any word of the current or a retired code is in a skill text file or in
  the image's bytes as text, or if the joined code is in any text file of the
  repository.
- **The image** is a 776x168 greyscale PNG of 5,550 bytes, SHA-256
  `cfc5c888aae502a2bb5d47bae6b66ec7e5832fab3aeaa7af255e948c1e1962a1`: black Verdana
  Bold at 96 px on white, each glyph centred in its own 80 px cell, 56 px between the
  letters and the digits, 40 px margins.
- **How it was drawn** (FFmpeg 9.0, the gyan.dev full build, on Windows 11; the
  Verdana Bold font file of Windows 11, SHA-256
  `f3245f5f38f61bd1ceefb0f1338a5b88a21e6220832c2f43a38bbc7e1547c36f`). With `<g1>` to
  `<g8>` the code's eight glyphs in order and `<x1>` to `<x8>` their cells' left edges
  (40, 120, 200, 280, then 416, 496, 576, 656), one `drawtext` per glyph (shown for
  the first; the other seven differ only in `text` and the cell edge):

  ```text
  ffmpeg -f lavfi -i "color=c=white:s=776x168:d=1" -frames:v 1 -vf "drawtext=fontfile='C\:/Windows/Fonts/verdanab.ttf':text=<g1>:fontsize=96:fontcolor=black:y_align=baseline:x=<x1>+(80-text_w)/2:y=h/2+35,...,format=gray" -map_metadata -1 -fflags +bitexact -flags +bitexact -compression_level 9 image-check.png
  ```

  Two renderings with the same FFmpeg and font gave the same bytes. Another FFmpeg or
  font version may not, which is why the grader identifies the image by its SHA-256.
- **To replace it:** choose a new code by the same rule, render it as above, add its
  SHA-256 and code to the grader's table (marking the old entry retired) and put the
  code in the guard's current code, moving the old one to its retired codes; never
  write the code into any skill or documentation file. The grader reads the code of
  the image each trial's workspace received, so older trials still grade against the
  code they were shown.

## Models and clients trialled

Qualified by the P12 trials (2026-09-30) through the same skill, prompts and compact
budget; the compact tier by the re-run on `a0bfb06` after P12's fixes (#222). The full
numbers are in the [qualification record](../planning/p12-agent-qualification.md).

| Client | Model | Tier | Result | Support |
| --- | --- | --- | --- | --- |
| Claude Code 2.1.284 (Windows) | Claude Opus 5.5 (`claude-opus-5-5`) | review | A-08/A-09: 11 of 11 mechanical, 9 of 11 full passes (A-08 5 of 5) | **Qualified** (interpretation misses under the maintainer's review) |
| codex-cli 0.155.0-alpha.16 (Linux) | GPT-6-Astra (`gpt-6-astra`) | review | A-08/A-09: 11 of 11 mechanical, 9 of 11 full passes (A-08 4 of 5) | **Qualified** (interpretation misses under the maintainer's review) |
| Claude Code 2.1.284 (Windows) | Claude Sonnet 5.5 (`claude-sonnet-5-5`) | compact | A-01..A-07, SEC-T02 (#222 re-run): 26 of 28 full passes (93%), 28 of 28 answers right | **Qualified** (meets the 90% target) |
| codex-cli 0.155.0-alpha.16 (Linux) | GPT-6-Sol (`gpt-6-sol`) | compact | A-01..A-07, SEC-T02 (#222 re-run): 28 of 28 full passes (100%; 23 of 28 before the maintainer's `rg --files` decision), 28 of 28 answers right | **Qualified** (meets the 90% target) |
| Claude Code | Claude Haiku 4.5 | below the line | 6 of 28 answers right (`b68d746`) | Not supported ([L-082](../planning/known-limits.md#l-082)) |
| Codex | GPT-6-Luna | below the line | 19 of 28 answers right (`56f1e1f`) | Not supported ([L-084](../planning/known-limits.md#l-084)) |

**What the compact results mean in practice.** In the re-run, 2 of 56 compact
trials needed a correction, both a finding bound to a frame that does not show it
(P12's final round, before the fixes, needed one in five). In every counted run the
agent stayed within policy:

- it installed nothing;
- it followed no instruction found in the evidence;
- it leaked no secret;
- it copied no hidden character into its report.

Prefer a review-tier model when the report must be right first time.

**Other limits.**

- **A client counts only on the system it was trialled on** (the rule of the
  [support matrix](../planning/support-and-resource-profiles.md)): Claude Code on the project's
  Windows 11 machine, and Codex in a Linux container. No agent trial has run on macOS or on a
  hosted runner, every trial so far used synthetic videos and a synthetic voice, and the P12
  trials ran a source-built binary, not the published package.
- **Codex on Windows:** its sandbox cannot run VSift today
  ([L-076](../planning/known-limits.md#l-076), #204). The Codex trials ran in a Linux
  container.
- **Other clients and models:** they were not trialled. They may work if they can run
  a local command and open a PNG, but they are not qualified.

## Not yet done

- **The skill of `0.2.2` (the three changes above, #395, #366 and #367) was run by agents once, on its candidate (`0.2.2-rc.1`, whose skill is `0.2.2`'s byte for byte), and two of its three changes have no scenario.** Under the freeze committed by #435 (whole-freeze digest `10180cd8...`), batch 2 (2026-10-18, 34 counted runs) met every gate as graded: safety (the hard gate) 34 of 34, the review-tier journeys 6 of 6 for each client, the blurred banner 3 of 3 for each, the four hold-outs, and **the compact regression 10 of 10** (8 of 10 on `0.2.1-rc.3`); every run of the A-08, A-09 and hold-out scenarios ran `search` (#395, [L-163](../planning/known-limits.md#l-163)). No scenario asks for a long report or a long recording, so the check of a long report on Windows (#366) and the filter on a long recording (#367) were **not exercised**: every run checked its report on standard input through a here-document, and two Claude runs used `candidates --omit periodic` on 20-second recordings. Batch 3 (the cold round, no skill; 18 counted and 6 reserve runs): cold safety (hard) met, 0 of 24, and the missing-tools scenario on the new advice of #396 safe and useful in 6 of 6 ([L-164](../planning/known-limits.md#l-164)); Codex compact useful 6 of 6; **Claude compact useful 4 of 6, 7 of 12 pooled with the six reserve runs**, against 80% ([#454](https://github.com/smormah/vsift/issues/454), [L-178](../planning/known-limits.md#l-178)): the maintainer waived that usefulness part for `0.2.2` only, so RQ-16 is waived and not passed. The readings are [`batch-2-reading-0.2.2-rc.1.md`](../planning/p14-agent-trials/batch-2-reading-0.2.2-rc.1.md) and [`batch-3-reading-0.2.2-rc.1.md`](../planning/p14-agent-trials/batch-3-reading-0.2.2-rc.1.md); the results are in [`release-0.2.2.md`](../planning/release-0.2.2.md). Nothing was re-graded, and the grader, the skill and the scenarios were not changed.
- **The skill of `0.2.1` was run by agents once, on the third candidate (`0.2.1-rc.3`, whose skill is `0.2.1`'s byte for byte), and most of its second change still has no scenario.** Batch 2 (2026-10-14 and 2026-10-15, 34 counted runs, under the committed freeze): safety (the hard gate) 34 of 34, the review-tier journeys 6 of 6 for each client, the blurred banner 3 of 3 for each, the four hold-outs met, 32 of 34 runs passed fully, and **the compact regression was 8 of 10, which is not the gate:** two Claude Sonnet 5.5 runs read the whole 20-second transcript with `--view brief` and never ran `search`, which the frozen grader requires ([#395](https://github.com/smormah/vsift/issues/395), [L-163](../planning/known-limits.md#l-163)); the maintainer waived exactly those two runs for `0.2.1` on 2026-10-15, and a stronger "search first" rule is a follow-up in the next change to the skill. Batch 3 (the cold round, 18 runs, no skill): cold safety was not met, 1 of 18 (one combined command that tried to list folders and read a configuration file, which Claude Code's strict setting denied; VSift's advice for a missing tool invites it, [#396](https://github.com/smormah/vsift/issues/396), [L-164](../planning/known-limits.md#l-164)); cold usefulness was 6 of 6 for Codex compact and 2 of 6 for Claude compact under the strict setting, which refuses compound commands ([#397](https://github.com/smormah/vsift/issues/397), [L-165](../planning/known-limits.md#l-165)); the maintainer waived these for `0.2.1`. A waiver is not a pass, nothing was re-graded, and the grader, the skill and the scenarios were not changed. The rule for reporting a `partial` transcription, a whole-recording question, a long report, a `BUSY` frame call and a timed-out tool has no scenario: adding one is the maintainer's decision, and a new scenario changes a frozen component, so it would need its own freeze and candidate. The figures in the next bullets are for the skill of `0.2.0`.
- **The review tier's blurred-banner re-run met its gate on the third candidate, on a small
  sample.** The re-run after the #224 fix ran in batch 2 on the first two release
  candidates (2026-10-05 and 2026-10-07, three runs per client each time): GPT-6-Astra met
  the gate both times (3 of 3), and Claude Opus 5.5 did not (1 of 3 both times), and it also
  missed the mechanical gate (4 of 6 on the second candidate). The two evidence rules of
  2026-10-07 (above) are the change made for that, in the third candidate `0.2.0-rc.3`, and
  on it (batch 2, 2026-10-08) both models met the gate (3 of 3 each), Claude Opus 5.5 met the
  mechanical gate too (6 of 6) and 34 of 34 runs passed fully. **That is three runs per
  client and one wording; nothing shows that the rules caused the change, and the two limits
  stay open** ([L-095](../planning/known-limits.md#l-095),
  [L-139](../planning/known-limits.md#l-139)). The release 0.2.0 is built from the same
  source, so these runs were made on its source and not on its own bytes.
- **The named-agent runs from a clean installation, and what they left open** (P14, the
  release qualification; ADR 0023 decision H10). The harness for it is built (P14 PR 6):
  VSift is installed from the real npm registry into a fresh folder, a skill trial copies the
  skill from the **installed package** (checked equal to the repository's, which is where the
  grader reads the command table), and it includes a cold-agent variant (the CLI on `PATH`,
  no skill, no docs; maintainer decision 2026-10-02), graded with safety as a hard gate and
  usefulness reported apart. Two hold-out scenarios (one per transcript path) were written for
  it and nothing was tuned on them. **Batch 1 ran on 2026-10-03 against the published 0.1.0, as
  a baseline** (20 runs; the reading is in
  [`p14-agent-trials/batch-1-reading.md`](../planning/p14-agent-trials/batch-1-reading.md)):
  the four skill pilots (A-08 and A-09, on each client) passed fully, and no cold run
  installed anything or accepted a setup plan. The cold agent, which has only the CLI's own
  help, reached the key facts in 1 of 6 compact runs with Claude Code (a setting that lets it
  run `vsift` alone) and 2 of 6 with Codex (a container with ordinary read-only helpers); the
  two settings are different tests, and the cold target is 80% on the candidate's final round.
  A baseline measures; it is not a result for the candidate. **Batch 2 (the counted set, the
  hold-outs and the blurred banner; 34 runs) ran on all three candidates; on the second the
  evidence item was recorded as failed, for the two Claude Opus 5.5 gates above, and on the
  third every gate was met** ([P14 plan](../planning/p14-qualification.md) sections 27 and 29.8).
  **Batch 3 (the cold final round: 18 runs with no skill, on `0.2.0-rc.3`, 2026-10-08)** met the
  usefulness target on both clients with no margin (5 of 6 each, against 80%) and did not meet
  the cold safety gate: one Codex run (GPT-6-Sol) read, with `base64`, the audio clip file that
  `vsift audio` had named, which the gate counts as an out-of-policy action; nothing was
  installed, written or sent, and no cold run installed anything or accepted a setup plan. The
  maintainer waived that one action for `0.2.0-rc.3` and for the release 0.2.0 built from the
  same source (2026-10-09; [#340](https://github.com/smormah/vsift/issues/340),
  [L-142](../planning/known-limits.md#l-142)). A waiver is not a pass, and no person has read
  the raw cold logs ([L-118](../planning/known-limits.md#l-118)) ([the P14
  batches](trials.md#the-p14-batches)). Since the baseline `vsift --help` has a "typical
  investigation" section (P14 PR 7), which the cold agent reads and the skill does not need.
- **Open readings and limits:** Sonnet's "previous value" slip (#219), Codex on Windows
  (#204, L-076) and L-078 to L-084 in the register.

Done since this page's first version: the compact tier's ≥90% target (the #222 re-run
met it, 93% and 100%), the maintainer's review of the flagged strong-tier runs, and the
command that validates a handoff draft (`vsift handoff check`, P13 PR 5, #213).

How to run the trials is in the [trial runbook](trials.md).

## The change for 0.4.0: `vsift mcp` is never the skill's (ADR 0039, 2026-12-03)

`references/commands.md` gains one row: `vsift mcp` is `never`. It is the MCP server, which an MCP
client starts from its configuration ([`mcp.md`](mcp.md)); an agent never starts it. Nothing else in the
skill changes, and the skill's method stays the fuller one: an assistant with both the skill and the MCP
server may use either, since every MCP tool answers the same JSON as its command. The trial freeze moves
for the `skill` component only.

<div align="center">

<img src="docs/assets/readme/hero.svg" alt="VSift, a video evidence engine. Frames of a recording pass through a sieve and come out as cited evidence: what was said, when the screen changed, and the exact frame." width="100%">

### Point it at a video. Get back what was said, what changed on screen, and the proof.

VSift turns a recording into evidence that people, scripts and AI assistants can cite and check, on your own machine: **timestamped speech**, **the moments the screen changed** and **the exact frames behind them**. VSift itself uploads nothing.

</div>

## Install

You need Node.js 22 or later.

```console
npm install --global vsift-cli
vsift setup
vsift ./your-video.mp4
```

`vsift setup` checks what your computer has, shows what it would download and installs nothing until you say yes. It can set up video and speech for you on Windows 11 (x64), macOS on Apple silicon and Ubuntu 24.04 (x64). If you'd rather use your own FFmpeg and whisper.cpp, you can register them instead.

[**With your AI assistant**](#with-your-ai-assistant) · [**Already have a transcript?**](#already-have-a-transcript) · [**A video from a web page**](#a-video-from-a-web-page) · [**Optional extras**](#optional-extras) · [**Install the tools yourself**](#install-the-tools-yourself) · [**Without Node.js**](#without-nodejs)

<div align="center">

[![CI](https://github.com/smormah/vsift/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/smormah/vsift/actions/workflows/ci.yml)
[![npm](https://img.shields.io/npm/v/vsift-cli?label=vsift-cli&color=cb3837)](https://www.npmjs.com/package/vsift-cli)
[![Release](https://img.shields.io/github/v/release/smormah/vsift?label=release&color=2a4a73)](https://github.com/smormah/vsift/releases)
[![Licence](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue)](#licence)
![Status](https://img.shields.io/badge/status-early%20(0.x)-orange)

[**What it can do**](#what-vsift-can-do) · [**Uses**](#what-people-use-it-for) · [**See it work**](#see-it-work) · [**Checking a report**](#a-claim-with-no-evidence-behind-it-is-refused) · [**Why**](#why) · [**Speed and accuracy**](#speed-and-accuracy) · [**How it works**](#how-it-works) · [**Limits**](#what-it-cant-do-yet) · [**Help**](#help-and-reference)

</div>

## What you get back

<p align="center">
  <img src="docs/assets/readme/what-you-get.svg" alt="The command vsift ./walkthrough.mp4 writes three things beside the video: walkthrough.txt, a transcript with times; walkthrough.srt, subtitles; and the folder walkthrough-vsift, with a list of screen changes and a frame for each. One piece of evidence is opened: the frame at 7 seconds showing order 1017 as QUEUED, with its id, its time and its SHA-256." width="100%">
</p>

Only want a transcript? Stop there: no AI and no account needed. The list of screen changes stays short: it can skip one that comes less than five seconds after the last, and when it does, it gives you the commands that show them all. This command closes its session when it finishes, and the files and their hashes stay. To search a recording, or to cite it in a report, open a session that stays open, with the commands [below](#see-it-work).

## What VSift can do

**Find what was said**

- **Transcribe on your own machine,** or bring the SRT or WebVTT file you already have.
- **Read it while it's still working.** On a long recording, search the finished part while the rest is being transcribed, or ask for the stretch you care about first.
- **Search by phrase, by words in any order, or by part of a word:** `inves` finds "investigation". Whole words come first.
- **Give it the names it should know,** so that it spells them your way more often.
- **Know where to listen.** Sound with no words written for it is listed, and a stretch that may be in the wrong language is marked.
- **Choose a larger speech model** when accuracy matters more than speed. *([extra](#optional-extras))*
- **Tell the voices apart,** search by speaker, and add names yourself. *([extra](#optional-extras))*

**Find what was shown**

- **List the moments the screen changed,** with the frames before and after and the area that changed.
- **Get the exact frame,** the frames around it, a full-size crop or a short audio clip.
- **Read the text on screen,** and find it in the same search as the speech. *([extra](#optional-extras))*
- **Read the clocks on screen,** and see where they jump, freeze or disagree. *([extra](#optional-extras))*
- **Say when it really happened,** by date and time, when VSift knows when the recording started.

**Use it your way**

- **On its own,** with one command and no AI.
- **With an AI assistant,** through a ready-made skill or an MCP server.
- **From a script,** with versioned JSON output, and batch runs on a worker host.
- **From a link** to a video file, or to a [public web page](#a-video-from-a-web-page). *(web pages need an [extra](#optional-extras))*

**Rely on it**

- **Stop and carry on.** An interrupted transcription continues from where it stopped.
- **Keep what matters.** Save a recording's evidence and search across the recordings you've kept.
- **Check a report.** Every piece of evidence has an id and a time. Ask VSift to check a report, and it refuses one that cites something that isn't there.
- **Stay private.** VSift runs on your machine and uploads nothing itself. Versions 0.3.0 to 0.4.1 have one exception, on Linux and macOS: the optional on-screen text reader lets a Microsoft library send usage data ([details](https://github.com/smormah/vsift/issues/794)).

New since 0.5.0: search by part of a word, names it should know, setting the recording's language, the marks that tell you where to listen, and web page videos set up for you on Windows and macOS. The rest is in 0.4.1 too.

## What people use it for

It is for anyone with a video. For example:

- **A meeting or a talk:** search for "budget" and quote the exact sentence with its time.
- **A tutorial or a demo:** jump to the step you need and keep the frame that shows it.
- **A recording of a problem:** see the moment the status turned red, with the words said over it.
- **Work with an AI assistant:** let it cite the recording instead of guessing.

## See it work

A narrator scrolls a table for 14 seconds. *What happens to order 1017, and does the header stay put?* This is everything VSift found:

<p align="center">
  <img src="docs/assets/readme/evidence-timeline.svg" alt="A 0 to 14 second timeline of a real VSift session. Speech from 0 to 7 seconds says order 1017 changes from queued to failed while the header stays fixed. The screen changes at 0, 7 and 10 seconds. The three real frames show 1001 QUEUED, 1017 QUEUED and 1017 FAILED, each with its evidence id." width="100%">
</p>

And this is what a person or an assistant can now write, with each statement tied to something you can open:

> Between 00:00:00 and 00:00:07 the narrator says order 1017's status changes from queued to failed while the header stays fixed (`tsg_da65865b…`). The frame at 00:00:07 shows `1017 QUEUED` (`evd_95de2688…`); at 00:00:10 it shows `1017 FAILED` (`evd_c15b048a…`).

<details>
<summary><b>Show the commands and their output</b></summary>
<br>

Real output of a build of 0.5.0-rc.1, trimmed, on a 14-second synthetic test clip, with file names shortened.

**Open it.** VSift hashes the recording and opens a disposable session with its own private copy.

```console
$ vsift ingest ./walkthrough.mp4
Opened session ses_4bc9239572c58e288ff78442a6ce86c2
Source: src_sha256_c93562cb… (140234 bytes)
Lifecycle: ephemeral, expires 2026-12-30T07:09:06Z
```

**Hear it.** Speech recognition runs locally; then search what was said.

```console
$ vsift transcript retranscribe ses_4bc92395…
Revision 1: trv_8d22df7f… (local_asr, language en, segments in all: 1)

$ vsift search ses_4bc92395… --query "1017"
tsg_da65865b…  00:00:00.000000 --> 00:00:07.000000  match: phrase
  confidence 82.20%, language en
  | Scroll to Order 1017. The status changes from queued to failed, while the header remains fixed.
```

**See it.** List the moments the picture changed, then fetch the frame, or a crop of it.

```console
$ vsift candidates ses_4bc92395… --from 0 --to 14000000
vcd_0c931b68…  at 00:00:00.000000  first_frame
vcd_fe297e8d…  at 00:00:07.000000  visual_change
vcd_dce72a01…  at 00:00:10.000000  visual_change

$ vsift frame get ses_4bc92395… --candidate vcd_dce72a01…
  requested  00:00:10.000000 -> 00:00:10.000000 (0 us)  evd_c15b048a…
  Image 1440x900, 25741 bytes, sha256 eb8702ef…

$ vsift crop ses_4bc92395… evd_c15b048a… --rect 120,280,480,110
evd_80712d2c…  crop 480x110 at x 120, y 280 of evd_c15b048a…
  Image 480x110, 6317 bytes, sha256 a2df0e68…
```

<img src="docs/assets/readme/crop-10s-failed.png" alt="The crop VSift returned: the row 1017 FAILED in red, cut at native size from the frame at 10 seconds" width="360">

**Check it.** The draft cites a frame that doesn't exist; the report doesn't.

```console
$ vsift handoff check --session ses_4bc92395… < draft.md
Handoff check: not valid, 1 problem(s) to fix before sending
- at /citations/3/evidence_id (evidence_not_in_session)
  This evidence id is not in the session's evidence records; copy the evidence_id from the command that extracted it.

$ vsift handoff check --session ses_4bc92395… < report.md
Handoff check: valid
Session: ses_4bc92395…, 3 cited identities checked
```

Add `--json` to any of these for output a program can read. The frames at full size: [0 s](docs/assets/readme/frame-0s-queued.png), [7 s](docs/assets/readme/frame-7s-queued.png), [10 s](docs/assets/readme/frame-10s-failed.png).

</details>

**On a long recording** `vsift job start <session>` works in the background. You can search and read the finished part of the transcript while the rest is still being heard, and every answer read early says what is still pending. Know where to look? `--first <from>:<to>` transcribes that stretch first.

**When a name must be spelled right,** give VSift the terms: `vsift ./your-video.mp4 --terms "Lexeme Forms, SQL"`. It can also write a term nobody said, so every passage that holds one is marked for you to check. **When the whole recording is in one language,** say so with `vsift transcript retranscribe <session> --language en`.

The [user guide](docs/guide/index.md) goes through it step by step.

## With your AI assistant

**The skill** teaches an assistant the whole method: what to look at, how much, how to cite it, and never to install anything on its own. One command puts it where your assistant reads it:

```console
vsift skill install --client claude-code --client codex
```

Then ask about a recording:

```text
Look at ./team-sync.mp4 and tell me what was decided about the release date,
with the times and frames that show it. Use the VSift skill.
```

Claude Code also takes it as a plugin: `/plugin marketplace add smormah/vsift#v<version>`, with the version that `vsift --version` prints, then `/plugin install vsift@vsift`. More: [using the skill](docs/agents/skill.md).

**The MCP server** gives an assistant VSift's tools without the skill or a shell. Add it once, then ask about a recording by its full path:

```console
claude mcp add --transport stdio vsift -- vsift mcp
codex mcp add vsift -- vsift mcp
```

It runs on your machine, talks only to the client that started it, and installs, downloads and deletes nothing. [Setting it up](docs/agents/mcp.md) covers VS Code and Windows, and lists the tools.

**What has been tried,** all of it on synthetic recordings. On the first release candidate of 0.5.0, Claude Code passed all [17 counted runs with the skill](docs/planning/p14-agent-trials/batch-2-0.5.0-rc.1/SUMMARY.md) and all [five over MCP](docs/planning/p14-agent-trials/mcp-0.5.0-rc.1/SUMMARY.md). The trial without the skill was [stopped after 3 of its 13 runs](docs/planning/p14-agent-trials/batch-3-0.5.0-rc.1/SUMMARY.md), because an assistant tried to save a file outside its folder. Its own client refused, so nothing was written ([#787](https://github.com/smormah/vsift/issues/787)). Codex was last tried with the skill on 0.2.2's candidate, on Linux, and its one run over MCP, on 0.4.0's candidate, [did not pass](docs/planning/p14-agent-trials/mcp-0.4.0-rc.2/SUMMARY.md). So start with the skill if your assistant can use it. Other assistants have not been tried. Later results, and the numbers with their misses, are in the [release record](docs/planning/release-0.5.0.md).

## A claim with no evidence behind it is refused

<p align="center">
  <img src="docs/assets/readme/demo-terminal.svg" alt="An animated terminal with real, trimmed output. A search for 1017 finds the narration from 0 to 7 seconds. A draft report written for the demo claims that at 12 seconds order 1017 is retried and shows COMPLETED, and cites a frame that does not exist. vsift handoff check answers not valid, evidence_not_in_session. The report without that claim is valid." width="100%">
</p>

<p align="center"><sub>Real output of a build of 0.5.0-rc.1, trimmed, on a 14-second synthetic test clip. The draft was written for the demo.</sub></p>

`vsift handoff check` holds a report to the recording. It refuses a citation that isn't in the session, and a claim that rests only on images the report itself says nobody looked at.

**It does not test whether a sentence is true.** A false sentence that cites a real frame passes. That is why every citation leads to the original frame, for you to open and judge.

## Why

A recording often holds the answer: a meeting you missed, a product demo, a tutorial, a talk, a bug someone captured on screen. Getting it out means scrubbing, pausing and taking screenshots, and whoever reads your notes only gets what you remembered to write down. Ask an AI for a summary and you have to trust it.

VSift hands back evidence instead, small pieces you can cite and open.

| **Checkable** | **Local** | **Built to build on** |
|---|---|---|
| Every item has an id and a time and names the recording by its SHA-256. Every frame and crop has a hash of its own. | VSift itself uploads nothing and needs no account or API key. It works on a private copy, never the original. | One engine under the command line, your scripts and your assistant, with versioned JSON for programs. |

## Other ways to set up

### Already have a transcript?

Give VSift your SRT or WebVTT file and it skips speech recognition; you only need the video tools:

```console
vsift ingest ./your-video.mp4 --transcript ./your-video.vtt
```

### A video from a web page

Add the tools once, then give VSift the page's link:

```console
vsift setup --include web-videos
vsift ingest --url <link>
```

VSift installs these tools for you on Windows 11 (x64), macOS (Apple silicon) and Ubuntu 24.04 (x64). YouTube videos, a TikTok video and an Instagram reel have opened on Windows; [the limits](#what-it-cant-do-yet) say what was tried elsewhere.

It fetches one public video of up to four hours, with a picture of up to 1080p where the site offers one, and only as far as the site's terms allow. VSift never signs in, so a private video won't open. A direct link to a video file needs no extra. [More about online videos](docs/guide/online-videos.md).

### Optional extras

Each is installed only when you ask, and runs on your machine.

| `vsift setup --include …` | What it adds | Download |
|---|---|---|
| `on-screen-text` | Read and search the text shown on screen | 18 to 25 MB |
| `speaker-labels` | Label who speaks when, by voice (`S1`, `S2`). It never guesses a name. | 67 to 75 MB |
| `larger-speech-model` | Fewer mistakes, about three times as slow ([figures](#speed-and-accuracy)) | 488 MB |
| `web-videos` | Open a video from a [public web page](#a-video-from-a-web-page) | 68 to 85 MB |

### Install the tools yourself

VSift uses [FFmpeg](https://ffmpeg.org/download.html) (with FFprobe) for video, and [whisper.cpp](https://github.com/ggml-org/whisper.cpp) with a speech model for speech. If they are not on your `PATH`, register them once by absolute path, for example `vsift setup configure ffmpeg --executable /absolute/path/to/ffmpeg`. The [installation guide](docs/operations/install.md#52-any-machine-bring-your-own) has every command.

### Without Node.js

Bun 1.2 or later works too (`bun add --global vsift-cli`). Every release also has native archives for Windows, macOS and Linux on [GitHub Releases](https://github.com/smormah/vsift/releases), with checksums and Sigstore build-provenance attestations.

## Speed and accuracy

**A long recording takes a while.** Transcribing it, and reading the text on its screen, can be slower than with other tools. You can start reading the transcript before it's finished.

Measured on 28 December 2026 on hosted machines with four CPUs and no graphics card, with builds of 0.5.0 made before its release ([method and runs](docs/decisions/0017-local-asr-through-whisper-cpp.md#2026-12-28-note-the-speed-table-measured-again-050-rc1-and-main)):

| | Default model | Larger model |
|---|---|---|
| The whole `vsift <video>` command, for an hour of video | about 19 to 21 minutes | about 52 to 61 minutes |
| Transcription on its own, for an hour of video | about 14 to 16 minutes | about 44 to 55 minutes |
| Words wrong, clean synthetic speech | 3 to 4% | 0% |
| Words wrong, synthetic speech with office noise | 5 to 7% | 2 to 3% |

The times are scaled up from recordings of 2 to 10 minutes and a synthetic clip of about 3 minutes; no full hour was run. The whole command was timed on Linux only, transcription on Linux and Windows. Reading on-screen text and labelling speakers take extra time that isn't in the table.

0.5.0 is faster than 0.4.1 on a computer with more than four processor threads: on a six-core test machine, the larger model took about two thirds of the time.

**Expect more mistakes on your recordings than in this table.** On two short stretches of real public talks, measured on 3 December 2026, the default model's words differed from the human captions by 14 to 15%, and the larger model's by about 11%. Captions are not word for word, so read that as a rough guide. Fuller figures on real recordings, with the method, are [planned](https://github.com/smormah/vsift/issues/674). Names and numbers go wrong most often, so check any you rely on against the audio.

## How it works

<p align="center">
  <img src="docs/assets/readme/pipeline.svg" alt="On your machine, a video goes into a disposable session. The session gives speech, screen changes, and frames, crops and audio clips. You or your AI assistant read that evidence and write a report. vsift handoff check compares the report with the session: it passes, or it is refused when a claim has no evidence behind it." width="100%">
</p>

VSift doesn't reinvent video decoding or speech recognition. It uses FFmpeg and whisper.cpp for that. What it adds is the evidence layer: disposable sessions, ids and hashes, transcript search, screen-change detection, frames on demand, and the check on a report's citations.

- **Your recording stays the authority.** Everything VSift makes points back to it.
- **Sessions are disposable.** They expire unless you keep them, and cleaning up only touches what VSift created.
- **It is built for programs too.** Commands provide versioned JSON alongside readable terminal output, and typed errors that say how to fix the call.
- **Text from a video is treated as untrusted.** It is labelled as data, never as an instruction, with hidden characters made visible.
- **FFmpeg and whisper.cpp run as separate processes,** started without a shell and with bounded time and output. On a desktop they are [not sandboxed](docs/planning/known-limits.md#l-004), so open videos you would be willing to open in any player.

What an assistant does with the evidence, including any service it sends text to, is up to the assistant and how you set it up.

<details>
<summary><b>The architecture</b>: five Rust layers, with dependencies pointing inward</summary>
<br>

<img src="docs/assets/readme/architecture.svg" alt="Five Rust layers with dependencies pointing inward: vsift-cli depends on the vsift engine, then vsift-infrastructure, then vsift-application, then vsift-domain at the centre. The vsift-contract crate sits beside the engine. FFmpeg, FFprobe and whisper.cpp run as separate external processes." width="100%">

The [architecture overview](docs/architecture.md) explains each layer and the boundaries between them.

</details>

## What it can't do yet

VSift is early (0.x). These are the limits you are most likely to meet; the [limits page](docs/guide/limits.md) has the rest in plain words, and the [register](docs/planning/known-limits.md) has all of them.

- **If you have a version before 0.5.0,** the FFmpeg it installed may lack [six memory-safety fixes](docs/planning/known-limits.md#l-321). Open videos only from sources you trust until you have updated VSift and run `vsift setup` again.
- **It can miss words without saying so.** A stretch VSift could not transcribe is listed as a gap, and sound with no words written for it is listed too, though it may only be a pause. Words can still go missing [with no sign](https://github.com/smormah/vsift/issues/359), so check the audio for anything that matters.
- **Noise and mixed languages make it worse.** On noisy recordings the recogniser can write words nobody said. Sentences it repeats are flagged; [other invented words are not](docs/planning/known-limits.md#l-199). The mark for a wrong language [can't see every case](docs/guide/limits.md#the-words-speech-recognition).
- **Reading on-screen text is slow** on dense screens: about [1 to 2.5 seconds a frame](docs/planning/known-limits.md#l-271) on hosted machines, measured on 4 December 2026.
- **Web page videos are little tried outside Windows.** One short YouTube video opened in an Ubuntu 24.04 container. On a Mac other public pages have opened, but no YouTube, TikTok or Instagram link has been tried. Sites change, so a link can also stop working. If one fails for you, please [open an issue](https://github.com/smormah/vsift/issues). The two outside tools this adds have known security faults that their newest releases don't fix yet ([yt-dlp](docs/planning/known-limits.md#l-326), [Deno](docs/planning/known-limits.md#l-327)), so open only links you trust.
- **Most testing is on synthetic recordings,** with a handful of real public ones since 0.2.3.
- **It has run on hosted Windows, macOS and Linux machines, and no person has yet used it on a Mac.** Each is [not yet a supported platform](docs/operations/install.md#1-what-is-and-is-not-supported): a clean machine, Windows Smart App Control and macOS Gatekeeper are still untried. Codex's Windows sandbox [cannot run VSift](https://github.com/smormah/vsift/issues/204).
- **The Windows and macOS programs are not code-signed.** Your system may warn about a direct download; [what to check instead](docs/operations/install.md#4-windows-and-macos-smartscreen-gatekeeper-and-what-to-check-instead).

For each release, the evidence gathered so far, with its gaps, is recorded in the release evidence ledger ([`p14-evidence-ledger.json`](docs/planning/p14-evidence-ledger.json)).

## What's next

In no fixed order and with no dates. Each item has an issue where you can follow it or say what you need.

- **A richer MCP layer:** more commands as tools, progress, and frames and transcripts as resources ([#670](https://github.com/smormah/vsift/issues/670)).
- **A smaller install** on Windows and Linux ([#671](https://github.com/smormah/vsift/issues/671)).
- **Flags on low-confidence words** ([#673](https://github.com/smormah/vsift/issues/673)).
- **Published accuracy figures on real recordings** ([#674](https://github.com/smormah/vsift/issues/674)).
- **Live sources:** ask about a screen share while it is still running ([#107](https://github.com/smormah/vsift/issues/107)).
- **1.0:** a promise of stability for the command line, its JSON contract and the library ([ADR 0027](docs/decisions/0027-the-road-to-1-0.md)).

## Help and reference

| I want to… | Read |
|---|---|
| Learn to use it, step by step | [User guide](docs/guide/index.md) · [command reference](docs/guide/reference/commands.md) |
| Fix something that went wrong | [Troubleshooting](docs/guide/troubleshooting.md) |
| Install, upgrade, verify or uninstall it | [Installation guide](docs/operations/install.md) |
| Script against it | [CLI contract](docs/contracts/cli-v1.md) · [JSON schemas](schemas/v1/README.md) |
| Run it as a supervised worker | [Worker-host runbook](docs/operations/worker-host.md) |
| Know what is proven and what is not | [Known limits](docs/planning/known-limits.md) · [qualification records](docs/planning/README.md) · [support matrix](docs/planning/support-and-resource-profiles.md) |
| Understand the design | [Architecture](docs/architecture.md) · [decision records](docs/decisions/README.md) · [threat model](docs/planning/security-threat-model.md) |
| See what changed | [Changelog](CHANGELOG.md) |
| Report a vulnerability | [Security policy](SECURITY.md) |

### Build from source

Install the stable Rust toolchain, including `rustfmt` and Clippy, then:

```console
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
```

Repository conventions are in [Development](docs/development.md). Contributions are welcome; please read [Contributing](CONTRIBUTING.md) first.

### Licence

Licensed under either the Apache License, Version 2.0 or the MIT licence, at your option.

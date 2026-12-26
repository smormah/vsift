# VSift

Point it at a video. Get back what was said, what changed on screen, and the exact frames behind it, on your own machine.

Use it on its own, for example to transcribe and search a recorded meeting, or let your AI assistant use it.

## Install

You need Node.js 22 or later.

```console
npm install --global vsift-cli
vsift setup
vsift ./your-video.mp4
```

`vsift setup` checks what your computer has, shows what it would download and installs nothing until you say yes. It can set up video and speech for you on Windows 11 (x64), macOS on Apple silicon and Ubuntu 24.04 (x64). If you'd rather use your own FFmpeg and whisper.cpp, you can register them instead.

The last command writes a transcript, subtitles and pictures of the screen changes beside your video.

**With your AI assistant:** `vsift skill install --client claude-code --client codex` adds the skill that teaches it to use VSift. For an assistant that speaks MCP, see [connecting a client](https://github.com/smormah/vsift/blob/main/docs/agents/mcp.md).

**To try it without installing:** `npx vsift-cli`, `pnpm dlx vsift-cli`, `yarn dlx --package vsift-cli vsift` or `bunx vsift-cli`. Bun 1.2 or later works too.

## What VSift can do

**Find what was said**
- **Transcribe on your own machine,** or bring the SRT or WebVTT file you already have.
- **Read it while it's still working.** On a long recording, search the finished part while the rest is being transcribed, or ask for the stretch you care about first.
- **Search by phrase, by words in any order, or by part of a hyphenated identifier:** `ZX` finds `ZX-5`.
- **Choose a larger speech model** when accuracy matters more than speed. *(extra)*
- **Tell the voices apart,** search by speaker, and add names yourself. *(extra)*

**Find what was shown**
- **List the moments the screen changed,** with the frames before and after and the area that changed.
- **Get the exact frame,** the frames around it, a full-size crop or a short audio clip.
- **Read the text on screen,** and find it in the same search as the speech. *(extra)*
- **Read the clocks on screen,** and see where they jump, freeze or disagree. *(extra)*
- **Say when it really happened,** by date and time, when VSift knows when the recording started.

**Use it your way**
- **On its own,** with one command and no AI.
- **With an AI assistant,** through a ready-made skill or an MCP server.
- **From a script,** with versioned JSON output, and batch runs on a worker host.
- **From a link** to a video file, or a public web page. *(web pages need an extra, installed for you on Ubuntu)*

**Rely on it**
- **Stop and carry on.** An interrupted transcription continues from where it stopped.
- **Keep what matters.** Save a recording's evidence and search across the recordings you've kept.
- **Check a report.** Every piece of evidence has an id and a time. Ask VSift to check a report, and it refuses one that cites something that isn't there.
- **Stay private.** VSift runs on your machine and uploads nothing itself.

An *extra* is an optional download. `vsift setup` lists them with their sizes, and adds only the ones you ask for.

## Upgrade

Run `npm install --global vsift-cli` again, then `vsift setup check`, which tells you if one of the tools VSift installed for you has an update. Yarn 4 holds a new version back for a day.

You don't need the `next` tag: it is for release candidates. The [changelog](https://github.com/smormah/vsift/blob/main/CHANGELOG.md) says what changed in each release.

## Good to know

- **Known problem in 0.4.1:** the FFmpeg it installs lacks six memory-safety fixes that FFmpeg made on 15 December 2026. Two of them are in the decoder for HEVC (H.265) video, which VSift uses. No severity is published, and nobody has shown that a crafted video does harm through VSift. The next release brings a newer FFmpeg. Until then, open videos only from sources you trust.
- **It's built for** Windows 11 (x64), macOS 15 on Apple silicon and Ubuntu 24.04 (x64). Other x64 Linux systems with glibc 2.35 or later and OpenSSL 3 may work, but haven't been tested.
- **The programs aren't code-signed.** Where Windows Smart App Control is turned on, it can block them. The [installation guide](https://github.com/smormah/vsift/blob/main/docs/operations/install.md) shows how to check what you installed.
- **VSift is early (0.x).** The [known limits](https://github.com/smormah/vsift/blob/main/docs/planning/known-limits.md) are listed in full.

## More

[Project page](https://github.com/smormah/vsift) · [User guide](https://github.com/smormah/vsift/blob/main/docs/guide/index.md) · [Installation guide](https://github.com/smormah/vsift/blob/main/docs/operations/install.md) · [Changelog](https://github.com/smormah/vsift/blob/main/CHANGELOG.md) · [Report a problem](https://github.com/smormah/vsift/issues)

## For packagers and integrators

This package holds a small launcher (`bin/vsift.cjs`) and the agent skill. The program itself comes in one of three platform packages, `@vsift/win32-x64`, `@vsift/darwin-arm64` or `@vsift/linux-x64`, which your package manager picks for you. No package has an install script.

Before it runs the program, the launcher checks its version and its SHA-256. It exits with 127 if there is no platform package for the machine, for example because optional dependencies were left out, and with 126 if the program has another version, doesn't match its recorded digest or can't be started. Reinstall `vsift-cli` with optional dependencies to fix either.

**Calling `vsift` from another program on Windows:** npm and pnpm also write a `vsift.cmd` file, and `cmd.exe` re-reads a `.cmd` file's command line: it expands `%NAME%` and acts on an unquoted `>`, `|` or `&`. Typing `vsift` in PowerShell or Git Bash is not affected, except with Yarn 1, where PowerShell runs the `.cmd` too. A program that passes `vsift` text it did not write must not start `vsift.cmd`, neither through a shell (Node's `exec`, Python's `shell=True`, `cmd /c`) nor after a lookup through `PATHEXT` (Python's `shutil.which("vsift")` finds the `.cmd`). Start the platform package's `vsift.exe`, or Node on `bin/vsift.cjs`, by its full path, with an argument list and no shell.

## Licence

MIT OR Apache-2.0.

# vsift-cli

`vsift` turns a video on your machine into evidence you can search and cite: timestamped
transcripts, the moments the screen changed, and exact frames, crops and audio clips, all
processed locally. Use it on its own, for example to transcribe and search a recorded meeting,
or let your AI assistant use it. This package (`vsift-cli`) installs the `vsift` command and the
agent skill that teaches Claude Code or Codex to use it.

```console
npm install --global vsift-cli
vsift setup
vsift ./your-video.mp4
```

`vsift setup` checks what your computer has, shows what it would download and installs nothing until you say yes.
`vsift ./your-video.mp4` writes a transcript, subtitles and the screen changes, with a picture of each, beside the video.

One-shot use works too: `npx vsift-cli`, `pnpm dlx vsift-cli`,
`yarn dlx --package vsift-cli vsift` or `bunx vsift-cli`. Node.js 22 or later,
or Bun 1.2 or later, runs the launcher.

## Which version you get

**Version 0.4.0 is the minor release after 0.3.0**, and the commands above, without a tag, install it: it
replaces 0.3.0 under the dist-tag `latest`, where 0.2.0 (2026-10-09) was the first release and 0.2.1
(2026-10-15), 0.2.2 (2026-10-18), 0.2.3 (2026-10-25), 0.2.4 (2026-11-05) and 0.3.0 (2026-12-02) the ones before this. Yarn 4 holds back a version for a day after it is
published, so Yarn users get 0.4.0 a day after the publish (the installation guide has the setting that lets it through).

The dist-tag `next` is for release candidates and you do not need it: it names `0.4.0-rc.2`,
the release candidate that 0.4.0 was built from, or a later candidate or release. The older
candidates stay published; `0.2.0-rc.1`, `0.2.0-rc.2`, `0.2.1-rc.1`, `0.2.1-rc.2`, `0.2.1-rc.3` and `0.2.2-rc.1` are deprecated and superseded, and so are `0.2.3-rc.1` and `0.2.4-rc.1` since 2026-11-06
and the four candidates of 0.3.0, `0.3.0-rc.1` to `0.3.0-rc.4`, since 2026-12-02.
The two candidates of 0.4.0, `0.4.0-rc.1` and `0.4.0-rc.2`, stay published too and are deprecated since 2026-12-15; you do not need either of them.
The release candidates of later releases go to `next` when they are published and never to `latest`.
The first candidate of the patch release 0.4.1, `0.4.1-rc.1`, was cut on 2026-12-18; until 0.4.1 itself is published, the commands above install 0.4.0.

## What changed since 0.3.0

The changelog has the detail. In short:

- **VSift for an AI assistant that speaks MCP.** `vsift mcp`, new in this release, is a small server that the
  assistant's client starts; it offers fourteen of VSift's commands as tools: open a recording, start a transcription
  and read and search it while it is made, look at frames and on-screen text, label speakers and record the names you
  give them, start and check a report, and close the session. Nothing that installs or downloads is offered. **In its
  first trial with AI assistants, the assistants did not yet use it well:** they stopped waiting before a long
  recording's transcript was readable, and answered without the checked report. Version 0.4.1 changes the server for
  that. Connecting a client is described in
  [`docs/agents/mcp.md`](https://github.com/smormah/vsift/blob/main/docs/agents/mcp.md).
- **A larger speech model, if you want it.** `vsift setup --include larger-speech-model` installs a larger model
  (488 MB) on Windows, macOS and Ubuntu in place of the default; a transcription with it takes about three times as
  long. `setup configure-model` now accepts only a model VSift has reviewed, and keeps the one you had when it refuses
  another.
- **Speaker labels on a whole recording.** `transcript speakers` now labels a recording whose speech runs to its very
  end, and every refusal of it says what to do.
- **Search finds part of an identifier.** `ZX` finds `ZX-5`, after every whole-word match.
- **A warning where the recogniser may have repeated itself.** On noisy recordings the speech recogniser can loop; a
  read now marks such stretches and says to listen before quoting them. Nothing is removed or changed.
- **On-screen text on a small session root** now works with the default number of threads.

A managed install made by 0.3.0 keeps its tools: 0.4.0 pins the same FFmpeg and whisper.cpp. No command or JSON field
was removed; the changes are additive, except that `setup configure-model` refuses a file that is not a reviewed model.
The agent skill changed.

## What was not tried

0.4.0 is built from the same source as the release candidate `0.4.0-rc.2` and differs from it
only in its version numbers, this README and the installation guide. That candidate was tried on hosted runners, on a
synthetic corpus and a synthetic voice, with a few real recordings for on-screen text and speaker labels: the installs
and upgrades, the managed install on all three systems with every optional part, the journeys on all three systems,
speaker labels end to end and the dependency scan passed on it. **The long runs passed on the first candidate,
`0.4.0-rc.1`:** the fuzzing hour, the stress and load runs, the power-loss and durability campaigns, the runbook walk,
the test with deliberately malformed and malicious files and the local speech recognition accuracy set; they count for
0.4.0 because the changes since touch none of the code they run, which is a reading of the changes, not a run.
**Two agent trials did not pass, and 0.4.0 ships without them by the maintainer's decision:** in the trial without
the skill, one assistant in eleven started on-screen text reading that nobody had asked for, because the help of the
explicit commands never says to ask the person first (VSift refused it and changed nothing); and in the trial of
`vsift mcp`, none of five runs met every requirement. Both are being fixed in 0.4.1. The trial with the skill passed.
The executables of 0.4.0 itself are checked after its publish. The accuracy set with noisy speech was not run on
hosted macOS runners. Two things were not tried before this release, and it ships without them:

- **Windows Smart App Control, SmartScreen and macOS Gatekeeper** have not been seen reacting
  to VSift, and no machine without a developer's tools has installed this package. The
  executables are not signed or notarized, and Smart App Control, where it is turned on, can
  block an unsigned program however it was installed, npm included.
- **A Mac.** VSift has not been run on a Mac by the people who build it; the macOS checks ran on hosted runners with
  Homebrew's tools, which VSift does not review.

The installation guide (linked below) and the register of known limits say what else is missing.

## What gets installed

This package holds a small launcher (`bin/vsift.cjs`, which runs `lib/launcher.cjs`) and the agent skill
(`skills/vsift/`). The native executable comes in one of three platform packages,
which your package manager picks by operating system and processor:

| Package | Runs on |
| --- | --- |
| `@vsift/win32-x64` | Windows x64 |
| `@vsift/darwin-arm64` | macOS on Apple silicon |
| `@vsift/linux-x64` | Linux x64 with glibc 2.35 or later and OpenSSL 3 |

No package has an install script, and installing downloads nothing else. The
launcher checks that the platform package has its own version and that the
executable's SHA-256 is the one recorded when the release was built, then runs it
with your arguments and standard streams, relays Ctrl-C and termination signals, and
exits with its status.

If the launcher cannot run the executable it says why on stderr and exits with 127
(no platform package for this machine, for example because optional dependencies were
omitted) or 126 (the platform package has another version, or the executable does not
match its recorded digest or cannot be started). Reinstall `vsift-cli` with optional
dependencies included; `vsift` itself never exits with either status.

On Windows, npm and pnpm also write a `vsift.cmd` file, and `cmd.exe` re-reads the command
line of a `.cmd` file (it expands `%NAME%` and acts on an unquoted `>`, `|` or `&`); no package can
leave that file out. Typing `vsift` in PowerShell or Git Bash is not affected (Yarn 1 writes no
PowerShell file, so there even PowerShell runs the `.cmd`). A program that passes `vsift` text it
did not write must not start `vsift.cmd`: neither through a shell (Node's `exec`, Python's
`shell=True`, `cmd /c`) nor with an argument list after a lookup through `PATHEXT` (Python's
`shutil.which("vsift")` finds the `.cmd`). Start the platform package's `vsift.exe`, or Node on
`bin/vsift.cjs`, by its full path, with an argument list and no shell.

The install guide, including the native archives for machines without a JavaScript
runtime and how to verify them, is
[`docs/operations/install.md`](https://github.com/smormah/vsift/blob/main/docs/operations/install.md).

## Licence

MIT OR Apache-2.0. Source: <https://github.com/smormah/vsift>.

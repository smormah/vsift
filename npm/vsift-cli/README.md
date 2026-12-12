# vsift-cli

`vsift` turns a video on your machine into evidence you can search and cite: timestamped
transcripts, the moments the screen changed, and exact frames, crops and audio clips, all
processed locally. Use it on its own, for example to transcribe and search a recorded meeting,
or let your AI assistant use it. This package (`vsift-cli`) installs the `vsift` command and the
agent skill that teaches Claude Code or Codex to use it.

```console
npm install --global vsift-cli
vsift --version
vsift setup check
```

One-shot use works too: `npx vsift-cli`, `pnpm dlx vsift-cli`,
`yarn dlx --package vsift-cli vsift` or `bunx vsift-cli`. Node.js 22 or later,
or Bun 1.2 or later, runs the launcher.

## Which version you get

**Version 0.3.0 is the minor release after 0.2.4**, and the commands above, without a tag, install it: it
replaces 0.2.4 under the dist-tag `latest`, where 0.2.0 (2026-10-09) was the first release and 0.2.1
(2026-10-15), 0.2.2 (2026-10-18), 0.2.3 (2026-10-25) and 0.2.4 (2026-11-05) the ones before this. Yarn 4 holds back a version for a day after it is
published, so Yarn users get 0.3.0 a day after the publish (the installation guide has the setting that lets it through).

The dist-tag `next` is for release candidates and you do not need it: it names a candidate of the next release,
0.4.0 (`0.4.0-rc.1`, published on 2026-12-10, or a later candidate), or a later release. The older
candidates stay published; `0.2.0-rc.1`, `0.2.0-rc.2`, `0.2.1-rc.1`, `0.2.1-rc.2`, `0.2.1-rc.3` and `0.2.2-rc.1` are deprecated and superseded, and so are `0.2.3-rc.1` and `0.2.4-rc.1` since 2026-11-06.
The four candidates of 0.3.0, `0.3.0-rc.1` to `0.3.0-rc.4`, stay published too and are deprecated since 2026-12-02; you do not need any of them.
The release candidates of later releases go to `next` when they are published and never to `latest`. The second candidate of the next release,
`0.4.0-rc.2`, was cut on 2026-12-12; until 0.4.0 itself is published, the commands above install 0.3.0.

## What changed since 0.2.4

The changelog has the detail. In short:

- **One command for a video.** `vsift ./meeting.mp4` writes a transcript, subtitles and the moments the screen
  changed beside the video, shows how far it has got, keeps the run when you press Ctrl-C and continues it when you
  run the command again.
- **Setting up.** Plain `vsift setup` checks what is there, offers what is missing and installs it on your yes.
  VSift now installs FFmpeg, whisper.cpp and the speech model for you on Windows x64 and macOS on Apple silicon as
  well as on Ubuntu 24.04, and two optional parts the same way: on-screen text and speaker labels.
- **New questions you can ask:** who said what, what the screen showed (searchable with the speech), what changed on
  screen between two times, when something happened in the world (from the recording's own time or a clock on the
  screen), one search over the recordings you kept, and a video from a link (a direct `https://` link to the file,
  or a public video page through a yt-dlp you add yourself).
- **Long recordings.** `vsift job start` runs a long transcription in the background and says how it is going within
  seconds; the finished part can be read and searched while the rest runs.
- **For AI assistants.** Help that starts with the person and says how to cite; `vsift skill install` puts the agent
  skill where each client reads it; `handoff skeleton` and `handoff finish` start and close a checked report.
- **A newer FFmpeg.** The FFmpeg VSift installs for you moves to the 9.1 line on every system (a build of
  2026-11-30). It has the fixes of four High FFmpeg security records that the build of 0.2.4 lacks, and of the MP4
  with very many `pssh` boxes (CVE-2026-107678) that 0.2.4 left open. A machine set up by 0.2.4 or earlier keeps
  its FFmpeg, and `vsift setup check` says it is superseded for security fixes until you run `vsift setup plan` and
  `vsift setup install` again. On a new Ubuntu machine the managed install works again: 0.2.3 and 0.2.4 cannot
  fetch their FFmpeg since the builds repository moved.

No command or JSON field was removed; the changes are additive. The agent skill changed.

## What was not tried

0.3.0 is built from the same source as the release candidate `0.3.0-rc.4` and differs from it
only in its version numbers, this README and the installation guide. That candidate was tried on hosted runners, on a
synthetic corpus and a synthetic voice, with a few real recordings for on-screen text and speaker labels: the installs
and upgrades, the managed install on all three systems, the journeys on all three systems, the test with
deliberately malformed and malicious files, the local speech recognition accuracy set and the dependency scan passed.
**The long runs did not run on it:** the fuzzing hour, the load run, the power-loss and durability campaigns and the
runbook walk passed on an earlier candidate, and the maintainer waived them for this one; the stress run is waived
for 0.3.0 (one slow repetition under load on Windows, with the right answer); the agent-trial runs passed on the
candidate before it, whose skill is this release's. None of those waivers is a pass. The executables of 0.3.0 itself
were checked after its publish, on 2026-12-02, and passed. The accuracy set with noisy speech was not run on hosted macOS runners. Two things were
not tried before this release, and it ships without them:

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

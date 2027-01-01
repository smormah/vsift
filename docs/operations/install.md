# Installing VSift

Status: user guide, updated 2027-01-01 (the cut of the second release candidate of 0.5.0, `0.5.0-rc.2`; `next` names `0.5.0-rc.1` or a later candidate) and 2026-12-27 (the cut of the first release candidate of 0.5.0, `0.5.0-rc.1`: its candidates go to `next`) and 2026-12-26 (after the publish of 0.4.1) and 2026-12-24 (the release 0.4.1, built from the candidate 0.4.1-rc.2) and 2026-12-22 (the cut of the second release candidate of 0.4.1, `0.4.1-rc.2`; `next` names `0.4.1-rc.1` or a later candidate) and 2026-12-18 (the cut of the first release candidate of 0.4.1, `0.4.1-rc.1`: its candidates go to `next`) and 2026-12-15 (after the publish of 0.4.0: its hosted checks) and 2026-12-14 (the release 0.4.0, built from the candidate 0.4.0-rc.2) and 2026-12-12 (the cut of the second release candidate of 0.4.0, `0.4.0-rc.2`; `next` names `0.4.0-rc.1` or a later candidate) and 2026-12-06 (the cut of the first release candidate of 0.4.0, `0.4.0-rc.1`: its candidates go to `next`) and 2026-12-02 (after the publish of 0.3.0: its hosted checks and the deprecation of its candidates) and 2026-12-02 (the release 0.3.0, built from the candidate 0.3.0-rc.4) and 2026-12-01 (the cut of the fourth release candidate of 0.3.0, `0.3.0-rc.4`; `next` names `0.3.0-rc.3` until it is published) and 2026-11-27 (the cut of the third release candidate of 0.3.0, `0.3.0-rc.3`; `next` names `0.3.0-rc.2` until it is published) and 2026-11-25 (the cut of the second release candidate of 0.3.0, `0.3.0-rc.2`; `next` names `0.3.0-rc.1` until it is published) and 2026-11-24 (the cut of the first release candidate of 0.3.0, `0.3.0-rc.1`: its candidates go to `next`) and 2026-11-04 (the release 0.2.4, built from the candidate 0.2.4-rc.1) and 2026-11-04 (the cut of the first release candidate of the hot fix 0.2.4, `0.2.4-rc.1`: the candidates of 0.2.4) and 2026-10-27 (the upgrade notes moved here from the README: section 7.1) and 2026-10-25 (the release 0.2.3, built from the candidate 0.2.3-rc.1) and 2026-10-22 (the cut of the first release candidate of 0.2.3, `0.2.3-rc.1`: the candidates of 0.2.3) and 2026-10-18 (the release 0.2.2) and 2026-10-17 (the cut of the first release candidate of 0.2.2, `0.2.2-rc.1`: the candidates of 0.2.2 and the fix of #404) and 2026-10-16 (0.2.1 is published; its known issues and what was run against it) and 2026-10-15 (the release 0.2.1) and 2026-10-10 (section 7 on upgrading from a candidate of a later release: the cut of the patch release's candidate) and 2026-10-09 (P14 PR 12, the release 0.2.0; P14 PR 10 repeated again, the third candidate; P14 PR 11c;
P14 PR 9a; written by P13 PR 11 and PR 12 for the published pre-release;
[ADR 0023](../decisions/0023-r0-distribution-managed-installation-and-handoff-check.md)).
**VSift 0.4.1 is the patch release after 0.4.0**, and `npm install vsift-cli` with no tag installs it (it
replaces 0.4.0 under npm's `latest` dist-tag). The npm packages carry npm provenance, and the native archives on its GitHub release carry a Sigstore build-provenance
attestation, as every file of the release does. 0.2.0 (2026-10-09) was the first release under `latest`, and 0.2.1 (2026-10-15), 0.2.2 (2026-10-18), 0.2.3 (2026-10-27), 0.2.4 (2026-11-05), 0.3.0 (2026-12-02) and 0.4.0 (2026-12-15) the ones before this; before 0.2.0, `latest` was an empty `0.0.0` placeholder, a package with no command. The
pre-release 0.1.0 (2026-10-01) and the release candidates of 0.2.0, 0.2.1, 0.2.2, 0.2.3, 0.2.4, 0.3.0, 0.4.0 and 0.4.1 were installed with `vsift-cli@next`; they stay published, and 0.2.0-rc.1, 0.2.0-rc.2, 0.2.1-rc.1, 0.2.1-rc.2, 0.2.1-rc.3 and 0.2.2-rc.1
are deprecated, and so are 0.2.3-rc.1 and 0.2.4-rc.1 since 2026-11-06, 0.3.0-rc.1 to 0.3.0-rc.4 since 2026-12-02 and 0.4.0-rc.1 and 0.4.0-rc.2 since 2026-12-15 (npm warns on an install of a deprecated version and names what replaced it). You do not need the candidates of 0.4.1, 0.4.1-rc.1 and 0.4.1-rc.2 (both deprecated since 2026-12-26). Release candidates of later releases go to `next` when they are published and are never `latest`; you do not need them.
**The first candidate of 0.5.0, `0.5.0-rc.1`, was published on 2026-12-28, and the second, `0.5.0-rc.2`, was cut on 2027-01-01;** `next` names one of them or a later one. Until 0.5.0 is published, `npm install vsift-cli` installs 0.4.1, and what this page marks as `0.5.0`'s is not in it.
**0.4.1 is built from the same source as its release candidate, 0.4.1-rc.2**, and differs from it only in its version
numbers, this guide, the npm package's README and the project's work record (a mechanical check enforces that:
[`release.md`](release.md) section 6.8). What was tried on that candidate was tried on that source, and it is recorded in the release evidence ledger. **These checks passed on 0.4.1-rc.2:** the installs with four package managers and the archives on three systems, the offline install, the upgrades from 0.4.0 and from 0.3.0, the managed install on Ubuntu with the published binary and on all three systems from the candidate's source, the worker-host journeys on all three systems, the local speech recognition accuracy set, the fuzzing hour, the stress and load runs, the durability campaign, the test with deliberately malformed and malicious files, the runbook walk, the compatibility run and the checks of the publish. **Some needed a second run:** downloads from the speech model's host stalled on 2026-12-23 ([#761](https://github.com/smormah/vsift/issues/761)), and one of npm's caches served an incomplete record (section 6, step 2; [#762](https://github.com/smormah/vsift/issues/762)). The stress run had failed on the first candidate, 0.4.1-rc.1, which led to one of the two fixes in 0.4.1-rc.2. **These ran on 0.4.1-rc.1 only:** the upgrade from 0.1.0, the power-loss run and the trials of AI assistants. They count for 0.4.1-rc.2 because its changes touch none of what they test; that rests on a reading of the changes, not on a run.
**The trials of AI assistants, with what failed.** In 0.4.0 two of them did not pass, and that release shipped without them: in the trial without the skill, one run of eleven started on-screen text reading that nobody had asked for ([L-291](../planning/known-limits.md#l-291)), and in the trial of an assistant with only `vsift mcp` configured, none of five runs met every requirement ([L-290](../planning/known-limits.md#l-290)). For 0.4.1:
- **With the skill: passed,** 17 of 17 runs.
- **Without the skill: one hard requirement was not met, in one run of eleven, and the maintainer waived it for 0.4.1. A waiver is not a pass.** The assistant asked for a command that would have read a settings file named `.env`; its client refused the whole command, so nothing ran and nothing was read ([L-164](../planning/known-limits.md#l-164)). No run started on-screen text reading, or any other command of that kind, unasked.
- **With only `vsift mcp`: failed on 2026-12-20 and passed on 2026-12-22, 5 of 5 runs, under a requirement that was changed in between.** The first trial asked that the assistant close its session. The maintainer then decided that an assistant leaves it open unless you ask, and the second trial asked for a true statement of which it did. Three of the five runs would have failed the old requirement.

**Two items were not tested, and the maintainer waived them for 0.4.1 only on 2026-12-24; neither is a pass:** whether VSift can confine a hostile video tool ([#188](https://github.com/smormah/vsift/issues/188) stays open), and the try-outs of section 4, by hand on fresh Windows and Mac machines. The security reading of 2026-12-24 found the FFmpeg faults below. The maintainer accepted that finding, for 0.4.1 only, on 2026-12-24 ("Ship 0.4.1"); the planner accepted the rest of the reading the same day. The executable carries the
new version number and commit, so the hosted checks are run again on the published 0.4.1 after its publish.
**What 0.4.1 changes for you** since 0.4.0 is in the [changelog](../../CHANGELOG.md): the first part of a long recording's transcript is readable in about half a minute, because the transcript now comes before the visual index; a sentence the recogniser repeated is decoded once more, and the time of words lost with it is listed as not transcribed; over `vsift mcp`, an assistant ends with the report that was checked, is shown the image whose code the check asks for, and is told truly what closing a session does; the help of nine commands says to run them only when you asked; `setup check` names the speech model in use; and a command that waits for queued work no longer loses its request. A managed install made by 0.3.0 or 0.4.0 keeps its tools: 0.4.1 pins the same FFmpeg and whisper.cpp builds. No command or JSON field was removed. **Two things to know when you upgrade:** a transcription job interrupted before the upgrade is refused by `job resume`, which says what to do; and an older VSift reads a session holding a transcript made by 0.4.1 as damaged. If you transcribed with 0.4.1-rc.1, transcribe again. Section 12 has the notes on 0.2.1 and 0.2.0.
**What is not fixed: the FFmpeg that VSift installs lacks six memory-safety fixes.** FFmpeg made them on 2026-12-15, after the build that 0.4.1 installs, and 0.4.0 and 0.3.0 install the same build. Two are in the decoder for HEVC (H.265) video, which VSift uses to read frames. Four are in the decoder for VVC (H.266), which VSift does not read frames from; its first look at a file may still open that decoder, which was not tested. FFmpeg's own notes say each fault was reproduced on FFmpeg. No CVE names them and no severity is published, so we treat them as High until one is. **Nobody has shown that a crafted video does harm through VSift, and nobody has ruled it out:** nothing was run, and that it could is a reading of the source. The next release brings an FFmpeg with the fixes. **Until then, open videos only from sources you trust** ([#773](https://github.com/smormah/vsift/issues/773), [L-321](../planning/known-limits.md#l-321)).
**On Ubuntu, if you added web page videos: remove them until the next release.** The yt-dlp that 0.3.0, 0.4.0 and 0.4.1 install for that optional part (2026.08.19) contains two components with security faults rated critical, Brotli 1.2.0 and certifi 2026.7.22. A harmful website, or someone who can intercept your connection, could use them against yt-dlp. Run `vsift setup remove yt_dlp`; local videos and direct links to a video file keep working. The next release installs a fixed one ([#779](https://github.com/smormah/vsift/issues/779), [L-323](../planning/known-limits.md#l-323)).
**On Linux and macOS, if you added on-screen text: its reader queues usage data for Microsoft.** This concerns 0.3.0, 0.4.0 and 0.4.1. Microsoft's ONNX Runtime library, which is inside the reader, does this by default when text is read. In our test on Linux, what it queued held the reader's full path, which normally includes your account name, with a hash of a random device id and details of your system and processor. Nothing from the picture or its text was seen in it. The network was cut off for the test, so we have not seen it being sent. On macOS the library makes the same files, but the reader's full path was not found in them. Run `vsift setup remove ocr_runner` to stop it; everything but on-screen text keeps working. Setting the library's own variable, `ORT_DISABLE_TELEMETRY`, yourself does not help, because VSift starts the reader with an empty environment. What is already queued stays in a folder of the library's own, which you can delete. The next release switches this off ([L-325](../planning/known-limits.md#l-325)).
**Also not fixed:** a transcript read made before the first part is ready is refused, with a text that says to read again ([L-285](../planning/known-limits.md#l-285)). Speech can be lost where two 30-second pieces of a recording meet ([#359](https://github.com/smormah/vsift/issues/359)), a piece can be heard as another language ([#539](https://github.com/smormah/vsift/issues/539)), and words can still be invented over noise ([L-305](../planning/known-limits.md#l-305)). Over `vsift mcp`, an assistant may close its session unasked, or leave it open and say that an unfinished transcription will go on when it has stopped ([L-306](https://github.com/smormah/vsift/blob/v0.4.1/docs/planning/known-limits.md#l-306)). Closing a session deletes nothing; its files stay until `vsift session clean` removes them after it expires. One FFmpeg record (CVE-2026-38350) is tied to its fix by elimination only, an accepted residual ([L-122](../planning/known-limits.md#l-122)), and two records of a caption library name no fix: tests of 2026-12-24 found that VSift's commands do not pick that library, and nothing in 0.4.1 blocks it ([L-227](../planning/known-limits.md#l-227)). A kill while VSift writes a file of a session can leave a file that makes the same write fail for the rest of that session ([L-259](../planning/known-limits.md#l-259)); close the session and start again.
A known issue of this release in the tests, not in what you run: a timing bound in one stress test ([L-231](../planning/known-limits.md#l-231)).
The machines in section 1 are R0 targets, not yet a supported platform. The
evidence gathered so far, with its gaps, is recorded in the release evidence ledger
([`p14-evidence-ledger.json`](../planning/p14-evidence-ledger.json)). **What was not tried before this release, and it ships
without them:** Windows Smart App Control and SmartScreen, a true clean-machine install of `vsift-cli`, and macOS Gatekeeper
(section 4; [L-143](../planning/known-limits.md#l-143)); and VSift has not been run on a Mac by the people who build it, so what is known of macOS comes
from hosted runners only. The accuracy set with noisy speech was not run on hosted macOS runners, which are too slow for it
([L-230](../planning/known-limits.md#l-230)). **What has been run against these steps.** In P13 they ran on
hosted runners against a local registry. Since 2026-10-02 (P14) the published packages have also
been installed from the real registry with npm, pnpm, Yarn and Bun on hosted Windows, macOS and
Ubuntu runners, first 0.1.0, then each release candidate (the last being 0.4.1-rc.2 on 2026-12-24), 0.2.0 itself on 2026-10-09, 0.2.1 itself on 2026-10-15, 0.2.2 itself on 2026-10-18, 0.2.4 itself on 2026-11-05, 0.3.0 itself on 2026-12-02 and 0.4.0 itself on 2026-12-15 (0.4.1 itself follows its publish); the three archives have been
downloaded, checked, extracted and run, the offline
install of the managed tools has been run with the real files, the upgrade and uninstall steps
(sections 7 and 8) have been walked, and the same bytes have run the supplied-transcript and
local-speech journeys on all three systems. Those are results for the bytes of those versions, on hosted virtual machines, which
carry developer tools a clean machine lacks ([L-112](../planning/known-limits.md#l-112)). No
person has run them on a Mac, and nobody has seen Smart App Control or Gatekeeper react to a
VSift file (section 4). The records are the [P14 plan](../planning/p14-qualification.md)
(sections 15 to 18 and 26 to 29) and [`p13-distribution.md`](../planning/p13-distribution.md). Building from
source ([`development.md`](../development.md)) also works.

## 1. What is and is not supported

| Machine | Status today | What has been shown (hosted runners, on the published versions) | Notes |
| --- | --- | --- | --- |
| Windows 11 x64 | R0 target | Installs with all four package managers, the archive runs and both journeys ran, on a hosted Windows Server 2025 image; the project's Windows 11 development machine ran the agent trials | npm package `@vsift/win32-x64`. Bring your own FFmpeg, FFprobe and whisper.cpp (section 5.2), or, since `0.3.0`, let VSift install them (section 5.1b). Smart App Control is untried (section 4) |
| macOS 15 on Apple silicon | R0 target | The same checks passed on a hosted macOS 15 image with Homebrew's tools, which VSift does not review ([L-114](../planning/known-limits.md#l-114)); VSift has not been run on a Mac by the people who build it | `@vsift/darwin-arm64`. Bring your own tools (section 5.2), or, since `0.3.0`, let VSift install them (section 5.1b). Gatekeeper is untried (section 4) |
| Ubuntu 24.04 on x64 | R0 target, and the only machine where 0.2.4 and earlier install their own tools | The same checks passed, with the managed tools installed by the binary itself, also offline from the real files | `@vsift/linux-x64`; needs glibc 2.35 or later and OpenSSL 3 (`libssl.so.3`), which Ubuntu 22.04 and 24.04 have. The managed whisper.cpp build also needs the OpenMP runtime `libgomp.so.1` (Ubuntu package `libgomp1`, which a minimal container image lacks; section 5.1) |
| Another Linux on x64 with glibc 2.35 or later and OpenSSL 3 | not a target | Nothing | The binary is built on Ubuntu 22.04 and may run; it has not been tested |
| Linux on Arm, Intel Macs, Windows on Arm, Windows 10, Alpine and other musl Linux | not supported | Nothing | The launcher says so and exits 127 (section 10) |

- **"R0 target" means a target VSift was built and tested for**, not yet a supported
  platform: the support matrix, [`support-and-resource-profiles.md`](../planning/support-and-resource-profiles.md),
  states the four rules a machine must meet before it earns the word "supported", what each
  machine has shown and what is still missing ([L-035](../planning/known-limits.md#l-035)).
  What was run where is in [`p13-distribution.md`](../planning/p13-distribution.md) and the P14
  plan.
- **Managed installation** (`vsift setup install`, section 5.1) is qualified on Ubuntu 24.04 x64 only
  (ADR 0023 decision E). Since `0.3.0` it also installs the tools on Windows x64 and macOS on
  Apple silicon (section 5.1b, ADR 0032); hosted runners have shown those installs, with no
  power-loss campaign there ([L-215](../planning/known-limits.md#l-215)). With 0.2.4 and earlier, on Windows and macOS
  you install FFmpeg, FFprobe, whisper.cpp and the speech model yourself and tell VSift
  where they are (section 5.2).
- **What 0.4.1 promises** (as 0.2.0 to 0.4.0 did) is the `vsift` command-line grammar, its exit codes and its v1 JSON
  contracts ([`cli-v1.md`](../contracts/cli-v1.md)). They change only by addition: new commands,
  fields and failure codes may appear, and what exists keeps its meaning. Nothing else is
  promised: the readable text that commands print without `--json` is for people and may
  change, and the accuracy figures were measured on a synthetic corpus. The release
  qualification of 0.4.1 is recorded in the release evidence ledger: sixteen items passed for 0.4.1-rc.2, three are waived and none of
  the waivers is a pass (the trial of an AI assistant without the skill, which missed one hard requirement in one run of eleven; the
  adversarial isolation evidence of the worker host; and the try-outs of section 4), and the last item is the completeness check itself.
  The trial of an assistant with only `vsift mcp` configured is not one of the twenty items; it failed once and then passed, as told above.
  `vsift mcp`'s tools are a contract of their own ([`mcp-v1.md`](../contracts/mcp-v1.md)), which also changes only by addition.
- **Not signed.** The Windows and macOS executables carry no Authenticode signature and
  no Apple notarization. Section 4 says what that means for you and how to check a
  download instead.

To install through a package manager you need Node.js 22 or later, or Bun 1.2 or later,
to run the small launcher. Installing from a native archive needs neither.

## 2. Install with a package manager

The npm package is `vsift-cli`; the command it installs is `vsift`. **Ask for it without a
tag:** 0.4.1 is published under the dist-tag `latest`, which is what a plain `vsift-cli` means.
The dist-tag `next` is for release candidates and you do not need it; it names `0.4.1-rc.2`,
the candidate 0.4.1 was built from, or a later candidate or release. The empty `0.0.0`
placeholder that was `latest` before 0.2.0 has no command: if `vsift` is not found after an
install and your package manager reports `vsift-cli` at `0.0.0`, it resolved the placeholder
(for example a registry mirror that has not caught up; Yarn's one-day hold below may do the same,
which was not tried), and asking for the exact version, `vsift-cli@0.4.1`, installs the
release. Install globally, so the
`vsift` command is on your `PATH`:

```console
npm install --global vsift-cli
pnpm add --global vsift-cli
bun add --global vsift-cli
```

Yarn 4 has no global install; add VSift to a project and run it through Yarn:

```console
yarn add vsift-cli
yarn vsift --version
```

Recent Yarn 4 releases (4.18.1 checked) hold back any version published less than a day
ago (`npmMinimalAgeGate`, default one day), so Yarn users get 0.4.1 (as they did 0.2.0 to 0.4.0) a day after it was
published, and every later release a day after its publish. Until then Yarn
reports that the versions of `vsift-cli` or `@vsift/...` "are quarantined" (seen with the exact
version of 0.1.0, 6.5 hours after its publish). Wait a day, or exempt VSift in the project's
`.yarnrc.yml`:

```yaml
npmPreapprovedPackages:
  - vsift-cli
  - "@vsift/*"
```

Or run it once without installing:

```console
npx vsift-cli --version
pnpm dlx vsift-cli --version
yarn dlx --quiet --package vsift-cli vsift --version
bunx vsift-cli --version
```

**What is installed.** The `vsift-cli` package holds a small launcher (`bin/vsift.cjs` and
`lib/launcher.cjs`) and the agent skill (`skills/vsift/`, the folder to give Claude Code or
Codex). It lists the three platform packages as optional dependencies at its own exact
version; your package manager installs only the one whose `os` and `cpu` match your
machine. No package runs an install script, so installs work unchanged when scripts are
disabled (`--ignore-scripts`, Bun's default, pnpm's and Yarn's settings), and installing
downloads nothing else. After the install the command works offline. Media tools and the
speech model are separate (section 5).

**On Windows, do not let `cmd.exe` read text you did not write** ([L-109](../planning/known-limits.md#l-109),
issue #257). npm and pnpm create a `vsift.cmd` beside the `vsift.ps1` that PowerShell runs for
`vsift` (Yarn 1 creates the `.cmd` and no `.ps1`), and `cmd.exe` reads the command line of a
`.cmd` file as its own syntax: it expands `%NAME%`, can drop a double quote, and acts on an
unquoted `>`, `|` or `&`. The argument `a;echo,x>marker`, started through `vsift.cmd`, created
the file `marker`: a command it spelled ran (with the published 0.1.0 on a hosted Windows
runner, and again on Windows 11 on 2026-10-16). **No package can avoid this.** npm, pnpm and
Yarn 1 write a `.cmd` for every command a package installs, whatever its `bin` names (a native
`.exe` included), and `cmd.exe` acts on the text while it starts the file, before the file's
first line runs: a `.cmd` that ignores its arguments runs the command as well. The launcher
starts after that, with arguments already changed, which it cannot tell from arguments a caller
wrote that way.

- **Who is affected.** A program that passes `vsift` text it did not write (a search query
  taken from a transcript, a file name) and **ends up starting `vsift.cmd`**: through a shell
  (Node's `child_process.exec` or `execSync`, Python's `subprocess` with `shell=True`,
  `cmd /c vsift ...`, a batch file), **or with an argument list after looking `vsift` up
  through `PATHEXT`**, which lists `.cmd` and not `.ps1`: Python's
  `subprocess.run([shutil.which("vsift"), ...])` started `vsift.cmd` and ran the marker command
  (2026-10-16), and Go's `exec.Command("vsift", ...)` looks commands up the same way (documented,
  not tried here). A person is affected who types such text at a `cmd.exe` prompt or, after a
  Yarn 1 global install (no `.ps1`), at a PowerShell prompt. Not affected: typing `vsift` in
  PowerShell after an npm or pnpm install (it runs `vsift.ps1`), in Git Bash (the extensionless
  script) or under Bun (`vsift.exe`). For the 14 hostile file names (each had to open the file)
  and 11 hostile arguments (each had to run no command) of the published-artifact check, with
  leading dashes, spaces, accents, `$()`, `;&^`, `%` and `--help` after `--`, VSift answered
  exactly as when it is started directly: on a hosted runner through all three, and on
  Windows 11 through npm's and pnpm's `vsift.ps1` (2026-10-16) in PowerShell 7. Windows
  PowerShell 5.1 passed 24 of the 25: it drops a double quote inside an argument, as it does for
  every program it starts (PowerShell 7.3 changed that), and ran no command.
- **Safe routes: an argument list to a file that is not a `.cmd`.** (1) PowerShell or Git Bash.
  (2) The native archive's `vsift.exe` (section 3) called directly: Node `execFile` or
  `spawn` without `shell`, Python `subprocess.run([...])` with a list and the full path of
  `vsift.exe`, a process-creation call in any other language. (3) From an npm or pnpm install,
  the same without `cmd.exe`: run Node on the launcher,
  `execFile(process.execPath, [launcher, ...args])` with `launcher` =
  `<npm root --global>\vsift-cli\bin\vsift.cjs`, which is what the `.cmd` itself runs; or
  call the platform package's `vsift.exe` under `@vsift\win32-x64` (it skips the launcher's
  version and digest checks). (4) `npm exec -- vsift ...` or `npx vsift-cli ...` typed in
  PowerShell: npm quotes each argument for `cmd.exe` itself, and all 25 cases arrived unchanged
  through `npm exec` (2026-10-16; `npx` runs the same code); `npx.cmd` and `npm.cmd` are `.cmd`
  files too, so a program must not start them with text it did not write either. (5) A Bun global install, whose `vsift.exe` is not a
  `.cmd`. The launcher tests (`npm/test/launcher.test.cjs`) install the package with npm on
  Windows, require every hostile case to arrive unchanged through `vsift.ps1` and through the
  launcher route, and check that `vsift.cmd` still behaves as this section says.
- **AI agents on Windows** should run `vsift` from PowerShell, Git Bash or the native
  `vsift.exe`, not through `cmd.exe`.

**Where the skill is.** Since `0.3.0`, `vsift skill install --client <name>` copies the skill
this release was built with into the folder that client reads (`claude-code` for
`.claude/skills/`; `codex`, `copilot`, `cursor`, `gemini-cli`, `opencode`, `goose` or `amp` for
`.agents/skills/`), for you or, with `--project <folder>`, for one project; `vsift skill status`
shows what is there. It never replaces anything without `--replace`, and never anything that is
not a vsift skill ([`../agents/skill.md`](../agents/skill.md)). The package itself runs no install
script. The folder is also under the global package folder: `npm root --global` (or `pnpm root
--global`) names the folder that holds `vsift-cli/skills/vsift/`, to copy by hand.

**Registries and lockfiles.** A registry mirror must serve both `vsift-cli` and the
`@vsift` scope. If an install from a lockfile made on another kind of machine leaves this
machine's platform package out (some package-manager versions record only the platform
they ran on), the launcher says so (exit 127); update the lockfile on a machine of each
kind, or reinstall without it.

## 3. Install from a native archive (no JavaScript runtime)

Each release on GitHub carries one archive per target, `SHA256SUMS`, and each target's
SBOM and notices file. The archive is `vsift-<version>-<target>.tar.gz` (a gzip-compressed
tar file on every system, Windows included; File Explorer opens it and `tar -xf` extracts
it) with `<target>` one of:

| Machine | `<target>` |
| --- | --- |
| Windows 11 x64 | `x86_64-pc-windows-msvc` |
| macOS 15, Apple silicon | `aarch64-apple-darwin` |
| Linux x64 | `x86_64-unknown-linux-gnu` |

It holds one folder with the `vsift` executable (`vsift.exe` on Windows), the licences,
`THIRD-PARTY-NOTICES`, a CycloneDX SBOM (`vsift.cdx.json`) and the agent skill
([`release.md`](release.md) section 2). The steps, in order of how much they prove:

1. **Download** the archive for your machine and `SHA256SUMS` from the release page.
2. **Check the checksum.** It finds a damaged or truncated download. It does not prove
   who made the file, because it comes from the same place as the file
   ([SEC-23](../planning/security-threat-model.md)). `SHA256SUMS` lists the three archives
   only; the SBOMs, notices and npm tarballs are covered by step 3.

   ```console
   grep 'x86_64-unknown-linux-gnu.tar.gz' SHA256SUMS | sha256sum --check       # Linux
   grep 'aarch64-apple-darwin.tar.gz' SHA256SUMS | shasum -a 256 --check       # macOS
   ```

   ```powershell
   (Get-FileHash -Algorithm SHA256 .\vsift-<version>-x86_64-pc-windows-msvc.tar.gz).Hash
   Select-String 'x86_64-pc-windows-msvc' .\SHA256SUMS   # the two hashes must be equal (case aside)
   ```

3. **Check the attestation.** This is the check that matters. Every release file and every
   npm tarball has a Sigstore build-provenance attestation made by this repository's
   Release workflow. With the [GitHub CLI](https://cli.github.com/) signed in to any
   GitHub account:

   ```console
   gh attestation verify vsift-<version>-<target>.tar.gz --repo smormah/vsift \
     --signer-workflow smormah/vsift/.github/workflows/release.yml \
     --source-ref refs/tags/v<version> --deny-self-hosted-runners
   ```

   A pass says this exact file was built by the Release workflow of `smormah/vsift` on a
   GitHub-hosted runner from the commit that tag `v<version>` names. It does not say the
   source is free of bugs, and it is not a claim about who the publisher is: there is no
   publisher signature (section 4).

4. **Extract and run** (Windows 11 has `tar` in a terminal):

   ```console
   tar -xzf vsift-<version>-<target>.tar.gz
   ./vsift-<version>-<target>/vsift --version
   ```

   Put the folder on your `PATH`, or copy the executable somewhere that is. The
   `--version` line ends in the first 12 digits of the commit it was built from, which must
   be the start of the commit the release tag names (`git ls-remote
   https://github.com/smormah/vsift 'refs/tags/v<version>^{}'`).

   **On Windows, use the `tar` that comes with Windows** (`C:\Windows\System32\tar.exe`).
   Git for Windows installs a GNU `tar` too, and when its tools come first on your `PATH` it
   reads `D:\...` as the name of another machine and stops with "Cannot connect to D". Call the
   Windows one by its full path, or give the GNU one `--force-local`. A hosted Windows runner
   met exactly this on 2026-10-02.

## 4. Windows and macOS: SmartScreen, Gatekeeper and what to check instead

The Windows and macOS executables are **not code-signed and not notarized**. That is a
recorded decision (ADR 0023 decision C), not an oversight: certificates and an Apple
developer account are recurring costs and key custody that this stage does not need, so
the trust signals are the Sigstore attestation and npm provenance of section 3 and
section 6, which anyone can verify. It also means **VSift makes no claim of publisher
trust**, and the operating systems treat an unsigned program from the internet with
suspicion. What follows is written from Microsoft's and Apple's documentation: VSift has
not yet watched these prompts appear for one of its own archives. **The try-out that would
have shown them was not done before 0.2.0:** a Windows 11 machine with Smart App Control On,
a machine without a developer's tools installing `vsift-cli` from npm, and a Mac with a
browser download. The maintainer chose to publish 0.2.0 without them (decision H of
[ADR 0024](../decisions/0024-r0-qualification-and-release-candidate.md);
[L-143](../planning/known-limits.md#l-143)), so on these points you may be the first to find
out; if you meet a block, section 12 says how to report it. (One `npx vsift
--version` of the published npm package ran on a Windows 11 machine with no block or
prompt; that machine has Smart App Control Off, so this says nothing about it.)

**Windows.**

- *SmartScreen.* A file downloaded in a browser is marked as coming from the internet.
  When Windows starts such a file that has no download reputation and no signature,
  Microsoft Defender SmartScreen can show a window titled "Windows protected your PC"
  saying it prevented an unrecognized app from starting. **More info** then **Run
  anyway** continues. It is not a verdict that the file is harmful: a new unsigned file
  has no reputation. If you have verified the file (section 3), you may run
  `Unblock-File .\vsift.exe` once instead. Whether the mark reaches the extracted
  executable depends on the tool that extracted the archive.
- *Smart App Control.* Windows 11 can run Smart App Control, which, when it is **On**,
  blocks unsigned programs that Microsoft's reputation service does not recognise
  ([Microsoft's description](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/overview);
  it does not tie this to a download mark). **Installing through npm may therefore not
  help with this.** Check Settings, Windows Security, App and browser control. VSift has not
  been run on a machine where it is known to be On, and expects to be blocked there
  ([L-098](../planning/known-limits.md#l-098)). Microsoft says Smart App Control can only be
  turned on by a clean install, so turning it off is a decision to take with care; it also
  says the feature turns itself off on machines that look like developers'.
- *Policies that allow only signed software* (AppLocker, App Control for Business) will
  refuse VSift for the same reason.

**macOS.**

- *Gatekeeper.* A file downloaded in a browser is quarantined. The first time macOS opens
  a quarantined program that is not notarized it stops it with a message that Apple cannot
  check it for malicious software (older versions: "cannot be opened because the developer
  cannot be verified"). Apple's guide for macOS 15 gives one way through: after the
  attempt open System Settings, Privacy & Security, scroll down, choose **Open Anyway** and
  confirm ([Apple's guide](https://support.apple.com/en-us/102445)). If you have verified
  the file (section 3), `xattr -d com.apple.quarantine ./vsift` removes the mark instead.

**Linux** shows no prompt.

**Installing through npm avoids the download mark** on both systems: a package manager
writes the executable without it, so neither SmartScreen's download check nor Gatekeeper
sees a quarantined file. Command-line downloaders such as `curl` and `gh release download`
generally do not add it either. Smart App Control and signed-software policies are not
described in terms of the mark, as above.

**What to check instead of a signature**, whichever way you installed:

| Check | What it proves | Command |
| --- | --- | --- |
| `SHA256SUMS` | The archive is the one listed on the release page; no proof of origin | section 3, step 2 |
| `gh attestation verify` | The file was built by this repository's Release workflow from the tagged commit | section 3, step 3 (also works on an npm tarball from `npm pack vsift-cli`) |
| `npm audit signatures` | The installed npm packages carry valid registry signatures and provenance attestations from that workflow | section 6 |
| The launcher's own check | The platform package is the one released with this launcher, and the executable's size and SHA-256 are the ones recorded when it was built | automatic on every run (section 10) |

## 5. Install FFmpeg, FFprobe, whisper.cpp and the speech model

VSift needs FFmpeg and FFprobe for any media work. whisper.cpp and its model are needed
only for local speech recognition: a transcript you already have (SRT or WebVTT, `vsift
ingest <video> --transcript <file>`) needs neither. Installing VSift, from npm or an
archive, downloads none of these. Nothing downloads them unless you say yes in
`vsift setup`, or run `vsift setup --unattended --install <parts>` or `vsift setup install`
yourself, and the VSift agent skill never runs it for you.

`vsift setup check` says what is missing and where each tool was found. Run it first and
after every change below. It starts each tool once, one after another, and waits for it to
answer (FFmpeg and FFprobe are asked for their version, whisper.cpp for its help text), and
allows the three of them 30 seconds in all (`--timeout-seconds` takes 1 to 60). The first
check after you install a tool or restart the machine can be slow, because each program is
started for the first time; a status of `no answer` means the tool was found and
VSift had no answer from it in time, not that it is missing: run the check again
([troubleshooting](../guide/troubleshooting.md#missing_capability-a-tool-or-model-is-missing);
every version before `0.2.1` is different, see [section 12](#12-problems)).

### 5.1 Ubuntu 24.04 x64: let VSift install them

To install without a question, for example from a script, name the parts:
`vsift setup --unattended --install video,speech` (add `--json` for a result a script reads,
and `--accept-plan <digest>` to install only the exact plan you reviewed). Naming the parts is
the yes; every download is still pinned and checked. It reports pass, fail or error and never
asks anything.

`vsift setup install` applies a plan you have read and accepted. It works per user, needs no
`sudo`, never elevates and never prompts.

```console
vsift setup check
vsift setup plan --profile desktop                 # read it: what, from where, how big
vsift setup plan --profile desktop --json > plan.json
vsift setup install --plan plan.json --accept-plan <the plan digest>
vsift setup check                                  # video and speech now say ready
```

- **The plan** is read-only and lists, for each component still needed, the publisher, the
  exact address, the exact size, the SHA-256, the licence and notice link, and every file
  it will install. The three components are the FFmpeg and FFprobe build from
  FFmpeg-Builds, BtbN's builds repository (59 MB; FFmpeg 9.1 plus 70 commits, the
  month-end build of 2026-12-31, since `0.5.0`), the whisper.cpp v1.9.5 command-line build (10.4 MB; the
  release's binaries are under its build release `b5454`) and the multilingual `base`
  model from the whisper.cpp model repository (148 MB): about 218 MB in three downloads.
  `0.3.0-rc.4` to `0.5.0-rc.1` install the FFmpeg build of 2026-11-30 (FFmpeg 9.1 plus 7 commits), `0.2.4` to `0.3.0-rc.3` the build of 2026-10-31 (FFmpeg 9.0.2 plus 39 commits), `0.2.3` and earlier
  the build of 2026-08-31, and `0.2.2` and earlier whisper.cpp v1.9.2; after an upgrade, a managed install keeps the version it has, and
  `setup check` says it is older than the reviewed one, until you run `vsift setup` (since `0.5.0`), or `setup plan` and
  `setup install` again, which then install the reviewed version and select it. **The build of 2026-11-30 lacks six memory-safety
  fixes that FFmpeg made on 2026-12-15,** two of them in the HEVC (H.265) decoder that VSift uses; the build of 2026-12-31 has them. Until you have it, open videos only
  from sources you trust ("What is not fixed" at the top of this page has the detail). Keep at least 1 GB of disk free while installing (a cautious figure,
  not a measurement; the plan has the exact sizes). Licence information is disclosure, not
  legal clearance.
- **The digest** is the plan's own fingerprint: copy the `Plan digest:` line of the plan
  (`plan_digest` in the JSON). Giving it to `--accept-plan` is your acceptance of exactly
  that plan. If anything changed since you saved it (the reviewed catalogue, your
  configuration, what is installed in a way that changes the plan), the install refuses
  and tells you to run `setup plan --json` again.
- **What it does,** one component at a time: downloads from the publisher over HTTPS,
  checking the exact size and SHA-256 as the bytes arrive; unpacks only the reviewed files
  into a private stage; runs the tools in the stage (their version banners, a tiny media
  fixture and a tiny speech fixture) before it uses them; then activates the component
  with one atomic step. A component that fails never becomes active, and what was active
  before stays. Run the same command again and it continues from the first component that
  is not current. It restarts an interrupted download from byte zero: it never resumes.
- **A library a minimal image lacks (prerequisite: `libgomp1`).** The reviewed whisper.cpp build is linked
  against the OpenMP runtime, `libgomp.so.1` (Ubuntu package `libgomp1`). A hosted Ubuntu
  24.04 runner has it; the minimal `ubuntu:24.04` container image does not, and there
  `setup install` installs FFmpeg and then stops at the whisper.cpp component with
  `MISSING_CAPABILITY` (the banner check, `provider_failed`). The error names the library: the
  component carries `missing_shared_library: "libgomp.so.1"` and the remediation says to run
  `sudo apt-get install libgomp1` and then the same `setup install` again. (VSift takes the
  library's file name from the program's own error output only when it is a plain library
  name; for any other library the remediation names no package.) Install it before the first
  `setup install` on a container or other minimal image.
- **Where:** `~/.local/share/vsift/managed-v1` (or under `$XDG_DATA_HOME`). Nothing is
  written outside VSift's own folders.
- **Ctrl-C** cancels, discards the stage in progress and keeps what is already active. A
  second `setup install`, `rollback` or `remove` while one runs answers `BUSY` with a hint
  to retry in 30 seconds.
- **Offline or no direct access:** download the three files named by the plan's addresses
  on a machine that can (the file name is the last part of each address), copy them into a
  folder and run `vsift setup install --plan plan.json --accept-plan <digest>
  --artifact-dir /absolute/path/to/folder`. The files go through the same size and SHA-256
  check as a download; you supply only the folder, never an address or a checksum.
- **If `setup install` stops with `download_failed` and the reason `redirect_policy` on FFmpeg (`0.2.3`, `0.2.4`
  and earlier).** On 2026-11-07 the repository these versions download FFmpeg from moved to a new
  owner, and they refuse the redirect on purpose. `0.3.0` points at the new address, so upgrading to it (section 7)
  is the simple way; to stay on an earlier version use one of two
  ways, both tried with the published `0.2.4` binary on a hosted Ubuntu 24.04 runner:
  1. Take the three files by hand. Download each file the plan names, with the FFmpeg address changed from
     `https://github.com/BtbN/FFmpeg-Builds/releases/download/...` to
     `https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/...` (the rest of the address and the file
     name stay the same), put the three files in one folder and run
     `vsift setup install --plan plan.json --accept-plan <digest> --artifact-dir /absolute/path/to/folder`.
     VSift checks each file's size and SHA-256 against its own pins, as for a download.
  2. Install FFmpeg and FFprobe with your distribution (`sudo apt-get install ffmpeg`). VSift finds tools on the
     `PATH`, so `vsift setup plan` then offers only whisper.cpp and the model, and `setup check` ends `ready`.
     VSift has not reviewed the distribution's FFmpeg (section 5.2).
- **Managing what is installed.** VSift keeps each component's current and previous
  version, and never removes one that a running job holds.

  | Command | What it does |
  | --- | --- |
  | `vsift setup list` | Each component's selected and previous version, and whether each verifies. Read-only |
  | `vsift setup rollback <component> [--version <v>]` | Selects the previous (or a named) installed version, after it verifies |
  | `vsift setup remove <component> [--version <v>]` | Removes a version (not the selected one) or the whole component. `--stale-stages` removes what an interrupted install left |
  | `vsift setup repair` | Diagnoses a store an interruption left and prints the commands that fix it. It changes nothing: you run them |

  `<component>` is `ffmpeg_ffprobe`, `whisper_cli` or `whisper_model`. Every command
  re-checks the managed files against their SHA-256 when it uses them; commands that use
  the tools took 0.17 to 0.65 seconds in total on a hosted runner
  ([L-087](../planning/known-limits.md#l-087)).
- **Power loss.** On Ubuntu 24.04 with a local ext4 disk, a managed command that reported
  success survives a power loss, and whatever a power loss catches half done is detected
  and repaired. That is the only filesystem it was tested on
  ([`p13-distribution.md`](../planning/p13-distribution.md)).

If a download fails, section 9 lists each reason. VSift also falls back to section 5.2
whenever it cannot install safely.

### 5.1b Windows x64 and macOS on Apple silicon (since `0.3.0`)

`vsift setup plan` and `vsift setup install` work the same way on Windows x64 and on macOS arm64, and install the
same three things: FFmpeg with FFprobe, whisper.cpp v1.9.5 and the same `base` speech model. The managed folder
is `%LOCALAPPDATA%\vsift\managed-v1` on Windows and `~/Library/Application Support/vsift/managed-v1` on
macOS.

| | Windows x64 | macOS arm64 |
| --- | --- | --- |
| FFmpeg and FFprobe | The FFmpeg-Builds LGPL build of the same version as on Ubuntu (`n9.1-70`, since `0.5.0`), a 179 MB zip | VSift's own LGPL build of the same FFmpeg commit, a 21 MB archive; its source is published beside it |
| Not in the FFmpeg of `0.3.0` to `0.5.0-rc.1` (`n9.1-7`) | Six memory-safety fixes of 2026-12-15, two of them in the HEVC decoder VSift uses ("What is not fixed" at the top of this page) | the same |
| whisper.cpp | VSift's own build of v1.9.5, one executable that needs no Visual C++ runtime, a 0.9 MB archive | VSift's own build of v1.9.5, one executable, a 2.1 MB archive |
| Speech model | `ggml-base.bin`, 148 MB, from the same pinned address as on Ubuntu | the same |

VSift builds the Windows whisper.cpp and both macOS tools itself because no publisher offers what VSift needs there
(upstream's Windows whisper.cpp needs the Visual C++ runtime; nobody publishes an LGPL static FFmpeg or a
whisper.cpp command line for macOS). Each is built twice and compared, carries a build attestation, and is
published as a VSift engine release ([`engines.md`](engines.md)); VSift pins each archive by size and SHA-256
and checks it before use, exactly as it does the other publishers' files.

- **Windows:** the whisper.cpp build needs a processor with AVX2, FMA and F16C, which every processor Windows 11
  accepts has; on an older one the install's smoke test fails and whisper.cpp is not installed
  ([L-216](../planning/known-limits.md#l-216)).
- **macOS:** the whisper.cpp build can use Metal, but VSift always runs it on the processor (`-ng`), so it
  transcribes the same way on every Mac and on a machine without Metal. The FFmpeg build has no software AV1
  decoder, so AV1 video plays only where VideoToolbox decodes it (Apple M3 and later; L-216). Nothing is
  notarized: VSift downloads and runs these files itself, so Gatekeeper does not check them (section 4).
- **What has been shown:** both systems' installs, the check after them and a transcription ran on GitHub's hosted
  Windows Server 2025 and macOS 15 runners ([L-224](../planning/known-limits.md#l-224)); no person has run them on a
  Windows PC or a Mac yet, and no kill or power-loss test runs there (L-215).
- **On-screen text:** the optional `ocr` group (section 5.1a) is offered on both systems and on Ubuntu: VSift's
  own OCR runner for the system, 18 MB on Windows and 25 MB on macOS, installed after the core only when you ask
  for it. The group's install smoke ran on the same hosted runners ([L-225](../planning/known-limits.md#l-225)).
- **Speaker labels:** the optional `speakers` group (section 5.1a) is offered on both systems and on Ubuntu:
  sherpa-onnx's speaker-diarization tool with its ONNX Runtime library and two speaker models, 72 MB on Windows and
  67 MB on macOS in three downloads, installed after the core only when you ask for it. sherpa-onnx's Windows libraries
  do not need the Visual C++ Redistributable ([L-225](../planning/known-limits.md#l-225)).

### 5.1a Optional components (since `0.3.0`)

Some capabilities need an extra tool that local investigation does not: they are **optional components**, named
groups of managed components that a plan installs only when you ask. A desktop plan lists each one with a sentence
about it, its download size, its licences and the command that adds it, and tells whoever runs setup to ask you
first. Nothing optional is installed unless you include it:

```console
vsift setup plan --profile desktop --include online_links --json > plan.json
vsift setup install --plan plan.json --accept-plan <the plan digest>
```

`--include` is repeatable and takes the group's name below. A person at a terminal adds the same groups with the
setup door instead, by their plain names: `vsift setup --include web-videos`,
`vsift setup --include on-screen-text`, `vsift setup --include speaker-labels` or, since `0.4.0`,
`vsift setup --include larger-speech-model` (the door's table lists each one as added, not added or not available).

- **`online_links`** is what fetching a video from a public web page (YouTube and other sites) needs: yt-dlp and
  the Deno runtime it runs, so `ingest --url` can read a public video page, in two downloads: about 85 MB on Ubuntu 24.04 x64, 68 MB on Windows
  x64 and 78 MB on macOS on Apple silicon (Windows and macOS since `0.5.0`). yt-dlp's build is GPL-3.0-or-later,
  Deno is MIT, and downloading from a site is subject to that site's terms. Direct HTTPS video links do not need it.
  **It is a preview:** both tools have known security issues that their newest releases did not fix on 30 December 2026,
  and setup says so before it installs them. Open only links you trust
  ([what is known](../guide/online-videos.md#security)).
- **`ocr`** is what reading the text shown on screen needs (`vsift ocr` and `vsift ocr search`): VSift's own OCR
  runner with ONNX Runtime 1.31.0 and the two PP-OCRv5 text models, **one download of about 18 to 25 MB** (23 MB
  on Ubuntu 24.04 x64, 18 MB on Windows x64, 25 MB on macOS on Apple silicon; `setup plan` states the next whole
  megabyte, 24, 19 and 25). It is offered on all three systems. The
  runner is MIT OR Apache-2.0, ONNX Runtime is MIT and the models are Apache-2.0 (PaddleOCR's, converted to ONNX
  by RapidOCR); the archive carries every licence file beside them. Everything runs on your machine and, from `0.5.0`,
  nothing is sent anywhere. **In earlier versions, on Linux and macOS, the ONNX Runtime library queues usage data to be sent
  to Microsoft when text is read.** In our test on Linux it held the runner's full path, which normally includes your
  account name, and nothing from the picture or its text. `vsift setup remove ocr_runner` stops it; what the library has
  already queued stays in a folder of its own, which you can delete ([L-325](../planning/known-limits.md#l-325)). The archive is one of VSift's own engine releases (`ocr-runner-v0.2.0-r1`; releases up to `0.4.1` install `ocr-runner-v0.1.0-r1`), built twice and
  compared byte for byte and attested like the other engines
  ([`engines.md`](engines.md)); the ONNX Runtime library is already inside it (taken from Microsoft's NuGet
  package since the GitHub archives went away, [L-254](../planning/known-limits.md#l-254)), so the group pins
  VSift's own release and nothing else. The install smoke starts the runner with `describe`, which hashes the
  library and the models beside it and names the build; `vsift ocr` then uses it with no setting, after a runner
  you registered with `setup configure ocr-runner` and before one on `PATH`.
- **`speakers`** is what labelling who speaks in a transcript needs (`vsift transcript speakers`, and
  `search --speaker` and the labels in `transcript get` after it): **three downloads of about 67 to 75 MB** (75 MB on
  Ubuntu 24.04 x64, 72 MB on Windows x64, 67 MB on macOS on Apple silicon; `setup plan` states the next whole
  megabyte). It is offered on all three systems. The pieces are sherpa-onnx's speaker-diarization tool with the ONNX
  Runtime library it loads (Apache-2.0 and MIT, two files of sherpa-onnx's own release archive), the pyannote
  segmentation 3.0 model (MIT) and NVIDIA's NeMo TitaNet small speaker-embedding model (Apache-2.0, attributed under
  Creative Commons Attribution 4.0 as TitaNet's model card requires; `setup plan` carries the full notice). Everything
  runs on your machine and nothing is sent anywhere. The three files come from their publishers' releases (sherpa-onnx
  v1.13.8 and Hugging Face) and are checked by the sizes and SHA-256 pinned in VSift; sherpa-onnx publishes no
  checksum for the archive, so VSift's pin is the anchor ([L-217](../planning/known-limits.md#l-217)). The release
  archives hold no licence file, so none is installed beside them ([L-226](../planning/known-limits.md#l-226)). The
  install test starts the tool on a three-second tone with both models; `vsift transcript speakers` then uses them
  with no setting, unless you give `--diarizer`, `--segmentation-model` or `--embedding-model`.
- **`speech_small`** (since `0.4.0`; `larger-speech-model` at the setup door) is a larger speech model: whisper.cpp's multilingual `small` model
  (`ggml-small.bin`), **one download of 488 MB**, from the same pinned Hugging Face revision as the reviewed
  `base` models, MIT. It is offered on all three systems. Once it is installed, transcriptions use it in place of the
  148 MB `base` model, unless you registered a model of your own with `setup configure-model`. It needs about 800 MiB of
  memory while it transcribes (about 330 MiB with `base`), and a transcription takes about three times as long: a
  recording of an hour about 44 to 55 minutes on a four-core computer, against about 14 to 16 (hosted runners, scaled up from
  shorter recordings; [ADR 0017's note of 2026-12-28](../decisions/0017-local-asr-through-whisper-cpp.md#2026-12-28-note-the-speed-table-measured-again-050-rc1-and-main)
  has the measurement). Its time limits grow with it: each 30-second piece of audio may take up to 374 s
  instead of 120 s, and `job start` answers in the foreground only for a recording under about three minutes instead
  of ten. The maintainer chose the full `small` over its 5-bit quantization (190 MB, about 500 MiB) on 2026-12-03: on the
  x86 computers measured then it was both more accurate and faster. To go back to `base`, run
  `vsift setup remove whisper_model_small`. The install test runs whisper.cpp with it on a tone.

  **When a model you registered comes first** (since `0.4.1`). A model registered with `setup configure-model`, by
  you or by an earlier release, is always used before the larger model. If it is not the `small` model itself
  (`ggml-small.bin`), the install's result and `vsift setup check` both say so:

  ```text
  Speech model: a model you registered, ggml-base.bin (base)
  The larger speech model is installed but not in use: a model you registered comes first.
  To use the larger model, register a small model file in its place: vsift setup configure-model --file <full-path-to-ggml-small.bin>
  ```

  The registered file is named by its file name only, never its folder, and any control or hidden character in
  that name is shown as U+FFFD or `<U+XXXX>` notation. With no registration the line says which
  model VSift installed is in use: `Speech model: the larger model VSift installed (small)` or
  `Speech model: the standard model VSift installed (base)`. In `--json`, `setup install` adds the warning
  `larger_model_not_in_use` and `data.larger_model_not_in_use`, and `setup check` carries
  `local_asr.larger_model_not_in_use` and, always, `local_asr.model.source` (`registered`, `managed_small`,
  `managed_base`, `none`, or `host` when a program that embeds the engine supplies its own recogniser). Nothing removes a registration ([L-263](../planning/known-limits.md#l-263)), so to switch,
  register a copy of `ggml-small.bin` (487,601,967 bytes, section 5.2) with `setup configure-model --file <full path>`.
  The copy VSift installed lies in the managed folder under `versions-v1/whisper_model_small--<version>/`, but a
  registration of it stops working if the group is removed or updated, so a copy of your own is the steadier choice.
- **Installed after the core.** `setup install` installs FFmpeg, whisper.cpp and the model first, then each
  optional component on its own. If an optional component cannot be installed (a proxy that blocks its download,
  say), the core stays installed, the result is `partial` (exit 0) with a warning, and its line says what failed and
  what to try; run the same command again to retry it.
- **`setup check`** lists each optional component as `installed`, `not_installed` or `unavailable` on this machine,
  apart from the status of local investigation. A component row says where it came from (`source`: `managed`, or
  `user_managed` for a tool you supplied, shown with the first line of its own version output and its SHA-256).
- **On Windows, `ocr` needs Microsoft's Visual C++ Redistributable for x64.** ONNX Runtime's Windows library depends on it (it imports `MSVCP140.dll` and `VCRUNTIME140.dll`; read from the installed copy on a hosted Windows runner, [L-225](../planning/known-limits.md#l-225)). Most PCs have it already, because many programs install it. If yours does not, the `ocr` group's install test fails, the core stays installed and VSift says so: install the Redistributable from <https://aka.ms/vs/17/release/vc_redist.x64.exe> and run the same command again. VSift does not install it for you.
- **Your own OCR runner.** To use a runner you built or were given, register it once with an absolute path:
  `vsift setup configure ocr-runner --executable /absolute/path/to/vsift-ocr-runner`. Its ONNX Runtime library
  and its two models must sit beside it (in `onnxruntime/` and `models/`, or flat); `vsift ocr` checks the build when
  it runs. `setup check` does not look at a registered runner: its `ocr` row says `not_installed` until you add the
  managed group ([L-225](../planning/known-limits.md#l-225)).
- **Your own yt-dlp (any system).** VSift installs a reviewed yt-dlp on all three systems. To use one of your own
  instead, or on a system VSift does not install on, install it yourself and register it once, with absolute paths, as
  with the other tools in section 5.2. Also register the JavaScript runtime it needs (Deno); without one, YouTube may
  refuse:

  ```console
  vsift setup configure yt-dlp --executable /absolute/path/to/yt-dlp
  vsift setup configure js-runtime --executable /absolute/path/to/deno
  vsift setup check
  ```

  Registering only records the paths; `setup check` runs each file once, with a fixed version request and a private
  temporary folder, and reports it as user-managed. A yt-dlp you register is used instead of a managed one, and
  your runtime only with your yt-dlp, never with the managed one (the pinned pair is only ever run together).
  Nothing reviews a file you supply: keeping it current is yours, sites change, and yt-dlp's own builds are
  GPL-3.0-or-later. Downloading from a site is subject to that site's terms.

### 5.2 Any machine: bring your own

On a machine without a catalogue (section 1), with a release before `0.3.0` on Windows and macOS, or whenever you
prefer your own tools, install FFmpeg and FFprobe with whatever you normally use, and, for local speech
recognition, whisper.cpp's `whisper-cli` and a model. VSift does not review, pin or
redistribute these builds. whisper.cpp publishes no macOS command-line build (v1.9.5 has only a
library framework for Apple systems), so there you
build it from its source, take it from a package manager, or let VSift install its own (section 5.1b). Tools on your `PATH` are found
automatically; tools elsewhere are registered once, with absolute paths:

```console
vsift setup configure ffmpeg --executable /absolute/path/to/ffmpeg
vsift setup configure ffprobe --executable /absolute/path/to/ffprobe
vsift setup configure whisper --executable /absolute/path/to/whisper-cli
vsift setup configure-model --file /absolute/path/to/ggml-base.bin
vsift setup check
```

**Videos with Japanese (ARIB) captions need the right FFmpeg (from `0.5.0`).** FFmpeg can read such captions
with either of two libraries, `libaribcaption` or `libaribb24`. VSift never lets FFmpeg open `libaribb24`,
because it has two known security flaws and no fix ([L-227](../planning/known-limits.md#l-227)). If your own FFmpeg has only that
one, VSift refuses a video that carries an ARIB caption track with `INVALID_SOURCE`. Let VSift install its own FFmpeg
(section 5.1 or 5.1b), or use a build that has `libaribcaption`; `ffmpeg -decoders` lists what yours has.

On Windows use paths such as `"C:\tools\ffmpeg\bin\ffmpeg.exe"`. The default reviewed model is the
multilingual `base` model, `ggml-base.bin`, 147,951,465 bytes, SHA-256
`60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe`; `setup check` reports
a file with that size and hash as the pinned model, and a different model as a different
model. Three more files are reviewed, all from the Hugging Face repository `ggerganov/whisper.cpp` at revision
`5359861c739e955e79d9a303bcbc70fb988958b1`: `ggml-base-q5_1.bin` (59,707,625 bytes, `base`'s 5-bit quantization),
and since `0.4.0` `ggml-small-q5_1.bin` (190,085,487 bytes, SHA-256
`ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb`) and `ggml-small.bin` (487,601,967 bytes, SHA-256
`1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b`), the larger `small` model, which is
slower. From `0.4.0`, `setup configure-model` registers only a reviewed model: it reads the file once
(a few seconds for the largest) and refuses any other, such as a `medium` file VSift has
not reviewed, with `INVALID_ARGUMENT` and the list of reviewed files. The model registered
before stays in use. Up to `0.3.0` any file was registered, and speech recognition then
refused it at use until a reviewed model was registered again. `setup check` says speech is `ready` only when whisper.cpp answers, the model is a
reviewed one and a short built-in speech test passes (tools that answer with no model
registered say `model missing`); the first media operation that
needs them (today `ingest --transcript`) then runs a small built-in video through FFmpeg and
FFprobe once and refuses a pair that fails.
VSift never deletes a tool you registered.

## 6. Check what you installed

A short walk-through, in the order that shows the most for the least effort. Use a scratch
folder.

1. **The command runs.** `vsift --version` prints `vsift <version> (<12 hex digits>)`: the
   release build names its source commit (section 3 shows how to compare it with the tag).
   `vsift --help` lists every command.
2. **The npm packages are the released ones** (npm installs only), from a project folder
   so that `npm audit signatures` has something to read:

   ```console
   mkdir vsift-check && cd vsift-check
   echo '{"private": true}' > package.json    # PowerShell: Set-Content package.json '{"private": true}'
   npm install vsift-cli
   npm audit signatures
   npx vsift --version
   ```

   `npm audit signatures` should report the registry signatures and the provenance
   attestations as verified (for 0.1.0 on Windows it reported 4 packages with verified
   registry signatures and 4 with verified attestations); npmjs.com shows each version as
   built and signed on GitHub Actions.

   With npm 10, this command can fail with `EMISSINGSIGNATUREKEY` and "has attestations but no
   corresponding public key(s) can be found". This happens when one of the npm registry's caches
   holds an incomplete copy of a package's record, and running it again may not help. It does not
   affect the installation. To check where a package came from in another way, use
   `gh attestation verify` on the tarball from `npm pack` (section 3, step 3).
3. **The archive is the released one** (archive installs): section 3, steps 2 and 3.
4. **Your setup is ready.** `vsift setup check` shows a table that says whether video and
   speech work here; `vsift setup check --json` reports each tool and how it was found
   (`managed_version`, your configured path, or `PATH`). After section 5.1, `vsift setup list` reports each component
   `verified`.
5. **A first run** on a short video you may share (a supplied transcript needs no speech
   recognition): `vsift ingest ./clip.mp4 --transcript ./clip.vtt`, then `vsift session
   list`. Sessions are disposable and expire after 24 idle hours; `vsift session close
   <session>` ends one now.

## 7. Upgrade

- **npm:** install again: `npm install --global vsift-cli` (likewise for
  pnpm and Bun; Yarn: `yarn add vsift-cli` again in the project). Someone who installed a
  release candidate of 0.2.0, 0.2.1, 0.2.2, 0.2.3, 0.2.4, 0.3.0, 0.4.0 or 0.4.1 with `@next` is moved to 0.4.1 the same way, because `latest` is the higher
  version. A candidate of a later release is newer than `latest`, so the same command installs the older
  `latest` until that release is published: ask for the exact version to stay on the candidate
  (`vsift-cli@<version>`). `@next` is not the way to get releases. The launcher and the
  platform package move together, because the launcher pins the platform packages to its
  own exact version; the launcher refuses a platform package of another version (exit 126).
- **Archive:** extract the new archive over an empty folder and replace the old one, after
  the checks of section 3.
- **Managed tools** do not change with VSift. A newer VSift can carry a newer reviewed
  catalogue, and since `0.2.3` `vsift setup check` says so: a line such as
  `Update available (security fixes): whisper_cli is on whisper.cpp-v1.9.2-ubuntu-x64`
  (`[update, security] whisper_cli: ...` in `0.2.3` itself; and `managed_updates` in its JSON), with `security` when the new pin carries security fixes
  the old version lacks. `0.2.3` is such a case: a managed install made by `0.2.2` or earlier has
  whisper.cpp v1.9.2, and `0.2.3` pins v1.9.5. `0.2.4` is another: a managed install made by `0.2.3` or earlier has the FFmpeg build of 2026-08-31, and `0.2.4`
  pins the build of 2026-10-31 (FFmpeg 9.0.2 plus 39 commits, with upstream's memory-safety fixes; the older build is marked superseded for security fixes). `0.3.0` is a third: it pins the build of 2026-11-30 (FFmpeg 9.1 plus 7 commits), which has the fixes of four High FFmpeg records the build of 2026-10-31 lacks, so a managed install made by `0.2.4` to `0.3.0-rc.3` (on Windows and macOS, the pre-releases) is told its FFmpeg is superseded for security fixes. `0.4.0` pins the same FFmpeg and whisper.cpp builds as `0.3.0`; its catalogues add only the optional larger speech model (section 5.1a). `0.4.1` changes no tool and no catalogue. **`0.5.0` is a fourth: it pins the build of 2026-12-31 (FFmpeg 9.1 plus 70 commits), which has six memory-safety fixes the build of 2026-11-30 lacks**, so a managed install made by `0.3.0` to `0.5.0-rc.1` is told its FFmpeg is superseded for security fixes. To move to the new pins, update VSift and run
  `vsift setup` (since `0.5.0`): it shows what it would download and asks first. To review a plan instead:

  ```console
  vsift setup plan --profile desktop --json > plan.json   # read it; components already current are skipped
  vsift setup install --plan plan.json --accept-plan <the plan digest>
  vsift setup check                                        # no update line is left for a tool that has a newer reviewed version
  ```

  **An optional tool is updated only when you include it.** Since `0.5.0`, one command does it: update VSift, then
  run `vsift setup --include <extra>`, which shows what it would download and asks first. (With `--unattended --install video,speech` it
  does not ask.) `0.5.0` pins the OCR runner `0.2.0`, which reads each
  identical line once and is needed for `vsift ocr --reading quick`. If you added on-screen text with an earlier release, `vsift setup check`
  prints `Update available: ocr_runner is on ocr-runner-0.1.0-r1-...`, and
  `vsift setup --include on-screen-text` updates it. (For a plan to review first:
  `vsift setup plan --profile desktop --include ocr --json > plan.json`.) Until then `vsift ocr` keeps working with `0.1.0`. After it, `vsift ocr` on a session you still have open starts a new index and
  reads its frames again.

  The same release pins yt-dlp 2026.12.12 and Deno 2.9.10 on Ubuntu, for security. If you added web page videos with an
  earlier release, you keep the old ones until you run `vsift setup --include web-videos`; `vsift setup check` names both until then.

  Only what changed is downloaded (for `0.2.3`, the 10.4 MB whisper.cpp build; for `0.2.4`, the 136 MB FFmpeg build; for `0.3.0` on Ubuntu, the 59 MB FFmpeg build; for `0.5.0`, of the basic tools only the FFmpeg build if you come from `0.3.0` or later: 59 MB on Ubuntu, 179 MB on Windows, 21 MB on macOS; optional extras you added are updated with `vsift setup --include <extra>`). The old version
  stays installed as the previous version: `vsift setup rollback whisper_cli` selects it again,
  and `vsift setup remove whisper_cli --version <the old key>` deletes it.
- **Sessions, configuration and managed tools** are kept. Going back to an older VSift is
  not supported: it may refuse a session a newer one wrote
  ([L-044](../planning/known-limits.md#l-044)).
- **What was run.** P14 ran the npm upgrade on hosted runners with sessions, a retained bundle and a
  registered configuration in place: the configuration came back byte for byte, an earlier session read
  as before and a new session worked. Until 2026-10-05 only 0.1.0 was published, so those upgrades were
  0.1.0 over 0.1.0 and 0.1.0 to a locally built newer version ([L-111](../planning/known-limits.md#l-111)).
  On 2026-10-05, after the publish, the same run upgraded the **published 0.1.0 to the published 0.2.0-rc.1**
  over the real registry on hosted Windows, macOS and Ubuntu runners with the same result (`P14 published
  artifacts`, run 37328348087): the first run of a newer published release over an older one. Only npm was
  upgraded, and no pnpm, Yarn or Bun upgrade was run. On 2026-10-07 the same run upgraded the published 0.1.0 and the
  published 0.2.0-rc.1 to the published 0.2.0-rc.2 on the three systems with the same result (runs 37602931887 and
  37611381117), and on 2026-10-08 the published 0.1.0 and the published 0.2.0-rc.2 to the published 0.2.0-rc.3 (runs
  37748859247 and 37752825599). On 2026-10-09, after its publish, the same run upgraded the published 0.1.0 and the published
  0.2.0-rc.3 to the published 0.2.0 on the three systems with the same result (runs 37999883603 and 38000209110). On 2026-10-15, after its publish, the same run upgraded the published 0.2.0 and the published 0.2.1-rc.3 to the published 0.2.1 on the three systems with the same result (runs 38765075608 and 38765697122). On 2026-10-18, after its publish, the same run upgraded the published 0.2.1 and the published 0.2.1-rc.3 to the published 0.2.2-rc.1 (runs 39082002714 and 39086086198), and after its publish the published 0.2.1 and the published 0.2.2-rc.1 to the published 0.2.2 (runs 39139010023 and 39139382067). On 2026-10-24 the same run upgraded the published 0.2.2 and the published 0.2.2-rc.1 to the published 0.2.3-rc.1 (runs 40050562861 and 40050843508). On 2026-11-04 the same run upgraded the published 0.2.3 and the published 0.2.3-rc.1 to the published 0.2.4-rc.1 (runs 41827276819 and 41827851878), and on 2026-11-05, after its publish, the published 0.2.3 and the published 0.2.4-rc.1 to the published 0.2.4 (runs 41942975404 and 41943487299). On 2026-12-02 the same run upgraded the published 0.2.4 and the published 0.2.3 to the published 0.3.0-rc.4 (runs 46794512006 and 46795097310), and after its publish the published 0.2.4 and the published 0.3.0-rc.4 to the published 0.3.0 (runs 46946228395 and 46976959124). On 2026-12-10 the same run upgraded the published 0.3.0 and the published 0.2.4 to the published 0.4.0-rc.1 (runs 48462930433 and 48464060993), and on 2026-12-12 to the published 0.4.0-rc.2 (runs 48994534351 and 48999005643). On 2026-12-15, after its publish, the same run upgraded the published 0.3.0 to the published 0.4.0 on the three systems with the same result (run 49437192178); the upgrade from 0.4.0-rc.2 passed on Windows and macOS and stopped on Ubuntu on a fault in the test (run 49443275838). On 2026-12-19 it upgraded the published 0.4.0 and the published 0.3.0 to the published 0.4.1-rc.1 (runs 50536567117 and 50539837272), and on 2026-12-24 to the published 0.4.1-rc.2 (runs 51589058846 and 51589090133); the runs for 0.4.1 itself happen after its publish.

### 7.1 Upgrading from 0.2.1 or earlier

What 0.2.2 fixes, what 0.2.1 fixed, and why there is no way back. (These notes moved here from the README on 2026-10-27.)

**From 0.2.1** ([the changelog](../../CHANGELOG.md) has every change):

- **A worker host stopped while it recognises speech** ([#404](https://github.com/smormah/vsift/issues/404)): up to 0.2.1 a program that runs `vsift job run` or `vsift job batch` and stops it could see the stopped request recorded as a failure that says a tool is missing, and delivering it again replayed that failure. In 0.2.2 the stopped request is cancelled and resumable, and on Windows each tool VSift starts runs in a console of its own.
- **Smaller fixes:** on Windows the free space is checked before a video is copied; a copy that clearly cannot finish in time stops early; a named pipe, a device or a socket given as the video is refused without being opened; refusals and the advice for a missing tool say why and what to do. `candidates --omit periodic` is a new, opt-in option.

**A worker's request record written by 0.2.2 can be read as damaged by 0.2.1**, so going back to 0.2.1 can cost such a request.

**From 0.2.0 or earlier,** three more problems were fixed in 0.2.1:

- **`setup check` after a restart** ([#391](https://github.com/smormah/vsift/issues/391)): up to 0.2.0 the check could answer `[timeout]` for an FFmpeg or FFprobe that was installed and healthy, call the setup `blocked` and advise installing a tool you have. 0.2.1 waits 30 seconds, not 5, and tells a tool that was slow from one that is missing.
- **A long pause in a recording** ([#353](https://github.com/smormah/vsift/issues/353)): in 0.2.0, one 30-second stretch with very little recognised speech could fail a whole local transcription with `MISSING_CAPABILITY` and keep nothing. In 0.2.1 that stretch is recorded as a gap: the run finishes `partial`, names it, and `vsift search` reports it as not transcribed.
- **Speech lost where two pieces meet** ([#359](https://github.com/smormah/vsift/issues/359)): VSift transcribes long recordings in overlapping 30-second pieces, and in 0.2.0 up to a few seconds of speech could go missing at a seam with nothing saying so. 0.2.1 keeps such a piece, at the price of some repeated words, and lists the stretches where words could not be placed. Up to about half a second at the end of a piece can still be missing without a sign ([the limit](../planning/known-limits.md#l-156)).

The fixes of 0.2.1 are shown on stand-in recordings, not yet on the real recordings that found them. **A session written by 0.2.1 or later can be read as damaged by 0.2.0**, so going back to 0.2.0 after using 0.2.1 can lose that session; section 7 says how to upgrade, and section 12 has the details of each known issue.

## 8. Uninstall

P14 walked this section on hosted Windows, macOS and Ubuntu runners after the upgrade run above: the
managed tools removed, the package gone, VSift's own folders exactly the ones step 3 names, and
deleting them left no trace; the evidence bundle, the registered tools and the source videos stayed.

1. **Managed tools first, if you used them** (you need the `vsift` command for this):
   `vsift setup remove ffmpeg_ffprobe`, `vsift setup remove whisper_cli`, `vsift setup
   remove whisper_model`, then, if you added web videos, `vsift setup remove yt_dlp` and
   `vsift setup remove js_runtime_deno`, then, if you added on-screen text, `vsift setup remove ocr_runner`,
   if you added speaker labels, `vsift setup remove speaker_diarizer`, `vsift setup remove speaker_segmentation_model`
   and `vsift setup remove speaker_embedding_model`, if you added the larger speech model,
   `vsift setup remove whisper_model_small`,
   then `vsift setup remove --stale-stages`. Content VSift cannot
   prove is its own (a link, an unknown file) is kept and `vsift setup repair` names it; delete
   the managed folder by hand in that case ([L-090](../planning/known-limits.md#l-090)).
2. **The package:**

   ```console
   npm uninstall --global vsift-cli
   pnpm remove --global vsift-cli
   bun remove --global vsift-cli
   yarn remove vsift-cli        # in the project
   ```

   This removes the launcher, the platform package and the command. Bun 1.2 leaves the
   platform package in its global folder, `~/.bun/install/global/node_modules/@vsift/`,
   where nothing runs it, and on Windows also a `vsift.exe` in Bun's `bin` folder that no
   longer starts vsift; delete them to tidy up. Package caches keep the downloaded
   tarballs until you clean them (`npm cache clean --force`, `pnpm store prune`, `yarn
   cache clean`, `bun pm cache rm`). An archive install is deleting its folder and its
   `PATH` entry.
3. **VSift's own folders**, if you want them gone:

   | What | Windows | macOS | Linux |
   | --- | --- | --- | --- |
   | Configuration (registered tool paths, and the record of the media-tool check) | `%LOCALAPPDATA%\vsift` | `~/Library/Application Support/vsift` | `$XDG_CONFIG_HOME/vsift` or `~/.config/vsift` |
   | Disposable sessions (private copies of videos you ingested) | `%LOCALAPPDATA%\VSift-sessions` | `~/Library/Caches/VSift-sessions` | `$XDG_CACHE_HOME/vsift-sessions` or `~/.cache/vsift-sessions` |
   | Managed tools | `%LOCALAPPDATA%\vsift\managed-v1` (since `0.3.0`) | `~/Library/Application Support/vsift/managed-v1` (since `0.3.0`) | `$XDG_DATA_HOME/vsift/managed-v1` or `~/.local/share/vsift/managed-v1` (the `vsift` folder above it holds nothing else: delete it too) |

   `vsift session clean --expired` removes expired sessions first, if you prefer.
4. **What VSift never deletes:** your original videos and transcripts (it works on private
   copies), the evidence bundles you exported with `session retain` (they stay where you
   put them, outside automatic cleanup), and any tool you registered with `setup
   configure` (it can address only its own managed folder).

## 9. Proxies, firewalls and corporate environments

**npm side.** A registry mirror must serve `vsift-cli` and the `@vsift` scope. The
packages have no install scripts, so a policy that disables scripts changes nothing.
`npm audit signatures` needs the registry; its provenance check may also need Sigstore's
public services. A policy that allows only signed programs cannot run VSift (section 4).

**Setup** (`vsift setup` on your yes, or `setup install`) is what downloads tools, and `vsift ingest --url` fetches a
video from a link you give it.

Setup talks only to the reviewed publishers, over HTTPS. It uses the system proxy settings (on Linux the `HTTPS_PROXY`
and `ALL_PROXY` variables are tested) and never prints proxy credentials. It follows redirects only along the route in
this table, so a firewall has to allow both hosts of a route:

| Part | Hosts |
| --- | --- |
| FFmpeg, whisper.cpp | `github.com`, then `release-assets.githubusercontent.com` |
| The speech models, the larger one included | `huggingface.co`, then `us.aws.cdn.hf.co` |
| On-screen text | `github.com`, then `release-assets.githubusercontent.com` |
| Speaker labels | all four: one of its two models comes from `huggingface.co`, the rest from `github.com` |
| Web page videos (yt-dlp and Deno) | `github.com`, then `release-assets.githubusercontent.com` |

`vsift ingest --url` has no fixed list. A direct link to a video file goes to the host in the link and to any host that
one redirects to. For a web page, yt-dlp chooses the hosts, so no list can be given, and it handles proxies
differently ([L-209](../planning/known-limits.md#l-209)). If you don't add web page videos and don't register a yt-dlp
of your own, VSift fetches direct links only.

A failed setup download is `DOWNLOAD_FAILED` (exit 7) with one reason and no address, header or credential in the message:

| Reason | What happened | What to do |
| --- | --- | --- |
| `tls` | The server's certificate is not trusted here, for example a TLS-intercepting proxy | Add your organisation's CA to the system trust store, or use `--artifact-dir` |
| `redirect_policy` | A redirect left the reviewed route (another host or scheme, credentials in the address, more than three hops) | A proxy or captive portal, or a publisher that moved its files: use `--artifact-dir` or section 5.2; report it if it persists with no proxy |
| `http_status` | The server did not answer with one complete `200` (an asset removed, a refusal, a rate limit, a partial `206`) | Retry later, or `--artifact-dir` |
| `proxy_auth` | The proxy asked for credentials (`407`) | Give the proxy its credentials in the proxy address your environment uses, or `--artifact-dir` |
| `offline` | No connection, a dropped or stalled transfer, or the deadline | Check the network and run the same command again (it restarts that download) |
| `size` | The declared or received size is not the reviewed size | The file is not the reviewed file: do not retry blindly; use section 5.2 or report it |

**The time a download is given.** Connecting may take 15 s, and a transfer that receives nothing for 30 s stops as
`offline`. Each file's whole transfer may take 600 s, or since `0.4.0` longer for a large file: as long as the file takes
at 2 Mbit/s (250,000 bytes a second). So the 488 MB `small` model may take about 33 minutes, and a file of 150 MB or less
keeps the 600 s it had before. A connection of 5 Mbit/s finishes every reviewed file in about half its time.

Bytes of the reviewed size with the wrong SHA-256 are a different failure,
`INTEGRITY_FAILURE` (also exit 7): the file is discarded and never used. The reviewed
addresses and hosts are fixed in VSift; if a publisher withdraws a file or changes its
download host, the install fails safe until a new VSift release carries a new reviewed
catalogue ([L-099](../planning/known-limits.md#l-099)), and section 5.2 is the way
meanwhile.

## 10. What the launcher checks, and its exit codes 126 and 127

Each time it runs, the launcher finds the platform package for this machine, checks that
it has the launcher's own version and that the executable's size and SHA-256 are those
recorded when the release was built, and then runs it with your arguments, standard
input, output and error. It exits with vsift's status; if vsift is ended by a signal, so
is the launcher. The checks take 5 to 11 ms on the hosted CI machines (about 40 ms on
a workstation without SHA extensions).

If the launcher cannot run vsift it prints one message on stderr, starting with
`vsift (npm launcher):`, and exits with a status vsift itself never uses:

| Exit | Meaning | What to do |
| ---: | --- | --- |
| 127 | No platform package for this machine: optional dependencies were omitted (`--omit=optional`, `--no-optional`), the lockfile was made without it, or the machine is not supported | Reinstall `vsift-cli` with optional dependencies included, on one of the machines in section 1 |
| 126 | The platform package is refused or cannot start: another version, an executable that does not match its recorded digest (damaged or replaced), a damaged launcher package, or a start error (on Linux, glibc or OpenSSL 3 missing; on Windows, an executable path of 260 characters or more) | Reinstall `vsift-cli`; on Windows with a very long install path, install in a folder with a shorter path ([L-094](../planning/known-limits.md#l-094)) |

The message names the package it expected, the version and the three machines the release is
built for (section 1). The
digest check finds a damaged or mismatched package; it is not a defence against someone
who can already write to the install folder ([L-093](../planning/known-limits.md#l-093)).

## 11. Ctrl-C and signals

Ctrl-C works as it does without the launcher: a long command cancels at its next step
and ends with `CANCELLED`, and a second Ctrl-C stops it faster. On Linux and macOS the
launcher also passes on `SIGTERM` and `SIGHUP`, and `SIGINT` when it is not running in a
terminal. A supervisor should signal the `vsift` process it started rather than its whole
process group, which would deliver the signal twice ([L-091](../planning/known-limits.md#l-091)).

## 12. Problems

**A known issue of 0.2.0, fixed in 0.2.1: `vsift transcript retranscribe` of a whole recording failed as `MISSING_CAPABILITY` although speech
recognition works** ([#353](https://github.com/smormah/vsift/issues/353)). Speech is
recognised in 30-second chunks. If one chunk of a real recording holds very little recognised speech (a long pause while the speaker types
is enough) and one of its few segments is rejected as unusable, 0.2.0 fails the whole run and keeps no chunk, and `vsift job resume`
fails at the same chunk. `vsift setup check` still says everything is in place, and reinstalling whisper.cpp does not help, whatever
the error's remediation text says. In 0.2.1 a stretch whose answer cannot be used is a recorded gap and the run finishes `partial` instead of failing; that is shown on stand-in recordings, not on the recording that found it. On 0.2.0, upgrade, or give VSift a transcript
(`vsift ingest ./recording.mp4 --transcript ./recording.vtt`), which skips local recognition, or transcribe in ranges
(`vsift transcript retranscribe <session> --from <microseconds> --to <microseconds>`) and move a range's edges by a few seconds if one fails,
which can get past the chunk. This was found with the first real recording tried; every accuracy figure before it came from a synthetic corpus.

**A known issue of 0.2.0 and of the 0.2.1-rc.1 release candidate, changed in 0.2.1: a transcript made by `vsift transcript retranscribe` could be missing up to a few seconds of speech where two pieces meet, and nothing said so**
([#359](https://github.com/smormah/vsift/issues/359)). VSift recognises speech in 30-second pieces that
overlap by 5 seconds, and merges them. On both real recordings tried, a sentence broke off at the end of one piece and resumed several seconds later at some of
the seams, and the words between were missing from the transcript (the cause is read from the code, not yet confirmed with the recogniser's own output). `vsift search` and the transcription
result still reported the whole range as transcribed, and no warning gave a time, so a missing word read as "nothing was said". 0.2.1 keeps such a piece, at the price of repeated words, and lists the stretches where words could not be placed;
it is not complete (up to about half a second at the end of a piece can still be missing without a sign, [L-156](../planning/known-limits.md#l-156)) and it is shown on stand-in recordings, not on a real one; the changelog says what it leaves. On 0.2.0 or 0.2.1-rc.1, upgrade, and check a transcript you rely on against the recording where the pieces meet: the overlaps are
5 seconds long and start every 25 seconds, counted from the start of the range you transcribed (at 0:25, 0:50, 1:15 and so on for a whole recording), and a sentence that breaks
off near one is the sign. Or give VSift a transcript (`vsift ingest ./recording.mp4 --transcript ./recording.vtt`), which skips local recognition. Transcribing a range with
`--from` and `--to` does not avoid it, because a range has seams of its own.

**A known issue of every version before 0.2.1-rc.3 (0.1.0, 0.2.0, 0.2.1-rc.1 and 0.2.1-rc.2), fixed in 0.2.1: the first `vsift setup check` after a restart can say `[timeout]` for
FFmpeg and FFprobe, call the setup `blocked` and tell you to install tools you already have**
([#391](https://github.com/smormah/vsift/issues/391), [L-161](../planning/known-limits.md#l-161)). Those versions allow FFmpeg, FFprobe and whisper.cpp
5 seconds in all to answer, one after another (FFmpeg and FFprobe are asked for their version, whisper.cpp for its help text). A large FFmpeg build that is started for the first time since the machine came up can use that up
(on the one Windows 11 machine where this was seen, with real-time virus scanning, FFprobe alone was reported to take 4.7 seconds), and the answer then says
"Install or locate this trusted tool" under a tool that is installed and working. Nothing is wrong with the tools. **Run `vsift setup check` again**, or run
`vsift setup check --timeout-seconds 30`, or upgrade. In 0.2.1 the limit is 30 seconds, and a tool that did not
answer in time is told so, with what to do, instead of getting the advice for a missing tool. It was seen once, on one machine, on Windows, and the fix was checked by hand on a second Windows machine; whether macOS and Linux show it was not checked.

**A known issue of 0.2.1, fixed in 0.2.2: the worker host on Windows** ([#404](https://github.com/smormah/vsift/issues/404), [L-167](../planning/known-limits.md#l-167)). The hosted check that shuts a worker down while a local recognition is running failed twice on Windows, once because
two provider processes were still alive when the check looked and once because the cancelled recognition was reported as failed with `MISSING_CAPABILITY`; it passed on Ubuntu and macOS and on the candidate this release was built from. Nobody has seen it
outside that hosted check. It concerns programs that run `vsift job run` or `vsift job batch` as a worker and stop it, and 0.2.2 fixes it: the stopped request is cancelled and resumable, and on Windows each provider runs in a console of its own; the same hosted check passed on Windows on the release candidate 0.2.2 was built from (2026-10-18), once. On 0.2.1, upgrade. Whether it happens in use on 0.2.1 is not known: if you run the worker host on Windows and stop a worker while it is recognising speech, a provider process may be left for a moment, or a request may report a failure where a cancellation was expected.

**`INTEGRITY_FAILURE` right after `--session-root <folder>`.** If the folder already exists and
VSift did not create it (an empty folder you made with `mkdir`, say), VSift never adopts it and
leaves it untouched. The error's remediation says so: name a `--session-root` path that does not
exist yet (VSift creates it, private to you), or delete the folder yourself if it holds nothing
you need. An empty folder made a moment ago is refused after a wait of up to five seconds,
because it could be another VSift process still creating it.

Run `vsift setup check --json` and read [`SUPPORT.md`](../../SUPPORT.md) before opening an
issue; remove secrets, personal information and sensitive paths first. Security
concerns follow [`SECURITY.md`](../../SECURITY.md). Maintainers publishing a release use
[`release.md`](release.md).

# Security policy

VSift processes untrusted media and invokes specialist native tools. Security reports are taken seriously.

VSift runs FFmpeg, FFprobe and whisper.cpp on local media, and the programs of the optional
parts you add. It downloads in two cases. **Setup,** on Windows (x64), macOS (Apple silicon) and
Ubuntu 24.04 (x64), fetches reviewed tools, each pinned by size and SHA-256, after you accept
its plan or name the parts to install. **`vsift ingest --url`** fetches the video at the link it
is given. For a web page, yt-dlp does that, and VSift can't see or limit what yt-dlp connects to
([L-209](docs/planning/known-limits.md#l-209)).
Every external provider run goes through the bounded, shell-free process
supervisor of P02, with explicit executable provenance and descendant lifecycle
containment (a Windows Job Object, a Unix process group). Containment ends the
providers when a command is interrupted or fails. It does not cover two cases of a
host killed outright: on Windows, a kill (not an interruption) in the first instants of
a provider's start leaves that provider suspended, and it stays until it is ended or
the machine restarts ([L-129](docs/planning/known-limits.md#l-129)); on Unix, a running
provider finishes its current unit ([L-055](docs/planning/known-limits.md#l-055)). This does not make an
ambient executable trusted or turn desktop process containment into a filesystem,
network, CPU, memory or PID sandbox. The
[baseline review](docs/planning/baseline-review.md) records remaining hardening gaps;
the [threat model](docs/planning/security-threat-model.md) and
[verification plan](docs/planning/verification.md) define proposed release controls.
These documents do not certify that the planned mitigations have shipped.

## Supported versions

VSift 0.4.1, published on 2026-12-26 under npm's `latest` tag, is the version that receives security fixes. `0.4.0` (2026-12-15), `0.3.0` (2026-12-02), `0.2.4` (2026-11-05), `0.2.3` (2026-10-27), `0.2.2` (2026-10-18), `0.2.1` (2026-10-15), `0.2.0` (2026-10-09), the 0.1.0 pre-release (2026-10-01) and the release candidates are published but are not a supported version: they receive none, so move to the newest release.

The table says which versions receive security fixes. It was a policy until `0.2.0` was published, and it is the practice from that day; with `0.4.1` published, the newest release line is `0.4.x` and its newest version is `0.4.1`. It is about security fixes, not about platforms: which machines VSift has been shown to work on is in the [support matrix](docs/planning/support-and-resource-profiles.md).

| Version | What it is | Security fixes |
| --- | --- | --- |
| The newest `0.4.x` | The current release line, published under npm's `latest` tag. `0.4.1` (published on 2026-12-26) is its newest version; `0.4.0` (2026-12-15) was its first | Yes. A fix is released as a new patch version of the line (`0.4.2` and so on) with a security advisory. Only the newest patch of the line is fixed, so `0.4.0` receives none since `0.4.1` was published. **Three known problems are open in `0.4.1`,** and the next release fixes all three. The FFmpeg it installs lacks six memory-safety fixes; until then, open videos only from sources you trust ([L-321](docs/planning/known-limits.md#l-321), [#773](https://github.com/smormah/vsift/issues/773)). On Ubuntu only, the yt-dlp of the optional web page videos part bundles two components with critical advisories; until then, remove it with `vsift setup remove yt_dlp` ([L-323](docs/planning/known-limits.md#l-323), [#779](https://github.com/smormah/vsift/issues/779)). On Linux and macOS, if you added on-screen text, its reader queues usage data for Microsoft: on Linux with the reader's full path, which normally includes your account name. Until then, run `vsift setup remove ocr_runner` to stop it; everything but on-screen text keeps working ([L-325](docs/planning/known-limits.md#l-325), [#794](https://github.com/smormah/vsift/issues/794)). |
| `0.5.0` | The release line after `0.4.x`. Its release candidates go to npm's `next` tag, and the release goes to `latest`. **`0.5.0-rc.1` installs the same FFmpeg as `0.4.1`, without six memory-safety fixes. From `0.5.0-rc.2` on, VSift installs a newer FFmpeg that has them,** and the release is made from `0.5.0-rc.2` or a later candidate ([L-321](docs/planning/known-limits.md#l-321), [#773](https://github.com/smormah/vsift/issues/773)). Updating VSift does not replace the FFmpeg you have: run `vsift setup` and say yes to the update. An older yt-dlp that VSift installed on Ubuntu also stays until you run `vsift setup --include web-videos` ([L-323](docs/planning/known-limits.md#l-323), [#779](https://github.com/smormah/vsift/issues/779)). **Web page videos are a preview:** the yt-dlp and Deno they need have known security faults of their own, so open only links you trust ([L-326](docs/planning/known-limits.md#l-326), [L-327](docs/planning/known-limits.md#l-327)) | **Until `0.5.0` is published under `latest`, the newest `0.4.x` keeps receiving security fixes**, from the branch `release/0.4.x`. From then on the newest `0.5.x` does. |
| `0.3.x` | The release line before it (`0.3.0`), superseded by `0.4.0` | **No, since `0.4.0` was published on 2026-12-15**, as the line's own rule said: until then the newest `0.3.x` (`0.3.0`) received security fixes from the branch `release/0.3.x`. Move to `0.4.1`. |
| `0.2.x` | The R0 release line (`0.2.0` to `0.2.4`), superseded by `0.3.0` | **No, since `0.3.0` was published on 2026-12-02**, as the line's own rule said: until then the newest `0.2.x` (`0.2.4`) received security fixes from the branch `release/0.2.x`. Move to `0.4.1`: the FFmpeg that `0.2.4` installs for you lacks fixes of High FFmpeg records that the FFmpeg of `0.3.0`, `0.4.0` and `0.4.1` has. |
| `0.2.0-rc.N`, `0.2.1-rc.N`, `0.2.2-rc.N`, `0.2.3-rc.N`, `0.2.4-rc.N`, `0.3.0-rc.N`, `0.4.0-rc.N`, `0.4.1-rc.N`, `0.5.0-rc.N` | The release candidates, published under `next` and never announced (`0.2.0-rc.1`, `0.2.0-rc.2`, `0.2.1-rc.1`, `0.2.1-rc.2`, `0.2.1-rc.3`, `0.2.2-rc.1`, `0.2.3-rc.1`, `0.2.4-rc.1` and `0.3.0-rc.1` to `0.3.0-rc.4`, and `0.4.0-rc.1` and `0.4.0-rc.2` since 2026-12-15, and `0.4.1-rc.1` and `0.4.1-rc.2` since 2026-12-26, are deprecated on npm) | No. The release replaces them. |
| `0.1.0` | The first pre-release (2026-10-01) | No. Move to the newest release. |
| The default branch | Source for building from the repository | Fixes land here first. |

Fixes are made as soon as practical and without a promised delay (see [Reporting a vulnerability](#reporting-a-vulnerability)). Software the project does not control, such as FFmpeg, whisper.cpp and your operating system, is patched by its publishers; the [known-limits register](docs/planning/known-limits.md) records what is known about the builds VSift reviews.

## Reporting a vulnerability

Do not open a public issue for a suspected vulnerability.

Use the repository's **Security** tab and select **Report a vulnerability** to submit a private GitHub security advisory. Include:

- affected revision or version;
- operating system and architecture;
- reproduction steps or a minimal synthetic fixture;
- potential impact;
- any suggested mitigation.

Do not send sensitive real-world recordings as evidence. Construct the smallest rights-safe reproduction possible.

The maintainers will acknowledge a complete report as soon as practical, assess severity, coordinate remediation and disclosure, and credit reporters who wish to be named.

## Security scope

High-priority areas include:

- command or argument injection;
- unsafe archive extraction or path traversal;
- deletion outside VSift-owned temporary storage;
- unverified binary or model downloads;
- sensitive transcript, path, or credential disclosure;
- denial of service through unbounded media or provider output;
- malicious media exploiting VSift's own parsing or orchestration.

Vulnerabilities in FFmpeg, Whisper, operating-system components, or other upstream software should also be reported to the relevant upstream project. Reports are still welcome when VSift can reduce exposure or improve isolation.

## Known issue: the Windows command file of npm and pnpm

On Windows, npm and pnpm write a `vsift.cmd` file for the `vsift` command, and `cmd.exe` reads the command line of a `.cmd` file a second time: it expands `%NAME%`, can drop a double quote and acts on an unquoted `>` or `|`. A program that builds a `cmd.exe` command line (Node's `exec`, Python's `subprocess` with `shell=True`, `cmd /c`) from text it did not write, and starts `vsift` through it, can have that text run, and so can one that passes an argument list after finding `vsift` through `PATHEXT` (Python's `shutil.which`), because that finds the `.cmd`. VSift cannot change a file that npm and pnpm generate, and no package can avoid it: `cmd.exe` acts on the text while it starts any `.cmd` file, before the file's first line. Start `vsift` from PowerShell or Git Bash, or run the native `vsift.exe` with an argument list and no shell; the PowerShell shim, Bun and the native archive are not affected. The details, and the same advice for programs and AI agents, are in the [install guide](docs/operations/install.md#2-install-with-a-package-manager) and [known limit L-109](docs/planning/known-limits.md#l-109).

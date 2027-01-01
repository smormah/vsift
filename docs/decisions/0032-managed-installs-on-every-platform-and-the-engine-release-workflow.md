# ADR 0032: Managed installs on Windows, macOS and Linux, optional components, and the engine release workflow

- Status: **Proposed, 2026-10-21.** The maintainer decided the story on 2026-10-21 (one-command setup on every
  supported system: `vsift setup plan`, then `vsift setup install`) and the decisions D1 to D6 below the same day;
  the design was approved by the supervisor that day. It becomes Accepted when its last pull request merges.
- Date: 2026-10-21
- Refines: [ADR 0023](0023-r0-distribution-managed-installation-and-handoff-check.md) (decision E, managed
  installation on Ubuntu 24.04 x64 only; the transaction of section 3), [ADR 0014](0014-progressive-dependency-setup.md)
  (the 2026-09-13 direct-origin clarification), [ADR 0008](0008-cli-and-json-contract.md) (the v1 contract) and
  [ADR 0027](0027-the-road-to-1-0.md) (engines are optional pinned adapters). It supersedes ADR 0023's decision E
  and, for the engines named in decision D below, ADR 0014's rule that VSift hosts no provider binary; both ADRs
  stay as they were accepted, with a note pointing here.
- Tracking: the 0.3.0 managed-installs story; [#409](https://github.com/smormah/vsift/issues/409) (online links, whose
  setup half this ADR absorbs from draft #503); the OCR and speaker-label stories (ADR 0030 and ADR 0031, in
  review), which add their components on top of it.
- Register: [L-214](../planning/known-limits.md#l-214) (this pull request); L-215 and L-216 with the catalogue and
  the engine workflow; [L-224](../planning/known-limits.md#l-224) with the Windows and macOS catalogues (W5a).

## Context

Managed installation exists on one host profile, Ubuntu 24.04 x86-64 (ADR 0023 decision E). On Windows and macOS a
user must find FFmpeg, FFprobe and whisper.cpp alone, which is the step new users most often fail at and the one an
agent cannot do for them. 0.3.0 adds engines that are optional (on-screen text, speaker labels, online links), each
an external tool or model pinned in the managed catalogue. The installer could only read tar archives, installed
all of a plan's components as one chain that stopped at the first failure, and had no notion of a component a user
may leave out.

The publishers' own builds were read on 2026-10-21 from their release pages and APIs only (nothing was downloaded
to a development machine):

| System | FFmpeg (the build Linux pinned on 2026-10-21, `n9.0.1-11-ge47273f4d9`; see the note of 2026-11-06) | whisper.cpp v1.9.5 |
| --- | --- | --- |
| Ubuntu 24.04 x64 | BtbN `autobuild-2026-08-31-13-27`, linux64 LGPL `.tar.xz` (pinned) | `b5454/whisper-bin-ubuntu-x64.tar.gz` (pinned) |
| Windows x64 | the same release's `win64-lgpl-9.0.zip`, 147,007,942 bytes, the publisher's digest and checksum file agreeing; already reviewed (`p06-windows-artifact-candidate.md`) | `b5454/whisper-bin-x64.zip`, 8,928,640 bytes, attested upstream; built with MSVC and, most likely, the dynamic C runtime and OpenMP |
| macOS arm64 | none suitable: BtbN builds no macOS; the macOS builders found are GPL, unversioned, unsigned or without a published digest | none: upstream publishes only a library framework for Apple systems |

## Decision

### A. Platforms (D6)

The managed targets are **Ubuntu 24.04 x86-64, Windows x86-64 and macOS arm64**, the three systems VSift itself is
published for. macOS x64 and Linux on arm64 get no catalogue: VSift ships no binary for them, GitHub's Intel macOS
runners end in 2027 and ONNX Runtime no longer builds for Intel macOS. Linux stays exactly Ubuntu 24.04 (the only
distribution the reviewed whisper.cpp build was qualified on). Every other host keeps the typed answer it has
today (`unavailable_target`, with the bring-your-own remediation).

### B. Archives

Two readers join the tar, gzip and XZ ones, each written as a parser of hostile input and fuzzed:

- **A bounded zip reader** (`bounded_zip_inventory.rs`) for the Windows publishers' zips (FFmpeg, whisper.cpp,
  ONNX Runtime, Deno). Its policy is narrower than the format so that every reader of the same bytes sees the
  same files: entries tile the file from offset 0 with nothing between them, the central directory follows and
  an end record with no comment ends the file; each local header agrees byte for byte with its central record;
  stored or deflated only, unencrypted, one disk, no Zip64 (its markers and its extra block are refused), no
  comments; regular files and empty directories only (a Unix mode of a link, a device or a FIFO is refused); the
  paths, duplicates and bounds go through the provider-neutral inventory policy the tar readers use, which refuses
  `\`, `:`, `.`, `..` and duplicates under ASCII case folding. Only the selected files are expanded, each stopped
  at its declared size and accepted only when its size, CRC-32, SHA-256 and compressed length equal the review.
  It replaces the one-entry reader of draft #503.
- **A bzip2/tar reader** (`bzip2_tar_inventory.rs`) for sherpa-onnx, which publishes every prebuilt archive as
  `.tar.bz2` (D5). One stream only; a second stream or any trailing byte is refused. The decoder is the `bzip2`
  crate over `libbz2-rs-sys`, a Rust port of libbzip2 with no C build, maintained with bzip2 itself by the
  Trifecta Tech Foundation. Its licence, `bzip2-1.0.6` (permissive, BSD-style), is allowed for that crate alone in
  `deny.toml`, **approved by the maintainer on 2026-10-23**.

The plan's `format` gains `zip` and `tar_bz2`. The fuzz harness gains `zip_inventory` and `bzip2_tar_inventory`
(33 targets).

### C. Optional components (D4)

- **An optional component is a named group of managed components** that a user adds with `setup plan --include
  <name>` (repeatable): `online_links` (yt-dlp and the Deno runtime it needs, Ubuntu only, from #409 and ADR 0028),
  and, with their stories, `ocr` and `speakers`. A group, not a single component, because OCR alone needs three
  components (its runner, ONNX Runtime and its models), each with its own publisher and version. Each group's
  prose (what it adds, the one-sentence summary an agent relays, a terms notice when one applies, where it is
  offered) lives in one place, `vsift-contract`'s `optional_component.rs`.
- **The plan** lists every optional group of the release (the desktop profile; a worker plan lists only what it
  includes) in the additive `optional_components` array: `included`, `not_included` with the command that adds it,
  or `unavailable` on this host; and `operator_decision_required`, the instruction to whoever runs setup to ask the
  operator before accepting. An included group's actions are nested in its entry, so the top-level `actions` stay
  the core's. A group joins the digest only when included, so a plan without `--include` is digested as before.
- **The transaction is split** (`install_managed_plan`). The core installs first, exactly as before: the first
  failure stops it and every optional action is `blocked`. Then each included group installs as a part of its
  own, its pending components staged and smoked together; a group's failure stops only that group. When the core
  is installed and a group is not, the result is **`partial`, exit 0**, with the warning
  `optional_component_not_installed` and, in the additive `optional_groups` array, the managed component that
  failed, its typed reason and failure code and fixed advice that says local investigation is not affected.
- **`setup check`** gains the additive `optional_components` array: every group with `installed` (and the
  versions), `not_installed` (with the command that plans it, on the desktop profile) or `unavailable`. It never
  changes the local-video readiness.
- **New components appear only behind `--include`** (D3): a plan, an install or a check that does not include an
  optional group names no new component.

### D. VSift-built engines (D1, D2)

Where no publisher offers a suitable build, VSift builds one from a pinned upstream source in its own engine release
workflow (section E) and publishes it on this repository's releases; the catalogue pins the asset by size and SHA-256
like any other, through the reviewed GitHub release route.

- **whisper.cpp's command-line build for macOS arm64**, from tag v1.9.5 (`d1be6fde11ac`): static, Metal embedded,
  OpenMP off, no SDL. Upstream's licence is MIT; the archive carries it.
- **An LGPL static FFmpeg for macOS arm64 (D1, the maintainer's decision of 2026-10-21)**, from FFmpeg commit
  `e47273f4d9227152dcbf543cebaf9e2430ddbcc4` (**moved on 2026-11-06 to `7adfbe40dcde598f93a6963d2f7b22cd75202ccc`, on 2026-11-30 to `b19b76de5528db185d0887a931957afbb16d3194` and on 2026-12-31 to `8012bd6348d71fba31006a7eb94d8d9c3b877be2`; see the notes of those dates**), the commit the Linux and Windows pins were built from, configured
  without `--enable-gpl`, `--enable-version3` or `--enable-nonfree`. VSift then distributes an LGPL binary, so the
  release carries the licence text and the exact corresponding source (the source archive of that commit and the
  build recipe) beside the binary, for as long as the binary is published. **This supersedes ADR 0014's
  direct-origin rule for these engines**: VSift does host these binaries. It does not change the rule for any
  binary a publisher builds; VSift still mirrors nothing.
- **whisper.cpp for Windows (D2, the supervisor's decision):** a hosted inventory of `b5454/whisper-bin-x64.zip`
  first reads what its executables import. If they import the Microsoft C runtime or OpenMP DLLs, which a clean
  Windows need not have, VSift builds its own (a static C runtime, OpenMP off, the CPU-variant back ends kept) and
  reruns P07's accuracy check on it: one-command setup needs no prerequisite.
- **The OCR runner** (its story) and the PP-OCRv5 models, whose only pinned source is ModelScope: the models are
  republished unchanged with the runner's release, checked by digest, under their Apache-2.0 notice.

### E. The engine release workflow

`.github/workflows/engines.yml` builds a VSift-made engine from a tagged commit on `main` and publishes it under an
engine tag (`whisper-cli-macos-v1.9.5-r1`, `ffmpeg-macos-v…`, `ocr-runner-v…`). It is held to the release
workflow's standard by its own lint rules, each with broken-copy mutation tests: dispatch only, `dry_run` by
default; a guard that the tag still names the run's commit and that the commit is on `main`; builds on hosted
runners only (no `loki`, no self-hosted label), each built twice and compared; build provenance attested in an
`attest` job, the only one with `id-token`; publishing only in a `publish` job in the protected `release`
environment, after the maintainer's approval, as a draft on the existing tag and then published, **never marked
latest** (`--latest=false` on both steps), never overwriting an asset. Details are in its pull request.

### F. Proof

`P13 managed smoke` runs on all three systems with real downloads on the hosted runners: `setup plan`, `setup
install`, `setup check`, a transcription and a frame.

### G. The v1 contract (D3)

The rule written into [`cli-v1.md`](../contracts/cli-v1.md): **the catalogue-content fields may gain values within
v1**: a plan action's `format`, `component` and `id`, the names and components of optional components, and the
maximum number of actions an optional component carries. Readers must not treat them as closed lists, and skip a
value they do not know. Every other v1 rule stands. The members this ADR adds are additive and written only where
they have something to say: `optional_components` and `operator_decision_required` in a plan; `optional_components`
in `setup check`; `core`, `optional_components` and `optional_groups` in `setup install` only when the plan
includes an optional group.

## Consequences

- One command sets up VSift on all three systems once the catalogue lands; every optional engine reuses the
  same install, lookup, smoke and removal path, and adds only its pins, its prose and its smoke.
- An optional engine can fail to install (a proxy, an unsupported CPU) without a user losing the core.
- VSift now publishes two kinds of binary it did not build from its own source, and the LGPL obligations of one of
  them; the engine workflow's rules and the release environment's approval are the controls.
- The zip reader refuses archives some writers produce (Zip64, comments, backslash separators): a publisher that
  changes its writer makes a re-pin fail at review rather than at a user's install
  ([L-214](../planning/known-limits.md#l-214)).

## Maintainer-only actions

- Approve the `bzip2-1.0.6` licence exception for `libbz2-rs-sys` (slice 1): approved on 2026-10-23.
- Approve `engines.yml` and its lint, and every engine publish (slice 2).
- Add a tag ruleset for the engine tags (`*-v*` other than `v*`), and add those tag patterns to the `release`
  environment's allowed deployment refs (slice 2).

## Implementation note, 2026-10-21 (slice 1: the archive readers and optional components)

The zip and bzip2/tar readers, their fuzz targets and seeds; `ManagedArtifactFormat::Zip` and `TarBz2`; optional
components as groups (`OptionalComponent`, `--include`, the plan's `optional_components`, the split transaction,
`partial`, `setup check`'s `optional_components`); and the `online_links` group with draft #503's yt-dlp 2026.08.19
and Deno 2.9.7 pins on Ubuntu (catalogue revision `ubuntu-24.04-x86_64-2026-10-21-r4`, hosted review run
39535463204). Reused from #503: the plan and install shapes, the core-then-optional transaction, the pins and their
hosted review; replaced: its one-entry zip reader (by the general one) and its online-video-only members (by the
group-generic `optional_groups` and `optional_components`).

## Implementation note, 2026-11-01 (the online links group, #409's setup half)

`setup check`'s `optional_components` entries gain `source` (`managed`, or `user_managed` for a yt-dlp or JavaScript
runtime the user registered with `setup configure yt-dlp|js-runtime`, ADR 0028 section 4.6) and, for a user-managed
file, `sha256`; the entry gains `unused_components` when a registered runtime has no registered yt-dlp to run with.
The group's `unavailable` sentence names the registration for Windows and macOS. The lifecycle commands were checked
on the two components, and a hosted install with `--include online_links` was added to `P13 managed smoke`.

## Implementation note, 2026-10-21 (slice 2: the engine release workflow)

- **D2 measured.** The hosted inventory of `b5454/whisper-bin-x64.zip` (run 39604340709, `tools/p06_archive_inventory.py`,
  which now reads what each PE file imports) shows `whisper-cli.exe`, `whisper.dll` and the ggml DLLs importing
  `msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll` and, for ggml, `vcomp140.dll`: the Visual C++
  redistributable a clean Windows need not have. The same run shows FFmpeg's Windows build importing only the
  universal C runtime and system DLLs, and both zips using only what the zip reader accepts (deflate, with stored in
  FFmpeg's; no Zip64, comments or backslash names). So VSift builds whisper.cpp for Windows too: one executable with
  the static C runtime, no OpenMP and the AVX2, FMA and F16C instructions every processor Windows 11 accepts has;
  P07's accuracy check is rerun on it before the catalogue pins it.
- **The workflow** (`.github/workflows/engines.yml`, runbook [`engines.md`](../operations/engines.md)) has the jobs
  `guard`, `build` (a literal matrix of three legs on `macos-15`, `windows-2025` and `macos-15`; a dispatch builds only
  the chosen engine's leg), `plan`, `attest` and `publish`. Recipes and build scripts are in `tools/engines/`; each
  build fetches the pinned commit, builds twice, compares byte for byte and packages deterministically with an
  inventory the catalogue pins from.
- **Rule 10 of the workflow lint** (`workflows/engines.rs`) holds it to the release workflow's standard, with 55
  broken copies of the real file each refused (28 at first, 27 added by the review of 2026-10-22 below); rules 4 and 9 now name the engine workflow too (its `attest` job is
  the only other one with `id-token`, and it has no LOKI job).
- **The OCR runner** (the coordinator's request of 2026-10-21) is a fourth engine with three targets: VSift's own
  crate built as VSift is, its folder assembled by the OCR story's stage tool (the runtime library and the models
  by pinned size and SHA-256, republished unchanged), and `describe` checked. Open: the managed store keeps a
  component's files flat, and the runner looks in `onnxruntime/` and `models/`; the recommendation is that the
  runner also accepts them beside itself.
- **Dry runs:** `Engines` run 39610758455 built every upstream engine twice, byte for byte the same (the first run,
  39607212953, found the macOS FFprobe builds different until `ZERO_AR_DATE=1`).
- **Nothing is published by this slice.** The first publishes need the maintainer's tag ruleset for the engine tags,
  the engine tag patterns in the `release` environment's allowed refs, a tag and an approval each.

## Implementation note, 2026-10-21 (slice 3, first part: catalogues per target, Windows FFmpeg)

- **Catalogues per target.** `accepted_catalogue(target)` gives each target's catalogue (`accepted_host_catalogue()`
  the host's): Ubuntu 24.04 x86-64 as before, and **Windows x86-64, revision `windows-x86_64-2026-10-21-r1`:**
  FFmpeg and FFprobe from BtbN's `win64-lgpl-9.0.zip` of the release the Ubuntu pin comes from (147,007,942 bytes,
  48 entries; inventory and imports read on hosted run 39604340709) and the same model. macOS has none until its
  engines are published and pinned.
- **A catalogue may offer only some core components.** A dependency whose component the host's catalogue does not
  offer stays the user's (`manual_selection_required`), and `setup check`'s `managed_install` for it is
  `unavailable_target`; the model is planned only where a whisper.cpp can smoke it (the managed one or one that
  already works). So on Windows today `setup plan` installs FFmpeg and FFprobe, and the model beside a user's
  whisper.cpp.
- **Authority across targets.** An action receives publisher authority only when it equals a compiled entry of some
  target's catalogue and its URL is one of the reviewed routes (`REVIEWED_ROUTES`), as before for Ubuntu alone.
- **Proof:** the real-tool smoke and the real CLI install now run on any host with a catalogue; `P13 managed smoke`
  gains their Windows jobs on a dispatch.
- **Left for the second part (after the first engine publishes):** whisper.cpp for Windows (VSift's build, with
  P07's accuracy check), the macOS catalogue (VSift's FFmpeg and whisper.cpp, the model), the OCR runner's entries
  (with the flat-layout question of slice 2), and the hosted proof on macOS.

## Review note, 2026-10-22 (RV-3 on the engine release workflow)

A read-only review found the workflow sound and the lint short of what the maintainer is asked to rely on. Changes
in the same pull request; the design is as above.

- **The lint holds the tag guard (finding 16).** The guard's checks (the ref is the engine's tag and never `v*`, the
  tag still names the run's commit, the commit is on `main`, no release, no draft) had been shell text only, so
  deleting any left every rule green. Each is now a required whole command in the guard's script, in front of the
  line that sets `mode=publish`; the accepted engine names are exactly the dispatch input's options and none starts
  with `v`; `publish` repeats the ref, tag and draft checks after the approval; and `ENGINE_TAG`, `GIT_REF`,
  `SOURCE_COMMIT` and `REPOSITORY` are bound only to the guard's output or the `github` context fields, never
  `github.ref_name`. Fifteen broken copies pin it.
- **A draft is a release (10).** GitHub answers 404 to a tag lookup for a draft, so the guard lists the releases as
  well and refuses with "a draft exists; delete it first"; `publish` checks again with its write token. Whether a
  read-only job token lists drafts is not something the review could confirm, which is why the second check
  exists.
- **The plan names the targets (12).** The guard reads the recipe's `TARGETS` into an output; `plan` fails unless
  exactly those targets' sums files are present; and the lint compares the build matrix with the recipes.
- **Spellings (13, 14).** `gh` with global flags before `release`, `-XDELETE`, `-fkey=value` and `-Fkey=value` are
  refused; `secrets` is refused as a word in any form.
- **One publish group for each engine tag (15):** `engines-publish-${{ needs.guard.outputs.tag }}`, still never
  cancelled, so a queued publish of one engine is not replaced by another's.
- **Accepted, not changed (11).** `attest` signs the planned files before the maintainer's approval at `publish`. A
  rejected publish leaves a provenance statement for files that were never released: it says what was built, not
  that it was released, and the catalogue pins only a release's assets. Moving `attest` into the `release`
  environment would mean two approvals for each publish, so it stays where it is.

## Implementation note, 2026-10-25 (slice 1: the maintainer's approvals and the merge rebase)

On 2026-10-23 the maintainer approved three things in slice 1: the `bzip2-1.0.6` licence exception for
`libbz2-rs-sys` (`deny.toml` and the notices configuration, which now say so), the `Online video components review`
workflow, and the wording of rule D3 in `cli-v1.md` (the catalogue-content fields may gain values; new components
appear only behind `--include`). The branch was rebased onto `main` at `f1af235c` (the release candidate
`0.2.3-rc.1` and the plan records) for the merge; only the records conflicted, and nothing in the design changed.

## Implementation note, 2026-10-25 (slice 2: the maintainer's approvals and the merge rebase)

On 2026-10-22 the maintainer approved three things in slice 2, in a comment on pull request #505: the new workflow
`.github/workflows/engines.yml`, rule 10 of the governance workflow lint (`workflows/engines.rs`) and its guard
module, and the widening of rule 4 (`id-token: write` is also allowed in the engine workflow's `attest` job) and of
rule 9 (the engine workflow may have no LOKI job). The approval covers the files as reviewed at the head of that day;
the tag ruleset and the `release` environment's allowed refs for the engine tags remain the maintainer's to set before
the first publish. The branch was rebased onto `main` at `2a683b0c` (slice 1 merged) for the merge, keeping only
slice 2's own commits; only the records conflicted, and nothing in the design changed.

## Implementation note, 2026-10-25 (slice 3, first part: the maintainer's acceptance and the merge rebase)

On 2026-10-22 the maintainer accepted Windows FFmpeg as a managed pin (decision A1e), in a comment on pull request
#506: BtbN's `win64-lgpl-9.0.zip` of the release the Ubuntu pin comes from, with the same retention and the same
review rule as the Ubuntu pin ([ADR 0023](0023-r0-distribution-managed-installation-and-handoff-check.md), note of
2026-10-04). The branch was rebased onto `main` at `b4172359` (slices 1 and 2 merged) for the merge, keeping only
slice 3's own commits; only the records conflicted, and nothing in the design changed.

*Note, 2026-10-27 ([ADR 0036](0036-the-setup-door.md), section 4, its second pull request):* the core of the
transaction is now two independent parts, video and speech, like the optional groups here. Their downloads run side
by side, "the first failure stops the transaction" holds within a part, and speech's verified download is kept when
video does not install. Optional components keep this record's rule: installed after a complete core, each a part of
its own.

## Implementation note, 2026-11-06 (W5a: the macOS FFmpeg moves to `n9.0.2-39` before its first publish)

Decision D1 named FFmpeg commit `e47273f4d9` (`n9.0.1-11`), the commit the Linux and Windows pins were built from on
2026-10-21. The `0.2.4` hot fix ([#571](https://github.com/smormah/vsift/pull/571), [#573](https://github.com/smormah/vsift/pull/573);
[#272](https://github.com/smormah/vsift/issues/272) is the open tracking issue) moved Ubuntu and Windows to BtbN's
`autobuild-2026-10-31-12-59`, FFmpeg `n9.0.2-39-g7adfbe40dc`. The planner ruled on 2026-11-06 that a macOS build must not ship one FFmpeg
release behind them, and the macOS engine had published nothing, so the recipe moved before any tag: `ffmpeg-macos` is built from
`7adfbe40dcde598f93a6963d2f7b22cd75202ccc` (a strict descendant of the earlier commit, 112 commits later on `release/9.0`, read with
`gh api` on 2026-11-06), its engine version is `9.0.2.39-r1` (tag `ffmpeg-macos-v9.0.2.39-r1`), and its reviewed banner is
`n9.0.2-39-g7adfbe40dc-vsift-r1`. Nothing else in decision D1 changes: the configuration, the licence and the corresponding-source
duty stand. [L-227](../planning/known-limits.md#l-227) and [L-216](../planning/known-limits.md#l-216) record what the newer commit does
and does not fix.

## Implementation note, 2026-11-09 (H1: the FFmpeg builds repository moved to a new owner)

On 2026-11-07 the repository the Ubuntu and Windows FFmpeg pins come from, `BtbN/FFmpeg-Builds`, was transferred to a new
organisation, `FFmpeg-Builds/FFmpeg-Builds`. The old release addresses now answer `301` to the new owner's `github.com`
address, which then answers `302` to `release-assets.githubusercontent.com`. `reviewed_redirect` allows only that last
host, so VSift refuses the extra `github.com` hop (`download redirect_policy`), and the managed FFmpeg install failed on
`main` (Nightly 42439681932, 8 November). The refusal is the design working: a pin is a URL, a size and a SHA-256, and a
repository that moves must be read by a person before VSift follows it.

*Evidence that it is the same publisher and the same bytes* (read with `gh api` on 2026-11-08 and 2026-11-09, nothing
downloaded to a development machine):

- `repos/BtbN/FFmpeg-Builds` resolves to `FFmpeg-Builds/FFmpeg-Builds`, with repository id 292087234 and creation date
  2020-09-01 unchanged, and the `302`'s asset path carries the same id: a transfer, not a new repository.
- The organisation was created on 2026-11-07 at 17:36 UTC and lists no public members; the three commits made after the
  transfer (7 November) are authored by `BtbN`. This is consistent with the same maintainer moving their own repository
  into an organisation. It is not proof: the membership is not public.
- Release `autobuild-2026-10-31-12-59` under the new owner lists the Linux and Windows archives with the pinned sizes
  (136,027,168 and 168,715,328 bytes) and the pinned SHA-256 digests; the build-scripts commit `5031c6f1` that the
  catalogue's source link names resolves under the new owner. The release of 2026-08-31 that `0.2.3` and earlier pin,
  and that the Codex container and the Windows tryout sheet use, likewise lists its pinned sizes and digests.
- Hosted runs of the branch installed both `autobuild-2026-10-31-12-59` archives from the new address through the
  catalogue, which refuses any size or SHA-256 that differs from the pin: `Guide` run 42540792882 (Ubuntu) and
  `P13 managed smoke` run 42540599893 (Ubuntu and Windows). Only the two scenarios that install with an older
  *published* binary stay red, for the cause above (H1b changes their set-up).
- The published `0.2.4` Linux binary, run on a hosted runner (run 42540769420), plans FFmpeg from the old address and
  ends `setup install` with `download_failed` (`redirect_policy`). The maintainer decided on 2026-11-09 that there is
  no `0.2.5`; the fix ships with `0.3.0`, and [`install.md`](../operations/install.md) section 5.1 gives the
  workaround for `0.2.x` that run 42610842957 tried.

*What changed:* the two `FFmpeg` source addresses and the two source-code links in the catalogue name
`FFmpeg-Builds/FFmpeg-Builds`; the publisher's display name is "FFmpeg-Builds (BtbN)"; the catalogue revisions are
`ubuntu-24.04-x86_64-2026-11-09-r6` and `windows-x86_64-2026-11-09-r3`. The pinned release tag, file names, sizes,
SHA-256 digests, archive bounds and file inventories are **unchanged**. The test
`every_github_release_url_names_the_repository_of_its_publisher_record` keeps the URLs and the publisher record from
drifting apart again. **`reviewed_redirect` is not widened**, and its tests are unchanged. The earlier planning records
(`p06-*`, the P14 scan readings) keep their `BtbN/FFmpeg-Builds` links as written: GitHub redirects them, and they
describe what was read at the time. See [L-254](../planning/known-limits.md#l-254).

## Implementation note, 2026-11-20 (W5a: the Windows and macOS catalogues, slice 3's second part)

The three engines of decision D were published from 18 to 20 November 2026, each built twice and compared, attested,
and approved by the maintainer at the `release` environment, none marked latest: `whisper-cli-windows-v1.9.5-r1`
(publish run 44299218614), `whisper-cli-macos-v1.9.5-r1` (44303732626) and `ffmpeg-macos-v9.0.2.39-r1`
(44380924394, with its corresponding source). Their pins were copied from each release's `.inventory.json`, read with
`gh` as data on 2026-11-20 (the inventories' own SHA-256s agree with the release records); no archive was downloaded
to a development machine.

- **Windows x86-64, revision `windows-x86_64-2026-11-20-r4`:** whisper.cpp joins the catalogue as VSift's build
  (decision D2), between FFmpeg and the model, so every core component is offered and the model is planned beside
  the managed whisper.cpp. P07's speech clips ran on the published build before the pin (the workflow's
  `vsift_whisper_windows_tag` input fetches the archive and its inventory from the release and refuses any
  disagreement): run 44733161663 on 093802c3 passed on both legs, the Windows leg on the published archive, whose `whisper-cli.exe` it read as 2,147,328 bytes with the pinned SHA-256.
- **macOS arm64, revision `macos-arm64-2026-11-20-r1`:** VSift's FFmpeg and whisper.cpp and the same model.
  `compatibility_policy()` was shared by every target; the macOS catalogue now carries its own policy, which differs
  only in the expected banners (`ffmpeg version n9.0.2-39-g7adfbe40dc-vsift-r1` and the `ffprobe` one). Only the
  managed smoke checks the banner, against the catalogue being installed, so bring-your-own verification keeps the
  shared policy on every host.
- **Metal.** The macOS whisper.cpp is built with Metal, but VSift has always run whisper.cpp with `-ng`
  (`whisper_cli.rs`, decoding profile `r0-v1`), so recognition is on the CPU on every Mac and the build needs no
  GPU. The hosted macOS jobs of `P13 managed smoke` record whether the runner has a Metal device and must pass
  either way. In run 44739937555 the `macos-15` runner reported no display adapter and no Metal support, and the
  smoke, install and transcription all passed: the build starts and recognises without a GPU.
- **One table per engine archive.** Every engine archive has the same shape (a gzip tar with one root folder named
  by its stem, regular files only), so each is one `EngineRelease` table copied from its inventory, turned into a
  catalogue action by `engine_artifact`. The OCR runner (W5b) is one more table and an optional group; nothing in
  the catalogue's shape has to change for it.
- **Reviewed whisper builds.** `REVIEWED_BUILDS` in `whisper_build.rs` names the two VSift builds beside upstream's,
  so `setup check` reports them as the reviewed v1.9.5 build, by their exact bytes only.
- **Publisher record.** The actions' publisher is `VSift engine release`; their `source_code_url` is the release
  page, which holds the build information (upstream commit, recipe digest, runner image) and, for FFmpeg, the
  source.
- **Proof (section F):** `P13 managed smoke` gains macOS jobs beside the Windows ones; on all three systems the
  install checkpoint now also transcribes F05's speech variant with the managed tools alone. Run 44739937555 on
  `bfbc5ab5`: the smoke and the install passed on Ubuntu, Windows and macOS, and each transcript heard "success
  banner" and "submit" (Windows install 21.4 s, transcription 6.4 s; macOS 30.7 s and 5.1 s). Its one failure, the
  Ubuntu install E2E stage's killed-download check, is a race in that test since the video and speech parts
  download at once (ADR 0036, #538): a kill can find one stage per started download, up to three, and the check
  now allows that. [L-215](../planning/known-limits.md#l-215) and [L-216](../planning/known-limits.md#l-216) are
  amended and [L-224](../planning/known-limits.md#l-224) added.
- **Left for later pull requests:** the OCR group (W5b, L-225 reserved) and the
  speaker group (W5c: see its note of 2026-11-21).

## Implementation note, 2026-11-20 (W5b: the `ocr` group)

The fourth engine, `ocr-runner-v0.1.0-r1`, was published on 20 November 2026 with one archive per system
(`ocr-runner-0.1.0-r1-linux-x64`, `-windows-x64` and `-macos-arm64`; publish run 44380930959, built twice and
compared, attested, approved by the maintainer at the `release` environment, not marked latest). The group's pins
were copied from each archive's `.inventory.json`, read with `gh` as data (the inventories' SHA-256s agree with the
release's `SHA256SUMS` and with `engine-releases-2026-11.md`); no archive was downloaded to a development machine.

- **One component, not three.** Section C expected OCR to need three components (the runner, ONNX Runtime and the
  models), each with a publisher of its own. The release carries all of it: the runner, the ONNX Runtime library, the
  two PP-OCRv5 models and every licence file are one archive of VSift's own engine release. So the `ocr` group is
  **one managed component, `ocr_runner`**, and the catalogue pins VSift's release and nothing else. The ONNX
  Runtime library comes from Microsoft's NuGet package since the GitHub archives went away
  ([L-254](../planning/known-limits.md#l-254), H9, #609); that is the runner release's staging concern, already
  done inside the archive, and no catalogue entry names NuGet. The group's tokens: `--include ocr` on
  `setup plan` (and `on-screen-text` at the setup door, ADR 0036 section 7), the component `ocr_runner` in
  `setup install`, `setup list`, `setup remove` and `setup rollback`, and the part `on_screen_text` in the
  unattended door's result. All are additive (decision G).
- **Flat in the store.** The component's nine files install flat in one folder, each under its archive file's own
  name (`vsift-ocr-runner[.exe]`, the library, `ch_PP-OCRv5_det_mobile.onnx`, `latin_PP-OCRv5_rec_mobile.onnx`
  and the five licence files). The runner already finds its library and models beside itself (ADR 0030,
  `Layout::beside`, since #499). Only the runner is executable. A test holds the catalogue's names and digests to the
  runner's own constants and to the release script, so the two cannot drift.
- **All three targets, revisions bumped.** Ubuntu 24.04 x86-64 (`…-2026-11-20-r7`, after online links), Windows
  x86-64 (`windows-x86_64-2026-11-20-r5`) and macOS arm64 (`macos-arm64-2026-11-20-r2`) each offer the group as
  their `optional_artifacts`; no core entry changed. The group is 23.3, 18.4 and 24.7 MB (the archives'). A desktop
  plan lists it as `not_included` with its add command, a worker plan only when asked, as for `online_links`.
- **The smoke.** The compatibility smoke runs the staged runner's `describe` (it hashes the library and both models
  beside it and names the build in one JSON line) and checks the line's reviewed prefix: protocol 1, runner
  `0.1.0`, ONNX Runtime `1.31.0`. The runner names a library by its digest, so any other library prints
  `sha256-…` and fails. The rest of the line is pinned by the archive's per-file digests. It does not read a frame:
  that is the hosted install checkpoint's job.
- **Use.** `vsift ocr` finds the runner in this order: `--runner`, the one registered with `setup configure
  ocr-runner`, the managed one (verified and held like every managed tool), then `PATH`. The managed folder's files
  are that version's own verified files, so the runner's per-read build proof (ADR 0030) stands as before.
- **Windows needs the Visual C++ runtime for ONNX Runtime.** The import step of the `managed-install-ocr-windows` job (`P13 managed smoke` run 44832924154) read the installed `onnxruntime.dll`: it imports `MSVCP140.dll`, `MSVCP140_1.dll`, `VCRUNTIME140.dll` and `VCRUNTIME140_1.dll`. VSift installs none of them; a Windows PC without the Redistributable fails the group's `describe` smoke, and the door and `setup install` point to it. The runner (static C runtime) is unchanged ([L-225](../planning/known-limits.md#l-225)).
- **Two groups, one test.** With `ocr` beside `online_links`, `two_optional_groups_fail_apart` shows that one group's
  download or smoke failing leaves the other installed and the core active ([L-214](../planning/known-limits.md#l-214)).
- **The door and `setup check`.** The readable table and the setup door gain an "On-screen text" row (`OCR runner`,
  "reading text shown on screen (optional)"), the extras line names every extra that could be added, and the
  unattended door's refusal of an extra it cannot add names the extra being refused. [L-225](../planning/known-limits.md#l-225)
  records that `setup check` does not report a runner registered by hand and that the group was checked on hosted
  runners only.
- **Proof (section F):** `P13 managed smoke` with the group on all three systems (the install checkpoint, then
  `vsift ocr` and `vsift ocr search` on a synthetic video through the managed runner, with an empty `PATH`), and
  `P16 OCR runner` parity staying green. The coordinator dispatches the runs; they are recorded on the pull request
  and in L-225's evidence, not here.
- **Left for a later pull request:** the speaker group (W5c, below).

## Implementation note, 2026-11-21 (W5c: the `speakers` group)

The speaker group (ADR 0031) is the optional group `speakers`, offered on all three systems. Unlike the OCR group it
is three components, because three publishers supply it and VSift builds none of it: sherpa-onnx's own release
archive, pinned by URL, size and SHA-256 (GitHub's asset digest, the only one published, [L-217](../planning/known-limits.md#l-217)),
the pyannote segmentation 3.0 model (one raw file at the Hugging Face revision `9403a690`, anchored by Hugging Face's
LFS SHA-256) and the `NeMo` `TitaNet` small model (one raw file of sherpa-onnx's model release, anchored by that
release's `checksum.txt`). Before pinning anything every upstream address and digest was re-read as metadata (`gh api`
for the release assets and their digests, a HEAD request with a neutral client name for the two model files); all five
resolved and agreed with the evaluation's pins (sizes, digests and the Hugging Face linked size), and nothing was
downloaded to a development machine. The pins are the ones the evaluation's `flat-folder` job measured on hosted
runners of all three systems (`P16 speakers evaluation` run 39621390749,
[`speaker-labels-evaluation.md`](../planning/speaker-labels-evaluation.md) section 10.1).

- **Three components, one group.** `speaker_diarizer` (sherpa-onnx's `sherpa-onnx-offline-speaker-diarization` with
  ONNX Runtime's library beside it: two files out of the archive's 32 to 44, installed flat), `speaker_segmentation_model`
  (`pyannote-segmentation-3.0.onnx`) and `speaker_embedding_model` (`nemo_en_titanet_small.onnx`). The group's tokens
  are `--include speakers` on `setup plan` (and `speaker-labels` at the setup door), the three components in
  `setup install`, `setup list`, `setup remove` and `setup rollback`, and the part `speaker_labels` in the unattended
  door's result; all additive (decision G). Each component has its own version key, so a re-pin of one never moves
  another; the group installs as one part (a failure of any component leaves none of the group active, the core and
  the other groups untouched).
- **The archive's bounds are pinned from the archive.** The reader takes a `.tar.bz2` (D5) and the catalogue
  bounds it by the most entries it may hold, the sum of its declared sizes and a cap on its decompressed tar stream.
  The first two were derived from the evaluation's inventory (every regular file, with the folders they sit in);
  `tools/p13_archive_inventory.py` re-reads them from the archive itself on a hosted runner, first in each
  `managed-install-speakers` job of `P13 managed smoke`, and fails if the pins do not describe the archive, so a wrong
  bound shows there and not in a user's install.
- **Two files, not the archive.** The tool needs ONNX Runtime beside it and nothing else (the evaluation ran it from
  a flat folder with no library path variable on all three systems), so the catalogue selects exactly those two
  files; every other member (more than forty other programs and libraries) is read for the inventory and discarded.
  The tool is the only executable.
- **Models are data and have no banner.** A catalogue's optional component had to have a reviewed banner; a model
  prints nothing, so `ManagedComponent::is_model` exempts the three model components (the Whisper model among them)
  from the rule, and only the tool has one.
- **The smoke runs the tool.** sherpa-onnx's tool prints its usage on standard error, so it has no version line to
  read. Its banner check is a run: the tool hears a three-second 16 kHz tone in the smoke directory with both staged
  models, through the same closed argument list as a real run (`SherpaOnnxDiarizer::argv`), and must exit
  successfully and print `OfflineSpeakerDiarizationConfig(` first, which proves the tool starts, finds its library and
  parses both model paths. The tone is removed afterwards and the smoke directory must end empty. When a component
  is staged without the others (a later re-pin of one), the others come from the selected installation
  (`SmokeCompanions`), and without them the smoke refuses.
- **Use.** `transcript speakers` takes each piece from its flag when given (`--diarizer`, `--segmentation-model`,
  `--embedding-model`), otherwise from the managed install (verified and held like every managed tool, the tool's
  executable retaining all three versions), and for the tool, finally, from the filtered `PATH`; the models are never
  looked up there. A caller may mix: its own model with the managed tool.
- **Three catalogue revisions.** Ubuntu `…-2026-11-21-r8`, Windows `windows-x86_64-2026-11-21-r6` and macOS
  `macos-arm64-2026-11-21-r3`; no core entry changed.
- **The notice.** `TitaNet`'s licences require attribution (decision 2 of ADR 0031). The plan's `speakers` entry
  carries that notice as its `terms_notice`, for an agent to relay before the models are fetched; the summary
  every offer shows (the setup door's included) names each licence and the attribution; and each artifact names its
  licence and the page of its licence text. No licence **file** is installed beside the
  tool or the models: the archives hold none, the group has no VSift release of its own to carry them, and the
  store installs only the bytes of a pinned artifact ([L-226](../planning/known-limits.md#l-226)).
- **Windows needs no Visual C++ runtime for this group.** The evaluation read the imports of the installed tool and
  library on a hosted Windows runner: the tool imports `onnxruntime.dll` and `KERNEL32.dll`; sherpa-onnx's bundled
  `onnxruntime.dll` imports `KERNEL32`, `ADVAPI32`, the `api-ms-win-core-path` set, `dbghelp`, `SETUPAPI` and `dxgi`, and
  the archive is the `MT` build (static runtime). No Visual C++ import appears, unlike Microsoft's `onnxruntime.dll`
  (L-225), so the door's advice after a failed smoke is not extended to this group. The `managed-install-speakers-windows`
  job reads the imports of the installed copies again and records the verdict in its summary.
- **Proof (section F):** `P13 managed smoke` with the group on all three systems: the archive's bounds re-read, a
  real install, `setup check`, then `vsift transcript speakers` on F01's spoken sentence (opened with a supplied
  transcript, so its revision is sealed) with an empty `PATH`, where the record must name the pinned tool and both
  pinned models. The coordinator dispatches the runs; they are recorded on the pull request and in the register's
  evidence, not here.
- **Left for later:** the licence files (L-226), a person running the group on a Windows PC and a Mac (L-215), and
  the archives' provenance gap (L-217).

## Implementation note, 2026-11-30 (W10: the macOS FFmpeg moves to `n9.1-7` for `0.3.0-rc.4`)

The scan reading of 2026-11-29 found four High FFmpeg records unfixed in the `n9.0.2-39` build every system ships
(CVE-2026-125262, -125241, -125210 and -125211; register entry L-261 on `release/0.3.x`; [#645](https://github.com/smormah/vsift/issues/645) stays open). The maintainer
decided on 2026-11-29 to fix them in `0.3.0` itself, through a fourth candidate, `0.3.0-rc.4`, that re-pins FFmpeg on
every system. BtbN no longer builds the 9.0 line, so the re-pin moves to its 9.1 month-end build
`autobuild-2026-11-30-12-45`, FFmpeg `n9.1-7-gb19b76de55`. The macOS engine follows before its tag: `ffmpeg-macos` is built
from `b19b76de5528db185d0887a931957afbb16d3194` (on `release/9.1`, seven commits after `n9.1`; read with `gh api` on
2026-11-30), its engine version is `9.1.0.7-r1` (tag `ffmpeg-macos-v9.1.0.7-r1`), and its reviewed banner is
`n9.1-7-gb19b76de55-vsift-r1`. The version follows the rule the planner set on 2026-11-29, which `docs/operations/engines.md` now states:
the description `n<major>.<minor>[.<patch>]-<count>`, where an absent patch is 0.

- **The build script writes `FF_VERSION`.** FFmpeg renamed its version file in commit `72e5fc4b801f` (2026-09-04, on `master`
  before 9.1 branched): `ffbuild/version.sh` reads `FF_VERSION`, no longer `VERSION`. `tools/engines/build-ffmpeg-macos.sh` wrote
  `VERSION`, which 9.1 ignores, and the banner would then be the bare release number (`9.1-vsift-r1`, from the tree's `RELEASE`
  file), so the script's own banner check would refuse the build. It now writes `FF_VERSION`. The upstream tree has no such file,
  and the published corresponding source is still the upstream commit's tree, untouched.
- **The configuration is unchanged.** Every flag the script passes is still in 9.1's `configure`, and `zlib`, `videotoolbox` and
  `audiotoolbox` are still in its lists (read from the source at the new commit). 9.1 adds `libcurl` to the libraries `configure`
  detects by itself, and `--disable-autodetect` already leaves it out. So the macOS build links no LCEVC, ARIB, curl or dav1d library,
  as before. The Engines dry run on the pull request builds it twice on `macos-15`, compares the bytes and checks the banner and the
  linkage.
- **The published `ffmpeg-macos-v9.0.2.39-r1` stays published.** The catalogues of `0.3.0-rc.3` and earlier pin it. The macOS
  catalogue moves to the new engine with the Ubuntu and Windows re-pin, in `0.3.0-rc.4` on `release/0.3.x`, and comes to `main` in its
  forward-port. Nothing else in decision D1 changes: the licence and the corresponding-source duty stand.
- **Published and pinned (2026-11-30).** `ffmpeg-macos-v9.1.0.7-r1` was published at 18:09 UTC by run 46451118610, from `main` at
  `6c807196` (#648), after the maintainer's approval; it is not marked latest. The macOS catalogue of `0.3.0-rc.4` (`macos-arm64-2026-11-30-r4`)
  pins it from the release's `.inventory.json` and `SHA256SUMS`, read with `gh`: 20,911,953 bytes, SHA-256
  `a6ddd2ab3040a7d58400221ba2704c935c81e1cb7d33bd60b2618516e967db49`, six entries, and the archive limits of its own inventory, as
  for every engine. It lists `n9.0.2-39-g7adfbe40dc-vsift-r1-macos-arm64` as superseded for security fixes.
  `main` takes the same pin in its forward-port (#649's counterpart).

## Implementation note, 2026-12-03 (Q2: the `speech_small` group)

The fourth optional group, `speech_small`, offers a larger reviewed speech model on all three systems ([ADR 0017](0017-local-asr-through-whisper-cpp.md),
note of 2026-12-03, which has the pins, the measurement and the rule for which model a transcription uses). It changes the
contract only by values decision G already lets grow.

- **One component, one raw file.** `whisper_model_small` is the reviewed `small` model (`ggml-small.bin`, 487,601,967 bytes; the
  maintainer's choice of 2026-12-03 on ADR 0017's measurement, over `small_q5_1`) from the Hugging Face repository and revision the `base_q5_1` pin already uses, anchored by Hugging Face's LFS SHA-256 and
  read as metadata, not downloaded to a development machine. Its version key is `whisper-small-multilingual-5359861`, its
  route is a reviewed Hugging Face route like the core model's, and it is the same file on every target. The catalogue names the
  profile in one constant (`SPEECH_SMALL_PROFILE`), but switching it from `small_q5_1` to `small` changed more than that: the
  route in `REVIEWED_ROUTES`, the offer's words (no longer "5-bit quantized"; the size and the memory), the version key, and
  the tests, examples and snapshots that pin them. The catalogue revisions, not yet released, stayed.
- **A group, not a choice of core model.** A plan's core stays exactly as before (the `base` model, its version key and the digest
  of a plan that includes nothing), so `setup check`'s `managed_updates` and every `current` comparison are unchanged; the larger
  model sits beside `base`, which stays as the fallback. The cost is the 148 MB `base` download as well, on a machine that wants
  only the larger model. If the maintainer makes a `small` profile the default (ADR 0017's note, decision 4), the core model is
  re-pinned instead and the group is withdrawn.
- **Which model runs.** The managed tier prefers the group's model to the core model when it is installed and verifies (the
  engine's `ManagedLookup::model`, one place for transcription, `setup check`, `watch` and the install smoke's companions); a model
  registered with `setup configure-model` still comes first. `the_small_group_model_is_preferred_and_a_changed_one_is_passed_over`
  holds the order and that a changed version is passed over for `base`.
- **The smoke.** The group installs as its own part after the core; its staged model is smoked like the core model, by the
  selected whisper.cpp on the reviewed tone (`managed_smoke.rs` takes the group's model when the part stages no core model).
- **Revisions:** Ubuntu 24.04 x86-64 `ubuntu-24.04-x86_64-2026-12-03-r10`, Windows x86-64 `windows-x86_64-2026-12-03-r8`, macOS arm64
  `macos-arm64-2026-12-03-r5`; no core entry changed.
- **Names:** `--include speech_small` on `setup plan`, the component `whisper_model_small` in `setup install`, `setup list`,
  `setup remove` and `setup rollback`, and at the setup door (ADR 0036) the extra `larger-speech-model`, part `larger_speech_model`, shown
  as "Larger speech model" (`small model`, "a larger, slower speech model (optional)"); the planner ruled on 2026-12-03 that the name claims no accuracy before the measurement does. All additive (decision G).

## Implementation note, 2026-12-24 (the OCR runner `0.2.0`, story Q22)

The `ocr` group is the first optional group whose pin moves. `ocr-runner-v0.2.0-r1` was published on 24 December 2026 from `26877440`
(publish run 51518608455, built twice and compared, attested, approved by the maintainer, not marked latest). The file sizes and SHA-256s come from
that run's log, the two VSift licences' from the tagged commit, and the archives' from the release; the archive and inventory SHA-256s agree in
the log, the release and its `SHA256SUMS`. No archive was downloaded to a development machine. The library, the models and the licences are the bytes `0.1.0-r1`
carried; only the runner changed.

- **Revisions:** Ubuntu 24.04 x86-64 `ubuntu-24.04-x86_64-2026-12-24-r11`, Windows x86-64 `windows-x86_64-2026-12-24-r9`, macOS arm64
  `macos-arm64-2026-12-24-r6`; no core entry changed. The archives are 23.3, 18.5 and 24.7 MB.
- **The smoke** expects protocol 2 and runner `0.2.0` in `describe`.
- **An installed `0.1.0` is listed as superseded, for `maintenance`,** on every target, so `setup check` reports it. `0.2.0` fixes no
  security defect.
- **The step for an optional component names it.** A plan holds an optional component only when it is included, so the old sentence ("review setup
  plan") would have led to a plan without the runner. `next_step` now says `review setup plan --include ocr` (`the_step_for_an_optional_component_includes_it_in_the_plan`);
  the core components' sentence is unchanged. The setup door does not offer the update: it treats an installed extra as done, as before.

## Implementation note, 2026-12-31 (W11: the macOS FFmpeg moves to `n9.1-70` for `0.5.0`)

The build that `0.3.0` to `0.5.0-rc.1` install lacks six memory-safety fixes, two of them in the HEVC decoder
([L-321](../planning/known-limits.md#l-321); [#773](https://github.com/smormah/vsift/issues/773) stays open). `0.5.0` therefore pins
BtbN's month-end build `autobuild-2026-12-31-12-43`, FFmpeg `n9.1-70-g8012bd6348`, on Ubuntu and Windows, and the macOS engine is
built from the same commit first: `8012bd6348d71fba31006a7eb94d8d9c3b877be2`, on `release/9.1`, 70 commits after `n9.1` and 63 after the
earlier pin. Its engine version is `9.1.0.70-r1` (tag `ffmpeg-macos-v9.1.0.70-r1`) and its reviewed banner is
`n9.1-70-g8012bd6348-vsift-r1`. All of this was read with `gh api` on 2026-12-31.

- **All six fixes are in the commit's history:** `d51bb70aedfb`, `3019bc879a10`, `02922d76b01c`, `328ab735f6fb`, `afb597dac2b9` and
  `05bd2918026c` (GitHub's comparison of each with the new commit: ahead, never behind).
- **Only the commit moves.** The build script and its configuration are unchanged, so the macOS build still links the system's
  zlib, VideoToolbox and AudioToolbox and no other library, and it still has no software AV1 decoder ([L-216](../planning/known-limits.md#l-216)).
- **Published engines stay.** `ffmpeg-macos-v9.1.0.7-r1` is pinned by the catalogues of `0.3.0-rc.4` to `0.5.0-rc.1`. The macOS
  catalogue moves to the new engine with the Ubuntu and Windows pins, in the next pull request.
- **Published and pinned (2027-01-01).** `ffmpeg-macos-v9.1.0.70-r1` was published at 13:23 UTC by run 53055945760, from `main` at
  `b57e9fcf` (#800), after the maintainer's approval; it is not marked latest. The macOS catalogue (`macos-arm64-2027-01-01-r8`) pins it
  from the release's `.inventory.json`, read with `gh`, and the archive's size and SHA-256 there equal
  GitHub's own figures for the file: 20,916,701 bytes, SHA-256
  `7458de971efae6b4cbeef12876b45723bcf36e9cfc70908d4921c0abefef61f8`, six entries, and the archive limits of its own
  inventory, as for every engine. It lists `n9.1-7-gb19b76de55-vsift-r1-macos-arm64` as superseded for security fixes.

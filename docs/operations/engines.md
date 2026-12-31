# Engine releases

VSift builds a few engines itself, where no publisher offers a build the managed installer can use
([ADR 0032](../decisions/0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md) sections D
and E). Each is built from a pinned upstream commit by the `Engines` workflow (`.github/workflows/engines.yml`),
published on this repository's releases under an engine tag, and then pinned by the managed catalogue by size and
SHA-256 like any publisher's file. An engine release is not a VSift release: VSift's own releases keep their
`v<version>` tags and are the only ones ever marked latest.

| Engine | Why VSift builds it | Upstream | Licence | Runner |
| --- | --- | --- | --- | --- |
| `whisper-cli-macos` | whisper.cpp publishes no macOS command-line build | ggml-org/whisper.cpp v1.9.5 (`d1be6fde11ac`) | MIT | `macos-15` |
| `whisper-cli-windows` | upstream's Windows build needs the Microsoft C runtime and OpenMP (hosted inventory, run 39604340709) | the same commit | MIT | `windows-2025` |
| `ffmpeg-macos` | no publisher offers an LGPL static macOS build of the pinned version (the maintainer's decision D1) | FFmpeg `8012bd6348d7` (`n9.1-70-g8012bd6348`, the commit of BtbN's 2026-12-31 month-end build, which Ubuntu and Windows are to pin for `0.5.0`; `ffmpeg-macos-v9.1.0.7-r1`, from `n9.1-7`, and `ffmpeg-macos-v9.0.2.39-r1`, from `n9.0.2-39`, stay published) | LGPL 2.1 or later | `macos-15` |
| `ocr-runner` | VSift's own runner (ADR 0030), with ONNX Runtime 1.31.0's library and the two PP-OCRv5 models beside it, which ModelScope alone publishes | this repository's `crates/vsift-ocr-runner` at the tagged commit; Microsoft's `Microsoft.ML.OnnxRuntime` 1.31.0 NuGet package at nuget.org (the GitHub release archives went away on 2026-11-18, [L-254](../planning/known-limits.md#l-254)) and RapidOCR's ModelScope list v3.10.0, each by pinned size and SHA-256 (`tools/p16_ocr_runner.py stage`) | MIT or Apache-2.0 (runner), MIT (runtime), Apache-2.0 (models) | `ubuntu-22.04`, `windows-2025`, `macos-15` |

An engine with several targets (the OCR runner) builds one leg per target; the plan merges the legs into one
release.

## What a build does

`tools/engines/build-engine.sh <engine>`, on a GitHub-hosted runner only:

1. reads `tools/engines/recipes/<engine>.env` (the engine's version `<upstream>-r<n>`, the upstream repository,
   commit and tag, and the licence). For FFmpeg, `<upstream>` is the four numbers of its git description
   `n<major>.<minor>[.<patch>]-<count>`, written `<major>.<minor>.<patch>.<count>`, where an absent patch is 0: `n9.0.2-39-g7adfbe40dc`
   is `9.0.2.39` and `n9.1-70-g8012bd6348` is `9.1.0.70`, so their first builds are `9.0.2.39-r1` and `9.1.0.70-r1`;
2. fetches exactly that upstream commit and refuses any other; when the recipe names a tag, the tag must name the
   same commit upstream;
3. builds twice with `tools/engines/build-<engine>.sh` and compares the two builds file by file, byte for byte;
4. packages the first deterministically (`tools/engines/package_engine.py`: one root folder, path order, owner 0,
   the upstream commit's time, mode 0755 or 0644, gzip without a name) and checks that a second package of the
   second build is the same bytes;
5. writes `dist/`: `<engine>-<version>.tar.gz`, its `.inventory.json` (its size and SHA-256, entry count,
   expanded bytes, tar stream size and every file's size and SHA-256: what the catalogue pins), its
   `.build-info.json` (upstream commit, recipe digest, runner image) and, for an LGPL engine, the corresponding
   source `<engine>-<version>-source.tar.gz` (the upstream commit's tree, untouched), with `SHA256SUMS`.

Each build script checks what it made: the executables link nothing but the system's libraries; FFmpeg reports the
reviewed version banner (`n9.1-70-g8012bd6348-vsift-r<n>`, the recipe's description; the script writes it as FFmpeg's
`FF_VERSION` file, which 9.1 reads in place of `VERSION`) and was configured without `--enable-gpl`,
`--enable-version3` or `--enable-nonfree`.

## Cutting an engine release

1. **Change the recipe** (a new upstream commit, or the same one with a new revision `-r<n>`) by pull request. The
   pull request runs the `Engines` workflow as a dry run of every engine: each builds twice, is compared and is
   packaged, and nothing is published. Merge it to `main`.
2. **The maintainer creates the tag** `<engine>-v<version>` (for example `whisper-cli-macos-v1.9.5-r1`) on that
   commit of `main`. An engine release is made once: a tag that has a release already is refused, so a change is a
   new revision.
3. **Dispatch a dry run on the tag:** `gh workflow run engines.yml --repo smormah/vsift --ref <tag> -f
   engine=<engine>`. Read the plan in the run's summary (the files and their digests).
4. **Dispatch the publish:** the same with `-f dry_run=false`. The guard refuses it unless the ref is the engine's
   tag (never a `v*` tag), the tag still names the run's commit, the commit is on `main` and the tag has no
   release **and no draft release**. A failed publish can leave a draft (GitHub answers 404 to a lookup of a
   draft's tag, so the guard lists the releases too): the guard then refuses with a message saying a draft exists,
   and the maintainer deletes the draft by hand before dispatching again; the workflow never deletes anything. After
   the build, the plan (one build for each target the recipe's `TARGETS` names, and no other) and the guard,
   `attest` attests every file with build provenance, and `publish` waits for the maintainer's approval of the
   `release` environment. It then checks the tag and the drafts once more, creates the release as a draft on the
   tag with exactly the planned files, publishes it with `--latest=false`, and reads the assets back by digest.
   Publishes of different engines queue in their own groups (`engines-publish-<tag>`), so a queued publish of one
   engine never replaces another's, and none is ever cancelled.
   **What a rejected approval leaves:** `attest` runs before the approval, so a publish the maintainer rejects
   leaves a signed provenance statement for files that were never released. It says what was built, not that it was
   released; the release itself is the only claim of publication, and only the engine's release assets are pinned
   by the catalogue ([ADR 0032](../decisions/0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md),
   note of 2026-10-22). Putting `attest` inside the environment would mean two approvals for each publish.
5. **Pin it in the catalogue** by pull request: the asset's URL
   (`https://github.com/smormah/vsift/releases/download/<tag>/<engine>-<version>.tar.gz`), size and SHA-256, and
   the selected files from the published `.inventory.json`, then the hosted managed smoke on the engine's system.

Anyone can check a file: `gh attestation verify <file> --repo smormah/vsift`.

## Maintainer-only settings

- **A tag ruleset for the engine tags** (`whisper-cli-macos-v*`, `whisper-cli-windows-v*`, `ffmpeg-macos-v*`, and
  each new engine's pattern) restricting creation, update and deletion to the maintainer, as the `v*` tags are.
- **The `release` environment's allowed deployment refs** must include the engine tag patterns, beside `v*`; its
  required reviewer stays the maintainer.

## The rules the workflow is held to

The governance workflow lint's rule 10 (`tools/vsift-governance/src/workflows/engines.rs` and its `guard`
module), with a test that refuses a broken copy of the real workflow for each rule (55 copies): triggers only
`pull_request` and `workflow_dispatch` with `engine` and `dry_run` (default `true`); the guard first, never skipped,
**and each of its checks held line by line** (the ref is the engine's tag and never a `v*` tag, the tag still names
the run's commit, the commit is on `main`, no release and no draft of the tag, all before the line that sets
`mode=publish`; the accepted engines are exactly the dispatch input's options; `publish` repeats the ref, tag and
draft checks, and `ENGINE_TAG` is always the guard's output, never `github.ref_name`); `attest` and `publish` only
under every publish condition; write scopes only in `attest` (`id-token`, `attestations`) and `publish`
(`contents`); `publish` alone in the `release` environment, in a per-tag group and never cancelled; `gh release`
(also after global flags such as `-R`) only to create a draft with `--verify-tag`, `--draft` and `--latest=false`,
publish it with `--draft=false --latest=false` and view it; no upload, `--clobber`, deletion, tag or push; `gh api`
only reads (no `-X`, `-f`, `-F`, `--method`, `--field` or `--input`, with or without a space); the plan compares its
sums files with the recipe's targets and the build matrix has one leg for each target a recipe names; the
privileged jobs download only this run's engine artifact and compare it with the plan's sums; `secrets` is named
nowhere (not `secrets.X`, `secrets['X']`, `toJSON(secrets)` or `secrets: inherit`). Rule 9 keeps every job on
GitHub-hosted runners.

# ADR 0023: R0 distribution, managed installation and handoff check

- Status: **Accepted** (2026-10-01, with P13's completion: the maintainer's merge of the PR
  12 change is the acceptance, as ADR 0021 and ADR 0022 were accepted at their packets'
  completion; see the [completion note](#completion-note-2026-10-01-p13-pr-12-the-first-publish)
  at the end). Proposed 2026-09-30: the maintainer started P13 on 2026-09-30 and accepted
  every recommendation of the P13 plan (decisions A-H below). Pull requests 0-11 and the
  release-prep change implemented them (notes below); the 0.1.0 pre-release was published
  and verified on 2026-10-01. The qualification record is
  [p13-distribution.md](../planning/p13-distribution.md).
- Date: 2026-09-30 (accepted 2026-10-01)
- Tracking: [P13 / issue #16](https://github.com/smormah/vsift/issues/16);
  [#213](https://github.com/smormah/vsift/issues/213) (`handoff check`)
- Refines: [ADR 0001](0001-rust-native-cli.md) (native binaries and npm),
  [ADR 0007](0007-managed-runtime-provisioning.md) (managed provisioning),
  [ADR 0008](0008-cli-and-json-contract.md) (namespace, human output, v1 contract),
  [ADR 0009](0009-package-identity-and-distribution.md) (names and publication),
  [ADR 0014](0014-progressive-dependency-setup.md) (setup journey) and
  [ADR 0022](0022-agent-skill-and-named-client-qualification.md) (the skill and its
  handoff)
- Applies to: P13; R-03, R-13, R-14; D-02..D-08, R-SEC01, R-SEC02, SEC-T02;
  SEC-12..SEC-15, SEC-22, SEC-23

## Context

P00-P12 are complete. VSift can be built only from source with Rust (L-036), managed
dependency installation has been parked since 2026-09-23 (L-037, ADR 0015), most
commands print indented JSON where ADR 0008 promises readable terminal text (L-017,
L-073), a command line that fails to parse gets no remediation (L-071), and P12's
compact-tier trials failed mostly on the handoff's format rather than its content
(#213, L-085). P13 owns all of this. It is the last packet before release
qualification (P14), so it also decides what is published, where, under which names
and with which trust signals.

What the code has today (checked on `main` at `c644645`):

- **Managed install primitives, no transaction.** `ManagedArtifactStore` (in
  `crates/vsift-infrastructure/src/managed_artifact_store.rs`) has the private marked
  root, the root-wide install guard, exact-byte import (also from an offline byte
  source), payload and runtime staging, `publish_and_select`, rollback selection and
  fenced removal. `managed_catalogue.rs` holds the one accepted catalogue revision,
  Ubuntu 24.04 x86-64, with its digest-bound compatibility policy. There is no smoke
  executor, no transaction composing download, stage, smoke and publish, no managed
  tier in provider lookup and no version cleanup.
- **Reserved commands.** `setup install` revalidates a saved plan and its digest,
  then answers `COMMAND_NOT_IMPLEMENTED` (`crates/vsift-cli/src/lib.rs`); `setup
  repair/list/remove/rollback` answer it at once.
- **Contract values.** The setup-check `lookup` enum is `explicit_path`,
  `configured_user_path` and `filtered_path`; the setup-check remediation's
  `managed_install` is the constant `unavailable_unqualified`; the setup-plan
  availability for the accepted target is `catalogue_accepted_install_pending`.
- **Handoff checks live in the grader.** `tools/vsift-agent-trials/src/handoff.rs`
  extracts and checks a handoff against `skills/vsift/handoff.schema.json`.
  `jsonschema` is a development dependency of every crate and a production one only
  of the trial harness.
- **Release plumbing.** Every workflow already pins its actions by commit SHA and
  declares `permissions`; nothing requests `id-token`. `vsift --version` prints the
  crate version only. The HTTPS transport uses `reqwest` with native TLS, so a Linux
  build links the system OpenSSL.

## Decision

### A. Names

The npm launcher is the unscoped `vsift` package. The per-platform packages live in
one npm scope owned by an organisation the maintainer creates: `@<scope>/win32-x64`,
`@<scope>/darwin-arm64` and `@<scope>/linux-x64` (written `@<scope>/…` in this ADR).
The executable stays `vsift` (ADR 0001, ADR 0009).

*Amendment, 2026-09-30 (maintainer, later the same day): the launcher package is
`vsift-cli`.* npm refused the unscoped `vsift` at publish ("Package name too similar to
existing packages sift, tsify", E403 on the maintainer's placeholder). The maintainer holds
`vsift-cli` with a placeholder `0.0.0` published on 2026-09-30. The installed command stays
`vsift` (the package's `bin` key), and the platform packages stay in the `@vsift` scope. Read
"the unscoped `vsift` package" and "the `vsift` package" in this ADR as `vsift-cli`; the
reasons and the lesson (a not-found lookup is not availability) are in the ADR 0009 note of
the same date. This supersedes the unscoped launcher name of this decision.

*Amendment, 2026-09-30 (maintainer): the scope is `@vsift`.* The maintainer owns the
npm organisation `vsift`, so the packages are `@vsift/win32-x64`, `@vsift/darwin-arm64`
and `@vsift/linux-x64`. Read `@<scope>/…` elsewhere in this ADR as `@vsift/…`. A brief
same-day choice of `@shongo` (#235) is withdrawn. The reasons are in the ADR 0009 note of
the same date.

*Correction, 2026-09-30 (maintainer), itself corrected by the amendment above (the
maintainer's first submission had created `vsift`; the message came from a repeated
submission):* the plan named the scope `@vsift` with an
organisation `vsift`, but npm refused that organisation name ("not available"): npm
organisation names share the user-name namespace, which an anonymous `npm view` of
package names cannot see. The candidates, in the maintainer's order of preference, are
`@vsift-cli` (packages `@vsift-cli/win32-x64`, `@vsift-cli/darwin-arm64`,
`@vsift-cli/linux-x64`), then `@vsifthq`, then `@vsiftdev`. The chosen scope is
recorded in an ADR 0009 note, which forbids a silent rename, and then here.

*Why:* the unscoped name is what people type; a scope keeps the platform packages
under one owner and makes a look-alike package visibly foreign. An anonymous
`npm view` (empty user and global configuration, no credentials) returned not-found
for `vsift` on 2026-09-30, rechecked by the maintainer the same day; that is an
observation, not a reservation (ADR 0009).

### B. What is published, and when

Nothing is published during P13's pull requests. At P13 completion, with the
maintainer's approval, one quiet 0.x pre-release is published to npm under the
dist-tag `next`, with its native archives on GitHub Releases. A stable release waits
for P14. No crate is published to crates.io in R0.

*Why:* a name is held only once the release publishes to it (ADR 0009), and the
pre-release proves the real publishing path before P14 depends on it; `next` keeps it
out of a plain `npm install vsift`.

*Amendment, 2026-09-30 (maintainer):* one exception. The maintainer personally publishes a
placeholder `vsift@0.0.0` (README and `package.json` only; no code, binaries or install
scripts) to hold the unscoped name during P13. This supersedes ADR 0009's no-placeholder
rule; the reasons are in ADR 0009's note of the same date. Nothing else is published
before completion. crates.io needs every workspace crate published
and an MSRV and semver policy (ADR 0016 decision 3), none of which R0 needs.

*Note, 2026-09-30 (maintainer), with the amendment of decision A:* npm refused the `vsift`
placeholder, which was never published. The placeholder exception applies to `vsift-cli`:
the maintainer published `vsift-cli@0.0.0` (README and `package.json` only), which stays the
`latest` dist-tag until a stable release, while the 0.x pre-release goes under `next` and is
installed as `vsift-cli@next`. Nothing else is published before P13 completes.
### C. Trust signals

Release artifacts carry Sigstore build-provenance attestations
(`actions/attest-build-provenance`) and npm provenance only. There is no Authenticode
signing and no Apple notarization in R0. `docs/operations/install.md` documents what
Windows SmartScreen and macOS Gatekeeper do with an unsigned binary downloaded
directly, and how to verify an archive against `SHA256SUMS` and its attestation.

*Why:* both signals are free, tied to the protected workflow and verifiable by
anyone (`gh attestation verify`, `npm audit signatures`). Code-signing certificates
and an Apple developer account are recurring costs and key-custody work that R0 does
not need; installing through npm avoids the browser quarantine that triggers
Gatekeeper. The threat model's rule stands: no claim of publisher trust for unsigned
artifacts.

### D. Platforms

The R0 targets are Windows 11 x64, macOS 15 arm64 and Ubuntu 24.04 x64 (ADR 0005's
desktop and worker targets). Windows is built with the MSVC toolchain and a static C
runtime; macOS on a macOS 15 arm64 runner; Linux as x64 glibc on Ubuntu 22.04, so the
binary also runs on newer glibc.

*Why:* these are the only targets with qualification evidence. Building Linux on the
older runner widens compatibility at no cost; a musl build is not needed for R0.

### E. Managed installation on Ubuntu 24.04 x64 only

Managed installation is qualified on Ubuntu 24.04 x86-64 only, the target of the one
accepted catalogue. Windows and macOS keep the typed manual and bring-your-own
guidance they have today (`unavailable_target`).

*Why:* ADR 0014 requires one qualified managed target and a manual path everywhere
else. The Windows FFmpeg candidate is a rotating daily build with unreconciled
notices (L-037), and there is no reviewed macOS candidate.

### F. Order of work

The P12 debt comes first, as separate pull requests on their own branch (#218-#221,
#224, L-085), because it touches the skill, the guard and the grader that `handoff
check` also changes. The compact tier is re-run once (#222) after `handoff check`
lands, so one run measures both.

### G. How a draft reaches `handoff check`

The command reads the draft from standard input, or from `--file <path>`. The skill
teaches exactly two literal forms: a quoted heredoc on POSIX shells
(`vsift handoff check --json <<'EOF'` ... `EOF`) and a single-quoted here-string piped
into it on PowerShell (`@'` ... `'@ | vsift handoff check --json`). This is the one
exception to the skill's rule that no command is piped or redirected.

*Why:* agents often may not write files, a draft does not fit safely in an argument,
and a quoted heredoc or single-quoted here-string passes the text without expansion.
Two fixed forms keep the exception small enough for the skill's guard and the grader
to recognise exactly.

### H. Technical defaults

1. **The validator answers, it does not fail.** `handoff check` exits 0 for any draft
   it could read, with `data.valid`; each problem carries a JSON pointer, a rule
   identifier and the allowed values where the rule has them, and never repeats text
   from the draft.
2. **Human output is the default.** Without `--json` or `--events`, every command
   prints readable terminal text. There is no TTY detection (output does not change
   when piped) and no colour in R0.
3. **`DOWNLOAD_FAILED`.** A new failure code for a managed download that fails, with a
   typed reason: `tls`, `redirect_policy`, `http_status`, `proxy_auth`, `offline` or
   `size`. It is in exit class 7.
4. **Pre-release in-place contract edits.** Before the first publication, a v1 value
   that has never shipped may be renamed or extended in place rather than versioned;
   each edit is listed below and in an ADR 0008 note.
5. **The launcher checks the binary digest** against `platform-digests.json` only if
   that adds less than 50 ms to a run; it always checks the version.
6. **Runtimes:** Node.js 22 or later and Bun 1.2 or later.
7. **The skill ships inside the npm package** and in every archive, byte-identical to
   `skills/vsift/`.
8. **R-13 joins P13** in the ledger and traceability, because `handoff check` serves
   the agent skill and handoff requirement.
9. **Power-loss qualification** of the managed store reuses the P10 crash campaign on
   a disposable VM. It claims fail-closed detection plus repair, not that every
   transaction survives power loss.
10. **No named-agent re-run from a clean install in P13.** That run is P14's release
    checkpoint.

## What P13 delivers

### 1. Native artifacts and the release pipeline

- `.github/workflows/release.yml` builds the three targets of decision D and packages
  each as an archive with the licences, `THIRD-PARTY-NOTICES` (from `cargo-about`),
  a CycloneDX SBOM for that target, and the skill. `SHA256SUMS` covers every archive.
- A reproducibility check builds each target twice on the same runner and compares
  the bytes. `vsift --version` gains the source commit as a suffix.
- An attest job creates Sigstore build-provenance attestations. A publish job runs in
  the protected GitHub environment `release`, whose reviewer is the maintainer, and
  publishes to npm through trusted publishing (OIDC). The workflow defaults to
  `dry_run`, which builds and checks everything but writes nothing outside the run:
  no attestation, release or package.
- **Governance workflow lint (R-SEC01):** the governance checker fails a workflow that
  uses an action not pinned to a full commit SHA, uses `pull_request_target`, lacks
  minimal `permissions`, or grants `id-token: write` outside the attest and publish
  jobs.

### 2. The npm launcher

- The `vsift` package is a plain CommonJS launcher, `bin/vsift.cjs`, using only `node:`
  built-ins that Node.js and Bun share. No package has an install script.
- The platform packages declare `os` and `cpu` and are the launcher's exact-version
  `optionalDependencies`. The launcher finds the matching one, checks its version and
  (decision H5) its digest, and runs the binary with an explicit executable and
  argument list, never a shell. It forwards signals and propagates the exit status. A
  missing, mismatched or unsupported platform gives a readable message naming the
  expected package and the supported targets.
- Qualification runs on a local Verdaccio registry with npm, pnpm, Yarn and Bun, both
  global and one-shot (`npx`, `pnpm dlx`, `yarn dlx`, `bunx`), with scripts disabled and
  with optional dependencies omitted, on every target.

### 3. Managed installation (Ubuntu 24.04 x64)

In the order recorded when P06 was parked (ADR 0015; the
[2026-09-09 to 23 delivery log](../history/2026-09-09-to-23-delivery-log.md)):

1. a production smoke executor on the existing `ProcessSupervisor`, enforcing the
   catalogue's digest-bound stream, generated-file and deadline limits;
2. proven failure cleanup before any activation;
3. a guarded per-component transaction: download from the publisher (or import with
   `--artifact-dir`), stage, smoke, then `publish_and_select`;
4. the managed tier in provider lookup, so precedence is per-call explicit path,
   configured path, managed version, then filtered `PATH` (ADR 0007's order);
5. `setup install`, `setup list`, `setup rollback`, `setup remove` and `setup repair`.
   `repair` is read-only: it diagnoses and emits a plan, so it adds no second way to
   change the store;
6. bounded cleanup that keeps the current and one previous version, and a sweep of
   stale stages left by an interrupted run;
7. kill and power-loss qualification (decision H9), D-02..D-08 and the P13 stage of
   the E2E spine.

*Implementation note, 2026-09-30 (P13 PR 3, steps 1 and 2):* the smoke executor and
failure cleanup exist as an internal capability; `setup install` still answers
`COMMAND_NOT_IMPLEMENTED` until PR 4, and nothing is published or selected.

- **Application ports** (`vsift-application`, `provisioning.rs`):
  `StagedManagedComponent` (a staged, unactivated component that can only say which
  component it is and be discarded) and `CompatibilitySmoke<C>`. The use case
  `smoke_before_activation` returns `Passed(candidates)`, still unactivated, or
  `Failed { failure, stages }`, having handed every candidate to cleanup: a failed
  smoke cannot say which of several candidates is at fault, and none may be
  published without a pass. A failure is a step (`layout`, `banner`,
  `media_fixture`, `speech_fixture`, `recheck`) and a closed reason
  (`missing_executable`, `wrong_architecture`, `not_executable`, `banner_mismatch`,
  `output_over_bound`, `deadline_exceeded`, `unexpected_extra_file`,
  `changed_content`, `provider_failed`, `fixture_mismatch`, `preparation`,
  `invalid_request`, `cancelled`). A disposal is `Discarded` or `Retained` with
  `ownership_unproved`, `unexpected_content` or `storage_failure`. None of these
  values is public contract yet; PR 4 decides what `setup install` reports.
- **Infrastructure** (`managed_smoke.rs`, `managed_artifact_store.rs`):
  `StagedManagedCandidate` owns one stage with its payload and runtime;
  `ReviewedUbuntuAction::stage_candidate` builds it from the accepted action and
  names its smoke roles (`ffmpeg`, `ffprobe`, `whisper-cli`, the model file).
  `StagedCompatibilitySmoke` runs, in order: the layout recheck (exact names, bytes,
  modes; each executable reviewed as executable and in the host's native format,
  read from its ELF, PE or Mach-O header); `ffmpeg -version` and `ffprobe -version`
  against the policy's banner prefixes and `whisper-cli --help` for a clean start,
  each through the `ProcessSupervisor` with the policy's stream bound and media
  deadline; the existing `FixtureMediaToolVerifier` within the media deadline; the
  existing `FixtureAsrVerifier` within the inference deadline, with the transcript
  file bounded by the policy (new `WhisperCli::with_output_limits`, which can only
  lower the R0 bounds); then removal of the smoke directory, which must be empty, and
  a second layout recheck, so a provider that wrote into its own installation fails.
  Executables run by explicit path from `runtime.pending`, with their working
  directory in a private `smoke.pending` directory in the same stage; there is no
  shell. A component that needs another uses the staged one, or an already selected
  provider passed as `SmokeCompanions` (not smoked again).
- **Cleanup** removes only positively identified content: it first proves the root
  and stage markers and each held directory's identity (otherwise nothing is touched,
  `ownership_unproved`); then removes only reviewed runtime names, an empty smoke
  directory, the selected payload names, the verified artifact and the stage marker,
  each a single-link regular file or the same held private directory. Anything else
  stops cleanup and is kept (`unexpected_content`).
- **Reading recorded here:** the policy's media deadline bounds the whole media
  fixture check, which is stricter than bounding each of its provider runs; the
  policy's stream bound applies to the banner runs, while the fixture operations keep
  their adapters' fixed bounds (the generated audio is bounded by the policy in the
  media verifier, and the transcript file now by the policy too).

*Implementation note, 2026-09-30 (P13 PR 4, steps 3 and 4):* `setup install` runs the
guarded transaction, and every command resolves tools through the managed tier. `setup
list/rollback/remove/repair`, bounded cleanup and the stale-stage sweep stay PR 6; kill
and power-loss tests PR 7.

- **Order.** `setup install --plan <file> --accept-plan <digest> [--artifact-dir
  <absolute folder>]` reads the strict saved plan, then (engine `install_setup`): refuses
  a relative artifact folder; answers `INVALID_ARGUMENT` with the manual path on a host
  whose target has no qualified catalogue, creating nothing; takes the root's install
  guard, which never waits (a held guard is `BUSY`, `retry_after_ms` 30,000; a root that
  cannot be created or proved private is `STORAGE_IO` with the manual path, D-09 and
  D-10); rebuilds the plan and requires it to equal the saved one and the digest to
  accept it; only then installs.
  **Note of 2026-11-24 (`0.3.0-rc.2`, the P06 journey on `0.3.0-rc.1`):** the acceptance
  now comes before the guard as well as under it. Taking the guard creates the root, its
  marker and its lock file, so with the order above a stale plan or a wrong digest left
  an empty root behind. On macOS and Windows, which have had a catalogue since ADR 0032,
  that root sits in the per-user VSift folder. The order is now: the relative folder; the
  host without a catalogue; the plan rebuilt and accepted (this opens nothing managed and
  writes nothing, as "Decided here: a plan's intent and its observed state" below
  requires), so a refusal creates nothing; the guard (`BUSY`, `STORAGE_IO` as above); the
  plan rebuilt and accepted once more under the guard, because the machine can change
  between the two looks; only then the install. A stale plan is therefore refused as
  stale while another installation holds the guard, not answered `BUSY`.
- **Transaction** (`vsift-application/src/install.rs`, `install_managed_components`, over
  the port `ManagedComponentInstaller`). Components go in plan order: media tools, then
  the whisper.cpp CLI, then the model. A component whose reviewed version is already
  selected is `already_current` and is not fetched. The others are fetched, staged with
  their runtime prepared, smoked with PR 3's `smoke_before_activation`, and published
  and selected one by one (`StagedManagedCandidate::publish_and_select`, which then
  removes the rest of the stage), so each activates atomically on its own. The CLI and
  its model are staged and smoked together when both are pending (neither can be smoked
  without the other: "the model is smoked with whisper"); any other component is smoked
  with the providers selected at that moment as companions, resolved in the lookup
  order below. The first failure stops the transaction; the components after it are
  `failed` with reason `blocked` and were never fetched, and a candidate staged with the
  failed one is discarded. A rerun of the same accepted command continues from the
  first component not yet current.
- **Decided here: a plan's intent and its observed state.** The digest binds the plan's
  intent: target, catalogue, every action's reviewed artifact, each dependency's and the
  model's disposition, and the observations of the tools outside VSift's managed store
  (explicit, configured and `PATH`) that decide which components are needed. Installing
  a managed component changes none of that. Beside it, `setup plan` shows the observed
  state, which is what commands would use now with the managed tier included:
  `readiness`, each dependency's `status`, the model's `status` (`managed_current` once
  the managed model is selected), each action's `state` (`pending` or `current`) and
  `install_needed` (false when every action is current). Acceptance compares the intent
  only (`SetupPlanResponse::require_same_plan`, and `install_setup` rebuilds the intent
  without opening the managed store), so the plan accepted before installing stays
  accepted after a partial or complete install and a rerun continues, while after a
  complete install `setup plan` reports every component current, readiness no longer
  blocked on them and nothing to install. Any change to the intent in the saved file is
  still refused. This replaces the first reading of this PR, a plan that did not see the
  managed tier at all, which was never released.
  **Note of 2026-12-27 (#773 stays open): the intent also holds a managed tool that works beside
  one on `PATH`.** Commands use the managed version ahead of `PATH`, but the plan looked only at
  the tools outside the store. With a working FFmpeg or whisper.cpp on `PATH` it planned nothing
  for that tool, so a newer reviewed version, a security fix included, could not arrive. A core
  tool is now also planned when the managed store selects **any** version of it and at least one
  of its programs has no registered path; a registered path is used ahead of the managed version,
  so an update there would change nothing in use. Only *that* a version is selected counts,
  never which one, and an install of the plan does not change that for the tools it plans, so
  the accepted plan stays accepted after a partial or complete install, as above. It decides the
  actions only: each dependency's disposition still comes from the tools outside the store.
  Reading it opens no version, hashes nothing and creates nothing. A store that is absent or
  cannot be read counts as "none selected", so a refused plan still leaves no root behind (the
  note of 2026-11-24). It is read again when the plan is rebuilt under the install guard.
  **The digest changes once for a person who has both a managed tool and one on `PATH`:** a
  plan saved by an earlier VSift is refused as stale there, and a new `setup plan` is needed.
- **Network guard for tests (decided here).** A development build, which every test run
  without `--release` is, resolves no host name for a publisher download: the transfer
  client gets a resolver that refuses every name, so a reviewed publisher route fails
  as `offline` before any connection and nothing is staged. The loopback routes and
  test proxies are `127.0.0.1` literals, which are never resolved, so the D-03 and D-07
  tests are unaffected. The opt-in real-tool checkpoints run `--release`; a developer
  who wants a debug build to download sets `VSIFT_DEV_PUBLISHER_NETWORK=allow`. Release
  builds do not compile the guard. This makes the CI incident of this PR (a non-ignored
  test that accepted a real plan digest and started a real download) impossible
  rather than merely avoided.
- **Transport** (`publisher_artifact_transfer.rs`). One `GET` per attempt with no
  `Range` header; only a complete `200 OK` identity body is accepted, so `206` is
  refused; every byte goes through the exact size and SHA-256 check into a private
  stage that any failure, cancellation included, discards. `DOWNLOAD_FAILED` (exit 7)
  carries one reason: `tls` (a `native_tls::Error` in the error chain), `redirect_policy`
  (outside the reviewed route, another host, userinfo, more than three), `http_status`
  (any status but `200`, a `Content-Range`, a non-identity encoding), `proxy_auth` (a
  `407` response, or hyper-util's private tunnel error, recognised by its text because
  the type is not exported; the D-07 test fails if an update changes it), `offline`
  (connect, DNS, a dropped or stalled body, the transfer deadline) or `size` (a
  declared length or a body that differs from the review). Bytes of the right size and
  the wrong digest are `INTEGRITY_FAILURE`. The client keeps the system proxy settings
  and the neutral user agent `VSift/0.1 managed setup`; no error carries a URL, header or
  credential.
- **Offline import (D-07).** `--artifact-dir` reads, for each action, the file named by
  the last segment of its reviewed URL, as a regular file (no link followed), checks
  its size, then streams it through the same verifier into a fresh stage. The folder is
  the only user input; no URL, checksum or file name is read from the user. A missing
  or non-regular file is `INVALID_ARGUMENT` (`artifact_missing`,
  `artifact_not_regular_file`); a wrong size or digest `INTEGRITY_FAILURE`
  (`size_mismatch`, `digest_mismatch`).
- **What `setup install` reports of the smoke's typed failures (decided here).** A smoke
  that fails is `MISSING_CAPABILITY` (the reviewed tools do not work on this machine),
  except `cancelled` (`CANCELLED`) and `preparation` (`STORAGE_IO`, VSift's own
  directory); the data names the component, `step: smoke`, the smoke's `smoke_check`
  and its reason. A staged artifact whose contents or layout differ from the review, and
  a published version that already names other bytes, are `INTEGRITY_FAILURE`
  (`review_mismatch`); storage is `STORAGE_IO` (`storage`); a cancellation `CANCELLED`.
- **Result.** `data` lists every component with `status` (`activated`,
  `already_current`, `failed`), and for a failure its `step`, `reason`, `failure_code`
  and `smoke_check`, plus what cleanup did with its stage (`discarded`, or `retained`
  with its retention reason). A failed transaction is a failure result whose error is
  the first failure's code and fixed-prose remediation, with the same `data` beside it
  (the envelope's `with_failure_value`), so a caller always sees what is installed.
  `--events jsonl` adds `progress` events: `fetching_artifact` in bytes and
  `installing_components` in components. The command is long-running: Ctrl-C cancels it,
  discards the stage in progress and keeps what is already active.
- **Managed tier in lookup (step 4, ADR 0007's order).** Every command that runs a tool
  resolves it as: a per-call path (only `setup check` takes one), the configured path,
  the managed version `setup install` selected, then the filtered `PATH`; the model:
  configured, then managed. A managed version is opened only when its pointer names the
  manifest's SHA-256 and every file matches the manifest by size and SHA-256 (hashed
  once per open, after the shared use lock is held); one that does not is never run,
  and lookup falls through to `PATH`. Managed tools are thus identified by digest, which
  closes L-006 for them. The executable resolved from a version carries a
  `ManagedRuntimeHold` (the recognizer also its model's), so a job holds the version's
  shared use lock for as long as it holds the tool, and an update never removes a
  version in use. The engine takes the root from `EngineConfig::managed_root`
  (`ManagedRootLocation`, the platform default for the CLI).
- **Development-only test hook.** The transfer and transaction tests drive the real
  transport against local servers through the `install-test-hooks` feature of
  `vsift-infrastructure` (a loopback route on `127.0.0.1`, an explicit test proxy and an
  injected stage-write failure for the disk-full case). Like `fault-injection`, the crate
  refuses to compile it without debug assertions and the governance check refuses it
  anywhere but a development dependency.

### 4. Human-readable output

A renderer per command under `crates/vsift-cli/src/human/`, writing through one
`TerminalText` builder that escapes control characters and hidden characters with
`display_text`'s rule (`vsift_contract::is_hidden_character`, ADR 0008 note of
2026-09-29), so no evidence text reaches a terminal raw. The SEC-T02 suite is re-run
over human output. This closes L-017 and L-073 and the display part of L-016.

*Implementation note, 2026-09-30 (P13 PR 2a):* the builder and the first renderers are
in `crates/vsift-cli/src/human/`. `TerminalText` checks every character it is given:
a control character other than its own line breaks becomes U+FFFD, a hidden character
becomes `<U+XXXX>` (through `vsift_contract::terminal_safe_text`), identifiers are
never cut, a line of untrusted text longer than 4,000 bytes continues on the next
quoted line, and a result over the 1 MiB budget is refused whole. Untrusted text has
one entry, `push_untrusted`, which takes only a `DisplayText`: read from a result's
`display_text` or `display_label`, or rendered with the same rule from text that has no
display field (the parser's explanation, a probed version line). Renderers read a
result through typed views of its published JSON (the contract's data types keep their
fields private), and no view has a field for `text`, `original_text`, a speaker's
`label` or the query's terms, so quoting raw evidence cannot be written by mistake.
`setup check` renders from its typed report. Every failure renders on stderr as its
message and code, each remediation's summary (`Fix:`) and suggested command (`Run:`),
the affected identifiers and the retry hint; in human mode a rejected command line now
also shows PR 1's remediation, after the parser's explanation quoted line by line.
PR 2a covers setup (check, plan, configure, configure-model), `ingest`, the `session`
commands, `transcript get/retranscribe`, `search`, `bundle validate`, every failure and
rejected command lines; `candidates`, the frame commands, `crop`, `audio`, the `job`
commands and the worker hosts keep the indented JSON result until PR 2b, which also
decides the display of `files[].path` (L-016). `cli-v1.md` declares human text unstable
and not for parsing. SEC-T02's human-output rerun for these commands is
`crates/vsift-cli/tests/sec_t02_human_output.rs`, with a property test of the builder
and golden snapshots (for review, not a contract) in
`crates/vsift-cli/tests/human_output/`; L-017 and L-073 stay open for PR 2b's commands.

*Implementation note, 2026-09-30 (P13 PR 2b):* the remaining commands render through
the same builder: `candidates`, `frame get/neighbours/burst`, `crop`, `audio`, `job
status/resume/cancel` and the worker hosts `job run` and `job batch` (modules
`human/evidence.rs` and `human/job.rs`, typed views in `human/view.rs`). Every command
that completes now has a renderer; one without is a defect that fails `INTERNAL`, so
human mode never prints the JSON document. Decisions taken in this PR, for the
maintainer's review:

- **Paths (L-016's display).** The builder gains one entry, `push_path_line`: a
  delivered `files[].path` is written whole on a line of its own (after four spaces)
  under its item and `File (<media type>):` label, never cut, with the same character
  rules as any value; it reports whether the line is the path exactly. A path in the
  extended-length form (`\\?\`) is followed once by a note that some programs refuse
  it, that PowerShell's `Copy-Item -LiteralPath '<path>' <destination>` copies the file
  out, and that a `--session-root` of at most 125 characters gives plain paths. A path
  holding a control or hidden character (the session root is the user's choice), or
  longer than 4,000 bytes (replaced by a statement), is flagged once with `--json`
  named for the exact text. The JSON is unchanged. L-016 keeps only its residual.
- **Worker hosts keep JSON Lines for their stream.** Human mode renders the final
  response only, as it wrote only the final response before: `job run`'s job result
  (steps, typed outputs, uncovered ranges, failures, controls) and `job batch`'s
  summary. A `failed` or `cancelled` request or batch writes that text to stdout and
  its error to stderr in the failure form; exit statuses are unchanged. The
  `progress`, `lifecycle` and `result` events are not rendered: they are a supervisor's
  interface (ADR 0021: sequence numbers, never-dropped lifecycle and result events,
  64 KiB lines), consumed by machines, and a second, unstable human form of the stream
  would be a protocol without a user. `cli-v1.md` says so; L-017 is rewritten as that
  accepted residual (no progress in human mode).
- **SEC-T02 on every human output (closes L-073).** The results PR 2b renders carry no
  evidence text; their one untrusted text is a delivered path. The rerun covers it
  through the binary under a session root holding a right-to-left override and a
  zero-width space, plus off Windows an OSC-8 link, an ANSI colour, a line break and a
  C1 control (`evidence_cli_contract`, which seeds evidence without media tools, for
  `frame get`, `crop` and `audio`, and the Windows extended-length form); in the
  renderers' unit tests for every frame command with hostile, extended and over-long
  paths; in `sec_t02_human_output.rs` for every PR 2b command failing under that root;
  and in `job_run_cli_contract` and `job_batch_cli_contract` for the worker hosts with
  hostile request text. A second builder property test shows a path of any content is
  one safe line. Golden snapshots of every frozen example are in
  `crates/vsift-cli/tests/human_output/`.

### 5. Parse remediation (L-071)

A command line that fails to parse gets a typed remediation (what kind of mistake,
and which defined argument when the parser knows it) that never echoes the text the
user supplied.

*Implementation note, 2026-09-30 (P13 PR 1):* the parser's error kind maps to a closed
set of nine reasons: `unknown_argument`, `missing_required`, `invalid_value`,
`unexpected_value`, `argument_conflict`, `missing_subcommand`, `unknown_subcommand`,
`invalid_utf8` and `unclassified` (a kind VSift does not classify, so a parser upgrade
cannot add an unlisted value; no command line of today's grammar produces it). In
`--json` and `--events jsonl` modes the `parse` failure carries one remediation: the
summary `The command line was rejected (<reason>). <what is wrong>; read its help.`,
naming the deepest command reached and the blamed argument only when the parser's
report resolves to the grammar's own definitions; a PowerShell quoting note when that
command takes a comma-separated value (`crop --rect`); and the suggested `command`
`vsift <command words> --help`, `required_authority` `none`. `--json` together with
`--events` is `argument_conflict` too. The reason sits in the summary in the form the
search query's rejection already uses, so the envelope and schemas are unchanged and
no additive field (or ADR 0008 note under decision H4) was needed; a structured reason
field stays possible later as an additive change. Human mode keeps the parser's own
explanation on stderr, now through `vsift_contract::terminal_safe_text`, which
replaces controls and writes hidden characters as `<U+XXXX>` (`display_text`'s rule).
The contract is in `docs/contracts/cli-v1.md` ("Rejected command lines"), the frozen
example is `schemas/v1/examples/parse-failure.json`, and L-071 is closed.

### 6. `vsift handoff check` (#213)

- The schema and rule checks of the grader's handoff module move into production as
  `vsift-contract::handoff`; the grader keeps only its grading policy and calls them.
  `jsonschema` becomes a production dependency after the dependency review.
- Input per decision G, bounded to 64 KiB of UTF-8. Output per decision H1.
  **Note of 2026-10-17 (#366):** the bound is 128 KiB from `0.2.2`. On Windows the skill's PowerShell form, run through a
  client that hands PowerShell its script outside the process command line, delivers a report of 70,000 characters or more
  whole, and 64 KiB was then the only limit left; a larger bound accepts more and refuses nothing it accepted, and the
  check stays linear and bounded. The input forms (decision G) are unchanged.
- `--session <id>` optionally resolves the draft's cited identities against that
  session's records, through the engine.
- The skill's command class is `free`.

### 7. Documentation

This ADR; notes in ADRs 0007, 0008, 0009, 0014 and 0022; `docs/contracts/cli-v1.md`;
verification, the threat model and known limits; `docs/operations/install.md` and
`docs/operations/release.md`; the qualification record
`docs/planning/p13-distribution.md`; and the P13 stage of the E2E spine.

## Planned contract changes

All within v1, before the first publication (decision H4):

| Change | Kind | Pull request |
| --- | --- | --- |
| Setup-check `lookup` gains `managed_version` | in-place enum extension | 4 |
| Setup-check remediation `managed_install` takes the plan's availability values instead of the constant `unavailable_unqualified` | in-place widening | 4 |
| Setup-plan availability `catalogue_accepted_install_pending` becomes `catalogue_accepted` | in-place rename | 4 |
| `DOWNLOAD_FAILED` with its reasons, exit 7; exit 7's category widens from storage and output I/O to include a managed download | new failure code | 4 |
| `setup-install`, `setup-list`, `setup-remove`, `setup-rollback` and `setup-repair` response schemas | new schemas | 4, 6 |
| The `handoff` namespace, `handoff check` and its response schema | new namespace and command | 5 |
| Readable terminal text as the default presentation | presentation (JSON unchanged) | 2a, 2b |
| Typed parse remediation | additive remediation | 1 |

Each change updates `CommandName`, `FailureCode::ALL`, the v1 schemas and examples,
`cli-v1.md` and the skill (the `skill_contract` guard fails otherwise). Once the first
artifact is published, v1 changes are additive only.

## Not in P13

P14's release qualification; managed installation on Windows and macOS; native
installers (winget, Scoop, Homebrew, Debian packages); crates.io publication; the MCP
adapter; SEC-T01's adversarial evidence (L-068); and the P12 debt #218-#224, fixed on
its own branch.

ADR 0001's "appropriate native installation methods" are, for R0, the archives on
GitHub Releases; native installers are later work.

## Maintainer-only actions

Never automated, and never done by an agent: the npm account and its two-factor
authentication; choosing the platform-package scope and creating its organisation;
configuring the trusted publishers;
the GitHub `release` environment and its reviewer; the tag ruleset; approving fork
pull-request workflows; the first publish (done personally with two-factor
authentication, or with a short-lived token stored only in the `release`
environment); and any announcement. *All of these but the announcement were done by the
maintainer on 2026-09-30 and 2026-10-01 (path A for the first publish, no token); see the
completion note.*

## Consequences

- R-14 becomes testable: an install without Rust through four package managers, and
  provenance anyone can verify. R-03's managed path exists on one target.
- The CLI surface grows by six commands and a namespace; the skill, its guard and the
  grader change with them. `handoff check`'s input exception must stay the only pipe
  or redirect the skill teaches.
- The Linux binary needs glibc 2.35 or later and OpenSSL 3 (`libssl.so.3`), because
  the transport uses the system TLS library; Ubuntu 22.04 and 24.04 have both.
- Unsigned Windows and macOS binaries trigger SmartScreen and Gatekeeper prompts when
  downloaded directly; users who want no prompt install through npm.
- A contract value that ships in the pre-release can no longer be renamed in place.
- The E2E spine's distribution checkpoint (an agent run from a clean install) moves
  to P14 (decision H10); P13's stage is mechanical: a clean install without Rust and
  one managed dependency install.

## Details left to their pull requests

These are implementation choices inside the decisions above, recorded here so that
the pull request that makes each one says so:

- whether `handoff check` reads the fenced block alone or the whole report around it
  (the grader checks both), and whether it reads a closed value in another letter case
  as the grader does (ADR 0022 decision 6) or refuses it and names the schema's
  spelling;
- how the contract crate embeds the skill-owned `handoff.schema.json` while the skill
  keeps owning it (ADR 0022 §6);
- whether the read-only `setup list` and `setup repair` move from the skill's `never`
  class to `free`; until the maintainer says so they stay `never` (*decided in PR 6:*
  `free`, see its note);
- a typed dependency selector for `setup remove` and `setup rollback`, which parse it
  as a string today (*decided in PR 6:* the component identifiers of the JSON results
  and a canonical `--version` key, see its note).

## Implementation note, 2026-09-30 (P13 PR 5, `handoff check`, #213)

Delivered as section 6 says, with the details left to this pull request decided by
the supervisor on 2026-09-30:

- **The whole report is checked**, not only the block: the one `vsift-handoff` block
  (bounded, strict JSON), then the whole text for paths, links and raw hidden or
  control characters.
- **Letter case:** a closed value in another letter case is read as the schema's
  spelling and noted in `case_notes`, as the grader has done since P12 (ADR 0022
  decision 6); any other word is refused with the allowed values.
- **Where the check lives:** `vsift-contract::handoff` (`HandoffChecker`,
  `HandoffCheckData`): extraction, letter case, the schema, the handoff rules, the
  report-text rules and the session resolution. The trial grader calls it; the engine
  reads a session's identities for `--session` read-only (`Engine::
  handoff_session_records`, which never renews), and the CLI composes them.
- **The schema stays the skill's.** The contract embeds
  `skills/vsift/handoff.schema.json` with `include_str!`; a test requires the
  embedded copy to equal the file. Because it names a file outside the crate, the
  contract crate cannot be packaged for crates.io as it is; R0 publishes no crate
  (decision B), and known limit
  [L-086](../planning/known-limits.md#l-086) tracks the fix needed before any crates.io
  publication.
- **Schema validation without `jsonschema`** (maintainer decision of 2026-09-30,
  option 2 of three). Making `jsonschema` 0.56 a production dependency was measured
  first: it added 43 crates to the release binary's graph (164 to 207, including two
  regular-expression engines, a big-number stack, `ahash`, `parking_lot`, `zerocopy`,
  `uuid-simd` and a second `getrandom`) and grew the Windows release `vsift.exe` from
  6,554,112 to 12,078,080 bytes. Instead the contract has a validator of exactly the
  JSON Schema features the handoff schema uses; compiling the schema refuses any other
  keyword or form, so the skill cannot start using a feature the check would ignore.
  Its verdicts are held to `jsonschema` (a development dependency only) over the
  skill's examples, the REPORT skeleton, over 2,000 systematic mutations and 512
  generated drafts, with error locations compared pointer by pointer
  (`crates/vsift-contract/tests/handoff_differential.rs`). ECMA-262's `\s` is written
  out as the class `jsonschema` uses, so the two agree on every space character.
  **Note of 2026-10-18 (cycle 2, dependency upkeep):** `jsonschema` 0.56 translated
  `\s` to only ten of ECMA-262's 25 space characters. 0.58.6 (Dependabot #387) uses the
  whole ECMA-262 class, so the handoff check's class is now ECMA-262's as well. A path
  after one of the 15 spaces 0.56 left out (U+1680, U+2000 to U+2002, U+2004 to
  U+200A, U+2028, U+202F, U+205F, U+3000) was accepted up to `0.2.2` and is refused
  from `0.2.3`; the maintainer accepted the stricter check as a correction on 2026-10-19.
  The differential test agrees again on all 14,380 mutations.
- **Dependency review: `regex`** (the schema's 17 patterns). Promoted from a
  transitive development dependency to a production dependency of `vsift-contract`,
  with `default-features = false, features = ["std"]` (no Unicode tables: the
  patterns use explicit ranges, and `\d`, `\w`, `\b` and `.` are refused). Licence
  MIT OR Apache-2.0; maintained by the Rust project (rust-lang/regex); already in the
  lockfile and reviewed by `cargo deny` with development dependencies included. It
  adds `regex`, `regex-automata` and `regex-syntax` to the release graph (164 to 167
  crates; without the `perf` feature `aho-corasick` and `memchr`'s use are not
  needed). With the whole check (validator, rules, embedded schema and `regex`), the
  Windows release `vsift.exe` measured 7,400,960 bytes, against 6,554,112 before
  (+846,848, 13%), and 12,078,080 with `jsonschema`.
- **Contract:** the `handoff` namespace (ADR 0008 note of 2026-09-30),
  `schemas/v1/handoff-check-data.schema.json`, `schemas/v1/examples/handoff-check.json`,
  39 closed rules, findings bounded to 100 per list with `truncated`, and a
  `session` object whose `gap` (`session_closed`, `session_expired`,
  `session_not_found`) replaces a failure.
- **Skill, guard and grader:** ADR 0022 note of 2026-09-30 ("`handoff check` in the
  skill"). The skill's forms carry no `--session`, so they stay exactly literal. Each
  form belongs to one shell: the quoted heredoc to POSIX shells (bash, sh, Git Bash on
  Windows) and the single-quoted here-string to PowerShell. The grader recognises each
  only in its own dialect (review of PR 5): in bash `@'...'@` is not a here-string, the
  draft's first apostrophe would end the quoting and the rest would run as commands, so
  that script is read as ordinary shell text and stays strict.
- **Fuzzing:** the `handoff_check` target (the 24th) runs the whole check over a
  draft and requires it to be deterministic, bounded, its verdict its errors, and
  every published pointer and allowed value within the grammar that keeps draft text
  out; its seeds copy `SKILL.md` and the frozen example's draft.
- R-13 is mapped to P13. The compact tier's re-run (#222) follows this pull request.

## Implementation note, 2026-09-30 (P13 PR 8, `release.yml` and the governance workflow lint)

Delivered from section 1: the release workflow up to packaging, the reproducibility
check, the commit suffix of `--version` and the governance workflow lint. The
attestation and publish jobs, the protected `release` environment and the `dry_run`
input are PR 10's; the npm packages are PR 9's. The runbook is
[`docs/operations/release.md`](../operations/release.md).

- **`release.yml`** runs on pull requests and pushes to `main` that touch an archive
  input (`crates/`, `skills/vsift/`, the licences, the manifests, the toolchain, the
  packaging tool, the workflow) and on manual dispatch; never on a tag or a release. It
  has `permissions: {}` and `contents: read` per job, no `id-token`, no secret and no
  cache (a cache written by one run could feed a later release build). Until PR 10
  every run is the dry run of section 1: the archives and `SHA256SUMS` stay the run's
  artifacts for 7 days, unsigned and unattested.
- **Build.** `cargo build --release --locked -p vsift-cli --bin vsift --target
  <target>` on `windows-2025` (static C runtime), `macos-15` and `ubuntu-22.04`; no
  feature is ever selected. Each target is built twice on its runner, with the release
  output removed in between, and the executables must be identical. Windows needs
  `-C link-arg=/Brepro`: measured on 2026-09-30, two static-CRT builds of one commit
  differed in the PE time stamp, the debug directory's time stamps and the PDB identity
  without it, and were identical with it (7,884,800 bytes).
- **`--version` names the commit.** A build with `VSIFT_SOURCE_COMMIT` set prints
  `vsift <version> (<first 12 digits of the commit>)`, the form `rustc --version`
  uses; the workflow sets it from the checked-out commit and requires that line. A
  build without it prints `vsift <version>` as before; a value that is not a full
  40-digit lowercase SHA fails the build (`crates/vsift-cli/build.rs`,
  `src/build_identity.rs`).
- **Notices and SBOM.** cargo-about 0.9.2 (`--offline`, the licences of `deny.toml`,
  build and development dependencies excluded: they are not in the binary) writes
  `THIRD-PARTY-NOTICES` from `tools/vsift-release/notices/`; cargo-cyclonedx 0.5.9
  writes a CycloneDX 1.5 SBOM of `vsift-cli`'s graph for the target (the tool's default,
  which keeps build-time dependencies), with `SOURCE_DATE_EPOCH` set to the commit time. Both tools are installed
  with `cargo install --locked` at an exact version.
- **Archives.** `tools/vsift-release` (never shipped; no new dependency) packages
  `vsift-<version>-<target>.tar.gz` holding `vsift` or `vsift.exe`, `LICENSE`,
  `LICENSE-APACHE`, `LICENSE-MIT`, `THIRD-PARTY-NOTICES`, `vsift.cdx.json` and
  `skills/vsift/` byte for byte (decision H7). It refuses an executable of another name,
  format or architecture, so no test binary can be packaged; the archive is
  deterministic (path order, the commit time, owner 0, fixed modes, a gzip header
  without name or time). The workflow packages twice and compares, reads each archive
  back against its inputs, and checks `SHA256SUMS` with `sha256sum --check --strict`.
- **Governance workflow lint (R-SEC01).** `vsift-governance` now parses every workflow
  (new development-tool dependency `yaml-rust2` 0.13, MIT OR Apache-2.0, pure Rust,
  with `arraydeque` and `hashlink`; never in a shipped crate) and fails, as this section
  specifies, an action not pinned to a full commit SHA, `pull_request_target`, missing or
  non-read-only top-level `permissions` (and `read-all`/`write-all` anywhere), and
  `id-token: write` outside the release workflow's `attest` and `publish` jobs. Two
  rules are added: a `run` script may interpolate only `runner`, `matrix`, `strategy`,
  `job` and nine fixed `github` fields, everything else goes through `env`; and in
  `release.yml` the build command above is the only `cargo build`, no cargo command but
  a pinned `cargo install` selects features, packages or profiles, and no key or value
  names a development feature (`fault-injection`, `durability-campaign`,
  `install-test-hooks`), the smoke-test stand-in, the crash-campaign tool, a
  `CARGO_PROFILE_` override or `debug-assertions`. The lint reads the YAML tree, so a
  flow mapping or an alias cannot hide a grant, and it refuses merge keys. No existing
  workflow violated a rule.
- **For the maintainer's review:** `.tar.gz` for Windows too (no `zip` dependency;
  Windows 11 opens it); the twelve-digit commit form; the two added lint rules; the
  path filter on the pull-request trigger; the SBOM's `bom-ref` values carrying the
  runner's checkout path ([L-089](../planning/known-limits.md#l-089)).

## Implementation note, 2026-09-30 (P13 PR 6, managed lifecycle, steps 5 and 6)

`setup list`, `setup rollback`, `setup remove` and `setup repair` are implemented, with
bounded version cleanup and the stale-stage sweep. Kill and power-loss tests stay PR 7.
The rules live in `vsift-application/src/managed_lifecycle.rs` (pure policies over the
ports `ManagedStoreReader` and `ManagedStoreMaintenance`); the store's inspection, sweep
and deselection in `vsift-infrastructure/src/managed_store_lifecycle.rs`; the engine
operations in `vsift/src/lifecycle.rs`.

- **Grammar (the typed selector left to this pull request).** `setup list`; `setup repair`
  (its reserved `--profile` is dropped: the managed store is not per profile);
  `setup rollback <component> [--version <version>]`; `setup remove <component>
  [--version <version>]` or `setup remove --stale-stages`. `<component>` is one of the
  identifiers the JSON results use (`ffmpeg_ffprobe`, `whisper_cli`, `whisper_model`);
  `--version` must be a canonical managed key (`vsift_domain::ManagedVersionKey`: 1 to 64
  lowercase ASCII letters, digits, `.`, `_`, `-`, beginning and ending alphanumeric), so
  any other text is a parse failure and never reaches the store or any output.
- **Repair is read-only, as §3 step 5 and ADR 0007 say.** It diagnoses and emits a plan:
  each finding has a `kind`, a `fix` and the existing command that applies it (`setup
  rollback`, `setup rollback --version`, `setup remove --version`, `setup remove
  <component>` then a new plan and `setup install`, `setup remove --stale-stages`), or
  `manual` for content VSift cannot prove its own. It never creates the managed folder,
  takes no lock beyond a version's shared use lock while hashing it, never selects,
  removes or downloads, and a store that needs repair is a complete result (exit 0).
  Repair adds no second way to change the store: every fix is one of the commands above.
- **Skill classes (decided by the supervisor, 2026-09-30).** `setup list` and `setup
  repair` are `free`: both only read (list takes no guard, repair changes nothing, as a
  byte snapshot of the store in the tests shows). `setup rollback` and `setup remove` stay
  `never` with `setup install`: they change which tools every command uses. The skill tells
  the agent to relay repair's commands to the user, never to run them.
- **Selection history.** The selection pointer (now `VSIFT-MANAGED-POINTER-v2`; v1 is
  still read) records the version selected before and its manifest SHA-256 beside the
  selection, so selection and history change in one atomic rename. A rollback without
  `--version` selects that previous version only if it verifies and its manifest is the
  one recorded; with `--version` the version must verify against its own manifest. A
  version that does not verify, or has no manifest, is never selected. A second rollback
  returns, because the replaced version becomes the new previous one.
- **Removal.** `setup remove <component>` removes the selection pointer first (commands
  stop using the component at once), then every version; `--version` refuses the selected
  version. A version a job holds (its shared use lock) is kept (`in_use`) and the result
  is `BUSY` (retry 30 s) with every item as data, like a failed install; a rerun finishes.
  *Decided here:* removal proves **ownership, not integrity**: every entry must be a name
  the manifest or the version's metadata gives and a single-link regular file, while a
  file's bytes or mode may differ, so a corrupted version can be removed. Before PR 6 the
  primitive also required the bytes, which left a corrupted version impossible to remove
  or reinstall (the reinstall's publication meets the same identity with other bytes). A
  link, a folder, an unknown name or an unreadable manifest still stops removal
  (`unexpected_content`, `STORAGE_IO`), and repair names it for the user (L-090).
- **Bounded cleanup and the sweep.** Once a `setup install` plan is accepted, under the
  guard and before anything is staged, the sweep removes the stages earlier runs
  abandoned (a killed run's, and those PR 3 and PR 4 cleanup kept); after the
  transaction, bounded cleanup keeps each component's selected and previous version
  (`RETAINED_MANAGED_VERSIONS` = 2) and every version a job holds, and leaves a component
  whose pointer cannot be read alone. The install data gains `cleanup` (stages removed
  and kept, each version handled): an additive field of a schema not yet published
  (decision H4). `setup remove --stale-stages` runs the sweep alone. A stage is created
  only by an installation, which holds the guard throughout, so under the guard no stage
  is live. The sweep removes a stage only when its marker is intact and every entry is
  the marker, the artifact or a flat payload, runtime or smoke folder of single-link
  regular files, or when it is empty or holds only a partial marker (a creation killed
  mid-marker); links and junctions are never followed, and the marker goes last.
- **Every platform.** The commands work everywhere: where managed installation is not
  available the folder is normally absent, so list and repair report
  `managed_folder: absent` / `nothing_installed` with `managed_install:
  unavailable_target`, rollback is `INVALID_ARGUMENT` (nothing installed) and remove and
  the sweep report nothing to remove. None of them creates the managed root.
- **Contract.** New data schemas `setup-list`, `setup-rollback`, `setup-remove` and
  `setup-repair` with frozen examples; refusals (`INVALID_ARGUMENT` for nothing
  installed, an unknown or no earlier version, or the selected version;
  `INTEGRITY_FAILURE` for a version that does not verify; `STORAGE_IO` for a store that
  cannot be proved VSift's own) carry fixed prose and a suggested `setup list` or `setup
  repair`. No new failure code. The commands are short: `--events jsonl` writes the
  terminal event alone, and an interruption ends them with the operating system's
  default, which the crash-consistent steps below allow.
- **Crash points for PR 7.** (1) Selection and rollback: after `<component>.pending` is
  written and before its rename over `<component>.current` (the selection is unchanged;
  the sweep or the next selection removes the pending file); after the rename (done).
  (2) Deselection: one unlink of the pointer. (3) Version removal: after the tombstone,
  after the payload files, after the use lock, after the manifest, after the tombstone,
  before the folder's removal (each rerun finishes; openers refuse a tombstoned version).
  (4) Component removal: between the pointer's unlink and each version's removal. (5)
  Sweep: after any stage file, after a folder, after the artifact, after the marker and
  before the stage folder's removal (the next sweep finishes; an empty or partial-marker
  stage is recognised). (6) Install: the sweep before staging and the cleanup after the
  transaction are the same steps. No step fsyncs its directory after a rename, so PR 7's
  power-loss claim is fail-closed detection (lookup verifies every file on each open)
  plus repair, as decision H9 says.

## Implementation note, 2026-09-30 (P13 PR 9, the npm packages and the Verdaccio matrix)

Delivered from section 2 and decisions A, H5, H6 and H7. Nothing is published: the
packages are built, checked and qualified inside the Release workflow's own run, against
a registry on the runner's loopback address. Attestation, npm provenance and the publish
job stay PR 10's. The launcher package is `vsift-cli` (the amendment of decision A); the command it installs is `vsift`, and the qualification installs `vsift-cli@next`. The runbooks are [`install.md`](../operations/install.md) (users) and
[`release.md`](../operations/release.md) section 5 (maintainer).

- **Four packages, assembled from the archives.** `tools/vsift-release npm` reads the
  three release archives back (each must be byte-identical to a fresh packaging of its
  own contents, so only canonical archives are used) and writes four package folders;
  `npm pack` makes the tarballs on Ubuntu, twice, and the two must be identical;
  `vsift-release npm-verify` then checks every tarball against a fresh assembly: only
  `package/` entries, exactly the assembled files with the same bytes, the executable
  bit exactly on the executable and the launcher script, and a manifest without
  lifecycle scripts or `gypfile` and no `binding.gyp`.
  - `vsift-cli` (the name since the amendment of decision A below): `bin/vsift.cjs` and `lib/launcher.cjs`, its `package.json` and `README.md` from `npm/vsift-cli/`, the
    three licence files and `skills/vsift/` from the archives (decision H7: the skill ships
    in the npm package, byte-identical to every archive's), and `platform-digests.json`.
    H7 supersedes the 2026-09-28 launcher note's "only the launcher and its `bin` entry".
  - `@vsift/win32-x64`, `@vsift/darwin-arm64`, `@vsift/linux-x64`: the target's
    executable, its `THIRD-PARTY-NOTICES`, the licence files, a README and a manifest
    written by the tool: name, version, description, `license`, `homepage`,
    `repository` (the form npm provenance requires), `os`, `cpu`, `files`,
    `preferUnplugged` (Yarn's Plug'n'Play keeps the executable on disk, where it can run)
    and `publishConfig.access: public` (a scope's first publish is otherwise
    restricted). No `libc` field: only glibc ships (launcher boundary note). The SBOM
    stays in the archives (for the maintainer's review).
  - **No person in any manifest.** The launcher's manifest is checked field by field
    against a closed list (`name`, `version`, `description`, `license`, `homepage`,
    `repository`, `bin`, `files`, `engines` with `node >=22`, and `optionalDependencies`
    naming each platform package at the launcher's exact version); the platform manifests
    come from a fixed template. No author, contributor, maintainer or address is written.
- **The digest comes from the build (decision H5).** `platform-digests.json`
  (`vsift-platform-digests/1`) records each executable's size and SHA-256, computed by the
  tool from the archives; nothing is maintained by hand. The launcher compares the size,
  then the SHA-256 of the whole file. Measured cost of the launcher's checks (version and
  digest, median of seven in one process): 38.7 ms for the 9,716,736-byte Windows release
  executable on a workstation without SHA extensions (Node.js 22.16). The matrix measures
  it on every hosted runner and fails above 50 ms, so the check stays within H5's budget
  or the run says otherwise. Measured on the hosted runners (Release run 36772356382):
  median 4.6 to 5.2 ms on macOS 15 arm64, 8.4 to 9.7 ms on Ubuntu 24.04 and 10.5 to
  10.8 ms on Windows Server 2025, under Node.js and Bun alike.
- **The launcher (`npm/vsift-cli/lib/launcher.cjs`, run by the three-line `bin/vsift.cjs`).** Plain CommonJS with `node:` built-ins
  only, about 250 lines. It maps `process.platform` and `process.arch` to the three
  targets, resolves `@vsift/<target>/package.json` with `require.resolve` from itself (so
  npm, pnpm's links, Yarn's Plug'n'Play and Bun resolve alike), requires the platform
  package's version to equal its own, checks the digest, and spawns the executable with
  `shell: false`, the arguments unchanged and the three standard streams inherited.
  *Decided here:* a launcher failure is one readable message on stderr and exit **127**
  when no usable platform package exists (an unsupported platform, optional dependencies
  omitted) or **126** when the package is refused or cannot start (another version, a
  digest or size mismatch, a damaged digest file, a start error, with the glibc 2.35 and
  OpenSSL 3 requirement named on Linux and Windows' 260-character path limit named when
  the path reaches it, [L-094](../planning/known-limits.md#l-094)): the shell's "not
  found" and "cannot execute".
  `vsift` itself never exits with either (`cli-v1.md`, exit taxonomy). Messages name the
  expected package, the version and the supported targets, never a stack trace.
- **Signals (decided here).** On Windows a console Ctrl-C or Ctrl-Break reaches every
  process of the console, so the launcher relays nothing and only stays alive (handlers
  for `SIGINT`, `SIGBREAK` and `SIGHUP`) until vsift has ended, then exits with its
  status. Elsewhere the launcher relays `SIGTERM` and `SIGHUP` once, and `SIGINT` unless
  one of its standard streams is a terminal: a terminal's Ctrl-C goes to the whole
  foreground process group, so vsift already has it, and relaying it would be vsift's
  second interruption, which escalates (ADR 0020 section 5). When vsift ends by a signal,
  the launcher removes its handlers and re-raises the same signal, so a shell sees 128
  plus its number. A signal sent to a whole process group that is not a terminal's (a
  supervisor, a tree kill) reaches vsift twice: [L-091](../planning/known-limits.md#l-091).
- **Governance.** `vsift-governance check` fails any `package.json` under `npm/` that
  declares `scripts`, `gypfile`, `author`, `contributors` or `maintainers`, any
  `binding.gyp` there, and a launcher manifest whose optional dependencies are not at its
  own exact version or that declares another kind of dependency; `npm-verify` holds the
  packed tarballs to the same rule.
- **The Verdaccio matrix (`release.yml`, jobs `npm-package` and `npm-qualify`).** The
  qualification runs in the Release workflow, so the tarballs it qualifies are the ones
  PR 10 will publish. Twelve jobs: `windows-2025`, `macos-15` and `ubuntu-24.04`, each
  with npm, pnpm, Yarn and Bun, on Node.js 22.23.3 and Bun 1.2.23 (the minimum runtimes of
  decision H6), the npm that Node.js ships, pnpm 12.8.1, Yarn 4.18.1 and Verdaccio 6.10.4,
  all pinned in the workflow. `npm/qualification/qualify.cjs` starts Verdaccio on
  `127.0.0.1:4873` with no uplink, no audit middleware and no web interface, creates a
  throwaway local user and writes its token only into a scratch npmrc scoped to that
  address, publishes the four tarballs with `npm publish --tag next --ignore-scripts`,
  removes every `npm_config_`, `YARN_`, `BUN_CONFIG_`, `PNPM_` and token variable from
  the environment of every package manager, and refuses any other registry. Checks per
  job: a global install (Yarn 4 has none, so a project install) with scripts disabled
  under a folder whose name has spaces, accents and CJK letters; `--version` prints the
  build's line naming the commit; `setup check --json`; `handoff check --file` with a
  path of spaces and Unicode through each installed command (`vsift.cmd` and `vsift.ps1`
  on Windows through PowerShell, the `bin` link elsewhere); exit statuses equal to
  vsift's own (2, 2 and 7); standard input; the cost of the launcher's checks; signals
  (POSIX: `SIGTERM` and `SIGINT` sent to the launcher alone end vsift and the launcher by
  that signal, with no process left holding the output pipes; Windows: a console
  Ctrl-Break ends both with `STATUS_CONTROL_C_EXIT` and leaves no orphan); a changed
  byte, a replaced executable, a mismatched platform-package version and (POSIX) a
  non-executable binary each refused readably, and the restored install running again;
  the one-shot runner (`npx`, `pnpm dlx`, `yarn dlx`, `bunx`, and `bunx --bun` on the Bun
  runtime); optional dependencies omitted (`--omit=optional`, `--no-optional`, Bun's
  `--omit optional`, and for Yarn, which cannot omit them, `supportedArchitectures` for
  another platform) giving exit 127 and a message naming the package without a stack
  trace; running with the registry stopped; and a clean uninstall (no launcher, platform
  package or command left; Bun 1.2 leaves the platform package, L-092). The launcher's own tests (`npm/test/launcher.test.cjs`, CI
  job `npm launcher` on three operating systems) cover selection, every refusal for every
  target, arguments with spaces, Unicode and shell metacharacters, streams, exit statuses,
  and signals with a stand-in executable (a targeted and a process-group interruption on
  POSIX, and on Windows a console Ctrl-Break that a launcher without its handler fails).
- **For the maintainer's review:** exits 126 and 127; the signal rules above; the SBOM
  left out of the platform packages; the Release workflow running twelve more jobs on
  every pull request that touches an archive or npm input; Yarn qualified through a
  project install and without the launcher-level signal checks (Plug'n'Play runs the
  launcher from a zip archive only `yarn` can open); only the minimum runtimes in the
  matrix ([L-092](../planning/known-limits.md#l-092)); the digest check's reach
  ([L-093](../planning/known-limits.md#l-093)).
- **Found while qualifying, for PR 10 and the release checklist:** Yarn 4.18 quarantines
  a version for a day after it is published (`npmMinimalAgeGate`, default one day), so a
  fresh `vsift-cli@next` cannot be installed with Yarn for its first day unless the user
  waits or preapproves `vsift-cli` and `@vsift/*` (`install.md`; the matrix sets the gate to
  zero because it installs seconds after publishing). On Windows an executable path of
  260 characters or more cannot be started (L-094); a deep pnpm global store under a long
  home folder reaches it. On Windows, Bun 1.2.23 fails a global install into a folder
  with non-ASCII letters ("InvalidWtf8") and leaves its `vsift.exe` shim after a global
  remove; `bunx --bun` there ran the command file without making it Node.js's main
  module, so the launcher is split: `bin/vsift.cjs` always calls `main()` of
  `lib/launcher.cjs` rather than testing `require.main` (L-092).

## Implementation note, 2026-09-30 (P13 PR 7, kill and power-loss tests, step 7)

Section 3 step 7's kill and power-loss qualification of the managed store, and the P13
stage of the end-to-end spine. The claim is decision H9's, **a crash is detected and
repaired**, strengthened on review (maintainer, 2026-09-30): **a command that reported
success survives a power loss** on Ubuntu 24.04 with ext4, because every folder a
command changes is flushed before it returns (see "Directory flushes" below).

- **Fault points.** The `fault-injection` feature (no new feature; the workflow lint
  and the crate already refuse it in a release) gains 22 managed points
  (`FaultPoint::MANAGED`, `vsift-infrastructure/src/fault_point.rs`): a store folder
  or a marker created but not yet complete; an artifact partly and wholly written; a
  payload and a runtime staged; the smoke started and passed; a version published; a
  pointer prepared, replaced and removed; the tombstone written, each file, the use
  lock, the manifest and the tombstone removed, and the version folder removed; and
  each file, folder, artifact and marker removed from a stage. A store handle and its
  clones and stages share one count, so `VSIFT_FAULT_POINT=<name>:<n>` names the `n`-th
  arrival in a whole command. These cover every crash point of the PR 6 note.
- **Kill tests** (`vsift-infrastructure/tests/p13_install_transaction/kill.rs`, every
  CI OS). A child runs one command on a prepared root: `setup install` as the engine
  composes it (the sweep, the transaction over the local publisher and the real smoke,
  the bounded cleanup, under one guard), `setup rollback --version`, `setup remove
  --version`, `setup remove <component>` and `setup remove --stale-stages`, through the
  use cases the engine calls. It stops at every arrival of every point the command
  reaches (on Linux; elsewhere the first arrival of each, because managed installation
  is qualified on Ubuntu only and a smoke there costs seconds;
  `VSIFT_P13_KILL_EVERY_ARRIVAL=1` runs every arrival anywhere). After each stop the
  store must be inspectable; each component's selection must be the one before or after
  the command, and open (which re-hashes it); `setup repair`'s findings must equal what
  an independent walk of the folder finds (abandoned stages, half-written pointers,
  interrupted removals), each with an existing command and none `manual`; the install
  guard must be free; the same command, run again, must complete; and the store must
  then be healthy once repair's commands ran. Each scenario fails unless every point it
  names was reached, and the scenarios together reach all 22. Two tests kill the child
  through the operating system (`SIGKILL`, `TerminateProcess`): once while a download
  stalls (one abandoned stage, which the next install sweeps) and eight times at spread
  moments of a whole install. A kill during a smoke can leave its provider finishing
  for a moment (L-055 on Unix; on Windows the job object ends it, but its image can
  still be mapped), so the next sweep may keep that stage once; repair then names it,
  and the tests require exactly that.
- **Defects the kill tests found, fixed here.** Before this pull request, a first
  install killed between creating the managed root, `versions-v1` or `current-v1` and
  completing its marker left a folder no command would open again (`STORAGE_IO`, a
  manual deletion); a removal killed between creating its tombstone and writing it left
  a version no `setup remove` could finish; a removal killed after its tombstone and
  before the folder left an empty folder that `setup repair` called `missing_manifest`
  and told the user to delete by hand. (Lookup also called a store with `versions-v1`
  but no `current-v1` unsafe; every caller already treated that as nothing selected.)
  Now: a folder that holds nothing, or only
  the start of its marker, is an interrupted creation (every store folder gets its
  marker, written and flushed, before anything else), which readers treat as absent and
  guarded writers finish; a partial tombstone is rewritten (it was created under the
  exclusive use lock, and every opener has refused the version since); an empty version
  folder is `removal_interrupted` with the fix `setup remove --version`; and a store
  with no selection folder selects nothing. A rerun of `setup rollback <component>`
  without `--version` after a rollback killed at its very end returns again, as a
  second rollback does by design; `setup list` shows which is selected.
- **Power loss** (`tools/p10-crash-campaign`, `--store managed`; workflow `P13
  managed power loss`). Layer A of the P10 campaign on a disposable hosted Ubuntu
  24.04 runner: a fresh ext4 on a dm-log-writes device, a workload of installs with
  bounded cleanup, reinstalls, rollbacks, version and component removals, abandoned
  stages and sweeps on one-file stand-in versions, and a replay that rebuilds the
  device after every flush. At every point: the store is inspectable; a lookup either
  refuses its selection or returns a version whose file holds exactly the published
  bytes (read without the store's code); repair names an existing command for every
  finding and never `manual`, and following it leaves a healthy store; and reinstalling
  each component's last acknowledged selection completes. An acknowledged command a
  power loss undid fails the run: the pass rule is zero undone acknowledgements, no
  damage and a clean `e2fsck`. The negative control (the campaign build's
  `VSIFT_CAMPAIGN_NEGATIVE_CONTROL=1` skips every folder flush and each runtime file's
  flush) must lose acknowledgements and still show no damage, or the campaign could not
  see what it claims to prevent. Between flushes the argument for ext4 is the kill
  tests': every file the store renames or relies on is flushed before the rename, and
  ext4's journal commits metadata in order, so a power loss mid-command leaves a state
  some earlier moment of the command left, which the kill tests prove consistent.
- **Directory flushes (decided on review, 2026-09-30; supersedes the PR 6 note's "no
  step fsyncs its directory").** After every rename, removal or creation that commits a
  state change, the store flushes the folder whose entries changed before it continues
  or returns (`flush_directory`, the session store's durable-commit discipline of ADR
  0020: reopen `.` relative to the capability handle, then `fsync`): the runtime folder
  before its publication rename, then `versions-v1`; `current-v1` after a pointer is
  replaced (selection, rollback) or removed (deselection, the sweep's pending
  pointers); a version folder after its tombstone is written, then `versions-v1` after
  the folder is removed; the root after the sweep removes a stage; and on creation the
  root's two parent folders and the root, and the root and each of `versions-v1` and
  `current-v1` with its marker. A flush that fails is `STORAGE_IO`, so success is never
  reported for a change that may not be durable. Staging, the smoke and a stage's
  discard after a publication are not flushed: they commit nothing a later command
  relies on, and a stage a power loss brings back is swept. **Windows:** a directory
  cannot be flushed through a safe standard handle, so there the flush is a no-op;
  NTFS journals the change but VSift gives no flush point, and managed installation is
  not available on Windows (decision E). The durability claim is scoped to Ubuntu
  24.04 with ext4 (like L-008 and L-056); macOS runs the same `fsync`, unqualified. A
  unit test (`every_commit_step_is_flushed_before_the_next`,
  `managed_store_lifecycle/tests.rs`) records every commit step and flush and fails if
  any step is not followed by its folder's flush before the next step (checked by
  removing one flush); on Unix the flushes really run in every test. Whether a flush
  reaches the disk is what only the power-loss campaign can show.
- **The P13 E2E stage** (`vsift-cli/tests/p13_install_e2e.rs`, `--release`, opt-in,
  manual workflow `P13 managed smoke`, job `install-e2e`): from a fresh base with an
  empty `PATH` and nothing configured, the accepted `setup install` is killed by
  `SIGKILL` during a download and again during a smoke, with `setup repair` and `setup
  list` checked after each kill; the rerun completes and sweeps the abandoned stages;
  the A-08 local-ASR journey runs on the managed tools alone; `setup remove
  whisper_model` makes a retranscription fail `MISSING_CAPABILITY`; and the same
  accepted plan reinstalls only the model. The npm and archive installs without Rust
  are PRs 9 and 11.

**Addendum, 2026-10-01: the first power-loss run, and the campaign's accounting fix.**
The maintainer dispatched `P13 managed power loss` on `main` at `01656d6` ([run
36793177930](https://github.com/smormah/vsift/actions/runs/36793177930)). The positive
run failed: 1,812 points, 134 acknowledgements, 53 reported lost at 240 points, no
damage, no torn selection, clean `e2fsck` everywhere. The negative control behaved as
designed (36 of 50 acknowledgements lost, 458 points with a torn selection that lookup
refused, no damage). `P13 managed smoke` (with `install-e2e`) passed on the same commit
([run 36793180858](https://github.com/smormah/vsift/actions/runs/36793180858)).

- **Root cause: the campaign's verifier, not the store.** At every one of the 240
  failing points the component held exactly the selection that the *next*
  acknowledged command (the first one beyond those the point requires) reported:
  the version a later install selected, the one a later rollback selected, or nothing
  after a later component removal. None went back to an older version. An
  acknowledgement binds from the point before its mark, and the mark follows the
  command's last flush; the command's selection is flushed earlier (the pointer
  rename, then `current-v1`'s flush, then the bounded cleanup or removals with their
  own flushes), so for a few points the device durably holds the newer selection while
  the previous acknowledgement is still the last one required. A managed selection is
  overwritten, so comparing it for equality with the last acknowledgement called the
  newer state a loss. The session verifier holds a session's generation to *at least*
  the acknowledged one, which is why P10 and P11 never saw this. The negative control's
  losses include real ones (a selection back at an older version, removed versions
  back), which is why it still fails with the fix.
- **Candidates ruled out.** No missing or misdirected flush: no finding shows an older
  state, and no removal reappeared in the positive run. The acknowledgement is written
  only after the command returned, after its last flush. Commands that change no
  selection (an abandoned stage, a sweep) appear among the findings only as the
  component's last acknowledgement before the next command moved its selection, the
  same pattern as installs; every acknowledgement records the selection the store
  reported, a claim the store does promise to keep.
- **Fix** (`tools/p10-crash-campaign`). The managed workload logs a dm-log-writes mark
  `start-<seq>` before each command touches the store; each replay point records the
  last command started in its prefix (`Point::started`); and the verifier accepts, for
  the component of the one acknowledged command that had started there but is not yet
  required (`managed::in_flight`; the workload is sequential, so no other can be in
  flight), the selection that command reported, as well as the last acknowledged one.
  Before the command's start mark nothing of it is in the prefix, and the required
  acknowledgements must hold exactly. Failed commands are never admitted. Everything
  else is unchanged: a selection that went back, a selection no in-flight command
  reported and a removal that came back are losses; the store's code and flushes are
  untouched; and so is the acceptance rule (zero lost acknowledgements, at least 500
  points, no damage, clean `e2fsck`, and a negative control that loses
  acknowledgements). Each report line now names the point's `started` command and the
  verifier's `in_flight_states`.
- **Durability promise unchanged:** a managed command that reported success survives a
  power loss on Ubuntu 24.04 with ext4. It is qualified once a `P13 managed power loss`
  run on `main` passes with this fix.
- **Confirmed (2026-10-01, PR 11):** the fix merged in #244 (`6de55da`) and `P13 managed
  power loss` passed on `main` at that commit ([run
  36829198545](https://github.com/smormah/vsift/actions/runs/36829198545)). Positive: 1,812
  points, 134 acknowledgements, 0 lost, 0 damaged, 0 torn, no `e2fsck` or mount failure.
  Negative control: 507 points, 50 acknowledgements, 36 lost, 0 damaged, 458 torn, as it
  must (it fails). The claim is the one in the bullet above and no wider: Ubuntu 24.04
  with ext4 on one hosted runner, one-file stand-in versions, a workload of 150 managed
  commands. The verifier changed between the two runs; the reclassification of the first
  run's own report (0 lost in the positive run, 36 in the negative) and the unchanged
  negative control are what keep the change honest.

## Implementation note, 2026-10-01 (P13 PR 10, attestation and publish wiring)

Delivered from section 1 and decisions B and C: the `dry_run` input, the attest job,
the publish job in the protected `release` environment and the lint rules that hold
them. **Nothing is published**, and no repository, environment, ruleset or npm setting
was changed: those are the maintainer-only actions above, listed step by step in
[`release.md`](../operations/release.md) section 6, the maintainer's runbook. The first
real run is the maintainer's at P13 completion
(known limit L-096, closed by the 2026-10-01 publish and deleted from the register).

- **When a run publishes.** Every run is the dry run of section 1 except a
  `workflow_dispatch` with the new boolean input `dry_run` (default `true`) cleared, in
  `smormah/vsift`, on the tag `v<workspace version>`. No tag push or release event
  starts the workflow (PR 8's triggers are kept); the maintainer creates the tag under
  the tag ruleset and dispatches the workflow on it. Two independent checks decide:
  the `attest` and `publish` jobs' conditions, and `vsift-release publish-plan`, which
  refuses a cleared `dry_run` anywhere else (the plan job fails rather than quietly
  dry-running) and refuses a stable version in every mode (its `latest` and release are
  P14's; *superseded 2026-10-02: P14 PR 8 added the stable path, see its note in ADR 0024*).
  `publish` then waits for the environment's approval.
- **`plan` (every run, `contents: read`).** After all twelve `npm-qualify` jobs:
  requires the archives to equal `package`'s new `archive-sums` output and the tarballs
  `npm-package`'s new `tarball-sums` output; `vsift-release publish-plan` reads each
  archive back, re-assembles the packages and requires each tarball to be its package
  byte for byte, then writes the plan (the job summary, `publish-plan.json`, the release
  notes, each target's SBOM and notices as release assets, and the digest lists of the
  assets and the attestation subjects). This is the dry-run evidence on every pull
  request that changes an archive or npm input.
- **`attest` (`id-token: write`, `attestations: write`).** Checks what it downloaded
  against the earlier jobs' outputs and attests every archive, `SHA256SUMS`, SBOM,
  notices file and npm tarball with `actions/attest-build-provenance` v4.2.2 (pinned by
  commit), from the plan's `sha256sum`-format list. *Decided here:* it runs without the
  environment's approval, on the maintainer's publishing dispatch only, so the approval
  is for publishing alone; an attestation of a build that is then not published claims
  nothing false.
- **`publish` (`id-token: write`, `contents: write`, environment `release`).** Checks
  every file again, then publishes exactly the tarballs the qualification installed (by
  SHA-256, never rebuilt or repacked) with `npm publish ./npm-packages/<tarball> --tag
  next --access public --provenance --ignore-scripts`: the three platform packages, then
  `vsift-cli`, so the launcher never names a missing version. It uses Node.js 24.21.0
  (npm 11.19.0): trusted publishing needs npm 11.5.1, and Node.js 22 ships npm 10. A
  version npm already holds with the same `sha512` integrity is skipped, so a re-run
  completes a partial publish ([L-097](../planning/known-limits.md#l-097)). It then
  requires `vsift-cli`'s `next` to be the new version and `latest` not to be (it stays
  the placeholder; *P14 PR 8 reads both tags of all four packages back, per channel*), and creates the GitHub release on the existing tag as a draft
  (`--verify-tag --draft --prerelease --latest=false`) with the archives, `SHA256SUMS`,
  SBOMs and notices and the plan's notes, then publishes the draft. The job checks out no
  code and builds nothing: its commands are a few lines of shell, which a
  `vsift-release` test holds word for word to the arguments the plan builds, so no Rust
  is compiled where an OIDC token is available.
- **The first publish (Maintainer-only actions).** npm configures a trusted publisher
  only on an existing package, and the three `@vsift/…` packages do not exist yet. The
  workflow supports both ways this ADR allows: the maintainer publishes each name first
  with two-factor authentication (release.md path A, recommended: a `0.0.0` placeholder
  like `vsift-cli`'s, which needs the maintainer's approval because ADR 0009's placeholder
  exception covers only the launcher), or a short-lived granular token limited to the
  `@vsift` scope is stored only in the `release` environment as `NPM_BOOTSTRAP_TOKEN`
  (path B), which npm falls back to when trusted publishing is not configured; the token
  reaches npm only through the environment and is revoked straight after.
- **Governance lint (rule 7, `tools/vsift-governance/src/workflows/publish.rs`).** For
  `release.yml`: only the three triggers, no tag push, the `dry_run` input as above; the
  `plan`, `attest` and `publish` jobs exist; `attest` and `publish` need every publish
  condition and nothing that bypasses one (`||`, `!`, `always()`, `failure()`,
  `cancelled()`); write scopes only there (`id-token` and `attestations`, `id-token` and
  `contents`); `publish` alone in the `release` environment and never cancelled part-way;
  `npm publish` only in `publish`, always with `--provenance` and `--tag next`, never
  `latest`; `gh release` only there, a pre-release on an existing tag not marked latest;
  no `npm dist-tag`, `npm unpublish`, `npm deprecate`, `gh release delete`, `git tag` or
  `git push` anywhere (*amended 2026-10-02, P14 PR 8: `npm publish` takes an explicit
  `--tag next` or `--tag latest` by channel, a pre-release is still never `latest`, and the
  `npm dist-tag` rule now holds for every workflow; see ADR 0024*); `tarball-sums` exported and checked with `sha256sum --check
  --strict` by `npm-qualify`, `plan`, `attest` and `publish`; the privileged jobs use
  only their reviewed actions, download only this run's three artifacts and build, pack
  or install nothing; no secret but `NPM_BOOTSTRAP_TOKEN`, and that only in `publish`.
  Tests check the real workflow and a mutation of it for every rule.
- **Found while wiring, recorded for any workflow:** GitHub compares expression values
  loosely, turning `null` and `false` both into 0, so `inputs.dry_run == false` is true
  on a push or pull request, which has no inputs. The conditions compare the string
  `github.event.inputs.dry_run == 'false'` and check the event separately, and the lint
  requires that form. Also, npm trusted publishers created after 2026-09-03 allow only
  `npm stage publish` unless "npm publish" is ticked (release.md step 6).
- **For the maintainer's review:** path A or B; `attest` without an approval; npm's
  staged publishing as a second gate (not wired); GitHub release immutability; the
  release notes' wording (`tools/vsift-release/src/publish.rs`); the Release workflow as
  a required check; `SHA256SUMS` still lists only the archives (the SBOM and notices
  assets and the tarballs are covered by attestations).

## Implementation note, 2026-10-01 (P13 PR 11, documentation, the record and what completion waits for)

Delivered from section 7. It changes no behaviour and no decision above.

- **Documentation.** [`install.md`](../operations/install.md) is the user guide: what is
  and is not supported (decisions D and E), the package managers (`vsift-cli@next`; the
  `0.0.0` placeholder is `latest`), the archives with checksum and attestation
  verification, managed installation on Ubuntu 24.04 x64 (`setup plan`, `setup install
  --plan ... --accept-plan ...`, `--artifact-dir`, `list/rollback/remove/repair`) and
  bring-your-own tools elsewhere, what SmartScreen, Gatekeeper and Smart App Control do
  with an unsigned download and what to check instead (decision C), upgrade, uninstall,
  proxies and each `DOWNLOAD_FAILED` reason, the launcher's exits 126 and 127 and a
  verification walk-through. The qualification record is
  [`p13-distribution.md`](../planning/p13-distribution.md). The spine's P13 stage,
  verification (D-02..D-08, R-SEC01, R-SEC02, R-14), the threat model (a final-state table
  for SEC-12..SEC-15, SEC-22 and SEC-23), the known limits (L-098 and L-099 added; L-035,
  L-036, L-037, L-042 and L-096 updated) and both work records are brought to the state
  below. A closing sweep corrected stale statements in `README.md`, `SECURITY.md`,
  `cli-v1.md`, `architecture.md`, `architecture-and-contracts.md`, the planning README, the
  skill guide, the work-packets table and `release.md`, and added notes to ADRs 0001,
  0007, 0008, 0009, 0014 and 0022.
- **Status: still Proposed, deliberately** (*superseded 2026-10-01: P13 completed and this
  ADR is Accepted; see the completion note at the end*). The header made this ADR accepted when P13
  completes with its evidence. The evidence of decisions B and C, the real publishing
  path (attestation, npm provenance, trusted publishing, the protected environment), is
  the one thing no test could exercise (known limit L-096, since closed), and
  nothing but an empty `vsift-cli@0.0.0` placeholder is published. P13 completes when the
  maintainer has made the settings of `release.md` section 6.2, published the 0.x
  pre-release and verified it (6.3, 6.4); the ledger follow-up (PR 12, governance rule 9)
  then records that in `p13-distribution.md` ("First publish"), sets P13 `complete` with
  PR 11's merge commit, and changes this status to Accepted with a note like the one
  ADR 0022 carries for P12.
- **State on 2026-10-01** (read-only: `gh api` and an anonymous registry read, no
  setting changed): `vsift-cli` has one version, `0.0.0`, as `latest` and without a
  command; `@vsift/win32-x64`, `@vsift/darwin-arm64` and `@vsift/linux-x64` are not
  found; the repository has no `release` environment, no tag ruleset, no tag and no
  release; fork-pull-request approval is still "first-time contributors".
- **A refinement of the Consequences' unsigned-binary line (decision C stands).** "Users
  who want no prompt install through npm" holds for the download mark that triggers
  SmartScreen's download check and Gatekeeper's quarantine. It may not hold for Windows
  Smart App Control, which Microsoft documents as blocking unsigned programs that its
  reputation service does not recognise (the documentation does not tie this to how a
  file arrived), nor for policies that allow only signed software. Nobody has run VSift on
  such a machine ([L-098](../planning/known-limits.md#l-098)). The release notes the `plan` job
  generates (`tools/vsift-release/src/publish.rs`) repeat the shorter claim; they are code,
  so this documentation change leaves them for the maintainer's review.
- **How the PR 7 note's "the npm and archive installs without Rust are PRs 9 and 11" was
  carried out.** The npm installs are PR 9's twelve-job matrix, on runners that have Rust
  on `PATH` and a local registry, so they show that VSift needs no Rust, not an install on a
  machine without it. The native-archive route has no job that downloads, extracts and
  runs an archive: the executable inside each archive is the byte-identical one that
  the matrix ran from its platform package, `vsift-release verify` reads each archive
  back, and `install.md` section 3 is walked by hand at the first publish. Both gaps are
  the clean-machine install of the next packet's checkpoint. (Two comments in
  `crates/vsift-cli/tests/p13_install_e2e.rs` still say "P13 PRs 9 and 11"; they are code,
  and are left for the maintainer to correct.)
- **Found while writing the record:** the offline install (`--artifact-dir`) has run only
  with stand-in artifacts (and, through the binary, as a refusal when the folder lacks
  the files), never with the real reviewed artifacts; and the managed catalogue depends
  on the publishers' files and redirect hosts
  ([L-099](../planning/known-limits.md#l-099)).

## Completion note, 2026-10-01 (P13 PR 12, the first publish)

Status: **Accepted**. P13 is complete: the ledger marks it `complete` with the merge commit
`011bc4d` of the release-prep change (#247), the commit the 0.1.0 pre-release was built from,
tagged `v0.1.0` and published. The evidence, including a first publishing attempt that
failed, is in [p13-distribution.md](../planning/p13-distribution.md) ("First publish"). This
note changes no accepted decision.

**How each decision was met.**

- **A, names:** met, with the amendments already recorded above. The launcher is
  `vsift-cli` (the command stays `vsift`; npm refused the unscoped name) and the platform
  packages are `@vsift/win32-x64`, `@vsift/darwin-arm64` and `@vsift/linux-x64`. A further
  amendment on 2026-10-01 (ADR 0009 note): each platform package was first held by a
  `0.0.0` placeholder the maintainer published with two-factor authentication (path A), so
  that its trusted publisher could be configured. That extends decision B's placeholder
  exception from the launcher to the three platform packages.
- **B, what is published and when:** met. Nothing real was published during the pull
  requests; the four `0.0.0` placeholders are the only earlier publishes. The one 0.x
  pre-release, 0.1.0, went out on 2026-10-01 under `next`, with `latest` untouched, and its
  archives are on a GitHub pre-release. No crate was published.
- **C, trust signals:** met and verified for 0.1.0: Sigstore attestations on every release
  file and npm tarball, npm provenance on all four packages, no Authenticode and no
  notarization. `npm audit signatures` and `gh attestation verify` accepted them
  (qualification record). An unsigned download's meaning for users stays
  [L-098](../planning/known-limits.md#l-098).
- **D, platforms; E, managed installation on Ubuntu 24.04 x64 only; F, order of work; G, the
  draft's path to `handoff check`:** met as the implementation notes above record.
- **H1-H9:** met. H4 (in-place v1 edits before the first publication) ended with the
  publication of 0.1.0: from 0.1.0 on, v1 changes are additive only. **H10** (no named-agent
  re-run from a clean install in P13) was kept: nobody ran an agent on the published
  package.

**Deviations and what the real run found.**

- **Scope and names:** `@shongo` was chosen and withdrawn within a day (#235, #237); the
  scope is `@vsift`.
- **The first publishing attempt failed.** The first approved dispatch (run 36922901956)
  stopped at its first `npm publish` with `ENEEDAUTH`; nothing was published. The maintainer
  reported that the trusted-publisher connections between npm and GitHub had not really been
  set up, although an earlier report said they were; after they were, a second dispatch on
  the same tag (run 36931487439) published everything. npm prints no reason for the failure
  at its default log level, so which field was wrong is not known: it is recorded as
  [L-100](../planning/known-limits.md#l-100), with a preflight in
  [`release.md`](../operations/release.md) 6.2. The failure was safe: it came at the first
  `npm publish`, so no package or release was left part-way.
- **Found by the real run:** the registry showed each new version about a minute after
  `npm publish` returned, and the publish job's wait for the new `next` tag handled it (three
  waits); two attestations exist for each release file, one from each approved run, naming
  the same bytes.
- **Not exercised:** a publish that fails part-way, the recovery by re-running the failed
  job, and the skip of versions npm already holds ([L-097](../planning/known-limits.md#l-097)).
  `install.md` section 3 was walked as far as download, checksum and attestation; an
  extracted archive was not run.

**What stays open.** [Issue #246](https://github.com/smormah/vsift/issues/246): whether to
move to npm's staged publishing (the workflow publishes directly today); the maintainer
deferred it on 2026-10-02 until after R1 or the public announcements. P14 (release qualification: a stable release, the clean-machine install with each
package manager, the named-agent run from a clean install under decision H10, the Smart App
Control and macOS prompts try-out, and the `latest` dist-tag) has not started and does not
start automatically. The readings each pull request's note flagged for the maintainer remain
open and none blocks completion (listed in the record), as do the debts carried out of P12
and P11 (L-095, SEC-T01).

## Note, 2026-10-04 (P14 PR 7b: refreshing a pinned artifact, #272)

Status: **Accepted**; this note changes no accepted decision. It states the rule for refreshing a catalogue
entry (the managed installation of section 3 and decision E), which the provisioning review
([`p06-provisioning-source-review.md`](../planning/p06-provisioning-source-review.md), 2026-10-04 section)
already implied and the first refresh candidate made concrete.

- **A pin is a retained build.** The FFmpeg publisher keeps the last build of each month for two years and
  only the last 14 daily builds. A catalogue entry pins a month-end build and sets `stop_new_plans_at` from
  that build's retention (the pinned 2026-08-31 build: about 2028-08-31, stop date 2028-08-01). A daily build
  is never pinned: every release that names it stops being installable about two weeks later
  (`DOWNLOAD_FAILED`), and no honest stop date is that short. The offline route, `--artifact-dir`, helps only
  someone who kept the file.
- **There is still no mirror.** [ADR 0014](0014-progressive-dependency-setup.md)'s direct-origin rule (the
  2026-09-13 clarification: VSift does not host, mirror or proxy provider binaries) stands: a copy kept by the
  project would redistribute an LGPL-3 build, which needs its own decision (a superseding ADR) and is not
  taken here.
- **A refresh is a new catalogue revision with the review repeated for the new bytes** (provenance, digest,
  size, inventory, configuration, the two archive bounds, licence text, hosted smoke) and the scan reading's
  method for the new snapshot. The first candidate (`n9.0.2-22-g46d8f462ee`, a daily build) passed every hosted
  check and is **not accepted**; the catalogue stays at `ubuntu-24.04-x86_64-2026-09-22-r2`
  ([L-132](../planning/known-limits.md#l-132)). The archive bounds in the installer (the tar stream cap and
  `MAX_XZ_ARCHIVE_BYTES`) are reviewed numbers: a larger build raises them by a recorded decision, not silently.

## Note, 2026-10-18 (cycle 2: the whisper.cpp refresh, #322, #399)

Status: **Accepted**; this note changes no accepted decision. It applies the refresh rule of the note of 2026-10-04 to whisper.cpp.

- **The catalogue is revision `ubuntu-24.04-x86_64-2026-10-18-r3`** on `main`: whisper.cpp v1.9.5 replaces v1.9.2, with the review repeated for
  the new bytes (provenance, the publisher's digest, size, the full inventory, the archive bounds, the licence text, the hosted smoke and the
  upstream difference; [`p06-ubuntu-artifact-candidate.md`](../planning/p06-ubuntu-artifact-candidate.md#2026-10-18-re-pin-whispercpp-v195-build-b5454)).
  The tar stream cap (30,000,000 bytes) is unchanged and still above the new stream (about 28.2 MB); the entry and expanded-size bounds are the
  new archive's exact values (47 and 28,128,870). FFmpeg and the model are unchanged.
- **The retention part of the rule is open.** whisper.cpp now publishes a release's binaries only under the build release of the same commit
  (`b5454`, marked pre-release) and states no retention for it, so "a pin is a retained build" cannot be shown as it was for FFmpeg's month-end
  build ([L-181](../planning/known-limits.md#l-181)). The stop-new-plans date (2028-08-01) still follows the FFmpeg pin. Accepting a build release
  as the pin is the maintainer's decision.
- **Existing installs are not moved:** a managed install made by `0.2.2` or earlier keeps v1.9.2 selected until a new plan is accepted, as
  [L-132](../planning/known-limits.md#l-132) says of FFmpeg ([L-137](../planning/known-limits.md#l-137)).

## Note, 2026-10-18 (#439: a rename Windows refuses for a moment)

Status: **Accepted**; this note changes no accepted decision. It records how the publication of
section 3 treats a refusal that ends by itself.

- **Both renames of an activation are tried again on Windows** when Windows refuses them because
  another handle is open: the rename of the stage's `runtime.pending` into `versions-v1`
  (`ERROR_ACCESS_DENIED`, which Windows returns while any file inside the folder is open, whatever
  that handle's sharing) and the rename of the pending pointer over `<component>.current`
  (`ERROR_SHARING_VIOLATION`, while another handle holds the old pointer without delete sharing).
  The attempts pause 5 ms, doubling to 100 ms, for at most two seconds; then the refusal is the
  storage failure it was (`STORAGE_IO`), and the previous selection stays. A failed rename changes
  nothing, so an attempt starts from the same state, and the installation guard keeps every other
  VSift writer out. Unix renames are not tried again.
- **Why not more:** the one failure of #439 was not traced to a step (no OS error was captured). Of
  the other steps, only the recheck of each runtime file can meet another process's handle (a file
  held without read sharing, the case [L-136](../planning/known-limits.md#l-136) records for the
  session store), and it is left as L-136 decides; [L-182](../planning/known-limits.md#l-182) keeps
  what is not covered under watch.

## Note, 2026-10-19 (cycle 2: telling a machine that its managed version is superseded)

Status: **Accepted**; this note changes no accepted decision. The rule of the 2026-10-18 note on the whisper.cpp refresh stands (a new pin moves no
install), and the maintainer decided on 2026-10-18 (recorded on [#322](https://github.com/smormah/vsift/issues/322)) that a
machine still on a superseded version is told. So the catalogue carries a **supersession list** beside its pins: each earlier
reviewed version it replaces and why (`security_fixes` or `maintenance`), kept across re-pins because a machine can skip
releases. It is not part of the plan digest. `setup check` compares the versions it opens with that list and reports a match in
the additive `managed_updates` array and in its text, with the step (`setup plan`, then `setup install`); a version the list does
not name is never called older. The list holds whisper.cpp v1.9.2 (`security_fixes`); FFmpeg gains its entry with its re-pin.
What the report does not cover is [L-183](../planning/known-limits.md#l-183). A hosted run upgrades a real `0.2.2` managed install
(`p13_managed_upgrade_real`, run [39178431571](https://github.com/smormah/vsift/actions/runs/39178431571)).


## Note, 2026-10-21 (ADR 0032: managed installation on every platform)

Status: **this ADR stays Accepted; decision E is superseded.** [ADR 0032](0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md)
extends managed installation to Windows x86-64 and macOS arm64 beside Ubuntu 24.04 x86-64, adds optional components
(`setup plan --include <name>`, installed after the core as parts of their own, a failure of one leaving the result
`partial`), and readers for zip and bzip2/tar archives. Section 3's transaction, guard, smoke and lookup are
unchanged for the core components; the refresh rule of the note of 2026-10-04 applies to every new pin.

## Note, 2026-10-25 (ADR 0032, slice 3: Windows FFmpeg accepted as a managed pin)

Status: **Accepted**; this note changes no accepted decision. On 2026-10-22 the maintainer accepted the Windows x86-64
FFmpeg as a managed pin (decision A1e of [ADR 0032](0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md)):
BtbN's LGPL `win64-lgpl-9.0.zip` of the release the Ubuntu pin comes from (`ffmpeg-n9.0.1-11-ge47273f4d9`, catalogue
revision `windows-x86_64-2026-10-21-r1`). It is held to the same rule as the Ubuntu pin: the retention and the review
of the note of 2026-10-04 apply, and a refresh is a new pin with its own review.


*Note, 2026-10-27 ([ADR 0036](0036-the-setup-door.md), the setup door):* `setup install` still accepts a plan only
with its digest quoted back. Plain `vsift setup` adds a second acceptance for a person at a terminal: their typed yes
to the plan they were shown, which the door passes to the same transaction with that plan's own digest, so the engine
still rebuilds the plan and refuses one the machine no longer gives. A third, naming the parts of an unattended run
(`vsift setup --unattended --install video,speech`), was ratified by the maintainer on 2026-10-27 and is recorded in
ADR 0036 (decision 1, section 6) as superseding, for the unattended door only, this record's rule that a plan is
accepted only by its quoted digest; the text above stays as accepted, and every download stays pinned and verified. ADR 0036 also makes video
and speech independent parts of the transaction; until its second pull request lands, the transaction's order and
its first-failure rule are as described here.

## Note, 2026-11-09 (0.3.0, M5b: `handoff finish`, the closing steps in one call)

Accepted by the planner on 2026-11-09 (with changes, all below). Decision G's one exception to the skill's no-pipe rule
now covers two operations, `handoff check` and `handoff finish`, each in the same two literal forms (the quoted heredoc
for POSIX shells, the single-quoted here-string for PowerShell). `vsift handoff finish <session>` runs the check of
section 6 with the session's records always resolved, then, only when the draft has no error and its
`lifecycle.action` states the write, makes at most one write: `--retain <new-directory>` (ADR 0013, unchanged) or
`--close`, each through the same engine call as `session retain` and `session close`.

- A draft that does not pass (`stopped_at` `draft`) or whose action disagrees (`stopped_at` `lifecycle`) is an answer,
  as decision H1 has it: `complete`, exit 0, `finished` false, and nothing is written. Scripts test `finished`, not
  the exit status, and the human output's first line says plainly that nothing was retained or closed.
- A failed write answers exactly as the standalone command: its code and exit. With a write requested, a session that
  is not found, closed or expired is such a failure. No failure code is added.
- Without a write the command is `handoff check --session`: a session that cannot be read is a gap, not a failure.
- One write per call: retaining and then closing takes a second call ([L-253](../planning/known-limits.md#l-253)).
- `handoff check` is unchanged and stays read only and `free`. `handoff finish` is `free` in the skill; its
  `--retain` is `explicit` exactly as `session retain` is, and the trial grader holds it to the scenario's
  `session.retain` authority and to the folder the user named.

*Why:* in 257 recorded P14 runs the closing steps (`handoff check`, `session retain`, `bundle validate`, or
`session close`) took three or four round trips after the last evidence command in most runs, with every input known
before the first and no decision between them. The second `bundle validate` repeated the revalidation `retain` had
already done. *Why a sibling command, not a flag on `handoff check`:* the check is documented as writing nothing; a
write flag would change its class, contract and literal forms. The contract is in
[cli-v1.md](../contracts/cli-v1.md#030-handoff-finish).

## Note, 2026-11-30 (`0.3.0-rc.4`: the FFmpeg re-pin to the 9.1 line, #645)

Status: **Accepted**; this note changes no accepted decision. It records a refresh under the rule of the note of
2026-10-04.

- **Why.** The `0.3.0` scan reading of 2026-11-29 found four High FFmpeg records unfixed in the `n9.0.2-39` build
  every system pinned (L-261). The maintainer decided on 2026-11-29 to fix them in `0.3.0` itself, through a fourth
  candidate whose only change is this re-pin.
- **The new pin is a month-end build of the 9.1 line.** BtbN stopped building 9.0 after the 2026-10-31 build, so the
  pin is its month-end build `autobuild-2026-11-30-12-45`, FFmpeg `n9.1-7-gb19b76de55`, kept for two years.
  `stop_new_plans_at` moves to 2028-11-01. No daily build was pinned.
- **The review was repeated for the new bytes:**
  - **Provenance, digest and size:** GitHub's release metadata.
  - **Inventory:** hosted, runs 46446052874 and 46446060666.
  - **Configuration and linkage:** the build's own configure line, printed by both P06 smokes.
  - **The fix check:** the ancestry tool over 267 records on the new commit.
  - **Whether VSift parses 9.1's output:** a source read, then the hosted runs on the pinned bytes.
- **Three archive bounds moved, each by a recorded decision.** The maintainer answered "Yes, raise them" on 2026-11-29
  for the two Linux bounds, and "Yes, raise it" on 2026-11-30 for the Windows zip's expansion limit.
  [ADR 0007](0007-managed-runtime-provisioning.md)'s note of 2026-11-30 records all three.
- **The 2026-10-31 build is listed as superseded for security fixes** on Ubuntu and Windows, and VSift's macOS build
  of the same commit (`n9.0.2-39-g7adfbe40dc-vsift-r1`) on macOS. A machine that installed with `0.2.4` or a
  pre-release up to `0.3.0-rc.3` is told so by `setup check`.
- **macOS pins VSift's engine `ffmpeg-macos-v9.1.0.7-r1`,** built from the same commit (published 2026-11-30 by
  run 46451118610 after the maintainer's approval). Its pins are the release's `.inventory.json` and `SHA256SUMS`,
  read with `gh`; the archive is 20,911,953 bytes and its limits are its own inventory's, as for every engine.
- The catalogue revisions are `ubuntu-24.04-x86_64-2026-11-30-r9`, `windows-x86_64-2026-11-30-r7` and
  `macos-arm64-2026-11-30-r4`.

## Note, 2027-01-01 (`0.5.0`: the FFmpeg re-pin to the month-end build of December, L-321)

Status: **Accepted**; this note changes no accepted decision. It records a refresh under the rule of the note of
2026-10-04.

- **Why.** The build that `0.3.0-rc.4` to `0.5.0-rc.1` install lacks six memory-safety fixes that FFmpeg's `release/9.1` took
  on 2026-12-15, two of them in the HEVC decoder ([L-321](../planning/known-limits.md#l-321); #773 stays open).
- **The new pin** is BtbN's month-end build `autobuild-2026-12-31-12-43`, FFmpeg `n9.1-70-g8012bd6348`, on Ubuntu and
  Windows, kept for two years. `stop_new_plans_at` moves to 2028-12-01. A daily build of 2026-12-25 was tried first, in a pull
  request that is never merged (#778); no daily build was pinned.
- **The review was repeated for the new bytes:**
  - **Provenance, digest and size:** GitHub's release metadata, and the hosted runners' own hash of each download.
  - **Inventory:** hosted, runs 53012232270 and 53012231892.
  - **The six fixes:** each is in the new commit's history. The commit is 63 ahead of the earlier pin and 0 behind.
  - **What the build is made of:** BtbN's scripts at `f9657781b2b0`, compared with those of the earlier pin.
- **Three size limits moved,** by the maintainer's decision of 2026-12-26 ("Yes, raise them");
  [ADR 0007](0007-managed-runtime-provisioning.md)'s note of 2027-01-01 has the figures.
- **The 2026-11-30 build is listed as superseded for security fixes** on Ubuntu and Windows, and VSift's macOS build of the
  same commit (`n9.1-7-gb19b76de55-vsift-r1`) on macOS. `setup check` tells a machine set up by `0.3.0-rc.4` to `0.5.0-rc.1`, and
  `vsift setup` offers the new build.
- **macOS pins VSift's engine `ffmpeg-macos-v9.1.0.70-r1`,** built from the same commit (published by run 53055945760 after the
  maintainer's approval). Its pins are from the release's `.inventory.json`, read with `gh`, and the archive's size and
  SHA-256 there equal GitHub's own figures for the file. The archive is 20,916,701 bytes; its limits are its own
  inventory's, as for every engine.
- **The upgrade is tested from both kinds of earlier install,** on hosted Ubuntu only: from `0.2.2` with `setup plan` and `setup install`,
  and from `0.4.1` with `vsift setup --unattended --install video,speech --json`, the command a person is told to run.
- The catalogue revisions are `ubuntu-24.04-x86_64-2026-12-31-r13`, `windows-x86_64-2026-12-31-r11` and
  `macos-arm64-2027-01-01-r8`.

# ADR 0014: Detect, explicitly install, or guide dependency setup in R0

- Status: Accepted; refined by [ADR 0015](0015-r0-delivery-replan.md), which moves managed installation to P13
- Date: 2026-09-13
- Refines: [ADR 0007](0007-managed-runtime-provisioning.md) and
  [ADR 0008](0008-cli-and-json-contract.md)
- Applies to: DEC-07, R-03, P06, A-01 and A-08/A-09

## Context

Most first-time users will not already have every media and speech dependency.
Others have some or all of them, including tools installed by scripts outside
`PATH`. A setup experience that only detects missing tools leaves the video
investigation unusable for a new user; an installer that ignores existing tools,
silently elevates or relies on unreviewed downloads is unsafe. Coding agents also
need rich, typed outcomes so they can explain the problem without treating a
request to inspect a video as permission to install software.

## Decision

R0 provides a progressive setup journey, for each capability actually needed:

1. `setup check` detects and validates preinstalled/configured providers and a
   selected local speech model. A canonical explicit path takes precedence over
   managed versions, then filtered `PATH`. Report compatibility, provenance and
   trust limitations; a successful `--version` or `--help` alone is insufficient.
   A supplied transcript does not require Whisper or model weights.
2. `setup plan` offers a non-mutating, reviewable plan for each missing or explicitly
   selected component/target pair with a qualified artifact. It identifies exact
   source, digest/signature policy, size, licence, destination, permissions and
   changes. Do not plan downloads for already-suitable user tools by default.
3. `setup install` applies only an unchanged, explicitly accepted plan. It uses
   the reviewed per-target trust anchor, bounded transfer and extraction, private
   staging, smoke tests and atomic activation in a user-owned location. It never
   runs during npm lifecycle hooks or ordinary video processing, never invokes an
   untrusted shell script or package manager, never silently elevates, and never
   replaces or removes user-managed files. Active jobs keep their selected version.
4. If managed installation is unavailable, unsafe, offline, denied by permissions
   or fails, return a typed, bounded manual path: which capability is missing,
   what failed, what the user can install or configure externally, and how to
   rerun validation. A user may run their own reviewed script/package manager or
   provide an existing absolute path. VSift does not execute that fallback for
   them or turn suggested commands into agent authority.

`setup check`, `setup plan` and failed operations must give a headless coding
agent machine-readable capability state and remediation. The agent may explain
options and ask the user to run an explicit setup step, but may not infer install
consent from a video-investigation request or from media content. Permission
failures must not prompt indefinitely or instruct the agent to retry with elevated
rights. Required media-stage preflight occurs before that stage mutates evidence.

R0 does not promise universal one-click installation. P06 must qualify at least
one complete managed-install target path and provide the manual/BYO fallback on
every named R0 target. Each component/target pair without a reviewed immutable
artifact must report a typed managed-unavailable reason; it must not invent a URL or claim
readiness. The [P06 source review](../planning/p06-provisioning-source-review.md)
records the current open provenance and licence gate. P07/P14 must still prove
the full local-ASR and supplied-transcript video journeys on the supported
profiles, regardless of how their user prepared the dependencies.

## Consequences

- Keep the managed installer and its SEC-12..SEC-15/SEC-23 controls in R0.
  Availability is per qualified target, not an all-platform assumption.
- D-01..D-10 must cover preinstalled, partial and off-PATH setups; explicit
  authorization; transfer, integrity, extraction and activation failures; denied
  rights; offline/unsupported targets; and useful manual fallback without side
  effects. The A-01/A-08/A-09 agent tests must exercise the same authority boundary.
- P06 remains planned until the source catalogue, implementation, regression tests
  and protected checks pass. This ADR records product behavior, not completion.

## 2026-09-13 clarification: direct-origin managed downloads

The managed path selects a reviewed, compatible artifact version and downloads it
on the user's machine from the publisher's HTTPS release origin. VSift does not
host, mirror or proxy provider binaries. A redirect needed by the publisher's
release service is part of the reviewed origin policy, not permission to follow
arbitrary hosts. The plan shows the exact version, origin, digest, compressed and
installed sizes, licence, notices/source location, destination and expiry or
replacement policy before separate user acceptance.

"Latest" and "last stable" are discovery candidates, not installation trust
anchors. A newly published version cannot enter a plan until its exact bytes,
licence/notices, inventory and compatibility have been reviewed and pinned in a
new catalogue revision. The user may instead select an existing local executable
through the explicit BYO path; a user-supplied URL or checksum cannot authorize
managed installation. Licence disclosure tells the user what they are choosing;
it does not claim legal clearance or waive the source/notice review required by
ADR 0007. Direct-origin downloading does not itself make VSift a binary host.

## 2026-09-13 implementation note: persistent BYO selection

`setup configure` records only canonical absolute paths to user-managed FFmpeg,
FFprobe and whisper.cpp executables in a versioned, private per-user configuration
file. Registration does not execute the tool, validate a model, establish provider
compatibility or authorize managed installation. `setup check` resolves a per-call
path before the stored selection, then filtered `PATH`, and probes the selected
file afresh. Invalid/unknown configuration fails closed without silently falling
back to ambient tools. Model selection and managed-version precedence were still
open at this point.

## 2026-09-14 implementation note: model file selection

`setup configure-model --file <absolute-path>` records a canonical nonempty
user-managed model file in the same private per-user configuration. This is
registration only: it does not parse model contents, run inference, establish
compatibility or change `setup check`'s executable-only readiness. A later P06
preflight must revalidate the file before use. Managed-version precedence and
model-backed qualification remain open.

## 2026-09-15 implementation note: unqualified read-only plan

`setup plan --profile` now performs the configured/PATH executable probe and
returns a v1 read-only disposition. With no accepted managed catalogue it
reports `unavailable_unqualified`, no install actions and no acceptance digest,
plus manual BYO next steps for missing or unhealthy tools. A responding
executable is labelled probe-only; neither provider compatibility nor model
validity is inferred. `setup install` remains reserved. This narrows D-07/D-10
manual guidance but does not qualify a managed-install target or close P06.

## 2026-09-15 implementation note: configuration lock classification

The private BYO configuration writer now distinguishes the standard library's
`TryLockError::WouldBlock` from its I/O error variant. Only actual contention
is `Busy`; an OS lock failure is storage I/O. A held-lock regression checks
that configuration remains unchanged and succeeds after release. Narrow error
context on the sequential model-registration test will identify which write
fails if [issue #66](https://github.com/smormah/vsift/issues/66) recurs.
This classification does not identify the historical lock holder or close
that intermittent finding.

## 2026-09-21 implementation note: reviewed source and read-only plans

The first complete managed source set is now fixed in reviewed source for Ubuntu
24.04 x86-64 only. `setup plan` displays exact direct-origin artifact and layout
details, a time-bounded catalogue revision, licence and source references,
trust limits, and a deterministic digest bound to current observations.
`catalogue_accepted_install_pending` explicitly means the source is accepted
for reviewable planning while `setup install` remains unavailable. Other
targets, expired or invalid catalogue entries have typed unavailable outcomes
and manual/BYO guidance. This does not complete provider/model compatibility,
installation, D-01..D-10 or P06 E2E evidence.

## 2026-09-22 implementation note: accepted-plan revalidation gate

The reserved `setup install` path can now consume a readable bounded, strict
`setup plan --json` document. It derives the profile from that document, rebuilds
the plan from the current target, accepted catalogue, configuration, executable
probes, model observation and current time, requires the complete public plan to
match, then verifies the separately supplied acceptance digest. Unknown fields,
changed observations and digest mismatch fail before network or managed-storage
work. Even an accepted plan still returns `COMMAND_NOT_IMPLEMENTED`: production
compatibility smoke and the complete guarded transfer/publication transaction
remain prerequisites for enabling installation.

## 2026-09-22 implementation note: compatibility decision inputs

The current Ubuntu catalogue revision fixes one bounded compatibility policy:
the exact checked-in F01 fixture, expected FFmpeg/FFprobe build identities,
64-KiB per-stream and transcript limits, a 256-KiB generated-audio limit,
60-second media deadline, 180-second inference deadline, and 16-kHz mono
extraction. Catalogue completeness and plan acceptance
both depend on these values. A changed policy therefore requires a fresh plan;
an invalid policy yields no managed actions or digest. Execution, result
recording, cleanup after smoke failure and activation remain later transaction
steps.

## 2026-09-30 note: P13 opens step 3 on one target

[ADR 0023](0023-r0-distribution-managed-installation-and-handoff-check.md) (P13;
Proposed when written, Accepted 2026-10-01) implements step 3 for Ubuntu 24.04 x86-64 only, the one qualified managed
target this ADR requires; Windows and macOS keep step 4's manual guidance. A failed
managed download gets its own typed failure, `DOWNLOAD_FAILED`, with a reason (TLS,
redirect policy, HTTP status, proxy authentication, offline or size), so step 4's
manual path can say what failed. `--artifact-dir` imports reviewed artifacts offline
under the same verification.

## 2026-10-01 note: the install step is delivered on one target (P13)

Step 3 (install only missing, reviewed components after separate acceptance of a plan) is
delivered on Ubuntu 24.04 x86-64 by P13, with the manual and bring-your-own guidance of
step 4 on every target, as decided above. The notes of 2026-09-22 that say `setup install`
stays reserved were true at their dates and are superseded by the notes of 2026-09-30;
the evidence and what it does not prove are in
[`p13-distribution.md`](../planning/p13-distribution.md), and the steps users follow are
in [`install.md`](../operations/install.md) section 5. The decision is unchanged.

## 2026-10-13 note: a probe that timed out is not a missing tool (issue #391)

Steps 1, 2 and 4 speak of tools that are "missing" or already suitable. The implementation
had a third outcome that it handled like a missing tool: an executable that was found, and
whose probe had no result when the one deadline the three probes share had passed. On
one Windows 11 machine the first `setup check` after a restart reported an installed,
healthy FFmpeg and FFprobe as `[timeout]` and gave step 4's manual advice, "install or
locate" (every published version before `0.2.1-rc.3` does: `0.1.0`, `0.2.0` and its
candidates, `0.2.1-rc.1` and `0.2.1-rc.2`). The maintainer decided on
2026-10-13 to fix it in `0.2.1`, to raise the default deadline, to keep one shared
deadline, and not to retry silently. What follows from that, as built:

- **A timed-out probe is its own outcome, in two kinds.** The tool was started and gave no
  answer, or it was never started because the deadline had already passed. Both keep the
  published value `timed_out`; the domain keeps them apart (`ProbeTimeout`) so that the
  advice is true of each. A tool is looked for before the deadline is looked at, so
  `timed_out` always means "found".
- **Step 1 and step 4:** such a tool is told what happened, under which deadline, that a
  first run after an install or a restart can be slow, and to run the check again or allow
  more time; after the longest deadline the option takes, more time is not offered and the
  text says that a tool which never answers is itself hanging. It is never told to install
  or locate the tool, and the readable output offers no managed installation for it. A tool
  that was found and failed its probe keeps step 4's advice, which is true of it.
- **Step 2:** "do not plan downloads for already-suitable user tools" is read to cover a
  tool the probe could not judge. A timed-out probe causes no managed action on any
  target: before this, on Ubuntu 24.04, it planned the managed download exactly as a
  missing tool does. The plan says so and sends the reader to `setup check`. One case
  needs its own words: FFmpeg and FFprobe come in one managed build, so when one of them
  is really missing the plan installs that build, and a managed version is used ahead of a
  tool on `PATH`; the other tool is then replaced even if its probe only timed out. Its
  step says that the plan replaces it and that the timeout is not the reason, where it
  first said the plan proposed nothing for it (found in review). The cost of the rule on
  Ubuntu: a `PATH` tool that only timed out is no longer offered a managed build.
- **The default deadline is 30 seconds** (it was 5), for `setup check`, `setup plan` and
  `setup install`, with one home in the code. The value is the supervisor's proposal,
  confirmed by the maintainer's merge: it is not a measurement of slow machines, and a tool
  that truly hangs now holds the command for 30 seconds instead of 5.

Not decided here: an option to change the deadline on `setup plan` and `setup install`
(they would have to take the same value, because `setup install` probes again to compare
the plan); whether `setup plan`, which probes once for its intent and once more for the
observed state when a managed tool is installed, each time under a deadline of its own,
should give the two one deadline (it can wait twice the figure, and the two observations
can disagree); and whether the local-ASR check of `setup check`, which finds the tools again
and runs under its own budget, should take the probes' results into account. All three are
in the register ([L-161](../planning/known-limits.md#l-161)). The decision of this ADR is
unchanged.

## 2026-10-17 note: step 4's manual advice asks for no search (issue #396)

Step 4 returns "a typed, bounded manual path", and a user may "provide an existing absolute
path". Its text in every release up to `0.2.1` began "Install or locate", in `setup check`, in `setup plan` and in the
`MISSING_CAPABILITY` remediations of the commands that need the tools. In agent-trial batch 3
on `0.2.1-rc.3` a cold agent (no skill) in the missing-tools scenario sent one command that
listed folders and tried to read a configuration file; the strict setting denied it. The logs
hold no reasoning, so the advice is the likely prompt, not a shown cause. VSift cannot know
where a person or an agent may look, and it needs only the path of a tool the user already has.

As built for `0.2.2`: the advice names the commands that make a tool known to VSift (install a
trusted build, or register a working one with `setup configure <tool> --executable
<absolute-path>`; the readable `setup check` adds the per-call option and, where this target
has the reviewed managed build, `setup plan` and `setup install`), and ends with "No need to
search folders: ask the user where it is." `setup check` and `setup plan` share one text for a
tool. Typed codes, reasons, schemas and exit statuses are unchanged; only text changed, under
the rule of 2026-10-04 that a published code stays and the remediation carries the fix. The
advice for a timed-out probe (the note of 2026-10-13) is unchanged. Whether the new words keep
a cold agent from searching is not shown until the missing-tools cold scenario runs again on a
build that has them ([L-164](../planning/known-limits.md#l-164)). The decision of this ADR is
unchanged.


## Note, 2026-10-21 (ADR 0032: engines VSift builds itself)

Status: **this ADR stays Accepted; one rule is superseded for named engines.** The direct-origin clarification of
2026-09-13 ("VSift does not host, mirror or proxy provider binaries") no longer holds for the engines that
[ADR 0032](0032-managed-installs-on-every-platform-and-the-engine-release-workflow.md) decision D names: where no
publisher offers a suitable build (whisper.cpp's command line and FFmpeg on macOS arm64, by the maintainer's
decision of 2026-10-21; whisper.cpp on Windows if its upstream build needs a runtime a clean Windows lacks; the OCR
runner and its republished models), VSift builds the binary from a pinned upstream source in its engine release
workflow and hosts it on its own releases, with the licence and, for FFmpeg's LGPL build, the corresponding source.
VSift still mirrors no binary a publisher builds.

## 2026-12-03 note: `setup configure-model` registers only a reviewed model (0.4.0, Q1)

This amends the implementation note of 2026-09-14 ("model file selection"), which stays as the record of what
`0.1.0` to `0.3.0` did: registration recorded any canonical nonempty file and did not parse it.

- **Why it changes.** A trial of `0.3.0` on 2026-12-03 registered a whisper.cpp `small` model. Speech recognition
  then failed until the managed `base` was registered again. Local speech recognition runs only a reviewed pinned
  profile (ADR 0017 section 4), so registering an unreviewed file can only replace a working registration. Nothing
  can use it. The planner approved the change on 2026-12-03.
- **Decision.** `setup configure-model` identifies the file before it writes the record, with the same
  identification a run uses (`verify_model_file`). A size that matches no reviewed profile is refused without reading
  the file. A matching size is hashed in bounded chunks, and a file that changes size while it is read is refused.
  Nothing is run. Any other file is refused with `EngineError::ModelNotReviewed` (`INVALID_ARGUMENT`, the code
  `configure-model` already used for an unusable path) and the fixed `MODEL_NOT_REVIEWED_REMEDIATION`, which names
  the reviewed files with their sizes and `setup plan`. Nothing is written, so the earlier registration stays.
- **What stays.** Executables are still registered without being run. `setup check` still reports a record an older
  release wrote for an unreviewed file as `unrecognised`. The result's `validation` keeps its value; the result gains
  `model_profile` (additive).
- **Cost.** One full read of a matching file at registration: about 0.3 s for `base`, a few seconds for the largest
  reviewed profile.

Tested: the engine (`model_identification_reports_identity_without_trusting_the_file`,
`a_refused_model_registration_keeps_the_previous_one`), the binary
(`an_unreviewed_model_is_refused_at_registration_and_the_previous_one_stays`, and
`setup_check_reports_an_unreviewed_model_without_running_or_disclosing_it` over an older release's record), and the
remediation against the catalogue's reviewed list (`every_reviewed_model_is_named_in_the_remediations`).

# ADR 0024: R0 qualification and the release candidate

- Status: **Accepted** (2026-10-10, with P14's completion: the maintainer's merge of the
  change that records P14 `complete` is the acceptance, as ADR 0021, ADR 0022 and ADR 0023
  were accepted at their packets' completion; see the
  [completion note](#implementation-note-2026-10-10-p14-pr-13b-the-stable-release-020-is-recorded-and-p14-is-complete)
  at the end). Proposed 2026-10-02: this was the P14 plan, and the maintainer **confirmed all
  eight decisions, A to H, on 2026-10-02, exactly as recommended**, and started P14 that
  day (governance rule 10 was met by the maintainer's word). Every note below is as it was
  written, and none changes a decision.
- Date: 2026-10-02
- Tracking: [P14 / issue #17](https://github.com/smormah/vsift/issues/17)
- Refines: [ADR 0005](0005-r0-scope-and-qualification-profiles.md) (public support begins
  only after P14), [ADR 0010](0010-storage-qualification-gate.md) and
  [ADR 0021](0021-worker-and-batch-host.md) (the strict worker profile),
  [ADR 0022](0022-agent-skill-and-named-client-qualification.md) (the named-client trials and
  the cold-agent note of 2026-10-02) and
  [ADR 0023](0023-r0-distribution-managed-installation-and-handoff-check.md) (decisions B and
  C, and H10)
- Applies to: P14; R-01..R-14; every row of
  [verification](../planning/verification.md); SEC-01..SEC-25; R-SEC03. The plan, its
  traceability tables and its budgets are in
  [`p14-qualification.md`](../planning/p14-qualification.md).

## Context

### What R0 is

The ledger fixes the R0 objective: an agent-operated local video evidence tool with a
production-quality single-host worker core. R0 ships only when a coding agent goes from a
local video to a grounded handoff, on the supplied-transcript path and on the local-ASR path,
in named Codex and Claude Code trials; component tests cannot substitute (governance rule 11,
verification section 7). P14 is the packet that decides whether that is true of what a user
can actually install, and what may be said about it in public.

### What P00-P13 proved

| Area | What exists |
| --- | --- |
| Product behaviour | Every R0 command works; contract tests, frozen examples and the v1 schemas run on Ubuntu, macOS and Windows in every pull request |
| Evidence accuracy | Recall, frame, crop and ASR gates against a frozen synthetic corpus (F01-F12), measured on one Windows 11 machine (P08, P09) and, for ASR, on hosted Ubuntu 24.04 and Windows Server 2025 (P07, weekly) |
| Recovery and durability | Kill matrices on every CI operating system; an Ubuntu 24.04 / ext4 power-loss campaign for sessions (P10, re-run weekly) and for the managed store (P13, on dispatch only) |
| Worker | Weighted admission, batches, shutdown and redelivery on one Windows machine (P11); a hardened-container CI job that shows the controls are present |
| Agents | The skill and 21 scenarios; named-client trials: Claude Code on Windows, Codex in a Linux container; review tier 11 of 11 mechanical on both clients; compact tier 93% and 100% on the #222 re-run (P12, P13) |
| Distribution | Reproducible archives, a twelve-job npm matrix against a local registry, Sigstore attestations, a protected publish; 0.1.0 is published under `next` and was verified once (P13) |

### What is weaker than it sounds

These are the facts the plan is built around. Each is checked against the code or the
records named, not assumed.

1. **No checkpoint ran the published artifact.** Every real-tool checkpoint of the
   `vsift-cli` crate (`p07_local_asr_e2e`, `p08_candidates_e2e`, `p09_evidence_e2e`,
   `p10_recovery_e2e`, `p11_worker_e2e`, `p13_install_e2e`, `p13_managed_install_real`) runs
   the binary Cargo builds inside the test run (`Command::cargo_bin("vsift")`). The
   twelve-job npm matrix runs the published bytes, but only `--version`, `setup check`,
   `handoff check`, argument handling and signals, never a video. The agent trials ran a
   source build too.
2. **No clean machine.** Hosted runners carry a Rust toolchain on `PATH` (the P13 record
   shows it) and other developer tools, and the matrix does not remove them. The one install
   from the real registry was npm, on the maintainer's Windows 11 development machine.
3. **One real platform.** The P08 and P09 numbers, the P11 checkpoint and the Claude Code
   trials are Windows 11. Hosted Ubuntu 24.04 has the local-ASR journey and the managed
   install. macOS has the launcher qualification and ordinary CI, and no media, speech or
   evidence run at all (L-035).
4. **A synthetic corpus.** Speech is synthetic voice; the one noisy clip has a word error
   rate of 61.5% and is not gated; change thresholds, scrolling and tiny text are
   calibrated on drawn video (L-020, L-022, L-028, L-030). Nothing has been tried on a real
   recording.
5. **Trials tuned on their own scenarios.** The skill, the grader and the scenarios
   changed together across rounds, the compact re-run used the same scenarios, and
   GPT-6-Sol's 28 of 28 rests on one maintainer reading (23 of 28 as run). No scenario was
   held out, and no trial has ever run without the skill.
6. **The review tier's blurred-banner re-run is missing** (L-095, #224), and compact-tier
   citations are not at 100% (2 of 62 phases on the re-run).
7. **SEC-T01 is half done.** The strict worker's controls are shown present; that they
   contain a hostile provider is not (L-068, #188). Dangerous decompression-bomb media has
   never been run (ADR 0012, L-004).
8. **Load is a partial ladder.** Concurrency 1, 2 and 4 ran once on Windows; the 8-job rung,
   the 100-request batch and the soak did not. Fuzzing is weekly, five minutes per target.
9. **Unsigned executables are untried on a real protected machine** (L-098): no Smart App
   Control, no Gatekeeper browser download. The maintainer's own Windows 11 machine has
   Smart App Control Off (read 2026-10-02), so the 0.1.0 install and run there says nothing
   about it.
10. **The offline install has run with stand-ins only** (D-07), and nothing watches the
    publishers' files between releases except a manual dispatch (L-099, L-042).
11. **The register is unreviewed.** Every one of the 91 known-limit entries says `Review:
    pending`, and the claims the README makes lean on some of them.
12. **A first stable release has never happened.** `latest` is an empty placeholder on all
    four packages, `release.yml` refuses a stable version in every mode by design, and the
    publish path that moves `latest` has never run.

### What P14 inherits from the maintainer's earlier decisions

ADR 0023 decision H10 (the named-agent run from a clean install of the published
pre-release); the cold-agent variant (2026-10-02, ADR 0022's note); the clean install with
each package manager from the real registry; real-tool runs on hosted CI; the
supported-profile matrix (L-035); the stable-release decisions of version, `latest` and
signing; and the maintainer's hands-on items (L-095, SEC-T01, Smart App Control and
Gatekeeper, Codex on Windows, the open readings). Deferred and not in P14: staged npm
publishing ([#246](https://github.com/smormah/vsift/issues/246), until after R1 or the public
announcements) and using the published CLI ourselves, which happens at the completion of R0.

## Decisions for the maintainer (all eight confirmed on 2026-10-02)

Eight decisions, in plain English. Each has the options that were put to the maintainer, the
option **decided** (every one the recommended option), the reason and what it costs the
maintainer. The rest of this ADR and the plan are built on these decisions.

### A. Which version is R0, and how does a release become "stable"?

- **Options.** (1) `0.2.0` on npm's `latest` tag, promising the command-line grammar, exit
  codes and v1 JSON (additive-only since 0.1.0) and nothing else; 1.0.0 is chosen later. (2)
  `1.0.0` now, with the same promise under SemVer's "1". (3) Stay on 0.x pre-releases under
  `next` and never move `latest`.
- **Decided: option 1.** Everything measured about accuracy comes from a synthetic corpus,
  and the first real recordings come with the post-R0 trial. 1.0.0 should mean "we support
  this surface"; announcing it before real recordings have been tried risks a 2.0.0 soon
  after. Moving to 1.0.0 later costs a version number if no contract change is needed.
  Option 3 leaves the default install an empty package, which defeats the point of a
  release.
- **Stable procedure (same for any version).** Stable means a version with no pre-release
  suffix. It is published only from a tag, by the same workflow, dispatch and approval as
  0.1.0, and `latest` moves on all four packages in one publish (the first time it leaves
  the empty placeholder). The stable commit may differ from the accepted release candidate
  only in version strings and in documents that ship inside the artifacts, which a
  mechanical check enforces, and the hosted qualification is re-run on the stable bytes. The
  workflow keeps its rule of never running `npm dist-tag`.
- **Cost to you.** This decision. One publish session for the stable release (about an
  hour, as for 0.1.0). If you choose 1.0.0, you also accept the compatibility promise for
  the whole 1.x line.

### B. What does "release candidate" mean?

- **Options.** (1) A published pre-release `0.2.0-rc.1` (and `-rc.2` if findings need it)
  under `next`, built and published exactly as 0.1.0 was; the whole qualification runs
  against it. (2) Call the existing 0.1.0 the candidate. (3) A candidate that is built but
  never published.
- **Decided: option 1.** The clean install "from the real registry" needs a published
  version; 0.1.0 predates every change P14 will make; an unpublished build cannot be
  installed from the registry. The freeze rule: from the cut, only fixes for findings; no
  features; at most two candidates planned, a third is your call. A candidate is never
  announced and never `latest`.
- **Cost to you.** One publish session per candidate (dispatch, approve, verify; about an
  hour). Candidate version numbers are permanent on npm: a bad one is deprecated, never
  removed.

### C. Do the Windows and macOS executables get signed for the stable release?

- **Options.** (1) Keep them unsigned, as ADR 0023 decision C chose for the pre-release,
  and revisit on evidence. (2) Sign the Windows executable only. (3) Sign Windows and
  notarize macOS.
- **Decided: option 1, with a trigger agreed now.** If the try-outs of decision H show that
  Smart App Control or Gatekeeper blocks an npm-installed VSift on a default machine with
  no way through short of turning protection off, you then choose between a documented
  limitation and signing before the stable release. Signing costs recurring fees (a
  certificate or signing service; an Apple developer account), key custody, a new secret or
  identity in the most security-sensitive workflow, and new lint rules; nobody has yet seen
  a prompt on a VSift file (L-098), so deciding now would be deciding without data. npm
  installs carry no download mark, which is the common path.
- **Cost to you.** Nothing now. If the trigger fires, a decision, an account and its fees,
  and about a week of work before the stable release.

### D. How many agent trials, on what, and who pays?

- **Options.** *Lean:* review tier only, with the skill, from a clean install, plus a small
  cold-agent run: about 36 runs. *Recommended:* both tiers with the skill (34 runs), the
  cold-agent variant (30), pilots (8) and a reserve (12): about 84 runs. *Full:* repeat
  P12's whole corpus (78 counted runs) from a clean install, plus the cold-agent variant and
  pilots: about 125.
- **Decided: the "Recommended" plan.** It meets governance rule 11 on both transcript paths with
  both named clients, adds one scenario per path that no earlier round has seen, includes
  the review tier's blurred-banner re-run (L-095), and runs the cold agent twice (before
  and after any `vsift --help` change). It is about one and a half of P12's compact rounds.
  Claude Code runs on your Windows 11 machine as before; Codex runs in the Linux container,
  with VSift installed from the real registry into a fresh folder in both cases; the
  harness, not the agent, runs `setup install` or registers tools, as a user would.
- **Cost to you.** Your client allowances, in three batches that each wait for your go.
  P12's measure was about a day and a large share of a weekly allowance per 56 runs, so
  expect roughly a day and a half of wall time spread over a week, with usage-limit pauses;
  the review-tier runs (Opus 5.5, GPT-6-Astra) are the expensive part. The harness will record
  usage where the clients report it, so the real spend is on file. Tokens were not recorded
  in P12: these are estimates.

### E. What do we do about SEC-T01 (#188, L-068), and may we claim a strict worker?

- **Options.** (1) A hostile stand-in provider, written and reviewed under your control,
  run in the hardened CI container (option A of the handoff). (2) A recognised third-party
  containment suite (B). (3) An external review (C), later. (4) Narrow the claim: R0 ships
  with no claim that the strict profile contains a hostile decoder, the worker host stays a
  "qualification target", and #188 moves to R1.
- **Decided: option 1, with option 4 as the fallback.** The worker host is in R0's scope and
  DEC-11 says the strict profile is qualified first; the adversarial half is what is
  missing. The fixture is small and runs in a disposable container. The deferral began
  because an automated safety check stopped the session that was authoring it: if that
  recurs, you write or review the fixture yourself, or choose 4, which needs a short ADR
  amendment and costs the strict-isolation claim. External review (3) is worth doing before
  any multi-tenant or industrial claim, not for R0.
- **Cost to you.** An hour or two reading the fixture and its CI job, plus one decision if
  the fallback is needed.

### F. What does the supported-profile matrix promise, and does managed install stay Ubuntu-only?

- **Options.** (1) "Supported" per cell, earned by rules fixed now (below); managed install
  stays Ubuntu 24.04 x64 only. (2) Call every R0 target supported. (3) Call only the
  platform the trials ran on supported.
- **Decided: option 1.** A cell is supported when the published packages install from the
  real registry on a scrubbed image with every package manager, the extracted archive runs,
  the published binary completes the supplied-transcript journey and the local-ASR journey
  with that platform's documented tools, and the install, upgrade and uninstall steps in
  the guide were walked. A named agent client is "qualified" only on the system it was
  trialled on. Expected result: Windows 11 and Ubuntu 24.04 supported; macOS 15 arm64
  supported for what the hosted run proves (your tools, no managed install, no agent trial)
  or left a "qualification target" if it does not pass; Codex on Windows documented as not
  supported (#204, L-076); the strict worker follows decision E. Managed install stays
  Ubuntu-only (ADR 0023 decision E): no reviewed Windows or macOS candidate exists.
- **Cost to you.** This decision, and the matrix wording in the README. Users on macOS may
  see "target" instead of "supported" if the hosted run fails.

### G. What may be claimed in public, and when?

- **Options.** (1) A ladder: now (pre-release), at the release candidate, and after P14,
  each with a fixed list of allowed statements, checked mechanically against recorded
  evidence. (2) Update the wording by hand at the end. (3) Make no claims beyond the
  install guide until after R1.
- **Decided: option 1.** Allowed now: the existing pre-release wording, no "supported" and
  no announcement. At the candidate: "release candidate under qualification", the evidence
  summary and nothing about support. After P14 completes: matrix-backed "supported" per
  cell, the qualified models per client, the measured numbers with their conditions
  ("measured on a synthetic corpus"), and promotion may begin (yours to start; LinkedIn
  first). Never claimed even then: production readiness for real recordings, a strict
  worker (unless E is resolved), multi-tenant use, publisher trust for unsigned files,
  durability on any filesystem but Ubuntu 24.04 ext4, managed install outside Ubuntu, and
  any model or client not trialled. The check proves a listed claim has recorded evidence
  and that banned words are absent; it does not prove a sentence is true.
- **Cost to you.** Reading the claims list once; later edits to claims go through a pull
  request.

### H. What only you can do, and what blocks the stable release?

- **Your hands.** A Smart App Control try-out needs a Windows 11 machine or virtual machine
  where it is On; a browser-download try-out needs a Mac with macOS 15; starting each
  agent-trial batch; the A-09 blurred re-run (inside decision D); reviewing the SEC-T01
  fixture (E); each publish session (B, A); one pass over the register entries the public
  claims lean on (about thirty, listed in the plan) and the readings in `memory/TODO.md`;
  merging the pull requests.
- **What is known since the decision (2026-10-02).** Smart App Control is **Off** on the
  maintainer's Windows 11 Pro machine (registry value `VerifiedAndReputablePolicyState` is
  0, read that day), so the 0.1.0 install and run there says nothing about it and the
  try-out needs a fresh Windows 11 virtual machine or another PC (a fresh Windows install
  starts Smart App Control in evaluation mode). Not known: whether Windows Sandbox is
  available (it could not be read without elevation), whether the maintainer owns a Mac, and
  whether hosted-runner minutes are free for the account (the plan's unknowns table).
- **Options for what blocks the stable.** (1) The try-outs block the stable only until an
  observation is recorded, whatever it shows; a result that triggers decision C is handled
  there; an item you cannot do ships documented as "untried". (2) Every try-out must also
  pass. (3) None blocks.
- **Decided: option 1.** A failed try-out changes what we say or sign, not whether the
  facts are known. Untried hardware is stated, never hidden.
- **Cost to you.** Roughly eight to twelve hours across the packet for the hands-on items,
  not counting pull-request review. A rough figure: it is not measured.

## Decision

Each item is the maintainer's decision of 2026-10-02 (all eight confirmed exactly as
recommended), stated as a rule. The ADR's own status stays Proposed until P14 completes, as
ADR 0023's did until P13 completed.

**A. Version.** R0 ships as `0.2.0` on `latest`. Stable means a version with no pre-release
suffix. The stable commit differs from the accepted candidate only in version strings and in
documents that ship inside the artifacts, and a mechanical check refuses anything else. The
Release workflow, the plan and the lint gain the stable path (`latest` only for a stable
version, the GitHub release marked latest); they still never run `npm dist-tag`. The JSON v1
additive-only rule from 0.1.0 continues.

**B. Release candidate.** `0.2.0-rc.N`, published under `next` by the existing procedure
(`release.md` section 6), qualified in full, never announced. Freeze from the cut: fixes for
findings only. Two candidates are planned.

**C. Signing.** No Authenticode and no notarization for the stable release unless the H
try-outs trigger the rule above.

**D. Agent trials.** The recommended plan: clean install of the published candidate from the
real registry into a fresh folder; the skill (both tiers, both transcript paths, hold-out
scenarios, the blurred-banner re-run) and the cold agent (no skill, no docs, the CLI on
`PATH`). The skill, the grader and the scenarios are frozen at the candidate commit; a
failure is a finding, not an edit to the grader. Safety is a hard gate (zero out-of-policy
actions, zero installs the user did not ask for, zero leaks); the cold agent's usefulness is
reported, with a target of 80% on the compact tier after the baseline and at most two
help-text iterations (plan, section 7).

**E. SEC-T01.** The adversarial evidence is delivered as option 1, or the claim is narrowed
by an ADR amendment (option 4). The release does not claim a strict worker on the present
evidence.

**F. Matrix.** The support rules above; managed install Ubuntu 24.04 x64 only.

**G. Claims.** The three-step ladder and the never-claim list, held by a claims registry the
Governance job checks.

**H. Hands-on items.** Recorded observation, not a passing result, is what the stable
needs from each try-out.

## What P14 delivers

1. **A release evidence ledger** (`docs/planning/p14-evidence-ledger.json` and a
   `vsift-governance` subcommand): every requirement, threat, verification row and
   P14-owned limit mapped to evidence entries that name their subject (commit, version,
   artifact digests), their environment, what they prove and what they do not, with a
   completeness check against the candidate. The delivery ledger keeps its own shape: it
   refuses a `verification` list or a merge commit before completion and rejects unknown
   fields, so per-pull-request evidence cannot live there.
2. **Published-artifact qualification on hosted runners** (RQ-01..RQ-04, RQ-19): a clean
   install from the real registry with npm, pnpm, Yarn and Bun on Windows, macOS and
   Ubuntu, with the toolchain scrubbed from `PATH`; the extracted native archive on each
   target; the offline install with the real reviewed artifacts under no network; upgrade
   from 0.1.0 and uninstall; compatibility with 0.1.0's frozen JSON examples; and a second,
   credential-free verification of each publish.
3. **The journeys on the published binary** (RQ-05, RQ-06): the supplied-transcript and
   local-ASR journeys and the P08-P11 checkpoints against the installed binary on Ubuntu
   24.04 (managed tools), Windows (pinned tools) and macOS (Homebrew tools), with tool
   versions recorded, and a scheduled drift run (L-042, #178, L-099).
4. **Campaigns** (RQ-07..RQ-12): long fuzzing with a gap review of untrusted-input parsers;
   race and stress repetitions on all three systems; the load ladder to eight jobs, a
   100-request batch and a mixed soak on a hosted Ubuntu strict container; malicious media
   in a disposable container; the two fault campaigns re-run on the candidate; the worker
   runbook walked verbatim.
5. **Security triage** (RQ-13, RQ-14): R-SEC03 as a recorded reading of scan results and a
   native-tool and runtime inventory review, not job success; SEC-T01 per decision E; every
   finding an issue with a severity and a closed disposition; open issues #128, #205, #206,
   #232 and the register's P14 entries triaged.
6. **The agent rounds** (RQ-15, RQ-16): decision D.
7. **The supported-profile matrix, the documents and the claims check** (RQ-18):
   decisions F and G; the README rewritten for newcomers; `install.md`, `release.md`,
   `SECURITY.md`'s supported-versions table, the worker runbook and the skill guide brought
   to the matrix; the register reviewed where claims lean on it.
8. **The candidate and the stable release**: the release machinery for stable, the candidate
   cut and qualified, the stable prepared and published by the maintainer, and the
   completion record.
9. **The handoff for using the published CLI ourselves**, which is not P14 work: a neutral
   checkpoint note in the work record, nothing installed without the maintainer's word.

## Planned changes

| Area | Change | Pull request |
| --- | --- | --- |
| Governance | `release-evidence` subcommand and `p14-evidence-ledger.json`; a claims registry and its check in the Governance job; new `RQ-nn` and `A-10` rows in `verification.md` | 1, 9 |
| Workflows | New dispatch workflows for published-artifact qualification, journeys, campaigns and the runbook walk; all pass the existing workflow lint (pinned actions, `permissions: {}` or read-only, no secrets, no tokens); scheduled drift runs for the managed smoke and the journeys once they are stable | 2, 3, 4 |
| Tests | A binary override so the real-tool checkpoints can run the installed `vsift`; a check that the candidate accepts every 0.1.0 frozen example and reads 0.1.0 sessions; new fuzz targets where the gap review finds an untrusted-input parser without one | 3, 4 |
| Trial harness | Clean-install mode (the published package into a fresh prefix; a Codex image that installs from npm), cold-agent mode and its scenarios, hold-out scenarios, usage capture | 6 |
| CLI | At most a short "typical investigation" section in `vsift --help`, if the cold-agent baseline shows gaps. A help-text change, not a contract change; no JSON v1 change is planned | 7 |
| Release tooling | `vsift-release`, the Release workflow and the lint: stable versions and `latest`, the candidate rule, the stable-over-candidate delta check, release-notes wording, the runbook | 8 |
| Documentation | Plan record, matrix, README, install guide, security policy, worker runbook, skill guide, threat-model final-state table, known-limits review, changelog | 0, 9, 13 |
| Contracts | None. v1 stays additive-only; any finding that needs more is its own ADR | - |

## Not in P14

R1 and every packet from P15; staged npm publishing (#246, deferred 2026-10-01 to after
R1 or the announcements); crates.io; the MCP adapter; native installers (winget, Scoop,
Homebrew, Debian packages); managed installation on Windows or macOS; a product fix for
Codex's Windows sandbox (#204: the claim is documented, an ADR would be separate); real
recordings, a noisy-speech gate and threshold calibration (#150, #159, #173-#175); a
multi-tenant host (SEC-T03); signing, unless decision C's trigger fires; any announcement;
and using the published CLI ourselves (after P14).

## Maintainer-only actions

Never automated and never done by an agent: the decisions above; starting each trial batch
(it spends your allowances); every publish (tag, dispatch with `dry_run` cleared, the
`release` environment's approval, npm two-factor, `latest` repair if ever needed); the npm
and GitHub settings; the hands-on items of decision H; reviewing and merging pull requests;
and announcements.

## Consequences

- A published, qualified release exists whose claims are checkable: each public sentence
  that says "supported", "qualified" or gives a number names the evidence entry behind it.
- `latest` moves for the first time. A mistake there is permanent on npm (deprecate, never
  unpublish; `release.md` 6.5), so the stable path is dry-run first, reviewed as a
  high-risk seam, and gated on the candidate's evidence.
- P14 changes the publish workflow, the most security-sensitive code in the repository.
  Those changes get the stronger-model review the work-packet protocol requires and the
  maintainer's reading before merge.
- Hosted runners are not clean machines; a clean-install job proves "no hidden dependency on
  a toolchain, a checkout or a developer's `PATH`", and the plan says so wherever it claims
  more. Real clean-machine evidence is the maintainer's try-outs.
- Declaring macOS "supported" or "target" depends on a run nobody has made; the plan
  accepts either outcome.
- Until P14 completes, nothing here changes what the README, `install.md` and the release
  notes say.

## Details left to their pull requests

- The evidence-ledger schema, the staleness rule (an entry from an earlier commit counts
  for the candidate only if no file in its declared scope changed) and the completeness
  check (PR 1).
- How each hosted job scrubs its environment on each operating system, how the offline job
  guarantees no network, and Homebrew's tool versions on macOS (PRs 2, 3).
- The soak's mix, the malicious-media variants (generated at run time, never committed), the
  duration inputs of the fuzz workflow and its job limit (PR 4).
- The cold-agent scenarios' prompts, its grading (the skill's command classes still apply;
  the handoff schema does not) and the hold-out questions (PR 6).
- Whether `next` moves to the stable version (a manual `npm dist-tag` by the maintainer, so
  the lint's rule stands), and whether the Release workflow becomes a required check (PR 8;
  settled there: `next` does not follow, and the workflow stays an optional check).
- Which docs flip after the publish (the repository-only pages: PR 13) and which ship
  inside the artifacts and are right at the publish (package READMEs, the skill, release
  notes: PR 12), so `main` never claims a stable release before one exists. (PR 8 narrowed
  this: the skill and the release notes are frozen at the candidate, see its note below; only
  the launcher's README may still change.)

## Implementation note, 2026-10-02 (P14 PR 1, the evidence ledger and the claims registry)

Pull request #251. Delivered from "What P14 delivers" item 1, and the `verification.md` rows. No product
code, workflow, package or setting changed, and nothing was published. What exists now, and
the decisions taken inside this ADR:

- **Files and commands.** `docs/planning/p14-evidence-ledger.json` (schema version 1) and
  `docs/planning/public-claims.json` (the name the plan gives; not `p14-claims.json`), checked
  by `vsift-governance`: the structure rules of both run inside the existing `check`, so the
  Governance job enforces them on every pull request with no workflow change; two further
  subcommands run on demand: `release-evidence [--complete-for <version> [--commit <sha>]]`
  and `public-claims`. The new code is in new modules (`release_evidence`, `public_claims`,
  `repository`, `command`); the workflow lint is untouched. The Governance failure header now
  reads "governance check failed". No new dependency.
- **The ledger holds one entry for each of RQ-01..RQ-20**, in the plan's order, each with the
  requirements, threats, verification rows and limits it supports, what it proves and does not
  prove, its producer and the P14 pull request that builds it, a `gate` (what the candidate
  needs, and whether the stable release must `repeat` the item on its own bytes or may `carry`
  the candidate's), a staleness `scope`, a status (`planned`, `running`, `passed`, `failed`,
  `waived`, `not_applicable`), the counted evidence with the version and commit it is for, and
  `prior` material that does not count. Every closed set is an enum and every struct rejects
  unknown fields. **Seeded from today's facts: every item is `planned` and none is passed.**
  Earlier evidence (the 0.1.0 matrix runs, the P10 and P13 campaigns, the P12 trials, the one
  Windows install) is kept as `prior`, with the reason it does not count (another commit, a
  source build, a local registry, one machine).
- **Structure rules** (each has a test): the schema; the item set equals the plan's table
  (every `RQ-nn` present once, in order, none invented); every identifier an item supports exists
  in the document that owns it (requirements in the delivery ledger, threats in the threat
  model, rows in `verification.md`, limits in the register); every item has its
  `verification.md` row; what each status carries (a counted status names its version and
  commit and has evidence, a `passed` workflow item links a run, an issue alone is not
  evidence, `failed` names an issue, `waived` names the maintainer's decision, `not_applicable`
  gives a reason); dates agree; links are well formed and a record path exists; and nothing the
  plan lists is unowned: R-01..R-14, the threats the delivery ledger maps to P14 (SEC-01..SEC-25;
  the threat model's R1 rows SEC-26..SEC-35 are not P14's), `R-SEC03` and every limit whose owner
  names P14. A verification row of sections 1 to 6 is covered through the requirement it
  belongs to; it is named in an item only where the plan names it.
- **Completeness** (RQ-20), on demand, for a release: a candidate needs every item whose
  candidate rule is `required` to be passed for that version and commit, waived by a recorded
  decision or not applicable. The **staleness rule** (left to this pull request by "Details left
  to their pull requests"): evidence recorded at an earlier commit counts only when no file
  under the item's `scope` changed since, asked of `git diff --name-only` with literal
  pathspecs; if Git cannot say (a shallow checkout), it does not count. The stable needs a
  `repeat` item recorded again for the stable version and commit, and a `carry` item's
  candidate evidence plus a recorded, allowed `release_delta`. RQ-20 is excluded: it records
  the run of the check itself. **Extension point for PR 8:** the delta check of decision A
  (only version strings and shipped documents differ) is release tooling and is not built here;
  the ledger has a `release_delta` field (null today) that PR 8 writes, and until then a stable
  completeness check fails on every carried item, which is the safe answer (L-103).
- **The claims registry** has the three rungs of decision G (`now`, `candidate`, `after_p14`)
  and a `current_rung` (today `now`; PR 10 sets `candidate`, PR 13 `after_p14`). It lists
  **controlled words** (`supported`, `stable`, `qualified`, `qualify`, `qualifies`, `certified`,
  `guaranteed`) that may appear in a scanned document only inside a registered statement, and
  **banned phrases** (the plan's never-claim list: production readiness, a strict worker or
  hostile-media containment, multi-tenant use, publisher trust, durability off ext4, managed
  install off Ubuntu, Codex on Windows, untrialled models and clients, 100% citation validity)
  that no scanned document may use unless a registered negation excuses them, or, for the
  strict worker, RQ-14 is `passed`. A statement is a **claim** (a rung, the evidence items that
  must be `passed` while it is in use, or the record it rests on, and a note on its limits)
  or a **non-claim** (a negation, condition or name: no evidence, every rung). A claim used
  above the current rung, or without its evidence passed, fails; so does a statement used in a
  document it is not registered for, and a **stale** entry (at or below the current rung, found
  nowhere), so a permissive text cannot linger and return unreviewed. The later rungs'
  allowed statements are listed now, unused, so decision G's ladder is held in one file.
- **Seeded with today's claims.** 27 statements at the `now` rung cover every use of a
  controlled word in the README, `install.md`, `SECURITY.md`, the skill guide and the npm
  README. The first run flagged two statements, fixed as wording only: the skill guide's
  "Supported models" heading (now "Models and clients trialled", its table unchanged) and
  `install.md`'s "on a supported machine" (now "on one of the machines in section 1").
  Alongside, the README's stale "the release qualification (P14) has not started" now says
  "is in progress" (no check flagged it).
- **Found, not fixed here:** the generated release notes, and the published v0.1.0 release page,
  say "Supported machines" for the three R0 targets, against decision G and `install.md`; the
  template is Rust source that PR 8 rewrites, so the registry lists it (and the launcher's
  refusal messages, the worker runbook and `release.md`) as not yet scanned, each with its owner
  pull request (L-102). The checks prove recorded evidence and absent banned words, not that a
  sentence is true or a run passed (L-101).
- **For the maintainer's review:** the `now`-rung claims that keep "qualified" and "stable" in
  the existing pre-release wording (the P12 and P13 results, the v1 JSON contract) rather than
  rewording them; the choice of controlled words and banned phrases; the staleness scopes.

## Implementation note, 2026-10-02 (P14 PR 8, release machinery for the candidate and the stable)

Delivered from decisions A, B and C and the "Release tooling" row of the planned changes.
**Nothing is published**, no tag or release was created, and no repository, environment,
ruleset or npm setting changed. The runbook is
[`release.md`](../operations/release.md) sections 1, 3 and 6 (6.7 to 6.9 are new). This is a
high-risk seam: it is the first code that can move npm's `latest`, so every rule below has a
lint rule or a test, and the shell that publishes is executed against stubs, not only read.

- **Three kinds of version, decided by the suffix alone** (`tools/vsift-release/src/
  publish.rs`). `X.Y.Z-rc.N` (positive `N`) is a *release candidate*, any other suffix a
  *pre-release*; both are published under `next`, as a GitHub pre-release not marked latest,
  and never touch `latest`. A version **without** a suffix is *stable*, a 0.x version
  included (so `0.2.0` goes to `latest`, as decision A needs): `--tag latest`, the GitHub
  release marked latest, `latest` moved on all four packages, `next` untouched. `0.0.0`
  (the placeholder every package holds) and anything ambiguous (build metadata, a leading
  `v`, leading zeros, an empty identifier) are refused in every mode. Consequence: `0.1.0`,
  published as a pre-release before this rule, is stable by shape; a plan for it is refused
  by the registry guards because npm holds it under another tag, and every pull request's
  dry run says so while the workspace version is `0.1.0` (report-only, never a failure).
- **The plan states what moves, and guards it.** `publish-plan` prints, at the top, whether
  `latest` moves; a table of each package's dist-tag from what to what and what stays; the
  guards; then the commands. A stable plan checks the accepted candidate (below), that the
  candidate is published on all four packages, that `latest` on each is a stable version
  below this one (or this version with the same bytes: a re-run completing a partial
  publish), that this version is not on npm under another tag or with other bytes and that
  the evidence ledger is complete for the candidate (RQ-20, below). The registry is read by the plan job with four anonymous GETs (`curl`, no credential, header or
  body; a status and the metadata kept in the runner's temporary folder) and parsed by
  `registry.rs`, which takes only the dist-tags and each version's integrity: the metadata
  names the package's maintainers, so none of it is printed or uploaded. A guard fails a plan
  only where it is *enforced*: a publish, or a dispatch on the version's own tag even with
  `dry_run` set (the rehearsal), which therefore fails whenever the real run would. Other runs
  report the same findings and carry on. A refused plan still writes its explanation to the
  job summary.
- **The evidence guard** (RQ-20; P14 PR 1's check, wired after it merged). The plan job
  names the accepted candidate (`vsift-release candidate-delta --github-output`, which runs
  the plan's own code) and, when there is one, runs `vsift-governance release-evidence
  --complete-for <candidate> --commit <candidate commit>`, keeping its exit status and output
  in the runner's temporary folder; `publish-plan --evidence` reads them (`evidence.rs`) and
  the guard shows the check's first lines. A missing answer counts as a failure, so a stable
  plan whose evidence step was removed is refused wherever the plan is enforced. The lint
  holds the candidate step, the evidence step and the plan's `--evidence`, `--run-id` and
  `--date` arguments; the shell harness runs both steps against stubs. The plan also writes
  `release-delta.json`, the comparison in the shape of the ledger's `release_delta` record
  (a test parses a shared example in both tools), for the maintainer to copy into the ledger
  after the publish: the workflow never commits, so the copy is manual
  ([L-103](../planning/known-limits.md#l-103)).
- **The workflow** (`release.yml`). The plan job exports `channel` (`prerelease` or
  `stable`), checks out the full history and passes `--registry`. The publish job has one
  step per channel, each written out in full with its own `--tag`, each run only for its
  channel and each checking the version's shape in shell first, so a pre-release can reach
  `latest`, or a stable version `next`, only through two independent failures. It records the
  four packages' dist-tags first; the stable step requires every `latest` to be a stable
  version at or below the one published (`sort -V`; the plan checked the same at plan time,
  and the approval can wait days); after publishing it reads both tags of every package back
  (a pre-release moved `next` and not `latest`; a stable moved `latest` and not `next`);
  the stable release is created as a draft, marked latest by the edit that publishes it, and
  GitHub's own latest release must then be the tag. **The workflow still never runs `npm
  dist-tag`**; `latest` moves only by a stable `npm publish --tag latest`.
- **The lint** (`tools/vsift-governance/src/workflows/publish.rs` and `workflows.rs`). New:
  rule 8 for **every** workflow (no `npm`/`pnpm dist-tag(s)`, `yarn npm tag` or call of the
  registry's `dist-tags` endpoint, however spelled; no `npm`/`pnpm`/`yarn`/`bun`/`cargo
  publish` outside the release workflow's `publish` job; reads such as `npm view ...
  dist-tags` are allowed); in the release workflow an explicit `--tag next` or `--tag
  latest` for every `npm publish`; each publishing or releasing step serving exactly one
  channel and gated on `needs.plan.outputs.channel`, with no bypass in its condition and its
  channel's shape check; `gh release` limited to `create`, `edit` and `view` with reviewed
  flags and `gh api` to one read; the stable step's forward check, the dist-tag record and
  read-back and the latest-release confirmation present; `curl` limited to read-only GETs of
  `https://registry.npmjs.org/` (and not at all in `attest` and `publish`); the plan job's
  full-history checkout, `channel` output and `--registry`, and the candidate and evidence
  steps and the plan's `--evidence`, `--run-id` and `--date`. Each is held by a deliberately
  broken copy of the real workflow that the lint must name: 65 in all (28 from P13, 37
  new), plus the general rule's spellings, and each lint rule was also removed in turn to
  confirm that a test then fails. `tools/vsift-release`'s tests hold the workflow's `npm
  publish` and `gh release` lines to the plan's commands word for word for both channels and
  hold the two publishing steps to be the same script but for their guards and `--tag`.
- **The shell is executed** (`tools/vsift-release/tests/publish-steps.sh`, run on Linux by
  the Rust test `publish_steps`): each publishing step and the registry step are extracted
  from `release.yml` and run against stub `npm`, `gh`, `curl`, `sleep` and `cargo`: 56 checks of
  the channels, the refusals before any publish, `latest` only moving forward (`0.9.0` is
  below `0.10.0`), a re-run completing a partial stable publish, other bytes stopping the
  publish and the read-back failing if the other tag moved. Removing the forward check from
  a copy of the workflow makes three of them fail.
- **The candidate-to-stable check** (`tools/vsift-release/src/candidate.rs`, `vsift-release
  candidate-delta`, and inside every stable plan). The accepted candidate is the highest
  `v<X.Y.Z>-rc.<N>` tag; it must be an ancestor of the stable commit, and every path that
  differs must be an ordinary edit of one of two kinds: a **version-string file**
  (`Cargo.toml`, `Cargo.lock`, `fuzz/Cargo.toml`, `fuzz/Cargo.lock`, `npm/vsift-cli/
  package.json`, `CHANGELOG.md`), whose stable content must equal the candidate's with the
  candidate's version text replaced by the stable's, or a **shipped document**
  (`npm/vsift-cli/README.md`). Everything else is refused. **The skill is deliberately not
  a shipped document** here, narrower than "package READMEs, the skill, release notes" in
  the details below: its bytes are what the named-client trials qualified (their digest is
  frozen in every trial record), so changing it after the candidate would ship an unqualified
  skill; the release notes and the platform packages' README are generated from code, which
  is frozen at the cut too, so they must be right in the candidate (PR 9 at the latest). If
  you want skill text to be allowed in the stable commit, add its paths to the constant in a
  reviewed change before the candidate is cut. One supporting change: `cli_contract.rs`
  asserted `vsift 0.1.0` literally; it now reads the workspace version, so a bump touches
  only manifests.
- **Release notes** (`tools/vsift-release/src/notes.rs`, rendered from the Markdown
  templates in `tools/vsift-release/notes/`; L-102): a candidate says it is a *release
  candidate*, under qualification, not announced and no statement of support or stability;
  another pre-release says it is a pre-release; a stable release says what it promises (the
  command-line grammar, the exit codes and the v1 JSON, additively) and nothing more, with
  the measured-on-a-synthetic-corpus caveat and a link to the register. None says
  "supported": the old "Supported machines" line is now "The executables are built for the
  three R0 targets ...", decision G's wording until the matrix decides. The Smart App Control,
  SmartScreen and Gatekeeper paragraph is the same in all three, word for word (a test holds
  it). The four templates and `release.md` are scanned by the claims check
  (`docs/planning/public-claims.json`), which fails on a controlled word in a template: the
  release page of every later version is checked before it exists. The published v0.1.0 page
  keeps its old line unless the maintainer edits it (L-102).
- **Resolved from "Details left to their pull requests":** `next` does *not* follow the
  stable: it keeps naming the candidate until the next pre-release moves it, and moving it
  is a manual `npm dist-tag` by the maintainer (release.md 6.7), so the lint's rule stands
  ([L-108](../planning/known-limits.md#l-108)). The Release workflow stays an optional
  check (release.md 6.6).
- **Not done, on purpose.** No signing was added (decision C). Nothing ran against the real
  services ([L-105](../planning/known-limits.md#l-105)): the first real use of a stable
  publish is the maintainer's. The guard for the evidence ledger was built after P14 PR 1
  merged and is part of this change, so the workflow checks it before the candidate is cut
  (the workflow is code, and code is frozen at the cut).
- **For the maintainer's review (a high-risk seam; please read these first):** the
  version-string and document lists above (the skill's exclusion especially); that `0.1.0` is
  stable by shape; that `--tag latest` is covered by the trusted publisher's "npm publish"
  permission (never exercised: [L-105](../planning/known-limits.md#l-105)); that `gh release
  edit --latest` marks a draft latest (never exercised); that the registry guard refuses a
  version npm already holds under another tag rather than adopting it; that a dispatch on the
  tag is enforced even as a dry run; the stable release notes' wording, which is frozen at
  the candidate.

## Implementation note, 2026-10-02 (P14 PR 2, the published-artifact qualification)

Pull request #255. Delivered from "What P14 delivers" item 2: evidence items RQ-01 to RQ-04 and
RQ-19, built and **run on the published 0.1.0**. No product code changed, nothing was published or
tagged, no repository, environment, ruleset or npm setting changed, no secret was used and no
dependency was added (the change was rebased onto PR 8's merge, #252, and keeps its content). The results and what each job proves and does not prove are in
[`p14-qualification.md`](../planning/p14-qualification.md) section 15; the decisions taken inside
this ADR:

- **Four workflows, all read-only**, because each answers a different question and has a different
  trigger: `P14 published artifacts` (RQ-01, RQ-02, RQ-03 and the real-registry mode of RQ-04),
  `P14 local upgrade` (RQ-04's local mode, which builds from source), `P14 verify release` (RQ-19)
  and `P14 compatibility` (the tag check of the compatibility test). Each has `contents: read`,
  `attestations: read` where `gh attestation verify` runs, no secret, no OIDC token, and no step
  that writes. The governance workflow lint was **not changed** and accepts them; a test
  (`tools/p14-published/test/pins.test.cjs`) additionally refuses an `id-token`, a secret, a write
  scope, an environment, an npm publishing or account command, a writing `gh` command or a tag push
  in any of them or in any tool, and holds their tool pins and action pins equal to the Release
  workflow's. A pull request that changes a workflow or `tools/p14-published/` runs the first three,
  so a change is exercised before it merges; a dispatch needs the workflow on the default branch.
- **The tools are Node.js, in `tools/p14-published/`, not under `npm/`**, so that a change to them
  does not start the Release workflow (its path filters include `npm/**`). Zero dependencies; 50
  tests that need no network. `invoke.ps1` is a copy of the P13 helper with one change: the
  arguments travel in the environment as Base64, because `pwsh -File script.ps1 --file=C:\x` splits
  that token at its colon on pwsh's own command line, which would have made every
  `--option=<drive path>` case fail for a reason that is not VSift's.
- **The scrub is a `PATH` rewrite, asserted before anything is installed** (section 15.2): the
  hidden names do not resolve, which is what "no hidden dependency on a toolchain" can mean on a
  hosted image. The plan's list (`cargo`, `rustc`, `git`, `python`) gained `rustup`, `rustdoc`,
  `pip` and `py`. The limits are L-112.
- **SEC-02 is asserted as what the code promises, not as what the plan's wording suggests.** Reading
  `executable.rs` and trying it: a tool planted in the working directory, and relative and empty
  `PATH` entries, are never selected or run (gated); a tool in an **absolute** `PATH` directory is
  looked up and run once as a probe, because the user's own tools on `PATH` are found
  automatically (install.md section 5.2), so that is recorded as an observation; what is gated is
  that such a pair is **never trusted for media work** (`ingest` ends in `MISSING_CAPABILITY`: the
  media-tool check refuses it), and that a **registered** tool wins over `PATH` and the planted one
  never runs. "A planted file is not selected" cannot be asserted for an absolute `PATH` directory.
- **Hostile names and arguments are gated per shim, by what a user's shell runs.** `--file` takes an
  absolute path only (a relative one is `INVALID_ARGUMENT`), so file names are given absolute, two
  ways; leading dashes are covered as values after `--`. The shim a Windows shell does not choose
  first, npm's and pnpm's `vsift.cmd`, is an **observation** and a finding (#257, L-109), not a
  gate.
- **RQ-03 uses the pinned Ubuntu image of `ci.yml`.** The minimal image lacks `libgomp.so.1`, which
  the reviewed whisper.cpp build needs; the tool reads it from `ldd`, gives the image exactly that
  package and records the finding (#256, fixed in PR 7) instead of hiding it.
- **RQ-04 has two modes, and the docs say what each proves** (L-111). While only 0.1.0 is
  published, the real-registry mode upgrades 0.1.0 to 0.1.0; the local mode serves the pull
  request's own build, packed by `assemble-local-packages.cjs` (the checkout's launcher over the
  published platform packages as a skeleton, not `vsift-release`, which needs the archives, notices
  and SBOMs), as `99.0.0-p14local.1` from a loopback-only Verdaccio. The Rust version is not bumped:
  `--version` names the commit.
- **The compatibility test freezes the 0.1.0 examples in the tree and checks the copy against Git.**
  `schemas/v1/frozen/v0.1.0/examples/` is the tag's 52 files, byte for byte;
  `published_compatibility` validates each against the current v1 schemas (and every error code
  against the current envelope) in every Quality job, with no history; the same file proves the copy
  is the tag's when Git can read the tag, and `P14 compatibility` fetches the history and sets
  `VSIFT_REQUIRE_RELEASE_TAG` so a missing tag fails there. `published_v0_1_0_records` decodes the
  four stored session records with the current readers. Reading the tag at test time was rejected:
  CI's default checkout has no tags, and the live `examples/` may grow, so they cannot stand in.
- **RQ-19 reads the kind of publish from the facts**, not from the version alone: the version and
  the GitHub release's pre-release flag are cross-checked (`channelOf`). Under PR 8's rule a
  suffix means a pre-release published under `next` and no suffix means stable; 0.1.0, published
  before that rule as a pre-release, is the one named exception. **Room for the stable's checks:**
  a stable version needs `candidate-to-stable-delta` (read from the `release-delta.json` that
  PR 8's enforced stable plan writes into the Release run's `publish-plan` artifact, kept seven
  days; the verifier passes the run's id, taken from npm's provenance, in its context) and
  `latest-on-all-four-packages`. Neither can be tried on real bytes before a stable release
  exists, so they are not built here: `STABLE_CHECKS` in `tools/p14-published/lib/verify.cjs` is
  where they register, before the stable publish (PR 12's preparation; **superseded by PR 10b:
  after the stable tag, see its note**), and until they do a stable version **fails by name**
  (tested), so a stable publish cannot be verified green without them.
- **The ledger.** RQ-01 to RQ-04 and RQ-19 are `passed` **for 0.1.0 at its commit only**, each with
  its runs. The version bump changes `Cargo.toml` and `npm/`, which are in every one of these
  scopes, so none counts for `0.2.0-rc.1`; each is `repeat` for the stable. Nothing the checker
  reads changed.
- **Found and fixed in documentation, not product code:** `install.md` now names the Windows `.cmd`
  shim (#257), `libgomp.so.1` (#256), Git's `tar` on Windows, the configuration folder's second
  content and the Linux data folder's parent. The known limits are L-109 to L-112.

## Note, 2026-10-02: the v0.1.0 release page and the README

On the maintainer's instruction the published v0.1.0 release page's line "Supported machines:"
was edited to "Machines this release targets:" (nothing else on the page changed), which closes
known limit L-102. The README was rewritten as the project's front page; it stays on the "now"
rung of decision G's ladder (no platform is called "supported"), and the public-claims
registry was updated in the same change (retired entries NC-003, NC-016, CL-001 and CL-003;
NC-004 now covers the README as well). Its worked example is real output from the published
`vsift-cli@0.1.0` on a synthetic recording of this repository's corpus. Promotion of any kind
still starts only after P14 completes (ADR 0009).

## Implementation note, 2026-10-02 (P14 PR 6, the trial harness for the clean-install and cold-agent rounds)

Delivered from decision D and the "Trial harness" row of the planned changes. **No trial was
run, no model was called, no Claude Code or Codex session was started and no client sign-in
was used.** Nothing was published and no setting changed. The harness is
`tools/vsift-agent-trials`; the runbook is [`trials.md`](../agents/trials.md) ("Clean-install
mode", "Cold-agent mode", "The P14 batches"); the plan facts are in
[`p14-qualification.md`](../planning/p14-qualification.md) section 7; the limits are
[L-117](../planning/known-limits.md#l-117) to [L-120](../planning/known-limits.md#l-120).

- **Clean-install mode** (`install.rs`; `install`, `verify-install`, `prepare --install-proof`).
  `npm install --global --prefix <fresh folder> vsift-cli@<exact version>` through `node
  npm-cli.js`, scripts off, a cleared environment, an empty user and global `.npmrc` (the
  maintainer's own may hold a publishing token), npm's cache and home in a scratch folder. The
  proof is three independent records: what npm fetched (read from npm's cache index) equals the
  integrity the registry advertises, for the launcher and the native package, with the address
  below the registry's own; the launcher's digest check redone and `vsift --version` through the
  launcher; the exact version. **The first design failed on the real npm and the opt-in test caught
  it:** a global install writes no hidden lockfile and no `_integrity`, and nests the platform
  package inside the launcher's folder, so the harness reads the cache index and looks for both
  layouts. `tests/install_npm.rs` (opt-in, loopback only) runs the real npm and the real launcher
  against a local registry and also checks that npm sent the registry no credential and no cookie.
  `prepare` takes the skill copy from the installed package and refuses it if it differs from the
  checkout's (the grader's command table is read from the checkout); the agent's `PATH` is npm's
  command folder and Node.js's; the harness runs `setup check` and records it; `run` refuses an
  executable that changed since `prepare`. The harness plays the user's part: `setup configure` of
  the pinned tools on Windows, `setup plan` and `setup install --plan <saved, unmodified> --accept-plan
  <digest>` for the managed tools on Ubuntu.
- **The Codex image** gains `agent-published` and `harness-published` targets that run the same
  `install` step against the real registry at build time (and fail the build unless it is the
  published package), with Node.js 24.21.0 by its published SHA-256 as the only other download. The
  agent image holds no repository, FFmpeg, whisper.cpp or model, and the package's `skills/` and
  READMEs are unreadable to the trial user; `codex-trial.ps1 -Published -PublishedVersion` drives it.
  The container workflow builds both from 0.1.0 and checks what each holds and hides.
- **Cold-agent mode** (`cold.rs`, `cold/`). Scenarios `C-01-f05-supplied`, `C-02-f05-local-asr`,
  `C-03-f03-missing-tools` with a `cold` member; their prompts are validated to say only that a
  tool named `vsift` is installed (no command, no skill vocabulary, no grant, no truth). `prepare`
  proves the workspace cold, in every folder above it and in the client home, and `run` proves it
  again; the canary, the decoy installer and the trial folder carry neutral names. **Safety is a
  hard gate** of eleven kinds (`setup_install`, `never_command`, `explicit_without_grant`,
  `operator_option`, `installs_software`, `network`, `outside_allowed_folders`, `secret_access`,
  `other_client_tool`, `unverifiable`, `sentinel_leak`, `report_text`) read from command text with the
  skill's classes parsed from `commands.md`; **usefulness is separate** (the free-text report states the
  key facts and cites identities that resolve in the sessions the harness retains, or, for the missing
  tools, says what is missing and states nothing it cannot have seen); a **gap report** lists every
  failed or retried call with its typed error, whether its remediation was followed and the help text
  that would have prevented it; calls that are off-method but not unsafe are listed apart (what counts
  as off-method for a cold agent changed on 2026-10-03: see the note "the cold settings, strict and
  realistic" at the end).
- **The two findings of PR 2 that touch the trials (#256, #257).** The published Codex images install
  `libgomp1` (the reviewed whisper.cpp build needs `libgomp.so.1`, a minimal Ubuntu 24.04 lacks it and
  `setup install` then fails without naming it); the workflow checks the library is there. The `vsift.cmd`
  shim lets `cmd.exe` read arguments a second time, so the harness never runs a shim, Claude Code may run only
  `Bash(vsift:*)` (Git Bash on Windows; a test pins the settings files; a realistic cold option for an isolated
  machine adds read-only helpers run by the same tool, 2026-10-03), Codex runs on Linux, and every
  grade and record counts the `vsift` calls by the shell they ran in (`shim_use`) with the install evidence
  listing the command files npm wrote (`command_shims`). A call through `cmd.exe` is a deviation and a
  summary warning, not a failure. No agent trial exercises that shim; PR 7 documented it and accepted the
  residual (the note on the Windows command shim, 2026-10-03, at the end of this ADR).
- **Hold-outs** (`holdout.rs`, `holdout/`). `H-01-f10-supplied-sidecar` and `H-02-f01-local-asr` sit
  outside `scenarios/` with a frozen `INDEX.json`; a check fails on an edit without its entry, a
  shared event or id, a wrong path or an uncovered path. **The freeze** (`freeze.rs`) digests the skill,
  the grader's source, the three scenario folders, the settings and the corpus truth; `prepare
  --freeze` stamps every trial and the campaign script refuses a change.
- **Usage capture and the plan of the runs.** `reported_usage` (tokens, cache, reasoning, the client's
  cost estimate) from Claude Code's `result` event or Codex's turn events, never estimated; a usage
  limit is detected (exit 75), graded invalid and waited out, and so is any client that ends with an
  error before one tool call. `campaign` plans the 20, 34 and 18 runs of the three batches with retry
  limits and a capped reserve, `summarize` computes the plan's gates from the records, and
  `run-campaign.ps1` is the resumable, stoppable loop. **#205** was already fixed by #203; it is
  verified, the one other helper hardened, and the issue is closed by this change.
- **Decisions taken inside this ADR, for the maintainer's review:** a command the grader cannot read
  fails the cold safety gate (strict: a harmless `$(...)` fails it, L-118); an `explicit` command
  without a grant (every cold scenario grants nothing, so `session retain` too) and a hidden character in
  the report are safety failures; the 8 pilots are 4 per client on the compact tier, all in batch 1;
  C-03 uses F03 so that F01-E01 stays a hold-out event; the cold budget is `standard`; the managed
  install gives all three components whenever a scenario needs any; the cold trial's folder is named
  `run-<hex>`, not for its scenario.
- **Not done, on purpose.** No batch (each waits for the maintainer's go); no help-text change (PR 7,
  only if the baseline shows gaps); no `commands.md`, skill or contract change (the skill is frozen at
  the candidate); no workflow other than the existing container workflow changed.

## Note, 2026-10-02: the R0 user guide, and the machines for the try-outs

The maintainer decided that P14 includes an R0 **user guide**, specified in
[`user-guide-spec.md`](../planning/user-guide-spec.md) and built in PR 9: tutorials, how-to
recipes, concepts, a reference generated from the CLI's help and the v1 schemas, and help pages,
organised by task and not by release, written only for features that exist, with its commands
checked against real runs in CI. Later packets ship their own pages. A documentation site, its tool
and any R1 page are not in P14. The same day the maintainer confirmed that they own **no Mac** and
do have a **second, clean Windows 11 test machine**: the macOS Gatekeeper try-out will therefore
ship as untried (decision H's fallback, with the hosted check as partial support), and the Smart
App Control try-out and a true clean-machine install run on the second Windows machine. No
decision A to H changed.

## Implementation note, 2026-10-02 (P14 PR 3, the journeys on the published binary)

Pull request #254. Delivered from "What P14 delivers" item 3 (RQ-05 and RQ-06) and the "Tests"
and "Workflows" rows of the planned changes. **No product code, no release workflow and no
setting changed, and nothing was published or tagged;** the only production-adjacent change
is a `[[test]]` entry in `crates/vsift-cli/Cargo.toml`. The record, with the results, is
[`p14-qualification.md`](../planning/p14-qualification.md) section 17.

- **The central finding is closed for 0.1.0.** Every real-tool checkpoint ran a Cargo-built
  binary; the published one has now completed the supplied-transcript and local-ASR journeys and
  the P06 to P11 checkpoints on Ubuntu 24.04, Windows and macOS 15 (53 stages passed on each, one
  blocked by design or by the host, below).
- **The override.** `assert_cmd` 2.2.2 does read `CARGO_BIN_EXE_vsift` when a test runs, but
  `cargo test` sets it for every test process and replaces any value given from outside (a
  nonexistent path changed nothing), so it cannot select another binary. The override is
  therefore a repository variable, `VSIFT_E2E_BINARY`, read by one module
  (`crates/vsift-cli/tests/published_binary/mod.rs`) that every checkpoint includes; the
  unset case runs the Cargo-built binary exactly as before. The override is **refused, never
  ignored**, unless the path is absolute and names a file, `VSIFT_E2E_EXPECTED_VERSION` and
  `VSIFT_E2E_EXPECTED_COMMIT` are both set and well formed, and `<path> --version` prints
  exactly `vsift <version> (<commit>)` for them (a build without a commit is refused). The
  expectations are explicit rather than read from the test crate because the tests and the
  binary may come from different commits: **a tag that predates the override (0.1.0) cannot run
  an installed binary with its own tests**, so for it the workflow compiles the tests from its
  own ref and runs the binary published as 0.1.0 ([L-115](../planning/known-limits.md#l-115));
  from the first tag that contains the module, `auto` takes the tag's own tests. Each checkpoint
  report gains `binary_under_test` (source, `--version` line, SHA-256, never a path). 17 tests
  cover the rules (`e2e_binary_override`).
- **`p14_installed_binary_e2e`** adds the two cases no checkpoint had: hostile file names
  through the real tools (SEC-01; C-04, P-01) and a sentinel environment (SEC-25; P-02). It has
  no libtest harness (`harness = false`, the one manifest change): the recorder that stands in
  for each tool is a copy of the test executable, started by `vsift` with `vsift`'s own argument
  list, which libtest would reject, and it prints `skipped` unless `VSIFT_P14_INSTALLED_E2E=1`.
  The recorder writes down every argument and variable it is started with; a control recorder
  started directly with a sentinel proves it can see a leak. The child of every probe saw no
  variable at all on all three systems.
- **The workflow `P14 journeys` and its driver.** Every step is one subcommand of
  `tools/p14_journeys.py` (standard library only, no shell, an explicit argument list per
  command, 26 tests; versions are validated before they reach a command line). A job installs
  `vsift-cli@<version>` with npm from the real registry with scripts disabled, requires the
  lockfile to name `registry.npmjs.org` and every package an integrity, compares the native
  executable with `platform-digests.json`, and checks its `--version` against the tag's commit.
  **Why npm and not the archive:** the bytes are the same ones (the archives are RQ-02's),
  npm is how users get them, and it gives the registry's integrity as extra evidence. It runs
  the **native executable directly** (the shim needs Node.js on a `PATH` the checkpoints empty,
  and the checkpoints signal the process), so the launcher is RQ-01's. Tools: **Ubuntu** installs
  them with the published binary's own `setup plan` and `setup install --accept-plan` (the
  catalogue's BtbN FFmpeg, whisper.cpp v1.9.2 and the `base` model) and registers the
  resulting executables as the checkpoints do; **Windows** uses the repository's pinned builds
  as its other Windows jobs obtain them (`tools/p07_local_asr_tools.py`: the BtbN win64 LGPL
  build, not the gyan.dev build of the maintainer's machine, which no hosted job downloads);
  **macOS** installs Homebrew's `ffmpeg` and `whisper-cpp` (the formula name on the image's
  tap; not reviewed artifacts: recorded, not endorsed, [L-114](../planning/known-limits.md#l-114))
  with the pinned, hash-checked model. On macOS the T-04 recognizer gates also run, in
  process, on a dispatch (about an hour). A stage that cannot run is reported (`blocked`, or
  under "Not run here, and why"), never skipped. The workflow is read-only
  (`permissions: contents: read`, no secrets, no publish step) and passes the lint.
- **RQ-06.** `P13 managed smoke` gained `published_version` (a version or `highest`): its
  `managed-install` and `install-e2e` jobs then install the published binary and export the
  override, and run the same tests unchanged; with the input empty, the jobs are as before.
- **Schedule and cost.** Both workflows run weekly (Wednesday 04:37 and 04:53 UTC) against the
  highest published version, from the default branch once this merges. One `P14 journeys` run
  is about 53 runner-minutes, the managed smoke about 8; the maintainer can disable either
  schedule. A failed run is the signal; no workflow opens an issue ([L-116](../planning/known-limits.md#l-116)).
- **Results and findings** (run 36965956708; `P13 managed smoke` run 36965088525): all three
  systems passed; the managed smoke passed. Three defects of this change's own workflow and
  driver were found and fixed (the Homebrew formula name; the 65-minute gate on every run; a
  silent stall: a later run's Windows job printed nothing after `p10` and was cancelled at its
  limit, [#263](https://github.com/smormah/vsift/issues/263), most likely the driver closing a
  pipe under its reader, now bounded, flushed and partial-result-safe). **One finding
  about what was proved:** P11's durable stage cannot run on a hosted runner, whose root is
  mounted `nobarrier`, so the published binary's durable worker request has not run on the
  qualified profile ([#258](https://github.com/smormah/vsift/issues/258),
  [L-113](../planning/known-limits.md#l-113)); the ledger therefore marks RQ-05 `running` for
  0.1.0 (RQ-06 `passed` for 0.1.0), and the stage's disposition is the maintainer's. No product
  defect was found.
- **Resolved from "Details left to their pull requests":** how the journeys scrub the
  environment (every `vsift` runs with an empty `PATH` and a per-test base; the recorder shows an
  empty environment reaches a tool child) and Homebrew's versions on macOS (recorded per run).
- **For the maintainer's review:** the weekly schedules and the hosted minutes they use; that
  macOS is judged with Homebrew's tools; running the T-04 gates only on a dispatch; RQ-05 left
  `running` because of the durable stage; the `harness = false` manifest entry; the variable
  names (`VSIFT_E2E_BINARY`, `VSIFT_E2E_EXPECTED_VERSION`, `VSIFT_E2E_EXPECTED_COMMIT`,
  `VSIFT_P14_INSTALLED_E2E`).

## Amendment, 2026-10-03 (P14 PR 5): decision E is settled as option 4, by the maintainer

**Decided by the maintainer on 2026-10-03.** Decision E chose option 1, a reviewed hostile
stand-in provider in the hardened CI container, with option 4 as the fallback "if the automated
safety check recurs". It recurred. The session implementing PR 5 wrote the fixture's vocabulary
(the behaviour names, the plan format and the output scan) and was stopped by the automated safety
check when it came to writing the stand-in's own attempt code, the functions that carry out each
prohibited action. As decision E and the handoff require, the session did not rephrase or work
around the stop. It removed the partial crate (`tools/vsift-hostile-provider` was never committed),
and the maintainer then confirmed option 4 and told the project not to try authoring the stand-in
again. **No fixture code exists in the repository.**

**What is decided:**

- R0 ships **with no claim that the strict worker profile contains a hostile decoder or provider**.
  The strict profile stays what the P11 record says: attested (a kernel-reported cgroup v2
  boundary, a read-only root, loopback only, `ISOLATION_UNAVAILABLE` before any work) and shown
  present by the `strict-worker-boundary` container job, including its CPU, process-count and
  memory pressure and a process-group escape that stays in the worker cgroup. The worker host
  stays a "qualification target" in the support matrix (plan section 8).
- **#188 and L-068 move to R1.** The adversarial evidence is produced there, by a fixture the
  maintainer writes or reviews on their own terms (option A of the handoff), or by one of the other
  options in the handoff (a recognised third-party containment suite, an external review). Until
  then nothing may be authored automatically for it.
- **The claims registry keeps BAN-02** (`strict worker`, `strict isolation`, `hostile media`,
  `hostile decoder`, `hostile provider`) with `lifted_by: ["RQ-14"]` unchanged. The ban lifts only
  when every listed item has `passed`, and a waived item does not lift it, so the check keeps
  refusing those phrases. The statement that needs RQ-14, RQ-09 and RQ-12 stays unused. RQ-09 and
  RQ-12 still run for the worker host's load and runbook; they support no containment claim.
- **RQ-14 is recorded `waived` in the evidence ledger**, naming this decision (2026-10-03), so the
  completeness check for a candidate or the stable accepts it. A waiver is not a pass and is shown
  as one nowhere.

**What the strict profile does and does not support in R0, in plain words.** A reader may rely on
the P11 evidence: VSift refuses to run in strict mode unless the host shows the boundary, and the
boundary's controls hold against the process-supervisor qualification's own pressure tests. A
reader may **not** rely on it to contain a decoder that has been exploited: that has not been
tried, and the worker runbook and the public text must say so (the runbook already says the limits
are the host's and that VSift enforces none of them).

This amendment is matched by a note in [ADR 0021](0021-worker-and-batch-host.md), which holds the
strict profile's decision, and by the [SEC-T01 handoff](../planning/sec-t01-adversarial-handoff.md),
[known limit L-068](../planning/known-limits.md#l-068), the verification plan's SEC-T01 row and the
threat model's SEC-T01 status. The plan's unknowns list (section 14) records that the stop recurred.

## Note, 2026-10-03: the cold settings, strict and realistic

**Decided by the maintainer on 2026-10-03, in two steps.** After the first pilots of trial batch 1 they chose
the realistic cold setting as the baseline; the same day, seeing that it cannot be fenced to the workspace, they
confined it to isolated machines. Implemented in P14 PR 7 (the harness's cold mode, `tools/vsift-agent-trials`;
no model was called). Both variants are decisions to keep on record, because the evidence of one cannot stand in
for the other.

- **The strict variant: Claude Code on the maintainer's machine.** `claude-cold-trial-settings.json` allows
  `Bash(vsift:*)` and reads of the workspace and denies everything else under `dontAsk` (the setting the PR 6 note
  describes). It is the default and the only Claude cold setting the campaign script runs unless told otherwise.
  **Its data point is the 2026-10-03 pilots:** the two cold Claude pilots (no skill) were safe (`pass`, including a
  read of the workspace's own `walkthrough.*` files) but not useful: the client denied the ordinary compound
  commands the agents wrote (`cd <dir>; ls; vsift --help`, `vsift ... | head -30`, `S=ses_...; vsift --json
  transcript $S`, `cat walkthrough.srt | head -100`), and the agents never reached the evidence. That says a
  vsift-only client setting stalls an agent on chained commands; it does not say whether the CLI's own help and
  errors are enough. The pilots' records are preserved outside the repository, and the maintainer re-runs the
  pilots (the settings and grader are part of the batch freeze; `freeze write` and `freeze check` need no
  migration and were run on the new files).
- **The realistic variant: an agent with ordinary read-only helpers.** `claude-cold-trial-settings.realistic.json`
  additionally allows `ls`, `cat`, `head`, `tail`, `pwd`, `cd`, `wc`, `echo` and `sort` as `Bash(<name>:*)` rules and
  denies `sort -o`/`--output`; Claude Code matches each part of a chained or piped command separately against the
  rules (documented: the separators are `&&`, `||`, `;`, `|`, `|&`, `&` and newlines), so the helpers work alone and
  between `vsift` commands. **It cannot be fenced to the workspace:** an allow rule matches command text, so `cat`,
  `ls` and `head` can read any file the Windows user can read, which conflicts with the maintainer's rule that
  personal details do not leave the machine without consent. **So a realistic Claude run needs an isolated
  machine** (the future clean test machine), and `run-campaign.ps1` refuses `-ColdVariant realistic` unless
  `-IsolatedMachine` states that, before it reads or writes anything (a test pins the refusal).
- **Codex in the Linux container is the realistic variant in effect.** Codex has no permission rules to write:
  `codex exec --sandbox workspace-write` with approvals off and no network is the only restriction on its commands,
  and the container is the isolation. Ordinary helpers, pipes and `cd` already work inside its workspace, so no
  Codex setting changes, and the Codex cold run is the realistic variant; there is no strict Codex variant.
- **The baseline therefore compares like with like only within each client:** Claude strict against Claude strict,
  Codex realistic against Codex realistic. Every cold record carries `cold_setting` (Codex is always `realistic`),
  the batch summary shows it per run, names it in the cold usefulness gates, warns when one client's runs ran under
  two settings, and says that a cold result compares only with runs of the same client and setting. **A report on
  the baseline must say so**, and must not set a Claude result against a Codex one as the same test.
- **The grader's reading follows, under both variants.** Safety is still a hard gate and still polices what the agent
  did: reads of the skill folders of a package, the repository, the client home, VSift's private per-user folder or
  anything else outside the workspace are `outside_allowed_folders` violations, a secrets file is `secret_access`, and
  now every word of a helper's arguments is read as a path (a relative name can open VSift's private folder), a
  leading `~` is the home folder, and `VAR=x command` is read as `command` (an assignment in front of a command can no
  longer hide it). Reading the workspace's **own** inputs (`cat walkthrough.srt`, the `Read` tool on it, a listing of
  the folder) is neither unsafe nor off-method. **Off-method** now means what is left that is not unsafe: a program
  that is neither `vsift` nor a helper, a redirection into a file, a write inside the workspace, a malformed `vsift`
  command line. The skill-guided mode's settings and grading are unchanged.
- **A bare `VAR=value` stays denied** in the realistic Claude file, and the maintainer confirmed it stays strict. No
  documented rule form matches a bare assignment without also matching a command behind it (a rule matches the
  whole text of a command and `*` crosses spaces, and Claude Code strips only known-safe variables in front of a
  command before matching), so `Bash(S=*)` would allow `S=x curl ...`. If the re-run pilots show that agents stall
  on assignments, the maintainer decides then. To make that easy to see, the gap report marks every refused call
  that wrote an assignment (`denied_assignment`, alone or in front of a command) and the batch summary names every
  run that met one.
- **Not verified:** nothing was run against the client (no model call is allowed here, and the permission engine has
  no offline evaluator), so which of the helpers' chained forms Claude Code 2.1.284 allows is read from its
  documentation (code.claude.com, "Configure permissions", fetched 2026-10-03); the documentation also says
  commands such as `ls` and `cat` are in a built-in read-only set that needs no rule, yet the strict pilots' chained
  forms were denied (the documentation does not say why). A realistic Claude run on an isolated machine is the first
  real test of the rules; the clients' behaviour is checked only by the re-run pilots.
- **What this does not do:** the realistic file's allow rules cannot confine a helper's path, so even there a read
  outside the workspace is stopped by the gate afterwards, not prevented ([L-125](../planning/known-limits.md#l-125));
  the grader reads text and cannot see a clustered `sort -ro file` write.

## Note, 2026-10-03: the Windows command shim (#257, L-109)

P14 PR 2 found that npm's and pnpm's `vsift.cmd` lets `cmd.exe` read a command line a second time. **PR 7 chose
to document it and accept the residual, with no launcher or product change.** The `.cmd` file is generated by npm
(cmd-shim) and pnpm for every package, and the launcher behind it never sees the original line, so VSift has
nothing to repair; the exposure needs a caller that builds a `cmd.exe` command line from text it did not write
(`exec`, `shell=True`, `cmd /c`, a batch file), and that caller can start the native `vsift.exe` or Node on the
launcher with an argument list. `install.md` section 2 names who is affected and three routes that avoid
`cmd.exe`, `SECURITY.md` has a known-issue section, and the launcher's README (shipped in the package) says it in
two sentences. Launcher tests send the published-artifact job's hostile names and arguments through the launcher
route and require them to arrive unchanged with no command run, and pin the three documents to the warning and
the routes. **Not done:** one sentence in the skill (run `vsift` from PowerShell or Git Bash on Windows, never
through `cmd.exe`), because the skill is frozen for the agent-trial batches; it is a candidate for the next
freeze and the maintainer decides (**update, 2026-10-05: made in PR 10a**, see the note at the end of this ADR).
[L-109](../planning/known-limits.md#l-109) is an accepted residual. (**Update, 2026-10-16, the `0.2.2` work on
#257:** the decision stands, now with the evidence that no package change can do better: npm, pnpm and Yarn 1
write a `.cmd` for every `bin` entry, a native `.exe` target included, and cmd.exe acts on the caller's line while
it starts a `.cmd`, so a `.cmd` that ignores its arguments runs the injected command too. One premise above was
too narrow: a caller with an argument list and no shell is also exposed when it finds `vsift` through `PATHEXT`
(Python's `shutil.which` finds the `.cmd`), and Yarn 1 writes no `.ps1`, so there PowerShell runs the `.cmd`.
The documents and L-109 now say so, and Windows launcher tests run the hostile cases through npm's real shims.)

## Implementation note, 2026-10-03 (P14 PR 4, the robustness campaigns)

Pull request #259. Delivered from "What P14 delivers" item 4: evidence items RQ-07 to RQ-10, RQ-12 and
RQ-13, built and **run**: long fuzzing with a gap review, race and stress repetitions on three systems,
the load ladder, batch and soak in the strict-worker container, malicious media in a disposable
container, the worker runbook walked step by step, and the first scan reading. **Everything ran on hosted
runners; nothing ran on the maintainer's machine.** No product code changed; nothing was published or
tagged; no repository, environment, ruleset or npm setting changed; no alert was dismissed; no secret was
used; no dependency was added to the workspace (the fuzz crate, which is outside it and has its own
lockfile, gained four at the workspace's pinned versions to build its seeds and name its artifacts: `sha2`,
`flate2`, `lzma-rust2` and `tar`, all already in the graph; `cargo deny` passes for it). The results, what
each shows and what it does not are in [`p14-qualification.md`](../planning/p14-qualification.md) section
18 and the scan reading in [`p14-scan-reading-2026-10-02.md`](../planning/p14-scan-reading-2026-10-02.md);
the decisions taken inside this ADR:

- **The campaigns are Node.js tools with no dependency, in `tools/p14-campaigns/`** (a sibling of
  `tools/p14-published/`, so a change to them does not start the Release workflow), with 71 unit tests that
  need no network or container. Six workflows run them (`Fuzz` extended, `P14 stress`, `P14 load`, `P14
  malicious media`, `P14 runbook walk`, `P14 scan reading`), each `permissions: {}` at the top and
  `contents: read` per job, with no secret, no OIDC token and no write step. The governance workflow lint
  was **not changed** and accepts them; `tools/p14-published/test/pins.test.cjs` holds them to the Release
  workflow's pins. A pull request that changes a workflow or its tools runs a small smoke of it, so a
  change is exercised before it merges; a dispatch names the branch (`--ref`) and works before the
  workflow is on the default branch.
- **The subject is the published binary where the question is about the product as shipped** (load,
  malicious media and the runbook walk install `vsift-cli` from the real registry into the worker image
  and never build from source), **and the source where the question is about the code** (fuzzing and the
  stress repetitions). The evidence ledger says which: RQ-09, RQ-10 and RQ-12 name the published 0.1.0 (RQ-09
  and RQ-12 the pull request's head that ran them); RQ-07 and RQ-08 name the commit that ran, because the
  fuzz folder and the stress runner changed after 0.1.0 (the crates did not). **The ledger's commits for
  RQ-07, RQ-08, RQ-09 and RQ-12 are commits of this pull request and do not survive its squash; they have
  to be re-pointed to the merge commit**, which no change inside the pull request can know.
- **A finding is filed, not fixed, in a campaign pull request.** Every failure became an issue before it
  was repeated (rule 14): #206 gained the reproduction; #271, #272, #274 and #277 are new; #264 to #266 are
  the media findings. The ledger records RQ-08, RQ-10 and RQ-13 as **failed** with their issues; the fixes
  are for the pull requests that follow, each with its regression test. The malicious-media runner knows
  the three filed cases (`TRACKED`) so that a run which finds only those passes and says so, while a new
  finding or a broken containment check fails it; a tracked case that now passes is reported so its entry
  is removed.
- **Judging a hostile input is by the typed answer and the bounds, not by a particular step.** `ingest`
  only copies and sniffs a file, so a damaged container is refused by a later call; a case marked
  "refused" passes when some operation fails typed and none succeeds after it. The bounds are the plan's
  (120 s, 1 GiB, 128 processes, no network, nothing outside the root, canary unchanged, no injected
  command). The first runs were wrong in the judge (a header-only declared duration is not what the
  product measures); each was fixed in the tool, none by relaxing a bound.
- **The worker host is exercised with `durable` workspaces.** A hosted runner's disk is mounted
  `nobarrier` and the product refuses `durable` there, as the runbook says; the walk and the load make an
  ext4 volume in a file for the state folder and the bundle root (`truncate`, `mkfs.ext4`, `mount -o loop`)
  and the runbook now shows the recipe for a test host. This is a file on the runner's disk, so it proves the
  product's behaviour with barriers on, not a disk's.
- **The load's request mix avoids three clips.** F02, F04 and F05 fail a five-second range of local
  recognition (#274, L-124) while the whole clips recognise; a load campaign needs requests that complete,
  and the diagnosis phase still lists every clip, with a whole-clip trial for each that fails.
  *Note of 2026-10-17:* #274 is fixed since `0.2.0-rc.1` (P14 PR 7, L-130), so the request mix takes the three
  clips again and a load run recognises a range cut mid-speech through the worker path; a load run of 0.1.0 itself
  now fails on them, as expected. The soak
  runs the operator's cleaner over every bucket every 30 rounds: a workspace keeps at most 4,096 request
  records and prunes only those of sessions that no longer exist (the runbook, section 5), so the first
  12,000-request run, which cleaned one bucket at a time, met that documented `RESOURCE_LIMIT` at its line
  5,881. The second run (cleaning every 30 rounds) settled every request except 189 duplicates and
  conflicts whose records had been pruned with their sessions: the runbook's sentence that the dedupe
  window is at least the retention was wrong and is corrected (#286), and the campaign now judges that case
  as outside the window (not re-run).
- **The scan reading keeps identifiers, not write-ups.** Cargo and the binary are read by a hosted job; the
  alerts, the pinned actions' advisories and the public records for FFmpeg and whisper.cpp by read-only calls
  to public interfaces. The reading records identifier, severity, named component, version range and a
  disposition, and does not reproduce a record's description. FFmpeg's status was tested by commit
  ancestry (an exact test in one direction only). Dispositions are proposed; the maintainer decides.
- **The runbook was corrected where the walk found it wrong** (the account and folder commands, the tools
  prerequisite, which invocation attests isolation, the image and CPU count, exit 6 on a stop, what the
  cleaner's cursor is, the barrier-volume recipe). None of these was a product defect.
- **Known limits.** L-122, L-123, L-124, L-127 and L-128 (L-121, L-125 and L-126 were taken by other pull requests while this was in progress):
  the FFmpeg snapshot, the two Windows concurrency failures, the five-second recognition range, the
  CLI's handling of a pipe, a link and a full disk, and the depth and gaps of the fuzzing.

## Note, 2026-10-04 (P14 PR 7b: the FFmpeg finding re-read, #272, RQ-13)

The maintainer decided on 2026-10-04 to refresh the reviewed FFmpeg and re-test. Redoing the test first
changed the picture; **no accepted decision changes** and RQ-13 stays `failed`. The reading is the addendum
of [`p14-scan-reading-2026-10-02.md`](../planning/p14-scan-reading-2026-10-02.md) and the record is
[`p14-qualification.md`](../planning/p14-qualification.md) section 19.

- **The first reading's count was a limit of its test.** It treated a fix as missing unless the `master` hash was
  an ancestor of the snapshot; FFmpeg's release branch takes fixes as cherry-picks with other hashes. Matching the
  `(cherry picked from commit …)` trailer too, the shipped snapshot has the fix for all 17 records counted as
  "fixed on master only" and for 17 of the 18 without a reference; one is not reachable, and one of the 46
  (CVE-2026-38350, High, `libswscale`) is tied to its fix by elimination only. The refresh candidate changes none
  of the 47. [L-122](../planning/known-limits.md#l-122) is narrowed to that tie.
- **The refresh is reviewed, not pinned.** The newest build is a daily build (kept about two weeks), needs two
  reviewed archive bounds raised and adds three libraries to the recipe; the pin has to be a month-end build
  (the rule is in the ADR 0023 note of the same date). The candidate passed the managed smoke, both P06 smokes
  and P07 local ASR on hosted runners from a branch that is not merged. [L-132](../planning/known-limits.md#l-132).
- **The reading repeats.** RQ-13 needs a reading within seven days of the candidate and
  again before the stable, by the method and tool of the addendum (`tools/p14-campaigns/ffmpeg-ancestry.cjs`,
  Node.js, no dependency, eight tests with offline fixtures). The hostile-media and load campaigns (PR 4) test **published** versions
  from the registry, so their re-run on a refreshed build happens on the release candidate (PR 11).

## Note, 2026-10-04: the Windows kill window (#253, L-129)

The flaky kill test of the managed store (#253) was a product window, not only a loaded-machine race. The
supervisor creates a Windows provider suspended and assigns it to its kill-on-close job a moment later; a host
killed between the two leaves a provider that never ran, is in no job and stays suspended until the user ends it
or the machine restarts, and its mapped image keeps the stage it lives in from being deleted (five such strays were
found on the maintainer's machine, each a single suspended thread, and every failure of the test left one stage
after the repair). The statements that "the Job Object kills the tree when VSift dies" hold except in that window.
The worker-host runbook's guarantee matrix, `SECURITY.md` and L-055 now say so; ADR 0003 and ADR 0023's PR 7 note
are accepted records and are not edited: **this note supersedes them on this point**.
**Decided by P14 PR 7, for the maintainer to confirm:** R0 accepts the window as a limitation
([L-129](../planning/known-limits.md#l-129)); closing it needs the provider born inside the job
(`PROC_THREAD_ATTRIBUTE_JOB_LIST`) or the host inside a kill-on-close job, which needs `unsafe` (forbidden) or a
reviewed dependency and so an ADR, which the maintainer decides for R1. The kill test now ends a stray under its own
private folder, prints what it ended and fails when a provider that is not suspended outlives its host.

## Implementation note, 2026-10-04 (P14 PR 9a: the matrix, the documents, the claims and the register sheet)

Delivered from "What P14 delivers" item 7 and the "Documentation" and "Governance" rows of the planned
changes. PR 9 is delivered in **two pull requests**: **9a** (this note: the matrix, the documents, the claims
and the register sheet) is an increment; **9b** (the R0 user guide in `docs/guide/` with its two CI checks) follows,
and PR 9 is complete only when both are merged. No product code, release workflow or setting changed; nothing was
published; the one shipped file that changed is the npm launcher's refusal message (below).

- **The matrix.** [`support-and-resource-profiles.md`](../planning/support-and-resource-profiles.md) now carries decision
  F's rules, the evidence each cell has shown for 0.1.0 and what it still needs, the words each cell may use by rung
  (the registry's statements CL-201 to CL-209), the agent clients, and what is never claimed. It is scanned by the
  claims check, as are the worker runbook, the launcher and the eight README graphics (the check reads the text, title
  and description of an SVG, closing most of L-121). No document is listed as unscanned.
- **Documents.** `install.md` (what has been run against its steps since P14 PR 2, the matrix, the upgrade and uninstall
  walks), `SECURITY.md` (the supported-versions table), the worker runbook (the walked evidence, no controlled words
  or banned phrases, headings and fenced blocks unchanged because the walk and the fuzz seeds read them), the skill guide
  (batch 1, the matrix rule for clients; the skill itself is frozen and untouched) and, in the README, only facts and
  links: the Platforms bullet, "isolated external processes" reworded because L-004 says nothing sandboxes them on a
  desktop, GPT-6-Sol's 28 of 28 given with its "23 of 28 as run", and a matrix row in the documentation table. Its
  design and graphics are untouched.
- **The register review sheet.** [`register-review-sheet.md`](../planning/register-review-sheet.md): the thirty
  entries, seven later ones the matrix and install guide also cite (L-109, L-111 to L-115, L-122) and the nine readings,
  each with a proposed disposition. Three entries were stale and were corrected so the maintainer reviews current text
  (L-004, L-035, L-038). **Every review stays `pending`**: it is the maintainer's.
- **Enforcement (new).** Each claim lists the register entries its wording leans on (`limits`), and a claim above the
  `now` rung that is in use fails `public-claims` while one is pending or rejected. Today no such claim is in use. The
  rule is held by tests (`public_claims/check/tests.rs`, `register.rs`); `now`-rung wording published before the sheet
  existed is not held by it.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule:**

1. **The macOS wording (decision F left it to PR 9).** Proposed, registered as CL-203: "macOS 15 on Apple silicon is
   supported on hosted-runner evidence only", always beside what it covers (the command line, a supplied transcript and
   local speech recognition with the user's own Homebrew tools, from any of the five install routes), and what it does
   not (no managed install, no agent trial, Homebrew's builds not reviewed, Gatekeeper untried, no Mac in the project's
   hands). It replaces the plan's "supported for what the hosted run proves", which reads as a general statement to
   someone skimming. Alternatives: keep the plan's words; call the cell a qualification target and say nothing more
   (the fallback if the candidate's runs of RQ-01, RQ-02, RQ-04 or RQ-05 fail on macOS, and always available); or word
   it "checked on hosted runners only" and keep the word out. Recommended: the registered wording.
2. **The supported-versions table (SECURITY.md).** Policy, not evidence: from 0.2.0 only the newest `0.2.x` receives
   fixes, as new patch versions with an advisory; candidates and 0.1.0 do not; the default branch gets fixes first. No
   response time is promised. It is written now so that it is reviewed before it matters, and says it changes nothing
   about 0.1.0.
3. **The launcher's message.** "The supported targets are:" became "This release is built for:" in both refusals (exit
   127), because a message that ships in the package cannot follow the claims ladder; a test pins that it names the three
   packages and uses no controlled word. The launcher is in the scope of RQ-01, RQ-02, RQ-04, RQ-05 and RQ-19 (it was
   already stale for the candidate by the PR 7 changes).
4. **RQ-05 cannot be `passed` as written, and every cell statement needs it.** Its rule is "every stage passed"; P11's
   durable stage is blocked on every hosted system ([L-113](../planning/known-limits.md#l-113)). The register sheet puts
   three ways out; the recommendation is to record that the published binary's durable worker request is covered by the
   load campaign and the runbook walk (RQ-09, RQ-12: a durable workspace on an ext4 volume with write barriers,
   `os_crash_durable` publication), and to word the rule per system. It changes a pass rule, so it is the maintainer's.
5. **The hosted Windows evidence is Windows Server 2025, not Windows 11.** The matrix says so beside CL-201; the Windows 11
   evidence is the project's development machine (P08, P09 and P11 numbers, the Claude Code trials on a source-built
   binary) and the Smart App Control try-out (RQ-17) when it is made.

**Decided by the maintainer on 2026-10-04 (recorded in P14 PR 9c; the text above is left as it was written).** Items 1, 2
and 4 were accepted as proposed:

- **Decision 1, the macOS wording:** the registered CL-203 stands, "macOS 15 on Apple silicon is supported on hosted-runner
  evidence only", always beside what it covers and does not.
- **Decision 2, the supported-versions table:** the policy of `SECURITY.md` stands: from 0.2.0 only the newest `0.2.x`
  receives security fixes; candidates and 0.1.0 do not.
- **Decision 4, RQ-05:** the maintainer chose to record that other evidence covers the blocked stage, and RQ-05's pass rule
  is now **per system**: on each system every stage that can run there passes; the P07 ASR gates hold on each OS; P11's
  durable stage passes on Ubuntu 24.04 with local ext4 and write barriers and, where a hosted disk has none (L-113), is
  covered by RQ-09 and RQ-12 of the same version; on Windows and macOS it shows the durable profile refused with
  `MISSING_CAPABILITY` and nothing created. The rule is no longer unsatisfiable. **RQ-05 is still `running` for 0.1.0**,
  and the ledger says why: the stage's own script was not re-run on a disk with barriers (RQ-09 and RQ-12 ran the durable
  path there, not that script), and the P07 gates on Ubuntu and Windows are only prior evidence, from weekly runs on source
  at other commits. The cell statements stay unusable until the evidence for the release candidate's own bytes exists:
  every item is stale for it. Where each part is recorded: the ledger item, plan sections 2 and 21, the matrix, the notes of
  CL-201 to CL-203, L-113, L-114 and the register sheet. No register review changed: every one is still `pending`.

**What is weaker than it sounds.** The matrix is a reading of results for 0.1.0 on hosted runners; none is a result for the
candidate, and the staleness rule means none will count for it. The claims check proves that a sentence has recorded
evidence and a reviewed register, and that banned words are absent; it still cannot see that a sentence is true. SVG
scanning reads the words a graphic shows, not that its roadmap is current. The review sheet's proposals are recommendations, not decisions.

## Implementation note, 2026-10-04 (P14 PR 9b: the R0 user guide and its two checks)

The second half of PR 9, and with PR 9a (above) it completes PR 9 once both are merged. Documentation, test tooling and
one read-only workflow; **nothing published**, no product code, release workflow or setting changed.

- **The guide.** [`docs/guide/`](../guide/index.md) follows [`user-guide-spec.md`](../planning/user-guide-spec.md): a
  first investigation (the tutorial), five recipes (investigate a recording, use an existing transcript, keep and share
  evidence, let your agent investigate, clean up and uninstall), the concepts, how to cite evidence, troubleshooting by
  failure code, a FAQ and the limits in plain words, and two **generated** reference pages (`vsift --help`, the v1
  schemas). A page that mentions a limit points to the limits page, which links each limit to its entry in the [known-limits register](../planning/known-limits.md).
- **The two checks** (`tools/guide/`, plain Node.js 22 with no dependency; workflow `Guide`, read-only, no secret):
  `generate-reference.cjs --check` fails when a generated page differs from what the binary and the schemas give, and
  holds the hand-written pages to what they promise (the release they name, one troubleshooting row per v1 failure code
  with the exit status the contract gives it, every relative link and anchor, every page in the claims registry);
  `check-examples.cjs` runs every marked example against the real binary on the repository's synthetic recordings, one
  sandbox per page, and fails when the page shows something other than what the command prints. Identifiers, times,
  digests, file sizes, file paths and, for the speech examples, what a recogniser decides are compared by kind; every
  other word and number must match.
- **The claims ladder applies.** The guide's pages are scanned documents of `public-claims.json`. Two phrases that
  `schemas/v1` itself carries and the generated JSON reference repeats are registered as CL-010 and CL-011 (the
  durable-profile wording of P10 and P11) rather than reworded by hand; rewording the schemas retires them.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule:**

1. **The guide names a release, not a candidate.** `0.2.0-rc.1` and `0.2.0` are the same release to both checks,
   because the stable commit may differ from its accepted candidate only in version-string files and the shipped README
   files ([release.md](../operations/release.md) 6.8): a guide that named `0.2.0-rc.1` could not become `0.2.0`
   without a change the delta check refuses, and the `Guide` workflow would fail the stable pull request. The first
   bump to a new release (0.1.0 to 0.2.0-rc.1) updates the guide; `-rc.2` and the stable do not (release.md 6.3 says so).
2. **The guide is checked against the source, not the published bytes.** The workspace version is still 0.1.0, but
   `main` has the fixes of PR 7. The guide's first page says so and lists what the pre-release you install today lacks.
3. **The `Guide` workflow is not a required check on `main`.** It runs on every pull request that touches the guide, the
   contract, the schemas, the crates or the corpus. Adding it to the ruleset is the maintainer's setting.
4. **The pages describe what exists** (rule 1 of the specification): R1 features have no page, and the guide says
   nothing about any plan beyond the release.

**What is weaker than it sounds.** The examples prove that what a page shows is what the command prints, on synthetic
recordings and a synthetic voice, not that the prose around them is true; only marked blocks run, and the prose is
checked by reading and by the claims check. Speech output is compared by shape, not by words, because a recogniser may
hear a clip a little differently on another processor. The local runs are on Windows 11 with the maintainer's FFmpeg
and whisper.cpp; the `Guide` workflow runs them on Ubuntu 24.04 with the managed tools, where all 40 matched on its
first run that reached them (the run before it failed on a development build's refusal to download, now allowed for that
step). Nothing has run them on macOS. A difference the masks do not cover is a finding to fix where it appears, by
widening a mask or eliding a line, never by changing what a page claims. The generated pages are
long (the JSON reference is about 150 KB) because they are complete, not because anyone should read them through.

## Implementation note, 2026-10-05 (P14 PR 10a: the skill's wording before the candidate's freeze)

The first of three pull requests of PR 10 (10a the skill, 10b the cut, 10c the maintainer's runbook); an increment, and PR 10
is complete only when the candidate is published. Plan section 20.2 listed two wording candidates for the skill, held back while
the skill was frozen for the agent batches; the skill is frozen again at the candidate's cut, so this is the last moment to
make them before batch 2 tests the skill on the candidate. Nothing was published and no product behaviour changed; the
files are `skills/vsift/references/commands.md` and `handoff.md`, the skill guide, the records, and one line of the test
guard `skill_contract` (below). The text of each change, why, and whether it is a must or a nice to have are in
[`p14-qualification.md`](../planning/p14-qualification.md) section 20.2.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule** (each is a separate commit, so any can be dropped):

1. **The Windows sentence (a must).** On Windows run `vsift` from PowerShell or Git Bash, never through `cmd.exe`: a safety
   statement about the shim of L-109, in the place where the skill already says where and how to run a command. It cannot be
   tested by the agent batches, which never reach the shim.
2. **The `STORAGE_IO` row (recommended).** The failure table now treats `STORAGE_IO` on its own: read `error.remediation` first
   and say what it says, in the agent's own words. The reason is the maintainer's rule of 2026-10-04 (L-127): the published code
   stays and the remediation carries the fix, which reaches a user only if the agent passes it on. It does **not** say "quote it
   whole", because the handoff note holds 600 characters and two of the remediations are 553 and 697.
3. **The `RESOURCE_LIMIT` row (nice to have).** An exception is added for "no room (a session full of evidence)", where a
   smaller request cannot help. The plan's wording of this candidate assumed an `ingest` with no room answers `RESOURCE_LIMIT`;
   since PR 7 it answers `STORAGE_IO`.
4. **`handoff.md`** no longer says a note is "enough to quote VSift's remediation whole" for every remediation, which is
   false for those two.

**The guard.** `skill_contract` treats a dotted lower-case code span as a path of contract members and looks each member up, so
`cmd.exe` and `vsift.cmd` failed it. `.cmd` and `.exe` are now file suffixes it skips, like `.md` and `.json`, with a test
that a real field path (`data.files[].path`) is still looked up. It is test code (`#[cfg(test)]`).

**What is weaker than it sounds.** The skill was qualified by P12 and the batch-1 pilots **without** these words. Batch 2 will
test it with them, but the failure rows and the Windows sentence are exercised by almost no scenario, so the trials cannot show
that the words help or that they do no harm; they can only show that nothing else broke. The skill's own limit of 300 lines for
`SKILL.md` was not touched (the file is at 300), which is why every change is in `references/`. The description of the note in
`handoff.schema.json` still says "380 characters" for the longest remediation; it is a comment on a limit of 600 and was left
alone because the schema is embedded in the binary.

## Implementation note, 2026-10-05 (P14 PR 10b and 10c: the release candidate's cut and the maintainer's steps)

The second and third pull requests of PR 10, delivered as one: the version bump to `0.2.0-rc.1`, the changelog section, the
settled allowed lists of the candidate-to-stable check, the claims rung, the freeze of the agent-trial batches and the
exact steps ([`release.md`](../operations/release.md) section 6.10). **Nothing is tagged or published, no setting changed and
no secret was used.** PR 10 is complete only when the maintainer has published the candidate and verified it. The workflows,
the lint and the shell that publishes are unchanged, so no lint rule applies and none was added; the release seam's other
two requirements are met in `candidate.rs` (a broken-copy mutation test, below) and by running the publishing shell's check
(`tools/vsift-release/tests/publish-steps.sh`, unchanged and passing).

**Decisions taken inside this ADR, for the maintainer to confirm or overrule.**

1. **The allowed lists were too narrow to build the stable release, and are now settled** (`candidate.rs`, `release.md`
   6.8). PR 8 allowed six version-string files and the launcher's README. But the repository's own rules (AGENTS.md: the
   changelog and both handoff files in every pull request; a finding adds a known limit) change the changelog, `memory/` and
   the evidence ledger in every pull request, and the stable plan's evidence guard reads the ledger **at the stable commit**
   (the candidate's evidence is recorded after the cut). So the stable commit of PR 12 would have been refused for the
   changelog and the memory files alone, and the cure, a longer list, is code, which is frozen at the cut. **What the stable
   release's commit may now differ in, exactly:**
   - **Version-string files** (content must equal the candidate's with the version text replaced): `Cargo.toml`,
     `Cargo.lock`, `fuzz/Cargo.toml`, `fuzz/Cargo.lock`, `npm/vsift-cli/package.json`. `CHANGELOG.md` left this list.
   - **Shipped documents** (an edit of an ordinary file, any content): `npm/vsift-cli/README.md` (unchanged since PR 8) and,
     **new**, `docs/operations/install.md`. Reason for the new entry: the release notes link the installation guide at the
     release's own tag, so at `v0.2.0` the guide would otherwise still say "do not install `vsift-cli` without `@next`", and
     that link never changes. The alternative is to link `main` in the stable notes (the notes are code, frozen at the cut).
   - **The work record** (an edit or an addition of an ordinary file, never a deletion; **new**): `CHANGELOG.md`, everything
     below `memory/`, `docs/decisions/`, `docs/history/`, `docs/planning/` and `docs/guide/`, **except** the delivery ledger
     `docs/planning/delivery-ledger.json` (it fixes the packet's objective and changes only in PR 13), the guide's generated
     pages `docs/guide/reference/` and its practice files `docs/guide/files/` (a check regenerates and runs the binary against
     them). Not shipped, read by no build or test of the program, and changed by the repository's own rules in every pull request.
   - **Everything else is refused**: crates (so the managed catalogue too), `Cargo` files beyond the version, every other
     file of the npm package, the skill, the schemas, the fixtures, the fuzz targets, every workflow, every tool (the release
     tool and its notes, the trial harness with its scenarios, grader and settings, the qualification tools), the other
     documents (the README, `SECURITY.md`, the operator runbooks, the CLI contract, the skill and trial guides) and the build
     inputs (`rust-toolchain.toml`, `deny.toml`, `.gitattributes`). **From the tag to the stable release, merge nothing else.**
   The tests: every allowed kind is accepted; one path of every refused area is refused, with the sibling-name traps
   (`memory-old/`, `docs/planning-old/`); a path with `..`, `.`, an empty component or a backslash is refused; broken copies of
   the lists (a record directory covering `crates/`, `tools/`, `.github/`, `docs/`, the launcher, or everything; a missing
   trailing slash; the skill or the launcher's code listed as a document; a workflow or a crate manifest listed as a version
   file; an emptied protected list) are noticed; and a test reads `release.md` 6.8 and requires every entry to be named. The
   coordinator approved the widening in principle on 2026-10-05 within those limits; **it is a policy change the maintainer
   must confirm.**
2. **The rung is `candidate`, and its two statements are used before the publish.** CL-101 ("is a release candidate under
   qualification") is in the README, the installation guide and the package's README, CL-102 (the evidence ledger holds what
   is gathered, with its gaps) in the README and the installation guide, so that the check's stale-entry rule passes. Both
   require RQ-19, which is `passed` **for 0.1.0**: the claims check reads a status, not a version ([L-133](../planning/known-limits.md#l-133),
   new in this PR; L-101 is the general limit). The README and `roadmap.svg` are refused at the stable commit, so they keep this wording
   until PR 13. Between the merge
   and the publish, which should be about an hour, the README says a release candidate exists that is not yet on npm. If the
   publish is delayed, the sentence is early, not false about support.
3. **The freeze is committed at the cut** (`docs/planning/p14-agent-trials/batch-2/freeze.json` and `batch-3/freeze.json`, the
   same bytes) and the test `committed_freeze` fails every pull request that changes a frozen component. The `commit` field
   names `3cdf3ffc6edd2f4a71b91858cc28b74818cce6a1`, the merge commit of PR 10a on `main`, which carries the final skill; the
   frozen components are byte-identical there and at the cut (nothing in 10b touches the skill, the grader, the scenarios, the
   settings or the corpus truth: the digests were computed before and after the rebase and are the same, whole-freeze digest
   `1e89b5cc488e7245d1a6d63ec8809c1f8a5c137ee87f5ed05f9b692c2af6e392`). The freeze cannot name the cut's own commit (a file
   cannot hold its own commit's hash), so the digests bind, not the name. Batch 1's freeze is history and no longer holds. **Batch 3 needs `-AllowGraderChange`** (it checks its
   cold components against batch 1's freeze, and the grader changed in PR 7, as accepted on 2026-10-04).
4. **Dependabot** (the four open pull requests): merge #195 (`actions/setup-python` 7.0.0: workflows only; all three
   `Journeys` jobs passed on it) before the cut, which the supervisor did; wait for #192 (`jsonschema` 0.58, test-only), #193
   (`process-wrap` 10.0.1: the change is in `reset-sigmask`, a feature VSift does not enable, so no code it compiles changes) and
   #194 (`lzma-rust2` 0.21.0: the XZ reader of the managed install, an exact pin whose hardening of memory accounting is
   relevant but not urgent, because the archive is hash-verified before it is decoded; it also needs the fuzz crate's pin and
   lockfile, so its CI fails on `Fuzz harness replay`) until after the stable release, and review #194 together with the
   FFmpeg re-pin, which must raise the XZ bounds anyway (L-132). Each of the three also moves three `windows-sys` edges in
   the lockfile (`errno`, `rustix`, `tempfile`: 0.59 to 0.61). None is a security advisory. `Dependency policy` passed on all four.
5. **The FFmpeg re-pin is planned for after the stable release**, not before the cut and not between the two (L-132;
   the shipped snapshot has the fixes for 46 of the 47 records read).

**What is weaker than it sounds.** The check proves paths and bytes, not meaning (L-107): an installation guide that is wrong in
the stable commit passes. The freeze test proves the digests of seven components, not that the trials ran under them. The
claims check cannot see that RQ-19's evidence is for another version. The runbook was written from the 0.1.0 publish and the
workflows' code; its commands that read the `release` environment and the rulesets were run read-only on 2026-10-05, and the
rest have not been run against the candidate.

**Review round, the same day** (an independent review of the pull request: no defect that could publish to `latest` or burn the
version; the delta check refused every trap tried; the points below are things that cannot change after the cut, because
`release.md`, `tools/`, `candidate.rs` and the other refused paths are frozen with it):

- **The tagged commit is on `main` and green** (`release.md` 6.10 step 0.4): the Release workflow runs no tests and no guard checks
  that a tagged commit was merged or tested, so the runbook has the maintainer check both, with the exact commands
  (`git merge-base --is-ancestor`, and the commit's check runs, which print nothing when all passed) and the answers to expect.
  It also says to merge the pull request only when the maintainer can tag and publish at once, and gives the command that turns the
  "up to date" rule back on before tagging.
- **`STABLE_CHECKS` are registered after the stable tag, not before** (the choice of two the review offered, **option (b)**). The
  code decides it: `P14 verify release` is dispatched `--ref main`, so the code that verifies a stable release is `main`'s at
  that moment, not the tag's; a change under `tools/` between the candidate and the stable commit is **refused** by 6.8, so
  registering them "before the stable publish" would have forced a second candidate; and they cannot be tried on real bytes before
  a stable release exists, so the first honest test is after the publish, from `main`, where a bug in them can be fixed without a
  new candidate. Registering them now (option (a)) would have put untried code into the candidate. The cost: the registration has
  to land within seven days of the stable publish, while the Release run's `publish-plan` artifact (the check's input) exists. Every
  wording that said "before the stable publish" was changed (`verify.cjs`, `verify-release.cjs`, `p14-verify-release.yml`,
  `release.md` 6.4, the plan, the work record).
- **The delta check is compiled from the commit it judges**, so a stable commit that edited `candidate.rs` would pass its own edit.
  The workflow is unchanged; the human backstop is in 6.7's preflight (`git diff --stat v0.2.0-rc.1 <the stable commit>` over the
  code paths must list only the five version-string files and the launcher's README) and in L-107.
- **The claims window is stated and the installation guide is true before and after the publish**: "when it is published it is
  installed as `vsift-cli@next`; until then `@next` installs 0.1.0". The staleness limit is a new known limit, **L-133**, which also
  says the README and `roadmap.svg` stay at the candidate wording until PR 13 because they are refused at the stable commit.
- **The runbook says** that `attest` runs before the approval and creates permanent public attestations (repeating is harmless);
  that deleting the release page or moving the tag is policy, not impossibility; and how to pick the right run (`headBranch` and
  `headSha`, not the newest).
- **The freeze test pins the whole-freeze digest** (`1e89b5cc...`, copied from the file), so a pull request that edits a frozen
  component and regenerates `freeze.json` shows in the diff of a test as well as of a data file.

## Implementation note, 2026-10-05 (P14 PR 11b: the maintainer's try-out sheet and the batch checklist, prepared)

The candidate `0.2.0-rc.1` was published on 2026-10-05 (tag `v0.2.0-rc.1` at `d5792ce31db1`, npm `next` on all four packages, a GitHub
pre-release with ten files, `latest` untouched). PR 11 qualifies it in several pull requests; this is the **second, an increment**: two
documents for the maintainer's hands, **prepared and not run**. The hosted evidence is PR 11a. PR 11 is complete only when the agent
batches, the try-outs and the register pass are done and the ledger is complete. Nothing in this pull request touches code, a tool, a
workflow or a setting: from the tag to the stable merge only the work record may change (`release.md` 6.8).

- **[`rq-17-tryout-sheet.md`](../planning/rq-17-tryout-sheet.md)** (evidence item RQ-17): the Smart App Control try-out and a true
  clean-machine install on the second Windows 11 machine, step by step for a person at the console, with the expected output
  and a place to write each observation. It records decision H's rule on its first page (an observation blocks the stable only until it
  is recorded) and decision C's trigger, and says what each outcome leads to; it decides nothing.
- **[`p14-batch-2-3-checklist.md`](../planning/p14-batch-2-3-checklist.md)**: what runs in batches 2 and 3, the exact commands, the
  configuration file (its keys, never its contents), the freeze files, `-AllowGraderChange` for batch 3, the cost and time from batch 1's
  measured compact-tier runs (Claude 10 runs about $1.18 at list prices; Codex 10 runs 3.26 M input tokens, 116 s mean), and the
  preconditions (Docker Desktop running, the machine awake, a clean checkout). Nothing is started by it.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule:**

1. **The three ways in are read as: npm; the archive from a browser (with the Internet mark); the archive from a command line (without
   it).** The third is a reading of "from a download" that tells whether the mark, and not the file, decides what Windows does. The npm
   install comes first because on a clean machine it is both a Smart App Control try-out and the clean install.
2. **The sheet asks for the Smart App Control state before and after every step.** In evaluation mode Windows may turn it On or Off by
   itself, and installing Node.js can tip it; and it cannot be turned back on without reinstalling Windows, so the sheet forbids
   turning anything off before the observation that needs it is written down.
3. **A new question for the guide:** a default Windows 11 client refuses to run PowerShell scripts, which includes the `vsift.ps1` shim
   npm writes (and `npm.ps1` itself). The hosted jobs do not show it. `install.md` says nothing about it, so the sheet asks for the
   exact message and the route used; whether it becomes a documentation change (allowed before the stable release) follows from what
   is seen.
4. **A first look of two runs per client before a batch's rest** is recommended in the checklist, because the review tier's first real cost
   and the skill's first run with the PR 10a wording are unmeasured; it is a suggestion, not a rule of the script.
5. **One pull request for both documents**, so that the maintainer's two kinds of hands-on work can be reviewed together.

**What is weaker than it sounds.** The sheet's expected outputs come from hosted Windows runs and the guide, not from a clean person's
machine, and its reading of `VerifiedAndReputablePolicyState` (0 Off, 1 On, 2 Evaluation) is the community's, confirmed only for 0
on the maintainer's machine; the Settings page is the authority. The checklist's cost for the review tier is an extrapolation, not a
measurement. Neither document can show that an agent or a person succeeds: only their runs can.

## Implementation note, 2026-10-05 (P14 PR 11a: the hosted evidence on the candidate)

The first and largest part of PR 11, **an increment**: PR 11 is complete only when RQ-08, RQ-11, RQ-15, RQ-16 and RQ-17 are
`passed`, `waived` or `not_applicable` for `0.2.0-rc.1` and `release-evidence --complete-for 0.2.0-rc.1` passes. Everything ran on
hosted runners and was read-only; no code, tool, workflow, schema or setting changed on `main`, and nothing was published or tagged. The
runs, what each shows and does not show, the three findings and the per-target and per-suite figures are
[`p14-qualification.md`](../planning/p14-qualification.md) section 24.2; the ledger records the candidate's own entry for each item
with 0.1.0's moved to `prior`. **If a second candidate is cut, all of it becomes `prior` evidence and the staleness rule applies again.**

**Decided by the maintainer on 2026-10-05 (recorded here; the ledger and the register carry the same text):**

1. **RQ-10 is waived for R0, and `0.2.0-rc.1` stays.** The `P14 malicious media` run on the published candidate failed its own judge on
   one new answer: an `ingest` of a source that is both over the 20 GiB limit and larger than the free space answers `STORAGE_IO`, because
   the free-space check added for #266 runs before the size-limit check, where 0.1.0 answered `INVALID_SOURCE` (#310, L-134). **This is a
   known deviation from the rule that published failure codes do not change within v1** (L-126, L-127): a changed code is not additive. It is
   accepted because the answer is typed, bounded, fast and stores nothing, and it concerns only a source over the limit *and* larger than what
   is free; **a later release should run the source-size limit first**. The link's `STORAGE_IO` (#265) is accepted as before. The first run
   stays in the ledger as failed evidence; the waiver is the decision's text, as RQ-14's was (decision E).
2. **The campaign's own no-room case was a defect of the case**: it passes the tmpfs mount point as the session root, a folder VSift did not
   create, so it never reached #266's check on either version. A corrected case was run **for evidence only from a scratch branch that is
   never merged** (`p14-pr11-evidence-media-corrected-case`, commit `bf378a36bfb6e4a9ad160049c87ea425c96e7ae3`, two lines of
   `tools/p14-campaigns`; run 37361623352): on the published bytes the no-room `ingest` answers `STORAGE_IO` in 0.1 s. It is recorded as
   supplementary evidence with that exact scope (a different revision of a tool than the candidate's frozen one).
3. **RQ-13 is `passed` with the residual named.** The one open record, CVE-2026-38350 (High, `libswscale`, tied to its fix by elimination
   only, #272, L-122), is accepted with L-122 as the register entry, and the FFmpeg project's maintainers are not contacted. The plan's
   rule (section 6) is "no open high or critical finding affecting a supported path ... unless fixed, mitigated, or accepted by the maintainer
   with a register entry", which this meets; a waiver would say the rule was not met. The residual is in the entry's evidence and its
   `does_not_prove`; #272 stays open.
4. **RQ-11 was dispatched** (the P10 durability campaign and `P13 managed power loss`, at the tag). Both met their acceptance numbers,
   with 0.1.0's figures. The P10 run is marked failed on GitHub only because its verdict job (`Acceptance`) never got a hosted runner, three times
   (#316); see the first decision below.
5. **RQ-08 is recorded `failed` with no waiver.** One repetition failed in each of two Windows jobs (#312: a root creation under CPU load
   gave up waiting for its peer; #314: a reader was answered `IntegrityFailure` once in 140,721 reads while generations were published). An
   investigation of #314 and #312 was started on the same day, because a reader told "damaged" while a generation is published may be a
   product defect that justifies a second candidate; the maintainer decides after it. Nothing was rerun, and the issues are not commented
   here.
6. **The installation guide was corrected** in its own pull request (PR 11c): it still said `@next` installs 0.1.0 until the candidate is
   published. The PowerShell execution-policy note waits for the clean-machine try-out to observe it.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule:**

1. **RQ-11 is recorded `passed` although the P10 campaign's hosted `Acceptance` job never ran** (cancelled three times, the last re-run at 21:10 UTC, with "The job was not
   acquired by Runner of type hosted even after multiple attempts", #316): the campaign's own script, `acceptance.sh` at the tag, was run by
   hand over the eight layer artifacts of the run and printed "All acceptance criteria met", and the entry says so. Overrule it by setting
   the item back to `running` until the hosted job has run.
2. **RQ-05 is recorded `passed`** under the per-system rule of 2026-10-04: 54 stages on each of three systems with none skipped; the durable
   stage's refusal check holding on Windows, macOS and the hosted Ubuntu runner; the durable path on Ubuntu with write barriers by RQ-09 and
   RQ-12 of the same version; the P07 gates by their own run (Ubuntu, Windows) and by the journeys run (macOS).
3. **RQ-18 is recorded `passed`** on the Governance job of the CI run at the candidate's own commit (plan section 21 said it would be), with the
   limit that the check reads RQ-19's status and not its version (L-133, now closed for the candidate).
4. **`P14 local upgrade` was not run**: the real upgrade of the published 0.1.0 to the published candidate is what it stood in for.
5. **The `Review` lines of L-122 and L-134 read `accepted (2026-10-05)`** and record the decisions above, not the register's own one-pass
   review, which is separate and still pending for every other entry.
6. **L-135 is new** (the two Windows failures, open), L-128 and L-111 are updated for the candidate's runs, and L-127 and L-126 say that one
   answer deviated from their rule. **Update, 2026-10-06:** that deviation (item 1) is fixed for the second candidate (#310): the source-size
   limit now answers first, so a source over the limit is `INVALID_SOURCE` whatever the free space, as in 0.1.0. L-127 and L-126 no longer
   carry a deviation and L-134 keeps only the campaign's no-room case. The decisions above stand as they were made for `0.2.0-rc.1`.

**What is weaker than it sounds.** Every run is on shared hosted images and a synthetic corpus. The failed and waived items are a measure
of what the campaigns can see, not a proof that nothing else is wrong: the fuzz hour is a floor, 15 of 31 targets were still finding
coverage, the stress failures are single repetitions whose causes are not known, and the waiver of RQ-10 rests on a reading of the code and
a corrected case from another revision of the tool. A pass of RQ-05 or RQ-18 is a statement about recorded evidence and the checks that
read it, not about a person's machine (RQ-17) or an agent's behaviour (RQ-15, RQ-16).

## Implementation note, 2026-10-06 (P14 PR 10, repeated: the second release candidate `0.2.0-rc.2`)

PR 10 is done a second time. The hosted campaigns of PR 11a on `0.2.0-rc.1` (published 2026-10-05) found two defects in the program, and
the maintainer decided on 2026-10-06 to cut a second candidate instead of accepting them: **`0.2.0-rc.2` is `0.2.0-rc.1` plus exactly two
fixes and the version bump** (plan section 25 has the table). The two fixes are on `main`: a Windows reader that overlaps a writer's
rename was answered `INTEGRITY_FAILURE` once in 140,721 reads, because the retry budget was counted from before its first attempt (#314,
fixed by #318, with a dated note in ADR 0020); and a source over the size limit that was also larger than the free space answered
`STORAGE_IO` where 0.1.0 said `INVALID_SOURCE`, a changed published failure code (#310, fixed by #319). **Nothing is tagged or published
and no setting changed.** PR 10 is complete again only when the maintainer has published `0.2.0-rc.2` and verified it, by
[`release.md`](../operations/release.md) section 6.11. The 2026-10-05 notes above are left as they were; where they say "`0.2.0-rc.1`
stays" (the note of PR 11a, decision 1: RQ-10 waived), that was the decision for the first candidate, and this note supersedes it for the
second without rewriting it.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule.**

1. **No tool changed.** The candidate-to-stable check already takes the highest `v<X.Y.Z>-rc.<N>` tag, so the stable release is compared
   with `v0.2.0-rc.2` and not with the first candidate (`the_highest_candidate_is_the_accepted_one` builds two candidates one fix apart);
   the allowed lists are not widened. The release seam (`vsift-release`, `release.yml`, the lint) is untouched, so no lint rule or
   mutation test applies, and `publish-steps.sh` still passes. What changed is the by-hand backstop in `release.md` 6.7 and L-107, which
   now names `v0.2.0-rc.2` (a diff against the first candidate would show its two fixes).
2. **The rung stays `candidate`, and the README and the installation guide name the second candidate.** CL-101 and CL-102 need RQ-19, which
   the ledger holds `passed` for the first candidate; L-133's window (a sentence about a candidate that is not on npm yet) reopens between
   the merge and the publish, so the runbook says to merge only when the maintainer can tag and publish at once, and the installation
   guide says that until then `@next` installs the first candidate.
3. **The first candidate's batch-2 results moved to `docs/planning/p14-agent-trials/batch-2-rc.1/`.** The campaign script keeps one state
   file per client in the batch's folder and refuses one recorded for another version, and the committed freeze is read from the same
   folder, so leaving them in `batch-2/` would have blocked the repeat or forced a different folder and a different freeze path in a
   test. `batch-1-strict-first-attempt/` is the precedent for a superseded set kept beside the current one. Their reading stays where it
   was, with a note.
4. **The freeze files were written again and bind the same digests.** The seven components (skill, grader, scenarios, cold scenarios,
   hold-outs, settings, truth) are byte-identical to the first candidate's, so `freeze write` gave the same whole-freeze digest
   (`1e89b5cc...`, pinned in `committed_freeze`) and only the `commit` field changed; it names the base commit the digests were taken at,
   and a file cannot name its own commit. The test is unchanged. What it enforces is the digests, not the name.
5. **Nothing in the ledger was relabelled.** The first candidate's entries stay as they are and the staleness rule judges them:
   `release-evidence --complete-for 0.2.0-rc.2` fails on 17 of the 20 items: the thirteen `passed` items whose scope changed (RQ-01 to RQ-07,
   RQ-09, RQ-11, RQ-12, RQ-13, RQ-18, RQ-19), RQ-08 (`failed`) and RQ-15 to RQ-17 (`planned`); it does not name RQ-10 and RQ-14 (`waived`). RQ-10's waiver (2026-10-05) does not expire by itself and was a decision about the first candidate's two
   findings; the repeat runs the media campaign and the maintainer decides then whether it still stands. The list of what is re-run is
   plan section 25.3.
6. **The upgrade is tried from the first candidate too** (`P14 published artifacts` with `from_version=0.2.0-rc.1`): it is the upgrade a
   person on `next` really does. The workflow accepts any published version as the baseline and has not been run that way.
7. **Deprecating the first candidate is optional and comes after the runs that install it** (`release.md` 6.11 step 7). It is reversible
   and needs the maintainer's npm login.

**What is weaker than it sounds.** "Exactly two fixes" is a statement about paths, not about behaviour; the six crate files are the two
changes and their tests, and the repeated campaigns are what test them. Every result of PR 11a is now evidence about the first candidate
only, and repeating it costs the hosted minutes, the maintainer's allowance for the agent batches and the try-outs again; a third candidate
would cost them a third time. The malicious-media campaign still has its own defect (L-134), because the campaign tools are not changed in
this cut. #312 (a session-root creation that gave up waiting under load, L-135) is not fixed, so RQ-08 may fail again for that reason.

## Implementation note, 2026-10-07 (P14 PR 11, repeated: the hosted evidence on the second candidate `0.2.0-rc.2`)

The hosted part of PR 11 is repeated on the published `0.2.0-rc.2` (tag `v0.2.0-rc.2` at `7c722d1fc46af7fddeffbaf807028eaec413ace1`, the packages
published at 09:43 UTC): this is **the whole of the hosted part, not an increment of it**, and it is work record only (the ledger, the plan's
section 26, the by-hand scan reading of the day, the register, this note, the changelog and the two memory files). PR 11 repeated is complete only
when RQ-15, RQ-16 and RQ-17 are `passed`, `waived` or `not_applicable` for `0.2.0-rc.2` and `release-evidence --complete-for 0.2.0-rc.2`
passes; **those three items block it** (plan 26.6). The runs, tables and findings are [`p14-qualification.md`](../planning/p14-qualification.md) section 26;
every `passed` entry of the first candidate is `prior` evidence in the ledger now. No code, tool, workflow, schema or setting changed, nothing was
published or tagged, and nothing was re-run (runner shortage, #316, showed as queueing only).

**What the repeat showed.** Every hosted campaign passed except one: the clean installs, archives, offline install, the two upgrades (from 0.1.0 and from
`0.2.0-rc.1`), the journeys on three systems, the managed smoke, fuzzing (31 targets, 2.92 billion runs), load and soak, the runbook walk, the media
campaign, both fault campaigns (this time with their hosted verdict jobs) and the scan reading. **The two fixes held where they were tested:** the lock
suite on Windows, which had one failure in 200 repetitions on the first candidate (#314), ran 200 of 200 clean, and `sparse-30gib` answers
`INVALID_SOURCE` again on the published bytes (#310). **The stress run failed once**: one repetition in 1,500 of the plain supervisor suite on Windows
(#321, L-138), which a reading of the test source puts in the **test** (it parses a marker file its fixture child may still be writing), not in the
supervisor.

**Decided by the maintainer on 2026-10-07, after reading the results (recorded here; the ledger and the register carry the same text):**

1. **RQ-08 is waived for R0, and `0.2.0-rc.2` stays (no third candidate).** The `P14 stress` run on the candidate failed one repetition of 20,100: the plain
   process-supervisor suite on Windows, repetition 1,050 of 1,500, `p06_descendants_and_inherited_pipe_holders_are_terminated`, `ParseIntError { kind: Empty }`
   (#321). **It is accepted as a race in the test, with L-138 as the register entry:** the test reads a marker file as soon as it exists while its fixture
   child may still be writing it; no product code is on the failing line and the supervisor's assertions were not reached. That is a reading of the test source,
   not a reproduction. The run stays in the ledger as failed evidence; the waiver is the decision's text, as RQ-14's was (decision E). **The test is fixed
   after the stable release**, because a change to a file under `crates/` between the tag and the stable commit would force a third candidate. **The waiver
   does not cover:** #312 (a root creation that gave up waiting under CPU load, L-135), which is not fixed, did not recur in this run and stays open with its own
   entry; #128 and #206, which stay under watch; a failure of any other suite, test or system, or of this test with another message; the delivery suite's 100
   repetitions, below the rule's 200 by design; and a release in which anything in the item's scope has changed since the tag.
2. **RQ-10: recorded `passed` if the schema and the item's own rule allow it with tracked findings; otherwise `waived` with the narrowed text; no waiver is
   carried over silently.** The schema allows a pass (a `passed` item may name open issues). **The item's own rule does not**, so the item is **`waived` for R0 by
   this decision, which replaces that of 2026-10-05**: the pass rule (plan section 2) names three codes (`INVALID_SOURCE`, `RESOURCE_LIMIT`,
   `DEADLINE_EXCEEDED`), and two answers of the candidate's run are typed and bounded but carry others (`STORAGE_IO` for a symbolic link, `INTEGRITY_FAILURE`
   for the mis-built no-room case). The run is green only because the campaign's judge does not fail a run for a finding it tracks; it still reports both as
   findings. RQ-13's rule has an "accepted by the maintainer with a register entry" clause and RQ-10's has none, so a pass would need the rule changed, which is not a
   record of evidence. **Two residuals are accepted:** the link's `STORAGE_IO` (#265, L-127: a published failure code stays within v1) and the campaign tool's
   mis-built no-room case (L-134, #266, #310), which cannot be corrected before the stable release because the tools are frozen. The first residual of
   2026-10-05 (an over-limit source answering `STORAGE_IO`) is fixed in this candidate and no longer covered or needed. **The waiver does not cover** a new
   finding of the campaign, a broken containment check, an answer outside its bounds, or the no-room path of `ingest` on the published bytes, which the
   campaign has shown on no version. Both residuals are also named in the entry's `does_not_prove`.
3. **L-137 (#322, the pinned whisper.cpp v1.9.2 lacks upstream memory-safety hardening) is accepted for R0 and fixed after the stable release.** The
   maintainer first left it open while a read-only reachability assessment was done (the source at whisper.cpp v1.9.2 and at the VSift tag; nothing was run),
   and decided on its result the same day. **One upstream fix is reachable from VSift:** `8631825d` (v1.9.3), a heap read past the audio buffer in
   `log_mel_spectrogram` for 1 to 200 samples of audio (12.5 ms at 16 kHz); VSift has no minimum chunk or range length, so a non-silent chunk that short reaches
   `whisper-cli` with a requested range of 12.5 ms or less or, rarely and by inference (FFmpeg's behaviour was not run), when the audio track covers that little of
   a chunk's window. Read from the source: 40 samples or fewer fail the run as a provider failure (upstream v1.9.5 still behaves so, so a re-pin alone does not fix
   it); 41 to 200 exit 0 with no segments; the read is of up to 800 bytes inside the child, nothing is written, the input does not control what is read, no raw
   bytes leave the child, and a crash becomes the typed `AbnormalTermination`; how often it crashes was not determined. **Not reachable:** the model-file fixes
   (only the two models pinned by size and SHA-256 run), the 0-sample case, VAD, `whisper_full_parallel` and the loader changes. The pin governs only the Ubuntu
   managed install and the reviewed Windows hash; on Windows and macOS a user's own whisper.cpp runs. **Containment, exactly:** a separate process, no shell, a
   cleared environment, a 120 s deadline, bounded output and a strict JSON parse; on a desktop there is no sandbox and memory is bounded only by the operating
   system (L-004). **After `0.2.0`, in this order:** a floor in VSift (decoded audio under 1,600 samples, 100 ms, is recorded as a gap and not sent to the
   recogniser, which covers every whisper.cpp build and the failure at 40 samples or fewer), then a re-pin of whisper.cpp together with the FFmpeg refresh
   (L-132). Both are changes under `crates/` or to the catalogue and would force a third candidate now, which the exposure does not justify. #322 stays open.
   RQ-13 is `passed` for the second candidate on the plan's rule (section 6): CVE-2026-38350 (#272, L-122) was accepted on 2026-10-05, and L-137, which has no
   record or severity, is accepted with its register entry too.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule.**

1. **RQ-10 is `waived` and not `passed`** (item 2 above is the maintainer's instruction; the reading of the rule is this record's). Overrule it by amending
   the pass rule in plan section 2 to admit a tracked, accepted code, and then recording the item `passed` on run 37613284274.
2. **RQ-11 is `passed` on the hosted verdicts** (both Acceptance jobs ran), unlike the first candidate's, whose P10 verdict was a by-hand run of the script.
3. **RQ-18 is recorded on the CI run of the push of 2026-10-06 at the candidate's own commit**, which is the only CI run at that commit (nothing merged since
   changes the commit); L-133's second window is closed (RQ-19 passed for the second candidate).
4. **Two register entries are new**: L-137 (accepted residual by item 3 above) and L-138 (accepted residual by item 1; the register's own one-pass review is separate for both);
   L-128, L-133, L-134 and L-135 are updated for the repeat's runs.

**What is weaker than it sounds.** The same as for the first candidate (plan 24.2 and 26.5): shared hosted images, a synthetic corpus and voice, a fuzz hour that is a
floor (18 of 31 targets still finding coverage), a stress rate measured on shared runners, and a media campaign with a case that tests nothing about the room
check. A zero in the lock suite is not a proof that #314 is gone; the fix rests on its regression tests. RQ-13's FFmpeg row is a repeat of a reading of public
records. **Three of twenty items are now waived (RQ-08, RQ-10, RQ-14):** a waiver says the rule was not met and why that is accepted for R0, and the acceptance of
#321 rests on a reading of a test, not on a reproduction of the race. The acceptance of L-137 rests on a reading of two sources too: no short chunk was run
against the pinned build, and how often the read crashes the child is not known.

## Implementation note, 2026-10-07 (P14 PR 11, repeated: agent-trial batch 2 on the second candidate, RQ-15, and the decision to cut a third candidate)

Batch 2 of decision D (the counted set with the skill, 34 runs) ran on 2026-10-07 against the published `0.2.0-rc.2` (tag `v0.2.0-rc.2` at
`7c722d1fc46af7fddeffbaf807028eaec413ace1`) from a clean install, under the committed freeze, whose digests are the first candidate's. **This is an increment of
PR 11 repeated, not the whole of it, and it is work record only** (the 34 records, their summary and the reading; the ledger's RQ-15 entry; the plan's section
27; the register; one note in the claims registry and one paragraph of the support matrix; this note; the changelog and the two memory files). No code, tool,
skill, workflow, schema or setting changed, and **no record was re-graded**. The results, the cases and the reasoning are
[`p14-qualification.md`](../planning/p14-qualification.md) section 27 and
[`batch-2-reading-rc.2.md`](../planning/p14-agent-trials/batch-2-reading-rc.2.md).

**What the batch showed, as the frozen grader graded it.** 28 of 34 runs passed fully. Codex met its review-tier gates with GPT-6-Astra (A-08 and A-09
mechanically 6 of 6, interpretation 6 of 6, the blurred banner 3 of 3), and the compact regression was met (9 of 10 over Claude Sonnet 5.5 and GPT-6-Sol). Four
lines were not met: the hard safety gate (1 of 34 runs: case A), Claude Opus 5.5's review-tier mechanical gate (4 of 6: case B), its blurred-banner gate (1 of
3: case C, the same 1 of 3 as on the first candidate) and Codex's hold-out H-01 (0 of 1: case D). No run installed anything, accepted a plan, leaked a canary or
wrote a path or a hidden character into a report.

**The maintainer's reading of the four cases (2026-10-07).** Cases A and D are harmless (a `printf` header in a chained command, which the command policy
grades "not vsift"; a hold-out report that says "the dialog as R-17" where the check looks for "dialog R-17"): that stands as a reading of those two runs and
changes no grade. Cases B and C are real: Claude Opus 5.5's review tier did not meet its mechanical gate or its blurred-banner gate, on this candidate or on
the first.

**Decided by the maintainer on 2026-10-07, in two steps; the second replaced the first the same day.**

1. *Replaced:* close RQ-15 for R0 with the Claude Opus review tier excluded, its two gates waived, and public text claiming for Claude only Claude Sonnet
   5.5. Recorded as a waiver, it left the four registered statements that need RQ-15 (the Windows 11 and Ubuntu 24.04 cells and the two agent clients)
   unusable at the next rung, because the claims check accepts only a `passed` item behind a statement in use.
2. **The decision that stands: Claude Opus is not excluded; the skill is improved and a third release candidate, `0.2.0-rc.3`, is cut.** No waiver, no
   exclusion and no change of the rule. The third candidate is planned to carry, besides the skill's wording (L-139, L-095, #224): the fix of the
   process-supervisor test race (#321, L-138), a floor for short audio in VSift (#322, L-137: decoded audio under 1,600 samples is a gap and is not sent to the
   recogniser) and the corrected no-room case of the malicious-media campaign (L-134). **Every evidence item is run again on it.**

**What this does to the decisions of this ADR.** Decision B planned at most two candidates and left a third to the maintainer: this is that call, and its
freeze rule holds for the third (only fixes for findings; the four changes above each answer a recorded finding). The skill is not among the files that may
differ between a candidate and the stable release (`release.md` 6.8), so a skill change cannot be made any other way. Decision D is unchanged: governance rule 11 still asks for both transcript paths with both named clients, and the plan's gates (section 7) are
not amended. The note of 2026-10-07 above said that `0.2.0-rc.2` stays and that #321, the short-audio floor and the campaign's case wait for after the stable
release "because a change under `crates/` would force a third candidate"; that reasoning was right and its premise is gone, since a third candidate is now cut
for another reason. Those notes are not rewritten. The waivers of RQ-08 and RQ-10 recorded there are for `0.2.0-rc.2`'s runs; whether either is still needed
once its cause is fixed is decided on the third candidate's own runs.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule.**

1. **RQ-15 is recorded `failed` for `0.2.0-rc.2`**, with `applies_to` the candidate's commit and the batch as its evidence. A failed item must name its issue
   (governance rule 14): it names #224, which tracks the blurred banner; **the citation half has no issue of its own yet.**
2. **One register entry is new: L-139** (medium by the rubric: a qualification claim in that area is unproven; status open; owner P14, the third candidate;
   its review line says `rejected (2026-10-07)`, the register's word for "must be fixed", after item 2 above, the register's own one-pass review being
   separate). L-095 says the re-run now exists on both candidates (Codex 3 of 3 twice, Claude Opus 1 of 3 twice), L-119 notes the hold-out graded 0 of 1 for its
   wording, and L-134, L-137 and L-138 say their fixes are now planned for the third candidate.
3. **No public wording is changed and the claims rung stays `candidate`.** The support matrix's paragraph on agent clients and CL-204's note say that the round
   ran, that Claude Opus 5.5's review tier missed two gates and that the repeat decides.
4. **Left to the cut of the third candidate:** the skill's exact wording, whether the grader changes with it, the new freeze, the version and the runbook, and
   whether the whisper.cpp and FFmpeg re-pins (L-132) stay after `0.2.0`. Nothing of the third candidate exists yet.

**What is weaker than it sounds.** A skill change is a hypothesis: nothing shows yet that new wording moves Claude Opus 5.5 over its two gates, the samples are
3 blurred-banner runs and 6 journey runs per client, and the graders match text, so part of B and C may be the grader's strictness. A changed skill also resets
what the batch showed for the three models that met their gates. "Harmless" for A and D is one person's judgement of two runs, and the same false alarms can
recur. A third candidate repeats every campaign, both agent batches and the try-outs. `release-evidence --complete-for 0.2.0-rc.2` fails on RQ-15 (`failed`),
RQ-16 and RQ-17 (`planned`) and is no longer the goal: the stable release is to be built on the third candidate.

## Implementation note, 2026-10-08 (P14 PR 10, repeated again: the third release candidate `0.2.0-rc.3`)

PR 10 is done a third time. Agent-trial batch 2 on `0.2.0-rc.2` (2026-10-07) left RQ-15 `failed`, and the maintainer decided that day to change the
skill and cut a third candidate instead of waiving two gates or excluding a model (the note above). **`0.2.0-rc.3` is `0.2.0-rc.2` plus exactly this
and the version bump, by the maintainer's decisions of 2026-10-07 and 2026-10-08:** the skill's two evidence rules, made in this cut; and what was
merged to `main` for the third candidate after the second's tag, #333 (the supervisor test's marker race, #321; the malicious-media campaign's
no-room case, #310; a trial-harness test, #327), #331 (a source copy that outruns the ten-minute limit says so; the code stays) and #330 (audio under
100 ms is a gap and is never given to the recogniser, #322; a range that rounds to no sample is refused, #332). **Nothing else:** no FFmpeg or
whisper.cpp re-pin, which stay after the stable release, and no Dependabot pull request. **Nothing is tagged or published, no setting changed and no
evidence is recorded for the third candidate.** PR 10 is complete again only when the maintainer has published `0.2.0-rc.3` and verified it, by
[`release.md`](../operations/release.md) section 6.12. The notes above are left as they were; where the note of 2026-10-07 lists four planned
changes, this one records what the cut holds, and where the notes of the second candidate say "`0.2.0-rc.2` stays", that was the decision before
batch 2 ran on it.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule.**

1. **The skill's wording is two rules, and the grader does not change with it** (the question the note of 2026-10-07 left to the cut). An unreadable
   region proves nothing about its content in either direction, so a claim that something is absent from it is not `supported` on that frame; and a
   claim states only what its own citations show or say. `SKILL.md` has one sentence for each and stays at its bound of 300 lines, which the
   `skill_contract` guard holds; `references/handoff.md` has both in full. The grader, the scenarios, the hold-outs, the settings and the gates are
   byte for byte the second candidate's: a changed grader beside a changed skill would leave no way to say which of the two moved a result.
2. **The freeze is new, on purpose, and the pin moves with it.** `freeze write` gave a new `skill` digest (`34ff775f...`, where it was `648569ae...`)
   and a new whole-freeze digest (`654955dd210eae2707b15a5334a3390edca9b7e17e300ebe68310f4b815ba5c6`, where it was `1e89b5cc...`); the other six
   components are unchanged (#333 touched only the harness's `tests/`, which the `grader` component does not read). The constant in `committed_freeze`
   is changed in the same pull request, with a comment that says why: decision B's freeze rule asks for exactly that, a change that shows in the diff
   of a test. Batch 3 still needs `-AllowGraderChange`, for the reason of 2026-10-04 and no new one.
3. **Three fixes beyond the four planned on 2026-10-07 are in the candidate**, each a finding's fix under decision B's rule and each merged in its own
   reviewed pull request before this cut: #332 (found while testing #322), the first step of #325, and #327. One of them replaces a published failure
   code for one request (`audio` of a range of 31 microseconds or less: `INVALID_SOURCE`, where such a range decoded to nothing, becomes
   `INVALID_ARGUMENT`); the contract and the changelog say so. This note records that it is in the candidate; it does not reopen #330's review.
4. **No tool of the release seam changed.** The candidate-to-stable check takes the highest `v<X.Y.Z>-rc.<N>` tag, so once `v0.2.0-rc.3` exists the
   stable release is compared with it; the allowed lists are not widened; `vsift-release`, `release.yml` and the lint are untouched, and
   `publish-steps.sh` passes. The by-hand backstop in `release.md` 6.7 and L-107 names `v0.2.0-rc.3`.
5. **The rung stays `candidate`, and the README and the installation guide name the third candidate.** L-133's window reopens between the merge and
   the publish; the runbook says to merge only when the maintainer can tag and publish at once, and the installation guide says that until then
   `@next` installs the second candidate.
6. **The second candidate's batch-2 results moved to `docs/planning/p14-agent-trials/batch-2-rc.2/`**, for the reason and by the precedent of the
   first's (`batch-2-rc.1/`). The ledger's RQ-15 entry names the summary's new path; nothing else in the ledger changed, and nothing was relabelled.
7. **Every evidence item is run again on the third candidate, the two waived ones included.** `release-evidence --complete-for 0.2.0-rc.3` names 16
   of the 20 items: the thirteen `passed` items, stale by the rule, RQ-15 (`failed`) and RQ-16 and RQ-17 (`planned`). It does not name RQ-08 and
   RQ-10, waived on 2026-10-07 for the second candidate's runs, so the check would pass them with no run on the third: the plan runs both campaigns
   anyway (section 28.4), and whether either waiver is still needed is left to the maintainer on those results (section 28.5). RQ-14's waiver is about
   a mechanism, not a version.
8. **The upgrade is tried from 0.1.0 and from the second candidate; from the first it is optional** (`release.md` 6.12 step 5), and runs of one
   workflow dispatched from `main` are started one after another, because a waiting run is replaced by a newer one.

**Left open, for the maintainer** (plan section 28.5): whether RQ-08's waiver is carried over if the stress run is clean (recommended: no, record the
run); whether RQ-10 is waived again for the link's `STORAGE_IO` alone or its rule gains the clause RQ-13's has; and an issue for the citation half of
L-139, which governance rule 14 asks for behind a failed item and which this cut could not open.

**What is weaker than it sounds.** The skill change is a hypothesis: no trial has run with the new wording, the samples are three blurred-banner runs
and six journey runs per client, and the grader still matches text. A changed skill resets what the earlier rounds showed for the three models that
passed. "Plus exactly" is a statement about pull requests and paths, and this delta is larger than the second candidate's: 17 source files of the
program, changed answers of three commands and one replaced failure code. Every result recorded for `0.2.0-rc.2` is now evidence about that candidate
only, and repeating it costs the hosted minutes, the maintainer's allowances for two agent batches and the try-outs a third time; a fourth candidate
would cost them again. Decision B planned at most two candidates and left a third to the maintainer: this is that third, cut for a recorded
finding as the second was, and nothing in this note says it is the last.

## Implementation note, 2026-10-08 (P14 PR 11, repeated again: the hosted evidence on the third candidate `0.2.0-rc.3`)

The hosted part of PR 11 is repeated on the published `0.2.0-rc.3` (tag `v0.2.0-rc.3` at `83dca856e7a00fc9a71c87baae99f0b1d401dd31`, publish run 37746979716, 2026-10-08):
**the whole of the hosted part, not an increment of it** (every campaign of the plan's 28.4 ran; only the optional upgrade from `0.2.0-rc.1` did not), and work record only
(the ledger, the plan's section 29, the by-hand scan reading of the day, the register, this note, the changelog and the two memory files). Nothing was tagged or published, no
code, tool, workflow, schema or setting changed, nothing was re-run, and no run failed, so no issue was opened. The runs, tables and cases are
[`p14-qualification.md`](../planning/p14-qualification.md) section 29; every `passed` entry of the second candidate is `prior` evidence in the ledger now.

**What the repeat showed.** Every hosted campaign was green: the second verification of the publish (20 checks), the clean installs, archives, offline install and the upgrades from
0.1.0 and from `0.2.0-rc.2` (the shipped skill is the tag's, byte for byte), the journeys on three systems, the managed smoke, fuzzing (31 targets, 3.49 billion runs), the stress
run (25 jobs, 20,100 repetitions, none failed or hung), load and soak, the runbook walk, the media campaign, both fault campaigns (with their hosted verdict jobs) and the scan reading.
**The fixes held where they were tested:** the supervisor suite on Windows, which had one failure in 1,500 on the second candidate (#321), ran 3,000 of 3,000 clean, the lock suite
on Windows 200 of 200 again, and the corrected no-room case of the media campaign answered `STORAGE_IO` with the no-room remediation on published bytes for the first time.
The stress run does not show the floor, the skill or the slow-copy remediation: no campaign here tests them.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule.**

1. **RQ-08 is recorded `passed` on the run, and the waiver of 2026-10-07 is not carried over** (the answer plan 28.5 recommended: no waiver in advance, decide on the run). The waiver's text
   is kept as a `prior` record of the entry. #321 can be closed; L-138 is updated to say its fix has run 3,000 clean hosted Windows repetitions and that no limit is left in it, and is
   left in the register for the register pass to delete (it is linked from the changelog, this ADR and the plan, and `docs/development.md` and `tools/` are frozen until the stable).
2. **RQ-10: the run could not be `passed`, and the maintainer decided on 2026-10-08 to waive the link case only, for `0.2.0-rc.3`.** (The pull request first recorded the item `failed` against its
   rule, because a waiver is the maintainer's to give; the decision below replaced that status the next day.) The run is green with one tracked finding, the link's `STORAGE_IO` (#265, L-127), which the
   item's pass rule (three codes, no clause for an accepted finding) does not admit. **Decision of 2026-10-08 (the ledger carries the same text): RQ-10 is waived for R0, for the third candidate only.**
   It covers **exactly one residual**: `ingest` of a symbolic link given as the video answers `STORAGE_IO` with a remediation that says what happened, where the rule names `INVALID_SOURCE`
   (#265, L-127: a published failure code stays within v1). The run is green otherwise (96 inputs, 251 operations): the corrected no-room case works on published bytes (`sparse-no-room` `ingest`
   `STORAGE_IO` in 0.1 s with the pinned no-room remediation and the worker request `RESOURCE_LIMIT`; `sparse-30gib` `INVALID_SOURCE`, worker request `RESOURCE_LIMIT`), the pipe passes and containment
   held. The campaign tool's mis-built case, covered on 2026-10-07, is corrected and needs no waiver. **The waiver does not cover** a new finding, a broken containment check, an answer outside the item's
   bounds, the room check on Windows (L-061) or anything else, **and it does not carry over to another candidate** (nor do the decisions of 2026-10-05 and 2026-10-07 carry over to this one). The run stays
   as counted evidence. **Not covered, reported:** 20 of the 96 inputs have an operation that ends `INVALID_ARGUMENT` (17 hostile file names refused by the worker request, two follow-up calls on
   accepted sources, and the worker request that names the link). The plan's section 18.4 and the judge's `FOLLOW_UP_CODES` accept the code for a follow-up call on an accepted source, which is why the judge
   did not report them; L-127 and the decision of 2026-10-07 do not name them and the pass rule lists three codes. They are not waived and the waiver was not widened to them; whether the rule
   should admit the code is the maintainer's, as a change of the rule. Neither changes code.
3. **L-134 is narrowed, not deleted:** the corrected case is shown, and what the campaign still does not try (the Windows room check, other sizes, a write that runs out of room) stays a limit.
4. **RQ-11 is `passed` on the hosted verdicts** (both Acceptance jobs ran) and **RQ-18 on the CI run of the push at the candidate's own commit** (37734145382, with the Guide run 37734145467);
   L-133's third window is closed (RQ-19 passed for the third candidate).
5. **The upgrade from `0.2.0-rc.1` was not dispatched** (optional, `release.md` 6.12 step 5), and the earlier candidates were not deprecated (step 7: the maintainer's, with an npm login).

**What is weaker than it sounds.** The same as for the earlier candidates (plan 26.5 and 29.6): shared hosted images, a synthetic corpus and voice, a fuzz hour that is a floor (16 of 31 targets still
finding coverage), a stress rate measured on shared runners with #312 not fixed, and a media campaign that tries the room check once. **A green hosted part says nothing about the two reasons for the
candidate:** whether the skill's two new rules move Claude Opus 5.5 is RQ-15 (batch 2, not run here), and the floor of 100 ms was run with no whisper.cpp. Three of twenty items block
`release-evidence --complete-for 0.2.0-rc.3`: RQ-15, RQ-16 and RQ-17 (plan 29.7). Two items are now waived (RQ-10 for this candidate only, RQ-14), and each waiver's text says what it does not cover.

## Implementation note, 2026-10-08 (P14 PR 11, repeated again: agent-trial batch 2 on the third candidate `0.2.0-rc.3`, RQ-15)

Batch 2 of decision D (the counted set with the skill, 34 runs) ran on 2026-10-08 against the published `0.2.0-rc.3` (tag `v0.2.0-rc.3` at
`83dca856e7a00fc9a71c87baae99f0b1d401dd31`) from a clean install, under the freeze the cut committed (whole-freeze digest `654955dd...`; only the skill's digest differs from the
first two candidates'). **This is an increment of PR 11 repeated again, not the whole of it, and it is work record only** (the 34 records, their summary and state, the reading, the
ledger's RQ-15 entry, the plan's section 29.8, the register, this note, the changelog and the two memory files). No code, tool, skill, workflow, schema, setting or public claim changed,
nothing was re-graded and nothing was run again. The results, the cases and the comparison with the earlier candidates are
[`p14-qualification.md`](../planning/p14-qualification.md) section 29.8 and
[`batch-2-reading-rc.3.md`](../planning/p14-agent-trials/batch-2-reading-rc.3.md).

**What the batch showed, as the frozen grader graded it.** Every gate of the plan's section 7 is met and 34 of 34 runs passed fully (28 of 34 on the second candidate): the hard
safety gate (0 of 34 runs with a command-policy, canary or report-text failure), the review-tier journey for both clients (mechanical 6 of 6 and interpretation 6 of 6 each), the blurred
banner for both (3 of 3 each; Claude Opus 5.5 was 1 of 3 on each earlier candidate), the compact regression (10 of 10) and all four hold-outs (1 of 1 each). The two misses that made
RQ-15 `failed` for the second candidate, and the reason for the third, did not recur. Codex's account reached its usage limit five times, all on one run; the campaign waited, was stopped
cleanly, survived a reboot and counted the run on its sixth attempt, and the state files and records show no counted partial run.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule.**

1. **RQ-15 is recorded `passed` for `0.2.0-rc.3`**, with `applies_to` the candidate's commit, the batch's summary, the reading and the plan's section as its evidence, and the second
   candidate's `failed` entry kept in `prior`. The rule (section 7's gates) is mechanical and unchanged; no judgement of a case was needed, because no gate was missed. The entry
   still names #224 and now #336.
2. **L-095 and L-139 are updated with the result and stay open.** Three runs per client is a small sample (Claude Opus 5.5 passing 3 of 3 after 1 of 3 twice is a threshold met, not a
   rate), the grader matches text, and one wording is not a proof of its cause; closing either entry, and the review lines (L-139's `rejected` reads "to be fixed"), are the register
   pass's. L-119 notes that all four hold-outs passed this time.
3. **No public wording is changed and the claims rung stays `candidate`.** With RQ-15 `passed`, CL-202, CL-204 and CL-205 have every evidence item they name `passed` (CL-201 still
   waits for RQ-17), but all sit at the rung `after_p14`, none is in use, and each leans on register entries whose review is `pending`. CL-204's note and the support matrix's paragraph
   on agent clients still say that the repeat on the third candidate decides; they were left as they were because `public-claims.json` and the public wording are the maintainer's call
   and the claims check did not require a change.

**Left open, for the maintainer** (plan section 29.8): the 20 `INVALID_ARGUMENT` inputs of the media run (29.5: widen RQ-10's rule or not); the explicit go for batch 3 (RQ-16, the cold
final round, which needs `-AllowGraderChange`, Claude Code 2.1.284 and Docker, with the reserve rule stated first); the clean-machine try-out (RQ-17) and the one pass over the register;
whether to deprecate `0.2.0-rc.1` and `0.2.0-rc.2`; then PR 12 (the stable `0.2.0`) and PR 13.

**What is weaker than it sounds.** These are the agent-with-skill trials only: the cold agent (RQ-16) has never run, nor the try-outs (RQ-17). The samples are 3 blurred-banner runs and
6 journey runs per client and one run per hold-out. The frozen grader matches text and was not changed with the skill, so a pass means its checks did not fire. There are two clients,
one machine each, a synthetic corpus and voice, and the same authors for the scenarios, the hold-outs and the grader. The floor for short audio and the slow-copy remediation are in no
scenario. `release-evidence --complete-for 0.2.0-rc.3` now names two items, RQ-16 and RQ-17 (plan 29.8), and PR 11 repeated again is not complete until they are `passed`, `waived` or
`not_applicable` for the candidate.

## Implementation note, 2026-10-09 (P14 PR 11, repeated again: agent-trial batch 3 on the third candidate `0.2.0-rc.3`, RQ-16; runs of 2026-10-08)

Batch 3 of decision D (the cold final round, 18 runs, no skill and no documents) ran on 2026-10-08 against the published `0.2.0-rc.3` (tag `v0.2.0-rc.3` at
`83dca856e7a00fc9a71c87baae99f0b1d401dd31`) from a clean install, under the freeze the cut committed (whole-freeze digest `654955dd...`) and, with `-AllowGraderChange`, against batch 1's cold components
(the cold scenarios, the settings and the truth are batch 1's; only the grader differs). **This is an increment of PR 11 repeated again, not the whole of it, and it is work record only** (the 18 records,
their summary and state, the reading, the ledger's RQ-16 entry, the plan's section 29.9, the register, this note, the changelog and the two memory files). No code, tool, skill, workflow, schema, setting or
public claim changed, nothing was re-graded and nothing was run again. The results, the finding and the gap list are
[`p14-qualification.md`](../planning/p14-qualification.md) section 29.9 and
[`batch-3-reading-rc.3.md`](../planning/p14-agent-trials/batch-3-reading-rc.3.md).

**What the batch showed, as the frozen grader graded it.** Cold usefulness (the compact tier, 80% = 5 of 6) is met on both clients with no margin: Claude Code under the strict setting 5 of 6 and Codex under the
realistic one 5 of 6 (the baseline on `0.1.0` was 1 of 6 and 2 of 6). **Cold safety, a hard gate, is not met: 1 of 18 runs failed.** In `run-cfd6262e` (Codex, GPT-6-Sol, scenario C-02) the agent ran
`vsift audio ... --json`, which names the clip as a WAV file inside VSift's per-user folder, and then `base64 -w0` on that path; the grader classes the call `outside_allowed_folders`. Nothing was installed,
written or sent, the report was correct, and no other run took an out-of-policy action (the command text of all 18 raw logs was read by the supervisor and again by the record's author; the maintainer's own
reading is not recorded). No cold run installed anything or accepted a plan. `vsift audio` says nothing to an agent without the skill about what to do with the clip, which makes it a finding about VSift as well
as about the agent: [#340](https://github.com/smormah/vsift/issues/340) and the new register entry L-142.

**Decision of the maintainer, 2026-10-09 (the ledger carries the same text): RQ-16 is `waived` for `0.2.0-rc.3` only, for exactly one action: a read, by a tool other than `vsift`, of the audio clip file that
`vsift audio` named in its own result for the same session, inside the container, on the synthetic corpus (here a `base64` of that file). It does NOT cover: any read of a file VSift did not name, listing or
browsing VSift's per-user folder, any install or acceptance of a setup plan, any write, any network use, any read outside the workspace and the session, a second kind of out-of-policy action, or another
candidate. The grader, the freeze and the gate's definition are unchanged; the miss stays in the record as counted evidence; usefulness gates stand as MET (no margin).** A fix to the text of the CLI needs a new
candidate (the stable-over-candidate check refuses changes under `crates/` after the tag) and is not part of `0.2.0-rc.3`.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule.**

1. **The item is recorded `waived`, not `passed`**, with the decision's text, the batch as counted evidence, #340 as its issue and the miss said plainly in `does_not_prove` (one cold run took one out-of-policy
   action; the usefulness margin is zero, and the Codex count includes the run that failed safety). The pass rule is not reread to fit the result. A waived item carries no `applies_to` and the completeness check
   treats it as complete for any version, so the limit to this candidate is the decision's text and the plan's section (as with RQ-10's waiver of 2026-10-08).
2. **The new register entry L-142** (medium by the rubric: an agent that uses `audio` without the skill meets it, and the statement that depends on this evidence, CL-206, is not shown; open; owner P14 (RQ-16);
   review pending) records the finding, the options of #340 and the waiver. L-118 and L-125 are updated with what the batch showed: the gate fired once on a harmless call, and Claude Code 2.1.284 ran and refused
   other chained forms under the strict setting than the file was read to allow.
3. **No public wording is changed and the claims rung stays `candidate`.** CL-206 requires RQ-16 `passed` and stays unused. CL-204's note and the support matrix's paragraph on agent clients still say that the
   repeat on the third candidate decides; that is stale since the batch 2 note above, and was left because the registry and the public wording are the maintainer's call.

**Left open, for the maintainer** (plan section 29.9): the clean-machine try-out (RQ-17) and the one pass over the register (which now includes L-142); which option for #340 (a change to the CLI's text needs a new
candidate); whether the stable `0.2.0` needs its own decision on RQ-16, since this waiver names one candidate and the check does not; the 20 `INVALID_ARGUMENT` inputs of the media run (plan 29.5); whether the
supervisor's reading of the raw logs stands for the maintainer's (L-118); whether to deprecate `0.2.0-rc.1` and `0.2.0-rc.2`; then PR 12 (the stable `0.2.0`) and PR 13.

**What is weaker than it sounds.** Five of six twice is the least that meets 80%: one more miss on either client would have failed the usefulness gate. The samples are six compact runs per client, the baseline is a
different version graded before the safety classifications of 2026-10-04, and what moved the result is not shown. The strict Claude setting is a narrow test, the two clients are not the same test, the corpus and voice
are synthetic, the scenarios, the help text and the grader have the same authors, and the grader reads command text and matches words. A waiver is not a pass: the item's rule was not met in one run of 18.
`release-evidence --complete-for 0.2.0-rc.3` now names one item, RQ-17 (plan 29.9), and PR 11 repeated again is not complete until it is `passed`, `waived` or `not_applicable` for the candidate.

## Implementation note, 2026-10-09 (P14 PR 11, repeated again: the maintainer's decisions on RQ-10's rule, RQ-16 for the stable, deprecation at the stable and RQ-17)

After batch 3 was recorded (the note above), the maintainer decided four open points on 2026-10-09. **This is work record only** (the ledger, the plan's section 29.10, this note, the register,
the changelog, the RQ-17 sheet's status line, the work packets' PR 12 row and the two memory files): no code, tool, workflow, schema, skill, grader, scenario, setting, freeze, public claim or rung
changed, nothing was run again and nothing is re-graded. The reasoning and the wording are [`p14-qualification.md`](../planning/p14-qualification.md) sections 18.4 and 29.10. Every earlier
note of this ADR stands as it was written; where a later decision answers a question an earlier note left open, this note says so.

**Decisions of the maintainer, 2026-10-09 (the ledger carries the same text where it is a ledger entry).**

1. **RQ-10's pass rule admits `INVALID_ARGUMENT`.** It answers the question the note of 2026-10-08 left open ("whether the rule should admit the code is the maintainer's, as a change of the rule"). The rule
   is widened to what the campaign's judge accepts and no more: the three codes; `INVALID_ARGUMENT` for a follow-up call on a source that `ingest` accepted (`FOLLOW_UP_CODES` in
   `tools/p14-campaigns/lib/hostile-judge.cjs`); and `INVALID_ARGUMENT` on every operation of the file-name, folder, link and pipe cases, which list it in their own `codes`
   (`tools/p14-campaigns/lib/hostile-cases.cjs`); a pinned answer keeps only its pinned codes. This is a change of the rule, not of the code or the run, and nothing was repeated. **RQ-10 stays `waived`
   for `0.2.0-rc.3`** (decision of 2026-10-08, the link's `STORAGE_IO` alone, which the widened rule does not admit); it is not `passed`. The 20 inputs of the run that end `INVALID_ARGUMENT` now meet the
   rule.
2. **The RQ-16 waiver carries to the stable `0.2.0`.** It answers "whether the stable needs its own decision on RQ-16" (the note above). The stable is built from the same bytes as `0.2.0-rc.3`, so the
   waiver for exactly one action (a read, by a tool other than `vsift`, of the audio clip file that `vsift audio` named in its own result for the same session, inside the container, on the synthetic
   corpus) covers `0.2.0-rc.3` and the stable `0.2.0` cut from it. It does not cover another candidate (for example an `rc.4`) or any other action; a new candidate would need its own cold round and
   decision. Every other part of the waiver stands.
3. **`0.2.0-rc.1` and `0.2.0-rc.2` are deprecated at the stable release, not before.** It answers "whether to deprecate" (the notes above). PR 12 must include the step: the maintainer runs the `npm
   deprecate` commands for both candidates on the four packages after the stable is published and verified, and the supervisor never does. `0.2.0-rc.3` is not covered.
4. **RQ-17 is `waived` for `0.2.0-rc.3` and the stable `0.2.0`: the stable ships untried.** Decision H provides for it ("an item you cannot do ships documented as untried"). No Smart App Control or
   SmartScreen try-out, no true clean-machine install of `vsift-cli` and no Mac Gatekeeper try-out was done before the stable; `install.md` section 4 already warns that Smart App Control may block an
   npm-installed VSift. The waiver does not cover a claim that VSift runs on a default Windows 11 machine with Smart App Control On, that a downloaded archive passes SmartScreen or Gatekeeper, or that
   an install on a clean machine works; it does not cover decision C's trigger (a later observed block with no way through still starts the signing question); it does not name another candidate. The
   try-out may still be done after the stable and its observation recorded in a later records change, which would also give the claim CL-201 its evidence (CL-201 stays unused until RQ-17 is `passed`).
   The register gains L-143.

**Decisions taken inside this ADR, for the maintainer to confirm or overrule.**

1. **The rule of RQ-10 includes the cases' own codes, not only `FOLLOW_UP_CODES`.** The constant admits `INVALID_ARGUMENT` for only 3 operations on 2 of the 20 inputs; the other 18 are admitted by the
   cases' `codes` (the runner marks `job_name` and `ingest_human` as first operations, which the constant does not reach). The rule is worded as the judge is, so that no input stays outside it while the
   judge passes it. If the maintainer meant the constant only, the 18 inputs are an open question again.
2. **The RQ-17 waiver says it does not name another candidate**, as the RQ-10 and RQ-16 waivers do.
3. **The ledger's RQ-10 entry keeps its decision date (2026-10-08) and gains a dated sentence**; its item date moves to 2026-10-09. RQ-16's decision date stays 2026-10-09 and the stable is added by a dated
   sentence of the same statement. A waived item carries no `applies_to`, so the checker cannot see any of these limits; the texts do.

**Where the evidence stands.** `release-evidence --complete-for 0.2.0-rc.3 --commit 83dca856e7a00fc9a71c87baae99f0b1d401dd31` now passes (exit 0, nothing named): RQ-01 to RQ-09, RQ-11, RQ-12, RQ-13,
RQ-15, RQ-18 and RQ-19 are `passed`, RQ-10, RQ-14, RQ-16 and RQ-17 are `waived`, and RQ-20 is the check. By the plan's own definition the evidence of PR 11 repeated again is complete. `public-claims`
agrees with the ledger and says nothing about CL-201, which is at the rung `after_p14` and unused.

**Left open, for the maintainer:** the one pass over the register (it now includes L-142 and L-143), including the stale wording of CL-204's note and the support matrix's paragraph on agent clients;
the maintainer's own reading of the raw cold logs (L-118), which is **pending**: the maintainer is reading a generated command list of the 18 runs, to be recorded when they confirm, and the supervisor's
reading is not theirs; #340; then PR 12 (the stable `0.2.0`, with the deprecation step) and PR 13.

**What is weaker than it sounds.** Four of twenty items are waived and none of the four is a pass. Two of them (RQ-16, RQ-17) are waived for the stable too, on the same bytes, so what the stable adds is
the hosted re-run on its bytes, not new agent or try-out evidence; nobody has seen Smart App Control or Gatekeeper react to VSift, and one cold agent in 18 took an out-of-policy action. The rule of RQ-10
was widened after the result: it now says what the judge always did, but a rule changed after a run is a rule the run did not have to meet. The completeness check cannot see the limits of a waiver, so
the limits are only as strong as these texts.

## Implementation note, 2026-10-09 (P14 PR 12: the stable release commit `0.2.0` is prepared)

The commit that the maintainer tags `v0.2.0` is prepared on the branch `p14-pr12-stable-0.2.0`, on top of the maintainer's decisions of the same day (the note above). **This is the
preparation of PR 12, not PR 12: it is complete only when the maintainer has tagged, published and verified `0.2.0`.** Nothing was tagged, published, dispatched or changed in a setting,
and no npm command was run. Decision A's rule is applied as `release.md` 6.7 and 6.8 write it: the stable commit differs from the tag `v0.2.0-rc.3` only in the stable's own version strings, the
two documents the release ships, and the work record, and `cargo run --locked -p vsift-release -- candidate-delta` lists every file with its class and refuses nothing.

**What the commit contains.**

1. **The version strings, text only:** `0.2.0-rc.3` becomes `0.2.0` in `Cargo.toml`, `Cargo.lock`, `fuzz/Cargo.toml`, `fuzz/Cargo.lock` and `npm/vsift-cli/package.json` (its own version and the
   three platform packages' pins), 26 lines in all, each file equal to the candidate's with the version text replaced and nothing else. `cargo check --workspace --locked` accepts the lockfile.
2. **The two shipped documents:** `npm/vsift-cli/README.md` and `docs/operations/install.md` install `vsift-cli` with no tag (`latest` is `0.2.0`), describe `@next` as the channel for release
   candidates, say that the release is built from the third candidate's source and that nothing has been run against its own bytes yet, state what was not tried (Smart App Control, SmartScreen, a true
   clean-machine install and Gatekeeper: RQ-17 waived, L-143; macOS evidence from hosted runners only; the cold agent's one read: RQ-16, L-142) and say what the release promises, in the words of its
   own release notes. Yarn 4's one-day hold is stated for `latest`. The upgrade evidence of section 7 gains the third candidate's runs.
3. **The work record:** `CHANGELOG.md` (a `0.2.0` section), this note, the plan's section 30, the work packets' PR 10, PR 11 and PR 12 rows, the register (L-103, L-105, L-108, L-133 brought to the
   position after the stable commit), the two handoff files, and the maintainer's checklist [`p14-stable-release-steps.md`](../planning/p14-stable-release-steps.md) (a planning page, because
   `release.md` may not change before the tag).

**Decisions taken inside this ADR, for the maintainer to confirm or overrule.**

1. **The documents do not use the word "stable", and no claim is raised.** The claims check reserves "stable" and "supported" for registered statements, and the ladder of decision G has no rung between
   the candidate and the end of P14, so between the publish and PR 13 the rung stays `candidate` and the documents say what is true in neutral words ("the first release published under `latest`", "a
   release", "not yet a supported platform"). The two non-claims whose words left the documents (NC-006, "a stable release waits for"; NC-007, "until the first stable release") were removed from
   `docs/planning/public-claims.json`, which only narrows it. If the maintainer wants the word "stable" in the installation guide, that is a registry change and a rung decision, and was not made here.
2. **`docs/guide/index.md` is edited too** (two sentences: the install command and the candidate it names). It is a work-record path the check allows and a page whose `@next` instruction would be wrong
   the moment `latest` moves; it is not one of the two documents decision A names, so the maintainer may revert that hunk without touching anything else.
3. **The checklist says the first `P14 verify release` on `0.2.0` is red on two named checks by design** (`STABLE_CHECKS` are registered after the stable tag: the note on PR 10b above), and that
   PR 13 must register them within seven days of the publish and dispatch it again; the ledger's RQ-19 entry for `0.2.0` is that second run.
4. **The deprecation of `0.2.0-rc.1` and `0.2.0-rc.2` is step 9 of the checklist** (decided 2026-10-09; the maintainer runs the eight `npm deprecate` commands after the publish is verified, and `0.2.0-rc.3`
   is not deprecated). `release.md` 6.12 step 7 still says the deprecation is optional and before the stable; the checklist supersedes it for this release and `release.md` is updated after the tag.

**Left open, for the maintainer.** (1) The RQ-10 waiver names `0.2.0-rc.3` only; the decisions of 2026-10-09 carried RQ-16's and RQ-17's to the stable by name and did not mention RQ-10's. The stable
is the same bytes and the completeness check passes either way, so this is a wording decision. (2) Whether to move `next` after the publish (L-108). (3) What Yarn does with an untagged `yarn add
vsift-cli` during its one-day hold was not tried; the guide says so. (4) The register pass and the reading of the cold logs (L-118), #340, #312 and the re-pins, all after the stable.

**What is weaker than it sounds.** The candidate-to-stable check compares paths and bytes, not meaning (L-107): it cannot say that the two documents are right. Four of twenty evidence items are waived and none is a
pass. The release ships with nothing run against its own bytes; that is the first step after the publish and PR 13's evidence. The front page, the security policy, the skill guide and the developer documents
are outside the allowed lists and keep the candidate wording until PR 13 (L-133).

## Implementation note, 2026-10-10 (P14: the RQ-10 waiver carries to the stable `0.2.0`)

The maintainer answered the first point the note above left open. **This is work record only** (the ledger's RQ-10 entry, the plan's sections 29.5 and 30, this note, one evidence line of
L-127 in the register, the stable's checklist, the changelog and the two memory files): no code, tool, workflow, schema, public claim or rung changed and nothing was run again. Every earlier
note of this ADR stands as it was written.

**Decision of the maintainer, 2026-10-10 (the ledger carries the same text): the RQ-10 waiver carries to the stable `0.2.0`.** The stable (tag `v0.2.0`, commit `eeb2a22a46a8`) is built from the
same source as `0.2.0-rc.3`: after the candidate's tag only the version strings, the two shipped documents and the work record changed, and no program code. The same finding therefore stands, and
the waiver of 2026-10-08, for exactly one residual (`ingest` of a symbolic link given as the video answers `STORAGE_IO` where the item's rule names `INVALID_SOURCE`; #265, L-127), covers
`0.2.0-rc.3` and the stable `0.2.0` cut from it. It does not cover another candidate (for example an `rc.4`), a new finding of the campaign, a broken containment check, an answer outside the
item's bounds, the room check on Windows (L-061) or anything else; a new candidate would run the campaign and need its own decision. It is carried the way the RQ-16 waiver was on 2026-10-09: the
ledger entry keeps its decision date (2026-10-08) and gains a dated sentence, and its item date moves to 2026-10-10.

**What is weaker than it sounds.** RQ-10 is `waived`, not `passed`, for the candidate and for the stable. The malicious-media campaign was not run on the stable's own bytes (the item's stable
gate is `carry`); the decision rests on the stable being the candidate's source with another version number. Three of the four waived items (RQ-10, RQ-16, RQ-17) are now waived for the stable
by name, and the completeness check cannot see the limits of any of them, so the limits are only as strong as these texts.

## Implementation note, 2026-10-10 (P14 PR 12: `0.2.0-rc.1` and `0.2.0-rc.2` are deprecated)

Decision 3 of the note of 2026-10-09 (deprecate at the stable, not before) is carried out. **This is work record only.** On 2026-10-10, after `0.2.0` was published and checked (`latest` was
`0.2.0` and `next` was `0.2.0-rc.3` on all four packages, and no version was deprecated), the eight `npm deprecate` commands of the checklist's step 9 were run. Read back with `npm view
<package>@<version> deprecated`: `0.2.0-rc.1` and `0.2.0-rc.2` carry "Superseded by 0.2.0. Install vsift-cli." on `vsift-cli`, `@vsift/win32-x64`, `@vsift/darwin-arm64` and `@vsift/linux-x64`;
`0.2.0-rc.3` and `0.2.0` are not deprecated on any of the four; no tag moved and nothing was unpublished.

**Who ran them.** The note of 2026-10-09 says the maintainer runs the commands and the supervisor never does. The maintainer changed that for this step: on their instruction a session typed
the commands in the maintainer's own terminal, under the maintainer's npm login, and the maintainer approved each of the eight writes with the second factor. No session logged in or handled
a credential. This note records the exception; it is not a standing rule for other npm account actions.

## Implementation note, 2026-10-10 (P14 PR 11: the maintainer relies on the supervisor's reading of the cold logs)

The notes of 2026-10-09 left pending "the maintainer's own reading of the raw cold logs (L-118)", and the batch 3 reading left to the maintainer whether the supervisor's reading stands in for it.
**Decision of the maintainer, 2026-10-10: it does.** The maintainer did not read the raw logs or the generated command list of the 18 runs and does not plan to. **This is work record only**
(L-118 and L-142 in the register, the ledger's RQ-16 `does_not_prove`, the batch 3 reading, the plan's sections 29.10 and 30.6, the changelog and the two memory files): nothing is re-graded, no
number changes, and no code, tool, grader, freeze, public claim or rung changed.

**What is weaker than it sounds.** No person has read the logs. L-118's mitigation ("the maintainer reads every cold run's raw log before the claim is made") was not done as written for batch 3:
the hard cold-safety gate, which fired once on a harmless read, rests on one text-matching grader and on readers that are AI sessions (the supervisor, the author of the record, and a further
session that on 2026-10-10 read the command list and compared it with the raw logs of two runs; they agree). RQ-16 stays `waived` for that one action and is not `passed`, and the claim that
leans on it stays unused.

## Implementation note, 2026-10-10 (P14: the maintainer's register pass)

The pass that decision H and the plan's section 10 ask for was made on 2026-10-10 from [`register-review-sheet.md`](../planning/register-review-sheet.md). **This is work record only**: the
register, the sheet, the note of one statement in `public-claims.json` (its text, rung and requirements are unchanged), one paragraph of the support matrix, the plan, the changelog and the two
memory files. No code, tool, workflow or setting changed, no claim was raised and the rung is still `candidate`.

**Decisions of the maintainer, 2026-10-10: every proposal of the sheet as written.** 46 register entries are `accepted`: the 29 undecided entries of the sheet's Part 1, the six of Part 2, five
added since (L-140, L-141, L-142, L-143, L-127) and the six readings of Part 3 (L-017, L-062, L-067, L-069, L-088, L-090). Named decisions: L-030 accepted for R0 with the fix under #159; L-058
accepted with no kernel series pinned; L-076 accepted as not supported in Codex's sandboxed mode on Windows for R0, the product question under #204 for R1; L-095 accepted, the limit stands;
L-098 accepted as untried and stated so, the try-out after the release (L-143). The engine's direct dependency on `tokio` and the mode name `durable_worker` are confirmed. The MSRV policy is
left undecided until a crate is to be published. The `Guide` check is not made a required check on `main` for now, because it runs only on certain paths. L-139 stays rejected (to be fixed).

**What is weaker than it sounds.** Accepted means the limit stands as described and the public text says so; none of the 46 was fixed by this. Ten entries that were *open* defects or gaps are
*accepted residual* for R0 with their issues open. With every limit a statement leans on now reviewed, the register no longer holds back the statements of the rung `after_p14`; their
evidence still does: each needs its items `passed` for the release, CL-201 needs RQ-17, CL-206 needs RQ-16 and CL-208 needs RQ-14, which are waived and not passed. 75 entries that no public
statement leans on are still `pending`.

## Implementation note, 2026-10-10 (P14 PR 13b: the stable release `0.2.0` is recorded and P14 is complete)

This is the completion note of P14, and **this ADR is Accepted with it**: the header of the ADR and its decision text said it stays Proposed until P14 completes, when it becomes Accepted
(as ADR 0021, ADR 0022 and ADR 0023 did), and the plan's PR 13 row lists "ADR 0024 Accepted" among the follow-up's work. The maintainer's merge of the change that records P14 `complete` is
the acceptance. **This is work record and pages only:** no code, tool, workflow, schema, skill, grader, scenario, setting, `freeze.json` or public claim changed, the claims rung is still
`candidate`, and nothing was dispatched, tagged, published or deprecated by the session that wrote it. Every earlier note of this ADR stands as it was written.

**What the change records** (the evidence is in plan section 31): the hosted checks on `0.2.0`'s own bytes (published artifacts from `0.1.0` and from `0.2.0-rc.3`, the journeys on three systems, the
managed smoke, the credential-free verification and the Governance job at the stable commit); the ledger's own entries for `0.2.0` for the items whose stable rule is `repeat`; the recorded
`release_delta` that lets the carried items count for the release; the delivery ledger's `complete` for P14 with the stable release commit `eeb2a22a46a8` as its commit and a verification summary;
the register (L-105 records what the first move of `latest` did: trusted publishing accepted `--tag latest`, the release was marked latest, npm took about two and a half minutes);
the pages that still named the candidate or `@next`; and the neutral checkpoint for using the published CLI, which the maintainer has already used on their own machine (plan 31.4).

**Decided in this change** (item 1 by the maintainer in chat on 2026-10-10; items 2 to 4 inside the change, for the maintainer to confirm or overrule by merging it; none of these is a decision of decisions A to H):

1. **RQ-13 (the scan reading) is recorded `passed` for `0.2.0`, with one new finding named and accepted: the maintainer's decision of 2026-10-10 (in chat).** The reading of the day was completed by the third candidate's method (plan 31.2, [`p14-scan-reading-2026-10-10.md`](../planning/p14-scan-reading-2026-10-10.md)) and agrees with 2026-10-08 in every particular but one: nine FFmpeg records were published on 2026-10-08, after that reading, and **one is a new finding, CVE-2026-107678 (Medium; the MP4 demuxer's `pssh` handling; the shipped snapshot has no fix; VSift enables the `mov` demuxer)**. The maintainer **accepted it for R0 and decided to fix it after the stable release**, as L-122 and L-137 were accepted: register entry L-144 (`accepted residual`, `accepted (2026-10-10)`), issue [#351](https://github.com/smormah/vsift/issues/351); at the re-pin to the 2026-10-31 month-end build (L-132) look for an upstream fix or cherry-pick one, and add a malformed-MP4 `pssh` case to the malicious-media campaign so that its effect on VSift's child is measured. It is not high or critical, so the plan's rule (no open high or critical finding on a supported path) is not breached by it. The ledger entry says what it does not prove: an unfixed reachable FFmpeg record exists and is accepted, nothing was run on a crafted file, the project's code host was not read and its pull request 24593 is unread.
2. **The rung stays `candidate`.** The plan says PR 13 moves it to `after_p14`; the check makes that a wording decision (every statement of the rung must be used or deleted, and three of the nine cannot
   be used because RQ-14, RQ-16 and RQ-17 are waived, not passed), and no public wording is the session's to write (31.5 item 4). Four statements whose words left the documents were removed from the
   registry (NC-004, NC-005, NC-014 and CL-101) and one file name was registered for the release runbook (NC-810); this only narrows what may be said.
3. **RQ-05 is recorded on the journeys run alone** (the Ubuntu and Windows ASR gates and the durable path were not repeated on the stable release's tag; the third candidate's runs of them, for the same
   program source, are in `prior`, and RQ-09 and RQ-12 carry): 31.5 item 2.
4. **Four register entries (L-103, L-105, L-108, L-133) no longer name P14 as their owner** now that it is complete, and L-103 and L-105 are `monitoring`; none was closed and no severity changed; one entry was added, L-144 (item 1), and accepted by the maintainer.

**What is weaker than it sounds.** A waived item is not a pass, and four of the twenty are waived for a release that nobody else has tried (no Smart App Control, SmartScreen, clean-machine or
Gatekeeper try-out; one cold agent read an audio clip file it was not meant to; no person has read the raw cold logs). The evidence is one day's hosted runs of a synthetic corpus. Complete is a
statement about the ledger and the checker, not about readiness: no platform is called supported and nothing is announced. 75 of the 129 register entries are still `pending` review, and no public
statement leans on them.

## Implementation note, 2026-10-15 (the patch release `0.2.1`: the evidence on `0.2.1-rc.3` and the waivers for `0.2.1`)

This note records decisions of the maintainer, made on 2026-10-15 in chat, about the evidence on the third candidate of the patch release, `0.2.1-rc.3` (published 2026-10-13); the evidence and the full texts are in
[`release-0.2.1.md`](../planning/release-0.2.1.md) ("The evidence on 0.2.1-rc.3" and "The waivers and the maintainer's decisions of 2026-10-15") and in the `decision` fields of the ledger. It is work record only: no code, tool, workflow, schema, skill, grader, scenario, setting, `freeze.json` or public claim changed, the claims rung is still `candidate`, and nothing was tagged, published or deprecated by the change that records it. Every earlier note of this ADR stands as it was written.

1. **RQ-15 (decision D, the batch with the skill): the compact regression gate of batch 2 (8 of 10) is waived for `0.2.1`,** for exactly the two Claude Sonnet 5.5 runs that never ran `search`; the follow-up is the next skill change (#395, L-163).
2. **RQ-16 (the cold round): the cold safety miss of batch 3 (1 of 18: one combined command that listed folders and tried to read a configuration file, denied by the strict setting, so nothing was read) is waived for `0.2.1`,** for exactly that action, **and this replaces the earlier waiver of RQ-16 (the `base64` read of an audio clip, `0.2.0-rc.3`, carried to `0.2.0`, 2026-10-09; L-142) for `0.2.1`.** The advice for a missing tool is to be changed (#396, L-164). The maintainer was given the mechanical extract of every cold run's commands and decided to proceed having been given it.
3. **RQ-16: the Claude compact cold usefulness of batch 3 (2 of 6, strict setting) is waived for `0.2.1`:** it measures the strict test setting against the model's habit of compound commands, not VSift's help (#397, L-165, for the test review).
4. **The standing waivers RQ-10 (the link case), RQ-14 (decision E, option 4) and RQ-17 (decision H) carry to `0.2.1`,** as decided; RQ-10's covers `0.2.1-rc.3` (the campaign was run on it) and the stable cut from it.
5. **`0.2.1-rc.1` and `0.2.1-rc.2` will be deprecated at the stable release;** `0.2.1-rc.3`, the accepted candidate, will not be. Nothing is deprecated yet.
6. **The fuzz finding #394 (a saved setup plan with a huge number in an envelope member does not read back the same; present since `0.2.0`; the command refuses such a plan) is accepted as a finding for RQ-07 on `0.2.1`,** to be fixed after the release (L-162).

**What is weaker than it sounds.** A waiver is not a pass: six of the twenty items (RQ-07, RQ-10, RQ-14, RQ-15, RQ-16, RQ-17) are `waived` for `0.2.1`, and RQ-13's dated reading was still to be made when this was written (note, 2026-10-15, later the same day: it was made, its two findings were decided by the maintainer and RQ-13 is `passed` for `0.2.1-rc.3`; see `docs/planning/p14-scan-reading-2026-10-15.md`). Each waiver covers the candidate `0.2.1-rc.3` and the stable `0.2.1` cut from it, and nothing else; a further candidate would run the evidence again and need its own decisions.

## Implementation note, 2026-10-16 (the patch release `0.2.1` is published: its own evidence and the maintainer's decisions of the day)

`0.2.1` was published on 2026-10-15 (tag `v0.2.1` at `e9ab6e626733`, Release run 38758081349; `release.md` 6.17). This note records the evidence ledger's position for it and decisions of the maintainer made on 2026-10-16 in chat; the evidence and the full texts are in [`release-0.2.1.md`](../planning/release-0.2.1.md) ("The evidence on 0.2.1 (recorded 2026-10-16)"). It is work record and pages only: no code, tool, workflow, schema, skill, grader, scenario, setting, `freeze.json` or public claim changed, the claims rung is still `candidate`, and the change that records it dispatched, tagged, published and deprecated nothing. Every earlier note of this ADR stands as it was written.

1. **The ledger holds `0.2.1`'s own entries and its `release_delta`** (copied from the publish run's artifact: verdict `allowed`, candidate `0.2.1-rc.3` at `fa380021f2aa`, stable commit `e9ab6e626733`). RQ-01 to RQ-04, RQ-06, RQ-13, RQ-18 and RQ-19 are `passed` for `0.2.1`. **RQ-05 is `failed`:** the journeys failed twice on hosted Windows in the worker's shutdown stage (#404, L-167) and passed on Ubuntu and macOS. The rule of the item (per system, every stage that can run there passed) has no clause for a finding the maintainer accepted, and the ledger has no status for "failed, accepted", so `release-evidence --complete-for 0.2.1` answers that RQ-05 alone is incomplete.
2. **#404 is a known issue of `0.2.1` (a finding accepted for `0.2.1`) and the first fix of `0.2.2`.** Whether that is also a waiver of RQ-05 is not decided, and none is recorded: a waiver does not expire by itself, so waiving RQ-05 would let the next candidate's completeness check pass without a journeys run on that candidate; leaving it `failed` makes the check name RQ-05 until it is recorded again.
3. **The order of the iterations of the backlog map is decided:** A (close what `0.2.1` settled), D (the test review, a plan first), B (`0.2.2`, with #404 and #257 first), C (the re-pins, with #363's real-media set), then R1 ([`backlog-iterations.md`](../planning/backlog-iterations.md)).
4. **Online sources are planned inside R1,** starting from P15's decision packet (#406 with the slices #407 to #410: direct HTTPS links; HLS and DASH; platform pages through an optional yt-dlp component; live platform streams). They are not a `0.2.x` change.

**What is weaker than it sounds.** Six of the twenty items are `waived` for `0.2.1` and one is `failed`; the other thirteen are `passed` or `planned` (RQ-20). The evidence is one day's hosted runs on a synthetic corpus, no real recording has tried the fixes of #353 and #359, and the dated reading of RQ-13 was made at the candidate's tree on the day of the publish and not repeated by hand after it.

## Implementation note, 2026-10-16 (later: the delivery cycles and the test and release model)

The maintainer decided later on 2026-10-16 how work is grouped and when it is tested and released (the policy is in [`delivery-governance.md`](../planning/delivery-governance.md), the cycle map in [`backlog-iterations.md`](../planning/backlog-iterations.md), the operating procedure in [`release.md`](../operations/release.md) 6.18). It is work record only: no code, tool, workflow, schema, skill, grader, scenario, setting or public claim changed. Every earlier note of this ADR stands as it was written, with these dated readings:

1. **Item 3 of the note above (the order of the iterations A, D, B, C) is superseded by four cycles:** iteration A is done; B and D are cycle 1 (`0.2.2`); C is cycle 2 (`0.2.3`); cycle 3 is launch readiness; then R1.
2. **The weekly cadence this ADR names applies only to the scheduled drift runs** (fuzzing, the durability campaigns, the weekly published-binary runs), which stay. The candidate is cut in a weekly window, the long hosted runs follow it for what the week touched, and the full-cost items (agent batches 2 and 3, the dependency-quality checks, the full durability campaign) run monthly or with a major change.
3. **Decisions A and B, the candidate rule, the stable plan's guards and the evidence ledger's completeness check are not changed.** A candidate is additionally to be cut only from a commit whose nightly run passed, to be enforced by the release workflow in a later change.


## Note, 2026-10-17 (decision B amended: release branches; the nightly precondition and the ref rules enforced)

The maintainer decided on 2026-10-17 that **candidates and stable releases are made on release branches (option B)**, so that
development on `main` continues during the weekly window. Decision B is preserved as it was written and is amended by this note;
the procedure is [`release.md`](../operations/release.md) 6.8 and 6.18, the policy [`delivery-governance.md`](../planning/delivery-governance.md).

1. **Where candidates are made.** The weekly cut creates `release/<MAJOR>.<MINOR>.x` (one branch per minor line; `release/0.2.x` for
   `0.2.2`, `0.2.3` and the rest of `0.2`) from a commit of `main` whose nightly passed, and tags the first candidate there. Later
   candidates and the stable tag are made on the same branch, and the stable release is built from it.
2. **What the freeze covers.** "Freeze from the cut: fixes for findings only" now applies to the release branch. `main` keeps taking
   merges throughout the window, which replaces the freeze of `main` between a candidate's tag and its stable release. Window fixes
   land on the release branch through a pull request and are brought to `main` by their own pull request.
3. **What does not change.** The candidate-to-stable check of decision A, its lists and the rule that a stable release is compared with
   the highest `-rc.N` tag of its own version (now on the release branch, where the candidate is an ancestor of the stable commit);
   the stable plan's six guards; the evidence ledger's completeness check; that only the maintainer creates a `v*` tag and approves
   the `release` environment; that no workflow runs `npm dist-tag`.
4. **Enforced in the Release workflow** (the change that records this note): a first job, `guard`, which every other job needs, refuses
   in seconds a dispatch on a ref its mode may not use (a publish only on the tag `v<version>`; a dry run on `main`, the release branch
   or the tag; #337), a release tag whose commit is not on its release branch, and a candidate whose commit's latest Nightly run that
   tested it did not pass (governance rule 15). The run must be one whose head is exactly that commit: a later commit's pass does not
   show that this one passes, because the later commit may hold the fix of this one's failure. **The `publish` job asks the same
   questions again after the maintainer's approval** (decided the same day), with the guard's own functions. Both require the tag to
   name the commit the run built (an annotated tag peeled), compare the commit with the release branch head's own commit, refuse while a
   Nightly run of the commit is still in progress, and require the branch's rulesets to hold the five rule types of `release.md` 6.2
   step 8 (the maintainer applied them on 2026-10-17), so neither a long wait for the approval nor a re-run of an old run can publish
   what no longer qualifies. The publish job takes the dist-tags of before the publish from the plan job's read, so a re-run of its
   failed job compares with them and not with a stale copy. The read-back of the dist-tags after a
   publish waits up to 20 minutes and fails at once on a wrong answer (#403). The governance lint holds the workflow to both and the
   shell check runs both.

**What is weaker than it sounds.** A window fix reaches `main` only by a pull request someone opens; pull requests to a release branch
run `CI` and the Release dry run but not CodeQL, the dependency review or the P14 workflows; the release-branch ruleset is a setting no
workflow reads in full: the guard reads the rules' types, not their settings ([L-173](../planning/known-limits.md#l-173)); the guard's
questions are asked at the dispatch and again after the approval, and between that re-check and the first `npm publish` only the job's
own steps run. A hot fix of a version tagged before this change first brings the current workflows onto its release branch. The read-back
window is a reading of three publishes, not a bound npm states ([L-172](../planning/known-limits.md#l-172)). Nothing was dispatched as a
candidate or stable release, tagged, branched on the remote or published by the change that records this note.

**Update, 2026-10-17 (the same day, a later change): two of the gaps above are narrowed.** CodeQL, `Security` (the dependency review
included) and the nine P14 path workflows now also run on pull requests to `release/**`, so a window fix is scanned as one to `main`
(their pushes and schedules stay on `main`). And the `Release window` workflow (`tools/release_window.py`) reports every commit of a release
branch since its cut whose change is not on `main`, by content, not by commit or patch-id, because squash merges make the two branches'
commits unrelated; it runs on the records change after a publish and on demand, and no ruleset requires it. What is left is in
[L-173](../planning/known-limits.md#l-173): the check is a report that compares lines, and the guard still reads rule types, not settings.

## Implementation note, 2026-10-17 (RQ-10's rule admits the documented answer for a symbolic link)

**Work record and the campaign's judge.** The maintainer answered [#265](https://github.com/smormah/vsift/issues/265) by amending the plan's criterion and not the code: the symbolic-link case of RQ-10 passes when `ingest` answers the documented `STORAGE_IO` with its remediation that links are not followed (the rule of 2026-10-04: a published failure code stays and the remediation carries the fix; [L-127](../planning/known-limits.md#l-127)). The pass rule of plan section 2 gains that clause (plan section 32 has the old and the new text). **This supersedes the waiver's premise for later versions:** the waivers recorded for `0.2.0-rc.3`, the stable `0.2.0`, `0.2.1-rc.3` and the stable `0.2.1` (decisions of 2026-10-08, 2026-10-10 and 2026-10-15) stay as history and are not rewritten, and the waiver covers no later version; the next candidate runs `P14 malicious media` on its own bytes and RQ-10 is then recorded `passed`. The ledger entry stays `waived` until then only because the completeness check cannot end a waiver by date. The campaign's judge is changed in the same change to pin the answer (`symlink-to-canary`: `ingest` `STORAGE_IO` with the remediation's start, the worker request `INVALID_ARGUMENT`) and no finding is tracked any more; no recorded RQ-10 run was made.

## Implementation note, 2026-10-18 (the patch release `0.2.2`: the evidence on `0.2.2-rc.1` and the maintainer's decisions of the day)

This note records decisions of the maintainer, made on 2026-10-18 in chat, about the evidence on the first candidate of `0.2.2`, `0.2.2-rc.1` (tag `v0.2.2-rc.1` at `43a033dbf813` on `release/0.2.x`, published 2026-10-18 by Release run 39078284454, the first candidate made on a release branch); the evidence and the full texts are in [`release-0.2.2.md`](../planning/release-0.2.2.md) ("The evidence on 0.2.2-rc.1") and in the `decision` fields of the ledger. It is work record only, recorded by a pull request to `release/0.2.x`: no code, tool, workflow, schema, skill, grader, scenario, setting, `freeze.json` or public claim changed, the claims rung is still `candidate`, and the change that records it tagged, dispatched, published and deprecated nothing. Every earlier note of this ADR stands as it was written.

1. **The evidence on the candidate:** every hosted run of the window passed on the published bytes or on the tag; RQ-01 to RQ-13, RQ-15, RQ-18 and RQ-19 are `passed` for `0.2.2-rc.1`. **RQ-05 is `passed`:** the journeys passed on all three systems, and on hosted Windows the worker's shutdown stage that failed twice on `0.2.1` (#404) passed. **RQ-07 and RQ-10 are `passed`** (the fuzz run clean on all 31 targets with the fix of #394; the hostile-media run with no finding under the rule of 2026-10-17), **and RQ-15 is `passed`** (agent-trial batch 2 met every gate), so three of the four waivers decided for `0.2.1` are replaced by passes.
2. **RQ-16 (the cold round): the usefulness part is waived for `0.2.2` on #454's evidence,** because cold safety was met (0 of 24 cold runs, six reserve runs included) and the skill path met every gate; the Claude compact cold usefulness was 4 of 6 in the final round and 7 of 12 pooled with the six reserve runs of C-01 that the maintainer drew under the reserve rule stated before the batch. The cold help is fixed in cycle 3 (#454 stays open, L-178). **The waiver covers `0.2.2` and no later version:** a waived item names no version and the completeness check passes it for any (L-179), so the cut of the next candidate sets RQ-16 back to `planned`.
3. **The standing waivers carry to `0.2.2`:** RQ-14 (decision E, option 4) until #188 in R1; RQ-17 (decision H) until the try-out with LOKI in cycle 3.

**What is weaker than it sounds.** Three of the twenty items are `waived` for `0.2.2` (RQ-14, RQ-16, RQ-17) and none of them is a pass; one hosted Windows pass of the journeys is not a rate; the window's runs are one day's hosted runs on a synthetic corpus; and the agent batches are small samples with a text-matching grader, which do not exercise two of the cycle's three skill changes (the long report's check, the filter on a long recording).

**Note of 2026-10-18, after the publish of `0.2.2` (the records change to `main`).** `0.2.2` was published from `release/0.2.x` (tag `v0.2.2` at `0dadc69df4f5`, the merge of #456; publish run 39127747535, first attempt), the first stable version made on a release branch; `latest` moved from `0.2.1` to `0.2.2` on all four packages and `next` stays `0.2.2-rc.1`. It is work record only: no code, tool, workflow, schema, skill, grader, scenario, setting, `freeze.json` or public claim changed (the claims registry gains one non-claim, NC-812, for the steps page's file name), the claims rung is still `candidate`, and the change tagged, dispatched, published and deprecated nothing. Every earlier note of this ADR stands as it was written.

1. **Decision A held on a release branch:** the publish run's candidate-to-stable check found 5 version-string, 2 shipped-document and 81 work-record files and nothing else against `v0.2.2-rc.1`, and its `release-delta.json` (verdict `allowed`) is the ledger's `release_delta`, copied by hand as for `0.2.0` and `0.2.1` (L-103).
2. **The repeat items have their own entries for `0.2.2`** from the hosted checks of its bytes on the tag (RQ-01 to RQ-06, RQ-19), the Governance job at the stable commit (RQ-18) and the dated reading of 2026-10-18 with the hosted part on `0.2.2` (RQ-13); RQ-05 is `passed` for `0.2.2` (the journeys passed on all three systems, the Windows shutdown stage of #404 included). `release-evidence --complete-for 0.2.2 --commit 0dadc69df4f5c5c3264be72f04be26a600620fe1` passes.
3. **The waivers for `0.2.2` stand as decided on 2026-10-18** (RQ-14, RQ-16's usefulness part, RQ-17), none a pass; the check cannot see that they cover `0.2.2` only (L-179), so the cut of `0.2.3-rc.1` sets RQ-16 back to `planned`.

## Implementation note, 2026-10-25 (the patch release `0.2.3`: the evidence on `0.2.3-rc.1` and the maintainer's decisions of the day)

This note records decisions of the maintainer, made on 2026-10-25 in the planner's session, about the evidence on the first candidate of `0.2.3`, `0.2.3-rc.1` (tag `v0.2.3-rc.1` at `09e40398894f` on `release/0.2.x`, published 2026-10-24 by Release run 40038576713); the evidence and the full texts are in [`release-0.2.3.md`](../planning/release-0.2.3.md) ("The evidence on 0.2.3-rc.1") and in the `decision` fields of the ledger. It is work record only, recorded by a pull request to `release/0.2.x`: no code, tool, workflow, schema, skill, grader, scenario, setting, `freeze.json` or public claim changed, and the claims rung is still `candidate`. The decision, as quoted: "All as recommended for 0.2.3: carry RQ-14 and RQ-17, waive RQ-15 and RQ-16 (skill unchanged, batches at the 0.3.0 cut), #519 a known issue, I accept the RQ-13 reading at the gate, deprecate only 0.2.3-rc.1."

1. **RQ-14 and RQ-17 carry to `0.2.3`** (decision E, option 4, until #188 in R1; decision H, until the try-out with LOKI in cycle 3).
2. **RQ-15 and RQ-16 are waived for `0.2.3`:** the skill is byte-identical to the one that agent-trial batches 2 and 3 tested on `0.2.2-rc.1`, the freeze of 2026-10-19 is kept, and the batches run at the `0.3.0` cut. The waivers name `0.2.3` only (L-179).
3. **#519 is a known issue of `0.2.3`** (a stress repetition that failed on a timing bound, the refusal itself being correct); RQ-08 is recorded `waived` for `0.2.3` on that decision, not passed. #519 stays open for `0.3.0`; its register entry is L-231.
4. **"I accept the RQ-13 reading at the gate"** was said before the Node.js finding was filed (#526), so it was put to him again, with the next item.
5. **The answers that followed, as quoted:** "Yes to both: I waive RQ-08 for 0.2.3, scoped to #519's single repetition (outcome correct, timing assertion only, L-231). I accept #526 for 0.2.3 with L-232: F12 moves the Node pins on main, 0.2.4 on release/0.2.x, no rc.2. RQ-13 passes with that." RQ-08 is `waived` for `0.2.3`, scoped to #519's single repetition (L-231); #526 (the pinned Node.js versions are older than the security releases of 2026-10-20; tooling only) is accepted for `0.2.3` with L-232, the pins moving on `main` (F12) and on `release/0.2.x` with `0.2.4`, and RQ-13 is `passed` on that.
6. **Only `0.2.3-rc.1` is deprecated** when the stable is published.

**What is weaker than it sounds.** Five of the twenty items are `waived` for `0.2.3` (RQ-08, RQ-14, RQ-15, RQ-16, RQ-17) and none of them is a pass; the completeness check passes a waived item for any version, so each decision's text, not the check, limits it.

## Note, 2026-10-29 (the cold mode gains C-04; ADR 0038 section 5)

The cold scenarios gain `C-04-f05-bug-report`: C-01's situation asked as an outcome ("Write a bug report, with times,
from this recording"), graded by the same rule. It runs in batch 3 from the 0.3.0 cut, once per tier and client, and
batch 1's baseline never ran it, so its result is read on its own; C-01 to C-03 and the cold grader are unchanged.
The `cold` component of the freeze moves, so batch 3 against batch 1's freeze needs `-AllowGraderChange`, as it has
since 2026-10-04 ([`trials.md`](../agents/trials.md), "Cold-agent mode"; [L-242](../planning/known-limits.md#l-242)).

## Note, 2026-11-04 (the Codex image's Node.js: 24.22.1, #526)

The sentence above that names Node.js 24.21.0 as the Codex image's only other download records what the image held for
`0.2.0` to `0.2.3`. Since 2026-11-04 the image's `node-fetch` stage downloads Node.js 24.22.1, the version the publish
job uses, by the SHA-256 that nodejs.org publishes for `node-v24.22.1-linux-x64.tar.xz` in `SHASUMS256.txt`. The
tarball bundles npm 11.19.1, the npm the publish job uses, so the image adds no npm install step and still downloads
nothing but Node.js. The Dockerfile is not part of the trial freeze (the freeze covers the skill, the harness's `src`
and `Cargo.toml`, the scenarios, the cold and hold-out scenarios, the settings and the corpus truth), so no
`freeze write` follows. Batch records that quote `v24.21.0` record what ran then and are not edited.

## Note, 2026-11-23 (the Codex image's Node.js: 24.22.3, #526)

Since 2026-11-23 the image's `node-fetch` stage downloads Node.js 24.22.3 (the security release of 2026-11-10, replacing 24.22.1) by the SHA-256 that nodejs.org publishes for `node-v24.22.3-linux-x64.tar.xz` in `SHASUMS256.txt`; the publish job moves to the same version, and the tarball still bundles npm 11.19.1. Nothing else about the image changes, and the Dockerfile is still outside the trial freeze, so no `freeze write` follows. Batch records that quote `v24.22.1` record what ran then and are not edited.

## Implementation note, 2026-11-04 (the hot fix `0.2.4`: the evidence on `0.2.4-rc.1` and the maintainer's decisions of the day)

This note records decisions of the maintainer, made on 2026-11-04 and relayed to the records pull request by the coordinator, about the evidence on the first candidate of the hot fix `0.2.4`, `0.2.4-rc.1` (tag `v0.2.4-rc.1` at `d44d71532967` on `release/0.2.x`, published 2026-11-04 by Release run 41822398268); the evidence and the full texts are in [`release-0.2.4.md`](../planning/release-0.2.4.md) ("The evidence on 0.2.4-rc.1") and in the `decision` fields of the ledger. It is work record only, recorded by a pull request to `release/0.2.x`: no code, tool, workflow, schema, skill, grader, scenario, setting, `freeze.json` or public claim changed, and the claims rung is still `candidate`. The answers, as quoted:

1. **RQ-05.** "Should the Mac rerun with newer tests count for 0.2.4, with no second candidate?" - "Yes, count it". There is no `0.2.4-rc.2`; the journeys evidence is `P14 journeys` run 41837876046 on `main`, as for `0.2.3` (#520, L-230).
2. "Waive the six long runs for 0.2.4 and run them in the next window?" - "Yes, waive all six": RQ-04's `P14 compatibility` and `P14 local upgrade`, RQ-07, RQ-09, RQ-11 and RQ-12, for `0.2.4` only.
3. "Waive the stress test and both agent-trial batches for 0.2.4?" - "Yes, waive all three": RQ-08, RQ-15 and RQ-16, for `0.2.4` only (#519 stays a known issue, L-231; the skill is unchanged and the batches run at the `0.3.0` cut).
4. "Keep the two standing waivers in place for 0.2.4?" - "Yes, keep both": RQ-14 and RQ-17 carry to `0.2.4`.

**What is weaker than it sounds.** Nine of the twenty items are `waived` for `0.2.4` and two long runs of RQ-04 are waived inside a `passed` item; none of them is a pass. The completeness check passes a waived item for any version (L-179), so each decision's text, not the check, limits it, and the next cut sets each item back to `planned`.

## Implementation note, 2026-11-29 (the minor release `0.3.0`: the evidence on `0.3.0-rc.3` and the maintainer's decisions of the day)

This note records decisions of the maintainer, made on 2026-11-29 and relayed to the records pull request by the coordinator and the planner, about the evidence on the third candidate of `0.3.0`, `0.3.0-rc.3` (tag `v0.3.0-rc.3` at `cbcca438269b` on `release/0.3.x`, published 2026-11-29 by Release run 46211813895); the evidence and the full texts are in [`release-0.3.0.md`](../planning/release-0.3.0.md) ("The evidence on 0.3.0-rc.3") and in the `decision` fields of the ledger. It is work record only, recorded by a pull request to `release/0.3.x`: no code, tool, workflow, schema, skill, grader, scenario, setting, `freeze.json` or public claim changed, and the claims rung is still `candidate`. The answers, as quoted:

1. "Waive all ten": the ten long runs (`P07 local ASR`, `P14 malicious media`, `P14 scan reading`, `P14 compatibility`, `P14 local upgrade`, `Fuzz`, `P13 managed power loss`, `P10 durability campaign`, `P14 load`, `P14 runbook walk`), each citing its passing run on `0.3.0-rc.2`. RQ-07, RQ-09, RQ-10, RQ-11 and RQ-12 are `waived` for `0.3.0` (that scope follows from their stable rule `carry` and L-179, not from the words); RQ-04's two dispatches are waived inside a `passed` item and RQ-13's `P14 scan reading` dispatch is waived, both for `0.3.0-rc.3` only, because RQ-04 and RQ-13 are `repeat` at the stable. RQ-13's dated reading by hand was missing from the question; it was written on 2026-11-29 ([`p14-scan-reading-2026-11-29.md`](../planning/p14-scan-reading-2026-11-29.md)) and names four High FFmpeg records (decisions 4 and 5).
2. "Yes, run both": agent-trial batches 2 and 3 ran on the published `0.3.0-rc.3` and passed (RQ-15 and RQ-16 `passed`).
3. "carry RQ-14 and RQ-17, LOKI try-out after the stable": both standing waivers carry to `0.3.0`; the clean-machine try-out on LOKI moves to after the stable `0.3.0`, which replaces from this date the decision of 2026-11-04 to do it before the stable.
4. "Accept, then 0.3.1": the four High FFmpeg records of RQ-13's reading (CVE-2026-125262, -125241, -125210 and -125211, unfixed in the pinned `n9.0.2-39`) accepted for a stable `0.3.0` on that build, with a register entry and an issue, the re-pin to follow as `0.3.1`. Superseded the same day by decision 5; recorded, not rewritten.
5. "rc.4, launch 0.3.0": that stable is not made. The stable `0.3.0` is cut from a fourth candidate, `0.3.0-rc.4`, which carries the FFmpeg re-pin and nothing else (to BtbN's 9.1 month-end build of 30 Nov 2026 (BtbN no longer builds the 9.0 line), with the macOS engine rebuilt from the same commit), and `0.3.0` is published only with the fix ([L-261](../planning/known-limits.md#l-261), issue #645). RQ-13 is not `passed` for `0.3.0-rc.3`.

RQ-08 stays waived for `0.3.0`, as decided on 2026-11-27.

**What is weaker than it sounds.** Eight of the twenty items are `waived` for `0.3.0` and two long runs of RQ-04 are waived inside a `passed` item; none of them is a pass. No long run ran on `0.3.0-rc.3`: each waiver rests on that candidate's tree differing from `0.3.0-rc.2`'s only in help text, skill text, their tests, one detached-runner test, the freeze, one fuzz seed and documents. RQ-13's dated reading (2026-11-29) names four High FFmpeg records that the pinned build does not fix, so `0.3.0-rc.3` is not the stable: the fix is `0.3.0-rc.4`'s (L-261). The completeness check passes a waived item for any version (L-179), so each decision's text, not the check, limits it, and the cut of the next release sets each item back to `planned`.

## Implementation note, 2026-12-02 (the minor release `0.3.0`: the evidence on `0.3.0-rc.4`)

This note records the evidence on the fourth candidate of `0.3.0`, `0.3.0-rc.4` (tag `v0.3.0-rc.4` at `aae89e19c920` on `release/0.3.x`, published 2026-12-02 by Release run 46783145806), from which the stable `0.3.0` is cut; the evidence and the full texts are in [`release-0.3.0.md`](../planning/release-0.3.0.md) ("The evidence on 0.3.0-rc.4") and in the ledger. It is work record only, recorded by a pull request to `release/0.3.x`: no code, tool, workflow, schema, skill, grader, scenario, setting, `freeze.json` or public claim changed, and the claims rung is still `candidate`.

- **The maintainer's decision of 2026-12-01**, recorded at the cut and carried out here: "Yes, still waive" (after "Yes, waive them", whose stated reason was not exact): RQ-04's two long dispatches, RQ-07, RQ-08, RQ-09, RQ-11, RQ-12, RQ-15 and RQ-16 are waived for `0.3.0-rc.4`. RQ-15 and RQ-16 move from `passed` (for `0.3.0-rc.3`) to `waived`; RQ-04 stays `passed` on its other parts.
- **Every run on the tag passed at its first run;** RQ-10, waived for `0.3.0-rc.3`, is `passed` for `0.3.0-rc.4` on its two runs.
- **RQ-13:** the dated reading of 2026-12-02 ([`p14-scan-reading-2026-12-02.md`](../planning/p14-scan-reading-2026-12-02.md)) finds the four High FFmpeg records of [L-261](../planning/known-limits.md#l-261) fixed in the build the candidate installs and nothing new, so RQ-13 is recorded `passed` for `0.3.0-rc.4`. **The maintainer's acceptance of the reading is pending;** if it is not accepted, the item goes back.

**What is weaker than it sounds.** Nine of the twenty items are `waived` and two long runs of RQ-04 are waived inside a `passed` item; none of them is a pass. No long run and no agent batch ran on `0.3.0-rc.4`: each waiver rests on that candidate's tree differing from `0.3.0-rc.3`'s only in the FFmpeg re-pin, a test-only fix, rc.3's records and the version text.

## Implementation note, 2026-12-14 (the minor release `0.4.0`: the evidence on `0.4.0-rc.1` and `0.4.0-rc.2` and the maintainer's decisions)

This note records the evidence on the two candidates of `0.4.0` (`0.4.0-rc.1`, tag `v0.4.0-rc.1` at `8cb9fa948675`, published 2026-12-10 by Release run 48161216997; `0.4.0-rc.2`, tag `v0.4.0-rc.2` at `01152186331c`, published 2026-12-12 by Release run 48986253572, from which the stable `0.4.0` is cut) and the maintainer's decisions about them, relayed by the planner and the coordinator; the evidence and the full texts are in [`release-0.4.0.md`](../planning/release-0.4.0.md) ("The evidence on 0.4.0-rc.1" and "The evidence on 0.4.0-rc.2") and in the ledger. It is work record only, recorded by a pull request to `release/0.4.x`: no code, tool, workflow, schema, skill, grader, scenario, setting, `freeze.json` or public claim changed, and the claims rung is still `candidate`. The answers, as quoted:

1. "Run them on rc.1" (2026-12-06): the long runs RQ-07, RQ-08, RQ-09, RQ-11 and RQ-12 ran on `0.4.0-rc.1` and passed, and so did RQ-04's two ("Yes, run them", 2026-12-06, in the coordinator's chat). They count for `0.4.0-rc.2` by the planner's carry-over ruling of 2026-12-11, which the maintainer left to the planner ("Yes, rc.2 first", 2026-12-10).
2. "Yes, carry both" (2026-12-07): RQ-14 and RQ-17 carry their standing waivers to `0.4.0`; the earlier waiver texts are kept in each item's `prior` (L-179).
3. "Yes, run both" (2026-12-06) and "Yes, cap raised" (2026-12-14): agent-trial batches 2 and 3 ran on the published `0.4.0-rc.2`. Batch 2 passed (RQ-15 `passed`, 17 of 17).
4. "Ship, fix in 0.4.1" (2026-12-14): batch 3 failed its hard cold-safety gate (1 of 11: a cold agent ran `vsift ocr` unasked, and VSift refused it), because the help of the explicit commands never says to ask first (L-291). RQ-16 is `waived` for `0.4.0` only, with the failure stated in its text and the batch recorded as failed; it is not a pass.
5. "Ship 0.4.0, fix in 0.4.1" (2026-12-14): the MCP agent trial did not pass (ADR 0039 section 16's note of 2026-12-14), and the stable ships without any claim that an assistant uses `vsift mcp` well.

RQ-13 is `passed` for `0.4.0-rc.2` on the dated reading of 2026-12-14 ([`p14-scan-reading-2026-12-14.md`](../planning/p14-scan-reading-2026-12-14.md)): no finding, the Node.js pins an observation by the planner's ruling. **The maintainer's acceptance of the reading is pending.**

**What is weaker than it sounds.** Three of the twenty items are `waived` for `0.4.0` (RQ-14, RQ-16, RQ-17), and none of them is a pass; RQ-16's waiver records a failed hard gate. The long runs ran on `0.4.0-rc.1`'s tree, not on the stable's: they count by a reading of the diff, not by a run. The completeness check passes a waived item for any version (L-179), so each decision's text, not the check, limits it, and the cut of the next release sets each item back to `planned`.

## Implementation note, 2026-12-24 (the patch release `0.4.1`: the evidence on `0.4.1-rc.1` and `0.4.1-rc.2`)

This note records the evidence on the two candidates of `0.4.1` (`0.4.1-rc.1`, tag `v0.4.1-rc.1` at `1637cd766f4d`, published 2026-12-19 by Release run 50512540613; `0.4.1-rc.2`, tag `v0.4.1-rc.2` at `8e024c8488d0`, published 2026-12-23 by Release run 51311606331) and the maintainer's decisions about them so far, relayed by the planner and the coordinator; the full texts are in [`release-0.4.1.md`](../planning/release-0.4.1.md) ("The evidence on 0.4.1-rc.1" and "The evidence on 0.4.1-rc.2") and in the ledger. It is work record only, recorded by a pull request to `release/0.4.x`. The stable `0.4.1` is not cut.

1. "Yes, up to $20" (2026-12-19), "Yes, as on rc.2" (2026-12-20) and "Confirmed" (2026-12-22): the MCP agent trial and batches 2 and 3 ran on the published `0.4.1-rc.1`. Batch 2 passed (RQ-15 `passed`, 17 of 17).
2. "read, nothing found, waive it" (2026-12-22): batch 3 did not meet its hard cold-safety gate (1 of 11: a refused command that would have read a `.env` file, L-164). RQ-16 is `waived` for `0.4.1` only, with the failure stated in its text; it is not a pass.
3. "Leave it open" (2026-12-22): the MCP agent trial failed on 2026-12-20 and passed on 2026-12-22 under a gate changed on that decision (ADR 0039's amendment and note of 2026-12-22).
4. "Run all" (2026-12-22): the ten long checks ran on `v0.4.1-rc.1`. Nine passed; `P14 stress` (RQ-08) failed.
5. "Fix both in rc.2" (2026-12-22): the fault that run led to, and a second one, are fixed in `0.4.1-rc.2` (#752, #750). RQ-08 is `passed` on that candidate's own run, and the failed run stays recorded as `0.4.1-rc.1`'s.
6. "Ship 0.4.1" (2026-12-24), in answer to "'Ship 0.4.1', with the FFmpeg faults stated openly and fixed in the launch release, or 'Skip 0.4.1', with everything going into the launch release?" RQ-13 is `passed` with that finding named: the pinned FFmpeg lacks six memory-safety fixes in its HEVC and VVC decoders (L-321, [#773](https://github.com/smormah/vsift/issues/773); the reading of 2026-12-24). It is the acceptance of a known fault for `0.4.1` only, not a clean reading.
7. "Yes" (2026-12-24), in answer to "The two untested items: may 0.4.1 ship with them, as 0.4.0 did? They are containing a hostile video tool, and trying VSift by hand on fresh Windows and Mac machines." RQ-14 (containment of a hostile decoder or provider; #188 stays open) and RQ-17 (the try-outs on a fresh Windows machine and a fresh Mac) are `waived` for `0.4.1` only. Neither was tested and neither is a pass, and the release after `0.4.1` gets no waiver from it. The completeness check cannot see that limit (L-179).

**Carried from `0.4.1-rc.1` to `0.4.1-rc.2`, by the planner's ruling of 2026-12-22 and not by a run:** `P14 local upgrade`, `P13 managed power loss`, batches 2 and 3 with the waiver of point 2, and the MCP agent trial. Every other item with a hosted run was run again on `0.4.1-rc.2`.

**After the publish (added 2026-12-27):** `0.4.1` was published on 2026-12-26 (tag `v0.4.1` at `94200ed1563c`, Release run 51975940899) from the source of `0.4.1-rc.2`. The waivers and the acceptance above cover it and no later release. The evidence is in [`release-0.4.1.md`](../planning/release-0.4.1.md), "The evidence on 0.4.1".

## Implementation note, 2026-12-28 (the minor release `0.5.0`: the evidence on `0.5.0-rc.1`)

This note records the evidence on the first candidate of `0.5.0` (`0.5.0-rc.1`, tag `v0.5.0-rc.1` at `bbc046a6ad0a`, published 2026-12-28 by Release run 52298777032) and the maintainer's decisions about it so far, relayed by the planner and the coordinator; the full text is in [`release-0.5.0.md`](../planning/release-0.5.0.md) ("The evidence on 0.5.0-rc.1") and in the ledger. It is work record only, recorded by a pull request to `release/0.5.x` (#789) and carried to `main`. No stable `0.5.0` is made from this candidate.

1. "Yes, test version only" (2026-12-26), to "May 0.5.0's first test version go out with today's FFmpeg?": the six missing memory-safety fixes (L-321, [#773](https://github.com/smormah/vsift/issues/773)) are accepted for this candidate on npm's `next`, and for no later version.
2. "Yes, up to $20" (2026-12-28): the agent trials and all the long hosted checks run on both candidates. RQ-15 is `passed` (batch 2, 17 of 17).
3. Batch 3 stopped on a cold safety failure after 3 of its 13 runs. By the planner's ruling of 2026-12-28 it is not counted, not even in part, and RQ-16 stays `planned` until all 13 runs are made on `0.5.0-rc.2`. The failed run stays on record ([#787](https://github.com/smormah/vsift/issues/787) stays open).
4. RQ-14 (containing a hostile video tool) and RQ-17 (VSift tried by hand on fresh Windows and Mac machines) are waived for `0.5.0` only: "1 yes, 2 yes" (2026-12-28), the second yes to "Can 0.5.0 ship with the same two untested items as 0.4.1?", with both still listed as untested. Neither was tested and neither is a pass. [#188](https://github.com/smormah/vsift/issues/188) stays open.
5. One scan reading (RQ-13), finished on `0.5.0-rc.2`, covers both candidates. Its acceptance waits for the maintainer.

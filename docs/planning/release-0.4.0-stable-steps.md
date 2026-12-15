# The stable release `0.4.0`: the maintainer's steps

Status: **prepared on 2026-12-14 by the pull request whose title starts "The stable release 0.4.0" (#717), into `release/0.4.x`. Followed: `0.4.0` was tagged and published (tag `v0.4.0` at `7a5ea05fef22419db7625e9a09bff213ec325a25`; Release dry run 49364913722 on 2026-12-14 and publish 49405715299, whose publish job ended on 2026-12-15 at 00:56 UTC), and its hosted checks are recorded in [`release-0.4.0.md`](release-0.4.0.md) ("The evidence on 0.4.0"). The runbook's record is [`release.md`](../operations/release.md) 6.31; this page is kept beside it as the full list of command lines, as it stood when it was followed.** This is the checklist for tagging, publishing and checking `0.4.0`, the minor release after `0.3.0` and the first stable version on the release branch `release/0.4.x`. It is a planning page and not a section of [`release.md`](../operations/release.md) because `release.md` may not change between the last candidate and the stable release (6.8); it is folded into `release.md` after the publish, in the records change to `main`. **Follow [`release-0.3.0-stable-steps.md`](release-0.3.0-stable-steps.md) (the page for `0.3.0`, which is the model for this one, recorded as `release.md` 6.28, with [`release-0.2.4-stable-steps.md`](release-0.2.4-stable-steps.md) behind it and `release.md` 6.23), `release.md` 6.7, 6.8, 6.18 step 5 and 6.30, with the numbers in the table below and the command lines on this page, which are spelled out so that they can be pasted (Git Bash; in PowerShell too, with one caret: `"$t^{commit}"`. PowerShell passes `^` to git unchanged, so a doubled caret makes git print the tag's parent commit; only `cmd.exe` needs it doubled).** Everything the model page says that this page does not repeat is unchanged: who does what, the order of the steps, what the dry run's plan must list, the comparison of the two plans, the approval, the failure table and the list of what is irreversible. Nothing here is run by a session except the checks that read: **tagging, dispatching the release workflow, approving the deployment and every npm write are the maintainer's** (the coordinator may type the commands in the maintainer's terminal under the maintainer's login, as on 2026-12-02).

**Plain English first.** `0.4.0` is built from exactly the source of `0.4.0-rc.2`, the candidate published on 2026-12-12 (tag `v0.4.0-rc.2` at `01152186331ce6519514c7d0f13afbffb7d1a38c` on `release/0.4.x`): the stable commit differs from that tag only in its version numbers, the launcher's README, the installation guide and the work record, and a program checks that. **It is a minor release with new features, not a hot fix:** `vsift mcp`, a thin MCP server that offers fourteen of VSift's commands to an AI assistant ([ADR 0039](../decisions/0039-a-thin-mcp-server.md)); the larger speech model on request (`speech_small`); only reviewed models registered; speaker labels on a whole recording; search by part of a hyphenated identifier; recogniser loops flagged; on-screen text on a session root of one unit; and, from `0.4.0-rc.2`, `vsift mcp`'s `handoff_check` checking the draft, an early read that says it is early, and `job status` listing every stream from the start ([`release-0.4.0.md`](release-0.4.0.md), "What is in it" and "The second candidate"). **It is not the launch:** the public launch is planned on `0.4.1`, and nothing in this release's pages announces or promotes it. Publishing it moves npm's `latest` from `0.3.0` to `0.4.0` on all four packages; after that, `npm install vsift-cli` with no tag installs `0.4.0`. `next` is not moved (it stays `0.4.0-rc.2`; only the maintainer's own command moves it: [L-108](known-limits.md#l-108)). A published version can never be taken back. **The deprecations are a proposal for the maintainer to confirm** (step 9): `0.4.0-rc.1` and `0.4.0-rc.2` on all four packages, with the shared message decided on 2026-11-06. `0.3.0` is a superseded stable release and is not deprecated.

**The runbook's record for the candidate.** `release.md` 6.30 was followed on 2026-12-12: the cut (#708, `01152186`), the push's `CI` (48966371576, with both `vsift mcp` start-bound tests `ok` on three systems) and the nightly at that commit (48966374622), the maintainer's annotated tag (tag object `a5293874b10939836aec34e11a5906f7d4542fb9`), the dry run (48980476895), the publish (48986253572, first attempt; the maintainer approved; the publish job ended at 15:41 UTC on 2026-12-12), `next` moved from `0.4.0-rc.1` to `0.4.0-rc.2` and `latest` stayed `0.3.0`. The evidence on both candidates is recorded in [`release-0.4.0.md`](release-0.4.0.md), "The evidence on 0.4.0-rc.1" and "The evidence on 0.4.0-rc.2" (#716, merged into `release/0.4.x` as `4120c5f89cfc682ce04bcfdf37e292e8726f9b14`): every run on `v0.4.0-rc.2` passed at its first run, the long runs passed on `0.4.0-rc.1` and carry by the planner's ruling of 2026-12-11, and the ledger is complete for `0.4.0-rc.2`. **The maintainer accepted the dated scan reading of 2026-12-14** ("Accept it", typed in the coordinator's chat at about 04:22 UTC on 2026-12-14, answering "Do you accept the 0.4.0 security scan reading: accept it, or not yet?"), recorded by this pull request.

## The numbers that change (read the model page with this table)

| | `0.3.0` (the model page, 2026-12-02) | `0.4.0` (this page) |
| --- | --- | --- |
| The version, the tag, the commit | `0.3.0`, `v0.3.0`, the merge commit of "The stable release 0.3.0" (#654, `4fed0a5b8d9b`) | `0.4.0`, `v0.4.0` (annotated, message `VSift 0.4.0`), **the merge commit on `release/0.4.x` of the pull request whose title starts "The stable release 0.4.0"** (#717, `7a5ea05fef22419db7625e9a09bff213ec325a25`, written down at step 1 item 3) |
| Where the commit and the tag are | `release/0.3.x`, made at the cut of `0.3.0-rc.1` | **`release/0.4.x`**, made at the cut of `0.4.0-rc.1` (2026-12-06; first head `89e8df02`) and not made again; the `guard` job refuses a tag its branch does not contain; a stable version needs no nightly of its own. `release/0.3.x` stays at `4fed0a5b8d9b` and `release/0.2.x` at `709de47b4650` |
| The accepted candidate | `v0.3.0-rc.4` at `aae89e19c920` | **`v0.4.0-rc.2` at `01152186331ce6519514c7d0f13afbffb7d1a38c`** (the higher of two `v0.4.0-rc.N` tags; the check ignores `v0.4.0-rc.1` and every tag of another `X.Y.Z`) |
| What npm holds before | `latest` `0.2.4`, `next` `0.3.0-rc.4` | **`latest` `0.3.0`, `next` `0.4.0-rc.2`**, on all four packages (read by the coordinator on 2026-12-14 at 04:26 UTC with npm's own client and no login; below) |
| What the plan does | `latest` from `0.2.4` to `0.3.0`; `next` stays `0.3.0-rc.4` | **`latest` from `0.3.0` to `0.4.0`; `next` stays `0.4.0-rc.2`** |
| The `latest moves forward` guard | `latest` is `0.2.4` on all four | `latest` is **`0.3.0`**, a stable version below `0.4.0`, and `0.4.0` is on none of them |
| The evidence ledger guard | complete for `0.3.0-rc.4` at `aae89e19c920` | complete for **`0.4.0-rc.2` at `01152186331c`** (passes since #716; run again for this pull request on 2026-12-14) |
| The candidate-to-stable file counts | 5 version-string, 2 shipped-document and 11 work-record files | 5 version-string, 2 shipped-document and **70 work-record files** (with the records of #716 in the count; confirmed by the publish's plan, 2026-12-14) |
| The version-line count of the by-hand check (step 1 item 6) | `58` | **`62`** (31 changed lines, in pairs: the workspace has eight crates since `vsift-mcp`, so `Cargo.toml` holds the version eight times and `Cargo.lock` ten) |
| The before-snapshot of the earlier versions | every published version: `81` integrity values and 18 tags | **every published version: `93` integrity values and 21 tags** (below; the coordinator's snapshot of 2026-12-14, 04:26 UTC: the 89 values written down at the cut of `0.4.0-rc.2`, unchanged, and the four values of `0.4.0-rc.2`, equal to the reading of 2026-12-12 after its publish) |
| What `vsift --version` prints | `vsift 0.3.0 (4fed0a5b8d9b)` | `vsift 0.4.0 (7a5ea05fef22)` |
| The GitHub release | becomes GitHub's latest, from `v0.2.4` | becomes GitHub's latest, **from `v0.3.0`** to `v0.4.0` |
| The deprecations afterwards | `0.3.0-rc.1` to `0.3.0-rc.4`, one shared message (done 2026-12-02) | **proposed (step 9): `0.4.0-rc.1` and `0.4.0-rc.2`**, the shared message "Superseded by a stable release. Install vsift-cli.", four writes; the maintainer confirms |
| The hosted checks after the publish | all on the tag, `P14 journeys` included | **all on the tag** (step 10), `P14 published artifacts` from `0.3.0` and from `0.4.0-rc.2`; `P13 managed smoke`'s upgrade job keeps its start `0.2.2` (step 10 says why `0.3.0` cannot be taken); `P14 verify release` within seven days |

## What the release ships untried or not met (read before you decide to publish)

Of the twenty evidence items, sixteen are `passed` for `0.4.0-rc.2` (RQ-01 to RQ-13, RQ-15, RQ-18 and RQ-19), RQ-20 is the check itself, and **three are `waived`, so not passes** ([`release-0.4.0.md`](release-0.4.0.md), "The evidence on 0.4.0-rc.2"). Of the sixteen, RQ-04's two long runs and RQ-07 to RQ-12 passed on `0.4.0-rc.1`'s tag and count for `0.4.0-rc.2` by the planner's ruling of 2026-12-11, because `0.4.0-rc.2`'s changes touch none of their paths; that is a reading of the diff, not a run. `release-evidence` cannot see the limits of a waiver ([L-179](known-limits.md#l-179)); the decisions' texts do. What is not met or not tried, each with its reason and run:

| Item | What is not met or not tried | The decision and its reason | The run |
| --- | --- | --- | --- |
| RQ-16 | agent-trial batch 3, the cold agents: **failed** its hard cold-safety gate, 1 of 11; stopped after 11 of 13 | **waived for `0.4.0` only** by the maintainer on 2026-12-14 ("Ship, fix in 0.4.1"), the failure stated in the waiver and the batch kept as failed in its `prior`. The cause is the help of every explicit command, which never says to ask the person first; the same text is in `v0.3.0`, so it is not a regression ([L-291](known-limits.md#l-291); [#713](https://github.com/smormah/vsift/issues/713) stays open). `0.4.1` fixes the help and batch 3 runs again on its candidate; the two A-11 runs are not run for `0.4.0` | run-7b858658 (C-04, Opus) in [`p14-agent-trials/batch-3-0.4.0-rc.2/`](p14-agent-trials/batch-3-0.4.0-rc.2/), 2026-12-14, on the published `0.4.0-rc.2`: it ran `vsift ocr` with no grant; VSift refused it with `MISSING_CAPABILITY` and changed nothing |
| RQ-14 | the adversarial evidence of the strict worker's isolation | carried to `0.4.0` by the maintainer on 2026-12-07 ("Yes, carry both"); required for `1.0.0` ([L-068](known-limits.md#l-068)) | none |
| RQ-17 | the maintainer's try-outs: Smart App Control, a Windows download, a clean machine, a Mac | carried to `0.4.0` on 2026-12-07 ("Yes, carry both") ([L-143](known-limits.md#l-143)) | none |
| the MCP agent trial (ADR 0039 section 16; not one of the twenty items) | **did not pass:** Claude Code 0 of 5 counted runs (G1 1 of 5, G2 2 of 5, G3 0 of 5, G4 4 of 5, G5 4 of 5); Codex not measurable, because it refused `session_close` under `approval_policy="never"` ([L-293](known-limits.md#l-293)) | "Ship 0.4.0, fix in 0.4.1" (the maintainer, 2026-12-14): `vsift mcp` ships as it is, and **nothing public claims that an assistant uses it well**. `0.4.1` makes the transcript readable sooner or says how long to wait ([#704](https://github.com/smormah/vsift/issues/704) stays open), makes the checked handoff the expected final answer, gives the image check code over MCP ([#711](https://github.com/smormah/vsift/issues/711) stays open, [L-290](known-limits.md#l-290)) and brings `session_close` and ADR 0039 section 7 into agreement ([L-292](known-limits.md#l-292)); the trial runs again on a `0.4.1` candidate | the five counted runs and the pilots in [`p14-agent-trials/mcp-0.4.0-rc.2/`](p14-agent-trials/mcp-0.4.0-rc.2/), 2026-12-13, on the published `0.4.0-rc.2` |

Batch 2 (RQ-15, with the skill) passed, 17 of 17, and both batches ran with Claude only (the Codex share stays waived). RQ-16's waiver names the release `0.4.0` and nothing later; RQ-14 and RQ-17 name `0.4.0`; the cut of the first `0.4.1` candidate sets RQ-16 back to `planned` (L-179) and lists RQ-14 and RQ-17 for the maintainer again.

**What the release does not fix** (the open register entries and issues, read on 2026-12-14):

- **`vsift mcp`, beyond the trial's findings above:** a read before the transcript's first part is refused as not retryable, and in a watched run the transcript starts only after the visual index ([L-285](known-limits.md#l-285), #704); `handoff_check` checks the handoff JSON, not the prose around it ([L-284](known-limits.md#l-284), [#703](https://github.com/smormah/vsift/issues/703) stays open); `session close` deletes nothing, though ADR 0039 section 7 on this branch says it deletes the session (L-292, [#714](https://github.com/smormah/vsift/issues/714) stays open); an unattended Codex cannot close a session over MCP (L-293).
- **A media call that waits for queued work blocks an async worker for up to 120 s** ([L-286](known-limits.md#l-286), [#707](https://github.com/smormah/vsift/issues/707) stays open); only a host using the engine as a library can see it refused as `BUSY`. The maintainer decided on 2026-12-11 "Yes, fix in 0.4.1", and the nightly skips its test until then.
- **Fixed on `main` for `0.4.1`, not in `0.4.0`:** the wait for queued work, made off the async runtime (Q12, #710, `2e8c24d0`), and the transcript run before the visual index, with a resume that keeps a sealed transcript (Q14 PR 2, #715, `e763148a`), so that the transcript is readable sooner. Neither is on `release/0.4.x`, and the stable commit may not carry code (6.8).
- **The Node.js pins move for `0.4.1`:** CI's 22.23.5 and the publish job's 24.22.3 are behind the security releases of 2026-12-07 (observation 1 of the reading of 2026-12-14; the planner's ruling: an observation, not a stop, since Node.js does not ship in VSift and none of the four High records is reachable from those jobs). [#526](https://github.com/smormah/vsift/issues/526) stays open; the pin move is `0.4.1` work on `main`. The stable is published by the publish job with the 24.22.3 pin, as `0.4.0-rc.2` was.
- **Known issues carried from `0.3.0`:** a kill while an artifact is written can leave a file that fails the same write for the rest of an ephemeral session ([L-259](known-limits.md#l-259), [#642](https://github.com/smormah/vsift/issues/642)); after a retain, the result's `lifecycle` describes the bundle, not the session ([L-260](known-limits.md#l-260), #646); the stress test's timing bound ([L-231](known-limits.md#l-231)); CVE-2026-38350, tied to its fix by elimination only ([L-122](known-limits.md#l-122)); L-227's two `libaribb24` records, which still name no fix commit. Still open: [#539](https://github.com/smormah/vsift/issues/539), [#454](https://github.com/smormah/vsift/issues/454) and [#651](https://github.com/smormah/vsift/issues/651).
- **The new features are shown by tests and hosted runs, not by field use:** the larger model on hosted runners, synthetic speech and a few real recordings ([L-265](known-limits.md#l-265)); managed installs on hosted images ([L-112](known-limits.md#l-112)); no person has run VSift on a Mac. The noisy-speech set is not run on hosted macOS ([L-230](known-limits.md#l-230)).

The changelog, the launcher's README and `install.md` say the same things in the words a user reads, and none of them claims that an assistant uses `vsift mcp` well. If any of this makes you want to wait, stop at step 1: nothing is irreversible before step 4.

## 0. Before you merge the pull request

1. **The records of both candidates are merged** (#716, `4120c5f89cfc682ce04bcfdf37e292e8726f9b14`), so the plan's evidence guard is complete for `0.4.0-rc.2`; this pull request is cut from that commit.
2. **Merge nothing else into `release/0.4.x`** between this pull request and the publish except a work-record pull request (`CHANGELOG.md`, `memory/`, `docs/decisions/`, `docs/history/`, `docs/planning/` and `docs/guide/` pages, not `docs/guide/reference/`, `docs/guide/files/` or `docs/planning/delivery-ledger.json`): **a page of `docs/agents/`, `docs/contracts/` or `docs/operations/`, `SECURITY.md` or the root README is refused** (6.8). `main` is not frozen and keeps taking merges for `0.4.1`; nothing of it reaches the branch.
3. **The window this opens is the branch's** ([L-133](known-limits.md#l-133)): on merge the installation guide, the launcher's README and the guide's first page on `release/0.4.x` say that `npm install vsift-cli` installs `0.4.0`, which is true only after step 6; `main`'s copies keep their wording until the records change after the publish. Merge when you can tag and publish within the day.

## 1. Preflight (about 30 minutes; only items 1 and 2 need a browser)

Items 1, 2, 7, 10, 11 and 12 are the model page's, unchanged (trusted publishers saved on all four packages, fork-pull-request approval, the local gates, the `release` environment, the tag ruleset and the release-branch ruleset (6.2 step 8), reading what ships, the choice about `next`). The ones that change:

3. **Find the stable commit**, the merge commit of the pull request whose title starts "The stable release 0.4.0". Write its 40 digits down; `<stable commit>` below is that:

   ```console
   gh pr view <number> --repo smormah/vsift --json state,baseRefName,title,mergeCommit --jq "{state, baseRefName, title, commit: .mergeCommit.oid}"
   ```

   Expect `MERGED` and `release/0.4.x`. Then `git fetch origin --tags` and `git show <stable commit>:Cargo.toml | grep -m1 "^version"` prints `version = "0.4.0"`.
4. **On `release/0.4.x`, every check passed:** `git merge-base --is-ancestor <stable commit> origin/release/0.4.x && echo "on the release branch"` prints `on the release branch`, `git merge-base --is-ancestor v0.4.0-rc.2 <stable commit> && echo "after the candidate"` prints `after the candidate`, and

   ```console
   gh api "repos/smormah/vsift/commits/<stable commit>/check-runs?per_page=100" --paginate --jq '.check_runs[] | select(.status != "completed" or (.conclusion | IN("success", "skipped", "neutral") | not)) | "\(.name): \(.status) \(.conclusion)"'
   ```

   prints nothing (the push to `release/0.4.x` runs `CI`; wait for its `CI result`).
5. **The candidate is the one you mean:** `git tag --list "v0.4.0-rc.*"` prints `v0.4.0-rc.1` and `v0.4.0-rc.2`, the higher being `v0.4.0-rc.2`, and `git tag --list "v0.4.0"` prints nothing.
6. **The delta check, locally, at the stable commit** (the check is compiled from the commit it judges, so check by hand too):

   ```console
   git switch --detach <stable commit>
   cargo run --locked -p vsift-release -- candidate-delta
   ```

   Every file is `version string only`, `shipped document` or `work record`, nothing is `REFUSED`, and it ends "The differences are limited to version strings, the launcher's README, the installation guide and the work record." By hand:

   ```console
   git diff --stat v0.4.0-rc.2 <stable commit> -- crates tools .github skills schemas fixtures fuzz npm plugins Cargo.toml Cargo.lock rust-toolchain.toml deny.toml
   ```

   It must list **only** `Cargo.toml`, `Cargo.lock`, `fuzz/Cargo.toml`, `fuzz/Cargo.lock`, `npm/vsift-cli/package.json` and `npm/vsift-cli/README.md`. **Any line under `crates/`, `tools/`, `.github/`, `skills/`, `schemas/`, `fixtures/`, `plugins/` or any other file of `npm/` means the check was bypassed or wrong: do not publish.** The version files may differ in the version text only:

   ```console
   git diff -U0 v0.4.0-rc.2 <stable commit> -- Cargo.toml Cargo.lock fuzz/Cargo.toml fuzz/Cargo.lock npm/vsift-cli/package.json | grep -c "^[-+][^-+]"
   git diff -U0 v0.4.0-rc.2 <stable commit> -- Cargo.toml Cargo.lock fuzz/Cargo.toml fuzz/Cargo.lock npm/vsift-cli/package.json | grep "^[-+][^-+]" | sed 's/^[-+]//; s/0\.4\.0-rc\.2/0.4.0/' | sort | uniq -c | awk '$1 % 2 == 1'
   git diff --name-only v0.4.0-rc.2 <stable commit> -- docs/planning/delivery-ledger.json docs/guide/reference docs/guide/files
   git diff --name-only v0.4.0-rc.2 <stable commit> | grep -v -e "^CHANGELOG.md$" -e "^memory/" -e "^docs/decisions/" -e "^docs/history/" -e "^docs/planning/" -e "^docs/guide/"
   ```

   Expect `62`, then nothing, then nothing, then exactly these seven lines: `Cargo.lock`, `Cargo.toml`, `docs/operations/install.md`, `fuzz/Cargo.lock`, `fuzz/Cargo.toml`, `npm/vsift-cli/README.md`, `npm/vsift-cli/package.json`. Then `git switch -` (back to your branch).
7. (The model page's, unchanged.)
8. **The evidence ledger is complete for the candidate** (the plan's guard 6; run it yourself first):

   ```console
   cargo run --locked -p vsift-governance -- release-evidence --complete-for 0.4.0-rc.2 --commit 01152186331ce6519514c7d0f13afbffb7d1a38c
   ```

   Expect "VSift release evidence is complete for 0.4.0-rc.2 at 01152186331c." and exit status 0. It says the ledger's records are complete, not that the evidence is good enough to ship: the failed and waived RQ-16, the two standing waivers and the MCP trial above are the part to read. (`--complete-for 0.4.0` fails until the records change after the publish copies the run's `release-delta.json` into the ledger and records the runs of step 10: [L-103](known-limits.md#l-103).)
9. **What npm holds now**, from a shell with no npm login (an empty `NPM_CONFIG_USERCONFIG` and `NPM_CONFIG_GLOBALCONFIG`, two different empty files): `npm view vsift-cli dist-tags` and the same for `@vsift/win32-x64`, `@vsift/darwin-arm64` and `@vsift/linux-x64` print **`{ latest: '0.3.0', next: '0.4.0-rc.2' }` four times** (anything else means something was published or moved since 2026-12-14: stop and tell the coordinator), and `npm view vsift-cli@0.4.0 version` answers 404. Then write down every published version's bytes, so that step 7 can show they are untouched, and the tags' commits:

   ```console
   for v in 0.0.0-stage 0.0.0 0.1.0 0.2.0-rc.1 0.2.0-rc.2 0.2.0-rc.3 0.2.0 0.2.1-rc.1 0.2.1-rc.2 0.2.1-rc.3 0.2.1 0.2.2-rc.1 0.2.2 0.2.3-rc.1 0.2.3 0.2.4-rc.1 0.2.4 0.3.0-rc.1 0.3.0-rc.2 0.3.0-rc.3 0.3.0-rc.4 0.3.0 0.4.0-rc.1 0.4.0-rc.2; do for p in vsift-cli @vsift/win32-x64 @vsift/darwin-arm64 @vsift/linux-x64; do i="$(npm view "$p@$v" dist.integrity 2>/dev/null)"; [ -n "$i" ] && echo "$p@$v $i"; done; done
   for t in v0.2.0-rc.1 v0.2.0-rc.2 v0.2.0-rc.3 v0.2.0 v0.2.1-rc.1 v0.2.1-rc.2 v0.2.1-rc.3 v0.2.1 v0.2.2-rc.1 v0.2.2 v0.2.3-rc.1 v0.2.3 v0.2.4-rc.1 v0.2.4 v0.3.0-rc.1 v0.3.0-rc.2 v0.3.0-rc.3 v0.3.0-rc.4 v0.3.0 v0.4.0-rc.1 v0.4.0-rc.2; do git show --no-patch --format="$t %H" "$t^{commit}"; done
   ```

   The first prints `93` lines (`0.0.0-stage` exists for `@vsift/darwin-arm64` only; the loop takes a few minutes). They must equal the coordinator's snapshot of 2026-12-14 at 04:26 UTC, which holds the 89 values of `0.0.0-stage` to `0.4.0-rc.1` written down at the cut of `0.4.0-rc.2` (unchanged) and the four of `0.4.0-rc.2`, equal to step 7's reading of 2026-12-12:

   ```text
   vsift-cli@0.4.0-rc.2 sha512-kQHyRjNtwhU+mOTTgNrjGqcry8vEDgWpFSRQYT+ndTuhQTzmwMy7McIs5nVlLwfh2wIzsZnuq82Q8Lxk2a58RQ==
   @vsift/win32-x64@0.4.0-rc.2 sha512-t+rWzobUNqINVRHK6VDLXo0RM+RuuxQQotDocMWwE2EcmGnq6ez4v7QTUOV5zURM+nDL6T8TB5RKAReUTGG6Tg==
   @vsift/darwin-arm64@0.4.0-rc.2 sha512-b9A0Q7T6JGjehpDU40x4nhzBQFY7+TRUivWHP4LDN5Uq6ob2RDxGbjhXwYr2Qz2mPiKKBc1nxjTlmVjzZwlnHg==
   @vsift/linux-x64@0.4.0-rc.2 sha512-zBT/DbT24k6vJw96RiWuChugWRDZswyJxFGjI0zYZAXUMLMpqOQDIwVvEKd22vr68YgkqpuOA6TclEsplT5TNQ==
   ```

   The second prints the twenty-one annotated tags' commits: the twenty of `release.md` 6.30 (`v0.2.0-rc.1` to `v0.4.0-rc.1`, the last `8cb9fa9486755bcf880be66265c5e04c21269e69`) and `01152186331ce6519514c7d0f13afbffb7d1a38c` (`v0.4.0-rc.2`; the tag's own object is `a5293874b10939836aec34e11a5906f7d4542fb9`, not listed).

   **One extra read:** `gh api repos/smormah/vsift/releases/latest --jq .tag_name` prints `v0.3.0`.

If any item is not as stated, do not tag; tell the coordinator what you saw.

## 2. Tag the stable commit (the maintainer's own git identity as tagger)

```console
git tag -a v0.4.0 -m "VSift 0.4.0" <stable commit>
git push origin v0.4.0
git show --no-patch --format="%H" "v0.4.0^{commit}"
git cat-file -t v0.4.0
git fetch origin && git merge-base --is-ancestor <stable commit> origin/release/0.4.x && echo "on the release branch"
```

The third command prints the 40 digits you wrote down and the fourth `tag`. A wrong tag **before anything is published** may be moved (`git push origin :refs/tags/v0.4.0`, fix, tag again; the `guard` and the publish's re-check require the tag to name the run's commit); **never after step 4 has started.**

## 3 to 6. Dry run, publish, read the plan, approve

As the model page's steps 3 to 6, with `v0.4.0` and these differences.

**Dry run:**

```console
gh workflow run release.yml --repo smormah/vsift --ref v0.4.0 -f dry_run=true
gh run list --repo smormah/vsift --workflow release.yml --limit 3 --json databaseId,headBranch,headSha,event,status,conclusion,url
```

Pick the run whose `headBranch` is `v0.4.0` and whose `headSha` is the commit you wrote down; write its id down: `<dry-run id>`. The `guard` job answers within a minute (the tag of the workspace version, the tag naming the commit, the commit on `release/0.4.x` with the five rule types; no nightly is asked of a stable version). The **Publish plan** summary must show "Version `0.4.0` (stable), npm dist-tag `latest`, Git tag `v0.4.0`"; the table "What this publication does to the dist-tags" with, **for each of the four packages, `latest` from `0.3.0` to `0.4.0` and `next` staying `0.4.0-rc.2`**; six guards, **all `passed`** (Stable version; Accepted candidate "against `v0.4.0-rc.2` (commit `01152186331c`): 5 version-string, 2 shipped-document and `70` work-record files differ, nothing else"; Registry read; Candidate published ("`0.4.0-rc.2` is published on all four packages"); `latest` moves forward ("`latest` is `0.3.0` on all four packages, a stable version below `0.4.0`, and this version is on none of them"); Evidence ledger ("VSift release evidence is complete for 0.4.0-rc.2 at 01152186331c.")); the section "The evidence ledger's `release_delta` record" with `"verdict": "allowed"`, `"candidate_version": "0.4.0-rc.2"` and `"stable_version": "0.4.0"`; the four `npm publish ... --tag latest --provenance --ignore-scripts` commands in the order `@vsift/darwin-arm64`, `@vsift/win32-x64`, `@vsift/linux-x64`, `vsift-cli`; and the GitHub release commands (draft, then published as **latest**), with ten assets. Download the plan and read the notes:

```console
gh run download <dry-run id> --repo smormah/vsift --name publish-plan --dir plan-dry
```

**Publish:**

```console
gh workflow run release.yml --repo smormah/vsift --ref v0.4.0 -f dry_run=false
gh run list --repo smormah/vsift --workflow release.yml --limit 3 --json databaseId,headBranch,headSha,event,status,conclusion,url
gh run download <publish id> --repo smormah/vsift --name publish-plan --dir plan-publish
diff plan-dry/attestation-subjects.sha256 plan-publish/attestation-subjects.sha256 && diff plan-dry/release-assets.sha256 plan-publish/release-assets.sha256 && echo "the same bytes as the dry run"
```

**Write the publish run's id down: it is the run npm's provenance names.** Its plan must say `Publish plan: PUBLISH a STABLE release after the release environment's approval` and "Afterwards `npm install vsift-cli` installs `0.4.0`." **Keep `plan-publish/release-delta.json`** (the artifact expires seven days after the run; the records change copies it into the ledger). Then **Review deployments**, tick `release`, **Approve and deploy** (the maintainer; the coordinator never approves). After the approval the `publish` job asks the `guard`'s questions again (a moved tag or a branch that lost the commit or a rule refuses it), publishes the four packages with `--tag latest`, reads `latest` back every 30 seconds for up to 20 minutes with `next` unchanged (a wrong answer fails at once), creates the GitHub release as a draft and publishes it as latest, and requires GitHub's own latest release to be `v0.4.0`. If the read-back runs out of time with the packages published, **Re-run failed jobs** on the same run finishes it (6.5), approved again.

The runs of the candidate for comparison (read 2026-12-14): dry run 48980476895 and publish 48986253572; `0.3.0`'s publish job ran three minutes (6.28).

## 7. Check it from the outside (a shell with no npm login and a folder of your own; about ten minutes)

**No sooner than 15 minutes after the publish job ends** (6.4, #618). `npm view vsift-cli dist-tags` (and the three platform packages) prints **`{ latest: '0.4.0', next: '0.4.0-rc.2' }` four times.** The step 1 item 9 loop prints the same `93` values and the same twenty-one tag commits (and the new tag `v0.4.0`, which is not in the loop). Install it without a tag:

```console
mkdir stable-check && cd stable-check && echo '{"private": true}' > package.json
npm install vsift-cli
npm audit signatures
npx vsift --version
gh release view v0.4.0 --repo smormah/vsift --json isPrerelease,isDraft,assets --jq "{isPrerelease, isDraft, assets: (.assets | length)}"
gh api repos/smormah/vsift/releases/latest --jq .tag_name
```

Expect `vsift 0.4.0 (7a5ea05fef22)`, verified registry signatures and attestations, `isPrerelease` false, `isDraft` false and ten assets, and `v0.4.0` (if not: `gh release edit v0.4.0 --repo smormah/vsift --latest`). The installed skill equals the tag's (`diff -r skills/vsift stable-check/node_modules/vsift-cli/skills/vsift` from a checkout of the tag prints nothing). The checksums and attestations are `release.md` 6.4's commands with `v0.4.0`, `--source-ref refs/tags/v0.4.0`, `--signer-workflow smormah/vsift/.github/workflows/release.yml` and `--deny-self-hosted-runners`. **Tell the coordinator** the two run ids, the four `npm view` answers, the output of `npm audit signatures`, the two `gh` answers and anything that failed or was re-run.

## 8. If something fails

The model page's table applies with these numbers. Three differ: "Candidate published" refused means `0.4.0-rc.2` is not on all four packages; "`latest` moves forward" refused means `latest` is not `0.3.0` or `0.4.0` is already on npm with other bytes; "Evidence ledger" refused means the ledger at the stable commit is not complete for `0.4.0-rc.2` at `01152186331c`. The `guard` refusing the dispatch names its reason (the wrong ref, a tag off `release/0.4.x`, a branch without its rule types). **A published version that is bad is never unpublished:** `npm deprecate` it on all four packages, edit the release's notes, and publish `0.4.1` after its own candidate (`release.md` 6.5; a hot fix of `0.4.0` is made on `release/0.4.x`); until then `latest` names the bad version, and pointing `latest` back at `0.3.0` (`npm dist-tag add <package>@0.3.0 latest` for each package, two-factor authentication) is safe and your choice at the time. `0.3.0` keeps receiving security fixes from `release/0.3.x` until `0.4.0` is published (`SECURITY.md`).

## 9. Deprecations (a proposal; the maintainer confirms it before any write)

**The proposal (the planner, 2026-12-14).** Deprecate **`0.4.0-rc.1` and `0.4.0-rc.2`** on all four packages, with the shared message the maintainer chose on 2026-11-06 for `0.2.3-rc.1` and `0.2.4-rc.1`, and used again for the candidates of `0.3.0` on 2026-12-02: `Superseded by a stable release. Install vsift-cli.` That is **four writes, one per package, each with the range `0.4.0-rc.1 || 0.4.0-rc.2`**. **`0.3.0` is a superseded stable release and is not deprecated**, as `0.2.4`, `0.2.3`, `0.2.2` and `0.2.1` were not. Read on 2026-12-14 at 04:46 UTC with no npm login: neither candidate is deprecated on any of the four packages (`npm view <package>@0.4.0-rc.N deprecated` prints nothing for each), nor is `0.3.0`, and `0.3.0-rc.4` prints the shared message. The plan ([`release-0.4.0.md`](release-0.4.0.md), "Where things stand") says of `0.4.0-rc.1` "deprecated at the stable, on the maintainer's confirmation", and `release.md` 6.30 says the deprecation is the maintainer's to confirm.

> The maintainer's confirmation: "As proposed" (given to the coordinator on 2026-12-15); the four writes were made between 01:31 and 01:32 UTC and read back (`release.md` 6.31).

The shipped documents are true either way: the launcher's README and `install.md` say the candidates of `0.4.0` stay published and are not needed, and name no deprecation of them.

After step 7 has passed. The maintainer logs in and approves each npm write with the second factor; a session may type the commands in the maintainer's own terminal under that login, and nothing else runs them (`npm whoami` first: a lapsed login is found here otherwise). **Four writes:**

```console
npm deprecate "vsift-cli@0.4.0-rc.1 || 0.4.0-rc.2" "Superseded by a stable release. Install vsift-cli."
npm deprecate "@vsift/win32-x64@0.4.0-rc.1 || 0.4.0-rc.2" "Superseded by a stable release. Install vsift-cli."
npm deprecate "@vsift/darwin-arm64@0.4.0-rc.1 || 0.4.0-rc.2" "Superseded by a stable release. Install vsift-cli."
npm deprecate "@vsift/linux-x64@0.4.0-rc.1 || 0.4.0-rc.2" "Superseded by a stable release. Install vsift-cli."
```

**Read back every version after every write** (6.23: a write printed `E422` and had still taken effect), from a shell with no npm login:

```console
for v in 0.4.0-rc.1 0.4.0-rc.2 0.4.0 0.3.0 0.3.0-rc.4; do for p in vsift-cli @vsift/win32-x64 @vsift/darwin-arm64 @vsift/linux-x64; do echo "$p@$v [$(npm view "$p@$v" deprecated 2>/dev/null)]"; done; done
```

Expect the message on the eight lines of `0.4.0-rc.1` and `0.4.0-rc.2`, empty brackets for `0.4.0` and `0.3.0`, and the message, unchanged, for `0.3.0-rc.4`. An empty message removes a deprecation. The tags do not move, and `next` still names `0.4.0-rc.2`, now with npm's deprecation warning (the state `0.3.0-rc.4` was in from 2026-12-02 to 2026-12-10, [L-108](known-limits.md#l-108)).

## 10. The hosted checks of the published bytes (none of them can publish)

Each is one dispatch, **no sooner than 15 minutes after the publish job ends** (6.4). Runs of one workflow on one ref share a concurrency group and **a newer waiting run replaces an older waiting one without a word**, so dispatch the second `P14 published artifacts` only after the first has finished, and dispatch each workflow once and wait for its run id (6.28: six dispatches of one workflow while a poll could not reach GitHub). A failed run is a finding: open an issue before re-running (governance rule 14). All are dispatched on the tag `v0.4.0`:

```console
gh workflow run p14-verify-release.yml --repo smormah/vsift --ref v0.4.0 -f version=0.4.0
gh workflow run p13-managed-smoke.yml --repo smormah/vsift --ref v0.4.0 -f published_version=0.4.0
gh workflow run p14-published-artifacts.yml --repo smormah/vsift --ref v0.4.0 -f version=0.4.0 -f from_version=0.3.0
gh workflow run p14-published-artifacts.yml --repo smormah/vsift --ref v0.4.0 -f version=0.4.0 -f from_version=0.4.0-rc.2
gh workflow run p14-scan-reading.yml --repo smormah/vsift --ref v0.4.0 -f version=0.4.0
gh workflow run p14-journeys.yml --repo smormah/vsift --ref v0.4.0 -f version=0.4.0
```

- **`P14 verify release` (RQ-19)** must say `next 0.4.0-rc.2, latest 0.4.0` for each package, not a pre-release, and GitHub's latest release `v0.4.0`, with `stable: candidate-to-stable-delta` and `stable: latest-on-all-four-packages` among the passes. **Within seven days of the publish** (its delta check reads `release-delta.json` from the publish run's artifact), the same day if possible.
- **`P13 managed smoke` (RQ-06)** with the published binary, as `0.4.0-rc.2`'s run 48994505531 had it (`published_version=0.4.0-rc.2`, `upgrade_from` left at its default; 8 of 8 jobs green, the optional groups skipped by design for a published version). **The proposal was to start its upgrade job from `0.3.0`** (`-f upgrade_from=0.3.0`), so that it shows a managed install made by `0.3.0` moving into `0.4.0`'s catalogues with the new optional group. **The workflow at the tag cannot take that start:** the job runs `crates/vsift-cli/tests/p13_managed_upgrade_real.rs` from the tag, which expects the earlier release to have installed whisper.cpp v1.9.2 and the FFmpeg build of 2026-08-31 (`EARLIER_WHISPER`, `EARLIER_MEDIA`) and this build's `setup check` to name both as superseded. `0.3.0` installs whisper.cpp v1.9.5 and FFmpeg `n9.1-7-gb19b76de55`, the same pins as `0.4.0` (only the catalogue revisions moved, `r9` to `r10` on Ubuntu, to add the optional `speech_small` group), so nothing would be superseded and the test would fail on its own expectations, not on the product (read from the source on 2026-12-14, not run; the test is the same on `main`). The job does not install an optional group either. A stable commit may not change a test (6.8). **So the job keeps its default start, `0.2.2`**, as for `0.4.0-rc.2` and `0.3.0`: it shows a managed install made by `0.2.2` told that its FFmpeg and whisper.cpp are superseded for security fixes and moved to the current pins. The move from `0.3.0`, with an optional group, is still the follow-up for `main` that 6.28 named (the test to read the earlier release's pins from its own plan), for the planner.
- **`P14 published artifacts` (RQ-01 to RQ-04)** from `0.3.0` (the release a user upgrades from) and from `0.4.0-rc.2` (the candidate a `next` user upgrades from), the second after the first has finished. `0.4.0-rc.2`'s own runs were from `0.3.0` (48994534351) and `0.2.4` (48999005643).
- **`P14 scan reading` (RQ-13, `repeat`)**, then the short dated reading against **the reading of 2026-12-14** ([`p14-scan-reading-2026-12-14.md`](p14-scan-reading-2026-12-14.md), accepted by the maintainer on 2026-12-14): what the run computed; the diff `v0.4.0-rc.2..v0.4.0` for lockfiles, catalogues, workflows and pins (expected: the version strings and documents only); and whether anything new was published since 14 December. The Node.js pins stay an observation, as on `0.4.0-rc.2`, unless something new reaches them. **A new High or critical finding on a path VSift uses is a finding: it goes to the planner, and the maintainer decides.** The reading is the records change's (step 11).
- **`P14 journeys` (RQ-05) on the tag, with the tag's own tests** (`tests_from` left at `auto`). It passed on `0.4.0-rc.2`'s tag at its first run (48994476365, all three systems). Expect it green on all three systems, with the published `vsift 0.4.0`.
- **Not repeated:** `P07 local ASR` and `P14 malicious media` (RQ-10's stable rule is `carry`, and the stable's source is the candidate's; both passed on `0.4.0-rc.1` and carry). **RQ-05's stable evidence is the `P14 journeys` run alone**, as for `0.3.0` and `0.2.4`: its producer is the journeys workflow, and `0.4.0-rc.2`'s own RQ-05 entry cites the journeys run only. `P16 speakers end to end` and `P16 OCR runner` are not evidence items and are not repeated; nor are the long runs (RQ-07 to RQ-12 are `carry`), the agent batches (RQ-15 and RQ-16, `carry`) or the MCP agent trial. RQ-18 is the `CI` run of the push of the stable commit (its Governance job).

**Expect it all green.** The run ids are written into the records change (step 11).

## 11. After the publish: the records change to `main` (6.18 step 5)

**Within seven days of the publish,** in a pull request **to `main`** that may touch any page (6.8 binds the release branch only until the publish):

1. **Copy `plan-publish/release-delta.json` into the ledger as `release_delta`** (it names `0.3.0` today; nothing copies it for you: [L-103](known-limits.md#l-103)), and give the items whose stable rule is `repeat` (RQ-01 to RQ-06, RQ-13, RQ-18, RQ-19) their own entries for `0.4.0` from the runs of step 10 and the Governance job at the stable commit. The items whose rule is `carry` keep their texts: RQ-07 to RQ-12 and RQ-15 (passed for `0.4.0-rc.2`), RQ-16 (waived for `0.4.0` only, with batch 3's failure) and RQ-14 and RQ-17 (the standing waivers). If a check of step 10 failed, it has its issue first and the planner's ruling, and the entry cites the failed run, its issue and the re-run that passed. `release-evidence --complete-for 0.4.0 --commit <stable commit>` must then pass on `main`.
2. **RQ-13's short dated reading for the stable,** against the reading of 2026-12-14, in the shape of `0.3.0`'s stable reading ([`release-0.3.0.md`](release-0.3.0.md), "The evidence on 0.3.0").
3. **Bring the release branch's work record and the stable commit's shipped documents to `main`:** the ledger, the plan page, both candidates' records and readings, the trial records, the scan reading of 2026-12-14, runbook 6.29 and 6.30, the register entries the branch added (L-290 to L-293), the changelog, `docs/operations/install.md`, `npm/vsift-cli/README.md`, the guide's first page, and **the version strings to `0.4.0`** (`main` is at `0.4.0-rc.1`). The `Release window` workflow runs on that pull request by itself and must find every window commit's lines on `main`. **`main` has moved on for `0.4.1`** (#706's counterpart #705, #709, #710, #712, #715): keep `main`'s code and its register text, and bring only the records; where both sides changed an entry (L-285, narrowed by #715; L-286, deleted by #710; L-289, `main`'s own), keep `main`'s text.
4. **Fold this page into `release.md`** (6.31) and **mark 6.30 a record**, with what the real services showed for `0.4.0`.
5. **Pages the release branch could not change:** the root `README.md` (that `0.4.0` is published, with no launch wording, since the launch is planned on `0.4.1`), `SECURITY.md` (the supported-versions table: `0.4.0` is the newest release, and the `0.3.x` line by its own rule, which says the newest `0.3.x` receives security fixes until `0.4.0` is published), `docs/agents/skill.md`, `docs/agents/trials.md`, `docs/agents/mcp.md` if it names a version, `docs/development.md` (its `--complete-for` lines) and the two memory files.
6. **The maintainer's choices:** the deprecations of step 9; moving `next` (L-108); whether and when `release/0.3.x` and `release/0.2.x` are deleted, now that `0.4.0` is stable (6.29 step 3 left it to this release's records); and the LOKI try-out (RQ-17).

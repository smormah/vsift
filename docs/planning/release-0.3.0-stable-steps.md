# The stable release `0.3.0`: the maintainer's steps

Status: **prepared on 2026-12-02 by the pull request whose title starts "The stable release 0.3.0" (#654), into `release/0.3.x`. Followed: `0.3.0` was tagged and published on 2026-12-02 (tag `v0.3.0` at `4fed0a5b8d9bb73b025facbbaeeb1a1bbc8ea90f`; Release dry run 46921890280 and publish 46936871989), its hosted checks passed (`P13 managed smoke` at the second attempt of one job, #655), and the candidates were deprecated the same day. It is recorded as [`release.md`](../operations/release.md) 6.28.** This was the checklist for tagging, publishing and checking `0.3.0`, the first minor release after the `0.2.x` line and the first stable version on the release branch `release/0.3.x`. It is a planning page and not a section of [`release.md`](../operations/release.md) because `release.md` may not change between the last candidate and the stable release (6.8); it is folded into `release.md` after the publish, in the records change to `main`. **Follow [`release-0.2.4-stable-steps.md`](release-0.2.4-stable-steps.md) (the page for `0.2.4`, which is the model for this one, recorded as `release.md` 6.23, with [`release-0.2.3-stable-steps.md`](release-0.2.3-stable-steps.md) and [`release-0.2.2-stable-steps.md`](release-0.2.2-stable-steps.md) behind it and `release.md` 6.20), `release.md` 6.7, 6.8, 6.18 step 5 and 6.27, with the numbers in the table below and the command lines on this page, which are spelled out so that they can be pasted (Git Bash; in PowerShell too, with one caret: `"$t^{commit}"`. PowerShell passes `^` to git unchanged, so a doubled caret makes git print the tag's parent commit; only `cmd.exe` needs it doubled (corrected on 2026-12-02)).** Everything the model page says that this page does not repeat is unchanged: who does what, the order of the steps, what the dry run's plan must list, the comparison of the two plans, the approval, the failure table and the list of what is irreversible. Nothing here is run by a session except the checks that read: **tagging, dispatching the release workflow, approving the deployment and every npm write are the maintainer's** (the coordinator may type the commands in the maintainer's terminal under the maintainer's login, as on 2026-11-06).

**Plain English first.** `0.3.0` is built from exactly the source of `0.3.0-rc.4`, the candidate published on 2026-12-02 (tag `v0.3.0-rc.4` at `aae89e19c92097165e726281898f1f926c687fac` on `release/0.3.x`): the stable commit differs from that tag only in its version numbers, the launcher's README, the installation guide and the work record, and a program checks that. **It is a minor release with new features, not a hot fix:** one command for a video (`vsift <video>`), the setup door, managed installs on Windows and macOS with the on-screen text and speaker-label parts, jobs with progress, speaker labels, on-screen text, what changed on screen, clock time, search across kept sessions, online links and the AI-integration commands ([`release-0.3.0.md`](release-0.3.0.md), "What is in it"), and the FFmpeg re-pin to the 9.1 line that `0.3.0-rc.4` added for four High FFmpeg records ([L-261](known-limits.md#l-261)). Publishing it moves npm's `latest` from `0.2.4` to `0.3.0` on all four packages; after that, `npm install vsift-cli` with no tag installs `0.3.0`. `next` is not moved (it stays `0.3.0-rc.4`; only the maintainer's own command moves it: [L-108](known-limits.md#l-108)). A published version can never be taken back. **The deprecations are a proposal for the maintainer to confirm** (step 9): `0.3.0-rc.1` to `0.3.0-rc.4` on all four packages, with the shared message decided on 2026-11-06. `0.2.4` is a superseded stable release and is not deprecated.

**The runbook's record for the candidate.** `release.md` 6.27 was followed on 2026-12-01 and 2026-12-02: the cut (#652, `aae89e19`), the push's `CI` (46669350595) and the nightly dispatched on the branch at that commit (46674411163), the maintainer's annotated tag (tag object `0eae6a4f034ec39addd6c65b39334a7df64bc17c`), the dry run (46767633077), the publish (46783145806, first attempt; the maintainer approved; the publish job ran from 01:58 to 02:03 UTC on 2026-12-02), `next` moved from `0.3.0-rc.3` to `0.3.0-rc.4` and `latest` stayed `0.2.4`. Its evidence is recorded in [`release-0.3.0.md`](release-0.3.0.md), "The evidence on 0.3.0-rc.4" (#653, `9d4ab19f`): every run on the tag passed at its first run, and the ledger is complete for it. **The maintainer accepted the candidate's dated scan reading on 2026-12-02** ("Accept the reading", relayed by the coordinator), recorded by this pull request.

## The numbers that change (read the model page with this table)

| | `0.2.4` (the model page, 2026-11-05) | `0.3.0` (this page) |
| --- | --- | --- |
| The version, the tag, the commit | `0.2.4`, `v0.2.4`, the merge commit of "The stable release 0.2.4" (#578, `709de47b4650`) | `0.3.0`, `v0.3.0` (annotated, message `VSift 0.3.0`), **the merge commit on `release/0.3.x` of the pull request whose title starts "The stable release 0.3.0"** (#654, `4fed0a5b8d9bb73b025facbbaeeb1a1bbc8ea90f`, written down at step 1 item 3) |
| Where the commit and the tag are | `release/0.2.x`, not made again (a hot fix) | **`release/0.3.x`**, made at the cut of `0.3.0-rc.1` (2026-11-24) and not made again; the `guard` job refuses a tag its branch does not contain; a stable version needs no nightly of its own. `release/0.2.x` stays at `709de47b4650` (6.24 step 3) |
| The accepted candidate | `v0.2.4-rc.1` at `d44d71532967` | **`v0.3.0-rc.4` at `aae89e19c92097165e726281898f1f926c687fac`** (the highest `v0.3.0-rc.N` tag of four; the check ignores the lower three and every tag of another `X.Y.Z`) |
| What npm holds before | `latest` `0.2.3`, `next` `0.2.4-rc.1` | **`latest` `0.2.4`, `next` `0.3.0-rc.4`**, on all four packages (read 2026-12-02, below) |
| What the plan does | `latest` from `0.2.3` to `0.2.4`; `next` stays `0.2.4-rc.1` | **`latest` from `0.2.4` to `0.3.0`; `next` stays `0.3.0-rc.4`** |
| The `latest moves forward` guard | `latest` is `0.2.3` on all four | `latest` is **`0.2.4`**, a stable version below `0.3.0`, and `0.3.0` is on none of them |
| The evidence ledger guard | complete for `0.2.4-rc.1` at `d44d71532967` | complete for **`0.3.0-rc.4` at `aae89e19c920`** (passes since #653; run again for this pull request on 2026-12-02) |
| The candidate-to-stable file counts | 5 version-string, 2 shipped-document and 11 work-record files | 5 version-string, 2 shipped-document and **11 work-record files** (at the head of the pull request, with the records of #653 in the count: the changelog, the two memory files, ADR 0024, the guide's first page, the backlog, the register, the ledger, the dated scan reading, the plan page and this page; more if a work-record pull request merges before the tag) |
| The version-line count of the by-hand check (step 1 item 6) | `58` | **`58`** (29 changed lines, in pairs; the workspace has the same seven crates) |
| The before-snapshot of the earlier versions | `61` integrity values and 14 tags | **every published version: `81` integrity values and 18 tags** (below; the 77 values and 17 tags the coordinator wrote down after the publish of `0.3.0-rc.4`, and the four new values of `0.3.0-rc.4` and its tag) |
| What `vsift --version` prints | `vsift 0.2.4 (709de47b4650)` | `vsift 0.3.0 (4fed0a5b8d9b)` |
| The GitHub release | becomes GitHub's latest, from `v0.2.3` | becomes GitHub's latest, **from `v0.2.4`** to `v0.3.0` |
| The deprecations afterwards | `0.2.3-rc.1` and `0.2.4-rc.1`, one shared message (done 2026-11-06) | **proposed (step 9): `0.3.0-rc.1`, `0.3.0-rc.2`, `0.3.0-rc.3` and `0.3.0-rc.4`**, the shared message "Superseded by a stable release. Install vsift-cli.", four writes; the maintainer confirms |
| The hosted checks after the publish | on the tag, `P14 journeys` on `main`; `P14 verify release` within seven days | **all on the tag, `P14 journeys` included** (step 10: #640 fixed the driver on the branch, so the `main` route of `0.2.4` is no longer needed); `P14 verify release` within seven days |

## What the release ships untried (read before you decide to publish)

Of the twenty evidence items, ten are `passed` on `0.3.0-rc.4`'s published bytes (RQ-01 to RQ-06, RQ-10, RQ-13, RQ-18 and RQ-19, every run at its first run), RQ-20 is the check itself, and **nine are `waived`, so not passes** ([`release-0.3.0.md`](release-0.3.0.md), "The evidence on 0.3.0-rc.4"). `release-evidence` cannot see the limits of a waiver ([L-179](known-limits.md#l-179)); the decisions' texts do. Each waiver, its reason and the run it cites:

| Item | What is waived | The reason given to the maintainer | The run it cites |
| --- | --- | --- | --- |
| RQ-07 | the fuzzing hour, `Fuzz` at 3,600 s a target | waived for `0.3.0-rc.4` on 2026-12-01 ("Yes, still waive"): rc.4 is rc.3 plus the FFmpeg re-pin, a test-only fix (#640) and rc.3's records; it fuzzes VSift's own parsers, not FFmpeg, and no fuzz seed changed. The re-pin's raised archive limits were not fuzzed for an hour | 45720987273 on `0.3.0-rc.2`'s tag, success |
| RQ-08 | `P14 stress` | waived for `0.3.0` on 2026-11-27 and for `0.3.0-rc.4` on 2026-12-01: one repetition in 1,500 on a loaded Windows runner gave the right outcome after the test's 4-second bound, in each of two attempts ([#519](https://github.com/smormah/vsift/issues/519), [#627](https://github.com/smormah/vsift/issues/627), [L-231](known-limits.md#l-231)); no locking code changed | 45728904838 on `0.3.0-rc.2`'s tag, **failure** (kept as the record the waiver covers) |
| RQ-09 | `P14 load` | 2026-12-01: no worker or admission code changed | 45763905008 on `0.3.0-rc.2`'s tag, success |
| RQ-11 | `P10 durability campaign` and `P13 managed power loss` | 2026-12-01: no store code changed; the power-loss campaign installs one-file stand-ins, not the real archives | 45755911399 and 45755211983 on `0.3.0-rc.2`'s tag, success |
| RQ-12 | `P14 runbook walk` | 2026-12-01: no runbook or worker change | 45765575764 on `0.3.0-rc.2`'s tag, success |
| RQ-15, RQ-16 | agent-trial batches 2 and 3 | 2026-12-01: the skill, the freeze and the help are unchanged since the batches | both batches on the published `0.3.0-rc.3` at `cbcca438`, 2026-11-29: every gate met with Claude data (Codex not run, waived for `0.3.0`) |
| RQ-14 | the adversarial evidence of the strict worker's isolation | carried to `0.3.0` on 2026-11-29; required for `1.0.0` ([L-068](known-limits.md#l-068)) | none |
| RQ-17 | the maintainer's try-outs: Smart App Control, a Windows download, a clean machine, a Mac | carried to `0.3.0` on 2026-11-29; the clean-machine try-out on LOKI moves to after the stable ([L-143](known-limits.md#l-143)) | none |

RQ-04's two long dispatches on the tag (`P14 compatibility` 45719927132 and `P14 local upgrade` 45720111771, both on `0.3.0-rc.2`'s tag, success) are waived inside an item that is `passed` on runs of all its three parts. The texts of RQ-07, RQ-09, RQ-11, RQ-12, RQ-15 and RQ-16 name the candidate `0.3.0-rc.4`, from which this stable is cut; RQ-08, RQ-14 and RQ-17 name the release `0.3.0`; none names anything later, and the next cut sets each item back to `planned`.

**What the release does not fix** (the open register entries and issues, read on 2026-12-02):

- **[#351](https://github.com/smormah/vsift/issues/351) is fixed by the re-pin** ([L-144](known-limits.md#l-144)): `0.3.0-rc.4`'s reading of 2026-12-02 finds CVE-2026-107678's three fix commits ancestors of the pinned `b19b76de5528`, and `P14 malicious media` on the tag saw the `mp4-pssh-200000` case finish ingest in 0.6 s where `0.2.4-rc.1` ran into VSift's 15-second bound (observed, not asserted). L-227's five FFmpeg records are fixed too. The entries and #351 are closed by the records after the publish, not by this page.
- **Not settled by the new build:** CVE-2026-38350 (libswscale), tied to its fix by elimination only, an accepted residual ([L-122](known-limits.md#l-122), [#272](https://github.com/smormah/vsift/issues/272)); and L-227's two `libaribb24` records, which still name no fix commit.
- **Known issues, owned by the release after `0.3.0`:** a kill while an artifact is written can leave a file that fails the same write for the rest of an ephemeral session ([L-259](known-limits.md#l-259), [#642](https://github.com/smormah/vsift/issues/642)); after a retain, the result's `lifecycle` describes the bundle, not the session ([L-260](known-limits.md#l-260), #646); the stress timing bound (L-231). Still open: [#539](https://github.com/smormah/vsift/issues/539) and [#454](https://github.com/smormah/vsift/issues/454).
- **The new features are shown by tests and hosted runs, not by field use:** managed installs on Windows and macOS on hosted images ([L-112](known-limits.md#l-112)); speaker labels and on-screen text on synthetic media and a few real recordings; no person has run VSift on a Mac. The noisy-speech set is not run on hosted macOS ([L-230](known-limits.md#l-230)).

The changelog, the launcher's README and `install.md` say the same things in the words a user reads. If any of this makes you want to wait, stop at step 1: nothing is irreversible before step 4.

## 0. Before you merge the pull request

1. **The records of the candidate are merged** (#653, `9d4ab19f007a53ca83e0ec479270163f0f077143`), so the plan's evidence guard is complete for `0.3.0-rc.4`; this pull request is cut from that commit.
2. **Merge nothing else into `release/0.3.x`** between this pull request and the publish except a work-record pull request (`CHANGELOG.md`, `memory/`, `docs/decisions/`, `docs/history/`, `docs/planning/` and `docs/guide/` pages, not `docs/guide/reference/`, `docs/guide/files/` or `docs/planning/delivery-ledger.json`): **a page of `docs/agents/` or `docs/operations/`, `SECURITY.md` or the root README is refused** (6.8). `main` is not frozen and keeps taking merges; nothing of it reaches the branch.
3. **The window this opens is the branch's** ([L-133](known-limits.md#l-133)): on merge the installation guide, the launcher's README and the guide's first page on `release/0.3.x` say that `npm install vsift-cli` installs `0.3.0`, which is true only after step 6; `main`'s copies keep their wording until the records change after the publish. Merge when you can tag and publish within the day.

## 1. Preflight (about 30 minutes; only items 1 and 2 need a browser)

Items 1, 2, 7, 10, 11 and 12 are the model page's, unchanged (trusted publishers saved on all four packages, fork-pull-request approval, the local gates, the `release` environment, the tag ruleset and the release-branch ruleset (6.2 step 8), reading what ships, the choice about `next`). The ones that change:

3. **Find the stable commit**, the merge commit of the pull request whose title starts "The stable release 0.3.0". Write its 40 digits down; `<stable commit>` below is that:

   ```console
   gh pr view <number> --repo smormah/vsift --json state,baseRefName,title,mergeCommit --jq "{state, baseRefName, title, commit: .mergeCommit.oid}"
   ```

   Expect `MERGED` and `release/0.3.x`. Then `git fetch origin --tags` and `git show <stable commit>:Cargo.toml | grep -m1 "^version"` prints `version = "0.3.0"`.
4. **On `release/0.3.x`, every check passed:** `git merge-base --is-ancestor <stable commit> origin/release/0.3.x && echo "on the release branch"` prints `on the release branch`, `git merge-base --is-ancestor v0.3.0-rc.4 <stable commit> && echo "after the candidate"` prints `after the candidate`, and

   ```console
   gh api "repos/smormah/vsift/commits/<stable commit>/check-runs?per_page=100" --paginate --jq '.check_runs[] | select(.status != "completed" or (.conclusion | IN("success", "skipped", "neutral") | not)) | "\(.name): \(.status) \(.conclusion)"'
   ```

   prints nothing (the push to `release/0.3.x` runs `CI`; wait for its `CI result`).
5. **The candidate is the one you mean:** `git tag --list "v0.3.0-rc.*"` prints `v0.3.0-rc.1` to `v0.3.0-rc.4`, the highest being `v0.3.0-rc.4`, and `git tag --list "v0.3.0"` prints nothing.
6. **The delta check, locally, at the stable commit** (the check is compiled from the commit it judges, so check by hand too):

   ```console
   git switch --detach <stable commit>
   cargo run --locked -p vsift-release -- candidate-delta
   ```

   Every file is `version string only`, `shipped document` or `work record`, nothing is `REFUSED`, and it ends "The differences are limited to version strings, the launcher's README, the installation guide and the work record." By hand:

   ```console
   git diff --stat v0.3.0-rc.4 <stable commit> -- crates tools .github skills schemas fixtures fuzz npm plugins Cargo.toml Cargo.lock rust-toolchain.toml deny.toml
   ```

   It must list **only** `Cargo.toml`, `Cargo.lock`, `fuzz/Cargo.toml`, `fuzz/Cargo.lock`, `npm/vsift-cli/package.json` and `npm/vsift-cli/README.md`. **Any line under `crates/`, `tools/`, `.github/`, `skills/`, `schemas/`, `fixtures/`, `plugins/` or any other file of `npm/` means the check was bypassed or wrong: do not publish.** The version files may differ in the version text only:

   ```console
   git diff -U0 v0.3.0-rc.4 <stable commit> -- Cargo.toml Cargo.lock fuzz/Cargo.toml fuzz/Cargo.lock npm/vsift-cli/package.json | grep -c "^[-+][^-+]"
   git diff -U0 v0.3.0-rc.4 <stable commit> -- Cargo.toml Cargo.lock fuzz/Cargo.toml fuzz/Cargo.lock npm/vsift-cli/package.json | grep "^[-+][^-+]" | sed 's/^[-+]//; s/0\.3\.0-rc\.4/0.3.0/' | sort | uniq -c | awk '$1 % 2 == 1'
   git diff --name-only v0.3.0-rc.4 <stable commit> -- docs/planning/delivery-ledger.json docs/guide/reference docs/guide/files
   git diff --name-only v0.3.0-rc.4 <stable commit> | grep -v -e "^CHANGELOG.md$" -e "^memory/" -e "^docs/decisions/" -e "^docs/history/" -e "^docs/planning/" -e "^docs/guide/"
   ```

   Expect `58`, then nothing, then nothing, then exactly these seven lines: `Cargo.lock`, `Cargo.toml`, `docs/operations/install.md`, `fuzz/Cargo.lock`, `fuzz/Cargo.toml`, `npm/vsift-cli/README.md`, `npm/vsift-cli/package.json`. Then `git switch -` (back to your branch).
7. (The model page's, unchanged.)
8. **The evidence ledger is complete for the candidate** (the plan's guard 6; run it yourself first):

   ```console
   cargo run --locked -p vsift-governance -- release-evidence --complete-for 0.3.0-rc.4 --commit aae89e19c92097165e726281898f1f926c687fac
   ```

   Expect "VSift release evidence is complete for 0.3.0-rc.4 at aae89e19c920." and exit status 0. It says the ledger's records are complete, not that the evidence is good enough to ship: the nine waived items above are the part to read. (`--complete-for 0.3.0` fails until the records change after the publish copies the run's `release-delta.json` into the ledger and records the runs of step 10: [L-103](known-limits.md#l-103).)
9. **What npm holds now**, from a shell with no npm login (an empty `NPM_CONFIG_USERCONFIG` and `NPM_CONFIG_GLOBALCONFIG`, two different empty files): `npm view vsift-cli dist-tags` and the same for `@vsift/win32-x64`, `@vsift/darwin-arm64` and `@vsift/linux-x64` print **`{ latest: '0.2.4', next: '0.3.0-rc.4' }` four times** (anything else means something was published or moved since 2026-12-02: stop and tell the coordinator), and `npm view vsift-cli@0.3.0 version` answers 404. Then write down every published version's bytes, so that step 7 can show they are untouched, and the tags' commits:

   ```console
   for v in 0.0.0-stage 0.0.0 0.1.0 0.2.0-rc.1 0.2.0-rc.2 0.2.0-rc.3 0.2.0 0.2.1-rc.1 0.2.1-rc.2 0.2.1-rc.3 0.2.1 0.2.2-rc.1 0.2.2 0.2.3-rc.1 0.2.3 0.2.4-rc.1 0.2.4 0.3.0-rc.1 0.3.0-rc.2 0.3.0-rc.3 0.3.0-rc.4; do for p in vsift-cli @vsift/win32-x64 @vsift/darwin-arm64 @vsift/linux-x64; do i="$(npm view "$p@$v" dist.integrity 2>/dev/null)"; [ -n "$i" ] && echo "$p@$v $i"; done; done
   for t in v0.2.0-rc.1 v0.2.0-rc.2 v0.2.0-rc.3 v0.2.0 v0.2.1-rc.1 v0.2.1-rc.2 v0.2.1-rc.3 v0.2.1 v0.2.2-rc.1 v0.2.2 v0.2.3-rc.1 v0.2.3 v0.2.4-rc.1 v0.2.4 v0.3.0-rc.1 v0.3.0-rc.2 v0.3.0-rc.3 v0.3.0-rc.4; do git show --no-patch --format="$t %H" "$t^{commit}"; done
   ```

   The first prints `81` lines (`0.0.0-stage` exists for `@vsift/darwin-arm64` only; the loop takes a few minutes). The 77 values of `0.0.0-stage` to `0.3.0-rc.3` are those the coordinator wrote down after the publish of `0.3.0-rc.4` (its step 7, on 2026-12-02, equal to its step 0's), and the four of `0.3.0-rc.4` were read on 2026-12-02:

   ```text
   vsift-cli@0.3.0-rc.4 sha512-FtshViR+dWhGBEEk88vyxTrUwqDG4Gl0mc+Bvphwoxvqd8s5iGH+d/l6NAsLYL3Ae8VRVe8bkdt6Gexjz3lQnA==
   @vsift/win32-x64@0.3.0-rc.4 sha512-ZvHiZdmY6LyL53cy1QHyXtI1jLuglTTr978lxtXQdSh3puSXAFU/9Gu5N4RgJRY809biFZg7/eeo52R0424UZQ==
   @vsift/darwin-arm64@0.3.0-rc.4 sha512-UxbqsGFmNA3XucayqZVaCEL/dVTv7N943y3KIE+YEfBO/PU2oruFqa738Vro7cFMzsuBjerBK67nQZXzsTtrKA==
   @vsift/linux-x64@0.3.0-rc.4 sha512-rksrU5KyhSY2Un5wDreNsBXMlirgTgIeuaFvwiP4fl+BWd4i45e7nJV71S6k4GchqUwsFOCp2dPGOUfvxHS38g==
   ```

   The second prints the eighteen annotated tags' commits: the seventeen of `release.md` 6.27 (`v0.2.0-rc.1` to `v0.3.0-rc.3`, the last `cbcca438269bf4bf72e211e32213640432f19f1c`) and `aae89e19c92097165e726281898f1f926c687fac` (`v0.3.0-rc.4`; the tag's own object is `0eae6a4f034ec39addd6c65b39334a7df64bc17c`, not listed).

   **One extra read:** `gh api repos/smormah/vsift/releases/latest --jq .tag_name` prints `v0.2.4`.

If any item is not as stated, do not tag; tell the coordinator what you saw.

## 2. Tag the stable commit (the maintainer's own git identity as tagger)

```console
git tag -a v0.3.0 -m "VSift 0.3.0" <stable commit>
git push origin v0.3.0
git show --no-patch --format="%H" "v0.3.0^{commit}"
git cat-file -t v0.3.0
git fetch origin && git merge-base --is-ancestor <stable commit> origin/release/0.3.x && echo "on the release branch"
```

The third command prints the 40 digits you wrote down and the fourth `tag`. A wrong tag **before anything is published** may be moved (`git push origin :refs/tags/v0.3.0`, fix, tag again; the `guard` and the publish's re-check require the tag to name the run's commit); **never after step 4 has started.**

## 3 to 6. Dry run, publish, read the plan, approve

As the model page's steps 3 to 6, with `v0.3.0` and these differences.

**Dry run:**

```console
gh workflow run release.yml --repo smormah/vsift --ref v0.3.0 -f dry_run=true
gh run list --repo smormah/vsift --workflow release.yml --limit 3 --json databaseId,headBranch,headSha,event,status,conclusion,url
```

Pick the run whose `headBranch` is `v0.3.0` and whose `headSha` is the commit you wrote down; write its id down: `<dry-run id>`. The `guard` job answers within a minute (the tag of the workspace version, the tag naming the commit, the commit on `release/0.3.x` with the five rule types; no nightly is asked of a stable version). The **Publish plan** summary must show "Version `0.3.0` (stable), npm dist-tag `latest`, Git tag `v0.3.0`"; the table "What this publication does to the dist-tags" with, **for each of the four packages, `latest` from `0.2.4` to `0.3.0` and `next` staying `0.3.0-rc.4`**; six guards, **all `passed`** (Stable version; Accepted candidate "against `v0.3.0-rc.4` (commit `aae89e19c920`): 5 version-string, 2 shipped-document and 11 work-record files differ, nothing else"; Registry read; Candidate published ("`0.3.0-rc.4` is published on all four packages"); `latest` moves forward ("`latest` is `0.2.4` on all four packages, a stable version below `0.3.0`, and this version is on none of them"); Evidence ledger ("VSift release evidence is complete for 0.3.0-rc.4 at aae89e19c920.")); the section "The evidence ledger's `release_delta` record" with `"verdict": "allowed"`, `"candidate_version": "0.3.0-rc.4"` and `"stable_version": "0.3.0"`; the four `npm publish ... --tag latest --provenance --ignore-scripts` commands in the order `@vsift/darwin-arm64`, `@vsift/win32-x64`, `@vsift/linux-x64`, `vsift-cli`; and the GitHub release commands (draft, then published as **latest**), with ten assets. Download the plan and read the notes:

```console
gh run download <dry-run id> --repo smormah/vsift --name publish-plan --dir plan-dry
```

**Publish:**

```console
gh workflow run release.yml --repo smormah/vsift --ref v0.3.0 -f dry_run=false
gh run list --repo smormah/vsift --workflow release.yml --limit 3 --json databaseId,headBranch,headSha,event,status,conclusion,url
gh run download <publish id> --repo smormah/vsift --name publish-plan --dir plan-publish
diff plan-dry/attestation-subjects.sha256 plan-publish/attestation-subjects.sha256 && diff plan-dry/release-assets.sha256 plan-publish/release-assets.sha256 && echo "the same bytes as the dry run"
```

**Write the publish run's id down: it is the run npm's provenance names.** Its plan must say `Publish plan: PUBLISH a STABLE release after the release environment's approval` and "Afterwards `npm install vsift-cli` installs `0.3.0`." **Keep `plan-publish/release-delta.json`** (the artifact expires seven days after the run; the records change copies it into the ledger). Then **Review deployments**, tick `release`, **Approve and deploy** (the maintainer; the coordinator never approves). After the approval the `publish` job asks the `guard`'s questions again (a moved tag or a branch that lost the commit or a rule refuses it), publishes the four packages with `--tag latest`, reads `latest` back every 30 seconds for up to 20 minutes with `next` unchanged (a wrong answer fails at once), creates the GitHub release as a draft and publishes it as latest, and requires GitHub's own latest release to be `v0.3.0`. If the read-back runs out of time with the packages published, **Re-run failed jobs** on the same run finishes it (6.5), approved again.

The runs of the candidate for comparison (read 2026-12-02): dry run 46767633077 and publish 46783145806; `0.2.4`'s read-back of `latest` took about six minutes (6.23).

## 7. Check it from the outside (a shell with no npm login and a folder of your own; about ten minutes)

**No sooner than 15 minutes after the publish job ends** (6.4, #618). `npm view vsift-cli dist-tags` (and the three platform packages) prints **`{ latest: '0.3.0', next: '0.3.0-rc.4' }` four times.** The step 1 item 9 loop prints the same `81` values and the same eighteen tag commits (and the new tag `v0.3.0`, which is not in the loop). Install it without a tag:

```console
mkdir stable-check && cd stable-check && echo '{"private": true}' > package.json
npm install vsift-cli
npm audit signatures
npx vsift --version
gh release view v0.3.0 --repo smormah/vsift --json isPrerelease,isDraft,assets --jq "{isPrerelease, isDraft, assets: (.assets | length)}"
gh api repos/smormah/vsift/releases/latest --jq .tag_name
```

Expect `vsift 0.3.0 (<the first 12 digits of the stable commit>)`, verified registry signatures and attestations, `isPrerelease` false, `isDraft` false and ten assets, and `v0.3.0` (if not: `gh release edit v0.3.0 --repo smormah/vsift --latest`). The installed skill equals the tag's (`diff -r skills/vsift stable-check/node_modules/vsift-cli/skills/vsift` from a checkout of the tag prints nothing). The checksums and attestations are `release.md` 6.4's commands with `v0.3.0`, `--source-ref refs/tags/v0.3.0`, `--signer-workflow smormah/vsift/.github/workflows/release.yml` and `--deny-self-hosted-runners`. **Tell the coordinator** the two run ids, the four `npm view` answers, the output of `npm audit signatures`, the two `gh` answers and anything that failed or was re-run.

## 8. If something fails

The model page's table applies with these numbers. Three differ: "Candidate published" refused means `0.3.0-rc.4` is not on all four packages; "`latest` moves forward" refused means `latest` is not `0.2.4` or `0.3.0` is already on npm with other bytes; "Evidence ledger" refused means the ledger at the stable commit is not complete for `0.3.0-rc.4` at `aae89e19c920`. The `guard` refusing the dispatch names its reason (the wrong ref, a tag off `release/0.3.x`, a branch without its rule types). **A published version that is bad is never unpublished:** `npm deprecate` it on all four packages, edit the release's notes, and publish `0.3.1` after its own candidate (`release.md` 6.5; the candidate is made on `release/0.3.x`); until then `latest` names the bad version, and pointing `latest` back at `0.2.4` (`npm dist-tag add <package>@0.2.4 latest` for each package, two-factor authentication) is safe and your choice at the time. Note that `0.2.4` lacks the FFmpeg fixes of L-261 and cannot install its managed FFmpeg on a new Ubuntu machine ([L-254](known-limits.md#l-254)).

## 9. Deprecations (a proposal; the maintainer confirms it before any write)

**The proposal (the planner, 2026-12-02).** Deprecate **`0.3.0-rc.1`, `0.3.0-rc.2`, `0.3.0-rc.3` and `0.3.0-rc.4`** on all four packages, with the shared message the maintainer chose on 2026-11-06 for `0.2.3-rc.1` and `0.2.4-rc.1`, `Superseded by a stable release. Install vsift-cli.` That is **four writes, one per package, each with the range `0.3.0-rc.1 || 0.3.0-rc.2 || 0.3.0-rc.3 || 0.3.0-rc.4`**. **`0.2.4` is a superseded stable release and is not deprecated**, as `0.2.3`, `0.2.2` and `0.2.1` were not. Read on 2026-12-02: none of the four candidates is deprecated (`npm view vsift-cli@0.3.0-rc.N deprecated` prints nothing for each), and `0.2.3-rc.1` and `0.2.4-rc.1` print the shared message. The plan ([`release-0.3.0.md`](release-0.3.0.md), "Where things stand") says of each candidate "deprecated at the stable release, not before", and `release.md` 6.27 says the deprecation is the maintainer's to confirm.

> The maintainer's confirmation (2026-12-02, the maintainer's yes to this step, relayed by the coordinator): **as proposed**, the four candidates with the shared message, in four writes (one per package, with the range `0.3.0-rc.1 || 0.3.0-rc.2 || 0.3.0-rc.3 || 0.3.0-rc.4`), each approved by the maintainer; done on 2026-12-02 between 22:11 and 22:16 UTC and read back at 22:15 UTC ([`release-0.3.0.md`](release-0.3.0.md), "The evidence on 0.3.0").

The shipped documents are true either way: the launcher's README and `install.md` say the candidates of `0.3.0` stay published and are not needed, and name no deprecation of them.

After step 7 has passed. The maintainer logs in and approves each npm write with the second factor; a session may type the commands in the maintainer's own terminal under that login, and nothing else runs them (`npm whoami` first: a lapsed login is found here otherwise). **Four writes:**

```console
npm deprecate "vsift-cli@0.3.0-rc.1 || 0.3.0-rc.2 || 0.3.0-rc.3 || 0.3.0-rc.4" "Superseded by a stable release. Install vsift-cli."
npm deprecate "@vsift/win32-x64@0.3.0-rc.1 || 0.3.0-rc.2 || 0.3.0-rc.3 || 0.3.0-rc.4" "Superseded by a stable release. Install vsift-cli."
npm deprecate "@vsift/darwin-arm64@0.3.0-rc.1 || 0.3.0-rc.2 || 0.3.0-rc.3 || 0.3.0-rc.4" "Superseded by a stable release. Install vsift-cli."
npm deprecate "@vsift/linux-x64@0.3.0-rc.1 || 0.3.0-rc.2 || 0.3.0-rc.3 || 0.3.0-rc.4" "Superseded by a stable release. Install vsift-cli."
```

**Read back every version after every write** (6.23: a write printed `E422` and had still taken effect; and a deprecation decided for `0.2.3-rc.1` was found missing only at the next release), from a shell with no npm login:

```console
for v in 0.3.0-rc.1 0.3.0-rc.2 0.3.0-rc.3 0.3.0-rc.4 0.3.0 0.2.4 0.2.4-rc.1 0.2.3-rc.1; do for p in vsift-cli @vsift/win32-x64 @vsift/darwin-arm64 @vsift/linux-x64; do echo "$p@$v [$(npm view "$p@$v" deprecated 2>/dev/null)]"; done; done
```

Expect the message on the sixteen lines of `0.3.0-rc.1` to `0.3.0-rc.4`, empty brackets for `0.3.0` and `0.2.4`, and the message, unchanged, for `0.2.4-rc.1` and `0.2.3-rc.1`. An empty message removes a deprecation. The tags do not move, and `next` still names `0.3.0-rc.4`, now with npm's deprecation warning (the state `0.2.4-rc.1` has been in since 2026-11-06, [L-108](known-limits.md#l-108)).

## 10. The hosted checks of the published bytes (none of them can publish)

Each is one dispatch, **no sooner than 15 minutes after the publish job ends** (6.4). Runs of one workflow on one ref share a concurrency group and **a newer waiting run replaces an older waiting one without a word**, so dispatch the second `P14 published artifacts` only after the first has finished. A failed run is a finding: open an issue before re-running (governance rule 14). All are dispatched on the tag `v0.3.0`:

```console
gh workflow run p14-verify-release.yml --repo smormah/vsift --ref v0.3.0 -f version=0.3.0
gh workflow run p13-managed-smoke.yml --repo smormah/vsift --ref v0.3.0 -f published_version=0.3.0
gh workflow run p14-published-artifacts.yml --repo smormah/vsift --ref v0.3.0 -f version=0.3.0 -f from_version=0.2.4
gh workflow run p14-published-artifacts.yml --repo smormah/vsift --ref v0.3.0 -f version=0.3.0 -f from_version=0.3.0-rc.4
gh workflow run p14-scan-reading.yml --repo smormah/vsift --ref v0.3.0 -f version=0.3.0
gh workflow run p14-journeys.yml --repo smormah/vsift --ref v0.3.0 -f version=0.3.0
```

- **`P14 verify release` (RQ-19)** must say `next 0.3.0-rc.4, latest 0.3.0` for each package, not a pre-release, and GitHub's latest release `v0.3.0`, with `stable: candidate-to-stable-delta` and `stable: latest-on-all-four-packages` among the passes. **Within seven days of the publish** (its delta check reads `release-delta.json` from the publish run's artifact), the same day if possible.
- **`P13 managed smoke` (RQ-06)** with the published binary, as `0.3.0-rc.4`'s run 46794507321 had it (`published_version` set, `upgrade_from` left at its default). **The proposal was to start its upgrade job from `0.2.4`** (`-f upgrade_from=0.2.4`), so that it shows the move from `0.2.4`'s FFmpeg 9.0 build to 9.1 with the supersede notice for security fixes. **The workflow at the tag cannot take that start:** the job runs `crates/vsift-cli/tests/p13_managed_upgrade_real.rs` from the tag, which expects the earlier release to have installed whisper.cpp v1.9.2 and the FFmpeg build of 2026-08-31 (`EARLIER_WHISPER`, `EARLIER_MEDIA`) and two superseded components; `0.2.4` installs whisper.cpp v1.9.5 and the build of 2026-10-31, so the test would fail on its own expectations, not on the product (read from the source on 2026-12-02, not run). A stable commit may not change a test (6.8). **So the job keeps its default start, `0.2.2`**, as for `0.3.0-rc.4` and `0.2.4`: it shows a managed install made by `0.2.2` told that its FFmpeg and its whisper.cpp are superseded for security fixes, and `setup install` moving it to FFmpeg `n9.1-7-gb19b76de55`. The move from `0.2.4`'s build is a follow-up for `main` (the test to read the earlier release's pins from its own plan), for the planner.
- **`P14 published artifacts` (RQ-01 to RQ-04)** from `0.2.4` (the release a user upgrades from) and from `0.3.0-rc.4` (the candidate a `next` user upgrades from), the second after the first has finished.
- **`P14 scan reading` (RQ-13, `repeat`)**, then the short dated reading against **`0.3.0-rc.4`'s reading of 2026-12-02** ([`p14-scan-reading-2026-12-02.md`](p14-scan-reading-2026-12-02.md), accepted by the maintainer on 2026-12-02): what the run computed; the diff `v0.3.0-rc.4..v0.3.0` for lockfiles, catalogues, workflows and pins (expected: the version strings and documents only); and whether anything new was published since 2 December. **A new High or critical finding on a path VSift uses is a finding: it goes to the planner, and the maintainer decides.** The reading is the records change's (step 11).
- **`P14 journeys` (RQ-05) on the tag, with the tag's own tests** (`tests_from` left at `auto`). It passed on `0.3.0-rc.4`'s tag at its first run (46794502451, all three systems). **The `main` route of `0.2.4`** (`--ref main -f tests_from=workflow-ref`) **is no longer needed:** #640, H19's fix of the journeys driver and the P10 checkpoint, is in the tag, and the noisy-speech set is skipped on hosted macOS by the tag's own driver (#520, L-230). Expect it green on all three systems, with the published `vsift 0.3.0`. #639 closes with this run's pass and the investigation's reading (the planner).
- **Not repeated:** `P07 local ASR` and `P14 malicious media` (RQ-10's stable rule is `carry`, and the stable's source is the candidate's; both passed on `0.3.0-rc.4`'s tag). **RQ-05's stable evidence is the `P14 journeys` run alone**, as for `0.2.4` (its producer is the journeys workflow; `P07 local ASR` was a second source for the candidate only). `P16 speakers end to end` and `P16 OCR runner` are not evidence items and are not repeated. RQ-18 is the `CI` run of the push of the stable commit (its Governance job).

**Expect it all green.** The run ids are written into the records change (step 11).

## 11. After the publish: the records change to `main` (6.18 step 5)

**Within seven days of the publish,** in a pull request **to `main`** that may touch any page (6.8 binds the release branch only until the publish):

1. **Copy `plan-publish/release-delta.json` into the ledger as `release_delta`** (it names `0.2.4` today; nothing copies it for you: [L-103](known-limits.md#l-103)), and give the items whose stable rule is `repeat` (RQ-01 to RQ-06, RQ-13, RQ-18, RQ-19) their own entries for `0.3.0` from the runs of step 10 and the Governance job at the stable commit. The waived items (RQ-07, RQ-08, RQ-09, RQ-11, RQ-12, RQ-15, RQ-16) and the carried waivers (RQ-14, RQ-17) keep their texts. `release-evidence --complete-for 0.3.0 --commit <stable commit>` must then pass on `main`.
2. **RQ-13's short dated reading for the stable,** against `0.3.0-rc.4`'s reading of 2026-12-02, in the shape of `release-0.2.4.md`'s "RQ-13: the stable's reading" (step 10).
3. **[L-261](known-limits.md#l-261) resolves** with `0.3.0-rc.4`'s evidence and that reading: the published `0.3.0` installs `n9.1-7-gb19b76de55`. The entry leaves the register, with its counts and date line. L-144's and L-227's FFmpeg-code records are read the same way. #645 and #351 stay open until the planner closes them with the evidence.
4. **Bring the release branch's work record and the stable commit's shipped documents to `main`:** the ledger, the plan page, `0.3.0-rc.2` to `0.3.0-rc.4`'s records and readings, the scan readings of 2026-11-29 and 2026-12-02, the register entries the branch added (L-260, L-261's history), the changelog, `docs/operations/install.md`, `npm/vsift-cli/README.md`, the guide's first page, and **the version strings to `0.3.0`** (`main` is at `0.3.0-rc.1`). The `Release window` workflow runs on that pull request by itself and must find every window commit's lines on `main`; where `main` has moved on (H14, H15, #641, #650), keep `main`'s code and bring only the records.
5. **Fold this page into `release.md`** (the next number after 6.27) and **mark 6.25 to 6.27 records**, with what the real services showed for `0.3.0`.
6. **Pages the release branch could not change:** the root `README.md` (its first screen moves to `vsift setup` and `vsift ./your-video.mp4`, the planner's ruling of 2026-11-23), `SECURITY.md` (the supported-versions table: `0.3.0` is the newest release, and the `0.2.x` line by its own rule), `docs/agents/skill.md`, `docs/agents/trials.md`, `docs/development.md`, and the register's L-046 rewrite (OCR, speaker labels and links are no longer exclusions).
7. **The maintainer's choices:** the deprecations of step 9, moving `next` (L-108), and the LOKI try-out after the stable (RQ-17).

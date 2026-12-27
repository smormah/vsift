# The stable release `0.4.1`: the maintainer's steps

Status: **prepared on 2026-12-24 by the pull request whose title starts "The stable release 0.4.1" (#769), into `release/0.4.x`. Followed:** `0.4.1` was tagged and published (tag `v0.4.1` at `94200ed1563c03ba833876fc025bd782703bcfa9`; Release dry run 51963586789 and publish 51975940899, whose publish job ended on 2026-12-26 at 17:13 UTC). **Its hosted checks are recorded in [`release-0.4.1.md`](release-0.4.1.md#the-evidence-on-041), and the runbook's record is [`release.md`](../operations/release.md) 6.34. This page is kept beside it as the full list of command lines, as it stood when it was followed.** This is the checklist for tagging, publishing and checking `0.4.1`. It is a planning page and not a section of [`release.md`](../operations/release.md) because `release.md` may not change between the last candidate and the stable release (6.8); the records change to `main` after the publish folded it in. The model is [`release-0.4.0-stable-steps.md`](release-0.4.0-stable-steps.md), recorded as `release.md` 6.31.

**Who does what.** Tagging, dispatching the release workflow, approving the deployment, editing the GitHub release and every npm write are the maintainer's. The coordinator may type those commands in the maintainer's terminal, under the maintainer's login. The coordinator merges, runs the checks that only read, and dispatches the hosted checks of step 10.

**How the commands are written.** The maintainer's commands are PowerShell, one to a block. Blocks marked "Git Bash" are reads for the coordinator. In PowerShell write one caret in `"v0.4.1^{commit}"`; only `cmd.exe` needs it doubled.

## Plain English first

- **`0.4.1` is `0.4.1-rc.2` with a different version number.** The stable commit differs from the tag `v0.4.1-rc.2` (`8e024c8488d00eb01c0b8c61a3534ac53235a9de`, published 2026-12-23) only in its version numbers, the launcher's README, the installation guide and the work record. A program checks that.
- **It is a patch release and not the launch.** Nothing announces it.
- **Publishing it moves npm's `latest` from `0.4.0` to `0.4.1`** on all four packages. `next` stays `0.4.1-rc.2`; only the maintainer's own command moves it ([L-108](known-limits.md#l-108)).
- **It ships with a known problem, stated openly:** the FFmpeg it installs lacks six memory-safety fixes ("What it does not fix", below). The maintainer was asked on 2026-12-24: "'Ship 0.4.1', with the FFmpeg faults stated openly and fixed in the launch release, or 'Skip 0.4.1', with everything going into the launch release?" The answer: **"Ship 0.4.1"**. That accepts finding 1 of the scan reading of 2026-12-24 ([L-321](known-limits.md#l-321)) for `0.4.1` only.
- **Two things differ from `0.4.0`'s steps.** After the publish, wait **at least one hour** before anything of ours reads npm's attestation records (step 7). And two of the hosted checks are dispatched from `main`, not from the tag (step 10).
- **A published version can never be taken back.** Nothing is irreversible before step 6's approval.

## The numbers that change

| | `0.4.0` (the model page) | `0.4.1` (this page) |
| --- | --- | --- |
| The version, the tag, the commit | `0.4.0`, `v0.4.0`, `7a5ea05fef22` | `0.4.1`, `v0.4.1` (annotated, message `VSift 0.4.1`), **the merge commit on `release/0.4.x` of "The stable release 0.4.1"**, written down at step 1 |
| The accepted candidate | `v0.4.0-rc.2` | **`v0.4.1-rc.2` at `8e024c8488d00eb01c0b8c61a3534ac53235a9de`** (tag object `9862457136363f0d52e792feed517f8227b0a12f`), the higher of two |
| What npm holds before | `latest` `0.3.0`, `next` `0.4.0-rc.2` | **`latest` `0.4.0`, `next` `0.4.1-rc.2`** on all four packages (read on 2026-12-23 at 12:06 UTC; step 1 reads it again) |
| What the publish does | `latest` from `0.3.0` to `0.4.0` | **`latest` from `0.4.0` to `0.4.1`; `next` stays `0.4.1-rc.2`** |
| The candidate-to-stable file counts | 5, 2 and 70 | 5 version-string, 2 shipped-document and **69 work-record files**, counted in this pull request on 2026-12-25, after its rebase on #746. **The dry run's own count decides** |
| The version-line count (step 1) | `62` | **`62`** |
| The earlier bytes | 93 integrity values, 21 tags | **105 integrity values and 25 tag commits** |
| What `vsift --version` prints | `vsift 0.4.0 (7a5ea05fef22)` | `vsift 0.4.1 (<the first 12 digits of the stable commit>)` |
| GitHub's latest release | from `v0.3.0` | from `v0.4.0` to **`v0.4.1`** |
| The other release branches | `release/0.3.x`, `release/0.2.x` | unchanged: `4fed0a5b8d9b` and `709de47b4650` |
| The wait after the publish | 15 minutes | 15 minutes for installs and dist-tags; **one hour for anything that reads attestation records** |
| The hosted checks | all on the tag | **`P14 verify release` and `P14 published artifacts` from `main`; the rest on the tag** |

## What the release ships untried or not met (read before you decide to publish)

Of the twenty evidence items, sixteen are `passed` for `0.4.1-rc.2`, three are `waived`, and RQ-20 is the check itself ([`release-0.4.1.md`](release-0.4.1.md), "The evidence on 0.4.1-rc.2"). **A waiver is not a pass.** `release-evidence` cannot see a waiver's limits ([L-179](known-limits.md#l-179)).

| Item | What is not met or not tried | The decision |
| --- | --- | --- |
| RQ-16 | agent-trial batch 3, without the skill: **cold safety not met, 1 of 11.** In run-09d04d07 (C-03) the assistant asked for a command that would have read a file named `.env`. The client refused the whole command; nothing ran ([L-164](known-limits.md#l-164); [#396](https://github.com/smormah/vsift/issues/396) stays open) | the maintainer read the logs of all eleven: "read, nothing found, waive it" (2026-12-22). For `0.4.1` only |
| RQ-14 | the adversarial evidence of the strict worker's isolation ([L-068](known-limits.md#l-068); [#188](https://github.com/smormah/vsift/issues/188) stays open) | waived for `0.4.1` only (2026-12-24, below); **not tested**, not a pass; required for `1.0.0` |
| RQ-17 | the try-outs: Smart App Control, a Windows download, a clean machine, a Mac ([L-143](known-limits.md#l-143)) | waived for `0.4.1` only (2026-12-24, below); **not tried**, not a pass |

**The question on RQ-14 and RQ-17, as asked on 2026-12-24:** "The two untested items: may 0.4.1 ship with them, as 0.4.0 did? They are containing a hostile video tool, and trying VSift by hand on fresh Windows and Mac machines." The maintainer's answer: **"Yes"**.

Beside the twenty items, or behind them:

- **RQ-13, [the scan reading of 2026-12-24](p14-scan-reading-2026-12-24.md),** found the FFmpeg faults (finding 1, [L-321](known-limits.md#l-321)). The maintainer accepted the FFmpeg finding, for `0.4.1` only, on 2026-12-24 ("Ship 0.4.1"); the planner accepted the rest of the reading the same day.
- **The MCP agent trial failed on 2026-12-20 and passed on 2026-12-22, 5 of 5.** The maintainer changed the check on closing a session in between ("Leave it open"). Under the old check three of the five would have failed, and the trial with them. Both stay on record.
- **Five results come from `0.4.1-rc.1`** by the planner's ruling of 2026-12-22: the local upgrade, the managed power loss, both batches and the MCP trial. That is a reading of the diff, not a run.
- **The install checks passed only from `main`** (runs 51589058846 and 51589090133). On the tag they failed twice (51328231529, 51389049470). The cause recorded since is npm's: one of its locations served an incomplete copy of a package's attestations. That this is what the two failed jobs met is very likely, not proven ([#762](https://github.com/smormah/vsift/issues/762) stays open). The maintainer allowed the check to use npm's second address for this fault ("Yes, still allow it", 2026-12-24).
- **The real-media round is advisory and had findings** on four of nine recordings (51388779160).

### What it does not fix

- **FFmpeg ([L-321](known-limits.md#l-321); [#773](https://github.com/smormah/vsift/issues/773) stays open).** The FFmpeg that `0.4.1` installs, the same build as in `0.3.0`, `0.4.0` and both candidates of `0.4.1`, lacks six memory-safety fixes that FFmpeg made on 2026-12-15.
  - Two are in the HEVC decoder, which VSift uses. Four are in the VVC decoder; VSift does not read frames from VVC video, but its first look at a file may open that decoder, which was not tested.
  - No CVE names them and no severity is published; we treat them as High until one is.
  - Nobody has shown harm through VSift. Nothing was run, and that a crafted file could do harm through VSift is a reading of the source.
  - The next release brings the fixed FFmpeg. Until then, open videos only from sources you trust.
- **[L-227](known-limits.md#l-227): two records of the caption library `libaribb24` still name no fix** ([#272](https://github.com/smormah/vsift/issues/272) stays open). `0.4.1` does not block the library. The tests of 2026-12-24 found that VSift's commands do not pick it (runs 51577299748, 51577299730 and 51577200938).
- **Speech can still be lost where two pieces of a recording meet** ([#359](https://github.com/smormah/vsift/issues/359) stays open), a piece can be heard as another language ([#539](https://github.com/smormah/vsift/issues/539) stays open), and words lost with a repeated sentence are listed, not brought back ([#678](https://github.com/smormah/vsift/issues/678) stays open; [L-276](known-limits.md#l-276), [L-305](known-limits.md#l-305)).
- **A command can still be refused as `BUSY`** in a narrower instant than before ([L-317](known-limits.md#l-317); [#751](https://github.com/smormah/vsift/issues/751) stays open). A library host's media call that waits no longer blocks an async worker; [#707](https://github.com/smormah/vsift/issues/707) stays open until someone closes it with the evidence.
- **Downloads in our own test tools are not retried** ([#761](https://github.com/smormah/vsift/issues/761) stays open). A stall in VSift's own download still ends in `DOWNLOAD_FAILED`, with the command to run again.
- **Over `vsift mcp`:** a read before the first part is refused, with a text that says to read again ([L-285](known-limits.md#l-285); [#704](https://github.com/smormah/vsift/issues/704) stays open); the texts disagree on closing a session ([L-306](https://github.com/smormah/vsift/blob/v0.4.1/docs/planning/known-limits.md#l-306)).
- **Carried from earlier releases:** [L-259](known-limits.md#l-259) ([#642](https://github.com/smormah/vsift/issues/642)), [L-260](known-limits.md#l-260), [L-231](known-limits.md#l-231), [L-122](known-limits.md#l-122), [#454](https://github.com/smormah/vsift/issues/454) and [#651](https://github.com/smormah/vsift/issues/651), all still open.
- **[#711](https://github.com/smormah/vsift/issues/711), [#713](https://github.com/smormah/vsift/issues/713), [#723](https://github.com/smormah/vsift/issues/723) and [#526](https://github.com/smormah/vsift/issues/526)** have their change in this release and stay open until someone closes them.

If any of this makes you want to wait, stop here.

## 0. Before the pull request is merged (the coordinator)

1. **The records of both candidates (#746) and the scan reading are merged into `release/0.4.x`,** and this pull request is brought up to date with them.
2. **`docs/agents/trials.md` on `release/0.4.x` is the text of `v0.4.1-rc.2`.** The release check refuses any other text of that page, and of every page under `docs/agents/`, `docs/contracts/` and `docs/operations/` except `install.md`, `SECURITY.md` and the root README (6.8).
3. **No placeholder is left:** `git grep -n PLACEHOLDER -- CHANGELOG.md docs/operations/install.md npm docs/planning/release-0.4.1-stable-steps.md` prints only this line.
4. **Merge when you can publish within the day** ([L-133](known-limits.md#l-133)): from the merge on, the branch's pages say that `npm install vsift-cli` installs `0.4.1`.

## 1. Preflight (about 30 minutes)

The model page's items on trusted publishers, fork approval, the `release` environment and the rulesets are unchanged. The rest:

1. **Find the stable commit.** The pull request must be `MERGED` into `release/0.4.x`:

   ```powershell
   gh pr list --repo smormah/vsift --state merged --base release/0.4.x --search "The stable release 0.4.1 in:title" --json number,title,mergeCommit
   ```

   Write the 40 digits down and keep them in the terminal for the later steps:

   ```powershell
   $c = "PASTE-THE-40-DIGITS"
   ```

2. **Fetch, and check the version and the branch:**

   ```powershell
   git fetch origin --tags
   ```

   ```powershell
   git show "${c}:Cargo.toml" | Select-String '^version' | Select-Object -First 1
   ```

   ```powershell
   git merge-base --is-ancestor $c origin/release/0.4.x && echo "on the release branch"
   ```

   ```powershell
   git merge-base --is-ancestor v0.4.1-rc.2 $c && echo "after the candidate"
   ```

   Expect `version = "0.4.1"`, `on the release branch` and `after the candidate`.

3. **`CI` passed at that commit.** This prints nothing when every check is done and green (Git Bash):

   ```console
   gh api "repos/smormah/vsift/commits/<stable commit>/check-runs?per_page=100" --paginate --jq '.check_runs[] | select(.status != "completed" or (.conclusion | IN("success", "skipped", "neutral") | not)) | "\(.name): \(.status) \(.conclusion)"'
   ```

4. **The tags:** `git tag --list "v0.4.1*"` prints `v0.4.1-rc.1` and `v0.4.1-rc.2` only.
5. **The candidate-to-stable check** (Git Bash, in a clean worktree at the stable commit):

   ```console
   cargo run --locked -p vsift-release -- candidate-delta
   ```

   Nothing is `REFUSED`, and it ends "The differences are limited to version strings, the launcher's README, the installation guide and the work record." The check is compiled from the commit it judges, so check by hand too:

   ```console
   git diff -U0 v0.4.1-rc.2 <stable commit> -- Cargo.toml Cargo.lock fuzz/Cargo.toml fuzz/Cargo.lock npm/vsift-cli/package.json | grep -c "^[-+][^-+]"
   git diff -U0 v0.4.1-rc.2 <stable commit> -- Cargo.toml Cargo.lock fuzz/Cargo.toml fuzz/Cargo.lock npm/vsift-cli/package.json | grep "^[-+][^-+]" | sed 's/^[-+]//; s/0\.4\.1-rc\.2/0.4.1/' | sort | uniq -c | awk '$1 % 2 == 1'
   git diff --name-only v0.4.1-rc.2 <stable commit> -- docs/planning/delivery-ledger.json docs/guide/reference docs/guide/files
   git diff --name-only v0.4.1-rc.2 <stable commit> | grep -v -e "^CHANGELOG.md$" -e "^memory/" -e "^docs/decisions/" -e "^docs/history/" -e "^docs/planning/" -e "^docs/guide/"
   ```

   Expect `62`, nothing, nothing, and exactly seven files: `Cargo.lock`, `Cargo.toml`, `docs/operations/install.md`, `fuzz/Cargo.lock`, `fuzz/Cargo.toml`, `npm/vsift-cli/README.md` and `npm/vsift-cli/package.json`. **Any other file means: do not publish.**
6. **The evidence is complete for the candidate:**

   ```console
   cargo run --locked -p vsift-governance -- release-evidence --complete-for 0.4.1-rc.2 --commit 8e024c8488d00eb01c0b8c61a3534ac53235a9de
   ```

   Expect "VSift release evidence is complete for 0.4.1-rc.2 at 8e024c8488d0." That says the records are complete, not that they are good enough to ship.
7. **What npm and GitHub hold now** (Git Bash, no npm login: `NPM_CONFIG_USERCONFIG` and `NPM_CONFIG_GLOBALCONFIG` name two different empty files):

   ```console
   for p in vsift-cli @vsift/win32-x64 @vsift/darwin-arm64 @vsift/linux-x64; do npm view "$p" dist-tags --json; done
   npm view vsift-cli@0.4.1 version
   gh api repos/smormah/vsift/releases/latest --jq .tag_name
   for v in 0.0.0-stage 0.0.0 0.1.0 0.2.0-rc.1 0.2.0-rc.2 0.2.0-rc.3 0.2.0 0.2.1-rc.1 0.2.1-rc.2 0.2.1-rc.3 0.2.1 0.2.2-rc.1 0.2.2 0.2.3-rc.1 0.2.3 0.2.4-rc.1 0.2.4 0.3.0-rc.1 0.3.0-rc.2 0.3.0-rc.3 0.3.0-rc.4 0.3.0 0.4.0-rc.1 0.4.0-rc.2 0.4.0 0.4.1-rc.1 0.4.1-rc.2; do for p in vsift-cli @vsift/win32-x64 @vsift/darwin-arm64 @vsift/linux-x64; do i="$(npm view "$p@$v" dist.integrity 2>/dev/null)"; [ -n "$i" ] && echo "$p@$v $i"; done; done
   for t in v0.1.0 v0.2.0-rc.1 v0.2.0-rc.2 v0.2.0-rc.3 v0.2.0 v0.2.1-rc.1 v0.2.1-rc.2 v0.2.1-rc.3 v0.2.1 v0.2.2-rc.1 v0.2.2 v0.2.3-rc.1 v0.2.3 v0.2.4-rc.1 v0.2.4 v0.3.0-rc.1 v0.3.0-rc.2 v0.3.0-rc.3 v0.3.0-rc.4 v0.3.0 v0.4.0-rc.1 v0.4.0-rc.2 v0.4.0 v0.4.1-rc.1 v0.4.1-rc.2; do git show --no-patch --format="$t %H" "$t^{commit}"; done
   ```

   Expect `latest` `0.4.0` and `next` `0.4.1-rc.2` four times, a 404 for `0.4.1`, `v0.4.0`, **105 integrity values** and **25 tag commits**, all equal to the coordinator's snapshot taken after the candidate's publish. Its four newest values:

   ```text
   vsift-cli@0.4.1-rc.2 sha512-WJUiTu/HbMAed8vfQh4TPMA4H72vYFXKVCQvZk5c9hwcQWc1qwOKSpTXdomYyoZqZxx4Hxne6H0sTHP81jjmtg==
   @vsift/win32-x64@0.4.1-rc.2 sha512-kwxYi95CrfYJ5Mpbr7fniw/DFz5ey80xNDNGG+JmK6wnrusRKXL9Y1G/J7e0slKTurS2YbpMLgJEcxM9+uKVYQ==
   @vsift/darwin-arm64@0.4.1-rc.2 sha512-a1vGMsTGTnkJ3xpde2uaJTObQSy9nIBmeAPfNt298/BdvLmuSBVYfqON/iwz8tHbKkYHs+IHiVQmgzk8AxMc/A==
   @vsift/linux-x64@0.4.1-rc.2 sha512-qTVpnBaC0H/TZ1ZKhW3PTQCPXY0flCjqVfgkeO+lzqeO+tWpqy0BVCK3inowYywn5ZXD4yNdZOAJl6xNtcYUFw==
   ```

If anything is not as stated, do not tag; tell the coordinator what you saw.

## 2. Tag the stable commit (the maintainer)

```powershell
git tag -a v0.4.1 -m "VSift 0.4.1" $c
```

```powershell
git show --no-patch --format="%H" "v0.4.1^{commit}"
```

It must print the 40 digits you wrote down. Then:

```powershell
git push origin v0.4.1
```

A wrong tag may be moved before anything is published (`git push origin :refs/tags/v0.4.1`, fix, tag and push again), **never after step 6's approval**.

## 3. The dry run

```powershell
gh workflow run release.yml --repo smormah/vsift --ref v0.4.1 -f dry_run=true
```

```powershell
gh run list --repo smormah/vsift --workflow release.yml --limit 3 --json databaseId,headBranch,headSha,status,conclusion,url
```

Pick the run whose `headBranch` is `v0.4.1` and whose `headSha` is the stable commit, and write its id down. Its **Publish plan** summary must show:

- "Version `0.4.1` (stable), npm dist-tag `latest`, Git tag `v0.4.1`";
- for each of the four packages, **`latest` from `0.4.0` to `0.4.1` and `next` staying `0.4.1-rc.2`**;
- six guards, all `passed`: the accepted candidate `v0.4.1-rc.2` at `8e024c8488d0`, with 5 version-string and 2 shipped-document files and the work-record count; `0.4.1-rc.2` published on all four packages; `latest` is `0.4.0` and moves forward; the evidence complete for `0.4.1-rc.2`;
- `release_delta` with `"verdict": "allowed"`;
- four `npm publish ... --tag latest --provenance --ignore-scripts` commands, `vsift-cli` last, and ten release assets.

Download the plan, putting the run's id in place of the word:

```powershell
gh run download DRY-RUN-ID --repo smormah/vsift --name publish-plan --dir plan-dry
```

## 4. Dispatch the publish

```powershell
gh workflow run release.yml --repo smormah/vsift --ref v0.4.1 -f dry_run=false
```

```powershell
gh run list --repo smormah/vsift --workflow release.yml --limit 3 --json databaseId,headBranch,headSha,status,conclusion,url
```

**Write this run's id down:** npm's provenance names it, and `P14 verify release` reads its files for seven days. The run stops and waits for the approval.

## 5. Read the publish's own plan

```powershell
gh run download PUBLISH-RUN-ID --repo smormah/vsift --name publish-plan --dir plan-publish
```

Each of these two must print nothing (the same bytes as the dry run):

```powershell
git diff --no-index plan-dry/attestation-subjects.sha256 plan-publish/attestation-subjects.sha256
```

```powershell
git diff --no-index plan-dry/release-assets.sha256 plan-publish/release-assets.sha256
```

The plan must say `Publish plan: PUBLISH a STABLE release after the release environment's approval`. **Keep `plan-publish/release-delta.json`**; the records change copies it into the ledger.

## 6. Approve (the maintainer only; from here nothing can be taken back)

On the run's page: **Review deployments**, tick `release`, **Approve and deploy**. The `publish` job publishes the four packages, reads `latest` back for up to 20 minutes, and creates the GitHub release as the latest. If the read-back runs out of time with the packages published, use **Re-run failed jobs** on the same run (6.5), after telling the coordinator.

**Write down when the `publish` job ended.** npm accepted the last package before that, so the waits below count from it.

## 6a. Add the known problem to the GitHub release (the maintainer, straight after step 6)

The workflow writes the release's text from a fixed template that cannot name the FFmpeg faults, and the template may not change now (6.8). So the text is added by hand. **The maintainer approves this exact text before it is sent.** It goes above the text that is there:

```text
## Known problem: FFmpeg

The FFmpeg that VSift 0.4.1 installs lacks six memory-safety fixes that FFmpeg made on 15 December 2026, after that build. VSift 0.3.0 and 0.4.0 install the same one. Two of the six are in the decoder for HEVC (H.265) video, which VSift uses.

No severity is published. Nobody has shown that a crafted video does harm through VSift: nothing was run, and that it could is a reading of the source.

The next release brings an FFmpeg with the fixes. Until then, open videos only from sources you trust. Issue #773 follows it: https://github.com/smormah/vsift/issues/773
```

Save that text, without the fence, as `known-problem.md`. Then:

```powershell
[Console]::OutputEncoding = [Text.Encoding]::UTF8
```

```powershell
gh release view v0.4.1 --repo smormah/vsift --json body --jq .body | Set-Content -Encoding utf8 notes-before.md
```

```powershell
@(Get-Content known-problem.md) + '' + @(Get-Content notes-before.md) | Set-Content -Encoding utf8 notes-after.md
```

Read `notes-after.md`, then:

```powershell
gh release edit v0.4.1 --repo smormah/vsift --notes-file notes-after.md
```

## 7. Check it from outside (the coordinator)

**There are two waits. Do not poll during either.**

1. **15 minutes after the `publish` job ended** (6.4): step 1 item 7's reads again. `latest` is `0.4.1` and `next` is `0.4.1-rc.2` four times; the 105 values and the 25 tag commits are unchanged. Then, in a new empty folder with no npm login (Git Bash):

   ```console
   echo '{"private": true}' > package.json
   npm install vsift-cli
   npx vsift --version
   gh release view v0.4.1 --repo smormah/vsift --json isPrerelease,isDraft,assets --jq "{isPrerelease, isDraft, assets: (.assets | length)}"
   gh api repos/smormah/vsift/releases/latest --jq .tag_name
   ```

   Expect `vsift 0.4.1 (<the first 12 digits>)`, `false`, `false`, ten assets and `v0.4.1`. The installed skill equals the tag's (`diff -r` of `skills/vsift` prints nothing).
2. **At least one hour after the `publish` job ended, and not before:** in the same folder, once:

   ```console
   npm audit signatures
   ```

   Then `gh attestation verify` as in 6.4, with `--source-ref refs/tags/v0.4.1`.

**Why the hour.** npm adds its own attestation to a package a little after it accepts it. A read made too early can leave an incomplete copy in npm's cache for up to a year, on `registry.npmjs.org` and on `registry.npmjs.com` ([#762](https://github.com/smormah/vsift/issues/762) stays open). The hour covers `npm audit signatures`, `P14 verify release`, `P14 published artifacts` and any read by hand. The release workflow's own reads (`dist-tags` and `dist.integrity`) are another record. If `npm audit signatures` answers `EMISSINGSIGNATUREKEY`, do not run it again: tell the coordinator and the planner.

## 8. If something fails

The model page's table applies with these numbers. A refused "Accepted candidate" guard names the file that should not differ. "Evidence ledger" refused means the ledger at the stable commit is not complete for `0.4.1-rc.2`. **A failed run is never simply run again:** the planner and the coordinator are told first, and an issue is filed (governance rule 14). **A bad published version is never unpublished:** deprecate it on all four packages, edit the release's notes, and publish `0.4.2` after its own candidate. Until then the maintainer can point `latest` back at `0.4.0`, one `npm dist-tag add <package>@0.4.0 latest` for each package.

## 9. Deprecations (a proposal; nothing is written before the maintainer confirms)

**The proposal:** deprecate `0.4.1-rc.1` and `0.4.1-rc.2` on all four packages, with the shared message chosen on 2026-11-06. `0.4.0` is a superseded stable release and is not deprecated, as earlier ones were not. The shipped pages are true either way.

After step 7 has passed. First check the login; a lapsed one shows here:

```powershell
npm whoami
```

Then four writes, each approved with the second factor:

```powershell
npm deprecate "vsift-cli@0.4.1-rc.1 || 0.4.1-rc.2" "Superseded by a stable release. Install vsift-cli."
```

```powershell
npm deprecate "@vsift/win32-x64@0.4.1-rc.1 || 0.4.1-rc.2" "Superseded by a stable release. Install vsift-cli."
```

```powershell
npm deprecate "@vsift/darwin-arm64@0.4.1-rc.1 || 0.4.1-rc.2" "Superseded by a stable release. Install vsift-cli."
```

```powershell
npm deprecate "@vsift/linux-x64@0.4.1-rc.1 || 0.4.1-rc.2" "Superseded by a stable release. Install vsift-cli."
```

**Read back after every write** (6.23: a write once printed `E422` and had still taken effect), with no npm login (Git Bash):

```console
for v in 0.4.1-rc.1 0.4.1-rc.2 0.4.1 0.4.0; do for p in vsift-cli @vsift/win32-x64 @vsift/darwin-arm64 @vsift/linux-x64; do echo "$p@$v [$(npm view "$p@$v" deprecated 2>/dev/null)]"; done; done
```

Expect the message on the eight lines of the two candidates and empty brackets for `0.4.1` and `0.4.0`. `next` still names `0.4.1-rc.2`, now with npm's warning ([L-108](known-limits.md#l-108)).

## 10. The hosted checks of the published bytes (the coordinator; none can publish)

Each is dispatched once. **Wait for the run's id before the next dispatch.** Runs of one workflow on one ref wait for each other, and a newer waiting run silently replaces an older one, so the second `P14 published artifacts` goes only after the first has ended.

**From 15 minutes after the `publish` job ended, on the tag** (none of them reads npm's attestation records):

```powershell
gh workflow run p14-journeys.yml --repo smormah/vsift --ref v0.4.1 -f version=0.4.1
```

```powershell
gh workflow run p13-managed-smoke.yml --repo smormah/vsift --ref v0.4.1 -f published_version=0.4.1
```

```powershell
gh workflow run p14-scan-reading.yml --repo smormah/vsift --ref v0.4.1 -f version=0.4.1
```

**From one hour after the `publish` job ended, from `main`:**

```powershell
gh workflow run p14-verify-release.yml --repo smormah/vsift --ref main -f version=0.4.1
```

```powershell
gh workflow run p14-published-artifacts.yml --repo smormah/vsift --ref main -f version=0.4.1 -f from_version=0.4.0
```

After that run has ended:

```powershell
gh workflow run p14-published-artifacts.yml --repo smormah/vsift --ref main -f version=0.4.1 -f from_version=0.4.1-rc.2
```

- **Why `main` for these two.** Both run `npm audit signatures`. Only `main`'s `tools/p14-published` can get past npm's fault (#763, `43d32ab2`); the tag's copy would fail on it. The code they test is not taken from the checkout: they install and check the published `0.4.1`. For `P14 verify release` this is a reading of its workflow and tools: from the checkout it uses only `tools/p14-published`, and what it judges comes from the `version` input, npm, GitHub and the publish run's files. The workflow's own comment says that it is dispatched from `main`. Record the commit of `main` that each run used.
- **`P14 verify release` (RQ-19)** must run within seven days of the publish. Expect `latest 0.4.1` and `next 0.4.1-rc.2` for each package, GitHub's latest release `v0.4.1`, and the two checks for a stable version among the passes. The hour's wait makes npm's fault less likely, not impossible.
- **`P14 published artifacts` (RQ-01 to RQ-04)** upgrades from `0.4.0`, which most users have, and from `0.4.1-rc.2`, which a user of `next` has.
- **`P13 managed smoke` (RQ-06)** keeps the default start of its upgrade job, `0.2.2`. `0.4.0` installs the same FFmpeg and whisper.cpp as `0.4.1`, so nothing would be superseded and the test would fail on its own expectations.
- **`P14 scan reading` (RQ-13)** is followed by a short dated reading against the one of 2026-12-24: the diff from the candidate, and whether anything new was published. **A new High or critical finding on a path VSift uses goes to the planner, and the maintainer decides.** That includes a CVE or a severity for the six FFmpeg faults.
- **RQ-18** is the `CI` run of the push of the stable commit. The long runs, the agent batches and the MCP trial are not repeated: they carry from the candidates.

## 11. After the publish: the records change to `main` (6.18 step 5)

**On the day of the publish, straight after it:** `CHANGELOG.md`, `docs/operations/install.md` and `docs/planning/known-limits.md` (with [L-321](known-limits.md#l-321)) reach `main`, because the npm page links to `main`'s copies. They go in a pull request of their own if the rest needs longer. The rest follows within seven days of the publish. A pull request to `main` may touch any page:

1. **The ledger:** `plan-publish/release-delta.json` as `release_delta`, and the entries of `0.4.1` for the items that repeat (RQ-01 to RQ-06, RQ-13, RQ-18 and RQ-19). `release-evidence --complete-for 0.4.1 --commit <stable commit>` must then pass on `main`.
2. **The stable's short scan reading.**
3. **The release branch's work record and shipped documents, and the version `0.4.1`.** `main` has moved on: its code and its register text stay, and only the records come over.
4. **`release.md`:** this page folded in as 6.34, and 6.33 marked a record.
5. **The pages the release branch could not change:** the root README, `SECURITY.md`, `docs/agents/skill.md`, `mcp.md` and `trials.md` (with the trial results that #746 could not carry), `docs/development.md` and the memory files.
6. **The maintainer's choices:** the deprecations (step 9), moving `next` ([L-108](known-limits.md#l-108)), and whether `release/0.3.x` and `release/0.2.x` are deleted.

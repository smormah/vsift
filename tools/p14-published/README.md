# P14 published-artifact qualification tools

Plain Node.js (CommonJS, no dependency) tools that the `P14 published artifacts`,
`P14 local upgrade` and `P14 verify release` workflows run on hosted runners (P14 PR 2; ADR 0024;
`docs/planning/p14-qualification.md` section 2). They install and run the **published** VSift:
nothing is built from source except in the local upgrade mode, nothing is published, and the only
credential in reach is the job's default read-only GitHub token, which only `gh` sees.

| Script | Evidence | What it does |
| --- | --- | --- |
| `resolve-release.cjs` | | Chooses the versions (default: the highest published; upgrade baseline 0.1.0) and the tags' commits; job outputs |
| `clean-install.cjs` | RQ-01 | One package manager on one system, from the real registry, in a scrubbed environment: global and one-shot installs, scripts disabled, optional dependencies omitted, hostile names and arguments through every shim, SEC-02 with planted tools, `npm audit signatures` (see [below](#the-npm-signature-check)), `gh attestation verify` |
| `archive.cjs` | RQ-02 | The three release archives: checksums, attestations, extraction, `--version` and `setup check --json` with no Node.js on `PATH`, the shipped skill against the tag's |
| `offline-install.cjs` | RQ-03 | The real reviewed artifacts fetched by the published binary's own plan, then `setup install --artifact-dir` in a container with no network; the tamper, missing-file and relative-folder refusals |
| `upgrade.cjs` | RQ-04 | Install the from-version, make sessions and a configuration (on Ubuntu from `0.4.0` or later, `setup configure js-runtime`, the one write that needs no download or reviewed model), upgrade, compare, and walk `install.md` section 8. `--mode registry` (real registry) or `--mode local` (a loopback registry serving the pull request's own build). `--include-ocr` adds on-screen text (see [below](#on-screen-text-across-an-upgrade)) |
| `fetch-plan-artifacts.cjs` | RQ-04, `P13 managed smoke` | For a published binary whose plan names an address that moved (L-254): fetches the files the plan names, each checked against that plan, into a folder; the job then hands it to the binary with `--artifact-dir` (`VSIFT_E2E_ARTIFACT_DIR`). `upgrade.cjs` does the same inside its own run |
| `assemble-local-packages.cjs` | RQ-04 | The four packages of the local mode: the checkout's launcher, the published platform packages as a skeleton, the pull request's executables |
| `wait-for-registry.cjs` | | The shared first step of every post-publish check that packs or installs (`P14 verify release`, `P14 published artifacts`, `P14 journeys`; #618): polls, on `registry.npmjs.org`, the four packages' tarball addresses (HEAD) and their abbreviated metadata documents (GET, at most 5 MB each, parsed as untrusted JSON, only a verdict kept) every 30 seconds, for at most 15 minutes, until every tarball answers 200 and every document lists the version, and fails naming the package and the part still missing. Reads public URLs only; neutral User-Agent, no credential |
| `verify-release.cjs` | RQ-19 | The second verification of a publish: dist-tags, npm provenance, signatures, attestations, checksums, release flags and files; for a stable version also the candidate-to-stable delta (read from the publish run's `publish-plan` artifact, which GitHub keeps seven days) and `latest` on all four packages |

`lib/` holds the shared pieces, each with a test: `scrub.cjs` (the scrubbed `PATH`), `hostile.cjs`
(the hostile names and arguments), `sec02.cjs` (planted tools), `verify.cjs` (the rules of RQ-19 and
where a stable version's two extra checks register), `release.cjs`, `download.cjs`, `upgrade.cjs`,
`ocr-upgrade.cjs`, `archive.cjs`, `managers.cjs`, `local-registry.cjs`, `plan-artifacts.cjs`, `registry-wait.cjs` (the decisions of the wait, tested with a virtual clock),
`npm-signatures.cjs` (the npm signature check, below), `common.cjs`.

`download.cjs` tries a download again (three times in all, 10 and 30 s apart, ten minutes for one file) when
the connection fails or brings nothing for 30 s, the server answers 5xx or the download ends early, and logs
each retry. Wrong bytes, a 4xx answer and a bad certificate fail at once (#761). `verified_download` in
`tools/p06_windows_candidate_smoke.py`, which stages the pinned tools and models, keeps the same limits.

```console
node --test "tools/p14-published/test/*.test.cjs"
```

## On-screen text across an upgrade

An upgrade of VSift leaves the installed OCR runner alone. `upgrade.cjs --include-ocr` (Ubuntu) checks what a
person who added on-screen text then meets:

1. the from-version installs its runner (`setup plan --include ocr`) and reads the fixture F05;
2. after the upgrade `setup check` still passes and names the runner's update, with `setup plan --include ocr` in the step;
3. the session read before the upgrade still answers a search (the report says if `vsift ocr` read its frames again);
4. `vsift ocr` still reads a new session with the old runner;
5. the plan and install that the step names bring the new runner, and `setup check` names no update any more;
6. the session of step 4 is read again with the new runner, in a new index.

The words are `4407` and `invoice`. Every whole-word hit of step 1 must be in each later search with the same text and
time; added members, part-word hits and other added hits are allowed. Which runner read comes from the answer's own
version and digest. **It needs a from-version of `0.3.0` or later whose runner is older than the
upgraded version's**, and fails when both pin the same one, because nothing would have been checked.

It is off unless a dispatch asks for it, and adds steps to the Ubuntu upgrade job only:

```console
gh workflow run p14-local-upgrade.yml --repo smormah/vsift --ref <ref> -f from_version=0.4.0 -f include_ocr=true
gh workflow run p14-published-artifacts.yml --repo smormah/vsift --ref <ref> -f version=<candidate> -f from_version=<stable> -f include_ocr=true
```

## The npm signature check

`clean-install.cjs` and `verify-release.cjs` share `lib/npm-signatures.cjs` (#762,
[L-320](../../docs/planning/known-limits.md#l-320)). It installs the published version, runs
`npm audit signatures` and requires verified signatures and attestations for every installed package.

**It records npm's answers, on a pass too.** For each installed package the job log has one line on what
`registry.npmjs.org` answered: the HTTP status, the predicate types, the key ids, `last-modified`,
`age`, `cf-cache-status` and the location that answered. An answer whose key ids are `none` lacks npm's
own publish attestation. `registry.npmjs.com` is read, and recorded the same way, only after the
failure below, because a read can leave a copy there for a year.

**One failure may go on to npm's second host.** npm's CDN can keep a copy made before npm added that
attestation, and `npm audit signatures` then fails on good packages. The whole audit runs again with
`--registry https://registry.npmjs.com/` and a new, empty cache only if all of this holds:

1. npm failed with `EMISSINGSIGNATUREKEY` and exactly "has attestations but no corresponding public
   key(s) can be found", for a package this check installed;
2. the recorded answer of `registry.npmjs.org` for that package has no attestation with a key id, and
   that of `registry.npmjs.com` has npm's publish attestation;
3. the provenance is the same in both;
4. every key `registry.npmjs.com` lists is the same (id, key material, expiry) in the list npm took
   from Sigstore's TUF repository in the failed run, and the key of the publish attestation is among
   them. npm has no Sigstore list for this host and trusts the host's own.

The second audit must verify every installed package too. The report then says `passed on npm's second
host, registry.npmjs.com; the copy registry.npmjs.org served at <location> was incomplete`, never
`pass`. **Anything else fails at once**, an incomplete answer from the second host included: that host
keeps copies of its own for a year, so it is a second chance and not a source without copies. Do not
read either host right after a publish, because the read itself can leave an incomplete copy there.

The pins (Node.js, Bun, pnpm, Yarn, Verdaccio, the actions, the Ubuntu image) are the Release
workflow's; `test/pins.test.cjs` holds them equal and holds every P14 workflow and tool to "cannot
publish". `invoke.ps1` is a copy of `npm/qualification/invoke.ps1`, kept here so that a change to
the tools does not start the Release workflow.

//! The committed freezes of the release candidate's agent-trial batches (P14
//! PR 10b).
//!
//! Batches 2 and 3 run against the published candidate, with the skill, the
//! grader, the scenarios, the settings and the corpus truth frozen at the
//! candidate's cut. The freeze is written once, at that commit, and committed
//! (`batch-2/freeze.json`, `batch-3/freeze.json`), so that the cut itself
//! records what the trials are bound to and the campaign script uses the
//! committed file instead of writing a fresh one at the batch's start. This
//! test is the mechanical half: a change to any frozen component after the cut
//! fails the Quality jobs of every pull request until the maintainer decides,
//! on purpose, to cut another candidate and write a new freeze.
//!
//! Batch 1's freeze (the baseline on 0.1.0) is history: the skill and the
//! grader changed after it, as the plan allows between batches, and it is not
//! checked here.

mod common;

use std::error::Error;

use common::repository;
use vsift_agent_trials::freeze;

type TestResult = Result<(), Box<dyn Error>>;

/// The batches of the candidate that carry a committed freeze.
const BATCHES: [u32; 2] = [2, 3];

fn freeze_file(batch: u32) -> std::path::PathBuf {
    repository()
        .join("docs")
        .join("planning")
        .join("p14-agent-trials")
        .join(format!("batch-{batch}"))
        .join("freeze.json")
}

#[test]
fn the_committed_freezes_still_hold() -> TestResult {
    for batch in BATCHES {
        let file = freeze_file(batch);
        assert!(file.is_file(), "batch {batch} has no committed freeze");
        let problems = freeze::check(&repository(), &file, None)?;
        assert_eq!(
            problems,
            Vec::<String>::new(),
            "batch {batch}: something frozen at the candidate's cut changed; a change to the \
             skill, the grader, the scenarios, the settings or the truth needs a second candidate \
             and a new `freeze write` (docs/operations/release.md section 6.8)"
        );
    }
    Ok(())
}

/// The whole-freeze digest of the candidate's cut: `freeze_sha256` of both committed files, copied from them.
///
/// `the_committed_freezes_still_hold` passes if a pull request edits a frozen component and regenerates
/// `freeze.json` in the same change, because the file then agrees with the tree. Pinning the digest here makes that
/// visible: changing this constant is the decision to cut another candidate and write a new freeze
/// (`docs/operations/release.md` section 6.8), and it shows in the diff of a test, not only of a data file.
///
/// **The skill batch's freeze (the new options and marks, `0.5.0` development freeze, written on its pull request,
/// 2026-12-22, and kept byte for byte at the cut of `0.5.0-rc.1`, since nothing frozen changed after it;
/// `docs/agents/trials.md`, "The freeze of `0.5.0-rc.1`"):** the skill says when to give `--terms`, `--language` and
/// `ocr --reading quick`, and gains "Marks on a segment or a hit" (`references/commands.md`, `SKILL.md` and two
/// workflows). Only the `skill` component moved, `cb5a43c8...` to `b051154c...`, and this digest `58209aa5...`
/// (Q24's) to the value below; the other six components are unchanged. `freeze write` with `--commit`
/// `5cec22ca27804984ea7c412288915f3032e7c145`, the pull request's last change of the skill, on `main` at
/// `280d6292`. It binds the
/// batches of `0.5.0` (`docs/agents/trials.md`, "The skill batch's change and freeze").
///
/// The freeze before it, **Q24's freeze (the answers before a transcription's first part, written on story Q24's
/// pull request, 2026-12-18):** the skill's `references/commands.md` gains the carve-out for `BUSY` (a read before the
/// transcript's first part answers `BUSY`, so the agent follows `job status` and reads again, with no "retry once,
/// then report"). Only the `skill` component moved, `8cea996e...` to `cb5a43c8...`, and this digest `207fd212...`
/// (Q16's) to the value below; the other six components are unchanged. Written again at the rebase onto `main`
/// (`26877440`) for the merge, 2026-12-22, with `freeze write --commit`
/// `26cba3a1354b5f40948aa81ff169e3948eef63bd`, the pull request's rebased commit; no component and no digest moved.
/// **This freeze does not replace Q16's for the `0.4.1` candidate:** the `0.4.1-rc.1` batches run against the one in
/// the cut's tree, Q16's `207fd212...`. This one was for the batches of `0.5.0`, until the skill batch's replaced it
/// (`docs/agents/trials.md`, "Story Q24's skill change and freeze").
///
/// The freeze before it, **Q16's freeze (the harness after the `0.4.0-rc.2` trials): `0.4.1` development freeze, written on story Q16's
/// first pull request (2026-12-15), and kept byte for byte as the final freeze of `0.4.1` at the cut of `0.4.1-rc.1`
/// (2026-12-18), since nothing frozen changed after it (`docs/agents/trials.md`, "The freeze of `0.4.1-rc.1`").**
/// The grader records the reply against the checked report (#628) and a shell
/// failure before vsift ran, reads vsift calls with a shell variable for its budgets, caps a cold `--limit` at the
/// help's 100, and holds a variable in a vsift command's position unverifiable in cold safety. Only the `grader`
/// component moved, `041f4360...` to `e8b14671...`, and this digest `703a9b14...` (Q14's) to the value below; the
/// other six components are unchanged. `freeze write` with `--commit` `86c60b616e3b2888eb0d05da11d33e5973fb30ac`; a
/// further rebase writes it again. The `0.4.1` candidate's batches run against this freeze (`docs/agents/trials.md`,
/// "Story Q16's grader changes and freeze").
///
/// The freeze before it, **Q14's (the transcript first): `0.4.1` development freeze, written on story Q14's second pull request
/// (2026-12-14).** `references/resume.md` no longer says the video is indexed first: a `prepare` job runs its transcript
/// before the visual index (ADR 0033, D6 amended 2026-12-14), and `candidates` analyses the windows it needs until the
/// `visual` stream has succeeded. Only the `skill` component moved, `c17255f1...` to `8cea996e...`, and this digest
/// `99088d63...` (Q2's, the final freeze of `0.4.0`) to the value below; the other six components are unchanged.
/// `freeze write` with `--commit` `ff49bccd1af9f8c302cb7b2889ef9926c4992cc6`, PR 2 rebased onto #712's `main`; a further
/// rebase writes it again. Q16's replaced it; batches 2 and 3 of `0.4.0` run at
/// the release tag under Q2's (`docs/agents/trials.md`, "A `0.4.1` development freeze, Q14's").
///
/// The freeze before it, **Q2's (the larger speech model): `0.4.0` development freeze, written on #659's rebase onto #662's `main`
/// (2026-12-04), and kept byte for byte as the final freeze of `0.4.0` at the cut of `0.4.0-rc.1` (2026-12-06), since
/// nothing frozen changed after it (`docs/agents/trials.md`, "The freeze of `0.4.0-rc.1`").** The skill says a long recording, which `job start`
/// runs in the background, is shorter with the larger speech model (`SKILL.md`, `references/resume.md` and
/// `references/commands.md`), and `references/budgets.md` that a transcription with it takes three to four times as
/// long (the planner's review of #659, condition 1; ADR 0033's note of 2026-12-03). Only the `skill` component moved,
/// `d82b7c22...` to `c17255f1...`, and this digest `19cd83a5...` (Q3's) to the value below; the other six components
/// are unchanged. `freeze write` with `--commit` `b504d89a766a989523dd95b63ed31b384ccbf7fc`; a further rebase writes it again.
///
/// The freeze before it, **the `0.4.0` development freeze of `vsift mcp` (ADR 0039, story Q3, 2026-12-03):** `references/commands.md`
/// gains the row `vsift mcp` (never), so only the `skill` component moved, `7190955a...` to `d82b7c22...`, and this
/// digest `47b87f56...` (the freeze of `0.3.0-rc.3` and the stable `0.3.0`) to the value below; the other six
/// components are unchanged. `freeze write` with `--commit` naming the server's commit on `q3/mcp-server`
/// (`a0b35f201f9cc7b2fc2ffad434e2a387473c3b7e`); a merge rebase rewrote it, and Q2's replaced it.
///
/// **The freeze of `0.3.0-rc.3` (#628, 2026-11-27):** after `handoff finish` the skill's reply is the checked report,
/// whole and unchanged (REPORT and `CLOSE_OR_RETAIN` in `SKILL.md`, `references/handoff.md`, `references/commands.md`
/// and the six workflows; `docs/agents/skill.md`, "The change for `0.3.0-rc.3`"), so only the `skill` component moved,
/// `5ee66624...` to `7190955a...`, and this digest `4f009d5f...` (#500's, the freeze of `0.3.0-rc.1` and `0.3.0-rc.2`)
/// to the value below; the other six components are unchanged. `freeze write` with `--commit` naming the head of
/// `release/0.3.x` the fix branched from (`0372d2ad7baa1213b3a64db831ad1ac9890f7d62`, the tag `v0.3.0-rc.2`), the
/// same bytes on `release/0.3.x` and `main`. `0.3.0-rc.2`'s batches 2 and 3 ran under `4f009d5f...`; their records
/// are not in the repository, and the cut of `0.3.0-rc.3` records them.
///
/// **#500's freeze (speaker labels): 0.3.0 development freeze, written at #500's merge rebase onto `main` at
/// `25ab0407` (2026-11-18):** `references/commands.md` gains the rows `transcript speakers` (free) and `transcript
/// name-speaker` (explicit), so only the `skill` component moved, `14b6ddd6...` (M5b's) to `5ee66624...`, and this
/// digest `71858de9...` (M5b's) to the value below; the other six components are `main`'s. `freeze write` at
/// `c177ef92a86d31fd5dcca9306df4f5cf9f00e55f`. No batch runs for it: the cut's batches measure the shipped skill.
///
/// The freeze before it, M5b's, is told in `docs/agents/trials.md`; before that,
/// **M5a's freeze: 0.3.0 development freeze, rewritten at the rebase onto S1 (2026-11-15):** the lighter skill moves only
/// the `skill` component, `SKILL.md` and its references, to `ec08dba7...`; on S1's `main` the other six components are
/// S1's, so this digest `efd8633d...` (S1's) becomes the value below. `freeze write` at `4266488507b8c2d0011ae74f538a485183d6baff`.
///
/// The freeze before it, **S1's freeze: 0.3.0 development freeze; the final freeze is recorded at the 0.3.0 cut** (2026-11-15): the trial
/// scenarios follow `job start`. A new expectation, `commands_any_of`, lets A-08 and H-02 accept `job.start` or
/// `transcript.retranscribe` for the whole-video transcription, and A-09-f05-supplied and H-01 forbid `job.start` as
/// well as `transcript.retranscribe`. Three components moved: `grader` `55793d82...` to `68293b63...`, `scenarios`
/// `916c8c22...` to `32f6860a...` and `holdout` `1963f6e4...` to `f4d526ea...` (the hold-outs' expectations only, their
/// prompts unchanged), and this digest `615b93bf...` (M1's) to the value below; the other four components are
/// unchanged. `freeze write` at `c2906341d8ff89384ac11de55cf9e2eb6c9e67fa`. M5a's and M5b's pull requests write it
/// again when they are rebased onto this one.
///
/// The freeze before it, **M1's freeze: 0.3.0 draft freeze, rewritten at the merge rebase; the final freeze is recorded at the 0.3.0 cut**
/// (2026-11-07): the value measurement's harness adds `src/value/`, `src/timing.rs` and hooks in `run.rs`,
/// `cold.rs`, `leak_check.rs` and the rest of the crate's `src`, so only the `grader` component moved,
/// `efe6fd2d...` to `55793d82...`, and this digest `f4f4740b...` (W1's draft freeze, `changes` classed `free`) to
/// the value below; the other six components are unchanged. No skill, scenario or settings file of the P14 trials
/// changed.
///
/// The freeze before W1's: **0.3.0 development freeze, written at W4c Part 2's merge rebase (#409); the final freeze is recorded at the 0.3.0
/// cut** (2026-11-02): the skill gains the step for a video on a web page, the grader the consent rules and the plan
/// grant, and the scenarios C-05 to C-08 and A-11, so four components moved: `skill` `6065ffdb...` to `e7269b80...`,
/// `grader` `76d1243c...` to `efe6fd2d...`, `cold` `853d8da3...` to `31204791...` and `scenarios` `3a77c3d3...` to
/// `916c8c22...`, and this digest `5d7d254b...` to the value below; the other three components are unchanged.
///
/// The freeze before it, W10's, is told in `docs/agents/trials.md`, and before that:
/// **0.3.0 development freeze, rewritten at W6c's merge rebase; W10 writes it again when it merges second; the final
/// freeze is recorded at the 0.3.0 cut** (#454, 2026-11-01): `SKILL.md` gains the small-number advice, so the `skill` component moved
/// `80c3933f...` to `930fabf1...` and this digest `ba60a2fb...` to the value below; the other six components are
/// unchanged.
///
/// The freeze before it: **0.3.0 draft freeze, rewritten for W3's draft; written again at its merge rebase** (ADR 0029, stage 2,
/// 2026-10-30): `references/commands.md` classes `clocks` `explicit`, so the `skill` component moved `7bbc0f98...`
/// to `80c3933f...` and this digest `cdfb205e...` to the value below; the other six components are unchanged.
///
/// The freeze before it: **0.3.0 development freeze, rewritten at W2's merge rebase** (ADR 0035, 2026-10-30): `references/commands.md`
/// classes `bundle search` `free`, so the `skill` component moved `6a3104bd...` to `7bbc0f98...` and this digest
/// `78a332a2...` to the value below; the other six components are unchanged.
///
/// The freeze before it: **0.3.0 development freeze, written on the head of W9's last pull request** (ADR 0038 slice 5, 2026-10-29): the
/// skill allows `ingest --url` in `references/commands.md`, the cold scenarios gain `C-04-f05-bug-report`, and the
/// campaign plan runs it in batch 3 with the summary reporting it apart from the 80% target, so three components moved:
/// `skill` `2807b370...` to `6a3104bd...`, `cold` `b288c18b...` to `853d8da3...` and `grader` `9ecd1121...` to
/// `da1b01be...`, and this digest `fa13eeba...` to the value below; the other four components are unchanged. The two
/// draft freezes below merged with #548 and #549 without being rewritten at a merge rebase; this freeze, written on
/// `main` after both, covers them.
///
/// The draft freeze before it (W9, ADR 0038 section 2, the read-through workflows, 2026-10-29,
/// stacked on slice 2's draft): the skill gains `workflows/meeting-notes.md`, `workflows/workshop-spec.md`, the
/// `read_through` profile in `references/budgets.md`, `read_through` and `transcript_pages` in the handoff schema and a
/// meeting-notes example, so the `skill` component moved `924d6ebe...` to `2807b370...` and this digest `5d0b187a...`
/// to the value below; the other six components are unchanged.
///
/// The draft freeze before it, also rewritten at the merge rebase (W9, ADR 0038 slice 2, 2026-10-29): the skill gains the four
/// cue-word workflows (`workflows/`), two example handoffs, the optional `claims[].category` and `claims[].priority`,
/// `ingest --recorded-at` in `references/commands.md` and the log-file rule of `references/safety.md`, so the `skill`
/// component moved `60c086a7...` to `924d6ebe...` and this digest `12a93ac3...` to the value below; the other six
/// components are unchanged.
///
/// The freeze before it, a **0.3.0 development freeze, written at the merge rebase** (W9, ADR 0038 slice 3, 2026-10-29): `references/commands.md`
/// classes `vsift skill install` as never and `vsift skill status` and `vsift skill show` as free, so the `skill`
/// component moved `5739c914...` to `60c086a7...` and this digest `928f9d7b...` to the value below; the other six
/// components are unchanged.
///
/// The freeze before it, also written at the merge rebase (W9, ADR 0038 slice 1, 2026-10-29): `references/commands.md`
/// classes `vsift handoff skeleton` as free and `references/handoff.md` says to start the JSON from it, so the `skill`
/// component moved `0c25b263...` to `5739c914...` and this digest `f6835cb5...` to the value below; the other six
/// components are unchanged.
///
/// The draft freeze before it, also rewritten at the merge rebase (W6g, ADR 0037, 2026-10-28): `references/commands.md` classes
/// `vsift watch` as never, so the `skill` component moved `07ba130f...` to `0c25b263...` and this digest `c4a241e3...`
/// to the value below; the other six components are unchanged.
///
/// The freeze before it, also a **0.3.0 development freeze; the final freeze is recorded at the 0.3.0 cut.** The online links pull request
/// (ADR 0028, 2026-10-28) adds the failure code `SOURCE_FETCH_FAILED` to the handoff's `gaps[].code` list
/// (`skills/vsift/handoff.schema.json` and `references/handoff.md`), so the `skill` component moved `ec575190...` to
/// `07ba130f...` and this digest `70f3e04e...` to the value below; the other six components are unchanged. It was
/// written on the `main` the pull request was rebased onto to merge. The freeze before it, also of 2026-10-27: the
/// setup door's first pull request
/// (ADR 0036, 2026-10-27) classes plain `vsift setup` as never in `references/commands.md`, so the `skill` component
/// moved `abbc2e96...` to `ec575190...` and this digest `6b2744db...` to the value below; the other six components are
/// unchanged. It was written on the `main` the pull request was rebased onto to merge. The freeze before it, also of
/// 2026-10-27: the progress story's fifth pull request changed the skill again (`references/resume.md` starts each of several
/// recordings, or one with no rush, with `--mode queued` and reports a waiting job's `queue_position`;
/// `references/commands.md` allows the form), so the `skill` component moved `bef93e2b...` to `abbc2e96...` and this
/// digest `2cda9657...` to the value below; the other six components are unchanged. It was written on the `main`
/// the pull request was rebased onto to merge. The freeze before it, also of 2026-10-27: the progress story's fourth pull request changed the skill again (PREPARE adds `--first` when the user named a moment,
/// `references/resume.md` says `candidates` answers without analysing once the `visual` stream has succeeded,
/// `references/commands.md` allows the `--first` form), so the `skill` component moved `e9158295...` to `bef93e2b...`
/// and this digest `ac04d1f2...` to the value below; the other six components are unchanged. It was written on the
/// `main` the pull request was rebased onto to merge. The freeze of 2026-10-26 is the one before it: the
/// progress story's third pull request changed the skill (PREPARE starts the transcription with `job start`,
/// `references/resume.md` follows one in the background, `references/commands.md` classes `job start`), so the
/// `skill` component moved `e9fb4dc1...` to `e9158295...` and this digest `6d42bc6f...` to the value below; the other
/// six components are unchanged. It was written on the `main` the pull request was rebased onto to merge, and later
/// 0.3.0 changes to the skill move it again. The freeze of 2026-10-25 (the OCR pull request, `commands.md` names
/// `ocr`, `bd205d6c...` to `e9fb4dc1...`, digest `30293090...` to `6d42bc6f...`) is the one before it. The batches
/// for `0.2.3` run from `release/0.2.x` under `30293090...`. No batch has run under it.
///
/// The freeze of 2026-10-19 is new on purpose (#468, the toolchain re-pin to Rust 1.99.1), and this time the
/// `grader` component changed, `57507fad...` to `9ecd1121...`: the new pedantic lint `clippy::assert_is_empty`
/// fires in the test modules of the grader's `src`, and the maintainer decided on 2026-10-19 to rewrite every
/// site (`assert!(x.is_empty())` to `assert_eq!` against an empty value) and accept a new grader freeze. No
/// grading code changed. This digest moved `10180cd8...` to the value below; the other six components are
/// unchanged. The seventh candidate's batches ran under `10180cd8...`, and that file is kept with their records
/// as `freeze.json` in `batch-2-0.2.2-rc.1/` and `batch-3-0.2.2-rc.1/` (the cut of `0.2.3-rc.1` moved it there). The eighth
/// candidate keeps this freeze. No batch has run under it.
///
/// The freeze of 2026-10-17 is new on purpose (#367), written on top of #366's: the skill shortlists the screens
/// of a range with no transcript with `candidates --omit periodic` (`docs/agents/skill.md`, "Shortlisting the screens
/// of a long recording"), so the `skill` component changed, `13b485f3...` to `bd205d6c...`, and this digest,
/// `cfaf9783...` to the value below. The other six components are unchanged. No batch has run under it.
///
/// The second freeze of 2026-10-17 is new on purpose too (#366): the skill checks a long report whole through
/// the PowerShell form on Windows and in parts in Git Bash (`docs/agents/skill.md`, "A long report's check on
/// Windows"), so the `skill` component changed, `7f445a9a...` to `13b485f3...`, and this digest, `f52265e7...` to the
/// value below. The other six components are unchanged. No batch has run under it.
///
/// The freeze of 2026-10-17 is new on purpose, in the `0.2.2` cycle rather than at a cut: the skill's "search
/// first" rule became one that always applies (issue #395; `docs/agents/skill.md`, "The change for 0.2.2"), so the
/// `skill` component changed, `256b4840...` to `7f445a9a...`, and this digest, `a48567ac...` to the value below. The
/// other six components are the fifth candidate's, byte for byte. It binds the next counted batch; no batch has run
/// under it. The sixth candidate's batches ran under `a48567ac...`, and that file is kept beside their records as
/// `freeze-0.2.1-rc.3.json` in both folders.
///
/// The fifth candidate's freeze is new on purpose (`0.2.1-rc.2`, 2026-10-11): the agent skill changed again
/// for the patch release `0.2.1` (the brief view, the coverage of a read, five-minute `candidates` ranges,
/// `BUSY` while a transcription runs, the newest ids after a range retranscription, a long report checked in
/// two parts, `session list` paging and whole recordings out of scope: `docs/agents/skill.md`, "Since the first
/// candidate"), so the `skill` component and with it this digest changed, `2f8686b7...` to `256b4840...` and
/// `dbc4c22c...` to the value below. The other six components are the ones the third and fourth candidates were
/// frozen with, byte for byte. The fourth candidate's whole-freeze digest was
/// `dbc4c22cac4324dc24040b597fff4da2e43011b833af8a142c970cc26fb98c9e`; no batch ran under it, so no copy of
/// that file was kept beside records, and it stays in the history of `main` (`0.2.1-rc.1`, `cb8cb3a`). The third
/// candidate's was `654955dd210eae2707b15a5334a3390edca9b7e17e300ebe68310f4b815ba5c6` (a copy of that file is kept
/// in `batch-2-rc.3/` and `batch-3-rc.3/`); the first two candidates' was
/// `1e89b5cc488e7245d1a6d63ec8809c1f8a5c137ee87f5ed05f9b692c2af6e392` (copies in `batch-2-rc.1/` and
/// `batch-2-rc.2/`).
const CUT_FREEZE_SHA256: &str = "f4f3ca315878abe0d8c100a7c4759b3f0e420c0cb846f561951831ef03b7ae56";

#[test]
fn the_committed_freezes_are_the_ones_written_at_the_cut() -> TestResult {
    for batch in BATCHES {
        let recorded = freeze::load(&freeze_file(batch))?;
        assert_eq!(
            recorded.freeze_sha256, CUT_FREEZE_SHA256,
            "batch {batch}: the freeze file is not the one written at the candidate's cut; a new freeze means a new \
             candidate (docs/operations/release.md section 6.8), and this constant changes with it"
        );
    }
    Ok(())
}

/// Both batches test the same candidate, so they are bound to the same
/// frozen state: the two files differ at most by nothing.
#[test]
fn both_batches_are_bound_to_the_same_frozen_state() -> TestResult {
    let two = freeze::load(&freeze_file(2))?;
    let three = freeze::load(&freeze_file(3))?;
    assert_eq!(two, three);
    assert_eq!(two.components.len(), freeze::COMPONENTS.len());
    Ok(())
}

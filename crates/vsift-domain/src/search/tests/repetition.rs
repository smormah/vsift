//! The reading rule for recogniser loops (#678, L-276): what a read is told to
//! check against the audio, and what it is not.

use std::num::NonZeroU32;

use super::{
    Built, DIGEST, SECOND, TestResult, cue_segment, imported, imported_provenance, range, run,
    source_segment,
};
use crate::{
    AsrChunkOutcome, ChunkTime, Confidence, CueText, InheritedRevision, ProviderEndTrim,
    SearchCoverage, SegmentOrigin, SourceId, TimeRange, TranscriptProvenance, TranscriptRevision,
    TranscriptRevisionId, TranscriptRevisionParts, TranscriptSegment, TranscriptSegmentId,
    TranscriptSegmentParts, TranscriptWarnings,
};

/// Chunk length and step of the run every revision here is recognised in: four
/// chunks over a 100 s source, `[0,30)`, `[25,55)`, `[50,80)` and `[75,100)`.
const CHUNK_STEP: u64 = 25 * SECOND;

/// A local-recognition segment at `[start, end)`, recognised in the chunk that
/// starts at or before it.
fn asr_segment(ordinal: u32, start: u64, end: u64, text: &str) -> Built<TranscriptSegment> {
    let chunk = (start / CHUNK_STEP).min(3);
    let audio_start = chunk * CHUNK_STEP;
    Ok(TranscriptSegment::new(TranscriptSegmentParts {
        id: TranscriptSegmentId::parse(format!("tsg_{ordinal:016x}"))?,
        ordinal: NonZeroU32::new(ordinal).ok_or("zero")?,
        range: range(start, end)?,
        text: CueText::new(text.to_owned(), text.to_owned())?,
        speaker: None,
        confidence: Confidence::unknown(),
        origin: SegmentOrigin::Asr {
            chunk: u32::try_from(chunk)?,
            provider_start: ChunkTime::from_micros(start - audio_start),
            provider_end: ChunkTime::from_micros(end - audio_start),
            trimmed: ProviderEndTrim::Unchanged,
        },
    }))
}

/// A whole local-recognition run over the 100 s source, every chunk transcribed.
pub(super) fn whole_run() -> Built<crate::AsrRun> {
    let transcribed = |start: u64, end: u64| -> Built<AsrChunkOutcome> {
        Ok(AsrChunkOutcome::Transcribed {
            audio: range(start, end)?,
        })
    };
    run(
        range(0, 100 * SECOND)?,
        &[
            transcribed(0, 30 * SECOND)?,
            transcribed(25 * SECOND, 55 * SECOND)?,
            transcribed(50 * SECOND, 80 * SECOND)?,
            transcribed(75 * SECOND, 100 * SECOND)?,
        ],
    )
}

/// A local-recognition revision of the 100 s source holding `segments`, each
/// `(start, end, text)`, in start order.
fn recognised(segments: &[(u64, u64, &str)]) -> Built<TranscriptRevision> {
    recognised_by(whole_run()?, segments)
}

/// [`recognised`], written by `run`: the prompt-flag tests give it a run that
/// was prompted with the person's terms (ADR 0040).
pub(super) fn recognised_by(
    run: crate::AsrRun,
    segments: &[(u64, u64, &str)],
) -> Built<TranscriptRevision> {
    let mut built = Vec::new();
    for (ordinal, &(start, end, text)) in (1_u32..).zip(segments) {
        built.push(asr_segment(ordinal, start, end, text)?);
    }
    Ok(TranscriptRevision::new(TranscriptRevisionParts {
        id: TranscriptRevisionId::parse("trv_0123456789abcdef")?,
        number: NonZeroU32::MIN,
        source_id: SourceId::from_sha256(DIGEST)?,
        source_segment: source_segment(100 * SECOND)?,
        provenance: TranscriptProvenance::LocalAsr(run),
        supersedes: None,
        replaced_range: None,
        inherited: Vec::new(),
        carried_untranscribed: Vec::new(),
        unplaced: Vec::new(),
        wordless: Vec::new(),
        language: None,
        segments: built,
        warnings: TranscriptWarnings::default(),
    })?)
}

/// One-second segments from `from` seconds, one per text.
pub(super) fn each_second(from: u64, texts: &[&'static str]) -> Vec<(u64, u64, &'static str)> {
    (from..)
        .zip(texts)
        .map(|(second, text)| (second * SECOND, (second + 1) * SECOND, *text))
        .collect()
}

fn flagged_ordinals(revision: &TranscriptRevision, coverage: &SearchCoverage) -> Vec<u32> {
    revision
        .segments()
        .iter()
        .filter(|segment| coverage.is_repetition_suspected(segment))
        .map(TranscriptSegment::ordinal)
        .collect()
}

fn seconds(start: u64, end: u64) -> Built<TimeRange> {
    range(start * SECOND, end * SECOND)
}

const COPY: &str = "I don't know if it's true.";

/// RM05's shape (A1's finding 1): eight one-second copies of one sentence over
/// crowd noise. Every copy is flagged, the stretch is listed, and nothing else
/// changes: the time is still transcribed and the read is still complete.
#[test]
fn a_sentence_written_eight_times_a_second_apart_is_flagged() -> TestResult {
    let mut texts = vec!["Thank you all for coming."];
    texts.extend([COPY; 8]);
    texts.push("We will build it together.");
    let revision = recognised(&each_second(1, &texts))?;
    let coverage = SearchCoverage::of(&revision, None);
    assert_eq!(coverage.repetition_suspected(), [seconds(2, 10)?]);
    assert_eq!(
        flagged_ordinals(&revision, &coverage),
        (2..=9).collect::<Vec<u32>>()
    );
    assert!(coverage.is_complete());
    assert_eq!(coverage.transcribed(), [seconds(0, 100)?]);
    assert_eq!(revision.segments().len(), 10);
    Ok(())
}

/// The case and punctuation the recogniser writes do not hide a copy: words
/// are compared as the merge compares them.
#[test]
fn copies_that_differ_only_in_case_and_punctuation_are_one_sentence() -> TestResult {
    let revision = recognised(&each_second(
        1,
        &[
            COPY,
            "i dont know if its true",
            "I DON'T know, if it's true!",
        ],
    ))?;
    let coverage = SearchCoverage::of(&revision, None);
    assert_eq!(coverage.repetition_suspected(), [seconds(1, 4)?]);
    Ok(())
}

/// A sentence said twice is kept twice by the merge and is not flagged: two is
/// what a person does, three in a row is what the rule looks for.
#[test]
fn a_sentence_said_twice_is_not_flagged() -> TestResult {
    let revision = recognised(&each_second(1, &[COPY, COPY, "Something else entirely."]))?;
    let coverage = SearchCoverage::of(&revision, None);
    assert_eq!(coverage.repetition_suspected(), [] as [TimeRange; 0]);
    assert_eq!(flagged_ordinals(&revision, &coverage), [] as [u32; 0]);
    Ok(())
}

/// Copies must be consecutive: another sentence between them ends the run.
#[test]
fn three_copies_with_another_sentence_between_them_are_not_flagged() -> TestResult {
    let revision = recognised(&each_second(
        1,
        &[COPY, COPY, "A different sentence here.", COPY],
    ))?;
    let coverage = SearchCoverage::of(&revision, None);
    assert_eq!(coverage.repetition_suspected(), [] as [TimeRange; 0]);
    Ok(())
}

/// The merge's tolerance applies: from four words, one inner word may differ,
/// compared with the run's first segment so a chain of near-copies cannot
/// drift. A copy that differs in its first word, or in two words, ends it.
#[test]
fn near_copies_within_the_merges_tolerance_are_one_run() -> TestResult {
    let near = recognised(&each_second(
        1,
        &[
            "we will win this today",
            "we shall win this today",
            "we will win it today",
        ],
    ))?;
    assert_eq!(
        SearchCoverage::of(&near, None).repetition_suspected(),
        [seconds(1, 4)?]
    );
    let drifting = recognised(&each_second(
        1,
        &[
            "we will win this today",
            "we shall win this today",
            "we shall win it today",
        ],
    ))?;
    assert_eq!(
        SearchCoverage::of(&drifting, None).repetition_suspected(),
        [] as [TimeRange; 0]
    );
    let first_word = recognised(&each_second(
        1,
        &[
            "we will win this today",
            "they will win this today",
            "we will win this today",
        ],
    ))?;
    assert_eq!(
        SearchCoverage::of(&first_word, None).repetition_suspected(),
        [] as [TimeRange; 0]
    );
    Ok(())
}

/// RM03's shape: one segment that is one word said about seventy times, in the
/// wrong language over English speech. It is flagged alone; a word said a few
/// times for emphasis is not.
#[test]
fn a_segment_that_loops_on_its_own_words_is_flagged() -> TestResult {
    let looped = ["başkanın"; 70].join(" ");
    let revision = recognised(&[
        (50 * SECOND, 52 * SECOND, "No, no, no, no, that is not it."),
        (52 * SECOND, 80 * SECOND, looped.as_str()),
        (80 * SECOND, 82 * SECOND, "So that is the plan."),
    ])?;
    let coverage = SearchCoverage::of(&revision, None);
    assert_eq!(coverage.repetition_suspected(), [seconds(52, 80)?]);
    assert_eq!(flagged_ordinals(&revision, &coverage), [2]);
    Ok(())
}

/// The ranges are merged and clipped to the range read. The rule looks at the
/// whole revision, so a read that holds only one copy of a run still flags it,
/// and a read beside a run lists nothing.
#[test]
fn ranges_are_merged_and_clipped_to_the_read_and_runs_are_seen_whole() -> TestResult {
    let mut segments = each_second(1, &[COPY; 4]);
    segments.extend(each_second(5, &["You're gonna say no to me."; 3]));
    segments.extend(each_second(20, &["I'm going to get out of here."; 3]));
    let revision = recognised(&segments)?;

    let whole = SearchCoverage::of(&revision, None);
    assert_eq!(
        whole.repetition_suspected(),
        [seconds(1, 8)?, seconds(20, 23)?]
    );

    let one_copy = SearchCoverage::of(&revision, Some(seconds(21, 22)?));
    assert_eq!(one_copy.repetition_suspected(), [seconds(21, 22)?]);

    let straddling = SearchCoverage::of(
        &revision,
        Some(range(6 * SECOND + SECOND / 2, 30 * SECOND)?),
    );
    assert_eq!(
        straddling.repetition_suspected(),
        [
            range(6 * SECOND + SECOND / 2, 8 * SECOND)?,
            seconds(20, 23)?
        ]
    );

    let beside = SearchCoverage::of(&revision, Some(seconds(10, 19)?));
    assert_eq!(beside.repetition_suspected(), [] as [TimeRange; 0]);

    let outside = SearchCoverage::of(&revision, Some(seconds(200, 300)?));
    assert_eq!(outside.repetition_suspected(), [] as [TimeRange; 0]);
    Ok(())
}

/// A supplied transcript is the person's own text: its cues are never flagged,
/// however often they repeat.
#[test]
fn a_supplied_transcript_is_never_flagged() -> TestResult {
    let revision = imported(100 * SECOND, &[COPY; 6])?;
    let coverage = SearchCoverage::of(&revision, None);
    assert_eq!(coverage.repetition_suspected(), [] as [TimeRange; 0]);
    assert_eq!(flagged_ordinals(&revision, &coverage), [] as [u32; 0]);
    Ok(())
}

/// In a revision that carries supplied text, a supplied cue ends a run: two
/// recognised copies next to a supplied one are not three copies.
#[test]
fn a_supplied_cue_ends_a_run_of_recognised_copies() -> TestResult {
    let own_run = run(
        range(20 * SECOND, 30 * SECOND)?,
        &[AsrChunkOutcome::Transcribed {
            audio: range(20 * SECOND, 30 * SECOND)?,
        }],
    )?;
    let base = TranscriptRevisionId::parse("trv_1111111111111111")?;
    let recognised_copy = |ordinal: u32, start: u64| -> Built<TranscriptSegment> {
        Ok(TranscriptSegment::new(TranscriptSegmentParts {
            id: TranscriptSegmentId::parse(format!("tsg_{ordinal:016x}"))?,
            ordinal: NonZeroU32::new(ordinal).ok_or("zero")?,
            range: range(start, start + SECOND)?,
            text: CueText::new(COPY.to_owned(), COPY.to_owned())?,
            speaker: None,
            confidence: Confidence::unknown(),
            origin: SegmentOrigin::Asr {
                chunk: 0,
                provider_start: ChunkTime::from_micros(start - 20 * SECOND),
                provider_end: ChunkTime::from_micros(start + SECOND - 20 * SECOND),
                trimmed: ProviderEndTrim::Unchanged,
            },
        }))
    };
    let carried =
        cue_segment(3, 30 * SECOND, 31 * SECOND, COPY)?.with_carried_from(crate::CarriedFrom::new(
            base.clone(),
            TranscriptSegmentId::parse("tsg_1111111111111111")?,
        ));
    let revision = TranscriptRevision::new(TranscriptRevisionParts {
        id: TranscriptRevisionId::parse("trv_2222222222222222")?,
        number: NonZeroU32::new(2).ok_or("zero")?,
        source_id: SourceId::from_sha256(DIGEST)?,
        source_segment: source_segment(100 * SECOND)?,
        provenance: TranscriptProvenance::LocalAsr(own_run),
        supersedes: Some(base.clone()),
        replaced_range: Some(range(20 * SECOND, 30 * SECOND)?),
        inherited: vec![InheritedRevision::new(base, imported_provenance()?, None)],
        carried_untranscribed: Vec::new(),
        unplaced: Vec::new(),
        wordless: Vec::new(),
        language: None,
        segments: vec![
            recognised_copy(1, 27 * SECOND)?,
            recognised_copy(2, 28 * SECOND)?,
            carried,
        ],
        warnings: TranscriptWarnings::default(),
    })?;
    let coverage = SearchCoverage::of(&revision, None);
    assert_eq!(coverage.repetition_suspected(), [] as [TimeRange; 0]);
    Ok(())
}

//! Story Q19, first change: a segment cut at the source's end is kept and not
//! rejected (E1), and every rejected segment is recorded with its kind and its
//! chunk (S6). Each rejection path of the step-1 diagnosis (E-c, E-d, E-e, and
//! E-f beside them) is reproduced here with synthetic segment times.

use std::num::{NonZeroU16, NonZeroU32};

use proptest::prelude::{Just, ProptestConfig, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{
    Built, DIGEST, SECOND, TestResult, asr_revision, asr_segment, chunk, output, provider_segment,
    range, segment_id, text,
};
use crate::{
    AsrChunkOutcome, AsrChunkRecord, AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider,
    AsrProviderBuild, AsrRun, AsrRunParts, ChunkPlan, Confidence, CueSource, CueTiming, MediaTime,
    ProviderEndTrim, SegmentOrigin, SegmentRejectionCount, SegmentRejectionKind, Sha256Hex,
    SidecarIdentity, SourceId, SourceSegment, TimeRange, TranscriptFormat, TranscriptOffset,
    TranscriptProvenance, TranscriptRevision, TranscriptRevisionError, TranscriptRevisionId,
    TranscriptRevisionParts, TranscriptSegment, TranscriptSegmentId, TranscriptSegmentParts,
    TranscriptWarning, TranscriptWarningKind, TranscriptWarnings,
    asr::{
        ChunkTime, ValidatedChunk, asr_source_range, place_asr_segment, plan_chunks,
        provider_end_limit, validate_chunk_output,
    },
};

/// A recording of 37.345678 s: not a whole millisecond, as a container whose
/// timescale lies off the 16 kHz sample grid gives. R0 plans two chunks, the
/// last over 25 s to the end (D = 12.345678 s).
const SOURCE_END: u64 = 37_345_678;
const FINAL_WINDOW: (u64, u64) = (25 * SECOND, SOURCE_END);

/// The final chunk's answer, decoded over `[25 s, audio_end)`: three kept
/// segments and the recording's last one, `(start ms, end ms)` chunk-relative.
fn final_chunk(audio_end: u64, last: (u64, u64)) -> Built<ValidatedChunk> {
    let planned = chunk(1, FINAL_WINDOW.0, FINAL_WINDOW.1)?;
    Ok(validate_chunk_output(
        &planned,
        range(FINAL_WINDOW.0, audio_end)?,
        range(0, SOURCE_END)?,
        output(vec![
            provider_segment(0, 3_000, "so that was the plan")?,
            provider_segment(3_000, 6_000, "and we kept to it")?,
            provider_segment(6_000, 9_940, "until the very end")?,
            provider_segment(last.0, last.1, "and these are the last words")?,
        ]),
    )?)
}

/// The run of the 37.345678 s recording, whose final chunk was decoded over
/// `audio`, and a revision of it holding `segment`.
fn final_chunk_revision(
    audio: TimeRange,
    segment: TranscriptSegment,
) -> Built<TranscriptRevisionParts> {
    let planned = plan_chunks(&segment_id()?, range(0, SOURCE_END)?, ChunkPlan::R0)?;
    assert_eq!(planned.len(), 2);
    let outcomes = [
        AsrChunkOutcome::Silent {
            audio: range(0, 30 * SECOND)?,
        },
        AsrChunkOutcome::Transcribed { audio },
    ];
    let run = AsrRun::new(AsrRunParts {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(DIGEST)?),
        model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(DIGEST)?),
        decoding: AsrDecodingProfile::R0V2,
        plan: ChunkPlan::R0,
        threads: NonZeroU16::MIN,
        audio_stream: 0,
        chunks: planned
            .into_iter()
            .zip(outcomes)
            .map(|(chunk, outcome)| AsrChunkRecord::new(chunk, outcome))
            .collect(),
    })?;
    Ok(TranscriptRevisionParts {
        id: TranscriptRevisionId::parse("trv_0123456789abcdef")?,
        number: NonZeroU32::MIN,
        source_id: SourceId::from_sha256(DIGEST)?,
        source_segment: SourceSegment::whole_file(
            segment_id()?,
            MediaTime::from_micros(SOURCE_END),
        )?,
        provenance: TranscriptProvenance::LocalAsr(run),
        supersedes: None,
        replaced_range: None,
        inherited: Vec::new(),
        carried_untranscribed: Vec::new(),
        unplaced: Vec::new(),
        wordless: Vec::new(),
        language: None,
        segments: vec![segment],
        warnings: TranscriptWarnings::default(),
    })
}

/// The kept segment at `index` of `validated` as its stored revision holds it.
fn stored(validated: &ValidatedChunk, index: usize) -> Built<TranscriptSegment> {
    let draft = validated.segments().get(index).ok_or("no such segment")?;
    asr_segment(
        1,
        draft.range(),
        1,
        (
            draft.provider_start().as_micros(),
            draft.provider_end().as_micros(),
        ),
        draft.trimmed(),
        Confidence::unknown(),
    )
}

fn warning_counts(warnings: &TranscriptWarnings) -> Vec<(TranscriptWarningKind, u32, u32)> {
    warnings
        .as_slice()
        .iter()
        .map(|warning| (warning.kind(), warning.count(), warning.first_cue()))
        .collect()
}

fn one(chunk_ordinal: u32, kind: SegmentRejectionKind) -> Built<SegmentRejectionCount> {
    Ok(SegmentRejectionCount::new(
        NonZeroU32::new(chunk_ordinal).ok_or("zero")?,
        kind,
        NonZeroU32::MIN,
    ))
}

/// E-c: the final chunk's decoded audio runs a little past the recording's
/// end, 9 µs (sample rounding against an off-grid timescale) or 32 ms (audio
/// whose timestamps overlap, L-141), and the last segment's end lies past the
/// recording's end. Until story Q19 it was rejected over those microseconds and
/// its stretch, 34.94 s to the end, listed as words nobody placed. **It is now
/// kept, cut at the recording's end** (E1): with its end cut at the audio's
/// end first when the recogniser ran on past the audio, and as reported
/// otherwise. Its stored revision accepts it, and accepts nothing else for it.
#[test]
fn a_segment_cut_at_the_source_end_is_kept_not_rejected() -> TestResult {
    // (decoded audio end, the last segment, what its end was cut at first)
    let cases = [
        // 9 µs over; the recogniser ran on to 13 s, past the audio.
        (
            SOURCE_END + 9,
            (9_940, 13_000),
            ProviderEndTrim::TrimmedToAudioEnd,
        ),
        // 32 ms over; the segment ends at 12.36 s, inside the audio and past
        // the recording.
        (
            SOURCE_END + 32_000,
            (9_940, 12_360),
            ProviderEndTrim::Unchanged,
        ),
    ];
    for (audio_end, last, trim) in cases {
        let validated = final_chunk(audio_end, last)?;
        assert_eq!(validated.segments().len(), 4, "{audio_end}");
        let kept = validated.segments().get(3).ok_or("missing")?;
        assert_eq!(kept.range(), range(34_940_000, SOURCE_END)?);
        assert_eq!(kept.trimmed(), trim);
        // The raw provider end is kept beside the cut range.
        assert_eq!(kept.provider_end().as_micros(), last.1 * 1_000);
        assert_eq!(validated.unplaced(), []);
        assert_eq!(validated.warnings().rejected_segments(), []);
        let expected_warnings = match trim {
            ProviderEndTrim::TrimmedToAudioEnd => {
                vec![(TranscriptWarningKind::ProviderEndTrimmed, 1, 2)]
            }
            ProviderEndTrim::Unchanged => Vec::new(),
        };
        assert_eq!(warning_counts(validated.warnings()), expected_warnings);

        // The stored revision re-derives the same range from the same rule.
        let audio = range(FINAL_WINDOW.0, audio_end)?;
        TranscriptRevision::new(final_chunk_revision(audio, stored(&validated, 3)?)?)?;
        // A stored range that ends at the audio's end leaves the recording.
        let past = asr_segment(
            1,
            range(34_940_000, audio_end)?,
            1,
            (9_940_000, last.1 * 1_000),
            trim,
            Confidence::unknown(),
        )?;
        assert_eq!(
            TranscriptRevision::new(final_chunk_revision(audio, past)?),
            Err(TranscriptRevisionError::OutsideSourceSegment)
        );
        // One that ends anywhere else inside it is not the rule's range.
        let short = asr_segment(
            1,
            range(34_940_000, SOURCE_END - 1)?,
            1,
            (9_940_000, last.1 * 1_000),
            trim,
            Confidence::unknown(),
        )?;
        assert_eq!(
            TranscriptRevision::new(final_chunk_revision(audio, short)?),
            Err(TranscriptRevisionError::AlignmentMismatch)
        );
        // The trim flag still says only whether the end was cut at the
        // audio's end: the other flag is refused.
        let flipped = match trim {
            ProviderEndTrim::TrimmedToAudioEnd => ProviderEndTrim::Unchanged,
            ProviderEndTrim::Unchanged => ProviderEndTrim::TrimmedToAudioEnd,
        };
        let mislabelled = asr_segment(
            1,
            range(34_940_000, SOURCE_END)?,
            1,
            (9_940_000, last.1 * 1_000),
            flipped,
            Confidence::unknown(),
        )?;
        assert_eq!(
            TranscriptRevision::new(final_chunk_revision(audio, mislabelled)?),
            Err(TranscriptRevisionError::AlignmentMismatch)
        );
    }
    // A segment that starts in the audio past the recording's end has no part
    // in the recording: it is still rejected, as outside the source, and its
    // stretch would lie wholly outside the recording, so none is listed.
    let validated = final_chunk(SOURCE_END + 32_000, (12_350, 12_370))?;
    assert_eq!(validated.segments().len(), 3);
    assert_eq!(validated.unplaced(), []);
    assert_eq!(
        validated.warnings().rejected_segments(),
        [one(2, SegmentRejectionKind::OutsideSource)?]
    );
    Ok(())
}

/// E-d, E-e and E-f: the rejections at a chunk's tail that E1 does not change,
/// each recorded with its kind and its chunk (S6), with the stretch it leaves.
///
/// A chunk of 30 s whose audio fills its window (a seam, as RM05's 469.72 to
/// 475 s) and a final chunk of 29.6 s (the end of a recording): kept segments
/// up to 25.6 s, then a tail. A closed tail that ran on 2.2 s past the audio
/// (E-d(i)) and a pass with no timestamp at all, which whisper.cpp ends 30 s
/// after its start (E-d(ii)), are beyond the bound; an empty range (E-e) and a
/// start in the padding (E-f) are faults whatever the bound. Each stays
/// rejected and listed. Story Q19's second change (E2a) allows two seconds of
/// run-on past audio that fills the window, not 2.2, and a pass with no
/// timestamp stays rejected under it
/// ([`a_closed_tail_that_runs_on_up_to_two_seconds_is_kept`]).
#[test]
#[allow(clippy::too_many_lines)] // One table of tails, each checked at a seam and at the end.
fn each_rejection_at_a_chunks_tail_is_recorded_with_its_kind_and_chunk() -> TestResult {
    type Case<'a> = (
        &'a str,
        (u64, u64),
        (u64, u64),
        SegmentRejectionKind,
        (u64, u64),
    );
    // (what, the window, the tail, its kind, the stretch it leaves) at a seam
    // (chunk 4 of a long recording) and at a recording's end (chunk 2).
    let seam = (75 * SECOND, 105 * SECOND);
    let end = (25 * SECOND, 54_600_000);
    let cases: [Case; 6] = [
        (
            "E-d(i) at a seam",
            seam,
            (25_600, 32_200),
            SegmentRejectionKind::EndPastBound,
            (100_600_000, 105 * SECOND),
        ),
        (
            "E-d(ii) at a seam",
            seam,
            (25_600, 55_600),
            SegmentRejectionKind::EndPastBound,
            (100_600_000, 105 * SECOND),
        ),
        (
            "E-e at a seam",
            seam,
            (25_600, 25_600),
            SegmentRejectionKind::EmptyRange,
            (100_600_000, 105 * SECOND),
        ),
        (
            "E-f at a seam",
            seam,
            (30_400, 31_000),
            SegmentRejectionKind::StartsAfterAudio,
            (95 * SECOND, 105 * SECOND),
        ),
        (
            "E-d(i) at the end",
            end,
            (25_600, 32_200),
            SegmentRejectionKind::EndPastBound,
            (50_600_000, 54_600_000),
        ),
        (
            "E-e at the end",
            end,
            (25_600, 25_600),
            SegmentRejectionKind::EmptyRange,
            (50_600_000, 54_600_000),
        ),
    ];
    for (what, window, tail, kind, stretch) in cases {
        let index = u32::try_from(window.0 / (25 * SECOND))?;
        let planned = chunk(index, window.0, window.1)?;
        // The source ends with the window: at a seam the recording goes on.
        let source = if window == end {
            range(0, end.1)?
        } else {
            range(0, 600 * SECOND)?
        };
        let validated = validate_chunk_output(
            &planned,
            planned.window(),
            source,
            output(vec![
                provider_segment(0, 5_000, "kept one")?,
                provider_segment(5_000, 10_000, "kept two")?,
                provider_segment(10_000, 15_000, "kept three")?,
                provider_segment(15_000, 20_000, "kept four")?,
                provider_segment(20_000, 25_600, "kept five")?,
                provider_segment(tail.0, tail.1, "the words of the tail")?,
            ]),
        )?;
        let ordinal = index + 1;
        assert_eq!(validated.segments().len(), 5, "{what}");
        assert_eq!(
            validated.warnings().rejected_segments(),
            [one(ordinal, kind)?],
            "{what}"
        );
        assert_eq!(
            warning_counts(validated.warnings()),
            [(TranscriptWarningKind::ProviderSegmentsRejected, 1, ordinal)],
            "{what}"
        );
        assert_eq!(
            validated.unplaced(),
            [range(stretch.0, stretch.1)?],
            "{what}"
        );
    }
    // A segment that starts before the source is outside it, whatever its end.
    let planned = chunk(0, 0, 30 * SECOND)?;
    let validated = validate_chunk_output(
        &planned,
        planned.window(),
        range(5 * SECOND, 600 * SECOND)?,
        output(vec![
            provider_segment(2_000, 6_000, "before the source")?,
            provider_segment(8_000, 9_000, "kept one")?,
            provider_segment(9_500, 10_500, "kept two")?,
            provider_segment(11_000, 12_000, "kept three")?,
            provider_segment(12_500, 13_500, "kept four")?,
        ]),
    )?;
    assert_eq!(
        validated.warnings().rejected_segments(),
        [one(1, SegmentRejectionKind::OutsideSource)?]
    );
    Ok(())
}

/// A segment that fits several kinds is recorded under the first, in
/// declaration order, so each rejection counts once.
/// Story Q19, E2a: a closed tail that runs on past audio that (nearly) fills
/// the window is kept, cut at the audio's end, up to two seconds past it.
///
/// The synthetic tail probe (P1, `P07 local ASR` run 49646066922) saw the
/// recogniser close a recording's last words in a segment that started just
/// before the speech stopped and ended 1.26 to 1.36 s past a 29.6 s final
/// chunk, under `base` and `small`; the allowance of one second rejected it
/// and listed its stretch. At a seam (a full 30 s chunk) and at the end (a
/// 29.6 s final chunk): 1.36 s and exactly 2 s past the audio are kept, with
/// nothing rejected or listed, and 1 µs more is rejected (`end_past_bound`)
/// and listed, as is a pass with no timestamp, which whisper.cpp ends 30 s
/// after its start.
#[test]
fn a_closed_tail_that_runs_on_up_to_two_seconds_is_kept() -> TestResult {
    let seam = (75 * SECOND, 105 * SECOND);
    let end = (25 * SECOND, 54_600_000);
    for window in [seam, end] {
        let index = u32::try_from(window.0 / (25 * SECOND))?;
        let planned = chunk(index, window.0, window.1)?;
        let decoded = window.1 - window.0;
        let source = if window == end {
            range(0, end.1)?
        } else {
            range(0, 600 * SECOND)?
        };
        let tail_start = decoded - 760_000;
        let answer = |tail_end: u64| -> Built<ValidatedChunk> {
            Ok(validate_chunk_output(
                &planned,
                planned.window(),
                source,
                output(vec![
                    crate::asr::ProviderSegment {
                        start: ChunkTime::from_micros(0),
                        end: ChunkTime::from_micros(tail_start),
                        ..provider_segment(0, 1, "the words before the tail")?
                    },
                    crate::asr::ProviderSegment {
                        start: ChunkTime::from_micros(tail_start),
                        end: ChunkTime::from_micros(tail_end),
                        ..provider_segment(0, 1, "and the last words")?
                    },
                ]),
            )?)
        };
        for run_on in [1_360_000, 2 * SECOND] {
            let validated = answer(decoded + run_on)?;
            let [_, tail] = validated.segments() else {
                return Err(format!("{window:?} {run_on}: the tail was not kept").into());
            };
            assert_eq!(tail.range(), range(window.0 + tail_start, window.1)?);
            assert_eq!(tail.trimmed(), ProviderEndTrim::TrimmedToAudioEnd);
            assert_eq!(tail.provider_end().as_micros(), decoded + run_on);
            assert_eq!(validated.unplaced(), [], "{window:?} {run_on}");
            assert_eq!(validated.warnings().rejected_segments(), []);
        }
        let ordinal = index + 1;
        for tail_end in [decoded + 2 * SECOND + 1, tail_start + 30 * SECOND] {
            let validated = answer(tail_end)?;
            assert_eq!(validated.segments().len(), 1, "{window:?} {tail_end}");
            assert_eq!(
                validated.unplaced(),
                [range(window.0 + tail_start, window.1)?],
                "{window:?} {tail_end}"
            );
            assert_eq!(
                validated.warnings().rejected_segments(),
                [one(ordinal, SegmentRejectionKind::EndPastBound)?]
            );
        }
    }
    Ok(())
}

#[test]
fn a_segment_is_recorded_under_the_first_kind_that_applies() -> TestResult {
    let planned = chunk(0, 0, 10 * SECOND)?;
    let validated = validate_chunk_output(
        &planned,
        planned.window(),
        range(0, 600 * SECOND)?,
        output(vec![
            provider_segment(0, 2_000, "kept one")?,
            provider_segment(2_000, 4_000, "kept two")?,
            provider_segment(4_000, 6_000, "kept three")?,
            provider_segment(6_000, 8_000, "kept four")?,
            provider_segment(8_000, 9_000, "kept five")?,
            provider_segment(9_000, 9_500, "kept six")?,
            provider_segment(9_500, 9_800, "kept seven")?,
            // Empty and in the padding: empty comes first.
            provider_segment(12_000, 12_000, "empty in the padding")?,
        ]),
    )?;
    assert_eq!(
        validated.warnings().rejected_segments(),
        [one(1, SegmentRejectionKind::EmptyRange)?]
    );
    assert_eq!(
        SegmentRejectionKind::ALL.map(SegmentRejectionKind::identifier),
        [
            "empty_range",
            "starts_after_audio",
            "end_past_bound",
            "outside_source"
        ]
    );
    Ok(())
}

/// S6: the breakdown explains the `provider_segments_rejected` count, one
/// entry per chunk and kind in that order, across the chunks of a run.
#[test]
fn the_breakdown_of_rejections_adds_up_to_their_count_in_chunk_order() -> TestResult {
    let four = NonZeroU32::new(4).ok_or("zero")?;
    let two = NonZeroU32::new(2).ok_or("zero")?;
    let mut fourth = TranscriptWarnings::default();
    fourth.record_rejection(SegmentRejectionKind::EndPastBound, four);
    fourth.record_rejection(SegmentRejectionKind::EmptyRange, four);
    fourth.record_rejection(SegmentRejectionKind::EndPastBound, four);
    let mut second = TranscriptWarnings::default();
    second.record_rejection(SegmentRejectionKind::OutsideSource, two);
    let mut run = TranscriptWarnings::default();
    run.extend(&fourth);
    run.extend(&second);
    let entries: Vec<(u32, SegmentRejectionKind, u32)> = run
        .rejected_segments()
        .iter()
        .map(|entry| {
            (
                entry.chunk_ordinal().get(),
                entry.kind(),
                entry.count().get(),
            )
        })
        .collect();
    assert_eq!(
        entries,
        [
            (2, SegmentRejectionKind::OutsideSource, 1),
            (4, SegmentRejectionKind::EmptyRange, 1),
            (4, SegmentRejectionKind::EndPastBound, 2),
        ]
    );
    // The count is the warning's, first seen at the chunk met first.
    assert_eq!(
        warning_counts(&run),
        [(TranscriptWarningKind::ProviderSegmentsRejected, 4, 4)]
    );
    Ok(())
}

/// A stored breakdown is read back only in order and only when it adds up to
/// the stored count; a record that disagrees has been changed.
#[test]
fn a_stored_breakdown_must_be_ordered_and_add_up_to_the_count() -> TestResult {
    let rejected = |count| {
        TranscriptWarnings::from_stored([TranscriptWarning::new(
            TranscriptWarningKind::ProviderSegmentsRejected,
            count,
            2,
        )?])
    };
    let entry = |chunk: u32, kind, count: u32| -> Built<SegmentRejectionCount> {
        Ok(SegmentRejectionCount::new(
            NonZeroU32::new(chunk).ok_or("zero")?,
            kind,
            NonZeroU32::new(count).ok_or("zero")?,
        ))
    };
    let good = vec![
        entry(2, SegmentRejectionKind::EmptyRange, 1)?,
        entry(2, SegmentRejectionKind::EndPastBound, 1)?,
        entry(4, SegmentRejectionKind::EmptyRange, 1)?,
    ];
    let read = rejected(3)?.with_rejected_segments(good.clone())?;
    assert_eq!(read.rejected_segments(), good.as_slice());
    // No breakdown at all is a record made before it existed.
    assert_eq!(
        rejected(3)?
            .with_rejected_segments(Vec::new())?
            .rejected_segments(),
        []
    );
    let invalid = Err(TranscriptRevisionError::InvalidWarning);
    // A total that differs from the count.
    assert_eq!(rejected(4)?.with_rejected_segments(good.clone()), invalid);
    assert_eq!(rejected(2)?.with_rejected_segments(good.clone()), invalid);
    // Out of order, or the same chunk and kind twice.
    let mut reordered = good.clone();
    reordered.swap(0, 1);
    assert_eq!(rejected(3)?.with_rejected_segments(reordered), invalid);
    let repeated = vec![
        entry(2, SegmentRejectionKind::EmptyRange, 1)?,
        entry(2, SegmentRejectionKind::EmptyRange, 2)?,
    ];
    assert_eq!(rejected(3)?.with_rejected_segments(repeated), invalid);
    // A breakdown with no count to explain.
    assert_eq!(
        TranscriptWarnings::default().with_rejected_segments(good.clone()),
        invalid
    );
    // A second breakdown over one already read.
    assert_eq!(read.with_rejected_segments(good), invalid);
    Ok(())
}

/// A revision's breakdown names only chunks of its own run whose answer was
/// used; an import has none.
#[test]
fn a_revisions_breakdown_names_only_its_runs_transcribed_chunks() -> TestResult {
    // `asr_revision`'s run: chunk 1 silent, chunk 2 transcribed, chunk 3
    // without audio.
    let with_breakdown = |chunk_ordinal: u32| -> Built<TranscriptRevisionParts> {
        let mut parts = asr_revision(Vec::new())?;
        let mut warnings = TranscriptWarnings::default();
        warnings.record_rejection(
            SegmentRejectionKind::EndPastBound,
            NonZeroU32::new(chunk_ordinal).ok_or("zero")?,
        );
        parts.warnings = warnings;
        Ok(parts)
    };
    let revision = TranscriptRevision::new(with_breakdown(2)?)?;
    assert_eq!(
        revision.warnings().rejected_segments(),
        [one(2, SegmentRejectionKind::EndPastBound)?]
    );
    for chunk_ordinal in [1, 3, 4] {
        assert_eq!(
            TranscriptRevision::new(with_breakdown(chunk_ordinal)?),
            Err(TranscriptRevisionError::InvalidWarning),
            "{chunk_ordinal}"
        );
    }
    let mut import = with_breakdown(2)?;
    import.provenance = TranscriptProvenance::Imported {
        format: TranscriptFormat::Srt,
        sidecar: SidecarIdentity::new(DIGEST, 10)?,
        offset: TranscriptOffset::ZERO,
    };
    import.segments = vec![TranscriptSegment::new(TranscriptSegmentParts {
        id: TranscriptSegmentId::parse("tsg_0000000000000001")?,
        ordinal: NonZeroU32::MIN,
        range: range(0, SECOND)?,
        text: text("imported words")?,
        speaker: None,
        confidence: Confidence::unknown(),
        origin: SegmentOrigin::ImportedCue {
            cue: CueSource::new(NonZeroU32::MIN, NonZeroU32::MIN),
            timing: CueTiming::new(0, SECOND)?,
        },
    })];
    let mut plain = import.clone();
    plain.warnings = TranscriptWarnings::default();
    TranscriptRevision::new(plain)?;
    assert_eq!(
        TranscriptRevision::new(import),
        Err(TranscriptRevisionError::InvalidWarning)
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 4_000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// The placement rule never claims time it was not given (story Q19, E1),
    /// over generated chunks: decoded audio of up to 30.04 s anywhere in the
    /// first minute, a source that ends up to 40 ms before the audio's end or
    /// anywhere after it (a final chunk or any other), and that may start after
    /// the audio does; and segment times from the chunk's start to past the
    /// bound, empty ones included.
    ///
    /// - **A kept segment lies inside the source and inside its audio**, starts
    ///   exactly at its reported start and ends no later than its reported end,
    ///   so no stretch the recogniser did not name is ever called transcribed.
    ///   Its trim flag says only whether the end passed the audio's.
    /// - **The stored-revision check derives exactly the run's range**, from
    ///   the run's trim flag and from no other, so a revision is read back
    ///   only as it was made.
    /// - **A rejected segment has no stored range** under either flag, and is
    ///   recorded under the first kind that applies.
    #[test]
    fn a_placed_segment_stays_inside_the_source_and_its_audio(
        audio_from_ms in 0_u64..=60_000,
        decoded_us in 1_u64..=30_040_000,
        source_from_us in prop_oneof![Just(0_u64), 0_u64..=62_000_000],
        source_past_audio_us in prop_oneof![0_u64..=40_000, 40_000_u64..=60_000_000],
        start_us in 0_u64..=31_200_000,
        length_us in prop_oneof![Just(0_u64), 0_u64..=31_200_000],
    ) {
        let audio_from = audio_from_ms * 1_000;
        let audio_end = audio_from + decoded_us;
        // `source_past_audio_us` up to 40 ms puts the source's end that much
        // before the audio's end, as an over-run decode does; beyond it, the
        // source runs on past the audio by the rest.
        let source_end = if source_past_audio_us <= 40_000 {
            audio_end.saturating_sub(source_past_audio_us)
        } else {
            audio_end + (source_past_audio_us - 40_000)
        };
        let (Ok(audio), Ok(source)) = (
            range(audio_from, audio_end),
            range(source_from_us, source_end),
        ) else {
            return Ok(());
        };
        let end_us = start_us + length_us;
        let (start, end) = (ChunkTime::from_micros(start_us), ChunkTime::from_micros(end_us));
        let other = |trim: ProviderEndTrim| match trim {
            ProviderEndTrim::Unchanged => ProviderEndTrim::TrimmedToAudioEnd,
            ProviderEndTrim::TrimmedToAudioEnd => ProviderEndTrim::Unchanged,
        };
        match place_asr_segment(audio, source, start, end) {
            Ok((placed, trim)) => {
                let (from, to) = (placed.start().as_micros(), placed.end().as_micros());
                prop_assert_eq!(from, audio_from + start_us);
                prop_assert!(from < to);
                prop_assert!(from >= source.start().as_micros());
                prop_assert!(to <= source.end().as_micros());
                prop_assert!(to <= audio_end);
                prop_assert!(to <= audio_from + end_us);
                prop_assert_eq!(
                    trim == ProviderEndTrim::TrimmedToAudioEnd,
                    end_us > decoded_us
                );
                prop_assert_eq!(asr_source_range(audio, source, start, end, trim), Some(placed));
                prop_assert_eq!(asr_source_range(audio, source, start, end, other(trim)), None);
            }
            Err(kind) => {
                for trim in [ProviderEndTrim::Unchanged, ProviderEndTrim::TrimmedToAudioEnd] {
                    prop_assert_eq!(asr_source_range(audio, source, start, end, trim), None);
                }
                let expected = if end_us <= start_us {
                    SegmentRejectionKind::EmptyRange
                } else if start_us >= decoded_us {
                    SegmentRejectionKind::StartsAfterAudio
                } else if end_us > provider_end_limit(decoded_us) {
                    SegmentRejectionKind::EndPastBound
                } else {
                    SegmentRejectionKind::OutsideSource
                };
                prop_assert_eq!(kind, expected);
                if kind == SegmentRejectionKind::OutsideSource {
                    let from = audio_from + start_us;
                    prop_assert!(
                        from < source.start().as_micros() || from >= source.end().as_micros()
                    );
                }
            }
        }
    }
}

/// Story Q19, E2a at a seam: a closed tail kept through the run-on allowance,
/// cut at its chunk's audio end, lies in the overlap with the next chunk. The
/// merge must not lose a word the next chunk heard there unless the kept tail
/// holds the same speech: with the same words, with a garbled tail, and with
/// a tail one word different, every word of the next chunk's copy is in the
/// merged transcript, in order, or the tail holds it in its place.
#[test]
fn a_kept_tail_at_a_seam_loses_none_of_the_next_chunks_words() -> TestResult {
    let source = range(0, 600 * SECOND)?;
    let first = chunk(3, 75 * SECOND, 105 * SECOND)?;
    let second = chunk(4, 100 * SECOND, 130 * SECOND)?;
    let copy = "we now turn to the next question please";
    let after = "and the answer is short";
    let next = validate_chunk_output(
        &second,
        second.window(),
        source,
        output(vec![
            provider_segment(0, 1_400, "more words here")?,
            provider_segment(1_400, 6_000, copy)?,
            provider_segment(6_000, 12_000, after)?,
        ]),
    )?;
    // A short tail (26.4 s on) lies in the next chunk's core, so rules 1 and 2
    // give the overlap to the next chunk; a long one (22 s on, holding the
    // words before the copy too) is its own chunk's, so rule 3 meets the copy.
    for (tail_start, tail_words) in [
        (26_400, "we now turn to the next question"),
        (26_400, "wee now burn two the neck quest"),
        (26_400, "we now turn to a next question"),
        (22_000, "more words here we now turn to the next question"),
        (22_000, "more words hear wee now burn two the neck quest"),
        (22_000, "more words here we now turn to a next question"),
    ] {
        let mut segments = vec![provider_segment(
            0,
            tail_start.min(23_000),
            "opening words of the chunk",
        )?];
        if tail_start > 23_000 {
            segments.push(provider_segment(23_000, tail_start, "more words here")?);
        }
        segments.push(provider_segment(tail_start, 31_300, tail_words)?);
        let tail = validate_chunk_output(&first, first.window(), source, output(segments))?;
        let [.., kept] = tail.segments() else {
            return Err("the tail chunk wrote nothing".into());
        };
        assert_eq!(
            kept.trimmed(),
            ProviderEndTrim::TrimmedToAudioEnd,
            "{tail_words}"
        );
        let merged = crate::asr::merge_chunks(&[tail.into_parts().0, next.clone().into_parts().0]);
        let words: Vec<String> = merged
            .segments
            .iter()
            .flat_map(|segment| crate::asr::normalized_words(segment.segment.text().text()))
            .collect();
        let heard: Vec<String> = ["more words here", copy, after]
            .iter()
            .flat_map(|text| crate::asr::normalized_words(text))
            .collect();
        let held: Vec<String> = crate::asr::normalized_words(tail_words);
        // The words the next chunk heard that are not in the merged transcript,
        // in order (the longest common subsequence decides which). A garbled
        // tail that owns the overlap's time keeps its own words there in place
        // of the next chunk's (rule 1), and rule 3 keeps the tail's version of
        // one inner word: at most one lost word per word of the tail the next
        // chunk did not hear, and never a word lost with nothing in its place.
        let lost = heard.len() - common_subsequence(&heard, &words);
        let garbled = held.iter().filter(|word| !heard.contains(word)).count();
        assert!(
            lost <= garbled,
            "{tail_words}: {lost} words lost: {words:?}"
        );
        assert_eq!(merged.unplaced, [], "{tail_words}");
    }
    Ok(())
}

/// The length of the longest common subsequence of two word lists.
fn common_subsequence(one: &[String], other: &[String]) -> usize {
    let mut row = vec![0_usize; other.len() + 1];
    for word in one {
        let mut diagonal = 0;
        for (position, candidate) in other.iter().enumerate() {
            let above = row[position + 1];
            row[position + 1] = if word == candidate {
                diagonal + 1
            } else {
                above.max(row[position])
            };
            diagonal = above;
        }
    }
    row[other.len()]
}

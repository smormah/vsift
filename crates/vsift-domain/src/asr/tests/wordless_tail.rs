//! Story Q19, the coverage rule: a chunk's wordless tail, the stretch after
//! its last written words in the part only it hears, over audio that is not
//! silent, is found, kept through the merge, and never counted as
//! transcribed.

use super::{Built, SECOND, TestResult, chunk, output, provider_segment, range};
use crate::{
    ChunkPlan, MediaTime, PlannedChunk, SPEECH_SAMPLE_RATE, TimeRange, ValidatedChunk,
    WORDLESS_TAIL_MIN_MICROS,
    asr::{audible_tail, merge_chunks, validate_chunk_output},
};

/// A recording of 80 s: R0 plans windows at 0, 25 and 50 s.
const SOURCE_END: u64 = 80 * SECOND;

/// A level well above -50 dBFS, as room noise or a voice gives.
const AUDIBLE: i16 = 2_000;

/// `micros` of 16 kHz PCM at `level`.
fn pcm(micros: u64, level: i16) -> Built<Vec<i16>> {
    let samples = micros * u64::from(SPEECH_SAMPLE_RATE) / SECOND;
    Ok(vec![level; usize::try_from(samples)?])
}

/// Chunk `index` over `[start, end)`, decoded over the whole window, whose
/// answer is `segments` as `(start ms, end ms, words)` chunk-relative.
fn answered(
    index: u32,
    start: u64,
    end: u64,
    segments: &[(u64, u64, &str)],
) -> Built<ValidatedChunk> {
    let planned = chunk(index, start, end)?;
    let answer = segments
        .iter()
        .map(|&(from, to, words)| provider_segment(from, to, words))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(validate_chunk_output(
        &planned,
        range(start, end)?,
        range(0, SOURCE_END)?,
        output(answer),
    )?)
}

/// The wordless tail a run whose next chunk is `next` records for
/// `validated`, decoded as `samples` from `pcm_start`: the two steps a run
/// takes, judging the audio and then choosing what only this chunk hears.
fn wordless_tail(
    validated: &ValidatedChunk,
    next: Option<&PlannedChunk>,
    pcm_start: MediaTime,
    samples: &[i16],
) -> Built<Option<TimeRange>> {
    let audible = audible_tail(validated, ChunkPlan::R0.overlap_us(), pcm_start, samples);
    Ok(validated
        .clone()
        .with_wordless_tail(&audible, next, range(0, SOURCE_END)?)
        .wordless())
}

fn next_at(index: u32, start: u64) -> Built<PlannedChunk> {
    chunk(index, start, (start + 30 * SECOND).min(SOURCE_END))
}

/// A chunk that stops writing at 10 s of its window, with audible audio to
/// the end, has a wordless tail from 10 s to where the next window starts,
/// 25 s: the part after that is heard by the next chunk too.
#[test]
fn a_chunk_that_stops_writing_over_audible_audio_has_a_wordless_tail() -> TestResult {
    let first = answered(
        0,
        0,
        30 * SECOND,
        &[(0, 4_000, "we start here"), (4_000, 10_000, "and stop")],
    )?;
    let next = next_at(1, 25 * SECOND)?;
    let tail = wordless_tail(
        &first,
        Some(&next),
        MediaTime::from_micros(0),
        &pcm(30 * SECOND, AUDIBLE)?,
    )?;
    assert_eq!(tail, Some(range(10 * SECOND, 25 * SECOND)?));
    Ok(())
}

/// The same tail over silent audio is not reported: the chunk heard nothing
/// to write.
#[test]
fn a_silent_tail_is_not_reported() -> TestResult {
    let first = answered(0, 0, 30 * SECOND, &[(0, 10_000, "and then nothing")])?;
    let next = next_at(1, 25 * SECOND)?;
    let mut samples = pcm(10 * SECOND, AUDIBLE)?;
    samples.extend(pcm(20 * SECOND, 0)?);
    let tail = wordless_tail(&first, Some(&next), MediaTime::from_micros(0), &samples)?;
    assert_eq!(tail, None);
    Ok(())
}

/// The threshold: a tail of exactly [`WORDLESS_TAIL_MIN_MICROS`] is not
/// reported, one a millisecond longer is.
#[test]
fn a_tail_must_be_longer_than_the_threshold() -> TestResult {
    let next = next_at(1, 25 * SECOND)?;
    let samples = pcm(30 * SECOND, AUDIBLE)?;
    let at_threshold = 25 * SECOND - WORDLESS_TAIL_MIN_MICROS;
    let exact = answered(
        0,
        0,
        30 * SECOND,
        &[(0, at_threshold / 1_000, "right up to it")],
    )?;
    assert_eq!(
        wordless_tail(&exact, Some(&next), MediaTime::from_micros(0), &samples)?,
        None
    );
    let longer = answered(
        0,
        0,
        30 * SECOND,
        &[(0, at_threshold / 1_000 - 1, "a millisecond short")],
    )?;
    assert_eq!(
        wordless_tail(&longer, Some(&next), MediaTime::from_micros(0), &samples)?,
        Some(range(at_threshold - 1_000, 25 * SECOND)?)
    );
    Ok(())
}

/// The run's last chunk hears alone to the end of its audio, so its tail
/// runs there: the end of a recording.
#[test]
fn the_last_chunk_has_a_tail_to_the_end_of_its_audio() -> TestResult {
    let last = answered(
        2,
        50 * SECOND,
        SOURCE_END,
        &[(0, 12_000, "nearly the last words")],
    )?;
    let tail = wordless_tail(
        &last,
        None,
        MediaTime::from_micros(50 * SECOND),
        &pcm(30 * SECOND, AUDIBLE)?,
    )?;
    assert_eq!(tail, Some(range(62 * SECOND, SOURCE_END)?));
    Ok(())
}

/// Words the chunk wrote that no segment holds are already reported as
/// unplaced, so the tail starts after them, and a chunk that wrote nothing at
/// all has a tail from its audio's start.
#[test]
fn a_tail_starts_after_the_last_written_words_placed_or_not() -> TestResult {
    let next = next_at(1, 25 * SECOND)?;
    let samples = pcm(30 * SECOND, AUDIBLE)?;
    // The last segment ends past the bound (40 s into a 30 s window):
    // rejected, with words, so its stretch (from its start to the audio's
    // end) is unplaced and the chunk has no tail left.
    let rejected = answered(
        0,
        0,
        30 * SECOND,
        &[
            (0, 8_000, "we start here"),
            (9_000, 40_000, "and these words were lost"),
        ],
    )?;
    assert_ne!(rejected.unplaced(), []);
    assert_eq!(
        wordless_tail(&rejected, Some(&next), MediaTime::from_micros(0), &samples)?,
        None
    );
    let nothing = answered(0, 0, 30 * SECOND, &[])?;
    assert_eq!(
        wordless_tail(&nothing, Some(&next), MediaTime::from_micros(0), &samples)?,
        Some(range(0, 25 * SECOND)?)
    );
    Ok(())
}

/// The merge reports a tail less what another chunk's kept segments cover:
/// the second chunk wrote nothing after 28 s, and the first chunk's last
/// segment, from 24 to 28 s, covers its start.
#[test]
fn the_merge_reports_a_tail_less_what_kept_segments_cover() -> TestResult {
    let first = answered(
        0,
        0,
        30 * SECOND,
        &[
            (0, 12_000, "opening words"),
            (12_000, 24_000, "more of them"),
            (24_000, 28_000, "and the last"),
        ],
    )?;
    let second = answered(1, 25 * SECOND, 55 * SECOND, &[])?;
    let third = next_at(2, 50 * SECOND)?;
    let samples = pcm(30 * SECOND, AUDIBLE)?;
    let second_tail = wordless_tail(
        &second,
        Some(&third),
        MediaTime::from_micros(25 * SECOND),
        &samples,
    )?;
    assert_eq!(second_tail, Some(range(25 * SECOND, 50 * SECOND)?));
    let audible = audible_tail(
        &second,
        ChunkPlan::R0.overlap_us(),
        MediaTime::from_micros(25 * SECOND),
        &samples,
    );
    let chunks = [
        first.into_parts().0,
        second
            .with_wordless_tail(&audible, Some(&third), range(0, SOURCE_END)?)
            .into_parts()
            .0,
    ];
    let merged = merge_chunks(&chunks);
    assert_eq!(merged.wordless, vec![range(28 * SECOND, 50 * SECOND)?]);
    assert_eq!(merged.unplaced, []);
    Ok(())
}

/// A tail read back from a checkpoint is cut to the chunk's window and the
/// source, as a stored revision's limits are, and one with nothing left is
/// dropped.
#[test]
fn a_stored_tail_is_cut_to_the_chunk_and_the_source() -> TestResult {
    let last = answered(2, 50 * SECOND, SOURCE_END, &[(0, 5_000, "short")])?;
    let beyond = TimeRange::new(
        MediaTime::from_micros(60 * SECOND),
        MediaTime::from_micros(90 * SECOND),
    )?;
    let cut = last
        .clone()
        .with_wordless_tail(&[beyond], None, range(0, SOURCE_END)?);
    assert_eq!(cut.wordless(), Some(range(60 * SECOND, SOURCE_END)?));
    let outside = range(81 * SECOND, 90 * SECOND)?;
    let dropped = last.with_wordless_tail(&[outside], None, range(0, SOURCE_END)?);
    assert_eq!(dropped.wordless(), None);
    Ok(())
}

/// One answer serves two runs (ADR 0033, D5): the same window can be one
/// run's middle chunk and another run's last. Its audio is judged once, and
/// each run takes what only this chunk hears in it: up to the next window's
/// start in the first, to the end of its audio in the second.
#[test]
fn one_judged_answer_gives_each_run_the_tail_only_its_chunk_hears() -> TestResult {
    let answer = answered(0, 0, 30 * SECOND, &[(0, 10_000, "and then a long quiet")])?;
    let audible = audible_tail(
        &answer,
        ChunkPlan::R0.overlap_us(),
        MediaTime::from_micros(0),
        &pcm(30 * SECOND, AUDIBLE)?,
    );
    assert_eq!(
        audible,
        vec![
            range(10 * SECOND, 25 * SECOND)?,
            range(25 * SECOND, 30 * SECOND)?
        ]
    );
    let next = next_at(1, 25 * SECOND)?;
    let source = range(0, SOURCE_END)?;
    let middle = answer
        .clone()
        .with_wordless_tail(&audible, Some(&next), source);
    assert_eq!(middle.wordless(), Some(range(10 * SECOND, 25 * SECOND)?));
    let last = answer.with_wordless_tail(&audible, None, source);
    assert_eq!(last.wordless(), Some(range(10 * SECOND, 30 * SECOND)?));
    Ok(())
}

/// Where only the overlap with the next window is audible, a middle chunk
/// has no tail (the next chunk hears it), and a last chunk has the overlap.
#[test]
fn an_audible_overlap_is_a_tail_only_for_the_last_chunk() -> TestResult {
    let answer = answered(
        0,
        0,
        30 * SECOND,
        &[(0, 10_000, "then quiet, then a noise")],
    )?;
    let mut samples = pcm(25 * SECOND, 0)?;
    samples.extend(pcm(5 * SECOND, AUDIBLE)?);
    let next = next_at(1, 25 * SECOND)?;
    assert_eq!(
        wordless_tail(&answer, Some(&next), MediaTime::from_micros(0), &samples)?,
        None
    );
    assert_eq!(
        wordless_tail(&answer, None, MediaTime::from_micros(0), &samples)?,
        Some(range(25 * SECOND, 30 * SECOND)?)
    );
    Ok(())
}

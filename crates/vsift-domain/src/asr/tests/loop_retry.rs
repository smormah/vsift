//! Decoding profiles `r0-v2` (#678) and `r0-v3` (story Q25): which chunks are
//! decoded again, which answer a chunk keeps, and what it reports as lost.

use super::{Built, SECOND, TestResult, chunk, output, provider_segment, range};
use crate::asr::{
    ChunkLoops, LoopRetryVerdict, ProviderSegment, ValidatedChunk, merge_chunks,
    validate_chunk_output,
};

const LOOPED: &str = "we are going to win this";

/// One chunk's answer from `(start ms, end ms, words)` segments.
fn answer(segments: &[(u64, u64, &str)]) -> Built<ValidatedChunk> {
    let planned = chunk(0, 0, 30 * SECOND)?;
    let segments = segments
        .iter()
        .map(|(start, end, words)| provider_segment(*start, *end, words))
        .collect::<Built<Vec<ProviderSegment>>>()?;
    Ok(validate_chunk_output(
        &planned,
        range(0, 30 * SECOND)?,
        range(0, 60 * SECOND)?,
        output(segments),
    )?)
}

/// The rally shape: speech, then one sentence written four times a second
/// apart over 10 to 14 s, then speech.
fn looped_first_answer() -> Built<ValidatedChunk> {
    answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (10_000, 11_000, LOOPED),
        (11_000, 12_000, LOOPED),
        (12_000, 13_000, LOOPED),
        (13_000, 14_000, LOOPED),
        (20_000, 24_000, "and that is why we are here"),
    ])
}

#[test]
fn a_chunk_without_a_loop_is_decoded_once() -> TestResult {
    // A sentence said twice is speech, not a loop (the reading rule's line).
    let first = answer(&[
        (0, 3_000, "the deploy failed at nine"),
        (3_000, 6_000, "the deploy failed at nine"),
        (6_000, 9_000, "so we rolled it back"),
    ])?;
    let loops = ChunkLoops::of(&first);
    assert!(!loops.calls_for_a_retry());
    assert_eq!(loops.flagged_words(), 0);
    assert_eq!(loops.judge(&first), LoopRetryVerdict::KeepFirst);
    Ok(())
}

#[test]
fn both_shapes_of_loop_call_for_a_retry_and_count_their_words() -> TestResult {
    let repeated = ChunkLoops::of(&looped_first_answer()?);
    assert!(repeated.calls_for_a_retry());
    assert_eq!(repeated.flagged_words(), 4 * 6);
    // Rule (b): one segment that loops on its own word.
    let word_loop = ChunkLoops::of(&answer(&[
        (0, 3_000, "a sentence before the noise"),
        (
            3_000,
            9_000,
            "yeah yeah yeah yeah yeah yeah yeah yeah yeah yeah",
        ),
    ])?);
    assert!(word_loop.calls_for_a_retry());
    assert_eq!(word_loop.flagged_words(), 10);
    Ok(())
}

/// Rule 1 of the first `r0-v2` is dropped (the planner's ruling of
/// 2026-12-06): new unflagged words over the loop can be wrong-language
/// nonsense that reads as complete, so the first answer stands, flagged.
#[test]
fn a_second_answer_with_fewer_flagged_words_and_text_over_the_loop_is_not_kept() -> TestResult {
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let second = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (10_000, 14_000, "we are going to win this state in november"),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    assert_eq!(ChunkLoops::of(&second).flagged_words(), 0);
    assert_eq!(loops.judge(&second), LoopRetryVerdict::KeepFirst);
    Ok(())
}

#[test]
fn a_second_answer_that_only_drops_the_loop_is_kept_with_the_loop_as_a_gap() -> TestResult {
    // No flagged word and nothing over 10 to 14 s: the second answer is kept,
    // and the loop's stretch, and only it, becomes a gap, so it is never read
    // as complete coverage of the noise.
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let second = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    assert_eq!(loops.judge(&second), LoopRetryVerdict::KeepRetryWithGap);
    assert_eq!(
        loops.flagged_stretches(),
        vec![range(10 * SECOND, 14 * SECOND)?]
    );
    Ok(())
}

#[test]
fn a_second_answer_with_words_only_beside_the_loop_is_kept_with_the_loop_as_a_gap() -> TestResult {
    // New text outside 10 to 14 s does not cover the loop: that stretch is the
    // gap, and the new text is kept.
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let second = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (5_000, 9_000, "it is good to be back in california"),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    assert_eq!(loops.judge(&second), LoopRetryVerdict::KeepRetryWithGap);
    Ok(())
}

#[test]
fn a_second_answer_with_a_smaller_loop_and_nothing_over_the_first_is_not_kept() -> TestResult {
    // Fewer flagged words and nothing over 10 to 14 s, but a loop of its own
    // elsewhere: a flagged word, so the gap rule does not hold and the first
    // answer stands.
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let second = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (15_000, 16_000, "four more years"),
        (16_000, 17_000, "four more years"),
        (17_000, 18_000, "four more years"),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    assert!(ChunkLoops::of(&second).flagged_words() < loops.flagged_words());
    assert_eq!(loops.judge(&second), LoopRetryVerdict::KeepFirst);
    Ok(())
}

#[test]
fn the_gap_of_a_dropped_loop_is_unplaced_and_cut_to_the_window() -> TestResult {
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let second = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    let source = range(0, 60 * SECOND)?;
    let kept = second
        .clone()
        .with_dropped_loop(&loops.flagged_stretches(), source);
    assert_eq!(kept.unplaced(), [range(10 * SECOND, 14 * SECOND)?]);
    // The rest of the chunk keeps the second answer's segments.
    assert_eq!(kept.segments(), second.segments());
    // A stretch from a stored checkpoint is cut to the chunk's window (0 to
    // 30 s) and the source; one with nothing left is dropped.
    let stored = [
        range(25 * SECOND, 40 * SECOND)?,
        range(45 * SECOND, 50 * SECOND)?,
    ];
    let cut = second.with_dropped_loop(&stored, source);
    assert_eq!(cut.unplaced(), [range(25 * SECOND, 30 * SECOND)?]);
    Ok(())
}

#[test]
fn a_second_answer_whose_only_text_over_the_loop_is_another_loop_is_not_kept() -> TestResult {
    // Fewer flagged words (three short copies) over the stretch: words over
    // the loop, and flagged ones, so the first answer stands.
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let second = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (10_000, 11_000, "four more years"),
        (11_000, 12_000, "four more years"),
        (12_000, 13_000, "four more years"),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    assert!(ChunkLoops::of(&second).flagged_words() < loops.flagged_words());
    assert_eq!(loops.judge(&second), LoopRetryVerdict::KeepFirst);
    Ok(())
}

#[test]
fn a_second_answer_with_as_many_flagged_words_is_not_kept() -> TestResult {
    // Text over the loop, but the same loop again beside it: not fewer.
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let second = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (9_000, 10_500, "here we go"),
        (10_500, 11_500, LOOPED),
        (11_500, 12_500, LOOPED),
        (12_500, 13_500, LOOPED),
        (13_500, 14_500, LOOPED),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    assert_eq!(
        ChunkLoops::of(&second).flagged_words(),
        loops.flagged_words()
    );
    assert_eq!(loops.judge(&second), LoopRetryVerdict::KeepFirst);
    Ok(())
}

#[test]
fn the_gap_of_a_dropped_loop_survives_the_merge() -> TestResult {
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let kept = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (20_000, 24_000, "and that is why we are here"),
    ])?
    .with_dropped_loop(&loops.flagged_stretches(), range(0, 60 * SECOND)?);
    let (segments, _, _) = kept.into_parts();
    let merged = merge_chunks(&[segments]);
    assert_eq!(merged.unplaced, [range(10 * SECOND, 14 * SECOND)?]);
    assert_eq!(merged.segments.len(), 2);
    Ok(())
}

#[test]
fn a_kept_second_answer_reports_every_stretch_only_the_first_had_words_for() -> TestResult {
    let loops = ChunkLoops::of(&looped_first_answer()?);
    // The sentence at 0 to 4 s is gone, and the one at 20 to 24 s ends early.
    let second = answer(&[(20_000, 22_000, "and that is why")])?;
    assert_eq!(loops.judge(&second), LoopRetryVerdict::KeepRetryWithGap);
    assert_eq!(
        loops.stretches_lost_to(&second),
        vec![
            range(0, 4 * SECOND)?,
            range(10 * SECOND, 14 * SECOND)?,
            range(22 * SECOND, 24 * SECOND)?,
        ]
    );
    // A second answer that has words wherever the first had, and more, loses
    // the loop's stretch only.
    let second = answer(&[
        (
            0,
            9_000,
            "thank you all for coming out tonight it is good to be back",
        ),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    assert_eq!(
        loops.stretches_lost_to(&second),
        vec![range(10 * SECOND, 14 * SECOND)?]
    );
    // Nothing but a sound mark is not words.
    let second = answer(&[(0, 4_000, "\u{266a}"), (20_000, 24_000, "and that is why")])?;
    assert_eq!(
        loops.stretches_lost_to(&second),
        vec![range(0, 4 * SECOND)?, range(10 * SECOND, 14 * SECOND)?]
    );
    Ok(())
}

#[test]
fn a_loop_is_unheard_only_when_the_guarded_answer_has_no_words_over_it() -> TestResult {
    let loops = ChunkLoops::of(&looped_first_answer()?);
    assert!(loops.is_unheard_by(&answer(&[])?));
    // Words beside the loop, and a sound mark over it, are not words over it.
    assert!(loops.is_unheard_by(&answer(&[
        (0, 10_000, "thank you all for coming out tonight"),
        (10_000, 14_000, "\u{266a}"),
        (14_000, 24_000, "and that is why we are here"),
    ])?));
    // One word over any part of it is.
    assert!(!loops.is_unheard_by(&answer(&[(13_500, 15_000, "yes")])?));
    assert!(!loops.is_unheard_by(&looped_first_answer()?));
    // So are words the rules rejected there: a segment from 12 s that runs on
    // ten seconds past the chunk's audio is in no segment, only unplaced.
    let rejected = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (12_000, 40_000, "we are going to win"),
    ])?;
    assert_eq!(rejected.segments().len(), 1);
    assert_ne!(rejected.unplaced(), []);
    assert!(!loops.is_unheard_by(&rejected));
    // An answer without a loop has nothing to drop.
    let speech = answer(&[(0, 4_000, "thank you all for coming out tonight")])?;
    assert!(!ChunkLoops::of(&speech).is_unheard_by(&answer(&[])?));
    Ok(())
}

#[test]
fn dropping_a_loop_takes_its_segments_and_leaves_the_others() -> TestResult {
    let first = looped_first_answer()?;
    let loops = ChunkLoops::of(&first);
    let source = range(0, 60 * SECOND)?;
    let dropped = first
        .clone()
        .with_dropped_loop(&loops.flagged_stretches(), source);
    let texts: Vec<&str> = dropped
        .segments()
        .iter()
        .map(|segment| segment.text().text())
        .collect();
    assert_eq!(
        texts,
        [
            "thank you all for coming out tonight",
            "and that is why we are here"
        ]
    );
    assert_eq!(dropped.unplaced(), [range(10 * SECOND, 14 * SECOND)?]);
    // No stretch means no loop was dropped: it stays, to be flagged when read.
    assert_eq!(first.clone().with_dropped_loop(&[], source), first);
    Ok(())
}

#[test]
fn a_loop_whose_gap_cannot_be_recorded_stays() -> TestResult {
    let first = looped_first_answer()?;
    let stretches = ChunkLoops::of(&first).flagged_stretches();
    // The source and the chunk's window (0 to 30 s) share no time, so there is
    // nowhere a gap may lie.
    let elsewhere = range(40 * SECOND, 60 * SECOND)?;
    assert_eq!(
        first.clone().with_dropped_loop(&stretches, elsewhere),
        first
    );
    // A stored stretch with nothing left inside the window is no gap either.
    let outside = [range(45 * SECOND, 50 * SECOND)?];
    let source = range(0, 60 * SECOND)?;
    assert_eq!(first.clone().with_dropped_loop(&outside, source), first);
    Ok(())
}

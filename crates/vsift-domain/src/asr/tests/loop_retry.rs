//! Decoding profile `r0-v2` (#678): which chunks are decoded once more, and
//! which of the two answers a chunk keeps.

use super::{Built, SECOND, TestResult, chunk, output, provider_segment, range};
use crate::asr::{
    ChunkLoops, LoopRetryVerdict, ProviderSegment, ValidatedChunk, validate_chunk_output,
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

#[test]
fn a_second_answer_with_fewer_flagged_words_and_text_over_the_loop_is_kept() -> TestResult {
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let second = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (10_000, 14_000, "we are going to win this state in november"),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    assert_eq!(loops.judge(&second), LoopRetryVerdict::KeepRetry);
    Ok(())
}

#[test]
fn a_second_answer_that_only_drops_the_loop_is_not_kept() -> TestResult {
    // Fewer flagged words (none), but nothing over 10 to 14 s: the loop would
    // be replaced by nothing, read as complete coverage of the noise.
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let second = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    assert_eq!(loops.judge(&second), LoopRetryVerdict::KeepFirst);
    Ok(())
}

#[test]
fn a_second_answer_whose_only_text_over_the_loop_is_another_loop_is_not_kept() -> TestResult {
    // Fewer flagged words (three short copies), but every segment over the
    // stretch is itself flagged: no text that a reader is not asked to check.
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
fn a_second_answer_with_text_only_beside_the_loop_is_not_kept() -> TestResult {
    // Fewer flagged words, and new text, but outside 10 to 14 s.
    let loops = ChunkLoops::of(&looped_first_answer()?);
    let second = answer(&[
        (0, 4_000, "thank you all for coming out tonight"),
        (5_000, 9_000, "it is good to be back in california"),
        (20_000, 24_000, "and that is why we are here"),
    ])?;
    assert_eq!(loops.judge(&second), LoopRetryVerdict::KeepFirst);
    Ok(())
}

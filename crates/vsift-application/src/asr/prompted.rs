//! One more decoding of each chunk with the person's terms as the prompt
//! (ADR 0040, the note of 2026-12-30; L-328).
//!
//! The prompt can make the recogniser leave out speech, so the answer without
//! it comes first and stands unless the prompted one lost none of its words.
//! [`vsift_domain::ValidatedChunk::prompted_in_place_of`] decides; this module
//! asks. It holds for a chunk's first answer and for one decoded again in the
//! run's language alike.

use vsift_domain::{PlannedChunk, SpokenLanguage, TimeRange, validate_chunk_output};

use super::{
    AsrCancellation, AsrFailure, AsrStage, ChunkWork, KeptAnswer, SpeechAudioSource, SpeechPcm,
    SpeechRecognizer, language::unless_cancelled, stop_if_cancelled,
};

/// The chunk's answer with the terms as the prompt, when it may take the place
/// of `base`, the answer the chunk keeps without them; `None` when `base`
/// stands.
///
/// In a run without terms nothing is asked. Nor is it for a base that a prompt
/// cannot improve
/// ([`vsift_domain::ValidatedChunk::can_be_improved_by_a_prompt`]): one
/// without words, or with a loop or a recorded gap.
///
/// Asking can only improve the chunk, so an answer the rules refuse, or a
/// recognizer error, leaves `base` standing and does not fail the run. A
/// cancellation still ends it.
pub(super) async fn improved_by_the_terms<A, R, C>(
    chunk: &PlannedChunk,
    audio: TimeRange,
    pcm: &SpeechPcm,
    work: ChunkWork<'_, A, R, C>,
    language: Option<SpokenLanguage>,
    base: &KeptAnswer,
) -> Result<Option<KeptAnswer>, AsrFailure>
where
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
{
    if work.terms.is_none() || !base.validated.can_be_improved_by_a_prompt() {
        return Ok(None);
    }
    stop_if_cancelled(work.cancellation, AsrStage::Recognition)?;
    let answered = work
        .recognizer
        .recognize_prompted(chunk, pcm, language)
        .await;
    let Some(output) = unless_cancelled(answered)?.flatten() else {
        return Ok(None);
    };
    let raw = output.clone();
    Ok(validate_chunk_output(chunk, audio, work.bounds, output)
        .ok()
        .and_then(|prompted| {
            prompted.prompted_in_place_of(&base.validated, work.bounds, work.overlap_us)
        })
        .map(|kept| KeptAnswer::as_is(kept, raw)))
}

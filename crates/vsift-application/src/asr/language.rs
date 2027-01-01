//! One language per run: what a run asks the recognizer about a chunk that was
//! heard in another language (decoding profile `r0-v3`, story Q23, #539).
//!
//! [`vsift_domain::RunLanguage`] decides; this module asks. A chunk is first
//! recognised as before. When the domain needs to know how sure the recognizer
//! was of the language it named, or wants the chunk in the run's language, the
//! chunk's audio is decoded again (none is kept in memory between chunks) and
//! the recognizer is asked once more. Both answers are kept in the chunk's
//! checkpoint before anything that depends on them is published.
//!
//! Asking can only improve a chunk, so a recognizer that cannot answer does not
//! fail the run: the first answer stands, and a reader is told that its
//! language is in doubt. A cancellation still ends the run.

use vsift_domain::{
    ChunkLanguage, DecodedAgain, DetectionReading, LanguageCheck, LanguageStep, PlannedChunk,
    ReplacingAnswer, RunLanguage, SpokenLanguage, TimeRange, ValidatedChunk, audible_tail,
    validate_chunk_output,
};

use super::{
    AsrCancellation, AsrFailure, AsrFailureReason, AsrStage, ChunkResult, ChunkWork, DecodingPass,
    SpeechAudioSource, SpeechPcm, SpeechRecognitionError, SpeechRecognizer, improved_by_the_terms,
    retried_after_a_loop, stop_if_cancelled,
};

/// A chunk whose text was published before its language could be judged: its
/// record is completed once it can ([`vsift_domain::LanguageStep::TextStands`]).
pub(super) struct Unjudged {
    pub(super) position: usize,
    pub(super) reading: Option<DetectionReading>,
    pub(super) kept: ValidatedChunk,
}

impl Unjudged {
    /// What the run makes of the chunk's language, now that `language` can
    /// judge it.
    pub(super) fn judged(&self, language: &RunLanguage) -> Option<ChunkLanguage> {
        language.record(self.position, self.reading, None, &self.kept)
    }
}

/// The chunk a run has to ask the recognizer about before it can go on.
pub(super) struct Question<'k> {
    pub(super) position: usize,
    pub(super) chunk: &'k PlannedChunk,
    pub(super) result: &'k ChunkResult,
    pub(super) reading: Option<DetectionReading>,
    pub(super) language: &'k RunLanguage,
}

/// Asks what `question` needs: how sure the recognizer was, unless that is
/// known, and then, when the domain wants it, the chunk in the run's language.
pub(super) async fn ask<A, R, C>(
    question: Question<'_>,
    work: ChunkWork<'_, A, R, C>,
) -> Result<LanguageCheck, AsrFailure>
where
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
{
    let unasked = LanguageCheck {
        reading: question.reading.unwrap_or(DetectionReading::Unreadable),
        again: None,
    };
    let Question {
        position,
        chunk,
        language,
        ..
    } = question;
    // Only a transcribed chunk has a language to ask about.
    let (ChunkResult::Transcribed { audio, validated }, Some(heard)) =
        (question.result, language.heard_as(position))
    else {
        return Ok(unasked);
    };
    stop_if_cancelled(work.cancellation, AsrStage::AudioExtraction)?;
    let pcm = work
        .audio
        .speech_pcm(chunk)
        .await
        .map_err(|error| AsrFailure::at(AsrStage::AudioExtraction, error.into()))?;
    let reading = match question.reading {
        Some(reading) => reading,
        None => how_sure(chunk, &pcm, heard, work).await?,
    };
    let again = match language.step(position, Some(reading)) {
        LanguageStep::DecodeAgain(wanted) => Some(DecodedAgain {
            language: wanted,
            answer: decoded_in(wanted, chunk, *audio, validated, &pcm, work).await?,
        }),
        LanguageStep::Stands
        | LanguageStep::TextStands
        | LanguageStep::Waits
        | LanguageStep::NeedsProbability => None,
    };
    Ok(LanguageCheck { reading, again })
}

/// How sure the recognizer was of the language it named for `chunk`.
pub(super) async fn how_sure<A, R, C>(
    chunk: &PlannedChunk,
    pcm: &SpeechPcm,
    heard: SpokenLanguage,
    work: ChunkWork<'_, A, R, C>,
) -> Result<DetectionReading, AsrFailure>
where
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
{
    stop_if_cancelled(work.cancellation, AsrStage::Recognition)?;
    unless_cancelled(work.recognizer.language_reading(chunk, pcm, heard).await)
        .map(|reading| reading.unwrap_or(DetectionReading::Unreadable))
}

/// The chunk decoded in `wanted`, once more after a loop and once more with the
/// person's terms as any chunk is, when that answer can take the place of
/// `first`. A prompted answer that cannot take it leaves the one without the
/// prompt to.
async fn decoded_in<A, R, C>(
    wanted: SpokenLanguage,
    chunk: &PlannedChunk,
    audio: TimeRange,
    first: &ValidatedChunk,
    pcm: &SpeechPcm,
    work: ChunkWork<'_, A, R, C>,
) -> Result<Option<ReplacingAnswer>, AsrFailure>
where
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
{
    stop_if_cancelled(work.cancellation, AsrStage::Recognition)?;
    let answered = work
        .recognizer
        .recognize_in(chunk, pcm, wanted, DecodingPass::First)
        .await;
    let Some(output) = unless_cancelled(answered)?.flatten() else {
        return Ok(None);
    };
    let raw = output.clone();
    let Ok(validated) = validate_chunk_output(chunk, audio, work.bounds, output) else {
        return Ok(None);
    };
    let base = Box::pin(retried_after_a_loop(
        chunk,
        audio,
        pcm,
        work,
        Some(wanted),
        validated,
        raw,
    ))
    .await?;
    let prompted = Box::pin(improved_by_the_terms(
        chunk,
        audio,
        pcm,
        work,
        Some(wanted),
        &base,
    ))
    .await?;
    Ok(prompted.into_iter().chain([base]).find_map(|kept| {
        let audible_tail = audible_tail(
            &kept.validated,
            work.overlap_us,
            pcm.actual_start,
            &pcm.samples,
        );
        kept.validated
            .in_place_of(first, work.bounds)
            .map(|_| ReplacingAnswer {
                output: kept.raw,
                dropped_loop: kept.dropped_loop,
                audible_tail,
            })
    }))
}

/// `answer` in place of `first`, by the rules it was kept under: the same for a
/// run that has just heard it and one that reads it from a checkpoint. `None`
/// for one the rules refuse, which only a damaged checkpoint can hold.
pub(super) fn replaced(
    chunk: &PlannedChunk,
    next: Option<&PlannedChunk>,
    audio: TimeRange,
    bounds: TimeRange,
    first: &ValidatedChunk,
    answer: &ReplacingAnswer,
) -> Option<ValidatedChunk> {
    validate_chunk_output(chunk, audio, bounds, answer.output.clone())
        .ok()?
        .with_dropped_loop(&answer.dropped_loop, bounds)?
        .in_place_of(first, bounds)
        .map(|kept| kept.with_wordless_tail(&answer.audible_tail, next, bounds))
}

/// The recognizer's answer, `None` when it failed to give one; an error only
/// when it was cancelled.
pub(super) fn unless_cancelled<T>(
    answer: Result<T, SpeechRecognitionError>,
) -> Result<Option<T>, AsrFailure> {
    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(SpeechRecognitionError::Cancelled) => Err(AsrFailure::at(
            AsrStage::Recognition,
            AsrFailureReason::Cancelled,
        )),
        Err(_) => Ok(None),
    }
}

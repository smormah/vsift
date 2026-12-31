//! Local speech recognition over a range of one source segment.
//!
//! [`transcribe_range`] drives two ports chunk by chunk: a
//! [`SpeechAudioSource`] that decodes bounded PCM for a planned chunk and a
//! [`SpeechRecognizer`] that turns it into bounded provider output. Every
//! decision about that output (validation, silence, seams) is the domain's;
//! this module sequences the stages, checks the recognizer's identity before
//! and after the run so output from two different models is never mixed, and
//! stops at the first typed failure without producing anything. A chunk whose
//! answer is unusable is not such a failure: it is a recorded gap, and the run
//! fails only when most of the chunks the recognizer answered are
//! ([`unusable_chunks_end_the_run`], #353). Only a model
//! identified as a reviewed pinned profile may run (maintainer decision D5).
//! [`build_asr_revision`] then identifies the result as a transcript revision,
//! splicing it into the revision it supersedes when the run covered only part
//! of the source (decision D3, ADR 0017).

use std::{
    collections::VecDeque,
    error::Error,
    fmt,
    future::{Future, poll_fn},
    num::NonZeroU16,
    num::NonZeroU32,
    pin::pin,
    task::Poll,
    time::Duration,
};

use vsift_domain::{
    AsrChunkOutcome, AsrChunkRecord, AsrDecodingProfile, AsrModel, AsrModelProfile,
    AsrProviderBuild, AsrRun, AsrRunParts, CarriedFrom, CheckpointOutcome, ChunkCheckpoint,
    ChunkLanguage, ChunkLoops, ChunkPlan, ChunkPlanError, DecodedAgain, DetectionReading,
    EarlierTextRule, FirstHearing, GivenLanguage, InheritedRevision, LanguageCheck, LanguageStep,
    LanguageTag, LoopRetryVerdict, MediaTime, MergedSegment, PlannedChunk, ProgressStage,
    ProgressUpdate, PromptTerms, ProviderChunkOutput, ProviderOutputError, RecognitionKey,
    RunLanguage, SegmentOrigin, SessionId, SourceId, SourceSegment, SpokenLanguage, TimeRange,
    TranscriptProvenance, TranscriptRevision, TranscriptRevisionError, TranscriptRevisionId,
    TranscriptRevisionParts, TranscriptSegment, TranscriptSegmentParts, TranscriptWarningKind,
    TranscriptWarnings, ValidatedChunk, audible_tail, decoded_audio_range,
    is_below_recognition_floor, is_silent_pcm, merge_chunks, plan_chunks, settled_merge,
    unusable_chunks_end_the_run, validate_chunk_output,
};

use crate::{
    TranscriptBuildError,
    job::{CheckpointRead, ChunkCheckpoints, NoCheckpoints},
    transcript::{derived_identity, person_lines, transcript_segment_id},
};

mod language;
mod prompted;

use language::{Question, Unjudged, ask, how_sure, replaced};
use prompted::improved_by_the_terms;

/// Decoded mono 16 kHz signed 16-bit speech for one planned chunk.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpeechPcm {
    /// Observed source time of the first decoded sample.
    ///
    /// This, not the requested window start, anchors provider times: a codec
    /// may start a stream late or decode from an earlier frame boundary.
    pub actual_start: MediaTime,
    /// Samples in time order.
    pub samples: Vec<i16>,
}

/// Why speech audio for a chunk could not be decoded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpeechAudioError {
    /// No sample was decoded in the window; the chunk is a gap with no audio.
    NoAudio,
    /// The selected audio stream is absent or cannot be decoded.
    Unavailable,
    /// Admission capacity was unavailable.
    Busy,
    /// Decoding exceeded its deadline.
    Deadline,
    /// Decoding was cancelled.
    Cancelled,
    /// Decoded output exceeded a bound.
    ResourceLimit,
    /// The decoder could not run or its output could not be read.
    Io,
}

impl fmt::Display for SpeechAudioError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NoAudio => "no speech audio was decoded in the window",
            Self::Unavailable => "speech audio stream is unavailable",
            Self::Busy => "speech audio admission is busy",
            Self::Deadline => "speech audio decoding exceeded its deadline",
            Self::Cancelled => "speech audio decoding was cancelled",
            Self::ResourceLimit => "speech audio exceeded its bound",
            Self::Io => "speech audio could not be decoded",
        })
    }
}

impl Error for SpeechAudioError {}

/// Port that decodes bounded speech PCM for one planned chunk.
///
/// An adapter returns what the stream holds in the window and never pads it:
/// how little audio is still worth recognising is the domain's rule, applied
/// by [`transcribe_range`].
pub trait SpeechAudioSource: Send + Sync {
    /// Decodes at most the chunk's window of the selected audio stream.
    ///
    /// [`transcribe_range`] never asks for a window shorter than
    /// [`MIN_RECOGNITION_MICROS`](vsift_domain::MIN_RECOGNITION_MICROS)
    /// (100 ms). An adapter still refuses a window whose length rounds to no
    /// sample (31 microseconds or less), with
    /// [`SpeechAudioError::Unavailable`], and never passes one on: a media
    /// tool takes such a length for no limit at all and answers with seconds
    /// of audio (#332).
    fn speech_pcm(
        &self,
        chunk: &PlannedChunk,
    ) -> impl Future<Output = Result<SpeechPcm, SpeechAudioError>> + Send;
}

/// Why a recognizer could not describe a chunk or itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpeechRecognitionError {
    /// The model file is missing or unreadable.
    ModelUnavailable,
    /// Admission capacity was unavailable.
    Busy,
    /// Recognition exceeded its deadline.
    Deadline,
    /// Recognition was cancelled.
    Cancelled,
    /// Provider output exceeded a bound.
    ResourceLimit,
    /// The provider exited unsuccessfully.
    ProviderFailed,
    /// The provider's output could not be parsed as its documented format.
    UnparseableOutput,
    /// The provider ended abnormally (a signal, or an operating-system crash
    /// status) rather than exiting; exhausted memory is the usual cause.
    AbnormalTermination,
    /// The private work directory, or a chunk file in it, could not be used.
    Workspace,
    /// The provider could not be started or identified.
    Io,
}

impl fmt::Display for SpeechRecognitionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::ModelUnavailable => "speech model is unavailable",
            Self::Busy => "speech recognition admission is busy",
            Self::Deadline => "speech recognition exceeded its deadline",
            Self::Cancelled => "speech recognition was cancelled",
            Self::ResourceLimit => "speech recognition output exceeded its bound",
            Self::ProviderFailed => "speech recognizer failed",
            Self::UnparseableOutput => "speech recognizer output is unparseable",
            Self::AbnormalTermination => "speech recognizer terminated abnormally",
            Self::Workspace => "speech recognition work directory could not be used",
            Self::Io => "speech recognizer could not run",
        })
    }
}

impl Error for SpeechRecognitionError {}

/// Exactly what would recognize speech: provider build, model and settings.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecognizerIdentity {
    /// Provider build.
    pub provider: AsrProviderBuild,
    /// Model file identity.
    pub model: AsrModel,
    /// Decoding settings.
    pub decoding: AsrDecodingProfile,
    /// Recognizer threads.
    pub threads: NonZeroU16,
    /// The person's terms (ADR 0040), if any: each chunk is decoded once more
    /// with them as its prompt ([`SpeechRecognizer::recognize_prompted`]).
    /// They change what the recogniser writes, so they are part of what
    /// recognises: the recognition and seed keys and the revision identity
    /// bind them when present, and a run records them.
    pub prompt_terms: Option<PromptTerms>,
    /// The language a person gave for the run (`--language`), if any: every
    /// chunk heard as another one is decoded again in it (story Q23). Bound
    /// and recorded as the terms are.
    pub given_language: Option<GivenLanguage>,
}

/// Which decoding of a chunk a recognizer is asked for in a named language.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecodingPass {
    /// The recognizer's usual setting ([`SpeechRecognizer::recognize`]).
    First,
    /// Its second setting, after an answer that holds a suspected loop
    /// ([`SpeechRecognizer::recognize_again`]).
    AfterALoop,
}

/// Port that recognizes speech in one chunk's PCM.
pub trait SpeechRecognizer: Send + Sync {
    /// Identifies the provider build and model as they are now, from their bytes.
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send;

    /// Recognizes `pcm` and returns the provider's bounded, parsed output.
    ///
    /// [`transcribe_range`] calls this only with audible audio of at least
    /// [`MIN_RECOGNITION_SAMPLES`](vsift_domain::MIN_RECOGNITION_SAMPLES)
    /// samples (100 ms): shorter or silent audio is recorded as a gap and
    /// never reaches an adapter.
    ///
    /// The output is structurally valid (bounded sizes, strict UTF-8 text) but
    /// not yet checked against the chunk; the use case applies the domain's
    /// output rules.
    fn recognize(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send;

    /// Recognizes `pcm` once more with the recognizer's second decoding
    /// setting, for a chunk whose first answer holds a suspected loop
    /// (decoding profile `r0-v2`, #678; [`ChunkLoops`] decides which answer
    /// is kept).
    ///
    /// `Ok(None)` means the recognizer has no second setting and the first
    /// answer stands. That is the default, so a recognizer a library host
    /// supplies, or a stand-in, is asked once per chunk as before; the
    /// whisper.cpp adapter overrides it.
    fn recognize_again(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<Option<ProviderChunkOutput>, SpeechRecognitionError>> + Send
    {
        let _ = (chunk, pcm);
        async { Ok(None) }
    }

    /// How sure the recognizer is that `pcm` is in `heard`, the language its
    /// first answer named (decoding profile `r0-v3`, story Q23).
    ///
    /// [`DetectionReading::Unreadable`] says it cannot tell, and is the
    /// default: such a recognizer's answers always stand unless a person gave
    /// the language.
    fn language_reading(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        heard: SpokenLanguage,
    ) -> impl Future<Output = Result<DetectionReading, SpeechRecognitionError>> + Send {
        let _ = (chunk, pcm, heard);
        async { Ok(DetectionReading::Unreadable) }
    }

    /// Recognizes `pcm` in `language` instead of the one the recognizer would
    /// name, with the setting `pass` names; nothing is translated.
    ///
    /// `Ok(None)` means the recognizer cannot be told a language, or has no
    /// second setting, and the answer it gave before stands. That is the
    /// default, as for [`Self::recognize_again`].
    fn recognize_in(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        language: SpokenLanguage,
        pass: DecodingPass,
    ) -> impl Future<Output = Result<Option<ProviderChunkOutput>, SpeechRecognitionError>> + Send
    {
        let _ = (chunk, pcm, language, pass);
        async { Ok(None) }
    }

    /// Recognizes `pcm` with the recognizer's usual setting and the person's
    /// terms as its prompt (ADR 0040), in `language`, or in the one it finds
    /// when that is `None`. Every other method answers without the prompt.
    ///
    /// Asked only in a run with terms, after the answer without the prompt,
    /// which stands unless this one lost none of its words
    /// ([`ValidatedChunk::prompted_in_place_of`], L-328).
    ///
    /// `Ok(None)` means the recognizer was given no terms or cannot take any,
    /// and the answer without them stands. That is the default, as for
    /// [`Self::recognize_again`].
    fn recognize_prompted(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        language: Option<SpokenLanguage>,
    ) -> impl Future<Output = Result<Option<ProviderChunkOutput>, SpeechRecognitionError>> + Send
    {
        let _ = (chunk, pcm, language);
        async { Ok(None) }
    }
}

/// Caller-controlled cancellation observed between stages.
pub trait AsrCancellation: Send + Sync {
    /// Whether the caller has asked the run to stop.
    fn is_cancelled(&self) -> bool;
}

/// The stage a local ASR run was in when it failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AsrStage {
    /// Checking the range and cutting it into chunks.
    Planning,
    /// Identifying the recognizer before or after the run.
    RecognizerIdentity,
    /// Decoding a chunk's speech audio.
    AudioExtraction,
    /// Running the recognizer on a chunk.
    Recognition,
    /// Checking a chunk's provider output against its audio.
    OutputValidation,
    /// Assembling the run's provenance.
    Assembly,
}

impl AsrStage {
    /// Stable machine-readable identifier.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Planning => "planning",
            Self::RecognizerIdentity => "recognizer_identity",
            Self::AudioExtraction => "audio_extraction",
            Self::Recognition => "recognition",
            Self::OutputValidation => "output_validation",
            Self::Assembly => "assembly",
        }
    }
}

/// Why a local ASR run failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AsrFailureReason {
    /// The range lies outside the source segment.
    InvalidRange,
    /// The range needs more chunks than one run may plan.
    TooManyChunks,
    /// The provider build, model or settings differ from those expected, or
    /// changed during the run; output from two models is never mixed.
    ModelChanged,
    /// The model file is missing or unreadable.
    ModelUnavailable,
    /// The model is not a reviewed pinned profile, so it is not run (D5).
    UnpinnedModel,
    /// The caller cancelled the run.
    Cancelled,
    /// A stage exceeded its deadline.
    Deadline,
    /// Admission capacity was unavailable.
    Busy,
    /// A stage's output exceeded a bound.
    ResourceLimit,
    /// The selected audio stream is absent or cannot be decoded.
    AudioUnavailable,
    /// The recognizer exited unsuccessfully.
    ProviderFailed,
    /// The recognizer's output could not be parsed.
    UnparseableOutput,
    /// The recognizer's answers broke the domain's output rules for most of
    /// the chunks it answered ([`unusable_chunks_end_the_run`]), so it
    /// evidently did not describe this audio. One chunk that does is not this:
    /// it is a recorded gap ([`AsrChunkOutcome::Unusable`], #353).
    MalformedOutput(UnusableChunks),
    /// The recognizer ended abnormally, usually because memory ran out.
    AbnormalTermination,
    /// The private work directory could not be used.
    Workspace,
    /// A provider process could not run, or its output or the source copy
    /// could not be read.
    Io,
    /// The assembled run violated an invariant; an internal fault.
    InvalidRun(TranscriptRevisionError),
}

impl AsrFailureReason {
    /// Stable machine-readable identifier.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::InvalidRange => "invalid_range",
            Self::TooManyChunks => "too_many_chunks",
            Self::ModelChanged => "model_changed",
            Self::ModelUnavailable => "model_unavailable",
            Self::UnpinnedModel => "unpinned_model",
            Self::Cancelled => "cancelled",
            Self::Deadline => "deadline",
            Self::Busy => "busy",
            Self::ResourceLimit => "resource_limit",
            Self::AudioUnavailable => "audio_unavailable",
            Self::ProviderFailed => "provider_failed",
            Self::UnparseableOutput => "unparseable_output",
            Self::MalformedOutput(_) => "malformed_output",
            Self::AbnormalTermination => "abnormal_termination",
            Self::Workspace => "workspace",
            Self::Io => "io",
            Self::InvalidRun(_) => "invalid_run",
        }
    }

    /// Whether running the same job again can only fail the same way, so the
    /// job ends instead of staying resumable (#353).
    ///
    /// A recognizer whose answers are unusable for most chunks is such a case:
    /// the verdict of each chunk is kept in the job's checkpoints, the rules
    /// that judge an answer are deterministic, and the same audio is given to
    /// the same recognizer, so a resume reads the same verdicts and reaches the
    /// same failure. Saying the job is resumable would send the caller into a
    /// loop with no way out but the poison rule's three attempts. The same
    /// request, run again, starts a new epoch from nothing.
    #[must_use]
    pub const fn cannot_succeed_on_resume(self) -> bool {
        matches!(self, Self::MalformedOutput(_))
    }
}

/// One chunk whose recognised output could not be used, as a failure that
/// reports a run's unusable chunks names it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnusableChunk {
    /// Zero-based position of the chunk in the run's plan.
    pub index: u32,
    /// The chunk's planned source-time window.
    pub window: TimeRange,
    /// Why the recognizer's answer for it was refused.
    pub error: ProviderOutputError,
}

/// What a run that failed because most of its answered chunks were unusable
/// says about them: how many, out of how many, and the first.
///
/// The first is named because it is where a reader starts looking, in the
/// recording and in the transcript. It is the first in time, and its reason is
/// the reason the failure reports.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnusableChunks {
    /// Chunks whose answer was unusable when the run stopped.
    pub unusable: u32,
    /// Chunks the recognizer had answered when the run stopped, the unusable
    /// ones included. Chunks that were never given to it are not counted.
    pub answered: u32,
    /// Chunks in the run's plan, whether or not the run got to them.
    pub planned: u32,
    /// The first unusable chunk.
    pub first: UnusableChunk,
}

/// A typed local ASR failure: where it happened and why.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AsrFailure {
    /// Stage that failed.
    pub stage: AsrStage,
    /// Why it failed.
    pub reason: AsrFailureReason,
}

impl AsrFailure {
    pub(crate) const fn at(stage: AsrStage, reason: AsrFailureReason) -> Self {
        Self { stage, reason }
    }
}

impl fmt::Display for AsrFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "local ASR failed at {} ({})",
            self.stage.identifier(),
            self.reason.identifier()
        )
    }
}

impl Error for AsrFailure {}

impl From<SpeechAudioError> for AsrFailureReason {
    fn from(error: SpeechAudioError) -> Self {
        match error {
            SpeechAudioError::NoAudio | SpeechAudioError::Unavailable => Self::AudioUnavailable,
            SpeechAudioError::Busy => Self::Busy,
            SpeechAudioError::Deadline => Self::Deadline,
            SpeechAudioError::Cancelled => Self::Cancelled,
            SpeechAudioError::ResourceLimit => Self::ResourceLimit,
            SpeechAudioError::Io => Self::Io,
        }
    }
}

impl From<SpeechRecognitionError> for AsrFailureReason {
    fn from(error: SpeechRecognitionError) -> Self {
        match error {
            SpeechRecognitionError::ModelUnavailable => Self::ModelUnavailable,
            SpeechRecognitionError::Busy => Self::Busy,
            SpeechRecognitionError::Deadline => Self::Deadline,
            SpeechRecognitionError::Cancelled => Self::Cancelled,
            SpeechRecognitionError::ResourceLimit => Self::ResourceLimit,
            SpeechRecognitionError::ProviderFailed => Self::ProviderFailed,
            SpeechRecognitionError::UnparseableOutput => Self::UnparseableOutput,
            SpeechRecognitionError::AbnormalTermination => Self::AbnormalTermination,
            SpeechRecognitionError::Workspace => Self::Workspace,
            SpeechRecognitionError::Io => Self::Io,
        }
    }
}

/// What to transcribe and with which recognizer.
#[derive(Clone, Copy, Debug)]
pub struct TranscribeRangeRequest<'a> {
    /// Source segment the range belongs to.
    pub source_segment: &'a SourceSegment,
    /// Half-open source range to transcribe.
    pub range: TimeRange,
    /// How the range is chunked.
    pub plan: ChunkPlan,
    /// Original index of the audio stream the audio source decodes.
    pub audio_stream: u32,
    /// The recognizer identity the caller selected and verified.
    pub expected: &'a RecognizerIdentity,
}

/// A completed local ASR run: its provenance and merged segments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AsrTranscription {
    /// Run provenance with every chunk's outcome.
    pub run: AsrRun,
    /// Language every transcribed chunk agreed on, if any.
    pub language: Option<LanguageTag>,
    /// Merged segments in source start order.
    pub segments: Vec<MergedSegment>,
    /// The stretches where the recogniser wrote words that no segment holds
    /// (#359), as [`vsift_domain::MergedTranscript::unplaced`] found them;
    /// recorded on the revision, so that a search does not count the audio there
    /// as transcribed.
    pub unplaced: Vec<TimeRange>,
    /// The stretches where a chunk wrote no words over audio that is not
    /// silent (story Q19), as [`vsift_domain::MergedTranscript::wordless`]
    /// found them; recorded on the revision, so that a search does not count
    /// them as transcribed.
    pub wordless: Vec<TimeRange>,
    /// Rejections, trims, removed markers, silent chunks, unusable chunks and
    /// seam duplicates.
    pub warnings: TranscriptWarnings,
}

/// Transcribes `range` chunk by chunk and merges the result (T-03, T-05, T-06).
///
/// Only a model identified as a reviewed pinned profile runs: an
/// [`AsrModelProfile::Unreviewed`] `expected` model is refused before any
/// work (maintainer decision D5, ADR 0017), because nothing about an
/// unreviewed model's accuracy, licence or resource use is known.
///
/// The recognizer's identity is read before the first chunk and after every
/// chunk it answered, and must equal `expected` each time, so a model or
/// binary swapped during the run fails it at the first answer after the swap
/// rather than mixing outputs, and no answer is kept (or checkpointed) that
/// another model gave (#361). The read after an answer runs beside the next
/// chunk's recognition, and the answer waits for it before it is kept, so the
/// read costs the run no time of its own (story Q21). A chunk whose decoded
/// audio is silent, or shorter than 100 ms
/// ([`MIN_RECOGNITION_SAMPLES`](vsift_domain::MIN_RECOGNITION_SAMPLES)), is
/// recorded as a silent gap without running the recognizer, so a recognizer
/// is never given less than that; a chunk with no decoded audio is recorded
/// as a gap, and so, without being decoded, is a chunk whose window is under
/// 100 ms ([`PlannedChunk::is_below_recognition_floor`]). A range that is all
/// gaps is a run that heard nothing, not a failure ([`build_asr_revision`]).
///
/// A chunk whose recognised output the domain's rules refuse as a whole is a
/// gap too ([`AsrChunkOutcome::Unusable`]), counted under the warning
/// `provider_chunks_rejected` and never recorded as silence. It fails the run
/// only when more than half of the chunks the recognizer answered are like it
/// ([`unusable_chunks_end_the_run`]): the failure is then
/// [`AsrFailureReason::MalformedOutput`], naming how many and the first.
///
/// A chunk whose answer the reading rule flags as a recogniser loop is decoded
/// once more ([`SpeechRecognizer::recognize_again`], decoding profile `r0-v2`,
/// #678), and the second answer replaces the first only when
/// [`ChunkLoops::judge`] says so. A recognizer without a second setting is
/// asked once per chunk.
///
/// A run has one language: the one given in `expected`, or the one most of its
/// first chunks were heard as. A chunk heard as another is decoded again in the
/// run's when the language was given, or when the recognizer was unsure of what
/// it named ([`RunLanguage`], decoding profile `r0-v3`, #539).
///
/// A run with the person's terms (`expected.prompt_terms`) recognises each chunk
/// as above, without them, and then once more with them as the prompt
/// ([`SpeechRecognizer::recognize_prompted`]). The prompted answer replaces the
/// first only when it lost none of its words
/// ([`ValidatedChunk::prompted_in_place_of`], L-328), so a run with terms never
/// holds less speech than one without, beyond what that rule allows and, where
/// two chunks meet, what the merge then keeps.
///
/// Nothing is returned unless the run finished: a failure or cancellation
/// discards all work, so a caller never commits part of a run.
///
/// # Errors
///
/// Returns the first [`AsrFailure`], naming its stage.
pub async fn transcribe_range<A, R, C>(
    request: TranscribeRangeRequest<'_>,
    audio: &A,
    recognizer: &R,
    cancellation: &C,
) -> Result<AsrTranscription, AsrFailure>
where
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
{
    // The run is on the heap: every job and engine future above this one would
    // otherwise hold it whole (clippy's `large_futures`).
    Box::pin(run_chunks(
        request,
        None::<CheckpointScope<'_, NoCheckpoints>>,
        &NoObserver,
        audio,
        recognizer,
        cancellation,
    ))
    .await
    .map(|(transcription, _)| transcription)
    .map_err(|failure| failure.failure)
}

/// Where a long run reports how far it has come (P11, ADR 0021).
///
/// A report is advisory: a host may coalesce or drop it to keep its output
/// bounded, and it must return at once, because the run calls it between
/// chunks. `Send + Sync` so a run holding it stays a `Send` future.
pub trait ProgressSink: Send + Sync {
    /// Receives one observation.
    fn report(&self, update: ProgressUpdate);

    /// Told once when the run starts waiting for `weight` units of the
    /// root's admission capacity (a bounded [`vsift_domain::AdmissionWait`]),
    /// so a worker host can emit its `admission_waiting` lifecycle event.
    /// Most sinks ignore it.
    fn admission_waiting(&self, _weight: std::num::NonZeroU16) {}

    /// Told once when the run starts waiting, for up to
    /// [`vsift_domain::QUEUED_YIELD_WAIT`], for queued work to give back the
    /// `weight` units it holds (ADR 0033 section 6), whatever the run's
    /// [`vsift_domain::AdmissionWait`]: a host shows the person or agent
    /// waiting that it waits, and why. Most sinks ignore it.
    fn queued_work_waiting(&self, _weight: std::num::NonZeroU16) {}
}

/// A sink that reports nowhere, for runs nobody watches.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoProgress;

impl ProgressSink for NoProgress {
    fn report(&self, _update: ProgressUpdate) {}
}

/// The chunk checkpoints a run reads and writes, the run they belong to,
/// and where the job reports its progress.
pub struct CheckpointScope<'a, K> {
    /// Where the job keeps its checkpoints.
    pub checkpoints: &'a K,
    /// The recognition every usable checkpoint must belong to.
    pub key: &'a RecognitionKey,
    /// Receives `recognising_speech` progress: 0 of the planned chunks once
    /// the plan is made, then one more after every chunk, reused or fresh.
    pub progress: &'a dyn ProgressSink,
    /// Told after every chunk what the run has so far, so that a job can
    /// publish what is settled (ADR 0033); [`NoObserver`] when nothing is
    /// published before the run ends.
    pub observer: &'a dyn RunObserver,
    /// The clock the run's speed is read on (ADR 0033): the progress it
    /// reports carries its media figures.
    pub stopwatch: &'a dyn crate::Stopwatch,
    /// Answers another run of the same recognition kept, for chunks with the
    /// same window (ADR 0033 section 4, D5), and where this run keeps its
    /// own; `None` when the run shares nothing.
    pub seed: Option<SeedPort<'a>>,
    /// Awaited before every chunk but the first: queued work gives its
    /// capacity back there to anyone who waits for it (ADR 0033 section 6);
    /// `None` for every other run.
    pub gate: Option<&'a dyn ChunkGate>,
}

/// A chunk boundary of a run (ADR 0033 section 6): where queued work yields
/// the root's capacity to someone who waits for it, and takes it back once
/// nobody does.
pub trait ChunkGate: Send + Sync {
    /// Awaited before every chunk but the first.
    ///
    /// # Errors
    ///
    /// [`AsrFailure`] when the run is cancelled while it waits, or capacity
    /// cannot be taken back.
    fn before_chunk(
        &self,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), AsrFailure>> + Send + '_>>;
}

/// Raw chunk answers one run hands to a later run of the same recognition
/// (ADR 0033 section 4, D5): the window a `prepare` job transcribes first is
/// recognised once, and the whole run that follows takes those chunks' answers
/// instead of recognising them again.
///
/// An answer is kept and found under a seed key ([`crate::seed_key`]): every
/// part of the recognition key but the replaced range, so only a run of the
/// same session, source, audio stream, plan, recognizer and setup can take it,
/// and only for a chunk whose window is the same. A run that takes an answer
/// stores it as its own checkpoint and treats it exactly as a reused one, so
/// the revision it seals is the one it would seal had it recognised the chunk
/// itself (the recognizer answers the same audio the same way: L-200 bounds
/// that to one machine, which a seed never leaves).
pub trait ChunkSeed: Send + Sync {
    /// Keeps the answer `outcome` of the chunk whose window is `window`,
    /// best effort (a full seed keeps nothing more).
    fn keep(&self, key: &RecognitionKey, window: TimeRange, outcome: &CheckpointOutcome);

    /// The answer kept for `window` under `key`, if any.
    fn find(&self, key: &RecognitionKey, window: TimeRange) -> Option<CheckpointOutcome>;
}

/// A seed and the key a run keeps and finds answers under.
#[derive(Clone, Copy)]
pub struct SeedPort<'a> {
    /// The seed.
    pub seed: &'a dyn ChunkSeed,
    /// The run's seed key.
    pub key: &'a RecognitionKey,
}

impl std::fmt::Debug for SeedPort<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SeedPort")
            .field("key", self.key)
            .finish_non_exhaustive()
    }
}

/// Told after every finished chunk of a run what the run has so far (ADR
/// 0033), on the run's own task, while the next chunk may already be in the
/// recognizer (story Q21).
///
/// It must return promptly: the run's task, and so its next chunk, waits for
/// it. A job publishes the settled part of the run from it
/// ([`RunSoFar::open`]).
pub trait RunObserver: Send + Sync {
    /// Receives the run after one more chunk, or after several that had to
    /// wait for one another's language (story Q23).
    fn chunk_finished(&self, run: &RunSoFar<'_>);

    /// Whether the run's text may be published before the run ends. Its first
    /// chunks then ask at once how sure the recognizer was of their language,
    /// so that their text need not wait for the chunks that judge it.
    fn publishes_as_it_goes(&self) -> bool;
}

/// An observer that publishes nothing: the run's revision appears when the
/// run ends, as before ADR 0033.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoObserver;

impl RunObserver for NoObserver {
    fn publishes_as_it_goes(&self) -> bool {
        false
    }

    fn chunk_finished(&self, _run: &RunSoFar<'_>) {}
}

/// What a run has after one of its chunks finished, in plan order, for
/// [`RunObserver::chunk_finished`].
pub struct RunSoFar<'a> {
    request: &'a TranscribeRangeRequest<'a>,
    planned: &'a [PlannedChunk],
    gathered: &'a Gathered,
    all_checkpointed: bool,
}

impl RunSoFar<'_> {
    /// How many chunks are finished, the first ones of the plan.
    #[must_use]
    pub const fn finished(&self) -> usize {
        self.gathered.records.len()
    }

    /// How many chunks the run planned.
    #[must_use]
    pub const fn planned(&self) -> usize {
        self.planned.len()
    }

    /// The first chunk that is not finished, `None` once every chunk is.
    #[must_use]
    pub fn next(&self) -> Option<&PlannedChunk> {
        self.planned.get(self.finished())
    }

    /// Whether the outcome of every finished chunk is kept in a stored
    /// checkpoint. Only then may the run publish: a resumed run reads finished
    /// chunks from their checkpoints, and a chunk recognised again might be
    /// heard differently than the one that was published.
    #[must_use]
    pub const fn all_checkpointed(&self) -> bool {
        self.all_checkpointed
    }

    /// Whether the decoded audio of every finished chunk began no more than
    /// `max_early_audio_us` before its window, as [`RunSoFar::open`] needs of
    /// the chunks still to come (ADR 0033; [`vsift_domain::MAX_EARLY_AUDIO_MICROS`]).
    #[must_use]
    pub fn audio_began_in_time(&self, max_early_audio_us: u64) -> bool {
        self.gathered.records.iter().all(|record| {
            let audio = match record.outcome() {
                AsrChunkOutcome::Transcribed { audio }
                | AsrChunkOutcome::Silent { audio }
                | AsrChunkOutcome::Unusable { audio } => audio,
                AsrChunkOutcome::NoAudio
                | AsrChunkOutcome::Pending
                | AsrChunkOutcome::NotReached => {
                    return true;
                }
            };
            audio.start().as_micros().saturating_add(max_early_audio_us)
                >= record.chunk().window().start().as_micros()
        })
    }

    /// The source time the finished chunks reach: the end of the last finished
    /// chunk's window (the start of the run's range before any finished).
    #[must_use]
    pub fn finished_until(&self) -> MediaTime {
        self.gathered
            .records
            .last()
            .map_or(self.request.range.start(), |record| {
                record.chunk().window().end()
            })
    }

    /// The run as an open revision would hold it now (ADR 0033): what
    /// [`settled_merge`] settles of the finished chunks, with every other
    /// chunk [`AsrChunkOutcome::Pending`], and the time it is settled until.
    /// The warnings and language are those of the finished chunks so far.
    ///
    /// # Errors
    ///
    /// [`AsrStage::Assembly`] when the run's provenance cannot be built, an
    /// internal fault.
    pub fn open(
        &self,
        max_early_audio_us: u64,
    ) -> Result<(AsrTranscription, MediaTime), AsrFailure> {
        let settled = settled_merge(&self.gathered.merge_input, self.next(), max_early_audio_us);
        let mut warnings = self.gathered.warnings.clone();
        warnings.extend(&self.gathered.gap_warnings());
        warnings.extend(&settled.warnings);
        let run = self.run_with_the_rest(AsrChunkOutcome::Pending)?;
        Ok((
            AsrTranscription {
                run,
                language: agreed_language(self.gathered.languages.clone()),
                segments: settled.segments,
                unplaced: settled.unplaced,
                wordless: settled.wordless,
                warnings,
            },
            settled.settled_until,
        ))
    }

    /// The run's provenance: the finished chunks' outcomes, and `rest` for
    /// every chunk not finished.
    fn run_with_the_rest(&self, rest: AsrChunkOutcome) -> Result<AsrRun, AsrFailure> {
        let mut chunks = self.gathered.records.clone();
        chunks.extend(
            self.planned
                .iter()
                .skip(self.finished())
                .map(|chunk| AsrChunkRecord::new(chunk.clone(), rest)),
        );
        let expected = self.request.expected;
        AsrRun::new(AsrRunParts {
            provider: expected.provider.clone(),
            model: expected.model.clone(),
            decoding: expected.decoding,
            plan: self.request.plan,
            threads: expected.threads,
            audio_stream: self.request.audio_stream,
            chunks,
        })
        .map(|run| {
            run.with_prompt_terms(expected.prompt_terms.clone())
                .with_given_language(expected.given_language)
        })
        .map_err(|error| AsrFailure::at(AsrStage::Assembly, AsrFailureReason::InvalidRun(error)))
    }
}

// Two references: copyable whatever `K` is, which a derive would not allow.
impl<K> Clone for CheckpointScope<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for CheckpointScope<'_, K> {}

/// How a run used its chunk checkpoints.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CheckpointUse {
    /// Chunks taken from a stored checkpoint instead of being decoded and
    /// recognised again.
    pub reused: u32,
    /// Checkpoints found unusable (damaged, another run's, or holding output
    /// the domain rules reject) and done again.
    pub discarded: u32,
}

/// A failed run and the chunk it failed at, if it was working on one.
///
/// The chunk lets the job apply the poison rule: three identical failures at
/// the same chunk make the job non-resumable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AsrRunFailure {
    /// Stage and reason.
    pub failure: AsrFailure,
    /// Zero-based index of the chunk.
    pub chunk: Option<u32>,
}

impl fmt::Display for AsrRunFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.failure.fmt(formatter)
    }
}

impl Error for AsrRunFailure {}

impl From<AsrFailure> for AsrRunFailure {
    fn from(failure: AsrFailure) -> Self {
        Self {
            failure,
            chunk: None,
        }
    }
}

/// [`transcribe_range`] that continues from the chunk checkpoints of an
/// earlier, interrupted run (P10, ADR 0020).
///
/// Before a chunk is decoded its checkpoint is read. A checkpoint of this
/// run (the same recognition key, index and window) is used in place of
/// decoding and recognising: a silent or empty chunk as recorded, stored
/// recognizer output through exactly the validation and merge a fresh run
/// applies, and the verdict of a chunk whose answer the rules refused as a
/// whole (#353: its decoded range and the reason, never the refused answer), so
/// an interrupted and resumed run yields the same revision as an uninterrupted
/// one and does not ask the recognizer about the chunk again. A checkpoint that
/// is unreadable, of another run, or whose output the rules reject is removed
/// and the chunk done again; it is counted in [`CheckpointUse::discarded`],
/// never guessed at (S-08). After a chunk is done fresh its outcome is stored
/// before the chunk after the next starts: the raw output once it has passed
/// validation, a gap as recorded, or the verdict on an unusable answer; a
/// checkpoint that cannot be stored costs only the redo. An answer is stored
/// only after the recognizer's identity, read again once it answered, is still
/// the one the recognition key names (#361): the key says which model gave
/// every answer stored under it. That read runs beside the next chunk, so a chunk's
/// checkpoint is stored while the next chunk is being recognised.
///
/// # Errors
///
/// As [`transcribe_range`], with the chunk the run failed at.
pub async fn transcribe_range_checkpointed<A, R, C, K>(
    request: TranscribeRangeRequest<'_>,
    scope: CheckpointScope<'_, K>,
    audio: &A,
    recognizer: &R,
    cancellation: &C,
) -> Result<(AsrTranscription, CheckpointUse), AsrRunFailure>
where
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
    K: ChunkCheckpoints,
{
    // The run is on the heap: every job and engine future above this one would
    // otherwise hold it whole (clippy's `large_futures`).
    Box::pin(run_chunks(
        request,
        Some(scope),
        scope.observer,
        audio,
        recognizer,
        cancellation,
    ))
    .await
}

/// What one chunk became.
enum ChunkResult {
    /// No audio, or silent audio: a gap.
    Gap(AsrChunkOutcome),
    /// Recognised output that passed validation.
    Transcribed {
        audio: TimeRange,
        validated: ValidatedChunk,
    },
    /// Recognised output the domain's rules refused as a whole: a gap that was
    /// not quiet, and not a failure unless most chunks are (#353).
    Unusable {
        audio: TimeRange,
        error: ProviderOutputError,
    },
}

async fn run_chunks<A, R, C, K>(
    request: TranscribeRangeRequest<'_>,
    scope: Option<CheckpointScope<'_, K>>,
    observer: &dyn RunObserver,
    audio: &A,
    recognizer: &R,
    cancellation: &C,
) -> Result<(AsrTranscription, CheckpointUse), AsrRunFailure>
where
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
    K: ChunkCheckpoints,
{
    let work = ChunkWork {
        overlap_us: request.plan.overlap_us(),
        bounds: request.source_segment.range(),
        audio,
        recognizer,
        cancellation,
        terms: request.expected.prompt_terms.as_ref(),
    };
    let chunks = plan_run(&request)?;
    ensure_identity(recognizer, request.expected).await?;
    let mut keeper = Keeper::new(&request, scope.as_ref(), observer, &chunks);
    keeper.report();
    let mut usage = CheckpointUse::default();
    // The chunk the recognizer last answered, while the identity read that
    // must follow it (#361) has not finished: it is kept only after that read,
    // which runs beside the next chunk's recognition.
    let mut unchecked: Option<Answered> = None;
    for (position, chunk) in chunks.iter().cloned().enumerate() {
        let at_chunk = failure_at(chunk.index());
        // It ends the part only this chunk hears: its wordless tail's (Q19).
        let next = chunks.get(position.saturating_add(1));
        let started = u64::try_from(position).unwrap_or(u64::MAX);
        let early = if observer.publishes_as_it_goes()
            && keeper.language.waits_for_later_chunks(position)
        {
            EarlyReading::Asked
        } else {
            EarlyReading::NotNeeded
        };
        let step = async {
            ready_for_chunk(scope.as_ref(), cancellation, started).await?;
            let reused = scope
                .as_ref()
                .and_then(|scope| reuse_checkpoint(scope, &chunk, next, work.bounds, &mut usage));
            match reused {
                Some(heard) => Ok(Step::Reused(heard)),
                // Boxed so the run's own future, held by every caller, stays
                // small: it holds this chunk's work beside the identity read.
                None => Box::pin(fresh_chunk(&chunk, next, early, work))
                    .await
                    .map(Step::Fresh),
            }
        };
        let step = match unchecked.take() {
            None => step.await,
            Some(answered) => {
                beside_the_identity_read(answered, step, recognizer, request.expected, &mut keeper)
                    .await?
            }
        };
        match step.map_err(at_chunk)? {
            Step::Reused(heard) => keeper.keep(chunk, heard, false)?,
            // The recognizer's identity is read again after every chunk it
            // answered and before that answer is kept (#361): a checkpoint is
            // stored under the recognition key only when the model and the
            // executable that answered are the key's, so a model swapped during
            // the run, and put back before a resume, never lends its answers to
            // the resumed run. It is also why a swap that makes the recognizer
            // answer with garbage is reported as `model_changed`, not as
            // unusable answers.
            Step::Fresh(heard) if answered_by_the_recognizer(&heard.outcome) => {
                unchecked = Some(Answered { chunk, heard });
            }
            Step::Fresh(heard) => keeper.keep(chunk, heard, true)?,
        }
        keeper.ask_what_is_needed(work).await?;
    }
    // The last answer has nothing to run beside its identity read.
    if let Some(answered) = unchecked {
        ensure_identity(recognizer, request.expected).await?;
        keeper.keep_answered(answered)?;
        keeper.ask_what_is_needed(work).await?;
    }
    let Keeper { mut gathered, .. } = keeper;
    gathered.count_gaps();

    let merged = merge_chunks(&gathered.merge_input);
    let mut warnings = gathered.warnings;
    warnings.extend(&merged.warnings);
    let run = AsrRun::new(AsrRunParts {
        provider: request.expected.provider.clone(),
        model: request.expected.model.clone(),
        decoding: request.expected.decoding,
        plan: request.plan,
        threads: request.expected.threads,
        audio_stream: request.audio_stream,
        chunks: gathered.records,
    })
    .map(|run| {
        run.with_prompt_terms(request.expected.prompt_terms.clone())
            .with_given_language(request.expected.given_language)
    })
    .map_err(|error| AsrFailure::at(AsrStage::Assembly, AsrFailureReason::InvalidRun(error)))?;
    Ok((
        AsrTranscription {
            run,
            language: agreed_language(gathered.languages),
            segments: merged.segments,
            unplaced: merged.unplaced,
            wordless: merged.wordless,
            warnings,
        },
        usage,
    ))
}

/// A chunk the recognizer answered, waiting for the identity read that
/// follows its answer before it is kept (#361).
struct Answered {
    chunk: PlannedChunk,
    heard: Heard,
}

/// What a chunk was first heard as: what it becomes if that answer stands, the
/// checkpoint that records it, and what is known of its language so far.
struct Heard {
    result: ChunkResult,
    outcome: CheckpointOutcome,
    check: Option<LanguageCheck>,
}

/// What working on any chunk of a run needs.
struct ChunkWork<'w, A, R, C> {
    overlap_us: u64,
    bounds: TimeRange,
    audio: &'w A,
    recognizer: &'w R,
    cancellation: &'w C,
    /// The person's terms: with any, each chunk is asked for once more with
    /// them ([`improved_by_the_terms`]).
    terms: Option<&'w PromptTerms>,
}

// References and numbers: copyable whatever the ports are, which a derive
// would not allow.
impl<A, R, C> Clone for ChunkWork<'_, A, R, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A, R, C> Copy for ChunkWork<'_, A, R, C> {}

/// Whether a chunk's recognizer is asked, right after its answer, how sure it
/// was of the language ([`RunObserver::publishes_as_it_goes`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EarlyReading {
    /// The chunk's text would otherwise wait for later chunks.
    Asked,
    /// It is asked later, and only if the answer matters.
    NotNeeded,
}

/// What one chunk of a run brought: an answer stored before, or one found now.
enum Step {
    /// A checkpoint or a seeded answer: no recognizer ran.
    Reused(Heard),
    /// Decoded, and recognised unless it had nothing to recognise.
    Fresh(Heard),
}

/// Waits for the identity read that follows `answered`'s answer while the
/// next chunk (`step`) is being worked on, and keeps `answered` once that read
/// finds the expected recognizer (#361).
///
/// The read and the next chunk run together on the run's task. A chunk's
/// answer is therefore kept, checkpointed and published (ADR 0033) only after
/// an identity read that finished after the recognizer answered it, as
/// before, but the read (a hash of the model file, about 1.3 s for `small` on
/// a six-core machine) no longer holds up the next chunk: the next chunk's
/// answer waits for a read of its own.
///
/// The read is polled first, so a recognizer whose read answers at once is
/// asked about no further chunk once that read refuses the model. A read that
/// refuses the model, or a verdict that ends the run once `answered` is kept,
/// ends the run at once: the next chunk is dropped unfinished, and its
/// recognizer's own process handling ends its work. When the next chunk ends
/// first, its outcome, a failure included, waits for the read, so an answered
/// chunk is still kept (and checkpointed for a resume) before a later chunk's
/// failure is returned.
async fn beside_the_identity_read<R, K, S>(
    answered: Answered,
    step: S,
    recognizer: &R,
    expected: &RecognizerIdentity,
    keeper: &mut Keeper<'_, '_, K>,
) -> Result<Result<Step, AsrFailure>, AsrRunFailure>
where
    R: SpeechRecognizer,
    K: ChunkCheckpoints,
    S: Future<Output = Result<Step, AsrFailure>>,
{
    let mut read = pin!(ensure_identity(recognizer, expected));
    let mut step = pin!(step);
    // `None` when the read ended first and found the expected recognizer; the
    // next chunk's outcome when that ended first. A refused read ends the run.
    let ended_first = poll_fn(|context| {
        if let Poll::Ready(read) = read.as_mut().poll(context) {
            return Poll::Ready(read.map(|()| None));
        }
        step.as_mut().poll(context).map(|stepped| Ok(Some(stepped)))
    })
    .await?;
    if let Some(stepped) = ended_first {
        read.await?;
        keeper.keep_answered(answered)?;
        Ok(stepped)
    } else {
        keeper.keep_answered(answered)?;
        Ok(step.await)
    }
}

/// Keeps a run's finished chunks in plan order: in its seed, its checkpoints,
/// its progress and what its observer is told, and judges the run after each.
struct Keeper<'r, 'a, K> {
    request: &'r TranscribeRangeRequest<'a>,
    scope: Option<&'r CheckpointScope<'a, K>>,
    observer: &'r dyn RunObserver,
    planned: &'r [PlannedChunk],
    meter: Option<Meter<'a>>,
    gathered: Gathered,
    /// The run's language, from every chunk heard so far.
    language: RunLanguage,
    /// Chunks that are heard and not yet gathered, because what becomes of
    /// their text still depends on the run's language.
    waiting: VecDeque<Answered>,
    /// Gathered chunks whose language is not judged yet.
    unjudged: Vec<Unjudged>,
    completed: u64,
    all_checkpointed: bool,
}

impl<'r, 'a, K: ChunkCheckpoints> Keeper<'r, 'a, K> {
    /// A keeper of a run that has heard nothing yet.
    fn new(
        request: &'r TranscribeRangeRequest<'a>,
        scope: Option<&'r CheckpointScope<'a, K>>,
        observer: &'r dyn RunObserver,
        planned: &'r [PlannedChunk],
    ) -> Self {
        Self {
            request,
            scope,
            observer,
            planned,
            meter: scope.map(|scope| Meter::started(request.range, scope.stopwatch)),
            gathered: Gathered::with_capacity(planned.len()),
            language: RunLanguage::new(
                request.expected.given_language.map(|given| given.language),
                planned.len(),
            ),
            waiting: VecDeque::new(),
            unjudged: Vec::new(),
            completed: 0,
            // Only a run whose every finished chunk is kept in a checkpoint may
            // publish (ADR 0033): see [`RunSoFar::all_checkpointed`].
            all_checkpointed: scope.is_some(),
        }
    }

    fn report(&self) {
        if let Some(scope) = self.scope {
            scope.progress.report(ProgressUpdate {
                stage: ProgressStage::RecognisingSpeech,
                completed: self.completed,
                total: u64::try_from(self.planned.len()).ok(),
                media: self.meter.as_ref().map(Meter::figures),
            });
        }
    }

    /// Keeps an answer whose identity read found the expected recognizer.
    fn keep_answered(&mut self, answered: Answered) -> Result<(), AsrRunFailure> {
        self.keep(answered.chunk, answered.heard, true)
    }

    /// Keeps one heard chunk, the next of the plan, and gathers every chunk
    /// whose text can no longer change. A fresh chunk's outcome
    /// is stored as its checkpoint before the run goes on; a checkpoint that
    /// cannot be stored costs only the redo, and stops the run publishing.
    ///
    /// # Errors
    ///
    /// The run's failure once it is known: the verdict is a share of the
    /// answered chunks, so it is known as soon as no chunk still to come could
    /// change it, and a recognizer that answers with garbage is not run to the
    /// end of a long recording.
    fn keep(
        &mut self,
        chunk: PlannedChunk,
        heard: Heard,
        fresh: bool,
    ) -> Result<(), AsrRunFailure> {
        keep_answer(self.scope, &chunk, &heard.outcome);
        if fresh {
            self.store(&chunk, &heard);
        }
        let reached = chunk.window().end();
        self.language.hear(match &heard.result {
            ChunkResult::Transcribed { validated, .. } => FirstHearing::of(validated),
            ChunkResult::Gap(_) | ChunkResult::Unusable { .. } => FirstHearing::NOTHING,
        });
        self.waiting.push_back(Answered { chunk, heard });
        self.completed = self.completed.saturating_add(1);
        if let Some(meter) = &mut self.meter {
            meter.finished(reached, fresh);
        }
        self.report();
        self.gather()
    }

    /// Stores a chunk's checkpoint, best effort by design (see the port's
    /// documentation): one that is missing stops the run publishing.
    fn store(&mut self, chunk: &PlannedChunk, heard: &Heard) {
        let Some(scope) = self.scope else {
            return;
        };
        let stored = scope.checkpoints.store(
            &ChunkCheckpoint::new(scope.key.clone(), chunk, heard.outcome.clone())
                .with_language_check(heard.check.clone()),
        );
        self.all_checkpointed &= stored.is_ok();
    }

    /// Gathers, in plan order, every waiting chunk whose text can no longer
    /// change (story Q23), completes the language of those gathered before it
    /// could be judged, and tells the observer.
    ///
    /// # Errors
    ///
    /// As [`Self::keep`].
    fn gather(&mut self) -> Result<(), AsrRunFailure> {
        let language = &self.language;
        let records = &mut self.gathered.records;
        self.unjudged.retain(|chunk| {
            if !language.is_judged(chunk.position) {
                return true;
            }
            if let Some(record) = records.get_mut(chunk.position) {
                *record = record.clone().with_language(chunk.judged(language));
            }
            false
        });
        let before = self.gathered.records.len();
        while let Some(answered) = self.next_that_stands() {
            let position = self.gathered.records.len();
            let Heard { result, check, .. } = answered.heard;
            let reading = check.as_ref().map(|check| check.reading);
            let again = check.and_then(|check| check.again);
            let (result, again) =
                self.with_the_answer_kept(position, &answered.chunk, result, again.as_ref());
            let language = match &result {
                ChunkResult::Transcribed { validated, .. } => {
                    if !self.language.is_judged(position) {
                        self.unjudged.push(Unjudged {
                            position,
                            reading,
                            kept: validated.clone(),
                        });
                    }
                    self.language.record(position, reading, again, validated)
                }
                ChunkResult::Gap(_) | ChunkResult::Unusable { .. } => None,
            };
            self.gathered.take(answered.chunk, result, language);
        }
        if self.gathered.records.len() > before {
            self.observer.chunk_finished(&RunSoFar {
                request: self.request,
                planned: self.planned,
                gathered: &self.gathered,
                all_checkpointed: self.all_checkpointed,
            });
        }
        // No identity check is needed before the verdict: every answer kept
        // was followed by one, and a reused checkpoint was stored only after
        // one.
        let planned = u32::try_from(self.planned.len()).unwrap_or(u32::MAX);
        // A chunk that is heard and still waits is not counted as answered
        // yet, so it counts as one still to come.
        let done = u32::try_from(self.gathered.records.len()).unwrap_or(u32::MAX);
        match self.gathered.failure(planned, done) {
            Some(failure) => Err(failure),
            None => Ok(()),
        }
    }

    /// The step of the first waiting chunk, which is the next to be gathered.
    fn next_step(&self) -> Option<(&Answered, LanguageStep)> {
        let answered = self.waiting.front()?;
        let reading = answered.heard.check.as_ref().map(|check| check.reading);
        let position = self.gathered.records.len();
        Some((answered, self.language.step(position, reading)))
    }

    /// Takes the first waiting chunk if its text can no longer change. The text
    /// of a chunk that is not judged yet is only worth taking in a run that
    /// publishes it.
    fn next_that_stands(&mut self) -> Option<Answered> {
        let (answered, step) = self.next_step()?;
        let stands = match step {
            LanguageStep::Stands => true,
            LanguageStep::TextStands => self.observer.publishes_as_it_goes(),
            LanguageStep::Waits | LanguageStep::NeedsProbability => false,
            LanguageStep::DecodeAgain(wanted) => answered
                .heard
                .check
                .as_ref()
                .and_then(|check| check.again.as_ref())
                .is_some_and(|again| again.language == wanted),
        };
        if stands {
            self.waiting.pop_front()
        } else {
            None
        }
    }

    /// What a chunk becomes: `result`, its first answer, or the answer it was
    /// decoded again to and the language of that one.
    fn with_the_answer_kept(
        &self,
        position: usize,
        chunk: &PlannedChunk,
        result: ChunkResult,
        again: Option<&DecodedAgain>,
    ) -> (ChunkResult, Option<SpokenLanguage>) {
        let kept = match (&result, again) {
            (
                ChunkResult::Transcribed { audio, validated },
                Some(DecodedAgain {
                    language,
                    answer: Some(answer),
                }),
            ) => replaced(
                chunk,
                self.planned.get(position.saturating_add(1)),
                *audio,
                self.request.source_segment.range(),
                validated,
                answer,
            )
            .map(|validated| {
                let audio = *audio;
                (ChunkResult::Transcribed { audio, validated }, *language)
            }),
            _ => None,
        };
        match kept {
            Some((result, language)) => (result, Some(language)),
            None => (result, None),
        }
    }

    /// Asks the recognizer about each waiting chunk that cannot go on without
    /// it, and gathers what that settles. The recognizer's identity is read
    /// again after each answer, before it is kept, as after any other (#361).
    async fn ask_what_is_needed<A, R, C>(
        &mut self,
        work: ChunkWork<'_, A, R, C>,
    ) -> Result<(), AsrRunFailure>
    where
        A: SpeechAudioSource,
        R: SpeechRecognizer,
        C: AsrCancellation,
    {
        while let Some((
            Answered { chunk, heard },
            LanguageStep::NeedsProbability | LanguageStep::DecodeAgain(_),
        )) = self.next_step()
        {
            let question = Question {
                position: self.gathered.records.len(),
                chunk,
                result: &heard.result,
                reading: heard.check.as_ref().map(|check| check.reading),
                language: &self.language,
            };
            let index = chunk.index();
            let check = Box::pin(ask(question, work))
                .await
                .map_err(failure_at(index))?;
            ensure_identity(work.recognizer, self.request.expected).await?;
            if let Some(mut answered) = self.waiting.pop_front() {
                answered.heard.check = Some(check);
                self.store(&answered.chunk, &answered.heard);
                self.waiting.push_front(answered);
            }
            self.gather()?;
        }
        Ok(())
    }
}

/// Times a run's chunks for its media progress (ADR 0033, D8): where they
/// reach, and what the chunks recognised in this run (not taken from a
/// checkpoint) advanced it by and took. The clock starts once the plan is
/// made and the recognizer is known, after any admission wait.
struct Meter<'a> {
    stopwatch: &'a dyn crate::Stopwatch,
    from_us: u64,
    to_us: u64,
    started: Duration,
    last: Duration,
    done_until_us: u64,
    fresh_media_us: u64,
    fresh_elapsed_us: u64,
    fresh_chunks: u32,
}

impl<'a> Meter<'a> {
    fn started(range: TimeRange, stopwatch: &'a dyn crate::Stopwatch) -> Self {
        let now = stopwatch.elapsed();
        Self {
            stopwatch,
            from_us: range.start().as_micros(),
            to_us: range.end().as_micros(),
            started: now,
            last: now,
            done_until_us: range.start().as_micros(),
            fresh_media_us: 0,
            fresh_elapsed_us: 0,
            fresh_chunks: 0,
        }
    }

    /// One more chunk finished, its window ending at `reached`.
    fn finished(&mut self, reached: MediaTime, fresh: bool) {
        let now = self.stopwatch.elapsed();
        let reached = reached.as_micros().min(self.to_us).max(self.done_until_us);
        if fresh {
            self.fresh_media_us = self
                .fresh_media_us
                .saturating_add(reached - self.done_until_us);
            self.fresh_elapsed_us = self
                .fresh_elapsed_us
                .saturating_add(micros(now.saturating_sub(self.last)));
            self.fresh_chunks = self.fresh_chunks.saturating_add(1);
        }
        self.done_until_us = reached;
        self.last = now;
    }

    fn figures(&self) -> vsift_domain::MediaProgress {
        vsift_domain::MediaProgress {
            from_us: self.from_us,
            done_until_us: self.done_until_us,
            to_us: Some(self.to_us),
            elapsed_us: micros(self.stopwatch.elapsed().saturating_sub(self.started)),
            fresh_media_us: self.fresh_media_us,
            fresh_elapsed_us: self.fresh_elapsed_us,
            fresh_chunks: self.fresh_chunks,
        }
    }
}

fn micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

/// The chunk's stored result, if a usable checkpoint of this run holds it.
///
/// Anything else found is removed and counted as discarded, so the chunk is
/// done again from the audio.
///
/// The floor is judged before anything stored. For a window under 100 ms
/// ([`PlannedChunk::is_below_recognition_floor`]) the only usable checkpoint
/// is the gap the rule itself gives: one that holds recognised output or a
/// decoded range was stored before the rule existed (#332), and reusing it
/// would bring back the answer the rule removes, so it is discarded like any
/// other unusable checkpoint.
fn reuse_checkpoint<K: ChunkCheckpoints>(
    scope: &CheckpointScope<'_, K>,
    chunk: &PlannedChunk,
    next: Option<&PlannedChunk>,
    bounds: TimeRange,
    usage: &mut CheckpointUse,
) -> Option<Heard> {
    let checkpoint = match scope.checkpoints.load(chunk.index()) {
        CheckpointRead::Absent => return seeded_answer(scope, chunk, next, bounds, usage),
        CheckpointRead::Unusable => {
            usage.discarded = usage.discarded.saturating_add(1);
            return None;
        }
        CheckpointRead::Found(checkpoint) => *checkpoint,
    };
    let result = if checkpoint.belongs_to(scope.key, chunk) {
        let (outcome, check) = checkpoint.into_parts();
        stored_result(chunk, next, bounds, outcome.clone())
            .filter(|result| is_sound(check.as_ref(), chunk, bounds, result))
            .map(|result| Heard {
                result,
                outcome,
                check,
            })
    } else {
        None
    };
    if result.is_some() {
        usage.reused = usage.reused.saturating_add(1);
    } else {
        scope.checkpoints.discard(chunk.index());
        usage.discarded = usage.discarded.saturating_add(1);
    }
    result
}

/// Whether an answer stored as replacing the chunk's first one (story Q23) is
/// one the rules still accept; if not, the checkpoint is damaged.
fn is_sound(
    check: Option<&LanguageCheck>,
    chunk: &PlannedChunk,
    bounds: TimeRange,
    first: &ChunkResult,
) -> bool {
    let Some(answer) = check
        .and_then(|check| check.again.as_ref())
        .and_then(|again| again.answer.as_ref())
    else {
        return true;
    };
    match first {
        ChunkResult::Transcribed { audio, validated } => {
            replaced(chunk, None, *audio, bounds, validated, answer).is_some()
        }
        ChunkResult::Gap(_) | ChunkResult::Unusable { .. } => false,
    }
}

/// A failure of the run at chunk `index`, for the poison rule.
const fn failure_at(index: u32) -> impl Fn(AsrFailure) -> AsrRunFailure + Copy {
    move |failure| AsrRunFailure {
        failure,
        chunk: Some(index),
    }
}

/// Whether the run may go on to its next chunk: it is not cancelled, and,
/// after its first chunk, its gate lets it through (queued work gives its
/// capacity back there to anyone who waits, ADR 0033 section 6).
async fn ready_for_chunk<K, C: AsrCancellation>(
    scope: Option<&CheckpointScope<'_, K>>,
    cancellation: &C,
    completed: u64,
) -> Result<(), AsrFailure> {
    stop_if_cancelled(cancellation, AsrStage::AudioExtraction)?;
    match scope.and_then(|scope| scope.gate) {
        Some(gate) if completed > 0 => gate.before_chunk().await,
        _ => Ok(()),
    }
}

/// Keeps a finished chunk's answer in the run's seed, if it has one (D5).
fn keep_answer<K>(
    scope: Option<&CheckpointScope<'_, K>>,
    chunk: &PlannedChunk,
    outcome: &CheckpointOutcome,
) {
    if let Some(port) = scope.and_then(|scope| scope.seed) {
        port.seed.keep(port.key, chunk.window(), outcome);
    }
}

/// The answer another run of the same recognition kept for this chunk's
/// window (ADR 0033, D5), stored as this run's own checkpoint and counted as
/// reused. One the domain rules refuse is not taken: the chunk is recognised.
fn seeded_answer<K: ChunkCheckpoints>(
    scope: &CheckpointScope<'_, K>,
    chunk: &PlannedChunk,
    next: Option<&PlannedChunk>,
    bounds: TimeRange,
    usage: &mut CheckpointUse,
) -> Option<Heard> {
    let port = scope.seed?;
    let outcome = port.seed.find(port.key, chunk.window())?;
    let result = stored_result(chunk, next, bounds, outcome.clone())?;
    // Best effort, as every checkpoint: a resume recognises it again if not.
    let _ = scope.checkpoints.store(&ChunkCheckpoint::new(
        scope.key.clone(),
        chunk,
        outcome.clone(),
    ));
    usage.reused = usage.reused.saturating_add(1);
    // A seed holds only the first answer: what became of it depended on the
    // other run's language, and is judged again by this one's.
    Some(Heard {
        result,
        outcome,
        check: None,
    })
}

/// What a stored answer of `chunk` becomes, or `None` for one this run must
/// not use (see [`reuse_checkpoint`]).
fn stored_result(
    chunk: &PlannedChunk,
    next: Option<&PlannedChunk>,
    bounds: TimeRange,
    outcome: CheckpointOutcome,
) -> Option<ChunkResult> {
    match outcome {
        CheckpointOutcome::NoAudio => Some(ChunkResult::Gap(AsrChunkOutcome::NoAudio)),
        CheckpointOutcome::Silent { .. }
        | CheckpointOutcome::Recognised { .. }
        | CheckpointOutcome::Unusable { .. }
            if chunk.is_below_recognition_floor() =>
        {
            None
        }
        CheckpointOutcome::Silent { audio } => {
            Some(ChunkResult::Gap(AsrChunkOutcome::Silent { audio }))
        }
        // Stored output passed the rules when it was stored, so one they
        // now reject is damaged or forged: it is removed and recognised
        // again, never taken for the chunk's verdict. The verdict of an
        // answer that was refused has a kind of its own, below (#353).
        // A dropped loop's gap is recorded again, so a resumed run keeps the
        // gap the first run recorded (#678), and so is the wordless tail
        // judged from the audio, which a resumed run does not decode again
        // (story Q19).
        CheckpointOutcome::Recognised {
            audio,
            output,
            dropped_loop,
            audible_tail,
        } => validate_chunk_output(chunk, audio, bounds, output)
            .ok()
            .and_then(|validated| validated.with_dropped_loop(&dropped_loop, bounds))
            .map(|validated| ChunkResult::Transcribed {
                audio,
                validated: validated.with_wordless_tail(&audible_tail, next, bounds),
            }),
        CheckpointOutcome::Unusable { audio, error } => {
            Some(ChunkResult::Unusable { audio, error })
        }
    }
}

/// Decodes and, unless it has nothing to recognise (no audio, less than
/// 100 ms of it, or silence), recognises one chunk; returns what it became and
/// the checkpoint outcome that records it.
///
/// A chunk whose window is under 100 ms is not decoded at all: it could only
/// become a gap, and the decoder is never asked for a length that small
/// (#332; [`vsift_domain::MIN_RECOGNITION_MICROS`] says why).
async fn fresh_chunk<A, R, C>(
    chunk: &PlannedChunk,
    next: Option<&PlannedChunk>,
    early: EarlyReading,
    work: ChunkWork<'_, A, R, C>,
) -> Result<Heard, AsrFailure>
where
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
{
    let bounds = work.bounds;
    let without_a_language = |result, outcome| Heard {
        result,
        outcome,
        check: None,
    };
    if chunk.is_below_recognition_floor() {
        return Ok(without_a_language(
            ChunkResult::Gap(AsrChunkOutcome::NoAudio),
            CheckpointOutcome::NoAudio,
        ));
    }
    let decoded = match work.audio.speech_pcm(chunk).await {
        Ok(pcm) => {
            decoded_audio_range(pcm.actual_start, pcm.samples.len()).map(|range| (pcm, range))
        }
        Err(SpeechAudioError::NoAudio) => None,
        Err(error) => {
            return Err(AsrFailure::at(AsrStage::AudioExtraction, error.into()));
        }
    };
    let Some((pcm, decoded)) = decoded else {
        return Ok(without_a_language(
            ChunkResult::Gap(AsrChunkOutcome::NoAudio),
            CheckpointOutcome::NoAudio,
        ));
    };
    // The floor comes first and does not look at the signal: under 100 ms
    // nothing is sent, loud or quiet (#322; the domain constant says why).
    if is_below_recognition_floor(&pcm.samples) || is_silent_pcm(&pcm.samples) {
        return Ok(without_a_language(
            ChunkResult::Gap(AsrChunkOutcome::Silent { audio: decoded }),
            CheckpointOutcome::Silent { audio: decoded },
        ));
    }
    stop_if_cancelled(work.cancellation, AsrStage::Recognition)?;
    let output = work
        .recognizer
        .recognize(chunk, &pcm)
        .await
        .map_err(|error| AsrFailure::at(AsrStage::Recognition, error.into()))?;
    let raw = output.clone();
    // An answer the rules refuse as a whole is this chunk's verdict, not the
    // run's failure: whether the run fails is a share of all its chunks, judged
    // by the caller (#353). The verdict is stored so a resume neither asks the
    // recognizer about the chunk again nor takes the refused answer for good.
    let validated = match validate_chunk_output(chunk, decoded, bounds, output) {
        Ok(validated) => validated,
        Err(error) => {
            return Ok(without_a_language(
                ChunkResult::Unusable {
                    audio: decoded,
                    error,
                },
                CheckpointOutcome::Unusable {
                    audio: decoded,
                    error,
                },
            ));
        }
    };
    // Boxed: the second decoding holds the first answer, its raw output and
    // the second answer across an await, and inline that state would make
    // every caller's future larger than the hosts' futures may grow (Clippy's
    // `large_futures`). It runs once per flagged chunk, so one allocation
    // there costs nothing that matters.
    let kept = Box::pin(retried_after_a_loop(
        chunk, decoded, &pcm, work, None, validated, raw,
    ))
    .await?;
    // Boxed for the same reason. The base's own language is asked for, so the
    // prompt cannot move the chunk to another one.
    let language = kept.validated.language().and_then(SpokenLanguage::of_tag);
    let kept = Box::pin(improved_by_the_terms(
        chunk, decoded, &pcm, work, language, &kept,
    ))
    .await?
    .unwrap_or(kept);
    let asked = match early {
        EarlyReading::Asked => FirstHearing::of(&kept.validated).worth_asking_early(),
        EarlyReading::NotNeeded => None,
    };
    let check = match asked {
        Some(language) => Some(LanguageCheck {
            reading: Box::pin(how_sure(chunk, &pcm, language, work)).await?,
            again: None,
        }),
        None => None,
    };
    // Judged on the answer the chunk keeps, from the audio it was given; kept
    // with the checkpoint, since a resumed run does not decode it again.
    let audible = audible_tail(
        &kept.validated,
        work.overlap_us,
        pcm.actual_start,
        &pcm.samples,
    );
    Ok(Heard {
        result: ChunkResult::Transcribed {
            audio: decoded,
            validated: kept.validated.with_wordless_tail(&audible, next, bounds),
        },
        outcome: CheckpointOutcome::Recognised {
            audio: decoded,
            output: kept.raw,
            dropped_loop: kept.dropped_loop,
            audible_tail: audible,
        },
        check,
    })
}

/// The answer a chunk keeps after [`retried_after_a_loop`]: validated, its raw
/// output for the checkpoint, and the stretches of a dropped loop, already
/// recorded in `validated` and stored so that a resume records them again.
struct KeptAnswer {
    validated: ValidatedChunk,
    raw: ProviderChunkOutput,
    dropped_loop: Vec<TimeRange>,
}

impl KeptAnswer {
    const fn as_is(validated: ValidatedChunk, raw: ProviderChunkOutput) -> Self {
        Self {
            validated,
            raw,
            dropped_loop: Vec::new(),
        }
    }
}

/// The answer a chunk keeps when its first answer holds a suspected loop
/// (decoding profile `r0-v2`, #678): the chunk is decoded once more with the
/// recognizer's second setting, and [`ChunkLoops::judge`] decides which answer
/// is kept: the second when it has no flagged word and no words over the loop's
/// stretch, with that stretch and any other where only the first had words
/// recorded as a gap ([`ChunkLoops::stretches_lost_to`]); otherwise the first, flagged
/// when it is read. A loop never becomes text a reader is not warned about. A first
/// answer with no suspected loop is returned untouched, so such a chunk is
/// decoded once, as before `r0-v2`.
///
/// The second decoding can only improve the chunk, so its failure does not fail
/// the run: a second answer that the rules refuse, or a recognizer error, leaves
/// the first answer standing, flagged when it is read. A cancellation still ends
/// the run. The kept answer's raw output and any gap are what the checkpoint
/// stores, so a resume reuses them and never decodes the chunk a third time.
///
/// `language` is the one the first answer was asked for in, when the chunk is
/// decoded again in the run's (story Q23): so is the second.
async fn retried_after_a_loop<A, R, C>(
    chunk: &PlannedChunk,
    decoded: TimeRange,
    pcm: &SpeechPcm,
    work: ChunkWork<'_, A, R, C>,
    language: Option<SpokenLanguage>,
    first: ValidatedChunk,
    first_raw: ProviderChunkOutput,
) -> Result<KeptAnswer, AsrFailure>
where
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
{
    let loops = ChunkLoops::of(&first);
    if !loops.calls_for_a_retry() {
        return Ok(KeptAnswer::as_is(first, first_raw));
    }
    let bounds = work.bounds;
    stop_if_cancelled(work.cancellation, AsrStage::Recognition)?;
    let second = match language {
        None => work.recognizer.recognize_again(chunk, pcm).await,
        Some(language) => {
            work.recognizer
                .recognize_in(chunk, pcm, language, DecodingPass::AfterALoop)
                .await
        }
    };
    let second = match second {
        Ok(Some(second)) => second,
        Err(SpeechRecognitionError::Cancelled) => {
            return Err(AsrFailure::at(
                AsrStage::Recognition,
                SpeechRecognitionError::Cancelled.into(),
            ));
        }
        Ok(None) | Err(_) => return Ok(KeptAnswer::as_is(first, first_raw)),
    };
    let second_raw = second.clone();
    let Ok(retried) = validate_chunk_output(chunk, decoded, bounds, second) else {
        return Ok(KeptAnswer::as_is(first, first_raw));
    };
    Ok(match loops.judge(&retried) {
        LoopRetryVerdict::KeepRetryWithGap => {
            let dropped_loop = loops.stretches_lost_to(&retried);
            match retried.with_dropped_loop(&dropped_loop, bounds) {
                Some(validated) => KeptAnswer {
                    validated,
                    raw: second_raw,
                    dropped_loop,
                },
                // A gap that cannot be recorded would be a silent loss.
                None => KeptAnswer::as_is(first, first_raw),
            }
        }
        LoopRetryVerdict::KeepFirst => KeptAnswer::as_is(first, first_raw),
    })
}

/// Whether the recognizer was asked for this chunk: its answer was kept or
/// refused as a whole. A gap (no audio, silence, under the floor) was decided
/// without it.
const fn answered_by_the_recognizer(outcome: &CheckpointOutcome) -> bool {
    matches!(
        outcome,
        CheckpointOutcome::Recognised { .. } | CheckpointOutcome::Unusable { .. }
    )
}

/// Refuses a range outside the source and an unpinned model, then cuts the
/// range into chunks; nothing has run yet.
fn plan_run(request: &TranscribeRangeRequest<'_>) -> Result<Vec<PlannedChunk>, AsrFailure> {
    let bounds = request.source_segment.range();
    if request.range.start() < bounds.start() || request.range.end() > bounds.end() {
        return Err(AsrFailure::at(
            AsrStage::Planning,
            AsrFailureReason::InvalidRange,
        ));
    }
    if request.expected.model.profile() == AsrModelProfile::Unreviewed {
        return Err(AsrFailure::at(
            AsrStage::RecognizerIdentity,
            AsrFailureReason::UnpinnedModel,
        ));
    }
    plan_chunks(request.source_segment.id(), request.range, request.plan).map_err(|error| {
        AsrFailure::at(
            AsrStage::Planning,
            match error {
                ChunkPlanError::TooManyChunks => AsrFailureReason::TooManyChunks,
                ChunkPlanError::InvalidWindow | ChunkPlanError::InvalidOverlap => {
                    AsrFailureReason::InvalidRange
                }
            },
        )
    })
}

async fn ensure_identity<R: SpeechRecognizer>(
    recognizer: &R,
    expected: &RecognizerIdentity,
) -> Result<(), AsrFailure> {
    let actual = recognizer
        .identity()
        .await
        .map_err(|error| AsrFailure::at(AsrStage::RecognizerIdentity, error.into()))?;
    if actual != *expected {
        return Err(AsrFailure::at(
            AsrStage::RecognizerIdentity,
            AsrFailureReason::ModelChanged,
        ));
    }
    Ok(())
}

fn stop_if_cancelled<C: AsrCancellation>(
    cancellation: &C,
    stage: AsrStage,
) -> Result<(), AsrFailure> {
    if cancellation.is_cancelled() {
        return Err(AsrFailure::at(stage, AsrFailureReason::Cancelled));
    }
    Ok(())
}

/// What a run has made of its chunks so far: their records, what the merge
/// will need, the warnings that are counted per chunk and how many chunks the
/// recognizer answered, and how many of those answers were unusable.
struct Gathered {
    records: Vec<AsrChunkRecord>,
    merge_input: Vec<vsift_domain::ChunkSegments>,
    warnings: TranscriptWarnings,
    languages: Vec<Option<LanguageTag>>,
    gaps: u32,
    first_gap: Option<NonZeroU32>,
    answered: u32,
    unusable: u32,
    first: Option<UnusableChunk>,
    first_unusable_ordinal: Option<NonZeroU32>,
}

impl Gathered {
    fn with_capacity(chunks: usize) -> Self {
        Self {
            records: Vec::with_capacity(chunks),
            merge_input: Vec::with_capacity(chunks),
            warnings: TranscriptWarnings::default(),
            languages: Vec::new(),
            gaps: 0,
            first_gap: None,
            answered: 0,
            unusable: 0,
            first: None,
            first_unusable_ordinal: None,
        }
    }

    /// Records what `chunk` became.
    /// Its `language` is what the run made of it, if anything.
    fn take(&mut self, chunk: PlannedChunk, result: ChunkResult, language: Option<ChunkLanguage>) {
        match result {
            ChunkResult::Gap(outcome) => {
                self.gaps = self.gaps.saturating_add(1);
                self.first_gap.get_or_insert(chunk.ordinal());
                self.records
                    .push(AsrChunkRecord::new(chunk.clone(), outcome));
                self.merge_input.push(empty_chunk(chunk));
            }
            ChunkResult::Transcribed { audio, validated } => {
                self.answered = self.answered.saturating_add(1);
                self.records.push(
                    AsrChunkRecord::new(chunk, AsrChunkOutcome::Transcribed { audio })
                        .with_language(language),
                );
                let (segments, named, chunk_warnings) = validated.into_parts();
                self.warnings.extend(&chunk_warnings);
                // A chunk without a word has no language: what the recogniser
                // names over music or silence says nothing about the run.
                if !segments.segments.is_empty() {
                    self.languages.push(named);
                }
                self.merge_input.push(segments);
            }
            ChunkResult::Unusable { audio, error } => {
                self.answered = self.answered.saturating_add(1);
                self.unusable = self.unusable.saturating_add(1);
                self.first.get_or_insert(UnusableChunk {
                    index: chunk.index(),
                    window: chunk.window(),
                    error,
                });
                self.first_unusable_ordinal.get_or_insert(chunk.ordinal());
                self.records.push(AsrChunkRecord::new(
                    chunk.clone(),
                    AsrChunkOutcome::Unusable { audio },
                ));
                // It owns its core like any chunk, with nothing heard in it, so
                // a neighbour's copy of speech that falls there is kept.
                self.merge_input.push(empty_chunk(chunk));
            }
        }
    }

    /// Counts the chunks that were recorded as gaps, quiet or not, under their
    /// warnings.
    fn count_gaps(&mut self) {
        let gaps = self.gap_warnings();
        self.warnings.extend(&gaps);
    }

    /// The warnings that count the chunks recorded as gaps so far.
    fn gap_warnings(&self) -> TranscriptWarnings {
        let mut warnings = TranscriptWarnings::default();
        if let Some(first) = self.first_gap {
            warnings.add(TranscriptWarningKind::SilentChunksSkipped, self.gaps, first);
        }
        if let Some(first) = self.first_unusable_ordinal {
            warnings.add(
                TranscriptWarningKind::ProviderChunksRejected,
                self.unusable,
                first,
            );
        }
        warnings
    }

    /// The failure of the run, if it is certain by now: `done` of `planned`
    /// chunks are finished, and the unusable ones are already more than half
    /// of every chunk the recognizer could still have answered
    /// ([`unusable_chunks_end_the_run`] over the answered ones plus all that
    /// remain). With none left, that is the final verdict.
    fn failure(&self, planned: u32, done: u32) -> Option<AsrRunFailure> {
        let first = self.first?;
        let remaining = planned.saturating_sub(done);
        unusable_chunks_end_the_run(self.unusable, self.answered.saturating_add(remaining)).then(
            || AsrRunFailure {
                failure: AsrFailure::at(
                    AsrStage::OutputValidation,
                    AsrFailureReason::MalformedOutput(UnusableChunks {
                        unusable: self.unusable,
                        answered: self.answered,
                        planned,
                        first,
                    }),
                ),
                chunk: Some(first.index),
            },
        )
    }
}

const fn empty_chunk(chunk: PlannedChunk) -> vsift_domain::ChunkSegments {
    vsift_domain::ChunkSegments {
        chunk,
        segments: Vec::new(),
        unplaced: Vec::new(),
        wordless: None,
    }
}

/// The language every transcribed chunk reported, or `None` when any chunk
/// reported none or they disagree.
fn agreed_language(languages: Vec<Option<LanguageTag>>) -> Option<LanguageTag> {
    let mut agreed: Option<LanguageTag> = None;
    for language in languages {
        let language = language?;
        match &agreed {
            Some(existing) if *existing != language => return None,
            Some(_) => {}
            None => agreed = Some(language),
        }
    }
    agreed
}

/// The revision a retranscription supersedes and the range it replaces there.
#[derive(Clone, Copy, Debug)]
pub struct RevisionSplice<'a> {
    /// The superseded revision: the session's newest when the run started.
    pub base: &'a TranscriptRevision,
    /// The replaced range. It is the requested range widened to whole base
    /// segments ([`TranscriptRevision::snap_to_segments`]) and must be exactly
    /// the range the run covered.
    pub replaced_range: TimeRange,
}

/// Inputs that identify and place one local-ASR revision.
#[derive(Clone, Debug)]
pub struct AsrRevisionRequest<'a> {
    /// Session that will hold the revision.
    pub session_id: &'a SessionId,
    /// Source the revision describes.
    pub source_id: &'a SourceId,
    /// Source segment the run covered.
    pub source_segment: &'a SourceSegment,
    /// Revision number within the session.
    pub number: NonZeroU32,
    /// The completed run.
    pub transcription: AsrTranscription,
    /// The revision this one supersedes and splices into, if the session
    /// already had one.
    pub splice: Option<RevisionSplice<'a>>,
}

/// The range a retranscription replaces: the whole source without a
/// request, the request itself when there is no revision yet, and otherwise
/// the request widened to whole segments of the newest revision
/// ([`TranscriptRevision::snap_to_segments`]).
///
/// A job commits only if this range is unchanged when it commits: widening
/// over a newer revision that another run committed meanwhile may cut
/// different segments.
#[must_use]
pub fn retranscription_range(
    newest: Option<&TranscriptRevision>,
    requested: Option<TimeRange>,
    source: TimeRange,
) -> TimeRange {
    match (newest, requested) {
        (_, None) => source,
        (Some(newest), Some(range)) => newest.snap_to_segments(range),
        (None, Some(range)) => range,
    }
}

/// One segment of a revision being assembled, before ordinals are assigned.
enum Assembled<'a> {
    /// Recognised by this run.
    Own(MergedSegment),
    /// Carried unchanged from the superseded revision.
    Carried(&'a TranscriptSegment, CarriedFrom),
}

impl Assembled<'_> {
    fn order_key(&self) -> (MediaTime, MediaTime, u8) {
        match self {
            Self::Carried(segment, _) => (segment.range().start(), segment.range().end(), 0),
            Self::Own(merged) => (
                merged.segment.range().start(),
                merged.segment.range().end(),
                1,
            ),
        }
    }
}

/// Identifies a completed run as a transcript revision.
///
/// The revision identity is derived from the session, revision number, source
/// segment, run provenance (provider, model, settings, plan, stream and covered
/// range) and what it supersedes, so the same run over the same audio always
/// names itself the same way. Segment identities follow from the revision and
/// ordinal, as for imports.
///
/// With a [`RevisionSplice`] the result is a complete revision (D3): every
/// segment of the superseded revision outside the replaced range is carried
/// with its original text, timing and provenance, and the run's segments fill
/// the range, except where the run could not read the audio: a segment of the
/// superseded revision that reaches into a part of the range that the run left
/// unread ([`AsrRun::unusable_gaps`]) and that none of the run's own text
/// overlaps is carried too, because a run that failed to read a stretch must
/// not delete what the session already had there ([`EarlierTextRule`], #353).
/// The revision also records what the superseded revision left untranscribed
/// outside the range where a window or file it carries would be counted over it
/// ([`TranscriptRevision::carried_untranscribed`]), which its coverage needs and
/// no run it carries tells; a chain that left no part unread records nothing.
/// Carried segments get new
/// identities in this revision, so the
/// superseded revision's records stay valid and are never overwritten, and
/// each names the revision and segment that first produced it
/// ([`CarriedFrom`]). A run that recognised no speech still yields a revision
/// (with no new segment and a [`TranscriptWarningKind::NoSpeechRecognised`]
/// warning, unless some of its audio was unusable: it has not heard that there
/// was none), so the attempt and its chunk outcomes are recorded.
///
/// # Errors
///
/// Returns [`TranscriptBuildError::Invalid`] when the splice does not match
/// the run (another source, a different range, or a revision number that does
/// not follow the superseded one) or the assembly violates an invariant.
pub fn build_asr_revision(
    request: AsrRevisionRequest<'_>,
) -> Result<TranscriptRevision, TranscriptBuildError> {
    TranscriptRevision::new(assemble_asr_revision(request)?).map_err(TranscriptBuildError::Invalid)
}

/// The **open** revision a run that publishes as it goes has settled so far
/// (ADR 0033): the first segments of the revision [`build_asr_revision`] will
/// build when the run ends, with the same identities, times and text, and
/// nothing a chunk still to come could change.
///
/// `request.transcription` is the run so far: its chunks that are finished
/// with their outcomes and the rest [`AsrChunkOutcome::Pending`], and as its
/// segments and unplaced stretches what [`vsift_domain::settled_merge`] settled
/// before `settled_until`. The revision is assembled exactly as the sealed one
/// is, then cut at the first segment that a later publication could precede or
/// change:
///
/// - a segment of the run that ends after `settled_until`;
/// - a segment of the superseded revision inside the replaced range that
///   reaches past `settled_until`: whether it is kept depends on chunks still
///   to come ([`EarlierTextRule`]), and it would sort before what follows it;
/// - anything after the replaced range, which the run carries at the seal.
///
/// The open revision is published until the start of the first segment cut
/// away (or `settled_until`, if that is earlier): no later segment starts
/// before it.
///
/// # Errors
///
/// As [`build_asr_revision`].
pub fn build_open_asr_revision(
    request: AsrRevisionRequest<'_>,
    settled_until: MediaTime,
) -> Result<TranscriptRevision, TranscriptBuildError> {
    let reach_back = request.splice.map_or(settled_until, |splice| {
        let replaced = splice.replaced_range;
        splice
            .base
            .segments()
            .iter()
            .filter(|segment| {
                let range = segment.range();
                range.start() >= replaced.start()
                    && range.start() < settled_until
                    && range.end() > settled_until
            })
            .map(|segment| segment.range().start())
            .fold(settled_until, MediaTime::min)
    });
    let mut parts = assemble_asr_revision(request)?;
    let kept = parts
        .segments
        .iter()
        .take_while(|segment| segment.range().end() <= reach_back)
        .count();
    let published_until = parts.segments.get(kept).map_or(reach_back, |first_cut| {
        first_cut.range().start().min(reach_back)
    });
    parts.segments.truncate(kept);
    let segments = &parts.segments;
    parts.inherited.retain(|inherited| {
        segments.iter().any(|segment| {
            segment
                .carried_from()
                .is_some_and(|carried| carried.revision() == inherited.id())
        })
    });
    parts
        .unplaced
        .retain(|stretch| stretch.end() <= published_until);
    parts
        .wordless
        .retain(|stretch| stretch.end() <= published_until);
    TranscriptRevision::new_open(parts, published_until).map_err(TranscriptBuildError::Invalid)
}

/// The **stopped** revision a run seals when it is cancelled, or fails in a
/// way it cannot resume from, after it published `open` (ADR 0033, D1).
///
/// Nothing published is taken back: the stopped revision holds every segment
/// of `open`, with the same identities, and after them the text of `base` (the
/// revision `open` supersedes) that starts at or after the time `open` is
/// published until and that [`EarlierTextRule::stopped_at`] keeps: everything
/// after the replaced range, and inside it the text where the run wrote nothing.
/// Every chunk `open` had not published is [`AsrChunkOutcome::NotReached`]: a
/// search counts the run's own reading only before that time.
///
/// # Errors
///
/// [`TranscriptBuildError::Invalid`] when `open` is not an open local-ASR
/// revision, `base` is not the revision it supersedes, or the assembly violates
/// an invariant.
pub fn build_stopped_asr_revision(
    open: &TranscriptRevision,
    base: Option<&TranscriptRevision>,
) -> Result<TranscriptRevision, TranscriptBuildError> {
    let invalid = TranscriptBuildError::Invalid(TranscriptRevisionError::InvalidGrowth);
    let (TranscriptProvenance::LocalAsr(open_run), Some(stopped_at)) =
        (open.provenance(), open.published_until())
    else {
        return Err(invalid);
    };
    if base.map(TranscriptRevision::id) != open.supersedes() {
        return Err(invalid);
    }
    let chunks = open_run
        .chunks()
        .iter()
        .map(|record| match record.outcome() {
            AsrChunkOutcome::Pending => {
                AsrChunkRecord::new(record.chunk().clone(), AsrChunkOutcome::NotReached)
            }
            _ => record.clone(),
        })
        .collect();
    let run = AsrRun::new(AsrRunParts {
        provider: open_run.provider().clone(),
        model: open_run.model().clone(),
        decoding: open_run.decoding(),
        plan: open_run.plan(),
        threads: open_run.threads(),
        audio_stream: open_run.audio_stream(),
        chunks,
    })
    .map(|run| {
        run.with_prompt_terms(open_run.prompt_terms().cloned())
            .with_given_language(open_run.given_language())
    })
    .map_err(TranscriptBuildError::Invalid)?;
    let mut segments = open.segments().to_vec();
    let mut inherited = open.inherited().to_vec();
    let mut carried_untranscribed = open.carried_untranscribed().to_vec();
    if let (Some(base), Some(replaced)) = (base, open.replaced_range()) {
        let rule = EarlierTextRule::new(
            replaced,
            &run,
            segments
                .iter()
                .filter(|segment| segment.carried_from().is_none())
                .map(TranscriptSegment::range),
        )
        .stopped_at(stopped_at);
        let splice = RevisionSplice {
            base,
            replaced_range: replaced,
        };
        let (carried, carried_from) = carried_segments(splice, &rule, |segment| {
            segment.range().start() >= stopped_at
        })?;
        for entry in carried_from {
            if !inherited.iter().any(|known| known.id() == entry.id()) {
                inherited.push(entry);
            }
        }
        // Ordinals continue after the published segments.
        let added = identified_segments_from(open.id(), segments.len(), carried)?;
        segments.extend(added);
        carried_untranscribed = base.carried_untranscribed_for(replaced, &inherited);
    }
    TranscriptRevision::new_stopped(
        TranscriptRevisionParts {
            id: open.id().clone(),
            number: NonZeroU32::new(open.number()).ok_or(invalid)?,
            source_id: open.source_id().clone(),
            source_segment: open.source_segment().clone(),
            provenance: TranscriptProvenance::LocalAsr(run),
            supersedes: open.supersedes().cloned(),
            replaced_range: open.replaced_range(),
            inherited,
            carried_untranscribed,
            unplaced: open.unplaced().to_vec(),
            wordless: open.wordless().to_vec(),
            language: open.language().cloned(),
            segments,
            warnings: open.warnings().clone(),
        },
        stopped_at,
    )
    .map_err(TranscriptBuildError::Invalid)
}

/// Every part of the revision a run builds, before it is validated as sealed
/// or open.
fn assemble_asr_revision(
    request: AsrRevisionRequest<'_>,
) -> Result<TranscriptRevisionParts, TranscriptBuildError> {
    let transcription = request.transcription;
    let run = &transcription.run;
    let covered = run.covered_range().ok_or(TranscriptBuildError::Invalid(
        TranscriptRevisionError::InvalidAsrRun,
    ))?;
    if let Some(splice) = &request.splice
        && (splice.replaced_range != covered
            || splice.base.source_id() != request.source_id
            || splice.base.source_segment() != request.source_segment
            || request.number.get() <= splice.base.number())
    {
        return Err(TranscriptBuildError::Invalid(
            TranscriptRevisionError::InvalidSupersession,
        ));
    }
    let supersedes = request.splice.map(|splice| splice.base.id().clone());
    // Only a prompted run, or one whose language was given, adds a line, so
    // every other revision keeps the identity it had before either existed
    // (ADR 0040 section 4).
    let person_lines = person_lines(
        run.prompt_terms(),
        run.given_language().map(GivenLanguage::code),
    );
    let identity_parts: &[&str] = &[
        request.session_id.as_str(),
        &request.number.get().to_string(),
        request.source_segment.id().as_str(),
        run.provider().provider().identifier(),
        run.provider().executable_sha256().as_str(),
        run.model().profile().identifier(),
        run.model().sha256().as_str(),
        run.decoding().identifier(),
        &run.plan().window_us().to_string(),
        &run.plan().overlap_us().to_string(),
        &run.threads().get().to_string(),
        &run.audio_stream().to_string(),
        &covered.start().as_micros().to_string(),
        &covered.end().as_micros().to_string(),
        supersedes.as_ref().map_or("", |id| id.as_str()),
    ];
    let mut parts = identity_parts.to_vec();
    parts.extend(person_lines.iter().map(String::as_str));
    let revision_id = TranscriptRevisionId::parse(derived_identity(
        "trv_",
        "vsift.transcript-revision.local-asr.v1",
        &parts,
    ))
    .map_err(|_| TranscriptBuildError::Invalid(TranscriptRevisionError::InvalidIdentity))?;
    // A run that could not use some answer, stopped before a chunk, or has not
    // published a chunk yet has not heard all of its range.
    let any_unusable = run.chunks().iter().any(|record| {
        record.outcome().left_unread() || record.outcome() == AsrChunkOutcome::Pending
    });
    let mut warnings = transcription.warnings;
    // "No speech was recognised" is a statement about the whole range, so it is
    // made only by a run that read all of it: a run that could not use its
    // answer for some audio has not heard that there was none (#353).
    if transcription.segments.is_empty() && !any_unusable {
        warnings.add(
            TranscriptWarningKind::NoSpeechRecognised,
            1,
            NonZeroU32::MIN,
        );
    }
    let (mut assembled, inherited, carried_untranscribed) = match request.splice {
        Some(splice) => {
            let rule = EarlierTextRule::new(
                splice.replaced_range,
                run,
                transcription
                    .segments
                    .iter()
                    .map(|merged| merged.segment.range()),
            );
            let (carried, inherited) = carried_segments(splice, &rule, |_| true)?;
            // What the superseded revision left untranscribed outside this
            // run's range stays so wherever a window or file this revision
            // carries would otherwise be counted over it; the run that left it
            // may not be recorded here at all. Nothing else is recorded, so a
            // chain that never left a part unread, or words that no segment
            // holds, is written as it always was.
            let untranscribed = splice
                .base
                .carried_untranscribed_for(splice.replaced_range, &inherited);
            (carried, inherited, untranscribed)
        }
        None => (Vec::new(), Vec::new(), Vec::new()),
    };
    assembled.extend(transcription.segments.into_iter().map(Assembled::Own));
    // Stable: ties keep carried segments first, then provider order.
    assembled.sort_by_key(Assembled::order_key);
    let segments = identified_segments(&revision_id, assembled)?;
    Ok(TranscriptRevisionParts {
        id: revision_id,
        number: request.number,
        source_id: request.source_id.clone(),
        source_segment: request.source_segment.clone(),
        provenance: TranscriptProvenance::LocalAsr(transcription.run),
        supersedes,
        replaced_range: request.splice.map(|splice| splice.replaced_range),
        inherited,
        carried_untranscribed,
        unplaced: transcription.unplaced,
        wordless: transcription.wordless,
        language: transcription.language,
        segments,
        warnings,
    })
}

/// Gives assembled segments their ordinals and identities in `revision_id`.
fn identified_segments(
    revision_id: &TranscriptRevisionId,
    assembled: Vec<Assembled<'_>>,
) -> Result<Vec<TranscriptSegment>, TranscriptBuildError> {
    identified_segments_from(revision_id, 0, assembled)
}

/// [`identified_segments`] for segments that follow `before` segments the
/// revision already holds: the first gets the ordinal `before + 1`.
fn identified_segments_from(
    revision_id: &TranscriptRevisionId,
    before: usize,
    assembled: Vec<Assembled<'_>>,
) -> Result<Vec<TranscriptSegment>, TranscriptBuildError> {
    let mut segments = Vec::with_capacity(assembled.len());
    for (index, entry) in assembled.into_iter().enumerate() {
        let ordinal = u32::try_from(before + index + 1)
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or(TranscriptBuildError::Invalid(
                TranscriptRevisionError::TooManySegments,
            ))?;
        let id = transcript_segment_id(revision_id, ordinal.get())
            .map_err(TranscriptBuildError::Invalid)?;
        segments.push(match entry {
            Assembled::Own(merged) => {
                let segment = merged.segment;
                TranscriptSegment::new(TranscriptSegmentParts {
                    id,
                    ordinal,
                    range: segment.range(),
                    text: segment.text().clone(),
                    speaker: None,
                    confidence: segment.confidence(),
                    origin: SegmentOrigin::Asr {
                        chunk: merged.chunk,
                        provider_start: segment.provider_start(),
                        provider_end: segment.provider_end(),
                        trimmed: segment.trimmed(),
                    },
                })
            }
            Assembled::Carried(segment, carried_from) => {
                TranscriptSegment::new(TranscriptSegmentParts {
                    id,
                    ordinal,
                    range: segment.range(),
                    text: segment.text().clone(),
                    speaker: segment.speaker().cloned(),
                    confidence: segment.confidence(),
                    origin: segment.origin(),
                })
                .with_carried_from(carried_from)
            }
        });
    }
    Ok(segments)
}

/// The superseded revision's segments that the new revision keeps, each naming
/// its originating revision and segment, and the provenance of every revision
/// they originate in, in order of first use.
///
/// Those are the segments `rule` carries ([`EarlierTextRule`], #353): the
/// segments outside the replaced range, and, inside it, the segments that reach
/// into a part of it that the run could not read and that none of the run's own
/// text overlaps. A run that could not read a stretch must not delete the text
/// the session already had there, so that text is kept whole, as it was, with
/// its original provenance; everything else inside the range is replaced, as
/// before.
fn carried_segments<'a>(
    splice: RevisionSplice<'a>,
    rule: &EarlierTextRule,
    wanted: impl Fn(&TranscriptSegment) -> bool,
) -> Result<(Vec<Assembled<'a>>, Vec<InheritedRevision>), TranscriptBuildError> {
    let base = splice.base;
    let mut carried = Vec::new();
    let mut inherited: Vec<InheritedRevision> = Vec::new();
    for segment in base.segments() {
        if !rule.carries(segment.range()) || !wanted(segment) {
            continue;
        }
        let (origin, source) = match segment.carried_from() {
            Some(carried_from) => (
                carried_from.clone(),
                base.inherited()
                    .iter()
                    .find(|entry| entry.id() == carried_from.revision())
                    .cloned()
                    .ok_or(TranscriptBuildError::Invalid(
                        TranscriptRevisionError::InvalidCarriedSegment,
                    ))?,
            ),
            None => (
                CarriedFrom::new(base.id().clone(), segment.id().clone()),
                InheritedRevision::new(
                    base.id().clone(),
                    base.provenance().clone(),
                    base.language().cloned(),
                ),
            ),
        };
        if !inherited.iter().any(|entry| entry.id() == source.id()) {
            inherited.push(source);
        }
        carried.push(Assembled::Carried(segment, origin));
    }
    Ok((carried, inherited))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod chain_tests;

#[cfg(test)]
mod loop_retry_tests;

#[cfg(test)]
mod language_tests;

#[cfg(test)]
mod prompted_tests;

#[cfg(test)]
mod identity_read_tests;

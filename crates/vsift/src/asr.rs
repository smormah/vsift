//! Local speech recognition of a session's source: `transcript retranscribe`.
//!
//! [`Engine::retranscribe`] is the only way local ASR is requested (maintainer
//! decision D1, ADR 0017). `ingest` and `transcript get` never resolve
//! whisper.cpp or a model. The operation resolves every dependency and
//! identifies the model before anything runs, refuses a model that is not a
//! reviewed pinned profile (D5), runs the media-tool preflight and then the
//! local-ASR preflight, and only then holds the session, decodes speech from
//! its committed private source copy and recognises it in a private work
//! directory inside the session. The copy is bound for the whole run (issue
//! #148): hashed once when it is opened, compared by on-disk identity before
//! every `FFprobe` and `FFmpeg` call, and hashed again before the new revision
//! is committed with one generation publication. A failure, a changed copy or
//! a cancellation commits nothing.
//!
//! Since P10 the run is a recoverable job (ADR 0020): the application's
//! `run_retranscription` owns the retry table, the chunk checkpoints and the
//! exactly-once commit; this module resolves the request into the job's keys
//! and supplies the ports.

use std::{
    ffi::OsStr,
    future::Future,
    num::NonZeroU16,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex},
    time::Duration,
};

use vsift_application::{
    AsrFailure, AsrFailureReason, AsrStage, CachedMediaToolVerification, ChunkSeed, CommitGuard,
    DecodingPass, JobRecord, JobReport, JobRequest, JobSpec, LocalAsrVerification,
    LocalAsrVerificationFailure, LocalAsrVerifier, MediaToolCheck, MediaToolFailure,
    MediaToolFingerprint, MediaToolPreflightFailure, MediaToolPreflightOutcome,
    MediaToolVerificationCache, OperationLookup, RecognitionScope, RecognizerIdentity,
    RetranscriptionPorts, RetranscriptionRun, RevisionStore, SessionStorageError, SourceProbeError,
    SpeechPcm, SpeechRecognitionError, SpeechRecognizer, TranscribeRangeRequest, job_id,
    lookup_operation, preflight_local_asr, recognition_key, retranscribe_operation_key,
    retranscribe_request_digest, retranscription_range, run_retranscription, seed_key,
    whole_file_source_segment,
};
use vsift_domain::{
    AdmissionWait, AsrModelProfile, CheckpointOutcome, ChunkPlan, DetectionReading, JobId,
    LanguageChoice, MediaSelection, MediaTime, OperationId, PlannedChunk, PromptTerms,
    ProviderChunkOutput, RecognitionKey, ReviewedAsrModel, RuntimeDependency, SessionId,
    SessionPhase, SpokenLanguage, TimeRange, TranscriptRevision, plan_chunks,
};
use vsift_infrastructure::{
    BoundSource, ExecutableResolutionError, ExecutableResolver, FfmpegMedia, FfmpegSpeechAudio,
    FilesystemMediaToolVerificationCache, FilesystemSessionStore, FixtureAsrVerifier,
    LocalAsrFiles, MediaError, MediaProviderConformance, MediaToolVerificationAuthority,
    ProcessCancellation, ProcessWorkingDirectory, SessionStatus, SourceError, TokioRetryTimer,
    TrustedExecutable, WhisperCli, WhisperError, WhisperSpeechRecognizer, expected_whisper_model,
    local_asr_fingerprint, media_tool_fingerprint, reviewed_compatibility_policy,
};

use crate::{
    engine::Engine,
    error::{EngineError, ExecutableRejection, SessionRootError, job_failure_code},
    managed::ManagedLookup,
    progress::ProgressObserver,
    sessions::SessionSnapshot,
    verification::Cancellation,
};

/// A request to transcribe a session's speech locally with whisper.cpp.
#[derive(Clone, Debug)]
pub struct RetranscribeRequest {
    /// Session whose committed source is transcribed.
    pub session: SessionId,
    /// Source range to transcribe; `None` transcribes the whole source.
    pub range: Option<RetranscribeRange>,
    /// The caller's operation id (maintainer decision D-1): a retry with the
    /// same id and request continues its job or returns its committed result
    /// without a new generation; the same id with another request is
    /// [`EngineError::IdempotencyConflict`]. `None` treats every request as
    /// new work (an identical one still continues an interrupted job).
    pub operation_id: Option<OperationId>,
    /// Signal that stops the run at its next provider boundary; nothing is
    /// committed after it fires, and the job stays resumable.
    pub cancellation: Cancellation,
    /// Receives `recognising_speech` progress in chunks (P11): 0 of the
    /// plan once it is made, then each chunk, reused ones included. A replay
    /// reports nothing.
    pub progress: ProgressObserver,
    /// How the run waits for its admission weight (its recognizer threads)
    /// when the root is busy: [`AdmissionWait::Immediate`] for interactive
    /// commands, which keep P10's two bounded retries, or a bounded wait of
    /// at most 60 s for a job host, after which the run answers
    /// [`EngineError::AdmissionBusy`] with a retry hint.
    pub admission: AdmissionWait,
    /// When the run publishes its revision (ADR 0033): as it goes, so that
    /// readers see it grow, or only when it ends.
    pub publication: RetranscribePublication,
    /// How much of the root's admission capacity the recognition takes (ADR
    /// 0033, D4): all of it, or one unit less for a background run. It caps
    /// whisper.cpp's threads; a host's recognizer reports its own.
    pub share: crate::RecognitionShare,
    /// Raw chunk answers shared with other runs of the same recognition (ADR
    /// 0033, D5): the run keeps its own in it and takes those of a chunk with
    /// the same window instead of recognising it again. `None` shares nothing.
    pub seed: Option<RecognitionSeed>,
    /// The person's terms (`--terms`, ADR 0040), which one more decoding of
    /// each chunk is prompted with; `None` for none. They bind the request digest and the job, so
    /// the same operation id with other terms is
    /// [`EngineError::IdempotencyConflict`]. Only whisper.cpp takes them: a
    /// host's recognizer is refused ([`EngineError::TermsNeedWhisper`]).
    pub terms: Option<PromptTerms>,
    /// What the person said of the recording's language (`--language`, story
    /// Q23). [`LanguageChoice::Unsaid`] keeps a language a person gave for an
    /// earlier run that covered all of this one's range
    /// ([`LanguageChoice::over`]). Like the terms it binds the request digest
    /// and the job, and only whisper.cpp takes it: a host's recognizer is
    /// refused ([`EngineError::LanguageNeedsWhisper`]).
    pub language: LanguageChoice,
}

/// Most chunk answers a [`RecognitionSeed`] keeps: a first window of at most
/// [`vsift_domain::MAX_FIRST_WINDOW_MICROS`] plans at most 72 R0 chunks.
const MAX_SEED_ANSWERS: usize = 96;

/// Raw chunk answers held in memory for a later run of the same recognition
/// (ADR 0033, D5; see [`vsift_application::ChunkSeed`]). Cheap to clone; every
/// clone shares the same answers. They live as long as the process: a runner
/// that dies loses them, and the later run recognises those chunks itself.
#[derive(Clone, Default)]
pub struct RecognitionSeed(Arc<Mutex<Vec<SeedAnswer>>>);

struct SeedAnswer {
    key: RecognitionKey,
    window: TimeRange,
    outcome: CheckpointOutcome,
}

impl RecognitionSeed {
    /// An empty seed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// How many answers it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.lock().map_or(0, |answers| answers.len())
    }

    /// Whether it holds none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl std::fmt::Debug for RecognitionSeed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RecognitionSeed")
            .field("answers", &self.len())
            .finish()
    }
}

impl ChunkSeed for RecognitionSeed {
    fn keep(&self, key: &RecognitionKey, window: TimeRange, outcome: &CheckpointOutcome) {
        if let Ok(mut answers) = self.0.lock()
            && answers.len() < MAX_SEED_ANSWERS
            && !answers
                .iter()
                .any(|answer| answer.key == *key && answer.window == window)
        {
            answers.push(SeedAnswer {
                key: key.clone(),
                window,
                outcome: outcome.clone(),
            });
        }
    }

    fn find(&self, key: &RecognitionKey, window: TimeRange) -> Option<CheckpointOutcome> {
        self.0.lock().ok().and_then(|answers| {
            answers
                .iter()
                .find(|answer| answer.key == *key && answer.window == window)
                .map(|answer| answer.outcome.clone())
        })
    }
}

/// When a retranscription publishes its revision (ADR 0033).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RetranscribePublication {
    /// Only when the run ends, in one generation, as before 0.3.0: a quick or
    /// queued run, and a worker's step.
    #[default]
    AtTheSeal,
    /// As it goes: what the run has settled, at most once every `interval`
    /// and in at most [`vsift_domain::MAX_TRANSCRIPT_PARTS`] parts. A run that
    /// is cancelled, or fails in a way it cannot resume from, then keeps what
    /// it published as a stopped revision.
    AsItGoes {
        /// The least time between two parts.
        interval: std::time::Duration,
    },
}

/// The interval a watched run publishes at (ADR 0033, D7): about ten
/// seconds.
pub const PUBLICATION_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);

/// A half-open source range to retranscribe, in microseconds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RetranscribeRange {
    /// Inclusive source-timeline start.
    pub from_micros: u64,
    /// Exclusive source-timeline end.
    pub to_micros: u64,
}

/// What the recoverable job behind a retranscription did (P10, ADR 0020).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JobSummary {
    job_id: JobId,
    operation_id: OperationId,
    resumed: bool,
    chunks_reused: u32,
    checkpoints_discarded: u32,
    replayed: bool,
    admission_wait: Duration,
}

impl JobSummary {
    pub(crate) fn from_report(report: JobReport) -> Self {
        Self {
            job_id: report.job_id,
            operation_id: report.operation_id,
            resumed: report.resumed,
            chunks_reused: report.chunks_reused,
            checkpoints_discarded: report.checkpoints_discarded,
            replayed: report.replayed,
            admission_wait: report.admission_wait,
        }
    }

    /// Time the run waited for admission capacity (a bounded
    /// [`AdmissionWait`] only; zero otherwise), which a worker reports as a
    /// step's `admission_wait_ms`.
    #[must_use]
    pub const fn admission_wait(&self) -> Duration {
        self.admission_wait
    }

    /// The job: derived from the session and the request's operation key,
    /// so running the same request again finds it.
    #[must_use]
    pub const fn job_id(&self) -> &JobId {
        &self.job_id
    }

    /// The operation the result is recorded under: the caller's operation
    /// id, or the commit's own when the caller gave none. A retry with it
    /// returns this result.
    #[must_use]
    pub const fn operation_id(&self) -> &OperationId {
        &self.operation_id
    }

    /// Whether an interrupted run of the job was continued.
    #[must_use]
    pub const fn resumed(&self) -> bool {
        self.resumed
    }

    /// Chunks taken from the interrupted run's checkpoints.
    #[must_use]
    pub const fn chunks_reused(&self) -> u32 {
        self.chunks_reused
    }

    /// Checkpoints found unusable and recognised again.
    #[must_use]
    pub const fn checkpoints_discarded(&self) -> u32 {
        self.checkpoints_discarded
    }

    /// Whether the revision is an earlier commit returned again, without a
    /// new generation.
    #[must_use]
    pub const fn replayed(&self) -> bool {
        self.replayed
    }
}

/// A committed retranscription.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetranscribeOutcome {
    session: SessionSnapshot,
    requested: Option<TimeRange>,
    revision: TranscriptRevision,
    job: JobSummary,
}

impl RetranscribeOutcome {
    /// Session state after the revision was committed.
    #[must_use]
    pub const fn session(&self) -> &SessionSnapshot {
        &self.session
    }

    /// The range the caller asked for, or `None` for the whole source.
    #[must_use]
    pub const fn requested(&self) -> Option<TimeRange> {
        self.requested
    }

    /// The new revision, now the session's newest (or, when replayed, the
    /// revision the earlier commit made).
    #[must_use]
    pub const fn revision(&self) -> &TranscriptRevision {
        &self.revision
    }

    /// What the job behind the result did.
    #[must_use]
    pub const fn job(&self) -> &JobSummary {
        &self.job
    }
}

/// Which recognizer a retranscription uses.
pub(crate) enum SelectedRecognizer<'a> {
    /// whisper.cpp with the configured model, run in a work directory.
    Whisper(WhisperCli),
    /// The embedding host's recognizer and verifier.
    Host(&'a HostAsr),
}

/// The closing verification before each commit attempt: the session's source
/// copy must still hold the committed bytes (issue #148).
struct SourceUnchanged<'a>(&'a BoundSource);

impl CommitGuard for SourceUnchanged<'_> {
    fn verify(&mut self) -> Result<(), SessionStorageError> {
        self.0
            .verify_unchanged()
            .map_err(|error| snapshot_storage_error(&error))
    }
}

impl Engine {
    /// Transcribes a session's speech, or one range of it, into a new revision.
    ///
    /// The whole source is transcribed when `range` is `None`. A bounded range
    /// is first widened to whole segments of the session's newest revision, and
    /// the result is a complete spliced revision: segments outside the range are
    /// carried from the newest revision with their original provenance, and the
    /// recognised segments fill the range (D3). The new revision becomes the
    /// newest, and so the default of `transcript get`; every earlier revision
    /// stays readable by identity. A run that hears no speech still commits a
    /// revision recording its chunk outcomes, with a `no_speech_recognised`
    /// warning. A chunk whose recognised output cannot be used is recorded as
    /// an unusable gap and the run goes on (the revision's chunk outcomes and
    /// its warning `provider_chunks_rejected` say so); only when most of the
    /// chunks the recogniser answered are unusable does the run fail, with
    /// [`EngineError::LocalAsrOutputUnusable`] (#353).
    ///
    /// The run is a recoverable job (P10, ADR 0020). Its identity derives
    /// from the request, so rerunning the same request after an interruption
    /// (a crash, a cancellation, a failure) continues it from its chunk
    /// checkpoints and commits the revision an uninterrupted run would; a
    /// retry with the same operation id after a commit returns that commit.
    /// A session that moved during the run (a renewal, another revision) is
    /// followed rather than reported busy after all the work.
    ///
    /// # Errors
    ///
    /// Fails before running anything for an invalid range; with an
    /// operation id, then for a missing, closed or expired session and with
    /// [`EngineError::IdempotencyConflict`] or [`EngineError::JobBusy`] for an
    /// id bound to another request or to a live job (a committed one is
    /// replayed here, before any tool is needed); then for a missing tool or
    /// model, or a model that is not a reviewed pinned profile; then (without
    /// an operation id) for a missing, closed or expired session; then for a
    /// failed media-tool or local-ASR preflight; and during the run for a
    /// source without audio, a typed recognition failure, cancellation, a
    /// storage failure (including a source copy that changed), the same job
    /// running in another process, or a range another revision changed.
    /// Nothing is committed on failure, and the job stays resumable unless
    /// the error says otherwise (a poisoned chunk, used-up attempts, a
    /// superseded range, or unusable answers for most chunks, which a resume
    /// could only repeat, end it as failed). A cancellation by the caller before the
    /// commit is [`EngineError::JobInterrupted`], naming the job to resume; a
    /// `job cancel` from another process is noticed within
    /// [`vsift_infrastructure::JOB_CANCEL_POLL`], stops the running provider
    /// and ends the run with [`EngineError::JobCancelled`].
    pub async fn retranscribe(
        &self,
        request: RetranscribeRequest,
    ) -> Result<RetranscribeOutcome, EngineError> {
        self.retranscribe_resuming(request, None).await
    }

    /// [`Self::retranscribe`], for `job resume` of `resuming` when it is
    /// given: once the request's job is known (step 6), a job other than
    /// `resuming` means the recogniser changed since `resuming` was recorded,
    /// and the run is refused with
    /// [`EngineError::JobRecordedWithAnotherRecognizer`] before anything is
    /// recognised. Without the check a resume started a fresh job beside the
    /// one asked for, or, when that job had published part of its revision,
    /// answered that a transcription was running (#678, story Q7).
    #[allow(
        clippy::too_many_lines,
        reason = "The stage order is the contract; keep it visible in one place"
    )]
    pub(crate) async fn retranscribe_resuming(
        &self,
        request: RetranscribeRequest,
        resuming: Option<&JobId>,
    ) -> Result<RetranscribeOutcome, EngineError> {
        let requested = request
            .range
            .map(|range| {
                TimeRange::new(
                    MediaTime::from_micros(range.from_micros),
                    MediaTime::from_micros(range.to_micros),
                )
                .map_err(|_| EngineError::InvalidTimeRange)
            })
            .transpose()?;
        let cancellation = request.cancellation.0.clone();
        let digest = retranscribe_request_digest(
            &request.session,
            requested,
            request.terms.as_ref(),
            request.language,
        )
        .map_err(|_| EngineError::JobInvariant)?;

        // 1. A retry with an operation id is answered first. A committed one
        // is replayed from its commit before any tool is resolved, checked or
        // run and before any hash (X-02); the same id with another request
        // is a conflict (X-03); a live job is busy. All three need only the
        // request digest and a read of the session, so a retry is answered
        // even where the tools have since gone. A request without an id
        // keeps the D5 order: nothing about the session is read before the
        // model is known to be a reviewed pinned profile.
        if let Some(operation) = &request.operation_id {
            let (store, now) = self.existing_store()?;
            let store = store.ok_or(EngineError::SessionRoot(SessionRootError::Missing))?;
            store.read_transcript_head(&request.session, now)?;
            match lookup_operation(&store, &request.session, operation, &digest, now)? {
                OperationLookup::Replay(record) => {
                    return self.replayed(&store, requested, &record, operation.clone());
                }
                OperationLookup::Busy(job) => return Err(EngineError::JobBusy { job }),
                OperationLookup::Unbound | OperationLookup::Continue(_) => {}
            }
        }

        // 2. Resolve and identify everything before anything runs.
        let tools = self.local_asr_media_tools()?;
        let allotment = self.recognizer_allotment(request.share);
        let recognizer = self.select_recognizer(allotment.threads())?;
        // Only whisper.cpp is prompted with the person's terms (ADR 0040
        // section 3): a host's recognizer has no prompt, and running it as if
        // it had one would record terms that never reached it.
        if request.terms.is_some() && matches!(recognizer, SelectedRecognizer::Host(_)) {
            return Err(EngineError::TermsNeedWhisper);
        }
        // Nor can a host's be told a language (story Q23): a run that recorded
        // one it never passed on would be a lie.
        if matches!(request.language, LanguageChoice::Given(_))
            && matches!(recognizer, SelectedRecognizer::Host(_))
        {
            return Err(EngineError::LanguageNeedsWhisper);
        }
        let identity = match &recognizer {
            SelectedRecognizer::Whisper(cli) => cli.recognizer_identity().await,
            SelectedRecognizer::Host(host) => host.recognizer.identity_boxed().await,
        }
        .map_err(|error| match error {
            SpeechRecognitionError::ModelUnavailable => EngineError::LocalAsrModelUnavailable,
            other => EngineError::LocalAsrFailed(AsrFailure {
                stage: AsrStage::RecognizerIdentity,
                reason: other.into(),
            }),
        })?;
        if identity.model.profile() == AsrModelProfile::Unreviewed {
            return Err(EngineError::LocalAsrModelNotPinned);
        }

        // 3. The session must exist and be open before minutes of work start.
        let (store, now) = self.existing_store()?;
        let store = store.ok_or(EngineError::SessionRoot(SessionRootError::Missing))?;
        // The newest revision and the generation come from one manifest, so
        // the commit below never builds on a base older than it expects.
        let (newest, status) = store.read_transcript_head(&request.session, now)?;
        // An open revision (ADR 0033) is not a base: the revision it supersedes
        // is, and only the job that publishes it may continue it (checked once
        // the request names its job, below).
        let (base, open_job) = match newest {
            Some(open) if open.state() == vsift_domain::RevisionState::Open => {
                let job = store
                    .read_open_transcript(&request.session, now)?
                    .map(|open| open.job_id);
                let base = match open.supersedes() {
                    Some(id) => Some(
                        store
                            .read_transcript_revision(&request.session, id, now)?
                            .map(|(revision, _)| revision)
                            .ok_or(EngineError::Storage(SessionStorageError::IntegrityFailure))?,
                    ),
                    None => None,
                };
                (base, job)
            }
            other => (other, None),
        };
        // A recognition reserves its weight of the root (X-07): one that
        // could never fit is refused before any work.
        admission_fits(&store, allotment.weight())?;

        // 4. Prove the tools and the recognizer work before touching user media.
        self.ensure_media_tools_verified(&tools).await?;
        let verification = self
            .ensure_local_asr_verified(&tools, &recognizer, &identity, &cancellation)
            .await?;

        // 5. Hold the session's committed source and a private work directory.
        // The copy is hashed once here, compared by identity before each
        // provider call below, and hashed again before each commit (#148).
        let bound = BoundSource::open_committed(&store, &request.session, now)
            .map_err(|error| EngineError::Storage(snapshot_storage_error(&error)))?;
        let work = store.session_work_directory(&request.session, now)?;
        let media = FfmpegMedia::new(
            tools.clone(),
            self.config().host_isolation.into_infrastructure(),
            &store,
        );
        let description = media
            .probe(&bound, cancellation.clone())
            .await
            .map_err(|error| EngineError::SourceProbe(probe_error(&error)))?;
        let stream = description
            .speech_audio_stream()
            .ok_or(EngineError::NoAudioStream)?;
        let source = whole_file_source_segment(bound.snapshot().id(), description.duration)
            .map_err(|_| EngineError::SourceProbe(SourceProbeError::InvalidSource))?;
        if let Some(range) = requested
            && range.end() > source.range().end()
        {
            return Err(EngineError::RangeOutsideSource);
        }
        let replaced = retranscription_range(base.as_ref(), requested, source.range());
        // The fixture check of step 4 ran without the terms: it proves the
        // engine and model, not a person's words, so its fingerprint holds no
        // terms (ADR 0040 section 4). Everything from here on recognises
        // prompted. The same holds for a language: the fixture is in its own.
        // One given for an earlier run holds only inside what that run covered,
        // so it needs the range this one rewrites.
        let given = request.language.over(base.as_ref(), replaced);
        let (recognizer, identity) = match recognizer {
            SelectedRecognizer::Whisper(cli) => (
                SelectedRecognizer::Whisper(
                    cli.with_prompt_terms(request.terms.clone())
                        .with_given_language(given),
                ),
                RecognizerIdentity {
                    prompt_terms: request.terms.clone(),
                    given_language: given,
                    ..identity
                },
            ),
            host @ SelectedRecognizer::Host(_) => (host, identity),
        };
        // Reported by `job status` as progress; a plan that cannot be made
        // fails the run itself at planning.
        let planned_chunks = plan_chunks(source.id(), replaced, ChunkPlan::R0)
            .ok()
            .and_then(|chunks| u32::try_from(chunks.len()).ok());

        // 6. The job the request's keys name (ADR 0020 section 4).
        let key = recognition_key(&RecognitionScope {
            session_id: &request.session,
            source_id: bound.snapshot().id(),
            audio_stream: stream,
            replaced_range: replaced,
            plan: ChunkPlan::R0,
            recognizer: &identity,
            verification: verification.as_ref(),
        })
        .map_err(|_| EngineError::JobInvariant)?;
        let seed_key = seed_key(&RecognitionScope {
            session_id: &request.session,
            source_id: bound.snapshot().id(),
            audio_stream: stream,
            replaced_range: replaced,
            plan: ChunkPlan::R0,
            recognizer: &identity,
            verification: verification.as_ref(),
        })
        .map_err(|_| EngineError::JobInvariant)?;
        let operation_key =
            retranscribe_operation_key(&key, base.as_ref().map(TranscriptRevision::id))
                .map_err(|_| EngineError::JobInvariant)?;
        let spec = JobSpec {
            session_id: request.session.clone(),
            job_id: job_id(&request.session, &operation_key)
                .map_err(|_| EngineError::JobInvariant)?,
            request_digest: digest,
            operation_key,
            recognition_key: key,
            request: JobRequest::Retranscribe {
                range: requested,
                share: request.share,
                terms: request.terms.clone(),
                language: request.language,
            },
            planned_chunks,
        };
        if let Some(resuming) = resuming
            && *resuming != spec.job_id
        {
            return Err(EngineError::JobRecordedWithAnotherRecognizer {
                session: request.session.clone(),
                job: resuming.clone(),
            });
        }
        if let Some(job) = open_job
            && job != spec.job_id
        {
            return Err(crate::jobs::open_revision_refusal(
                &store,
                &request.session,
                job,
                now,
            ));
        }

        // 7. Recognise from the job's checkpoints and the audio, assemble the
        // complete revision, verify the copy and commit exactly once. Each
        // attempt reserves the recognizer's weight of the root's capacity
        // while it recognises (SEC-20, X-07); that reservation also covers
        // the chunk decoding between recognitions, so the decoding adapter
        // takes none of its own.
        let speech_media = media.within_caller_admission();
        let audio = FfmpegSpeechAudio::new(
            &speech_media,
            &bound,
            &description,
            MediaSelection {
                video: None,
                audio: Some(stream),
            },
            cancellation.clone(),
        );
        let run = RetranscriptionRun {
            spec: &spec,
            operation_id: request.operation_id.as_ref(),
            transcribe: TranscribeRangeRequest {
                source_segment: &source,
                range: replaced,
                plan: ChunkPlan::R0,
                audio_stream: stream,
                expected: &identity,
            },
            source_id: bound.snapshot().id(),
            requested,
            base: base.as_ref(),
            observed: status.generation(),
            now,
            admission: request.admission,
            weight: allotment.weight(),
        };
        let mut guard = SourceUnchanged(&bound);
        let selected = match &recognizer {
            SelectedRecognizer::Whisper(cli) => {
                let chunks = ProcessWorkingDirectory::new(work.path()).map_err(|_| {
                    EngineError::LocalAsrFailed(AsrFailure {
                        stage: AsrStage::Planning,
                        reason: AsrFailureReason::Workspace,
                    })
                })?;
                RunRecognizer::Whisper(Box::new(WhisperSpeechRecognizer::new(
                    cli.clone(),
                    chunks,
                    cancellation.clone(),
                )))
            }
            SelectedRecognizer::Host(host) => {
                RunRecognizer::Host(HostRecognizerRef(host.recognizer.as_ref()))
            }
        };
        let progress = request.progress.for_job(&spec.job_id);
        let stopwatch = vsift_infrastructure::MonotonicStopwatch::started();
        let publication = match request.publication {
            RetranscribePublication::AtTheSeal => vsift_application::Publication::AtTheSeal,
            RetranscribePublication::AsItGoes { interval } => {
                vsift_application::Publication::AsItGoes { interval }
            }
        };
        let running = run_retranscription(
            run,
            RetranscriptionPorts {
                store: &store,
                audio: &audio,
                recognizer: &selected,
                cancellation: &cancellation,
                timer: &TokioRetryTimer,
                classify: job_failure_code,
                progress: &progress,
                publication,
                stopwatch: &stopwatch,
                seed: request
                    .seed
                    .as_ref()
                    .map(|seed| vsift_application::SeedPort {
                        seed,
                        key: &seed_key,
                    }),
            },
            &mut guard,
        );
        // A `job cancel` from another process only records the request;
        // this run notices it within the poll interval and stops its
        // provider instead of finishing the chunk first.
        let outcome = store
            .watch_for_job_cancel(&spec.session_id, &spec.job_id, &cancellation, running)
            .await
            .map_err(|error| EngineError::from_job_run(error, &request.session))?;
        drop(audio);
        drop(work);
        drop(bound);
        let now = self.now_unix_seconds()?;
        let status = crate::sessions::published_status(&store, &request.session)?;
        Ok(RetranscribeOutcome {
            session: SessionSnapshot::observe(&status, now),
            requested,
            revision: outcome.revision,
            job: JobSummary::from_report(outcome.report),
        })
    }

    /// The length of a session's committed source, from a probe of its copy
    /// (ADR 0033, D5: a first window is put on the whole run's chunk grid,
    /// which needs the end). The media tools are resolved and proven first,
    /// as for any probe.
    ///
    /// # Errors
    ///
    /// A missing root or session, missing or failing media tools, a source
    /// copy that cannot be bound, and a probe failure.
    pub(crate) async fn committed_source_duration(
        &self,
        session: &SessionId,
        cancellation: &Cancellation,
    ) -> Result<MediaTime, EngineError> {
        let tools = self.local_asr_media_tools()?;
        self.ensure_media_tools_verified(&tools).await?;
        let (store, now) = self.existing_store()?;
        let store = store.ok_or(EngineError::SessionRoot(SessionRootError::Missing))?;
        let bound = BoundSource::open_committed(&store, session, now)
            .map_err(|error| EngineError::Storage(snapshot_storage_error(&error)))?;
        let media = FfmpegMedia::new(
            tools,
            self.config().host_isolation.into_infrastructure(),
            &store,
        );
        let description = media
            .probe(&bound, cancellation.0.clone())
            .await
            .map_err(|error| EngineError::SourceProbe(probe_error(&error)))?;
        Ok(description.duration)
    }

    /// The committed result of a succeeded job, returned again without
    /// running or committing anything: for a retry with its operation id, and
    /// for a `prepare` job that adopts the transcript an earlier run sealed.
    pub(crate) fn replayed(
        &self,
        store: &FilesystemSessionStore,
        requested: Option<TimeRange>,
        record: &JobRecord,
        operation_id: OperationId,
    ) -> Result<RetranscribeOutcome, EngineError> {
        let now = self.now_unix_seconds()?;
        let commit = record.commit.as_ref().ok_or(EngineError::JobInvariant)?;
        let revision = store
            .revision(&record.session_id, &commit.revision_id, now)?
            .ok_or(EngineError::Storage(SessionStorageError::IntegrityFailure))?;
        let status = crate::sessions::published_status(store, &record.session_id)?;
        Ok(RetranscribeOutcome {
            session: SessionSnapshot::observe(&status, now),
            requested,
            revision,
            job: JobSummary {
                job_id: record.job_id.clone(),
                operation_id,
                resumed: false,
                chunks_reused: 0,
                checkpoints_discarded: 0,
                replayed: true,
                admission_wait: Duration::ZERO,
            },
        })
    }

    /// Resolves `FFmpeg` and `FFprobe` for local ASR: a configured selection
    /// first, then the filtered `PATH`.
    pub(crate) fn local_asr_media_tools(&self) -> Result<MediaProviderConformance, EngineError> {
        self.media_tools().map_err(|error| match error {
            EngineError::MediaToolUnavailable(dependency) => {
                EngineError::LocalAsrToolUnavailable(dependency)
            }
            other => other,
        })
    }

    /// The reviewed model a transcription started now is expected to run
    /// with, for limits that follow its speed: the registered model, else the
    /// managed one ([`ManagedLookup::model`]), judged by its size
    /// ([`expected_whisper_model`]). `base` when a host supplied the
    /// recognizer (its speed is the host's), when none is set up, and when
    /// the file has no reviewed size (such a file is refused at use).
    pub(crate) fn expected_recognition_model(&self) -> ReviewedAsrModel {
        if self.host_asr().is_some() {
            return ReviewedAsrModel::Base;
        }
        let configured = self
            .user_configuration()
            .ok()
            .and_then(|store| store.read_model().ok().flatten());
        configured
            .or_else(|| self.managed_lookup().model().map(|model| model.path))
            .map_or(ReviewedAsrModel::Base, |path| expected_whisper_model(&path))
    }

    /// The host's recognizer when one was supplied, otherwise whisper.cpp
    /// (configured, then `whisper-cli` on the filtered `PATH`) with the
    /// configured model.
    fn select_recognizer(
        &self,
        threads: NonZeroU16,
    ) -> Result<SelectedRecognizer<'_>, EngineError> {
        if let Some(host) = self.host_asr() {
            return Ok(SelectedRecognizer::Host(host));
        }
        let store = self.user_configuration()?;
        let mut managed = self.managed_lookup();
        let executable = resolve_recognizer(&mut managed, store.read()?.whisper)?;
        let (model, executable) = if let Some(model) = store.read_model()? {
            (model, executable)
        } else {
            let managed = managed.model().ok_or(EngineError::ModelNotSelected)?;
            // The recognizer keeps the managed model's version in use.
            (managed.path, executable.retaining(managed.hold))
        };
        Ok(SelectedRecognizer::Whisper(
            self.whisper_recognizer(executable, &model, threads)?,
        ))
    }

    /// whisper.cpp with `model`, the host's isolation and `threads`, from
    /// [`Engine::recognizer_allotment`]: the count is recorded in every run's
    /// provenance, so the same audio recognised with another count is a
    /// different run (known limit L-023).
    pub(crate) fn whisper_recognizer(
        &self,
        executable: TrustedExecutable,
        model: &Path,
        threads: NonZeroU16,
    ) -> Result<WhisperCli, EngineError> {
        WhisperCli::new(
            executable,
            model,
            threads,
            self.config().host_isolation.into_infrastructure(),
        )
        .map_err(|_: WhisperError| EngineError::LocalAsrModelUnavailable)
    }

    /// Ensures the selected recognizer transcribes the reviewed speech fixture
    /// before it touches user media, once per identity (see
    /// [`preflight_local_asr`]), and returns the fingerprint the pass is
    /// recorded under, which the recognition key binds.
    async fn ensure_local_asr_verified(
        &self,
        tools: &MediaProviderConformance,
        recognizer: &SelectedRecognizer<'_>,
        identity: &RecognizerIdentity,
        cancellation: &ProcessCancellation,
    ) -> Result<Option<MediaToolFingerprint>, EngineError> {
        let preflight = self.prepare_local_asr_preflight(tools, recognizer, identity)?;
        self.run_local_asr_preflight(&preflight, tools, recognizer, identity, cancellation)
            .await
            .map_err(EngineError::LocalAsrVerificationFailed)?;
        Ok(preflight.fingerprint)
    }

    /// Opens the per-user verification record and derives the fingerprint a
    /// local-ASR pass for this setup is recorded under. The verifier's
    /// authority is part of it: the reviewed fixture, or a host-supplied
    /// verifier or recognizer, never stand in for each other.
    ///
    /// # Errors
    ///
    /// Fails when the reviewed policy, the clock or the configuration cannot
    /// be read, and with a media-tool workspace failure when the per-user
    /// verification directory cannot be used.
    pub(crate) fn prepare_local_asr_preflight(
        &self,
        tools: &MediaProviderConformance,
        recognizer: &SelectedRecognizer<'_>,
        identity: &RecognizerIdentity,
    ) -> Result<LocalAsrPreflight, EngineError> {
        let policy =
            reviewed_compatibility_policy().map_err(|_| EngineError::ReviewedPolicyInvalid)?;
        let now = self.now_unix_seconds()?;
        let isolation = self.config().host_isolation.into_infrastructure();
        let state = self
            .user_configuration()?
            .media_tool_verification_state()
            .map_err(|_| {
                EngineError::MediaToolVerificationFailed(MediaToolPreflightFailure {
                    check: MediaToolCheck::Preparation,
                    failure: MediaToolFailure::Workspace,
                })
            })?;
        let media_authority = if self.host_media_tool_verifier().is_some() {
            MediaToolVerificationAuthority::HostSupplied
        } else {
            MediaToolVerificationAuthority::ReviewedFixture
        };
        let (files, authority) = match recognizer {
            SelectedRecognizer::Host(_) => (
                LocalAsrFiles::HostSupplied,
                MediaToolVerificationAuthority::HostSupplied,
            ),
            SelectedRecognizer::Whisper(cli) => (
                LocalAsrFiles::Selected {
                    whisper: cli.executable().path(),
                    model: cli.model(),
                },
                if self.host_local_asr_verifier().is_some() {
                    MediaToolVerificationAuthority::HostSupplied
                } else {
                    MediaToolVerificationAuthority::ReviewedFixture
                },
            ),
        };
        let fingerprint = media_tool_fingerprint(tools, isolation, &policy, media_authority)
            .and_then(|media| local_asr_fingerprint(&media, files, identity, isolation, authority));
        Ok(LocalAsrPreflight {
            state,
            fingerprint,
            now,
        })
    }

    /// Runs the local-ASR preflight with the verifier matching `recognizer`:
    /// the host's, a host-supplied replacement for the fixture, or the
    /// reviewed speech fixture.
    pub(crate) async fn run_local_asr_preflight(
        &self,
        preflight: &LocalAsrPreflight,
        tools: &MediaProviderConformance,
        recognizer: &SelectedRecognizer<'_>,
        identity: &RecognizerIdentity,
        cancellation: &ProcessCancellation,
    ) -> Result<MediaToolPreflightOutcome, LocalAsrVerificationFailure> {
        let LocalAsrPreflight {
            state,
            fingerprint,
            now,
        } = preflight;
        match recognizer {
            SelectedRecognizer::Host(host) => {
                let verifier = HostVerifierRef(host.verifier.as_ref());
                preflight_local_asr(&verifier, state, fingerprint.as_ref(), *now).await
            }
            SelectedRecognizer::Whisper(cli) => {
                if let Some(verifier) = self.host_local_asr_verifier() {
                    preflight_local_asr(&verifier, state, fingerprint.as_ref(), *now).await
                } else {
                    let verifier = FixtureAsrVerifier::new(
                        tools.clone(),
                        self.config().host_isolation.into_infrastructure(),
                        state.workspace_parent().to_path_buf(),
                        cli.clone(),
                        identity.clone(),
                        cancellation.clone(),
                    );
                    preflight_local_asr(&verifier, state, fingerprint.as_ref(), *now).await
                }
            }
        }
    }
}

/// The per-user verification record and the fingerprint one local-ASR setup
/// is recorded under.
pub(crate) struct LocalAsrPreflight {
    state: FilesystemMediaToolVerificationCache,
    fingerprint: Option<MediaToolFingerprint>,
    now: u64,
}

impl LocalAsrPreflight {
    /// Whether a still-valid pass for exactly this setup is recorded.
    pub(crate) fn recorded(&self) -> bool {
        self.fingerprint.as_ref().is_some_and(|fingerprint| {
            self.state.lookup(fingerprint, self.now) == CachedMediaToolVerification::Verified
        })
    }
}

/// Resolves the whisper.cpp CLI: `configured` when given, otherwise the
/// managed version (with its hold), otherwise `whisper-cli` on the filtered
/// `PATH`.
pub(crate) fn resolve_recognizer(
    managed: &mut ManagedLookup<'_>,
    configured: Option<PathBuf>,
) -> Result<TrustedExecutable, EngineError> {
    if configured.is_none()
        && let Some(executable) = managed.executable(RuntimeDependency::Whisper)
    {
        return Ok(executable);
    }
    resolve_whisper(configured)
}

/// Resolves the whisper.cpp CLI: `selected` when given, otherwise
/// `whisper-cli` on the filtered `PATH`.
pub(crate) fn resolve_whisper(selected: Option<PathBuf>) -> Result<TrustedExecutable, EngineError> {
    match selected {
        Some(path) => TrustedExecutable::explicit(path),
        None => ExecutableResolver::from_current_path().resolve(OsStr::new("whisper-cli")),
    }
    .map_err(|error| match error {
        ExecutableResolutionError::NotFound => {
            EngineError::LocalAsrToolUnavailable(RuntimeDependency::Whisper)
        }
        other => EngineError::Executable(ExecutableRejection::from(&other)),
    })
}

/// The committed status of an open, unexpired session.
pub(crate) fn open_status(
    store: &FilesystemSessionStore,
    session: &SessionId,
    now: u64,
) -> Result<SessionStatus, EngineError> {
    let status = crate::sessions::published_status(store, session)?;
    if status.phase() != SessionPhase::Open || status.lifetime().expired(now) {
        return Err(EngineError::Storage(SessionStorageError::StateConflict));
    }
    Ok(status)
}

/// Refuses work whose admission weight exceeds the root's whole capacity:
/// it could never be admitted, so it fails with `RESOURCE_LIMIT` before any
/// work instead of waiting or retrying (X-07).
pub(crate) fn admission_fits(
    store: &FilesystemSessionStore,
    weight: NonZeroU16,
) -> Result<(), EngineError> {
    let capacity = store.admission_capacity();
    if weight.get() > capacity {
        return Err(EngineError::AdmissionExceedsCapacity {
            weight: weight.get(),
            capacity,
        });
    }
    Ok(())
}

/// Storage failure for a committed source copy that could not be reopened.
pub(crate) const fn snapshot_storage_error(error: &SourceError) -> SessionStorageError {
    match error {
        SourceError::Storage(storage) => *storage,
        SourceError::SnapshotChanged
        | SourceError::IdentityFailure
        | SourceError::UnsupportedContainer
        | SourceError::TooLarge => SessionStorageError::IntegrityFailure,
        SourceError::InvalidPath
        | SourceError::NotRegularFile
        | SourceError::SymbolicLink
        | SourceError::SpecialFile(_)
        | SourceError::Deadline
        | SourceError::CopyWillRunOut
        | SourceError::ChangedDuringStage
        | SourceError::Cancelled
        | SourceError::Path(_)
        | SourceError::Fetch(_)
        | SourceError::NoRoom
        | SourceError::Io(_) => SessionStorageError::Io,
    }
}

/// Probe failure of the committed source, as for supplied-transcript import.
pub(crate) const fn probe_error(error: &MediaError) -> SourceProbeError {
    match error {
        MediaError::CapacityUnavailable => SourceProbeError::Busy,
        MediaError::Deadline => SourceProbeError::Deadline,
        MediaError::Cancelled => SourceProbeError::Cancelled,
        MediaError::OutputLimit => SourceProbeError::ResourceLimit,
        MediaError::Process(_) | MediaError::Request(_) => SourceProbeError::Io,
        _ => SourceProbeError::InvalidSource,
    }
}

/// A recognizer and its verifier supplied by the embedding host.
pub(crate) struct HostAsr {
    recognizer: Box<dyn HostSpeechRecognizer>,
    verifier: Box<dyn HostLocalAsrVerifier>,
}

impl HostAsr {
    /// The host recognizer's reported identity.
    pub(crate) async fn identity(&self) -> Result<RecognizerIdentity, SpeechRecognitionError> {
        self.recognizer.identity_boxed().await
    }

    pub(crate) fn new(
        recognizer: impl SpeechRecognizer + 'static,
        verifier: impl LocalAsrVerifier + 'static,
    ) -> Self {
        Self {
            recognizer: Box::new(recognizer),
            verifier: Box::new(verifier),
        }
    }
}

type IdentityFuture<'a> =
    Pin<Box<dyn Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send + 'a>>;
type RecognitionFuture<'a> =
    Pin<Box<dyn Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send + 'a>>;
type SecondRecognitionFuture<'a> = Pin<
    Box<
        dyn Future<Output = Result<Option<ProviderChunkOutput>, SpeechRecognitionError>>
            + Send
            + 'a,
    >,
>;
type LanguageReadingFuture<'a> =
    Pin<Box<dyn Future<Output = Result<DetectionReading, SpeechRecognitionError>> + Send + 'a>>;
type LocalAsrVerificationFuture<'a> =
    Pin<Box<dyn Future<Output = LocalAsrVerification> + Send + 'a>>;

/// Object-safe form of [`SpeechRecognizer`]; see the media-tool verifier's
/// form in `engine.rs` for why hosts are type-erased.
trait HostSpeechRecognizer: Send + Sync {
    fn identity_boxed(&self) -> IdentityFuture<'_>;
    fn recognize_boxed<'a>(
        &'a self,
        chunk: &'a PlannedChunk,
        pcm: &'a SpeechPcm,
    ) -> RecognitionFuture<'a>;
    fn recognize_again_boxed<'a>(
        &'a self,
        chunk: &'a PlannedChunk,
        pcm: &'a SpeechPcm,
    ) -> SecondRecognitionFuture<'a>;
    fn language_reading_boxed<'a>(
        &'a self,
        chunk: &'a PlannedChunk,
        pcm: &'a SpeechPcm,
        heard: SpokenLanguage,
    ) -> LanguageReadingFuture<'a>;
    fn recognize_in_boxed<'a>(
        &'a self,
        chunk: &'a PlannedChunk,
        pcm: &'a SpeechPcm,
        language: SpokenLanguage,
        pass: DecodingPass,
    ) -> SecondRecognitionFuture<'a>;
    fn recognize_prompted_boxed<'a>(
        &'a self,
        chunk: &'a PlannedChunk,
        pcm: &'a SpeechPcm,
        language: Option<SpokenLanguage>,
    ) -> SecondRecognitionFuture<'a>;
}

impl<Recognizer: SpeechRecognizer> HostSpeechRecognizer for Recognizer {
    fn identity_boxed(&self) -> IdentityFuture<'_> {
        Box::pin(self.identity())
    }

    fn recognize_boxed<'a>(
        &'a self,
        chunk: &'a PlannedChunk,
        pcm: &'a SpeechPcm,
    ) -> RecognitionFuture<'a> {
        Box::pin(self.recognize(chunk, pcm))
    }

    fn recognize_again_boxed<'a>(
        &'a self,
        chunk: &'a PlannedChunk,
        pcm: &'a SpeechPcm,
    ) -> SecondRecognitionFuture<'a> {
        Box::pin(self.recognize_again(chunk, pcm))
    }

    fn language_reading_boxed<'a>(
        &'a self,
        chunk: &'a PlannedChunk,
        pcm: &'a SpeechPcm,
        heard: SpokenLanguage,
    ) -> LanguageReadingFuture<'a> {
        Box::pin(self.language_reading(chunk, pcm, heard))
    }

    fn recognize_in_boxed<'a>(
        &'a self,
        chunk: &'a PlannedChunk,
        pcm: &'a SpeechPcm,
        language: SpokenLanguage,
        pass: DecodingPass,
    ) -> SecondRecognitionFuture<'a> {
        Box::pin(self.recognize_in(chunk, pcm, language, pass))
    }

    fn recognize_prompted_boxed<'a>(
        &'a self,
        chunk: &'a PlannedChunk,
        pcm: &'a SpeechPcm,
        language: Option<SpokenLanguage>,
    ) -> SecondRecognitionFuture<'a> {
        Box::pin(self.recognize_prompted(chunk, pcm, language))
    }
}

struct HostRecognizerRef<'a>(&'a dyn HostSpeechRecognizer);

/// The recognizer one retranscription runs with, chosen before it starts,
/// so the job runs through a single call whichever it is.
enum RunRecognizer<'a> {
    /// whisper.cpp in the session's work directory.
    Whisper(Box<WhisperSpeechRecognizer>),
    /// The embedding host's recognizer.
    Host(HostRecognizerRef<'a>),
}

impl SpeechRecognizer for RunRecognizer<'_> {
    async fn identity(&self) -> Result<RecognizerIdentity, SpeechRecognitionError> {
        match self {
            Self::Whisper(whisper) => whisper.identity().await,
            Self::Host(host) => host.identity().await,
        }
    }

    async fn recognize(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
        match self {
            Self::Whisper(whisper) => whisper.recognize(chunk, pcm).await,
            Self::Host(host) => host.recognize(chunk, pcm).await,
        }
    }

    async fn recognize_again(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        match self {
            Self::Whisper(whisper) => whisper.recognize_again(chunk, pcm).await,
            Self::Host(host) => host.recognize_again(chunk, pcm).await,
        }
    }

    async fn language_reading(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        heard: SpokenLanguage,
    ) -> Result<DetectionReading, SpeechRecognitionError> {
        match self {
            Self::Whisper(whisper) => whisper.language_reading(chunk, pcm, heard).await,
            Self::Host(host) => host.language_reading(chunk, pcm, heard).await,
        }
    }

    async fn recognize_in(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        language: SpokenLanguage,
        pass: DecodingPass,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        match self {
            Self::Whisper(whisper) => whisper.recognize_in(chunk, pcm, language, pass).await,
            Self::Host(host) => host.recognize_in(chunk, pcm, language, pass).await,
        }
    }

    async fn recognize_prompted(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        language: Option<SpokenLanguage>,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        match self {
            Self::Whisper(whisper) => whisper.recognize_prompted(chunk, pcm, language).await,
            Self::Host(host) => host.recognize_prompted(chunk, pcm, language).await,
        }
    }
}

impl SpeechRecognizer for HostRecognizerRef<'_> {
    async fn identity(&self) -> Result<RecognizerIdentity, SpeechRecognitionError> {
        self.0.identity_boxed().await
    }

    async fn recognize(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
        self.0.recognize_boxed(chunk, pcm).await
    }

    async fn recognize_again(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        self.0.recognize_again_boxed(chunk, pcm).await
    }

    async fn language_reading(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        heard: SpokenLanguage,
    ) -> Result<DetectionReading, SpeechRecognitionError> {
        self.0.language_reading_boxed(chunk, pcm, heard).await
    }

    async fn recognize_in(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        language: SpokenLanguage,
        pass: DecodingPass,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        self.0.recognize_in_boxed(chunk, pcm, language, pass).await
    }

    async fn recognize_prompted(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        language: Option<SpokenLanguage>,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        self.0.recognize_prompted_boxed(chunk, pcm, language).await
    }
}

/// Object-safe form of [`LocalAsrVerifier`].
pub(crate) trait HostLocalAsrVerifier: Send + Sync {
    fn verify_boxed(&self) -> LocalAsrVerificationFuture<'_>;
}

impl<Verifier: LocalAsrVerifier> HostLocalAsrVerifier for Verifier {
    fn verify_boxed(&self) -> LocalAsrVerificationFuture<'_> {
        Box::pin(self.verify())
    }
}

pub(crate) struct HostVerifierRef<'a>(pub(crate) &'a dyn HostLocalAsrVerifier);

impl LocalAsrVerifier for HostVerifierRef<'_> {
    fn verify(&self) -> impl Future<Output = LocalAsrVerification> + Send {
        self.0.verify_boxed()
    }
}

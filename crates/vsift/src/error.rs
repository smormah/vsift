//! Typed engine failures and their stable public failure codes.
//!
//! Every engine operation fails with one [`EngineError`]. Variants keep the
//! typed cause (a storage error, a configuration error, a rejected plan) so a
//! host can react precisely; [`EngineError::failure_code`] gives the one stable
//! public code every host reports for it. Infrastructure error types are mirrored
//! rather than re-exported, so hosts never depend on adapter internals.

use std::{error::Error, fmt};

use vsift_application::{
    AsrFailure, AsrFailureReason, AsrStage, CandidateQueryError, ClockError, DiarizationRunError,
    EvidenceMediaError, IdentifierGenerationError, JobRunError, JobStoreError,
    LIVE_JOB_RETRY_AFTER, LocalAsrVerificationFailure, ManagedLifecycleRefusal, MediaToolFailure,
    MediaToolPreflightFailure, OpenSessionError, PlanAcceptanceError, SessionStorageError,
    SourcePathFault, SourceProbeError, SpeakerLabelError, SpecialFileKind, TranscriptBuildError,
    TranscriptQueryError, VisualExtensionStop, VisualIndexBuildError, VisualSamplingError,
};
use vsift_contract::PrivateFolder;

use crate::isolation::IsolationGaps;

/// How long a caller waits before retrying a managed setup command that
/// found another one holding the managed root, or a version a running job
/// holds: an installation downloads and smokes for minutes, so a short
/// retry would only find it busy again.
pub const MANAGED_INSTALL_RETRY_AFTER_MS: u64 = 30_000;

/// How long a caller waits before reading again a transcript that its
/// transcription has not published a first part of yet (Q24, #724).
///
/// Five seconds, not the two of other live-job refusals
/// ([`LIVE_JOB_RETRY_AFTER`]): the first part of a long recording takes many
/// seconds, so a two second hint would make a polite caller read about
/// twenty-five times in the first fifty seconds. It is not longer because
/// every second of the hint is a second added to the time to the first hit,
/// and a read that finds the transcript still unpublished is correct
/// behaviour, not a failure. The hint is advisory: a caller that follows the
/// job with `job status` may read again sooner.
pub const TRANSCRIPT_PENDING_RETRY_AFTER_MS: u64 = 5_000;
use vsift_domain::{
    DiarizationError, FailureCode, FrameSelectionError, JobId, JobState, NavigationError,
    RuntimeDependency, SearchQueryRejection, SessionId, TranscriptImportError,
};
use vsift_infrastructure::{
    ExecutableResolutionError, SessionRootError as InfrastructureSessionRootError,
    SessionStoreOpenError, UserDependencyConfigError,
};

/// What a transcription that has not published a readable transcript yet is
/// doing (#517): the three states in which a read should follow the job.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PendingTranscription {
    /// A process owns the job and is transcribing.
    Running,
    /// The job is recorded and waiting for its turn to start.
    Queued,
    /// The job stopped before it finished and `job resume` continues it.
    Interrupted,
}

/// Why an engine operation did not complete.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EngineError {
    /// The disposable-session root could not be located, opened or provisioned.
    SessionRoot(SessionRootError),
    /// A session-store operation failed.
    Storage(SessionStorageError),
    /// A new session could not be opened from the selected source.
    OpenSession(OpenSessionError),
    /// A relative path could not be resolved because the process working
    /// directory is unavailable.
    WorkingDirectoryUnavailable,
    /// A supplied transcript file could not be opened or read.
    TranscriptSource(TranscriptSourceError),
    /// A supplied transcript, or its offset, was rejected by the import policy.
    TranscriptRejected(TranscriptImportError),
    /// `FFmpeg` or `FFprobe`, needed to probe the source for alignment, was
    /// neither configured nor found on the filtered `PATH`.
    MediaToolUnavailable(RuntimeDependency),
    /// The session has no transcript revision.
    TranscriptUnavailable,
    /// The session has no transcript revision to read yet, but a transcription
    /// of it is running, waiting its turn or interrupted (#517).
    ///
    /// It is [`EngineError::TranscriptUnavailable`] with the job named, so
    /// that the remediation follows the job and does not point at a new
    /// transcription, which would be refused as `BUSY` while this one runs.
    ///
    /// Since `0.4.1` (Q24, #724) a job that is running or waiting its turn
    /// answers `BUSY` with [`TRANSCRIPT_PENDING_RETRY_AFTER_MS`], the one
    /// deliberate change of a published v1 code (known limit L-127): waiting
    /// helps. An interrupted job keeps `INVALID_ARGUMENT`, the code of
    /// `TranscriptUnavailable`, because only `job resume` helps.
    TranscriptPending {
        /// The session whose transcript was read.
        session: SessionId,
        /// The transcription job that will publish it.
        job: JobId,
        /// What the job is doing.
        progress: PendingTranscription,
    },
    /// A requested source range is empty or reversed.
    InvalidTimeRange,
    /// The person's terms (ADR 0040) were given, and the recognizer is a
    /// host's, which takes no prompt: only whisper.cpp is prompted.
    TermsNeedWhisper,
    /// The recording's language was given (story Q23), and the recognizer is a
    /// host's, which cannot be told one: only whisper.cpp can.
    LanguageNeedsWhisper,
    /// A requested page size is outside 1 to 100.
    InvalidPageLimit,
    /// A transcript page request, usually its cursor, was rejected.
    TranscriptQuery(TranscriptQueryError),
    /// Cleanup was requested without restricting it to expired sessions.
    UnrestrictedCleanRejected,
    /// The session index reported a continuation that it then did not provide.
    SessionIndexInconsistent,
    /// The per-user dependency configuration could not be read or changed.
    UserConfiguration(UserConfigurationError),
    /// A dependency needed by the operation has no configured selection.
    DependencyNotSelected(RuntimeDependency),
    /// No local ASR model file is configured.
    ModelNotSelected,
    /// A selected executable failed validation.
    Executable(ExecutableRejection),
    /// The built-in reviewed catalogue or compatibility policy failed its own
    /// integrity checks.
    ReviewedPolicyInvalid,
    /// The wire contract rejected a saved plan, with the public code it assigned.
    SavedPlanRejected(FailureCode),
    /// The supplied digest does not accept the current plan.
    PlanAcceptance(PlanAcceptanceError),
    /// Another `setup install`, `setup rollback` or `setup remove` holds this
    /// user's managed root (P13); the install guard never waits.
    ManagedInstallBusy,
    /// A managed lifecycle command (`setup rollback`, `setup remove`, `setup
    /// list`, `setup repair`; P13 PR 6) changed nothing, for this typed reason.
    ManagedLifecycle(ManagedLifecycleRefusal),
    /// The private managed root could not be located, created or proved
    /// private, so nothing was installed (P13).
    ManagedStorageUnavailable,
    /// `setup install --artifact-dir` was not an absolute path.
    ArtifactDirectoryNotAbsolute,
    /// The injected clock could not report the current time.
    Clock(ClockError),
    /// `vsift <video>` could not write its outputs (ADR 0037).
    Watch(crate::WatchFailure),
    /// `vsift <video> --keep` failed after its job sealed; the bundle was
    /// still written, or tried (ADR 0037, amendment of 2026-10-30).
    WatchFailedAfterKeep(Box<crate::WatchFailedAfterKeep>),
    /// The injected identifier source could not issue a fresh identifier.
    Identifier(IdentifierGenerationError),
    /// The automatic preflight could not verify the selected `FFmpeg` and
    /// `FFprobe` before the first media stage, so nothing was written.
    MediaToolVerificationFailed(MediaToolPreflightFailure),
    /// `FFmpeg`, `FFprobe` or whisper.cpp, needed for local speech
    /// recognition, was neither configured nor found on the filtered `PATH`.
    LocalAsrToolUnavailable(RuntimeDependency),
    /// The configured local ASR model is not an absolute, readable regular file.
    LocalAsrModelUnavailable,
    /// The configured model is not a reviewed pinned profile, so it is never
    /// run (maintainer decision D5).
    LocalAsrModelNotPinned,
    /// `setup configure-model` was given a file that is not a reviewed pinned
    /// profile (or that changed while it was read), so it was not registered
    /// and the previous registration stands (Q1, 2026-12-03).
    ModelNotReviewed,
    /// The automatic local-ASR preflight did not pass, so nothing was written.
    LocalAsrVerificationFailed(LocalAsrVerificationFailure),
    /// Local speech recognition failed at a typed stage; nothing was committed.
    LocalAsrFailed(AsrFailure),
    /// Local speech recognition failed because the recognizer's answers were
    /// unusable for most of the chunks it answered (#353); nothing was
    /// committed and the job ended as failed, not resumable: a resume would
    /// read the same verdicts from its checkpoints. The failure's reason is
    /// [`AsrFailureReason::MalformedOutput`], which carries how many chunks and
    /// the first one. Hosts report the job in `affected_ids`.
    LocalAsrOutputUnusable {
        /// The failed job, which `job status` reports as failed.
        job: JobId,
        /// Stage and reason, the numbers included.
        failure: AsrFailure,
    },
    /// The source has no audio stream the media adapter decodes.
    NoAudioStream,
    /// The requested range extends past the end of the source.
    RangeOutsideSource,
    /// The session's source copy could not be probed.
    SourceProbe(SourceProbeError),
    /// The session holds no transcript revision with the requested identity.
    TranscriptRevisionNotFound,
    /// The speaker-diarization tool, or one of its two model files, was neither given
    /// nor found (ADR 0031); the tool is looked up on the filtered `PATH`, the models
    /// never are.
    DiarizerUnavailable,
    /// A speaker count was not a whole number from 1 to 16.
    InvalidSpeakerCount,
    /// A speaker label was not `S` and a number from 1 to 64.
    InvalidSpeakerLabel,
    /// A speaker name was empty, longer than 128 bytes, or held a control character.
    InvalidSpeakerName,
    /// The revision has no speaker record to name a label in; label its speakers first.
    SpeakerRecordNotFound,
    /// Speaker labels could not be made or named; nothing was committed.
    SpeakerLabels(SpeakerLabelError),
    /// A completed recognition run could not be assembled into a revision;
    /// this is an internal fault.
    TranscriptAssembly(TranscriptBuildError),
    /// A search query was rejected before any transcript was read.
    SearchQueryRejected(SearchQueryRejection),
    /// `FFmpeg` or `FFprobe`, needed to analyse the video's frames for visual
    /// candidates, was neither configured nor found on the filtered `PATH`.
    VisualToolUnavailable(RuntimeDependency),
    /// The source has no video stream, so it has no visual candidates.
    NoVideoStream,
    /// The source's video streams use codecs (or lack dimensions) the media
    /// adapter does not decode.
    UnsupportedVideoStream,
    /// A candidate page request, usually its cursor, was rejected.
    CandidateQuery(CandidateQueryError),
    /// A cursor was supplied for a session that has no visual index yet, so
    /// it cannot belong to any page of this session.
    CandidateCursorWithoutIndex,
    /// A screen-change page request, usually its cursor, was rejected
    /// (`changes`, ADR 0034).
    ScreenChangeQuery(vsift_application::ScreenChangeQueryError),
    /// Visual analysis stopped (deadline, busy admission or cancellation)
    /// before it indexed anything of the requested range.
    VisualAnalysisStopped(VisualExtensionStop),
    /// Reading on-screen text failed (`ocr`, ADR 0030); nothing was committed.
    Ocr(crate::screen_text::OcrError),
    /// A search over retained bundles was refused or cancelled (ADR 0035).
    BundleSearch(vsift_application::BundleSearchError),
    /// A `clocks` statement named a clock or gap the session does not have, or
    /// a zone that cannot apply (ADR 0029 decisions 13 and 16).
    Clocks(vsift_domain::ClockStatementError),
    /// Building the visual index failed; nothing was committed.
    VisualIndexBuild(VisualIndexBuildError),
    /// No displayed frame satisfies the requested time, policy and tolerance
    /// (ADR 0019); nothing was committed.
    FrameNotSelected(FrameSelectionError),
    /// The session holds no evidence item with the requested identity.
    EvidenceNotFound,
    /// The parent evidence is of a kind the operation cannot use: neighbours
    /// of anything but a whole frame, or a crop of an audio clip.
    EvidenceKindMismatch,
    /// A crop rectangle is empty or not contained by its parent image.
    CropOutsideParent,
    /// A burst range is longer than sixty seconds or an audio range longer
    /// than thirty.
    NavigationRangeTooLong,
    /// The length of an audio range, clipped to the source, rounds to no
    /// sample of the clip (31 microseconds or less), so there is nothing to
    /// cut (#332). A range of 32 to 62 microseconds rounds to one sample and
    /// is answered with a clip, as it always was.
    AudioRangeTooShort,
    /// A frame tolerance, neighbour count or burst count is out of range.
    InvalidNavigation(NavigationError),
    /// The session's visual index holds no candidate with the requested
    /// identity.
    CandidateNotFound,
    /// The session has no room left for evidence: its 384 evidence
    /// artifacts, 512 artifacts or 10 GiB are used (ADR 0019 D4, ADR 0020
    /// D-2). Retain the
    /// session and open a new one to continue.
    EvidenceBudgetExhausted,
    /// A media provider run for evidence failed with nothing extracted.
    EvidenceMedia(EvidenceMediaError),
    /// An evidence record could not be assembled; an internal fault.
    EvidenceAssembly,
    /// The same job is running in another process (P10, ADR 0020); retry
    /// after [`EngineError::retry_after_ms`]: the retry continues the job or
    /// returns its result.
    JobBusy {
        /// The live job.
        job: JobId,
    },
    /// A frame, crop, audio clip or visual analysis of `session` was refused
    /// because another request held what it needs while a transcription of
    /// the same session was running (#370).
    ///
    /// A recognition reserves its recognizer threads of the root's admission
    /// capacity for its whole run, which on a desktop root of four units and a
    /// machine with four threads or more is all of it, so no evidence
    /// extraction is admitted until it ends. The answer is `BUSY`, as before;
    /// it names the session and the running job so that a caller can follow
    /// the job (`job status`) and ask again once it has ended, rather than
    /// retrying blind and reporting a gap.
    TranscriptionRunning {
        /// The session whose evidence was asked for.
        session: SessionId,
        /// The live transcription job of that session.
        job: JobId,
    },
    /// The session holds an open revision (ADR 0033) whose job has ended
    /// without sealing it: `job cancel` of a job no process ran met a busy
    /// session, so its stopped seal did not land (RV-1 finding 7). Nothing
    /// else may write a transcript of the session until the revision is
    /// sealed, and waiting does not help: cancelling the job again seals it.
    /// The answer is `BUSY`, as for a running transcription.
    RevisionLeftOpen {
        /// The session that holds the open revision.
        session: SessionId,
        /// The ended job whose revision it is.
        job: JobId,
    },
    /// `transcript speakers` was asked to label a revision that is still open (ADR
    /// 0033): `job`'s run is publishing it, so labels made now would be stale as it
    /// grows (ADR 0031 note of 2026-11-18). The answer is `BUSY` and names the job to
    /// follow until the revision is sealed.
    SpeakersRevisionOpen {
        /// The session whose open revision was to be labelled.
        session: SessionId,
        /// The job whose run publishes the revision.
        job: JobId,
    },
    /// The operation id was used earlier in the session for a different
    /// request, whose result is kept (maintainer decision D-4).
    IdempotencyConflict {
        /// The job the operation id is bound to.
        job: JobId,
    },
    /// The job was cancelled through its job id before it finished. A run
    /// that had published part of its revision sealed it as `stopped`,
    /// keeping every published segment (ADR 0033).
    JobCancelled {
        /// The cancelled job.
        job: JobId,
    },
    /// Another revision changed the transcript around the requested range
    /// during the run, so the recognised range no longer matches; nothing was
    /// committed and the job failed. Running the request again widens it over
    /// the newest revision.
    RetranscriptionSuperseded {
        /// The failed job.
        job: JobId,
    },
    /// What the run would seal differs from what it published (ADR 0033): a
    /// resume by a `VSift` with other merge rules. The revision was sealed as
    /// stopped at what was published, which stays; the job failed, and a new
    /// retranscription of the rest continues it.
    RetranscriptionPublishedDiffers {
        /// The failed job.
        job: JobId,
    },
    /// The job ended in a state it cannot be resumed from.
    JobNotResumable {
        /// The job.
        job: JobId,
        /// Its state.
        state: JobState,
    },
    /// The caller cancelled the run (Ctrl-C, `SIGTERM` or a library
    /// [`crate::Cancellation`]) before it finished. What the run had
    /// published stays committed in its open revision (ADR 0033); a run that
    /// published nothing committed nothing. The job is `interrupted` and
    /// `job resume` (or the same request) continues it from its checkpoints.
    JobInterrupted {
        /// The session the job belongs to.
        session: SessionId,
        /// The interrupted job.
        job: JobId,
    },
    /// The job's session is closed or expired, so the job cannot continue;
    /// nothing was run or changed. Jobs never renew their session.
    JobSessionNotOpen {
        /// The session the job belongs to.
        session: SessionId,
        /// The job.
        job: JobId,
    },
    /// `job resume` of a job whose recorded request names another job under
    /// today's recogniser: the whisper.cpp build, the model, the decoding
    /// profile or the threads changed since the job was recorded (an upgrade
    /// to `0.4.1` changes the decoding profile), so its checkpoints are
    /// answers of another recogniser and cannot be continued. Nothing was
    /// recognised or changed. Cancelling the job and running the original
    /// command again starts afresh.
    JobRecordedWithAnotherRecognizer {
        /// The session the job belongs to.
        session: SessionId,
        /// The job that was asked to resume.
        job: JobId,
    },
    /// No session of the root holds a job with that identity.
    JobNotFound,
    /// No published session has this identity: it was never opened, is still
    /// opening, its opening was interrupted (an abandoned registration,
    /// collected by `session clean` once it is a day old; a failed opening removes
    /// its own at once), or it was cleaned already (#277). Nothing is wrong with
    /// the storage.
    ///
    /// The payload is the storage error the same lookup returned before this
    /// variant existed (`Io` for an id with no session folder and no lock files,
    /// `StateConflict` for a folder without its first generation,
    /// `IntegrityFailure` for a cleaned session whose lock files remain). The
    /// published code is that error's, unchanged: changing a published failure
    /// code is not additive within v1 (known limit L-127), so the remediation is
    /// what says it is a missing session and not a diagnosis of the storage.
    SessionNotPublished(SessionStorageError),
    /// A job record or key violated an invariant; an internal fault.
    JobInvariant,
    /// A durable session was required in a worker workspace whose policy is
    /// ephemeral; a request never raises a workspace's policy (ADR 0021).
    WorkspaceNotDurable,
    /// The work needs more admission weight than the root's whole capacity,
    /// so it could never be admitted; refused before any work (X-07).
    AdmissionExceedsCapacity {
        /// The weight the work needs.
        weight: u16,
        /// The root's capacity.
        capacity: u16,
    },
    /// The root's capacity stayed taken for the whole admission wait; retry
    /// after [`EngineError::retry_after_ms`].
    AdmissionBusy {
        /// The retry hint, in milliseconds.
        retry_after_ms: u64,
    },
    /// Strict worker isolation was required and the host could not attest
    /// it; nothing ran (ADR 0021 section 8).
    IsolationUnavailable(IsolationGaps),
    /// A worker request could not run, or a step of it failed, for a reason
    /// of the worker host itself (P11, ADR 0021).
    Worker(WorkerFailure),
}

/// Why a worker request (`job run`) could not run, or a step of it failed,
/// for a reason of the worker host rather than of the operation it maps to
/// (P11 PR 3, ADR 0021 sections 2, 4 and 6).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkerFailure {
    /// The session root is not a worker workspace: requests run only in a
    /// root created by `session init-workspace` (ADR 0021 D1).
    WorkspaceRequired,
    /// A `retain` step needs an absolute, existing `--bundle-root`.
    BundleRootRequired,
    /// The input root is not an absolute, existing, local directory.
    InputRootUnavailable,
    /// Nothing exists at a path the request names in the input root.
    InputNotFound,
    /// A path the request names is a directory, special file or a file with
    /// several hard links.
    InputNotRegularFile,
    /// A file the request names could not be opened or read.
    InputUnreadable,
    /// The session a request targets is not in the workspace.
    SessionNotFound,
    /// The bundle directory a `retain` step would create exists and is not
    /// the bundle this request retained (or no longer validates as it).
    BundleMismatch,
    /// Another process runs the same operation id now; retry after
    /// [`EngineError::retry_after_ms`].
    Busy,
    /// The operation id is bound to a different request (a different
    /// digest); nothing was changed.
    Conflict,
    /// The request's deadline passed, or too little of it was left to
    /// start the next step; the request is resumable.
    DeadlineExceeded,
    /// A shutdown stopped the request before its next step; it is
    /// resumable.
    Stopped,
    /// A batch asked for more concurrent requests than the workspace's
    /// admission capacity (ADR 0021 section 5a: at most min(16, capacity)).
    ConcurrencyExceedsCapacity,
}

impl WorkerFailure {
    /// The stable public code.
    #[must_use]
    pub const fn failure_code(self) -> FailureCode {
        match self {
            Self::WorkspaceRequired
            | Self::BundleRootRequired
            | Self::InputRootUnavailable
            | Self::InputNotFound
            | Self::SessionNotFound
            | Self::BundleMismatch
            | Self::ConcurrencyExceedsCapacity => FailureCode::InvalidArgument,
            Self::InputNotRegularFile => FailureCode::InvalidSource,
            Self::InputUnreadable => FailureCode::StorageIo,
            Self::Busy => FailureCode::Busy,
            Self::Conflict => FailureCode::IdempotencyConflict,
            Self::DeadlineExceeded => FailureCode::DeadlineExceeded,
            Self::Stopped => FailureCode::Cancelled,
        }
    }
}

impl fmt::Display for WorkerFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::WorkspaceRequired => "worker requests run only in a worker workspace",
            Self::BundleRootRequired => "a retain step needs an absolute, existing bundle root",
            Self::InputRootUnavailable => {
                "the input root is not an absolute, existing, local directory"
            }
            Self::InputNotFound => "nothing exists at a path the request names",
            Self::InputNotRegularFile => "a path the request names is not a single-link file",
            Self::InputUnreadable => "a file the request names could not be read",
            Self::SessionNotFound => "the request's session is not in the workspace",
            Self::BundleMismatch => "the bundle directory exists and is not this request's bundle",
            Self::Busy => "the same request is running in another process",
            Self::Conflict => "the operation id is bound to a different request",
            Self::DeadlineExceeded => "the request's deadline passed",
            Self::Stopped => "a shutdown stopped the request before its next step",
            Self::ConcurrencyExceedsCapacity => {
                "the batch concurrency exceeds the workspace's admission capacity"
            }
        })
    }
}

impl EngineError {
    /// Returns the stable public failure code for this error.
    ///
    /// The mapping is the single authority for every host, so the same failure
    /// is reported with the same code by the CLI and by any later host.
    #[must_use]
    #[allow(
        clippy::too_many_lines,
        reason = "One exhaustive mapping is the single authority for every code"
    )]
    pub const fn failure_code(&self) -> FailureCode {
        match self {
            Self::SessionRoot(error) => error.failure_code(),
            Self::BundleSearch(vsift_application::BundleSearchError::Cancelled) => {
                FailureCode::Cancelled
            }
            Self::Storage(error) => storage_failure_code(*error),
            Self::OpenSession(error) => open_session_failure_code(*error),
            // The code the lookup answered before the typed error existed (L-127).
            Self::SessionNotPublished(storage) => storage_failure_code(*storage),
            Self::TranscriptRejected(rejected) => transcript_failure_code(*rejected),
            Self::TranscriptSource(TranscriptSourceError::SpecialFile(kind)) => {
                special_file_failure_code(*kind)
            }
            Self::TranscriptSource(
                TranscriptSourceError::InvalidPath | TranscriptSourceError::NotRegularFile,
            )
            | Self::UnsupportedVideoStream => FailureCode::InvalidSource,
            Self::UserConfiguration(error) => error.failure_code(),
            Self::SavedPlanRejected(code) => *code,
            Self::ManagedLifecycle(refusal) => refusal.failure_code(),
            Self::ManagedStorageUnavailable
            | Self::WorkingDirectoryUnavailable
            | Self::TranscriptSource(
                TranscriptSourceError::Io
                | TranscriptSourceError::SourcePath(_)
                | TranscriptSourceError::SymbolicLink,
            )
            | Self::Executable(ExecutableRejection::Uninspectable) => FailureCode::StorageIo,
            Self::UnrestrictedCleanRejected
            | Self::Clocks(_)
            | Self::ArtifactDirectoryNotAbsolute
            | Self::JobNotResumable { .. }
            | Self::JobSessionNotOpen { .. }
            | Self::JobRecordedWithAnotherRecognizer { .. }
            | Self::JobNotFound
            | Self::PlanAcceptance(_)
            | Self::TranscriptUnavailable
            | Self::TranscriptPending {
                progress: PendingTranscription::Interrupted,
                ..
            }
            | Self::InvalidTimeRange
            | Self::TermsNeedWhisper
            | Self::LanguageNeedsWhisper
            | Self::InvalidPageLimit
            | Self::BundleSearch(_)
            | Self::TranscriptQuery(_)
            | Self::NoAudioStream
            | Self::RangeOutsideSource
            | Self::TranscriptRevisionNotFound
            | Self::ModelNotReviewed
            | Self::InvalidSpeakerCount
            | Self::InvalidSpeakerLabel
            | Self::InvalidSpeakerName
            | Self::SpeakerRecordNotFound
            | Self::SearchQueryRejected(_)
            | Self::NoVideoStream
            | Self::CandidateQuery(_)
            | Self::CandidateCursorWithoutIndex
            | Self::ScreenChangeQuery(_)
            | Self::FrameNotSelected(_)
            | Self::EvidenceNotFound
            | Self::EvidenceKindMismatch
            | Self::CropOutsideParent
            | Self::NavigationRangeTooLong
            | Self::AudioRangeTooShort
            | Self::InvalidNavigation(_)
            | Self::CandidateNotFound
            | Self::WorkspaceNotDurable
            | Self::Executable(
                ExecutableRejection::NotAbsolute
                | ExecutableRejection::NotRegularFile
                | ExecutableRejection::Invalid,
            ) => FailureCode::InvalidArgument,
            Self::DependencyNotSelected(_)
            | Self::MediaToolUnavailable(_)
            | Self::ModelNotSelected
            | Self::LocalAsrToolUnavailable(_)
            | Self::LocalAsrModelUnavailable
            | Self::LocalAsrModelNotPinned
            | Self::VisualToolUnavailable(_)
            | Self::DiarizerUnavailable
            | Self::Executable(ExecutableRejection::NotFound) => FailureCode::MissingCapability,
            Self::SpeakerLabels(error) => speaker_label_failure_code(*error),
            Self::VisualAnalysisStopped(stop) => visual_stop_failure_code(*stop),
            Self::VisualIndexBuild(error) => visual_index_failure_code(*error),
            Self::Ocr(error) => error.failure_code(),
            Self::Watch(failure) => failure.failure_code(),
            Self::WatchFailedAfterKeep(failed) => failed.error.failure_code(),
            Self::SessionIndexInconsistent
            | Self::ReviewedPolicyInvalid
            | Self::Clock(_)
            | Self::Identifier(_)
            | Self::TranscriptAssembly(_)
            | Self::EvidenceAssembly
            | Self::JobInvariant => FailureCode::Internal,
            Self::RetranscriptionPublishedDiffers { .. } => FailureCode::IntegrityFailure,
            Self::IsolationUnavailable(_) => FailureCode::IsolationUnavailable,
            Self::Worker(failure) => failure.failure_code(),
            Self::JobBusy { .. }
            | Self::TranscriptionRunning { .. }
            | Self::RevisionLeftOpen { .. }
            | Self::SpeakersRevisionOpen { .. }
            | Self::RetranscriptionSuperseded { .. }
            | Self::AdmissionBusy { .. }
            | Self::ManagedInstallBusy
            | Self::TranscriptPending {
                progress: PendingTranscription::Running | PendingTranscription::Queued,
                ..
            } => FailureCode::Busy,
            Self::IdempotencyConflict { .. } => FailureCode::IdempotencyConflict,
            Self::JobCancelled { .. } | Self::JobInterrupted { .. } => FailureCode::Cancelled,
            Self::EvidenceBudgetExhausted | Self::AdmissionExceedsCapacity { .. } => {
                FailureCode::ResourceLimit
            }
            Self::EvidenceMedia(error) => evidence_media_failure_code(*error),
            Self::MediaToolVerificationFailed(failure) => {
                media_tool_verification_failure_code(failure.failure)
            }
            Self::LocalAsrVerificationFailed(failure) => {
                local_asr_verification_failure_code(*failure)
            }
            Self::LocalAsrFailed(failure) | Self::LocalAsrOutputUnusable { failure, .. } => {
                asr_failure_code(*failure)
            }
            Self::SourceProbe(error) => probe_failure_code(*error),
        }
    }
}

/// Public code for visual analysis that stopped before indexing anything of
/// the requested range (ADR 0018): the stop's own retryable code.
const fn visual_stop_failure_code(stop: VisualExtensionStop) -> FailureCode {
    match stop {
        VisualExtensionStop::Deadline { .. } => FailureCode::DeadlineExceeded,
        VisualExtensionStop::Busy { .. } => FailureCode::Busy,
        VisualExtensionStop::Cancelled { .. } => FailureCode::Cancelled,
        // A window budget is only reached after recording a window.
        VisualExtensionStop::WindowLimit => FailureCode::ResourceLimit,
    }
}

/// Public code for an evidence provider run that failed with nothing
/// extracted (ADR 0019).
///
/// A changed copy is an integrity failure; a provider that could not run,
/// or that did not extract a frame it had listed, is no working capability;
/// media the provider rejects is the source's; transient stops keep their
/// retryable codes; a request the adapter rejected is an internal fault.
pub(crate) const fn evidence_media_failure_code(error: EvidenceMediaError) -> FailureCode {
    match error {
        EvidenceMediaError::Busy => FailureCode::Busy,
        EvidenceMediaError::Deadline => FailureCode::DeadlineExceeded,
        EvidenceMediaError::Cancelled => FailureCode::Cancelled,
        EvidenceMediaError::SourceChanged => FailureCode::IntegrityFailure,
        EvidenceMediaError::FrameNotFound | EvidenceMediaError::Unavailable => {
            FailureCode::MissingCapability
        }
        EvidenceMediaError::NoDecodedAudio | EvidenceMediaError::Undecodable => {
            FailureCode::InvalidSource
        }
        EvidenceMediaError::ResourceLimit => FailureCode::ResourceLimit,
        EvidenceMediaError::Invalid => FailureCode::Internal,
    }
}

/// Public code for a visual index that could not be built (ADR 0018).
///
/// A provider that could not run on a window means no working capability; a
/// stored index that no longer describes the source is an integrity
/// failure; anything else is an internal fault. Transient sampling stops are
/// never errors of the build itself; they are mapped for completeness.
const fn visual_index_failure_code(error: VisualIndexBuildError) -> FailureCode {
    match error {
        VisualIndexBuildError::RangeOutsideSource => FailureCode::InvalidArgument,
        VisualIndexBuildError::ScopeMismatch => FailureCode::IntegrityFailure,
        VisualIndexBuildError::Sampling(sampling) => match sampling {
            VisualSamplingError::Io => FailureCode::MissingCapability,
            VisualSamplingError::Busy => FailureCode::Busy,
            VisualSamplingError::Deadline => FailureCode::DeadlineExceeded,
            VisualSamplingError::Cancelled => FailureCode::Cancelled,
            VisualSamplingError::Undecodable => FailureCode::InvalidSource,
        },
        VisualIndexBuildError::Invalid(_) => FailureCode::Internal,
    }
}

/// Public code for a failed local speech-recognition run (ADR 0017).
///
/// A recognizer or model that cannot be used, or that produced unusable
/// output, means no working capability; exhausted bounds (including a
/// recognizer that ended abnormally, usually for lack of memory) are resource
/// limits; audio that cannot be decoded is the source's fault. `Io` is storage
/// when the session's source copy or decoded audio could not be read, and a
/// missing capability when a recognizer process could not run.
pub(crate) const fn asr_failure_code(failure: AsrFailure) -> FailureCode {
    match failure.reason {
        AsrFailureReason::InvalidRange => FailureCode::InvalidArgument,
        AsrFailureReason::TooManyChunks
        | AsrFailureReason::ResourceLimit
        | AsrFailureReason::AbnormalTermination => FailureCode::ResourceLimit,
        AsrFailureReason::ModelChanged
        | AsrFailureReason::ModelUnavailable
        | AsrFailureReason::UnpinnedModel
        | AsrFailureReason::ProviderFailed
        | AsrFailureReason::UnparseableOutput
        | AsrFailureReason::MalformedOutput(_) => FailureCode::MissingCapability,
        AsrFailureReason::Cancelled => FailureCode::Cancelled,
        AsrFailureReason::Deadline => FailureCode::DeadlineExceeded,
        AsrFailureReason::Busy => FailureCode::Busy,
        AsrFailureReason::AudioUnavailable => FailureCode::InvalidSource,
        AsrFailureReason::Workspace => FailureCode::StorageIo,
        AsrFailureReason::Io => match failure.stage {
            AsrStage::AudioExtraction => FailureCode::StorageIo,
            AsrStage::Planning
            | AsrStage::RecognizerIdentity
            | AsrStage::Recognition
            | AsrStage::OutputValidation
            | AsrStage::Assembly => FailureCode::MissingCapability,
        },
        AsrFailureReason::InvalidRun(_) => FailureCode::Internal,
    }
}

/// Public code for speaker labels that could not be made or named (ADR 0031): the
/// codes a transcription uses for the same failures, and `RESOURCE_LIMIT` for a range
/// longer than the duration cap.
pub(crate) const fn speaker_label_failure_code(error: SpeakerLabelError) -> FailureCode {
    match error {
        SpeakerLabelError::RangeOutsideSource
        | SpeakerLabelError::RangeTooShort
        | SpeakerLabelError::Record(DiarizationError::NameForUnknownLabel) => {
            FailureCode::InvalidArgument
        }
        SpeakerLabelError::RangeTooLong { .. }
        | SpeakerLabelError::Diarization(
            DiarizationRunError::ResourceLimit | DiarizationRunError::AbnormalTermination,
        )
        | SpeakerLabelError::Record(
            DiarizationError::TooManyTurns | DiarizationError::TooManySpeakers,
        ) => FailureCode::ResourceLimit,
        SpeakerLabelError::Diarization(
            DiarizationRunError::EngineUnavailable
            | DiarizationRunError::EngineFailed
            | DiarizationRunError::UnparseableOutput,
        )
        | SpeakerLabelError::EngineChanged
        | SpeakerLabelError::Record(DiarizationError::TurnOutsideAudio) => {
            FailureCode::MissingCapability
        }
        SpeakerLabelError::Diarization(DiarizationRunError::Deadline) => {
            FailureCode::DeadlineExceeded
        }
        SpeakerLabelError::Diarization(DiarizationRunError::Cancelled) => FailureCode::Cancelled,
        SpeakerLabelError::Diarization(DiarizationRunError::Busy)
        | SpeakerLabelError::Record(DiarizationError::RevisionOpen) => FailureCode::Busy,
        SpeakerLabelError::Diarization(DiarizationRunError::NoAudio) => FailureCode::InvalidSource,
        SpeakerLabelError::Diarization(DiarizationRunError::Source) => {
            FailureCode::IntegrityFailure
        }
        SpeakerLabelError::Diarization(DiarizationRunError::Workspace) => FailureCode::StorageIo,
        SpeakerLabelError::Record(DiarizationError::OtherRevision)
        | SpeakerLabelError::Identity => FailureCode::Internal,
    }
}

/// Public code for a failed local-ASR preflight: the same as a run for a
/// failed transcription, and an unusable capability for a transcript that
/// missed the fixture's words.
const fn local_asr_verification_failure_code(failure: LocalAsrVerificationFailure) -> FailureCode {
    match failure {
        LocalAsrVerificationFailure::FixtureIntegrity => FailureCode::Internal,
        LocalAsrVerificationFailure::Workspace => FailureCode::StorageIo,
        LocalAsrVerificationFailure::FixtureMedia
        | LocalAsrVerificationFailure::UnexpectedTranscript => FailureCode::MissingCapability,
        LocalAsrVerificationFailure::Transcription(failure) => asr_failure_code(failure),
    }
}

impl EngineError {
    /// The typed transcript rejection behind this error, if any.
    ///
    /// Hosts use it to tell the caller how to correct a supplied transcript
    /// or its offset; the rejection may come from parsing or from alignment.
    #[must_use]
    pub const fn transcript_rejection(&self) -> Option<TranscriptImportError> {
        match self {
            Self::TranscriptRejected(rejection)
            | Self::OpenSession(OpenSessionError::TranscriptRejected(rejection)) => {
                Some(*rejection)
            }
            _ => None,
        }
    }

    /// The typed reason a search query was rejected, if that is why the
    /// search failed.
    ///
    /// Hosts use it to tell the caller how to correct the query; the reason
    /// never carries the query text.
    #[must_use]
    pub const fn search_query_rejection(&self) -> Option<SearchQueryRejection> {
        match self {
            Self::SearchQueryRejected(rejection) => Some(*rejection),
            _ => None,
        }
    }

    /// The existing `VSift` folder that was refused because other accounts
    /// can access it, if that is why the operation failed.
    ///
    /// Hosts use it to explain which folder to fix; the folder was not used
    /// or changed. Only the observed permission finding qualifies: links,
    /// unreadable permissions and I/O failures are not reported here.
    #[must_use]
    pub const fn non_private_folder(&self) -> Option<PrivateFolder> {
        match self {
            Self::UserConfiguration(UserConfigurationError::StorageNotPrivate) => {
                Some(PrivateFolder::UserConfiguration)
            }
            Self::SessionRoot(SessionRootError::NotPrivate) => Some(PrivateFolder::SessionRoot),
            _ => None,
        }
    }

    /// The media tool that transcript alignment needed but could not find.
    #[must_use]
    pub const fn missing_media_tool(&self) -> Option<RuntimeDependency> {
        match self {
            Self::MediaToolUnavailable(dependency) => Some(*dependency),
            _ => None,
        }
    }

    /// The check and reason that stopped the automatic media-tool preflight.
    ///
    /// Hosts use it to tell the caller which check failed and how to select
    /// working tools; the operation wrote nothing.
    #[must_use]
    pub const fn media_tool_verification_failure(&self) -> Option<MediaToolPreflightFailure> {
        match self {
            Self::MediaToolVerificationFailed(failure) => Some(*failure),
            _ => None,
        }
    }
}

/// Public code for a failed media-tool preflight.
///
/// A tool that cannot be started, rejects the reviewed fixture, floods its
/// output or returns wrong results means no working media capability is
/// available. A workspace that cannot be prepared is local storage, a deadline
/// is a deadline, and a corrupt embedded fixture is a defect in this build.
const fn media_tool_verification_failure_code(failure: MediaToolFailure) -> FailureCode {
    match failure {
        MediaToolFailure::ProcessFailure
        | MediaToolFailure::ProviderRejected
        | MediaToolFailure::OutputLimit
        | MediaToolFailure::UnexpectedResult => FailureCode::MissingCapability,
        MediaToolFailure::Workspace => FailureCode::StorageIo,
        MediaToolFailure::Deadline => FailureCode::DeadlineExceeded,
        MediaToolFailure::Cancelled => FailureCode::Cancelled,
        MediaToolFailure::FixtureIntegrity => FailureCode::Internal,
    }
}

impl fmt::Display for EngineError {
    #[allow(
        clippy::too_many_lines,
        reason = "One exhaustive list of every failure's fixed prose"
    )]
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SessionRoot(error) => error.fmt(formatter),
            Self::Storage(error) => error.fmt(formatter),
            Self::OpenSession(error) => error.fmt(formatter),
            Self::WorkingDirectoryUnavailable => {
                formatter.write_str("working directory is unavailable")
            }
            Self::TranscriptSource(error) => error.fmt(formatter),
            Self::TranscriptRejected(error) => error.fmt(formatter),
            Self::MediaToolUnavailable(dependency) => write!(
                formatter,
                "{} is needed to align a supplied transcript but was not found",
                dependency.display_name()
            ),
            Self::TranscriptUnavailable => formatter.write_str("session has no transcript"),
            Self::TranscriptPending { progress, .. } => formatter.write_str(match progress {
                PendingTranscription::Running => {
                    "session has no transcript to read yet; a transcription of it is running"
                }
                PendingTranscription::Queued => {
                    "session has no transcript to read yet; a transcription of it is waiting its turn"
                }
                PendingTranscription::Interrupted => {
                    "session has no transcript to read yet; a transcription of it was interrupted"
                }
            }),
            Self::InvalidTimeRange => {
                formatter.write_str("time range must have a positive duration")
            }
            Self::TermsNeedWhisper => formatter.write_str(
                "terms prompt only whisper.cpp; the host's speech recognizer takes no terms",
            ),
            Self::LanguageNeedsWhisper => formatter.write_str(
                "only whisper.cpp can be told a recording's language; the host's speech recognizer finds its own",
            ),
            Self::InvalidPageLimit => formatter.write_str("page limit must be 1 to 100"),
            Self::TranscriptQuery(error) => error.fmt(formatter),
            Self::UnrestrictedCleanRejected => {
                formatter.write_str("cleanup must be restricted to expired sessions")
            }
            Self::SessionIndexInconsistent => formatter.write_str("session index is inconsistent"),
            Self::UserConfiguration(error) => error.fmt(formatter),
            Self::DependencyNotSelected(dependency) => write!(
                formatter,
                "no {} executable is selected",
                dependency.display_name()
            ),
            Self::ModelNotSelected => formatter.write_str("no local ASR model is selected"),
            Self::Executable(error) => error.fmt(formatter),
            Self::ReviewedPolicyInvalid => {
                formatter.write_str("built-in reviewed policy failed its integrity check")
            }
            Self::SavedPlanRejected(code) => {
                write!(formatter, "saved plan was rejected ({})", code.identifier())
            }
            Self::PlanAcceptance(PlanAcceptanceError::ManagedUnavailable) => {
                formatter.write_str("no managed plan is available to accept")
            }
            Self::PlanAcceptance(PlanAcceptanceError::DigestMismatch) => {
                formatter.write_str("plan digest does not match the current plan")
            }
            Self::ManagedInstallBusy => formatter.write_str(
                "another managed installation, rollback or removal holds the managed root",
            ),
            Self::ManagedLifecycle(refusal) => refusal.fmt(formatter),
            Self::ManagedStorageUnavailable => {
                formatter.write_str("the private managed root could not be used")
            }
            Self::ArtifactDirectoryNotAbsolute => {
                formatter.write_str("the artifact directory must be an absolute path")
            }
            Self::Clock(error) => error.fmt(formatter),
            Self::Watch(failure) => failure.fmt(formatter),
            Self::WatchFailedAfterKeep(failed) => failed.error.fmt(formatter),
            Self::Identifier(error) => error.fmt(formatter),
            Self::MediaToolVerificationFailed(failure) => write!(
                formatter,
                "selected FFmpeg and FFprobe failed verification at the {} check ({})",
                failure.check.identifier(),
                failure.failure.identifier()
            ),
            Self::LocalAsrToolUnavailable(dependency) => write!(
                formatter,
                "{} is needed for local speech recognition but was not found",
                dependency.display_name()
            ),
            Self::LocalAsrModelUnavailable => {
                formatter.write_str("the configured local ASR model cannot be read")
            }
            Self::LocalAsrModelNotPinned => {
                formatter.write_str("the configured local ASR model is not a reviewed pinned model")
            }
            Self::ModelNotReviewed => {
                formatter.write_str("the model file is not a reviewed pinned model, so it was not registered")
            }
            Self::LocalAsrVerificationFailed(failure) => match failure {
                LocalAsrVerificationFailure::Transcription(asr) => {
                    write!(
                        formatter,
                        "local speech recognition failed verification: {asr}"
                    )
                }
                other => write!(
                    formatter,
                    "local speech recognition failed verification ({})",
                    other.identifier()
                ),
            },
            Self::LocalAsrFailed(failure) | Self::LocalAsrOutputUnusable { failure, .. } => {
                failure.fmt(formatter)
            }
            Self::NoAudioStream => formatter.write_str("the source has no decodable audio stream"),
            Self::RangeOutsideSource => {
                formatter.write_str("the requested range extends past the end of the source")
            }
            Self::SourceProbe(error) => error.fmt(formatter),
            Self::TranscriptRevisionNotFound => {
                formatter.write_str("the session has no transcript revision with that identity")
            }
            Self::DiarizerUnavailable => formatter
                .write_str("the speaker-diarization tool or one of its two models was not found"),
            Self::InvalidSpeakerCount => {
                formatter.write_str("a speaker count is a whole number from 1 to 16")
            }
            Self::InvalidSpeakerLabel => {
                formatter.write_str("a speaker label is S followed by a number, such as S2")
            }
            Self::InvalidSpeakerName => formatter
                .write_str("a speaker name is 1 to 128 bytes and holds no control character"),
            Self::SpeakerRecordNotFound => {
                formatter.write_str("the transcript revision has no speaker labels yet")
            }
            Self::SpeakerLabels(error) => error.fmt(formatter),
            Self::TranscriptAssembly(error) => error.fmt(formatter),
            Self::SearchQueryRejected(rejection) => rejection.fmt(formatter),
            Self::VisualToolUnavailable(dependency) => write!(
                formatter,
                "{} is needed to analyse the video's frames but was not found",
                dependency.display_name()
            ),
            Self::NoVideoStream => formatter.write_str("the source has no video stream"),
            Self::UnsupportedVideoStream => {
                formatter.write_str("the source has no video stream the media tools decode")
            }
            Self::CandidateQuery(error) => error.fmt(formatter),
            Self::ScreenChangeQuery(error) => error.fmt(formatter),
            Self::CandidateCursorWithoutIndex => {
                formatter.write_str("the session has no visual candidates this cursor could page")
            }
            Self::VisualAnalysisStopped(stop) => match stop {
                VisualExtensionStop::Deadline { .. } => {
                    formatter.write_str("visual analysis exceeded its deadline")
                }
                VisualExtensionStop::Busy { .. } => {
                    formatter.write_str("visual analysis could not be admitted")
                }
                VisualExtensionStop::Cancelled { .. } => {
                    formatter.write_str("visual analysis was cancelled")
                }
                VisualExtensionStop::WindowLimit => {
                    formatter.write_str("visual analysis reached its window budget")
                }
            },
            Self::VisualIndexBuild(error) => error.fmt(formatter),
            Self::Ocr(error) => error.fmt(formatter),
            Self::BundleSearch(error) => error.fmt(formatter),
            Self::Clocks(error) => error.fmt(formatter),
            Self::FrameNotSelected(error) => error.fmt(formatter),
            Self::EvidenceNotFound => {
                formatter.write_str("the session has no evidence item with that identity")
            }
            Self::EvidenceKindMismatch => {
                formatter.write_str("the parent evidence is of a kind this operation cannot use")
            }
            Self::CropOutsideParent => {
                formatter.write_str("the crop rectangle is not inside the parent image")
            }
            Self::NavigationRangeTooLong => formatter
                .write_str("the range is too long: at most 60 s for a burst and 30 s for audio"),
            Self::AudioRangeTooShort => {
                formatter.write_str("the length of the audio range rounds to no sample")
            }
            Self::InvalidNavigation(error) => error.fmt(formatter),
            Self::CandidateNotFound => {
                formatter.write_str("the session has no visual candidate with that identity")
            }
            Self::EvidenceBudgetExhausted => formatter.write_str(
                "the session has no room for more evidence; retain it and open a new session",
            ),
            Self::EvidenceMedia(error) => error.fmt(formatter),
            Self::EvidenceAssembly => {
                formatter.write_str("the evidence record could not be assembled")
            }
            Self::JobBusy { .. } => formatter.write_str("the job is running in another process"),
            Self::TranscriptionRunning { .. } => formatter.write_str(
                "a transcription of the session is running and holds the session root's capacity",
            ),
            Self::RevisionLeftOpen { .. } => formatter.write_str(
                "the session's open revision belongs to a job that has ended without sealing it",
            ),
            Self::SpeakersRevisionOpen { .. } => formatter.write_str(
                "the transcript revision to label is still open: a transcription is publishing it",
            ),
            Self::IdempotencyConflict { .. } => {
                formatter.write_str("the operation id is bound to a different request")
            }
            Self::JobCancelled { .. } => formatter.write_str("the job was cancelled"),
            Self::RetranscriptionSuperseded { .. } => {
                formatter.write_str("another revision replaced part of the range during the run")
            }
            Self::RetranscriptionPublishedDiffers { .. } => formatter.write_str(
                "the run would seal other text than it published; the published part was kept",
            ),
            Self::JobNotResumable { state, .. } => write!(
                formatter,
                "the job is {} and cannot be resumed",
                state.identifier()
            ),
            Self::JobInterrupted { .. } => formatter
                .write_str("the run was cancelled before it committed; the job is resumable"),
            Self::JobSessionNotOpen { .. } => {
                formatter.write_str("the job's session is closed or expired")
            }
            Self::JobRecordedWithAnotherRecognizer { .. } => formatter.write_str(
                "the job was recorded with another recogniser and cannot be continued",
            ),
            Self::JobNotFound => formatter.write_str("no session holds a job with that identity"),
            Self::SessionNotPublished(_) => {
                formatter.write_str("no published session has this identity")
            }
            Self::JobInvariant => formatter.write_str("a job record violated an invariant"),
            Self::WorkspaceNotDurable => {
                formatter.write_str("the worker workspace's policy is not durable")
            }
            Self::AdmissionExceedsCapacity { weight, capacity } => write!(
                formatter,
                "the work needs {weight} admission units but the root has {capacity}"
            ),
            Self::AdmissionBusy { .. } => {
                formatter.write_str("the session root's admission capacity stayed busy")
            }
            Self::IsolationUnavailable(gaps) => write!(
                formatter,
                "strict worker isolation is unavailable here ({gaps})"
            ),
            Self::Worker(failure) => failure.fmt(formatter),
        }
    }
}

impl Error for EngineError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SessionRoot(error) => Some(error),
            Self::Storage(error) => Some(error),
            Self::OpenSession(error) => Some(error),
            Self::Watch(failure) => Some(failure),
            Self::WatchFailedAfterKeep(failed) => Some(&failed.error),
            Self::UserConfiguration(error) => Some(error),
            Self::Executable(error) => Some(error),
            Self::Clock(error) => Some(error),
            Self::Identifier(error) => Some(error),
            Self::TranscriptSource(error) => Some(error),
            Self::TranscriptRejected(error) => Some(error),
            Self::TranscriptQuery(error) => Some(error),
            Self::LocalAsrFailed(error) | Self::LocalAsrOutputUnusable { failure: error, .. } => {
                Some(error)
            }
            Self::SourceProbe(error) => Some(error),
            Self::TranscriptAssembly(error) => Some(error),
            Self::SearchQueryRejected(error) => Some(error),
            Self::SpeakerLabels(error) => Some(error),
            Self::CandidateQuery(error) => Some(error),
            Self::ScreenChangeQuery(error) => Some(error),
            Self::VisualIndexBuild(error) => Some(error),
            Self::Ocr(error) => Some(error),
            Self::BundleSearch(error) => Some(error),
            Self::Clocks(error) => Some(error),
            Self::FrameNotSelected(error) => Some(error),
            Self::InvalidNavigation(error) => Some(error),
            Self::EvidenceMedia(error) => Some(error),
            Self::ManagedLifecycle(error) => Some(error),
            Self::EvidenceNotFound
            | Self::EvidenceKindMismatch
            | Self::CropOutsideParent
            | Self::NavigationRangeTooLong
            | Self::AudioRangeTooShort
            | Self::CandidateNotFound
            | Self::EvidenceBudgetExhausted
            | Self::EvidenceAssembly
            | Self::VisualToolUnavailable(_)
            | Self::NoVideoStream
            | Self::UnsupportedVideoStream
            | Self::CandidateCursorWithoutIndex
            | Self::VisualAnalysisStopped(_)
            | Self::LocalAsrToolUnavailable(_)
            | Self::LocalAsrModelUnavailable
            | Self::LocalAsrModelNotPinned
            | Self::LocalAsrVerificationFailed(_)
            | Self::NoAudioStream
            | Self::RangeOutsideSource
            | Self::TranscriptRevisionNotFound
            | Self::ModelNotReviewed
            | Self::DiarizerUnavailable
            | Self::InvalidSpeakerCount
            | Self::InvalidSpeakerLabel
            | Self::InvalidSpeakerName
            | Self::SpeakerRecordNotFound
            | Self::WorkingDirectoryUnavailable
            | Self::MediaToolUnavailable(_)
            | Self::MediaToolVerificationFailed(_)
            | Self::TranscriptUnavailable
            | Self::TranscriptPending { .. }
            | Self::InvalidTimeRange
            | Self::TermsNeedWhisper
            | Self::LanguageNeedsWhisper
            | Self::InvalidPageLimit
            | Self::UnrestrictedCleanRejected
            | Self::SessionIndexInconsistent
            | Self::DependencyNotSelected(_)
            | Self::ModelNotSelected
            | Self::ReviewedPolicyInvalid
            | Self::SavedPlanRejected(_)
            | Self::PlanAcceptance(_)
            | Self::ManagedInstallBusy
            | Self::ManagedStorageUnavailable
            | Self::ArtifactDirectoryNotAbsolute
            | Self::JobBusy { .. }
            | Self::TranscriptionRunning { .. }
            | Self::RevisionLeftOpen { .. }
            | Self::SpeakersRevisionOpen { .. }
            | Self::IdempotencyConflict { .. }
            | Self::JobCancelled { .. }
            | Self::RetranscriptionSuperseded { .. }
            | Self::RetranscriptionPublishedDiffers { .. }
            | Self::JobNotResumable { .. }
            | Self::JobInterrupted { .. }
            | Self::JobSessionNotOpen { .. }
            | Self::JobRecordedWithAnotherRecognizer { .. }
            | Self::JobNotFound
            | Self::SessionNotPublished(_)
            | Self::JobInvariant
            | Self::WorkspaceNotDurable
            | Self::AdmissionExceedsCapacity { .. }
            | Self::AdmissionBusy { .. }
            | Self::IsolationUnavailable(_)
            | Self::Worker(_) => None,
        }
    }
}

impl EngineError {
    /// The job a failure concerns, which hosts report in `affected_ids`.
    #[must_use]
    pub const fn affected_job(&self) -> Option<&JobId> {
        match self {
            Self::JobBusy { job }
            | Self::TranscriptionRunning { job, .. }
            | Self::TranscriptPending { job, .. }
            | Self::RevisionLeftOpen { job, .. }
            | Self::SpeakersRevisionOpen { job, .. }
            | Self::IdempotencyConflict { job }
            | Self::JobCancelled { job }
            | Self::RetranscriptionSuperseded { job }
            | Self::RetranscriptionPublishedDiffers { job }
            | Self::LocalAsrOutputUnusable { job, .. }
            | Self::JobNotResumable { job, .. }
            | Self::JobInterrupted { job, .. }
            | Self::JobSessionNotOpen { job, .. }
            | Self::JobRecordedWithAnotherRecognizer { job, .. } => Some(job),
            _ => None,
        }
    }

    /// The session a failure concerns, when the failure names one: hosts
    /// report it in `affected_ids` before the job.
    #[must_use]
    pub const fn affected_session(&self) -> Option<&SessionId> {
        match self {
            Self::JobInterrupted { session, .. }
            | Self::JobSessionNotOpen { session, .. }
            | Self::JobRecordedWithAnotherRecognizer { session, .. }
            | Self::TranscriptionRunning { session, .. }
            | Self::TranscriptPending { session, .. }
            | Self::RevisionLeftOpen { session, .. }
            | Self::SpeakersRevisionOpen { session, .. } => Some(session),
            _ => None,
        }
    }

    /// Turns a run the caller cancelled into [`EngineError::JobInterrupted`]
    /// for `session`, so the caller learns which job to resume; every other
    /// failure is converted as usual.
    pub(crate) fn from_job_run(error: JobRunError, session: &SessionId) -> Self {
        match error {
            JobRunError::Asr { job, failure }
                if failure.failure.reason == AsrFailureReason::Cancelled =>
            {
                Self::JobInterrupted {
                    session: session.clone(),
                    job,
                }
            }
            other => Self::from(other),
        }
    }

    /// Whether the failure is another request holding what an evidence
    /// command or `candidates` needs (#342, #370): the root's capacity, which
    /// the media adapter never waits for (the probe, an extraction, a window
    /// of analysis), or a session lock another request holds. The call that
    /// failed committed nothing; a worker's candidates step that fails `BUSY`
    /// keeps the windows its earlier calls committed (#433).
    pub(crate) const fn is_media_contention(&self) -> bool {
        matches!(
            self,
            Self::EvidenceMedia(EvidenceMediaError::Busy)
                | Self::SourceProbe(SourceProbeError::Busy)
                | Self::Storage(SessionStorageError::Busy)
                | Self::VisualAnalysisStopped(VisualExtensionStop::Busy { .. })
                | Self::VisualIndexBuild(VisualIndexBuildError::Sampling(
                    VisualSamplingError::Busy
                ))
        )
    }

    /// How long a caller should wait before retrying, in milliseconds, when
    /// the failure says so: a job running in another process, or a media
    /// call refused while a transcription of its session runs.
    #[must_use]
    pub fn retry_after_ms(&self) -> Option<u64> {
        match self {
            Self::JobBusy { .. }
            | Self::TranscriptionRunning { .. }
            | Self::Worker(WorkerFailure::Busy) => {
                u64::try_from(LIVE_JOB_RETRY_AFTER.as_millis()).ok()
            }
            Self::ManagedInstallBusy => Some(MANAGED_INSTALL_RETRY_AFTER_MS),
            Self::TranscriptPending {
                progress: PendingTranscription::Running | PendingTranscription::Queued,
                ..
            } => Some(TRANSCRIPT_PENDING_RETRY_AFTER_MS),
            Self::AdmissionBusy { retry_after_ms } => Some(*retry_after_ms),
            _ => None,
        }
    }
}

impl From<JobRunError> for EngineError {
    fn from(value: JobRunError) -> Self {
        match value {
            JobRunError::Busy { job } => Self::JobBusy { job },
            JobRunError::IdempotencyConflict { job } => Self::IdempotencyConflict { job },
            JobRunError::NotResumable { job, state } => Self::JobNotResumable { job, state },
            JobRunError::Cancelled { job } => Self::JobCancelled { job },
            JobRunError::Superseded { job } => Self::RetranscriptionSuperseded { job },
            JobRunError::PublishedDiffers { job } => Self::RetranscriptionPublishedDiffers { job },
            JobRunError::Asr { job, failure }
                if failure.failure.reason.cannot_succeed_on_resume() =>
            {
                Self::LocalAsrOutputUnusable {
                    job,
                    failure: failure.failure,
                }
            }
            JobRunError::Asr { failure, .. } => Self::LocalAsrFailed(failure.failure),
            JobRunError::Assembly(error) => Self::TranscriptAssembly(error),
            JobRunError::Storage(error) => Self::Storage(error),
            JobRunError::Job(error) => error.into(),
            JobRunError::Key(_) => Self::JobInvariant,
            JobRunError::AdmissionBusy { retry_after, .. } => Self::AdmissionBusy {
                retry_after_ms: u64::try_from(retry_after.as_millis()).unwrap_or(u64::MAX),
            },
        }
    }
}

impl From<JobStoreError> for EngineError {
    fn from(value: JobStoreError) -> Self {
        match value {
            JobStoreError::Storage(error) => Self::Storage(error),
            JobStoreError::NotFound => Self::JobNotFound,
            // Another attempt owns the job now.
            JobStoreError::StaleOwner => Self::Storage(SessionStorageError::Busy),
            JobStoreError::Transition(_) => Self::JobInvariant,
        }
    }
}

/// The public code the retry policy and the poison rule decide a job
/// failure by: the engine's single mapping.
pub(crate) fn job_failure_code(error: &JobRunError) -> FailureCode {
    EngineError::from(error.clone()).failure_code()
}

impl From<EngineError> for FailureCode {
    /// Presents an engine error as its stable public code at a host boundary.
    fn from(value: EngineError) -> Self {
        value.failure_code()
    }
}

impl From<SessionStorageError> for EngineError {
    fn from(value: SessionStorageError) -> Self {
        Self::Storage(value)
    }
}

impl From<SessionRootError> for EngineError {
    fn from(value: SessionRootError) -> Self {
        Self::SessionRoot(value)
    }
}

impl From<UserDependencyConfigError> for EngineError {
    fn from(value: UserDependencyConfigError) -> Self {
        Self::UserConfiguration(UserConfigurationError::from(value))
    }
}

impl From<ClockError> for EngineError {
    fn from(value: ClockError) -> Self {
        Self::Clock(value)
    }
}

impl From<IdentifierGenerationError> for EngineError {
    fn from(value: IdentifierGenerationError) -> Self {
        Self::Identifier(value)
    }
}

/// Public code for a failed session open.
///
/// Several causes keep a published code that is not what happened, because a
/// published code does not change within v1 (known limit L-127); each has a
/// remediation that says what did: a copy that ran out of time is not an
/// invalid source (#325), and a link, a root with no room, and a path that
/// names no file, names a folder or may not be read are not storage failures
/// (#265, #266, #369).
const fn open_session_failure_code(error: OpenSessionError) -> FailureCode {
    match error {
        OpenSessionError::InvalidSource
        | OpenSessionError::SourceCopyTooSlow
        | OpenSessionError::SourceCopyWouldBeTooSlow => FailureCode::InvalidSource,
        OpenSessionError::SourceIo
        | OpenSessionError::SourcePath(_)
        | OpenSessionError::SourceIsLink
        | OpenSessionError::SourceNoRoom => FailureCode::StorageIo,
        OpenSessionError::SourceSpecialFile(kind) => special_file_failure_code(kind),
        OpenSessionError::InvalidClock => FailureCode::InvalidArgument,
        OpenSessionError::Storage(storage) => storage_failure_code(storage),
        OpenSessionError::SourceProbe(probe) => probe_failure_code(probe),
        OpenSessionError::TranscriptRejected(rejected) => transcript_failure_code(rejected),
        OpenSessionError::TranscriptInvalid(_) => FailureCode::Internal,
        OpenSessionError::Cancelled => FailureCode::Cancelled,
        OpenSessionError::SourceFetch(_) => FailureCode::SourceFetchFailed,
    }
}

/// Public code for a source or supplied transcript that names a named pipe, a
/// device or a socket (#264): the code each kind had before it was refused
/// without being opened. A pipe and a device were opened and found to be no
/// regular file (`INVALID_SOURCE`, as documented); a socket cannot be opened
/// and its failed open was `STORAGE_IO`. Neither changes within v1 (known limit
/// L-127); the remediation is the same for all three.
const fn special_file_failure_code(kind: SpecialFileKind) -> FailureCode {
    match kind {
        SpecialFileKind::NamedPipe | SpecialFileKind::Device => FailureCode::InvalidSource,
        SpecialFileKind::Socket => FailureCode::StorageIo,
    }
}

const fn storage_failure_code(error: SessionStorageError) -> FailureCode {
    match error {
        SessionStorageError::UnsupportedGuarantee { .. } => FailureCode::MissingCapability,
        SessionStorageError::Busy => FailureCode::Busy,
        SessionStorageError::StateConflict => FailureCode::InvalidArgument,
        SessionStorageError::IntegrityFailure => FailureCode::IntegrityFailure,
        SessionStorageError::UnsupportedVersion => FailureCode::UnsupportedSchema,
        SessionStorageError::AccessDenied | SessionStorageError::Io => FailureCode::StorageIo,
        SessionStorageError::CapacityExhausted => FailureCode::ResourceLimit,
    }
}

/// Public code for a rejected transcript import.
///
/// Budget violations are resource limits, a wrong offset or source is the
/// caller's alignment request, and everything else is malformed input.
const fn transcript_failure_code(error: TranscriptImportError) -> FailureCode {
    let rejection = error.rejection();
    if rejection.is_resource_limit() {
        FailureCode::ResourceLimit
    } else if rejection.is_alignment() {
        FailureCode::InvalidArgument
    } else {
        FailureCode::InvalidSource
    }
}

/// Public code for a failed source-duration probe.
const fn probe_failure_code(error: SourceProbeError) -> FailureCode {
    match error {
        SourceProbeError::InvalidSource => FailureCode::InvalidSource,
        SourceProbeError::Busy => FailureCode::Busy,
        SourceProbeError::Deadline => FailureCode::DeadlineExceeded,
        SourceProbeError::Cancelled => FailureCode::Cancelled,
        SourceProbeError::ResourceLimit => FailureCode::ResourceLimit,
        SourceProbeError::Io => FailureCode::MissingCapability,
    }
}

/// Why a supplied transcript file could not be opened or read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptSourceError {
    /// The path is not an absolute, local, directly named file.
    InvalidPath,
    /// The path names something other than a regular file.
    NotRegularFile,
    /// The file could not be read.
    Io,
    /// The path could not be opened and the operating system said why: no file
    /// is there, it is a folder, or reading it is not allowed (#369); reported
    /// as the code `Io` always gave, `STORAGE_IO`, with a remediation that
    /// says what happened.
    SourcePath(SourcePathFault),
    /// The transcript's own final path component is a link, which is not
    /// followed (#265); reported as the 0.1.0 code, `STORAGE_IO`.
    SymbolicLink,
    /// The transcript's path names a named pipe, a device or a socket, refused
    /// before anything opened it (#264); reported with the code each kind had
    /// before ([`SpecialFileKind`]).
    SpecialFile(SpecialFileKind),
}

impl fmt::Display for TranscriptSourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPath => formatter.write_str("supplied transcript path is invalid"),
            Self::NotRegularFile => {
                formatter.write_str("supplied transcript is not a regular file")
            }
            Self::Io => formatter.write_str("supplied transcript could not be read"),
            Self::SourcePath(fault) => write!(formatter, "supplied transcript: {fault}"),
            Self::SymbolicLink => {
                formatter.write_str("supplied transcript is a link, which is not followed")
            }
            Self::SpecialFile(kind) => write!(formatter, "supplied transcript: {kind}"),
        }
    }
}

impl Error for TranscriptSourceError {}

/// Why the disposable-session root could not be used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionRootError {
    /// An explicitly selected or platform-derived root is not absolute.
    NotAbsolute,
    /// The platform variable naming the per-user cache is not set.
    PlatformDefaultUnavailable,
    /// The root, or the parent it would be created in, has no parent directory.
    WithoutParent,
    /// The directory that must contain the root's parent is missing, or the
    /// parent could not be created.
    ParentUnavailable,
    /// No session root exists yet, so there is no session to act on.
    Missing,
    /// The root is not a directory.
    NotDirectory,
    /// The root's permissions allow access outside the owning user.
    NotPrivate,
    /// Provisioning found the root already present.
    AlreadyExists,
    /// The root's recorded admission capacity is outside the supported bound.
    InvalidAdmissionCapacity,
    /// The directory exists but holds no ownership marker: `VSift` did not
    /// create it, and never adopts a directory it did not create. A person
    /// who named a folder of their own with `--session-root` lands here; the
    /// failure code stays `INTEGRITY_FAILURE` (the v1 answer since 0.1.0) and
    /// the host explains the refusal.
    OwnershipMarkerMissing,
    /// The root's ownership marker is present but not a valid `VSift` marker.
    InvalidOwnership,
    /// A required contained directory or lock anchor is invalid.
    InvalidLayout,
    /// The root exists but cannot be opened safely.
    Unavailable,
    /// The root's own final folder name is one `VSift` does not use (#232):
    /// empty, holding `:`, ending in a space or a dot, a reserved Windows
    /// device name, and on Windows a control character or `< > " | ? *`.
    /// Nothing was created. The code is `STORAGE_IO`, what this case answered
    /// as [`Self::Unavailable`] before it had a cause (known limit L-127); the
    /// host's remediation names the rule.
    NameNotAllowed,
    /// Another process was still creating the root when the bounded wait for
    /// it ended; a retry is expected to succeed.
    ProvisioningInProgress,
    /// A durable worker workspace was requested where OS-crash durability
    /// is not qualified (anything but Ubuntu 24.04 on local ext4); nothing
    /// was created.
    DurabilityUnavailable,
    /// The root already exists with another policy, or as an ordinary
    /// desktop root: a workspace's policy is immutable once created, and a
    /// desktop root never becomes a workspace (ADR 0021 D1).
    WorkspacePolicyMismatch,
    /// A worker workspace needs an explicit absolute root that is not the
    /// platform's per-user session cache.
    WorkspaceRootNotExplicit,
    /// Windows: the root's permissions grant only trusted principals and no
    /// longer hold an entry for the current user, so it cannot be opened (the
    /// state #443's race left a new root in before ADR 0026). Nothing was
    /// changed: `VSift` never gives the entry back itself. The code is
    /// `STORAGE_IO`, what this case answered as [`Self::Unavailable`] before it
    /// had a cause; the host's remediation says how to recover the folder.
    OwnAccessMissing,
}

impl SessionRootError {
    /// Returns the stable public failure code.
    #[must_use]
    pub const fn failure_code(self) -> FailureCode {
        match self {
            Self::NotAbsolute
            | Self::WithoutParent
            | Self::NotDirectory
            | Self::AlreadyExists
            | Self::InvalidAdmissionCapacity
            // A policy that differs from the recorded one is the same kind of
            // failure as a state conflict (`INVALID_ARGUMENT`): the request
            // cannot succeed against this root as it stands, and retrying it
            // unchanged never helps.
            | Self::WorkspacePolicyMismatch
            | Self::WorkspaceRootNotExplicit => FailureCode::InvalidArgument,
            Self::PlatformDefaultUnavailable | Self::DurabilityUnavailable => {
                FailureCode::MissingCapability
            }
            // A root other accounts can access is storage that cannot be used,
            // whether it was selected or is the platform default, reported like
            // a non-private per-user configuration folder.
            Self::ParentUnavailable
            | Self::Missing
            | Self::Unavailable
            | Self::NameNotAllowed
            | Self::OwnAccessMissing
            | Self::NotPrivate => FailureCode::StorageIo,
            // `INVALID_ARGUMENT` would say what happened to a person who named
            // their own folder, but 0.1.0 answered `INTEGRITY_FAILURE` (exit 7)
            // and v1 is additive only, so the code is kept and the remediation
            // carries the explanation (known limit L-126).
            Self::OwnershipMarkerMissing | Self::InvalidOwnership | Self::InvalidLayout => {
                FailureCode::IntegrityFailure
            }
            Self::ProvisioningInProgress => FailureCode::Busy,
        }
    }
}

impl fmt::Display for SessionRootError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotAbsolute => "session root must be absolute",
            Self::PlatformDefaultUnavailable => "per-user session cache location is unavailable",
            Self::WithoutParent => "session root has no parent directory",
            Self::ParentUnavailable => "session root parent directory is unavailable",
            Self::Missing => "session root does not exist",
            Self::NotDirectory => "session root is not a directory",
            Self::NotPrivate => "session root permissions are not private",
            Self::AlreadyExists => "session root already exists",
            Self::InvalidAdmissionCapacity => "session root admission capacity is invalid",
            Self::OwnershipMarkerMissing => "session root has no VSift ownership marker",
            Self::InvalidOwnership => "session root ownership marker is invalid",
            Self::InvalidLayout => "session root layout is invalid",
            Self::Unavailable => "session root is unavailable",
            Self::NameNotAllowed => "session root's folder name is not allowed",
            Self::OwnAccessMissing => {
                "session root's permissions hold no entry for the current user"
            }
            Self::ProvisioningInProgress => {
                "session root is still being created by another process"
            }
            Self::DurabilityUnavailable => {
                "durable publication is not qualified for this session root"
            }
            Self::WorkspacePolicyMismatch => "session root already exists with another policy",
            Self::WorkspaceRootNotExplicit => {
                "a worker workspace needs an explicit absolute session root"
            }
        })
    }
}

impl Error for SessionRootError {}

impl From<SessionStoreOpenError> for SessionRootError {
    fn from(value: SessionStoreOpenError) -> Self {
        match value {
            SessionStoreOpenError::RootMustBeAbsolute => Self::NotAbsolute,
            SessionStoreOpenError::RootUnavailable => Self::Unavailable,
            SessionStoreOpenError::RootNameNotAllowed => Self::NameNotAllowed,
            SessionStoreOpenError::RootNotDirectory => Self::NotDirectory,
            SessionStoreOpenError::RootNotPrivate => Self::NotPrivate,
            SessionStoreOpenError::OwnershipMarkerMissing => Self::OwnershipMarkerMissing,
            SessionStoreOpenError::InvalidOwnership => Self::InvalidOwnership,
            SessionStoreOpenError::InvalidLayout => Self::InvalidLayout,
            SessionStoreOpenError::RootAlreadyExists => Self::AlreadyExists,
            SessionStoreOpenError::InvalidAdmissionCapacity => Self::InvalidAdmissionCapacity,
            SessionStoreOpenError::DurabilityUnavailable => Self::DurabilityUnavailable,
            SessionStoreOpenError::RootOwnerAccessMissing => Self::OwnAccessMissing,
        }
    }
}

impl From<InfrastructureSessionRootError> for SessionRootError {
    fn from(value: InfrastructureSessionRootError) -> Self {
        match value {
            InfrastructureSessionRootError::RootMustBeAbsolute => Self::NotAbsolute,
            InfrastructureSessionRootError::RootWithoutParent => Self::WithoutParent,
            InfrastructureSessionRootError::ParentUnavailable => Self::ParentUnavailable,
            InfrastructureSessionRootError::ProvisioningInProgress => Self::ProvisioningInProgress,
            InfrastructureSessionRootError::Store(error) => Self::from(error),
        }
    }
}

/// Why the per-user dependency configuration could not be read or changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UserConfigurationError {
    /// The per-user configuration location is unavailable or relative.
    Unavailable,
    /// A selected executable is not an absolute regular file.
    InvalidExecutable,
    /// A selected model is not an absolute, nonempty regular file.
    InvalidModel,
    /// The configuration directory or file is a link, not regular, or cannot
    /// be inspected or written safely.
    UnsafeStorage,
    /// The existing configuration directory is accessible to other accounts.
    /// It was left unchanged.
    StorageNotPrivate,
    /// The stored record is malformed.
    InvalidRecord,
    /// A concurrent writer holds the configuration lock.
    Busy,
    /// The operating system could not complete a storage operation.
    Io,
}

impl UserConfigurationError {
    /// Returns the stable public failure code.
    #[must_use]
    pub const fn failure_code(self) -> FailureCode {
        match self {
            Self::Unavailable => FailureCode::MissingCapability,
            Self::InvalidExecutable | Self::InvalidModel => FailureCode::InvalidArgument,
            // A folder other accounts can access is storage that cannot be
            // used, not a malformed record or a missing capability; it is not
            // retryable until the user fixes it, which the remediation explains.
            Self::UnsafeStorage | Self::StorageNotPrivate | Self::Io => FailureCode::StorageIo,
            Self::InvalidRecord => FailureCode::IntegrityFailure,
            Self::Busy => FailureCode::Busy,
        }
    }
}

impl fmt::Display for UserConfigurationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "per-user configuration location is unavailable",
            Self::InvalidExecutable => "selected executable is not an absolute regular file",
            Self::InvalidModel => "selected model is not an absolute nonempty regular file",
            Self::UnsafeStorage => "per-user configuration storage is not private",
            Self::StorageNotPrivate => {
                "per-user configuration folder is accessible to other accounts"
            }
            Self::InvalidRecord => "per-user dependency configuration is invalid",
            Self::Busy => "per-user dependency configuration is busy",
            Self::Io => "per-user dependency configuration I/O failed",
        })
    }
}

impl Error for UserConfigurationError {}

impl From<UserDependencyConfigError> for UserConfigurationError {
    fn from(value: UserDependencyConfigError) -> Self {
        match value {
            UserDependencyConfigError::Unavailable => Self::Unavailable,
            UserDependencyConfigError::InvalidExecutable => Self::InvalidExecutable,
            UserDependencyConfigError::InvalidModel => Self::InvalidModel,
            UserDependencyConfigError::UnsafeStorage => Self::UnsafeStorage,
            UserDependencyConfigError::StorageNotPrivate => Self::StorageNotPrivate,
            UserDependencyConfigError::InvalidRecord => Self::InvalidRecord,
            UserDependencyConfigError::Busy => Self::Busy,
            UserDependencyConfigError::Io => Self::Io,
        }
    }
}

/// Why a selected executable was not accepted for verification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecutableRejection {
    /// The path is relative.
    NotAbsolute,
    /// Nothing exists at the path.
    NotFound,
    /// The path does not name a regular file.
    NotRegularFile,
    /// The path's metadata could not be inspected safely.
    Uninspectable,
    /// The selection is otherwise invalid.
    Invalid,
}

impl fmt::Display for ExecutableRejection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotAbsolute => "executable path must be absolute",
            Self::NotFound => "executable was not found",
            Self::NotRegularFile => "executable is not a regular file",
            Self::Uninspectable => "executable could not be inspected",
            Self::Invalid => "executable selection is invalid",
        })
    }
}

impl Error for ExecutableRejection {}

impl From<&ExecutableResolutionError> for ExecutableRejection {
    fn from(value: &ExecutableResolutionError) -> Self {
        match value {
            ExecutableResolutionError::PathNotAbsolute => Self::NotAbsolute,
            ExecutableResolutionError::NotFound => Self::NotFound,
            ExecutableResolutionError::NotRegularFile => Self::NotRegularFile,
            ExecutableResolutionError::Inspection(_) => Self::Uninspectable,
            ExecutableResolutionError::SearchDirectoryNotAbsolute
            | ExecutableResolutionError::InvalidProviderName => Self::Invalid,
        }
    }
}

#[cfg(test)]
mod tests {
    use vsift_application::{
        OpenSessionError, SessionStorageError, SourcePathFault, SpecialFileKind,
    };
    use vsift_domain::FailureCode;
    use vsift_infrastructure::{SessionStoreOpenError, UserDependencyConfigError};

    use super::{EngineError, SessionRootError, job_failure_code};

    /// P10 PR 3: a run its caller cancelled names the session and job to
    /// resume (`CANCELLED`); a job whose session ended names both too
    /// (`INVALID_ARGUMENT`); any other run failure converts as before and
    /// names no session.
    #[test]
    fn interrupted_and_session_less_jobs_name_their_session_and_job()
    -> Result<(), Box<dyn std::error::Error>> {
        use vsift_application::{
            AsrFailure, AsrFailureReason, AsrRunFailure, AsrStage, JobRunError,
        };
        use vsift_domain::{JobId, SessionId};

        let job = JobId::parse("job_0123456789abcdef")?;
        let session = SessionId::parse("ses_0123456789abcdef")?;
        let failure = |reason| JobRunError::Asr {
            job: job.clone(),
            failure: AsrRunFailure {
                failure: AsrFailure {
                    stage: AsrStage::Recognition,
                    reason,
                },
                chunk: Some(1),
            },
        };
        let interrupted = EngineError::from_job_run(failure(AsrFailureReason::Cancelled), &session);
        assert_eq!(
            interrupted,
            EngineError::JobInterrupted {
                session: session.clone(),
                job: job.clone()
            }
        );
        assert_eq!(interrupted.failure_code(), FailureCode::Cancelled);
        assert_eq!(interrupted.affected_session(), Some(&session));
        assert_eq!(interrupted.affected_job(), Some(&job));
        assert_eq!(interrupted.retry_after_ms(), None);

        let deadline = EngineError::from_job_run(failure(AsrFailureReason::Deadline), &session);
        assert!(matches!(deadline, EngineError::LocalAsrFailed(_)));
        assert_eq!(deadline.affected_session(), None);

        let ended = EngineError::JobSessionNotOpen {
            session: session.clone(),
            job: job.clone(),
        };
        assert_eq!(ended.failure_code(), FailureCode::InvalidArgument);
        assert_eq!(ended.affected_session(), Some(&session));
        assert_eq!(ended.affected_job(), Some(&job));
        assert_eq!(
            EngineError::OpenSession(OpenSessionError::Cancelled).failure_code(),
            FailureCode::Cancelled
        );
        Ok(())
    }

    /// P10 PR 2: every job failure has its public code, names its job and,
    /// only for a live job, a retry hint; job-store and job-run failures
    /// map through the same authority.
    #[test]
    fn job_failures_have_their_public_codes_jobs_and_hints()
    -> Result<(), Box<dyn std::error::Error>> {
        use vsift_application::{JobRunError, JobStoreError};
        use vsift_domain::{JobId, JobState};

        let job = JobId::parse("job_0123456789abcdef")?;
        for (error, code, hint) in [
            (
                EngineError::JobBusy { job: job.clone() },
                FailureCode::Busy,
                Some(2_000),
            ),
            (
                EngineError::IdempotencyConflict { job: job.clone() },
                FailureCode::IdempotencyConflict,
                None,
            ),
            (
                EngineError::JobCancelled { job: job.clone() },
                FailureCode::Cancelled,
                None,
            ),
            (
                EngineError::RetranscriptionSuperseded { job: job.clone() },
                FailureCode::Busy,
                None,
            ),
            (
                EngineError::JobNotResumable {
                    job: job.clone(),
                    state: JobState::Failed,
                },
                FailureCode::InvalidArgument,
                None,
            ),
        ] {
            assert_eq!(error.failure_code(), code, "{error}");
            assert_eq!(error.affected_job(), Some(&job), "{error}");
            assert_eq!(error.retry_after_ms(), hint, "{error}");
        }
        assert_eq!(
            EngineError::JobNotFound.failure_code(),
            FailureCode::InvalidArgument
        );
        assert_eq!(
            EngineError::JobInvariant.failure_code(),
            FailureCode::Internal
        );
        assert_eq!(EngineError::JobNotFound.affected_job(), None);
        assert_eq!(
            EngineError::from(JobStoreError::StaleOwner),
            EngineError::Storage(SessionStorageError::Busy)
        );
        assert_eq!(
            job_failure_code(&JobRunError::Busy { job: job.clone() }),
            FailureCode::Busy
        );
        assert_eq!(
            job_failure_code(&JobRunError::Storage(SessionStorageError::Io)),
            FailureCode::StorageIo
        );
        Ok(())
    }

    #[test]
    fn storage_failures_keep_their_public_codes() {
        for (error, code) in [
            (SessionStorageError::Busy, FailureCode::Busy),
            (
                SessionStorageError::StateConflict,
                FailureCode::InvalidArgument,
            ),
            (
                SessionStorageError::IntegrityFailure,
                FailureCode::IntegrityFailure,
            ),
            (
                SessionStorageError::UnsupportedVersion,
                FailureCode::UnsupportedSchema,
            ),
            (SessionStorageError::AccessDenied, FailureCode::StorageIo),
            (SessionStorageError::Io, FailureCode::StorageIo),
            (
                SessionStorageError::CapacityExhausted,
                FailureCode::ResourceLimit,
            ),
        ] {
            assert_eq!(EngineError::Storage(error).failure_code(), code);
            assert_eq!(
                EngineError::OpenSession(OpenSessionError::Storage(error)).failure_code(),
                code
            );
        }
        assert_eq!(
            EngineError::OpenSession(OpenSessionError::InvalidClock).failure_code(),
            FailureCode::InvalidArgument
        );
        // #232: a root name VSift does not use keeps the code of the
        // unavailable root it was reported as; its remediation states the rule.
        assert_eq!(
            EngineError::SessionRoot(SessionRootError::NameNotAllowed).failure_code(),
            EngineError::SessionRoot(SessionRootError::Unavailable).failure_code()
        );
        assert_eq!(
            EngineError::SessionRoot(SessionRootError::NameNotAllowed).failure_code(),
            FailureCode::StorageIo
        );
        // #265: a link keeps the code 0.1.0 gave it (v1 is additive only); its
        // remediation says what happened (L-127).
        assert_eq!(
            EngineError::OpenSession(OpenSessionError::SourceIsLink).failure_code(),
            FailureCode::StorageIo
        );
        assert_eq!(
            EngineError::TranscriptSource(super::TranscriptSourceError::SymbolicLink)
                .failure_code(),
            FailureCode::StorageIo
        );
        // #266: a source that does not fit the root keeps the CLI path's code; its
        // remediation says what happened (L-127).
        assert_eq!(
            EngineError::OpenSession(OpenSessionError::SourceNoRoom).failure_code(),
            FailureCode::StorageIo
        );
        assert_eq!(
            EngineError::OpenSession(OpenSessionError::SourceIo).failure_code(),
            FailureCode::StorageIo
        );
        // #369: a path that names no file, a folder or a file that may not be
        // read keeps the code 0.2.0 gave it, for the video and for a supplied
        // transcript; the remediation says what happened (L-127).
        for fault in SourcePathFault::ALL {
            assert_eq!(
                EngineError::OpenSession(OpenSessionError::SourcePath(fault)).failure_code(),
                FailureCode::StorageIo,
                "{fault}"
            );
            assert_eq!(
                EngineError::TranscriptSource(super::TranscriptSourceError::SourcePath(fault))
                    .failure_code(),
                FailureCode::StorageIo,
                "{fault}"
            );
        }
        // #264: a named pipe, a device or a socket is refused before it is
        // opened; each keeps the code it had (a pipe and a device were opened
        // and found to be no regular file, a socket failed to open), for the
        // video and for a supplied transcript; the remediation says what it is.
        for kind in SpecialFileKind::ALL {
            let code = match kind {
                SpecialFileKind::NamedPipe | SpecialFileKind::Device => FailureCode::InvalidSource,
                SpecialFileKind::Socket => FailureCode::StorageIo,
            };
            assert_eq!(
                EngineError::OpenSession(OpenSessionError::SourceSpecialFile(kind)).failure_code(),
                code,
                "{kind}"
            );
            assert_eq!(
                EngineError::TranscriptSource(super::TranscriptSourceError::SpecialFile(kind))
                    .failure_code(),
                code,
                "{kind}"
            );
        }
        // #325: a copy that outran its time keeps the code it always had, the
        // one of an invalid source (v1 is additive only); its remediation says
        // the copy was slow and the video was not judged (L-127).
        assert_eq!(
            EngineError::OpenSession(OpenSessionError::SourceCopyTooSlow).failure_code(),
            FailureCode::InvalidSource
        );
        assert_eq!(
            EngineError::OpenSession(OpenSessionError::SourceCopyWouldBeTooSlow).failure_code(),
            FailureCode::InvalidSource
        );
        assert_eq!(
            EngineError::OpenSession(OpenSessionError::InvalidSource).failure_code(),
            FailureCode::InvalidSource
        );
    }

    /// #443: a root that lost its user's own entry keeps the code of the
    /// unavailable root it was reported as; its remediation says how to
    /// recover it.
    #[test]
    fn a_root_without_its_users_entry_keeps_the_unavailable_roots_code() {
        assert_eq!(
            EngineError::SessionRoot(SessionRootError::OwnAccessMissing).failure_code(),
            EngineError::SessionRoot(SessionRootError::Unavailable).failure_code()
        );
        assert_eq!(
            SessionRootError::from(SessionStoreOpenError::RootOwnerAccessMissing),
            SessionRootError::OwnAccessMissing
        );
    }

    #[test]
    fn store_open_failures_map_through_the_root_error() {
        for (error, code) in [
            (
                SessionStoreOpenError::RootNotPrivate,
                FailureCode::StorageIo,
            ),
            (
                SessionStoreOpenError::RootOwnerAccessMissing,
                FailureCode::StorageIo,
            ),
            (
                SessionStoreOpenError::InvalidLayout,
                FailureCode::IntegrityFailure,
            ),
            // Kept apart from a wrong marker so the host can explain it, and
            // kept on the 0.1.0 code (#261, L-126).
            (
                SessionStoreOpenError::OwnershipMarkerMissing,
                FailureCode::IntegrityFailure,
            ),
            (
                SessionStoreOpenError::InvalidOwnership,
                FailureCode::IntegrityFailure,
            ),
            (
                SessionStoreOpenError::RootUnavailable,
                FailureCode::StorageIo,
            ),
        ] {
            assert_eq!(
                EngineError::SessionRoot(SessionRootError::from(error)).failure_code(),
                code
            );
        }
        assert_eq!(
            SessionRootError::from(SessionStoreOpenError::OwnershipMarkerMissing),
            SessionRootError::OwnershipMarkerMissing
        );
        assert_eq!(
            SessionRootError::from(SessionStoreOpenError::InvalidOwnership),
            SessionRootError::InvalidOwnership
        );
    }

    #[test]
    fn a_root_still_being_created_is_retryable_busy() {
        let error =
            SessionRootError::from(vsift_infrastructure::SessionRootError::ProvisioningInProgress);
        assert_eq!(error, SessionRootError::ProvisioningInProgress);
        assert_eq!(
            EngineError::SessionRoot(error).failure_code(),
            FailureCode::Busy
        );
    }

    #[test]
    fn media_tool_preflight_failures_map_by_reason() {
        use vsift_application::{MediaToolCheck, MediaToolFailure, MediaToolPreflightFailure};

        for (failure, code) in [
            (
                MediaToolFailure::ProcessFailure,
                FailureCode::MissingCapability,
            ),
            (
                MediaToolFailure::ProviderRejected,
                FailureCode::MissingCapability,
            ),
            (
                MediaToolFailure::OutputLimit,
                FailureCode::MissingCapability,
            ),
            (
                MediaToolFailure::UnexpectedResult,
                FailureCode::MissingCapability,
            ),
            (MediaToolFailure::Workspace, FailureCode::StorageIo),
            (MediaToolFailure::Deadline, FailureCode::DeadlineExceeded),
            (MediaToolFailure::Cancelled, FailureCode::Cancelled),
            (MediaToolFailure::FixtureIntegrity, FailureCode::Internal),
        ] {
            let preflight = MediaToolPreflightFailure {
                check: MediaToolCheck::Probe,
                failure,
            };
            let error = EngineError::MediaToolVerificationFailed(preflight);
            assert_eq!(error.failure_code(), code);
            assert_eq!(error.media_tool_verification_failure(), Some(preflight));
        }
    }

    /// ADR 0017: local-ASR failures use existing codes only.
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "One table of every local-ASR failure"
    )]
    fn local_asr_failures_map_to_existing_codes() -> Result<(), Box<dyn std::error::Error>> {
        use vsift_application::{
            AsrFailure, AsrFailureReason, AsrStage, LocalAsrVerificationFailure, UnusableChunk,
            UnusableChunks,
        };
        use vsift_domain::{MediaTime, ProviderOutputError, TimeRange, TranscriptRevisionError};

        let most_unusable = AsrFailureReason::MalformedOutput(UnusableChunks {
            unusable: 3,
            answered: 5,
            planned: 8,
            first: UnusableChunk {
                index: 0,
                window: TimeRange::new(
                    MediaTime::from_micros(0),
                    MediaTime::from_micros(30_000_000),
                )?,
                error: ProviderOutputError::OutOfOrderSegments,
            },
        });
        for (reason, code) in [
            (AsrFailureReason::InvalidRange, FailureCode::InvalidArgument),
            (AsrFailureReason::TooManyChunks, FailureCode::ResourceLimit),
            (
                AsrFailureReason::ModelChanged,
                FailureCode::MissingCapability,
            ),
            (
                AsrFailureReason::ModelUnavailable,
                FailureCode::MissingCapability,
            ),
            (
                AsrFailureReason::UnpinnedModel,
                FailureCode::MissingCapability,
            ),
            (AsrFailureReason::Cancelled, FailureCode::Cancelled),
            (AsrFailureReason::Deadline, FailureCode::DeadlineExceeded),
            (AsrFailureReason::Busy, FailureCode::Busy),
            (AsrFailureReason::ResourceLimit, FailureCode::ResourceLimit),
            (
                AsrFailureReason::AbnormalTermination,
                FailureCode::ResourceLimit,
            ),
            (
                AsrFailureReason::AudioUnavailable,
                FailureCode::InvalidSource,
            ),
            (
                AsrFailureReason::ProviderFailed,
                FailureCode::MissingCapability,
            ),
            (
                AsrFailureReason::UnparseableOutput,
                FailureCode::MissingCapability,
            ),
            // The published code stays when most chunks' answers are unusable
            // (#353): the remediation, not a new code, says what is true.
            (most_unusable, FailureCode::MissingCapability),
            (AsrFailureReason::Workspace, FailureCode::StorageIo),
            (AsrFailureReason::Io, FailureCode::MissingCapability),
            (
                AsrFailureReason::InvalidRun(TranscriptRevisionError::InvalidAsrRun),
                FailureCode::Internal,
            ),
        ] {
            let failure = AsrFailure {
                stage: AsrStage::Recognition,
                reason,
            };
            assert_eq!(EngineError::LocalAsrFailed(failure).failure_code(), code);
            assert_eq!(
                EngineError::LocalAsrVerificationFailed(
                    LocalAsrVerificationFailure::Transcription(failure)
                )
                .failure_code(),
                code
            );
        }
        let unreadable_audio = AsrFailure {
            stage: AsrStage::AudioExtraction,
            reason: AsrFailureReason::Io,
        };
        assert_eq!(
            EngineError::LocalAsrFailed(unreadable_audio).failure_code(),
            FailureCode::StorageIo
        );
        for (failure, code) in [
            (
                LocalAsrVerificationFailure::FixtureIntegrity,
                FailureCode::Internal,
            ),
            (
                LocalAsrVerificationFailure::Workspace,
                FailureCode::StorageIo,
            ),
            (
                LocalAsrVerificationFailure::FixtureMedia,
                FailureCode::MissingCapability,
            ),
            (
                LocalAsrVerificationFailure::UnexpectedTranscript,
                FailureCode::MissingCapability,
            ),
        ] {
            assert_eq!(
                EngineError::LocalAsrVerificationFailed(failure).failure_code(),
                code
            );
        }
        for (error, code) in [
            (EngineError::NoAudioStream, FailureCode::InvalidArgument),
            (
                EngineError::RangeOutsideSource,
                FailureCode::InvalidArgument,
            ),
            (
                EngineError::TranscriptRevisionNotFound,
                FailureCode::InvalidArgument,
            ),
            (
                EngineError::LocalAsrModelNotPinned,
                FailureCode::MissingCapability,
            ),
            (
                EngineError::LocalAsrToolUnavailable(vsift_domain::RuntimeDependency::Whisper),
                FailureCode::MissingCapability,
            ),
        ] {
            assert_eq!(error.failure_code(), code);
        }
        Ok(())
    }

    /// #353: a run that failed because most chunks' answers were unusable is
    /// its own error, which names its job (hosts put it in `affected_ids`) and
    /// keeps the published code; every other recognition failure of a run still
    /// converts as before and names no job.
    #[test]
    fn most_chunks_unusable_names_its_job_and_keeps_the_published_code()
    -> Result<(), Box<dyn std::error::Error>> {
        use vsift_application::{
            AsrFailure, AsrFailureReason, AsrRunFailure, AsrStage, JobRunError, UnusableChunk,
            UnusableChunks,
        };
        use vsift_domain::{JobId, MediaTime, ProviderOutputError, SessionId, TimeRange};

        let job = JobId::parse("job_0123456789abcdef")?;
        let session = SessionId::parse("ses_0123456789abcdef")?;
        let reason = AsrFailureReason::MalformedOutput(UnusableChunks {
            unusable: 6,
            answered: 6,
            planned: 10,
            first: UnusableChunk {
                index: 0,
                window: TimeRange::new(
                    MediaTime::from_micros(0),
                    MediaTime::from_micros(30_000_000),
                )?,
                error: ProviderOutputError::TooManyRejectedSegments,
            },
        });
        let run_failure = JobRunError::Asr {
            job: job.clone(),
            failure: AsrRunFailure {
                failure: AsrFailure {
                    stage: AsrStage::OutputValidation,
                    reason,
                },
                chunk: Some(0),
            },
        };
        for error in [
            EngineError::from(run_failure.clone()),
            EngineError::from_job_run(run_failure.clone(), &session),
        ] {
            assert!(
                matches!(&error, EngineError::LocalAsrOutputUnusable { job: named, .. } if *named == job),
                "{error:?}"
            );
            assert_eq!(error.failure_code(), FailureCode::MissingCapability);
            assert_eq!(error.affected_job(), Some(&job));
            assert_eq!(error.retry_after_ms(), None);
        }
        // The retry policy and the poison rule decide by the same code.
        assert_eq!(
            job_failure_code(&run_failure),
            FailureCode::MissingCapability
        );
        assert!(run_failure.cannot_succeed_on_resume());
        // Another recognition failure keeps its error, and no job.
        let deadline = JobRunError::Asr {
            job: job.clone(),
            failure: AsrRunFailure {
                failure: AsrFailure {
                    stage: AsrStage::Recognition,
                    reason: AsrFailureReason::Deadline,
                },
                chunk: Some(1),
            },
        };
        assert!(!deadline.cannot_succeed_on_resume());
        let converted = EngineError::from(deadline);
        assert!(matches!(converted, EngineError::LocalAsrFailed(_)));
        assert_eq!(converted.affected_job(), None);
        Ok(())
    }

    /// ADR 0019: evidence failures reuse existing public codes.
    #[test]
    fn evidence_failures_keep_existing_public_codes() {
        use vsift_application::EvidenceMediaError;
        for (error, code) in [
            (
                EngineError::FrameNotSelected(vsift_domain::FrameSelectionError::AtOrAfterEnd),
                FailureCode::InvalidArgument,
            ),
            (EngineError::EvidenceNotFound, FailureCode::InvalidArgument),
            (
                EngineError::EvidenceKindMismatch,
                FailureCode::InvalidArgument,
            ),
            (EngineError::CropOutsideParent, FailureCode::InvalidArgument),
            (
                EngineError::NavigationRangeTooLong,
                FailureCode::InvalidArgument,
            ),
            (
                EngineError::AudioRangeTooShort,
                FailureCode::InvalidArgument,
            ),
            (
                EngineError::InvalidNavigation(vsift_domain::NavigationError::ToleranceTooLarge),
                FailureCode::InvalidArgument,
            ),
            (EngineError::CandidateNotFound, FailureCode::InvalidArgument),
            (
                EngineError::EvidenceBudgetExhausted,
                FailureCode::ResourceLimit,
            ),
            (EngineError::EvidenceAssembly, FailureCode::Internal),
            (
                EngineError::EvidenceMedia(EvidenceMediaError::Busy),
                FailureCode::Busy,
            ),
            (
                EngineError::EvidenceMedia(EvidenceMediaError::Deadline),
                FailureCode::DeadlineExceeded,
            ),
            (
                EngineError::EvidenceMedia(EvidenceMediaError::Cancelled),
                FailureCode::Cancelled,
            ),
            (
                EngineError::EvidenceMedia(EvidenceMediaError::SourceChanged),
                FailureCode::IntegrityFailure,
            ),
            (
                EngineError::EvidenceMedia(EvidenceMediaError::FrameNotFound),
                FailureCode::MissingCapability,
            ),
            (
                EngineError::EvidenceMedia(EvidenceMediaError::Unavailable),
                FailureCode::MissingCapability,
            ),
            (
                EngineError::EvidenceMedia(EvidenceMediaError::NoDecodedAudio),
                FailureCode::InvalidSource,
            ),
            (
                EngineError::EvidenceMedia(EvidenceMediaError::Undecodable),
                FailureCode::InvalidSource,
            ),
            (
                EngineError::EvidenceMedia(EvidenceMediaError::ResourceLimit),
                FailureCode::ResourceLimit,
            ),
            (
                EngineError::EvidenceMedia(EvidenceMediaError::Invalid),
                FailureCode::Internal,
            ),
        ] {
            assert_eq!(error.failure_code(), code, "{error}");
        }
    }

    /// ADR 0018: a rejected search query is an invalid argument that keeps
    /// its typed reason; search adds no failure code.
    #[test]
    fn rejected_search_queries_are_invalid_arguments() {
        for rejection in vsift_domain::SearchQueryRejection::ALL {
            let error = EngineError::SearchQueryRejected(rejection);
            assert_eq!(error.failure_code(), FailureCode::InvalidArgument);
            assert_eq!(error.search_query_rejection(), Some(rejection));
        }
        assert_eq!(EngineError::InvalidPageLimit.search_query_rejection(), None);
    }

    #[test]
    fn configuration_failures_keep_their_public_codes() {
        for (error, code) in [
            (
                UserDependencyConfigError::Unavailable,
                FailureCode::MissingCapability,
            ),
            (
                UserDependencyConfigError::InvalidModel,
                FailureCode::InvalidArgument,
            ),
            (
                UserDependencyConfigError::InvalidRecord,
                FailureCode::IntegrityFailure,
            ),
            (UserDependencyConfigError::Busy, FailureCode::Busy),
            (UserDependencyConfigError::Io, FailureCode::StorageIo),
            (
                UserDependencyConfigError::StorageNotPrivate,
                FailureCode::StorageIo,
            ),
        ] {
            assert_eq!(EngineError::from(error).failure_code(), code);
        }
    }

    #[test]
    fn only_a_folder_other_accounts_can_access_is_reported_as_not_private() {
        use vsift_contract::PrivateFolder;

        assert_eq!(
            EngineError::from(UserDependencyConfigError::StorageNotPrivate).non_private_folder(),
            Some(PrivateFolder::UserConfiguration)
        );
        assert_eq!(
            EngineError::SessionRoot(SessionRootError::from(
                SessionStoreOpenError::RootNotPrivate
            ))
            .non_private_folder(),
            Some(PrivateFolder::SessionRoot)
        );
        for error in [
            EngineError::from(UserDependencyConfigError::UnsafeStorage),
            EngineError::from(UserDependencyConfigError::Io),
            EngineError::SessionRoot(SessionRootError::Unavailable),
            EngineError::Storage(SessionStorageError::AccessDenied),
        ] {
            assert_eq!(error.non_private_folder(), None);
        }
    }
}

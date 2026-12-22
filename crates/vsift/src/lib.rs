//! The embeddable `VSift` engine.
//!
//! This crate is the one library API every `VSift` host uses: the command-line
//! interface today, and later a worker, an indexing service and a desktop
//! application (the MCP server of ADR 0039, `vsift-mcp`, runs the CLI and
//! needs only `vsift-contract`)
//! ([ADR 0016](https://github.com/smormah/vsift/blob/main/docs/decisions/0016-embeddable-engine-and-evidence-contract.md)).
//! A host builds an [`Engine`] from explicit [`EngineConfig`] and
//! [`EnginePorts`], calls typed operations, and presents the typed results,
//! usually through the `vsift-contract` wire types so every host emits the same
//! JSON.
//!
//! # Stability
//!
//! **This library API is 0.x and unstable.** It may change in any release
//! until it is declared stable. The stable public surfaces are the CLI and its
//! versioned v1 JSON contract, not these Rust types.
//!
//! # Construction
//!
//! [`Engine::new`] performs no I/O and reads no global state. Locations
//! ([`SessionRootLocation`], [`UserConfigurationLocation`]) are resolved when an
//! operation first needs them, so each failure surfaces from the operation that
//! used the location. Time and identity come only from the injected [`Clock`]
//! and [`IdentifierSource`]; [`EnginePorts::system`] supplies the production
//! clock and random identifiers.
//!
//! # Operations
//!
//! - **Setup:** [`Engine::check_setup`], [`Engine::plan_setup`] with
//!   [`EvaluatedSetupPlan::validate_acceptance`] for saved-plan acceptance,
//!   [`Engine::configure_executable`] and [`Engine::configure_model`]; managed
//!   lifecycle (P13 PR 6): [`Engine::list_managed`], [`Engine::rollback_managed`],
//!   [`Engine::remove_managed`] and the read-only [`Engine::repair_managed`].
//! - **Sessions:** [`Engine::ingest`], [`Engine::list_sessions`],
//!   [`Engine::session_status`], [`Engine::renew_session`],
//!   [`Engine::close_session`], [`Engine::retain_session`] and
//!   [`Engine::clean_sessions`].
//! - **Transcripts:** [`Engine::ingest`] with a [`SuppliedTranscriptRequest`]
//!   imports a `SubRip` or `WebVTT` sidecar; [`Engine::retranscribe`]
//!   transcribes the session's speech, or one range of it, locally with
//!   whisper.cpp into a new revision (the only operation that runs local ASR);
//!   [`Engine::transcript`] pages the newest revision, or any earlier one by
//!   identity.
//! - **Search:** [`Engine::search`] finds a literal query in a revision's
//!   segments, ranked phrase matches first, and reports which parts of the
//!   searched range no transcript covers.
//! - **Visual candidates:** [`Engine::candidates`] pages the visual
//!   candidates of a source range, first analysing the range's missing 60 s
//!   windows with `FFmpeg` (at most 30 per call), and reports which parts of
//!   the range are not analysed or could not be.
//! - **Evidence navigation (P09):** [`Engine::frame_get`] (a time or a visual
//!   candidate), [`Engine::frame_neighbours`], [`Engine::frame_burst`],
//!   [`Engine::crop`] and [`Engine::audio`] extract exact frames, their
//!   neighbours, bursts, crops and WAV clips with lineage records; a repeated
//!   request is answered from its committed record without running a
//!   provider, and files are delivered as verified session artifact paths.
//! - **Jobs (P10):** [`Engine::retranscribe`] runs as a recoverable job: the
//!   same request after an interruption continues it from its chunk
//!   checkpoints, and a retry with the same operation id returns its commit.
//!   [`Engine::job_status`], [`Engine::job_resume`] and [`Engine::job_cancel`]
//!   act on a job by its id.
//! - **Worker requests (P11):** [`Engine::run_work_request`] runs one
//!   versioned job request in a worker workspace, each step at most once per
//!   operation id (replay, conflict, busy and continuation from its request
//!   record), with a deadline and a two-stage shutdown;
//!   [`Engine::worker_readiness`] states what a worker host runs under.
//! - **Bundles:** [`Engine::validate_bundle`].
//! - **Handoff check (P13 PR 5):** [`Engine::handoff_session_records`] reads,
//!   without renewing it, the identities one session holds, so a host can
//!   resolve a draft handoff's citations with `vsift_contract::HandoffCheck`.
//! - **Verification:** [`Engine::verify_media_tools`] and
//!   [`Engine::identify_model`]; no CLI command calls these. Operations that
//!   run `FFmpeg`/`FFprobe` on user media (today [`Engine::ingest`] with a
//!   transcript) first run an automatic preflight that verifies the resolved
//!   tools once per tool identity and records the pass in private per-user
//!   state; a failure is [`EngineError::MediaToolVerificationFailed`] and
//!   nothing is written. [`EnginePorts::with_media_tool_verifier`] replaces the
//!   reviewed fixture verifier for tests and hosts with their own authority.
//!   [`Engine::retranscribe`] also runs a local-ASR preflight that transcribes
//!   a reviewed speech clip once per recognizer identity;
//!   [`EnginePorts::with_local_asr_verifier`] and
//!   [`EnginePorts::with_speech_recognizer`] replace it or the recognizer.
//!
//! # Errors
//!
//! Every operation fails with a typed [`EngineError`] that keeps its cause.
//! [`EngineError::failure_code`] is the single mapping to the stable public
//! failure code.
//!
//! # Boundaries
//!
//! The domain, application and infrastructure crates are implementation detail.
//! The value types that appear in this API are re-exported here so a host
//! never depends on those crates, and infrastructure types are mirrored rather
//! than exposed.

#![forbid(unsafe_code)]

mod asr;
mod batch;
mod bundle_search;
mod candidates;
mod clocks;
mod engine;
mod error;
mod evidence;
mod growth;
mod handoff;
mod install;
mod isolation;
mod jobs;
mod lifecycle;
mod local_asr_check;
mod managed;
mod pages;
mod prepare;
mod progress;
mod screen_changes;
mod screen_text;
mod search;
mod sessions;
mod setup;
mod skill;
mod speakers;
mod transcripts;
mod verification;
mod watch;
mod worker;
mod workspace;

pub use asr::{
    JobSummary, PUBLICATION_INTERVAL, RecognitionSeed, RetranscribeOutcome,
    RetranscribePublication, RetranscribeRange, RetranscribeRequest,
};
pub use batch::{BatchEvent, BatchLineEnd, BatchProgress, MAX_BATCH_CONCURRENCY, WorkBatchRun};
pub use bundle_search::{BundleSearchRequest, BundleSearchResults};
pub use candidates::{CandidatesRange, CandidatesRequest, CandidatesResults};
pub use clocks::{ClocksRequest, ClocksResults, ClocksState, DEFAULT_CLOCK_FRAMES};
pub use engine::{
    Engine, EngineConfig, EnginePorts, HostIsolation, MAX_SESSION_ROOT_WAIT, ManagedRootLocation,
    SessionRootLocation, UserConfigurationLocation,
};
pub use error::{
    EngineError, ExecutableRejection, MANAGED_INSTALL_RETRY_AFTER_MS, PendingTranscription,
    SessionRootError, TRANSCRIPT_PENDING_RETRY_AFTER_MS, TranscriptSourceError,
    UserConfigurationError, WorkerFailure,
};
pub use evidence::{
    AudioClipRequest, CropEvidenceRequest, CropRectangle, DEFAULT_BURST_FRAMES,
    DEFAULT_NEIGHBOUR_COUNT, EvidenceFile, EvidenceResults, FrameBurstRequest, FrameGetRequest,
    FrameNeighboursRequest, FrameTarget,
};
pub use growth::ReadGrowth;
pub use handoff::HandoffSessionLookup;
pub use install::{SetupInstallOutcome, SetupInstallRequest};
pub use isolation::{IsolationGap, IsolationGaps, IsolationProfile, attest_host_isolation};
pub use jobs::{
    JobCancelOutcome, JobCancelReport, JobResumeReport, JobResumeRequest, JobStatusReport,
    MAX_LISTED_SESSION_JOBS, SessionJobEntry, SessionJobs, StreamStatus,
};
pub use lifecycle::{InstallCleanup, ManagedListing, ManagedRepairDiagnosis};
pub use local_asr_check::DEFAULT_LOCAL_ASR_CHECK_BUDGET;
pub use prepare::{
    JobStartPlan, JobStartRequest, JobStartState, ModeBasis, PROGRESS_RECORD_INTERVAL,
    RecognitionShare, VISUAL_BATCH_WINDOWS,
};
pub use progress::{AdmissionWaitCause, AdmissionWaiting, JobProgress, ProgressObserver};
pub use screen_changes::{ScreenChangeItem, ScreenChangesRequest, ScreenChangesResults};
pub use screen_text::{
    DEFAULT_OCR_THREADS, OCR_RUNNER_NAME, OcrError, ScreenTextRange, ScreenTextRequest,
    ScreenTextResults, ScreenTextWindows,
};
pub use search::{
    ScreenTextResultHit, ScreenTextSearch, ScreenTextSearchRequest, ScreenTextSearchResults,
    SearchRange, SearchRequest, SearchResultHit, SearchResults,
};
pub use sessions::{
    BundleSummary, CleanDecision, CleanEntry, CleanMode, CleanPage, CleanRequest, CleanScope,
    FreeSpaceReserveCheck, IngestOutcome, IngestRequest, LinkIngestRequest, SESSION_CLOSE_JOB_WAIT,
    SessionListEntry, SessionPage, SessionSnapshot, SourceRetention, SuppliedTranscriptRequest,
};
pub use setup::{
    DEFAULT_PROBE_TIMEOUT, EvaluatedSetupPlan, ExecutableSelections, SetupCheckReport,
    SetupCheckRequest, SetupPlanRequest,
};
pub use skill::{SkillError, SkillTarget};
pub use speakers::{
    DIARIZER_EXECUTABLE, DiarizerSelection, NameSpeakerRequest, SpeakersRange, SpeakersRequest,
    SpeakersView,
};
pub use transcripts::{TranscriptExcerpt, TranscriptQuery};
pub use verification::{
    Cancellation, MediaToolSelection, MediaToolVerificationRequest, ModelSelection,
};
/// Where a stream of a `prepare` job is (`job status`, ADR 0033).
pub use vsift_application::StreamPhase;
pub use vsift_application::{DiarizationRunError, MAX_DIARIZATION_MICROS, SpeakerLabelError};
/// Why a speaker record was refused (ADR 0031), inside [`SpeakerLabelError::Record`].
pub use vsift_domain::DiarizationError;
pub use vsift_domain::{AgentClient, ReplacePolicy};
pub use vsift_domain::{
    EVIDENCE_ARTIFACTS_PER_FRAME, MAX_WATCH_FRAMES, frames_that_fit, readable_time,
};
/// Starting the background runner of `job start` (ADR 0033): the host gives
/// the executable and its arguments, and the runner outlives it.
pub use vsift_infrastructure::{DetachedRunner, Detachment, launch_detached};
pub use watch::{
    OutputNameError, WatchFailedAfterKeep, WatchFailure, WatchFile, WatchFrame, WatchKept,
    WatchOutcome, WatchOutputKind, WatchOutputNames, WatchRequest,
};
pub use worker::{MAX_CANDIDATE_CALLS, WorkOutcome, WorkRequestRun};
pub use workspace::{WorkspaceInit, WorkspaceInitOutcome, WorkspaceInitRequest};

pub use vsift_application::{
    AsrFailure, AsrFailureReason, AsrStage, Clock, ClockError, IdentifierGenerationError,
    IdentifierSource, LocalAsrCheckFailure, LocalAsrCheckOutcome, LocalAsrModelStatus,
    LocalAsrNotRunReason, LocalAsrSetupStatus, LocalAsrVerification, LocalAsrVerificationFailure,
    LocalAsrVerificationSource, LocalAsrVerifier, ManagedSpeechModel, MediaToolCheck,
    MediaToolFailure, MediaToolPreflightFailure, MediaToolVerification, MediaToolVerifier,
    ModelVerification, OpenSessionError, OpenSessionOutcome, PlanAcceptanceError,
    RecognizerIdentity, RegisteredSpeechModel, Resumability, RuntimeDiagnosis, SessionStorageError,
    SetupProfile, SourcePathFault, SourceProbeError, SpecialFileKind, SpeechModelInUse,
    SpeechModelSource, SpeechPcm, SpeechRecognitionError, SpeechRecognizer, TranscriptBuildError,
    TranscriptQueryError, UnusableChunk, UnusableChunks,
};
/// Screen-change values that appear in this API (ADR 0034).
pub use vsift_application::{
    CROPPED_REGIONS_PER_CHANGE, ComparedChange, CropStop, CropSummary, DEFAULT_SCREEN_CHANGE_PAGE,
    MAX_CROPS_PER_CALL, MAX_SCREEN_CHANGE_PAGE, RegionCrops, ScreenChangeCrops,
    ScreenChangeQueryError, ScreenChangeResume, ScreenChangeResumeReason, ScreenChangeStop,
    TakenFrame,
};
/// Visual-candidate values that appear in this API.
pub use vsift_application::{
    CandidateQueryError, MAX_WINDOWS_PER_EXTENSION, VisualExtensionStop, VisualIndexBuildError,
    VisualSamplingError,
};
/// Managed-installation values that appear in this API (P13).
pub use vsift_application::{
    CompatibilitySmokeCheck, CompatibilitySmokeFailure, CompatibilitySmokeFailureReason,
    ComponentInstallFailure, ComponentInstallOutcome, ComponentInstallReport, CorePart,
    CorePartSet, DownloadFailureReason, InstallFailureReason, InstallStep, ManagedInstallReport,
    ManagedPlanAvailability, ManagedUpdate, OptionalCapability, OptionalComponent,
    OptionalComponentSet, PieceProgress, PieceStage, StageDisposal, StageRetentionReason,
    SupersessionReason, UserSuppliedKind, UserSuppliedTool,
};
/// Managed-lifecycle values that appear in this API (P13 PR 6).
pub use vsift_application::{
    ComponentInventory, MANAGED_COMPONENTS, ManagedInventory, ManagedLifecycleRefusal,
    ManagedRemovalTarget, ManagedSelection, ManagedVersionFault, ManagedVersionRecord,
    ManagedVersionState, PreviousSelection, RETAINED_MANAGED_VERSIONS, RemovalReport,
    RepairFinding, RepairFindingKind, RepairFix, RepairPlan, RepairStatus, RollbackOutcome,
    SelectionRecord, SelectionStatus, StageSweep, VersionRemovalReport, VersionRemovalStatus,
};
/// On-screen text values that appear in this API (OCR, ADR 0030).
pub use vsift_application::{
    DEFAULT_SCREEN_TEXT_FRAMES_PER_CALL, EngineLine, EngineReading,
    MAX_SCREEN_TEXT_FRAMES_PER_CALL, ScreenTextImage, ScreenTextReadError, ScreenTextReader,
    ScreenTextStop,
};
/// Evidence-navigation values that appear in this API (P09).
pub use vsift_application::{
    EvidenceMediaError, MAX_FRAMES_PER_CALL, MAX_IMAGE_BYTES_PER_CALL, MAX_PIXELS_PER_CALL,
};
/// Why a crop rectangle's text or geometry was rejected.
pub use vsift_domain::GeometryError;
pub use vsift_domain::{
    ADMISSION_RETRY_AFTER, AdmissionBudget, AdmissionBudgetError, AdmissionWait, AttemptFailure,
    DependencyState, DependencyStatus, DurabilityRequirement, EvidenceId, FailureClass,
    FailureCode, IdentifierError, JobId, JobKind, JobMode, JobState, MAX_ADMISSION_WAIT,
    MAX_FIRST_WINDOW_MICROS, MAX_RECOGNIZER_THREADS, MediaProgress, OperationId, OperationStatus,
    PrepareStream, ProbeTimeout, ProbeTimeoutKind, ProgressStage, ProgressUnit, ProgressUpdate,
    PublicationGuarantee, QUEUED_YIELD_WAIT, RuntimeCapability, RuntimeDependency,
    RuntimeReadiness, SessionId, SessionLifetime, SessionLifetimePolicy, SessionPhase, SourceId,
    StorageGeneration, WorkspacePolicy, WorkspacePolicyError, WorkspaceRetention,
};
/// Online-source values that appear in this API (ADR 0028).
pub use vsift_domain::{
    AddressCheck, DirectLinkOrigin, DownloadLimits, DownloadLimitsError, HostName, PageJoin,
    PageOrigin, PageProvider, PageToolRecord, PageToolVersion, PageVideoId, SourceFetchReason,
    SourceLink, SourceOrigin,
};
/// Transcript evidence values that appear in this API.
pub use vsift_domain::{
    AlignmentOrigin, CarriedFrom, Confidence, ConfidenceOrigin, CueMarkup, CueSource, CueText,
    CueTiming, CursorError, InheritedRevision, LanguageTag, MediaTime, ProviderEndTrim,
    SegmentOrigin, SegmentRejectionCount, SegmentRejectionKind, SidecarIdentity, SourceSegment,
    SourceSegmentId, SourceSegmentState, SpeakerLabel, TimeRange, TranscriptFormat,
    TranscriptImportError, TranscriptOffset, TranscriptProvenance, TranscriptRejection,
    TranscriptRevision, TranscriptRevisionId, TranscriptSegment, TranscriptSegmentId,
    TranscriptWarning, TranscriptWarningKind, TranscriptWarnings,
};
/// Time-anchoring values that appear in this API (ADR 0029).
pub use vsift_domain::{
    AnchorConfidence, AnchorConsistency, AnchorSource, CivilDateTime, ClockReading, ClockTime,
    TimeAnchor, TimeAnchorError, TimeAnchors, UtcOffset,
};
/// Local-ASR provenance values reachable from [`TranscriptProvenance`], and
/// the values a host-supplied [`SpeechRecognizer`] works with.
pub use vsift_domain::{
    AsrChunkOutcome, AsrChunkRecord, AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider,
    AsrProviderBuild, AsrRun, ChunkPlan, ChunkTime, PlannedChunk, ProviderChunkOutput,
    ProviderOutputError, ProviderSegment, ProviderToken, ProviderTokenKind, ReviewedAsrModel,
    Sha256Hex,
};
/// Evidence-navigation values that appear in this API (P09).
pub use vsift_domain::{
    BurstExtent, CropParseError, CropRect, CropRegion, EvidenceDetail, EvidenceItem, EvidenceMedia,
    EvidenceMediaKind, EvidenceOperation, EvidenceProfile, EvidenceRecord, EvidenceRequest,
    EvidenceSelection, EvidenceSubject, FrameRef, FrameSelection, FrameSelectionError, FrameTiming,
    FrameTolerance, NavigationError, NeighbourStop, OperationKey, PartialReason, SelectionRole,
    SourceCheck, TimeBase,
};
/// Visual-candidate values that appear in this API.
pub use vsift_domain::{
    CandidateChange, CandidateOmission, CandidateReason, CandidateStability, CoverageGapReason,
    FrameDimensions, VISUAL_CELL_MICROS, VISUAL_FRAME_HEIGHT, VISUAL_FRAME_WIDTH,
    VISUAL_SAMPLE_INTERVAL_MICROS, VISUAL_WINDOW_MICROS, VisualCandidate, VisualCandidateId,
    VisualCoverageGap, VisualDelta, VisualHash, VisualIndex, VisualIndexError, VisualIndexId,
    VisualIndexProfile, VisualIndexWindow, VisualWindow, VisualWindowOutcome,
};
/// Screen-change values that appear in this API (ADR 0034).
pub use vsift_domain::{
    ChangeRegion, FrameComparison, MAX_CHANGE_REGIONS, MotionPart, PlannedScreenChange,
    RegionComparison, SCREEN_CHANGE_JOIN_DISTANCE, SCREEN_CHANGE_PIXEL_LEVEL, SCREEN_CHANGE_TILE,
    SCREEN_CHANGE_TILE_PIXELS, ScreenChangeId, ScreenChangeKind, ScreenChangeProfile,
};
pub use vsift_domain::{ClockId, ClockStatementError, GapId};
/// Search values that appear in this API.
pub use vsift_domain::{
    CoverageBasis, MAX_SEARCH_QUERY_BYTES, MAX_SEARCH_TERMS, MIN_PART_WORD_CHARS, SearchCoverage,
    SearchMatch, SearchMatchCounts, SearchQuery, SearchQueryRejection,
};
/// What a person says of a recording's language, and what a run made of a
/// stretch's (story Q23).
pub use vsift_domain::{
    GivenLanguage, LanguageChoice, LanguageDoubt, LanguageReading, LanguageSource, SpokenLanguage,
};
/// How an `ocr` call reads, and where a line it answers with came from (ADR
/// 0030, notes of 2026-12-22).
pub use vsift_domain::{LineOrigin, ScreenTextReading};
/// The person's terms for the recogniser's prompt, and the flags a read
/// computes from them (ADR 0040).
pub use vsift_domain::{
    MAX_PROMPT_BYTES, MAX_PROMPT_TERM_BYTES, MAX_PROMPT_TERMS, PromptFlag, PromptFlags,
    PromptTerms, PromptTermsError,
};
/// The reviewed managed components (P13).
pub use vsift_domain::{ManagedComponent, ManagedVersionKey, ManagedVersionKeyError};

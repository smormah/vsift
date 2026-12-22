//! Application use cases and infrastructure ports for `VSift`.

#![forbid(unsafe_code)]

use std::future::Future;

use vsift_domain::{DependencyStatus, RuntimeCapability, RuntimeDependency, RuntimeReadiness};

mod agent_skill;
mod asr;
mod bundle_search;
mod clock;
mod evidence;
mod identifiers;
mod install;
mod job;
mod local_asr_setup;
mod managed_lifecycle;
mod provisioning;
mod screen_change;
mod screen_text;
mod screen_text_search;
mod search;
mod session;
mod since;
mod speakers;
mod speech_model;
mod storage;
mod transcript;
mod verification;
mod visual;
mod watch;

pub use agent_skill::{
    SkillFolderError, SkillFolderOutcome, SkillFolders, SkillInstallOutcome, install_skill,
    skill_folder_states,
};
pub use asr::{
    AsrCancellation, AsrFailure, AsrFailureReason, AsrRevisionRequest, AsrRunFailure, AsrStage,
    AsrTranscription, CheckpointScope, CheckpointUse, ChunkGate, ChunkSeed, DecodingPass,
    NoObserver, NoProgress, ProgressSink, RecognizerIdentity, RevisionSplice, RunObserver,
    RunSoFar, SeedPort, SpeechAudioError, SpeechAudioSource, SpeechPcm, SpeechRecognitionError,
    SpeechRecognizer, TranscribeRangeRequest, UnusableChunk, UnusableChunks, build_asr_revision,
    build_open_asr_revision, build_stopped_asr_revision, retranscription_range, transcribe_range,
    transcribe_range_checkpointed,
};
pub use bundle_search::{
    BUNDLE_SEARCH_READ_BUDGET, BundleHit, BundleHitEvidence, BundleIdentity, BundleNotSearched,
    BundleNotSearchedReason, BundleScreenText, BundleScreenTextHit, BundleSearchCounts,
    BundleSearchError, BundleSearchInput, BundleSearchOutcome, BundleSessionCoverage,
    BundleSessionEntry, BundleTranscript, BundleUnreadable, FoundBundle, FoundBundles,
    MAX_BUNDLE_MANIFEST_BYTES, MAX_BUNDLE_SEARCH_ENTRIES, MAX_BUNDLE_SEARCH_PATHS,
    MAX_BUNDLES_PER_SEARCH, OpenedBundle, search_bundles,
};
pub use clock::{Clock, ClockError, StoppedStopwatch, Stopwatch};
pub use evidence::{
    AudioExtractor, CropRequest, EvidenceBudget, EvidenceCall, EvidenceControl, EvidenceError,
    EvidenceExtraction, EvidenceIdentityError, EvidenceMediaError, EvidenceScope, EvidenceStop,
    ExtractedClip, ExtractedFrame, ExtractedMedia, FrameAtRequest, FrameExtractor,
    MAX_FRAMES_PER_CALL, MAX_IMAGE_BYTES_PER_CALL, MAX_PIXELS_PER_CALL, VideoStreamFacts,
    evidence_id, evidence_request_key, extract_audio, extract_burst, extract_crop,
    extract_frame_at, extract_neighbours, find_evidence_item, find_reusable_record,
    verify_evidence_record,
};
pub use identifiers::{IdentifierGenerationError, IdentifierSource};
pub use install::{
    ActivationFailure, ComponentInstallFailure, ComponentInstallOutcome, ComponentInstallReport,
    DownloadFailureReason, DownloadKeeping, InstallFailureReason, InstallObserver, InstallStep,
    ManagedComponentInstaller, ManagedInstallReport, NoInstallObserver, OptionalGroupOutcome,
    PieceProgress, PieceStage, StageFailure, install_managed_components, install_managed_plan,
    install_observed_managed_plan,
};
pub use job::{
    CancelOutcome, CancelRequest, CheckpointRead, CheckpointStoreError, ChunkCheckpoints,
    CommitAdmission, CommitGuard, CommitLedger, DemandOutcome, JobChange, JobCommit, JobKeyError,
    JobLiveness, JobOwner, JobProgressLog, JobRecord, JobReport, JobRequest, JobRunError, JobSpec,
    JobStore, JobStoreError, JobView, LIVE_JOB_RETRY_AFTER, MAX_JOB_OPERATION_IDS,
    MAX_RECORDED_FAILURES, MAX_SESSION_JOBS, NoCheckpoints, OperationLookup, PrepareError,
    PrepareOutcome, PrepareProgress, PrepareStreams, Publication, PublishedOpenRevision,
    PublishingStopped, RecognitionScope, Reconciled, RequestDigest, Resumability,
    RetranscriptionOutcome, RetranscriptionPorts, RetranscriptionRun, RetryTimer, RevisionStore,
    SessionHead, StreamEnd, StreamPhase, StreamProgress, StreamStop, cancel_job,
    commit_operation_id, job_id, job_status, lookup_operation, observed_state, part_operation_id,
    planned_streams, prepare_operation_key, prepare_request_digest, prepare_spec, recognition_key,
    reconcile, resumable_request, retranscribe_operation_key, retranscribe_request_digest,
    run_prepare, run_retranscription, seal_stopped, seal_stopped_now, seed_key, stop_operation_id,
    worker_step_operation_id,
};
pub use screen_text::{
    AnalysedPlanError, AnalysedWindowsPlan, DEFAULT_SCREEN_TEXT_FRAMES_PER_CALL, EngineLine,
    EngineReading, MAX_SCREEN_TEXT_FRAMES_PER_CALL, MAX_SHARED_LISTING_MICROS,
    ReadScreenTextRequest, ScreenTextBuildError, ScreenTextExtension, ScreenTextImage,
    ScreenTextReadError, ScreenTextReader, ScreenTextReuse, ScreenTextStop, continued_index,
    frames_with_room, merge_screen_text, pending_targets, plan_analysed_windows,
    quick_screen_text_line_id, read_screen_text_within, screen_text_index_id, screen_text_line_id,
    verify_screen_text_identities,
};
pub use screen_text_search::{
    ScreenTextPage, ScreenTextPageRequest, page_screen_text, screen_text_plan_coverage,
    screen_text_query_digest,
};
pub use search::{
    SearchPage, SearchPageRequest, SpeakerFilter, page_search, page_search_by_speaker,
    search_query_digest,
};
pub use session::{
    ForegroundSessionPort, NeverCancelled, OpenSession, OpenSessionError, OpenSessionOutcome,
    OpenSessionRequest, SessionSource, SourcePathFault, SpecialFileKind, StageCancellation,
    StagedSessionSource,
};
pub use since::{
    SincePage, page_since, since_digest, since_revision, since_token, since_watermark,
};

pub use managed_lifecycle::{
    ComponentInventory, MANAGED_COMPONENTS, ManagedInventory, ManagedLifecycleRefusal,
    ManagedRemovalTarget, ManagedSelection, ManagedStoreFault, ManagedStoreMaintenance,
    ManagedStoreReader, ManagedVersionFault, ManagedVersionRecord, ManagedVersionState,
    PreviousSelection, RETAINED_MANAGED_VERSIONS, RemovalReport, RepairFinding, RepairFindingKind,
    RepairFix, RepairPlan, RepairStatus, RollbackOutcome, SelectionFailure, SelectionRecord,
    SelectionStatus, StageSweep, VersionRemovalReport, VersionRemovalStatus, clean_up_versions,
    diagnose_managed_store, remove_managed, roll_back_component,
};

pub use local_asr_setup::{
    LocalAsrCheckFailure, LocalAsrCheckOutcome, LocalAsrModelStatus, LocalAsrNotRunReason,
    LocalAsrSetupStatus, LocalAsrVerificationSource,
};
pub use provisioning::{
    AcceptedManagedArtifact, AcceptedManagedCatalogue, CompatibilitySmoke, CompatibilitySmokeCheck,
    CompatibilitySmokeFailure, CompatibilitySmokeFailureReason, CompatibilitySmokeVerdict,
    CorePart, CorePartSet, ManagedPlanAvailability, ManagedPlanObservation, ManagedSetupAction,
    ManagedSetupPlan, ManagedUpdate, ObservedModel, OptionalCapability, OptionalComponent,
    OptionalComponentDisposition, OptionalComponentPlan, OptionalComponentSet, PlanAcceptanceError,
    PlannedSupply, ReviewedArchiveLimits, ReviewedArchiveLink, ReviewedArchiveSelection,
    ReviewedBanner, ReviewedCompatibilityPolicy, ReviewedManagedFile, ReviewedRuntimeCopy,
    SetupDependencyDisposition, SetupModelDisposition, SetupProfile, SetupSelectionState,
    SmokeStageOutcome, StageDisposal, StageRetentionReason, StagedManagedComponent,
    SupersededManagedVersion, SupersessionReason, UserSuppliedKind, UserSuppliedTool,
    plan_managed_setup, plan_managed_setup_including, plan_managed_setup_of_parts,
    smoke_before_activation,
};
pub use screen_change::{
    CROPPED_REGIONS_PER_CHANGE, ComparedChange, ComparedPage, CropStop, CropSummary,
    DEFAULT_SCREEN_CHANGE_PAGE, FrameRefusal as ScreenChangeFrameRefusal, MAX_CROPS_PER_CALL,
    MAX_SCREEN_CHANGE_PAGE, PageContinuation, RegionCrops, ScreenChangeCrops, ScreenChangeFrames,
    ScreenChangePage, ScreenChangePageRequest, ScreenChangeQueryError, ScreenChangeResume,
    ScreenChangeResumeReason, ScreenChangeStop, TakenFrame, compare_screen_changes,
    crop_screen_changes, dropped_changes, first_unanalysed, page_continuation, page_screen_changes,
    screen_change_id, screen_change_page_limit,
};
pub use speakers::{
    DiarizationRequest, DiarizationRunError, LabelSpeakersRequest, MAX_DIARIZATION_MICROS,
    MIN_DIARIZATION_MICROS, SpeakerDiarizer, SpeakerLabelError, diarization_range, label_speakers,
    name_speaker, speaker_record_id,
};
pub use speech_model::{
    MAX_REPORTED_MODEL_FILE_NAME_CHARS, ManagedSpeechModel, RegisteredSpeechModel,
    SpeechModelInUse, SpeechModelSource,
};
pub use storage::{
    AuthorizedSessionGenerationPublication, AuthorizedSessionStorageInitialization,
    InitializeSessionStorage, InitializeSessionStorageRequest, InitializedSessionStorage,
    PublishSessionGeneration, PublishSessionGenerationRequest, SessionStorageError, SessionStore,
    StorageCapabilities,
};
pub use transcript::{
    ImportedRevisionRequest, NoSourceProbe, ProbedSource, SourceProbe, SourceProbeError,
    SuppliedTranscript, SuppliedTranscriptError, TranscriptBuildError, TranscriptImportRequest,
    TranscriptPage, TranscriptPageRequest, TranscriptQueryError, build_imported_revision,
    page_transcript, transcript_query_digest, transcript_segment_id, whole_file_source_segment,
};
pub use verification::{
    CachedMediaToolVerification, LocalAsrVerification, LocalAsrVerificationFailure,
    LocalAsrVerifier, MediaToolCheck, MediaToolFailure, MediaToolFingerprint,
    MediaToolPreflightFailure, MediaToolPreflightOutcome, MediaToolVerification,
    MediaToolVerificationCache, MediaToolVerifier, ModelVerification, VerificationRecord,
    VerificationRecordSkip, preflight_local_asr, preflight_media_tools,
};
pub use visual::{
    CandidatePage, CandidatePageRequest, CandidateQueryError, ExtendVisualIndexRequest,
    MAX_WINDOWS_PER_EXTENSION, VisualExtensionStop, VisualIndexBuildError, VisualIndexExtension,
    VisualIndexScope, VisualSampler, VisualSamplingError, analysed_ranges, candidate_query_digest,
    candidate_query_digest_omitting, clip_to_source, extend_visual_index,
    extend_visual_index_within, indexes_any_of, merge_visual_extension, missing_windows,
    page_candidates, verify_visual_index_identities, visual_candidate_id, visual_coverage_gaps,
    visual_index_id,
};
pub use watch::{
    ClaimedOutputs, EarlierWatch, FinalisedOutputs, FrameRefusal, OpenedWatchSession, PrepareStop,
    PreparedRun, PreparedTranscript, PublishedPart, Repetition, SNAPSHOT_INTERVAL_SECONDS,
    ScreenChange, ScreenChangeEntry, ScreenChangeSummary, ScreenChanges, SessionFrame,
    SnapshotState, TermsPrompt, TranscriptEntry, TranscriptLine, UnfinishedWatch, WatchClaimLog,
    WatchDocuments, WatchError, WatchFile, WatchFrame, WatchKept, WatchOutcome, WatchOutputError,
    WatchOutputKind, WatchOutputs, WatchProgress, WatchProvenance, WatchSnapshot, WatchSteps,
    WrittenFrame, run_watch,
};

/// Port used to inspect one specialist runtime dependency.
pub trait DependencyProbe: Send + Sync {
    /// Inspects a dependency without modifying the local machine.
    fn probe(&self, dependency: RuntimeDependency)
    -> impl Future<Output = DependencyStatus> + Send;
}

/// Complete result of the read-only runtime diagnostic.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeDiagnosis {
    /// Aggregate executable-probe result, not full provider/model compatibility.
    pub readiness: RuntimeReadiness,
    /// Individual dependency results in stable display order.
    pub dependencies: Vec<DependencyStatus>,
}

/// One dependency's disposition when no managed artifact is qualified.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnqualifiedPlanAction {
    /// An executable responded, but compatibility is still unverified.
    ProbeOnly,
    /// The user must install a trusted executable outside managed setup, or
    /// register one they have by its absolute path.
    ManualSelection,
}

/// Read-only check-first result while the managed catalogue has no accepted builds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnqualifiedSetupPlan {
    /// Executable-probe aggregate only.
    pub readiness: RuntimeReadiness,
    /// Per-dependency status and permitted next action in stable order.
    pub dependencies: Vec<(DependencyStatus, UnqualifiedPlanAction)>,
}

impl UnqualifiedSetupPlan {
    /// Interprets a completed diagnosis without offering an unreviewed download.
    #[must_use]
    pub fn from_diagnosis(diagnosis: RuntimeDiagnosis) -> Self {
        Self {
            readiness: diagnosis.readiness,
            dependencies: diagnosis
                .dependencies
                .into_iter()
                .map(|status| {
                    let action = if status.state.is_available() {
                        UnqualifiedPlanAction::ProbeOnly
                    } else {
                        UnqualifiedPlanAction::ManualSelection
                    };
                    (status, action)
                })
                .collect(),
        }
    }
}

/// Read-only use case that diagnoses `VSift`'s local runtime.
pub struct DiagnoseRuntime<P> {
    probe: P,
}

impl<P> DiagnoseRuntime<P>
where
    P: DependencyProbe,
{
    /// Creates the use case with its dependency probe.
    pub const fn new(probe: P) -> Self {
        Self { probe }
    }

    /// Inspects all known dependencies and calculates aggregate readiness.
    pub async fn execute(&self) -> RuntimeDiagnosis {
        let mut dependencies = Vec::with_capacity(RuntimeDependency::ALL.len());

        for dependency in RuntimeDependency::ALL {
            dependencies.push(self.probe.probe(dependency).await);
        }

        let media_ready = dependencies
            .iter()
            .filter(|status| status.dependency.capability() == RuntimeCapability::MediaProcessing)
            .all(|status| status.state.is_available());

        let transcription_ready = dependencies.iter().any(|status| {
            status.dependency.capability() == RuntimeCapability::Transcription
                && status.state.is_available()
        });

        let readiness = match (media_ready, transcription_ready) {
            (false, _) => RuntimeReadiness::Blocked,
            (true, false) => RuntimeReadiness::Degraded,
            (true, true) => RuntimeReadiness::Ready,
        };

        RuntimeDiagnosis {
            readiness,
            dependencies,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future::ready;

    use super::{DependencyProbe, DiagnoseRuntime};
    use vsift_domain::{DependencyState, DependencyStatus, RuntimeDependency, RuntimeReadiness};

    struct FakeProbe {
        unavailable: Vec<RuntimeDependency>,
    }

    impl DependencyProbe for FakeProbe {
        fn probe(
            &self,
            dependency: RuntimeDependency,
        ) -> impl Future<Output = DependencyStatus> + Send {
            let state = if self.unavailable.contains(&dependency) {
                DependencyState::Missing
            } else {
                DependencyState::Available {
                    version: String::from("test version"),
                }
            };

            ready(DependencyStatus { dependency, state })
        }
    }

    #[tokio::test]
    async fn reports_blocked_when_media_processing_is_missing() {
        let use_case = DiagnoseRuntime::new(FakeProbe {
            unavailable: vec![RuntimeDependency::Ffmpeg],
        });

        let diagnosis = use_case.execute().await;

        assert_eq!(diagnosis.readiness, RuntimeReadiness::Blocked);
    }

    #[tokio::test]
    async fn reports_degraded_when_only_transcription_is_missing() {
        let use_case = DiagnoseRuntime::new(FakeProbe {
            unavailable: vec![RuntimeDependency::Whisper],
        });

        let diagnosis = use_case.execute().await;

        assert_eq!(diagnosis.readiness, RuntimeReadiness::Degraded);
    }

    #[tokio::test]
    async fn reports_ready_when_every_dependency_is_available() {
        let use_case = DiagnoseRuntime::new(FakeProbe {
            unavailable: Vec::new(),
        });

        let diagnosis = use_case.execute().await;

        assert_eq!(diagnosis.readiness, RuntimeReadiness::Ready);
    }
}

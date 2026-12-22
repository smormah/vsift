//! `vsift <video>`, explicitly `vsift watch <video>` (ADR 0037): one action
//! that turns a video into a readable transcript, subtitles and its screen
//! changes with their frames, written beside it or into a folder the caller
//! names.
//!
//! The orchestration is the application's [`run_watch`] use case; this module
//! is its facade, [`Engine::watch`], and supplies the use case's two ports:
//! [`WatchSteps`] over the engine's own operations (ingest, the `prepare` job
//! in the watched mode in this process, the transcript and candidate reads,
//! `frame get` and closing the session), and the infrastructure's
//! [`FolderWatchOutputs`] for the person's folder.
//!
//! The adapter tells the use case's [`WatchProgress`] about the `prepare`
//! job from the job's own progress: after each chunk of speech, and when the
//! visual stream has indexed the whole video. The job's observer only queues
//! the notice; the adapter hands it on between the job's steps, on the same
//! task, so nothing the use case does runs inside the job's call.

use std::{
    ffi::OsStr,
    fmt,
    path::{Path, PathBuf},
};

use vsift_application::{
    ClaimedOutputs, Clock, EarlierWatch, FrameRefusal, JobLiveness, JobStore as _,
    OpenedWatchSession, PrepareStop, PreparedRun, PreparedTranscript, PublishedPart, Repetition,
    ScreenChange, ScreenChanges, SessionFrame, TermsPrompt, TranscriptLine, UnfinishedWatch,
    WatchClaimLog as _, WatchError, WatchOutputError, WatchProgress, WatchProvenance, WatchSteps,
    run_watch,
};
use vsift_contract::render_hidden_characters;
use vsift_domain::{
    FailureCode, JobId, JobMode, LanguageChoice, MAX_VISUAL_INDEX_DURATION_MICROS, MediaTime,
    ProgressStage, PromptTerms, SearchCoverage, SessionId, SessionPhase, SourceId, TimeRange,
    TranscriptRevisionId, VisualCandidateId,
};
use vsift_infrastructure::{
    FolderWatchOutputs, ManagedArtifactStore, file_sha256, resolve_configured_path,
};

pub use vsift_application::{WatchFile, WatchFrame, WatchKept, WatchOutcome, WatchOutputKind};
pub use vsift_domain::{OutputNameError, WatchOutputNames};

use crate::{
    AdmissionWait, Cancellation, CandidateOmission, CandidatesRange, CandidatesRequest,
    DurabilityRequirement, FrameGetRequest, FrameTarget, IngestRequest, JobProgress,
    JobResumeRequest, JobStartRequest, ProgressObserver, RetranscribePublication, SessionListEntry,
    SourceRetention, TranscriptQuery,
    engine::{Engine, ManagedRootLocation},
    error::EngineError,
};

/// A page of transcript segments or screen changes `watch` reads at a time.
const READ_PAGE: u16 = 100;

/// A request to watch one video.
#[derive(Clone, Debug)]
pub struct WatchRequest {
    /// The video; a relative path is resolved against the process working
    /// directory.
    pub source: PathBuf,
    /// The folder to write into; `None` writes beside the video.
    pub output: Option<PathBuf>,
    /// The folder to keep the recording in for later search, as a retained
    /// bundle in a subfolder of its own (ADR 0037, amendment of 2026-10-30).
    pub keep: Option<PathBuf>,
    /// Stops the run at its next provider boundary. The files keep their
    /// last snapshot and the session is kept, so the same request continues
    /// the job ([`WatchFailure::Stopped`]).
    pub cancellation: Cancellation,
    /// Receives the `prepare` job's progress (ADR 0033).
    pub progress: ProgressObserver,
    /// The person's terms the transcription is prompted with (`--terms`, ADR
    /// 0040); `None` for none. The same request with other terms is another
    /// job.
    pub terms: Option<PromptTerms>,
}

/// Why `watch` could not write its outputs (ADR 0037 section 5).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WatchFailure {
    /// No output names can be derived from the video's file name.
    UnusableName(OutputNameError),
    /// A file or folder already exists at an output's name; nothing was
    /// replaced.
    OutputExists(WatchOutputKind),
    /// The folder refused the write.
    OutputRefused(WatchOutputKind),
    /// `--output` names a folder inside `VSift`'s own session or managed
    /// root, which `VSift` cleans automatically.
    OutputInsideVsift,
    /// `--output` names a folder whose parent does not exist, or something
    /// that is not a folder.
    OutputFolderUnusable,
    /// `--keep` names a folder whose parent does not exist, something that
    /// is not a folder, or a place a bundle cannot be.
    KeepFolderUnusable,
    /// `--keep` names a folder inside `VSift`'s own session or managed root.
    KeepInsideVsift,
    /// The video's name cannot name a bundle's folder.
    KeepNameNotAllowed,
    /// A frame copied out of the session does not have its recorded SHA-256.
    FrameMismatch,
    /// Another program held a file open for the final write's 30 s (known
    /// limit L-237); the file keeps its last snapshot and marker.
    OutputHeld(WatchOutputKind),
    /// Another `VSift` run is writing these outputs right now: the job that
    /// claimed them is owned by a live process. Nothing of that run was
    /// touched (ADR 0037, implementation note of 2026-11-10).
    RunInProgress,
    /// The caller stopped the run (Ctrl-C). The files keep their last
    /// snapshot and marker, and the session is kept: the same request
    /// continues the job (ADR 0037 section 8).
    Stopped {
        /// How far the transcript had been published, in microseconds.
        transcribed_to_us: u64,
        /// The video's length in microseconds, once a part had said it.
        duration_us: Option<u64>,
    },
}

impl WatchFailure {
    /// The stable public failure code: no new code (ADR 0037 section 9).
    #[must_use]
    pub const fn failure_code(self) -> vsift_domain::FailureCode {
        match self {
            Self::UnusableName(_)
            | Self::OutputExists(_)
            | Self::RunInProgress
            | Self::OutputInsideVsift
            | Self::OutputFolderUnusable
            | Self::KeepFolderUnusable
            | Self::KeepInsideVsift
            | Self::KeepNameNotAllowed => vsift_domain::FailureCode::InvalidArgument,
            Self::OutputRefused(_) | Self::OutputHeld(_) => vsift_domain::FailureCode::StorageIo,
            Self::FrameMismatch => vsift_domain::FailureCode::IntegrityFailure,
            Self::Stopped { .. } => vsift_domain::FailureCode::Cancelled,
        }
    }
}

impl fmt::Display for WatchFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnusableName(error) => write!(formatter, "{error}"),
            Self::OutputExists(_) => formatter.write_str("an output already exists"),
            Self::OutputRefused(_) => formatter.write_str("the folder refused an output"),
            Self::OutputInsideVsift => {
                formatter.write_str("the output folder is inside VSift's own folders")
            }
            Self::OutputFolderUnusable => formatter.write_str("the output folder cannot be used"),
            Self::KeepFolderUnusable => formatter.write_str("the keep folder cannot be used"),
            Self::KeepInsideVsift => {
                formatter.write_str("the keep folder is inside VSift's own folders")
            }
            Self::KeepNameNotAllowed => {
                formatter.write_str("the video's name cannot name a bundle's folder")
            }
            Self::FrameMismatch => formatter.write_str("a copied frame does not match its digest"),
            Self::OutputHeld(_) => formatter.write_str("another program held an output open"),
            Self::RunInProgress => {
                formatter.write_str("another VSift run is writing these files right now")
            }
            Self::Stopped { .. } => {
                formatter.write_str("the run was stopped; run it again to continue")
            }
        }
    }
}

impl std::error::Error for WatchFailure {}

impl From<WatchOutputError> for WatchFailure {
    fn from(error: WatchOutputError) -> Self {
        match error {
            WatchOutputError::Exists(kind) => Self::OutputExists(kind),
            WatchOutputError::Refused(kind, _) => Self::OutputRefused(kind),
            WatchOutputError::FrameMismatch => Self::FrameMismatch,
            WatchOutputError::Held(kind) => Self::OutputHeld(kind),
            WatchOutputError::FolderUnusable => Self::OutputFolderUnusable,
            WatchOutputError::InsideVsift => Self::OutputInsideVsift,
            WatchOutputError::KeepFolderUnusable => Self::KeepFolderUnusable,
            WatchOutputError::KeepInsideVsift => Self::KeepInsideVsift,
            WatchOutputError::KeepNameNotAllowed => Self::KeepNameNotAllowed,
        }
    }
}

/// A `watch` run that failed after its job sealed, with `--keep`: what failed,
/// and what became of the bundle.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatchFailedAfterKeep {
    /// What failed.
    pub error: EngineError,
    /// What became of the bundle.
    pub kept: WatchKept,
    /// The session the run used.
    pub session: SessionId,
    /// Whether it was closed; never when the bundle was not written.
    pub session_closed: bool,
}

impl From<WatchError<Self>> for EngineError {
    fn from(error: WatchError<Self>) -> Self {
        match error {
            WatchError::Step(error) => error,
            WatchError::UnusableName(error) => Self::Watch(WatchFailure::UnusableName(error)),
            WatchError::Output(error) => Self::Watch(error.into()),
            WatchError::RunInProgress => Self::Watch(WatchFailure::RunInProgress),
            WatchError::Stopped {
                transcribed_to,
                duration,
            } => Self::Watch(WatchFailure::Stopped {
                transcribed_to_us: transcribed_to.as_micros(),
                duration_us: duration.map(MediaTime::as_micros),
            }),
            WatchError::FailedAfterKeep {
                error,
                kept,
                session,
                session_closed,
            } => Self::WatchFailedAfterKeep(Box::new(WatchFailedAfterKeep {
                error: (*error).into(),
                kept,
                session,
                session_closed,
            })),
        }
    }
}

impl Engine {
    /// Watches one video (ADR 0037): writes `<stem>.txt`, `<stem>.srt` and
    /// `<stem>-vsift/` beside it or into `request.output`, through the
    /// application's [`run_watch`].
    ///
    /// Nothing is copied or written before every output name is claimed, and
    /// nothing that exists is ever replaced, except the files of an
    /// interrupted run of the same video, which its job's record names and
    /// this run continues. A failure after the claim releases it (removing
    /// only what this run created and never a written file) and closes the
    /// session; a cancellation keeps both. With `request.keep`, a session
    /// whose job has sealed closes only once its bundle is committed.
    ///
    /// # Errors
    ///
    /// [`EngineError::Watch`] for the outputs and for a run the caller
    /// stopped ([`WatchFailure::Stopped`]),
    /// [`EngineError::WatchFailedAfterKeep`] for a failure after the job
    /// sealed with `request.keep`, `MISSING_CAPABILITY` errors
    /// when video tools or speech recognition are not set up, and every error
    /// of ingest, the `prepare` job, the reads and `frame get`.
    pub async fn watch(&self, request: WatchRequest) -> Result<WatchOutcome, EngineError> {
        let video = absolute(&request.source)?;
        let output = request.output.as_deref().map(absolute).transpose()?;
        let keep = request.keep.as_deref().map(absolute).transpose()?;
        let steps = EngineWatchSteps {
            engine: self,
            cancellation: &request.cancellation,
            progress: &request.progress,
            terms: request.terms.as_ref(),
        };
        let mut outputs = FolderWatchOutputs::new(self.vsift_roots());
        Box::pin(run_watch(
            &steps,
            &mut outputs,
            &video,
            output.as_deref(),
            keep.as_deref(),
        ))
        .await
        .map_err(EngineError::from)
    }

    /// The session and managed roots as configured, resolved as the
    /// filesystem would name them ([`resolve_configured_path`]): a root that
    /// does not exist yet is still one, so `--output` can never become it
    /// (ADR 0037 section 5).
    fn vsift_roots(&self) -> Vec<PathBuf> {
        let managed = match &self.config().managed_root {
            ManagedRootLocation::PlatformDefault => ManagedArtifactStore::default_location()
                .ok()
                .map(|store| store.root_path().to_path_buf()),
            ManagedRootLocation::Explicit(path) => Some(path.clone()),
        };
        [self.session_root_path().ok(), managed]
            .into_iter()
            .flatten()
            .filter_map(|root| resolve_configured_path(&root).ok())
            .collect()
    }

    /// Opens the session of the video, as `ingest` does.
    async fn watch_ingest(
        &self,
        source: &Path,
        cancellation: &Cancellation,
    ) -> Result<vsift_application::OpenSessionOutcome, EngineError> {
        Ok(self
            .ingest(IngestRequest {
                source: source.to_path_buf(),
                transcript: None,
                cancellation: cancellation.clone(),
                durability: DurabilityRequirement::Ephemeral,
            })
            .await?
            .session)
    }

    /// Video tools and speech recognition must be configured. Resolving them
    /// runs no tool (design note C9): a broken tool is found by the run.
    fn watch_preflight(&self) -> Result<(), EngineError> {
        drop(self.media_tools()?);
        if self.host_asr().is_some() {
            return Ok(());
        }
        let store = self.user_configuration()?;
        let mut managed = self.managed_lookup();
        drop(crate::asr::resolve_recognizer(
            &mut managed,
            store.read()?.whisper,
        )?);
        if store.read_model()?.is_none() && managed.model().is_none() {
            return Err(EngineError::ModelNotSelected);
        }
        Ok(())
    }

    /// Starts the session's `prepare` job in the watched mode (ADR 0037
    /// section 3, step 4), prompted with `terms` when given (ADR 0040).
    fn watch_start(
        &self,
        session: &SessionId,
        terms: Option<&PromptTerms>,
    ) -> Result<JobId, EngineError> {
        let plan = self.job_start(&JobStartRequest {
            session: session.clone(),
            mode: Some(JobMode::Watched),
            first: None,
            terms: terms.cloned(),
            language: LanguageChoice::Unsaid,
        })?;
        Ok(plan.job_id().clone())
    }

    /// Keeps the names the run claimed in the job's own record.
    fn watch_record_claim(
        &self,
        session: &SessionId,
        job: &JobId,
        claimed: &ClaimedOutputs,
    ) -> Result<(), EngineError> {
        let (store, _) = self.existing_store()?;
        let store = store.ok_or(EngineError::SessionRoot(
            crate::error::SessionRootError::Missing,
        ))?;
        Ok(store.record_watch_claim(session, job, claimed)?)
    }

    /// Runs the `prepare` job in this process to its end; a new job's first
    /// run and an interrupted job's continuation alike (`job resume` reuses
    /// every finished chunk).
    async fn watch_run(
        &self,
        job_id: JobId,
        cancellation: &Cancellation,
        progress: &ProgressObserver,
    ) -> Result<PreparedRun, EngineError> {
        let resumed = self
            .job_resume(JobResumeRequest {
                job: job_id.clone(),
                cancellation: cancellation.clone(),
                progress: progress.clone(),
                admission: AdmissionWait::Immediate,
                publication: RetranscribePublication::AsItGoes {
                    interval: crate::PUBLICATION_INTERVAL,
                },
            })
            .await;
        let transcript = match resumed {
            Ok(report) => {
                let revision = report.outcome().revision();
                Some(PreparedTranscript {
                    revision: revision.id().clone(),
                    range: revision.source_segment().range(),
                    untranscribed: SearchCoverage::of(revision, None).untranscribed().to_vec(),
                })
            }
            Err(EngineError::NoAudioStream) => None,
            Err(error) => return Err(error),
        };
        Ok(PreparedRun { job_id, transcript })
    }

    /// What the session's open revision has published: all of it, or what
    /// it published after `since` (a `--since` read). `None` before its first
    /// part.
    fn watch_published(
        &self,
        session: &SessionId,
        since: Option<&str>,
    ) -> Result<Option<PublishedPart>, EngineError> {
        let (revision, range) = if since.is_some() {
            // A `--since` read follows the token's revision, clipped to the
            // source.
            (None, (0, u64::MAX))
        } else {
            let (store, now) = self.existing_store()?;
            let Some(store) = store else {
                return Ok(None);
            };
            let Some((revision, _)) = store.read_transcript(session, now)? else {
                return Ok(None);
            };
            let range = revision.source_segment().range();
            (
                Some(revision.id().clone()),
                (range.start().as_micros(), range.end().as_micros()),
            )
        };
        let mut lines = Vec::new();
        let mut cursor = None;
        loop {
            let page = self.transcript(TranscriptQuery {
                session: session.clone(),
                revision: revision.clone(),
                from_micros: range.0,
                to_micros: range.1,
                limit: Some(READ_PAGE),
                cursor: cursor.take(),
                since: since.map(str::to_owned),
            })?;
            lines.extend(page.segments().iter().map(|segment| TranscriptLine {
                start: segment.range().start(),
                end: segment.range().end(),
                text: render_hidden_characters(segment.text().text()),
                repetition: Repetition::of(page.coverage(), segment),
                terms_prompt: TermsPrompt::of(page.coverage(), segment),
                language: page.coverage().language_doubt(segment),
            }));
            if let Some(next) = page.next_cursor() {
                cursor = Some(next.to_owned());
                continue;
            }
            let read = page.revision();
            let duration = read.source_segment().range().end();
            return Ok(Some(PublishedPart {
                revision: read.id().clone(),
                lines,
                published_until: read.published_until().unwrap_or(duration),
                duration,
                since: page.growth().since().map(|(token, _, _)| token.to_owned()),
            }));
        }
    }

    /// The earlier run whose unfinished `prepare` job claimed exactly
    /// `claimed`, by the job's own record in an open session (ADR 0037
    /// section 8).
    ///
    /// A job a live process owns answers [`EarlierWatch::Live`] as soon as it
    /// is found, whatever else matches and without hashing the video: those
    /// files are being written right now, so nothing may take them over (ADR
    /// 0037, implementation note of 2026-11-10). Only a job no process owns is
    /// [`EarlierWatch::Interrupted`], and only once every session has been
    /// looked at, so a live run is never missed behind an interrupted one
    /// that claimed the same names. The records are compared first, so the
    /// video is hashed only when an unowned one matches.
    fn watch_unfinished(
        &self,
        video: &Path,
        claimed: &ClaimedOutputs,
    ) -> Result<Option<EarlierWatch>, EngineError> {
        let (store, now) = self.existing_store()?;
        let Some(store) = store else {
            return Ok(None);
        };
        let mut video_source = None;
        let mut interrupted = None;
        let mut cursor = None;
        loop {
            let page = self.list_sessions(cursor)?;
            for entry in page.entries() {
                let SessionListEntry::Indexed(snapshot) = entry else {
                    continue;
                };
                if snapshot.phase() != SessionPhase::Open || snapshot.lifetime().expired(now) {
                    continue;
                }
                let session = snapshot.session_id();
                let Ok(claims) = store.watch_claims(session) else {
                    continue;
                };
                for (job, recorded) in claims {
                    if recorded != *claimed {
                        continue;
                    }
                    let Some(view) = store
                        .job(session, &job)
                        .ok()
                        .flatten()
                        .filter(|view| !view.record.state.is_terminal())
                    else {
                        continue;
                    };
                    if view.liveness == JobLiveness::Owned {
                        return Ok(Some(EarlierWatch::Live));
                    }
                    if interrupted.is_some() {
                        continue;
                    }
                    if video_source.is_none() {
                        let digest = file_sha256(video)
                            .map_err(|_| EngineError::Watch(WatchFailure::OutputFolderUnusable))?;
                        video_source = SourceId::from_sha256(&digest).ok();
                    }
                    if video_source.as_ref() == Some(snapshot.source_id()) {
                        interrupted = Some(UnfinishedWatch {
                            session: OpenedWatchSession {
                                session_id: session.clone(),
                                source_id: snapshot.source_id().clone(),
                            },
                            job,
                        });
                    }
                }
            }
            match page.next_cursor() {
                Some(next) => cursor = Some(next),
                None => return Ok(interrupted.map(EarlierWatch::Interrupted)),
            }
        }
    }

    /// Every segment of `revision` within `range`, its text in display form.
    fn watch_transcript(
        &self,
        session: &SessionId,
        revision: &TranscriptRevisionId,
        range: TimeRange,
    ) -> Result<Vec<TranscriptLine>, EngineError> {
        let mut lines = Vec::new();
        let mut cursor = None;
        loop {
            let page = self.transcript(TranscriptQuery {
                session: session.clone(),
                revision: Some(revision.clone()),
                from_micros: range.start().as_micros(),
                to_micros: range.end().as_micros(),
                limit: Some(READ_PAGE),
                cursor: cursor.take(),
                since: None,
            })?;
            lines.extend(page.segments().iter().map(|segment| TranscriptLine {
                start: segment.range().start(),
                end: segment.range().end(),
                text: render_hidden_characters(segment.text().text()),
                repetition: Repetition::of(page.coverage(), segment),
                terms_prompt: TermsPrompt::of(page.coverage(), segment),
                language: page.coverage().language_doubt(segment),
            }));
            match page.next_cursor() {
                Some(next) => cursor = Some(next.to_owned()),
                None => break,
            }
        }
        Ok(lines)
    }

    /// Every screen change of the analysed video, with the index revision and
    /// the end of the range it covers; nothing when the video has no picture.
    async fn watch_changes(
        &self,
        session: &SessionId,
        cancellation: &Cancellation,
    ) -> Result<Option<ScreenChanges>, EngineError> {
        let mut changes = Vec::new();
        let mut index;
        let mut cursor = None;
        loop {
            let page = match self
                .candidates(CandidatesRequest {
                    session: session.clone(),
                    range: CandidatesRange {
                        from_micros: 0,
                        to_micros: MAX_VISUAL_INDEX_DURATION_MICROS,
                    },
                    limit: Some(READ_PAGE),
                    cursor: cursor.take(),
                    omission: CandidateOmission::Nothing,
                    cancellation: cancellation.clone(),
                })
                .await
            {
                Ok(page) => page,
                Err(EngineError::VisualToolUnavailable(_) | EngineError::NoVideoStream) => {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            };
            index = Some((page.index().id().clone(), page.range().end()));
            changes.extend(page.candidates().iter().map(|candidate| ScreenChange {
                id: candidate.id().clone(),
                time: candidate.representative(),
                reason: candidate.reason(),
            }));
            match page.next_cursor() {
                Some(next) => cursor = Some(next.to_owned()),
                None => break,
            }
        }
        Ok(index.map(|(index, covered_to)| ScreenChanges {
            index,
            covered_to,
            changes,
        }))
    }

    /// One change's frame, stored in the session by `frame get`. A session
    /// whose evidence is full answers [`FrameRefusal::NoRoom`], which ends
    /// the frames, not the run (known limit L-234); contention answers
    /// [`FrameRefusal::Busy`] ([`frame_refusal`]).
    async fn watch_frame(
        &self,
        session: &SessionId,
        change: &VisualCandidateId,
        cancellation: &Cancellation,
    ) -> Result<SessionFrame, FrameRefusal<EngineError>> {
        let results = self
            .frame_get(FrameGetRequest {
                session: session.clone(),
                target: FrameTarget::Candidate(change.clone()),
                cancellation: cancellation.clone(),
            })
            .await
            .map_err(frame_refusal)?;
        let file = results
            .files()
            .first()
            .ok_or(FrameRefusal::Failed(EngineError::Watch(
                WatchFailure::FrameMismatch,
            )))?;
        Ok(SessionFrame {
            evidence_id: file.evidence_id().clone(),
            path: file.path().to_path_buf(),
            sha256: file.sha256().as_str().to_owned(),
        })
    }

    /// What every output names about the run that made it.
    fn watch_provenance(
        &self,
        file_name: &OsStr,
        source_id: &SourceId,
        session: &SessionId,
        terms: Option<&PromptTerms>,
    ) -> Result<WatchProvenance, EngineError> {
        Ok(WatchProvenance {
            video_name: render_hidden_characters(&file_name.to_string_lossy()),
            made_by: format!("VSift {}", env!("CARGO_PKG_VERSION")),
            made_at: self.watch_made_at()?,
            video_sha256: source_id
                .as_str()
                .trim_start_matches("src_sha256_")
                .to_owned(),
            session_id: session.as_str().to_owned(),
            prompt_term_count: terms.map_or(0, PromptTerms::len),
        })
    }

    /// When the run finished, in UTC to the minute: `2026-11-20 14:05 UTC`.
    fn watch_made_at(&self) -> Result<String, EngineError> {
        let seconds = self
            .clock()
            .now_unix_seconds()
            .map_err(EngineError::Clock)?;
        let rfc3339 = vsift_contract::utc_seconds_rfc3339(seconds).unwrap_or_default();
        Ok(match (rfc3339.get(..10), rfc3339.get(11..16)) {
            (Some(date), Some(time)) => format!("{date} {time} UTC"),
            _ => "at a time after 9999".to_owned(),
        })
    }
}

/// The engine's operations as the `watch` use case composes them, for one
/// run: they carry its cancellation, progress observer and the person's
/// terms (ADR 0040).
struct EngineWatchSteps<'a> {
    engine: &'a Engine,
    cancellation: &'a Cancellation,
    progress: &'a ProgressObserver,
    terms: Option<&'a PromptTerms>,
}

impl WatchSteps for EngineWatchSteps<'_> {
    type Error = EngineError;

    async fn check_source(&self, video: &Path) -> Result<(), EngineError> {
        if std::fs::symlink_metadata(video).is_ok_and(|metadata| metadata.is_file()) {
            return Ok(());
        }
        // Nothing there, a folder or a link: `ingest`'s own refusal names the
        // mistake before anything else is checked or claimed (ADR 0037
        // section 2, the planner's condition C).
        let opened = self.engine.watch_ingest(video, self.cancellation).await?;
        drop(self.engine.close_session(&opened.session_id));
        Ok(())
    }

    fn check_capabilities(&self) -> Result<(), EngineError> {
        self.engine.watch_preflight()
    }

    async fn open_session(&self, video: &Path) -> Result<OpenedWatchSession, EngineError> {
        let opened = self.engine.watch_ingest(video, self.cancellation).await?;
        Ok(OpenedWatchSession {
            session_id: opened.session_id,
            source_id: opened.source_id,
        })
    }

    fn start_job(&self, session: &SessionId) -> Result<JobId, EngineError> {
        self.engine.watch_start(session, self.terms)
    }

    fn record_claim(
        &self,
        session: &SessionId,
        job: &JobId,
        claimed: &ClaimedOutputs,
    ) -> Result<(), EngineError> {
        self.engine.watch_record_claim(session, job, claimed)
    }

    async fn prepare(
        &self,
        _session: &SessionId,
        job: &JobId,
        progress: &dyn WatchProgress,
    ) -> Result<PreparedRun, PrepareStop<EngineError>> {
        // The job's observer must outlive the call, so it only queues the
        // notice; this task hands each on between the job's steps.
        let (notices, mut received) = tokio::sync::mpsc::unbounded_channel();
        let observer = self.progress.also(move |update: &JobProgress| {
            let notice = match update.update.stage {
                ProgressStage::RecognisingSpeech => Some(Notice::Published),
                ProgressStage::AnalysingVideo
                    if update.update.total == Some(update.update.completed) =>
                {
                    Some(Notice::Indexed)
                }
                _ => None,
            };
            if let Some(notice) = notice {
                // The receiver lives as long as the job: a send never fails
                // while it runs, and a notice after it ended has no reader.
                let _unread = notices.send(notice);
            }
        });
        let run = self
            .engine
            .watch_run(job.clone(), self.cancellation, &observer);
        let mut run = Box::pin(run);
        let ran = loop {
            tokio::select! {
                ran = &mut run => break ran,
                Some(notice) = received.recv() => notice.tell(progress),
            }
        };
        while let Ok(notice) = received.try_recv() {
            notice.tell(progress);
        }
        ran.map_err(|error| prepare_stop(error, job, self.cancellation.is_cancelled()))
    }

    fn published(
        &self,
        session: &SessionId,
        since: Option<&str>,
    ) -> Result<Option<PublishedPart>, EngineError> {
        self.engine.watch_published(session, since)
    }

    fn find_unfinished(
        &self,
        video: &Path,
        claimed: &ClaimedOutputs,
    ) -> impl Future<Output = Result<Option<EarlierWatch>, EngineError>> + Send {
        std::future::ready(self.engine.watch_unfinished(video, claimed))
    }

    fn clock(&self) -> &dyn Clock {
        self.engine.clock()
    }

    fn transcript_lines(
        &self,
        session: &SessionId,
        revision: &TranscriptRevisionId,
        range: TimeRange,
    ) -> Result<Vec<TranscriptLine>, EngineError> {
        self.engine.watch_transcript(session, revision, range)
    }

    async fn screen_changes(
        &self,
        session: &SessionId,
    ) -> Result<Option<ScreenChanges>, EngineError> {
        self.engine.watch_changes(session, self.cancellation).await
    }

    fn evidence_slots_left(&self, session: &SessionId) -> Result<usize, EngineError> {
        self.engine.evidence_slots_if_reused(session)
    }

    async fn take_frame(
        &self,
        session: &SessionId,
        change: &VisualCandidateId,
    ) -> Result<SessionFrame, FrameRefusal<EngineError>> {
        self.engine
            .watch_frame(session, change, self.cancellation)
            .await
    }

    fn provenance(
        &self,
        video_name: &OsStr,
        source: &SourceId,
        session: &SessionId,
    ) -> Result<WatchProvenance, EngineError> {
        self.engine
            .watch_provenance(video_name, source, session, self.terms)
    }

    fn keep_session(&self, session: &SessionId, bundle: &Path) -> Result<(), FailureCode> {
        self.engine
            .retain_session(session, bundle, SourceRetention::EvidenceOnly)
            .map(drop)
            .map_err(|error| error.failure_code())
    }

    fn close_session(&self, session: &SessionId) -> bool {
        self.engine.close_session(session).is_ok()
    }
}

/// How the run of `job` stopped short of its end, for the use case.
///
/// `job_resume` refuses a job another process owns with
/// [`EngineError::JobBusy`] naming that job, both when it looks
/// (`resumable_request`) and when it takes the job (`run_prepare`): nothing of
/// the job ran here, so it is [`PrepareStop::OwnedElsewhere`]. A busy answer
/// about any other job (one of the job's streams) is a failure of this run.
/// Only a cancellation the caller asked for is an interruption.
fn prepare_stop(error: EngineError, job: &JobId, cancelled: bool) -> PrepareStop<EngineError> {
    match &error {
        EngineError::JobBusy { job: busy } if busy == job => PrepareStop::OwnedElsewhere(error),
        _ if cancelled && error.failure_code() == FailureCode::Cancelled => {
            PrepareStop::Interrupted
        }
        _ => PrepareStop::Failed(error),
    }
}

/// What the `prepare` job's progress tells the use case.
#[derive(Clone, Copy, Debug)]
enum Notice {
    /// A chunk of speech finished.
    Published,
    /// The visual stream indexed the whole video.
    Indexed,
}

impl Notice {
    fn tell(self, progress: &dyn WatchProgress) {
        match self {
            Self::Published => progress.published(),
            Self::Indexed => progress.visual_indexed(),
        }
    }
}

/// `path` made absolute against the working directory, without resolving
/// links (the source's own checks refuse a link).
fn absolute(path: &Path) -> Result<PathBuf, EngineError> {
    std::path::absolute(path).map_err(|_| EngineError::WorkingDirectoryUnavailable)
}

/// What a refused `frame get` means for the run: no evidence room ends the
/// frames; contention, and only contention (other work held the root's
/// capacity, or the session past a commit's wait, which the engine names as
/// the transcription that runs when one does), skips the frame (Fable review
/// C-2); every other failure ends the run, as before.
fn frame_refusal(error: EngineError) -> FrameRefusal<EngineError> {
    match error {
        EngineError::EvidenceBudgetExhausted => FrameRefusal::NoRoom,
        error
            if matches!(error, EngineError::TranscriptionRunning { .. })
                || error.is_media_contention() =>
        {
            FrameRefusal::Busy
        }
        error => FrameRefusal::Failed(error),
    }
}

#[cfg(test)]
mod tests {
    use vsift_application::{FrameRefusal, PrepareStop, SessionStorageError};
    use vsift_domain::{JobId, SessionId};

    use super::{frame_refusal, prepare_stop};
    use crate::error::EngineError;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Fable review C-2: contention skips the frame, a full session ends the
    /// frames, and any other failure still fails the run.
    #[test]
    fn only_contention_skips_a_frame() -> TestResult {
        let session = SessionId::parse("ses_0123456789abcdef")?;
        let job = JobId::parse("job_0123456789abcdef")?;
        assert!(matches!(
            frame_refusal(EngineError::Storage(SessionStorageError::Busy)),
            FrameRefusal::Busy
        ));
        assert!(matches!(
            frame_refusal(EngineError::TranscriptionRunning { session, job }),
            FrameRefusal::Busy
        ));
        assert!(matches!(
            frame_refusal(EngineError::EvidenceBudgetExhausted),
            FrameRefusal::NoRoom
        ));
        for failure in [
            EngineError::Storage(SessionStorageError::Io),
            EngineError::Storage(SessionStorageError::StateConflict),
            EngineError::EvidenceAssembly,
        ] {
            assert!(
                matches!(frame_refusal(failure), FrameRefusal::Failed(_)),
                "a failure that is not contention ends the run"
            );
        }
        Ok(())
    }

    /// C-1 of the 0.3.0 review, the race: `job_resume` answers busy for the
    /// job itself when another process owns it (when it looks and when it
    /// takes it). That is never a failure of this run, which would write a
    /// failed marker over the other run's files and close its session.
    #[test]
    fn the_job_owned_elsewhere_is_told_apart_from_a_failure() -> TestResult {
        let job = JobId::parse("job_0123456789abcdef")?;
        let stream = JobId::parse("job_fedcba9876543210")?;
        let owned = prepare_stop(EngineError::JobBusy { job: job.clone() }, &job, false);
        assert!(
            matches!(
                owned,
                PrepareStop::OwnedElsewhere(EngineError::JobBusy { .. })
            ),
            "{owned:?}"
        );
        let stream_busy = prepare_stop(EngineError::JobBusy { job: stream }, &job, false);
        assert!(
            matches!(
                stream_busy,
                PrepareStop::Failed(EngineError::JobBusy { .. })
            ),
            "busy about another job is this run's failure: {stream_busy:?}"
        );
        let stopped = prepare_stop(EngineError::JobCancelled { job: job.clone() }, &job, true);
        assert!(matches!(stopped, PrepareStop::Interrupted), "{stopped:?}");
        let cancelled = prepare_stop(EngineError::JobCancelled { job: job.clone() }, &job, false);
        assert!(
            matches!(cancelled, PrepareStop::Failed(_)),
            "a cancellation the caller did not ask for fails the run: {cancelled:?}"
        );
        Ok(())
    }
}

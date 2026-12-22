//! `job start`: the `prepare` job (ADR 0033 sections 5 and 6).
//!
//! A `prepare` job is the preparation of one session, run step by step, in
//! the foreground (quick) or by a runner in the background (watched). Its
//! streams run in the order of [`PrepareStream::ALL`]: the window the caller
//! named first, when one was (`--first`, D5), then the transcript, then the
//! visual-candidate index (D6, amended 2026-12-14: the transcript first, so a
//! watched run is readable early). The transcripts are ordinary retranscribe
//! jobs, so their checkpoints, resume and commit do not change; the visual
//! index is published in batches of windows, each an index revision, and a
//! resume analyses only the windows still missing. The `prepare` job holds no
//! checkpoints and commits nothing itself: it records the commit of its
//! transcript, so the manifest chain stays the only authority on what was
//! published and a `prepare` job whose runner died while committing is
//! reconciled like any other ([`super::reconcile`]).
//!
//! **Resume.** A transcript stream that an earlier run of the job sealed is
//! not run again: its job is named by the progress record, and adopted only
//! when the job store says it succeeded and its commit is in the manifest
//! chain. Running it again would start new work, because a retranscription's
//! identity derives from the revision it builds on, and the sealed revision
//! is now the newest. A missing or damaged progress record runs the stream
//! again; it costs time, never a wrong answer.
//!
//! **Identity.** A `prepare` job derives from the session, the mode, the first
//! window and the sealed revision it starts from. `job start` asked again
//! while the job runs finds the same job; once its transcript is sealed, the
//! base has changed and a new request is new work.
//!
//! **Progress.** The runner records where each stream is, at most once a
//! second, in a small record of the job ([`JobProgressLog`]); `job status`
//! reads it. It is advisory, like every progress report: the job record and
//! the manifest chain decide what happened.

use std::future::Future;

use vsift_domain::{
    AttemptFailure, JobId, JobMode, JobState, LanguageChoice, OperationKey, PrepareStream,
    ProgressUpdate, PromptTerms, RecognitionKey, SessionId, TimeRange, TranscriptRevisionId,
};

use super::{
    CommitLedger, JobChange, JobCommit, JobKeyError, JobOwner, JobRequest, JobSpec, JobStore,
    JobStoreError, RequestDigest, digest_lines, digest_lines_and, job_id, reconcile,
};
use crate::{Clock, SessionStorageError, transcript::person_lines};

/// Command name bound into a `prepare` job's request digest.
const PREPARE_COMMAND: &str = "job.start";

/// The request digest of `job start` (`vsift.prepare-request.v1`): the
/// session, the mode and the first window, and the person's terms (ADR 0040)
/// and the language they gave (story Q23) only when given, so every request
/// without them keeps its digest.
///
/// # Errors
///
/// [`JobKeyError::NotCanonical`] only through an internal fault.
pub fn prepare_request_digest(
    session_id: &SessionId,
    mode: JobMode,
    first: Option<TimeRange>,
    terms: Option<&PromptTerms>,
    language: LanguageChoice,
) -> Result<RequestDigest, JobKeyError> {
    let first = first.map_or_else(
        || "first=none".to_owned(),
        |first| {
            format!(
                "first={}-{}",
                first.start().as_micros(),
                first.end().as_micros()
            )
        },
    );
    digest_lines_and(
        "vsift.prepare-request.v1",
        &[
            session_id.as_str(),
            PREPARE_COMMAND,
            &format!("mode={}", mode.identifier()),
            &first,
        ],
        &person_lines(terms, language.code()),
    )
    .map(RequestDigest)
}

/// The operation key of a `prepare` job (`vsift.prepare-op.v1`): its request
/// and the sealed revision it starts from.
///
/// # Errors
///
/// [`JobKeyError::NotCanonical`] only through an internal fault.
pub fn prepare_operation_key(
    request: &RequestDigest,
    base: Option<&TranscriptRevisionId>,
) -> Result<OperationKey, JobKeyError> {
    let digest = digest_lines(
        "vsift.prepare-op.v1",
        &[
            request.as_str(),
            base.map_or("none", TranscriptRevisionId::as_str),
        ],
    )?;
    OperationKey::from_sha256(digest.as_str()).map_err(|_| JobKeyError::NotCanonical)
}

/// Everything that identifies the `prepare` job of `session_id` in `mode`,
/// transcribing `first` first when it is given, starting from the sealed
/// revision `base`, its transcription prompted with `terms` and in `language`
/// when they are given.
///
/// The record's recognition key derives from the operation key
/// (`vsift.prepare-recognition.v1`): a `prepare` job recognises nothing
/// itself and holds no checkpoints, so the key only has to be its own.
///
/// # Errors
///
/// [`JobKeyError::NotCanonical`] only through an internal fault.
pub fn prepare_spec(
    session_id: &SessionId,
    mode: JobMode,
    first: Option<TimeRange>,
    base: Option<&TranscriptRevisionId>,
    terms: Option<&PromptTerms>,
    language: LanguageChoice,
) -> Result<JobSpec, JobKeyError> {
    let request_digest = prepare_request_digest(session_id, mode, first, terms, language)?;
    let operation_key = prepare_operation_key(&request_digest, base)?;
    let recognition_key = RecognitionKey::new(digest_lines(
        "vsift.prepare-recognition.v1",
        &[operation_key.as_str()],
    )?);
    Ok(JobSpec {
        session_id: session_id.clone(),
        job_id: job_id(session_id, &operation_key)?,
        request_digest,
        operation_key,
        recognition_key,
        request: JobRequest::Prepare {
            mode,
            first,
            terms: terms.cloned(),
            language,
        },
        planned_chunks: None,
    })
}

/// Where a stream of a `prepare` job is, as its runner recorded it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamPhase {
    /// The runner is working on it (or was, when it stopped).
    Running,
    /// It ended with what it had to do done.
    Done,
    /// It had nothing to do: the source has no video to analyse.
    Skipped,
}

impl StreamPhase {
    /// Every phase.
    pub const ALL: [Self; 3] = [Self::Running, Self::Done, Self::Skipped];

    /// Stable lowercase identifier used in stored records.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Done => "done",
            Self::Skipped => "skipped",
        }
    }

    /// Parses a stable identifier.
    #[must_use]
    pub fn parse(identifier: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|phase| phase.identifier() == identifier)
    }
}

/// Where one stream of a `prepare` job is, as its runner last recorded it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StreamProgress {
    /// The stream.
    pub stream: PrepareStream,
    /// The stream's own job, once it is known (the transcripts; the visual
    /// stream has none).
    pub job: Option<JobId>,
    /// Where the runner is with it.
    pub phase: StreamPhase,
    /// The stream's last progress update, if it reported one.
    pub update: Option<ProgressUpdate>,
}

/// The streams a `prepare` job runs, in the order it runs them: the first
/// window only when the job names one, then the transcript, then the visual
/// index. The runner runs exactly these, and `job status` lists exactly
/// these, each not begun until its runner records it (#704).
pub fn planned_streams(first: Option<TimeRange>) -> impl Iterator<Item = PrepareStream> {
    PrepareStream::ALL
        .into_iter()
        .filter(move |stream| *stream != PrepareStream::FirstWindow || first.is_some())
}

/// Where a `prepare` job's streams are, as its runner last recorded it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrepareProgress {
    /// One entry a stream that has started, in the order they run.
    pub streams: Vec<StreamProgress>,
    /// When the runner recorded it, in Unix seconds.
    pub recorded_at_unix_seconds: u64,
}

/// Port that keeps the progress record of a `prepare` job: written by its
/// runner, read by `job status`.
pub trait JobProgressLog: Send + Sync {
    /// Replaces the job's progress record, best effort: a record that could
    /// not be written leaves the previous one.
    ///
    /// # Errors
    ///
    /// Storage failures, which the runner ignores.
    fn record_progress(
        &self,
        session_id: &SessionId,
        job_id: &JobId,
        progress: &PrepareProgress,
    ) -> Result<(), SessionStorageError>;

    /// The job's progress record, if its runner wrote one.
    ///
    /// # Errors
    ///
    /// Storage failures; a damaged record is read as none.
    fn read_progress(
        &self,
        session_id: &SessionId,
        job_id: &JobId,
    ) -> Result<Option<PrepareProgress>, SessionStorageError>;
}

/// How one stream's run ended without a commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StreamStop {
    /// It stopped and its job can be resumed (a Ctrl-C, a crash of a tool,
    /// a busy root): the `prepare` job is interrupted too.
    Interrupted {
        /// The stream's job, when it had one.
        job: Option<JobId>,
        /// What stopped it, when it was a failure.
        failure: Option<AttemptFailure>,
    },
    /// Its job was cancelled.
    Cancelled,
    /// It cannot continue; a resume would only repeat it.
    Failed {
        /// What ended it.
        failure: Option<AttemptFailure>,
    },
}

/// How one stream's run ended with its work done.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StreamEnd {
    /// A transcript stream committed its revision.
    Committed(JobCommit),
    /// The visual stream indexed every window of the source.
    Indexed,
    /// The stream had nothing to do (a source without video).
    Skipped,
}

/// The streams a `prepare` job runs, supplied by the engine.
pub trait PrepareStreams: Send + Sync {
    /// Runs `stream` to its end: what it did, or how it stopped. The first
    /// window is given for [`PrepareStream::FirstWindow`].
    fn run(
        &self,
        stream: PrepareStream,
        first: Option<TimeRange>,
    ) -> impl Future<Output = Result<StreamEnd, StreamStop>> + Send;

    /// Takes a stream as an earlier run of the job sealed it, without running
    /// it again: records `earlier` (the stream, its job and its last figures,
    /// as that run recorded them) as done and answers `commit`. Only
    /// transcript streams are adopted, and only once [`run_prepare`] has
    /// checked the job and its commit against the job store and the manifest
    /// chain.
    fn adopt(
        &self,
        earlier: &StreamProgress,
        commit: &JobCommit,
    ) -> impl Future<Output = Result<StreamEnd, StreamStop>> + Send;

    /// Waits until the job may start (ADR 0033 section 6): a queued job waits
    /// its turn in the root's queue; every other job starts at once. The
    /// `prepare` job is still queued meanwhile.
    ///
    /// # Errors
    ///
    /// [`StreamStop::Cancelled`] when the job is cancelled while it waits, and
    /// [`StreamStop::Interrupted`] when its runner is stopped.
    fn before_start(&self, mode: JobMode) -> impl Future<Output = Result<(), StreamStop>> + Send;

    /// Cancels a stream's job that stopped while the `prepare` job was asked
    /// to stop, so that what it published is sealed as stopped (ADR 0033,
    /// D1) rather than left open. Best effort.
    fn cancel(&self, job: &JobId) -> impl Future<Output = ()> + Send;
}

/// How running a `prepare` job ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PrepareOutcome {
    /// Every stream committed; the job records the last commit.
    Succeeded(JobCommit),
    /// The job had already succeeded: its commit answers again.
    AlreadySucceeded(JobCommit),
    /// A stream stopped, and the job with it.
    Stopped(StreamStop),
}

/// Why a `prepare` job could not run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PrepareError {
    /// Another process runs the job.
    Busy {
        /// The job.
        job: JobId,
    },
    /// The job ended as failed or cancelled; `job start` starts it again.
    NotResumable {
        /// The job.
        job: JobId,
        /// Its state.
        state: JobState,
    },
    /// The job store failed.
    Job(JobStoreError),
}

impl From<JobStoreError> for PrepareError {
    fn from(error: JobStoreError) -> Self {
        Self::Job(error)
    }
}

impl std::fmt::Display for PrepareError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy { .. } => formatter.write_str("another process runs the job"),
            Self::NotResumable { state, .. } => {
                write!(formatter, "the job is {}", state.identifier())
            }
            Self::Job(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for PrepareError {}

/// Runs (or resumes) the `prepare` job `job_id` of `session_id`: takes it
/// over, reconciles it with the manifest chain, then runs its streams in
/// order and records how they ended. A transcript stream an earlier run
/// sealed is adopted, not run again ([`PrepareStreams::adopt`]): only when
/// the job store records its retranscription as succeeded and its commit is in
/// the manifest chain, never on the progress record alone.
///
/// The caller watches the job's cancellation request while it runs and stops
/// the streams when it is made; a stream that stops while the request stands
/// is cancelled, never left interrupted, so a cancelled `prepare` job leaves
/// no open revision behind.
///
/// # Errors
///
/// [`PrepareError::Busy`] for a job another process runs,
/// [`PrepareError::NotResumable`] for one that failed or was cancelled, and
/// store failures.
pub async fn run_prepare<S, P>(
    store: &S,
    session_id: &SessionId,
    job: &JobId,
    clock: &dyn Clock,
    streams: &P,
) -> Result<PrepareOutcome, PrepareError>
where
    S: JobStore + CommitLedger + JobProgressLog,
    P: PrepareStreams,
{
    let started = clock.now_unix_seconds().unwrap_or_default();
    let now = || clock.now_unix_seconds().unwrap_or(started);
    let mut owner = match store.acquire(session_id, job) {
        Ok(owner) => owner,
        Err(JobStoreError::Storage(SessionStorageError::Busy)) => {
            return Err(PrepareError::Busy { job: job.clone() });
        }
        Err(error) => return Err(error.into()),
    };
    reconcile(&mut owner, store, started)?;
    match owner.record().state {
        JobState::Succeeded => {
            let commit = owner.record().commit.clone().ok_or(JobStoreError::Storage(
                SessionStorageError::IntegrityFailure,
            ))?;
            return Ok(PrepareOutcome::AlreadySucceeded(commit));
        }
        state @ (JobState::Failed | JobState::Cancelled) => {
            return Err(PrepareError::NotResumable {
                job: job.clone(),
                state,
            });
        }
        JobState::Queued | JobState::Interrupted => {
            let mode = owner.record().request.mode();
            if mode == Some(JobMode::Queued) && owner.record().state == JobState::Interrupted {
                // The wait for the turn is the queued one: recorded `queued`,
                // `job cancel` and `session close` stop it as they stop any
                // job that waits (Fable review C-4). It keeps its attempts and
                // checkpoints, and continues where it stopped.
                owner.apply(&JobChange::Requeue, now())?;
            }
            if let Some(mode) = mode
                && let Err(stop) = streams.before_start(mode).await
            {
                return settle_wait(&mut owner, stop, now()).map(PrepareOutcome::Stopped);
            }
            owner.apply(&JobChange::Start, now())?;
        }
        // Reconciliation moved every owner-claiming state on.
        JobState::Running | JobState::Committing | JobState::Cancelling => {
            return Err(PrepareError::Job(JobStoreError::Storage(
                SessionStorageError::StateConflict,
            )));
        }
    }
    let first = owner.record().request.first();
    // Read once, before any stream runs and records afresh. A record that
    // cannot be read is none: every stream runs again.
    let earlier = store.read_progress(session_id, job).ok().flatten();
    let mut last = None;
    for stream in planned_streams(first) {
        let ended = match sealed_stream(store, session_id, earlier.as_ref(), stream) {
            Some((entry, commit)) => streams.adopt(&entry, &commit).await,
            None => streams.run(stream, first).await,
        };
        match ended {
            // The job records its transcript's commit: the whole one, which
            // supersedes the first window's; the visual stream commits none.
            Ok(StreamEnd::Committed(commit)) => last = Some(commit),
            Ok(StreamEnd::Indexed | StreamEnd::Skipped) => {}
            Err(stop) => return settle_stop(&mut owner, streams, stop, now()).await,
        }
    }
    let commit = last.ok_or(JobStoreError::Storage(SessionStorageError::StateConflict))?;
    if owner.cancel_requested() {
        // The streams committed before the request was seen: their result
        // stands, and the job, asked to stop, ends cancelled.
        owner.apply(&JobChange::Cancel, now())?;
        return Ok(PrepareOutcome::Stopped(StreamStop::Cancelled));
    }
    owner.apply(&JobChange::Commit(commit.clone()), now())?;
    owner.apply(&JobChange::Succeed, now())?;
    Ok(PrepareOutcome::Succeeded(commit))
}

/// The recorded entry and the commit of `stream` when an earlier run of this
/// `prepare` job sealed it: the progress record names the stream's job, and the job store
/// and the manifest chain, which are the authority, confirm that the job is
/// a retranscription of the stream's range that succeeded and whose commit
/// landed. The record is only a pointer: its phase is not trusted, so a
/// commit that landed just before its runner died, unrecorded, is adopted
/// too. The visual stream is never adopted: a resume analyses only the
/// windows still missing anyway.
fn sealed_stream<S>(
    store: &S,
    session_id: &SessionId,
    earlier: Option<&PrepareProgress>,
    stream: PrepareStream,
) -> Option<(StreamProgress, JobCommit)>
where
    S: JobStore + CommitLedger,
{
    let whole = match stream {
        PrepareStream::Transcript => true,
        PrepareStream::FirstWindow => false,
        PrepareStream::Visual => return None,
    };
    let entry = earlier?
        .streams
        .iter()
        .find(|entry| entry.stream == stream)?;
    let record = store
        .job(session_id, entry.job.as_ref()?)
        .ok()
        .flatten()?
        .record;
    let JobRequest::Retranscribe { range, .. } = record.request else {
        return None;
    };
    if record.state != JobState::Succeeded || range.is_none() != whole {
        return None;
    }
    let commit = record.commit?;
    store
        .committed_generation(session_id, &commit.operation_id, commit.observed_generation)
        .ok()
        .flatten()?;
    Some((entry.clone(), commit))
}

/// Records how a wait for the job's turn ended without a start: a cancelled
/// job is cancelled, and anything else leaves it as it was, waiting.
fn settle_wait<O: JobOwner>(
    owner: &mut O,
    stop: StreamStop,
    now: u64,
) -> Result<StreamStop, PrepareError> {
    if stop == StreamStop::Cancelled || owner.cancel_requested() {
        owner.apply(&JobChange::Cancel, now)?;
        return Ok(StreamStop::Cancelled);
    }
    Ok(stop)
}

/// Records how a stream stopped on the `prepare` job.
async fn settle_stop<O, P>(
    owner: &mut O,
    streams: &P,
    stop: StreamStop,
    now: u64,
) -> Result<PrepareOutcome, PrepareError>
where
    O: JobOwner,
    P: PrepareStreams,
{
    let asked_to_stop = owner.cancel_requested();
    let stop = match stop {
        StreamStop::Interrupted { job, .. } if asked_to_stop => {
            if let Some(job) = &job {
                streams.cancel(job).await;
            }
            StreamStop::Cancelled
        }
        other => other,
    };
    match &stop {
        StreamStop::Interrupted { failure, .. } => {
            owner.apply(&JobChange::Interrupt(*failure), now)?;
        }
        StreamStop::Cancelled => {
            if !asked_to_stop {
                owner.apply(&JobChange::RequestCancel, now)?;
            }
            owner.apply(&JobChange::Cancel, now)?;
        }
        StreamStop::Failed { failure } => owner.apply(&JobChange::Fail(*failure), now)?,
    }
    Ok(PrepareOutcome::Stopped(stop))
}

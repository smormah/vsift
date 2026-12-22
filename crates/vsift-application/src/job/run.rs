//! The retranscription job: runs, resumes and commits one retranscription
//! exactly once (ADR 0020 sections 4-5).
//!
//! [`run_retranscription`] is the retry table of ADR 0020 section 4 made
//! executable. For one request it decides, in order:
//!
//! 1. with an operation id already bound to a job: a different request is an
//!    idempotency conflict (X-03); a succeeded job answers with its committed
//!    revision and no new generation (X-02); a live one is busy;
//! 2. it creates the job the request's keys name, or takes ownership of it
//!    (busy if another process owns it), reconciles it with the manifest
//!    chain, and restarts it if it had failed or been cancelled;
//! 3. it runs attempts: each admits, recognises the range from its
//!    checkpoints and the audio, assembles the revision, verifies the source
//!    again and commits under a deterministic operation id. Busy contention
//!    is retried at most twice with full-jitter backoff; other failures end
//!    the call with the job resumable, unless its chunk is poisoned, its
//!    attempts are used up or the failure can only repeat (most chunks'
//!    answers were unusable, #353), which end it as failed.
//!
//! A commit that finds the session moved on re-reads its head. If the newest
//! revision is still the base, the commit is retried against the new
//! generation; if another revision superseded the base but re-widening the
//! request over it gives the same range, the recognised segments are spliced
//! onto the new newest revision; otherwise the job fails as superseded.

use std::{
    error::Error,
    fmt,
    future::Future,
    num::{NonZeroU16, NonZeroU32},
    time::Duration,
};

use vsift_domain::{
    AdmissionDecision, AdmissionWait, AttemptFailure, FailureCode, Jitter, JobId, JobState,
    OperationId, RetryDecision, RetryPolicy, SessionId, SourceId, StorageGeneration, TimeRange,
    TranscriptRevision, TranscriptRevisionId,
};

use super::{
    CommitLedger, JobChange, JobCommit, JobKeyError, JobOwner, JobRecord, JobSpec, JobStore,
    JobStoreError, OperationLookup, commit_operation_id, lookup_operation, reconcile,
};
use crate::{
    AsrCancellation, AsrFailure, AsrFailureReason, AsrRevisionRequest, AsrStage, AsrTranscription,
    SessionStorageError, SpeechAudioSource, SpeechRecognizer, TranscribeRangeRequest,
    TranscriptBuildError,
    asr::{AsrRunFailure, CheckpointScope, CheckpointUse, retranscription_range},
    build_asr_revision, transcribe_range_checkpointed,
};

/// A session's committed head as a commit sees it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionHead {
    /// The committed generation.
    pub generation: StorageGeneration,
    /// The session's newest transcript revision, if it has one.
    pub newest: Option<TranscriptRevision>,
}

/// What an ordinary caller that found the root's capacity taken learns when it
/// demands it from queued work ([`RevisionStore::demand_capacity`]).
///
/// "Queued work does not hold it" and "the demand could not be recorded this
/// time" are told apart, because they call for opposite answers: the first
/// ends the wait, the second must not.
#[derive(Debug)]
#[must_use]
pub enum DemandOutcome<D> {
    /// No queued work holds the capacity: the caller asks for it once more, and
    /// a refusal then is ordinary contention.
    NotHeld,
    /// Queued work holds it, and learns of the demand at its next chunk
    /// boundary for as long as this is held.
    Recorded(D),
    /// Queued work holds it, and the demand could not be recorded this time:
    /// it met the queued work's own look for demands, or its file could not be
    /// opened. The caller waits as with a recorded demand, and asks again.
    NotRecorded,
}

/// Port through which a job reads and commits the session's revisions.
pub trait RevisionStore: Send + Sync {
    /// A held admission slot; dropping it releases the slot.
    type Permit: Send;

    /// A held demand for the capacity queued work holds; dropping it ends the
    /// demand.
    type Demand: Send;

    /// Takes `weight` units of the session root's admission capacity
    /// without waiting, not even for queued work to give them back: a
    /// recognition reserves its recognizer threads (X-07), and the run waits
    /// for queued work itself, where it can say so ([`Self::demand_capacity`]).
    ///
    /// # Errors
    ///
    /// [`SessionStorageError::Busy`] when the units are taken, and
    /// [`SessionStorageError::CapacityExhausted`] when `weight` exceeds the
    /// root's whole capacity.
    fn admit(&self, weight: NonZeroU16) -> Result<Self::Permit, SessionStorageError>;

    /// Takes `weight` units for queued work (ADR 0033 section 6), marked as
    /// such for as long as the permit is held, so that an ordinary caller that
    /// finds the capacity taken waits for it to be given back at the next chunk
    /// boundary instead of being refused.
    ///
    /// # Errors
    ///
    /// As [`Self::admit`].
    fn admit_queued(&self, weight: NonZeroU16) -> Result<Self::Permit, SessionStorageError>;

    /// Whether an ordinary caller waits for capacity queued work holds: queued
    /// work then gives its permit back at its next chunk boundary. A read
    /// failure counts as nobody waiting.
    fn others_waiting(&self) -> bool;

    /// When queued work holds the root's capacity, demands it: queued work
    /// gives it back at its next chunk boundary for as long as the demand is
    /// held (ADR 0033 section 6). A demand that is
    /// [not recorded](DemandOutcome::NotRecorded) is asked for again.
    fn demand_capacity(&self) -> DemandOutcome<Self::Demand>;

    /// Whether queued work still holds the root's capacity. A read failure
    /// counts as it does not.
    fn queued_work_holds(&self) -> bool;

    /// The committed head of an open, unexpired session.
    ///
    /// # Errors
    ///
    /// [`SessionStorageError::StateConflict`] for a closed or expired
    /// session, and storage failures.
    fn head(&self, session_id: &SessionId, now: u64) -> Result<SessionHead, SessionStorageError>;

    /// One committed revision by identity.
    ///
    /// # Errors
    ///
    /// As [`Self::head`].
    fn revision(
        &self,
        session_id: &SessionId,
        revision_id: &TranscriptRevisionId,
        now: u64,
    ) -> Result<Option<TranscriptRevision>, SessionStorageError>;

    /// The session's open revision and how it was published, if it has one
    /// (ADR 0033).
    ///
    /// # Errors
    ///
    /// As [`Self::head`].
    fn open_revision(
        &self,
        session_id: &SessionId,
        now: u64,
    ) -> Result<Option<PublishedOpenRevision>, SessionStorageError>;

    /// Commits part `part` of the open revision `open`, which `job` publishes,
    /// as the generation after `expected`, under `operation_id`: the revision
    /// as it stands, with its segments from position `first` on, the ones no
    /// earlier part published (ADR 0033). `admission` says whether the run's
    /// own permit covers the commit or it takes a unit as any write does.
    ///
    /// # Errors
    ///
    /// As [`Self::publish_revision`], and
    /// [`SessionStorageError::CapacityExhausted`] past the parts a revision
    /// may have.
    #[allow(
        clippy::too_many_arguments,
        reason = "One generation's inputs; the store's other commits take the same"
    )]
    fn publish_part(
        &self,
        session_id: &SessionId,
        operation_id: &OperationId,
        expected: StorageGeneration,
        open: &TranscriptRevision,
        job: &JobId,
        part: NonZeroU32,
        first: usize,
        now: u64,
        admission: CommitAdmission<'_, Self::Permit>,
    ) -> Result<StorageGeneration, SessionStorageError>;

    /// Commits `revision` as the generation after `expected`, under
    /// `operation_id`. When the session has an open revision with the same
    /// identity, the commit seals it: the same generation retires its parts
    /// (ADR 0033).
    ///
    /// # Errors
    ///
    /// [`SessionStorageError::StateConflict`] when the session moved past
    /// `expected` or is closed, or holds another revision that is open,
    /// [`SessionStorageError::Busy`] under contention, and storage failures.
    fn publish_revision(
        &self,
        session_id: &SessionId,
        operation_id: &OperationId,
        expected: StorageGeneration,
        revision: &TranscriptRevision,
        now: u64,
    ) -> Result<StorageGeneration, SessionStorageError>;
}

/// How a part commit is admitted to the session root's capacity (ADR 0033,
/// note of 2026-11-11; Fable review C-2 and C-3).
///
/// A run reserves the units of its recognizer threads for the whole attempt
/// (X-07: one reservation for everything the attempt runs). Its part commits
/// are part of that attempt, made between two chunks, so they are covered by
/// the run's own permit and take no further unit: otherwise a whole-share run
/// would be refused every part by its own reservation, and a watched run's
/// parts would take the one unit it leaves free for frames.
///
/// **Only part commits use [`Self::UnderPermit`]**, and only from the run that
/// holds the permit, through the gate that holds it. Evidence, generation and
/// lifecycle commits and the seal (made once the permit is given back) are
/// always [`Self::Ordinary`]. A store that cannot tell the permit was taken on
/// its own root treats it as [`Self::Ordinary`]: never a way past admission.
#[derive(Debug)]
pub enum CommitAdmission<'a, P> {
    /// The commit is made for the run that holds this permit on the same
    /// root; it takes no unit.
    UnderPermit(&'a P),
    /// The commit takes one unit, as every session write does.
    Ordinary,
}

impl<P> Clone for CommitAdmission<'_, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Copy for CommitAdmission<'_, P> {}

/// A session's open revision as its parts publish it (ADR 0033).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PublishedOpenRevision {
    /// The revision, as an open one.
    pub revision: TranscriptRevision,
    /// How many parts it has.
    pub parts: NonZeroU32,
    /// The merge-rules version of the run that wrote its last part
    /// ([`vsift_domain::MERGE_RULES_VERSION`]).
    pub merge_rules: u32,
    /// The job whose run publishes it.
    pub job_id: JobId,
}

/// Draws jitter and waits: the retry policy's only side effects.
pub trait RetryTimer: Send + Sync {
    /// A fresh uniform sample.
    fn jitter(&self) -> Jitter;

    /// Waits `delay`.
    fn sleep(&self, delay: Duration) -> impl Future<Output = ()> + Send;
}

/// The last check before a commit: everything the run read must be
/// unchanged (for a retranscription, the full hash of the session's source
/// copy, issue #148).
pub trait CommitGuard: Send {
    /// Verifies the inputs again.
    ///
    /// # Errors
    ///
    /// [`SessionStorageError::IntegrityFailure`] for a changed input, and
    /// storage failures; nothing is committed.
    fn verify(&mut self) -> Result<(), SessionStorageError>;
}

/// One retranscription request, as the engine resolved it.
#[derive(Clone, Copy, Debug)]
pub struct RetranscriptionRun<'a> {
    /// The job the request's keys name.
    pub spec: &'a JobSpec,
    /// The caller's operation id, if it supplied one.
    pub operation_id: Option<&'a OperationId>,
    /// What to recognise; its range is the replaced range.
    pub transcribe: TranscribeRangeRequest<'a>,
    /// Source the revision describes.
    pub source_id: &'a SourceId,
    /// The range the caller asked for, before widening.
    pub requested: Option<TimeRange>,
    /// The newest revision when the request was resolved: the base.
    pub base: Option<&'a TranscriptRevision>,
    /// The session generation observed with the base.
    pub observed: StorageGeneration,
    /// Current time in Unix seconds.
    pub now: u64,
    /// How an attempt waits for its admission weight: at once for
    /// interactive callers, bounded for job hosts.
    pub admission: AdmissionWait,
    /// The admission weight an attempt reserves of the root: the recognizer's
    /// threads capped at the run's share of the root
    /// ([`vsift_domain::recognizer_allotment`]), so a desktop root's four
    /// units are never exceeded by a six-thread recognition.
    pub weight: std::num::NonZeroU16,
}

/// The ports one run uses.
pub struct RetranscriptionPorts<'a, S, A, R, C, T> {
    /// Jobs, the manifest chain and revisions.
    pub store: &'a S,
    /// Speech audio of the bound source.
    pub audio: &'a A,
    /// The selected recognizer.
    pub recognizer: &'a R,
    /// The caller's cancellation.
    pub cancellation: &'a C,
    /// Backoff jitter and sleeping.
    pub timer: &'a T,
    /// The single public mapping from a failure to its code, owned by the
    /// engine; the retry policy and the poison rule decide by it.
    pub classify: fn(&JobRunError) -> FailureCode,
    /// Receives the run's chunk progress (P11); [`crate::NoProgress`] when
    /// nobody watches.
    pub progress: &'a dyn crate::ProgressSink,
    /// Whether the run publishes its revision as it goes (ADR 0033).
    pub publication: super::Publication,
    /// The clock the run's publication interval and its speed are read on
    /// ([`crate::StoppedStopwatch`] for a host that needs neither).
    pub stopwatch: &'a dyn crate::Stopwatch,
    /// Answers shared with other runs of the same recognition (ADR 0033,
    /// D5); `None` for a run that shares nothing.
    pub seed: Option<crate::SeedPort<'a>>,
}

/// What a run tells its caller about the job behind it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JobReport {
    /// The job.
    pub job_id: JobId,
    /// The operation id the result is recorded under: the caller's, or the
    /// commit's own when the caller supplied none.
    pub operation_id: OperationId,
    /// Whether the job had started before this request and continued.
    pub resumed: bool,
    /// Chunks taken from checkpoints stored before this request.
    pub chunks_reused: u32,
    /// Checkpoints found unusable and done again.
    pub checkpoints_discarded: u32,
    /// Whether the result is an earlier commit, returned without a new one.
    pub replayed: bool,
    /// Time this call spent waiting for admission, over every attempt.
    pub admission_wait: Duration,
}

/// A committed (or replayed) retranscription.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetranscriptionOutcome {
    /// The revision, now the session's newest unless replayed.
    pub revision: TranscriptRevision,
    /// The job behind it.
    pub report: JobReport,
}

/// Why a retranscription job did not produce a revision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum JobRunError {
    /// Another process owns the job right now.
    Busy {
        /// The live job.
        job: JobId,
    },
    /// The operation id is bound to a different request (D-4).
    IdempotencyConflict {
        /// The job the id is bound to.
        job: JobId,
    },
    /// The job ended in a state it cannot be resumed from.
    NotResumable {
        /// The job.
        job: JobId,
        /// Its state.
        state: JobState,
    },
    /// The job was cancelled through its job id before it committed.
    Cancelled {
        /// The job.
        job: JobId,
    },
    /// Another revision replaced part of the range during the run.
    Superseded {
        /// The failed job.
        job: JobId,
    },
    /// Recognition failed; the job stays resumable unless poisoned.
    Asr {
        /// The job.
        job: JobId,
        /// Stage, reason and chunk.
        failure: AsrRunFailure,
    },
    /// The revision could not be assembled; an internal fault.
    Assembly(TranscriptBuildError),
    /// A session storage failure.
    Storage(SessionStorageError),
    /// A job storage failure.
    Job(JobStoreError),
    /// A key could not be derived; an internal fault.
    Key(JobKeyError),
    /// What the run would seal differs from what it, or an earlier attempt,
    /// published (ADR 0033): the merge rules changed between them. Published
    /// text is never rewritten, so the revision is sealed as stopped at what
    /// was published and the job fails; a new retranscription of the rest
    /// continues it.
    PublishedDiffers {
        /// The failed job.
        job: JobId,
    },
    /// The root's capacity stayed taken for the whole bounded admission
    /// wait; the job stays resumable and is not retried automatically,
    /// because the wait already spent the caller's budget.
    AdmissionBusy {
        /// The job.
        job: JobId,
        /// The retry hint.
        retry_after: Duration,
    },
}

impl fmt::Display for JobRunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy { .. } => formatter.write_str("the job is running in another process"),
            Self::IdempotencyConflict { .. } => {
                formatter.write_str("the operation id is bound to a different request")
            }
            Self::NotResumable { state, .. } => write!(
                formatter,
                "the job is {} and cannot be resumed",
                state.identifier()
            ),
            Self::Cancelled { .. } => formatter.write_str("the job was cancelled"),
            Self::Superseded { .. } => {
                formatter.write_str("another revision replaced part of the range")
            }
            Self::Asr { failure, .. } => failure.failure.fmt(formatter),
            Self::Assembly(error) => {
                write!(formatter, "the revision could not be assembled: {error:?}")
            }
            Self::Storage(error) => error.fmt(formatter),
            Self::Job(error) => error.fmt(formatter),
            Self::Key(error) => error.fmt(formatter),
            Self::AdmissionBusy { .. } => {
                formatter.write_str("the root's admission capacity stayed taken")
            }
            Self::PublishedDiffers { .. } => {
                formatter.write_str("what the run would seal differs from what it published")
            }
        }
    }
}

impl Error for JobRunError {}

impl JobRunError {
    /// Whether running the job again can only fail the same way, so the job
    /// ends as failed instead of staying resumable (#353): the recognizer's
    /// answers were unusable for most chunks, which the job's own checkpoints
    /// would give again. `job status` then says the job failed, not that it can
    /// be resumed.
    #[must_use]
    pub const fn cannot_succeed_on_resume(&self) -> bool {
        match self {
            Self::Asr { failure, .. } => failure.failure.reason.cannot_succeed_on_resume(),
            Self::PublishedDiffers { .. } => true,
            Self::Busy { .. }
            | Self::IdempotencyConflict { .. }
            | Self::NotResumable { .. }
            | Self::Cancelled { .. }
            | Self::Superseded { .. }
            | Self::Assembly(_)
            | Self::Storage(_)
            | Self::Job(_)
            | Self::Key(_)
            | Self::AdmissionBusy { .. } => false,
        }
    }

    /// The job the failure concerns, when there is one.
    #[must_use]
    pub const fn job(&self) -> Option<&JobId> {
        match self {
            Self::Busy { job }
            | Self::IdempotencyConflict { job }
            | Self::NotResumable { job, .. }
            | Self::Cancelled { job }
            | Self::Superseded { job }
            | Self::Asr { job, .. }
            | Self::PublishedDiffers { job }
            | Self::AdmissionBusy { job, .. } => Some(job),
            Self::Assembly(_) | Self::Storage(_) | Self::Job(_) | Self::Key(_) => None,
        }
    }
}

/// Why one attempt stopped.
enum AttemptStop {
    /// Cancellation requested through the job won; the job is cancelled.
    CancelledByRequest,
    /// The attempt failed at `chunk` (if it was working on one).
    Failed {
        error: JobRunError,
        chunk: Option<u32>,
    },
}

impl AttemptStop {
    const fn failed(error: JobRunError) -> Self {
        Self::Failed { error, chunk: None }
    }
}

/// Runs, resumes or replays one retranscription job (see the module
/// documentation for the order of decisions).
///
/// # Errors
///
/// [`JobRunError`]; after a failure the job is interrupted and resumable
/// unless the error says otherwise (a poisoned chunk, used-up attempts or a
/// superseded range fail it; a cancellation through the job cancels it).
pub async fn run_retranscription<S, A, R, C, T, G>(
    run: RetranscriptionRun<'_>,
    ports: RetranscriptionPorts<'_, S, A, R, C, T>,
    guard: &mut G,
) -> Result<RetranscriptionOutcome, JobRunError>
where
    S: JobStore + CommitLedger + RevisionStore,
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
    T: RetryTimer,
    G: CommitGuard,
{
    let spec = run.spec;
    let store = ports.store;
    if let Some(operation) = run.operation_id {
        match lookup_operation(
            store,
            &spec.session_id,
            operation,
            &spec.request_digest,
            run.now,
        )? {
            OperationLookup::Replay(record) => {
                return replay(store, record.as_ref(), operation.clone(), run.now);
            }
            OperationLookup::Busy(job) => return Err(JobRunError::Busy { job }),
            OperationLookup::Unbound | OperationLookup::Continue(_) => {}
        }
    }

    let (mut owner, created) = store
        .open_or_create(spec, run.now)
        .map_err(|error| owned_or_busy(error, &spec.job_id))?;
    reconcile(&mut owner, store, run.now).map_err(JobRunError::Job)?;
    match owner.record().state {
        JobState::Succeeded => {
            // Defensive: a commit that landed without its record update.
            let record = owner.record().clone();
            let operation = match run.operation_id {
                Some(operation) => {
                    owner
                        .bind_operation(operation, run.now)
                        .map_err(JobRunError::Job)?;
                    operation.clone()
                }
                None => committed_operation(&record)?,
            };
            return replay(store, &record, operation, run.now);
        }
        JobState::Failed | JobState::Cancelled => owner
            .apply(&JobChange::Restart, run.now)
            .map_err(JobRunError::Job)?,
        JobState::Queued
        | JobState::Running
        | JobState::Committing
        | JobState::Interrupted
        | JobState::Cancelling => {}
    }
    let resumed = !created && owner.record().attempt > 0;
    if let Some(operation) = run.operation_id {
        owner
            .bind_operation(operation, run.now)
            .map_err(JobRunError::Job)?;
    }

    let mut retries = 0_u32;
    let mut first_use: Option<CheckpointUse> = None;
    let mut discarded = 0_u32;
    let mut waits = AdmissionWaits::default();
    loop {
        owner
            .apply(&JobChange::Start, run.now)
            .map_err(JobRunError::Job)?;
        let attempt = attempt_once(&run, &ports, &mut owner, guard, &mut retries, &mut waits).await;
        match attempt {
            Ok((revision, usage, commit_operation)) => {
                let first = first_use.unwrap_or(usage);
                discarded = discarded.saturating_add(usage.discarded);
                if run.operation_id.is_none() {
                    // Best effort: lets the commit's own id replay the result.
                    let _ = owner.bind_operation(&commit_operation, run.now);
                }
                return Ok(RetranscriptionOutcome {
                    revision,
                    report: JobReport {
                        job_id: spec.job_id.clone(),
                        operation_id: run.operation_id.cloned().unwrap_or(commit_operation),
                        resumed: resumed || first.reused > 0,
                        chunks_reused: first.reused,
                        checkpoints_discarded: discarded,
                        replayed: false,
                        admission_wait: waits.waited,
                    },
                });
            }
            Err((stop, usage)) => {
                if let Some(usage) = usage {
                    first_use.get_or_insert(usage);
                    discarded = discarded.saturating_add(usage.discarded);
                }
                let delay = settle_failure(&run, &ports, &mut owner, stop, retries).await?;
                retries = retries.saturating_add(1);
                ports.timer.sleep(delay).await;
            }
        }
    }
}

/// Records how a failed attempt ends the job and decides whether to retry.
///
/// A cancellation requested through the job cancels it. Otherwise the
/// failure is recorded with its chunk: the job fails for a superseded range,
/// used-up attempts, a poisoned chunk or a failure that can only repeat
/// ([`JobRunError::cannot_succeed_on_resume`]), and is interrupted
/// (resumable) otherwise. Returns the backoff before an automatic retry, or the error
/// that ends the call.
async fn settle_failure<S, A, R, C, T>(
    run: &RetranscriptionRun<'_>,
    ports: &RetranscriptionPorts<'_, S, A, R, C, T>,
    owner: &mut S::Owner,
    stop: AttemptStop,
    retries: u32,
) -> Result<Duration, JobRunError>
where
    S: JobStore + RevisionStore,
    T: RetryTimer,
{
    let job = &run.spec.job_id;
    let (error, chunk) = match stop {
        AttemptStop::CancelledByRequest => {
            seal_what_was_published(run, ports, owner).await;
            return Err(JobRunError::Cancelled { job: job.clone() });
        }
        AttemptStop::Failed { error, chunk } => (error, chunk),
    };
    if owner.cancel_requested() {
        owner
            .apply(&JobChange::Cancel, run.now)
            .map_err(JobRunError::Job)?;
        seal_what_was_published(run, ports, owner).await;
        return Err(JobRunError::Cancelled { job: job.clone() });
    }
    let code = (ports.classify)(&error);
    let failure = AttemptFailure { chunk, code };
    let decision = RetryPolicy::R0.decide(code, retries, None, ports.timer.jitter());
    let mut history = owner.record().failures.clone();
    history.push(failure);
    let ends = matches!(error, JobRunError::Superseded { .. })
        || error.cannot_succeed_on_resume()
        || owner.record().attempt >= vsift_domain::MAX_JOB_ATTEMPTS
        || vsift_domain::poisoned_chunk(&history).is_some();
    let change = if ends {
        JobChange::Fail(Some(failure))
    } else {
        JobChange::Interrupt(Some(failure))
    };
    owner.apply(&change, run.now).map_err(JobRunError::Job)?;
    if ends {
        seal_what_was_published(run, ports, owner).await;
    }
    // A bounded admission wait already spent the caller's budget: retrying
    // would wait again.
    let waited_out = matches!(error, JobRunError::AdmissionBusy { .. });
    match decision {
        RetryDecision::RetryAfter(delay) if !ends && !waited_out => Ok(delay),
        RetryDecision::RetryAfter(_) | RetryDecision::LeaveToCaller | RetryDecision::Never => {
            Err(error)
        }
    }
}

/// Seals the job's open revision as stopped at what it published, if it
/// published anything (ADR 0033, D1): a job that is cancelled, or fails in a
/// way it cannot resume from, keeps what it showed. Best effort: a seal that
/// cannot be committed now leaves the revision open, and a later
/// cancellation or resume tries again.
async fn seal_what_was_published<S, A, R, C, T>(
    run: &RetranscriptionRun<'_>,
    ports: &RetranscriptionPorts<'_, S, A, R, C, T>,
    owner: &S::Owner,
) where
    S: JobStore + RevisionStore,
    T: RetryTimer,
{
    let record = owner.record();
    let _ = super::seal_stopped(
        ports.store,
        ports.timer,
        &run.spec.session_id,
        &run.spec.job_id,
        record.epoch,
        record.attempt,
        run.now,
    )
    .await;
}

/// A job whose owner lock is held elsewhere is busy; anything else is a
/// job-store failure.
fn owned_or_busy(error: JobStoreError, job: &JobId) -> JobRunError {
    match error {
        JobStoreError::Storage(SessionStorageError::Busy) => JobRunError::Busy { job: job.clone() },
        other => JobRunError::Job(other),
    }
}

/// The operation a succeeded job committed under.
fn committed_operation(record: &JobRecord) -> Result<OperationId, JobRunError> {
    record
        .commit
        .as_ref()
        .map(|commit| commit.operation_id.clone())
        .ok_or(JobRunError::Storage(SessionStorageError::IntegrityFailure))
}

/// Answers with a succeeded job's committed revision: nothing runs and
/// nothing is committed (X-02).
fn replay<S: RevisionStore>(
    store: &S,
    record: &JobRecord,
    operation_id: OperationId,
    now: u64,
) -> Result<RetranscriptionOutcome, JobRunError> {
    let commit = record
        .commit
        .as_ref()
        .ok_or(JobRunError::Storage(SessionStorageError::IntegrityFailure))?;
    let revision = store
        .revision(&record.session_id, &commit.revision_id, now)
        .map_err(JobRunError::Storage)?
        .ok_or(JobRunError::Storage(SessionStorageError::IntegrityFailure))?;
    Ok(RetranscriptionOutcome {
        revision,
        report: JobReport {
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

/// The caller's cancellation, or a cancellation requested through the job.
struct JobAwareCancellation<'a, C, O> {
    caller: &'a C,
    owner: &'a O,
}

impl<C: AsrCancellation, O: JobOwner> AsrCancellation for JobAwareCancellation<'_, C, O> {
    fn is_cancelled(&self) -> bool {
        self.caller.is_cancelled() || self.owner.cancel_requested()
    }
}

/// A recognition failure observed after the caller asked the run to stop is
/// the cancellation, whatever the provider reported.
///
/// A console interrupt reaches every process attached to the console, so a
/// provider can die of the same Ctrl-C before the cancellation reaches it
/// and report an abnormal exit. Recording that as a provider failure would
/// count towards poisoning the chunk (three identical failures fail the job)
/// and give the caller the wrong code; the stage and chunk are kept.
fn cancelled_if_requested<C: AsrCancellation>(
    failure: AsrRunFailure,
    cancellation: &C,
) -> AsrRunFailure {
    if cancellation.is_cancelled() && failure.failure.reason != AsrFailureReason::Cancelled {
        AsrRunFailure {
            failure: AsrFailure {
                stage: failure.failure.stage,
                reason: AsrFailureReason::Cancelled,
            },
            chunk: failure.chunk,
        }
    } else {
        failure
    }
}

type AttemptResult =
    Result<(TranscriptRevision, CheckpointUse, OperationId), (AttemptStop, Option<CheckpointUse>)>;

/// One attempt: admission, recognition from checkpoints and audio, assembly,
/// the closing verification and the commit.
async fn attempt_once<S, A, R, C, T, G>(
    run: &RetranscriptionRun<'_>,
    ports: &RetranscriptionPorts<'_, S, A, R, C, T>,
    owner: &mut S::Owner,
    guard: &mut G,
    retries: &mut u32,
    waits: &mut AdmissionWaits,
) -> AttemptResult
where
    S: JobStore + CommitLedger + RevisionStore,
    A: SpeechAudioSource,
    R: SpeechRecognizer,
    C: AsrCancellation,
    T: RetryTimer,
    G: CommitGuard,
{
    let job = &run.spec.job_id;
    // The permit covers the recognizer's threads and the chunk decoding the
    // attempt does between recognitions: one reservation for everything the
    // attempt runs, so the root is never oversubscribed (X-07).
    let permit = admit_waiting(run, ports, waits)
        .await
        .map_err(|error| (AttemptStop::failed(error), None))?;
    // Queued work holds its permit in a gate that gives it back at a chunk
    // boundary when someone waits for capacity (ADR 0033 section 6).
    let gate = QueuedGate::holding(ports, run.weight, permit);
    let publisher = super::publish::Publisher::new(
        run,
        ports.store,
        &gate.permit,
        ports.publication,
        ports.stopwatch,
        owner.record().epoch,
        owner.record().attempt,
    );
    let recognised = {
        let shared: &S::Owner = owner;
        let cancellation = JobAwareCancellation {
            caller: ports.cancellation,
            owner: shared,
        };
        transcribe_range_checkpointed(
            run.transcribe,
            CheckpointScope {
                checkpoints: shared,
                key: &run.spec.recognition_key,
                progress: ports.progress,
                observer: &publisher,
                stopwatch: ports.stopwatch,
                seed: ports.seed,
                gate: (run.admission == AdmissionWait::Queued)
                    .then_some(&gate as &dyn crate::ChunkGate),
            },
            ports.audio,
            ports.recognizer,
            &cancellation,
        )
        .await
    };
    // The recognition is over: the permit goes back before the seal, which
    // takes its own unit (the publisher still borrows the gate).
    gate.give_back();
    let (transcription, usage) = match recognised {
        Ok(result) => result,
        Err(failure) => {
            let failure = cancelled_if_requested(failure, ports.cancellation);
            let chunk = failure.chunk;
            let stop = AttemptStop::Failed {
                error: JobRunError::Asr {
                    job: job.clone(),
                    failure,
                },
                chunk,
            };
            return Err((stop, None));
        }
    };
    let with_usage = |stop: AttemptStop| (stop, Some(usage));
    if ports.cancellation.is_cancelled() {
        return Err(with_usage(AttemptStop::failed(JobRunError::Asr {
            job: job.clone(),
            failure: AsrFailure {
                stage: AsrStage::Assembly,
                reason: AsrFailureReason::Cancelled,
            }
            .into(),
        })));
    }
    let revision = assemble(run, run.base, &transcription)
        .map_err(|error| with_usage(AttemptStop::failed(JobRunError::Assembly(error))))?;
    // What the run seals must begin with what it published (ADR 0033); the
    // merge-equivalence tests hold it, and a resume under other merge rules is
    // the one way it cannot.
    let (shown, publishing) = publisher.outcome();
    if let Some(shown) = &shown
        && (publishing == Some(super::PublishingStopped::Diverged)
            || revision.id() != shown.id()
            || revision.segments().get(..shown.segments().len()) != Some(shown.segments()))
    {
        return Err(with_usage(AttemptStop::failed(
            JobRunError::PublishedDiffers { job: job.clone() },
        )));
    }
    guard
        .verify()
        .map_err(|error| with_usage(AttemptStop::failed(JobRunError::Storage(error))))?;
    let operation = commit_operation_id(job, owner.record().epoch, owner.record().attempt)
        .map_err(|error| with_usage(AttemptStop::failed(JobRunError::Key(error))))?;
    commit(
        run,
        ports,
        owner,
        revision,
        &transcription,
        &operation,
        retries,
    )
    .await
    .map(|revision| (revision, usage, operation))
    .map_err(with_usage)
}

/// Reserves the recognizer's threads of the root's capacity, as the run's
/// [`AdmissionWait`] says.
///
/// An immediate wait reports contention at once as a storage `Busy`, which
/// the retry policy retries at most twice (P10). A bounded wait polls with
/// the policy's full-jitter backoff until the capacity frees, the caller
/// cancels (the attempt then fails as a cancelled recognition) or the budget
/// is spent ([`JobRunError::AdmissionBusy`]); the progress sink hears once
/// that the run waits, and the time spent is added to `waits`.
///
/// Either first waits, up to [`vsift_domain::QUEUED_YIELD_WAIT`] over all the
/// run's attempts, for queued work that holds the capacity to give it back
/// (ADR 0033 section 6), and the progress sink hears once that it does: the
/// wait happens here, on the run's timer, rather than inside the store, so
/// the person or agent waiting is told and the wait never blocks a thread.
async fn admit_waiting<S, A, R, C, T>(
    run: &RetranscriptionRun<'_>,
    ports: &RetranscriptionPorts<'_, S, A, R, C, T>,
    waits: &mut AdmissionWaits,
) -> Result<S::Permit, JobRunError>
where
    S: RevisionStore,
    C: AsrCancellation,
    T: RetryTimer,
{
    let weight = run.weight;
    let mut polls = 0_u32;
    let mut this_wait = Duration::ZERO;
    loop {
        let admitted = if run.admission == AdmissionWait::Queued {
            // Queued work never takes capacity someone else waits for.
            if ports.store.others_waiting() {
                Err(SessionStorageError::Busy)
            } else {
                ports.store.admit_queued(weight)
            }
        } else {
            ports.store.admit(weight)
        };
        match admitted {
            Ok(permit) => return Ok(permit),
            Err(SessionStorageError::Busy) => {}
            Err(other) => return Err(JobRunError::Storage(other)),
        }
        if run.admission != AdmissionWait::Queued
            && let Some(permit) = waits.for_queued_work(run, ports, weight).await?
        {
            return Ok(permit);
        }
        let delay = match run.admission {
            AdmissionWait::Immediate => {
                return Err(JobRunError::Storage(SessionStorageError::Busy));
            }
            AdmissionWait::Queued => vsift_domain::QUEUED_ADMISSION_POLL,
            AdmissionWait::Bounded(_) => {
                match run.admission.decide(polls, this_wait, ports.timer.jitter()) {
                    AdmissionDecision::PollAfter(delay) => delay,
                    AdmissionDecision::Busy { retry_after } => {
                        return Err(JobRunError::AdmissionBusy {
                            job: run.spec.job_id.clone(),
                            retry_after,
                        });
                    }
                }
            }
        };
        if polls == 0 {
            ports.progress.admission_waiting(weight);
        }
        ports.timer.sleep(delay).await;
        this_wait = this_wait.saturating_add(delay);
        waits.waited = waits.waited.saturating_add(delay);
        polls = polls.saturating_add(1);
        if ports.cancellation.is_cancelled() {
            return Err(cancelled_while_waiting(run));
        }
    }
}

/// The failure of a run cancelled while it waited for capacity.
fn cancelled_while_waiting(run: &RetranscriptionRun<'_>) -> JobRunError {
    JobRunError::Asr {
        job: run.spec.job_id.clone(),
        failure: AsrFailure {
            stage: AsrStage::Planning,
            reason: AsrFailureReason::Cancelled,
        }
        .into(),
    }
}

/// The time a run has waited for admission over all its attempts, and its
/// wait for queued work to give back the capacity it holds (ADR 0033 section
/// 6): at most [`vsift_domain::QUEUED_YIELD_WAIT`] over the whole run, every
/// attempt included, announced once.
#[derive(Debug, Default)]
struct AdmissionWaits {
    /// Every wait, reported as the run's `admission_wait`.
    waited: Duration,
    /// The part spent waiting for queued work.
    queued_spent: Duration,
    announced: bool,
}

impl AdmissionWaits {
    /// Waits, demanding the capacity, while queued work holds it: the permit
    /// once it is given back and taken, or `None` when no queued work holds
    /// it, it was given back and taken by someone else, or the wait is spent.
    /// Every poll is added to `waited`.
    ///
    /// **The window.** The caller found the capacity taken, and only then is
    /// it asked who holds it. Queued work can give it back between the two, and
    /// "nobody holds it" then says nothing about the capacity, which is free:
    /// refusing the run there would refuse it with nothing in its way. So when
    /// queued work is found not to hold it, at the first look or in a poll,
    /// the capacity is asked for once more, and that answer is the answer: a
    /// refusal then is ordinary contention. The store gives back its capacity
    /// before it lets go of the marker that says queued work holds it, so a
    /// marker found gone means the capacity is free.
    ///
    /// **A demand that is not recorded** (it met the queued work's own look for
    /// demands, for one) is asked for again at each poll. Until then queued
    /// work does not know that the run waits; the run waits all the same,
    /// within the same limit, and says so.
    async fn for_queued_work<S, A, R, C, T>(
        &mut self,
        run: &RetranscriptionRun<'_>,
        ports: &RetranscriptionPorts<'_, S, A, R, C, T>,
        weight: NonZeroU16,
    ) -> Result<Option<S::Permit>, JobRunError>
    where
        S: RevisionStore,
        C: AsrCancellation,
        T: RetryTimer,
    {
        if self.queued_spent >= vsift_domain::QUEUED_YIELD_WAIT {
            return Ok(None);
        }
        let mut demand = match ports.store.demand_capacity() {
            DemandOutcome::NotHeld => return Self::admit_once_more(ports, weight),
            DemandOutcome::Recorded(demand) => Some(demand),
            DemandOutcome::NotRecorded => None,
        };
        if !self.announced {
            self.announced = true;
            ports.progress.queued_work_waiting(weight);
        }
        loop {
            ports.timer.sleep(vsift_domain::QUEUED_YIELD_POLL).await;
            self.queued_spent = self
                .queued_spent
                .saturating_add(vsift_domain::QUEUED_YIELD_POLL);
            self.waited = self.waited.saturating_add(vsift_domain::QUEUED_YIELD_POLL);
            if ports.cancellation.is_cancelled() {
                return Err(cancelled_while_waiting(run));
            }
            match ports.store.admit(weight) {
                Ok(permit) => return Ok(Some(permit)),
                Err(SessionStorageError::Busy) => {}
                Err(other) => return Err(JobRunError::Storage(other)),
            }
            // Given back between the attempt and the look: the capacity may be
            // free, so it is asked for once more (see the window above).
            let still_held = if demand.is_some() {
                ports.store.queued_work_holds()
            } else {
                match ports.store.demand_capacity() {
                    DemandOutcome::NotHeld => false,
                    DemandOutcome::Recorded(recorded) => {
                        demand = Some(recorded);
                        true
                    }
                    DemandOutcome::NotRecorded => true,
                }
            };
            if !still_held {
                return Self::admit_once_more(ports, weight);
            }
            // Still held and the wait is over: the run is refused as for any
            // contention.
            if self.queued_spent >= vsift_domain::QUEUED_YIELD_WAIT {
                return Ok(None);
            }
        }
    }

    /// The one more attempt once queued work is found not to hold the capacity:
    /// the permit if it is free, `None` if someone else has it by now.
    fn admit_once_more<S, A, R, C, T>(
        ports: &RetranscriptionPorts<'_, S, A, R, C, T>,
        weight: NonZeroU16,
    ) -> Result<Option<S::Permit>, JobRunError>
    where
        S: RevisionStore,
    {
        match ports.store.admit(weight) {
            Ok(permit) => Ok(Some(permit)),
            Err(SessionStorageError::Busy) => Ok(None),
            Err(other) => Err(JobRunError::Storage(other)),
        }
    }
}

/// The permit of a queued run, given back at a chunk boundary while an ordinary
/// caller waits for capacity and taken back once nobody does (ADR 0033 section
/// 6). For every other run it only holds the permit. The run's part commits
/// are made under the permit it holds ([`CommitAdmission::UnderPermit`]).
struct QueuedGate<'a, S: RevisionStore, T, C> {
    store: &'a S,
    timer: &'a T,
    cancellation: &'a C,
    weight: NonZeroU16,
    permit: std::sync::Mutex<Option<S::Permit>>,
}

impl<'a, S: RevisionStore, T, C> QueuedGate<'a, S, T, C> {
    fn holding<A, R>(
        ports: &RetranscriptionPorts<'a, S, A, R, C, T>,
        weight: NonZeroU16,
        permit: S::Permit,
    ) -> Self {
        Self {
            store: ports.store,
            timer: ports.timer,
            cancellation: ports.cancellation,
            weight,
            permit: std::sync::Mutex::new(Some(permit)),
        }
    }

    /// Releases the permit now, even from a poisoned lock.
    fn give_back(&self) {
        let mut held = self
            .permit
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        held.take();
    }
}

impl<S, T, C> crate::ChunkGate for QueuedGate<'_, S, T, C>
where
    S: RevisionStore,
    T: RetryTimer,
    C: AsrCancellation,
{
    fn before_chunk(
        &self,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), AsrFailure>> + Send + '_>> {
        Box::pin(async move {
            if !self.store.others_waiting() {
                return Ok(());
            }
            // Gives the capacity back: the waiting caller takes it now.
            if let Ok(mut held) = self.permit.lock() {
                held.take();
            }
            loop {
                self.timer.sleep(vsift_domain::QUEUED_ADMISSION_POLL).await;
                if self.cancellation.is_cancelled() {
                    return Err(AsrFailure::at(
                        AsrStage::AudioExtraction,
                        AsrFailureReason::Cancelled,
                    ));
                }
                if self.store.others_waiting() {
                    continue;
                }
                match self.store.admit_queued(self.weight) {
                    Ok(permit) => {
                        if let Ok(mut held) = self.permit.lock() {
                            *held = Some(permit);
                        }
                        return Ok(());
                    }
                    Err(SessionStorageError::Busy) => {}
                    Err(_) => {
                        return Err(AsrFailure::at(
                            AsrStage::AudioExtraction,
                            AsrFailureReason::Busy,
                        ));
                    }
                }
            }
        })
    }
}

/// Builds the revision the run's transcription makes over `base`.
fn assemble(
    run: &RetranscriptionRun<'_>,
    base: Option<&TranscriptRevision>,
    transcription: &AsrTranscription,
) -> Result<TranscriptRevision, TranscriptBuildError> {
    let number = base
        .map_or(Some(1), |base| base.number().checked_add(1))
        .and_then(NonZeroU32::new)
        .ok_or(TranscriptBuildError::Invalid(
            vsift_domain::TranscriptRevisionError::InvalidAsrRun,
        ))?;
    build_asr_revision(AsrRevisionRequest {
        session_id: &run.spec.session_id,
        source_id: run.source_id,
        source_segment: run.transcribe.source_segment,
        number,
        transcription: transcription.clone(),
        splice: base.map(|base| crate::RevisionSplice {
            base,
            replaced_range: run.transcribe.range,
        }),
    })
}

/// Records `committing`, publishes, and follows the session if it moved.
#[allow(
    clippy::too_many_lines,
    reason = "The commit, rebase and reconciliation order is the contract; keep it in one place"
)]
async fn commit<S, A, R, C, T>(
    run: &RetranscriptionRun<'_>,
    ports: &RetranscriptionPorts<'_, S, A, R, C, T>,
    owner: &mut S::Owner,
    revision: TranscriptRevision,
    transcription: &AsrTranscription,
    operation: &OperationId,
    retries: &mut u32,
) -> Result<TranscriptRevision, AttemptStop>
where
    S: JobStore + CommitLedger + RevisionStore,
    T: RetryTimer,
{
    let store = ports.store;
    let session = &run.spec.session_id;
    let job = &run.spec.job_id;
    let mut expected = run.observed;
    let mut revision = revision;
    let mut base_id = run.base.map(|base| base.id().clone());
    loop {
        let recorded = owner.apply(
            &JobChange::Commit(JobCommit {
                operation_id: operation.clone(),
                observed_generation: expected,
                revision_id: revision.id().clone(),
            }),
            run.now,
        );
        if let Err(error) = recorded {
            if owner.cancel_requested() {
                // Cancellation won the state lock before the commit: nothing
                // is published (a cancel that wins leaves no generation).
                owner
                    .apply(&JobChange::Cancel, run.now)
                    .map_err(|error| AttemptStop::failed(JobRunError::Job(error)))?;
                return Err(AttemptStop::CancelledByRequest);
            }
            return Err(AttemptStop::failed(JobRunError::Job(error)));
        }
        let published = store.publish_revision(session, operation, expected, &revision, run.now);
        let Err(error) = published else {
            // The chain holds the commit; the record update is best effort
            // (recovery reconciles from the chain).
            let _ = owner.apply(&JobChange::Succeed, run.now);
            return Ok(revision);
        };
        // A failure after the pointer moved still committed: the chain,
        // not the error, says whether the operation landed.
        if let Ok(Some(_)) = store.committed_generation(session, operation, expected) {
            let _ = owner.apply(&JobChange::Succeed, run.now);
            return Ok(revision);
        }
        if !matches!(
            error,
            SessionStorageError::StateConflict | SessionStorageError::Busy
        ) {
            return Err(AttemptStop::failed(JobRunError::Storage(error)));
        }
        // The session moved (a renewal or another revision) or its writer
        // was busy: retry within the policy's budget.
        let decision =
            RetryPolicy::R0.decide(FailureCode::Busy, *retries, None, ports.timer.jitter());
        let RetryDecision::RetryAfter(delay) = decision else {
            return Err(AttemptStop::failed(JobRunError::Storage(
                SessionStorageError::Busy,
            )));
        };
        *retries = retries.saturating_add(1);
        ports.timer.sleep(delay).await;
        let head = store
            .head(session, run.now)
            .map_err(|error| AttemptStop::failed(JobRunError::Storage(error)))?;
        let newest_id = head.newest.as_ref().map(|newest| newest.id().clone());
        // The run's own open revision (ADR 0033) is what this commit seals,
        // not a revision that superseded the base.
        let ours = newest_id.as_ref() == Some(revision.id());
        if newest_id != base_id && !ours {
            // Another revision superseded the base. The recognised range is
            // still right only if widening the request over the new newest
            // revision gives the same range; then splice onto it.
            let source = run.transcribe.source_segment.range();
            let range = retranscription_range(head.newest.as_ref(), run.requested, source);
            if range != run.transcribe.range {
                return Err(AttemptStop::failed(JobRunError::Superseded {
                    job: job.clone(),
                }));
            }
            revision = assemble(run, head.newest.as_ref(), transcription)
                .map_err(|error| AttemptStop::failed(JobRunError::Assembly(error)))?;
            base_id = newest_id;
        }
        expected = head.generation;
    }
}

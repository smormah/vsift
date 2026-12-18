//! Recoverable jobs through the engine (P10 PR 2, ADR 0020).
//!
//! Everything decided before audio is decoded runs everywhere: unknown jobs,
//! an operation id that replays its commit (X-02) or conflicts with another
//! request (X-03) before any preflight or hash, and status and cancel of a
//! succeeded job. The opt-in tests decode real speech with `FFmpeg` (on
//! `PATH`) through a host recognizer that can fail once, and show that the
//! same request resumes from its checkpoints to the revision an uninterrupted
//! run commits (X-01), and that a job is resumed and cancelled by its id:
//!
//! `cargo test -p vsift --locked --test engine_jobs -- --ignored`
//!
//! One more opt-in test interrupts a real whisper.cpp run after its first
//! checkpoint (by cancelling it) and resumes it; it also needs
//! `VSIFT_TEST_WHISPER_CLI` and `VSIFT_TEST_WHISPER_MODEL`. So does the one that
//! gives a `prepare` job a language (story Q23), which `P07 local ASR` runs.

use std::{
    env,
    error::Error,
    ffi::OsStr,
    fs,
    future::Future,
    num::NonZeroU16,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use vsift::{
    AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider, AsrProviderBuild, Cancellation,
    CandidatesRange, CandidatesRequest, ChunkTime, Clock, ClockError, CueText, Engine,
    EngineConfig, EngineError, EnginePorts, FailureCode, FrameGetRequest, FrameSelection,
    FrameTarget, HostIsolation, IdentifierGenerationError, IdentifierSource, IngestRequest,
    JobCancelOutcome, JobId, JobMode, JobProgress, JobResumeRequest, JobStartRequest, JobState,
    LanguageChoice, LanguageTag, LocalAsrVerification, LocalAsrVerifier, ManagedRootLocation,
    MediaToolVerification, MediaToolVerifier, OperationId, PendingTranscription, PlannedChunk,
    PrepareStream, ProgressObserver, ProgressStage, ProviderChunkOutput, ProviderSegment,
    ProviderToken, ProviderTokenKind, RecognizerIdentity, RetranscribeRange, RetranscribeRequest,
    RuntimeDependency, SearchRequest, SessionId, SessionRootLocation, Sha256Hex, SpeechPcm,
    SpeechRecognitionError, SpeechRecognizer, TranscriptQuery, UserConfigurationLocation,
};
use vsift_application::{
    AsrCancellation, CommitGuard, JobChange, JobOwner as _, JobRequest, JobSpec, JobStore as _,
    RecognitionScope, RetranscriptionPorts, RetranscriptionRun, RetryTimer, RevisionStore,
    SessionStorageError, SpeechAudioError, SpeechAudioSource, TranscribeRangeRequest, job_id,
    recognition_key, retranscribe_operation_key, retranscribe_request_digest,
    retranscription_range, run_retranscription, whole_file_source_segment,
};
use vsift_domain::{ChunkPlan, Jitter, MediaTime, TimeRange, TranscriptRevision};
use vsift_infrastructure::FilesystemSessionStore;

type TestResult = Result<(), Box<dyn Error>>;
type Built<T> = Result<T, Box<dyn Error>>;

const OWNED_PREFIX: &str = "vsift-engine-jobs-test-";
const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const PLACEHOLDER_SOURCE: &[u8] = b"\0\0\0\x18ftypisomengine-jobs-source";
const FIXED_SESSION: &str = "ses_0123456789abcdef0123456789abcdef";
const OPERATION: &str = "op_0123456789abcdef0123456789abcdef";
const SECOND: u64 = 1_000_000;

static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

struct OwnedRoot(PathBuf);

impl OwnedRoot {
    fn new() -> Built<Self> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let sequence = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "{OWNED_PREFIX}{}-{stamp}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }

    fn path(&self, child: &str) -> PathBuf {
        self.0.join(child)
    }
}

impl Drop for OwnedRoot {
    fn drop(&mut self) {
        if self
            .0
            .file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|name| name.starts_with(OWNED_PREFIX))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// The same session identity in every harness, so revisions of separate
/// roots can be compared whole.
struct FixedIdentifiers(AtomicU64);

impl IdentifierSource for FixedIdentifiers {
    fn session_id(&self) -> Result<SessionId, IdentifierGenerationError> {
        SessionId::parse(FIXED_SESSION).map_err(|_| IdentifierGenerationError::NonCanonical)
    }

    fn operation_id(&self) -> Result<OperationId, IdentifierGenerationError> {
        let next = self.0.fetch_add(1, Ordering::SeqCst);
        OperationId::parse(format!("op_{next:032x}"))
            .map_err(|_| IdentifierGenerationError::NonCanonical)
    }
}

/// The operating-system clock.
struct Wall;

impl Clock for Wall {
    fn now_unix_seconds(&self) -> Result<u64, ClockError> {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .map_err(|_| ClockError::BeforeUnixEpoch)
    }
}

fn identity() -> Result<RecognizerIdentity, SpeechRecognitionError> {
    let digest = Sha256Hex::parse(DIGEST).map_err(|_| SpeechRecognitionError::Io)?;
    Ok(RecognizerIdentity {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, digest.clone()),
        model: AsrModel::new(AsrModelProfile::Base, digest),
        decoding: AsrDecodingProfile::R0V1,
        threads: NonZeroU16::MIN,
        prompt_terms: None,
        given_language: None,
    })
}

/// One segment per chunk, placed inside every window whatever its length.
fn words(chunk: &PlannedChunk) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
    let text = format!("words of chunk {}", chunk.index());
    let text = CueText::new(text.clone(), text).map_err(|_| SpeechRecognitionError::Io)?;
    let third = chunk.window().duration_micros() / 3_000;
    let start = if chunk.index() == 0 { 10_000 } else { 6_000 }.min(third);
    let length = 2_000.min(third);
    Ok(ProviderChunkOutput {
        language: LanguageTag::parse("en").ok(),
        segments: vec![ProviderSegment {
            start: ChunkTime::from_millis(start).ok_or(SpeechRecognitionError::Io)?,
            end: ChunkTime::from_millis(start + length).ok_or(SpeechRecognitionError::Io)?,
            text: Some(text),
            tokens: vec![ProviderToken {
                kind: ProviderTokenKind::Text,
                probability: 0.1 + f64::from(chunk.index()) / 7.0,
            }],
        }],
    })
}

/// A deterministic host recognizer that counts calls and can fail once at
/// one chunk with a deadline.
#[derive(Clone)]
struct Recognizer {
    recognitions: Arc<AtomicUsize>,
    fail_once_at: Arc<AtomicU64>,
    decoding: AsrDecodingProfile,
}

impl Default for Recognizer {
    fn default() -> Self {
        Self::failing_once_at(Self::NEVER)
    }
}

impl Recognizer {
    const NEVER: u64 = u64::MAX;

    fn failing_once_at(chunk: u64) -> Self {
        Self {
            recognitions: Arc::new(AtomicUsize::new(0)),
            fail_once_at: Arc::new(AtomicU64::new(chunk)),
            decoding: AsrDecodingProfile::R0V1,
        }
    }

    /// The same recogniser, saying it decodes with `decoding`.
    const fn decoding_with(mut self, decoding: AsrDecodingProfile) -> Self {
        self.decoding = decoding;
        self
    }

    fn calls(&self) -> usize {
        self.recognitions.load(Ordering::SeqCst)
    }
}

impl SpeechRecognizer for Recognizer {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        std::future::ready(identity().map(|identity| RecognizerIdentity {
            decoding: self.decoding,
            ..identity
        }))
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        self.recognitions.fetch_add(1, Ordering::SeqCst);
        let fails = self
            .fail_once_at
            .compare_exchange(
                u64::from(chunk.index()),
                Self::NEVER,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok();
        std::future::ready(if fails {
            Err(SpeechRecognitionError::Deadline)
        } else {
            words(chunk)
        })
    }
}

#[derive(Clone, Default)]
struct CountingVerifier(Arc<AtomicUsize>);

impl LocalAsrVerifier for CountingVerifier {
    fn verify(&self) -> impl Future<Output = LocalAsrVerification> + Send {
        self.0.fetch_add(1, Ordering::SeqCst);
        std::future::ready(LocalAsrVerification::Verified)
    }
}

#[derive(Clone)]
struct PassingMediaTools;

impl MediaToolVerifier for PassingMediaTools {
    fn verify(&self) -> impl Future<Output = MediaToolVerification> + Send {
        std::future::ready(MediaToolVerification::Verified)
    }
}

struct Harness {
    recognizer: Recognizer,
    verifier: CountingVerifier,
    // Last: fields drop in order, and on Windows a folder something still
    // holds open cannot be removed (#423).
    root: OwnedRoot,
}

impl Harness {
    fn new(recognizer: Recognizer) -> Built<Self> {
        Ok(Self {
            recognizer,
            verifier: CountingVerifier::default(),
            root: OwnedRoot::new()?,
        })
    }

    fn engine(&self) -> Engine {
        self.engine_with(self.recognizer.clone())
    }

    /// An engine over the same root with another recogniser, as after an
    /// upgrade that changed what the recogniser is.
    fn engine_with(&self, recognizer: Recognizer) -> Engine {
        Engine::new(
            EngineConfig {
                session_root: SessionRootLocation::Explicit(self.root.path("sessions")),
                user_configuration: UserConfigurationLocation::Explicit(self.root.path("config")),
                managed_root: ManagedRootLocation::Explicit(self.root.path("managed")),
                host_isolation: HostIsolation::ProcessOnly,
            },
            EnginePorts::new(Wall, FixedIdentifiers(AtomicU64::new(1)))
                .with_media_tool_verifier(PassingMediaTools)
                .with_speech_recognizer(recognizer, self.verifier.clone()),
        )
    }

    fn store(&self) -> Built<FilesystemSessionStore> {
        Ok(FilesystemSessionStore::open_existing(
            self.root.path("sessions"),
        )?)
    }

    /// Plain files registered as the media tools: resolvable, never runnable.
    fn stand_in_tools(&self, engine: &Engine) -> TestResult {
        for (dependency, name) in [
            (RuntimeDependency::Ffmpeg, "ffmpeg-stand-in.exe"),
            (RuntimeDependency::Ffprobe, "ffprobe-stand-in.exe"),
        ] {
            let path = self.root.path(name);
            fs::write(&path, b"not a program")?;
            engine.configure_executable(dependency, &path)?;
        }
        Ok(())
    }

    async fn session(&self, engine: &Engine, source: PathBuf) -> Built<SessionId> {
        Ok(engine
            .ingest(IngestRequest {
                source,
                transcript: None,
                cancellation: Cancellation::new(),
                durability: vsift::DurabilityRequirement::Ephemeral,
            })
            .await?
            .session
            .session_id)
    }
}

/// A retranscription's job request, recognising with the whole root.
fn retranscription(range: Option<TimeRange>) -> JobRequest {
    JobRequest::Retranscribe {
        range,
        share: vsift_domain::RecognitionShare::Whole,
        terms: None,
        language: LanguageChoice::Unsaid,
    }
}

fn request(
    session: &SessionId,
    range: Option<(u64, u64)>,
    operation_id: Option<&OperationId>,
) -> RetranscribeRequest {
    RetranscribeRequest {
        session: session.clone(),
        range: range.map(|(from_micros, to_micros)| RetranscribeRange {
            from_micros,
            to_micros,
        }),
        operation_id: operation_id.cloned(),
        cancellation: Cancellation::new(),
        progress: ProgressObserver::none(),
        admission: vsift::AdmissionWait::Immediate,
        publication: vsift::RetranscribePublication::AtTheSeal,
        share: vsift::RecognitionShare::Whole,
        seed: None,
        terms: None,
        language: LanguageChoice::Unsaid,
    }
}

/// An observer that records every progress observation (P11).
fn recording_observer() -> (ProgressObserver, Arc<Mutex<Vec<JobProgress>>>) {
    let seen: Arc<Mutex<Vec<JobProgress>>> = Arc::default();
    let recorder = Arc::clone(&seen);
    let observer = ProgressObserver::new(move |progress| {
        if let Ok(mut seen) = recorder.lock() {
            seen.push(progress.clone());
        }
    });
    (observer, seen)
}

// ------------------------------------------------ everywhere, before decoding

#[tokio::test]
async fn unknown_jobs_are_not_found() -> TestResult {
    let harness = Harness::new(Recognizer::default())?;
    let engine = harness.engine();
    let job = JobId::parse("job_0123456789abcdef0123456789abcdef")?;
    for error in [
        engine.job_status(&job).err(),
        engine.job_cancel(&job).err(),
        engine
            .job_resume(JobResumeRequest {
                job: job.clone(),
                cancellation: Cancellation::new(),
                progress: ProgressObserver::none(),
                admission: vsift::AdmissionWait::Immediate,
                publication: vsift::RetranscribePublication::AtTheSeal,
            })
            .await
            .err(),
    ] {
        let error = error.ok_or("an unknown job was found")?;
        assert!(matches!(error, EngineError::JobNotFound), "{error:?}");
        assert_eq!(error.failure_code(), FailureCode::InvalidArgument);
    }
    Ok(())
}

struct Never;

impl AsrCancellation for Never {
    fn is_cancelled(&self) -> bool {
        false
    }
}

struct Instant0;

impl RetryTimer for Instant0 {
    fn jitter(&self) -> Jitter {
        Jitter::NONE
    }

    fn sleep(&self, _delay: Duration) -> impl Future<Output = ()> + Send {
        std::future::ready(())
    }
}

struct Unchanged;

impl CommitGuard for Unchanged {
    fn verify(&mut self) -> Result<(), SessionStorageError> {
        Ok(())
    }
}

/// Speech in every chunk.
struct Audio;

impl SpeechAudioSource for Audio {
    fn speech_pcm(
        &self,
        chunk: &PlannedChunk,
    ) -> impl Future<Output = Result<SpeechPcm, SpeechAudioError>> + Send {
        let samples = usize::try_from(chunk.window().duration_micros() / 1_000 * 16).unwrap_or(0);
        std::future::ready(Ok(SpeechPcm {
            actual_start: chunk.window().start(),
            samples: vec![3_000; samples],
        }))
    }
}

/// Commits a retranscription of `range` with the application use case and
/// fake audio, as a request with `operation` would, without the engine's
/// preflights; returns its job and revision.
async fn committed_through_the_use_case(
    store: &FilesystemSessionStore,
    session: &SessionId,
    range: Option<TimeRange>,
    operation: &OperationId,
) -> Built<(JobId, TranscriptRevision)> {
    committed_watched(
        store,
        session,
        range,
        operation,
        &vsift_application::NoProgress,
        &Instant0,
    )
    .await
}

/// [`committed_through_the_use_case`], reporting to `progress` and waiting on
/// `timer`.
async fn committed_watched<T: RetryTimer>(
    store: &FilesystemSessionStore,
    session: &SessionId,
    range: Option<TimeRange>,
    operation: &OperationId,
    progress: &dyn vsift_application::ProgressSink,
    timer: &T,
) -> Built<(JobId, TranscriptRevision)> {
    let now = Wall.now_unix_seconds()?;
    let status = store.session_status(session)?;
    let segment =
        whole_file_source_segment(status.source_id(), MediaTime::from_micros(60 * SECOND))?;
    let head = store.head(session, now)?;
    let replaced = retranscription_range(head.newest.as_ref(), range, segment.range());
    let identity = identity().map_err(|_| "no identity")?;
    let key = recognition_key(&RecognitionScope {
        session_id: session,
        source_id: status.source_id(),
        audio_stream: 1,
        replaced_range: replaced,
        plan: ChunkPlan::R0,
        recognizer: &identity,
        verification: None,
    })?;
    let operation_key =
        retranscribe_operation_key(&key, head.newest.as_ref().map(TranscriptRevision::id))?;
    let spec = JobSpec {
        session_id: session.clone(),
        job_id: job_id(session, &operation_key)?,
        request_digest: retranscribe_request_digest(session, range, None, LanguageChoice::Unsaid)?,
        operation_key,
        recognition_key: key,
        request: retranscription(range),
        planned_chunks: None,
    };
    let outcome = run_retranscription(
        RetranscriptionRun {
            spec: &spec,
            operation_id: Some(operation),
            transcribe: TranscribeRangeRequest {
                source_segment: &segment,
                range: replaced,
                plan: ChunkPlan::R0,
                audio_stream: 1,
                expected: &identity,
            },
            source_id: status.source_id(),
            requested: range,
            base: head.newest.as_ref(),
            observed: head.generation,
            now,
            admission: vsift_domain::AdmissionWait::Immediate,
            weight: identity.threads,
        },
        RetranscriptionPorts {
            store,
            audio: &Audio,
            recognizer: &Recognizer::default(),
            cancellation: &Never,
            timer,
            classify: |_| FailureCode::Internal,
            progress,
            publication: vsift_application::Publication::AtTheSeal,
            stopwatch: &vsift_application::StoppedStopwatch,
            seed: None,
        },
        &mut Unchanged,
    )
    .await?;
    Ok((outcome.report.job_id, outcome.revision))
}

/// Sleeps for real, so a wait on the store's locks can end.
struct Sleeping;

impl RetryTimer for Sleeping {
    fn jitter(&self) -> Jitter {
        Jitter::NONE
    }

    fn sleep(&self, delay: Duration) -> impl Future<Output = ()> + Send {
        tokio::time::sleep(delay)
    }
}

/// Tells the test when the run says it waits for queued work.
#[derive(Default)]
struct QueuedWaitSeen(tokio::sync::Notify, AtomicUsize);

impl vsift_application::ProgressSink for QueuedWaitSeen {
    fn report(&self, _update: vsift::ProgressUpdate) {}

    fn queued_work_waiting(&self, _weight: NonZeroU16) {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.notify_one();
    }
}

/// A transcription of `session` on its own task and store, reporting to `seen`
/// and waiting for real.
fn transcribing(
    harness: &Harness,
    session: &SessionId,
    seen: &Arc<QueuedWaitSeen>,
) -> Built<tokio::task::JoinHandle<Result<(JobId, TranscriptRevision), String>>> {
    let store = harness.store()?;
    let session = session.clone();
    let seen = Arc::clone(seen);
    Ok(tokio::spawn(async move {
        let operation = OperationId::parse(OPERATION).map_err(|error| error.to_string())?;
        committed_watched(&store, &session, None, &operation, seen.as_ref(), &Sleeping)
            .await
            .map_err(|error| error.to_string())
    }))
}

/// ADR 0033 section 6, on the real store: a transcription that finds the
/// root's capacity held by queued work says at once that it waits for it,
/// demands it (so the queued work gives it back at its next chunk boundary),
/// and commits once the capacity is given back, instead of waiting in the
/// dark inside the store or being refused.
#[tokio::test]
async fn a_transcription_says_it_waits_for_queued_work_then_commits() -> TestResult {
    let harness = Harness::new(Recognizer::default())?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let source = harness.root.path("placeholder.mp4");
    fs::write(&source, PLACEHOLDER_SOURCE)?;
    let session = harness.session(&engine, source).await?;
    let store = harness.store()?;
    let queued = store.try_admit_queued(vsift_infrastructure::DEFAULT_ADMISSION_CAPACITY)?;

    let seen = Arc::new(QueuedWaitSeen::default());
    let run = transcribing(&harness, &session, &seen)?;
    tokio::time::timeout(Duration::from_secs(10), seen.0.notified())
        .await
        .map_err(|_| "the run never said it waits for queued work")?;
    assert!(
        store.capacity_demanded(),
        "the run does not demand capacity"
    );
    assert!(!run.is_finished(), "admitted while queued work held it");
    drop(queued);
    let (_job, revision) = tokio::time::timeout(Duration::from_secs(30), run).await???;
    assert_eq!(revision.number(), 1);
    assert_eq!(seen.1.load(Ordering::SeqCst), 1);
    assert!(!store.capacity_demanded());
    Ok(())
}

/// ADR 0033 section 6, the note of 2026-12-22, on the real store: queued work
/// looks for waiting callers by taking the demand lock exclusively for an
/// instant. A transcription that asks for the capacity at that instant still
/// waits for the queued work, says so, records its demand at a later poll and
/// commits. The test holds the look from before the run starts, so the two meet
/// every time. Before the correction the run took the unrecorded demand for
/// "no queued work holds the capacity" and was refused as busy at once.
#[tokio::test]
async fn a_transcription_that_meets_the_queued_works_look_still_waits() -> TestResult {
    let harness = Harness::new(Recognizer::default())?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let source = harness.root.path("placeholder.mp4");
    fs::write(&source, PLACEHOLDER_SOURCE)?;
    let session = harness.session(&engine, source).await?;
    let store = harness.store()?;
    let queued = store.try_admit_queued(vsift_infrastructure::DEFAULT_ADMISSION_CAPACITY)?;
    let queued_works_look = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(
            harness
                .root
                .path("sessions")
                .join("coordination")
                .join("admission-demand.lock"),
        )?;
    queued_works_look.try_lock()?;

    let seen = Arc::new(QueuedWaitSeen::default());
    let mut run = transcribing(&harness, &session, &seen)?;
    tokio::select! {
        () = seen.0.notified() => {}
        ended = &mut run => {
            return Err(format!("the run ended instead of waiting: {:?}", ended?.err()).into());
        }
        () = tokio::time::sleep(Duration::from_secs(10)) => {
            return Err("the run never said it waits for queued work".into());
        }
    }
    queued_works_look.unlock()?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !store.capacity_demanded() {
        if Instant::now() > deadline {
            return Err("the run never demanded the capacity".into());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!run.is_finished(), "admitted while queued work held it");
    drop(queued);
    let (_job, revision) = tokio::time::timeout(Duration::from_secs(30), run).await???;
    assert_eq!(revision.number(), 1);
    assert_eq!(seen.1.load(Ordering::SeqCst), 1);
    assert!(!store.capacity_demanded());
    Ok(())
}

/// A host recognizer that holds its first chunk until the test releases it,
/// so a transcription is running, and holding its admission, for as long as
/// the test needs (#370). Its identity asks for four recognizer threads, the
/// weight a recognition takes on a desktop root of four units on any machine
/// with four threads or more.
#[derive(Clone)]
struct HeldRecognizer {
    entered: Arc<tokio::sync::Notify>,
    release: Arc<tokio::sync::Notify>,
    released: Arc<std::sync::atomic::AtomicBool>,
}

impl HeldRecognizer {
    fn new() -> Self {
        Self {
            entered: Arc::new(tokio::sync::Notify::new()),
            release: Arc::new(tokio::sync::Notify::new()),
            released: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    fn identity() -> Result<RecognizerIdentity, SpeechRecognitionError> {
        let mut identity = identity()?;
        identity.threads = NonZeroU16::new(4).ok_or(SpeechRecognitionError::Io)?;
        Ok(identity)
    }

    fn release(&self) {
        self.released.store(true, Ordering::SeqCst);
        self.release.notify_one();
    }
}

impl SpeechRecognizer for HeldRecognizer {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        std::future::ready(Self::identity())
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        let output = words(chunk);
        let held = self.clone();
        async move {
            if !held.released.load(Ordering::SeqCst) {
                held.entered.notify_one();
                held.release.notified().await;
            }
            output
        }
    }
}

/// A different session identity from [`FixedIdentifiers`], for a second
/// session in the same root.
struct OtherIdentifiers(AtomicU64);

impl IdentifierSource for OtherIdentifiers {
    fn session_id(&self) -> Result<SessionId, IdentifierGenerationError> {
        SessionId::parse("ses_fedcba9876543210fedcba9876543210")
            .map_err(|_| IdentifierGenerationError::NonCanonical)
    }

    fn operation_id(&self) -> Result<OperationId, IdentifierGenerationError> {
        let next = self.0.fetch_add(1, Ordering::SeqCst);
        OperationId::parse(format!("op_f{next:031x}"))
            .map_err(|_| IdentifierGenerationError::NonCanonical)
    }
}

impl Harness {
    /// A second engine on the same root that opens another session.
    fn other_engine(&self) -> Engine {
        Engine::new(
            EngineConfig {
                session_root: SessionRootLocation::Explicit(self.root.path("sessions")),
                user_configuration: UserConfigurationLocation::Explicit(self.root.path("config")),
                managed_root: ManagedRootLocation::Explicit(self.root.path("managed")),
                host_isolation: HostIsolation::ProcessOnly,
            },
            EnginePorts::new(Wall, OtherIdentifiers(AtomicU64::new(1)))
                .with_media_tool_verifier(PassingMediaTools),
        )
    }
}

/// The #370 answer: `BUSY`, naming the session and its running job, with
/// the live-job retry hint.
fn names_the_job(refused: Option<EngineError>, session: &SessionId, job: &JobId) -> TestResult {
    let refused = refused.ok_or("a media call was admitted during the transcription")?;
    assert_eq!(
        refused,
        EngineError::TranscriptionRunning {
            session: session.clone(),
            job: job.clone(),
        }
    );
    assert_eq!(refused.failure_code(), FailureCode::Busy);
    assert_eq!(refused.affected_session(), Some(session));
    assert_eq!(refused.affected_job(), Some(job));
    assert_eq!(refused.retry_after_ms(), Some(2_000));
    Ok(())
}

fn frame_at_start(session: &SessionId) -> FrameGetRequest {
    FrameGetRequest {
        session: session.clone(),
        target: FrameTarget::At {
            at_micros: 0,
            selection: FrameSelection::AtOrAfter,
            tolerance_micros: None,
        },
        cancellation: Cancellation::new(),
    }
}

fn first_minute(session: &SessionId) -> CandidatesRequest {
    CandidatesRequest {
        session: session.clone(),
        range: CandidatesRange {
            from_micros: 0,
            to_micros: 60 * SECOND,
        },
        limit: None,
        cursor: None,
        omission: vsift::CandidateOmission::Nothing,
        cancellation: Cancellation::new(),
    }
}

/// #370, the decided behaviour: frames are not read while a transcription of
/// the session runs, and the answer says why.
///
/// Reading a frame during a transcription would be safe for the data (both
/// take a shared hold on the session and the frame's commit merges onto any
/// generation the transcription writes), but the recognition holds its four
/// recognizer threads of the desktop root's four admission units for its
/// whole run, so a frame (one unit for its probe and one for its extraction)
/// or a window of visual analysis (two) cannot be admitted until it ends.
/// Letting them through needs a capacity design (a unit the recognizer
/// leaves, or one reserved for evidence), which this change does not make.
///
/// While the transcription is held running: `frame get` and `candidates` of
/// the same session fail `BUSY` as `TranscriptionRunning`, naming the
/// session and the running job; the same call for another session of the
/// root is the plain contention `BUSY` (nothing names a job it does not
/// own). Once the transcription has committed, the same `frame get` is
/// admitted and goes on to run the (stand-in) media tools.
#[tokio::test]
async fn a_frame_during_a_transcription_of_its_session_is_busy_and_names_the_job() -> TestResult {
    let harness = Harness::new(Recognizer::default())?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let source = harness.root.path("original.mp4");
    fs::write(&source, PLACEHOLDER_SOURCE)?;
    let session = harness.session(&engine, source.clone()).await?;
    let other_engine = harness.other_engine();
    let other = harness.session(&other_engine, source).await?;
    assert_ne!(other, session);

    let store = harness.store()?;
    let recognizer = HeldRecognizer::new();
    let identity = HeldRecognizer::identity().map_err(|_| "no identity")?;
    let now = Wall.now_unix_seconds()?;
    let status = store.session_status(&session)?;
    let segment =
        whole_file_source_segment(status.source_id(), MediaTime::from_micros(60 * SECOND))?;
    let head = store.head(&session, now)?;
    let replaced = retranscription_range(head.newest.as_ref(), None, segment.range());
    let key = recognition_key(&RecognitionScope {
        session_id: &session,
        source_id: status.source_id(),
        audio_stream: 1,
        replaced_range: replaced,
        plan: ChunkPlan::R0,
        recognizer: &identity,
        verification: None,
    })?;
    let operation_key =
        retranscribe_operation_key(&key, head.newest.as_ref().map(TranscriptRevision::id))?;
    let spec = JobSpec {
        session_id: session.clone(),
        job_id: job_id(&session, &operation_key)?,
        request_digest: retranscribe_request_digest(&session, None, None, LanguageChoice::Unsaid)?,
        operation_key,
        recognition_key: key,
        request: retranscription(None),
        planned_chunks: None,
    };
    let operation = OperationId::parse(OPERATION)?;
    let mut unchanged = Unchanged;
    let transcription = run_retranscription(
        RetranscriptionRun {
            spec: &spec,
            operation_id: Some(&operation),
            transcribe: TranscribeRangeRequest {
                source_segment: &segment,
                range: replaced,
                plan: ChunkPlan::R0,
                audio_stream: 1,
                expected: &identity,
            },
            source_id: status.source_id(),
            requested: None,
            base: head.newest.as_ref(),
            observed: head.generation,
            now,
            admission: vsift_domain::AdmissionWait::Immediate,
            weight: identity.threads,
        },
        RetranscriptionPorts {
            store: &store,
            audio: &Audio,
            recognizer: &recognizer,
            cancellation: &Never,
            timer: &Instant0,
            classify: |_| FailureCode::Internal,
            progress: &vsift_application::NoProgress,
            publication: vsift_application::Publication::AtTheSeal,
            stopwatch: &vsift_application::StoppedStopwatch,
            seed: None,
        },
        &mut unchanged,
    );
    let during = async {
        recognizer.entered.notified().await;
        let frame = engine.frame_get(frame_at_start(&session)).await;
        let candidates = engine.candidates(first_minute(&session)).await;
        let elsewhere = other_engine.frame_get(frame_at_start(&other)).await;
        recognizer.release();
        (frame, candidates, elsewhere)
    };
    let (committed, (frame, candidates, elsewhere)) = tokio::join!(transcription, during);
    committed?;

    names_the_job(frame.err(), &session, &spec.job_id)?;
    names_the_job(candidates.err(), &session, &spec.job_id)?;
    let elsewhere = elsewhere
        .err()
        .ok_or("another session's frame was admitted during the transcription")?;
    assert_eq!(elsewhere.failure_code(), FailureCode::Busy);
    assert!(
        !matches!(elsewhere, EngineError::TranscriptionRunning { .. }),
        "{elsewhere:?}"
    );

    // The transcription has ended: the frame is admitted and reaches the
    // stand-in tools, which cannot run.
    let after = engine
        .frame_get(frame_at_start(&session))
        .await
        .err()
        .ok_or("the stand-in tools extracted a frame")?;
    assert_ne!(after.failure_code(), FailureCode::Busy, "{after:?}");
    Ok(())
}

/// How the job of the session in the #517 tests stands when it is read.
#[derive(Clone, Copy)]
enum JobAtRead {
    /// A process owns it and has started its attempt.
    Running,
    /// Recorded, never started, no owner.
    Queued,
    /// Recorded in the root's queue, and held by the runner that waits for
    /// its turn: still `queued`, with an owner.
    QueuedWithRunner,
    /// Its attempt stopped before it committed; no owner.
    Interrupted,
    /// It failed for good: nothing will publish a transcript.
    Failed,
}

/// #517: a read of a session with no transcript while a transcription job of
/// it stands in `at`. Returns what `transcript get` and `search` answered, and
/// the job.
async fn reads_with_a_job_at(at: JobAtRead) -> Built<(EngineError, EngineError, SessionId, JobId)> {
    let harness = Harness::new(Recognizer::default())?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let source = harness.root.path("original.mp4");
    fs::write(&source, PLACEHOLDER_SOURCE)?;
    let session = harness.session(&engine, source).await?;

    let store = harness.store()?;
    let identity = HeldRecognizer::identity().map_err(|_| "no identity")?;
    let now = Wall.now_unix_seconds()?;
    let status = store.session_status(&session)?;
    let segment =
        whole_file_source_segment(status.source_id(), MediaTime::from_micros(60 * SECOND))?;
    let head = store.head(&session, now)?;
    let replaced = retranscription_range(head.newest.as_ref(), None, segment.range());
    let key = recognition_key(&RecognitionScope {
        session_id: &session,
        source_id: status.source_id(),
        audio_stream: 1,
        replaced_range: replaced,
        plan: ChunkPlan::R0,
        recognizer: &identity,
        verification: None,
    })?;
    let operation_key =
        retranscribe_operation_key(&key, head.newest.as_ref().map(TranscriptRevision::id))?;
    let spec = JobSpec {
        session_id: session.clone(),
        job_id: job_id(&session, &operation_key)?,
        request_digest: retranscribe_request_digest(&session, None, None, LanguageChoice::Unsaid)?,
        operation_key,
        recognition_key: key,
        request: retranscription(None),
        planned_chunks: None,
    };
    let (mut owner, _) = store.open_or_create(&spec, now)?;
    // `Running` keeps its owner for the reads; the others release it.
    match at {
        JobAtRead::Running => owner.apply(&JobChange::Start, now)?,
        JobAtRead::Queued | JobAtRead::QueuedWithRunner => {}
        JobAtRead::Interrupted => {
            owner.apply(&JobChange::Start, now)?;
            owner.apply(&JobChange::Interrupt(None), now)?;
        }
        JobAtRead::Failed => {
            owner.apply(&JobChange::Start, now)?;
            owner.apply(&JobChange::Fail(None), now)?;
        }
    }
    if !matches!(at, JobAtRead::Running | JobAtRead::QueuedWithRunner) {
        drop(owner);
    }

    let transcript = engine
        .transcript(TranscriptQuery {
            session: session.clone(),
            revision: None,
            from_micros: 0,
            to_micros: 60 * SECOND,
            limit: None,
            cursor: None,
            since: None,
        })
        .err()
        .ok_or("a transcript was read from a session with none")?;
    let search = engine
        .search(SearchRequest {
            session: session.clone(),
            query: "words".to_owned(),
            revision: None,
            range: None,
            limit: None,
            cursor: None,
            since: None,
            speaker: None,
        })
        .err()
        .ok_or("a search found a transcript in a session with none")?;
    Ok((transcript, search, session, spec.job_id))
}

/// #517, Q24 (#724): with a transcription running, the read of a session with
/// no transcript yet names the job and answers `BUSY` with the retry hint
/// (the one deliberate change of a published v1 code, L-127); through `0.4.1`
/// it kept the code of the plain answer, `INVALID_ARGUMENT`.
#[tokio::test]
async fn a_read_with_no_transcript_names_the_running_job() -> TestResult {
    let (transcript, search, session, job) = reads_with_a_job_at(JobAtRead::Running).await?;
    for refused in [transcript, search] {
        assert_eq!(
            refused,
            EngineError::TranscriptPending {
                session: session.clone(),
                job: job.clone(),
                progress: PendingTranscription::Running,
            }
        );
        assert_eq!(refused.failure_code(), FailureCode::Busy);
        assert_eq!(
            refused.retry_after_ms(),
            Some(vsift::TRANSCRIPT_PENDING_RETRY_AFTER_MS)
        );
        assert_eq!(refused.affected_session(), Some(&session));
        assert_eq!(refused.affected_job(), Some(&job));
    }
    Ok(())
}

/// #517, Q24: a recorded job that has not started is reported as waiting, and
/// answers `BUSY` as a running one does.
#[tokio::test]
async fn a_read_with_no_transcript_names_the_queued_job() -> TestResult {
    let (transcript, search, session, job) = reads_with_a_job_at(JobAtRead::Queued).await?;
    for refused in [transcript, search] {
        assert_eq!(
            refused,
            EngineError::TranscriptPending {
                session: session.clone(),
                job: job.clone(),
                progress: PendingTranscription::Queued,
            }
        );
        assert_eq!(refused.failure_code(), FailureCode::Busy);
        assert_eq!(
            refused.retry_after_ms(),
            Some(vsift::TRANSCRIPT_PENDING_RETRY_AFTER_MS)
        );
    }
    Ok(())
}

/// #517: a job in the root's queue that its runner holds is still waiting,
/// not running.
#[tokio::test]
async fn a_read_with_no_transcript_names_a_job_waiting_with_its_runner_as_queued() -> TestResult {
    let (transcript, search, session, job) =
        reads_with_a_job_at(JobAtRead::QueuedWithRunner).await?;
    for refused in [transcript, search] {
        assert_eq!(
            refused,
            EngineError::TranscriptPending {
                session: session.clone(),
                job: job.clone(),
                progress: PendingTranscription::Queued,
            }
        );
    }
    Ok(())
}

/// #517, Q24: an interrupted job is named as one `job resume` continues, and
/// keeps `INVALID_ARGUMENT` with no retry hint: waiting does not help it.
#[tokio::test]
async fn a_read_with_no_transcript_names_the_interrupted_job() -> TestResult {
    let (transcript, search, session, job) = reads_with_a_job_at(JobAtRead::Interrupted).await?;
    for refused in [transcript, search] {
        assert_eq!(
            refused,
            EngineError::TranscriptPending {
                session: session.clone(),
                job: job.clone(),
                progress: PendingTranscription::Interrupted,
            }
        );
        assert_eq!(refused.failure_code(), FailureCode::InvalidArgument);
        assert_eq!(refused.retry_after_ms(), None);
    }
    Ok(())
}

/// #517: a job that failed for good will publish nothing, so the plain answer
/// stays and may point at a new transcription.
#[tokio::test]
async fn a_read_with_no_transcript_ignores_a_job_that_failed() -> TestResult {
    let (transcript, search, _, _) = reads_with_a_job_at(JobAtRead::Failed).await?;
    assert_eq!(transcript, EngineError::TranscriptUnavailable);
    assert_eq!(search, EngineError::TranscriptUnavailable);
    Ok(())
}

/// X-02 and X-03 through the engine: a retry with the operation id of a
/// committed job returns that commit before any preflight, hash or
/// recognition, with no new generation; the same id with another range is
/// `IDEMPOTENCY_CONFLICT` and changes nothing. The job reports its revision,
/// and cancelling it is too late.
#[tokio::test]
async fn a_committed_operation_is_replayed_before_any_check_or_hash() -> TestResult {
    let harness = Harness::new(Recognizer::default())?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let source = harness.root.path("placeholder.mp4");
    fs::write(&source, PLACEHOLDER_SOURCE)?;
    let session = harness.session(&engine, source).await?;
    let operation = OperationId::parse(OPERATION)?;
    let range = Some(TimeRange::new(
        MediaTime::from_micros(0),
        MediaTime::from_micros(20 * SECOND),
    )?);
    let (job, revision) =
        committed_through_the_use_case(&harness.store()?, &session, range, &operation).await?;
    let before = engine.session_status(&session)?.generation();

    let (observer, seen) = recording_observer();
    let replayed = engine
        .retranscribe(RetranscribeRequest {
            progress: observer,
            ..request(&session, Some((0, 20 * SECOND)), Some(&operation))
        })
        .await?;
    assert!(replayed.job().replayed());
    // A replay does no work, so it reports no progress.
    assert!(seen.lock().map_err(|_| "poisoned")?.is_empty());
    assert_eq!(replayed.job().job_id(), &job);
    assert_eq!(replayed.job().operation_id(), &operation);
    assert_eq!(replayed.revision(), &revision);
    assert_eq!(engine.session_status(&session)?.generation(), before);
    assert_eq!(harness.recognizer.calls(), 0);
    assert_eq!(harness.verifier.0.load(Ordering::SeqCst), 0);

    let conflict = engine
        .retranscribe(request(&session, Some((0, 10 * SECOND)), Some(&operation)))
        .await
        .err()
        .ok_or("a reused operation id ran another request")?;
    assert_eq!(
        conflict,
        EngineError::IdempotencyConflict { job: job.clone() }
    );
    assert_eq!(conflict.failure_code(), FailureCode::IdempotencyConflict);
    assert_eq!(conflict.affected_job(), Some(&job));
    assert_eq!(conflict.retry_after_ms(), None);
    assert_eq!(engine.session_status(&session)?.generation(), before);
    assert_eq!(harness.verifier.0.load(Ordering::SeqCst), 0);

    let status = engine.job_status(&job)?;
    assert_eq!(status.state(), JobState::Succeeded);
    assert_eq!(status.session_id(), &session);
    assert_eq!(status.revision_id(), Some(revision.id()));
    assert_eq!(status.operation_ids(), &[operation]);
    assert!(!status.live());
    assert_eq!(
        engine.job_cancel(&job)?.outcome(),
        JobCancelOutcome::TooLate(JobState::Succeeded)
    );
    assert!(matches!(
        engine
            .job_resume(JobResumeRequest {
                job: job.clone(),
                cancellation: Cancellation::new(),
                progress: ProgressObserver::none(),
                admission: vsift::AdmissionWait::Immediate,
                publication: vsift::RetranscribePublication::AtTheSeal,
            })
            .await,
        Err(EngineError::JobNotResumable {
            state: JobState::Succeeded,
            ..
        })
    ));
    Ok(())
}

// ---------------------------------------------------- opt-in: real decoding

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/corpus/generated")
        .join(name)
}

/// A clip of several R0 chunks, looping a committed speech fixture without
/// re-encoding it.
fn looped_clip(root: &OwnedRoot, name: &str, loops: u32) -> Built<PathBuf> {
    let clip = root.path("looped.mp4");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-n",
            "-stream_loop",
            &loops.to_string(),
            "-i",
        ])
        .arg(fixture(name))
        .args(["-c", "copy"])
        .arg(&clip)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err("ffmpeg could not build the looped clip".into());
    }
    Ok(clip)
}

/// X-01 through the engine: a run that fails at its third chunk is
/// interrupted with its first two chunks checkpointed; the same request
/// resumes from them and commits exactly the revision an uninterrupted run
/// commits in another root with the same identities.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn an_interrupted_retranscription_resumes_to_the_same_revision() -> TestResult {
    let control = Harness::new(Recognizer::default())?;
    let engine = control.engine();
    let clip = looped_clip(&control.root, "F05-speech.mp4", 3)?;
    let session = control.session(&engine, clip.clone()).await?;
    let expected = engine.retranscribe(request(&session, None, None)).await?;
    let recognised = control.recognizer.calls();
    assert!(
        recognised >= 3,
        "the clip has {recognised} recognised chunks"
    );

    let harness = Harness::new(Recognizer::failing_once_at(2))?;
    let engine = harness.engine();
    let session = harness.session(&engine, clip).await?;
    let failed = engine
        .retranscribe(request(&session, None, None))
        .await
        .err()
        .ok_or("the failing run committed")?;
    assert_eq!(failed.failure_code(), FailureCode::DeadlineExceeded);
    let before_resume = harness.recognizer.calls();
    let resumed = engine.retranscribe(request(&session, None, None)).await?;
    assert!(resumed.job().resumed());
    assert_eq!(resumed.job().chunks_reused(), 2);
    assert!(!resumed.job().replayed());
    // Only the chunks after the checkpoints were recognised again.
    assert_eq!(
        harness.recognizer.calls() - before_resume,
        recognised - (before_resume - 1)
    );
    assert_eq!(resumed.revision(), expected.revision());
    assert_eq!(engine.session_status(&session)?.artifact_count(), 1);
    Ok(())
}

/// A job is resumed and cancelled by its id: the interrupted job reports
/// itself interrupted with its checkpoints, `job_resume` commits it, and a
/// later cancel is too late.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_job_is_resumed_and_cancelled_by_its_id() -> TestResult {
    let harness = Harness::new(Recognizer::failing_once_at(1))?;
    let engine = harness.engine();
    let clip = looped_clip(&harness.root, "F05-speech.mp4", 3)?;
    let session = harness.session(&engine, clip).await?;
    let operation = OperationId::parse(OPERATION)?;
    assert!(
        engine
            .retranscribe(request(&session, None, Some(&operation)))
            .await
            .is_err()
    );
    let store = harness.store()?;
    let jobs = vsift_application::JobStore::session_jobs(&store, &session)?;
    let job = match jobs.as_slice() {
        [view] => view.record.job_id.clone(),
        _ => return Err(format!("expected one job, found {}", jobs.len()).into()),
    };
    let status = engine.job_status(&job)?;
    assert_eq!(status.state(), JobState::Interrupted);
    assert_eq!(status.checkpoints(), 1);
    let (observer, seen) = recording_observer();
    let resumed = engine
        .job_resume(JobResumeRequest {
            job: job.clone(),
            cancellation: Cancellation::new(),
            progress: observer,
            admission: vsift::AdmissionWait::Immediate,
            publication: vsift::RetranscribePublication::AtTheSeal,
        })
        .await?;
    // P11: the resumed run reports every chunk of its job, the reused one
    // included, from 0 to the whole plan.
    let seen = seen.lock().map_err(|_| "poisoned")?.clone();
    let counts: Vec<u64> = seen
        .iter()
        .map(|progress| progress.update.completed)
        .collect();
    let total = seen.first().and_then(|progress| progress.update.total);
    assert!(total.is_some_and(|total| counts == (0..=total).collect::<Vec<_>>()));
    assert!(
        seen.iter()
            .all(|progress| progress.job.as_ref() == Some(&job)
                && progress.update.stage == ProgressStage::RecognisingSpeech
                && progress.update.total == total)
    );
    assert_eq!(resumed.outcome().job().job_id(), &job);
    assert_eq!(resumed.outcome().job().operation_id(), &operation);
    assert_eq!(resumed.outcome().job().chunks_reused(), 1);
    assert_eq!(engine.job_status(&job)?.state(), JobState::Succeeded);
    assert_eq!(engine.job_status(&job)?.checkpoints(), 0);
    assert_eq!(
        engine.job_cancel(&job)?.outcome(),
        JobCancelOutcome::TooLate(JobState::Succeeded)
    );
    Ok(())
}

// -------------------------------------------- opt-in: real whisper.cpp run

fn absolute(variable: &str) -> Built<PathBuf> {
    let path = PathBuf::from(env::var_os(variable).ok_or(variable.to_owned())?);
    if !path.is_absolute() {
        return Err(format!("{variable} is not absolute").into());
    }
    Ok(path)
}

/// Any `chunks/<n>.json` checkpoint under `directory`.
fn has_checkpoint(directory: &Path) -> bool {
    let mut pending = vec![directory.to_path_buf()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|parent| parent == "chunks")
                && path
                    .extension()
                    .is_some_and(|extension| extension == "json")
            {
                return true;
            }
        }
    }
    false
}

/// An engine with real whisper.cpp and model, and the reviewed checks.
fn whisper_engine(root: &OwnedRoot) -> Built<Engine> {
    let engine = Engine::new(
        EngineConfig {
            session_root: SessionRootLocation::Explicit(root.path("sessions")),
            user_configuration: UserConfigurationLocation::Explicit(root.path("config")),
            managed_root: ManagedRootLocation::Explicit(root.path("managed")),
            host_isolation: HostIsolation::ProcessOnly,
        },
        EnginePorts::new(Wall, FixedIdentifiers(AtomicU64::new(1))),
    );
    engine.configure_executable(
        RuntimeDependency::Whisper,
        &absolute("VSIFT_TEST_WHISPER_CLI")?,
    )?;
    engine.configure_model(&absolute("VSIFT_TEST_WHISPER_MODEL")?)?;
    Ok(engine)
}

/// Opt-in real-tool check: a whisper.cpp retranscription of a clip of at
/// least three chunks, built at run time, is interrupted (cancelled) after
/// its first chunk checkpoint; running it again resumes from the
/// checkpoints and gives the segments of an uninterrupted control run.
#[tokio::test]
#[ignore = "opt-in: needs ffmpeg/ffprobe on PATH, VSIFT_TEST_WHISPER_CLI and VSIFT_TEST_WHISPER_MODEL"]
async fn a_real_whisper_run_interrupted_after_its_first_checkpoint_resumes() -> TestResult {
    let control_root = OwnedRoot::new()?;
    let clip = looped_clip(&control_root, "F01-speech.mp4", 13)?;
    let control_engine = whisper_engine(&control_root)?;
    let control_session = control_engine
        .ingest(IngestRequest {
            source: clip.clone(),
            transcript: None,
            cancellation: Cancellation::new(),
            durability: vsift::DurabilityRequirement::Ephemeral,
        })
        .await?
        .session
        .session_id;
    let control = control_engine
        .retranscribe(request(&control_session, None, None))
        .await?;
    assert!(
        !control.revision().segments().is_empty(),
        "the control run heard nothing"
    );

    let root = OwnedRoot::new()?;
    let engine = whisper_engine(&root)?;
    let session = engine
        .ingest(IngestRequest {
            source: clip,
            transcript: None,
            cancellation: Cancellation::new(),
            durability: vsift::DurabilityRequirement::Ephemeral,
        })
        .await?
        .session
        .session_id;
    let cancellation = Cancellation::new();
    let sessions = root.path("sessions");
    let signal = cancellation.clone();
    let watcher = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(600);
        while Instant::now() < deadline {
            if has_checkpoint(&sessions) {
                signal.cancel();
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    });
    let interrupted = engine
        .retranscribe(RetranscribeRequest {
            cancellation,
            ..request(&session, None, None)
        })
        .await
        .err()
        .ok_or("the run finished before it was interrupted")?;
    assert!(watcher.join().map_err(|_| "watcher panicked")?);
    assert_eq!(interrupted.failure_code(), FailureCode::Cancelled);
    let resumed = engine.retranscribe(request(&session, None, None)).await?;
    assert!(resumed.job().resumed());
    assert!(resumed.job().chunks_reused() >= 1);
    let spoken = |revision: &TranscriptRevision| -> Vec<(u64, u64, String)> {
        revision
            .segments()
            .iter()
            .map(|segment| {
                (
                    segment.range().start().as_micros(),
                    segment.range().end().as_micros(),
                    segment.text().text().to_owned(),
                )
            })
            .collect()
    };
    assert_eq!(spoken(resumed.revision()), spoken(control.revision()));
    assert_eq!(
        resumed.revision().id(),
        control.revision().id(),
        "the same identities give the same revision"
    );
    Ok(())
}

/// Story Q23: `job start --first` transcribes a window and then the whole
/// recording on top of it. A language the person gave reaches both runs, as
/// given for each; with none given neither run records one, whatever the window
/// was heard as, and no later run finds one to inherit. The recording is in
/// English and the language given is Turkish, so a run that was not told would
/// be seen: every chunk with words is in doubt, first heard as English.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "opt-in: needs ffmpeg/ffprobe on PATH, VSIFT_TEST_WHISPER_CLI and VSIFT_TEST_WHISPER_MODEL"]
async fn a_jobs_language_reaches_its_first_window_and_its_whole_run() -> TestResult {
    let turkish = LanguageChoice::parse("tr").ok_or("no such language")?;
    for language in [turkish, LanguageChoice::Unsaid] {
        let root = OwnedRoot::new()?;
        let engine = whisper_engine(&root)?;
        let session = engine
            .ingest(IngestRequest {
                source: looped_clip(&root, "F05-speech.mp4", 5)?,
                transcript: None,
                cancellation: Cancellation::new(),
                durability: vsift::DurabilityRequirement::Ephemeral,
            })
            .await?
            .session
            .session_id;
        let plan = engine.job_start(&JobStartRequest {
            session: session.clone(),
            mode: Some(JobMode::Watched),
            first: Some(RetranscribeRange {
                from_micros: 60 * SECOND,
                to_micros: 70 * SECOND,
            }),
            terms: None,
            language,
        })?;
        let report = engine
            .job_resume(JobResumeRequest {
                job: plan.job_id().clone(),
                cancellation: Cancellation::new(),
                progress: ProgressObserver::none(),
                admission: vsift::AdmissionWait::Immediate,
                publication: vsift::RetranscribePublication::AtTheSeal,
            })
            .await?;
        assert_eq!(report.status().state(), JobState::Succeeded);

        let whole = report.outcome().revision().clone();
        let window = whole.supersedes().ok_or("no first window")?.clone();
        let window = engine
            .transcript(TranscriptQuery {
                session: session.clone(),
                revision: Some(window),
                from_micros: 50 * SECOND,
                to_micros: 80 * SECOND,
                limit: Some(100),
                cursor: None,
                since: None,
            })?
            .revision()
            .clone();
        for revision in [&window, &whole] {
            let vsift_domain::TranscriptProvenance::LocalAsr(run) = revision.provenance() else {
                return Err("not a local recognition".into());
            };
            assert_eq!(
                run.given_language(),
                language.over(None, revision.source_segment().range()),
                "{language:?}"
            );
            assert!(!revision.segments().is_empty(), "nothing was heard");
            for segment in revision.segments() {
                let doubt = vsift_domain::language_doubt_of(revision, segment);
                assert_eq!(
                    doubt.map(|doubt| doubt.heard),
                    (language == turkish).then_some(vsift::SpokenLanguage::ENGLISH),
                    "{language:?}"
                );
            }
        }
        assert_eq!(
            LanguageChoice::Unsaid
                .over(Some(&whole), whole.source_segment().range())
                .map(|given| (given.code(), given.source)),
            (language == turkish).then_some(("tr", vsift::LanguageSource::Inherited))
        );
    }
    Ok(())
}

/// `0.4.1` (story Q7, #678): a job interrupted under one recogniser (here
/// `r0-v2`, as `0.4.1` decodes) is not continued by another (`r0-v3`, story Q23):
/// `job resume` refuses it with `INVALID_ARGUMENT` before anything is
/// recognised, whether or not the job published part of its revision. The
/// remediation then works end to end: `job cancel` ends the job and seals
/// what it published as stopped, and the original command runs afresh under
/// the new recogniser without `BUSY`. Before, the resume silently ran a fresh
/// job beside the one asked for (nothing published), or answered `BUSY` as if
/// the interrupted job were running (part published).
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_job_of_another_recogniser_is_refused_and_cancelling_it_lets_the_command_run()
-> TestResult {
    for (publication, published) in [
        (vsift::RetranscribePublication::AtTheSeal, false),
        (
            vsift::RetranscribePublication::AsItGoes {
                interval: std::time::Duration::ZERO,
            },
            true,
        ),
    ] {
        let harness =
            Harness::new(Recognizer::failing_once_at(1).decoding_with(AsrDecodingProfile::R0V2))?;
        let engine = harness.engine();
        let clip = looped_clip(&harness.root, "F05-speech.mp4", 3)?;
        let session = harness.session(&engine, clip).await?;
        let mut first = request(&session, None, None);
        first.publication = publication;
        assert!(engine.retranscribe(first).await.is_err());
        let store = harness.store()?;
        let jobs = vsift_application::JobStore::session_jobs(&store, &session)?;
        let job = match jobs.as_slice() {
            [view] => view.record.job_id.clone(),
            _ => return Err(format!("expected one job, found {}", jobs.len()).into()),
        };
        assert_eq!(engine.job_status(&job)?.state(), JobState::Interrupted);

        let upgraded = Recognizer::default().decoding_with(AsrDecodingProfile::R0V3);
        let engine = harness.engine_with(upgraded.clone());
        let refused = engine
            .job_resume(JobResumeRequest {
                job: job.clone(),
                cancellation: Cancellation::new(),
                progress: ProgressObserver::none(),
                admission: vsift::AdmissionWait::Immediate,
                publication,
            })
            .await
            .err()
            .ok_or("the job of another recogniser was resumed")?;
        assert_eq!(
            refused,
            EngineError::JobRecordedWithAnotherRecognizer {
                session: session.clone(),
                job: job.clone(),
            }
        );
        assert_eq!(refused.failure_code(), FailureCode::InvalidArgument);
        assert_eq!(refused.retry_after_ms(), None);
        assert_eq!(upgraded.calls(), 0, "nothing is recognised");
        assert_eq!(engine.job_status(&job)?.state(), JobState::Interrupted);
        assert_eq!(
            vsift_application::JobStore::session_jobs(&store, &session)?.len(),
            1,
            "no fresh job was started beside it"
        );

        let cancelled = engine.job_cancel(&job)?;
        assert_eq!(cancelled.outcome(), JobCancelOutcome::Cancelled);
        assert!(!cancelled.revision_left_open());
        let mut again = request(&session, None, None);
        again.publication = publication;
        let rerun = engine.retranscribe(again).await?;
        assert!(!rerun.job().resumed());
        assert_ne!(rerun.job().job_id(), &job);
        let run = match rerun.revision().provenance() {
            vsift::TranscriptProvenance::LocalAsr(run) => run.clone(),
            vsift::TranscriptProvenance::Imported { .. } => {
                return Err("the rerun recorded an import".into());
            }
        };
        assert_eq!(run.decoding(), AsrDecodingProfile::R0V3);
        // What the cancelled job published was sealed as stopped and kept:
        // the rerun's revision comes after it.
        let expected_number = if published { 2 } else { 1 };
        assert_eq!(rerun.revision().number(), expected_number);
    }
    Ok(())
}

/// The streams `job status` lists for `job`: each one's name, state, own job,
/// published end and whether it has media figures.
type ListedStream = (PrepareStream, Option<JobState>, bool, Option<u64>, bool);

fn listed_streams(engine: &Engine, job: &JobId) -> Built<Vec<ListedStream>> {
    Ok(engine
        .job_status(job)?
        .streams()
        .iter()
        .map(|stream| {
            (
                stream.stream(),
                stream.state(),
                stream.job_id().is_some(),
                stream.published_until_us(),
                stream.media().is_some(),
            )
        })
        .collect())
}

/// #704: a `prepare` job lists every stream it will run from the start, in
/// the order they run, each one not begun shown with no state (presented as
/// `not_started`) and no figures; so an assistant that reads `job status`
/// before the transcript begins sees that it is coming. A job with no first
/// window does not list one; one with a first window lists it first. A
/// cancelled job still lists the streams that never began.
#[tokio::test]
async fn a_prepare_job_lists_the_streams_it_will_run_before_any_begins() -> TestResult {
    let harness = Harness::new(Recognizer::default())?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let not_begun = |stream| (stream, None, false, None, false);

    let source = harness.root.path("original.mp4");
    fs::write(&source, PLACEHOLDER_SOURCE)?;
    let session = harness.session(&engine, source).await?;
    let plan = engine.job_start(&JobStartRequest {
        session: session.clone(),
        mode: Some(JobMode::Watched),
        first: None,
        terms: None,
        language: LanguageChoice::Unsaid,
    })?;
    let job = plan.job_id().clone();
    assert_eq!(
        listed_streams(&engine, &job)?,
        vec![
            not_begun(PrepareStream::Transcript),
            not_begun(PrepareStream::Visual)
        ]
    );
    // The early read still names the job (#517), so the assistant follows it.
    let refused = engine
        .transcript(TranscriptQuery {
            session: session.clone(),
            revision: None,
            from_micros: 0,
            to_micros: 60 * SECOND,
            limit: None,
            cursor: None,
            since: None,
        })
        .err()
        .ok_or("a transcript was read before one was published")?;
    assert_eq!(refused.affected_job(), Some(&job));

    // A cancelled job never ran its streams: they stay listed, not begun.
    engine.job_cancel(&job)?;
    assert_eq!(engine.job_status(&job)?.state(), JobState::Cancelled);
    assert_eq!(
        listed_streams(&engine, &job)?,
        vec![
            not_begun(PrepareStream::Transcript),
            not_begun(PrepareStream::Visual)
        ]
    );

    // A job with a first window runs it first, so it lists it first.
    let harness = Harness::new(Recognizer::default())?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let source = harness.root.path("original.mp4");
    fs::write(&source, PLACEHOLDER_SOURCE)?;
    let session = harness.session(&engine, source).await?;
    let plan = engine.job_start(&JobStartRequest {
        session,
        mode: Some(JobMode::Watched),
        first: Some(RetranscribeRange {
            from_micros: 0,
            to_micros: 30 * SECOND,
        }),
        terms: None,
        language: LanguageChoice::Unsaid,
    })?;
    assert_eq!(
        listed_streams(&engine, plan.job_id())?,
        vec![
            not_begun(PrepareStream::FirstWindow),
            not_begun(PrepareStream::Transcript),
            not_begun(PrepareStream::Visual)
        ]
    );
    Ok(())
}

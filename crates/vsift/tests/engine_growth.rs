//! A transcription published as it goes, through the engine (ADR 0033): read
//! while it runs, followed with a since token, and sealed with every segment it
//! published; cancelled while it runs, it keeps them as a stopped revision. A
//! watched `prepare` job reports its progress in media time while it runs, and
//! `session close` stops it; with a first window it transcribes that window
//! first, indexes the video, and transcribes the rest without hearing the
//! window again.
//!
//! The recogniser is a deterministic stand-in that holds at one chunk until the
//! test lets it go; the audio is decoded by real `FFmpeg` from a looped speech
//! fixture of the corpus, so these tests are opt-in:
//!
//! `cargo test -p vsift --locked --test engine_growth -- --ignored`
//!
//! with `ffmpeg` and `ffprobe` on `PATH`.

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
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use vsift::{
    AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider, AsrProviderBuild, Cancellation,
    ChunkTime, Clock, ClockError, CueText, Engine, EngineConfig, EnginePorts, FailureCode,
    HostIsolation, IdentifierGenerationError, IdentifierSource, IngestRequest, JobCancelOutcome,
    LanguageTag, LocalAsrVerification, LocalAsrVerifier, ManagedRootLocation,
    MediaToolVerification, MediaToolVerifier, OperationId, PlannedChunk, ProgressObserver,
    ProviderChunkOutput, ProviderSegment, RecognizerIdentity, RetranscribePublication,
    RetranscribeRequest, SearchRequest, SessionId, SessionRootLocation, Sha256Hex, SpeechPcm,
    SpeechRecognitionError, SpeechRecognizer, TranscriptQuery, UserConfigurationLocation,
};
use vsift::{
    EngineError, JobMode, JobProgress, JobResumeRequest, JobStartRequest, JobStartState, JobState,
    PendingTranscription, PrepareStream, ProgressStage, SessionPhase,
};
use vsift_domain::RevisionState;

type TestResult = Result<(), Box<dyn Error>>;
type Built<T> = Result<T, Box<dyn Error>>;

const OWNED_PREFIX: &str = "vsift-engine-growth-test-";
const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const FIXED_SESSION: &str = "ses_0123456789abcdef0123456789abcdef";
const HELD_AT: u32 = 3;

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

/// Two sentences per chunk, at 2 and 12 s into it, inside every window.
fn words(chunk: &PlannedChunk) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
    let index = chunk.index();
    let window_ms = chunk.window().duration_micros() / 1_000;
    let mut segments = Vec::new();
    for (start, number) in [(2_000, "first"), (12_000, "second")] {
        if start + 3_000 > window_ms {
            continue;
        }
        let text = format!("chunk {index} says its {number} sentence");
        segments.push(ProviderSegment {
            start: ChunkTime::from_millis(start).ok_or(SpeechRecognitionError::Io)?,
            end: ChunkTime::from_millis(start + 3_000).ok_or(SpeechRecognitionError::Io)?,
            text: Some(CueText::new(text.clone(), text).map_err(|_| SpeechRecognitionError::Io)?),
            tokens: Vec::new(),
        });
    }
    Ok(ProviderChunkOutput {
        language: LanguageTag::parse("en").ok(),
        segments,
    })
}

/// A recogniser that holds at chunk [`HELD_AT`] until it is let go.
#[derive(Clone, Default)]
struct HeldRecogniser {
    reached: Arc<AtomicBool>,
    released: Arc<AtomicBool>,
    /// Chunks it was asked to recognise.
    calls: Arc<AtomicU64>,
    /// The threads it says it runs, and so its admission weight (one when
    /// `None`).
    threads: Option<NonZeroU16>,
}

impl SpeechRecognizer for HeldRecogniser {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        let threads = self.threads;
        std::future::ready(identity().map(|identity| RecognizerIdentity {
            threads: threads.unwrap_or(identity.threads),
            ..identity
        }))
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let held = chunk.index() == HELD_AT;
        let reached = Arc::clone(&self.reached);
        let released = Arc::clone(&self.released);
        let answer = words(chunk);
        async move {
            if held {
                reached.store(true, Ordering::SeqCst);
                while !released.load(Ordering::SeqCst) {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
            answer
        }
    }
}

#[derive(Clone, Default)]
struct PassingVerifier;

impl LocalAsrVerifier for PassingVerifier {
    fn verify(&self) -> impl Future<Output = LocalAsrVerification> + Send {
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

fn engine(root: &OwnedRoot, recogniser: &HeldRecogniser) -> Engine {
    Engine::new(
        EngineConfig {
            session_root: SessionRootLocation::Explicit(root.path("sessions")),
            user_configuration: UserConfigurationLocation::Explicit(root.path("config")),
            managed_root: ManagedRootLocation::Explicit(root.path("managed")),
            host_isolation: HostIsolation::ProcessOnly,
        },
        EnginePorts::new(Wall, FixedIdentifiers(AtomicU64::new(1)))
            .with_media_tool_verifier(PassingMediaTools)
            .with_speech_recognizer(recogniser.clone(), PassingVerifier),
    )
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/corpus/generated")
        .join(name)
}

/// 140 s of speech (six R0 chunks): the 20 s F05 fixture looped without
/// re-encoding.
fn looped_clip(root: &OwnedRoot) -> Built<PathBuf> {
    let clip = root.path("looped.mp4");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-n", "-stream_loop", "6", "-i"])
        .arg(fixture("F05-speech.mp4"))
        .args(["-c", "copy"])
        .arg(&clip)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err("ffmpeg could not build the looped clip".into());
    }
    Ok(clip)
}

async fn session(engine: &Engine, source: &Path) -> Built<SessionId> {
    Ok(engine
        .ingest(IngestRequest {
            source: source.to_path_buf(),
            transcript: None,
            cancellation: Cancellation::new(),
            durability: vsift::DurabilityRequirement::Ephemeral,
        })
        .await?
        .session
        .session_id)
}

fn published_as_it_goes(session: &SessionId) -> RetranscribeRequest {
    RetranscribeRequest {
        session: session.clone(),
        range: None,
        operation_id: None,
        cancellation: Cancellation::new(),
        progress: ProgressObserver::none(),
        admission: vsift::AdmissionWait::Immediate,
        publication: RetranscribePublication::AsItGoes {
            interval: Duration::ZERO,
        },
        share: vsift::RecognitionShare::Whole,
        seed: None,
        terms: None,
        language: vsift::LanguageChoice::Unsaid,
    }
}

fn whole(session: &SessionId, since: Option<String>) -> TranscriptQuery {
    TranscriptQuery {
        session: session.clone(),
        revision: None,
        from_micros: 0,
        to_micros: 10_000_000_000,
        limit: Some(100),
        cursor: None,
        since,
    }
}

/// Waits, a minute at most, until the recogniser holds.
async fn until_held(recogniser: &HeldRecogniser) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !recogniser.reached.load(Ordering::SeqCst) {
        if Instant::now() > deadline {
            return Err("the run never reached the held chunk".into());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Ok(())
}

/// ADR 0033: while the run holds at its fourth chunk, a read in another engine
/// sees the open revision, partial, with what is pending and a since token; a
/// search over it is partial too; once let go, the run seals a revision that
/// begins with every published segment, and the since token reads the rest.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_transcription_is_read_while_it_runs_and_seals_what_it_published() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser::default();
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = looped_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let running = {
        let runner = Arc::clone(&runner);
        let request = published_as_it_goes(&session_id);
        tokio::spawn(async move { runner.retranscribe(request).await })
    };
    until_held(&recogniser).await?;

    let reader = engine(&root, &recogniser);
    let read = reader.transcript(whole(&session_id, None))?;
    assert_eq!(read.revision().state(), RevisionState::Open);
    assert_ne!(read.segments().len(), 0, "nothing was published");
    assert_ne!(read.coverage().pending().len(), 0, "nothing is pending");
    let (token, state, _) = read.growth().since().ok_or("no since token")?;
    assert_eq!(state, RevisionState::Open);
    let token = token.to_owned();
    let published = read.revision().clone();
    let searched = reader.search(SearchRequest {
        session: session_id.clone(),
        query: "sentence".to_owned(),
        revision: None,
        range: None,
        limit: Some(100),
        cursor: None,
        since: None,
        speaker: None,
    })?;
    assert!(!searched.coverage().is_complete());
    assert_eq!(searched.hits().len(), published.segments().len());

    recogniser.released.store(true, Ordering::SeqCst);
    let outcome = running.await??;
    let sealed = outcome.revision();
    assert_eq!(sealed.state(), RevisionState::Sealed);
    assert_eq!(sealed.id(), published.id());
    assert_eq!(
        sealed.segments().get(..published.segments().len()),
        Some(published.segments())
    );
    // The token reads what the sealed revision added after it.
    let rest = reader.transcript(whole(&session_id, Some(token)))?;
    assert_eq!(
        rest.segments(),
        &sealed.segments()[published.segments().len()..]
    );
    let (_, state, more) = rest.growth().since().ok_or("no since token")?;
    assert_eq!(state, RevisionState::Sealed);
    assert!(!more);
    Ok(())
}

/// ADR 0033, D1: a job cancelled while its run holds keeps what it published:
/// its run stops, the job is cancelled, and the session's newest revision is
/// the stopped one, which begins with every segment the open one had.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_job_cancelled_while_it_runs_keeps_what_it_published() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser::default();
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = looped_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let running = {
        let runner = Arc::clone(&runner);
        let request = published_as_it_goes(&session_id);
        tokio::spawn(async move { runner.retranscribe(request).await })
    };
    until_held(&recogniser).await?;
    let other = engine(&root, &recogniser);
    let published = other
        .transcript(whole(&session_id, None))?
        .revision()
        .clone();
    let jobs = other.session_jobs(&session_id)?;
    let job = jobs
        .entries()
        .first()
        .map(|entry| entry.job_id().clone())
        .ok_or("no job")?;
    assert_eq!(
        other.job_cancel(&job)?.outcome(),
        JobCancelOutcome::Requested
    );
    recogniser.released.store(true, Ordering::SeqCst);
    let failure = running
        .await?
        .err()
        .ok_or("the cancelled run committed a sealed revision")?;
    assert_eq!(failure.failure_code(), FailureCode::Cancelled);
    let stopped = other.transcript(whole(&session_id, None))?;
    assert_eq!(stopped.revision().state(), RevisionState::Stopped);
    assert_eq!(stopped.revision().id(), published.id());
    assert_eq!(
        stopped
            .revision()
            .segments()
            .get(..published.segments().len()),
        Some(published.segments())
    );
    assert_eq!(stopped.coverage().pending(), []);
    Ok(())
}

fn resumed(job: &vsift::JobId) -> JobResumeRequest {
    JobResumeRequest {
        job: job.clone(),
        cancellation: Cancellation::new(),
        progress: ProgressObserver::none(),
        admission: vsift::AdmissionWait::Immediate,
        publication: RetranscribePublication::AtTheSeal,
    }
}

/// ADR 0033 sections 5 and 6: a watched `prepare` job runs its transcript as
/// a job of its own that publishes as it goes. While it holds, `job status`
/// in another engine reports the stream's job, its media progress and how far
/// it is published, and `job start` again finds the running job; once it
/// seals, the job succeeded and `job start` answers that it is done.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_watched_job_reports_its_progress_while_it_publishes() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser::default();
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = looped_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let request = JobStartRequest {
        session: session_id.clone(),
        mode: Some(JobMode::Watched),
        first: None,
        terms: None,
        language: vsift::LanguageChoice::Unsaid,
    };
    let plan = runner.job_start(&request)?;
    assert_eq!(plan.start(), JobStartState::Created);
    assert_eq!(plan.status().state(), JobState::Queued);
    let job = plan.job_id().clone();
    let running = {
        let runner = Arc::clone(&runner);
        let request = resumed(&job);
        tokio::spawn(async move { runner.job_resume(request).await })
    };
    until_held(&recogniser).await?;
    // The runner records its progress at most once a second.
    tokio::time::sleep(vsift::PROGRESS_RECORD_INTERVAL * 2).await;

    let other = engine(&root, &recogniser);
    let status = other.job_status(&job)?;
    assert!(status.live());
    assert_eq!(status.mode(), Some(JobMode::Watched));
    // The transcript runs first (D6, amended 2026-12-14); the video is
    // indexed after it, so its stream has not begun.
    let [stream, visual] = status.streams() else {
        return Err("not two streams".into());
    };
    assert_eq!(visual.stream(), PrepareStream::Visual);
    assert_eq!(visual.state(), None, "the visual stream is not_started");
    assert_eq!(stream.stream(), PrepareStream::Transcript);
    assert!(stream.live());
    assert_eq!(stream.state(), Some(JobState::Running));
    let media = stream.media().ok_or("no media progress")?;
    assert_eq!(media.done_until_us, 80_000_000, "three chunks reach 80 s");
    assert!(media.total_us().is_some_and(|total| total > 130_000_000));
    assert_eq!(media.fresh_chunks, 3);
    assert!(stream.published_until_us().is_some_and(|until| until > 0));
    assert_eq!(other.job_start(&request)?.start(), JobStartState::Running);
    let read = other.transcript(whole(&session_id, None))?;
    assert_eq!(read.revision().state(), RevisionState::Open);

    recogniser.released.store(true, Ordering::SeqCst);
    let report = running.await??;
    assert_eq!(report.status().state(), JobState::Succeeded);
    assert_eq!(report.outcome().revision().state(), RevisionState::Sealed);
    let status = other.job_status(&job)?;
    assert!(
        status
            .streams()
            .iter()
            .all(|stream| stream.state() == Some(JobState::Succeeded))
    );
    let again = other.job_start(&request)?;
    assert_eq!(again.start(), JobStartState::Done);
    assert_eq!(again.job_id(), &job);
    Ok(())
}

/// A progress observer that holds the runner at its first report (of `stage`,
/// when one is given) until the test lets it go. An observer must not block (it runs on the runner's own
/// task); this one does on purpose, only here, to stop the runner at the
/// moment an assistant met in the MCP trial (#704): the `prepare` job live
/// and its transcript stream begun, with nothing published yet.
///
/// The wait is made off the runtime ([`wait_off_the_runtime`]): a plain sleep
/// on the worker stalled the test's own timers at times, so the test waited
/// forever (nightly run 48689235750 hung its step; locally one run in five).
#[derive(Clone, Default)]
struct ReportHold {
    stage: Option<ProgressStage>,
    reached: Arc<AtomicBool>,
    released: Arc<AtomicBool>,
}

impl ReportHold {
    /// Holds at the first report of `stage`.
    fn at(stage: ProgressStage) -> Self {
        Self {
            stage: Some(stage),
            ..Self::default()
        }
    }

    fn observer(&self) -> ProgressObserver {
        let (reached, released) = (Arc::clone(&self.reached), Arc::clone(&self.released));
        let stage = self.stage;
        ProgressObserver::new(move |progress: &JobProgress| {
            if released.load(Ordering::SeqCst)
                || stage.is_some_and(|stage| stage != progress.update.stage)
            {
                return;
            }
            reached.store(true, Ordering::SeqCst);
            wait_off_the_runtime(|| {
                while !released.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(10));
                }
            });
        })
    }

    /// Waits, a minute at most, until the runner holds at its first report.
    async fn until_reached(&self) -> TestResult {
        self.until_reached_within(Duration::from_secs(60)).await
    }

    /// Waits, `bound` at most, until the runner holds at its first report.
    async fn until_reached_within(&self, bound: Duration) -> TestResult {
        let deadline = Instant::now() + bound;
        while !self.reached.load(Ordering::SeqCst) {
            if Instant::now() > deadline {
                return Err("the run never reported anything".into());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Ok(())
    }
}

/// Lets every hold go when dropped, so a test that fails while the runner is
/// held ends instead of waiting for the held runner forever.
struct LetGo(Vec<Arc<AtomicBool>>);

impl Drop for LetGo {
    fn drop(&mut self) {
        for released in &self.0 {
            released.store(true, Ordering::SeqCst);
        }
    }
}

/// Runs `wait`, a blocking wait, without holding up an async worker: on a
/// worker of a multi-threaded runtime (every test here) it runs in
/// [`tokio::task::block_in_place`], which first hands the worker's other
/// tasks and duties to another thread, as the session store's own waits do.
/// Anywhere else it runs as it is.
fn wait_off_the_runtime(wait: impl FnOnce()) {
    let flavor = tokio::runtime::Handle::try_current().map(|handle| handle.runtime_flavor());
    if matches!(flavor, Ok(tokio::runtime::RuntimeFlavor::MultiThread)) {
        tokio::task::block_in_place(wait);
    } else {
        wait();
    }
}

/// #704 (ADR 0033 section 6, ADR 0039 section 6) and Q14: what an assistant
/// meets when it reads early. A watched `prepare` job runs its transcript
/// first (D6, amended 2026-12-14). Before its first part is published, the
/// read and the search are refused naming the running job, and `job status`
/// lists the transcript running and the visual stream not begun after it;
/// once the transcript publishes, the same read answers partial, with what is
/// pending, and `job status` shows the transcript published while the video
/// is still not indexed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
#[allow(
    clippy::too_many_lines,
    reason = "One scenario: the read before, during and after the first publication reads best in one place"
)]
async fn an_early_read_names_the_job_until_the_transcript_publishes() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser::default();
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = looped_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let plan = runner.job_start(&JobStartRequest {
        session: session_id.clone(),
        mode: Some(JobMode::Watched),
        first: None,
        terms: None,
        language: vsift::LanguageChoice::Unsaid,
    })?;
    let job = plan.job_id().clone();
    let hold = ReportHold::default();
    let _let_go = LetGo(vec![
        Arc::clone(&hold.released),
        Arc::clone(&recogniser.released),
    ]);
    let running = {
        let runner = Arc::clone(&runner);
        let request = JobResumeRequest {
            progress: hold.observer(),
            ..resumed(&job)
        };
        tokio::spawn(async move { runner.job_resume(request).await })
    };
    hold.until_reached().await?;

    // The early read: refused, naming the running job (#517).
    let reader = engine(&root, &recogniser);
    let early = reader
        .transcript(whole(&session_id, None))
        .err()
        .ok_or("a transcript was read before one was published")?;
    assert_eq!(
        early,
        EngineError::TranscriptPending {
            session: session_id.clone(),
            job: job.clone(),
            progress: PendingTranscription::Running,
        }
    );
    let searched = reader
        .search(SearchRequest {
            session: session_id.clone(),
            query: "sentence".to_owned(),
            revision: None,
            range: None,
            limit: Some(100),
            cursor: None,
            since: None,
            speaker: None,
        })
        .err()
        .ok_or("a search found a transcript before one was published")?;
    assert_eq!(searched, early);
    // `job status`: the transcript runs, nothing of it published, and the
    // visual stream is listed after it, not begun.
    let status = reader.job_status(&job)?;
    assert!(status.live());
    let [transcript, visual] = status.streams() else {
        return Err("not two streams".into());
    };
    assert_eq!(transcript.stream(), PrepareStream::Transcript);
    assert_eq!(transcript.state(), Some(JobState::Running));
    assert_eq!(transcript.published_until_us(), None);
    assert_eq!(visual.stream(), PrepareStream::Visual);
    assert_eq!(visual.state(), None, "the visual stream is not_started");
    assert_eq!(visual.job_id(), None);
    assert!(visual.media().is_none());

    // The runner goes on; the transcript publishes until its held chunk.
    hold.released.store(true, Ordering::SeqCst);
    until_held(&recogniser).await?;
    let deadline = Instant::now() + Duration::from_secs(60);
    let later = loop {
        match reader.transcript(whole(&session_id, None)) {
            Ok(read) => break read,
            Err(EngineError::TranscriptPending { .. }) if Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(error) => return Err(error.into()),
        }
    };
    assert_eq!(later.revision().state(), RevisionState::Open);
    assert!(!later.coverage().is_complete(), "the later read is partial");
    assert_ne!(later.coverage().pending().len(), 0, "nothing is pending");
    // The runner records its progress at most once a second.
    tokio::time::sleep(vsift::PROGRESS_RECORD_INTERVAL * 2).await;
    let status = reader.job_status(&job)?;
    let [transcript, visual] = status.streams() else {
        return Err("not two streams".into());
    };
    assert_eq!(
        visual.state(),
        None,
        "the video is indexed after the transcript"
    );
    assert_eq!(transcript.state(), Some(JobState::Running));
    assert!(transcript.job_id().is_some());
    assert!(
        transcript
            .published_until_us()
            .is_some_and(|until| until > 0)
    );

    recogniser.released.store(true, Ordering::SeqCst);
    let report = running.await??;
    assert_eq!(report.status().state(), JobState::Succeeded);
    Ok(())
}

/// ADR 0033 section 5: `session close` asks the running `prepare` job to stop
/// and waits for it: the runner seals what it published as stopped, the job is
/// cancelled, nothing of the session runs any more, and the session closes.
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn session_close_stops_a_running_prepare_job() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser::default();
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = looped_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let plan = runner.job_start(&JobStartRequest {
        session: session_id.clone(),
        mode: Some(JobMode::Watched),
        first: None,
        terms: None,
        language: vsift::LanguageChoice::Unsaid,
    })?;
    let job = plan.job_id().clone();
    let running = {
        let runner = Arc::clone(&runner);
        let request = resumed(&job);
        tokio::spawn(async move { runner.job_resume(request).await })
    };
    until_held(&recogniser).await?;
    let closing = {
        let other = engine(&root, &recogniser);
        let session_id = session_id.clone();
        tokio::task::spawn_blocking(move || {
            let started = Instant::now();
            other
                .close_session(&session_id)
                .map(|closed| (closed, started.elapsed()))
        })
    };
    // The stand-in recogniser does not hear the cancellation: let it finish
    // its chunk, as a provider killed by the supervisor would end it.
    tokio::time::sleep(Duration::from_millis(500)).await;
    recogniser.released.store(true, Ordering::SeqCst);
    let failure = running.await?.err().ok_or("the job ran to its seal")?;
    assert_eq!(failure.failure_code(), FailureCode::Cancelled);
    let (closed, waited) = closing.await??;
    assert_eq!(closed.phase(), SessionPhase::Closed);
    assert!(
        waited < vsift::SESSION_CLOSE_JOB_WAIT,
        "the close waited it out"
    );
    let other = engine(&root, &recogniser);
    let status = other.job_status(&job)?;
    assert_eq!(status.state(), JobState::Cancelled);
    assert!(!status.live());
    assert!(
        other
            .session_jobs(&session_id)?
            .entries()
            .iter()
            .all(|entry| !entry.live())
    );
    Ok(())
}

/// A recording of about 11 minutes and 20 seconds: longer than one batch of
/// the visual stream ([`vsift::VISUAL_BATCH_WINDOWS`] windows of a minute), so
/// a run can be stopped between two batches.
fn longer_clip(root: &OwnedRoot) -> Built<PathBuf> {
    let clip = root.path("longer.mp4");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-n", "-stream_loop", "33", "-i"])
        .arg(fixture("F05-speech.mp4"))
        .args(["-c", "copy"])
        .arg(&clip)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err("ffmpeg could not build the longer clip".into());
    }
    Ok(clip)
}

/// Q14 (ADR 0033 D6, amended 2026-12-14): a watched job stopped while it
/// indexes the video, after its transcript sealed, resumes without
/// transcribing again. It adopts the sealed transcript, answers with its
/// commit, and indexes only what is missing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_job_stopped_while_it_indexes_resumes_without_transcribing_again() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser::default();
    recogniser.released.store(true, Ordering::SeqCst);
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = longer_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let plan = runner.job_start(&JobStartRequest {
        session: session_id.clone(),
        mode: Some(JobMode::Watched),
        first: None,
        terms: None,
        language: vsift::LanguageChoice::Unsaid,
    })?;
    let job = plan.job_id().clone();
    let hold = ReportHold::at(ProgressStage::AnalysingVideo);
    let _let_go = LetGo(vec![Arc::clone(&hold.released)]);
    let stop = Cancellation::new();
    let running = {
        let runner = Arc::clone(&runner);
        let request = JobResumeRequest {
            progress: hold.observer(),
            cancellation: stop.clone(),
            ..resumed(&job)
        };
        tokio::spawn(async move { runner.job_resume(request).await })
    };
    // The first batch of windows is indexed: the transcript of the whole
    // recording (34 chunks) sealed before it, which takes longer than a minute
    // on a slow runner.
    hold.until_reached_within(Duration::from_secs(600)).await?;
    let heard = recogniser.calls.load(Ordering::SeqCst);
    assert!(heard > 0, "the transcript ran before the video was indexed");
    stop.cancel();
    hold.released.store(true, Ordering::SeqCst);
    // The stop answers the visual stream's own error; the job is resumable.
    let stopped = running.await?;
    assert!(stopped.is_err(), "the stopped run answered a report");
    assert_eq!(
        runner.job_status(&job)?.state(),
        JobState::Interrupted,
        "{stopped:?}"
    );

    let report = runner.job_resume(resumed(&job)).await?;
    assert_eq!(report.status().state(), JobState::Succeeded);
    assert_eq!(
        recogniser.calls.load(Ordering::SeqCst),
        heard,
        "the resume recognised nothing again"
    );
    assert!(report.outcome().job().replayed());
    assert_eq!(report.outcome().revision().state(), RevisionState::Sealed);
    assert!(
        report
            .status()
            .streams()
            .iter()
            .all(|stream| stream.state() == Some(JobState::Succeeded))
    );
    Ok(())
}

/// ADR 0033 D5 and D6 (amended 2026-12-14): a watched job with a first window
/// seals that window as a revision of its own before anything else, then
/// transcribes the whole source, taking the window's chunk from the first run
/// instead of recognising it again, and indexes the video last; a read of
/// the window while the whole run holds names the window's revision for what
/// is still pending.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_first_window_is_transcribed_first_and_heard_once() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser::default();
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = looped_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let plan = runner.job_start(&JobStartRequest {
        session: session_id.clone(),
        mode: Some(JobMode::Watched),
        first: Some(vsift::RetranscribeRange {
            from_micros: 60_000_000,
            to_micros: 70_000_000,
        }),
        terms: None,
        language: vsift::LanguageChoice::Unsaid,
    })?;
    let job = plan.job_id().clone();
    let running = {
        let runner = Arc::clone(&runner);
        let request = resumed(&job);
        tokio::spawn(async move { runner.job_resume(request).await })
    };
    until_held(&recogniser).await?;
    tokio::time::sleep(vsift::PROGRESS_RECORD_INTERVAL * 2).await;

    let other = engine(&root, &recogniser);
    let status = other.job_status(&job)?;
    let reported: Vec<(PrepareStream, Option<JobState>)> = status
        .streams()
        .iter()
        .map(|stream| (stream.stream(), stream.state()))
        .collect();
    assert_eq!(
        reported,
        [
            (PrepareStream::FirstWindow, Some(JobState::Succeeded)),
            (PrepareStream::Transcript, Some(JobState::Running)),
            (PrepareStream::Visual, None),
        ]
    );
    // The window is read from the open whole run, and what it has not
    // published yet is covered by the window's own sealed revision.
    let window = other.transcript(TranscriptQuery {
        from_micros: 55_000_000,
        to_micros: 75_000_000,
        ..whole(&session_id, None)
    })?;
    assert_eq!(window.revision().state(), RevisionState::Open);

    recogniser.released.store(true, Ordering::SeqCst);
    let report = running.await??;
    assert_eq!(report.status().state(), JobState::Succeeded);
    // The window, [50, 80) s on the chunk grid, was recognised once: one
    // chunk for the first window and five of the whole run's six.
    assert_eq!(recogniser.calls.load(Ordering::SeqCst), 6);
    assert!(report.outcome().job().chunks_reused() >= 1);
    Ok(())
}

/// D6: a source with no video skips the visual stream, and the job goes on to
/// its transcript; the stream is reported as skipped.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_source_without_video_skips_the_visual_stream() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser::default();
    recogniser.released.store(true, Ordering::SeqCst);
    let runner = engine(&root, &recogniser);
    let looped = looped_clip(&root)?;
    let audio_only = root.path("audio-only.mp4");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-n", "-i"])
        .arg(&looped)
        .args(["-vn", "-c", "copy"])
        .arg(&audio_only)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err("ffmpeg could not drop the video".into());
    }
    let session_id = session(&runner, &audio_only).await?;
    let plan = runner.job_start(&JobStartRequest {
        session: session_id,
        mode: Some(JobMode::Quick),
        first: None,
        terms: None,
        language: vsift::LanguageChoice::Unsaid,
    })?;
    let report = runner.job_resume(resumed(plan.job_id())).await?;
    assert_eq!(report.status().state(), JobState::Succeeded);
    let phases: Vec<(PrepareStream, vsift::StreamPhase)> = report
        .status()
        .streams()
        .iter()
        .map(|stream| (stream.stream(), stream.phase()))
        .collect();
    assert_eq!(
        phases,
        [
            (PrepareStream::Transcript, vsift::StreamPhase::Done),
            (PrepareStream::Visual, vsift::StreamPhase::Skipped),
        ]
    );
    Ok(())
}

/// ADR 0033 section 6: a queued job holds the root's whole capacity, and an
/// interactive `frame get` that needs some of it is not refused: it waits, and
/// is admitted at the queued run's next chunk boundary, where the run gives the
/// capacity back; the queued job then takes it back and seals as before.
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_queued_job_gives_way_to_a_frame_at_its_next_chunk() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser {
        threads: NonZeroU16::new(4),
        ..HeldRecogniser::default()
    };
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = looped_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let plan = runner.job_start(&JobStartRequest {
        session: session_id.clone(),
        mode: Some(JobMode::Queued),
        first: None,
        terms: None,
        language: vsift::LanguageChoice::Unsaid,
    })?;
    assert_eq!(plan.mode(), JobMode::Queued);
    let job = plan.job_id().clone();
    assert_eq!(runner.job_status(&job)?.queue_position(), Some(0));
    let running = {
        let runner = Arc::clone(&runner);
        let request = resumed(&job);
        tokio::spawn(async move { runner.job_resume(request).await })
    };
    until_held(&recogniser).await?;
    // The queued run holds every unit: a frame waits for it instead of failing.
    let framing = {
        let other = engine(&root, &recogniser);
        let session_id = session_id.clone();
        tokio::spawn(async move {
            other
                .frame_get(vsift::FrameGetRequest {
                    session: session_id,
                    target: vsift::FrameTarget::At {
                        at_micros: 5_000_000,
                        selection: vsift::FrameSelection::AtOrAfter,
                        tolerance_micros: None,
                    },
                    cancellation: Cancellation::new(),
                })
                .await
        })
    };
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(
        !framing.is_finished(),
        "the frame did not wait for the queued run"
    );
    // The held chunk ends; at the boundary the queued run gives way.
    recogniser.released.store(true, Ordering::SeqCst);
    let frame = framing.await?;
    assert!(frame.is_ok(), "{frame:?}");
    let report = running.await??;
    assert_eq!(report.status().state(), JobState::Succeeded);
    assert_eq!(report.outcome().revision().state(), RevisionState::Sealed);
    Ok(())
}

/// Fable review C-3: a foreground run that takes the root's whole capacity (a
/// four-thread stand-in on the default four-unit root) publishes its parts as
/// it goes: while it holds, a read sees the open revision with what it
/// published. Before the fix every part asked for a unit the run's own
/// reservation held, was refused, and the revision appeared only at the seal.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_whole_share_run_publishes_its_parts_as_it_goes() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser {
        threads: NonZeroU16::new(4),
        ..HeldRecogniser::default()
    };
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = looped_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let running = {
        let runner = Arc::clone(&runner);
        let request = published_as_it_goes(&session_id);
        tokio::spawn(async move { runner.retranscribe(request).await })
    };
    until_held(&recogniser).await?;
    let reader = engine(&root, &recogniser);
    let read = reader.transcript(whole(&session_id, None))?;
    assert_eq!(read.revision().state(), RevisionState::Open);
    assert_ne!(read.segments().len(), 0, "nothing was published");
    recogniser.released.store(true, Ordering::SeqCst);
    let outcome = running.await??;
    assert_eq!(outcome.revision().state(), RevisionState::Sealed);
    Ok(())
}

/// A queued `prepare` job interrupted while it ran (the caller stopped it at
/// its held chunk), so that it has an attempt and checkpoints behind it.
async fn interrupted_queued_job(
    runner: &Arc<Engine>,
    recogniser: &HeldRecogniser,
    session_id: &SessionId,
) -> Built<vsift::JobId> {
    let plan = runner.job_start(&JobStartRequest {
        session: session_id.clone(),
        mode: Some(JobMode::Queued),
        first: None,
        terms: None,
        language: vsift::LanguageChoice::Unsaid,
    })?;
    let job = plan.job_id().clone();
    let stop = Cancellation::new();
    let running = {
        let runner = Arc::clone(runner);
        let request = JobResumeRequest {
            cancellation: stop.clone(),
            ..resumed(&job)
        };
        tokio::spawn(async move { runner.job_resume(request).await })
    };
    until_held(recogniser).await?;
    stop.cancel();
    recogniser.released.store(true, Ordering::SeqCst);
    let _stopped = running.await?;
    let status = runner.job_status(&job)?;
    assert_eq!(status.state(), JobState::Interrupted);
    assert!(status.attempt() > 0);
    // The recogniser stays released: the next run of it goes through.
    Ok(job)
}

/// Waits, a minute at most, until a runner holds `job` waiting its turn.
async fn until_waiting(other: &Engine, job: &vsift::JobId) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let status = other.job_status(job)?;
        if status.live() && status.state() == JobState::Queued {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err("the resumed job never waited its turn as queued".into());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Fable review C-4: a queued job interrupted while it ran, and resumed, waits
/// its turn again as `queued` (another queued job holds the turn here), so
/// `job cancel` stops it, and `session close` then closes the session. Before
/// the fix it waited as `interrupted`, `job cancel` answered `BUSY` for as
/// long as it waited, and the close failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_resumed_queued_job_is_cancelled_while_it_waits_its_turn() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser::default();
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = looped_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let job = interrupted_queued_job(&runner, &recogniser, &session_id).await?;
    let store = vsift_infrastructure::FilesystemSessionStore::open_existing(root.path("sessions"))?;
    let turn = store
        .try_take_queue_turn()?
        .ok_or("another runner holds the queue turn")?;
    let waiting = {
        let runner = Arc::clone(&runner);
        let request = resumed(&job);
        tokio::spawn(async move { runner.job_resume(request).await })
    };
    let other = engine(&root, &recogniser);
    until_waiting(&other, &job).await?;
    assert_eq!(
        other.job_cancel(&job)?.outcome(),
        JobCancelOutcome::Requested
    );
    // However the stopped run reports itself, the job ends cancelled.
    let _stopped = waiting.await?;
    assert_eq!(other.job_status(&job)?.state(), JobState::Cancelled);
    let closing = {
        let other = engine(&root, &recogniser);
        let session_id = session_id.clone();
        tokio::task::spawn_blocking(move || other.close_session(&session_id))
    };
    assert_eq!(closing.await??.phase(), SessionPhase::Closed);
    drop(turn);
    Ok(())
}

/// Fable review C-4, the runner killed while it waits: the job stays `queued`
/// with its attempt and checkpoints, is reported resumable as `interrupted`,
/// and `job resume` continues it from its checkpoints once its turn comes.
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_waiter_that_dies_leaves_its_job_queued_and_resumable() -> TestResult {
    let root = OwnedRoot::new()?;
    let recogniser = HeldRecogniser::default();
    let runner = Arc::new(engine(&root, &recogniser));
    let clip = looped_clip(&root)?;
    let session_id = session(&runner, &clip).await?;
    let job = interrupted_queued_job(&runner, &recogniser, &session_id).await?;
    let store = vsift_infrastructure::FilesystemSessionStore::open_existing(root.path("sessions"))?;
    let turn = store
        .try_take_queue_turn()?
        .ok_or("another runner holds the queue turn")?;
    let waiting = {
        let runner = Arc::clone(&runner);
        let request = resumed(&job);
        tokio::spawn(async move { runner.job_resume(request).await })
    };
    let other = engine(&root, &recogniser);
    until_waiting(&other, &job).await?;
    // The runner dies: its task is dropped, and the owner lock goes with it.
    waiting.abort();
    let _ = waiting.await;
    let status = other.job_status(&job)?;
    assert_eq!(status.state(), JobState::Queued);
    assert!(!status.live());
    assert!(status.attempt() > 0);
    assert_eq!(status.resumability(), vsift::Resumability::Interrupted);
    drop(turn);
    let before = recogniser.calls.load(Ordering::SeqCst);
    let report = other.job_resume(resumed(&job)).await?;
    assert_eq!(report.status().state(), JobState::Succeeded);
    let heard = recogniser.calls.load(Ordering::SeqCst) - before;
    assert!(
        heard < 6,
        "the resumed run heard {heard} chunks again: its checkpoints were not used"
    );
    Ok(())
}

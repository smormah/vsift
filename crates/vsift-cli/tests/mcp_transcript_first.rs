//! Q14 (ADR 0033 D6, amended 2026-12-14; ADR 0039 section 6): what an
//! assistant over MCP meets while a watched `prepare` job runs. The transcript
//! runs first, so `job_status` shows its stream running and published while
//! the visual stream has not begun, and `transcript_get` and `search` answer,
//! partial, from the transcript's published part.
//!
//! The job runs in this test's process through the engine, with a
//! deterministic stand-in recogniser that holds at one chunk until the test
//! lets it go; the audio is decoded by real `FFmpeg` from a looped speech
//! fixture of the corpus. A `vsift mcp` server on the same session root reads
//! it, each tool call a CLI child process as in use. The test is opt-in:
//!
//! `cargo test -p vsift-cli --locked --test mcp_transcript_first -- --ignored`
//!
//! with `ffmpeg` and `ffprobe` on `PATH`.

mod mcp_client;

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

use mcp_client::McpClient;
use serde_json::{Value, json};
use vsift::{
    AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider, AsrProviderBuild, Cancellation,
    ChunkTime, Clock, ClockError, CueText, Engine, EngineConfig, EnginePorts, HostIsolation,
    IdentifierGenerationError, IdentifierSource, IngestRequest, JobMode, JobResumeRequest,
    JobStartRequest, JobState, LanguageTag, LocalAsrVerification, LocalAsrVerifier,
    ManagedRootLocation, MediaToolVerification, MediaToolVerifier, OperationId, PlannedChunk,
    ProgressObserver, ProviderChunkOutput, ProviderSegment, RecognizerIdentity,
    RetranscribePublication, SessionId, SessionRootLocation, Sha256Hex, SpeechPcm,
    SpeechRecognitionError, SpeechRecognizer, UserConfigurationLocation,
};

type TestResult = Result<(), Box<dyn Error>>;
type Built<T> = Result<T, Box<dyn Error>>;

const OWNED_PREFIX: &str = "vsift-mcp-transcript-first-test-";
const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const FIXED_SESSION: &str = "ses_0123456789abcdef0123456789abcdef";
/// The chunk the recogniser holds at: three chunks (to 80 s) publish first.
const HELD_AT: u32 = 3;
/// How long the test waits for any one thing the run should do.
const PATIENCE: Duration = Duration::from_secs(60);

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
}

impl SpeechRecognizer for HeldRecogniser {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        std::future::ready(identity())
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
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

/// Lets the recogniser go when dropped, so a test that fails while the run
/// holds ends instead of waiting for it forever.
struct LetGo(Arc<AtomicBool>);

impl Drop for LetGo {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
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

/// 140 s of speech (six R0 chunks), with its video: the 20 s F05 fixture of
/// the corpus looped without re-encoding.
fn looped_clip(root: &OwnedRoot) -> Built<PathBuf> {
    let clip = root.path("looped.mp4");
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/corpus/generated")
        .join("F05-speech.mp4");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-n", "-stream_loop", "6", "-i"])
        .arg(fixture)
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

async fn until_held(recogniser: &HeldRecogniser) -> TestResult {
    let deadline = Instant::now() + PATIENCE;
    while !recogniser.reached.load(Ordering::SeqCst) {
        if Instant::now() > deadline {
            return Err("the run never reached the held chunk".into());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Ok(())
}

/// The entry of `name` in a `job status` envelope's `data.streams`.
fn stream<'a>(status: &'a Value, name: &str) -> Built<&'a Value> {
    status["data"]["streams"]
        .as_array()
        .ok_or("no streams")?
        .iter()
        .find(|entry| entry["stream"] == name)
        .ok_or_else(|| format!("no {name} stream in {status}").into())
}

/// The streams' names in the order `job status` lists them.
fn order(status: &Value) -> Built<Vec<String>> {
    Ok(status["data"]["streams"]
        .as_array()
        .ok_or("no streams")?
        .iter()
        .filter_map(|entry| entry["stream"].as_str().map(str::to_owned))
        .collect())
}

/// Q14: in a watched run, an assistant over MCP reads the transcript while it
/// runs, before the video is indexed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn an_assistant_reads_the_transcript_before_the_video_is_indexed() -> TestResult {
    let root = OwnedRoot::new()?;
    let user = root.path("user");
    fs::create_dir(&user)?;
    let recogniser = HeldRecogniser::default();
    let _let_go = LetGo(Arc::clone(&recogniser.released));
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
        let request = JobResumeRequest {
            job: job.clone(),
            cancellation: Cancellation::new(),
            progress: ProgressObserver::none(),
            admission: vsift::AdmissionWait::Immediate,
            publication: RetranscribePublication::AtTheSeal,
        };
        tokio::spawn(async move { runner.job_resume(request).await })
    };
    until_held(&recogniser).await?;

    // The assistant's server, on the same root, follows the job until its
    // transcript stream is published (the runner records at most once a
    // second, and publishes as it goes).
    let mut client = McpClient::start(&root.path("sessions"), &user)?;
    let deadline = Instant::now() + PATIENCE;
    let status = loop {
        let status = client.envelope("job_status", json!({"job": job.as_str()}))?;
        let transcript = stream(&status, "transcript")?;
        if transcript["published_until_us"]
            .as_u64()
            .is_some_and(|until| until > 0)
        {
            break status;
        }
        if Instant::now() > deadline {
            return Err(format!("the transcript was never published: {status}").into());
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    assert_eq!(order(&status)?, ["transcript", "visual"], "{status}");
    assert_eq!(
        stream(&status, "transcript")?["state"],
        "running",
        "{status}"
    );
    let visual = stream(&status, "visual")?;
    assert_eq!(visual["state"], "not_started", "{status}");
    assert_eq!(visual["job_id"], Value::Null);

    // The reads answer, partial, from what is published.
    let session = session_id.as_str();
    let read = client.envelope(
        "transcript_get",
        json!({"session": session, "from_us": 0, "to_us": 140_000_000_u64}),
    )?;
    assert_eq!(read["status"], "partial", "{read}");
    assert_eq!(read["data"]["revision"]["state"], "open", "{read}");
    assert!(
        read["data"]["transcript_coverage"]["pending_ranges"]
            .as_array()
            .is_some_and(|ranges| !ranges.is_empty()),
        "{read}"
    );
    let hits = client.envelope("search", json!({"session": session, "query": "sentence"}))?;
    assert_eq!(hits["status"], "partial", "{hits}");
    client.close()?;

    recogniser.released.store(true, Ordering::SeqCst);
    let report = running.await??;
    assert_eq!(report.status().state(), JobState::Succeeded);
    assert!(
        report
            .status()
            .streams()
            .iter()
            .all(|stream| stream.state() == Some(JobState::Succeeded))
    );
    Ok(())
}

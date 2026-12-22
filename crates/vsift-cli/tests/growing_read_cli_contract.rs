//! Public CLI contract for a paged read of an open revision (ADR 0033, RV-1
//! finding 4): `transcript get` and `search` give `data.since` only on the
//! answer that ends the read, and a reader who follows the pages and then the
//! token is given every published segment exactly once. `handoff skeleton`
//! names the same open revision the reads cite (ADR 0038 section 1).
//!
//! The session and its parts are committed directly through the session store,
//! from a run recognised in memory by stand-ins, so the journey runs
//! everywhere without `FFmpeg`: the binary then reads the open revision
//! exactly as it reads one a running job publishes.
//!
//! The last test reads the same open revision over MCP (`vsift mcp`,
//! ADR 0039 sections 6 and 15) and checks that each answer is the CLI's.

mod mcp_client;

use std::{
    collections::BTreeSet,
    env,
    error::Error,
    fs,
    future::Future,
    num::{NonZeroU16, NonZeroU32},
    path::PathBuf,
    process::Output,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use assert_cmd::Command;
use serde_json::{Value, json};
use vsift_application::{
    AsrCancellation, AsrFailure, AsrRevisionRequest, AsrTranscription, CheckpointScope,
    InitializeSessionStorage, InitializeSessionStorageRequest, NoCheckpoints, NoProgress,
    RecognizerIdentity, RevisionStore, RunObserver, RunSoFar, SpeechAudioError, SpeechAudioSource,
    SpeechPcm, SpeechRecognitionError, SpeechRecognizer, TranscribeRangeRequest,
    build_open_asr_revision, transcribe_range_checkpointed, whole_file_source_segment,
};
use vsift_domain::{
    AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider, AsrProviderBuild, ChunkPlan,
    ChunkTime, CueText, DurabilityRequirement, JobId, LanguageTag, MAX_EARLY_AUDIO_MICROS,
    MediaTime, OperationId, PlannedChunk, ProviderChunkOutput, ProviderSegment, RecognitionKey,
    SessionId, Sha256Hex, StorageGeneration, TranscriptRevision,
};
use vsift_infrastructure::{FilesystemSessionStore, SourceSnapshot};

type TestResult = Result<(), Box<dyn Error>>;
type Built<T> = Result<T, Box<dyn Error>>;

const OWNED_PREFIX: &str = "vsift-growing-read-cli-";
const SESSION: &str = "ses_0123456789abcdef0123456789abcdef";
const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const JOB: &str = "job_0123456789abcdef0123456789abcdef";
const SECOND: u64 = 1_000_000;
const SOURCE_SECONDS: u64 = 120;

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

    fn sessions(&self) -> PathBuf {
        self.path("sessions")
    }
}

impl Drop for OwnedRoot {
    fn drop(&mut self) {
        if self
            .0
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(OWNED_PREFIX))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn identity() -> Built<RecognizerIdentity> {
    Ok(RecognizerIdentity {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(DIGEST)?),
        model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(DIGEST)?),
        decoding: AsrDecodingProfile::R0V1,
        threads: NonZeroU16::new(4).ok_or("zero")?,
        prompt_terms: None,
        given_language: None,
    })
}

/// Loud audio over every chunk's window.
struct Audio;

impl SpeechAudioSource for Audio {
    fn speech_pcm(
        &self,
        chunk: &PlannedChunk,
    ) -> impl Future<Output = Result<SpeechPcm, SpeechAudioError>> + Send {
        std::future::ready(
            usize::try_from(chunk.window().duration_micros() / 1_000 * 16)
                .map_err(|_| SpeechAudioError::ResourceLimit)
                .map(|count| SpeechPcm {
                    actual_start: chunk.window().start(),
                    samples: vec![3_000; count],
                }),
        )
    }
}

/// Each chunk says two sentences of its own, at 2 and 12 s into it, both
/// holding the word "signal".
struct Recogniser;

impl SpeechRecognizer for Recogniser {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        std::future::ready(identity().map_err(|_| SpeechRecognitionError::Io))
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        let segment = |start_ms: u64, end_ms: u64, words: String| {
            Ok::<_, SpeechRecognitionError>(ProviderSegment {
                start: ChunkTime::from_millis(start_ms).ok_or(SpeechRecognitionError::Io)?,
                end: ChunkTime::from_millis(end_ms).ok_or(SpeechRecognitionError::Io)?,
                text: Some(
                    CueText::new(words.clone(), words).map_err(|_| SpeechRecognitionError::Io)?,
                ),
                tokens: Vec::new(),
            })
        };
        let index = chunk.index();
        std::future::ready((|| {
            Ok(ProviderChunkOutput {
                language: LanguageTag::parse("en").ok(),
                segments: vec![
                    segment(2_000, 5_000, format!("signal {index} begins"))?,
                    segment(12_000, 15_000, format!("signal {index} goes on"))?,
                ],
            })
        })())
    }
}

struct NotCancelled;

impl AsrCancellation for NotCancelled {
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// Records what an open revision would hold after every chunk but the last.
struct Cuts(Mutex<Vec<Result<(AsrTranscription, MediaTime), AsrFailure>>>);

impl RunObserver for Cuts {
    fn publishes_as_it_goes(&self) -> bool {
        true
    }

    fn chunk_finished(&self, run: &RunSoFar<'_>) {
        if run.next().is_some()
            && let Ok(mut cuts) = self.0.lock()
        {
            cuts.push(run.open(MAX_EARLY_AUDIO_MICROS));
        }
    }
}

/// A session over a 120 s stand-in source with no transcript, its store, and
/// the open revision of every cut of a whole-source run of it.
struct Seeded {
    store: FilesystemSessionStore,
    session: SessionId,
    open: Vec<TranscriptRevision>,
    now: u64,
}

async fn seed(root: &OwnedRoot) -> Built<Seeded> {
    let media = root.path("stand-in.mp4");
    fs::write(&media, b"\0\0\0\x18ftypisomgrowing-read")?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let session = SessionId::parse(SESSION)?;
    let opener = OperationId::parse("op_0123456789abcdef")?;
    let store = FilesystemSessionStore::provision_default(root.sessions())?;
    let registration = store.register_session(&session, &opener, now)?;
    InitializeSessionStorage::new(store)
        .execute(InitializeSessionStorageRequest::new(
            session.clone(),
            opener,
            DurabilityRequirement::Ephemeral,
        ))
        .await?;
    drop(registration);
    let store = FilesystemSessionStore::open_existing(root.sessions())?;
    let snapshot = SourceSnapshot::stage(
        &store,
        &session,
        &OperationId::parse("op_1111111111111111")?,
        &media,
    )?;
    store.activate_source(
        &snapshot,
        &OperationId::parse("op_2222222222222222")?,
        StorageGeneration::INITIAL,
        now,
    )?;
    let source_id = snapshot.id().clone();
    drop(snapshot);
    let source =
        whole_file_source_segment(&source_id, MediaTime::from_micros(SOURCE_SECONDS * SECOND))?;
    let expected = identity()?;
    let cuts = Cuts(Mutex::new(Vec::new()));
    let key = RecognitionKey::new(Sha256Hex::parse(DIGEST)?);
    transcribe_range_checkpointed(
        TranscribeRangeRequest {
            source_segment: &source,
            range: source.range(),
            plan: ChunkPlan::R0,
            audio_stream: 1,
            expected: &expected,
        },
        CheckpointScope {
            checkpoints: &NoCheckpoints,
            key: &key,
            progress: &NoProgress,
            stopwatch: &vsift_application::StoppedStopwatch,
            seed: None,
            gate: None,
            observer: &cuts,
        },
        &Audio,
        &Recogniser,
        &NotCancelled,
    )
    .await?;
    let mut open = Vec::new();
    for cut in cuts.0.into_inner().map_err(|_| "poisoned")? {
        let (transcription, settled_until) = cut?;
        open.push(build_open_asr_revision(
            AsrRevisionRequest {
                session_id: &session,
                source_id: &source_id,
                source_segment: &source,
                number: NonZeroU32::MIN,
                transcription,
                splice: None,
            },
            settled_until,
        )?);
    }
    Ok(Seeded {
        store,
        session,
        open,
        now,
    })
}

impl Seeded {
    /// Commits `open` as part `number`, continuing the parts before it.
    fn publish(
        &self,
        generation: u64,
        open: &TranscriptRevision,
        number: u32,
        first: usize,
    ) -> TestResult {
        self.store.publish_part(
            &self.session,
            &OperationId::parse(format!("op_{:016x}", 0x3333_0000 + u64::from(number)))?,
            StorageGeneration::from_value(generation),
            open,
            &JobId::parse(JOB)?,
            NonZeroU32::new(number).ok_or("zero")?,
            first,
            self.now,
            vsift_application::CommitAdmission::Ordinary,
        )?;
        Ok(())
    }
}

/// Runs `vsift --json` with an isolated per-user base and the root's store,
/// and returns the successful answer's data.
fn vsift(root: &OwnedRoot, arguments: &[&str]) -> Built<Value> {
    let base = root.path("user");
    let output: Output = Command::cargo_bin("vsift")?
        .env("LOCALAPPDATA", &base)
        .env("XDG_CONFIG_HOME", &base)
        .env("HOME", &base)
        .arg("--session-root")
        .arg(root.sessions())
        .args(arguments)
        .arg("--json")
        .output()?;
    let value: Value = serde_json::from_slice(&output.stdout)?;
    assert!(value["error"].is_null(), "the command failed: {value}");
    Ok(value["data"].clone())
}

/// The segment ids of an answer's items, in order.
fn ids(data: &Value) -> Built<Vec<String>> {
    data["items"]
        .as_array()
        .ok_or("no items")?
        .iter()
        .map(|item| {
            item["segment_id"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| "an item without a segment id".into())
        })
        .collect()
}

/// Follows a plain read page by page (`first` the first page's arguments,
/// `--cursor` appended after it): every page but the last has no since token.
/// Returns the segment ids of every page and the last page's since token.
fn read_every_page(root: &OwnedRoot, first: &[&str]) -> Built<(Vec<String>, String)> {
    let mut given = Vec::new();
    let mut data = vsift(root, first)?;
    let mut pages = 1;
    loop {
        assert_eq!(data["revision"]["state"], "open");
        given.extend(ids(&data)?);
        let Some(cursor) = data["next_cursor"].as_str().map(str::to_owned) else {
            break;
        };
        assert!(
            data.get("since").is_none(),
            "page {pages} has a next page and a since token: {}",
            data["since"]
        );
        let mut arguments = first.to_vec();
        arguments.extend(["--cursor", cursor.as_str()]);
        data = vsift(root, &arguments)?;
        pages += 1;
    }
    assert!(pages > 1, "the read was not paged");
    let token = data["since"]["since_token"]
        .as_str()
        .ok_or("the last page has no since token")?
        .to_owned();
    assert_eq!(data["since"]["revision_state"], "open");
    Ok((given, token))
}

/// `transcript get` and `search` page an open revision; the since token of the
/// last page then gives exactly what was published after the read.
#[tokio::test]
async fn a_paged_read_of_an_open_revision_gives_its_since_token_on_the_last_page() -> TestResult {
    let root = OwnedRoot::new()?;
    let seeded = seed(&root).await?;
    assert_eq!(seeded.open.len(), 4);
    let first = &seeded.open[1];
    let later = &seeded.open[3];
    assert!(first.segments().len() >= 3, "too few segments to page");
    assert!(later.segments().len() > first.segments().len());
    seeded.publish(1, first, 1, 0)?;
    let published: Vec<String> = first
        .segments()
        .iter()
        .map(|segment| segment.id().as_str().to_owned())
        .collect();
    let added: Vec<String> = later
        .segments()
        .get(first.segments().len()..)
        .ok_or("the later cut is shorter")?
        .iter()
        .map(|segment| segment.id().as_str().to_owned())
        .collect();
    let to = (SOURCE_SECONDS * SECOND).to_string();

    let get = [
        "transcript",
        "get",
        SESSION,
        "--from",
        "0",
        "--to",
        to.as_str(),
        "--limit",
        "2",
    ];
    let (given, get_token) = read_every_page(&root, &get)?;
    assert_eq!(
        given, published,
        "the pages did not give every segment once"
    );

    let search = ["search", SESSION, "--query", "signal", "--limit", "1"];
    let (hits, search_token) = read_every_page(&root, &search)?;
    assert_eq!(
        hits.iter().collect::<BTreeSet<_>>(),
        published.iter().collect::<BTreeSet<_>>(),
        "the pages did not give every hit"
    );
    assert_eq!(hits.len(), published.len(), "a hit was given twice");

    // The run publishes its next part; each token reads exactly what it added.
    seeded.publish(2, later, 2, first.segments().len())?;
    let since = vsift(
        &root,
        &["transcript", "get", SESSION, "--since", &get_token],
    )?;
    assert_eq!(ids(&since)?, added);
    let since = vsift(
        &root,
        &[
            "search",
            SESSION,
            "--query",
            "signal",
            "--since",
            &search_token,
        ],
    )?;
    assert_eq!(ids(&since)?, added);
    Ok(())
}

/// ADR 0038 section 1 with ADR 0033 D2: while a background transcription
/// runs, a plain read cites its open revision, and the skeleton names that
/// same revision, so a handoff started from the skeleton and citing what the
/// read gave passes `handoff check --session`, also once the run has
/// published more.
#[tokio::test]
async fn a_skeleton_names_the_open_revision_a_read_cites() -> TestResult {
    let root = OwnedRoot::new()?;
    let seeded = seed(&root).await?;
    let (first, later) = (&seeded.open[1], &seeded.open[3]);
    seeded.publish(1, first, 1, 0)?;

    let to = (SOURCE_SECONDS * SECOND).to_string();
    let read = vsift(
        &root,
        &["transcript", "get", SESSION, "--from", "0", "--to", &to],
    )?;
    assert_eq!(read["revision"]["state"], "open");
    let read_revision = read["revision"]["revision_id"].clone();
    let cited = ids(&read)?;
    let cited = cited
        .get(..2)
        .ok_or("the read gave fewer than two segments")?;

    let skeleton = vsift(
        &root,
        &[
            "handoff",
            "skeleton",
            SESSION,
            "--question",
            "What does the speaker say first?",
        ],
    )?;
    let mut handoff = skeleton["handoff"].clone();
    assert_eq!(
        handoff["session"]["revision_id"], read_revision,
        "the skeleton names another revision than the read cites"
    );
    assert_eq!(handoff["capabilities"]["transcript_basis"], "local_asr");

    handoff["status"] = "partial".into();
    handoff["claims"] = serde_json::json!([{
        "id": "c1", "section": "actual", "kind": "observed", "support": "supported",
        "certainty": "medium", "statement": "The speaker says signal 0 begins, then goes on.",
        "citations": ["e1", "e2"]
    }]);
    handoff["citations"] = serde_json::json!([
        {"id": "e1", "type": "transcript_segment", "segment_id": cited[0]},
        {"id": "e2", "type": "transcript_segment", "segment_id": cited[1]}
    ]);
    handoff["gaps"] = serde_json::json!([
        {"kind": "image_access", "reason": "image_access_unavailable", "note": null}
    ]);
    let report = root.path("report.md");
    fs::write(
        &report,
        format!(
            "## Problem\n\nThe speaker says signal 0 begins [c1: e1, e2].\n\n\
             ```vsift-handoff\n{handoff}\n```\n"
        ),
    )?;
    let report = report.to_str().ok_or("a non-UTF-8 temporary path")?;
    let check = ["handoff", "check", "--session", SESSION, "--file", report];

    let checked = vsift(&root, &check)?;
    assert_eq!(checked["valid"], true, "{checked}");
    assert_eq!(checked["session"]["resolved"], true, "{checked}");

    // The run publishes its next part: what the handoff cites still resolves.
    seeded.publish(2, later, 2, first.segments().len())?;
    let checked = vsift(&root, &check)?;
    assert_eq!(checked["valid"], true, "{checked}");
    assert_eq!(checked["session"]["resolved"], true, "{checked}");
    Ok(())
}

/// ADR 0031 note of 2026-11-18: `transcript speakers` refuses a revision that is still
/// open, whatever is installed, with `BUSY` naming the job that publishes it, its `job
/// status` as the suggested command and a fixed remediation; nothing is committed, and
/// a read of the open revision carries no speaker labels.
#[tokio::test]
async fn transcript_speakers_refuses_an_open_revision_and_names_its_job() -> TestResult {
    let root = OwnedRoot::new()?;
    let seeded = seed(&root).await?;
    let first = seeded.open.get(1).ok_or("no second cut")?;
    seeded.publish(1, first, 1, 0)?;
    let base = root.path("user");
    let output: Output = Command::cargo_bin("vsift")?
        .env("LOCALAPPDATA", &base)
        .env("XDG_CONFIG_HOME", &base)
        .env("HOME", &base)
        .arg("--session-root")
        .arg(root.sessions())
        .args(["transcript", "speakers", SESSION, "--json"])
        .output()?;
    assert!(!output.status.success());
    let refused: Value = serde_json::from_slice(&output.stdout)?;
    // The contract's example is this answer, byte for byte in meaning.
    let example: Value = serde_json::from_str(&fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../schemas/v1/examples/transcript-speakers.revision-open.json"),
    )?)?;
    assert_eq!(refused, example);
    assert_eq!(
        refused["error"]["remediation"][0]["summary"],
        vsift_contract::SPEAKERS_REVISION_OPEN_REMEDIATION
    );
    let read = vsift(
        &root,
        &[
            "transcript",
            "get",
            SESSION,
            "--from",
            "0",
            "--to",
            "120000000",
        ],
    )?;
    assert!(read.get("speakers").is_none());
    Ok(())
}

/// ADR 0039, its Q3b amendment: over MCP, `speakers` on a revision that is still
/// being transcribed is the CLI's own `BUSY` refusal, naming the job for
/// `job_status`, and nothing is committed.
#[tokio::test]
async fn over_mcp_speakers_refuses_an_open_revision_as_the_cli_does() -> TestResult {
    let root = OwnedRoot::new()?;
    let seeded = seed(&root).await?;
    let first = seeded.open.get(1).ok_or("no second cut")?;
    seeded.publish(1, first, 1, 0)?;
    let user = root.path("user");
    let mut client = mcp_client::McpClient::start(&root.sessions(), &user)?;
    let to = SOURCE_SECONDS * SECOND;
    let result = client.call(
        "speakers",
        json!({"session": SESSION, "from_us": 0, "to_us": to}),
    )?;
    assert_eq!(result["isError"], true, "{result}");
    let refused = &result["structuredContent"];
    assert_eq!(refused["error"]["code"], "BUSY", "{refused}");
    assert_eq!(
        refused["error"]["remediation"][0]["summary"],
        vsift_contract::SPEAKERS_REVISION_OPEN_REMEDIATION
    );
    assert_eq!(
        *refused,
        mcp_client::cli_envelope(
            &root.sessions(),
            &user,
            &[
                "transcript",
                "speakers",
                SESSION,
                "--from",
                "0",
                "--to",
                &to.to_string(),
            ],
        )?
    );
    let read = client.envelope(
        "transcript_get",
        json!({"session": SESSION, "from_us": 0, "to_us": to}),
    )?;
    assert!(read["data"].get("speakers").is_none(), "{read}");
    assert!(client.close()?.success());
    Ok(())
}

/// ADR 0039 sections 6 and 15: over MCP, `transcript_get` and `search` read
/// a revision that is still being transcribed exactly as the CLI does. The
/// answer is `partial`, names what is pending, and gives a since token on
/// its last page; the token then reads only what was published after it.
#[tokio::test]
#[allow(
    clippy::too_many_lines,
    reason = "one journey: each read over MCP is compared with the CLI's answer"
)]
async fn over_mcp_an_open_revision_is_read_while_it_grows() -> TestResult {
    let root = OwnedRoot::new()?;
    let seeded = seed(&root).await?;
    let first = &seeded.open[1];
    let later = &seeded.open[3];
    seeded.publish(1, first, 1, 0)?;
    let added: Vec<String> = later
        .segments()
        .get(first.segments().len()..)
        .ok_or("the later cut is shorter")?
        .iter()
        .map(|segment| segment.id().as_str().to_owned())
        .collect();
    let user = root.path("user");
    let mut client = mcp_client::McpClient::start(&root.sessions(), &user)?;
    let to = SOURCE_SECONDS * SECOND;
    let to_text = to.to_string();

    let read = client.envelope(
        "transcript_get",
        json!({"session": SESSION, "from_us": 0, "to_us": to, "limit": 100}),
    )?;
    assert_eq!(read["status"], "partial", "{read}");
    assert_eq!(read["data"]["revision"]["state"], "open");
    assert!(
        read["data"]["transcript_coverage"]["pending_ranges"]
            .as_array()
            .is_some_and(|ranges| !ranges.is_empty()),
        "{read}"
    );
    assert_eq!(
        read,
        mcp_client::cli_envelope(
            &root.sessions(),
            &user,
            &[
                "transcript",
                "get",
                SESSION,
                "--from",
                "0",
                "--to",
                &to_text,
                "--limit",
                "100",
                "--view",
                "brief",
            ],
        )?
    );
    let get_token = read["data"]["since"]["since_token"]
        .as_str()
        .ok_or("no since token")?
        .to_owned();

    let hits = client.envelope(
        "search",
        json!({"session": SESSION, "query": "signal", "limit": 100}),
    )?;
    assert_eq!(hits["status"], "partial", "{hits}");
    assert_eq!(
        hits,
        mcp_client::cli_envelope(
            &root.sessions(),
            &user,
            &[
                "search", SESSION, "--query", "signal", "--limit", "100", "--view", "brief"
            ],
        )?
    );
    let search_token = hits["data"]["since"]["since_token"]
        .as_str()
        .ok_or("no since token")?
        .to_owned();

    seeded.publish(2, later, 2, first.segments().len())?;
    let since = client.envelope(
        "transcript_get",
        json!({"session": SESSION, "since": get_token}),
    )?;
    assert_eq!(ids(&since["data"])?, added);
    assert_eq!(
        since,
        mcp_client::cli_envelope(
            &root.sessions(),
            &user,
            &[
                "transcript",
                "get",
                SESSION,
                "--since",
                &get_token,
                "--view",
                "brief"
            ],
        )?
    );
    let since = client.envelope(
        "search",
        json!({"session": SESSION, "query": "signal", "since": search_token}),
    )?;
    assert_eq!(ids(&since["data"])?, added);
    assert_eq!(
        since,
        mcp_client::cli_envelope(
            &root.sessions(),
            &user,
            &[
                "search",
                SESSION,
                "--query",
                "signal",
                "--since",
                &search_token,
                "--view",
                "brief",
            ],
        )?
    );
    assert!(client.close()?.success());
    Ok(())
}

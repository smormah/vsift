//! Public contract of `vsift mcp` (ADR 0039 section 15): a scripted MCP
//! client drives the built binary over its standard streams. It initializes,
//! lists the tools against the frozen catalogue (`schemas/mcp-v1/tools.json`),
//! and calls them, checking that each answer is the CLI's own v1 envelope for
//! the same arguments. No real engine and no network: sessions are seeded
//! through the session store, and `PATH` is empty.
//!
//! The runner test holds planner's condition 3: `start_transcription`
//! answers within the runner handshake's bound while its background runner is
//! still alive, on every system CI runs.

mod mcp_client;

use std::{
    env,
    error::Error,
    fs,
    future::Future,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use mcp_client::{McpClient, cli_envelope};
use serde_json::{Value, json};
use vsift::{
    DurabilityRequirement, MediaTime, OperationId, SessionId, StorageGeneration, TimeRange,
};
use vsift_application::{InitializeSessionStorage, InitializeSessionStorageRequest, JobStore};
use vsift_infrastructure::{FilesystemSessionStore, SourceSnapshot};

type TestResult = Result<(), Box<dyn Error>>;
type Built<T> = Result<T, Box<dyn Error>>;

const OWNED_PREFIX: &str = "vsift-mcp-cli-";
const SESSION: &str = "ses_0123456789abcdef0123456789abcdef";
const PLACEHOLDER_SOURCE: &[u8] = b"\0\0\0\x18ftypisommcp-cli-source";
const SECOND: u64 = 1_000_000;

/// `job start`'s runner handshake bound (ADR 0033), plus the time a loaded CI
/// runner may take to start two processes before the handshake begins.
const ANSWER_WHILE_RUNNER_LIVES: Duration = Duration::from_secs(10 + 10);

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

    fn user(&self) -> PathBuf {
        self.path("user")
    }

    fn client(&self) -> Built<McpClient> {
        McpClient::start(&self.sessions(), &self.user())
    }

    fn cli(&self, arguments: &[&str]) -> Built<Value> {
        cli_envelope(&self.sessions(), &self.user(), arguments)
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

fn now() -> Built<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

fn block_on<T>(future: impl Future<Output = T>) -> Built<T> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()?
        .block_on(future))
}

/// Opens one session over a placeholder source through the store, as
/// `ingest` would, without any provider.
fn seed_session(root: &OwnedRoot) -> Built<SessionId> {
    let source = root.path("placeholder.mp4");
    fs::write(&source, PLACEHOLDER_SOURCE)?;
    let now = now()?;
    let session = SessionId::parse(SESSION)?;
    let opener = OperationId::parse("op_0123456789abcdef")?;
    let store = FilesystemSessionStore::provision_default(root.sessions())?;
    let registration = store.register_session(&session, &opener, now)?;
    block_on(
        InitializeSessionStorage::new(store).execute(InitializeSessionStorageRequest::new(
            session.clone(),
            opener,
            DurabilityRequirement::Ephemeral,
        )),
    )??;
    drop(registration);
    let store = FilesystemSessionStore::open_existing(root.sessions())?;
    let snapshot = SourceSnapshot::stage(
        &store,
        &session,
        &OperationId::parse("op_1111111111111111")?,
        &source,
    )?;
    store.activate_source(
        &snapshot,
        &OperationId::parse("op_2222222222222222")?,
        StorageGeneration::INITIAL,
        now,
    )?;
    Ok(session)
}

fn frozen_catalogue() -> Built<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/mcp-v1/tools.json");
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

/// ADR 0039 sections 3 and 9: the server names itself and its version, gives
/// the method in its instructions, and lists exactly the frozen catalogue.
#[test]
fn initialize_and_the_tool_list_are_the_published_contract() -> TestResult {
    let root = OwnedRoot::new()?;
    let mut client = root.client()?;
    let info = &client.initialized["serverInfo"];
    assert_eq!(info["name"], "vsift");
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    assert!(client.initialized["capabilities"]["tools"].is_object());
    let instructions = client.initialized["instructions"]
        .as_str()
        .ok_or("no instructions")?;
    for needed in [
        "start_transcription",
        "pixels_inspected",
        "handoff_check",
        "session_close",
    ] {
        assert!(instructions.contains(needed), "instructions lack {needed}");
    }
    let listed = client.request("tools/list", json!({}))?;
    assert_eq!(
        listed["tools"],
        frozen_catalogue()?,
        "the tool list changed: a change of MCP contract 1 updates schemas/mcp-v1/tools.json \
         and docs/contracts/mcp-v1.md together"
    );
    assert!(client.close()?.success());
    Ok(())
}

/// ADR 0039 section 4: a typed `VSift` failure is a tool error carrying the
/// CLI's own envelope; an unknown tool is the protocol's `-32602`; arguments
/// outside the schema and a relative path are refused before any command runs.
#[test]
fn failures_are_tool_errors_and_only_an_unknown_tool_is_a_protocol_error() -> TestResult {
    let root = OwnedRoot::new()?;
    seed_session(&root)?;
    let mut client = root.client()?;

    let unknown = "ses_ffffffffffffffffffffffffffffffff";
    let result = client.call("session_status", json!({"session": unknown}))?;
    assert_eq!(result["isError"], true);
    let envelope = &result["structuredContent"];
    assert_eq!(envelope["status"], "failed");
    assert!(envelope["error"]["code"].is_string());
    assert_eq!(*envelope, root.cli(&["session", "status", unknown])?);

    let id = client.send_request("tools/call", json!({"name": "watch", "arguments": {}}))?;
    let answer = client.answer(id, mcp_client::ANSWER_BOUND)?;
    assert_eq!(answer["error"]["code"], -32602, "{answer}");

    // Arguments outside the schema are a tool error the assistant can
    // correct (MCP 2025-11-25; the planner's ruling of 2026-12-03), never a
    // protocol error, and the answer never repeats the value.
    let planted = "planted-value-7f3a";
    for arguments in [
        json!({"session": SESSION, "extra": planted}),
        json!({"session": [planted]}),
        json!({}),
    ] {
        let result = client.call("session_status", arguments)?;
        assert_eq!(result["isError"], true, "{result}");
        let envelope = &result["structuredContent"];
        assert_eq!(envelope["error"]["code"], "INVALID_ARGUMENT", "{envelope}");
        assert_eq!(envelope["command"], "session.status");
        assert!(
            !result.to_string().contains(planted),
            "the answer repeats the value: {result}"
        );
    }

    let before = fs::read_dir(root.sessions())?.count();
    let result = client.call("open_recording", json!({"path": "placeholder.mp4"}))?;
    assert_eq!(result["isError"], true);
    let envelope = &result["structuredContent"];
    assert_eq!(envelope["command"], "ingest");
    assert_eq!(envelope["error"]["code"], "INVALID_ARGUMENT");
    assert!(
        envelope["error"]["remediation"][0]["summary"]
            .as_str()
            .is_some_and(|summary| summary.contains("absolute path")),
        "{envelope}"
    );
    assert_eq!(
        fs::read_dir(root.sessions())?.count(),
        before,
        "the refusal wrote something"
    );
    assert!(client.close()?.success());
    Ok(())
}

/// ADR 0039 section 2: a value that looks like an option stays a value, and
/// a path with spaces and non-ASCII characters reaches the command whole.
#[test]
fn values_never_become_options_and_paths_arrive_whole() -> TestResult {
    let root = OwnedRoot::new()?;
    seed_session(&root)?;
    let mut client = root.client()?;

    // A job id of `--help` is an invalid identity, not the help text.
    let envelope = client.envelope("job_status", json!({"job": "--help"}))?;
    assert_eq!(envelope["error"]["code"], "INVALID_ARGUMENT", "{envelope}");

    let envelope = client.envelope("search", json!({"session": SESSION, "query": "--version"}))?;
    assert_eq!(
        envelope,
        root.cli(&["search", SESSION, "--query=--version", "--view", "brief"])?
    );

    let folder = root.path("a folder with spaces");
    fs::create_dir(&folder)?;
    let video = folder.join("démo vidéo.mp4");
    fs::write(&video, PLACEHOLDER_SOURCE)?;
    let path = video.to_str().ok_or("not UTF-8")?;
    let envelope = client.envelope("open_recording", json!({"path": path}))?;
    let direct = root.cli(&["ingest", path])?;
    assert_eq!(envelope["status"], direct["status"], "{envelope} {direct}");
    assert_eq!(envelope["error"]["code"], direct["error"]["code"]);
    assert!(client.close()?.success());
    Ok(())
}

/// ADR 0039 sections 3 and 4 with ADR 0038 section 1: the session, skeleton
/// and check tools answer exactly what their commands answer, and a skeleton
/// passes the check it is fed to.
#[test]
fn session_and_handoff_tools_answer_what_their_commands_answer() -> TestResult {
    let root = OwnedRoot::new()?;
    seed_session(&root)?;
    let mut client = root.client()?;

    let envelope = client.envelope("session_status", json!({"session": SESSION}))?;
    assert_eq!(envelope["status"], "complete", "{envelope}");
    assert_eq!(envelope, root.cli(&["session", "status", SESSION])?);

    let question = "What does the recording show?";
    let skeleton = client.envelope(
        "handoff_skeleton",
        json!({"session": SESSION, "question": question}),
    )?;
    assert_eq!(skeleton["status"], "complete", "{skeleton}");
    assert_eq!(
        skeleton,
        root.cli(&["handoff", "skeleton", SESSION, "--question", question])?
    );

    let draft = skeleton["data"]["handoff"].clone();
    assert!(draft.is_object(), "{skeleton}");
    let checked = client.envelope("handoff_check", json!({"session": SESSION, "draft": draft}))?;
    assert_eq!(checked["status"], "complete", "{checked}");

    let closed = client.envelope("session_close", json!({"session": SESSION}))?;
    assert_eq!(closed["status"], "complete", "{closed}");
    let after = client.envelope("session_status", json!({"session": SESSION}))?;
    assert_eq!(after["data"]["state"], "closed", "{after}");
    assert!(client.close()?.success());
    Ok(())
}

/// Planner's condition 3 (ADR 0039 sections 2 and 15; L-229): the answer of
/// `start_transcription` arrives within the runner handshake's bound while
/// its background runner is still alive, so the runner holds none of the
/// call's pipes; and the runner outlives both the call and the server. The
/// queued runner waits behind a job this test holds as its owner, so it stays
/// alive until the job is cancelled. CI runs it on Windows, Linux and macOS.
#[test]
fn start_transcription_answers_while_its_runner_is_still_alive() -> TestResult {
    let root = OwnedRoot::new()?;
    let session = seed_session(&root)?;
    let store = FilesystemSessionStore::open_existing(root.sessions())?;
    let ahead = vsift_application::prepare_spec(
        &session,
        vsift_domain::JobMode::Queued,
        Some(TimeRange::new(
            MediaTime::from_micros(0),
            MediaTime::from_micros(30 * SECOND),
        )?),
        None,
    )?;
    let (owner, created) = store.open_or_create(&ahead, now()?)?;
    assert!(created);
    store.enqueue_job(&session, &ahead.job_id, now()?.saturating_sub(3_600))?;

    let mut client = root.client()?;
    let started = Instant::now();
    let id = client.send_request(
        "tools/call",
        json!({"name": "start_transcription", "arguments": {"session": SESSION, "mode": "queued"}}),
    )?;
    let answer = client.answer(id, Duration::from_secs(60))?;
    let elapsed = started.elapsed();
    let result = answer.get("result").ok_or("no result")?;
    let envelope = &result["structuredContent"];
    assert_eq!(result["isError"], false, "{answer}");
    assert_eq!(
        envelope["data"]["start"]["runner"], "background",
        "{envelope}"
    );
    let job = envelope["data"]["job"]["job_id"]
        .as_str()
        .ok_or("no job")?
        .to_owned();
    assert_ne!(job, ahead.job_id.as_str());
    assert!(
        elapsed < ANSWER_WHILE_RUNNER_LIVES,
        "start_transcription answered after {elapsed:?}"
    );

    let status = client.envelope("job_status", json!({"job": job}))?;
    assert_eq!(status["data"]["state"], "queued", "{status}");
    assert_eq!(status["data"]["live_owner"], true, "{status}");
    assert!(client.close()?.success());

    // The server is gone; the runner is not.
    let status = root.cli(&["job", "status", &job])?;
    assert_eq!(status["data"]["live_owner"], true, "{status}");

    let cancelled = root.cli(&["job", "cancel", &job])?;
    assert_eq!(cancelled["status"], "complete", "{cancelled}");
    let waited = Instant::now();
    loop {
        let status = root.cli(&["job", "status", &job])?;
        if status["data"]["live_owner"] == false && status["data"]["state"] != "queued" {
            assert_eq!(status["data"]["state"], "cancelled", "{status}");
            break;
        }
        if waited.elapsed() > Duration::from_secs(30) {
            return Err(format!("the runner never settled: {status}").into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(owner);
    Ok(())
}

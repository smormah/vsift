//! Public contract of `vsift mcp` (ADR 0039 section 15): a scripted MCP
//! client drives the built binary over its standard streams. It initializes,
//! lists the tools against the frozen catalogue (`schemas/mcp-v1/tools.json`),
//! and calls them, checking that each answer is the CLI's own v1 envelope for
//! the same arguments. No real engine and no network: sessions are seeded
//! through the session store, and `PATH` is empty.
//!
//! The runner test holds planner's condition 3: `start_transcription`
//! answers within the runner handshake's bound while its background runner is
//! still alive, on every system CI runs. On Unix, two more show that a
//! closed connection and a cancelled call stop the running command cleanly
//! (the review of #662, condition 2).

mod mcp_client;
mod provider_processes;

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
        "speakers",
        "name_speaker",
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

    // `arguments` that are not an object never reach the server's tools: the
    // protocol crate answers a protocol error (`-32601` in rmcp 3.12.1), and
    // never repeats the value (the review of #662, condition 7).
    for arguments in [json!("planted-text-41d2"), json!(["planted-text-41d2"])] {
        let id = client.send_request(
            "tools/call",
            json!({"name": "session_status", "arguments": arguments}),
        )?;
        let answer = client.answer(id, mcp_client::ANSWER_BOUND)?;
        assert!(answer["error"]["code"].is_i64(), "{answer}");
        assert!(answer.get("result").is_none(), "{answer}");
        assert!(
            !answer.to_string().contains("planted-text-41d2"),
            "{answer}"
        );
    }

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

    // A language code the recognizer does not have gets the command's own
    // refusal: the server adds no rule of its own.
    let result = client.call(
        "start_transcription",
        json!({"session": SESSION, "language": "english"}),
    )?;
    assert_eq!(result["isError"], true, "{result}");
    let envelope = &result["structuredContent"];
    assert_eq!(envelope["error"]["code"], "INVALID_ARGUMENT", "{envelope}");
    assert_eq!(
        *envelope,
        root.cli(&["job", "start", SESSION, "--language=english"])?
    );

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

/// The Q3b amendment of ADR 0039: `speakers` labels at most 60 minutes in one
/// call, refused before any command runs, without repeating the values; within
/// the bound it answers what `transcript speakers` answers for the same range;
/// and `name_speaker` takes a name or `clear`, never both.
#[test]
fn speakers_is_bounded_and_name_speaker_takes_a_name_or_clear() -> TestResult {
    let root = OwnedRoot::new()?;
    seed_session(&root)?;
    let mut client = root.client()?;

    let result = client.call(
        "speakers",
        json!({"session": SESSION, "from_us": 7, "to_us": 3_600_000_008_u64}),
    )?;
    assert_eq!(result["isError"], true, "{result}");
    let envelope = &result["structuredContent"];
    assert_eq!(envelope["command"], "transcript.speakers");
    assert_eq!(envelope["error"]["code"], "INVALID_ARGUMENT");
    assert!(
        envelope["error"]["remediation"][0]["summary"]
            .as_str()
            .is_some_and(|summary| summary.contains("at most 60 minutes")),
        "{envelope}"
    );
    assert!(!result.to_string().contains("3600000008"), "{result}");

    // Within the bound the CLI answers, here that the session has no
    // transcript to label, exactly as for a person.
    let within = client.envelope(
        "speakers",
        json!({"session": SESSION, "from_us": 0, "to_us": 3_600_000_000_u64, "speakers": 2}),
    )?;
    assert_eq!(within["status"], "failed", "{within}");
    assert_eq!(
        within,
        root.cli(&[
            "transcript",
            "speakers",
            SESSION,
            "--from",
            "0",
            "--to",
            "3600000000",
            "--speakers",
            "2",
        ])?
    );

    let planted = "planted-name-5c1e";
    let both = client.call(
        "name_speaker",
        json!({"session": SESSION, "label": "S2", "name": planted, "clear": true}),
    )?;
    assert_eq!(both["isError"], true, "{both}");
    assert_eq!(
        both["structuredContent"]["command"],
        "transcript.name-speaker"
    );
    assert_eq!(
        both["structuredContent"]["error"]["code"],
        "INVALID_ARGUMENT"
    );
    assert!(!both.to_string().contains(planted), "{both}");

    let unlabelled = client.envelope(
        "name_speaker",
        json!({"session": SESSION, "label": "S2", "name": "Alice Example"}),
    )?;
    assert_eq!(unlabelled["status"], "failed", "{unlabelled}");
    assert_eq!(
        unlabelled,
        root.cli(&[
            "transcript",
            "name-speaker",
            SESSION,
            "--label",
            "S2",
            "--name",
            "Alice Example",
        ])?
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
    let skeleton_result = client.call(
        "handoff_skeleton",
        json!({"session": SESSION, "question": question}),
    )?;
    let skeleton = skeleton_result["structuredContent"].clone();
    assert_eq!(skeleton["status"], "complete", "{skeleton}");
    // #711: the skeleton's answer shows the skill's own check image, the
    // bytes the binary embeds for `skill install`, after the envelope's text.
    assert_eq!(attached_images(&skeleton_result)?, vec![check_image()?]);
    assert_eq!(skeleton_result["content"][0]["type"], "text");
    assert_eq!(
        skeleton,
        root.cli(&["handoff", "skeleton", SESSION, "--question", question])?
    );

    let draft = skeleton["data"]["handoff"].clone();
    assert!(draft.is_object(), "{skeleton}");
    let checked_result = client.call(
        "handoff_check",
        json!({"session": SESSION, "draft": draft.clone()}),
    )?;
    let checked = checked_result["structuredContent"].clone();
    assert_eq!(checked["status"], "complete", "{checked}");
    // G3 of the trial on rc.2: a valid check hands back the block it checked,
    // whose JSON is the draft, for the assistant to end its reply with.
    let texts = text_blocks(&checked_result)?;
    assert_eq!(texts.len(), 2, "{checked_result}");
    let handed_back = texts
        .get(1)
        .and_then(|text| text.split_once("```vsift-handoff\n"))
        .and_then(|(_, rest)| rest.split_once("\n```"))
        .map(|(block, _)| block)
        .ok_or("no checked block handed back")?;
    assert_eq!(serde_json::from_str::<Value>(handed_back)?, draft);
    // #703: the draft is checked as the one block of a report, so a valid
    // draft passes, exactly as `handoff check` answers that report.
    assert_eq!(checked["data"]["valid"], true, "{checked}");
    assert_eq!(checked["data"]["errors"], json!([]), "{checked}");
    let report = root.path("report.md");
    fs::write(
        &report,
        format!(
            "```vsift-handoff\n{}\n```\n",
            serde_json::to_string(&draft)?
        ),
    )?;
    let report = report.to_str().ok_or("the report path is not UTF-8")?;
    assert_eq!(
        checked,
        root.cli(&["handoff", "check", "--session", SESSION, "--file", report])?
    );
    // An invalid draft is refused for what is wrong in it, never for a
    // missing block.
    let mut invalid = draft;
    invalid["handoff_version"] = json!("2");
    let refused_result = client.call(
        "handoff_check",
        json!({"session": SESSION, "draft": invalid}),
    )?;
    let refused = refused_result["structuredContent"].clone();
    assert_eq!(refused["data"]["valid"], false, "{refused}");
    assert_eq!(text_blocks(&refused_result)?.len(), 1, "{refused_result}");
    let rules: Vec<&str> = refused["data"]["errors"]
        .as_array()
        .ok_or("no errors")?
        .iter()
        .filter_map(|finding| finding["rule"].as_str())
        .collect();
    assert!(!rules.is_empty(), "{refused}");
    assert!(!rules.contains(&"handoff_block_missing"), "{refused}");

    let closed = client.envelope("session_close", json!({"session": SESSION}))?;
    assert_eq!(closed["status"], "complete", "{closed}");
    let after = client.envelope("session_status", json!({"session": SESSION}))?;
    assert_eq!(after["data"]["state"], "closed", "{after}");
    assert!(client.close()?.success());
    // ADR 0039 section 7 as amended on 2026-12-14: closing deletes nothing;
    // the closed session's files go at the person's next `session clean`.
    assert!(listed(&root)?.contains(&SESSION.to_owned()));
    let cleaned = root.cli(&["session", "clean", "--expired"])?;
    assert_eq!(cleaned["status"], "complete", "{cleaned}");
    assert!(!listed(&root)?.contains(&SESSION.to_owned()));
    Ok(())
}

/// A report must not say "closed" of a session that is open: a valid draft
/// that says so is handed back with the close asked for first, until the
/// session is closed; a second close would only fail.
#[test]
fn a_valid_closed_draft_asks_for_the_close_until_the_session_is_closed() -> TestResult {
    let root = OwnedRoot::new()?;
    seed_session(&root)?;
    let mut client = root.client()?;
    let skeleton = client.envelope(
        "handoff_skeleton",
        json!({"session": SESSION, "question": "What does the recording show?"}),
    )?;
    let mut draft = skeleton["data"]["handoff"].clone();
    draft["lifecycle"]["action"] = json!("closed");
    let arguments = json!({"session": SESSION, "draft": draft});
    let asks_for_the_close = |result: &Value| -> Built<bool> {
        assert_eq!(
            result["structuredContent"]["data"]["valid"], true,
            "{result}"
        );
        let texts = text_blocks(result)?;
        let handed_back = texts.get(1).ok_or("no checked block handed back")?;
        assert!(handed_back.contains("```vsift-handoff\n"), "{handed_back}");
        Ok(handed_back.contains("Call session_close now"))
    };

    let checked = client.call("handoff_check", arguments.clone())?;
    assert!(asks_for_the_close(&checked)?, "{checked}");
    let closed = client.envelope("session_close", json!({"session": SESSION}))?;
    assert_eq!(closed["status"], "complete", "{closed}");

    let again = client.call("handoff_check", arguments)?;
    assert_eq!(
        again["structuredContent"]["data"]["session"]["gap"], "session_closed",
        "{again}"
    );
    assert!(!asks_for_the_close(&again)?, "{again}");
    let second = client.envelope("session_close", json!({"session": SESSION}))?;
    assert_eq!(second["status"], "failed", "{second}");
    assert!(client.close()?.success());
    Ok(())
}

/// The session ids `session list` shows.
fn listed(root: &OwnedRoot) -> Built<Vec<String>> {
    let list = root.cli(&["session", "list"])?;
    Ok(list["data"]["items"]
        .as_array()
        .ok_or("no session list")?
        .iter()
        .filter_map(|item| item["session_id"].as_str().map(str::to_owned))
        .collect())
}

/// The text of each text block of a tool result, in order.
fn text_blocks(result: &Value) -> Built<Vec<String>> {
    Ok(result["content"]
        .as_array()
        .ok_or("no content")?
        .iter()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str().map(str::to_owned))
        .collect())
}

/// The bytes of each image block of a tool result, in order.
fn attached_images(result: &Value) -> Built<Vec<Vec<u8>>> {
    use base64::Engine as _;
    let mut images = Vec::new();
    for block in result["content"].as_array().ok_or("no content")? {
        if block["type"] == "image" {
            assert_eq!(block["mimeType"], "image/png", "{block}");
            let data = block["data"].as_str().ok_or("an image without data")?;
            images.push(base64::engine::general_purpose::STANDARD.decode(data)?);
        }
    }
    Ok(images)
}

/// The skill's check image, as the binary embeds it.
fn check_image() -> Built<Vec<u8>> {
    Ok(vsift_contract::SKILL_FILES
        .iter()
        .find(|(name, _)| *name == "assets/image-check.png")
        .map(|(_, bytes)| bytes.to_vec())
        .ok_or("no check image embedded")?)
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
        None,
        vsift_domain::LanguageChoice::Unsaid,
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

/// The review of #662, condition 1: a network share is refused over MCP
/// before any command runs (no SMB connection is ever opened for it), with a
/// fixed remediation that never repeats the path; the CLI is unchanged.
#[test]
fn a_network_path_is_refused_before_any_command_runs() -> TestResult {
    let root = OwnedRoot::new()?;
    seed_session(&root)?;
    let mut client = root.client()?;
    let before = fs::read_dir(root.sessions())?.count();
    for path in [
        r"\\planted-host-9c1e\share\demo.mp4",
        r"\\?\UNC\planted-host-9c1e\share\demo.mp4",
        r"\\.\planted-host-9c1e",
        "//planted-host-9c1e/share/demo.mp4",
    ] {
        let result = client.call("open_recording", json!({"path": path}))?;
        assert_eq!(result["isError"], true, "{result}");
        let envelope = &result["structuredContent"];
        assert_eq!(envelope["command"], "ingest");
        assert_eq!(envelope["error"]["code"], "INVALID_ARGUMENT", "{envelope}");
        assert!(
            envelope["error"]["remediation"][0]["summary"]
                .as_str()
                .is_some_and(|summary| summary.contains("local drive")),
            "{envelope}"
        );
        assert!(
            !result.to_string().contains("planted-host-9c1e"),
            "the answer repeats the path: {result}"
        );
    }
    assert_eq!(fs::read_dir(root.sessions())?.count(), before);
    assert!(client.close()?.success());
    Ok(())
}

/// ADR 0039 section 6 and the review of #662, condition 3: in the default
/// `watched` mode, `start_transcription` answers within the same bound as the
/// queued case, with a background runner (which, without whisper.cpp, then
/// fails the job by itself).
#[test]
fn start_transcription_in_the_default_mode_answers_within_the_bound() -> TestResult {
    let root = OwnedRoot::new()?;
    seed_session(&root)?;
    let mut client = root.client()?;
    let started = Instant::now();
    let id = client.send_request(
        "tools/call",
        json!({"name": "start_transcription", "arguments": {"session": SESSION}}),
    )?;
    let answer = client.answer(id, Duration::from_secs(60))?;
    let elapsed = started.elapsed();
    let result = answer.get("result").ok_or("no result")?;
    let envelope = &result["structuredContent"];
    assert_eq!(result["isError"], false, "{answer}");
    assert_eq!(envelope["data"]["start"]["mode"], "watched", "{envelope}");
    assert_eq!(
        envelope["data"]["start"]["runner"], "background",
        "{envelope}"
    );
    assert!(
        elapsed < ANSWER_WHILE_RUNNER_LIVES,
        "start_transcription answered after {elapsed:?}"
    );
    let job = envelope["data"]["job"]["job_id"]
        .as_str()
        .ok_or("no job")?
        .to_owned();
    let waited = Instant::now();
    loop {
        let status = client.envelope("job_status", json!({"job": job}))?;
        if status["data"]["live_owner"] == false {
            break;
        }
        if waited.elapsed() > Duration::from_secs(30) {
            return Err(format!("the runner never settled: {status}").into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(client.close()?.success());
    Ok(())
}

/// A zero-filled source of 16 GiB, extended without writing: `ingest` copies
/// it for long enough that a stop lands mid-copy. The copy stands in for a
/// provider's long work: only the CLI's own clean cancellation (after
/// SIGTERM) removes its partial private copy, which a kill would leave.
#[cfg(unix)]
const LONG_SOURCE_BYTES: u64 = 16 * 1024 * 1024 * 1024;

/// The private copy `ingest` is writing, if it has begun.
#[cfg(unix)]
fn staged_copy(directory: &std::path::Path) -> Option<PathBuf> {
    for entry in fs::read_dir(directory).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = staged_copy(&path) {
                return Some(found);
            }
        } else if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("source-"))
            && path
                .extension()
                .is_some_and(|extension| extension == "media")
        {
            return Some(path);
        }
    }
    None
}

/// Starts `open_recording` of a long source over MCP and waits until its
/// copy has begun; returns the client, the request id and the server's
/// children (the running `vsift ingest`).
#[cfg(unix)]
fn a_long_copy_over_mcp(
    root: &OwnedRoot,
) -> Built<(
    McpClient,
    u64,
    std::collections::BTreeSet<provider_processes::ProcessIdentity>,
)> {
    let source = root.path("long.mp4");
    fs::File::create(&source)?.set_len(LONG_SOURCE_BYTES)?;
    let mut client = root.client()?;
    let id = client.send_request(
        "tools/call",
        json!({"name": "open_recording", "arguments": {"path": source.to_str().ok_or("not UTF-8")?}}),
    )?;
    let started = Instant::now();
    loop {
        if let Some(copy) = staged_copy(&root.sessions())
            && fs::metadata(&copy).is_ok_and(|metadata| metadata.len() > 0)
        {
            break;
        }
        if started.elapsed() > Duration::from_secs(60) {
            return Err("the copy never began".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let table = provider_processes::ProcessTable::now()?;
    let server = table
        .identify(client.id())
        .ok_or("the server is not listed")?;
    let children = table.children_of(&server);
    assert!(!children.is_empty(), "the server runs no command");
    Ok((client, id, children))
}

/// Waits until none of `children` runs and the partial copy is gone.
#[cfg(unix)]
fn settled_without_trace(
    root: &OwnedRoot,
    children: &std::collections::BTreeSet<provider_processes::ProcessIdentity>,
) -> TestResult {
    let started = Instant::now();
    loop {
        let running = provider_processes::ProcessTable::still_running_now(children)?;
        if running.is_empty() && staged_copy(&root.sessions()).is_none() {
            return Ok(());
        }
        if started.elapsed() > Duration::from_secs(30) {
            return Err(format!(
                "still running: {}; partial copy: {:?}",
                provider_processes::named(&running),
                staged_copy(&root.sessions())
            )
            .into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The review of #662, condition 2 (ADR 0039 section 14): when the client
/// closes the connection, the command still running is stopped cleanly (asked
/// first, so it ends its own work), and the server exits only after that.
#[cfg(unix)]
#[test]
fn closing_the_connection_stops_a_running_command_cleanly() -> TestResult {
    let root = OwnedRoot::new()?;
    let (client, _, children) = a_long_copy_over_mcp(&root)?;
    assert!(client.close()?.success());
    settled_without_trace(&root, &children)
}

/// The review of #662, condition 2: a cancelled call's command is stopped
/// cleanly, and the server goes on serving.
#[cfg(unix)]
#[test]
fn a_cancelled_call_stops_its_command_cleanly() -> TestResult {
    let root = OwnedRoot::new()?;
    let (mut client, id, children) = a_long_copy_over_mcp(&root)?;
    client.notify(
        "notifications/cancelled",
        json!({"requestId": id, "reason": "test"}),
    )?;
    settled_without_trace(&root, &children)?;
    let listed = client.request("tools/list", json!({}))?;
    assert!(listed["tools"].is_array());
    assert!(client.close()?.success());
    Ok(())
}

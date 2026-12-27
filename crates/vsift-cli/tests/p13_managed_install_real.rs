//! Opt-in P13 checkpoint: a real managed installation through the compiled
//! binary on a host with a catalogue (D-02, D-03, D-06, D-07; ADR 0023 §3;
//! ADR 0032: Ubuntu 24.04 x86-64, Windows x86-64 and macOS arm64). On a host
//! whose catalogue offered fewer components it would install and check what
//! the plan offers, and the local-ASR part would wait; every catalogue offers
//! all three today.
//!
//! From a fresh per-user base with an empty `PATH`, it runs `setup plan`,
//! accepts the plan with `setup install --events jsonl` (which downloads the
//! three pinned publisher artifacts of the accepted catalogue, verifies each
//! by size and SHA-256, stages, smokes and activates them), then `setup
//! check`, which must resolve every tool as `managed_version` and pass the
//! local-ASR verification with the managed tools and model. A rerun of the
//! same accepted plan must report every component `already_current` and
//! download nothing, and `setup plan` must then show every component
//! current with nothing to install. Last it times a warm `setup check` and
//! a first and a warm `frame get` against the managed tools: every use
//! re-hashes the managed version (L-087), and these lines are the evidence
//! of what that costs. With whisper.cpp installed it then transcribes F05's
//! speech variant with the managed tools alone, and the transcript must hear
//! its words: the transcription check of each target (ADR 0032). It sends no credentials and no personal detail: the
//! publisher requests carry only `VSift`'s neutral user agent.
//!
//! `VSIFT_P13_REAL_INSTALL=1 cargo test --release --locked -p vsift-cli
//! --test p13_managed_install_real -- --ignored --exact --nocapture`
//!
//! A development build reaches no publisher (the P13 network guard), so the
//! checkpoint runs `--release`.
//!
//! The manual workflow `P13 managed smoke` runs it on a hosted runner.
//!
//! A second checkpoint does the same with `--include online_links` on every
//! system with a catalogue (ADR 0028 section 4, ADR 0032, #672): the real yt-dlp and Deno are downloaded, smoked
//! (offline, no URL is fetched) and activated after the core, `setup check`
//! reports them as managed, `setup list` shows them, and removing the
//! runtime leaves the local-video readiness as it was.
//!
//! A further checkpoint does the same with `--include ocr` on every system
//! with a catalogue (ADR 0030, ADR 0032, W5b): the OCR runner archive is
//! downloaded, smoked (`describe`, which hashes its library and models) and
//! activated after the core, `setup check` reports the group as installed and
//! managed, and `vsift ocr` then reads F05's on-screen text with the managed
//! runner alone (the `PATH` is empty): the index must name the pinned runner,
//! the pinned models and ONNX Runtime 1.31.0, and `ocr search` must find the
//! invoice number the clip draws for its whole length.
//!
//! A further checkpoint does the same with `--include speakers` (ADR 0031,
//! ADR 0032, W5c): sherpa-onnx's tool and the two speaker models are
//! downloaded, smoked (the tool hears a tone with both models) and activated
//! after the core, `setup check` reports the group as installed and managed,
//! and `vsift transcript speakers` then labels F01's spoken sentence with the
//! managed pieces alone (the `PATH` is empty, no flag names a tool or model):
//! the record must name the pinned tool and both pinned models. The video is
//! opened with a supplied transcript, so its revision is sealed.
//!
//! A third checkpoint is for a yt-dlp the user supplies, on Windows and macOS
//! (ADR 0028 section 4.6): the publisher's pinned `yt-dlp.exe` or
//! `yt-dlp_macos` (2026.12.12), fetched by the workflow, is registered with
//! `setup configure yt-dlp`, and `setup check` must run it under `VSift`'s
//! restricted environment and report it as user-managed with that version
//! and the pinned digest. No page is fetched.

mod published_binary;

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use assert_cmd::Command;
use serde_json::Value;
use vsift_domain::ManagedComponent;
use vsift_infrastructure::accepted_host_catalogue;

type TestResult = Result<(), Box<dyn Error>>;

const OPT_IN: &str = "VSIFT_P13_REAL_INSTALL";
/// The downloads, extraction, smoke and local-ASR check of one run.
const INSTALL_DEADLINE: Duration = Duration::from_mins(30);

struct Base(PathBuf);

impl Base {
    fn vsift(&self) -> Result<Command, Box<dyn Error>> {
        let mut command = published_binary::command()?;
        command
            .env("PATH", "")
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .env("LOCALAPPDATA", self.0.join("local"))
            .timeout(INSTALL_DEADLINE)
            .write_stdin("");
        Ok(command)
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        // The Windows OCR job reads the installed library's imports after the
        // test (W5b, L-225): it asks for the folder to be kept and removes it
        // itself.
        if env::var_os("VSIFT_P13_KEEP_BASE").is_none() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn path_text(path: &Path) -> Result<&str, Box<dyn Error>> {
    path.to_str().ok_or_else(|| "non-UTF-8 test path".into())
}

fn statuses(result: &Value) -> Vec<String> {
    result["data"]["components"]
        .as_array()
        .map(|components| {
            components
                .iter()
                .map(|component| component["status"].as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
#[ignore = "opt-in real managed installation; set VSIFT_P13_REAL_INSTALL=1 on a host with a managed catalogue and run --release (a development build reaches no publisher)"]
fn real_managed_install_selects_every_tool_and_a_rerun_is_current() -> TestResult {
    if env::var_os(OPT_IN).is_none() {
        return Err(format!("set {OPT_IN}=1 to run the real managed installation").into());
    }
    if accepted_host_catalogue()?.is_none() {
        return Err("the real managed installation runs only on a host with a catalogue".into());
    }
    println!("binary under test: {}", published_binary::report()?);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let base = Base(env::temp_dir().join(format!("vsift-p13-real-install-{stamp}")));
    fs::create_dir(&base.0)?;

    let plan = base
        .vsift()?
        .args(["setup", "plan", "--profile", "desktop", "--json"])
        .output()?;
    assert!(plan.status.success(), "setup plan failed");
    let plan_value: Value = serde_json::from_slice(&plan.stdout)?;
    let digest = plan_value["data"]["plan_digest"]
        .as_str()
        .ok_or("the plan has no digest")?
        .to_owned();
    let actions = plan_value["data"]["actions"].as_array().map_or(0, Vec::len);
    let planned: Vec<&str> = plan_value["data"]["actions"]
        .as_array()
        .map(|actions| {
            actions
                .iter()
                .filter_map(|action| action["component"].as_str())
                .collect()
        })
        .unwrap_or_default();
    // Every core component, or what a smaller catalogue would offer.
    let complete = planned.contains(&"whisper_cli");
    println!(
        "plan: {actions} actions ({planned:?}), catalogue {}",
        plan_value["data"]["catalogue_revision"]
    );
    assert!(actions >= 1, "the plan installs nothing");
    let plan_path = base.0.join("plan.json");
    fs::write(&plan_path, &plan.stdout)?;

    let started = Instant::now();
    let install = base
        .vsift()?
        .args(["setup", "install", "--plan", path_text(&plan_path)?])
        .args(["--accept-plan", &digest, "--events", "jsonl"])
        .output()?;
    println!(
        "install: exit {:?} in {:.1} s",
        install.status.code(),
        started.elapsed().as_secs_f64()
    );
    let lines: Vec<Value> = String::from_utf8(install.stdout)?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let (terminal, progress) = lines.split_last().ok_or("no events")?;
    let result = &terminal["result"];
    println!("{}", serde_json::to_string_pretty(&result["data"])?);
    assert_eq!(install.status.code(), Some(0), "{}", result["error"]);
    assert_eq!(result["status"], "complete");
    assert_eq!(statuses(result), vec![String::from("activated"); actions]);
    assert_progress_stream(terminal, progress, actions)?;

    assert_checked(&base, complete)?;

    let started = Instant::now();
    let rerun = base
        .vsift()?
        .args(["setup", "install", "--plan", path_text(&plan_path)?])
        .args(["--accept-plan", &digest, "--json"])
        .output()?;
    let rerun_value: Value = serde_json::from_slice(&rerun.stdout)?;
    println!(
        "rerun: exit {:?} in {:.1} s",
        rerun.status.code(),
        started.elapsed().as_secs_f64()
    );
    assert_eq!(rerun.status.code(), Some(0));
    assert_eq!(
        statuses(&rerun_value),
        vec![String::from("already_current"); actions]
    );

    assert_installed(&base, &digest, actions, complete)?;
    time_managed_use(&base)?;
    if complete {
        assert_transcription_works(&base)?;
    }
    Ok(())
}

/// The `--events jsonl` stream of the install holds only what the progress
/// contract promises (`docs/contracts/cli-v1.md`, the `progress` event).
///
/// No `fetching_artifact` event is required. Progress is advisory: at most
/// one event a second, and a newer update inside the second replaces the
/// held one. When the downloads end inside one interval, every fetch update
/// can be replaced by a later stage's before it is written; installs of
/// 10.4 s and 10.9 s carried none, and the same binary's 17.4 s install did
/// (#655). That the installer reports its fetch, to the end of each
/// artifact, is held without timing by `vsift-infrastructure`'s
/// `a_fresh_install_activates_every_component_and_a_rerun_fetches_nothing`.
///
/// The component count finishing is required, and it is reliable. In a
/// successful install it is the last progress observation:
/// `install_observed_managed_plan` reports the count as each unit
/// activates, after every fetch has ended, and nothing after the last. The
/// gate writes the last observation before the terminal event whether it
/// passed at once or was held (`ProgressGate::finish`). Progress is dropped
/// only past 4,096 events, which the deadline at one a second does not
/// reach, or when stdout is slow, and this test reads stdout as it is
/// written.
fn assert_progress_stream(terminal: &Value, progress: &[Value], actions: usize) -> TestResult {
    validate("terminal-event.schema.json", terminal)?;
    assert_eq!(terminal["sequence"], progress.len(), "{terminal}");
    for (sequence, event) in progress.iter().enumerate() {
        validate("progress-event.schema.json", event)?;
        assert_eq!(event["command"], "setup.install", "{event}");
        assert_eq!(event["sequence"], sequence, "{event}");
        assert!(
            matches!(
                event["stage"].as_str(),
                Some("fetching_artifact" | "installing_components")
            ),
            "{event}"
        );
    }
    let last = progress.last().ok_or("no progress was reported")?;
    assert_eq!(last["stage"], "installing_components", "{last}");
    assert_eq!(last["completed"], actions, "{last}");
    assert_eq!(last["total"], actions, "{last}");
    Ok(())
}

/// Validates `instance` against the named schema of `schemas/v1`.
fn validate(name: &str, instance: &Value) -> TestResult {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/v1")
        .join(name);
    let schema: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    jsonschema::validator_for(&schema)?
        .validate(instance)
        .map_err(|error| std::io::Error::other(format!("{name}: {error}")))?;
    Ok(())
}

/// `setup check` after the install resolves every installed tool as the
/// managed version, and with whisper.cpp installed passes the local-ASR
/// verification.
fn assert_checked(base: &Base, complete: bool) -> TestResult {
    let check = base.vsift()?.args(["setup", "check", "--json"]).output()?;
    let check_value: Value = serde_json::from_slice(&check.stdout)?;
    println!("{}", serde_json::to_string_pretty(&check_value)?);
    assert_eq!(check.status.code(), Some(0));
    for dependency in check_value["dependencies"]
        .as_array()
        .ok_or("no dependencies")?
    {
        if dependency["dependency"] == "whisper" && !complete {
            continue;
        }
        assert_eq!(dependency["lookup"], "managed_version", "{dependency}");
        assert_eq!(dependency["status"], "available", "{dependency}");
    }
    if complete {
        assert_eq!(check_value["status"], "ready");
        assert_eq!(check_value["local_asr"]["model"]["status"], "known_pinned");
        assert_eq!(
            check_value["local_asr"]["verification"]["status"],
            "verified"
        );
    }

    Ok(())
}

/// After the install, `setup check` shows every tool as the managed version
/// and `setup plan` shows every component current with nothing to install,
/// under the accepted digest.
fn assert_installed(base: &Base, digest: &str, actions: usize, complete: bool) -> TestResult {
    let check = base.vsift()?.args(["setup", "check", "--json"]).output()?;
    let check: Value = serde_json::from_slice(&check.stdout)?;
    println!("{}", serde_json::to_string_pretty(&check)?);
    assert_managed_lookups(&check, complete)?;

    let replanned = base
        .vsift()?
        .args(["setup", "plan", "--profile", "desktop", "--json"])
        .output()?;
    let replanned: Value = serde_json::from_slice(&replanned.stdout)?;
    let data = &replanned["data"];
    assert_eq!(data["plan_digest"].as_str(), Some(digest));
    assert_eq!(data["install_needed"], false);
    if complete {
        assert_eq!(data["readiness"], "ready");
        assert_eq!(data["local_asr_model"]["status"], "managed_current");
    }
    let replanned_actions = data["actions"].as_array().ok_or("no actions")?;
    assert_eq!(replanned_actions.len(), actions);
    for action in replanned_actions {
        assert_eq!(action["state"], "current", "{action}");
    }
    Ok(())
}

/// `ffmpeg` and `ffprobe`, and `whisper` when the plan installed it, each
/// resolve to the managed version in a `setup check --json` response, which is
/// a versioned contract. A tool found any other way (an explicit or
/// configured path, or the filtered `PATH`) fails here, and so does a missing
/// row. The readable table is not read: its wording is not a contract.
fn assert_managed_lookups(check: &Value, complete: bool) -> TestResult {
    let dependencies = check["dependencies"].as_array().ok_or("no dependencies")?;
    let required: &[&str] = if complete {
        &["ffmpeg", "ffprobe", "whisper"]
    } else {
        &["ffmpeg", "ffprobe"]
    };
    for name in required {
        let dependency = dependencies
            .iter()
            .find(|dependency| dependency["dependency"] == *name)
            .ok_or_else(|| format!("no {name} row in the check"))?;
        if dependency["lookup"] != "managed_version" || dependency["status"] != "available" {
            return Err(
                format!("{name} is not the available managed version: {dependency}").into(),
            );
        }
    }
    Ok(())
}

/// L-087 evidence: every use of a managed tool re-hashes its version, so
/// this times a warm `setup check`, then a first `frame get` (which also
/// verifies the media tools once) and a warm one on a corpus fixture.
fn time_managed_use(base: &Base) -> TestResult {
    let started = Instant::now();
    let warm = base.vsift()?.args(["setup", "check", "--json"]).output()?;
    println!(
        "L-087 warm setup check: exit {:?} in {:.2} s",
        warm.status.code(),
        started.elapsed().as_secs_f64()
    );
    assert_eq!(warm.status.code(), Some(0));

    let fixture = fs::canonicalize(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corpus/generated/F01.mp4"),
    )?;
    let opened = base
        .vsift()?
        .args(["ingest", path_text(&fixture)?, "--json"])
        .output()?;
    assert_eq!(opened.status.code(), Some(0), "ingest failed");
    let opened: Value = serde_json::from_slice(&opened.stdout)?;
    let session = opened["data"]["session_id"]
        .as_str()
        .ok_or("ingest returned no session")?
        .to_owned();
    for run in ["first", "warm"] {
        let started = Instant::now();
        let frame = base
            .vsift()?
            .args(["frame", "get", &session, "--at", "0", "--json"])
            .output()?;
        println!(
            "L-087 {run} frame get: exit {:?} in {:.2} s",
            frame.status.code(),
            started.elapsed().as_secs_f64()
        );
        assert_eq!(
            frame.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&frame.stdout)
        );
    }
    Ok(())
}

/// The transcription check: F05's speech variant, opened with a plain
/// `ingest` and transcribed by `transcript retranscribe` on the managed tools
/// alone (the `PATH` is empty), must hear its words. On macOS this is also the
/// Metal check: `VSift` runs whisper.cpp with the GPU off (`-ng`), so it must
/// transcribe on the CPU whether or not the runner has Metal.
fn assert_transcription_works(base: &Base) -> TestResult {
    let video = fs::canonicalize(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/corpus/generated/F05-speech.mp4"),
    )?;
    let data = |arguments: &[&str]| -> Result<Value, Box<dyn Error>> {
        let output = base.vsift()?.args(arguments).arg("--json").output()?;
        let value: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(
            output.status.code(),
            Some(0),
            "{arguments:?}: {}",
            value["error"]
        );
        Ok(value["data"].clone())
    };
    let opened = data(&["ingest", path_text(&video)?])?;
    let session = opened["session_id"]
        .as_str()
        .ok_or("ingest returned no session")?
        .to_owned();
    let started = Instant::now();
    let retranscribed = data(&["transcript", "retranscribe", &session])?;
    println!(
        "transcription: {:.1} s, {}",
        started.elapsed().as_secs_f64(),
        serde_json::to_string_pretty(&retranscribed["revision"]["local_asr"])?
    );
    let page = data(&[
        "transcript",
        "get",
        &session,
        "--from",
        "0",
        "--to",
        "20000000",
        "--limit",
        "100",
    ])?;
    let heard = page["items"]
        .as_array()
        .ok_or("no transcript items")?
        .iter()
        .filter_map(|item| item["text"].as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    println!("heard: {heard}");
    for word in ["success banner", "submit"] {
        assert!(
            heard.contains(word),
            "the transcript lacks {word:?}: {heard}"
        );
    }
    Ok(())
}

/// The checkpoint with the optional online-links group, on every host with a
/// catalogue.
#[test]
#[ignore = "opt-in real managed installation with online_links; set VSIFT_P13_REAL_INSTALL=1 on a host with a managed catalogue and run --release"]
fn real_managed_install_with_online_links_installs_reports_and_removes_the_pair() -> TestResult {
    if env::var_os(OPT_IN).is_none() {
        return Err(format!("set {OPT_IN}=1 to run the real managed installation").into());
    }
    if accepted_host_catalogue()?.is_none() {
        return Err("the real managed installation runs only on a host with a catalogue".into());
    }
    println!("binary under test: {}", published_binary::report()?);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let base = Base(env::temp_dir().join(format!("vsift-p13-real-online-links-{stamp}")));
    fs::create_dir(&base.0)?;

    let plan = base
        .vsift()?
        .args(["setup", "plan", "--profile", "desktop"])
        .args(["--include", "online_links", "--json"])
        .output()?;
    assert!(plan.status.success(), "setup plan failed");
    let plan_value: Value = serde_json::from_slice(&plan.stdout)?;
    let digest = plan_value["data"]["plan_digest"]
        .as_str()
        .ok_or("the plan has no digest")?
        .to_owned();
    let group = &plan_value["data"]["optional_components"][0];
    assert_eq!(group["name"], "online_links");
    assert_eq!(group["status"], "included", "{group}");
    let optional_actions = group["actions"].as_array().map_or(0, Vec::len);
    assert_eq!(optional_actions, 2, "yt-dlp and Deno: {group}");
    let plan_path = base.0.join("plan.json");
    fs::write(&plan_path, &plan.stdout)?;

    let started = Instant::now();
    let install = base
        .vsift()?
        .args(["setup", "install", "--plan", path_text(&plan_path)?])
        .args(["--accept-plan", &digest, "--json"])
        .output()?;
    println!(
        "install: exit {:?} in {:.1} s",
        install.status.code(),
        started.elapsed().as_secs_f64()
    );
    let installed: Value = serde_json::from_slice(&install.stdout)?;
    println!("{}", serde_json::to_string_pretty(&installed["data"])?);
    assert_eq!(install.status.code(), Some(0), "{}", installed["error"]);
    assert_eq!(installed["status"], "complete", "no partial result");
    assert_eq!(installed["data"]["core"], "ready");
    let optional = installed["data"]["optional_components"]
        .as_array()
        .ok_or("no optional components")?;
    assert_eq!(optional.len(), optional_actions);
    for component in optional {
        assert_eq!(component["status"], "activated", "{component}");
    }

    let managed_row = |base: &Base| -> Result<Value, Box<dyn Error>> {
        let check = base.vsift()?.args(["setup", "check", "--json"]).output()?;
        assert_eq!(check.status.code(), Some(0));
        let value: Value = serde_json::from_slice(&check.stdout)?;
        assert_eq!(value["status"], "ready");
        value["optional_components"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["name"] == "online_links"))
            .cloned()
            .ok_or_else(|| "no online_links row".into())
    };
    let row = managed_row(&base)?;
    assert_eq!(row["status"], "installed", "{row}");
    let components = row["components"].as_array().ok_or("no components")?;
    let names: Vec<&str> = components
        .iter()
        .filter_map(|component| component["component"].as_str())
        .collect();
    assert_eq!(names, ["js_runtime_deno", "yt_dlp"]);
    assert!(components.iter().all(|c| c["source"] == "managed"));

    let list = base.vsift()?.args(["setup", "list", "--json"]).output()?;
    assert_eq!(list.status.code(), Some(0));
    let listed = String::from_utf8(list.stdout)?;
    assert!(listed.contains("yt_dlp") && listed.contains("js_runtime_deno"));
    assert_the_runtime_stays_accepted_after_use(&base)?;

    // Removing the runtime takes only the runtime; local investigation is
    // as ready as before.
    let removed = base
        .vsift()?
        .args(["setup", "remove", "js_runtime_deno", "--json"])
        .output()?;
    assert_eq!(removed.status.code(), Some(0));
    let row = managed_row(&base)?;
    assert_eq!(row["status"], "not_installed", "{row}");
    Ok(())
}

/// Runs the managed Deno twice as yt-dlp does, with the variables of a page
/// fetch and no Node.js on `PATH`, and requires the store to accept it still.
/// Without `DENO_DISABLE_NODE_SHIM` Deno links its own file as `node` there,
/// and on Windows the store then refuses it (ADR 0028, note of 2026-12-27).
fn assert_the_runtime_stays_accepted_after_use(base: &Base) -> TestResult {
    let data = if cfg!(windows) {
        "local"
    } else if cfg!(target_os = "macos") {
        "Library/Application Support"
    } else {
        "data"
    };
    let versions = base.0.join(data).join("vsift/managed-v1/versions-v1");
    let version = fs::read_dir(&versions)?
        .filter_map(Result::ok)
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("js_runtime_deno--")
        })
        .ok_or("no managed Deno")?;
    let deno = version
        .path()
        .join(format!("deno{}", env::consts::EXE_SUFFIX));
    let home = base.0.join("page-home");
    fs::create_dir(&home)?;
    for _ in 0..2 {
        let mut run = Command::new(&deno);
        run.env_clear()
            .args(["run", "--ext=js", "--no-code-cache", "--no-prompt"])
            .args(["--no-remote", "--no-lock", "--node-modules-dir=none"])
            .args(["--no-config", "--no-npm", "--cached-only", "-"])
            .env("DENO_NO_UPDATE_CHECK", "1")
            .env("DENO_DISABLE_NODE_SHIM", "1")
            .env("DENO_DIR", home.join("deno"))
            .env("NO_COLOR", "1")
            .write_stdin("console.log(6 * 7)");
        for name in ["TMPDIR", "TEMP", "TMP", "HOME"] {
            run.env(name, &home);
        }
        if let Some(system_root) = env::var_os("SystemRoot") {
            run.env("SystemRoot", system_root);
        }
        run.assert().success().stdout("42\n");
    }
    let list = base.vsift()?.args(["setup", "list", "--json"]).output()?;
    let value: Value = serde_json::from_slice(&list.stdout)?;
    let runtime = value["data"]["components"]
        .as_array()
        .and_then(|all| all.iter().find(|c| c["component"] == "js_runtime_deno"))
        .ok_or("no Deno in the list")?;
    assert_eq!(runtime["selection"], "verified", "{runtime}");
    Ok(())
}

/// The SHA-256 digests the managed OCR runner must read with: the pinned runner
/// executable and the two pinned models, from the host's own catalogue.
struct PinnedOcr {
    runner: String,
    detector: String,
    recognizer: String,
}

impl PinnedOcr {
    fn of_host() -> Result<Self, Box<dyn Error>> {
        let catalogue = accepted_host_catalogue()?
            .ok_or("the host has no managed catalogue to install from")?;
        let runner = catalogue
            .optional_artifacts
            .iter()
            .find(|artifact| artifact.component == ManagedComponent::OcrRunner)
            .ok_or("the catalogue offers no OCR runner")?;
        let pinned = |predicate: &dyn Fn(&str, bool) -> bool| -> Result<String, Box<dyn Error>> {
            runner
                .files
                .iter()
                .find(|file| predicate(&file.name, file.executable))
                .map(|file| file.integrity.sha256_hex())
                .ok_or_else(|| "the pinned archive lacks a file".into())
        };
        Ok(Self {
            runner: pinned(&|_, executable| executable)?,
            detector: pinned(&|name, _| name == "ch_PP-OCRv5_det_mobile.onnx")?,
            recognizer: pinned(&|name, _| name == "latin_PP-OCRv5_rec_mobile.onnx")?,
        })
    }
}

/// Plans with `--include ocr` and installs the plan: the group is included
/// with its one action, and the install leaves the core ready and the runner
/// activated.
fn install_the_ocr_group(base: &Base) -> TestResult {
    let plan = base
        .vsift()?
        .args(["setup", "plan", "--profile", "desktop"])
        .args(["--include", "ocr", "--json"])
        .output()?;
    assert!(plan.status.success(), "setup plan failed");
    let plan_value: Value = serde_json::from_slice(&plan.stdout)?;
    let digest = plan_value["data"]["plan_digest"]
        .as_str()
        .ok_or("the plan has no digest")?
        .to_owned();
    let group = plan_value["data"]["optional_components"]
        .as_array()
        .and_then(|groups| groups.iter().find(|group| group["name"] == "ocr"))
        .ok_or("the plan lists no ocr group")?;
    assert_eq!(group["status"], "included", "{group}");
    assert_eq!(group["installs"], serde_json::json!(["ocr_runner"]));
    assert_eq!(
        group["actions"].as_array().map_or(0, Vec::len),
        1,
        "{group}"
    );
    let plan_path = base.0.join("plan.json");
    fs::write(&plan_path, &plan.stdout)?;

    let started = Instant::now();
    let install = base
        .vsift()?
        .args(["setup", "install", "--plan", path_text(&plan_path)?])
        .args(["--accept-plan", &digest, "--json"])
        .output()?;
    println!(
        "install: exit {:?} in {:.1} s",
        install.status.code(),
        started.elapsed().as_secs_f64()
    );
    let installed: Value = serde_json::from_slice(&install.stdout)?;
    println!("{}", serde_json::to_string_pretty(&installed["data"])?);
    assert_eq!(install.status.code(), Some(0), "{}", installed["error"]);
    assert_eq!(installed["status"], "complete", "no partial result");
    assert_eq!(installed["data"]["core"], "ready");
    let optional = installed["data"]["optional_components"]
        .as_array()
        .ok_or("no optional components")?;
    assert_eq!(optional.len(), 1);
    assert_eq!(optional[0]["component"], "ocr_runner");
    assert_eq!(optional[0]["status"], "activated", "{}", optional[0]);
    Ok(())
}

/// `setup check` reports the group as installed from the managed store.
fn assert_the_ocr_row_is_installed(base: &Base) -> TestResult {
    let check = base.vsift()?.args(["setup", "check", "--json"]).output()?;
    assert_eq!(check.status.code(), Some(0));
    let check: Value = serde_json::from_slice(&check.stdout)?;
    assert_eq!(check["status"], "ready");
    let row = check["optional_components"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["name"] == "ocr"))
        .ok_or("no ocr row in the check")?;
    assert_eq!(row["status"], "installed", "{row}");
    let components = row["components"].as_array().ok_or("no components")?;
    assert_eq!(components.len(), 1);
    assert_eq!(components[0]["component"], "ocr_runner");
    assert_eq!(components[0]["source"], "managed");
    Ok(())
}

/// `ocr` and `ocr search` on F05 with the managed runner alone: the `PATH` is
/// empty and no runner is registered or given. The index must name the pinned
/// runner and models, and the search must find the invoice number F05 draws
/// for its whole length (the corpus README, the P12 truth amendment): the
/// number or the word, whichever the recogniser reads whole.
fn assert_the_managed_runner_reads_f05(base: &Base, pinned: &PinnedOcr) -> TestResult {
    let data = |arguments: &[&str]| -> Result<Value, Box<dyn Error>> {
        let output = base.vsift()?.args(arguments).arg("--json").output()?;
        let value: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(
            output.status.code(),
            Some(0),
            "{arguments:?}: {}",
            value["error"]
        );
        Ok(value)
    };
    let video = fs::canonicalize(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corpus/generated/F05.mp4"),
    )?;
    let session = data(&["ingest", path_text(&video)?])?["data"]["session_id"]
        .as_str()
        .ok_or("ingest returned no session")?
        .to_owned();
    let started = Instant::now();
    let mut answer = data(&["ocr", &session])?;
    for _ in 0..4 {
        if answer["status"] == "complete" {
            break;
        }
        answer = data(&["ocr", &session])?;
    }
    println!(
        "ocr: {:.1} s, {}",
        started.elapsed().as_secs_f64(),
        serde_json::to_string_pretty(&answer["data"])?
    );
    assert_eq!(
        answer["status"], "complete",
        "{}",
        answer["data"]["coverage"]
    );
    assert_eq!(answer["data"]["coverage"]["pending"], 0);
    let engine = &answer["data"]["index"]["engine"];
    assert_eq!(
        engine["runner_sha256"], pinned.runner,
        "the managed runner read"
    );
    assert_eq!(engine["detector_sha256"], pinned.detector);
    assert_eq!(engine["recognizer_sha256"], pinned.recognizer);
    assert_eq!(engine["runtime_version"], "1.31.0");
    assert!(
        answer["data"]["index"]["lines"].as_u64().unwrap_or(0) > 0,
        "the runner read no line of F05"
    );
    let mut hits = 0_usize;
    for query in ["4407", "invoice"] {
        let found = data(&["ocr", "search", &session, &format!("--query={query}")])?;
        let count = found["data"]["hits"].as_array().map_or(0, Vec::len);
        println!("ocr search {query:?}: {count} hits");
        hits += count;
    }
    assert!(
        hits > 0,
        "ocr search found neither `4407` nor `invoice` on F05"
    );
    Ok(())
}

/// The checkpoint with the optional `ocr` group, on every system with a
/// catalogue: a real install of the group, `setup check`, then `ocr` and `ocr
/// search` through the managed runner alone.
#[test]
#[ignore = "opt-in real managed installation with ocr; set VSIFT_P13_REAL_INSTALL=1 on a host with a managed catalogue and run --release"]
fn real_managed_install_with_ocr_installs_and_reads_on_screen_text() -> TestResult {
    if env::var_os(OPT_IN).is_none() {
        return Err(format!("set {OPT_IN}=1 to run the real managed installation").into());
    }
    let pinned = PinnedOcr::of_host()?;
    println!("binary under test: {}", published_binary::report()?);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let base = Base(env::temp_dir().join(format!("vsift-p13-real-ocr-{stamp}")));
    fs::create_dir(&base.0)?;

    install_the_ocr_group(&base)?;
    assert_the_ocr_row_is_installed(&base)?;
    assert_the_managed_runner_reads_f05(&base, &pinned)
}

/// The SHA-256 digests the managed speaker group must label with: the pinned
/// tool executable and the two pinned models, from the host's own catalogue.
struct PinnedSpeakers {
    tool: String,
    segmentation: String,
    embedding: String,
}

impl PinnedSpeakers {
    fn of_host() -> Result<Self, Box<dyn Error>> {
        let catalogue = accepted_host_catalogue()?
            .ok_or("the host has no managed catalogue to install from")?;
        let artifact = |component: ManagedComponent| {
            catalogue
                .optional_artifacts
                .iter()
                .find(|artifact| artifact.component == component)
                .ok_or_else(|| format!("the catalogue offers no {}", component.identifier()))
        };
        let model = |component: ManagedComponent| -> Result<String, Box<dyn Error>> {
            let [file] = artifact(component)?.files.as_slice() else {
                return Err("a speaker model is one file".into());
            };
            Ok(file.integrity.sha256_hex())
        };
        let tool = artifact(ManagedComponent::SpeakerDiarizer)?
            .files
            .iter()
            .find(|file| file.executable)
            .map(|file| file.integrity.sha256_hex())
            .ok_or("the pinned archive has no executable")?;
        Ok(Self {
            tool,
            segmentation: model(ManagedComponent::SpeakerSegmentationModel)?,
            embedding: model(ManagedComponent::SpeakerEmbeddingModel)?,
        })
    }
}

/// Plans with `--include speakers` and installs the plan: the group is
/// included with its three actions, and the install leaves the core ready and
/// the tool and both models activated.
fn install_the_speakers_group(base: &Base) -> TestResult {
    let plan = base
        .vsift()?
        .args(["setup", "plan", "--profile", "desktop"])
        .args(["--include", "speakers", "--json"])
        .output()?;
    assert!(plan.status.success(), "setup plan failed");
    let plan_value: Value = serde_json::from_slice(&plan.stdout)?;
    let digest = plan_value["data"]["plan_digest"]
        .as_str()
        .ok_or("the plan has no digest")?
        .to_owned();
    let group = plan_value["data"]["optional_components"]
        .as_array()
        .and_then(|groups| groups.iter().find(|group| group["name"] == "speakers"))
        .ok_or("the plan lists no speakers group")?;
    assert_eq!(group["status"], "included", "{group}");
    assert_eq!(
        group["installs"],
        serde_json::json!([
            "speaker_diarizer",
            "speaker_segmentation_model",
            "speaker_embedding_model"
        ])
    );
    assert_eq!(
        group["actions"].as_array().map_or(0, Vec::len),
        3,
        "{group}"
    );
    // The notice TitaNet's licences require travels with the offer.
    assert!(
        group["terms_notice"]
            .as_str()
            .is_some_and(|notice| notice.contains("TitaNet") && notice.contains("CNRS")),
        "{group}"
    );
    let plan_path = base.0.join("plan.json");
    fs::write(&plan_path, &plan.stdout)?;

    let started = Instant::now();
    let install = base
        .vsift()?
        .args(["setup", "install", "--plan", path_text(&plan_path)?])
        .args(["--accept-plan", &digest, "--json"])
        .output()?;
    println!(
        "install: exit {:?} in {:.1} s",
        install.status.code(),
        started.elapsed().as_secs_f64()
    );
    let installed: Value = serde_json::from_slice(&install.stdout)?;
    println!("{}", serde_json::to_string_pretty(&installed["data"])?);
    assert_eq!(install.status.code(), Some(0), "{}", installed["error"]);
    assert_eq!(installed["status"], "complete", "no partial result");
    assert_eq!(installed["data"]["core"], "ready");
    let optional = installed["data"]["optional_components"]
        .as_array()
        .ok_or("no optional components")?;
    assert_eq!(optional.len(), 3);
    for (result, name) in optional.iter().zip([
        "speaker_diarizer",
        "speaker_segmentation_model",
        "speaker_embedding_model",
    ]) {
        assert_eq!(result["component"], name, "{result}");
        assert_eq!(result["status"], "activated", "{result}");
    }
    Ok(())
}

/// `setup check` reports the group as installed from the managed store.
fn assert_the_speakers_row_is_installed(base: &Base) -> TestResult {
    let check = base.vsift()?.args(["setup", "check", "--json"]).output()?;
    assert_eq!(check.status.code(), Some(0));
    let check: Value = serde_json::from_slice(&check.stdout)?;
    assert_eq!(check["status"], "ready");
    let row = check["optional_components"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["name"] == "speakers"))
        .ok_or("no speakers row in the check")?;
    assert_eq!(row["status"], "installed", "{row}");
    let components = row["components"].as_array().ok_or("no components")?;
    assert_eq!(components.len(), 3, "{row}");
    for name in [
        "speaker_diarizer",
        "speaker_segmentation_model",
        "speaker_embedding_model",
    ] {
        let component = components
            .iter()
            .find(|component| component["component"] == name)
            .ok_or_else(|| format!("no {name} in the row"))?;
        assert_eq!(component["source"], "managed", "{component}");
    }
    Ok(())
}

/// `transcript speakers` on F01's spoken sentence with the managed group alone:
/// the `PATH` is empty and no flag names a tool or a model. The video is opened
/// with a supplied transcript (one cue over the whole clip), so its revision is
/// sealed and cannot race a transcription (ADR 0031's note of 2026-11-18). The
/// record must name the pinned tool and both pinned models, and the tool must
/// have heard a voice.
fn assert_the_managed_group_labels_a_sentence(base: &Base, pinned: &PinnedSpeakers) -> TestResult {
    let data = |arguments: &[&str]| -> Result<Value, Box<dyn Error>> {
        let output = base.vsift()?.args(arguments).arg("--json").output()?;
        let value: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(
            output.status.code(),
            Some(0),
            "{arguments:?}: {}",
            value["error"]
        );
        Ok(value)
    };
    let video = fs::canonicalize(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/corpus/generated/F01-speech.mp4"),
    )?;
    let transcript = base.0.join("sentence.srt");
    fs::write(
        &transcript,
        "1\n00:00:00,000 --> 00:00:05,900\nThe service status is healthy and the build is 2048.\n",
    )?;
    let session = data(&[
        "ingest",
        path_text(&video)?,
        "--transcript",
        path_text(&transcript)?,
    ])?["data"]["session_id"]
        .as_str()
        .ok_or("ingest returned no session")?
        .to_owned();
    let started = Instant::now();
    let labelled = data(&["transcript", "speakers", &session])?;
    println!(
        "transcript speakers: {:.1} s, {}",
        started.elapsed().as_secs_f64(),
        serde_json::to_string_pretty(&labelled["data"]["speakers"])?
    );
    let speakers = &labelled["data"]["speakers"];
    assert_eq!(
        speakers["revision_state"], "sealed",
        "the smoke labels a finished revision"
    );
    let engine = &speakers["engine"];
    assert_eq!(
        engine["executable_sha256"], pinned.tool,
        "the managed tool ran"
    );
    assert_eq!(engine["segmentation_model_sha256"], pinned.segmentation);
    assert_eq!(engine["embedding_model_sha256"], pinned.embedding);
    assert!(
        speakers["labels"]
            .as_array()
            .is_some_and(|labels| !labels.is_empty()),
        "the managed tool heard no voice in F01's sentence: {speakers}"
    );
    Ok(())
}

/// The checkpoint with the optional `speakers` group, on every system with a
/// catalogue: a real install of the group, `setup check`, then `transcript
/// speakers` through the managed tool and models alone.
#[test]
#[ignore = "opt-in real managed installation with speakers; set VSIFT_P13_REAL_INSTALL=1 on a host with a managed catalogue and run --release"]
fn real_managed_install_with_speakers_installs_and_labels_a_sentence() -> TestResult {
    if env::var_os(OPT_IN).is_none() {
        return Err(format!("set {OPT_IN}=1 to run the real managed installation").into());
    }
    let pinned = PinnedSpeakers::of_host()?;
    println!("binary under test: {}", published_binary::report()?);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let base = Base(env::temp_dir().join(format!("vsift-p13-real-speakers-{stamp}")));
    fs::create_dir(&base.0)?;

    install_the_speakers_group(&base)?;
    assert_the_speakers_row_is_installed(&base)?;
    assert_the_managed_group_labels_a_sentence(&base, &pinned)
}

/// The `local_asr.model` that `setup check` reports: which reviewed profile a
/// transcription with no registered model would use.
fn checked_model_profile(base: &Base) -> Result<Value, Box<dyn Error>> {
    let check = base.vsift()?.args(["setup", "check", "--json"]).output()?;
    assert_eq!(check.status.code(), Some(0));
    let check: Value = serde_json::from_slice(&check.stdout)?;
    Ok(check["local_asr"]["model"].clone())
}

/// Plans and installs the core with the optional `speech_small` group.
fn install_the_speech_small_group(base: &Base, pinned_bytes: u64) -> TestResult {
    let plan = base
        .vsift()?
        .args(["setup", "plan", "--profile", "desktop"])
        .args(["--include", "speech_small", "--json"])
        .output()?;
    assert!(plan.status.success(), "setup plan failed");
    let plan_value: Value = serde_json::from_slice(&plan.stdout)?;
    let digest = plan_value["data"]["plan_digest"]
        .as_str()
        .ok_or("the plan has no digest")?
        .to_owned();
    let group = plan_value["data"]["optional_components"]
        .as_array()
        .and_then(|groups| groups.iter().find(|group| group["name"] == "speech_small"))
        .ok_or("the plan lists no speech_small group")?;
    assert_eq!(group["status"], "included", "{group}");
    assert_eq!(
        group["installs"],
        serde_json::json!(["whisper_model_small"])
    );
    assert_eq!(group["download_bytes"], pinned_bytes, "{group}");
    let plan_path = base.0.join("plan.json");
    fs::write(&plan_path, &plan.stdout)?;

    let started = Instant::now();
    let install = base
        .vsift()?
        .args(["setup", "install", "--plan", path_text(&plan_path)?])
        .args(["--accept-plan", &digest, "--json"])
        .output()?;
    println!(
        "install: exit {:?} in {:.1} s",
        install.status.code(),
        started.elapsed().as_secs_f64()
    );
    let installed: Value = serde_json::from_slice(&install.stdout)?;
    println!("{}", serde_json::to_string_pretty(&installed["data"])?);
    assert_eq!(install.status.code(), Some(0), "{}", installed["error"]);
    assert_eq!(installed["status"], "complete", "no partial result");
    assert_eq!(installed["data"]["core"], "ready");
    let optional = installed["data"]["optional_components"]
        .as_array()
        .ok_or("no optional components")?;
    assert_eq!(optional.len(), 1);
    assert_eq!(optional[0]["component"], "whisper_model_small");
    assert_eq!(optional[0]["status"], "activated", "{}", optional[0]);
    // Nothing is registered, so the larger model is the one in use (Q17).
    assert!(
        installed["data"].get("larger_model_not_in_use").is_none(),
        "{}",
        installed["data"]
    );
    assert_eq!(installed["warnings"], serde_json::json!([]));
    Ok(())
}

/// A transcription of F05 with the managed tools alone records the profile it
/// ran with and hears the clip's words.
fn assert_transcribed_with(base: &Base, profile: &str) -> TestResult {
    let data = |arguments: &[&str]| -> Result<Value, Box<dyn Error>> {
        let output = base.vsift()?.args(arguments).arg("--json").output()?;
        let value: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(
            output.status.code(),
            Some(0),
            "{arguments:?}: {}",
            value["error"]
        );
        Ok(value["data"].clone())
    };
    let video = fs::canonicalize(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/corpus/generated/F05-speech.mp4"),
    )?;
    let opened = data(&["ingest", path_text(&video)?])?;
    let session = opened["session_id"]
        .as_str()
        .ok_or("ingest returned no session")?
        .to_owned();
    let started = Instant::now();
    let retranscribed = data(&["transcript", "retranscribe", &session])?;
    let local_asr = &retranscribed["revision"]["local_asr"];
    println!(
        "transcription with {profile}: {:.1} s, {}",
        started.elapsed().as_secs_f64(),
        serde_json::to_string_pretty(local_asr)?
    );
    assert_eq!(local_asr["model_profile"], profile, "{local_asr}");
    let page = data(&[
        "transcript",
        "get",
        &session,
        "--from",
        "0",
        "--to",
        "20000000",
        "--limit",
        "100",
    ])?;
    let heard = page["items"]
        .as_array()
        .ok_or("no transcript items")?
        .iter()
        .filter_map(|item| item["text"].as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    println!("heard: {heard}");
    assert!(
        heard.contains("submit"),
        "the transcript lacks \"submit\": {heard}"
    );
    Ok(())
}

/// The checkpoint with the optional `speech_small` group (ADR 0017 and ADR
/// 0032, notes of 2026-12-03), on every system with a catalogue: a real
/// install of the core and the group; `setup check` names `small`; a
/// transcription uses it; removing the group goes back to `base`.
#[test]
#[ignore = "opt-in real managed installation with speech_small; set VSIFT_P13_REAL_INSTALL=1 on a host with a managed catalogue and run --release"]
fn real_managed_install_with_speech_small_transcribes_with_the_larger_model() -> TestResult {
    if env::var_os(OPT_IN).is_none() {
        return Err(format!("set {OPT_IN}=1 to run the real managed installation").into());
    }
    let catalogue =
        accepted_host_catalogue()?.ok_or("the host has no managed catalogue to install from")?;
    let pinned = catalogue
        .optional_artifacts
        .iter()
        .find(|artifact| artifact.component == ManagedComponent::WhisperModelSmall)
        .ok_or("the catalogue offers no speech_small model")?;
    println!("binary under test: {}", published_binary::report()?);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let base = Base(env::temp_dir().join(format!("vsift-p13-real-speech-small-{stamp}")));
    fs::create_dir(&base.0)?;

    install_the_speech_small_group(&base, pinned.integrity.bytes())?;
    let model = checked_model_profile(&base)?;
    assert_eq!(model["status"], "known_pinned", "{model}");
    assert_eq!(model["profile"], "small", "{model}");
    assert_eq!(model["source"], "managed_small", "{model}");
    assert_transcribed_with(&base, "small")?;

    let removed = base
        .vsift()?
        .args(["setup", "remove", "whisper_model_small", "--json"])
        .output()?;
    assert_eq!(removed.status.code(), Some(0));
    let model = checked_model_profile(&base)?;
    assert_eq!(model["profile"], "base", "{model}");
    assert_eq!(model["source"], "managed_base", "{model}");
    assert_transcribed_with(&base, "base")
}

/// The pinned publisher file for this system (ADR 0028, amendment of 2026-12-27): its
/// name, size and SHA-256, from the release's signed sums.
#[cfg(windows)]
const PINNED_USER_YT_DLP: (u64, &str) = (
    23_676_803,
    "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6",
);
#[cfg(target_os = "macos")]
const PINNED_USER_YT_DLP: (u64, &str) = (
    37_929_376,
    "1f5896e8d8f6a29c97ce1b9831923284cbe852d086a52b9d7286065e5bbed619",
);

/// A yt-dlp the user supplies, on Windows and macOS. The workflow fetches
/// the pinned file and checks its size; the digest `setup check` reports is
/// the proof of its bytes.
#[cfg(any(windows, target_os = "macos"))]
#[test]
#[ignore = "opt-in: set VSIFT_P13_REAL_USER_YT_DLP=1 and VSIFT_P13_USER_YT_DLP to the pinned yt-dlp.exe or yt-dlp_macos of 2026.12.12, on Windows or macOS"]
fn real_user_supplied_yt_dlp_is_registered_and_reported_as_user_managed() -> TestResult {
    if env::var_os("VSIFT_P13_REAL_USER_YT_DLP").is_none() {
        return Err(
            "set VSIFT_P13_REAL_USER_YT_DLP=1 to run the user-supplied yt-dlp check".into(),
        );
    }
    let supplied = PathBuf::from(
        env::var_os("VSIFT_P13_USER_YT_DLP").ok_or("set VSIFT_P13_USER_YT_DLP to the file")?,
    );
    let (bytes, digest) = PINNED_USER_YT_DLP;
    assert_eq!(fs::metadata(&supplied)?.len(), bytes, "not the pinned file");
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let base = Base(env::temp_dir().join(format!("vsift-p13-real-user-ytdlp-{stamp}")));
    fs::create_dir(&base.0)?;

    let configured = base
        .vsift()?
        .args(["setup", "configure", "yt-dlp", "--executable"])
        .arg(&supplied)
        .arg("--json")
        .output()?;
    assert_eq!(configured.status.code(), Some(0));
    let configured: Value = serde_json::from_slice(&configured.stdout)?;
    assert_eq!(configured["data"]["dependency"], "yt_dlp");

    let started = Instant::now();
    let check = base
        .vsift()?
        .args(["setup", "check", "--json", "--timeout-seconds", "60"])
        .output()?;
    println!(
        "setup check: exit {:?} in {:.1} s",
        check.status.code(),
        started.elapsed().as_secs_f64()
    );
    let value: Value = serde_json::from_slice(&check.stdout)?;
    let row = value["optional_components"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["name"] == "online_links"))
        .ok_or("no online_links row")?;
    println!("{}", serde_json::to_string_pretty(row)?);
    assert_eq!(row["status"], "installed", "{row}");
    let component = &row["components"][0];
    assert_eq!(component["component"], "yt_dlp");
    assert_eq!(component["source"], "user_managed");
    assert_eq!(component["version"], "2026.12.12");
    assert_eq!(component["sha256"], digest);
    assert!(
        row["next_step"]
            .as_str()
            .is_some_and(|step| step.contains("No JavaScript runtime is registered")),
        "{row}"
    );
    Ok(())
}

/// The managed-version check is not satisfied by a tool found another way,
/// by one that is not available, or by a missing row, and is by the managed
/// version; it needs no network and no install.
#[test]
fn a_tool_found_another_way_does_not_pass_the_managed_check() -> TestResult {
    let row = |name: &str, lookup: &str, status: &str| serde_json::json!({"dependency": name, "lookup": lookup, "status": status});
    let managed = |names: &[&str]| {
        serde_json::json!({"dependencies": names
            .iter()
            .map(|name| row(name, "managed_version", "available"))
            .collect::<Vec<_>>()})
    };
    assert_managed_lookups(&managed(&["ffmpeg", "ffprobe"]), false)?;
    assert_managed_lookups(&managed(&["ffmpeg", "ffprobe", "whisper"]), true)?;

    let found_on_path = serde_json::json!({"dependencies": [
        row("ffmpeg", "managed_version", "available"),
        row("ffprobe", "filtered_path", "available"),
    ]});
    assert!(assert_managed_lookups(&found_on_path, false).is_err());
    let unavailable = serde_json::json!({"dependencies": [
        row("ffmpeg", "managed_version", "available"),
        row("ffprobe", "managed_version", "missing"),
    ]});
    assert!(assert_managed_lookups(&unavailable, false).is_err());
    assert!(assert_managed_lookups(&managed(&["ffmpeg"]), false).is_err());
    // Whisper counts only when the plan installed it.
    assert!(assert_managed_lookups(&managed(&["ffmpeg", "ffprobe"]), true).is_err());
    Ok(())
}

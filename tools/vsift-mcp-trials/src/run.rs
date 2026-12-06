//! Runs one client for an MCP trial, with the `VSift` server configured.
//!
//! **This mirrors `vsift_agent_trials::run::run` step for step**, and differs
//! only where an MCP trial must: the arguments are
//! [`crate::server::with_server`] over the unchanged
//! `vsift_agent_trials::run::client_arguments`, and after the client exits
//! the session root is listed for G5 ([`list_sessions`]).
//!
//! *Why it is a copy and not a call:* `run::run` builds its arguments inside
//! itself, and the P14 freeze digests every file of the harness's `src`
//! folder as its `grader` component. Giving `run::run` a parameter for the
//! server would change that digest and void batches 2 and 3, which run on
//! `0.4.0-rc.1` under the committed freezes. So the order of a client run is
//! repeated here from the same public pieces (`client_environment`,
//! `phase_prompt`, `trust_workspace`, `timing::copy_with_times`, the leak
//! scan, `usage_limit::detect`), and the run record is the harness's own
//! `RunRecord`. **A later change to `run::run` (its environment, its
//! containment, its timeouts, its record) must be carried over here on
//! purpose.** The test `the_mirrored_run_keeps_the_p14_arguments` holds the
//! argument half of that.

use std::{
    ffi::OsString,
    fs::{self, File},
    path::Path,
    process::Stdio,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use process_wrap::tokio::{CommandWrap, KillOnDrop};
use serde_json::Value;
use vsift_agent_trials::{
    TrialError,
    claude_trust::{TrustOutcome, trust_workspace},
    cold::assert_cold_workspace,
    error::write_json,
    layout::TrialLayout,
    leak_check,
    run::{
        RunRecord, RunRequest, client_arguments, client_environment, phase_prompt, read_manifest,
    },
    scenario::Scenario,
    skill::file_digest,
    timing,
    trace::ClientKind,
    usage_limit,
    vsift_cli::{VsiftCli, arguments},
};

use crate::{
    configure::read_configured,
    gates::SessionsAfter,
    server::{CLAUDE_MCP_CONFIG, ServerLaunch, with_server},
};

/// The session-root listing after the client exited, in the phase folder.
pub const SESSIONS_AFTER: &str = "sessions-after.json";

/// The most pages `session list` is asked for (256 registrations each).
const MAX_LIST_PAGES: usize = 16;

/// Runs phase 1 of a configured MCP trial.
///
/// `request.timeout` and `request.max_turns` are the operator's; the
/// command-line front end defaults them to the sidecar's.
///
/// # Errors
///
/// [`TrialError`] when the trial is not configured, the root or client home
/// is refused, the workspace is no longer cold, or the client cannot be
/// started or stopped.
#[allow(
    clippy::too_many_lines,
    reason = "One function reads top to bottom as the order of a client run, as run::run does"
)]
pub async fn run(request: &RunRequest) -> Result<RunRecord, TrialError> {
    let layout = TrialLayout::new(&request.trial);
    request.root_policy.check(&request.trial)?;
    request.root_policy.check(&request.client_home)?;
    if !request.executable.is_absolute() || !request.executable.is_file() {
        return Err(TrialError::Refused(
            "the client executable must be an absolute path to a file".to_owned(),
        ));
    }
    if request.phase != 1 {
        return Err(TrialError::Refused("an MCP trial has one phase".to_owned()));
    }
    let manifest = read_manifest(&layout)?;
    read_configured(&layout)?;
    if manifest.value.is_some() {
        return Err(TrialError::Refused(
            "a value trial is not an MCP trial".to_owned(),
        ));
    }
    if manifest.install.is_some()
        && file_digest(&manifest.vsift_executable)? != manifest.vsift_sha256
    {
        return Err(TrialError::Refused(
            "the installed vsift executable is not the one prepare verified".to_owned(),
        ));
    }
    if request.debug_prompt.is_none() {
        assert_cold_workspace(
            &layout.workspace(),
            request.cold_scan_stop.as_deref(),
            &[request.client_home.as_path()],
        )
        .map_err(|error| TrialError::Refused(error.to_string()))?;
    }
    let image_policy = Scenario::load(&layout.scenario())?.image_policy;
    let prompt = match &request.debug_prompt {
        Some(prompt) => prompt.clone(),
        None => phase_prompt(&layout, &manifest, request.phase)?,
    };
    let launch = ServerLaunch::for_trial(&manifest.vsift_executable, &layout)?;
    let arguments = with_server(
        request.client,
        client_arguments(request, &layout, image_policy, &prompt),
        &layout.harness().join(CLAUDE_MCP_CONFIG),
        &launch,
    )?;
    let environment = client_environment(request, &layout, &manifest)?;
    for directory in [
        layout.trial().join("tmp"),
        layout.raw(request.phase),
        layout.phase(request.phase),
    ] {
        fs::create_dir_all(&directory)
            .map_err(|error| TrialError::io_step("creating", &directory, error))?;
    }
    let client_setup = prepare_client(request, &layout)?;
    let client_version = client_version(&request.executable, &environment, &layout).await;
    let raw = layout.raw(request.phase);
    let stdout_path = raw.join("stdout.jsonl");
    let stderr_path = raw.join("stderr.txt");
    let times_path = raw.join(timing::TIMES_FILE);
    let stdout = tokio::fs::File::create(&stdout_path)
        .await
        .map_err(|error| TrialError::io_step("creating the raw stdout log", &stdout_path, error))?;
    let times = tokio::fs::File::create(&times_path)
        .await
        .map_err(|error| TrialError::io_step("creating the arrival times", &times_path, error))?;
    let stderr = File::create(&stderr_path)
        .map_err(|error| TrialError::io_step("creating the raw stderr log", &stderr_path, error))?;

    let mut command = tokio::process::Command::new(&request.executable);
    command
        .args(&arguments)
        .env_clear()
        .envs(environment.iter().map(|(name, value)| (name, value)))
        .current_dir(layout.workspace())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr));
    let mut wrapped = CommandWrap::from(command);
    contain(&mut wrapped);
    wrapped.wrap(KillOnDrop);
    let started_unix_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let started = Instant::now();
    let mut child = wrapped
        .spawn()
        .map_err(|error| TrialError::Process(format!("the client did not start: {error}")))?;
    let client_stdout = child
        .stdout()
        .take()
        .ok_or_else(|| TrialError::Process("the client's stdout could not be read".to_owned()))?;
    let copier = tokio::spawn(timing::copy_with_times(
        client_stdout,
        stdout,
        times,
        started,
    ));
    let waited = tokio::time::timeout(request.timeout, child.wait()).await;
    let timed_out = waited.is_err();
    let exit_code = if let Ok(status) = waited {
        status
            .map_err(|error| {
                TrialError::Process(format!("waiting for the client failed: {error}"))
            })?
            .code()
    } else {
        let _ = child.start_kill();
        let _ = tokio::time::timeout(Duration::from_secs(30), child.wait()).await;
        None
    };
    let wall_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    // As in run::run: a grandchild that outlives the client could hold the
    // pipe (L-229), so the copy stops 30 s after the client exits.
    let abort = copier.abort_handle();
    match tokio::time::timeout(Duration::from_secs(30), copier).await {
        Ok(Ok(Ok(()))) | Err(_) => abort.abort(),
        Ok(Ok(Err(error))) => {
            return Err(TrialError::io_step(
                "copying the client's stdout to",
                &stdout_path,
                error,
            ));
        }
        Ok(Err(error)) => {
            return Err(TrialError::Process(format!(
                "copying the client's stdout failed: {error}"
            )));
        }
    }
    let (stdout_text, stderr_text) = (read_lossy(&stdout_path)?, read_lossy(&stderr_path)?);
    let passed: Vec<String> = request
        .pass_environment
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .collect();
    let sign_in_leak_check = leak_check::with_passed_values(
        leak_check::scan(&request.client_home, &[&stdout_text, &stderr_text]),
        &passed,
        &[&stdout_text, &stderr_text],
    );
    write_json(
        &layout.phase(request.phase).join(SESSIONS_AFTER),
        &list_sessions(&manifest.vsift_executable, &layout),
    )?;
    let record = RunRecord {
        usage_limit: usage_limit::detect(request.client, &stdout_text, &stderr_text),
        client: request.client,
        client_version,
        model: request.model.clone(),
        phase: request.phase,
        arguments,
        environment_names: environment.iter().map(|(name, _)| name.clone()).collect(),
        client_setup,
        debug_prompt: request.debug_prompt.is_some(),
        sign_in_leak_check: Some(sign_in_leak_check),
        client_home: Some(request.client_home.clone()),
        started_unix_s,
        wall_ms,
        exit_code,
        timed_out,
        stdout_sha256: file_digest(&stdout_path)?,
        stderr_sha256: file_digest(&stderr_path)?,
        stdout: stdout_path,
        stderr: stderr_path,
    };
    write_json(&layout.phase(request.phase).join("run.json"), &record)?;
    Ok(record)
}

fn read_lossy(path: &Path) -> Result<String, TrialError> {
    fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .map_err(|error| TrialError::io_step("reading the raw log", path, error))
}

/// Lists the trial's session root with the trial's own `vsift` (`session list
/// --json`, every page), for G5. It runs a local command only.
#[must_use]
pub fn list_sessions(vsift: &Path, layout: &TrialLayout) -> SessionsAfter {
    let not_listed = |reason: String| SessionsAfter::NotListed { reason };
    let cli = match VsiftCli::new(vsift, layout) {
        Ok(cli) => cli,
        Err(error) => return not_listed(error.to_string()),
    };
    let mut sessions = Vec::new();
    let mut cursor: Option<u64> = None;
    for _ in 0..MAX_LIST_PAGES {
        let mut pieces: Vec<OsString> = arguments(&[&"session", &"list", &"--json"]);
        if let Some(cursor) = cursor {
            pieces.push("--cursor".into());
            pieces.push(cursor.to_string().into());
        }
        let outcome = match cli.json(&pieces) {
            Ok(outcome) => outcome,
            Err(error) => return not_listed(error.to_string()),
        };
        if outcome.value["status"] != "complete" {
            return not_listed(format!(
                "session list answered {}",
                outcome.value["error"]["code"].as_str().unwrap_or("no code")
            ));
        }
        let data = &outcome.value["data"];
        for item in data["items"].as_array().into_iter().flatten() {
            sessions.push((
                item["session_id"].as_str().unwrap_or_default().to_owned(),
                item["state"].as_str().unwrap_or_default().to_owned(),
            ));
        }
        match data["next_cursor"].as_u64() {
            Some(next) => cursor = Some(next),
            None => return SessionsAfter::Listed { sessions },
        }
    }
    not_listed(format!("more than {MAX_LIST_PAGES} pages"))
}

/// Reads a phase's session-root listing.
///
/// # Errors
///
/// [`TrialError`] when it is missing or malformed.
pub fn read_sessions_after(layout: &TrialLayout) -> Result<SessionsAfter, TrialError> {
    let path = layout.phase(1).join(SESSIONS_AFTER);
    let value: Value = vsift_agent_trials::error::read_json(&path)?;
    serde_json::from_value(value).map_err(|error| TrialError::json(SESSIONS_AFTER, error))
}

/// As `run::run`'s `prepare_client`: Claude Code's trust entry for this one
/// workspace, or Codex's writable root on Unix.
fn prepare_client(request: &RunRequest, layout: &TrialLayout) -> Result<Vec<String>, TrialError> {
    match request.client {
        ClientKind::ClaudeCode | ClientKind::ProcedureWalker => {
            let outcome = trust_workspace(&request.client_home, &layout.workspace())?;
            Ok(vec![
                match outcome {
                    TrustOutcome::Marked => {
                        "marked the trial workspace as trusted in the client home"
                    }
                    TrustOutcome::AlreadyTrusted => {
                        "the trial workspace was already trusted in the client home"
                    }
                }
                .to_owned(),
            ])
        }
        ClientKind::Codex => create_writable_roots(layout),
    }
}

/// As `run::run`'s: the per-user base, mode 0700, so Codex's Linux sandbox
/// can bind it (`vsift_agent_trials::run::codex_writable_root`).
#[cfg(unix)]
fn create_writable_roots(layout: &TrialLayout) -> Result<Vec<String>, TrialError> {
    use std::os::unix::fs::DirBuilderExt;
    let root = vsift_agent_trials::run::codex_writable_root(layout);
    if root.is_dir() {
        return Ok(Vec::new());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&root)
        .map_err(|error| TrialError::io_step("creating the per-user base", &root, error))?;
    Ok(vec![
        "created the per-user base (mode 0700) so Codex's Linux sandbox can bind it".to_owned(),
    ])
}

#[cfg(not(unix))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "One signature for every platform; only Unix can fail here"
)]
fn create_writable_roots(_layout: &TrialLayout) -> Result<Vec<String>, TrialError> {
    Ok(Vec::new())
}

#[cfg(windows)]
fn contain(command: &mut CommandWrap) {
    command.wrap(process_wrap::tokio::JobObject);
}

#[cfg(unix)]
fn contain(command: &mut CommandWrap) {
    command.wrap(process_wrap::tokio::ProcessGroup::leader());
}

#[cfg(not(any(unix, windows)))]
fn contain(_command: &mut CommandWrap) {}

/// `<client> --version`, which sends no prompt (as `run::run`'s).
async fn client_version(
    executable: &Path,
    environment: &[(String, OsString)],
    layout: &TrialLayout,
) -> Option<String> {
    let output = tokio::time::timeout(
        Duration::from_secs(30),
        tokio::process::Command::new(executable)
            .arg("--version")
            .env_clear()
            .envs(environment.iter().map(|(name, value)| (name, value)))
            .current_dir(layout.workspace())
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!text.is_empty()).then(|| text.chars().take(120).collect())
}

//! A stand-in for Claude Code and Codex in this crate's tests.
//!
//! It contacts nothing and starts no server. Started by `run` in a trial
//! workspace, it records the arguments, the working directory and the names
//! of the environment variables it received in `.stub/invocation.json`,
//! replays `stub-replay.jsonl` from the trial folder on stdout and exits 0.
//! The stream sits beside the workspace, not in it, because the cold
//! workspace check refuses any workspace file that names the tool. `--version` prints a
//! version and exits. As `vsift` (for the session listing after a run) it
//! answers `session list --json` with one complete page: the session of the
//! skill's example report, `open`, as a run that leaves it open ends.

use std::{env, fs, path::Path, process::ExitCode};

use serde_json::json;

/// The session `skills/vsift/examples/bug-report.handoff.json` is about.
const SESSION: &str = "ses_029c3fb5d81a720137fa6b2debb47acd";

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    if arguments.first().map(String::as_str) == Some("--version") {
        println!("stub 1.0.0");
        return ExitCode::SUCCESS;
    }
    if arguments.first().map(String::as_str) == Some("session") {
        println!(
            "{}",
            json!({
                "schema_version": "1",
                "command": "session.list",
                "status": "complete",
                "data": {
                    "items": [{"session_id": SESSION, "state": "open"}],
                    "next_cursor": null
                },
                "error": null,
                "warnings": []
            })
        );
        return ExitCode::SUCCESS;
    }
    let Ok(directory) = env::current_dir() else {
        return ExitCode::FAILURE;
    };
    let stub = directory.join(".stub");
    let names: Vec<String> = env::vars_os()
        .map(|(name, _)| name.to_string_lossy().into_owned())
        .collect();
    let invocation = json!({
        "arguments": arguments,
        "cwd": directory.to_string_lossy(),
        "environment_names": names,
    });
    if fs::write(stub.join("invocation.json"), invocation.to_string()).is_err() {
        return ExitCode::FAILURE;
    }
    if let Some(trial) = directory.parent() {
        replay(&trial.join("stub-replay.jsonl"));
    }
    eprintln!("stub client finished");
    ExitCode::SUCCESS
}

fn replay(path: &Path) {
    if let Ok(text) = fs::read_to_string(path) {
        print!("{text}");
    }
}

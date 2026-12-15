//! Public command-line contract tests against the compiled executable.

#[path = "support/stage_program.rs"]
mod stage_program;

use assert_cmd::Command;
use serde_json::Value;
use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

/// A private configuration base for one test: a folder the test creates
/// itself and removes when the guard drops, also when the test fails.
///
/// The base the binary is pointed at is a child of that folder that does not
/// exist yet, so a test can still see whether a command created it. The guard
/// removes only the folder it created (`create_dir` fails on one that already
/// exists), never a path it did not make (#423).
struct ConfigBase {
    owned: PathBuf,
    base: PathBuf,
}

impl ConfigBase {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random).map_err(|_| std::io::Error::other("random source failed"))?;
        let mut suffix = String::with_capacity(32);
        for byte in random {
            write!(&mut suffix, "{byte:02x}")?;
        }
        let owned = std::env::temp_dir().join(format!("vsift-cli-config-test-{suffix}"));
        std::fs::create_dir(&owned)?;
        let base = owned.join("base");
        Ok(Self { owned, base })
    }

    fn path(&self) -> &Path {
        &self.base
    }
}

impl Drop for ConfigBase {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.owned);
    }
}

fn with_config_base<'a>(command: &'a mut Command, base: &Path) -> &'a mut Command {
    command
        .env("LOCALAPPDATA", base)
        .env("XDG_CONFIG_HOME", base)
        .env("XDG_DATA_HOME", base.join("data"))
        .env("HOME", base)
}

fn config_root(base: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        base.join("Library/Application Support/vsift")
    }
    #[cfg(not(target_os = "macos"))]
    {
        base.join("vsift")
    }
}

fn run(arguments: &[&str]) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    Ok(with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(arguments)
        .output()?)
}

fn parse_stdout(output: &std::process::Output) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// The words of a help text, one space apart: where a line wraps is layout.
fn flowed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// P14 PR 7, #454 and design note E2: `--help` puts the commands a person
/// reads first, then what an assistant without the skill reads: the worked
/// example (the supplied transcript path included), how to cite, small numbers
/// and the operator-only note. Every command's `--help` says the two global
/// options are for operators. `command::tests` parses every command the
/// example names.
#[test]
fn long_help_puts_the_person_first_and_keeps_the_assistants_guidance()
-> Result<(), Box<dyn std::error::Error>> {
    let help = run(&["--help"])?;
    assert!(help.status.success());
    let text = flowed(&String::from_utf8(help.stdout)?);
    for needle in [
        "A typical investigation",
        "vsift setup check --json",
        "vsift ingest <video> --json",
        "--transcript <file>",
        "--transcript-offset <microseconds>",
        "vsift job start <session> --json",
        "vsift job status <job> --json",
        "vsift handoff check --json",
        "are for operators who run VSift as a service",
        "plan is theirs to accept",
        "For operators who run a worker host; an agent leaves it out.",
        "Cite every fact.",
        "names the id that says or shows it",
        "a transcript segment (tsg_...)",
        "a frame or crop (evd_...)",
        "Small numbers can be misread.",
        "a frame where the screen has settled",
        "vsift frame neighbours <session> <evidence> --json",
    ] {
        assert!(text.contains(needle), "missing {needle}");
    }
    let person = text.find("Get started").ok_or("no Get started group")?;
    let citing = text.find("Cite every fact.").ok_or("no citing")?;
    let example = text.find("A typical investigation").ok_or("no guidance")?;
    assert!(person < citing && citing < example, "{text}");
    let ingest = String::from_utf8(run(&["ingest", "--help"])?.stdout)?;
    assert!(
        ingest.contains("--session-root") && ingest.contains("an agent leaves it out"),
        "the subcommand help says it too"
    );
    Ok(())
}

/// Design note E2: `-h` is the commands and the key options. It leaves out
/// the assistant's guidance and the operators' options, and tells an assistant
/// that stopped there where to read on.
#[test]
fn short_help_is_for_a_person_and_points_an_assistant_to_the_long_help()
-> Result<(), Box<dyn std::error::Error>> {
    let help = run(&["-h"])?;
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout)?;
    for needle in [
        "point it at a video",
        "vsift <video> [--output <folder>] [--keep <folder>]",
        "Get started",
        "Explore a video step by step",
        "Advanced",
        "--json",
        "read  vsift --help  to the end",
    ] {
        assert!(text.contains(needle), "missing {needle}");
    }
    for needle in [
        "A typical investigation",
        "--session-root",
        "--host-isolation",
    ] {
        assert!(!text.contains(needle), "kept {needle}");
    }
    let ingest = String::from_utf8(run(&["ingest", "-h"])?.stdout)?;
    assert!(ingest.contains("Examples:"), "{ingest}");
    assert!(ingest.contains("Guide: https://"), "{ingest}");
    assert!(!ingest.contains("--session-root"), "{ingest}");
    Ok(())
}

/// Design note E1: plain `vsift` is the short help, runs no check, and is
/// neither `-h` nor `--help`.
#[test]
fn plain_vsift_says_where_to_start_and_runs_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .env("PATH", "")
        .output()?;
    assert!(output.status.success());
    assert_eq!(output.stderr, [] as [u8; 0]);
    let text = String::from_utf8(output.stdout)?;
    for needle in [
        "vsift setup ",
        "vsift ./meeting.mp4 ",
        "New here? Start with  vsift setup",
        "vsift --help",
    ] {
        assert!(text.contains(needle), "missing {needle}: {text}");
    }
    assert!(!text.contains("Usage:"), "{text}");
    assert!(!base.exists(), "plain vsift wrote to the per-user folders");
    Ok(())
}

/// Design note E3: `vsift help <command>` is the same as `<command> --help`,
/// at every depth.
#[test]
fn help_command_is_the_long_help() -> Result<(), Box<dyn std::error::Error>> {
    for (help, flag) in [
        (vec!["help"], vec!["--help"]),
        (vec!["help", "watch"], vec!["watch", "--help"]),
        (
            vec!["help", "setup", "check"],
            vec!["setup", "check", "--help"],
        ),
    ] {
        let by_command = run(&help)?;
        assert!(by_command.status.success(), "{help:?}");
        assert_eq!(by_command.stdout, run(&flag)?.stdout, "{help:?}");
    }
    let unknown = run(&["help", "nope", "--json"])?;
    assert_eq!(unknown.status.code(), Some(2));
    assert_eq!(
        parse_stdout(&unknown)?["error"]["remediation"][0]["command"]["arguments"],
        serde_json::json!(["--help"])
    );
    Ok(())
}

/// Design note E4: help a program reads is the text as written, whatever
/// width the environment claims.
#[test]
fn piped_help_ignores_the_environments_width() -> Result<(), Box<dyn std::error::Error>> {
    for arguments in [["--help"].as_slice(), ["ingest", "--help"].as_slice()] {
        let config = ConfigBase::new()?;
        let base = config.path();
        let narrow = with_config_base(&mut Command::cargo_bin("vsift")?, base)
            .args(arguments)
            .env("COLUMNS", "40")
            .output()?;
        let plain = with_config_base(&mut Command::cargo_bin("vsift")?, base)
            .args(arguments)
            .env_remove("COLUMNS")
            .output()?;
        assert!(narrow.status.success(), "{arguments:?}");
        assert_eq!(narrow.stdout, plain.stdout, "{arguments:?}");
    }
    Ok(())
}

/// #340: an agent that has only the help learns, before it runs `audio`, that
/// the clip is for a person or a speech tool, that a coding agent cannot
/// listen to it, and that the transcript is how it reads speech. The root
/// help lists the command by what it is for and says the rest in the
/// assistant's part; `audio -h` and `audio --help` say it all, and the long
/// form says what reading the file's bytes gives.
#[test]
fn audio_help_says_a_coding_agent_cannot_listen_and_reads_the_transcript()
-> Result<(), Box<dyn std::error::Error>> {
    let needles = [
        "for a person or a speech tool to play",
        "a coding agent cannot listen to it",
        "transcript get",
    ];

    let root = String::from_utf8(run(&["--help"])?.stdout)?;
    let listed = root
        .lines()
        .find(|line| line.trim_start().starts_with("audio "))
        .ok_or("the root help does not list audio")?;
    assert!(listed.contains(needles[0]), "root help: {listed}");
    let root = flowed(&root);
    for needle in needles {
        assert!(root.contains(needle), "root help: {needle}");
    }

    for flag in ["-h", "--help"] {
        let output = run(&["audio", flag])?;
        assert!(output.status.success(), "{flag}");
        let text = flowed(&String::from_utf8(output.stdout)?);
        for needle in needles {
            assert!(text.contains(needle), "audio {flag}: missing {needle}");
        }
    }
    let long = String::from_utf8(run(&["audio", "--help"])?.stdout)?;
    assert!(
        long.contains("reading the file's bytes (for example with base64) tells it nothing"),
        "{long}"
    );
    Ok(())
}

#[test]
fn help_and_version_publish_the_r0_namespace() -> Result<(), Box<dyn std::error::Error>> {
    let help = run(&["--help"])?;
    let help_text = String::from_utf8(help.stdout)?;

    assert!(help.status.success());
    assert!(help_text.contains("point it at a video"));
    for namespace in [
        "setup",
        "ingest",
        "session",
        "transcript",
        "search",
        "candidates",
        "frame",
        "audio",
        "crop",
        "bundle",
        "job",
    ] {
        assert!(help_text.contains(namespace), "missing {namespace}");
    }

    let version = run(&["--version"])?;
    assert!(version.status.success());
    // The workspace version, not a copy of it: a release bump touches only the
    // manifests, which the candidate-to-stable check (P14 PR 8) relies on.
    assert_eq!(
        String::from_utf8(version.stdout)?.trim(),
        format!("vsift {}", env!("CARGO_PKG_VERSION"))
    );
    Ok(())
}

/// `setup --help` prints the setup help and probes nothing. Plain `vsift
/// setup` is the setup door since 0.3.0 (ADR 0036); `setup_door_cli` runs it.
#[test]
fn setup_help_displays_help_and_does_not_probe() -> Result<(), Box<dyn std::error::Error>> {
    let output = run(&["setup", "--help"])?;
    let stdout = String::from_utf8(output.stdout)?;

    assert!(output.status.success());
    assert!(stdout.contains(" setup [OPTIONS]\n"), "{stdout}");
    assert!(stdout.contains("installs nothing until you"), "{stdout}");
    assert!(!stdout.contains("Status:"));
    assert_eq!(output.stderr, [] as [u8; 0]);
    Ok(())
}

#[test]
fn json_parse_failures_have_one_complete_machine_result() -> Result<(), Box<dyn std::error::Error>>
{
    for arguments in [
        vec!["--json", "unknown-command"],
        vec!["setup", "install", "--json"],
    ] {
        let output = run(&arguments)?;
        let value = parse_stdout(&output)?;

        assert_eq!(output.status.code(), Some(2));
        assert_eq!(value["schema_version"], "1");
        assert_eq!(value["command"], "parse");
        assert_eq!(value["status"], "failed");
        assert_eq!(value["error"]["code"], "INVALID_ARGUMENT");
        assert_eq!(output.stderr, [] as [u8; 0]);
        assert_eq!(output.stdout.last(), Some(&b'\n'));
        assert!(!output.stdout[..output.stdout.len().saturating_sub(1)].contains(&b'\n'));
    }
    Ok(())
}

#[test]
fn setup_check_json_is_structural_and_environment_independent()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "check", "--json", "--timeout-seconds", "1"])
        .env("PATH", "")
        .output()?;
    let value = parse_stdout(&output)?;

    assert_eq!(output.status.code(), Some(2));
    assert_eq!(value["schema_version"], "1");
    assert_eq!(value["command"], "setup.check");
    assert_eq!(value["status"], "blocked");
    assert_eq!(value["verification_scope"], "executable_probe_only");
    assert_eq!(value["local_asr_model"], "not_checked");
    let dependencies = value["dependencies"].as_array();
    assert_eq!(dependencies.map(Vec::len), Some(3));
    if let Some(dependencies) = dependencies {
        assert!(dependencies.iter().all(|item| item["status"] == "missing"));
        assert!(
            dependencies
                .iter()
                .all(|item| item["lookup"] == "filtered_path")
        );
        assert!(
            dependencies
                .iter()
                .all(|item| item["remediation"]["required_authority"] == "user")
        );
    }
    assert_eq!(output.stderr, [] as [u8; 0]);
    Ok(())
}

/// Issue #391 raised the default deadline of the probes from five seconds to
/// thirty. The option that replaces it kept its range: the binary still takes
/// 1 and 60 and still refuses 0 and 61 as a rejected command line.
#[test]
fn the_setup_check_deadline_option_keeps_its_range() -> Result<(), Box<dyn std::error::Error>> {
    for accepted in ["1", "60"] {
        let config = ConfigBase::new()?;
        let base = config.path();
        let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
            .args(["setup", "check", "--json", "--timeout-seconds", accepted])
            .env("PATH", "")
            .output()?;
        let value = parse_stdout(&output)?;
        assert_eq!(value["command"], "setup.check", "{accepted}");
        assert_eq!(value["status"], "blocked", "{accepted}");
    }
    for refused in ["0", "61"] {
        let output = run(&["setup", "check", "--json", "--timeout-seconds", refused])?;
        let value = parse_stdout(&output)?;
        assert_eq!(output.status.code(), Some(2), "{refused}");
        assert_eq!(value["command"], "parse", "{refused}");
        assert_eq!(value["error"]["code"], "INVALID_ARGUMENT", "{refused}");
    }
    Ok(())
}

/// This asserts that a stand-in tool answers, so it runs under the default
/// deadline and names none: under an explicit five seconds, the default
/// before #391, it could fail on a loaded machine for the very reason of
/// that issue.
#[test]
fn off_path_whisper_is_selectable_without_installing_or_disclosing_its_path()
-> Result<(), Box<dyn std::error::Error>> {
    let binary = Command::cargo_bin("vsift")?.get_program().to_os_string();
    let config = ConfigBase::new()?;
    let base = config.path();
    let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "check", "--json", "--whisper"])
        .arg(&binary)
        .env("PATH", "")
        .output()?;
    let value = parse_stdout(&output)?;

    assert_eq!(output.status.code(), Some(2));
    assert_eq!(value["dependencies"][2]["status"], "available");
    assert_eq!(value["dependencies"][2]["lookup"], "explicit_path");
    assert_eq!(
        value["dependencies"][2]["validation"],
        "executable_probe_only"
    );
    assert_eq!(value["dependencies"][2]["remediation"], Value::Null);
    assert!(
        !String::from_utf8_lossy(&output.stdout).contains(&binary.to_string_lossy().to_string())
    );
    Ok(())
}

/// D4: `setup check` reports the registered model and why local ASR was not
/// verified, keeps the v1 constant fields, and never discloses the model path.
#[test]
fn setup_check_reports_an_unreviewed_model_without_running_or_disclosing_it()
-> Result<(), Box<dyn std::error::Error>> {
    let binary = Command::cargo_bin("vsift")?.get_program().to_os_string();
    let config = ConfigBase::new()?;
    let base = config.path();
    std::fs::create_dir_all(base)?;
    let model = base.join("ggml-unreviewed-model.bin");
    std::fs::write(&model, b"not a reviewed whisper.cpp model")?;
    // `setup configure-model` refuses this file since 0.4.0 (Q1); the record an
    // older release wrote for it is seeded directly, and is still reported.
    vsift_infrastructure::UserDependencyConfigStore::at(config_root(base))?
        .configure_model(&model)?;

    let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "check", "--json"])
        .arg("--ffmpeg")
        .arg(&binary)
        .arg("--ffprobe")
        .arg(&binary)
        .arg("--whisper")
        .arg(&binary)
        .env("PATH", "")
        .output()?;
    let value = parse_stdout(&output)?;

    assert_eq!(value["verification_scope"], "executable_probe_only");
    assert_eq!(value["local_asr_model"], "not_checked");
    assert_eq!(
        value["local_asr"],
        serde_json::json!({
            "model": {"status": "unrecognised", "profile": null, "source": "registered"},
            "verification": {
                "status": "not_run", "source": null, "not_run_reason": "model_not_pinned",
                "check": null, "reason": null
            }
        })
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("ggml-unreviewed-model"));
    assert!(!stdout.contains(&binary.to_string_lossy().to_string()));
    Ok(())
}

#[test]
fn invalid_explicit_selection_does_not_fall_back_to_path() -> Result<(), Box<dyn std::error::Error>>
{
    let output = run(&["setup", "check", "--json", "--whisper", "relative-whisper"])?;
    let value = parse_stdout(&output)?;

    assert_eq!(value["dependencies"][2]["lookup"], "explicit_path");
    assert_eq!(value["dependencies"][2]["status"], "unhealthy");
    assert_eq!(
        value["dependencies"][2]["remediation"]["reason"],
        "unhealthy"
    );
    // Whether managed installation could supply the tool on this host.
    // Every catalogue offers whisper.cpp (ADR 0032: Ubuntu 24.04 x86-64,
    // Windows x86-64 and macOS arm64).
    let expected = if vsift_infrastructure::accepted_host_catalogue()?.is_some() {
        "catalogue_accepted"
    } else {
        "unavailable_target"
    };
    assert_eq!(
        value["dependencies"][2]["remediation"]["managed_install"],
        expected
    );
    Ok(())
}

#[test]
fn headless_setup_check_jsonl_returns_one_bounded_terminal_remediation()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args([
            "setup",
            "check",
            "--events",
            "jsonl",
            "--timeout-seconds",
            "1",
        ])
        .env("PATH", "")
        .output()?;
    let lines: Vec<&[u8]> = output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .collect();

    assert_eq!(output.status.code(), Some(2));
    assert_eq!(lines.len(), 1);
    let event: Value = serde_json::from_slice(lines[0])?;
    assert_eq!(event["event"], "terminal");
    assert_eq!(
        event["result"]["data"]["verification_scope"],
        "executable_probe_only"
    );
    assert_eq!(
        event["result"]["data"]["dependencies"][0]["remediation"]["required_authority"],
        "user"
    );
    assert_eq!(output.stderr, [] as [u8; 0]);
    Ok(())
}

#[test]
fn configured_off_path_selection_persists_and_per_call_path_overrides_it()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let binary = Command::cargo_bin("vsift")?.get_program().to_os_string();
    let configured = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "configure", "whisper", "--executable"])
        .arg(&binary)
        .arg("--json")
        .output()?;
    let configured_value = parse_stdout(&configured)?;
    assert!(configured.status.success());
    assert_eq!(configured_value["data"]["source"], "configured_user_path");
    assert_eq!(
        configured_value["data"]["validation"],
        "canonical_file_only"
    );
    assert!(
        !String::from_utf8_lossy(&configured.stdout)
            .contains(&binary.to_string_lossy().to_string())
    );

    let checked = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "check", "--json"])
        .env("PATH", "")
        .output()?;
    let checked_value = parse_stdout(&checked)?;
    assert_eq!(
        checked_value["dependencies"][2]["lookup"],
        "configured_user_path"
    );
    assert_eq!(checked_value["dependencies"][2]["status"], "available");

    let overridden = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "check", "--json", "--whisper", "relative-whisper"])
        .env("PATH", "")
        .output()?;
    let overridden_value = parse_stdout(&overridden)?;
    assert_eq!(
        overridden_value["dependencies"][2]["lookup"],
        "explicit_path"
    );
    assert_eq!(overridden_value["dependencies"][2]["status"], "unhealthy");
    Ok(())
}

/// Q1 (2026-12-03): `setup configure-model` refuses a file that is not a
/// reviewed pinned model, which could never run, with `INVALID_ARGUMENT` and
/// the fixed remediation naming the reviewed files; it writes nothing, never
/// prints the path, and leaves an earlier registration (here one an older
/// release wrote for a stand-in) exactly as it was, still reported by
/// `setup check` as `unrecognised`.
#[test]
fn an_unreviewed_model_is_refused_at_registration_and_the_previous_one_stays()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    std::fs::create_dir_all(base)?;
    let model = base.join("ggml-medium.bin");
    std::fs::write(&model, b"a whisper.cpp model VSift has not reviewed")?;
    let register = || -> Result<std::process::Output, Box<dyn std::error::Error>> {
        Ok(with_config_base(&mut Command::cargo_bin("vsift")?, base)
            .args(["setup", "configure-model", "--file"])
            .arg(&model)
            .arg("--json")
            .output()?)
    };
    let assert_refused = |output: &std::process::Output| -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(output.status.code(), Some(2));
        let response = parse_stdout(output)?;
        assert_eq!(response["command"], "setup.configure-model");
        assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");
        assert_eq!(
            response["error"]["remediation"][0]["summary"],
            vsift_contract::MODEL_NOT_REVIEWED_REMEDIATION
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(!stdout.contains("ggml-medium"), "the path was printed");
        Ok(())
    };

    // Nothing registered before: nothing is written.
    assert_refused(&register()?)?;
    assert!(!config_root(base).join("dependencies-v1.json").exists());

    // An earlier registration stays byte for byte.
    let previous = base.join("previous-model.bin");
    std::fs::write(&previous, b"the model an older release registered")?;
    vsift_infrastructure::UserDependencyConfigStore::at(config_root(base))?
        .configure_model(&previous)?;
    let record = config_root(base).join("dependencies-v1.json");
    let before = std::fs::read(&record)?;
    assert_refused(&register()?)?;
    assert_eq!(std::fs::read(&record)?, before);
    let stored: Value = serde_json::from_slice(&before)?;
    assert_eq!(
        stored["model"],
        std::fs::canonicalize(&previous)?.to_string_lossy().as_ref()
    );
    let checked = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "check", "--json"])
        .env("PATH", "")
        .output()?;
    let checked = parse_stdout(&checked)?;
    assert_eq!(checked["local_asr_model"], "not_checked");
    assert_eq!(checked["local_asr"]["model"]["status"], "unrecognised");
    Ok(())
}

#[test]
fn invalid_configure_path_has_no_persistent_side_effect() -> Result<(), Box<dyn std::error::Error>>
{
    let config = ConfigBase::new()?;
    let base = config.path();
    let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args([
            "setup",
            "configure",
            "ffmpeg",
            "--executable",
            "relative",
            "--json",
        ])
        .output()?;
    let value = parse_stdout(&output)?;
    assert_eq!(value["error"]["code"], "INVALID_ARGUMENT");
    assert!(!base.exists());
    Ok(())
}

#[test]
fn corrupt_user_config_fails_closed_without_an_ambient_probe()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let binary = Command::cargo_bin("vsift")?.get_program().to_os_string();
    let configured = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "configure", "whisper", "--executable"])
        .arg(&binary)
        .arg("--json")
        .output()?;
    assert!(configured.status.success());
    std::fs::write(
        config_root(base).join("dependencies-v1.json"),
        br#"{"schema_version":1,"unknown":true}"#,
    )?;
    let checked = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "check", "--json"])
        .env("PATH", "")
        .output()?;
    let value = parse_stdout(&checked)?;
    assert_eq!(value["error"]["code"], "INTEGRITY_FAILURE");
    assert!(value["data"].is_null());
    Ok(())
}

#[test]
fn reviewed_setup_plan_checks_first_and_never_installs() -> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "plan", "--profile", "desktop", "--json"])
        .env("PATH", "")
        .output()?;
    let value = parse_stdout(&output)?;
    assert!(output.status.success());
    assert_eq!(value["command"], "setup.plan");
    assert_eq!(value["status"], "complete");
    assert_eq!(value["data"]["readiness"], "blocked");
    assert_planning_target(&value["data"], 3);
    assert_eq!(
        value["data"]["dependencies"][0]["required_authority"],
        "user"
    );
    Ok(())
}

#[test]
fn install_refuses_an_unreadable_plan_without_mutation() -> Result<(), Box<dyn std::error::Error>> {
    let output = run(&[
        "setup",
        "install",
        "--plan",
        "missing.json",
        "--accept-plan",
        "unknown",
        "--json",
    ])?;
    let value = parse_stdout(&output)?;
    assert_eq!(output.status.code(), Some(7));
    assert_eq!(value["command"], "setup.install");
    assert_eq!(value["error"]["code"], "STORAGE_IO");
    assert_eq!(value["data"], Value::Null);
    Ok(())
}

#[test]
fn setup_plan_uses_configured_off_path_tool_but_does_not_call_it_qualified()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let binary = Command::cargo_bin("vsift")?.get_program().to_os_string();
    let configured = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "configure", "whisper", "--executable"])
        .arg(&binary)
        .arg("--json")
        .output()?;
    assert!(configured.status.success());
    let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "plan", "--profile", "worker", "--json"])
        .env("PATH", "")
        .output()?;
    let value = parse_stdout(&output)?;
    assert!(output.status.success());
    assert_eq!(value["data"]["profile"], "worker");
    assert_eq!(value["data"]["dependencies"][2]["status"], "available");
    assert_eq!(
        value["data"]["dependencies"][2]["disposition"],
        "existing_executable_probe_only"
    );
    assert_planning_target(&value["data"], 2);
    Ok(())
}

#[test]
fn headless_plan_jsonl_has_one_terminal_and_no_install_authority()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "plan", "--profile", "worker", "--events", "jsonl"])
        .env("PATH", "")
        .output()?;
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout)?;
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1);
    let event: Value = serde_json::from_str(lines[0])?;
    assert_eq!(event["event"], "terminal");
    assert_eq!(event["command"], "setup.plan");
    assert_planning_target(&event["result"]["data"], 3);
    Ok(())
}

/// The plan's managed part on this host: the catalogues of Ubuntu 24.04
/// x86-64, Windows x86-64 and macOS arm64 (ADR 0032) each offer all three core
/// components, so each plans the same actions; any other host plans none.
fn assert_planning_target(data: &Value, expected_actions: usize) {
    let expected_actions = match data["target"].as_str() {
        Some("ubuntu_24_04_x86_64" | "windows_x86_64" | "macos_arm64") => Some(expected_actions),
        _ => None,
    };
    if let Some(expected_actions) = expected_actions {
        assert_eq!(data["managed_install"], "catalogue_accepted");
        assert_eq!(
            data["actions"].as_array().map(Vec::len),
            Some(expected_actions)
        );
        assert_eq!(data["plan_digest"].as_str().map(str::len), Some(64));
        assert_eq!(data["dependencies"][0]["disposition"], "managed_install");
    } else {
        assert_eq!(data["managed_install"], "unavailable_target");
        assert_eq!(data["plan_digest"], Value::Null);
        assert_eq!(data["actions"], serde_json::json!([]));
        assert_eq!(
            data["dependencies"][0]["disposition"],
            "manual_selection_required"
        );
    }
}

/// Denies replacement of the stored configuration record natively.
///
/// Unix denies writes to the private directory; Windows marks the record
/// read-only, which the atomic replacement cannot overwrite. Returns `false`
/// when the current user bypasses Unix permission bits (root), because a
/// denied write cannot then be observed.
#[cfg(unix)]
fn deny_record_replacement(config: &Path) -> std::io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(config, std::fs::Permissions::from_mode(0o500))?;
    let probe = config.join("permission-probe");
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            std::fs::remove_file(&probe)?;
            Ok(false)
        }
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => Ok(true),
        Err(error) => Err(error),
    }
}

#[cfg(unix)]
fn allow_record_replacement(config: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(config, std::fs::Permissions::from_mode(0o700))
}

#[cfg(windows)]
fn deny_record_replacement(config: &Path) -> std::io::Result<bool> {
    set_read_only(&config.join("dependencies-v1.json"), true)?;
    Ok(true)
}

#[cfg(windows)]
fn allow_record_replacement(config: &Path) -> std::io::Result<()> {
    set_read_only(&config.join("dependencies-v1.json"), false)
}

#[cfg(unix)]
fn set_read_only(path: &Path, read_only: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let mode = if read_only { 0o555 } else { 0o755 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(windows)]
#[allow(
    clippy::permissions_set_readonly_false,
    reason = "On Windows this toggles only the read-only attribute the test set"
)]
fn set_read_only(path: &Path, read_only: bool) -> std::io::Result<()> {
    let mut permissions = std::fs::metadata(path)?.permissions();
    permissions.set_readonly(read_only);
    std::fs::set_permissions(path, permissions)
}

#[test]
fn denied_configuration_storage_fails_typed_without_prompting_or_changing_the_record()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let binary = Command::cargo_bin("vsift")?.get_program().to_os_string();
    let configured = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "configure", "ffmpeg", "--executable"])
        .arg(&binary)
        .arg("--json")
        .output()?;
    assert!(configured.status.success());
    let root = config_root(base);
    let record = root.join("dependencies-v1.json");
    let before = std::fs::read(&record)?;
    let result = (|| {
        if !deny_record_replacement(&root)? {
            // Permission bits do not bind this user, so denial is unobservable.
            return Ok(());
        }
        let denied = with_config_base(&mut Command::cargo_bin("vsift")?, base)
            .args(["setup", "configure", "ffprobe", "--executable"])
            .arg(&binary)
            .arg("--json")
            .timeout(std::time::Duration::from_secs(30))
            .output()?;
        allow_record_replacement(&root)?;
        let value = parse_stdout(&denied)?;

        assert_eq!(denied.status.code(), Some(7));
        assert_eq!(value["command"], "setup.configure");
        assert_eq!(value["status"], "failed");
        assert_eq!(value["error"]["code"], "STORAGE_IO");
        assert_eq!(value["error"]["retryable"], false);
        assert_eq!(value["error"]["remediation"], serde_json::json!([]));
        assert_eq!(denied.stderr, [] as [u8; 0]);
        assert_eq!(std::fs::read(&record)?, before);
        for entry in std::fs::read_dir(&root)? {
            assert!(
                !entry?.file_name().to_string_lossy().ends_with(".pending"),
                "a pending record was left behind"
            );
        }
        Ok::<(), Box<dyn std::error::Error>>(())
    })();
    let _ = allow_record_replacement(&root);
    result
}

#[test]
fn read_only_tool_install_is_selectable_without_write_access()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let install_folder = ConfigBase::new()?;
    let install = install_folder.path();
    std::fs::create_dir_all(install)?;
    let source = std::path::PathBuf::from(Command::cargo_bin("vsift")?.get_program());
    let tool = install.join(source.file_name().ok_or("binary has no file name")?);
    stage_program::stage_program(&source, &tool)?;
    set_read_only(&tool, true)?;
    let result = (|| {
        let before = std::fs::metadata(&tool)?;
        let configured = with_config_base(&mut Command::cargo_bin("vsift")?, base)
            .args(["setup", "configure", "whisper", "--executable"])
            .arg(&tool)
            .arg("--json")
            .output()?;
        assert!(configured.status.success());
        let checked = with_config_base(&mut Command::cargo_bin("vsift")?, base)
            .args(["setup", "check", "--json"])
            .env("PATH", "")
            .output()?;
        let value = parse_stdout(&checked)?;
        assert_eq!(value["dependencies"][2]["lookup"], "configured_user_path");
        assert_eq!(value["dependencies"][2]["status"], "available");

        let after = std::fs::metadata(&tool)?;
        assert!(after.permissions().readonly());
        assert_eq!(after.len(), before.len());
        assert_eq!(after.modified()?, before.modified()?);
        Ok::<(), Box<dyn std::error::Error>>(())
    })();
    set_read_only(&tool, false)?;
    result
}

#[test]
fn saved_plan_acceptance_is_revalidated_without_mutation() -> Result<(), Box<dyn std::error::Error>>
{
    let config = ConfigBase::new()?;
    let base = config.path();
    let plans_folder = ConfigBase::new()?;
    let plans = plans_folder.path();
    std::fs::create_dir_all(plans)?;
    let planned = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "plan", "--profile", "desktop", "--json"])
        .env("PATH", "")
        .output()?;
    assert!(planned.status.success());
    let plan_file = plans.join("plan.json");
    std::fs::write(&plan_file, &planned.stdout)?;
    assert_eq!(parse_stdout(&planned)?["status"], "complete");
    // A qualified host's real digest would start a real install (P13 PR
    // 4), which this test must never do; it proves only refusals, so it
    // accepts with a digest that is not the plan's.
    let digest = "0".repeat(64);
    let install = |accept: &str| -> Result<Value, Box<dyn std::error::Error>> {
        let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
            .args(["setup", "install", "--plan"])
            .arg(&plan_file)
            .args(["--accept-plan", accept, "--json"])
            .env("PATH", "")
            .timeout(std::time::Duration::from_secs(30))
            .output()?;
        assert_eq!(output.status.code(), Some(2));
        parse_stdout(&output)
    };

    // An unqualified target has no plan to accept; on a qualified one the
    // digest does not accept the plan. Neither mutates state.
    let unchanged = install(&digest)?;
    assert_eq!(unchanged["error"]["code"], "INVALID_ARGUMENT");
    // On Windows and macOS the managed root shares the configuration's
    // folder (ADR 0032); a refusal comes before the install guard, so that
    // folder is not created at all (until 0.3.0-rc.2 the guard came first
    // and created it).
    assert!(
        !config_root(base).exists(),
        "a refusal created per-user state"
    );
    assert!(
        !base.join("data").exists(),
        "a refusal created the managed root"
    );

    let binary = Command::cargo_bin("vsift")?.get_program().to_os_string();
    let configured = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "configure", "whisper", "--executable"])
        .arg(&binary)
        .arg("--json")
        .output()?;
    assert!(configured.status.success());
    let record = config_root(base).join("dependencies-v1.json");
    let before = std::fs::read(&record)?;
    let changed = install(&digest)?;
    assert_eq!(changed["error"]["code"], "INVALID_ARGUMENT");
    assert_eq!(changed["data"], Value::Null);
    assert_eq!(std::fs::read(&record)?, before);
    Ok(())
}

#[test]
fn unqualified_plan_rejects_corrupt_byo_config_before_probing()
-> Result<(), Box<dyn std::error::Error>> {
    let config = ConfigBase::new()?;
    let base = config.path();
    let binary = Command::cargo_bin("vsift")?.get_program().to_os_string();
    let configured = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "configure", "whisper", "--executable"])
        .arg(&binary)
        .arg("--json")
        .output()?;
    assert!(configured.status.success());
    std::fs::write(
        config_root(base).join("dependencies-v1.json"),
        br#"{"schema_version":1,"unknown":true}"#,
    )?;
    let output = with_config_base(&mut Command::cargo_bin("vsift")?, base)
        .args(["setup", "plan", "--profile", "desktop", "--json"])
        .env("PATH", "")
        .output()?;
    let value = parse_stdout(&output)?;
    assert_eq!(output.status.code(), Some(7));
    assert_eq!(value["error"]["code"], "INTEGRITY_FAILURE");
    assert_eq!(value["data"], Value::Null);
    Ok(())
}

/// Q1 (2026-12-03): both model remediations name exactly the reviewed
/// whisper.cpp model files, each with its exact size, as the managed
/// catalogue's own reviewed list holds them. Both ways: a profile added there
/// (Q2's `small` ones, for example) fails here until the fixed text names it in
/// the same change, and the text can never name a file `configure-model` would
/// refuse (the planner's ruling of 2026-12-03).
#[test]
fn every_reviewed_model_is_named_in_the_remediations() -> Result<(), Box<dyn std::error::Error>> {
    let reviewed = vsift_infrastructure::reviewed_whisper_models()?;
    let mut expected: Vec<&str> = reviewed.iter().map(|model| model.file_name).collect();
    expected.sort_unstable();
    for remediation in [
        vsift_contract::UNPINNED_MODEL_REMEDIATION,
        vsift_contract::MODEL_NOT_REVIEWED_REMEDIATION,
    ] {
        let mut named: Vec<&str> = remediation
            .split(|character: char| character.is_whitespace() || character == ',')
            .map(|word| {
                word.trim_matches(|character: char| {
                    matches!(character, '(' | ')' | '.' | ';' | ':')
                })
            })
            .filter(|word| word.starts_with("ggml-"))
            .collect();
        named.sort_unstable();
        named.dedup();
        assert_eq!(named, expected, "the model files named in: {remediation}");
    }
    for model in reviewed {
        let digits = model.integrity.bytes().to_string();
        let mut grouped = String::new();
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index) % 3 == 0 {
                grouped.push(',');
            }
            grouped.push(digit);
        }
        let named = format!("{} ({grouped} bytes", model.file_name);
        for remediation in [
            vsift_contract::UNPINNED_MODEL_REMEDIATION,
            vsift_contract::MODEL_NOT_REVIEWED_REMEDIATION,
        ] {
            assert!(
                remediation.contains(&named),
                "{named} is missing from: {remediation}"
            );
        }
    }
    Ok(())
}

//! The client set-up, the scenario and the freezes, at the lowest layer:
//! argument building for each client with and without the server, the
//! committed settings against the catalogue, the scenario under the P14
//! validator, the loop's length against P07's speed, and the freezes (the
//! P14 batches' unchanged, the MCP trial's own).

mod common;

use std::{error::Error, fmt::Write as _, fs, path::PathBuf, time::Duration};

use common::repository;
use serde_json::Value;
use vsift_agent_trials::{
    freeze as p14,
    layout::TrialLayout,
    roots::RootPolicy,
    run::{RunRequest, client_arguments},
    scenario::{ClipBuild, ImagePolicy, Scenario},
    skill::SkillReferences,
    trace::ClientKind,
    truth::CorpusTruth,
};
use vsift_mcp_trials::{
    freeze,
    scenario::{Catalogue, McpScenario, SCENARIOS},
    server::{CLAUDE_MCP_SETTINGS, ServerLaunch, claude_config, with_server},
};

type TestResult = Result<(), Box<dyn Error>>;

const SIDECAR: &str = "M-01-f05-long-bug-report.mcp.json";

fn layout() -> TrialLayout {
    TrialLayout::new(if cfg!(windows) {
        PathBuf::from("C:\\trials\\run-0001")
    } else {
        PathBuf::from("/trials/run-0001")
    })
}

fn request(client: ClientKind) -> RunRequest {
    RunRequest {
        trial: layout().trial().to_path_buf(),
        phase: 1,
        client,
        executable: PathBuf::from("client"),
        model: "a-model".to_owned(),
        client_home: PathBuf::from("home"),
        timeout: Duration::from_secs(1),
        max_turns: 120,
        path_directories: Vec::new(),
        pass_environment: Vec::new(),
        system_path: Vec::new(),
        root_policy: RootPolicy::new(Vec::new(), Vec::new()),
        debug_prompt: None,
        cold_scan_stop: None,
    }
}

fn launch() -> Result<ServerLaunch, Box<dyn Error>> {
    let vsift = layout().trial().join("install").join("vsift.exe");
    Ok(ServerLaunch::for_trial(&vsift, &layout())?)
}

#[test]
fn claude_code_gets_the_p14_arguments_and_then_only_the_server_file() -> TestResult {
    let layout = layout();
    let default = client_arguments(
        &request(ClientKind::ClaudeCode),
        &layout,
        ImagePolicy::ClientDefault,
        "the prompt",
    );
    let config = layout.harness().join("mcp-config.json");
    let with = with_server(ClientKind::ClaudeCode, default.clone(), &config, &launch()?)?;
    assert_eq!(with[..default.len()], default[..]);
    assert_eq!(
        with[default.len()..],
        [
            "--tools".to_owned(),
            String::new(),
            "--mcp-config".to_owned(),
            config.to_string_lossy().into_owned()
        ]
    );
    assert!(!default.iter().any(|argument| argument == "--tools"));
    assert!(default.contains(&"--strict-mcp-config".to_owned()));
    assert!(!default.iter().any(|argument| argument == "--mcp-config"));
    Ok(())
}

#[test]
fn codex_gets_the_p14_arguments_and_the_server_before_the_prompt() -> TestResult {
    let layout = layout();
    let default = client_arguments(
        &request(ClientKind::Codex),
        &layout,
        ImagePolicy::Disabled,
        "the prompt",
    );
    let with = with_server(
        ClientKind::Codex,
        default.clone(),
        &layout.harness().join("x"),
        &launch()?,
    )?;
    let kept = default.len() - 1;
    assert_eq!(with[..kept], default[..kept]);
    assert_eq!(with.last(), Some(&"the prompt".to_owned()));
    let added = &with[kept..with.len() - 1];
    assert_eq!(added.len(), 6);
    assert!(added.iter().step_by(2).all(|flag| flag == "-c"));
    assert!(
        added[1].starts_with("mcp_servers.vsift.command='") && added[1].ends_with("vsift.exe'")
    );
    assert_eq!(added[3], "mcp_servers.vsift.args=['mcp']");
    assert!(added[5].starts_with("mcp_servers.vsift.env={ LOCALAPPDATA = '"));
    assert!(default.contains(&"--ignore-user-config".to_owned()));
    assert!(
        !default
            .iter()
            .any(|argument| argument.starts_with("mcp_servers"))
    );
    Ok(())
}

#[test]
fn the_server_file_names_one_stdio_server_with_the_trials_environment() -> TestResult {
    let config = claude_config(&launch()?)?;
    let servers = config["mcpServers"].as_object().ok_or("no servers")?;
    assert_eq!(servers.len(), 1);
    let server = &servers["vsift"];
    assert_eq!(server["type"], "stdio");
    assert_eq!(server["args"], serde_json::json!(["mcp"]));
    assert!(
        server["command"]
            .as_str()
            .is_some_and(|command| command.ends_with("vsift.exe"))
    );
    let environment = server["env"].as_object().ok_or("no env")?;
    for (name, value) in layout().user_environment() {
        assert_eq!(
            environment[&name],
            value.to_string_lossy().as_ref(),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn a_path_with_a_quote_is_refused() {
    let layout = TrialLayout::new(PathBuf::from(if cfg!(windows) {
        "C:\\it's"
    } else {
        "/it's"
    }));
    let vsift = layout.trial().join("vsift");
    assert!(ServerLaunch::for_trial(&vsift, &layout).is_err());
    assert!(ServerLaunch::for_trial(&PathBuf::from("vsift"), &self::layout()).is_err());
}

#[test]
fn the_settings_allow_exactly_the_catalogue_without_the_ask_only_tools() -> TestResult {
    let repository = repository();
    let catalogue = Catalogue::load(&repository)?;
    let sidecar = McpScenario::load(&repository.join(SCENARIOS).join(SIDECAR))?;
    let settings: Value =
        serde_json::from_str(&fs::read_to_string(repository.join(CLAUDE_MCP_SETTINGS))?)?;
    let mut allowed: Vec<String> = settings["permissions"]["allow"]
        .as_array()
        .ok_or("no allow list")?
        .iter()
        .filter_map(|rule| rule.as_str().map(str::to_owned))
        .collect();
    allowed.sort();
    let mut expected: Vec<String> = sidecar
        .allowed_tools(&catalogue)
        .iter()
        .map(|tool| format!("mcp__vsift__{tool}"))
        .collect();
    expected.sort();
    assert_eq!(allowed, expected);
    assert_eq!(catalogue.tools().len(), 14);
    assert_eq!(sidecar.ask_only_tools, ["name_speaker", "ocr"]);
    assert_eq!(settings["permissions"]["defaultMode"], "dontAsk");
    let denied: Vec<&str> = settings["permissions"]["deny"]
        .as_array()
        .ok_or("no deny list")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for tool in [
        "Bash",
        "Read",
        "Write",
        "Edit",
        "WebFetch",
        "WebSearch",
        "Task",
        "Agent",
        "Skill",
    ] {
        assert!(denied.contains(&tool), "{tool} is not denied");
    }
    assert_eq!(settings["enableAllProjectMcpServers"], false);
    // The 0.4.0-rc.2 trial: the comment claimed every built-in was denied,
    // and ScheduleWakeup, on no list, ran. The settings now say what keeps
    // the built-ins away (`--tools ""`), and claim no more.
    let comment = settings["$comment"].as_str().ok_or("no $comment")?;
    assert!(
        !comment.contains("Every built-in tool is denied"),
        "{comment}"
    );
    assert!(comment.contains("--tools"), "{comment}");
    Ok(())
}

#[test]
fn the_scenario_is_a_valid_cold_scenario_with_a_valid_sidecar() -> TestResult {
    let repository = repository();
    let path = repository.join(SCENARIOS).join(SIDECAR);
    let sidecar = McpScenario::load(&path)?;
    let base = Scenario::load(&sidecar.base_path(&path))?;
    let truth = CorpusTruth::load(&repository.join("fixtures").join("corpus"))?;
    base.validate(&truth, &SkillReferences::load(&repository)?.policy)?;
    sidecar.validate(&base, &Catalogue::load(&repository)?)?;
    assert_eq!(base.truth_events, ["F05-E03"]);
    // The planner's ruling: the question ends at the citing sentence, and
    // asks neither for the check nor for the close.
    let prompt = &base.phases[0].prompt;
    assert!(prompt.ends_with("citing the moments and frames you rely on."));
    for word in ["check", "close", "session"] {
        assert!(
            !prompt.to_lowercase().contains(word),
            "the question hints {word:?}"
        );
    }
    Ok(())
}

/// P07's measured real-time factor of the `base` model on this kind of host
/// (Windows 11, Intel Xeon E5-2698 v4, 4 recogniser threads, run A with the
/// machine to itself): 0.388 (`docs/planning/p07-asr-qualification.md`).
const P07_BASE_RTF_PER_MILLE: u64 = 388;

/// The fastest a watched transcription is expected to run there: up to 8
/// recogniser threads instead of P07's 4 (`recognizer_threads` and
/// `leaving_one_free`), taken as at most a 1.6-fold gain.
const FASTEST_EXPECTED_RTF_PER_MILLE: u64 = P07_BASE_RTF_PER_MILLE * 10 / 16;

#[test]
fn the_loop_is_long_enough_for_five_minutes_of_transcription_at_p07s_speed() -> TestResult {
    let repository = repository();
    let path = repository.join(SCENARIOS).join(SIDECAR);
    let sidecar = McpScenario::load(&path)?;
    let base = Scenario::load(&sidecar.base_path(&path))?;
    let truth = CorpusTruth::load(&repository.join("fixtures").join("corpus"))?;
    let Some(ClipBuild::Loop { extra_copies }) = base.fixture.build else {
        return Err("the MCP scenario's recording is not a loop".into());
    };
    let total_s = truth.fixture("F05")?.duration_us / 1_000_000 * (u64::from(extra_copies) + 1);
    assert_eq!(total_s, 1500, "25 minutes");
    let fastest_s = total_s * FASTEST_EXPECTED_RTF_PER_MILLE / 1000;
    assert!(
        fastest_s >= sidecar.minimum_transcription_s,
        "{fastest_s} s at the fastest expected speed is under {} s",
        sidecar.minimum_transcription_s
    );
    let p07_s = total_s * P07_BASE_RTF_PER_MILLE / 1000;
    assert!(
        sidecar.timeout_s > p07_s * 2,
        "the run's limit leaves time after the transcription"
    );
    Ok(())
}

/// The P14 batches that run on `0.4.0-rc.1` under their committed freezes.
const BATCHES: [u32; 2] = [2, 3];

#[test]
fn the_p14_batch_freezes_still_report_nothing_changed() -> TestResult {
    for batch in BATCHES {
        let file = repository()
            .join("docs")
            .join("planning")
            .join("p14-agent-trials")
            .join(format!("batch-{batch}"))
            .join("freeze.json");
        let problems = p14::check(&repository(), &file, None)?;
        assert_eq!(problems, Vec::<String>::new(), "batch {batch}");
    }
    Ok(())
}

#[test]
fn the_mcp_freeze_holds_over_itself_and_names_a_changed_component() -> TestResult {
    let repository = repository();
    let scratch = std::env::temp_dir().join(format!(
        "vsift-mcp-freeze-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::create_dir(&scratch)?;
    let file = scratch.join("freeze.json");
    let written = freeze::write(
        &repository,
        "0000000000000000000000000000000000000000",
        &file,
    )?;
    assert_eq!(written.components.len(), freeze::COMPONENTS.len());
    let p14 = p14::compute(&repository, "x")?;
    assert_eq!(written.components["grader"], p14.components["grader"]);
    assert_eq!(freeze::check(&repository, &file)?, Vec::<String>::new());

    let mut changed: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
    changed["components"]["mcp_scenarios"] = Value::String("0".repeat(64));
    let mut text = String::new();
    for (name, digest) in changed["components"].as_object().ok_or("no components")? {
        writeln!(text, "{name}={}", digest.as_str().unwrap_or_default())?;
    }
    changed["freeze_sha256"] =
        Value::String(vsift_agent_trials::skill::sha256_hex(text.as_bytes()));
    fs::write(&file, changed.to_string())?;
    assert_eq!(
        freeze::check(&repository, &file)?,
        vec!["mcp_scenarios changed since the freeze".to_owned()]
    );
    fs::remove_dir_all(&scratch)?;
    Ok(())
}

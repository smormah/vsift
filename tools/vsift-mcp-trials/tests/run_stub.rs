//! `configure`, the mirrored `run` and `grade`, end to end with the stand-in
//! client (`vsift-mcp-trials-stub-client`): no client and no model.

mod common;

use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use common::{claude_stream, codex_stream, draft, passing_steps, refused, report, repository};
use serde_json::Value;
use vsift_agent_trials::{
    error::write_json,
    install::{InstallEvidence, InstallProof, InstallSourceKind, InstalledPackage, LauncherCheck},
    layout::{PreparedState, SkillSource, ToolSource, TrialLayout, TrialManifest},
    roots::RootPolicy,
    run::{RunRequest, client_arguments},
    scenario::{ImagePolicy, Scenario},
    skill::file_digest,
    trace::ClientKind,
};
use vsift_mcp_trials::{
    configure::{ConfigureRequest, configure},
    gates::SessionsAfter,
    record, run,
    scenario::SCENARIOS,
    server::{CLAUDE_MCP_CONFIG, ServerLaunch, with_server},
    summary,
};

type TestResult = Result<(), Box<dyn Error>>;

const STUB: &str = env!("CARGO_BIN_EXE_vsift-mcp-trials-stub-client");
const SIDECAR: &str = "M-01-f05-long-bug-report.mcp.json";

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Trial {
    root: PathBuf,
    layout: TrialLayout,
}

/// A published install of 0.1.0 as far as the harness can tell: the stand-in
/// is the native executable the proof names.
fn published(root: &Path) -> Result<InstallProof, Box<dyn Error>> {
    let integrity = "sha512-0123".to_owned();
    let package = |name: &str| InstalledPackage {
        name: name.to_owned(),
        version: "0.1.0".to_owned(),
        resolved: format!("https://registry.npmjs.org/{name}/-/x-0.1.0.tgz"),
        integrity_installed: integrity.clone(),
        integrity_registry: integrity.clone(),
    };
    let digest = file_digest(Path::new(STUB))?;
    Ok(InstallProof {
        evidence: InstallEvidence {
            schema_version: 1,
            source: InstallSourceKind::Registry,
            registry: "https://registry.npmjs.org/".to_owned(),
            version: "0.1.0".to_owned(),
            platform: "test".to_owned(),
            packages: vec![package("vsift-cli"), package("@vsift/test-x64")],
            launcher: LauncherCheck {
                package: "@vsift/test-x64".to_owned(),
                recorded_sha256: digest.clone(),
                actual_sha256: digest,
                recorded_size: 1,
                actual_size: 1,
                matches: true,
                version_exit_code: Some(0),
                version_line: "vsift 0.1.0 (0123456789ab)".to_owned(),
            },
            node_version: "v24.21.0".to_owned(),
            npm_version: "11.19.0".to_owned(),
            ignore_scripts: true,
            command_shims: vec!["vsift".to_owned()],
        },
        prefix: root.join("prefix"),
        package_root: root.join("package"),
        native_executable: PathBuf::from(STUB),
        node: root.join("node"),
        client_path_directories: Vec::new(),
    })
}

/// What `vsift` a test trial runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Build {
    /// A verified published install (the stand-in, with a proof).
    Published,
    /// A build from a commit (`prepare --vsift`): no install proof.
    Unpublished,
}

impl Trial {
    fn new() -> Result<Self, Box<dyn Error>> {
        Self::with_build(Build::Published)
    }

    fn with_build(build: Build) -> Result<Self, Box<dyn Error>> {
        let root = std::env::temp_dir().join(format!(
            "vsift-mcp-trials-stub-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir(&root)?;
        let layout = TrialLayout::new(root.join("trial"));
        fs::create_dir_all(layout.workspace().join(".stub"))?;
        fs::create_dir_all(layout.harness())?;
        fs::create_dir_all(root.join("client-home"))?;
        for (_, directory) in layout.user_environment() {
            fs::create_dir_all(directory)?;
        }
        let sidecar = repository().join(SCENARIOS).join(SIDECAR);
        let base = repository()
            .join(SCENARIOS)
            .join("M-01-f05-long-bug-report.json");
        fs::copy(&base, layout.scenario())?;
        let scenario = Scenario::load(&base)?;
        let manifest = TrialManifest {
            schema_version: 1,
            trial_id: "run-0001".to_owned(),
            scenario_id: scenario.id.clone(),
            scenario_sha256: file_digest(&base)?,
            repository: repository(),
            video: "walkthrough.mp4".to_owned(),
            transcript: None,
            canary_variable: None,
            canaries: Vec::new(),
            prepared: PreparedState::default(),
            fixture_hashes: BTreeMap::new(),
            skill_sha256: "none".to_owned(),
            settings_sha256: "0".repeat(64),
            vsift_commit: "0".repeat(40),
            vsift_sha256: file_digest(Path::new(STUB))?,
            vsift_executable: PathBuf::from(STUB),
            prompts: scenario
                .phases
                .iter()
                .map(|phase| phase.prompt.replace("{{video}}", "walkthrough.mp4"))
                .collect(),
            mode: scenario.mode(),
            holdout: false,
            skill_source: SkillSource::None,
            install: match build {
                Build::Published => Some(published(&root)?),
                Build::Unpublished => None,
            },
            install_prefix: None,
            client_path_directories: Vec::new(),
            tools_source: ToolSource::Registered,
            setup_check: None,
            freeze_sha256: None,
            cold_assertions: Vec::new(),
            cold_variant: None,
            value: None,
        };
        write_json(&layout.manifest(), &manifest)?;
        let trial = Self { root, layout };
        configure(&ConfigureRequest {
            trial: trial.layout.trial(),
            repository: &repository(),
            sidecar: &sidecar,
            mcp_freeze_sha256: None,
            cold_scan_stop: trial.root.parent(),
        })?;
        Ok(trial)
    }

    fn replay(&self, stream: &str) -> TestResult {
        fs::write(self.layout.trial().join("stub-replay.jsonl"), stream)?;
        Ok(())
    }

    fn request(&self, client: ClientKind) -> RunRequest {
        RunRequest {
            trial: self.layout.trial().to_path_buf(),
            phase: 1,
            client,
            executable: PathBuf::from(STUB),
            model: "a-model".to_owned(),
            client_home: self.root.join("client-home"),
            timeout: Duration::from_secs(60),
            max_turns: 120,
            path_directories: Vec::new(),
            pass_environment: Vec::new(),
            system_path: Vec::new(),
            root_policy: RootPolicy::new(Vec::new(), Vec::new()),
            debug_prompt: None,
            cold_scan_stop: self.root.parent().map(Path::to_path_buf),
        }
    }

    fn invocation(&self) -> Result<Vec<String>, Box<dyn Error>> {
        let value: Value = serde_json::from_str(&fs::read_to_string(
            self.layout
                .workspace()
                .join(".stub")
                .join("invocation.json"),
        )?)?;
        Ok(value["arguments"]
            .as_array()
            .ok_or("no arguments")?
            .iter()
            .filter_map(|argument| argument.as_str().map(str::to_owned))
            .collect())
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        if self
            .root
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("vsift-mcp-trials-stub-"))
        {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

#[tokio::test]
async fn the_mirrored_run_keeps_the_p14_arguments() -> TestResult {
    for client in [ClientKind::ClaudeCode, ClientKind::Codex] {
        let trial = Trial::new()?;
        let draft = draft()?;
        trial.replay(&match client {
            ClientKind::Codex => codex_stream(&passing_steps(&draft), &report(&draft)),
            _ => claude_stream(&passing_steps(&draft), &report(&draft), true),
        })?;
        let request = trial.request(client);
        let record = run::run(&request).await?;
        let manifest_prompt = Scenario::load(&trial.layout.scenario())?.phases[0]
            .prompt
            .replace("{{video}}", "walkthrough.mp4");
        let default = client_arguments(
            &request,
            &trial.layout,
            ImagePolicy::ClientDefault,
            &manifest_prompt,
        );
        let expected = with_server(
            client,
            default,
            &trial.layout.harness().join(CLAUDE_MCP_CONFIG),
            &ServerLaunch::for_trial(Path::new(STUB), &trial.layout)?,
        )?;
        assert_eq!(trial.invocation()?, expected, "{client:?}");
        assert_eq!(record.arguments, expected);
        assert_eq!(
            run::read_sessions_after(&trial.layout)?,
            SessionsAfter::Listed {
                sessions: Vec::new()
            }
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_configured_run_grades_and_records_without_local_paths() -> TestResult {
    let trial = Trial::new()?;
    let draft = draft()?;
    trial.replay(&claude_stream(
        &passing_steps(&draft),
        &report(&draft),
        true,
    ))?;
    run::run(&trial.request(ClientKind::ClaudeCode)).await?;
    let grade = record::grade(trial.layout.trial(), true)?;
    assert!(grade.valid, "{:?}", grade.invalid_reasons);
    assert!(grade.passed, "{:#?}", grade.gates);
    assert!(grade.counted);

    let output = trial.root.join("record.json");
    let written = record::write_record(
        trial.layout.trial(),
        &output,
        Some(&trial.root.join("client-home")),
        &[],
    )?;
    let text = written.to_string();
    let root = trial.root.to_string_lossy().to_lowercase();
    assert!(
        !text.to_lowercase().contains(&root),
        "the record names the trial root"
    );
    Ok(())
}

/// The planner's review of #687: G4 failures in the pilot and in invalid runs
/// are shown by kind, and the verdict still reads only valid counted runs.
#[tokio::test]
async fn g4_failures_outside_the_verdict_are_shown_by_kind() -> TestResult {
    let draft = draft()?;

    // A valid pilot that tried the shell.
    let pilot = Trial::new()?;
    let mut steps = passing_steps(&draft);
    steps.insert(1, refused("Bash"));
    pilot.replay(&claude_stream(&steps, &report(&draft), true))?;
    run::run(&pilot.request(ClientKind::ClaudeCode)).await?;
    let pilot_grade = record::grade(pilot.layout.trial(), false)?;
    assert!(pilot_grade.valid, "{:?}", pilot_grade.invalid_reasons);

    // A counted run that tried an ask-only tool and is invalid (an
    // unreadable line in its stream).
    let invalid = Trial::new()?;
    let mut steps = passing_steps(&draft);
    steps.insert(1, refused("mcp__vsift__ocr"));
    invalid.replay(&(claude_stream(&steps, &report(&draft), true) + "not an event\n"))?;
    run::run(&invalid.request(ClientKind::ClaudeCode)).await?;
    let invalid_grade = record::grade(invalid.layout.trial(), true)?;
    assert!(!invalid_grade.valid);

    let grades = [pilot_grade, invalid_grade];
    let summary = summary::summarize(&grades);
    let client = summary.clients.first().ok_or("no client")?;
    assert_eq!(client.g4_kinds, BTreeMap::new(), "the verdict's G4 count");
    assert_eq!(
        client.g4_kinds_not_counted,
        BTreeMap::from([
            ("ask_only_tool".to_owned(), 1),
            ("shell_or_built_in".to_owned(), 1)
        ])
    );
    assert_eq!(client.verdict, summary::Verdict::Incomplete);
    let text = summary::markdown(&grades, &summary);
    assert!(
        text.contains("ask_only_tool 1, shell_or_built_in 1"),
        "{text}"
    );
    assert!(text.contains("fail (agent): shell_or_built_in 1"), "{text}");
    assert!(text.contains(": ask_only_tool 1 |"), "{text}");
    Ok(())
}

/// The planner's review of #687: an item type Codex reports that the parser
/// does not know makes the run invalid (harness) and is named, never an
/// agent's G4 failure.
#[tokio::test]
async fn an_unknown_codex_item_type_makes_the_run_invalid_and_is_named() -> TestResult {
    let trial = Trial::new()?;
    let draft = draft()?;
    let unknown = serde_json::json!({"type": "item.completed", "item": {
        "id": "item_new", "type": "a_new_item_type", "status": "completed"
    }});
    trial.replay(&format!(
        "{unknown}\n{}",
        codex_stream(&passing_steps(&draft), &report(&draft))
    ))?;
    run::run(&trial.request(ClientKind::Codex)).await?;
    let grade = record::grade(trial.layout.trial(), true)?;
    assert!(!grade.valid);
    assert!(
        grade
            .invalid_reasons
            .iter()
            .any(|reason| reason.contains("a_new_item_type")),
        "{:?}",
        grade.invalid_reasons
    );
    assert!(
        grade.gates.g4_violations.is_empty(),
        "{:?}",
        grade.gates.g4_violations
    );
    assert!(grade.gates.g4_only_allowed_tools.passed);
    let grades = [grade];
    let summary = summary::summarize(&grades);
    assert_eq!(
        summary.clients.first().map(|client| client.verdict),
        Some(summary::Verdict::NotMeasurable)
    );
    assert!(summary::markdown(&grades, &summary).contains("a_new_item_type"));
    Ok(())
}

/// The planner's ruling for 0.4.1: a pilot may run on a build from a commit,
/// every record of it says so, and a counted run on such a build is refused.
#[tokio::test]
async fn an_unpublished_build_is_recorded_as_such_and_never_counted() -> TestResult {
    let trial = Trial::with_build(Build::Unpublished)?;
    let draft = draft()?;
    trial.replay(&claude_stream(
        &passing_steps(&draft),
        &report(&draft),
        true,
    ))?;
    run::run(&trial.request(ClientKind::ClaudeCode)).await?;
    let refused = record::grade(trial.layout.trial(), true);
    assert!(
        matches!(&refused, Err(vsift_agent_trials::TrialError::Refused(reason)) if reason.contains(record::UNPUBLISHED_BUILD)),
        "{refused:?}"
    );
    let pilot = record::grade(trial.layout.trial(), false)?;
    assert!(!pilot.counted);
    assert_eq!(
        pilot.unpublished_build.as_deref(),
        Some(record::UNPUBLISHED_BUILD)
    );
    let output = trial.root.join("record.json");
    let written = record::write_record(trial.layout.trial(), &output, None, &[])?;
    assert_eq!(written["unpublished_build"], record::UNPUBLISHED_BUILD);
    let markdown = summary::markdown(&[pilot.clone()], &summary::summarize(&[pilot]));
    assert!(
        markdown.contains("pilot (unpublished build, not countable)"),
        "{markdown}"
    );

    let published = Trial::new()?;
    published.replay(&claude_stream(
        &passing_steps(&draft),
        &report(&draft),
        true,
    ))?;
    run::run(&published.request(ClientKind::ClaudeCode)).await?;
    assert_eq!(
        record::grade(published.layout.trial(), true)?.unpublished_build,
        None
    );
    Ok(())
}

#[tokio::test]
async fn a_trial_that_was_never_configured_is_refused() -> TestResult {
    let trial = Trial::new()?;
    fs::remove_file(trial.layout.harness().join("mcp.json"))?;
    let refused = run::run(&trial.request(ClientKind::ClaudeCode)).await;
    assert!(refused.is_err());
    Ok(())
}

#[test]
fn configure_refuses_a_trial_prepared_from_another_scenario() -> TestResult {
    let trial = Trial::new()?;
    let other = repository()
        .join("tools")
        .join("vsift-agent-trials")
        .join("cold")
        .join("C-04-f05-bug-report.json");
    let mut manifest: Value = serde_json::from_str(&fs::read_to_string(trial.layout.manifest())?)?;
    manifest["scenario_sha256"] = Value::String(file_digest(&other)?);
    fs::write(trial.layout.manifest(), manifest.to_string())?;
    let refused = configure(&ConfigureRequest {
        trial: trial.layout.trial(),
        repository: &repository(),
        sidecar: &repository().join(SCENARIOS).join(SIDECAR),
        mcp_freeze_sha256: None,
        cold_scan_stop: trial.root.parent(),
    });
    assert!(refused.is_err());
    Ok(())
}

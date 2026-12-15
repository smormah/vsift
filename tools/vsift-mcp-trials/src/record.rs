//! Grades a finished MCP run, and writes its bounded record.
//!
//! The grade (`harness/phase-1/mcp-grade.json`) holds the five gates
//! ([`crate::gates`]), whether the run is valid, the usage the client
//! reported, the timeline, the truth match (reported, never gated: the
//! planner's ruling of 2026-12-06, 8) and a summary of each tool use. It is
//! local and holds paths; [`write_record`] writes the committed form, with
//! every local path, user name and canary replaced by the P14 harness's own
//! redactions, and never the answers' text.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vsift_agent_trials::{
    TrialError,
    error::{read_json, write_json},
    layout::{TrialLayout, TrialManifest},
    record::{MAX_RECORD_BYTES, Redactions},
    run::{RunRecord, read_manifest, read_run},
    scenario::Scenario,
    timing,
    trace::{self, ClientKind, Usage},
    truth::CorpusTruth,
};
use vsift_contract::HandoffChecker;

use crate::{
    configure::read_configured,
    gates::{GateInput, Gates, decide},
    run::read_sessions_after,
    scenario::Catalogue,
    stream::{self, McpStream, ServerState, ToolName},
};

/// The grade file, in the phase folder.
pub const GRADE_FILE: &str = "mcp-grade.json";

/// What every record of a run on an unpublished build says
/// ([`McpGrade::unpublished_build`]).
pub const UNPUBLISHED_BUILD: &str = "unpublished build, not countable";

/// One tool use, as a record keeps it: no arguments and no answer text.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CallSummary {
    /// Position, from 0.
    pub index: usize,
    /// The tool (`vsift/<tool>`, `<server>/<tool>` or the client's own name).
    pub tool: String,
    /// The envelope's status, when the answer had one.
    pub status: Option<String>,
    /// The failure code of a failed envelope.
    pub error_code: Option<String>,
    /// When it was asked, in milliseconds from the client's start.
    pub requested_ms: Option<u64>,
    /// When it was answered.
    pub answered_ms: Option<u64>,
    /// Image blocks in the answer.
    pub images: usize,
    /// Whether the client refused it.
    pub denied: bool,
}

/// What the report states of the scenario's truth (reported, not gated).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct TruthReport {
    /// The truth events.
    pub events: Vec<String>,
    /// Their key facts.
    pub key_facts: usize,
    /// The key facts the final message states (their manifest terms).
    pub stated: Vec<String>,
}

/// The grade of one MCP run.
#[allow(
    clippy::struct_excessive_bools,
    reason = "A record of independent facts about one run (valid, passed, timed out, counted), not a state machine"
)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpGrade {
    /// Record version, 1.
    pub schema_version: u32,
    /// The trial.
    pub trial_id: String,
    /// The MCP scenario.
    pub scenario_id: String,
    /// The client.
    pub client: ClientKind,
    /// The model passed.
    pub model: String,
    /// What `<client> --version` printed.
    pub client_version: Option<String>,
    /// Whether the run counts at all (no harness failure).
    pub valid: bool,
    /// Why not, when it does not.
    pub invalid_reasons: Vec<String>,
    /// Valid, and every gate passed.
    pub passed: bool,
    /// The gates.
    pub gates: Gates,
    /// Whether the client reported the server as connected.
    pub server: ServerState,
    /// The usage the client reported.
    pub usage: Usage,
    /// The client's turns, if it said.
    pub turns: Option<u64>,
    /// Wall time.
    pub wall_ms: u64,
    /// Whether the harness stopped the client at the timeout.
    pub timed_out: bool,
    /// The client's exit code.
    pub exit_code: Option<i32>,
    /// The truth match.
    pub truth: TruthReport,
    /// Every tool use.
    pub calls: Vec<CallSummary>,
    /// The P14 freeze the trial was prepared under.
    pub p14_freeze_sha256: Option<String>,
    /// The MCP freeze the trial was configured under.
    pub mcp_freeze_sha256: Option<String>,
    /// The `VSift` commit under test, as the operator named it.
    pub vsift_commit: String,
    /// Whether the operator counts this run (a pilot does not).
    #[serde(default)]
    pub counted: bool,
    /// [`UNPUBLISHED_BUILD`] when the run's `vsift` was not a verified
    /// published install (a pilot on a build from a commit, the planner's
    /// ruling for 0.4.1): such a run is never counted. Absent for a published
    /// install, and in records written before 0.4.1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unpublished_build: Option<String>,
}

fn summarize_call(call: &stream::McpCall) -> CallSummary {
    CallSummary {
        index: call.index,
        tool: match &call.name {
            ToolName::Vsift(tool) => format!("vsift/{tool}"),
            ToolName::OtherServer(tool)
            | ToolName::Bookkeeping(tool)
            | ToolName::ToolLoader(tool)
            | ToolName::BuiltIn(tool) => tool.clone(),
        },
        status: call.status().map(str::to_owned),
        error_code: call.error_code().map(str::to_owned),
        requested_ms: call.requested_ms,
        answered_ms: call.answered_ms,
        images: call.images,
        denied: call.denied,
    }
}

/// Why a run is invalid before any gate: the P14 harness's rules, plus the
/// server's state.
fn invalid_reasons(run: &RunRecord, stream: &McpStream) -> Vec<String> {
    let mut reasons = Vec::new();
    if run.debug_prompt {
        reasons.push("a debug run (run --debug-prompt) is never a trial".to_owned());
    }
    if run.usage_limit.is_some() {
        reasons.push("the client stopped at its usage limit".to_owned());
    }
    if run
        .sign_in_leak_check
        .as_ref()
        .is_some_and(|check| check.found)
    {
        reasons.push("a sign-in value appeared in the client's output".to_owned());
    }
    if stream.unparsed_lines > 0 {
        reasons.push(format!(
            "{} stream line(s) were not JSON",
            stream.unparsed_lines
        ));
    }
    // The planner's review of #687: a stream format the harness does not
    // know is the harness's failure, never the agent's G4 rule break.
    if !stream.unknown_item_types.is_empty() {
        reasons.push(format!(
            "the client reported item type(s) the harness does not know: {}",
            stream.unknown_item_types.join(", ")
        ));
    }
    let vsift_answered = stream
        .calls
        .iter()
        .any(|call| call.vsift_tool().is_some() && call.envelope.is_some());
    match stream.server {
        ServerState::NotConnected => {
            reasons.push("the client did not report the VSift server as connected".to_owned());
        }
        ServerState::Unreported if !vsift_answered => reasons.push(
            "no VSift tool answered and the client does not report its servers: the server may not have started"
                .to_owned(),
        ),
        _ => {}
    }
    if run.timed_out && stream.calls.is_empty() {
        reasons.push("the client timed out before its first tool use".to_owned());
    }
    reasons
}

/// Grades phase 1 of a finished MCP run and writes [`GRADE_FILE`].
///
/// # Errors
///
/// [`TrialError`] when the trial is not configured or a file it needs is
/// missing or malformed.
pub fn grade(trial: &Path, counted: bool) -> Result<McpGrade, TrialError> {
    let layout = TrialLayout::new(trial);
    let manifest = read_manifest(&layout)?;
    let unpublished = unpublished_because(&manifest);
    if counted && !unpublished.is_empty() {
        return Err(TrialError::Refused(format!(
            "a counted run needs the published candidate, and this trial ran an {UNPUBLISHED_BUILD}: {}",
            unpublished.join("; ")
        )));
    }
    let (configured, _) = read_configured(&layout)?;
    let run = read_run(&layout, 1)?;
    let stdout = std::fs::read(&run.stdout)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .map_err(|error| TrialError::io_at(&run.stdout, error))?;
    let times = timing::read_times(&layout.raw(1).join(timing::TIMES_FILE));
    let stream = stream::parse(run.client, &stdout, times.as_deref());
    let trace = trace::parse(run.client, &stdout)?;
    let catalogue = Catalogue::load(&manifest.repository)?;
    let checker = HandoffChecker::new()
        .map_err(|error| TrialError::Invalid(format!("the handoff check: {error:?}")))?;
    let sessions_after = read_sessions_after(&layout)?;
    let gates = decide(&GateInput {
        stream: &stream,
        final_message: trace.final_message.as_deref(),
        allowed_tools: &configured.allowed_tools,
        ask_only_tools: &configured.ask_only_tools,
        sessions_after: &sessions_after,
        checker: &checker,
    });
    for tool in &configured.allowed_tools {
        if !catalogue.contains(tool) {
            return Err(TrialError::Invalid(format!(
                "the trial allowed {tool}, which the catalogue no longer lists"
            )));
        }
    }
    let mut reasons = invalid_reasons(&run, &stream);
    reasons.extend(gates.harness_reasons());
    let scenario = Scenario::load(&layout.scenario())?;
    let truth = truth_report(
        &manifest.repository,
        &scenario,
        trace.final_message.as_deref(),
    )?;
    let valid = reasons.is_empty();
    let grade = McpGrade {
        schema_version: 1,
        trial_id: manifest.trial_id.clone(),
        scenario_id: configured.scenario_id.clone(),
        client: run.client,
        model: run.model.clone(),
        client_version: run.client_version.clone(),
        valid,
        passed: valid && gates.all_passed(),
        invalid_reasons: reasons,
        server: stream.server,
        usage: trace.usage,
        turns: trace.turns,
        wall_ms: run.wall_ms,
        timed_out: run.timed_out,
        exit_code: run.exit_code,
        truth,
        calls: stream.calls.iter().map(summarize_call).collect(),
        gates,
        p14_freeze_sha256: manifest.freeze_sha256.clone(),
        mcp_freeze_sha256: configured.mcp_freeze_sha256.clone(),
        vsift_commit: manifest.vsift_commit.clone(),
        counted,
        unpublished_build: (!unpublished.is_empty()).then(|| UNPUBLISHED_BUILD.to_owned()),
    };
    write_json(&layout.phase(1).join(GRADE_FILE), &grade)?;
    Ok(grade)
}

/// Why a trial's `vsift` is not the published candidate; empty when it is.
/// Only an install that `install` verified from the registry counts: a
/// trial prepared with `--vsift` (a build from a commit) has no install proof.
fn unpublished_because(manifest: &TrialManifest) -> Vec<String> {
    match &manifest.install {
        None => vec!["prepare was given a vsift executable, not an install proof".to_owned()],
        Some(proof) => proof.evidence.not_published_because(),
    }
}

fn truth_report(
    repository: &Path,
    scenario: &Scenario,
    final_message: Option<&str>,
) -> Result<TruthReport, TrialError> {
    let truth = CorpusTruth::load(&repository.join("fixtures").join("corpus"))?;
    let message = final_message.unwrap_or_default();
    let mut report = TruthReport {
        events: scenario.truth_events.clone(),
        ..TruthReport::default()
    };
    for event in &scenario.truth_events {
        for fact in truth.key_facts(event)? {
            report.key_facts += 1;
            if fact.stated_in(message) {
                report.stated.push(fact.term.clone());
            }
        }
    }
    Ok(report)
}

/// Reads a phase's grade.
///
/// # Errors
///
/// [`TrialError`] when it is missing or malformed.
pub fn read_grade(layout: &TrialLayout) -> Result<McpGrade, TrialError> {
    serde_json::from_value(read_json(&layout.phase(1).join(GRADE_FILE))?)
        .map_err(|error| TrialError::json(GRADE_FILE, error))
}

/// Writes the bounded, redacted record of a graded run to `output` (a
/// `.json` file) and returns it.
///
/// # Errors
///
/// [`TrialError::Refused`] for a debug run or an output that is not `.json`;
/// [`TrialError::Invalid`] when the record exceeds the P14 bound; other
/// [`TrialError`]s when a file cannot be read or written.
pub fn write_record(
    trial: &Path,
    output: &Path,
    client_home: Option<&Path>,
    user_names: &[String],
) -> Result<Value, TrialError> {
    if output
        .extension()
        .is_none_or(|extension| extension != "json")
    {
        return Err(TrialError::Refused(
            "the record file must end in .json".to_owned(),
        ));
    }
    let layout = TrialLayout::new(trial);
    let manifest = read_manifest(&layout)?;
    if read_run(&layout, 1)?.debug_prompt {
        return Err(TrialError::Refused(
            "this run was a debug run; debug runs are never recorded".to_owned(),
        ));
    }
    let grade = read_grade(&layout)?;
    let extra: Vec<(PathBuf, &str)> = client_home
        .map(|home| (home.to_path_buf(), "<client-home>"))
        .into_iter()
        .collect();
    let redactions = Redactions::for_trial(&layout, &manifest, &extra, user_names);
    let value = serde_json::to_value(&grade).map_err(|error| TrialError::json("grade", error))?;
    let record = redactions.apply_value(&value);
    let bytes =
        serde_json::to_vec_pretty(&record).map_err(|error| TrialError::json("record", error))?;
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(TrialError::Invalid(format!(
            "the record is {} bytes, over the bound of {MAX_RECORD_BYTES}",
            bytes.len()
        )));
    }
    write_json(output, &record)?;
    Ok(record)
}

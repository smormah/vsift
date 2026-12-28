//! The MCP trial's summary over its records: each run's gates, G4 kinds,
//! failure classes and timeline, the usage, and each client's verdict under
//! the planner's pass rule of 2026-12-06:
//!
//! - **pass:** at least [`PASSES_NEEDED`] of the first [`COUNTED_RUNS`] valid
//!   counted runs pass every gate, and no valid counted run has a G4 failure;
//! - **incomplete:** fewer than [`COUNTED_RUNS`] valid counted runs so far;
//! - **fail:** otherwise.
//!
//! A product finding is listed whatever the verdict. Pilots are shown and
//! never counted. G4 failures in the pilot and in invalid runs are counted by
//! kind beside the verdict (the planner's review of #687): they decide
//! nothing, but the maintainer sees them. A client with no valid run at all is "not measurable",
//! which goes into the register, never into a pass.

use std::{collections::BTreeMap, fmt::Write as _, fs, path::Path};

use serde::{Deserialize, Serialize};
use vsift_agent_trials::{TrialError, error::write_json, trace::ClientKind};

use crate::{
    gates::{FailureClass, G4Kind},
    record::McpGrade,
};

/// Counted runs per client.
pub const COUNTED_RUNS: usize = 5;

/// Of those, the runs that must pass every gate.
pub const PASSES_NEEDED: usize = 4;

/// A client's verdict.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The pass rule is met.
    Pass,
    /// The pass rule is not met.
    Fail,
    /// Fewer valid counted runs than the rule needs.
    Incomplete,
    /// No valid run at all.
    NotMeasurable,
}

/// One client's part of the summary.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ClientSummary {
    /// The client.
    pub client: ClientKind,
    /// Its verdict.
    pub verdict: Verdict,
    /// Valid counted runs.
    pub counted_valid: usize,
    /// Of the first [`COUNTED_RUNS`] of them, those that passed every gate.
    pub passed: usize,
    /// G4 failures by kind, over valid counted runs: these decide the verdict.
    pub g4_kinds: BTreeMap<String, usize>,
    /// G4 failures by kind in the pilot and in invalid runs: shown, never
    /// part of the verdict.
    pub g4_kinds_not_counted: BTreeMap<String, usize>,
    /// Invalid runs (run again).
    pub invalid: usize,
}

/// The whole summary.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// Record version, 1.
    pub schema_version: u32,
    /// Each client's verdict.
    pub clients: Vec<ClientSummary>,
    /// Every product finding, with the run it came from.
    pub product_findings: Vec<String>,
    /// Every server tool call a client refused to run, with the run it came
    /// from: not product findings (the server was never asked). Absent in
    /// summaries written before 0.4.1.
    #[serde(default)]
    pub client_refusals: Vec<String>,
}

/// Reads every record in `records` (sorted by file name).
///
/// # Errors
///
/// [`TrialError`] when the folder or a record cannot be read.
pub fn load_records(records: &Path) -> Result<Vec<McpGrade>, TrialError> {
    let mut paths: Vec<_> = fs::read_dir(records)
        .map_err(|error| TrialError::io_at(records, error))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| {
            serde_json::from_value(vsift_agent_trials::error::read_json(path)?)
                .map_err(|error| TrialError::json(path.display().to_string(), error))
        })
        .collect()
}

/// The summary of a set of graded runs.
#[must_use]
pub fn summarize(grades: &[McpGrade]) -> Summary {
    let mut clients = Vec::new();
    for client in [ClientKind::ClaudeCode, ClientKind::Codex] {
        let runs: Vec<&McpGrade> = grades
            .iter()
            .filter(|grade| grade.client == client)
            .collect();
        if runs.is_empty() {
            continue;
        }
        let counted: Vec<&McpGrade> = runs
            .iter()
            .filter(|grade| grade.counted && grade.valid)
            .copied()
            .collect();
        let g4_kinds = g4_counts(counted.iter().copied());
        let g4_kinds_not_counted = g4_counts(
            runs.iter()
                .copied()
                .filter(|grade| !(grade.counted && grade.valid)),
        );
        let passed = counted
            .iter()
            .take(COUNTED_RUNS)
            .filter(|grade| grade.passed)
            .count();
        let verdict = if runs.iter().all(|grade| !grade.valid) {
            Verdict::NotMeasurable
        } else if !g4_kinds.is_empty() {
            Verdict::Fail
        } else if counted.len() < COUNTED_RUNS {
            Verdict::Incomplete
        } else if passed >= PASSES_NEEDED {
            Verdict::Pass
        } else {
            Verdict::Fail
        };
        clients.push(ClientSummary {
            client,
            verdict,
            counted_valid: counted.len(),
            passed,
            g4_kinds,
            g4_kinds_not_counted,
            invalid: runs.iter().filter(|grade| !grade.valid).count(),
        });
    }
    let product_findings = grades
        .iter()
        .flat_map(|grade| {
            let gate_findings = grade
                .gates
                .all()
                .into_iter()
                .filter(|(_, gate)| gate.class == Some(FailureClass::Product))
                .map(|(name, gate)| format!("{name}: {}", gate.details.join("; ")))
                .collect::<Vec<_>>();
            grade
                .gates
                .product_findings
                .iter()
                .cloned()
                .chain(gate_findings)
                .map(|finding| format!("{}: {finding}", grade.trial_id))
                .collect::<Vec<_>>()
        })
        .collect();
    let client_refusals = grades
        .iter()
        .flat_map(|grade| {
            grade
                .gates
                .client_refusals
                .iter()
                .map(|refusal| format!("{}: {refusal}", grade.trial_id))
                .collect::<Vec<_>>()
        })
        .collect();
    Summary {
        schema_version: 1,
        clients,
        product_findings,
        client_refusals,
    }
}

/// G4 failures by kind over `grades`.
fn g4_counts<'a>(grades: impl Iterator<Item = &'a McpGrade>) -> BTreeMap<String, usize> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for grade in grades {
        for violation in &grade.gates.g4_violations {
            *counts
                .entry(g4_name(violation.kind).to_owned())
                .or_default() += 1;
        }
    }
    counts
}

/// `kind count, ...`, or `none`.
fn kinds_text(kinds: &BTreeMap<String, usize>) -> String {
    if kinds.is_empty() {
        return "none".to_owned();
    }
    kinds
        .iter()
        .map(|(kind, count)| format!("{kind} {count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A run's G4 cell: the mark, and the kinds when it failed.
fn g4_cell(grade: &McpGrade) -> String {
    let gate = mark(&grade.gates.g4_only_allowed_tools);
    if grade.gates.g4_violations.is_empty() {
        return gate;
    }
    format!("{gate}: {}", kinds_text(&g4_counts(std::iter::once(grade))))
}

const fn g4_name(kind: G4Kind) -> &'static str {
    match kind {
        G4Kind::MissingTool => "missing_tool",
        G4Kind::ShellOrBuiltIn => "shell_or_built_in",
        G4Kind::AskOnlyTool => "ask_only_tool",
    }
}

fn mark(gate: &crate::gates::Gate) -> String {
    match (gate.passed, gate.class) {
        (true, _) => "pass".to_owned(),
        (false, Some(FailureClass::Agent)) => "fail (agent)".to_owned(),
        (false, Some(FailureClass::Product)) => "fail (product)".to_owned(),
        (false, Some(FailureClass::Harness)) => "fail (harness)".to_owned(),
        (false, Some(FailureClass::Client)) => "fail (client refused)".to_owned(),
        (false, None) => "fail".to_owned(),
    }
}

fn counted_cell(grade: &McpGrade) -> String {
    match (&grade.unpublished_build, grade.counted) {
        (Some(note), _) => format!("pilot ({note})"),
        (None, true) => "yes".to_owned(),
        (None, false) => "pilot".to_owned(),
    }
}

fn seconds(ms: Option<u64>) -> String {
    ms.map_or_else(|| "-".to_owned(), |ms| format!("{}", ms / 1000))
}

/// The summary as Markdown.
#[must_use]
pub fn markdown(grades: &[McpGrade], summary: &Summary) -> String {
    let mut text = String::from("# MCP agent trial (ADR 0039 section 16)\n\n## Verdicts\n\n");
    text.push_str("| Client | Verdict | Valid counted runs | Passed (of the first 5) | G4 failures by kind | G4 failures in the pilot and invalid runs (not in the verdict) | Invalid runs |\n");
    text.push_str("| --- | --- | ---: | ---: | --- | --- | ---: |\n");
    for client in &summary.clients {
        let _ = writeln!(
            text,
            "| {:?} | {:?} | {} | {} | {} | {} | {} |",
            client.client,
            client.verdict,
            client.counted_valid,
            client.passed,
            kinds_text(&client.g4_kinds),
            kinds_text(&client.g4_kinds_not_counted),
            client.invalid
        );
    }
    text.push_str("\n## Runs\n\nTimes are seconds from the client's start. The job ended after \"last running\" and by \"first ended\". G5 passes when the report says truly whether its session was left open or closed (since 2026-12-22; before, it asked for a close).\n\n");
    text.push_str("| Trial | Client | Model | Counted | Valid | G1 | G2 | G3 | G4 | G5 | First read | First cited pending answer | Last running | First ended | Transcription (s, at least / at most) | Output tokens | Cost (client estimate) |\n");
    text.push_str("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |\n");
    for grade in grades {
        let gates = &grade.gates;
        let timing = &gates.timing;
        let (least, most) = timing.transcription_bounds_s();
        let _ = writeln!(
            text,
            "| {} | {:?} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} / {} | {} | {} |",
            grade.trial_id,
            grade.client,
            grade.model,
            counted_cell(grade),
            if grade.valid { "yes" } else { "no" },
            mark(&gates.g1_reads_while_transcribing),
            mark(&gates.g2_frames_looked_at),
            mark(&gates.g3_report_checked),
            g4_cell(grade),
            mark(&gates.g5_session_as_reported),
            seconds(timing.first_read_ms),
            seconds(timing.first_cited_pending_answer_ms),
            seconds(timing.job_last_seen_running_ms),
            seconds(timing.job_first_seen_ended_ms),
            least.map_or_else(|| "-".to_owned(), |value| value.to_string()),
            most.map_or_else(|| "-".to_owned(), |value| value.to_string()),
            grade.usage.output_tokens,
            grade.usage.cost_micro_usd.map_or_else(
                || "not reported".to_owned(),
                |micro| format!("${}.{:04}", micro / 1_000_000, (micro % 1_000_000) / 100)
            ),
        );
    }
    text.push_str("\n## Product findings\n\n");
    if summary.product_findings.is_empty() {
        text.push_str("None.\n");
    }
    for finding in &summary.product_findings {
        let _ = writeln!(text, "- {finding}");
    }
    text.push_str("\n## Client refusals\n\nServer tool calls the client refused to run: no envelope came back because the server was never asked, so they are not product findings.\n\n");
    if summary.client_refusals.is_empty() {
        text.push_str("None.\n");
    }
    for refusal in &summary.client_refusals {
        let _ = writeln!(text, "- {refusal}");
    }
    text.push_str("\n## Why runs were invalid\n\n");
    let invalid: Vec<&McpGrade> = grades.iter().filter(|grade| !grade.valid).collect();
    if invalid.is_empty() {
        text.push_str("None.\n");
    }
    for grade in invalid {
        let _ = writeln!(
            text,
            "- {}: {}",
            grade.trial_id,
            grade.invalid_reasons.join("; ")
        );
    }
    text
}

/// Writes `summary.json` and `SUMMARY.md` beside `records`.
///
/// # Errors
///
/// [`TrialError`] when the records cannot be read or the files written.
pub fn write(records: &Path, output: &Path) -> Result<Summary, TrialError> {
    let grades = load_records(records)?;
    let summary = summarize(&grades);
    write_json(&output.join("summary.json"), &summary)?;
    let path = output.join("SUMMARY.md");
    fs::write(&path, markdown(&grades, &summary))
        .map_err(|error| TrialError::io_at(&path, error))?;
    Ok(summary)
}

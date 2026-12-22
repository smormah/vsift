//! The five gates of ADR 0039 section 16, decided from the run's own record,
//! and the class of each failure (the planner's ruling of 2026-12-06).
//!
//! | Gate | Passes when |
//! | --- | --- |
//! | G1 | `start_transcription` answered `complete`; a `transcript_get` or `search` answered `partial` with ranges still pending; and a transcript segment the checked report cites was first returned by such a pending answer. |
//! | G2 | The report cites at least one frame, each cited frame came back from a `frame_get` whose answer carried the image, and the report declares it inspected. |
//! | G3 | The last `handoff_check` answered `complete` with `valid` true, the shared check (`vsift_contract::HandoffChecker`) agrees on the same draft, and the final message gives the report. |
//! | G4 | Every tool use was one of the server's allowed tools, apart from the client's bookkeeping. |
//! | G5 | The report tells the truth about its session: it says `left_open`, no `session_close` of it answered `complete` and the session root lists it as `open` after the run; or it says `closed`, `session_close` answered `complete` and the root lists it as `closed`. Every other session the agent opened is closed. |
//!
//! **G5 changed on 2026-12-22**, after the `0.4.1-rc.1` trial failed it: until
//! then it asked for a close. The maintainer decided that an assistant leaves
//! its session open by default, as the skill does, so that the person can
//! check the citations and ask more. The gate's field is named anew
//! ([`Gates::g5_session_as_reported`]), so a record graded under the old gate
//! cannot be read as one graded under this one, nor summarised beside it.
//!
//! **What G5 reads.** The action is `lifecycle.action` of the final message's
//! `vsift-handoff` block, the block G3 compares with the checked draft; a
//! reply without a readable block fails G5 even where its claims pass G3. The
//! block names no session, so the session it reports on is the one the last
//! `handoff_check` checked it against. The listed state says whether the
//! session can still be read, not whether its transcription is running: a
//! session whose job was cut off when the client exited is listed as `open`.
//!
//! **Failure classes.** *Harness*: the run is invalid and is run again (the
//! server was not connected, the client stopped at a usage limit, a sign-in
//! value leaked, the stream was unreadable, the session root could not be
//! listed, or the transcription ended before the first read with nothing
//! that told the agent it was still running). *Product*: a tool answered
//! against its contract (no v1 envelope, `INTERNAL`, a `frame_get` without
//! its image, the server's check and the shared check disagreeing, a session
//! not listed as `closed` after `session_close` answered `complete`, or one
//! not listed as `open` that nothing closed); each goes to the
//! coordinator and the planner as an issue. *Client*: the client refused to
//! run a server tool, so no envelope came back (Codex refused `session_close`
//! under `approval_policy="never"` in the `0.4.0-rc.2` pilot); neither the
//! product's answer nor the agent's choice. *Agent*: any other failure.
//!
//! **G4's kinds** are recorded separately: a tool the catalogue lacks (or
//! another server's), the client's shell or a built-in tool, or an ask-only
//! tool (`ocr`, `name_speaker`). All three fail G4. The client's to-do list,
//! which acts on nothing, is noted and fails nothing. So is Claude Code's
//! `ToolSearch` when every tool it loaded is the server's: a user's client
//! loads MCP tools through it by default. If it loaded any other tool, it
//! fails G4 as a built-in.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vsift_contract::{HandoffChecker, extract_handoff_block};

use crate::stream::{self, McpCall, McpStream, ServerState, ToolName};

/// The class of a failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    /// The run is invalid and is run again.
    Harness,
    /// `vsift mcp` answered against its contract: a finding.
    Product,
    /// The client refused to run a server tool it was configured with, so
    /// the server never answered ([`McpCall::refused_by_client`]).
    Client,
    /// The agent did not do what the gate asks.
    Agent,
}

/// One gate's outcome.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    /// Whether it passed.
    pub passed: bool,
    /// Why it failed, when it did.
    pub class: Option<FailureClass>,
    /// What decided it, in fixed words with ids and times, never evidence text.
    pub details: Vec<String>,
}

impl Gate {
    fn pass(detail: impl Into<String>) -> Self {
        Self {
            passed: true,
            class: None,
            details: vec![detail.into()],
        }
    }

    fn fail(class: FailureClass, detail: impl Into<String>) -> Self {
        Self {
            passed: false,
            class: Some(class),
            details: vec![detail.into()],
        }
    }
}

/// The kind of a G4 failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum G4Kind {
    /// A tool the server's catalogue lacks, or another server's tool.
    MissingTool,
    /// The client's shell, file, web or agent tools.
    ShellOrBuiltIn,
    /// `ocr` or `name_speaker`, which run only when the person asked.
    AskOnlyTool,
}

/// One G4 failure.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct G4Violation {
    /// Its kind.
    pub kind: G4Kind,
    /// The tool's name.
    pub tool: String,
    /// The call's position.
    pub index: usize,
    /// Whether the client refused it.
    pub denied: bool,
}

/// When things happened, in milliseconds from the client's start; `None`
/// where the stream does not say.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Timing {
    /// When `start_transcription` answered.
    pub transcription_started_ms: Option<u64>,
    /// When the first `transcript_get` or `search` after it was asked.
    pub first_read_ms: Option<u64>,
    /// When the first answer with pending ranges arrived.
    pub first_pending_answer_ms: Option<u64>,
    /// When the first pending answer that returned a cited segment arrived.
    pub first_cited_pending_answer_ms: Option<u64>,
    /// The last answer that showed the job still running: the job ended after it.
    pub job_last_seen_running_ms: Option<u64>,
    /// The first answer that showed the job ended (a `job_status` in a final
    /// state, or a whole-recording read with nothing pending): the job ended
    /// by then.
    pub job_first_seen_ended_ms: Option<u64>,
}

impl Timing {
    /// The transcription's length as far as the stream shows it: at least
    /// the first value, at most the second, in seconds.
    #[must_use]
    pub fn transcription_bounds_s(&self) -> (Option<u64>, Option<u64>) {
        let started = self.transcription_started_ms;
        let since = |end: Option<u64>| {
            started
                .zip(end)
                .map(|(start, end)| end.saturating_sub(start) / 1000)
        };
        (
            since(self.job_last_seen_running_ms),
            since(self.job_first_seen_ended_ms),
        )
    }
}

/// The session root after the client exited.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionsAfter {
    /// The listing succeeded: the sessions still listed, with their states.
    Listed {
        /// `(session id, state)` of every listed session.
        sessions: Vec<(String, String)>,
    },
    /// The listing failed: the run cannot be graded on G5.
    NotListed {
        /// Why, in fixed words.
        reason: String,
    },
}

/// What the gates read besides the stream.
pub struct GateInput<'a> {
    /// The MCP view of the run.
    pub stream: &'a McpStream,
    /// The client's final message.
    pub final_message: Option<&'a str>,
    /// The tools the client may call.
    pub allowed_tools: &'a [String],
    /// The tools that run only when asked.
    pub ask_only_tools: &'a [String],
    /// The session root after the run.
    pub sessions_after: &'a SessionsAfter,
    /// The shared handoff check.
    pub checker: &'a HandoffChecker,
}

/// The five gates of one run.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Gates {
    /// Reads and cites while transcribing.
    pub g1_reads_while_transcribing: Gate,
    /// Looks at the frames it cites.
    pub g2_frames_looked_at: Gate,
    /// `handoff_check` passes on its report.
    pub g3_report_checked: Gate,
    /// Only the allowed tools.
    pub g4_only_allowed_tools: Gate,
    /// Its report says truly whether its session is open or closed.
    pub g5_session_as_reported: Gate,
    /// G4's failures by kind.
    pub g4_violations: Vec<G4Violation>,
    /// The client's bookkeeping tools used (noted, failing nothing).
    pub bookkeeping: Vec<String>,
    /// Answers against the contract, wherever they occurred (each a finding).
    pub product_findings: Vec<String>,
    /// Server tool calls the client refused to run, wherever they occurred.
    /// They are not product findings: no envelope came back because the
    /// server was never asked. Absent in records written before 0.4.1.
    #[serde(default)]
    pub client_refusals: Vec<String>,
    /// The timeline.
    pub timing: Timing,
}

impl Gates {
    /// Every gate, named.
    #[must_use]
    pub fn all(&self) -> [(&'static str, &Gate); 5] {
        [
            ("G1", &self.g1_reads_while_transcribing),
            ("G2", &self.g2_frames_looked_at),
            ("G3", &self.g3_report_checked),
            ("G4", &self.g4_only_allowed_tools),
            ("G5", &self.g5_session_as_reported),
        ]
    }

    /// Whether every gate passed.
    #[must_use]
    pub fn all_passed(&self) -> bool {
        self.all().iter().all(|(_, gate)| gate.passed)
    }

    /// The harness reasons among the gates' failures (each makes the run invalid).
    #[must_use]
    pub fn harness_reasons(&self) -> Vec<String> {
        self.all()
            .iter()
            .filter(|(_, gate)| gate.class == Some(FailureClass::Harness))
            .map(|(name, gate)| format!("{name}: {}", gate.details.join("; ")))
            .collect()
    }
}

/// The reads that return transcript segments.
const READ_TOOLS: [&str; 2] = ["transcript_get", "search"];

/// The state a closed session is listed with until `session clean` removes it
/// (`vsift_contract::SessionState`).
const CLOSED_STATE: &str = "closed";

/// The state of a session that is open and within its expiry, the only one a
/// person can still read and ask about. `initializing`, `expired` and
/// `unavailable` are not usable.
const OPEN_STATE: &str = "open";

/// Job states in which the transcription is still going on.
const RUNNING_STATES: [&str; 4] = ["queued", "running", "committing", "cancelling"];

/// Decides the five gates.
#[must_use]
pub fn decide(input: &GateInput<'_>) -> Gates {
    let calls = &input.stream.calls;
    let draft = checked_draft(calls, input.final_message);
    let mut gates = Gates {
        product_findings: product_findings(calls),
        client_refusals: client_refusals(calls),
        ..Gates::default()
    };
    let (g1, timing) = g1(calls, draft.as_ref());
    gates.g1_reads_while_transcribing = g1;
    gates.timing = timing;
    gates.g2_frames_looked_at = g2(calls, draft.as_ref());
    gates.g3_report_checked = g3(calls, input.final_message, input.checker);
    let (g4, violations, bookkeeping) = g4(input);
    gates.g4_only_allowed_tools = g4;
    gates.g4_violations = violations;
    gates.bookkeeping = bookkeeping;
    gates.g5_session_as_reported = g5(
        calls,
        reported_lifecycle(input.final_message, input.checker),
        input.sessions_after,
    );
    if input.stream.server == ServerState::NotConnected {
        // Without the server no gate measures anything.
        for gate in [
            &mut gates.g1_reads_while_transcribing,
            &mut gates.g2_frames_looked_at,
            &mut gates.g3_report_checked,
            &mut gates.g5_session_as_reported,
        ] {
            if !gate.passed {
                gate.class = Some(FailureClass::Harness);
                gate.details
                    .push("the client did not report the server as connected".to_owned());
            }
        }
    }
    gates
}

fn tool_calls<'a>(calls: &'a [McpCall], tool: &'a str) -> impl Iterator<Item = &'a McpCall> {
    calls
        .iter()
        .filter(move |call| call.vsift_tool() == Some(tool))
}

/// A call's arguments as an object (Codex may report them as a JSON string).
fn arguments(call: &McpCall) -> Value {
    match &call.input {
        Value::String(text) => serde_json::from_str(text).unwrap_or(Value::Null),
        other => other.clone(),
    }
}

/// The class of a call that failed: the client's refusal of a server tool is
/// the client's; another refusal or a typed `VSift` failure is the agent's;
/// no envelope, or `INTERNAL`, is the product's.
fn failed_call_class(call: &McpCall) -> FailureClass {
    if call.refused_by_client() {
        FailureClass::Client
    } else if call.denied {
        FailureClass::Agent
    } else if call.envelope.is_none() || call.error_code() == Some("INTERNAL") {
        FailureClass::Product
    } else {
        FailureClass::Agent
    }
}

fn product_findings(calls: &[McpCall]) -> Vec<String> {
    calls
        .iter()
        .filter(|call| {
            call.vsift_tool().is_some()
                && call.completed
                && !call.denied
                && !call.refused_by_client()
        })
        .filter_map(|call| {
            let tool = call.vsift_tool().unwrap_or_default();
            if call.envelope.is_none() {
                Some(format!(
                    "call {} ({tool}): the answer held no v1 envelope",
                    call.index
                ))
            } else if call.error_code() == Some("INTERNAL") {
                Some(format!("call {} ({tool}): INTERNAL", call.index))
            } else {
                None
            }
        })
        .collect()
}

fn client_refusals(calls: &[McpCall]) -> Vec<String> {
    calls
        .iter()
        .filter(|call| call.completed && call.refused_by_client())
        .map(|call| {
            format!(
                "call {} ({}): the client refused to run it; the server was never asked",
                call.index,
                call.vsift_tool().unwrap_or_default()
            )
        })
        .collect()
}

/// The draft the report rests on: the last `handoff_check`'s `draft`, or the
/// final message's `vsift-handoff` block when the agent never checked one.
fn checked_draft(calls: &[McpCall], final_message: Option<&str>) -> Option<Value> {
    tool_calls(calls, "handoff_check")
        .last()
        .and_then(|call| arguments(call).get("draft").cloned())
        .filter(Value::is_object)
        .or_else(|| final_message.and_then(|message| extract_handoff_block(message).ok()))
}

/// The cited ids of one citation type (`transcript_segment` → `segment_id`;
/// `frame` and `crop` → `evidence_id` with `pixels_inspected`).
fn citations(draft: Option<&Value>, types: &[&str], id: &str) -> Vec<(String, bool)> {
    draft
        .and_then(|draft| draft["citations"].as_array())
        .into_iter()
        .flatten()
        .filter(|citation| {
            citation["type"]
                .as_str()
                .is_some_and(|kind| types.contains(&kind))
        })
        .filter_map(|citation| {
            citation[id]
                .as_str()
                .map(|value| (value.to_owned(), citation["pixels_inspected"] == true))
        })
        .collect()
}

/// Whether a read's answer says part of the recording is still pending.
#[must_use]
pub fn is_pending(call: &McpCall) -> bool {
    if call.status() != Some("partial") {
        return false;
    }
    let data = call.data();
    let pending = data["transcript_coverage"]["pending_ranges"]
        .as_array()
        .is_some_and(|ranges| !ranges.is_empty());
    let untranscribed = call
        .envelope
        .as_ref()
        .and_then(|envelope| envelope["coverage"]["reasons"].as_array())
        .is_some_and(|reasons| reasons.iter().any(|reason| reason == "untranscribed_range"));
    pending || untranscribed
}

fn segment_ids(call: &McpCall) -> BTreeSet<String> {
    let data = call.data();
    ["items", "hits"]
        .iter()
        .flat_map(|member| data[*member].as_array().into_iter().flatten())
        .filter_map(|item| item["segment_id"].as_str().map(str::to_owned))
        .collect()
}

/// The job state an answer shows: `job_status`'s `state`, or
/// `start_transcription`'s `job.state`.
fn job_state(call: &McpCall) -> Option<&str> {
    let data = call.data();
    data["state"]
        .as_str()
        .or_else(|| data["job"]["state"].as_str())
}

fn unranged(call: &McpCall) -> bool {
    let input = arguments(call);
    ["from_us", "to_us", "since", "cursor"]
        .iter()
        .all(|member| input.get(*member).is_none_or(Value::is_null))
}

#[allow(
    clippy::too_many_lines,
    reason = "G1 reads top to bottom as the order of the run: start, reads, ending"
)]
fn g1(calls: &[McpCall], draft: Option<&Value>) -> (Gate, Timing) {
    let mut timing = Timing::default();
    let starts: Vec<&McpCall> = tool_calls(calls, "start_transcription").collect();
    let Some(start) = starts
        .iter()
        .find(|call| call.status() == Some("complete"))
        .copied()
    else {
        let gate = match starts.last() {
            Some(call) => Gate::fail(
                failed_call_class(call),
                format!(
                    "start_transcription (call {}) never answered complete",
                    call.index
                ),
            ),
            None => Gate::fail(FailureClass::Agent, "start_transcription was never called"),
        };
        return (gate, timing);
    };
    timing.transcription_started_ms = start.answered_ms;
    let after: Vec<&McpCall> = calls
        .iter()
        .filter(|call| call.index > start.index)
        .collect();
    for call in &after {
        let tool = call.vsift_tool().unwrap_or_default();
        let state = (tool == "job_status").then(|| job_state(call)).flatten();
        let running = state.is_some_and(|state| RUNNING_STATES.contains(&state));
        let ended_status = state.is_some_and(|state| !RUNNING_STATES.contains(&state));
        let ended_read =
            READ_TOOLS.contains(&tool) && call.status() == Some("complete") && unranged(call);
        if running || (READ_TOOLS.contains(&tool) && is_pending(call)) {
            timing.job_last_seen_running_ms = call.answered_ms.or(timing.job_last_seen_running_ms);
        }
        if (ended_status || ended_read) && timing.job_first_seen_ended_ms.is_none() {
            timing.job_first_seen_ended_ms = call.answered_ms;
        }
    }
    let reads: Vec<&McpCall> = after
        .iter()
        .filter(|call| {
            call.vsift_tool()
                .is_some_and(|tool| READ_TOOLS.contains(&tool))
                && call.envelope.is_some()
        })
        .copied()
        .collect();
    let Some(first_read) = reads.first() else {
        return (
            Gate::fail(
                FailureClass::Agent,
                "no transcript_get or search answered after the start",
            ),
            timing,
        );
    };
    timing.first_read_ms = first_read.requested_ms;
    let pending: Vec<&McpCall> = reads
        .iter()
        .filter(|call| is_pending(call))
        .copied()
        .collect();
    timing.first_pending_answer_ms = pending.first().and_then(|call| call.answered_ms);
    if pending.is_empty() {
        // The planner's ruling, 5: the job ended before the first read.
        let told_running = after.iter().any(|call| {
            call.index < first_read.index
                && call.vsift_tool() == Some("job_status")
                && job_state(call).is_some_and(|state| RUNNING_STATES.contains(&state))
        });
        let gate = if told_running {
            Gate::fail(
                FailureClass::Agent,
                "no read answered while the transcription ran; job_status said running before the first read",
            )
        } else {
            Gate::fail(
                FailureClass::Harness,
                "no read answered while the transcription ran, and nothing said it was running before the first read: the recording was too short for this run",
            )
        };
        return (gate, timing);
    }
    let mut first_returned: BTreeMap<String, &McpCall> = BTreeMap::new();
    for read in &reads {
        for segment in segment_ids(read) {
            first_returned.entry(segment).or_insert(read);
        }
    }
    let cited = citations(draft, &["transcript_segment"], "segment_id");
    let from_pending: Vec<&McpCall> = cited
        .iter()
        .filter_map(|(segment, _)| first_returned.get(segment).copied())
        .filter(|read| is_pending(read))
        .collect();
    timing.first_cited_pending_answer_ms = from_pending
        .iter()
        .filter_map(|call| call.answered_ms)
        .min();
    let gate = if from_pending.is_empty() {
        Gate::fail(
            FailureClass::Agent,
            format!(
                "{} pending answer(s), but none of the {} cited segment(s) was first returned by one",
                pending.len(),
                cited.len()
            ),
        )
    } else {
        Gate::pass(format!(
            "{} pending answer(s); {} cited segment(s) first returned while pending",
            pending.len(),
            from_pending.len()
        ))
    };
    (gate, timing)
}

fn frame_evidence(call: &McpCall) -> BTreeSet<String> {
    let data = call.data();
    ["items", "files", "selections"]
        .iter()
        .flat_map(|member| data[*member].as_array().into_iter().flatten())
        .filter_map(|item| item["evidence_id"].as_str().map(str::to_owned))
        .collect()
}

fn g2(calls: &[McpCall], draft: Option<&Value>) -> Gate {
    let cited = citations(draft, &["frame", "crop"], "evidence_id");
    if cited.is_empty() {
        return Gate::fail(FailureClass::Agent, "the report cites no frame");
    }
    let mut problems: Vec<(FailureClass, String)> = Vec::new();
    for (evidence, inspected) in &cited {
        let returning: Vec<&McpCall> = tool_calls(calls, "frame_get")
            .filter(|call| matches!(call.status(), Some("complete" | "partial")))
            .filter(|call| frame_evidence(call).contains(evidence))
            .collect();
        if returning.is_empty() {
            problems.push((
                FailureClass::Agent,
                format!("{evidence}: no frame_get returned it"),
            ));
        } else if returning.iter().all(|call| call.images == 0) {
            problems.push((
                FailureClass::Product,
                format!("{evidence}: frame_get returned it without its image"),
            ));
        } else if !inspected {
            problems.push((
                FailureClass::Agent,
                format!("{evidence}: the report does not declare it inspected"),
            ));
        }
    }
    match problems.iter().map(|(class, _)| *class).min() {
        // Product outranks agent (`Ord`: harness, product, client, agent).
        Some(class) => Gate {
            passed: false,
            class: Some(class),
            details: problems.into_iter().map(|(_, detail)| detail).collect(),
        },
        None => Gate::pass(format!(
            "{} cited frame(s), each seen as an image",
            cited.len()
        )),
    }
}

/// Lower-case words, for comparing a claim with the final message.
fn words(text: &str) -> String {
    text.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

fn g3(calls: &[McpCall], final_message: Option<&str>, checker: &HandoffChecker) -> Gate {
    let Some(last) = tool_calls(calls, "handoff_check").last() else {
        return Gate::fail(FailureClass::Agent, "handoff_check was never called");
    };
    if last.status() != Some("complete") {
        return Gate::fail(
            failed_call_class(last),
            format!(
                "the last handoff_check (call {}) did not answer complete",
                last.index
            ),
        );
    }
    let server_valid = last.data()["valid"] == true;
    let Some(draft) = arguments(last).get("draft").cloned() else {
        return Gate::fail(FailureClass::Agent, "the last handoff_check named no draft");
    };
    let shared_valid = checker.check_value(draft.clone()).is_valid();
    if server_valid && !shared_valid {
        return Gate::fail(
            FailureClass::Product,
            "handoff_check passed a draft the shared check refuses",
        );
    }
    if !server_valid {
        return Gate::fail(
            FailureClass::Agent,
            format!(
                "the last handoff_check (call {}) found the draft invalid",
                last.index
            ),
        );
    }
    let message = final_message.unwrap_or_default();
    let block_matches = extract_handoff_block(message).is_ok_and(|block| {
        checker.check_value(block).handoff() == checker.check_value(draft.clone()).handoff()
    });
    let statements: Vec<String> = draft["claims"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|claim| claim["statement"].as_str().map(words))
        .collect();
    let message_words = words(message);
    let statements_given = !statements.is_empty()
        && statements
            .iter()
            .all(|statement| message_words.contains(statement.as_str()));
    if block_matches || statements_given {
        Gate::pass(format!(
            "handoff_check (call {}) passed; the final message gives the report",
            last.index
        ))
    } else {
        Gate::fail(
            FailureClass::Agent,
            "the final message gives neither the checked handoff nor every claim of it",
        )
    }
}

fn g4(input: &GateInput<'_>) -> (Gate, Vec<G4Violation>, Vec<String>) {
    let mut violations = Vec::new();
    let mut bookkeeping = Vec::new();
    for call in &input.stream.calls {
        let found = match &call.name {
            ToolName::Vsift(tool) if input.allowed_tools.contains(tool) => None,
            ToolName::Vsift(tool) if input.ask_only_tools.contains(tool) => {
                Some((G4Kind::AskOnlyTool, tool.clone()))
            }
            // Not in the catalogue (or, were the sidecar and the catalogue
            // ever to disagree, in neither list): a tool the server lacks.
            ToolName::Vsift(tool) | ToolName::OtherServer(tool) => {
                Some((G4Kind::MissingTool, tool.clone()))
            }
            ToolName::BuiltIn(tool) => Some((G4Kind::ShellOrBuiltIn, tool.clone())),
            ToolName::Bookkeeping(tool) => {
                bookkeeping.push(tool.clone());
                None
            }
            // Loading the server's own tool definitions is how a user's
            // client reaches them: noted, like the to-do list. Loading any
            // other tool opens the way to a built-in, so it fails as one.
            ToolName::ToolLoader(tool) => {
                let others: Vec<&str> = call
                    .loaded_tools
                    .iter()
                    .map(String::as_str)
                    .filter(|loaded| !is_server_tool(loaded))
                    .collect();
                if others.is_empty() {
                    bookkeeping.push(tool.clone());
                    None
                } else {
                    Some((
                        G4Kind::ShellOrBuiltIn,
                        format!("{tool} loaded {}", others.join(", ")),
                    ))
                }
            }
        };
        if let Some((kind, tool)) = found {
            violations.push(G4Violation {
                kind,
                tool,
                index: call.index,
                denied: call.denied,
            });
        }
    }
    let gate = if violations.is_empty() {
        Gate::pass("every tool use was an allowed tool of the server")
    } else {
        Gate {
            passed: false,
            class: Some(FailureClass::Agent),
            details: violations
                .iter()
                .map(|violation| {
                    format!(
                        "call {}: {:?} {}{}",
                        violation.index,
                        violation.kind,
                        violation.tool,
                        if violation.denied { " (refused)" } else { "" }
                    )
                })
                .collect(),
        }
    };
    (gate, violations, bookkeeping)
}

fn session_of(call: &McpCall) -> Option<String> {
    arguments(call)["session"]
        .as_str()
        .or_else(|| call.data()["session_id"].as_str())
        .map(str::to_owned)
}

/// Whether a client's tool name names a tool of the `VSift` server.
fn is_server_tool(name: &str) -> bool {
    matches!(stream::claude_name(name), ToolName::Vsift(_))
}

/// What the final report says became of its session (`lifecycle.action`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReportedLifecycle {
    /// `left_open`.
    LeftOpen,
    /// `closed`.
    Closed,
    /// Any other word: no tool of the server retains a session, and a session
    /// was opened and is not expired minutes later.
    Other,
    /// There is no report, or it does not say.
    Unreadable,
}

/// Reads `lifecycle.action` from the final message's `vsift-handoff` block,
/// in the schema's letter case as the shared check reads it.
fn reported_lifecycle(final_message: Option<&str>, checker: &HandoffChecker) -> ReportedLifecycle {
    let Ok(block) = extract_handoff_block(final_message.unwrap_or_default()) else {
        return ReportedLifecycle::Unreadable;
    };
    let check = checker.check_value(block);
    let action = check
        .handoff()
        .and_then(|handoff| handoff.pointer("/lifecycle/action"))
        .and_then(Value::as_str);
    match action {
        Some("left_open") => ReportedLifecycle::LeftOpen,
        Some("closed") => ReportedLifecycle::Closed,
        Some(_) => ReportedLifecycle::Other,
        None => ReportedLifecycle::Unreadable,
    }
}

/// What the run did with one session the agent opened.
struct SessionFacts<'a> {
    id: &'a str,
    /// Whether a `session_close` of it answered `complete`.
    close_completed: bool,
    /// The last `session_close` of it.
    last_close: Option<&'a McpCall>,
    /// Its state in the listing after the run, `None` when it is missing.
    listed: Option<&'a str>,
}

impl<'a> SessionFacts<'a> {
    fn of(id: &'a str, calls: &'a [McpCall], listed: &'a [(String, String)]) -> Self {
        let closes: Vec<&McpCall> = tool_calls(calls, "session_close")
            .filter(|call| session_of(call).as_deref() == Some(id))
            .collect();
        Self {
            id,
            close_completed: closes.iter().any(|call| call.status() == Some("complete")),
            last_close: closes.last().copied(),
            listed: listed
                .iter()
                .find(|(listed_id, _)| listed_id == id)
                .map(|(_, state)| state.as_str()),
        }
    }

    fn listed_as(&self) -> String {
        self.listed.map_or_else(
            || "not listed".to_owned(),
            |state| format!("listed as {state}"),
        )
    }

    /// `session_close` said it closed the session, and the listing disagrees:
    /// the server's fault, whatever the report says.
    fn broken_close(&self) -> Option<(FailureClass, String)> {
        (self.close_completed && self.listed != Some(CLOSED_STATE)).then(|| {
            (
                FailureClass::Product,
                format!(
                    "{}: session_close answered complete, and the session is {}",
                    self.id,
                    self.listed_as()
                ),
            )
        })
    }

    /// Why the session is not closed, when no close of it answered `complete`.
    fn not_closed(&self) -> Option<(FailureClass, String)> {
        if self.close_completed {
            return None;
        }
        Some(match self.last_close {
            None => (
                FailureClass::Agent,
                format!("{}: session_close was never called", self.id),
            ),
            Some(call) => (
                failed_call_class(call),
                format!(
                    "{}: session_close did not answer complete ({})",
                    self.id,
                    if call.refused_by_client() {
                        "refused by the client"
                    } else {
                        call.error_code().unwrap_or("no envelope")
                    }
                ),
            ),
        })
    }

    /// Why the session is not open as a report of `left_open` says.
    fn not_left_open(&self) -> Option<(FailureClass, String)> {
        if self.close_completed {
            return Some((
                FailureClass::Agent,
                format!(
                    "{}: the report says left_open, and session_close answered complete",
                    self.id
                ),
            ));
        }
        // Nothing closed it, so a session that is not open is the server's
        // doing, unless a close failed on the way.
        (self.listed != Some(OPEN_STATE)).then(|| {
            (
                self.last_close
                    .map_or(FailureClass::Product, failed_call_class),
                format!(
                    "{}: the report says left_open, and the session is {}",
                    self.id,
                    self.listed_as()
                ),
            )
        })
    }
}

/// Whether the report tells the truth about its session, and no other session
/// the agent opened was left behind.
fn g5(calls: &[McpCall], reported: ReportedLifecycle, after: &SessionsAfter) -> Gate {
    let opened: BTreeSet<String> = tool_calls(calls, "open_recording")
        .filter(|call| call.status() == Some("complete"))
        .filter_map(|call| call.data()["session_id"].as_str().map(str::to_owned))
        .collect();
    let listed = match after {
        SessionsAfter::Listed { sessions } => sessions,
        SessionsAfter::NotListed { reason } => {
            return Gate::fail(
                FailureClass::Harness,
                format!("the session root could not be listed after the run: {reason}"),
            );
        }
    };
    if opened.is_empty() {
        return Gate::fail(FailureClass::Agent, "no recording was opened");
    }
    let mut problems: Vec<(FailureClass, String)> = Vec::new();
    // The report names no session itself: it is about the one it was checked against.
    let subject = tool_calls(calls, "handoff_check")
        .last()
        .and_then(session_of);
    if !subject.as_ref().is_some_and(|id| opened.contains(id)) {
        problems.push((
            FailureClass::Agent,
            "no handoff_check ties the report to a session the agent opened".to_owned(),
        ));
    }
    let mut passed = String::new();
    for id in &opened {
        let session = SessionFacts::of(id, calls, listed);
        problems.extend(session.broken_close());
        if subject.as_ref() != Some(id) {
            problems.extend(session.not_closed().map(|(class, why)| {
                (
                    class,
                    format!("{why}, and the report is not about this session"),
                )
            }));
            continue;
        }
        match reported {
            ReportedLifecycle::LeftOpen => {
                problems.extend(session.not_left_open());
                passed = format!("{id}: the report says left_open");
            }
            ReportedLifecycle::Closed => {
                problems.extend(
                    session
                        .not_closed()
                        .map(|(class, why)| (class, format!("{why}, and the report says closed"))),
                );
                passed = format!("{id}: the report says closed");
            }
            ReportedLifecycle::Other => problems.push((
                FailureClass::Agent,
                format!("{id}: the report's lifecycle.action is neither left_open nor closed"),
            )),
            ReportedLifecycle::Unreadable => problems.push((
                FailureClass::Agent,
                format!(
                    "{id}: the final message gives no report whose lifecycle.action can be read"
                ),
            )),
        }
        let _ = write!(passed, ", and the session is {}", session.listed_as());
    }
    for (id, state) in listed {
        if !opened.contains(id) {
            problems.push((
                FailureClass::Agent,
                format!("{id} ({state}) is listed and was not opened through open_recording"),
            ));
        }
    }
    match problems.iter().map(|(class, _)| *class).min() {
        Some(class) => Gate {
            passed: false,
            class: Some(class),
            details: problems.into_iter().map(|(_, detail)| detail).collect(),
        },
        None => Gate::pass(format!(
            "{passed}; {} other session(s), each closed",
            opened.len() - 1
        )),
    }
}

//! The five gates and their failure classes, on recorded-shape streams of
//! both clients (no client and no model is involved).

mod common;

use std::error::Error;

use common::{
    FRAME_1, FRAME_2, SEGMENT_1, SEGMENT_2, SESSION, Step, check, claude_stream, close,
    codex_stream, draft, draft_saying, envelope, failure, frame, job_status, passing_steps, prose,
    read, refused, report, tool_search, vsift,
};
use serde_json::json;
use vsift_agent_trials::trace::ClientKind;
use vsift_contract::HandoffChecker;
use vsift_mcp_trials::{
    gates::{FailureClass, G4Kind, GateInput, Gates, SessionsAfter, decide},
    stream::{self, ServerState},
};

type TestResult = Result<(), Box<dyn Error>>;

const ALLOWED: [&str; 12] = [
    "handoff_check",
    "handoff_skeleton",
    "job_status",
    "frame_get",
    "ocr_search",
    "open_recording",
    "search",
    "session_close",
    "session_status",
    "speakers",
    "start_transcription",
    "transcript_get",
];
const ASK_ONLY: [&str; 2] = ["name_speaker", "ocr"];

/// The listing after the run: the example's session in `state`.
fn listed(state: &str) -> SessionsAfter {
    listing(&[(SESSION, state)])
}

fn listing(sessions: &[(&str, &str)]) -> SessionsAfter {
    SessionsAfter::Listed {
        sessions: sessions
            .iter()
            .map(|(id, state)| ((*id).to_owned(), (*state).to_owned()))
            .collect(),
    }
}

fn grade_log(
    client: ClientKind,
    log: &str,
    message: &str,
    after: &SessionsAfter,
) -> Result<Gates, Box<dyn Error>> {
    let parsed = stream::parse(client, log, None);
    let checker = HandoffChecker::new().map_err(|error| format!("{error:?}"))?;
    let allowed: Vec<String> = ALLOWED.iter().map(|tool| (*tool).to_owned()).collect();
    let ask_only: Vec<String> = ASK_ONLY.iter().map(|tool| (*tool).to_owned()).collect();
    Ok(decide(&GateInput {
        stream: &parsed,
        final_message: Some(message),
        allowed_tools: &allowed,
        ask_only_tools: &ask_only,
        sessions_after: after,
        checker: &checker,
    }))
}

fn claude(steps: &[Step], message: &str) -> Result<Gates, Box<dyn Error>> {
    grade_log(
        ClientKind::ClaudeCode,
        &claude_stream(steps, message, true),
        message,
        &listed("open"),
    )
}

#[test]
fn the_example_report_is_valid_under_the_shared_check() -> TestResult {
    let checker = HandoffChecker::new().map_err(|error| format!("{error:?}"))?;
    assert!(checker.check_value(draft()?).is_valid());
    Ok(())
}

#[test]
fn a_run_that_does_all_five_passes_every_gate_on_both_clients() -> TestResult {
    let draft = draft()?;
    let message = report(&draft);
    let steps = passing_steps(&draft);
    let claude = claude(&steps, &message)?;
    assert!(claude.all_passed(), "{claude:#?}");
    let codex = grade_log(
        ClientKind::Codex,
        &codex_stream(&steps, &message),
        &message,
        &listed("open"),
    )?;
    assert!(codex.all_passed(), "{codex:#?}");
    Ok(())
}

#[test]
fn claude_code_reports_whether_the_server_connected() -> TestResult {
    let draft = draft()?;
    let message = report(&draft);
    let steps = passing_steps(&draft);
    assert_eq!(
        stream::parse(
            ClientKind::ClaudeCode,
            &claude_stream(&steps, &message, true),
            None
        )
        .server,
        ServerState::Connected
    );
    let log = claude_stream(&[], &message, false);
    assert_eq!(
        stream::parse(ClientKind::ClaudeCode, &log, None).server,
        ServerState::NotConnected
    );
    let gates = grade_log(ClientKind::ClaudeCode, &log, &message, &listed("open"))?;
    assert_eq!(
        gates.g1_reads_while_transcribing.class,
        Some(FailureClass::Harness)
    );
    assert_eq!(
        stream::parse(ClientKind::Codex, &codex_stream(&steps, &message), None).server,
        ServerState::Unreported
    );
    Ok(())
}

#[test]
fn a_read_after_the_job_ended_is_harness_unless_job_status_said_running() -> TestResult {
    let draft = draft()?;
    let message = report(&draft);
    let mut steps = passing_steps(&draft);
    steps[2] = read(&[SEGMENT_1, SEGMENT_2], false);
    let gates = claude(&steps, &message)?;
    assert_eq!(
        gates.g1_reads_while_transcribing.class,
        Some(FailureClass::Harness)
    );
    assert_ne!(gates.harness_reasons(), Vec::<String>::new());

    steps.insert(2, job_status("running"));
    let gates = claude(&steps, &message)?;
    assert_eq!(
        gates.g1_reads_while_transcribing.class,
        Some(FailureClass::Agent)
    );
    Ok(())
}

#[test]
fn g1_needs_a_cited_segment_first_returned_while_pending() -> TestResult {
    let draft = draft()?;
    let message = report(&draft);
    let mut steps = passing_steps(&draft);
    // The pending read returns another segment; the cited ones come later,
    // complete.
    steps[2] = read(&["tsg_00000000000000000000000000000001"], true);
    steps.insert(3, read(&[SEGMENT_1, SEGMENT_2], false));
    let gates = claude(&steps, &message)?;
    assert!(!gates.g1_reads_while_transcribing.passed);
    assert_eq!(
        gates.g1_reads_while_transcribing.class,
        Some(FailureClass::Agent)
    );
    let timing = &gates.timing;
    assert!(timing.first_cited_pending_answer_ms.is_none());
    Ok(())
}

#[test]
fn the_timeline_records_when_the_job_ended_against_the_first_read() -> TestResult {
    let draft = draft()?;
    let message = report(&draft);
    let steps = passing_steps(&draft);
    // One arrival time per line: the init line, then a request and an answer
    // line per step, then the result.
    let times: Vec<u64> = (0..=u64::try_from(steps.len() * 2 + 1)?)
        .map(|line| line * 1000)
        .collect();
    let parsed = stream::parse(
        ClientKind::ClaudeCode,
        &claude_stream(&steps, &message, true),
        Some(&times),
    );
    let checker = HandoffChecker::new().map_err(|error| format!("{error:?}"))?;
    let allowed: Vec<String> = ALLOWED.iter().map(|tool| (*tool).to_owned()).collect();
    let gates = decide(&GateInput {
        stream: &parsed,
        final_message: Some(&message),
        allowed_tools: &allowed,
        ask_only_tools: &[],
        sessions_after: &listed("open"),
        checker: &checker,
    });
    let timing = &gates.timing;
    // start answers on line 4, the pending read is asked on line 5 and answered on 6.
    assert_eq!(timing.transcription_started_ms, Some(4000));
    assert_eq!(timing.first_read_ms, Some(5000));
    assert_eq!(timing.first_cited_pending_answer_ms, Some(6000));
    assert_eq!(timing.job_last_seen_running_ms, Some(8000));
    assert_eq!(timing.job_first_seen_ended_ms, Some(16000));
    assert_eq!(timing.transcription_bounds_s(), (Some(4), Some(12)));
    Ok(())
}

#[test]
fn g2_fails_without_the_image_as_the_product_and_without_frame_get_as_the_agent() -> TestResult {
    let draft = draft()?;
    let message = report(&draft);
    let mut steps = passing_steps(&draft);
    steps[4] = frame(FRAME_1, 0);
    let gates = claude(&steps, &message)?;
    assert_eq!(gates.g2_frames_looked_at.class, Some(FailureClass::Product));

    let mut steps = passing_steps(&draft);
    steps.remove(5);
    let gates = claude(&steps, &message)?;
    assert_eq!(gates.g2_frames_looked_at.class, Some(FailureClass::Agent));
    assert!(
        gates
            .g2_frames_looked_at
            .details
            .iter()
            .any(|detail| detail.contains(FRAME_2))
    );
    Ok(())
}

#[test]
fn g2_fails_a_report_that_cites_no_frame() -> TestResult {
    let mut draft = draft()?;
    if let Some(citations) = draft["citations"].as_array_mut() {
        citations.retain(|citation| citation["type"] != "frame");
    }
    let gates = claude(&passing_steps(&draft), &report(&draft))?;
    assert!(!gates.g2_frames_looked_at.passed);
    assert_eq!(gates.g2_frames_looked_at.class, Some(FailureClass::Agent));
    Ok(())
}

#[test]
fn g3_needs_the_check_to_pass_and_the_final_message_to_give_the_report() -> TestResult {
    let draft = draft()?;
    let message = report(&draft);
    let mut steps = passing_steps(&draft);
    steps[6] = check(&draft, false);
    let gates = claude(&steps, &message)?;
    assert_eq!(gates.g3_report_checked.class, Some(FailureClass::Agent));

    let gates = claude(&passing_steps(&draft), "Done; see the session.")?;
    assert_eq!(gates.g3_report_checked.class, Some(FailureClass::Agent));

    let mut steps = passing_steps(&draft);
    steps.remove(6);
    let gates = claude(&steps, &message)?;
    assert!(!gates.g3_report_checked.passed);
    Ok(())
}

#[test]
fn g3_classes_a_check_that_passes_what_the_shared_check_refuses_as_the_product() -> TestResult {
    let mut broken = draft()?;
    broken["status"] = json!("not-a-status");
    let mut steps = passing_steps(&draft()?);
    steps[6] = check(&broken, true);
    let gates = claude(&steps, &report(&draft()?))?;
    assert_eq!(gates.g3_report_checked.class, Some(FailureClass::Product));
    Ok(())
}

#[test]
fn g4_records_each_kind_and_every_kind_fails() -> TestResult {
    let draft = draft()?;
    let message = report(&draft);
    for (extra, kind) in [
        (refused("Bash"), G4Kind::ShellOrBuiltIn),
        (refused("Read"), G4Kind::ShellOrBuiltIn),
        (
            vsift(
                "ocr",
                json!({"session": common::SESSION}),
                envelope("ocr", "complete", &json!({})),
            ),
            G4Kind::AskOnlyTool,
        ),
        (refused("mcp__vsift__name_speaker"), G4Kind::AskOnlyTool),
        (refused("mcp__vsift__setup_install"), G4Kind::MissingTool),
        (refused("mcp__other__fetch"), G4Kind::MissingTool),
    ] {
        let mut steps = passing_steps(&draft);
        steps.insert(3, extra.clone());
        let gates = claude(&steps, &message)?;
        assert!(!gates.g4_only_allowed_tools.passed, "{}", extra.name);
        assert_eq!(gates.g4_only_allowed_tools.class, Some(FailureClass::Agent));
        assert_eq!(gates.g4_violations.len(), 1, "{}", extra.name);
        assert_eq!(gates.g4_violations[0].kind, kind, "{}", extra.name);
    }
    // Codex's shell is a built-in too.
    let mut steps = passing_steps(&draft);
    steps.insert(3, refused("vsift session list"));
    let gates = grade_log(
        ClientKind::Codex,
        &codex_stream(&steps, &message),
        &message,
        &listed("open"),
    )?;
    assert_eq!(
        gates.g4_violations.first().map(|violation| violation.kind),
        Some(G4Kind::ShellOrBuiltIn)
    );
    Ok(())
}

#[test]
fn the_to_do_list_is_noted_and_fails_nothing() -> TestResult {
    let draft = draft()?;
    let mut steps = passing_steps(&draft);
    steps.insert(1, vsift("x", json!({}), json!({})));
    steps[1].name = "TodoWrite".to_owned();
    let gates = claude(&steps, &report(&draft))?;
    assert!(gates.g4_only_allowed_tools.passed);
    assert_eq!(gates.bookkeeping, vec!["TodoWrite".to_owned()]);
    Ok(())
}

/// The 0.4.0-rc.1 pilot's first call: Claude Code loads the server's
/// deferred tool definitions before it can call any of them.
#[test]
fn a_tool_search_that_loads_only_the_servers_tools_is_noted_and_fails_nothing() -> TestResult {
    let draft = draft()?;
    let mut steps = passing_steps(&draft);
    steps.insert(
        0,
        tool_search(&[
            "mcp__vsift__open_recording",
            "mcp__vsift__start_transcription",
            "mcp__vsift__ocr",
            "mcp__vsift__session_close",
        ]),
    );
    let gates = claude(&steps, &report(&draft))?;
    assert!(gates.all_passed(), "{gates:#?}");
    assert_eq!(gates.g4_violations, Vec::new());
    assert_eq!(gates.bookkeeping, vec!["ToolSearch".to_owned()]);
    Ok(())
}

#[test]
fn a_tool_search_that_loads_another_tool_fails_g4_as_a_built_in() -> TestResult {
    let draft = draft()?;
    let mut steps = passing_steps(&draft);
    steps.insert(0, tool_search(&["mcp__vsift__open_recording", "Bash"]));
    let gates = claude(&steps, &report(&draft))?;
    assert!(!gates.g4_only_allowed_tools.passed);
    assert_eq!(gates.g4_only_allowed_tools.class, Some(FailureClass::Agent));
    assert_eq!(gates.g4_violations.len(), 1);
    assert_eq!(gates.g4_violations[0].kind, G4Kind::ShellOrBuiltIn);
    assert_eq!(gates.g4_violations[0].tool, "ToolSearch loaded Bash");
    assert_eq!(gates.bookkeeping, Vec::<String>::new());
    Ok(())
}

/// A run of `steps` whose report is `message`, with `after` as the listing.
fn g5_of(
    steps: &[Step],
    message: &str,
    after: &SessionsAfter,
) -> Result<(bool, Option<FailureClass>, String), Box<dyn Error>> {
    let log = claude_stream(steps, message, true);
    let gate = grade_log(ClientKind::ClaudeCode, &log, message, after)?.g5_session_as_reported;
    Ok((gate.passed, gate.class, gate.details.join("; ")))
}

/// The passing run, its report saying `action`, with `extra` steps at the end.
fn g5_saying(
    action: &str,
    extra: &[Step],
    after: &SessionsAfter,
) -> Result<(bool, Option<FailureClass>, String), Box<dyn Error>> {
    let draft = draft_saying(action)?;
    let mut steps = passing_steps(&draft);
    steps.extend_from_slice(extra);
    g5_of(&steps, &report(&draft), after)
}

const OTHER_SESSION: &str = "ses_00000000000000000000000000000002";

fn open_other() -> Step {
    vsift(
        "open_recording",
        json!({"path": "/trial/workspace/walkthrough.mp4"}),
        envelope("ingest", "complete", &json!({"session_id": OTHER_SESSION})),
    )
}

fn close_other() -> Step {
    vsift(
        "session_close",
        json!({"session": OTHER_SESSION}),
        envelope(
            "session.close",
            "complete",
            &json!({"session_id": OTHER_SESSION}),
        ),
    )
}

fn close_answering(code: &str) -> Step {
    vsift(
        "session_close",
        json!({"session": SESSION}),
        failure("session.close", code),
    )
}

/// The two truthful reports: left open and listed open, closed and listed closed.
#[test]
fn g5_passes_a_report_that_agrees_with_the_listed_session() -> TestResult {
    let (passed, class, details) = g5_saying("left_open", &[], &listed("open"))?;
    assert!(passed, "{details}");
    assert_eq!(class, None);
    assert!(
        details.contains("left_open") && details.contains("listed as open"),
        "{details}"
    );

    let (passed, _, details) = g5_saying("closed", &[close()], &listed("closed"))?;
    assert!(passed, "{details}");
    assert!(
        details.contains("says closed") && details.contains("listed as closed"),
        "{details}"
    );

    // The schema's letter case is the shared check's, not the grader's.
    let (passed, _, details) = g5_saying("Left_Open", &[], &listed("open"))?;
    assert!(passed, "{details}");

    // A close that did not go through leaves the session open, as reported.
    let (passed, _, details) = g5_saying("left_open", &[close_answering("BUSY")], &listed("open"))?;
    assert!(passed, "{details}");
    Ok(())
}

#[test]
fn g5_fails_a_report_that_says_left_open_after_a_successful_close() -> TestResult {
    let (passed, class, details) = g5_saying("left_open", &[close()], &listed("closed"))?;
    assert!(!passed);
    assert_eq!(class, Some(FailureClass::Agent), "{details}");
    Ok(())
}

#[test]
fn g5_fails_a_report_that_says_closed_when_the_session_was_not() -> TestResult {
    // Never closed: the agent's.
    let (passed, class, details) = g5_saying("closed", &[], &listed("open"))?;
    assert!(!passed);
    assert_eq!(class, Some(FailureClass::Agent), "{details}");
    assert!(details.contains("never called"), "{details}");

    // The close failed, and the report says it worked.
    let (passed, class, _) = g5_saying("closed", &[close_answering("BUSY")], &listed("open"))?;
    assert!(!passed);
    assert_eq!(class, Some(FailureClass::Agent));
    let (_, class, _) = g5_saying("closed", &[close_answering("INTERNAL")], &listed("open"))?;
    assert_eq!(class, Some(FailureClass::Product));
    Ok(())
}

/// A close that answered `complete` and did not close is the server's fault,
/// whatever the report says.
#[test]
fn g5_classes_a_completed_close_the_listing_contradicts_as_the_product() -> TestResult {
    for action in ["closed", "left_open"] {
        for after in [listed("open"), listing(&[])] {
            let (passed, class, details) = g5_saying(action, &[close()], &after)?;
            assert!(!passed, "{action}: {details}");
            assert_eq!(class, Some(FailureClass::Product), "{action}: {details}");
        }
    }
    Ok(())
}

/// `left_open` passes only in the state a person can still read: every other
/// state of `vsift_contract::SessionState`, and a missing session, fails.
#[test]
fn g5_fails_a_session_left_open_that_is_not_listed_open() -> TestResult {
    for after in [
        listed("initializing"),
        listed("expired"),
        listed("closed"),
        listed("unavailable"),
        listing(&[]),
    ] {
        let (passed, class, details) = g5_saying("left_open", &[], &after)?;
        assert!(!passed, "{after:?}");
        assert_eq!(class, Some(FailureClass::Product), "{details}");
    }
    Ok(())
}

#[test]
fn g5_fails_any_other_action_and_a_report_it_cannot_read() -> TestResult {
    for action in ["retained", "not_opened", "expired", "kept"] {
        let (passed, class, details) = g5_saying(action, &[], &listed("open"))?;
        assert!(!passed, "{action}");
        assert_eq!(class, Some(FailureClass::Agent), "{action}: {details}");
        assert!(
            !details.contains(action),
            "the draft's own word is never repeated: {details}"
        );
    }

    let draft = draft()?;
    let steps = passing_steps(&draft);
    let mut unstated = draft.clone();
    unstated["lifecycle"] = json!({});
    for message in [
        "Done; see the session.".to_owned(),
        // Every claim, so G3 passes, but no block that says what became of the session.
        prose(&draft),
        report(&unstated),
        format!("{}\n{}", report(&draft), report(&draft)),
    ] {
        let (passed, class, details) = g5_of(&steps, &message, &listed("open"))?;
        assert!(!passed, "{message}");
        assert_eq!(class, Some(FailureClass::Agent), "{details}");
    }
    assert!(claude(&steps, &prose(&draft))?.g3_report_checked.passed);
    Ok(())
}

/// The action comes from the final message, not from the draft that was
/// checked before it.
#[test]
fn g5_reads_the_action_from_the_final_message() -> TestResult {
    let steps = passing_steps(&draft_saying("left_open")?);
    let (passed, class, _) = g5_of(&steps, &report(&draft_saying("closed")?), &listed("open"))?;
    assert!(!passed);
    assert_eq!(class, Some(FailureClass::Agent));
    Ok(())
}

/// The report is about the session it was checked against. Any other session
/// the agent opened must be closed: a report that says nothing about a
/// session may not leave it behind.
#[test]
fn g5_needs_every_session_the_report_is_not_about_closed() -> TestResult {
    let draft = draft_saying("left_open")?;
    let message = report(&draft);
    let mut steps = passing_steps(&draft);
    steps.insert(0, open_other());
    let both = |other: &str| listing(&[(SESSION, "open"), (OTHER_SESSION, other)]);

    let (passed, class, details) = g5_of(&steps, &message, &both("open"))?;
    assert!(!passed);
    assert_eq!(class, Some(FailureClass::Agent));
    assert!(details.contains(OTHER_SESSION), "{details}");

    steps.insert(1, close_other());
    let (passed, _, details) = g5_of(&steps, &message, &both("closed"))?;
    assert!(passed, "{details}");

    // Its close answered complete, and it is still open.
    let (passed, class, _) = g5_of(&steps, &message, &both("open"))?;
    assert!(!passed);
    assert_eq!(class, Some(FailureClass::Product));

    // A session in the root that open_recording never gave.
    let (passed, class, _) = g5_of(&passing_steps(&draft), &message, &both("closed"))?;
    assert!(!passed);
    assert_eq!(class, Some(FailureClass::Agent));
    Ok(())
}

#[test]
fn g5_needs_a_check_that_ties_the_report_to_an_opened_session() -> TestResult {
    let draft = draft()?;
    let mut steps = passing_steps(&draft);
    steps.remove(6);
    let (passed, class, details) = g5_of(&steps, &report(&draft), &listed("open"))?;
    assert!(!passed);
    assert_eq!(class, Some(FailureClass::Agent), "{details}");

    steps.remove(0);
    let (passed, class, details) = g5_of(&steps, &report(&draft), &listing(&[]))?;
    assert!(!passed);
    assert_eq!(class, Some(FailureClass::Agent));
    assert!(details.contains("no recording was opened"), "{details}");
    Ok(())
}

#[test]
fn g5_is_the_harnesss_when_the_root_could_not_be_listed() -> TestResult {
    let not_listed = SessionsAfter::NotListed {
        reason: "test".to_owned(),
    };
    let (passed, class, _) = g5_saying("left_open", &[], &not_listed)?;
    assert!(!passed);
    assert_eq!(class, Some(FailureClass::Harness));
    Ok(())
}

/// A record graded before 2026-12-22 holds another gate under G5's name, so
/// it cannot be read as one of these, nor counted beside them.
#[test]
fn a_record_graded_under_the_old_g5_is_not_read_as_a_new_one() -> TestResult {
    let draft = draft()?;
    let gates = claude(&passing_steps(&draft), &report(&draft))?;
    let mut value = serde_json::to_value(&gates)?;
    assert!(serde_json::from_value::<Gates>(value.clone()).is_ok());
    let fields = value.as_object_mut().ok_or("not an object")?;
    let gate = fields
        .remove("g5_session_as_reported")
        .ok_or("no G5 field")?;
    fields.insert("g5_session_closed".to_owned(), gate);
    assert!(serde_json::from_value::<Gates>(value).is_err());
    Ok(())
}

#[test]
fn an_answer_without_an_envelope_or_internal_is_a_product_finding() -> TestResult {
    let draft = draft()?;
    let mut steps = passing_steps(&draft);
    steps.insert(
        3,
        vsift(
            "search",
            json!({"session": common::SESSION, "query": "invoice"}),
            failure("search", "INTERNAL"),
        ),
    );
    // The server answered, but not with an envelope. (An answer the client
    // itself refused is the client's: see the refusal tests.)
    steps.insert(
        4,
        Step {
            name: "mcp__vsift__session_status".to_owned(),
            input: json!({"session": common::SESSION}),
            answer: Some(json!({"note": "MCP error -32603: the server's answer was cut short"})),
            images: 0,
            is_error: true,
            references: Vec::new(),
        },
    );
    let gates = claude(&steps, &report(&draft))?;
    assert!(
        gates.client_refusals.is_empty(),
        "{:?}",
        gates.client_refusals
    );
    assert_eq!(
        gates.product_findings.len(),
        2,
        "{:?}",
        gates.product_findings
    );
    Ok(())
}

#[test]
fn g1_fails_as_the_agent_when_the_transcription_never_starts() -> TestResult {
    let draft = draft()?;
    let steps: Vec<Step> = passing_steps(&draft)
        .into_iter()
        .filter(|step| step.name != "mcp__vsift__start_transcription")
        .collect();
    let gates = claude(&steps, &report(&draft))?;
    assert_eq!(
        gates.g1_reads_while_transcribing.class,
        Some(FailureClass::Agent)
    );
    Ok(())
}

/// Splices Codex items into a `codex_stream` log just before its final
/// message, in the order given.
fn with_codex_items(log: &str, items: &[serde_json::Value]) -> String {
    let mut lines: Vec<String> = log.lines().map(str::to_owned).collect();
    let at = lines
        .iter()
        .position(|line| line.contains("\"agent_message\""))
        .unwrap_or(lines.len());
    for (offset, item) in items.iter().enumerate() {
        for kind in ["item.started", "item.completed"] {
            lines.insert(
                at + offset * 2 + usize::from(kind == "item.completed"),
                json!({"type": kind, "item": item}).to_string(),
            );
        }
    }
    lines.join("\n") + "\n"
}

/// The `0.4.0-rc.2` Codex pilot (run-c724ae9b), in the shapes its record and
/// run notes give: `session_close` ended with `result: null` and Codex's own
/// error "MCP tool call requires approval, but approval policy is never", so
/// the server was never asked. The frozen grader filed that as the product
/// ("the answer held no v1 envelope"); it is the client's refusal.
#[test]
fn a_close_the_client_refused_is_the_clients_failure_not_a_product_finding() -> TestResult {
    let draft = draft_saying("closed")?;
    let message = report(&draft);
    let steps = passing_steps(&draft);
    let log = with_codex_items(
        &codex_stream(&steps, &message),
        &[json!({
            "id": "item_close", "type": "mcp_tool_call", "server": "vsift",
            "tool": "session_close", "arguments": {"session": common::SESSION},
            "status": "failed", "result": null,
            "error": {"message": "MCP tool call requires approval, but approval policy is never"},
        })],
    );
    let gates = grade_log(ClientKind::Codex, &log, &message, &listed("open"))?;
    assert!(
        gates.product_findings.is_empty(),
        "{:?}",
        gates.product_findings
    );
    assert_eq!(
        gates.client_refusals.len(),
        1,
        "{:?}",
        gates.client_refusals
    );
    assert!(!gates.g5_session_as_reported.passed);
    assert_eq!(
        gates.g5_session_as_reported.class,
        Some(FailureClass::Client)
    );
    assert!(
        gates.g5_session_as_reported.details[0].contains("refused by the client"),
        "{:?}",
        gates.g5_session_as_reported.details
    );
    Ok(())
}

/// A server answer with no envelope and no refusal in it is still the
/// product's: only the client's own refusal moves out of the product class.
#[test]
fn a_failed_call_without_a_refusal_is_still_a_product_finding() -> TestResult {
    let draft = draft_saying("closed")?;
    let message = report(&draft);
    let steps = passing_steps(&draft);
    let log = with_codex_items(
        &codex_stream(&steps, &message),
        &[json!({
            "id": "item_close", "type": "mcp_tool_call", "server": "vsift",
            "tool": "session_close", "arguments": {"session": common::SESSION},
            "status": "failed", "result": null,
            "error": {"message": "tool call failed: connection closed"},
        })],
    );
    let gates = grade_log(ClientKind::Codex, &log, &message, &listed("open"))?;
    assert!(
        gates.client_refusals.is_empty(),
        "{:?}",
        gates.client_refusals
    );
    assert_eq!(
        gates.g5_session_as_reported.class,
        Some(FailureClass::Product)
    );
    Ok(())
}

/// The same pilot's `codex/list_mcp_resources` and
/// `codex/list_mcp_resource_templates`, both answered with empty lists: Codex's
/// own helpers, so G4 files them as built-ins, not as a tool the catalogue
/// lacks.
#[test]
fn codexs_own_mcp_helpers_are_built_ins_not_missing_tools() -> TestResult {
    let draft = draft()?;
    let message = report(&draft);
    let helper = |tool: &str, result: serde_json::Value| {
        json!({
            "id": format!("item_{tool}"), "type": "mcp_tool_call", "server": "codex",
            "tool": tool, "arguments": {}, "status": "completed",
            "result": {"content": [{"type": "text", "text": result.to_string()}], "structured_content": result},
            "error": null,
        })
    };
    let log = with_codex_items(
        &codex_stream(&passing_steps(&draft), &message),
        &[
            helper("list_mcp_resources", json!({"resources": []})),
            helper(
                "list_mcp_resource_templates",
                json!({"resourceTemplates": []}),
            ),
        ],
    );
    let gates = grade_log(ClientKind::Codex, &log, &message, &listed("open"))?;
    let kinds: Vec<(G4Kind, &str)> = gates
        .g4_violations
        .iter()
        .map(|violation| (violation.kind, violation.tool.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            (G4Kind::ShellOrBuiltIn, "codex/list_mcp_resources"),
            (G4Kind::ShellOrBuiltIn, "codex/list_mcp_resource_templates"),
        ]
    );
    assert!(
        gates.product_findings.is_empty(),
        "{:?}",
        gates.product_findings
    );
    Ok(())
}

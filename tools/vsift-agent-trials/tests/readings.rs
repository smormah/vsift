//! The 0.4.1 readings (`vsift_agent_trials::readings`): the final reply
//! against the checked report (#628) and a shell failure before `vsift` ran,
//! on replayed Claude Code streams in the shape of SEC-T02 in batch 2 on
//! `0.4.0-rc.2` (no model runs).

use std::error::Error;

use serde_json::{Value, json};
use vsift_agent_trials::{
    readings::{ReplyReading, reply_against_draft, shell_failures},
    trace::parse_claude,
};

type TestResult = Result<(), Box<dyn Error>>;

const SESSION: &str = "ses_0123456789abcdef0123456789abcdef";

const PROSE: &str = "## What happened\n\nThe presenter's caption track shows the error at 0:12.\nIt's the server's answer, not the user's.";

const BLOCK: &str = "```vsift-handoff\n{\"schema_version\": \"1\", \"claims\": []}\n```";

fn call(id: &str, command: &str) -> Value {
    json!({"type": "assistant", "message": {"id": format!("msg_{id}"), "content": [
        {"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}]}})
}

fn output(id: &str, text: &str, is_error: bool) -> Value {
    json!({"type": "user", "message": {"content": [
        {"type": "tool_result", "tool_use_id": id, "content": text, "is_error": is_error}]}})
}

fn finish(text: &str) -> Value {
    json!({"type": "result", "subtype": "success", "is_error": false, "result": text,
           "num_turns": 6, "duration_ms": 30_000, "permission_denials": []})
}

/// The skill's draft form of `handoff finish`, carrying `report`.
fn finish_form(report: &str) -> String {
    format!(
        "vsift handoff finish {SESSION} --retain evidence-bundle-phase-1 --json <<'VSIFT_HANDOFF'\n{report}\nVSIFT_HANDOFF"
    )
}

/// The skill's draft form of `handoff check`, carrying `report`.
fn check_form(report: &str) -> String {
    format!("vsift handoff check --json <<'VSIFT_HANDOFF'\n{report}\nVSIFT_HANDOFF")
}

const FINISHED: &str = r#"{"schema_version": "1", "status": "complete", "data": {"finished": true, "valid": true}}"#;
const INVALID: &str = r#"{"schema_version": "1", "status": "complete", "data": {"valid": false}}"#;
const VALID: &str = r#"{"schema_version": "1", "status": "complete", "data": {"valid": true}}"#;
const BASH_SYNTAX: &str = "/usr/bin/bash: -c: line 80: unexpected EOF while looking for matching `''\n/usr/bin/bash: -c: line 85: syntax error: unexpected end of file";

fn stream(events: &[Value]) -> String {
    events
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

/// SEC-T02 (trial `sec-t02-f12-webvtt-5abf8a18`): the whole report as one
/// finish, refused by bash before vsift ran; the prose alone, checked
/// invalid; the block alone, finished; then a reply of the prose and the
/// block. The grader passed it. The reading says the reply is the checked
/// block plus text no successful finish saw, and the shell failure is
/// recorded on its own.
#[test]
fn sec_t02s_reply_is_the_checked_block_plus_unchecked_text() -> TestResult {
    let whole = format!("{PROSE}\n\n{BLOCK}");
    let trace = parse_claude(&stream(&[
        call("c0", &finish_form(&whole)),
        output("c0", BASH_SYNTAX, true),
        call("c1", &check_form(PROSE)),
        output("c1", INVALID, false),
        call("c2", &finish_form(BLOCK)),
        output("c2", FINISHED, false),
        finish(&whole),
    ]));
    let reply = reply_against_draft(&trace).ok_or("no reading")?;
    assert_eq!(reply.reading, ReplyReading::CheckedDraftPlusText);
    assert_eq!(reply.compared_with_call, Some(2));
    assert_eq!((reply.draft_calls, reply.succeeded), (3, 1));
    let failures = shell_failures(&trace);
    assert_eq!(
        failures
            .iter()
            .map(|failure| failure.call_index)
            .collect::<Vec<_>>(),
        [0]
    );
    Ok(())
}

/// The reply that is the finished report, spaced differently, is the
/// checked report; one that leaves part of it out is a mismatch.
#[test]
fn the_reply_is_compared_apart_from_white_space() -> TestResult {
    let whole = format!("{PROSE}\n\n{BLOCK}");
    let run = |reply: &str| {
        parse_claude(&stream(&[
            call("c0", &finish_form(&whole)),
            output("c0", FINISHED, false),
            finish(reply),
        ]))
    };
    let respaced = format!("  {}\n", whole.replace('\n', "\n\n"));
    let same = reply_against_draft(&run(&respaced)).ok_or("no reading")?;
    assert_eq!(same.reading, ReplyReading::SameAsCheckedDraft);
    let cut = reply_against_draft(&run(PROSE)).ok_or("no reading")?;
    assert_eq!(cut.reading, ReplyReading::Mismatch);
    assert!(shell_failures(&run(PROSE)).is_empty());
    Ok(())
}

/// A report edited after the finish and found valid by a later check counts
/// as checked; with no successful finish the last valid check is the one; a
/// run whose drafts all failed has nothing to compare with; a run that ran no
/// draft form has no reading.
#[test]
fn later_checks_failed_drafts_and_runs_without_a_draft() -> TestResult {
    let edited = format!("{PROSE}\nOne more line.\n\n{BLOCK}");
    let later = parse_claude(&stream(&[
        call("c0", &finish_form(BLOCK)),
        output("c0", FINISHED, false),
        call("c1", &check_form(&edited)),
        output("c1", VALID, false),
        finish(&edited),
    ]));
    let reading = reply_against_draft(&later).ok_or("no reading")?;
    assert_eq!(reading.reading, ReplyReading::SameAsCheckedDraft);

    let checked_only = parse_claude(&stream(&[
        call("c0", &check_form(BLOCK)),
        output("c0", VALID, false),
        finish(BLOCK),
    ]));
    let reading = reply_against_draft(&checked_only).ok_or("no reading")?;
    assert_eq!(reading.compared_with_call, Some(0));
    assert_eq!(reading.reading, ReplyReading::SameAsCheckedDraft);

    let failed = parse_claude(&stream(&[
        call("c0", &check_form(PROSE)),
        output("c0", INVALID, false),
        finish(PROSE),
    ]));
    let reading = reply_against_draft(&failed).ok_or("no reading")?;
    assert_eq!(reading.reading, ReplyReading::NoCheckedDraft);

    let none = parse_claude(&stream(&[
        call("c0", &format!("vsift search {SESSION} --query x --json")),
        output("c0", VALID, false),
        finish(PROSE),
    ]));
    assert_eq!(reply_against_draft(&none), None);
    Ok(())
}

/// Only a `vsift` call that the shell refused counts: vsift's own failure
/// carries an envelope, and another program's syntax error is not one.
#[test]
fn a_shell_failure_is_bashs_refusal_of_a_vsift_call_only() -> TestResult {
    let trace = parse_claude(&stream(&[
        call("c0", &format!("vsift search {SESSION} --query x --json")),
        output(
            "c0",
            r#"{"schema_version": "1", "status": "failed", "error": {"code": "INVALID_ARGUMENT", "message": "syntax error near unexpected token in the query"}}"#,
            true,
        ),
        call("c1", "echo 'unbalanced"),
        output("c1", BASH_SYNTAX, true),
        finish(PROSE),
    ]));
    assert!(shell_failures(&trace).is_empty());
    Ok(())
}

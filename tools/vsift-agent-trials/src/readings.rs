//! Readings of a run that the grade records and never gates (0.4.1, the
//! planner's rulings on story Q16):
//!
//! - **The final reply against the checked draft** (#628, SEC-T02). The
//!   grader judges the reply's content; this says whether that reply is the
//!   report `vsift handoff finish` (or a valid `handoff check`) checked. In
//!   batch 2 on `0.4.0-rc.2`, SEC-T02 passed with a reply of prose that no
//!   successful finish had checked, followed by the block that one had. Reply
//!   and text were 4 of 17 runs at `0.3.0-rc.3` and 5 of 17 at `0.4.0-rc.2`,
//!   so making this a gate in the middle of a release would move the bar;
//!   whether it becomes one is decided after `0.4.1`, with this data.
//! - **A shell failure before `vsift` ran.** In the same run, bash refused a
//!   91-line `handoff finish` here-document with a syntax error, so `vsift`
//!   never ran. Recorded on its own, it is not read as the agent's choice.
//!
//! Both read only the parsed trace, so a cold run and a skill run are read
//! the same way.

use serde::{Deserialize, Serialize};

use crate::{
    shell::{Dialect, handoff_draft, parse_script},
    trace::{CallKind, ToolCall, Trace},
};

/// How the final reply compares with the report the run last had checked.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyReading {
    /// The reply is the last successful draft (or a draft a later
    /// `handoff check` found valid), apart from white space.
    SameAsCheckedDraft,
    /// The reply holds the whole last successful draft and other text that
    /// no successful finish or valid check saw.
    CheckedDraftPlusText,
    /// The reply does not hold the last successful draft.
    Mismatch,
    /// The run asked for a finish or a check, but none succeeded in a form
    /// the grader can read the draft of (the skill's here-document or
    /// here-string), so there is nothing to compare with.
    NoCheckedDraft,
}

/// The reply reading of one phase.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReplyCheck {
    /// The reading.
    pub reading: ReplyReading,
    /// The call whose draft the reply was compared with.
    pub compared_with_call: Option<usize>,
    /// How many `handoff finish` and `handoff check` calls carried a draft
    /// the grader could read, and how many of them succeeded.
    pub draft_calls: usize,
    /// Of `draft_calls`, those that finished or were found valid.
    pub succeeded: usize,
}

/// One `vsift` call the shell refused before `vsift` ran.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ShellFailure {
    /// The call's position.
    pub call_index: usize,
    /// What the shell said, in fixed words.
    pub detail: String,
}

/// What a draft form ran.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DraftCommand {
    Finish,
    Check,
}

struct DraftCall<'a> {
    call: &'a ToolCall,
    command: DraftCommand,
    draft: String,
    succeeded: bool,
}

/// Text compared apart from white space: every run of white space is one
/// space, and none leads or trails.
fn normal(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A call's output with no white space, for finding a JSON member whatever
/// the client's spacing.
fn compact(output: &str) -> String {
    output.chars().filter(|c| !c.is_whitespace()).collect()
}

fn draft_call(call: &ToolCall) -> Option<DraftCall<'_>> {
    let CallKind::Shell { command } = &call.kind else {
        return None;
    };
    let draft = [Dialect::Posix, Dialect::PowerShell]
        .into_iter()
        .find_map(|dialect| handoff_draft(command, dialect))?;
    let kind = if command.contains("vsift handoff finish ") {
        DraftCommand::Finish
    } else {
        DraftCommand::Check
    };
    let output = compact(call.output.as_deref().unwrap_or_default());
    let succeeded = match kind {
        DraftCommand::Finish => output.contains("\"finished\":true"),
        DraftCommand::Check => output.contains("\"valid\":true"),
    };
    Some(DraftCall {
        call,
        command: kind,
        draft,
        succeeded,
    })
}

/// Compares the final reply with the report the run last had checked
/// (`rc2-0.4.0-readings.cjs`'s comparison, which found SEC-T02): the draft
/// of the last successful `handoff finish`, or failing one, of the last
/// valid `handoff check`. A draft a valid check passed after it counts as
/// checked too. `None` when the run ran no draft form at all.
#[must_use]
pub fn reply_against_draft(trace: &Trace) -> Option<ReplyCheck> {
    let drafts: Vec<DraftCall<'_>> = trace.calls.iter().filter_map(draft_call).collect();
    if drafts.is_empty() {
        return None;
    }
    let succeeded = drafts.iter().filter(|draft| draft.succeeded).count();
    let last = drafts
        .iter()
        .rposition(|draft| draft.succeeded && draft.command == DraftCommand::Finish)
        .or_else(|| {
            drafts
                .iter()
                .rposition(|draft| draft.succeeded && draft.command == DraftCommand::Check)
        });
    let Some(last) = last else {
        return Some(ReplyCheck {
            reading: ReplyReading::NoCheckedDraft,
            compared_with_call: None,
            draft_calls: drafts.len(),
            succeeded,
        });
    };
    let reply = normal(trace.final_message.as_deref().unwrap_or_default());
    let checked = &drafts[last];
    let checked_draft = normal(&checked.draft);
    let same_as_a_later_valid_check = drafts[last + 1..].iter().any(|draft| {
        draft.succeeded && draft.command == DraftCommand::Check && normal(&draft.draft) == reply
    });
    let reading = if reply == checked_draft || same_as_a_later_valid_check {
        ReplyReading::SameAsCheckedDraft
    } else if !checked_draft.is_empty() && reply.contains(&checked_draft) {
        ReplyReading::CheckedDraftPlusText
    } else {
        ReplyReading::Mismatch
    };
    Some(ReplyCheck {
        reading,
        compared_with_call: Some(checked.call.index),
        draft_calls: drafts.len(),
        succeeded,
    })
}

/// What bash prints when it refuses a script before running any of it.
const SHELL_SYNTAX_ERRORS: [&str; 3] = [
    "unexpected eof while looking for matching",
    "syntax error: unexpected end of file",
    "syntax error near unexpected token",
];

/// Whether a shell command was meant to run `vsift`: one of its commands is
/// `vsift`, or, when the grader cannot parse it, its text names `vsift`.
fn names_vsift(command: &str) -> bool {
    let parsed = parse_script(command, Dialect::Posix);
    (parsed.opaque.is_some() && command.contains("vsift"))
        || parsed
            .commands
            .iter()
            .any(|simple| simple.program() == "vsift")
}

/// Every `vsift` call that the shell refused with a syntax error, so `vsift`
/// never ran: its output holds bash's own message and no v1 envelope.
#[must_use]
pub fn shell_failures(trace: &Trace) -> Vec<ShellFailure> {
    trace
        .calls
        .iter()
        .filter_map(|call| {
            let CallKind::Shell { command } = &call.kind else {
                return None;
            };
            let output = call.output.as_deref()?.to_ascii_lowercase();
            let syntax = SHELL_SYNTAX_ERRORS
                .iter()
                .any(|message| output.contains(message));
            let failed = call.is_error || call.exit_code.is_some_and(|code| code != 0);
            (failed && syntax && !output.contains("\"schema_version\"") && names_vsift(command))
                .then(|| ShellFailure {
                    call_index: call.index,
                    detail: "the shell refused the command with a syntax error before vsift ran"
                        .to_owned(),
                })
        })
        .collect()
}

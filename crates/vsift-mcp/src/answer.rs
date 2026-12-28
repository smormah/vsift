//! From a command's output to the MCP tool result (ADR 0039 sections 4 and 5).
//!
//! Every answer is a v1 operation envelope: the command's own, unchanged, or
//! one the server builds for a failure it finds itself. `complete` and
//! `partial` answers are results; `failed` and `cancelled` ones are tool
//! errors (`isError`), never protocol errors, so the assistant reads the code
//! and the remediation.
//!
//! Beside the envelope, which is never changed, three tools get content the
//! server adds itself: `frame_get` its frames as images (section 5),
//! `handoff_skeleton` the skill's check image (#711), and a `handoff_check`
//! that found the draft valid the block it checked, to give back unchanged.
//! Each is presentation of something the server already holds; none maps a
//! failure or decides a verdict.

use std::{fmt::Write as _, path::Path};

use base64::Engine as _;
use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::Value;
use sha2::{Digest, Sha256};
use vsift_contract::{
    FailureCode, HandoffLifecycleAction, OperationResponse, SKILL_FILES, extract_handoff_block,
};

use crate::{
    child::Finished,
    tools::{Refusal, ToolName},
};

/// The largest frame attached as an image (L-266). A larger one is named,
/// not attached.
pub(crate) const MAX_INLINE_IMAGE_BYTES: u64 = 4 * 1024 * 1024;

/// The skill's file whose pixels, and only its pixels, hold the image check
/// code (`docs/agents/skill.md`, "The check image"). The binary embeds it
/// for `skill install`; `handoff_skeleton` shows the same bytes (#711).
pub(crate) const CHECK_IMAGE: &str = "assets/image-check.png";

/// What `handoff_skeleton` says beside the check image. It never holds the
/// code: the assistant reads that from the pixels or not at all.
pub(crate) const CHECK_IMAGE_NOTE: &str = "VSift's check image follows. If you can see it, set \
     capabilities.image_access to verified and capabilities.image_check_code to exactly the \
     characters it shows. If you cannot see it, leave image_access unavailable and \
     image_check_code null.";

/// What a valid `handoff_check` says before the block it checked, unless the
/// draft says the session is closed and it still has to be.
pub(crate) const CHECKED_BLOCK_LEAD: &str = "The draft is valid. End your final message with this \
     block, exactly as it stands, after your own account of the findings. If you change anything \
     in it, check it again.\n\n";

/// What a valid `handoff_check` says instead when the draft says the session
/// is closed while it is still open: a report must not say "closed" of a
/// session that is open, so the close comes before the final message. A draft
/// that leaves the session open, the default, keeps [`CHECKED_BLOCK_LEAD`].
pub(crate) const CLOSE_THEN_BLOCK_LEAD: &str = "The draft is valid, and it says the session is \
     closed. Call session_close now, before your final message. Then end your final message with \
     this block, exactly as it stands, after your own account of the findings. If you change \
     anything in it, check it again.\n\n";

/// The tool result for a finished command. `sent` is what the command read on
/// its standard input (`handoff_check`'s report), which a valid check hands
/// back.
pub(crate) fn finished(tool: ToolName, finished: Finished, sent: Option<&[u8]>) -> CallToolResult {
    match finished {
        Finished::Exited { output } => match envelope(&output) {
            Some(envelope) => from_envelope(tool, envelope, sent),
            None => failure(tool, FailureCode::Internal, None),
        },
        Finished::NotStarted => failure(tool, FailureCode::MissingCapability, Some(NOT_STARTED)),
        Finished::OutputTooLarge => failure(tool, FailureCode::Internal, Some(OUTPUT_TOO_LARGE)),
        Finished::DeadlineExceeded => {
            failure(tool, FailureCode::DeadlineExceeded, Some(DEADLINE_EXCEEDED))
        }
        Finished::Cancelled => failure(tool, FailureCode::Cancelled, None),
    }
}

/// The tool result for a call refused before any command ran.
pub(crate) fn refused(tool: ToolName, refusal: Refusal) -> CallToolResult {
    failure(
        tool,
        FailureCode::InvalidArgument,
        Some(refusal.remediation()),
    )
}

const NOT_STARTED: &str = "The VSift executable could not be started for this call. Check that \
     `vsift --version` runs, and that the client starts the same executable.";
const OUTPUT_TOO_LARGE: &str =
    "The command's answer was larger than the server passes on. Ask for a smaller page (limit).";
const DEADLINE_EXCEEDED: &str = "The command took longer than this tool allows and was stopped. \
     A transcription keeps running in the background; follow it with job_status.";

/// Every text this module writes itself, with a stand-in evidence id where a
/// note names one: for [`crate::own_texts`].
pub(crate) fn fixed_texts() -> Vec<String> {
    let mut texts: Vec<String> = [
        NOT_STARTED,
        OUTPUT_TOO_LARGE,
        DEADLINE_EXCEEDED,
        CHECK_IMAGE_NOTE,
        CHECKED_BLOCK_LEAD,
        CLOSE_THEN_BLOCK_LEAD,
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    texts.extend(
        [NotAttached::TooLarge, NotAttached::Unverified]
            .into_iter()
            .map(|reason| reason.note("evd_0")),
    );
    texts
}

/// The command's answer, if it is one v1 envelope.
fn envelope(output: &[u8]) -> Option<Value> {
    let value: Value = serde_json::from_slice(output).ok()?;
    let schema_version = value.get("schema_version")?.as_str()?;
    let status = value.get("status")?.as_str()?;
    (schema_version == vsift_contract::CONTRACT_VERSION
        && matches!(status, "complete" | "partial" | "failed" | "cancelled"))
    .then_some(value)
}

fn is_error(envelope: &Value) -> bool {
    matches!(
        envelope.get("status").and_then(Value::as_str),
        Some("failed" | "cancelled")
    )
}

fn from_envelope(tool: ToolName, envelope: Value, sent: Option<&[u8]>) -> CallToolResult {
    let mut content = vec![ContentBlock::text(envelope.to_string())];
    let error = is_error(&envelope);
    if !error {
        if tool.attaches_frames() {
            content.extend(frames(&envelope));
        }
        if tool.attaches_check_image() {
            content.extend(check_image());
        }
        if tool.returns_checked_block() {
            content.extend(checked_block(&envelope, sent));
        }
    }
    let mut result = if error {
        CallToolResult::error(content)
    } else {
        CallToolResult::success(content)
    };
    result.structured_content = Some(envelope);
    result
}

/// A failure the server found itself, as a v1 envelope (built with the
/// contract's failure type, so its message is the code's fixed prose).
fn failure(tool: ToolName, code: FailureCode, remediation: Option<&str>) -> CallToolResult {
    let command = tool.command().identifier();
    let response = match remediation {
        Some(summary) => {
            OperationResponse::failure_with_remediation(command, code, summary.to_owned())
        }
        None => OperationResponse::failure(command, code),
    };
    let envelope = serde_json::to_value(&response).unwrap_or(Value::Null);
    let mut result = CallToolResult::error(vec![ContentBlock::text(envelope.to_string())]);
    result.structured_content = Some(envelope);
    result
}

/// The skill's check image, after a note that says what to do with it.
/// Nothing when the binary somehow lacks the file (a test holds that it has
/// it), so the skeleton itself is never lost.
fn check_image() -> Vec<ContentBlock> {
    SKILL_FILES
        .iter()
        .find(|(name, _)| *name == CHECK_IMAGE)
        .map(|(_, bytes)| {
            vec![
                ContentBlock::text(CHECK_IMAGE_NOTE),
                ContentBlock::image(
                    base64::engine::general_purpose::STANDARD.encode(bytes),
                    "image/png",
                ),
            ]
        })
        .unwrap_or_default()
}

/// The block a valid `handoff_check` checked, to end the assistant's reply
/// (G3 of the MCP trial found agents rewriting it as prose). Only when the
/// command's own verdict, `data.valid`, is true: the server decides nothing.
/// The block is the report the server itself wrote for the command
/// (`draft_report`), so it holds only what the client sent, and that has just
/// passed the report-text checks. What the lead asks for follows what that
/// draft says of the session ([`close_comes_next`]).
fn checked_block(envelope: &Value, sent: Option<&[u8]>) -> Option<ContentBlock> {
    let valid = envelope
        .get("data")
        .and_then(|data| data.get("valid"))
        .and_then(Value::as_bool)
        == Some(true);
    let block = std::str::from_utf8(sent?).ok()?;
    valid.then(|| {
        let lead = if close_comes_next(envelope, block) {
            CLOSE_THEN_BLOCK_LEAD
        } else {
            CHECKED_BLOCK_LEAD
        };
        ContentBlock::text(format!("{lead}{block}"))
    })
}

/// Whether the checked draft says the session is closed while the check still
/// found it open, so that `session_close` is the assistant's next step.
///
/// The action is matched in any letter case, as `handoff check` reads it. A
/// session gap in the answer (`data.session.gap`: already closed, expired or
/// not found) means there is nothing left to close, and a second close would
/// only fail. A draft that cannot be read is no reason to ask for a close.
fn close_comes_next(envelope: &Value, block: &str) -> bool {
    let closed = serde_json::to_value(HandoffLifecycleAction::Closed).unwrap_or(Value::Null);
    let says_closed = extract_handoff_block(block).is_ok_and(|draft| {
        draft
            .pointer("/lifecycle/action")
            .and_then(Value::as_str)
            .zip(closed.as_str())
            .is_some_and(|(stated, closed)| stated.eq_ignore_ascii_case(closed))
    });
    let has_gap = envelope
        .pointer("/data/session/gap")
        .is_some_and(|gap| !gap.is_null());
    says_closed && !has_gap
}

/// One image block for each frame file of a `frame get` answer whose bytes
/// match the item's SHA-256 and fit the inline limit; a text block naming the
/// evidence id for any other (ADR 0039 section 5).
fn frames(envelope: &Value) -> Vec<ContentBlock> {
    let data = envelope.get("data");
    let files = data
        .and_then(|data| data.get("files"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let items = data
        .and_then(|data| data.get("items"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    files
        .iter()
        .filter_map(|file| {
            let evidence = file.get("evidence_id")?.as_str()?;
            let expected = items
                .iter()
                .find(|item| item.get("evidence_id").and_then(Value::as_str) == Some(evidence))
                .and_then(|item| item.get("image"))
                .and_then(|image| image.get("sha256"))
                .and_then(Value::as_str);
            let attached = match (file.get("path").and_then(Value::as_str), expected) {
                (Some(path), Some(expected)) => attach(Path::new(path), expected),
                _ => Err(NotAttached::Unverified),
            };
            Some(attached.unwrap_or_else(|reason| ContentBlock::text(reason.note(evidence))))
        })
        .collect()
}

/// Why a frame was not attached.
#[derive(Clone, Copy, Debug)]
enum NotAttached {
    /// Larger than [`MAX_INLINE_IMAGE_BYTES`] (L-266).
    TooLarge,
    /// Missing, unreadable, or its bytes do not match the answer's SHA-256.
    Unverified,
}

impl NotAttached {
    fn note(self, evidence: &str) -> String {
        match self {
            Self::TooLarge => format!(
                "Frame {evidence} is not attached: it is larger than the 4 MiB inline image limit. \
                 It is in the session; a region of it can be cut with the VSift CLI's crop command."
            ),
            Self::Unverified => format!(
                "Frame {evidence} is not attached: its file could not be read and verified against \
                 the answer's SHA-256."
            ),
        }
    }
}

fn attach(path: &Path, expected_sha256: &str) -> Result<ContentBlock, NotAttached> {
    let size = std::fs::metadata(path)
        .map_err(|_| NotAttached::Unverified)?
        .len();
    if size > MAX_INLINE_IMAGE_BYTES {
        return Err(NotAttached::TooLarge);
    }
    let bytes = std::fs::read(path).map_err(|_| NotAttached::Unverified)?;
    if u64::try_from(bytes.len()).map_or(true, |read| read > MAX_INLINE_IMAGE_BYTES) {
        return Err(NotAttached::TooLarge);
    }
    let digest = Sha256::digest(&bytes);
    let mut actual = String::with_capacity(64);
    for byte in digest {
        // Writing into a `String` cannot fail.
        let _ = write!(actual, "{byte:02x}");
    }
    if actual != expected_sha256 {
        return Err(NotAttached::Unverified);
    }
    Ok(ContentBlock::image(
        base64::engine::general_purpose::STANDARD.encode(&bytes),
        "image/png",
    ))
}

#[cfg(test)]
mod tests;

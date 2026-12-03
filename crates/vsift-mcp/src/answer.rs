//! From a command's output to the MCP tool result (ADR 0039 sections 4 and 5).
//!
//! Every answer is a v1 operation envelope: the command's own, unchanged, or
//! one the server builds for a failure it finds itself. `complete` and
//! `partial` answers are results; `failed` and `cancelled` ones are tool
//! errors (`isError`), never protocol errors, so the assistant reads the code
//! and the remediation.

use std::{fmt::Write as _, path::Path};

use base64::Engine as _;
use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::Value;
use sha2::{Digest, Sha256};
use vsift::FailureCode;
use vsift_contract::OperationResponse;

use crate::{
    child::Finished,
    tools::{Refusal, ToolName},
};

/// The largest frame attached as an image (L-266). A larger one is named,
/// not attached.
pub(crate) const MAX_INLINE_IMAGE_BYTES: u64 = 4 * 1024 * 1024;

/// The tool result for a finished command.
pub(crate) fn finished(tool: ToolName, finished: Finished) -> CallToolResult {
    match finished {
        Finished::Exited { output } => match envelope(&output) {
            Some(envelope) => from_envelope(tool, envelope),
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

fn from_envelope(tool: ToolName, envelope: Value) -> CallToolResult {
    let mut content = vec![ContentBlock::text(envelope.to_string())];
    if tool.attaches_frames() && !is_error(&envelope) {
        content.extend(frames(&envelope));
    }
    let error = is_error(&envelope);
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

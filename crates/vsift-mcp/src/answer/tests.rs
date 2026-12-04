//! Unit tests of the answers (ADR 0039 sections 4 and 5).

use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{MAX_INLINE_IMAGE_BYTES, finished, refused};
use crate::{
    child::Finished,
    tools::{Refusal, ToolName},
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A folder of this test's own, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = std::env::temp_dir().join(format!(
            "vsift-mcp-answer-{name}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn exited(envelope: &Value) -> Result<Finished, Box<dyn std::error::Error>> {
    Ok(Finished::Exited {
        output: serde_json::to_vec(envelope)?,
    })
}

fn sha256(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut text = String::new();
    for byte in Sha256::digest(bytes) {
        // Writing into a `String` cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn frame_envelope(path: &str, sha: &str) -> Value {
    json!({
        "schema_version": "1",
        "command": "frame.get",
        "status": "complete",
        "operation_id": null,
        "warnings": [],
        "error": null,
        "coverage": null,
        "lifecycle": null,
        "data": {
            "files": [{"evidence_id": "evd_1", "media_type": "image/png", "path": path}],
            "items": [{"evidence_id": "evd_1", "image": {"sha256": sha, "media_type": "image/png"}}]
        }
    })
}

fn texts(result: &CallToolResult) -> Vec<String> {
    result
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text(text) => Some(text.text.clone()),
            _ => None,
        })
        .collect()
}

fn images(result: &CallToolResult) -> usize {
    result
        .content
        .iter()
        .filter(|block| matches!(block, ContentBlock::Image(_)))
        .count()
}

#[test]
fn a_complete_or_partial_envelope_is_a_result_and_a_failed_one_a_tool_error() -> TestResult {
    for (status, error) in [
        ("complete", false),
        ("partial", false),
        ("failed", true),
        ("cancelled", true),
    ] {
        let envelope = json!({"schema_version": "1", "command": "search", "status": status});
        let result = finished(ToolName::Search, exited(&envelope)?);
        assert_eq!(result.is_error, Some(error), "{status}");
        assert_eq!(result.structured_content.as_ref(), Some(&envelope));
        let text: Value = serde_json::from_str(texts(&result).first().ok_or("no text")?)?;
        assert_eq!(text, envelope);
    }
    Ok(())
}

#[test]
fn output_that_is_not_one_v1_envelope_is_an_internal_failure() -> TestResult {
    for output in [
        b"Usage: vsift [OPTIONS]".to_vec(),
        serde_json::to_vec(&json!({"schema_version": "2", "status": "complete"}))?,
    ] {
        let result = finished(ToolName::Search, Finished::Exited { output });
        assert_eq!(result.is_error, Some(true));
        let envelope = result.structured_content.ok_or("no envelope")?;
        assert_eq!(envelope["error"]["code"], "INTERNAL");
        assert_eq!(envelope["command"], "search");
        assert_eq!(envelope["schema_version"], "1");
    }
    Ok(())
}

#[test]
fn failures_the_server_finds_are_v1_envelopes_with_their_codes() -> TestResult {
    for (outcome, code) in [
        (Finished::NotStarted, "MISSING_CAPABILITY"),
        (Finished::OutputTooLarge, "INTERNAL"),
        (Finished::DeadlineExceeded, "DEADLINE_EXCEEDED"),
        (Finished::Cancelled, "CANCELLED"),
    ] {
        let result = finished(ToolName::JobStatus, outcome);
        assert_eq!(result.is_error, Some(true));
        let envelope = result.structured_content.ok_or("no envelope")?;
        assert_eq!(envelope["error"]["code"], code);
        assert_eq!(envelope["command"], "job.status");
    }
    let result = refused(ToolName::OpenRecording, Refusal::RelativePath);
    let envelope = result.structured_content.ok_or("no envelope")?;
    assert_eq!(envelope["error"]["code"], "INVALID_ARGUMENT");
    assert_eq!(envelope["command"], "ingest");
    let summary = envelope["error"]["remediation"][0]["summary"]
        .as_str()
        .ok_or("no remediation")?;
    assert!(summary.contains("absolute path"), "{summary}");
    Ok(())
}

#[test]
fn a_frame_whose_bytes_match_is_attached_and_one_that_differs_is_named() -> TestResult {
    let folder = Folder::new("frames")?;
    let path = folder.0.join("frame.png");
    let bytes = b"\x89PNG\r\n\x1a\nstand-in";
    fs::write(&path, bytes)?;
    let path = path.to_string_lossy().into_owned();

    let result = finished(
        ToolName::FrameGet,
        exited(&frame_envelope(&path, &sha256(bytes)))?,
    );
    assert_eq!(images(&result), 1);

    let result = finished(
        ToolName::FrameGet,
        exited(&frame_envelope(&path, &sha256(b"other")))?,
    );
    assert_eq!(images(&result), 0);
    assert!(
        texts(&result)
            .iter()
            .any(|text| text.contains("evd_1") && text.contains("could not be read and verified")),
        "{:?}",
        texts(&result)
    );

    // Another tool never attaches images.
    let result = finished(
        ToolName::Search,
        exited(&frame_envelope(&path, &sha256(bytes)))?,
    );
    assert_eq!(images(&result), 0);
    Ok(())
}

#[test]
fn a_frame_over_the_inline_limit_is_named_not_attached() -> TestResult {
    let folder = Folder::new("large")?;
    let path = folder.0.join("frame.png");
    let bytes = vec![0_u8; usize::try_from(MAX_INLINE_IMAGE_BYTES)? + 1];
    fs::write(&path, &bytes)?;
    let result = finished(
        ToolName::FrameGet,
        exited(&frame_envelope(&path.to_string_lossy(), &sha256(&bytes)))?,
    );
    assert_eq!(images(&result), 0);
    assert!(
        texts(&result)
            .iter()
            .any(|text| text.contains("evd_1") && text.contains("4 MiB")),
        "{:?}",
        texts(&result)
    );
    Ok(())
}

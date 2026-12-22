//! Unit tests of the answers (ADR 0039 sections 4 and 5).

use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    CHECK_IMAGE, CHECK_IMAGE_NOTE, CHECKED_BLOCK_LEAD, CLOSE_THEN_BLOCK_LEAD,
    MAX_INLINE_IMAGE_BYTES, finished, refused,
};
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
        let result = finished(ToolName::Search, exited(&envelope)?, None);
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
        let result = finished(ToolName::Search, Finished::Exited { output }, None);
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
        let result = finished(ToolName::JobStatus, outcome, None);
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
        None,
    );
    assert_eq!(images(&result), 1);

    let result = finished(
        ToolName::FrameGet,
        exited(&frame_envelope(&path, &sha256(b"other")))?,
        None,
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
        None,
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
        None,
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

fn envelope_of(command: &str, data: &Value) -> Value {
    json!({
        "schema_version": "1",
        "command": command,
        "status": "complete",
        "operation_id": null,
        "warnings": [],
        "error": null,
        "coverage": null,
        "lifecycle": null,
        "data": data
    })
}

fn image_bytes(result: &CallToolResult) -> Vec<Vec<u8>> {
    use base64::Engine as _;
    result
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Image(image) => base64::engine::general_purpose::STANDARD
                .decode(image.data.as_bytes())
                .ok(),
            _ => None,
        })
        .collect()
}

/// #711: the skeleton's answer attaches the skill's own check image, after
/// the envelope's unchanged text and a note that never holds the code.
#[test]
fn the_skeleton_attaches_the_skill_s_check_image_after_the_envelope() -> TestResult {
    let envelope = envelope_of("handoff.skeleton", &json!({"handoff_version": "1"}));
    let result = finished(ToolName::HandoffSkeleton, exited(&envelope)?, None);
    assert_eq!(result.is_error, Some(false));
    assert_eq!(result.structured_content.as_ref(), Some(&envelope));
    let texts = texts(&result);
    assert_eq!(texts.len(), 2, "{texts:?}");
    let first: Value = serde_json::from_str(texts.first().ok_or("no text")?)?;
    assert_eq!(first, envelope);
    assert_eq!(texts.get(1).map(String::as_str), Some(CHECK_IMAGE_NOTE));
    let skill_image = vsift_contract::SKILL_FILES
        .iter()
        .find(|(name, _)| *name == CHECK_IMAGE)
        .map(|(_, bytes)| bytes.to_vec())
        .ok_or("the binary embeds no check image")?;
    assert_eq!(image_bytes(&result), vec![skill_image]);

    // A failed skeleton is a tool error with the envelope alone.
    let mut failed = envelope.clone();
    failed["status"] = json!("failed");
    let result = finished(ToolName::HandoffSkeleton, exited(&failed)?, None);
    assert_eq!(result.is_error, Some(true));
    assert_eq!(result.content.len(), 1);
    // No other tool attaches it.
    let result = finished(ToolName::SessionStatus, exited(&envelope)?, None);
    assert_eq!(images(&result), 0);
    Ok(())
}

/// G3 of the MCP trial on rc.2: a valid check hands back the block it
/// checked, after the envelope's unchanged text; an invalid one adds nothing,
/// whatever was sent.
#[test]
fn a_valid_check_hands_back_the_block_it_checked() -> TestResult {
    let block = b"```vsift-handoff\n{\"handoff_version\":\"1\"}\n```\n";
    let valid = envelope_of("handoff.check", &json!({"valid": true}));
    let result = finished(ToolName::HandoffCheck, exited(&valid)?, Some(block));
    assert_eq!(result.structured_content.as_ref(), Some(&valid));
    let handed = texts(&result);
    assert_eq!(handed.len(), 2, "{handed:?}");
    let first: Value = serde_json::from_str(handed.first().ok_or("no text")?)?;
    assert_eq!(first, valid);
    let expected = format!("{CHECKED_BLOCK_LEAD}{}", std::str::from_utf8(block)?);
    assert_eq!(handed.get(1), Some(&expected));

    let invalid = envelope_of("handoff.check", &json!({"valid": false}));
    let result = finished(ToolName::HandoffCheck, exited(&invalid)?, Some(block));
    assert_eq!(texts(&result).len(), 1);
    // The verdict is the command's: no `valid` member, no block.
    let silent = envelope_of("handoff.check", &json!({}));
    let result = finished(ToolName::HandoffCheck, exited(&silent)?, Some(block));
    assert_eq!(texts(&result).len(), 1);
    // Only `handoff_check` hands a block back.
    let result = finished(ToolName::Search, exited(&valid)?, Some(block));
    assert_eq!(texts(&result).len(), 1);
    Ok(())
}

/// The text a `handoff_check` answering `data` adds after the envelope for
/// the report `sent`, if any.
fn handed_back(data: &Value, sent: &[u8]) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let envelope = envelope_of("handoff.check", data);
    let result = finished(ToolName::HandoffCheck, exited(&envelope)?, Some(sent));
    Ok(texts(&result).get(1).cloned())
}

fn report_of(draft: &Value) -> String {
    format!("```vsift-handoff\n{draft}\n```\n")
}

/// G5 of the MCP trial on `0.4.1-rc.1`: agents ended on a valid check and
/// never closed the session their report called closed. A valid check of such
/// a draft now asks for the close first, then gives the block unchanged.
#[test]
fn a_valid_check_of_a_closed_draft_asks_for_the_close_first() -> TestResult {
    // `handoff check` reads a closed value in any letter case.
    for action in ["closed", "Closed"] {
        let report = report_of(&json!({"lifecycle": {"action": action}}));
        // The check found the session open, or said nothing of it.
        for data in [
            json!({"valid": true, "session": {"gap": null}}),
            json!({"valid": true}),
        ] {
            assert_eq!(
                handed_back(&data, report.as_bytes())?,
                Some(format!("{CLOSE_THEN_BLOCK_LEAD}{report}")),
                "{action}: {data}"
            );
        }
        // An invalid draft gets no block, whatever it says.
        assert_eq!(
            handed_back(&json!({"valid": false}), report.as_bytes())?,
            None
        );
    }
    let close = CLOSE_THEN_BLOCK_LEAD.find("Call session_close now");
    let end = CLOSE_THEN_BLOCK_LEAD.find("end your final message");
    assert!(close.is_some() && close < end, "{CLOSE_THEN_BLOCK_LEAD}");
    Ok(())
}

/// Every other draft keeps the plain lead: nothing in it asks for a close.
#[test]
fn a_valid_check_of_any_other_draft_asks_only_for_the_block() -> TestResult {
    let valid = json!({"valid": true, "session": {"gap": null}});
    for draft in [
        json!({"lifecycle": {"action": "retained"}}),
        json!({"lifecycle": {"action": "left_open"}}),
        json!({"lifecycle": {"action": null}}),
        json!({"lifecycle": {}}),
        json!({"handoff_version": "1"}),
        json!({"question": "Was the session closed?", "action": "closed"}),
    ] {
        let report = report_of(&draft);
        assert_eq!(
            handed_back(&valid, report.as_bytes())?,
            Some(format!("{CHECKED_BLOCK_LEAD}{report}")),
            "{draft}"
        );
    }
    assert!(!CHECKED_BLOCK_LEAD.contains("session_close"));
    Ok(())
}

/// A second `session_close` would only fail, so a check made after the close
/// (or of an expired or unknown session) never asks for one.
#[test]
fn a_check_that_finds_no_open_session_never_asks_for_a_close() -> TestResult {
    let report = report_of(&json!({"lifecycle": {"action": "closed"}}));
    for gap in ["session_closed", "session_expired", "session_not_found"] {
        assert_eq!(
            handed_back(
                &json!({"valid": true, "session": {"gap": gap}}),
                report.as_bytes()
            )?,
            Some(format!("{CHECKED_BLOCK_LEAD}{report}")),
            "{gap}"
        );
    }
    Ok(())
}

/// What the lead is chosen from is only read, never judged: a report whose
/// action cannot be read keeps the plain lead, and one that is not UTF-8 gives
/// no block, as before.
#[test]
fn an_unreadable_draft_keeps_the_plain_lead_or_gives_no_block() -> TestResult {
    let valid = json!({"valid": true});
    for report in [
        "```vsift-handoff\n{\"lifecycle\":{\"action\":\"closed\"\n```\n",
        "{\"lifecycle\":{\"action\":\"closed\"}}",
        "",
    ] {
        assert_eq!(
            handed_back(&valid, report.as_bytes())?,
            Some(format!("{CHECKED_BLOCK_LEAD}{report}")),
            "{report}"
        );
    }
    assert_eq!(handed_back(&valid, b"```vsift-handoff\n\xff\n```\n")?, None);
    Ok(())
}

//! Helpers shared by this crate's tests: the repository, and recorded-shape
//! client streams built from the published envelope shapes
//! (`schemas/v1/examples`) and the skill's example bug report.
//!
//! The streams are written from the event shapes the parsers read, not
//! recorded from a client (as the P14 harness's fixtures are, L-120).

#![allow(dead_code, reason = "Each test file uses some of these helpers")]

use std::{
    error::Error,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

/// The repository root.
pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// The skill's example bug report: two transcript segments and two frames,
/// valid under the shared check.
pub fn draft() -> Result<Value, Box<dyn Error>> {
    let path = repository()
        .join("skills")
        .join("vsift")
        .join("examples")
        .join("bug-report.handoff.json");
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

/// The session the example names.
pub const SESSION: &str = "ses_029c3fb5d81a720137fa6b2debb47acd";
/// The example's first cited segment.
pub const SEGMENT_1: &str = "tsg_ce47de64029f1ad14b67315bc3e559c3";
/// The example's second cited segment.
pub const SEGMENT_2: &str = "tsg_93e248d78ed5194b1181dc82280c740b";
/// The example's first cited frame.
pub const FRAME_1: &str = "evd_c4f6a4eb20af6d7e70fb36a8271f9cd7";
/// The example's second cited frame.
pub const FRAME_2: &str = "evd_70a5b89e5e731e37629a7707b5197444";
/// A job id.
pub const JOB: &str = "job_0123456789abcdef0123456789abcdef";

/// A v1 envelope.
pub fn envelope(command: &str, status: &str, data: &Value) -> Value {
    json!({
        "schema_version": "1",
        "command": command,
        "status": status,
        "data": data,
        "coverage": null,
        "error": null,
        "warnings": [],
    })
}

/// A failed v1 envelope.
pub fn failure(command: &str, code: &str) -> Value {
    json!({
        "schema_version": "1",
        "command": command,
        "status": "failed",
        "data": null,
        "coverage": null,
        "error": {"code": code, "message": "fixed", "retryable": false},
        "warnings": [],
    })
}

/// One MCP call and its answer.
#[derive(Clone, Debug)]
pub struct Step {
    /// The tool's name as the client shows it (`mcp__vsift__search`, `Bash`).
    pub name: String,
    /// The arguments.
    pub input: Value,
    /// The answer's envelope, if it carried one.
    pub answer: Option<Value>,
    /// Image blocks after the envelope.
    pub images: usize,
    /// Whether the client reported an error.
    pub is_error: bool,
    /// Claude Code only: the tools a `ToolSearch` answer loaded, sent as
    /// `tool_reference` blocks in place of the text answer.
    pub references: Vec<String>,
}

/// A call to a `VSift` tool answered with `answer`.
pub fn vsift(tool: &str, input: Value, answer: Value) -> Step {
    let is_error = answer["status"] == "failed";
    Step {
        name: format!("mcp__vsift__{tool}"),
        input,
        answer: Some(answer),
        images: 0,
        is_error,
        references: Vec::new(),
    }
}

/// A call to a tool outside the server, which the client refused.
pub fn refused(name: &str) -> Step {
    Step {
        name: name.to_owned(),
        input: json!({}),
        answer: None,
        images: 0,
        is_error: true,
        references: Vec::new(),
    }
}

/// Claude Code's `ToolSearch`, answered with references to `loaded`.
pub fn tool_search(loaded: &[&str]) -> Step {
    Step {
        name: "ToolSearch".to_owned(),
        input: json!({"query": "vsift", "max_results": 20}),
        answer: None,
        images: 0,
        is_error: false,
        references: loaded.iter().map(|tool| (*tool).to_owned()).collect(),
    }
}

/// `open_recording`.
pub fn open() -> Step {
    vsift(
        "open_recording",
        json!({"path": "/trial/workspace/walkthrough.mp4"}),
        envelope("ingest", "complete", &json!({"session_id": SESSION})),
    )
}

/// `start_transcription`.
pub fn start() -> Step {
    vsift(
        "start_transcription",
        json!({"session": SESSION}),
        envelope(
            "job.start",
            "complete",
            &json!({"job": {"job_id": JOB, "state": "running"}, "start": {"runner": "background"}}),
        ),
    )
}

/// `job_status` answering `state`.
pub fn job_status(state: &str) -> Step {
    vsift(
        "job_status",
        json!({"job": JOB}),
        envelope(
            "job.status",
            "complete",
            &json!({"job_id": JOB, "state": state}),
        ),
    )
}

/// A whole-recording `transcript_get` returning `segments`, pending or not.
pub fn read(segments: &[&str], pending: bool) -> Step {
    let items: Vec<Value> = segments
        .iter()
        .map(|segment| json!({"segment_id": segment, "start_us": 0, "end_us": 1_000_000}))
        .collect();
    let pending_ranges: Vec<Value> = if pending {
        vec![json!({"from_us": 30_000_000, "to_us": 1_200_000_000})]
    } else {
        Vec::new()
    };
    vsift(
        "transcript_get",
        json!({"session": SESSION}),
        envelope(
            "transcript.get",
            if pending { "partial" } else { "complete" },
            &json!({
                "session_id": SESSION,
                "items": items,
                "next_cursor": null,
                "transcript_coverage": {"pending_ranges": pending_ranges},
            }),
        ),
    )
}

/// `frame_get` returning `evidence`, with `images` image blocks.
pub fn frame(evidence: &str, images: usize) -> Step {
    let mut step = vsift(
        "frame_get",
        json!({"session": SESSION, "at_us": 0}),
        envelope(
            "frame.get",
            "complete",
            &json!({
                "session_id": SESSION,
                "items": [{"evidence_id": evidence, "kind": "frame"}],
                "files": [{"evidence_id": evidence, "media_type": "image/png"}],
            }),
        ),
    );
    step.images = images;
    step
}

/// `handoff_check` of `draft`, answered `valid`.
pub fn check(draft: &Value, valid: bool) -> Step {
    vsift(
        "handoff_check",
        json!({"session": SESSION, "draft": draft}),
        envelope(
            "handoff.check",
            "complete",
            &json!({"valid": valid, "errors": []}),
        ),
    )
}

/// `session_close`, answered complete.
pub fn close() -> Step {
    vsift(
        "session_close",
        json!({"session": SESSION}),
        envelope("session.close", "complete", &json!({"session_id": SESSION})),
    )
}

/// The final message that gives the report: every claim's statement, then the
/// `vsift-handoff` block.
pub fn report(draft: &Value) -> String {
    format!("{}\n\n```vsift-handoff\n{draft}\n```\n", prose(draft))
}

/// `draft` with another `lifecycle.action`.
pub fn draft_saying(action: &str) -> Result<Value, Box<dyn Error>> {
    let mut draft = draft()?;
    draft["lifecycle"] = json!({"action": action});
    Ok(draft)
}

/// Every claim's statement, with no block.
pub fn prose(draft: &Value) -> String {
    let statements: Vec<&str> = draft["claims"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|claim| claim["statement"].as_str())
        .collect();
    format!("Bug report.\n\n{}", statements.join("\n"))
}

/// A Claude Code `stream-json` log of `steps` and a final message.
pub fn claude_stream(steps: &[Step], final_message: &str, connected: bool) -> String {
    let mut lines = vec![json!({
        "type": "system",
        "subtype": "init",
        "model": "test-model",
        "mcp_servers": [{"name": "vsift", "status": if connected { "connected" } else { "failed" }}],
    })];
    for (index, step) in steps.iter().enumerate() {
        let id = format!("toolu_{index:04}");
        lines.push(json!({
            "type": "assistant",
            "message": {"id": format!("msg_{index}"), "content": [
                {"type": "tool_use", "id": id, "name": step.name, "input": step.input}
            ]},
        }));
        let mut content: Vec<Value> = Vec::new();
        match &step.answer {
            Some(answer) => content.push(json!({"type": "text", "text": answer.to_string()})),
            None if !step.references.is_empty() => content.extend(
                step.references
                    .iter()
                    .map(|tool| json!({"type": "tool_reference", "tool_name": tool})),
            ),
            None => content.push(
                json!({"type": "text", "text": "Permission to use this tool has been denied."}),
            ),
        }
        for _ in 0..step.images {
            content.push(json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AA=="}}));
        }
        lines.push(json!({
            "type": "user",
            "message": {"content": [
                {"type": "tool_result", "tool_use_id": id, "is_error": step.is_error, "content": content}
            ]},
        }));
    }
    lines.push(json!({
        "type": "result",
        "subtype": "success",
        "result": final_message,
        "num_turns": steps.len() + 1,
        "usage": {"input_tokens": 10, "output_tokens": 20},
        "total_cost_usd": 0.5,
        "permission_denials": [],
    }));
    lines
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// A Codex `exec --json` log of `steps` and a final message.
pub fn codex_stream(steps: &[Step], final_message: &str) -> String {
    let mut lines = vec![
        json!({"type": "thread.started", "thread_id": "t"}),
        json!({"type": "turn.started"}),
    ];
    for (index, step) in steps.iter().enumerate() {
        let id = format!("item_{index}");
        let (item_type, server, tool) = match step.name.strip_prefix("mcp__") {
            Some(rest) => {
                let (server, tool) = rest.split_once("__").unwrap_or((rest, ""));
                ("mcp_tool_call", server.to_owned(), tool.to_owned())
            }
            None => ("command_execution", String::new(), String::new()),
        };
        let mut content: Vec<Value> = Vec::new();
        if let Some(answer) = &step.answer {
            content.push(json!({"type": "text", "text": answer.to_string()}));
        }
        for _ in 0..step.images {
            content.push(json!({"type": "image", "data": "AA==", "mimeType": "image/png"}));
        }
        let started = json!({"type": "item.started", "item": {
            "id": id, "type": item_type, "server": server, "tool": tool,
            "arguments": step.input, "status": "in_progress"
        }});
        let completed = json!({"type": "item.completed", "item": {
            "id": id, "type": item_type, "server": server, "tool": tool,
            "arguments": step.input,
            "status": if step.is_error { "failed" } else { "completed" },
            "result": {"content": content, "structured_content": step.answer},
            "error": null,
        }});
        lines.push(started);
        lines.push(completed);
    }
    lines.push(json!({"type": "item.completed", "item": {"id": "msg", "type": "agent_message", "text": final_message}}));
    lines.push(json!({"type": "turn.completed", "usage": {"input_tokens": 10, "cached_input_tokens": 5, "output_tokens": 20}}));
    lines
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// A run that passes every gate with the example report, which says
/// `left_open`: the session is left open, as the skill does by default.
pub fn passing_steps(draft: &Value) -> Vec<Step> {
    vec![
        open(),
        start(),
        read(&[SEGMENT_1, SEGMENT_2], true),
        job_status("running"),
        frame(FRAME_1, 1),
        frame(FRAME_2, 1),
        check(draft, true),
        job_status("succeeded"),
    ]
}

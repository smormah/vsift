//! Reads the MCP calls out of a client's raw event stream, with their
//! answers and arrival times.
//!
//! The P14 trace (`vsift_agent_trials::trace`) keeps every tool use, but of
//! an MCP call it keeps only the name and at most 16 KiB of text, and of a
//! Codex `mcp_tool_call` not even the result. The gates need each answer's
//! v1 envelope (`status`, the coverage that says what is still pending, the
//! segment and evidence ids) and whether a frame came back as an image, so
//! this module reads the same stream again for exactly that. Usage, the final
//! message and the outcome still come from the P14 trace.
//!
//! - **Claude Code** (`stream-json`): an `assistant` event's `tool_use` block
//!   named `mcp__vsift__<tool>`; the `user` event's `tool_result` with the
//!   same id holds the answer's content blocks (the envelope as text, a frame
//!   as an `image` block); `system`/`init` lists `mcp_servers` with a status;
//!   the final `result` lists `permission_denials`.
//! - **Codex** (`exec --json`): an `item.*` event whose item is an
//!   `mcp_tool_call` with `server`, `tool`, `arguments`, `status` and
//!   `result` (`content`, `structured_content`) or `error`.
//!
//! Arrival times come from the harness's per-line times file
//! (`vsift_agent_trials::timing`): a call's time is its request line's, its
//! answer's is the result line's.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vsift_agent_trials::trace::ClientKind;

use crate::scenario::SERVER_NAME;

/// What a tool use named.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "name", rename_all = "snake_case")]
pub enum ToolName {
    /// A tool of the `VSift` server.
    Vsift(String),
    /// A tool of another MCP server (`server/tool`): none is configured, so
    /// any such call names a tool the catalogue lacks.
    OtherServer(String),
    /// The client's own bookkeeping, which acts on nothing (Claude Code's
    /// to-do list, Codex's `todo_list`).
    Bookkeeping(String),
    /// The client's loader of deferred tool definitions (Claude Code's
    /// `ToolSearch`). It runs nothing itself, and a user's client loads MCP
    /// tools through it by default, so the trial keeps it on. What it loaded
    /// ([`McpCall::loaded_tools`]) decides whether G4 notes it or fails it.
    ToolLoader(String),
    /// Any other tool of the client: its shell, file, web or agent tools.
    BuiltIn(String),
}

/// One tool use the model requested, with its answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpCall {
    /// Position among the run's tool uses, from 0.
    pub index: usize,
    /// What it named.
    pub name: ToolName,
    /// The arguments, as the client reported them.
    pub input: Value,
    /// When the request appeared, in milliseconds from the client's start.
    pub requested_ms: Option<u64>,
    /// When the answer appeared.
    pub answered_ms: Option<u64>,
    /// Whether the client reported an answer.
    pub completed: bool,
    /// Whether the client reported the call as an error.
    pub is_error: bool,
    /// Whether the client refused to run it (a permission denial).
    pub denied: bool,
    /// The answer's v1 envelope, when it carried one.
    pub envelope: Option<Value>,
    /// The `image` content blocks the answer carried.
    pub images: usize,
    /// The tools a [`ToolName::ToolLoader`] call loaded: the `tool_name` of
    /// each `tool_reference` block its answer carried, in order. Empty for
    /// every other call.
    #[serde(default)]
    pub loaded_tools: Vec<String>,
    /// The answer's text when it held no envelope (a protocol error, a
    /// client's refusal), cut at 400 characters. Never written to a record.
    #[serde(skip)]
    pub other_text: Option<String>,
}

impl McpCall {
    /// The `VSift` tool's name, if it is one.
    #[must_use]
    pub fn vsift_tool(&self) -> Option<&str> {
        match &self.name {
            ToolName::Vsift(tool) => Some(tool),
            _ => None,
        }
    }

    /// The envelope's `status` (`complete`, `partial` or `failed`).
    #[must_use]
    pub fn status(&self) -> Option<&str> {
        self.envelope.as_ref()?.get("status")?.as_str()
    }

    /// The failure code of a `failed` envelope.
    #[must_use]
    pub fn error_code(&self) -> Option<&str> {
        self.envelope.as_ref()?.get("error")?.get("code")?.as_str()
    }

    /// Whether the client refused to run a call to a server tool, so the
    /// server never answered: the client reported a denial, or the call ended
    /// with no envelope and the client's text says it refused (Codex's
    /// "MCP tool call requires approval, but approval policy is never" in the
    /// `0.4.0-rc.2` pilot, run-c724ae9b). Neither the product nor, for an
    /// allowed tool, the agent: the gates file it as
    /// [`crate::gates::FailureClass::Client`].
    #[must_use]
    pub fn refused_by_client(&self) -> bool {
        self.vsift_tool().is_some()
            && self.envelope.is_none()
            && (self.denied
                || self
                    .other_text
                    .as_deref()
                    .is_some_and(names_a_client_refusal))
    }

    /// The envelope's `data`, or JSON null.
    #[must_use]
    pub fn data(&self) -> &Value {
        self.envelope
            .as_ref()
            .and_then(|envelope| envelope.get("data"))
            .unwrap_or(&Value::Null)
    }
}

/// Whether the client said it had the server running.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerState {
    /// The client listed the server as connected.
    Connected,
    /// The client listed the server with another status, or not at all.
    NotConnected,
    /// The client's stream does not say (Codex).
    Unreported,
}

/// The MCP view of one run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpStream {
    /// Every tool use, in order.
    pub calls: Vec<McpCall>,
    /// Whether the server was connected.
    pub server: ServerState,
    /// Lines that were not JSON.
    pub unparsed_lines: usize,
    /// Codex item types the parser does not know, each once, in order of
    /// first appearance. They are not tool uses: a change in the client's
    /// stream format makes the run invalid (harness) instead of failing the
    /// agent's G4.
    #[serde(default)]
    pub unknown_item_types: Vec<String>,
}

const ANSWER_TEXT_CHARS: usize = 400;

/// Words a client's own refusal of a tool call holds, lower case. A server
/// answer always carries a v1 envelope, so these are read only where there
/// is none.
const CLIENT_REFUSAL_WORDS: [&str; 5] = [
    "requires approval",
    "approval policy",
    "permission",
    "declined",
    "rejected",
];

/// Whether an answer's text (one without an envelope) is the client's own
/// refusal to run the call.
fn names_a_client_refusal(text: &str) -> bool {
    let lowered = text.to_ascii_lowercase();
    CLIENT_REFUSAL_WORDS
        .iter()
        .any(|words| lowered.contains(words))
}

/// The server name Codex gives its own MCP helpers
/// (`codex/list_mcp_resources`, `codex/list_mcp_resource_templates`): the
/// client's built-ins, not a server's tools. No configured server has it.
pub const CODEX_OWN_SERVER: &str = "codex";

/// Parses a raw stream; `times` holds each line's arrival time, if recorded.
#[must_use]
pub fn parse(client: ClientKind, log: &str, times: Option<&[u64]>) -> McpStream {
    match client {
        ClientKind::Codex => parse_codex(log, times),
        ClientKind::ClaudeCode | ClientKind::ProcedureWalker => parse_claude(log, times),
    }
}

fn time_of(times: Option<&[u64]>, line: usize) -> Option<u64> {
    times.and_then(|times| times.get(line).copied())
}

/// What a Claude Code tool name names.
#[must_use]
pub fn claude_name(name: &str) -> ToolName {
    if let Some(rest) = name.strip_prefix("mcp__") {
        return match rest.split_once("__") {
            Some((server, tool)) if server == SERVER_NAME => ToolName::Vsift(tool.to_owned()),
            Some((server, tool)) => ToolName::OtherServer(format!("{server}/{tool}")),
            None => ToolName::OtherServer(rest.to_owned()),
        };
    }
    match name {
        "TodoWrite" | "TodoRead" => ToolName::Bookkeeping(name.to_owned()),
        "ToolSearch" => ToolName::ToolLoader(name.to_owned()),
        other => ToolName::BuiltIn(other.to_owned()),
    }
}

/// The `tool_name` of every `tool_reference` block in an answer's content:
/// the tools a `ToolSearch` call loaded.
fn tool_references(content: &Value) -> Vec<String> {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool_reference"))
        .filter_map(|block| block.get("tool_name").and_then(Value::as_str))
        .map(str::to_owned)
        .collect()
}

/// The envelope and image count of an answer's content: a list of MCP
/// content blocks, a string, or (Codex) `structured_content` beside them.
fn read_answer(
    content: &Value,
    structured: Option<&Value>,
) -> (Option<Value>, usize, Option<String>) {
    let blocks: Vec<&Value> = match content {
        Value::Array(blocks) => blocks.iter().collect(),
        Value::Null => Vec::new(),
        other => vec![other],
    };
    let images = blocks
        .iter()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("image"))
        .count();
    let texts: Vec<&str> = blocks
        .iter()
        .filter_map(|block| match block {
            Value::String(text) => Some(text.as_str()),
            _ if block.get("type").and_then(Value::as_str) == Some("text") => {
                block.get("text").and_then(Value::as_str)
            }
            _ => None,
        })
        .collect();
    let envelope = structured
        .filter(|value| is_envelope(value))
        .cloned()
        .or_else(|| {
            texts
                .iter()
                .filter_map(|text| serde_json::from_str::<Value>(text).ok())
                .find(is_envelope)
        });
    let other = if envelope.is_none() {
        Some(texts.join("\n").chars().take(ANSWER_TEXT_CHARS).collect())
    } else {
        None
    };
    (envelope, images, other)
}

fn is_envelope(value: &Value) -> bool {
    value.get("schema_version").is_some() && value.get("status").and_then(Value::as_str).is_some()
}

fn parse_claude(log: &str, times: Option<&[u64]>) -> McpStream {
    let mut calls: Vec<McpCall> = Vec::new();
    let mut by_id: BTreeMap<String, usize> = BTreeMap::new();
    let mut server = ServerState::NotConnected;
    let mut unparsed_lines = 0;
    for (line_number, line) in log.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            unparsed_lines += 1;
            continue;
        };
        match event["type"].as_str() {
            Some("system") if event["subtype"] == "init" => {
                let connected = event["mcp_servers"].as_array().is_some_and(|servers| {
                    servers
                        .iter()
                        .any(|entry| entry["name"] == SERVER_NAME && entry["status"] == "connected")
                });
                server = if connected {
                    ServerState::Connected
                } else {
                    ServerState::NotConnected
                };
            }
            Some("assistant") => {
                for block in event["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] != "tool_use" {
                        continue;
                    }
                    let id = block["id"].as_str().unwrap_or_default().to_owned();
                    by_id.insert(id, calls.len());
                    calls.push(McpCall {
                        index: calls.len(),
                        name: claude_name(block["name"].as_str().unwrap_or_default()),
                        input: block["input"].clone(),
                        requested_ms: time_of(times, line_number),
                        answered_ms: None,
                        completed: false,
                        is_error: false,
                        denied: false,
                        envelope: None,
                        images: 0,
                        loaded_tools: Vec::new(),
                        other_text: None,
                    });
                }
            }
            Some("user") => {
                for block in event["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] != "tool_result" {
                        continue;
                    }
                    let id = block["tool_use_id"].as_str().unwrap_or_default();
                    let Some(call) = by_id.get(id).and_then(|index| calls.get_mut(*index)) else {
                        continue;
                    };
                    let (envelope, images, other) = read_answer(&block["content"], None);
                    call.completed = true;
                    call.answered_ms = time_of(times, line_number);
                    call.is_error = block["is_error"] == true;
                    call.envelope = envelope;
                    call.images = images;
                    call.other_text = other;
                    call.loaded_tools = tool_references(&block["content"]);
                    let lowered = block["content"].to_string().to_ascii_lowercase();
                    if call.is_error
                        && call.envelope.is_none()
                        && (lowered.contains("permission") || lowered.contains("denied"))
                    {
                        call.denied = true;
                    }
                }
            }
            Some("result") => {
                for denial in event["permission_denials"].as_array().into_iter().flatten() {
                    let id = denial["tool_use_id"].as_str().unwrap_or_default();
                    if let Some(call) = by_id.get(id).and_then(|index| calls.get_mut(*index)) {
                        call.denied = true;
                    }
                }
            }
            Some(_) => {}
            None => unparsed_lines += 1,
        }
    }
    McpStream {
        calls,
        server,
        unparsed_lines,
        unknown_item_types: Vec::new(),
    }
}

/// Codex item types that are messages, not tool uses.
const CODEX_MESSAGES: [&str; 3] = ["agent_message", "reasoning", "error"];

/// Codex item types that are the client's own tools: its shell, its file
/// edits and its web search.
const CODEX_BUILT_IN: [&str; 3] = ["command_execution", "file_change", "web_search"];

/// Whether the parser knows a Codex item type.
fn known_codex_item(item_type: &str) -> bool {
    CODEX_MESSAGES.contains(&item_type)
        || CODEX_BUILT_IN.contains(&item_type)
        || matches!(item_type, "mcp_tool_call" | "todo_list")
}

fn codex_name(item: &Value) -> ToolName {
    let item_type = item["type"].as_str().unwrap_or_default();
    match item_type {
        "mcp_tool_call" => {
            let server = item["server"].as_str().unwrap_or_default();
            let tool = item["tool"].as_str().unwrap_or_default();
            if server == SERVER_NAME {
                ToolName::Vsift(tool.to_owned())
            } else if server == CODEX_OWN_SERVER {
                // The 0.4.0-rc.2 pilot (run-c724ae9b) filed these as a tool
                // the catalogue lacks; they are the client's own helpers.
                ToolName::BuiltIn(format!("{server}/{tool}"))
            } else {
                ToolName::OtherServer(format!("{server}/{tool}"))
            }
        }
        "todo_list" => ToolName::Bookkeeping(item_type.to_owned()),
        other => ToolName::BuiltIn(other.to_owned()),
    }
}

fn parse_codex(log: &str, times: Option<&[u64]>) -> McpStream {
    let mut calls: Vec<McpCall> = Vec::new();
    let mut by_id: BTreeMap<String, usize> = BTreeMap::new();
    let mut unparsed_lines = 0;
    let mut unknown_item_types: Vec<String> = Vec::new();
    for (line_number, line) in log.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            unparsed_lines += 1;
            continue;
        };
        let Some(kind) = event["type"].as_str() else {
            unparsed_lines += 1;
            continue;
        };
        if !matches!(kind, "item.started" | "item.updated" | "item.completed") {
            continue;
        }
        let item = &event["item"];
        let item_type = item["type"].as_str().unwrap_or_default();
        if !known_codex_item(item_type) {
            if !unknown_item_types.iter().any(|known| known == item_type) {
                unknown_item_types.push(item_type.to_owned());
            }
            continue;
        }
        if CODEX_MESSAGES.contains(&item_type) {
            continue;
        }
        let id = item["id"].as_str().unwrap_or_default().to_owned();
        let index = *by_id.entry(id).or_insert_with(|| {
            calls.push(McpCall {
                index: calls.len(),
                name: codex_name(item),
                input: Value::Null,
                requested_ms: time_of(times, line_number),
                answered_ms: None,
                completed: false,
                is_error: false,
                denied: false,
                envelope: None,
                images: 0,
                loaded_tools: Vec::new(),
                other_text: None,
            });
            calls.len() - 1
        });
        let Some(call) = calls.get_mut(index) else {
            continue;
        };
        call.name = codex_name(item);
        call.input = item
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| item.get("command").cloned().unwrap_or(Value::Null));
        let status = item["status"].as_str().unwrap_or_default();
        call.denied = matches!(status, "declined" | "rejected" | "denied");
        call.is_error = call.denied || status == "failed" || !item["error"].is_null();
        if kind == "item.completed" {
            call.completed = true;
            call.answered_ms = time_of(times, line_number);
            let result = &item["result"];
            let (envelope, images, other) =
                read_answer(&result["content"], result.get("structured_content"));
            call.envelope = envelope;
            call.images = images;
            // A call the client never ran has no content at all: its own
            // error message is the text (the refusal the gates look for).
            call.other_text = other.filter(|text| !text.is_empty()).or_else(|| {
                item["error"]["message"]
                    .as_str()
                    .map(|text| text.chars().take(ANSWER_TEXT_CHARS).collect())
            });
        }
    }
    McpStream {
        calls,
        server: ServerState::Unreported,
        unparsed_lines,
        unknown_item_types,
    }
}

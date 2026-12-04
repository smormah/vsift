//! The thin MCP server of `vsift mcp` ([ADR 0039](../../docs/decisions/0039-a-thin-mcp-server.md)).
//!
//! A host beside the CLI: it serves one MCP client over the standard streams,
//! and each tool call runs one CLI command (this same executable, by its own
//! path, with an explicit argument list and `--json`) and returns that
//! command's v1 envelope unchanged. So an MCP answer is the CLI's answer by
//! construction, and the server holds no engine state, session or lock
//! between calls. Why a process a call, rather than the engine in this
//! process, is decision D1 of the ADR.
//!
//! The tool set is closed ([`ToolName`]) and follows the skill's command
//! policy: no `never` command, nothing that installs or downloads, and no
//! deletion but `session_close` of the assistant's own session.

#![forbid(unsafe_code)]

mod answer;
mod child;
mod server;
mod tools;

pub use server::{INSTRUCTIONS, McpHost, McpServeError, serve};
pub use tools::ToolName;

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
//! policy: no `never` command, nothing that installs or downloads, and
//! nothing that deletes: `session_close` ends the assistant's own session
//! and leaves its files for the person's `vsift session clean`.

#![forbid(unsafe_code)]

mod answer;
mod child;
mod server;
mod tools;

pub use server::{INSTRUCTIONS, McpHost, McpServeError, serve};
pub use tools::ToolName;

/// Every text the server writes itself rather than passing on from a
/// command: the instructions, each tool's description and input schema, the
/// fixed remediations of the failures it finds, and the notes it adds beside
/// an envelope. A guard holds all of it to rules that apply to everything the
/// server says, such as never holding the skill's image check code (#711):
/// an assistant must read that from the check image's pixels.
#[must_use]
pub fn own_texts() -> Vec<String> {
    let mut texts = vec![INSTRUCTIONS.to_owned()];
    for tool in ToolName::ALL {
        texts.push(tool.description().to_owned());
        texts.push(serde_json::Value::Object(tool.input_schema()).to_string());
    }
    texts.extend(
        tools::Refusal::ALL
            .into_iter()
            .map(|refusal| refusal.remediation().to_owned()),
    );
    texts.extend(answer::fixed_texts());
    texts
}

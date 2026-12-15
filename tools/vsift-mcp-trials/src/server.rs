//! How each client is given the `VSift` MCP server, and nothing else.
//!
//! **The arguments are the P14 arguments plus a suffix.** [`with_server`]
//! takes the list `vsift_agent_trials::run::client_arguments` builds,
//! unchanged, and adds only the server:
//!
//! - Claude Code keeps `--strict-mcp-config` (so no user, project or plugin
//!   server is loaded) and gains `--tools ""` ([`CLAUDE_NO_BUILT_IN_TOOLS`]:
//!   the client offers the model none of its built-in tools, so the only
//!   tools it has are the server's) and `--mcp-config
//!   <harness>/mcp-config.json`, a
//!   file that names one stdio server, [`SERVER_NAME`]. Its command is the
//!   **absolute path of the native executable** `install` verified, never
//!   npm's `.cmd` shim, which some clients cannot start without a shell
//!   (`docs/agents/mcp.md`); its argument is `mcp`; its environment is the
//!   trial's per-user base, written out so the server finds the trial's
//!   session root whatever the client passes to its servers.
//! - Codex keeps `--ignore-user-config` and gains, before the prompt,
//!   `-c mcp_servers.vsift.command=...`, `-c mcp_servers.vsift.args=["mcp"]`
//!   and `-c mcp_servers.vsift.env={...}`: Codex hands a server only a few
//!   variables of its own environment unless told.
//!
//! The project settings Claude Code reads ([`CLAUDE_MCP_SETTINGS`]) allow
//! only the server's allowed tools, and deny the built-ins by name as a
//! second line should `--tools` ever offer one. Codex has no per-tool
//! allow list in this configuration, so for it the grader alone enforces G4
//! from the event stream, as P14 enforces the command policy on both clients (ADR 0022
//! decision 7).

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};
use vsift_agent_trials::{
    TrialError, error::read_json, layout::TrialLayout, skill::file_digest, trace::ClientKind,
};

pub use crate::scenario::SERVER_NAME;

/// The committed Claude Code settings of an MCP trial, relative to the
/// repository.
pub const CLAUDE_MCP_SETTINGS: &str = "tools/vsift-mcp-trials/claude-mcp-trial-settings.json";

/// Claude Code's own way of limiting its tool set: `--tools ""` offers the
/// model **no built-in tool** (Claude Code 2.1.284's help: `Use "" to disable
/// all tools`), so the model is offered only the MCP servers' tools.
///
/// *Why not a longer deny list:* a deny rule refuses a tool only when the
/// tool asks for permission, and some built-ins never ask. In the
/// `0.4.0-rc.2` trial `ScheduleWakeup`, on no deny list and needing no
/// permission, ran (run-09f329dc). An allowlist of the tool set cannot miss
/// a built-in that a later client version adds.
pub const CLAUDE_NO_BUILT_IN_TOOLS: [&str; 2] = ["--tools", ""];

/// The Claude Code server configuration file, below the trial's harness
/// folder (outside the workspace the agent works in).
pub const CLAUDE_MCP_CONFIG: &str = "mcp-config.json";

/// How the client starts the server.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServerLaunch {
    /// The `vsift` executable (absolute).
    pub command: PathBuf,
    /// The variables the server gets, in order.
    pub environment: Vec<(String, String)>,
}

impl ServerLaunch {
    /// The server of one trial: the trial's `vsift` and its per-user base.
    ///
    /// # Errors
    ///
    /// [`TrialError::Refused`] when the executable is not absolute, or a
    /// path is not valid Unicode or holds a character neither client's
    /// configuration can carry unescaped (a quote, a control character).
    pub fn for_trial(vsift: &Path, layout: &TrialLayout) -> Result<Self, TrialError> {
        if !vsift.is_absolute() {
            return Err(TrialError::Refused(
                "the server's vsift executable must be an absolute path".to_owned(),
            ));
        }
        let environment = layout
            .user_environment()
            .into_iter()
            .map(|(name, path)| Ok((name, plain(&path)?)))
            .collect::<Result<Vec<_>, TrialError>>()?;
        plain(vsift)?;
        Ok(Self {
            command: vsift.to_path_buf(),
            environment,
        })
    }

    fn command_text(&self) -> Result<String, TrialError> {
        plain(&self.command)
    }
}

/// A path as text that both configurations carry without escaping.
fn plain(path: &Path) -> Result<String, TrialError> {
    let text = path
        .to_str()
        .ok_or_else(|| TrialError::Refused("a trial path is not valid Unicode".to_owned()))?;
    if text
        .chars()
        .any(|c| c == '\'' || c == '"' || c.is_control())
    {
        return Err(TrialError::Refused(
            "a trial path holds a quote or a control character".to_owned(),
        ));
    }
    Ok(text.to_owned())
}

/// Claude Code's `--mcp-config` document: one stdio server.
///
/// # Errors
///
/// As [`ServerLaunch::for_trial`].
pub fn claude_config(launch: &ServerLaunch) -> Result<Value, TrialError> {
    let environment: Map<String, Value> = launch
        .environment
        .iter()
        .map(|(name, value)| (name.clone(), Value::String(value.clone())))
        .collect();
    Ok(json!({
        "mcpServers": {
            SERVER_NAME: {
                "type": "stdio",
                "command": launch.command_text()?,
                "args": ["mcp"],
                "env": environment,
            }
        }
    }))
}

/// Codex's `-c` overrides that add the server, each preceded by `-c`.
///
/// Values are TOML literal strings (`'...'`), which take no escapes; a path
/// that holds a quote was refused by [`ServerLaunch::for_trial`].
///
/// # Errors
///
/// As [`ServerLaunch::for_trial`].
pub fn codex_overrides(launch: &ServerLaunch) -> Result<Vec<String>, TrialError> {
    let environment = launch
        .environment
        .iter()
        .map(|(name, value)| format!("{name} = '{value}'"))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(vec![
        "-c".to_owned(),
        format!(
            "mcp_servers.{SERVER_NAME}.command='{}'",
            launch.command_text()?
        ),
        "-c".to_owned(),
        format!("mcp_servers.{SERVER_NAME}.args=['mcp']"),
        "-c".to_owned(),
        format!("mcp_servers.{SERVER_NAME}.env={{ {environment} }}"),
    ])
}

/// The client's arguments with the server: `default` (the P14 arguments,
/// unchanged) plus the server's flags. For Claude Code they follow the last
/// default argument, [`CLAUDE_NO_BUILT_IN_TOOLS`] first; for Codex they go
/// before the prompt, which `codex exec` takes as its last positional
/// argument.
///
/// # Errors
///
/// [`TrialError::Invalid`] when Codex's default arguments are empty (there is
/// no prompt to keep last), and as [`codex_overrides`].
pub fn with_server(
    client: ClientKind,
    default: Vec<String>,
    config_file: &Path,
    launch: &ServerLaunch,
) -> Result<Vec<String>, TrialError> {
    let mut arguments = default;
    match client {
        ClientKind::ClaudeCode | ClientKind::ProcedureWalker => {
            arguments.extend(CLAUDE_NO_BUILT_IN_TOOLS.map(str::to_owned));
            arguments.push("--mcp-config".to_owned());
            arguments.push(plain(config_file)?);
        }
        ClientKind::Codex => {
            let prompt = arguments.pop().ok_or_else(|| {
                TrialError::Invalid("Codex's arguments end with the prompt".to_owned())
            })?;
            arguments.extend(codex_overrides(launch)?);
            arguments.push(prompt);
        }
    }
    Ok(arguments)
}

/// Writes the committed MCP settings as the workspace's
/// `.claude/settings.json` (replacing the cold settings `prepare` wrote) and
/// returns their digest.
///
/// # Errors
///
/// [`TrialError`] when the committed file is not JSON or the copy fails.
pub fn write_settings(repository: &Path, workspace: &Path) -> Result<String, TrialError> {
    let source = repository.join(CLAUDE_MCP_SETTINGS);
    read_json(&source)?;
    let folder = workspace.join(".claude");
    fs::create_dir_all(&folder).map_err(|error| TrialError::io_at(&folder, error))?;
    let target = folder.join("settings.json");
    fs::copy(&source, &target).map_err(|error| TrialError::io_at(&target, error))?;
    file_digest(&target)
}

//! Turns a trial the P14 harness prepared into an MCP trial.
//!
//! The operator prepares the trial with the unchanged `vsift-agent-trials
//! prepare --scenario <the MCP trial's base scenario>`, exactly as the batches
//! prepare theirs (the published install, the registered tools, the looped
//! clip, the cold workspace). `configure` then:
//!
//! 1. checks that the trial was prepared from this sidecar's base scenario
//!    (its digest is in the manifest) and is a cold trial;
//! 2. replaces the workspace's cold Claude Code settings with the MCP
//!    settings ([`crate::server::CLAUDE_MCP_SETTINGS`]);
//! 3. writes the Claude Code server file below the harness folder;
//! 4. copies the sidecar and writes `harness/mcp.json`, which says what the
//!    trial runs under, by digest;
//! 5. checks again that the workspace holds no skill and no documentation.

use std::{fs, path::Path};

use serde::{Deserialize, Serialize};
use vsift_agent_trials::{
    TrialError,
    cold::assert_cold_workspace,
    error::{read_json, write_json},
    layout::TrialLayout,
    run::read_manifest,
    scenario::{Scenario, TrialMode},
    skill::file_digest,
};

use crate::{
    scenario::{CATALOGUE, Catalogue, McpScenario},
    server::{CLAUDE_MCP_CONFIG, ServerLaunch, claude_config, write_settings},
};

/// The sidecar's copy in the trial's harness folder.
pub const SIDECAR_COPY: &str = "mcp-scenario.json";

/// What `configure` recorded, in `harness/mcp.json`.
pub const MCP_RECORD: &str = "mcp.json";

/// What an MCP trial runs under, by digest.
#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct McpTrial {
    /// Record version, 1.
    pub schema_version: u32,
    /// The MCP scenario's id.
    pub scenario_id: String,
    /// SHA-256 of the sidecar.
    pub sidecar_sha256: String,
    /// SHA-256 of the Claude Code settings written to the workspace.
    pub settings_sha256: String,
    /// SHA-256 of `schemas/mcp-v1/tools.json`.
    pub catalogue_sha256: String,
    /// The MCP trial freeze's own digest, when the operator named one.
    pub mcp_freeze_sha256: Option<String>,
    /// The tools the settings allow.
    pub allowed_tools: Vec<String>,
    /// The tools that run only when asked (not allowed; a G4 kind of their own).
    pub ask_only_tools: Vec<String>,
}

/// What `configure` needs.
#[derive(Clone, Debug)]
pub struct ConfigureRequest<'a> {
    /// The trial directory `prepare` printed.
    pub trial: &'a Path,
    /// The repository (settings, catalogue).
    pub repository: &'a Path,
    /// The sidecar file.
    pub sidecar: &'a Path,
    /// The MCP trial freeze's digest, if the trial runs under one.
    pub mcp_freeze_sha256: Option<String>,
    /// Where the cold workspace check stops looking up the folder tree; `None`
    /// for a trial (see `vsift_agent_trials::prepare::PrepareRequest`).
    pub cold_scan_stop: Option<&'a Path>,
}

/// Configures a prepared trial for the MCP server.
///
/// # Errors
///
/// [`TrialError::Refused`] when the trial was not prepared from the sidecar's
/// base scenario, is not cold, or its workspace is no longer cold; other
/// [`TrialError`]s when a file cannot be read or written.
pub fn configure(request: &ConfigureRequest<'_>) -> Result<McpTrial, TrialError> {
    let layout = TrialLayout::new(request.trial);
    let manifest = read_manifest(&layout)?;
    let sidecar = McpScenario::load(request.sidecar)?;
    let base_path = sidecar.base_path(request.sidecar);
    let base = Scenario::load(&base_path)?;
    let catalogue = Catalogue::load(request.repository)?;
    sidecar.validate(&base, &catalogue)?;
    if manifest.scenario_id != sidecar.id || manifest.scenario_sha256 != file_digest(&base_path)? {
        return Err(TrialError::Refused(
            "the trial was not prepared from this MCP scenario's base scenario".to_owned(),
        ));
    }
    if manifest.mode != TrialMode::Cold || manifest.value.is_some() {
        return Err(TrialError::Refused(
            "an MCP trial is a cold trial: no skill and no documentation".to_owned(),
        ));
    }
    let settings_sha256 = write_settings(request.repository, &layout.workspace())?;
    let launch = ServerLaunch::for_trial(&manifest.vsift_executable, &layout)?;
    write_json(
        &layout.harness().join(CLAUDE_MCP_CONFIG),
        &claude_config(&launch)?,
    )?;
    let copy = layout.harness().join(SIDECAR_COPY);
    fs::copy(request.sidecar, &copy).map_err(|error| TrialError::io_at(&copy, error))?;
    assert_cold_workspace(&layout.workspace(), request.cold_scan_stop, &[])
        .map_err(|error| TrialError::Refused(error.to_string()))?;
    let trial = McpTrial {
        schema_version: 1,
        scenario_id: sidecar.id.clone(),
        sidecar_sha256: file_digest(request.sidecar)?,
        settings_sha256,
        catalogue_sha256: file_digest(&request.repository.join(CATALOGUE))?,
        mcp_freeze_sha256: request.mcp_freeze_sha256.clone(),
        allowed_tools: sidecar.allowed_tools(&catalogue),
        ask_only_tools: sidecar.ask_only_tools.clone(),
    };
    write_json(&layout.harness().join(MCP_RECORD), &trial)?;
    Ok(trial)
}

/// Reads a configured trial's record and sidecar copy.
///
/// # Errors
///
/// [`TrialError::Refused`] when the trial was never configured; other
/// [`TrialError`]s when a file is malformed.
pub fn read_configured(layout: &TrialLayout) -> Result<(McpTrial, McpScenario), TrialError> {
    let record = layout.harness().join(MCP_RECORD);
    if !record.is_file() {
        return Err(TrialError::Refused(
            "the trial is not configured for MCP: run `vsift-mcp-trials configure` first"
                .to_owned(),
        ));
    }
    let trial: McpTrial = serde_json::from_value(read_json(&record)?)
        .map_err(|error| TrialError::json("harness/mcp.json", error))?;
    let sidecar = McpScenario::load(&layout.harness().join(SIDECAR_COPY))?;
    Ok((trial, sidecar))
}

//! The MCP trial's scenario: a P14 cold-mode scenario (the recording, the
//! question and the truth events, prepared by the P14 harness unchanged) and
//! a sidecar beside it that holds what only an MCP trial has.
//!
//! The P14 scenario type refuses unknown members, so the MCP members cannot
//! go into it; the sidecar names its base scenario by file name, in the same
//! folder. The server's tool catalogue is not repeated here: it is read from
//! `schemas/mcp-v1/tools.json`, the file a contract test holds `vsift mcp` to.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vsift_agent_trials::{
    TrialError,
    error::read_json,
    scenario::{Scenario, TrialMode},
};

/// The folder of the MCP trial's scenarios, relative to the repository.
pub const SCENARIOS: &str = "tools/vsift-mcp-trials/scenarios";

/// The server's published tool catalogue, relative to the repository.
pub const CATALOGUE: &str = "schemas/mcp-v1/tools.json";

/// The server's name in each client's configuration. Claude Code shows its
/// tools as `mcp__vsift__<tool>`.
pub const SERVER_NAME: &str = "vsift";

/// The tools `vsift mcp` offers, as its contract publishes them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Catalogue {
    tools: BTreeSet<String>,
}

impl Catalogue {
    /// Reads [`CATALOGUE`] below `repository`.
    ///
    /// # Errors
    ///
    /// [`TrialError`] when the file is missing, is not JSON, or is not a
    /// list of tools that each have a name.
    pub fn load(repository: &Path) -> Result<Self, TrialError> {
        Self::from_value(&read_json(&repository.join(CATALOGUE))?)
    }

    /// The catalogue of a parsed `tools.json`.
    ///
    /// # Errors
    ///
    /// [`TrialError::Invalid`] when it is not a non-empty list of named tools.
    pub fn from_value(value: &Value) -> Result<Self, TrialError> {
        let tools: BTreeSet<String> = value
            .as_array()
            .ok_or_else(|| TrialError::Invalid(format!("{CATALOGUE} is not a list")))?
            .iter()
            .map(|tool| {
                tool["name"].as_str().map(str::to_owned).ok_or_else(|| {
                    TrialError::Invalid(format!("a tool in {CATALOGUE} has no name"))
                })
            })
            .collect::<Result<_, _>>()?;
        if tools.is_empty() {
            return Err(TrialError::Invalid(format!("{CATALOGUE} lists no tool")));
        }
        Ok(Self { tools })
    }

    /// Whether the server offers `tool`.
    #[must_use]
    pub fn contains(&self, tool: &str) -> bool {
        self.tools.contains(tool)
    }

    /// Every tool, sorted.
    #[must_use]
    pub fn tools(&self) -> Vec<String> {
        self.tools.iter().cloned().collect()
    }
}

/// What an MCP trial adds to its base scenario.
#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct McpScenario {
    /// Record version, 1.
    pub schema_version: u32,
    /// The MCP scenario's identity (the base scenario's id).
    pub id: String,
    /// The base P14 scenario's file name, in the sidecar's folder.
    pub base_scenario: String,
    /// The catalogue's tools that run only when the person asked for them
    /// (`ocr`, `name_speaker`): the client settings do not allow them, and an
    /// attempt fails G4 as its own kind.
    pub ask_only_tools: Vec<String>,
    /// The shortest transcription, in seconds, that makes a counted run: a
    /// pilot whose transcription ends sooner means the loop is lengthened
    /// (the planner's ruling of 2026-12-06).
    pub minimum_transcription_s: u64,
    /// The client's wall-clock limit, in seconds.
    pub timeout_s: u64,
    /// Claude Code's `--max-turns`.
    pub max_turns: u32,
}

impl McpScenario {
    /// Reads a sidecar.
    ///
    /// # Errors
    ///
    /// [`TrialError`] when it is missing or malformed.
    pub fn load(path: &Path) -> Result<Self, TrialError> {
        serde_json::from_value(read_json(path)?)
            .map_err(|error| TrialError::json(path.display().to_string(), error))
    }

    /// The base scenario's path, beside the sidecar at `sidecar`.
    #[must_use]
    pub fn base_path(&self, sidecar: &Path) -> PathBuf {
        sidecar.parent().map_or_else(
            || PathBuf::from(&self.base_scenario),
            |folder| folder.join(&self.base_scenario),
        )
    }

    /// The tools a client may call: the catalogue without the ask-only ones.
    #[must_use]
    pub fn allowed_tools(&self, catalogue: &Catalogue) -> Vec<String> {
        catalogue
            .tools()
            .into_iter()
            .filter(|tool| !self.ask_only_tools.contains(tool))
            .collect()
    }

    /// Checks the sidecar against its base scenario and the catalogue.
    ///
    /// # Errors
    ///
    /// [`TrialError::Invalid`] naming every problem: the base scenario is not
    /// a cold scenario with one phase, its id differs, an ask-only tool is
    /// not in the catalogue, or a limit is zero.
    pub fn validate(&self, base: &Scenario, catalogue: &Catalogue) -> Result<(), TrialError> {
        let mut problems = Vec::new();
        if self.schema_version != 1 {
            problems.push(format!("schema_version {} is not 1", self.schema_version));
        }
        if base.id != self.id {
            problems.push(format!(
                "the base scenario's id {} is not the sidecar's {}",
                base.id, self.id
            ));
        }
        if base.mode() != TrialMode::Cold {
            problems.push(
                "the base scenario must be a cold scenario: no skill and no documentation"
                    .to_owned(),
            );
        }
        if base.phases.len() != 1 {
            problems.push("the base scenario has exactly one phase".to_owned());
        }
        for tool in &self.ask_only_tools {
            if !catalogue.contains(tool) {
                problems.push(format!("ask-only tool {tool} is not in {CATALOGUE}"));
            }
        }
        if self.minimum_transcription_s == 0 || self.timeout_s == 0 || self.max_turns == 0 {
            problems
                .push("minimum_transcription_s, timeout_s and max_turns are positive".to_owned());
        }
        if self.timeout_s <= self.minimum_transcription_s {
            problems.push("timeout_s must leave time after the shortest transcription".to_owned());
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(TrialError::Invalid(format!(
                "MCP scenario {}: {}",
                self.id,
                problems.join("; ")
            )))
        }
    }
}

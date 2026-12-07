//! The MCP trial's own freeze: what may not change between its first counted
//! run and its last.
//!
//! It has the P14 freeze's shape (`vsift_agent_trials::freeze::Freeze`) and
//! its own components:
//!
//! - `mcp_harness`: this crate's `src` folder, `Cargo.toml` and the Codex
//!   runs' in-container driver (not the operator script, whose line endings
//!   differ between a Windows and a Linux checkout);
//! - `mcp_scenarios`: its scenario folder (the base scenario and the sidecar);
//! - `mcp_settings`: the Claude Code settings it writes;
//! - `mcp_catalogue`: `schemas/mcp-v1/tools.json`, which decides G4;
//! - `grader` and `truth`: the P14 harness this crate links and the corpus
//!   truth, as the P14 freeze computes them.
//!
//! It never writes or reads a P14 freeze file: batches 2 and 3 keep theirs.

use std::{collections::BTreeMap, fmt::Write as _, path::Path};

use vsift_agent_trials::{
    TrialError,
    error::write_json,
    freeze::{self as p14, Freeze},
    skill::{directory_digest, file_digest, sha256_hex},
};

use crate::{
    scenario::{CATALOGUE, SCENARIOS},
    server::CLAUDE_MCP_SETTINGS,
};

/// This crate, relative to the repository.
const CRATE: &str = "tools/vsift-mcp-trials";

/// The component names of the MCP freeze.
pub const COMPONENTS: [&str; 6] = [
    "grader",
    "mcp_catalogue",
    "mcp_harness",
    "mcp_scenarios",
    "mcp_settings",
    "truth",
];

fn component(repository: &Path, name: &str, p14: &Freeze) -> Result<String, TrialError> {
    match name {
        "mcp_harness" => {
            let harness = repository.join(CRATE);
            let mut text = directory_digest(&harness.join("src"))?;
            text.push_str(&file_digest(&harness.join("Cargo.toml"))?);
            // The Codex runs' in-container driver decides what runs there.
            text.push_str(&file_digest(
                &harness.join("containers").join("mcp-trial-driver.sh"),
            )?);
            Ok(sha256_hex(text.as_bytes()))
        }
        "mcp_scenarios" => directory_digest(&repository.join(SCENARIOS)),
        "mcp_settings" => file_digest(&repository.join(CLAUDE_MCP_SETTINGS)),
        "mcp_catalogue" => file_digest(&repository.join(CATALOGUE)),
        "grader" | "truth" => {
            p14.components.get(name).cloned().ok_or_else(|| {
                TrialError::Invalid(format!("the P14 freeze has no {name} component"))
            })
        }
        other => Err(TrialError::Refused(format!(
            "{other:?} is not an MCP freeze component; they are {COMPONENTS:?}"
        ))),
    }
}

/// One digest over named component digests (the P14 freeze's rule).
fn combined(components: &BTreeMap<String, String>) -> String {
    let text = components
        .iter()
        .fold(String::new(), |mut text, (name, digest)| {
            let _ = writeln!(text, "{name}={digest}");
            text
        });
    sha256_hex(text.as_bytes())
}

/// Computes the MCP freeze of a repository.
///
/// # Errors
///
/// [`TrialError`] when a component cannot be read.
pub fn compute(repository: &Path, commit: &str) -> Result<Freeze, TrialError> {
    let p14 = p14::compute(repository, commit)?;
    let mut components = BTreeMap::new();
    for name in COMPONENTS {
        components.insert(name.to_owned(), component(repository, name, &p14)?);
    }
    Ok(Freeze {
        schema_version: 1,
        freeze_sha256: combined(&components),
        commit: commit.to_owned(),
        components,
    })
}

/// Writes the MCP freeze to a file.
///
/// # Errors
///
/// [`TrialError`] when a component cannot be read or the file written.
pub fn write(repository: &Path, commit: &str, output: &Path) -> Result<Freeze, TrialError> {
    let freeze = compute(repository, commit)?;
    write_json(output, &freeze)?;
    Ok(freeze)
}

/// Every difference between an MCP freeze file and the repository now;
/// empty when nothing moved.
///
/// # Errors
///
/// [`TrialError`] when the file or a component cannot be read.
pub fn check(repository: &Path, freeze_file: &Path) -> Result<Vec<String>, TrialError> {
    let recorded = p14::load(freeze_file)?;
    if combined(&recorded.components) != recorded.freeze_sha256 {
        return Ok(vec![
            "the freeze file's own digest does not match its components".to_owned(),
        ]);
    }
    let now = compute(repository, &recorded.commit)?;
    let mut problems = Vec::new();
    for name in COMPONENTS {
        match (recorded.components.get(name), now.components.get(name)) {
            (Some(then), Some(current)) if then == current => {}
            (Some(_), _) => problems.push(format!("{name} changed since the freeze")),
            (None, _) => problems.push(format!("{name} is not in the freeze file")),
        }
    }
    for name in recorded.components.keys() {
        if !COMPONENTS.contains(&name.as_str()) {
            problems.push(format!("{name} is not an MCP freeze component"));
        }
    }
    Ok(problems)
}

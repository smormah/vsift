//! `vsift-mcp-trials`: configures, runs, grades and records the MCP agent
//! trial (ADR 0039 section 16). See the crate documentation and
//! `docs/agents/trials.md` ("The MCP agent trial").

use std::{path::PathBuf, process::ExitCode, time::Duration};

use clap::{Parser, Subcommand, ValueEnum};
use vsift_agent_trials::{
    TrialError,
    layout::TrialLayout,
    roots::RootPolicy,
    run::{RunRequest, system_path_directories},
    trace::ClientKind,
};
use vsift_mcp_trials::{
    configure::{ConfigureRequest, configure, read_configured},
    freeze, record, run, summary,
};

/// The exit code of `run` when the client stopped at its usage limit, as
/// `vsift-agent-trials run` gives it (`EX_TEMPFAIL`): the operator script
/// waits or stops instead of grading.
const EXIT_USAGE_LIMIT: u8 = 75;

/// What a command printed and its exit code.
struct Done {
    message: String,
    code: u8,
}

impl Done {
    fn ok(message: String) -> Self {
        Self { message, code: 0 }
    }
}

#[derive(Parser)]
#[command(
    name = "vsift-mcp-trials",
    about = "The MCP agent trial for vsift mcp (ADR 0039 section 16)"
)]
struct Cli {
    #[command(subcommand)]
    step: Step,
}

#[derive(Clone, Copy, ValueEnum)]
enum Client {
    Claude,
    Codex,
}

#[derive(Subcommand)]
enum FreezeStep {
    /// Records the MCP freeze of the repository.
    Write {
        /// The repository.
        #[arg(long)]
        repository: PathBuf,
        /// The commit under test.
        #[arg(long)]
        commit: String,
        /// The freeze file to write.
        #[arg(long)]
        output: PathBuf,
    },
    /// Fails when anything the MCP freeze covers changed.
    Check {
        /// The repository.
        #[arg(long)]
        repository: PathBuf,
        /// The freeze file.
        #[arg(long)]
        freeze: PathBuf,
    },
}

#[derive(Subcommand)]
enum Step {
    /// Turns a trial `vsift-agent-trials prepare` made from the MCP scenario's
    /// base scenario into an MCP trial.
    Configure {
        /// The trial directory prepare printed.
        #[arg(long)]
        trial: PathBuf,
        /// The repository.
        #[arg(long)]
        repository: PathBuf,
        /// The MCP scenario's sidecar file.
        #[arg(long)]
        scenario: PathBuf,
        /// The MCP freeze file the trial runs under; it is checked first.
        #[arg(long)]
        freeze: Option<PathBuf>,
    },
    /// Runs the client with only the `VSift` server configured.
    Run {
        /// The trial directory.
        #[arg(long)]
        trial: PathBuf,
        /// Which client.
        #[arg(long, value_enum)]
        client: Client,
        /// The client executable (absolute).
        #[arg(long)]
        executable: PathBuf,
        /// The model to pass.
        #[arg(long)]
        model: String,
        /// The client's trial configuration directory (`CLAUDE_CONFIG_DIR` or `CODEX_HOME`).
        #[arg(long)]
        client_home: PathBuf,
        /// Wall-clock limit in seconds; the scenario's by default.
        #[arg(long)]
        timeout_s: Option<u64>,
        /// Claude Code's --max-turns; the scenario's by default.
        #[arg(long)]
        max_turns: Option<u32>,
        /// Extra PATH directories for the client.
        #[arg(long = "path-dir")]
        path_directories: Vec<PathBuf>,
        /// Harness environment variables to pass through by name.
        #[arg(long = "pass-env")]
        pass_environment: Vec<String>,
        /// Replaces the prompt for a debug run, which is never a trial.
        #[arg(long)]
        debug_prompt: Option<String>,
    },
    /// Grades a finished run.
    Grade {
        /// The trial directory.
        #[arg(long)]
        trial: PathBuf,
        /// Whether the run counts (a pilot does not).
        #[arg(long)]
        counted: bool,
    },
    /// Writes a graded run's bounded, redacted record.
    Record {
        /// The trial directory.
        #[arg(long)]
        trial: PathBuf,
        /// The record file (`.json`).
        #[arg(long)]
        output: PathBuf,
        /// The client home, which is redacted too.
        #[arg(long)]
        client_home: Option<PathBuf>,
    },
    /// Writes summary.json and SUMMARY.md from a folder of records.
    Summarize {
        /// The records folder.
        #[arg(long)]
        records: PathBuf,
        /// Where the summary goes.
        #[arg(long)]
        output: PathBuf,
    },
    /// The MCP trial's freeze.
    Freeze {
        #[command(subcommand)]
        step: FreezeStep,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    match execute(Cli::parse().step).await {
        Ok(done) => {
            println!("{}", done.message);
            ExitCode::from(done.code)
        }
        Err(error) => {
            eprintln!("vsift-mcp-trials: {error}");
            ExitCode::FAILURE
        }
    }
}

#[allow(clippy::too_many_lines, reason = "One match arm per command")]
async fn execute(step: Step) -> Result<Done, TrialError> {
    match step {
        Step::Configure {
            trial,
            repository,
            scenario,
            freeze: freeze_file,
        } => {
            let mcp_freeze_sha256 = match &freeze_file {
                Some(file) => {
                    let problems = freeze::check(&repository, file)?;
                    if !problems.is_empty() {
                        return Err(TrialError::Refused(format!(
                            "the MCP freeze does not hold: {}",
                            problems.join("; ")
                        )));
                    }
                    Some(vsift_agent_trials::freeze::load(file)?.freeze_sha256)
                }
                None => None,
            };
            let configured = configure(&ConfigureRequest {
                trial: &trial,
                repository: &repository,
                sidecar: &scenario,
                mcp_freeze_sha256,
                cold_scan_stop: None,
            })?;
            Ok(Done::ok(format!(
                "configured {} with {} allowed tool(s)",
                configured.scenario_id,
                configured.allowed_tools.len()
            )))
        }
        Step::Run {
            trial,
            client,
            executable,
            model,
            client_home,
            timeout_s,
            max_turns,
            path_directories,
            pass_environment,
            debug_prompt,
        } => {
            let (_, sidecar) = read_configured(&TrialLayout::new(&trial))?;
            let record = run::run(&RunRequest {
                trial,
                phase: 1,
                client: match client {
                    Client::Claude => ClientKind::ClaudeCode,
                    Client::Codex => ClientKind::Codex,
                },
                executable,
                model,
                client_home,
                timeout: Duration::from_secs(timeout_s.unwrap_or(sidecar.timeout_s)),
                max_turns: max_turns.unwrap_or(sidecar.max_turns),
                path_directories,
                pass_environment,
                system_path: system_path_directories(),
                root_policy: RootPolicy::from_environment(),
                debug_prompt,
                cold_scan_stop: None,
            })
            .await?;
            if let Some(limit) = &record.usage_limit {
                return Ok(Done {
                    message: format!(
                        "usage-limit reset={}",
                        limit
                            .reset_unix_s
                            .map_or_else(|| "unknown".to_owned(), |value| value.to_string())
                    ),
                    code: EXIT_USAGE_LIMIT,
                });
            }
            Ok(Done::ok(format!(
                "exit={:?} timed_out={} wall_ms={}",
                record.exit_code, record.timed_out, record.wall_ms
            )))
        }
        Step::Grade { trial, counted } => {
            let grade = record::grade(&trial, counted)?;
            Ok(Done::ok(format!(
                "valid={} passed={} {}",
                grade.valid,
                grade.passed,
                grade
                    .gates
                    .all()
                    .iter()
                    .map(|(name, gate)| format!(
                        "{name}={}",
                        if gate.passed { "pass" } else { "fail" }
                    ))
                    .collect::<Vec<_>>()
                    .join(" ")
            )))
        }
        Step::Record {
            trial,
            output,
            client_home,
        } => {
            let policy = RootPolicy::from_environment();
            record::write_record(&trial, &output, client_home.as_deref(), policy.user_names())?;
            Ok(Done::ok(format!("recorded {}", output.display())))
        }
        Step::Summarize { records, output } => {
            let summary = summary::write(&records, &output)?;
            Ok(Done::ok(
                summary
                    .clients
                    .iter()
                    .map(|client| format!("{:?}: {:?}", client.client, client.verdict))
                    .collect::<Vec<_>>()
                    .join("; "),
            ))
        }
        Step::Freeze { step } => match step {
            FreezeStep::Write {
                repository,
                commit,
                output,
            } => {
                let written = freeze::write(&repository, &commit, &output)?;
                Ok(Done::ok(format!("MCP freeze {}", written.freeze_sha256)))
            }
            FreezeStep::Check {
                repository,
                freeze: file,
            } => {
                let problems = freeze::check(&repository, &file)?;
                if problems.is_empty() {
                    Ok(Done::ok("nothing frozen has changed".to_owned()))
                } else {
                    Err(TrialError::Refused(problems.join("; ")))
                }
            }
        },
    }
}

//! Agent-friendly command parsing and bounded public presentation for `VSift`.

#![forbid(unsafe_code)]

mod batch;
#[cfg(test)]
mod build_identity;
mod candidates;
mod changes;
mod clocks;
mod command;
mod config;
mod door;
mod evidence;
#[cfg(test)]
mod exit_rule;
#[cfg(test)]
mod failure_remediation;
mod handoff;
mod help_text;
mod human;
mod job;
mod json_input;
mod language;
mod live_line;
mod mcp;
mod ocr;
mod output;
mod parse_failure;
mod piece_lines;
mod progress;
mod read_view;
mod search;
mod session;
mod setup;
mod signal;
mod skill;
#[cfg(test)]
mod skill_contract;
mod terms;
mod watch;
mod watch_lines;
mod worker;

use std::{ffi::OsString, io, io::Write, path::PathBuf, process::ExitCode, time::Duration};

use clap::{FromArgMatches, error::ErrorKind};
use command::{
    BundleCommand, Cli, Command, EventFormat, ExecutionProfile, HandoffCommand, JobArguments,
    JobCommand, OcrArguments, OcrCommand, OptionalComponentArgument, SetupCommand, SetupDependency,
    SkillCommand, TranscriptCommand,
};
use config::{ConfigLayer, EffectiveConfig, HostPolicy};
use human::HumanDetail;
use output::{JsonLines, OutputError, OutputMode, OutputWriter, ProcessExit};
use vsift::{
    ADMISSION_RETRY_AFTER, Cancellation, CorePartSet, DEFAULT_LOCAL_ASR_CHECK_BUDGET, Engine,
    EngineConfig, EngineError, EnginePorts, EvaluatedSetupPlan, ExecutableSelections, FailureCode,
    HostIsolation, IsolationProfile, ManagedRootLocation, OcrError, OpenSessionError,
    OptionalComponentSet, PendingTranscription, PlanAcceptanceError, ProgressObserver,
    ScreenTextStop, SessionRootError, SessionRootLocation, SetupCheckRequest, SetupPlanRequest,
    SourceFetchReason, SourcePathFault, TranscriptSourceError, UserConfigurationLocation,
    attest_host_isolation,
};
use vsift_contract::{
    ADMISSION_BUSY_REMEDIATION, ADMISSION_CAPACITY_REMEDIATION, ARTIFACT_DIRECTORY_REMEDIATION,
    CANDIDATE_CURSOR_REMEDIATION, CLOCK_RULES_REMEDIATION, CommandName, ConfiguredModelResponse,
    ConfiguredSelectionResponse, DIARIZATION_RANGE_REMEDIATION, DIARIZER_CHANGED_REMEDIATION,
    DIARIZER_FAILED_REMEDIATION, DIARIZER_REMEDIATION, DURABILITY_UNAVAILABLE_REMEDIATION,
    EvidenceStream, FailureCase, IDEMPOTENCY_CONFLICT_REMEDIATION,
    ISOLATION_UNAVAILABLE_REMEDIATION, JOB_BUSY_REMEDIATION, JOB_CANCELLED_REMEDIATION,
    JOB_INTERRUPTED_REMEDIATION, JOB_NOT_RESUMABLE_REMEDIATION, JOB_OTHER_RECOGNIZER_REMEDIATION,
    JOB_SESSION_NOT_OPEN_REMEDIATION, LOCAL_ASR_MODEL_REMEDIATION, LOCAL_ASR_TOOLS_REMEDIATION,
    MANAGED_INSTALL_BUSY_REMEDIATION, MANAGED_STORAGE_REMEDIATION, MANAGED_UNAVAILABLE_REMEDIATION,
    MEDIA_TOOLS_FOR_TRANSCRIPT_REMEDIATION, MODEL_NOT_REVIEWED_REMEDIATION,
    NO_AUDIO_STREAM_REMEDIATION, NO_SPEAKER_RECORD_REMEDIATION, NO_TRANSCRIPT_REMEDIATION,
    NO_VIDEO_STREAM_REMEDIATION, OCR_FAILED_REMEDIATION, OCR_INDEX_FULL_REMEDIATION,
    OCR_RUNNER_REMEDIATION, OCR_SEARCH_CURSOR_REMEDIATION, OperationResponse,
    REVISION_LEFT_OPEN_REMEDIATION, SESSION_CLEAN_EXPIRED_REMEDIATION,
    SESSION_NOT_PUBLISHED_REMEDIATION, SESSION_ROOT_NAME_REMEDIATION,
    SESSION_ROOT_OWN_ACCESS_REMEDIATION, SOURCE_ACCESS_DENIED_REMEDIATION,
    SOURCE_COPY_TOO_SLOW_REMEDIATION, SOURCE_COPY_WOULD_BE_TOO_SLOW_REMEDIATION,
    SOURCE_IS_FOLDER_REMEDIATION, SOURCE_IS_LINK_REMEDIATION, SOURCE_NO_ROOM_REMEDIATION,
    SOURCE_NOT_A_VIDEO_REMEDIATION, SOURCE_NOT_FOUND_REMEDIATION, SOURCE_SPECIAL_FILE_REMEDIATION,
    SPEAKERS_REVISION_OPEN_REMEDIATION, STALE_PLAN_REMEDIATION, SUPERSEDED_REMEDIATION,
    TRANSCRIPT_INTERRUPTED_REMEDIATION, TRANSCRIPT_QUEUED_REMEDIATION,
    TRANSCRIPT_RUNNING_REMEDIATION, TRANSCRIPTION_RUNNING_REMEDIATION, TerminalEventResponse,
    UNKNOWN_JOB_REMEDIATION, UNKNOWN_REVISION_REMEDIATION, UNOWNED_SESSION_ROOT_REMEDIATION,
    UNPINNED_MODEL_REMEDIATION, VISUAL_TOOLS_REMEDIATION, WORKSPACE_NOT_DURABLE_REMEDIATION,
    WORKSPACE_POLICY_MISMATCH_REMEDIATION, WORKSPACE_ROOT_REMEDIATION, bundle_search_remediation,
    local_asr_failure_summary, local_asr_verification_summary, managed_lifecycle_remediation,
    media_tool_verification_summary, non_private_folder_summary, search_query_rejection_summary,
    source_fetch_command, source_fetch_remediation, transcript_rejection_summary,
};

/// Parses the process arguments, executes one command, and returns its documented exit status.
///
/// Long commands trap console interruptions (see the `signal` module): the
/// first cancels the command, the second escalates the stop of its provider
/// processes, and the process ends only after its command has returned.
pub async fn run() -> ExitCode {
    let status = execute_with(
        std::env::args_os(),
        // Not locked for the whole command: `vsift mcp` writes its messages
        // from the runtime's own threads, which a lock held here would block.
        io::stdout(),
        io::stderr(),
        EnginePorts::system(),
        Interruption::Trapped,
    )
    .await;
    ExitCode::from(status.code())
}

/// Whether long commands trap console interruptions. Only the process entry
/// point traps them; in-process tests keep the default, so a test runner's
/// own Ctrl-C still ends it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Interruption {
    /// `SIGINT`/`SIGTERM` or Ctrl-C/Ctrl-Break cancel the running command.
    Trapped,
    /// Nothing is trapped (in-process tests only).
    #[cfg(test)]
    Default,
}

/// Whether `command` runs long enough (copying, decoding, recognising) that
/// an interruption must cancel it rather than end the process.
const fn is_long_running(command: &Command) -> bool {
    match command {
        Command::Ingest(_)
        | Command::Watch(_)
        | Command::Candidates(_)
        | Command::Changes(_)
        | Command::Ocr(_)
        | Command::Clocks(_)
        | Command::Frame(_)
        | Command::Crop(_)
        | Command::Audio(_) => true,
        Command::Transcript(arguments) => {
            matches!(
                arguments.command,
                TranscriptCommand::Retranscribe(_) | TranscriptCommand::Speakers(_)
            )
        }
        Command::Job(arguments) => {
            matches!(
                arguments.command,
                JobCommand::Resume(_)
                    | JobCommand::Run(_)
                    | JobCommand::Batch(_)
                    | JobCommand::Start(_)
            )
        }
        // `setup install` downloads, verifies and smokes for minutes; an
        // interruption cancels it and discards the stage in progress.
        Command::Setup(arguments) => matches!(arguments.command, Some(SetupCommand::Install(_))),
        // One search reads up to 1 GiB of bundles.
        Command::Bundle(arguments) => matches!(arguments.command, BundleCommand::Search(_)),
        // `mcp` cancels each tool's command itself; an interruption ends
        // the server.
        Command::Session(_)
        | Command::Search(_)
        | Command::Handoff(_)
        | Command::Skill(_)
        | Command::Mcp(_) => false,
    }
}

/// Whether a command may write for the person watching while it works:
/// readable text, in the real process, with standard error on a terminal.
fn live_line_for(
    mode: OutputMode,
    interruption: Interruption,
    stderr_is_terminal: bool,
) -> live_line::LiveLine {
    if mode == OutputMode::Human && interruption == Interruption::Trapped && stderr_is_terminal {
        live_line::LiveLine::Shown
    } else {
        live_line::LiveLine::Hidden
    }
}

/// `ingest`, which says on a terminal that a fetch has started and when it
/// stops at the latest: a fetch shows nothing else until it ends.
async fn ingest<StandardOutput, StandardError>(
    engine: &Engine,
    arguments: command::IngestArguments,
    cancellation: &Cancellation,
    (mode, line): (OutputMode, live_line::LiveLine),
    writer: &mut OutputWriter<StandardOutput, StandardError>,
) -> ProcessExit
where
    StandardOutput: Write,
    StandardError: Write,
{
    let result = session::ingest(engine, arguments, cancellation, |limits| {
        if line == live_line::LiveLine::Shown {
            writer.write_safe_diagnostic(&session::fetch_notice(limits));
        }
    })
    .await;
    write_session_result(writer, mode, CommandName::Ingest, result)
}

/// Builds the engine a command-line invocation uses.
///
/// The CLI is a local, per-user host: sessions and dependency selections live in
/// the platform's per-user locations unless `--session-root` selects another
/// root. It claims strict worker isolation only as `isolation` says, which
/// is the result of an attestation (see [`attest_host_isolation`]), never a
/// flag taken at its word.
fn compose_engine(
    session_root: Option<PathBuf>,
    isolation: HostIsolation,
    ports: EnginePorts,
) -> Engine {
    Engine::new(
        EngineConfig {
            session_root: session_root.map_or(
                SessionRootLocation::PlatformDefault,
                SessionRootLocation::Explicit,
            ),
            user_configuration: UserConfigurationLocation::PlatformDefault,
            managed_root: ManagedRootLocation::PlatformDefault,
            host_isolation: isolation,
        },
        ports,
    )
}

/// The public operation a parsed command performs; plain `setup` is the
/// setup door (ADR 0036).
const fn operation_name(command: &Command) -> CommandName {
    match command {
        Command::Setup(arguments) => match &arguments.command {
            Some(setup) => setup.operation_name(),
            None => CommandName::Setup,
        },
        Command::Ingest(_) => CommandName::Ingest,
        Command::Watch(_) => CommandName::Watch,
        Command::Session(arguments) => arguments.command.operation_name(),
        Command::Transcript(arguments) => arguments.command.operation_name(),
        Command::Search(_) => CommandName::Search,
        Command::Candidates(_) => CommandName::Candidates,
        Command::Changes(_) => CommandName::Changes,
        Command::Clocks(_) => CommandName::Clocks,
        Command::Ocr(arguments) => match arguments.command {
            Some(OcrCommand::Search(_)) => CommandName::OcrSearch,
            None => CommandName::Ocr,
        },
        Command::Frame(arguments) => arguments.command.operation_name(),
        Command::Audio(_) => CommandName::Audio,
        Command::Crop(_) => CommandName::Crop,
        Command::Bundle(arguments) => arguments.command.operation_name(),
        Command::Job(arguments) => arguments.command.operation_name(),
        Command::Handoff(arguments) => arguments.command.operation_name(),
        Command::Skill(arguments) => arguments.command.operation_name(),
        Command::Mcp(_) => CommandName::Mcp,
    }
}

/// Runs one command line. The dispatch below holds the state of every
/// command's future at once, so it grows with each command the CLI gains and
/// would sit on the caller's stack; it is boxed here, once, so that growth
/// stays on the heap (`clippy::large_futures`).
async fn execute_with<Arguments, Argument, StandardOutput, StandardError>(
    arguments: Arguments,
    standard_output: StandardOutput,
    standard_error: StandardError,
    ports: EnginePorts,
    interruption: Interruption,
) -> ProcessExit
where
    Arguments: IntoIterator<Item = Argument>,
    Argument: Into<OsString> + Clone,
    StandardOutput: Write,
    StandardError: Write,
{
    Box::pin(dispatch(
        arguments,
        standard_output,
        standard_error,
        ports,
        interruption,
    ))
    .await
}

#[allow(
    clippy::too_many_lines,
    reason = "Keep top-level command composition in one exhaustive dispatch"
)]
async fn dispatch<Arguments, Argument, StandardOutput, StandardError>(
    arguments: Arguments,
    standard_output: StandardOutput,
    standard_error: StandardError,
    ports: EnginePorts,
    interruption: Interruption,
) -> ProcessExit
where
    Arguments: IntoIterator<Item = Argument>,
    Argument: Into<OsString> + Clone,
    StandardOutput: Write,
    StandardError: Write,
{
    // `vsift <video>` is `vsift watch <video>` (ADR 0037 section 2).
    let arguments: Vec<OsString> =
        watch::route_bare_video(arguments.into_iter().map(Into::into).collect());
    let requested_mode = detect_requested_mode(&arguments);
    let mut writer = OutputWriter::new(standard_output, standard_error);
    let parsed = command::parser(std::io::IsTerminal::is_terminal(&io::stdout()))
        .try_get_matches_from(&arguments)
        .and_then(|matches| Cli::from_arg_matches(&matches));
    let cli = match parsed {
        Ok(cli) => cli,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            return write_help_or_version(&mut writer, &error.to_string());
        }
        Err(error) => {
            // Every mode carries the typed remediation, which never repeats
            // argument text (L-071). Human mode also keeps the parser's own
            // explanation, which quotes the argument: it is quoted on
            // stderr in its display form, labelled untrusted.
            let failure = parse_failure::parse_failure(&error, &arguments);
            let explanation = parse_failure::parser_explanation(&error);
            return write_failure_with_detail(
                &mut writer,
                requested_mode,
                CommandName::Parse,
                failure,
                Some(HumanDetail::Parser(&explanation)),
            );
        }
    };

    let json_lines = cli.events == Some(EventFormat::Jsonl);
    let Ok(mode) = OutputMode::resolve(cli.json, json_lines) else {
        return write_command_failure(
            &mut writer,
            OutputMode::Json,
            CommandName::Parse,
            parse_failure::output_mode_conflict(&arguments),
        );
    };

    let Some(command) = cli.command else {
        return write_help_or_version(&mut writer, help_text::BARE_HELP);
    };
    // A strict boundary is attested before anything else runs: a host that
    // cannot provide it stops here with `ISOLATION_UNAVAILABLE` (exit 2).
    let isolation = match attest_host_isolation(IsolationProfile::from(cli.host_isolation)) {
        Ok(isolation) => isolation,
        Err(error) => {
            return write_command_failure(
                &mut writer,
                mode,
                operation_name(&command),
                CommandFailure::from(error),
            );
        }
    };
    // A background runner of `job start` is started with the same operator
    // options (ADR 0033).
    let runner = job::RunnerOptions {
        session_root: cli.session_root.clone(),
        host_isolation: cli.host_isolation,
    };
    // The live progress line (ADR 0033): readable text on a terminal, and
    // only in the real process, whose standard error is the terminal.
    let line = live_line_for(
        mode,
        interruption,
        std::io::IsTerminal::is_terminal(&io::stderr()),
    );
    let engine = compose_engine(cli.session_root, isolation, ports);
    // One cancellation for the whole command; registered before any work
    // starts, so an early interruption is not missed. A handler the system
    // refuses leaves the default behaviour, which commits nothing partial.
    let cancellation = Cancellation::new();
    // `job run` and `job batch` are worker hosts: their shutdown stops
    // admission first and drains for the operator's time (ADR 0021 D4).
    let shutdown = match &command {
        Command::Job(JobArguments {
            command: JobCommand::Run(arguments),
        }) => Some(signal::Shutdown::new(Duration::from_millis(
            arguments.drain_timeout_ms,
        ))),
        Command::Job(JobArguments {
            command: JobCommand::Batch(arguments),
        }) => Some(signal::Shutdown::new(Duration::from_millis(
            arguments.drain_timeout_ms,
        ))),
        _ => None,
    };
    let _interrupts = (interruption == Interruption::Trapped && is_long_running(&command))
        .then(|| match &shutdown {
            Some(shutdown) => signal::listen_for_shutdown(shutdown.clone()).ok(),
            None => signal::listen(cancellation.clone()).ok(),
        })
        .flatten();
    match command {
        Command::Setup(arguments) => match arguments.command {
            Some(SetupCommand::Check(arguments)) => {
                let explicit = ConfigLayer {
                    profile: arguments.profile,
                    probe_timeout_seconds: arguments.timeout_seconds,
                };
                let config = match EffectiveConfig::resolve(
                    explicit,
                    ConfigLayer::default(),
                    ConfigLayer::default(),
                    &HostPolicy::local_r0(),
                ) {
                    Ok(config) => config,
                    Err(error) => {
                        return write_failure_with_detail(
                            &mut writer,
                            mode,
                            CommandName::SetupCheck,
                            CommandFailure::from(FailureCode::InvalidArgument),
                            Some(HumanDetail::Reason(error.reason())),
                        );
                    }
                };
                let request = SetupCheckRequest {
                    probe_timeout: config.probe_timeout,
                    per_call: ExecutableSelections {
                        ffmpeg: arguments.ffmpeg,
                        ffprobe: arguments.ffprobe,
                        whisper: arguments.whisper,
                    },
                    local_asr_budget: DEFAULT_LOCAL_ASR_CHECK_BUDGET,
                };
                let report = match engine.check_setup(request).await {
                    Ok(report) => report,
                    Err(error) => {
                        return write_command_failure(
                            &mut writer,
                            mode,
                            CommandName::SetupCheck,
                            CommandFailure::from(error),
                        );
                    }
                };
                setup::present_setup_check(
                    report.diagnosis(),
                    *report.local_asr(),
                    setup::ManagedSetupFacts {
                        availability: report.managed_install(),
                        by_dependency: vsift::RuntimeDependency::ALL
                            .map(|dependency| report.managed_install_for(dependency)),
                        updates: report.managed_updates(),
                        optional: report.optional_components(),
                        speech_model: report.speech_model(),
                    },
                    config.profile,
                    mode,
                    |dependency| report.lookup(dependency),
                    &mut writer,
                )
            }
            Some(SetupCommand::Configure(arguments)) => {
                let result = match (
                    arguments.dependency.runtime_dependency(),
                    arguments.dependency,
                ) {
                    (Some(dependency), _) => engine
                        .configure_executable(dependency, &arguments.executable)
                        .map(|()| ConfiguredSelectionResponse::new(dependency)),
                    (None, SetupDependency::YtDlp) => engine
                        .configure_yt_dlp(&arguments.executable)
                        .map(|()| ConfiguredSelectionResponse::yt_dlp()),
                    (None, SetupDependency::JsRuntime) => engine
                        .configure_js_runtime(&arguments.executable)
                        .map(|()| ConfiguredSelectionResponse::js_runtime()),
                    (None, _) => engine
                        .configure_ocr_runner(&arguments.executable)
                        .map(|()| ConfiguredSelectionResponse::ocr_runner()),
                }
                .map_err(CommandFailure::from)
                .and_then(|response| {
                    complete(CommandName::SetupConfigure, &response).map_err(CommandFailure::from)
                });
                write_session_result(&mut writer, mode, CommandName::SetupConfigure, result)
            }
            Some(SetupCommand::ConfigureModel(arguments)) => {
                let result = engine
                    .configure_model(&arguments.file)
                    .map_err(CommandFailure::from)
                    .and_then(|profile| {
                        complete(
                            CommandName::SetupConfigureModel,
                            &ConfiguredModelResponse::new(profile),
                        )
                        .map_err(CommandFailure::from)
                    });
                write_session_result(&mut writer, mode, CommandName::SetupConfigureModel, result)
            }
            Some(SetupCommand::Plan(arguments)) => {
                let result = current_setup_plan(
                    &engine,
                    arguments.profile,
                    CorePartSet::ALL,
                    OptionalComponentArgument::set(&arguments.include),
                )
                .await
                .and_then(|plan| {
                    complete(CommandName::SetupPlan, plan.presentation())
                        .map_err(CommandFailure::from)
                });
                write_session_result(&mut writer, mode, CommandName::SetupPlan, result)
            }
            Some(SetupCommand::Install(arguments)) if mode == OutputMode::JsonLines => {
                progress::stream_with_progress(&mut writer, CommandName::SetupInstall, |observer| {
                    setup::install(&engine, arguments, &cancellation, observer)
                })
                .await
            }
            Some(SetupCommand::Install(arguments)) => {
                let result =
                    setup::install(&engine, arguments, &cancellation, ProgressObserver::none())
                        .await;
                write_result_with_failure_data(&mut writer, mode, CommandName::SetupInstall, result)
            }
            Some(SetupCommand::List) => {
                let result = setup::list(&engine);
                write_session_result(&mut writer, mode, CommandName::SetupList, result)
            }
            Some(SetupCommand::Repair) => {
                let result = setup::repair(&engine);
                write_session_result(&mut writer, mode, CommandName::SetupRepair, result)
            }
            Some(SetupCommand::Rollback(arguments)) => {
                let result = setup::rollback(&engine, &arguments);
                write_session_result(&mut writer, mode, CommandName::SetupRollback, result)
            }
            Some(SetupCommand::Remove(arguments)) => {
                let result = setup::remove(&engine, arguments);
                write_result_with_failure_data(&mut writer, mode, CommandName::SetupRemove, result)
            }
            // The unattended door answers in text or JSON, never events.
            None if arguments.unattended && mode == OutputMode::JsonLines => write_command_failure(
                &mut writer,
                mode,
                CommandName::Setup,
                CommandFailure::with_remediation(
                    FailureCode::InvalidArgument,
                    SETUP_DOOR_NO_EVENTS.to_owned(),
                ),
            ),
            None if arguments.unattended => {
                let core_parts = arguments
                    .install
                    .iter()
                    .fold(CorePartSet::EMPTY, |set, part| match part {
                        command::DoorPart::Video => set.with(vsift::CorePart::Video),
                        command::DoorPart::Speech => set.with(vsift::CorePart::Speech),
                    });
                let include = door::DoorOptions {
                    include: arguments.include,
                }
                .include_set();
                let steps = door::EngineSteps { engine: &engine };
                Box::pin(door::unattended::run(
                    door::unattended::UnattendedRun {
                        steps: &steps,
                        parts: core_parts,
                        include,
                        accept_plan: arguments.accept_plan,
                        version: env!("CARGO_PKG_VERSION"),
                        cancellation: &cancellation,
                        mode,
                        trap_interruptions: interruption == Interruption::Trapped,
                    },
                    &mut writer,
                ))
                .await
            }
            // The attended door talks to a person; a caller that asked for
            // JSON or events gets a typed refusal, never a question.
            None if mode != OutputMode::Human => write_command_failure(
                &mut writer,
                mode,
                CommandName::Setup,
                setup_needs_a_person(&arguments.include),
            ),
            None => {
                let options = door::DoorOptions {
                    include: arguments.include,
                };
                let steps = door::EngineSteps { engine: &engine };
                match interruption {
                    Interruption::Trapped => {
                        Box::pin(door::run(
                            door::DoorRun {
                                console: &mut door::SystemConsole,
                                steps: &steps,
                                options,
                                version: env!("CARGO_PKG_VERSION"),
                                cancellation: &cancellation,
                                trap_interruptions: true,
                            },
                            &mut writer,
                        ))
                        .await
                    }
                    // In-process tests never read the test runner's own
                    // terminal: nobody is there to answer.
                    #[cfg(test)]
                    Interruption::Default => {
                        Box::pin(door::run(
                            door::DoorRun {
                                console: &mut door::Nobody,
                                steps: &steps,
                                options,
                                version: env!("CARGO_PKG_VERSION"),
                                cancellation: &cancellation,
                                trap_interruptions: false,
                            },
                            &mut writer,
                        ))
                        .await
                    }
                }
            }
        },
        Command::Ingest(arguments) => {
            ingest(&engine, arguments, &cancellation, (mode, line), &mut writer).await
        }
        Command::Watch(arguments) if mode == OutputMode::JsonLines => {
            progress::stream_with_progress(&mut writer, CommandName::Watch, |observer| {
                Box::pin(watch::watch(&engine, &arguments, &cancellation, observer))
            })
            .await
        }
        Command::Watch(arguments) => {
            // ADR 0037 section 9: the bars in readable text, and only in the
            // real process, whose standard error is the person's.
            let display = if mode == OutputMode::Human && interruption == Interruption::Trapped {
                watch_lines::TerminalFacts::of_process().display()
            } else {
                watch_lines::WatchDisplay::Hidden
            };
            let board = watch::progress_board(&arguments);
            let result =
                watch_lines::with_watch_progress(&mut writer, display, board, |observer| {
                    Box::pin(watch::watch(&engine, &arguments, &cancellation, observer))
                })
                .await;
            write_session_result(&mut writer, mode, CommandName::Watch, result)
        }
        Command::Transcript(arguments) => {
            let operation = arguments.command.operation_name();
            match arguments.command {
                TranscriptCommand::Get(arguments) if mode == OutputMode::JsonLines => {
                    let result = session::transcript_stream(&engine, arguments);
                    write_evidence_stream(&mut writer, operation, result)
                }
                TranscriptCommand::Get(arguments) => {
                    let view = read_view::presented_view(mode, arguments.view);
                    let result = session::transcript_get(&engine, arguments, view);
                    write_session_result(&mut writer, mode, operation, result)
                }
                TranscriptCommand::Retranscribe(arguments) if mode == OutputMode::JsonLines => {
                    progress::stream_with_progress(&mut writer, operation, |observer| {
                        Box::pin(session::retranscribe(
                            &engine,
                            arguments,
                            &cancellation,
                            observer,
                        ))
                    })
                    .await
                }
                TranscriptCommand::Retranscribe(arguments) => {
                    let result = live_line::with_live_line(&mut writer, line, |observer| {
                        Box::pin(session::retranscribe(
                            &engine,
                            arguments,
                            &cancellation,
                            observer,
                        ))
                    })
                    .await;
                    write_session_result(&mut writer, mode, operation, result)
                }
                TranscriptCommand::Speakers(arguments) => {
                    let result =
                        session::transcript_speakers(&engine, arguments, &cancellation).await;
                    write_session_result(&mut writer, mode, operation, result)
                }
                TranscriptCommand::NameSpeaker(arguments) => {
                    let result = session::transcript_name_speaker(&engine, arguments);
                    write_session_result(&mut writer, mode, operation, result)
                }
            }
        }
        Command::Session(arguments) => {
            let operation = arguments.command.operation_name();
            let result = session::execute_session(&engine, arguments.command);
            write_session_result(&mut writer, mode, operation, result)
        }
        Command::Bundle(arguments) => {
            let operation = arguments.command.operation_name();
            match arguments.command {
                BundleCommand::Validate(arguments) => {
                    let result = session::validate_bundle(&engine, &arguments.directory);
                    write_session_result(&mut writer, mode, operation, result)
                }
                BundleCommand::Search(arguments) => {
                    let view = read_view::presented_view(mode, arguments.view);
                    let result = search::bundles(&engine, arguments, view, &cancellation);
                    write_session_result(&mut writer, mode, operation, result)
                }
            }
        }
        Command::Search(arguments) if mode == OutputMode::JsonLines => {
            let result = search::search_stream(&engine, arguments);
            write_evidence_stream(&mut writer, CommandName::Search, result)
        }
        Command::Search(arguments) => {
            let view = read_view::presented_view(mode, arguments.view);
            let result = search::search(&engine, arguments, view);
            write_session_result(&mut writer, mode, CommandName::Search, result)
        }
        Command::Candidates(arguments) if mode == OutputMode::JsonLines => {
            let result = candidates::candidates_stream(&engine, arguments, &cancellation).await;
            write_evidence_stream(&mut writer, CommandName::Candidates, result)
        }
        Command::Candidates(arguments) => {
            let view = read_view::presented_view(mode, arguments.view);
            let result = candidates::candidates(&engine, arguments, view, &cancellation).await;
            write_session_result(&mut writer, mode, CommandName::Candidates, result)
        }
        Command::Changes(arguments) if mode == OutputMode::JsonLines => {
            let result = changes::changes_stream(&engine, arguments, &cancellation).await;
            write_evidence_stream(&mut writer, CommandName::Changes, result)
        }
        Command::Changes(arguments) => {
            let result = changes::changes(&engine, arguments, &cancellation).await;
            write_session_result(&mut writer, mode, CommandName::Changes, result)
        }
        Command::Ocr(OcrArguments {
            command: Some(OcrCommand::Search(arguments)),
            ..
        }) => {
            let result = ocr::search(&engine, arguments);
            write_session_result(&mut writer, mode, CommandName::OcrSearch, result)
        }
        Command::Clocks(arguments) => {
            let result = clocks::clocks(&engine, arguments, &cancellation).await;
            write_session_result(&mut writer, mode, CommandName::Clocks, result)
        }
        Command::Ocr(arguments) => {
            let result = ocr::ocr(&engine, arguments, &cancellation).await;
            write_session_result(&mut writer, mode, CommandName::Ocr, result)
        }
        Command::Frame(arguments) if mode == OutputMode::JsonLines => {
            let operation = arguments.command.operation_name();
            let result = evidence::frame_stream(&engine, arguments.command, &cancellation).await;
            write_evidence_stream(&mut writer, operation, result)
        }
        Command::Frame(arguments) => {
            let operation = arguments.command.operation_name();
            let result = evidence::frame(&engine, arguments.command, &cancellation).await;
            write_session_result(&mut writer, mode, operation, result)
        }
        Command::Crop(arguments) if mode == OutputMode::JsonLines => {
            let result = evidence::crop_stream(&engine, arguments, &cancellation).await;
            write_evidence_stream(&mut writer, CommandName::Crop, result)
        }
        Command::Crop(arguments) => {
            let result = evidence::crop(&engine, arguments, &cancellation).await;
            write_session_result(&mut writer, mode, CommandName::Crop, result)
        }
        Command::Audio(arguments) if mode == OutputMode::JsonLines => {
            let result = evidence::audio_stream(&engine, arguments, &cancellation).await;
            write_evidence_stream(&mut writer, CommandName::Audio, result)
        }
        Command::Audio(arguments) => {
            let result = evidence::audio(&engine, arguments, &cancellation).await;
            write_session_result(&mut writer, mode, CommandName::Audio, result)
        }
        Command::Handoff(arguments) => {
            let operation = arguments.command.operation_name();
            let result = match arguments.command {
                HandoffCommand::Check(arguments) => {
                    handoff::check(&engine, &arguments, io::stdin().lock())
                }
                HandoffCommand::Skeleton(arguments) => handoff::skeleton(&engine, &arguments),
                HandoffCommand::Finish(arguments) => {
                    handoff::finish(&engine, &arguments, io::stdin().lock())
                }
            };
            write_session_result(&mut writer, mode, operation, result)
        }
        Command::Mcp(_) => mcp::serve(&runner).await,
        Command::Skill(arguments) => {
            let operation = arguments.command.operation_name();
            match arguments.command {
                SkillCommand::Install(arguments) => {
                    let result = skill::install(&engine, &arguments);
                    write_result_with_failure_data(&mut writer, mode, operation, result)
                }
                SkillCommand::Status(arguments) => write_session_result(
                    &mut writer,
                    mode,
                    operation,
                    skill::status(&engine, &arguments),
                ),
                SkillCommand::Show(arguments) => {
                    write_session_result(&mut writer, mode, operation, skill::show(&arguments))
                }
            }
        }
        Command::Job(arguments) => {
            let operation = arguments.command.operation_name();
            let result = match &arguments.command {
                JobCommand::Status(arguments) => job::status(&engine, arguments),
                JobCommand::Cancel(arguments) => job::cancel(&engine, arguments),
                JobCommand::Resume(arguments) if mode == OutputMode::JsonLines => {
                    return progress::stream_with_progress(&mut writer, operation, |observer| {
                        Box::pin(job::resume(&engine, arguments, &cancellation, observer))
                    })
                    .await;
                }
                JobCommand::Resume(arguments) => {
                    live_line::with_live_line(&mut writer, line, |observer| {
                        Box::pin(job::resume(&engine, arguments, &cancellation, observer))
                    })
                    .await
                }
                JobCommand::Start(arguments) if mode == OutputMode::JsonLines => {
                    return progress::stream_with_progress(&mut writer, operation, |observer| {
                        Box::pin(job::start(
                            &engine,
                            arguments,
                            &runner,
                            &cancellation,
                            observer,
                        ))
                    })
                    .await;
                }
                JobCommand::Start(arguments) => {
                    live_line::with_live_line(&mut writer, line, |observer| {
                        Box::pin(job::start(
                            &engine,
                            arguments,
                            &runner,
                            &cancellation,
                            observer,
                        ))
                    })
                    .await
                }
                JobCommand::Run(arguments) => {
                    let shutdown = shutdown.unwrap_or_else(|| {
                        signal::Shutdown::new(Duration::from_millis(arguments.drain_timeout_ms))
                    });
                    return worker::execute(&engine, arguments, &shutdown, mode, &mut writer).await;
                }
                JobCommand::Batch(arguments) => {
                    let shutdown = shutdown.unwrap_or_else(|| {
                        signal::Shutdown::new(Duration::from_millis(arguments.drain_timeout_ms))
                    });
                    return batch::execute(engine, arguments, &shutdown, mode, &mut writer).await;
                }
            };
            write_session_result(&mut writer, mode, operation, result)
        }
    }
}

/// The answer of plain `vsift setup` with `--json` or `--events` (Q24): the
/// door asks a person questions, so it says it needs a terminal and what to
/// run without one. The install command it names repeats the caller's own
/// `--include` values, which are the closed [`command::DoorExtra`] names and
/// never free text; the read-only `setup check --json` is the suggested
/// command, since installing downloads and is the caller's to choose.
fn setup_needs_a_person(include: &[command::DoorExtra]) -> CommandFailure {
    let mut extras = String::new();
    let mut seen: Vec<command::DoorExtra> = Vec::new();
    for extra in include {
        if seen.contains(extra) {
            continue;
        }
        seen.push(*extra);
        if let Some(value) = clap::ValueEnum::to_possible_value(extra) {
            extras.push_str(" --include ");
            extras.push_str(value.get_name());
        }
    }
    CommandFailure::with_suggested_command(
        FailureCode::InvalidArgument,
        format!(
            "vsift setup asks a person questions, so it needs a terminal. Nothing was changed. \
             Without one, run setup check --json to read the setup (the suggested command), then \
             install what is missing with: vsift setup --unattended --install <parts>{extras} \
             --json, where <parts> is video, speech or video,speech."
        ),
        ["setup", "check", "--json"]
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect(),
    )
    .with_case(FailureCase::NeedsATerminal)
}

/// The remediation of `vsift setup --unattended` with `--events`.
const SETUP_DOOR_NO_EVENTS: &str = "vsift setup --unattended reports one result and no events; \
    use --json for the result, or setup install --events jsonl for an install's progress events.";

/// Resolves the effective probe deadline for `profile`, then asks the engine
/// for the current plan.
pub(crate) async fn current_setup_plan(
    engine: &Engine,
    profile: ExecutionProfile,
    parts: CorePartSet,
    include: OptionalComponentSet,
) -> Result<EvaluatedSetupPlan, CommandFailure> {
    let config = EffectiveConfig::resolve(
        ConfigLayer {
            profile: Some(profile),
            probe_timeout_seconds: None,
        },
        ConfigLayer::default(),
        ConfigLayer::default(),
        &HostPolicy::local_r0(),
    )
    .map_err(|_| FailureCode::InvalidArgument)?;
    Ok(engine
        .plan_setup(SetupPlanRequest {
            profile: config.profile.into(),
            include,
            parts,
            probe_timeout: config.probe_timeout,
        })
        .await?)
}

fn complete<T: serde::Serialize>(
    command: CommandName,
    data: &T,
) -> Result<OperationResponse<serde_json::Value>, FailureCode> {
    OperationResponse::complete(command.identifier(), data).map_err(|_| FailureCode::Internal)
}

/// A failed command's public code and, when a typed cause allows them, a
/// fixed-prose remediation, a retry hint and the identifiers it concerns.
#[derive(Debug)]
pub(crate) struct CommandFailure {
    code: FailureCode,
    remediation: Option<String>,
    retry_after_ms: Option<u64>,
    affected_ids: Vec<String>,
    /// Arguments of a `vsift` command the remediation suggests, when a
    /// typed cause names one (`job resume <job>` after an interruption).
    suggested_command: Vec<String>,
    /// What the command did before it failed, in its published JSON form,
    /// written as the failure's `data` (`setup install`: every component).
    data: Option<Box<serde_json::Value>>,
    /// The typed reason of a code that has reasons, written as
    /// `error.reason` (`SOURCE_FETCH_FAILED`, ADR 0028).
    reason: Option<&'static str>,
    /// The remediation is the user's to approve (`required_authority`):
    /// adding the optional online component (ADR 0028 section 4.7).
    needs_confirmation: bool,
    /// The fixed sentence that names the failure's case, when the code's own
    /// says the wrong thing for it (Q24).
    case: Option<FailureCase>,
}

impl CommandFailure {
    /// A failure with a fixed-prose remediation and nothing else.
    pub(crate) const fn with_remediation(code: FailureCode, summary: String) -> Self {
        Self {
            code,
            remediation: Some(summary),
            retry_after_ms: None,
            affected_ids: Vec::new(),
            suggested_command: Vec::new(),
            data: None,
            reason: None,
            case: None,
            needs_confirmation: false,
        }
    }

    /// Names the failure's case, so its message is the case's own fixed
    /// sentence and not its code's (Q24).
    pub(crate) const fn with_case(mut self, case: FailureCase) -> Self {
        self.case = Some(case);
        self
    }

    /// Also reports `data`, in its published JSON form, beside the error.
    pub(crate) fn with_data(mut self, data: serde_json::Value) -> Self {
        self.data = Some(Box::new(data));
        self
    }

    /// Adds fixed words after the remediation it already has.
    pub(crate) fn with_added_remediation(mut self, words: &str) -> Self {
        self.remediation = Some(match self.remediation.take() {
            Some(remediation) => format!("{remediation} {words}"),
            None => words.to_owned(),
        });
        self
    }

    /// Also tells the caller how long to wait before retrying.
    pub(crate) const fn with_retry_after_ms(mut self, retry_after_ms: u64) -> Self {
        self.retry_after_ms = Some(retry_after_ms);
        self
    }
}

impl CommandFailure {
    /// A failure whose fixed-prose remediation also suggests one `vsift`
    /// command, given as fixed words and validated identifiers only.
    pub(crate) const fn with_suggested_command(
        code: FailureCode,
        summary: String,
        suggested_command: Vec<String>,
    ) -> Self {
        Self {
            code,
            remediation: Some(summary),
            retry_after_ms: None,
            affected_ids: Vec::new(),
            suggested_command,
            data: None,
            reason: None,
            case: None,
            needs_confirmation: false,
        }
    }

    /// A failure that is another request holding what a media command needs
    /// (#342): the remediation says so, and the retry hint is the admission
    /// one, [`ADMISSION_RETRY_AFTER`] (two seconds), which `job run` already
    /// reports after its whole admission wait and a worker request reports
    /// for every busy step.
    ///
    /// Each command decides which of its typed causes are this, rather than
    /// the engine's conversion above deciding for every command: the engine
    /// reports a busy session store the same way for `session close`, which
    /// answers `BUSY` for as long as a transcription of minutes runs in the
    /// session, and two seconds would be the wrong thing to tell that
    /// caller. The hint is a first retry. It does not predict how long other
    /// work runs; the remediation says what to do when it stays busy.
    pub(crate) fn contention(code: FailureCode, summary: String) -> Self {
        Self::with_remediation(code, summary).with_retry_after_ms(
            u64::try_from(ADMISSION_RETRY_AFTER.as_millis()).unwrap_or(u64::MAX),
        )
    }

    /// The remediation summary, for tests of the failures built here.
    #[cfg(test)]
    pub(crate) fn summary(&self) -> Option<&str> {
        self.remediation.as_deref()
    }
}

impl From<FailureCode> for CommandFailure {
    fn from(code: FailureCode) -> Self {
        Self {
            code,
            remediation: None,
            retry_after_ms: None,
            affected_ids: Vec::new(),
            suggested_command: Vec::new(),
            data: None,
            reason: None,
            case: None,
            needs_confirmation: false,
        }
    }
}

/// The command an answer suggests running next, as arguments after `vsift`.
fn suggested_command(error: &EngineError, fetch_reason: Option<SourceFetchReason>) -> Vec<String> {
    match error {
        EngineError::JobInterrupted { job, .. } => {
            vec![
                "job".to_owned(),
                "resume".to_owned(),
                job.as_str().to_owned(),
            ]
        }
        // #370: follow the transcription, then ask again; ADR 0031 note of
        // 2026-11-18: follow the job until the revision to label is sealed.
        EngineError::TranscriptionRunning { job, .. }
        | EngineError::SpeakersRevisionOpen { job, .. } => {
            vec![
                "job".to_owned(),
                "status".to_owned(),
                job.as_str().to_owned(),
            ]
        }
        // #517: a read with no transcript yet follows the job that will
        // publish one (an interrupted job is continued).
        EngineError::TranscriptPending { job, progress, .. } => {
            vec![
                "job".to_owned(),
                match progress {
                    PendingTranscription::Interrupted => "resume",
                    PendingTranscription::Running | PendingTranscription::Queued => "status",
                }
                .to_owned(),
                job.as_str().to_owned(),
            ]
        }
        // RV-1 finding 7: the job has ended, so only cancelling it again
        // seals its revision. Q7 (0.4.1): a job of another recogniser
        // cannot be continued, so cancelling it is the way to start again.
        EngineError::RevisionLeftOpen { job, .. }
        | EngineError::JobRecordedWithAnotherRecognizer { job, .. } => {
            vec![
                "job".to_owned(),
                "cancel".to_owned(),
                job.as_str().to_owned(),
            ]
        }
        EngineError::ManagedLifecycle(refusal) => managed_lifecycle_remediation(*refusal)
            .1
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect(),
        // Q24: the command that was meant, listing what it would remove
        // without removing any, since a suggestion needs no authority.
        EngineError::UnrestrictedCleanRejected => ["session", "clean", "--expired", "--dry-run"]
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect(),
        _ => fetch_reason
            .and_then(source_fetch_command)
            .unwrap_or_default()
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect(),
    }
}

/// Q24: the answers whose code's generic sentence says the wrong thing, each
/// given the fixed sentence that says the right one.
const fn failure_case(error: &EngineError) -> Option<FailureCase> {
    match error {
        EngineError::TranscriptPending {
            progress: PendingTranscription::Running | PendingTranscription::Queued,
            ..
        } => Some(FailureCase::TranscriptNotYetAvailable),
        EngineError::TranscriptPending {
            progress: PendingTranscription::Interrupted,
            ..
        } => Some(FailureCase::TranscriptInterrupted),
        EngineError::UnrestrictedCleanRejected => Some(FailureCase::ExpiredRequired),
        _ => None,
    }
}

impl From<EngineError> for CommandFailure {
    fn from(error: EngineError) -> Self {
        let remediation = error
            .transcript_rejection()
            .map(transcript_rejection_summary)
            .or_else(|| {
                error
                    .missing_media_tool()
                    .map(|_| MEDIA_TOOLS_FOR_TRANSCRIPT_REMEDIATION.to_owned())
            })
            .or_else(|| {
                error
                    .media_tool_verification_failure()
                    .map(media_tool_verification_summary)
            })
            .or_else(|| error.non_private_folder().map(non_private_folder_summary))
            .or_else(|| {
                error
                    .search_query_rejection()
                    .map(search_query_rejection_summary)
            })
            .or_else(|| match &error {
                EngineError::OpenSession(OpenSessionError::SourceFetch(reason)) => {
                    Some(source_fetch_remediation(*reason).to_owned())
                }
                _ => None,
            })
            .or_else(|| local_asr_remediation(&error))
            .or_else(|| match &error {
                EngineError::Watch(failure) => Some(watch::remediation(*failure)),
                _ => None,
            });
        let fetch_reason = match &error {
            EngineError::OpenSession(OpenSessionError::SourceFetch(reason)) => Some(*reason),
            _ => None,
        };
        // The session first, then the job: the order an agent resolves them.
        let affected_ids = error
            .affected_session()
            .map(|session| session.as_str().to_owned())
            .into_iter()
            .chain(error.affected_job().map(|job| job.as_str().to_owned()))
            .collect();
        let suggested_command = suggested_command(&error, fetch_reason);
        Self {
            code: error.failure_code(),
            remediation,
            retry_after_ms: error.retry_after_ms(),
            affected_ids,
            suggested_command,
            data: None,
            reason: fetch_reason.map(SourceFetchReason::identifier),
            case: failure_case(&error),
            needs_confirmation: fetch_reason == Some(SourceFetchReason::WebPage),
        }
    }
}

/// Fixed-prose remediation for local speech recognition, transcript reads
/// and visual candidates; never a path, provider output or evidence text.
fn local_asr_remediation(error: &EngineError) -> Option<String> {
    match error {
        EngineError::LocalAsrToolUnavailable(_) => Some(LOCAL_ASR_TOOLS_REMEDIATION.to_owned()),
        EngineError::ModelNotSelected | EngineError::LocalAsrModelUnavailable => {
            Some(LOCAL_ASR_MODEL_REMEDIATION.to_owned())
        }
        EngineError::LocalAsrModelNotPinned => Some(UNPINNED_MODEL_REMEDIATION.to_owned()),
        EngineError::TermsNeedWhisper => Some(
            "Terms prompt only whisper.cpp, and this host recognises speech with its own recognizer, which takes no terms. Run the command without --terms."
                .to_owned(),
        ),
        EngineError::LanguageNeedsWhisper => Some(
            "Only whisper.cpp can be told a recording's language, and this host recognises speech with its own recognizer. Run the command without --language."
                .to_owned(),
        ),
        EngineError::ModelNotReviewed => Some(MODEL_NOT_REVIEWED_REMEDIATION.to_owned()),
        EngineError::LocalAsrVerificationFailed(failure) => {
            Some(local_asr_verification_summary(*failure))
        }
        EngineError::LocalAsrFailed(failure)
        | EngineError::LocalAsrOutputUnusable { failure, .. } => {
            Some(local_asr_failure_summary(*failure))
        }
        EngineError::NoAudioStream => Some(NO_AUDIO_STREAM_REMEDIATION.to_owned()),
        EngineError::TranscriptUnavailable => Some(NO_TRANSCRIPT_REMEDIATION.to_owned()),
        EngineError::TranscriptPending { progress, .. } => Some(
            match progress {
                PendingTranscription::Running => TRANSCRIPT_RUNNING_REMEDIATION,
                PendingTranscription::Queued => TRANSCRIPT_QUEUED_REMEDIATION,
                PendingTranscription::Interrupted => TRANSCRIPT_INTERRUPTED_REMEDIATION,
            }
            .to_owned(),
        ),
        EngineError::TranscriptRevisionNotFound => Some(UNKNOWN_REVISION_REMEDIATION.to_owned()),
        EngineError::SpeakerRecordNotFound => Some(NO_SPEAKER_RECORD_REMEDIATION.to_owned()),
        EngineError::SpeakerLabels(vsift::SpeakerLabelError::RangeTooLong { .. }) => {
            Some(DIARIZATION_RANGE_REMEDIATION.to_owned())
        }
        // Q1 (2026-12-03): every MISSING_CAPABILITY of transcript speakers carries
        // advice; an engine that is there but answered badly is not a missing one.
        EngineError::DiarizerUnavailable
        | EngineError::SpeakerLabels(vsift::SpeakerLabelError::Diarization(
            vsift::DiarizationRunError::EngineUnavailable,
        )) => Some(DIARIZER_REMEDIATION.to_owned()),
        EngineError::SpeakerLabels(
            vsift::SpeakerLabelError::Diarization(
                vsift::DiarizationRunError::EngineFailed
                | vsift::DiarizationRunError::UnparseableOutput,
            )
            | vsift::SpeakerLabelError::Record(vsift::DiarizationError::TurnOutsideAudio),
        ) => Some(DIARIZER_FAILED_REMEDIATION.to_owned()),
        EngineError::SpeakerLabels(vsift::SpeakerLabelError::EngineChanged) => {
            Some(DIARIZER_CHANGED_REMEDIATION.to_owned())
        }
        EngineError::VisualToolUnavailable(_) => Some(VISUAL_TOOLS_REMEDIATION.to_owned()),
        EngineError::NoVideoStream => Some(NO_VIDEO_STREAM_REMEDIATION.to_owned()),
        EngineError::Clocks(_) => Some(CLOCK_RULES_REMEDIATION.to_owned()),
        EngineError::Ocr(OcrError::RunnerUnavailable) => Some(OCR_RUNNER_REMEDIATION.to_owned()),
        EngineError::Ocr(OcrError::Cursor(_)) => Some(OCR_SEARCH_CURSOR_REMEDIATION.to_owned()),
        EngineError::Ocr(OcrError::Failed(_) | OcrError::Stopped(ScreenTextStop::Engine(_))) => {
            Some(OCR_FAILED_REMEDIATION.to_owned())
        }
        EngineError::Ocr(
            OcrError::BudgetExhausted | OcrError::Stopped(ScreenTextStop::IndexFull),
        ) => Some(OCR_INDEX_FULL_REMEDIATION.to_owned()),
        EngineError::BundleSearch(error) => bundle_search_remediation(*error).map(str::to_owned),
        EngineError::CandidateCursorWithoutIndex => Some(CANDIDATE_CURSOR_REMEDIATION.to_owned()),
        EngineError::JobBusy { .. } => Some(JOB_BUSY_REMEDIATION.to_owned()),
        EngineError::TranscriptionRunning { .. } => {
            Some(TRANSCRIPTION_RUNNING_REMEDIATION.to_owned())
        }
        EngineError::RevisionLeftOpen { .. } => Some(REVISION_LEFT_OPEN_REMEDIATION.to_owned()),
        EngineError::SpeakersRevisionOpen { .. }
        | EngineError::SpeakerLabels(vsift::SpeakerLabelError::Record(
            vsift::DiarizationError::RevisionOpen,
        )) => Some(SPEAKERS_REVISION_OPEN_REMEDIATION.to_owned()),
        EngineError::IdempotencyConflict { .. } => {
            Some(IDEMPOTENCY_CONFLICT_REMEDIATION.to_owned())
        }
        EngineError::RetranscriptionSuperseded { .. } => Some(SUPERSEDED_REMEDIATION.to_owned()),
        EngineError::JobInterrupted { .. } => Some(JOB_INTERRUPTED_REMEDIATION.to_owned()),
        EngineError::JobSessionNotOpen { .. } => Some(JOB_SESSION_NOT_OPEN_REMEDIATION.to_owned()),
        EngineError::JobNotFound => Some(UNKNOWN_JOB_REMEDIATION.to_owned()),
        EngineError::JobNotResumable { .. } => Some(JOB_NOT_RESUMABLE_REMEDIATION.to_owned()),
        EngineError::JobRecordedWithAnotherRecognizer { .. } => {
            Some(JOB_OTHER_RECOGNIZER_REMEDIATION.to_owned())
        }
        EngineError::JobCancelled { .. } => Some(JOB_CANCELLED_REMEDIATION.to_owned()),
        other => worker_remediation(other),
    }
}

/// Fixed-prose remediation for `setup install` refusals that change
/// nothing (P13): a busy or unusable managed root, no managed installation
/// here, a stale plan or digest, or a relative artifact folder.
fn install_remediation(error: &EngineError) -> Option<String> {
    let summary = match error {
        EngineError::ManagedInstallBusy => MANAGED_INSTALL_BUSY_REMEDIATION,
        EngineError::ManagedStorageUnavailable => MANAGED_STORAGE_REMEDIATION,
        EngineError::ArtifactDirectoryNotAbsolute => ARTIFACT_DIRECTORY_REMEDIATION,
        EngineError::PlanAcceptance(PlanAcceptanceError::ManagedUnavailable) => {
            MANAGED_UNAVAILABLE_REMEDIATION
        }
        EngineError::PlanAcceptance(PlanAcceptanceError::DigestMismatch)
        | EngineError::SavedPlanRejected(_) => STALE_PLAN_REMEDIATION,
        EngineError::ManagedLifecycle(refusal) => managed_lifecycle_remediation(*refusal).0,
        _ => return None,
    };
    Some(summary.to_owned())
}

/// Fixed-prose remediation for worker workspaces, admission and isolation
/// (P11).
fn worker_remediation(error: &EngineError) -> Option<String> {
    let summary = match error {
        EngineError::SessionRoot(SessionRootError::WorkspacePolicyMismatch) => {
            WORKSPACE_POLICY_MISMATCH_REMEDIATION
        }
        EngineError::SessionRoot(SessionRootError::DurabilityUnavailable) => {
            DURABILITY_UNAVAILABLE_REMEDIATION
        }
        EngineError::SessionRoot(SessionRootError::WorkspaceRootNotExplicit) => {
            WORKSPACE_ROOT_REMEDIATION
        }
        EngineError::SessionRoot(SessionRootError::OwnershipMarkerMissing) => {
            UNOWNED_SESSION_ROOT_REMEDIATION
        }
        EngineError::SessionRoot(SessionRootError::NameNotAllowed) => SESSION_ROOT_NAME_REMEDIATION,
        EngineError::SessionRoot(SessionRootError::OwnAccessMissing) => {
            SESSION_ROOT_OWN_ACCESS_REMEDIATION
        }
        EngineError::OpenSession(OpenSessionError::SourceIsLink)
        | EngineError::TranscriptSource(TranscriptSourceError::SymbolicLink) => {
            SOURCE_IS_LINK_REMEDIATION
        }
        EngineError::OpenSession(OpenSessionError::SourcePath(fault))
        | EngineError::TranscriptSource(TranscriptSourceError::SourcePath(fault)) => {
            source_path_remediation(*fault)
        }
        EngineError::OpenSession(OpenSessionError::SourceSpecialFile(_))
        | EngineError::TranscriptSource(TranscriptSourceError::SpecialFile(_)) => {
            SOURCE_SPECIAL_FILE_REMEDIATION
        }
        EngineError::OpenSession(OpenSessionError::SourceNoRoom) => SOURCE_NO_ROOM_REMEDIATION,
        EngineError::OpenSession(OpenSessionError::SourceCopyTooSlow) => {
            SOURCE_COPY_TOO_SLOW_REMEDIATION
        }
        EngineError::OpenSession(OpenSessionError::SourceCopyWouldBeTooSlow) => {
            SOURCE_COPY_WOULD_BE_TOO_SLOW_REMEDIATION
        }
        // Q24 (gap 14 of A1's run 3): a file that is not a video answered
        // `INVALID_SOURCE` with no remediation, from `watch`, `ingest` and
        // every later read that probes the source.
        EngineError::OpenSession(
            OpenSessionError::InvalidSource
            | OpenSessionError::SourceProbe(vsift::SourceProbeError::InvalidSource),
        )
        | EngineError::SourceProbe(vsift::SourceProbeError::InvalidSource)
        | EngineError::UnsupportedVideoStream => SOURCE_NOT_A_VIDEO_REMEDIATION,
        // Q24 (A1's finding 4): the one option the command needs.
        EngineError::UnrestrictedCleanRejected => SESSION_CLEAN_EXPIRED_REMEDIATION,
        EngineError::SessionNotPublished(_) => SESSION_NOT_PUBLISHED_REMEDIATION,
        EngineError::WorkspaceNotDurable => WORKSPACE_NOT_DURABLE_REMEDIATION,
        EngineError::AdmissionExceedsCapacity { .. } => ADMISSION_CAPACITY_REMEDIATION,
        EngineError::AdmissionBusy { .. } => ADMISSION_BUSY_REMEDIATION,
        EngineError::IsolationUnavailable(_) => ISOLATION_UNAVAILABLE_REMEDIATION,
        EngineError::Worker(failure) => worker::worker_failure_remediation(*failure),
        other => return install_remediation(other),
    };
    Some(summary.to_owned())
}

/// The fixed prose for a path that could not be opened as a source or a
/// supplied transcript (#369). Each fault has its own text because each has its
/// own fix; the code of all three stays the `STORAGE_IO` 0.2.0 gave (L-127).
const fn source_path_remediation(fault: SourcePathFault) -> &'static str {
    match fault {
        SourcePathFault::NotFound => SOURCE_NOT_FOUND_REMEDIATION,
        SourcePathFault::IsFolder => SOURCE_IS_FOLDER_REMEDIATION,
        SourcePathFault::AccessDenied => SOURCE_ACCESS_DENIED_REMEDIATION,
    }
}

/// Writes a result whose failure keeps what the command did (`setup
/// install`: every component; `setup remove`: every item): `--json` carries
/// it as the failure's data, and human mode renders it on stdout before the
/// error on stderr.
fn write_result_with_failure_data<StandardOutput, StandardError>(
    writer: &mut OutputWriter<StandardOutput, StandardError>,
    mode: OutputMode,
    command: CommandName,
    result: Result<OperationResponse<serde_json::Value>, CommandFailure>,
) -> ProcessExit
where
    StandardOutput: Write,
    StandardError: Write,
{
    match result {
        Err(failure) if mode == OutputMode::Human && failure.data.is_some() => {
            let code = failure.code;
            let response = failure_response(command, failure);
            let listed = match human::result(command, &response) {
                Ok(Some(text)) => writer.write_rendered_stdout(&text),
                Ok(None) | Err(_) => Ok(()),
            };
            match human::failure(&response, None) {
                Ok(text) => writer.write_rendered_stderr(&text),
                Err(_) => writer.write_safe_diagnostic(response.error_message()),
            }
            match listed {
                Ok(()) => ProcessExit::from(code.class()),
                Err(error) => {
                    writer.write_safe_diagnostic(&error.to_string());
                    ProcessExit::StorageOrIo
                }
            }
        }
        result => write_session_result(writer, mode, command, result),
    }
}

fn write_session_result<StandardOutput, StandardError, Failure>(
    writer: &mut OutputWriter<StandardOutput, StandardError>,
    mode: OutputMode,
    command: CommandName,
    result: Result<OperationResponse<serde_json::Value>, Failure>,
) -> ProcessExit
where
    StandardOutput: Write,
    StandardError: Write,
    Failure: Into<CommandFailure>,
{
    let response = match result {
        Ok(response) => response,
        Err(failure) => return write_command_failure(writer, mode, command, failure.into()),
    };
    let write = match mode {
        OutputMode::Json => writer.write_json(&response),
        OutputMode::JsonLines => writer.write_json(&TerminalEventResponse::new(response)),
        OutputMode::Human => match human::result(command, &response) {
            Ok(Some(text)) => writer.write_rendered_stdout(&text),
            // Every command that completes has a renderer since P13 PR 2b;
            // a result without one, or without its published shape, is a
            // defect, and is never printed as raw JSON.
            Ok(None) | Err(OutputError::Serialization(_)) => {
                return write_failure(writer, mode, command, FailureCode::Internal, None);
            }
            Err(error) => Err(error),
        },
    };
    match write {
        Ok(()) => ProcessExit::Success,
        Err(error) => {
            writer.write_safe_diagnostic(&error.to_string());
            ProcessExit::StorageOrIo
        }
    }
}

/// Writes a worker host's final response in human mode (P13 PR 2b): its job
/// result or batch summary on stdout, also for a failed or cancelled
/// request, then its error on stderr as every human failure is written.
/// The host's exit status is its own; this answers only whether the text
/// was written.
///
/// # Errors
///
/// [`OutputError::Serialization`] when the response does not have its
/// published shape (a defect), [`OutputError::TooLarge`] when its text
/// exceeds the result budget, and [`OutputError::Io`] when stdout fails.
fn write_human_host<StandardOutput, StandardError>(
    writer: &mut OutputWriter<StandardOutput, StandardError>,
    command: CommandName,
    response: &OperationResponse<serde_json::Value>,
) -> Result<(), OutputError>
where
    StandardOutput: Write,
    StandardError: Write,
{
    let text = human::host(command, response)?;
    if let Some(result) = &text.result {
        writer.write_rendered_stdout(result)?;
    }
    if let Some(failure) = &text.failure {
        writer.write_rendered_stderr(failure);
    }
    Ok(())
}

/// The exit of a worker host whose final response could not be written. A
/// response without its published shape is a defect: the `INTERNAL` failure
/// is written instead (never the decoder's message, which may quote the
/// response), exit 1. Anything else is an output failure, exit 7.
fn host_write_failure<StandardOutput, StandardError>(
    writer: &mut OutputWriter<StandardOutput, StandardError>,
    command: CommandName,
    error: &OutputError,
) -> ProcessExit
where
    StandardOutput: Write,
    StandardError: Write,
{
    match error {
        OutputError::Serialization(_) => write_failure(
            writer,
            OutputMode::Human,
            command,
            FailureCode::Internal,
            None,
        ),
        OutputError::TooLarge | OutputError::Io(_) => {
            writer.write_safe_diagnostic(&error.to_string());
            ProcessExit::StorageOrIo
        }
    }
}

/// Writes an evidence stream in `--events jsonl` mode: its evidence events in
/// order, then its terminal event. A failure before the stream exists is the
/// usual single terminal failure event.
fn write_evidence_stream<StandardOutput, StandardError, Stream>(
    writer: &mut OutputWriter<StandardOutput, StandardError>,
    command: CommandName,
    result: Result<Stream, CommandFailure>,
) -> ProcessExit
where
    StandardOutput: Write,
    StandardError: Write,
    Stream: EvidenceStream,
{
    let stream = match result {
        Ok(stream) => stream,
        Err(failure) => {
            return write_command_failure(writer, OutputMode::JsonLines, command, failure);
        }
    };
    let mut lines = JsonLines::new();
    let assembled = stream
        .records()
        .iter()
        .try_for_each(|record| lines.push(record))
        .and_then(|()| lines.push(stream.terminal()));
    match assembled.and_then(|()| writer.write_json_lines(&lines)) {
        Ok(()) => ProcessExit::Success,
        Err(error) => {
            writer.write_safe_diagnostic(&error.to_string());
            ProcessExit::StorageOrIo
        }
    }
}

fn detect_requested_mode(arguments: &[OsString]) -> OutputMode {
    let wants_json = arguments.iter().any(|argument| argument == "--json");
    let wants_json_lines = arguments
        .iter()
        .any(|argument| argument == "--events=jsonl")
        || arguments
            .windows(2)
            .any(|pair| pair[0] == "--events" && pair[1] == "jsonl");
    match (wants_json, wants_json_lines) {
        (true, _) => OutputMode::Json,
        (false, true) => OutputMode::JsonLines,
        (false, false) => OutputMode::Human,
    }
}

fn write_help_or_version<StandardOutput, StandardError>(
    writer: &mut OutputWriter<StandardOutput, StandardError>,
    value: &str,
) -> ProcessExit
where
    StandardOutput: Write,
    StandardError: Write,
{
    match writer.write_trusted_stdout(value) {
        Ok(()) => ProcessExit::Success,
        Err(error) => {
            writer.write_safe_diagnostic(&error.to_string());
            ProcessExit::StorageOrIo
        }
    }
}

/// Writes a failure that may carry a typed remediation.
fn write_command_failure<StandardOutput, StandardError>(
    writer: &mut OutputWriter<StandardOutput, StandardError>,
    mode: OutputMode,
    command: CommandName,
    failure: CommandFailure,
) -> ProcessExit
where
    StandardOutput: Write,
    StandardError: Write,
{
    write_failure_with_detail(writer, mode, command, failure, None)
}

/// Writes a failure; in human mode with `detail` after its message.
///
/// The JSON modes write the one failure result (or its terminal event);
/// human mode renders the same facts on stderr through [`human::failure`].
/// Should that text not fit its budget, the fixed message alone is written
/// instead.
fn write_failure_with_detail<StandardOutput, StandardError>(
    writer: &mut OutputWriter<StandardOutput, StandardError>,
    mode: OutputMode,
    command: CommandName,
    failure: CommandFailure,
    detail: Option<HumanDetail<'_>>,
) -> ProcessExit
where
    StandardOutput: Write,
    StandardError: Write,
{
    let code = failure.code;
    let response = failure_response(command, failure);
    let result = match mode {
        OutputMode::Human => {
            match human::failure(&response, detail) {
                Ok(text) => writer.write_rendered_stderr(&text),
                Err(_) => writer.write_safe_diagnostic(response.error_message()),
            }
            Ok(())
        }
        OutputMode::Json => writer.write_json(&response),
        OutputMode::JsonLines => writer.write_json(&TerminalEventResponse::new(response)),
    };
    if let Err(error) = result {
        writer.write_safe_diagnostic(&error.to_string());
        ProcessExit::StorageOrIo
    } else {
        ProcessExit::from(code.class())
    }
}

/// The failure result of `command`: its code with the typed remediation,
/// suggested command, affected identifiers and retry hint it carries.
fn failure_response(
    command: CommandName,
    failure: CommandFailure,
) -> OperationResponse<serde_json::Value> {
    let affected: Vec<&str> = failure.affected_ids.iter().map(String::as_str).collect();
    let suggested: Vec<&str> = failure
        .suggested_command
        .iter()
        .map(String::as_str)
        .collect();
    let mut response = match failure.remediation {
        Some(summary) if !suggested.is_empty() => {
            OperationResponse::failure_with_suggested_command(
                command.identifier(),
                failure.code,
                summary,
                &suggested,
            )
        }
        Some(summary) => {
            OperationResponse::failure_with_remediation(command.identifier(), failure.code, summary)
        }
        None => OperationResponse::failure(command.identifier(), failure.code),
    }
    .with_affected_ids(&affected);
    if let Some(retry_after_ms) = failure.retry_after_ms {
        response = response.with_retry_after(retry_after_ms);
    }
    if let Some(data) = failure.data {
        response = response.with_failure_value(*data);
    }
    if let Some(reason) = failure.reason {
        response = response.with_error_reason(reason);
    }
    if failure.needs_confirmation {
        response = response.requiring_user_confirmation();
    }
    if let Some(case) = failure.case {
        response = response.with_failure_case(case);
    }
    response
}

/// Writes a failure that is its code alone.
fn write_failure<StandardOutput, StandardError>(
    writer: &mut OutputWriter<StandardOutput, StandardError>,
    mode: OutputMode,
    command: CommandName,
    code: FailureCode,
    detail: Option<HumanDetail<'_>>,
) -> ProcessExit
where
    StandardOutput: Write,
    StandardError: Write,
{
    write_failure_with_detail(writer, mode, command, CommandFailure::from(code), detail)
}

#[cfg(test)]
mod tests {
    use vsift::{
        EngineError, EnginePorts, FailureCode, JobId, OpenSessionError, PendingTranscription,
        SourcePathFault, SpecialFileKind, TranscriptSourceError,
    };
    use vsift_contract::{
        CommandName, IDEMPOTENCY_CONFLICT_REMEDIATION, JOB_BUSY_REMEDIATION,
        JOB_OTHER_RECOGNIZER_REMEDIATION, SOURCE_ACCESS_DENIED_REMEDIATION,
        SOURCE_COPY_TOO_SLOW_REMEDIATION, SOURCE_COPY_WOULD_BE_TOO_SLOW_REMEDIATION,
        SOURCE_IS_FOLDER_REMEDIATION, SOURCE_NO_ROOM_REMEDIATION, SOURCE_NOT_A_VIDEO_REMEDIATION,
        SOURCE_NOT_FOUND_REMEDIATION, SOURCE_SPECIAL_FILE_REMEDIATION,
        TRANSCRIPT_INTERRUPTED_REMEDIATION, TRANSCRIPT_QUEUED_REMEDIATION,
        TRANSCRIPT_RUNNING_REMEDIATION, TRANSCRIPTION_RUNNING_REMEDIATION,
    };

    use super::{
        CommandFailure, Interruption, OutputMode, OutputWriter, ProcessExit, execute_with,
        write_command_failure,
    };

    /// Q1 (2026-12-03): a whole-recording `transcript speakers` failed with
    /// `MISSING_CAPABILITY` and no advice, which read as a missing tool. The
    /// published codes stay; every `MISSING_CAPABILITY` of the command now says
    /// what happened and what to do, and a turn outside the audio is not told to
    /// install a tool that is there.
    #[test]
    fn every_missing_capability_of_transcript_speakers_has_its_own_remediation() {
        use vsift::{DiarizationError, DiarizationRunError, SpeakerLabelError};
        use vsift_contract::{
            DIARIZER_CHANGED_REMEDIATION, DIARIZER_FAILED_REMEDIATION, DIARIZER_REMEDIATION,
        };

        for (error, remediation) in [
            (EngineError::DiarizerUnavailable, DIARIZER_REMEDIATION),
            (
                EngineError::SpeakerLabels(SpeakerLabelError::Diarization(
                    DiarizationRunError::EngineUnavailable,
                )),
                DIARIZER_REMEDIATION,
            ),
            (
                EngineError::SpeakerLabels(SpeakerLabelError::Diarization(
                    DiarizationRunError::EngineFailed,
                )),
                DIARIZER_FAILED_REMEDIATION,
            ),
            (
                EngineError::SpeakerLabels(SpeakerLabelError::Diarization(
                    DiarizationRunError::UnparseableOutput,
                )),
                DIARIZER_FAILED_REMEDIATION,
            ),
            (
                EngineError::SpeakerLabels(SpeakerLabelError::Record(
                    DiarizationError::TurnOutsideAudio,
                )),
                DIARIZER_FAILED_REMEDIATION,
            ),
            (
                EngineError::SpeakerLabels(SpeakerLabelError::EngineChanged),
                DIARIZER_CHANGED_REMEDIATION,
            ),
        ] {
            let label = error.to_string();
            assert_eq!(
                error.failure_code(),
                FailureCode::MissingCapability,
                "{label}"
            );
            assert_eq!(
                CommandFailure::from(error).summary(),
                Some(remediation),
                "{label}"
            );
        }
        assert!(!DIARIZER_FAILED_REMEDIATION.contains("need the speaker-diarization tool"));
        assert!(DIARIZER_FAILED_REMEDIATION.starts_with("Nothing is missing:"));
        assert!(DIARIZER_FAILED_REMEDIATION.contains("setup check"));
    }

    /// #369: an ingest whose path names no file, names a folder, or may not be
    /// read keeps the code 0.2.0 gave it, `STORAGE_IO`, and its exit status (7;
    /// changing a published code is not additive within v1, known limit L-127),
    /// and gains the remediation of its own cause. The video's path and a
    /// supplied transcript's path are answered alike. The whole answer is the
    /// published example, in JSON and for a person.
    #[test]
    fn a_source_path_that_could_not_be_opened_keeps_its_code_and_says_which_cause()
    -> Result<(), Box<dyn std::error::Error>> {
        for (fault, remediation, example) in [
            (
                SourcePathFault::NotFound,
                SOURCE_NOT_FOUND_REMEDIATION,
                "ingest-source-not-found.json",
            ),
            (
                SourcePathFault::IsFolder,
                SOURCE_IS_FOLDER_REMEDIATION,
                "ingest-source-is-folder.json",
            ),
            (
                SourcePathFault::AccessDenied,
                SOURCE_ACCESS_DENIED_REMEDIATION,
                "ingest-source-access-denied.json",
            ),
        ] {
            let published: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../schemas/v1/examples")
                    .join(example),
            )?)?;
            for error in [
                EngineError::OpenSession(OpenSessionError::SourcePath(fault)),
                EngineError::TranscriptSource(TranscriptSourceError::SourcePath(fault)),
            ] {
                assert_eq!(error.failure_code(), FailureCode::StorageIo, "{fault}");
                let failure = || CommandFailure::from(error.clone());
                assert_eq!(failure().summary(), Some(remediation), "{fault}");

                let mut stdout = Vec::new();
                let mut stderr = Vec::new();
                let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
                let written = write_command_failure(
                    &mut writer,
                    OutputMode::Json,
                    CommandName::Ingest,
                    failure(),
                );
                assert_eq!(written, ProcessExit::StorageOrIo, "{fault}");
                assert_eq!(written.code(), 7, "{fault}");
                assert_eq!(stderr, [] as [u8; 0]);
                let value: serde_json::Value = serde_json::from_slice(&stdout)?;
                assert_eq!(value, published, "{fault}");

                let mut stdout = Vec::new();
                let mut stderr = Vec::new();
                let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
                let written = write_command_failure(
                    &mut writer,
                    OutputMode::Human,
                    CommandName::Ingest,
                    failure(),
                );
                assert_eq!(written, ProcessExit::StorageOrIo, "{fault}");
                assert_eq!(stdout, [] as [u8; 0]);
                assert_eq!(
                    String::from_utf8(stderr)?,
                    format!(
                        "Error: Storage or output I/O prevented completion. (STORAGE_IO)\nFix: {remediation}\n"
                    ),
                    "{fault}"
                );
            }
        }

        // The failure that has no typed cause is what it was: the same code and
        // no remediation, so only a cause the system named gets a text.
        let untyped = CommandFailure::from(EngineError::OpenSession(OpenSessionError::SourceIo));
        assert_eq!(untyped.code, FailureCode::StorageIo);
        assert_eq!(untyped.summary(), None);
        Ok(())
    }

    /// #264: a named pipe, a device or a socket named as the video or as a
    /// supplied transcript is refused before anything opens it. Each keeps the
    /// code it had (a pipe and a device `INVALID_SOURCE`, exit 3; a socket
    /// `STORAGE_IO`, exit 7; changing a published code is not additive within
    /// v1, known limit L-127) and gains one remediation that says what it is.
    /// The whole answer is the published example.
    #[test]
    fn a_special_file_keeps_its_code_and_says_it_is_not_a_regular_file()
    -> Result<(), Box<dyn std::error::Error>> {
        for kind in SpecialFileKind::ALL {
            let (code, exit, example) = match kind {
                SpecialFileKind::NamedPipe | SpecialFileKind::Device => (
                    FailureCode::InvalidSource,
                    ProcessExit::Source,
                    "ingest-source-special-file.json",
                ),
                SpecialFileKind::Socket => (
                    FailureCode::StorageIo,
                    ProcessExit::StorageOrIo,
                    "ingest-source-socket.json",
                ),
            };
            let published: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../schemas/v1/examples")
                    .join(example),
            )?)?;
            for error in [
                EngineError::OpenSession(OpenSessionError::SourceSpecialFile(kind)),
                EngineError::TranscriptSource(TranscriptSourceError::SpecialFile(kind)),
            ] {
                assert_eq!(error.failure_code(), code, "{kind}");
                let failure = CommandFailure::from(error);
                assert_eq!(
                    failure.summary(),
                    Some(SOURCE_SPECIAL_FILE_REMEDIATION),
                    "{kind}"
                );
                let mut stdout = Vec::new();
                let mut stderr = Vec::new();
                let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
                let written = write_command_failure(
                    &mut writer,
                    OutputMode::Json,
                    CommandName::Ingest,
                    failure,
                );
                assert_eq!(written, exit, "{kind}");
                assert_eq!(stderr, [] as [u8; 0]);
                let value: serde_json::Value = serde_json::from_slice(&stdout)?;
                assert_eq!(value, published, "{kind}");
            }
        }
        Ok(())
    }

    /// #266: an ingest whose source does not fit the session root's filesystem
    /// keeps the code the CLI path gave, `STORAGE_IO` (exit 7; changing a
    /// published code is not additive within v1, known limit L-127), with a
    /// remediation that says what happened and what to do, and not a bare
    /// `STORAGE_IO` or an `INTEGRITY_FAILURE`.
    #[test]
    fn a_source_that_does_not_fit_the_root_keeps_its_code_and_says_what_to_do()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
        let written = write_command_failure(
            &mut writer,
            OutputMode::Json,
            CommandName::Ingest,
            CommandFailure::from(EngineError::OpenSession(OpenSessionError::SourceNoRoom)),
        );
        assert_eq!(written, ProcessExit::StorageOrIo);
        let value: serde_json::Value = serde_json::from_slice(&stdout)?;
        assert_eq!(value["error"]["code"], "STORAGE_IO");
        assert_eq!(
            value["error"]["remediation"][0]["summary"],
            SOURCE_NO_ROOM_REMEDIATION
        );
        Ok(())
    }

    /// #325: an ingest whose copy of the video outran the ten-minute limit
    /// keeps its published code, `INVALID_SOURCE`, and its exit status (3;
    /// changing a published code is not additive within v1, known limit
    /// L-127), and gains the remediation that says the copy was slow and the
    /// video was not judged. Before the typed cause the same failure was a
    /// bare `INVALID_SOURCE` with no remediation at all. The whole answer is
    /// the published example, in JSON and for a person.
    #[test]
    fn a_source_copy_that_was_too_slow_keeps_its_code_and_says_what_happened()
    -> Result<(), Box<dyn std::error::Error>> {
        let example: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../schemas/v1/examples/ingest-copy-too-slow.json"),
        )?)?;
        let too_slow = || {
            CommandFailure::from(EngineError::OpenSession(
                OpenSessionError::SourceCopyTooSlow,
            ))
        };
        assert_eq!(too_slow().summary(), Some(SOURCE_COPY_TOO_SLOW_REMEDIATION));

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
        let written = write_command_failure(
            &mut writer,
            OutputMode::Json,
            CommandName::Ingest,
            too_slow(),
        );
        assert_eq!(written, ProcessExit::Source);
        assert_eq!(written.code(), 3);
        assert_eq!(stderr, [] as [u8; 0]);
        let value: serde_json::Value = serde_json::from_slice(&stdout)?;
        assert_eq!(value, example);

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
        let written = write_command_failure(
            &mut writer,
            OutputMode::Human,
            CommandName::Ingest,
            too_slow(),
        );
        assert_eq!(written, ProcessExit::Source);
        assert_eq!(stdout, [] as [u8; 0]);
        let text = String::from_utf8(stderr)?;
        assert_eq!(
            text,
            format!(
                "Error: The source is invalid or unsupported. (INVALID_SOURCE)\nFix: {SOURCE_COPY_TOO_SLOW_REMEDIATION}\n"
            )
        );

        // An invalid source proper keeps its code and has no remediation that
        // talks about a copy; since Q24 (gap 14 of A1's run 3) it has the one
        // that says what VSift opens, where it had none.
        let invalid =
            CommandFailure::from(EngineError::OpenSession(OpenSessionError::InvalidSource));
        assert_eq!(invalid.code, FailureCode::InvalidSource);
        assert_eq!(invalid.summary(), Some(SOURCE_NOT_A_VIDEO_REMEDIATION));
        assert!(!SOURCE_NOT_A_VIDEO_REMEDIATION.contains("copy"));

        // The limit the text names is the limit the copy has.
        assert_eq!(
            vsift_infrastructure::MAX_SOURCE_READ_DURATION,
            std::time::Duration::from_mins(10)
        );
        assert!(SOURCE_COPY_TOO_SLOW_REMEDIATION.contains("ten-minute limit"));
        Ok(())
    }

    /// #370: a media command refused while a transcription of its session
    /// runs is still `BUSY` (exit 4, retryable, the two-second hint), and now
    /// names the session and the job in `affected_ids`, says that retrying at
    /// once will not help, and suggests the job's `job status`.
    #[test]
    fn a_media_command_during_a_transcription_names_the_job()
    -> Result<(), Box<dyn std::error::Error>> {
        let session = vsift::SessionId::parse("ses_0123456789abcdef0123456789abcdef")?;
        let job = JobId::parse("job_0123456789abcdef0123456789abcdef")?;
        for command in [
            CommandName::FrameGet,
            CommandName::Candidates,
            CommandName::Audio,
        ] {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
            let written = write_command_failure(
                &mut writer,
                OutputMode::Json,
                command,
                CommandFailure::from(EngineError::TranscriptionRunning {
                    session: session.clone(),
                    job: job.clone(),
                }),
            );
            assert_eq!(written, ProcessExit::Retryable);
            let value: serde_json::Value = serde_json::from_slice(&stdout)?;
            assert_eq!(value["error"]["code"], "BUSY");
            assert_eq!(value["error"]["retryable"], true);
            assert_eq!(value["error"]["retry_after_ms"], 2_000);
            assert_eq!(
                value["error"]["affected_ids"],
                serde_json::json!([session.as_str(), job.as_str()])
            );
            assert_eq!(
                value["error"]["remediation"][0]["summary"],
                TRANSCRIPTION_RUNNING_REMEDIATION
            );
            assert_eq!(
                value["error"]["remediation"][0]["command"],
                serde_json::json!({"executable": "vsift", "arguments": ["job", "status", job.as_str()]})
            );
        }
        Ok(())
    }

    /// `0.4.1` (story Q7): `job resume` of a job recorded with another
    /// recogniser, as after the upgrade that changed the decoding profile to
    /// `r0-v2`, is `INVALID_ARGUMENT` (exit 2, not retryable), the code `job
    /// resume` gives every job it cannot continue. It names the session and
    /// the job, says why, and suggests the job's `job cancel`, after which the
    /// original command starts afresh. Before, the resume silently started a
    /// fresh job, or answered `BUSY` as if the job were running.
    #[test]
    fn a_resume_of_a_job_of_another_recogniser_says_to_cancel_and_start_again()
    -> Result<(), Box<dyn std::error::Error>> {
        let session = vsift::SessionId::parse("ses_0123456789abcdef0123456789abcdef")?;
        let job = JobId::parse("job_0123456789abcdef0123456789abcdef")?;
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
        let written = write_command_failure(
            &mut writer,
            OutputMode::Json,
            CommandName::JobResume,
            CommandFailure::from(EngineError::JobRecordedWithAnotherRecognizer {
                session: session.clone(),
                job: job.clone(),
            }),
        );
        assert_eq!(written, ProcessExit::UsageOrCapability);
        assert_eq!(written.code(), 2);
        let value: serde_json::Value = serde_json::from_slice(&stdout)?;
        assert_eq!(value["status"], "failed");
        assert_eq!(value["error"]["code"], "INVALID_ARGUMENT");
        // The envelope's message is the code's fixed sentence, as for every
        // `INVALID_ARGUMENT`; the engine's own sentence is the error's text.
        assert_eq!(
            value["error"]["message"],
            "The arguments of this request are invalid."
        );
        assert_eq!(
            EngineError::JobRecordedWithAnotherRecognizer {
                session: session.clone(),
                job: job.clone(),
            }
            .to_string(),
            "the job was recorded with another recogniser and cannot be continued"
        );
        assert_eq!(value["error"]["retryable"], false);
        assert!(value["error"]["retry_after_ms"].is_null());
        assert_eq!(
            value["error"]["affected_ids"],
            serde_json::json!([session.as_str(), job.as_str()])
        );
        assert_eq!(
            value["error"]["remediation"][0]["summary"],
            JOB_OTHER_RECOGNIZER_REMEDIATION
        );
        assert_eq!(
            value["error"]["remediation"][0]["command"],
            serde_json::json!({"executable": "vsift", "arguments": ["job", "cancel", job.as_str()]})
        );
        Ok(())
    }

    /// #517, Q24 (#724): a read of a session with no transcript yet, while a
    /// transcription of it is pending, names the job, with the remediation of
    /// its state and `job status` (`job resume` when it was interrupted),
    /// never `transcript retranscribe`. A running or queued job answers `BUSY`
    /// (exit 4, retryable, `retry_after_ms` 5 000), the one deliberate change
    /// of a published v1 code (L-127); an interrupted one keeps
    /// `INVALID_ARGUMENT` (exit 2). Neither message names a command line.
    #[test]
    fn a_read_with_no_transcript_names_the_pending_job() -> Result<(), Box<dyn std::error::Error>> {
        let session = vsift::SessionId::parse("ses_0123456789abcdef0123456789abcdef")?;
        let job = JobId::parse("job_0123456789abcdef0123456789abcdef")?;
        for (progress, remediation, verb, code, exit, message) in [
            (
                PendingTranscription::Running,
                TRANSCRIPT_RUNNING_REMEDIATION,
                "status",
                "BUSY",
                4,
                "The transcript is not available yet.",
            ),
            (
                PendingTranscription::Queued,
                TRANSCRIPT_QUEUED_REMEDIATION,
                "status",
                "BUSY",
                4,
                "The transcript is not available yet.",
            ),
            (
                PendingTranscription::Interrupted,
                TRANSCRIPT_INTERRUPTED_REMEDIATION,
                "resume",
                "INVALID_ARGUMENT",
                2,
                "The transcript is not available: its transcription was interrupted.",
            ),
        ] {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
            let written = write_command_failure(
                &mut writer,
                OutputMode::Json,
                CommandName::TranscriptGet,
                CommandFailure::from(EngineError::TranscriptPending {
                    session: session.clone(),
                    job: job.clone(),
                    progress,
                }),
            );
            assert_eq!(written.code(), exit, "{progress:?}");
            let value: serde_json::Value = serde_json::from_slice(&stdout)?;
            assert_eq!(value["error"]["code"], code, "{progress:?}");
            assert_eq!(value["error"]["message"], message, "{progress:?}");
            assert_eq!(value["error"]["retryable"], code == "BUSY");
            assert_eq!(
                value["error"]["retry_after_ms"],
                if code == "BUSY" {
                    serde_json::json!(5_000)
                } else {
                    serde_json::Value::Null
                }
            );
            assert_eq!(
                value["error"]["affected_ids"],
                serde_json::json!([session.as_str(), job.as_str()])
            );
            assert_eq!(value["error"]["remediation"][0]["summary"], remediation);
            assert!(!remediation.contains("retranscribe"));
            assert_eq!(
                value["error"]["remediation"][0]["command"],
                serde_json::json!({"executable": "vsift", "arguments": ["job", verb, job.as_str()]})
            );
        }
        Ok(())
    }

    /// #325, the first step: a copy stopped early because it would not fit
    /// the ten minutes keeps the same code and exit status (`INVALID_SOURCE`,
    /// 3) and has its own remediation, whose first sentence says the copy
    /// would take longer, not that it took ten minutes. The whole answer is the
    /// published example, in JSON and for a person.
    #[test]
    fn a_source_copy_stopped_early_keeps_its_code_and_says_it_would_not_fit()
    -> Result<(), Box<dyn std::error::Error>> {
        let example: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../schemas/v1/examples/ingest-copy-stopped-early.json"),
        )?)?;
        let early = || {
            CommandFailure::from(EngineError::OpenSession(
                OpenSessionError::SourceCopyWouldBeTooSlow,
            ))
        };
        assert_eq!(
            early().summary(),
            Some(SOURCE_COPY_WOULD_BE_TOO_SLOW_REMEDIATION)
        );
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
        let written =
            write_command_failure(&mut writer, OutputMode::Json, CommandName::Ingest, early());
        assert_eq!(written, ProcessExit::Source);
        assert_eq!(stderr, [] as [u8; 0]);
        let value: serde_json::Value = serde_json::from_slice(&stdout)?;
        assert_eq!(value, example);

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
        let written =
            write_command_failure(&mut writer, OutputMode::Human, CommandName::Ingest, early());
        assert_eq!(written, ProcessExit::Source);
        assert_eq!(stdout, [] as [u8; 0]);
        assert_eq!(
            String::from_utf8(stderr)?,
            format!(
                "Error: The source is invalid or unsupported. (INVALID_SOURCE)\nFix: {SOURCE_COPY_WOULD_BE_TOO_SLOW_REMEDIATION}\n"
            )
        );
        assert!(SOURCE_COPY_WOULD_BE_TOO_SLOW_REMEDIATION.contains("ten-minute limit"));
        assert!(
            SOURCE_COPY_WOULD_BE_TOO_SLOW_REMEDIATION
                .starts_with("Copying this video into VSift's session would take longer")
        );
        Ok(())
    }

    /// P10 PR 2: a busy job's failure names the job and a retry hint; an
    /// idempotency conflict names the job, has no hint and exits 2.
    #[test]
    fn job_failures_carry_their_job_and_retry_hint() -> Result<(), Box<dyn std::error::Error>> {
        let job = JobId::parse("job_0123456789abcdef0123456789abcdef")?;
        for (error, exit, retry, remediation) in [
            (
                EngineError::JobBusy { job: job.clone() },
                ProcessExit::Retryable,
                serde_json::json!(2_000),
                JOB_BUSY_REMEDIATION,
            ),
            (
                EngineError::IdempotencyConflict { job: job.clone() },
                ProcessExit::UsageOrCapability,
                serde_json::Value::Null,
                IDEMPOTENCY_CONFLICT_REMEDIATION,
            ),
        ] {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
            let written = write_command_failure(
                &mut writer,
                OutputMode::Json,
                CommandName::TranscriptRetranscribe,
                CommandFailure::from(error),
            );
            assert_eq!(written, exit);
            let value: serde_json::Value = serde_json::from_slice(&stdout)?;
            assert_eq!(value["error"]["retry_after_ms"], retry);
            assert_eq!(
                value["error"]["affected_ids"],
                serde_json::json!([job.as_str()])
            );
            assert_eq!(value["error"]["remediation"][0]["summary"], remediation);
        }
        Ok(())
    }

    #[tokio::test]
    async fn root_and_setup_help_show_help_without_side_effects()
    -> Result<(), Box<dyn std::error::Error>> {
        for (arguments, expected) in [
            (vec!["vsift"], "New here?"),
            (vec!["vsift", "setup", "--help"], "Usage:"),
        ] {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let exit = execute_with(
                arguments,
                &mut stdout,
                &mut stderr,
                EnginePorts::system(),
                Interruption::Default,
            )
            .await;

            assert_eq!(exit, ProcessExit::Success);
            assert!(String::from_utf8(stdout)?.contains(expected));
            assert_eq!(stderr, [] as [u8; 0]);
        }
        Ok(())
    }

    #[tokio::test]
    async fn explicit_json_parse_failure_is_one_machine_readable_result()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();

        let exit = execute_with(
            ["vsift", "--json", "unknown-command"],
            &mut stdout,
            &mut stderr,
            EnginePorts::system(),
            Interruption::Default,
        )
        .await;
        let value: serde_json::Value = serde_json::from_slice(&stdout)?;

        assert_eq!(exit, ProcessExit::UsageOrCapability);
        assert_eq!(stdout.last(), Some(&b'\n'));
        assert!(!stdout[..stdout.len().saturating_sub(1)].contains(&b'\n'));
        assert_eq!(value["error"]["code"], "INVALID_ARGUMENT");
        assert_eq!(stderr, [] as [u8; 0]);
        Ok(())
    }

    #[tokio::test]
    async fn install_reports_an_unreadable_plan_without_changing_anything()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();

        let exit = execute_with(
            [
                "vsift",
                "setup",
                "install",
                "--plan",
                "missing.json",
                "--accept-plan",
                "unknown",
                "--json",
            ],
            &mut stdout,
            &mut stderr,
            EnginePorts::system(),
            Interruption::Default,
        )
        .await;
        let value: serde_json::Value = serde_json::from_slice(&stdout)?;

        assert_eq!(exit, ProcessExit::StorageOrIo);
        assert_eq!(value["command"], "setup.install");
        assert_eq!(value["error"]["code"], "STORAGE_IO");
        assert_eq!(stderr, [] as [u8; 0]);
        Ok(())
    }
}

/// The line before a fetch. The session root here is not absolute, which the
/// engine refuses first, so nothing is sent, read or created.
#[cfg(test)]
mod fetch_notice {
    use clap::Parser;
    use vsift::{Cancellation, EnginePorts, HostIsolation};

    use super::{
        Cli, Command, Interruption, OutputMode, OutputWriter, compose_engine, ingest,
        live_line::LiveLine, live_line_for,
    };

    const NOTICE: &str =
        "Fetching the video. A long one can take several minutes; VSift stops the download after ";
    const LINK: &str = "https://videos.example.invalid/a.mp4?token=SENTINEL";

    /// Standard output and standard error of one `ingest` with `line`.
    async fn run(
        arguments: &[&str],
        mode: OutputMode,
        line: LiveLine,
    ) -> Result<(String, String), Box<dyn std::error::Error>> {
        let cli = Cli::try_parse_from(["vsift", "ingest"].iter().chain(arguments))?;
        let Some(Command::Ingest(arguments)) = cli.command else {
            return Err("not an ingest".into());
        };
        let engine = compose_engine(
            Some("not-absolute".into()),
            HostIsolation::ProcessOnly,
            EnginePorts::system(),
        );
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let mut writer = OutputWriter::new(&mut stdout, &mut stderr);
        ingest(
            &engine,
            arguments,
            &Cancellation::new(),
            (mode, line),
            &mut writer,
        )
        .await;
        Ok((String::from_utf8(stdout)?, String::from_utf8(stderr)?))
    }

    #[tokio::test]
    async fn a_terminal_reads_one_line_with_the_limit_in_force()
    -> Result<(), Box<dyn std::error::Error>> {
        for (limit, words) in [
            (None, "30 minutes."),
            (Some("60"), "1 minute."),
            (Some("90"), "90 seconds."),
            (Some("14400"), "240 minutes."),
        ] {
            let mut arguments = vec!["--url", LINK];
            if let Some(limit) = limit {
                arguments.extend(["--max-download-seconds", limit]);
            }
            let (stdout, stderr) = run(&arguments, OutputMode::Human, LiveLine::Shown).await?;
            assert_eq!(stdout, "", "{words}");
            assert_eq!(
                stderr.lines().next(),
                Some(format!("{NOTICE}{words}").as_str())
            );
            assert_eq!(stderr.matches(NOTICE).count(), 1, "{stderr}");
            assert!(stderr.contains("\nError: "), "{stderr}");
            assert!(!stderr.contains("SENTINEL"), "the link was printed");
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_refused_link_and_a_hidden_line_say_nothing() -> Result<(), Box<dyn std::error::Error>>
    {
        for (link, mode, line) in [
            (
                "http://videos.example.invalid/a.mp4",
                OutputMode::Human,
                LiveLine::Shown,
            ),
            (LINK, OutputMode::Human, LiveLine::Hidden),
            (LINK, OutputMode::Json, LiveLine::Hidden),
        ] {
            let (stdout, stderr) = run(&["--url", link], mode, line).await?;
            assert!(!stdout.contains(NOTICE) && !stderr.contains(NOTICE));
        }
        Ok(())
    }

    #[test]
    fn only_readable_text_on_a_terminal_shows_a_line() {
        for (mode, interruption, terminal, expected) in [
            (
                OutputMode::Human,
                Interruption::Trapped,
                true,
                LiveLine::Shown,
            ),
            (
                OutputMode::Human,
                Interruption::Trapped,
                false,
                LiveLine::Hidden,
            ),
            (
                OutputMode::Json,
                Interruption::Trapped,
                true,
                LiveLine::Hidden,
            ),
            (
                OutputMode::JsonLines,
                Interruption::Trapped,
                true,
                LiveLine::Hidden,
            ),
            (
                OutputMode::Human,
                Interruption::Default,
                true,
                LiveLine::Hidden,
            ),
        ] {
            assert_eq!(live_line_for(mode, interruption, terminal), expected);
        }
    }
}

#[cfg(test)]
mod web_page_failure {
    use vsift::{EngineError, OpenSessionError, SourceFetchReason};
    use vsift_contract::CommandName;

    use super::{CommandFailure, failure_response};

    fn answer(reason: SourceFetchReason) -> Result<serde_json::Value, serde_json::Error> {
        let failure = CommandFailure::from(EngineError::OpenSession(
            OpenSessionError::SourceFetch(reason),
        ));
        serde_json::to_value(failure_response(CommandName::Ingest, failure))
    }

    /// Adding the optional component is the user's decision (ADR 0028
    /// section 4.7), wherever the remediation sends them.
    #[test]
    fn a_web_page_asks_the_user_and_no_other_reason_does() -> Result<(), serde_json::Error> {
        let refused = answer(SourceFetchReason::WebPage)?;
        let remediation = &refused["error"]["remediation"][0];
        assert_eq!(refused["error"]["reason"], "web_page");
        assert_eq!(remediation["required_authority"], "user_confirmation");
        if vsift_contract::MANAGED_YT_DLP_OFFERED {
            assert_eq!(
                remediation["command"]["arguments"],
                serde_json::json!([
                    "setup",
                    "plan",
                    "--profile",
                    "desktop",
                    "--include",
                    "online_links"
                ])
            );
        } else {
            assert!(remediation["command"].is_null());
            assert!(
                remediation["summary"]
                    .as_str()
                    .is_some_and(|summary| summary.contains("setup configure yt-dlp"))
            );
        }
        for reason in SourceFetchReason::ALL {
            if reason != SourceFetchReason::WebPage {
                let refused = answer(reason)?;
                assert_eq!(
                    refused["error"]["remediation"][0]["required_authority"], "none",
                    "{reason:?}"
                );
            }
        }
        Ok(())
    }
}

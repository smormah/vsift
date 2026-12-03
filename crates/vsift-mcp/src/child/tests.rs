//! Tests of the command runner (ADR 0039 section 2; planner's condition 3):
//! a command past its deadline, a cancelled call and a command that prints
//! too much are each ended, and the call answers only once the command has
//! exited. The stand-in command is this test executable itself, started
//! with one of the ignored "role" tests below.

use std::{
    ffi::OsString,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

use super::{Finished, MAX_OUTPUT_BYTES, Runner};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Whether this process was started as the stand-in command for `role`:
/// with `--exact` and that test's name, which a plain `cargo test -- --ignored`
/// never passes, so the roles do nothing there.
fn started_as(role: &str) -> bool {
    let arguments: Vec<String> = std::env::args().collect();
    arguments.iter().any(|argument| argument == "--exact")
        && arguments
            .iter()
            .any(|argument| argument.ends_with(&format!("child::tests::{role}")))
}

#[test]
#[ignore = "a stand-in command the runner tests start; it does nothing on its own"]
fn role_sleep() {
    if started_as("role_sleep") {
        std::thread::sleep(Duration::from_secs(120));
    }
}

#[test]
#[ignore = "a stand-in command the runner tests start; it does nothing on its own"]
fn role_flood() {
    if started_as("role_flood") {
        let chunk = vec![b'x'; 64 * 1024];
        let mut output = std::io::stdout().lock();
        for _ in 0..=(MAX_OUTPUT_BYTES / chunk.len()) + 1 {
            if output.write_all(&chunk).is_err() {
                break;
            }
        }
    }
}

fn runner() -> Result<Runner, Box<dyn std::error::Error>> {
    Ok(Runner::new(std::env::current_exe()?, Vec::new()))
}

fn role(name: &str) -> Vec<OsString> {
    [
        "--exact",
        &format!("child::tests::{name}"),
        "--ignored",
        "--nocapture",
        "--test-threads=1",
    ]
    .into_iter()
    .map(OsString::from)
    .collect()
}

fn block_on<T>(future: impl Future<Output = T>) -> Result<T, Box<dyn std::error::Error>> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(future))
}

#[test]
fn a_command_past_its_deadline_is_ended_and_answers_deadline_exceeded() -> TestResult {
    let runner = runner()?;
    let started = Instant::now();
    let finished = block_on(runner.run(
        role("role_sleep"),
        None,
        Duration::from_secs(1),
        std::future::pending(),
    ))?;
    assert!(
        matches!(finished, Finished::DeadlineExceeded),
        "{finished:?}"
    );
    // Ended, not waited for: far less than the role's two minutes.
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    Ok(())
}

#[test]
fn a_cancelled_call_ends_its_command() -> TestResult {
    let runner = runner()?;
    let started = Instant::now();
    let finished = block_on(async {
        runner
            .run(
                role("role_sleep"),
                None,
                Duration::from_secs(600),
                tokio::time::sleep(Duration::from_millis(500)),
            )
            .await
    })?;
    assert!(matches!(finished, Finished::Cancelled), "{finished:?}");
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    Ok(())
}

#[test]
fn a_command_that_prints_too_much_is_refused() -> TestResult {
    let runner = runner()?;
    let finished = block_on(runner.run(
        role("role_flood"),
        None,
        Duration::from_secs(120),
        std::future::pending(),
    ))?;
    assert!(matches!(finished, Finished::OutputTooLarge), "{finished:?}");
    Ok(())
}

#[test]
fn a_missing_executable_is_not_started() -> TestResult {
    let runner = Runner::new(PathBuf::from("/no/such/vsift-executable"), Vec::new());
    let finished = block_on(runner.run(
        Vec::new(),
        None,
        Duration::from_secs(10),
        std::future::pending(),
    ))?;
    assert!(matches!(finished, Finished::NotStarted), "{finished:?}");
    Ok(())
}
